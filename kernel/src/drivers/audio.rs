//! MAX98357A speaker amplifier on I2S0, exposed as `/dev/snd0`.
//!
//! The amplifier is on the board's I2S pins (BCLK GPIO 9, WS GPIO 10, DOUT
//! GPIO 11) and its supply is AXP2101 BLDO2, which boots off. `init` raises
//! the rail, builds an I2S master TX on `DMA_CH1` (the panel keeps channel 0),
//! and starts one low-priority task that feeds a circular DMA buffer from a
//! small ring.
//!
//! Userland writes interleaved stereo `s16le` PCM to `/dev/snd0` and never
//! waits on the DMA: a full ring drops the newest bytes and counts them. The
//! ioctls start and stop playback for one owner process, and the process-reap
//! path stops playback if that process is killed.

use core::sync::atomic::{AtomicBool, Ordering};

use esp_hal::dma::{DmaChannel1, DmaDescriptor};
use esp_hal::gpio::GpioPin;
use esp_hal::i2s::master::{DataFormat, I2s, I2sTx, Standard};
use esp_hal::peripherals::I2S0;
use esp_hal::time::RateExtU32;
use esp_hal::Blocking;
use esp_println::println;

use crate::arch::xtensa::sync::Mutex;
use crate::prelude::*;
use crate::scheduler;

/// Sample rate of the PCM path. 16250 Hz matches the rate `gbc` produces at
/// its 16150 emulator setting on this core (the Game Boy frame works out to
/// about 35800 sound clocks under its line loop). It is also one of the rates
/// esp-hal 0.23.1's I2S clock calculator divides exactly (160 MHz / 256 =
/// 625 kHz, 625 kHz / 38.4615 = 16250); asking for other rates, 16009 and
/// 44100 included, makes it compute a malformed fractional divider and run the
/// bus a few percent off.
pub const RATE_HZ: u32 = 16_250;

/// Ring capacity in bytes: 8192 = 2048 stereo frames, about 126 ms at
/// 16250 Hz. Kept as raw little-endian PCM so a write is two slice copies
/// rather than a per-sample loop. The writer hands over two emulator frames
/// at a time (about 2.2 KB), so the ring holds several bursts and rides out
/// the 10 ms scheduler tick without dropping or starving.
const RING_BYTES: usize = 8192;
/// Wait for 20 ms of audio (650 bytes at 16250 Hz) before starting a session,
/// so frame-sized bursts from the writer do not starve the DMA.
const PREFILL_BYTES: usize = 650;

/// Circular DMA buffer: 2040 bytes = 510 stereo frames, about 31.4 ms at
/// 16250 Hz. The size is a multiple of four and the HAL's three-way split
/// divides it into 680-byte descriptors, so every refill keeps stereo frames
/// aligned. The tick behind `sleep_ms` is 10 ms and `framesend` holds core 0
/// for several milliseconds each frame, so the buffer has to cover both and
/// scheduler jitter without running dry.
const CIRC_BYTES: usize = 2040;
const CIRC_DESCS: usize = 4;

static mut RX_DESCS: [DmaDescriptor; CIRC_DESCS] = [DmaDescriptor::EMPTY; CIRC_DESCS];
static mut TX_DESCS: [DmaDescriptor; CIRC_DESCS] = [DmaDescriptor::EMPTY; CIRC_DESCS];
static mut CIRC_BUF: [u32; CIRC_BYTES / 4] = [0; CIRC_BYTES / 4];

pub const SND_IOC_START: u32 = 0x5001;
pub const SND_IOC_STOP: u32 = 0x5002;
pub const SND_IOC_STATUS: u32 = 0x5003;

struct SndState {
    ready: bool,
    rail_ok: bool,
    active: bool,
    owner: u32,
    primed: bool,
    ring: [u8; RING_BYTES],
    head: usize,
    tail: usize,
    count: usize,
    written_bytes: u32,
    dropped_bytes: u32,
    underruns: u32,
    fills: u32,
    avail_bytes: u32,
    pushed_bytes: u32,
    avail_errors: u32,
    errors: u32,
    error_logged: bool,
}

impl SndState {
    const fn new() -> Self {
        Self {
            ready: false,
            rail_ok: false,
            active: false,
            owner: 0,
            primed: false,
            ring: [0; RING_BYTES],
            head: 0,
            tail: 0,
            count: 0,
            written_bytes: 0,
            dropped_bytes: 0,
            underruns: 0,
            fills: 0,
            avail_bytes: 0,
            pushed_bytes: 0,
            avail_errors: 0,
            errors: 0,
            error_logged: false,
        }
    }

    fn push_bytes(&mut self, buf: &[u8]) -> usize {
        let free = RING_BYTES - self.count;
        let n = core::cmp::min(buf.len(), free) & !3;
        if n == 0 {
            return 0;
        }
        let first = core::cmp::min(n, RING_BYTES - self.head);
        self.ring[self.head..self.head + first].copy_from_slice(&buf[..first]);
        if n > first {
            self.ring[..n - first].copy_from_slice(&buf[first..n]);
        }
        self.head = (self.head + n) % RING_BYTES;
        self.count += n;
        n
    }

    /// Fills `dst` from the ring, zero-padding any shortfall. Returns true when
    /// the ring could not supply every byte.
    fn fill_bytes(&mut self, dst: &mut [u8]) -> bool {
        let n = core::cmp::min(self.count, dst.len()) & !3;
        if n > 0 {
            let first = core::cmp::min(n, RING_BYTES - self.tail);
            dst[..first].copy_from_slice(&self.ring[self.tail..self.tail + first]);
            if n > first {
                dst[first..n].copy_from_slice(&self.ring[..n - first]);
            }
            self.tail = (self.tail + n) % RING_BYTES;
            self.count -= n;
        }
        if n < dst.len() {
            dst[n..].fill(0);
            return true;
        }
        false
    }
}

static STATE: Mutex<SndState> = Mutex::new(SndState::new());
static READY: AtomicBool = AtomicBool::new(false);

type Tx = I2sTx<'static, Blocking>;

/// One playback owner is set by `SND_IOC_START`; `process_exit` releases it.
pub fn process_exit(pid: u32) {
    let mut st = STATE.lock();
    if st.owner == pid {
        st.active = false;
        st.owner = 0;
        st.primed = false;
        st.head = 0;
        st.tail = 0;
        st.count = 0;
    }
}

/// Raises the speaker rail, sets up I2S0 TX, and starts the audio task.
pub fn init(
    i2s: I2S0,
    bclk: GpioPin<9>,
    ws: GpioPin<10>,
    dout: GpioPin<11>,
    dma: DmaChannel1,
) -> bool {
    let rail_ok = crate::drivers::axp2101::bring_up_speaker_rail();
    // SAFETY: init runs once before the audio task exists; the descriptors are
    // static storage reserved for this peripheral.
    let rx_descs: &'static mut [DmaDescriptor] = unsafe {
        core::slice::from_raw_parts_mut(
            core::ptr::addr_of_mut!(RX_DESCS) as *mut DmaDescriptor,
            CIRC_DESCS,
        )
    };
    let tx_descs: &'static mut [DmaDescriptor] = unsafe {
        core::slice::from_raw_parts_mut(
            core::ptr::addr_of_mut!(TX_DESCS) as *mut DmaDescriptor,
            CIRC_DESCS,
        )
    };

    let i2s = I2s::new(
        i2s,
        Standard::Philips,
        DataFormat::Data16Channel16,
        RATE_HZ.Hz(),
        dma,
        rx_descs,
        tx_descs,
    );
    let tx: Tx = i2s
        .i2s_tx
        .with_bclk(bclk)
        .with_ws(ws)
        .with_dout(dout)
        .build();
    let tx_ptr = Box::into_raw(Box::new(tx)) as usize;

    {
        let mut st = STATE.lock();
        *st = SndState::new();
        st.ready = true;
        st.rail_ok = rail_ok;
    }
    READY.store(true, Ordering::Release);
    println!(
        "[snd] I2S0 TX {} Hz stereo 16-bit Philips: BCLK 9, WS 10, DOUT 11 (speaker rail {})",
        RATE_HZ,
        if rail_ok { "ok" } else { "MISMATCH" }
    );

    match scheduler::spawn("audio", task, tx_ptr, crate::layout::DEFAULT_STACK_SIZE, 25, false) {
        Ok(tid) => {
            println!("[kernel] task 'audio' created (tid={})", tid);
            true
        }
        Err(e) => {
            println!("[kernel] warning: could not create audio: {:?}", e);
            READY.store(false, Ordering::Release);
            STATE.lock().ready = false;
            // SAFETY: the task was never created, so ownership of the box is
            // returned here.
            unsafe { drop(Box::from_raw(tx_ptr as *mut Tx)) };
            false
        }
    }
}


fn task(arg: usize) {
    // SAFETY: `init` allocated this `I2sTx` and handed the pointer to this one
    // task; only this task touches it from here on.
    let tx: &'static mut Tx = unsafe { &mut *(arg as *mut Tx) };

    loop {
        if !STATE.lock().active {
            scheduler::sleep_ms(5);
            continue;
        }

        // Wait for enough buffered audio, or for the session to end.
        let mut go = false;
        loop {
            let mut st = STATE.lock();
            if !st.active {
                break;
            }
            if !st.primed {
                if st.count >= PREFILL_BYTES {
                    st.primed = true;
                } else {
                    drop(st);
                    scheduler::sleep_ms(2);
                    continue;
                }
            }
            go = true;
            break;
        }
        if !go {
            continue;
        }

        // Preload the circular buffer from the ring, padding with silence.
        let circ: &'static mut [u8] = unsafe {
            core::slice::from_raw_parts_mut(
                core::ptr::addr_of_mut!(CIRC_BUF) as *mut u8,
                CIRC_BYTES,
            )
        };
        {
            let mut st = STATE.lock();
            if st.fill_bytes(circ) {
                st.underruns += 1;
            }
        }

        let mut transfer = match tx.write_dma_circular(&circ) {
            Ok(t) => t,
            Err(_) => {
                record_error();
                scheduler::sleep_ms(5);
                continue;
            }
        };

        while STATE.lock().active {
            let avail = match transfer.available() {
                Ok(a) => a,
                Err(_) => {
                    STATE.lock().avail_errors += 1;
                    break;
                }
            };
            if avail >= 4 {
                let mut st = STATE.lock();
                st.avail_bytes = st.avail_bytes.wrapping_add(avail as u32);
                let mut left = avail;
                let mut under = false;
                let mut pushed = 0usize;
                let mut failed = false;
                while left >= 4 {
                    let res = transfer.push_with(|dst| {
                        let n = core::cmp::min(dst.len(), left) & !3;
                        if st.fill_bytes(&mut dst[..n]) {
                            under = true;
                        }
                        n
                    });
                    match res {
                        Ok(wrote) => {
                            if wrote == 0 {
                                break;
                            }
                            left -= wrote;
                            pushed += wrote;
                        }
                        Err(_) => {
                            failed = true;
                            break;
                        }
                    }
                }
                if pushed > 0 {
                    st.fills += 1;
                    st.pushed_bytes = st.pushed_bytes.wrapping_add(pushed as u32);
                } else if failed {
                    st.errors += 1;
                    if !st.error_logged {
                        st.error_logged = true;
                        println!("[snd] circular DMA push failed (further errors counted only)");
                    }
                }
                if under {
                    st.underruns += 1;
                }
            }
            scheduler::sleep_ms(2);
        }
        let _ = transfer.stop();
    }
}

fn record_error() {
    let mut st = STATE.lock();
    st.errors += 1;
    if !st.error_logged {
        st.error_logged = true;
        println!("[snd] I2S start failed (further errors counted only)");
    }
}

fn status_text() -> String {
    let st = STATE.lock();
    alloc::format!(
        "snd_ready: {}\nsnd_rate: {}\nsnd_rail: {}\nsnd_active: {}\nsnd_owner: {}\nsnd_primed: {}\nsnd_ring_bytes: {}\nsnd_written_bytes: {}\nsnd_dropped_bytes: {}\nsnd_underruns: {}\nsnd_fills: {}\nsnd_avail_bytes: {}\nsnd_pushed_bytes: {}\nsnd_avail_errors: {}\nsnd_errors: {}\n",
        READY.load(Ordering::Relaxed),
        RATE_HZ,
        st.rail_ok,
        st.active,
        st.owner,
        st.primed,
        st.count,
        st.written_bytes,
        st.dropped_bytes,
        st.underruns,
        st.fills,
        st.avail_bytes,
        st.pushed_bytes,
        st.avail_errors,
        st.errors,
    )
}

struct SndDevice;

impl crate::vfs::devfs::Device for SndDevice {
    fn read(&self, off: u64, buf: &mut [u8]) -> KResult<usize> {
        let s = status_text();
        let bytes = s.as_bytes();
        let start = off as usize;
        if start >= bytes.len() {
            return Ok(0);
        }
        let n = core::cmp::min(bytes.len() - start, buf.len());
        buf[..n].copy_from_slice(&bytes[start..start + n]);
        Ok(n)
    }

    fn write(&self, _off: u64, buf: &[u8]) -> KResult<usize> {
        if buf.len() % 4 != 0 {
            return Err(KError::InvalidArgument);
        }
        let mut st = STATE.lock();
        if !st.ready {
            return Err(KError::NotSupported);
        }
        let accepted = st.push_bytes(buf);
        let dropped = buf.len() - accepted;
        st.written_bytes = st.written_bytes.wrapping_add(accepted as u32);
        st.dropped_bytes = st.dropped_bytes.wrapping_add(dropped as u32);
        Ok(buf.len())
    }

    fn ioctl(&self, cmd: u32, arg: usize) -> KResult<usize> {
        match cmd {
            SND_IOC_START => {
                let pid = crate::scheduler::process::get_current_pid()
                    .ok_or(KError::PermissionDenied)?;
                let mut st = STATE.lock();
                if !st.ready {
                    return Err(KError::NotSupported);
                }
                if st.active && st.owner != pid {
                    return Err(KError::Busy);
                }
                if !st.active {
                    st.active = true;
                    st.owner = pid;
                    st.primed = false;
                    st.head = 0;
                    st.tail = 0;
                    st.count = 0;
                }
                Ok(0)
            }
            SND_IOC_STOP => {
                let pid = crate::scheduler::process::get_current_pid()
                    .ok_or(KError::PermissionDenied)?;
                let mut st = STATE.lock();
                if st.owner == pid {
                    st.active = false;
                    st.owner = 0;
                    st.primed = false;
                    st.head = 0;
                    st.tail = 0;
                    st.count = 0;
                }
                Ok(0)
            }
            SND_IOC_STATUS => {
                let _ = arg;
                Ok(status_text().len())
            }
            _ => Err(KError::NotSupported),
        }
    }
}

pub fn devfs_device() -> Arc<dyn crate::vfs::devfs::Device> {
    Arc::new(SndDevice)
}

pub fn is_ready() -> bool {
    READY.load(Ordering::Acquire)
}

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

/// Sample rate of the PCM path: 48000 Hz. The Game Boy's square, wave and
/// noise channels need this bandwidth; point-sampling them at 12.5 kHz aliases
/// the high harmonics down into clicks and buzz. esp-hal 0.23.1's I2S clock
/// calculator divides 48000 exactly: 160 MHz / 256 = 625 kHz, (13 + 1/48) * 256
/// = 48000. (It fails on rates whose fractional divider needs a larger
/// denominator, 44100 included, and programs a malformed divider.)
pub const RATE_HZ: u32 = 48_000;

/// Ring capacity in bytes: 24576 = 6144 stereo frames, 128 ms at 48000 Hz.
/// Allocated from the internal-SRAM kernel heap because static DRAM has no
/// room left for it; it is only touched by CPU copies, never by the DMA. Kept
/// as raw little-endian PCM so a write is two slice copies rather than a
/// per-sample loop.
const RING_BYTES: usize = 24_576;
/// Cushion kept in the ring after the DMA buffer is filled, so the frame-sized
/// bursts `gbc` writes (about 3.2 KB every 16.7 ms) and scheduler jitter never
/// leave the DMA without a complete fresh descriptor.
const CUSHION_BYTES: usize = 12_288;
/// Start once the ring can fill the circular DMA buffer and still keep the
/// cushion, so the first descriptors are played straight from the ring and no
/// silence is padded into the stream.
const PREFILL_BYTES: usize = CIRC_BYTES + CUSHION_BYTES;

/// Circular DMA buffer: 6144 bytes = 1536 stereo frames, 32 ms at 48000 Hz.
/// The size is a multiple of four and the HAL's three-way split divides it
/// into 1536-byte descriptors, so every refill keeps stereo frames aligned.
/// The tick behind `sleep_ms` is 10 ms (and the audio task has been seen to
/// wake about every 15 ms under load), so the buffer has to cover two wakeups
/// and scheduler jitter without running dry.
const CIRC_BYTES: usize = 6144;
const CIRC_DESCS: usize = 4;

static mut RX_DESCS: [DmaDescriptor; CIRC_DESCS] = [DmaDescriptor::EMPTY; CIRC_DESCS];
static mut TX_DESCS: [DmaDescriptor; CIRC_DESCS] = [DmaDescriptor::EMPTY; CIRC_DESCS];
static mut CIRC_BUF: [u32; CIRC_BYTES / 4] = [0; CIRC_BYTES / 4];

pub const SND_IOC_START: u32 = 0x5001;
pub const SND_IOC_STOP: u32 = 0x5002;
pub const SND_IOC_STATUS: u32 = 0x5003;

/// Ring storage in internal SRAM, allocated once by `init`. The DMA copies
/// from it and userland writes into it; keeping it off PSRAM avoids bus
/// contention with the emulator, whose code and buffers live there.
struct RingBuf {
    ptr: *mut u8,
    len: usize,
}

unsafe impl Send for RingBuf {}

impl RingBuf {
    const fn empty() -> Self {
        Self { ptr: core::ptr::null_mut(), len: 0 }
    }

    #[inline]
    fn as_slice(&self) -> &[u8] {
        unsafe { core::slice::from_raw_parts(self.ptr, self.len) }
    }

    #[inline]
    fn as_mut_slice(&mut self) -> &mut [u8] {
        unsafe { core::slice::from_raw_parts_mut(self.ptr, self.len) }
    }
}

struct SndState {
    ready: bool,
    rail_ok: bool,
    active: bool,
    owner: u32,
    primed: bool,
    ring: RingBuf,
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
    restarts: u32,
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
            ring: RingBuf::empty(),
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
            restarts: 0,
            error_logged: false,
        }
    }

    fn push_bytes(&mut self, buf: &[u8]) -> usize {
        let ring = self.ring.as_mut_slice();
        let cap = ring.len();
        let free = cap - self.count;
        let n = core::cmp::min(buf.len(), free) & !3;
        if n == 0 {
            return 0;
        }
        let first = core::cmp::min(n, cap - self.head);
        ring[self.head..self.head + first].copy_from_slice(&buf[..first]);
        if n > first {
            ring[..n - first].copy_from_slice(&buf[first..n]);
        }
        self.head = (self.head + n) % cap;
        self.count += n;
        n
    }

    /// Fills `dst` from the ring, zero-padding any shortfall. Returns true when
    /// the ring could not supply every byte.
    fn fill_bytes(&mut self, dst: &mut [u8]) -> bool {
        let ring = self.ring.as_slice();
        let cap = ring.len();
        if cap == 0 {
            dst.fill(0);
            return true;
        }
        let n = core::cmp::min(self.count, dst.len()) & !3;
        if n > 0 {
            let first = core::cmp::min(n, cap - self.tail);
            dst[..first].copy_from_slice(&ring[self.tail..self.tail + first]);
            if n > first {
                dst[first..n].copy_from_slice(&ring[..n - first]);
            }
            self.tail = (self.tail + n) % cap;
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
        let layout = core::alloc::Layout::from_size_align(RING_BYTES, 4).unwrap();
        let mut ptr = unsafe {
            esp_alloc::HEAP.alloc_caps(esp_alloc::MemoryCapability::Internal.into(), layout)
        };
        if ptr.is_null() {
            ptr = unsafe { alloc::alloc::alloc(layout) };
        }
        if !ptr.is_null() {
            st.ring = RingBuf { ptr, len: RING_BYTES };
        }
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
        let owner = STATE.lock().owner;
        if owner != 0 && crate::scheduler::process::has_exited(owner) {
            let mut st = STATE.lock();
            if st.owner == owner {
                st.active = false;
                st.owner = 0;
                st.primed = false;
                st.head = 0;
                st.tail = 0;
                st.count = 0;
            }
        }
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

        let mut stall_polls = 0u32;
        while STATE.lock().active {
            let avail = match transfer.available() {
                Ok(a) => a,
                Err(_) => {
                    STATE.lock().avail_errors += 1;
                    break;
                }
            };
            if avail >= 4 {
                stall_polls = 0;
                let mut st = STATE.lock();
                {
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
            } else {
                // A stopped DMA transfer leaves `available()` at zero while
                // the ring fills and drops audio. If the ring has data and
                // there has been no space for half a second, restart the
                // transfer rather than waiting forever.
                stall_polls += 1;
                if stall_polls >= 50 && STATE.lock().count >= 4 {
                    STATE.lock().restarts += 1;
                    break;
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
        "snd_ready: {}\nsnd_rate: {}\nsnd_rail: {}\nsnd_active: {}\nsnd_owner: {}\nsnd_primed: {}\nsnd_ring_bytes: {}\nsnd_written_bytes: {}\nsnd_dropped_bytes: {}\nsnd_underruns: {}\nsnd_fills: {}\nsnd_avail_bytes: {}\nsnd_pushed_bytes: {}\nsnd_avail_errors: {}\nsnd_restarts: {}\nsnd_errors: {}\n",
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
        st.restarts,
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
        let pid = crate::scheduler::process::get_current_pid().unwrap_or(0);
        let mut st = STATE.lock();
        if !st.ready {
            return Err(KError::NotSupported);
        }
        if !st.active || st.owner != pid {
            return Err(KError::Busy);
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
                    st.written_bytes = 0;
                    st.dropped_bytes = 0;
                    st.underruns = 0;
                    st.fills = 0;
                    st.avail_bytes = 0;
                    st.pushed_bytes = 0;
                    st.avail_errors = 0;
                    st.errors = 0;
                    st.restarts = 0;
                    st.error_logged = false;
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

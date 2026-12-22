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
//! ring is resampled to the 48 kHz I2S clock by a small linear interpolator
//! whose rate follows the ring fill level, so a producer that is a fraction of
//! a percent fast or slow is absorbed by stretching or compressing the stream
//! instead of slowly draining the ring and clicking on a zero-padded refill.
//! The ioctls start and stop playback for one owner process, and the
//! process-reap path stops playback if that process is killed.

use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};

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

/// Ring capacity in bytes: 32768 = 8192 stereo frames, 171 ms at 48000 Hz.
/// Allocated from the internal-SRAM kernel heap because static DRAM has no
/// room left for it; it is only touched by CPU copies, never by the DMA. Kept
/// as raw little-endian PCM so a write is two slice copies rather than a
/// per-sample loop.
const RING_BYTES: usize = 32_768;
/// Cushion kept in the ring after the DMA buffer is filled, so the frame-sized
/// bursts `gbc` writes (about 3.2 KB every 16.7 ms) and scheduler jitter never
/// leave the DMA without a complete fresh descriptor.
const CUSHION_BYTES: usize = 12_288;
/// Start once the ring can fill the circular DMA buffer and still keep the
/// cushion, so the first descriptors are played straight from the ring and no
/// silence is padded into the stream.
const PREFILL_BYTES: usize = CIRC_BYTES + CUSHION_BYTES;

/// Ring level the resampler steers toward, in bytes: the cushion, which is
/// what the prefill leaves in the ring after filling the circular buffer.
const RING_TARGET_BYTES: i32 = CUSHION_BYTES as i32;
/// Levels within this much of the target are played back sample-for-sample
/// (rate 1.0, no interpolation), so frame-sized write bursts and scheduler
/// jitter never wobble the pitch; only a sustained drift leaves the band.
const LEVEL_DEADBAND_BYTES: i32 = 2048;
/// How far outside the deadband is needed to reach the full rate adjustment.
const LEVEL_GAIN_SPAN: i32 = 6144;
/// Largest rate adjustment, in 16.16 fixed point: 3% either way. Enough to
/// absorb a producer a few percent off the I2S clock without dropping or
/// padding samples; the equilibrium rate is the producer/consumer mismatch.
const STEP_MAX_ADJ: i32 = 1966;
/// Smoothing divisor for the fill-level average; the level is sampled once per
/// descriptor refill (about 94 Hz), so 16 fills is a slow, inaudible correction.
const LEVEL_SMOOTH: i32 = 16;

/// Largest gain change per output frame in 8.8 fixed point: 2/256, a full
/// 0..100% ramp in about 2.7 ms at 48 kHz, enough to avoid a click on a tap.
const GAIN_SLEW_Q8: i32 = 2;

/// Copies one 4-byte-aligned, 4-byte-multiple slice to another with 32-bit
/// moves. The ROM and compiler-builtins byte memcpy costs tens of cycles per
/// byte when the destination is the PSRAM ring, and this runs every frame.
/// Volatile keeps the optimizer from folding the loop back into that memcpy.
#[inline]
fn copy_fast(dst: &mut [u8], src: &[u8]) {
    let n = dst.len();
    if n == 0 {
        return;
    }
    let aligned = ((dst.as_ptr() as usize) | (src.as_ptr() as usize)) & 3 == 0;
    if aligned && n & 3 == 0 {
        let mut i = 0usize;
        while i < n {
            unsafe {
                let v = core::ptr::read_volatile(src.as_ptr().add(i) as *const u32);
                core::ptr::write_volatile(dst.as_mut_ptr().add(i) as *mut u32, v);
            }
            i += 4;
        }
    } else {
        dst.copy_from_slice(src);
    }
}

/// Scales one signed sample by an 8.8 fixed-point gain, clamped to i16.
#[inline]
fn apply_gain(v: i32, gain_q8: i32) -> i16 {
    ((v * gain_q8) >> 8).clamp(i16::MIN as i32, i16::MAX as i32) as i16
}

/// Circular DMA buffer: 16368 bytes = 4092 stereo frames, 85 ms at 48000 Hz,
/// allocated from the internal-SRAM kernel heap alongside the ring because
/// static DRAM has no room left for it. The size is four of the HAL's
/// 4092-byte DMA chunks, so the circular chain is four equal descriptors of
/// 4092 bytes (1023 stereo frames, 21.3 ms each) and every refill keeps
/// stereo frames aligned. The audio task wakes on the 100 Hz tick, so one
/// wake can be ten or twenty milliseconds late (a skipped tick or a
/// higher-priority task); with four descriptors of data always queued, the
/// DMA has about 64 ms of audio ahead of the refill, far more than one late
/// wake, so it never runs dry between refills.
const CIRC_BYTES: usize = 16_368;
const CIRC_DESCS: usize = 4;

static mut RX_DESCS: [DmaDescriptor; CIRC_DESCS] = [DmaDescriptor::EMPTY; CIRC_DESCS];
static mut TX_DESCS: [DmaDescriptor; CIRC_DESCS] = [DmaDescriptor::EMPTY; CIRC_DESCS];

pub const SND_IOC_START: u32 = 0x5001;
pub const SND_IOC_STOP: u32 = 0x5002;
pub const SND_IOC_STATUS: u32 = 0x5003;
/// Sets the playback volume step for the stream owner: 0 mute, 1..4 for 25%
/// to 100%; the gain ramps to it without a click.
pub const SND_IOC_SET_VOLUME: u32 = 0x5004;

/// Allocates a buffer from the internal-SRAM heap, the only memory the I2S
/// DMA can use directly. Returns an empty buffer when the internal heap is
/// exhausted.
fn alloc_internal(len: usize) -> RingBuf {
    let layout = core::alloc::Layout::from_size_align(len, 4).unwrap();
    let ptr = unsafe {
        esp_alloc::HEAP.alloc_caps(esp_alloc::MemoryCapability::Internal.into(), layout)
    };
    RingBuf::from_raw(ptr, len)
}

/// Allocates the CPU-only ring from PSRAM. The I2S DMA never reads this buffer
/// -- the audio task copies from it into the internal circular buffer -- and
/// holding 32 KB of the 128 KB internal-SRAM heap here left `esp_wifi_start`
/// failing with `EspErrNoMem`, so the ring belongs in the large PSRAM heap
/// while the DMA buffer stays in internal SRAM.
fn alloc_psram(len: usize) -> RingBuf {
    let layout = core::alloc::Layout::from_size_align(len, 4).unwrap();
    let ptr = unsafe {
        esp_alloc::HEAP.alloc_caps(esp_alloc::MemoryCapability::External.into(), layout)
    };
    RingBuf::from_raw(ptr, len)
}

/// Ring storage, allocated once by `init`. The DMA copies from it into the
/// internal circular buffer and userland writes into it; it is only touched
/// by CPU copies, never by the DMA, so it lives in PSRAM.
struct RingBuf {
    ptr: *mut u8,
    len: usize,
}

unsafe impl Send for RingBuf {}

impl RingBuf {
    fn from_raw(ptr: *mut u8, len: usize) -> Self {
        if ptr.is_null() { Self::empty() } else { Self { ptr, len } }
    }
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
    circ: RingBuf,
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
    // Resampler state, carried across descriptor refills.
    frac: u32,
    prev_l: i32,
    prev_r: i32,
    next_l: i32,
    next_r: i32,
    have_prev: bool,
    have_next: bool,
    level: i32,
    level_init: bool,
    step_q16: u32,
    /// Current playback gain in 8.8 fixed point, ramped toward the volume
    /// state's target so a tap does not click. 256 is unity.
    gain_q8: i32,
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
            circ: RingBuf::empty(),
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
            frac: 0,
            prev_l: 0,
            prev_r: 0,
            next_l: 0,
            next_r: 0,
            have_prev: false,
            have_next: false,
            level: 0,
            level_init: false,
            step_q16: 65536,
            gain_q8: 256,
        }
    }

    /// Returns playback to the start of a fresh stream.
    fn reset_stream(&mut self) {
        self.primed = false;
        self.head = 0;
        self.tail = 0;
        self.count = 0;
        self.frac = 0;
        self.prev_l = 0;
        self.prev_r = 0;
        self.next_l = 0;
        self.next_r = 0;
        self.have_prev = false;
        self.have_next = false;
        self.level = 0;
        self.level_init = false;
        self.step_q16 = 65536;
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
        copy_fast(&mut ring[self.head..self.head + first], &buf[..first]);
        if n > first {
            copy_fast(&mut ring[..n - first], &buf[first..n]);
        }
        self.head = (self.head + n) % cap;
        self.count += n;
        n
    }

    /// Takes one stereo frame off the ring, or `None` when it holds less than
    /// four bytes.
    #[inline(always)]
    fn pop_frame(&mut self) -> Option<(i32, i32)> {
        if self.count < 4 {
            return None;
        }
        let ring = self.ring.as_slice();
        let cap = ring.len();
        let p = self.tail;
        let l = i16::from_le_bytes([ring[p], ring[p + 1]]) as i32;
        let r = i16::from_le_bytes([ring[p + 2], ring[p + 3]]) as i32;
        self.tail = (p + 4) % cap;
        self.count -= 4;
        Some((l, r))
    }

    /// Fills `dst` (a whole number of stereo frames) with audio resampled from
    /// the ring to the I2S clock, returning true when the ring was empty and
    /// the last sample had to be held. The playback rate is steered by the
    /// smoothed ring fill level: below the target it consumes fewer input
    /// frames per output frame (stretching, pitch down a fraction of a percent),
    /// above it more (compressing), and inside the deadband it passes samples
    /// through untouched. That keeps the ring off empty without the hard
    /// discontinuity of a zero-padded refill.
    fn fill_resampled(&mut self, dst: &mut [u8]) -> bool {
        if self.ring.len == 0 {
            dst.fill(0);
            return true;
        }
        if !self.level_init {
            self.level = self.count as i32;
            self.level_init = true;
        } else {
            self.level += (self.count as i32 - self.level) / LEVEL_SMOOTH;
        }
        let err = self.level - RING_TARGET_BYTES;
        let adj = if err > LEVEL_DEADBAND_BYTES {
            ((err - LEVEL_DEADBAND_BYTES) * STEP_MAX_ADJ / LEVEL_GAIN_SPAN)
                .clamp(0, STEP_MAX_ADJ)
        } else if err < -LEVEL_DEADBAND_BYTES {
            ((err + LEVEL_DEADBAND_BYTES) * STEP_MAX_ADJ / LEVEL_GAIN_SPAN)
                .clamp(-STEP_MAX_ADJ, 0)
        } else {
            0
        };
        let step = (65536 + adj) as u32;
        self.step_q16 = step;
        let target_gain =
            volume_gain_q8(VOLUME_STEP.load(Ordering::Relaxed));

        let frames = dst.len() / 4;
        let mut starved = false;
        // One 32-bit store per stereo frame: dst is 4-byte aligned and a whole
        // number of frames, and this loop runs ~1023 times per DMA descriptor
        // while the audio task holds the state lock the emulator's write needs.
        let outp = dst.as_mut_ptr() as *mut u32;
        let mut i = 0usize;
        while i < frames {
            // Ramp the gain toward the selected volume in small steps so a
            // button tap changes level without an audible click.
            if self.gain_q8 != target_gain {
                self.gain_q8 += (target_gain - self.gain_q8).clamp(-GAIN_SLEW_Q8, GAIN_SLEW_Q8);
            }
            let gain = self.gain_q8;
            if !self.have_prev {
                match self.pop_frame() {
                    Some((l, r)) => {
                        self.prev_l = l;
                        self.prev_r = r;
                        self.have_prev = true;
                    }
                    None => starved = true,
                }
            }
            if !self.have_prev {
                unsafe { *outp.add(i) = 0 };
                i += 1;
                continue;
            }
            if !self.have_next {
                match self.pop_frame() {
                    Some((l, r)) => {
                        self.next_l = l;
                        self.next_r = r;
                        self.have_next = true;
                    }
                    None => starved = true,
                }
            }
            let (l, r) = if !self.have_next {
                // Starved: hold the last sample and keep the phase, so the
                // stream resumes where it stopped instead of jumping to zero.
                (apply_gain(self.prev_l, gain), apply_gain(self.prev_r, gain))
            } else {
                let f = self.frac as i32;
                let l = self.prev_l + (((self.next_l - self.prev_l) * f) >> 16);
                let r = self.prev_r + (((self.next_r - self.prev_r) * f) >> 16);
                (apply_gain(l, gain), apply_gain(r, gain))
            };
            let packed = (l as u16 as u32) | ((r as u16 as u32) << 16);
            unsafe { *outp.add(i) = packed };
            i += 1;
            if self.have_next {
                self.frac += step;
                while self.frac >= 65536 {
                    self.frac -= 65536;
                    self.prev_l = self.next_l;
                    self.prev_r = self.next_r;
                    self.have_next = false;
                    match self.pop_frame() {
                        Some((l, r)) => {
                            self.next_l = l;
                            self.next_r = r;
                            self.have_next = true;
                        }
                        None => {}
                    }
                }
            }
        }
        starved
    }
}

static STATE: Mutex<SndState> = Mutex::new(SndState::new());
static READY: AtomicBool = AtomicBool::new(false);

/// Linear playback gain in 8.8 fixed point for each volume step: mute is 0,
/// 100% is unity (256). The audio task ramps toward it so a change does not
/// click.
const fn volume_gain_q8(step: u8) -> i32 {
    match step {
        0 => 0,
        1 => 64,
        2 => 128,
        3 => 192,
        _ => 256,
    }
}

/// Volume step (0 = mute, 1..4 = 25%..100%), set by the stream owner through
/// `SND_IOC_SET_VOLUME`; the audio task ramps its gain toward this target.
static VOLUME_STEP: AtomicU8 = AtomicU8::new(4);

/// Sets the volume state index. Out-of-range values clamp to 100%.
pub fn set_volume_step(step: u8) {
    VOLUME_STEP.store(step.min(4), Ordering::Relaxed);
}

/// Current volume state index, for diagnostics.
pub fn volume_step() -> u8 {
    VOLUME_STEP.load(Ordering::Relaxed)
}

type Tx = I2sTx<'static, Blocking>;

/// One playback owner is set by `SND_IOC_START`; `process_exit` releases it.
pub fn process_exit(pid: u32) {
    let mut st = STATE.lock();
    if st.owner == pid {
        st.active = false;
        st.owner = 0;
        st.reset_stream();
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
        st.ring = alloc_psram(RING_BYTES);
        st.circ = alloc_internal(CIRC_BYTES);
        st.ready = !st.ring.ptr.is_null() && !st.circ.ptr.is_null();
        st.rail_ok = rail_ok;
    }
    READY.store(true, Ordering::Release);
    println!(
        "[snd] I2S0 TX {} Hz stereo 16-bit Philips: BCLK 9, WS 10, DOUT 11 (speaker rail {})",
        RATE_HZ,
        if rail_ok { "ok" } else { "MISMATCH" }
    );

    match scheduler::spawn("audio", task, tx_ptr, crate::layout::DEFAULT_STACK_SIZE, 40, false) {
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
                st.reset_stream();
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

        // Preload the circular buffer from the ring.
        let circ: &'static mut [u8] = {
            let st = STATE.lock();
            if st.circ.len == 0 {
                scheduler::sleep_ms(5);
                continue;
            }
            unsafe { core::slice::from_raw_parts_mut(st.circ.ptr, st.circ.len) }
        };
        {
            let mut st = STATE.lock();
            if st.fill_resampled(circ) {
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
                            if st.fill_resampled(&mut dst[..n]) {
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
        "snd_ready: {}\nsnd_rate: {}\nsnd_rail: {}\nsnd_active: {}\nsnd_owner: {}\nsnd_primed: {}\nsnd_ring_bytes: {}\nsnd_written_bytes: {}\nsnd_dropped_bytes: {}\nsnd_underruns: {}\nsnd_fills: {}\nsnd_avail_bytes: {}\nsnd_pushed_bytes: {}\nsnd_avail_errors: {}\nsnd_restarts: {}\nsnd_step_q16: {}\nsnd_volume_step: {}\nsnd_gain_q8: {}\nsnd_errors: {}\n",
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
        st.step_q16,
        VOLUME_STEP.load(Ordering::Relaxed),
        st.gain_q8,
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
                    st.reset_stream();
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
                    st.reset_stream();
                }
                Ok(0)
            }
            SND_IOC_SET_VOLUME => {
                let pid = crate::scheduler::process::get_current_pid()
                    .ok_or(KError::PermissionDenied)?;
                if STATE.lock().owner != pid {
                    return Err(KError::PermissionDenied);
                }
                if arg > 4 {
                    return Err(KError::InvalidArgument);
                }
                set_volume_step(arg as u8);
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

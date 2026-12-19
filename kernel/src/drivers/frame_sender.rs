//! Sends full-screen client frames to the panel from core 0.
//!
//! A frame is made and then sent. Done one after the other on one core, both
//! times count against every frame. Here the client hands a finished frame over
//! with `FBIO_SUBMIT_INDEXED` and starts the next one in a second buffer while
//! this task sends the first. It is the arrangement of the TinyDesk Game Boy
//! port for this watch.
//!
//! One frame is held at a time. A client that gets ahead is told `Busy` and
//! asks again, so every accepted frame reaches the glass.

use core::sync::atomic::{AtomicU32, Ordering};

use crate::arch::xtensa::sync::Mutex;
use crate::drivers::co5300::{self, Scaled};
use crate::drivers::panel_sync_core;
use crate::prelude::*;
use crate::scheduler;
use esp_println::println;

/// Above `set_task_priority`'s ceiling of 40, so no other task on this core can
/// run while a frame is on the bus. `co5300::send_scaled` depends on it.
const PRIORITY: u8 = 41;

/// How long [`release`] waits for a frame that is being sent.
const RELEASE_WAIT_US: u64 = 50_000;

struct Job {
    pid: u32,
    img: Scaled,
    submitted: esp_hal::time::Instant,
}

// The raw pointers are only read by the sender, and `release` runs before
// the memory behind it is freed.
unsafe impl Send for Job {}

struct State {
    pending: Option<Job>,
    /// The process whose frame is on the bus.
    sending: Option<u32>,
    ready: bool,
}

static STATE: Mutex<State> = Mutex::new(State { pending: None, sending: None, ready: false });

static SENT: AtomicU32 = AtomicU32::new(0);
static FAILED: AtomicU32 = AtomicU32::new(0);
static SEND_US: AtomicU32 = AtomicU32::new(0);
static WAKE_MAX_US: AtomicU32 = AtomicU32::new(0);
static WAKE_SUM_US: AtomicU32 = AtomicU32::new(0);
static SEND_MAX_US: AtomicU32 = AtomicU32::new(0);
/// Frame sends that timed out waiting for a panel start window and went out
/// anyway (the TE line went quiet or the timeout was hit).
static TE_TIMEOUTS: AtomicU32 = AtomicU32::new(0);
/// Longest phase after a TE rising edge at which a send started.
static TE_START_MAX_US: AtomicU32 = AtomicU32::new(0);

/// Counters since boot, returned by `FBIO_SEND_STATS`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SendStats {
    /// Frames fully written to the panel.
    pub sent: u32,
    /// Frames whose transfer returned an error.
    pub failed: u32,
    /// Microseconds spent sending, summed; wraps.
    pub send_us: u32,
    /// Longest single send.
    pub send_max_us: u32,
    /// Longest wait between hand-over and the first byte.
    pub wake_max_us: u32,
    /// Sum of hand-over to first-byte waits, for an average.
    pub wake_sum_us: u32,
    /// Frame sends that timed out waiting for a panel start window.
    pub te_timeouts: u32,
    /// Longest phase after a panel TE edge at which a send started.
    pub te_start_max_us: u32,
}

pub fn stats() -> SendStats {
    SendStats {
        sent: SENT.load(Ordering::Relaxed),
        failed: FAILED.load(Ordering::Relaxed),
        send_us: SEND_US.load(Ordering::Relaxed),
        send_max_us: SEND_MAX_US.load(Ordering::Relaxed),
        wake_max_us: WAKE_MAX_US.load(Ordering::Relaxed),
        wake_sum_us: WAKE_SUM_US.load(Ordering::Relaxed),
        te_timeouts: TE_TIMEOUTS.load(Ordering::Relaxed),
        te_start_max_us: TE_START_MAX_US.load(Ordering::Relaxed),
    }
}

/// Starts the sender task. Call after the panel is up.
pub fn start() -> KResult<u32> {
    let tid = scheduler::spawn(
        "framesend",
        task,
        0,
        crate::layout::DEFAULT_STACK_SIZE,
        PRIORITY,
        false,
    )?;
    STATE.lock().ready = true;
    Ok(tid)
}

/// Queues `img` for `pid`, or returns `Busy` while the previous frame is
/// waiting or being sent. `Ok` therefore also means the previous buffer is free.
///
/// The caller has validated what `img.src` points to, and keeps it unchanged
/// until a later call returns `Ok`.
pub fn submit(pid: u32, img: Scaled) -> KResult<()> {
    if !img.fits() {
        return Err(KError::InvalidArgument);
    }
    {
        let mut st = STATE.lock();
        if !st.ready {
            return Err(KError::NotSupported);
        }
        if st.pending.is_some() || st.sending.is_some() {
            return Err(KError::Busy);
        }
        st.pending = Some(Job { pid, img, submitted: esp_hal::time::now() });
    }
    scheduler::wake_event(scheduler::EVENT_FRAME);
    scheduler::resched_core0();
    Ok(())
}

/// Forgets `pid`'s queued frame and waits out one that is being sent, so its
/// memory can be freed.
pub fn release(pid: u32) {
    let start = esp_hal::time::now();
    loop {
        {
            let mut st = STATE.lock();
            if st.pending.as_ref().map_or(false, |j| j.pid == pid) {
                st.pending = None;
            }
            if st.sending != Some(pid) {
                return;
            }
        }
        // Only reachable from the other core: the sender never gives up its own
        // core mid-frame.
        if (esp_hal::time::now() - start).to_micros() > RELEASE_WAIT_US {
            return;
        }
        crate::arch::xtensa::quiesce::poll();
        core::hint::spin_loop();
    }
}

fn task(_arg: usize) {
    loop {
        // Sampled before looking, so a frame queued in between still wakes us.
        let seen = scheduler::event_generation(scheduler::EVENT_FRAME);
        let job = {
            let mut st = STATE.lock();
            let job = st.pending.take();
            st.sending = job.as_ref().map(|j| j.pid);
            job
        };
        let job = match job {
            Some(j) => j,
            None => {
                let _ = scheduler::wait_event_timeout(scheduler::EVENT_FRAME, seen, 1000);
                continue;
            }
        };

        let begin = esp_hal::time::now();
        let woke = (begin - job.submitted).to_micros() as u32;
        WAKE_MAX_US.fetch_max(woke, Ordering::Relaxed);
        WAKE_SUM_US.fetch_add(woke, Ordering::Relaxed);

        // Wait for the panel's own scan to be at a point where this whole
        // frame can be written ahead of the beam. The client is not blocked:
        // it keeps emulating into the other buffer, and the longest wait here
        // plus the write still fits inside one Game Boy frame, so the buffer
        // is always free again before the client needs it.  Runs on core 0 at
        // this task's priority and polls GPIO 6 directly, so the start time is
        // exact and never depends on interrupt latency.
        if co5300::te_active() {
            let img = &job.img;
            let w_px = (img.sw * img.scale) as u32;
            let h_px = (img.sh * img.scale) as u32;
            let top = co5300::ORIGIN_Y as u32 + img.y as u32;
            let write_us = panel_sync_core::write_budget_us(w_px, h_px);
            if !co5300::wait_te_window(top, h_px, write_us, panel_sync_core::WAIT_TIMEOUT_MS) {
                let n = TE_TIMEOUTS.fetch_add(1, Ordering::Relaxed);
                if n < 5 {
                    println!(
                        "[lcd] te_timeout {} active {} exact {} period {}",
                        n,
                        co5300::te_active() as u8,
                        co5300::te_exact_us(),
                        co5300::te_period_us()
                    );
                }
            }
            TE_START_MAX_US.fetch_max(co5300::te_last_phase_us(), Ordering::Relaxed);
        }

        // SAFETY: `submit`'s caller validated the buffer, and `release` keeps it
        // alive until `sending` is cleared below.
        let send_begin = esp_hal::time::now();
        let result = unsafe { co5300::send_scaled(&job.img) };

        let took = (esp_hal::time::now() - send_begin).to_micros() as u32;
        SEND_US.fetch_add(took, Ordering::Relaxed);
        SEND_MAX_US.fetch_max(took, Ordering::Relaxed);
        match result {
            Ok(()) => SENT.fetch_add(1, Ordering::Relaxed),
            Err(_) => FAILED.fetch_add(1, Ordering::Relaxed),
        };
        STATE.lock().sending = None;
    }
}

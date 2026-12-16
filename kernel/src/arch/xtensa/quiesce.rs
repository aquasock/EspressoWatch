//! Holds the other core in internal RAM while this one uses the flash chip or
//! flushes the caches.
//!
//! Both cores run from flash and PSRAM through shared caches. While an SPI1
//! flash operation or a cache flush is in progress, neither core may fetch or
//! load through them: what comes back can be garbage, and it was executed as an
//! IllegalInstruction. ESP-IDF states the rule and follows it by making the
//! other core spin in IRAM.
//!
//! Stopping the other core with the RTC stall bits is not equivalent and was
//! tried first. It freezes the core wherever it happens to be, and launching
//! programs while the emulator drew still ended in an IllegalInstruction at a
//! correct instruction. Here the held core stops itself, at a point of its own
//! choosing, and says so before anything is touched.
//!
//! The request reaches a core in one of two ways: a level-1 interrupt, or
//! [`poll`] from inside a lock wait. The second is what rules out deadlock. The
//! requester usually holds a kernel `Mutex`, and a core waiting for that same
//! mutex has interrupts masked and would never take the interrupt.

#[cfg(feature = "smp")]
pub use imp::{init_this_core, interrupt_core0, poll, with_other_core_held};

#[cfg(not(feature = "smp"))]
#[inline(always)]
pub fn poll() {}

#[cfg(not(feature = "smp"))]
#[inline(always)]
pub fn with_other_core_held<R>(f: impl FnOnce() -> R) -> R {
    f()
}

use core::sync::atomic::{AtomicU32, Ordering};

static HOLDS: AtomicU32 = AtomicU32::new(0);
static WAIT_MAX_US: AtomicU32 = AtomicU32::new(0);

/// `(holds since boot, longest wait for the other core in microseconds)`.
pub fn stats() -> (u32, u32) {
    (HOLDS.load(Ordering::Relaxed), WAIT_MAX_US.load(Ordering::Relaxed))
}

#[cfg(feature = "smp")]
mod imp {
    use core::arch::asm;
    use core::sync::atomic::{AtomicU32, Ordering};

    use esp_hal::handler;
    use esp_hal::interrupt::software::SoftwareInterrupt;

    use super::super::interrupts;
    use super::{HOLDS, WAIT_MAX_US};
    use crate::scheduler::core_sync;

    /// Nonzero while the indexed core is asked to hold.
    static REQUEST: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];
    /// Nonzero while the indexed core is in [`hold`].
    static HELD: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];
    /// The core making the request, plus one; zero when there is none.
    static OWNER: AtomicU32 = AtomicU32::new(0);

    /// Lets this core be interrupted into a hold. Call once on each core.
    pub fn init_this_core() {
        unsafe {
            if core_sync::current_core_id() == 0 {
                SoftwareInterrupt::<2>::steal().set_interrupt_handler(hold_core0);
            } else {
                SoftwareInterrupt::<3>::steal().set_interrupt_handler(hold_core1);
            }
        }
    }

    /// Interrupts core 0 without asking it to hold, so it passes through the
    /// reschedule check at the end of its interrupt handler.
    pub fn interrupt_core0() {
        unsafe { SoftwareInterrupt::<2>::steal() }.raise();
    }

    #[handler]
    fn hold_core0() {
        unsafe { SoftwareInterrupt::<2>::steal() }.reset();
        poll();
    }

    #[handler]
    fn hold_core1() {
        unsafe { SoftwareInterrupt::<3>::steal() }.reset();
        poll();
    }

    /// Holds here if the other core has asked for it; otherwise returns at once.
    ///
    /// Must not be called inside esp-hal's `critical_section`: the requester
    /// takes that lock while this core is held.
    #[inline(always)]
    pub fn poll() {
        let me = core_sync::current_core_id();
        if REQUEST[me].load(Ordering::Relaxed) != 0 {
            hold(REQUEST[me].as_ptr(), HELD[me].as_ptr());
        }
    }

    /// Acknowledges, then spins until released.
    ///
    /// In RAM, and one block using only registers: between the acknowledgement
    /// and the release it must not fetch from flash or touch the stack, which
    /// may be in PSRAM.
    #[inline(never)]
    #[link_section = ".rwtext"]
    fn hold(request: *const u32, held: *mut u32) {
        unsafe {
            asm!(
                "rsil {ps}, 15",
                "movi {t}, 1",
                "memw",
                "s32i {t}, {held}, 0",
                "1:",
                "memw",
                "l32i {t}, {request}, 0",
                "bnez {t}, 1b",
                "memw",
                "s32i {t}, {held}, 0",
                "memw",
                "wsr.ps {ps}",
                "rsync",
                ps = out(reg) _,
                t = out(reg) _,
                held = in(reg) held,
                request = in(reg) request,
                options(nostack),
            );
        }
    }

    /// Runs `f` with interrupts masked here and the other core held in RAM.
    ///
    /// Keep `f` short, and take no kernel `Mutex` in it: the held core may own
    /// one.
    pub fn with_other_core_held<R>(f: impl FnOnce() -> R) -> R {
        if !core_sync::is_running() {
            return f();
        }
        let prev = interrupts::disable();
        let me = core_sync::current_core_id();
        let other = 1 - me;

        // Both cores can want this at once. The loser is held by the winner.
        while OWNER
            .compare_exchange(0, me as u32 + 1, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            poll();
        }

        let start = esp_hal::time::now();
        REQUEST[other].store(1, Ordering::SeqCst);
        unsafe {
            if other == 0 {
                SoftwareInterrupt::<2>::steal().raise();
            } else {
                SoftwareInterrupt::<3>::steal().raise();
            }
        }
        while HELD[other].load(Ordering::Acquire) == 0 {
            core::hint::spin_loop();
        }
        let waited = (esp_hal::time::now() - start).to_micros() as u32;

        let res = f();

        REQUEST[other].store(0, Ordering::Release);
        // Wait it out, or the next request could mistake this for its answer.
        while HELD[other].load(Ordering::Acquire) != 0 {
            core::hint::spin_loop();
        }
        OWNER.store(0, Ordering::Release);

        HOLDS.fetch_add(1, Ordering::Relaxed);
        WAIT_MAX_US.fetch_max(waited, Ordering::Relaxed);
        interrupts::restore(prev);
        res
    }
}

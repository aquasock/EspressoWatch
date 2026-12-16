#![allow(dead_code)]

use core::sync::atomic::{AtomicUsize, Ordering};

use esp_hal::handler;
use esp_hal::timer::systimer::SystemTimer;
use esp_hal::timer::{AnyTimer, PeriodicTimer};
use esp_hal::Blocking;

use super::sync::Mutex;

pub const TICK_HZ: u32 = 100;

type SchedTimer = PeriodicTimer<'static, Blocking>;

static PERIODIC: Mutex<Option<SchedTimer>> = Mutex::new(None);
#[cfg(feature = "smp")]
static PERIODIC1: Mutex<Option<SchedTimer>> = Mutex::new(None);

static TICK_HANDLER: AtomicUsize = AtomicUsize::new(0);

/// How many timer interrupts have been serviced.
///
/// Port diagnostic. A scheduler whose tick never fires looks exactly like a
/// scheduler whose first task blocks: nothing faults, nothing resets, and no
/// output appears. This counter is what tells the two apart.
pub static TICKS: AtomicUsize = AtomicUsize::new(0);

pub fn ticks() -> usize {
    TICKS.load(Ordering::Relaxed)
}

pub fn set_tick_handler(handler: fn()) {
    TICK_HANDLER.store(handler as usize, Ordering::SeqCst);
}

#[inline(always)]
fn invoke_tick_handler() {
    TICKS.fetch_add(1, Ordering::Relaxed);
    let ptr = TICK_HANDLER.load(Ordering::SeqCst);
    if ptr != 0 {
        let f: fn() = unsafe { core::mem::transmute::<usize, fn()>(ptr) };
        f();
    } else {
        crate::scheduler::tick();
    }
}

#[handler]
fn systimer_tick_isr() {
    if let Some(t) = PERIODIC.lock().as_mut() {
        t.clear_interrupt();
    }

    invoke_tick_handler();
}

#[cfg(feature = "smp")]
#[handler]
fn systimer_tick_isr_core1() {
    if let Some(t) = PERIODIC1.lock().as_mut() {
        t.clear_interrupt();
    }
    // Only core 0 advances the global tick counter and wakes sleepers; core 1's
    // tick is for its own slice expiry and to wake its idle loop.
    crate::scheduler::tick_core1();
}

/// Starts the 100 Hz scheduler tick on the AppCpu. Must be called from core 1;
/// the interrupt is routed to the core that enables it.
#[cfg(feature = "smp")]
pub fn init_core1() {
    if PERIODIC1.lock().is_some() {
        return;
    }

    let systimer_perif = unsafe { esp_hal::peripherals::SYSTIMER::steal() };
    let systimer = SystemTimer::new(systimer_perif);

    let alarm: AnyTimer = systimer.alarm1.into();
    let mut periodic = PeriodicTimer::new(alarm);

    periodic.set_interrupt_handler(systimer_tick_isr_core1);

    let periodo_us: u64 = 1_000_000u64 / TICK_HZ as u64;
    let _ = periodic.start(esp_hal::time::Duration::from_ticks(periodo_us));

    {
        let mut g = PERIODIC1.lock();
        *g = Some(periodic);
        if let Some(t) = g.as_mut() {
            t.enable_interrupt(true);
        }
    }
}

pub fn init() {
    if PERIODIC.lock().is_some() {
        return;
    }

    let systimer_perif = unsafe { esp_hal::peripherals::SYSTIMER::steal() };
    let systimer = SystemTimer::new(systimer_perif);

    let alarm: AnyTimer = systimer.alarm0.into();
    let mut periodic = PeriodicTimer::new(alarm);

    periodic.set_interrupt_handler(systimer_tick_isr);

    let periodo_us: u64 = 1_000_000u64 / TICK_HZ as u64;

    let _ = periodic.start(esp_hal::time::Duration::from_ticks(periodo_us));

    {
        let mut g = PERIODIC.lock();
        *g = Some(periodic);
        if let Some(t) = g.as_mut() {
            t.enable_interrupt(true);
        }
    }
}

pub static SYSTEM_TIME_OFFSET_US: Mutex<u64> = Mutex::new(0);

pub fn uptime_ms() -> u64 {
    esp_hal::time::now().duration_since_epoch().to_millis()
}

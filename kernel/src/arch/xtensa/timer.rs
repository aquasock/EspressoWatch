#![allow(dead_code)]

use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use esp_hal::handler;
use esp_hal::timer::systimer::SystemTimer;
use esp_hal::timer::{AnyTimer, PeriodicTimer};
use esp_hal::Blocking;
use esp_hal::xtensa_lx_rt::exception::Context;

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

pub static CORE0_PC: AtomicU32 = AtomicU32::new(0);
pub static CORE0_PS: AtomicU32 = AtomicU32::new(0);
pub static CORE0_A0: AtomicU32 = AtomicU32::new(0);
pub static CORE0_A1: AtomicU32 = AtomicU32::new(0);
pub static PROGRESS: AtomicU32 = AtomicU32::new(0);

pub fn progress() {
    PROGRESS.fetch_add(1, Ordering::Relaxed);
}

fn systimer_tick_isr(save_frame: &mut Context) {
    crate::arch::xtensa::debug_exc::dbg_bytes(b".");
    if let Some(t) = PERIODIC.lock().as_mut() {
        t.clear_interrupt();
    }
    CORE0_PC.store(save_frame.PC, Ordering::Relaxed);
    CORE0_PS.store(save_frame.PS, Ordering::Relaxed);
    CORE0_A0.store(save_frame.A0, Ordering::Relaxed);
    CORE0_A1.store(save_frame.A1, Ordering::Relaxed);

    invoke_tick_handler();
}

#[cfg(feature = "smp")]
#[handler]
fn systimer_tick_isr_core1() {
    // DIAG E3: raw tick marker + clear via PAC, no locks, no state.
    let st = unsafe { &*esp_hal::peripherals::SYSTIMER::PTR };
    st.int_clr().write(|w| w.target1().clear_bit_by_one());
    crate::arch::xtensa::debug_exc::dbg_bytes(b":");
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

    // Install our context-aware handler manually: the `#[handler]` const type
    // is a zero-argument fn, but esp-hal's dispatch calls handlers as
    // `fn(&mut Context)`.
    unsafe {
        let f: fn(&mut Context) = systimer_tick_isr;
        let raw: unsafe extern "C" fn() = core::mem::transmute(f);
        esp_hal::interrupt::bind_interrupt(
            esp_hal::peripherals::Interrupt::SYSTIMER_TARGET0,
            raw,
        );
        let _ = esp_hal::interrupt::enable(
            esp_hal::peripherals::Interrupt::SYSTIMER_TARGET0,
            esp_hal::interrupt::Priority::Priority1,
        );
    }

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

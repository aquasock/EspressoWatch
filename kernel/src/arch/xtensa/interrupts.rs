#![allow(dead_code)]

use core::arch::asm;

const CRITICAL_INTLEVEL: u32 = 15;

pub fn init() {
    let _vecbase_actual = read_vecbase();
}

extern "C" {
    fn handle_interrupts(level: u32, save_frame: &mut esp_hal::xtensa_lx_rt::exception::Context);
}

#[no_mangle]
#[link_section = ".rwtext"]
unsafe extern "C" fn __level_1_interrupt(
    level: u32,
    save_frame: &mut esp_hal::xtensa_lx_rt::exception::Context,
) {
    // Mask every interrupt level for the whole handler.
    //
    // The exception entry assembly sets PS.INTLEVEL to 1 before calling this,
    // which leaves esp-wifi's own level-2 timeslice timer and level-3
    // Software1 yield handler enabled. Either of those can then nest inside a
    // level-1 handler (the systimer tick, the BLE radio ISRs) and switch
    // esp-wifi's task context through its trap frame while this handler's
    // windows are live on the interrupted stack -- corrupting its return
    // address or data pointers, which showed up as an intermittent
    // IllegalInstruction in semphr_take and a LoadProhibited in the BLE scan
    // ISR during bring-up. `__exception` already runs at INTLEVEL 3 for the
    // same reason. The interrupted PS comes back from the trap frame when the
    // assembly runs `RESTORE_CONTEXT` and `rfe`, so there is nothing to restore
    // here, including when `preempt_switch` swaps in another task's frame.
    let _ = disable();

    crate::scheduler::note_isr_sp(save_frame.A1 as usize);
    handle_interrupts(level, save_frame);

    if crate::scheduler::need_resched() {
        crate::scheduler::preempt_switch(save_frame);
    }
    if crate::scheduler::core_sync::current_core_id() == 0 {
        let _ = crate::scheduler::process::check_signals(save_frame);
    }
}

#[inline(always)]
pub fn disable() -> u32 {
    let ps_previo: u32;

    unsafe {
        asm!("rsil {0}, 15", out(reg) ps_previo, options(nostack));
    }
    ps_previo
}

#[inline(always)]
pub fn restore(state: u32) {
    unsafe {
        asm!(
            "wsr.ps {0}",
            "rsync",
            in(reg) state,
            options(nostack),
        );
    }
}

#[inline]
pub fn critical_section<F, R>(f: F) -> R
where
    F: FnOnce() -> R,
{
    let estado = disable();
    let resultado = f();
    restore(estado);
    resultado
}

#[inline(always)]
fn read_vecbase() -> u32 {
    let vecbase: u32;

    unsafe {
        asm!("rsr.vecbase {0}", out(reg) vecbase, options(nostack, nomem, preserves_flags));
    }
    vecbase
}

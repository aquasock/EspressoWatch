use core::sync::atomic::{AtomicBool, Ordering};

use esp_hal::xtensa_lx_rt::exception::{Context, ExceptionCause};

const SYSCALL_INSN_LEN: u32 = 3;

extern "C" {

    fn __user_exception(cause: ExceptionCause, save_frame: &mut Context);
}

/// Set while the indexed core is handling a fault.
static FAULTING: [AtomicBool; 2] = [AtomicBool::new(false), AtomicBool::new(false)];

/// Stops this core after a fault inside the fault handler.
///
/// Handling it would fault again at the same place, and each round pushes a
/// frame. That once ran down through 360 KB of internal RAM, overwrote the
/// scheduler lock and took the other core with it. Everything here is in RAM,
/// because the code in flash may be what is unreadable. The other core soon
/// needs this one for a flash operation, stops too, and the watchdog resets.
#[inline(never)]
#[link_section = ".rwtext"]
unsafe fn stop_after_nested_fault(pc: u32) -> ! {
    const CONF: *mut u32 = 0x6003_8004 as *mut u32;
    const FIFO: *mut u32 = 0x6003_8000 as *mut u32;
    core::arch::asm!("rsil {0}, 15", out(reg) _, options(nostack));
    // "\n!F" then the PC in hex, a byte at a time: a string would be in flash.
    let mut i = 0u32;
    while i < 12 {
        let c = match i {
            0 | 11 => 0x0A,
            1 => 0x21,
            2 => 0x46,
            _ => {
                let d = (pc >> (28 - (i - 3) * 4)) & 0xF;
                if d < 10 { 0x30 + d } else { 0x57 + d }
            }
        };
        let mut tries = 100_000u32;
        while CONF.read_volatile() & 2 == 0 && tries > 0 {
            tries -= 1;
        }
        FIFO.write_volatile(c);
        i += 1;
    }
    CONF.write_volatile(1);
    loop {
        core::arch::asm!("nop", options(nomem, nostack));
    }
}

#[no_mangle]
#[link_section = ".rwtext"]
unsafe extern "C" fn __exception(cause: ExceptionCause, save_frame: &mut Context) {
    if cause == ExceptionCause::Syscall {
        let num = save_frame.A2 as usize;
        let args = [
            save_frame.A3 as usize,
            save_frame.A4 as usize,
            save_frame.A5 as usize,
            save_frame.A6 as usize,
            save_frame.A7 as usize,
            save_frame.A8 as usize,
        ];
        let ret = crate::syscall::dispatch(num, &args, save_frame as *mut Context);

        if !crate::scheduler::take_restart_syscall() {
            save_frame.A2 = ret as u32;
            save_frame.PC = save_frame.PC.wrapping_add(SYSCALL_INSN_LEN);
        }

        if crate::scheduler::need_resched() {
            crate::scheduler::preempt_switch(save_frame);
        }

        let _ = crate::scheduler::process::check_signals(save_frame);
        return;
    }

    let core = crate::scheduler::core_sync::current_core_id();
    if FAULTING[core].swap(true, Ordering::Relaxed) {
        stop_after_nested_fault(save_frame.PC);
    }

    if crate::scheduler::current_task_is_user()
        && crate::mm::psram_exec::is_ibus(save_frame.PC, 1)
    {
        let mut excvaddr: u32 = 0;
        unsafe {
            core::arch::asm!("rsr {}, excvaddr", out(reg) excvaddr, options(nomem, nostack));
        }
        let raw_cause = cause as u8;
        let sig: u8 = match raw_cause {
            0 | 8 => 4,  // IllegalInstruction / Privileged -> SIGILL
            6 => 8,      // IntegerDivideByZero -> SIGFPE
            9 | 3 => 7,  // Alignment / LoadStoreError -> SIGBUS
            _ => 11,     // LoadProhibited (28) / StoreProhibited (29) / etc. -> SIGSEGV
        };
        let (pid, uid, name) = crate::scheduler::process::fault_caller_info();
        crate::coredump::record_fault(
            pid,
            uid,
            &name,
            sig,
            raw_cause,
            save_frame.PC,
            excvaddr,
            save_frame.A1,
            save_frame.A2,
            save_frame.A3,
        );
        crate::klog::log_msg(&alloc::format!(
            "coredump: pid={} ({}) sig={} cause={} pc=0x{:08x} vaddr=0x{:08x}",
            pid, name, sig, raw_cause, save_frame.PC, excvaddr
        ));
        crate::scheduler::process::terminate_current_on_fault(128 + (sig as i32));
        FAULTING[core].store(false, Ordering::Relaxed);
        crate::scheduler::preempt_switch(save_frame);
        return;
    }

    __user_exception(cause, save_frame);
}

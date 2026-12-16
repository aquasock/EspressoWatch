#![allow(dead_code)]

use core::fmt::Write as _;
use esp_hal::xtensa_lx_rt::exception::{Context, ExceptionCause};

// Raw USB-Serial-JTAG writer that takes no lock. The panic path can be entered
// while the allocator's critical section is held, where the normal printer's
// critical_section::with would deadlock and print nothing.
const SERIAL_JTAG_FIFO_REG: usize = 0x6003_8000;
const SERIAL_JTAG_CONF_REG: usize = 0x6003_8004;

fn fifo_flush() {
    unsafe { (SERIAL_JTAG_CONF_REG as *mut u32).write_volatile(0b001) };
}

fn fifo_full() -> bool {
    unsafe { (SERIAL_JTAG_CONF_REG as *const u32).read_volatile() & 0b010 == 0b000 }
}

fn fifo_write(byte: u8) {
    unsafe { (SERIAL_JTAG_FIFO_REG as *mut u32).write_volatile(byte as u32) };
}

fn raw_write(bytes: &[u8]) {
    for &b in bytes {
        let mut timeout = 50_000usize;
        while fifo_full() {
            if timeout == 0 {
                fifo_flush();
                return;
            }
            timeout -= 1;
        }
        fifo_write(b);
    }
    fifo_flush();
}

pub fn dbg_bytes(bytes: &[u8]) {
    raw_write(bytes);
}

pub fn dbg_hex(tag: &[u8], v: u32) {
    let mut b = [0u8; 64];
    let mut n = 0usize;
    for &c in tag {
        if n < 60 {
            b[n] = c;
            n += 1;
        }
    }
    if n < 60 {
        b[n] = b'0';
        n += 1;
    }
    if n < 60 {
        b[n] = b'x';
        n += 1;
    }
    for i in 0..8 {
        if n < 60 {
            let d = ((v >> (28 - i * 4)) & 0xf) as u8;
            b[n] = if d < 10 { b'0' + d } else { b'a' + d - 10 };
            n += 1;
        }
    }
    raw_write(&b[..n]);
}

static mut OUT_BUF: [u8; 8192] = [0; 8192];

struct Out {
    len: usize,
}

impl Out {
    fn new() -> Self {
        Self { len: 0 }
    }
    fn byte(&mut self, b: u8) {
        if self.len < 8192 {
            unsafe { OUT_BUF[self.len] = b };
            self.len += 1;
        }
    }
    fn s(&mut self, s: &[u8]) {
        for &b in s {
            self.byte(b);
        }
    }
    fn hex(&mut self, v: u32) {
        for i in (0..8).rev() {
            let d = ((v >> (i * 4)) & 0xf) as u8;
            self.byte(if d < 10 { b'0' + d } else { b'a' + d - 10 });
        }
    }
    fn dec(&mut self, mut v: u32) {
        let mut tmp = [0u8; 10];
        let mut n = 0usize;
        if v == 0 {
            self.byte(b'0');
            return;
        }
        while v > 0 && n < 10 {
            tmp[n] = b'0' + (v % 10) as u8;
            v /= 10;
            n += 1;
        }
        while n > 0 {
            n -= 1;
            self.byte(tmp[n]);
        }
    }
    fn flush(&self) {
        unsafe { raw_write(&OUT_BUF[..self.len]) };
    }
}

impl core::fmt::Write for Out {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.s(s.as_bytes());
        Ok(())
    }
}

fn core_char() -> u8 {
    match esp_hal::Cpu::current() {
        esp_hal::Cpu::ProCpu => b'0',
        esp_hal::Cpu::AppCpu => b'1',
    }
}

#[no_mangle]
#[link_section = ".rwtext"]
pub unsafe extern "C" fn __user_exception(cause: ExceptionCause, f: &mut Context) {
    let mut o = Out::new();
    o.s(b"\n!!EXC core=");
    o.byte(core_char());
    o.s(b" cause=");
    o.hex(cause as u32);
    o.s(b" pc=");
    o.hex(f.PC);
    o.s(b" ps=");
    o.hex(f.PS);
    o.s(b" a0=");
    o.hex(f.A0);
    o.s(b" a1=");
    o.hex(f.A1);
    o.s(b" a2=");
    o.hex(f.A2);
    o.s(b" a3=");
    o.hex(f.A3);
    o.s(b" excause=");
    o.hex(f.EXCCAUSE);
    o.s(b" vaddr=");
    o.hex(f.EXCVADDR);
    o.flush();
    loop {
        core::hint::spin_loop();
    }
}

#[panic_handler]
fn panic_handler(info: &core::panic::PanicInfo) -> ! {
    let mut o = Out::new();
    o.s(b"\n!!PANIC core=");
    o.byte(core_char());
    if let Some(loc) = info.location() {
        o.s(b" at ");
        let f = loc.file().as_bytes();
        let start = if f.len() > 56 { f.len() - 56 } else { 0 };
        o.s(&f[start..]);
        o.s(b":");
        o.dec(loc.line());
        o.s(b":");
        o.dec(loc.column());
    }
    o.s(b"\n!!MSG ");
    let _ = write!(o, "{}", info.message());
    o.s(b"\n");
    let sp: u32;
    unsafe { core::arch::asm!("mov {0}, a1", out(reg) sp, options(nostack)) };
    o.s(b"sp=");
    o.hex(sp);
    o.s(b"\n");
    // With -C force-frame-pointers, a7 holds the FP and the return address sits
    // at fp-4, previous fp at fp-12.
    let mut fp = sp;
    for i in 0..10 {
        let valid = fp >= 0x3c00_0000 && fp < 0x3fe0_0000 && (fp & 3) == 0;
        if !valid {
            break;
        }
        unsafe {
            let ra = core::ptr::read_volatile((fp.wrapping_sub(4)) as *const u32);
            let nfp = core::ptr::read_volatile((fp.wrapping_sub(12)) as *const u32);
            o.s(b"fp[");
            o.dec(i as u32);
            o.s(b"] ra=");
            o.hex(ra);
            o.s(b" next=");
            o.hex(nfp);
            o.s(b"\n");
            if nfp <= fp || nfp == fp || nfp >= 0x4000_0000 {
                break;
            }
            fp = nfp;
        }
    }
    // Heuristic return-address scan: any word in kernel code ranges.
    o.s(b"!!SCAN\n");
    let mut addr = sp & !3;
    let end = sp.saturating_add(16 * 1024);
    let mut count = 0usize;
    while addr < end && count < 96 {
        let w = unsafe { core::ptr::read_volatile(addr as *const u32) };
        let code = (w >= 0x4200_0000 && w < 0x4218_0000)
            || (w >= 0x4037_8000 && w < 0x4039_0000)
            || (w >= 0x4000_0000 && w < 0x4006_0000);
        if code {
            o.s(b"!!S ");
            o.hex(w);
            o.s(b" at ");
            o.hex(addr);
            o.s(b"\n");
            count += 1;
        }
        addr += 4;
    }
    o.s(b"!!PANICEND\n");
    o.flush();
    loop {
        core::hint::spin_loop();
    }
}

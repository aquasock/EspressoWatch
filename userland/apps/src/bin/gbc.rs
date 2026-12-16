#![no_std]
#![no_main]

//! `gbc` — Game Boy / Game Boy Color emulator on the watch.
//!
//! Runs the vendored Rust gnuboy core in userland, maps the 160x144 frame 2x
//! into the shared framebuffer (320x288, top-aligned), presents it as one band,
//! and samples `/dev/touch0` for on-screen controls.

extern crate alloc;

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use gnuboy_core::{Gnuboy, HwType, VideoFormat};
use libc::{
    arg, close, gettimeofday, ioctl, open, prefer_internal_heap, read, seek, sleep_ms, timeval,
    uptime_ms, write, O_RDONLY,
};

const FBIO_GET_VSCREENINFO: u32 = 0x4600;
const FBIO_CLEAR: u32 = 0x4601;
const FBIO_PRESENT: u32 = 0x4604;
const FBIO_MAP: u32 = 0x4607;
const FBIO_PRESENT_SCALED: u32 = 0x4609;
const WLAN_EMU_MODE: u32 = 5;

#[repr(C)]
struct FbScaled {
    src: u32,
    width: u32,
    height: u32,
    x: u32,
    y: u32,
    scale: u32,
}

#[repr(C)]
struct FbMap {
    addr: u32,
    width: u32,
    height: u32,
    stride: u32,
}

struct Fb {
    fd: i32,
    width: usize,
    height: usize,
}

impl Fb {
    fn open() -> Option<Fb> {
        let fd = open("/dev/fb0", 3 /* O_RDWR */);
        if fd < 0 {
            return None;
        }
        let fd = fd as i32;
        let info = ioctl(fd, FBIO_GET_VSCREENINFO, 0);
        if info < 0 {
            close(fd);
            return None;
        }
        let width = (info as usize) >> 16;
        let height = (info as usize) & 0xFFFF;
        let mut map = FbMap { addr: 0, width: 0, height: 0, stride: 0 };
        if ioctl(fd, FBIO_MAP, &mut map as *mut FbMap as usize) < 0 || map.addr == 0 {
            close(fd);
            return None;
        }
        Some(Fb { fd, width, height })
    }
    fn width(&self) -> usize { self.width }
    fn height(&self) -> usize { self.height }
    fn clear(&self) { let _ = ioctl(self.fd, FBIO_CLEAR, 0); }
    fn present(&self) { let _ = ioctl(self.fd, FBIO_PRESENT, 0); }
    fn present_scaled(&self, src: *const u16, w: usize, h: usize, x: usize, y: usize, scale: usize) {
        let req = FbScaled {
            src: src as u32,
            width: w as u32,
            height: h as u32,
            x: x as u32,
            y: y as u32,
            scale: scale as u32,
        };
        let _ = ioctl(self.fd, FBIO_PRESENT_SCALED, &req as *const FbScaled as usize);
    }
}

const TOUCH_IOC_LAST: u32 = 0x4903;

const PAD_RIGHT: u8 = 0x01;
const PAD_LEFT: u8 = 0x02;
const PAD_UP: u8 = 0x04;
const PAD_DOWN: u8 = 0x08;
const PAD_A: u8 = 0x10;
const PAD_B: u8 = 0x20;
const PAD_SELECT: u8 = 0x40;
const PAD_START: u8 = 0x80;

// The compiler emits calls to these for slice and vector operations. The
// default compiler-builtins versions are several hundred bytes each; these
// byte loops are small enough to keep the emulator inside the 32 KB text slot.
// Volatile accesses keep the optimizer from turning the loops back into calls
// to themselves.
#[inline(always)]
unsafe fn copy_bytes(dst: *mut u8, src: *const u8, n: usize) {
    let mut d = dst;
    let mut s = src;
    let mut rem = n;
    if rem >= 8 && (((d as usize) ^ (s as usize)) & 3) == 0 {
        while ((d as usize) & 3) != 0 && rem > 0 {
            core::ptr::write_volatile(d, core::ptr::read_volatile(s));
            d = d.add(1);
            s = s.add(1);
            rem -= 1;
        }
        while rem >= 4 {
            let v = core::ptr::read_volatile(s as *const u32);
            core::ptr::write_volatile(d as *mut u32, v);
            d = d.add(4);
            s = s.add(4);
            rem -= 4;
        }
    }
    while rem >= 4 {
        let b0 = core::ptr::read_volatile(s);
        let b1 = core::ptr::read_volatile(s.add(1));
        let b2 = core::ptr::read_volatile(s.add(2));
        let b3 = core::ptr::read_volatile(s.add(3));
        core::ptr::write_volatile(d, b0);
        core::ptr::write_volatile(d.add(1), b1);
        core::ptr::write_volatile(d.add(2), b2);
        core::ptr::write_volatile(d.add(3), b3);
        d = d.add(4);
        s = s.add(4);
        rem -= 4;
    }
    while rem > 0 {
        core::ptr::write_volatile(d, core::ptr::read_volatile(s));
        d = d.add(1);
        s = s.add(1);
        rem -= 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn memcpy(dst: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    copy_bytes(dst, src, n);
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memmove(dst: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    if (dst as usize) < (src as usize) {
        copy_bytes(dst, src, n);
    } else if (dst as usize) > (src as usize) {
        let mut i = n;
        while i >= 4 {
            i -= 4;
            let b0 = core::ptr::read_volatile(src.add(i));
            let b1 = core::ptr::read_volatile(src.add(i + 1));
            let b2 = core::ptr::read_volatile(src.add(i + 2));
            let b3 = core::ptr::read_volatile(src.add(i + 3));
            core::ptr::write_volatile(dst.add(i), b0);
            core::ptr::write_volatile(dst.add(i + 1), b1);
            core::ptr::write_volatile(dst.add(i + 2), b2);
            core::ptr::write_volatile(dst.add(i + 3), b3);
        }
        while i > 0 {
            i -= 1;
            core::ptr::write_volatile(dst.add(i), core::ptr::read_volatile(src.add(i)));
        }
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memset(dst: *mut u8, c: i32, n: usize) -> *mut u8 {
    let b = c as u8;
    let mut p = dst;
    let mut rem = n;
    while rem > 0 && ((p as usize) & 3) != 0 {
        core::ptr::write_volatile(p, b);
        p = p.add(1);
        rem -= 1;
    }
    let word = (b as u32) | ((b as u32) << 8) | ((b as u32) << 16) | ((b as u32) << 24);
    while rem >= 4 {
        core::ptr::write_volatile(p as *mut u32, word);
        p = p.add(4);
        rem -= 4;
    }
    while rem > 0 {
        core::ptr::write_volatile(p, b);
        p = p.add(1);
        rem -= 1;
    }
    dst
}

fn out(s: &str) {
    let _ = write(1, s.as_bytes());
}
fn out_num(mut v: u32) {
    let mut buf = [0u8; 20];
    let mut i = 20usize;
    if v == 0 {
        i -= 1;
        buf[i] = b'0';
    }
    while v > 0 {
        i -= 1;
        buf[i] = b'0' + (v % 10) as u8;
        v /= 10;
    }
    let _ = write(1, &buf[i..]);
}
fn out_line(label: &str, a: u32, mid: &str, b: u32, tail: &str) {
    out(label);
    out_num(a);
    out(mid);
    out_num(b);
    out(tail);
}
fn now_us() -> u32 {
    let mut tv = timeval { tv_sec: 0, tv_usec: 0 };
    gettimeofday(&mut tv);
    (tv.tv_sec as u32)
        .wrapping_mul(1_000_000)
        .wrapping_add(tv.tv_usec as u32)
}

const GB_W: usize = 160;
const GB_H: usize = 144;
const SCALE: usize = 2;
const DST_W: usize = GB_W * SCALE;
const DST_H: usize = GB_H * SCALE;
const TARGET_FPS: usize = 60;

fn poll_touch(fd: i32) -> u8 {
    if fd < 0 {
        return 0;
    }
    let v = ioctl(fd, TOUCH_IOC_LAST, 0);
    if v < 0 {
        return 0;
    }
    let v = v as usize;
    if (v >> 20) & 1 == 0 {
        return 0;
    }
    let x = ((v >> 10) & 0x3FF) as i32;
    let y = (v & 0x3FF) as i32;
    let mut bits = 0u8;

    // The framebuffer sits at panel (45,45) inside the 410x502 glass, and the
    // 320x288 game image is top-aligned in the 320x400 framebuffer, so it spans
    // panel rows 45..332. D-pad: left third of the game image, four triangular
    // quadrants around the centre, with a 20-pixel dead zone.
    if x >= 45 && x <= 145 && y >= 45 && y <= 332 {
        let dx = x - 95;
        let dy = y - 189;
        if dx * dx + dy * dy > 20 * 20 {
            bits |= if dx.abs() > dy.abs() {
                if dx < 0 { PAD_LEFT } else { PAD_RIGHT }
            } else {
                if dy < 0 { PAD_UP } else { PAD_DOWN }
            };
        }
    }

    // A/B: right third of the game image, split vertically: B on the left half,
    // A on the right half.
    if x >= 250 && x <= 364 && y >= 45 && y <= 332 {
        bits |= if x >= 307 { PAD_A } else { PAD_B };
    }

    // Select/Start: the strip under the game image (framebuffer rows 288..399,
    // panel rows 333..444), which the game itself does not occupy.
    if x >= 45 && x <= 364 && y >= 333 && y <= 444 {
        bits |= if x < 205 { PAD_SELECT } else { PAD_START };
    }

    bits
}

fn load_file(path: &str) -> Result<Vec<u8>, ()> {
    let fd = open(path, O_RDONLY);
    if fd < 0 {
        out("gbc: open rom failed\n");
        return Err(());
    }
    let end = seek(fd as i32, 0, 2);
    if end < 0 {
        out("gbc: seek rom failed\n");
        close(fd as i32);
        return Err(());
    }
    let size = end as usize;
    if size < 0x150 || size > 8 * 1024 * 1024 {
        out("gbc: bad cartridge size\n");
        close(fd as i32);
        return Err(());
    }
    if seek(fd as i32, 0, 0) < 0 {
        close(fd as i32);
        return Err(());
    }
    let mut data = vec![0u8; size];
    let mut off = 0usize;
    while off < size {
        let n = read(fd as i32, &mut data[off..]);
        if n <= 0 {
            out("gbc: read failed\n");
            close(fd as i32);
            return Err(());
        }
        off += n as usize;
    }
    close(fd as i32);
    Ok(data)
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    if argc < 2 {
        out("usage: gbc <rom> [frames]\n");
        return 2;
    }
    let path = unsafe { arg(argv, 1) };
    let max_frames: u32 = if argc > 2 {
        unsafe { arg(argv, 2) }.parse::<u32>().unwrap_or(0)
    } else {
        0
    };

    // gnuboy's hot state (wram, vram, frame, struct) is far faster in internal
    // SRAM than in PSRAM; the 1 MiB ROM and cart RAM still fall back to PSRAM.
    prefer_internal_heap();

    let load_start = uptime_ms();
    let rom = match load_file(path) {
        Ok(r) => r,
        Err(()) => return 1,
    };
    out_line("gbc: loaded ", rom.len() as u32, " bytes in ", (uptime_ms() - load_start) as u32, " ms\n");

    let mut gb = Box::new(Gnuboy::new(VideoFormat::Rgb565Be, 44100));
    gb.set_hwtype(HwType::Cgb);
    gb.set_palette(35);
    match gb.load_rom(rom) {
        Ok(()) => {}
        Err(code) => {
            out("gbc: rom rejected ");
            out_num((-code) as u32);
            out("\n");
            return 1;
        }
    }
    gb.reset(true);
    let mode = gb.hwtype();

    let fb = match Fb::open() {
        Some(f) => f,
        None => {
            out("gbc: no mapped /dev/fb0\n");
            return 1;
        }
    };
    let fb_w = fb.width();
    let fb_h = fb.height();
    if fb_w < DST_W || fb_h < DST_H {
        out("gbc: framebuffer too small\n");
        return 1;
    }
    let x0 = (fb_w - DST_W) / 2;
    let y0 = 0usize;

    let touch_fd = open("/dev/touch0", O_RDONLY) as i32;

    out(if mode == HwType::Cgb as u8 { "gbc: CGB mode, image " } else { "gbc: DMG mode, image " });
    out_num(DST_W as u32);
    out("x");
    out_num(DST_H as u32);
    out("\n");

    // Clear the console text out of the frame and push the whole frame once,
    // so the top and bottom letterbox rows do not keep showing the old console.
    fb.clear();
    fb.present();

    // Park Wi-Fi, Reticulum and the background services for the run. BLE stays
    // up; the kernel restores everything when this process exits or is killed.
    let emu_fd = open("/dev/wlan0", O_RDONLY) as i32;
    if emu_fd >= 0 {
        let _ = ioctl(emu_fd, WLAN_EMU_MODE, 1);
    }

    let start = uptime_ms();
    let mut frames: u32 = 0;
    let mut touch_us: u32 = 0;
    let mut emu_us: u32 = 0;
    let mut present_us: u32 = 0;

    loop {
        let t0 = now_us();
        gb.set_pad(poll_touch(touch_fd));
        let t1 = now_us();
        gb.run_frame(true);
        let t2 = now_us();
        fb.present_scaled(gb.frame().as_ptr(), GB_W, GB_H, x0, y0, SCALE);
        let t4 = now_us();
        frames += 1;

        touch_us = touch_us.wrapping_add(t1.wrapping_sub(t0));
        emu_us = emu_us.wrapping_add(t2.wrapping_sub(t1));
        present_us = present_us.wrapping_add(t4.wrapping_sub(t2));

        if frames % 120 == 0 {
            out_line("gbc: f=", frames, " emu_us=", emu_us, "\n");
            out_line("gbc: pres_us=", present_us, " touch_us=", touch_us, "\n");
            touch_us = 0;
            emu_us = 0;
            present_us = 0;
        }

        if max_frames != 0 && frames >= max_frames {
            break;
        }

        // Pace to 60 Hz with millisecond granularity.
        let target = start + ((frames as usize) * 1000) / TARGET_FPS;
        let now = uptime_ms();
        if target > now {
            sleep_ms(target - now);
        }
    }

    if emu_fd >= 0 {
        let _ = ioctl(emu_fd, WLAN_EMU_MODE, 0);
        close(emu_fd);
    }
    let elapsed = uptime_ms().saturating_sub(start);
    out_line("gbc: done ", frames, " frames in ", elapsed as u32, " ms\n");
    0
}

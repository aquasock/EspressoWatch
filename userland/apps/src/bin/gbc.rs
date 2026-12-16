#![no_std]
#![no_main]

//! `gbc` — Game Boy / Game Boy Color emulator on the watch.
//!
//! Runs the vendored MagenBoy core in userland, maps the 160x144 frame 2x into
//! the shared framebuffer (320x288, top-aligned), presents it as one band, and
//! samples `/dev/touch0` for on-screen controls.

extern crate alloc;

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, AtomicU8, Ordering};

use libc::{
    arg, close, gettimeofday, ioctl, open, read, seek, sleep_ms, timeval, uptime_ms, write,
    O_RDONLY,
};

const FBIO_GET_VSCREENINFO: u32 = 0x4600;
const FBIO_CLEAR: u32 = 0x4601;
const FBIO_PRESENT: u32 = 0x4604;
const FBIO_PRESENT_BAND: u32 = 0x4608;
const FBIO_MAP: u32 = 0x4607;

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
    addr: usize,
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
        Some(Fb { fd, width, height, addr: map.addr as usize })
    }
    fn width(&self) -> usize { self.width }
    fn height(&self) -> usize { self.height }
    fn address(&self) -> usize { self.addr }
    fn clear(&self) { let _ = ioctl(self.fd, FBIO_CLEAR, 0); }
    fn present(&self) { let _ = ioctl(self.fd, FBIO_PRESENT, 0); }
    fn present_band(&self, y: usize, h: usize) {
        let _ = ioctl(self.fd, FBIO_PRESENT_BAND, ((y & 0xFFFF) << 16) | (h & 0xFFFF));
    }
}
use magenboy_core::apu::audio_device::StereoSample;
use magenboy_core::keypad::button::Button;
use magenboy_core::keypad::joypad::Joypad;
use magenboy_core::keypad::joypad_provider::JoypadProvider;
use magenboy_core::machine::mbc_initializer::initialize_mbc;
use magenboy_core::ppu::gfx_device::{GfxDevice, Pixel};
use magenboy_core::{AudioDevice, GameBoy, Mode};

const TOUCH_IOC_LAST: u32 = 0x4903;

// The compiler emits calls to these for slice and vector operations. The
// default compiler-builtins versions are several hundred bytes each; these
// byte loops are small enough to keep the emulator inside the 32 KB text slot.
// Volatile accesses keep the optimizer from turning the loops back into calls
// to themselves.
#[no_mangle]
pub unsafe extern "C" fn memcpy(dst: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    let mut i = 0usize;
    while i < n {
        core::ptr::write_volatile(dst.add(i), core::ptr::read_volatile(src.add(i)));
        i += 1;
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memmove(dst: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    if (dst as usize) < (src as usize) {
        let mut i = 0usize;
        while i < n {
            core::ptr::write_volatile(dst.add(i), core::ptr::read_volatile(src.add(i)));
            i += 1;
        }
    } else if (dst as usize) > (src as usize) {
        let mut i = n;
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
    let mut i = 0usize;
    while i < n {
        core::ptr::write_volatile(dst.add(i), b);
        i += 1;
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

static BLIT_US: AtomicU32 = AtomicU32::new(0);

const GB_W: usize = 160;
const GB_H: usize = 144;
const SCALE: usize = 2;
const DST_W: usize = GB_W * SCALE;
const DST_H: usize = GB_H * SCALE;
const TARGET_FPS: usize = 60;

static PAD_BITS: AtomicU8 = AtomicU8::new(0);

fn bit(b: Button) -> u8 {
    1 << (b as u8)
}

struct Pad;
impl JoypadProvider for Pad {
    fn provide(&mut self, joypad: &mut Joypad) {
        let bits = PAD_BITS.load(Ordering::Relaxed);
        let mut i = 0;
        while i < joypad.buttons.len() {
            joypad.buttons[i] = bits & (1 << i) != 0;
            i += 1;
        }
    }
}

struct NoAudio;
impl AudioDevice for NoAudio {
    fn push_buffer(&mut self, _buffer: &[StereoSample]) {}
}

struct Gfx {
    fb: *mut u8,
    stride: usize,
    x0: usize,
    y0: usize,
}

impl GfxDevice for Gfx {
    fn swap_buffer(&mut self, buffer: &[Pixel; GB_H * GB_W]) {
        let t0 = now_us();
        let mut sy = 0usize;
        while sy < GB_H {
            let row = &buffer[sy * GB_W..(sy + 1) * GB_W];
            let mut sx = 0usize;
            while sx < GB_W {
                // The panel framebuffer stores RGB565 big-endian bytes; on this
                // little-endian CPU a byte-swapped u16 store writes them in order.
                let p = row[sx].swap_bytes();
                let x = self.x0 + sx * SCALE;
                let mut dy = 0usize;
                while dy < SCALE {
                    let y = self.y0 + sy * SCALE + dy;
                    let off = y * self.stride + x * 2;
                    unsafe {
                        let dst = self.fb.add(off) as *mut u16;
                        core::ptr::write_unaligned(dst, p);
                        core::ptr::write_unaligned(dst.add(1), p);
                    }
                    dy += 1;
                }
                sx += 1;
            }
            sy += 1;
        }
        BLIT_US.fetch_add(now_us().wrapping_sub(t0), Ordering::Relaxed);
    }
}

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
            let b = if dx.abs() > dy.abs() {
                if dx < 0 { Button::Left } else { Button::Right }
            } else {
                if dy < 0 { Button::Up } else { Button::Down }
            };
            bits |= bit(b);
        }
    }

    // A/B: right third of the game image, split vertically: B on the left half,
    // A on the right half.
    if x >= 250 && x <= 364 && y >= 45 && y <= 332 {
        bits |= if x >= 307 { bit(Button::A) } else { bit(Button::B) };
    }

    // Select/Start: the strip under the game image (framebuffer rows 288..399,
    // panel rows 333..444), which the game itself does not occupy.
    if x >= 45 && x <= 364 && y >= 333 && y <= 444 {
        bits |= if x < 205 { bit(Button::Select) } else { bit(Button::Start) };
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

    let load_start = uptime_ms();
    let rom = match load_file(path) {
        Ok(r) => r,
        Err(()) => return 1,
    };
    out_line("gbc: loaded ", rom.len() as u32, " bytes in ", (uptime_ms() - load_start) as u32, " ms\n");

    let mode = if rom[0x143] & 0x80 != 0 { Mode::CGB } else { Mode::DMG };
    let mut mbc = initialize_mbc(&rom, None);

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

    let gfx = Gfx {
        fb: fb.address() as *mut u8,
        stride: fb_w * 2,
        x0,
        y0,
    };

    let touch_fd = open("/dev/touch0", O_RDONLY) as i32;
    PAD_BITS.store(0, Ordering::Relaxed);

    let mut gb = Box::new(GameBoy::new_with_mode(
        &mut *mbc,
        Pad,
        NoAudio,
        gfx,
        mode,
    ));

    out(if let Mode::CGB = mode { "gbc: CGB mode, image " } else { "gbc: DMG mode, image " });
    out_num(DST_W as u32);
    out("x");
    out_num(DST_H as u32);
    out("\n");

    // Clear the console text out of the frame and push the whole frame once,
    // so the top and bottom letterbox rows do not keep showing the old console.
    fb.clear();
    fb.present();

    let start = uptime_ms();
    let mut frames: u32 = 0;
    let mut touch_us: u32 = 0;
    let mut emu_us: u32 = 0;
    let mut blit_us: u32 = 0;
    let mut present_us: u32 = 0;

    loop {
        let t0 = now_us();
        PAD_BITS.store(poll_touch(touch_fd), Ordering::Relaxed);
        let t1 = now_us();
        let b0 = BLIT_US.load(Ordering::Relaxed);
        gb.cycle_frame();
        let b1 = BLIT_US.load(Ordering::Relaxed);
        let t2 = now_us();
        let _ = fb.present_band(y0, DST_H);
        let t3 = now_us();
        frames += 1;

        let blit = b1.wrapping_sub(b0);
        touch_us = touch_us.wrapping_add(t1.wrapping_sub(t0));
        emu_us = emu_us.wrapping_add(t2.wrapping_sub(t1).wrapping_sub(blit));
        blit_us = blit_us.wrapping_add(blit);
        present_us = present_us.wrapping_add(t3.wrapping_sub(t2));

        if frames % 120 == 0 {
            out_line("gbc: f=", frames, " emu_us=", emu_us, "\n");
            out_line("gbc: blit_us=", blit_us, " pres_us=", present_us, "\n");
            out_line("gbc: touch_us=", touch_us, "", 0, "\n");
            touch_us = 0;
            emu_us = 0;
            blit_us = 0;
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

    let elapsed = uptime_ms().saturating_sub(start);
    out_line("gbc: done ", frames, " frames in ", elapsed as u32, " ms\n");
    0
}

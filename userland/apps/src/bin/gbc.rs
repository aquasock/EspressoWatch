#![no_std]
#![no_main]

//! `gbc` — Game Boy / Game Boy Color emulator on the watch.
//!
//! Runs the vendored Rust gnuboy core in userland, hands each 160x144 frame to
//! the kernel's frame sender, which draws it 2x (320x288, top-aligned), and
//! samples `/dev/touch0` for on-screen controls. There are two frame buffers:
//! the sender reads one while the emulator renders into the other.

extern crate alloc;

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use gnuboy_core::{new_palettes, Frame, Gnuboy, HwType, VideoFormat};
use libc::{
    arg, close, cycles, ioctl, open, prefer_internal_heap, read, seek, sleep_ms,
    uptime_ms, write, CYCLES_PER_US, O_RDONLY,
};

const FBIO_GET_VSCREENINFO: u32 = 0x4600;
const FBIO_CLEAR: u32 = 0x4601;
const FBIO_PRESENT: u32 = 0x4604;
const FBIO_MAP: u32 = 0x4607;
const FBIO_SUBMIT_INDEXED: u32 = 0x460A;
const FBIO_SEND_STATS: u32 = 0x460B;
const EBUSY: isize = 16;
const WLAN_EMU_MODE: u32 = 5;

// /dev/snd0 ioctls (kernel/src/drivers/audio.rs).
const SND_IOC_START: u32 = 0x5001;
const SND_IOC_STOP: u32 = 0x5002;

#[repr(C)]
struct FbIndexed {
    pixels: u32,
    rows: u32,
    palettes: u32,
    palette_count: u32,
    width: u32,
    height: u32,
    x: u32,
    y: u32,
    scale: u32,
}

/// `frame_sender::SendStats` in the kernel.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SendStats {
    sent: u32,
    failed: u32,
    send_us: u32,
    send_max_us: u32,
    wake_max_us: u32,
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
    /// Hands a frame to the sender, waiting while the previous one is still
    /// going out. On success the previous frame's buffer is free.
    fn submit(&self, frame: &Frame, x: usize, y: usize) -> bool {
        let req = FbIndexed {
            pixels: frame.pixels.as_ptr() as u32,
            rows: frame.row_palette.as_ptr() as u32,
            palettes: frame.palettes.as_ptr() as u32,
            palette_count: frame.palettes.len() as u32,
            width: GB_W as u32,
            height: GB_H as u32,
            x: x as u32,
            y: y as u32,
            scale: SCALE as u32,
        };
        loop {
            let r = ioctl(self.fd, FBIO_SUBMIT_INDEXED, &req as *const FbIndexed as usize);
            if r != -EBUSY {
                return r >= 0;
            }
            pause();
        }
    }
    fn send_stats(&self) -> SendStats {
        let mut st = SendStats::default();
        let _ = ioctl(self.fd, FBIO_SEND_STATS, &mut st as *mut SendStats as usize);
        st
    }
}

const TOUCH_IOC_POINTS: u32 = 0x4904;

/// Mirror of the kernel's `touch::TouchPoints`.
#[repr(C)]
struct TouchPoints {
    count: u32,
    x: [i32; 2],
    y: [i32; 2],
}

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

/// A few microseconds off the bus between two polls.
fn pause() {
    for _ in 0..200 {
        core::hint::spin_loop();
    }
}

const GB_W: usize = 160;
const GB_H: usize = 144;
const SCALE: usize = 2;
const DST_W: usize = GB_W * SCALE;
const DST_H: usize = GB_H * SCALE;
/// One Game Boy frame in CPU cycles: 70224 clocks at 4194304 Hz, or 16.743 ms,
/// which is 59.73 frames per second.
const FRAME_CYCLES: u32 = (70_224u64 * CYCLES_PER_US as u64 * 1_000_000 / 4_194_304) as u32;
/// Further behind than this, the schedule restarts instead of catching up.
const RESYNC_US: i32 = 100_000;

fn pad_hit(x: i32, y: i32) -> u8 {
    // Right-margin Select and Start: the second and third buttons down in the
    // right column (x 365..409), matching margins_geom's slot faces.
    if x >= 365 && x <= 409 {
        if y >= 127 && y <= 204 {
            return PAD_SELECT;
        }
        if y >= 207 && y <= 284 {
            return PAD_START;
        }
    }

    // A and B touch discs: 111 px diameter (radius 55), nearest centre wins
    // where the two discs overlap. Same geometry as the drawn circles.
    let mut best: Option<(i32, u8)> = None;
    for (cx, cy, bit) in [(350, 378, PAD_A), (290, 460, PAD_B)] {
        let dx = x - cx;
        let dy = y - cy;
        let d2 = dx * dx + dy * dy;
        if d2 <= 55 * 55 && best.map_or(true, |(bd, _)| d2 < bd) {
            best = Some((d2, bit));
        }
    }
    if let Some((_, bit)) = best {
        return bit;
    }

    // D-pad touch disc: 94 px radius around panel (118, 417), split into four
    // quadrants around an 8 px dead centre.
    let dx = x - 118;
    let dy = y - 417;
    let d2 = dx * dx + dy * dy;
    if d2 > 94 * 94 || d2 < 8 * 8 {
        return 0;
    }
    let (adx, ady) = (dx.abs(), dy.abs());
    let vertical = if ady > adx { true } else if adx > ady { false } else { true };
    if vertical {
        if dy < 0 { PAD_UP } else { PAD_DOWN }
    } else if dx < 0 {
        PAD_LEFT
    } else {
        PAD_RIGHT
    }
}

fn poll_touch(fd: i32) -> u8 {
    if fd < 0 {
        return 0;
    }
    let mut tp = TouchPoints { count: 0, x: [0; 2], y: [0; 2] };
    let rc = ioctl(fd, TOUCH_IOC_POINTS, &mut tp as *mut TouchPoints as usize);
    if rc < 0 {
        return 0;
    }
    let n = if tp.count > 2 { 2 } else { tp.count as usize };
    let mut bits = 0u8;
    let mut i = 0usize;
    while i < n {
        bits |= pad_hit(tp.x[i], tp.y[i]);
        i += 1;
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

    // Allocated before the switch below, to leave the internal pool for pixels.
    let palettes = new_palettes();
    let spare_palettes = new_palettes();

    // gnuboy's hot state (wram, vram, both frames' pixels, struct) is far faster
    // in internal SRAM than in PSRAM, and fills the pool. The 1 MiB ROM and cart
    // RAM still fall back to PSRAM.
    prefer_internal_heap();

    let load_start = uptime_ms();
    let rom = match load_file(path) {
        Ok(r) => r,
        Err(()) => return 1,
    };
    out_line("gbc: loaded ", rom.len() as u32, " bytes in ", (uptime_ms() - load_start) as u32, " ms\n");

    // The emulator's natural rate: one frame's worth of samples is 48 kHz times
    // the Game Boy's 16.742 ms frame clock. The kernel's /dev/snd0 driver
    // resamples the stream to the I2S clock and follows the ring fill level, so
    // any residual drift is absorbed there instead of draining the ring.
    let mut gb = Box::new(Gnuboy::new(VideoFormat::Rgb565Be, 48000, palettes));
    let mut spare = Frame::new(spare_palettes);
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
    let mut snd_fd = open("/dev/snd0", 3) as i32;
    let mut snd_ok = false;
    if snd_fd >= 0 {
        if ioctl(snd_fd, SND_IOC_START, 0) == 0 {
            gb.set_audio_output(true);
            snd_ok = true;
        } else {
            close(snd_fd);
            snd_fd = -1;
        }
    }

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
    let sent_before = fb.send_stats();
    let mut last = sent_before;
    let mut frames: u32 = 0;
    let mut submitted: u32 = 0;
    // Frames in which the game rendered nothing, so the picture stays.
    let mut unchanged: u32 = 0;
    // Frames that were not ready by the end of their slot.
    let mut late: u32 = 0;
    let mut emu_us: u32 = 0;
    let mut emu_max: u32 = 0;
    let mut wait_us: u32 = 0;
    let mut due = cycles().wrapping_add(FRAME_CYCLES);

    loop {
        gb.set_pad(poll_touch(touch_fd));
        let t0 = cycles();
        gb.run_frame(true);
        let t1 = cycles();
        if gb.finish_frame(&spare) {
            if !fb.submit(gb.frame(), x0, y0) {
                out("gbc: frame sender refused a frame\n");
                break;
            }
            gb.swap_frame(&mut spare);
            submitted += 1;
        } else {
            unchanged += 1;
        }
        let t2 = cycles();
        frames += 1;
        if snd_ok {
            let samples = gb.audio_samples();
            let bytes = unsafe {
                core::slice::from_raw_parts(samples.as_ptr() as *const u8, samples.len() * 2)
            };
            let _ = write(snd_fd, bytes);
            gb.clear_audio();
        }

        let emu = t1.wrapping_sub(t0) / CYCLES_PER_US;
        emu_us = emu_us.wrapping_add(emu);
        emu_max = emu_max.max(emu);
        wait_us = wait_us.wrapping_add(t2.wrapping_sub(t1) / CYCLES_PER_US);

        if frames % 120 == 0 {
            let now = fb.send_stats();
            out_line("gbc: f=", frames, " emu_us=", emu_us, "");
            out_line(" emu_max=", emu_max, " wait_us=", wait_us, "\n");
            out_line("gbc: sent=", now.sent.wrapping_sub(last.sent),
                " send_us=", now.send_us.wrapping_sub(last.send_us), "");
            out_line(" late=", late, " unchanged=", unchanged, "\n");
            last = now;
            emu_us = 0;
            emu_max = 0;
            wait_us = 0;
        }

        if max_frames != 0 && frames >= max_frames {
            break;
        }

        // Pace to the Game Boy's own rate. The tick behind `sleep_ms` is 10 ms,
        // more than is left, and this process has its core to itself, so it waits
        // on the cycle counter.
        let left = due.wrapping_sub(cycles()) as i32 / CYCLES_PER_US as i32;
        if left < 0 {
            late += 1;
        }
        if left < -RESYNC_US {
            due = cycles();
        }
        while due.wrapping_sub(cycles()) as i32 > 0 {
            core::hint::spin_loop();
        }
        due = due.wrapping_add(FRAME_CYCLES);
    }

    // The last frame may still be going out.
    let mut tries = 0;
    let mut end = fb.send_stats();
    while end.sent.wrapping_sub(sent_before.sent) < submitted && tries < 10 {
        sleep_ms(10);
        tries += 1;
        end = fb.send_stats();
    }

    if snd_ok {
        let _ = ioctl(snd_fd, SND_IOC_STOP, 0);
    }
    if snd_fd >= 0 {
        close(snd_fd);
    }
    if emu_fd >= 0 {
        let _ = ioctl(emu_fd, WLAN_EMU_MODE, 0);
        close(emu_fd);
    }
    let elapsed = uptime_ms().saturating_sub(start);
    out_line("gbc: done ", frames, " frames in ", elapsed as u32, " ms\n");
    out_line("gbc: submitted ", submitted, ", shown ", end.sent.wrapping_sub(sent_before.sent), "");
    out_line(", failed ", end.failed.wrapping_sub(sent_before.failed), ", unchanged ", unchanged, "");
    out_line(", late ", late, ", longest send ", end.send_max_us, "");
    out_line(" us, longest wake ", end.wake_max_us, " us, dropped ", submitted.saturating_sub(end.sent.wrapping_sub(sent_before.sent)), "\n");
    0
}

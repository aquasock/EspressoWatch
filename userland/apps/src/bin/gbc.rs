#![no_std]
#![no_main]

//! `gbc` — Game Boy / Game Boy Color emulator on the watch.
//!
//! Runs the vendored Rust gnuboy core in userland, hands each 160x144 frame to
//! the kernel's frame sender, which draws it 2x (320x288, top-aligned), and
//! samples `/dev/touch0` for on-screen controls. There are two frame buffers:
//! the sender reads one while the emulator renders into the other.
//!
//! It owns the glass like any graphics program (`/dev/glass`): it sets its own
//! margin labels, draws the Game Boy control cluster on the lower glass, reads
//! the power key from `/dev/input/event0`, and holds a `WLAN_PARK` request so
//! Wi-Fi and the background services stay off while a game runs. Its margin
//! buttons are read from the raw touch points, like the pad, so Hold and LOAD
//! can be pressed together.

extern crate alloc;

#[path = "../glass_input.rs"]
mod glass_input;
#[path = "../gbc_pad_image.rs"]
mod gbc_pad_image;

use glass_input::{slot, Glass, Input, Layout, Slot, HIDDEN, KEY_POWER, SLOT_ACCENT};

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use gnuboy_core::{new_palettes, Frame, Gnuboy, HwType, RtcState, VideoFormat};
use libc::{
    arg, close, cycles, gettimeofday, heap_alloc, ioctl, mkdir, open, prefer_internal_heap, read,
    rename, seek,
    sleep_ms, timeval, unlink, uptime_ms, write, CYCLES_PER_US, O_CREATE, O_RDONLY, O_TRUNC,
    O_WRONLY,
};

const FBIO_GET_VSCREENINFO: u32 = 0x4600;
const FBIO_CLEAR: u32 = 0x4601;
const FBIO_PRESENT: u32 = 0x4604;
const FBIO_MAP: u32 = 0x4607;
const FBIO_SUBMIT_INDEXED: u32 = 0x460A;
const FBIO_SEND_STATS: u32 = 0x460B;
const EBUSY: isize = 16;
/// `/dev/wlan0`: hold the network parked while this process runs.
const WLAN_PARK: u32 = 8;
const EMU_STATE_LOAD: usize = 1;
const EMU_STATE_SAVE: usize = 2;
const HAPTIC_IOC_TAP: u32 = 0x4801;

/// Margin buttons gbc reads from the touch points, above the eight pad bits.
const TOUCH_HOLD: u16 = 0x100;
const TOUCH_LOAD: u16 = 0x200;
const TOUCH_VOLUME: u16 = 0x400;

/// Left column OPT, LOAD and the volume step; right column the green Hold key,
/// SEL and STRT; the lower two slots of each column and the bottom strip are
/// hidden under the control cluster. Every slot is inert to the kernel.
const LAYOUT: Layout = Layout {
    slots: [
        slot(0, 0, "OPT"),
        slot(0, 0, "LOAD"),
        slot(0, 0, "MUTE"),
        HIDDEN,
        HIDDEN,
        slot(0, SLOT_ACCENT, ""),
        slot(0, 0, "SEL"),
        slot(0, 0, "STRT"),
        HIDDEN,
        HIDDEN,
        HIDDEN,
        HIDDEN,
        HIDDEN,
    ],
};
/// While Hold is down LOAD becomes SAVE and the other labels clear.
const LAYOUT_HELD: Layout = Layout {
    slots: [
        slot(0, 0, ""),
        slot(0, 0, "SAVE"),
        slot(0, 0, ""),
        HIDDEN,
        HIDDEN,
        slot(0, SLOT_ACCENT, ""),
        slot(0, 0, ""),
        slot(0, 0, ""),
        HIDDEN,
        HIDDEN,
        HIDDEN,
        HIDDEN,
        HIDDEN,
    ],
};
/// The volume button's label per step: MUTE, 25%, 50%, 75%, 100%.
const VOLUME_SLOTS: [Slot; 5] = [
    slot(0, 0, "MUTE"),
    slot(0, 0, "25%"),
    slot(0, 0, "50%"),
    slot(0, 0, "75%"),
    slot(0, 0, "100%"),
];

fn layout_for(held: bool, volume: usize) -> Layout {
    if held {
        return LAYOUT_HELD;
    }
    let mut l = LAYOUT;
    l.slots[2] = VOLUME_SLOTS[volume];
    l
}

/// SD-card save layout: the card's media/gb and media/gbc trees keep their
/// battery saves, RTC sidecars and savestates beside them in saves/gb and
/// saves/gbc.
const SAVE_ROOT: &str = "/mnt/sd/saves";
const SAVE_DIR_GB: &str = "/mnt/sd/saves/gb";
const SAVE_DIR_GBC: &str = "/mnt/sd/saves/gbc";
const MEDIA_DIR_GB: &str = "/mnt/sd/media/gb/";
const MEDIA_DIR_GBC: &str = "/mnt/sd/media/gbc/";
const SAVE_PATH_MAX: usize = 320;

// /dev/snd0 ioctls (kernel/src/drivers/audio.rs).
const SND_IOC_START: u32 = 0x5001;
const SND_IOC_STOP: u32 = 0x5002;
const SND_IOC_SET_VOLUME: u32 = 0x5004;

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
    wake_sum_us: u32,
    te_timeouts: u32,
    te_start_max_us: u32,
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
    fn submit(&self, frame: &Frame, x: usize, y: usize, spin: &mut u32) -> bool {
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
            let w = cycles();
            let r = ioctl(self.fd, FBIO_SUBMIT_INDEXED, &req as *const FbIndexed as usize);
            if r != -EBUSY {
                return r >= 0;
            }
            *spin = spin.wrapping_add(cycles().wrapping_sub(w));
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

fn pad_hit(x: i32, y: i32) -> u16 {
    // Margin slot faces (margins_geom): the right column (x 365..409) holds
    // Hold, Select and Start from the top; the left column (x 0..44) LOAD and
    // the volume button in its second and third slots.
    if x >= 365 && x <= 409 {
        if y >= 45 && y <= 124 {
            return TOUCH_HOLD;
        }
        if y >= 127 && y <= 204 {
            return PAD_SELECT as u16;
        }
        if y >= 207 && y <= 284 {
            return PAD_START as u16;
        }
    }
    if x <= 44 {
        if y >= 127 && y <= 204 {
            return TOUCH_LOAD;
        }
        if y >= 207 && y <= 284 {
            return TOUCH_VOLUME;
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
        return bit as u16;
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
    (if vertical {
        if dy < 0 { PAD_UP } else { PAD_DOWN }
    } else if dx < 0 {
        PAD_LEFT
    } else {
        PAD_RIGHT
    }) as u16
}

/// Pad bits and margin buttons under both fingers.
fn poll_touch(fd: i32) -> u16 {
    if fd < 0 {
        return 0;
    }
    let mut tp = TouchPoints { count: 0, x: [0; 2], y: [0; 2] };
    let rc = ioctl(fd, TOUCH_IOC_POINTS, &mut tp as *mut TouchPoints as usize);
    if rc < 0 {
        return 0;
    }
    let n = if tp.count > 2 { 2 } else { tp.count as usize };
    let mut bits = 0u16;
    let mut i = 0usize;
    while i < n {
        bits |= pad_hit(tp.x[i], tp.y[i]);
        i += 1;
    }
    bits
}

/// Draws the Game Boy control cluster on the lower glass. The decoded image
/// (107 KB) comes from the kernel's PSRAM heap directly, not the process
/// allocator, which prefers internal SRAM for this program.
fn draw_pad(glass: &Glass) {
    use gbc_pad_image::*;
    let n = PAD_W as usize * PAD_H as usize;
    let p = heap_alloc(n * 2);
    if p <= 0 {
        return;
    }
    let px = unsafe { core::slice::from_raw_parts_mut(p as *mut u16, n) };
    let mut i = 0usize;
    for &b in PAD_RLE.iter() {
        let c = PAD_PALETTE[(b >> 6) as usize];
        let end = (i + (b & 63) as usize + 1).min(n);
        while i < end {
            px[i] = c;
            i += 1;
        }
    }
    let _ = glass.blit(PAD_X, PAD_Y, PAD_W, PAD_H, px);
}

/// Save directory for a ROM: the SD card's media/gb and media/gbc trees map to
/// saves/gb and saves/gbc by path, while a ROM outside those trees follows the
/// loaded cartridge's hardware mode.
fn save_dir_for_rom(rom_path: &str, mode: u8) -> &'static str {
    if rom_path.starts_with(MEDIA_DIR_GB) {
        SAVE_DIR_GB
    } else if rom_path.starts_with(MEDIA_DIR_GBC) || mode == HwType::Cgb as u8 {
        SAVE_DIR_GBC
    } else {
        SAVE_DIR_GB
    }
}

/// Byte range of the ROM's basename without its extension inside `rom_path`:
/// TinyDesk's save name, e.g. `/mnt/sd/zelda_dx.gbc` -> `zelda_dx`.
fn save_stem_range(rom_path: &str) -> (usize, usize) {
    let b = rom_path.as_bytes();
    let mut base = 0usize;
    let mut i = 0usize;
    while i < b.len() {
        if b[i] == b'/' {
            base = i + 1;
        }
        i += 1;
    }
    let mut end = b.len();
    while i > base {
        i -= 1;
        if b[i] == b'.' && i > base {
            end = i;
            break;
        }
    }
    (base, end)
}

/// The watch's wall clock in UTC seconds, or None while it is unset (1970).
fn wall_now() -> Option<u64> {
    let mut tv = timeval { tv_sec: 0, tv_usec: 0 };
    if gettimeofday(&mut tv) != 0 {
        return None;
    }
    let sec = tv.tv_sec as i64;
    if sec < 1_577_836_800 {
        return None;
    }
    Some(sec as u64)
}

/// The configured timezone's offset from UTC in seconds, read from
/// `/proc/statusbar`'s `statusbar_utc_offset` field. An MBC3 RTC holds local
/// time, so seeding it from the watch's clock uses local time, not raw UTC.
fn local_offset_secs() -> i64 {
    let fd = open("/proc/statusbar", O_RDONLY);
    if fd < 0 {
        return 0;
    }
    let mut buf = [0u8; 512];
    let n = read(fd as i32, &mut buf);
    close(fd as i32);
    if n <= 0 {
        return 0;
    }
    let text = &buf[..n as usize];
    let key = b"statusbar_utc_offset: ";
    let mut i = 0usize;
    while i + key.len() <= text.len() {
        if &text[i..i + key.len()] == key {
            let mut j = i + key.len();
            let mut neg = false;
            if j < text.len() && text[j] == b'-' {
                neg = true;
                j += 1;
            }
            let mut v: i64 = 0;
            let mut any = false;
            while j < text.len() && text[j] >= b'0' && text[j] <= b'9' {
                v = v * 10 + (text[j] - b'0') as i64;
                j += 1;
                any = true;
            }
            if any {
                return if neg { -v } else { v };
            }
            return 0;
        }
        i += 1;
    }
    0
}

/// Sidecar RTC file: 16 bytes next to the `.sav`.
const RTC_FILE_LEN: usize = 16;

fn encode_rtc(st: RtcState, saved_wall: u32) -> [u8; RTC_FILE_LEN] {
    let mut b = [0u8; RTC_FILE_LEN];
    b[0..4].copy_from_slice(b"ERTC");
    b[4] = 1;
    b[5] = st.seconds;
    b[6] = st.minutes;
    b[7] = st.hours;
    b[8] = st.days as u8;
    b[9] = ((st.days >> 8) & 1) as u8
        | (if st.halted { 2 } else { 0 })
        | (if st.carry { 4 } else { 0 });
    b[12..16].copy_from_slice(&saved_wall.to_le_bytes());
    b
}

fn decode_rtc(b: &[u8]) -> Option<(RtcState, u32)> {
    if b.len() < RTC_FILE_LEN || &b[0..4] != b"ERTC" || b[4] != 1 {
        return None;
    }
    let st = RtcState {
        seconds: b[5] % 60,
        minutes: b[6] % 60,
        hours: b[7] % 24,
        days: (b[8] as u16 | (((b[9] & 1) as u16) << 8)) & 0x1FF,
        halted: b[9] & 2 != 0,
        carry: b[9] & 4 != 0,
    };
    let saved_wall = u32::from_le_bytes([b[12], b[13], b[14], b[15]]);
    Some((st, saved_wall))
}

/// Writes `data` to `path[..plen]` through a `.tmp` file and a rename.
/// FAT32's rename refuses an existing target, so the old file is unlinked and
/// the rename retried.
fn write_file_atomic(path: &mut [u8; SAVE_PATH_MAX], plen: usize, data: &[u8]) -> bool {
    if plen + 4 > SAVE_PATH_MAX {
        return false;
    }
    path[plen..plen + 4].copy_from_slice(b".tmp");
    let tp = unsafe { core::str::from_utf8_unchecked(&path[..plen + 4]) };
    let fd = open(tp, O_WRONLY | O_CREATE | O_TRUNC);
    if fd < 0 {
        return false;
    }
    let mut off = 0usize;
    let mut ok = true;
    while off < data.len() {
        let w = write(fd as i32, &data[off..]);
        if w <= 0 {
            ok = false;
            break;
        }
        off += w as usize;
    }
    close(fd as i32);
    let fp = unsafe { core::str::from_utf8_unchecked(&path[..plen]) };
    let mut saved = ok && rename(tp, fp) == 0;
    if ok && !saved {
        let _ = unlink(fp);
        saved = rename(tp, fp) == 0;
    }
    if !saved {
        let _ = unlink(tp);
    }
    saved
}

/// Writes `data` to `<dir>/<stem><ext>` through a `.tmp` file and a rename.
fn write_save_atomic(
    save_path: &mut [u8; SAVE_PATH_MAX],
    save_len: usize,
    ext: &[u8; 4],
    data: &[u8],
) -> bool {
    save_path[save_len - 4..save_len].copy_from_slice(ext);
    write_file_atomic(save_path, save_len, data)
}

fn load_rtc_file(save_path: &mut [u8; SAVE_PATH_MAX], save_len: usize) -> Option<(RtcState, u32)> {
    save_path[save_len - 4..save_len].copy_from_slice(b".rtc");
    let p = unsafe { core::str::from_utf8_unchecked(&save_path[..save_len]) };
    let fd = open(p, O_RDONLY);
    if fd < 0 {
        return None;
    }
    let mut b = [0u8; RTC_FILE_LEN];
    let mut off = 0usize;
    while off < RTC_FILE_LEN {
        let n = read(fd as i32, &mut b[off..]);
        if n <= 0 {
            break;
        }
        off += n as usize;
    }
    close(fd as i32);
    if off < RTC_FILE_LEN {
        return None;
    }
    decode_rtc(&b)
}

fn save_rtc_file(
    save_path: &mut [u8; SAVE_PATH_MAX],
    save_len: usize,
    st: RtcState,
    saved_wall: u32,
) -> bool {
    let b = encode_rtc(st, saved_wall);
    write_save_atomic(save_path, save_len, b".rtc", &b)
}

fn load_state_file(path: &[u8]) -> Option<Vec<u8>> {
    let p = unsafe { core::str::from_utf8_unchecked(path) };
    let fd = open(p, O_RDONLY);
    if fd < 0 {
        return None;
    }
    let end = seek(fd as i32, 0, 2);
    if end < 0 || end as usize > 256 * 1024 {
        close(fd as i32);
        return None;
    }
    let size = end as usize;
    if seek(fd as i32, 0, 0) < 0 {
        close(fd as i32);
        return None;
    }
    let mut data = vec![0u8; size];
    let mut off = 0usize;
    while off < size {
        let n = read(fd as i32, &mut data[off..]);
        if n <= 0 {
            close(fd as i32);
            return None;
        }
        off += n as usize;
    }
    close(fd as i32);
    Some(data)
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
    let stats_on = argc > 3 && unsafe { arg(argv, 3) } == "stats";
    let mut st_emu = 0u32;
    let mut st_emu_max = 0u32;
    let mut st_ovh = 0u32;
    let mut st_sub = 0u32;
    let mut st_spin = 0u32;
    let mut st_snd = 0u32;
    let mut st_over = 0u32;

    // Allocated before the switch below, to leave the internal pool for pixels.
    let palettes = new_palettes();
    let spare_palettes = new_palettes();

    // gnuboy's hot state (wram, vram, both frames' pixels, struct) is far faster
    // in internal SRAM than in PSRAM, and fills the pool. The 1 MiB ROM and cart
    // RAM still fall back to PSRAM.
    prefer_internal_heap();

    let rom = match load_file(path) {
        Ok(r) => r,
        Err(()) => return 1,
    };
    out("gbc: loaded "); out_num(rom.len() as u32); out(" bytes\n");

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

    // Battery-save path: <saves/gb or saves/gbc>/<rom stem>.sav, chosen from
    // the ROM's media tree.
    let save_dir = save_dir_for_rom(path, mode);
    let mut save_path = [0u8; SAVE_PATH_MAX];
    let mut save_len = 0usize;
    let mut state_path = [0u8; SAVE_PATH_MAX];
    let mut state_len = 0usize;
    {
        let (sb, se) = save_stem_range(path);
        let bytes = path.as_bytes();
        let dir = save_dir.as_bytes();
        let stem = &bytes[sb..se];
        if dir.len() + 1 + stem.len() + 10 <= SAVE_PATH_MAX {
            save_path[..dir.len()].copy_from_slice(dir);
            let mut n = dir.len();
            save_path[n] = b'/';
            n += 1;
            save_path[n..n + stem.len()].copy_from_slice(stem);
            n += stem.len();
            save_path[n..n + 4].copy_from_slice(b".sav");
            save_len = n + 4;
            state_path[..n].copy_from_slice(&save_path[..n]);
            state_path[n..n + 6].copy_from_slice(b".state");
            state_len = n + 6;
        }
    }
    if gb.has_battery() && save_len != 0 {
        let p = unsafe { core::str::from_utf8_unchecked(&save_path[..save_len]) };
        let fd = open(p, O_RDONLY);
        if fd >= 0 {
            let sram = gb.sram_mut();
            let mut off = 0usize;
            while off < sram.len() {
                let got = read(fd as i32, &mut sram[off..]);
                if got <= 0 {
                    break;
                }
                off += got as usize;
            }
            close(fd as i32);
        }
    }

    // MBC3 RTC: persist the cartridge clock next to the save and steer it from
    // the watch's wall clock, which the kernel keeps synced from GNSS, SNTP
    // and the PCF85063A. The cartridge RTC is local time, so a new cartridge
    // starts from the watch's local date and time.
    let has_rtc = gb.has_rtc();
    let mut rtc_base = RtcState::default();
    let mut rtc_base_wall: u64 = 0;
    let mut rtc_wall = false;
    let mut rtc_active = false;
    if has_rtc && save_len != 0 {
        let mut loaded = false;
        if let Some((mut st, saved_wall)) = load_rtc_file(&mut save_path, save_len) {
            if let Some(now) = wall_now() {
                if saved_wall != 0 && now > saved_wall as u64 {
                    st.advance(now - saved_wall as u64);
                }
                rtc_base = st;
                rtc_base_wall = now;
                rtc_wall = true;
            }
            gb.set_rtc_state(st);
            loaded = true;
            rtc_active = true;
        }
        if !loaded {
            if let Some(now) = wall_now() {
                let local = (now as i64 + local_offset_secs()).max(0) as u64;
                let st = RtcState {
                    seconds: (local % 60) as u8,
                    minutes: ((local / 60) % 60) as u8,
                    hours: ((local / 3600) % 24) as u8,
                    days: ((local / 86400) % 512) as u16,
                    halted: false,
                    carry: false,
                };
                gb.set_rtc_state(st);
                rtc_base = st;
                rtc_base_wall = now;
                rtc_wall = true;
                rtc_active = true;
            }
        }
    }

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
    let mut glass = match Glass::open("gbc", &LAYOUT) {
        Some(g) => g,
        None => return 1,
    };
    let x0 = (fb_w - DST_W) / 2;
    let y0 = 0usize;

    let touch_fd = open("/dev/touch0", O_RDONLY) as i32;
    let mut snd_fd = open("/dev/snd0", 3) as i32;
    let mut snd_ok = false;
    if snd_fd >= 0 {
        if ioctl(snd_fd, SND_IOC_START, 0) == 0 {
            gb.set_audio_output(true);
            snd_ok = true;
            // Every run starts muted, as the volume label says.
            let _ = ioctl(snd_fd, SND_IOC_SET_VOLUME, 0);
        } else {
            close(snd_fd);
            snd_fd = -1;
        }
    }

    out(if mode == HwType::Cgb as u8 {
        "gbc: CGB mode, image 320x288\n"
    } else {
        "gbc: DMG mode, image 320x288\n"
    });

    // Clear the console text out of the frame and push the whole frame once,
    // so the top and bottom letterbox rows do not keep showing the old console.
    fb.clear();
    fb.present();
    draw_pad(&glass);

    // Park Wi-Fi, Reticulum, GNSS and the status strip for the run. BLE stays
    // up; the kernel drops the request when this process exits or is killed.
    let park_fd = open("/dev/wlan0", O_RDONLY) as i32;
    if park_fd >= 0 {
        let _ = ioctl(park_fd, WLAN_PARK, 1);
    }
    let haptic_fd = open("/dev/haptic0", O_RDONLY) as i32;
    let mut touch_prev = 0u16;
    let mut held = false;
    let mut volume = 0usize;

    let start = uptime_ms();
    let sent_before = fb.send_stats();
    let mut frames: u32 = 0;
    let mut submitted: u32 = 0;
    let mut due = cycles().wrapping_add(FRAME_CYCLES);

    loop {
        let t0 = cycles();
        // Pusher A arrives as KEY_POWER on the glass owner's event device: stop
        // cleanly so battery RAM is saved. Touch events are drained unread.
        let mut quit = false;
        while let Some(ev) = glass.next() {
            if ev == Input::Key(KEY_POWER) {
                quit = true;
            }
        }
        if quit {
            break;
        }
        // Keep the cartridge RTC on the watch's wall clock. A game write to
        // the RTC registers becomes the new anchor; otherwise the live state
        // follows elapsed wall seconds from the anchor, at the real rate.
        if has_rtc {
            if gb.rtc_dirty() {
                rtc_base = gb.rtc_state();
                if let Some(now) = wall_now() {
                    rtc_base_wall = now;
                    rtc_wall = true;
                }
                gb.clear_rtc_dirty();
                rtc_active = true;
            } else if rtc_wall {
                if let Some(now) = wall_now() {
                    if now > rtc_base_wall {
                        let mut st = rtc_base;
                        st.advance(now - rtc_base_wall);
                        gb.set_rtc_state(st);
                    }
                }
            }
        }
        // Controls and margin buttons under both fingers. Anything newly
        // pressed gets a haptic tap; LOAD loads the savestate, or saves it while
        // Hold is down, and the volume button steps MUTE..100%. Save snapshots
        // the live emulator state; load restores it and re-anchors the
        // cartridge RTC to the loaded time.
        let touch = poll_touch(touch_fd);
        let pressed = touch & !touch_prev;
        touch_prev = touch;
        if pressed != 0 && haptic_fd >= 0 {
            let _ = ioctl(haptic_fd, HAPTIC_IOC_TAP, 0);
        }
        let hold = touch & TOUCH_HOLD != 0;
        let mut state_cmd = 0usize;
        if pressed & TOUCH_LOAD != 0 {
            state_cmd = if hold { EMU_STATE_SAVE } else { EMU_STATE_LOAD };
        }
        if pressed & TOUCH_VOLUME != 0 && !hold {
            volume = (volume + 1) % VOLUME_SLOTS.len();
            if snd_ok {
                let _ = ioctl(snd_fd, SND_IOC_SET_VOLUME, volume);
            }
        }
        if hold != held || (pressed & TOUCH_VOLUME != 0 && !hold) {
            held = hold;
            glass.set_layout(&layout_for(held, volume));
        }
        if state_cmd == EMU_STATE_LOAD && state_len != 0 {
            if let Some(data) = load_state_file(&state_path[..state_len]) {
                if gb.load_state(&data) {
                    if has_rtc {
                        let now = wall_now();
                        rtc_base = gb.rtc_state();
                        rtc_base_wall = now.unwrap_or(0);
                        rtc_wall = now.is_some();
                        gb.clear_rtc_dirty();
                        rtc_active = true;
                    }
                    gb.clear_audio();
                    out("gbc: state loaded\n");
                } else {
                    out("gbc: state rejected\n");
                }
            } else {
                out("gbc: no state\n");
            }
        } else if state_cmd == EMU_STATE_SAVE && state_len != 0 {
            let _ = mkdir(SAVE_ROOT);
            let _ = mkdir(save_dir);
            let data = gb.save_state();
            if write_file_atomic(&mut state_path, state_len, &data) {
                out("gbc: state saved\n");
            } else {
                out("gbc: state save failed\n");
            }
        }
        gb.set_pad(touch as u8);
        let t1 = cycles();
        gb.run_frame(true);
        let t2 = cycles();
        if gb.finish_frame(&spare) {
            let mut spin = 0u32;
            if !fb.submit(gb.frame(), x0, y0, &mut spin) {
                out("gbc: frame sender refused a frame\n");
                break;
            }
            if stats_on {
                st_spin = st_spin.wrapping_add(spin / CYCLES_PER_US);
            }
            gb.swap_frame(&mut spare);
            submitted += 1;
        }
        let t3 = cycles();
        let mut t3b = t3;
        frames += 1;
        if snd_ok {
            let samples = gb.audio_samples();
            let bytes = unsafe {
                core::slice::from_raw_parts(samples.as_ptr() as *const u8, samples.len() * 2)
            };
            t3b = cycles();
            let _ = write(snd_fd, bytes);
            gb.clear_audio();
        }
        let t4 = cycles();
        if stats_on {
            let emu = t2.wrapping_sub(t1);
            st_emu = st_emu.wrapping_add(emu / CYCLES_PER_US);
            if emu > st_emu_max {
                st_emu_max = emu;
            }
            st_ovh = st_ovh.wrapping_add(t1.wrapping_sub(t0) / CYCLES_PER_US);
            st_sub = st_sub.wrapping_add(t3.wrapping_sub(t2) / CYCLES_PER_US);
            st_snd = st_snd.wrapping_add(t4.wrapping_sub(t3b) / CYCLES_PER_US);
            st_spin = st_spin.wrapping_add(t3b.wrapping_sub(t3) / CYCLES_PER_US);
            if t4.wrapping_sub(t0) > FRAME_CYCLES {
                st_over += 1;
            }
        }

        if max_frames != 0 && frames >= max_frames {
            break;
        }

        // Pace to the Game Boy's own rate on the cycle counter: the 10 ms
        // tick behind `sleep_ms` is coarser than a frame. The kernel's frame
        // sender aligns each panel write to the panel's scan on its own core,
        // so this loop never waits for the panel.
        let left = due.wrapping_sub(cycles()) as i32 / CYCLES_PER_US as i32;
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
    // Save battery-backed cartridge RAM and the MBC3 clock on a clean exit
    // through .tmp files and atomic renames so a reset mid-write cannot leave
    // half a save.
    let need_sram = gb.has_battery() && gb.sram_dirty() && save_len != 0;
    let need_rtc = has_rtc && rtc_active && save_len != 0;
    if (need_sram || need_rtc) && save_len + 4 <= SAVE_PATH_MAX {
        let _ = mkdir(SAVE_ROOT);
        let _ = mkdir(save_dir);
    }
    if need_sram && save_len + 4 <= SAVE_PATH_MAX {
        if write_save_atomic(&mut save_path, save_len, b".sav", gb.sram()) {
            gb.clear_sram_dirty();
        }
    }
    if need_rtc && save_len + 4 <= SAVE_PATH_MAX {
        let st = gb.rtc_state();
        let saved_wall = wall_now().unwrap_or(0) as u32;
        let _ = save_rtc_file(&mut save_path, save_len, st, saved_wall);
    }
    if park_fd >= 0 {
        let _ = ioctl(park_fd, WLAN_PARK, 0);
        close(park_fd);
    }
    if haptic_fd >= 0 {
        close(haptic_fd);
    }
    drop(glass);
    if stats_on && frames > 0 {
        out_line("gbc: stats frames ", frames, " emu_avg_us ", st_emu / frames, "");
        out_line(" emu_max_us ", st_emu_max / CYCLES_PER_US, " ovh_avg_us ", st_ovh / frames, "");
        out_line(" sub_avg_us ", st_sub / frames, " spin_avg_us ", st_spin / frames, "");
        out_line(" snd_avg_us ", st_snd / frames, " over ", st_over, "\n");
        out(" double_speed "); out_num(gb.double_speed() as u32); out("\n");
        out_line(
            " wake_avg_us ",
            end.wake_sum_us.wrapping_sub(sent_before.wake_sum_us) / submitted.max(1),
            " wake_max_us ",
            end.wake_max_us,
            "\n",
        );
        out(" te_timeouts "); out_num(end.te_timeouts); out("\n");
        out(" te_start_max_us "); out_num(end.te_start_max_us); out("\n");
    }
    let elapsed = uptime_ms().saturating_sub(start);
    out_line("gbc: done ", frames, " frames in ", elapsed as u32, " ms\n");
    let _ = end;
    0
}

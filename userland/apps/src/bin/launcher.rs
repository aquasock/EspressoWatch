#![no_std]
#![no_main]

//! `launcher` — the watch's app-grid launcher.
//!
//! Draws the approved 3x3 page of the 4-page app grid on the 320x400
//! framebuffer: 64x64 Tabler outline icons at 1x with no tile background or
//! border, all tinted selection green, and 2x Lumen labels beneath them in
//! white. There is no selector. Tapping FILES launches `/bin/files` and
//! tapping GBC runs the `/bin/gbc-menu` script (the Files picker, then gbc);
//! the launcher waits for the program, then redraws when it exits. The other
//! icons are not wired yet. The right margin's up/down arrows scroll the visible
//! apps by one row, its PgUp/PgDn buttons jump between the four pages, and the
//! bottom strip's Quit exits. At boot it runs as the home screen from
//! `/etc/services.d/launcher.service`: it joins seat0 as its foreground group
//! through `/dev/glass` and claims `/dev/touch0` home mode, which draws over
//! the panel console while the status strip, GNSS and network keep running.
//! A launched program inherits the seat and the group, so when it asks for the
//! glass it owns it, and when it exits the glass comes back here.

extern crate alloc;

use alloc::vec;
use libc::{close, ioctl, open, sleep_ms, spawn, waitpid, write, O_RDONLY};
use libfb::Fb;

#[path = "../launcher_icons.rs"]
mod launcher_icons;
use launcher_icons::{
    ICON_COUNT, ICON_DATA_LZSS, ICON_LABELS, ICON_PIXEL_BYTES, ICON_SIZE,
};

#[path = "../../../../kernel/src/drivers/font_lumen.rs"]
mod font_lumen;
use font_lumen::{FONT, FONT_CELL_H, FONT_CELL_W, FONT_FIRST, FONT_LAST};

const TOUCH_IOC_HOME_MODE: u32 = 0x4907;
const GLASS_SETCTTY: u32 = 0x4B01;
const TOUCH_IOC_APP_BUTTON: u32 = 0x4906;
const TOUCH_IOC_APP_TAP: u32 = 0x4908;
const TAP_PRESENT: isize = 1 << 20;
const HAPTIC_IOC_TAP: u32 = 0x4801;
const WLAN_EMU_STOP: u32 = 6;

const BUTTON_QUIT: isize = 3;
const BUTTON_PAGE_UP: isize = 4;
const BUTTON_PAGE_DOWN: isize = 5;
const BUTTON_UP: isize = 6;
const BUTTON_DOWN: isize = 7;

const FB_W: usize = 320;
const FB_H: usize = 400;

const ICON: isize = 64;
const COLS: usize = 3;
const VISIBLE_ROWS: usize = 3;
const APPS_PER_PAGE: usize = COLS * VISIBLE_ROWS;
const PAGE_COUNT: usize = ICON_COUNT / APPS_PER_PAGE;
const TOTAL_ROWS: usize = ICON_COUNT / COLS;
const MAX_TOP_ROW: usize = TOTAL_ROWS - VISIBLE_ROWS;

const MARGIN_X: isize = 20;
const MARGIN_TOP: isize = 24;
const GAP_X: isize = (FB_W as isize - 2 * MARGIN_X - COLS as isize * ICON)
    / (COLS as isize - 1);
const ICON_LABEL_GAP: isize = 4;
const LABEL_SCALE: isize = 2;
const LABEL_H: isize = FONT_CELL_H as isize * LABEL_SCALE;
const CELL_H: isize = ICON + ICON_LABEL_GAP + LABEL_H;
const GAP_Y: isize = (FB_H as isize - 2 * MARGIN_TOP - VISIBLE_ROWS as isize * CELL_H)
    / (VISIBLE_ROWS as isize - 1);

const COL_BLACK: u16 = 0x0000;
const COL_WHITE: u16 = 0xFFFF;
const COL_GREEN: u16 = 0x07E0;

/// RGB565 shades for the 2-bit coverage levels (0, 1/3, 2/3, full) of a
/// selection-green icon on the black framebuffer.
const GREEN_LEVELS: [u16; 4] = [COL_BLACK, 0x02A0, 0x0540, COL_GREEN];

fn out(s: &str) {
    let _ = write(1, s.as_bytes());
}

fn draw_text(fb: &mut Fb, text: &str, x: isize, y: isize, scale: isize, color: u16) {
    let mut cx = x;
    let cell_w = FONT_CELL_W as isize;
    let cell_h = FONT_CELL_H as isize;
    for byte in text.bytes() {
        let cp = if byte >= FONT_FIRST && byte <= FONT_LAST {
            byte
        } else {
            b' '
        };
        let glyph = &FONT[(cp - FONT_FIRST) as usize];
        let mut gy = 0isize;
        while gy < cell_h {
            let row = glyph[gy as usize];
            let mut gx = 0isize;
            while gx < cell_w {
                if row & (0x40 >> gx) != 0 {
                    let start = gx;
                    while gx < cell_w && (row & (0x40 >> gx)) != 0 {
                        gx += 1;
                    }
                    fb.fill_rect(
                        cx + start * scale,
                        y + gy * scale,
                        ((gx - start) * scale) as usize,
                        scale as usize,
                        color,
                    );
                } else {
                    gx += 1;
                }
            }
            gy += 1;
        }
        cx += cell_w * scale;
    }
}

/// Decodes the LZSS icon stream into `dst`; returns true when the whole
/// table came out. Each flag byte precedes up to eight tokens LSB first: a
/// clear bit is one literal byte, a set bit is a 16-bit token of
/// `(offset - 1) << 5 | (length - 3)`. Copies go byte by byte so overlapping
/// matches work.
fn decompress_icons(dst: &mut [u8], src: &[u8]) -> bool {
    let mut sp = 0usize;
    let mut dp = 0usize;
    while sp < src.len() && dp < dst.len() {
        let flags = src[sp];
        sp += 1;
        let mut k = 0usize;
        while k < 8 && dp < dst.len() {
            if flags & (1 << k) != 0 {
                if sp + 1 >= src.len() {
                    return false;
                }
                let word = ((src[sp] as usize) << 8) | src[sp + 1] as usize;
                sp += 2;
                let off = (word >> 5) + 1;
                let len = (word & 0x1F) + 3;
                let mut j = 0usize;
                while j < len && dp < dst.len() {
                    let b = if dp >= off { dst[dp - off] } else { 0 };
                    dst[dp] = b;
                    dp += 1;
                    j += 1;
                }
            } else {
                if sp >= src.len() {
                    return false;
                }
                dst[dp] = src[sp];
                sp += 1;
                dp += 1;
            }
            k += 1;
        }
    }
    dp == dst.len()
}

/// Returns the 2-bit coverage level for pixel `i` of a packed icon.
fn icon_level(pixels: &[u8], i: usize) -> usize {
    let byte = pixels[i / 4];
    ((byte >> (6 - (i % 4) * 2)) & 3) as usize
}

fn draw_icon(fb: &mut Fb, icons: &[u8], idx: usize, x: isize, y: isize) {
    if idx >= ICON_COUNT {
        return;
    }
    let base = idx * ICON_PIXEL_BYTES;
    if base + ICON_PIXEL_BYTES > icons.len() {
        return;
    }
    let pixels = &icons[base..base + ICON_PIXEL_BYTES];
    let mut py = 0usize;
    while py < ICON_SIZE {
        let mut px = 0usize;
        while px < ICON_SIZE {
            let level = icon_level(pixels, py * ICON_SIZE + px);
            if level == 0 {
                px += 1;
                continue;
            }
            let start = px;
            let mut end = px + 1;
            while end < ICON_SIZE && icon_level(pixels, py * ICON_SIZE + end) == level {
                end += 1;
            }
            fb.fill_rect(
                x + start as isize,
                y + py as isize,
                end - start,
                1,
                GREEN_LEVELS[level],
            );
            px = end;
        }
        py += 1;
    }
}

fn cell_position(col: usize, row: usize) -> (isize, isize) {
    (
        MARGIN_X + col as isize * (ICON + GAP_X),
        MARGIN_TOP + row as isize * (CELL_H + GAP_Y),
    )
}

fn render(fb: &mut Fb, icons: &[u8], top_row: usize) {
    fb.fill_rect(0, 0, FB_W, FB_H, COL_BLACK);

    let mut row = 0usize;
    while row < VISIBLE_ROWS {
        let app_row = top_row + row;
        if app_row < TOTAL_ROWS {
            let mut col = 0usize;
            while col < COLS {
                let idx = app_row * COLS + col;
                if idx < ICON_COUNT {
                    let (x, y) = cell_position(col, row);
                    draw_icon(fb, icons, idx, x, y);

                    let label = ICON_LABELS[idx];
                    let label_w = label.len() as isize * FONT_CELL_W as isize * LABEL_SCALE;
                    let label_x = x + (ICON - label_w) / 2;
                    let label_y = y + ICON + ICON_LABEL_GAP;
                    draw_text(fb, label, label_x, label_y, LABEL_SCALE, COL_WHITE);
                }
                col += 1;
            }
        }
        row += 1;
    }

    fb.present();
}

/// The app index under framebuffer point (fx, fy) on the page starting at
/// `top_row`. Each icon's hit box spans its icon and label plus half the gap
/// to each neighbour, so the grid has no dead space between icons.
fn tap_target(fx: isize, fy: isize, top_row: usize) -> Option<usize> {
    let mut row = 0usize;
    while row < VISIBLE_ROWS {
        let mut col = 0usize;
        while col < COLS {
            let (x, y) = cell_position(col, row);
            if fx >= x - GAP_X / 2
                && fx < x + ICON + GAP_X / 2
                && fy >= y - GAP_Y / 2
                && fy < y + CELL_H + GAP_Y / 2
            {
                let idx = (top_row + row) * COLS + col;
                return if idx < ICON_COUNT { Some(idx) } else { None };
            }
            col += 1;
        }
        row += 1;
    }
    None
}

/// The program an icon launches and its NUL-terminated argv. GBC runs the
/// gbc-menu script through `/bin/sh` because the kernel does not yet start a
/// `#!` script by name.
fn app_command(idx: usize) -> Option<(&'static str, &'static [&'static [u8]])> {
    match ICON_LABELS[idx] {
        "FILES" => Some(("/bin/files", &[b"files\0"])),
        "GBC" => Some(("/bin/sh", &[b"sh\0", b"/bin/gbc-menu\0"])),
        _ => None,
    }
}

/// Runs `path` as a child and waits for it to exit. The child is in this
/// process's foreground group, so the glass goes to it when it asks for
/// graphics and returns here when it releases or exits. Home mode is then
/// reclaimed (a no-op while the glass is already here) and stale input dropped
/// before the caller redraws.
fn run_app(touch_fd: i32, path: &str, args: &[&[u8]]) {
    let haptic_fd = open("/dev/haptic0", O_RDONLY) as i32;
    if haptic_fd >= 0 {
        let _ = ioctl(haptic_fd, HAPTIC_IOC_TAP, 0);
        close(haptic_fd);
    }
    let mut argv = [core::ptr::null::<u8>(); 4];
    let mut k = 0usize;
    while k < args.len() && k + 1 < argv.len() {
        argv[k] = args[k].as_ptr();
        k += 1;
    }
    let pid = spawn(path, argv.as_ptr());
    if pid < 0 {
        out("launcher: cannot start ");
        out(path);
        out("\n");
    } else {
        let mut status = 0i32;
        let _ = waitpid(pid as i32, &mut status, 0);
    }
    let _ = ioctl(touch_fd, TOUCH_IOC_HOME_MODE, 1);
    while ioctl(touch_fd, TOUCH_IOC_APP_BUTTON, 0) > 0 {}
    while ioctl(touch_fd, TOUCH_IOC_APP_TAP, 0) > 0 {}
}

fn clamp_top_row(row: usize) -> usize {
    if row > MAX_TOP_ROW { MAX_TOP_ROW } else { row }
}

fn next_page(top_row: usize) -> usize {
    let page = top_row / VISIBLE_ROWS;
    if page + 1 < PAGE_COUNT {
        (page + 1) * VISIBLE_ROWS
    } else {
        page * VISIBLE_ROWS
    }
}

fn previous_page(top_row: usize) -> usize {
    let page = top_row / VISIBLE_ROWS;
    if page > 0 {
        (page - 1) * VISIBLE_ROWS
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn main(_argc: i32, _argv: *const *const u8) -> i32 {
    let mut fb = match Fb::open() {
        Some(f) => f,
        None => {
            out("launcher: no /dev/fb0\n");
            return 1;
        }
    };
    if fb.width() < FB_W || fb.height() < FB_H {
        out("launcher: framebuffer too small\n");
        return 1;
    }

    let mut icon_pixels = vec![0u8; ICON_PIXEL_BYTES * ICON_COUNT];
    if !decompress_icons(&mut icon_pixels, &ICON_DATA_LZSS) {
        out("launcher: icon data decode failed\n");
        return 1;
    }

    // Join seat0 as its foreground group, as a display server acquires its
    // virtual terminal. Programs started from here inherit the seat and the
    // group, so they own the glass while they run and it comes back here when
    // they exit.
    let glass_fd = open("/dev/glass", O_RDONLY) as i32;
    if glass_fd < 0 || ioctl(glass_fd, GLASS_SETCTTY, 0) < 0 {
        out("launcher: could not join seat0\n");
    }
    if glass_fd >= 0 {
        close(glass_fd);
    }

    let touch_fd = open("/dev/touch0", O_RDONLY) as i32;
    if touch_fd < 0 {
        out("launcher: no /dev/touch0\n");
        return 1;
    }
    if ioctl(touch_fd, TOUCH_IOC_HOME_MODE, 1) < 0 {
        out("launcher: home mode refused\n");
        close(touch_fd);
        return 1;
    }

    let wlan_fd = open("/dev/wlan0", O_RDONLY) as i32;
    let mut top_row = 0usize;
    render(&mut fb, &icon_pixels, top_row);

    let mut quit = false;
    while !quit {
        if wlan_fd >= 0 && ioctl(wlan_fd, WLAN_EMU_STOP, 0) > 0 {
            break;
        }
        let mut changed = false;
        loop {
            let code = ioctl(touch_fd, TOUCH_IOC_APP_BUTTON, 0);
            if code <= 0 {
                break;
            }
            match code {
                BUTTON_UP => {
                    let target = top_row.saturating_sub(1);
                    if target != top_row {
                        top_row = target;
                        changed = true;
                    }
                }
                BUTTON_DOWN => {
                    let target = clamp_top_row(top_row + 1);
                    if target != top_row {
                        top_row = target;
                        changed = true;
                    }
                }
                BUTTON_PAGE_UP => {
                    let target = previous_page(top_row);
                    if target != top_row {
                        top_row = target;
                        changed = true;
                    }
                }
                BUTTON_PAGE_DOWN => {
                    let target = next_page(top_row);
                    if target != top_row {
                        top_row = target;
                        changed = true;
                    }
                }
                BUTTON_QUIT => {
                    quit = true;
                    break;
                }
                _ => {}
            }
        }
        if quit {
            break;
        }
        loop {
            let tap = ioctl(touch_fd, TOUCH_IOC_APP_TAP, 0);
            if tap <= 0 || tap & TAP_PRESENT == 0 {
                break;
            }
            let fx = (tap >> 10) & 0x3FF;
            let fy = tap & 0x3FF;
            if let Some((path, args)) =
                tap_target(fx, fy, top_row).and_then(app_command)
            {
                run_app(touch_fd, path, args);
                changed = true;
                break;
            }
        }
        if changed {
            render(&mut fb, &icon_pixels, top_row);
        }
        sleep_ms(20);
    }

    let _ = ioctl(touch_fd, TOUCH_IOC_HOME_MODE, 0);
    close(touch_fd);
    if wlan_fd >= 0 {
        close(wlan_fd);
    }
    0
}

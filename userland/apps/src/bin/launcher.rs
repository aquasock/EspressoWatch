#![no_std]
#![no_main]

//! `launcher` — the watch's app-grid launcher, currently a static display.
//!
//! Draws the approved 4x4 icon grid on the 320x400 framebuffer: 64x64 dark-grey
//! tiles with violet rounded borders, native 32x32 FatCow icons centred inside,
//! and 1x Lumen labels underneath. It claims app mode so the console and network
//! park and the margins relabel like the Files launcher. There is no navigation
//! yet; the Quit button exits.

extern crate alloc;

use libc::{close, ioctl, open, sleep_ms, write, O_RDONLY};
use libfb::Fb;

#[path = "../launcher_icons.rs"]
mod launcher_icons;
use launcher_icons::{ICONS, ICON_PIXEL_BYTES};

#[path = "../../../../kernel/src/drivers/font_lumen.rs"]
mod font_lumen;
use font_lumen::{FONT, FONT_CELL_H, FONT_CELL_W, FONT_FIRST, FONT_LAST};

const TOUCH_IOC_APP_MODE: u32 = 0x4905;
const TOUCH_IOC_APP_BUTTON: u32 = 0x4906;
const WLAN_EMU_STOP: u32 = 6;
const BUTTON_QUIT: isize = 3;

const FB_W: usize = 320;
const FB_H: usize = 400;

const TILE: isize = 64;
const ICON: isize = 32;
const COLS: usize = 4;
const ROWS: usize = 4;
const GAP_X: isize = 12;
const MARGIN_X: isize = 14;
const MARGIN_TOP: isize = 20;
const ICON_LABEL_GAP: isize = 4;
const LABEL_H: isize = FONT_CELL_H as isize;
const CELL_H: isize = TILE + ICON_LABEL_GAP + LABEL_H;
const GAP_Y: isize = (FB_H as isize - 2 * MARGIN_TOP - ROWS as isize * CELL_H)
    / (ROWS as isize - 1);
const SELECTED: usize = 0;

const COL_BLACK: u16 = 0x0000;
const COL_WHITE: u16 = 0xFFFF;
const COL_GREEN: u16 = 0x07E0;
const COL_VIOLET: u16 = 0x58CB;
const COL_FILL: u16 = 0x10A2;

fn out(s: &str) {
    let _ = write(1, s.as_bytes());
}

fn round_pixel_has(x: isize, y: isize, x0: isize, y0: isize, x1: isize, y1: isize, r: isize) -> bool {
    if x < x0 || x > x1 || y < y0 || y > y1 {
        return false;
    }
    if r <= 0 {
        return true;
    }
    let cx;
    let cy;
    if x < x0 + r && y < y0 + r {
        cx = x0 + r;
        cy = y0 + r;
    } else if x > x1 - r && y < y0 + r {
        cx = x1 - r;
        cy = y0 + r;
    } else if x < x0 + r && y > y1 - r {
        cx = x0 + r;
        cy = y1 - r;
    } else if x > x1 - r && y > y1 - r {
        cx = x1 - r;
        cy = y1 - r;
    } else {
        return true;
    }
    let dx = x - cx;
    let dy = y - cy;
    dx * dx + dy * dy <= r * r
}

fn fill_round_rect(
    fb: &mut Fb,
    x: isize,
    y: isize,
    w: isize,
    h: isize,
    r: isize,
    color: u16,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let x1 = x + w - 1;
    let y1 = y + h - 1;
    let mut row = 0isize;
    while row < h {
        let py = y + row;
        let mut left = 0isize;
        while left < w && !round_pixel_has(x + left, py, x, y, x1, y1, r) {
            left += 1;
        }
        let mut right = w;
        while right > left && !round_pixel_has(x + right - 1, py, x, y, x1, y1, r) {
            right -= 1;
        }
        if right > left {
            fb.fill_rect(x + left, py, (right - left) as usize, 1, color);
        }
        row += 1;
    }
}

fn draw_text(fb: &mut Fb, text: &str, x: isize, y: isize, color: u16) {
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
                    fb.fill_rect(cx + start, y + gy, (gx - start) as usize, 1, color);
                } else {
                    gx += 1;
                }
            }
            gy += 1;
        }
        cx += cell_w;
    }
}

fn decode_pixel(pixels: &[u8; ICON_PIXEL_BYTES], px: usize, py: usize) -> usize {
    let bit = (py * ICON as usize + px) * 5;
    let byte = bit / 8;
    let shift = bit % 8;
    let mut v = (pixels[byte] as u32) >> shift;
    if shift > 3 {
        v |= (pixels[byte + 1] as u32) << (8 - shift);
    }
    (v & 31) as usize
}

fn draw_icon(fb: &mut Fb, idx: usize, x: isize, y: isize) {
    if idx >= launcher_icons::ICON_COUNT {
        return;
    }
    let icon = &ICONS[idx];
    let mut py = 0usize;
    while py < ICON as usize {
        let mut px = 0usize;
        while px < ICON as usize {
            let ci = decode_pixel(&icon.pixels, px, py);
            let color = icon.palette[ci];
            fb.fill_rect(x + px as isize, y + py as isize, 1, 1, color);
            px += 1;
        }
        py += 1;
    }
}

fn tile_position(index: usize) -> (isize, isize) {
    let col = (index % COLS) as isize;
    let row = (index / COLS) as isize;
    (
        MARGIN_X + col * (TILE + GAP_X),
        MARGIN_TOP + row * (CELL_H + GAP_Y),
    )
}

fn render(fb: &mut Fb) {
    fb.fill_rect(0, 0, FB_W, FB_H, COL_BLACK);

    let mut i = 0usize;
    while i < ICONS.len() {
        let (x, y) = tile_position(i);
        let selected = i == SELECTED;

        if selected {
            // 3 px green selection outline around the 64x64 tile.
            fill_round_rect(fb, x, y, TILE, TILE, 10, COL_GREEN);
            fill_round_rect(fb, x + 3, y + 3, TILE - 6, TILE - 6, 7, COL_FILL);
        } else {
            // 2 px violet tile border.
            fill_round_rect(fb, x, y, TILE, TILE, 10, COL_VIOLET);
            fill_round_rect(fb, x + 2, y + 2, TILE - 4, TILE - 4, 8, COL_FILL);
        }

        let icon_off = (TILE - ICON) / 2;
        draw_icon(fb, i, x + icon_off, y + icon_off);

        let label = ICONS[i].label;
        let label_w = label.len() as isize * FONT_CELL_W as isize;
        let label_y = y + TILE + ICON_LABEL_GAP;

        if selected {
            let bar_w = if label_w + 4 > TILE { label_w + 4 } else { TILE };
            let bar_x = x - (bar_w - TILE) / 2;
            fill_round_rect(fb, bar_x, label_y - 1, bar_w, LABEL_H + 2, 3, COL_GREEN);
        }

        let ink = if selected { COL_BLACK } else { COL_WHITE };
        let label_x = x + (TILE - label_w) / 2;
        draw_text(fb, label, label_x, label_y, ink);
        i += 1;
    }

    fb.present();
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

    let touch_fd = open("/dev/touch0", O_RDONLY) as i32;
    if touch_fd < 0 {
        out("launcher: no /dev/touch0\n");
        return 1;
    }
    if ioctl(touch_fd, TOUCH_IOC_APP_MODE, 1) < 0 {
        out("launcher: app mode refused\n");
        close(touch_fd);
        return 1;
    }

    let wlan_fd = open("/dev/wlan0", O_RDONLY) as i32;
    render(&mut fb);

    loop {
        if wlan_fd >= 0 && ioctl(wlan_fd, WLAN_EMU_STOP, 0) > 0 {
            break;
        }
        let code = ioctl(touch_fd, TOUCH_IOC_APP_BUTTON, 0);
        if code == BUTTON_QUIT {
            break;
        }
        sleep_ms(20);
    }

    let _ = ioctl(touch_fd, TOUCH_IOC_APP_MODE, 0);
    close(touch_fd);
    if wlan_fd >= 0 {
        close(wlan_fd);
    }
    0
}

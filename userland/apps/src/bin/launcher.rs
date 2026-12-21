#![no_std]
#![no_main]

//! `launcher` — the watch's app-grid launcher, currently a static display.
//!
//! Draws the approved 3x3 icon grid on the 320x400 framebuffer: nine 64x64
//! Tabler outline icons at 1x with no tile background or border, 2x Lumen
//! labels beneath them, and the selected icon and label bar in the selection
//! green. It claims app mode so the console and network park and the margins
//! relabel like the Files launcher. There is no navigation yet; the Quit
//! button exits.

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

const ICON: isize = 64;
const COLS: usize = 3;
const ROWS: usize = 3;
const MARGIN_X: isize = 20;
const MARGIN_TOP: isize = 24;
const GAP_X: isize = (FB_W as isize - 2 * MARGIN_X - COLS as isize * ICON)
    / (COLS as isize - 1);
const ICON_LABEL_GAP: isize = 4;
const LABEL_SCALE: isize = 2;
const LABEL_H: isize = FONT_CELL_H as isize * LABEL_SCALE;
const CELL_H: isize = ICON + ICON_LABEL_GAP + LABEL_H;
const GAP_Y: isize = (FB_H as isize - 2 * MARGIN_TOP - ROWS as isize * CELL_H)
    / (ROWS as isize - 1);
const SELECTED: usize = 0;

const COL_BLACK: u16 = 0x0000;
const COL_WHITE: u16 = 0xFFFF;
const COL_GREEN: u16 = 0x07E0;
/// Exact margin-border purple, used for inactive launcher icons.
const COL_PURPLE: u16 = 0x58CB;

/// RGB565 shades for the 2-bit coverage levels (0, 1/3, 2/3, full) of an
/// inactive purple icon and of a selection-green icon on the black framebuffer.
const PURPLE_LEVELS: [u16; 4] = [COL_BLACK, 0x2044, 0x3887, COL_PURPLE];
const GREEN_LEVELS: [u16; 4] = [COL_BLACK, 0x02A0, 0x0540, COL_GREEN];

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

fn fill_round_rect(fb: &mut Fb, x: isize, y: isize, w: isize, h: isize, r: isize, color: u16) {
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

/// Returns the 2-bit coverage level for pixel `i` of a packed icon.
fn icon_level(pixels: &[u8; ICON_PIXEL_BYTES], i: usize) -> usize {
    let byte = pixels[i / 4];
    ((byte >> (6 - (i % 4) * 2)) & 3) as usize
}

fn draw_icon(fb: &mut Fb, idx: usize, x: isize, y: isize, levels: &[u16; 4]) {
    if idx >= launcher_icons::ICON_COUNT {
        return;
    }
    let icon = &ICONS[idx];
    let size = launcher_icons::ICON_SIZE;
    let mut py = 0usize;
    while py < size {
        let mut px = 0usize;
        while px < size {
            let level = icon_level(&icon.pixels, py * size + px);
            if level == 0 {
                px += 1;
                continue;
            }
            let start = px;
            let mut end = px + 1;
            while end < size && icon_level(&icon.pixels, py * size + end) == level {
                end += 1;
            }
            fb.fill_rect(
                x + start as isize,
                y + py as isize,
                end - start,
                1,
                levels[level],
            );
            px = end;
        }
        py += 1;
    }
}

fn icon_position(index: usize) -> (isize, isize) {
    let col = (index % COLS) as isize;
    let row = (index / COLS) as isize;
    (
        MARGIN_X + col * (ICON + GAP_X),
        MARGIN_TOP + row * (CELL_H + GAP_Y),
    )
}

fn render(fb: &mut Fb) {
    fb.fill_rect(0, 0, FB_W, FB_H, COL_BLACK);

    let mut i = 0usize;
    while i < ICONS.len() {
        let (x, y) = icon_position(i);
        let selected = i == SELECTED;
        let levels = if selected { GREEN_LEVELS } else { PURPLE_LEVELS };
        draw_icon(fb, i, x, y, &levels);

        let label = ICONS[i].label;
        let label_w = label.len() as isize * FONT_CELL_W as isize * LABEL_SCALE;
        let label_y = y + ICON + ICON_LABEL_GAP;

        if selected {
            let bar_w = label_w + 4;
            let bar_x = x + ICON / 2 - bar_w / 2;
            fill_round_rect(fb, bar_x, label_y - 1, bar_w, LABEL_H + 2, 3, COL_GREEN);
        }

        let ink = if selected { COL_BLACK } else { COL_WHITE };
        let label_x = x + (ICON - label_w) / 2;
        draw_text(fb, label, label_x, label_y, LABEL_SCALE, ink);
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

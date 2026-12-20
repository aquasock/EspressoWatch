#![no_std]
#![no_main]

//! `files` — a file launcher for the watch glass.
//!
//! Draws the approved launcher chrome on the 320x400 framebuffer: a location
//! bar with a green position counter, a violet divider, single-row directory
//! entries with a green selection bar, and a right-hand scrollbar. While the
//! app runs it claims the gesture margins through `/dev/touch0`, which parks
//! the console, status strip and network and relabels the margin buttons for
//! the launcher (right column PgUp/PgDn, bottom strip Up/Enter/Quit).

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;
use core::fmt::Write as _;

use libc::{arg, close, ioctl, open, readdir, sleep_ms, write, O_RDONLY};
use libfb::Fb;

#[path = "../../../../kernel/src/drivers/font_lumen.rs"]
mod font_lumen;
use font_lumen::{FONT, FONT_CELL_H, FONT_CELL_W, FONT_FIRST, FONT_LAST};

const TOUCH_IOC_APP_MODE: u32 = 0x4905;
const TOUCH_IOC_APP_BUTTON: u32 = 0x4906;
const WLAN_EMU_STOP: u32 = 6;

const BUTTON_NEXT: isize = 1;
const BUTTON_ENTER: isize = 2;
const BUTTON_QUIT: isize = 3;
const BUTTON_LEFT: isize = 4;
const BUTTON_RIGHT: isize = 5;
const BUTTON_UP: isize = 6;
const BUTTON_DOWN: isize = 7;

const SD_ROOT: &str = "/mnt/sd";

const FB_W: usize = 320;
const FB_H: usize = 400;
const SCALE: isize = 2;
const LIST_TOP: isize = 32;
/// One entry is one 2x Lumen cell tall: 20 px, no second-row padding.
const ROW_H: isize = FONT_CELL_H as isize * SCALE;
/// Rows that fit between the divider and the bottom of the framebuffer.
const VISIBLE: usize = 18;
const LIST_CLIP_X1: isize = 314;

const COL_BLACK: u16 = 0x0000;
const COL_WHITE: u16 = 0xFFFF;
const COL_GREEN: u16 = 0x07E0;
const COL_VIOLET: u16 = 0x58CB;
const COL_GREY: u16 = 0x10A2;

struct Entry {
    name: String,
    is_dir: bool,
}

fn out(s: &str) {
    let _ = write(1, s.as_bytes());
}

fn lower_byte(b: u8) -> u8 {
    if b.is_ascii_uppercase() {
        b + 32
    } else {
        b
    }
}

fn cmp_names(a: &str, b: &str) -> Ordering {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let n = ab.len().min(bb.len());
    let mut i = 0usize;
    while i < n {
        let ca = lower_byte(ab[i]);
        let cb = lower_byte(bb[i]);
        if ca != cb {
            return ca.cmp(&cb);
        }
        i += 1;
    }
    ab.len().cmp(&bb.len())
}

fn load_dir(path: &str) -> Vec<Entry> {
    let mut buf: Vec<u8> = Vec::new();
    buf.resize(131072, 0u8);
    let n = readdir(path, &mut buf);
    if n <= 0 {
        return Vec::new();
    }
    let limit = n as usize;
    let mut entries: Vec<Entry> = Vec::new();
    let mut pos = 0usize;
    while pos + 11 <= limit {
        let kind = buf[pos + 8];
        let name_len =
            u16::from_le_bytes([buf[pos + 9], buf[pos + 10]]) as usize;
        pos += 11;
        if pos + name_len > limit {
            break;
        }
        if let Ok(name) = core::str::from_utf8(&buf[pos..pos + name_len]) {
            if name != "." && name != ".." {
                entries.push(Entry {
                    name: String::from(name),
                    is_dir: kind == 2,
                });
            }
        }
        pos += name_len;
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| cmp_names(&a.name, &b.name))
    });
    entries
}

fn join_path(dir: &str, name: &str) -> String {
    let mut s = String::from(dir);
    if !s.ends_with('/') {
        s.push('/');
    }
    s.push_str(name);
    s
}

fn parent_path(path: &str) -> String {
    if path == SD_ROOT {
        return String::from(SD_ROOT);
    }
    if let Some(idx) = path.rfind('/') {
        if idx >= SD_ROOT.len() {
            return String::from(&path[..idx]);
        }
    }
    String::from(SD_ROOT)
}

fn display_path(path: &str) -> &str {
    if path == SD_ROOT {
        "/"
    } else {
        path.strip_prefix("/mnt/sd/").unwrap_or(path)
    }
}

fn counter_string(selected: usize, total: usize) -> String {
    let mut s = String::new();
    let shown = if total == 0 { 0 } else { selected + 1 };
    let _ = write!(&mut s, "{}/{}", shown, total);
    s
}

fn draw_text(
    fb: &mut Fb,
    text: &str,
    x: isize,
    y: isize,
    scale: isize,
    color: u16,
    clip_x1: isize,
) {
    let mut cx = x;
    let cell_w = FONT_CELL_W as isize;
    let cell_h = FONT_CELL_H as isize;
    for byte in text.bytes() {
        if cx >= clip_x1 {
            break;
        }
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
                    let px = cx + start * scale;
                    let w = (gx - start) * scale;
                    if px < clip_x1 {
                        let w = if px + w > clip_x1 { clip_x1 - px } else { w };
                        if w > 0 {
                            fb.fill_rect(
                                px,
                                y + gy * scale,
                                w as usize,
                                scale as usize,
                                color,
                            );
                        }
                    }
                } else {
                    gx += 1;
                }
            }
            gy += 1;
        }
        cx += cell_w * scale;
    }
}

fn text_width_px(s: &str) -> isize {
    s.len() as isize * FONT_CELL_W as isize * SCALE
}

struct State {
    path: String,
    entries: Vec<Entry>,
    selected: usize,
    top: usize,
}

impl State {
    fn new(path: String) -> Self {
        let entries = load_dir(&path);
        State {
            path,
            entries,
            selected: 0,
            top: 0,
        }
    }

    fn clamp(&mut self) {
        let n = self.entries.len();
        if n == 0 {
            self.selected = 0;
            self.top = 0;
            return;
        }
        if self.selected >= n {
            self.selected = n - 1;
        }
        if self.selected < self.top {
            self.top = self.selected;
        } else if self.selected >= self.top + VISIBLE {
            self.top = self.selected + 1 - VISIBLE;
        }
        let max_top = n.saturating_sub(VISIBLE);
        if self.top > max_top {
            self.top = max_top;
        }
    }

    fn move_by(&mut self, delta: isize) {
        let n = self.entries.len();
        if n == 0 {
            return;
        }
        let mut s = self.selected as isize + delta;
        if s < 0 {
            s = 0;
        }
        if s >= n as isize {
            s = n as isize - 1;
        }
        self.selected = s as usize;
        self.clamp();
    }

    fn enter(&mut self) {
        if self.selected >= self.entries.len() {
            return;
        }
        if !self.entries[self.selected].is_dir {
            return;
        }
        let next = join_path(&self.path, &self.entries[self.selected].name);
        let entries = load_dir(&next);
        self.path = next;
        self.entries = entries;
        self.selected = 0;
        self.top = 0;
    }

    fn up(&mut self) {
        let next = parent_path(&self.path);
        if next == self.path {
            return;
        }
        let entries = load_dir(&next);
        self.path = next;
        self.entries = entries;
        self.selected = 0;
        self.top = 0;
    }
}

fn render(fb: &mut Fb, st: &State) {
    fb.fill_rect(0, 0, FB_W, FB_H, COL_BLACK);

    let count = counter_string(st.selected, st.entries.len());
    let count_w = text_width_px(&count);
    let count_x = FB_W as isize - 4 - count_w;
    draw_text(fb, &count, count_x, 4, SCALE, COL_GREEN, FB_W as isize);
    draw_text(fb, display_path(&st.path), 4, 4, SCALE, COL_WHITE, count_x - 8);

    // Violet divider under the location bar.
    fb.fill_rect(4, 28, 312, 2, COL_VIOLET);

    let n = st.entries.len();
    let mut row = 0usize;
    while row < VISIBLE {
        let idx = st.top + row;
        if idx >= n {
            break;
        }
        let top = LIST_TOP + row as isize * ROW_H;
        let selected = idx == st.selected;
        if selected {
            fb.fill_rect(2, top, 312, ROW_H as usize, COL_GREEN);
        }
        let color = if selected {
            COL_BLACK
        } else if st.entries[idx].is_dir {
            COL_GREEN
        } else {
            COL_WHITE
        };
        draw_text(fb, &st.entries[idx].name, 4, top, SCALE, color, LIST_CLIP_X1);
        row += 1;
    }

    // Scrollbar: grey track, green thumb proportional to the visible window.
    let track_x: isize = 315;
    let track_w: usize = 4;
    let track_y = LIST_TOP;
    let track_h = VISIBLE as isize * ROW_H;
    fb.fill_rect(track_x, track_y, track_w, track_h as usize, COL_GREY);
    if n > 0 {
        let thumb_h = if n <= VISIBLE {
            track_h
        } else {
            let prop = (track_h * VISIBLE as isize) / n as isize;
            if prop < 28 { 28 } else { prop }
        };
        let max_top = n.saturating_sub(VISIBLE);
        let range = (track_h - thumb_h).max(0);
        let thumb_y = if max_top == 0 {
            track_y
        } else {
            track_y + (range * st.top as isize) / max_top as isize
        };
        fb.fill_rect(track_x, thumb_y, track_w, thumb_h as usize, COL_GREEN);
    }

    fb.present();
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    let initial = if argc > 1 {
        let a = unsafe { arg(argv, 1) };
        if a.starts_with('/') {
            String::from(a)
        } else {
            join_path(SD_ROOT, a)
        }
    } else {
        String::from(SD_ROOT)
    };

    let mut fb = match Fb::open() {
        Some(f) => f,
        None => {
            out("files: no /dev/fb0\n");
            return 1;
        }
    };
    if fb.width() < FB_W || fb.height() < FB_H {
        out("files: framebuffer too small\n");
        return 1;
    }

    let touch_fd = open("/dev/touch0", O_RDONLY) as i32;
    if touch_fd < 0 {
        out("files: no /dev/touch0\n");
        return 1;
    }
    if ioctl(touch_fd, TOUCH_IOC_APP_MODE, 1) < 0 {
        out("files: app mode refused\n");
        close(touch_fd);
        return 1;
    }

    let wlan_fd = open("/dev/wlan0", O_RDONLY) as i32;
    let mut st = State::new(initial);
    st.clamp();
    render(&mut fb, &st);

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
                    st.move_by(-1);
                    changed = true;
                }
                BUTTON_DOWN => {
                    st.move_by(1);
                    changed = true;
                }
                BUTTON_LEFT => {
                    st.move_by(-(VISIBLE as isize));
                    changed = true;
                }
                BUTTON_RIGHT => {
                    st.move_by(VISIBLE as isize);
                    changed = true;
                }
                BUTTON_NEXT => {
                    st.up();
                    changed = true;
                }
                BUTTON_ENTER => {
                    st.enter();
                    changed = true;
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
        if changed {
            render(&mut fb, &st);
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

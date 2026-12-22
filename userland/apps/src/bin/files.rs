#![no_std]
#![no_main]

//! `files` — a file launcher for the watch glass.
//!
//! Draws the approved launcher chrome on the 320x400 framebuffer: a location
//! bar with a green position counter, a violet divider, single-row directory
//! entries with a green selection bar, and a right-hand scrollbar. While the
//! app runs it holds the glass through `/dev/glass` with its own margin
//! layout (right column PgUp/PgDn and arrows, bottom strip Up/Enter/Quit) and
//! reads those keys from `/dev/input/event0`; the status strip and network
//! keep running.
//!
//! `files [--pick] [path]`: a path naming a file opens its folder with that
//! file selected. Enter on a file opens it with its default application
//! through `xdg-open`, waiting underneath until it exits. With `--pick` it is
//! a file chooser in the manner of `zenity --file-selection`: Enter on a file
//! prints its full path on stdout and exits 0, Quit (or the power key) exits
//! 1, so a script can write `rom=$(files --pick /mnt/sd/media)`. Diagnostics go to stderr so they never
//! land in a captured path.

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;
use core::fmt::Write as _;

use libc::{arg, readdir, uptime_ms, write};
use libfb::Fb;

#[path = "../glass_input.rs"]
mod glass_input;
use glass_input::{
    Glass, Input, APP_LAYOUT, KEY_BACKSPACE, KEY_DOWN, KEY_ENTER, KEY_ESC, KEY_PAGEDOWN,
    KEY_PAGEUP, KEY_POWER, KEY_UP,
};

#[path = "../../../../kernel/src/drivers/font_lumen.rs"]
mod font_lumen;
use font_lumen::{FONT, FONT_CELL_H, FONT_CELL_W, FONT_FIRST, FONT_LAST};

const SD_ROOT: &str = "/mnt/sd";
/// The watch's filesystem root.
const INTERNAL_ROOT: &str = "/";
/// Virtual root above the filesystem root.
const STORAGE_ROOT: &str = "";
const FILESYSTEM_LABEL: &str = "Filesystem";

const FB_W: usize = 320;
const FB_H: usize = 400;
const SCALE: isize = 2;
const LIST_TOP: isize = 32;
/// One entry is one 2x Lumen cell tall: 20 px, no second-row padding.
const ROW_H: isize = FONT_CELL_H as isize * SCALE;
/// Rows that fit between the divider and the bottom of the framebuffer.
const VISIBLE: usize = 18;
const LIST_CLIP_X0: isize = 4;
const LIST_CLIP_X1: isize = 314;
/// Delay before a selected label that does not fit starts scrolling, and the
/// pause at the end before it jumps back to the start: 1 s.
const SCROLL_DELAY_MS: usize = 1000;
/// Marquee speed in pixels per second, slow enough to read at 2x.
const SCROLL_SPEED_PX_S: usize = 40;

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
    let _ = write(2, s.as_bytes());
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Volume {
    Storage,
    Sd,
    Internal,
}

fn volume_for_path(path: &str) -> Volume {
    if path.is_empty() {
        Volume::Storage
    } else if path == SD_ROOT || path.starts_with("/mnt/sd/") {
        Volume::Sd
    } else {
        Volume::Internal
    }
}

fn storage_entries() -> Vec<Entry> {
    let mut entries = Vec::new();
    entries.push(Entry {
        name: String::from(FILESYSTEM_LABEL),
        is_dir: true,
    });
    entries
}

fn entries_for(path: &str) -> Vec<Entry> {
    if path == STORAGE_ROOT {
        storage_entries()
    } else {
        load_dir(path)
    }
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

fn parent_path(path: &str, volume: Volume) -> String {
    match volume {
        Volume::Storage => String::from(STORAGE_ROOT),
        Volume::Sd => {
            if path == SD_ROOT {
                return String::from(STORAGE_ROOT);
            }
            if let Some(idx) = path.rfind('/') {
                if idx >= SD_ROOT.len() {
                    return String::from(&path[..idx]);
                }
            }
            String::from(SD_ROOT)
        }
        Volume::Internal => {
            if path == INTERNAL_ROOT {
                return String::from(STORAGE_ROOT);
            }
            if let Some(idx) = path.rfind('/') {
                if idx == 0 {
                    return String::from(INTERNAL_ROOT);
                }
                return String::from(&path[..idx]);
            }
            String::from(INTERNAL_ROOT)
        }
    }
}

fn display_path(path: &str, volume: Volume) -> &str {
    match volume {
        Volume::Storage => "/",
        Volume::Sd => {
            if path == SD_ROOT {
                "/mnt/sd"
            } else {
                path.strip_prefix("/mnt/sd/").unwrap_or(path)
            }
        }
        Volume::Internal => {
            if path == INTERNAL_ROOT {
                FILESYSTEM_LABEL
            } else {
                path.strip_prefix('/').unwrap_or(path)
            }
        }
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
    clip_x0: isize,
    clip_x1: isize,
) {
    let mut cx = x;
    let cell_w = FONT_CELL_W as isize;
    let cell_h = FONT_CELL_H as isize;
    for byte in text.bytes() {
        if cx >= clip_x1 {
            break;
        }
        let cell_w_px = cell_w * scale;
        if cx + cell_w_px <= clip_x0 {
            cx += cell_w_px;
            continue;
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
                    let mut px = cx + start * scale;
                    let mut w = (gx - start) * scale;
                    if px < clip_x0 {
                        w -= clip_x0 - px;
                        px = clip_x0;
                    }
                    if px < clip_x1 {
                        if px + w > clip_x1 {
                            w = clip_x1 - px;
                        }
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
        cx += cell_w_px;
    }
}

fn text_width_px(s: &str) -> isize {
    s.len() as isize * FONT_CELL_W as isize * SCALE
}

struct State {
    path: String,
    volume: Volume,
    entries: Vec<Entry>,
    selected: usize,
    top: usize,
}

impl State {
    /// Opens `path`; when it names a file, opens its folder with that file
    /// selected instead.
    fn open(path: String) -> Self {
        if let Some(idx) = path.rfind('/') {
            if idx + 1 < path.len() {
                let parent = if idx == 0 {
                    String::from(INTERNAL_ROOT)
                } else {
                    String::from(&path[..idx])
                };
                let name = &path[idx + 1..];
                let entries = entries_for(&parent);
                if let Some(i) = entries.iter().position(|e| !e.is_dir && e.name == name) {
                    let volume = volume_for_path(&parent);
                    let mut st = State {
                        path: parent,
                        volume,
                        entries,
                        selected: i,
                        top: 0,
                    };
                    st.clamp();
                    return st;
                }
            }
        }
        State::new(path)
    }

    fn new(path: String) -> Self {
        let volume = volume_for_path(&path);
        let entries = entries_for(&path);
        State {
            path,
            volume,
            entries,
            selected: 0,
            top: 0,
        }
    }

    /// Reads the current folder again, keeping the selected name selected.
    fn reload(&mut self) {
        let name = self.entries.get(self.selected).map(|e| e.name.clone());
        self.entries = entries_for(&self.path);
        if let Some(name) = name {
            if let Some(i) = self.entries.iter().position(|e| e.name == name) {
                self.selected = i;
            }
        }
        self.clamp();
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

    /// Opens the selected folder, or returns the full path of the selected
    /// file for the caller to act on.
    fn enter(&mut self) -> Option<String> {
        if self.selected >= self.entries.len() {
            return None;
        }
        if !self.entries[self.selected].is_dir {
            if self.volume == Volume::Storage {
                return None;
            }
            return Some(join_path(&self.path, &self.entries[self.selected].name));
        }
        let (next, next_volume) = if self.volume == Volume::Storage {
            let name = self.entries[self.selected].name.as_str();
            if name == FILESYSTEM_LABEL {
                (String::from(INTERNAL_ROOT), Volume::Internal)
            } else {
                return None;
            }
        } else {
            (
                join_path(&self.path, &self.entries[self.selected].name),
                self.volume,
            )
        };
        let entries = entries_for(&next);
        self.path = next;
        self.volume = next_volume;
        self.entries = entries;
        self.selected = 0;
        self.top = 0;
        None
    }

    fn up(&mut self) {
        let next = parent_path(&self.path, self.volume);
        let next_volume = if next == STORAGE_ROOT {
            Volume::Storage
        } else {
            self.volume
        };
        if next == self.path && next_volume == self.volume {
            return;
        }
        let entries = entries_for(&next);
        self.path = next;
        self.volume = next_volume;
        self.entries = entries;
        self.selected = 0;
        self.top = 0;
    }
}

/// How far the selected label must travel left for its end to be visible.
fn selected_max_offset(st: &State) -> isize {
    if st.selected >= st.entries.len() {
        return 0;
    }
    let w = text_width_px(&st.entries[st.selected].name);
    let avail = LIST_CLIP_X1 - LIST_CLIP_X0;
    if w > avail { w - avail } else { 0 }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScrollPhase {
    /// First 1 s after the selection lands on an entry that does not fit.
    StartDelay,
    /// Sliding left until the label's end is visible.
    Scrolling,
    /// 1 s pause at the end before jumping back to the start.
    EndHold,
}

/// Marquee state for the selected row: after 1 s at the start it scrolls left
/// at `SCROLL_SPEED_PX_S` until the end of the name is visible, holds 1 s,
/// jumps back to the start and scrolls again.
struct ScrollState {
    path: String,
    selected: usize,
    phase: ScrollPhase,
    t0: usize,
    offset: isize,
    max: isize,
}

impl ScrollState {
    fn new(st: &State) -> Self {
        ScrollState {
            path: st.path.clone(),
            selected: st.selected,
            phase: ScrollPhase::StartDelay,
            t0: uptime_ms(),
            offset: 0,
            max: selected_max_offset(st),
        }
    }

    fn reset(&mut self, st: &State, now: usize) {
        self.path.clear();
        self.path.push_str(&st.path);
        self.selected = st.selected;
        self.phase = ScrollPhase::StartDelay;
        self.t0 = now;
        self.offset = 0;
        self.max = selected_max_offset(st);
    }

    /// Advances the marquee; returns true when the rendered offset changed.
    fn update(&mut self, st: &State, now: usize) -> bool {
        if self.path != st.path || self.selected != st.selected {
            self.reset(st, now);
            return true;
        }
        self.max = selected_max_offset(st);
        if self.max <= 0 {
            if self.offset != 0 {
                self.offset = 0;
                return true;
            }
            return false;
        }
        match self.phase {
            ScrollPhase::StartDelay => {
                if now.saturating_sub(self.t0) >= SCROLL_DELAY_MS {
                    self.phase = ScrollPhase::Scrolling;
                    self.t0 = now;
                }
                false
            }
            ScrollPhase::Scrolling => {
                let elapsed = now.saturating_sub(self.t0);
                let off = ((elapsed as u64 * SCROLL_SPEED_PX_S as u64) / 1000) as isize;
                if off >= self.max {
                    let changed = self.offset != self.max;
                    self.offset = self.max;
                    self.phase = ScrollPhase::EndHold;
                    self.t0 = now;
                    changed
                } else if off != self.offset {
                    self.offset = off;
                    true
                } else {
                    false
                }
            }
            ScrollPhase::EndHold => {
                if now.saturating_sub(self.t0) >= SCROLL_DELAY_MS {
                    // Snap back to the start, then wait the same 1 s before
                    // starting the next pass.
                    self.offset = 0;
                    self.phase = ScrollPhase::StartDelay;
                    self.t0 = now;
                    true
                } else {
                    false
                }
            }
        }
    }
}

fn render(fb: &mut Fb, st: &State, scroll_offset: isize) {
    fb.fill_rect(0, 0, FB_W, FB_H, COL_BLACK);

    let count = counter_string(st.selected, st.entries.len());
    let count_w = text_width_px(&count);
    let count_x = FB_W as isize - 4 - count_w;
    draw_text(fb, &count, count_x, 4, SCALE, COL_GREEN, count_x, FB_W as isize);
    draw_text(
        fb,
        display_path(&st.path, st.volume),
        4,
        4,
        SCALE,
        COL_WHITE,
        4,
        count_x - 8,
    );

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
        let tx = if selected {
            LIST_CLIP_X0 - scroll_offset
        } else {
            LIST_CLIP_X0
        };
        draw_text(
            fb,
            &st.entries[idx].name,
            tx,
            top,
            SCALE,
            color,
            LIST_CLIP_X0,
            LIST_CLIP_X1,
        );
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

/// Opens `file` with its default application through `xdg-open` and waits,
/// as a shell runs a program in the foreground; the glass comes back when the
/// application exits. A file no application handles leaves Files as it was.
fn open_with_default(glass: &mut Glass, file: &str) {
    let mut path: Vec<u8> = Vec::with_capacity(file.len() + 1);
    path.extend_from_slice(file.as_bytes());
    path.push(0);
    let argv = [b"xdg-open\0".as_ptr(), path.as_ptr(), core::ptr::null()];
    let _ = glass.run("/bin/xdg-open", argv.as_ptr());
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    let mut pick = false;
    let mut initial = String::from(SD_ROOT);
    let mut i = 1;
    while i < argc {
        let a = unsafe { arg(argv, i) };
        if a == "--pick" {
            pick = true;
        } else if a.starts_with('/') {
            initial = String::from(a);
        } else if !a.is_empty() {
            initial = join_path(SD_ROOT, a);
        }
        i += 1;
    }
    while initial.len() > 1 && initial.ends_with('/') {
        initial.pop();
    }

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

    let mut glass = match Glass::open("files", &APP_LAYOUT) {
        Some(g) => g,
        None => return 1,
    };

    let mut st = State::open(initial);
    st.clamp();
    let mut scroll = ScrollState::new(&st);
    render(&mut fb, &st, scroll.offset);

    let mut quit = false;
    let mut picked: Option<String> = None;
    while !quit {
        let mut changed = false;
        while let Some(input) = glass.next() {
            let Input::Key(code) = input else {
                continue;
            };
            match code {
                KEY_UP => {
                    st.move_by(-1);
                    changed = true;
                }
                KEY_DOWN => {
                    st.move_by(1);
                    changed = true;
                }
                KEY_PAGEUP => {
                    st.move_by(-(VISIBLE as isize));
                    changed = true;
                }
                KEY_PAGEDOWN => {
                    st.move_by(VISIBLE as isize);
                    changed = true;
                }
                KEY_BACKSPACE => {
                    st.up();
                    changed = true;
                }
                KEY_ENTER => {
                    if let Some(file) = st.enter() {
                        if pick {
                            picked = Some(file);
                            quit = true;
                            break;
                        }
                        open_with_default(&mut glass, &file);
                        // The application may have drawn over the frame, and
                        // the folder may have changed while it ran.
                        st.reload();
                        scroll = ScrollState::new(&st);
                    }
                    changed = true;
                }
                KEY_ESC | KEY_POWER => {
                    quit = true;
                    break;
                }
                _ => {}
            }
        }
        if quit {
            break;
        }
        let scroll_changed = scroll.update(&st, uptime_ms());
        if changed || scroll_changed {
            render(&mut fb, &st, scroll.offset);
        }
        // The marquee steps every 20 ms; a key wakes the wait at once.
        glass.wait(20);
    }

    drop(glass);
    if !pick {
        return 0;
    }
    match picked {
        Some(path) => {
            let _ = write(1, path.as_bytes());
            let _ = write(1, b"\n");
            0
        }
        None => 1,
    }
}

#![no_std]
#![no_main]

//! `launcher` — the watch's app-grid launcher.
//!
//! Builds its grid the way a freedesktop desktop does: every desktop entry in
//! `/usr/share/applications` with `Type=Application` and without `NoDisplay`
//! or `Hidden` is an icon, labelled with its `Name` in capitals and drawn from
//! `/usr/share/icons/hicolor/64x64/apps/<Icon>.pgm` (an 8-bit coverage map,
//! rounded to four levels of selection green). The order comes from
//! `/etc/xdg/launcher.order` if present, else the image's
//! `/usr/share/applications/launcher.order`; apps it does not list follow by
//! name. Tapping an icon runs its `Exec` line and waits, then redraws; an entry
//! without `Exec` (the placeholders) does nothing. The page is 3x3 with no
//! selector, 64x64 icons at 1x and 2x Lumen labels in white. The right
//! margin's up/down arrows scroll by one row, its PgUp/PgDn buttons jump a
//! page, and the bottom strip's Quit exits. At boot it runs as the home screen
//! from `/etc/services.d/launcher.service`: it joins seat0 as its foreground
//! group and holds the glass through `/dev/glass` with its own margin layout,
//! reading keys and taps from `/dev/input/event0`; it draws over the panel
//! console while the status strip, GNSS and network keep running.
//! A launched program inherits the seat and the group, so when it asks for the
//! glass it owns it, and when it exits the glass comes back here.

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use libc::{close, ioctl, open, read, readdir, write, O_RDONLY};
use libfb::Fb;

#[path = "../glass_input.rs"]
mod glass_input;
use glass_input::{Glass, Input, APP_LAYOUT, KEY_DOWN, KEY_ESC, KEY_PAGEDOWN, KEY_PAGEUP, KEY_UP};

#[path = "../launcher_apps.rs"]
mod launcher_apps;
#[path = "../xdg.rs"]
mod xdg;

#[path = "../../../../kernel/src/drivers/font_lumen.rs"]
mod font_lumen;
use font_lumen::{FONT, FONT_CELL_H, FONT_CELL_W, FONT_FIRST, FONT_LAST};

const HAPTIC_IOC_TAP: u32 = 0x4801;

const FB_W: usize = 320;
const FB_H: usize = 400;

const APPS_DIR: &str = "/usr/share/applications";
const ICON_DIR: &str = "/usr/share/icons/hicolor/64x64/apps";
const ORDER_FILES: [&str; 2] = ["/etc/xdg/launcher.order", "/usr/share/applications/launcher.order"];

const ICON: isize = 64;
const ICON_SIZE: usize = 64;
const ICON_PIXELS: usize = ICON_SIZE * ICON_SIZE;
const COLS: usize = 3;
const VISIBLE_ROWS: usize = 3;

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

/// One icon of the grid.
struct App {
    label: String,
    /// The desktop entry's `Exec` value; `None` for a placeholder.
    exec: Option<String>,
    /// Coverage levels 0..3, one byte per pixel, or empty with no icon.
    icon: Vec<u8>,
}

fn read_file(path: &str) -> Option<Vec<u8>> {
    let fd = open(path, O_RDONLY);
    if fd < 0 {
        return None;
    }
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        let n = read(fd as i32, &mut chunk);
        if n <= 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n as usize]);
    }
    close(fd as i32);
    Some(buf)
}

fn read_text(path: &str) -> Option<String> {
    String::from_utf8(read_file(path)?).ok()
}

/// The names in `dir` ending in `suffix`.
fn list_dir(dir: &str, suffix: &str) -> Vec<String> {
    let mut buf: Vec<u8> = Vec::new();
    buf.resize(8192, 0);
    let n = readdir(dir, &mut buf);
    let mut out = Vec::new();
    if n <= 0 {
        return out;
    }
    let limit = n as usize;
    let mut pos = 0usize;
    while pos + 11 <= limit {
        let name_len = u16::from_le_bytes([buf[pos + 9], buf[pos + 10]]) as usize;
        pos += 11;
        if pos + name_len > limit {
            break;
        }
        if let Ok(name) = core::str::from_utf8(&buf[pos..pos + name_len]) {
            if name.len() > suffix.len() && name.ends_with(suffix) {
                out.push(String::from(name));
            }
        }
        pos += name_len;
    }
    out
}

/// The 64x64 icon named `name` as coverage levels, or empty when it is
/// missing or not a 64x64 8-bit PGM. An absolute name is a file path, as
/// the desktop entry specification allows.
fn load_icon(name: &str) -> Vec<u8> {
    let mut path = String::new();
    if name.starts_with('/') {
        path.push_str(name);
    } else {
        path.push_str(ICON_DIR);
        path.push('/');
        path.push_str(name);
        path.push_str(".pgm");
    }
    let Some(data) = read_file(&path) else {
        return Vec::new();
    };
    match launcher_apps::parse_pgm(&data) {
        Some((ICON_SIZE, ICON_SIZE, maxval, px)) => {
            px.iter().map(|&a| launcher_apps::coverage_level(a, maxval)).collect()
        }
        _ => Vec::new(),
    }
}

/// The grid's apps from the desktop entries, in grid order.
fn load_apps() -> Vec<App> {
    struct Entry {
        id: String,
        name: String,
        exec: Option<String>,
        icon: Option<String>,
    }
    let mut entries: Vec<Entry> = Vec::new();
    for id in list_dir(APPS_DIR, ".desktop") {
        let mut path = String::from(APPS_DIR);
        path.push('/');
        path.push_str(&id);
        let Some(text) = read_text(&path) else { continue };
        let key = |k: &str| xdg::desktop_key(&text, k);
        if key("Type") != Some("Application")
            || key("NoDisplay") == Some("true")
            || key("Hidden") == Some("true")
        {
            continue;
        }
        let Some(name) = key("Name") else { continue };
        entries.push(Entry {
            name: String::from(name),
            exec: key("Exec").filter(|e| !e.is_empty()).map(String::from),
            icon: key("Icon").map(String::from),
            id,
        });
    }
    let order = ORDER_FILES.iter().find_map(|p| read_text(p)).unwrap_or_default();
    let keys: Vec<(&str, &str)> = entries.iter().map(|e| (e.id.as_str(), e.name.as_str())).collect();
    let grid = launcher_apps::grid_order(&order, &keys);
    grid.iter()
        .map(|&k| {
            let e = &entries[k];
            App {
                label: e.name.to_ascii_uppercase(),
                exec: e.exec.clone(),
                icon: e.icon.as_deref().map(load_icon).unwrap_or_default(),
            }
        })
        .collect()
}

fn draw_icon(fb: &mut Fb, levels: &[u8], x: isize, y: isize) {
    if levels.len() != ICON_PIXELS {
        return;
    }
    let mut py = 0usize;
    while py < ICON_SIZE {
        let row = &levels[py * ICON_SIZE..(py + 1) * ICON_SIZE];
        let mut px = 0usize;
        while px < ICON_SIZE {
            let level = row[px] as usize;
            if level == 0 {
                px += 1;
                continue;
            }
            let start = px;
            let mut end = px + 1;
            while end < ICON_SIZE && row[end] as usize == level {
                end += 1;
            }
            fb.fill_rect(
                x + start as isize,
                y + py as isize,
                end - start,
                1,
                GREEN_LEVELS[level & 3],
            );
            px = end;
        }
        py += 1;
    }
}

fn total_rows(apps: &[App]) -> usize {
    (apps.len() + COLS - 1) / COLS
}

fn max_top_row(apps: &[App]) -> usize {
    total_rows(apps).saturating_sub(VISIBLE_ROWS)
}

fn page_count(apps: &[App]) -> usize {
    ((total_rows(apps) + VISIBLE_ROWS - 1) / VISIBLE_ROWS).max(1)
}

fn cell_position(col: usize, row: usize) -> (isize, isize) {
    (
        MARGIN_X + col as isize * (ICON + GAP_X),
        MARGIN_TOP + row as isize * (CELL_H + GAP_Y),
    )
}

fn render(fb: &mut Fb, apps: &[App], top_row: usize) {
    fb.fill_rect(0, 0, FB_W, FB_H, COL_BLACK);

    let mut row = 0usize;
    while row < VISIBLE_ROWS {
        let mut col = 0usize;
        while col < COLS {
            let idx = (top_row + row) * COLS + col;
            if let Some(app) = apps.get(idx) {
                let (x, y) = cell_position(col, row);
                draw_icon(fb, &app.icon, x, y);

                let label = app.label.as_str();
                let label_w = label.len() as isize * FONT_CELL_W as isize * LABEL_SCALE;
                let label_x = x + (ICON - label_w) / 2;
                let label_y = y + ICON + ICON_LABEL_GAP;
                draw_text(fb, label, label_x, label_y, LABEL_SCALE, COL_WHITE);
            }
            col += 1;
        }
        row += 1;
    }

    fb.present();
}

/// The app index under framebuffer point (fx, fy) on the page starting at
/// `top_row`. Each icon's hit box spans its icon and label plus half the gap
/// to each neighbour, so the grid has no dead space between icons.
fn tap_target(fx: isize, fy: isize, top_row: usize, count: usize) -> Option<usize> {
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
                return if idx < count { Some(idx) } else { None };
            }
            col += 1;
        }
        row += 1;
    }
    None
}

/// Taps the haptic and runs a desktop entry's `Exec` line through
/// `Glass::run`, which waits for the program and takes the glass back before
/// the caller redraws. The Launcher passes no file, so file field codes drop
/// out; a program named without a slash is looked up in /bin.
fn run_app(glass: &mut Glass, exec: &str) {
    let haptic_fd = open("/dev/haptic0", O_RDONLY) as i32;
    if haptic_fd >= 0 {
        let _ = ioctl(haptic_fd, HAPTIC_IOC_TAP, 0);
        close(haptic_fd);
    }
    let mut buf = [0u8; 256];
    let mut starts = [0usize; 16];
    let n = match xdg::expand_exec(exec, "", &mut buf, &mut starts) {
        Some(n) if n > 0 => n,
        _ => {
            out("launcher: bad Exec line: ");
            out(exec);
            out("\n");
            return;
        }
    };
    let mut argv = [core::ptr::null::<u8>(); 17];
    for k in 0..n {
        argv[k] = buf[starts[k]..].as_ptr();
    }
    let prog_len = buf[starts[0]..].iter().position(|&c| c == 0).unwrap_or(0);
    let prog = core::str::from_utf8(&buf[starts[0]..starts[0] + prog_len]).unwrap_or("");
    let mut path = String::new();
    if !prog.contains('/') {
        path.push_str("/bin/");
    }
    path.push_str(prog);
    if glass.run(&path, argv.as_ptr()) < 0 {
        out("launcher: cannot start ");
        out(&path);
        out("\n");
    }
}

fn clamp_top_row(row: usize, apps: &[App]) -> usize {
    row.min(max_top_row(apps))
}

fn next_page(top_row: usize, apps: &[App]) -> usize {
    let page = top_row / VISIBLE_ROWS;
    if page + 1 < page_count(apps) {
        clamp_top_row((page + 1) * VISIBLE_ROWS, apps)
    } else {
        top_row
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

    let apps = load_apps();
    if apps.is_empty() {
        out("launcher: no applications in /usr/share/applications\n");
    }

    // Join seat0 as its foreground group, as a display server acquires its
    // virtual terminal. Programs started from here inherit the seat and the
    // group, so they own the glass while they run and it comes back here when
    // they exit.
    Glass::join_seat("launcher");
    let mut glass = match Glass::open("launcher", &APP_LAYOUT) {
        Some(g) => g,
        None => return 1,
    };

    let mut top_row = 0usize;
    render(&mut fb, &apps, top_row);

    let mut quit = false;
    while !quit {
        let mut changed = false;
        while let Some(input) = glass.next() {
            let target = match input {
                Input::Key(KEY_UP) => top_row.saturating_sub(1),
                Input::Key(KEY_DOWN) => clamp_top_row(top_row + 1, &apps),
                Input::Key(KEY_PAGEUP) => previous_page(top_row),
                Input::Key(KEY_PAGEDOWN) => next_page(top_row, &apps),
                Input::Key(KEY_ESC) => {
                    quit = true;
                    break;
                }
                Input::Tap(fx, fy) => {
                    let exec = tap_target(fx as isize, fy as isize, top_row, apps.len())
                        .and_then(|k| apps[k].exec.as_deref());
                    if let Some(exec) = exec {
                        run_app(&mut glass, exec);
                        changed = true;
                        break;
                    }
                    top_row
                }
                Input::Key(_) => top_row,
            };
            if target != top_row {
                top_row = target;
                changed = true;
            }
        }
        if changed {
            render(&mut fb, &apps, top_row);
        }
        glass.wait(500);
    }

    drop(glass);
    0
}

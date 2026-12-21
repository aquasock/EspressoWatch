#![allow(dead_code)]

//! Seat0: the panel and the BLE keyboard as one terminal.
//!
//! ## Why this is a session and not a special case
//!
//! On a Linux machine a *seat* is a set of physically co-located hardware -- one
//! display and one keyboard -- that a person sits down at. logind guarantees
//! `seat0` exists and treats it as the machine's own console; serial ports and
//! SSH carry no seat tag at all and are doors into the machine from elsewhere.
//! This board has exactly one such pair, so the panel is seat0 by definition and
//! neither the serial console nor SSH can be.
//!
//! The consequence is the one that matters for the code: connecting a keyboard is
//! **not a login event**. It is the keyboard of the seat being plugged in. So the
//! panel session has a fixed id like the serial console, not a fresh one per
//! connection like an SSH channel.
//!
//! ## What this task does
//!
//! Two jobs, both cheap:
//!
//! * Drain the session's output ring and render it. The ring is filled by whatever
//!   process owns the session's fds, so this is the display half of a terminal.
//! * Move decoded keystrokes from `att` into the session's input queue, which is
//!   the keyboard half.
//!
//! ## The screen model is vt100, not a ring of lines
//!
//! The output is a standard terminal byte stream: cursor addressing, erase
//! display, SGR colours, alternate screen, scrolling regions. The `vt100` crate
//! parses that stream into a real screen grid (rows by columns plus scrollback),
//! and this module only renders that grid into the framebuffer. Keeping the
//! escape parser out of the kernel was the point of moving to it: a full-screen
//! terminal program (a TUI app, a pager, anything emitting `ESC[row;colH`) now
//! renders on the glass as it does on any other terminal.
//!
//! The framebuffer work stays incremental: a redraw compares each visible row
//! against the shadow of what was last composed into the grid, composes only the
//! rows that changed, and presents that span as one windowed band through
//! `fb::present_band`. A framebuffer generation counter detects another client
//! writing `/dev/fb0` and forces a full repaint when that happens.

use crate::drivers::fb;
use crate::prelude::*;
use crate::session::{self, ChannelKind, SessionConsole};
use crate::scheduler;
use crate::println;
use crate::PRIO_DEFAULT;
use crate::vfs;
use core::num::NonZeroU16;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use vt100::Parser;

/// The text grid: whatever the framebuffer holds at one Lumen dot per pixel.
const GRID_COLS: usize = fb::TEXT_COLS;
const GRID_ROWS: usize = fb::TEXT_ROWS;
const TEXT_FIRST_ROW: usize = 0;
const TEXT_LAST_ROW: usize = GRID_ROWS - 1;
const TEXT_ROWS: usize = GRID_ROWS;

/// Scrollback rows the terminal parser keeps beyond the visible grid.
const SCROLLBACK_ROWS: usize = 64;

/// One screen line as codepoints, padded to the grid width.
type Line = [u16; GRID_COLS];
const SPACE: u16 = b' ' as u16;

const C_BLACK: u16 = 0x0000;
const C_WHITE: u16 = 0xFFFF;
const C_YELLOW: u16 = 0xFFE0;
const C_BLUE: u16 = 0x001F;

/// ANSI 16-colour palette as RGB565. Index 0 is black, 7 is white, and the
/// bright half mirrors the base colours except for bright black (grey).
const ANSI: [u16; 16] = [
    0x0000, 0xF800, 0x07E0, 0xFFE0, 0x001F, 0xF81F, 0x07FF, 0xFFFF,
    0x8410, 0xF800, 0x07E0, 0xFFE0, 0x001F, 0xF81F, 0x07FF, 0xFFFF,
];

/// The terminal screen model, shared between the panel task (feeds output,
/// redraws) and `/proc/panel` (screen dump). `None` until the panel starts.
static PARSER: crate::arch::xtensa::sync::Mutex<Option<Parser>> =
    crate::arch::xtensa::sync::Mutex::new(None);

/// Set when the panel needs a redraw.
static DIRTY: AtomicBool = AtomicBool::new(true);
/// True while any visible cell has SGR blink, so the panel task wakes to flip
/// the blink phase even when no output arrives.
static BLINK_ACTIVE: AtomicBool = AtomicBool::new(false);
static RUNNING: AtomicBool = AtomicBool::new(false);
/// Characters dropped because the input queue was full, so a lost keystroke is
/// a number rather than a mystery.
static KEYS_DROPPED: AtomicU32 = AtomicU32::new(0);
static KEYS_TAKEN: AtomicU32 = AtomicU32::new(0);
/// Bytes received from the session and fed into the terminal parser. If this
/// stays at zero the panel is drawing an empty buffer and the fault is upstream
/// of the display entirely, which is the distinction that matters.
static BYTES_FED: AtomicU32 = AtomicU32::new(0);
static REDRAWS: AtomicU32 = AtomicU32::new(0);
static LAST_REDRAW_MS: AtomicU32 = AtomicU32::new(0);

/// What was last composed into each visible text row, so an unchanged row need not
/// be composed or sent again.
static SHADOW: crate::arch::xtensa::sync::Mutex<[Line; TEXT_ROWS]> =
    crate::arch::xtensa::sync::Mutex::new([[SPACE; GRID_COLS]; TEXT_ROWS]);
static SHADOW_COLOURS: crate::arch::xtensa::sync::Mutex<[[u16; GRID_COLS]; TEXT_ROWS]> =
    crate::arch::xtensa::sync::Mutex::new([[C_WHITE; GRID_COLS]; TEXT_ROWS]);
static SHADOW_BGS: crate::arch::xtensa::sync::Mutex<[[u16; GRID_COLS]; TEXT_ROWS]> =
    crate::arch::xtensa::sync::Mutex::new([[C_BLACK; GRID_COLS]; TEXT_ROWS]);
static SHADOW_FLAGS: crate::arch::xtensa::sync::Mutex<[[u8; GRID_COLS]; TEXT_ROWS]> =
    crate::arch::xtensa::sync::Mutex::new([[0u8; GRID_COLS]; TEXT_ROWS]);
/// True once the shadow describes the whole visible grid.
static SHADOW_VALID: AtomicBool = AtomicBool::new(false);
/// Framebuffer generation observed right after the last present this shadow matches.
static SHADOW_GEN: AtomicU32 = AtomicU32::new(0);
/// Rows composed and rows skipped since boot, so the skip is visible in /proc/panel.
static ROWS_DRAWN: AtomicU32 = AtomicU32::new(0);
static ROWS_SKIPPED: AtomicU32 = AtomicU32::new(0);
/// Number of present calls made by the panel since boot.
static PRESENT_BANDS: AtomicU32 = AtomicU32::new(0);

/// The welcome banner, drawn into the terminal before the shell starts.
///
/// It goes through `feed()` rather than onto the glass directly, so it becomes
/// ordinary terminal output: the shell's prompt lands beneath it and output
/// scrolls it away naturally. Every line is exactly 24 cells wide, which is the
/// grid width of the original frame; the box glyphs are full bleed so the rules
/// join across cell boundaries.
const WELCOME: &str = "\
\u{250C}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2510}\r\n\
\u{2502}                      \u{2502}\r\n\
\u{2502}   ESPRESSO NODE      \u{2502}\r\n\
\u{2502}   ready              \u{2502}\r\n\
\u{2502}                      \u{2502}\r\n\
\u{251C}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2524}\r\n\
\u{2502}  ble  wifi  ssh      \u{2502}\r\n\
\u{2502}  seat0  8M pram      \u{2502}\r\n\
\u{2514}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2518}\r\n";

/// Starts the panel session and returns its id, or an error if the scheduler
/// refuses.
///
/// Called once at boot. A failure is reported and the panel stays dark, which is
/// the right outcome: a machine with no seat still boots and is reachable over
/// serial and SSH, and a display is not worth refusing to start for.
pub fn start() -> KResult<u32> {
    let chan = session::create(ChannelKind::Panel, None);

    let tid = scheduler::spawn_blocked(
        "panel",
        panel_task,
        chan.id as usize,
        crate::layout::DEFAULT_STACK_SIZE,
        PRIO_DEFAULT,
        false,
    )?;

    let pid = scheduler::process::register_process("panel-sh", tid, false, None);
    scheduler::process::set_process_session(pid, chan.id);
    match vfs::seed_fd_table(pid, SessionConsole::new(chan.clone())) {
        Ok(()) => {}
        Err(e) => {
            scheduler::process::reap(pid);
            session::destroy(chan.id);
            return Err(e);
        }
    }
    scheduler::unblock_task(tid);
    Ok(chan.id)
}

fn panel_task(arg: usize) {
    RUNNING.store(true, Ordering::Release);

    let id = arg as u32;
    let chan = match session::get(id) {
        Some(c) => c,
        None => loop {
            scheduler::yield_now();
        },
    };

    // Clear once so a previous frame is not mistaken for output, and bring the
    // backlight up here rather than at boot: the panel is this task's hardware.
    fb::fill(0x0000);
    // The panel has no backlight GPIO on this board: brightness is a controller
    // command. Fully on for now, because nothing dims the panel yet.
    let _ = crate::drivers::co5300::set_brightness(0xFF);

    // The terminal screen model: 45x40 visible grid from the framebuffer geometry,
    // plus scrollback. Allocated once, before any output is fed.
    {
        let mut p = PARSER.lock();
        *p = NonZeroU16::new(GRID_ROWS as u16)
            .zip(NonZeroU16::new(GRID_COLS as u16))
            .map(|(rows, cols)| Parser::new(rows, cols, SCROLLBACK_ROWS));
    }

    // The shell is started on this session in a child task so this one can keep
    // drawing. `sh` blocks on read, and if it ran here the display would freeze
    // for as long as the shell waited for input.
    feed(WELCOME.as_bytes());
    spawn_shell(id);
    redraw();

    let rx_len = 64usize;
    let mut last_blink_phase = true;
    loop {
        if crate::drivers::wifi::emu_mode() || crate::drivers::wifi::home_mode() {
            // A foreground emulator/app or the home launcher owns the glass;
            // keep the console task out of its fallback wakeups and stop
            // drawing behind it.
            scheduler::sleep_ms(50);
            continue;
        }
        let mut busy = false;
        // Sample before draining: an output write that lands after take_output
        // bumps the generation, and the wait below then returns immediately.
        let panel_seen = scheduler::event_generation(scheduler::EVENT_PANEL);

        // Output: draw it.
        //
        // `read()` is the wrong call here and cost a build cycle: it pops
        // `to_session`, which is the INPUT the shell is waiting to receive. The
        // bytes a process writes land in `from_session` and are drained by
        // `take_output()`. Reading the wrong ring meant the panel consumed its
        // own keyboard input and drew nothing, so the screen stayed black while
        // the session looked healthy -- the shell had written its prompt and
        // nobody ever picked it up.
        let out = chan.take_output(rx_len);
        if !out.is_empty() {
            BYTES_FED.fetch_add(out.len() as u32, Ordering::Relaxed);
            feed(&out);
            busy = true;
        }

        // Input: move decoded keys into the session.
        //
        // A burst rather than one byte per pass. The reason is arrow keys: they
        // arrive as `ESC [ A`, and the shell reads the three bytes with a 20 ms
        // window between them. Handing over one byte per iteration let the loop
        // yield between the `ESC` and the `[`, after which the shell gave up on
        // the sequence and drew the bracket as a character. Draining what is
        // queued and pushing it in one call keeps a sequence together; the cap
        // only bounds a single pass so a paste cannot starve the redraw.
        let mut keys = [0u8; 32];
        let mut n = 0usize;
        while n < keys.len() {
            match crate::drivers::att::read_char() {
                Some(c) => {
                    keys[n] = c;
                    n += 1;
                }
                None => break,
            }
        }
        if n > 0 {
            let pushed = chan.push_input(&keys[..n]);
            if pushed > 0 {
                KEYS_TAKEN.fetch_add(pushed as u32, Ordering::Relaxed);
            }
            if pushed < n {
                KEYS_DROPPED.fetch_add((n - pushed) as u32, Ordering::Relaxed);
            }
            busy = true;
        }

        if BLINK_ACTIVE.load(Ordering::Relaxed) {
            let phase = (crate::arch::xtensa::timer::uptime_ms() / 500) % 2 == 0;
            if phase != last_blink_phase {
                last_blink_phase = phase;
                DIRTY.store(true, Ordering::Release);
            }
        }

        if DIRTY.swap(false, Ordering::AcqRel) {
            redraw();
            busy = true;
        }

        if !busy {
            // Session writes and decoded keyboard input wake EVENT_PANEL so output
            // and keys do not wait for a tick; the timeout is the fallback and
            // still lets the idle task run.
            let _ = scheduler::wait_event_timeout(
                scheduler::EVENT_PANEL,
                panel_seen,
                10,
            );
        }
    }
}


/// Requests a full panel redraw, e.g. after emulator mode repainted the glass
/// behind the console's back.
pub fn request_redraw() {
    DIRTY.store(true, Ordering::Release);
    scheduler::wake_event(scheduler::EVENT_PANEL);
    scheduler::set_need_resched();
}

/// Delivers one accepted margin-button press to the panel console.
///
/// Called from the touch poll task as soon as a fresh press is decoded, so the
/// key and its haptic click do not wait for this task's next wakeup. The touch
/// driver accepts only the initial down of a gesture, so holding or sliding
/// cannot repeat here.
pub fn margin_button_pressed(button: crate::drivers::margins_geom::MarginButton) {
    let Some(key) = crate::drivers::margins::button_key(button) else {
        return;
    };
    if let Some(chan) = session::get(session::PANEL_SESSION) {
        let pushed = chan.push_input(key);
        if pushed > 0 {
            KEYS_TAKEN.fetch_add(pushed as u32, Ordering::Relaxed);
        }
        if pushed < key.len() {
            KEYS_DROPPED.fetch_add((key.len() - pushed) as u32, Ordering::Relaxed);
        }
    }
    let _ = crate::drivers::haptic::tap();
}

/// Starts `sh` as a process whose fds point at the panel session.
///
/// This mirrors `ssh/channel.rs` and the reason is the defect it fixes: a task
/// spawned without a registered process inherits pid 0's fd table, which is the
/// serial console, so a shell started that way writes its prompt to the UART and
/// the panel stays blank while every counter says the session is healthy. The
/// session has to be seeded into a process before the shell runs in it.
fn spawn_shell(id: u32) {
    let chan = match session::get(id) {
        Some(c) => c,
        None => return,
    };
    let tid = match scheduler::spawn_blocked(
        "panel-sh",
        shell_entry,
        id as usize,
        crate::layout::DEFAULT_STACK_SIZE,
        PRIO_DEFAULT,
        false,
    ) {
        Ok(t) => t,
        Err(e) => {
            println!("[panel] could not start the shell: {:?}", e);
            return;
        }
    };
    let pid = scheduler::process::register_process("panel-sh", tid, false, None);
    scheduler::process::set_process_session(pid, id);
    if let Err(e) = vfs::seed_fd_table(pid, SessionConsole::new(chan)) {
        scheduler::process::reap(pid);
        println!("[panel] could not seed the shell's fds: {:?}", e);
        return;
    }
    scheduler::unblock_task(tid);
}

fn shell_entry(arg: usize) {
    let id = arg as u32;
    // A plain shell, not the supervisor: PID 1 keeps its own console and this is
    // a seat, not a second init.
    let _ = crate::shell::run_userland_at("sh", None, None);
    // If sh exits, the session is still open; start it again rather than leaving
    // a dead screen. The panel task owns the loop, so this only happens once.
    if let Some(c) = session::get(id) {
        if c.is_open() {
            println!("[panel] shell exited; seat0 is still open");
        }
    }
}

/// Feeds output bytes into the terminal parser.
///
/// The parser holds partial escape and UTF-8 state internally, so a sequence
/// split across calls is handled the way any terminal handles it.
fn feed(bytes: &[u8]) {
    {
        let mut guard = PARSER.lock();
        if let Some(p) = guard.as_mut() {
            p.process(bytes);
        }
    }
    DIRTY.store(true, Ordering::Release);
}

/// Converts a vt100 colour into the RGB565 the framebuffer draws.
fn from_rgb8(r: u8, g: u8, b: u8) -> u16 {
    let r5 = (r as u16 * 31 + 127) / 255;
    let g6 = (g as u16 * 63 + 127) / 255;
    let b5 = (b as u16 * 31 + 127) / 255;
    (r5 << 11) | (g6 << 5) | b5
}

fn colour_rgb565(c: vt100::Color) -> u16 {
    match c {
        vt100::Color::Default => C_WHITE,
        vt100::Color::Idx(i) => {
            if (i as usize) < ANSI.len() {
                ANSI[i as usize]
            } else if i < 232 {
                // 6x6x6 colour cube, indices 16..231.
                let n = i as u16 - 16;
                let r = (n / 36) % 6;
                let g = (n / 6) % 6;
                let b = n % 6;
                let c8 = |v: u16| -> u8 {
                    let x = if v == 0 { 0 } else { 55 + v * 40 };
                    core::cmp::min(x, 255) as u8
                };
                from_rgb8(c8(r), c8(g), c8(b))
            } else {
                // Grayscale ramp, indices 232..255.
                let v = 8u16 + (i as u16 - 232) * 10;
                let v = core::cmp::min(v, 255) as u8;
                from_rgb8(v, v, v)
            }
        }
        vt100::Color::Rgb(r, g, b) => from_rgb8(r, g, b),
    }
}

/// The glyph codepoint for one cell, or a space when the cell is blank or the
/// trailing half of a wide character.
fn cell_cp(cell: &vt100::Cell) -> u16 {
    if cell.is_wide_continuation() {
        return SPACE;
    }
    match cell.contents().chars().next() {
        Some(ch) => {
            let v = ch as u32;
            if v <= 0xFFFF {
                v as u16
            } else {
                b'?' as u16
            }
        }
        None => SPACE,
    }
}

/// The foreground colour for one cell, with SGR bold mapped onto the bright
/// half of the 16-colour palette.
fn cell_colour(cell: &vt100::Cell) -> u16 {
    let fg = cell.fgcolor();
    if cell.bold() {
        if let vt100::Color::Idx(i) = fg {
            if i < 8 {
                return ANSI[(i + 8) as usize];
            }
        }
    }
    colour_for(fg, C_WHITE)
}

/// Background colour for one cell; the terminal's default background is black
/// on this panel, matching the palette's default foreground white.
fn cell_bg(cell: &vt100::Cell) -> u16 {
    colour_for(cell.bgcolor(), C_BLACK)
}

/// Resolves a vt100 colour, substituting `default` for `Color::Default`.
fn colour_for(c: vt100::Color, default: u16) -> u16 {
    match c {
        vt100::Color::Default => default,
        other => colour_rgb565(other),
    }
}

/// Attribute flags for one cell: SGR inverse, underline, italic, dim, blink and
/// vt100's wide-character markers become the framebuffer's per-cell flags.
fn cell_flags(cell: &vt100::Cell) -> u8 {
    let mut f = 0u8;
    if cell.inverse() {
        f |= fb::CELL_INVERSE;
    }
    if cell.underline() {
        f |= fb::CELL_UNDERLINE;
    }
    if cell.italic() {
        f |= fb::CELL_ITALIC;
    }
    if cell.dim() {
        f |= fb::CELL_DIM;
    }
    if cell.blink() {
        f |= fb::CELL_BLINK;
    }
    if cell.is_wide() {
        f |= fb::CELL_WIDE;
    }
    if cell.is_wide_continuation() {
        f |= fb::CELL_WIDE_CONT;
    }
    f
}

/// Draws the terminal screen into the grid, composing only rows that changed.
fn redraw() {
    let started = crate::arch::xtensa::timer::uptime_ms();
    REDRAWS.fetch_add(1, Ordering::Relaxed);
    let gen_before = fb::generation();
    let valid = SHADOW_VALID.load(Ordering::Acquire)
        && SHADOW_GEN.load(Ordering::Acquire) == gen_before;
    if !valid {
        SHADOW_VALID.store(false, Ordering::Release);
    }
    let mut first_changed: Option<usize> = None;
    let mut last_changed: Option<usize> = None;
    let mut drawn_rows: u32 = 0;
    let blink_on = (crate::arch::xtensa::timer::uptime_ms() / 500) % 2 == 0;
    let mut blink_active = false;

    for i in 0..TEXT_ROWS {
        let row = TEXT_FIRST_ROW + i;
        if row > TEXT_LAST_ROW {
            break;
        }
        if row >= GRID_ROWS {
            break;
        }

        // Copy one row's cells out of the parser under its lock, then release
        // before touching the framebuffer. `Mutex::lock` masks interrupts, so the
        // lock is held for one row of cell reads only, never across a push.
        let mut line = [SPACE; GRID_COLS];
        let mut colours = [C_WHITE; GRID_COLS];
        let mut bgs = [C_BLACK; GRID_COLS];
        let mut flags = [0u8; GRID_COLS];
        {
            let guard = PARSER.lock();
            if let Some(p) = guard.as_ref() {
                let screen = p.screen();
                for c in 0..GRID_COLS {
                    if let Some(cell) = screen.cell(row as u16, c as u16) {
                        line[c] = cell_cp(cell);
                        colours[c] = cell_colour(cell);
                        bgs[c] = cell_bg(cell);
                        flags[c] = cell_flags(cell);
                        if flags[c] & fb::CELL_BLINK != 0 {
                            blink_active = true;
                            if !blink_on {
                                flags[c] |= fb::CELL_HIDDEN;
                            }
                        }
                    }
                }
            }
        }

        // Skip a row identical to what the shadow says is already in the
        // framebuffer. Only trusted when the framebuffer generation still matches
        // what it was after the previous present.
        if valid {
            let same = {
                let sh = SHADOW.lock();
                let shc = SHADOW_COLOURS.lock();
                let shb = SHADOW_BGS.lock();
                let shf = SHADOW_FLAGS.lock();
                sh[i] == line && shc[i] == colours && shb[i] == bgs && shf[i] == flags
            };
            if same {
                ROWS_SKIPPED.fetch_add(1, Ordering::Relaxed);
                continue;
            }
        }

        let _ = fb::draw_text_row_cp_styled(
            row,
            &line,
            Some(&colours),
            Some(&bgs),
            Some(&flags),
            C_WHITE,
            C_BLACK,
        );
        {
            let mut sh = SHADOW.lock();
            let mut shc = SHADOW_COLOURS.lock();
            let mut shb = SHADOW_BGS.lock();
            let mut shf = SHADOW_FLAGS.lock();
            sh[i] = line;
            shc[i] = colours;
            shb[i] = bgs;
            shf[i] = flags;
        }
        ROWS_DRAWN.fetch_add(1, Ordering::Relaxed);
        drawn_rows = drawn_rows.wrapping_add(1);
        if first_changed.is_none() {
            first_changed = Some(row);
        }
        last_changed = Some(row);
    }

    BLINK_ACTIVE.store(blink_active, Ordering::Relaxed);

    // Present only the rows that changed, as one band. A full repaint (first
    // frame, or after another client wrote the framebuffer) naturally spans the
    // whole grid, while a keystroke changes one text row -- ten pixel rows out
    // of four hundred.
    if let (Some(first), Some(last)) = (first_changed, last_changed) {
        let cell_h = crate::drivers::font_lumen::FONT_CELL_H;
        let y_px = first * cell_h;
        let h_px = (last - first + 1) * cell_h;
        // Each composed row bumps the framebuffer generation by one. If the
        // generation after composing is anything other than that count added to
        // where this redraw started, somebody else wrote the frame mid-redraw
        // and the shadow no longer describes the whole grid.
        let expected_gen = gen_before.wrapping_add(drawn_rows);
        let ok = fb::present_band(y_px, h_px).is_ok();
        PRESENT_BANDS.fetch_add(1, Ordering::Relaxed);
        if ok && fb::generation() == expected_gen {
            SHADOW_VALID.store(true, Ordering::Release);
            SHADOW_GEN.store(expected_gen, Ordering::Release);
        } else {
            SHADOW_VALID.store(false, Ordering::Release);
        }
    }

    let elapsed = crate::arch::xtensa::timer::uptime_ms().wrapping_sub(started);
    LAST_REDRAW_MS.store(elapsed as u32, Ordering::Relaxed);
}

/// Fills the two bezel rows with the seat's identity.
///
/// They are the rows that tolerate clipping, and a label that is half behind the
/// bezel is still the right place for something a person only glances at.
pub fn draw_status() {
    let _ = fb::draw_text_line(0, "seat0  panel+kbd", C_YELLOW, C_BLACK);
    let _ = fb::draw_text_line(GRID_ROWS - 1, "serial tty0  ssh pts", C_BLUE, C_BLACK);
}

pub fn render() -> alloc::string::String {
    let (cur_row, cur_col, scrollback, alt_screen, screen_text) = {
        let guard = PARSER.lock();
        match guard.as_ref() {
            Some(p) => {
                let scr = p.screen();
                let (r, c) = scr.cursor_position();
                let mut text = alloc::string::String::new();
                for row in 0..TEXT_ROWS {
                    let mut line = alloc::string::String::new();
                    for col in 0..GRID_COLS {
                        let cp = scr
                            .cell(row as u16, col as u16)
                            .map(cell_cp)
                            .unwrap_or(SPACE);
                        if cp == SPACE {
                            line.push(' ');
                        } else if cp < 0x80 {
                            line.push(cp as u8 as char);
                        } else if (0x80..0x800).contains(&cp) {
                            let b = [0xC0 | (cp >> 6) as u8, 0x80 | (cp & 0x3F) as u8];
                            if let Ok(s) = core::str::from_utf8(&b) {
                                line.push_str(s);
                            } else {
                                line.push('?');
                            }
                        } else {
                            let b = [
                                0xE0 | (cp >> 12) as u8,
                                0x80 | ((cp >> 6) & 0x3F) as u8,
                                0x80 | (cp & 0x3F) as u8,
                            ];
                            if let Ok(s) = core::str::from_utf8(&b) {
                                line.push_str(s);
                            } else {
                                line.push('?');
                            }
                        }
                    }
                    while line.ends_with(' ') {
                        line.pop();
                    }
                    text.push_str(&line);
                    text.push('\n');
                }
                (
                    r,
                    c,
                    scr.scrollback_len(),
                    if scr.alternate_screen() { "yes" } else { "no" },
                    text,
                )
            }
            None => (0, 0, 0, "no", alloc::string::String::new()),
        }
    };

    let mut out = alloc::format!(
        "panel_running: {}\npanel_session: {}\npanel_bytes_fed: {}\npanel_redraws: {}\npanel_keys_taken: {}\npanel_keys_dropped: {}\npanel_redraw_ms: {}\npanel_rows_drawn: {}\npanel_rows_skipped: {}\npanel_present_bands: {}\npanel_cursor_row: {}\npanel_cursor_col: {}\npanel_scrollback: {}\npanel_alt_screen: {}\n",
        RUNNING.load(Ordering::Acquire),
        session::PANEL_SESSION,
        BYTES_FED.load(Ordering::Relaxed),
        REDRAWS.load(Ordering::Relaxed),
        KEYS_TAKEN.load(Ordering::Relaxed),
        KEYS_DROPPED.load(Ordering::Relaxed),
        LAST_REDRAW_MS.load(Ordering::Relaxed),
        ROWS_DRAWN.load(Ordering::Relaxed),
        ROWS_SKIPPED.load(Ordering::Relaxed),
        PRESENT_BANDS.load(Ordering::Relaxed),
        cur_row,
        cur_col,
        scrollback,
        alt_screen,
    );
    // A pixel count is the only thing that can distinguish "the console drew
    // nothing" from "the console drew into the wrong place". Both look identical
    // in the ring and in the counters, and the panel is write-only so it cannot
    // tell anyone either.
    let (lit, first_x, first_y, rows_mask) = crate::drivers::fb::with_pixels_ref(|p| {
        let mut n = 0usize;
        let mut fx = -1i32;
        let mut fy = -1i32;
        let mut mask: u64 = 0;
        let w = crate::drivers::fb::FB_WIDTH;
        let mut y = 0usize;
        while y < crate::drivers::fb::FB_HEIGHT {
            let mut x = 0usize;
            while x < w {
                let o = (y * w + x) * 2;
                if p[o] != 0 || p[o + 1] != 0 {
                    n += 1;
                    if fx < 0 {
                        fx = x as i32;
                        fy = y as i32;
                    }
                    let r = y / crate::drivers::font_lumen::FONT_CELL_H;
                    if r < 64 {
                        mask |= 1u64 << r;
                    }
                }
                x += 1;
            }
            y += 1;
        }
        (n, fx, fy, mask)
    })
    .unwrap_or((0, -1, -1, 0));
    out.push_str(&alloc::format!(
        "panel_lit_pixels: {}\npanel_first_lit: x={} y={}\npanel_lit_rows: {:#018x}\n",
        lit,
        first_x,
        first_y,
        rows_mask
    ));
    // Which input path this seat uses, and whether bytes are stacking up in it.
    // A ring that grows means the shell is not reading; an empty ring with no
    // echo means it reads and its output goes elsewhere. Those two look
    // identical from the key counters alone.
    let (pty, pending) = match session::get(session::PANEL_SESSION) {
        Some(c) => (
            if c.pty_index().is_some() { "yes" } else { "no" },
            c.input_pending(),
        ),
        None => ("?", 0),
    };
    out.push_str(&alloc::format!(
        "panel_pty: {}\npanel_input_pending: {}\n",
        pty,
        pending
    ));
    out.push_str("--- panel screen ---\n");
    out.push_str(&screen_text);
    out
}

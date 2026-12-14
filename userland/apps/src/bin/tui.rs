#![no_std]
#![no_main]

//! `tui` — a full-screen terminal application built on ratatui-core over this
//! system's own ANSI backend.
//!
//! Ratatui's usual backends (crossterm, termion, termwiz) are `std` crates and do
//! not exist here. `ratatui-core` and `ratatui-widgets` are `#![no_std]` with
//! `alloc`, so the widgets and the double-buffered `Terminal` work unchanged once
//! the program provides two things: a global allocator (libc's, backed by the
//! kernel `Heap` syscall) and a `Backend` that writes ANSI to stdout. That is what
//! this file implements.
//!
//! Run it from the panel, over SSH or over rnsh. It switches to the alternate
//! screen, takes raw input, redraws on keys and ticks, and restores the terminal
//! on exit (`q`, Ctrl-C, or a terminal that is too small).

extern crate alloc;

use alloc::format;
use alloc::vec::Vec;
use core::fmt::Write as _;

use libc::{isatty, println, read, set_raw, sleep_ms, uptime_ms, winsize, write, Winsize};
use ratatui_core::backend::{Backend, ClearType, WindowSize};
use ratatui_core::buffer::Cell;
use ratatui_core::buffer::Buffer;
use ratatui_core::layout::{Position, Size};
use ratatui_core::style::{Color, Modifier, Style};
use ratatui_core::terminal::{Frame, Terminal};

/// The backend's error type. `core::error::Error` is all `Backend` requires; this
/// system has no `std::io::Error`.
#[derive(Debug)]
struct TermError;

impl core::fmt::Display for TermError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("terminal write failed")
    }
}

impl core::error::Error for TermError {}

/// Writes bytes to stdout, retrying a short write or a full output ring.
///
/// A terminal session's output ring is small (4 KB on a pty, 16 KB on a console
/// session) and `write` answers `-EAGAIN` when it is full; treating that as fatal
/// made the first frame -- then tens of KB per frame -- abort the program right
/// after drawing. `-EAGAIN` and a zero-length write are retried after a short
/// sleep so the relay task can drain; any other negative value is a real failure.
/// The retry cap stops a dead terminal from hanging the app forever.
fn write_all(fd: i32, mut buf: &[u8]) -> Result<(), TermError> {
    const EAGAIN: isize = -11;
    let mut stalls = 0u32;
    while !buf.is_empty() {
        let n = write(fd, buf);
        if n > 0 {
            buf = &buf[n as usize..];
            stalls = 0;
        } else if n == EAGAIN || n == 0 {
            stalls += 1;
            if stalls > 4000 {
                return Err(TermError);
            }
            sleep_ms(1);
        } else {
            return Err(TermError);
        }
    }
    Ok(())
}

/// SGR code for a colour, or `None` for the terminal's default. `base` is 30 for
/// foreground and 40 for background; the bright half is 90/100.
fn colour_code(c: Color, base: u16) -> Option<alloc::string::String> {
    let v = match c {
        Color::Reset => return None,
        Color::Black => base,
        Color::Red => base + 1,
        Color::Green => base + 2,
        Color::Yellow => base + 3,
        Color::Blue => base + 4,
        Color::Magenta => base + 5,
        Color::Cyan => base + 6,
        Color::Gray => base + 7,
        Color::DarkGray => base + 60,
        Color::LightRed => base + 61,
        Color::LightGreen => base + 62,
        Color::LightYellow => base + 63,
        Color::LightBlue => base + 64,
        Color::LightMagenta => base + 65,
        Color::LightCyan => base + 66,
        Color::White => base + 67,
        Color::Rgb(r, g, b) => return Some(format!("{base};2;{r};{g};{b}")),
        Color::Indexed(i) => return Some(format!("{base};5;{i}")),
    };
    Some(format!("{v}"))
}

/// ANSI backend: renders ratatui's cell diff straight to fd 1.
///
/// The output is batched through a small stack buffer so a frame's worth of
/// cursor and SGR sequences is a handful of `write` syscalls rather than one per
/// cell. Size is queried from `TC_WINSIZE` on every call, so a client resizing
/// its window is noticed by ratatui's `autoresize` on the next frame.
struct AnsiBackend {
    cols: u16,
    rows: u16,
    cursor: Position,
    out: [u8; 512],
    out_len: usize,
    /// Style last sent to the terminal, so an unchanged style costs no bytes.
    fg: Color,
    bg: Color,
    modifier: Modifier,
}

impl AnsiBackend {
    fn new(cols: u16, rows: u16) -> Self {
        Self {
            cols,
            rows,
            cursor: Position { x: 0, y: 0 },
            out: [0u8; 512],
            out_len: 0,
            fg: Color::Reset,
            bg: Color::Reset,
            modifier: Modifier::empty(),
        }
    }

    fn flush_buf(&mut self) -> Result<(), TermError> {
        if self.out_len > 0 {
            write_all(1, &self.out[..self.out_len])?;
            self.out_len = 0;
        }
        Ok(())
    }

    fn push(&mut self, bytes: &[u8]) -> Result<(), TermError> {
        let mut src = bytes;
        while !src.is_empty() {
            let room = self.out.len() - self.out_len;
            if room == 0 {
                self.flush_buf()?;
                continue;
            }
            let n = core::cmp::min(room, src.len());
            self.out[self.out_len..self.out_len + n].copy_from_slice(&src[..n]);
            self.out_len += n;
            src = &src[n..];
        }
        Ok(())
    }

    fn push_str(&mut self, s: &str) -> Result<(), TermError> {
        self.push(s.as_bytes())
    }

    /// Sends one combined SGR sequence when the cell's style differs from what the
    /// terminal already has. Resetting and re-setting per cell is what made a
    /// frame tens of kilobytes; this emits nothing when the style is unchanged.
    fn apply_style(&mut self, fg: Color, bg: Color, modifier: Modifier) -> Result<(), TermError> {
        if fg == self.fg && bg == self.bg && modifier == self.modifier {
            return Ok(());
        }
        let mut seq = alloc::string::String::from("\x1b[0");
        if let Some(c) = colour_code(fg, 30) {
            seq.push(';');
            seq.push_str(&c);
        }
        if let Some(c) = colour_code(bg, 40) {
            seq.push(';');
            seq.push_str(&c);
        }
        const CODES: [(Modifier, u16); 9] = [
            (Modifier::BOLD, 1),
            (Modifier::DIM, 2),
            (Modifier::ITALIC, 3),
            (Modifier::UNDERLINED, 4),
            (Modifier::SLOW_BLINK, 5),
            (Modifier::RAPID_BLINK, 6),
            (Modifier::REVERSED, 7),
            (Modifier::HIDDEN, 8),
            (Modifier::CROSSED_OUT, 9),
        ];
        for (bit, code) in CODES {
            if modifier.contains(bit) {
                seq.push(';');
                let _ = write!(seq, "{code}");
            }
        }
        seq.push('m');
        self.push_str(&seq)?;
        self.fg = fg;
        self.bg = bg;
        self.modifier = modifier;
        Ok(())
    }

    fn move_to(&mut self, x: u16, y: u16) -> Result<(), TermError> {
        // Relative moves for the common one-column/one-row steps cost a few bytes
        // less than an absolute address; absolute is used otherwise.
        if self.cursor.y == y && x == self.cursor.x + 1 {
            self.push_str("\x1b[C")?;
        } else if self.cursor.x == x && y == self.cursor.y + 1 {
            self.push_str("\x1b[B")?;
        } else if x != self.cursor.x || y != self.cursor.y {
            let s = format!("\x1b[{};{}H", y + 1, x + 1);
            self.push_str(&s)?;
        }
        self.cursor = Position { x, y };
        Ok(())
    }
}

impl Backend for AnsiBackend {
    type Error = TermError;

    fn draw<'a, I>(&mut self, content: I) -> Result<(), TermError>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        for (x, y, cell) in content {
            if self.cursor.x != x || self.cursor.y != y {
                self.move_to(x, y)?;
            }
            self.apply_style(cell.fg, cell.bg, cell.modifier)?;
            let sym = cell.symbol();
            self.push_str(if sym.is_empty() { " " } else { sym })?;
            // Every symbol this app writes is one cell wide; advancing here lets
            // the next sequential cell skip its cursor sequence entirely.
            self.cursor.x = self.cursor.x.saturating_add(1);
        }
        Ok(())
    }

    fn hide_cursor(&mut self) -> Result<(), TermError> {
        self.push_str("\x1b[?25l")
    }

    fn show_cursor(&mut self) -> Result<(), TermError> {
        self.push_str("\x1b[?25h")
    }

    fn get_cursor_position(&mut self) -> Result<Position, TermError> {
        Ok(self.cursor)
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> Result<(), TermError> {
        let p = position.into();
        self.move_to(p.x, p.y)
    }

    fn clear(&mut self) -> Result<(), TermError> {
        self.push_str("\x1b[0m\x1b[2J\x1b[H")?;
        self.cursor = Position { x: 0, y: 0 };
        self.fg = Color::Reset;
        self.bg = Color::Reset;
        self.modifier = Modifier::empty();
        Ok(())
    }

    fn clear_region(&mut self, clear_type: ClearType) -> Result<(), TermError> {
        match clear_type {
            ClearType::All => self.push_str("\x1b[2J"),
            ClearType::AfterCursor => self.push_str("\x1b[J"),
            ClearType::BeforeCursor => self.push_str("\x1b[1J"),
            ClearType::CurrentLine => self.push_str("\x1b[2K"),
            ClearType::UntilNewLine => self.push_str("\x1b[K"),
        }
    }

    fn size(&self) -> Result<Size, TermError> {
        match winsize(0) {
            Winsize::Known(cols, rows) if cols > 0 && rows > 0 => Ok(Size::new(cols, rows)),
            _ => Ok(Size::new(self.cols, self.rows)),
        }
    }

    fn window_size(&mut self) -> Result<WindowSize, TermError> {
        let s = self.size()?;
        Ok(WindowSize {
            columns_rows: s,
            pixels: Size::new(0, 0),
        })
    }

    fn flush(&mut self) -> Result<(), TermError> {
        self.flush_buf()
    }
}

struct State {
    selected: usize,
    ticks: u32,
    quit: bool,
}

const ITEMS: [&str; 4] = ["Telemetry", "Clock ladder", "GNSS", "Display"];

fn hline(width: usize, left: &str, mid: &str, right: &str) -> alloc::string::String {
    let mut out = alloc::string::String::new();
    out.push_str(left);
    for _ in 0..width.saturating_sub(2) {
        out.push_str(mid);
    }
    out.push_str(right);
    out
}

/// Draws the demo screen directly into ratatui's `Buffer`.
///
/// This app depends on `ratatui-core` only: the widgets crate pushes the binary
/// well past the 32 KB userland text slot, while the core crate's Terminal,
/// double-buffered Buffer and diffing fit. Drawing into the Buffer is what any
/// ratatui widget does internally, so the framework is still doing the grid,
/// style and flush work; only the widget library is left out.
fn ui(frame: &mut Frame, state: &State) {
    let area = frame.area();
    let buf: &mut Buffer = frame.buffer_mut();
    let w = area.width as usize;
    let h = area.height as usize;
    if w < 20 || h < 8 {
        buf.set_string(0, 0, "tui: terminal too small", Style::default().fg(Color::Red));
        return;
    }
    let border = Style::default().fg(Color::Cyan);
    buf.set_string(0, 0, &hline(w, "┌", "─", "┐"), border);
    buf.set_string(0, (h - 1) as u16, &hline(w, "└", "─", "┘"), border);
    for y in 1..h - 1 {
        buf.set_string(0, y as u16, "│", border);
        buf.set_string((w - 1) as u16, y as u16, "│", border);
    }
    let title = " EspressoOS TUI ";
    buf.set_string(2, 0, title, Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD));

    let mut row = 2u16;
    buf.set_string(2, row, "ratatui-core on the native ANSI backend", Style::default().fg(Color::White));
    row += 1;
    buf.set_string(2, row, "j/k or arrows select, space ticks, q quits", Style::default().fg(Color::Gray));
    row += 2;

    for (i, item) in ITEMS.iter().enumerate() {
        let selected = i == state.selected;
        let marker = if selected { "> " } else { "  " };
        let style = if selected {
            Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White)
        };
        buf.set_string(2, row, format!("{marker}{item}"), style);
        row += 1;
    }

    // Activity bar in block glyphs; percentage follows state.ticks.
    let pct = (state.ticks % 101) as usize;
    let bar_w = w.saturating_sub(16);
    let filled = bar_w * pct / 100;
    let mut bar = alloc::string::String::new();
    for i in 0..bar_w {
        bar.push_str(if i < filled { "█" } else { "░" });
    }
    let bar_row = (h - 3) as u16;
    buf.set_string(2, bar_row, "Activity ", Style::default().fg(Color::Gray));
    buf.set_string(11, bar_row, &bar, Style::default().fg(Color::Green));
    buf.set_string(12 + bar_w as u16, bar_row, format!("{pct}%"), Style::default().fg(Color::Green));

    let footer = format!("selected: {}   ticks: {}", ITEMS[state.selected], state.ticks);
    buf.set_string(2, (h - 2) as u16, footer, Style::default().fg(Color::Gray));
}

/// Applies one parsed key. Returns true when the state changed enough to redraw.
fn apply_key(b: u8, state: &mut State) -> bool {
    match b {
        b'q' | 0x03 => {
            state.quit = true;
            true
        }
        b'k' => {
            state.selected = state.selected.saturating_sub(1);
            true
        }
        b'j' => {
            if state.selected + 1 < ITEMS.len() {
                state.selected += 1;
            }
            true
        }
        b' ' => {
            state.ticks = state.ticks.wrapping_add(10);
            true
        }
        _ => false,
    }
}

fn restore() {
    let _ = write_all(1, b"\x1b[0m\x1b[?25h\x1b[?1049l");
    if isatty(0) {
        let _ = set_raw(0, false);
    }
}

#[no_mangle]
pub extern "C" fn main(_argc: i32, _argv: *const *const u8) -> i32 {
    let tty = isatty(0);
    if tty {
        let _ = set_raw(0, true);
    }

    let (cols, rows) = match winsize(0) {
        Winsize::Known(c, r) if c >= 20 && r >= 8 => (c, r),
        _ => (80, 24),
    };

    // Alternate screen, hidden cursor, cleared. Restored on every exit path below.
    if write_all(1, b"\x1b[?1049h\x1b[?25l\x1b[2J").is_err() {
        restore();
        println!("tui: stdout is not writable");
        return 1;
    }
    let mut terminal = match Terminal::new(AnsiBackend::new(cols, rows)) {
        Ok(t) => t,
        Err(_) => {
            restore();
            println!("tui: could not create terminal");
            return 1;
        }
    };

    let mut state = State {
        selected: 0,
        ticks: 0,
        quit: false,
    };
    let mut pending = [0u8; 8];
    let mut plen = 0usize;
    let mut last_tick = uptime_ms();
    let mut dirty = true;

    loop {
        let now = uptime_ms();
        if now.saturating_sub(last_tick) >= 100 {
            last_tick = now;
            state.ticks = state.ticks.wrapping_add(1);
            dirty = true;
        }

        if dirty {
            if terminal.draw(|frame| ui(frame, &state)).is_err() {
                break;
            }
            dirty = false;
        }

        let mut buf = [0u8; 32];
        let n = read(0, &mut buf);
        if n > 0 {
            let take = core::cmp::min(n as usize, pending.len() - plen);
            pending[plen..plen + take].copy_from_slice(&buf[..take]);
            plen += take;

            let mut i = 0usize;
            while i < plen && !state.quit {
                let b = pending[i];
                if b == 0x1b {
                    if plen - i < 3 {
                        break;
                    }
                    if pending[i + 1] == b'[' {
                        match pending[i + 2] {
                            b'A' => {
                                state.selected = state.selected.saturating_sub(1);
                                dirty = true;
                            }
                            b'B' => {
                                if state.selected + 1 < ITEMS.len() {
                                    state.selected += 1;
                                    dirty = true;
                                }
                            }
                            _ => {}
                        }
                        i += 3;
                    } else {
                        i += 1;
                    }
                } else {
                    if apply_key(b, &mut state) {
                        dirty = true;
                    }
                    i += 1;
                }
            }
            // Keep an incomplete escape sequence for the next read.
            let rem = plen - i;
            for k in 0..rem {
                pending[k] = pending[i + k];
            }
            plen = rem;
        } else {
            sleep_ms(20);
        }

        if state.quit {
            break;
        }
    }

    restore();
    0
}

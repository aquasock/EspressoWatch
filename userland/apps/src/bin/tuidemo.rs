#![no_std]
#![no_main]

//! `tuidemo` — a showcase of the panel/terminal capabilities rendered with
//! ratatui-core + ratatui-widgets over the native ANSI backend.
//!
//! It exercises bordered `Block` and `Paragraph` widgets, all text attributes
//! (bold, dim, italic, underline, inverse, blink), 16/256/RGB colours, box and
//! block glyphs, wide-character cells and an animated block-glyph bar. Run from
//! the panel, SSH or rnsh; q exits.

extern crate alloc;

use libc::{isatty, println, read, set_raw, sleep_ms, uptime_ms, winsize, write, Winsize};
use ratatui_core::backend::{Backend, ClearType, WindowSize};
use ratatui_core::buffer::Cell;
use ratatui_core::layout::{Position, Rect, Size};
use ratatui_core::style::{Color, Modifier, Style};
use ratatui_core::terminal::{Frame, Terminal};
use ratatui_widgets::block::Block;
use ratatui_widgets::paragraph::Paragraph;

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

/// Decimal digits into a small stack buffer; avoids pulling `core::fmt` into the
/// binary for the backend's escape sequences.
fn push_dec(buf: &mut [u8], pos: &mut usize, mut v: u16) {
    let mut tmp = [0u8; 5];
    let mut n = 0usize;
    if v == 0 {
        buf[*pos] = b'0';
        *pos += 1;
        return;
    }
    while v > 0 {
        tmp[n] = b'0' + (v % 10) as u8;
        v /= 10;
        n += 1;
    }
    while n > 0 {
        n -= 1;
        buf[*pos] = tmp[n];
        *pos += 1;
    }
}

fn push_bytes(buf: &mut [u8], pos: &mut usize, src: &[u8]) {
    for &b in src {
        buf[*pos] = b;
        *pos += 1;
    }
}

/// Writes `;NN` or `;NN;2;r;g;b` / `;NN;5;i` for one colour.
fn push_colour(buf: &mut [u8; 96], pos: &mut usize, c: Color, base: u16) {
    let v: u16 = match c {
        Color::Reset => return,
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
        Color::Rgb(r, g, b) => {
            let ext: u16 = if base >= 40 { 48 } else { 38 };
            buf[*pos] = b';';
            *pos += 1;
            push_dec(buf, pos, ext);
            push_bytes(buf, pos, b";2;");
            push_dec(buf, pos, r as u16);
            buf[*pos] = b';';
            *pos += 1;
            push_dec(buf, pos, g as u16);
            buf[*pos] = b';';
            *pos += 1;
            push_dec(buf, pos, b as u16);
            return;
        }
        Color::Indexed(i) => {
            let ext: u16 = if base >= 40 { 48 } else { 38 };
            buf[*pos] = b';';
            *pos += 1;
            push_dec(buf, pos, ext);
            push_bytes(buf, pos, b";5;");
            push_dec(buf, pos, i as u16);
            return;
        }
    };
    buf[*pos] = b';';
    *pos += 1;
    push_dec(buf, pos, v);
}

/// Approximate display width of a symbol: 2 for East Asian wide/emoji ranges,
/// 1 otherwise. Used only for cursor accounting in the demo's ANSI backend.
fn symbol_width(sym: &str) -> u16 {
    let c = sym.chars().next().map(|c| c as u32).unwrap_or(0x20);
    if c < 0x20 || (0x7f..0xa0).contains(&c) {
        return 0;
    }
    let wide = (0x1100..=0x115f).contains(&c)
        || (0x2e80..=0xa4cf).contains(&c)
        || (0xac00..=0xd7a3).contains(&c)
        || (0xf900..=0xfaff).contains(&c)
        || (0xfe30..=0xfe4f).contains(&c)
        || (0xff00..=0xff60).contains(&c)
        || (0xffe0..=0xffe6).contains(&c)
        || (0x1f300..=0x1faff).contains(&c)
        || (0x20000..=0x3fffd).contains(&c);
    if wide { 2 } else { 1 }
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
        let mut seq = [0u8; 96];
        let mut pos = 0usize;
        push_bytes(&mut seq, &mut pos, b"\x1b[0");
        push_colour(&mut seq, &mut pos, fg, 30);
        push_colour(&mut seq, &mut pos, bg, 40);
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
                seq[pos] = b';';
                pos += 1;
                push_dec(&mut seq, &mut pos, code);
            }
        }
        seq[pos] = b'm';
        pos += 1;
        self.push(&seq[..pos])?;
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
            let mut seq = [0u8; 24];
            let mut pos = 0usize;
            push_bytes(&mut seq, &mut pos, b"\x1b[");
            push_dec(&mut seq, &mut pos, y + 1);
            seq[pos] = b';';
            pos += 1;
            push_dec(&mut seq, &mut pos, x + 1);
            seq[pos] = b'H';
            pos += 1;
            self.push(&seq[..pos])?;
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
            let sym = if sym.is_empty() { " " } else { sym };
            self.push_str(sym)?;
            // Advance by the symbol's terminal width so a wide character keeps
            // the cursor accounting in step with the terminal.
            let width = symbol_width(sym);
            self.cursor.x = self.cursor.x.saturating_add(width);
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


struct DemoState {
    ticks: u32,
    quit: bool,
}

const ATTR_LINES: [(&str, u8); 7] = [
    ("normal text", 0),
    ("bold text", 1),
    ("dim text", 2),
    ("italic text", 3),
    ("underline text", 4),
    ("inverse text", 5),
    ("blinking text", 6),
];

/// A tiny border/box widget drawn with ratatui's Block.
fn boxed(frame: &mut Frame, rect: Rect, title: &'static str) {
    frame.render_widget(Block::bordered().title(title), rect);
}

fn inner(rect: Rect) -> Rect {
    Rect::new(rect.x + 1, rect.y + 1, rect.width.saturating_sub(2), rect.height.saturating_sub(2))
}

fn ui(frame: &mut Frame, state: &DemoState) {
    let area = frame.area();
    if area.width < 40 || area.height < 23 {
        frame.render_widget(Paragraph::new("tuidemo: terminal too small (needs 40x23)"), area);
        return;
    }

    let header = Rect::new(area.x, area.y, area.width, 3);
    boxed(frame, header, " EspressoOS widgets ");
    frame.render_widget(
        Paragraph::new("ratatui-core + widgets on the native ANSI backend"),
        inner(header),
    );

    // Attributes box.
    let attrs_rect = Rect::new(area.x, header.y + header.height, area.width, 9);
    boxed(frame, attrs_rect, " Text attributes ");
    let ai = inner(attrs_rect);
    for i in 0..ATTR_LINES.len() {
        let y = ai.y + i as u16;
        if y >= ai.y + ai.height {
            break;
        }
        let (label, kind) = ATTR_LINES[i];
        let mut style = Style::default().fg(Color::White);
        style = match kind {
            1 => style.fg(Color::Green).add_modifier(Modifier::BOLD),
            2 => style.fg(Color::White).add_modifier(Modifier::DIM),
            3 => style.fg(Color::Cyan).add_modifier(Modifier::ITALIC),
            4 => style.fg(Color::Yellow).add_modifier(Modifier::UNDERLINED),
            5 => style.fg(Color::White).add_modifier(Modifier::REVERSED),
            6 => style.fg(Color::Magenta).add_modifier(Modifier::SLOW_BLINK),
            _ => style,
        };
        frame.render_widget(
            Paragraph::new(label).style(style),
            Rect::new(ai.x, y, ai.width, 1),
        );
    }

    // Colours box.
    let colors_rect = Rect::new(area.x, attrs_rect.y + attrs_rect.height, area.width, 5);
    boxed(frame, colors_rect, " Colours ");
    let ci = inner(colors_rect);
    let mut row = ci.y;
    if row < ci.y + ci.height {
        let buf = frame.buffer_mut();
        const NAMES: [Color; 16] = [
            Color::Black, Color::Red, Color::Green, Color::Yellow,
            Color::Blue, Color::Magenta, Color::Cyan, Color::Gray,
            Color::DarkGray, Color::LightRed, Color::LightGreen, Color::LightYellow,
            Color::LightBlue, Color::LightMagenta, Color::LightCyan, Color::White,
        ];
        for i in 0..16 {
            buf.set_string(
                ci.x + i as u16,
                row,
                "█",
                Style::default().fg(NAMES[i]).bg(Color::Black),
            );
        }
        row += 1;
        if row < ci.y + ci.height {
            let buf = frame.buffer_mut();
            let extra: [Color; 8] = [
                Color::Indexed(196), Color::Indexed(46), Color::Indexed(21),
                Color::Indexed(226), Color::Indexed(129), Color::Indexed(201),
                Color::Rgb(255, 128, 0), Color::Rgb(0, 200, 255),
            ];
            for i in 0..8 {
                buf.set_string(
                    ci.x + i as u16,
                    row,
                    "█",
                    Style::default().fg(extra[i]).bg(Color::Black),
                );
            }
            buf.set_string(ci.x + 10, row, "256 / RGB", Style::default().fg(Color::Gray));
        }
    }

    // Glyphs and wide characters box.
    let glyph_rect = Rect::new(area.x, colors_rect.y + colors_rect.height, area.width, 5);
    boxed(frame, glyph_rect, " Glyphs and wide cells ");
    let gi = inner(glyph_rect);
    if gi.height >= 1 {
        frame.render_widget(
            Paragraph::new("┌─┐│└┘ █▓▒░ ▀▄▌▐ ░▒▓"),
            Rect::new(gi.x, gi.y, gi.width, 1),
        );
    }
    if gi.height >= 2 {
        frame.render_widget(
            Paragraph::new("wide: 界 あ 한 😀 (two cells)"),
            Rect::new(gi.x, gi.y + 1, gi.width, 1),
        );
    }
    if gi.height >= 3 {
        let pct = (state.ticks % 101) as u16;
        let bar_w = (gi.width as usize).saturating_sub(6);
        let filled = bar_w * (pct as usize) / 100;
        let buf = frame.buffer_mut();
        let style = Style::default().fg(Color::Green);
        for col in 0..bar_w {
            buf.set_string(
                gi.x + col as u16,
                gi.y + 2,
                if col < filled { "█" } else { "░" },
                style,
            );
        }
        let mut num = [0u8; 8];
        let mut pos = 0usize;
        push_dec(&mut num, &mut pos, pct);
        num[pos] = b'%';
        pos += 1;
        if let Ok(s) = core::str::from_utf8(&num[..pos]) {
            buf.set_string(gi.x + bar_w as u16 + 1, gi.y + 2, s, style);
        }
    }

    // Extra progress box when there is room; on the 45x40 panel this is visible.
    let mut footer_y = area.y + area.height - 1;
    if area.height >= 29 {
        let prog_y = glyph_rect.y + glyph_rect.height + 1;
        let prog_h = core::cmp::min(area.height.saturating_sub(prog_y + 1), 10);
        if prog_h >= 3 {
            let r = Rect::new(area.x, prog_y, area.width, prog_h);
            boxed(frame, r, " Box glyph bar ");
            let pi = inner(r);
            let pct = (state.ticks % 101) as u16;
            let bar_w = (pi.width as usize).saturating_sub(5);
            let filled = bar_w * (pct as usize) / 100;
            let buf = frame.buffer_mut();
            for col in 0..bar_w {
                buf.set_string(
                    pi.x + col as u16,
                    pi.y,
                    if col < filled { "█" } else { "░" },
                    Style::default().fg(Color::Cyan),
                );
            }
            let mut num = [0u8; 8];
            let mut pos = 0usize;
            push_dec(&mut num, &mut pos, pct);
            num[pos] = b'%';
            pos += 1;
            if let Ok(s) = core::str::from_utf8(&num[..pos]) {
                buf.set_string(pi.x + bar_w as u16 + 1, pi.y, s, Style::default().fg(Color::Cyan));
            }
        }
        footer_y = area.y + area.height - 1;
    }

    frame.render_widget(
        Paragraph::new("q quit   space pulses the bar")
            .style(Style::default().fg(Color::Gray)),
        Rect::new(area.x, footer_y, area.width, 1),
    );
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
        Winsize::Known(c, r) if c >= 40 && r >= 23 => (c, r),
        _ => (45, 40),
    };
    if write_all(1, b"\x1b[?1049h\x1b[?25l\x1b[2J").is_err() {
        restore();
        println!("tuidemo: stdout is not writable");
        return 1;
    }
    let mut terminal = match Terminal::new(AnsiBackend::new(cols, rows)) {
        Ok(t) => t,
        Err(_) => {
            restore();
            println!("tuidemo: could not create terminal");
            return 1;
        }
    };
    let mut state = DemoState { ticks: 0, quit: false };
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
            if terminal.draw(|f| ui(f, &state)).is_err() {
                break;
            }
            dirty = false;
        }
        let mut buf = [0u8; 16];
        let n = read(0, &mut buf);
        if n > 0 {
            for &b in &buf[..n as usize] {
                if b == b'q' || b == 0x03 {
                    state.quit = true;
                    break;
                }
                if b == b' ' {
                    state.ticks = state.ticks.wrapping_add(5);
                    dirty = true;
                }
            }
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

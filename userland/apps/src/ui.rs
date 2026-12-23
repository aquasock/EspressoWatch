//! A small immediate-mode widget module for programs on the watch glass.
//!
//! A program describes its whole screen in one function that calls the widgets
//! in order. The same function runs for every touch event, to find out what was
//! pressed, and once more to draw. Widgets mark the rows they changed with
//! [`Ui::damage`]; drawing is clipped to those rows and only they are sent to
//! the panel. There is no layout engine and no `core::fmt`: the caller gives
//! each widget its rectangle.
//!
//! Drawing goes through [`Canvas`], so `libfb` drives it on the watch and a
//! memory buffer drives it in `tools/tests/ui_tests.py`. The look is that of
//! Files: Lumen text, a green selection bar and violet dividers.

#![allow(dead_code)]

#[path = "../../../kernel/src/drivers/font_lumen.rs"]
mod font_lumen;
use font_lumen::{FONT, FONT_CELL_H, FONT_CELL_W, FONT_FIRST, FONT_LAST};

pub const BLACK: u16 = 0x0000;
pub const WHITE: u16 = 0xFFFF;
pub const GREEN: u16 = 0x07E0;
pub const VIOLET: u16 = 0x58CB;
pub const GREY: u16 = 0x10A2;
pub const DIM: u16 = 0x7BEF;

pub const CELL_W: i32 = FONT_CELL_W as i32;
pub const CELL_H: i32 = FONT_CELL_H as i32;

/// Finger travel that turns a press on a list into a scroll.
const DRAG_PX: i32 = 10;
const BAR_W: i32 = 4;
const MIN_THUMB: i32 = 28;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

pub const fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn intersect(&self, o: &Rect) -> Rect {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        let w = (self.x + self.w).min(o.x + o.w) - x;
        let h = (self.y + self.h).min(o.y + o.h) - y;
        rect(x, y, w.max(0), h.max(0))
    }

    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }
}

/// Something that can be drawn on.
pub trait Canvas {
    /// Fills a rectangle that is already inside the surface.
    fn fill(&mut self, r: Rect, color: u16);
}

/// Draws on a [`Canvas`], never outside `clip`. An empty clip draws nothing,
/// which is how the input passes run the same code without drawing.
pub struct Painter<'a> {
    canvas: &'a mut dyn Canvas,
    clip: Rect,
}

impl<'a> Painter<'a> {
    pub fn new(canvas: &'a mut dyn Canvas, clip: Rect) -> Painter<'a> {
        Painter { canvas, clip }
    }

    pub fn fill(&mut self, r: Rect, color: u16) {
        let r = r.intersect(&self.clip);
        if !r.is_empty() {
            self.canvas.fill(r, color);
        }
    }

    /// Runs `f` with drawing further limited to `r`.
    pub fn clipped(&mut self, r: Rect, f: impl FnOnce(&mut Painter)) {
        let mut p = Painter { clip: self.clip.intersect(&r), canvas: &mut *self.canvas };
        f(&mut p);
    }

    pub fn outline(&mut self, r: Rect, t: i32, color: u16) {
        self.fill(rect(r.x, r.y, r.w, t), color);
        self.fill(rect(r.x, r.y + r.h - t, r.w, t), color);
        self.fill(rect(r.x, r.y, t, r.h), color);
        self.fill(rect(r.x + r.w - t, r.y, t, r.h), color);
    }

    /// One character; anything outside the font is drawn as `?`.
    pub fn glyph(&mut self, ch: u8, x: i32, y: i32, scale: i32, color: u16) {
        let cell = rect(x, y, CELL_W * scale, CELL_H * scale);
        if cell.intersect(&self.clip).is_empty() {
            return;
        }
        let ch = if (FONT_FIRST..=FONT_LAST).contains(&ch) { ch } else { b'?' };
        let glyph = &FONT[(ch - FONT_FIRST) as usize];
        for (gy, &row) in glyph.iter().enumerate() {
            let mut gx = 0;
            while gx < CELL_W {
                if row & (0x40 >> gx) == 0 {
                    gx += 1;
                    continue;
                }
                let start = gx;
                while gx < CELL_W && row & (0x40 >> gx) != 0 {
                    gx += 1;
                }
                self.fill(
                    rect(x + start * scale, y + gy as i32 * scale, (gx - start) * scale, scale),
                    color,
                );
            }
        }
    }

    /// Text starting at (`x`, `y`) in at most `max_w` pixels; text that does not
    /// fit ends in `...`. Returns the width used.
    pub fn text(&mut self, s: &[u8], x: i32, y: i32, max_w: i32, scale: i32, color: u16) -> i32 {
        let adv = CELL_W * scale;
        let (keep, dots) = fit(s.len(), (max_w / adv).max(0) as usize);
        for i in 0..keep + dots {
            let ch = if i < keep { s[i] } else { b'.' };
            self.glyph(ch, x + i as i32 * adv, y, scale, color);
        }
        (keep + dots) as i32 * adv
    }

    /// Text ending at `right`.
    pub fn text_right(&mut self, s: &[u8], right: i32, y: i32, scale: i32, color: u16) -> i32 {
        let w = s.len() as i32 * CELL_W * scale;
        self.text(s, right - w, y, w, scale, color)
    }

    /// Text centred in `r`.
    pub fn text_center(&mut self, s: &[u8], r: Rect, scale: i32, color: u16) {
        let w = (s.len() as i32 * CELL_W * scale).min(r.w);
        self.text(s, r.x + (r.w - w) / 2, r.y + (r.h - CELL_H * scale) / 2, r.w, scale, color);
    }
}

/// How `len` characters go into `room`: characters kept, then dots.
fn fit(len: usize, room: usize) -> (usize, usize) {
    if len <= room {
        (len, 0)
    } else {
        let dots = room.min(3);
        (room - dots, dots)
    }
}

/// Decimal digits of `v`, written to the end of `buf`.
pub fn int(v: i32, buf: &mut [u8; 11]) -> &[u8] {
    let mut n = v.unsigned_abs();
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    if v < 0 {
        i -= 1;
        buf[i] = b'-';
    }
    &buf[i..]
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Touch {
    /// No event: a pass that only draws.
    None,
    Down(i32, i32),
    Move(i32, i32),
    Up(i32, i32),
    /// The gesture was lost; nothing it touched may fire.
    Cancel,
}

/// Touch state shared by the widgets of one screen.
pub struct Ui {
    touch: Touch,
    x: i32,
    y: i32,
    down_y: i32,
    /// The widget the finger landed on, 0 for none.
    owner: u16,
    inside: bool,
    blocked: bool,
    height: i32,
    dirty: Option<(i32, i32)>,
}

impl Ui {
    /// `height` is the surface's; everything starts out damaged.
    pub fn new(height: i32) -> Ui {
        Ui {
            touch: Touch::None,
            x: 0,
            y: 0,
            down_y: 0,
            owner: 0,
            inside: false,
            blocked: false,
            height,
            dirty: Some((0, height)),
        }
    }

    /// Starts an input pass. Run the screen function, then call [`Ui::end`].
    pub fn begin(&mut self, touch: Touch) {
        self.touch = touch;
        match touch {
            Touch::Down(x, y) => {
                self.x = x;
                self.y = y;
                self.down_y = y;
                self.owner = 0;
            }
            Touch::Move(x, y) | Touch::Up(x, y) => {
                self.x = x;
                self.y = y;
            }
            _ => {}
        }
    }

    pub fn end(&mut self) {
        if matches!(self.touch, Touch::Up(..) | Touch::Cancel) {
            self.owner = 0;
            self.inside = false;
        }
        self.touch = Touch::None;
    }

    /// While blocked, widgets draw but take no input: a dialog is over them.
    pub fn block(&mut self, on: bool) {
        self.blocked = on;
    }

    /// Marks the rows of `r` as needing a redraw.
    pub fn damage(&mut self, r: Rect) {
        let y0 = r.y.max(0);
        let y1 = (r.y + r.h).min(self.height);
        if y0 >= y1 {
            return;
        }
        self.dirty = Some(match self.dirty {
            Some((a, b)) => (a.min(y0), b.max(y1)),
            None => (y0, y1),
        });
    }

    pub fn damage_all(&mut self) {
        self.dirty = Some((0, self.height));
    }

    /// The rows to redraw and send, as (first, count), both even; clears them.
    pub fn take_damage(&mut self) -> Option<(i32, i32)> {
        let (a, b) = self.dirty.take()?;
        let a = a & !1;
        let b = ((b + 1) & !1).min(self.height);
        Some((a, b - a))
    }

    /// Press tracking shared by buttons and toggles: true when the finger was
    /// lifted inside `r` after landing in it. Sliding off cancels, sliding
    /// back on re-arms.
    fn press(&mut self, id: u16, r: Rect, enabled: bool) -> bool {
        if self.blocked || !enabled {
            return false;
        }
        match self.touch {
            Touch::Down(x, y) if self.owner == 0 && r.contains(x, y) => {
                self.owner = id;
                self.inside = true;
                self.damage(r);
            }
            Touch::Move(x, y) if self.owner == id => {
                let inside = r.contains(x, y);
                if inside != self.inside {
                    self.inside = inside;
                    self.damage(r);
                }
            }
            Touch::Up(x, y) if self.owner == id => {
                self.damage(r);
                self.inside = false;
                return r.contains(x, y);
            }
            Touch::Cancel if self.owner == id => {
                self.damage(r);
                self.inside = false;
            }
            _ => {}
        }
        false
    }

    fn held(&self, id: u16) -> bool {
        self.owner == id && self.inside
    }

    /// Title on the left, state on the right, violet divider below. 30 px tall.
    pub fn header(&mut self, p: &mut Painter, w: i32, title: &[u8], state: &[u8]) {
        let sw = p.text_right(state, w - 4, 4, 2, GREEN);
        p.text(title, 4, 4, w - 16 - sw, 2, WHITE);
        self.divider(p, 28, w);
    }

    pub fn divider(&mut self, p: &mut Painter, y: i32, w: i32) {
        p.fill(rect(4, y, w - 8, 2), VIOLET);
    }

    /// True when pressed and released inside.
    pub fn button(&mut self, p: &mut Painter, id: u16, r: Rect, label: &[u8], enabled: bool) -> bool {
        let hit = self.press(id, r, enabled);
        let (face, ink) = match (enabled, self.held(id)) {
            (false, _) => (BLACK, DIM),
            (true, true) => (GREEN, BLACK),
            (true, false) => (GREY, GREEN),
        };
        p.fill(r, face);
        p.outline(r, 2, if enabled { VIOLET } else { GREY });
        p.text_center(label, r, 2, ink);
        hit
    }

    /// A labelled switch; true when it was flipped.
    pub fn toggle(&mut self, p: &mut Painter, id: u16, r: Rect, label: &[u8], on: bool, enabled: bool) -> bool {
        let hit = self.press(id, r, enabled);
        if self.held(id) {
            p.fill(r, GREY);
        }
        let ink = if enabled { WHITE } else { DIM };
        p.text(label, r.x + 4, r.y + (r.h - CELL_H * 2) / 2, r.w - 64, 2, ink);
        let s = rect(r.x + r.w - 48, r.y + (r.h - 24) / 2, 44, 24);
        p.fill(s, if on { GREEN } else { GREY });
        p.outline(s, 2, VIOLET);
        let knob = if on { s.x + s.w - 20 } else { s.x + 4 };
        p.fill(rect(knob, s.y + 4, 16, 16), if on { BLACK } else { DIM });
        hit
    }

    /// A list of `n` rows, each `row_h` tall, drawn by `row`. Drag scrolls, a tap
    /// returns the row tapped.
    #[allow(clippy::too_many_arguments)]
    pub fn list(
        &mut self,
        p: &mut Painter,
        id: u16,
        r: Rect,
        row_h: i32,
        n: usize,
        st: &mut List,
        selected: Option<usize>,
        mut row: impl FnMut(&mut Painter, usize, Rect, bool),
    ) -> Option<usize> {
        let before = st.scroll;
        let mut tapped = None;
        if !self.blocked {
            match self.touch {
                Touch::Down(x, y) if self.owner == 0 && r.contains(x, y) => {
                    self.owner = id;
                    st.from = st.scroll;
                    st.drag = false;
                }
                Touch::Move(_, y) if self.owner == id => {
                    let dy = y - self.down_y;
                    if dy.abs() > DRAG_PX {
                        st.drag = true;
                    }
                    if st.drag {
                        st.scroll = st.from - dy;
                    }
                }
                Touch::Up(x, y) if self.owner == id => {
                    if !st.drag && r.contains(x, y) {
                        let i = ((y - r.y + st.scroll) / row_h) as usize;
                        if i < n {
                            tapped = Some(i);
                        }
                    }
                }
                _ => {}
            }
        }
        let total = n as i32 * row_h;
        let max = (total - r.h).max(0);
        st.scroll = st.scroll.clamp(0, max);
        if st.scroll != before {
            self.damage(r);
        }

        let body = rect(r.x, r.y, r.w - BAR_W - 2, r.h);
        p.clipped(body, |p| {
            let mut i = (st.scroll / row_h) as usize;
            while i < n {
                let y = r.y + i as i32 * row_h - st.scroll;
                if y >= r.y + r.h {
                    break;
                }
                let rr = rect(body.x, y, body.w, row_h);
                let sel = selected == Some(i);
                if sel {
                    p.fill(rr, GREEN);
                }
                row(p, i, rr, sel);
                i += 1;
            }
        });

        let track = rect(r.x + r.w - BAR_W, r.y, BAR_W, r.h);
        p.fill(track, GREY);
        if n > 0 {
            let h = if max == 0 { r.h } else { (r.h * r.h / total).max(MIN_THUMB) };
            let y = if max == 0 { 0 } else { (r.h - h) * st.scroll / max };
            p.fill(rect(track.x, r.y + y, BAR_W, h), GREEN);
        }
        tapped
    }

    /// A dialog over the screen: `Some(true)` for `yes`, `Some(false)` for
    /// Cancel. Draw the screen under it with [`Ui::block`] on.
    pub fn confirm(&mut self, p: &mut Painter, w: i32, title: &[u8], note: &[u8], yes: &[u8]) -> Option<bool> {
        let r = rect(12, (self.height - 140) / 2, w - 24, 140);
        p.fill(r, BLACK);
        p.outline(r, 2, VIOLET);
        p.text_center(title, rect(r.x + 6, r.y + 14, r.w - 12, 24), 2, WHITE);
        p.text_center(note, rect(r.x + 6, r.y + 48, r.w - 12, 14), 1, WHITE);
        let bw = (r.w - 36) / 2;
        let by = r.y + r.h - 56;
        if self.button(p, ID_CANCEL, rect(r.x + 12, by, bw, 44), b"Cancel", true) {
            return Some(false);
        }
        if self.button(p, ID_YES, rect(r.x + 24 + bw, by, bw, 44), yes, true) {
            return Some(true);
        }
        None
    }
}

const ID_CANCEL: u16 = 0xFFF0;
const ID_YES: u16 = 0xFFF1;

/// Scroll position of one list.
#[derive(Clone, Copy, Default)]
pub struct List {
    pub scroll: i32,
    from: i32,
    drag: bool,
}

impl List {
    /// Scrolls just enough to show row `i` in a list `h` tall.
    pub fn show(&mut self, i: usize, row_h: i32, h: i32) {
        let y = i as i32 * row_h;
        self.scroll = self.scroll.min(y).max(y + row_h - h);
    }
}

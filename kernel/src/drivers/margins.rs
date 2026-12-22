//! The glass around the framebuffer: three groups of rounded button outlines.
//!
//! The framebuffer is a 320x400 window at (45,45) inside a 410x502 glass, and
//! the 45-pixel margins on the left and right and the 57 rows below it belong
//! to no drawing client. This paints them once at boot with the button chrome
//! from TinyDesk's `display.c` line for line: five slots down each side column
//! and three across the bottom strip, each an outline of `COL_EDGE` violet
//! (`0x58CB`) two pixels thick with the ten-pixel corner radius, over the black
//! background the boot clear leaves.
//!
//! The three bottom-strip buttons are labelled "Next", "Enter" and "Quit" in
//! Lumen at 2x, bright green, centred in the button faces; the left column's
//! top button is labelled "OPT" and the second "APPS" in the main UI (the
//! emulator repurposes it for LOAD/SAVE) and the next three "ABCD", all at 2x
//! rotated 90 degrees clockwise so the text reads top to bottom (TinyDesk's
//! LABEL_CW); and the right column carries the arrow keys from top to bottom
//! -- the top button is a green unlabelled Hold key, then left, right, up,
//! down -- drawn upright at 2x from the custom arrow table in `font_symbol`,
//! because rotating an arrow turns it into a different arrow (TinyDesk's
//! right_label). The
//! corner rules are the ones TinyDesk measured and the
//! operator accepted: a button rounds where it faces the desktop and at the
//! outer end of its group, and stays square where it runs into a neighbour
//! along the glass, so a column reads as one frame around the screen rather
//! than five separate boxes.
//!
//! Geometry, in visible-glass coordinates (the controller's 22-column RAM
//! offset is added by `co5300`):
//!
//!   framebuffer   x 45..364, y 45..444
//!   left column   x  0..44,  y 45..444, five slots
//!   right column  x 365..409, y 45..444, five slots
//!   bottom strip  x 45..364, y 445..501, three slots
//!
//! Each window starts one column early and the two side columns also one row
//! early, in black margin: the CO5300 drops the first row and column of every
//! window, so those sacrificial pixels are the ones lost and the outlines begin
//! at their true coordinates whether or not the drop happens.

use crate::drivers::co5300;
use crate::drivers::margins_geom::{
    btn_face_x, col_face_y, col_slot_y, emu_volume_next, MarginButton, APP_PGDN_LABEL,
    APP_PGDN_SLOT, APP_PGUP_LABEL, APP_PGUP_SLOT, APP_UP_LABEL, BTN_N,
    BTN_RADIUS, COL_N, EMU_HOLD_SLOT, EMU_LOAD_LABEL, EMU_LOAD_SLOT,
    EMU_SAVE_LABEL, EMU_SELECT_SLOT, EMU_START_SLOT, EMU_VOLUME_LABELS,
    EMU_VOLUME_SLOT,
};
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use crate::prelude::*;

const BTN_BORDER: i32 = 2;

/// The violet outline and the dark grey face, in RGB565.
///
/// `0x10A2` is TinyDesk's `COL_FILL_DEFAULT`: RGB565(2,5,2), about 8% grey.
/// The gaps between buttons stay black, so the dark face reads as a button
/// sitting in black margin rather than as one continuous band.
const COL_EDGE: u16 = 0x58CB;
const COL_FILL: u16 = 0x10A2;
/// Exact label green (`0x07E0`) for the emulator Hold button face, matching
/// the button label ink so it stands out from the dark-grey buttons without
/// needing a label of its own.
const COL_FILL_HOLD: u16 = COL_LABEL;

/// Label ink: full-brightness green.
const COL_LABEL: u16 = 0x07E0;

use crate::drivers::font_lumen::{FONT, FONT_CELL_H, FONT_CELL_W, FONT_FIRST, FONT_LAST};

/// The bottom-strip labels, left to right, all at 2x.
const BTN_LABELS: [&str; BTN_N as usize] = ["Next", "Enter", "Quit"];
/// Bottom-strip labels while a launcher app owns the glass: Next becomes Up.
const BTN_LABELS_APP: [&str; BTN_N as usize] = [APP_UP_LABEL, "Enter", "Quit"];
/// The left-column labels, top to bottom, all at 2x and rotated clockwise.
/// The top button reads `OPT` and stays inert like the `APPS` and `ABCD`
/// ones; the second button reads `APPS` in the main UI (the emulator uses it
/// for LOAD/SAVE).
const LEFT_LABELS: [&str; COL_N as usize] = ["OPT", "APPS", "ABCD", "ABCD", "ABCD"];
/// The right-column labels, top to bottom: the reserved blank slot, then the
/// four arrow keys. Upright, not rotated.
const RIGHT_ARROWS: [Option<u16>; COL_N as usize] = [
    None,
    Some(0x2190), // leftwards arrow
    Some(0x2192), // rightwards arrow
    Some(0x2191), // upwards arrow
    Some(0x2193), // downwards arrow
];
/// Whether the top-right Hold button is being held down, in either the main
/// UI or the emulator. While set, the labelled buttons in the two side columns
/// show no label.
static HOLD_DOWN: AtomicBool = AtomicBool::new(false);

/// Right-column labels while the emulator owns the glass: the top Hold slot
/// stays blank and is told apart by its lighter fill; Select on the second,
/// Start on the third. Shortened to fit the column at 2x, turned
/// counter-clockwise like TinyDesk's app-mode right column. When Hold is down,
/// Select and Start clear.
fn emu_right_label(s: i32) -> Option<&'static str> {
    if s == EMU_HOLD_SLOT {
        None
    } else if s == EMU_SELECT_SLOT {
        if HOLD_DOWN.load(Ordering::Relaxed) { Some("") } else { Some("SEL") }
    } else if s == EMU_START_SLOT {
        if HOLD_DOWN.load(Ordering::Relaxed) { Some("") } else { Some("STRT") }
    } else {
        None
    }
}

/// Right-column labels while a launcher app owns the glass: the left and right
/// arrows become PgUp and PgDn as counter-clockwise words; the up and down
/// arrows keep their upright glyphs, and the top Hold slot stays blank.
fn app_right_label(s: i32) -> Option<&'static str> {
    if s == APP_PGUP_SLOT {
        Some(APP_PGUP_LABEL)
    } else if s == APP_PGDN_SLOT {
        Some(APP_PGDN_LABEL)
    } else {
        None
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MarginMode {
    Main,
    Emu,
    App,
    /// A graphics owner's own layout, passed alongside.
    Layout,
}

/// Index into `EMU_VOLUME_LABELS`, reset to `MUTE` whenever emulator mode
/// begins and advanced by each tap on the left-column volume button.
static EMU_VOLUME_STATE: AtomicU8 = AtomicU8::new(0);

/// Left-column label while the emulator owns the glass: the second button
/// down is `LOAD` normally and switches to `SAVE` while the Hold button is
/// down; the third shows the volume label; the others keep their OPT/ABCD
/// labels except while Hold is down, when they clear.
fn emu_left_label(s: i32) -> &'static str {
    let held = HOLD_DOWN.load(Ordering::Relaxed);
    if s == EMU_LOAD_SLOT {
        return if held { EMU_SAVE_LABEL } else { EMU_LOAD_LABEL };
    }
    if held {
        return "";
    }
    if s == EMU_VOLUME_SLOT {
        let idx = (EMU_VOLUME_STATE.load(Ordering::Relaxed) as usize)
            .min(EMU_VOLUME_LABELS.len() - 1);
        EMU_VOLUME_LABELS[idx]
    } else {
        LEFT_LABELS[s as usize]
    }
}
const BTN_LABEL_SCALE: i32 = 2;

use crate::drivers::margins_geom::{
    BTN_X0, BTN_X1, BTN_Y0, BTN_Y1, COL_Y0, COL_Y1, LEFT_X0, LEFT_X1, RIGHT_X0, RIGHT_X1,
};
use crate::drivers::margins_geom::{
    arrow_for, Layout, Slot, EMPTY_LAYOUT, SLOT_ACCENT, SLOT_ARROW, SLOT_BOTTOM0, SLOT_LEFT0,
    SLOT_RIGHT0,
};

#[derive(Clone, Copy, Default)]
struct Corners {
    tl: bool,
    tr: bool,
    bl: bool,
    br: bool,
}

/// Is `(x, y)` inside the rounded shape with only the flagged corners cut?
fn button_has(x: i32, y: i32, x0: i32, y0: i32, x1: i32, y1: i32, r: i32, c: Corners) -> bool {
    if x < x0 || x > x1 || y < y0 || y > y1 {
        return false;
    }
    if r <= 0 {
        return true;
    }

    let (cx, cy) = if y < y0 + r {
        if c.tl && x < x0 + r {
            (x0 + r, y0 + r)
        } else if c.tr && x > x1 - r {
            (x1 - r, y0 + r)
        } else {
            return true;
        }
    } else if y > y1 - r {
        if c.bl && x < x0 + r {
            (x0 + r, y1 - r)
        } else if c.br && x > x1 - r {
            (x1 - r, y1 - r)
        } else {
            return true;
        }
    } else {
        return true;
    };

    let dx = x - cx;
    let dy = y - cy;
    dx * dx + dy * dy <= r * r
}

/// Border, face, or black outside: the shape minus a copy of itself inset by
/// `BTN_BORDER`, which gives an even stroke around the arcs as well as the
/// straight edges.
fn button_pixel(
    x: i32,
    y: i32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    c: Corners,
    fill: u16,
) -> u16 {
    if !button_has(x, y, x0, y0, x1, y1, BTN_RADIUS, c) {
        return 0x0000;
    }
    let r = BTN_RADIUS - BTN_BORDER;
    if x1 - x0 + 1 <= 2 * BTN_BORDER || y1 - y0 + 1 <= 2 * BTN_BORDER {
        return fill;
    }
    if !button_has(
        x,
        y,
        x0 + BTN_BORDER,
        y0 + BTN_BORDER,
        x1 - BTN_BORDER,
        y1 - BTN_BORDER,
        if r < 0 { 0 } else { r },
        c,
    ) {
        return COL_EDGE;
    }
    fill
}

fn bar_corners(s: i32) -> Corners {
    Corners {
        tl: true,
        tr: true,
        bl: s == 0,
        br: s == BTN_N - 1,
    }
}

fn column_corners(s: i32, desk_right: bool) -> Corners {
    if desk_right {
        Corners {
            tl: s == 0,
            tr: true,
            bl: s == COL_N - 1,
            br: true,
        }
    } else {
        Corners {
            tl: true,
            tr: s == 0,
            bl: true,
            br: s == COL_N - 1,
        }
    }
}

/// A column slot drawn from an owner's layout: black and inert unless shown,
/// the accent fill on request, an arrow for its key code or its label turned
/// to read along the column.
fn layout_column_pixel(sl: &Slot, x: i32, y: i32, x0: i32, x1: i32, g0: i32, g1: i32, desk_right: bool, s: i32) -> u16 {
    if !sl.shown() {
        return 0x0000;
    }
    let fill = if sl.flags & SLOT_ACCENT != 0 { COL_FILL_HOLD } else { COL_FILL };
    let c = button_pixel(x, y, x0, g0, x1, g1, column_corners(s, desk_right), fill);
    if c != fill {
        return c;
    }
    let ink = if sl.flags & SLOT_ARROW != 0 {
        arrow_for(sl.code).and_then(|cp| arrow_pixel(cp, x, y, x0, x1, g0, g1))
    } else if desk_right {
        clockwise_label_pixel(sl.label_str(), x, y, x0, x1, g0, g1)
    } else {
        counterclockwise_label_pixel(sl.label_str(), x, y, x0, x1, g0, g1)
    };
    ink.unwrap_or(c)
}

fn column_pixel(x: i32, y: i32, x0: i32, x1: i32, desk_right: bool, mode: MarginMode, layout: &Layout) -> u16 {
    if x < x0 || x > x1 || y < COL_Y0 || y > COL_Y1 {
        return 0x0000;
    }
    for s in 0..COL_N {
        let (g0, g1) = col_face_y(s);
        if y < g0 || y > g1 {
            continue;
        }
        if mode == MarginMode::Layout {
            let base = if desk_right { SLOT_LEFT0 } else { SLOT_RIGHT0 };
            return layout_column_pixel(&layout.slots[base + s as usize], x, y, x0, x1, g0, g1, desk_right, s);
        }
        let fill = if !desk_right && s == EMU_HOLD_SLOT {
            COL_FILL_HOLD
        } else {
            COL_FILL
        };
        let c = button_pixel(x, y, x0, g0, x1, g1, column_corners(s, desk_right), fill);
        // Gated on the face so ink never eats into the border.
        if c == fill {
            let ink = match mode {
                MarginMode::Emu => {
                    if desk_right {
                        clockwise_label_pixel(emu_left_label(s), x, y, x0, x1, g0, g1)
                    } else {
                        emu_right_label_pixel(s, x, y, x0, x1, g0, g1)
                    }
                }
                MarginMode::App => {
                    if desk_right {
                        let label = if HOLD_DOWN.load(Ordering::Relaxed) { "" } else { LEFT_LABELS[s as usize] };
                        clockwise_label_pixel(label, x, y, x0, x1, g0, g1)
                    } else if HOLD_DOWN.load(Ordering::Relaxed) {
                        None
                    } else if let Some(label) = app_right_label(s) {
                        counterclockwise_label_pixel(label, x, y, x0, x1, g0, g1)
                    } else {
                        column_arrow_pixel(s, x, y, x0, x1, g0, g1)
                    }
                }
                MarginMode::Layout => None,
                MarginMode::Main => {
                    if desk_right {
                        let label = if HOLD_DOWN.load(Ordering::Relaxed) { "" } else { LEFT_LABELS[s as usize] };
                        clockwise_label_pixel(label, x, y, x0, x1, g0, g1)
                    } else if HOLD_DOWN.load(Ordering::Relaxed) {
                        None
                    } else {
                        column_arrow_pixel(s, x, y, x0, x1, g0, g1)
                    }
                }
            };
            if let Some(col) = ink {
                return col;
            }
        }
        return c;
    }
    0x0000
}

/// Top-left of the 2x clockwise-rotated label in left-column slot `s`.
///
/// The bounding box swaps dimensions under rotation: width is the font cell
/// height at 2x (20 px), height is `n * cell width * 2` (56 px for \"ABCD\").
/// It is centred in the face inset by the radius, then shifted by a quarter of
/// the label's thickness toward the glyph's top edge -- the right-hand side --
/// which is the desk-facing side and matches the bottom labels' quarter-height
/// raise in the label's own orientation.
fn column_label_origin(label: &str, x0: i32, x1: i32, g0: i32, g1: i32) -> (i32, i32) {
    let n = label.len() as i32;
    let w = (FONT_CELL_H as i32) * BTN_LABEL_SCALE;
    let h = n * (FONT_CELL_W as i32) * BTN_LABEL_SCALE;
    let fx0 = x0 + BTN_RADIUS;
    let fx1 = x1 - BTN_RADIUS;
    let fy0 = g0 + BTN_RADIUS;
    let fy1 = g1 - BTN_RADIUS;
    (
        fx0 + ((fx1 - fx0 + 1) - w) / 2 + w / 4,
        fy0 + ((fy1 - fy0 + 1) - h) / 2,
    )
}

/// The clockwise-rotated label ink for left-column slot `s` at `(x, y)`.
///
/// Same mapping as TinyDesk's LABEL_CW: glyph rows become pixel columns with
/// row 0 at the right edge, glyph columns become pixel rows with bit 6 (the
/// leftmost dot) at the top, and characters run top to bottom.
fn clockwise_label_pixel(label: &str, x: i32, y: i32, x0: i32, x1: i32, g0: i32, g1: i32) -> Option<u16> {
    let (ox, oy) = column_label_origin(label, x0, x1, g0, g1);
    let cw = FONT_CELL_W as i32 * BTN_LABEL_SCALE;
    let ch = FONT_CELL_H as i32 * BTN_LABEL_SCALE;
    let dx = x - ox;
    let dy = y - oy;
    if dx < 0 || dx >= ch || dy < 0 || dy >= label.len() as i32 * cw {
        return None;
    }
    let idx = (dy / cw) as usize;
    let ch_byte = *label.as_bytes().get(idx)?;
    if ch_byte < FONT_FIRST || ch_byte > FONT_LAST {
        return None;
    }
    let gy = (FONT_CELL_H as i32 - 1) - dx / BTN_LABEL_SCALE;
    let gx = (dy % cw) / BTN_LABEL_SCALE;
    let row = FONT[(ch_byte - FONT_FIRST) as usize][gy as usize];
    if row & (0x40 >> gx) != 0 {
        Some(COL_LABEL)
    } else {
        None
    }
}

/// The upright 2x arrow ink for right-column slot `s` at `(x, y)`.
///
/// Arrows are never rotated: turning an arrow by 90 degrees changes which way
/// it points, which is the reason TinyDesk draws the right column's arrows
/// upright. The glyph comes from the shared lookup so it resolves through
/// `font_symbol`'s custom arrow table; the label is centred in the face inset
/// by the radius and shifted a quarter of its height toward the glyph's top
/// edge, the same raise the bottom labels get in their own orientation.
fn column_arrow_pixel(s: i32, x: i32, y: i32, x0: i32, x1: i32, g0: i32, g1: i32) -> Option<u16> {
    arrow_pixel(RIGHT_ARROWS[s as usize]?, x, y, x0, x1, g0, g1)
}

/// The upright arrow glyph `cp` centred in a column face, as above.
fn arrow_pixel(cp: u16, x: i32, y: i32, x0: i32, x1: i32, g0: i32, g1: i32) -> Option<u16> {
    let glyph = crate::drivers::font::glyph(cp);
    let w = (FONT_CELL_W as i32) * BTN_LABEL_SCALE;
    let h = (FONT_CELL_H as i32) * BTN_LABEL_SCALE;
    let fx0 = x0 + BTN_RADIUS;
    let fx1 = x1 - BTN_RADIUS;
    let fy0 = g0 + BTN_RADIUS;
    let fy1 = g1 - BTN_RADIUS;
    let ox = fx0 + ((fx1 - fx0 + 1) - w) / 2;
    let oy = fy0 + ((fy1 - fy0 + 1) - h) / 2 - h / 4;
    let dx = x - ox;
    let dy = y - oy;
    if dx < 0 || dx >= w || dy < 0 || dy >= h {
        return None;
    }
    let gx = dx / BTN_LABEL_SCALE;
    let gy = dy / BTN_LABEL_SCALE;
    if glyph[gy as usize] & (0x40 >> gx) != 0 {
        Some(COL_LABEL)
    } else {
        None
    }
}

/// Top-left of a counter-clockwise rotated right-column label, centred in the
/// face inset by the corner radius.
fn right_ccw_label_origin(label: &str, x0: i32, x1: i32, g0: i32, g1: i32) -> (i32, i32) {
    let n = label.len() as i32;
    let w = (FONT_CELL_H as i32) * BTN_LABEL_SCALE;
    let h = n * (FONT_CELL_W as i32) * BTN_LABEL_SCALE;
    let fx0 = x0 + BTN_RADIUS;
    let fx1 = x1 - BTN_RADIUS;
    let fy0 = g0 + BTN_RADIUS;
    let fy1 = g1 - BTN_RADIUS;
    (
        fx0 + ((fx1 - fx0 + 1) - w) / 2,
        fy0 + ((fy1 - fy0 + 1) - h) / 2,
    )
}

/// The counter-clockwise rotated ink for a right-column label at `(x, y)`:
/// the mirror of the left column's clockwise words, first character at the
/// bottom reading upward (TinyDesk's LABEL_CCW).
fn counterclockwise_label_pixel(label: &str, x: i32, y: i32, x0: i32, x1: i32, g0: i32, g1: i32) -> Option<u16> {
    let (ox, oy) = right_ccw_label_origin(label, x0, x1, g0, g1);
    let cw = FONT_CELL_W as i32 * BTN_LABEL_SCALE;
    let ch = FONT_CELL_H as i32 * BTN_LABEL_SCALE;
    let dx = x - ox;
    let dy = y - oy;
    if dx < 0 || dx >= ch || dy < 0 || dy >= label.len() as i32 * cw {
        return None;
    }
    let idx = (label.len() as i32 - 1 - dy / cw) as usize;
    let ch_byte = *label.as_bytes().get(idx)?;
    if ch_byte < FONT_FIRST || ch_byte > FONT_LAST {
        return None;
    }
    let gy = dx / BTN_LABEL_SCALE;
    let gx = (FONT_CELL_W as i32 - 1) - (dy % cw) / BTN_LABEL_SCALE;
    let row = FONT[(ch_byte - FONT_FIRST) as usize][gy as usize];
    if row & (0x40 >> gx) != 0 {
        Some(COL_LABEL)
    } else {
        None
    }
}

/// The counter-clockwise rotated ink for a right-column emulator label in slot
/// `s` at `(x, y)`.
fn emu_right_label_pixel(s: i32, x: i32, y: i32, x0: i32, x1: i32, g0: i32, g1: i32) -> Option<u16> {
    let label = emu_right_label(s)?;
    counterclockwise_label_pixel(label, x, y, x0, x1, g0, g1)
}

fn bottom_pixel(x: i32, y: i32, labels: &[&str; BTN_N as usize], shown: [bool; BTN_N as usize]) -> u16 {
    if x < BTN_X0 || x > BTN_X1 || y < BTN_Y0 || y > BTN_Y1 {
        return 0x0000;
    }
    for s in 0..BTN_N {
        let (g0, g1) = btn_face_x(s);
        if x < g0 || x > g1 {
            continue;
        }
        if !shown[s as usize] {
            return 0x0000;
        }
        let c = button_pixel(x, y, g0, BTN_Y0, g1, BTN_Y1, bar_corners(s), COL_FILL);
        // Gate on the face so glyph ink can never eat into the violet border.
        if c == COL_FILL {
            if let Some(col) = label_pixel(labels, s, x, y) {
                return col;
            }
        }
        return c;
    }
    0x0000
}

fn bottom_labels(mode: MarginMode) -> &'static [&'static str; BTN_N as usize] {
    match mode {
        MarginMode::App => &BTN_LABELS_APP,
        _ => &BTN_LABELS,
    }
}

/// Top-left of the 2x label inside bottom-strip slot `s`, centred in the face
/// inset by the corner radius (TinyDesk's label_place bounds).
fn label_origin(labels: &[&str; BTN_N as usize], s: i32) -> (i32, i32) {
    let (g0, g1) = btn_face_x(s);
    let label = labels[s as usize];
    let n = label.len() as i32;
    let w = n * (FONT_CELL_W as i32) * BTN_LABEL_SCALE;
    let h = (FONT_CELL_H as i32) * BTN_LABEL_SCALE;
    let fx0 = g0 + BTN_RADIUS;
    let fx1 = g1 - BTN_RADIUS;
    let fy0 = BTN_Y0 + BTN_RADIUS;
    let fy1 = BTN_Y1 - BTN_RADIUS;
    (
        fx0 + ((fx1 - fx0 + 1) - w) / 2,
        // Centred, then raised by a quarter of the label's height so the text
        // sits above the vertical middle of the face.
        fy0 + ((fy1 - fy0 + 1) - h) / 2 - h / 4,
    )
}

/// The label ink for slot `s` at `(x, y)`, if this pixel is inside a lit glyph dot.
fn label_pixel(labels: &[&str; BTN_N as usize], s: i32, x: i32, y: i32) -> Option<u16> {
    let label = labels[s as usize];
    let (ox, oy) = label_origin(labels, s);
    let cw = FONT_CELL_W as i32 * BTN_LABEL_SCALE;
    let ch = FONT_CELL_H as i32 * BTN_LABEL_SCALE;
    let n = label.len() as i32;
    if x < ox || x >= ox + n * cw || y < oy || y >= oy + ch {
        return None;
    }
    let idx = ((x - ox) / cw) as usize;
    let ch_byte = *label.as_bytes().get(idx)?;
    if ch_byte < FONT_FIRST || ch_byte > FONT_LAST {
        return None;
    }
    let gx = ((x - ox) % cw) / BTN_LABEL_SCALE;
    let gy = ((y - oy) % ch) / BTN_LABEL_SCALE;
    let row = FONT[(ch_byte - FONT_FIRST) as usize][gy as usize];
    if row & (0x40 >> gx) != 0 {
        Some(COL_LABEL)
    } else {
        None
    }
}


/// The key bytes a margin button sends to the panel console, matching what the
/// BLE keyboard produces for the equivalent key. Noop buttons send nothing.
pub fn button_key(button: MarginButton) -> Option<&'static [u8]> {
    use crate::drivers::att::hid_escape;
    match button {
        MarginButton::Next => Some(b"\t"),
        MarginButton::Enter => Some(b"\n"),
        MarginButton::Quit => Some(&[0x03]),
        MarginButton::Left => hid_escape(0x50),
        MarginButton::Right => hid_escape(0x4F),
        MarginButton::Up => hid_escape(0x52),
        MarginButton::Down => hid_escape(0x51),
        MarginButton::Noop => None,
    }
}

/// Composes one rectangle in a PSRAM buffer and streams it to the panel.
pub(crate) fn paint_rect(
    ctrl_x: u16,
    y: u16,
    w: u16,
    h: u16,
    f: impl Fn(i32, i32) -> u16,
) -> Result<(), esp_hal::spi::Error> {
    let wu = w as usize;
    let hu = h as usize;
    let mut buf: Vec<u8> = Vec::new();
    if buf.try_reserve_exact(wu * hu * 2).is_err() {
        return Ok(());
    }
    buf.resize(wu * hu * 2, 0);

    let vx0 = ctrl_x as i32 - co5300::PANEL_COL_OFFSET as i32;
    let vy0 = y as i32;
    for iy in 0..hu {
        for ix in 0..wu {
            let c = f(vx0 + ix as i32, vy0 + iy as i32);
            let o = (iy * wu + ix) * 2;
            buf[o] = (c >> 8) as u8;
            buf[o + 1] = c as u8;
        }
    }
    co5300::push_rect_ctrl(ctrl_x, y, w, h, &buf)
}

/// Blacks out the margin buttons hidden while the emulator owns the glass:
/// the lower two slots of both side columns and all three bottom-strip
/// buttons. Each fill spends one sacrificial row and column so the CO5300's
/// dropped top-left pixels do not leave a stale border or ink behind.
pub fn hide_for_emu() -> Result<(), esp_hal::spi::Error> {
    if !co5300::is_ready() {
        return Ok(());
    }
    let off = co5300::PANEL_COL_OFFSET as i32;
    for (x, y, w, h) in crate::drivers::margins_geom::emu_hidden_rects() {
        co5300::fill_rect_ctrl(
            (x + off - 1) as u16,
            (y - 1) as u16,
            (w + 1) as u16,
            (h + 1) as u16,
            0x0000,
        )?;
    }
    Ok(())
}

/// Repaints the visible right-column slots with the emulator's Select and Start
/// labels. Only the top three slots are touched so the drawn Game Boy cluster
/// below them is left alone.
pub fn paint_emu_right() -> Result<(), esp_hal::spi::Error> {
    if !co5300::is_ready() {
        return Ok(());
    }
    let off = co5300::PANEL_COL_OFFSET as i32;
    let (_, g1) = col_face_y(EMU_START_SLOT);
    paint_rect(
        (RIGHT_X0 + off - 1) as u16,
        (COL_Y0 - 1) as u16,
        (RIGHT_X1 - RIGHT_X0 + 2) as u16,
        (g1 - COL_Y0 + 2) as u16,
        |x, y| column_pixel(x, y, RIGHT_X0, RIGHT_X1, false, MarginMode::Emu, &EMPTY_LAYOUT),
    )
}

/// Repaints the visible left-column slots with the emulator's labels: the
/// third slot down carries the volume label, the two above it keep OPT and
/// ABCD.
pub fn paint_emu_left() -> Result<(), esp_hal::spi::Error> {
    if !co5300::is_ready() {
        return Ok(());
    }
    let off = co5300::PANEL_COL_OFFSET as i32;
    let (_, g1) = col_face_y(EMU_VOLUME_SLOT);
    paint_rect(
        (LEFT_X0 + off - 1) as u16,
        (COL_Y0 - 1) as u16,
        (LEFT_X1 - LEFT_X0 + 2) as u16,
        (g1 - COL_Y0 + 2) as u16,
        |x, y| column_pixel(x, y, LEFT_X0, LEFT_X1, true, MarginMode::Emu, &EMPTY_LAYOUT),
    )
}

/// Resets the emulator volume label to `MUTE` and paints the left column.
/// Called whenever emulator mode starts so every run begins at `MUTE`.
pub fn reset_emu_left() {
    EMU_VOLUME_STATE.store(0, Ordering::Relaxed);
    crate::drivers::audio::set_volume_step(0);
    HOLD_DOWN.store(false, Ordering::Relaxed);
    let _ = paint_emu_left();
}

/// Records whether the top-right Hold button is held down. When the state
/// changes, repaints the side columns so the other labels clear while held
/// and return on release: the top three visible slots in emulator mode, the
/// full columns in the main UI.
pub fn set_hold(held: bool, emu: bool) {
    if HOLD_DOWN.swap(held, Ordering::Relaxed) == held {
        return;
    }
    if emu {
        let _ = paint_emu_left();
        let _ = paint_emu_right();
    } else {
        let _ = paint_columns();
        // The right column's sacrificial pixel column overlaps the
        // framebuffer's last column; ask the console to repaint it.
        crate::drivers::panelterm::request_redraw();
    }
}

/// Advances the emulator volume label one step on a tap and repaints it:
/// MUTE -> 25% -> 50% -> 75% -> 100% -> MUTE. The audio driver's gain follows
/// the same state.
pub fn cycle_emu_volume() -> u8 {
    let next = emu_volume_next(EMU_VOLUME_STATE.load(Ordering::Relaxed));
    EMU_VOLUME_STATE.store(next, Ordering::Relaxed);
    crate::drivers::audio::set_volume_step(next);
    let _ = paint_emu_left();
    next
}

/// Paints the two full side columns in `mode` with the current Hold state,
/// including the sacrificial margins.
fn paint_columns_mode(mode: MarginMode, layout: &Layout) -> Result<(), esp_hal::spi::Error> {
    if !co5300::is_ready() {
        return Ok(());
    }
    let off = co5300::PANEL_COL_OFFSET as i32;

    // Left column: one sacrificial row above and one column left (controller
    // column 21, off the visible glass).
    paint_rect(
        (LEFT_X0 + off - 1) as u16,
        (COL_Y0 - 1) as u16,
        (LEFT_X1 - LEFT_X0 + 2) as u16,
        (COL_Y1 - COL_Y0 + 2) as u16,
        |x, y| column_pixel(x, y, LEFT_X0, LEFT_X1, true, mode, layout),
    )?;

    // Right column: the sacrificial column is the framebuffer's own last
    // column, which the console repaints; the sacrificial row is black margin.
    paint_rect(
        (RIGHT_X0 + off - 1) as u16,
        (COL_Y0 - 1) as u16,
        (RIGHT_X1 - RIGHT_X0 + 2) as u16,
        (COL_Y1 - COL_Y0 + 2) as u16,
        |x, y| column_pixel(x, y, RIGHT_X0, RIGHT_X1, false, mode, layout),
    )?;

    Ok(())
}

fn paint_bottom_mode(mode: MarginMode, layout: &Layout) -> Result<(), esp_hal::spi::Error> {
    if !co5300::is_ready() {
        return Ok(());
    }
    let (labels, shown) = if mode == MarginMode::Layout {
        let b = &layout.slots[SLOT_BOTTOM0..SLOT_BOTTOM0 + BTN_N as usize];
        (
            [b[0].label_str(), b[1].label_str(), b[2].label_str()],
            [b[0].shown(), b[1].shown(), b[2].shown()],
        )
    } else {
        (*bottom_labels(mode), [true; BTN_N as usize])
    };
    let off = co5300::PANEL_COL_OFFSET as i32;
    // Bottom strip: one sacrificial column in the black margin below the left
    // column; no row can be spent without touching the framebuffer's last row.
    paint_rect(
        (BTN_X0 + off - 1) as u16,
        BTN_Y0 as u16,
        (BTN_X1 - BTN_X0 + 2) as u16,
        (BTN_Y1 - BTN_Y0 + 1) as u16,
        |x, y| bottom_pixel(x, y, &labels, shown),
    )
}

/// Paints the two full side columns in main-UI mode with the current Hold
/// state, including the sacrificial margins.
fn paint_columns() -> Result<(), esp_hal::spi::Error> {
    paint_columns_mode(MarginMode::Main, &EMPTY_LAYOUT)
}

/// Paints all three margin groups in the main UI: the two side columns and the
/// bottom strip.
pub fn paint() -> Result<(), esp_hal::spi::Error> {
    HOLD_DOWN.store(false, Ordering::Relaxed);
    paint_columns_mode(MarginMode::Main, &EMPTY_LAYOUT)?;
    paint_bottom_mode(MarginMode::Main, &EMPTY_LAYOUT)
}

/// Paints all three margin groups with the launcher app labels: the right
/// column's left/right arrows read PgUp/PgDn and the bottom strip's Next reads
/// Up. Called when a launcher app claims app mode.
pub fn paint_app() -> Result<(), esp_hal::spi::Error> {
    HOLD_DOWN.store(false, Ordering::Relaxed);
    paint_columns_mode(MarginMode::App, &EMPTY_LAYOUT)?;
    paint_bottom_mode(MarginMode::App, &EMPTY_LAYOUT)
}

/// Paints all three margin groups from a graphics owner's layout. Called by
/// `glass` whenever such an owner gets the glass or changes its layout.
/// Repaints only the slots of `next` that differ from `prev`, each side slot
/// as its own band (with the row above it as the sacrificial row, which holds
/// the previous slot's unchanged edge) and the bottom strip whole.
pub fn paint_layout_changed(prev: &Layout, next: &Layout) -> Result<(), esp_hal::spi::Error> {
    if !co5300::is_ready() {
        return Ok(());
    }
    let off = co5300::PANEL_COL_OFFSET as i32;
    for (base, x0, x1, left) in [
        (SLOT_LEFT0, LEFT_X0, LEFT_X1, true),
        (SLOT_RIGHT0, RIGHT_X0, RIGHT_X1, false),
    ] {
        for s in 0..COL_N {
            let i = base + s as usize;
            if prev.slots[i] == next.slots[i] {
                continue;
            }
            let y0 = col_slot_y(s) - 1;
            let y1 = col_slot_y(s + 1) - 1;
            paint_rect(
                (x0 + off - 1) as u16,
                y0 as u16,
                (x1 - x0 + 2) as u16,
                (y1 - y0 + 1) as u16,
                |x, y| column_pixel(x, y, x0, x1, left, MarginMode::Layout, next),
            )?;
        }
    }
    let b = SLOT_BOTTOM0..SLOT_BOTTOM0 + BTN_N as usize;
    if prev.slots[b.clone()] != next.slots[b] {
        paint_bottom_mode(MarginMode::Layout, next)?;
    }
    Ok(())
}

pub fn paint_layout(layout: &Layout) -> Result<(), esp_hal::spi::Error> {
    HOLD_DOWN.store(false, Ordering::Relaxed);
    paint_columns_mode(MarginMode::Layout, layout)?;
    paint_bottom_mode(MarginMode::Layout, layout)
}

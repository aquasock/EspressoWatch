//! Pure geometry and pixel colours for the on-glass Game Boy control cluster.
//!
//! This is the design source for gbc's drawn controls, not part of any binary:
//! `tools/gbc_pad_image.py` compiles it on the host, with the kernel's Lumen
//! font tables as `crate::drivers::font`, through `tools/tests/gbc_pad_host`,
//! and writes the run-length image `gbc_pad_image.rs` that gbc blits.
//! `userland/apps/src/bin/gbc.rs::pad_hit` repeats `hit_test`'s geometry, and
//! the host tests check both.
//!
//! The layout is TinyDesk's `ports/twatchultra/main/gb.c` and `gamepad.c`
//! translated to this watch's panel coordinates: an upright 148-pixel cross
//! with rounded arm tips on the lower left, and two 74-pixel circles (A and B)
//! on the lower right, all drawn over black with the two-pixel violet outline
//! and dark grey face used by the margin buttons. The glyphs come from the
//! firmware's Lumen tables rather than TinyDesk's 8x16 console font.
//!
//! Coordinates are visible-glass panel pixels (0..409 across, 0..501 down),
//! the same space `touchpad` reports and the margins painter uses before it
//! adds the CO5300's column offset.

use crate::drivers::font;

pub const COL_BG: u16 = 0x0000;
pub const COL_FACE: u16 = 0x10A2;
pub const COL_EDGE: u16 = 0x58CB;
pub const COL_INK: u16 = 0x07E0;

pub const DPAD_LEFT: i32 = 44;
pub const DPAD_TOP: i32 = 343;
pub const DPAD_SIZE: i32 = 148;
pub const DPAD_LINE: i32 = 2;
pub const DPAD_TIP_R: i32 = 5;

pub const PAD_D: i32 = 74;
pub const PAD_A_CX: i32 = 350;
pub const PAD_A_CY: i32 = 378;
pub const PAD_B_CX: i32 = 290;
pub const PAD_B_CY: i32 = 460;

/// The Lumen 7x10 cell drawn at 3x (21x30), close to TinyDesk's doubled 8x16.
pub const GLYPH_SCALE: i32 = 3;
pub const GLYPH_W: i32 = 7 * GLYPH_SCALE;
pub const GLYPH_H: i32 = 10 * GLYPH_SCALE;

const DPAD_ARM: i32 = DPAD_SIZE / 3;

fn dpad_cross(sx: i32, sy: i32) -> bool {
    if sx < 0 || sy < 0 || sx >= DPAD_SIZE || sy >= DPAD_SIZE {
        return false;
    }
    (sy >= DPAD_ARM && sy < 2 * DPAD_ARM) || (sx >= DPAD_ARM && sx < 2 * DPAD_ARM)
}

fn dpad_corner(i: i32) -> (i32, i32, i32, i32) {
    let last = DPAD_SIZE - 1;
    let a = DPAD_ARM;
    match i {
        0 => (0, a, 1, 1),
        1 => (0, 2 * a - 1, 1, -1),
        2 => (last, a, -1, 1),
        3 => (last, 2 * a - 1, -1, -1),
        4 => (a, 0, 1, 1),
        5 => (2 * a - 1, 0, -1, 1),
        6 => (a, last, 1, -1),
        _ => (2 * a - 1, last, -1, -1),
    }
}

pub fn dpad_inside(sx: i32, sy: i32) -> bool {
    if !dpad_cross(sx, sy) {
        return false;
    }
    if DPAD_TIP_R <= 0 {
        return true;
    }
    for i in 0..8 {
        let (cx, cy, dx, dy) = dpad_corner(i);
        let r = DPAD_TIP_R;
        let (lo_x, hi_x) = if dx > 0 { (cx, cx + r) } else { (cx - r, cx) };
        let (lo_y, hi_y) = if dy > 0 { (cy, cy + r) } else { (cy - r, cy) };
        if sx < lo_x || sx > hi_x || sy < lo_y || sy > hi_y {
            continue;
        }
        let ox = cx + dx * r;
        let oy = cy + dy * r;
        let ex = sx - ox;
        let ey = sy - oy;
        if ex * ex + ey * ey > r * r {
            return false;
        }
    }
    true
}

fn dpad_core(sx: i32, sy: i32) -> bool {
    for dy in -DPAD_LINE..=DPAD_LINE {
        for dx in -DPAD_LINE..=DPAD_LINE {
            if !dpad_inside(sx + dx, sy + dy) {
                return false;
            }
        }
    }
    true
}

fn pad_inside(cx: i32, cy: i32, x: i32, y: i32) -> bool {
    let dx2 = 2 * (x - cx);
    let dy2 = 2 * (y - cy);
    let rr = PAD_D - 1;
    dx2 * dx2 + dy2 * dy2 <= rr * rr
}

fn pad_core(cx: i32, cy: i32, x: i32, y: i32) -> bool {
    for dy in -DPAD_LINE..=DPAD_LINE {
        for dx in -DPAD_LINE..=DPAD_LINE {
            if !pad_inside(cx, cy, x + dx, y + dy) {
                return false;
            }
        }
    }
    true
}

fn glyph_ink(cp: u16, px: i32, py: i32) -> bool {
    if px < 0 || py < 0 || px >= GLYPH_W || py >= GLYPH_H {
        return false;
    }
    let cell = font::glyph(cp);
    let row = (py / GLYPH_SCALE) as usize;
    let col = (px / GLYPH_SCALE) as usize;
    cell[row] & (0x40 >> col) != 0
}

fn arrow_ink(sx: i32, sy: i32) -> bool {
    let arm = DPAD_ARM;
    let near = arm / 2;
    let far = 5 * arm / 2;
    let centre = (DPAD_SIZE - GLYPH_W) / 2;
    let half_h = (DPAD_SIZE - GLYPH_H) / 2;
    let gx = [centre, centre, near - GLYPH_W / 2, far - GLYPH_W / 2];
    let gy = [near - GLYPH_H / 2, far - GLYPH_H / 2, half_h, half_h];
    let cps = [0x2191u16, 0x2193, 0x2190, 0x2192];
    for i in 0..4 {
        if glyph_ink(cps[i], sx - gx[i], sy - gy[i]) {
            return true;
        }
    }
    false
}

fn label_ink(cp: u16, cx: i32, cy: i32, x: i32, y: i32) -> bool {
    let px = (x - cx) + GLYPH_W / 2;
    let py = (y - cy) + GLYPH_H / 2;
    glyph_ink(cp, px, py)
}

/// One visible-glass pixel of the control cluster, or black outside it.
pub fn pixel(x: i32, y: i32) -> u16 {
    let sx = x - DPAD_LEFT;
    let sy = y - DPAD_TOP;
    if dpad_inside(sx, sy) {
        let mut c = if dpad_core(sx, sy) { COL_FACE } else { COL_EDGE };
        if c == COL_FACE && arrow_ink(sx, sy) {
            c = COL_INK;
        }
        return c;
    }
    for (cx, cy, label) in [
        (PAD_A_CX, PAD_A_CY, b'A' as u16),
        (PAD_B_CX, PAD_B_CY, b'B' as u16),
    ] {
        if !pad_inside(cx, cy, x, y) {
            continue;
        }
        let mut c = if pad_core(cx, cy, x, y) { COL_FACE } else { COL_EDGE };
        if c == COL_FACE && label_ink(label, cx, cy, x, y) {
            c = COL_INK;
        }
        return c;
    }
    COL_BG
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PadButton {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
}

/// Touch hit test matching TinyDesk's Game Boy layout: the two circle touch
/// discs (diameter 111, nearest centre wins where they overlap) are checked
/// first, then the d-pad's 94-pixel disc split into axis quadrants around an
/// 8-pixel dead centre.
pub fn hit_test(x: i32, y: i32) -> Option<PadButton> {
    let circles = [(PAD_A_CX, PAD_A_CY, PadButton::A), (PAD_B_CX, PAD_B_CY, PadButton::B)];
    let mut best: Option<(i32, PadButton)> = None;
    for (cx, cy, button) in circles {
        let dx = x - cx;
        let dy = y - cy;
        let d2 = dx * dx + dy * dy;
        if d2 <= 55 * 55 && best.map_or(true, |(bd, _)| d2 < bd) {
            best = Some((d2, button));
        }
    }
    if let Some((_, button)) = best {
        return Some(button);
    }

    let dx = x - 118;
    let dy = y - 417;
    let d2 = dx * dx + dy * dy;
    if d2 > 94 * 94 || d2 < 8 * 8 {
        return None;
    }
    let adx = dx.abs();
    let ady = dy.abs();
    let vertical = if ady > adx { true } else if adx > ady { false } else { true };
    if vertical {
        Some(if dy < 0 { PadButton::Up } else { PadButton::Down })
    } else {
        Some(if dx < 0 { PadButton::Left } else { PadButton::Right })
    }
}

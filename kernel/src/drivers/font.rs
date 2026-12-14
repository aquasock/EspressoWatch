//! Codepoint to glyph, over every table the system carries.
//!
//! There is more than one table and no single one is complete. `font_lumen` holds
//! ASCII 32..126 from the Lumen typeface. `font_box` holds 41 box-drawing and
//! block glyphs at their real Unicode codepoints, because Lumen carries none of
//! U+2500-series at all -- so a caller that only consults Lumen turns every rule
//! and corner of a drawn frame into `?`, which is exactly what happened when the
//! console moved onto the framebuffer and grew its own lookup instead of reusing
//! this one. `font_symbol` holds the four arrow glyphs U+2190..U+2193, redrawn
//! because Lumen's own arrows collapse at this cell size.
//!
//! The tables obey opposite layout rules on purpose. Lumen's glyphs keep their
//! ink inside columns 1..5 and leave columns 0 and 6 as side bearing, so adjacent
//! letters do not touch. Every box glyph is full bleed -- rules reach column 0 and
//! column 6, verticals reach row 0 and row 9 -- so adjacent cells join into a
//! continuous line. Neither rule is wrong; they are wrong for each other's job.
//!
//! This module exists so that "which table does this codepoint come from" is
//! answered in one place. Two lookups that disagree is how a console renders text
//! correctly and frames as question marks.

use crate::drivers::font_lumen::{FONT, FONT_CELL_H, FONT_FIRST, FONT_LAST};

/// One glyph cell: `FONT_CELL_H` rows, bit 6 leftmost of the seven columns.
pub type Cell = [u8; FONT_CELL_H];

/// The `?` glyph, used for anything neither table carries.
#[inline]
pub fn missing() -> &'static Cell {
    &FONT[(b'?' - FONT_FIRST) as usize]
}

/// Resolves one codepoint to a glyph.
///
/// Lumen first, because it is a contiguous range and the common case is plain
/// text. The box and symbol tables are linear scans over a few dozen entries,
/// which is cheaper than a binary search at this size and only runs for
/// codepoints a text line rarely carries.
#[inline]
pub fn glyph(cp: u16) -> &'static Cell {
    if (FONT_FIRST as u16..=FONT_LAST as u16).contains(&cp) {
        return &FONT[(cp - FONT_FIRST as u16) as usize];
    }
    for (code, rows) in crate::drivers::font_box::BOX.iter() {
        if *code == cp {
            return rows;
        }
    }
    for (code, rows) in crate::drivers::font_symbol::SYMBOL.iter() {
        if *code == cp {
            return rows;
        }
    }
    missing()
}

/// Resolves one ASCII byte.
#[inline]
pub fn glyph_byte(ch: u8) -> &'static Cell {
    glyph(ch as u16)
}

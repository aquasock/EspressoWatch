//! Paints the Game Boy d-pad and A/B control cluster onto the lower glass.
//!
//! Called when the emulator enters `WLAN_EMU_MODE`, after the margin buttons
//! in that area have been blacked out, and superseded when margins are
//! repainted on leaving emulator mode. The geometry and pixel colours live in
//! `gamepad_geom`, which is host-testable.

use crate::drivers::{co5300, gamepad_geom, margins};

/// One sacrificial column and row precede the painted bounds so the CO5300's
/// dropped top-left pixels are black, leaving the cluster at its true
/// coordinates. Painted pixels run x 44..386 and y 342..496.
const X0: i32 = 43;
const Y0: i32 = 341;
const X1: i32 = 386;
const Y1: i32 = 496;

pub fn paint() -> Result<(), esp_hal::spi::Error> {
    if !co5300::is_ready() {
        return Ok(());
    }
    let off = co5300::PANEL_COL_OFFSET as i32;
    margins::paint_rect(
        (X0 + off) as u16,
        Y0 as u16,
        (X1 - X0 + 1) as u16,
        (Y1 - Y0 + 1) as u16,
        gamepad_geom::pixel,
    )
}

//! Minimal `crate::drivers` tree exposing the kernel font tables and the pure
//! gamepad geometry to the host harness.

#[path = "../../../kernel/src/drivers/font_lumen.rs"]
pub mod font_lumen;
#[path = "../../../kernel/src/drivers/font_box.rs"]
pub mod font_box;
#[path = "../../../kernel/src/drivers/font_symbol.rs"]
pub mod font_symbol;
#[path = "../../../kernel/src/drivers/font.rs"]
pub mod font;
#[path = "../../../kernel/src/drivers/gamepad_geom.rs"]
pub mod gamepad_geom;
#[path = "../../../kernel/src/drivers/touch_report.rs"]
pub mod touch_report;

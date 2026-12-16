//! The top status strip above the panel framebuffer: date at 1x, time at 2x,
//! and the `100%` battery label at 1x, in Lumen on black.
//!
//! Geometry and the white-on-black layout follow TinyDesk's
//! `ports/twatchultra/main/statusbar.c`: the strip occupies panel rows 1..43
//! above the framebuffer (row 0 is swallowed by the controller and row 44 is
//! the side columns' sacrificial row), the clock is scale 2, the date and
//! battery label scale 1, and all three share a baseline in one centred group.
//! TinyDesk used an 8x16 font; Lumen is 7x10 per cell, so the sizes come out a
//! little smaller and the group is 161 px wide rather than 184.
//!
//! Pushes happen only when the formatted minute (or clock-set state) changes,
//! at 1 Hz checks, following TinyDesk's statusbar task.

use core::sync::atomic::{AtomicU32, Ordering};

use crate::arch::xtensa::sync::Mutex;
use crate::drivers::co5300;
use crate::drivers::font;
use crate::drivers::font_lumen::{FONT_CELL_H, FONT_CELL_W};
use crate::drivers::status_strip_core::{self, StatusFields, StatusLayout};
use crate::prelude::*;

pub const STRIP_TOP: i32 = 1;
pub const STRIP_BOTTOM: i32 = 43;
/// Centre of the visible band at the top of the chamfered glass, matching
/// TinyDesk's SB_GLASS_CX.
pub const STRIP_CENTER_X: i32 = 200;

const FG: u16 = 0xFFFF;
const BG: u16 = 0x0000;

static LAST: Mutex<Option<StatusFields>> = Mutex::new(None);
static PUSHES: AtomicU32 = AtomicU32::new(0);
static FAILS: AtomicU32 = AtomicU32::new(0);

pub fn current_fields() -> (StatusFields, bool) {
    let set = crate::drivers::clock::is_set();
    let offset = crate::drivers::timezone::offset_secs();
    (status_strip_core::format(crate::drivers::clock::wall_secs(), set, offset), set)
}

pub fn layout_for(fields: &StatusFields) -> StatusLayout {
    status_strip_core::layout(
        FONT_CELL_W as i32,
        FONT_CELL_H as i32,
        STRIP_CENTER_X,
        STRIP_TOP,
        STRIP_BOTTOM,
        fields.date.len() as i32,
        fields.time.len() as i32,
        fields.battery.len() as i32,
    )
}

fn field_has_ink(rect: &status_strip_core::FieldRect, text: &[u8], x: i32, y: i32) -> bool {
    if x < rect.x || x >= rect.x + rect.w || y < rect.y || y >= rect.y + rect.h {
        return false;
    }
    let gx_all = (x - rect.x) / rect.scale;
    let gy = (y - rect.y) / rect.scale;
    let cell = (gx_all / FONT_CELL_W as i32) as usize;
    if cell >= text.len() {
        return false;
    }
    let gx = (gx_all % FONT_CELL_W as i32) as usize;
    let glyph = font::glyph(text[cell] as u16);
    glyph[gy as usize] & (0x40 >> gx) != 0
}

fn compose(fields: &StatusFields, layout: &StatusLayout, pad: bool) -> Vec<u8> {
    let w = (layout.x1 - layout.x0) as usize;
    let h = (layout.y1 - layout.y0) as usize;
    // One sacrificial column and row at the top-left, which the CO5300 swallows
    // for a new window; the real line starts at data cell (1, 1).
    let pw = w + if pad { 1 } else { 0 };
    let ph = h + if pad { 1 } else { 0 };
    let mut buf: Vec<u8> = Vec::new();
    if buf.try_reserve_exact(pw * ph * 2).is_err() {
        return buf;
    }
    buf.resize(pw * ph * 2, 0);
    for iy in 0..ph {
        for ix in 0..pw {
            let ink = if pad && (ix == 0 || iy == 0) {
                false
            } else {
                let x = layout.x0 + ix as i32 - if pad { 1 } else { 0 };
                let y = layout.y0 + iy as i32 - if pad { 1 } else { 0 };
                field_has_ink(&layout.date, &fields.date, x, y)
                    || field_has_ink(&layout.time, &fields.time, x, y)
                    || field_has_ink(&layout.battery, &fields.battery, x, y)
            };
            let c = if ink { FG } else { BG };
            let o = (iy * pw + ix) * 2;
            buf[o] = (c >> 8) as u8;
            buf[o + 1] = c as u8;
        }
    }
    buf
}

fn push_fields(fields: &StatusFields) -> Result<(), esp_hal::spi::Error> {
    let layout = layout_for(fields);
    let w = layout.x1 - layout.x0;
    let h = layout.y1 - layout.y0;
    let buf = compose(fields, &layout, true);
    if buf.is_empty() {
        return Ok(());
    }
    let ctrl_x = (layout.x0 + co5300::PANEL_COL_OFFSET as i32 - 1) as u16;
    let ctrl_y = (layout.y0 - 1) as u16;
    co5300::push_rect_ctrl(ctrl_x, ctrl_y, (w + 1) as u16, (h + 1) as u16, &buf)
}

/// Formats the current clock and paints the strip if the fields changed (or
/// when `force` is set). Returns true when a push was made and succeeded.
pub fn update(force: bool) -> bool {
    if !co5300::is_ready() {
        return false;
    }
    let (fields, _set) = current_fields();
    {
        let last = LAST.lock();
        if !force && *last == Some(fields) {
            return false;
        }
    }
    match push_fields(&fields) {
        Ok(()) => {
            *LAST.lock() = Some(fields);
            PUSHES.fetch_add(1, Ordering::Relaxed);
            true
        }
        Err(_) => {
            FAILS.fetch_add(1, Ordering::Relaxed);
            false
        }
    }
}

/// Initial boot paint, called after the panel and margins are up.
pub fn paint() -> bool {
    update(true)
}

/// 1 Hz updater: repaints only when the displayed minute or clock state changes.
pub fn task(_arg: usize) {
    loop {
        if !crate::drivers::wifi::emu_mode() {
            let _ = update(false);
        }
        crate::scheduler::sleep_ms(1000);
    }
}

pub fn render() -> String {
    let (fields, set) = current_fields();
    let layout = layout_for(&fields);
    alloc::format!(
        "statusbar_date: {}\nstatusbar_time: {}\nstatusbar_battery: {}\nstatusbar_clock_set: {}\nstatusbar_timezone: {}\nstatusbar_utc_offset: {}\nstatusbar_x0: {}\nstatusbar_x1: {}\nstatusbar_y0: {}\nstatusbar_y1: {}\nstatusbar_pushes: {}\nstatusbar_fails: {}\n",
        fields.date_str(),
        fields.time_str(),
        fields.battery_str(),
        set,
        crate::drivers::timezone::zone_name(),
        crate::drivers::timezone::offset_secs(),
        layout.x0,
        layout.x1,
        layout.y0,
        layout.y1,
        PUSHES.load(Ordering::Relaxed),
        FAILS.load(Ordering::Relaxed),
    )
}

//! Pure text formatting and layout for the top status strip.
//!
//! Kept free of driver dependencies so the kernel's own date/time formatting
//! and layout arithmetic can be compiled and tested on the host.

/// Date text, without the year, matching TinyDesk's status bar: `DD-MM`.
/// The placeholder when the clock is not set is TinyDesk's `--/--`.
pub const DATE_LEN: usize = 5;
/// 24-hour clock text at scale 2: `HH:MM`; placeholder `--:--`.
pub const TIME_LEN: usize = 5;
/// Static battery label, as TinyDesk's statusbar shows.
pub const BATTERY_LEN: usize = 4;
pub const BATTERY: [u8; BATTERY_LEN] = *b"100%";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StatusFields {
    pub date: [u8; DATE_LEN],
    pub time: [u8; TIME_LEN],
    pub battery: [u8; BATTERY_LEN],
}

impl StatusFields {
    pub fn date_str(&self) -> &str {
        core::str::from_utf8(&self.date).unwrap_or("--/--")
    }
    pub fn time_str(&self) -> &str {
        core::str::from_utf8(&self.time).unwrap_or("--:--")
    }
    pub fn battery_str(&self) -> &str {
        core::str::from_utf8(&self.battery).unwrap_or("100%")
    }
}

/// Howard Hinnant's civil-from-days: days since 1970-01-01 to year, month, day.
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + if m <= 2 { 1 } else { 0 }, m as u32, d as u32)
}

fn put2(dst: &mut [u8], at: usize, v: u32) {
    dst[at] = b'0' + ((v / 10) % 10) as u8;
    dst[at + 1] = b'0' + (v % 10) as u8;
}

/// Builds the three fields from unix seconds, whether the clock is plausible,
/// and the local UTC offset in seconds. Unset uses TinyDesk's placeholders and
/// the battery is always `100%` (the label TinyDesk's strip carries).
pub fn format(unix_secs: u64, set: bool, offset_secs: i32) -> StatusFields {
    let mut f = StatusFields {
        date: *b"--/--",
        time: *b"--:--",
        battery: BATTERY,
    };
    if !set {
        return f;
    }

    let local = (unix_secs as i64 + offset_secs as i64).max(0) as u64;
    let days = (local / 86_400) as i64;
    let rem = local % 86_400;
    let (_year, month, day) = civil_from_days(days);
    let hour = (rem / 3600) as u32;
    let minute = ((rem % 3600) / 60) as u32;

    // TinyDesk's default date format is DD-MM (year removed).
    put2(&mut f.date, 0, day);
    f.date[2] = b'-';
    put2(&mut f.date, 3, month);

    put2(&mut f.time, 0, hour);
    f.time[2] = b':';
    put2(&mut f.time, 3, minute);
    f
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FieldRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub scale: i32,
}

/// Layout of the three fields, all sharing the same bottom edge (baseline).
///
/// `x0..x1` and `y0..y1` are the full line's half-open pixel bounds. `center_x`
/// is the strip's design centre, 200 in the visible band at the top of the
/// chamfered glass (TinyDesk's `SB_GLASS_CX`); the fields are laid out as one
/// centred group with one scale-2 character cell between them.
pub struct StatusLayout {
    pub date: FieldRect,
    pub time: FieldRect,
    pub battery: FieldRect,
    pub x0: i32,
    pub x1: i32,
    pub y0: i32,
    pub y1: i32,
}

pub fn layout(
    cell_w: i32,
    cell_h: i32,
    center_x: i32,
    strip_top: i32,
    strip_bottom: i32,
    date_len: i32,
    time_len: i32,
    battery_len: i32,
) -> StatusLayout {
    let small_scale = 1;
    let time_scale = 2;
    let time_w = time_len * cell_w * time_scale;
    let time_h = cell_h * time_scale;
    let small_h = cell_h * small_scale;
    let gap = cell_w * time_scale;

    let band_h = strip_bottom - strip_top + 1;
    let top = strip_top + (band_h - time_h) / 2;
    let small_y = top + time_h - small_h;

    let date_w = date_len * cell_w * small_scale;
    let battery_w = battery_len * cell_w * small_scale;
    // The 2x clock is centred on the strip; the 1x date hangs to its left and
    // the 1x battery label to its right, each one scale-2 cell away.
    let time_x = center_x - time_w / 2;
    let date_x = time_x - gap - date_w;
    let battery_x = time_x + time_w + gap;
    let x0 = date_x;
    let x1 = battery_x + battery_w;

    StatusLayout {
        date: FieldRect { x: date_x, y: small_y, w: date_w, h: small_h, scale: small_scale },
        time: FieldRect { x: time_x, y: top, w: time_w, h: time_h, scale: time_scale },
        battery: FieldRect { x: battery_x, y: small_y, w: battery_w, h: small_h, scale: small_scale },
        x0,
        x1,
        y0: top,
        y1: top + time_h,
    }
}

//! Host harness for the kernel's pure status-strip formatting and layout.
//! Built and run by `tools/tests/status_strip_tests.py`.

#[path = "../../../kernel/src/drivers/status_strip_core.rs"]
mod status_strip_core;

use status_strip_core::*;

fn case_unset() {
    let f = format(0, false);
    assert_eq!(f.date_str(), "--/--");
    assert_eq!(f.time_str(), "--:--");
    assert_eq!(f.battery_str(), "100%");
}

fn case_known_time() {
    // 2026-12-15T16:45:00Z, the timestamp from the bench session.
    let f = format(1_797_353_100, true);
    assert_eq!(f.date_str(), "15-12");
    assert_eq!(f.time_str(), "16:45");
    assert_eq!(f.battery_str(), "100%");
}

fn case_leap_day_and_midnight() {
    // 2024-02-29T00:00:00Z, leap day must be 29-02 and 00:00.
    let f = format(1_709_164_800, true);
    assert_eq!(f.date_str(), "29-02");
    assert_eq!(f.time_str(), "00:00");
    // 2000-01-01T00:00:00Z, century leap-year boundary.
    let f = format(946_684_800, true);
    assert_eq!(f.date_str(), "01-01");
    assert_eq!(f.time_str(), "00:00");
}

fn case_layout() {
    let f = format(1_797_353_100, true);
    let l = layout(7, 10, 200, 1, 43, f.date.len() as i32, f.time.len() as i32, f.battery.len() as i32);
    // Lumen 7x10: time 5 cells at 2x = 70x20; date/battery 5/4 cells at 1x = 35/28.
    assert_eq!(l.time.w, 70);
    assert_eq!(l.time.h, 20);
    assert_eq!(l.date.w, 35);
    assert_eq!(l.date.h, 10);
    assert_eq!(l.battery.w, 28);
    assert_eq!(l.battery.h, 10);
    // Clock is the 2x field, date is to its left, 100% to its right.
    assert!(l.date.x + l.date.w < l.time.x);
    assert!(l.time.x + l.time.w < l.battery.x);
    // Gaps are one scale-2 cell = 14.
    assert_eq!(l.time.x - (l.date.x + l.date.w), 14);
    assert_eq!(l.battery.x - (l.time.x + l.time.w), 14);
    // The 2x time is centred exactly on the design centre.
    assert_eq!(l.time.x + l.time.w / 2, 200);
    // Same baseline: the 1x fields end where the 2x clock ends.
    assert_eq!(l.date.y + l.date.h, l.time.y + l.time.h);
    assert_eq!(l.battery.y + l.battery.h, l.time.y + l.time.h);
    // Vertical fit in rows 1..43.
    assert!(l.y0 >= 1 && l.y1 <= 44);
    // Fits inside the chamfered visible span at its top ink row (x+y=80, (410-x)+y=90).
    assert!(l.x0 >= 80 - l.y0);
    assert!(410 - l.x1 >= 90 - l.y0);
}

fn case_month_rollover() {
    // 2025-01-01T00:10:00Z: date rolls to 01-01 even though the epoch month is Dec.
    let f = format(1_735_690_200, true);
    assert_eq!(f.date_str(), "01-01");
    assert_eq!(f.time_str(), "00:10");
}

fn main() {
    let name = std::env::args().nth(1).expect("case name");
    match name.as_str() {
        "unset" => case_unset(),
        "known_time" => case_known_time(),
        "leap_day_and_midnight" => case_leap_day_and_midnight(),
        "layout" => case_layout(),
        "month_rollover" => case_month_rollover(),
        other => panic!("unknown case {other}"),
    }
}

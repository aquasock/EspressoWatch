//! Host harness for the kernel's pure tearing-effect timing rules.
//! Built and run by `tools/tests/panel_sync_tests.py`.

#[path = "../../../kernel/src/drivers/panel_sync_core.rs"]
mod panel_sync_core;

use panel_sync_core::*;

fn timing_60hz() -> TeTiming {
    // A 60 Hz frame with a 451 us vertical porch, as measured on the watch.
    TeTiming { period_us: 16_633, high_us: 451 }
}

fn case_classify_60hz() {
    // A 60 Hz refresh is 16,667 us per frame; the CO5300 holds TE high for
    // part of that, well under a full period.
    assert_eq!(
        classify(16_667, 1_000),
        Some(TeTiming { period_us: 16_667, high_us: 1_000 })
    );
    assert!(classify(PERIOD_MIN_US, PERIOD_MIN_US - 1).is_some());
    assert!(classify(PERIOD_MAX_US, 1).is_some());
}

fn case_classify_rejects() {
    assert_eq!(classify(0, 0), None);
    assert_eq!(classify(PERIOD_MIN_US - 1, 100), None);
    assert_eq!(classify(PERIOD_MAX_US + 1, 100), None);
    assert_eq!(classify(16_667, 0), None);
    assert_eq!(classify(16_667, 16_667), None);
    assert_eq!(classify(16_667, 16_668), None);
}

fn case_write_budget() {
    // 320x288 RGB565 is 184,320 bytes; 4,608 us of wire time plus overhead.
    assert_eq!(write_budget_us(320, 288), 5_208);
    assert!(write_budget_us(320, 288) < 6_000);
}

fn case_windows_gb() {
    let t = timing_60hz();
    // The Game Boy image sits at panel rows 45..333.
    let w = windows(t, ORIGIN_Y, 288, write_budget_us(320, 288));
    // Emerging from the porch, the beam reaches row 45 at
    // 451 + 45 * ceil(16182/502) = 1,936 us; with margin the window ends
    // well before that.
    assert_eq!(w.w1_end, 1_686);
    assert!(w.second_valid());
    // The beam leaves row 333 at 451 + 333*33 = 11,440 us, plus the 250 us
    // margin; the latest start that can finish before the beam returns to row
    // 45 next frame is 16,633 + 1,936 - 5,208 - 250 = 13,111 us.
    assert_eq!(w.w2_start, 11_690);
    assert_eq!(w.w2_end, 13_111);
    assert!(w.allows(0));
    assert!(w.allows(w.w1_end));
    assert!(!w.allows(w.w1_end + 1));
    assert!(w.allows(w.w2_start));
    assert!(w.allows(w.w2_end));
    assert!(!w.allows(w.w2_end + 1));
    assert!(w.w1_end < w.w2_start);
}

fn case_windows_full_fb() {
    let t = timing_60hz();
    // A full 320x400 framebuffer band leaves no second window: the beam is
    // inside the rectangle almost the whole frame.
    let w = windows(t, ORIGIN_Y, 400, write_budget_us(320, 400));
    assert!(!w.second_valid());
    assert!(w.allows(0));
    assert!(!w.allows(w.w1_end + 1));
    assert!(w.w2_end < w.w2_start);
}

fn main() {
    let name = std::env::args().nth(1).expect("case name");
    match name.as_str() {
        "classify_60hz" => case_classify_60hz(),
        "classify_rejects" => case_classify_rejects(),
        "write_budget" => case_write_budget(),
        "windows_gb" => case_windows_gb(),
        "windows_full_fb" => case_windows_full_fb(),
        other => panic!("unknown case {other}"),
    }
}

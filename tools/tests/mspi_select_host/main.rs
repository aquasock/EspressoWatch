//! Host harness for the 120 MHz sampling-point selection in the vendored
//! esp-hal. Built and run by `tools/tests/mspi_select_tests.py`.

#[path = "../../../vendor/esp-hal/src/soc/esp32s3/mspi_select.rs"]
mod mspi_select;

use mspi_select::*;

fn case_middle_of_run() {
    assert_eq!(pick(0b0000_0000_0111), Some(1));
    assert_eq!(pick(0b0000_0011_1000), Some(4));
    assert_eq!(pick(0b0000_0111_1000), Some(4));
    // Runs that end at the last candidate.
    assert_eq!(pick(0b1110_0000_0000), Some(10));
    assert_eq!(pick(0b1111_0000_0000), Some(9));
}

fn case_longest_run_wins() {
    assert_eq!(pick(0b0011_1000_0011), Some(8));
    assert_eq!(pick(0b0111_0111_1000), Some(4));
}

fn case_unclear_is_refused() {
    assert_eq!(pick(0), None);
    assert_eq!(pick(0b0000_0001_0000), None);
    assert_eq!(pick(0b0000_0001_1000), None);
    assert_eq!(pick(0b0101_0101_0101), None);
    assert_eq!(pick(0b0000_0001_1111), None);
    assert_eq!(pick(0b1111_1111_1111), None);
}

fn case_choice_has_margin_both_sides() {
    for passed in 0..1u32 << CANDIDATES {
        if let Some(i) = pick(passed) {
            assert!(i >= 1 && i + 1 < CANDIDATES, "{passed:#b} {i}");
            assert_eq!((passed >> (i - 1)) & 0b111, 0b111, "{passed:#b} {i}");
        }
    }
}

/// The table is ordered by sampling time, so four candidates on is the
/// same delay one cycle later.
fn case_table_is_ordered() {
    assert_eq!(TABLE.len(), CANDIDATES);
    for i in 4..CANDIDATES {
        let (a, b) = (TABLE[i - 4], TABLE[i]);
        let same = a[0] == b[0] && a[1] == b[1] && a[2] + 1 == b[2];
        assert!(same, "{i}: {a:?} {b:?}");
    }
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("middle_of_run") => case_middle_of_run(),
        Some("longest_run_wins") => case_longest_run_wins(),
        Some("unclear_is_refused") => case_unclear_is_refused(),
        Some("choice_has_margin_both_sides") => case_choice_has_margin_both_sides(),
        Some("table_is_ordered") => case_table_is_ordered(),
        other => panic!("unknown case {other:?}"),
    }
}

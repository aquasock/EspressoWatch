//! EspressoWatch patch: choosing a sampling point from a 120 MHz sweep.
//!
//! No dependencies, so `tools/tests/mspi_select_tests.py` compiles this file
//! on the host. It runs while the flash bus is being retimed: everything here
//! must stay in internal RAM, hence the section on the table, the forced
//! inlining, and a bit mask instead of an array of results.

/// Number of candidate sampling points.
pub const CANDIDATES: usize = 12;

/// `[din_mode, din_num, extra_dummy]` from the earliest sampling point to the
/// latest, for a 120 MHz core clock and a 120 MHz single-rate module clock.
/// ESP-IDF v5.3.1, `mspi_timing_tuning_configs.h`; flash and PSRAM share it.
#[link_section = ".data"]
pub static TABLE: [[u8; 3]; CANDIDATES] = [
    [2, 0, 1],
    [0, 0, 0],
    [2, 2, 2],
    [1, 0, 1],
    [2, 0, 2],
    [0, 0, 1],
    [2, 2, 3],
    [1, 0, 2],
    [2, 0, 3],
    [0, 0, 2],
    [2, 2, 4],
    [1, 0, 3],
];

/// The middle of the longest run of passing candidates, where bit `i` of
/// `passed` is candidate `i`.
///
/// `None` unless that run is three or four long, which is ESP-IDF's rule:
/// shorter leaves no margin, and longer means the test could not tell good
/// sampling points from bad ones. ESP-IDF then guesses a default; the caller
/// here stays at 80 MHz instead.
#[inline(always)]
pub fn pick(passed: u32) -> Option<usize> {
    let mut best_len = 0;
    let mut best_end = 0;
    let mut len = 0;
    let mut i = 0;
    while i < CANDIDATES {
        if passed & (1 << i) != 0 {
            len += 1;
            if len > best_len {
                best_len = len;
                best_end = i;
            }
        } else {
            len = 0;
        }
        i += 1;
    }
    if best_len == 3 || best_len == 4 {
        Some(best_end - best_len / 2)
    } else {
        None
    }
}

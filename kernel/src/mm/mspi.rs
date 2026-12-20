//! Checks on the flash and PSRAM bus, which runs at 120 MHz with a read delay
//! measured at boot by the vendored esp-hal.
//!
//! The measurement goes through the command controller. What the system depends
//! on is the path through the caches, so that is what these checks read. The
//! boot check can still go back to 80 MHz; later ones only count.

use core::sync::atomic::{AtomicU32, Ordering};

use esp_println::println;

/// Eight times the data cache, so nearly every word is written out and read in.
const PSRAM_WORDS: usize = 256 * 1024 / 4;
/// Start of the memory-mapped flash data, and twice the data cache of it.
const FLASH_BASE: *const u32 = 0x3C00_0020 as *const u32;
const FLASH_WORDS: usize = 64 * 1024 / 4;

static FLASH_SUM: AtomicU32 = AtomicU32::new(0);
static PASSES: AtomicU32 = AtomicU32::new(0);
static PSRAM_ERRORS: AtomicU32 = AtomicU32::new(0);
static FLASH_ERRORS: AtomicU32 = AtomicU32::new(0);

fn flash_sum() -> u32 {
    let mut sum = 0u32;
    for i in 0..FLASH_WORDS {
        let word = unsafe { FLASH_BASE.add(i).read_volatile() };
        sum = sum.rotate_left(5).wrapping_add(word);
    }
    sum
}

/// Writes and reads back `PSRAM_WORDS` at `base`; returns the wrong words.
///
/// # Safety
/// `base` must be that much writable, otherwise unused memory.
unsafe fn psram_errors(base: *mut u32, seed: u32) -> u32 {
    let value = |i: usize| match i & 3 {
        0 => 0xa5ff_005a,
        1 => 0x5a00_ffa5,
        _ => (i as u32 ^ seed).wrapping_mul(0x9E37_79B1),
    };
    for i in 0..PSRAM_WORDS {
        base.add(i).write_volatile(value(i));
    }
    (0..PSRAM_WORDS)
        .filter(|&i| base.add(i).read_volatile() != value(i))
        .count() as u32
}

/// Checks both chips before anything uses the PSRAM, and gives up 120 MHz if
/// either returns wrong data. Call once, on the only running core.
pub fn check_at_boot(psram_base: *mut u8, psram_len: usize) {
    let report = esp_hal::psram::timing_report();
    let good = esp_hal::psram::with_flash_command_timing(flash_sum);
    FLASH_SUM.store(good, Ordering::Relaxed);
    if report.fast {
        let half = psram_len / 2 & !0xFFFF;
        let bad = unsafe {
            psram_errors(psram_base as *mut u32, 1)
                + psram_errors(psram_base.add(half) as *mut u32, 2)
        };
        let flash_bad = flash_sum() != good;
        if bad != 0 || flash_bad {
            esp_hal::psram::abandon_fast_timing();
            println!(
                "[mspi] warning: 120 MHz check failed (PSRAM {} bad words, flash {})",
                bad,
                if flash_bad { "bad" } else { "ok" }
            );
        }
    }
    println!("{}", Status);
}

/// Checks both chips while the system runs and counts what it finds.
pub fn check_now() {
    let layout = core::alloc::Layout::from_size_align(PSRAM_WORDS * 4, 32).unwrap();
    let buf = unsafe {
        esp_alloc::HEAP.alloc_caps(esp_alloc::MemoryCapability::External.into(), layout)
    };
    if buf.is_null() {
        return;
    }
    let pass = PASSES.fetch_add(1, Ordering::Relaxed);
    let bad = unsafe { psram_errors(buf as *mut u32, pass) };
    unsafe { alloc::alloc::dealloc(buf, layout) };
    PSRAM_ERRORS.fetch_add(bad, Ordering::Relaxed);
    if flash_sum() != FLASH_SUM.load(Ordering::Relaxed) {
        FLASH_ERRORS.fetch_add(1, Ordering::Relaxed);
    }
}

/// The text of `/proc/mspi`, without the final newline. Formats without
/// allocating, because the boot check runs before there is a heap.
pub struct Status;

impl core::fmt::Display for Status {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let r = esp_hal::psram::timing_report();
        write!(
            f,
            "[mspi] flash and PSRAM at {} MHz; flash passed {:#05x} using {}, PSRAM passed {:#05x} using {}\n\
             [mspi] checks {}, psram_errors {}, flash_errors {}",
            if r.fast { 120 } else { 80 },
            r.flash_passed,
            r.flash_choice,
            r.psram_passed,
            r.psram_choice,
            PASSES.load(Ordering::Relaxed),
            PSRAM_ERRORS.load(Ordering::Relaxed),
            FLASH_ERRORS.load(Ordering::Relaxed),
        )
    }
}

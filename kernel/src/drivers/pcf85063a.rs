//! The PCF85063A real-time clock at I2C `0x51`, and the lowest tier of the
//! clock ladder.
//!
//! ## What this part is
//!
//! A separate NXP chip from the AXP2101 PMU, powered from VBACKUP, holding UTC
//! in BCD. It is present on this board and was already counting before anything
//! in this tree touched it. The register map and the pin assignment come from
//! Escapement's `probes/rtc-probe/main/probe.c` and its device-tree patch, which
//! were measured on this watch rather than taken from a datasheet:
//!
//! ```text
//!   0x00 Control_1   bit5 STOP (1 = divider held, clock not advancing)
//!                    bit7 TEST (must be 0 on a healthy part)
//!   0x01 Control_2
//!   0x04 Seconds     bits 7 = OS, the oscillator-stopped flag
//!   0x05 Minutes
//!   0x06 Hours
//!   0x07 Days
//!   0x08 Weekdays    0 = Sunday
//!   0x09 Months
//!   0x0a Years       offset from 2000
//! ```
//!
//! The first read on this watch, through the debug console, returned
//! `54 06 06 14 01 12 26` at `0x04` with `Control_1 = 0x00`, which decodes to
//! 2026-12-14 06:06:54 UTC against a system clock reading 06:08:47. So the chip
//! runs, holds the right date, and lags by about two minutes.
//!
//! ## Why it is the lowest tier
//!
//! A watch crystal is good to tens of seconds a month and this one is only read
//! to a whole second, so it cannot compete with a network or a satellite. It is
//! worth having anyway: it is the only source that works with no Wi-Fi, no sky
//! view and no user, which is exactly the state this watch is in when it boots
//! on a table. The clock ladder in `drivers::clock` decides what it displaces;
//! this module only reads the chip, offers what it found, and writes the clock
//! back once something better has set it.
//!
//! ## Why the write-back exists
//!
//! Escapement's `S01hwclock` records the reason: seeding the kernel from the
//! chip at boot is only half the mechanism. Without the other direction, the
//! chip keeps whatever it held the last time it was set, so the error returns on
//! the next boot. Its guard is kept here too -- a chip that reads as 1970 is not
//! written, because overwriting good time with a wrong value makes the next boot
//! worse than this one.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::arch::xtensa::sync::Mutex;
use crate::drivers::clock;
use crate::prelude::*;

const ADDR: u8 = 0x51;

const REG_CTRL1: u8 = 0x00;
const REG_SECONDS: u8 = 0x04;
/// Seconds through years inclusive: seven registers, one contiguous read.
const TIME_LEN: usize = 7;

const CTRL1_STOP: u8 = 1 << 5;
const CTRL1_TEST: u8 = 1 << 7;
/// Oscillator-stopped flag in the seconds register.
const SEC_OS: u8 = 1 << 7;

/// Plausibility window for the chip's year. Below 2020 the value is a default
/// the chip came back with, not a time anybody set; above 2100 is not a watch.
const MIN_YEAR: i32 = 2020;
const MAX_YEAR: i32 = 2100;

/// How often `service` may write the clock back, in up-time milliseconds.
///
/// The write is a handful of bytes on a shared bus, so this is about not
/// chattering on the bus and not about wear: a PCF85063A register write is not
/// a flash erase.
const SYNC_PERIOD_MS: u32 = 60_000;

/// Readings taken, refused, and written back, so a silent chip is visible.
static READS: AtomicU32 = AtomicU32::new(0);
static BAD: AtomicU32 = AtomicU32::new(0);
static WRITES: AtomicU32 = AtomicU32::new(0);
static LAST_UNIX: AtomicU32 = AtomicU32::new(0);
static LAST_READ_MS: AtomicU32 = AtomicU32::new(0);
static LAST_WRITE_MS: AtomicU32 = AtomicU32::new(0);
/// The last reading offered to the clock, so a repeated second is not re-offered.
static LAST_SUBMITTED: Mutex<Option<u64>> = Mutex::new(None);
static SEEDED: AtomicBool = AtomicBool::new(false);
/// Set once a read has succeeded. Kept as a flag rather than probing from
/// `render`, because a `/proc` read must not put I2C traffic on the bus or race
/// whatever else is using it -- the rule `gps::render` records after its own
/// version of that mistake.
static PRESENT: AtomicBool = AtomicBool::new(false);

fn now_ms() -> u32 {
    (crate::arch::xtensa::timer::uptime_ms() & 0xFFFF_FFFF) as u32
}

fn bcd_to_bin(v: u8) -> u8 {
    (v >> 4) * 10 + (v & 0x0F)
}

fn bin_to_bcd(v: u8) -> u8 {
    ((v / 10) << 4) | (v % 10)
}

/// Days since 1970-01-01 to a civil date, Howard Hinnant's `civil_from_days`.
/// Exact for every Gregorian date, and the inverse of what `gps::to_unix` does.
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((y + if m <= 2 { 1 } else { 0 }) as i32, m, d)
}

/// Reads the chip and returns the instant it holds, in unix seconds.
///
/// Returns `None` when the bus does not answer, when the part reports itself
/// stopped (`STOP` or `OS`), or when the fields do not form a plausible date --
/// all of which are conditions the caller must not act on.
pub fn read_unix() -> Option<u64> {
    if !crate::drivers::i2c::is_ready() {
        return None;
    }

    // Control_1 first: a stopped divider means every field below is frozen and
    // the reading is whatever the part was holding when it lost power.
    let mut ctrl = [0u8; 1];
    if crate::drivers::i2c::write_read(ADDR, &[REG_CTRL1], &mut ctrl).is_err() {
        BAD.fetch_add(1, Ordering::Relaxed);
        return None;
    }
    if ctrl[0] & CTRL1_TEST != 0 || ctrl[0] & CTRL1_STOP != 0 {
        BAD.fetch_add(1, Ordering::Relaxed);
        return None;
    }

    let mut t = [0u8; TIME_LEN];
    if crate::drivers::i2c::write_read(ADDR, &[REG_SECONDS], &mut t).is_err() {
        BAD.fetch_add(1, Ordering::Relaxed);
        return None;
    }
    READS.fetch_add(1, Ordering::Relaxed);

    if t[0] & SEC_OS != 0 {
        // The oscillator stopped at some point and the value is suspect.
        BAD.fetch_add(1, Ordering::Relaxed);
        return None;
    }

    let sec = bcd_to_bin(t[0] & 0x7F) as u32;
    let min = bcd_to_bin(t[1] & 0x7F) as u32;
    let hour = bcd_to_bin(t[2] & 0x3F) as u32;
    let day = bcd_to_bin(t[3] & 0x3F) as u32;
    let month = bcd_to_bin(t[5] & 0x1F) as u32;
    let year = 2000 + bcd_to_bin(t[6]) as i32;

    if !(MIN_YEAR..=MAX_YEAR).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || min > 59
        || sec > 59
    {
        BAD.fetch_add(1, Ordering::Relaxed);
        return None;
    }

    // Reuse the same civil-to-days arithmetic the NMEA parser uses, by going
    // through the same function rather than keeping a second implementation.
    let date = alloc::format!("{:02}{:02}{:02}", day, month, year % 100);
    let time = alloc::format!("{:02}{:02}{:02}", hour, min, sec);
    let unix = crate::drivers::gps::to_unix(&date, &time)?;

    LAST_UNIX.store(unix as u32, Ordering::Relaxed);
    LAST_READ_MS.store(now_ms(), Ordering::Relaxed);
    PRESENT.store(true, Ordering::Release);
    Some(unix)
}

/// Writes `unix_secs` into the chip, keeping the control registers as they are.
///
/// The chip holds UTC, so no timezone conversion happens here or anywhere else
/// in this path. A value outside the plausibility window is refused rather than
/// written: overwriting good time with a 1970 clock is worse than leaving the
/// chip alone.
pub fn write_unix(unix_secs: u64) -> KResult<()> {
    if unix_secs < clock::MIN_PLAUSIBLE_SECS {
        return Err(KError::InvalidArgument);
    }
    let days = (unix_secs / 86_400) as i64;
    let rem = unix_secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    if !(MIN_YEAR..=MAX_YEAR).contains(&year) {
        return Err(KError::InvalidArgument);
    }
    let hour = (rem / 3600) as u32;
    let min = ((rem % 3600) / 60) as u32;
    let sec = (rem % 60) as u32;
    // 1970-01-01 was a Thursday; the part counts 0 = Sunday.
    let wday = ((days + 4).rem_euclid(7)) as u32;

    let buf = [
        REG_SECONDS,
        bin_to_bcd(sec as u8),
        bin_to_bcd(min as u8),
        bin_to_bcd(hour as u8),
        bin_to_bcd(day as u8),
        bin_to_bcd(wday as u8),
        bin_to_bcd(month as u8),
        bin_to_bcd((year - 2000) as u8),
    ];
    crate::drivers::i2c::write(ADDR, &buf)?;
    WRITES.fetch_add(1, Ordering::Relaxed);
    LAST_WRITE_MS.store(now_ms(), Ordering::Relaxed);
    Ok(())
}

/// Reads the chip, offers what it found to the clock ladder, and reports what
/// the ladder did with it.
///
/// Safe to call often: a reading for a second already offered is dropped, the
/// same rule `gps::submit_time` uses, because re-offering the same instant only
/// restarts the slew against a moving target.
pub fn submit() -> Option<clock::Source> {
    let unix = read_unix()?;
    {
        let mut last = LAST_SUBMITTED.lock();
        if *last == Some(unix) {
            return None;
        }
        *last = Some(unix);
    }
    match clock::submit(clock::Source::Rtc, unix) {
        Ok(()) => Some(clock::Source::Rtc),
        Err(_) => None,
    }
}

/// Seeds the clock from the chip once, at boot, before anything needs the time.
///
/// This is what makes a watch on a table know the date: no Wi-Fi, no fix, no
/// user. The ladder will replace it as soon as a better source speaks.
pub fn seed_clock() -> bool {
    if SEEDED.swap(true, Ordering::AcqRel) {
        return false;
    }
    match submit() {
        Some(_) => {
            esp_println::println!(
                "[rtc] seeded the clock from the PCF85063A at uptime {} ms",
                now_ms()
            );
            true
        }
        None => {
            esp_println::println!("[rtc] no usable time in the PCF85063A at boot");
            false
        }
    }
}

/// Periodic maintenance: once a minute, if a source better than this one owns
/// the clock, push the clock's value into the chip.
///
/// Called from the heartbeat. The comparison is against the clock rather than
/// against a remembered value, so a clock corrected by NTP, a fix or the
/// operator is persisted at the next pass whichever of them did it.
pub fn service() {
    let now = now_ms();
    let last = LAST_WRITE_MS.load(Ordering::Relaxed);
    if last != 0 && now.wrapping_sub(last) < SYNC_PERIOD_MS {
        return;
    }
    if !clock::is_set() || clock::source().rank() <= clock::Source::Rtc.rank() {
        return;
    }
    let target = clock::wall_secs();
    // A chip already holding this second needs no write, and the read is cheap.
    if let Some(have) = read_unix() {
        if have.abs_diff(target) <= 1 {
            return;
        }
    }
    match write_unix(target) {
        Ok(()) => esp_println::println!(
            "[rtc] wrote {} (unix) back to the PCF85063A from {}",
            target,
            clock::source().name()
        ),
        Err(e) => esp_println::println!("[rtc] could not write the clock back: {:?}", e),
    }
}

/// State for `/proc/net/rns`, next to the clock block it feeds.
pub fn render() -> String {
    let now = now_ms();
    let last_read = LAST_READ_MS.load(Ordering::Relaxed);
    let last_write = LAST_WRITE_MS.load(Ordering::Relaxed);
    alloc::format!(
        "rtc_present: {}\nrtc_time: {}\nrtc_reads: {}\nrtc_bad: {}\nrtc_writes: {}\nrtc_read_age: {}s\nrtc_write_age: {}s\n",
        if crate::drivers::i2c::is_ready() && PRESENT.load(Ordering::Acquire) { "yes" } else { "no" },
        LAST_UNIX.load(Ordering::Relaxed),
        READS.load(Ordering::Relaxed),
        BAD.load(Ordering::Relaxed),
        WRITES.load(Ordering::Relaxed),
        if last_read == 0 { 0 } else { now.wrapping_sub(last_read) / 1000 },
        if last_write == 0 { 0 } else { now.wrapping_sub(last_write) / 1000 },
    )
}

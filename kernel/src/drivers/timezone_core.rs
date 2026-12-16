//! Fixed-offset timezone names for the kernel's small built-in table.
//!
//! The watch has no zoneinfo database, so `/etc/timezone` is resolved through
//! this table rather than through TZif files. The names match what
//! `/bin/timedatectl` knows and writes, with `America/Phoenix` as the default
//! for this board. Unknown names resolve to UTC (offset zero), matching
//! timedatectl's own fallback.

/// The zone seeded into `/etc/timezone` on a fresh filesystem.
pub const DEFAULT_ZONE: &str = "America/Phoenix";

/// UTC offset in seconds for a zone name, or `None` if the name is not in the
/// built-in table. Surrounding whitespace (a trailing newline from the file) is
/// ignored.
pub fn offset_secs(zone: &str) -> Option<i32> {
    match zone.trim() {
        "UTC" | "Etc/UTC" | "GMT" => Some(0),
        "America/Caracas" | "America/La_Paz" | "America/Santiago" | "UTC-4" => Some(-4 * 3600),
        "America/New_York" | "America/Bogota" | "America/Lima" | "UTC-5" => Some(-5 * 3600),
        "America/Mexico_City" | "America/Chicago" | "UTC-6" => Some(-6 * 3600),
        "America/Phoenix" | "US/Arizona" | "MST" | "UTC-7" => Some(-7 * 3600),
        "America/Argentina/Buenos_Aires" | "America/Sao_Paulo" | "UTC-3" => Some(-3 * 3600),
        "Europe/Madrid" | "Europe/Paris" | "Europe/Berlin" | "UTC+1" => Some(3600),
        "Asia/Tokyo" | "UTC+9" => Some(9 * 3600),
        _ => None,
    }
}

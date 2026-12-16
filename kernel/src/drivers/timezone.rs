//! Applies `/etc/timezone` to the kernel's local-time readers.
//!
//! Wall time in `drivers::clock` is UTC everywhere (the RTC, GNSS and SNTP
//! sources are all UTC, and syscall time must stay UTC). The status strip is a
//! display, so it asks this module for the configured zone's offset instead of
//! formatting raw UTC.
//!
//! The zone name is read through the VFS and cached, refreshed at most every
//! five seconds. Reading the file every second would put a path walk and a
//! flash read on the statusbar task's 1 Hz tick; a failed read keeps the last
//! good value rather than snapping back to UTC.

use core::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};

use crate::arch::xtensa::sync::Mutex;
use crate::drivers::timezone_core;
use crate::prelude::*;
use crate::vfs::{self, OpenFlags};

const REFRESH_MS: u32 = 5_000;
const ZONE_MAX: usize = 40;

struct ZoneName {
    bytes: [u8; ZONE_MAX],
    len: usize,
}

static NAME: Mutex<ZoneName> = Mutex::new(ZoneName {
    bytes: [b'U', b'T', b'C', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    len: 3,
});
static OFFSET_SECS: AtomicI32 = AtomicI32::new(0);
static LAST_REFRESH_MS: AtomicU32 = AtomicU32::new(0);
static LOADED: AtomicBool = AtomicBool::new(false);

fn now_ms() -> u32 {
    (crate::arch::xtensa::timer::uptime_ms() & 0xFFFF_FFFF) as u32
}

fn read_zone(buf: &mut [u8; 64]) -> Option<usize> {
    let fd = vfs::open("/etc/timezone", OpenFlags::RDONLY).ok()?;
    let n = match vfs::read(fd, buf) {
        Ok(n) => n,
        Err(_) => 0,
    };
    let _ = vfs::close(fd);
    if n > 0 { Some(n) } else { None }
}

fn refresh(now: u32) {
    LAST_REFRESH_MS.store(now, Ordering::Relaxed);
    let mut buf = [0u8; 64];
    let Some(n) = read_zone(&mut buf) else {
        // Keep the last good offset; before any good read this is UTC.
        return;
    };
    let Ok(text) = core::str::from_utf8(&buf[..n]) else {
        return;
    };
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    let offset = timezone_core::offset_secs(text).unwrap_or(0);
    OFFSET_SECS.store(offset, Ordering::Relaxed);
    let bytes = text.as_bytes();
    let len = bytes.len().min(ZONE_MAX);
    let mut name = NAME.lock();
    name.bytes[..len].copy_from_slice(&bytes[..len]);
    name.len = len;
    drop(name);
    LOADED.store(true, Ordering::Relaxed);
}

/// Refresh the cached zone if it has never loaded or the refresh window has
/// elapsed, and return the current UTC offset in seconds.
pub fn offset_secs() -> i32 {
    let now = now_ms();
    let last = LAST_REFRESH_MS.load(Ordering::Relaxed);
    if !LOADED.load(Ordering::Relaxed) || now.wrapping_sub(last) >= REFRESH_MS {
        refresh(now);
    }
    OFFSET_SECS.load(Ordering::Relaxed)
}

/// The configured zone name, for `/proc/statusbar`.
pub fn zone_name() -> String {
    let _ = offset_secs();
    let name = NAME.lock();
    match core::str::from_utf8(&name.bytes[..name.len]) {
        Ok(s) => String::from(s),
        Err(_) => String::from("UTC"),
    }
}

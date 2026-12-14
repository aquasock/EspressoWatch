//! Small persistent settings, packed into one NVS sector.
//!
//! The `nvs` partition is six 4 KB sectors divided by hand, one record per
//! sector (FLS-003), so a 7-byte value would otherwise cost a whole sector and
//! the last free one. This sector holds many small values instead, so future
//! small settings do not each need a sector of their own.
//!
//! Sector 5 at `0xe000`. Layout, little-endian:
//!
//! ```text
//!   0..4    magic "ESET"
//!   4       version (1)
//!   5       reserved, 0
//!   6..8    body length in bytes, at most BODY_MAX
//!   8..     body: entries of tag (u8), length (u8), value
//!   then    checksum (u32) over header and body, padded to a 4-byte boundary
//! ```
//!
//! Anything that does not verify -- an erased sector, a foreign format such as
//! the ESP-IDF NVS page the watch's previous firmware left here, or a torn
//! write -- reads as an empty set rather than as an error. A write rewrites the
//! whole record: read, change one entry, erase the sector, write it back.

use crate::drivers::flash;
use crate::prelude::*;

const OFFSET: u32 = layout::NVS_OFFSET + 0x5000; // 0x0000_E000
const MAGIC: &[u8; 4] = b"ESET";
const VERSION: u8 = 1;
const HDR: usize = 8;
const BODY_MAX: usize = 256;
const REC_MAX: usize = HDR + BODY_MAX + 4;

/// Tags. Never renumber one; retire it and take a new number.
pub mod tag {
    /// The BLE keyboard last subscribed to: address type (u8) then the
    /// six-octet address as the controller reports it, least significant first.
    pub const BLE_KEYBOARD: u8 = 1;
    /// The bond with that keyboard, from LE legacy pairing (drivers::smp):
    /// peer address type, address, key size, EDIV, Rand and LTK, 34 octets.
    /// The LTK is a secret, like the other NVS records (TOL-005).
    pub const BLE_BOND: u8 = 2;
}

fn checksum(bytes: &[u8]) -> u32 {
    let mut s: u32 = 0x811C_9DC5;
    for &b in bytes {
        s = s.rotate_left(7) ^ (b as u32);
    }
    s
}

/// The verified body, or an empty one.
fn load_body(rec: &mut [u8; REC_MAX]) -> usize {
    if flash::read(OFFSET, &mut rec[..]).is_err() {
        return 0;
    }
    if &rec[0..4] != MAGIC || rec[4] != VERSION {
        return 0;
    }
    let len = u16::from_le_bytes([rec[6], rec[7]]) as usize;
    if len > BODY_MAX {
        return 0;
    }
    let end = HDR + len;
    let stored = u32::from_le_bytes([rec[end], rec[end + 1], rec[end + 2], rec[end + 3]]);
    if stored != checksum(&rec[..end]) {
        return 0;
    }
    // Entries must tile the body exactly, or the record is not ours.
    let mut i = HDR;
    while i < end {
        if i + 2 > end || i + 2 + rec[i + 1] as usize > end {
            return 0;
        }
        i += 2 + rec[i + 1] as usize;
    }
    len
}

/// Copies the value stored under `t` into `out` and returns its length.
pub fn get(t: u8, out: &mut [u8]) -> Option<usize> {
    let mut rec = [0u8; REC_MAX];
    let len = load_body(&mut rec);
    let end = HDR + len;
    let mut i = HDR;
    while i < end {
        let vl = rec[i + 1] as usize;
        if rec[i] == t {
            let n = core::cmp::min(vl, out.len());
            out[..n].copy_from_slice(&rec[i + 2..i + 2 + n]);
            return Some(vl);
        }
        i += 2 + vl;
    }
    None
}

/// Stores `value` under `t`, replacing any previous value.
///
/// Erases and rewrites the sector, so callers should write only when the value
/// actually changed. Must not be called with a kernel `Mutex` held (API-001).
pub fn set(t: u8, value: &[u8]) -> KResult<()> {
    if value.len() > 255 {
        return Err(KError::InvalidArgument);
    }
    let mut old = [0u8; REC_MAX];
    let old_len = load_body(&mut old);

    let mut rec = [0xffu8; REC_MAX];
    let mut w = HDR;
    // Keep every other entry as it was.
    let mut i = HDR;
    while i < HDR + old_len {
        let vl = old[i + 1] as usize;
        if old[i] != t {
            if w + 2 + vl > HDR + BODY_MAX {
                return Err(KError::NoSpace);
            }
            rec[w..w + 2 + vl].copy_from_slice(&old[i..i + 2 + vl]);
            w += 2 + vl;
        }
        i += 2 + vl;
    }
    if w + 2 + value.len() > HDR + BODY_MAX {
        return Err(KError::NoSpace);
    }
    rec[w] = t;
    rec[w + 1] = value.len() as u8;
    rec[w + 2..w + 2 + value.len()].copy_from_slice(value);
    w += 2 + value.len();

    let body = w - HDR;
    rec[0..4].copy_from_slice(MAGIC);
    rec[4] = VERSION;
    rec[5] = 0;
    rec[6..8].copy_from_slice(&(body as u16).to_le_bytes());
    let sum = checksum(&rec[..w]);
    rec[w..w + 4].copy_from_slice(&sum.to_le_bytes());
    let total = (w + 4 + 3) & !3;

    flash::erase_sector(OFFSET)?;
    flash::write(OFFSET, &rec[..total])?;

    // Read back: a write that silently failed must not be reported as stored.
    let mut chk = [0u8; 255];
    match get(t, &mut chk) {
        Some(n) if n == value.len() && chk[..n] == *value => Ok(()),
        _ => Err(KError::IoError),
    }
}

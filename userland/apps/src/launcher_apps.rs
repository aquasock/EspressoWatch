//! Pure pieces of the Launcher's app grid, host-tested by
//! `tools/tests/launcher_apps_tests.py`: reading a Netpbm PGM icon, turning its
//! coverage into the grid's four green levels, and ordering the apps.
//! The including crate must declare `extern crate alloc`.

use alloc::vec::Vec;

/// Width, height, maxval and pixel bytes of a binary PGM (`P5`), or `None`
/// when `data` is not one or is short. Header fields are separated by
/// whitespace and may be interleaved with `#` comments; one whitespace byte
/// ends the header. Only 8-bit maps (maxval below 256) are accepted.
pub fn parse_pgm(data: &[u8]) -> Option<(usize, usize, usize, &[u8])> {
    if data.len() < 2 || &data[..2] != b"P5" {
        return None;
    }
    let mut i = 2usize;
    let mut fields = [0usize; 3];
    for f in fields.iter_mut() {
        loop {
            while i < data.len() && data[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < data.len() && data[i] == b'#' {
                while i < data.len() && data[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            break;
        }
        let start = i;
        let mut v = 0usize;
        while i < data.len() && data[i].is_ascii_digit() {
            v = v.checked_mul(10)?.checked_add((data[i] - b'0') as usize)?;
            i += 1;
        }
        if i == start {
            return None;
        }
        *f = v;
    }
    let [w, h, maxval] = fields;
    if i >= data.len() || !data[i].is_ascii_whitespace() || maxval == 0 || maxval > 255 {
        return None;
    }
    i += 1;
    let n = w.checked_mul(h)?;
    let px = data.get(i..i.checked_add(n)?)?;
    Some((w, h, maxval, px))
}

/// One coverage sample as the grid's level 0..3 (black, 1/3, 2/3, full),
/// rounded to the nearest, as `tools/launcher_icons.py` rounded them before.
pub fn coverage_level(a: u8, maxval: usize) -> u8 {
    let a = (a as usize).min(maxval);
    ((a * 3 + maxval / 2) / maxval) as u8
}

/// The grid order of apps given as `(desktop id, name)`: the ids the order
/// file lists, in its order and once each, skipping ids that are not
/// installed; then the rest by name without regard to ASCII case, then id.
/// Blank lines and `#` comments in the order file are ignored.
pub fn grid_order(order: &str, apps: &[(&str, &str)]) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::with_capacity(apps.len());
    for line in order.split('\n') {
        let id = line.trim();
        if id.is_empty() || id.starts_with('#') {
            continue;
        }
        if let Some(k) = apps.iter().position(|a| a.0 == id) {
            if !out.contains(&k) {
                out.push(k);
            }
        }
    }
    let mut rest: Vec<usize> = (0..apps.len()).filter(|k| !out.contains(k)).collect();
    rest.sort_by(|&a, &b| {
        let (ia, na) = apps[a];
        let (ib, nb) = apps[b];
        let la = na.bytes().map(|c| c.to_ascii_lowercase());
        let lb = nb.bytes().map(|c| c.to_ascii_lowercase());
        la.cmp(lb).then_with(|| ia.cmp(ib))
    });
    out.extend(rest);
    out
}

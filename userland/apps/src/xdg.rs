//! Pure freedesktop parsing for `xdg-open`, host-tested by
//! `tools/tests/xdg_tests.py`. Core only, so the same file builds for the watch
//! and the host.
//!
//! * `mime.types`: one MIME type per line followed by its extensions, `#`
//!   comments (the format of `/etc/mime.types` on Linux).
//! * `mimeapps.list`: an INI file whose `[Default Applications]` group maps a
//!   MIME type to a `;`-separated list of desktop-file ids, tried in order
//!   (freedesktop MIME Applications Associations).
//! * Desktop entries: the `[Desktop Entry]` group's `key=value` lines, and the
//!   `Exec` key's quoting and field codes (freedesktop Desktop Entry
//!   Specification, "The Exec key").
#![allow(dead_code)]

/// Lines of `text` with comments and surrounding blanks removed; empty lines
/// are skipped.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n').map(|l| l.trim()).filter(|l| !l.is_empty() && !l.starts_with('#'))
}

/// The MIME type `/etc/mime.types` gives the extension of `name`, compared
/// without regard to ASCII case. `None` without an extension or a match.
pub fn mime_for_name<'a>(mime_types: &'a str, name: &str) -> Option<&'a str> {
    let base = name.rsplit('/').next().unwrap_or(name);
    let dot = base.rfind('.')?;
    let ext = &base[dot + 1..];
    if ext.is_empty() || dot == 0 {
        return None;
    }
    for line in lines(mime_types) {
        let mut words = line.split(|c: char| c == ' ' || c == '\t').filter(|w| !w.is_empty());
        let Some(mime) = words.next() else { continue };
        if words.any(|w| w.eq_ignore_ascii_case(ext)) {
            return Some(mime);
        }
    }
    None
}

/// The value of `key` in group `[group]` of an INI-style freedesktop file.
pub fn ini_value<'a>(text: &'a str, group: &str, key: &str) -> Option<&'a str> {
    let mut in_group = false;
    for line in lines(text) {
        if line.starts_with('[') {
            in_group = line.len() == group.len() + 2 && line[1..].starts_with(group) && line.ends_with(']');
            continue;
        }
        if !in_group {
            continue;
        }
        if let Some(eq) = line.find('=') {
            if line[..eq].trim_end() == key {
                return Some(line[eq + 1..].trim_start());
            }
        }
    }
    None
}

/// The desktop-file ids `mimeapps.list` names as defaults for `mime`, in order.
pub fn default_apps<'a>(list: &'a str, mime: &str) -> impl Iterator<Item = &'a str> {
    ini_value(list, "Default Applications", mime)
        .unwrap_or("")
        .split(';')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
}

/// A desktop entry's key from its `[Desktop Entry]` group.
pub fn desktop_key<'a>(entry: &'a str, key: &str) -> Option<&'a str> {
    ini_value(entry, "Desktop Entry", key)
}

/// Splits an `Exec` value into arguments and expands its field codes for one
/// file `path`, writing each argument NUL-terminated into `out` and its start
/// offset into `starts`. Returns the argument count, or `None` when the value
/// is malformed (an unterminated quote) or does not fit.
///
/// Double quotes group an argument, and inside them a backslash escapes `"`,
/// `` ` ``, `$` and `\`. `%f`, `%F`, `%u` and `%U` become `path` (and are
/// removed when `path` is empty), `%%` becomes `%`, and every other field code
/// is removed; an argument that was only a
/// removed field code is dropped.
pub fn expand_exec(exec: &str, path: &str, out: &mut [u8], starts: &mut [usize]) -> Option<usize> {
    let b = exec.as_bytes();
    let mut i = 0usize;
    let mut w = 0usize;
    let mut argc = 0usize;
    loop {
        while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
            i += 1;
        }
        if i >= b.len() {
            return Some(argc);
        }
        let start = w;
        // Whether the argument held anything but removed field codes.
        let mut kept = false;
        let mut quoted = false;
        while i < b.len() && (quoted || (b[i] != b' ' && b[i] != b'\t')) {
            let c = b[i];
            if c == b'"' {
                quoted = !quoted;
                kept = true;
                i += 1;
                continue;
            }
            if quoted && c == b'\\' && i + 1 < b.len() && matches!(b[i + 1], b'"' | b'`' | b'$' | b'\\') {
                *out.get_mut(w)? = b[i + 1];
                w += 1;
                kept = true;
                i += 2;
                continue;
            }
            if c == b'%' && i + 1 < b.len() {
                let code = b[i + 1];
                i += 2;
                match code {
                    // With no file (an app started from the Launcher) the
                    // file codes are removed like the others.
                    b'f' | b'F' | b'u' | b'U' if !path.is_empty() => {
                        let p = path.as_bytes();
                        out.get_mut(w..w + p.len())?.copy_from_slice(p);
                        w += p.len();
                        kept = true;
                    }
                    b'%' => {
                        *out.get_mut(w)? = b'%';
                        w += 1;
                        kept = true;
                    }
                    _ => {}
                }
                continue;
            }
            *out.get_mut(w)? = c;
            w += 1;
            kept = true;
            i += 1;
        }
        if quoted {
            return None;
        }
        if !kept {
            w = start;
            continue;
        }
        *out.get_mut(w)? = 0;
        w += 1;
        *starts.get_mut(argc)? = start;
        argc += 1;
    }
}

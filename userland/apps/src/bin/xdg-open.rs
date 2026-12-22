#![no_std]
#![no_main]

//! `xdg-open FILE`: opens FILE with its default application, as xdg-utils'
//! `xdg-open` does on a freedesktop system.
//!
//! The file's MIME type is `inode/directory` for a folder, otherwise what
//! `/etc/mime.types` gives its extension. The default application is the first
//! installed desktop file `mimeapps.list` names for that type, searched in
//! `$HOME/.config/mimeapps.list`, `/etc/xdg/mimeapps.list` and
//! `/usr/share/applications/mimeapps.list`, in that order. The desktop file's
//! `Exec` line, with its field codes expanded for FILE, is started as a child
//! and waited for, so a graphics application takes the glass from the caller
//! and gives it back when it exits.
//!
//! Exit status is the application's, or xdg-utils' codes: 1 for bad usage, 2
//! when FILE does not exist, 3 when no application handles its type, 4 when the
//! application could not be started.

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

use libc::{arg, close, getenv, open, read, spawn, stat, waitpid, write, StatBuf, O_RDONLY};

#[path = "../xdg.rs"]
mod xdg;

const APPS_DIR: &str = "/usr/share/applications";
const MAX_ARGS: usize = 16;

fn err(parts: &[&str]) {
    for p in parts {
        let _ = write(2, p.as_bytes());
    }
    let _ = write(2, b"\n");
}

fn read_file(path: &str) -> Option<String> {
    let fd = open(path, O_RDONLY);
    if fd < 0 {
        return None;
    }
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 512];
    loop {
        let n = read(fd as i32, &mut chunk);
        if n <= 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n as usize]);
    }
    close(fd as i32);
    String::from_utf8(buf).ok()
}

/// `name` as a program path: itself when it holds a slash, otherwise the first
/// directory of `$PATH` (default `/bin`) that has it.
fn resolve(name: &str) -> String {
    if name.contains('/') {
        return String::from(name);
    }
    let path = getenv("PATH").unwrap_or("/bin");
    for dir in path.split(':').filter(|d| !d.is_empty()) {
        let mut p = String::from(dir);
        p.push('/');
        p.push_str(name);
        let mut st = StatBuf::zeroed();
        if stat(&p, &mut st) >= 0 {
            return p;
        }
    }
    let mut p = String::from("/bin/");
    p.push_str(name);
    p
}

/// The `Exec` line of the first desktop file the lists name for `mime`.
fn find_exec(mime: &str) -> Option<String> {
    let mut lists: Vec<String> = Vec::new();
    if let Some(home) = getenv("HOME") {
        let mut p = String::from(home);
        p.push_str("/.config/mimeapps.list");
        lists.push(p);
    }
    lists.push(String::from("/etc/xdg/mimeapps.list"));
    let mut sys = String::from(APPS_DIR);
    sys.push_str("/mimeapps.list");
    lists.push(sys);

    for list_path in &lists {
        let Some(list) = read_file(list_path) else { continue };
        for id in xdg::default_apps(&list, mime) {
            if id.contains('/') {
                continue;
            }
            let mut p = String::from(APPS_DIR);
            p.push('/');
            p.push_str(id);
            let Some(entry) = read_file(&p) else { continue };
            if let Some(exec) = xdg::desktop_key(&entry, "Exec") {
                return Some(String::from(exec));
            }
        }
    }
    None
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    if argc != 2 {
        err(&["Usage: xdg-open FILE"]);
        return 1;
    }
    let file = unsafe { arg(argv, 1) };
    if file == "-h" || file == "--help" {
        err(&["Usage: xdg-open FILE"]);
        return 0;
    }

    let mut st = StatBuf::zeroed();
    if stat(file, &mut st) < 0 {
        err(&["xdg-open: ", file, ": no such file"]);
        return 2;
    }
    let types = read_file("/etc/mime.types").unwrap_or_default();
    let mime = if st.kind == 2 {
        "inode/directory"
    } else {
        xdg::mime_for_name(&types, file).unwrap_or("application/octet-stream")
    };

    let Some(exec) = find_exec(mime) else {
        err(&["xdg-open: no application for ", mime, ": ", file]);
        return 3;
    };

    let mut buf = [0u8; 512];
    let mut starts = [0usize; MAX_ARGS];
    let n = match xdg::expand_exec(&exec, file, &mut buf, &mut starts) {
        Some(n) if n > 0 => n,
        _ => {
            err(&["xdg-open: bad Exec line: ", &exec]);
            return 4;
        }
    };
    let mut args = [core::ptr::null::<u8>(); MAX_ARGS + 1];
    for k in 0..n {
        args[k] = buf[starts[k]..].as_ptr();
    }
    let prog_end = buf[starts[0]..].iter().position(|&c| c == 0).unwrap_or(0);
    let prog = core::str::from_utf8(&buf[starts[0]..starts[0] + prog_end]).unwrap_or("");
    let path = resolve(prog);

    let pid = spawn(&path, args.as_ptr());
    if pid < 0 {
        err(&["xdg-open: cannot start ", &path]);
        return 4;
    }
    let mut status = 0i32;
    let _ = waitpid(pid as i32, &mut status, 0);
    status
}

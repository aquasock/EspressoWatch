#![no_std]
#![no_main]

use libc::{arg, close, ioctl, open, print, println, read};

#[path = "../../../../kernel/src/drivers/ble_abi.rs"]
#[allow(dead_code)]
mod ble_abi;
use ble_abi::{BleInfo, SeenRecord};

const O_RDONLY: u32 = 1;
const BLE_ADVERTISE: u32 = 0;
const BLE_SCAN_START: u32 = 1;
const BLE_SCAN_STOP: u32 = 2;
const BLE_SCAN_STATUS: u32 = 3;
const BLE_HCI_PENDING: u32 = 4;
const BLE_HCI_DRAIN: u32 = 5;
const BLE_SCAN_STEP: u32 = 6;
const BLE_CONNECT: u32 = 7;
const BLE_CONN_STATUS: u32 = 8;
const BLE_DISCONNECT: u32 = 9;
const BLE_SEEN: u32 = 10;
const BLE_CONNECT_INDEX: u32 = 11;
const BLE_WATCH: u32 = 12;
const BLE_WATCH_STOP: u32 = 13;
const BLE_ATT_STATUS: u32 = 14;
const BLE_KEY_READ: u32 = 15;
const BLE_PANEL_STATUS: u32 = 16;
const BLE_HCI_STATUS: u32 = 17;
const BLE_FORGET: u32 = 18;
const BLE_ADVERTISE_SYNC_DIAG: u32 = 0xD1A6; // DIAGNÓSTICO temporal (experimento de pila)

#[repr(C)]
struct BleTextReq {
    buf: usize,
    len: usize,
}

/// Fetches a variable-length status block through the ioctl's user buffer.
///
/// The kernel still prints to the serial console when the argument is zero;
/// naming a buffer makes the command work on SSH and the panel too, where the
/// serial console is not the session the user is reading.
fn show_text(fd: i32, cmd: u32, what: &str) -> i32 {
    let mut buf = [0u8; 4096];
    let req = BleTextReq {
        buf: buf.as_mut_ptr() as usize,
        len: buf.len(),
    };
    let rc = ioctl(fd, cmd, &req as *const BleTextReq as usize);
    if rc < 0 {
        println!("ble {}: failed ({})", what, rc);
        return 1;
    }
    let total = rc as usize;
    let n = total.min(buf.len());
    if n > 0 {
        if let Ok(s) = core::str::from_utf8(&buf[..n]) {
            print!("{}", s);
        }
    }
    if total > buf.len() {
        println!("ble {}: output truncated ({} > {} bytes)", what, total, buf.len());
    }
    0
}

/// Fills `buf` through a binary-record ioctl; the return value is the ioctl's.
fn fetch(fd: i32, cmd: u32, buf: &mut [u8]) -> isize {
    let req = BleTextReq { buf: buf.as_mut_ptr() as usize, len: buf.len() };
    ioctl(fd, cmd, &req as *const BleTextReq as usize)
}

fn addr_text(a: &[u8; 6]) -> [u8; 17] {
    let mut t = [0u8; 17];
    ble_abi::format_addr(a, &mut t);
    t
}

/// `ble info`: the `BLE_INFO` record, one fact per line.
fn show_info(fd: i32) -> i32 {
    use ble_abi::*;
    let mut b = [0u8; INFO_LEN];
    let rc = fetch(fd, BLE_INFO, &mut b);
    let info = match BleInfo::decode(&b) {
        Some(i) if rc as usize == INFO_LEN => i,
        _ => {
            println!("ble info: failed ({})", rc);
            return 1;
        }
    };
    let yes = |f: u8| if info.has(f) { "yes" } else { "no" };
    println!("enabled: {}", yes(F_ENABLED));
    println!("scanning: {}", yes(F_SCANNING));
    println!("watching: {}", yes(F_WATCHING));
    println!("step: {}", info.step);
    if info.has(F_LINKED) {
        let a = addr_text(&info.peer);
        println!("link: handle 0x{:04x}, peer {}", info.handle, core::str::from_utf8(&a).unwrap_or("?"));
        println!("encrypted: {}", yes(F_ENCRYPTED));
        println!("att ready: {}", yes(F_ATT_READY));
    } else {
        println!("link: none");
    }
    if info.has(F_REMEMBERED) {
        let a = addr_text(&info.remembered);
        println!("remembered: {}", core::str::from_utf8(&a).unwrap_or("?"));
    } else {
        println!("remembered: none");
    }
    println!("seen: {}", info.seen_count);
    println!("last disconnect reason: 0x{:02x}", info.last_disconnect);
    0
}

/// `ble list`: the `BLE_SEEN_LIST` records, with the slot `connidx` takes.
fn show_list(fd: i32) -> i32 {
    use ble_abi::*;
    let mut b = [0u8; SEEN_LEN * SEEN_MAX];
    let rc = fetch(fd, BLE_SEEN_LIST, &mut b);
    if rc < 0 {
        println!("ble list: failed ({})", rc);
        return 1;
    }
    if rc == 0 {
        println!("(no advertisers seen)");
    }
    for k in 0..(rc as usize).min(SEEN_MAX) {
        if let Some(r) = SeenRecord::decode(&b[k * SEEN_LEN..]) {
            let a = addr_text(&r.addr);
            let name = core::str::from_utf8(r.name()).unwrap_or("?");
            println!("{}  {}  {:4} dBm  {}", r.slot, core::str::from_utf8(&a).unwrap_or("?"), r.rssi,
                if name.is_empty() { "(no name)" } else { name });
        }
    }
    0
}

/// ble(1): `ble status` (lee `/dev/ble0`, D-3) o `ble advertise` (ioctl → anuncia como
/// 'EspressoOS'). Las acciones por ioctl, el estado por read.
#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    if argc < 2 {
        println!("usage: ble status | info | list | advertise | scan | scanstop | scanstat | conn | disconnect | forget");
        return 1;
    }
    let fd = open("/dev/ble0", O_RDONLY);
    if fd < 0 {
        println!("ble: cannot open /dev/ble0");
        return 1;
    }
    let fd = fd as i32;
    let r = match unsafe { arg(argv, 1) } {
        "status" => {
            // Looped, not a single read: the summary grew past the old 128-byte
            // buffer when it started reporting the link, and one read would have
            // cut it off mid-line while still looking like a complete answer. The
            // fd's offset lives in the kernel and advances by the bytes returned,
            // so each read continues where the last stopped.
            let mut buf = [0u8; 256];
            loop {
                let n = read(fd, &mut buf);
                if n <= 0 {
                    break;
                }
                let n = n as usize;
                if let Ok(s) = core::str::from_utf8(&buf[..n]) {
                    print!("{}", s);
                }
                if n < buf.len() {
                    break;
                }
            }
            0
        }
        "info" => show_info(fd),
        "list" => show_list(fd),
        "advertise" => {
            // El ioctl ENCOLA (D-4); el net_task ejecuta las escrituras HCI. No bloquea.
            let rc = ioctl(fd, BLE_ADVERTISE, 0);
            if rc < 0 {
                println!("ble advertise: failed ({})", rc);
                1
            } else {
                println!("BLE: advertise requested (check with 'ble status')");
                0
            }
        }
        "advertise-sync" => {
            // DIAGNÓSTICO: fuerza el camino SÍNCRONO (el que colgaba) en la pila de este
            // proceso userland (16K) para medir el pico. QUITAR tras cerrar el experimento.
            let rc = ioctl(fd, BLE_ADVERTISE_SYNC_DIAG, 0);
            println!("ble advertise-sync: rc={}", rc);
            if rc < 0 {
                1
            } else {
                0
            }
        }
        "scan" => {
            let rc = ioctl(fd, BLE_SCAN_START, 0);
            if rc < 0 {
                println!("ble scan: failed ({})", rc);
                1
            } else {
                println!("BLE: scan requested (watch with 'ble scanstat')");
                0
            }
        }
        "scanstop" => {
            let rc = ioctl(fd, BLE_SCAN_STOP, 0);
            if rc < 0 {
                println!("ble scanstop: failed ({})", rc);
                1
            } else {
                println!("BLE: scan stop requested");
                0
            }
        }
        "scanstat" => {
            let rc = ioctl(fd, BLE_SCAN_STATUS, 0);
            if rc < 0 {
                println!("ble scanstat: failed ({})", rc);
                return 1;
            }
            let step = ioctl(fd, BLE_SCAN_STEP, 0);
            println!("scanning: {}", if step == 3 { "yes" } else { "no" });
            println!("advertising reports: {}", rc);
            0
        }
        "step" => {
            let rc = ioctl(fd, BLE_SCAN_STEP, 0);
            // The numbers are `ble_hci::step_number` in the kernel; 4 was a scan
            // disable state that no longer exists, so it is named rather than
            // left to fall through to "?".
            let name = match rc {
                0 => "idle", 1 => "wait scan-params ack", 2 => "wait scan-enable ack",
                3 => "scanning", 4 => "unused", 5 => "wait connect-disable ack",
                6 => "connecting", 7 => "connected", 8 => "watch wait", _ => "?",
            };
            println!("scan step: {} ({})", rc, name);
            0
        }
        "connidx" => {
            if argc < 3 {
                println!("Usage: ble connidx N   (N = index in 'ble seen' list, 0-based)");
                return 1;
            }
            let s = unsafe { arg(argv, 2) };
            let idx: usize = match s.parse() {
                Ok(v) => v,
                Err(_) => { println!("ble: '{}' is not a number", s); return 1; }
            };
            let rc = ioctl(fd, BLE_CONNECT_INDEX, idx);
            if rc < 0 {
                println!("ble connidx: failed ({}), is the index in range?", rc);
                1
            } else {
                println!("BLE: connect requested for seen[{}]", idx);
                0
            }
        }
        "connect" => {
            if argc < 3 {
                println!("Usage: ble connect AA:BB:CC:DD:EE:FF");
                return 1;
            }
            let s = unsafe { arg(argv, 2) };
            let mut a = [0u8; 6];
            let mut n = 0usize;
            for part in s.split(|c| c == ':' || c == '-') {
                if n >= 6 { break; }
                match u8::from_str_radix(part, 16) {
                    Ok(b) => { a[n] = b; n += 1; }
                    Err(_) => { println!("ble: bad address '{}'", s); return 1; }
                }
            }
            if n != 6 {
                println!("ble: address needs six octets");
                return 1;
            }
            // Little-endian packing to match how the controller reports it.
            let mut packed: usize = 0;
            for i in 0..6 { packed |= (a[i] as usize) << (8 * i); }
            let rc = ioctl(fd, BLE_CONNECT, packed);
            if rc < 0 {
                println!("ble connect: failed ({})", rc);
                1
            } else {
                println!("BLE: connect requested");
                0
            }
        }
        "conn" => {
            let rc = ioctl(fd, BLE_CONN_STATUS, 0);
            let step = ioctl(fd, BLE_SCAN_STEP, 0);
            // These labels used to sit one number too low, so a connected link
            // reported "idle": step 7 is `Connected` and step 6 is `Connecting`.
            let label = match step {
                5 => "connect requested", 6 => "connecting", 7 => "connected",
                8 => "watching", 3 => "scanning", _ => "idle",
            };
            if rc < 0 || rc == usize::MAX as isize {
                println!("link: none ({})", label);
            } else {
                println!("link: handle 0x{:04x} ({})", rc, label);
            }
            0
        }
        "disconnect" => {
            let rc = ioctl(fd, BLE_DISCONNECT, 0);
            if rc < 0 { println!("ble disconnect: failed ({})", rc); 1 }
            else { println!("BLE: disconnected"); 0 }
        }
        "watch" => {
            // Up to four bytes of pattern fit in the ioctl argument.
            let name = if argc >= 3 { unsafe { arg(argv, 2) } } else { "K06" };
            let b = name.as_bytes();
            if b.len() > 4 {
                println!("ble: watch name limited to 4 chars, got '{}'", name);
                return 1;
            }
            let mut packed: usize = 0;
            for (i, ch) in b.iter().enumerate() {
                packed |= (*ch as usize) << (8 * i);
            }
            let rc = ioctl(fd, BLE_WATCH, packed);
            if rc < 0 {
                println!("ble watch: failed ({})", rc);
                1
            } else {
                println!("BLE: watching for '{}'", name);
                0
            }
        }
        "unwatch" => {
            let rc = ioctl(fd, BLE_WATCH_STOP, 0);
            if rc < 0 { println!("ble unwatch: failed ({})", rc); 1 }
            else { println!("BLE: watch stopped"); 0 }
        }
        "att" => show_text(fd, BLE_ATT_STATUS, "att"),
        "hci" => show_text(fd, BLE_HCI_STATUS, "hci"),
        "forget" => {
            // Queued, not done: the erase runs in the net task, so the console
            // line from `[ble] forget:` is what reports whether it worked. The
            // link, if any, is dropped by the same step, and the watch then
            // matches only a keyboard that advertises by name -- which is what a
            // keyboard in pairing mode does.
            let rc = ioctl(fd, BLE_FORGET, 0);
            if rc < 0 {
                println!("ble forget: failed ({})", rc);
                1
            } else {
                println!("BLE: forget requested (bond and keyboard address); check the console for the result");
                0
            }
        }
        "panel" => show_text(fd, BLE_PANEL_STATUS, "panel"),
        "keys" => {
            // Drain and print whatever has been decoded, then stop.
            let mut n = 0;
            let mut line = [0u8; 32];
            loop {
                let rc = ioctl(fd, BLE_KEY_READ, 0);
                if rc < 0 || rc == usize::MAX as isize { break; }
                let c = rc as u8;
                let shown = if c == b'\n' { '.' } else if c < 0x20 { '?' } else { c as char };
                if n < 32 { line[n] = shown as u8; n += 1; }
                if n >= 31 { break; }
            }
            if n == 0 {
                println!("(no keys queued)");
            } else {
                println!("keys: {}", core::str::from_utf8(&line[..n]).unwrap_or("?"));
            }
            0
        }
        "seen" => show_text(fd, BLE_SEEN, "seen"),
        "pending" => {
            let rc = ioctl(fd, BLE_HCI_PENDING, 0);
            println!("hci pending: {}", if rc > 0 { "yes" } else { "no" });
            0
        }
        "drain" => {
            let rc = ioctl(fd, BLE_HCI_DRAIN, 0);
            println!("drained {} packets", rc);
            0
        }
        _ => {
            println!("usage: ble status | info | list | advertise | scan | scanstop | scanstat | pending | drain | forget");
            1
        }
    };
    close(fd);
    r
}

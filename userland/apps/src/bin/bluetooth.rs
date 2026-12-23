#![no_std]
#![no_main]

//! `bluetooth` — Bluetooth settings on the watch glass, opened by the
//! Launcher's BLE icon.
//!
//! Shows the link state, scans for devices, connects, disconnects and forgets
//! the paired keyboard, all through `/dev/ble0`. It reads the `BLE_INFO` and
//! `BLE_SEEN_LIST` records four times a second and redraws only what changed.
//! The widgets are in `ui.rs`.
//!
//! The kernel's keyboard watch (`ble watch`) looks for the paired keyboard on
//! its own and ends any scan it did not start, so the app pauses it while the
//! user scans or connects. The Auto-connect switch is that watch. Disconnect
//! turns it off, or the keyboard would be back within five seconds, and the
//! next Connect turns it on again.

use libc::{close, ioctl, open, uptime_ms, write, O_RDONLY};
use libfb::Fb;

#[path = "../glass_input.rs"]
mod glass_input;
use glass_input::{
    Event, Glass, Layout, APP_LAYOUT, HIDDEN, KEY_DOWN, KEY_ENTER, KEY_ESC, KEY_PAGEDOWN,
    KEY_PAGEUP, KEY_POWER, KEY_UP,
};

#[path = "../ui.rs"]
mod ui;
use ui::{rect, Canvas, List, Painter, Rect, Touch, Ui, BLACK, DIM, GREEN, WHITE};

#[path = "../../../../kernel/src/drivers/ble_abi.rs"]
#[allow(dead_code)]
mod ble_abi;
use ble_abi::*;

const BLE_SCAN_START: u32 = 1;
const BLE_SCAN_STOP: u32 = 2;
const BLE_DISCONNECT: u32 = 9;
const BLE_CONNECT_INDEX: u32 = 11;
const BLE_WATCH: u32 = 12;
const BLE_WATCH_STOP: u32 = 13;
const BLE_FORGET: u32 = 18;
const HAPTIC_IOC_TAP: u32 = 0x4801;

const W: i32 = 320;
const H: i32 = 400;
const POLL_MS: usize = 250;
/// A scan holds the radio Wi-Fi shares, so it ends by itself.
const SCAN_MS: usize = 20_000;
/// How long a requested connection may take to leave the idle step.
const CONNECT_START_MS: usize = 1_500;
/// The kernel gives an attempt up after 12 s.
const CONNECT_MAX_MS: usize = 15_000;

const TOGGLE: Rect = rect(0, 74, W, 32);
const SCAN: Rect = rect(4, 110, W - 8, 40);
const LIST: Rect = rect(2, 160, W - 4, 188);
const ROW_H: i32 = 40;
const CONNECT: Rect = rect(4, 356, 190, 40);
const FORGET: Rect = rect(202, 356, 114, 40);

const ID_AUTO: u16 = 1;
const ID_SCAN: u16 = 2;
const ID_LIST: u16 = 3;
const ID_CONNECT: u16 = 4;
const ID_FORGET: u16 = 5;

#[repr(C)]
struct Req {
    buf: usize,
    len: usize,
}

struct Screen(Fb);

impl Canvas for Screen {
    fn fill(&mut self, r: Rect, color: u16) {
        self.0.fill_rect(r.x as isize, r.y as isize, r.w as usize, r.h as usize, color);
    }
}

/// Everything on screen except the device list; a change redraws it.
#[derive(Clone, Copy, PartialEq, Eq)]
struct View {
    enabled: bool,
    linked: bool,
    encrypted: bool,
    remembered: bool,
    connecting: bool,
    scanning: bool,
    auto: bool,
    selected: bool,
    peer: [u8; 6],
    known: [u8; 6],
    msg: &'static str,
}

struct App {
    fd: i32,
    haptic: i32,
    info: BleInfo,
    seen: [Option<SeenRecord>; SEEN_MAX],
    count: usize,
    /// Start of the user's scan.
    scan: Option<usize>,
    /// Start of the user's connection attempt.
    connect: Option<usize>,
    auto: bool,
    /// Disconnect turned `auto` off; the next Connect turns it back on.
    auto_held: bool,
    selected: Option<[u8; 6]>,
    list: List,
    confirm: bool,
    msg: &'static str,
}

fn put(s: &[u8], out: &mut [u8], at: &mut usize) {
    for &b in s {
        if *at < out.len() {
            out[*at] = b;
            *at += 1;
        }
    }
}

impl App {
    fn cmd(&self, cmd: u32, arg: usize) -> isize {
        ioctl(self.fd, cmd, arg)
    }

    fn fetch(&self, cmd: u32, buf: &mut [u8]) -> isize {
        let req = Req { buf: buf.as_mut_ptr() as usize, len: buf.len() };
        ioctl(self.fd, cmd, &req as *const Req as usize)
    }

    fn tap(&self) {
        if self.haptic >= 0 {
            let _ = ioctl(self.haptic, HAPTIC_IOC_TAP, 0);
        }
    }

    fn read_info(&mut self) {
        let mut b = [0u8; INFO_LEN];
        if self.fetch(BLE_INFO, &mut b) == INFO_LEN as isize {
            if let Some(i) = BleInfo::decode(&b) {
                self.info = i;
            }
        }
    }

    /// True if the list changed.
    fn read_seen(&mut self) -> bool {
        let mut b = [0u8; SEEN_LEN * SEEN_MAX];
        let n = self.fetch(BLE_SEEN_LIST, &mut b);
        if n < 0 {
            return false;
        }
        let mut seen = [None; SEEN_MAX];
        let mut count = 0;
        for k in 0..(n as usize).min(SEEN_MAX) {
            if let Some(r) = SeenRecord::decode(&b[k * SEEN_LEN..]) {
                seen[count] = Some(r);
                count += 1;
            }
        }
        let changed = seen != self.seen;
        self.seen = seen;
        self.count = count;
        if self.selected_index().is_none() {
            self.selected = None;
        }
        changed
    }

    fn find(&self, addr: &[u8; 6]) -> Option<usize> {
        self.seen[..self.count].iter().position(|r| matches!(r, Some(r) if r.addr == *addr))
    }

    fn selected_index(&self) -> Option<usize> {
        self.selected.and_then(|a| self.find(&a))
    }

    fn linked(&self) -> bool {
        self.info.has(F_LINKED)
    }

    fn connecting(&self) -> bool {
        !self.linked()
            && (self.connect.is_some()
                || matches!(self.info.step, STEP_CONNECT_PENDING | STEP_CONNECTING))
    }

    fn view(&self) -> View {
        View {
            enabled: self.info.has(F_ENABLED),
            linked: self.linked(),
            encrypted: self.info.has(F_ENCRYPTED),
            remembered: self.info.has(F_REMEMBERED),
            connecting: self.connecting(),
            scanning: self.scan.is_some(),
            auto: self.auto,
            selected: self.selected.is_some(),
            peer: self.info.peer,
            known: self.info.remembered,
            msg: self.msg,
        }
    }

    /// Reads the controller and moves scans and connections along. True if the
    /// device list changed.
    fn poll(&mut self, now: usize) -> bool {
        self.read_info();
        let changed = self.read_seen();
        if let Some(t) = self.scan {
            if self.linked() {
                self.scan = None;
            } else if now.saturating_sub(t) >= SCAN_MS {
                self.stop_scan();
            }
        }
        if let Some(t) = self.connect {
            let age = now.saturating_sub(t);
            let busy = matches!(self.info.step, STEP_CONNECT_PENDING | STEP_CONNECTING);
            if self.linked() {
                self.connect = None;
            } else if age >= CONNECT_MAX_MS || (age >= CONNECT_START_MS && !busy) {
                self.connect = None;
                self.msg = "Could not connect";
            }
        }
        self.sync_watch();
        changed
    }

    /// Makes the kernel's keyboard watch match the switch, paused while the user
    /// scans or connects.
    fn sync_watch(&mut self) {
        if !self.info.has(F_ENABLED) {
            return;
        }
        let want = self.auto && self.scan.is_none() && self.connect.is_none();
        if want == self.info.has(F_WATCHING) {
            return;
        }
        if want {
            self.cmd(BLE_WATCH, 0);
        } else {
            self.cmd(BLE_WATCH_STOP, 0);
            // Only the watch ends its own scan window, so one it left open has
            // to be closed here.
            if self.scan.is_none() && !self.linked() && !self.connecting() {
                self.cmd(BLE_SCAN_STOP, 0);
            }
        }
        self.read_info();
    }

    fn start_scan(&mut self, now: usize) {
        self.msg = "";
        self.selected = None;
        self.scan = Some(now);
        self.sync_watch();
        if self.cmd(BLE_SCAN_START, 0) < 0 {
            self.scan = None;
            self.msg = "Could not scan";
        }
        self.list = List::default();
    }

    fn stop_scan(&mut self) {
        self.scan = None;
        self.cmd(BLE_SCAN_STOP, 0);
    }

    /// Connects to the selected device, or hangs up when connected.
    fn connect_or_disconnect(&mut self, now: usize) {
        self.msg = "";
        if self.linked() {
            if self.auto {
                self.auto = false;
                self.auto_held = true;
            }
            self.sync_watch();
            self.cmd(BLE_DISCONNECT, 0);
            return;
        }
        if self.connecting() {
            return;
        }
        // The kernel takes a slot number, and slots can be reused, so look the
        // device up again right before asking.
        self.read_seen();
        let Some(r) = self.selected_index().and_then(|i| self.seen[i]) else {
            return;
        };
        self.scan = None;
        self.connect = Some(now);
        if self.auto_held {
            self.auto = true;
            self.auto_held = false;
        }
        if self.cmd(BLE_CONNECT_INDEX, r.slot as usize) < 0 {
            self.connect = None;
            self.msg = "Could not connect";
        }
        self.sync_watch();
    }

    fn select(&mut self, delta: i32) {
        if self.count == 0 {
            return;
        }
        let i = match self.selected_index() {
            Some(i) => (i as i32 + delta).clamp(0, self.count as i32 - 1) as usize,
            None => 0,
        };
        self.selected = self.seen[i].map(|r| r.addr);
        self.list.show(i, ROW_H, LIST.h);
    }

    /// A device's advertised name, or what is known about it.
    fn name<'a>(&self, r: Option<&'a SeenRecord>, addr: &[u8; 6]) -> &'a [u8] {
        match r {
            Some(r) if r.name_len > 0 => r.name(),
            _ if self.info.has(F_REMEMBERED) && *addr == self.info.remembered => b"Paired keyboard",
            _ => b"(no name)",
        }
    }

    fn status(&self, p: &mut Painter) {
        let i = &self.info;
        let mut line = [0u8; 45];
        let mut n = 0;
        let mut addr = [0u8; 17];
        let first: &[u8] = if self.linked() {
            format_addr(&i.peer, &mut addr);
            put(&addr, &mut line, &mut n);
            if i.has(F_ENCRYPTED) {
                put(b"  encrypted", &mut line, &mut n);
            }
            if i.has(F_REMEMBERED) && i.peer == i.remembered {
                put(b"  paired", &mut line, &mut n);
            }
            self.name(self.find(&i.peer).and_then(|k| self.seen[k].as_ref()), &i.peer)
        } else {
            if i.has(F_REMEMBERED) {
                format_addr(&i.remembered, &mut addr);
                put(b"paired: ", &mut line, &mut n);
                put(&addr, &mut line, &mut n);
            }
            if !self.msg.is_empty() {
                self.msg.as_bytes()
            } else if self.scan.is_some() {
                b"Looking for devices"
            } else {
                b"Not connected"
            }
        };
        p.text(first, 4, 34, W - 8, 2, WHITE);
        p.text(&line[..n], 4, 58, W - 8, 1, WHITE);
    }

    /// The whole screen: run once per input event and once to draw.
    fn frame(&mut self, ui: &mut Ui, p: &mut Painter, now: usize) {
        p.fill(rect(0, 0, W, H), BLACK);
        let enabled = self.info.has(F_ENABLED);
        let linked = self.linked();
        let connecting = self.connecting();
        let state: &[u8] = if !enabled {
            b"Off"
        } else if linked {
            b"Connected"
        } else if connecting {
            b"Connecting"
        } else if self.scan.is_some() {
            b"Scanning"
        } else {
            b"Idle"
        };
        ui.block(self.confirm);
        ui.header(p, W, b"Bluetooth", state);
        self.status(p);

        if ui.toggle(p, ID_AUTO, TOGGLE, b"Auto-connect", self.auto, enabled) {
            self.tap();
            self.auto = !self.auto;
            self.auto_held = false;
            self.sync_watch();
        }

        let scanning = self.scan.is_some();
        let label: &[u8] = if scanning { b"Stop" } else { b"Scan" };
        if ui.button(p, ID_SCAN, SCAN, label, enabled && !linked && !connecting) {
            self.tap();
            if scanning {
                self.stop_scan();
            } else {
                self.start_scan(now);
            }
        }

        ui.divider(p, 154, W);
        let selected = self.selected_index();
        let mut list = self.list;
        let tapped = ui.list(p, ID_LIST, LIST, ROW_H, self.count, &mut list, selected, |p, i, r, sel| {
            if let Some(rec) = &self.seen[i] {
                let ink = if sel { BLACK } else { WHITE };
                let known = self.info.has(F_REMEMBERED) && rec.addr == self.info.remembered;
                let named = rec.name_len > 0 || known;
                let top = if sel { BLACK } else if known { GREEN } else if named { WHITE } else { DIM };
                p.text(self.name(Some(rec), &rec.addr), r.x + 4, r.y + 4, r.w - 8, 2, top);
                let mut addr = [0u8; 17];
                format_addr(&rec.addr, &mut addr);
                p.text(&addr, r.x + 4, r.y + 26, r.w, 1, ink);
                let right = r.x + r.w - 6;
                p.text_right(b" dBm", right, r.y + 26, 1, ink);
                let mut b = [0u8; 11];
                p.text_right(ui::int(rec.rssi as i32, &mut b), right - 28, r.y + 26, 1, ink);
            }
        });
        self.list = list;
        if self.count == 0 {
            let hint: &[u8] = if scanning { b"Nothing found yet" } else { b"Tap Scan to search" };
            p.text_center(hint, LIST, 2, DIM);
        }
        if let Some(i) = tapped {
            self.tap();
            self.selected = self.seen[i].map(|r| r.addr);
            ui.damage(LIST);
        }

        ui.divider(p, 350, W);
        let label: &[u8] = if linked { b"Disconnect" } else { b"Connect" };
        let ready = enabled && (linked || (!connecting && selected.is_some()));
        if ui.button(p, ID_CONNECT, CONNECT, label, ready) {
            self.tap();
            self.connect_or_disconnect(now);
        }
        if ui.button(p, ID_FORGET, FORGET, b"Forget", self.info.has(F_REMEMBERED)) {
            self.tap();
            self.confirm = true;
            ui.damage_all();
        }

        if self.confirm {
            ui.block(false);
            if let Some(yes) =
                ui.confirm(p, W, b"Forget keyboard?", b"It must be paired again to reconnect.", b"Forget")
            {
                self.tap();
                self.confirm = false;
                if yes {
                    self.msg = "";
                    self.cmd(BLE_FORGET, 0);
                }
                ui.damage_all();
            }
        }
    }

    /// Leaves the radio as the switch says: no scan of ours running, and the
    /// keyboard watch on or off.
    fn finish(&mut self) {
        if self.scan.is_some() {
            self.stop_scan();
        }
        self.connect = None;
        self.read_info();
        self.sync_watch();
    }
}

fn err(s: &str) {
    let _ = write(2, s.as_bytes());
}

#[no_mangle]
pub extern "C" fn main(_argc: i32, _argv: *const *const u8) -> i32 {
    let fd = open("/dev/ble0", O_RDONLY) as i32;
    if fd < 0 {
        err("bluetooth: no /dev/ble0\n");
        return 1;
    }
    let mut screen = match Fb::open() {
        Some(f) if f.width() >= W as usize && f.height() >= H as usize => Screen(f),
        _ => {
            err("bluetooth: no usable /dev/fb0\n");
            close(fd);
            return 1;
        }
    };
    let mut layout: Layout = APP_LAYOUT;
    layout.slots[10] = HIDDEN; // there is no parent to go up to
    let mut glass = match Glass::open("bluetooth", &layout) {
        Some(g) => g,
        None => {
            close(fd);
            return 1;
        }
    };

    let mut app = App {
        fd,
        haptic: open("/dev/haptic0", O_RDONLY) as i32,
        info: BleInfo::default(),
        seen: [None; SEEN_MAX],
        count: 0,
        scan: None,
        connect: None,
        auto: false,
        auto_held: false,
        selected: None,
        list: List::default(),
        confirm: false,
        msg: "",
    };
    app.read_info();
    app.auto = app.info.has(F_WATCHING);
    app.read_seen();

    let mut ui = Ui::new(H);
    let mut shown = app.view();
    let mut last = uptime_ms();
    'run: loop {
        while let Some(ev) = glass.next_event() {
            let now = uptime_ms();
            let touch = match ev {
                Event::Down(x, y) => Touch::Down(x, y),
                Event::Move(x, y) => Touch::Move(x, y),
                Event::Up(x, y) => Touch::Up(x, y),
                Event::Cancel => Touch::Cancel,
                Event::Key(KEY_POWER) => break 'run,
                Event::Key(KEY_ESC) if app.confirm => {
                    app.confirm = false;
                    ui.damage_all();
                    continue;
                }
                Event::Key(KEY_ESC) => break 'run,
                // Under the dialog only its own buttons act.
                Event::Key(_) if app.confirm => continue,
                Event::Key(code) => {
                    match code {
                        KEY_UP => app.select(-1),
                        KEY_DOWN => app.select(1),
                        KEY_PAGEUP => app.select(-(LIST.h / ROW_H)),
                        KEY_PAGEDOWN => app.select(LIST.h / ROW_H),
                        KEY_ENTER => app.connect_or_disconnect(now),
                        _ => {}
                    }
                    ui.damage(LIST);
                    continue;
                }
            };
            ui.begin(touch);
            app.frame(&mut ui, &mut Painter::new(&mut screen, rect(0, 0, 0, 0)), now);
            ui.end();
        }

        let now = uptime_ms();
        if now.saturating_sub(last) >= POLL_MS {
            last = now;
            if app.poll(now) {
                ui.damage(LIST);
            }
        }
        let view = app.view();
        if view != shown {
            shown = view;
            ui.damage_all();
        }
        if let Some((y, h)) = ui.take_damage() {
            ui.begin(Touch::None);
            app.frame(&mut ui, &mut Painter::new(&mut screen, rect(0, y, W, h)), now);
            ui.end();
            screen.0.present_band(y as usize, h as usize);
        }
        glass.wait((POLL_MS - uptime_ms().saturating_sub(last).min(POLL_MS)).max(1) as u32);
    }

    app.finish();
    drop(glass);
    if app.haptic >= 0 {
        close(app.haptic);
    }
    close(fd);
    0
}

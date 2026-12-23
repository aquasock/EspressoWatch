//! The glass as a graphics program sees it: ask `/dev/glass` for graphics with
//! a margin layout, read input from `/dev/input/event0`.
//!
//! Shared by the Launcher, Files, gbc and bluetooth through `#[path]`. The layout wire format
//! matches the kernel's `margins_geom::Layout`; key codes and event types are
//! Linux's (`input-event-codes.h`).

#![allow(dead_code)]

use libc::{close, ioctl, open, read, spawn, waitpid, O_RDONLY};

pub const GLASS_SETCTTY: u32 = 0x4B01;
pub const GLASS_GRAPHICS: u32 = 0x4B02;
pub const GLASS_SET_LAYOUT: u32 = 0x4B03;
pub const GLASS_BLIT: u32 = 0x4B04;
pub const INPUT_IOC_WAIT: u32 = 0x4501;

pub const EV_SYN: u16 = 0x00;
pub const EV_KEY: u16 = 0x01;
pub const EV_ABS: u16 = 0x03;
pub const SYN_REPORT: u16 = 0;
pub const SYN_DROPPED: u16 = 3;
pub const ABS_X: u16 = 0x00;
pub const ABS_Y: u16 = 0x01;
pub const BTN_TOUCH: u16 = 0x14a;

pub const KEY_ESC: u16 = 1;
pub const KEY_BACKSPACE: u16 = 14;
pub const KEY_ENTER: u16 = 28;
pub const KEY_UP: u16 = 103;
pub const KEY_PAGEUP: u16 = 104;
pub const KEY_DOWN: u16 = 108;
pub const KEY_PAGEDOWN: u16 = 109;
pub const KEY_POWER: u16 = 116;

pub const SLOT_SHOWN: u16 = 1;
pub const SLOT_ARROW: u16 = 2;
pub const SLOT_ACCENT: u16 = 4;
pub const SLOT_COUNT: usize = 13;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Slot {
    pub code: u16,
    pub flags: u16,
    pub label: [u8; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Layout {
    pub slots: [Slot; SLOT_COUNT],
}

/// A hidden slot: drawn black and inert.
pub const HIDDEN: Slot = Slot {
    code: 0,
    flags: 0,
    label: [0; 8],
};

/// The `GLASS_BLIT` request: a rectangle in visible-glass pixels and its
/// native-endian RGB565 pixels.
#[repr(C)]
struct Blit {
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    pixels: u32,
}

/// A shown slot sending `code`, labelled `label` (at most 8 bytes).
pub const fn slot(code: u16, flags: u16, label: &str) -> Slot {
    let b = label.as_bytes();
    let mut l = [0u8; 8];
    let mut i = 0;
    while i < b.len() && i < 8 {
        l[i] = b[i];
        i += 1;
    }
    Slot {
        code,
        flags: flags | SLOT_SHOWN,
        label: l,
    }
}

/// The app margins the Launcher and Files share: inert OPT/APPS/ABCD on the
/// left, the accent slot then PgUp, PgDn and the up and down arrows on the
/// right, and Up (to the parent), Enter and Quit along the bottom.
pub const APP_LAYOUT: Layout = Layout {
    slots: [
        slot(0, 0, "OPT"),
        slot(0, 0, "APPS"),
        slot(0, 0, "ABCD"),
        slot(0, 0, "ABCD"),
        slot(0, 0, "ABCD"),
        slot(0, SLOT_ACCENT, ""),
        slot(KEY_PAGEUP, 0, "PgUp"),
        slot(KEY_PAGEDOWN, 0, "PgDn"),
        slot(KEY_UP, SLOT_ARROW, ""),
        slot(KEY_DOWN, SLOT_ARROW, ""),
        slot(KEY_BACKSPACE, 0, "Up"),
        slot(KEY_ENTER, 0, "Enter"),
        slot(KEY_ESC, 0, "Quit"),
    ],
};

/// One thing the user did.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// A key pressed (releases are not reported).
    Key(u16),
    /// A finger landed on the framebuffer at this point.
    Tap(i32, i32),
}

/// One thing the user did, with the whole touch gesture reported.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// A key pressed (releases are not reported).
    Key(u16),
    Down(i32, i32),
    Move(i32, i32),
    Up(i32, i32),
    /// The kernel dropped events; any gesture in progress is void.
    Cancel,
}

pub struct Glass {
    glass_fd: i32,
    ev_fd: i32,
    x: i32,
    y: i32,
    touch: bool,
    was_touch: bool,
    moved: bool,
}

impl Glass {
    /// Asks for the glass with `layout`. `None`, with the reason on stderr
    /// prefixed by `who`, if the glass or the input device is refused.
    pub fn open(who: &str, layout: &Layout) -> Option<Glass> {
        let glass_fd = open("/dev/glass", O_RDONLY) as i32;
        if glass_fd < 0 {
            err(who, ": no /dev/glass\n");
            return None;
        }
        let _ = ioctl(glass_fd, GLASS_SET_LAYOUT, layout as *const Layout as usize);
        if ioctl(glass_fd, GLASS_GRAPHICS, 1) < 0 {
            err(who, ": glass refused\n");
            close(glass_fd);
            return None;
        }
        let ev_fd = open("/dev/input/event0", O_RDONLY) as i32;
        if ev_fd < 0 {
            err(who, ": no /dev/input/event0\n");
            let _ = ioctl(glass_fd, GLASS_GRAPHICS, 0);
            close(glass_fd);
            return None;
        }
        Some(Glass {
            glass_fd,
            ev_fd,
            x: 0,
            y: 0,
            touch: false,
            was_touch: false,
            moved: false,
        })
    }

    /// Replaces the margin layout; the kernel repaints the slots that changed.
    pub fn set_layout(&self, layout: &Layout) {
        let _ = ioctl(self.glass_fd, GLASS_SET_LAYOUT, layout as *const Layout as usize);
    }

    /// Draws `px` (`w * h` RGB565 pixels) on the panel at (`x`, `y`) in
    /// visible-glass pixels, margins included.
    pub fn blit(&self, x: u16, y: u16, w: u16, h: u16, px: &[u16]) -> bool {
        if px.len() < w as usize * h as usize {
            return false;
        }
        let req = Blit { x, y, w, h, pixels: px.as_ptr() as u32 };
        ioctl(self.glass_fd, GLASS_BLIT, &req as *const Blit as usize) >= 0
    }

    /// Joins seat0 as its foreground group (the desktop shell's first step).
    pub fn join_seat(who: &str) {
        let fd = open("/dev/glass", O_RDONLY) as i32;
        if fd < 0 || ioctl(fd, GLASS_SETCTTY, 0) < 0 {
            err(who, ": could not join seat0\n");
        }
        if fd >= 0 {
            close(fd);
        }
    }

    /// Asks for graphics again after a child gave the glass back, and drops
    /// anything left queued.
    pub fn reclaim(&mut self) {
        let _ = ioctl(self.glass_fd, GLASS_GRAPHICS, 1);
        while self.next().is_some() {}
        self.touch = false;
        self.was_touch = false;
    }

    /// Runs `path` with the NULL-terminated `argv` as a child, waits for it,
    /// and takes the glass back. The child is in this process's foreground
    /// group, so the glass goes to it when it asks for graphics and returns
    /// here when it releases or exits, as a shell hands the terminal to a
    /// program and back. Returns the child's exit status, or the spawn error.
    pub fn run(&mut self, path: &str, argv: *const *const u8) -> i32 {
        let pid = spawn(path, argv);
        let status = if pid < 0 {
            pid as i32
        } else {
            let mut status = 0i32;
            let _ = waitpid(pid as i32, &mut status, 0);
            status
        };
        self.reclaim();
        status
    }

    /// Sleeps until input arrives or `ms` pass.
    pub fn wait(&self, ms: u32) {
        let _ = ioctl(self.ev_fd, INPUT_IOC_WAIT, ms as usize);
    }

    /// The next key press or tap, or `None` once the queue is empty.
    pub fn next(&mut self) -> Option<Input> {
        loop {
            match self.next_event()? {
                Event::Key(c) => return Some(Input::Key(c)),
                Event::Down(x, y) => return Some(Input::Tap(x, y)),
                _ => {}
            }
        }
    }

    /// The next key press or touch event, or `None` once the queue is empty.
    pub fn next_event(&mut self) -> Option<Event> {
        let mut ev = [0u8; 16];
        loop {
            if read(self.ev_fd, &mut ev) != 16 {
                return None;
            }
            let kind = u16::from_le_bytes([ev[8], ev[9]]);
            let code = u16::from_le_bytes([ev[10], ev[11]]);
            let value = i32::from_le_bytes([ev[12], ev[13], ev[14], ev[15]]);
            match (kind, code) {
                (EV_KEY, BTN_TOUCH) => self.touch = value != 0,
                (EV_KEY, c) if value == 1 => return Some(Event::Key(c)),
                (EV_ABS, ABS_X) => {
                    self.x = value;
                    self.moved = true;
                }
                (EV_ABS, ABS_Y) => {
                    self.y = value;
                    self.moved = true;
                }
                (EV_SYN, SYN_DROPPED) => {
                    self.touch = false;
                    self.was_touch = false;
                    return Some(Event::Cancel);
                }
                (EV_SYN, SYN_REPORT) => {
                    let was = self.was_touch;
                    let moved = self.moved;
                    self.was_touch = self.touch;
                    self.moved = false;
                    match (was, self.touch) {
                        (false, true) => return Some(Event::Down(self.x, self.y)),
                        (true, false) => return Some(Event::Up(self.x, self.y)),
                        (true, true) if moved => return Some(Event::Move(self.x, self.y)),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }
}

impl Drop for Glass {
    fn drop(&mut self) {
        let _ = ioctl(self.glass_fd, GLASS_GRAPHICS, 0);
        close(self.ev_fd);
        close(self.glass_fd);
    }
}

fn err(who: &str, msg: &str) {
    let _ = libc::write(2, who.as_bytes());
    let _ = libc::write(2, msg.as_bytes());
}

//! Pure geometry and press tracking for the glass margin buttons.
//!
//! Kept free of driver dependencies so the same hit-testing and gesture rules
//! the kernel runs can be compiled and tested on the host.

/// The 2-pixel black separators between adjacent buttons in a group.
pub const BTN_SEP: i32 = 2;
pub const COL_N: i32 = 5;
pub const BTN_N: i32 = 3;
pub const BTN_RADIUS: i32 = 10;
pub const BTN_BORDER: i32 = 2;

pub const FB_X0: i32 = 45;
pub const FB_Y0: i32 = 45;
pub const FB_W: i32 = 320;
pub const FB_H: i32 = 400;
pub const FB_X1: i32 = FB_X0 + FB_W - 1;
pub const FB_Y1: i32 = FB_Y0 + FB_H - 1;
pub const PANEL_W: i32 = 410;
pub const PANEL_H: i32 = 502;

pub const COL_Y0: i32 = FB_Y0;
pub const COL_Y1: i32 = FB_Y1;
pub const LEFT_X0: i32 = 0;
pub const LEFT_X1: i32 = FB_X0 - 1;
pub const RIGHT_X0: i32 = FB_X1 + 1;
pub const RIGHT_X1: i32 = PANEL_W - 1;
pub const BTN_X0: i32 = FB_X0;
pub const BTN_X1: i32 = FB_X1;
pub const BTN_Y0: i32 = FB_Y1 + 1;
pub const BTN_Y1: i32 = PANEL_H - 1;

/// A slot on the glass margins. `Noop` is any ABCD button or the blank
/// right-column slot: it is a real button for drawing and hit-testing but
/// produces no key and no haptic tap.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MarginButton {
    Next,
    Enter,
    Quit,
    Left,
    Right,
    Up,
    Down,
    Noop,
}

impl MarginButton {
    pub fn is_actionable(self) -> bool {
        !matches!(self, MarginButton::Noop)
    }
}

pub const fn col_slot_y(i: i32) -> i32 {
    COL_Y0 + (i * (COL_Y1 - COL_Y0 + 1)) / COL_N
}

pub const fn btn_slot_x(i: i32) -> i32 {
    BTN_X0 + (i * (BTN_X1 - BTN_X0 + 1)) / BTN_N
}

/// Inclusive y bounds of the face of left/right column slot `s`.
pub const fn col_face_y(s: i32) -> (i32, i32) {
    let g0 = if s == 0 { COL_Y0 } else { col_slot_y(s) + BTN_SEP };
    let g1 = col_slot_y(s + 1) - 1;
    (g0, g1)
}

/// Inclusive x bounds of the face of bottom-strip slot `s`.
pub const fn btn_face_x(s: i32) -> (i32, i32) {
    let g0 = if s == 0 { BTN_X0 } else { btn_slot_x(s) + BTN_SEP };
    let g1 = btn_slot_x(s + 1) - 1;
    (g0, g1)
}

/// Maps a panel point to framebuffer coordinates when it lands inside the
/// 320x400 framebuffer window, or `None` for the margins and status strip.
pub fn fb_point(x: i32, y: i32) -> Option<(i32, i32)> {
    if x >= FB_X0 && x <= FB_X1 && y >= FB_Y0 && y <= FB_Y1 {
        Some((x - FB_X0, y - FB_Y0))
    } else {
        None
    }
}

/// Maps a panel coordinate to the console button face containing it, if any.
///
/// Faces are the slot bounds minus the 2-pixel separators, matching the
/// painted button faces. Gaps, the framebuffer, and the unused top strip are
/// not buttons.
pub fn hit_test(x: i32, y: i32) -> Option<MarginButton> {
    if x >= LEFT_X0 && x <= LEFT_X1 && y >= COL_Y0 && y <= COL_Y1 {
        for s in 0..COL_N {
            let (g0, g1) = col_face_y(s);
            if y >= g0 && y <= g1 {
                return Some(MarginButton::Noop);
            }
        }
        return None;
    }
    if x >= RIGHT_X0 && x <= RIGHT_X1 && y >= COL_Y0 && y <= COL_Y1 {
        for s in 0..COL_N {
            let (g0, g1) = col_face_y(s);
            if y >= g0 && y <= g1 {
                return Some(match s {
                    1 => MarginButton::Left,
                    2 => MarginButton::Right,
                    3 => MarginButton::Up,
                    4 => MarginButton::Down,
                    _ => MarginButton::Noop,
                });
            }
        }
        return None;
    }
    if x >= BTN_X0 && x <= BTN_X1 && y >= BTN_Y0 && y <= BTN_Y1 {
        for s in 0..BTN_N {
            let (g0, g1) = btn_face_x(s);
            if x >= g0 && x <= g1 {
                return Some(match s {
                    0 => MarginButton::Next,
                    1 => MarginButton::Enter,
                    2 => MarginButton::Quit,
                    _ => MarginButton::Noop,
                });
            }
        }
        return None;
    }
    None
}

/// The topmost right-column slot is the console's Hold key: while a finger
/// rests on it the other side-column labels clear.
pub const HOLD_SLOT: i32 = 0;

/// Whether a panel coordinate lands on the Hold button face.
pub fn hold_hit(x: i32, y: i32) -> bool {
    if x < RIGHT_X0 || x > RIGHT_X1 || y < COL_Y0 || y > COL_Y1 {
        return false;
    }
    let (g0, g1) = col_face_y(HOLD_SLOT);
    y >= g0 && y <= g1
}

/// Tracks one touch gesture so only the initial down on a button fires.
///
/// Press reports continue while a finger rests on the glass; holding must not
/// repeat and sliding onto another button must not press it, so a gesture
/// yields at most one button on its first down and nothing until release.
#[derive(Clone, Copy, Debug, Default)]
pub struct TapTracker {
    down: bool,
}

impl TapTracker {
    pub const fn new() -> Self {
        Self { down: false }
    }

    pub fn is_down(&self) -> bool {
        self.down
    }

    /// Feed one press report. Returns the button only for the first report of a
    /// gesture that lands on a button (including a no-op button); subsequent
    /// press reports while held or sliding return None.
    pub fn press(&mut self, x: i32, y: i32) -> Option<MarginButton> {
        if self.down {
            return None;
        }
        self.down = true;
        hit_test(x, y)
    }

    pub fn release(&mut self) {
        self.down = false;
    }
}

// ---- Owner-set layouts ----
//
// A graphics owner of the glass describes the margins itself: for each of the
// thirteen slots, whether it is shown, the key code it sends and the label it
// carries. The kernel only draws and hit-tests. Slots are numbered left column
// top to bottom (0..4), right column top to bottom (5..9), then the bottom
// strip left to right (10..12).

pub const SLOT_COUNT: usize = (2 * COL_N + BTN_N) as usize;
pub const SLOT_LEFT0: usize = 0;
pub const SLOT_RIGHT0: usize = COL_N as usize;
pub const SLOT_BOTTOM0: usize = 2 * COL_N as usize;

/// The slot has a face; without it the slot is black and inert.
pub const SLOT_SHOWN: u16 = 1;
/// Draw the arrow glyph for the slot's key code instead of its label.
pub const SLOT_ARROW: u16 = 2;
/// Fill the face with the accent colour of the console's Hold button.
pub const SLOT_ACCENT: u16 = 4;

/// Longest label, in bytes; the label field is NUL padded.
pub const SLOT_LABEL_MAX: usize = 8;

/// One margin slot as an owner describes it. Wire format of `GLASS_SET_LAYOUT`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Slot {
    /// Linux input key code sent on press and release; 0 is inert.
    pub code: u16,
    pub flags: u16,
    pub label: [u8; SLOT_LABEL_MAX],
}

pub const EMPTY_SLOT: Slot = Slot {
    code: 0,
    flags: 0,
    label: [0; SLOT_LABEL_MAX],
};

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Layout {
    pub slots: [Slot; SLOT_COUNT],
}

pub const EMPTY_LAYOUT: Layout = Layout {
    slots: [EMPTY_SLOT; SLOT_COUNT],
};

impl Slot {
    /// The label up to its first NUL, or empty if it is not printable ASCII.
    pub fn label_str(&self) -> &str {
        let n = self
            .label
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(SLOT_LABEL_MAX);
        let bytes = &self.label[..n];
        if bytes.iter().all(|&b| (0x20..0x7f).contains(&b)) {
            core::str::from_utf8(bytes).unwrap_or("")
        } else {
            ""
        }
    }

    pub fn shown(&self) -> bool {
        self.flags & SLOT_SHOWN != 0
    }
}

/// The slot under a panel point, if it lands on a button face.
pub fn slot_at(x: i32, y: i32) -> Option<usize> {
    if y >= COL_Y0 && y <= COL_Y1 {
        let base = if x >= LEFT_X0 && x <= LEFT_X1 {
            SLOT_LEFT0
        } else if x >= RIGHT_X0 && x <= RIGHT_X1 {
            SLOT_RIGHT0
        } else {
            return None;
        };
        for s in 0..COL_N {
            let (g0, g1) = col_face_y(s);
            if y >= g0 && y <= g1 {
                return Some(base + s as usize);
            }
        }
        return None;
    }
    if x >= BTN_X0 && x <= BTN_X1 && y >= BTN_Y0 && y <= BTN_Y1 {
        for s in 0..BTN_N {
            let (g0, g1) = btn_face_x(s);
            if x >= g0 && x <= g1 {
                return Some(SLOT_BOTTOM0 + s as usize);
            }
        }
    }
    None
}

/// A panel point clamped into framebuffer coordinates, for a touch that began
/// on the framebuffer and slid off it.
pub fn fb_clamp(x: i32, y: i32) -> (i32, i32) {
    (
        (x - FB_X0).clamp(0, FB_W - 1),
        (y - FB_Y0).clamp(0, FB_H - 1),
    )
}

// Linux input event types and codes (include/uapi/linux/input-event-codes.h).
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
pub const KEY_TAB: u16 = 15;
pub const KEY_ENTER: u16 = 28;
pub const KEY_UP: u16 = 103;
pub const KEY_PAGEUP: u16 = 104;
pub const KEY_LEFT: u16 = 105;
pub const KEY_RIGHT: u16 = 106;
pub const KEY_DOWN: u16 = 108;
pub const KEY_PAGEDOWN: u16 = 109;
pub const KEY_POWER: u16 = 116;

/// The arrow a `SLOT_ARROW` slot shows for its key code.
pub fn arrow_for(code: u16) -> Option<u16> {
    match code {
        KEY_LEFT => Some(0x2190),
        KEY_UP => Some(0x2191),
        KEY_RIGHT => Some(0x2192),
        KEY_DOWN => Some(0x2193),
        _ => None,
    }
}

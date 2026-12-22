//! CST9217 capacitive touch controller on the T-Watch Ultra, I2C address 0x1A.
//!
//! The protocol is taken from TinyDesk's `ports/twatchultra/main/touch.c`
//! (and the Escapement TCH-001..TCH-012 notes behind it), not from a datasheet:
//!
//! * Bring-up is four attribute reads taken in command mode, as LilyGo's
//!   SensorLib does it. Enter command mode with the two-byte command
//!   `0xD1 0x01` (two bytes, not three -- sending `0x00 0xD1 0x01` addresses
//!   0x00D1 and is ignored), then read `0xD1FC` (checkcode, top half
//!   `0xCACA`), `0xD1F8` (resolution, little-endian x then y), `0xD204`
//!   (chip type, 0x9217 or 0x9220) and `0xD208` (firmware). Then send
//!   `0xD1 0x09` for normal mode, where reading `0x0002` returns
//!   `0x00 0x09` on a working part.
//! * A report is the 15-byte block at `0xD000`. The whole block must be read,
//!   and every read must be acknowledged with a separate write of
//!   `0xD000 = 0xAB`; without it the controller's buffer never advances and the
//!   same block comes back for ever, so a release is never seen.
//! * A block is a press only if byte 6 is `0xAB`, byte 5's low seven bits give
//!   1 or 2 fingers, and byte 0 is exactly `0x06`. A non-zero count with event
//!   `0x00` is not a touch, and `0x16` is the survivor of a two-finger chord
//!   being promoted into the primary slot, not a fresh press.
//! * Coordinates are `x = (b1 << 4) | (b3 >> 4)`, `y = (b2 << 4) | (b3 & 0x0F)`
//!   and are already panel coordinates over the 410x502 glass.
//! * The controller emits no release event, so a release is inferred from
//!   reports stopping for `RELEASE_MS`.
//!
//! The INT line is GPIO 12 (active low, open-drain with the pad's pull-up).
//! A falling-edge GPIO interrupt wakes the touch task through `EVENT_TOUCH`,
//! and polling at 20 ms while a finger is down and 50 ms at rest remains the
//! fallback, matching TinyDesk's interrupt-plus-poll design. The poll task
//! updates the shared state; `/dev/touch0` exposes the status and last point,
//! and the `touchpad` userland command reads it.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use esp_hal::delay::Delay;
use esp_hal::handler;
use esp_println::println;

use crate::arch::xtensa::sync::Mutex;
use crate::drivers::margins_geom::{MarginButton, TapTracker};
use crate::drivers::touch_report::{self, ACK_BYTE, REPORT_LEN};
use crate::prelude::*;

pub const ADDR: u8 = 0x1A;

const REG_CMD: u8 = 0xD1;
const CMD_MODE: u8 = 0x01;
const NORMAL_MODE: u8 = 0x09;

const REG_CHECKCODE: u16 = 0xD1FC;
const REG_RESOLUTION: u16 = 0xD1F8;
const REG_CHIPTYPE: u16 = 0xD204;
const REG_FWVERSION: u16 = 0xD208;
const REG_PROBE_MODE: u16 = 0x0002;

const REPORT_ADDR: u16 = 0xD000;

const CHECKCODE_MASK: u32 = 0xFFFF_0000;
const CHECKCODE_ID: u32 = 0xCACA_0000;
const CHIP_9217: u16 = 0x9217;
const CHIP_9220: u16 = 0x9220;

/// A pressed finger that stops reporting is released after this, because the
/// controller never sends a release event. While a finger is held still the
/// controller keeps producing press reports at a slow cadence, so the timeout
/// has to sit above that cadence or each held report looks like a new touch;
/// 100 ms is the value TinyDesk uses and tolerates the held-report gaps.
const RELEASE_MS: u64 = 100;
const ACTIVE_MS: u64 = 20;
const IDLE_MS: u64 = 50;

/// Set by the GPIO 12 falling-edge ISR so a report is serviced without waiting
/// for the next poll tick. The poll timeout remains the fallback, as in TinyDesk.
static IRQ_PENDING: AtomicBool = AtomicBool::new(false);
static IRQ_COUNT: AtomicU32 = AtomicU32::new(0);

pub const TOUCH_IOC_STATUS: u32 = 0x4901;
pub const TOUCH_IOC_CLEAR: u32 = 0x4902;
pub const TOUCH_IOC_LAST: u32 = 0x4903;
pub const TOUCH_IOC_POINTS: u32 = 0x4904;
/// Enter or leave launcher app mode for the calling root process: arg 1
/// parks the console/network and repaints the margins with the Files app
/// labels, arg 0 restores the main chrome. Root only.
pub const TOUCH_IOC_APP_MODE: u32 = 0x4905;
/// Pops the next accepted margin button while app mode is active. Returns one
/// of the `BUTTON_*` codes, or 0 when the queue is empty or the caller does
/// not own app or home mode.
pub const TOUCH_IOC_APP_BUTTON: u32 = 0x4906;
/// Enter or leave launcher home mode for the calling root process: arg 1
/// makes the caller the home screen (claims the framebuffer and margin buttons
/// with the PgUp/PgDn/Up/Enter/Quit labels while the status strip, GNSS and
/// network keep running), arg 0 restores the main chrome and panel console.
/// Root only.
pub const TOUCH_IOC_HOME_MODE: u32 = 0x4907;
/// Pops the next fresh touch-down that landed inside the 320x400 framebuffer
/// while app or home mode is active, as `TAP_PRESENT | x << 10 | y` in
/// framebuffer coordinates, or 0 when the queue is empty or the caller does
/// not own app or home mode.
pub const TOUCH_IOC_APP_TAP: u32 = 0x4908;
pub const BUTTON_NONE: usize = 0;
pub const BUTTON_NEXT: usize = 1;
pub const BUTTON_ENTER: usize = 2;
pub const BUTTON_QUIT: usize = 3;
pub const BUTTON_LEFT: usize = 4;
pub const BUTTON_RIGHT: usize = 5;
pub const BUTTON_UP: usize = 6;
pub const BUTTON_DOWN: usize = 7;

/// Current touch points for `TOUCH_IOC_POINTS`, in panel coordinates.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TouchPoints {
    pub count: u32,
    pub x: [i32; 2],
    pub y: [i32; 2],
}

struct TouchState {
    ready: bool,
    checkcode: u32,
    max_x: u16,
    max_y: u16,
    chip_type: u16,
    fw: u32,
    mode: u8,
    reads: u32,
    reports: u32,
    presses: u32,
    releases: u32,
    tap: TapTracker,
    count: u8,
    x: i32,
    y: i32,
    x1: i32,
    y1: i32,
    last_ms: u64,
    last_block: [u8; REPORT_LEN],
    last_error: bool,
    pending: [MarginButton; 8],
    pending_head: u8,
    pending_tail: u8,
    taps: [(i16, i16); 4],
    tap_head: u8,
    tap_tail: u8,
    /// The gesture as a layout owner sees it on `/dev/input/event0`.
    ev: EvGesture,
}

/// What the current gesture is sending to `/dev/input/event0`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EvGesture {
    None,
    /// A finger on the framebuffer, last reported at this point, for the
    /// input generation it began in.
    Touch { x: i32, y: i32, gen: u32 },
    /// A margin slot's key held down.
    Key { code: u16, gen: u32 },
}

/// One thing for the touch task to hand to the input queue once its own lock
/// is released.
#[derive(Clone, Copy)]
enum EvEmit {
    None,
    Down(i32, i32),
    Move(i32, i32),
    Up,
    Key(u16, i32),
}

impl EvEmit {
    fn send(self) {
        match self {
            EvEmit::None => {}
            EvEmit::Down(x, y) => crate::drivers::input::touch_down(x, y),
            EvEmit::Move(x, y) => crate::drivers::input::touch_move(x, y),
            EvEmit::Up => crate::drivers::input::touch_up(),
            EvEmit::Key(code, v) => crate::drivers::input::key(code, v),
        }
    }
}

impl TouchState {
    const fn new() -> Self {
        Self {
            ready: false,
            checkcode: 0,
            max_x: 0,
            max_y: 0,
            chip_type: 0,
            fw: 0,
            mode: 0,
            reads: 0,
            reports: 0,
            presses: 0,
            releases: 0,
            tap: TapTracker::new(),
            count: 0,
            x: -1,
            y: -1,
            x1: -1,
            y1: -1,
            last_ms: 0,
            last_block: [0; REPORT_LEN],
            last_error: false,
            pending: [MarginButton::Noop; 8],
            pending_head: 0,
            pending_tail: 0,
            taps: [(0, 0); 4],
            tap_head: 0,
            tap_tail: 0,
            ev: EvGesture::None,
        }
    }

    /// Ends the event gesture on a release. The release is sent only if the
    /// glass has not changed hands since the gesture began.
    fn end_ev(&mut self) -> EvEmit {
        let gen = crate::drivers::input::generation();
        let e = match self.ev {
            EvGesture::Touch { gen: g, .. } if g == gen => EvEmit::Up,
            EvGesture::Key { code, gen: g } if g == gen => EvEmit::Key(code, 0),
            _ => EvEmit::None,
        };
        self.ev = EvGesture::None;
        e
    }

    fn queue_tap(&mut self, fx: i32, fy: i32) {
        let len = self.taps.len() as u8;
        if self.tap_tail.wrapping_sub(self.tap_head) < len {
            let slot = (self.tap_tail % len) as usize;
            self.taps[slot] = (fx as i16, fy as i16);
            self.tap_tail = self.tap_tail.wrapping_add(1);
        }
    }

    fn pop_tap(&mut self) -> Option<(i32, i32)> {
        if self.tap_head == self.tap_tail {
            return None;
        }
        let len = self.taps.len() as u8;
        let slot = (self.tap_head % len) as usize;
        let (fx, fy) = self.taps[slot];
        self.tap_head = self.tap_head.wrapping_add(1);
        Some((fx as i32, fy as i32))
    }

    fn queue_button(&mut self, button: MarginButton) {
        let len = self.pending.len() as u8;
        if self.pending_tail.wrapping_sub(self.pending_head) < len {
            let slot = (self.pending_tail % len) as usize;
            self.pending[slot] = button;
            self.pending_tail = self.pending_tail.wrapping_add(1);
        }
    }

    fn pop_button(&mut self) -> Option<MarginButton> {
        if self.pending_head == self.pending_tail {
            return None;
        }
        let len = self.pending.len() as u8;
        let slot = (self.pending_head % len) as usize;
        let button = self.pending[slot];
        self.pending_head = self.pending_head.wrapping_add(1);
        Some(button)
    }
}

static STATE: Mutex<TouchState> = Mutex::new(TouchState::new());

fn cmd(hi: u8, lo: u8) -> KResult<()> {
    crate::drivers::i2c::write(ADDR, &[hi, lo])
}

fn wr(reg: u16, val: u8) -> KResult<()> {
    crate::drivers::i2c::write(ADDR, &[(reg >> 8) as u8, reg as u8, val])
}

/// Reads `buf.len()` bytes from register `reg` in one repeated-start
/// transaction.
fn rd(reg: u16, buf: &mut [u8]) -> KResult<()> {
    crate::drivers::i2c::write_read(ADDR, &[(reg >> 8) as u8, reg as u8], buf)
}

fn le32(b: &[u8]) -> u32 {
    (b[3] as u32) << 24 | (b[2] as u32) << 16 | (b[1] as u32) << 8 | b[0] as u32
}

/// Touch INT line: GPIO 12, active low, open-drain with the pad's pull-up.
const INT_PIN: u8 = 12;

/// GPIO 12 falling-edge ISR. Does no I2C: it acknowledges the GPIO latch, marks
/// a report pending, and wakes the touch task through the scheduler event so
/// `preempt_switch` can run it on return from the interrupt.
#[handler(priority = esp_hal::interrupt::Priority::Priority1)]
fn touch_gpio_isr() {
    unsafe {
        let gpio = &*esp32s3::GPIO::PTR;
        gpio.status_w1tc()
            .write(|w| w.bits(1u32 << INT_PIN));
    }
    IRQ_PENDING.store(true, Ordering::Release);
    IRQ_COUNT.fetch_add(1, Ordering::Relaxed);
    crate::scheduler::wake_event(crate::scheduler::EVENT_TOUCH);
    crate::scheduler::set_need_resched();
}

/// Arms the GPIO 12 falling-edge interrupt used to wake the poll task.
fn arm_int_irq() -> bool {
    let gpio = unsafe { &*esp32s3::GPIO::PTR };
    gpio.status_w1tc()
        .write(|w| unsafe { w.bits(1u32 << INT_PIN) });
    gpio.pin(INT_PIN as usize).modify(|_, w| unsafe {
        // 2 = falling edge, int_ena bit 0 = CPU interrupt enable.
        w.int_type().bits(2);
        w.int_ena().bits(1);
        w.wakeup_enable().bit(false)
    });
    unsafe {
        esp_hal::interrupt::bind_interrupt(
            esp_hal::peripherals::Interrupt::GPIO,
            touch_gpio_isr.handler(),
        );
    }
    esp_hal::interrupt::enable(
        esp_hal::peripherals::Interrupt::GPIO,
        esp_hal::interrupt::Priority::Priority1,
    )
    .is_ok()
}

/// Brings up the controller. Returns false when it does not answer, reports a
/// bad checkcode or chip type, or has no firmware.
pub fn init() -> bool {
    let delay = Delay::new();
    if cmd(REG_CMD, CMD_MODE).is_err() {
        println!("[touch] no answer at {:#04x}", ADDR);
        return false;
    }
    delay.delay_millis(10);

    let mut b = [0u8; 8];
    if rd(REG_CHECKCODE, &mut b[..4]).is_err() {
        println!("[touch] 0xD1FC checkcode did not read");
        return false;
    }
    let checkcode = le32(&b[..4]);
    if checkcode & CHECKCODE_MASK != CHECKCODE_ID {
        println!("[touch] bad checkcode {:#010x}", checkcode);
        return false;
    }

    let (max_x, max_y) = if rd(REG_RESOLUTION, &mut b[..4]).is_ok() {
        (
            (b[1] as u16) << 8 | b[0] as u16,
            (b[3] as u16) << 8 | b[2] as u16,
        )
    } else {
        (0, 0)
    };

    if rd(REG_CHIPTYPE, &mut b[..4]).is_err() {
        println!("[touch] 0xD204 chip type did not read");
        return false;
    }
    let chip_type = (b[3] as u16) << 8 | b[2] as u16;
    if chip_type != CHIP_9217 && chip_type != CHIP_9220 {
        println!("[touch] unexpected chip type {:#06x}", chip_type);
        return false;
    }

    if rd(REG_FWVERSION, &mut b[..8]).is_err() {
        println!("[touch] 0xD208 firmware did not read");
        return false;
    }
    let fw = le32(&b[..4]);
    if fw == 0xa5a5_a5a5 {
        println!("[touch] controller reports no firmware");
        return false;
    }

    if cmd(REG_CMD, NORMAL_MODE).is_err() {
        println!("[touch] could not enter normal mode");
        return false;
    }
    delay.delay_millis(10);
    let mut mb = [0u8; 2];
    let mode = if rd(REG_PROBE_MODE, &mut mb).is_ok() {
        mb[1]
    } else {
        0
    };
    if mode != NORMAL_MODE {
        println!("[touch] mode {:#04x}, wanted {:#04x}", mode, NORMAL_MODE);
    }

    // The INT line is open-drain and needs the internal pull-up before it can
    // be trusted. TinyDesk's initTouch() configures it INPUT_PULLUP for the
    // same reason. Then arm the falling-edge GPIO interrupt so the poll task
    // wakes immediately rather than at the next tick; polling remains the
    // fallback if the line is lost.
    let int_ok = crate::drivers::gpio::input_pullup(INT_PIN).is_ok();
    let irq_ok = int_ok && arm_int_irq();

    let mut st = STATE.lock();
    st.ready = true;
    st.checkcode = checkcode;
    st.max_x = max_x;
    st.max_y = max_y;
    st.chip_type = chip_type;
    st.fw = fw;
    st.mode = mode;
    drop(st);

    println!(
        "[touch] CST{:#06x} {}x{} fw{:#010x} mode={:#04x} int={} irq={} at {:#04x}",
        chip_type, max_x, max_y, fw, mode, int_ok, irq_ok, ADDR
    );
    true
}

pub fn is_ready() -> bool {
    STATE.lock().ready
}

/// Polls the controller once and updates the shared state.
pub fn service() {
    let mut b = [0u8; REPORT_LEN];
    let got = rd(REPORT_ADDR, &mut b).is_ok();
    if got {
        // Acknowledge every block, press or not: the controller's buffer does
        // not advance until this write lands.
        let _ = wr(REPORT_ADDR, ACK_BYTE);
    }

    let now = crate::arch::xtensa::timer::uptime_ms();
    let mut st = STATE.lock();
    let mut haptic_press = false;
    let mut emu_vol_tap = false;
    let mut emu_state_tap: u8 = 0;
    st.last_error = !got;
    if !got {
        let mut emit = EvEmit::None;
        if st.count > 0 && now.wrapping_sub(st.last_ms) >= RELEASE_MS {
            st.tap.release();
            st.count = 0;
            st.releases = st.releases.saturating_add(1);
            emit = st.end_ev();
        }
        drop(st);
        emit.send();
        return;
    }
    st.reads = st.reads.saturating_add(1);
    st.last_block = b;

    let r = touch_report::decode(&b);
    let app_now = crate::drivers::wifi::launcher_owns_glass();
    let emu_now = crate::drivers::wifi::emu_mode() && !app_now;
    let gfx_now = crate::drivers::glass::kind() == crate::drivers::glass::KIND_GFX;
    let mut hold_now = false;
    let mut emit = EvEmit::None;
    if r.contact {
        let prev_n = st.count;
        let first_down = prev_n == 0;
        let hit = if first_down {
            st.tap.press(r.x[0], r.y[0])
        } else {
            None
        };
        st.x = r.x[0];
        st.y = r.y[0];
        if r.count >= 2 {
            st.x1 = r.x[1];
            st.y1 = r.y[1];
        }
        st.count = r.count;
        st.last_ms = now;
        st.reports = st.reports.saturating_add(1);
        if first_down {
            st.presses = st.presses.saturating_add(1);
        }

        let emu = emu_now;
        if !app_now {
            for i in 0..r.count as usize {
                if crate::drivers::margins_geom::emu_hold_hit(r.x[i], r.y[i]) {
                    hold_now = true;
                }
            }
        }
        if gfx_now {
            // A layout owner gets the whole gesture: a slot's key while the
            // finger is down, or touch down, moves and up on the framebuffer.
            let gen = crate::drivers::input::generation();
            if first_down {
                if let Some(slot) = crate::drivers::margins_geom::slot_at(r.x[0], r.y[0]) {
                    let code = crate::drivers::glass::slot_code(slot);
                    if code != 0 {
                        st.ev = EvGesture::Key { code, gen };
                        emit = EvEmit::Key(code, 1);
                        haptic_press = true;
                    }
                } else if let Some((fx, fy)) = crate::drivers::margins_geom::fb_point(r.x[0], r.y[0]) {
                    st.ev = EvGesture::Touch { x: fx, y: fy, gen };
                    emit = EvEmit::Down(fx, fy);
                }
            } else if let EvGesture::Touch { x, y, gen: g } = st.ev {
                let (fx, fy) = crate::drivers::margins_geom::fb_clamp(r.x[0], r.y[0]);
                if g == gen && (fx, fy) != (x, y) {
                    st.ev = EvGesture::Touch { x: fx, y: fy, gen: g };
                    emit = EvEmit::Move(fx, fy);
                }
            }
        } else if first_down && app_now {
            if let Some((fx, fy)) = crate::drivers::margins_geom::fb_point(r.x[0], r.y[0]) {
                st.queue_tap(fx, fy);
            }
        }
        if first_down {
            if emu
                && crate::drivers::margins_geom::emu_volume_hit(r.x[0], r.y[0])
            {
                emu_vol_tap = true;
            }
            if let Some(button) = hit.filter(|_| !gfx_now) {
                let emu_margin = emu
                    && crate::drivers::margins_geom::emu_right_button(r.x[0], r.y[0]).is_some();
                if button.is_actionable()
                    && !(emu
                        && (crate::drivers::margins_geom::hidden_in_emu(button) || emu_margin))
                {
                    st.queue_button(button);
                    if app_now {
                        haptic_press = true;
                    }
                }
            }
        }
        // A finger arriving while another is already down is a new control
        // press; the frame stays multi-touch so a second finger can land on A
        // or B while the d-pad is held.
        if !emu && !app_now && r.count > prev_n {
            for i in prev_n as usize..r.count as usize {
                if crate::drivers::margins_geom::emu_hold_hit(r.x[i], r.y[i]) {
                    haptic_press = true;
                }
            }
        }
        if emu && r.count > prev_n {
            for i in 0..r.count as usize {
                let x = r.x[i];
                let y = r.y[i];
                if crate::drivers::gamepad_geom::hit_test(x, y).is_some()
                    || crate::drivers::margins_geom::emu_right_button(x, y).is_some()
                    || crate::drivers::margins_geom::emu_hold_hit(x, y)
                    || crate::drivers::margins_geom::emu_state_hit(x, y)
                {
                    haptic_press = true;
                }
                if i >= prev_n as usize && crate::drivers::margins_geom::emu_state_hit(x, y) {
                    emu_state_tap = if hold_now {
                        crate::drivers::wifi::EMU_STATE_SAVE
                    } else {
                        crate::drivers::wifi::EMU_STATE_LOAD
                    };
                }
            }
        }
    } else if st.count > 0 {
        if r.idle || (r.valid && r.fingers == 0) || now.wrapping_sub(st.last_ms) >= RELEASE_MS {
            st.tap.release();
            st.count = 0;
            st.releases = st.releases.saturating_add(1);
            emit = st.end_ev();
        }
    }
    drop(st);
    emit.send();
    if !app_now {
        crate::drivers::margins::set_hold(hold_now, emu_now);
    }
    if emu_vol_tap {
        crate::drivers::margins::cycle_emu_volume();
        haptic_press = true;
    }
    if emu_state_tap != 0 {
        crate::drivers::wifi::request_emu_state(emu_state_tap);
    }
    if haptic_press {
        let _ = crate::drivers::haptic::tap();
    }
}

/// Poll task. A falling edge on INT wakes it immediately through the GPIO
/// interrupt. While a finger is down the task also reads on its 20 ms timeout:
/// the controller has no release event and reports a lifted finger only as an
/// all-0xFF idle block on the next read, so waiting for INT or a stale timeout
/// holds a press 100-160 ms too long (TinyDesk's Zelda overworld overshoot).
/// At rest reads stay gated on INT, because repeated idle NACKs wedge esp-hal's
/// blocking I2C driver.
pub fn task(_arg: usize) {
    loop {
        let seen = crate::scheduler::event_generation(crate::scheduler::EVENT_TOUCH);
        let irq = IRQ_PENDING.swap(false, Ordering::AcqRel);
        let asserted = crate::drivers::gpio::read(INT_PIN).map(|v| !v).unwrap_or(false);
        let down = STATE.lock().count > 0;
        if irq || asserted || down {
            service();
        }
        // Accepted presses are dispatched immediately so a margin button does
        // not wait for the panel task's next poll, and the haptic click lands
        // with the key press.
        if !crate::drivers::wifi::launcher_owns_glass() {
            while let Some(button) = take_button() {
                crate::drivers::panelterm::margin_button_pressed(button);
            }
        }
        let down = STATE.lock().count > 0;
        let _ = crate::scheduler::wait_event_timeout(
            crate::scheduler::EVENT_TOUCH,
            seen,
            if down { ACTIVE_MS } else { IDLE_MS },
        );
    }
}

/// Last point as `(down, x, y)` in panel coordinates, or `None` if no press
/// has been seen yet.
pub fn last_point() -> Option<(bool, i32, i32)> {
    let st = STATE.lock();
    if st.x < 0 || st.y < 0 {
        None
    } else {
        Some((st.count > 0, st.x, st.y))
    }
}

/// Pops the next margin button accepted from a fresh touch-down, if any.
pub fn take_button() -> Option<MarginButton> {
    STATE.lock().pop_button()
}

/// Drops every queued margin button and framebuffer tap, used when app mode
/// starts or ends so presses from one owner never reach the next.
pub fn clear_pending_buttons() {
    let mut st = STATE.lock();
    st.pending_head = 0;
    st.pending_tail = 0;
    st.tap_head = 0;
    st.tap_tail = 0;
}

/// Wire code a launcher app receives for an accepted margin button.
fn button_code(button: MarginButton) -> usize {
    match button {
        MarginButton::Next => BUTTON_NEXT,
        MarginButton::Enter => BUTTON_ENTER,
        MarginButton::Quit => BUTTON_QUIT,
        MarginButton::Left => BUTTON_LEFT,
        MarginButton::Right => BUTTON_RIGHT,
        MarginButton::Up => BUTTON_UP,
        MarginButton::Down => BUTTON_DOWN,
        MarginButton::Noop => BUTTON_NONE,
    }
}

fn status_text() -> String {
    let st = STATE.lock();
    let mut hex = alloc::string::String::new();
    for (i, byte) in st.last_block.iter().enumerate() {
        if i > 0 {
            hex.push(' ');
        }
        hex.push_str(&alloc::format!("{:02x}", byte));
    }
    alloc::format!(
        "touch_addr: {:#04x}\ntouch_ready: {}\ntouch_chip: {:#06x}\ntouch_fw: {:#010x}\ntouch_checkcode: {:#010x}\ntouch_res: {}x{}\ntouch_mode: {:#04x}\ntouch_irqs: {}\ntouch_reads: {}\ntouch_reports: {}\ntouch_presses: {}\ntouch_releases: {}\ntouch_down: {}\ntouch_count: {}\ntouch_x: {}\ntouch_y: {}\ntouch_last_ms: {}\ntouch_last_error: {}\ntouch_last_block: {}\n",
        ADDR,
        st.ready,
        st.chip_type,
        st.fw,
        st.checkcode,
        st.max_x,
        st.max_y,
        st.mode,
        IRQ_COUNT.load(Ordering::Relaxed),
        st.reads,
        st.reports,
        st.presses,
        st.releases,
        st.count > 0,
        st.count,
        st.x,
        st.y,
        st.last_ms,
        st.last_error,
        hex,
    )
}

pub fn clear_counters() {
    let mut st = STATE.lock();
    st.reads = 0;
    st.reports = 0;
    st.presses = 0;
    st.releases = 0;
}

pub struct TouchDevice;

impl crate::vfs::devfs::Device for TouchDevice {
    fn read(&self, off: u64, buf: &mut [u8]) -> KResult<usize> {
        let s = status_text();
        let bytes = s.as_bytes();
        let off = off as usize;
        if off >= bytes.len() {
            return Ok(0);
        }
        let avail = &bytes[off..];
        let n = buf.len().min(avail.len());
        buf[..n].copy_from_slice(&avail[..n]);
        Ok(n)
    }

    fn write(&self, _off: u64, buf: &[u8]) -> KResult<usize> {
        let cmd = core::str::from_utf8(buf).map_err(|_| KError::InvalidArgument)?;
        match cmd.trim() {
            "clear" => {
                clear_counters();
                Ok(buf.len())
            }
            _ => Err(KError::InvalidArgument),
        }
    }

    fn ioctl(&self, cmd: u32, arg: usize) -> KResult<usize> {
        match cmd {
            TOUCH_IOC_STATUS => Ok(status_text().len()),
            TOUCH_IOC_CLEAR => {
                clear_counters();
                Ok(0)
            }
            TOUCH_IOC_LAST => match last_point() {
                // 10 bits per coordinate covers the 410x502 glass.
                Some((down, x, y)) => Ok(((down as usize) << 20)
                    | (((x as usize) & 0x3FF) << 10)
                    | ((y as usize) & 0x3FF)),
                None => Ok(usize::MAX),
            },
            TOUCH_IOC_POINTS => {
                crate::syscall::handler::validate_user(
                    arg,
                    core::mem::size_of::<TouchPoints>(),
                )?;
                let st = STATE.lock();
                let tp = TouchPoints {
                    count: st.count as u32,
                    x: [st.x, st.x1],
                    y: [st.y, st.y1],
                };
                drop(st);
                unsafe {
                    core::ptr::write_volatile(arg as *mut TouchPoints, tp);
                }
                Ok(0)
            }
            TOUCH_IOC_APP_MODE => {
                if crate::scheduler::process::caller_creds().0 != 0 {
                    return Err(KError::PermissionDenied);
                }
                if arg != 0 {
                    crate::drivers::wifi::enter_app_mode()?;
                } else {
                    crate::drivers::wifi::leave_app_mode()?;
                }
                clear_pending_buttons();
                Ok(0)
            }
            TOUCH_IOC_HOME_MODE => {
                if crate::scheduler::process::caller_creds().0 != 0 {
                    return Err(KError::PermissionDenied);
                }
                if arg != 0 {
                    crate::drivers::wifi::enter_home_mode()?;
                } else {
                    crate::drivers::wifi::leave_home_mode()?;
                }
                clear_pending_buttons();
                Ok(0)
            }
            TOUCH_IOC_APP_BUTTON => {
                if !crate::drivers::wifi::app_owned_by_current() {
                    return Ok(BUTTON_NONE);
                }
                let b = STATE.lock().pop_button().unwrap_or(MarginButton::Noop);
                Ok(button_code(b))
            }
            TOUCH_IOC_APP_TAP => {
                if !crate::drivers::wifi::app_owned_by_current() {
                    return Ok(0);
                }
                match STATE.lock().pop_tap() {
                    Some((fx, fy)) => Ok(crate::drivers::margins_geom::tap_code(fx, fy)),
                    None => Ok(0),
                }
            }
            _ => Err(KError::NotSupported),
        }
    }
}

pub fn devfs_device() -> Arc<dyn crate::vfs::devfs::Device> {
    Arc::new(TouchDevice)
}

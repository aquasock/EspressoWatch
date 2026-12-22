//! `/dev/input/event0`: the glass's input as Linux input events.
//!
//! One queue, for whichever process owns the glass as a graphics owner (see
//! `glass`). Records are Linux `struct input_event` on a 32-bit machine: a
//! seconds/microseconds timestamp, then type, code and value. Margin slots
//! send the key code their owner gave them (press 1, release 0); a touch on the
//! framebuffer is the evdev single-touch protocol, `ABS_X`/`ABS_Y` in
//! framebuffer pixels with `BTN_TOUCH` 1 on the way down and 0 on the way up,
//! each group closed by `SYN_REPORT`. The power key is `KEY_POWER`.
//!
//! The queue is cleared whenever the glass changes hands, so one owner never
//! reads another's input. When it overflows it is cleared and a `SYN_DROPPED`
//! is queued, as evdev does, so a reader knows to resynchronise.
//!
//! `read()` returns whole events and never blocks: with nothing queued, or for
//! a caller that does not own the glass, it fails with `EAGAIN`. There is no
//! `poll()`, so `INPUT_IOC_WAIT` stands in for it: it blocks until an event is
//! queued or the timeout passes and returns the number queued.

use core::sync::atomic::{AtomicU32, Ordering};

use crate::arch::xtensa::sync::Mutex;
use crate::drivers::margins_geom::{
    ABS_X, ABS_Y, BTN_TOUCH, EV_ABS, EV_KEY, EV_SYN, SYN_DROPPED, SYN_REPORT,
};
use crate::prelude::*;

/// Blocks until an event is queued for the caller or `arg` milliseconds pass;
/// returns how many are queued (0 on timeout).
pub const INPUT_IOC_WAIT: u32 = 0x4501;

const CAP: usize = 64;
const EVENT_SIZE: usize = 16;

#[derive(Clone, Copy)]
struct Event {
    ms: u32,
    kind: u16,
    code: u16,
    value: i32,
}

const NONE: Event = Event {
    ms: 0,
    kind: 0,
    code: 0,
    value: 0,
};

struct Queue {
    ev: [Event; CAP],
    head: usize,
    len: usize,
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue {
    ev: [NONE; CAP],
    head: 0,
    len: 0,
});

/// Bumped by every `clear`, so a gesture that began for one owner does not send
/// its release to the next.
static GENERATION: AtomicU32 = AtomicU32::new(0);

pub fn generation() -> u32 {
    GENERATION.load(Ordering::Acquire)
}

/// Drops everything queued; called when the glass changes hands.
pub fn clear() {
    let mut q = QUEUE.lock();
    q.head = 0;
    q.len = 0;
    GENERATION.fetch_add(1, Ordering::AcqRel);
}

fn push_locked(q: &mut Queue, kind: u16, code: u16, value: i32) {
    let ms = crate::arch::xtensa::timer::uptime_ms() as u32;
    if q.len == CAP {
        q.head = 0;
        q.len = 0;
        q.ev[0] = Event {
            ms,
            kind: EV_SYN,
            code: SYN_DROPPED,
            value: 0,
        };
        q.len = 1;
    }
    let i = (q.head + q.len) % CAP;
    q.ev[i] = Event {
        ms,
        kind,
        code,
        value,
    };
    q.len += 1;
}

fn push_group(events: &[(u16, u16, i32)]) {
    {
        let mut q = QUEUE.lock();
        for &(k, c, v) in events {
            push_locked(&mut q, k, c, v);
        }
        push_locked(&mut q, EV_SYN, SYN_REPORT, 0);
    }
    crate::scheduler::wake_event(crate::scheduler::EVENT_INPUT);
}

/// A key press (`value` 1) or release (0).
pub fn key(code: u16, value: i32) {
    if code != 0 {
        push_group(&[(EV_KEY, code, value)]);
    }
}

/// A key pressed and released at once, for the power key.
pub fn key_tap(code: u16) {
    key(code, 1);
    key(code, 0);
}

/// A finger landing on the framebuffer at `(x, y)`.
pub fn touch_down(x: i32, y: i32) {
    push_group(&[
        (EV_ABS, ABS_X, x),
        (EV_ABS, ABS_Y, y),
        (EV_KEY, BTN_TOUCH, 1),
    ]);
}

/// The finger moving to `(x, y)`.
pub fn touch_move(x: i32, y: i32) {
    push_group(&[(EV_ABS, ABS_X, x), (EV_ABS, ABS_Y, y)]);
}

/// The finger lifting.
pub fn touch_up() {
    push_group(&[(EV_KEY, BTN_TOUCH, 0)]);
}

fn caller_owns() -> bool {
    match crate::scheduler::process::get_current_pid() {
        Some(pid) => {
            crate::drivers::glass::kind() == crate::drivers::glass::KIND_GFX
                && crate::drivers::glass::owner() == pid
        }
        None => false,
    }
}

fn queued() -> usize {
    QUEUE.lock().len
}

struct InputDevice;

impl crate::vfs::devfs::Device for InputDevice {
    fn read(&self, _off: u64, buf: &mut [u8]) -> KResult<usize> {
        if buf.len() < EVENT_SIZE {
            return Err(KError::InvalidArgument);
        }
        if !caller_owns() {
            return Err(KError::WouldBlock);
        }
        let mut n = 0usize;
        let mut q = QUEUE.lock();
        while q.len > 0 && n + EVENT_SIZE <= buf.len() {
            let e = q.ev[q.head];
            q.head = (q.head + 1) % CAP;
            q.len -= 1;
            let out = &mut buf[n..n + EVENT_SIZE];
            out[0..4].copy_from_slice(&(e.ms / 1000).to_le_bytes());
            out[4..8].copy_from_slice(&((e.ms % 1000) * 1000).to_le_bytes());
            out[8..10].copy_from_slice(&e.kind.to_le_bytes());
            out[10..12].copy_from_slice(&e.code.to_le_bytes());
            out[12..16].copy_from_slice(&e.value.to_le_bytes());
            n += EVENT_SIZE;
        }
        drop(q);
        if n == 0 {
            Err(KError::WouldBlock)
        } else {
            Ok(n)
        }
    }

    fn write(&self, _off: u64, _buf: &[u8]) -> KResult<usize> {
        Err(KError::NotSupported)
    }

    fn ioctl(&self, cmd: u32, arg: usize) -> KResult<usize> {
        match cmd {
            INPUT_IOC_WAIT => {
                let deadline = crate::arch::xtensa::timer::uptime_ms() + arg as u64;
                loop {
                    let seen = crate::scheduler::event_generation(crate::scheduler::EVENT_INPUT);
                    if caller_owns() {
                        let n = queued();
                        if n > 0 {
                            return Ok(n);
                        }
                    }
                    let now = crate::arch::xtensa::timer::uptime_ms();
                    if now >= deadline {
                        return Ok(0);
                    }
                    let _ = crate::scheduler::wait_event_timeout(
                        crate::scheduler::EVENT_INPUT,
                        seen,
                        deadline - now,
                    );
                }
            }
            _ => Err(KError::NotSupported),
        }
    }
}

pub fn devfs_device() -> Arc<dyn crate::vfs::devfs::Device> {
    Arc::new(InputDevice)
}

//! Who owns the glass.
//!
//! The panel is seat0, and it is owned the way a terminal is: by the foreground
//! process group of the seat0 session (`PANEL_SESSION`). A shell hands the glass
//! to a job with the `tcsetpgrp` it already calls for `^C`, and a desktop shell
//! such as the Launcher joins seat0 with [`GLASS_SETCTTY`], the way a display
//! server acquires its virtual terminal. Nothing here knows which program is the
//! home screen and which is an app.
//!
//! Drawing is a second, separate claim, like Linux `KDSETMODE`: a process asks
//! for graphics, holds it until it releases it or exits, and while it holds it
//! the console does not draw. The glass is shown by the most recent graphics
//! holder in seat0's foreground group. Three states follow:
//!
//! - graphics: a holder is in the foreground group (or holds an explicit take);
//!   it owns the framebuffer, the margin buttons and screen taps.
//! - frozen: the foreground group is alive but holds no graphics while another
//!   process does, for example `gbc-menu`'s shell between the picker and the
//!   game. The last frame stays and nobody gets input, so the console does not
//!   flash between two graphics programs.
//! - text: nobody holds graphics, or the foreground group is gone. The panel
//!   console draws. An owner that dies without anyone taking the glass back
//!   falls here rather than to some other program.
//!
//! A root process in another session (serial, SSH, rnsh) asking for graphics
//! takes the glass explicitly, the `chvt`/`openvt` case: it owns it until it
//! releases it or exits, then seat0's foreground gets it back. Only one take is
//! held at a time.
//!
//! A graphics owner (`GLASS_GRAPHICS`) describes its own margins with
//! `GLASS_SET_LAYOUT` and reads its input from `/dev/input/event0`; the kernel
//! draws the layout of whoever owns the glass and repaints it on every change
//! of hands. It does not park the network. The other kinds (home, app,
//! emulator) exist only so the old mode ioctls keep their fixed margins and
//! parking until those callers are ported.

use core::sync::atomic::{AtomicU16, AtomicU32, AtomicU8, Ordering};

use crate::arch::xtensa::sync::Mutex;
use crate::drivers::margins_geom::{Layout, EMPTY_LAYOUT, SLOT_COUNT};
use crate::prelude::*;
use crate::session;

pub const KIND_NONE: u8 = 0;
pub const KIND_HOME: u8 = 1;
pub const KIND_APP: u8 = 2;
pub const KIND_EMU: u8 = 3;
/// A graphics owner with its own layout and event input.
pub const KIND_GFX: u8 = 4;

pub const MODE_TEXT: u8 = 0;
pub const MODE_GRAPHICS: u8 = 1;
pub const MODE_FROZEN: u8 = 2;

/// Joins seat0 as its foreground group: `setsid()` plus `TIOCSCTTY` on the
/// seat. The caller becomes its own group leader, moves into the seat0 session
/// and its group becomes the foreground. Root only, because it takes the seat
/// from whatever group had it.
pub const GLASS_SETCTTY: u32 = 0x4B01;

/// `KDSETMODE` for the glass: 1 asks for graphics as a layout-and-events owner,
/// 0 gives it up. Same ownership rules as the old mode ioctls.
pub const GLASS_GRAPHICS: u32 = 0x4B02;

/// Sets the caller's margin layout, a `margins_geom::Layout` (156 bytes). May be
/// set before `GLASS_GRAPHICS` so the first paint is already right; when the
/// caller owns the glass it is repainted at once.
pub const GLASS_SET_LAYOUT: u32 = 0x4B03;

/// Writes an RGB565 image straight to the panel anywhere on the 410x502 glass,
/// margins included, for the graphics owner only. `arg` points to a [`Blit`].
/// The CO5300 drops the first pixels of a new window, so an image should start
/// with a row and a column the caller does not mind losing.
pub const GLASS_BLIT: u32 = 0x4B04;

/// The `GLASS_BLIT` request: a rectangle in visible-glass pixels and a pointer
/// to `w * h` native-endian RGB565 pixels, row-major.
#[repr(C)]
#[derive(Clone, Copy)]
struct Blit {
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    pixels: u32,
}

/// Room for a desktop shell, a script or two between it and an app, and the
/// app itself, with spare. A request past this is refused rather than evicting.
const MAX_HOLDERS: usize = 8;

/// A process with a claim on the glass. `kind` NONE is a process that has set
/// a layout but not (or no longer) asked for graphics; it never owns the glass.
#[derive(Clone, Copy)]
struct Holder {
    pid: u32,
    kind: u8,
    take: bool,
    seq: u32,
    layout: Layout,
    /// Bumped on every layout change, so the owner's new layout is repainted.
    lseq: u32,
}

const EMPTY: Holder = Holder {
    pid: 0,
    kind: KIND_NONE,
    take: false,
    seq: 0,
    layout: EMPTY_LAYOUT,
    lseq: 0,
};

#[derive(Clone, Copy, PartialEq, Eq)]
struct State {
    mode: u8,
    kind: u8,
    owner: u32,
    lseq: u32,
}

const TEXT: State = State {
    mode: MODE_TEXT,
    kind: KIND_NONE,
    owner: 0,
    lseq: 0,
};

struct Table {
    holders: [Holder; MAX_HOLDERS],
    seq: u32,
    applied: State,
    /// The layout last painted for `applied`, so a layout change from the same
    /// owner repaints only the slots that differ.
    applied_layout: Layout,
}

// The kernel Mutex disables interrupts while held, so nothing below paints or
// takes another lock while holding it: holders are copied out, the process
// table and session are asked afterwards, and painting happens after release.
static TABLE: Mutex<Table> = Mutex::new(Table {
    holders: [EMPTY; MAX_HOLDERS],
    seq: 0,
    applied: TEXT,
    applied_layout: EMPTY_LAYOUT,
});

// Read on hot paths (touch task, panel task, net loop) without a lock.
static MODE: AtomicU8 = AtomicU8::new(MODE_TEXT);
static KIND: AtomicU8 = AtomicU8::new(KIND_NONE);
static OWNER: AtomicU32 = AtomicU32::new(0);

// The graphics owner's slot key codes, for the touch task to read without a lock.
static SLOT_CODES: [AtomicU16; SLOT_COUNT] = [const { AtomicU16::new(0) }; SLOT_COUNT];

/// The key code the glass owner gave margin slot `slot`, or 0 when inert or
/// when the owner is not a layout owner.
pub fn slot_code(slot: usize) -> u16 {
    SLOT_CODES
        .get(slot)
        .map(|c| c.load(Ordering::Acquire))
        .unwrap_or(0)
}

pub fn mode() -> u8 {
    MODE.load(Ordering::Acquire)
}

/// Kind of the process that owns the glass, or `KIND_NONE` when nobody draws.
pub fn kind() -> u8 {
    if mode() == MODE_GRAPHICS {
        KIND.load(Ordering::Acquire)
    } else {
        KIND_NONE
    }
}

/// Pid that owns the glass, or 0.
pub fn owner() -> u32 {
    if mode() == MODE_GRAPHICS {
        OWNER.load(Ordering::Acquire)
    } else {
        0
    }
}

/// True while the panel console must not draw.
pub fn console_parked() -> bool {
    mode() != MODE_TEXT
}

fn seat_fg() -> u32 {
    session::get(session::PANEL_SESSION)
        .map(|c| c.fg_pgid())
        .unwrap_or(0)
}

/// Asks for graphics for the calling process with the old mode's `kind`.
///
/// A seat0 process must be in the foreground group, as a background job may not
/// take a terminal; a root process from another session takes the glass.
pub fn request(kind: u8) -> KResult<()> {
    let pid = crate::scheduler::process::get_current_pid().ok_or(KError::PermissionDenied)?;
    let (pgid, sid, _) =
        crate::scheduler::process::glass_info(pid).ok_or(KError::NotFound)?;
    let take = sid != session::PANEL_SESSION;
    if !take && pgid != seat_fg() {
        return Err(KError::Busy);
    }
    if take && crate::scheduler::process::caller_creds().0 != 0 {
        return Err(KError::PermissionDenied);
    }
    if take {
        let others = {
            let t = TABLE.lock();
            let mut v = [0u32; MAX_HOLDERS];
            for (i, h) in t.holders.iter().enumerate() {
                if h.pid != 0 && h.take && h.pid != pid {
                    v[i] = h.pid;
                }
            }
            v
        };
        if others
            .iter()
            .any(|&p| p != 0 && !crate::scheduler::process::has_exited(p))
        {
            return Err(KError::Busy);
        }
    }
    {
        let mut t = TABLE.lock();
        t.seq = t.seq.wrapping_add(1);
        let seq = t.seq;
        let slot = match t.holders.iter().position(|h| h.pid == pid) {
            Some(i) => i,
            None => match t.holders.iter().position(|h| h.pid == 0) {
                Some(i) => i,
                None => return Err(KError::Busy),
            },
        };
        let prev = t.holders[slot];
        let (layout, lseq) = if prev.pid == pid {
            (prev.layout, prev.lseq)
        } else {
            (EMPTY_LAYOUT, 0)
        };
        t.holders[slot] = Holder {
            pid,
            kind,
            take,
            seq,
            layout,
            lseq,
        };
    }
    reconcile();
    Ok(())
}

/// Gives up the calling process's graphics claim, if it has one.
pub fn release_current() -> KResult<()> {
    let pid = crate::scheduler::process::get_current_pid().ok_or(KError::PermissionDenied)?;
    drop_holder(pid);
    Ok(())
}

/// Stores the calling process's margin layout, repainting it if it owns the
/// glass.
pub fn set_layout(layout: &Layout) -> KResult<()> {
    let pid = crate::scheduler::process::get_current_pid().ok_or(KError::PermissionDenied)?;
    {
        let mut t = TABLE.lock();
        let slot = match t.holders.iter().position(|h| h.pid == pid) {
            Some(i) => i,
            None => match t.holders.iter().position(|h| h.pid == 0) {
                Some(i) => {
                    t.holders[i] = Holder { pid, ..EMPTY };
                    i
                }
                None => return Err(KError::Busy),
            },
        };
        t.seq = t.seq.wrapping_add(1);
        let lseq = t.seq;
        t.holders[slot].layout = *layout;
        t.holders[slot].lseq = lseq;
    }
    reconcile();
    Ok(())
}

/// Called when a process is reaped, so a killed owner still gives the glass back.
pub fn process_exit(pid: u32) {
    drop_holder(pid);
}

fn drop_holder(pid: u32) {
    let found = {
        let mut t = TABLE.lock();
        let mut found = false;
        for h in t.holders.iter_mut() {
            if h.pid == pid {
                *h = EMPTY;
                found = true;
            }
        }
        found
    };
    if found {
        reconcile();
    }
}

/// Works out who owns the glass now, with the owner's layout.
fn compute() -> (State, Layout) {
    let fg = seat_fg();
    let holders = TABLE.lock().holders;
    let mut take_best: Option<Holder> = None;
    let mut fg_best: Option<Holder> = None;
    let mut any_alive = false;
    for h in holders.iter().filter(|h| h.pid != 0 && h.kind != KIND_NONE) {
        let Some((pgid, sid, exited)) = crate::scheduler::process::glass_info(h.pid) else {
            continue;
        };
        if exited {
            continue;
        }
        any_alive = true;
        let better = |b: &Option<Holder>| b.map(|b| h.seq.wrapping_sub(b.seq) as i32 > 0).unwrap_or(true);
        if h.take {
            if better(&take_best) {
                take_best = Some(*h);
            }
        } else if sid == session::PANEL_SESSION && fg != 0 && pgid == fg && better(&fg_best) {
            fg_best = Some(*h);
        }
    }
    if let Some(h) = take_best.or(fg_best) {
        return (
            State {
                mode: MODE_GRAPHICS,
                kind: h.kind,
                owner: h.pid,
                lseq: if h.kind == KIND_GFX { h.lseq } else { 0 },
            },
            h.layout,
        );
    }
    if any_alive && fg != 0 && crate::scheduler::process::group_alive(fg) {
        return (
            State {
                mode: MODE_FROZEN,
                kind: KIND_NONE,
                owner: 0,
                lseq: 0,
            },
            EMPTY_LAYOUT,
        );
    }
    (TEXT, EMPTY_LAYOUT)
}

/// Recomputes the owner and, if it changed, repaints the chrome for it. Called
/// on every graphics request and release, on reap, when seat0's foreground
/// group changes and when a process changes group.
pub fn reconcile() {
    let (next, layout) = compute();
    let (prev, prev_layout) = {
        let mut t = TABLE.lock();
        let prev = (t.applied, t.applied_layout);
        t.applied = next;
        t.applied_layout = layout;
        prev
    };
    if prev == next {
        return;
    }
    // Atomics first: the console stops drawing before the margins are painted
    // for a graphics owner, and is allowed back before its redraw is requested.
    let gfx = next.mode == MODE_GRAPHICS && next.kind == KIND_GFX;
    for (i, c) in SLOT_CODES.iter().enumerate() {
        let code = if gfx && layout.slots[i].shown() {
            layout.slots[i].code
        } else {
            0
        };
        c.store(code, Ordering::Release);
    }
    OWNER.store(next.owner, Ordering::Release);
    KIND.store(next.kind, Ordering::Release);
    MODE.store(next.mode, Ordering::Release);
    // A new layout from the same owner is only a repaint; anything else is a
    // change of hands, and nothing queued for one owner may reach the next.
    let same_owner = prev.mode == next.mode && prev.owner == next.owner && prev.kind == next.kind;
    if !same_owner {
        crate::drivers::touch::clear_pending_buttons();
        crate::drivers::input::clear();
        crate::drivers::wifi::reset_emu_requests();
    }
    match next.mode {
        MODE_TEXT => {
            let _ = crate::drivers::margins::paint();
            crate::drivers::panelterm::request_redraw();
        }
        MODE_GRAPHICS if next.kind == KIND_EMU => {
            let _ = crate::drivers::margins::hide_for_emu();
            crate::drivers::margins::reset_emu_left();
            let _ = crate::drivers::margins::paint_emu_right();
            let _ = crate::drivers::gamepad::paint();
        }
        // Only the changed slots on a same-owner layout change, so the owner's
        // own drawing next to an unchanged slot is left alone.
        MODE_GRAPHICS if gfx && same_owner => {
            let _ = crate::drivers::margins::paint_layout_changed(&prev_layout, &layout);
        }
        MODE_GRAPHICS if gfx => {
            let _ = crate::drivers::margins::paint_layout(&layout);
        }
        MODE_GRAPHICS => {
            let _ = crate::drivers::margins::paint_app();
        }
        // Frozen keeps the last frame and margins exactly as they are.
        _ => {}
    }
}

fn kind_name(k: u8) -> &'static str {
    match k {
        KIND_HOME => "home",
        KIND_APP => "app",
        KIND_EMU => "emu",
        KIND_GFX => "gfx",
        _ => "-",
    }
}

fn snapshot() -> String {
    let (holders, applied) = {
        let t = TABLE.lock();
        (t.holders, t.applied)
    };
    let mut out = alloc::format!(
        "mode: {}\nowner: {}\nkind: {}\nseat0_fg: {}\nholders:",
        match applied.mode {
            MODE_GRAPHICS => "graphics",
            MODE_FROZEN => "frozen",
            _ => "text",
        },
        applied.owner,
        kind_name(applied.kind),
        seat_fg(),
    );
    for h in holders.iter().filter(|h| h.pid != 0) {
        let (pgid, sid) = crate::scheduler::process::glass_info(h.pid)
            .map(|(g, s, _)| (g, s))
            .unwrap_or((0, 0));
        out.push_str(&alloc::format!(
            " {}:{}:pgid={}:sid={}{}",
            h.pid,
            kind_name(h.kind),
            pgid,
            sid,
            if h.take { ":take" } else { "" }
        ));
    }
    out.push('\n');
    out
}

/// Draws a [`Blit`] for the graphics owner, see [`GLASS_BLIT`].
fn blit(arg: usize) -> KResult<()> {
    crate::syscall::handler::validate_user(arg, core::mem::size_of::<Blit>())?;
    if arg & 3 != 0 {
        return Err(KError::InvalidArgument);
    }
    let req = unsafe { core::ptr::read_volatile(arg as *const Blit) };
    let pid = crate::scheduler::process::get_current_pid().ok_or(KError::PermissionDenied)?;
    if owner() != pid {
        return Err(KError::PermissionDenied);
    }
    let (x, y, w, h) = (req.x as usize, req.y as usize, req.w as usize, req.h as usize);
    let (pw, ph) = (
        crate::drivers::margins_geom::PANEL_W as usize,
        crate::drivers::margins_geom::PANEL_H as usize,
    );
    if w == 0 || h == 0 || x + w > pw || y + h > ph || req.pixels & 1 != 0 {
        return Err(KError::InvalidArgument);
    }
    let n = w * h;
    crate::syscall::handler::validate_user(req.pixels as usize, n * 2)?;
    let src = unsafe { core::slice::from_raw_parts(req.pixels as *const u16, n) };
    let mut buf: Vec<u8> = Vec::new();
    buf.try_reserve_exact(n * 2).map_err(|_| KError::NoMem)?;
    for &p in src {
        buf.push((p >> 8) as u8);
        buf.push(p as u8);
    }
    if !crate::drivers::co5300::is_ready() {
        return Ok(());
    }
    crate::drivers::co5300::push_rect_ctrl(
        req.x + crate::drivers::co5300::PANEL_COL_OFFSET,
        req.y,
        req.w,
        req.h,
        &buf,
    )
    .map_err(|_| KError::IoError)
}

/// Makes the caller seat0's foreground group, see [`GLASS_SETCTTY`].
fn setctty() -> KResult<()> {
    if crate::scheduler::process::caller_creds().0 != 0 {
        return Err(KError::PermissionDenied);
    }
    let pid = crate::scheduler::process::get_current_pid().ok_or(KError::PermissionDenied)?;
    crate::scheduler::process::set_pgid(pid, pid)?;
    crate::scheduler::process::set_process_session(pid, session::PANEL_SESSION);
    session::set_session_fg_pgid(session::PANEL_SESSION, pid)
}

struct GlassDevice;

impl crate::vfs::devfs::Device for GlassDevice {
    fn read(&self, off: u64, buf: &mut [u8]) -> KResult<usize> {
        let snap = snapshot();
        let bytes = snap.as_bytes();
        let start = off as usize;
        if start >= bytes.len() {
            return Ok(0);
        }
        let n = core::cmp::min(bytes.len() - start, buf.len());
        buf[..n].copy_from_slice(&bytes[start..start + n]);
        Ok(n)
    }

    fn write(&self, _off: u64, _buf: &[u8]) -> KResult<usize> {
        Err(KError::NotSupported)
    }

    fn ioctl(&self, cmd: u32, arg: usize) -> KResult<usize> {
        match cmd {
            GLASS_SETCTTY => setctty().map(|_| 0),
            GLASS_GRAPHICS => {
                if arg != 0 {
                    request(KIND_GFX)?;
                } else {
                    release_current()?;
                }
                Ok(0)
            }
            GLASS_SET_LAYOUT => {
                crate::syscall::handler::validate_user(arg, core::mem::size_of::<Layout>())?;
                if arg & 1 != 0 {
                    return Err(KError::InvalidArgument);
                }
                let layout = unsafe { core::ptr::read_volatile(arg as *const Layout) };
                set_layout(&layout)?;
                Ok(0)
            }
            GLASS_BLIT => blit(arg).map(|_| 0),
            _ => Err(KError::NotSupported),
        }
    }
}

pub fn devfs_device() -> Arc<dyn crate::vfs::devfs::Device> {
    Arc::new(GlassDevice)
}

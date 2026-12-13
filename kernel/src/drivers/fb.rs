//! The display framebuffer: the primitive every drawing client writes into.
//!
//! This used to be a 128x64 one-bit stub inherited from the Waveshare board,
//! which had nothing to do with this panel. It is now the real thing: 320x400
//! RGB565, one byte pair per pixel, big-endian, matching what the CO5300
//! accepts on the wire so `present` is a straight copy rather than a
//! conversion.
//!
//! # Why a framebuffer rather than a text-only console
//!
//! Two clients already want this surface and they want it differently. The
//! console (`panelterm`) redraws a text grid and cares about cells and scroll
//! regions. A watch face, and later an emulator, address pixels directly and
//! have no notion of a cell at all. Putting the framebuffer underneath both
//! means each one draws what it wants and neither has to know about the panel's
//! wire protocol, which lives in `co5300`.
//!
//! # One buffer, presented on demand
//!
//! Deliberately *not* double-buffered yet, and deliberately not refreshed on a
//! timer. Double buffering buys tear-free animation and costs another 250 KiB of
//! PSRAM; it arrives when something actually animates. A free-running refresh
//! would undo the power work: a watch whose panel repaints 60 times a second
//! spends more energy on the glass than on the CPU. A client writes what it
//! wants and then calls `present`, and between presents the panel simply holds
//! the last frame.
//!
//! # How userland gets at it
//!
//! Through `/dev/fb0`, by offset: `write(fd, pixels, FB_BYTES)` at offset 0
//! replaces the frame, and a smaller write at an offset patches a region. That
//! costs one copy per write because the kernel has no shared-memory mapping, and
//! one 250 KiB copy per full frame is fine at the rates this display is used at
//! now. If it ever becomes the bottleneck the answer is a shared mapping, not a
//! faster copy.

use core::sync::atomic::{AtomicUsize, Ordering};

use crate::arch::xtensa::sync::Mutex;
use crate::prelude::*;
use crate::vfs::devfs::Device;

/// The drawable rectangle, in pixels. The glass is 410x502 with chamfered
/// corners and the controller's RAM starts 22 columns left of it, so this is the
/// largest rectangle that is entirely visible -- see `co5300`.
pub const FB_WIDTH: usize = 320;
pub const FB_HEIGHT: usize = 400;

/// Bytes per pixel: RGB565, high byte first.
pub const FB_BPP: usize = 2;

pub const FB_BYTES: usize = FB_WIDTH * FB_HEIGHT * FB_BPP;

// ioctls. The first four keep the numbers the old stub used so they mean the
// same thing to anything already calling them; PRESENT is new because there was
// nothing to present before.
pub const FBIO_GET_VSCREENINFO: u32 = 0x4600;
pub const FBIO_CLEAR: u32 = 0x4601;
pub const FBIO_FILL: u32 = 0x4602;
pub const FBIO_INVERT: u32 = 0x4603;
pub const FBIO_PRESENT: u32 = 0x4604;
/// Set brightness, 0..=255, in `arg`.
pub const FBIO_SET_BRIGHTNESS: u32 = 0x4605;
/// Return `(width << 16) | height` for the drawable area.
pub const FBIO_GET_DRAWINFO: u32 = 0x4606;

/// The frame itself.
///
/// Held as a raw pointer rather than a `static mut` array because it is PSRAM:
/// a 250 KiB `.bss` array would come out of the 512 KiB of internal DRAM and
/// crowd out every stack and heap allocation the kernel makes. `None` before
/// `init`, which is what makes `present` a no-op on a board with no panel.
static PIXELS: Mutex<Option<&'static mut [u8]>> = Mutex::new(None);

/// Set once `present` has pushed at least one frame. Diagnostics only.
pub static PRESENTS: AtomicUsize = AtomicUsize::new(0);

/// Allocates the frame from the heap (which is mostly PSRAM) and clears it.
pub fn init() -> KResult<()> {
    if PIXELS.lock().is_some() {
        return Ok(());
    }

    let layout = core::alloc::Layout::from_size_align(FB_BYTES, 4)
        .map_err(|_| KError::InvalidArgument)?;
    // Zeroed, so the first frame is black rather than whatever was there.
    let base = unsafe { alloc::alloc::alloc_zeroed(layout) };
    if base.is_null() {
        return Err(KError::NoMem);
    }
    let slice = unsafe { core::slice::from_raw_parts_mut(base, FB_BYTES) };
    *PIXELS.lock() = Some(slice);
    Ok(())
}

/// Runs `f` with the frame. Does nothing and returns `None` if there is none.
pub fn with_pixels<R>(f: impl FnOnce(&mut [u8]) -> R) -> Option<R> {
    PIXELS.lock().as_mut().map(|p| f(&mut p[..]))
}

/// Reads the frame, for diagnostics and for the device's `read`.
pub fn with_pixels_ref<R>(f: impl FnOnce(&[u8]) -> R) -> Option<R> {
    PIXELS.lock().as_ref().map(|p| f(&p[..]))
}

/// Writes one RGB565 pixel. Out-of-range coordinates are ignored rather than
/// clamped: silently drawing in the wrong place is harder to diagnose than not
/// drawing at all.
pub fn put_pixel(x: usize, y: usize, colour: u16) {
    if x >= FB_WIDTH || y >= FB_HEIGHT {
        return;
    }
    let off = (y * FB_WIDTH + x) * FB_BPP;
    with_pixels(|p| {
        p[off] = (colour >> 8) as u8;
        p[off + 1] = colour as u8;
    });
}

/// Fills the whole frame with one colour.
pub fn fill(colour: u16) {
    let hi = (colour >> 8) as u8;
    let lo = colour as u8;
    with_pixels(|p| {
        let mut i = 0;
        while i + 1 < p.len() {
            p[i] = hi;
            p[i + 1] = lo;
            i += 2;
        }
    });
}

/// Fills one horizontal run.
pub fn fill_row(y: usize, colour: u16) {
    if y >= FB_HEIGHT {
        return;
    }
    let hi = (colour >> 8) as u8;
    let lo = colour as u8;
    let start = y * FB_WIDTH * FB_BPP;
    let end = start + FB_WIDTH * FB_BPP;
    with_pixels(|p| {
        let mut i = start;
        while i + 1 < end {
            p[i] = hi;
            p[i + 1] = lo;
            i += 2;
        }
    });
}

/// Paints equal horizontal bands, top to bottom, one colour each.
///
/// The bring-up pattern. It exists because every way this path can be wrong --
/// byte order, nibble order, lane assignment, window origin, scan direction --
/// produces a visibly different wrong picture instead of no picture at all, so a
/// named colour in the wrong place says which one it was.
pub fn bands(colours: &[u16]) {
    if colours.is_empty() {
        return;
    }
    let n = colours.len();
    let mut y = 0usize;
    while y < FB_HEIGHT {
        let idx = (y * n) / FB_HEIGHT;
        fill_row(y, colours[core::cmp::min(idx, n - 1)]);
        y += 1;
    }
}

/// Sends the frame to the panel. No-op if there is no frame or no panel.
pub fn present() -> KResult<()> {
    let sent = with_pixels_ref(|p| crate::drivers::co5300::present(p));
    match sent {
        Some(Ok(())) => {
            PRESENTS.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
        Some(Err(_)) => Err(KError::IoError),
        None => Err(KError::NotSupported),
    }
}

pub fn is_ready() -> bool {
    PIXELS.lock().is_some()
}

// ---- /dev/fb0 -------------------------------------------------------------

struct FramebufferDevice;

impl Device for FramebufferDevice {
    fn read(&self, off: u64, buf: &mut [u8]) -> KResult<usize> {
        let start = off as usize;
        if start >= FB_BYTES {
            return Ok(0);
        }
        let count = core::cmp::min(FB_BYTES - start, buf.len());
        match with_pixels_ref(|p| {
            buf[..count].copy_from_slice(&p[start..start + count]);
        }) {
            Some(()) => Ok(count),
            None => Err(KError::NotSupported),
        }
    }

    fn write(&self, off: u64, buf: &[u8]) -> KResult<usize> {
        let start = off as usize;
        if start >= FB_BYTES {
            return Ok(0);
        }
        let count = core::cmp::min(FB_BYTES - start, buf.len());
        match with_pixels(|p| {
            p[start..start + count].copy_from_slice(&buf[..count]);
        }) {
            Some(()) => Ok(count),
            None => Err(KError::NotSupported),
        }
    }

    fn ioctl(&self, cmd: u32, arg: usize) -> KResult<usize> {
        match cmd {
            FBIO_GET_VSCREENINFO => Ok(((FB_WIDTH as usize) << 16) | FB_HEIGHT),
            FBIO_GET_DRAWINFO => Ok(((FB_WIDTH as usize) << 16) | FB_HEIGHT),
            FBIO_CLEAR => {
                fill(0x0000);
                Ok(0)
            }
            FBIO_FILL => {
                fill(0xFFFF);
                Ok(0)
            }
            FBIO_INVERT => {
                with_pixels(|p| {
                    for b in p.iter_mut() {
                        *b = !*b;
                    }
                });
                Ok(0)
            }
            FBIO_PRESENT => {
                present()?;
                Ok(0)
            }
            FBIO_SET_BRIGHTNESS => {
                crate::drivers::co5300::set_brightness(arg as u8).map_err(|_| KError::IoError)?;
                Ok(0)
            }
            _ => Err(KError::InvalidArgument),
        }
    }
}

pub fn devfs_device() -> Arc<dyn crate::vfs::devfs::Device> {
    Arc::new(FramebufferDevice)
}

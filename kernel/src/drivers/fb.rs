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

use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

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
/// Writes an `FbMap` to the caller's pointer describing the shared frame.
pub const FBIO_MAP: u32 = 0x4607;
/// Presents a horizontal band: `arg = (y_px << 16) | h_px`.
pub const FBIO_PRESENT_BAND: u32 = 0x4608;
/// Presents an integer-scaled RGB565 image straight from a user buffer:
/// `arg` points to an `FbScaled`, bypassing the PSRAM framebuffer.
pub const FBIO_PRESENT_SCALED: u32 = 0x4609;
/// Hands an `FbIndexed` image to the frame sender and returns without waiting
/// for the panel. `Busy` means the previous image is still going out; success
/// means that one's buffer is free again, and this one must be left unchanged
/// until a later call succeeds.
pub const FBIO_SUBMIT_INDEXED: u32 = 0x460A;
/// Writes a `frame_sender::SendStats` to the caller's pointer.
pub const FBIO_SEND_STATS: u32 = 0x460B;

/// Argument for `FBIO_PRESENT_SCALED`.
///
/// `src` points to a packed `width * height` array of RGB565 pixels with the
/// high byte first; each pixel is written `scale` times horizontally and
/// vertically into the rectangle at `(x, y)`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FbScaled {
    pub src: u32,
    pub width: u32,
    pub height: u32,
    pub x: u32,
    pub y: u32,
    pub scale: u32,
}

/// Argument for `FBIO_SUBMIT_INDEXED`.
///
/// `pixels` points to `width * height` one-byte colour numbers, `rows` to
/// `height` bytes that each choose a palette for that row, and `palettes` to
/// `palette_count` palettes of 64 RGB565 colours with the high byte first. The
/// image is drawn like `FbScaled`'s.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FbIndexed {
    pub pixels: u32,
    pub rows: u32,
    pub palettes: u32,
    pub palette_count: u32,
    pub width: u32,
    pub height: u32,
    pub x: u32,
    pub y: u32,
    pub scale: u32,
}

/// Layout returned by `FBIO_MAP`.
///
/// The framebuffer lives in PSRAM, which is directly addressable from userland
/// on this no-MMU part, so a drawing client can write pixels without a syscall
/// per row or a copy. `addr` is the data address of the frame; `stride` is the
/// number of bytes per pixel row (width * 2).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FbMap {
    pub addr: u32,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
}

/// The frame itself.
///
/// Held as a raw pointer rather than a `static mut` array because it is PSRAM:
/// a 250 KiB `.bss` array would come out of the 512 KiB of internal DRAM and
/// crowd out every stack and heap allocation the kernel makes. `None` before
/// `init`, which is what makes `present` a no-op on a board with no panel.
static PIXELS: Mutex<Option<&'static mut [u8]>> = Mutex::new(None);

/// Set once `present` has pushed at least one frame. Diagnostics only.
pub static PRESENTS: AtomicUsize = AtomicUsize::new(0);

/// Bumped whenever any pixel in the frame is modified.
///
/// The panel console keeps a shadow of what it last drew, and uses this to
/// notice when somebody else -- a direct `/dev/fb0` client such as `fbdraw`, or
/// an ioctl fill -- has changed the frame behind its back. When the generation
/// it last recorded no longer matches, its shadow is no longer a description of
/// the glass and it repaints every row.
static GENERATION: AtomicU32 = AtomicU32::new(0);

/// Read the current framebuffer generation.
pub fn generation() -> u32 {
    GENERATION.load(Ordering::Acquire)
}

fn bump_generation() {
    GENERATION.fetch_add(1, Ordering::AcqRel);
}

/// Allocates the frame from the heap (which is mostly PSRAM) and clears it.
pub fn init() -> KResult<()> {
    if PIXELS.lock().is_some() {
        return Ok(());
    }

    let layout = core::alloc::Layout::from_size_align(FB_BYTES, 64)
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
    bump_generation();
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
    bump_generation();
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
    bump_generation();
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

/// Draws one page of Lumen text, one font dot per pixel, and returns the number
/// of text rows written.
///
/// # Why whole-page rather than per-glyph
///
/// This composes inside a single `with_pixels` closure and writes pixels straight
/// into the frame. A per-glyph API would take and release the lock once per
/// character -- 2,900 times for a full page -- and every one of those is a
/// spinlock taken with interrupts masked. One lock for the whole page costs
/// nothing and keeps the frame consistent while it is being built.
///
/// # The cell is the contract
///
/// Lumen is a 5x7 dot-matrix glyph in a 7x10 cell with the side bearing in
/// columns 0 and 6, so a cell is exactly `FONT_CELL_W` by `FONT_CELL_H` pixels and
/// nothing here scales. At this size a 410x502 panel holds 58 columns by 50 rows.
/// Scaling is a separate decision, and doing it in the blit rather than here is
/// what allows one font table to serve both.
pub fn draw_text_page(lines: &[&str], fg: u16, bg: u16) -> usize {
    use crate::drivers::font_lumen::{FONT_CELL_H, FONT_CELL_W};

    let cols = FB_WIDTH / FONT_CELL_W;
    let max_rows = FB_HEIGHT / FONT_CELL_H;

    let rows = with_pixels(|p| {
        let bgh = (bg >> 8) as u8;
        let bgl = bg as u8;
        let mut i = 0;
        while i + 1 < p.len() {
            p[i] = bgh;
            p[i + 1] = bgl;
            i += 2;
        }

        let fgh = (fg >> 8) as u8;
        let fgl = fg as u8;
        let mut row = 0usize;
        for line in lines {
            if row >= max_rows {
                break;
            }
            let y0 = row * FONT_CELL_H;
            for (ci, ch) in line.as_bytes().iter().take(cols).enumerate() {
                let glyph = crate::drivers::font::glyph_byte(*ch);
                let x0 = ci * FONT_CELL_W;
                for gy in 0..FONT_CELL_H {
                    let bits = glyph[gy];
                    if bits == 0 {
                        continue;
                    }
                    let py = y0 + gy;
                    if py >= FB_HEIGHT {
                        break;
                    }
                    for gx in 0..FONT_CELL_W {
                        // Bit 6 is the leftmost of the seven columns.
                        if bits & (1 << (FONT_CELL_W - 1 - gx)) != 0 {
                            let px = x0 + gx;
                            if px < FB_WIDTH {
                                let off = (py * FB_WIDTH + px) * 2;
                                p[off] = fgh;
                                p[off + 1] = fgl;
                            }
                        }
                    }
                }
            }
            row += 1;
        }
        row
    })
    .unwrap_or(0);
    bump_generation();
    rows
}

/// Draws one text row into the frame, one Lumen dot per pixel.
///
/// This is the console's backend call and mirrors `st7789::draw_text_row_cp`
/// exactly in shape, because that is the seam panelterm already draws through.
/// The difference is the destination: this writes into the framebuffer instead of
/// pushing a scanline at a panel, so a whole grid can be composed and then
/// presented once.
///
/// `fgs` supplies a foreground colour per cell for lines that mix colours -- a
/// shell prompt against default-coloured input. A cell with no entry uses
/// `fg_default`, and a cell with no glyph uses a space.
///
/// Rows outside the grid are ignored rather than clamped: a console that asked to
/// draw row 41 has an off-by-one, and silently drawing it at row 39 would hide
/// that.
/// Per-cell flags accepted by `draw_text_row_cp_styled`.
pub const CELL_UNDERLINE: u8 = 1;
pub const CELL_INVERSE: u8 = 2;
pub const CELL_HIDDEN: u8 = 4;
pub const CELL_ITALIC: u8 = 8;
pub const CELL_DIM: u8 = 16;
pub const CELL_BLINK: u8 = 32;
pub const CELL_WIDE: u8 = 64;
pub const CELL_WIDE_CONT: u8 = 128;

/// Halves a colour's channels for SGR dim (faint) text.
fn dim565(c: u16) -> u16 {
    let r = ((c >> 11) & 0x1f) * 10 / 16;
    let g = ((c >> 5) & 0x3f) * 10 / 16;
    let b = (c & 0x1f) * 10 / 16;
    (r << 11) | (g << 5) | b
}

pub fn draw_text_row_cp(
    row: usize,
    chars: &[u16],
    fgs: Option<&[u16]>,
    fg_default: u16,
    bg: u16,
) -> KResult<()> {
    draw_text_row_cp_styled(row, chars, fgs, None, None, fg_default, bg)
}

/// Draws one text row with per-cell foreground, background and attribute flags.
///
/// `bg_default` is the row's background for cells that do not supply one. Each
/// cell's `flags` byte may carry `CELL_UNDERLINE`, `CELL_INVERSE` (which swaps the
/// cell's foreground and background) and `CELL_HIDDEN` (which suppresses the glyph
/// while keeping the background). Underline is drawn along the bottom pixel row
/// of the cell in the cell's effective foreground colour.
pub fn draw_text_row_cp_styled(
    row: usize,
    chars: &[u16],
    fgs: Option<&[u16]>,
    bgs: Option<&[u16]>,
    flags: Option<&[u8]>,
    fg_default: u16,
    bg_default: u16,
) -> KResult<()> {
    use crate::drivers::font_lumen::{FONT_CELL_H, FONT_CELL_W};

    if row >= TEXT_ROWS {
        return Err(KError::InvalidArgument);
    }

    let y0 = row * FONT_CELL_H;

    with_pixels(|p| {
        // Fill the row with the default background first, so pixels past the
        // text grid (the 320-pixel width is not an exact multiple of a 7-pixel
        // cell) and any cell without its own background are cleared.
        let bgh = (bg_default >> 8) as u8;
        let bgl = bg_default as u8;
        for py in 0..FONT_CELL_H {
            let base = ((y0 + py) * FB_WIDTH) * 2;
            let mut x = 0;
            while x < FB_WIDTH {
                p[base + x * 2] = bgh;
                p[base + x * 2 + 1] = bgl;
                x += 1;
            }
        }

        // Per-cell backgrounds in a first pass, so a wide glyph drawn in the
        // next pass is not overwritten by its continuation cell's background.
        let mut skip_bg = false;
        for ci in 0..TEXT_COLS {
            if skip_bg {
                skip_bg = false;
                continue;
            }
            let mut fg = fgs.and_then(|f| f.get(ci).copied()).unwrap_or(fg_default);
            let mut bg = bgs.and_then(|b| b.get(ci).copied()).unwrap_or(bg_default);
            let fl = flags.and_then(|f| f.get(ci).copied()).unwrap_or(0);
            if fl & CELL_DIM != 0 {
                fg = dim565(fg);
            }
            if fl & CELL_INVERSE != 0 {
                core::mem::swap(&mut fg, &mut bg);
            }
            let _ = fg;
            let bgh = (bg >> 8) as u8;
            let bgl = bg as u8;
            let width = if fl & CELL_WIDE != 0 {
                skip_bg = true;
                FONT_CELL_W * 2
            } else {
                FONT_CELL_W
            };
            let x0 = ci * FONT_CELL_W;
            for py in 0..FONT_CELL_H {
                let base = ((y0 + py) * FB_WIDTH + x0) * 2;
                for px in 0..width {
                    if x0 + px < FB_WIDTH {
                        p[base + px * 2] = bgh;
                        p[base + px * 2 + 1] = bgl;
                    }
                }
            }
        }

        // Glyphs and underlines in a second pass.
        for ci in 0..TEXT_COLS {
            let cp = chars.get(ci).copied().unwrap_or(b' ' as u16);
            let mut fg = fgs.and_then(|f| f.get(ci).copied()).unwrap_or(fg_default);
            let mut bg = bgs.and_then(|b| b.get(ci).copied()).unwrap_or(bg_default);
            let fl = flags.and_then(|f| f.get(ci).copied()).unwrap_or(0);

            if fl & CELL_DIM != 0 {
                fg = dim565(fg);
            }
            if fl & CELL_INVERSE != 0 {
                core::mem::swap(&mut fg, &mut bg);
            }
            if fl & CELL_WIDE_CONT != 0 {
                continue;
            }
            if fl & CELL_HIDDEN != 0 {
                continue;
            }
            let fgh = (fg >> 8) as u8;
            let fgl = fg as u8;
            let x0 = ci * FONT_CELL_W;
            let wide = fl & CELL_WIDE != 0;
            let width = if wide { FONT_CELL_W * 2 } else { FONT_CELL_W };
            let italic = fl & CELL_ITALIC != 0;

            let glyph = crate::drivers::font::glyph(cp);
            for py in 0..FONT_CELL_H {
                let bits = glyph[py];
                if bits == 0 {
                    continue;
                }
                // Italic slants the upper half of the glyph one pixel right;
                // the cell is 7 columns with one column of side bearing, so the
                // shift stays inside the cell for the Lumen glyphs.
                let shift = if italic && py < FONT_CELL_H / 2 { 1usize } else { 0 };
                let base = ((y0 + py) * FB_WIDTH + x0) * 2;
                for sx in 0..width {
                    let src = if wide { sx / 2 } else { sx };
                    if bits & (1 << (FONT_CELL_W - 1 - src)) != 0 {
                        let dx = sx + shift;
                        if dx < width && x0 + dx < FB_WIDTH {
                            p[base + dx * 2] = fgh;
                            p[base + dx * 2 + 1] = fgl;
                        }
                    }
                }
            }

            if fl & CELL_UNDERLINE != 0 {
                let py = FONT_CELL_H - 1;
                let base = ((y0 + py) * FB_WIDTH + x0) * 2;
                for sx in 0..width {
                    if x0 + sx < FB_WIDTH {
                        p[base + sx * 2] = fgh;
                        p[base + sx * 2 + 1] = fgl;
                    }
                }
            }
        }
    })
    .unwrap_or(());
    bump_generation();
    Ok(())
}

/// Draws one row from a `&str`, padded as needed. Convenience over the above.
///
/// Decodes UTF-8 rather than copying bytes. A box-drawing character is three
/// bytes on the wire and one cell on the glass, so a byte-wise copy both splits
/// the character and spends three columns on it -- which is why the banner's
/// frame is built of codepoints here and not of bytes.
pub fn draw_text_line(row: usize, text: &str, fg: u16, bg: u16) -> KResult<()> {
    let mut cps = [b' ' as u16; TEXT_COLS];
    let mut i = 0usize;
    for ch in text.chars() {
        if i >= TEXT_COLS {
            break;
        }
        cps[i] = ch as u32 as u16;
        i += 1;
    }
    draw_text_row_cp(row, &cps, None, fg, bg)
}

/// Columns and rows a Lumen page holds at one font dot per pixel.
pub const TEXT_COLS: usize = FB_WIDTH / crate::drivers::font_lumen::FONT_CELL_W;
pub const TEXT_ROWS: usize = FB_HEIGHT / crate::drivers::font_lumen::FONT_CELL_H;

/// Sends the frame to the panel. No-op if there is no frame or no panel.
pub fn present() -> KResult<()> {
    present_band(0, FB_HEIGHT)
}

/// Sends `h_px` rows starting at pixel row `y_px` to the panel.
///
/// The controller window is set to just that band, so a change to a few text
/// rows costs a fraction of a full-frame push. This is what lets the console
/// present only the rows whose content changed.
pub fn present_band(y_px: usize, h_px: usize) -> KResult<()> {
    let sent = with_pixels(|p| crate::drivers::co5300::present_band(p, y_px, h_px));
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

use crate::drivers::co5300::{Pixels, Scaled, PALETTE_LEN};

/// Reads and checks the `FbScaled` at `arg`, including that the caller owns the
/// whole source image.
fn scaled_from_user(arg: usize) -> KResult<Scaled> {
    crate::syscall::handler::validate_user(arg, core::mem::size_of::<FbScaled>())?;
    if arg & 3 != 0 {
        return Err(KError::InvalidArgument);
    }
    let req = unsafe { core::ptr::read_volatile(arg as *const FbScaled) };
    let img = Scaled {
        src: Pixels::Direct(req.src as *const u16),
        sw: req.width as usize,
        sh: req.height as usize,
        scale: req.scale as usize,
        x: req.x as usize,
        y: req.y as usize,
    };
    if !img.fits() || (req.src & 1) != 0 {
        return Err(KError::InvalidArgument);
    }
    crate::syscall::handler::validate_user(req.src as usize, img.sw * img.sh * 2)?;
    Ok(img)
}

/// As `scaled_from_user`, for the `FbIndexed` at `arg`.
fn indexed_from_user(arg: usize) -> KResult<Scaled> {
    use crate::syscall::handler::validate_user;
    validate_user(arg, core::mem::size_of::<FbIndexed>())?;
    if arg & 3 != 0 {
        return Err(KError::InvalidArgument);
    }
    let req = unsafe { core::ptr::read_volatile(arg as *const FbIndexed) };
    let count = req.palette_count as usize;
    let img = Scaled {
        src: Pixels::Indexed {
            pixels: req.pixels as *const u8,
            rows: req.rows as *const u8,
            palettes: req.palettes as *const u16,
            count,
        },
        sw: req.width as usize,
        sh: req.height as usize,
        scale: req.scale as usize,
        x: req.x as usize,
        y: req.y as usize,
    };
    // A row chooses its palette with one byte.
    if !img.fits() || count == 0 || count > 256 || (req.palettes & 1) != 0 {
        return Err(KError::InvalidArgument);
    }
    validate_user(req.pixels as usize, img.sw * img.sh)?;
    validate_user(req.rows as usize, img.sh)?;
    validate_user(req.palettes as usize, count * PALETTE_LEN * 2)?;
    Ok(img)
}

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
            Some(()) => {
                bump_generation();
                Ok(count)
            }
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
                bump_generation();
                Ok(0)
            }
            FBIO_PRESENT => {
                present()?;
                bump_generation();
                Ok(0)
            }
            FBIO_PRESENT_BAND => {
                let y = (arg >> 16) & 0xFFFF;
                let h = arg & 0xFFFF;
                if h == 0 || y.saturating_add(h) > FB_HEIGHT {
                    return Err(KError::InvalidArgument);
                }
                present_band(y, h)?;
                bump_generation();
                Ok(0)
            }
            FBIO_PRESENT_SCALED => {
                let img = scaled_from_user(arg)?;
                // SAFETY: validated above, and the caller waits in this call.
                unsafe { crate::drivers::co5300::present_scaled(&img) }
                    .map_err(|_| KError::IoError)?;
                bump_generation();
                Ok(0)
            }
            FBIO_SUBMIT_INDEXED => {
                let pid = crate::scheduler::process::get_current_pid()
                    .ok_or(KError::PermissionDenied)?;
                let img = indexed_from_user(arg)?;
                crate::drivers::frame_sender::submit(pid, img)?;
                bump_generation();
                Ok(0)
            }
            FBIO_SEND_STATS => {
                use crate::drivers::frame_sender::{stats, SendStats};
                crate::syscall::handler::validate_user(arg, core::mem::size_of::<SendStats>())?;
                if arg & 3 != 0 {
                    return Err(KError::InvalidArgument);
                }
                unsafe { core::ptr::write_volatile(arg as *mut SendStats, stats()) };
                Ok(0)
            }
            FBIO_MAP => {
                crate::syscall::handler::validate_user(arg, core::mem::size_of::<FbMap>())?;
                let addr = with_pixels_ref(|p| p.as_ptr() as usize)
                    .ok_or(KError::NotSupported)?;
                let map = FbMap {
                    addr: addr as u32,
                    width: FB_WIDTH as u32,
                    height: FB_HEIGHT as u32,
                    stride: (FB_WIDTH * FB_BPP) as u32,
                };
                unsafe {
                    core::ptr::write_volatile(arg as *mut FbMap, map);
                }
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

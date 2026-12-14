//! Graphics for EspressoOS userland: a framebuffer you can draw on.
//!
//! This is the drawing layer, not the display driver. It knows only that there is
//! a `/dev/fb0` reporting a size in pixels and accepting RGB565 at byte offsets,
//! and it turns that into an [`embedded_graphics::DrawTarget`]. The panel, the
//! QSPI bus, window registers and byte order all live behind that device and no
//! program using this crate has to know about any of them.
//!
//! # Why a dependency rather than our own primitives
//!
//! Writing `fill_rect` is an afternoon. Lines, circles, arcs, rounded corners,
//! triangle filling, stroke widths, clipping, affine transforms and a monospace
//! font with kerning are not, and every one of them is something a watch face and
//! a later emulator want. `embedded-graphics` is `no_std`, works without an
//! allocator, and needs nothing from a target beyond an implementation of two
//! traits -- so the cost of adopting it is the ~200 lines below, and the cost of
//! not adopting it would have been the whole 2D stack.
//!
//! # The one thing this crate has to get right
//!
//! A syscall per pixel is the obvious implementation and it is unusable: a
//! full-screen fill would be 128,000 writes, and a circle outline over a
//! thousand. So the two bulk paths (`fill_solid`, `fill_contiguous`) are
//! implemented directly as row writes, and `draw_iter` coalesces pixels into
//! horizontal runs before writing, which turns the scanline-ordered output of
//! lines, glyphs and rect outlines into a handful of writes instead of hundreds.
//!
//! `draw_iter` is still the slow path, and honestly so: a shape whose pixels
//! scatter across rows costs one write per run. That is measured, not assumed --
//! see the timings `fbtest` prints.

#![no_std]

use embedded_graphics::draw_target::DrawTarget;
use embedded_graphics::geometry::{OriginDimensions, Point, Size};
use embedded_graphics::pixelcolor::raw::{RawData, RawU16};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::primitives::Rectangle;
use embedded_graphics::Pixel;
use libc::{
    close, ioctl, open, seek, write, O_RDWR, SEEK_SET,
};

/// Mirrors the kernel's `drivers::fb` ioctls.
pub const FBIO_GET_VSCREENINFO: u32 = 0x4600;
pub const FBIO_CLEAR: u32 = 0x4601;
pub const FBIO_FILL: u32 = 0x4602;
pub const FBIO_PRESENT: u32 = 0x4604;
pub const FBIO_SET_BRIGHTNESS: u32 = 0x4605;
pub const FBIO_MAP: u32 = 0x4607;
pub const FBIO_PRESENT_BAND: u32 = 0x4608;

/// Layout returned by `FBIO_MAP`, mirroring `kernel/src/drivers/fb.rs`.
///
/// The framebuffer lives in PSRAM, which is directly addressable on this board,
/// so when the map succeeds every drawing call writes straight into the frame
/// with no syscall and no copy; the fallback path through `/dev/fb0` write still
/// exists for any board or caller where the map is refused.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FbMap {
    pub addr: u32,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
}

/// Pixels coalesced into one write. 320 pixels is exactly one row of this
/// panel, so a full-width run costs one write instead of two -- which halves the
/// syscall count of every full-screen fill, and those dominate a redraw.
const RUN_PX: usize = 320;
const RUN_BYTES: usize = RUN_PX * 2;

/// A drawable view of the kernel framebuffer.
///
/// Holds the file descriptor and the geometry it reported at open, plus two
/// scratch buffers used to batch writes. Both are small and fixed; this crate
/// never allocates, because userland has a 32 KB bump allocator and a framebuffer
/// shadow would not fit in it anyway.
pub struct Fb {
    fd: i32,
    width: usize,
    height: usize,
    /// Horizontal run being assembled by `draw_iter`.
    run: [u8; RUN_BYTES],
    run_y: i32,
    run_x: i32,
    run_len: usize,
    /// One row being assembled by `fill_contiguous`.
    row: [u8; RUN_BYTES * 2],
    /// Byte offset the file is already positioned at, if known.
    ///
    /// `write` advances the descriptor's own offset, so a run that begins exactly
    /// where the previous one ended needs no `seek` at all. A full-screen fill is
    /// then 400 writes instead of 800 syscalls, and a fill is the commonest thing
    /// any client does. `None` means unknown, which forces a seek rather than
    /// risking a write in the wrong place.
    at: Option<usize>,
    /// Direct pointer to the frame when `FBIO_MAP` succeeded, or 0.
    mapped: usize,
    /// Bytes per pixel row, from the map (width * 2).
    stride: usize,
}

impl Fb {
    /// Opens `/dev/fb0` and asks it how big it is.
    ///
    /// Returns `None` if the device is absent, which is the honest answer on a
    /// board with no panel rather than a silent no-op that draws nothing.
    pub fn open() -> Option<Fb> {
        let fd = open("/dev/fb0", O_RDWR);
        if fd < 0 {
            return None;
        }
        let info = ioctl(fd as i32, FBIO_GET_VSCREENINFO, 0);
        if info < 0 {
            close(fd as i32);
            return None;
        }
        let width = (info as usize) >> 16;
        let height = (info as usize) & 0xFFFF;
        if width == 0 || height == 0 {
            close(fd as i32);
            return None;
        }
        let mut map = FbMap {
            addr: 0,
            width: 0,
            height: 0,
            stride: 0,
        };
        let mapped = if ioctl(fd as i32, FBIO_MAP, &mut map as *mut FbMap as usize) >= 0
            && map.addr != 0
            && map.stride as usize >= width * 2
        {
            map.addr as usize
        } else {
            0
        };
        Some(Fb {
            fd: fd as i32,
            width,
            height,
            run: [0; RUN_BYTES],
            run_y: -1,
            run_x: 0,
            run_len: 0,
            row: [0; RUN_BYTES * 2],
            at: None,
            mapped,
            stride: map.stride as usize,
        })
    }

    /// The direct frame pointer when the shared map is in effect.
    pub fn mapped(&self) -> bool {
        self.mapped != 0
    }

    /// The frame's address, or 0 when unmapped.
    pub fn address(&self) -> usize {
        self.mapped
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// The underlying descriptor, for a caller that wants to time raw writes.
    pub fn fd(&self) -> i32 {
        self.fd
    }

    /// Sends the frame to the panel. Nothing is shown until this is called.
    pub fn present(&mut self) -> bool {
        ioctl(self.fd, FBIO_PRESENT, 0) >= 0
    }

    /// Sends `h` pixel rows starting at `y` to the panel.
    pub fn present_band(&mut self, y: usize, h: usize) -> bool {
        if h == 0 || y + h > self.height {
            return false;
        }
        ioctl(self.fd, FBIO_PRESENT_BAND, ((y & 0xFFFF) << 16) | (h & 0xFFFF)) >= 0
    }

    /// Panel brightness, 0 to 255.
    pub fn set_brightness(&mut self, level: u8) -> bool {
        ioctl(self.fd, FBIO_SET_BRIGHTNESS, level as usize) >= 0
    }

    /// Fills the whole surface with a uniform raw RGB565 value.
    ///
    /// Not the kernel's `FBIO_CLEAR`, which is defined as black: this takes a
    /// colour, so it goes through the same row-written path as everything else.
    pub fn clear_raw(&mut self, colour: u16) -> bool {
        self.fill_rect(0, 0, self.width, self.height, colour)
    }

    /// Positions the descriptor at `off`, seeking only if it is not already there.
    fn position(&mut self, off: usize) -> bool {
        if self.at == Some(off) {
            return true;
        }
        if seek(self.fd, off as isize, SEEK_SET) < 0 {
            self.at = None;
            return false;
        }
        self.at = Some(off);
        true
    }

    /// Writes the first `len` bytes of the run buffer at `off`.
    ///
    /// Takes a length rather than a slice because the buffer is a field of the
    /// same struct: passing `&self.run` while calling a `&mut self` method is a
    /// borrow conflict, and copying the run out to work around it would defeat the
    /// purpose of having one.
    fn write_run_at(&mut self, off: usize, len: usize) -> bool {
        if self.mapped != 0 {
            unsafe {
                core::ptr::copy_nonoverlapping(
                    self.run.as_ptr(),
                    (self.mapped as *mut u8).add(off),
                    len,
                );
            }
            return true;
        }
        let fd = self.fd;
        if !self.position(off) {
            return false;
        }
        let n = write(fd, &self.run[..len]);
        // The descriptor's own offset advances by what was written, so record
        // where it now is rather than forgetting: forgetting forced a seek before
        // every write, which made the fast path dead code and turned a
        // full-screen fill back into two syscalls per row.
        self.at = if n > 0 { Some(off + n as usize) } else { None };
        n as usize == len
    }

    /// Writes the first `len` bytes of the row buffer at `off`.
    fn write_row_at(&mut self, off: usize, len: usize) -> bool {
        if self.mapped != 0 {
            unsafe {
                core::ptr::copy_nonoverlapping(
                    self.row.as_ptr(),
                    (self.mapped as *mut u8).add(off),
                    len,
                );
            }
            return true;
        }
        let fd = self.fd;
        if !self.position(off) {
            return false;
        }
        let n = write(fd, &self.row[..len]);
        self.at = if n > 0 { Some(off + n as usize) } else { None };
        n as usize == len
    }

    /// Writes one row of one colour, as `pixels` wide, starting at `(x, y)`.
    fn write_row(&mut self, x: usize, y: usize, pixels: usize, colour: u16) -> bool {
        let mut done = 0usize;
        let hi = (colour >> 8) as u8;
        let lo = colour as u8;
        while done < pixels {
            let n = core::cmp::min(RUN_PX, pixels - done);
            if self.mapped != 0 {
                let off = ((y * self.width) + x + done) * 2;
                unsafe {
                    let dst = (self.mapped as *mut u8).add(off);
                    let mut i = 0usize;
                    while i < n {
                        *dst.add(i * 2) = hi;
                        *dst.add(i * 2 + 1) = lo;
                        i += 1;
                    }
                }
                done += n;
                continue;
            }
            for i in 0..n {
                self.run[i * 2] = hi;
                self.run[i * 2 + 1] = lo;
            }
            let off = ((y * self.width) + x + done) * 2;
            if !self.write_run_at(off, n * 2) {
                return false;
            }
            done += n;
        }
        true
    }

    /// Fills a rectangle, clipped to the surface.
    pub fn fill_rect(&mut self, x: isize, y: isize, w: usize, h: usize, colour: u16) -> bool {
        if w == 0 || h == 0 {
            return true;
        }
        let x0 = core::cmp::max(x, 0) as usize;
        let y0 = core::cmp::max(y, 0) as usize;
        let x1 = core::cmp::min(x.saturating_add(w as isize), self.width as isize).max(0) as usize;
        let y1 = core::cmp::min(y.saturating_add(h as isize), self.height as isize).max(0) as usize;
        if x1 <= x0 || y1 <= y0 {
            return true;
        }
        let mut row = y0;
        while row < y1 {
            if !self.write_row(x0, row, x1 - x0, colour) {
                return false;
            }
            row += 1;
        }
        true
    }

    fn flush_run(&mut self) -> bool {
        if self.run_len == 0 {
            return true;
        }
        let off = ((self.run_y as usize * self.width) + self.run_x as usize) * 2;
        let bytes = self.run_len * 2;
        self.run_len = 0;
        self.write_run_at(off, bytes)
    }
}

impl Drop for Fb {
    fn drop(&mut self) {
        // A half-built run would otherwise be lost silently.
        let _ = self.flush_run();
        close(self.fd);
    }
}

impl OriginDimensions for Fb {
    fn size(&self) -> Size {
        Size::new(self.width as u32, self.height as u32)
    }
}

impl DrawTarget for Fb {
    type Color = Rgb565;
    type Error = core::convert::Infallible;

    /// The slow path, for pixels in no particular order.
    ///
    /// Consecutive pixels on the same row are accumulated and written together.
    /// Most primitives in this crate walk scanlines, so in practice this
    /// collapses to one write per run rather than one per pixel.
    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        for Pixel(coord, colour) in pixels {
            let x = coord.x;
            let y = coord.y;
            if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
                continue;
            }
            let raw = RawU16::from(colour).into_inner();
            let continues = self.run_len > 0
                && y == self.run_y
                && x == self.run_x + self.run_len as i32
                && self.run_len < RUN_PX;
            if !continues {
                self.flush_run();
                self.run_y = y;
                self.run_x = x;
                self.run_len = 0;
            }
            self.run[self.run_len * 2] = (raw >> 8) as u8;
            self.run[self.run_len * 2 + 1] = raw as u8;
            self.run_len += 1;
        }
        self.flush_run();
        Ok(())
    }

    fn fill_solid(&mut self, area: &Rectangle, colour: Self::Color) -> Result<(), Self::Error> {
        let raw = RawU16::from(colour).into_inner();
        let clipped = area.intersection(&Rectangle::new(
            Point::zero(),
            Size::new(self.width as u32, self.height as u32),
        ));
        if clipped.size.width == 0 || clipped.size.height == 0 {
            return Ok(());
        }
        self.fill_rect(
            clipped.top_left.x as isize,
            clipped.top_left.y as isize,
            clipped.size.width as usize,
            clipped.size.height as usize,
            raw,
        );
        Ok(())
    }

    /// Used by images and by several of the smaller drawables: colours arrive in
    /// row-major order for the given area, so they are written as one row at a
    /// time after clipping.
    ///
    /// The distinction that matters here is between the *source* rectangle, which
    /// is what the caller asked to draw and sizes the iterator, and the *visible*
    /// rectangle, which is that intersected with the screen. A sprite hanging off
    /// the left edge still has `area.size.width` colours per row; the ones left of
    /// zero are consumed and discarded, and the rest land at column zero. Treating
    /// the two as the same shears the image, which is the classic bug in this
    /// function.
    fn fill_contiguous<I>(&mut self, area: &Rectangle, colours: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Self::Color>,
    {
        let screen = Rectangle::new(
            Point::zero(),
            Size::new(self.width as u32, self.height as u32),
        );
        let visible = area.intersection(&screen);
        if visible.size.width == 0 || visible.size.height == 0 {
            return Ok(());
        }

        let src_w = area.size.width as usize;
        let src_h = area.size.height as usize;
        // Where the visible part starts inside the source rectangle.
        let skip_x = (visible.top_left.x - area.top_left.x) as usize;
        let skip_y = (visible.top_left.y - area.top_left.y) as usize;
        let vis_w = visible.size.width as usize;
        let vis_h = visible.size.height as usize;
        let dst_x = visible.top_left.x as usize;
        let dst_y = visible.top_left.y as usize;

        if vis_w * 2 > self.row.len() {
            return Ok(());
        }

        let mut it = colours.into_iter();
        let mut sy = 0usize;
        while sy < src_h {
            let visible_row = sy >= skip_y && sy < skip_y + vis_h;
            let mut sx = 0usize;
            while sx < src_w {
                let colour = match it.next() {
                    Some(c) => c,
                    // The iterator delivered fewer colours than the area needs.
                    // Stop rather than write stale bytes from the previous row.
                    None => return Ok(()),
                };
                if visible_row && sx >= skip_x && sx < skip_x + vis_w {
                    let raw = RawU16::from(colour).into_inner();
                    let ox = sx - skip_x;
                    self.row[ox * 2] = (raw >> 8) as u8;
                    self.row[ox * 2 + 1] = raw as u8;
                }
                sx += 1;
            }
            if visible_row {
                let dst_row = dst_y + (sy - skip_y);
                let off = (dst_row * self.width + dst_x) * 2;
                if !self.write_row_at(off, vis_w * 2) {
                    return Ok(());
                }
            }
            sy += 1;
        }
        Ok(())
    }
}

#![no_std]
#![no_main]

//! Proves the framebuffer is usable from userland: query it, draw into it, and
//! present it to the panel.
//!
//! This is the client side of the primitive the kernel exposes. `fbtest` does
//! not know the panel exists -- no SPI, no CO5300 opcode, no window registers --
//! it writes RGB565 bytes into `/dev/fb0` at a byte offset and then asks for
//! them to be shown. A watch face and, later, an emulator are the same shape of
//! program: own a rectangle, write pixels, present.

use libc::{close, ioctl, open, println, uptime_ms, write, O_RDWR};

const FBIO_GET_VSCREENINFO: u32 = 0x4600;
const FBIO_PRESENT: u32 = 0x4604;

/// Six bands, top to bottom, the bring-up pattern any wrong ordering shows up
/// in immediately: a picture with the right six colours in the wrong order is a
/// row-addressing bug, and one with the wrong six colours is a byte-order bug.
const BANDS: [u16; 6] = [0xF800, 0x07E0, 0x001F, 0xFFFF, 0x0000, 0x8410];

#[no_mangle]
pub extern "C" fn main(_argc: i32, _argv: *const *const u8) -> i32 {
    let fd = open("/dev/fb0", O_RDWR);
    if fd < 0 {
        println!("fbtest: cannot open /dev/fb0");
        return 1;
    }

    let info = ioctl(fd as i32, FBIO_GET_VSCREENINFO, 0);
    if info < 0 {
        println!("fbtest: FBIO_GET_VSCREENINFO failed");
        close(fd as i32);
        return 1;
    }
    let w = (info as usize) >> 16;
    let h = (info as usize) & 0xFFFF;
    println!("fbtest: framebuffer reports {}x{} RGB565", w, h);
    if w == 0 || h == 0 {
        println!("fbtest: no framebuffer");
        close(fd as i32);
        return 1;
    }

    // One row at a time, in a stack buffer. Rows are the natural unit: a client
    // that owns a rectangle writes whole rows at a byte offset, and a row is
    // small enough to live on a task stack rather than in the heap.
    let row_bytes = w * 2;
    let mut row = [0u8; 320 * 2];
    if row_bytes > row.len() {
        println!("fbtest: {} pixels wide is wider than this tool supports", w);
        close(fd as i32);
        return 1;
    }

    let t0 = uptime_ms();
    let n = BANDS.len();
    let mut y = 0usize;
    while y < h {
        let idx = (y * n) / h;
        let c = BANDS[core::cmp::min(idx, n - 1)];
        let hi = (c >> 8) as u8;
        let lo = c as u8;
        let mut i = 0usize;
        while i + 1 < row_bytes {
            row[i] = hi;
            row[i + 1] = lo;
            i += 2;
        }
        let wrote = write(fd as i32, &row[..row_bytes]);
        if wrote as usize != row_bytes {
            println!(
                "fbtest: short write at row {} ({} of {} bytes)",
                y, wrote, row_bytes
            );
            close(fd as i32);
            return 1;
        }
        y += 1;
    }
    let draw_ms = uptime_ms().saturating_sub(t0);

    let t1 = uptime_ms();
    let r = ioctl(fd as i32, FBIO_PRESENT, 0);
    let present_ms = uptime_ms().saturating_sub(t1);
    close(fd as i32);

    if r < 0 {
        println!("fbtest: present failed");
        return 1;
    }

    println!(
        "fbtest: {} rows drawn in {} ms, presented in {} ms",
        h, draw_ms, present_ms
    );
    0
}

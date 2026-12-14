#![no_std]
#![no_main]

//! `fbanim` — a moving block on the shared framebuffer, timed.
//!
//! Measures the animation path: the frame is mapped directly into userland
//! through `FBIO_MAP`, so drawing is plain PSRAM stores with no syscall per row,
//! and only the 32-pixel band the block lives in is pushed to the panel with
//! `FBIO_PRESENT_BAND`. Run `fbanim [frames]` (default 120) and it prints the
//! frame count, elapsed milliseconds and frames per second.

use libc::{arg, println, uptime_ms};
use libfb::Fb;

const BOX: usize = 32;
const BAND_Y: usize = 120;
const STEP: usize = 8;
const BG: u16 = 0x0000;
const FG: u16 = 0x07FF;

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    let mut frames: usize = 120;
    if argc > 1 {
        let a = unsafe { arg(argv, 1) };
        match a.parse::<usize>() {
            Ok(n) if n > 0 && n <= 10_000 => frames = n,
            _ => {
                println!("usage: fbanim [frames]");
                return 1;
            }
        }
    }

    let mut fb = match Fb::open() {
        Some(f) => f,
        None => {
            println!("fbanim: no /dev/fb0");
            return 1;
        }
    };
    let w = fb.width();
    let h = fb.height();
    println!(
        "fbanim: mapped={} addr={:#x} {}x{}",
        fb.mapped(),
        fb.address(),
        w,
        h
    );
    if w < BOX || h < BAND_Y + BOX {
        println!("fbanim: surface too small");
        return 1;
    }

    fb.fill_rect(0, 0, w, h, BG);
    let _ = fb.present();

    let mut x: usize = 0;
    let mut dir: isize = 1;
    let mut presented = 0usize;
    let start = uptime_ms();
    for _ in 0..frames {
        // Erase the old block and draw the new one; both are plain stores into
        // the mapped frame.
        fb.fill_rect(x as isize, BAND_Y as isize, BOX, BOX, BG);

        if dir > 0 {
            if x + BOX + STEP >= w {
                x = w - BOX;
                dir = -1;
            } else {
                x += STEP;
            }
        } else if x < STEP {
            x = 0;
            dir = 1;
        } else {
            x -= STEP;
        }

        fb.fill_rect(x as isize, BAND_Y as isize, BOX, BOX, FG);
        if fb.present_band(BAND_Y, BOX) {
            presented += 1;
        }
    }
    let elapsed = uptime_ms().saturating_sub(start);
    let fps = if elapsed > 0 {
        (frames as usize * 1000) / elapsed
    } else {
        0
    };
    println!(
        "fbanim: {} frames in {} ms ({} presented, ~{} fps)",
        frames, elapsed, presented, fps
    );
    0
}

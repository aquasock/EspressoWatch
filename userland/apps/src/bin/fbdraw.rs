#![no_std]
#![no_main]

//! Draws a scene with `embedded-graphics` primitives and presents it.
//!
//! This is the reference client for the drawing layer. It touches no hardware
//! detail: no SPI, no panel command, no byte order, no window register. It opens
//! the framebuffer, draws shapes and text through the standard `embedded-graphics`
//! API, and asks for the result to be shown. A watch face and an emulator are the
//! same program shape with different content.
//!
//! It also times itself, because the interesting question about this path is not
//! whether it can draw a circle but what drawing one costs when every pixel write
//! or run write is a syscall.

use embedded_graphics::mono_font::ascii::{FONT_6X10, FONT_9X18};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{
    Circle, Line, PrimitiveStyle, PrimitiveStyleBuilder, Rectangle, Triangle,
};
use embedded_graphics::text::Text;
use libc::{println, uptime_ms};
use libfb::Fb;

/// Isolates per-call cost from bandwidth.
///
/// The numbers this produces are what decides whether the drawing layer needs a
/// faster bus or a different way of reaching the framebuffer entirely: if 400
/// tiny writes cost the same as 400 row writes, the cost is the syscall and no
/// amount of SPI work will help.
fn bench(fb: &mut Fb) {
    let row = [0u8; 640];
    let tiny = [0u8; 8];

    let t = uptime_ms();
    let mut i = 0usize;
    while i < 400 {
        libc::write(fb.fd(), &row);
        i += 1;
    }
    let big_ms = uptime_ms().saturating_sub(t);

    let t = uptime_ms();
    let mut i = 0usize;
    while i < 400 {
        libc::write(fb.fd(), &tiny);
        i += 1;
    }
    let tiny_ms = uptime_ms().saturating_sub(t);

    println!(
        "fbdraw: 400 x 640 B sequential writes = {} ms, 400 x 8 B = {} ms",
        big_ms, tiny_ms
    );
    println!(
        "fbdraw: ~{} us per syscall at 640 B, ~{} us at 8 B",
        if big_ms > 0 { big_ms * 1000 / 400 } else { 0 },
        if tiny_ms > 0 { tiny_ms * 1000 / 400 } else { 0 }
    );
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    let mut fb = match Fb::open() {
        Some(f) => f,
        None => {
            println!("fbdraw: no /dev/fb0");
            return 1;
        }
    };
    let (w, h) = (fb.width(), fb.height());
    println!("fbdraw: surface {}x{}", w, h);

    if argc > 1 {
        let a = unsafe { libc::arg(argv, 1) };
        if a == "bench" {
            bench(&mut fb);
            return 0;
        }
    }

    let t0 = uptime_ms();

    // Ground.
    let _ = fb.clear_raw(0x0000);
    let t_clear = uptime_ms().saturating_sub(t0);
    let t1 = uptime_ms();

    // A block of solid colour: the bulk path, one write per row segment.
    fb.fill_rect(0, 0, w, 40, 0x0841);

    // Rectangles with strokes.
    let thin = PrimitiveStyle::with_stroke(Rgb565::WHITE, 1);
    let thick = PrimitiveStyle::with_stroke(Rgb565::RED, 4);
    let filled = PrimitiveStyleBuilder::new()
        .fill_color(Rgb565::BLUE)
        .stroke_color(Rgb565::GREEN)
        .stroke_width(2)
        .build();

    let _ = Rectangle::new(Point::new(10, 60), Size::new(80, 60))
        .into_styled(thin)
        .draw(&mut fb);
    let _ = Rectangle::new(Point::new(110, 60), Size::new(80, 60))
        .into_styled(thick)
        .draw(&mut fb);
    let _ = Rectangle::new(Point::new(210, 60), Size::new(90, 60))
        .into_styled(filled)
        .draw(&mut fb);

    // A circle, a triangle and a few lines: all `draw_iter`, the scattered path.
    let _ = Circle::new(Point::new(30, 150), 90)
        .into_styled(PrimitiveStyle::with_stroke(Rgb565::YELLOW, 3))
        .draw(&mut fb);
    let _ = Triangle::new(
        Point::new(160, 250),
        Point::new(230, 150),
        Point::new(300, 250),
    )
    .into_styled(PrimitiveStyle::with_fill(Rgb565::MAGENTA))
    .draw(&mut fb);

    let mut i = 0i32;
    while i < 8 {
        let _ = Line::new(Point::new(10, 280 + i * 8), Point::new(310, 280 + i * 8))
            .into_styled(PrimitiveStyle::with_stroke(Rgb565::CYAN, 1))
            .draw(&mut fb);
        i += 1;
    }

    let t_shapes = uptime_ms().saturating_sub(t1);
    let t2 = uptime_ms();

    // Text, which is the primitive the console needs.
    let small = MonoTextStyle::new(&FONT_6X10, Rgb565::WHITE);
    let large = MonoTextStyle::new(&FONT_9X18, Rgb565::YELLOW);
    let _ = Text::new("EspressoOS", Point::new(10, 24), small).draw(&mut fb);
    let _ = Text::new("embedded-graphics", Point::new(10, 352), large).draw(&mut fb);
    let _ = Text::new("320x400 RGB565", Point::new(10, 374), small).draw(&mut fb);
    let _ = Text::new("primitives working", Point::new(10, 390), small).draw(&mut fb);

    let t_text = uptime_ms().saturating_sub(t2);
    let draw_ms = uptime_ms().saturating_sub(t0);

    let t3 = uptime_ms();
    let ok = fb.present();
    let present_ms = uptime_ms().saturating_sub(t3);

    println!(
        "fbdraw: drawn in {} ms (clear {} / shapes {} / text {}), presented in {} ms{}",
        draw_ms,
        t_clear,
        t_shapes,
        t_text,
        present_ms,
        if ok { "" } else { " (present FAILED)" }
    );
    if ok {
        0
    } else {
        1
    }
}

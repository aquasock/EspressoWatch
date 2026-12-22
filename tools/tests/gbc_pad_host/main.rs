//! Host harness for the kernel's pure Game Boy gamepad geometry and pixel
//! geometry. Built and run by `tools/tests/gbc_pad_tests.py`.

mod drivers;

use drivers::gamepad_geom::*;

fn case_pixels() {
    // Painted bounds match TinyDesk's Game Boy layout in panel coordinates.
    let (mut minx, mut maxx, mut miny, mut maxy) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
    let (mut face, mut edge, mut ink) = (0usize, 0usize, 0usize);
    for y in 0..502 {
        for x in 0..410 {
            let c = pixel(x, y);
            if c != COL_BG {
                minx = minx.min(x);
                maxx = maxx.max(x);
                miny = miny.min(y);
                maxy = maxy.max(y);
                match c {
                    COL_FACE => face += 1,
                    COL_EDGE => edge += 1,
                    COL_INK => ink += 1,
                    other => panic!("unexpected colour {other:04x} at {x},{y}"),
                }
            }
        }
    }
    assert_eq!((minx, maxx, miny, maxy), (44, 386, 342, 496));
    assert!(edge > 0 && face > 1000 && ink > 100, "face={face} edge={edge} ink={ink}");

    assert_eq!(pixel(10, 10), COL_BG, "background outside the cluster");
    assert_eq!(pixel(44, 417), COL_EDGE, "left arm outer pixel is outline");
    assert_eq!(pixel(118, 417), COL_FACE, "d-pad centre is face");
    assert_eq!(pixel(118, 352), COL_INK, "up arrow ink");
    assert_eq!(pixel(350, 342), COL_EDGE, "A circle top pixel is outline");
    assert_eq!(pixel(290, 496), COL_EDGE, "B circle bottom pixel is outline");
    assert_eq!(pixel(350, 376), COL_INK, "A label ink");
    assert_eq!(pixel(290, 449), COL_INK, "B label ink");
    assert_eq!(pixel(44, 343), COL_BG, "rounded outer tip is cut");
}

fn case_hit() {
    assert_eq!(hit_test(118, 417), None, "dead centre");
    assert_eq!(hit_test(118, 350), Some(PadButton::Up));
    assert_eq!(hit_test(118, 480), Some(PadButton::Down));
    assert_eq!(hit_test(50, 417), Some(PadButton::Left));
    assert_eq!(hit_test(180, 417), Some(PadButton::Right));
    assert_eq!(hit_test(118, 340), Some(PadButton::Up), "disc outside the drawn cross");
    assert_eq!(hit_test(350, 378), Some(PadButton::A));
    assert_eq!(hit_test(290, 460), Some(PadButton::B));
    assert_eq!(hit_test(318, 421), Some(PadButton::B), "nearest centre in the overlapping lens");
    assert_eq!(hit_test(320, 419), Some(PadButton::A), "exact tie goes to A");
    assert_eq!(hit_test(10, 10), None);
    assert_eq!(hit_test(118, 250), None, "outside the disc");
}

fn case_multitouch() {
    // A two-finger report carrying d-pad up and A maps to both controls at once.
    let mut b = [0u8; drivers::touch_report::REPORT_LEN];
    let set0 = |b: &mut [u8; 15], x: i32, y: i32, ev: u8| {
        b[0] = ev;
        b[1] = (x >> 4) as u8;
        b[2] = (y >> 4) as u8;
        b[3] = (((x & 0xF) as u8) << 4) | ((y & 0xF) as u8);
        b[6] = drivers::touch_report::ACK_BYTE;
    };
    let set1 = |b: &mut [u8; 15], x: i32, y: i32, ev: u8| {
        b[7] = ev;
        b[8] = (x >> 4) as u8;
        b[9] = (y >> 4) as u8;
        b[10] = (((x & 0xF) as u8) << 4) | ((y & 0xF) as u8);
        b[12] = drivers::touch_report::ACK_BYTE;
    };
    set0(&mut b, 118, 350, 0x06);
    set1(&mut b, 350, 378, 0x06);
    b[5] = 2;
    let r = drivers::touch_report::decode(&b);
    assert_eq!(r.count, 2);
    assert_eq!(hit_test(r.x[0], r.y[0]), Some(PadButton::Up));
    assert_eq!(hit_test(r.x[1], r.y[1]), Some(PadButton::A));

    // Lifting the d-pad finger promotes A into point 0 with event 0x16:
    // the survivor stays decoded as A rather than as the old position.
    let mut b = [0u8; 15];
    set0(&mut b, 350, 378, 0x16);
    b[5] = 1;
    b[7] = 0xFF;
    let r = drivers::touch_report::decode(&b);
    assert!(r.contact);
    assert_eq!(r.count, 1);
    assert_eq!(hit_test(r.x[0], r.y[0]), Some(PadButton::A));
}

/// The cluster's bounds as gbc blits them: one black sacrificial column and
/// row ahead of the painted pixels (x 44..386, y 342..496), for the pixel pair
/// the CO5300 drops when a new window starts.
const IMG_X: i32 = 43;
const IMG_Y: i32 = 341;
const IMG_W: i32 = 386 - IMG_X + 1;
const IMG_H: i32 = 496 - IMG_Y + 1;
const PALETTE: [u16; 4] = [COL_BG, COL_FACE, COL_EDGE, COL_INK];

/// Run-length encodes the cluster row-major as one stream: each byte is a
/// palette index in bits 7..6 and a run of 1..64 pixels in bits 5..0 (run - 1).
fn rle() -> Vec<u8> {
    let mut out = Vec::new();
    let mut cur: Option<(u8, u32)> = None;
    for y in IMG_Y..IMG_Y + IMG_H {
        for x in IMG_X..IMG_X + IMG_W {
            let c = pixel(x, y);
            let idx = PALETTE.iter().position(|&p| p == c).expect("colour outside palette") as u8;
            cur = match cur {
                Some((i, n)) if i == idx && n < 64 => Some((i, n + 1)),
                Some((i, n)) => {
                    out.push(i << 6 | (n - 1) as u8);
                    Some((idx, 1))
                }
                None => Some((idx, 1)),
            };
        }
    }
    if let Some((i, n)) = cur {
        out.push(i << 6 | (n - 1) as u8);
    }
    out
}

fn decode(data: &[u8]) -> Vec<u16> {
    let mut px = Vec::new();
    for &b in data {
        for _ in 0..(b & 63) as usize + 1 {
            px.push(PALETTE[(b >> 6) as usize]);
        }
    }
    px
}

/// The encoding decodes back to exactly the painted cluster.
fn case_rle() {
    let px = decode(&rle());
    assert_eq!(px.len(), (IMG_W * IMG_H) as usize);
    for y in 0..IMG_H {
        for x in 0..IMG_W {
            assert_eq!(px[(y * IMG_W + x) as usize], pixel(IMG_X + x, IMG_Y + y), "at {x},{y}");
        }
    }
    // The sacrificial row and column are black.
    assert!((0..IMG_W).all(|x| px[x as usize] == COL_BG));
    assert!((0..IMG_H).all(|y| px[(y * IMG_W) as usize] == COL_BG));
}

/// Prints the Rust source of userland/apps/src/gbc_pad_image.rs.
fn emit() {
    let data = rle();
    println!("//! The Game Boy control cluster gbc blits onto the lower glass, generated by");
    println!("//! `tools/gbc_pad_image.py` from the kernel's `gamepad_geom::pixel`. Do not edit.");
    println!("//!");
    println!("//! Each byte of `PAD_RLE` is a `PAD_PALETTE` index in bits 7..6 and a run of");
    println!("//! 1..64 pixels in bits 5..0 (run - 1), row-major over `PAD_W` x `PAD_H` panel");
    println!("//! pixels at (`PAD_X`, `PAD_Y`); the first row and column are black.");
    println!();
    println!("pub const PAD_X: u16 = {IMG_X};");
    println!("pub const PAD_Y: u16 = {IMG_Y};");
    println!("pub const PAD_W: u16 = {IMG_W};");
    println!("pub const PAD_H: u16 = {IMG_H};");
    println!("pub const PAD_PALETTE: [u16; 4] = [{:#06X}, {:#06X}, {:#06X}, {:#06X}];", PALETTE[0], PALETTE[1], PALETTE[2], PALETTE[3]);
    println!("pub static PAD_RLE: [u8; {}] = [", data.len());
    for chunk in data.chunks(16) {
        let line: Vec<String> = chunk.iter().map(|b| format!("{b:#04x}")).collect();
        println!("    {},", line.join(", "));
    }
    println!("];");
}

fn main() {
    let name = std::env::args().nth(1).expect("case name");
    match name.as_str() {
        "pixels" => case_pixels(),
        "hit" => case_hit(),
        "multitouch" => case_multitouch(),
        "rle" => case_rle(),
        "emit" => emit(),
        other => panic!("unknown case {other}"),
    }
}

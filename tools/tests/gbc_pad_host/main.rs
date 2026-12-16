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

fn main() {
    let name = std::env::args().nth(1).expect("case name");
    match name.as_str() {
        "pixels" => case_pixels(),
        "hit" => case_hit(),
        other => panic!("unknown case {other}"),
    }
}

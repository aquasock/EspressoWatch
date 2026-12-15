//! Host harness for the kernel's pure margin-button geometry and tap tracker.
//! Built and run by `tools/tests/margin_input_tests.py`.

#[path = "../../../kernel/src/drivers/margins_geom.rs"]
mod margins_geom;

use margins_geom::*;

fn center_col_right(s: i32) -> (i32, i32) {
    let (g0, g1) = col_face_y(s);
    ((RIGHT_X0 + RIGHT_X1) / 2, (g0 + g1) / 2)
}

fn center_bottom(s: i32) -> (i32, i32) {
    let (g0, g1) = btn_face_x(s);
    ((g0 + g1) / 2, (BTN_Y0 + BTN_Y1) / 2)
}

fn case_edges() {
    // Every slot's four face corners and centre resolve to its button or Noop.
    for s in 0..COL_N {
        let (g0, g1) = col_face_y(s);
        for &(x, y) in &[
            (LEFT_X0, g0),
            (LEFT_X1, g0),
            (LEFT_X0, g1),
            (LEFT_X1, g1),
            ((LEFT_X0 + LEFT_X1) / 2, (g0 + g1) / 2),
        ] {
            assert_eq!(hit_test(x, y), Some(MarginButton::Noop), "left slot {s} at {x},{y}");
        }
        let right = match s {
            1 => MarginButton::Left,
            2 => MarginButton::Right,
            3 => MarginButton::Up,
            4 => MarginButton::Down,
            _ => MarginButton::Noop,
        };
        for &(x, y) in &[
            (RIGHT_X0, g0),
            (RIGHT_X1, g0),
            (RIGHT_X0, g1),
            (RIGHT_X1, g1),
            ((RIGHT_X0 + RIGHT_X1) / 2, (g0 + g1) / 2),
        ] {
            assert_eq!(hit_test(x, y), Some(right), "right slot {s} at {x},{y}");
        }
    }
    for s in 0..BTN_N {
        let (g0, g1) = btn_face_x(s);
        let want = match s {
            0 => MarginButton::Next,
            1 => MarginButton::Enter,
            _ => MarginButton::Quit,
        };
        for &(x, y) in &[
            (g0, BTN_Y0),
            (g1, BTN_Y0),
            (g0, BTN_Y1),
            (g1, BTN_Y1),
            ((g0 + g1) / 2, (BTN_Y0 + BTN_Y1) / 2),
        ] {
            assert_eq!(hit_test(x, y), Some(want), "bottom slot {s} at {x},{y}");
        }
    }
    // Just outside the face is not a hit.
    let (g0, _) = col_face_y(0);
    assert_eq!(hit_test(10, g0 - 1), None, "above left column");
    let (_, g1) = col_face_y(COL_N - 1);
    assert_eq!(hit_test(10, g1 + 1), None, "below left column");
    assert_eq!(hit_test(-1, 100), None, "left of glass");
    assert_eq!(hit_test(PANEL_W, 100), None, "right of glass");
    assert_eq!(hit_test(200, BTN_Y1 + 1), None, "below glass");
    assert_eq!(hit_test(FB_X0 + 10, FB_Y0 + 10), None, "framebuffer is not a button");
    assert_eq!(hit_test(200, 10), None, "top strip is not a button");
}

fn case_gaps() {
    // Two-pixel separators between column slots and bottom slots are not hits.
    for s in 0..COL_N - 1 {
        let (_, g1) = col_face_y(s);
        let (next0, _) = col_face_y(s + 1);
        assert_eq!(next0 - g1 - 1, BTN_SEP, "column gap width");
        for y in g1 + 1..next0 {
            assert_eq!(hit_test(10, y), None, "left gap y={y}");
            assert_eq!(hit_test(RIGHT_X1 - 5, y), None, "right gap y={y}");
        }
    }
    for s in 0..BTN_N - 1 {
        let (_, g1) = btn_face_x(s);
        let (next0, _) = btn_face_x(s + 1);
        assert_eq!(next0 - g1 - 1, BTN_SEP, "bottom gap width");
        for x in g1 + 1..next0 {
            assert_eq!(hit_test(x, BTN_Y0 + 5), None, "bottom gap x={x}");
        }
    }
    // A point in the vertical gap between the framebuffer and a column's
    // first/last face (none: column spans all rows) and outside column x is None.
    assert_eq!(hit_test(LEFT_X1 + 1, 100), None, "left column edge to framebuffer");
    assert_eq!(hit_test(RIGHT_X0 - 1, 100), None, "framebuffer to right column");
}

fn case_noop_buttons() {
    for s in 0..COL_N {
        let (g0, g1) = col_face_y(s);
        assert_eq!(hit_test(10, (g0 + g1) / 2), Some(MarginButton::Noop));
    }
    let (g0, g1) = col_face_y(0);
    assert_eq!(hit_test(RIGHT_X1 - 10, (g0 + g1) / 2), Some(MarginButton::Noop));
    assert!(!MarginButton::Noop.is_actionable());
    for b in [
        MarginButton::Next,
        MarginButton::Enter,
        MarginButton::Quit,
        MarginButton::Left,
        MarginButton::Right,
        MarginButton::Up,
        MarginButton::Down,
    ] {
        assert!(b.is_actionable());
    }
}

fn case_tap() {
    let mut t = TapTracker::new();
    let (x, y) = center_bottom(0);
    assert!(!t.is_down());
    assert_eq!(t.press(x, y), Some(MarginButton::Next));
    assert!(t.is_down());
    t.release();
    assert!(!t.is_down());
    let (x, y) = center_col_right(1);
    assert_eq!(t.press(x, y), Some(MarginButton::Left));
    t.release();
    // A fresh tap on a Noop button is identified but not actionable.
    let (g0, g1) = col_face_y(0);
    assert_eq!(t.press(10, (g0 + g1) / 2), Some(MarginButton::Noop));
    t.release();
    // A tap in a gap is not a button.
    let (g0, g1) = col_face_y(0);
    assert_eq!(t.press(10, g1 + 1), None);
    t.release();
}

fn case_hold() {
    let mut t = TapTracker::new();
    let (x, y) = center_bottom(1);
    assert_eq!(t.press(x, y), Some(MarginButton::Enter));
    for _ in 0..10 {
        assert_eq!(t.press(x, y), None, "holding must not repeat");
    }
    t.release();
    assert_eq!(t.press(x, y), Some(MarginButton::Enter), "release then new tap fires");
}

fn case_slide() {
    let mut t = TapTracker::new();
    let (nx, ny) = center_bottom(0);
    let (ex, ey) = center_bottom(1);
    assert_eq!(t.press(nx, ny), Some(MarginButton::Next));
    assert_eq!(t.press(ex, ey), None, "sliding onto another button must not press it");
    t.release();
    assert_eq!(t.press(ex, ey), Some(MarginButton::Enter), "next gesture presses Enter");
    t.release();
    // Sliding from the gap onto an actionable button also does nothing.
    let (g0, g1) = col_face_y(1);
    assert_eq!(t.press(10, g1 + 1), None);
    let (rx, ry) = center_col_right(2);
    assert_eq!(t.press(rx, ry), None, "sliding from a gap must not press it");
    t.release();
}

fn main() {
    let name = std::env::args().nth(1).expect("case name");
    match name.as_str() {
        "edges" => case_edges(),
        "gaps" => case_gaps(),
        "noop_buttons" => case_noop_buttons(),
        "tap" => case_tap(),
        "hold" => case_hold(),
        "slide" => case_slide(),
        other => panic!("unknown case {other}"),
    }
}

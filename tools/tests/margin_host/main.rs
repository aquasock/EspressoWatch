//! Host harness for the kernel's pure margin-button geometry and tap tracker.
//! Built and run by `tools/tests/margin_input_tests.py`.

#[path = "../../../kernel/src/drivers/margins_geom.rs"]
mod margins_geom;

use margins_geom::*;

fn center_col_left(s: i32) -> (i32, i32) {
    let (g0, g1) = col_face_y(s);
    ((LEFT_X0 + LEFT_X1) / 2, (g0 + g1) / 2)
}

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

fn contains(rect: (i32, i32, i32, i32), x: i32, y: i32) -> bool {
    let (rx, ry, rw, rh) = rect;
    x >= rx && x < rx + rw && y >= ry && y < ry + rh
}

fn case_emu_hidden() {
    let rects = emu_hidden_rects();
    assert_eq!(rects.len(), 3);
    let first_hidden_y = col_slot_y(EMU_HIDDEN_SLOTS_FROM);
    assert_eq!(first_hidden_y, col_face_y(2).1 + 1);
    assert_eq!(rects[0], (LEFT_X0, first_hidden_y, LEFT_X1 - LEFT_X0 + 1,
                         COL_Y1 - first_hidden_y + 1));
    assert_eq!(rects[1], (RIGHT_X0, first_hidden_y, RIGHT_X1 - RIGHT_X0 + 1,
                         COL_Y1 - first_hidden_y + 1));
    assert_eq!(rects[2], (BTN_X0, BTN_Y0, BTN_X1 - BTN_X0 + 1,
                         BTN_Y1 - BTN_Y0 + 1));

    // Hidden action buttons land inside the blacked rectangles.
    for (s, want) in [(3, MarginButton::Up), (4, MarginButton::Down)] {
        let (x, y) = center_col_right(s);
        assert_eq!(hit_test(x, y), Some(want));
        assert!(contains(rects[1], x, y), "right slot {s} must be hidden");
        assert!(hidden_in_emu(want));
    }
    for s in 0..BTN_N {
        let (x, y) = center_bottom(s);
        let b = hit_test(x, y).unwrap();
        assert!(contains(rects[2], x, y), "bottom slot {s} must be hidden");
        assert!(hidden_in_emu(b));
    }
    // The buttons that stay visible are outside the hidden rectangles and
    // still usable.
    for s in 0..EMU_HIDDEN_SLOTS_FROM {
        let (g0, g1) = col_face_y(s);
        for &(x, y) in &[(LEFT_X0, g0), (LEFT_X1, g1), (RIGHT_X0, g0), (RIGHT_X1, g1)] {
            for r in rects {
                assert!(!contains(r, x, y), "visible column slot {s} at {x},{y} must not be hidden");
            }
        }
    }
    for (s, want) in [(1, MarginButton::Left), (2, MarginButton::Right)] {
        let (x, y) = center_col_right(s);
        assert_eq!(hit_test(x, y), Some(want));
        assert!(!hidden_in_emu(want));
    }
    for b in [MarginButton::Left, MarginButton::Right, MarginButton::Noop] {
        assert!(!hidden_in_emu(b), "{b:?} must stay usable");
    }
    for b in [MarginButton::Up, MarginButton::Down, MarginButton::Next,
              MarginButton::Enter, MarginButton::Quit] {
        assert!(hidden_in_emu(b), "{b:?} must be hidden");
    }
}

fn case_app_controls() {
    // Launcher app mode relabels: right slots 1/2 are PgUp/PgDn and bottom
    // slot 0 is Up, while the underlying MarginButton identities stay the same
    // so the touch service can queue them unchanged.
    assert_eq!(APP_PGUP_SLOT, 1);
    assert_eq!(APP_PGDN_SLOT, 2);
    assert_eq!(APP_UP_SLOT, 0);
    assert_eq!(APP_PGUP_LABEL, "PgUp");
    assert_eq!(APP_PGDN_LABEL, "PgDn");
    assert_eq!(APP_UP_LABEL, "Up");
    let (x, y) = center_col_right(APP_PGUP_SLOT);
    assert_eq!(hit_test(x, y), Some(MarginButton::Left));
    let (x, y) = center_col_right(APP_PGDN_SLOT);
    assert_eq!(hit_test(x, y), Some(MarginButton::Right));
    let (g0, g1) = btn_face_x(APP_UP_SLOT);
    assert_eq!(
        hit_test((g0 + g1) / 2, (BTN_Y0 + BTN_Y1) / 2),
        Some(MarginButton::Next)
    );
    // The rotated four-character labels fit inside the face between the
    // corner-radius insets at 2x (7x10 cell: rotated thickness is 14 px per
    // character, face height minus the two 10 px insets is 58 px).
    for (s, label) in [
        (APP_PGUP_SLOT, APP_PGUP_LABEL),
        (APP_PGDN_SLOT, APP_PGDN_LABEL),
    ] {
        let (a, b) = col_face_y(s);
        let inner = (b - a + 1) - 2 * BTN_RADIUS;
        assert!(
            label.len() as i32 * 14 <= inner,
            "slot {s} label {label} does not fit in {inner} px"
        );
    }
    // Bottom Up fits between the horizontal radius insets.
    let (a, b) = btn_face_x(APP_UP_SLOT);
    let inner_w = (b - a + 1) - 2 * BTN_RADIUS;
    assert!(APP_UP_LABEL.len() as i32 * 14 <= inner_w);
}

fn case_emu_controls() {
    // The second and third right-column buttons become Select and Start in
    // emulator mode; gbc.rs duplicates these same face bounds.
    assert_eq!(EMU_SELECT_SLOT, 1);
    assert_eq!(EMU_START_SLOT, 2);
    assert_eq!(RIGHT_X0, 365);
    assert_eq!(RIGHT_X1, 409);
    assert_eq!(col_face_y(EMU_SELECT_SLOT), (127, 204));
    assert_eq!(col_face_y(EMU_START_SLOT), (207, 284));

    for (s, want) in [
        (EMU_SELECT_SLOT, EmuMarginButton::Select),
        (EMU_START_SLOT, EmuMarginButton::Start),
    ] {
        let (g0, g1) = col_face_y(s);
        for &(x, y) in &[
            (RIGHT_X0, g0),
            (RIGHT_X1, g1),
            ((RIGHT_X0 + RIGHT_X1) / 2, (g0 + g1) / 2),
        ] {
            assert_eq!(emu_right_button(x, y), Some(want), "right slot {s} at {x},{y}");
        }
    }
    // The top, hidden lower slots, gaps and the rest of the glass are not
    // emulator margin buttons.
    for s in [0, 3, 4] {
        let (g0, g1) = col_face_y(s);
        assert_eq!(emu_right_button(RIGHT_X0, (g0 + g1) / 2), None, "right slot {s}");
    }
    let (_, g1) = col_face_y(EMU_SELECT_SLOT);
    assert_eq!(emu_right_button(RIGHT_X0, g1 + 1), None, "separator after Select");
    let (g0, _) = col_face_y(EMU_START_SLOT);
    assert_eq!(emu_right_button(RIGHT_X0, g0 - 1), None, "separator before Start");
    assert_eq!(emu_right_button((LEFT_X0 + LEFT_X1) / 2, 100), None, "left column");
    assert_eq!(emu_right_button(200, 100), None, "framebuffer");
    // The ordinary margin hit test still identifies the slots underneath.
    let (sx, sy) = center_col_right(EMU_SELECT_SLOT);
    assert_eq!(hit_test(sx, sy), Some(MarginButton::Left));
    let (tx, ty) = center_col_right(EMU_START_SLOT);
    assert_eq!(hit_test(tx, ty), Some(MarginButton::Right));
}

fn case_emu_volume() {
    // The third left-column button down becomes the emulator volume control.
    assert_eq!(EMU_VOLUME_SLOT, 2);
    assert_eq!(col_face_y(EMU_VOLUME_SLOT), (207, 284));
    assert_eq!(EMU_VOLUME_LABELS, ["MUTE", "25%", "50%", "75%", "100%"]);
    let (g0, g1) = col_face_y(EMU_VOLUME_SLOT);
    for &(x, y) in &[
        (LEFT_X0, g0),
        (LEFT_X1, g1),
        ((LEFT_X0 + LEFT_X1) / 2, (g0 + g1) / 2),
    ] {
        assert!(emu_volume_hit(x, y), "volume face at {x},{y}");
    }
    for s in [0, 1, 3, 4] {
        let (a, b) = col_face_y(s);
        assert!(!emu_volume_hit((LEFT_X0 + LEFT_X1) / 2, (a + b) / 2), "left slot {s}");
    }
    assert!(!emu_volume_hit(RIGHT_X0, (g0 + g1) / 2), "right column");
    assert!(!emu_volume_hit(200, (g0 + g1) / 2), "framebuffer");
    assert!(!emu_volume_hit(LEFT_X0, g0 - 1), "separator before volume slot");
    assert!(!emu_volume_hit(LEFT_X0, g1 + 1), "separator after volume slot");

    // The label cycles MUTE -> 25% -> 50% -> 75% -> 100% -> MUTE.
    let mut state = 0u8;
    for want in [1u8, 2, 3, 4, 0, 1] {
        state = emu_volume_next(state);
        assert_eq!(state, want);
        assert!(!EMU_VOLUME_LABELS[state as usize].is_empty());
    }

    // Each label state maps to a linear 8.8 gain: 0, 25%, 50%, 75%, 100%.
    assert_eq!(emu_volume_gain_q8(0), 0);
    assert_eq!(emu_volume_gain_q8(1), 64);
    assert_eq!(emu_volume_gain_q8(2), 128);
    assert_eq!(emu_volume_gain_q8(3), 192);
    assert_eq!(emu_volume_gain_q8(4), 256);
    assert_eq!(emu_volume_gain_q8(5), 256, "out of range clamps to unity");
}

fn case_emu_hold() {
    // The topmost right-column button is the emulator Hold key.
    assert_eq!(EMU_HOLD_SLOT, 0);
    let (g0, g1) = col_face_y(EMU_HOLD_SLOT);
    for &(x, y) in &[
        (RIGHT_X0, g0),
        (RIGHT_X1, g1),
        ((RIGHT_X0 + RIGHT_X1) / 2, (g0 + g1) / 2),
    ] {
        assert!(emu_hold_hit(x, y), "hold face at {x},{y}");
    }
    for s in 1..COL_N {
        let (a, b) = col_face_y(s);
        assert!(!emu_hold_hit((RIGHT_X0 + RIGHT_X1) / 2, (a + b) / 2), "right slot {s}");
    }
    assert!(!emu_hold_hit(LEFT_X0, (g0 + g1) / 2), "left column");
    assert!(!emu_hold_hit(200, (g0 + g1) / 2), "framebuffer");
    assert!(!emu_hold_hit(RIGHT_X0, g0 - 1), "above hold slot");
    assert!(!emu_hold_hit(RIGHT_X0, g1 + 1), "separator after hold slot");
    // Select and Start remain the next two slots down.
    assert_eq!(EMU_SELECT_SLOT, 1);
    assert_eq!(EMU_START_SLOT, 2);
    // Left column second button down is the Load/Save label.
    assert_eq!(EMU_LOAD_SLOT, 1);
    assert_eq!(EMU_LOAD_LABEL, "LOAD");
    assert_eq!(EMU_SAVE_LABEL, "SAVE");
    assert_eq!(col_face_y(EMU_LOAD_SLOT), (127, 204));
    let (l0, l1) = col_face_y(EMU_LOAD_SLOT);
    for &(x, y) in &[
        (LEFT_X0, l0),
        (LEFT_X1, l1),
        ((LEFT_X0 + LEFT_X1) / 2, (l0 + l1) / 2),
    ] {
        assert!(emu_state_hit(x, y), "load/save face at {x},{y}");
    }
    for s in 0..COL_N {
        if s != EMU_LOAD_SLOT {
            let (a, b) = col_face_y(s);
            assert!(!emu_state_hit((LEFT_X0 + LEFT_X1) / 2, (a + b) / 2), "left slot {s}");
        }
    }
    assert!(!emu_state_hit((RIGHT_X0 + RIGHT_X1) / 2, (l0 + l1) / 2), "right column");
    assert!(!emu_state_hit(LEFT_X0, l0 - 1), "above load/save slot");
    assert!(!emu_state_hit(LEFT_X0, l1 + 1), "separator after load/save slot");
    assert_eq!(EMU_VOLUME_SLOT, 2);
}

fn case_fb_tap() {
    // A press inside the 320x400 framebuffer maps to framebuffer coordinates
    // and is not a margin button; the margins and status strip are not taps.
    assert_eq!(fb_point(FB_X0, FB_Y0), Some((0, 0)));
    assert_eq!(fb_point(FB_X1, FB_Y1), Some((FB_W - 1, FB_H - 1)));
    assert_eq!(fb_point(200, 245), Some((155, 200)));
    assert_eq!(hit_test(200, 245), None);
    assert_eq!(fb_point(FB_X0 - 1, FB_Y0), None);
    assert_eq!(fb_point(FB_X1 + 1, FB_Y0), None);
    assert_eq!(fb_point(FB_X0, FB_Y0 - 1), None);
    assert_eq!(fb_point(FB_X0, FB_Y1 + 1), None);
    let (x, y) = center_col_right(1);
    assert_eq!(fb_point(x, y), None);
    let (x, y) = center_bottom(1);
    assert_eq!(fb_point(x, y), None);
    // The wire code keeps (0, 0) distinct from an empty queue and round-trips
    // both corners.
    assert_eq!(tap_code(0, 0), TAP_PRESENT);
    for (fx, fy) in [(0, 0), (FB_W - 1, FB_H - 1), (155, 200)] {
        let c = tap_code(fx, fy);
        assert!(c & TAP_PRESENT != 0);
        assert_eq!(((c >> 10) & 0x3FF) as i32, fx);
        assert_eq!((c & 0x3FF) as i32, fy);
    }
}

fn case_layout_slots() {
    // Every face maps to its slot number and agrees with the console buttons.
    for s in 0..COL_N {
        let (x, y) = center_col_left(s);
        assert_eq!(slot_at(x, y), Some(SLOT_LEFT0 + s as usize));
        let (x, y) = center_col_right(s);
        assert_eq!(slot_at(x, y), Some(SLOT_RIGHT0 + s as usize));
    }
    for s in 0..BTN_N {
        let (x, y) = center_bottom(s);
        assert_eq!(slot_at(x, y), Some(SLOT_BOTTOM0 + s as usize));
    }
    assert_eq!(SLOT_COUNT, 13);
    // Gaps, the framebuffer and the status strip are not slots.
    assert_eq!(slot_at(200, 245), None);
    assert_eq!(slot_at(200, 10), None);
    let (_, g1) = col_face_y(0);
    assert_eq!(slot_at(LEFT_X0 + 5, g1 + 1), None);
    // A slot is exactly where hit_test sees a button.
    for y in 0..PANEL_H {
        for x in 0..PANEL_W {
            assert_eq!(slot_at(x, y).is_some(), hit_test(x, y).is_some(), "({x},{y})");
        }
    }
    // Clamping keeps a slid touch inside the framebuffer.
    assert_eq!(fb_clamp(0, 0), (0, 0));
    assert_eq!(fb_clamp(PANEL_W, PANEL_H), (FB_W - 1, FB_H - 1));
    assert_eq!(fb_clamp(200, 245), (155, 200));
    // Labels stop at the first NUL and reject non-printable bytes.
    let mut sl = EMPTY_SLOT;
    sl.label[..4].copy_from_slice(b"PgUp");
    assert_eq!(sl.label_str(), "PgUp");
    sl.label = *b"Enter\0\0\0";
    assert_eq!(sl.label_str(), "Enter");
    sl.label = *b"12345678";
    assert_eq!(sl.label_str(), "12345678");
    sl.label[2] = 0x07;
    assert_eq!(sl.label_str(), "");
    assert_eq!(core::mem::size_of::<Slot>(), 12);
    assert_eq!(core::mem::size_of::<Layout>(), 156);
    assert_eq!(arrow_for(KEY_UP), Some(0x2191));
    assert_eq!(arrow_for(KEY_ENTER), None);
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
        "emu_hidden" => case_emu_hidden(),
        "app_controls" => case_app_controls(),
        "emu_controls" => case_emu_controls(),
        "emu_volume" => case_emu_volume(),
        "emu_hold" => case_emu_hold(),
        "fb_tap" => case_fb_tap(),
        "layout_slots" => case_layout_slots(),
        other => panic!("unknown case {other}"),
    }
}

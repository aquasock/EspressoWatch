//! Host harness for `userland/apps/src/ui.rs`. Built and run by
//! `tools/tests/ui_tests.py`.

#[path = "../../../userland/apps/src/ui.rs"]
mod ui;

use ui::*;

const W: i32 = 320;
const H: i32 = 400;
const ALL: Rect = rect(0, 0, W, H);
const NONE: Rect = rect(0, 0, 0, 0);

struct Mem(Vec<u16>);

impl Mem {
    fn new() -> Mem {
        Mem(vec![0x1234; (W * H) as usize])
    }
    fn at(&self, x: i32, y: i32) -> u16 {
        self.0[(y * W + x) as usize]
    }
    /// Bounding box of `c`.
    fn bounds(&self, c: u16) -> Option<Rect> {
        let mut b: Option<(i32, i32, i32, i32)> = None;
        for y in 0..H {
            for x in 0..W {
                if self.at(x, y) == c {
                    let (a, t, r, l) = b.unwrap_or((x, y, x, y));
                    b = Some((a.min(x), t.min(y), r.max(x), l.max(y)));
                }
            }
        }
        b.map(|(a, t, r, l)| rect(a, t, r - a + 1, l - t + 1))
    }
}

impl Canvas for Mem {
    fn fill(&mut self, r: Rect, color: u16) {
        assert!(r.w > 0 && r.h > 0 && r.x >= 0 && r.y >= 0 && r.x + r.w <= W && r.y + r.h <= H, "{r:?}");
        for y in r.y..r.y + r.h {
            for x in r.x..r.x + r.w {
                self.0[(y * W + x) as usize] = color;
            }
        }
    }
}

/// Runs one input event through `f` with drawing off.
fn pass<R>(ui: &mut Ui, t: Touch, f: impl FnOnce(&mut Ui, &mut Painter) -> R) -> R {
    let mut m = Mem::new();
    ui.begin(t);
    let r = f(ui, &mut Painter::new(&mut m, NONE));
    ui.end();
    assert!(m.0.iter().all(|&p| p == 0x1234), "an input pass drew");
    r
}

fn case_button() {
    use Touch::*;
    let r = rect(10, 20, 100, 40);
    let run = |seq: &[Touch], enabled: bool| -> Vec<bool> {
        let mut ui = Ui::new(H);
        seq.iter().map(|&t| pass(&mut ui, t, |ui, p| ui.button(p, 1, r, b"Go", enabled))).collect()
    };
    assert_eq!(run(&[Down(50, 40), Up(50, 40)], true), [false, true], "fires on release");
    assert_eq!(run(&[Down(10, 20), Up(109, 59)], true), [false, true], "corners are inside");
    assert_eq!(run(&[Down(110, 40), Up(50, 40)], true), [false, false], "landed outside");
    assert_eq!(run(&[Down(50, 40), Move(50, 90), Up(50, 90)], true), [false; 3], "slid off");
    assert_eq!(run(&[Down(50, 40), Move(50, 90), Move(50, 40), Up(50, 40)], true), [false, false, false, true], "slid back");
    assert_eq!(run(&[Down(50, 40), Cancel, Up(50, 40)], true), [false; 3], "cancelled");
    assert_eq!(run(&[Down(50, 40), Up(50, 40)], false), [false; 2], "disabled");
    // Two buttons: the one the finger landed on keeps the gesture.
    let q = rect(120, 20, 100, 40);
    let mut ui = Ui::new(H);
    let mut both = |t| pass(&mut ui, t, |ui, p| (ui.button(p, 1, r, b"A", true), ui.button(p, 2, q, b"B", true)));
    both(Down(50, 40));
    both(Move(150, 40));
    assert_eq!(both(Up(150, 40)), (false, false));
    // The face lights while held, and only the button's rows are damaged.
    let mut ui = Ui::new(H);
    ui.take_damage();
    pass(&mut ui, Down(50, 40), |ui, p| ui.button(p, 1, r, b"Go", true));
    assert_eq!(ui.take_damage(), Some((20, 40)));
    let mut m = Mem::new();
    ui.begin(None);
    ui.button(&mut Painter::new(&mut m, ALL), 1, r, b"Go", true);
    assert_eq!(m.at(14, 24), GREEN);
    pass(&mut ui, Up(50, 40), |ui, p| ui.button(p, 1, r, b"Go", true));
    assert_eq!(ui.take_damage(), Some((20, 40)));
    assert_eq!(ui.take_damage(), Option::None);
    ui.button(&mut Painter::new(&mut m, ALL), 1, r, b"Go", true);
    assert_eq!(m.at(14, 24), GREY);
}

fn case_toggle() {
    use Touch::*;
    let r = rect(0, 74, W, 32);
    let mut ui = Ui::new(H);
    let mut on = false;
    for want in [true, false, true] {
        for t in [Down(300, 90), Up(300, 90)] {
            if pass(&mut ui, t, |ui, p| ui.toggle(p, 1, r, b"Auto", on, true)) {
                on = !on;
            }
        }
        assert_eq!(on, want);
    }
    let mut m = Mem::new();
    ui.toggle(&mut Painter::new(&mut m, ALL), 1, r, b"Auto", true, true);
    assert_eq!(m.at(280, 90), GREEN);
    ui.toggle(&mut Painter::new(&mut m, ALL), 1, r, b"Auto", false, true);
    assert!(m.bounds(GREEN).is_none());
}

fn case_list() {
    use Touch::*;
    let r = rect(2, 160, 316, 188);
    let mut ui = Ui::new(H);
    let mut st = List::default();
    let mut go = |ui: &mut Ui, st: &mut List, n, t| pass(ui, t, |ui, p| ui.list(p, 1, r, 40, n, st, Option::None, |_, _, _, _| {}));
    go(&mut ui, &mut st, 8, Down(50, 165));
    assert_eq!(go(&mut ui, &mut st, 8, Up(52, 170)), Some(0), "tap selects");
    go(&mut ui, &mut st, 8, Down(50, 300));
    assert_eq!(go(&mut ui, &mut st, 8, Move(50, 292)), Option::None);
    assert_eq!(st.scroll, 0, "a small wobble does not scroll");
    assert_eq!(go(&mut ui, &mut st, 8, Up(50, 292)), Some(3));
    ui.take_damage();
    go(&mut ui, &mut st, 8, Down(50, 300));
    go(&mut ui, &mut st, 8, Move(50, 250));
    assert_eq!(st.scroll, 50);
    assert_eq!(ui.take_damage(), Some((160, 188)));
    go(&mut ui, &mut st, 8, Move(50, -500));
    assert_eq!(st.scroll, 320 - 188, "clamped at the end");
    assert_eq!(go(&mut ui, &mut st, 8, Up(50, 200)), Option::None, "a drag does not select");
    go(&mut ui, &mut st, 8, Down(50, 340));
    assert_eq!(go(&mut ui, &mut st, 8, Up(50, 340)), Some(7), "tap with an offset");
    go(&mut ui, &mut st, 2, None);
    assert_eq!(st.scroll, 0, "a shorter list pulls the scroll back");
    go(&mut ui, &mut st, 2, Down(50, 300));
    assert_eq!(go(&mut ui, &mut st, 2, Up(50, 300)), Option::None, "below the last row");
    go(&mut ui, &mut st, 0, Down(50, 170));
    assert_eq!(go(&mut ui, &mut st, 0, Up(50, 170)), Option::None, "empty");

    let mut st = List::default();
    st.show(7, 40, 188);
    assert_eq!(st.scroll, 132);
    st.show(4, 40, 188);
    assert_eq!(st.scroll, 132, "already visible");
    st.show(0, 40, 188);
    assert_eq!(st.scroll, 0);

    // Rows never draw outside the list, and the selection bar is where it is.
    let mut m = Mem::new();
    let mut st = List::default();
    st.scroll = 20;
    ui.list(&mut Painter::new(&mut m, ALL), 1, r, 40, 8, &mut st, Some(1), |p, _, rr, _| p.fill(rr, 0xAAAA));
    assert_eq!(m.bounds(0xAAAA), Some(rect(2, 160, 310, 188)));
    let mut m = Mem::new();
    ui.list(&mut Painter::new(&mut m, rect(0, 0, 300, H)), 1, r, 40, 8, &mut st, Some(1), |_, _, _, _| {});
    assert_eq!(m.bounds(GREEN), Some(rect(2, 180, 298, 40)));
}

fn case_text() {
    let draw = |s: &[u8], max_w| {
        let mut m = Mem::new();
        let w = Painter::new(&mut m, ALL).text(s, 10, 10, max_w, 2, WHITE);
        (w, m)
    };
    assert_eq!(draw(b"abc", 42).0, 42);
    assert_eq!(draw(b"abcdef", 70).0, 70);
    assert!(draw(b"abcdef", 70).1 .0 == draw(b"ab...", 70).1 .0, "ellipsis");
    assert_eq!(draw(b"abcdef", 0).0, 0);
    assert_eq!(draw(b"abcdef", 28).0, 28, "only dots fit");
    assert!(draw(&[0xC3], 14).1 .0 == draw(b"?", 14).1 .0, "outside the font");
    // Clipping cuts glyphs without moving them.
    let full = draw(b"WWWW", 200).1;
    let mut m = Mem::new();
    let clip = rect(15, 13, 21, 9);
    Painter::new(&mut m, clip).text(b"WWWW", 10, 10, 200, 2, WHITE);
    for y in 0..H {
        for x in 0..W {
            let want = if clip.contains(x, y) { full.at(x, y) } else { 0x1234 };
            assert_eq!(m.at(x, y), want);
        }
    }
    let mut b = [0u8; 11];
    for v in [0, 7, -1, -47, 127, -128, 1234567890, i32::MAX, i32::MIN] {
        assert_eq!(int(v, &mut b), v.to_string().as_bytes());
    }
}

fn case_dialog() {
    use Touch::*;
    let mut ui = Ui::new(H);
    let under = rect(0, 130, W, 140);
    let mut go = |t| {
        pass(&mut ui, t, |ui, p| {
            ui.block(true);
            let hit = ui.button(p, 1, under, b"Under", true);
            ui.block(false);
            assert!(!hit, "a blocked widget fired");
            ui.confirm(p, W, b"Sure?", b"note", b"Yes")
        })
    };
    go(Down(90, 230));
    assert_eq!(go(Up(90, 230)), Some(false));
    go(Down(230, 230));
    assert_eq!(go(Up(230, 230)), Some(true));
    go(Down(160, 150));
    assert_eq!(go(Up(160, 150)), Option::None, "the text is not a button");
    go(Down(90, 230));
    assert_eq!(go(Up(230, 230)), Option::None, "slid from Cancel to Yes");
}

fn case_damage() {
    let mut ui = Ui::new(H);
    assert_eq!(ui.take_damage(), Some((0, H)), "a new screen is all damaged");
    assert_eq!(ui.take_damage(), None);
    ui.damage(rect(0, 31, 10, 4));
    assert_eq!(ui.take_damage(), Some((30, 6)), "even rows");
    ui.damage(rect(0, 10, 1, 2));
    ui.damage(rect(0, 100, 1, 2));
    assert_eq!(ui.take_damage(), Some((10, 92)));
    ui.damage(rect(0, 390, 1, 50));
    assert_eq!(ui.take_damage(), Some((390, 10)));
    ui.damage(rect(0, 500, 1, 5));
    assert_eq!(ui.take_damage(), None);
}

fn main() {
    let case = std::env::args().nth(1).unwrap_or_default();
    match case.as_str() {
        "button" => case_button(),
        "toggle" => case_toggle(),
        "list" => case_list(),
        "text" => case_text(),
        "dialog" => case_dialog(),
        "damage" => case_damage(),
        _ => {
            eprintln!("unknown case {case}");
            std::process::exit(2);
        }
    }
}

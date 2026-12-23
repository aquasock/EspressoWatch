//! Host harness for `userland/apps/src/launcher_apps.rs`. Built and run by
//! `tools/tests/launcher_apps_tests.py`.

extern crate alloc;

#[path = "../../../userland/apps/src/launcher_apps.rs"]
mod launcher_apps;

use launcher_apps::*;

fn case_pgm() {
    let mut f = b"P5\n64 64\n255\n".to_vec();
    f.extend(std::iter::repeat(7u8).take(64 * 64));
    let (w, h, m, px) = parse_pgm(&f).unwrap();
    assert_eq!((w, h, m, px.len()), (64, 64, 255, 4096));
    assert!(px.iter().all(|&b| b == 7));
    // Comments and other whitespace in the header.
    let mut f = b"P5 # an icon\n2\t# w\n 2\r\n255 ".to_vec();
    f.extend([0u8, 85, 170, 255]);
    let (w, h, _, px) = parse_pgm(&f).unwrap();
    assert_eq!((w, h, px), (2, 2, &[0u8, 85, 170, 255][..]));
    // A pixel byte that looks like whitespace right after the header is data.
    let f = b"P5 1 1 255\n\n";
    assert_eq!(parse_pgm(f).unwrap().3, b"\n");
    assert!(parse_pgm(b"P5 2 2 255\n\0\0\0").is_none(), "short");
    assert!(parse_pgm(b"P2 1 1 255\n0").is_none(), "ASCII PGM");
    assert!(parse_pgm(b"P6 1 1 255\n000").is_none(), "PPM");
    assert!(parse_pgm(b"P5 1 1 65535\n00").is_none(), "16-bit");
    assert!(parse_pgm(b"P5 1 1 0\n0").is_none(), "maxval 0");
    assert!(parse_pgm(b"P5 1 1 255").is_none(), "no end of header");
    assert!(parse_pgm(b"P5 x 1 255\n0").is_none());
    assert!(parse_pgm(b"").is_none());
}

fn case_level() {
    // The rounding tools/launcher_icons.py used: (a * 3 + 127) // 255.
    for a in 0..=255u8 {
        assert_eq!(coverage_level(a, 255) as usize, (a as usize * 3 + 127) / 255, "a={a}");
    }
    assert_eq!(coverage_level(15, 15), 3);
    assert_eq!(coverage_level(200, 15), 3, "clamped to maxval");
    assert_eq!(coverage_level(0, 1), 0);
}

fn case_order() {
    let apps = [
        ("clock.desktop", "Clock"),
        ("files.desktop", "Files"),
        ("about.desktop", "about"),
        ("gbc-menu.desktop", "GBC"),
        ("zed.desktop", "Clock"),
    ];
    let order = "# grid\nfiles.desktop\n\n  gbc-menu.desktop \nmissing.desktop\nfiles.desktop\n";
    let got: Vec<&str> = grid_order(order, &apps).iter().map(|&k| apps[k].0).collect();
    assert_eq!(
        got,
        ["files.desktop", "gbc-menu.desktop", "about.desktop", "clock.desktop", "zed.desktop"],
        "listed first, missing and repeated ids skipped, the rest by name then id"
    );
    let got: Vec<&str> = grid_order("", &apps).iter().map(|&k| apps[k].0).collect();
    assert_eq!(got, ["about.desktop", "clock.desktop", "zed.desktop", "files.desktop", "gbc-menu.desktop"]);
    assert!(grid_order("a.desktop\n", &[]).is_empty());
}

fn main() {
    let name = std::env::args().nth(1).expect("case name");
    match name.as_str() {
        "pgm" => case_pgm(),
        "level" => case_level(),
        "order" => case_order(),
        other => panic!("unknown case {other}"),
    }
}

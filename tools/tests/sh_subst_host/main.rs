//! Host harness for the shell's pure `$(...)` parsing in
//! `userland/apps/src/sh_subst.rs`. Built and run by `tools/tests/sh_subst_tests.py`.

#[path = "../../../userland/apps/src/sh_subst.rs"]
mod sh_subst;

use sh_subst::*;

fn end_of(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let open = s.find("$(").expect("no $(");
    subst_end(b, open)
}

fn case_start() {
    assert!(is_subst_start(b"$(ls)", 0));
    assert!(is_subst_start(b"echo $(ls)", 5));
    assert!(!is_subst_start(b"$((1+2))", 0), "arithmetic is left literal");
    assert!(!is_subst_start(b"$HOME", 0));
    assert!(!is_subst_start(b"$", 0));
    assert!(!is_subst_start(b"($)", 1));
}

fn case_end() {
    assert_eq!(end_of("$(ls)"), Some(4));
    assert_eq!(end_of("echo $(ls) x"), Some(9));
    // Nested substitution and parentheses count.
    let s = "echo $(echo $(echo deep)) tail";
    assert_eq!(end_of(s), Some(s.find(") tail").unwrap()));
    let s = "x=$(echo (a) b)";
    assert_eq!(end_of(s), Some(s.len() - 1));
    // Quotes inside are tracked on their own: a ) inside them does not close.
    let s = "rom=$(files --pick \"$start\")";
    assert_eq!(end_of(s), Some(s.len() - 1));
    let s = "echo \"$(echo 'a ) b')\"";
    assert_eq!(end_of(s), Some(s.len() - 2));
    // Unterminated.
    assert_eq!(end_of("echo $(ls"), None);
    assert_eq!(end_of("echo $(echo \")\""), None);
}

fn case_assign() {
    assert!(is_assign_word(b"rom="));
    assert!(is_assign_word(b"_x1="));
    assert!(is_assign_word(b"p=/mnt/sd/media/gbc/retail/"));
    assert!(is_assign_word(b"p=a=b"));
    assert!(!is_assign_word(b"="));
    assert!(!is_assign_word(b"=x"));
    assert!(!is_assign_word(b"1x="));
    assert!(!is_assign_word(b"a-b="));
    assert!(!is_assign_word(b"rom"));
    assert!(!is_assign_word(b"--opt=val"));
    assert!(!is_assign_word(b"/bin/x=1"));
    assert!(!is_assign_word(b""));
}

fn unq(s: &str) -> Option<String> {
    let mut out = [0u8; 256];
    unquote_value(s.as_bytes(), &mut out).map(|n| String::from_utf8(out[..n].to_vec()).unwrap())
}

fn case_unquote() {
    assert_eq!(unq("plain").as_deref(), Some("plain"));
    assert_eq!(unq("").as_deref(), Some(""));
    assert_eq!(unq("\"a b\"").as_deref(), Some("a b"));
    assert_eq!(unq("'a b'").as_deref(), Some("a b"));
    assert_eq!(unq("a\"b c\"d").as_deref(), Some("ab cd"));
    assert_eq!(unq("'it\"s'").as_deref(), Some("it\"s"));
    assert_eq!(unq("\"it's\"").as_deref(), Some("it's"));
    assert_eq!(
        unq("/mnt/sd/media/gbc/retail/\"Beauty and the Beast (USA).gbc\"").as_deref(),
        Some("/mnt/sd/media/gbc/retail/Beauty and the Beast (USA).gbc")
    );
    assert_eq!(unq("a b"), None, "unquoted blank");
    assert_eq!(unq("a\tb"), None, "unquoted tab");
    assert_eq!(unq("\"open"), None, "unterminated quote");
    // Output longer than the buffer is truncated, not overrun.
    let mut small = [0u8; 4];
    assert_eq!(unquote_value(b"abcdef", &mut small), Some(4));
}

fn clean(s: &str, q: bool) -> String {
    let mut v = s.as_bytes().to_vec();
    let n = clean_output(&mut v, s.len(), q);
    String::from_utf8(v[..n].to_vec()).unwrap()
}

fn case_clean() {
    assert_eq!(clean("hello\n", false), "hello");
    assert_eq!(clean("hello\n\n\r\n", false), "hello");
    assert_eq!(clean("a\nb\tc\rd\n", false), "a b c d");
    assert_eq!(clean("a\0b", false), "ab");
    assert_eq!(clean("say \"hi\"\n", true), "say 'hi'");
    assert_eq!(clean("say \"hi\"\n", false), "say \"hi\"");
    assert_eq!(clean("\n", false), "");
    assert_eq!(clean("", false), "");
    // A ROM path survives untouched apart from the trailing newline.
    let p = "/mnt/sd/media/gbc/Pokemon - Crystal Version (USA, Europe).gbc";
    assert_eq!(clean(&format!("{p}\n"), true), p);
}

fn main() {
    let name = std::env::args().nth(1).expect("case name");
    match name.as_str() {
        "start" => case_start(),
        "end" => case_end(),
        "assign" => case_assign(),
        "unquote" => case_unquote(),
        "clean" => case_clean(),
        other => panic!("unknown case {other}"),
    }
}

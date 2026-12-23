//! Host harness for `userland/apps/src/xdg.rs`, the freedesktop parsing
//! `xdg-open` uses. Built and run by `tools/tests/xdg_tests.py`.

#[path = "../../../userland/apps/src/xdg.rs"]
mod xdg;

use xdg::*;

const TYPES: &str = "# comment\n\napplication/x-gameboy-rom\t\tgb\napplication/x-gameboy-color-rom gbc\ntext/plain  txt text conf\n";

fn case_mime() {
    assert_eq!(mime_for_name(TYPES, "/mnt/sd/media/gbc/zelda_dx.gbc"), Some("application/x-gameboy-color-rom"));
    assert_eq!(mime_for_name(TYPES, "tetris.gb"), Some("application/x-gameboy-rom"));
    assert_eq!(mime_for_name(TYPES, "/a/B.GBC"), Some("application/x-gameboy-color-rom"), "case");
    assert_eq!(mime_for_name(TYPES, "notes.conf"), Some("text/plain"), "later extension");
    assert_eq!(mime_for_name(TYPES, "/a/README"), None, "no extension");
    assert_eq!(mime_for_name(TYPES, "/a/.profile"), None, "dotfile");
    assert_eq!(mime_for_name(TYPES, "/a.d/file"), None, "dot in a folder name");
    assert_eq!(mime_for_name(TYPES, "x.zip"), None);
    assert_eq!(mime_for_name(TYPES, "x."), None);
    // "gb" must not match inside "gbc".
    assert_eq!(mime_for_name("a/gb gb\n", "z.gbc"), None);
}

const LIST: &str = "# defaults\n[Added Associations]\ninode/directory=other.desktop;\n\n[Default Applications]\ninode/directory=files.desktop;\napplication/x-gameboy-rom = missing.desktop; gbc.desktop;\n[Removed Associations]\ntext/plain=gbc.desktop;\n";

fn case_list() {
    let v: Vec<&str> = default_apps(LIST, "inode/directory").collect();
    assert_eq!(v, ["files.desktop"], "only the Default Applications group");
    let v: Vec<&str> = default_apps(LIST, "application/x-gameboy-rom").collect();
    assert_eq!(v, ["missing.desktop", "gbc.desktop"], "in order, spaces trimmed");
    assert_eq!(default_apps(LIST, "text/plain").count(), 0);
    assert_eq!(default_apps("", "x/y").count(), 0);
}

const ENTRY: &str = "[Desktop Entry]\nType=Application\nName=Game Boy\nExec=gbc %f\n\n[Desktop Action Other]\nExec=other\n";

fn case_desktop() {
    assert_eq!(desktop_key(ENTRY, "Exec"), Some("gbc %f"));
    assert_eq!(desktop_key(ENTRY, "Name"), Some("Game Boy"));
    assert_eq!(desktop_key(ENTRY, "Icon"), None);
    assert_eq!(desktop_key("[Desktop Action X]\nExec=x\n", "Exec"), None, "other group");
    assert_eq!(desktop_key("[Desktop Entry]\nExec = a b\n", "Exec"), Some("a b"));
}

fn exec(e: &str, path: &str) -> Option<Vec<String>> {
    let mut out = [0u8; 256];
    let mut starts = [0usize; 8];
    let n = expand_exec(e, path, &mut out, &mut starts)?;
    Some(
        (0..n)
            .map(|k| {
                let s = &out[starts[k]..];
                let end = s.iter().position(|&c| c == 0).unwrap();
                String::from_utf8(s[..end].to_vec()).unwrap()
            })
            .collect(),
    )
}

fn v(a: &[&str]) -> Option<Vec<String>> {
    Some(a.iter().map(|s| s.to_string()).collect())
}

fn case_exec() {
    let rom = "/mnt/sd/media/gbc/Pokemon - Crystal (USA).gbc";
    assert_eq!(exec("gbc %f", rom), v(&["gbc", rom]), "path with spaces is one argument");
    assert_eq!(exec("files %F", "/a"), v(&["files", "/a"]));
    assert_eq!(exec("x %u %U", "/a"), v(&["x", "/a", "/a"]));
    assert_eq!(exec("gbc", rom), v(&["gbc"]), "no field code: file not passed");
    assert_eq!(exec("app %i %c %k %f", "/a"), v(&["app", "/a"]), "other codes dropped");
    assert_eq!(exec("echo 100%%", "/a"), v(&["echo", "100%"]));
    assert_eq!(exec("a  --x=%f\t b", "/p"), v(&["a", "--x=/p", "b"]));
    assert_eq!(exec("\"/bin/my app\" \"a \\\"q\\\" \\\\ \\$\"", "/p"), v(&["/bin/my app", "a \"q\" \\ $"]));
    assert_eq!(exec("a \"\"", "/p"), v(&["a", ""]), "empty quoted argument kept");
    assert_eq!(exec("a \"open", "/p"), None, "unterminated quote");
    assert_eq!(exec("", "/p"), v(&[]));
    assert_eq!(exec("files %f", ""), v(&["files"]), "no file: the code is removed");
    assert_eq!(exec("x --in=%f", ""), v(&["x", "--in="]));
    // Does not fit.
    let mut out = [0u8; 8];
    let mut starts = [0usize; 8];
    assert_eq!(expand_exec("gbc %f", "/long/path", &mut out, &mut starts), None);
    let mut out = [0u8; 64];
    let mut starts = [0usize; 1];
    assert_eq!(expand_exec("a b", "/p", &mut out, &mut starts), None, "too many arguments");
}

fn main() {
    let name = std::env::args().nth(1).expect("case name");
    match name.as_str() {
        "mime" => case_mime(),
        "list" => case_list(),
        "desktop" => case_desktop(),
        "exec" => case_exec(),
        other => panic!("unknown case {other}"),
    }
}

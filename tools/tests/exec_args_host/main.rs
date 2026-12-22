//! Host harness for the kernel's pure exec pieces in `kernel/src/fs/exec_args.rs`:
//! `#!` line parsing and the argument blob. Built and run by
//! `tools/tests/exec_args_tests.py`.

#[path = "../../../kernel/src/fs/exec_args.rs"]
mod exec_args;

use exec_args::*;

fn sb(head: &str, whole: bool) -> Option<Result<(String, Option<String>), ()>> {
    parse_shebang(head.as_bytes(), whole).map(|r| {
        r.map(|(i, a)| {
            (
                String::from_utf8(i.to_vec()).unwrap(),
                a.map(|a| String::from_utf8(a.to_vec()).unwrap()),
            )
        })
    })
}

fn ok(i: &str, a: Option<&str>) -> Option<Result<(String, Option<String>), ()>> {
    Some(Ok((i.to_string(), a.map(|s| s.to_string()))))
}

fn case_shebang() {
    assert_eq!(sb("#!/bin/sh\necho hi\n", false), ok("/bin/sh", None));
    assert_eq!(sb("#! /bin/sh\n", false), ok("/bin/sh", None), "space after #!");
    assert_eq!(sb("#!/bin/sh\r\n", false), ok("/bin/sh", None), "CRLF");
    // Linux passes everything after the interpreter as ONE argument.
    assert_eq!(sb("#!/bin/sh -x -e  \n", false), ok("/bin/sh", Some("-x -e")));
    assert_eq!(sb("#!/bin/sh\t-x\n", false), ok("/bin/sh", Some("-x")));
    // A file that is only a #! line with no newline.
    assert_eq!(sb("#!/bin/sh", true), ok("/bin/sh", None));
    // Not a script: left to the ELF loader.
    assert_eq!(sb("\x7fELF....", false), None);
    assert_eq!(sb("# comment\n", false), None);
    assert_eq!(sb("#", true), None);
    assert_eq!(sb("", true), None);
    // A #! line with no interpreter, or longer than what was read.
    assert_eq!(sb("#!\n", false), Some(Err(())));
    assert_eq!(sb("#!   \n", false), Some(Err(())));
    let long = format!("#!/bin/{}", "x".repeat(SHEBANG_MAX));
    assert_eq!(sb(&long[..SHEBANG_MAX], false), Some(Err(())));
}

fn word(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn cstr(b: &[u8], base: u32, p: u32) -> String {
    let o = (p - base) as usize;
    let e = b[o..].iter().position(|&c| c == 0).unwrap();
    String::from_utf8(b[o..o + e].to_vec()).unwrap()
}

fn case_blob() {
    let argv = ["sh", "-c", "echo $1"];
    let envp = ["PATH=/bin", "HOME=/root"];
    let len = blob_len(&argv, &envp);
    assert_eq!(len % 4, 0);
    let ptrs = 4 + (3 + 1 + 2 + 1) * 4;
    let strs = 3 + 3 + 8 + 10 + 11;
    assert_eq!(len, (ptrs + strs + 3) & !3);
    let base = 0x3c10_0000u32;
    let mut b = vec![0xAAu8; len];
    write_blob(&mut b, base, &argv, &envp);
    assert_eq!(word(&b, 0), 3, "argc");
    for (k, a) in argv.iter().enumerate() {
        assert_eq!(cstr(&b, base, word(&b, 4 + k * 4)), *a);
    }
    assert_eq!(word(&b, 4 + 3 * 4), 0, "argv NULL");
    // envp starts right after argv's NULL, which is where libc's environ() looks.
    let env0 = 4 + (3 + 1) * 4;
    for (k, e) in envp.iter().enumerate() {
        assert_eq!(cstr(&b, base, word(&b, env0 + k * 4)), *e);
    }
    assert_eq!(word(&b, env0 + 2 * 4), 0, "envp NULL");
    // Strings stay inside the blob.
    let last = word(&b, env0 + 4) - base;
    assert!(last as usize + "HOME=/root".len() < len);

    // An empty environment still has its NULL.
    let len = blob_len(&["ls"], &[]);
    let mut b = vec![0xAAu8; len];
    write_blob(&mut b, base, &["ls"], &[]);
    assert_eq!(word(&b, 0), 1);
    assert_eq!(word(&b, 8), 0, "argv NULL");
    assert_eq!(word(&b, 12), 0, "envp NULL");
    assert_eq!(cstr(&b, base, word(&b, 4)), "ls");
}

fn main() {
    let name = std::env::args().nth(1).expect("case name");
    match name.as_str() {
        "shebang" => case_shebang(),
        "blob" => case_blob(),
        other => panic!("unknown case {other}"),
    }
}

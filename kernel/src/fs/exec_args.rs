//! Pure pieces of starting a program, host-tested by `tools/tests/exec_args_tests.py`.
//!
//! * `#!` scripts, as Linux `binfmt_script` reads them: a file whose first two
//!   bytes are `#!` names its interpreter on the rest of the first line, with at
//!   most one optional argument (everything after the interpreter, trimmed, as a
//!   single word). The interpreter is started with
//!   `[interpreter, optional argument, script path, original argv[1..]]`.
//! * The argument blob the kernel writes at the top of a child's data slot, in
//!   the System V order: `[argc][argv...][NULL][envp...][NULL][strings]`.

/// How much of a file is read to find a `#!` line, like Linux's
/// `BINPRM_BUF_SIZE` (256 there). A first line longer than this is refused
/// rather than truncated.
pub const SHEBANG_MAX: usize = 128;

/// The interpreter and optional argument of a `#!` first line, as byte ranges
/// into `head`, or `None` when `head` does not start with `#!`.
/// `Some(Err(()))` means it does, but the line is unusable: no interpreter,
/// or no end of line within `head` while more of the file follows.
pub fn parse_shebang(head: &[u8], whole_file: bool) -> Option<Result<(&[u8], Option<&[u8]>), ()>> {
    if head.len() < 2 || head[0] != b'#' || head[1] != b'!' {
        return None;
    }
    let line_end = match head.iter().position(|&b| b == b'\n') {
        Some(e) => e,
        None if whole_file => head.len(),
        None => return Some(Err(())),
    };
    let mut line = &head[2..line_end];
    if let Some((&b'\r', rest)) = line.split_last() {
        line = rest;
    }
    let blank = |b: &u8| *b == b' ' || *b == b'\t';
    let start = line.iter().position(|b| !blank(b)).unwrap_or(line.len());
    let line = &line[start..];
    let interp_end = line.iter().position(blank).unwrap_or(line.len());
    let interp = &line[..interp_end];
    if interp.is_empty() {
        return Some(Err(()));
    }
    let rest = &line[interp_end..];
    let a = rest.iter().position(|b| !blank(b)).unwrap_or(rest.len());
    let b = rest.iter().rposition(|b| !blank(b)).map(|i| i + 1).unwrap_or(a);
    let arg = if a < b { Some(&rest[a..b]) } else { None };
    Some(Ok((interp, arg)))
}

/// Bytes the argument blob needs for these arguments and environment strings,
/// rounded up to a word.
pub fn blob_len(argv: &[&str], envp: &[&str]) -> usize {
    let ptrs = 4 + (argv.len() + 1 + envp.len() + 1) * 4;
    let strs: usize = argv.iter().chain(envp.iter()).map(|s| s.len() + 1).sum();
    (ptrs + strs + 3) & !3
}

/// Writes the blob into `out` (at least `blob_len` bytes), with pointers
/// computed as if `out` began at address `base`.
pub fn write_blob(out: &mut [u8], base: u32, argv: &[&str], envp: &[&str]) {
    let mut ptr_at = 4usize;
    let mut str_at = 4 + (argv.len() + 1 + envp.len() + 1) * 4;
    out[0..4].copy_from_slice(&(argv.len() as u32).to_le_bytes());
    let put_list = |list: &[&str], ptr_at: &mut usize, str_at: &mut usize, out: &mut [u8]| {
        for s in list {
            out[*ptr_at..*ptr_at + 4].copy_from_slice(&(base + *str_at as u32).to_le_bytes());
            out[*str_at..*str_at + s.len()].copy_from_slice(s.as_bytes());
            out[*str_at + s.len()] = 0;
            *ptr_at += 4;
            *str_at += s.len() + 1;
        }
        out[*ptr_at..*ptr_at + 4].copy_from_slice(&0u32.to_le_bytes());
        *ptr_at += 4;
    };
    put_list(argv, &mut ptr_at, &mut str_at, out);
    put_list(envp, &mut ptr_at, &mut str_at, out);
}

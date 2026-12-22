//! Pure parsing for the shell's `$(...)` command substitution.
//!
//! Kept free of libc so `tools/tests/sh_subst_host` can compile this exact file
//! with the host `rustc` and check it; `bin/sh.rs` includes it by path and does
//! the process work (pipe, `sh -c`, wait) itself.

/// True when `src[i..]` starts a command substitution: `$(` that is not the
/// `$((` of arithmetic expansion, which this shell does not implement and
/// leaves as literal text.
pub fn is_subst_start(src: &[u8], i: usize) -> bool {
    i + 1 < src.len()
        && src[i] == b'$'
        && src[i + 1] == b'('
        && !(i + 2 < src.len() && src[i + 2] == b'(')
}

/// Index of the `)` that closes the substitution whose `$(` is at `open`, or
/// `None` when it is unterminated. Quotes inside are tracked on their own,
/// independent of any quotes around the substitution, so `"$(cmd "a b")"`
/// closes at the right parenthesis; nested parentheses and `$(...)` count.
pub fn subst_end(src: &[u8], open: usize) -> Option<usize> {
    let mut depth = 1usize;
    let mut quote = 0u8;
    let mut i = open + 2;
    while i < src.len() {
        let c = src[i];
        if quote != 0 {
            if c == quote {
                quote = 0;
            }
        } else if c == b'\'' || c == b'"' {
            quote = c;
        } else if c == b'(' {
            depth += 1;
        } else if c == b')' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// True when `word`, the text of the current word so far, starts with `NAME=`
/// for a valid variable name, i.e. the substitution being expanded is part of
/// an assignment's value. POSIX never splits an assignment's value into words,
/// so the caller quotes the substituted text.
pub fn is_assign_word(word: &[u8]) -> bool {
    let mut eq = 0usize;
    while eq < word.len() && word[eq] != b'=' {
        eq += 1;
    }
    if eq == 0 || eq >= word.len() || word[0].is_ascii_digit() {
        return false;
    }
    let mut k = 0usize;
    while k < eq {
        let b = word[k];
        if !(b.is_ascii_alphanumeric() || b == b'_') {
            return false;
        }
        k += 1;
    }
    true
}

/// POSIX quote removal for an assignment value: copies `val` into `out`
/// without its quote characters, keeping blanks that are inside single or
/// double quotes, and returns the length, or `None` when the value holds an
/// unquoted blank (then the line is not an assignment) or a quote is left
/// open. `a"b c"d` gives `ab cd`; `/dir/"Name (USA).gbc"` gives the whole path.
pub fn unquote_value(val: &[u8], out: &mut [u8]) -> Option<usize> {
    let mut quote = 0u8;
    let mut w = 0usize;
    let mut r = 0usize;
    while r < val.len() {
        let c = val[r];
        r += 1;
        if quote != 0 {
            if c == quote {
                quote = 0;
                continue;
            }
        } else if c == b'\'' || c == b'"' {
            quote = c;
            continue;
        } else if c == b' ' || c == b'\t' {
            return None;
        }
        if w < out.len() {
            out[w] = c;
            w += 1;
        }
    }
    if quote != 0 {
        return None;
    }
    Some(w)
}

/// Normalises `buf[..n]`, a command's captured output, in place for splicing
/// into a one-line command and returns the new length. Trailing newlines are
/// removed as POSIX requires; remaining newlines, carriage returns and tabs
/// become spaces because the line holds no newlines; NUL bytes are dropped.
/// When the splice lands inside double quotes, a `"` in the output becomes `'`
/// so it cannot close them.
pub fn clean_output(buf: &mut [u8], n: usize, in_quotes: bool) -> usize {
    let mut end = n.min(buf.len());
    while end > 0 && (buf[end - 1] == b'\n' || buf[end - 1] == b'\r') {
        end -= 1;
    }
    let mut w = 0usize;
    let mut r = 0usize;
    while r < end {
        let mut c = buf[r];
        r += 1;
        if c == 0 {
            continue;
        }
        if c == b'\n' || c == b'\r' || c == b'\t' {
            c = b' ';
        } else if in_quotes && c == b'"' {
            c = b'\'';
        }
        buf[w] = c;
        w += 1;
    }
    w
}

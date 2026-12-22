#![no_std]
#![no_main]

//! `env [-i] [NAME=value...] [COMMAND [ARG...]]`: prints the environment, or
//! runs COMMAND with it plus the given assignments (`-i`: only them).

use libc::{arg, env_entry, getcwd_str, println, spawn_env, waitpid, PATH_MAX};

const MAX_ENV: usize = 32;

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    let mut i = 1;
    let mut clear = false;
    if i < argc {
        let first = unsafe { arg(argv, i) };
        if first == "-h" || first == "--help" {
            println!("Usage: env [-i] [NAME=value...] [COMMAND [ARG...]]");
            return 0;
        }
        if first == "-i" {
            clear = true;
            i += 1;
        }
    }

    // The new environment: inherited entries a later NAME=value does not
    // replace, then the assignments. Pointers into this process's own argument
    // blob, which the kernel NUL-terminated.
    let mut envp = [core::ptr::null::<u8>(); MAX_ENV + 1];
    let mut n = 0usize;
    let assign_start = i;
    while i < argc && unsafe { arg(argv, i) }.contains('=') {
        i += 1;
    }
    let assigns = assign_start..i;
    let replaced = |e: &str| {
        let key = &e[..e.find('=').unwrap_or(e.len())];
        assigns.clone().any(|k| {
            let a = unsafe { arg(argv, k) };
            a.len() > key.len() && a.as_bytes()[key.len()] == b'=' && a.starts_with(key)
        })
    };
    if !clear {
        let mut k = 0usize;
        while let Some(e) = env_entry(k) {
            if !replaced(e) && n < MAX_ENV {
                envp[n] = e.as_ptr();
                n += 1;
            }
            k += 1;
        }
    }
    for k in assigns.clone() {
        if n < MAX_ENV {
            envp[n] = unsafe { arg(argv, k) }.as_ptr();
            n += 1;
        }
    }

    if i >= argc {
        let mut has_pwd = false;
        for e in envp[..n].iter() {
            let s = unsafe { cstr(*e) };
            has_pwd |= s.starts_with("PWD=");
            println!("{}", s);
        }
        if !has_pwd && !clear {
            let mut cwd_buf = [0u8; PATH_MAX];
            println!("PWD={}", getcwd_str(&mut cwd_buf).unwrap_or("/"));
        }
        return 0;
    }

    let cmd = unsafe { arg(argv, i) };
    let mut path_buf = [0u8; 64];
    let cmd_path = if cmd.contains('/') {
        cmd
    } else {
        let p = b"/bin/";
        let b = cmd.as_bytes();
        let tot = (p.len() + b.len()).min(path_buf.len());
        path_buf[..p.len()].copy_from_slice(p);
        path_buf[p.len()..tot].copy_from_slice(&b[..tot - p.len()]);
        core::str::from_utf8(&path_buf[..tot]).unwrap_or(cmd)
    };
    let pid = spawn_env(cmd_path, unsafe { argv.offset(i as isize) }, envp.as_ptr());
    if pid < 0 {
        println!("env: '{}': No such file or directory", cmd);
        return 127;
    }
    let mut st = 0;
    let _ = waitpid(pid as i32, &mut st, 0);
    st
}

unsafe fn cstr(p: *const u8) -> &'static str {
    let mut len = 0usize;
    while *p.add(len) != 0 {
        len += 1;
    }
    core::str::from_utf8_unchecked(core::slice::from_raw_parts(p, len))
}

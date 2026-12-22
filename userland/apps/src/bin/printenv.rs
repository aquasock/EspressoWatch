#![no_std]
#![no_main]

//! `printenv [NAME...]`: this process's environment, as its parent passed it.
//! `PWD` comes from the working directory, since `sh` keeps it there rather
//! than in a variable.

use libc::{arg, env_entry, getcwd_str, getenv, println, PATH_MAX};

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    let mut cwd_buf = [0u8; PATH_MAX];
    let cwd = getcwd_str(&mut cwd_buf).unwrap_or("/");

    if argc <= 1 {
        let mut i = 0usize;
        let mut has_pwd = false;
        while let Some(e) = env_entry(i) {
            has_pwd |= e.starts_with("PWD=");
            println!("{}", e);
            i += 1;
        }
        if !has_pwd {
            println!("PWD={}", cwd);
        }
        return 0;
    }

    let mut found_all = true;
    for i in 1..argc {
        let name = unsafe { arg(argv, i) };
        match getenv(name) {
            Some(v) => println!("{}", v),
            None if name == "PWD" => println!("{}", cwd),
            None => found_all = false,
        }
    }
    if found_all { 0 } else { 1 }
}

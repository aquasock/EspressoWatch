#![no_std]
#![no_main]

//! Read the CST9217 touch controller through `/dev/touch0`.

use libc::{arg, close, ioctl, open, print, println, read};

const O_RDONLY: u32 = 1;

const TOUCH_IOC_CLEAR: u32 = 0x4902;
const TOUCH_IOC_LAST: u32 = 0x4903;

fn usage() {
    println!("Usage: touchpad <status|clear|last>");
    println!("  status   driver state, chip info and the last touch point");
    println!("  clear    reset the report/press counters");
    println!("  last     last point packed: down<<20 | x<<10 | y");
}

fn show_status() -> i32 {
    let fd = open("/dev/touch0", O_RDONLY);
    if fd < 0 {
        println!("touchpad: cannot open /dev/touch0");
        return 1;
    }
    let mut buf = [0u8; 1024];
    let n = read(fd as i32, &mut buf);
    close(fd as i32);
    if n > 0 {
        print!("{}", core::str::from_utf8(&buf[..n as usize]).unwrap_or(""));
        0
    } else {
        println!("touchpad: empty read from /dev/touch0");
        1
    }
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    if argc < 2 {
        return show_status();
    }
    match unsafe { arg(argv, 1) } {
        "status" => show_status(),
        "clear" => {
            let fd = open("/dev/touch0", O_RDONLY);
            if fd < 0 {
                println!("touchpad: cannot open /dev/touch0");
                return 1;
            }
            let rc = ioctl(fd as i32, TOUCH_IOC_CLEAR, 0);
            close(fd as i32);
            if rc < 0 {
                println!("touchpad: clear failed ({})", rc);
                1
            } else {
                0
            }
        }
        "last" => {
            let fd = open("/dev/touch0", O_RDONLY);
            if fd < 0 {
                println!("touchpad: cannot open /dev/touch0");
                return 1;
            }
            let rc = ioctl(fd as i32, TOUCH_IOC_LAST, 0);
            close(fd as i32);
            if rc < 0 {
                println!("touchpad: last failed ({})", rc);
                return 1;
            }
            if rc as usize == usize::MAX {
                println!("touchpad: no touch seen yet");
            } else {
                let v = rc as usize;
                println!(
                    "touchpad: down={} x={} y={}",
                    (v >> 20) & 1,
                    (v >> 10) & 0x3FF,
                    v & 0x3FF
                );
            }
            0
        }
        "help" | "--help" | "-h" => {
            usage();
            0
        }
        other => {
            println!("touchpad: unknown command '{}'", other);
            usage();
            1
        }
    }
}

#![no_std]
#![no_main]

//! Drive the DRV2605 haptic amplifier through `/dev/haptic0`.

use libc::{arg, close, ioctl, open, print, println, read, write};

const O_RDONLY: u32 = 1;
const O_WRONLY: u32 = 2;

// Mirrors kernel/src/drivers/haptic.rs.
const HAPTIC_IOC_TAP: u32 = 0x4801;
const HAPTIC_IOC_PLAY: u32 = 0x4802;
const HAPTIC_IOC_STOP: u32 = 0x4803;

fn usage() {
    println!("Usage: haptic <tap|stop|status|play <effect>>");
    println!("  tap          one strong click (effect 1)");
    println!("  play <1-123> play a waveform from the ERM library");
    println!("  stop         stop playback");
    println!("  status       driver state and DRV2605 register readback");
}

fn show_status() -> i32 {
    let fd = open("/dev/haptic0", O_RDONLY);
    if fd < 0 {
        println!("haptic: cannot open /dev/haptic0");
        return 1;
    }
    let mut buf = [0u8; 512];
    let n = read(fd as i32, &mut buf);
    close(fd as i32);
    if n > 0 {
        print!("{}", core::str::from_utf8(&buf[..n as usize]).unwrap_or(""));
        0
    } else {
        println!("haptic: empty read from /dev/haptic0");
        1
    }
}

fn do_ioctl(cmd: u32, val: usize) -> isize {
    let fd = open("/dev/haptic0", O_WRONLY);
    if fd < 0 {
        println!("haptic: cannot open /dev/haptic0");
        return -1;
    }
    let rc = ioctl(fd as i32, cmd, val);
    close(fd as i32);
    rc
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8) -> i32 {
    if argc < 2 {
        usage();
        return 1;
    }
    match unsafe { arg(argv, 1) } {
        "tap" => {
            let rc = do_ioctl(HAPTIC_IOC_TAP, 0);
            if rc < 0 {
                println!("haptic: tap failed ({})", rc);
                1
            } else {
                0
            }
        }
        "stop" => {
            let rc = do_ioctl(HAPTIC_IOC_STOP, 0);
            if rc < 0 {
                println!("haptic: stop failed ({})", rc);
                1
            } else {
                0
            }
        }
        "play" => {
            if argc < 3 {
                println!("Usage: haptic play <effect 1-123>");
                return 1;
            }
            let n = unsafe { arg(argv, 2) };
            let effect = match n.parse::<u8>() {
                Ok(v) if v >= 1 && v <= 123 => v,
                _ => {
                    println!("haptic: '{}' is not an effect 1-123", n);
                    return 1;
                }
            };
            let rc = do_ioctl(HAPTIC_IOC_PLAY, effect as usize);
            if rc < 0 {
                println!("haptic: play {} failed ({})", effect, rc);
                1
            } else {
                0
            }
        }
        "status" => show_status(),
        "help" | "--help" | "-h" => {
            usage();
            0
        }
        other => {
            println!("haptic: unknown command '{}'", other);
            usage();
            1
        }
    }
}

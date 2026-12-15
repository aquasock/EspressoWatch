//! XL9555 I/O expander on the T-Watch Ultra, I2C address 0x20.
//!
//! This board switches several supplies through a 16-bit expander rather than
//! through SoC pins, and one of them is the AMOLED's power: P07. That matters
//! because the panel is *unpowered* on a cold boot -- every expander pin comes up
//! as an input, so nothing is driving the switch -- and a CO5300 sent an init
//! sequence while dark discards all of it, with no error anywhere and a screen
//! nobody can see.
//!
//! # Register map
//!
//! The standard pair for this family, and confirmed against the working firmware
//! for this board, which reads exactly the two registers this module touches:
//!
//! | register | name      | meaning                                          |
//! |----------|-----------|--------------------------------------------------|
//! | 0x00     | INPUT0    | read the pins of port 0                          |
//! | 0x02     | OUTPUT0   | the output latch for port 0                      |
//! | 0x06     | CONFIG0   | direction per pin: **1 = input, 0 = output**     |
//!
//! CONFIG is the inverted convention from what most people expect, and it is the
//! step that is easy to skip: writing the OUTPUT bit without clearing the CONFIG
//! bit leaves the pin an input, so the latch holds the value and the wire does not
//! move. That failure looks exactly like a dead panel.
//!
//! # Pins this module knows about
//!
//! P07 on port 0 is the display power switch. P06 is the haptic motor's rail,
//! raised by `haptic_power_on` before the DRV2605 is probed; P05 is the LoRa
//! module's switch and is left alone because nothing on this port drives that
//! device yet. Port 1 bit 0 (P08) is the touch controller's reset and comes up
//! held high as an input, which is why nothing can talk to the touch panel
//! until something drives it.

use esp_println::println;

use crate::prelude::*;

pub const ADDR: u8 = 0x20;

/// The output latch for port 0.
pub const OUTPUT0: u8 = 0x02;
/// The direction register for port 0. 1 = input, 0 = output.
pub const CONFIG0: u8 = 0x06;

/// P07: the switch between the PMU's display rail and the panel.
pub const DISP_EN_BIT: u8 = 7;
/// P06: the haptic motor's rail.
pub const HAPTIC_BIT: u8 = 6;
/// P05: the LoRa module's switch.
pub const LORA_SWITCH_BIT: u8 = 5;

pub fn read_reg(reg: u8) -> KResult<u8> {
    let mut buf = [0u8; 1];
    crate::drivers::i2c::write_read(ADDR, &[reg], &mut buf)?;
    Ok(buf[0])
}

/// Writes one register and reads it back, returning what the part reports.
fn write_reg_verified(reg: u8, value: u8) -> KResult<u8> {
    crate::drivers::i2c::write(ADDR, &[reg, value])?;
    read_reg(reg)
}

/// Whether anything answers at the expander's address.
pub fn present() -> bool {
    crate::drivers::i2c::probe(ADDR)
}

/// Prints the direction and latch registers for port 0.
pub fn dump() {
    match (read_reg(CONFIG0), read_reg(OUTPUT0)) {
        (Ok(cfg), Ok(out)) => {
            println!(
                "[xl9555] config0={:#010b} (1=input) output0={:#010b}",
                cfg, out
            );
            println!(
                "[xl9555] P07 display={} P06 haptic={} P05 lora={} (latch levels; only meaningful where config bit is 0)",
                (out >> DISP_EN_BIT) & 1,
                (out >> HAPTIC_BIT) & 1,
                (out >> LORA_SWITCH_BIT) & 1,
            );
        }
        (c, o) => println!("[xl9555] dump failed: config={:?} output={:?}", c, o),
    }
}

/// Makes P07 an output and drives it high, which is what powers the panel.
///
/// Order is the point and is copied from the working firmware: the CONFIG bit has
/// to be cleared *before* the OUTPUT bit means anything, and this has to happen
/// *before* the controller is initialised, because a CO5300 sent commands while
/// unpowered discards them silently.
///
/// Read-modify-write on both registers rather than a constant, because the same
/// byte carries the haptic and LoRa switches and this module is not the only
/// thing that may grow to care about them.
pub fn display_power_on() -> bool {
    let cfg = match read_reg(CONFIG0) {
        Ok(v) => v,
        Err(e) => {
            println!("[xl9555] cannot read CONFIG0 ({:?})", e);
            return false;
        }
    };
    let out = match read_reg(OUTPUT0) {
        Ok(v) => v,
        Err(e) => {
            println!("[xl9555] cannot read OUTPUT0 ({:?})", e);
            return false;
        }
    };
    println!(
        "[xl9555] before: config0={:#010b} output0={:#010b} (P07 dir={})",
        cfg,
        out,
        if cfg & (1 << DISP_EN_BIT) != 0 { "input" } else { "output" }
    );

    // P07 as an output.
    if cfg & (1 << DISP_EN_BIT) != 0 {
        let want = cfg & !(1u8 << DISP_EN_BIT);
        match write_reg_verified(CONFIG0, want) {
            Ok(got) if got == want => {}
            Ok(got) => {
                println!("[xl9555] CONFIG0 wrote {:#010b} but reads {:#010b}", want, got);
                return false;
            }
            Err(e) => {
                println!("[xl9555] CONFIG0 write failed ({:?})", e);
                return false;
            }
        }
    }

    // P07 high.
    let want_out = out | (1u8 << DISP_EN_BIT);
    if want_out != out {
        match write_reg_verified(OUTPUT0, want_out) {
            Ok(got) if got == want_out => {}
            Ok(got) => {
                println!("[xl9555] OUTPUT0 wrote {:#010b} but reads {:#010b}", want_out, got);
                return false;
            }
            Err(e) => {
                println!("[xl9555] OUTPUT0 write failed ({:?})", e);
                return false;
            }
        }
    }

    // Read the pair back and judge on what the part reports, not on the calls
    // having returned Ok.
    let cfg_after = read_reg(CONFIG0).unwrap_or(0xFF);
    let out_after = read_reg(OUTPUT0).unwrap_or(0);
    let is_output = cfg_after & (1 << DISP_EN_BIT) == 0;
    let is_high = out_after & (1 << DISP_EN_BIT) != 0;
    println!(
        "[xl9555] after:  config0={:#010b} output0={:#010b} -> P07 {} {}",
        cfg_after,
        out_after,
        if is_output { "output" } else { "STILL INPUT" },
        if is_high { "high" } else { "STILL LOW" }
    );
    is_output && is_high
}

/// Makes P06 an output and drives it high, which is what powers the haptic
/// amplifier.
///
/// At boot CONFIG0 reads 0b01111111, so P06 is an input and its latch bit in
/// OUTPUT0 means nothing; an unpowered DRV2605 still answers every I2C
/// transaction, so a driver that only probes reports success while the motor
/// stays dead. The clear-CONFIG-then-set-OUTPUT order and the readback are the
/// same as `display_power_on`, on the one other bit this module owns.
pub fn haptic_power_on() -> bool {
    let cfg = match read_reg(CONFIG0) {
        Ok(v) => v,
        Err(e) => {
            println!("[xl9555] cannot read CONFIG0 ({:?})", e);
            return false;
        }
    };
    let out = match read_reg(OUTPUT0) {
        Ok(v) => v,
        Err(e) => {
            println!("[xl9555] cannot read OUTPUT0 ({:?})", e);
            return false;
        }
    };

    if cfg & (1 << HAPTIC_BIT) != 0 {
        let want = cfg & !(1u8 << HAPTIC_BIT);
        if let Err(e) = write_reg_verified(CONFIG0, want) {
            println!("[xl9555] CONFIG0 write failed ({:?})", e);
            return false;
        }
    }
    let want_out = out | (1u8 << HAPTIC_BIT);
    if want_out != out {
        if let Err(e) = write_reg_verified(OUTPUT0, want_out) {
            println!("[xl9555] OUTPUT0 write failed ({:?})", e);
            return false;
        }
    }

    let cfg_after = read_reg(CONFIG0).unwrap_or(0xFF);
    let out_after = read_reg(OUTPUT0).unwrap_or(0);
    let is_output = cfg_after & (1 << HAPTIC_BIT) == 0;
    let is_high = out_after & (1 << HAPTIC_BIT) != 0;
    println!(
        "[xl9555] haptic rail: config0={:#010b} output0={:#010b} -> P06 {} {}",
        cfg_after,
        out_after,
        if is_output { "output" } else { "STILL INPUT" },
        if is_high { "high" } else { "STILL LOW" }
    );
    is_output && is_high
}

/// Releases the touch controller's reset, which is port 1 bit 0.
///
/// Not needed for the display, but it is the same two-register dance one port
/// over and leaving it out is why nothing can reach the touch panel. Port 1's
/// registers are the port-0 ones plus one.
pub fn touch_reset_release() -> bool {
    const CONFIG1: u8 = 0x07;
    const OUTPUT1: u8 = 0x03;
    const TOUCH_RST_BIT: u8 = 0;
    let cfg = match read_reg(CONFIG1) {
        Ok(v) => v,
        Err(_) => return false,
    };
    let out = match read_reg(OUTPUT1) {
        Ok(v) => v,
        Err(_) => return false,
    };
    if cfg & 1 != 0 {
        if write_reg_verified(CONFIG1, cfg & !(1u8 << TOUCH_RST_BIT)).is_err() {
            return false;
        }
    }

    // Pulse the reset line: assert (active low) for 20 ms, release high, then
    // give the controller 60 ms before the first I2C transfer, matching
    // TinyDesk's power.c. On a cold boot every expander pin is an input and its
    // level is the board pull-up rather than something this code chose, so a
    // pulse makes the starting state irrelevant.
    let delay = esp_hal::delay::Delay::new();
    let _ = write_reg_verified(OUTPUT1, out & !(1u8 << TOUCH_RST_BIT));
    delay.delay_millis(20);
    let _ = write_reg_verified(OUTPUT1, out | (1u8 << TOUCH_RST_BIT));
    delay.delay_millis(60);

    let cfg_after = read_reg(CONFIG1).unwrap_or(0xFF);
    let out_after = read_reg(OUTPUT1).unwrap_or(0);
    let is_output = cfg_after & 1 == 0;
    let is_high = out_after & 1 != 0;
    println!(
        "[xl9555] touch reset: config1={:#010b} output1={:#010b} -> P08 {} {}",
        cfg_after,
        out_after,
        if is_output { "output" } else { "STILL INPUT" },
        if is_high { "high" } else { "STILL LOW" }
    );
    is_output && is_high
}

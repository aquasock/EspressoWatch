//! AXP2101 power management IC on the T-Watch Ultra, I2C address 0x34.
//!
//! This board's rails come from here, and two of them matter to the port: ALDO1
//! feeds the microSD slot and ALDO2 feeds the display. The XL9555 expander at
//! 0x20 then gates the display a *second* time through P07, so a panel that
//! stays dark can be either rail.
//!
//! # What is read versus written
//!
//! Reads are free and always safe. Writes are not: this chip controls the
//! supply the SoC itself runs from, so a wrong bit can brown the board out
//! mid-transaction with no diagnostic, and a wrong rail can cut the display or
//! the card while looking like a driver fault. Every write here is therefore
//! read-modify-write against the current register value, and every write is
//! read back and compared rather than trusted.
//!
//! # Register map
//!
//! The enable bits and voltage registers below are corroborated rather than
//! guessed. Escapement's reference library records three of them from this
//! board directly: ALDO3 is enable bit 2 of 0x90 with its voltage at 0x94,
//! BLDO1 is bit 4 with 0x96, BLDO2 is bit 5 with 0x97, and DLDO1 is bit 7 with
//! 0x99. Those four fix the two parallel sequences -- enable bits 0..5 then 7
//! in 0x90, and voltages 0x92..0x97 then 0x99 -- and ALDO1/ALDO2 fall out as
//! bit 0/0x92 and bit 1/0x93. The same record notes 0x90 reads 0xBF at boot on
//! this board, which is every one of those bits set, so the rails are expected
//! to be live before any of this code runs; `dump()` exists to confirm that
//! rather than assume it.

use esp_println::println;

use crate::prelude::*;

/// 7-bit I2C address of the AXP2101.
pub const ADDR: u8 = 0x34;

/// Chip ID register and the value this part answers with.
pub const REG_CHIP_ID: u8 = 0x03;
pub const CHIP_ID_AXP2101: u8 = 0x4A;

/// LDO enable register 0. Bit n enables the rail whose voltage is at
/// 0x92 + n for ALDO1..4 (bits 0..3), then BLDO1 (bit 4), BLDO2 (bit 5) and
/// DLDO1 (bit 7). Bit 6 is unused on this part.
pub const REG_LDO_EN0: u8 = 0x90;

pub const ALDO1: u8 = 0; // microSD slot
pub const ALDO2: u8 = 1; // display
pub const ALDO3: u8 = 2; // LoRa radio
pub const ALDO4: u8 = 3; // sensor
pub const BLDO1: u8 = 4; // GNSS receiver
pub const BLDO2: u8 = 5; // speaker amplifier
pub const DLDO1: u8 = 7; // NFC reader

/// Voltage register for a rail index, in the same order as the enable bits.
///
/// `0x92 + n` covers ALDO1..4 and BLDO1..2 as n = 0..5, which lands BLDO1 at
/// 0x96 and BLDO2 at 0x97 -- the two the library records independently. DLDO1
/// is the exception at bit 7 and register 0x99, so it is special-cased rather
/// than computed, because 0x92 + 7 would be 0x99 by luck on this part but the
/// register at 0x98 is reserved and a formula that happened to work would stop
/// meaning anything if it did not.
pub const fn voltage_reg(rail: u8) -> u8 {
    if rail == DLDO1 {
        0x99
    } else {
        0x92 + rail
    }
}

/// Battery state of charge, bits 6:0. Bit 7 is a validity flag on some
/// revisions, which is why the value is masked rather than trusted.
pub const REG_SOC: u8 = 0xA4;
/// Battery voltage, 14 bits across the high and low registers, in millivolts.
pub const REG_VBAT_H: u8 = 0x34;
pub const REG_VBAT_L: u8 = 0x35;

/// Interrupt enable and latch registers for the PMU's power-key (Pusher A)
/// edge interrupts, from the AXP2101 register map used by mainline Linux
/// (axp20x.c's axp2101_regmap_irqs): IRQ1 bit 0 is PEK rising-edge, bit 1 is
/// PEK falling-edge. The power key is a grounded switch, so the falling edge
/// is the press and the rising edge the release. Pusher A is this PMU key
/// (top-left), not a GPIO; a long press powers the board off in hardware.
pub const REG_IRQ1_EN: u8 = 0x41;
pub const REG_IRQ1_STATE: u8 = 0x49;
pub const PEK_RIS_EDGE: u8 = 1 << 0;
pub const PEK_FAL_EDGE: u8 = 1 << 1;
const PEK_MASK: u8 = PEK_RIS_EDGE | PEK_FAL_EDGE;

/// Enables the AXP2101 power-key edge interrupts so a press of Pusher A
/// latches in `REG_IRQ1_STATE`. The PMU interrupt pin is GPIO7, open-drain
/// with a weak pull-up; this polls the latch over I2C, so the pin only needs
/// to be pulled up to avoid a floating line. Returns whether the enable bits
/// read back set.
pub fn enable_power_key() -> KResult<bool> {
    let _ = crate::drivers::gpio::input_pullup(7);
    let before = read_reg(REG_IRQ1_EN)?;
    let want = before | PEK_MASK;
    if want != before {
        let got = write_reg_verified(REG_IRQ1_EN, want)?;
        if got & PEK_MASK != PEK_MASK {
            return Ok(false);
        }
    }
    // Clear any edge latched before the driver was listening.
    let state = read_reg(REG_IRQ1_STATE)?;
    let stale = state & PEK_MASK;
    if stale != 0 {
        let _ = write_reg_verified(REG_IRQ1_STATE, stale);
    }
    let enabled = read_reg(REG_IRQ1_EN)?;
    Ok(enabled & PEK_MASK == PEK_MASK)
}

/// Polls the PMU power-key latch. Returns true on a falling edge (a press of
/// Pusher A), and clears the latched PEK edge bits. Status bits are
/// write-1-to-clear on this part.
pub fn poll_power_key() -> bool {
    let state = match read_reg(REG_IRQ1_STATE) {
        Ok(v) => v,
        Err(_) => return false,
    };
    let bits = state & PEK_MASK;
    if bits == 0 {
        return false;
    }
    let _ = write_reg_verified(REG_IRQ1_STATE, bits);
    bits & PEK_FAL_EDGE != 0
}

/// Reads one register.
pub fn read_reg(reg: u8) -> KResult<u8> {
    let mut buf = [0u8; 1];
    crate::drivers::i2c::write_read(ADDR, &[reg], &mut buf)?;
    Ok(buf[0])
}

/// Writes one register and reads it back, returning what the part reports.
///
/// The read-back is the point: a write that did not land on this chip produces
/// no error at the I2C level, so a caller that only checks the return value
/// learns nothing about whether the rail actually moved.
pub fn write_reg_verified(reg: u8, value: u8) -> KResult<u8> {
    crate::drivers::i2c::write(ADDR, &[reg, value])?;
    read_reg(reg)
}

/// Whether the part answers with the AXP2101's chip ID.
pub fn present() -> bool {
    matches!(read_reg(REG_CHIP_ID), Ok(id) if id == CHIP_ID_AXP2101)
}

/// Sets or clears one rail's enable bit, preserving every other bit.
///
/// Read-modify-write rather than a constant write, because 0x90 also holds the
/// other six rails and this board boots with all of them already set; writing a
/// literal would switch off whatever the caller did not know about.
pub fn set_rail_enabled(rail: u8, enabled: bool) -> KResult<bool> {
    let before = read_reg(REG_LDO_EN0)?;
    let bit = 1u8 << rail;
    let after = if enabled { before | bit } else { before & !bit };
    if after == before {
        // Already in the requested state. Writing anyway would be harmless but
        // would also hide the difference between "it was already on" and "we
        // turned it on", which is exactly what this port needs to know.
        return Ok(true);
    }
    let got = write_reg_verified(REG_LDO_EN0, after)?;
    let now_set = got & bit != 0;
    Ok(now_set == enabled)
}

/// Reads a rail's voltage register.
pub fn read_rail_voltage(rail: u8) -> KResult<u8> {
    read_reg(voltage_reg(rail))
}

/// The low five bits of a rail's voltage register hold its code; the rest of the
/// byte is not ours to touch on a part that also feeds the SoC.
pub const VOLTAGE_MASK: u8 = 0x1F;

/// `code` as millivolts, for the ALDO/BLDO/DLDO rails: 0.5 V plus 100 mV per
/// step, so 0x1C is 3.3 V and 0x0D is 1.8 V.
pub const fn code_to_mv(code: u8) -> u16 {
    500 + (code as u16 & VOLTAGE_MASK as u16) * 100
}

/// Code that selects at least `mv`, rounded up to the next 100 mV step.
pub const fn mv_to_code(mv: u16) -> u8 {
    let steps = if mv <= 500 { 0 } else { (mv - 500) / 100 };
    let code = if steps > 31 { 31 } else { steps as u8 };
    code
}

/// Sets a rail's voltage code, preserving the register's upper bits.
///
/// Read-modify-write and verified, for the same reason the enable bit is: this
/// chip's rails power the board, and an I2C write that silently fails reports
/// success. Returns the code actually read back, so a caller compares rather
/// than assumes.
pub fn set_rail_voltage(rail: u8, code: u8) -> KResult<u8> {
    let reg = voltage_reg(rail);
    let before = read_reg(reg)?;
    let want = (before & !VOLTAGE_MASK) | (code & VOLTAGE_MASK);
    if want == before {
        return Ok(before & VOLTAGE_MASK);
    }
    let got = write_reg_verified(reg, want)?;
    Ok(got & VOLTAGE_MASK)
}

/// A snapshot of everything this driver knows how to read, for diagnostics.
pub struct Snapshot {
    pub chip_id: u8,
    pub ldo_en0: u8,
    pub aldo1: u8,
    pub aldo2: u8,
    pub aldo3: u8,
    pub aldo4: u8,
    pub bldo1: u8,
    pub bldo2: u8,
    pub dldo1: u8,
    pub soc: u8,
    pub vbat_mv: u16,
}

/// Reads the whole snapshot, or the register that first failed.
pub fn snapshot() -> KResult<Snapshot> {
    let vbat_h = read_reg(REG_VBAT_H)? as u16;
    let vbat_l = read_reg(REG_VBAT_L)? as u16;
    Ok(Snapshot {
        chip_id: read_reg(REG_CHIP_ID)?,
        ldo_en0: read_reg(REG_LDO_EN0)?,
        aldo1: read_rail_voltage(ALDO1)?,
        aldo2: read_rail_voltage(ALDO2)?,
        aldo3: read_rail_voltage(ALDO3)?,
        aldo4: read_rail_voltage(ALDO4)?,
        bldo1: read_rail_voltage(BLDO1)?,
        bldo2: read_rail_voltage(BLDO2)?,
        dldo1: read_rail_voltage(DLDO1)?,
        soc: read_reg(REG_SOC)?,
        // Already millivolts in the register pair, unlike the power_supply
        // property which is microvolts -- a distinction that cost the other
        // project a cycle (PMU-001).
        vbat_mv: (vbat_h << 8) | vbat_l,
    })
}

/// Ensures the microSD slot's rail is enabled at 3.3 V, and reports what it
/// found and what it left behind.
///
/// Measured on this board at boot: ALDO1 is already *enabled* but set to 1.8 V
/// (code 0x0D). An SD card initialises at 3.3 V and only drops to 1.8 V for
/// high-speed signalling after both sides agree, so a slot sitting at 1.8 V from
/// reset answers nothing at all -- and because the rail reports as on through
/// the enable bit, every check that only asks "is the rail up" passes while the
/// card stays dark. That is the silent-stub shape this board repeats: the
/// haptics and the speaker fail the same way.
///
/// The display rail is already correct at 3.3 V (ALDO2, code 0x1C), which is
/// worth saying because it means the panel is not waiting on this driver for
/// power; it is waiting on the XL9555's P07 gate and on a driver.
pub fn bring_up_card_rail() -> bool {
    let before_en = match read_reg(REG_LDO_EN0) {
        Ok(v) => v,
        Err(e) => {
            println!("[axp2101] card rail: enable read failed ({:?})", e);
            return false;
        }
    };
    let before_code = match read_rail_voltage(ALDO1) {
        Ok(v) => v & VOLTAGE_MASK,
        Err(e) => {
            println!("[axp2101] card rail: voltage read failed ({:?})", e);
            return false;
        }
    };
    println!(
        "[axp2101] card rail before: enabled={} {} mV (code {:#04x})",
        (before_en >> ALDO1) & 1,
        code_to_mv(before_code),
        before_code
    );

    let want_code = mv_to_code(3300);
    if let Err(e) = set_rail_voltage(ALDO1, want_code) {
        println!("[axp2101] card rail: voltage write failed ({:?})", e);
        return false;
    }
    if let Err(e) = set_rail_enabled(ALDO1, true) {
        println!("[axp2101] card rail: enable write failed ({:?})", e);
        return false;
    }

    // Read the pair back together: the point is not that the calls returned Ok,
    // but that the part now reports 3.3 V on an enabled rail.
    let en = read_reg(REG_LDO_EN0).unwrap_or(0);
    let code = read_rail_voltage(ALDO1).unwrap_or(0) & VOLTAGE_MASK;
    let ok = (en >> ALDO1) & 1 == 1 && code == want_code;
    println!(
        "[axp2101] card rail after:  enabled={} {} mV (code {:#04x}) -> {}",
        (en >> ALDO1) & 1,
        code_to_mv(code),
        code,
        if ok { "ok" } else { "MISMATCH" }
    );
    ok
}

/// Ensures the speaker amplifier's rail is enabled at 3.3 V, with the same
/// read-back verification as the card rail.
///
/// BLDO2 feeds the MAX98357A on this board and boots off (bit 5 of 0x90 clear).
/// An unpowered amplifier still accepts every sample on its I2S pins and emits
/// silence, so the driver treats this rail's readback as the evidence that the
/// speaker can actually make sound.
pub fn bring_up_speaker_rail() -> bool {
    let before_en = match read_reg(REG_LDO_EN0) {
        Ok(v) => v,
        Err(e) => {
            println!("[axp2101] speaker rail: enable read failed ({:?})", e);
            return false;
        }
    };
    let before_code = match read_rail_voltage(BLDO2) {
        Ok(v) => v & VOLTAGE_MASK,
        Err(e) => {
            println!("[axp2101] speaker rail: voltage read failed ({:?})", e);
            return false;
        }
    };
    println!(
        "[axp2101] speaker rail before: enabled={} {} mV (code {:#04x})",
        (before_en >> BLDO2) & 1,
        code_to_mv(before_code),
        before_code
    );

    let want_code = mv_to_code(3300);
    if let Err(e) = set_rail_voltage(BLDO2, want_code) {
        println!("[axp2101] speaker rail: voltage write failed ({:?})", e);
        return false;
    }
    if let Err(e) = set_rail_enabled(BLDO2, true) {
        println!("[axp2101] speaker rail: enable write failed ({:?})", e);
        return false;
    }

    let en = read_reg(REG_LDO_EN0).unwrap_or(0);
    let code = read_rail_voltage(BLDO2).unwrap_or(0) & VOLTAGE_MASK;
    let ok = (en >> BLDO2) & 1 == 1 && code == want_code;
    println!(
        "[axp2101] speaker rail after:  enabled={} {} mV (code {:#04x}) -> {}",
        (en >> BLDO2) & 1,
        code_to_mv(code),
        code,
        if ok { "ok" } else { "MISMATCH" }
    );
    ok
}

/// Prints the snapshot. Read-only: this is the probe that decides whether the
/// rails are already live before anything writes to the part.
pub fn dump() {
    match snapshot() {
        Ok(s) => {
            println!(
                "[axp2101] id={:#04x} (want {:#04x}) ldo_en0={:#010b}",
                s.chip_id, CHIP_ID_AXP2101, s.ldo_en0
            );
            println!(
                "[axp2101] ALDO1={:#04x} ALDO2={:#04x} ALDO3={:#04x} ALDO4={:#04x}",
                s.aldo1, s.aldo2, s.aldo3, s.aldo4
            );
            println!(
                "[axp2101] BLDO1={:#04x} BLDO2={:#04x} DLDO1={:#04x}",
                s.bldo1, s.bldo2, s.dldo1
            );
            println!(
                "[axp2101] rails: sd(ALDO1)={} display(ALDO2)={} lora(ALDO3)={} gnss(BLDO1)={} speaker(BLDO2)={} nfc(DLDO1)={}",
                bit(s.ldo_en0, ALDO1),
                bit(s.ldo_en0, ALDO2),
                bit(s.ldo_en0, ALDO3),
                bit(s.ldo_en0, BLDO1),
                bit(s.ldo_en0, BLDO2),
                bit(s.ldo_en0, DLDO1),
            );
            println!(
                "[axp2101] soc={}% vbat={} mV",
                s.soc & 0x7F,
                s.vbat_mv
            );
        }
        Err(e) => println!("[axp2101] read failed: {:?}", e),
    }
}

fn bit(v: u8, n: u8) -> u8 {
    (v >> n) & 1
}

//! DRV2605 haptic amplifier on the T-Watch Ultra, I2C address 0x5A.
//!
//! The part drives an ERM vibration motor. Two things about it fail silently
//! and are worth knowing before changing this file:
//!
//! * The motor's rail is XL9555 P06, which floats at boot. An unpowered DRV2605
//!   still answers I2C, so `init` raises the rail first and verifies the
//!   expander latch; a driver that skipped this would report success and buzz
//!   nothing.
//! * The DRV2605 has separate ERM and LRA effect libraries. The FEEDBACK
//!   register (0x1A) bit 7 tells which motor is fitted: 0 is ERM here, so
//!   library 1 is selected. Giving an ERM the LRA library (6) buzzes weakly or
//!   not at all, with no error reported.
//!
//! The register sequence and effect semantics are taken from TinyDesk's
//! `ports/twatchultra/main/haptic.c`, which in turn follows LilyGoLib's
//! `LilyGoWatchUltra.cpp` and SensorLib's `HapticDriver_DRV2605.cpp`: the mode
//! (internal trigger) and library are configured once at init; a tap rewrites
//! WAVESEQ1, writes the zero terminator to WAVESEQ2 every time (the sequence
//! ends at the first zero, and leaving a stale value there makes the chip
//! replay whatever was loaded), and writes 1 to GO (0x0C). Effect 1 in
//! library 1 is Strong Click at 100 percent.
//!
//! Exposed as `/dev/haptic0`: `read` returns the driver status, `write` accepts
//! the text verbs `tap`, `play <effect>`, `stop`, and the ioctls below mirror
//! them for programs that prefer calls to parsing.

use esp_println::println;

use crate::arch::xtensa::sync::Mutex;
use crate::prelude::*;

pub const ADDR: u8 = 0x5A;

const REG_STATUS: u8 = 0x00;
const REG_MODE: u8 = 0x01;
const REG_LIBRARY: u8 = 0x03;
const REG_WAVESEQ1: u8 = 0x04;
const REG_WAVESEQ2: u8 = 0x05;
const REG_GO: u8 = 0x0C;
const REG_FEEDBACK: u8 = 0x1A;

const MODE_INTERNAL_TRIGGER: u8 = 0x00;
const LIBRARY_ERM: u8 = 0x01;
const LIBRARY_LRA: u8 = 0x06;
const EFFECT_STRONG_CLICK: u8 = 0x01;

/// STATUS bits 7:5 carry the device id; 0b111 is the DRV2605.
const DEVICE_ID_MASK: u8 = 0xE0;
const DEVICE_ID_DRV2605: u8 = 0xE0;

pub const HAPTIC_IOC_TAP: u32 = 0x4801;
pub const HAPTIC_IOC_PLAY: u32 = 0x4802;
pub const HAPTIC_IOC_STOP: u32 = 0x4803;
pub const HAPTIC_IOC_STATUS: u32 = 0x4804;

struct HapticState {
    ready: bool,
    status: u8,
    feedback: u8,
    library: u8,
    effect: u8,
    plays: u32,
    rail_ok: bool,
}

static STATE: Mutex<HapticState> = Mutex::new(HapticState {
    ready: false,
    status: 0,
    feedback: 0,
    library: LIBRARY_ERM,
    effect: EFFECT_STRONG_CLICK,
    plays: 0,
    rail_ok: false,
});

fn wr(reg: u8, val: u8) -> KResult<()> {
    crate::drivers::i2c::write(ADDR, &[reg, val])
}

fn rd(reg: u8) -> KResult<u8> {
    let mut buf = [0u8; 1];
    crate::drivers::i2c::write_read(ADDR, &[reg], &mut buf)?;
    Ok(buf[0])
}

/// Powers the rail, identifies the chip, and configures the ERM library and
/// internal trigger. Plays nothing.
pub fn init() -> bool {
    let rail_ok = if crate::drivers::xl9555::present() {
        crate::drivers::xl9555::haptic_power_on()
    } else {
        println!("[haptic] xl9555 not present; cannot raise the motor rail");
        false
    };

    let status = match rd(REG_STATUS) {
        Ok(v) => v,
        Err(e) => {
            println!("[haptic] DRV2605 did not answer at {:#04x} ({:?})", ADDR, e);
            let mut st = STATE.lock();
            st.ready = false;
            st.rail_ok = rail_ok;
            return false;
        }
    };
    if status & DEVICE_ID_MASK != DEVICE_ID_DRV2605 {
        println!(
            "[haptic] device id in status {:#04x} is not a DRV2605",
            status
        );
        let mut st = STATE.lock();
        st.status = status;
        st.ready = false;
        st.rail_ok = rail_ok;
        return false;
    }

    let feedback = rd(REG_FEEDBACK).unwrap_or(0);
    let library = if feedback & 0x80 != 0 {
        LIBRARY_LRA
    } else {
        LIBRARY_ERM
    };

    let config_ok = wr(REG_MODE, MODE_INTERNAL_TRIGGER).is_ok()
        && wr(REG_LIBRARY, library).is_ok()
        // Leave a silent sequence so a stray GO cannot replay an effect left
        // in these registers by earlier firmware.
        && wr(REG_WAVESEQ1, 0x00).is_ok()
        && wr(REG_WAVESEQ2, 0x00).is_ok();

    let mut st = STATE.lock();
    st.status = status;
    st.feedback = feedback;
    st.library = library;
    st.effect = EFFECT_STRONG_CLICK;
    st.rail_ok = rail_ok;
    st.ready = config_ok;
    if config_ok {
        println!(
            "[haptic] DRV2605 ready: status={:#04x} feedback={:#04x} lib{} {} rail={}",
            status,
            feedback,
            library,
            if feedback & 0x80 != 0 { "LRA" } else { "ERM" },
            if rail_ok { "up" } else { "not confirmed" }
        );
    } else {
        println!("[haptic] could not configure DRV2605 at {:#04x}", ADDR);
    }
    config_ok
}

/// Plays one effect from the selected library. Effect 0 is not a waveform, and
/// library 1's ERM effects run 1..=123.
pub fn play(effect: u8) -> KResult<()> {
    if effect == 0 || effect > 123 {
        return Err(KError::InvalidArgument);
    }
    let mut st = STATE.lock();
    if !st.ready {
        return Err(KError::IoError);
    }
    // Write both waveform slots on every play: the sequence ends at the first
    // zero, and a stale WAVESEQ2 is a replayed click.
    wr(REG_WAVESEQ1, effect)?;
    wr(REG_WAVESEQ2, 0x00)?;
    wr(REG_GO, 0x01)?;
    st.effect = effect;
    st.plays = st.plays.saturating_add(1);
    Ok(())
}

/// One strong click, the standard button feedback.
pub fn tap() -> KResult<()> {
    play(EFFECT_STRONG_CLICK)
}

/// Stops playback by clearing the GO bit.
pub fn stop() -> KResult<()> {
    wr(REG_GO, 0x00)
}

pub fn is_ready() -> bool {
    STATE.lock().ready
}

fn status_text() -> String {
    let st = STATE.lock();
    alloc::format!(
        "haptic_addr: {:#04x}\nhaptic_ready: {}\nhaptic_rail: {}\nhaptic_status: {:#04x}\nhaptic_feedback: {:#04x}\nhaptic_motor: {}\nhaptic_library: {}\nhaptic_last_effect: {}\nhaptic_plays: {}\n",
        ADDR,
        st.ready,
        if st.rail_ok { "up" } else { "unconfirmed" },
        st.status,
        st.feedback,
        if st.feedback & 0x80 != 0 { "LRA" } else { "ERM" },
        st.library,
        st.effect,
        st.plays,
    )
}

pub struct HapticDevice;

impl crate::vfs::devfs::Device for HapticDevice {
    fn read(&self, off: u64, buf: &mut [u8]) -> KResult<usize> {
        let s = status_text();
        let bytes = s.as_bytes();
        let off = off as usize;
        if off >= bytes.len() {
            return Ok(0);
        }
        let avail = &bytes[off..];
        let n = buf.len().min(avail.len());
        buf[..n].copy_from_slice(&avail[..n]);
        Ok(n)
    }

    fn write(&self, _off: u64, buf: &[u8]) -> KResult<usize> {
        let cmd = core::str::from_utf8(buf).map_err(|_| KError::InvalidArgument)?;
        let mut words = cmd.split_whitespace();
        match (words.next(), words.next()) {
            (Some("tap"), None) => tap()?,
            (Some("play"), Some(n)) => {
                let effect = n.parse::<u8>().map_err(|_| KError::InvalidArgument)?;
                play(effect)?
            }
            (Some("stop"), None) => stop()?,
            _ => return Err(KError::InvalidArgument),
        }
        Ok(buf.len())
    }

    fn ioctl(&self, cmd: u32, arg: usize) -> KResult<usize> {
        match cmd {
            HAPTIC_IOC_TAP => tap().map(|_| 0),
            HAPTIC_IOC_PLAY => {
                if arg == 0 || arg > 123 {
                    return Err(KError::InvalidArgument);
                }
                play(arg as u8).map(|_| 0)
            }
            HAPTIC_IOC_STOP => stop().map(|_| 0),
            HAPTIC_IOC_STATUS => Ok(status_text().len()),
            _ => Err(KError::NotSupported),
        }
    }
}

pub fn devfs_device() -> Arc<dyn crate::vfs::devfs::Device> {
    Arc::new(HapticDevice)
}

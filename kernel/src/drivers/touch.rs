//! CST9217 capacitive touch controller on the T-Watch Ultra, I2C address 0x1A.
//!
//! The protocol is taken from TinyDesk's `ports/twatchultra/main/touch.c`
//! (and the Escapement TCH-001..TCH-012 notes behind it), not from a datasheet:
//!
//! * Bring-up is four attribute reads taken in command mode, as LilyGo's
//!   SensorLib does it. Enter command mode with the two-byte command
//!   `0xD1 0x01` (two bytes, not three -- sending `0x00 0xD1 0x01` addresses
//!   0x00D1 and is ignored), then read `0xD1FC` (checkcode, top half
//!   `0xCACA`), `0xD1F8` (resolution, little-endian x then y), `0xD204`
//!   (chip type, 0x9217 or 0x9220) and `0xD208` (firmware). Then send
//!   `0xD1 0x09` for normal mode, where reading `0x0002` returns
//!   `0x00 0x09` on a working part.
//! * A report is the 15-byte block at `0xD000`. The whole block must be read,
//!   and every read must be acknowledged with a separate write of
//!   `0xD000 = 0xAB`; without it the controller's buffer never advances and the
//!   same block comes back for ever, so a release is never seen.
//! * A block is a press only if byte 6 is `0xAB`, byte 5's low seven bits give
//!   1 or 2 fingers, and byte 0 is exactly `0x06`. A non-zero count with event
//!   `0x00` is not a touch, and `0x16` is the survivor of a two-finger chord
//!   being promoted into the primary slot, not a fresh press.
//! * Coordinates are `x = (b1 << 4) | (b3 >> 4)`, `y = (b2 << 4) | (b3 & 0x0F)`
//!   and are already panel coordinates over the 410x502 glass.
//! * The controller emits no release event, so a release is inferred from
//!   reports stopping for `RELEASE_MS`.
//!
//! The driver polls every 20 ms while a finger is down and every 50 ms at rest,
//! like TinyDesk without the interrupt path: the INT line is GPIO 12 (active
//! low, needs a pull-up), but polling is the fallback that cannot be lost to a
//! missing pull-up and is plenty for the current consumer. The poll task
//! updates the shared state; `/dev/touch0` exposes the status and last point,
//! and the `touchpad` userland command reads it.

use esp_hal::delay::Delay;
use esp_println::println;

use crate::arch::xtensa::sync::Mutex;
use crate::prelude::*;

pub const ADDR: u8 = 0x1A;

const REG_CMD: u8 = 0xD1;
const CMD_MODE: u8 = 0x01;
const NORMAL_MODE: u8 = 0x09;

const REG_CHECKCODE: u16 = 0xD1FC;
const REG_RESOLUTION: u16 = 0xD1F8;
const REG_CHIPTYPE: u16 = 0xD204;
const REG_FWVERSION: u16 = 0xD208;
const REG_PROBE_MODE: u16 = 0x0002;

const REPORT_ADDR: u16 = 0xD000;
const REPORT_LEN: usize = 15;
const EVENT_DOWN: u8 = 0x06;
const ACK_BYTE: u8 = 0xAB;
const MAX_FINGERS: u8 = 2;

const CHECKCODE_MASK: u32 = 0xFFFF_0000;
const CHECKCODE_ID: u32 = 0xCACA_0000;
const CHIP_9217: u16 = 0x9217;
const CHIP_9220: u16 = 0x9220;

/// A pressed finger that stops reporting is released after this, because the
/// controller never sends a release event. 100 ms tolerates several missed
/// polls at the 20 ms active cadence.
const RELEASE_MS: u64 = 100;
const ACTIVE_MS: u64 = 20;
const IDLE_MS: u64 = 50;

pub const TOUCH_IOC_STATUS: u32 = 0x4901;
pub const TOUCH_IOC_CLEAR: u32 = 0x4902;
pub const TOUCH_IOC_LAST: u32 = 0x4903;

struct TouchState {
    ready: bool,
    checkcode: u32,
    max_x: u16,
    max_y: u16,
    chip_type: u16,
    fw: u32,
    mode: u8,
    reads: u32,
    reports: u32,
    presses: u32,
    releases: u32,
    down: bool,
    x: i32,
    y: i32,
    last_ms: u64,
    last_block: [u8; REPORT_LEN],
    last_error: bool,
}

impl TouchState {
    const fn new() -> Self {
        Self {
            ready: false,
            checkcode: 0,
            max_x: 0,
            max_y: 0,
            chip_type: 0,
            fw: 0,
            mode: 0,
            reads: 0,
            reports: 0,
            presses: 0,
            releases: 0,
            down: false,
            x: -1,
            y: -1,
            last_ms: 0,
            last_block: [0; REPORT_LEN],
            last_error: false,
        }
    }
}

static STATE: Mutex<TouchState> = Mutex::new(TouchState::new());

fn cmd(hi: u8, lo: u8) -> KResult<()> {
    crate::drivers::i2c::write(ADDR, &[hi, lo])
}

fn wr(reg: u16, val: u8) -> KResult<()> {
    crate::drivers::i2c::write(ADDR, &[(reg >> 8) as u8, reg as u8, val])
}

/// Reads `buf.len()` bytes from register `reg` in one repeated-start
/// transaction.
fn rd(reg: u16, buf: &mut [u8]) -> KResult<()> {
    crate::drivers::i2c::write_read(ADDR, &[(reg >> 8) as u8, reg as u8], buf)
}

fn le32(b: &[u8]) -> u32 {
    (b[3] as u32) << 24 | (b[2] as u32) << 16 | (b[1] as u32) << 8 | b[0] as u32
}

/// Touch INT line: GPIO 12, active low, open-drain with the pad's pull-up.
const INT_PIN: u8 = 12;

/// Brings up the controller. Returns false when it does not answer, reports a
/// bad checkcode or chip type, or has no firmware.
pub fn init() -> bool {
    let delay = Delay::new();
    if cmd(REG_CMD, CMD_MODE).is_err() {
        println!("[touch] no answer at {:#04x}", ADDR);
        return false;
    }
    delay.delay_millis(10);

    let mut b = [0u8; 8];
    if rd(REG_CHECKCODE, &mut b[..4]).is_err() {
        println!("[touch] 0xD1FC checkcode did not read");
        return false;
    }
    let checkcode = le32(&b[..4]);
    if checkcode & CHECKCODE_MASK != CHECKCODE_ID {
        println!("[touch] bad checkcode {:#010x}", checkcode);
        return false;
    }

    let (max_x, max_y) = if rd(REG_RESOLUTION, &mut b[..4]).is_ok() {
        (
            (b[1] as u16) << 8 | b[0] as u16,
            (b[3] as u16) << 8 | b[2] as u16,
        )
    } else {
        (0, 0)
    };

    if rd(REG_CHIPTYPE, &mut b[..4]).is_err() {
        println!("[touch] 0xD204 chip type did not read");
        return false;
    }
    let chip_type = (b[3] as u16) << 8 | b[2] as u16;
    if chip_type != CHIP_9217 && chip_type != CHIP_9220 {
        println!("[touch] unexpected chip type {:#06x}", chip_type);
        return false;
    }

    if rd(REG_FWVERSION, &mut b[..8]).is_err() {
        println!("[touch] 0xD208 firmware did not read");
        return false;
    }
    let fw = le32(&b[..4]);
    if fw == 0xa5a5_a5a5 {
        println!("[touch] controller reports no firmware");
        return false;
    }

    if cmd(REG_CMD, NORMAL_MODE).is_err() {
        println!("[touch] could not enter normal mode");
        return false;
    }
    delay.delay_millis(10);
    let mut mb = [0u8; 2];
    let mode = if rd(REG_PROBE_MODE, &mut mb).is_ok() {
        mb[1]
    } else {
        0
    };
    if mode != NORMAL_MODE {
        println!("[touch] mode {:#04x}, wanted {:#04x}", mode, NORMAL_MODE);
    }

    // The INT line is open-drain and needs the internal pull-up before it can
    // be trusted. TinyDesk's initTouch() configures it INPUT_PULLUP for the
    // same reason.
    let int_ok = crate::drivers::gpio::input_pullup(INT_PIN).is_ok();

    let mut st = STATE.lock();
    st.ready = true;
    st.checkcode = checkcode;
    st.max_x = max_x;
    st.max_y = max_y;
    st.chip_type = chip_type;
    st.fw = fw;
    st.mode = mode;
    drop(st);

    println!(
        "[touch] CST{:#06x} {}x{} fw{:#010x} mode={:#04x} int={} at {:#04x}",
        chip_type, max_x, max_y, fw, mode, int_ok, ADDR
    );
    true
}

pub fn is_ready() -> bool {
    STATE.lock().ready
}

/// Polls the controller once and updates the shared state.
pub fn service() {
    let mut b = [0u8; REPORT_LEN];
    let got = rd(REPORT_ADDR, &mut b).is_ok();
    if got {
        // Acknowledge every block, press or not: the controller's buffer does
        // not advance until this write lands.
        let _ = wr(REPORT_ADDR, ACK_BYTE);
    }

    let now = crate::arch::xtensa::timer::uptime_ms();
    let mut st = STATE.lock();
    st.last_error = !got;
    if !got {
        if st.down && now.wrapping_sub(st.last_ms) >= RELEASE_MS {
            st.down = false;
            st.releases = st.releases.saturating_add(1);
        }
        return;
    }
    st.reads = st.reads.saturating_add(1);
    st.last_block = b;

    let idle_block = b.iter().all(|&v| v == 0xFF);
    let fingers = b[5] & 0x7F;
    let press = b[0] != ACK_BYTE
        && b[0] != 0x00
        && b[6] == ACK_BYTE
        && fingers >= 1
        && fingers <= MAX_FINGERS
        && b[0] == EVENT_DOWN;

    if press {
        let x = ((b[1] as i32) << 4) | ((b[3] >> 4) as i32);
        let y = ((b[2] as i32) << 4) | ((b[3] & 0x0F) as i32);
        let was_down = st.down;
        st.down = true;
        st.x = x;
        st.y = y;
        st.last_ms = now;
        st.reports = st.reports.saturating_add(1);
        if !was_down {
            st.presses = st.presses.saturating_add(1);
        }
    } else if st.down && (idle_block || now.wrapping_sub(st.last_ms) >= RELEASE_MS) {
        st.down = false;
        st.releases = st.releases.saturating_add(1);
    }
}

/// Poll task. The INT line is consulted first: the controller pulls it low
/// when it has a report, and reading only then keeps the bus quiet at rest --
/// the controller NACKs reads when it has nothing to hand over, and repeated
/// idle reads are what wedged esp-hal's blocking I2C driver.
pub fn task(_arg: usize) {
    loop {
        let asserted = crate::drivers::gpio::read(INT_PIN).map(|v| !v).unwrap_or(false);
        let down = STATE.lock().down;
        // While a finger is down the controller sends no release event of its
        // own, so keep polling at the active cadence even when INT is quiet:
        // that is the only way to see the reports stop and time the release.
        // At rest, INT gates the reads so the bus stays quiet.
        if asserted || down {
            service();
            crate::scheduler::sleep_ms(ACTIVE_MS);
        } else {
            crate::scheduler::sleep_ms(IDLE_MS);
        }
    }
}

/// Last point as `(down, x, y)` in panel coordinates, or `None` if no press
/// has been seen yet.
pub fn last_point() -> Option<(bool, i32, i32)> {
    let st = STATE.lock();
    if st.x < 0 || st.y < 0 {
        None
    } else {
        Some((st.down, st.x, st.y))
    }
}

fn status_text() -> String {
    let st = STATE.lock();
    let mut hex = alloc::string::String::new();
    for (i, byte) in st.last_block.iter().enumerate() {
        if i > 0 {
            hex.push(' ');
        }
        hex.push_str(&alloc::format!("{:02x}", byte));
    }
    alloc::format!(
        "touch_addr: {:#04x}\ntouch_ready: {}\ntouch_chip: {:#06x}\ntouch_fw: {:#010x}\ntouch_checkcode: {:#010x}\ntouch_res: {}x{}\ntouch_mode: {:#04x}\ntouch_reads: {}\ntouch_reports: {}\ntouch_presses: {}\ntouch_releases: {}\ntouch_down: {}\ntouch_x: {}\ntouch_y: {}\ntouch_last_ms: {}\ntouch_last_error: {}\ntouch_last_block: {}\n",
        ADDR,
        st.ready,
        st.chip_type,
        st.fw,
        st.checkcode,
        st.max_x,
        st.max_y,
        st.mode,
        st.reads,
        st.reports,
        st.presses,
        st.releases,
        st.down,
        st.x,
        st.y,
        st.last_ms,
        st.last_error,
        hex,
    )
}

pub fn clear_counters() {
    let mut st = STATE.lock();
    st.reads = 0;
    st.reports = 0;
    st.presses = 0;
    st.releases = 0;
}

pub struct TouchDevice;

impl crate::vfs::devfs::Device for TouchDevice {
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
        match cmd.trim() {
            "clear" => {
                clear_counters();
                Ok(buf.len())
            }
            _ => Err(KError::InvalidArgument),
        }
    }

    fn ioctl(&self, cmd: u32, arg: usize) -> KResult<usize> {
        let _ = arg;
        match cmd {
            TOUCH_IOC_STATUS => Ok(status_text().len()),
            TOUCH_IOC_CLEAR => {
                clear_counters();
                Ok(0)
            }
            TOUCH_IOC_LAST => match last_point() {
                // 10 bits per coordinate covers the 410x502 glass.
                Some((down, x, y)) => Ok(((down as usize) << 20)
                    | (((x as usize) & 0x3FF) << 10)
                    | ((y as usize) & 0x3FF)),
                None => Ok(usize::MAX),
            },
            _ => Err(KError::NotSupported),
        }
    }
}

pub fn devfs_device() -> Arc<dyn crate::vfs::devfs::Device> {
    Arc::new(TouchDevice)
}

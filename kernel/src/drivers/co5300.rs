//! CO5300 AMOLED controller on the T-Watch Ultra: four-lane QSPI, 410x502.
//!
//! This replaces `st7789` on this board. The ST7789 driver drives a controller
//! the watch does not have, on pins that here are the panel's data lines, so it
//! draws into nothing while reporting success.
//!
//! # Where the command set came from
//!
//! Not from a datasheet. The sequence below is the one the TinyDesk port on this
//! same board runs, which in turn came from this watch's factory firmware. Two
//! earlier attempts there were wrong and both failed *silently* -- no error, no
//! busy bit, a black screen -- and the difference between them and the working
//! version is what the notes below record, because the same two attempts are the
//! obvious ones to make again.
//!
//! # The transaction shape is unusual
//!
//! A register write is **not** a command byte followed by data on one lane. It is
//! a quad command `0x02`, a quad 24-bit address carrying the register number in
//! bits 15:8, and then the payload. Sending the command and address on one lane
//! while only the payload is quad is the second of the two silent failures.
//!
//! Pixels are a different shape again: command `0x32` with address `0x002C00`.
//! There is no `0x2C` command as such -- that address *is* the memory-write
//! marker.
//!
//! Chip select is driven by hand as a plain GPIO and not by the SPI peripheral,
//! because the controller treats a chip-select edge as end-of-burst and discards
//! whatever follows it.

use esp_hal::delay::Delay;
use esp_hal::gpio::Output;
use esp_hal::peripherals::SPI3;
use esp_hal::spi::master::{Address, Command, Config, Spi};
use esp_hal::spi::DataMode;
use esp_hal::time::RateExtU32;
use esp_hal::Blocking;

use crate::arch::xtensa::sync::Mutex;

use crate::prelude::*;

/// Panel width and height in pixels, as the controller addresses them.
pub const PANEL_W: u16 = 410;
pub const PANEL_H: u16 = 502;

/// The largest rectangle inside the chamfered glass, and where it starts.
///
/// The glass has 45-degree chamfers, so its corners are not addressable as a
/// rectangle; a window larger than this draws a band of nonsense along two
/// edges. The controller's own RAM also starts 22 columns left of the visible
/// glass, which is why a column has to carry `PANEL_COL_OFFSET` added to it.
pub const DRAW_W: u16 = 320;
pub const DRAW_H: u16 = 400;
pub const ORIGIN_X: u16 = 45;
pub const ORIGIN_Y: u16 = 45;
pub const PANEL_COL_OFFSET: u16 = 22;

/// QSPI clock. The controller is clean at 40 MHz on this board and the transfer
/// is not clock bound, so there is nothing to gain above it and margin to lose.
const SPI_HZ: u32 = 40_000_000;

/// Quad command byte for a register write, and its address width.
const CMD_WRITE: u16 = 0x02;
/// Quad command byte and marker address for a pixel stream.
const CMD_PIXELS: u16 = 0x32;
const ADDR_RAMWR: u32 = 0x002C_00;

/// Pixels per blocking transaction. `half_duplex_write` refuses anything larger
/// than the 64-byte FIFO, so a frame is pushed in these little pieces. Each piece
/// re-issues the RAMWR marker and the controller simply continues writing at the
/// window's current position, which is why a static image is finished correctly
/// even though it goes out in many transactions.
const CHUNK_BYTES: usize = 64;

static BUS: Mutex<Option<Spi<'static, Blocking>>> = Mutex::new(None);
static CS: Mutex<Option<Output<'static>>> = Mutex::new(None);
static RST: Mutex<Option<Output<'static>>> = Mutex::new(None);

/// Builds the bus and claims the pins. Does not touch the controller.
pub fn init<SCK, D0, D1, D2, D3, CSP, RSTP>(
    spi3: SPI3,
    sck: SCK,
    d0: D0,
    d1: D1,
    d2: D2,
    d3: D3,
    cs: CSP,
    rst: RSTP,
) -> Result<(), esp_hal::spi::master::ConfigError>
where
    SCK: esp_hal::peripheral::Peripheral + 'static,
    SCK::P: esp_hal::gpio::interconnect::PeripheralOutput,
    D0: esp_hal::peripheral::Peripheral + 'static,
    D0::P: esp_hal::gpio::interconnect::PeripheralOutput,
    D1: esp_hal::peripheral::Peripheral + 'static,
    D1::P: esp_hal::gpio::interconnect::PeripheralInput,
    D2: esp_hal::peripheral::Peripheral + 'static,
    D2::P: esp_hal::gpio::interconnect::PeripheralOutput,
    D3: esp_hal::peripheral::Peripheral + 'static,
    D3::P: esp_hal::gpio::interconnect::PeripheralOutput,
    CSP: esp_hal::peripheral::Peripheral + 'static,
    CSP::P: esp_hal::gpio::OutputPin,
    RSTP: esp_hal::peripheral::Peripheral + 'static,
    RSTP::P: esp_hal::gpio::OutputPin,
{
    let cfg = Config::default().with_frequency(fugit::HertzU32::Hz(SPI_HZ));
    let spi = Spi::new(spi3, cfg)?
        .with_sck(sck)
        // D0 is MOSI and D1 is MISO in SPI's naming; D2 and D3 are the two
        // extra lanes that make this quad rather than single.
        .with_mosi(d0)
        .with_miso(d1)
        .with_sio2(d2)
        .with_sio3(d3);

    *CS.lock() = Some(Output::new(cs, esp_hal::gpio::Level::High));
    *RST.lock() = Some(Output::new(rst, esp_hal::gpio::Level::High));
    *BUS.lock() = Some(spi);
    Ok(())
}

fn cs_high() {
    if let Some(c) = CS.lock().as_mut() {
        c.set_high();
    }
}

fn cs_low() {
    if let Some(c) = CS.lock().as_mut() {
        c.set_low();
    }
}

/// One register write: command 0x02, a 24-bit address carrying the register
/// number in bits 15:8, then the payload.
///
/// **Command and address are SINGLE lane; only a pixel payload is ever quad.**
///
/// This is the most expensive mistake in this driver and it was made once
/// already. ESP-IDF's `SPI_TRANS_MULTILINE_CMD`/`MULTILINE_ADDR` flags are
/// ignored unless a `SPI_TRANS_MODE_?IO` flag is also set, and the working
/// firmware sets neither for register writes. Dumping its peripheral settles it:
///
///     firmware   SPI_CTRL_REG = 0x00340000   fcmd_quad and faddr_quad clear
///     ours was   SPI_CTRL_REG = 0x00000240   quad command, quad address
///
/// With quad command and address the panel received no valid command at all,
/// which is why it never started scanning and why every write still "worked".
fn reg_write(reg: u8, data: &[u8]) -> Result<(), esp_hal::spi::Error> {
    let cmd = Command::_8Bit(CMD_WRITE, DataMode::Single);
    let addr = Address::_24Bit((reg as u32) << 8, DataMode::Single);
    let mut guard = BUS.lock();
    let bus = match guard.as_mut() {
        Some(b) => b,
        None => return Ok(()),
    };
    cs_low();
    let r = bus.half_duplex_write(DataMode::Single, cmd, addr, 0, data);
    cs_high();
    r
}

/// Drives the reset pulse the controller expects.
///
/// 200 ms high, 300 ms low, 200 ms high. The port this came from used 20/120 ms
/// at first, far too short for the controller's power-on reset to finish: the
/// panel stayed in reset and every later command was discarded, silently.
fn pulse_reset(delay: &mut Delay) {
    if let Some(r) = RST.lock().as_mut() {
        r.set_high();
    }
    delay.delay_millis(200);
    if let Some(r) = RST.lock().as_mut() {
        r.set_low();
    }
    delay.delay_millis(300);
    if let Some(r) = RST.lock().as_mut() {
        r.set_high();
    }
    delay.delay_millis(200);
}

/// Brings the controller up and turns the display on.
pub fn bring_up() -> Result<(), esp_hal::spi::Error> {
    let mut delay = Delay::new();
    pulse_reset(&mut delay);

    // (register, payload, delay-after-ms). Sleep-out and display-on need time
    // before the next command is accepted.
    const INIT: &[(u8, &[u8], u32)] = &[
        (0xFE, &[0x00], 0),
        (0xC4, &[0x80], 0),
        (0x3A, &[0x55], 0), // RGB565
        (0x35, &[0x00], 0), // tearing effect on
        (0x53, &[0x20], 0),
        (0x63, &[0xFF], 0),
        (0x2A, &[0x00, 0x16, 0x01, 0xAF], 0),
        (0x2B, &[0x00, 0x00, 0x01, 0xF5], 0),
        (0x11, &[0x00], 120), // sleep out
        (0x29, &[0x00], 120), // display on
        // Brightness, in the table at 0x00 and raised separately below. The
        // reference firmware does it in that order and notes that omitting the
        // second write leaves a panel that is initialised, receiving pixels,
        // and showing them on a black screen.
        (0x51, &[0x00], 0),
    ];
    for (reg, payload, wait) in INIT {
        reg_write(*reg, payload)?;
        if *wait > 0 {
            delay.delay_millis(*wait);
        }
    }
    reg_write(0x51, &[0xFF])?;
    Ok(())
}

/// Sets the addressable window, in controller coordinates.
fn set_window(x: u16, y: u16, w: u16, h: u16) -> Result<(), esp_hal::spi::Error> {
    let x0 = x + PANEL_COL_OFFSET;
    let x1 = x0 + w - 1;
    let y0 = y;
    let y1 = y0 + h - 1;
    reg_write(0x2A, &[(x0 >> 8) as u8, x0 as u8, (x1 >> 8) as u8, x1 as u8])?;
    reg_write(0x2B, &[(y0 >> 8) as u8, y0 as u8, (y1 >> 8) as u8, y1 as u8])
}

/// Pushes a run of RGB565 pixels to the window just set.
///
/// The controller takes the **low byte first**, the opposite of the usual
/// big-endian RGB565 convention, and getting that wrong is a separate way to
/// produce a driver that works and shows the wrong colours.
fn push_pixels(pixels: &[u16]) -> Result<(), esp_hal::spi::Error> {
    // Same rule as a register write: the command and the RAMWR address go out
    // on one lane, and only the pixel data that follows is on four.
    let cmd = Command::_8Bit(CMD_PIXELS, DataMode::Single);
    let addr = Address::_24Bit(ADDR_RAMWR, DataMode::Single);

    let mut buf = [0u8; CHUNK_BYTES];
    let mut guard = BUS.lock();
    let bus = match guard.as_mut() {
        Some(b) => b,
        None => return Ok(()),
    };
    cs_low();
    let mut i = 0usize;
    while i < pixels.len() {
        let n = core::cmp::min(CHUNK_BYTES / 2, pixels.len() - i);
        for k in 0..n {
            let p = pixels[i + k];
            buf[k * 2] = (p & 0xFF) as u8;
            buf[k * 2 + 1] = (p >> 8) as u8;
        }
        if let Err(e) = bus.half_duplex_write(DataMode::Quad, cmd, addr, 0, &buf[..n * 2]) {
            cs_high();
            return Err(e);
        }
        i += n;
    }
    cs_high();
    Ok(())
}

/// Counts edges on the panel's tearing-effect line, which is the only signal a
/// write-only panel gives back.
///
/// TE is armed by `(0x35, 0x00)` in the init sequence and pulses once per frame
/// while the controller is scanning a running display. A flat line therefore
/// means the panel is not running the sequence at all -- unpowered, held in
/// reset, or never initialised -- while a pulsing line means the controller took
/// the init and is drawing, and that a blank screen is a fault in the pixel path
/// rather than in the panel.
pub fn te_transitions() -> u32 {
    use crate::drivers::gpio;
    let _ = gpio::configure(6, gpio::PinMode::Input);
    let mut last = gpio::read(6).unwrap_or(false);
    let mut edges = 0u32;
    for _ in 0..2_000_000u32 {
        let now = gpio::read(6).unwrap_or(false);
        if now != last {
            edges += 1;
            last = now;
        }
    }
    edges
}

/// Paints solid horizontal bands into the drawable rectangle.
///
/// The bring-up pattern: it proves the bus shape, the reset timing, the window
/// registers and the byte order at once, because each of those failing produces
/// a visibly different wrong picture rather than no picture at all.
pub fn colour_bars(colours: &[u16]) -> Result<(), esp_hal::spi::Error> {
    if colours.is_empty() {
        return Ok(());
    }
    set_window(ORIGIN_X, ORIGIN_Y, DRAW_W, DRAW_H)?;

    let bars = colours.len();
    let mut row = [0u16; DRAW_W as usize];
    let mut y = 0u16;
    while y < DRAW_H {
        let idx = (y as usize * bars) / DRAW_H as usize;
        let c = colours[core::cmp::min(idx, bars - 1)];
        for px in row.iter_mut() {
            *px = c;
        }
        push_pixels(&row)?;
        y += 1;
    }
    Ok(())
}

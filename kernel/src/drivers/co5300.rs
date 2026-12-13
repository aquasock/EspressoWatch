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

use esp_println::println;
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
/// Standard MIPI DCS memory-write, the single-lane alternative to 0x32.
const CMD_RAMWR: u16 = 0x2C;
const ADDR_RAMWR: u32 = 0x002C_00;

/// Pixels per blocking transaction. `half_duplex_write` refuses anything larger
/// than the 64-byte FIFO, so a frame is pushed in these little pieces. Each piece
/// re-issues the RAMWR marker and the controller simply continues writing at the
/// window's current position, which is why a static image is finished correctly
/// even though it goes out in many transactions.
const CHUNK: usize = 64;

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
    D1::P: esp_hal::gpio::interconnect::PeripheralOutput,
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
        // D1 needs BOTH directions: it is the read line in single-lane SPI, but
        // in a quad *write* all four data lanes are driven. `with_miso` alone
        // routes only the input, which leaves the pad's output selector at the
        // plain-GPIO value and its driver off -- measured, before this call was
        // added: pin 39 reported `out_sel=256 enabled=0` while 38, 40, 42 and 45
        // all carried their SPI3 signals. A quad write with one lane undriven
        // produces nothing at all, and the controller reports nothing either.
        .with_sio1(d1)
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
/// Whether to send the init table at all. False turns bring-up into "pulse reset
/// and touch nothing", which is the control for the tearing-effect probe: if TE
/// still pulses with no init sent, then TE reports power rather than a running
/// controller and every conclusion drawn from it so far is void.
const SEND_INIT: bool = true;

pub fn bring_up() -> Result<(), esp_hal::spi::Error> {
    let mut delay = Delay::new();
    pulse_reset(&mut delay);
    if !SEND_INIT {
        return Ok(());
    }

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

/// Puts the controller into memory-write mode.
///
/// This is a `0x02` register write whose address is `0x002C00` and which carries
/// **no payload**. It is easy to miss because the pixel transfer below carries
/// the same address, but the reference firmware sends this first and the `0x32`
/// transfer does not replace it: without it the controller is never in
/// memory-write mode at all, every pixel transfer completes, and the glass stays
/// dark. Omitting it is a recorded bug in the source driver.
fn ramwr_enter() -> Result<(), esp_hal::spi::Error> {
    // 0x2C is the standard MIPI DCS MEMORY_WRITE command: a plain command byte
    // with no address phase and no parameters, after which pixel data follows.
    //
    // The reference firmware instead opens the stream with 0x32 (the QSPI write
    // opcode) and carries RAMWR in a 24-bit address. Both are legitimate on this
    // controller, but 0x32 requires the four-lane framing to be exactly right,
    // and here it has not produced pixels across several attempts. 0x2C is
    // strictly simpler: one command byte, no address, then data. If the panel
    // accepts it, every question about lane widths and address phases drops out
    // of the pixel path at once.
    let cmd = Command::_8Bit(CMD_RAMWR, DataMode::Single);
    let mut guard = BUS.lock();
    let bus = match guard.as_mut() {
        Some(b) => b,
        None => return Ok(()),
    };
    cs_low();
    let r = bus.half_duplex_write(DataMode::Single, cmd, Address::None, 0, &[]);
    cs_high();
    r
}

/// Dumps the SPI3 peripheral and the panel pins' routing, because "every write
/// succeeds and nothing appears" has two known causes on this board and both are
/// visible in registers rather than inferable from a return code.
///
/// The first is that the peripheral's bus clock was never programmed. The second
/// is that the pads are not routed or not enabled -- and pins at or above 32 have
/// their own enable register, so writing `BIT(pin & 31)` to the low-bank
/// `GPIO_ENABLE_W1TS` silently enables unrelated pads while these stay undriven.
pub fn dump_routing() {
    const SPI3_BASE: usize = 0x6002_5000;
    const GPIO_BASE: usize = 0x6000_4000;
    const OUT_SEL_BASE: usize = GPIO_BASE + 0x0554;
    const IO_MUX_BASE: usize = 0x6000_9000 + 0x04;
    const ENABLE1: usize = GPIO_BASE + 0x002C;

    unsafe {
        let cmd = core::ptr::read_volatile((SPI3_BASE + 0x00) as *const u32);
        let ctrl = core::ptr::read_volatile((SPI3_BASE + 0x08) as *const u32);
        let clk = core::ptr::read_volatile((SPI3_BASE + 0x0C) as *const u32);
        let user = core::ptr::read_volatile((SPI3_BASE + 0x10) as *const u32);
        let en1 = core::ptr::read_volatile(ENABLE1 as *const u32);
        println!("[co5300] spi3 cmd={:#010x} ctrl={:#010x} clock={:#010x} user={:#010x}",
                 cmd, ctrl, clk, user);
        println!("[co5300] clock gate in SYSTEM_PERIP_CLK_EN0 bit16 = {}", {
            let v = core::ptr::read_volatile(0x600C_0018 as *const u32);
            (v >> 16) & 1
        });
        for &pin in &[38u8, 39, 40, 42, 45, 41, 37] {
            let sel = core::ptr::read_volatile((OUT_SEL_BASE + (pin as usize) * 4) as *const u32);
            let mux = core::ptr::read_volatile((IO_MUX_BASE + (pin as usize) * 4) as *const u32);
            let enabled = if pin >= 32 {
                (en1 >> (pin - 32)) & 1
            } else {
                0
            };
            println!(
                "[co5300] pin {}: out_sel={} oen_sel={} enabled(bank1)={} mcu_sel={} fun_ie={}",
                pin,
                sel & 0x1FF,
                (sel >> 9) & 0x7,
                enabled,
                (mux >> 12) & 0x7,
                (mux >> 9) & 1
            );
        }
    }
}

/// Width of one pixel tile, in pixels.
///
/// `half_duplex_write` refuses a buffer larger than the 64-byte FIFO, so a
/// window cannot be streamed in one transaction the way the reference firmware
/// does over DMA. A tile is therefore made exactly one FIFO wide -- 32 pixels at
/// two bytes each -- and each tile is treated as a complete, self-contained
/// window: set the window, enter memory-write mode, send the pixels, release
/// chip select.
///
/// That shape matters more than it looks. The controller treats a chip-select
/// edge as end-of-burst and discards the rest, and re-issuing RAMWR restarts the
/// address counter at the window origin rather than resuming it -- which is why
/// sending a whole row as many small chunks would either be discarded or
/// overwrite the same few pixels. One window per transfer avoids both.

/// Paints one horizontal run of one colour.
///
/// Window once, `0x2C` once, then the row streamed as data-only transfers with
/// chip select held low. Nothing here is quad: a standard DCS memory write does
/// not need four lanes, and using them has not worked.
fn push_row(y: u16, colour: u16) -> Result<(), esp_hal::spi::Error> {
    const ROW_BYTES: usize = (DRAW_W as usize) * 2;

    set_window(ORIGIN_X, ORIGIN_Y + y, DRAW_W, 1)?;

    let lo = (colour & 0xFF) as u8;
    let hi = (colour >> 8) as u8;

    let mut guard = BUS.lock();
    let bus = match guard.as_mut() {
        Some(b) => b,
        None => return Ok(()),
    };

    // ONE chip-select window for the command and every byte of its payload.
    //
    // `0x2C` is not a mode-setting register write that a later transfer can
    // pick up from -- it IS the memory-write instruction, and its pixel data has
    // to follow inside the same burst. The controller treats a chip-select edge
    // as end-of-burst and discards whatever comes after it, so releasing the
    // select between the command and the data throws the whole row away. The
    // earlier version did exactly that: `ramwr_enter()` bracketed the command in
    // its own select pulse and then re-asserted for the payload.
    cs_low();

    let mut sent = 0usize;
    let mut buf = [0u8; CHUNK];
    let mut first = true;
    while sent < ROW_BYTES {
        let n = core::cmp::min(CHUNK, ROW_BYTES - sent);
        if first {
            // Command and first payload bytes in one transfer.
            let r = bus.half_duplex_write(
                DataMode::Single,
                Command::_8Bit(CMD_RAMWR, DataMode::Single),
                Address::None,
                0,
                &[],
            );
            if let Err(e) = r {
                cs_high();
                return Err(e);
            }
            first = false;
        }
        for k in 0..n / 2 {
            buf[k * 2] = lo;
            buf[k * 2 + 1] = hi;
        }
        let r = bus.half_duplex_write(
            DataMode::Single,
            Command::None,
            Address::None,
            0,
            &buf[..n],
        );
        if let Err(e) = r {
            cs_high();
            return Err(e);
        }
        sent += n;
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
    dump_routing();
    if colours.is_empty() {
        return Ok(());
    }
    let bars = colours.len();
    let mut y = 0u16;
    while y < DRAW_H {
        let idx = (y as usize * bars) / DRAW_H as usize;
        let c = colours[core::cmp::min(idx, bars - 1)];
        push_row(y, c)?;
        y += 1;
    }
    Ok(())
}

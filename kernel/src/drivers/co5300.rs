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
use esp_hal::dma::{DmaDescriptor, DmaError, DmaTxBuf, DmaTxBuffer, EmptyBuf};
use esp_hal::gpio::Output;
use esp_hal::peripherals::SPI3;
use esp_hal::spi::master::{Address, Command, Config, Spi, SpiDma};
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

/// QSPI clock. The same CO5300 panel is driven at 80 MHz by the TinyDesk port
/// on this board (`display.c` LCD_SPI_HZ), and the 320x400 full-frame path is
/// bandwidth-bound, so 80 MHz halves the wire time over the previous 40 MHz.
const SPI_HZ: u32 = 80_000_000;

/// Quad command byte for a register write, and its address width.
const CMD_WRITE: u16 = 0x02;
/// Quad command byte and marker address for a pixel stream.
const CMD_PIXELS: u16 = 0x32;
/// Standard MIPI DCS memory-write, the single-lane alternative to 0x32.
const CMD_RAMWR: u16 = 0x2C;
const ADDR_RAMWR: u32 = 0x002C_00;

/// Bytes handed to the peripheral in one DMA transfer.
///
/// The maximum single GDMA transfer is 32736 bytes, and the engine reads each
/// chunk after it has been staged into DRAM (internal SRAM): a direct DMA from
/// the PSRAM framebuffer hangs on this board. 32000 bytes divides a full
/// 320x400 frame (256000 bytes) into exactly eight transfers instead of
/// sixteen, halving the per-transfer setup and wait overhead.
const DMA_CHUNK: usize = 32_000;

/// Enough descriptors for one `DMA_CHUNK` buffer. A descriptor covers at most
/// 4095 bytes for a transmit buffer, so 32000 bytes need 8; the rest is margin.
const DMA_TX_DESCS_LEN: usize = 10;

/// Descriptor storage for the transmit DMA buffer, in internal DRAM as GDMA
/// requires.
static mut DMA_TX_DESCS: [DmaDescriptor; DMA_TX_DESCS_LEN] =
    [DmaDescriptor::EMPTY; DMA_TX_DESCS_LEN];

/// Scratch for register payloads, which live in flash or on the stack and so
/// cannot be pointed at a DMA engine.
const REG_BUF_LEN: usize = 64;
static mut REG_BUF: [u8; REG_BUF_LEN] = [0; REG_BUF_LEN];

/// DRAM staging buffer for pixel chunks: GDMA reads this directly.
///
/// Held as u32 words so the copy into it is word-aligned and can use 32-bit
/// loads/stores instead of the ROM byte-wise memcpy, which measured about 20 ms
/// for the 250 KiB frame on this board.
static mut PIXEL_STAGE: [u32; DMA_CHUNK / 4] = [0; DMA_CHUNK / 4];

/// Copies `src[..n]` into the DRAM stage with 32-bit word moves when the source
/// allows it, falling back to byte copy for unaligned rectangles.
unsafe fn stage_copy(src: &[u8], n: usize) {
    let dst = core::ptr::addr_of_mut!(PIXEL_STAGE) as *mut u8;
    if n >= 4 && (src.as_ptr() as usize) % 4 == 0 {
        let words = n / 4;
        let s = src.as_ptr() as *const u32;
        let d = dst as *mut u32;
        let mut i = 0usize;
        // Volatile keeps LLVM from folding this back into the ROM byte memcpy
        // that this function exists to avoid; four words per iteration cuts
        // the loop overhead as well.
        while i + 4 <= words {
            let a = core::ptr::read_volatile(s.add(i));
            let b = core::ptr::read_volatile(s.add(i + 1));
            let c = core::ptr::read_volatile(s.add(i + 2));
            let e = core::ptr::read_volatile(s.add(i + 3));
            core::ptr::write_volatile(d.add(i), a);
            core::ptr::write_volatile(d.add(i + 1), b);
            core::ptr::write_volatile(d.add(i + 2), c);
            core::ptr::write_volatile(d.add(i + 3), e);
            i += 4;
        }
        while i < words {
            core::ptr::write_volatile(d.add(i), core::ptr::read_volatile(s.add(i)));
            i += 1;
        }
        let mut j = words * 4;
        while j < n {
            *dst.add(j) = *src.get_unchecked(j);
            j += 1;
        }
    } else {
        core::ptr::copy_nonoverlapping(src.as_ptr(), dst, n);
    }
}

static BUS: Mutex<Option<SpiDma<'static, Blocking>>> = Mutex::new(None);
static CS: Mutex<Option<Output<'static>>> = Mutex::new(None);
static RST: Mutex<Option<Output<'static>>> = Mutex::new(None);

/// Builds a DMA transmit buffer over `len` bytes at `ptr`.
///
/// The descriptor array is a single static block reused under the BUS lock:
/// only one transfer is ever in flight, and `DmaTxBuf::new` reinitialises the
/// descriptors each time.
fn dma_tx_buf_raw(ptr: *mut u8, len: usize) -> Result<DmaTxBuf, esp_hal::spi::Error> {
    unsafe {
        let descs = core::slice::from_raw_parts_mut(
            core::ptr::addr_of_mut!(DMA_TX_DESCS) as *mut DmaDescriptor,
            DMA_TX_DESCS_LEN,
        );
        let buf = core::slice::from_raw_parts_mut(ptr, len);
        DmaTxBuf::new(descs, buf).map_err(|e| esp_hal::spi::Error::from(DmaError::from(e)))
    }
}

/// Runs one DMA half-duplex transfer and hands the bus back.
fn dma_half_duplex(
    bus: SpiDma<'static, Blocking>,
    data_mode: DataMode,
    cmd: Command,
    addr: Address,
    dummy: u8,
    len: usize,
    tx: impl DmaTxBuffer,
) -> Result<SpiDma<'static, Blocking>, (esp_hal::spi::Error, SpiDma<'static, Blocking>)> {
    match bus.half_duplex_write(data_mode, cmd, addr, dummy, len, tx) {
        Ok(transfer) => {
            let (bus, _buf) = transfer.wait();
            Ok(bus)
        }
        Err((e, bus, _buf)) => Err((e, bus)),
    }
}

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
    dma: esp_hal::dma::DmaChannel0,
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
        .with_sio3(d3)
        .with_dma(dma);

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
    let mut bus = match guard.take() {
        Some(b) => b,
        None => return Ok(()),
    };

    // Register payloads come from flash or the stack, which DMA cannot read; copy
    // them into a static DRAM scratch buffer first.
    let len = core::cmp::min(data.len(), REG_BUF_LEN);
    let ptr = core::ptr::addr_of_mut!(REG_BUF) as *mut u8;
    for (i, &b) in data.iter().take(len).enumerate() {
        unsafe { *ptr.add(i) = b };
    }

    let mut err: Option<esp_hal::spi::Error> = None;
    cs_low();
    match dma_tx_buf_raw(ptr, len) {
        Ok(tx) => match dma_half_duplex(bus, DataMode::Single, cmd, addr, 0, len, tx) {
            Ok(b) => bus = b,
            Err((e, b)) => {
                bus = b;
                err = Some(e);
            }
        },
        Err(e) => err = Some(e),
    }
    cs_high();
    *guard = Some(bus);
    match err {
        Some(e) => Err(e),
        None => Ok(()),
    }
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

/// Sets the addressable window, in visible-glass coordinates.
fn set_window(x: u16, y: u16, w: u16, h: u16) -> Result<(), esp_hal::spi::Error> {
    set_window_ctrl(x + PANEL_COL_OFFSET, y, w, h)
}

/// Sets the addressable window, in controller RAM columns.
///
/// The controller addresses 432 columns while the glass is only 410 wide and
/// starts at column 22, so a caller that wants to spend a sacrificial column
/// off the left edge of the glass -- the panel drops the first row and column
/// of each window -- can name a column below `PANEL_COL_OFFSET` directly.
fn set_window_ctrl(x: u16, y: u16, w: u16, h: u16) -> Result<(), esp_hal::spi::Error> {
    let x0 = x;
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
    let bus = match guard.take() {
        Some(b) => b,
        None => return Ok(()),
    };
    cs_low();
    let r = dma_half_duplex(bus, DataMode::Single, cmd, Address::None, 0, 0, EmptyBuf);
    cs_high();
    match r {
        Ok(bus) => {
            *guard = Some(bus);
            Ok(())
        }
        Err((e, bus)) => {
            *guard = Some(bus);
            Err(e)
        }
    }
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

/// Pushes a whole 320x400 RGB565 frame to the panel.
///
/// # The framing, and why it is this one
///
/// `co5300_bb` drives this panel and is the only implementation that has ever
/// put a picture on this glass, so its wire shape is the definition of correct
/// here and this follows it exactly:
///
///   * the stream opens with opcode `0x32` on ONE lane, then the 24-bit address
///     `0x002C00` on ONE lane, then no payload;
///   * the pixel payload that follows is on FOUR lanes, two bits per lane per
///     clock, high nibble first, and each pixel's HIGH byte goes before its low
///     byte.
///
/// The two earlier failures are both recorded in the bit-bang driver and both
/// are easy to make again. `0x2C` on its own produces nothing on this
/// controller. And sending `0x32` with a single-lane payload makes the
/// controller slice the byte stream into nibbles and reassemble nonsense, which
/// shows as a uniform green whatever was sent -- including white and black.
///
/// The payload is given to the peripheral as plain RGB565 bytes and the
/// peripheral splits each one into its two nibbles across the four lanes, which
/// is the same transformation `quad_byte` does by hand.
pub fn present(buf: &mut [u8]) -> Result<(), esp_hal::spi::Error> {
    present_band(buf, 0, DRAW_H as usize)
}

/// Sends `h` rows starting at row `y` of the 320x400 framebuffer.
///
/// Sets the controller's address window to exactly that band so only those
/// rows cross the bus. The caller passes the whole framebuffer; the offset
/// arithmetic lives here because this is where the row layout and the window
/// geometry belong.
///
/// The payload is copied a chunk at a time into a DRAM staging buffer and sent
/// by DMA, in chunks of `DMA_CHUNK`. The controller sees one continuous pixel
/// stream because the chip-select stays low across the whole band. Staging is
/// deliberate: a `DmaTxBuf` pointing straight at the PSRAM framebuffer hangs on
/// this board (measured during DMA bring-up), while the same engine driving
/// DRAM completes reliably.
pub fn present_band(buf: &mut [u8], y: usize, h: usize) -> Result<(), esp_hal::spi::Error> {
    let row_bytes = (DRAW_W as usize) * 2;
    let full = row_bytes * (DRAW_H as usize);
    if buf.len() < full {
        return Ok(());
    }
    if h == 0 || y.saturating_add(h) > DRAW_H as usize {
        return Ok(());
    }
    let start = y * row_bytes;
    let want = h * row_bytes;

    // Window once for the band being sent, in controller coordinates.
    set_window(ORIGIN_X, ORIGIN_Y + y as u16, DRAW_W, h as u16)?;
    push_pixels(want, &buf[start..start + want])
}

/// Streams an integer-scaled `sw` x `sh` RGB565 image (high byte first) into
/// the framebuffer rectangle at `(x, y)`.
///
/// The image is expanded straight from `src` into the internal staging buffer
/// one DMA chunk at a time: unlike `present_band` this never touches the PSRAM
/// framebuffer, so a full-screen client such as an emulator saves both the
/// PSRAM write and the PSRAM-to-DRAM staging copy. `src` holds one native u16
/// per pixel with the two RGB565 bytes already in panel order.
pub fn present_scaled(
    src: &[u16],
    sw: usize,
    sh: usize,
    scale: usize,
    x: usize,
    y: usize,
) -> Result<(), esp_hal::spi::Error> {
    if sw == 0 || sh == 0 || scale == 0 || src.len() < sw * sh {
        return Ok(());
    }
    let dw = sw * scale;
    let dh = sh * scale;
    if dw > DRAW_W as usize || dh > DRAW_H as usize {
        return Ok(());
    }
    if x + dw > DRAW_W as usize || y + dh > DRAW_H as usize {
        return Ok(());
    }
    let row_bytes = dw * 2;
    // A chunk must hold whole source rows and their vertically scaled copies,
    // otherwise a source row would have to be read from PSRAM twice.
    let src_rows_per_chunk = DMA_CHUNK / (row_bytes * scale);
    if src_rows_per_chunk == 0 {
        return Ok(());
    }

    set_window(ORIGIN_X + x as u16, ORIGIN_Y + y as u16, dw as u16, dh as u16)?;

    let mut guard = BUS.lock();
    let mut bus = match guard.take() {
        Some(b) => b,
        None => return Ok(()),
    };
    let mut err: Option<esp_hal::spi::Error> = None;
    cs_low();

    let stage_base = core::ptr::addr_of_mut!(PIXEL_STAGE) as *mut u8;
    let mut sy = 0usize;
    let mut first = true;
    while err.is_none() && sy < sh {
        // BUS is held with interrupts masked for the whole frame. Answering here
        // keeps the other core's flash access from waiting more than a chunk.
        crate::arch::xtensa::quiesce::poll();
        let ns = core::cmp::min(src_rows_per_chunk, sh - sy);
        let nbytes = ns * scale * row_bytes;

        unsafe {
            for k in 0..ns {
                let s = src.as_ptr().add((sy + k) * sw);
                if scale == 2 {
                    let d0 = stage_base.add(k * 2 * row_bytes);
                    let d1 = d0.add(row_bytes);
                    if (sw & 1) == 0 && ((s as usize) & 3) == 0 && (row_bytes & 3) == 0 {
                        let s32 = s as *const u32;
                        let d0w = d0 as *mut u32;
                        let d1w = d1 as *mut u32;
                        let pairs = sw / 2;
                        let mut i = 0usize;
                        while i < pairs {
                            let pair = core::ptr::read(s32.add(i));
                            let p0 = (pair & 0xFFFF) as u32;
                            let p1 = (pair >> 16) as u32;
                            let w0 = p0 | (p0 << 16);
                            let w1 = p1 | (p1 << 16);
                            // Both vertically doubled rows are written in the
                            // same pass; the previous form wrote the first row
                            // and then read it back to copy into the second.
                            core::ptr::write(d0w.add(i * 2), w0);
                            core::ptr::write(d0w.add(i * 2 + 1), w1);
                            core::ptr::write(d1w.add(i * 2), w0);
                            core::ptr::write(d1w.add(i * 2 + 1), w1);
                            i += 1;
                        }
                    } else {
                        let d0h = d0 as *mut u16;
                        let d1h = d1 as *mut u16;
                        let mut i = 0usize;
                        while i < sw {
                            let p = core::ptr::read(s.add(i));
                            core::ptr::write(d0h.add(i * 2), p);
                            core::ptr::write(d0h.add(i * 2 + 1), p);
                            core::ptr::write(d1h.add(i * 2), p);
                            core::ptr::write(d1h.add(i * 2 + 1), p);
                            i += 1;
                        }
                    }
                } else {
                    for vy in 0..scale {
                        let d = stage_base.add((k * scale + vy) * row_bytes) as *mut u16;
                        let mut dx = 0usize;
                        while dx < dw {
                            let p = core::ptr::read_volatile(s.add(dx / scale));
                            core::ptr::write_volatile(d.add(dx), p);
                            dx += 1;
                        }
                    }
                }
            }
        }

        let stage = core::ptr::addr_of_mut!(PIXEL_STAGE) as *mut u8;
        let (cmd, addr) = if first {
            (
                Command::_8Bit(CMD_PIXELS, DataMode::Single),
                Address::_24Bit(ADDR_RAMWR, DataMode::Single),
            )
        } else {
            (Command::None, Address::None)
        };
        first = false;
        match dma_tx_buf_raw(stage, nbytes) {
            Ok(tx) => match dma_half_duplex(bus, DataMode::Quad, cmd, addr, 0, nbytes, tx) {
                Ok(b) => bus = b,
                Err((e, b)) => {
                    bus = b;
                    err = Some(e);
                }
            },
            Err(e) => err = Some(e),
        }
        sy += ns;
    }

    cs_high();
    *guard = Some(bus);
    match err {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Pushes `want` RGB565 bytes, high byte first, into the window last set.
///
/// The caller sets the window and owns the framing; this only streams the
/// payload through the DRAM staging buffer in DMA-sized chunks with the chip
/// select held low across the whole run.
fn push_pixels(want: usize, src: &[u8]) -> Result<(), esp_hal::spi::Error> {
    let mut guard = BUS.lock();
    let mut bus = match guard.take() {
        Some(b) => b,
        None => return Ok(()),
    };

    let mut err: Option<esp_hal::spi::Error> = None;
    cs_low();

    // The command and address ride on the first pixel chunk instead of a
    // separate zero-length transfer. Chip select stays low across all chunks,
    // so the controller sees one continuous stream.
    let mut sent = 0usize;
    while err.is_none() && sent < want {
        let n = core::cmp::min(DMA_CHUNK, want - sent);
        unsafe {
            stage_copy(&src[sent..sent + n], n);
        }
        let stage = core::ptr::addr_of_mut!(PIXEL_STAGE) as *mut u8;
        let (cmd, addr) = if sent == 0 {
            (
                Command::_8Bit(CMD_PIXELS, DataMode::Single),
                Address::_24Bit(ADDR_RAMWR, DataMode::Single),
            )
        } else {
            (Command::None, Address::None)
        };
        match dma_tx_buf_raw(stage, n) {
            Ok(tx) => match dma_half_duplex(bus, DataMode::Quad, cmd, addr, 0, n, tx) {
                Ok(b) => bus = b,
                Err((e, b)) => {
                    bus = b;
                    err = Some(e);
                }
            },
            Err(e) => err = Some(e),
        }
        sent += n;
    }

    cs_high();
    *guard = Some(bus);
    match err {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Pushes an RGB565 image into a rectangle of controller RAM.
///
/// `x` is a controller column rather than a visible-glass column, so a caller
/// may spend the unmapped column 21 to the left of the glass as the sacrificial
/// pixel a new window drops. `src` is row-major, two bytes per pixel, high byte
/// first, and must hold at least `w * h * 2` bytes.
pub fn push_rect_ctrl(
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    src: &[u8],
) -> Result<(), esp_hal::spi::Error> {
    let want = (w as usize) * (h as usize) * 2;
    if w == 0 || h == 0 || src.len() < want {
        return Ok(());
    }
    set_window_ctrl(x, y, w, h)?;
    push_pixels(want, &src[..want])
}

/// Fills a rectangle of the controller's RAM with one RGB565 colour.
///
/// The payload is the same staging buffer sent over and over, so the whole
/// rectangle streams as one transfer with the chip select held low, exactly as
/// a framebuffer band does. `x` and `y` are in visible-glass coordinates and
/// `set_window` adds the controller's column offset.
fn fill_rect(x: u16, y: u16, w: u16, h: u16, colour: u16) -> Result<(), esp_hal::spi::Error> {
    if w == 0 || h == 0 {
        return Ok(());
    }
    let total = (w as usize) * (h as usize) * 2;
    set_window(x, y, w, h)?;

    // RGB565 is high byte first, matching what the controller expects.
    let hi = (colour >> 8) as u8;
    let lo = colour as u8;
    unsafe {
        let stage = core::ptr::addr_of_mut!(PIXEL_STAGE) as *mut u8;
        let mut i = 0usize;
        while i < DMA_CHUNK {
            *stage.add(i) = hi;
            *stage.add(i + 1) = lo;
            i += 2;
        }
    }

    let mut guard = BUS.lock();
    let mut bus = match guard.take() {
        Some(b) => b,
        None => return Ok(()),
    };

    let mut err: Option<esp_hal::spi::Error> = None;
    cs_low();
    let mut sent = 0usize;
    while err.is_none() && sent < total {
        let n = core::cmp::min(DMA_CHUNK, total - sent);
        let stage = core::ptr::addr_of_mut!(PIXEL_STAGE) as *mut u8;
        let (cmd, addr) = if sent == 0 {
            (
                Command::_8Bit(CMD_PIXELS, DataMode::Single),
                Address::_24Bit(ADDR_RAMWR, DataMode::Single),
            )
        } else {
            (Command::None, Address::None)
        };
        match dma_tx_buf_raw(stage, n) {
            Ok(tx) => match dma_half_duplex(bus, DataMode::Quad, cmd, addr, 0, n, tx) {
                Ok(b) => bus = b,
                Err((e, b)) => {
                    bus = b;
                    err = Some(e);
                }
            },
            Err(e) => err = Some(e),
        }
        sent += n;
    }

    cs_high();
    *guard = Some(bus);
    match err {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Blacks the whole 410x502 glass, including the margins outside the 320x400
/// framebuffer.
///
/// `present` only ever writes the 320x400 window at (45,45): the 45 columns
/// either side, the 45 rows above and the 57 rows below are never touched by
/// the console, and the controller keeps whatever an earlier firmware left in
/// its RAM there. On this watch that was TinyDesk's green margin buttons, so
/// the sides read green under every EspressoOS boot. Clearing the panel once
/// at bring-up makes the unwritten glass the same black as the framebuffer
/// until the margin status bars paint over it deliberately.
pub fn clear_panel() -> Result<(), esp_hal::spi::Error> {
    fill_rect(0, 0, PANEL_W, PANEL_H, 0x0000)
}

/// Whether the bus was claimed, which is what `present` needs to do anything.
pub fn is_ready() -> bool {
    BUS.lock().is_some()
}

/// Sets panel brightness, 0 to 255.
///
/// Exposed rather than hardcoded because it is half the power story on an
/// AMOLED: the CPU now genuinely sleeps when idle, and a panel left at full
/// brightness spends more than the CPU does.
pub fn set_brightness(level: u8) -> Result<(), esp_hal::spi::Error> {
    reg_write(0x51, &[level])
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

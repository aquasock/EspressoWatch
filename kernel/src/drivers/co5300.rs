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
use esp_hal::spi::master::{Address, Command, Config, Spi, SpiDma, SpiDmaTransfer};
use esp_hal::spi::DataMode;
use esp_hal::time::RateExtU32;
use esp_hal::Blocking;

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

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
/// the PSRAM framebuffer hangs on this board. 25600 bytes divides a full
/// 320x400 frame (256000 bytes) into ten transfers, and each half holds ten
/// rows of a 160-pixel image drawn at 2x. It was 32000 until the code that fills
/// it moved into the same memory.
const DMA_CHUNK: usize = 25_600;

/// Enough descriptors for one `DMA_CHUNK` buffer. A descriptor covers at most
/// 4095 bytes for a transmit buffer, so 25600 bytes need 7; the rest is margin.
const DMA_TX_DESCS_LEN: usize = 10;

/// Descriptor storage for the transmit DMA buffers, in internal DRAM as GDMA
/// requires. Two sets, because `stream_scaled` prepares one transfer while the
/// other is still on the wire.
static mut DMA_TX_DESCS: [[DmaDescriptor; DMA_TX_DESCS_LEN]; 2] =
    [[DmaDescriptor::EMPTY; DMA_TX_DESCS_LEN]; 2];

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

/// Set once `init` has claimed the bus. `BUS` itself cannot answer that: it is
/// also empty while the frame sender is streaming.
static READY: AtomicBool = AtomicBool::new(false);

/// How long [`with_panel`] waits for a frame that is being streamed. A frame
/// takes about 5 ms, so running out means the sender has stopped.
const PANEL_WAIT_US: u64 = 100_000;

/// Builds a DMA transmit buffer over `len` bytes at `ptr`.
///
/// `set` picks the descriptor array. A set must not be reused while the
/// transfer built from it is still running; `DmaTxBuf::new` reinitialises the
/// descriptors each time.
#[link_section = ".rwtext"]
fn dma_tx_buf_raw(
    ptr: *mut u8,
    len: usize,
    set: usize,
) -> Result<DmaTxBuf, esp_hal::spi::Error> {
    unsafe {
        let descs = core::slice::from_raw_parts_mut(
            (core::ptr::addr_of_mut!(DMA_TX_DESCS) as *mut DmaDescriptor)
                .add((set & 1) * DMA_TX_DESCS_LEN),
            DMA_TX_DESCS_LEN,
        );
        let buf = core::slice::from_raw_parts_mut(ptr, len);
        DmaTxBuf::new(descs, buf).map_err(|e| esp_hal::spi::Error::from(DmaError::from(e)))
    }
}

/// Exclusive use of the panel bus, the staging buffer and the descriptors.
///
/// Holding one across a window write and the pixels that fill it is what keeps
/// the two together. The window lives in the controller, so a second user that
/// got in between would send the first one's pixels somewhere else.
struct Panel {
    bus: Option<SpiDma<'static, Blocking>>,
}

impl Panel {
    /// One blocking half-duplex transfer.
    fn transfer(
        &mut self,
        data_mode: DataMode,
        cmd: Command,
        addr: Address,
        len: usize,
        tx: impl DmaTxBuffer,
    ) -> Result<(), esp_hal::spi::Error> {
        let bus = match self.bus.take() {
            Some(b) => b,
            None => return Err(esp_hal::spi::Error::Unknown),
        };
        match dma_half_duplex(bus, data_mode, cmd, addr, 0, len, tx) {
            Ok(b) => {
                self.bus = Some(b);
                Ok(())
            }
            Err((e, b)) => {
                self.bus = Some(b);
                Err(e)
            }
        }
    }

    /// See [`reg_write`].
    fn reg_write(&mut self, reg: u8, data: &[u8]) -> Result<(), esp_hal::spi::Error> {
        // Register payloads come from flash or the stack, which DMA cannot
        // read; copy them into a static DRAM scratch buffer first.
        let len = core::cmp::min(data.len(), REG_BUF_LEN);
        let ptr = core::ptr::addr_of_mut!(REG_BUF) as *mut u8;
        for (i, &b) in data.iter().take(len).enumerate() {
            unsafe { *ptr.add(i) = b };
        }
        let cmd = Command::_8Bit(CMD_WRITE, DataMode::Single);
        let addr = Address::_24Bit((reg as u32) << 8, DataMode::Single);
        let tx = dma_tx_buf_raw(ptr, len, 0)?;
        cs_low();
        let r = self.transfer(DataMode::Single, cmd, addr, len, tx);
        cs_high();
        r
    }

    /// Sets the addressable window, in visible-glass coordinates.
    fn set_window(&mut self, x: u16, y: u16, w: u16, h: u16) -> Result<(), esp_hal::spi::Error> {
        self.set_window_ctrl(x + PANEL_COL_OFFSET, y, w, h)
    }

    /// Sets the addressable window, in controller RAM columns.
    ///
    /// The controller addresses 432 columns while the glass is only 410 wide and
    /// starts at column 22, so a caller that wants to spend a sacrificial column
    /// off the left edge of the glass -- the panel drops the first row and column
    /// of each window -- can name a column below `PANEL_COL_OFFSET` directly.
    fn set_window_ctrl(
        &mut self,
        x: u16,
        y: u16,
        w: u16,
        h: u16,
    ) -> Result<(), esp_hal::spi::Error> {
        let x1 = x + w - 1;
        let y1 = y + h - 1;
        self.reg_write(0x2A, &[(x >> 8) as u8, x as u8, (x1 >> 8) as u8, x1 as u8])?;
        self.reg_write(0x2B, &[(y >> 8) as u8, y as u8, (y1 >> 8) as u8, y1 as u8])
    }

    /// Sends the first `n` staged bytes into the current window.
    ///
    /// The command and address ride on the first pixel chunk instead of a
    /// separate zero-length transfer. The caller keeps chip select low across
    /// all chunks, so the controller sees one continuous stream.
    fn send_stage(&mut self, n: usize, first: bool) -> Result<(), esp_hal::spi::Error> {
        let (cmd, addr) = pixel_header(first);
        let tx = dma_tx_buf_raw(core::ptr::addr_of_mut!(PIXEL_STAGE) as *mut u8, n, 0)?;
        self.transfer(DataMode::Quad, cmd, addr, n, tx)
    }
}

/// The framing of a pixel transfer: opcode and address on the first, nothing on
/// the continuations.
fn pixel_header(first: bool) -> (Command, Address) {
    if first {
        (
            Command::_8Bit(CMD_PIXELS, DataMode::Single),
            Address::_24Bit(ADDR_RAMWR, DataMode::Single),
        )
    } else {
        (Command::None, Address::None)
    }
}

/// Runs `f` with the panel, holding the bus lock with interrupts masked.
///
/// The frame sender takes the bus out of `BUS` and streams with interrupts
/// enabled, so an empty slot means a frame is on its way. It outranks every
/// other task on its core and never sleeps mid-frame, so only the other core
/// can find the slot empty, and waiting here cannot hold the sender up.
fn with_panel(
    f: impl FnOnce(&mut Panel) -> Result<(), esp_hal::spi::Error>,
) -> Result<(), esp_hal::spi::Error> {
    if !READY.load(Ordering::Acquire) {
        return Ok(());
    }
    let start = esp_hal::time::now();
    loop {
        {
            let mut guard = BUS.lock();
            if let Some(bus) = guard.take() {
                let mut panel = Panel { bus: Some(bus) };
                let r = f(&mut panel);
                *guard = panel.bus;
                return r;
            }
        }
        if (esp_hal::time::now() - start).to_micros() > PANEL_WAIT_US {
            return Err(esp_hal::spi::Error::Unknown);
        }
        crate::arch::xtensa::quiesce::poll();
        core::hint::spin_loop();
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
    READY.store(true, Ordering::Release);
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
    with_panel(|p| p.reg_write(reg, data))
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
    with_panel(|p| {
        p.set_window(ORIGIN_X, ORIGIN_Y + y as u16, DRAW_W, h as u16)?;
        push_pixels(p, want, &buf[start..start + want])
    })
}

/// Colours in one palette of an indexed image.
pub const PALETTE_LEN: usize = 64;

/// Where an image's colours come from. Each is a native u16 with the two RGB565
/// bytes already in panel order.
#[derive(Clone, Copy)]
pub enum Pixels {
    /// `sw * sh` colours.
    Direct(*const u16),
    /// `sw * sh` one-byte palette numbers, `sh` one-byte palette choices, and
    /// `count` palettes of [`PALETTE_LEN`] colours.
    ///
    /// The numbers belong to a user process that is still running, so they are
    /// bounded where they are used rather than when they are handed over.
    Indexed { pixels: *const u8, rows: *const u8, palettes: *const u16, count: usize },
}

/// An integer-scaled image to draw, in framebuffer coordinates.
#[derive(Clone, Copy)]
pub struct Scaled {
    pub src: Pixels,
    pub sw: usize,
    pub sh: usize,
    pub scale: usize,
    pub x: usize,
    pub y: usize,
}

impl Scaled {
    /// Whether the scaled image is non-empty, lies inside the framebuffer and
    /// has rows short enough to stage.
    pub fn fits(&self) -> bool {
        let inside = |n: usize, at: usize, max: usize| {
            n.checked_mul(self.scale)
                .and_then(|d| d.checked_add(at))
                .map_or(false, |end| end <= max)
        };
        self.sw != 0
            && self.sh != 0
            && self.scale != 0
            && inside(self.sw, self.x, DRAW_W as usize)
            && inside(self.sh, self.y, DRAW_H as usize)
            && self.rows_per_half() != 0
    }

    /// Whole source rows, with their vertical copies, that fit half the stage.
    fn rows_per_half(&self) -> usize {
        STAGE_HALF / (self.sw * self.scale * 2 * self.scale)
    }
}

/// Half of `PIXEL_STAGE`, rounded down to a whole word.
const STAGE_HALF: usize = (DMA_CHUNK / 2) & !3;

/// Draws a scaled image and returns when it is on the glass.
///
/// # Safety
/// Everything `img.src` points to must stay readable until this returns.
pub unsafe fn present_scaled(img: &Scaled) -> Result<(), esp_hal::spi::Error> {
    if !img.fits() {
        return Ok(());
    }
    with_panel(|p| stream_scaled(p, img))
}

/// Draws a scaled image with interrupts left enabled.
///
/// Only the frame sender may call this. It empties `BUS` for the whole frame,
/// and `with_panel` depends on the caller outranking every other task on its
/// core and not sleeping.
///
/// # Safety
/// As for [`present_scaled`].
pub unsafe fn send_scaled(img: &Scaled) -> Result<(), esp_hal::spi::Error> {
    if !img.fits() {
        return Ok(());
    }
    let bus = BUS.lock().take();
    if bus.is_none() {
        return Err(esp_hal::spi::Error::Unknown);
    }
    let mut panel = Panel { bus };
    let r = stream_scaled(&mut panel, img);
    *BUS.lock() = panel.bus;
    r
}

/// Expands the image straight from `src` into one half of the staging buffer
/// while the other half is on the wire. Unlike `present_band` this never
/// touches the PSRAM framebuffer, so a full-screen client such as an emulator
/// saves both the PSRAM write and the PSRAM-to-DRAM staging copy.
///
/// In RAM with the SPI driver it calls: running from flash it pushed the
/// emulator's code out of the instruction cache the two cores share.
#[inline(never)]
#[link_section = ".rwtext"]
unsafe fn stream_scaled(panel: &mut Panel, img: &Scaled) -> Result<(), esp_hal::spi::Error> {
    let row_bytes = img.sw * img.scale * 2;
    let per_half = img.rows_per_half();

    panel.set_window(
        ORIGIN_X + img.x as u16,
        ORIGIN_Y + img.y as u16,
        (img.sw * img.scale) as u16,
        (img.sh * img.scale) as u16,
    )?;

    cs_low();
    // The bus is in `panel`, or in the transfer that is using it.
    let mut on_wire: Option<SpiDmaTransfer<'static, Blocking, DmaTxBuf>> = None;
    let mut result = Ok(());
    let mut sy = 0usize;
    let mut half = 0usize;
    while result.is_ok() && sy < img.sh {
        // `present_scaled` runs this with interrupts masked. Answering here
        // keeps the other core's flash access from waiting more than a chunk.
        crate::arch::xtensa::quiesce::poll();

        let rows = core::cmp::min(per_half, img.sh - sy);
        let stage = (core::ptr::addr_of_mut!(PIXEL_STAGE) as *mut u8).add(half * STAGE_HALF);
        expand_rows(img, sy, rows, stage);

        if let Some(t) = on_wire.take() {
            panel.bus = Some(t.wait().0);
        }
        let n = rows * img.scale * row_bytes;
        let (cmd, addr) = pixel_header(sy == 0);
        result = match (dma_tx_buf_raw(stage, n, half), panel.bus.take()) {
            (Ok(tx), Some(bus)) => {
                match bus.half_duplex_write(DataMode::Quad, cmd, addr, 0, n, tx) {
                    Ok(t) => {
                        on_wire = Some(t);
                        Ok(())
                    }
                    Err((e, bus, _)) => {
                        panel.bus = Some(bus);
                        Err(e)
                    }
                }
            }
            (Err(e), bus) => {
                panel.bus = bus;
                Err(e)
            }
            (_, None) => Err(esp_hal::spi::Error::Unknown),
        };
        sy += rows;
        half ^= 1;
    }
    if let Some(t) = on_wire.take() {
        panel.bus = Some(t.wait().0);
    }
    cs_high();
    result
}

/// Looks up and scales one row of palette numbers. `dst` is word-aligned.
#[inline(always)]
unsafe fn expand_indexed(
    src: *const u8,
    palette: *const u16,
    sw: usize,
    scale: usize,
    dst: *mut u8,
) {
    let row_bytes = sw * scale * 2;
    if scale == 2 {
        let d0 = dst as *mut u32;
        let d1 = dst.add(row_bytes) as *mut u32;
        for i in 0..sw {
            let c = *palette.add(*src.add(i) as usize % PALETTE_LEN) as u32;
            let w = c | c << 16;
            core::ptr::write(d0.add(i), w);
            core::ptr::write(d1.add(i), w);
        }
    } else {
        for vy in 0..scale {
            let d = dst.add(vy * row_bytes) as *mut u16;
            for dx in 0..sw * scale {
                let c = *palette.add(*src.add(dx / scale) as usize % PALETTE_LEN);
                core::ptr::write_volatile(d.add(dx), c);
            }
        }
    }
}

/// Writes source rows `sy..sy + rows`, scaled both ways, to `stage`.
#[inline(always)]
unsafe fn expand_rows(img: &Scaled, sy: usize, rows: usize, stage: *mut u8) {
    let (sw, scale) = (img.sw, img.scale);
    let row_bytes = sw * scale * 2;
    for k in 0..rows {
        let d0 = stage.add(k * scale * row_bytes);
        let s = match img.src {
            Pixels::Direct(p) => p.add((sy + k) * sw),
            Pixels::Indexed { pixels, rows, palettes, count } => {
                let choice = core::cmp::min(*rows.add(sy + k) as usize, count - 1);
                let palette = palettes.add(choice * PALETTE_LEN);
                expand_indexed(pixels.add((sy + k) * sw), palette, sw, scale, d0);
                continue;
            }
        };
        if scale == 2 && (sw & 1) == 0 && ((s as usize) & 3) == 0 {
            let s32 = s as *const u32;
            let d0w = d0 as *mut u32;
            let d1w = d0.add(row_bytes) as *mut u32;
            for i in 0..sw / 2 {
                let pair = core::ptr::read(s32.add(i));
                let p0 = pair & 0xFFFF;
                let p1 = pair >> 16;
                let w0 = p0 | (p0 << 16);
                let w1 = p1 | (p1 << 16);
                // Both vertically doubled rows are written in the same pass;
                // the previous form wrote the first row and then read it back
                // to copy into the second.
                core::ptr::write(d0w.add(i * 2), w0);
                core::ptr::write(d0w.add(i * 2 + 1), w1);
                core::ptr::write(d1w.add(i * 2), w0);
                core::ptr::write(d1w.add(i * 2 + 1), w1);
            }
        } else {
            for vy in 0..scale {
                let d = d0.add(vy * row_bytes) as *mut u16;
                for dx in 0..sw * scale {
                    let p = core::ptr::read_volatile(s.add(dx / scale));
                    core::ptr::write_volatile(d.add(dx), p);
                }
            }
        }
    }
}

/// Pushes `want` RGB565 bytes, high byte first, into the window last set.
///
/// The caller sets the window and owns the framing; this only streams the
/// payload through the DRAM staging buffer in DMA-sized chunks with the chip
/// select held low across the whole run.
fn push_pixels(p: &mut Panel, want: usize, src: &[u8]) -> Result<(), esp_hal::spi::Error> {
    let mut result = Ok(());
    cs_low();
    let mut sent = 0usize;
    while result.is_ok() && sent < want {
        let n = core::cmp::min(DMA_CHUNK, want - sent);
        unsafe {
            stage_copy(&src[sent..sent + n], n);
        }
        result = p.send_stage(n, sent == 0);
        sent += n;
    }
    cs_high();
    result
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
    with_panel(|p| {
        p.set_window_ctrl(x, y, w, h)?;
        push_pixels(p, want, &src[..want])
    })
}

/// Fills a rectangle of controller RAM with one RGB565 colour.
///
/// `x` and `y` are controller coordinates, so the caller can spend a
/// sacrificial row and column at the window's top-left for the pixel pair the
/// CO5300 drops when a new window starts. The payload is one staging buffer
/// sent repeatedly under a single select-low stream.
pub fn fill_rect_ctrl(
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    colour: u16,
) -> Result<(), esp_hal::spi::Error> {
    if w == 0 || h == 0 {
        return Ok(());
    }
    let total = (w as usize) * (h as usize) * 2;
    // RGB565 is high byte first, matching what the controller expects.
    let hi = (colour >> 8) as u8;
    let lo = colour as u8;
    with_panel(|p| {
        p.set_window_ctrl(x, y, w, h)?;
        unsafe {
            let stage = core::ptr::addr_of_mut!(PIXEL_STAGE) as *mut u8;
            let mut i = 0usize;
            while i < DMA_CHUNK {
                *stage.add(i) = hi;
                *stage.add(i + 1) = lo;
                i += 2;
            }
        }
        let mut result = Ok(());
        cs_low();
        let mut sent = 0usize;
        while result.is_ok() && sent < total {
            let n = core::cmp::min(DMA_CHUNK, total - sent);
            result = p.send_stage(n, sent == 0);
            sent += n;
        }
        cs_high();
        result
    })
}

/// Fills a rectangle of controller RAM with one RGB565 colour, taking x and y
/// in visible-glass coordinates.
///
/// The payload is the same staging buffer sent over and over, so the whole
/// rectangle streams as one transfer with the chip select held low, exactly as
/// a framebuffer band does. `set_window` adds the controller's column offset.
fn fill_rect(x: u16, y: u16, w: u16, h: u16, colour: u16) -> Result<(), esp_hal::spi::Error> {
    fill_rect_ctrl(x + PANEL_COL_OFFSET, y, w, h, colour)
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
    READY.load(Ordering::Acquire)
}

/// Sets panel brightness, 0 to 255.
///
/// Exposed rather than hardcoded because it is half the power story on an
/// AMOLED: the CPU now genuinely sleeps when idle, and a panel left at full
/// brightness spends more than the CPU does.
pub fn set_brightness(level: u8) -> Result<(), esp_hal::spi::Error> {
    reg_write(0x51, &[level])
}

// ---- Tearing-effect synchronisation ----
//
// TEON (0x35) goes out with the init table, so the controller emits a pulse on
// GPIO 6 every refresh. TEON M=0 holds the line high through the vertical
// porch: the rising edge ends the last active line, and the falling edge
// starts the next frame's first active line. A whole-frame write that starts
// partway through the scan has some rows sent before the beam reaches them and
// the rest after, which is the seam seen as a tear and, while a game fades its
// palette, as flicker. Starting just after the rising edge puts the write
// ahead of the beam for every row it touches: the beam needs about 1.9 ms to
// reach the top of the game image at row 45, while the write front moves at
// twice the scan rate. Starting up to that 1.9 ms boundary is still ahead of
// the beam, so a caller that arrives slightly late is still in the window.
//
// The wait polls the pin and its edge latch instead of using an interrupt. A
// rising-edge GPIO interrupt measured intervals of 7 to 40 ms here because its
// delivery follows how long interrupts are masked on its core, and a timestamp
// taken after that latency is not the edge. The edge latch is set by the
// peripheral even with the CPU interrupt disabled, so a poller that arrives
// after the narrow high pulse still sees that an edge occurred; the period
// measured over several frames turns that into the edge's time.

use crate::drivers::panel_sync_core;

const TE_PIN: u8 = panel_sync_core::TE_PIN;
const _: () = assert!(panel_sync_core::PANEL_H == PANEL_H as u32);
const _: () = assert!(panel_sync_core::ORIGIN_Y == ORIGIN_Y as u32);

static TE_ACTIVE: AtomicBool = AtomicBool::new(false);
static TE_PERIOD_US: AtomicU32 = AtomicU32::new(0);
static TE_HIGH_US: AtomicU32 = AtomicU32::new(0);
/// Estimated time of the most recent rising edge, in wrapping microseconds.
/// Chosen on the early side when uncertain, so a phase derived from it is
/// never smaller than the true one.
static TE_REF_US: AtomicU32 = AtomicU32::new(0);
/// Time of the last exactly observed rising edge, for period refinement.
static TE_EXACT_US: AtomicU32 = AtomicU32::new(0);
/// Phase after the edge at which the last accepted send started.
static TE_LAST_PHASE_US: AtomicU32 = AtomicU32::new(0);

fn now_us() -> u32 {
    esp_hal::time::now().duration_since_epoch().to_micros() as u32
}

/// Waits for the edge latch to show a rising edge, returning the observation
/// time, or `None` after `timeout_us`.
fn wait_edge_latched(timeout_us: u32) -> Option<u32> {
    let start = now_us();
    loop {
        crate::arch::xtensa::quiesce::poll();
        if crate::drivers::gpio::edge_latched(TE_PIN) {
            let t = now_us();
            crate::drivers::gpio::clear_edge_latch(TE_PIN);
            return Some(t);
        }
        if now_us().wrapping_sub(start) > timeout_us {
            return None;
        }
        core::hint::spin_loop();
    }
}

/// Measures the TE waveform once and enables the frame-send gate. Called after
/// the scheduler is up and before the frame sender starts.
///
/// Averages the period over eight rising edges so its error stays small over a
/// run, and measures the high pulse after the first edge. Fails open: if the
/// pin gives no valid pulse the frame path stays exactly as it was.
pub fn init_te_sync() {
    if TE_ACTIVE.load(Ordering::Acquire) {
        return;
    }
    if crate::drivers::gpio::arm_edge_latch(TE_PIN, true).is_err() {
        println!("[lcd] TE: GPIO {} could not be configured; frames unsynchronised", TE_PIN);
        return;
    }
    const EDGES: u32 = 4;
    let timeout_us = 50_000;
    let mut first: Option<u32> = None;
    let mut prev: u32 = 0;
    let mut total: u32 = 0;
    let mut counted: u32 = 0;
    let mut high_us: u32 = 0;
    for i in 0..=EDGES {
        let t = match wait_edge_latched(timeout_us) {
            Some(t) => t,
            None => {
                println!("[lcd] TE: no pulse on GPIO {}; frames unsynchronised", TE_PIN);
                return;
            }
        };
        if i == 0 {
            first = Some(t);
            // Measure the high pulse: poll the pin until it falls.
            let start = now_us();
            while crate::drivers::gpio::read(TE_PIN).unwrap_or(false) {
                if now_us().wrapping_sub(start) > timeout_us {
                    break;
                }
                core::hint::spin_loop();
            }
            high_us = now_us().wrapping_sub(t);
        } else if i > 1 {
            total = total.wrapping_add(t.wrapping_sub(prev));
            counted += 1;
        }
        prev = t;
    }
    let _ = first;
    let period = total / counted.max(1);
    match panel_sync_core::classify(period, high_us) {
        Some(t) => {
            TE_PERIOD_US.store(t.period_us, Ordering::Relaxed);
            TE_HIGH_US.store(t.high_us, Ordering::Relaxed);
            TE_REF_US.store(prev, Ordering::Relaxed);
            // No exact edge yet for the runtime path: the first wait observes one.
            TE_EXACT_US.store(0, Ordering::Relaxed);
            TE_ACTIVE.store(true, Ordering::Release);
            println!(
                "[lcd] TE sync on GPIO {}: period {} us ({} Hz), pulse {} us",
                TE_PIN,
                t.period_us,
                1_000_000u32 / t.period_us.max(1),
                t.high_us
            );
        }
        None => println!(
            "[lcd] TE: invalid pulse on GPIO {} (period {} us, high {} us); frames unsynchronised",
            TE_PIN,
            period,
            high_us
        ),
    }
}

/// Whether the TE gate is active.
pub fn te_active() -> bool {
    TE_ACTIVE.load(Ordering::Acquire)
}

/// Timestamp of the last estimated TE rising edge.
pub fn te_ref_us() -> u32 {
    TE_REF_US.load(Ordering::Acquire)
}

/// Records an exact rising edge at `now` and refines the period estimate.
fn observe_te_edge(now: u32) {
    let exact = TE_EXACT_US.swap(now, Ordering::AcqRel);
    let period = TE_PERIOD_US.load(Ordering::Relaxed);
    if exact != 0 && period != 0 {
        let d = now.wrapping_sub(exact);
        // An exact edge observed after several predicted cycles: divide the
        // elapsed span by the nearest whole number of periods.
        let k = (d + period / 2) / period;
        if k >= 1 {
            let per = d / k;
            if per >= period * 3 / 4 && per <= period * 5 / 4 {
                TE_PERIOD_US.store((period * 7 + per) / 8, Ordering::Relaxed);
            }
        }
    }
    TE_REF_US.store(now, Ordering::Release);
}

/// Blocks the calling task until the panel is at a point in its scan where a
/// whole-frame write can begin without tearing, up to `timeout_ms`.
///
/// `top` and `height` are the image's panel rows (the same rectangle
/// `stream_scaled` writes) and `write_us` its conservative write budget. Two
/// start windows exist per panel frame. The first opens at the TE rising edge
/// while the beam is still in the vertical porch and before it reaches the top
/// of the image; a second opens once the beam has passed the image's bottom
/// row, and a write started then finishes before the beam returns to the top
/// of the image on the next frame. If the caller is already inside either
/// window it starts at once; otherwise it waits, polling GPIO 6 directly, for
/// the next window.
///
/// The edge time comes from watching the pin (or, between frames, from the
/// last exact edge plus the refined period) rather than from a GPIO interrupt:
/// the high pulse is 451 us wide and the interrupt's timestamp followed how
/// long interrupts had been masked on its core, which measured 7 to 40 ms
/// here. Polling runs on the frame-sender task's core and never blocks the
/// client that submitted the frame. Returns false on timeout, and true at once
/// when no TE pulse was measured at boot (fail open).
pub fn wait_te_window(top: u32, height: u32, write_us: u32, timeout_ms: u64) -> bool {
    if !TE_ACTIVE.load(Ordering::Acquire) {
        return true;
    }
    let t = panel_sync_core::TeTiming {
        period_us: TE_PERIOD_US.load(Ordering::Relaxed),
        high_us: TE_HIGH_US.load(Ordering::Relaxed),
    };
    let w = panel_sync_core::windows(t, top, height, write_us);
    let start = now_us();
    let limit_us = timeout_ms.saturating_mul(1000).min(u32::MAX as u64) as u32;
    let mut prev_level = crate::drivers::gpio::read(TE_PIN).unwrap_or(false);
    let mut prev_t = start;
    crate::drivers::gpio::clear_edge_latch(TE_PIN);

    loop {
        let now = now_us();
        let level = crate::drivers::gpio::read(TE_PIN).unwrap_or(false);
        let period = TE_PERIOD_US.load(Ordering::Relaxed).max(1);
        // A rising edge seen while polling is exact.
        if level && !prev_level {
            observe_te_edge(now);
            TE_LAST_PHASE_US.store(0, Ordering::Relaxed);
            return true;
        }
        // The latch catches an edge that rose and fell while this task was
        // delayed by an interrupt: it happened between `prev_t` and `now`, so
        // use `prev_t` as the edge time, which overstates the phase and keeps
        // the window check conservative.
        if crate::drivers::gpio::edge_latched(TE_PIN) {
            crate::drivers::gpio::clear_edge_latch(TE_PIN);
            if !level {
                observe_te_edge(prev_t);
            }
        }
        prev_level = level;
        prev_t = now;
        // Inside the high porch pulse: the edge was at most high_us ago,
        // which is inside the first window for any image below the porch.
        if level && t.high_us <= w.w1_end {
            TE_LAST_PHASE_US.store(t.high_us, Ordering::Relaxed);
            return true;
        }
        let exact = TE_EXACT_US.load(Ordering::Acquire);
        if exact != 0 {
            let phase = now.wrapping_sub(exact) % period;
            if phase <= w.w1_end
                || (w.second_valid() && phase >= w.w2_start && phase <= w.w2_end)
            {
                TE_LAST_PHASE_US.store(phase, Ordering::Relaxed);
                return true;
            }
        }
        if now.wrapping_sub(start) > limit_us {
            return false;
        }
        crate::arch::xtensa::quiesce::poll();
        core::hint::spin_loop();
    }
}

/// Phase after the last TE rising edge at which the last accepted send
/// started, in microseconds (diagnostics).
pub fn te_last_phase_us() -> u32 {
    TE_LAST_PHASE_US.load(Ordering::Relaxed)
}

pub fn te_exact_us() -> u32 {
    TE_EXACT_US.load(Ordering::Acquire)
}

pub fn te_period_us() -> u32 {
    TE_PERIOD_US.load(Ordering::Relaxed)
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

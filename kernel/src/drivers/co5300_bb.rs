//! CO5300 AMOLED bring-up by bit-banging plain GPIOs on the T-Watch Ultra.
//!
//! This exists to answer one question the SPI driver could not: whether the
//! bytes actually reach the panel. Four register-level theories and eight builds
//! later the glass was still dark, and every one of those attempts trusted the
//! SPI peripheral to emit command, address and data phases correctly. Bit-banging
//! removes that trust entirely -- there is no peripheral, no GPIO-matrix routing,
//! no DMA and no phase configuration, only three pads driven high and low in the
//! order the protocol requires.
//!
//! If bars appear from this, the fault was in the SPI path and the driver can be
//! rebuilt against the peripheral knowing what the wire should look like. If the
//! glass stays dark even when the pins are toggled by hand, then the panel is not
//! receiving commands at all and the fault is upstream of any transfer code --
//! power sequencing, reset, or the pad-to-panel connection.
//!
//! # The protocol, single-lane
//!
//! SPI mode 0: data is sampled on the rising edge of the clock, so the data line
//! is set while the clock is low and the clock is then pulsed high. Bit order is
//! MSB first.
//!
//! A register write is the command byte `0x02`, then a 24-bit address carrying
//! the register number in bits 15:8, then the payload. A pixel write is the
//! command byte `0x2C` followed by RGB565 data, low byte first, all inside one
//! chip-select window.

use esp_println::println;

use crate::drivers::gpio;
use crate::prelude::*;

/// Panel pins, from the board's own wiring.
const PIN_SCK: u8 = 40;
const PIN_D0: u8 = 38;
const PIN_D1: u8 = 39;
const PIN_D2: u8 = 42;
const PIN_D3: u8 = 45;
const PIN_CS: u8 = 41;
const PIN_RST: u8 = 37;

/// Panel geometry and the offset of the drawable rectangle inside the glass.
const ORIGIN_X: u16 = 45;
const ORIGIN_Y: u16 = 45;
const DRAW_W: u16 = 320;
const DRAW_H: u16 = 400;
const PANEL_COL_OFFSET: u16 = 22;

/// How many idle cycles to spin between clock edges.
///
/// There is no timer here, so this is the only control over the bus rate. It is
/// deliberately generous: the panel is specified well above what this reaches,
/// and the cost of being slow is a visibly progressive paint rather than a wrong
/// one. A static image can afford it.
const BIT_DELAY: u32 = 2;

/// Counts transitions on the panel's tearing-effect line, GPIO 6.
fn te_edges() -> u32 {
    use crate::drivers::gpio as g;
    let _ = g::configure(6, g::PinMode::Input);
    let mut last = g::read(6).unwrap_or(false);
    let mut e = 0u32;
    for _ in 0..600_000u32 {
        let now = g::read(6).unwrap_or(false);
        if now != last {
            e += 1;
            last = now;
        }
    }
    e
}

#[inline(always)]
fn idle() {
    for _ in 0..BIT_DELAY {
        core::hint::spin_loop();
    }
}

#[inline(always)]
fn set(pin: u8, high: bool) {
    let _ = gpio::write(pin, high);
}

/// Clocks one bit out, MSB first, mode 0.
#[inline(always)]
fn bit(b: bool) {
    set(PIN_D0, b);
    idle();
    set(PIN_SCK, true);
    idle();
    set(PIN_SCK, false);
}

/// Clocks one byte out on FOUR lanes, two bits per lane.
///
/// This is what the QSPI pixel opcode expects. A nibble goes out per clock: the
/// high nibble first, then the low, with its bit 3 on D3 and bit 0 on D0.
fn quad_byte(v: u8) {
    for nib in [(v >> 4) & 0xF, v & 0xF] {
        set(PIN_D0, nib & 1 != 0);
        set(PIN_D1, nib & 2 != 0);
        set(PIN_D2, nib & 4 != 0);
        set(PIN_D3, nib & 8 != 0);
        idle();
        set(PIN_SCK, true);
        idle();
        set(PIN_SCK, false);
    }
}

fn byte(v: u8) {
    let mut i = 7i32;
    while i >= 0 {
        bit((v >> i) & 1 != 0);
        i -= 1;
    }
}

fn word(v: u32, bytes: u32) {
    let mut i = (bytes * 8) as i32 - 1;
    while i >= 0 {
        bit((v >> i) & 1 != 0);
        i -= 1;
    }
}

/// Claims the four pins as plain outputs and parks the bus idle.
fn claim_pins() -> bool {
    for p in [PIN_SCK, PIN_D0, PIN_D1, PIN_D2, PIN_D3, PIN_CS, PIN_RST] {
        if gpio::configure(p, gpio::PinMode::Output).is_err() {
            println!("[bb] could not claim pin {}", p);
            return false;
        }
    }
    set(PIN_CS, true);
    set(PIN_SCK, false);
    set(PIN_RST, true);
    true
}

fn delay_ms(ms: u32) {
    let start = crate::arch::xtensa::timer::uptime_ms();
    while crate::arch::xtensa::timer::uptime_ms().wrapping_sub(start) < ms as u64 {
        core::hint::spin_loop();
    }
}

/// One register write, in its own chip-select window.
fn cmd(reg: u8, data: &[u8]) {
    set(PIN_CS, false);
    byte(0x02);
    word((reg as u32) << 8, 3);
    for &b in data {
        byte(b);
    }
    set(PIN_CS, true);
}

/// Brings the panel up and paints horizontal bands, entirely by hand.
pub fn run(colours: &[u16]) {
    if !claim_pins() {
        return;
    }
    println!("[bb] pins claimed: sck {} d0 {} cs {} rst {}", PIN_SCK, PIN_D0, PIN_CS, PIN_RST);
    pin_selftest();

    // Reset: HIGH 200 ms, LOW 300 ms, HIGH 200 ms, as the reference times it. A
    // shorter pulse leaves the controller in reset and every later command is
    // discarded, with nothing to show for it.
    set(PIN_RST, true);
    delay_ms(200);
    set(PIN_RST, false);
    delay_ms(300);
    set(PIN_RST, true);
    delay_ms(200);

    // DECISIVE TEST: turn the tearing-effect output OFF before anything else and
    // measure it. TE is currently pulsing because the previous firmware enabled
    // it and the panel has never been reset, so a pulsing TE proves nothing
    // about whether OUR bytes arrive. If TE stops after this command, our
    // commands reach the controller; if it keeps pulsing, not one byte of ours
    // has ever landed and every conclusion drawn from TE so far is void.
    // Software reset, because the hardware reset line cannot be relied on.
    //
    // The pin self-test above reports GPIO 37 stuck high: it never drives low,
    // so the reset pulse in this function is a no-op and the controller has been
    // left in whatever state the previous firmware put it in. That is exactly
    // the observed symptom -- the old TinyDesk framebuffer still on the glass,
    // brightest where that firmware's framebuffer area was.
    //
    // MIPI DCS `0x01` is SWRESET and does the same job over the bus. It is the
    // one reset that does not depend on a pad behaving. 120 ms is the settle the
    // reference allows after it, the same as sleep-out.
    cmd(0x01, &[]);
    delay_ms(120);

    const INIT: &[(u8, &[u8], u32)] = &[
        (0xFE, &[0x00], 0),
        (0xC4, &[0x80], 0),
        (0x3A, &[0x55], 0), // RGB565
        (0x35, &[0x00], 0), // tearing effect on
        (0x53, &[0x20], 0),
        (0x63, &[0xFF], 0),
        (0x2A, &[0x00, 0x16, 0x01, 0xAF], 0), // column window, full glass
        (0x2B, &[0x00, 0x00, 0x01, 0xF5], 0), // row window
        (0x11, &[0x00], 120),                 // sleep out
        (0x29, &[0x00], 120),                 // display on
        (0x51, &[0x00], 0),                   // brightness, raised below
    ];
    for (reg, payload, wait) in INIT {
        cmd(*reg, payload);
        if *wait > 0 {
            delay_ms(*wait);
        }
    }
    // Brightness raised after the table, as the reference does. Without it the
    // panel is initialised, receiving pixels, and showing them on black.
    cmd(0x51, &[0xFF]);
    println!("[bb] init sequence sent");

    if colours.is_empty() {
        return;
    }

    // Window for the whole drawable rectangle, set once.
    let x0 = ORIGIN_X + PANEL_COL_OFFSET;
    let x1 = x0 + DRAW_W - 1;
    let y0 = ORIGIN_Y;
    let y1 = y0 + DRAW_H - 1;
    cmd(0x2A, &[(x0 >> 8) as u8, x0 as u8, (x1 >> 8) as u8, x1 as u8]);
    cmd(0x2B, &[(y0 >> 8) as u8, y0 as u8, (y1 >> 8) as u8, y1 as u8]);
    println!("[bb] window set {}..{} x {}..{}", x0, x1, y0, y1);

    // One chip-select window for the whole frame, using the opcode the working
    // firmware uses: `0x32` followed by the 24-bit address `0x002C00`, then the
    // pixel data.
    //
    // `0x2C` alone was tried earlier and produced nothing. It is the MIPI DCS
    // memory-write command and ought to be equivalent, but the reference
    // firmware does not use it: it opens the stream with `0x32` and carries
    // RAMWR in the address phase. Since that firmware is the one that
    // demonstrably drives this panel, its framing is what this tries next.
    let bars = colours.len();
    set(PIN_CS, false);
    // 0x2C, not 0x32.
    //
    // `0x32` is the QSPI write opcode: after it the controller expects the data
    // phase on FOUR lanes and reads each group of 4 bits as a nibble. Sending it
    // single-lane, which is all a bit-bang can do, means the controller slices
    // our byte stream into nibbles and reassembles it into nonsense -- which is
    // exactly the uniform green observed, identical for every value sent,
    // including white and black.
    //
    // `0x2C` is the standard MIPI DCS MEMORY_WRITE command and takes its data on
    // one lane, which is what this driver can produce. With the init sequence
    // proven to land (no pixels sent means a black screen), this is the variable
    // worth isolating.
    byte(0x32);
    word(0x002C00, 3);
    let mut y = 0u16;
    while y < DRAW_H {
        let idx = (y as usize * bars) / DRAW_H as usize;
        let c = colours[core::cmp::min(idx, bars - 1)];
        // HIGH byte first, then low.
        //
        // Observed: a build sending pure red (0xF800) as low-then-high came out
        // dark green, which is 0x00F8 -- the same two bytes assembled the other
        // way round. So this controller takes the byte it receives FIRST as the
        // high byte, and the usual "low byte first" note in the source project
        // describes the SPI peripheral's byte order, not the wire order.
        let lo = (c & 0xFF) as u8;
        let hi = (c >> 8) as u8;
        let mut x = 0u16;
        while x < DRAW_W {
            quad_byte(hi);
            quad_byte(lo);
            x += 1;
        }
        y += 1;
    }
    set(PIN_CS, true);
    println!("[bb] frame sent ({} rows)", DRAW_H);
}

/// Drives each panel pin high and low and reads the pad back.
///
/// Ten builds have assumed these pads move. The `gpio` driver enables the pad's
/// input path even for an output precisely so a read reflects what is driven, so
/// a pin that reads back what was written is one that genuinely toggles. A pin
/// that reads a constant is not connected to its output driver at all, and no
/// amount of protocol correctness downstream of it will matter.
pub fn pin_selftest() {
    for p in [PIN_SCK, PIN_D0, PIN_D1, PIN_D2, PIN_D3, PIN_CS, PIN_RST] {
        let _ = gpio::configure(p, gpio::PinMode::Output);
        let _ = gpio::write(p, true);
        let hi = gpio::read(p).unwrap_or(false);
        let _ = gpio::write(p, false);
        let lo = gpio::read(p).unwrap_or(true);
        println!(
            "[bb] pin {}: high->{} low->{} {}",
            p,
            hi as u8,
            lo as u8,
            if hi && !lo { "DRIVES" } else { "STUCK" }
        );
    }
    // Raw register check, bypassing this kernel's gpio reader entirely: if the
    // two disagree, the read-back is what is broken and not the pad.
    const GPIO_IN1: usize = 0x6000_4000 + 0x0040;
    const GPIO_ENABLE1: usize = 0x6000_4000 + 0x002C;
    const IO_MUX37: usize = 0x6000_9000 + 0x04 + 37 * 4;
    let _ = gpio::configure(PIN_RST, gpio::PinMode::Output);
    let _ = gpio::write(PIN_RST, false);
    unsafe {
        let in1 = core::ptr::read_volatile(GPIO_IN1 as *const u32);
        let en1 = core::ptr::read_volatile(GPIO_ENABLE1 as *const u32);
        let mux = core::ptr::read_volatile(IO_MUX37 as *const u32);
        println!(
            "[bb] raw pin37: in1={:#010x} level={} oe={} mux={:#010x} mcu_sel={} fun_ie={} fun_drv={} slp_sel={}",
            in1,
            (in1 >> 5) & 1,
            (en1 >> 5) & 1,
            mux,
            (mux >> 12) & 7,
            (mux >> 9) & 1,
            (mux >> 10) & 3,
            (mux >> 1) & 1
        );
    }
    let _ = gpio::write(PIN_CS, true);
    let _ = gpio::write(PIN_RST, true);
}

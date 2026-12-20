//! `gnuboy_core` — a `no_std` Rust port of the gnuboy Game Boy / Game Boy Color
//! emulator core.
//!
//! The design mirrors the C gnuboy core in the Escapement tree: a flat CPU
//! interpreter that advances hardware in small batches, pointer-based memory
//! maps, a scanline-tiled PPU, and a register-level APU. No BIOS is required;
//! like the C core with no BIOS loaded, execution starts at the cartridge entry
//! point 0x0100.
//!
//! The C source this is translated from is GPL-2.0-only
//! (see `COPYING` and `CREDITS` in this directory).

#![no_std]

extern crate alloc;

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

mod cpu;
mod hw;
mod lcd;
mod sound;
mod state;
mod tables;

pub const GB_WIDTH: usize = 160;
pub const GB_HEIGHT: usize = 144;

// Interrupt flags.
pub(crate) const IF_VBLANK: u8 = 0x01;
pub(crate) const IF_STAT: u8 = 0x02;
pub(crate) const IF_TIMER: u8 = 0x04;
pub(crate) const IF_SERIAL: u8 = 0x08;
pub(crate) const IF_PAD: u8 = 0x10;

// I/O register offsets.
pub(crate) const RI_P1: usize = 0x00;
pub(crate) const RI_SB: usize = 0x01;
pub(crate) const RI_SC: usize = 0x02;
pub(crate) const RI_DIV: usize = 0x04;
pub(crate) const RI_TIMA: usize = 0x05;
pub(crate) const RI_TMA: usize = 0x06;
pub(crate) const RI_TAC: usize = 0x07;
pub(crate) const RI_IF: usize = 0x0F;
pub(crate) const RI_LCDC: usize = 0x40;
pub(crate) const RI_STAT: usize = 0x41;
pub(crate) const RI_SCY: usize = 0x42;
pub(crate) const RI_SCX: usize = 0x43;
pub(crate) const RI_LY: usize = 0x44;
pub(crate) const RI_LYC: usize = 0x45;
pub(crate) const RI_DMA: usize = 0x46;
pub(crate) const RI_BGP: usize = 0x47;
pub(crate) const RI_OBP0: usize = 0x48;
pub(crate) const RI_OBP1: usize = 0x49;
pub(crate) const RI_WY: usize = 0x4A;
pub(crate) const RI_WX: usize = 0x4B;
pub(crate) const RI_KEY1: usize = 0x4D;
pub(crate) const RI_VBK: usize = 0x4F;
pub(crate) const RI_BIOS: usize = 0x50;
pub(crate) const RI_HDMA1: usize = 0x51;
pub(crate) const RI_HDMA2: usize = 0x52;
pub(crate) const RI_HDMA3: usize = 0x53;
pub(crate) const RI_HDMA4: usize = 0x54;
pub(crate) const RI_HDMA5: usize = 0x55;
pub(crate) const RI_BCPS: usize = 0x68;
pub(crate) const RI_BCPD: usize = 0x69;
pub(crate) const RI_OCPS: usize = 0x6A;
pub(crate) const RI_OCPD: usize = 0x6B;
pub(crate) const RI_SVBK: usize = 0x70;
pub(crate) const RI_IE: usize = 0xFF;

// Sound register offsets.
pub(crate) const RI_NR10: usize = 0x10;
pub(crate) const RI_NR11: usize = 0x11;
pub(crate) const RI_NR12: usize = 0x12;
pub(crate) const RI_NR13: usize = 0x13;
pub(crate) const RI_NR14: usize = 0x14;
pub(crate) const RI_NR21: usize = 0x16;
pub(crate) const RI_NR22: usize = 0x17;
pub(crate) const RI_NR23: usize = 0x18;
pub(crate) const RI_NR24: usize = 0x19;
pub(crate) const RI_NR30: usize = 0x1A;
pub(crate) const RI_NR31: usize = 0x1B;
pub(crate) const RI_NR32: usize = 0x1C;
pub(crate) const RI_NR33: usize = 0x1D;
pub(crate) const RI_NR34: usize = 0x1E;
pub(crate) const RI_NR41: usize = 0x20;
pub(crate) const RI_NR42: usize = 0x21;
pub(crate) const RI_NR43: usize = 0x22;
pub(crate) const RI_NR44: usize = 0x23;
pub(crate) const RI_NR50: usize = 0x24;
pub(crate) const RI_NR51: usize = 0x25;
pub(crate) const RI_NR52: usize = 0x26;

// MBC kinds, in the same order as gnuboy's enum.
pub(crate) const MBC_NONE: u8 = 0;
pub(crate) const MBC_MBC1: u8 = 1;
pub(crate) const MBC_MBC2: u8 = 2;
pub(crate) const MBC_MBC3: u8 = 3;
pub(crate) const MBC_MBC5: u8 = 4;
pub(crate) const MBC_MBC6: u8 = 5;
pub(crate) const MBC_MBC7: u8 = 6;
pub(crate) const MBC_HUC1: u8 = 7;
pub(crate) const MBC_HUC3: u8 = 8;
pub(crate) const MBC_MMM01: u8 = 9;

pub(crate) const GB_PALETTE_CGB: i32 = 35;
pub(crate) const GB_PALETTE_COUNT: i32 = 37;

/// Emulated hardware type.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum HwType {
    Dmg = 0,
    Cgb = 1,
    Sgb = 2,
}

/// Pixel format written into the frame buffer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VideoFormat {
    /// RGB565, native little-endian u16.
    Rgb565Le,
    /// RGB565 with the two bytes swapped, for big-endian panel bytes.
    Rgb565Be,
}

/// The scanline pixel buffer plus its leading padding. `repr(align(4))` keeps
/// the visible row word-aligned so the PPU can copy and fill it in 32-bit
/// chunks on Xtensa, where unaligned stores are lowered to byte stores.
#[repr(align(4))]
pub(crate) struct LcdBuf(pub(crate) [u8; 320]);

/// Colours one palette snapshot holds: 8 background and 8 object palettes of 4.
pub const PALETTE_LEN: usize = 64;

/// Palette snapshots a frame has room for: one per row, and one spare so that a
/// replacement can always be written before the old one is let go.
pub const PALETTE_SLOTS: usize = GB_HEIGHT + 1;

/// A frame's palette snapshots. Touched a few times a frame, so a caller with
/// fast and slow memory makes this in the slow one; see [`new_palettes`].
pub type Palettes = Vec<[u16; PALETTE_LEN]>;

/// Allocates one frame's snapshots.
pub fn new_palettes() -> Palettes {
    vec![[0; PALETTE_LEN]; PALETTE_SLOTS]
}

/// A rendered picture, as palette numbers with the palettes beside them.
///
/// A pixel is one byte rather than a 16-bit colour, so two pictures fit where
/// one did, and looking the colours up is left to whoever displays it. Games
/// change palettes between rows, so every row names its own snapshot.
pub struct Frame {
    /// `GB_WIDTH * GB_HEIGHT` palette numbers, each below [`PALETTE_LEN`].
    pub pixels: Vec<u8>,
    /// For each row, its index in `palettes`. On the heap like the other two, so
    /// that its address goes with the picture in [`Gnuboy::swap_frame`]: the
    /// kernel reads all three by address while the next frame is drawn.
    pub row_palette: Box<[u8; GB_HEIGHT]>,
    /// Colours in the configured video format.
    pub palettes: Palettes,
    /// Snapshots handed out so far.
    used: usize,
    /// Rows rendered since this frame became the one being drawn, one bit each.
    drawn: [u32; 5],
}

impl Frame {
    /// `palettes` comes from [`new_palettes`].
    pub fn new(palettes: Palettes) -> Self {
        assert!(palettes.len() == PALETTE_SLOTS);
        Frame {
            pixels: vec![0; GB_WIDTH * GB_HEIGHT],
            row_palette: Box::new([0; GB_HEIGHT]),
            palettes,
            used: 1,
            drawn: [0; 5],
        }
    }

    /// Makes the whole picture white, as the display is with the LCD off.
    fn blank(&mut self, white: u16) {
        self.used = 0;
        let white = self.add_palette(&[white; PALETTE_LEN]);
        self.row_palette.fill(white);
        self.drawn = [u32::MAX; 5];
    }

    fn begin(&mut self) {
        self.used = 0;
        self.drawn = [0; 5];
    }

    /// Stores a snapshot and returns its index.
    fn add_palette(&mut self, colours: &[u16; PALETTE_LEN]) -> u8 {
        let slot = if self.used < PALETTE_SLOTS {
            self.used += 1;
            self.used - 1
        } else {
            // Rows can be rendered more than once. At most GB_HEIGHT snapshots
            // are in use, so one is free.
            (0..PALETTE_SLOTS)
                .find(|s| !self.row_palette.contains(&(*s as u8)))
                .unwrap_or(0)
        };
        self.palettes[slot] = *colours;
        slot as u8
    }

    /// The colour of a pixel.
    pub fn colour(&self, x: usize, y: usize) -> u16 {
        let i = self.pixels[y * GB_WIDTH + x] as usize % PALETTE_LEN;
        self.palettes[self.row_palette[y] as usize][i]
    }
}

/// CPU registers and counters.
///
/// The eight 8-bit registers live in `r8` in the Game Boy's operand encoding
/// order (`B, C, D, E, H, L, (HL), A`) so indexed register access is a plain
/// array load instead of a match over jump tables. The struct is `repr(C)` and
/// ordered so every field sits inside Xtensa's short byte-offset range from
/// the emulator base. `ie` mirrors `ioregs[RI_IE]` so the per-instruction
/// interrupt check does not reach past that range into the I/O array.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Cpu {
    pub r8: [u8; 8],
    pub f: u8,
    pub ie: u8,
    pub ime: bool,
    pub ima: bool,
    pub halted: bool,
    pub double_speed: bool,
    /// `ime && (ioregs[RI_IF] & ie) != 0`, kept current on every write to
    /// IME, IE or IF so the per-instruction interrupt check is one flag.
    pub irq_take: bool,
    pub pc: u16,
    pub sp: u16,
    pub timer: i32,
    pub div: i32,
    /// Timer rate as a left shift of the CPU cycles, or 0 when TAC bit 2 is
    /// clear. Derived from `ioregs[RI_TAC]` on every TAC write so the
    /// per-batch timer advance does not reload the register and recompute it.
    pub timer_shift: i32,
}

impl Cpu {
    #[inline(always)]
    pub(crate) fn a(&self) -> u8 { self.r8[7] }
    #[inline(always)]
    pub(crate) fn f(&self) -> u8 { self.f }
    #[inline(always)]
    pub(crate) fn c(&self) -> u8 { self.r8[1] }
    #[inline(always)]
    pub(crate) fn set_a(&mut self, v: u8) { self.r8[7] = v; }
    #[inline(always)]
    pub(crate) fn set_f(&mut self, v: u8) { self.f = v; }
    #[inline(always)]
    pub(crate) fn bc(&self) -> u16 { ((self.r8[0] as u16) << 8) | self.r8[1] as u16 }
    #[inline(always)]
    pub(crate) fn de(&self) -> u16 { ((self.r8[2] as u16) << 8) | self.r8[3] as u16 }
    #[inline(always)]
    pub(crate) fn hl(&self) -> u16 { ((self.r8[4] as u16) << 8) | self.r8[5] as u16 }
    #[inline(always)]
    pub(crate) fn af(&self) -> u16 { ((self.r8[7] as u16) << 8) | self.f as u16 }
    #[inline(always)]
    pub(crate) fn set_bc(&mut self, v: u16) { self.r8[0] = (v >> 8) as u8; self.r8[1] = v as u8; }
    #[inline(always)]
    pub(crate) fn set_de(&mut self, v: u16) { self.r8[2] = (v >> 8) as u8; self.r8[3] = v as u8; }
    #[inline(always)]
    pub(crate) fn set_hl(&mut self, v: u16) { self.r8[4] = (v >> 8) as u8; self.r8[5] = v as u8; }
    #[inline(always)]
    pub(crate) fn set_af(&mut self, v: u16) { self.r8[7] = (v >> 8) as u8; self.f = v as u8; }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Rtc {
    pub sel: i32,
    /// Bits 6 (halt) and 7 (day-counter carry) of RTC register 0x0C.
    pub flags: i32,
    pub latch: i32,
    pub dirty: i32,
    pub ticks: i32,
    /// 9-bit day counter, 0..=511.
    pub d: i32,
    pub h: i32,
    pub m: i32,
    pub s: i32,
    pub regs: [i32; 5],
}

/// The MBC3 real-time clock's live state, as the cartridge pins see it.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct RtcState {
    pub seconds: u8,
    pub minutes: u8,
    pub hours: u8,
    /// 9-bit day counter, 0..=511.
    pub days: u16,
    /// Halt flag (register 0x0C bit 6): stops the clock.
    pub halted: bool,
    /// Day-counter overflow carry (register 0x0C bit 7), sticky until cleared.
    pub carry: bool,
}

impl RtcState {
    /// Advances the clock by `secs` seconds of elapsed time. A halted clock
    /// does not move, and crossing 512 days wraps the counter and sets the
    /// carry flag, which stays set until the cartridge program clears it.
    pub fn advance(&mut self, secs: u64) {
        if self.halted || secs == 0 {
            return;
        }
        let total = self.days as u64 * 86_400
            + self.hours as u64 * 3_600
            + self.minutes as u64 * 60
            + self.seconds as u64
            + secs;
        let days = total / 86_400;
        if days >= 512 {
            self.carry = true;
        }
        let rem = total % 86_400;
        self.days = (days % 512) as u16;
        self.hours = (rem / 3_600) as u8;
        self.minutes = ((rem % 3_600) / 60) as u8;
        self.seconds = (rem % 60) as u8;
    }
}

pub(crate) struct Cart {
    pub name: [u8; 17],
    pub colorize: i32,
    pub romsize: u32,
    pub ramsize: u32,
    pub sram_dirty: u32,
    pub has_rumble: bool,
    pub has_sensor: bool,
    pub has_battery: bool,
    pub has_rtc: bool,
    pub rtc: Rtc,
    pub mbc: u8,
    pub bankmode: i32,
    pub enableram: i32,
    pub rombank: u32,
    pub rambank: u32,
    /// Several games in one MBC1 cartridge, with its own ROM bank wiring.
    pub multicart: bool,
}

impl Cart {
    fn new() -> Self {
        Cart {
            name: [0; 17],
            colorize: 0,
            romsize: 0,
            ramsize: 0,
            sram_dirty: 0,
            has_rumble: false,
            has_sensor: false,
            has_battery: false,
            has_rtc: false,
            rtc: Rtc::default(),
            mbc: MBC_NONE,
            bankmode: 0,
            enableram: 0,
            rombank: 0,
            rambank: 0,
            multicart: false,
        }
    }
}

/// What the display shows. Turning the LCD off clears it, and turning it on
/// leaves it as it was until the second frame.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LcdShow {
    /// Off for a whole frame, and cleared.
    Blank,
    /// Turned on; this frame is not shown.
    FirstFrame,
    On,
}

/// The Game Boy / Game Boy Color emulator.
///
/// `repr(C)` with the hot fields first: the page maps, CPU, I/O registers and
/// APU sit within the Xtensa load/store immediate ranges from the struct base,
/// so the interpreter's memory accessors can address them directly instead of
/// recomputing or spilling field pointers. `oam` and the scanline buffer are
/// touched through pointers once per line and sit at the end.
#[repr(C)]
pub struct Gnuboy {
    pub(crate) rmap: [*const u8; 16],
    pub(crate) cpu: Cpu,
    pub(crate) ioregs: [u8; 256],
    pub(crate) wmap: [*mut u8; 16],
    pub(crate) snd: sound::Sound,

    pub(crate) lcd_cycles: i32,
    /// The window's next row, or -1 until LY has matched WY in this frame.
    /// It moves on only on lines that show the window, so a game can hide the
    /// window partway down and carry on with it later.
    pub(crate) window_row: i32,
    pub(crate) serial: i32,
    pub(crate) hdma: i32,
    pub(crate) frames: u32,
    pub(crate) colorize: i32,
    pub(crate) samplerate: i32,

    // Hardware timing, in half-dot units (2.097 MHz): the time at the current
    // instruction boundary, the time already applied to the timer, LCD,
    // serial port and APU, and the time the next CPU-visible event is due.
    // Transient within one `cpu_emulate` call.
    pub(crate) hw_pending: i32,
    pub(crate) hw_synced: i32,
    pub(crate) hw_event: i32,

    pub(crate) ilines: u8,
    pub(crate) pad: u8,
    pub(crate) hwtype: u8,
    pub(crate) vid_enabled: bool,
    pub(crate) lcd_show: LcdShow,
    pub(crate) vid_format: VideoFormat,
    pub(crate) pal_dirty: bool,

    pub(crate) rom: Vec<u8>,
    pub(crate) ram: Vec<u8>,
    pub(crate) wram: Vec<u8>,
    pub(crate) vram: Vec<u8>,
    pub(crate) frame: Frame,
    /// Snapshot of `palette` in `frame`, if it is current.
    pub(crate) palette_slot: Option<u8>,

    pub(crate) cart: Cart,
    pub(crate) palette: [u16; 64],
    pub(crate) pal: [u8; 128],
    pub(crate) oam: [u8; 256],
    // Padded so a negative WX (the window can start at -7) stays in bounds.
    pub(crate) lcd_buf: LcdBuf,
    // Audio output. Kept at the end so the hot fields above keep the offsets
    // the interpreter's short load/store immediate ranges were laid out for.
    pub(crate) audio_pcm: Vec<i16>,
    pub(crate) audio_enabled: bool,
}

impl Gnuboy {
    /// Creates an emulator. Call [`load_rom`](Self::load_rom), then
    /// [`reset`](Self::reset), then [`run_frame`](Self::run_frame).
    ///
    /// `palettes` is for the first frame. The large buffers are allocated here in
    /// the order work RAM, video RAM, pixels.
    pub fn new(video_format: VideoFormat, samplerate: u32, palettes: Palettes) -> Self {
        Gnuboy {
            cpu: Cpu {
                pc: 0,
                sp: 0,
                r8: [0; 8],
                f: 0,
                ie: 0,
                timer: 0,
                div: 0,
                timer_shift: 0,
                ime: false,
                ima: false,
                halted: false,
                double_speed: false,
                irq_take: false,
            },
            cart: Cart::new(),
            rom: Vec::new(),
            ram: Vec::new(),
            wram: vec![0u8; 8 * 4096],
            vram: vec![0u8; 2 * 8192],
            ioregs: [0; 256],
            oam: [0; 256],
            pal: [0; 128],
            rmap: [core::ptr::null(); 16],
            wmap: [core::ptr::null_mut(); 16],
            lcd_cycles: 0,
            ilines: 0,
            pad: 0,
            serial: 0,
            hdma: 0,
            hwtype: HwType::Dmg as u8,
            frames: 0,
            vid_enabled: false,
            lcd_show: LcdShow::On,
            vid_format: video_format,
            colorize: GB_PALETTE_CGB,
            palette: [0; 64],
            frame: Frame::new(palettes),
            palette_slot: None,
            lcd_buf: LcdBuf([0; 320]),
            window_row: -1,
            pal_dirty: true,
            snd: sound::Sound::new(),
            samplerate: samplerate as i32,
            hw_pending: 0,
            hw_synced: 0,
            hw_event: 0,
            audio_pcm: Vec::new(),
            audio_enabled: false,
        }
    }

    #[inline(always)]
    pub(crate) fn is_cgb(&self) -> bool {
        self.hwtype == HwType::Cgb as u8
    }

    /// Loads a cartridge image, taking ownership of the supplied buffer so no
    /// second copy of a multi-megabyte ROM is made.
    pub fn load_rom(&mut self, mut data: Vec<u8>) -> Result<(), i32> {
        if data.len() < 0x200 {
            return Err(-1);
        }

        let header = &data[..0x200];
        let cart_type = header[0x0147];
        let rom_size_byte = header[0x0148];
        let ram_size_byte = header[0x0149];

        if header[0x0143] == 0x80 || header[0x0143] == 0xC0 {
            self.hwtype = HwType::Cgb as u8;
        } else if header[0x0146] == 0x03 {
            self.hwtype = HwType::Sgb as u8;
        } else {
            self.hwtype = HwType::Dmg as u8;
        }

        self.cart.name[..16].copy_from_slice(&header[0x0134..0x0144]);
        self.cart.name[16] = 0;

        self.cart.has_battery = matches!(
            cart_type,
            3 | 6 | 9 | 13 | 15 | 16 | 19 | 27 | 30 | 255
        );
        self.cart.has_rtc = matches!(cart_type, 15 | 16);
        self.cart.has_rumble = matches!(cart_type, 28 | 29 | 30);
        self.cart.has_sensor = cart_type == 34;
        self.cart.colorize = 0;

        self.cart.mbc = match cart_type {
            1..=3 => MBC_MBC1,
            5..=6 => MBC_MBC2,
            11..=13 => MBC_MMM01,
            15..=19 => MBC_MBC3,
            25..=30 => MBC_MBC5,
            32 => MBC_MBC6,
            34 => MBC_MBC7,
            254 => MBC_HUC3,
            255 => MBC_HUC1,
            _ => MBC_NONE,
        };

        let rom_banks: u32 = if rom_size_byte < 9 {
            2u32 << rom_size_byte
        } else if rom_size_byte > 0x51 && rom_size_byte < 0x55 {
            128
        } else {
            return Err(-2);
        };
        self.cart.romsize = rom_banks;

        let ram_banks: u32 = if ram_size_byte < 6 {
            [1u32, 1, 1, 4, 16, 8][ram_size_byte as usize]
        } else {
            1
        };
        self.cart.ramsize = ram_banks;

        if !self.is_cgb() {
            self.detect_colorization(header);
        }

        // Make the buffer exactly the declared cartridge size, so every mapped
        // ROM bank is a valid slice.
        let needed = rom_banks as usize * 0x4000;
        if data.len() < needed {
            data.resize(needed, 0);
        } else if data.len() > needed {
            data.truncate(needed);
        }
        self.rom = data;
        self.ram = vec![0u8; ram_banks as usize * 0x2000];

        // Each game starts at a multiple of 256 KiB with a header of its own.
        self.cart.multicart = self.cart.mbc == MBC_MBC1
            && rom_banks == 64
            && self.rom[0x40104..0x40134] == self.rom[0x0104..0x0134];

        self.hw_updatemap();
        Ok(())
    }

    fn detect_colorization(&mut self, header: &[u8]) {
        use tables::{COLORIZATION_PALETTES, COL_DISAMBIG_CHARS, COL_PALETTE_INFO, COL_CHECKSUM};
        let mut checksum: u8 = 0;
        for &b in &header[0x0134..0x0144] {
            checksum = checksum.wrapping_add(b);
        }
        let mut info_idx: usize = 0;
        for (idx, &c) in COL_CHECKSUM.iter().enumerate() {
            if c == checksum {
                info_idx = idx;
                if idx > 0x40 {
                    let mut i = idx - 0x41;
                    let mut j = 0usize;
                    while i < 29 {
                        if header[0x0137] == COL_DISAMBIG_CHARS[i] {
                            info_idx += j;
                            break;
                        }
                        i += 14;
                        j += 14;
                    }
                }
                break;
            }
        }
        self.cart.colorize = COL_PALETTE_INFO[info_idx] as i32;
        let _ = COLORIZATION_PALETTES;
    }

    /// Power-on or soft reset, matching `gnuboy_reset`.
    pub fn reset(&mut self, hard: bool) {
        self.hw_reset(hard);
        self.lcd_reset(hard);
        self.cpu_reset();
        self.sound_reset();
    }

    /// Sets the active button bitmap (gnuboy pad encoding).
    pub fn set_pad(&mut self, pad: u8) {
        if self.pad != pad {
            self.hw_setpad(pad);
        }
    }

    /// Emulates one full frame. `draw == false` skips scanline rendering.
    pub fn run_frame(&mut self, draw: bool) {
        self.vid_enabled = draw;
        let mut cycles: i32 = 0;

        if self.ioregs[RI_LCDC] & 0x80 == 0 {
            cycles += 154 * 228;
            let _ = self.cpu_emulate(cycles);
            if draw && self.ioregs[RI_LCDC] & 0x80 == 0 && self.lcd_show != LcdShow::Blank {
                // As `sync_palette` gives it, with the sixth green bit clear.
                self.frame.blank(match self.vid_format {
                    VideoFormat::Rgb565Be => 0xDFFF,
                    _ => 0xFFDF,
                });
                self.palette_slot = None;
                self.lcd_show = LcdShow::Blank;
            }
            return;
        }

        // A frame is at most 154 line times even when the game turns the LCD
        // off partway through: with the LCD off LY no longer advances, so the
        // line loops would otherwise keep running until the game turns it back
        // on, emulating several frames in one call and emitting a burst of
        // audio that the pacing loop then has to absorb in one frame slot.
        let mut head = 0;
        while self.ioregs[RI_LY] <= 144 && head < 154 {
            cycles += 228;
            cycles -= self.cpu_emulate(cycles);
            head += 1;
        }
        if self.ioregs[RI_LY] <= 144 {
            return;
        }

        self.hw_vblank();

        let mut tail = 0;
        while self.ioregs[RI_LY] > 0 && tail < 9 {
            cycles += 228;
            cycles -= self.cpu_emulate(cycles);
            tail += 1;
        }
    }

    /// The picture being rendered; complete after [`run_frame`](Self::run_frame).
    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    /// Completes the picture from the one before it, for use with
    /// [`swap_frame`](Self::swap_frame).
    ///
    /// Rows are not rendered while a game has the LCD off, and with one buffer
    /// they simply keep their old pixels. With two, those pixels are in the
    /// other buffer, which the caller passes as `prev`. Returns false, changing
    /// nothing, if no row was rendered: then `prev` is still the current picture.
    pub fn finish_frame(&mut self, prev: &Frame) -> bool {
        if self.frame.drawn == [0; 5] {
            return false;
        }
        let mut copied: Option<(u8, u8)> = None;
        for y in 0..GB_HEIGHT {
            if self.frame.drawn[y >> 5] & (1 << (y & 31)) != 0 {
                continue;
            }
            let row = y * GB_WIDTH..(y + 1) * GB_WIDTH;
            self.frame.pixels[row.clone()].copy_from_slice(&prev.pixels[row]);
            let from = prev.row_palette[y];
            let to = match copied {
                Some((f, t)) if f == from => t,
                _ => {
                    // Not yet a reference to a snapshot of this frame.
                    self.frame.row_palette[y] = u8::MAX;
                    self.frame.add_palette(&prev.palettes[from as usize])
                }
            };
            copied = Some((from, to));
            self.frame.row_palette[y] = to;
        }
        true
    }

    /// Exchanges the finished picture for the one to render into next.
    pub fn swap_frame(&mut self, next: &mut Frame) {
        core::mem::swap(&mut self.frame, next);
        self.frame.begin();
        self.palette_slot = None;
    }

    pub fn hwtype(&self) -> u8 {
        self.hwtype
    }

    /// Whether the CPU is in CGB double-speed mode (KEY1 bit 7).
    pub fn double_speed(&self) -> bool {
        self.cpu.double_speed
    }

    /// Kept for parity with the C API; it has no effect.
    pub fn set_hwtype(&mut self, _hwtype: HwType) {}

    pub fn get_palette(&self) -> i32 {
        self.colorize
    }

    pub fn set_palette(&mut self, pal: i32) {
        self.colorize = pal;
        self.lcd_pal_dirty();
    }

    pub fn sram(&self) -> &[u8] {
        &self.ram
    }

    pub fn sram_dirty(&self) -> bool {
        self.cart.sram_dirty != 0
    }

    /// Whether the cartridge has battery-backed save RAM.
    pub fn has_battery(&self) -> bool {
        self.cart.has_battery
    }

    /// Replaces the cartridge's save RAM with `data`, padding the remainder
    /// with 0xFF (the erased state real SRAM powers up in), and clears the
    /// dirty flag. Call this after `reset(true)`, which fills RAM with 0xFF.
    pub fn load_sram(&mut self, data: &[u8]) {
        let n = core::cmp::min(data.len(), self.ram.len());
        self.ram[..n].copy_from_slice(&data[..n]);
        self.ram[n..].fill(0xFF);
        self.cart.sram_dirty = 0;
    }

    /// Clears the dirty flag tracked for save RAM writes.
    pub fn clear_sram_dirty(&mut self) {
        self.cart.sram_dirty = 0;
    }


    /// The cartridge's save RAM for loading a battery save into, marked clean.
    /// Bytes not written stay 0xFF after `reset(true)`.
    pub fn sram_mut(&mut self) -> &mut [u8] {
        self.cart.sram_dirty = 0;
        &mut self.ram
    }

    /// Whether the cartridge carries an MBC3 real-time clock.
    pub fn has_rtc(&self) -> bool {
        self.cart.has_rtc
    }

    /// The live RTC state.
    pub fn rtc_state(&self) -> RtcState {
        let rtc = &self.cart.rtc;
        RtcState {
            seconds: rtc.s.clamp(0, 59) as u8,
            minutes: rtc.m.clamp(0, 59) as u8,
            hours: rtc.h.clamp(0, 23) as u8,
            days: (rtc.d & 0x1FF) as u16,
            halted: (rtc.flags & 0x40) != 0,
            carry: (rtc.flags & 0x80) != 0,
        }
    }

    /// Installs a live RTC state without touching the latched read registers or
    /// the game-write dirty flag. `ticks` restarts so the core's own per-frame
    /// tick does not double-count time a caller is driving externally.
    pub fn set_rtc_state(&mut self, st: RtcState) {
        let rtc = &mut self.cart.rtc;
        rtc.s = (st.seconds % 60) as i32;
        rtc.m = (st.minutes % 60) as i32;
        rtc.h = (st.hours % 24) as i32;
        rtc.d = (st.days & 0x1FF) as i32;
        rtc.flags = (if st.halted { 0x40 } else { 0 }) | (if st.carry { 0x80 } else { 0 });
        rtc.ticks = 0;
    }

    /// True when the game wrote the RTC registers since the last clear.
    pub fn rtc_dirty(&self) -> bool {
        self.cart.rtc.dirty != 0
    }

    /// Clears the game-write dirty flag.
    pub fn clear_rtc_dirty(&mut self) {
        self.cart.rtc.dirty = 0;
    }
}

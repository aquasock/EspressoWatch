//! Runs generated Game Boy programs on the real emulator core and checks the
//! value and flags every arithmetic, rotate, shift and bit instruction leaves,
//! and the pictures it draws.
//!
//! The expected results are written out here from the documented instruction
//! set and display hardware, not taken from the core.

use gnuboy_core::{new_palettes, Frame, Gnuboy, HwType, RtcState, VideoFormat};

const Z: u8 = 0x80;
const N: u8 = 0x40;
const H: u8 = 0x20;
const C: u8 = 0x10;

const ALU: [&str; 8] = ["ADD", "ADC", "SUB", "SBC", "AND", "XOR", "OR", "CP"];
const OPERANDS: [u8; 8] = [0x00, 0x01, 0x0F, 0x10, 0x7F, 0x80, 0xF0, 0xFF];

fn flag(on: bool, bit: u8) -> u8 {
    if on { bit } else { 0 }
}

fn alu(op: usize, a: u8, n: u8, carry: bool) -> (u8, u8) {
    let (ai, ni) = (a as i32, n as i32);
    let cy = if (op == 1 || op == 3) && carry { 1 } else { 0 };
    match op {
        0 | 1 => {
            let r = ai + ni + cy;
            let v = r as u8;
            (v, flag(v == 0, Z) | flag((ai & 15) + (ni & 15) + cy > 15, H) | flag(r > 255, C))
        }
        2 | 3 | 7 => {
            let r = ai - ni - cy;
            let v = r as u8;
            let f = N | flag(v == 0, Z) | flag((ai & 15) - (ni & 15) - cy < 0, H) | flag(r < 0, C);
            (if op == 7 { a } else { v }, f)
        }
        4 => (a & n, flag(a & n == 0, Z) | H),
        5 => (a ^ n, flag(a ^ n == 0, Z)),
        _ => (a | n, flag(a | n == 0, Z)),
    }
}

/// The CB-prefixed instruction in `op`, whatever register it names.
fn cb(op: u8, v: u8, carry: bool) -> (u8, u8) {
    let bit = 1u8 << ((op >> 3) & 7);
    let cin = carry as u8;
    let (r, out) = match op >> 3 {
        0 => (v.rotate_left(1), v & 0x80 != 0),
        1 => (v.rotate_right(1), v & 1 != 0),
        2 => (v << 1 | cin, v & 0x80 != 0),
        3 => (v >> 1 | cin << 7, v & 1 != 0),
        4 => (v << 1, v & 0x80 != 0),
        5 => (v >> 1 | v & 0x80, v & 1 != 0),
        6 => (v.rotate_left(4), false),
        7 => (v >> 1, v & 1 != 0),
        8..=15 => return (v, flag(v & bit == 0, Z) | H | flag(carry, C)),
        // RES and SET leave the flags alone; SCF or CCF set them to carry only.
        16..=23 => return (v & !bit, flag(carry, C)),
        _ => return (v | bit, flag(carry, C)),
    };
    (r, flag(r == 0, Z) | flag(out, C))
}

/// Runs `body` for B = 0..=255 and returns the (value, flags) pair it leaves in
/// A and on the stack each time. `body` must end with PUSH AF, then the value
/// in A.
fn run(body: &[u8]) -> Vec<(u8, u8)> {
    let mut code = vec![
        0x3E, 0x0A, 0xEA, 0x00, 0x00, // LD A,0x0A; LD (0x0000),A: enable save RAM
        0x11, 0x00, 0xA0, // LD DE,0xA000
        0x06, 0x00, // LD B,0
    ];
    let top = 0x150 + code.len() as u16;
    code.extend(body);
    code.extend([
        0x12, 0x13, // LD (DE),A; INC DE
        0xE1, 0x7D, // POP HL; LD A,L
        0x12, 0x13, // LD (DE),A; INC DE
        0x04, // INC B
        0xC2, top as u8, (top >> 8) as u8, // JP NZ,top
        0x18, 0xFE, // JR self
    ]);

    let mut rom = vec![0u8; 0x8000];
    rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]);
    rom[0x147] = 0x03; // MBC1, RAM, battery
    rom[0x149] = 0x02; // 8 KiB of it
    rom[0x150..0x150 + code.len()].copy_from_slice(&code);

    let mut gb = Box::new(Gnuboy::new(VideoFormat::Rgb565Le, 44100, new_palettes()));
    gb.set_hwtype(HwType::Dmg);
    gb.load_rom(rom).expect("load");
    gb.reset(true);
    for _ in 0..8 {
        gb.run_frame(false);
    }
    gb.sram()[..512].chunks(2).map(|c| (c[0], c[1])).collect()
}

fn check(name: &str, got: Vec<(u8, u8)>, want: impl Fn(u8) -> (u8, u8)) -> u32 {
    let mut bad = 0;
    for v in 0..=255u8 {
        let (g, w) = (got[v as usize], want(v));
        if g != w {
            if bad == 0 {
                eprintln!("{name} input {v:02x}: got {:02x} flags {:02x}, want {:02x} flags {:02x}",
                          g.0, g.1, w.0, w.1);
            }
            bad += 1;
        }
    }
    (bad != 0) as u32
}

struct Rng(u32);

impl Rng {
    fn next(&mut self) -> u8 {
        self.0 = self.0.wrapping_mul(1103515245).wrapping_add(12345);
        (self.0 >> 16) as u8
    }
}

/// Everything the display hardware needs for a still picture.
struct Scene {
    vram: Vec<u8>, // two 8 KiB banks
    oam: Vec<u8>,
    palettes: Vec<u8>, // background, then object; 64 bytes each
    lcdc: u8,
    scy: u8,
    scx: u8,
    wy: u8,
    wx: u8,
}

impl Scene {
    fn random(rng: &mut Rng) -> Self {
        let mut vram: Vec<u8> = (0..0x4000).map(|_| rng.next()).collect();
        // Blank some tile lines, or sprites would never show what is under them.
        for line in vram.chunks_mut(2) {
            if rng.next() & 3 == 0 {
                line.fill(0);
            }
        }
        let mut oam: Vec<u8> = (0..160).map(|_| rng.next()).collect();
        for (i, b) in oam.iter_mut().enumerate() {
            match i & 3 {
                0 => *b %= 165,
                1 => *b %= 176,
                _ => {}
            }
        }
        Scene {
            vram,
            oam,
            palettes: (0..128).map(|_| rng.next()).collect(),
            lcdc: 0x80 | rng.next() & 0x7F,
            scy: rng.next(),
            scx: rng.next(),
            wy: rng.next() % 160,
            wx: rng.next() % 175,
        }
    }

    /// A cartridge that loads the scene, turns the LCD on and runs `tail`.
    fn rom(&self, tail: &[u8]) -> Vec<u8> {
        let ldh = |reg: u8, v: u8| [0x3E, v, 0xE0, reg];
        let mut code = vec![0xF3];
        code.extend(ldh(0x40, 0));
        for bank in 0..2u8 {
            code.extend(ldh(0x4F, bank));
            // LD HL,source; LD DE,0x8000; then copy until D is 0xA0
            code.extend([0x21, 0x00, 0x40 + 0x20 * bank, 0x11, 0x00, 0x80]);
            code.extend([0x2A, 0x12, 0x13, 0x7A, 0xFE, 0xA0, 0x20, 0xF8]);
        }
        // LD HL,0x1000; LD DE,0xFE00; LD B,160; copy
        code.extend([0x21, 0x00, 0x10, 0x11, 0x00, 0xFE, 0x06, 160]);
        code.extend([0x2A, 0x12, 0x13, 0x05, 0x20, 0xFA]);
        for index in [0x68u8, 0x6A] {
            code.extend(ldh(index, 0x80));
            // LD B,64; LD A,(HL+); LDH (data),A; DEC B; JR NZ
            code.extend([0x06, 64, 0x2A, 0xE0, index + 1, 0x05, 0x20, 0xFA]);
        }
        for (reg, v) in [(0x42, self.scy), (0x43, self.scx), (0x4A, self.wy), (0x4B, self.wx),
                         (0x40, self.lcdc)] {
            code.extend(ldh(reg, v));
        }
        code.extend(tail);

        let mut rom = vec![0u8; 0x8000];
        rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]);
        rom[0x143] = 0x80; // CGB
        rom[0x150..0x150 + code.len()].copy_from_slice(&code);
        rom[0x1000..0x10A0].copy_from_slice(&self.oam);
        rom[0x10A0..0x1120].copy_from_slice(&self.palettes);
        rom[0x4000..].copy_from_slice(&self.vram);
        rom
    }

    /// The tile's colour number at (x, y) with CGB attributes `attr`.
    fn tile(&self, at: usize, attr: u8, x: usize, y: usize, height: usize) -> u8 {
        let y = if attr & 0x40 != 0 { height - 1 - y } else { y };
        let bit = if attr & 0x20 != 0 { x } else { 7 - x };
        let at = at + y * 2 + if attr & 0x08 != 0 { 0x2000 } else { 0 };
        (self.vram[at] >> bit & 1) | (self.vram[at + 1] >> bit & 1) << 1
    }

    /// One pixel, worked out alone from the hardware's documented rules.
    fn pixel(&self, x: usize, y: usize) -> u16 {
        let (wx, wy) = (self.wx as i32 - 7, self.wy as usize);
        let window = self.lcdc & 0x20 != 0 && y >= wy && wy < 144 && x as i32 >= wx;
        let (map, tx, ty) = if window {
            (self.lcdc & 0x40, (x as i32 - wx) as usize, y - wy)
        } else {
            (self.lcdc & 0x08, (x + self.scx as usize) & 255, (y + self.scy as usize) & 255)
        };
        let cell = if map != 0 { 0x1C00 } else { 0x1800 } + (ty / 8) * 32 + tx / 8;
        let (number, attr) = (self.vram[cell], self.vram[cell + 0x2000]);
        let at = if self.lcdc & 0x10 != 0 {
            number as usize * 16
        } else {
            (0x1000 + number as i8 as i32 * 16) as usize
        };
        let back = self.tile(at, attr, tx & 7, ty & 7, 8);
        let mut colour = (attr & 7) as usize * 4 + back as usize;

        if self.lcdc & 0x02 != 0 {
            let height = if self.lcdc & 0x04 != 0 { 16 } else { 8 };
            let row = |o: &[u8]| y as i32 + 16 - o[0] as i32;
            let on_line = self.oam.chunks(4).filter(|o| (0..height).contains(&row(o))).take(10);
            for o in on_line {
                let column = x as i32 + 8 - o[1] as i32;
                if !(0..8).contains(&column) {
                    continue;
                }
                let number = if height == 16 { o[2] & 0xFE } else { o[2] } as usize;
                let front = self.tile(number * 16, o[3], column as usize, row(o) as usize,
                                      height as usize);
                if front == 0 {
                    continue;
                }
                // The highest-priority opaque sprite takes the pixel first,
                // even if the background then covers it; only that sprite's
                // priority decides whether the background is drawn instead.
                // LCDC bit 0 clear puts every sprite in front.
                if back == 0 || self.lcdc & 0x01 == 0 || (o[3] | attr) & 0x80 == 0 {
                    colour = 32 + (o[3] & 7) as usize * 4 + front as usize;
                }
                break;
            }
        }
        let c = self.palettes[colour * 2] as u16 | (self.palettes[colour * 2 + 1] as u16) << 8;
        (c & 0x1F) << 11 | (c >> 5 & 0x1F) << 6 | (c >> 10 & 0x1F)
    }
}

/// Two overlapping opaque sprites under a priority-covered background: the
/// higher-priority sprite masks the lower one where the background wins.
fn sprite_priority() -> u32 {
    let mut failed = 0;
    for (oam_prio, bg_prio) in [(true, false), (false, true), (false, false)] {
        let mut scene = Scene {
            vram: vec![0; 0x4000],
            oam: vec![0; 160],
            palettes: (0..128).map(|i| (i / 2 * 17) as u8).collect(),
            lcdc: 0x93,
            scy: 0,
            scx: 0,
            wy: 0,
            wx: 0,
        };
        // Tiles 1, 2 and 3 are solid colours 1, 2 and 3.
        for (tile, row) in [(1usize, [0xFF, 0x00]), (2, [0x00, 0xFF]), (3, [0xFF, 0xFF])] {
            for line in 0..8 {
                scene.vram[tile * 16 + line * 2..tile * 16 + line * 2 + 2].copy_from_slice(&row);
            }
        }
        scene.vram[0x1800..0x1C00].fill(1);
        if bg_prio {
            scene.vram[0x2000 + 10 * 32 + 10] = 0x80;
        }
        scene.oam[0..4].copy_from_slice(&[96, 88, 2, if oam_prio { 0x80 } else { 0 }]);
        scene.oam[4..8].copy_from_slice(&[96, 88, 3, 0]);

        let mut gb = boot(scene.rom(&[0x18, 0xFE]));
        for _ in 0..24 {
            gb.run_frame(true);
        }
        let wrong: Vec<_> = (0..144 * 160)
            .map(|i| (i % 160, i / 160))
            .filter(|&(x, y)| gb.frame().colour(x, y) != scene.pixel(x, y))
            .collect();
        if !wrong.is_empty() {
            failed += 1;
            eprintln!("sprite priority oam={oam_prio} bg={bg_prio}: {} pixels differ, first {:?}",
                      wrong.len(), wrong[0]);
        }
    }
    failed
}

fn boot(rom: Vec<u8>) -> Box<Gnuboy> {
    let mut gb = Box::new(Gnuboy::new(VideoFormat::Rgb565Le, 44100, new_palettes()));
    gb.set_hwtype(HwType::Cgb);
    gb.load_rom(rom).expect("load");
    gb.reset(true);
    gb
}

/// Random still pictures, against `Scene::pixel`.
fn pictures() -> u32 {
    let mut rng = Rng(1);
    let mut failed = 0;
    for n in 0..300 {
        let scene = Scene::random(&mut rng);
        let mut gb = boot(scene.rom(&[0x18, 0xFE])); // JR self
        for _ in 0..24 {
            gb.run_frame(true);
        }
        let wrong: Vec<_> = (0..144 * 160)
            .map(|i| (i % 160, i / 160))
            .filter(|&(x, y)| gb.frame().colour(x, y) != scene.pixel(x, y))
            .collect();
        if !wrong.is_empty() {
            failed += 1;
            if failed < 4 {
                eprintln!("scene {n}: {} pixels differ, first {:?}; lcdc {:02x} scx {} scy {} wx {} wy {}",
                          wrong.len(), wrong[0], scene.lcdc, scene.scx, scene.scy, scene.wx, scene.wy);
            }
        }
    }
    failed
}

/// The picture must not depend on whether the caller swaps buffers. The program
/// scrolls, rewrites a colour and switches the LCD off and on at all moments, so
/// frames are drawn in part, twice over or not at all.
fn two_buffers() -> u32 {
    let mut rng = Rng(2);
    let (mut failed, mut partial, mut empty) = (0, 0, 0);
    for n in 0..40u8 {
        let scene = Scene::random(&mut rng);
        let period = 20 + n;
        let tail = [
            0xF0, 0x43, 0x3C, 0xE0, 0x43, // SCX += 1
            0xE0, 0x69, // write it to the palette too
            0x0E, period, // LD C,period
            0x06, 0x00, 0x05, 0x20, 0xFD, // LD B,0; DEC B; JR NZ
            0x0D, 0x20, 0xF8, // DEC C; JR NZ, to LD B
            0xF0, 0x40, 0xEE, 0x80, 0xE0, 0x40, // LCDC ^= 0x80
            0x18, 0xE7, // JR to the start
        ];
        let rom = scene.rom(&tail);
        let (mut one, mut two) = (boot(rom.clone()), boot(rom));
        let mut shown = Frame::new(new_palettes());
        for f in 0..600 {
            one.run_frame(true);
            two.run_frame(true);
            let before: Vec<u8> = shown.pixels.clone();
            if two.finish_frame(&shown) {
                two.swap_frame(&mut shown);
                partial += (before[143 * 160..] == shown.pixels[143 * 160..]) as u32;
            } else {
                empty += 1;
            }
            if (0..144 * 160).any(|i| {
                one.frame().colour(i % 160, i / 160) != shown.colour(i % 160, i / 160)
            }) {
                eprintln!("program {n}: frame {f} depends on the number of buffers");
                failed += 1;
                break;
            }
        }
    }
    // Without these the program is not testing what it is for.
    if partial == 0 || empty == 0 {
        eprintln!("only whole frames were drawn");
        failed += 1;
    }
    failed
}

/// A frame is handed to the sender by address just before the swap, and read
/// while the next one is drawn. The addresses must go on giving that picture.
fn sent_frame() -> u32 {
    use std::ptr::read_volatile;
    let mut rng = Rng(3);
    let (mut failed, mut several) = (0, 0);
    for n in 0..40u8 {
        let scene = Scene::random(&mut rng);
        let tail = [
            0xF0, 0x43, 0x3C, 0xE0, 0x43, // SCX += 1
            0xE0, 0x69, // write it to the palette too
            0x0E, 20 + n, // LD C,period
            0x06, 0x00, 0x05, 0x20, 0xFD, // LD B,0; DEC B; JR NZ
            0x0D, 0x20, 0xF8, // DEC C; JR NZ, to LD B
            0x18, 0xED, // JR to the start
        ];
        let mut gb = boot(scene.rom(&tail));
        let mut shown = Frame::new(new_palettes());
        for f in 0..200 {
            gb.run_frame(true);
            if !gb.finish_frame(&shown) {
                continue;
            }
            let sent = gb.frame();
            let want: Vec<u16> = (0..144 * 160).map(|i| sent.colour(i % 160, i / 160)).collect();
            several += (sent.row_palette.iter().any(|&r| r != sent.row_palette[0])) as u32;
            let (pixels, rows, palettes) =
                (sent.pixels.as_ptr(), sent.row_palette.as_ptr(), sent.palettes.as_ptr());
            let differs = || {
                (0..144 * 160).any(|i| unsafe {
                    let row = read_volatile(rows.add(i / 160)) as usize;
                    let colour = read_volatile(pixels.add(i)) as usize;
                    want[i] != read_volatile(palettes.add(row).cast::<u16>().add(colour))
                })
            };
            gb.swap_frame(&mut shown);
            let at_once = differs();
            gb.run_frame(true);
            if at_once || differs() {
                eprintln!("program {n}: frame {f} changed while it was being sent");
                failed += 1;
                break;
            }
            if gb.finish_frame(&shown) {
                gb.swap_frame(&mut shown);
            }
        }
    }
    // Frames with one palette pass whatever the row table holds.
    if several == 0 {
        eprintln!("no frame used more than one palette");
        failed += 1;
    }
    failed
}

/// Runs `code` from 0x150 on a cartridge of type `kind` with `banks` ROM banks
/// and the header's RAM size `ram`. Each bank's number is at its start + 0x3FF0,
/// and the code is in all of them, as some mappers can move the low one.
fn cartridge(kind: u8, banks: usize, ram: u8, code: &[u8]) -> Vec<u8> {
    let mut rom = vec![0u8; banks * 0x4000];
    rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]);
    rom[0x147] = kind;
    rom[0x148] = (banks / 2).trailing_zeros() as u8;
    rom[0x149] = ram;
    rom[0x150..0x150 + code.len()].copy_from_slice(code);
    let first = rom[..0x4000].to_vec();
    for (n, bank) in rom.chunks_mut(0x4000).enumerate() {
        bank.copy_from_slice(&first);
        bank[0x3FF0] = n as u8;
    }
    rom
}

/// Writes (address, value) pairs.
fn pokes(writes: &[(u16, u8)]) -> Vec<u8> {
    writes.iter().flat_map(|&(a, v)| [0x3E, v, 0xEA, a as u8, (a >> 8) as u8]).collect()
}

/// Reads each address and keeps the values in work RAM, which is then shown by
/// copying it to save RAM bank 0.
fn mappers() -> u32 {
    let mut failed = 0;
    let mut case = |name: &str, kind: u8, banks: usize, ram: u8, writes: &[(u16, u8)],
                    reads: &[u16], back: &[(u16, u8)], want: &[u8]| {
        let mut code = pokes(writes);
        for (i, a) in reads.iter().enumerate() {
            code.extend([0xFA, *a as u8, (a >> 8) as u8, 0xEA, i as u8, 0xC0]);
        }
        code.extend(pokes(back));
        for i in 0..reads.len() as u8 {
            code.extend([0xFA, i, 0xC0, 0xEA, 0x40 + i, 0xA0]);
        }
        code.extend([0x18, 0xFE]);
        let mut gb = boot(cartridge(kind, banks, ram, &code));
        for _ in 0..3 {
            gb.run_frame(false);
        }
        let got: Vec<u8> = gb.sram()[0x40..0x40 + want.len()].to_vec();
        if got != want {
            eprintln!("{name}: read {got:02x?}, want {want:02x?}");
            failed += 1;
        }
    };
    let (low, high) = (0x3FF0, 0x7FF0);
    // MBC1, 2 MiB: both bank registers make the bank in mode 0, and in mode 1
    // the upper one also moves the low area.
    case("MBC1 mode 0", 3, 128, 2, &[(0x0000, 0x0A), (0x2000, 0x05), (0x4000, 2)],
         &[low, high], &[], &[0x00, 0x45]);
    case("MBC1 mode 1 set last", 3, 128, 2,
         &[(0x0000, 0x0A), (0x2000, 0x05), (0x4000, 2), (0x6000, 1)],
         &[low, high], &[(0x6000, 0)], &[0x40, 0x45]);
    case("MBC1 mode 1 set first", 3, 128, 2,
         &[(0x0000, 0x0A), (0x6000, 1), (0x2000, 0x05), (0x4000, 3)],
         &[low, high], &[(0x6000, 0)], &[0x60, 0x65]);
    // RAM banks, and one bank's worth of RAM seen through every bank number.
    case("MBC1 32 KiB RAM", 3, 8, 3,
         &[(0x0000, 0x0A), (0xA000, 0x11), (0x6000, 1), (0x4000, 3), (0xA000, 0x44)],
         &[0xA000], &[(0x4000, 0)], &[0x44]);
    case("MBC1 8 KiB RAM", 3, 8, 2,
         &[(0x0000, 0x0A), (0xA000, 0x11), (0x6000, 1), (0x4000, 3)],
         &[0xA000], &[], &[0x11]);
    // MBC2: address line 8 picks the register, bank 0 reads as 1, and the RAM is
    // 512 four-bit cells that repeat.
    case("MBC2 ROM", 6, 16, 0, &[(0x0000, 0x0A), (0x2000, 0x00), (0x2100, 0x0B), (0x3E00, 0x0A)],
         &[high], &[], &[0x0B]);
    case("MBC2 bank 0", 6, 16, 0, &[(0x0000, 0x0A), (0x2100, 0x00)], &[high], &[], &[0x01]);
    case("MBC2 RAM", 6, 16, 0, &[(0x0000, 0x0A), (0xA012, 0x35)],
         &[0xA012, 0xBE12], &[], &[0xF5, 0xF5]);
    failed
}

/// A game that hides the window on lines 40 to 79. It must carry on at its own
/// next row, and moving WY once it has started must not matter.
fn window_rows() -> u32 {
    let mut scene = Scene::random(&mut Rng(9));
    scene.lcdc = 0xB1; // LCD, window and background on, sprites off
    (scene.wy, scene.wx) = (8, 7);
    let wait = |line: u8| [0xF0, 0x44, 0xFE, line, 0x20, 0xFA]; // until LY is line
    let mut tail = vec![];
    for (line, lcdc, wy) in [(40u8, 0x91u8, 8u8), (80, 0xB1, 200), (145, 0xB1, 8)] {
        tail.extend(wait(line));
        tail.extend([0x3E, lcdc, 0xE0, 0x40, 0x3E, wy, 0xE0, 0x4A]);
    }
    tail.extend([0x18, 0u8.wrapping_sub(tail.len() as u8 + 2)]);
    let mut gb = boot(scene.rom(&tail));
    for _ in 0..30 {
        gb.run_frame(true);
    }
    let mut failed = 0;
    for y in [8usize, 39, 60, 81, 100, 143] {
        // The same picture row from a window that was never hidden.
        let mut still = Scene { vram: scene.vram.clone(), oam: scene.oam.clone(),
                                palettes: scene.palettes.clone(), ..scene };
        let row = match y {
            41..=79 => { still.lcdc = 0x91; y }
            0..=40 => y,
            _ => { still.wy = 0; y - 48 }
        };
        // A line drawn just as the registers change may belong to either side.
        let want: Vec<u16> = (0..160).map(|x| still.pixel(x, row)).collect();
        let got = |y: usize| -> Vec<u16> { (0..160).map(|x| gb.frame().colour(x, y)).collect() };
        if got(y) != want && !(y > 80 && (got(y - 1) == want || got(y + 1) == want)) {
            eprintln!("window row on line {y} is wrong");
            failed += 1;
        }
    }
    failed
}

/// With the LCD off the picture turns white once, and the first frame after it
/// comes back on is not shown.
fn lcd_off() -> u32 {
    let mut scene = Scene::random(&mut Rng(4));
    scene.lcdc = 0x91;
    let spin = |n: u8| [0x0E, n, 0x06, 0x00, 0x05, 0x20, 0xFD, 0x0D, 0x20, 0xF8];
    let mut tail = vec![];
    for lcdc in [0x91, 0x11] {
        tail.extend([0x3E, lcdc, 0xE0, 0x40]);
        tail.extend(spin(200));
    }
    tail.extend([0x18, 0u8.wrapping_sub(tail.len() as u8 + 2)]);
    let mut gb = boot(scene.rom(&tail));
    let mut shown = Frame::new(new_palettes());
    let (mut white, mut whole, mut other) = (0, 0, 0);
    for f in 0..200 {
        gb.run_frame(true);
        if !gb.finish_frame(&shown) {
            continue;
        }
        gb.swap_frame(&mut shown);
        let all = |want: &dyn Fn(usize, usize) -> u16| {
            (0..144 * 160).all(|i| shown.colour(i % 160, i / 160) == want(i % 160, i / 160))
        };
        if all(&|_, _| 0xFFDF) {
            white += 1;
        } else if all(&|x, y| scene.pixel(x, y)) {
            whole += 1;
        } else if f > 20 {
            other += 1;
        }
    }
    if white < 3 || white > 20 || whole < 20 || other != 0 {
        eprintln!("LCD off: {white} white, {whole} whole and {other} other frames");
        return 1;
    }
    0
}

/// HALT with an interrupt already waiting does not wait for another one.
fn halt_pending() -> u32 {
    let mut failed = 0;
    let ready = [0x3E, 0x04, 0xE0, 0xFF, 0xE0, 0x0F]; // IE = IF = timer
    let keep = [0x3E, 0x0A, 0xEA, 0x00, 0x00, 0x78, 0xEA, 0x00, 0xA0, 0x18, 0xFE]; // B to RAM
    // With IME off it goes on. (Hardware also reads the next byte twice, which
    // the core leaves out, so a NOP follows.)
    let mut off = vec![0xF3, 0x06, 0x00];
    off.extend(ready);
    off.extend([0x76, 0x00, 0x04]);
    off.extend(keep);
    // After EI the interrupt is taken, and returns to HALT, which is at 0x15A.
    let mut on = vec![0xF3, 0x06, 0x00];
    on.extend(ready);
    on.extend([0xFB, 0x76, 0xF3]);
    on.extend(keep);
    let mut on = cartridge(3, 2, 2, &on);
    // POP HL; PUSH HL; LD B,L; then IF = timer, so that this HALT ends; RET
    on[0x50..0x58].copy_from_slice(&[0xE1, 0xE5, 0x45, 0x3E, 0x04, 0xE0, 0x0F, 0xC9]);
    for (name, rom, want) in [("IME off", cartridge(3, 2, 2, &off), 1u8), ("after EI", on, 0x5A)] {
        let mut gb = boot(rom);
        for _ in 0..4 {
            gb.run_frame(false);
        }
        if gb.sram()[0] != want {
            eprintln!("HALT {name}: {:02x}, want {want:02x}", gb.sram()[0]);
            failed += 1;
        }
    }
    failed
}

/// Builds a cartridge whose only code is `writes`, then a jump to itself.
fn audio_rom(writes: &[(u8, u8)]) -> Vec<u8> {
    let mut code = Vec::new();
    for &(reg, v) in writes {
        code.extend([0x3E, v, 0xE0, reg]);
    }
    code.extend([0x18, 0xFE]);
    let mut rom = vec![0u8; 0x8000];
    rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]);
    rom[0x143] = 0x80;
    rom[0x150..0x150 + code.len()].copy_from_slice(&code);
    rom
}

fn audio_case(writes: &[(u8, u8)], frames: u32) -> Box<Gnuboy> {
    let mut gb = boot(audio_rom(writes));
    gb.set_audio_output(true);
    for _ in 0..frames {
        gb.run_frame(false);
    }
    gb
}

/// Checks the mixed PCM against values computed from the documented channel
/// rules, and the sample count against the Game Boy frame clock.
fn audio() -> u32 {
    let mut failed = 0;
    let mut fail = |msg: &str| {
        eprintln!("audio: {msg}");
        failed += 1;
    };

    // Silence by default, with one Game Boy frame's worth of samples.
    let gb = audio_case(&[], 2);
    let s = gb.audio_samples();
    let frames = s.len() / 2;
    if !(1_350..=1_550).contains(&frames) {
        fail(&format!("two frames produced {frames} samples"));
    }
    if s.iter().any(|&v| v != 0) {
        fail("silent frame produced non-zero samples");
    }

    // Square 1, duty 2, full volume, both channels.
    let square = [(0x24, 0x77), (0x25, 0x11), (0x11, 0x80), (0x12, 0xF0), (0x13, 0x00), (0x14, 0x80)];
    let gb = audio_case(&square, 2);
    let s = gb.audio_samples();
    let first = s.chunks(2).position(|c| c[0] != 0 || c[1] != 0);
    match first {
        None => fail("square tone missing"),
        Some(i) => {
            if i + 100 > s.len() / 2 {
                fail("square tone too short");
            } else {
                for j in i..i + 100 {
                    if s[2 * j] != 6720 || s[2 * j + 1] != 6720 {
                        fail(&format!("square sample {j}: {} {}", s[2 * j], s[2 * j + 1]));
                        break;
                    }
                }
            }
            // Duty 2 is four high steps then four low: the first high run ends
            // about 170 samples after the trigger.
            let low = (i..s.len() / 2).find(|&j| s[2 * j] == 0 && s[2 * j + 1] == 0);
            match low {
                Some(j) if (320..=360).contains(&(j - i)) => {}
                Some(j) => fail(&format!("duty high run is {} samples", j - i)),
                None => fail("duty low half missing"),
            }
        }
    }

    // Left-only routing and two master-volume settings.
    let pan = [(0x24, 0x07), (0x25, 0x10), (0x11, 0x80), (0x12, 0xF0), (0x13, 0x00), (0x14, 0x80)];
    let gb = audio_case(&pan, 2);
    let s = gb.audio_samples();
    match s.chunks(2).find(|c| c[0] != 0 || c[1] != 0) {
        Some(c) if c[0] == 6720 && c[1] == 0 => {}
        Some(c) => fail(&format!("pan/volume got {:?}, want [6720, 0]", c)),
        None => fail("panned square missing"),
    }
    let quiet = [(0x24, 0x01), (0x25, 0x10), (0x11, 0x80), (0x12, 0xF0), (0x13, 0x00), (0x14, 0x80)];
    let gb = audio_case(&quiet, 2);
    let s = gb.audio_samples();
    match s.chunks(2).find(|c| c[0] != 0 || c[1] != 0) {
        Some(c) if c[0] == 960 && c[1] == 0 => {}
        Some(c) => fail(&format!("quiet square got {:?}, want [960, 0]", c)),
        None => fail("quiet square missing"),
    }

    // Noise channel produces its two levels only.
    let noise = [(0x24, 0x77), (0x25, 0x88), (0x21, 0xF0), (0x22, 0x00), (0x23, 0x80)];
    let gb = audio_case(&noise, 2);
    let s = gb.audio_samples();
    let mut saw_noise = false;
    for c in s.chunks(2) {
        if c[0] == c[1] && (c[0] == 0 || c[0] == 5040) {
            saw_noise |= c[0] != 0;
        } else {
            fail(&format!("noise sample {:?}", c));
            break;
        }
    }
    if !saw_noise {
        fail("noise channel stayed silent");
    }

    // The long-run rate matches 44100 Hz times the frame clock (16.742 ms).
    let gb = audio_case(&[], 60);
    let n = gb.audio_samples().len() / 2;
    if !(44_100..=44_500).contains(&n) {
        fail(&format!("60 frames produced {n} stereo samples"));
    }
    failed
}

/// APU register behaviour as a program observes it: read-back masks,
/// power-off clearing and ignored writes, length-counter trigger and clocking,
/// and the sweep overflow check performed on trigger.
fn sound_regs() -> u32 {
    let mut failed = 0u32;
    let mut fail = |msg: &str| {
        eprintln!("sound_regs: {msg}");
        failed += 1;
    };
    let make_rom = |code: &[u8]| -> Vec<u8> {
        let mut rom = vec![0u8; 0x8000];
        rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]);
        rom[0x147] = 0x03; // MBC1, RAM, battery
        rom[0x149] = 0x02; // 8 KiB
        rom[0x150..0x150 + code.len()].copy_from_slice(code);
        rom
    };
    let mut wr = |c: &mut Vec<u8>, reg: u8, v: u8| {
        c.extend([0x3E, v, 0xE0, reg]); // LD A,v; LDH (reg),A
    };
    let rd_store = |c: &mut Vec<u8>, reg: u8, addr: u16| {
        c.extend([0xF0, reg, 0xEA, addr as u8, (addr >> 8) as u8]); // LDH A,(reg); LD (addr),A
    };

    // Read-back masks after writing 0 to every APU register: the fixed bits
    // are those that read as 1.
    let mut code = vec![0x3E, 0x0A, 0xEA, 0x00, 0x00]; // enable RAM
    wr(&mut code, 0x26, 0x80); // APU on
    for reg in 0x10..=0x25u8 {
        wr(&mut code, reg, 0x00);
    }
    for (i, reg) in (0x10..=0x25u8).enumerate() {
        rd_store(&mut code, reg, 0xA000 + i as u16);
    }
    code.extend([0x18, 0xFE]);
    let mut gb = boot(make_rom(&code));
    for _ in 0..4 {
        gb.run_frame(false);
    }
    let masks: [u8; 22] = [
        0x80, 0x3F, 0x00, 0xFF, 0xBF, // NR10-NR14
        0xFF, 0x3F, 0x00, 0xFF, 0xBF, // NR20-NR24
        0x7F, 0xFF, 0x9F, 0xFF, 0xBF, // NR30-NR34
        0xFF, 0xFF, 0x00, 0x00, 0xBF, // NR40-NR44
        0x00, 0x00, // NR50-NR51
    ];
    for (i, &want) in masks.iter().enumerate() {
        let got = gb.sram()[i];
        if got != want {
            fail(&format!("readback {:#04x} = {got:#04x}, want {want:#04x}", 0x10 + i));
        }
    }

    // Powering off clears the registers, writes while off are ignored, and
    // NR52 still reports its fixed bits.
    let mut code = vec![0x3E, 0x0A, 0xEA, 0x00, 0x00];
    wr(&mut code, 0x26, 0x80);
    wr(&mut code, 0x11, 0x80);
    wr(&mut code, 0x26, 0x00);
    wr(&mut code, 0x11, 0x80); // ignored
    rd_store(&mut code, 0x10, 0xA000);
    rd_store(&mut code, 0x11, 0xA001);
    rd_store(&mut code, 0x26, 0xA002);
    code.extend([0x18, 0xFE]);
    let mut gb = boot(make_rom(&code));
    for _ in 0..4 {
        gb.run_frame(false);
    }
    let want = [0x80u8, 0x3F, 0x70];
    for (i, &w) in want.iter().enumerate() {
        if gb.sram()[i] != w {
            fail(&format!("power-off read {i} = {:#04x}, want {w:#04x}", gb.sram()[i]));
        }
    }

    // Trigger channel 2 with length 1 and length enable: the channel is
    // reported on immediately, and length clocks turn it off within a frame
    // or so (the trigger may apply the extra length clock, leaving up to 63).
    let mut code = vec![0x3E, 0x0A, 0xEA, 0x00, 0x00];
    wr(&mut code, 0x26, 0x80);
    wr(&mut code, 0x16, 0x3F); // length = 1
    wr(&mut code, 0x17, 0xF0); // DAC on
    wr(&mut code, 0x19, 0xC0); // trigger + length enable
    rd_store(&mut code, 0x26, 0xA000);
    // Keep sampling NR52 into A001.
    let loop_addr = 0x150 + code.len() as u16;
    code.extend([0xF0, 0x26, 0xEA, 0x01, 0xA0, 0xC3, loop_addr as u8, (loop_addr >> 8) as u8]);
    let mut gb = boot(make_rom(&code));
    for _ in 0..12 {
        gb.run_frame(false);
    }
    if gb.sram()[0] & 0x02 == 0 {
        fail(&format!("channel 2 not on after trigger: NR52 {:#04x}", gb.sram()[0]));
    }
    if gb.sram()[1] & 0x02 != 0 {
        fail(&format!("length counter did not expire: NR52 {:#04x}", gb.sram()[1]));
    }

    // Sweep overflow on trigger: shift 1 at frequency 0x7FF gives more than
    // 0x7FF, so channel 1 never turns on.
    let mut code = vec![0x3E, 0x0A, 0xEA, 0x00, 0x00];
    wr(&mut code, 0x26, 0x80);
    wr(&mut code, 0x10, 0x01);
    wr(&mut code, 0x11, 0x80);
    wr(&mut code, 0x12, 0x08);
    wr(&mut code, 0x13, 0xFF);
    wr(&mut code, 0x14, 0xC7);
    rd_store(&mut code, 0x26, 0xA000);
    code.extend([0x18, 0xFE]);
    let mut gb = boot(make_rom(&code));
    for _ in 0..4 {
        gb.run_frame(false);
    }
    if gb.sram()[0] & 0x01 != 0 {
        fail(&format!("sweep overflow left channel 1 on: NR52 {:#04x}", gb.sram()[0]));
    }

    failed
}

/// Timer timing as a program observes it: TIMA counts CPU machine cycles at
/// the selected rate, the overflow sets IF and reloads TMA, and double speed
/// clocks the timer twice as fast in wall time (same count per instruction).
fn timing() -> u32 {
    let mut failed = 0u32;
    let mut fail = |msg: &str| {
        eprintln!("timing: {msg}");
        failed += 1;
    };
    let make_rom = |code: &[u8]| -> Vec<u8> {
        let mut rom = vec![0u8; 0x8000];
        rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]);
        rom[0x143] = 0x80; // CGB so the speed switch works
        rom[0x147] = 0x03; // MBC1, RAM, battery
        rom[0x149] = 0x02; // 8 KiB
        rom[0x150..0x150 + code.len()].copy_from_slice(code);
        rom
    };
    let ldh = |c: &mut Vec<u8>, reg: u8, v: u8| {
        c.extend([0x3E, v, 0xE0, reg]);
    };
    let mut prog = Vec::new();
    prog.extend([0x3E, 0x0A, 0xEA, 0x00, 0x00]); // enable RAM
    ldh(&mut prog, 0x07, 0x00); // TAC off
    ldh(&mut prog, 0x05, 0xF0); // TIMA = 0xF0
    prog.extend([0xAF, 0xE0, 0x04]); // DIV = 0, resets the timer counter
    ldh(&mut prog, 0x07, 0x05); // TAC = 0b101: enable, 262144 Hz
    prog.extend(vec![0x00; 13]); // 13 NOPs
    prog.extend([0xF0, 0x05]); // LDH A,(TIMA)
    prog.extend([0xEA, 0x00, 0xA0]); // LD (0xA000),A
    prog.extend([0xAF, 0xE0, 0x07]); // stop the timer
    prog.extend([0x18, 0xFE]);
    let mut gb = boot(make_rom(&prog));
    for _ in 0..4 {
        gb.run_frame(false);
    }
    if gb.sram()[0] != 0xF4 {
        fail(&format!("TIMA after 13 NOPs (16 cycles) = {:#04x}, want 0xf4", gb.sram()[0]));
    }

    // Overflow: reload from TMA and set IF bit 2.
    let mut prog = Vec::new();
    prog.extend([0x3E, 0x0A, 0xEA, 0x00, 0x00]);
    ldh(&mut prog, 0x07, 0x00);
    ldh(&mut prog, 0x0F, 0x00); // IF = 0
    ldh(&mut prog, 0x05, 0xFE); // TIMA = 0xFE
    ldh(&mut prog, 0x06, 0x10); // TMA = 0x10
    prog.extend([0xAF, 0xE0, 0x04]); // DIV = 0
    ldh(&mut prog, 0x07, 0x05);
    prog.extend(vec![0x00; 20]); // 23 cycles: 5 increments
    prog.extend([0xF0, 0x0F, 0xEA, 0x00, 0xA0]); // read IF -> 0xA000
    prog.extend([0xF0, 0x05, 0xEA, 0x01, 0xA0]); // read TIMA -> 0xA001
    prog.extend([0xAF, 0xE0, 0x07]);
    prog.extend([0x18, 0xFE]);
    let mut gb = boot(make_rom(&prog));
    for _ in 0..4 {
        gb.run_frame(false);
    }
    if gb.sram()[0] & 0x04 == 0 {
        fail(&format!("timer overflow did not set IF: {:#04x}", gb.sram()[0]));
    }
    // The TIMA read comes 7 more cycles after the IF read: 7 increments in
    // all, two of them the overflow, so 0x10 + 5 = 0x15.
    if gb.sram()[1] != 0x15 {
        fail(&format!("TIMA after reload + 5 = {:#04x}, want 0x15", gb.sram()[1]));
    }

    // Double speed: the same instruction sequence counts the same timer
    // increments (the timer is clocked from the CPU clock).
    let mut prog = Vec::new();
    prog.extend([0x3E, 0x0A, 0xEA, 0x00, 0x00]);
    // Switch to double speed: KEY1 = 1, STOP, NOP.
    prog.extend([0xF0, 0x4D]); // LDH A,(KEY1)
    prog.extend([0xE6, 0x01]); // AND 1
    prog.extend([0x3E, 0x01, 0xE0, 0x4D]); // KEY1 = 1
    prog.extend([0x10, 0x00]); // STOP
    ldh(&mut prog, 0x07, 0x00);
    ldh(&mut prog, 0x05, 0xF0);
    prog.extend([0xAF, 0xE0, 0x04]);
    ldh(&mut prog, 0x07, 0x05);
    prog.extend(vec![0x00; 13]);
    prog.extend([0xF0, 0x05]);
    prog.extend([0xEA, 0x00, 0xA0]);
    prog.extend([0xAF, 0xE0, 0x07]);
    prog.extend([0x18, 0xFE]);
    let mut gb = boot(make_rom(&prog));
    for _ in 0..4 {
        gb.run_frame(false);
    }
    if gb.sram()[0] != 0xF4 {
        fail(&format!("double-speed TIMA = {:#04x}, want 0xf4", gb.sram()[0]));
    }

    failed
}

/// Battery-backed save RAM: a cartridge declaring a battery exposes its RAM,
/// a game write marks it dirty, `load_sram` replaces it (padding with 0xFF)
/// and clears the dirty flag, and the game reads back what was loaded.
fn battery_sram() -> u32 {
    let mut failed = 0;
    let make_rom = |code: &[u8], cart: u8| -> Vec<u8> {
        let mut rom = vec![0u8; 0x8000];
        rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]);
        rom[0x147] = cart;
        rom[0x149] = 0x02; // 8 KiB
        rom[0x150..0x150 + code.len()].copy_from_slice(code);
        rom
    };
    // Enable RAM, write 0x5A to 0xA000, loop.
    let write_code = [
        0x3E, 0x0A, 0xEA, 0x00, 0x00, // LD A,0x0A; LD (0x0000),A
        0x3E, 0x5A, 0xEA, 0x00, 0xA0, // LD A,0x5A; LD (0xA000),A
        0x18, 0xFE, // JR self
    ];
    let mut gb = boot(make_rom(&write_code, 0x03)); // MBC1, RAM, battery
    if !gb.has_battery() {
        eprintln!("battery cart reported has_battery=false");
        failed += 1;
    }
    if gb.sram().len() != 0x2000 {
        eprintln!("sram len {} != 0x2000", gb.sram().len());
        failed += 1;
    }
    if gb.sram_dirty() {
        eprintln!("fresh reset reported dirty sram");
        failed += 1;
    }
    for _ in 0..4 {
        gb.run_frame(false);
    }
    if gb.sram()[0] != 0x5A {
        eprintln!("sram[0] {:02x} != 5a after game write", gb.sram()[0]);
        failed += 1;
    }
    if !gb.sram_dirty() {
        eprintln!("game write did not mark sram dirty");
        failed += 1;
    }

    // Disable RAM: the same write must not reach SRAM.
    let disabled = [
        0x3E, 0x00, 0xEA, 0x00, 0x00, // LD A,0; LD (0x0000),A
        0x3E, 0x5A, 0xEA, 0x00, 0xA0,
        0x18, 0xFE,
    ];
    let mut gb2 = boot(make_rom(&disabled, 0x03));
    for _ in 0..4 {
        gb2.run_frame(false);
    }
    if gb2.sram()[0] != 0xFF || gb2.sram_dirty() {
        eprintln!("write with RAM disabled reached sram");
        failed += 1;
    }

    // Copy 0xA000 to 0xA001, loop.
    let copy_code = [
        0x3E, 0x0A, 0xEA, 0x00, 0x00, // LD A,0x0A; LD (0x0000),A
        0xFA, 0x00, 0xA0, // LD A,(0xA000)
        0xEA, 0x01, 0xA0, // LD (0xA001),A
        0x18, 0xFE,
    ];
    let rom = make_rom(&copy_code, 0x03);
    let mut pattern = vec![0u8; 0x2000];
    for (i, b) in pattern.iter_mut().enumerate() {
        *b = (i as u8).wrapping_mul(7).wrapping_add(3);
    }
    let mut gb3 = boot(rom.clone());
    gb3.load_sram(&pattern);
    if gb3.sram_dirty() {
        eprintln!("load_sram did not clear dirty flag");
        failed += 1;
    }
    if gb3.sram() != &pattern[..] {
        eprintln!("load_sram did not copy the pattern");
        failed += 1;
    }
    for _ in 0..4 {
        gb3.run_frame(false);
    }
    if gb3.sram()[1] != pattern[0] {
        eprintln!("game read {:02x} from 0xA000, want {:02x}", gb3.sram()[1], pattern[0]);
        failed += 1;
    }
    if !gb3.sram_dirty() {
        eprintln!("write after load did not mark dirty");
        failed += 1;
    }

    // Short data keeps its bytes and pads the rest with 0xFF.
    let mut gb4 = boot(rom.clone());
    gb4.load_sram(&[0x11, 0x22]);
    if gb4.sram()[0] != 0x11 || gb4.sram()[1] != 0x22
        || gb4.sram()[2] != 0xFF || gb4.sram()[0x1FFF] != 0xFF
    {
        eprintln!("load_sram padding wrong: {:02x} {:02x} {:02x} {:02x}",
                  gb4.sram()[0], gb4.sram()[1], gb4.sram()[2], gb4.sram()[0x1FFF]);
        failed += 1;
    }

    // A cartridge without a battery says so.
    let gb5 = boot(make_rom(&copy_code, 0x01)); // MBC1, no RAM
    if gb5.has_battery() {
        eprintln!("cart 0x01 reported has_battery=true");
        failed += 1;
    }
    failed
}

fn rtc() -> u32 {
    let mut failed = 0;

    // Elapsed-time arithmetic: halt stops the clock and 512 days wraps with carry.
    let mut st = RtcState {
        seconds: 59,
        minutes: 59,
        hours: 23,
        days: 511,
        halted: false,
        carry: false,
    };
    st.advance(1);
    if st.seconds != 0 || st.minutes != 0 || st.hours != 0 || st.days != 0 || !st.carry {
        eprintln!("rtc advance across 512 days: {st:?}");
        failed += 1;
    }
    let mut halted = RtcState {
        seconds: 10,
        minutes: 20,
        hours: 3,
        days: 5,
        halted: true,
        carry: false,
    };
    halted.advance(86_400);
    if halted.seconds != 10 || halted.minutes != 20 || halted.hours != 3 || halted.days != 5 {
        eprintln!("halted rtc advanced: {halted:?}");
        failed += 1;
    }
    let mut stepped = RtcState {
        seconds: 10,
        minutes: 20,
        hours: 3,
        days: 5,
        halted: false,
        carry: false,
    };
    stepped.advance(3_661);
    if stepped.seconds != 11 || stepped.minutes != 21 || stepped.hours != 4 || stepped.days != 5 {
        eprintln!("rtc advance 3661s: {stepped:?}");
        failed += 1;
    }

    // MBC3 RTC cartridge: the program writes the five RTC registers, latches
    // them, and copies the latched values into save RAM.
    let mut code = Vec::new();
    let mut ld_a = |code: &mut Vec<u8>, n: u8| {
        code.push(0x3E);
        code.push(n);
    };
    let mut ld_nn_a = |code: &mut Vec<u8>, a: u16| {
        code.push(0xEA);
        code.push(a as u8);
        code.push((a >> 8) as u8);
    };
    let ld_a_nn = |code: &mut Vec<u8>, a: u16| {
        code.push(0xFA);
        code.push(a as u8);
        code.push((a >> 8) as u8);
    };
    ld_a(&mut code, 0x0A);
    ld_nn_a(&mut code, 0x0000); // enable RAM and RTC
    for (reg, val) in [(0x08u8, 0x2Au8), (0x09, 0x11), (0x0A, 0x05), (0x0B, 0x34), (0x0C, 0x41)] {
        ld_a(&mut code, reg);
        ld_nn_a(&mut code, 0x4000);
        ld_a(&mut code, val);
        ld_nn_a(&mut code, 0xA000);
    }
    ld_a(&mut code, 0x00);
    ld_nn_a(&mut code, 0x6000);
    ld_a(&mut code, 0x01);
    ld_nn_a(&mut code, 0x6000); // 0 -> 1 latches the clock
    for (i, reg) in [0x08u8, 0x09, 0x0A, 0x0B, 0x0C].iter().enumerate() {
        ld_a(&mut code, *reg);
        ld_nn_a(&mut code, 0x4000);
        ld_a_nn(&mut code, 0xA000);
        ld_nn_a(&mut code, 0xC000 + i as u16); // stash while RTC is selected
    }
    ld_a(&mut code, 0x00);
    ld_nn_a(&mut code, 0x4000); // back to save RAM bank 0
    for i in 0..5u16 {
        ld_a_nn(&mut code, 0xC000 + i);
        ld_nn_a(&mut code, 0xA010 + i);
    }
    code.extend([0x18, 0xFE]); // JR self

    let mut rom = vec![0u8; 0x8000];
    rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]);
    rom[0x147] = 0x10; // MBC3 + timer + RAM + battery
    rom[0x149] = 0x03; // 32 KiB of RAM
    rom[0x150..0x150 + code.len()].copy_from_slice(&code);

    let mut gb = boot(rom);
    if !gb.has_rtc() || !gb.has_battery() {
        eprintln!("cart 0x10: has_rtc={} has_battery={}", gb.has_rtc(), gb.has_battery());
        failed += 1;
    }
    if gb.rtc_dirty() {
        eprintln!("fresh MBC3 RTC reported dirty");
        failed += 1;
    }
    for _ in 0..4 {
        gb.run_frame(false);
    }
    let st = gb.rtc_state();
    if st.seconds != 42 || st.minutes != 17 || st.hours != 5 || st.days != 0x134
        || !st.halted || st.carry
    {
        eprintln!("rtc write state wrong: {st:?}");
        failed += 1;
    }
    if !gb.rtc_dirty() {
        eprintln!("game RTC write did not mark dirty");
        failed += 1;
    }
    let want = [42u8, 17, 5, 0x34, 0x41];
    if gb.sram()[0x10..0x15] != want {
        eprintln!("latched RTC readback {:02x?} != {:02x?}", &gb.sram()[0x10..0x15], &want);
        failed += 1;
    }
    gb.clear_rtc_dirty();
    if gb.rtc_dirty() {
        eprintln!("clear_rtc_dirty left dirty set");
        failed += 1;
    }
    gb.set_rtc_state(RtcState {
        seconds: 1,
        minutes: 2,
        hours: 3,
        days: 4,
        halted: false,
        carry: false,
    });
    if gb.rtc_dirty() {
        eprintln!("set_rtc_state marked dirty");
        failed += 1;
    }

    // The core's own tick advances the same registers and wraps 511 -> 0.
    gb.set_rtc_state(RtcState {
        seconds: 59,
        minutes: 59,
        hours: 23,
        days: 511,
        halted: false,
        carry: false,
    });
    for _ in 0..61 {
        gb.run_frame(false);
    }
    let st = gb.rtc_state();
    if st.seconds != 0 || st.minutes != 0 || st.hours != 0 || st.days != 0 || !st.carry {
        eprintln!("rtc tick wrap wrong: {st:?}");
        failed += 1;
    }

    // A halted clock stands still across frames.
    gb.set_rtc_state(RtcState {
        seconds: 5,
        minutes: 6,
        hours: 7,
        days: 8,
        halted: true,
        carry: false,
    });
    for _ in 0..120 {
        gb.run_frame(false);
    }
    let st = gb.rtc_state();
    if st.seconds != 5 || st.minutes != 6 || st.hours != 7 || st.days != 8 || !st.halted {
        eprintln!("halted rtc moved: {st:?}");
        failed += 1;
    }

    // A cartridge without MBC3 RTC says so.
    let mut plain = vec![0u8; 0x8000];
    plain[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]);
    plain[0x147] = 0x03; // MBC1+RAM+BATTERY
    plain[0x150..0x152].copy_from_slice(&[0x18, 0xFE]);
    let gb2 = boot(plain);
    if gb2.has_rtc() {
        eprintln!("cart 0x03 reported has_rtc=true");
        failed += 1;
    }
    failed
}

/// One-slot savestate: snapshot, run on, restore and get the same state back;
/// malformed or foreign snapshots are refused without changing anything.
fn savestate() -> u32 {
    let mut failed = 0;
    let code = [
        0x3E, 0x0A, 0xEA, 0x00, 0x00, // LD A,0x0A; LD (0x0000),A
        0x3E, 0x42, 0xEA, 0x00, 0xA0, // LD A,0x42; LD (0xA000),A
        0xFA, 0x00, 0xA0, // LD A,(0xA000)
        0x3C, // INC A
        0xEA, 0x01, 0xA0, // LD (0xA001),A
        0xFA, 0x01, 0xC0, // LD A,(0xC001)
        0x3C, // INC A
        0xEA, 0x01, 0xC0, // LD (0xC001),A
        0x18, 0xF4, // JR back to the SRAM read
    ];
    let mut rom = vec![0u8; 0x8000];
    rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]);
    rom[0x147] = 0x03; // MBC1, RAM, battery
    rom[0x149] = 0x02; // 8 KiB
    rom[0x150..0x150 + code.len()].copy_from_slice(&code);

    let mut gb = boot(rom.clone());
    for _ in 0..5 {
        gb.run_frame(false);
    }
    let a = gb.save_state();
    if a.len() < 40 * 1024 {
        eprintln!("state unexpectedly small: {} bytes", a.len());
        failed += 1;
    }
    let a_sram = gb.sram().to_vec();
    for _ in 0..30 {
        gb.run_frame(false);
    }
    let mid = gb.save_state();
    if mid == a || gb.sram() == &a_sram[..] {
        eprintln!("state did not advance between snapshots");
        failed += 1;
    }
    if !gb.load_state(&a) {
        eprintln!("load_state refused its own snapshot");
        failed += 1;
    }
    let b = gb.save_state();
    if a != b {
        eprintln!("state after load differs from snapshot (len {} vs {})", a.len(), b.len());
        failed += 1;
    }
    if gb.sram() != &a_sram[..] {
        eprintln!("SRAM after load differs from snapshot");
        failed += 1;
    }
    // A game step after the load works from the restored state.
    let before = gb.sram().to_vec();
    for _ in 0..3 {
        gb.run_frame(false);
    }
    if gb.sram() == &before[..] {
        eprintln!("game did not continue after load");
        failed += 1;
    }

    // Truncated, mis-magiced and foreign states are refused, leaving the
    // current state untouched.
    let keep = gb.save_state();
    if gb.load_state(&a[..a.len() - 1]) {
        eprintln!("truncated state accepted");
        failed += 1;
    }
    let mut bad = a.clone();
    bad[0] = b'X';
    if gb.load_state(&bad) {
        eprintln!("bad-magic state accepted");
        failed += 1;
    }
    let mut other = rom.clone();
    other[0x134] = b'Z';
    let mut gb2 = boot(other);
    if gb2.load_state(&a) {
        eprintln!("state from another cartridge accepted");
        failed += 1;
    }
    if gb.save_state() != keep {
        eprintln!("rejected loads changed the live state");
        failed += 1;
    }
    failed
}

/// `palette_race` results from the core before the catch-up could be skipped.
const RACE_NORMAL: u64 = 0x85641d9df9ccf49f;
const RACE_DOUBLE: u64 = 0x419f4cdddf665584;

/// A raster palette effect, as Aladdin's intro does it: the program waits on
/// STAT for each HBlank and then writes background colour 0 through BCPS/BCPD,
/// so every row must show the colour written in the HBlank before it. STAT
/// reads and palette writes between hardware events skip the catch-up, which
/// must not move a write onto the wrong row.
fn raster_palette() -> u32 {
    let mut rom = vec![0u8; 0x8000];
    rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]);
    rom[0x143] = 0x80; // CGB
    let prog: &[u8] = &[
        0x21, 0x41, 0xFF, // LD HL,0xFF41 (STAT)
        0x7E, 0xE6, 0x03, 0x28, 0xFB, // 0x153: LD A,(HL); AND 3; JR Z,-5 (leave HBlank)
        0x7E, 0xE6, 0x03, 0x20, 0xFB, // 0x158: LD A,(HL); AND 3; JR NZ,-5 (wait for HBlank)
        0xF0, 0x44, // LDH A,(LY)
        0x47, // LD B,A
        0x3E, 0x80, 0xE0, 0x68, // BCPS = colour 0, auto-increment
        0x78, 0xE0, 0x69, // BCPD low = LY
        0xAF, 0xE0, 0x69, // BCPD high = 0
        0x18, 0xE7, // JR back to 0x153
    ];
    rom[0x150..0x150 + prog.len()].copy_from_slice(prog);
    let mut gb = boot(rom);
    for _ in 0..4 {
        gb.run_frame(true);
    }
    let mut failed = 0;
    for y in 0..144usize {
        let v = ((y + 143) % 144) as u32; // LY in the HBlank before row y
        let (r, g) = (v & 0x1F, (v >> 5) & 0x07);
        let want = ((r << 11) | (g << 6)) as u16;
        let got = gb.frame().colour(0, y);
        if got != want {
            failed += 1;
            if failed < 4 {
                eprintln!("raster palette row {y}: colour {got:#06x}, want {want:#06x}");
            }
        }
    }
    for (double_speed, want) in [(false, RACE_NORMAL), (true, RACE_DOUBLE)] {
        let got = palette_race(double_speed);
        if got != want {
            failed += 1;
            eprintln!("palette race double_speed={double_speed}: {got:#018x}, want {want:#018x}");
        }
    }
    failed
}

/// Reading BCPD or OCPD returns palette memory at the index BCPS or OCPS
/// selects, so after an auto-incrementing write it is the next byte, not the
/// one written; games that fade by reading colours back rely on this. The
/// program records its reads in cartridge RAM with the LCD off.
fn palette_readback() -> u32 {
    let mut rom = vec![0u8; 0x8000];
    rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]);
    rom[0x143] = 0x80; // CGB
    rom[0x147] = 0x03; // MBC1, RAM, battery
    rom[0x149] = 0x02; // 8 KiB
    let ldh = |c: &mut Vec<u8>, reg: u8, v: u8| c.extend([0x3E, v, 0xE0, reg]);
    let mut prog = Vec::new();
    prog.extend([0x3E, 0x0A, 0xEA, 0x00, 0x00]); // enable RAM
    ldh(&mut prog, 0x40, 0x00); // LCD off
    let mut out = 0xA000u16;
    for (index, data) in [(0x68u8, 0x69u8), (0x6A, 0x6B)] {
        ldh(&mut prog, index, 0x80); // colour 0, auto-increment
        for v in [0x12, 0x34, 0x56] {
            ldh(&mut prog, data, v);
        }
        ldh(&mut prog, index, 0x80);
        ldh(&mut prog, data, 0xAA); // byte 0, index moves to byte 1
        prog.extend([0xF0, data, 0xEA, out as u8, (out >> 8) as u8]); // read -> RAM
        ldh(&mut prog, index, 0x02); // byte 2, no increment
        ldh(&mut prog, data, 0x77);
        prog.extend([0xF0, data, 0xEA, (out + 1) as u8, ((out + 1) >> 8) as u8]);
        ldh(&mut prog, index, 0x00); // back to byte 0
        prog.extend([0xF0, data, 0xEA, (out + 2) as u8, ((out + 2) >> 8) as u8]);
        out += 3;
    }
    prog.extend([0x18, 0xFE]);
    rom[0x150..0x150 + prog.len()].copy_from_slice(&prog);
    let mut gb = boot(rom);
    for _ in 0..2 {
        gb.run_frame(false);
    }
    let want = [0x34, 0x77, 0xAA];
    let mut failed = 0;
    for (k, name) in ["BCPD", "OCPD"].iter().enumerate() {
        let got = &gb.sram()[k * 3..k * 3 + 3];
        if got != want {
            failed += 1;
            eprintln!("palette readback {name}: after increment, plain write, reselect = {got:02x?}, want {want:02x?}");
        }
    }
    failed
}

/// Row colours of a program that reads STAT and LY and writes background
/// colour 0 in a tight loop, so reads and writes land at every point of a
/// line, including the instruction in which a line is drawn. The result is
/// pinned to the core from before STAT reads and palette writes could skip
/// the hardware catch-up; FNV-1a over four frames of row colours.
fn palette_race(double_speed: bool) -> u64 {
    let mut rom = vec![0u8; 0x8000];
    rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]);
    rom[0x143] = 0x80; // CGB
    let mut prog = Vec::new();
    if double_speed {
        prog.extend([0x3E, 0x01, 0xE0, 0x4D, 0x10, 0x00]); // KEY1 = 1; STOP
    }
    prog.extend([0xAF, 0xE0, 0x68, 0x06, 0x00]); // BCPS = 0, no increment; LD B,0
    let top = 0x150 + prog.len();
    prog.extend([
        0xF0, 0x41, // LDH A,(STAT)
        0x4F, // LD C,A
        0xF0, 0x44, // LDH A,(LY)
        0xA9, // XOR C
        0x80, // ADD A,B
        0xE0, 0x69, // LDH (BCPD),A
        0x04, // INC B
    ]);
    let back = top as i32 - (0x150 + prog.len() as i32 + 2);
    prog.extend([0x18, back as u8]);
    rom[0x150..0x150 + prog.len()].copy_from_slice(&prog);
    let mut gb = boot(rom);
    let mut h: u64 = 0xcbf29ce484222325;
    for _ in 0..4 {
        gb.run_frame(true);
        for y in 0..144 {
            for b in gb.frame().colour(0, y).to_le_bytes() {
                h = (h ^ b as u64).wrapping_mul(0x100000001b3);
            }
        }
    }
    h
}

fn main() {
    let which = std::env::args().nth(1).unwrap_or_default();
    match which.as_str() {
        "pictures" => std::process::exit((pictures() != 0) as i32),
        "sprite_priority" => std::process::exit((sprite_priority() != 0) as i32),
        "two_buffers" => std::process::exit((two_buffers() != 0) as i32),
        "sent_frame" => std::process::exit((sent_frame() != 0) as i32),
        "mappers" => std::process::exit((mappers() != 0) as i32),
        "window_rows" => std::process::exit((window_rows() != 0) as i32),
        "lcd_off" => std::process::exit((lcd_off() != 0) as i32),
        "halt_pending" => std::process::exit((halt_pending() != 0) as i32),
        "audio" => std::process::exit((audio() != 0) as i32),
        "sound_regs" => std::process::exit((sound_regs() != 0) as i32),
        "timing" => std::process::exit((timing() != 0) as i32),
        "battery_sram" => std::process::exit((battery_sram() != 0) as i32),
        "rtc" => std::process::exit((rtc() != 0) as i32),
        "savestate" => std::process::exit((savestate() != 0) as i32),
        "raster_palette" => std::process::exit((raster_palette() != 0) as i32),
        "palette_readback" => std::process::exit((palette_readback() != 0) as i32),
        _ => {}
    }
    let mut failed = 0;
    for carry in [false, true] {
        // SCF sets carry and clears N and H; CCF then clears it. Z is set by
        // the INC B that ends the loop, so clear it with OR first.
        let mut set_carry = vec![0x3E, 0x01, 0xB7, 0x37]; // LD A,1; OR A; SCF
        if !carry {
            set_carry.push(0x3F); // CCF
        }
        match which.as_str() {
            "alu" => {
                for op in 0..8usize {
                    for n in OPERANDS {
                        let mut b = set_carry.clone();
                        b.extend([0x78, 0xC6 + 8 * op as u8, n, 0xF5]); // LD A,B; op n; PUSH AF
                        failed += check(&format!("{} {n:02x} carry={carry}", ALU[op]), run(&b),
                                        |a| alu(op, a, n, carry));
                    }
                }
            }
            "cb_register" => {
                for op in (1..=255u8).step_by(8) {
                    let mut b = vec![0x48]; // LD C,B
                    b.extend(&set_carry);
                    b.extend([0xCB, op, 0xF5, 0x79]); // op C; PUSH AF; LD A,C
                    failed += check(&format!("CB {op:02x} carry={carry}"), run(&b), |v| cb(op, v, carry));
                }
            }
            "cb_memory" => {
                for op in (6..=255u8).step_by(8) {
                    let mut b = vec![0x21, 0x00, 0xC0, 0x70]; // LD HL,0xC000; LD (HL),B
                    b.extend(&set_carry);
                    b.extend([0xCB, op, 0xF5, 0x7E]); // op (HL); PUSH AF; LD A,(HL)
                    failed += check(&format!("CB {op:02x} carry={carry}"), run(&b), |v| cb(op, v, carry));
                }
            }
            _ => panic!("unknown case"),
        }
    }
    std::process::exit((failed != 0) as i32);
}

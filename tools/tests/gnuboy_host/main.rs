//! Runs generated Game Boy programs on the real emulator core and checks the
//! value and flags every arithmetic, rotate, shift and bit instruction leaves.
//!
//! The expected results are written out here from the documented instruction
//! set, not taken from the core.

use gnuboy_core::{Gnuboy, HwType, VideoFormat};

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

    let mut gb = Box::new(Gnuboy::new(VideoFormat::Rgb565Le, 44100));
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

fn main() {
    let which = std::env::args().nth(1).unwrap_or_default();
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

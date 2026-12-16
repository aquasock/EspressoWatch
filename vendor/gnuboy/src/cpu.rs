//! Game Boy CPU interpreter, ported from gnuboy's `cpu.c`.

use crate::*;

const FZ: u8 = 0x80;
const FN: u8 = 0x40;
const FH: u8 = 0x20;
const FC: u8 = 0x10;

const CYCLES_TABLE: [u8; 256] = [
    1, 3, 2, 2, 1, 1, 2, 1, 5, 2, 2, 2, 1, 1, 2, 1, //
    1, 3, 2, 2, 1, 1, 2, 1, 3, 2, 2, 2, 1, 1, 2, 1, //
    3, 3, 2, 2, 1, 1, 2, 1, 3, 2, 2, 2, 1, 1, 2, 1, //
    3, 3, 2, 2, 3, 3, 3, 1, 3, 2, 2, 2, 1, 1, 2, 1, //
    1, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 1, 2, 1, //
    1, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 1, 2, 1, //
    1, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 1, 2, 1, //
    2, 2, 2, 2, 2, 2, 1, 2, 1, 1, 1, 1, 1, 1, 2, 1, //
    1, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 1, 2, 1, //
    1, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 1, 2, 1, //
    1, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 1, 2, 1, //
    1, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 1, 2, 1, //
    5, 3, 4, 4, 6, 4, 2, 4, 5, 4, 4, 1, 6, 6, 2, 4, //
    5, 3, 4, 0, 6, 4, 2, 4, 5, 4, 4, 0, 6, 0, 2, 4, //
    3, 3, 2, 0, 0, 4, 2, 4, 4, 1, 4, 0, 0, 0, 2, 4, //
    3, 3, 2, 1, 0, 4, 2, 4, 3, 2, 4, 1, 0, 0, 2, 4, //
];

#[inline(always)]
fn zflag(v: u8) -> u8 {
    if v == 0 {
        FZ
    } else {
        0
    }
}

impl Gnuboy {
    pub(crate) fn cpu_reset(&mut self) {
        self.cpu.double_speed = false;
        self.cpu.halted = false;
        self.cpu.div = 0;
        self.cpu.timer = 0;
        self.cpu.ime = false;
        self.cpu.ima = false;

        self.cpu.pc = 0x0100;
        self.cpu.sp = 0xFFFE;
        self.cpu.r8 = [
            0x00, 0x13, 0x00, 0xD8, 0x01, 0x4D, 0x00,
            if self.is_cgb() { 0x11 } else { 0x01 },
        ];
        self.cpu.set_f(0xB0);
    }

    #[inline(always)]
    fn fetch(&mut self) -> u8 {
        let v = self.readb(self.cpu.pc);
        self.cpu.pc = self.cpu.pc.wrapping_add(1);
        v
    }

    #[inline(always)]
    fn push(&mut self, w: u16) {
        self.cpu.sp = self.cpu.sp.wrapping_sub(2);
        let sp = self.cpu.sp;
        self.writew(sp, w);
    }

    #[inline(always)]
    fn pop(&mut self) -> u16 {
        let sp = self.cpu.sp;
        let v = self.readw(sp);
        self.cpu.sp = sp.wrapping_add(2);
        v
    }

    #[inline(always)]
    fn get_r8(&mut self, idx: u8) -> u8 {
        if idx == 6 {
            let hl = self.cpu.hl();
            self.readb(hl)
        } else {
            self.cpu.r8[idx as usize]
        }
    }

    #[inline(always)]
    fn set_r8(&mut self, idx: u8, v: u8) {
        if idx == 6 {
            let hl = self.cpu.hl();
            self.writeb(hl, v);
        } else {
            self.cpu.r8[idx as usize] = v;
        }
    }

    #[inline(always)]
    fn alu(&mut self, kind: u8, n: u8) {
        let a = self.cpu.a();
        let f = self.cpu.f();
        match kind {
            0 | 1 => {
                // ADD / ADC
                let carry = if kind == 1 { ((f & FC) >> 4) as u16 } else { 0 };
                let sum = a as u16 + n as u16 + carry;
                let lo = sum as u8;
                let hb = (sum >> 8) as u8;
                self.cpu.set_a(lo);
                self.cpu.set_f(zflag(lo)
                    | (FH & ((a ^ n ^ lo) << 1))
                    | ((hb << 4) & FC));
            }
            2 | 3 | 7 => {
                // SUB / SBC / CP
                let carry = if kind == 3 { ((f & FC) >> 4) as u16 } else { 0 };
                let acc = (a as u16).wrapping_sub(n as u16).wrapping_sub(carry);
                let lo = acc as u8;
                let hb = (acc >> 8) as u8;
                let neg = (hb as i8).wrapping_neg() as u8;
                self.cpu.set_f(FN
                    | zflag(lo)
                    | (FH & ((a ^ n ^ lo) << 1))
                    | neg.wrapping_shl(4));
                // CP only compares; SUB and SBC both keep the result.
                if kind != 7 {
                    self.cpu.set_a(lo);
                }
            }
            4 => {
                self.cpu.set_a(self.cpu.a() & (n));
                self.cpu.set_f(zflag(self.cpu.a()) | FH);
            }
            5 => {
                self.cpu.set_a(self.cpu.a() ^ (n));
                self.cpu.set_f(zflag(self.cpu.a()));
            }
            6 => {
                self.cpu.set_a(self.cpu.a() | (n));
                self.cpu.set_f(zflag(self.cpu.a()));
            }
            _ => {}
        }
    }

    fn timer_advance(&mut self, cycles: i32) {
        self.cpu.div += cycles << 2;
        let d = (self.cpu.div >> 8) as u8;
        self.ioregs[RI_DIV] = self.ioregs[RI_DIV].wrapping_add(d);
        self.cpu.div &= 0xff;

        let tac = self.ioregs[RI_TAC];
        if tac & 0x04 != 0 {
            let shift = (((0i32.wrapping_sub(tac as i32)) & 3) << 1) + 1;
            self.cpu.timer += cycles << shift;
            if self.cpu.timer >= 512 {
                let mut tima = self.ioregs[RI_TIMA] as i32 + (self.cpu.timer >> 9);
                self.cpu.timer &= 0x1ff;
                if tima >= 256 {
                    self.hw_interrupt(IF_TIMER, true);
                    self.hw_interrupt(IF_TIMER, false);
                    tima = self.ioregs[RI_TMA] as i32;
                }
                self.ioregs[RI_TIMA] = tima as u8;
            }
        }
    }

    fn serial_advance(&mut self, cycles: i32) {
        if self.serial > 0 {
            self.serial -= cycles << 1;
            if self.serial <= 0 {
                self.ioregs[RI_SB] = 0xFF;
                self.ioregs[RI_SC] &= 0x7f;
                self.serial = 0;
                self.hw_interrupt(IF_SERIAL, true);
                self.hw_interrupt(IF_SERIAL, false);
            }
        }
    }

    fn exec_cb(&mut self) -> i32 {
        let op = self.fetch();
        let idx = op & 7;
        let is_hl = idx == 6;
        let hl = self.cpu.hl();
        let mut val = if is_hl { self.readb(hl) } else { self.get_r8(idx) };
        let which = op >> 3;
        let mut f = self.cpu.f();

        match which {
            0x00 => {
                // RLC
                    val = (val >> 7) | val.wrapping_shl(1);
                f = ((val & 1) << 4) | zflag(val);
            }
            0x01 => {
                // RRC
                val = val.wrapping_shl(7) | (val >> 1);
                f = ((val & 0x80) >> 3) | zflag(val);
            }
            0x02 => {
                // RL
                let b = (val & 0x80) >> 3;
                val = val.wrapping_shl(1) | ((f & FC) >> 4);
                f = b | zflag(val);
            }
            0x03 => {
                // RR
                let b = (val & 0x01) << 4;
                val = (val >> 1) | ((f & FC) << 3);
                f = b | zflag(val);
            }
            0x04 => {
                // SLA
                let b = (val & 0x80) >> 3;
                val = val.wrapping_shl(1);
                f = zflag(val) | b;
            }
            0x05 => {
                // SRA
                let b = (val & 0x01) << 4;
                val = ((val as i8) >> 1) as u8;
                f = zflag(val) | b;
            }
            0x06 => {
                // SWAP
                val = val.wrapping_shl(4) | (val >> 4);
                f = zflag(val);
            }
            0x07 => {
                // SRL
                let b = (val & 0x01) << 4;
                val >>= 1;
                f = zflag(val) | b;
            }
            0x08..=0x0F => {
                let bit = which & 7;
                f = (f & FC) | zflag(val & (1 << bit)) | FH;
                self.cpu.set_f(f);
                return 2 | is_hl as i32;
            }
            0x10..=0x17 => {
                let bit = which & 7;
                val &= !(1 << bit);
            }
            0x18..=0x1F => {
                let bit = which & 7;
                val |= 1 << bit;
            }
            _ => {}
        }

        self.cpu.set_f(f);
        if is_hl {
            self.writeb(hl, val);
            4
        } else {
            self.set_r8(idx, val);
            2
        }
    }

    pub(crate) fn cpu_emulate(&mut self, cycles: i32) -> i32 {
        let original = cycles;
        let mut remaining = cycles;
        if !self.cpu.double_speed {
            remaining >>= 1;
        }
        let mut count: i32 = 0;

        loop {
            let mut clen: i32;
            let mut execute = true;

            if self.cpu.halted {
                clen = 1;
                execute = false;
            } else {
                clen = 0;
            }

            if execute && self.cpu.ime {
                let temp = self.ioregs[RI_IF] & self.cpu.ie;
                if temp != 0 {
                    let (ibit, n) = if temp & IF_VBLANK != 0 {
                        (IF_VBLANK, 0u16)
                    } else if temp & IF_STAT != 0 {
                        (IF_STAT, 1)
                    } else if temp & IF_TIMER != 0 {
                        (IF_TIMER, 2)
                    } else if temp & IF_SERIAL != 0 {
                        (IF_SERIAL, 3)
                    } else {
                        (IF_PAD, 4)
                    };
                    // DI
                    self.cpu.halted = false;
                    self.cpu.ima = false;
                    self.cpu.ime = false;
                    let pc = self.cpu.pc;
                    self.push(pc);
                    self.ioregs[RI_IF] &= !ibit;
                    self.cpu.pc = 0x40 + (n << 3);
                    clen = 5;
                    execute = false;
                }
            }

            if execute {
                self.cpu.ime = self.cpu.ima;
                let op = self.fetch();
                clen = CYCLES_TABLE[op as usize] as i32;

                match op {
                    0x00 => {}

                    0x76 => {
                        self.cpu.halted = true;
                    }

                    0x40..=0x7F => {
                        let v = self.get_r8(op & 7);
                        self.set_r8((op >> 3) & 7, v);
                    }

                    // LD r, imm
                    0x06 | 0x0E | 0x16 | 0x1E | 0x26 | 0x2E | 0x3E => {
                        let v = self.fetch();
                        self.set_r8((op >> 3) & 7, v);
                    }
                    0x36 => {
                        let v = self.fetch();
                        let hl = self.cpu.hl();
                        self.writeb(hl, v);
                    }

                    // LD rr, imm
                    0x01 | 0x11 | 0x21 | 0x31 => {
                        let v = self.readw(self.cpu.pc);
                        self.cpu.pc = self.cpu.pc.wrapping_add(2);
                        match (op >> 4) & 3 {
                            0 => self.cpu.set_bc(v),
                            1 => self.cpu.set_de(v),
                            2 => self.cpu.set_hl(v),
                            _ => self.cpu.sp = v,
                        }
                    }

                    // LD (BC/DE),A and LD A,(BC/DE)
                    0x02 => {
                        let a = self.cpu.a();
                        let bc = self.cpu.bc();
                        self.writeb(bc, a);
                    }
                    0x0A => {
                        let bc = self.cpu.bc();
                        let v = self.readb(bc);
                        self.cpu.set_a(v);
                    }
                    0x12 => {
                        let a = self.cpu.a();
                        let de = self.cpu.de();
                        self.writeb(de, a);
                    }
                    0x1A => {
                        let de = self.cpu.de();
                        let v = self.readb(de);
                        self.cpu.set_a(v);
                    }

                    // LDI/LDD
                    0x22 => {
                        let hl = self.cpu.hl();
                        let a = self.cpu.a();
                        self.writeb(hl, a);
                        self.cpu.set_hl(hl.wrapping_add(1));
                    }
                    0x2A => {
                        let hl = self.cpu.hl();
                        let v = self.readb(hl);
                        self.cpu.set_a(v);
                        self.cpu.set_hl(hl.wrapping_add(1));
                    }
                    0x32 => {
                        let hl = self.cpu.hl();
                        let a = self.cpu.a();
                        self.writeb(hl, a);
                        self.cpu.set_hl(hl.wrapping_sub(1));
                    }
                    0x3A => {
                        let hl = self.cpu.hl();
                        let v = self.readb(hl);
                        self.cpu.set_a(v);
                        self.cpu.set_hl(hl.wrapping_sub(1));
                    }

                    // LD (imm),SP / LD (imm),A / LD A,(imm)
                    0x08 => {
                        let addr = self.readw(self.cpu.pc);
                        self.cpu.pc = self.cpu.pc.wrapping_add(2);
                        let sp = self.cpu.sp;
                        self.writew(addr, sp);
                    }
                    0xEA => {
                        let addr = self.readw(self.cpu.pc);
                        self.cpu.pc = self.cpu.pc.wrapping_add(2);
                        let a = self.cpu.a();
                        self.writeb(addr, a);
                    }
                    0xFA => {
                        let addr = self.readw(self.cpu.pc);
                        self.cpu.pc = self.cpu.pc.wrapping_add(2);
                        let v = self.readb(addr);
                        self.cpu.set_a(v);
                    }

                    // LDH
                    0xE0 => {
                        let n = self.fetch();
                        let a = self.cpu.a();
                        self.write_io(n, a);
                    }
                    0xE2 => {
                        let c = self.cpu.c();
                        let a = self.cpu.a();
                        self.write_io(c, a);
                    }
                    0xF0 => {
                        let n = self.fetch();
                        let v = self.read_io(n);
                        self.cpu.set_a(v);
                    }
                    0xF2 => {
                        let c = self.cpu.c();
                        let v = self.read_io(c);
                        self.cpu.set_a(v);
                    }

                    // LD HL,SP+imm
                    0xF8 => {
                        let b = self.fetch();
                        let sp = self.cpu.sp;
                        let temp = sp as i32 + (b as i8) as i32;
                        let mut f = self.cpu.f() & !(FZ | FN | FH | FC);
                        if ((sp ^ b as u16 ^ temp as u16) & 0x10) != 0 {
                            f |= FH;
                        }
                        if (sp & 0xff) + (b as u16) > 0xff {
                            f |= FC;
                        }
                        self.cpu.set_f(f);
                        self.cpu.set_hl(temp as u16);
                    }
                    0xF9 => {
                        let hl = self.cpu.hl();
                        self.cpu.sp = hl;
                    }

                    // ALU A, r
                    0x80..=0x87 => {
                        let n = self.get_r8(op & 7);
                        self.alu(0, n);
                    }
                    0x88..=0x8F => {
                        let n = self.get_r8(op & 7);
                        self.alu(1, n);
                    }
                    0x90..=0x97 => {
                        let n = self.get_r8(op & 7);
                        self.alu(2, n);
                    }
                    0x98..=0x9F => {
                        let n = self.get_r8(op & 7);
                        self.alu(3, n);
                    }
                    0xA0..=0xA7 => {
                        let n = self.get_r8(op & 7);
                        self.alu(4, n);
                    }
                    0xA8..=0xAF => {
                        let n = self.get_r8(op & 7);
                        self.alu(5, n);
                    }
                    0xB0..=0xB7 => {
                        let n = self.get_r8(op & 7);
                        self.alu(6, n);
                    }
                    0xB8..=0xBF => {
                        let n = self.get_r8(op & 7);
                        self.alu(7, n);
                    }

                    // ALU A, imm
                    0xC6 => {
                        let n = self.fetch();
                        self.alu(0, n);
                    }
                    0xCE => {
                        let n = self.fetch();
                        self.alu(1, n);
                    }
                    0xD6 => {
                        let n = self.fetch();
                        self.alu(2, n);
                    }
                    0xDE => {
                        let n = self.fetch();
                        self.alu(3, n);
                    }
                    0xE6 => {
                        let n = self.fetch();
                        self.alu(4, n);
                    }
                    0xEE => {
                        let n = self.fetch();
                        self.alu(5, n);
                    }
                    0xF6 => {
                        let n = self.fetch();
                        self.alu(6, n);
                    }
                    0xFE => {
                        let n = self.fetch();
                        self.alu(7, n);
                    }

                    // ADD HL, rr
                    0x09 | 0x19 | 0x29 | 0x39 => {
                        let hl = self.cpu.hl();
                        let n = match (op >> 4) & 3 {
                            0 => self.cpu.bc(),
                            1 => self.cpu.de(),
                            2 => hl,
                            _ => self.cpu.sp,
                        };
                        let temp = hl as u32 + n as u32;
                        let mut f = self.cpu.f() & FZ;
                        if (0xFFFFu32 - n as u32) < hl as u32 {
                            f |= FC;
                        }
                        if (hl & 0xFFF) + (n & 0xFFF) > 0xFFF {
                            f |= FH;
                        }
                        self.cpu.set_f(f);
                        self.cpu.set_hl(temp as u16);
                    }

                    // INC r (not (HL))
                    0x04 | 0x0C | 0x14 | 0x1C | 0x24 | 0x2C | 0x3C => {
                        let idx = (op >> 3) & 7;
                        let v = self.get_r8(idx).wrapping_add(1);
                        self.cpu.set_f((self.cpu.f() & 0x1F)
                            | zflag(v)
                            | if (v & 0x0F) == 0 { FH } else { 0 });
                        self.set_r8(idx, v);
                    }
                    0x34 => {
                        let hl = self.cpu.hl();
                        let v = self.readb(hl).wrapping_add(1);
                        self.cpu.set_f((self.cpu.f() & 0x1F)
                            | zflag(v)
                            | if (v & 0x0F) == 0 { FH } else { 0 });
                        self.writeb(hl, v);
                    }

                    // DEC r (not (HL))
                    0x05 | 0x0D | 0x15 | 0x1D | 0x25 | 0x2D | 0x3D => {
                        let idx = (op >> 3) & 7;
                        let v = self.get_r8(idx).wrapping_sub(1);
                        self.cpu.set_f((self.cpu.f() & 0x1F)
                            | FN
                            | zflag(v)
                            | if (v & 0x0F) == 0x0F { FH } else { 0 });
                        self.set_r8(idx, v);
                    }
                    0x35 => {
                        let hl = self.cpu.hl();
                        let v = self.readb(hl).wrapping_sub(1);
                        self.cpu.set_f((self.cpu.f() & 0x1F)
                            | FN
                            | zflag(v)
                            | if (v & 0x0F) == 0x0F { FH } else { 0 });
                        self.writeb(hl, v);
                    }

                    // 16-bit INC/DEC
                    0x03 | 0x13 | 0x23 | 0x33 => match (op >> 4) & 3 {
                        0 => {
                            let v = self.cpu.bc().wrapping_add(1);
                            self.cpu.set_bc(v);
                        }
                        1 => {
                            let v = self.cpu.de().wrapping_add(1);
                            self.cpu.set_de(v);
                        }
                        2 => {
                            let v = self.cpu.hl().wrapping_add(1);
                            self.cpu.set_hl(v);
                        }
                        _ => self.cpu.sp = self.cpu.sp.wrapping_add(1),
                    },
                    0x0B | 0x1B | 0x2B | 0x3B => match (op >> 4) & 3 {
                        0 => {
                            let v = self.cpu.bc().wrapping_sub(1);
                            self.cpu.set_bc(v);
                        }
                        1 => {
                            let v = self.cpu.de().wrapping_sub(1);
                            self.cpu.set_de(v);
                        }
                        2 => {
                            let v = self.cpu.hl().wrapping_sub(1);
                            self.cpu.set_hl(v);
                        }
                        _ => self.cpu.sp = self.cpu.sp.wrapping_sub(1),
                    },

                    // Rotates on A
                    0x07 => {
                        let a = self.cpu.a();
                        let v = (a >> 7) | a.wrapping_shl(1);
                        self.cpu.set_a(v);
                        self.cpu.set_f((v & 1) << 4);
                    }
                    0x0F => {
                        let a = self.cpu.a();
                        let v = a.wrapping_shl(7) | (a >> 1);
                        self.cpu.set_a(v);
                        self.cpu.set_f((v & 0x80) >> 3);
                    }
                    0x17 => {
                        let a = self.cpu.a();
                        let b = (a & 0x80) >> 3;
                        let v = a.wrapping_shl(1) | ((self.cpu.f() & FC) >> 4);
                        self.cpu.set_a(v);
                        self.cpu.set_f(b);
                    }
                    0x1F => {
                        let a = self.cpu.a();
                        let b = (a & 0x01) << 4;
                        let v = (a >> 1) | ((self.cpu.f() & FC) << 3);
                        self.cpu.set_a(v);
                        self.cpu.set_f(b);
                    }

                    0x27 => {
                        // DAA
                        let mut temp = self.cpu.a() as i32;
                        let mut f = self.cpu.f();
                        if (f & FN) != 0 {
                            if (f & FH) != 0 {
                                temp = (temp - 6) & 0xff;
                            }
                            if (f & FC) != 0 {
                                temp -= 0x60;
                            }
                        } else {
                            if (f & FH) != 0 || (temp & 0x0f) > 9 {
                                temp += 0x06;
                            }
                            if (f & FC) != 0 || temp > 0x9f {
                                temp += 0x60;
                            }
                        }
                        self.cpu.set_a(temp as u8);
                        f &= !(FH | FZ);
                        if (temp & 0x100) != 0 {
                            f |= FC;
                        }
                        if (temp & 0xff) == 0 {
                            f |= FZ;
                        }
                        self.cpu.set_f(f);
                    }

                    0x2F => {
                        self.cpu.set_a(!self.cpu.a());
                        self.cpu.set_f(self.cpu.f() | (FH | FN));
                    }
                    0x37 => {
                        self.cpu.set_f((self.cpu.f() & FZ) | FC);
                    }
                    0x3F => {
                        self.cpu.set_f((self.cpu.f() & (FZ | FC)) ^ FC);
                    }

                    0x18 => {
                        let off = self.fetch() as i8 as i32;
                        self.cpu.pc = (self.cpu.pc as i32 + off) as u16;
                    }
                    0x20 | 0x28 | 0x30 | 0x38 => {
                        let cond = match op {
                            0x20 => (self.cpu.f() & FZ) == 0,
                            0x28 => (self.cpu.f() & FZ) != 0,
                            0x30 => (self.cpu.f() & FC) == 0,
                            _ => (self.cpu.f() & FC) != 0,
                        };
                        if cond {
                            let off = self.fetch() as i8 as i32;
                            self.cpu.pc = (self.cpu.pc as i32 + off) as u16;
                        } else {
                            clen -= 1;
                            self.cpu.pc = self.cpu.pc.wrapping_add(1);
                        }
                    }

                    0xC3 => {
                        let addr = self.readw(self.cpu.pc);
                        self.cpu.pc = addr;
                    }
                    0xC2 | 0xCA | 0xD2 | 0xDA => {
                        let cond = match op {
                            0xC2 => (self.cpu.f() & FZ) == 0,
                            0xCA => (self.cpu.f() & FZ) != 0,
                            0xD2 => (self.cpu.f() & FC) == 0,
                            _ => (self.cpu.f() & FC) != 0,
                        };
                        if cond {
                            let addr = self.readw(self.cpu.pc);
                            self.cpu.pc = addr;
                        } else {
                            clen -= 1;
                            self.cpu.pc = self.cpu.pc.wrapping_add(2);
                        }
                    }
                    0xE9 => {
                        let hl = self.cpu.hl();
                        self.cpu.pc = hl;
                    }

                    0xC9 => {
                        let pc = self.pop();
                        self.cpu.pc = pc;
                    }
                    0xC0 | 0xC8 | 0xD0 | 0xD8 => {
                        let cond = match op {
                            0xC0 => (self.cpu.f() & FZ) == 0,
                            0xC8 => (self.cpu.f() & FZ) != 0,
                            0xD0 => (self.cpu.f() & FC) == 0,
                            _ => (self.cpu.f() & FC) != 0,
                        };
                        if cond {
                            let pc = self.pop();
                            self.cpu.pc = pc;
                        } else {
                            clen -= 3;
                        }
                    }
                    0xD9 => {
                        self.cpu.ime = true;
                        self.cpu.ima = true;
                        let pc = self.pop();
                        self.cpu.pc = pc;
                    }

                    0xCD => {
                        let pc = self.cpu.pc;
                        self.push(pc.wrapping_add(2));
                        let addr = self.readw(pc);
                        self.cpu.pc = addr;
                    }
                    0xC4 | 0xCC | 0xD4 | 0xDC => {
                        let cond = match op {
                            0xC4 => (self.cpu.f() & FZ) == 0,
                            0xCC => (self.cpu.f() & FZ) != 0,
                            0xD4 => (self.cpu.f() & FC) == 0,
                            _ => (self.cpu.f() & FC) != 0,
                        };
                        if cond {
                            let pc = self.cpu.pc;
                            self.push(pc.wrapping_add(2));
                            let addr = self.readw(pc);
                            self.cpu.pc = addr;
                        } else {
                            clen -= 3;
                            self.cpu.pc = self.cpu.pc.wrapping_add(2);
                        }
                    }

                    0xC7 | 0xCF | 0xD7 | 0xDF | 0xE7 | 0xEF | 0xF7 | 0xFF => {
                        let pc = self.cpu.pc;
                        self.push(pc);
                        self.cpu.pc = (op & 0x38) as u16;
                    }

                    0xC1 | 0xD1 | 0xE1 | 0xF1 => {
                        let v = self.pop();
                        match (op >> 4) & 3 {
                            0 => self.cpu.set_bc(v),
                            1 => self.cpu.set_de(v),
                            2 => self.cpu.set_hl(v),
                            _ => {
                                self.cpu.set_af(v);
                                self.cpu.set_f(self.cpu.f() & (0xF0));
                            }
                        }
                    }
                    0xC5 | 0xD5 | 0xE5 | 0xF5 => {
                        let v = match (op >> 4) & 3 {
                            0 => self.cpu.bc(),
                            1 => self.cpu.de(),
                            2 => self.cpu.hl(),
                            _ => self.cpu.af(),
                        };
                        self.push(v);
                    }

                    0xE8 => {
                        let b = self.fetch();
                        let sp = self.cpu.sp;
                        let temp = sp as i32 + (b as i8) as i32;
                        let mut f = self.cpu.f() & !(FZ | FN | FH | FC);
                        if ((sp ^ b as u16 ^ temp as u16) & 0x10) != 0 {
                            f |= FH;
                        }
                        if (sp & 0xff) + (b as u16) > 0xff {
                            f |= FC;
                        }
                        self.cpu.set_f(f);
                        self.cpu.sp = temp as u16;
                    }

                    0xF3 => {
                        self.cpu.halted = false;
                        self.cpu.ima = false;
                        self.cpu.ime = false;
                    }
                    0xFB => {
                        self.cpu.ima = true;
                    }

                    0x10 => {
                        self.cpu.pc = self.cpu.pc.wrapping_add(1);
                        if self.ioregs[RI_KEY1] & 1 != 0 {
                            self.cpu.double_speed = !self.cpu.double_speed;
                            self.ioregs[RI_KEY1] = (self.ioregs[RI_KEY1] & 0x7E)
                                | ((self.cpu.double_speed as u8) << 7);
                        }
                    }

                    0xCB => {
                        clen = self.exec_cb();
                    }

                    _ => {}
                }
            }

            remaining -= clen;
            count += clen;

            if count >= 8 || remaining <= 0 {
                self.timer_advance(count);
                self.serial_advance(count);
                let mut c = count;
                if !self.cpu.double_speed {
                    c <<= 1;
                }
                self.lcd_emulate(c);
                self.sound_advance(c);
                count = 0;
            }

            if remaining <= 0 {
                break;
            }
        }

        original - remaining
    }
}

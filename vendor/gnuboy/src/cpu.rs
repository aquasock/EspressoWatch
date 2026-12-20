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
        self.cpu.timer_shift = 0;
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
}

#[inline(always)]
fn fetch(gb: &mut Gnuboy, cpu: &mut Cpu) -> u8 {
    let v = gb.readb(cpu.pc);
    cpu.pc = cpu.pc.wrapping_add(1);
    v
}

#[inline(always)]
fn push(gb: &mut Gnuboy, cpu: &mut Cpu, w: u16) {
    cpu.sp = cpu.sp.wrapping_sub(2);
    let sp = cpu.sp;
    gb.writew(cpu, sp, w);
}

#[inline(always)]
fn pop(gb: &mut Gnuboy, cpu: &mut Cpu) -> u16 {
    let sp = cpu.sp;
    let v = gb.readw(sp);
    cpu.sp = sp.wrapping_add(2);
    v
}

#[inline(always)]
fn get_r8(gb: &mut Gnuboy, cpu: &mut Cpu, idx: u8) -> u8 {
    if idx == 6 {
        let hl = cpu.hl();
        gb.readb(hl)
    } else {
        cpu.r8[idx as usize]
    }
}

#[inline(always)]
fn set_r8(gb: &mut Gnuboy, cpu: &mut Cpu, idx: u8, v: u8) {
    if idx == 6 {
        let hl = cpu.hl();
        gb.writeb(cpu, hl, v);
    } else {
        cpu.r8[idx as usize] = v;
    }
}

#[inline(always)]
fn alu(cpu: &mut Cpu, kind: u8, n: u8) {
    let a = cpu.a();
    let f = cpu.f();
    match kind {
        0 | 1 => {
            // ADD / ADC
            let carry = if kind == 1 { ((f & FC) >> 4) as u16 } else { 0 };
            let sum = a as u16 + n as u16 + carry;
            let lo = sum as u8;
            let hb = (sum >> 8) as u8;
            cpu.set_a(lo);
            cpu.set_f(zflag(lo)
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
            cpu.set_f(FN
                | zflag(lo)
                | (FH & ((a ^ n ^ lo) << 1))
                | neg.wrapping_shl(4));
            // CP only compares; SUB and SBC both keep the result.
            if kind != 7 {
                cpu.set_a(lo);
            }
        }
        4 => {
            cpu.set_a(cpu.a() & (n));
            cpu.set_f(zflag(cpu.a()) | FH);
        }
        5 => {
            cpu.set_a(cpu.a() ^ (n));
            cpu.set_f(zflag(cpu.a()));
        }
        6 => {
            cpu.set_a(cpu.a() | (n));
            cpu.set_f(zflag(cpu.a()));
        }
        _ => {}
    }
}

fn timer_advance(gb: &mut Gnuboy, cpu: &mut Cpu, cycles: i32) {
    let div = cpu.div + (cycles << 2);
    let d = (div >> 8) as u8;
    if d != 0 {
        gb.ioregs[RI_DIV] = gb.ioregs[RI_DIV].wrapping_add(d);
        cpu.div = div & 0xff;
    } else {
        cpu.div = div;
    }

    let shift = cpu.timer_shift;
    if shift != 0 {
        let t = cpu.timer + (cycles << shift);
        if t >= 512 {
            let mut tima = gb.ioregs[RI_TIMA] as i32 + (t >> 9);
            cpu.timer = t & 0x1ff;
            if tima >= 256 {
                crate::hw::hw_interrupt_fields(&mut gb.ilines, &mut gb.ioregs, cpu, IF_TIMER, true);
                crate::hw::hw_interrupt_fields(&mut gb.ilines, &mut gb.ioregs, cpu, IF_TIMER, false);
                tima = gb.ioregs[RI_TMA] as i32;
            }
            gb.ioregs[RI_TIMA] = tima as u8;
        } else {
            cpu.timer = t;
        }
    }
}

fn serial_advance(gb: &mut Gnuboy, cpu: &mut Cpu, cycles: i32) {
    if gb.serial > 0 {
        gb.serial -= cycles << 1;
        if gb.serial <= 0 {
            gb.ioregs[RI_SB] = 0xFF;
            gb.ioregs[RI_SC] &= 0x7f;
            gb.serial = 0;
            crate::hw::hw_interrupt_fields(&mut gb.ilines, &mut gb.ioregs, cpu, IF_SERIAL, true);
            crate::hw::hw_interrupt_fields(&mut gb.ilines, &mut gb.ioregs, cpu, IF_SERIAL, false);
        }
    }
}

fn exec_cb(gb: &mut Gnuboy, cpu: &mut Cpu) -> i32 {
    let op = fetch(gb, cpu);
    let idx = op & 7;
    let is_hl = idx == 6;
    let hl = cpu.hl();
    let mut val = if is_hl { gb.readb(hl) } else { get_r8(gb, cpu, idx) };
    let which = op >> 3;
    let mut f = cpu.f();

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
            cpu.set_f(f);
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

    cpu.set_f(f);
    if is_hl {
        gb.writeb(cpu, hl, val);
        4
    } else {
        set_r8(gb, cpu, idx, val);
        2
    }
}

impl Gnuboy {
    pub(crate) fn cpu_emulate(&mut self, cycles: i32) -> i32 {
        let original = cycles;
        let mut remaining = cycles;
        let mut cpu = self.cpu;
        if !cpu.double_speed {
            remaining >>= 1;
        }
        let budget = remaining;
        let mut count: i32 = 0;
        // Sound consumes cycles at instruction boundaries so register
        // accesses observe the APU at the start of the instruction. The
        // pending cycle count is a plain store per instruction; sound_sync
        // applies it before a sound access or at the batch flush.
        // Hardware updates (timers, LCD, sound clock) run once per batch of
        // cycles. Kept at the original 8-cycle batch: larger batches shift
        // LCD STAT interrupts and sound register->sample timing, which showed
        // up on the watch as glitches at the bottom of the screen in a game
        // that changes the window mid-frame and as audio pops.
        let batch = 8;

        loop {
            self.snd.pending = count;
            let mut clen: i32 = 0;
            let mut execute = true;

            if cpu.halted {
                // Nothing but time passes while halted, so jump to the next
                // hardware update instead of stepping one cycle at a time.
                let mut step = batch - count;
                if step > remaining {
                    step = remaining;
                }
                if step < 1 {
                    step = 1;
                }
                remaining -= step;
                count += step;
                execute = false;
            } else if cpu.irq_take {
                let temp = self.ioregs[RI_IF] & cpu.ie;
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
                    cpu.halted = false;
                    cpu.ima = false;
                    cpu.ime = false;
                    cpu.irq_take = false;
                    let pc = cpu.pc;
                    push(self, &mut cpu, pc);
                    self.ioregs[RI_IF] &= !ibit;
                    cpu.pc = 0x40 + (n << 3);
                    clen = 5;
                    execute = false;
                }
            }

            if execute {
                // An EI takes effect after the instruction that follows it.
                if cpu.ima {
                    cpu.ima = false;
                    cpu.ime = true;
                    cpu.irq_take = (self.ioregs[RI_IF] & cpu.ie) != 0;
                }
                let op = fetch(self, &mut cpu);
                clen = CYCLES_TABLE[op as usize] as i32;

                match op {
                    0x00 => {}

                    0x76 => {
                        if self.ioregs[RI_IF] & cpu.ie == 0 {
                            cpu.halted = true;
                        } else if cpu.ime {
                            // HALT straight after EI with an interrupt waiting:
                            // it is taken now and returns to the HALT.
                            cpu.pc = cpu.pc.wrapping_sub(1);
                        }
                        // With IME off it does not wait. Hardware then reads the
                        // next opcode twice, which is left out: games put a NOP
                        // there, and repeating the dispatch made every
                        // instruction slower.
                    }

                    0x40..=0x7F => {
                        let v = get_r8(self, &mut cpu, op & 7);
                        set_r8(self, &mut cpu, (op >> 3) & 7, v);
                    }

                    // LD r, imm
                    0x06 | 0x0E | 0x16 | 0x1E | 0x26 | 0x2E | 0x3E => {
                        let v = fetch(self, &mut cpu);
                        set_r8(self, &mut cpu, (op >> 3) & 7, v);
                    }
                    0x36 => {
                        let v = fetch(self, &mut cpu);
                        let hl = cpu.hl();
                        self.writeb(&mut cpu, hl, v);
                    }

                    // LD rr, imm
                    0x01 | 0x11 | 0x21 | 0x31 => {
                        let v = self.readw(cpu.pc);
                        cpu.pc = cpu.pc.wrapping_add(2);
                        match (op >> 4) & 3 {
                            0 => cpu.set_bc(v),
                            1 => cpu.set_de(v),
                            2 => cpu.set_hl(v),
                            _ => cpu.sp = v,
                        }
                    }

                    // LD (BC/DE),A and LD A,(BC/DE)
                    0x02 => {
                        let a = cpu.a();
                        let bc = cpu.bc();
                        self.writeb(&mut cpu, bc, a);
                    }
                    0x0A => {
                        let bc = cpu.bc();
                        let v = self.readb(bc);
                        cpu.set_a(v);
                    }
                    0x12 => {
                        let a = cpu.a();
                        let de = cpu.de();
                        self.writeb(&mut cpu, de, a);
                    }
                    0x1A => {
                        let de = cpu.de();
                        let v = self.readb(de);
                        cpu.set_a(v);
                    }

                    // LDI/LDD
                    0x22 => {
                        let hl = cpu.hl();
                        let a = cpu.a();
                        self.writeb(&mut cpu, hl, a);
                        cpu.set_hl(hl.wrapping_add(1));
                    }
                    0x2A => {
                        let hl = cpu.hl();
                        let v = self.readb(hl);
                        cpu.set_a(v);
                        cpu.set_hl(hl.wrapping_add(1));
                    }
                    0x32 => {
                        let hl = cpu.hl();
                        let a = cpu.a();
                        self.writeb(&mut cpu, hl, a);
                        cpu.set_hl(hl.wrapping_sub(1));
                    }
                    0x3A => {
                        let hl = cpu.hl();
                        let v = self.readb(hl);
                        cpu.set_a(v);
                        cpu.set_hl(hl.wrapping_sub(1));
                    }

                    // LD (imm),SP / LD (imm),A / LD A,(imm)
                    0x08 => {
                        let addr = self.readw(cpu.pc);
                        cpu.pc = cpu.pc.wrapping_add(2);
                        let sp = cpu.sp;
                        self.writew(&mut cpu, addr, sp);
                    }
                    0xEA => {
                        let addr = self.readw(cpu.pc);
                        cpu.pc = cpu.pc.wrapping_add(2);
                        let a = cpu.a();
                        self.writeb(&mut cpu, addr, a);
                    }
                    0xFA => {
                        let addr = self.readw(cpu.pc);
                        cpu.pc = cpu.pc.wrapping_add(2);
                        let v = self.readb(addr);
                        cpu.set_a(v);
                    }

                    // LDH
                    0xE0 => {
                        let n = fetch(self, &mut cpu);
                        let a = cpu.a();
                        self.write_io(&mut cpu, n, a);
                    }
                    0xE2 => {
                        let c = cpu.c();
                        let a = cpu.a();
                        self.write_io(&mut cpu, c, a);
                    }
                    0xF0 => {
                        let n = fetch(self, &mut cpu);
                        let v = self.read_io(n);
                        cpu.set_a(v);
                    }
                    0xF2 => {
                        let c = cpu.c();
                        let v = self.read_io(c);
                        cpu.set_a(v);
                    }

                    // LD HL,SP+imm
                    0xF8 => {
                        let b = fetch(self, &mut cpu);
                        let sp = cpu.sp;
                        let temp = sp as i32 + (b as i8) as i32;
                        let mut f = cpu.f() & !(FZ | FN | FH | FC);
                        if ((sp ^ b as u16 ^ temp as u16) & 0x10) != 0 {
                            f |= FH;
                        }
                        if (sp & 0xff) + (b as u16) > 0xff {
                            f |= FC;
                        }
                        cpu.set_f(f);
                        cpu.set_hl(temp as u16);
                    }
                    0xF9 => {
                        let hl = cpu.hl();
                        cpu.sp = hl;
                    }

                    // ALU A, r: the eight kinds are the top three bits.
                    0x80..=0xBF => {
                        let n = get_r8(self, &mut cpu, op & 7);
                        alu(&mut cpu, (op >> 3) & 7, n);
                    }

                    // ALU A, imm: same kinds, one opcode per kind.
                    0xC6 | 0xCE | 0xD6 | 0xDE | 0xE6 | 0xEE | 0xF6 | 0xFE => {
                        let n = fetch(self, &mut cpu);
                        alu(&mut cpu, (op >> 3) & 7, n);
                    }

                    // ADD HL, rr
                    0x09 | 0x19 | 0x29 | 0x39 => {
                        let hl = cpu.hl();
                        let n = match (op >> 4) & 3 {
                            0 => cpu.bc(),
                            1 => cpu.de(),
                            2 => hl,
                            _ => cpu.sp,
                        };
                        let temp = hl as u32 + n as u32;
                        let mut f = cpu.f() & FZ;
                        if (0xFFFFu32 - n as u32) < hl as u32 {
                            f |= FC;
                        }
                        if (hl & 0xFFF) + (n & 0xFFF) > 0xFFF {
                            f |= FH;
                        }
                        cpu.set_f(f);
                        cpu.set_hl(temp as u16);
                    }

                    // INC r (not (HL))
                    0x04 | 0x0C | 0x14 | 0x1C | 0x24 | 0x2C | 0x3C => {
                        let idx = (op >> 3) & 7;
                        let v = get_r8(self, &mut cpu, idx).wrapping_add(1);
                        cpu.set_f((cpu.f() & 0x1F)
                            | zflag(v)
                            | if (v & 0x0F) == 0 { FH } else { 0 });
                        set_r8(self, &mut cpu, idx, v);
                    }
                    0x34 => {
                        let hl = cpu.hl();
                        let v = self.readb(hl).wrapping_add(1);
                        cpu.set_f((cpu.f() & 0x1F)
                            | zflag(v)
                            | if (v & 0x0F) == 0 { FH } else { 0 });
                        self.writeb(&mut cpu, hl, v);
                    }

                    // DEC r (not (HL))
                    0x05 | 0x0D | 0x15 | 0x1D | 0x25 | 0x2D | 0x3D => {
                        let idx = (op >> 3) & 7;
                        let v = get_r8(self, &mut cpu, idx).wrapping_sub(1);
                        cpu.set_f((cpu.f() & 0x1F)
                            | FN
                            | zflag(v)
                            | if (v & 0x0F) == 0x0F { FH } else { 0 });
                        set_r8(self, &mut cpu, idx, v);
                    }
                    0x35 => {
                        let hl = cpu.hl();
                        let v = self.readb(hl).wrapping_sub(1);
                        cpu.set_f((cpu.f() & 0x1F)
                            | FN
                            | zflag(v)
                            | if (v & 0x0F) == 0x0F { FH } else { 0 });
                        self.writeb(&mut cpu, hl, v);
                    }

                    // 16-bit INC/DEC
                    0x03 | 0x13 | 0x23 | 0x33 => match (op >> 4) & 3 {
                        0 => {
                            let v = cpu.bc().wrapping_add(1);
                            cpu.set_bc(v);
                        }
                        1 => {
                            let v = cpu.de().wrapping_add(1);
                            cpu.set_de(v);
                        }
                        2 => {
                            let v = cpu.hl().wrapping_add(1);
                            cpu.set_hl(v);
                        }
                        _ => cpu.sp = cpu.sp.wrapping_add(1),
                    },
                    0x0B | 0x1B | 0x2B | 0x3B => match (op >> 4) & 3 {
                        0 => {
                            let v = cpu.bc().wrapping_sub(1);
                            cpu.set_bc(v);
                        }
                        1 => {
                            let v = cpu.de().wrapping_sub(1);
                            cpu.set_de(v);
                        }
                        2 => {
                            let v = cpu.hl().wrapping_sub(1);
                            cpu.set_hl(v);
                        }
                        _ => cpu.sp = cpu.sp.wrapping_sub(1),
                    },

                    // Rotates on A
                    0x07 => {
                        let a = cpu.a();
                        let v = (a >> 7) | a.wrapping_shl(1);
                        cpu.set_a(v);
                        cpu.set_f((v & 1) << 4);
                    }
                    0x0F => {
                        let a = cpu.a();
                        let v = a.wrapping_shl(7) | (a >> 1);
                        cpu.set_a(v);
                        cpu.set_f((v & 0x80) >> 3);
                    }
                    0x17 => {
                        let a = cpu.a();
                        let b = (a & 0x80) >> 3;
                        let v = a.wrapping_shl(1) | ((cpu.f() & FC) >> 4);
                        cpu.set_a(v);
                        cpu.set_f(b);
                    }
                    0x1F => {
                        let a = cpu.a();
                        let b = (a & 0x01) << 4;
                        let v = (a >> 1) | ((cpu.f() & FC) << 3);
                        cpu.set_a(v);
                        cpu.set_f(b);
                    }

                    0x27 => {
                        // DAA
                        let mut temp = cpu.a() as i32;
                        let mut f = cpu.f();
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
                        cpu.set_a(temp as u8);
                        f &= !(FH | FZ);
                        if (temp & 0x100) != 0 {
                            f |= FC;
                        }
                        if (temp & 0xff) == 0 {
                            f |= FZ;
                        }
                        cpu.set_f(f);
                    }

                    0x2F => {
                        cpu.set_a(!cpu.a());
                        cpu.set_f(cpu.f() | (FH | FN));
                    }
                    0x37 => {
                        cpu.set_f((cpu.f() & FZ) | FC);
                    }
                    0x3F => {
                        cpu.set_f((cpu.f() & (FZ | FC)) ^ FC);
                    }

                    0x18 => {
                        let off = fetch(self, &mut cpu) as i8 as i32;
                        cpu.pc = (cpu.pc as i32 + off) as u16;
                    }
                    0x20 | 0x28 | 0x30 | 0x38 => {
                        let cond = match op {
                            0x20 => (cpu.f() & FZ) == 0,
                            0x28 => (cpu.f() & FZ) != 0,
                            0x30 => (cpu.f() & FC) == 0,
                            _ => (cpu.f() & FC) != 0,
                        };
                        if cond {
                            let off = fetch(self, &mut cpu) as i8 as i32;
                            cpu.pc = (cpu.pc as i32 + off) as u16;
                        } else {
                            clen -= 1;
                            cpu.pc = cpu.pc.wrapping_add(1);
                        }
                    }

                    0xC3 => {
                        let addr = self.readw(cpu.pc);
                        cpu.pc = addr;
                    }
                    0xC2 | 0xCA | 0xD2 | 0xDA => {
                        let cond = match op {
                            0xC2 => (cpu.f() & FZ) == 0,
                            0xCA => (cpu.f() & FZ) != 0,
                            0xD2 => (cpu.f() & FC) == 0,
                            _ => (cpu.f() & FC) != 0,
                        };
                        if cond {
                            let addr = self.readw(cpu.pc);
                            cpu.pc = addr;
                        } else {
                            clen -= 1;
                            cpu.pc = cpu.pc.wrapping_add(2);
                        }
                    }
                    0xE9 => {
                        let hl = cpu.hl();
                        cpu.pc = hl;
                    }

                    0xC9 => {
                        let pc = pop(self, &mut cpu);
                        cpu.pc = pc;
                    }
                    0xC0 | 0xC8 | 0xD0 | 0xD8 => {
                        let cond = match op {
                            0xC0 => (cpu.f() & FZ) == 0,
                            0xC8 => (cpu.f() & FZ) != 0,
                            0xD0 => (cpu.f() & FC) == 0,
                            _ => (cpu.f() & FC) != 0,
                        };
                        if cond {
                            let pc = pop(self, &mut cpu);
                            cpu.pc = pc;
                        } else {
                            clen -= 3;
                        }
                    }
                    0xD9 => {
                        cpu.ime = true;
                        cpu.ima = true;
                        cpu.irq_take = (self.ioregs[RI_IF] & cpu.ie) != 0;
                        let pc = pop(self, &mut cpu);
                        cpu.pc = pc;
                    }

                    0xCD => {
                        let pc = cpu.pc;
                        push(self, &mut cpu, pc.wrapping_add(2));
                        let addr = self.readw(pc);
                        cpu.pc = addr;
                    }
                    0xC4 | 0xCC | 0xD4 | 0xDC => {
                        let cond = match op {
                            0xC4 => (cpu.f() & FZ) == 0,
                            0xCC => (cpu.f() & FZ) != 0,
                            0xD4 => (cpu.f() & FC) == 0,
                            _ => (cpu.f() & FC) != 0,
                        };
                        if cond {
                            let pc = cpu.pc;
                            push(self, &mut cpu, pc.wrapping_add(2));
                            let addr = self.readw(pc);
                            cpu.pc = addr;
                        } else {
                            clen -= 3;
                            cpu.pc = cpu.pc.wrapping_add(2);
                        }
                    }

                    0xC7 | 0xCF | 0xD7 | 0xDF | 0xE7 | 0xEF | 0xF7 | 0xFF => {
                        let pc = cpu.pc;
                        push(self, &mut cpu, pc);
                        cpu.pc = (op & 0x38) as u16;
                    }

                    0xC1 | 0xD1 | 0xE1 | 0xF1 => {
                        let v = pop(self, &mut cpu);
                        match (op >> 4) & 3 {
                            0 => cpu.set_bc(v),
                            1 => cpu.set_de(v),
                            2 => cpu.set_hl(v),
                            _ => {
                                cpu.set_af(v);
                                cpu.set_f(cpu.f() & (0xF0));
                            }
                        }
                    }
                    0xC5 | 0xD5 | 0xE5 | 0xF5 => {
                        let v = match (op >> 4) & 3 {
                            0 => cpu.bc(),
                            1 => cpu.de(),
                            2 => cpu.hl(),
                            _ => cpu.af(),
                        };
                        push(self, &mut cpu, v);
                    }

                    0xE8 => {
                        let b = fetch(self, &mut cpu);
                        let sp = cpu.sp;
                        let temp = sp as i32 + (b as i8) as i32;
                        let mut f = cpu.f() & !(FZ | FN | FH | FC);
                        if ((sp ^ b as u16 ^ temp as u16) & 0x10) != 0 {
                            f |= FH;
                        }
                        if (sp & 0xff) + (b as u16) > 0xff {
                            f |= FC;
                        }
                        cpu.set_f(f);
                        cpu.sp = temp as u16;
                    }

                    0xF3 => {
                        cpu.halted = false;
                        cpu.ima = false;
                        cpu.ime = false;
                        cpu.irq_take = false;
                    }
                    0xFB => {
                        cpu.ima = true;
                    }

                    0x10 => {
                        cpu.pc = cpu.pc.wrapping_add(1);
                        if self.ioregs[RI_KEY1] & 1 != 0 {
                            self.sound_sync();
                            cpu.double_speed = !cpu.double_speed;
                            self.cpu.double_speed = cpu.double_speed;
                            self.ioregs[RI_KEY1] = 0x7E
                                | ((cpu.double_speed as u8) << 7);
                            self.snd.synced = count;
                        }
                    }

                    0xCB => {
                        clen = exec_cb(self, &mut cpu);
                    }

                    _ => {}
                }
            }

            remaining -= clen;
            count += clen;

            if count >= batch || remaining <= 0 {
                self.snd.pending = count;
                self.sound_sync();
                self.snd.pending = 0;
                self.snd.synced = 0;
                timer_advance(self, &mut cpu, count);
                serial_advance(self, &mut cpu, count);
                let mut c = count;
                if !cpu.double_speed {
                    c <<= 1;
                }
                self.lcd_emulate(&mut cpu, c);
                count = 0;
            }

            if remaining <= 0 {
                break;
            }
        }

        self.cpu = cpu;
        self.rtc_advance((budget - remaining) << !cpu.double_speed as i32);
        original - remaining
    }
}

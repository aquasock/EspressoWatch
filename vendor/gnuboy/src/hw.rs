//! Memory map, MBCs, interrupts, timers' register side and the CGB registers.

use crate::*;

#[inline(always)]
pub(crate) fn hw_interrupt_fields(
    ilines: &mut u8,
    ioregs: &mut [u8; 256],
    cpu: &mut crate::Cpu,
    i: u8,
    level: bool,
) {
    if !level {
        *ilines &= !i;
    } else if (*ilines & i) == 0 {
        *ilines |= i;
        ioregs[RI_IF] |= i;
        cpu.irq_take = cpu.ime && (ioregs[RI_IF] & cpu.ie) != 0;
        if (cpu.ie & i) != 0 {
            cpu.halted = false;
        }
    }
}

#[inline(always)]
fn pad_refresh_fields(
    ioregs: &mut [u8; 256],
    pad: u8,
    ilines: &mut u8,
    cpu: &mut crate::Cpu,
) {
    let oldp1 = ioregs[RI_P1];
    let mut p1 = oldp1 & 0x30;
    p1 |= 0xC0;
    if p1 & 0x10 == 0 {
        p1 |= pad & 0x0F;
    }
    if p1 & 0x20 == 0 {
        p1 |= pad >> 4;
    }
    p1 ^= 0x0F;
    ioregs[RI_P1] = p1;
    if oldp1 & !p1 & 0x0F != 0 {
        hw_interrupt_fields(ilines, ioregs, cpu, IF_PAD, true);
        hw_interrupt_fields(ilines, ioregs, cpu, IF_PAD, false);
    }
}

/// One second of the cartridge clock, in 2 MHz cycles.
const RTC_SECOND: i32 = 1 << 21;

/// Advances the divider and timer by `mcycles` CPU machine cycles. Both are
/// clocked from the CPU clock, so they tick twice as fast in double-speed mode.
#[inline(always)]
pub(crate) fn timer_advance(gb: &mut Gnuboy, cpu: &mut crate::Cpu, mcycles: i32) {
    let div = cpu.div + (mcycles << 2);
    let d = (div >> 8) as u8;
    if d != 0 {
        gb.ioregs[RI_DIV] = gb.ioregs[RI_DIV].wrapping_add(d);
        cpu.div = div & 0xff;
    } else {
        cpu.div = div;
    }

    let shift = cpu.timer_shift;
    if shift != 0 {
        let t = cpu.timer + (mcycles << shift);
        if t >= 512 {
            let mut tima = gb.ioregs[RI_TIMA] as i32 + (t >> 9);
            cpu.timer = t & 0x1ff;
            if tima >= 256 {
                hw_interrupt_fields(&mut gb.ilines, &mut gb.ioregs, cpu, IF_TIMER, true);
                hw_interrupt_fields(&mut gb.ilines, &mut gb.ioregs, cpu, IF_TIMER, false);
                tima = gb.ioregs[RI_TMA] as i32;
            }
            gb.ioregs[RI_TIMA] = tima as u8;
        } else {
            cpu.timer = t;
        }
    }
}

/// Advances the serial shift clock by `mcycles` CPU machine cycles; it too
/// runs from the CPU clock and doubles in double-speed mode.
#[inline(always)]
pub(crate) fn serial_advance(gb: &mut Gnuboy, cpu: &mut crate::Cpu, mcycles: i32) {
    if gb.serial > 0 {
        gb.serial -= mcycles << 1;
        if gb.serial <= 0 {
            gb.ioregs[RI_SB] = 0xFF;
            gb.ioregs[RI_SC] &= 0x7f;
            gb.serial = 0;
            hw_interrupt_fields(&mut gb.ilines, &mut gb.ioregs, cpu, IF_SERIAL, true);
            hw_interrupt_fields(&mut gb.ilines, &mut gb.ioregs, cpu, IF_SERIAL, false);
        }
    }
}

impl Gnuboy {
    /// Applies hardware time up to `target` half-dot units from the start of
    /// the current `cpu_emulate` call and schedules the next event.
    #[inline(never)]
    pub(crate) fn hw_sync(&mut self, cpu: &mut crate::Cpu, target: i32) {
        let delta = target - self.hw_synced;
        if delta > 0 {
            self.hw_synced = target;
            let mcycles = if cpu.double_speed { delta } else { delta >> 1 };
            timer_advance(self, cpu, mcycles);
            serial_advance(self, cpu, mcycles);
            self.lcd_emulate(cpu, delta);
            self.snd.cycles += delta << 8;
            self.rtc_advance(delta);
        }
        self.hw_schedule(cpu);
    }

    /// Records when the next CPU-visible hardware event (LCD state change,
    /// timer overflow or serial completion) falls due, in half-dots from the
    /// last sync.
    #[inline(always)]
    pub(crate) fn hw_schedule(&mut self, cpu: &crate::Cpu) {
        let mut d: i32 = 1 << 28;
        // Half-dot units per CPU machine cycle: 2 in normal speed, 1 in double.
        let mshift = if cpu.double_speed { 0 } else { 1 };
        if (self.ioregs[RI_LCDC] & 0x80 != 0 || (self.hdma & 0x80) != 0)
            && self.lcd_cycles > 0
            && self.lcd_cycles < d
        {
            d = self.lcd_cycles;
        }
        let shift = cpu.timer_shift;
        if shift != 0 {
            let units =
                (512 - cpu.timer) + (255 - self.ioregs[RI_TIMA] as i32) * 512;
            // The timer counts per CPU machine cycle: 1 << shift units each.
            let step_log = shift - mshift;
            let hd = (units + (1 << step_log) - 1) >> step_log;
            if hd < d {
                d = hd;
            }
        }
        if self.serial > 0 {
            // The serial counter loses 2 per CPU machine cycle.
            let w = self.serial >> (1 - mshift);
            if w < d {
                d = w;
            }
        }
        self.hw_event = self.hw_synced + d;
    }

    // The map entries are stored pre-biased by the page's base address, as in
    // gnuboy's C core: a mapped access is p[a] with the full 16-bit address, so
    // the hot path needs no page-offset mask.
    #[inline(always)]
    pub(crate) fn readb(&mut self, cpu: &mut crate::Cpu, a: u16) -> u8 {
        let p = self.rmap[(a >> 12) as usize];
        if p.is_null() {
            self.hw_read(cpu, a)
        } else {
            unsafe { *p.add(a as usize) }
        }
    }

    #[inline(always)]
    pub(crate) fn writeb(&mut self, cpu: &mut crate::Cpu, a: u16, b: u8) {
        let p = self.wmap[(a >> 12) as usize];
        if p.is_null() {
            self.hw_write(cpu, a, b);
        } else {
            unsafe {
                *p.add(a as usize) = b;
            }
        }
    }

    #[inline(always)]
    pub(crate) fn readw(&mut self, cpu: &mut crate::Cpu, a: u16) -> u16 {
        let p = self.rmap[(a >> 12) as usize];
        if (a & 0x0FFF) == 0x0FFF || p.is_null() {
            let lo = self.readb(cpu, a) as u16;
            let hi = self.readb(cpu, a.wrapping_add(1)) as u16;
            lo | (hi << 8)
        } else {
            unsafe { (p.add(a as usize) as *const u16).read_unaligned() }
        }
    }

    #[inline(always)]
    pub(crate) fn writew(&mut self, cpu: &mut crate::Cpu, a: u16, w: u16) {
        let p = self.wmap[(a >> 12) as usize];
        if (a & 0x0FFF) == 0x0FFF || p.is_null() {
            self.writeb(cpu, a, w as u8);
            self.writeb(cpu, a.wrapping_add(1), (w >> 8) as u8);
        } else {
            unsafe {
                (p.add(a as usize) as *mut u16).write_unaligned(w);
            }
        }
    }

    pub(crate) fn hw_interrupt(&mut self, i: u8, level: bool) {
        let Self { ilines, ioregs, cpu, .. } = self;
        hw_interrupt_fields(ilines, ioregs, cpu, i, level);
    }

    fn rtc_latch(&mut self, b: u8) {
        let bi = b as i32;
        if ((self.cart.rtc.latch ^ bi) & bi & 1) != 0 {
            self.cart.rtc.regs[0] = self.cart.rtc.s;
            self.cart.rtc.regs[1] = self.cart.rtc.m;
            self.cart.rtc.regs[2] = self.cart.rtc.h;
            self.cart.rtc.regs[3] = self.cart.rtc.d & 0xFF;
            self.cart.rtc.regs[4] = ((self.cart.rtc.d >> 8) & 1)
                | (self.cart.rtc.flags & 0xC0);
        }
        self.cart.rtc.latch = bi & 1;
    }

    fn rtc_write(&mut self, b: u8) {
        let rtc = &mut self.cart.rtc;
        let v = b as i32;
        match rtc.sel & 0xf {
            0x8 => {
                rtc.s = v & 0x3F;
                rtc.ticks = 0;
                rtc.regs[0] = rtc.s;
            }
            0x9 => {
                rtc.m = v & 0x3F;
                rtc.regs[1] = rtc.m;
            }
            0xA => {
                rtc.h = v & 0x1F;
                rtc.regs[2] = rtc.h;
            }
            0xB => {
                rtc.d = (rtc.d & 0x100) | (v & 0xFF);
                rtc.regs[3] = v & 0xFF;
            }
            0xC => {
                rtc.d = (rtc.d & 0xFF) | ((v & 1) << 8);
                rtc.flags = v & 0xC0;
                rtc.regs[4] = v & 0xC1;
            }
            _ => {}
        }
        rtc.dirty = 1;
    }

    /// Runs the cartridge clock for `cycles` at 2 MHz. It has its own crystal,
    /// so it keeps going while the LCD is off.
    #[inline(always)]
    pub(crate) fn rtc_advance(&mut self, cycles: i32) {
        if self.cart.has_rtc {
            self.rtc_tick(cycles);
        }
    }

    #[inline(never)]
    fn rtc_tick(&mut self, cycles: i32) {
        let rtc = &mut self.cart.rtc;
        if (rtc.flags & 0x40) != 0 {
            return;
        }
        rtc.ticks += cycles;
        if rtc.ticks < RTC_SECOND {
            return;
        }
        rtc.ticks -= RTC_SECOND;
        // The counters are 6, 6 and 5 bits wide and carry only on reaching 60,
        // 60 and 24. A game can write a larger value, which then counts up to
        // the width of the register and wraps without a carry.
        rtc.s = (rtc.s + 1) & 0x3F;
        if rtc.s != 60 {
            return;
        }
        rtc.s = 0;
        rtc.m = (rtc.m + 1) & 0x3F;
        if rtc.m != 60 {
            return;
        }
        rtc.m = 0;
        rtc.h = (rtc.h + 1) & 0x1F;
        if rtc.h != 24 {
            return;
        }
        rtc.h = 0;
        rtc.d += 1;
        if rtc.d >= 512 {
            rtc.d = 0;
            rtc.flags |= 0x80;
        }
    }

    fn hw_dma(&mut self, cpu: &mut crate::Cpu, b: u8) {
        let mut a = (b as u16) << 8;
        for i in 0..160 {
            let v = self.readb(cpu, a);
            self.oam[i] = v;
            a = a.wrapping_add(1);
        }
    }

    fn hw_hdma(&mut self, cpu: &mut crate::Cpu, c: u8) {
        if ((self.hdma as u8) | c) & 0x80 != 0 {
            self.hdma = c as i32;
            self.ioregs[RI_HDMA5] = c & 0x7f;
            return;
        }

        let mut src = ((self.ioregs[RI_HDMA1] as usize) << 8)
            | (self.ioregs[RI_HDMA2] as usize & 0xF0);
        let mut dst = 0x8000
            | ((self.ioregs[RI_HDMA3] as usize & 0x1F) << 8)
            | (self.ioregs[RI_HDMA4] as usize & 0xF0);
        let mut cnt = (c as usize + 1) << 4;

        while cnt > 0 {
            cnt -= 1;
            let v = self.readb(cpu, src as u16);
            self.writeb(cpu, dst as u16, v);
            src += 1;
            dst += 1;
        }

        self.ioregs[RI_HDMA1] = (src >> 8) as u8;
        self.ioregs[RI_HDMA2] = (src & 0xF0) as u8;
        self.ioregs[RI_HDMA3] = ((dst >> 8) & 0x1F) as u8;
        self.ioregs[RI_HDMA4] = (dst & 0xF0) as u8;
        self.ioregs[RI_HDMA5] = 0xFF;
    }

    pub(crate) fn hw_hdma_cont(&mut self, cpu: &mut crate::Cpu) {
        let mut src = ((self.ioregs[RI_HDMA1] as usize) << 8)
            | (self.ioregs[RI_HDMA2] as usize & 0xF0);
        let mut dst = 0x8000
            | ((self.ioregs[RI_HDMA3] as usize & 0x1F) << 8)
            | (self.ioregs[RI_HDMA4] as usize & 0xF0);
        let mut cnt = 16;

        while cnt > 0 {
            cnt -= 1;
            let v = self.readb(cpu, src as u16);
            self.writeb(cpu, dst as u16, v);
            src += 1;
            dst += 1;
        }

        self.ioregs[RI_HDMA1] = (src >> 8) as u8;
        self.ioregs[RI_HDMA2] = (src & 0xF0) as u8;
        self.ioregs[RI_HDMA3] = ((dst >> 8) & 0x1F) as u8;
        self.ioregs[RI_HDMA4] = (dst & 0xF0) as u8;
        let h5 = self.ioregs[RI_HDMA5].wrapping_sub(1);
        self.ioregs[RI_HDMA5] = h5;
        self.hdma = self.hdma.wrapping_sub(1);
    }

    fn pad_refresh(&mut self, cpu: &mut crate::Cpu) {
        pad_refresh_fields(&mut self.ioregs, self.pad, &mut self.ilines, cpu);
    }

    pub(crate) fn hw_setpad(&mut self, new_pad: u8) {
        self.pad = new_pad;
        let Self { ioregs, ilines, cpu, pad, .. } = self;
        pad_refresh_fields(ioregs, *pad, ilines, cpu);
    }

    pub(crate) fn hw_reset(&mut self, hard: bool) {
        self.ilines = 0;
        self.serial = 0;
        self.hdma = 0;
        self.pad = 0;

        // Unconnected registers and bits read as 1.
        self.ioregs = [0xFF; 256];
        self.ioregs[RI_P1] = 0xCF;
        self.ioregs[RI_SB..=RI_TMA].fill(0);
        self.ioregs[RI_DIV] = if self.is_cgb() { 0x1E } else { 0xAB };
        self.ioregs[RI_SC] = if self.is_cgb() { 0x7C } else { 0x7E };
        self.ioregs[0x03] = 0xFF;
        self.ioregs[RI_TAC] = 0xF8;
        self.ioregs[RI_IF] = 0xE1;
        self.ioregs[0x10..RI_LCDC].fill(0);
        self.ioregs[RI_STAT] = 0x80;
        self.ioregs[RI_SCY..=RI_LYC].fill(0);
        self.ioregs[RI_WY..=RI_WX].fill(0);
        if self.is_cgb() {
            self.ioregs[RI_KEY1] = 0x7E;
            self.ioregs[RI_HDMA1..=RI_HDMA4].fill(0);
            self.ioregs[RI_BCPS..=RI_OCPD].fill(0);
        }
        self.ioregs[0x80..].fill(0);
        self.cpu.ie = 0;
        self.cpu.irq_take = false;
        self.cpu.timer_shift = 0;
        self.ioregs[RI_LCDC] = 0x91;
        self.ioregs[RI_BGP] = 0xFC;
        self.ioregs[RI_OBP0] = 0xFF;
        self.ioregs[RI_OBP1] = 0xFF;
        if self.is_cgb() {
            self.ioregs[RI_SVBK] = 0xF9;
            self.ioregs[RI_VBK] = 0xFE;
        }

        if hard {
            self.wram.fill(0xFF);
            self.ram.fill(0xFF);
            self.cart.rtc = Rtc::default();
        }

        self.rmap = [core::ptr::null(); 16];
        self.wmap = [core::ptr::null_mut(); 16];

        self.cart.sram_dirty = 0;
        self.cart.bankmode = 0;
        self.cart.rombank = 1;
        self.cart.rambank = 0;
        self.cart.enableram = 0;
        self.hw_updatemap();
    }

    pub(crate) fn hw_vblank(&mut self) {
        self.frames = self.frames.wrapping_add(1);
        self.sound_emulate();
    }

    /// The video RAM bank seen at 0x8000. A Game Boy has one bank and no
    /// register for it.
    fn vram_bank(&self) -> usize {
        if self.is_cgb() {
            (self.ioregs[RI_VBK] & 1) as usize
        } else {
            0
        }
    }

    /// The work RAM bank seen at 0xD000. A Game Boy always has bank 1 there.
    fn wram_bank(&self) -> usize {
        if self.is_cgb() {
            core::cmp::max(self.ioregs[RI_SVBK] & 7, 1) as usize
        } else {
            1
        }
    }

    /// The ROM banks seen at 0x0000 and 0x4000.
    ///
    /// On MBC1 `rombank` is the 5-bit register with the 2-bit one above it, and
    /// in mode 1 the 2-bit register also applies to 0x0000. A multi-game
    /// cartridge leaves out the 5-bit register's top line.
    fn rom_banks(&self) -> (usize, usize) {
        let cart = &self.cart;
        let mask = cart.romsize - 1;
        let (mut low, mut high) = (0, cart.rombank);
        if cart.mbc == MBC_MBC1 {
            if cart.bankmode != 0 {
                low = high & 0x60;
            }
            if cart.multicart {
                low >>= 1;
                high = (high & 0x60) >> 1 | high & 0x0F;
            }
        }
        ((low & mask) as usize, (high & mask) as usize)
    }

    pub(crate) fn hw_updatemap(&mut self) {
        self.rmap = [core::ptr::null(); 16];
        self.wmap = [core::ptr::null_mut(); 16];

        if self.rom.is_empty() || self.cart.romsize == 0 {
            return;
        }

        let rom = self.rom.as_ptr();
        let (low, rombank) = self.rom_banks();

        // Bank 0 (0x0000-0x3FFF), four pages sharing the bank base.
        let lowptr = unsafe { rom.add(low * 0x4000) };
        for i in 0..4 {
            self.rmap[i] = lowptr;
        }

        // Switchable ROM bank (0x4000-0x7FFF).
        let bankptr = unsafe { rom.add(rombank * 0x4000) };
        let biased = bankptr.wrapping_sub(0x4000);
        for i in 4..8 {
            self.rmap[i] = biased;
        }

        // Video RAM (0x8000-0x9FFF).
        let vbank = self.vram_bank();
        let vptr = unsafe { self.vram.as_mut_ptr().add(vbank * 0x2000) };
        let vbiased = vptr.wrapping_sub(0x8000);
        self.rmap[8] = vbiased as *const u8;
        self.rmap[9] = vbiased as *const u8;
        self.wmap[8] = vbiased;
        self.wmap[9] = vbiased;

        // Cartridge RAM (0xA000-0xBFFF) always goes through hw_read/hw_write.

        // Work RAM bank 0 (0xC000-0xCFFF) and its echo (0xE000-0xEFFF).
        let wptr = self.wram.as_mut_ptr();
        let wc = wptr.wrapping_sub(0xC000);
        let we = wptr.wrapping_sub(0xE000);
        self.rmap[0xC] = wc as *const u8;
        self.wmap[0xC] = wc;
        self.rmap[0xE] = we as *const u8;
        self.wmap[0xE] = we;

        let dptr = unsafe { wptr.add(self.wram_bank() * 0x1000) };
        let wd = dptr.wrapping_sub(0xD000);
        self.rmap[0xD] = wd as *const u8;
        self.wmap[0xD] = wd;
    }

    /// Where cartridge RAM address `a` is in `ram`. MBC2 has 512 cells, which
    /// repeat over the whole area.
    #[inline(always)]
    fn ram_index(&self, a: u16) -> usize {
        if self.cart.mbc == MBC_MBC2 {
            a as usize & 0x1FF
        } else {
            self.cart.rambank as usize * 0x2000 + (a as usize & 0x1FFF)
        }
    }

    fn mbc_write(&mut self, a: u16, mut b: u8) {
        match self.cart.mbc {
            MBC_MBC1 => {
                match a & 0xE000 {
                    0x0000 => self.cart.enableram = ((b & 0x0F) == 0x0A) as i32,
                    0x2000 => {
                        if (b & 0x1F) == 0 {
                            b = 0x01;
                        }
                        self.cart.rombank =
                            (self.cart.rombank & 0x60) | ((b & 0x1F) as u32);
                    }
                    0x4000 => {
                        self.cart.rombank =
                            (self.cart.rombank & 0x1F) | (((b & 3) as u32) << 5);
                    }
                    _ => self.cart.bankmode = (b & 1) as i32,
                }
                // Mode 1 also puts the 2-bit register on the RAM bank lines.
                self.cart.rambank = if self.cart.bankmode != 0 {
                    (self.cart.rombank >> 5) & (self.cart.ramsize - 1)
                } else {
                    0
                };
            }
            // One register range; address line 8 chooses the register.
            MBC_MBC2 if a < 0x4000 => {
                if a & 0x0100 == 0 {
                    self.cart.enableram = ((b & 0x0F) == 0x0A) as i32;
                } else {
                    self.cart.rombank = core::cmp::max(b & 0x0F, 1) as u32;
                }
            }
            MBC_HUC3 | MBC_MBC3 => match a & 0xE000 {
                0x0000 => self.cart.enableram = ((b & 0x0F) == 0x0A) as i32,
                0x2000 => {
                    self.cart.rombank =
                        (b as u32) & (self.cart.romsize - 1);
                    if self.cart.rombank == 0 {
                        self.cart.rombank = 1;
                    }
                }
                0x4000 => {
                    self.cart.rtc.sel = (b & 0x0f) as i32;
                    self.cart.rambank =
                        (b as u32) & 0x07 & (self.cart.ramsize - 1);
                }
                0x6000 => self.rtc_latch(b),
                _ => {}
            },
            MBC_MBC5 => match a & 0x7000 {
                0x0000 | 0x1000 => self.cart.enableram = ((b & 0x0F) == 0x0A) as i32,
                0x2000 => {
                    self.cart.rombank = (self.cart.rombank & 0x100) | (b as u32);
                }
                0x3000 => {
                    self.cart.rombank = (self.cart.rombank & 0xFF)
                        | (((b & 1) as u32) << 8);
                }
                0x4000 | 0x5000 => {
                    let mask = if self.cart.has_rumble { 0x7 } else { 0xF };
                    self.cart.rambank =
                        ((b & mask) as u32) & (self.cart.ramsize - 1);
                }
                _ => {}
            },
            MBC_HUC1 => match a & 0xE000 {
                0x0000 => self.cart.enableram = ((b & 0x0F) == 0x0A) as i32,
                0x2000 => {
                    if (b & 0x1F) == 0 {
                        b = 0x01;
                    }
                    self.cart.rombank =
                        (self.cart.rombank & 0x60) | ((b & 0x1F) as u32);
                }
                0x4000 => {
                    if self.cart.bankmode != 0 {
                        self.cart.rambank =
                            ((b & 0x03) as u32) & (self.cart.ramsize - 1);
                    } else {
                        self.cart.rombank =
                            (self.cart.rombank & 0x1F) | (((b & 3) as u32) << 5);
                    }
                }
                0x6000 => self.cart.bankmode = (b & 1) as i32,
                _ => {}
            },
            _ => {}
        }

        self.hw_updatemap();
    }

    pub(crate) fn hw_write(&mut self, cpu: &mut crate::Cpu, a: u16, b: u8) {
        // The high I/O page is the common unmapped write; route it before the
        // region switch so LDH writes skip the memory-map dispatch.
        if a >= 0xFF00 {
            if a >= 0xFF80 {
                if a <= 0xFFFE {
                    self.ioregs[(a & 0xFF) as usize] = b;
                } else {
                    self.hw_write_reg(cpu, a, b);
                }
            } else if a >= 0xFF10 && a <= 0xFF3F {
                self.sound_write(cpu, (a & 0xFF) as u8, b);
            } else {
                self.hw_write_reg(cpu, a, b);
            }
            return;
        }
        match a & 0xE000 {
            0x0000 | 0x2000 | 0x4000 | 0x6000 => {
                if self.cart.has_rtc {
                    self.hw_sync(cpu, self.hw_pending);
                }
                self.mbc_write(a, b);
            }
            0x8000 => {
                let idx = self.vram_bank() * 0x2000 + (a as usize & 0x1FFF);
                self.vram[idx] = b;
            }
            0xA000 => {
                if self.cart.enableram == 0 {
                    return;
                }
                if matches!(self.cart.rtc.sel & 0xf, 0x8..=0xC) {
                    self.hw_sync(cpu, self.hw_pending);
                    self.rtc_write(b);
                } else {
                    let idx = self.ram_index(a);
                    if self.ram[idx] != b {
                        self.ram[idx] = b;
                        self.cart.sram_dirty |= 1 << self.cart.rambank;
                    }
                }
            }
            0xC000 => {
                let bank = if (a & 0xF000) == 0xC000 {
                    0usize
                } else {
                    self.wram_bank()
                };
                let idx = bank * 0x1000 + (a as usize & 0x0FFF);
                self.wram[idx] = b;
            }
            _ => {
                // 0xE000..0xFEFF (the 0xFF00 page is handled above)
                if a < 0xFE00 {
                    let bank = ((a >> 12) & 1) as usize;
                    let idx = bank * 0x1000 + (a as usize & 0x0FFF);
                    self.wram[idx] = b;
                } else if (a & 0xFF00) == 0xFE00 && a < 0xFEA0 {
                    self.oam[(a & 0xFF) as usize] = b;
                }
            }
        }
    }

    /// Whether reading I/O register `reg` must first bring the hardware up
    /// to the current instruction. Between scheduled events only the divider
    /// and the timer counter move; every other register changes at an event.
    #[inline(always)]
    fn io_needs_sync(&self, reg: u8) -> bool {
        self.hw_pending >= self.hw_event || reg == RI_DIV as u8 || reg == RI_TIMA as u8
    }

    /// A write to a CGB palette index or data register.
    fn pal_write(&mut self, r: usize, b: u8) {
        let (ps, base) = if r <= RI_BCPD { (RI_BCPS, 0) } else { (RI_OCPS, 64) };
        if r == ps {
            self.ioregs[ps] = b & 0xBF;
            self.ioregs[ps + 1] = self.pal[base + (b & 0x3F) as usize];
        } else {
            let idx = base + (self.ioregs[ps] & 0x3F) as usize;
            self.pal[idx] = b;
            self.lcd_pal_dirty();
            if self.ioregs[ps] & 0x80 != 0 {
                self.ioregs[ps] = (self.ioregs[ps] + 1) & 0xBF;
            }
            // Reading the data register returns palette memory at the index
            // now selected, which after an auto-increment is the next byte.
            self.ioregs[ps + 1] = self.pal[base + (self.ioregs[ps] & 0x3F) as usize];
        }
    }

    fn hw_write_reg(&mut self, cpu: &mut crate::Cpu, a: u16, b: u8) {
        let r = (a & 0xFF) as usize;
        // Palette writes change nothing the scheduler tracks; with no event
        // due they apply directly, as a later sync renders the same lines.
        if (r == RI_BCPS || r == RI_BCPD || r == RI_OCPS || r == RI_OCPD)
            && self.hw_pending < self.hw_event
            && self.is_cgb()
        {
            self.pal_write(r, b);
            return;
        }
        // Register writes take effect in the instruction's last machine
        // cycle, so first bring the hardware up to that point.
        self.hw_sync(cpu, self.hw_pending);
        {
            let r = (a & 0xFF) as usize;
            match r {
                        RI_P1 => {
                            self.ioregs[r] = b;
                            self.pad_refresh(cpu);
                        }
                        RI_SB => self.ioregs[r] = b,
                        RI_SC => {
                            if (b & 0x81) == 0x81 {
                                self.serial = 1952;
                            } else {
                                self.serial = 0;
                            }
                            self.ioregs[r] = b | if self.is_cgb() { 0x7C } else { 0x7E };
                        }
                        RI_DIV => {
                            // The timer counts the same clock divider.
                            self.ioregs[r] = 0;
                            cpu.div = 0;
                            cpu.timer = 0;
                        }
                        RI_TIMA | RI_TMA => self.ioregs[r] = b,
                        RI_TAC => {
                            self.ioregs[r] = b | 0xF8;
                            cpu.timer_shift = if b & 0x04 != 0 {
                                (((0i32.wrapping_sub(b as i32)) & 3) << 1) + 1
                            } else {
                                0
                            };
                        }
                        RI_IF => {
                            self.ioregs[r] = b | 0xE0;
                            cpu.irq_take = cpu.ime && (self.ioregs[r] & cpu.ie) != 0;
                        }
                        RI_LCDC => self.lcd_lcdc_change(cpu, b),
                        RI_STAT => {
                            self.ioregs[r] =
                                0x80 | (self.ioregs[r] & 0x07) | (b & 0x78);
                            if !self.is_cgb() && (self.ioregs[r] & 2) == 0 {
                                hw_interrupt_fields(
                                    &mut self.ilines,
                                    &mut self.ioregs,
                                    cpu,
                                    IF_STAT,
                                    true,
                                );
                            }
                            self.lcd_stat_trigger(cpu);
                        }
                        RI_SCY | RI_SCX => self.ioregs[r] = b,
                        RI_LYC => {
                            self.ioregs[r] = b;
                            self.lcd_stat_trigger(cpu);
                        }
                        RI_DMA => self.hw_dma(cpu, b),
                        RI_BGP | RI_OBP0 | RI_OBP1 => {
                            if self.ioregs[r] != b {
                                self.ioregs[r] = b;
                                self.lcd_pal_dirty();
                            }
                        }
                        RI_WY | RI_WX => self.ioregs[r] = b,
                        RI_BIOS => {
                            self.ioregs[r] = b;
                            self.hw_updatemap();
                        }
                        RI_IE => {
                            let v = b & 0x1F;
                            self.ioregs[r] = b;
                            cpu.ie = v;
                            cpu.irq_take = cpu.ime && (self.ioregs[RI_IF] & v) != 0;
                        }
                        _ => {
                            if !self.is_cgb() {
                                return;
                            }
                            match r {
                                RI_KEY1 => {
                                    self.ioregs[r] =
                                        0x7E | (self.ioregs[r] & 0x80) | (b & 0x01);
                                }
                                RI_VBK => {
                                    self.ioregs[r] = b | 0xFE;
                                    self.hw_updatemap();
                                }
                                RI_HDMA1 | RI_HDMA2 | RI_HDMA3 | RI_HDMA4 => {
                                    self.ioregs[r] = b;
                                }
                                RI_HDMA5 => self.hw_hdma(cpu, b),
                                RI_BCPS | RI_BCPD | RI_OCPS | RI_OCPD => self.pal_write(r, b),
                                RI_SVBK => {
                                    self.ioregs[r] = b | 0xF8;
                                    self.hw_updatemap();
                                }
                                _ => {}
                            }
                        }
                    }
                }
            self.hw_schedule(cpu);
        }

    /// Reads an I/O register by its low byte without going through the page
    /// map or the region switch; the LDH instructions always address 0xFF00+.
    #[inline(always)]
    pub(crate) fn read_io(&mut self, cpu: &mut crate::Cpu, reg: u8) -> u8 {
        if reg >= 0x10 && reg <= 0x3F {
            return self.sound_read(cpu, reg);
        }
        if reg < 0x80 && self.io_needs_sync(reg) {
            self.hw_sync(cpu, self.hw_pending);
        }
        self.ioregs[reg as usize]
    }

    /// Writes an I/O register by its low byte, keeping the register side
    /// effects of `hw_write` while bypassing the page map.
    #[inline(always)]
    pub(crate) fn write_io(&mut self, cpu: &mut crate::Cpu, reg: u8, b: u8) {
        if reg >= 0x10 && reg <= 0x3F {
            self.sound_write(cpu, reg, b);
        } else if reg >= 0x80 && reg < 0xFF {
            self.ioregs[reg as usize] = b;
        } else {
            self.hw_write_reg(cpu, 0xFF00 | reg as u16, b);
        }
    }

    pub(crate) fn hw_read(&mut self, cpu: &mut crate::Cpu, a: u16) -> u8 {
        // The high I/O page is the common unmapped read (LDH instructions); it
        // is all ioregs except the sound-register side effect, so handle it
        // before the region switch.
        if a >= 0xFF00 {
            if a >= 0xFF80 {
                return self.ioregs[(a & 0xFF) as usize];
            }
            if a >= 0xFF10 && a <= 0xFF3F {
                return self.sound_read(cpu, (a & 0xFF) as u8);
            }
            if self.io_needs_sync((a & 0xFF) as u8) {
                self.hw_sync(cpu, self.hw_pending);
            }
            return self.ioregs[(a & 0xFF) as usize];
        }
        match a & 0xE000 {
            0x0000 | 0x2000 => self.rom[self.rom_banks().0 * 0x4000 + (a & 0x3FFF) as usize],
            0x4000 | 0x6000 => {
                let bank = self.rom_banks().1;
                self.rom[bank * 0x4000 + (a & 0x3FFF) as usize]
            }
            0x8000 => {
                self.vram[self.vram_bank() * 0x2000 + (a & 0x1FFF) as usize]
            }
            0xA000 => {
                if self.cart.enableram == 0 {
                    return 0xFF;
                }
                if matches!(self.cart.rtc.sel & 0xf, 0x8..=0xC) {
                    self.hw_sync(cpu, self.hw_pending);
                    return self.cart.rtc.regs[(self.cart.rtc.sel & 7) as usize] as u8;
                }
                let v = self.ram[self.ram_index(a)];
                // MBC2 has 4-bit RAM; the upper data lines float high.
                if self.cart.mbc == MBC_MBC2 { v | 0xF0 } else { v }
            }
            0xC000 => {
                let bank = if (a & 0xF000) == 0xC000 {
                    0usize
                } else {
                    self.wram_bank()
                };
                self.wram[bank * 0x1000 + (a & 0x0FFF) as usize]
            }
            _ => {
                if a < 0xFE00 {
                    let bank = ((a >> 12) & 1) as usize;
                    return self.wram[bank * 0x1000 + (a as usize & 0x0FFF)];
                }
                if (a & 0xFF00) == 0xFE00 {
                    return if a < 0xFEA0 {
                        self.oam[(a & 0xFF) as usize]
                    } else {
                        0xFF
                    };
                }
                0xFF
            }
        }
    }
}

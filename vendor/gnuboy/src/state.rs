//! One-slot emulator savestate: a flat little-endian serialization of the
//! cartridge mapper, CPU, memories, PPU/OAM/palette state, APU and RTC.
//!
//! The ROM itself is not stored; a state only loads into the same cartridge
//! (checked by ROM length and header name). Frame buffers are not stored either,
//! because the next frame redraws them from the restored PPU state.

use crate::*;
use alloc::vec::Vec;

const MAGIC: &[u8; 4] = b"EGBS";
const VERSION: u32 = 2;

struct W {
    b: Vec<u8>,
}

impl W {
    #[inline(never)]
    fn new() -> Self {
        W { b: Vec::with_capacity(96 * 1024) }
    }
    #[inline(never)]
    fn u8(&mut self, v: u8) {
        self.b.push(v);
    }
    #[inline(never)]
    fn bool(&mut self, v: bool) {
        self.b.push(v as u8);
    }
    #[inline(never)]
    fn u16(&mut self, v: u16) {
        self.b.extend_from_slice(&v.to_le_bytes());
    }
    #[inline(never)]
    fn u32(&mut self, v: u32) {
        self.b.extend_from_slice(&v.to_le_bytes());
    }
    #[inline(never)]
    fn i32(&mut self, v: i32) {
        self.b.extend_from_slice(&v.to_le_bytes());
    }
    #[inline(never)]
    fn raw(&mut self, v: &[u8]) {
        self.b.extend_from_slice(v);
    }
}

struct R<'a> {
    d: &'a [u8],
    p: usize,
}

impl<'a> R<'a> {
    #[inline(never)]
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if n > self.d.len().saturating_sub(self.p) {
            return None;
        }
        let s = &self.d[self.p..self.p + n];
        self.p += n;
        Some(s)
    }
    #[inline(never)]
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|s| s[0])
    }
    #[inline(never)]
    fn bool(&mut self) -> Option<bool> {
        self.u8().map(|v| v != 0)
    }
    #[inline(never)]
    fn u16(&mut self) -> Option<u16> {
        let s = self.take(2)?;
        Some(u16::from_le_bytes([s[0], s[1]]))
    }
    #[inline(never)]
    fn u32(&mut self) -> Option<u32> {
        let s = self.take(4)?;
        Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    #[inline(never)]
    fn i32(&mut self) -> Option<i32> {
        self.u32().map(|v| v as i32)
    }
    #[inline(never)]
    fn raw_into(&mut self, dst: &mut [u8]) -> Option<()> {
        let s = self.take(dst.len())?;
        dst.copy_from_slice(s);
        Some(())
    }
    #[inline(never)]
    fn done(&self) -> bool {
        self.p == self.d.len()
    }
}

impl Gnuboy {
    /// Serializes the complete live emulator state for the single savestate
    /// slot. The ROM and frame buffers are left out; the cartridge is
    /// identified by ROM length and header name and must match on load.
    pub fn save_state(&self) -> Vec<u8> {
        let mut w = W::new();
        w.raw(MAGIC);
        w.u32(VERSION);
        w.u32(self.rom.len() as u32);
        w.raw(&self.cart.name);

        w.raw(&self.cpu.r8);
        w.u8(self.cpu.f);
        w.u8(self.cpu.ie);
        w.bool(self.cpu.ime);
        w.bool(self.cpu.ima);
        w.bool(self.cpu.halted);
        w.bool(self.cpu.double_speed);
        w.u16(self.cpu.pc);
        w.u16(self.cpu.sp);
        w.i32(self.cpu.timer);
        w.i32(self.cpu.div);

        w.raw(&self.ioregs);

        w.i32(self.lcd_cycles);
        w.i32(0); // was the window's column
        w.i32(self.window_row);
        w.i32(self.serial);
        w.i32(self.hdma);
        w.u32(self.frames);
        w.i32(self.colorize);
        w.i32(0); // was a per-game window correction
        w.u8(self.ilines);
        w.u8(self.pad);
        w.u8(self.hwtype);
        w.bool(self.pal_dirty);
        w.raw(&self.oam);
        w.raw(&self.pal);
        for p in self.palette {
            w.u16(p);
        }
        w.raw(&self.lcd_buf.0);

        w.u32(self.wram.len() as u32);
        w.raw(&self.wram);
        w.u32(self.vram.len() as u32);
        w.raw(&self.vram);
        w.u32(self.ram.len() as u32);
        w.raw(&self.ram);

        let cart = &self.cart;
        w.i32(cart.bankmode);
        w.i32(cart.enableram);
        w.u32(cart.rombank);
        w.u32(cart.rambank);
        w.u32(cart.sram_dirty);
        let rtc = &cart.rtc;
        w.i32(rtc.sel);
        w.i32(rtc.flags);
        w.i32(rtc.latch);
        w.i32(rtc.dirty);
        w.i32(rtc.ticks);
        w.i32(rtc.d);
        w.i32(rtc.h);
        w.i32(rtc.m);
        w.i32(rtc.s);
        for v in rtc.regs {
            w.i32(v);
        }

        w.i32(self.snd.rate);
        w.i32(self.snd.cycles);
        w.raw(&self.snd.wave);
        for ch in &self.snd.ch {
            w.bool(ch.on);
            w.u32(ch.pos);
            w.u16(ch.lfsr7);
            w.u16(ch.lfsr15);
            w.i32(ch.cnt);
            w.i32(ch.encnt);
            w.i32(ch.swcnt);
            w.i32(ch.len);
            w.i32(ch.enlen);
            w.i32(ch.swlen);
            w.i32(ch.swfreq);
            w.i32(ch.freq);
            w.i32(ch.envol);
            w.i32(ch.endir);
        }
        w.b
    }

    /// Replaces the live emulator state from a snapshot made by
    /// [`save_state`](Self::save_state). Returns false and changes nothing
    /// when the data is malformed or belongs to a different cartridge.
    pub fn load_state(&mut self, data: &[u8]) -> bool {
        self.load_state_inner(data).is_some()
    }

    fn load_state_inner(&mut self, data: &[u8]) -> Option<()> {
        let mut r = R { d: data, p: 0 };
        let magic = r.take(4)?;
        let version = r.u32()?;
        if magic != MAGIC || (version != 1 && version != VERSION) {
            return None;
        }
        if r.u32()? as usize != self.rom.len() {
            return None;
        }
        let mut name = [0u8; 17];
        r.raw_into(&mut name)?;
        if name != self.cart.name {
            return None;
        }

        let mut cpu = self.cpu;
        r.raw_into(&mut cpu.r8)?;
        cpu.f = r.u8()?;
        cpu.ie = r.u8()?;
        cpu.ime = r.bool()?;
        cpu.ima = r.bool()?;
        cpu.halted = r.bool()?;
        cpu.double_speed = r.bool()?;
        cpu.pc = r.u16()?;
        cpu.sp = r.u16()?;
        cpu.timer = r.i32()?;
        cpu.div = r.i32()?;

        let mut ioregs = self.ioregs;
        r.raw_into(&mut ioregs)?;
        // Older states do not have the unconnected bits set.
        ioregs[RI_IF] |= 0xE0;
        ioregs[RI_STAT] |= 0x80;
        ioregs[RI_TAC] |= 0xF8;
        cpu.irq_take = cpu.ime && (ioregs[RI_IF] & cpu.ie) != 0;
        cpu.timer_shift = if ioregs[RI_TAC] & 0x04 != 0 {
            (((0i32.wrapping_sub(ioregs[RI_TAC] as i32)) & 3) << 1) + 1
        } else {
            0
        };

        let lcd_cycles = r.i32()?;
        r.i32()?;
        // Older states have WY here. They were taken between frames, and the row
        // is reset before the next one is drawn.
        let window_row = r.i32()?.clamp(-1, GB_HEIGHT as i32);
        let serial = r.i32()?;
        let hdma = r.i32()?;
        let frames = r.u32()?;
        let colorize = r.i32()?;
        r.i32()?;
        let ilines = r.u8()?;
        let pad = r.u8()?;
        let hwtype = r.u8()?;
        let pal_dirty = r.bool()?;
        let mut oam = self.oam;
        r.raw_into(&mut oam)?;
        let mut pal = self.pal;
        r.raw_into(&mut pal)?;
        let mut palette = self.palette;
        for p in palette.iter_mut() {
            *p = r.u16()?;
        }
        let mut lcd_buf = self.lcd_buf.0;
        r.raw_into(&mut lcd_buf)?;

        if r.u32()? as usize != self.wram.len() {
            return None;
        }
        let mut wram = alloc::vec![0u8; self.wram.len()];
        r.raw_into(&mut wram)?;
        if r.u32()? as usize != self.vram.len() {
            return None;
        }
        let mut vram = alloc::vec![0u8; self.vram.len()];
        r.raw_into(&mut vram)?;
        if r.u32()? as usize != self.ram.len() {
            return None;
        }
        let mut ram = alloc::vec![0u8; self.ram.len()];
        r.raw_into(&mut ram)?;

        let bankmode = r.i32()?;
        let enableram = r.i32()?;
        let rombank = r.u32()?;
        let rambank = r.u32()?;
        let sram_dirty = r.u32()?;
        let mut rtc = self.cart.rtc;
        rtc.sel = r.i32()?;
        rtc.flags = r.i32()?;
        rtc.latch = r.i32()?;
        rtc.dirty = r.i32()?;
        rtc.ticks = r.i32()?;
        rtc.d = r.i32()?;
        rtc.h = r.i32()?;
        rtc.m = r.i32()?;
        rtc.s = r.i32()?;
        for v in rtc.regs.iter_mut() {
            *v = r.i32()?;
        }

        let mut snd = sound::Sound::new();
        snd.rate = r.i32()?;
        snd.cycles = r.i32()?;
        r.raw_into(&mut snd.wave)?;
        for ch in snd.ch.iter_mut() {
            ch.on = r.bool()?;
            ch.pos = r.u32()?;
            ch.lfsr7 = r.u16()?;
            ch.lfsr15 = r.u16()?;
            ch.cnt = r.i32()?;
            ch.encnt = r.i32()?;
            ch.swcnt = r.i32()?;
            ch.len = r.i32()?;
            ch.enlen = r.i32()?;
            ch.swlen = r.i32()?;
            ch.swfreq = r.i32()?;
            ch.freq = r.i32()?;
            ch.envol = r.i32()?;
            ch.endir = r.i32()?;
        }
        if !r.done() {
            return None;
        }

        self.cpu = cpu;
        self.ioregs = ioregs;
        self.lcd_cycles = lcd_cycles;
        self.window_row = window_row;
        self.serial = serial;
        self.hdma = hdma;
        self.frames = frames;
        self.colorize = colorize;
        self.ilines = ilines;
        self.pad = pad;
        self.hwtype = hwtype;
        self.pal_dirty = pal_dirty;
        self.oam = oam;
        self.pal = pal;
        self.palette = palette;
        self.lcd_buf = LcdBuf(lcd_buf);
        self.wram = wram;
        self.vram = vram;
        self.ram = ram;
        self.cart.bankmode = bankmode;
        self.cart.enableram = enableram;
        self.cart.rombank = rombank;
        if self.cart.mbc == MBC_MBC1 && bankmode != 0 {
            // Older states have the 2-bit bank register only in `rambank` here.
            self.cart.rombank |= (rambank & 3) << 5;
        }
        self.cart.rambank = rambank;
        self.cart.sram_dirty = sram_dirty;
        self.cart.rtc = rtc;
        self.snd = snd;
        self.palette_slot = None;
        self.lcd_show = LcdShow::On;
        self.hw_updatemap();
        if version == 1 {
            self.sound_legacy_rebuild();
        }
        Some(())
    }
}

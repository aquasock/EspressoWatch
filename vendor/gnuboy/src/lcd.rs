//! Scanline PPU and palette conversion, ported from gnuboy's `lcd.c`.

use crate::*;
use core::mem::MaybeUninit;

const LCD_PAD: usize = 32;

#[derive(Clone, Copy, Default)]
struct Vs {
    v: i32,
    x: i32,
    pat: i32,
    pal: i32,
    pri: i32,
}

/// Reads the two bit-plane bytes for `row` of `tile` from `vram` and returns
/// them together with the tile's horizontal-flip bit.
#[inline(always)]
unsafe fn tile_row(vram: *const u8, tile: i32, row: i32) -> (u8, u8, bool) {
    let off = (((tile & 0x3FF) << 4)
        | if tile & (1 << 11) != 0 {
            (7 - row) << 1
        } else {
            row << 1
        }) as usize;
    (
        *vram.add(off),
        *vram.add(off + 1),
        tile & (1 << 10) != 0,
    )
}

/// Turns four bits into four bytes of 0 or 1, the highest bit first.
#[inline(always)]
const fn spread(nibble: u32) -> u32 {
    (nibble.wrapping_mul(0x0804_0201) >> 3) & 0x0101_0101
}

/// As [`spread`], the lowest bit first: a horizontally flipped tile.
#[inline(always)]
const fn spread_flipped(nibble: u32) -> u32 {
    nibble.wrapping_mul(0x0020_4081) & 0x0101_0101
}

/// Spreads the two pixels' bit planes of every possible tile-row byte into
/// two words of eight bytes of 0 or 1, the first word for the high nibble and
/// the second for the low nibble (or the reverse for a horizontally flipped
/// tile), replaced by a pair of 256-entry tables so drawing a tile is two
/// loads instead of four multiplies.
const fn build_spread(flipped: bool) -> [[u32; 2]; 256] {
    let mut t = [[0u32; 2]; 256];
    let mut i = 0usize;
    while i < 256 {
        let b = i as u32;
        if flipped {
            t[i] = [spread_flipped(b & 15), spread_flipped(b >> 4 & 15)];
        } else {
            t[i] = [spread(b >> 4 & 15), spread(b & 15)];
        }
        i += 1;
    }
    t
}
static SPREAD_PLAIN: [[u32; 2]; 256] = build_spread(false);
static SPREAD_FLIP: [[u32; 2]; 256] = build_spread(true);

/// Where a run of background or window tiles comes from.
struct TileRun {
    vram: *const u8,
    /// LCDC bit 4: tile numbers are unsigned from 0x8000, else signed from 0x9000.
    unsigned: bool,
    /// Offset in VRAM of the 32-tile map row, and the first column to use.
    map: usize,
    col: usize,
    /// Line within the tile.
    row: usize,
    /// Palette bits for a tile without CGB attributes.
    attr: u8,
}

/// Draws `count` whole tiles, eight bytes each, from `dest` on.
///
/// Four pixels at a time: the line renderer used to take one pixel at a time
/// and was over a third of the emulator's work.
#[inline(never)]
unsafe fn draw_tiles<const CGB: bool>(run: &TileRun, dest: *mut u8, count: usize) {
    let map = run.vram.add(run.map);
    // Signed numbers count from 0x9000; with the top bit flipped they are an
    // unsigned offset from 0x8800.
    let (tiles, flip) = if run.unsigned {
        (run.vram.add(run.row * 2), 0u32)
    } else {
        (run.vram.add(0x800 + run.row * 2), 0x80u32)
    };
    // From this line of the tile to the same one counted from the bottom.
    let mirror = 14 - run.row as isize * 4;
    let plain = run.attr as u32 * 0x0101_0101;
    let shift = (dest as usize) & 3;
    let mut dest = dest;
    let mut col = run.col;
    let (mut w0, mut w1) = (0u32, 0u32);
    let mut prev = u32::MAX;

    for _ in 0..count {
        let num = *map.add(col) as u32;
        let attr = if CGB { *map.add(0x2000 + col) as u32 } else { 0 };
        col = (col + 1) & 31;

        // Neighbouring tiles are very often the same one.
        let key = num | attr << 8;
        if key != prev {
            prev = key;
            let mut at = tiles.add(((num ^ flip) as usize) << 4);
            let mut pal = plain;
            if CGB {
                if attr & 0x40 != 0 {
                    at = at.offset(mirror);
                }
                at = at.add(((attr & 0x08) as usize) << 10);
                pal = ((attr & 7) << 2) * 0x0101_0101;
            }
            // Both bit planes; the address is always even.
            let bits = *(at as *const u16) as u32;
            let flip = CGB && attr & 0x20 != 0;
            let t = if flip { &SPREAD_FLIP } else { &SPREAD_PLAIN };
            let p0 = &t[(bits & 0xFF) as usize];
            let p1 = &t[(bits >> 8 & 0xFF) as usize];
            w0 = p0[0] | p1[0] << 1 | pal;
            w1 = p0[1] | p1[1] << 1 | pal;
        }

        if shift == 0 {
            *(dest as *mut u32) = w0;
            *(dest as *mut u32).add(1) = w1;
        } else {
            store_bytes(dest, w0);
            store_bytes(dest.add(4), w1);
        }
        dest = dest.add(8);
    }
}

#[inline(always)]
unsafe fn store_bytes(dest: *mut u8, w: u32) {
    *dest = w as u8;
    *dest.add(1) = (w >> 8) as u8;
    *dest.add(2) = (w >> 16) as u8;
    *dest.add(3) = (w >> 24) as u8;
}

/// Copies one row of pixels to `dst`, a word at a time from any alignment.
///
/// `src` may be read up to three bytes either side of the row.
#[inline(always)]
unsafe fn copy_row(src: *const u8, dst: *mut u8) {
    if dst as usize & 3 != 0 {
        for i in 0..GB_WIDTH {
            *dst.add(i) = *src.add(i);
        }
        return;
    }
    let dst = dst as *mut u32;
    let lead = src as usize & 3;
    let from = src.sub(lead) as *const u32;
    if lead == 0 {
        for i in 0..GB_WIDTH / 4 {
            *dst.add(i) = *from.add(i);
        }
        return;
    }
    let (down, up) = (lead as u32 * 8, 32 - lead as u32 * 8);
    let mut word = *from;
    for i in 0..GB_WIDTH / 4 {
        let next = *from.add(i + 1);
        *dst.add(i) = word >> down | next << up;
        word = next;
    }
}

#[inline(always)]
unsafe fn fill_bytes(dest: *mut u8, val: u8, n: i32) {
    let mut p = dest;
    let mut rem = n;
    while rem > 0 && (p as usize) & 3 != 0 {
        *p = val;
        p = p.add(1);
        rem -= 1;
    }
    let word = (val as u32) * 0x0101_0101;
    while rem >= 4 {
        *(p as *mut u32) = word;
        p = p.add(4);
        rem -= 4;
    }
    while rem > 0 {
        *p = val;
        p = p.add(1);
        rem -= 1;
    }
}

unsafe fn priused(row: *const u8) -> bool {
    let mut i = 0usize;
    while i < 32 {
        if (*row.add(i) & 0x80) != 0 {
            return true;
        }
        i += 1;
    }
    false
}

#[inline(never)]
unsafe fn bg_scan_pri(
    vram1: *const u8,
    pri: *mut u8,
    lcdc: u8,
    wx: i32,
    s: i32,
    t: i32,
    u: i32,
) {
    if wx <= 0 {
        return;
    }
    let mut i = s;
    let mut cnt = wx;
    let mut dest = pri;
    let base = (if lcdc & 0x08 != 0 { 0x1C00 } else { 0x1800 }) + (t << 5);
    let row = vram1.offset(base as isize);

    if !priused(row) {
        fill_bytes(dest, 0, cnt);
        return;
    }

    let n = 8 - u;
    fill_bytes(dest, *row.add((i & 31) as usize) & 128, n);
    i += 1;
    dest = dest.offset(n as isize);
    cnt -= n;

    if cnt <= 0 {
        return;
    }
    while cnt >= 8 {
        fill_bytes(dest, *row.add((i & 31) as usize) & 128, 8);
        i += 1;
        dest = dest.offset(8);
        cnt -= 8;
    }
    fill_bytes(dest, *row.add((i & 31) as usize) & 128, cnt);
}

#[inline(never)]
unsafe fn wnd_scan_pri(
    vram1: *const u8,
    pri: *mut u8,
    lcdc: u8,
    wx: i32,
    wt: i32,
) {
    if wx >= 160 {
        return;
    }
    let mut i = 0i32;
    let mut cnt = 160 - wx;
    let mut dest = pri.offset(wx as isize);
    let base = (if lcdc & 0x40 != 0 { 0x1C00 } else { 0x1800 }) + (wt << 5);
    let row = vram1.offset(base as isize);

    if !priused(row) {
        fill_bytes(dest, 0, cnt);
        return;
    }
    while cnt >= 8 {
        fill_bytes(dest, *row.add(i as usize) & 128, 8);
        i += 1;
        dest = dest.offset(8);
        cnt -= 8;
    }
    fill_bytes(dest, *row.add(i as usize) & 128, cnt);
}

#[inline(never)]
unsafe fn spr_enum(
    oam: *const u8,
    cgb: bool,
    lcdc: u8,
    line: i32,
    vs: *mut Vs,
) -> usize {
    if lcdc & 0x02 == 0 {
        return 0;
    }
    let mut ns = 0usize;
    let height = if lcdc & 0x04 != 0 { 16 } else { 8 };
    for i in 0..40 {
        let p = oam.add(i * 4);
        let y = *p as i32;

        // Negative above the sprite, so one unsigned comparison covers both ends.
        if (line + 16 - y) as u32 >= height {
            continue;
        }

        let xb = *p.add(1) as i32;
        let patb = *p.add(2) as i32;
        let flags = *p.add(3) as i32;
        let x = xb - 8;
        let mut v = line - y + 16;
        let mut pat;
        let pal;
        if cgb {
            pat = patb | ((flags & 0x60) << 5) | ((flags & 0x08) << 6);
            pal = 32 + ((flags & 0x07) << 2);
        } else {
            pat = patb | ((flags & 0x60) << 5);
            pal = 32 + ((flags & 0x10) >> 2);
        }

        if lcdc & 0x04 != 0 {
            pat &= !1;
            if v >= 8 {
                v -= 8;
                pat += 1;
            }
            if flags & 0x40 != 0 {
                pat ^= 1;
            }
        }

        *vs.add(ns) = Vs {
            v,
            x,
            pat,
            pal,
            pri: (flags & 0x80) >> 7,
        };
        ns += 1;
        if ns == 10 {
            break;
        }
    }

    if !cgb {
        let mut sorted = MaybeUninit::<[Vs; 10]>::uninit();
        let sp = sorted.as_mut_ptr() as *mut Vs;
        for i in 0..ns {
            let mut l = 0usize;
            let mut x = (*vs).x;
            for j in 1..ns {
                if (*vs.add(j)).x < x {
                    l = j;
                    x = (*vs.add(j)).x;
                }
            }
            *sp.add(i) = *vs.add(l);
            (*vs.add(l)).x = 160;
        }
        for i in 0..ns {
            *vs.add(i) = *sp.add(i);
        }
    }

    ns
}

#[inline(never)]
unsafe fn spr_scan(
    vs: *const Vs,
    ns: usize,
    cgb: bool,
    vram: *const u8,
    buf: *mut u8,
    pri: *const u8,
) {
    if ns == 0 {
        return;
    }
    // The background under the sprites, copied from a word boundary.
    let mut bgdup_store = MaybeUninit::<[u32; 42]>::uninit();
    let lead = (buf as usize) & 3;
    let from = buf.sub(lead) as *const u32;
    for i in 0..(160 + lead + 3) / 4 {
        *(bgdup_store.as_mut_ptr() as *mut u32).add(i) = *from.add(i);
    }
    let bgdup = (bgdup_store.as_ptr() as *const u8).add(lead);

    let mut remaining = ns;
    let mut idx = ns as isize - 1;
    while remaining > 0 {
        let vs = &*vs.offset(idx);
        let pal = vs.pal;
        let x = vs.x;
        if x >= 160 || x <= -8 {
            remaining -= 1;
            idx -= 1;
            continue;
        }

        let (v0, v1, xflip) = tile_row(vram, vs.pat, vs.v);
        if v0 | v1 == 0 {
            remaining -= 1;
            idx -= 1;
            continue;
        }

        let count = if x < 0 {
            8 + x
        } else if x > 152 {
            160 - x
        } else {
            8
        };
        let (dest, src_off, base_off) = if x < 0 {
            (buf, (-x), 0i32)
        } else {
            (buf.offset(x as isize), 0i32, x)
        };

        let mut k = count;
        while k > 0 {
            k -= 1;
            let p = src_off + k;
            let bit = if xflip { p } else { 7 - p };
            let b = ((v0 >> bit) & 1) | (((v1 >> bit) & 1) << 1);
            let off = (base_off + k) as usize;
            if vs.pri != 0 {
                if b != 0 {
                    if (*bgdup.add(off) & 3) == 0 {
                        *dest.add(k as usize) = (pal | b as i32) as u8;
                    } else {
                        *dest.add(k as usize) = *bgdup.add(off);
                    }
                }
            } else if cgb {
                if b != 0 {
                    if *pri.add(off) == 0 || (*bgdup.add(off) & 3) == 0 {
                        *dest.add(k as usize) = (pal | b as i32) as u8;
                    } else {
                        *dest.add(k as usize) = *bgdup.add(off);
                    }
                }
            } else if b != 0 {
                *dest.add(k as usize) = (pal | b as i32) as u8;
            }
        }

        remaining -= 1;
        idx -= 1;
    }
}

fn set_pal_color(pal: &mut [u8; 128], idx: usize, v: u16) {
    let b = v.to_le_bytes();
    pal[idx * 2] = b[0];
    pal[idx * 2 + 1] = b[1];
}

impl Gnuboy {
    pub(crate) fn lcd_pal_dirty(&mut self) {
        self.pal_dirty = true;
    }

    pub(crate) fn lcd_reset(&mut self, hard: bool) {
        if hard {
            self.vram.fill(0);
            self.oam = [0; 256];
            // The boot ROM leaves every colour white.
            self.pal = [0xFF; 128];
        }
        self.lcd_buf = LcdBuf([0; 320]);
        self.window_row = -1;
        self.pal_dirty = true;
        self.lcd_cycles = 40;
    }

    pub(crate) fn lcd_stat_trigger(&mut self, cpu: &mut crate::Cpu) {
        let condbits: [u8; 4] = [0x08, 0x10, 0x20, 0x00];
        let stat = self.ioregs[RI_STAT];
        let mask = condbits[(stat & 3) as usize];
        if self.ioregs[RI_LY] == self.ioregs[RI_LYC] {
            self.ioregs[RI_STAT] |= 0x04;
        } else {
            self.ioregs[RI_STAT] &= !0x04;
        }
        let stat = self.ioregs[RI_STAT];
        let level = (self.ioregs[RI_LCDC] & 0x80) != 0
            && ((stat & 0x44) == 0x44 || (stat & mask) != 0);
        crate::hw::hw_interrupt_fields(&mut self.ilines, &mut self.ioregs, cpu, IF_STAT, level);
    }

    fn stat_change(&mut self, cpu: &mut crate::Cpu, stat: u8) {
        self.ioregs[RI_STAT] = (self.ioregs[RI_STAT] & 0xFC) | (stat & 3);
        if stat != 1 {
            crate::hw::hw_interrupt_fields(
                &mut self.ilines,
                &mut self.ioregs,
                cpu,
                IF_VBLANK,
                false,
            );
        }
        self.lcd_stat_trigger(cpu);
    }

    pub(crate) fn lcd_lcdc_change(&mut self, cpu: &mut crate::Cpu, b: u8) {
        let old = self.ioregs[RI_LCDC];
        self.ioregs[RI_LCDC] = b;
        if ((b ^ old) & 0x80) != 0 {
            self.ioregs[RI_LY] = 0;
            self.window_row = -1;
            if b & 0x80 != 0 {
                self.lcd_show = LcdShow::FirstFrame;
                self.window_check();
                self.stat_change(cpu, 2);
                self.lcd_cycles = 40;
            } else {
                // Off, it reports mode 0 of line 0 and raises no interrupt.
                self.stat_change(cpu, 0);
                self.lcd_cycles = 228;
            }
        }
    }

    /// The window belongs to this frame from the line on which LY matches WY,
    /// whatever WY holds afterwards. Checked as each line starts.
    #[inline(always)]
    fn window_check(&mut self) {
        if self.window_row < 0 && self.ioregs[RI_LY] == self.ioregs[RI_WY] {
            self.window_row = 0;
        }
    }

    #[inline(never)]
    fn sync_palette(&mut self) {
        use tables::COLORIZATION_PALETTES;
        if !self.is_cgb() {
            let mut pal_num = self.colorize % GB_PALETTE_COUNT;
            if pal_num < 0 {
                pal_num += GB_PALETTE_COUNT;
            }
            let mut flags = 0b110i32;
            if pal_num == GB_PALETTE_CGB && self.cart.colorize != 0 {
                pal_num = self.cart.colorize & 0x1F;
                flags = (self.cart.colorize & 0xE0) >> 5;
            }
            let p = &COLORIZATION_PALETTES[pal_num as usize];
            let bgp = &p[2];
            let obp0 = &p[if flags & 1 != 0 { 0 } else { 1 }];
            let mut obp1 = &p[if flags & 2 != 0 { 0 } else { 1 }];
            if flags & 4 == 0 {
                obp1 = &p[2];
            }
            let bgp_reg = self.ioregs[RI_BGP];
            let obp0_reg = self.ioregs[RI_OBP0];
            let obp1_reg = self.ioregs[RI_OBP1];
            let mut j = 0u32;
            while j < 8 {
                let c = bgp[((bgp_reg >> j) & 3) as usize];
                set_pal_color(&mut self.pal, (j >> 1) as usize, c);
                set_pal_color(&mut self.pal, ((8 + j) >> 1) as usize, c);
                let c0 = obp0[((obp0_reg >> j) & 3) as usize];
                set_pal_color(&mut self.pal, ((64 + j) >> 1) as usize, c0);
                let c1 = obp1[((obp1_reg >> j) & 3) as usize];
                set_pal_color(&mut self.pal, ((72 + j) >> 1) as usize, c1);
                j += 2;
            }
        }

        for i in 0..64 {
            let c = (self.pal[i * 2] as u16) | ((self.pal[i * 2 + 1] as u16) << 8);
            let r = (c & 0x1f) as u32;
            let g = ((c >> 5) & 0x1f) as u32;
            let b = ((c >> 10) & 0x1f) as u32;
            let out = (r << 11) | (g << 6) | b;
            self.palette[i] = if self.vid_format == VideoFormat::Rgb565Be {
                (((out << 8) | (out >> 8)) & 0xFFFF) as u16
            } else {
                out as u16
            };
        }
        self.pal_dirty = false;
        self.palette_slot = None;
    }

    #[inline(never)]
    fn lcd_renderline(&mut self) {
        if !self.vid_enabled || self.lcd_show != LcdShow::On {
            return;
        }
        let lcdc = self.ioregs[RI_LCDC];
        let sl = self.ioregs[RI_LY] as i32;
        if sl < 0 || sl >= GB_HEIGHT as i32 {
            return;
        }
        let sx = self.ioregs[RI_SCX] as i32;
        let sy = (self.ioregs[RI_SCY] as i32 + sl) & 0xff;
        let s = sx >> 3;
        let t = sy >> 3;
        let u = sx & 7;
        let v = sy & 7;

        let cgb = self.is_cgb();
        // On a Game Boy this bit turns the background and window off; on a Game
        // Boy Color it puts every sprite in front of them.
        let bg_on = lcdc & 0x01 != 0;

        let mut wx = self.ioregs[RI_WX] as i32 - 7;
        let row = self.window_row;
        if row < 0 || wx >= 160 || (lcdc & 0x20) == 0 {
            wx = 160;
        } else {
            self.window_row = row + 1;
        }
        let wv = row & 7;
        let wt = row >> 3;
        let vram = self.vram.as_ptr();
        let vram1 = unsafe { vram.add(0x2000) };
        let oam = self.oam.as_ptr();
        // Tiles start on a word boundary; the scroll offset moves the picture's
        // first pixel instead.
        let tiles = unsafe { self.lcd_buf.0.as_mut_ptr().add(LCD_PAD) };
        let buf = unsafe { tiles.add(u as usize) };
        let mut pri_store = MaybeUninit::<[u32; 80]>::uninit();
        let pri = unsafe { (pri_store.as_mut_ptr() as *mut u8).add(32) };
        let mut vs_store = MaybeUninit::<[Vs; 10]>::uninit();
        let vs_ptr = vs_store.as_mut_ptr() as *mut Vs;

        let ns = unsafe { spr_enum(oam, cgb, lcdc, sl, vs_ptr) };

        let mut run = TileRun {
            vram,
            unsigned: lcdc & 0x10 != 0,
            map: (if lcdc & 0x08 != 0 { 0x1C00 } else { 0x1800 }) + ((t as usize) << 5),
            col: s as usize,
            row: v as usize,
            attr: 0,
        };
        unsafe {
            if wx > 0 {
                let count = (wx + u + 7) as usize >> 3;
                if cgb {
                    draw_tiles::<true>(&run, tiles, count);
                } else {
                    draw_tiles::<false>(&run, tiles, count);
                }
            }
            if wx < 160 {
                run.map = (if lcdc & 0x40 != 0 { 0x1C00 } else { 0x1800 }) + ((wt as usize) << 5);
                run.col = 0;
                run.row = wv as usize;
                run.attr = 0x04;
                let (dest, count) = (buf.offset(wx as isize), (160 - wx + 7) as usize >> 3);
                if cgb {
                    draw_tiles::<true>(&run, dest, count);
                } else {
                    draw_tiles::<false>(&run, dest, count);
                }
            }
            if !bg_on {
                if cgb {
                    for i in 0..ns {
                        (*vs_ptr.add(i)).pri = 0;
                    }
                    fill_bytes(pri, 0, 160);
                } else {
                    fill_bytes(buf, 0, 160);
                }
            } else if cgb && ns != 0 {
                bg_scan_pri(vram1, pri, lcdc, wx, s, t, u);
                wnd_scan_pri(vram1, pri, lcdc, wx, wt);
            }
            spr_scan(vs_ptr, ns, cgb, vram, buf, pri);
        }

        if self.pal_dirty {
            self.sync_palette();
        }

        let y = sl as usize;
        let slot = match self.palette_slot {
            Some(slot) => slot,
            None => {
                self.frame.row_palette[y] = u8::MAX;
                let slot = self.frame.add_palette(&self.palette);
                self.palette_slot = Some(slot);
                slot
            }
        };
        self.frame.row_palette[y] = slot;
        self.frame.drawn[y >> 5] |= 1 << (y & 31);
        unsafe { copy_row(buf, self.frame.pixels.as_mut_ptr().add(y * GB_WIDTH)) };
    }

    /// Advances the scanline counter. The common case -- the next LCD event is
    /// still several CPU batches away -- decrements and returns inline; only an
    /// expired counter pays the call into the slow state machine.
    #[inline(always)]
    pub(crate) fn lcd_emulate(&mut self, cpu: &mut crate::Cpu, cycles: i32) {
        self.lcd_cycles -= cycles;
        if self.lcd_cycles <= 0 {
            self.lcd_emulate_slow(cpu);
        }
    }

    #[inline(never)]
    fn lcd_emulate_slow(&mut self, cpu: &mut crate::Cpu) {
        if self.ioregs[RI_LCDC] & 0x80 == 0 {
            // Nothing happens but an HBlank transfer left running.
            if (self.hdma & 0x80) != 0 {
                self.hw_hdma_cont(cpu);
            }
            self.lcd_cycles += 228;
            return;
        }

        while self.lcd_cycles <= 0 {
            match self.ioregs[RI_STAT] & 3 {
                0 => {
                    let ly = self.ioregs[RI_LY].wrapping_add(1);
                    self.ioregs[RI_LY] = ly;
                    if ly >= 144 {
                        if cpu.halted {
                            crate::hw::hw_interrupt_fields(
                                &mut self.ilines,
                                &mut self.ioregs,
                                cpu,
                                IF_VBLANK,
                                true,
                            );
                            self.lcd_cycles += 228;
                        } else {
                            self.lcd_cycles += 10;
                        }
                        self.stat_change(cpu, 1);
                    } else {
                        if self.ioregs[RI_STAT] == 0xC8 {
                            crate::hw::hw_interrupt_fields(
                                &mut self.ilines,
                                &mut self.ioregs,
                                cpu,
                                IF_STAT,
                                false,
                            );
                        }
                        self.window_check();
                        self.stat_change(cpu, 2);
                        self.lcd_cycles += 40;
                    }
                }
                1 => {
                    if (self.ilines & IF_VBLANK) == 0 {
                        crate::hw::hw_interrupt_fields(
                            &mut self.ilines,
                            &mut self.ioregs,
                            cpu,
                            IF_VBLANK,
                            true,
                        );
                        self.lcd_cycles += 218;
                    } else if self.ioregs[RI_LY] == 0 {
                        self.window_row = -1;
                        self.lcd_show = LcdShow::On;
                        self.window_check();
                        self.stat_change(cpu, 2);
                        self.lcd_cycles += 40;
                    } else {
                        if self.ioregs[RI_LY] < 152 {
                            self.lcd_cycles += 228;
                        } else if self.ioregs[RI_LY] == 152 {
                            self.lcd_cycles += 28;
                        } else {
                            self.ioregs[RI_LY] = 0xFF;
                            self.lcd_cycles += 200;
                        }
                        self.ioregs[RI_LY] = self.ioregs[RI_LY].wrapping_add(1);
                        self.lcd_stat_trigger(cpu);
                    }
                }
                2 => {
                    self.lcd_renderline();
                    self.stat_change(cpu, 3);
                    self.lcd_cycles += 86;
                }
                _ => {
                    self.stat_change(cpu, 0);
                    if (self.hdma & 0x80) != 0 {
                        self.hw_hdma_cont(cpu);
                    }
                    self.lcd_cycles += 102;
                }
            }
        }
    }
}

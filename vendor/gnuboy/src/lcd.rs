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

/// Decodes `count` pixels starting at column `start` of an 8-pixel tile row
/// into `dest`, OR-ing `attr` into each pixel. Replaces gnuboy's `patpix` plus
/// a separate blend pass: there is no temporary 8-byte buffer and no second
/// loop over the pixels.
#[inline(always)]
unsafe fn decode_tile(
    vram: *const u8,
    tile: i32,
    row: i32,
    attr: u8,
    dest: *mut u8,
    start: i32,
    count: i32,
) {
    let (v0, v1, xflip) = tile_row(vram, tile, row);
    let mut k = 0i32;
    while k < count {
        let p = start + k;
        let bit = if xflip { p } else { 7 - p };
        *dest.offset(k as isize) =
            (((v0 >> bit) & 1) | (((v1 >> bit) & 1) << 1)) | attr;
        k += 1;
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

unsafe fn tilebuf(
    vram0: *const u8,
    vram1: *const u8,
    cgb: bool,
    lcdc: u8,
    wx: i32,
    s: i32,
    t: i32,
    wt: i32,
    wnd: *mut i32,
    bg: *mut i32,
) {
    let mut wrap_idx = s as usize;

    // Background tiles.
    let base = (if lcdc & 0x08 != 0 { 0x1C00 } else { 0x1800 }) + (t << 5) + s;
    let mut tilemap = vram0.offset(base as isize);
    let mut attrmap = vram1.offset(base as isize);
    let mut tb = bg;
    let cnt = ((wx + 7) >> 3) + 1;

    if cgb {
        if lcdc & 0x10 != 0 {
            for _ in 0..cnt {
                let tr = *tilemap as i32;
                let a = *attrmap as i32;
                *tb = tr | ((a & 0x08) << 6) | ((a & 0x60) << 5);
                tb = tb.add(1);
                *tb = (a & 0x07) << 2;
                tb = tb.add(1);
                let w = if wrap_idx == 31 { -32i32 } else { 0 };
                attrmap = attrmap.offset((w + 1) as isize);
                tilemap = tilemap.offset((w + 1) as isize);
                wrap_idx += 1;
            }
        } else {
            for _ in 0..cnt {
                let tr = 0x100 + (*tilemap as i8 as i32);
                let a = *attrmap as i32;
                *tb = tr | ((a & 0x08) << 6) | ((a & 0x60) << 5);
                tb = tb.add(1);
                *tb = (a & 0x07) << 2;
                tb = tb.add(1);
                let w = if wrap_idx == 31 { -32i32 } else { 0 };
                attrmap = attrmap.offset((w + 1) as isize);
                tilemap = tilemap.offset((w + 1) as isize);
                wrap_idx += 1;
            }
        }
    } else if lcdc & 0x10 != 0 {
        for _ in 0..cnt {
            *tb = *tilemap as i32;
            tb = tb.add(1);
            let w = if wrap_idx == 31 { -32i32 } else { 0 };
            tilemap = tilemap.offset((1 + w) as isize);
            wrap_idx += 1;
        }
    } else {
        for _ in 0..cnt {
            *tb = 0x100 + (*tilemap as i8 as i32);
            tb = tb.add(1);
            let w = if wrap_idx == 31 { -32i32 } else { 0 };
            tilemap = tilemap.offset((1 + w) as isize);
            wrap_idx += 1;
        }
    }

    if wx >= 160 {
        return;
    }

    // Window tiles.
    let base = (if lcdc & 0x40 != 0 { 0x1C00 } else { 0x1800 }) + (wt << 5);
    let mut tilemap = vram0.offset(base as isize);
    let mut attrmap = vram1.offset(base as isize);
    let mut tb = wnd;
    let cnt = ((160 - wx) >> 3) + 1;

    if cgb {
        if lcdc & 0x10 != 0 {
            for _ in 0..cnt {
                let tr = *tilemap as i32;
                let a = *attrmap as i32;
                tilemap = tilemap.add(1);
                attrmap = attrmap.add(1);
                *tb = tr | ((a & 0x08) << 6) | ((a & 0x60) << 5);
                tb = tb.add(1);
                *tb = (a & 0x07) << 2;
                tb = tb.add(1);
            }
        } else {
            for _ in 0..cnt {
                let tr = 0x100 + (*tilemap as i8 as i32);
                let a = *attrmap as i32;
                tilemap = tilemap.add(1);
                attrmap = attrmap.add(1);
                *tb = tr | ((a & 0x08) << 6) | ((a & 0x60) << 5);
                tb = tb.add(1);
                *tb = (a & 0x07) << 2;
                tb = tb.add(1);
            }
        }
    } else if lcdc & 0x10 != 0 {
        for _ in 0..cnt {
            *tb = *tilemap as i32;
            tb = tb.add(1);
            tilemap = tilemap.add(1);
        }
    } else {
        for _ in 0..cnt {
            *tb = 0x100 + (*tilemap as i8 as i32);
            tb = tb.add(1);
            tilemap = tilemap.add(1);
        }
    }
}

unsafe fn bg_scan(
    vram: *const u8,
    buf: *mut u8,
    wx: i32,
    u: i32,
    v: i32,
    bg: *const i32,
) {
    if wx <= 0 {
        return;
    }
    let mut cnt = wx;
    let mut tile = bg;
    let mut dest = buf;

    let t = *tile;
    tile = tile.add(1);
    let n = 8 - u;
    decode_tile(vram, t, v, 0, dest, u, n);
    dest = dest.offset(n as isize);
    cnt -= n;

    while cnt >= 0 {
        let t = *tile;
        tile = tile.add(1);
        decode_tile(vram, t, v, 0, dest, 0, 8);
        dest = dest.offset(8);
        cnt -= 8;
    }
}

unsafe fn wnd_scan(vram: *const u8, buf: *mut u8, wx: i32, wv: i32, wnd: *const i32) {
    let mut cnt = 160 - wx;
    let mut tile = wnd;
    let mut dest = buf.offset(wx as isize);

    while cnt >= 0 {
        let t = *tile;
        tile = tile.add(1);
        decode_tile(vram, t, wv, 0, dest, 0, 8);
        dest = dest.offset(8);
        cnt -= 8;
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

unsafe fn bg_scan_color(
    vram: *const u8,
    buf: *mut u8,
    wx: i32,
    u: i32,
    v: i32,
    bg: *const i32,
) {
    if wx <= 0 {
        return;
    }
    let mut cnt = wx;
    let mut tile = bg;
    let mut dest = buf;

    let t = *tile;
    let attr = *tile.add(1) as u8;
    tile = tile.add(2);
    let n = 8 - u;
    decode_tile(vram, t, v, attr, dest, u, n);
    dest = dest.offset(n as isize);
    cnt -= n;

    while cnt >= 0 {
        let t = *tile;
        let attr = *tile.add(1) as u8;
        tile = tile.add(2);
        decode_tile(vram, t, v, attr, dest, 0, 8);
        dest = dest.offset(8);
        cnt -= 8;
    }
}

unsafe fn wnd_scan_color(
    vram: *const u8,
    buf: *mut u8,
    wx: i32,
    wv: i32,
    wnd: *const i32,
) {
    if wx >= 160 {
        return;
    }
    let mut cnt = 160 - wx;
    let mut tile = wnd;
    let mut dest = buf.offset(wx as isize);

    while cnt >= 0 {
        let t = *tile;
        let attr = *tile.add(1) as u8;
        tile = tile.add(2);
        decode_tile(vram, t, wv, attr, dest, 0, 8);
        dest = dest.offset(8);
        cnt -= 8;
    }
}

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
    for i in 0..40 {
        let p = oam.add(i * 4);
        let y = *p as i32;

        if line >= y || line + 16 < y {
            continue;
        }
        if line + 8 >= y && (lcdc & 0x04) == 0 {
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

unsafe fn spr_scan(
    vs: *const Vs,
    ns: usize,
    cgb: bool,
    vram: *const u8,
    buf: *mut u8,
    pri: *const u8,
) {
    let mut bgdup_store = MaybeUninit::<[u32; 40]>::uninit();
    let bgdup = bgdup_store.as_mut_ptr() as *mut u8;
    core::ptr::copy_nonoverlapping(buf, bgdup, 160);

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
                if b != 0 && (*bgdup.add(off) & 3) == 0 {
                    *dest.add(k as usize) = (pal | b as i32) as u8;
                }
            } else if cgb {
                if b != 0 && (*pri.add(off) == 0 || (*bgdup.add(off) & 3) == 0) {
                    *dest.add(k as usize) = (pal | b as i32) as u8;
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
            self.pal = [0; 128];
        }
        self.lcd_buf = LcdBuf([0; 320]);
        self.lcd_wx = 0;
        self.lcd_wy = self.ioregs[RI_WY] as i32;
        self.pal_dirty = true;
        self.lcd_cycles = 40;
    }

    pub(crate) fn lcd_stat_trigger(&mut self) {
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
        self.hw_interrupt(IF_STAT, level);
    }

    fn stat_change(&mut self, stat: u8) {
        self.ioregs[RI_STAT] = (self.ioregs[RI_STAT] & 0x7C) | (stat & 3);
        if stat != 1 {
            self.hw_interrupt(IF_VBLANK, false);
        }
        self.lcd_stat_trigger();
    }

    pub(crate) fn lcd_lcdc_change(&mut self, b: u8) {
        let old = self.ioregs[RI_LCDC];
        self.ioregs[RI_LCDC] = b;
        if ((b ^ old) & 0x80) != 0 {
            self.ioregs[RI_LY] = 0;
            self.stat_change(2);
            self.lcd_cycles = 40;
            self.lcd_wy = self.ioregs[RI_WY] as i32;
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
    }

    #[inline(never)]
    fn lcd_renderline(&mut self) {
        if !self.vid_enabled {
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

        let mut wx = self.ioregs[RI_WX] as i32 - 7;
        let wy = self.lcd_wy;
        if wy > sl || wy < 0 || wy > 143 || wx < -7 || wx > 160 || (lcdc & 0x20) == 0 {
            wx = 160;
        }
        self.lcd_wx = wx;
        let wv = (sl - wy) & 7;
        let mut wt = (sl - wy) >> 3;
        if self.window_offset != 0 && (lcdc & 0x20) != 0 {
            wt %= self.window_offset;
        }

        let cgb = self.is_cgb();
        let vram = self.vram.as_ptr();
        let vram0 = vram;
        let vram1 = unsafe { vram.add(0x2000) };
        let oam = self.oam.as_ptr();
        let buf = unsafe { self.lcd_buf.0.as_mut_ptr().add(LCD_PAD) };
        let mut pri_store = MaybeUninit::<[u32; 80]>::uninit();
        let pri = unsafe { (pri_store.as_mut_ptr() as *mut u8).add(32) };
        let mut wnd_store = MaybeUninit::<[i32; 64]>::uninit();
        let wnd_ptr = wnd_store.as_mut_ptr() as *mut i32;
        let mut bg_store = MaybeUninit::<[i32; 64]>::uninit();
        let bg_ptr = bg_store.as_mut_ptr() as *mut i32;
        let mut vs_store = MaybeUninit::<[Vs; 10]>::uninit();
        let vs_ptr = vs_store.as_mut_ptr() as *mut Vs;

        let ns = unsafe { spr_enum(oam, cgb, lcdc, sl, vs_ptr) };
        unsafe {
            tilebuf(
                vram0,
                vram1,
                cgb,
                lcdc,
                wx,
                s,
                t,
                wt,
                wnd_ptr,
                bg_ptr,
            );
        }

        if cgb {
            unsafe {
                bg_scan_color(vram0, buf, wx, u, v, bg_ptr);
                wnd_scan_color(vram0, buf, wx, wv, wnd_ptr);
                if ns != 0 {
                    bg_scan_pri(vram1, pri, lcdc, wx, s, t, u);
                    wnd_scan_pri(vram1, pri, lcdc, wx, wt);
                }
            }
        } else {
            unsafe {
                bg_scan(vram0, buf, wx, u, v, bg_ptr);
                wnd_scan(vram0, buf, wx, wv, wnd_ptr);
                let n = 160 - wx;
                let mut i = 0i32;
                while i < n {
                    *buf.offset((wx + i) as isize) |= 0x04;
                    i += 1;
                }
            }
        }

        unsafe {
            spr_scan(vs_ptr, ns, cgb, vram0, buf, pri);
        }

        if self.pal_dirty {
            self.sync_palette();
        }

        let dst = unsafe { self.frame.as_mut_ptr().add(sl as usize * GB_WIDTH) };
        let pal = self.palette.as_ptr();
        unsafe {
            for i in 0..GB_WIDTH {
                *dst.add(i) = *pal.add(*buf.add(i) as usize);
            }
        }
    }

    /// Advances the scanline counter. The common case -- the next LCD event is
    /// still several CPU batches away -- decrements and returns inline; only an
    /// expired counter pays the call into the slow state machine.
    #[inline(always)]
    pub(crate) fn lcd_emulate(&mut self, cycles: i32) {
        self.lcd_cycles -= cycles;
        if self.lcd_cycles <= 0 {
            self.lcd_emulate_slow();
        }
    }

    #[inline(never)]
    fn lcd_emulate_slow(&mut self) {
        if self.ioregs[RI_LCDC] & 0x80 == 0 {
            match self.ioregs[RI_STAT] & 3 {
                0 | 1 => {
                    self.stat_change(2);
                    self.lcd_cycles += 40;
                }
                2 => {
                    self.stat_change(3);
                    self.lcd_cycles += 86;
                }
                _ => {
                    self.stat_change(0);
                    if (self.hdma & 0x80) != 0 {
                        self.hw_hdma_cont();
                    } else {
                        self.lcd_cycles += 102;
                    }
                }
            }
            return;
        }

        while self.lcd_cycles <= 0 {
            match self.ioregs[RI_STAT] & 3 {
                0 => {
                    let ly = self.ioregs[RI_LY].wrapping_add(1);
                    self.ioregs[RI_LY] = ly;
                    if ly >= 144 {
                        if self.cpu.halted {
                            self.hw_interrupt(IF_VBLANK, true);
                            self.lcd_cycles += 228;
                        } else {
                            self.lcd_cycles += 10;
                        }
                        self.stat_change(1);
                    } else {
                        if self.ioregs[RI_STAT] == 0x48 {
                            self.hw_interrupt(IF_STAT, false);
                        }
                        self.stat_change(2);
                        self.lcd_cycles += 40;
                    }
                }
                1 => {
                    if (self.ilines & IF_VBLANK) == 0 {
                        self.hw_interrupt(IF_VBLANK, true);
                        self.lcd_cycles += 218;
                    } else if self.ioregs[RI_LY] == 0 {
                        self.lcd_wy = self.ioregs[RI_WY] as i32;
                        self.stat_change(2);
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
                        self.lcd_stat_trigger();
                    }
                }
                2 => {
                    self.lcd_renderline();
                    self.stat_change(3);
                    self.lcd_cycles += 86;
                }
                _ => {
                    self.stat_change(0);
                    if (self.hdma & 0x80) != 0 {
                        self.hw_hdma_cont();
                    }
                    self.lcd_cycles += 102;
                }
            }
        }
    }
}

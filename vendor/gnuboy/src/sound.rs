//! Register-level APU, ported from gnuboy's `sound.c`. The core keeps the
//! channel state and NR52 behaviour accurate; audio sample output is skipped
//! because the watch has no audio sink wired up.

use crate::tables::{CGBWAVE, DMGWAVE, FREQTAB};
use crate::*;

#[derive(Clone, Copy, Default)]
pub(crate) struct SoundCh {
    pub on: bool,
    pub pos: u32,
    pub lfsr7: u16,
    pub lfsr15: u16,
    pub cnt: i32,
    pub encnt: i32,
    pub swcnt: i32,
    pub len: i32,
    pub enlen: i32,
    pub swlen: i32,
    pub swfreq: i32,
    pub freq: i32,
    pub envol: i32,
    pub endir: i32,
}

pub(crate) struct Sound {
    pub rate: i32,
    pub cycles: i32,
    pub wave: [u8; 16],
    pub ch: [SoundCh; 4],
}

impl Sound {
    pub(crate) fn new() -> Self {
        Sound {
            rate: 0,
            cycles: 0,
            wave: [0; 16],
            ch: [SoundCh::default(); 4],
        }
    }
}

#[inline(always)]
fn duty_mask(duty: u8) -> u8 {
    match duty {
        0 => 0x04,
        1 => 0x06,
        2 => 0x0F,
        _ => 0xF9,
    }
}

#[inline(always)]
fn lfsr_advance(s: &mut u16, top: u16) {
    let fb = ((*s) ^ (*s >> 1)) & 1;
    *s = (*s >> 1) | (fb * top);
}

struct MixCtx {
    period: i32,
    rate: i32,
    n: i32,
    adv: i32,
    out: *mut i16,
}

/// Applies one sweep-clock step; called only when the sweep counter crosses
/// its period inside a mixing call.
#[inline(never)]
fn sweep_apply(c: &mut SoundCh, ioregs: &mut [u8; 256], period: i32) {
    c.swcnt -= c.swlen;
    let mut f = c.swfreq;
    let nr10 = ioregs[RI_NR10];
    if nr10 & 8 != 0 {
        f -= f >> (nr10 & 7);
    } else {
        f += f >> (nr10 & 7);
    }
    if f > 2047 {
        c.on = false;
    } else {
        c.swfreq = f;
        ioregs[RI_NR13] = f as u8;
        ioregs[RI_NR14] = (ioregs[RI_NR14] & 0xF8) | ((f >> 8) as u8);
        let d = 2048
            - (((ioregs[RI_NR14] & 7) as i32) << 8)
            - ioregs[RI_NR13] as i32;
        c.freq = if period > (d << 12) { 0 } else { (period << 9) / d };
    }
}

/// Mixes one square channel over `n` samples into the stereo output buffer.
///
/// When no length, envelope or sweep step lands inside the call the whole
/// counter advance is added once at the end; otherwise a separate loop
/// advances the counters inline as each sample is emitted. `ctx.out` is null
/// when audio output is disabled, in which case only the state advances.
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn mix_square(
    c: &mut SoundCh,
    duty: u8,
    len_flag: bool,
    sweep: bool,
    ioregs: &mut [u8; 256],
    coeffs: i32,
    ctx: &MixCtx,
) {
    let coeff_l = coeffs & 0xFFFF;
    let coeff_r = coeffs >> 16;
    let rate = ctx.rate;
    let period = ctx.period;
    let adv = ctx.adv;
    let n = ctx.n;
    let out = ctx.out;
    let sweep_on = sweep && c.swlen != 0;
    let upd = c.on
        && ((len_flag && c.cnt + adv >= c.len)
            || (c.enlen != 0 && c.encnt + adv >= c.enlen)
            || (sweep_on && c.swcnt + adv >= c.swlen));
    let mut i = 0;
    if upd {
        // A length, envelope or sweep step lands inside this call. Advance
        // the counters inline to find where, instead of calling into a helper
        // for every one of the ~800 samples.
        while i < n && c.on {
            let step = (c.pos >> 18) & 7;
            let s = (((duty >> step) & 1) as i32) * c.envol;
            c.pos = c.pos.wrapping_add(c.freq as u32);
            if len_flag {
                c.cnt += rate;
                if c.cnt >= c.len {
                    c.on = false;
                }
            }
            if c.enlen != 0 {
                c.encnt += rate;
                if c.encnt >= c.enlen {
                    c.encnt -= c.enlen;
                    c.envol = (c.envol + c.endir).clamp(0, 15);
                }
            }
            if sweep_on {
                c.swcnt += rate;
                if c.swcnt >= c.swlen {
                    sweep_apply(c, ioregs, period);
                }
            }
            if !out.is_null() {
                let q = s * coeff_l;
                let r = s * coeff_r;
                unsafe {
                    let p = out.add(i as usize * 2);
                    *p = (*p as i32 + q) as i16;
                    *p.add(1) = (*p.add(1) as i32 + r) as i16;
                }
            }
            i += 1;
        }
        return;
    }
    while i < n && c.on {
        let step = (c.pos >> 18) & 7;
        let s = (((duty >> step) & 1) as i32) * c.envol;
        c.pos = c.pos.wrapping_add(c.freq as u32);
        if !out.is_null() {
            let q = s * coeff_l;
            let r = s * coeff_r;
            unsafe {
                let p = out.add(i as usize * 2);
                *p = (*p as i32 + q) as i16;
                *p.add(1) = (*p.add(1) as i32 + r) as i16;
            }
        }
        i += 1;
    }
    if c.on {
        if len_flag {
            c.cnt += adv;
        }
        if c.enlen != 0 {
            c.encnt += adv;
        }
        if sweep_on {
            c.swcnt += adv;
        }
    }
}

/// Mixes the wave channel over `n` samples.
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn mix_wave(
    c: &mut SoundCh,
    wave: &[u8; 16],
    len_flag: bool,
    shift: i32,
    coeffs: i32,
    ctx: &MixCtx,
) {
    let coeff_l = coeffs & 0xFFFF;
    let coeff_r = coeffs >> 16;
    let rate = ctx.rate;
    let adv = ctx.adv;
    let n = ctx.n;
    let out = ctx.out;
    let upd = c.on && len_flag && c.cnt + adv >= c.len;
    let mut i = 0;
    if upd {
        while i < n && c.on {
            let mut s = wave[((c.pos >> 22) & 15) as usize] as i32;
            if c.pos & (1 << 21) != 0 {
                s &= 15;
            } else {
                s >>= 4;
            }
            s -= 8;
            c.pos = c.pos.wrapping_add(c.freq as u32);
            c.cnt += rate;
            if c.cnt >= c.len {
                c.on = false;
            }
            if !out.is_null() && shift >= 0 {
                s <<= shift;
                let q = s * coeff_l;
                let r = s * coeff_r;
                unsafe {
                    let p = out.add(i as usize * 2);
                    *p = (*p as i32 + q) as i16;
                    *p.add(1) = (*p.add(1) as i32 + r) as i16;
                }
            }
            i += 1;
        }
        return;
    }
    while i < n && c.on {
        let mut s = wave[((c.pos >> 22) & 15) as usize] as i32;
        if c.pos & (1 << 21) != 0 {
            s &= 15;
        } else {
            s >>= 4;
        }
        s -= 8;
        c.pos = c.pos.wrapping_add(c.freq as u32);
        if !out.is_null() && shift >= 0 {
            s <<= shift;
            let q = s * coeff_l;
            let r = s * coeff_r;
            unsafe {
                let p = out.add(i as usize * 2);
                *p = (*p as i32 + q) as i16;
                *p.add(1) = (*p.add(1) as i32 + r) as i16;
            }
        }
        i += 1;
    }
    if c.on && len_flag {
        c.cnt += adv;
    }
}

/// Mixes the noise channel over `n` samples.
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn mix_noise(
    c: &mut SoundCh,
    noise7: bool,
    len_flag: bool,
    coeffs: i32,
    ctx: &MixCtx,
) {
    let coeff_l = coeffs & 0xFFFF;
    let coeff_r = coeffs >> 16;
    let rate = ctx.rate;
    let adv = ctx.adv;
    let n = ctx.n;
    let out = ctx.out;
    let upd = c.on
        && ((len_flag && c.cnt + adv >= c.len)
            || (c.enlen != 0 && c.encnt + adv >= c.enlen));
    let mut i = 0;
    if upd {
        while i < n && c.on {
            let bit = if noise7 {
                (c.lfsr7 & 1) ^ 1
            } else {
                (c.lfsr15 & 1) ^ 1
            } as i32;
            let s = (-bit) & c.envol;
            let old_n = c.pos >> 17;
            c.pos = c.pos.wrapping_add(c.freq as u32);
            let delta = (c.pos >> 17).wrapping_sub(old_n);
            let steps7 = delta & 0x7F;
            let steps15 = delta & 0x7FFF;
            for _ in 0..steps7 {
                lfsr_advance(&mut c.lfsr7, 0x40);
            }
            for _ in 0..steps15 {
                lfsr_advance(&mut c.lfsr15, 0x4000);
            }
            if len_flag {
                c.cnt += rate;
                if c.cnt >= c.len {
                    c.on = false;
                }
            }
            if c.enlen != 0 {
                c.encnt += rate;
                if c.encnt >= c.enlen {
                    c.encnt -= c.enlen;
                    c.envol = (c.envol + c.endir).clamp(0, 15);
                }
            }
            if !out.is_null() {
                let q = s * coeff_l;
                let r = s * coeff_r;
                unsafe {
                    let p = out.add(i as usize * 2);
                    *p = (*p as i32 + q) as i16;
                    *p.add(1) = (*p.add(1) as i32 + r) as i16;
                }
            }
            i += 1;
        }
        return;
    }
    while i < n && c.on {
        let bit = if noise7 {
            (c.lfsr7 & 1) ^ 1
        } else {
            (c.lfsr15 & 1) ^ 1
        } as i32;
        let s = (-bit) & c.envol;
        let old_n = c.pos >> 17;
        c.pos = c.pos.wrapping_add(c.freq as u32);
        let delta = (c.pos >> 17).wrapping_sub(old_n);
        let steps7 = delta & 0x7F;
        let steps15 = delta & 0x7FFF;
        for _ in 0..steps7 {
            lfsr_advance(&mut c.lfsr7, 0x40);
        }
        for _ in 0..steps15 {
            lfsr_advance(&mut c.lfsr15, 0x4000);
        }
        if !out.is_null() {
            let q = s * coeff_l;
            let r = s * coeff_r;
            unsafe {
                let p = out.add(i as usize * 2);
                *p = (*p as i32 + q) as i16;
                *p.add(1) = (*p.add(1) as i32 + r) as i16;
            }
        }
        i += 1;
    }
    if c.on {
        if len_flag {
            c.cnt += adv;
        }
        if c.enlen != 0 {
            c.encnt += adv;
        }
    }
}

impl Gnuboy {
    #[inline(always)]
    pub(crate) fn sound_advance(&mut self, count: i32) {
        self.snd.cycles += count << 8;
    }

    #[inline(never)]
    fn s1_freq(&mut self) {
        let nr13 = self.ioregs[RI_NR13] as i32;
        let nr14 = self.ioregs[RI_NR14] as i32;
        let d = 2048 - (((nr14 & 7) << 8) + nr13);
        let rate = self.snd.rate;
        self.snd.ch[0].freq = if rate > (d << 12) { 0 } else { (rate << 9) / d };
    }

    #[inline(never)]
    fn s2_freq(&mut self) {
        let nr23 = self.ioregs[RI_NR23] as i32;
        let nr24 = self.ioregs[RI_NR24] as i32;
        let d = 2048 - (((nr24 & 7) << 8) + nr23);
        let rate = self.snd.rate;
        self.snd.ch[1].freq = if rate > (d << 12) { 0 } else { (rate << 9) / d };
    }

    #[inline(never)]
    fn s3_freq(&mut self) {
        let nr33 = self.ioregs[RI_NR33] as i32;
        let nr34 = self.ioregs[RI_NR34] as i32;
        let d = 2048 - (((nr34 & 7) << 8) + nr33);
        let rate = self.snd.rate;
        self.snd.ch[2].freq = if rate > (d << 11) { 0 } else { (rate << 13) / d };
    }

    #[inline(never)]
    fn s4_freq(&mut self) {
        let nr43 = self.ioregs[RI_NR43] as i32;
        let mut f = (((FREQTAB[(nr43 & 7) as usize] as i64) >> (nr43 >> 4))
            * (self.snd.rate as i64)
            >> 8) as i32;
        if (f >> 18) != 0 {
            f = 1 << 18;
        }
        self.snd.ch[3].freq = f;
    }

    #[inline(never)]
    pub(crate) fn sound_dirty(&mut self) {
        let nr10 = self.ioregs[RI_NR10] as i32;
        let nr11 = self.ioregs[RI_NR11] as i32;
        let nr12 = self.ioregs[RI_NR12] as i32;
        self.snd.ch[0].swlen = ((nr10 >> 4) & 7) << 14;
        self.snd.ch[0].len = (64 - (nr11 & 63)) << 13;
        self.snd.ch[0].envol = nr12 >> 4;
        let mut e = (nr12 >> 3) & 1;
        e |= e - 1;
        self.snd.ch[0].endir = e;
        self.snd.ch[0].enlen = (nr12 & 7) << 15;
        self.s1_freq();

        let nr21 = self.ioregs[RI_NR21] as i32;
        let nr22 = self.ioregs[RI_NR22] as i32;
        self.snd.ch[1].len = (64 - (nr21 & 63)) << 13;
        self.snd.ch[1].envol = nr22 >> 4;
        let mut e = (nr22 >> 3) & 1;
        e |= e - 1;
        self.snd.ch[1].endir = e;
        self.snd.ch[1].enlen = (nr22 & 7) << 15;
        self.s2_freq();

        let nr31 = self.ioregs[RI_NR31] as i32;
        self.snd.ch[2].len = (256 - nr31) << 20;
        self.s3_freq();

        let nr41 = self.ioregs[RI_NR41] as i32;
        let nr42 = self.ioregs[RI_NR42] as i32;
        self.snd.ch[3].len = (64 - (nr41 & 63)) << 13;
        self.snd.ch[3].envol = nr42 >> 4;
        let mut e = (nr42 >> 3) & 1;
        e |= e - 1;
        self.snd.ch[3].endir = e;
        self.snd.ch[3].enlen = (nr42 & 7) << 15;
        self.s4_freq();
    }

    fn sound_off(&mut self) {
        self.snd.ch = [SoundCh::default(); 4];
        self.ioregs[RI_NR10] = 0x80;
        self.ioregs[RI_NR11] = 0xBF;
        self.ioregs[RI_NR12] = 0xF3;
        self.ioregs[RI_NR14] = 0xBF;
        self.ioregs[RI_NR21] = 0x3F;
        self.ioregs[RI_NR22] = 0x00;
        self.ioregs[RI_NR24] = 0xBF;
        self.ioregs[RI_NR30] = 0x7F;
        self.ioregs[RI_NR31] = 0xFF;
        self.ioregs[RI_NR32] = 0x9F;
        self.ioregs[RI_NR34] = 0xBF;
        self.ioregs[RI_NR41] = 0xFF;
        self.ioregs[RI_NR42] = 0x00;
        self.ioregs[RI_NR43] = 0x00;
        self.ioregs[RI_NR44] = 0xBF;
        self.ioregs[RI_NR50] = 0x77;
        self.ioregs[RI_NR51] = 0xF3;
        self.ioregs[RI_NR52] = 0x70;
        self.sound_dirty();
    }

    pub(crate) fn sound_reset(&mut self) {
        self.snd = Sound::new();
        if self.is_cgb() {
            self.snd.wave.copy_from_slice(&CGBWAVE);
        } else {
            self.snd.wave.copy_from_slice(&DMGWAVE);
        }
        self.ioregs[0x30..0x40].copy_from_slice(&self.snd.wave);
        if self.samplerate > 0 {
            let sr = self.samplerate;
            self.snd.rate = ((1i32 << 29) + sr / 2) / sr;
        } else {
            self.snd.rate = 0;
        }
        self.sound_off();
        self.ioregs[RI_NR52] = 0xF1;
    }

    pub(crate) fn sound_emulate(&mut self) {
        if self.snd.rate == 0 || self.snd.cycles < self.snd.rate {
            return;
        }
        let period = self.snd.rate;
        let n = self.snd.cycles / period;
        self.snd.cycles -= n * period;
        let rate = (period + 128) >> 8;
        let adv = n * rate;

        let nr51 = self.ioregs[RI_NR51];
        let nr50 = self.ioregs[RI_NR50];
        let vol_l = (nr50 & 0x07) as i32;
        let vol_r = ((nr50 & 0x70) >> 4) as i32;
        let duty0 = duty_mask(self.ioregs[RI_NR11] >> 6);
        let duty1 = duty_mask(self.ioregs[RI_NR21] >> 6);
        let len0 = self.ioregs[RI_NR14] & 64 != 0;
        let len1 = self.ioregs[RI_NR24] & 64 != 0;
        let len2 = self.ioregs[RI_NR34] & 64 != 0;
        let len3 = self.ioregs[RI_NR44] & 64 != 0;
        let shift: i32 = if self.ioregs[RI_NR32] & 96 != 0 {
            (3 - ((self.ioregs[RI_NR32] >> 5) & 3)) as i32
        } else {
            -1
        };
        let noise7 = self.ioregs[RI_NR43] & 8 != 0;

        let sq_c_l = vol_l << 6;
        let sq_c_r = vol_r << 6;
        let w_c_l = vol_l << 4;
        let w_c_r = vol_r << 4;
        let n_c_l = (vol_l << 4) * 3;
        let n_c_r = (vol_r << 4) * 3;

        let mut out: *mut i16 = core::ptr::null_mut();
        if self.audio_enabled {
            let start = self.audio_pcm.len();
            let add = (n as usize) * 2;
            if self.audio_pcm.capacity() - start < add {
                self.audio_pcm.reserve(add);
            }
            unsafe {
                let p = self.audio_pcm.as_mut_ptr().add(start);
                core::ptr::write_bytes(p, 0, add);
                self.audio_pcm.set_len(start + add);
                out = p;
            }
        }
        let ctx = MixCtx { period, rate, n, adv, out };
        let cf = |on_l: bool, on_r: bool, cl: i32, cr: i32| -> i32 {
            (if on_l { cl } else { 0 }) | ((if on_r { cr } else { 0 }) << 16)
        };

        if self.snd.ch[0].on {
            let c = cf(nr51 & 16 != 0, nr51 & 1 != 0, sq_c_l, sq_c_r);
            mix_square(&mut self.snd.ch[0], duty0, len0, true, &mut self.ioregs, c, &ctx);
        }
        if self.snd.ch[1].on {
            let c = cf(nr51 & 32 != 0, nr51 & 2 != 0, sq_c_l, sq_c_r);
            mix_square(&mut self.snd.ch[1], duty1, len1, false, &mut self.ioregs, c, &ctx);
        }
        if self.snd.ch[2].on {
            let c = cf(nr51 & 64 != 0, nr51 & 4 != 0, w_c_l, w_c_r);
            mix_wave(&mut self.snd.ch[2], &self.snd.wave, len2, shift, c, &ctx);
        }
        if self.snd.ch[3].on {
            let c = cf(nr51 & 128 != 0, nr51 & 8 != 0, n_c_l, n_c_r);
            mix_noise(&mut self.snd.ch[3], noise7, len3, c, &ctx);
        }

        let mut nr52 = self.ioregs[RI_NR52] & 0xF0;
        if self.snd.ch[0].on {
            nr52 |= 1;
        }
        if self.snd.ch[1].on {
            nr52 |= 2;
        }
        if self.snd.ch[2].on {
            nr52 |= 4;
        }
        if self.snd.ch[3].on {
            nr52 |= 8;
        }
        self.ioregs[RI_NR52] = nr52;
    }

    pub(crate) fn sound_write(&mut self, r: u8, b: u8) {
        if (self.ioregs[RI_NR52] & 0x80) == 0 && r != RI_NR52 as u8 {
            return;
        }
        if self.snd.cycles >= self.snd.rate {
            self.sound_emulate();
        }

        let ri = r as usize;
        match r {
            x if x == RI_NR10 as u8 => {
                self.ioregs[ri] = b;
                let nr14 = self.ioregs[RI_NR14] as i32;
                let nr13 = self.ioregs[RI_NR13] as i32;
                self.snd.ch[0].swlen = (((b >> 4) & 7) as i32) << 14;
                self.snd.ch[0].swfreq = ((nr14 & 7) << 8) + nr13;
            }
            x if x == RI_NR11 as u8 => {
                self.ioregs[ri] = b;
                self.snd.ch[0].len = (64 - (b & 63) as i32) << 13;
            }
            x if x == RI_NR12 as u8 => {
                self.ioregs[ri] = b;
                self.snd.ch[0].envol = (b >> 4) as i32;
                let mut e = ((b >> 3) & 1) as i32;
                e |= e - 1;
                self.snd.ch[0].endir = e;
                self.snd.ch[0].enlen = ((b & 7) as i32) << 15;
            }
            x if x == RI_NR13 as u8 => {
                self.ioregs[ri] = b;
                self.s1_freq();
            }
            x if x == RI_NR14 as u8 => {
                self.ioregs[ri] = b;
                self.s1_freq();
                if b & 0x80 != 0 {
                    let nr13 = self.ioregs[RI_NR13] as i32;
                    let nr12 = self.ioregs[RI_NR12] as i32;
                    self.snd.ch[0].swcnt = 0;
                    self.snd.ch[0].swfreq = (((b & 7) as i32) << 8) + nr13;
                    self.snd.ch[0].envol = nr12 >> 4;
                    let mut e = (nr12 >> 3) & 1;
                    e |= e - 1;
                    self.snd.ch[0].endir = e;
                    self.snd.ch[0].enlen = (nr12 & 7) << 15;
                    self.snd.ch[0].cnt = 0;
                    self.snd.ch[0].encnt = 0;
                    if !self.snd.ch[0].on {
                        self.snd.ch[0].on = true;
                        self.snd.ch[0].pos = 0;
                    }
                }
            }
            x if x == RI_NR21 as u8 => {
                self.ioregs[ri] = b;
                self.snd.ch[1].len = (64 - (b & 63) as i32) << 13;
            }
            x if x == RI_NR22 as u8 => {
                self.ioregs[ri] = b;
                self.snd.ch[1].envol = (b >> 4) as i32;
                let mut e = ((b >> 3) & 1) as i32;
                e |= e - 1;
                self.snd.ch[1].endir = e;
                self.snd.ch[1].enlen = ((b & 7) as i32) << 15;
            }
            x if x == RI_NR23 as u8 => {
                self.ioregs[ri] = b;
                self.s2_freq();
            }
            x if x == RI_NR24 as u8 => {
                self.ioregs[ri] = b;
                self.s2_freq();
                if b & 0x80 != 0 {
                    let nr22 = self.ioregs[RI_NR22] as i32;
                    self.snd.ch[1].envol = nr22 >> 4;
                    let mut e = (nr22 >> 3) & 1;
                    e |= e - 1;
                    self.snd.ch[1].endir = e;
                    self.snd.ch[1].enlen = (nr22 & 7) << 15;
                    self.snd.ch[1].cnt = 0;
                    self.snd.ch[1].encnt = 0;
                    if !self.snd.ch[1].on {
                        self.snd.ch[1].on = true;
                        self.snd.ch[1].pos = 0;
                    }
                }
            }
            x if x == RI_NR30 as u8 => {
                self.ioregs[ri] = b;
                if b & 0x80 == 0 {
                    self.snd.ch[2].on = false;
                }
            }
            x if x == RI_NR31 as u8 => {
                self.ioregs[ri] = b;
                self.snd.ch[2].len = (256 - b as i32) << 13;
            }
            x if x == RI_NR32 as u8 => {
                self.ioregs[ri] = b;
            }
            x if x == RI_NR33 as u8 => {
                self.ioregs[ri] = b;
                self.s3_freq();
            }
            x if x == RI_NR34 as u8 => {
                self.ioregs[ri] = b;
                self.s3_freq();
                if b & 0x80 != 0 {
                    if !self.snd.ch[2].on {
                        self.snd.ch[2].pos = 0;
                    }
                    self.snd.ch[2].cnt = 0;
                    self.snd.ch[2].on = (self.ioregs[RI_NR30] >> 7) != 0;
                    if !self.snd.ch[2].on {
                        return;
                    }
                    for i in 0..16usize {
                        self.ioregs[i + 0x30] = 0x13 ^ self.ioregs[i + 0x31];
                    }
                }
            }
            x if x == RI_NR41 as u8 => {
                self.ioregs[ri] = b;
                self.snd.ch[3].len = (64 - (b & 63) as i32) << 13;
            }
            x if x == RI_NR42 as u8 => {
                self.ioregs[ri] = b;
                self.snd.ch[3].envol = (b >> 4) as i32;
                let mut e = ((b >> 3) & 1) as i32;
                e |= e - 1;
                self.snd.ch[3].endir = e;
                self.snd.ch[3].enlen = ((b & 7) as i32) << 15;
            }
            x if x == RI_NR43 as u8 => {
                self.ioregs[ri] = b;
                self.s4_freq();
            }
            x if x == RI_NR44 as u8 => {
                self.ioregs[ri] = b;
                if b & 0x80 != 0 {
                    let nr42 = self.ioregs[RI_NR42] as i32;
                    self.snd.ch[3].envol = nr42 >> 4;
                    let mut e = (nr42 >> 3) & 1;
                    e |= e - 1;
                    self.snd.ch[3].endir = e;
                    self.snd.ch[3].enlen = (nr42 & 7) << 15;
                    self.snd.ch[3].cnt = 0;
                    self.snd.ch[3].encnt = 0;
                    self.snd.ch[3].on = true;
                    self.snd.ch[3].pos = 0;
                    self.snd.ch[3].lfsr7 = 0x40;
                    self.snd.ch[3].lfsr15 = 0x4000;
                }
            }
            x if x == RI_NR50 as u8 => self.ioregs[ri] = b,
            x if x == RI_NR51 as u8 => self.ioregs[ri] = b,
            x if x == RI_NR52 as u8 => {
                self.ioregs[ri] = b;
                if b & 0x80 == 0 {
                    self.sound_off();
                }
            }
            0x30..=0x3F => {
                if !self.snd.ch[2].on {
                    self.snd.wave[(r & 0x0F) as usize] = b;
                    self.ioregs[ri] = b;
                }
            }
            _ => {}
        }
    }
}


impl Gnuboy {
    /// Turns PCM output on or off. Off by default so callers that only need
    /// video do not pay for the mixing work or the buffer.
    pub fn set_audio_output(&mut self, enabled: bool) {
        self.audio_enabled = enabled;
        self.audio_pcm.clear();
        if enabled {
            self.audio_pcm.reserve(2048);
        }
    }

    /// Interleaved stereo `i16` samples produced since the last clear.
    pub fn audio_samples(&self) -> &[i16] {
        &self.audio_pcm
    }

    /// Drops the samples buffered so far.
    pub fn clear_audio(&mut self) {
        self.audio_pcm.clear();
    }
}

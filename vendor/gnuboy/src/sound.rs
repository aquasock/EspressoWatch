//! Register-level APU, ported from gnuboy's `sound.c` and checked against
//! Blargg's `cgb_sound` tests. Channel state and the DIV-APU frame sequencer
//! are modelled at register level; audio samples are mixed on the fixed
//! output sample grid while the frame sequencer steps between them.

use crate::tables::{CGBWAVE, DMGWAVE, FREQTAB};
use crate::*;

#[derive(Clone, Copy, Default)]
pub(crate) struct SoundCh {
    pub on: bool,
    /// Square duty phase / noise clock phase, advanced once per sample.
    pub pos: u32,
    pub lfsr7: u16,
    pub lfsr15: u16,
    /// Length timer remaining, in 256 Hz ticks (channels 1, 2, 4: 0..64;
    /// channel 3: 0..256).
    pub cnt: i32,
    /// Envelope timer ticks (ch 1,2,4) or wave sample countdown in sound
    /// units (ch 3).
    pub encnt: i32,
    /// Sweep timer ticks (ch 1).
    pub swcnt: i32,
    /// Length maximum for the channel (64, or 256 for wave).
    pub len: i32,
    /// Envelope period (ch 1,2,4) or wave nibble period in sound units.
    pub enlen: i32,
    /// Sweep flags: bit 0 sweep enabled, bit 1 a subtraction calculation has
    /// been made since the last trigger (ch 1).
    pub swlen: i32,
    /// Sweep frequency shadow register (ch 1).
    pub swfreq: i32,
    /// Waveform phase increment per output sample (square/noise).
    pub freq: i32,
    /// Current envelope volume (ch 1,2,4) or last wave sample nibble.
    pub envol: i32,
    /// Envelope direction (ch 1,2,4) or wave playback position 0..31.
    pub endir: i32,
}

pub(crate) struct Sound {
    pub rate: i32,
    pub cycles: i32,
    pub wave: [u8; 16],
    pub ch: [SoundCh; 4],
    /// Sound units accumulated toward the next output sample.
    sample_phase: i32,
    /// Sound units accumulated toward the next 512 Hz DIV-APU tick.
    div_phase: i32,
    /// Last frame-sequencer step processed (0..7).
    frame: u8,
    /// CPU cycles executed since the last hardware batch flush, in CPU
    /// machine-cycle units, written at each instruction boundary.
    pub pending: i32,
    /// `pending` at the last `sound_sync`.
    pub synced: i32,
}

/// One DIV-APU tick (512 Hz) in sound units. A sound unit is 1/128 of a
/// T-cycle, so 8192 T-cycles is 8192 * 128 = 1 << 20.
const TICK_UNITS: i32 = 1 << 20;
/// Wave channel start delay: three 2-T-cycle APU frames, in sound units.
const WAVE_TRIGGER_DELAY: i32 = 3 << 8;

const NR10: usize = RI_NR10;
const NR11: usize = RI_NR11;
const NR12: usize = RI_NR12;
const NR13: usize = RI_NR13;
const NR14: usize = RI_NR14;
const NR21: usize = RI_NR21;
const NR22: usize = RI_NR22;
const NR23: usize = RI_NR23;
const NR24: usize = RI_NR24;
const NR30: usize = RI_NR30;
const NR31: usize = RI_NR31;
const NR32: usize = RI_NR32;
const NR33: usize = RI_NR33;
const NR34: usize = RI_NR34;
const NR41: usize = RI_NR41;
const NR42: usize = RI_NR42;
const NR43: usize = RI_NR43;
const NR44: usize = RI_NR44;
const NR50: usize = RI_NR50;
const NR51: usize = RI_NR51;
const NR52: usize = RI_NR52;

/// The NRx4 address that carries a channel's trigger and length-enable bits.
const NX4: [usize; 4] = [NR14, NR24, NR34, NR44];

impl Sound {
    pub(crate) fn new() -> Self {
        Sound {
            rate: 0,
            cycles: 0,
            wave: [0; 16],
            ch: [SoundCh::default(); 4],
            sample_phase: 0,
            div_phase: 0,
            frame: 7,
            pending: 0,
            synced: 0,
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

#[derive(Clone, Copy, Default)]
struct MixCfg {
    duty0: u8,
    duty1: u8,
    wave_shift: i32,
    noise7: bool,
    coeff: [[i32; 2]; 4],
}

impl MixCfg {
    fn new(gb: &Gnuboy) -> Self {
        let nr51 = gb.ioregs[NR51];
        let nr50 = gb.ioregs[NR50];
        let vol_l = (nr50 & 0x07) as i32;
        let vol_r = ((nr50 & 0x70) >> 4) as i32;
        let sq_l = vol_l << 6;
        let sq_r = vol_r << 6;
        let w_l = vol_l << 4;
        let w_r = vol_r << 4;
        let n_l = (vol_l << 4) * 3;
        let n_r = (vol_r << 4) * 3;
        let nr32 = gb.ioregs[NR32];
        let wave_shift = if nr32 & 96 != 0 {
            (3 - ((nr32 >> 5) & 3)) as i32
        } else {
            -1
        };
        let mut coeff = [[0i32; 2]; 4];
        let mut set = |ch: usize, lbit: u8, rbit: u8, l: i32, r: i32| {
            coeff[ch][0] = if nr51 & lbit != 0 { l } else { 0 };
            coeff[ch][1] = if nr51 & rbit != 0 { r } else { 0 };
        };
        set(0, 0x10, 0x01, sq_l, sq_r);
        set(1, 0x20, 0x02, sq_l, sq_r);
        set(2, 0x40, 0x04, w_l, w_r);
        set(3, 0x80, 0x08, n_l, n_r);
        MixCfg {
            duty0: duty_mask(gb.ioregs[NR11] >> 6),
            duty1: duty_mask(gb.ioregs[NR21] >> 6),
            wave_shift,
            noise7: gb.ioregs[NR43] & 8 != 0,
            coeff,
        }
    }
}

impl Gnuboy {
    #[inline(always)]
    pub(crate) fn sound_advance(&mut self, count: i32) {
        self.snd.cycles += count << 8;
    }

    /// Advances the APU to the last instruction boundary recorded in
    /// `pending`; called before any sound-register access and at each
    /// hardware batch flush.
    #[inline(always)]
    pub(crate) fn sound_sync(&mut self) {
        let p = self.snd.pending;
        let s = self.snd.synced;
        if p != s {
            let shift = if self.cpu.double_speed { 8 } else { 9 };
            self.snd.cycles += (p - s) << shift;
            self.snd.synced = p;
        }
    }

    #[inline(never)]
    fn s1_freq(&mut self) {
        let nr13 = self.ioregs[NR13] as i32;
        let nr14 = self.ioregs[NR14] as i32;
        let d = 2048 - (((nr14 & 7) << 8) + nr13);
        let rate = self.snd.rate;
        self.snd.ch[0].freq = if rate > (d << 12) { 0 } else { (rate << 9) / d };
    }

    #[inline(never)]
    fn s2_freq(&mut self) {
        let nr23 = self.ioregs[NR23] as i32;
        let nr24 = self.ioregs[NR24] as i32;
        let d = 2048 - (((nr24 & 7) << 8) + nr23);
        let rate = self.snd.rate;
        self.snd.ch[1].freq = if rate > (d << 12) { 0 } else { (rate << 9) / d };
    }

    #[inline(never)]
    fn s3_period(&mut self) {
        let nr33 = self.ioregs[NR33] as i32;
        let nr34 = self.ioregs[NR34] as i32;
        let d = 2048 - (((nr34 & 7) << 8) + nr33);
        // One wave nibble is 2*d T-cycles; 1 T-cycle is 128 sound units.
        self.snd.ch[2].enlen = d << 8;
    }

    #[inline(never)]
    fn s4_freq(&mut self) {
        let nr43 = self.ioregs[NR43] as i32;
        let mut f = (((FREQTAB[(nr43 & 7) as usize] as i64) >> (nr43 >> 4))
            * (self.snd.rate as i64)
            >> 8) as i32;
        if (f >> 18) != 0 {
            f = 1 << 18;
        }
        self.snd.ch[3].freq = f;
    }

    #[inline(always)]
    fn length_enabled(&self, ch: usize) -> bool {
        self.ioregs[NX4[ch]] & 0x40 != 0
    }

    #[inline(always)]
    fn dac_enabled(&self, ch: usize) -> bool {
        match ch {
            0 => self.ioregs[NR12] & 0xF8 != 0,
            1 => self.ioregs[NR22] & 0xF8 != 0,
            2 => self.ioregs[NR30] & 0x80 != 0,
            _ => self.ioregs[NR42] & 0xF8 != 0,
        }
    }

    #[inline(always)]
    fn max_length(ch: usize) -> i32 {
        if ch == 2 { 256 } else { 64 }
    }

    /// Clears every writable APU register while leaving wave RAM untouched.
    pub(crate) fn sound_off(&mut self) {
        self.ioregs[0x10..0x26].fill(0);
        self.ioregs[NR52] = 0;
        self.snd.ch = [SoundCh::default(); 4];
    }

    /// Rebuilds each channel's timing state from the I/O registers after
    /// loading a version-1 savestate, whose APU timers used an older unit
    /// system. The channel phases and LFSR state are kept; counters restart
    /// from their register values, which only re-times the current note.
    pub(crate) fn sound_legacy_rebuild(&mut self) {
        let nr10 = self.ioregs[NR10];
        let nr11 = self.ioregs[NR11];
        let nr12 = self.ioregs[NR12];
        let nr13 = self.ioregs[NR13];
        let nr14 = self.ioregs[NR14];
        let nr21 = self.ioregs[NR21];
        let nr22 = self.ioregs[NR22];
        let nr30 = self.ioregs[NR30];
        let nr31 = self.ioregs[NR31];
        let nr33 = self.ioregs[NR33];
        let nr34 = self.ioregs[NR34];
        let nr41 = self.ioregs[NR41];
        let nr42 = self.ioregs[NR42];
        let nr52 = self.ioregs[RI_NR52];
        let powered = nr52 & 0x80 != 0;
        for ch in 0..4 {
            let max_len = if ch == 2 { 256 } else { 64 };
            let (cnt, dac) = match ch {
                0 => (64 - (nr11 & 63) as i32, nr12 & 0xF8 != 0),
                1 => (64 - (nr21 & 63) as i32, nr22 & 0xF8 != 0),
                2 => (256 - nr31 as i32, nr30 & 0x80 != 0),
                _ => (64 - (nr41 & 63) as i32, nr42 & 0xF8 != 0),
            };
            let on = powered && (nr52 & (1 << ch)) != 0 && dac;
            let c = &mut self.snd.ch[ch];
            c.on = on;
            c.len = max_len;
            c.cnt = cnt;
            match ch {
                0 | 1 | 3 => {
                    let nr2 = match ch {
                        0 => nr12,
                        1 => nr22,
                        _ => nr42,
                    };
                    let period = (nr2 & 7) as i32;
                    c.enlen = period;
                    c.encnt = if period != 0 { period } else { 8 };
                    c.endir = if nr2 & 8 != 0 { 1 } else { -1 };
                    c.envol = (nr2 >> 4) as i32;
                }
                _ => {
                    let d = 2048 - ((((nr34 & 7) as i32) << 8) + nr33 as i32);
                    c.enlen = d << 8;
                    c.encnt = c.enlen;
                    c.endir = 0;
                    c.envol = 0;
                }
            }
            if ch == 0 {
                let period = ((nr10 >> 4) & 7) as i32;
                let shift = (nr10 & 7) as i32;
                c.swlen = if period != 0 || shift != 0 { 1 } else { 0 };
                if nr10 & 8 != 0 {
                    c.swlen |= 2;
                }
                c.swcnt = if period != 0 { period } else { 8 };
                c.swfreq = (((nr14 & 7) as i32) << 8) + nr13 as i32;
            }
        }
        self.s1_freq();
        self.s2_freq();
        self.s3_period();
        self.s4_freq();
        self.snd.pending = 0;
        self.snd.synced = 0;
    }

    pub(crate) fn sound_reset(&mut self) {
        let rate = self.snd.rate; // keep samplerate-derived rate? recomputed below
        let _ = rate;
        let sr = self.samplerate;
        self.snd = Sound::new();
        if self.is_cgb() {
            self.snd.wave.copy_from_slice(&CGBWAVE);
        } else {
            self.snd.wave.copy_from_slice(&DMGWAVE);
        }
        self.ioregs[0x30..0x40].copy_from_slice(&self.snd.wave);
        if sr > 0 {
            self.snd.rate = ((1i32 << 29) + sr / 2) / sr;
        } else {
            self.snd.rate = 0;
        }
        // The hardware powers up with the APU off; the test shell and games
        // turn it on. Keep the register file cleared.
        self.ioregs[0x10..0x26].fill(0);
        // Power on with all channels idle; starting silent keeps existing
        // callers that write the channel registers directly working.
        self.ioregs[NR52] = 0x80;
        self.snd.frame = 7;
        self.snd.pending = 0;
        self.snd.synced = 0;
    }

    /// Advances the APU by every pending cycle, emitting output samples on
    /// the fixed sample grid and stepping the DIV-APU frame sequencer.
    pub(crate) fn sound_emulate(&mut self) {
        let period = self.snd.rate;
        let mut avail = self.snd.cycles;
        if period <= 0 || avail <= 0 {
            return;
        }
        self.snd.cycles = 0;

        let audio = self.audio_enabled;
        let samples = if audio {
            ((self.snd.sample_phase as i64 + avail as i64) / period as i64) as usize
        } else {
            0
        };
        let mut out_ptr: *mut i16 = core::ptr::null_mut();
        if samples > 0 {
            let start = self.audio_pcm.len();
            let add = samples * 2;
            if self.audio_pcm.capacity() - start < add {
                self.audio_pcm.reserve(add);
            }
            unsafe {
                let p = self.audio_pcm.as_mut_ptr().add(start);
                self.audio_pcm.set_len(start + add);
                out_ptr = p;
            }
        }
        let cfg = if samples > 0 {
            MixCfg::new(self)
        } else {
            MixCfg::default()
        };
        let mut emitted = 0usize;

        while avail > 0 {
            let to_sample = period - self.snd.sample_phase;
            let to_tick = TICK_UNITS - self.snd.div_phase;
            let mut step = avail;
            if to_sample < step {
                step = to_sample;
            }
            if to_tick < step {
                step = to_tick;
            }
            if step <= 0 {
                step = 1;
            }
            self.snd.sample_phase += step;
            self.snd.div_phase += step;
            avail -= step;

            // Wave channel playback advances with wall time, so a CPU read
            // of wave RAM while it plays sees the current byte.
            {
                let wave = &self.snd.wave;
                let c = &mut self.snd.ch[2];
                if c.on {
                    c.encnt -= step;
                    while c.encnt <= 0 {
                        c.endir = (c.endir + 1) & 31;
                        let byte = wave[((c.endir >> 1) & 15) as usize];
                        c.envol = if c.endir & 1 == 0 {
                            (byte >> 4) as i32
                        } else {
                            (byte & 0x0F) as i32
                        };
                        if c.enlen > 0 {
                            c.encnt += c.enlen;
                        } else {
                            c.encnt = period;
                        }
                    }
                }
            }

            if self.snd.div_phase >= TICK_UNITS {
                self.snd.div_phase -= TICK_UNITS;
                self.sound_tick_frame();
            }
            if self.snd.sample_phase >= period {
                self.snd.sample_phase -= period;
                let out = if !out_ptr.is_null() {
                    unsafe { out_ptr.add(emitted * 2) }
                } else {
                    core::ptr::null_mut()
                };
                self.sound_emit_sample(out, &cfg);
                emitted += 1;
            }
        }
    }

    /// One 512 Hz DIV-APU tick; `frame` is the last processed step and the
    /// next step is `frame + 1`.
    #[inline(never)]
    fn sound_tick_frame(&mut self) {
        if self.ioregs[NR52] & 0x80 == 0 {
            return;
        }
        let next = (self.snd.frame + 1) & 7;
        self.snd.frame = next;
        match next {
            2 | 6 => {
                self.update_sweep();
                self.update_lengths();
            }
            0 | 4 => self.update_lengths(),
            7 => self.update_envelopes(),
            _ => {}
        }
    }

    fn update_lengths(&mut self) {
        for ch in 0..4 {
            if self.length_enabled(ch) {
                let c = &mut self.snd.ch[ch];
                if c.cnt > 0 {
                    c.cnt -= 1;
                    if c.cnt == 0 {
                        c.on = false;
                    }
                }
            }
        }
    }

    fn update_envelopes(&mut self) {
        for &ch in &[0usize, 1, 3] {
            let c = &mut self.snd.ch[ch];
            let period = c.enlen;
            if period != 0 {
                if c.encnt > 0 {
                    c.encnt -= 1;
                }
                if c.encnt <= 0 {
                    c.encnt = period;
                    let v = c.envol + c.endir;
                    if v < 0 {
                        c.envol = 0;
                    } else if v > 15 {
                        c.envol = 15;
                    } else {
                        c.envol = v;
                    }
                }
            } else {
                c.encnt = 8;
            }
        }
    }

    #[inline(always)]
    fn sweep_calc(f: i32, neg: bool, shift: i32) -> i32 {
        let d = f >> shift;
        if neg { f - d } else { f + d }
    }

    fn update_sweep(&mut self) {
        if !(self.snd.ch[0].on && (self.snd.ch[0].swlen & 1) != 0) {
            return;
        }
        let nr10 = self.ioregs[NR10];
        let period = ((nr10 >> 4) & 7) as i32;
        let c = &mut self.snd.ch[0];
        c.swcnt -= 1;
        if c.swcnt > 0 {
            return;
        }
        if period == 0 {
            c.swcnt = 8;
            return;
        }
        c.swcnt = period;
        let neg = nr10 & 8 != 0;
        let shift = (nr10 & 7) as i32;
        if neg {
            c.swlen |= 2;
        }
        let new = Self::sweep_calc(c.swfreq, neg, shift);
        if new > 2047 {
            c.on = false;
            return;
        }
        if shift != 0 {
            c.swfreq = new;
            let lo = (new & 0xFF) as u8;
            let hi = ((new >> 8) & 7) as u8;
            self.ioregs[NR13] = lo;
            self.ioregs[NR14] = (self.ioregs[NR14] & 0xF8) | hi;
            self.s1_freq();
        }
        let again = Self::sweep_calc(self.snd.ch[0].swfreq, neg, shift);
        if again > 2047 {
            self.snd.ch[0].on = false;
        }
    }

    /// Mixes and advances one output sample. `out` is null when audio output
    /// is disabled; the channel state still advances.
    #[inline(always)]
    fn sound_emit_sample(&mut self, out: *mut i16, cfg: &MixCfg) {
        let mut l = 0i32;
        let mut r = 0i32;

        // Channel 1: square with sweep.
        {
            let c = &mut self.snd.ch[0];
            if c.on {
                let step = (c.pos >> 18) & 7;
                let s = (((cfg.duty0 >> step) & 1) as i32) * c.envol;
                c.pos = c.pos.wrapping_add(c.freq as u32);
                l += s * cfg.coeff[0][0];
                r += s * cfg.coeff[0][1];
            }
        }
        // Channel 2: square.
        {
            let c = &mut self.snd.ch[1];
            if c.on {
                let step = (c.pos >> 18) & 7;
                let s = (((cfg.duty1 >> step) & 1) as i32) * c.envol;
                c.pos = c.pos.wrapping_add(c.freq as u32);
                l += s * cfg.coeff[1][0];
                r += s * cfg.coeff[1][1];
            }
        }
        // Channel 3: wave.
        {
            let c = &mut self.snd.ch[2];
            if c.on && cfg.wave_shift >= 0 {
                let s = (c.envol - 8) << cfg.wave_shift;
                l += s * cfg.coeff[2][0];
                r += s * cfg.coeff[2][1];
            }
        }
        // Channel 4: noise.
        {
            let c = &mut self.snd.ch[3];
            if c.on {
                let bit = if cfg.noise7 {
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
                l += s * cfg.coeff[3][0];
                r += s * cfg.coeff[3][1];
            }
        }

        if !out.is_null() {
            unsafe {
                *out = l as i16;
                *out.add(1) = r as i16;
            }
        }
    }

    /// CPU read of 0xFF10..0xFF3F with unused bits forced as the hardware
    /// reads them.
    pub(crate) fn sound_read(&mut self, r: u8) -> u8 {
        self.sound_sync();
        self.sound_emulate();
        match r {
            0x10 => self.ioregs[0x10] | 0x80,
            0x11 => self.ioregs[0x11] | 0x3F,
            0x12 => self.ioregs[0x12],
            0x13 => 0xFF,
            0x14 => (self.ioregs[0x14] & 0x40) | 0xBF,
            0x15 => 0xFF,
            0x16 => self.ioregs[0x16] | 0x3F,
            0x17 => self.ioregs[0x17],
            0x18 => 0xFF,
            0x19 => (self.ioregs[0x19] & 0x40) | 0xBF,
            0x1A => self.ioregs[0x1A] | 0x7F,
            0x1B => 0xFF,
            0x1C => (self.ioregs[0x1C] & 0x60) | 0x9F,
            0x1D => 0xFF,
            0x1E => (self.ioregs[0x1E] & 0x40) | 0xBF,
            0x1F => 0xFF,
            0x20 => 0xFF,
            0x21 => self.ioregs[0x21],
            0x22 => self.ioregs[0x22],
            0x23 => (self.ioregs[0x23] & 0x40) | 0xBF,
            0x24 => self.ioregs[0x24],
            0x25 => self.ioregs[0x25],
            0x26 => {
                let mut v = (self.ioregs[NR52] & 0x80) | 0x70;
                for i in 0..4 {
                    if self.snd.ch[i].on {
                        v |= 1 << i;
                    }
                }
                v
            }
            0x27..=0x2F => 0xFF,
            0x30..=0x3F => {
                let idx = if self.snd.ch[2].on {
                    ((self.snd.ch[2].endir >> 1) & 15) as usize
                } else {
                    (r - 0x30) as usize
                };
                self.snd.wave[idx]
            }
            _ => 0xFF,
        }
    }

    #[inline]
    fn wave_store(&mut self, idx: usize, b: u8) {
        let idx = idx & 15;
        self.snd.wave[idx] = b;
        self.ioregs[0x30 + idx] = b;
    }

    fn write_wave_ram(&mut self, r: u8, b: u8) {
        if self.snd.ch[2].on {
            let idx = ((self.snd.ch[2].endir >> 1) & 15) as usize;
            self.wave_store(idx, b);
        } else {
            self.wave_store((r - 0x30) as usize, b);
        }
    }

    /// Handles a write to NRx4: length-enable transitions, the extra length
    /// clock quirk, trigger length reload and channel activation. Returns
    /// whether a trigger bit was set.
    fn write_nrx4(&mut self, ch: usize, b: u8) -> bool {
        let reg = NX4[ch];
        let trigger = b & 0x80 != 0;
        let old_enabled = self.ioregs[reg] & 0x40 != 0;
        let new_enabled = b & 0x40 != 0;
        self.ioregs[reg] = b;
        let next_len = (self.snd.frame & 1) == 1;
        let max_len = Self::max_length(ch);
        let dac = self.dac_enabled(ch);
        let c = &mut self.snd.ch[ch];
        if !old_enabled && new_enabled && !next_len && c.cnt > 0 {
            c.cnt -= 1;
            if !trigger && c.cnt == 0 {
                c.on = false;
            }
        }
        if trigger {
            if c.cnt == 0 {
                c.cnt = max_len;
                if new_enabled && !next_len {
                    c.cnt -= 1;
                }
            }
            if dac {
                c.on = true;
            }
        }
        trigger
    }

    fn trigger_envelope(&mut self, ch: usize) {
        let vol = (self.ioregs[match ch { 0 => NR12, 1 => NR22, _ => NR42 }] >> 4) as i32;
        let period = (self.ioregs[match ch { 0 => NR12, 1 => NR22, _ => NR42 }] & 7) as i32;
        let c = &mut self.snd.ch[ch];
        c.envol = vol;
        c.enlen = period;
        c.encnt = if period != 0 { period } else { 8 };
        if self.snd.frame + 1 == 7 {
            c.encnt += 1;
        }
    }

    fn trigger_sweep(&mut self) {
        let nr10 = self.ioregs[NR10];
        let period = ((nr10 >> 4) & 7) as i32;
        let shift = (nr10 & 7) as i32;
        let neg = nr10 & 8 != 0;
        let freq = (((self.ioregs[NR14] & 7) as i32) << 8) | self.ioregs[NR13] as i32;
        let c = &mut self.snd.ch[0];
        c.swfreq = freq;
        c.swlen = if period != 0 || shift != 0 { 1 } else { 0 };
        c.swcnt = if period != 0 { period } else { 8 };
        if shift != 0 {
            if neg {
                c.swlen |= 2;
            }
            if Self::sweep_calc(freq, neg, shift) > 2047 {
                c.on = false;
            }
        }
    }

    pub(crate) fn sound_write(&mut self, r: u8, b: u8) {
        self.sound_sync();
        self.sound_emulate();
        if (0x30..=0x3F).contains(&r) {
            self.write_wave_ram(r, b);
            return;
        }
        if r == NR52 as u8 {
            let was = self.ioregs[NR52] & 0x80 != 0;
            let now = b & 0x80 != 0;
            if was && !now {
                self.sound_off();
            } else if !was && now {
                self.ioregs[NR52] = 0x80;
                self.snd.frame = 7;
                self.snd.ch[2].envol = 0;
            } else {
                self.ioregs[NR52] = if now { 0x80 } else { 0 };
            }
            return;
        }
        if self.ioregs[NR52] & 0x80 == 0 {
            return;
        }
        let ri = r as usize;
        match r {
            x if x == NR10 as u8 => {
                let old = self.ioregs[NR10];
                self.ioregs[ri] = b;
                if old & 8 != 0 && b & 8 == 0 && (self.snd.ch[0].swlen & 2) != 0 {
                    self.snd.ch[0].on = false;
                }
            }
            x if x == NR11 as u8 => {
                self.ioregs[ri] = b;
                let c = &mut self.snd.ch[0];
                c.len = 64;
                c.cnt = 64 - (b & 63) as i32;
            }
            x if x == NR12 as u8 => {
                self.ioregs[ri] = b;
                let c = &mut self.snd.ch[0];
                c.enlen = (b & 7) as i32;
                c.endir = if b & 8 != 0 { 1 } else { -1 };
                if b & 0xF8 == 0 {
                    c.on = false;
                }
            }
            x if x == NR13 as u8 => {
                self.ioregs[ri] = b;
                self.s1_freq();
            }
            x if x == NR14 as u8 => {
                let was_on = self.snd.ch[0].on;
                let trig = self.write_nrx4(0, b);
                self.s1_freq();
                if trig {
                    self.trigger_envelope(0);
                    self.trigger_sweep();
                    if !was_on {
                        self.snd.ch[0].pos = 0;
                    }
                }
            }
            x if x == NR21 as u8 => {
                self.ioregs[ri] = b;
                let c = &mut self.snd.ch[1];
                c.len = 64;
                c.cnt = 64 - (b & 63) as i32;
            }
            x if x == NR22 as u8 => {
                self.ioregs[ri] = b;
                let c = &mut self.snd.ch[1];
                c.enlen = (b & 7) as i32;
                c.endir = if b & 8 != 0 { 1 } else { -1 };
                if b & 0xF8 == 0 {
                    c.on = false;
                }
            }
            x if x == NR23 as u8 => {
                self.ioregs[ri] = b;
                self.s2_freq();
            }
            x if x == NR24 as u8 => {
                let was_on = self.snd.ch[1].on;
                let trig = self.write_nrx4(1, b);
                self.s2_freq();
                if trig {
                    self.trigger_envelope(1);
                    if !was_on {
                        self.snd.ch[1].pos = 0;
                    }
                }
            }
            x if x == NR30 as u8 => {
                self.ioregs[ri] = b;
                if b & 0x80 == 0 {
                    self.snd.ch[2].on = false;
                }
            }
            x if x == NR31 as u8 => {
                self.ioregs[ri] = b;
                let c = &mut self.snd.ch[2];
                c.len = 256;
                c.cnt = 256 - b as i32;
            }
            x if x == NR32 as u8 => {
                self.ioregs[ri] = b;
            }
            x if x == NR33 as u8 => {
                self.ioregs[ri] = b;
                self.s3_period();
            }
            x if x == NR34 as u8 => {
                let was_on = self.snd.ch[2].on;
                let trig = self.write_nrx4(2, b);
                self.s3_period();
                if trig {
                  //  On CGB, retriggering while active does not corrupt wave RAM;
                  //  the sample index resets and playback starts after a short delay.
                    let c = &mut self.snd.ch[2];
                    c.endir = 0;
                    c.encnt = c.enlen + WAVE_TRIGGER_DELAY;
                    if !was_on {
                        c.envol = 0;
                    }
                }
            }
            x if x == NR41 as u8 => {
                self.ioregs[ri] = b;
                let c = &mut self.snd.ch[3];
                c.len = 64;
                c.cnt = 64 - (b & 63) as i32;
            }
            x if x == NR42 as u8 => {
                self.ioregs[ri] = b;
                let c = &mut self.snd.ch[3];
                c.enlen = (b & 7) as i32;
                c.endir = if b & 8 != 0 { 1 } else { -1 };
                if b & 0xF8 == 0 {
                    c.on = false;
                }
            }
            x if x == NR43 as u8 => {
                self.ioregs[ri] = b;
                self.s4_freq();
            }
            x if x == NR44 as u8 => {
                let trig = self.write_nrx4(3, b);
                self.s4_freq();
                if trig {
                    self.trigger_envelope(3);
                    let c = &mut self.snd.ch[3];
                    c.pos = 0;
                    c.lfsr7 = 0x40;
                    c.lfsr15 = 0x4000;
                }
            }
            x if x == NR50 as u8 => self.ioregs[ri] = b,
            x if x == NR51 as u8 => self.ioregs[ri] = b,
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

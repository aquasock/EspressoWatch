//! Register-level APU, ported from gnuboy's `sound.c`. The core keeps the
//! channel state and NR52 behaviour accurate; audio sample output is skipped
//! because the watch has no audio sink wired up.

use crate::tables::{CGBWAVE, DMGWAVE, FREQTAB};
use crate::*;

#[derive(Clone, Copy, Default)]
pub(crate) struct SoundCh {
    pub on: bool,
    pub pos: u32,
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

impl Gnuboy {
    #[inline(always)]
    pub(crate) fn sound_advance(&mut self, count: i32) {
        self.snd.cycles += count;
    }

    #[inline(never)]
    fn s1_freq(&mut self) {
        let nr13 = self.ioregs[RI_NR13] as i32;
        let nr14 = self.ioregs[RI_NR14] as i32;
        let d = 2048 - (((nr14 & 7) << 8) + nr13);
        let rate = self.snd.rate;
        self.snd.ch[0].freq = if rate > (d << 4) { 0 } else { (rate << 17) / d };
    }

    #[inline(never)]
    fn s2_freq(&mut self) {
        let nr23 = self.ioregs[RI_NR23] as i32;
        let nr24 = self.ioregs[RI_NR24] as i32;
        let d = 2048 - (((nr24 & 7) << 8) + nr23);
        let rate = self.snd.rate;
        self.snd.ch[1].freq = if rate > (d << 4) { 0 } else { (rate << 17) / d };
    }

    #[inline(never)]
    fn s3_freq(&mut self) {
        let nr33 = self.ioregs[RI_NR33] as i32;
        let nr34 = self.ioregs[RI_NR34] as i32;
        let d = 2048 - (((nr34 & 7) << 8) + nr33);
        let rate = self.snd.rate;
        self.snd.ch[2].freq = if rate > (d << 3) { 0 } else { (rate << 21) / d };
    }

    #[inline(never)]
    fn s4_freq(&mut self) {
        let nr43 = self.ioregs[RI_NR43] as i32;
        let mut f = (FREQTAB[(nr43 & 7) as usize] >> (nr43 >> 4)) * self.snd.rate;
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
            let sr = self.samplerate as i64;
            self.snd.rate = (((1i64 << 21) + sr / 2) / sr) as i32;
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
        while self.snd.cycles >= self.snd.rate {
            self.snd.cycles -= self.snd.rate;
            let rate = self.snd.rate;

            if self.snd.ch[0].on {
                self.snd.ch[0].pos = self.snd.ch[0].pos.wrapping_add(self.snd.ch[0].freq as u32);
                if self.ioregs[RI_NR14] & 64 != 0 {
                    self.snd.ch[0].cnt += rate;
                    if self.snd.ch[0].cnt >= self.snd.ch[0].len {
                        self.snd.ch[0].on = false;
                    }
                }
                if self.snd.ch[0].enlen != 0 {
                    self.snd.ch[0].encnt += rate;
                    if self.snd.ch[0].encnt >= self.snd.ch[0].enlen {
                        self.snd.ch[0].encnt -= self.snd.ch[0].enlen;
                        self.snd.ch[0].envol += self.snd.ch[0].endir;
                        if self.snd.ch[0].envol < 0 {
                            self.snd.ch[0].envol = 0;
                        }
                        if self.snd.ch[0].envol > 15 {
                            self.snd.ch[0].envol = 15;
                        }
                    }
                }
                if self.snd.ch[0].swlen != 0 {
                    self.snd.ch[0].swcnt += rate;
                    if self.snd.ch[0].swcnt >= self.snd.ch[0].swlen {
                        self.snd.ch[0].swcnt -= self.snd.ch[0].swlen;
                        let mut f = self.snd.ch[0].swfreq;
                        let nr10 = self.ioregs[RI_NR10];
                        if nr10 & 8 != 0 {
                            f -= f >> (nr10 & 7);
                        } else {
                            f += f >> (nr10 & 7);
                        }
                        if f > 2047 {
                            self.snd.ch[0].on = false;
                        } else {
                            self.snd.ch[0].swfreq = f;
                            self.ioregs[RI_NR13] = f as u8;
                            self.ioregs[RI_NR14] = (self.ioregs[RI_NR14] & 0xF8)
                                | ((f >> 8) as u8);
                            self.s1_freq();
                        }
                    }
                }
            }

            if self.snd.ch[1].on {
                self.snd.ch[1].pos = self.snd.ch[1].pos.wrapping_add(self.snd.ch[1].freq as u32);
                if self.ioregs[RI_NR24] & 64 != 0 {
                    self.snd.ch[1].cnt += rate;
                    if self.snd.ch[1].cnt >= self.snd.ch[1].len {
                        self.snd.ch[1].on = false;
                    }
                }
                if self.snd.ch[1].enlen != 0 {
                    self.snd.ch[1].encnt += rate;
                    if self.snd.ch[1].encnt >= self.snd.ch[1].enlen {
                        self.snd.ch[1].encnt -= self.snd.ch[1].enlen;
                        self.snd.ch[1].envol += self.snd.ch[1].endir;
                        if self.snd.ch[1].envol < 0 {
                            self.snd.ch[1].envol = 0;
                        }
                        if self.snd.ch[1].envol > 15 {
                            self.snd.ch[1].envol = 15;
                        }
                    }
                }
            }

            if self.snd.ch[2].on {
                self.snd.ch[2].pos = self.snd.ch[2].pos.wrapping_add(self.snd.ch[2].freq as u32);
                if self.ioregs[RI_NR34] & 64 != 0 {
                    self.snd.ch[2].cnt += rate;
                    if self.snd.ch[2].cnt >= self.snd.ch[2].len {
                        self.snd.ch[2].on = false;
                    }
                }
            }

            if self.snd.ch[3].on {
                self.snd.ch[3].pos = self.snd.ch[3].pos.wrapping_add(self.snd.ch[3].freq as u32);
                if self.ioregs[RI_NR44] & 64 != 0 {
                    self.snd.ch[3].cnt += rate;
                    if self.snd.ch[3].cnt >= self.snd.ch[3].len {
                        self.snd.ch[3].on = false;
                    }
                }
                if self.snd.ch[3].enlen != 0 {
                    self.snd.ch[3].encnt += rate;
                    if self.snd.ch[3].encnt >= self.snd.ch[3].enlen {
                        self.snd.ch[3].encnt -= self.snd.ch[3].enlen;
                        self.snd.ch[3].envol += self.snd.ch[3].endir;
                        if self.snd.ch[3].envol < 0 {
                            self.snd.ch[3].envol = 0;
                        }
                        if self.snd.ch[3].envol > 15 {
                            self.snd.ch[3].envol = 15;
                        }
                    }
                }
            }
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


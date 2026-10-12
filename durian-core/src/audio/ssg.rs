//! The YM2610's SSG: three square-wave tones, one noise LFSR and one envelope generator, YM2149
//! compatible (datasheet; wiki "SSG"). Clocked here at 500 kHz (8 MHz / 16): a tone flips every
//! period ticks (f = 250000 / period, the wiki's formula), the noise shifts every period ticks
//! of half that rate, and the envelope steps (32 steps a period) every period ticks.

/// 32-step output levels: 1.5 dB apart (the YM2149's envelope DAC), step 0 silent. Scaled so all
/// three channels at full volume stay well inside an i16.
const LEVELS: [u16; 32] = {
    // 8192 * 10^((s - 31) * 1.5 / 20), computed in integer steps of 1.5 dB (x 0.84140)
    let mut t = [0u16; 32];
    let mut v: u64 = 8192 << 16;
    let mut s = 31;
    while s > 0 {
        t[s] = (v >> 16) as u16;
        v = v * 55142 / 65536;
        s -= 1;
    }
    t
};

#[derive(Clone, Default)]
#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub struct Ssg {
    pub regs: [u8; 16],
    tone_count: [u16; 3],
    tone_out: [bool; 3],
    noise_count: u16,
    noise_div: bool,
    lfsr: u32,
    env_count: u32,
    env_step: u8,
    env_holding: bool,
    env_attack: bool,
    env_alt_flip: bool,
}

impl Ssg {
    pub fn new() -> Ssg {
        Ssg { lfsr: 1, ..Default::default() }
    }

    pub fn write(&mut self, reg: u8, v: u8) {
        let reg = reg as usize & 0xF;
        self.regs[reg] = v;
        if reg == 0xD {
            // a shape write restarts the envelope
            self.env_count = 0;
            self.env_step = 0;
            self.env_holding = false;
            self.env_alt_flip = false;
            self.env_attack = v & 4 != 0;
        }
    }

    fn tone_period(&self, ch: usize) -> u16 {
        let p = self.regs[ch * 2] as u16 | ((self.regs[ch * 2 + 1] as u16 & 0xF) << 8);
        p.max(1)
    }

    /// The envelope's current 5-bit level.
    fn env_level(&self) -> u8 {
        if self.env_attack { self.env_step } else { 31 - self.env_step }
    }

    /// One 500 kHz tick.
    fn tick(&mut self) {
        for ch in 0..3 {
            self.tone_count[ch] += 1;
            if self.tone_count[ch] >= self.tone_period(ch) {
                self.tone_count[ch] = 0;
                self.tone_out[ch] = !self.tone_out[ch];
            }
        }
        self.noise_div = !self.noise_div;
        if self.noise_div {
            self.noise_count += 1;
            if self.noise_count >= (self.regs[6] as u16 & 0x1F).max(1) {
                self.noise_count = 0;
                // 17-bit LFSR, taps 0 and 3 (YM2149)
                let bit = (self.lfsr ^ (self.lfsr >> 3)) & 1;
                self.lfsr = (self.lfsr >> 1) | (bit << 16);
            }
        }
        let ep = (self.regs[0xB] as u32 | (self.regs[0xC] as u32) << 8).max(1);
        self.env_count += 1;
        if self.env_count >= ep {
            self.env_count = 0;
            if !self.env_holding {
                self.env_step += 1;
                if self.env_step == 32 {
                    let shape = self.regs[0xD];
                    let (cont, alt, hold) = (shape & 8 != 0, shape & 2 != 0, shape & 1 != 0);
                    if !cont {
                        // shapes 0-7: one ramp, then silence
                        self.env_holding = true;
                        self.env_attack = false;
                        self.env_step = 31;
                    } else if hold {
                        self.env_holding = true;
                        if alt {
                            self.env_attack = !self.env_attack;
                        }
                        self.env_step = 31;
                    } else {
                        self.env_step = 0;
                        if alt {
                            self.env_attack = !self.env_attack;
                        }
                    }
                }
            }
        }
    }

    /// Runs `ticks` 500 kHz ticks and returns the mixed output at the end (mono, >= 0).
    pub fn run(&mut self, ticks: u32) -> i32 {
        for _ in 0..ticks {
            self.tick();
        }
        self.output()
    }

    pub fn output(&self) -> i32 {
        let mix = self.regs[7];
        let noise = self.lfsr & 1 != 0;
        let mut out = 0i32;
        for ch in 0..3 {
            let tone_on = mix & (1 << ch) == 0;
            let noise_on = mix & (8 << ch) == 0;
            let high = (self.tone_out[ch] || !tone_on) && (noise || !noise_on);
            if !high {
                continue;
            }
            let vol = self.regs[8 + ch];
            let step = if vol & 0x10 != 0 {
                self.env_level()
            } else if vol & 0xF == 0 {
                0
            } else {
                (vol & 0xF) * 2 + 1
            };
            out += LEVELS[step as usize] as i32;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_1_5_db_apart() {
        assert_eq!(LEVELS[0], 0);
        assert_eq!(LEVELS[31], 8192);
        assert!((LEVELS[29] as i32 - 5800).abs() < 20, "{}", LEVELS[29]); // -3 dB
    }

    #[test]
    fn tone_frequency() {
        let mut s = Ssg::new();
        s.write(0, 0x38);
        s.write(1, 0x02); // 568: 440 Hz
        s.write(7, 0b111110);
        s.write(8, 0x0F);
        let mut flips = 0;
        let mut last = s.output();
        for _ in 0..500_000 {
            let o = s.run(1);
            if o != last {
                flips += 1;
                last = o;
            }
        }
        // one second: 880 edges for 440 Hz
        assert!((flips - 880i32).abs() <= 2, "{flips}");
    }

    #[test]
    fn envelope_one_shot_decay() {
        let mut s = Ssg::new();
        s.write(0xB, 1);
        s.write(0xD, 0x00); // \___
        s.write(7, 0x3F); // everything off: output follows the volume
        s.write(8, 0x10);
        assert_eq!(s.output(), LEVELS[31] as i32);
        s.run(31);
        assert_eq!(s.output(), LEVELS[0] as i32);
        s.run(100);
        assert_eq!(s.output(), 0, "holds at silence");
        s.write(0xD, 0x0E); // /\/\ alternating
        s.run(32);
        assert_eq!(s.env_level(), 31, "came down after rising");
    }
}

//! The YM2610's sample players.
//!
//! ADPCM-A: 6 channels at 18.5 kHz, 4-bit codes decoding to 12 bits, decoded with the
//! Dialogic/OKI ADPCM algorithm (its published 49-step table and index adjustments). The
//! YM2610's documents don't give the decoder; the choices are in COMPAT "YM2610".
//! ADPCM-B: 1 channel, 1.8-55.5 kHz, the datasheet's decoder (YM2610_ADPCM-B_Decode), stepped by
//! Delta-N / 65536 per 55.5 kHz tick and linearly interpolated ("linear interpolation rate
//! 55.5 kHz").
//! Addresses are in 256-byte units; the end address names the last 256-byte block played.

/// The Dialogic/OKI step sizes.
const STEPS: [i16; 49] = [
    16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279,
    307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552,
];
const INDEX_ADJ: [i8; 8] = [-1, -1, -1, -1, 2, 5, 7, 9];

/// The datasheet's ADPCM-B step multipliers (/64).
const B_STEPS: [i32; 8] = [57, 57, 57, 57, 77, 102, 128, 153];

/// Attenuation in 0.75 dB steps -> a 16.16 gain (index 0 = 0 dB).
pub(crate) fn gain(atten_steps: u32) -> i32 {
    // 10^(-0.75/20) = 0.917276 in 16.16
    let mut g: i64 = 65536;
    for _ in 0..atten_steps.min(127) {
        g = g * 60114 / 65536;
    }
    g as i32
}

#[derive(Clone, Default)]
#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub struct AChannel {
    pub on: bool,
    pub start: u32,
    pub end: u32,
    pub level: u8,
    pub pan: u8,
    addr: u32,
    nibble: bool,
    acc: i16,
    index: u8,
}

impl AChannel {
    fn key_on(&mut self) {
        self.on = true;
        self.addr = self.start << 8;
        self.nibble = false;
        self.acc = 0;
        self.index = 0;
    }

    /// Decodes the next code; returns `true` when the channel ran past its end.
    fn step(&mut self, rom: &[u8]) -> bool {
        let byte = rom.get(self.addr as usize).copied().unwrap_or(0);
        let code = if self.nibble { byte & 0xF } else { byte >> 4 };
        let step = STEPS[self.index as usize];
        let mut diff = step >> 3;
        if code & 4 != 0 {
            diff += step;
        }
        if code & 2 != 0 {
            diff += step >> 1;
        }
        if code & 1 != 0 {
            diff += step >> 2;
        }
        let v = if code & 8 != 0 { self.acc - diff } else { self.acc + diff };
        self.acc = v.clamp(-2048, 2047);
        self.index = (self.index as i8 + INDEX_ADJ[code as usize & 7]).clamp(0, 48) as u8;
        if self.nibble {
            // the address counts within a 1 MiB page (wiki "ADPCM": samples can't cross pages)
            let last = (self.end << 8) | 0xFF;
            if self.addr & 0xFFFFF == last & 0xFFFFF {
                return true;
            }
            self.addr = (self.addr & 0xF0_0000) | ((self.addr + 1) & 0xF_FFFF);
        }
        self.nibble = !self.nibble;
        false
    }
}

#[derive(Clone, Default)]
#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub struct AdpcmA {
    pub ch: [AChannel; 6],
    pub total_level: u8,
    /// End flags (bits 0-5), as port 6 reads them.
    pub flags: u8,
    /// Masked flags (register $1C bits 0-5).
    pub mask: u8,
    out: [i16; 6],
}

impl AdpcmA {
    /// A write to port 6/7 register `reg` (< $30).
    pub fn write(&mut self, reg: u8, v: u8) {
        match reg {
            0x00 => {
                for i in 0..6 {
                    if v & (1 << i) != 0 {
                        if v & 0x80 != 0 {
                            self.ch[i].on = false;
                        } else {
                            self.ch[i].key_on();
                        }
                    }
                }
            }
            0x01 => self.total_level = v & 0x3F,
            0x08..=0x0D => {
                let c = &mut self.ch[reg as usize - 8];
                c.level = v & 0x1F;
                c.pan = v >> 6;
            }
            0x10..=0x15 => set_lo(&mut self.ch[reg as usize - 0x10].start, v),
            0x18..=0x1D => set_hi(&mut self.ch[reg as usize - 0x18].start, v),
            0x20..=0x25 => set_lo(&mut self.ch[reg as usize - 0x20].end, v),
            0x28..=0x2D => set_hi(&mut self.ch[reg as usize - 0x28].end, v),
            _ => {}
        }
    }

    /// One 18.5 kHz tick: each playing channel decodes a code.
    pub fn tick(&mut self, rom: &[u8]) {
        for i in 0..6 {
            let c = &mut self.ch[i];
            if !c.on {
                self.out[i] = 0;
                continue;
            }
            if c.step(rom) {
                c.on = false;
                if self.mask & (1 << i) == 0 {
                    self.flags |= 1 << i;
                }
            }
            self.out[i] = c.acc;
        }
    }

    /// The mix (left, right), 12-bit samples scaled by the levels, in 16-bit range.
    pub fn output(&self) -> (i32, i32) {
        let total = 63 - self.total_level as u32;
        let (mut l, mut r) = (0i32, 0i32);
        for (c, &o) in self.ch.iter().zip(&self.out) {
            if o == 0 || c.pan == 0 {
                continue;
            }
            let g = gain(total + (31 - c.level as u32)) as i64;
            let s = (((o as i64 * 16) * g) >> 16) as i32;
            if c.pan & 2 != 0 {
                l += s;
            }
            if c.pan & 1 != 0 {
                r += s;
            }
        }
        (l, r)
    }
}

fn set_lo(a: &mut u32, v: u8) {
    *a = (*a & 0xFF00) | v as u32;
}

fn set_hi(a: &mut u32, v: u8) {
    *a = (*a & 0x00FF) | (v as u32) << 8;
}

#[derive(Clone, Default)]
#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub struct AdpcmB {
    pub control: u8,
    pub pan: u8,
    pub start: u32,
    pub end: u32,
    pub delta_n: u16,
    pub volume: u8,
    pub playing: bool,
    addr: u32,
    nibble: bool,
    pos: u32,
    xn: i32,
    step: i32,
    prev: i32,
}

impl AdpcmB {
    /// A write to port 4/5 register `reg` ($10-$1B).
    pub fn write(&mut self, reg: u8, v: u8) {
        match reg {
            0x10 => {
                self.control = v;
                if v & 0x01 != 0 {
                    self.playing = false;
                    self.control &= !0x90;
                } else if v & 0x80 != 0 {
                    self.playing = true;
                    self.addr = self.start << 8;
                    self.nibble = false;
                    self.pos = 0;
                    self.xn = 0;
                    self.step = 127;
                    self.prev = 0;
                }
            }
            0x11 => self.pan = v >> 6,
            0x12 => set_lo(&mut self.start, v),
            0x13 => set_hi(&mut self.start, v),
            0x14 => set_lo(&mut self.end, v),
            0x15 => set_hi(&mut self.end, v),
            0x19 => self.delta_n = (self.delta_n & 0xFF00) | v as u16,
            0x1A => self.delta_n = (self.delta_n & 0x00FF) | (v as u16) << 8,
            0x1B => self.volume = v,
            _ => {}
        }
    }

    fn decode(&mut self, rom: &[u8]) -> bool {
        let byte = rom.get(self.addr as usize).copied().unwrap_or(0);
        let code = if self.nibble { byte & 0xF } else { byte >> 4 } as i32;
        let i = ((code & 7) * 2 + 1) * self.step / 8;
        self.prev = self.xn;
        self.xn = if code & 8 != 0 { self.xn - i } else { self.xn + i }.clamp(-32768, 32767);
        self.step = (self.step * B_STEPS[code as usize & 7] / 64).clamp(127, 24576);
        if self.nibble {
            let last = (self.end << 8) | 0xFF;
            if self.addr == last {
                if self.control & 0x10 != 0 {
                    self.addr = self.start << 8;
                    self.xn = 0;
                    self.step = 127;
                } else {
                    self.playing = false;
                    self.nibble = false;
                    return true;
                }
            } else {
                self.addr = (self.addr + 1) & 0xFF_FFFF;
            }
        }
        self.nibble = !self.nibble;
        false
    }

    /// One 55.5 kHz tick. Returns `true` when the sample ended (the caller raises flag B).
    pub fn tick(&mut self, rom: &[u8]) -> bool {
        if !self.playing {
            return false;
        }
        self.pos += self.delta_n as u32;
        let mut ended = false;
        while self.pos >= 0x10000 {
            self.pos -= 0x10000;
            if self.decode(rom) {
                ended = true;
                break;
            }
        }
        ended
    }

    pub fn output(&self) -> (i32, i32) {
        if !self.playing || self.pan == 0 {
            return (0, 0);
        }
        // linear interpolation between the last two decoded samples
        let f = self.pos as i64;
        let s = (self.prev as i64 * (0x10000 - f) + self.xn as i64 * f) >> 16;
        let s = ((s * self.volume as i64) >> 8) as i32;
        (if self.pan & 2 != 0 { s } else { 0 }, if self.pan & 1 != 0 { s } else { 0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gain_steps() {
        assert_eq!(gain(0), 65536);
        let g8 = gain(8); // -6 dB
        assert!((g8 - 32845).abs() < 100, "{g8}");
    }

    #[test]
    fn adpcm_a_plays_to_its_end_and_flags() {
        let mut a = AdpcmA::default();
        let rom = vec![0x08u8; 0x300]; // alternating +min / -min: stays near zero
        a.write(0x10, 1); // start $000100
        a.write(0x20, 1); // end block $01: bytes $100-$1FF
        a.write(0x08, 0xDF);
        a.write(0x01, 0x3F);
        a.write(0x00, 0x01);
        let mut ticks = 0;
        while a.ch[0].on {
            a.tick(&rom);
            ticks += 1;
            assert!(a.ch[0].acc.abs() < 64, "{}", a.ch[0].acc);
        }
        assert_eq!(ticks, 512, "256 bytes, 2 codes each");
        assert_eq!(a.flags, 1);
        // masked: no flag
        a.flags = 0;
        a.mask = 1;
        a.write(0x00, 0x01);
        while a.ch[0].on {
            a.tick(&rom);
        }
        assert_eq!(a.flags, 0);
    }

    #[test]
    fn adpcm_a_step_and_clamp() {
        let mut c = AChannel { end: 0xFFFF, ..Default::default() };
        c.key_on();
        let rom = vec![0x77u8; 64]; // max positive codes
        for _ in 0..100 {
            c.step(&rom);
        }
        assert_eq!(c.acc, 2047, "clamps at 12 bits");
        assert_eq!(c.index, 48);
    }

    #[test]
    fn adpcm_b_matches_the_datasheet_decoder() {
        // the datasheet's decode loop, run directly over the same bytes
        let rom: Vec<u8> = (0..256u32).map(|i| (i * 37 + 11) as u8).collect();
        let mut want = Vec::new();
        let (mut xn, mut step) = (0i64, 127i64);
        for i in 0..512 {
            let code = ((rom[i / 2] >> if i % 2 == 0 { 4 } else { 0 }) & 0xF) as i64;
            let d = ((code & 7) * 2 + 1) * step / 8;
            xn = if code & 8 != 0 { xn - d } else { xn + d }.clamp(-32768, 32767);
            step = (step * B_STEPS[code as usize & 7] as i64 / 64).clamp(127, 24576);
            want.push(xn as i32);
        }
        let mut b = AdpcmB::default();
        b.write(0x14, 0);
        b.write(0x15, 0);
        b.write(0x19, 0xFF);
        b.write(0x1A, 0xFF);
        b.write(0x10, 0x80);
        let mut got = Vec::new();
        let mut ended = false;
        // Delta-N $FFFF: one code per tick, almost
        b.delta_n = 0;
        b.pos = 0;
        for _ in 0..512 {
            b.pos = 0x10000;
            b.delta_n = 0;
            ended |= b.tick(&rom);
            got.push(b.xn);
        }
        assert_eq!(got, want);
        assert!(ended && !b.playing, "stops at the end block");
    }

    #[test]
    fn adpcm_b_rate_and_repeat() {
        let rom = vec![0x08u8; 0x200];
        let mut b = AdpcmB::default();
        b.write(0x14, 0);
        b.write(0x19, 0x00);
        b.write(0x1A, 0x80); // Delta-N $8000: one code every 2 ticks
        b.write(0x10, 0x90); // start + repeat
        for _ in 0..1024 {
            assert!(!b.tick(&rom));
        }
        assert!(b.playing, "repeat loops");
        assert_eq!(b.addr, 0, "512 codes = one pass of 256 bytes, back at the start");
    }
}

//! The YM2610 (wiki "YM2610 registers", "YM2610 timers"; the datasheet and the application
//! manual): the Z80's four ports, the timers and their IRQ, and the mix to 44.1 kHz stereo.
//!
//! The chip runs off the 8 MHz master clock. Its output rate is 8 MHz / 144 = 55.5 kHz: every
//! output tick the SSG runs 9 of its 500 kHz ticks, ADPCM-B steps, and every third tick ADPCM-A
//! decodes, and the FM makes one sample. The FM is Plum's OPN core (`super::opn`, a copy;
//! CLEAN-ROOM): the YM2610 has four of its six channels, numbered 2, 3, 5 and 6 (the core's 1, 2,
//! 4 and 5), and its register layout is the OPN's, so FM writes pass through unchanged.

use super::adpcm::{AdpcmA, AdpcmB};
use super::opn::Opn;
use super::ssg::Ssg;

/// Master clocks per output tick (55.5 kHz).
pub const CLOCKS_PER_TICK: u32 = 144;
/// The host output rate.
pub const OUT_RATE: u32 = 44_100;
/// The master clock.
pub const MASTER: u32 = 8_000_000;
/// The OPN core's channels the YM2610 has (its FM channels 2, 3, 5 and 6).
pub const FM_CHANNELS: [usize; 4] = [1, 2, 4, 5];

/// The mix (provisional until the listening pass; COMPAT "YM2610" has the measured peaks).
/// Every source gets the same full scale per channel, +-8192: ADPCM-A's channels and ADPCM-B
/// arrive at +-32768 (`adpcm.rs`), the FM's at +-256 (9 bits), and the SSG (mono, analog on the
/// board) keeps its old weight of 1/4 of ADPCM's. Then a master gain of 3/4 leaves headroom: the
/// exit titles peak at -3.6 dBFS or lower.
mod mix {
    /// Numerators over 64.
    pub const ADPCM: i32 = 12; // 1/4 x 3/4
    pub const SSG: i32 = 6; // 1/8 x 3/4
    pub const FM: i32 = 1536; // 32 x 3/4
}

#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub struct Ym2610 {
    /// The address latches of port 4 (A1 = 0) and port 6 (A1 = 1).
    pub addr: [u8; 2],
    /// FM and timer registers, both halves, as written.
    pub fm_regs: Vec<u8>,
    pub fm: Opn,
    pub ssg: Ssg,
    pub a: AdpcmA,
    pub b: AdpcmB,
    pub flag_b: bool,
    /// Register $1C bit 7: flag B masked.
    pub b_mask: bool,
    pub timer_a_load: u16,
    pub timer_b_load: u8,
    pub timer_ctrl: u8,
    /// Master clocks left on each running timer.
    timer_a: Option<u32>,
    timer_b: Option<u32>,
    pub flags: u8,
    clock_rem: u32,
    tick: u32,
    /// The resampler: 55.5 kHz ticks summed into 44.1 kHz frames.
    phase: u32,
    acc: (i64, i64, u32),
}

impl Default for Ym2610 {
    fn default() -> Self {
        Self::new()
    }
}

impl Ym2610 {
    pub fn new() -> Ym2610 {
        Ym2610 {
            addr: [0; 2],
            fm_regs: vec![0; 0x200],
            fm: Opn::new(),
            ssg: Ssg::new(),
            a: AdpcmA::default(),
            b: AdpcmB::default(),
            flag_b: false,
            b_mask: false,
            timer_a_load: 0,
            timer_b_load: 0,
            timer_ctrl: 0,
            timer_a: None,
            timer_b: None,
            flags: 0,
            clock_rem: 0,
            tick: 0,
            phase: 0,
            acc: (0, 0, 0),
        }
    }

    /// A Z80 write to port 4-7 (`port & 3`).
    pub fn write(&mut self, port: u8, v: u8) {
        let hi = (port >> 1) as usize & 1;
        if port & 1 == 0 {
            self.addr[hi] = v;
            return;
        }
        let reg = self.addr[hi];
        if hi == 0 {
            match reg {
                0x00..=0x0F => self.ssg.write(reg, v),
                0x10..=0x1B => self.b.write(reg, v),
                0x1C => {
                    // flag control: 1 resets and masks, 0 unmasks
                    self.a.mask = v & 0x3F;
                    self.a.flags &= !(v & 0x3F);
                    if v & 0x80 != 0 {
                        self.flag_b = false;
                    }
                    self.b_mask = v & 0x80 != 0;
                }
                0x24 => self.timer_a_load = (self.timer_a_load & 3) | (v as u16) << 2,
                0x25 => self.timer_a_load = (self.timer_a_load & !3) | (v as u16 & 3),
                0x26 => self.timer_b_load = v,
                0x27 => {
                    self.timer_control(v);
                    // bits 6-7: channel 3's special mode (the core's channel 2; no CSM on the YM2610)
                    self.fm.set_ch3_special(v & 0xC0 != 0);
                }
                _ => {
                    self.fm_regs[reg as usize] = v;
                    self.fm.write(0, reg, v);
                }
            }
        } else if reg < 0x30 {
            self.a.write(reg, v);
        } else {
            self.fm_regs[0x100 | reg as usize] = v;
            self.fm.write(1, reg, v);
        }
    }

    /// A Z80 read of port 4-7.
    pub fn read(&mut self, port: u8) -> u8 {
        match port & 3 {
            0 => self.flags & 3, // never busy
            1 => {
                let r = self.addr[0];
                if r < 0x10 { self.ssg.regs[r as usize] } else { 0 }
            }
            2 => self.a.flags | if self.flag_b { 0x80 } else { 0 },
            _ => 0,
        }
    }

    fn timer_a_period(&self) -> u32 {
        // 72 * (1024 - TA) / 4 MHz
        144 * (1024 - self.timer_a_load as u32)
    }

    fn timer_b_period(&self) -> u32 {
        // 1152 * (256 - TB) / 4 MHz
        2304 * (256 - self.timer_b_load as u32)
    }

    fn timer_control(&mut self, v: u8) {
        if v & 1 != 0 {
            if self.timer_a.is_none() {
                self.timer_a = Some(self.timer_a_period());
            }
        } else {
            self.timer_a = None;
        }
        if v & 2 != 0 {
            if self.timer_b.is_none() {
                self.timer_b = Some(self.timer_b_period());
            }
        } else {
            self.timer_b = None;
        }
        if v & 0x10 != 0 {
            self.flags &= !1;
        }
        if v & 0x20 != 0 {
            self.flags &= !2;
        }
        self.timer_ctrl = v;
    }

    /// The /IRQ line (to the Z80's INT).
    pub fn irq(&self) -> bool {
        self.flags & 3 != 0
    }

    fn run_timers(&mut self, clocks: u32) {
        if let Some(left) = self.timer_a {
            let mut left = left as i64 - clocks as i64;
            while left <= 0 {
                if self.timer_ctrl & 4 != 0 {
                    self.flags |= 1;
                }
                left += self.timer_a_period() as i64;
            }
            self.timer_a = Some(left as u32);
        }
        if let Some(left) = self.timer_b {
            let mut left = left as i64 - clocks as i64;
            while left <= 0 {
                if self.timer_ctrl & 8 != 0 {
                    self.flags |= 2;
                }
                left += self.timer_b_period() as i64;
            }
            self.timer_b = Some(left as u32);
        }
    }

    /// Master clocks until the next timer event (for the scheduler), if a timer is running.
    pub fn next_timer_event(&self) -> Option<u32> {
        match (self.timer_a, self.timer_b) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Runs `clocks` master clocks, appending 44.1 kHz stereo frames to `out`.
    /// `va` is the ADPCM-A ROM (V1); `vb` the ADPCM-B ROM (V2, or V1 on carts with one bus).
    pub fn run(&mut self, clocks: u32, va: &[u8], vb: &[u8], out: &mut Vec<i16>) {
        self.run_timers(clocks);
        let mut c = self.clock_rem + clocks;
        while c >= CLOCKS_PER_TICK {
            c -= CLOCKS_PER_TICK;
            self.output_tick(va, vb, out);
        }
        self.clock_rem = c;
    }

    fn output_tick(&mut self, va: &[u8], vb: &[u8], out: &mut Vec<i16>) {
        self.tick = self.tick.wrapping_add(1);
        if self.tick.is_multiple_of(3) {
            self.a.tick(va);
        }
        if self.b.tick(vb) && !self.b_mask {
            self.flag_b = true;
        }
        let ssg = self.ssg.run(9);
        let (al, ar) = self.a.output();
        let (bl, br) = self.b.output();
        self.fm.clock();
        let (mut fl, mut fr) = (0i32, 0i32);
        for ch in FM_CHANNELS {
            let o = self.fm.output(ch) as i32;
            let (pl, pr) = self.fm.pan(ch);
            fl += if pl { o } else { 0 };
            fr += if pr { o } else { 0 };
        }
        // relative levels: the SSG is mono and analog on the board; COMPAT "YM2610" has the mix
        let l = ((al + bl) * mix::ADPCM + ssg * mix::SSG + fl * mix::FM) >> 6;
        let r = ((ar + br) * mix::ADPCM + ssg * mix::SSG + fr * mix::FM) >> 6;
        self.acc.0 += l as i64;
        self.acc.1 += r as i64;
        self.acc.2 += 1;
        // 55,555.5 Hz in, 44,100 Hz out: emit when the output phase passes a frame
        self.phase += OUT_RATE * CLOCKS_PER_TICK;
        if self.phase >= MASTER {
            self.phase -= MASTER;
            let n = self.acc.2.max(1) as i64;
            out.push((self.acc.0 / n).clamp(-32768, 32767) as i16);
            out.push((self.acc.1 / n).clamp(-32768, 32767) as i16);
            self.acc = (0, 0, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_rate_is_44100() {
        let mut y = Ym2610::new();
        let mut out = Vec::new();
        y.run(MASTER, &[], &[], &mut out);
        // 55,555 whole ticks fit in a second (80 clocks carry over): 44,099.6 frames
        assert!((44_099..=44_100).contains(&(out.len() / 2)), "{}", out.len() / 2);
    }

    #[test]
    fn timer_a_and_b_flags_and_irq() {
        let mut y = Ym2610::new();
        y.write(0, 0x24);
        y.write(1, 0xFF);
        y.write(0, 0x25);
        y.write(1, 0x03); // TA = 1023: one tick = 144 clocks
        y.write(0, 0x27);
        y.write(1, 0x05); // load + enable A
        let mut out = Vec::new();
        y.run(143, &[], &[], &mut out);
        assert!(!y.irq());
        y.run(1, &[], &[], &mut out);
        assert!(y.irq());
        assert_eq!(y.read(0) & 3, 1);
        y.write(0, 0x27);
        y.write(1, 0x15); // reset flag A, keep running
        assert!(!y.irq());
        // timer B: 2304 * (256 - 255) clocks
        y.write(0, 0x26);
        y.write(1, 0xFF);
        y.write(0, 0x27);
        y.write(1, 0x0A); // load + enable B only
        y.run(2304, &[], &[], &mut out);
        assert_eq!(y.read(0) & 3, 2);
    }

    #[test]
    fn ssg_registers_read_back() {
        let mut y = Ym2610::new();
        y.write(0, 0x08);
        y.write(1, 0x0C);
        y.write(0, 0x08);
        assert_eq!(y.read(1), 0x0C);
        y.write(0, 0x30);
        assert_eq!(y.read(1), 0);
    }

    /// A tone on the YM2610's FM channel 2 (port 4/5 offset 1, the core's channel 1) through the
    /// ports, the key-on code $F1; code $F0 (no channel 1 on the YM2610) keys nothing. The pitch
    /// checks the sample rate: F-number x 2^(block - 1) x (8 MHz / 144) / 2^20.
    #[test]
    fn fm_tone_through_the_ports() {
        let tone = |key: u8, a: u8| {
            let mut y = Ym2610::new();
            let mut w = |port: u8, r: u8, v: u8| {
                y.write(port, r);
                y.write(port + 1, v);
            };
            for op in [0x00u8, 0x04, 0x08, 0x0C] {
                w(a, 0x31 + op, 0x01); // DT 0, MUL 1
                w(a, 0x41 + op, 0x00); // TL 0
                w(a, 0x51 + op, 0x1F); // AR 31
                w(a, 0x81 + op, 0x0F); // RR 15
            }
            w(a, 0xB1, 0x07); // algorithm 7: four carriers
            w(a, 0xB5, 0xC0); // left and right
            w(a, 0xA5, 0x22); // block 4
            w(a, 0xA1, 0x69); // F-number $269: 261.5 Hz (middle C)
            w(0, 0x28, key);
            let mut out = Vec::new();
            y.run(MASTER, &[], &[], &mut out);
            out.iter().step_by(2).copied().collect::<Vec<i16>>()
        };
        let peak = |l: &[i16]| l.iter().map(|&s| (s as i32).abs()).max().unwrap();
        let left = tone(0xF1, 0);
        assert!(peak(&left) > 1000, "channel 2 sounds");
        // one second: rising zero crossings = Hz
        let hz = left.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count();
        let want = 0x269 as f64 * 8.0 * (MASTER as f64 / 144.0) / (1 << 20) as f64;
        assert!((hz as f64 - want).abs() < 3.0, "{hz} Hz, want {want:.1}");
        assert!(peak(&tone(0xF5, 2)) > 1000, "channel 6 (port 6/7 offset 1) sounds");
        assert_eq!(peak(&tone(0xF0, 0)), 0, "code 0 keys no YM2610 channel");
    }

    #[test]
    fn adpcm_a_end_flag_through_the_ports() {
        let mut y = Ym2610::new();
        let rom = vec![0x08u8; 0x200];
        for (r, v) in [(0x10, 0), (0x18, 0), (0x20, 0), (0x28, 0), (0x08, 0xDF), (0x01, 0x3F), (0x00, 0x01)] {
            y.write(2, r);
            y.write(3, v);
        }
        let mut out = Vec::new();
        // 512 codes at 18.5 kHz = 1536 output ticks
        y.run(144 * 1536, &rom, &[], &mut out);
        assert_eq!(y.read(2), 1);
        y.write(0, 0x1C);
        y.write(1, 0x01);
        assert_eq!(y.read(2), 0);
    }
}

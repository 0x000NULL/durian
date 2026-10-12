//! The sound side: the Z80 (4 MHz), its 2 KiB of RAM, the M1 ROM through the four bank windows,
//! the 68000/Z80 command and reply latches, and the YM2610 (wiki "Z80", "Z80 port map", "Z80
//! bankswitching", "Z80 interrupts", "68k/Z80 communication").
//!
//! SM1 (the board's sound BIOS) is not emulated: the cart's M1 is mapped from power-on (CLEAN-ROOM,
//! HLE-BIOS.md).

use crate::audio::ym2610::Ym2610;
use crate::cpu::z80::{Z80, Z80Bus};

/// The bank windows (wiki "Z80 bankswitching"): port $08 selects $F000-$F7FF in 2 KiB units,
/// $09 $E000-$EFFF in 4 KiB, $0A $C000-$DFFF in 8 KiB, $0B $8000-$BFFF in 16 KiB.
const WINDOW_SIZE: [usize; 4] = [0x800, 0x1000, 0x2000, 0x4000];
/// Bank numbers are undefined at power-on; Durian starts them on the linear mapping (COMPAT).
const LINEAR_BANKS: [u8; 4] = [0x1E, 0x0E, 0x06, 0x02];

#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub struct Sound {
    pub z80: Z80,
    pub ram: Vec<u8>,
    pub banks: [u8; 4],
    /// The 68000's command (read on port $00).
    pub command: u8,
    /// The Z80's reply (written on port $0C, read by the 68000 at REG_SOUND).
    pub reply: u8,
    pub nmi_enabled: bool,
    pub ym: Ym2610,
    /// T-states run past the last slice's end (owed to the next slice).
    pub overshoot: u32,
}

impl Default for Sound {
    fn default() -> Self {
        Self::new()
    }
}

impl Sound {
    pub fn new() -> Sound {
        Sound {
            z80: Z80::new(),
            ram: vec![0; 0x800],
            banks: LINEAR_BANKS,
            command: 0,
            reply: 0,
            nmi_enabled: false,
            ym: Ym2610::new(),
            overshoot: 0,
        }
    }

    /// The Z80's /RESET (the HLE's command $03 path and power-on): registers reset, NMIs off.
    pub fn reset(&mut self) {
        self.z80 = Z80::new();
        self.nmi_enabled = false;
        self.banks = LINEAR_BANKS;
    }

    /// A 68000 write to REG_SOUND: latch the command and raise NMI if enabled.
    pub fn send_command(&mut self, v: u8) {
        self.command = v;
        if self.nmi_enabled {
            self.z80.nmi();
        }
    }

    /// Runs the Z80 for `t` T-states (the YM2610 alongside at twice the rate), appending
    /// 44.1 kHz stereo frames to `audio`. `m` is the M1 ROM; `va`/`vb` the ADPCM-A/B ROMs.
    pub fn run(&mut self, t: u32, m: &[u8], va: &[u8], vb: &[u8], audio: &mut Vec<i16>) {
        if t <= self.overshoot {
            self.overshoot -= t;
            return;
        }
        let target = t - self.overshoot;
        let mut bus = Bus {
            ram: &mut self.ram,
            banks: &mut self.banks,
            command: &mut self.command,
            reply: &mut self.reply,
            nmi_enabled: &mut self.nmi_enabled,
            ym: &mut self.ym,
            m,
            va,
            vb,
            audio,
            pending: 0,
        };
        let mut done = 0;
        while done < target {
            done += self.z80.step(&mut bus);
            bus.flush();
            self.z80.int_line = bus.ym.irq();
        }
        self.overshoot = done - target;
    }
}

struct Bus<'a> {
    ram: &'a mut Vec<u8>,
    banks: &'a mut [u8; 4],
    command: &'a mut u8,
    reply: &'a mut u8,
    nmi_enabled: &'a mut bool,
    ym: &'a mut Ym2610,
    m: &'a [u8],
    va: &'a [u8],
    vb: &'a [u8],
    audio: &'a mut Vec<i16>,
    /// YM2610 clocks not yet run.
    pending: u32,
}

impl Bus<'_> {
    fn flush(&mut self) {
        if self.pending > 0 {
            self.ym.run(self.pending, self.va, self.vb, self.audio);
            self.pending = 0;
        }
    }

    fn rom(&self, offset: usize) -> u8 {
        if self.m.is_empty() { 0xFF } else { self.m[offset % self.m.len()] }
    }
}

impl Z80Bus for Bus<'_> {
    fn read(&mut self, addr: u16) -> u8 {
        let a = addr as usize;
        match a {
            0x0000..=0x7FFF => self.rom(a),
            0x8000..=0xBFFF => self.rom(self.banks[3] as usize * WINDOW_SIZE[3] + (a - 0x8000)),
            0xC000..=0xDFFF => self.rom(self.banks[2] as usize * WINDOW_SIZE[2] + (a - 0xC000)),
            0xE000..=0xEFFF => self.rom(self.banks[1] as usize * WINDOW_SIZE[1] + (a - 0xE000)),
            0xF000..=0xF7FF => self.rom(self.banks[0] as usize * WINDOW_SIZE[0] + (a - 0xF000)),
            _ => self.ram[a & 0x7FF],
        }
    }

    fn write(&mut self, addr: u16, val: u8) {
        if addr >= 0xF800 {
            self.ram[addr as usize & 0x7FF] = val;
        }
    }

    fn port_in(&mut self, port: u16) -> u8 {
        // reads decode on address bits 2-3 (wiki "Z80 port map")
        match port & 0x0C {
            0x00 => *self.command,
            0x04 => {
                self.flush();
                self.ym.read(port as u8 & 3)
            }
            0x08 => {
                // bank select: the bank number rides on the address bus's upper byte
                self.banks[port as usize & 3] = (port >> 8) as u8;
                0xFF
            }
            _ => 0xFF,
        }
    }

    fn port_out(&mut self, port: u16, val: u8) {
        match port & 0x0C {
            0x00 => *self.command = 0,
            0x04 => {
                self.flush();
                self.ym.write(port as u8 & 3, val);
            }
            0x08 => *self.nmi_enabled = port & 0x10 == 0,
            _ => *self.reply = val,
        }
    }

    fn tick(&mut self, t: u32) {
        self.pending += t * 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny M1: enable NMIs, IM 1, EI, idle; the NMI handler echoes the command | $80.
    fn m1() -> Vec<u8> {
        let mut m = vec![0u8; 0x20000];
        let prog: &[u8] = &[
            0xF3, // di
            0x31, 0xFC, 0xFF, // ld sp,$FFFC
            0xED, 0x56, // im 1
            0xD3, 0x08, // out ($08),a: enable NMIs
            0xFB, // ei
            0x18, 0xFE, // jr $
        ];
        m[..prog.len()].copy_from_slice(prog);
        let nmi: &[u8] = &[
            0xF5, // push af
            0xDB, 0x00, // in a,($00)
            0xF6, 0x80, // or $80
            0xD3, 0x0C, // out ($0C),a
            0xF1, // pop af
            0xED, 0x45, // retn
        ];
        m[0x66..0x66 + nmi.len()].copy_from_slice(nmi);
        // a byte in bank 5 of the 16 KiB window
        m[5 * 0x4000] = 0x5A;
        m
    }

    #[test]
    fn command_nmi_and_reply() {
        let m = m1();
        let mut s = Sound::new();
        let mut audio = Vec::new();
        s.run(1000, &m, &[], &[], &mut audio);
        assert!(s.nmi_enabled);
        s.send_command(0x12);
        s.run(1000, &m, &[], &[], &mut audio);
        assert_eq!(s.reply, 0x92);
    }

    #[test]
    fn nmi_masked_until_enabled() {
        let m = m1();
        let mut s = Sound::new();
        s.send_command(0x12); // before the program enabled NMIs
        let mut audio = Vec::new();
        s.run(1000, &m, &[], &[], &mut audio);
        assert_eq!(s.reply, 0);
    }

    #[test]
    fn bank_windows_by_port_reads() {
        let m = m1();
        let mut s = Sound::new();
        let mut audio = Vec::new();
        let mut bus = Bus {
            ram: &mut s.ram,
            banks: &mut s.banks,
            command: &mut s.command,
            reply: &mut s.reply,
            nmi_enabled: &mut s.nmi_enabled,
            ym: &mut s.ym,
            m: &m,
            va: &[],
            vb: &[],
            audio: &mut audio,
            pending: 0,
        };
        // the linear default maps $8000 to ROM $8000
        assert_eq!(bus.read(0x8000), m[0x8000]);
        bus.port_in(0x050B); // bank 5 into $8000-$BFFF
        assert_eq!(bus.read(0x8000), 0x5A);
        bus.write(0xF800, 7);
        assert_eq!(bus.read(0xF800), 7);
        assert_eq!(bus.read(0x0066), 0xF5);
    }

    #[test]
    fn audio_flows_at_44100() {
        let m = m1();
        let mut s = Sound::new();
        let mut audio = Vec::new();
        // one 60 Hz frame of Z80 time
        s.run(4_000_000 / 60, &m, &[], &[], &mut audio);
        let frames = audio.len() / 2;
        assert!((734..=736).contains(&frames), "{frames}");
    }
}

//! The 68000's view of the machine (wiki "68k memory map", "Memory mapped registers",
//! "Bankswitching", "Vector table swap", "Backup RAM", "Memory card"):
//!
//! | Range | |
//! |---|---|
//! | $000000-$0FFFFF | P ROM, first 1 MiB (the BIOS vectors over $00-$7F after REG_SWPBIOS) |
//! | $100000-$1FFFFF | work RAM, 64 KiB mirrored |
//! | $200000-$2FFFFF | P ROM's second part: 1 MiB banks selected by writes in the range |
//! | $300000-$3FFFFF | I/O, the system latches, the LSPC |
//! | $400000-$7FFFFF | palette RAM (8 KiB of the current bank, mirrored) |
//! | $800000-$BFFFFF | memory card |
//! | $C00000-$CFFFFF | system ROM (Durian's HLE image), mirrored |
//! | $D00000-$DFFFFF | backup RAM (MVS), 64 KiB mirrored, write-protected unless unlocked |
//!
//! The 68000 bus itself (`impl Bus`) arrives with the CPU copy; this module holds the decode.

use crate::cart::Cart;
use crate::input;
use crate::rtc::Rtc;
use crate::sound::Sound;
use crate::video::lspc::Lspc;

/// The memory card's size (an SNK 2 KiB 8-bit card, its bytes on the low halves of words).
pub const CARD_SIZE: usize = 0x800;

#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub struct Board {
    #[cfg_attr(feature = "savestate", serde(skip))]
    pub cart: Cart,
    pub ram: Vec<u8>,
    pub bram: Vec<u8>,
    pub bram_unlocked: bool,
    /// The system ROM image (HLE trampolines and tables), 128 KiB.
    #[cfg_attr(feature = "savestate", serde(skip))]
    pub bios: Vec<u8>,
    /// Durian's SFIX (its own font), used while REG_BRDFIX is selected.
    #[cfg_attr(feature = "savestate", serde(skip))]
    pub sfix: Vec<u8>,
    pub lspc: Lspc,
    pub sound: Sound,
    /// The P ROM bank in $200000-$2FFFFF.
    pub p_bank: usize,
    /// REG_SWPBIOS: $00-$7F read the system ROM's vectors.
    pub bios_vectors: bool,
    /// MVS (true) or AES.
    pub mvs: bool,
    /// The held controls (`input`).
    pub input: u32,
    /// The hard DIP switches, active low ($FF: all off).
    pub dips: u8,
    pub card: Vec<u8>,
    pub card_inserted: bool,
    pub card_write_protect: bool,
    /// REG_CRDUNLOCK1 and REG_CRDUNLOCK2 both written.
    pub card_unlock: [bool; 2],
    /// Frames since the watchdog was last kicked.
    pub watchdog: u32,
    /// The MVS's calendar clock, on REG_RTCCTRL and REG_STATUS_A bits 6-7 (`rtc.rs`).
    pub rtc: Rtc,
    /// 68000 clocks since power-on (the bus counts them).
    pub clock: u64,
}

impl Board {
    pub fn new(cart: Cart, bios: Vec<u8>, mvs: bool) -> Board {
        Board {
            cart,
            ram: vec![0; 0x10000],
            bram: vec![0; 0x10000],
            bram_unlocked: false,
            bios,
            sfix: crate::video::sfix(),
            lspc: Lspc::new(),
            sound: Sound::new(),
            p_bank: 0,
            bios_vectors: true,
            mvs,
            input: 0,
            dips: 0xFF,
            card: vec![0; CARD_SIZE],
            card_inserted: true,
            card_write_protect: false,
            card_unlock: [false; 2],
            watchdog: 0,
            rtc: Rtc::default(),
            clock: 0,
        }
    }

    /// The fix ROM the LSPC reads.
    pub fn fix_rom(&self) -> &[u8] {
        if self.lspc.board_fix { &self.sfix } else { &self.cart.s }
    }

    fn p_byte(&self, offset: usize) -> u8 {
        let p = &self.cart.p;
        if p.is_empty() { 0xFF } else { p[offset % p.len()] }
    }

    /// The number of 1 MiB banks behind $200000.
    fn p2_banks(&self) -> usize {
        self.cart.p.len().saturating_sub(0x100000).div_ceil(0x100000)
    }

    /// The active-low controls of player `p` (0 or 1): D C B A Right Left Down Up.
    fn pad(&self, p: u32) -> u8 {
        let i = self.input >> (p * input::P2_SHIFT);
        let bits = [input::UP, input::DOWN, input::LEFT, input::RIGHT, input::A, input::B, input::C, input::D];
        let mut v = 0u8;
        for (n, b) in bits.iter().enumerate() {
            if i & b != 0 {
                v |= 1 << n;
            }
        }
        !v
    }

    fn status_a(&self) -> u8 {
        let mut v = 0u8;
        if self.input & input::COIN != 0 {
            v |= 1;
        }
        if self.input & (input::COIN << input::P2_SHIFT) != 0 {
            v |= 2;
        }
        if self.input & input::SERVICE != 0 {
            v |= 4;
        }
        let mut lines = !v & 0x3F;
        // the RTC's time pulse and DATA OUT (an MVS part; an AES reads them low)
        if self.mvs {
            lines |= ((self.rtc.tp(self.clock) as u8) << 6) | ((self.rtc.data_out(self.clock) as u8) << 7);
        }
        lines
    }

    fn status_b(&self) -> u8 {
        let mut v = 0u8;
        let i = self.input;
        if i & input::START != 0 {
            v |= 1;
        }
        if i & input::SELECT != 0 {
            v |= 2;
        }
        if i & (input::START << input::P2_SHIFT) != 0 {
            v |= 4;
        }
        if i & (input::SELECT << input::P2_SHIFT) != 0 {
            v |= 8;
        }
        let mut out = !v & 0x0F;
        if !self.card_inserted {
            out |= 0x30;
        }
        if self.card_write_protect {
            out |= 0x40;
        }
        if self.mvs {
            out |= 0x80;
        }
        out
    }

    /// A byte read.
    pub fn read8(&mut self, addr: u32) -> u8 {
        let a = addr & 0xFF_FFFF;
        match a >> 20 {
            0x0 => {
                if self.bios_vectors && a < 0x80 {
                    self.bios[a as usize]
                } else {
                    self.p_byte(a as usize)
                }
            }
            0x1 => self.ram[a as usize & 0xFFFF],
            0x2 => {
                if self.p2_banks() == 0 {
                    0xFF
                } else {
                    self.p_byte(0x100000 + self.p_bank * 0x100000 + (a as usize & 0xFFFFF))
                }
            }
            0x3 => self.io_read8(a),
            0x4..=0x7 => {
                let w = self.lspc.palette_read((a as usize & 0x1FFF) >> 1);
                if a & 1 == 0 { (w >> 8) as u8 } else { w as u8 }
            }
            0x8..=0xB => {
                // an 8-bit card answers on the low byte of each word
                if a & 1 == 1 && self.card_inserted { self.card[(a as usize >> 1) % CARD_SIZE] } else { 0xFF }
            }
            0xC => {
                if a < 0xC00080 && !self.bios_vectors {
                    // the cart's vectors appear here when the tables are swapped
                    self.p_byte(a as usize & 0x7F)
                } else {
                    self.bios[a as usize & 0x1FFFF]
                }
            }
            0xD => self.bram[a as usize & 0xFFFF],
            _ => 0xFF,
        }
    }

    /// A word read (even address).
    pub fn read16(&mut self, addr: u32) -> u16 {
        let a = addr & 0xFF_FFFE;
        match a >> 20 {
            0x3 if (a & 0xFF0000) == 0x3C0000 => self.lspc.read(a & 0xF),
            0x4..=0x7 => self.lspc.palette_read((a as usize & 0x1FFF) >> 1),
            _ => (self.read8(a) as u16) << 8 | self.read8(a | 1) as u16,
        }
    }

    fn io_read8(&mut self, a: u32) -> u8 {
        match a & 0xFF0000 {
            0x300000 => {
                if a & 1 == 0 {
                    self.pad(0)
                } else if a & 0x80 == 0 {
                    self.dips
                } else {
                    // REG_SYSTYPE: test button (bit 7, active low), 2-slot board
                    0x7F | 0x80
                }
            }
            0x320000 => {
                if a & 1 == 0 {
                    self.sound.reply
                } else {
                    self.status_a()
                }
            }
            0x340000 => {
                if a & 1 == 0 {
                    self.pad(1)
                } else {
                    0xFF
                }
            }
            0x380000 => {
                if a & 1 == 0 {
                    self.status_b()
                } else {
                    0xFF
                }
            }
            0x3C0000 => {
                let w = self.lspc.read(a & 0xE);
                if a & 1 == 0 { (w >> 8) as u8 } else { w as u8 }
            }
            _ => 0xFF,
        }
    }

    /// A byte write.
    pub fn write8(&mut self, addr: u32, v: u8) {
        let a = addr & 0xFF_FFFF;
        match a >> 20 {
            0x1 => self.ram[a as usize & 0xFFFF] = v,
            0x2 => {
                // the bank latch sees word writes and odd byte writes (wiki "Bankswitching")
                if a & 1 == 1 {
                    self.set_p_bank(v as usize);
                }
            }
            0x3 => self.io_write8(a, v),
            // palette RAM: /WE is shared, a byte lands in both halves
            0x4..=0x7 => self.lspc.palette_write((a as usize & 0x1FFF) >> 1, (v as u16) << 8 | v as u16),
            0x8..=0xB => self.card_write(a, v),
            0xD if self.bram_unlocked => {
                self.bram[a as usize & 0xFFFF] = v;
            }
            _ => {}
        }
    }

    /// A word write (even address).
    pub fn write16(&mut self, addr: u32, v: u16) {
        let a = addr & 0xFF_FFFE;
        match a >> 20 {
            0x2 => self.set_p_bank(v as usize),
            0x3 if (a & 0xFF0000) == 0x3C0000 => self.lspc.write(a & 0xF, v, self.clock),
            0x3 => {
                self.io_write8(a, (v >> 8) as u8);
                self.io_write8(a | 1, v as u8);
            }
            0x4..=0x7 => self.lspc.palette_write((a as usize & 0x1FFF) >> 1, v),
            0x8..=0xB => self.card_write(a | 1, v as u8),
            _ => {
                self.write8(a, (v >> 8) as u8);
                self.write8(a | 1, v as u8);
            }
        }
    }

    fn set_p_bank(&mut self, v: usize) {
        let banks = self.p2_banks();
        if banks > 1 {
            self.p_bank = v % banks.next_power_of_two() % banks;
        }
    }

    fn card_write(&mut self, a: u32, v: u8) {
        if a & 1 == 1 && self.card_inserted && !self.card_write_protect && self.card_unlock == [true, true] {
            self.card[(a as usize >> 1) % CARD_SIZE] = v;
        }
    }

    fn io_write8(&mut self, a: u32, v: u8) {
        match a & 0xFF0000 {
            0x300000 => {
                if a & 1 == 1 {
                    self.watchdog = 0;
                }
            }
            0x320000 => {
                if a & 1 == 0 {
                    self.sound.send_command(v);
                }
            }
            0x380000 => {
                if a & 1 == 1 && a & 0xF0 == 0x50 {
                    self.rtc.write(v & 7, self.clock);
                }
            }
            0x3A0000 => {
                if a & 1 == 1 {
                    self.system_latch(a);
                }
            }
            0x3C0000
                // LSPC byte writes: even addresses only, the byte in both halves
                if a & 1 == 0 => {
                    self.lspc.write(a & 0xE, (v as u16) << 8 | v as u16, self.clock);
                }
            _ => {}
        }
    }

    /// $3A0001-$3A001F: an addressable latch; address bit 4 is the data bit.
    fn system_latch(&mut self, a: u32) {
        let set = a & 0x10 != 0;
        match (a >> 1) & 7 {
            0 => self.lspc.shadow = set,
            1 => self.bios_vectors = !set,
            2 => self.card_unlock[0] = !set,
            3 => self.card_unlock[1] = set,
            4 => {} // card register select
            5 => self.lspc.board_fix = !set,
            6 => self.bram_unlocked = set,
            _ => self.lspc.pal_bank = set as usize,
        }
    }
}

/// The 68000's bus: every access is 4 clocks; the memory card adds 2 wait states (wiki "68k
/// memory map"). ROMWAIT/PWAIT are 0 (COMPAT "68000 timing").
impl crate::cpu::m68k::Bus for Board {
    fn read_word(&mut self, addr: u32) -> u16 {
        self.clock += 4 + wait(addr);
        self.read16(addr)
    }
    fn read_byte(&mut self, addr: u32) -> u8 {
        self.clock += 4 + wait(addr);
        self.read8(addr)
    }
    fn write_word(&mut self, addr: u32, value: u16) {
        self.clock += 4 + wait(addr);
        self.write16(addr, value)
    }
    fn write_byte(&mut self, addr: u32, value: u8) {
        self.clock += 4 + wait(addr);
        self.write8(addr, value)
    }
    fn idle(&mut self, clocks: u32) {
        self.clock += clocks as u64;
    }
}

fn wait(addr: u32) -> u64 {
    if (0x800000..0xC00000).contains(&(addr & 0xFF_FFFF)) { 2 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cart(p_len: usize) -> Cart {
        let mut p = vec![0u8; p_len];
        for (i, b) in p.iter_mut().enumerate() {
            *b = (i >> 20) as u8 * 0x10 + (i & 0xF) as u8;
        }
        Cart { name: "t".into(), p, s: vec![0; 32], m: vec![0; 16], ..Default::default() }
    }

    fn board(p_len: usize) -> Board {
        let mut bios = vec![0u8; 0x20000];
        bios[0] = 0xB1;
        Board::new(cart(p_len), bios, true)
    }

    #[test]
    fn vectors_swap_and_p_rom() {
        let mut b = board(0x80000);
        assert_eq!(b.read8(0), 0xB1, "BIOS vectors at power-on");
        b.write8(0x3A0013, 0); // REG_SWPROM
        assert_eq!(b.read8(0), 0x00);
        assert_eq!(b.read8(0xC00000), 0x00, "the cart's vectors in the BIOS window");
        assert_eq!(b.read8(0x000005), 0x05);
        assert_eq!(b.read8(0x080005), 0x05, "a 512 KiB P mirrors");
        b.write8(0x3A0003, 0); // REG_SWPBIOS
        assert_eq!(b.read8(0xC00000), 0xB1);
    }

    #[test]
    fn p2_banking() {
        let mut b = board(0x300000); // 1 MiB + 2 banks
        assert_eq!(b.read8(0x200003), 0x13);
        b.write16(0x200000, 1);
        assert_eq!(b.read8(0x200003), 0x23);
        b.write8(0x2B92F1, 0); // an odd byte write anywhere in the range
        assert_eq!(b.read8(0x200003), 0x13);
        let mut b = board(0x200000);
        assert_eq!(b.read8(0x200001), 0x11, "2 MiB: no banking, the second megabyte");
        b.write16(0x200000, 1);
        assert_eq!(b.read8(0x200001), 0x11);
    }

    #[test]
    fn ram_mirror_bram_lock_and_palette_bytes() {
        let mut b = board(0x80000);
        b.write16(0x10F300, 0x1234);
        assert_eq!(b.read16(0x1FF300), 0x1234);
        b.write8(0xD00010, 0x42);
        assert_eq!(b.read8(0xD00010), 0, "backup RAM is locked at power-on");
        b.write8(0x3A001D, 0); // REG_SRAMUNLOCK
        b.write8(0xD00010, 0x42);
        assert_eq!(b.read8(0xDF0010), 0x42);
        b.write8(0x400003, 0x7F);
        assert_eq!(b.read16(0x400002), 0x7F7F, "a byte write fills both halves");
        b.write8(0x3A001F, 0); // palette bank 1
        assert_eq!(b.read16(0x400002), 0);
    }

    #[test]
    fn inputs_active_low() {
        let mut b = board(0x80000);
        assert_eq!(b.read8(0x300000), 0xFF);
        b.input = input::A | input::UP | (input::B << input::P2_SHIFT) | input::START | input::COIN;
        assert_eq!(b.read8(0x300000), !0x11);
        assert_eq!(b.read8(0x340000), !0x20);
        assert_eq!(b.read8(0x380000) & 0x0F, 0x0E);
        assert_eq!(b.read8(0x380000) & 0x80, 0x80, "MVS");
        assert_eq!(b.read8(0x320001) & 7, 6, "coin 1");
    }

    #[test]
    fn sound_latch_and_watchdog() {
        let mut b = board(0x80000);
        b.watchdog = 5;
        b.write8(0x300001, 0);
        assert_eq!(b.watchdog, 0);
        b.write8(0x320000, 0x33);
        assert_eq!(b.sound.command, 0x33);
        b.sound.reply = 0x77;
        assert_eq!(b.read8(0x320000), 0x77);
    }

    #[test]
    fn memory_card_needs_both_unlocks() {
        let mut b = board(0x80000);
        b.write16(0x800000, 0x0055);
        assert_eq!(b.read16(0x800000) & 0xFF, 0);
        b.write8(0x3A0005, 0); // REG_CRDUNLOCK1
        b.write8(0x3A0017, 0); // REG_CRDUNLOCK2
        b.write16(0x800002, 0x0055);
        assert_eq!(b.read16(0x800002), 0xFF55);
        assert_eq!(b.card[1], 0x55);
    }

    #[test]
    fn lspc_through_the_bus() {
        let mut b = board(0x80000);
        b.write16(0x3C0000, 0x7000);
        b.write16(0x3C0004, 1);
        b.write16(0x3C0002, 0xABCD);
        assert_eq!(b.lspc.vram[0x7000], 0xABCD);
        b.write16(0x3C0000, 0x7000);
        assert_eq!(b.read16(0x3C0002), 0xABCD);
    }
}

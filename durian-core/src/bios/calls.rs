//! The HLE BIOS calls that are plain work on the machine (no control flow): docs/HLE-BIOS.md
//! "The calls", from the wiki's pages for each.

use super::{ram, softdip};
use crate::board::Board;
use crate::rtc::Calendar;

/// "BACKUP RAM OK !",$80 at $D00010 marks an initialised backup RAM (wiki "Boot process").
const BRAM_MAGIC: &[u8; 16] = b"BACKUP RAM OK !\x80";

fn bram32(b: &mut Board, off: usize, v: u32) {
    b.bram[off..off + 4].copy_from_slice(&v.to_be_bytes());
}

fn read32(b: &mut Board, a: u32) -> u32 {
    (b.read16(a) as u32) << 16 | b.read16(a + 2) as u32
}

fn bcd(v: u8) -> u32 {
    (v >> 4) as u32 * 10 + (v & 0xF) as u32
}

fn to_bcd(v: u32) -> u8 {
    let v = v.min(99);
    (((v / 10) << 4) | (v % 10)) as u8
}

/// The boot's hardware setup: interrupts acknowledged, auto-animation every 64 frames, palette
/// bank 0, no shadow, the BIOS's vectors and SFIX, backup RAM locked, work RAM cleared.
pub fn init_hardware(b: &mut Board) {
    b.lspc.write(0xC, 7, b.clock);
    b.lspc.mode = 0x4000;
    b.lspc.pal_bank = 0;
    b.lspc.shadow = false;
    b.lspc.board_fix = true;
    b.bios_vectors = true;
    b.bram_unlocked = false;
    b.ram.fill(0);
    b.watchdog = 0;
}

/// BIOS RAM: system type, country, MESS_OUT's buffer, the frame counters.
pub fn init_bios_ram(b: &mut Board, country: u8) {
    b.write8(ram::SYSTEM_MODE, 0);
    b.write8(ram::MVS_FLAG, if b.mvs { 0x80 } else { 0 });
    b.write8(ram::COUNTRY_CODE, country);
    b.write16(ram::MESS_POINT, (ram::MESS_BUFFER >> 16) as u16);
    b.write16(ram::MESS_POINT + 2, ram::MESS_BUFFER as u16);
    b.write8(ram::MESS_BUSY, 0);
    let t = if b.mvs { b.bram[0x44] } else { 0x30 };
    b.write8(ram::COMPULSION_TIMER, t);
    b.write8(ram::COMPULSION_FRAME_TIMER, 59);
}

/// Initialises the backup RAM with the documented defaults when its magic is missing.
fn format_backup_ram(b: &mut Board) {
    if &b.bram[0x10..0x20] != BRAM_MAGIC {
        b.bram.fill(0);
        b.bram[0x10..0x20].copy_from_slice(BRAM_MAGIC);
        // the cab settings at $D0003A (wiki "Boot process")
        b.bram[0x3A..0x47].copy_from_slice(&[1, 1, 1, 2, 1, 1, 1, 3, 0, 0, 0x30, 0x3B, 0]);
        b.bram[0x122] = 0x23;
        for i in 0..8 {
            bram32(b, 0x124 + 4 * i, 0x0000_FFFF);
        }
        bram32(b, 0x1AC, 0xF0F0_F0F0);
        b.bram[0x1B0] = 0xFF;
        b.bram[0x1B1] = 0xFF;
    }
}

/// Coins in, credits out, for one chute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub struct Coinage {
    /// Coins for a credit (1-9).
    pub coins: u8,
    /// Credits they buy (1-9).
    pub credits: u8,
}

/// The operator's cabinet settings, as an MVS's settings menu keeps them: free play (hard DIP
/// 7), the coinage of each chute ($D0003A-$D0003D) and the demo sound (SOUND_STOP, $D00046;
/// games read it themselves). The defaults are the backup RAM's own (wiki "Backup RAM").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub struct Cab {
    pub free_play: bool,
    pub coinage: [Coinage; 2],
    pub demo_sound: bool,
}

impl Default for Cab {
    fn default() -> Self {
        Cab { free_play: false, coinage: [Coinage { coins: 1, credits: 1 }, Coinage { coins: 1, credits: 2 }], demo_sound: true }
    }
}

impl Cab {
    /// The settings an MVS's backup RAM and DIPs hold.
    pub fn read(b: &Board) -> Cab {
        let c = |chute: usize| Coinage { coins: b.bram[0x3A + 2 * chute], credits: b.bram[0x3B + 2 * chute] };
        Cab { free_play: free_play(b), coinage: [c(0), c(1)], demo_sound: b.bram[0x46] == 0 }
    }

    /// Sets the free-play DIP and, on an MVS, writes the backup RAM's settings (initialising it
    /// first when it is blank, so the boot keeps them). Out-of-range coinage is clamped to 1-9.
    pub fn apply(&self, b: &mut Board) {
        if self.free_play {
            b.dips &= !0x40;
        } else {
            b.dips |= 0x40;
        }
        if !b.mvs {
            return;
        }
        format_backup_ram(b);
        for (chute, c) in self.coinage.iter().enumerate() {
            b.bram[0x3A + 2 * chute] = c.coins.clamp(1, 9);
            b.bram[0x3B + 2 * chute] = c.credits.clamp(1, 9);
        }
        b.bram[0x46] = u8::from(!self.demo_sound);
    }
}

/// MVS backup RAM: initialised with the documented defaults when its magic is missing, then the
/// cart's NGH looked up in the slot table at $D00124. Returns `true` when the game has no block
/// yet (USER command 0 is due); the block is claimed. On AES: always `true`, nothing stored.
pub fn init_backup_ram(b: &mut Board) -> bool {
    if !b.mvs {
        return true;
    }
    format_backup_ram(b);
    let ngh = b.cart.header().map(|h| h.ngh).unwrap_or(0);
    let slot = &b.bram[0x124..0x128];
    if u16::from_be_bytes([slot[0], slot[1]]) == ngh {
        false
    } else {
        bram32(b, 0x124, (ngh as u32) << 16);
        true
    }
}

/// BIOS_GAME_DIP (`softdip.rs`): on an MVS the game's values from the backup RAM (the defaults
/// when `new_block`, the game's first boot); on an AES the header's defaults for the region.
pub fn load_soft_dips(b: &mut Board, country: u8, new_block: bool) {
    let dip = match softdip::table(&b.cart, country) {
        None => [0u8; softdip::VALUES],
        Some(t) if b.mvs => {
            let at = softdip::BRAM_OFFSET;
            if new_block {
                b.bram[at..at + softdip::VALUES].copy_from_slice(&t.defaults());
            }
            t.checked(b.bram[at..at + softdip::VALUES].try_into().unwrap())
        }
        Some(t) => t.defaults(),
    };
    for (i, &d) in dip.iter().enumerate() {
        b.write8(ram::GAME_DIP + i as u32, d);
    }
}

/// CONTROLLER_SETUP: standard controllers (AES status 1; MVS 0, or 3 for player 1 with the
/// mahjong hard DIP).
pub fn controller_setup(b: &mut Board) {
    let (p1, rest) = if b.mvs { (if b.dips & 0x04 == 0 { 3 } else { 0 }, 0) } else { (1, 1) };
    b.write8(ram::P1STATUS, p1);
    for p in 1..4 {
        b.write8(ram::P1STATUS + 6 * p, rest);
    }
}

/// SYSTEM_IO's input part: BIOS_P1/P2 PREVIOUS, CURRENT, CHANGE, REPEAT, TIMER and the start/select
/// bytes (positive logic; repeat every 8 frames after 16).
pub fn read_inputs(b: &mut Board) {
    for (p, reg) in [(0u32, 0x300000), (1, 0x340000)] {
        let base = ram::P1STATUS + 6 * p;
        let cur = !b.read8(reg);
        let prev = b.read8(base + 2);
        let change = cur & !prev;
        let mut timer = b.read8(base + 5);
        let repeat = if change != 0 {
            timer = 16;
            change
        } else if cur != 0 {
            if timer == 0 {
                timer = 8;
                cur
            } else {
                timer -= 1;
                0
            }
        } else {
            0
        };
        b.write8(base + 1, prev);
        b.write8(base + 2, cur);
        b.write8(base + 3, change);
        b.write8(base + 4, repeat);
        b.write8(base + 5, timer);
    }
    let raw = !b.read8(0x380000) & 0x0F;
    let prev_raw = b.read8(ram::STATCURNT_RAW);
    b.write8(ram::STATCHANGE_RAW, raw & !prev_raw);
    b.write8(ram::STATCURNT_RAW, raw);
    // on MVS the select bits read as 0
    let mask = if b.mvs { 0x05 } else { 0x0F };
    b.write8(ram::STATCHANGE, raw & !prev_raw & mask);
    b.write8(ram::STATCURNT, raw & mask);
}

/// One coin chute (hard DIP 2 off): every coin feeds player 1's counter, and both players draw
/// from it (COMPAT "HLE BIOS").
fn two_chutes(b: &Board) -> bool {
    b.dips & 0x02 == 0
}

fn free_play(b: &Board) -> bool {
    b.dips & 0x40 == 0
}

/// MVS credits available to start (player 1's counter, or both with two chutes).
pub fn credits(b: &Board) -> u32 {
    bcd(b.bram[0x34]) + if two_chutes(b) { bcd(b.bram[0x35]) } else { 0 }
}

/// Coin edges since the last call, turned into credits through the cab settings at $D0003A.
/// Returns `true` when a coin went in.
pub fn count_coins(b: &mut Board) -> bool {
    let now = !b.read8(0x320001) & 0x03;
    let before = b.bram[0x20];
    b.bram[0x20] = now;
    let edges = now & !before;
    for chute in 0..2 {
        if edges & (1 << chute) == 0 {
            continue;
        }
        let counter = 0x24 + chute;
        let need = b.bram[0x3A + 2 * chute].max(1);
        let add = b.bram[0x3B + 2 * chute] as u32;
        b.bram[counter] = b.bram[counter].wrapping_add(1);
        if b.bram[counter] >= need {
            b.bram[counter] = 0;
            let player = if two_chutes(b) { chute } else { 0 };
            let c = bcd(b.bram[0x34 + player]) + add;
            b.bram[0x34 + player] = to_bcd(c);
        }
    }
    edges != 0
}

/// BIOS_START_FLAG for the start buttons in `pressed` (STATCHANGE bits 0 and 2): the players
/// who can start (credits, or free play). Sets BIOS_CREDIT_DEC to 1 for them when the game
/// left it at 0.
pub fn start_flags(b: &mut Board, pressed: u8) -> u8 {
    let mut flags = 0;
    for p in 0..2u32 {
        if pressed & (1 << (2 * p)) == 0 {
            continue;
        }
        if free_play(b) || credits(b) > 0 {
            flags |= 1 << p;
            if b.read8(ram::CREDIT_DEC + p) == 0 && !free_play(b) {
                b.write8(ram::CREDIT_DEC + p, 1);
            }
        }
    }
    flags
}

/// BIOS_START_FLAG on an AES: every player who pressed START (there are no credits).
pub fn aes_start_flags(pressed: u8) -> u8 {
    (pressed & 1) | ((pressed >> 2) & 1) << 1
}

fn credit_counter(b: &Board, p: usize) -> usize {
    if two_chutes(b) { 0x34 + p } else { 0x34 }
}

/// CREDIT_CHECK: zero BIOS_CREDIT_DEC for each player who cannot pay it (MVS; AES always can).
pub fn credit_check(b: &mut Board) {
    if !b.mvs || free_play(b) {
        return;
    }
    for p in 0..2u32 {
        let need = bcd(b.read8(ram::CREDIT_DEC + p));
        let have = bcd(b.bram[credit_counter(b, p as usize)]);
        if have < need {
            b.write8(ram::CREDIT_DEC + p, 0);
        }
    }
}

/// CREDIT_DOWN: deduct BIOS_CREDIT_DEC from each player's credits (MVS).
pub fn credit_down(b: &mut Board) {
    if !b.mvs || free_play(b) {
        return;
    }
    for p in 0..2u32 {
        let dec = bcd(b.read8(ram::CREDIT_DEC + p));
        let c = credit_counter(b, p as usize);
        b.bram[c] = to_bcd(bcd(b.bram[c]).saturating_sub(dec));
    }
}

/// READ_CALENDAR: the RTC's date and time into BIOS_YEAR..BIOS_SECOND (BCD; the weekday from
/// Sunday = 0).
pub fn read_calendar(b: &mut Board) {
    b.rtc.run_to(b.clock);
    let c = b.rtc.now;
    for (i, v) in [c.year, c.month, c.day, c.weekday, c.hour, c.minute, c.second].into_iter().enumerate() {
        b.write8(ram::YEAR + i as u32, v);
    }
}

/// SETUP_CALENDAR: BIOS_YEAR..BIOS_SECOND into the RTC.
pub fn setup_calendar(b: &mut Board) {
    let r: Vec<u8> = (0..7).map(|i| b.read8(ram::YEAR + i)).collect();
    b.rtc.run_to(b.clock);
    b.rtc.set(Calendar { year: r[0], month: r[1], day: r[2], weekday: r[3] & 7, hour: r[4], minute: r[5], second: r[6] });
}

/// FIX_CLEAR: the fix map to tile $FF, palette 0; columns 0 and 39 to tile $20.
pub fn fix_clear(b: &mut Board) {
    for col in 0..40u16 {
        let tile = if col == 0 || col == 39 { 0x20 } else { 0xFF };
        for row in 0..32u16 {
            b.lspc.vram_write(0x7000 + col * 32 + row, tile);
        }
    }
}

/// LSP_1ST: every sprite full size, height 0 at Y 496, X 380; sprite 0's map to tile $FF.
pub fn lsp_1st(b: &mut Board) {
    for i in 0..0x200u16 {
        b.lspc.vram_write(0x8000 + i, 0x0FFF);
        b.lspc.vram_write(0x8200 + i, 0);
        b.lspc.vram_write(0x8400 + i, 0xBE00);
    }
    for i in 0..0x20u16 {
        b.lspc.vram_write(2 * i, 0x00FF);
        b.lspc.vram_write(2 * i + 1, 0);
    }
    b.lspc.addr = 0x0040;
}

/// MESS_OUT's state while it runs a buffer.
struct Mess {
    words: bool,
    sized: bool,
    upper: u16,
    /// The end code, or the size.
    limit: u16,
    vaddr: u16,
    modulo: u16,
    /// Where output data continues (command 6).
    data: u32,
}

impl Mess {
    fn put(&mut self, b: &mut Board, v: u16) {
        b.lspc.vram_write(self.vaddr, v);
        self.vaddr = (self.vaddr & 0x8000) | (self.vaddr.wrapping_add(self.modulo) & 0x7FFF);
    }

    /// Outputs data from `at` in the current format; returns the address after it.
    fn output(&mut self, b: &mut Board, mut at: u32) -> u32 {
        let mut n = 0u32;
        loop {
            if self.sized && n >= self.limit as u32 {
                break;
            }
            if self.words {
                let w = b.read16(at);
                at += 2;
                if !self.sized && w == self.limit {
                    break;
                }
                self.put(b, w);
            } else {
                let c = b.read8(at);
                at += 1;
                if !self.sized && c as u16 == self.limit {
                    break;
                }
                self.put(b, self.upper << 8 | c as u16);
            }
            n += 1;
            if n > 0x10000 {
                break;
            }
        }
        at
    }
}

/// Runs one command list from `at`; returns the address after its end command.
fn mess_list(b: &mut Board, m: &mut Mess, mut at: u32) -> u32 {
    let mut stack: Vec<u32> = Vec::new();
    for _ in 0..0x10000 {
        let cmd = b.read16(at);
        at += 2;
        let hi = cmd >> 8;
        match cmd & 0xFF {
            0x00 => return at,
            0x01 => {
                m.words = cmd & 0x200 != 0;
                m.sized = cmd & 0x100 != 0;
                let w = b.read16(at);
                at += 2;
                if m.words {
                    m.limit = w;
                } else {
                    m.upper = w >> 8;
                    m.limit = w & 0xFF;
                }
            }
            0x02 => m.modulo = hi,
            0x03 => {
                m.vaddr = b.read16(at);
                at += 2;
            }
            0x04 => {
                let p = read32(b, at);
                at += 4;
                m.data = m.output(b, p);
            }
            0x05 => {
                m.vaddr = m.vaddr.wrapping_add(b.read16(at));
                at += 2;
            }
            0x06 => m.data = m.output(b, m.data),
            0x07 => {
                at = m.output(b, at);
                at = (at + 1) & !1;
            }
            0x08 | 0x09 => {
                // 8x16 text: the upper tile from bank `hi`, the lower from the next bank
                m.modulo = 0x20;
                loop {
                    let c = b.read8(at);
                    at += 1;
                    if c == 0xFF {
                        break;
                    }
                    let base = m.vaddr;
                    b.lspc.vram_write(base, hi << 8 | c as u16);
                    b.lspc.vram_write(base.wrapping_add(1), (hi + 1) << 8 | c as u16);
                    m.vaddr = base.wrapping_add(0x20);
                }
                at = (at + 1) & !1;
            }
            0x0A => {
                let p = read32(b, at);
                at += 4;
                if stack.len() < 5 {
                    stack.push(at);
                    at = p;
                }
            }
            0x0B => match stack.pop() {
                Some(r) => at = r,
                None => return at,
            },
            0x0C => {
                let w = b.read16(at);
                at += 2;
                for _ in 0..hi {
                    m.put(b, w);
                }
            }
            0x0D => {
                let w = b.read16(at);
                at += 2;
                for i in 0..hi {
                    m.put(b, (w & 0xFF00) | (w as u8).wrapping_add(i as u8) as u16);
                }
            }
            _ => return at,
        }
    }
    at
}

/// One MESS_OUT command list from `at`, with MESS_OUT's starting state (HOW_TO_PLAY's text
/// lines).
pub fn mess_out_list(b: &mut Board, at: u32) {
    let mut m = Mess { words: false, sized: false, upper: 0, limit: 0xFF, vaddr: 0x7000, modulo: 1, data: 0 };
    mess_list(b, &mut m, at);
}

/// MESS_OUT: runs the buffer from $10FF00 up to BIOS_MESS_POINT, then empties it. Each entry is
/// a pointer to a command list, or 0 followed by the commands themselves.
pub fn mess_out(b: &mut Board) {
    let end = read32(b, ram::MESS_POINT);
    let mut m = Mess { words: false, sized: false, upper: 0, limit: 0xFF, vaddr: 0x7000, modulo: 1, data: 0 };
    let mut p = ram::MESS_BUFFER;
    let mut guard = 0;
    while p < end && p < 0x110000 && guard < 256 {
        guard += 1;
        let ptr = read32(b, p);
        p += 4;
        if ptr == 0 {
            p = mess_list(b, &mut m, p);
        } else {
            mess_list(b, &mut m, ptr);
        }
    }
    b.write16(ram::MESS_POINT, (ram::MESS_BUFFER >> 16) as u16);
    b.write16(ram::MESS_POINT + 2, ram::MESS_BUFFER as u16);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cart::Cart;

    fn board(mvs: bool) -> Board {
        let mut p = vec![0u8; 0x1000];
        p[0x100..0x107].copy_from_slice(b"NEO-GEO");
        p[0x108..0x10A].copy_from_slice(&0x0201u16.to_be_bytes());
        // soft DIPs at $400 for every region
        for at in [0x116, 0x11A, 0x11E] {
            p[at..at + 4].copy_from_slice(&0x400u32.to_be_bytes());
        }
        p[0x400..0x410].copy_from_slice(b"TEST ROM        ");
        p[0x410..0x416].copy_from_slice(&[0x42, 0x20, 0xFF, 0xFF, 0x05, 0xFF]);
        p[0x416] = 0x24;
        p[0x417] = 0x02;
        let cart = Cart { name: "t".into(), p, s: vec![0; 32], m: vec![0; 16], ..Default::default() };
        Board::new(cart, super::super::image(mvs, 1), mvs)
    }

    #[test]
    fn backup_ram_init_and_ngh_slot() {
        let mut b = board(true);
        assert!(init_backup_ram(&mut b), "a fresh backup RAM: command 0 is due");
        assert_eq!(&b.bram[0x10..0x20], BRAM_MAGIC);
        assert_eq!(b.bram[0x3D], 2);
        assert_eq!(&b.bram[0x124..0x128], &[0x02, 0x01, 0x00, 0x00]);
        assert!(!init_backup_ram(&mut b), "second boot: the game's block exists");
        let mut a = board(false);
        assert!(init_backup_ram(&mut a));
        assert!(a.bram.iter().all(|&x| x == 0), "AES has no backup RAM");
    }

    #[test]
    fn soft_dip_defaults() {
        let mut b = board(true);
        load_soft_dips(&mut b, 1, true);
        let d: Vec<u8> = (0..16).map(|i| b.read8(ram::GAME_DIP + i)).collect();
        assert_eq!(&d[..8], &[0x42, 0x20, 0xFF, 0xFF, 0x05, 0xFF, 2, 0]);
    }

    #[test]
    fn inputs_edges_and_repeat() {
        let mut b = board(true);
        b.input = crate::input::A;
        read_inputs(&mut b);
        assert_eq!(b.read8(ram::P1STATUS + 2), 0x10, "current");
        assert_eq!(b.read8(ram::P1STATUS + 3), 0x10, "change");
        assert_eq!(b.read8(ram::P1STATUS + 4), 0x10, "repeat on the edge");
        let mut repeats = Vec::new();
        for f in 0..30 {
            read_inputs(&mut b);
            if b.read8(ram::P1STATUS + 4) != 0 {
                repeats.push(f);
            }
        }
        assert_eq!(repeats, [16, 25], "after 16 frames, then every 8");
        b.input = crate::input::START | crate::input::SELECT;
        read_inputs(&mut b);
        assert_eq!(b.read8(ram::STATCURNT), 0x01, "MVS hides select");
        assert_eq!(b.read8(ram::STATCURNT_RAW), 0x03);
    }

    #[test]
    fn coins_credits_and_start() {
        let mut b = board(true);
        init_backup_ram(&mut b);
        assert_eq!(credits(&b), 0);
        b.input = crate::input::COIN;
        assert!(count_coins(&mut b));
        assert!(!count_coins(&mut b), "held: one edge");
        b.input = 0;
        count_coins(&mut b);
        assert_eq!(credits(&b), 1);
        assert_eq!(start_flags(&mut b, 0x01), 0x01);
        credit_check(&mut b);
        assert_eq!(b.read8(ram::CREDIT_DEC), 1);
        credit_down(&mut b);
        assert_eq!(credits(&b), 0);
        assert_eq!(start_flags(&mut b, 0x01), 0, "no credits");
        b.dips &= !0x40; // free play
        assert_eq!(start_flags(&mut b, 0x05), 0x03);
    }

    #[test]
    fn the_cab_settings() {
        let mut b = board(true);
        assert_eq!(
            Cab::read(&{
                let mut f = board(true);
                init_backup_ram(&mut f);
                f
            }),
            Cab::default(),
            "the defaults are the backup RAM's own"
        );
        let cab =
            Cab { free_play: false, coinage: [Coinage { coins: 2, credits: 1 }, Coinage { coins: 1, credits: 3 }], demo_sound: false };
        cab.apply(&mut b);
        assert_eq!(Cab::read(&b), cab);
        assert_eq!(b.bram[0x46], 1, "SOUND_STOP");
        init_backup_ram(&mut b);
        assert_eq!(Cab::read(&b), cab, "the boot keeps them");
        let coin = |b: &mut Board| {
            b.input = crate::input::COIN;
            count_coins(b);
            b.input = 0;
            count_coins(b);
        };
        coin(&mut b);
        assert_eq!(credits(&b), 0, "one coin is not a credit yet");
        coin(&mut b);
        assert_eq!(credits(&b), 1);
        coin(&mut b);
        coin(&mut b);
        assert_eq!(credits(&b), 2, "two coins a credit");
        Cab { free_play: true, ..cab }.apply(&mut b);
        assert!(free_play(&b));
        assert_eq!(start_flags(&mut b, 0x01), 0x01);
        let mut aes = board(false);
        Cab { free_play: true, ..cab }.apply(&mut aes);
        assert!(aes.bram.iter().all(|&v| v == 0), "an AES has no backup RAM");
    }

    #[test]
    fn fix_clear_and_lsp_1st() {
        let mut b = board(true);
        fix_clear(&mut b);
        assert_eq!(b.lspc.vram[0x7000], 0x20);
        assert_eq!(b.lspc.vram[0x7020], 0xFF);
        assert_eq!(b.lspc.vram[0x7000 + 39 * 32 + 5], 0x20);
        lsp_1st(&mut b);
        assert_eq!(b.lspc.vram[0x8001], 0x0FFF);
        assert_eq!(b.lspc.vram[0x8401], 0xBE00);
        assert_eq!(b.lspc.vram[0], 0x00FF);
    }

    /// The wiki's example buffer, abridged: a direct list and a list in "ROM" (RAM here).
    #[test]
    fn mess_out_commands() {
        let mut b = board(true);
        init_bios_ram(&mut b, 1);
        let w = |b: &mut Board, at: &mut u32, v: u16| {
            b.write16(*at, v);
            *at += 2;
        };
        // a list at $100000: bytes with end code $FF, auto-inc $20, address $7024, "AB" + resume
        let mut at = 0x100000;
        for v in [0x0001, 0x00FF, 0x2002, 0x0003, 0x7024, 0x0004, 0x0010, 0x0100] {
            w(&mut b, &mut at, v);
        }
        for v in [0x0005, 0x0001, 0x0006, 0x040D, 0x4230, 0x0000] {
            w(&mut b, &mut at, v);
        }
        // the data at $100100: "AB",$FF,"C",$FF
        for (i, c) in [0x41u8, 0x42, 0xFF, 0x43, 0xFF].iter().enumerate() {
            b.write8(0x100100 + i as u32, *c);
        }
        // the buffer: one pointer, then a direct list (repeat $0147 three times at $7300)
        let mut p = ram::MESS_BUFFER;
        for v in [0x0010, 0x0000, 0x0000, 0x0000, 0x0003, 0x7300, 0x2002, 0x030C, 0x0147, 0x0000] {
            w(&mut b, &mut p, v);
        }
        b.write16(ram::MESS_POINT, (p >> 16) as u16);
        b.write16(ram::MESS_POINT + 2, p as u16);
        mess_out(&mut b);
        let v = &b.lspc.vram;
        assert_eq!(v[0x7024], 0x0041);
        assert_eq!(v[0x7044], 0x0042);
        // next line ($7064 + 1 = $7065), resume: "C"
        assert_eq!(v[0x7065], 0x0043);
        // repeat-and-increment: $4230, $4231, $4232, $4233
        assert_eq!(v[0x7085], 0x4230);
        assert_eq!(v[0x70E5], 0x4233);
        assert_eq!(v[0x7300], 0x0147);
        assert_eq!(v[0x7340], 0x0147);
        assert_eq!(read32(&mut b, ram::MESS_POINT), ram::MESS_BUFFER, "the buffer is emptied");
    }
}

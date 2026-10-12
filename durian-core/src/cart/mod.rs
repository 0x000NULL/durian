//! The cart: six flat ROM regions, however the game was packaged.
//!
//! `P` is held in 68000 address order (big-endian words): `p[0]` is the high byte of the reset
//! stack pointer. `C` is the sprite region with each chip pair byte-interleaved (odd chip at even
//! addresses), the same as the software list's `load16_byte` layout and `.neo`'s C block. `S`,
//! `M`, `V1` and `V2` are as dumped. ROM-FORMAT.md has the formats that produce a `Cart`.

pub mod neo;
pub mod set;

use std::fmt;

/// One ROM region of a cart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Area {
    /// 68000 program
    P,
    /// fix layer tiles
    S,
    /// Z80 program (replaces SM1)
    M,
    /// ADPCM-A samples (and ADPCM-B when the cart shares one V bus)
    V1,
    /// ADPCM-B samples on carts with a separate bus
    V2,
    /// sprite tiles
    C,
}

impl Area {
    pub const ALL: [Area; 6] = [Area::P, Area::S, Area::M, Area::V1, Area::V2, Area::C];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CartError {
    /// Not a format Durian recognises.
    Format(String),
    /// Recognised, but damaged or inconsistent.
    Invalid(String),
    /// A set needs a chip the zip (and its parent) lacks.
    Missing { set: String, rom: String, crc: u32 },
    /// Special cart hardware (encryption, protection) Durian does not emulate yet.
    Unsupported { set: String, hardware: String },
    /// A Neo Geo BIOS set. Durian never opens one.
    Bios(String),
}

impl fmt::Display for CartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CartError::Format(s) => write!(f, "not a Neo Geo game: {s}"),
            CartError::Invalid(s) => write!(f, "damaged cart: {s}"),
            CartError::Missing { set, rom, crc } => write!(f, "{set}: missing {rom} (crc {crc:08x})"),
            CartError::Unsupported { set, hardware } => {
                write!(f, "{set} uses {hardware} cart hardware, which Durian does not support before v1.0")
            }
            CartError::Bios(s) => write!(f, "{s} is a Neo Geo BIOS set, not a game: Durian has its own BIOS and never opens one"),
        }
    }
}

impl std::error::Error for CartError {}

/// A loaded cart.
#[derive(Clone, Default)]
pub struct Cart {
    /// The set or file name the cart came from (`mslug`, `hello`).
    pub name: String,
    /// A human title when the source gave one.
    pub title: String,
    pub p: Vec<u8>,
    pub s: Vec<u8>,
    pub m: Vec<u8>,
    pub v1: Vec<u8>,
    pub v2: Vec<u8>,
    pub c: Vec<u8>,
}

impl fmt::Debug for Cart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Cart({} P {:#x} S {:#x} M {:#x} V1 {:#x} V2 {:#x} C {:#x})",
            self.name,
            self.p.len(),
            self.s.len(),
            self.m.len(),
            self.v1.len(),
            self.v2.len(),
            self.c.len()
        )
    }
}

/// The fields of the 68000 program header at $100 (wiki: "68k program header").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    /// The byte after "NEO-GEO" (0 on carts).
    pub system: u8,
    /// NGH number, BCD.
    pub ngh: u16,
    pub p_size: u32,
    pub bram_ptr: u32,
    pub bram_size: u16,
    /// 0 = by the system ROM, 1 = by the game, 2 = none.
    pub eyecatcher: u8,
    pub eyecatcher_bank: u8,
    pub dips_jp: u32,
    pub dips_us: u32,
    pub dips_eu: u32,
    pub security_ptr: u32,
}

pub fn be16(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}

pub fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// Swaps the bytes of every 16-bit word (chip-dump order <-> 68000 order).
pub fn swap16(b: &mut [u8]) {
    for w in b.as_chunks_mut::<2>().0 {
        w.swap(0, 1);
    }
}

impl Cart {
    pub fn area(&self, a: Area) -> &[u8] {
        match a {
            Area::P => &self.p,
            Area::S => &self.s,
            Area::M => &self.m,
            Area::V1 => &self.v1,
            Area::V2 => &self.v2,
            Area::C => &self.c,
        }
    }

    pub fn area_mut(&mut self, a: Area) -> &mut Vec<u8> {
        match a {
            Area::P => &mut self.p,
            Area::S => &mut self.s,
            Area::M => &mut self.m,
            Area::V1 => &mut self.v1,
            Area::V2 => &mut self.v2,
            Area::C => &mut self.c,
        }
    }

    /// Total bytes held (the mobile memory budget counts this).
    pub fn bytes(&self) -> usize {
        Area::ALL.iter().map(|&a| self.area(a).len()).sum()
    }

    /// The program header, if P carries "NEO-GEO" at $100.
    pub fn header(&self) -> Option<Header> {
        let p = &self.p;
        if p.len() < 0x200 || &p[0x100..0x107] != b"NEO-GEO" {
            return None;
        }
        Some(Header {
            system: p[0x107],
            ngh: be16(p, 0x108),
            p_size: be32(p, 0x10A),
            bram_ptr: be32(p, 0x10E),
            bram_size: be16(p, 0x112),
            eyecatcher: p[0x114],
            eyecatcher_bank: p[0x115],
            dips_jp: be32(p, 0x116),
            dips_us: be32(p, 0x11A),
            dips_eu: be32(p, 0x11E),
            security_ptr: be32(p, 0x182),
        })
    }

    /// Structural checks every loader runs: P present, even and headed; S whole fix tiles
    /// (32 bytes); C whole sprite tiles (128 bytes); M present.
    pub fn validate(&self) -> Result<(), CartError> {
        let bad = |s: String| Err(CartError::Invalid(format!("{}: {s}", self.name)));
        if self.p.is_empty() || !self.p.len().is_multiple_of(2) {
            return bad(format!("P is {:#x} bytes", self.p.len()));
        }
        if self.header().is_none() {
            return bad("no NEO-GEO header at $100 in P".into());
        }
        if !self.s.len().is_multiple_of(32) {
            return bad(format!("S is {:#x} bytes, not whole fix tiles", self.s.len()));
        }
        if !self.c.len().is_multiple_of(128) {
            return bad(format!("C is {:#x} bytes, not whole sprite tiles", self.c.len()));
        }
        if self.m.is_empty() {
            return bad("no M (Z80) ROM".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn tiny() -> Cart {
        let mut p = vec![0u8; 0x400];
        p[0x100..0x107].copy_from_slice(b"NEO-GEO");
        p[0x108..0x10A].copy_from_slice(&0x0999u16.to_be_bytes());
        p[0x10A..0x10E].copy_from_slice(&0x400u32.to_be_bytes());
        Cart { name: "tiny".into(), p, s: vec![0; 64], m: vec![0; 16], c: vec![0; 256], ..Default::default() }
    }

    #[test]
    fn header_fields() {
        let c = tiny();
        let h = c.header().unwrap();
        assert_eq!(h.ngh, 0x0999);
        assert_eq!(h.p_size, 0x400);
        c.validate().unwrap();
    }

    #[test]
    fn validate_rejects_partial_tiles() {
        let mut c = tiny();
        c.c.push(0);
        assert!(matches!(c.validate(), Err(CartError::Invalid(_))));
        let mut c = tiny();
        c.p[0x100] = b'X';
        assert!(c.validate().is_err());
    }
}

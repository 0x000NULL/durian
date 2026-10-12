//! Video: the LSPC2, the generated L0 shrink table, colours, and Durian's own fix font (the SFIX
//! replacement).

pub mod l0;
pub mod lspc;

/// Durian's 8x8 font in fix-tile format, tile = ASCII (scripts/make-font.py; MIT).
pub static FONT: &[u8; 4096] = include_bytes!("font.bin");

/// The SFIX tile of the font's first opaque glyph: tiles $200-$27F are the font again with its
/// transparent colour 0 drawn as colour 15, for the HLE's own screens (`bios/ui.rs`): text that
/// stays readable over the game's sprites.
pub const OPAQUE_FONT: u16 = 0x200;

/// Durian's SFIX: the font in bank 0 of a 128 KiB fix ROM, the opaque font at
/// [`OPAQUE_FONT`], the rest blank.
pub fn sfix() -> Vec<u8> {
    let mut s = vec![0u8; 0x20000];
    s[..FONT.len()].copy_from_slice(FONT);
    let at = OPAQUE_FONT as usize * 32;
    for (i, &b) in FONT.iter().enumerate() {
        let lo = if b & 0x0F == 0 { 0x0F } else { b & 0x0F };
        let hi = if b & 0xF0 == 0 { 0xF0 } else { b & 0xF0 };
        s[at + i] = hi | lo;
    }
    s
}

/// A colour word as 0RGB8888 (wiki "Colors"; the wiki's colour converter for the dark bit): each
/// component is 5 bits plus a shared LSB that is the inverse of bit 15, a 6-bit value, widened
/// to 8 bits as (v << 2) | (v >> 4).
pub const fn color_rgb(c: u16) -> u32 {
    let lsb = ((c >> 15) & 1) ^ 1;
    let r = ((c >> 7) & 0x1E) | ((c >> 14) & 1);
    let g = ((c >> 3) & 0x1E) | ((c >> 13) & 1);
    let b = ((c << 1) & 0x1E) | ((c >> 12) & 1);
    (widen(r, lsb) << 16) | (widen(g, lsb) << 8) | widen(b, lsb)
}

const fn widen(v5: u16, lsb: u16) -> u32 {
    let v6 = ((v5 << 1) | lsb) as u32;
    (v6 << 2) | (v6 >> 4)
}

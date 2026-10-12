//! `.neo` (the NeoSD single-file format; layout in ROM-FORMAT.md): a 4096-byte little-endian
//! header, then P, S, M, V1, V2 and C back to back. P is stored as dumped (each word
//! byte-swapped); C is already pair-interleaved.

use super::{Area, Cart, CartError, swap16};

pub const HEADER_LEN: usize = 0x1000;
const NAME_AT: usize = 0x2C;
const NAME_LEN: usize = 33;
const MAKER_AT: usize = 0x4D;
const MAKER_LEN: usize = 17;

/// The header's descriptive fields.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    pub year: u32,
    pub genre: u32,
    pub screenshot: u32,
    pub ngh: u32,
    pub name: String,
    pub manufacturer: String,
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn text(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).trim().to_string()
}

/// True if `data` starts like a `.neo` file.
pub fn is_neo(data: &[u8]) -> bool {
    data.len() >= 4 && &data[..3] == b"NEO" && data[3] == 1
}

/// Parses a whole `.neo` file. `name` names the cart (usually the file stem).
pub fn parse(data: &[u8], name: &str) -> Result<(Cart, Meta), CartError> {
    if data.len() < HEADER_LEN || !is_neo(data) {
        return Err(CartError::Format(format!("{name}: no NEO\\x01 header")));
    }
    let sizes: Vec<usize> = (0..6).map(|i| le32(data, 4 + 4 * i) as usize).collect();
    let total = sizes.iter().try_fold(HEADER_LEN, |acc, &s| acc.checked_add(s));
    if total != Some(data.len()) {
        return Err(CartError::Invalid(format!(
            "{name}: the header's sizes add up to {:#x} bytes but the file is {:#x}",
            total.unwrap_or(usize::MAX),
            data.len()
        )));
    }
    let meta = Meta {
        year: le32(data, 0x1C),
        genre: le32(data, 0x20),
        screenshot: le32(data, 0x24),
        ngh: le32(data, 0x28),
        name: text(&data[NAME_AT..NAME_AT + NAME_LEN]),
        manufacturer: text(&data[MAKER_AT..MAKER_AT + MAKER_LEN]),
    };
    let mut cart = Cart { name: name.to_string(), title: meta.name.clone(), ..Default::default() };
    let mut at = HEADER_LEN;
    for (area, &len) in Area::ALL.iter().zip(&sizes) {
        *cart.area_mut(*area) = data[at..at + len].to_vec();
        at += len;
    }
    if !cart.p.len().is_multiple_of(2) {
        return Err(CartError::Invalid(format!("{name}: P is an odd number of bytes")));
    }
    swap16(&mut cart.p);
    cart.validate()?;
    Ok((cart, meta))
}

/// Writes a cart as `.neo` (Durian's own test programs ship this way).
pub fn write(cart: &Cart, meta: &Meta) -> Vec<u8> {
    let mut out = vec![0u8; HEADER_LEN];
    out[..4].copy_from_slice(b"NEO\x01");
    for (i, a) in Area::ALL.iter().enumerate() {
        out[4 + 4 * i..8 + 4 * i].copy_from_slice(&(cart.area(*a).len() as u32).to_le_bytes());
    }
    for (at, v) in [(0x1C, meta.year), (0x20, meta.genre), (0x24, meta.screenshot), (0x28, meta.ngh)] {
        out[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
    let n = meta.name.as_bytes();
    out[NAME_AT..NAME_AT + n.len().min(NAME_LEN - 1)].copy_from_slice(&n[..n.len().min(NAME_LEN - 1)]);
    let m = meta.manufacturer.as_bytes();
    out[MAKER_AT..MAKER_AT + m.len().min(MAKER_LEN - 1)].copy_from_slice(&m[..m.len().min(MAKER_LEN - 1)]);
    let mut p = cart.p.clone();
    swap16(&mut p);
    out.extend_from_slice(&p);
    for a in &Area::ALL[1..] {
        out.extend_from_slice(cart.area(*a));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cart::tests::tiny;

    #[test]
    fn round_trip() {
        let mut c = tiny();
        c.v1 = vec![1, 2, 3];
        c.v2 = vec![9];
        c.p[0] = 0x12;
        c.p[1] = 0x34;
        let meta = Meta { year: 2026, ngh: 0x999, name: "Durian hello".into(), manufacturer: "Durian".into(), ..Default::default() };
        let file = write(&c, &meta);
        assert_eq!(file.len(), HEADER_LEN + c.bytes());
        // P is stored byte-swapped
        assert_eq!(&file[HEADER_LEN..HEADER_LEN + 2], &[0x34, 0x12]);
        assert_eq!(&file[MAKER_AT..MAKER_AT + 6], b"Durian");
        let (back, m2) = parse(&file, "tiny").unwrap();
        assert_eq!(m2, meta);
        for a in Area::ALL {
            assert_eq!(back.area(a), c.area(a), "{a:?}");
        }
        assert_eq!(back.title, "Durian hello");
    }

    #[test]
    fn rejects_bad_sizes_and_magic() {
        let c = tiny();
        let mut file = write(&c, &Meta::default());
        file.push(0);
        assert!(matches!(parse(&file, "x"), Err(CartError::Invalid(_))));
        let mut file = write(&c, &Meta::default());
        file[3] = 2;
        assert!(matches!(parse(&file, "x"), Err(CartError::Format(_))));
        assert!(matches!(parse(b"NEO", "x"), Err(CartError::Format(_))));
    }
}

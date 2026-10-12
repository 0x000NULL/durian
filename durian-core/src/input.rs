//! The players' controls as one active-high mask: player 1 in bits 0-11, player 2 in bits
//! 16-27. `COIN` is the player's coin slot (MVS; CORE-ABI carries it on L), `SERVICE` the
//! cabinet's service button (CORE-ABI: L3).

pub const UP: u32 = 1 << 0;
pub const DOWN: u32 = 1 << 1;
pub const LEFT: u32 = 1 << 2;
pub const RIGHT: u32 = 1 << 3;
pub const A: u32 = 1 << 4;
pub const B: u32 = 1 << 5;
pub const C: u32 = 1 << 6;
pub const D: u32 = 1 << 7;
pub const START: u32 = 1 << 8;
pub const SELECT: u32 = 1 << 9;
pub const COIN: u32 = 1 << 10;
pub const SERVICE: u32 = 1 << 11;
/// Player 2's bits are player 1's shifted by this.
pub const P2_SHIFT: u32 = 16;

pub const NAMES: [&str; 12] = ["UP", "DOWN", "LEFT", "RIGHT", "A", "B", "C", "D", "START", "SELECT", "COIN", "SERVICE"];

/// The bit for a button name (`A`, `START`, `P2_A`, ...; case-insensitive).
pub fn bit(name: &str) -> Option<u32> {
    let up = name.to_ascii_uppercase();
    let (base, shift) = match up.strip_prefix("P2_") {
        Some(rest) => (rest.to_string(), P2_SHIFT),
        None => (up.strip_prefix("P1_").unwrap_or(&up).to_string(), 0),
    };
    let i = NAMES.iter().position(|&n| n == base)?;
    Some(1 << (i as u32 + shift))
}

#[cfg(test)]
mod tests {
    #[test]
    fn names() {
        assert_eq!(super::bit("start"), Some(super::START));
        assert_eq!(super::bit("P1_A"), Some(super::A));
        assert_eq!(super::bit("p2_coin"), Some(super::COIN << 16));
        assert_eq!(super::bit("L1"), None);
    }
}

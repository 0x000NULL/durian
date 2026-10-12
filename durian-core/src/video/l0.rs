//! The vertical shrink table (the L0 ROM's contents), generated: 256 tables of 256 bytes, one per
//! vertical shrink value `z`. Entry `i` of table `z` is the source line (tile index << 4 | row in
//! tile) that output line `i` of a sprite's top half shows; entries past the shrunk height are
//! $FF (the wiki's "L0 ROM" page; the bottom half reads the table backwards, see `lspc.rs`).
//!
//! The rule that picks which source lines a shrink value keeps is Durian's derivation
//! (CLEAN-ROOM "Derived: the L0 rule"): source line `s` is kept at shrink `z` when
//! `reverse8(s ^ $88) <= z`. In words: each tile's row 8 comes first, then row 0, 4, 12 ...
//! (bit-reversed order from 8), and within each row level the tiles join in the same order. It
//! reproduces the wiki's worked example ($1B: 0, 8, 16 ... 232, 248) and the CRC32 the wiki
//! publishes for the LO chip's dump (the table twice, 128 KiB), which the tests check.

/// The kept-line rank of source line `s`: lines with rank <= z show at shrink z.
#[inline]
pub const fn rank(s: u8) -> u8 {
    (s ^ 0x88).reverse_bits()
}

/// Builds the 64 KiB table.
pub fn build() -> Box<[u8; 0x10000]> {
    let mut t = Box::new([0xFFu8; 0x10000]);
    for z in 0..256usize {
        let mut i = 0;
        for s in 0..=255u8 {
            if rank(s) as usize <= z {
                t[z * 256 + i] = s;
                i += 1;
            }
        }
    }
    t
}

#[cfg(test)]
mod tests {
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = !0u32;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }

    #[test]
    fn matches_the_wiki_example() {
        let t = super::build();
        let z = 0x1B * 256;
        for (i, v) in [(0, 0x00), (1, 0x08), (2, 0x10), (26, 0xE8), (27, 0xF8), (28, 0xFF), (29, 0xFF), (255, 0xFF)] {
            assert_eq!(t[z + i], v, "line {i}");
        }
        // full size is the identity
        for i in 0..256 {
            assert_eq!(t[0xFF * 256 + i] as usize, i);
        }
        // shrink z keeps z + 1 lines, in order, then pads with $FF
        for z in 0..256 {
            let row = &t[z * 256..z * 256 + 256];
            assert!(row[..=z].windows(2).all(|w| w[0] < w[1]), "z {z}");
            assert!(row[z + 1..].iter().all(|&b| b == 0xFF), "z {z}");
        }
    }

    /// The wiki ("L0 ROM") gives the 128 KiB dump's CRC32 as 5A86CFF2; its first half is the
    /// table and the second half repeats it.
    #[test]
    fn matches_the_published_crc() {
        let t = super::build();
        let mut both = t.to_vec();
        both.extend_from_slice(&t[..]);
        assert_eq!(crc32(&both), 0x5A86_CFF2);
    }
}

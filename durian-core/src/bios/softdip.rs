//! Soft DIPs (wiki "Software DIPs"): the game's settings, described in its header for each
//! region, and their values.
//!
//! - **The description** at the header's pointer for the region: the game's name (16 bytes),
//!   four special settings (two times, words: BCD minutes and seconds, $FFFF unused; two counts,
//!   bytes: 1-99 and 0-100 "WITHOUT"/"INFINITE", $FF unused), ten simple settings (a byte each:
//!   the default in the upper nibble, the number of choices in the lower), then 12-byte strings:
//!   each used special setting's name, then each simple setting's name and its choices. A simple
//!   entry of zero choices with a used entry after it is a page break ("NEXT PAGE"): one string.
//! - **The values** are the 16 bytes of BIOS_GAME_DIP: the two time words, the two counts, the
//!   ten simple settings' choice numbers.
//! - **On an MVS** they are kept in the backup RAM, 16 bytes a slot from $D00220 (the wiki's
//!   "Games soft DIPs settings"; Durian's game is in slot 0). A new block gets the defaults, and
//!   a value out of its setting's range reads as the default. **An AES** always plays the
//!   defaults.

use crate::cart::Cart;

/// The soft DIPs of slot 0 in the backup RAM.
pub const BRAM_OFFSET: usize = 0x220;
pub const VALUES: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Minutes and seconds (the value is the BCD word $MMSS, up to 29:59).
    Time,
    /// A count, 1-99.
    Count,
    /// A number of times, 0 ("WITHOUT") to 100 ("INFINITE").
    Times,
    /// One of these choices (the value is its number).
    Choice(Vec<String>),
    /// The menu's page break: no value.
    NextPage,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    pub name: String,
    pub kind: Kind,
    /// Where its value is in the 16 bytes (a time takes two).
    pub at: usize,
    pub default: u16,
}

impl Setting {
    /// Whether `v` is a value this setting can take.
    pub fn valid(&self, v: u16) -> bool {
        let bcd_ok = |b: u16| b & 15 <= 9 && b >> 4 <= 9;
        match &self.kind {
            Kind::Time => v >> 8 <= 0x29 && bcd_ok(v >> 8) && (v & 0xFF) <= 0x59 && bcd_ok(v & 0xFF),
            Kind::Count => (1..=99).contains(&v),
            Kind::Times => v <= 100,
            Kind::Choice(c) => (v as usize) < c.len(),
            Kind::NextPage => true,
        }
    }

    /// The value's text, as a settings menu shows it.
    pub fn label(&self, v: u16) -> String {
        match &self.kind {
            Kind::Time => format!("{:X}:{:02X}", v >> 8, v & 0xFF),
            Kind::Count => v.to_string(),
            Kind::Times if v == 0 => "WITHOUT".into(),
            Kind::Times if v >= 100 => "INFINITE".into(),
            Kind::Times => v.to_string(),
            Kind::Choice(c) => c.get(v as usize).cloned().unwrap_or_default(),
            Kind::NextPage => String::new(),
        }
    }

    /// The value after `v`, or before it with `back`, wrapping (times step by 15 s).
    pub fn step(&self, v: u16, back: bool) -> u16 {
        let wrap = |v: i32, lo: i32, hi: i32| if v < lo { hi } else if v > hi { lo } else { v } as u16;
        match &self.kind {
            Kind::Time => {
                let secs = ((v >> 12) * 10 + ((v >> 8) & 15)) as i32 * 60 + ((v >> 4) & 15) as i32 * 10 + (v & 15) as i32;
                let s = wrap(secs + if back { -15 } else { 15 }, 0, 29 * 60 + 45) as u32;
                let (m, s) = (s / 60, s % 60);
                (((m / 10) << 12) | ((m % 10) << 8) | ((s / 10) << 4) | (s % 10)) as u16
            }
            Kind::Count => wrap(v as i32 + if back { -1 } else { 1 }, 1, 99),
            Kind::Times => wrap(v as i32 + if back { -1 } else { 1 }, 0, 100),
            Kind::Choice(c) => wrap(v as i32 + if back { -1 } else { 1 }, 0, c.len() as i32 - 1),
            Kind::NextPage => v,
        }
    }

    pub fn get(&self, values: &[u8; VALUES]) -> u16 {
        match self.kind {
            Kind::Time => u16::from_be_bytes([values[self.at], values[self.at + 1]]),
            _ => values[self.at] as u16,
        }
    }

    pub fn put(&self, values: &mut [u8; VALUES], v: u16) {
        match self.kind {
            Kind::Time => values[self.at..self.at + 2].copy_from_slice(&v.to_be_bytes()),
            Kind::NextPage => {}
            _ => values[self.at] = v as u8,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub game: String,
    pub settings: Vec<Setting>,
}

impl Table {
    /// The defaults, as BIOS_GAME_DIP holds them.
    pub fn defaults(&self) -> [u8; VALUES] {
        let mut v = [0u8; VALUES];
        // unused specials keep the header's $FFFF/$FF
        v[..4].fill(0xFF);
        v[4] = 0xFF;
        v[5] = 0xFF;
        for s in &self.settings {
            s.put(&mut v, s.default);
        }
        v
    }

    /// `values` with every out-of-range value back at its default.
    pub fn checked(&self, values: &[u8; VALUES]) -> [u8; VALUES] {
        let mut v = self.defaults();
        for s in &self.settings {
            let x = s.get(values);
            if s.valid(x) {
                s.put(&mut v, x);
            }
        }
        v
    }
}

fn text(p: &[u8], at: usize, n: usize) -> String {
    p.get(at..at + n)
        .map(|b| b.iter().map(|&c| if (0x20..0x7F).contains(&c) { c as char } else { ' ' }).collect::<String>())
        .unwrap_or_default()
        .trim_end()
        .to_string()
}

/// The soft-DIP description for `country` (0 Japan, 1 USA, 2 Europe), if the cart has one.
pub fn table(cart: &Cart, country: u8) -> Option<Table> {
    let h = cart.header()?;
    let ptr = match country {
        0 => h.dips_jp,
        1 => h.dips_us,
        _ => h.dips_eu,
    } as usize;
    let p = &cart.p;
    if ptr == 0 || ptr + 32 > p.len() {
        return None;
    }
    let mut strings = ptr + 32;
    let mut next = |n: usize| {
        let s = text(p, strings, 12);
        strings += 12 * n;
        s
    };
    let mut settings = Vec::new();
    for i in 0..2 {
        let d = u16::from_be_bytes([p[ptr + 16 + 2 * i], p[ptr + 17 + 2 * i]]);
        if d != 0xFFFF {
            settings.push(Setting { name: next(1), kind: Kind::Time, at: 2 * i, default: d });
        }
    }
    for i in 0..2 {
        let d = p[ptr + 20 + i];
        if d != 0xFF {
            settings.push(Setting { name: next(1), kind: if i == 0 { Kind::Count } else { Kind::Times }, at: 4 + i, default: d as u16 });
        }
    }
    let simple = &p[ptr + 22..ptr + 32];
    let last = simple.iter().rposition(|&e| e & 15 != 0);
    for (i, &e) in simple.iter().enumerate() {
        if last.is_none_or(|l| i > l) {
            break;
        }
        let n = (e & 15) as usize;
        let name = next(1);
        if n == 0 {
            settings.push(Setting { name, kind: Kind::NextPage, at: 6 + i, default: 0 });
            continue;
        }
        let choices = (0..n).map(|_| next(1)).collect();
        settings.push(Setting { name, kind: Kind::Choice(choices), at: 6 + i, default: (e >> 4) as u16 });
    }
    Some(Table { game: text(p, ptr, 16), settings })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cart whose header points at the wiki's second example table for every region.
    pub fn cart_with_table() -> Cart {
        let mut p = vec![0u8; 0x1000];
        p[0x100..0x107].copy_from_slice(b"NEO-GEO");
        for at in [0x116, 0x11A, 0x11E] {
            p[at..at + 4].copy_from_slice(&0x800u32.to_be_bytes());
        }
        let mut t = Vec::new();
        t.extend_from_slice(b"TEST ROM        ");
        t.extend_from_slice(&[0x42, 0x20, 0x20, 0x42, 0x42, 0x64, 0x24, 0x02, 0, 0, 0, 0, 0, 0, 0, 0]);
        for s in ["TIMER 1", "TIMER 2", "COUNTER", "COUNTER SPE", "LIVES", "1", "2", "3", "4", "HOW TO PLAY", "WITH", "WITHOUT"] {
            t.extend_from_slice(format!("{s:<12}").as_bytes());
        }
        p[0x800..0x800 + t.len()].copy_from_slice(&t);
        Cart { p, ..Default::default() }
    }

    #[test]
    fn the_wikis_example_table() {
        let t = table(&cart_with_table(), 1).unwrap();
        assert_eq!(t.game, "TEST ROM");
        let names: Vec<&str> = t.settings.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["TIMER 1", "TIMER 2", "COUNTER", "COUNTER SPE", "LIVES", "HOW TO PLAY"]);
        assert_eq!(t.settings[4].kind, Kind::Choice(vec!["1".into(), "2".into(), "3".into(), "4".into()]));
        assert_eq!(t.settings[4].default, 2);
        // the wiki's 42:20 is not a valid time (29 minutes at most): it reads as the default
        // anyway, as the header gives it
        assert_eq!(t.defaults(), [0x42, 0x20, 0x20, 0x42, 0x42, 0x64, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(t.settings[3].label(100), "INFINITE");
        assert_eq!(t.settings[1].label(0x2042), "20:42");
    }

    #[test]
    fn out_of_range_values_read_as_the_default() {
        let t = table(&cart_with_table(), 1).unwrap();
        let mut v = t.defaults();
        v[6] = 7; // LIVES has 4 choices
        v[7] = 1; // HOW TO PLAY: WITHOUT
        v[4] = 0; // a count of 0
        let c = t.checked(&v);
        assert_eq!((c[4], c[6], c[7]), (0x42, 2, 1));
    }

    #[test]
    fn steps_wrap() {
        let t = table(&cart_with_table(), 1).unwrap();
        let lives = &t.settings[4];
        assert_eq!(lives.step(3, false), 0);
        assert_eq!(lives.step(0, true), 3);
        let timer = &t.settings[1];
        assert_eq!(timer.step(0x2042, false), 0x2057);
        assert_eq!(timer.step(0x0000, true), 0x2945);
        assert_eq!(t.settings[3].step(100, false), 0);
    }
}

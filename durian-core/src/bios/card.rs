//! CARD ($C00468) and CARD_ERROR ($C0046E): the system ROM's memory card file system, written
//! for Durian from the wiki ("CARD", "CARD ERROR", "Memory card": the header, the directory, the
//! two FATs, 64-byte blocks, the answer codes). Where the wiki is open, Durian's choices are in
//! COMPAT "HLE BIOS" (the 2 KiB layout, the FAT checksum, the magic's filler bytes, the sub
//! number's size). The card is the board's 2 KiB 8-bit card: `Board::card[i]` is byte `i`.

use super::ram;
use super::ui::{Message, Task};
use crate::board::{Board, CARD_SIZE};

/// One block: the unit of the directory, the FATs and the saves.
pub const BLOCK: usize = 64;
/// Blocks on the 2 KiB card.
pub const BLOCKS: usize = CARD_SIZE / BLOCK;
/// The layout of a 2 KiB card: header, two directory blocks (32 entries), FAT 1, FAT 2, data.
pub const DIR_BLOCK: usize = 1;
pub const DIR_ENTRIES: usize = 2 * BLOCK / 4;
pub const FAT1_BLOCK: usize = 3;
pub const FAT2_BLOCK: usize = 4;
pub const FIRST_DATA: usize = 5;

/// BIOS_CARD_ANSWER codes.
pub const OK: u8 = 0x00;
pub const NO_CARD: u8 = 0x80;
pub const UNFORMATTED: u8 = 0x81;
pub const NO_DATA: u8 = 0x82;
pub const FAT_ERROR: u8 = 0x83;
pub const FULL: u8 = 0x84;
pub const WRITE_PROTECTED: u8 = 0x85;

/// FAT values.
const FREE: u8 = 0x00;
const LAST: u8 = 0x01;
const SYSTEM: u8 = 0x02;

/// The header's magic at $20: "NEO-GEO" and $80, one character in every other byte.
const MAGIC: [u8; 8] = *b"NEO-GEO\x80";
/// The header's CARD_SIZE word: the address space a 2 KiB 8-bit card takes.
const ADDRESS_SPACE: u16 = 0x1000;

fn magic_ok(c: &[u8]) -> bool {
    (0..8).all(|i| c[0x20 + 2 * i] == MAGIC[i])
}

fn fat_sum(c: &[u8], block: usize) -> u8 {
    c[block * BLOCK..block * BLOCK + BLOCKS].iter().fold(0u8, |s, &v| s.wrapping_add(v))
}

/// Formats `c` (region `country` in the header).
pub fn format(c: &mut [u8], country: u8) {
    c.fill(0);
    c[0xA..0xC].copy_from_slice(&ADDRESS_SPACE.to_be_bytes());
    for (i, &m) in MAGIC.iter().enumerate() {
        c[0x20 + 2 * i] = m;
    }
    c[0x30] = country;
    for e in 0..DIR_ENTRIES {
        c[DIR_BLOCK * BLOCK + 4 * e] = 0xFF;
    }
    for b in 0..FIRST_DATA {
        c[FAT1_BLOCK * BLOCK + b] = SYSTEM;
    }
    write_fat(c);
}

/// Copies FAT 1 over FAT 2 and stores both checksums.
fn write_fat(c: &mut [u8]) {
    let (a, b) = (FAT1_BLOCK * BLOCK, FAT2_BLOCK * BLOCK);
    let fat: Vec<u8> = c[a..a + BLOCKS].to_vec();
    c[b..b + BLOCKS].copy_from_slice(&fat);
    let s = fat_sum(c, FAT1_BLOCK);
    c[0xD] = s;
    c[0xE] = s;
}

/// Checks the card before a command: inserted, formatted, a good FAT (a bad copy is repaired
/// from the good one). Returns the answer code to stop with, if any.
fn check(b: &mut Board) -> Option<u8> {
    if !b.card_inserted {
        return Some(NO_CARD);
    }
    let c = &mut b.card[..];
    if !magic_ok(c) {
        return Some(UNFORMATTED);
    }
    let ok1 = fat_sum(c, FAT1_BLOCK) == c[0xD];
    let ok2 = fat_sum(c, FAT2_BLOCK) == c[0xE];
    match (ok1, ok2) {
        (true, true) => None,
        (true, false) => {
            write_fat(c);
            None
        }
        (false, true) => {
            let (a, b2) = (FAT1_BLOCK * BLOCK, FAT2_BLOCK * BLOCK);
            let fat: Vec<u8> = c[b2..b2 + BLOCKS].to_vec();
            c[a..a + BLOCKS].copy_from_slice(&fat);
            write_fat(c);
            None
        }
        (false, false) => Some(FAT_ERROR),
    }
}

fn entry(c: &[u8], e: usize) -> (u8, u16, u8) {
    let o = DIR_BLOCK * BLOCK + 4 * e;
    (c[o], u16::from_be_bytes([c[o + 1], c[o + 2]]), c[o + 3])
}

fn set_entry(c: &mut [u8], e: usize, sub: u8, ngh: u16, first: u8) {
    let o = DIR_BLOCK * BLOCK + 4 * e;
    c[o] = sub;
    c[o + 1..o + 3].copy_from_slice(&ngh.to_be_bytes());
    c[o + 3] = first;
}

fn find(c: &[u8], ngh: u16, sub: u8) -> Option<usize> {
    (0..DIR_ENTRIES).find(|&e| {
        let (s, n, _) = entry(c, e);
        s != 0xFF && s == sub && n == ngh
    })
}

/// The blocks of the save starting at `first`, following FAT 1 (a broken chain stops).
fn chain(c: &[u8], first: u8) -> Vec<usize> {
    let mut out = Vec::new();
    let mut blk = first as usize;
    while (FIRST_DATA..BLOCKS).contains(&blk) && out.len() < BLOCKS && !out.contains(&blk) {
        out.push(blk);
        match c[FAT1_BLOCK * BLOCK + blk] {
            LAST | FREE | SYSTEM => break,
            next => blk = next as usize,
        }
    }
    out
}

fn delete(c: &mut [u8], e: usize) {
    let (_, _, first) = entry(c, e);
    for blk in chain(c, first) {
        c[FAT1_BLOCK * BLOCK + blk] = FREE;
    }
    set_entry(c, e, 0xFF, 0, 0);
    write_fat(c);
}

/// The save sub-number: the byte at $10FDD0 (BIOS_CARD_SUB is "byte or word" on the wiki). A
/// game may byte-write it, or load straight after a search, leaving the search's mask word
/// ($0001: sub 0 exists) in place, and means sub 0, the byte. COMPAT "Memory card".
fn sub_number(b: &mut Board) -> u8 {
    b.read8(ram::CARD_SUB)
}

/// CARD: runs BIOS_CARD_COMMAND and sets BIOS_CARD_ANSWER.
pub fn card(b: &mut Board, country: u8) -> u8 {
    let cmd = b.read8(ram::CARD_COMMAND);
    let answer = run(b, cmd, country);
    b.write8(ram::CARD_ANSWER, answer);
    answer
}

fn run(b: &mut Board, cmd: u8, country: u8) -> u8 {
    let writes = matches!(cmd, 0 | 3 | 4 | 6);
    if !b.card_inserted {
        return NO_CARD;
    }
    if writes && b.card_write_protect {
        return WRITE_PROTECTED;
    }
    if cmd == 0 {
        format(&mut b.card, country);
        return OK;
    }
    if let Some(stop) = check(b) {
        return stop;
    }
    let ngh = b.read16(ram::CARD_FCB);
    let start = b.read16(ram::CARD_START) as u32 * 0x10000 + b.read16(ram::CARD_START + 2) as u32;
    let size = b.read16(ram::CARD_SIZE) as usize;
    let sub = sub_number(b);
    match cmd {
        // search: the subs this game has, as a mask
        1 => {
            let mut mask = 0u16;
            for e in 0..DIR_ENTRIES {
                let (s, n, _) = entry(&b.card, e);
                if s < 16 && n == ngh {
                    mask |= 1 << s;
                }
            }
            b.write16(ram::CARD_SUB, mask);
            if mask == 0 { NO_DATA } else { OK }
        }
        // load
        2 => {
            let Some(e) = find(&b.card, ngh, sub) else { return NO_DATA };
            let (_, _, first) = entry(&b.card, e);
            let data: Vec<u8> = chain(&b.card, first).iter().flat_map(|&blk| b.card[blk * BLOCK..(blk + 1) * BLOCK].to_vec()).collect();
            for (i, &v) in data.iter().take(size).enumerate() {
                b.write8(start + i as u32, v);
            }
            OK
        }
        // save: replaces the save of the same game and sub
        3 => {
            if let Some(e) = find(&b.card, ngh, sub) {
                delete(&mut b.card, e);
            }
            let need = size.div_ceil(BLOCK).max(1);
            let free: Vec<usize> = (FIRST_DATA..BLOCKS).filter(|&blk| b.card[FAT1_BLOCK * BLOCK + blk] == FREE).take(need).collect();
            let slot = (0..DIR_ENTRIES).find(|&e| entry(&b.card, e).0 == 0xFF);
            let (Some(slot), true) = (slot, free.len() == need) else { return FULL };
            let data: Vec<u8> = (0..need * BLOCK).map(|i| if i < size { b.read8(start + i as u32) } else { 0 }).collect();
            let c = &mut b.card[..];
            for (k, &blk) in free.iter().enumerate() {
                c[blk * BLOCK..(blk + 1) * BLOCK].copy_from_slice(&data[k * BLOCK..(k + 1) * BLOCK]);
                c[FAT1_BLOCK * BLOCK + blk] = free.get(k + 1).map(|&n| n as u8).unwrap_or(LAST);
            }
            set_entry(c, slot, sub, ngh, free[0] as u8);
            write_fat(c);
            OK
        }
        // delete
        4 => match find(&b.card, ngh, sub) {
            Some(e) => {
                delete(&mut b.card, e);
                OK
            }
            None => NO_DATA,
        },
        // the data title: a save's first 20 bytes
        5 => {
            let Some(e) = find(&b.card, ngh, sub) else { return NO_DATA };
            let (_, _, first) = entry(&b.card, e);
            let blk = first as usize;
            for i in 0..20 {
                let v = b.card[blk * BLOCK + i];
                b.write8(start + i as u32, v);
            }
            OK
        }
        // the user name, 16 bytes
        6 => {
            for i in 0..16 {
                b.card[0x10 + i] = b.read8(start + i as u32);
            }
            b.card[0xF] = 1;
            OK
        }
        7 => {
            if b.card[0xF] == 0 {
                return NO_DATA;
            }
            for i in 0..16 {
                let v = b.card[0x10 + i];
                b.write8(start + i as u32, v);
            }
            OK
        }
        _ => NO_DATA,
    }
}

/// CARD_ERROR (wiki "CARD ERROR", the SP-S2 table): what the system ROM does for a command and
/// its error. A save on an unformatted card (or a broken FAT), or a user-name save on an
/// unformatted card, formats the card and runs the command again: silently on an MVS, after a
/// question on an AES. A full card on a save opens the delete menu; the rest show a message.
/// Returns the screen to open (`ui.rs`), if any.
pub fn card_error(b: &mut Board, country: u8) -> Option<Task> {
    let cmd = b.read8(ram::CARD_COMMAND);
    let answer = b.read8(ram::CARD_ANSWER);
    match (cmd, answer) {
        (2 | 7, UNFORMATTED | WRITE_PROTECTED) => Some(Task::Message(Message::NoData)),
        (2, FAT_ERROR) => Some(Task::Message(Message::CardError)),
        (3, UNFORMATTED | FAT_ERROR) | (6, UNFORMATTED) => {
            if b.mvs {
                format(&mut b.card, country);
                card(b, country);
                None
            } else {
                Some(Task::FormatAsk { yes: false, fat_error: answer == FAT_ERROR })
            }
        }
        (3, FULL) => Some(Task::DeleteMenu { cursor: 0, entries: saves(&b.card) }),
        (3 | 4 | 6, WRITE_PROTECTED) => Some(Task::Message(Message::WriteProtected)),
        _ => None,
    }
}

/// The directory entries that hold a save, in directory order.
pub fn saves(c: &[u8]) -> Vec<usize> {
    (0..DIR_ENTRIES).filter(|&e| entry(c, e).0 != 0xFF).collect()
}

/// Directory entry `e`: its sub number, NGH and first block.
pub fn entry_of(c: &[u8], e: usize) -> (u8, u16, u8) {
    entry(c, e)
}

/// The data title of the save in entry `e` (its first 20 bytes, as command 5 reads them),
/// printable, trimmed.
pub fn title_of(c: &[u8], e: usize) -> String {
    let blk = entry(c, e).2 as usize;
    if !(FIRST_DATA..BLOCKS).contains(&blk) {
        return String::new();
    }
    c[blk * BLOCK..blk * BLOCK + 20]
        .iter()
        .map(|&v| if (0x20..0x7F).contains(&v) { v as char } else { ' ' })
        .collect::<String>()
        .trim_end()
        .to_string()
}

/// Deletes the save in directory entry `e` (the full-card menu).
pub fn delete_entry(c: &mut [u8], e: usize) {
    delete(c, e);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cart;

    fn board() -> Board {
        Board::new(Cart::default(), vec![0; 0x20000], false)
    }

    /// A CARD call with the sub number at $10FDD0 (the byte the HLE reads).
    fn command(b: &mut Board, cmd: u8, ngh: u16, sub: u8, start: u32, size: u16) -> u8 {
        b.write8(ram::CARD_COMMAND, cmd);
        b.write16(ram::CARD_FCB, ngh);
        b.write16(ram::CARD_SUB, (sub as u16) << 8);
        b.write16(ram::CARD_START, (start >> 16) as u16);
        b.write16(ram::CARD_START + 2, start as u16);
        b.write16(ram::CARD_SIZE, size);
        card(b, 1)
    }

    #[test]
    fn a_blank_card_is_unformatted_until_formatted() {
        let mut b = board();
        assert_eq!(command(&mut b, 1, 0x0201, 0, 0x100000, 0), UNFORMATTED);
        assert_eq!(b.read8(ram::CARD_ANSWER), UNFORMATTED);
        assert_eq!(command(&mut b, 0, 0, 0, 0, 0), OK);
        assert_eq!(&b.card[0xA..0xC], &[0x10, 0x00], "CARD_SIZE");
        assert_eq!((b.card[0x20], b.card[0x22], b.card[0x2E]), (b'N', b'E', 0x80), "the magic");
        assert_eq!(command(&mut b, 1, 0x0201, 0, 0x100000, 0), NO_DATA, "formatted, empty");
        b.card_inserted = false;
        assert_eq!(command(&mut b, 1, 0x0201, 0, 0x100000, 0), NO_CARD);
    }

    #[test]
    fn saves_load_search_and_delete() {
        let mut b = board();
        format(&mut b.card, 1);
        // a two-block save (100 bytes) from work RAM, sub 3
        for i in 0..100u32 {
            b.write8(0x100000 + i, i as u8 ^ 0x5A);
        }
        assert_eq!(command(&mut b, 3, 0x0201, 3, 0x100000, 100), OK);
        // and sub 1 byte-written at $10FDD0, whatever the byte after it holds
        b.write8(0x100200, 0x77);
        b.write8(ram::CARD_COMMAND, 3);
        b.write16(ram::CARD_SIZE, 64);
        b.write8(ram::CARD_SUB, 1);
        b.write8(ram::CARD_SUB + 1, 0x5A);
        b.write16(ram::CARD_START, 0x0010);
        b.write16(ram::CARD_START + 2, 0x0200);
        assert_eq!(card(&mut b, 1), OK);
        assert_eq!(command(&mut b, 1, 0x0201, 0, 0, 0), OK);
        assert_eq!(b.read16(ram::CARD_SUB), (1 << 3) | (1 << 1), "the search mask");
        assert_eq!(command(&mut b, 2, 0x0201, 3, 0x101000, 100), OK);
        assert!((0..100u32).all(|i| b.read8(0x101000 + i) == i as u8 ^ 0x5A), "loaded back");
        assert_eq!(command(&mut b, 2, 0x0063, 3, 0x101000, 100), NO_DATA, "another game's");
        // saving the same sub again replaces it, and the blocks come back
        let free = |b: &Board| (FIRST_DATA..BLOCKS).filter(|&k| b.card[FAT1_BLOCK * BLOCK + k] == FREE).count();
        let before = free(&b);
        assert_eq!(command(&mut b, 3, 0x0201, 3, 0x100000, 100), OK);
        assert_eq!(free(&b), before);
        assert_eq!(command(&mut b, 4, 0x0201, 3, 0, 0), OK);
        assert_eq!(free(&b), before + 2);
        assert_eq!(command(&mut b, 2, 0x0201, 3, 0x101000, 100), NO_DATA);
    }

    /// A search, then a load with the search's mask still in BIOS_CARD_SUB ($0001:
    /// sub 0 exists). The byte at $10FDD0 is 0, so it loads sub 0.
    #[test]
    fn a_load_straight_after_a_search_reads_sub_0() {
        let mut b = board();
        format(&mut b.card, 1);
        b.write8(0x100000, 0x24);
        assert_eq!(command(&mut b, 3, 0x0239, 0, 0x100000, 24), OK);
        assert_eq!(command(&mut b, 1, 0x0239, 0, 0, 0), OK);
        assert_eq!(b.read16(ram::CARD_SUB), 0x0001, "the search mask");
        b.write8(ram::CARD_COMMAND, 2);
        b.write16(ram::CARD_START, 0x0010);
        b.write16(ram::CARD_START + 2, 0x1000);
        b.write16(ram::CARD_SIZE, 24);
        assert_eq!(card(&mut b, 1), OK);
        assert_eq!(b.read8(0x101000), 0x24);
    }

    #[test]
    fn a_full_card_and_write_protect() {
        let mut b = board();
        format(&mut b.card, 1);
        let data_blocks = (BLOCKS - FIRST_DATA) as u16;
        assert_eq!(command(&mut b, 3, 0x0001, 0, 0x100000, data_blocks * 64), OK, "the whole card");
        assert_eq!(command(&mut b, 3, 0x0002, 0, 0x100000, 1), FULL);
        b.card_write_protect = true;
        assert_eq!(command(&mut b, 4, 0x0001, 0, 0, 0), WRITE_PROTECTED);
        assert_eq!(command(&mut b, 2, 0x0001, 0, 0x101000, 64), OK, "reading still works");
    }

    #[test]
    fn a_bad_fat_copy_is_repaired_and_two_are_an_error() {
        let mut b = board();
        format(&mut b.card, 1);
        b.card[FAT2_BLOCK * BLOCK + 9] = 0x33;
        assert_eq!(command(&mut b, 1, 0x0201, 0, 0, 0), NO_DATA, "repaired from FAT 1");
        assert_eq!(b.card[FAT2_BLOCK * BLOCK + 9], 0);
        b.card[FAT1_BLOCK * BLOCK + 9] = 0x33;
        b.card[FAT2_BLOCK * BLOCK + 10] = 0x44;
        assert_eq!(command(&mut b, 1, 0x0201, 0, 0, 0), FAT_ERROR);
        // CARD_ERROR: an AES asks first; an MVS formats for a save, then the save goes through
        b.write8(0x100000, 9);
        assert_eq!(command(&mut b, 3, 0x0201, 0, 0x100000, 1), FAT_ERROR);
        assert_eq!(card_error(&mut b, 1), Some(Task::FormatAsk { yes: false, fat_error: true }));
        assert_eq!(b.read8(ram::CARD_ANSWER), FAT_ERROR, "nothing done before the answer");
        b.mvs = true;
        assert_eq!(card_error(&mut b, 1), None);
        assert_eq!(b.read8(ram::CARD_ANSWER), OK);
        assert_eq!(command(&mut b, 2, 0x0201, 0, 0x101000, 1), OK);
        assert_eq!(b.read8(0x101000), 9);
    }

    #[test]
    fn the_user_name() {
        let mut b = board();
        format(&mut b.card, 1);
        assert_eq!(command(&mut b, 7, 0, 0, 0x100000, 0), NO_DATA, "no name yet");
        for (i, c) in b"DURIAN          ".iter().enumerate() {
            b.write8(0x100000 + i as u32, *c);
        }
        assert_eq!(command(&mut b, 6, 0, 0, 0x100000, 0), OK);
        assert_eq!(command(&mut b, 7, 0, 0, 0x100100, 0), OK);
        assert_eq!(b.read8(0x100100), b'D');
    }
}

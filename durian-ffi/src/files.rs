//! CORE-ABI v1.4's games made of files (docs/ffi-v1.4.md §1): a zip set and, for a clone, the
//! parent among the candidates, found by member CRCs, never by name; a `.neo`; the core-less
//! `parent_set` and `set_name`; `game_id` and the title. Every read happens inside the call,
//! through the app's callback; nothing is kept.

use crate::zip::{self, Member, Source};
use durian_core::Cart;
use durian_core::cart::neo;
use durian_core::cart::set::{SetDb, SetEntry, assemble_generic, is_bios_set};

/// The cart budget for mobile (ROM-FORMAT.md): every unencrypted commercial cart fits.
pub const BUDGET: u64 = 96 << 20;

/// A game, assembled, with its identity.
pub struct Game {
    pub cart: Cart,
    pub title: String,
    pub game_id: String,
}

/// Why a game was refused: a bad argument (`FB_ERR_ARG`) or a file the core will not run
/// (`FB_ERR_ROM`).
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    Arg,
    Rom,
}

/// A zip's name as the database compares it: no directories, no ".zip", no import-rename
/// suffix (" 2", " (2)", "-2"), lower case.
pub fn stem(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let lower = base.to_ascii_lowercase();
    let mut s = lower.strip_suffix(".zip").unwrap_or(&lower).to_string();
    if let Some(inner) = s.strip_suffix(')')
        && let Some((head, n)) = inner.rsplit_once(" (")
        && !n.is_empty()
        && n.bytes().all(|b| b.is_ascii_digit())
    {
        s = head.to_string();
    } else if let Some(i) = s.rfind([' ', '-'])
        && i + 1 < s.len()
        && s[i + 1..].bytes().all(|b| b.is_ascii_digit())
    {
        s.truncate(i);
    }
    s.trim().to_string()
}

/// The FNV-1a 32 of `b`.
fn fnv32(b: &[u8]) -> u32 {
    b.iter().fold(0x811c_9dc5, |h, &x| (h ^ x as u32).wrapping_mul(0x0100_0193))
}

/// game_id for a cart the database does not name: `neo-<ngh>-<FNV-1a 32 of P>`.
pub fn fallback_id(cart: &Cart) -> String {
    let ngh = cart.header().map_or(0, |h| h.ngh);
    format!("neo-{ngh:04x}-{:08x}", fnv32(&cart.p))
}

/// A database name as game_id: the setdb's names are already `[a-z0-9_]`; anything else falls
/// back.
fn set_id(set: &SetEntry, cart: &Cart) -> String {
    let ok = !set.name.is_empty()
        && set.name.len() <= 32
        && set.name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
    if ok { set.name.clone() } else { fallback_id(cart) }
}

/// The set a zip's members name, and whether it is the BIOS set: `None` for an unknown zip.
fn identify<'a>(db: &'a SetDb, name: &str, members: &[Member]) -> Result<Option<&'a SetEntry>, Refused> {
    let st = stem(name);
    let named: Vec<(&str, u32)> = members.iter().map(|m| (m.name.as_str(), m.crc)).collect();
    if is_bios_set(&st, &named) {
        return Err(Refused::Rom);
    }
    let crcs: Vec<u32> = members.iter().map(|m| m.crc).collect();
    Ok(db.best(&st, &crcs))
}

/// One file of the app's array: its name copied, its callback. `Arg` for a NULL name or read.
pub fn source(
    name: *const std::ffi::c_char,
    size: u64,
    ctx: *mut std::ffi::c_void,
    read: Option<zip::ReadFn>,
) -> Result<(String, Source), Refused> {
    if name.is_null() {
        return Err(Refused::Arg);
    }
    let read = read.ok_or(Refused::Arg)?;
    let name = unsafe { std::ffi::CStr::from_ptr(name) }.to_string_lossy().into_owned();
    Ok((name, Source { size, ctx, read }))
}

/// A `.neo` read whole.
fn neo_game(src: &Source, name: &str) -> Result<Game, Refused> {
    if src.size > BUDGET + neo::HEADER_LEN as u64 {
        return Err(Refused::Rom);
    }
    let mut data = vec![0u8; src.size as usize];
    src.read_at(0, &mut data).ok_or(Refused::Rom)?;
    let (cart, meta) = neo::parse(&data, &stem(name)).map_err(|_| Refused::Rom)?;
    drop(data);
    cart.validate().map_err(|_| Refused::Rom)?;
    let title = if meta.name.is_empty() { stem(name) } else { meta.name.clone() };
    let game_id = fallback_id(&cart);
    Ok(Game { cart, title, game_id })
}

/// `fb_durian_create`'s `.neo` in memory.
pub fn neo_bytes(rom: &[u8]) -> Option<Game> {
    if !neo::is_neo(rom) {
        return None;
    }
    let (cart, meta) = neo::parse(rom, "game").ok()?;
    cart.validate().ok()?;
    let title = if meta.name.is_empty() { "Neo Geo".to_string() } else { meta.name.clone() };
    let game_id = fallback_id(&cart);
    Some(Game { cart, title, game_id })
}

/// `create_files`: `files[0]` the game, the rest parent candidates (only their central
/// directories read unless one is used).
pub fn open(files: &[(String, Source)]) -> Result<Game, Refused> {
    let (name, src) = files.first().ok_or(Refused::Arg)?;
    if neo::is_neo(&{
        let mut head = [0u8; 4];
        if src.size >= 4 && src.read_at(0, &mut head).is_some() { head } else { [0; 4] }
    }) {
        return neo_game(src, name);
    }
    if !src.is_zip() {
        return Err(Refused::Rom);
    }
    let members = zip::central(src).ok_or(Refused::Rom)?;
    let db = SetDb::get();
    let Some(set) = identify(db, name, &members)? else { return generic(name, src, &members) };
    if set.unsupported().is_some() || set.cart_bytes() as u64 > BUDGET {
        return Err(Refused::Rom);
    }
    let crcs: Vec<u32> = members.iter().map(|m| m.crc).collect();
    let missing = db.missing(set, &crcs);
    let parent = if missing.is_empty() {
        None
    } else {
        set.parent.as_ref().ok_or(Refused::Rom)?;
        let found = files[1..].iter().find_map(|(_, c)| {
            if !c.is_zip() {
                return None;
            }
            let m = zip::central(c)?;
            missing.iter().all(|x| m.iter().any(|y| y.crc == *x)).then_some((c, m))
        });
        Some(found.ok_or(Refused::Rom)?)
    };
    let mut fetch = |spec: &durian_core::cart::set::RomSpec| {
        let pick = |ms: &[Member]| -> Option<usize> {
            match spec.crc {
                Some(c) => ms.iter().position(|m| m.crc == c),
                None => ms.iter().position(|m| spec.name.as_deref().is_some_and(|n| m.name.eq_ignore_ascii_case(n))),
            }
        };
        if let Some(i) = pick(&members) {
            return zip::read(src, &members[i]);
        }
        let (psrc, pm) = parent.as_ref()?;
        zip::read(psrc, &pm[pick(pm)?])
    };
    let cart = db.assemble(set, &mut fetch).map_err(|_| Refused::Rom)?;
    let game_id = set_id(set, &cart);
    Ok(Game { cart, title: set.title.clone(), game_id })
}

/// A zip the database does not know (homebrew): every member read, chips by name.
fn generic(name: &str, src: &Source, members: &[Member]) -> Result<Game, Refused> {
    if members.iter().map(|m| m.size).sum::<u64>() > BUDGET {
        return Err(Refused::Rom);
    }
    let mut chips = Vec::with_capacity(members.len());
    for m in members {
        chips.push((m.name.clone(), zip::read(src, m).ok_or(Refused::Rom)?));
    }
    let st = stem(name);
    let cart = assemble_generic(&st, chips).map_err(|_| Refused::Rom)?;
    let game_id = fallback_id(&cart);
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let title = base.rsplit_once('.').map_or(base, |(h, _)| h).to_string();
    Ok(Game { cart, title, game_id })
}

/// `parent_set`: the parent a zip needs, "" when it needs none. `None` for a file that is not
/// a zip.
pub fn parent_set(name: &str, src: &Source) -> Option<String> {
    if !src.is_zip() {
        return None;
    }
    let members = zip::central(src)?;
    let db = SetDb::get();
    let Ok(Some(set)) = identify(db, name, &members) else { return Some(String::new()) };
    let crcs: Vec<u32> = members.iter().map(|m| m.crc).collect();
    Some(if db.missing(set, &crcs).is_empty() { String::new() } else { set.parent.clone().unwrap_or_default() })
}

/// `set_name`: the canonical set a zip holds, "" for an unknown, BIOS or refused one. `None`
/// for a file that is not a zip.
pub fn set_name(name: &str, src: &Source) -> Option<String> {
    if !src.is_zip() {
        return None;
    }
    let members = zip::central(src)?;
    let db = SetDb::get();
    Some(match identify(db, name, &members) {
        Ok(Some(set)) if set.unsupported().is_none() => set.name.clone(),
        _ => String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stems() {
        assert_eq!(stem("C:\\roms/MSLUG.ZIP"), "mslug");
        assert_eq!(stem("mslug 2.zip"), "mslug");
        assert_eq!(stem("mslug (2).zip"), "mslug");
        assert_eq!(stem("mslug-2.zip"), "mslug");
        assert_eq!(stem("kof96.zip"), "kof96", "digits in the name stay");
        assert_eq!(stem("Metal Slug.zip"), "metal slug");
    }
}

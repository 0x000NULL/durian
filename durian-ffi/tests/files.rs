//! CORE-ABI v1.4 (docs/ffi-v1.4.md): games made of files through `FbFile` callbacks, the
//! core-less `parent_set` and `set_name`, `game_id` and the title, and the power-on settings.
//! Durian's own test sets (`durian_test::test_sets`, the release's durian-hello.zip and
//! durian-helloc.zip) and zips built here; no commercial carts.

use ::zip::CompressionMethod;
use durian_ffi::*;
use durian_test::test_sets::{assets, clone_p, hello_chips, zip_of};
use std::cell::{Cell, RefCell};
use std::ffi::{CString, c_char, c_void};
use std::ptr::{null, null_mut};

/// The approved frame of hello (abi.rs).
const HELLO_GOLDEN: u64 = 0xfef1_1178_55f6_38ce;
/// The frame of durian-helloc.zip (with its parent) after 60 frames, approved
/// 2026-10-12 (M6).
const CLONE_GOLDEN: Option<u64> = Some(0xb280_1006_ca10_cdde);

fn asset(name: &str) -> Vec<u8> {
    assets().into_iter().find(|(n, _)| *n == name).unwrap().1
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// A file served from memory, recording what was read and whether the core read it after
/// the call that was handed it returned.
struct Mem {
    name: CString,
    data: Vec<u8>,
    /// (offset, len) of every read.
    reads: RefCell<Vec<(u64, usize)>>,
    /// Off between calls: a read then is a violation.
    open: Cell<bool>,
    late: Cell<u32>,
    /// Make every read fail.
    broken: Cell<bool>,
}

impl Mem {
    fn new(name: &str, data: Vec<u8>) -> Box<Mem> {
        Box::new(Mem {
            name: CString::new(name).unwrap(),
            data,
            reads: RefCell::new(Vec::new()),
            open: Cell::new(false),
            late: Cell::new(0),
            broken: Cell::new(false),
        })
    }

    fn file(&self) -> FbFile {
        FbFile { name: self.name.as_ptr(), size: self.data.len() as u64, ctx: self as *const Mem as *mut c_void, read: Some(read_mem) }
    }

    fn served(&self) -> u64 {
        self.reads.borrow().iter().map(|r| r.1 as u64).sum()
    }

    /// Whether any read touched the bytes between the first 4 (the zip's magic) and the
    /// central directory: the members' headers and data.
    fn read_members(&self) -> bool {
        let d = &self.data;
        let end = (0..=d.len() - 22).rev().find(|&i| d[i..i + 4] == *b"PK\x05\x06").unwrap();
        let dir = u32::from_le_bytes(d[end + 16..end + 20].try_into().unwrap()) as u64;
        self.reads.borrow().iter().any(|&(o, n)| o < dir && o + n as u64 > 4)
    }
}

unsafe extern "C" fn read_mem(ctx: *mut c_void, offset: u64, buf: *mut u8, len: usize) -> i64 {
    let m = unsafe { &*(ctx as *const Mem) };
    if !m.open.get() {
        m.late.set(m.late.get() + 1);
    }
    m.reads.borrow_mut().push((offset, len));
    if m.broken.get() || offset > m.data.len() as u64 {
        return -1;
    }
    let src = &m.data[offset as usize..];
    let n = len.min(src.len());
    unsafe { std::ptr::copy_nonoverlapping(src.as_ptr(), buf, n) };
    n as i64
}

/// `create_files` over `files`, each open only during the call.
fn create(files: &[&Mem]) -> (*mut FbCore, FbStatus) {
    let arr: Vec<FbFile> = files.iter().map(|m| m.file()).collect();
    files.iter().for_each(|m| m.open.set(true));
    let mut st = FbStatus::ErrPanic;
    let c = unsafe { fb_durian_create_files(arr.as_ptr(), arr.len(), &mut st) };
    files.iter().for_each(|m| m.open.set(false));
    assert_eq!(st == FbStatus::Ok, !c.is_null());
    (c, st)
}

fn text(f: impl Fn(*mut c_char, usize) -> usize) -> String {
    let n = f(null_mut(), 0);
    let mut buf = vec![0u8; n + 1];
    assert_eq!(f(buf.as_mut_ptr().cast(), buf.len()), n);
    String::from_utf8(buf[..n].to_vec()).unwrap()
}

fn game_id(c: *mut FbCore) -> String {
    text(|p, n| unsafe { fb_durian_game_id(c, p, n) })
}

fn title(c: *mut FbCore) -> String {
    text(|p, n| unsafe { fb_durian_title(c, p, n) })
}

fn parent_set(m: &Mem) -> (String, usize) {
    let f = m.file();
    m.open.set(true);
    let s = text(|p, n| unsafe { fb_durian_parent_set(&f, p, n) });
    let n = unsafe { fb_durian_parent_set(&f, null_mut(), 0) };
    m.open.set(false);
    (s, n)
}

fn set_name(m: &Mem) -> String {
    let f = m.file();
    m.open.set(true);
    let s = text(|p, n| unsafe { fb_durian_set_name(&f, p, n) });
    m.open.set(false);
    s
}

fn frame_after_60(c: *mut FbCore) -> u64 {
    for _ in 0..60 {
        assert_eq!(unsafe { fb_durian_run_frame(c) }, FbStatus::Ok);
    }
    let p = unsafe { fb_durian_framebuffer(c) };
    fnv1a(unsafe { std::slice::from_raw_parts(p, 304 * 224 * 4) })
}

/// A member of [`raw_zip`]: its name, its data, and the CRC and size its directory declares
/// (`None`: the true ones).
type RawMember<'a> = (&'a str, &'a [u8], Option<u32>, Option<u32>);

/// A stored zip whose central directory may declare any CRC or size.
fn raw_zip(members: &[RawMember]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut dir = Vec::new();
    for &(name, data, crc, size) in members {
        let crc = crc.unwrap_or_else(|| zip_crc(data));
        let size = size.unwrap_or(data.len() as u32);
        let local = out.len() as u32;
        let head = |sig: u32, central: bool| {
            let mut h = Vec::new();
            h.extend_from_slice(&sig.to_le_bytes());
            if central {
                h.extend_from_slice(&20u16.to_le_bytes());
            }
            h.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0]); // version, flags, stored, time, date
            h.extend_from_slice(&crc.to_le_bytes());
            h.extend_from_slice(&size.to_le_bytes());
            h.extend_from_slice(&size.to_le_bytes());
            h.extend_from_slice(&(name.len() as u16).to_le_bytes());
            h.extend_from_slice(&0u16.to_le_bytes());
            if central {
                h.extend_from_slice(&[0; 8]); // comment, disk, internal attrs
                h.extend_from_slice(&[0; 4]); // external attrs
                h.extend_from_slice(&local.to_le_bytes());
            }
            h.extend_from_slice(name.as_bytes());
            h
        };
        out.extend(head(0x0403_4b50, false));
        out.extend_from_slice(data);
        dir.extend(head(0x0201_4b50, true));
    }
    let at = out.len() as u32;
    out.extend_from_slice(&dir);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&(members.len() as u16).to_le_bytes());
    out.extend_from_slice(&(members.len() as u16).to_le_bytes());
    out.extend_from_slice(&(dir.len() as u32).to_le_bytes());
    out.extend_from_slice(&at.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn zip_crc(b: &[u8]) -> u32 {
    durian_ffi::zip::crc32(b)
}

#[test]
fn the_set_through_files() {
    for (label, bytes) in
        [("deflated (the release's)", asset("durian-hello.zip")), ("stored", zip_of(&hello_chips(), CompressionMethod::Stored))]
    {
        let parent = Mem::new("durian-hello.zip", bytes);
        let (c, st) = create(&[&parent]);
        assert_eq!(st, FbStatus::Ok, "{label}");
        assert_eq!(game_id(c), "durianhello", "{label}: the set's name, not the file's");
        assert_eq!(title(c), "Durian Hello");
        assert_eq!(frame_after_60(c), HELLO_GOLDEN, "{label}: hello's frame");
        assert_eq!(parent.late.get(), 0, "no read after the call");
        unsafe { fb_durian_destroy(c) };
    }
}

#[test]
fn files_0_is_the_game() {
    let parent = Mem::new("durian-hello.zip", asset("durian-hello.zip"));
    let clone = Mem::new("durian-helloc.zip", asset("durian-helloc.zip"));
    // the clone, its parent among the candidates
    let (c, st) = create(&[&clone, &parent]);
    assert_eq!(st, FbStatus::Ok);
    assert_eq!(game_id(c), "durianhelloc");
    assert_eq!(title(c), "Durian Hello (clone)");
    let clone_frame = frame_after_60(c);
    assert_ne!(clone_frame, HELLO_GOLDEN, "the clone's own greeting");
    println!("durian-helloc.zip after 60 frames: FNV-1a 64 {clone_frame:016x}");
    if let Some(want) = CLONE_GOLDEN {
        assert_eq!(clone_frame, want);
    }
    if let Ok(path) = std::env::var("DURIAN_FFI_CLONE_PNG") {
        let px = unsafe { std::slice::from_raw_parts(fb_durian_framebuffer(c), 304 * 224 * 4) };
        let mut enc = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()), 304, 224);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(px).unwrap();
    }
    unsafe { fb_durian_destroy(c) };
    // the parent first: it is the game, and the clone is never opened past its directory
    parent.reads.borrow_mut().clear();
    clone.reads.borrow_mut().clear();
    let (c, _) = create(&[&parent, &clone]);
    assert_eq!(game_id(c), "durianhello");
    assert_eq!(frame_after_60(c), HELLO_GOLDEN);
    assert!(clone.reads.borrow().is_empty(), "a game that needs no parent reads no candidate");
    unsafe { fb_durian_destroy(c) };
    // the clone alone: its parent is missing
    let (c, st) = create(&[&clone]);
    assert!(c.is_null());
    assert_eq!(st, FbStatus::ErrRom);
    // an unused candidate has only its central directory read
    let other = Mem::new("other.zip", zip_of(&[("x-p1.p1", vec![1, 2, 3, 4])], CompressionMethod::Deflated));
    let (c, st) = create(&[&clone, &other, &parent]);
    assert_eq!(st, FbStatus::Ok);
    assert!(!other.read_members(), "only its central directory");
    assert!(clone.read_members(), "the game's chips are read");
    unsafe { fb_durian_destroy(c) };
    for m in [&parent, &clone, &other] {
        assert_eq!(m.late.get(), 0, "no read after the call");
    }
}

#[test]
fn names_never_matter() {
    let clone = Mem::new("DurianHelloC.Zip", asset("durian-helloc.zip"));
    for name in ["Durian Hello 2.zip", "DURIANHELLO.ZIP", "games/whatever (3).zip"] {
        let parent = Mem::new(name, asset("durian-hello.zip"));
        let (c, st) = create(&[&clone, &parent]);
        assert_eq!(st, FbStatus::Ok, "parent named {name}");
        assert_eq!(game_id(c), "durianhelloc");
        unsafe { fb_durian_destroy(c) };
        let (c, _) = create(&[&parent]);
        assert_eq!(game_id(c), "durianhello", "{name} is still durianhello");
        unsafe { fb_durian_destroy(c) };
        assert_eq!(set_name(&parent), "durianhello", "set_name of {name}");
    }
}

#[test]
fn parent_set_and_set_name() {
    let parent = Mem::new("durian-hello.zip", asset("durian-hello.zip"));
    let clone = Mem::new("Durian Clone.zip", asset("durian-helloc.zip"));
    assert_eq!(parent_set(&clone), ("durianhello".into(), 11));
    assert!(!clone.read_members(), "parent_set reads the central directory only");
    assert_eq!(parent_set(&parent).0, "", "not a clone");
    // a clone zip holding every chip needs no other file
    let mut merged = hello_chips();
    merged[0] = clone_p();
    let merged = Mem::new("merged.zip", zip_of(&merged, CompressionMethod::Deflated));
    assert_eq!(parent_set(&merged).0, "");
    // truncation, snprintf style
    let f = clone.file();
    let mut small = [0x55u8; 4];
    clone.open.set(true);
    assert_eq!(unsafe { fb_durian_parent_set(&f, small.as_mut_ptr().cast(), 4) }, 11);
    clone.open.set(false);
    assert_eq!(&small, b"dur\0");
    // not a zip: 0, and an empty string
    for (name, data) in
        [("hello.neo", asset("durian-hello.neo")), ("zeros.zip", vec![0; 4096]), ("notes.txt", b"not a zip at all".to_vec())]
    {
        let m = Mem::new(name, data);
        assert_eq!(parent_set(&m), (String::new(), 0), "{name}");
        assert_eq!(set_name(&m), "", "{name}");
    }
    // set_name: canonical, "" for unknown and BIOS
    assert_eq!(set_name(&clone), "durianhelloc");
    let unknown = Mem::new("mslug.zip", zip_of(&[("201-p1.p1", vec![9; 64])], CompressionMethod::Stored));
    assert_eq!(set_name(&unknown), "", "an unknown zip, whatever its name");
    let bios = Mem::new("x.zip", raw_zip(&[("sfix.sfix", &[0; 16], None, None)]));
    assert_eq!(set_name(&bios), "");
    unsafe {
        assert_eq!(fb_durian_parent_set(null(), null_mut(), 0), 0);
        assert_eq!(fb_durian_set_name(null(), null_mut(), 0), 0);
    }
}

#[test]
fn refusals() {
    let rom = |files: &[&Mem]| {
        let (c, st) = create(files);
        assert!(c.is_null());
        st
    };
    // not a zip, not a .neo
    assert_eq!(rom(&[&Mem::new("zeros.zip", vec![0; 4096])]), FbStatus::ErrRom);
    assert_eq!(rom(&[&Mem::new("readme.zip", b"Hello, this is a text file.\n".to_vec())]), FbStatus::ErrRom);
    // a truncated .neo, and a damaged zip (a chip's bytes changed: its CRC fails)
    let mut neo = asset("durian-hello.neo");
    neo.pop();
    assert_eq!(rom(&[&Mem::new("hello.neo", neo)]), FbStatus::ErrRom);
    let mut damaged = zip_of(&hello_chips(), CompressionMethod::Stored);
    damaged[200] ^= 0xFF;
    assert_eq!(rom(&[&Mem::new("durian-hello.zip", damaged)]), FbStatus::ErrRom);
    // a read error is a damaged file, not a crash
    let broken = Mem::new("durian-hello.zip", asset("durian-hello.zip"));
    broken.broken.set(true);
    assert_eq!(rom(&[&broken]), FbStatus::ErrRom);
    // a missing chip: the parent without its S ROM
    let no_s: Vec<_> = hello_chips().into_iter().filter(|(n, _)| !n.contains("s1")).collect();
    assert_eq!(rom(&[&Mem::new("durian-hello.zip", zip_of(&no_s, CompressionMethod::Stored))]), FbStatus::ErrRom);
    // a protected set (KOF '99, NEO-SMA), refused from its directory: no chip is read
    let sma = Mem::new(
        "kof99.zip",
        raw_zip(&[("251-p1.p1", &[0; 16], Some(0x006e_4532), None), ("ka.neo-sma", &[0; 16], Some(0x7766_d09e), None)]),
    );
    assert_eq!(rom(&[&sma]), FbStatus::ErrRom);
    assert!(!sma.read_members());
    // the BIOS set, by member name and by file name
    assert_eq!(rom(&[&Mem::new("bios.zip", raw_zip(&[("sp-s2.sp1", &[0; 16], None, None)]))]), FbStatus::ErrRom);
    assert_eq!(rom(&[&Mem::new("NeoGeo.zip", raw_zip(&[("x-p1.p1", &[0; 16], None, None)]))]), FbStatus::ErrRom);
    // over budget: a directory declaring 100 MB is refused before any member is read
    let big = Mem::new("big.zip", raw_zip(&[("big-p1.p1", &[0; 16], None, Some(100 << 20))]));
    assert_eq!(rom(&[&big]), FbStatus::ErrRom);
    assert!(!big.read_members(), "refused from the central directory");
    assert!(big.served() < 4096);
    // bad arguments
    let mut st = FbStatus::Ok;
    assert!(unsafe { fb_durian_create_files(null(), 1, &mut st) }.is_null());
    assert_eq!(st, FbStatus::ErrArg);
    let m = Mem::new("durian-hello.zip", asset("durian-hello.zip"));
    let mut f = m.file();
    assert!(unsafe { fb_durian_create_files(&f, 0, &mut st) }.is_null());
    assert_eq!(st, FbStatus::ErrArg);
    f.read = None;
    assert!(unsafe { fb_durian_create_files(&f, 1, &mut st) }.is_null());
    assert_eq!(st, FbStatus::ErrArg);
    f = m.file();
    f.name = null();
    assert!(unsafe { fb_durian_create_files(&f, 1, &mut st) }.is_null());
    assert_eq!(st, FbStatus::ErrArg);
}

#[test]
fn fallback_ids() {
    // a .neo, through create and create_files
    let neo = asset("durian-hello.neo");
    let mut st = FbStatus::ErrPanic;
    let a = unsafe { fb_durian_create(neo.as_ptr(), neo.len(), null(), 0, &mut st) };
    let id = game_id(a);
    assert!(id.starts_with("neo-0999-") && id.len() == 17, "{id}");
    println!("hello.neo game_id: {id}");
    assert!(id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'));
    assert_eq!(title(a), "Durian hello");
    let m = Mem::new("anything.neo", neo);
    let (b, _) = create(&[&m]);
    assert_eq!(game_id(b), id, "the same cart, the same id");
    // a homebrew zip (its P is no set's): chips by name, the fallback id with its own P hash
    let mut chips = hello_chips();
    chips[0] = ("game-p1.p1", clone_p().1);
    let hb = Mem::new("My Homebrew.zip", zip_of(&chips, CompressionMethod::Deflated));
    // a P no set has
    let mut p = chips[0].1.clone();
    p[0x40] ^= 0x01;
    chips[0] = ("game-p1.p1", p);
    let hb2 = Mem::new("My Homebrew.zip", zip_of(&chips, CompressionMethod::Deflated));
    assert_eq!(set_name(&hb2), "", "unknown to the database");
    let (c, st) = create(&[&hb2]);
    assert_eq!(st, FbStatus::Ok);
    let hid = game_id(c);
    assert!(hid.starts_with("neo-0999-") && hid != id, "{hid}");
    assert_eq!(title(c), "My Homebrew");
    assert_eq!(set_name(&hb), "durianhelloc", "a clone's P alone names the clone");
    unsafe {
        fb_durian_destroy(a);
        fb_durian_destroy(b);
        fb_durian_destroy(c);
    }
}

#[test]
fn power_on_settings() {
    let neo = asset("durian-hello.neo");
    let mut st = FbStatus::ErrPanic;
    let c = unsafe { fb_durian_create(neo.as_ptr(), neo.len(), null(), 0, &mut st) };
    let ng = || machine(unsafe { &*c });
    assert!(ng().settings.mvs && ng().settings.country == 1, "MVS, USA by default");
    // before the first frame: at once
    assert_eq!(unsafe { fb_durian_set_machine(c, 1, 0) }, FbStatus::Ok);
    assert!(!ng().board.mvs && ng().settings.country == 0, "an AES in Japan now");
    assert_eq!(unsafe { fb_durian_set_machine(c, 2, 0) }, FbStatus::ErrArg);
    assert_eq!(unsafe { fb_durian_set_machine(c, 0, 3) }, FbStatus::ErrArg);
    assert!(!ng().board.mvs, "a refused value changes nothing");
    assert_eq!(unsafe { fb_durian_set_machine(c, 0, 1) }, FbStatus::Ok);
    // the cabinet
    let cab = FbDurianCab { free_play: 1, coins: [2, 1], credits: [1, 3], demo_sound: 0 };
    assert_eq!(unsafe { fb_durian_set_cab(c, &cab) }, FbStatus::Ok);
    let b = &ng().board;
    assert_eq!((b.dips & 0x40, &b.bram[0x3A..0x3E], b.bram[0x46]), (0, &[2u8, 1, 1, 3][..], 1));
    for bad in [FbDurianCab { coins: [0, 1], ..cab }, FbDurianCab { credits: [1, 10], ..cab }, FbDurianCab { free_play: 2, ..cab }] {
        assert_eq!(unsafe { fb_durian_set_cab(c, &bad) }, FbStatus::ErrArg);
    }
    assert_eq!(unsafe { fb_durian_set_cab(c, null()) }, FbStatus::ErrArg);
    assert_eq!(ng().board.bram[0x3A], 2, "a refused cab changes nothing");
    // the calendar, carried across a reset
    unsafe { fb_durian_set_rtc(c, 1_791_806_400) }; // Monday 2026-10-12 12:00
    assert_eq!(ng().board.rtc.now, durian_core::rtc::Calendar::default());
    for _ in 0..600 {
        unsafe { fb_durian_run_frame(c) };
    }
    // after the first frame: from the next reset
    assert_eq!(unsafe { fb_durian_set_machine(c, 1, 2) }, FbStatus::Ok);
    assert!(ng().board.mvs, "still the MVS until the reset");
    assert_eq!(unsafe { fb_durian_reset(c) }, FbStatus::Ok);
    assert!(!ng().board.mvs && ng().settings.country == 2);
    let now = ng().board.rtc.now;
    assert_eq!((now.hour, now.minute, now.second), (0x12, 0, 0x10), "600 frames is 10 s");
    unsafe {
        fb_durian_set_rtc(null_mut(), 0);
        assert_eq!(fb_durian_set_machine(null_mut(), 0, 0), FbStatus::ErrArg);
        assert_eq!(fb_durian_set_cab(null_mut(), &cab), FbStatus::ErrArg);
        assert_eq!(fb_durian_title(null(), null_mut(), 0), 0);
        assert_eq!(fb_durian_game_id(null(), null_mut(), 0), 0);
        fb_durian_destroy(c);
    }
}

#[test]
fn the_exit_sets_through_files() {
    let Some(dir) = durian_test::roms_dir() else { return };
    for set in ["mslug", "samsho2", "kof96", "blazstar", "pbobblen", "tophuntr"] {
        let data = std::fs::read(dir.join(format!("{set}.zip"))).unwrap();
        let m = Mem::new(&format!("{set} (renamed).zip"), data);
        let (c, st) = create(&[&m]);
        assert_eq!(st, FbStatus::Ok, "{set}");
        assert_eq!(game_id(c), set);
        assert_eq!(set_name(&m), set);
        println!("{set}: {} ({} KiB read)", title(c), m.served() >> 10);
        unsafe { fb_durian_destroy(c) };
    }
}

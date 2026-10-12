//! How `durian_core` plugs into the generic frontend traits: [`Console`] (the machine plus the
//! host's buttons and its picture), the slot and save traits through [`Machine`], and the
//! library's [`NeoGeoPlatform`].
//!
//! The LSPC's frame is 320x224, of which cabinets show the middle 304 columns (games keep the 8
//! each side clear). The game window shows those 304x224 stretched to 4:3 (the monitor's
//! picture: CORE-ABI v1.3's picture rule); everything else (slot pictures, thumbnails, the
//! library) works on a fixed 4:3 copy, 256x192 BGR555, [`Console::picture`], each dot the average
//! of the visible frame's dots under it.
//!
//! The save file is the non-volatile memory (`NeoGeo::nvram`): the 2 KiB memory card, then the
//! 64 KiB backup RAM (the MVS's settings, bookkeeping and the games' blocks). One per set,
//! `<data dir>/durian/saves/<set>.sav`, never beside the zip. A state keeps the live memory card
//! (`NeoGeo::load_state`): loading a slot never rolls a card save back.

use crate::library::{Art, Platform, RomInfo};
use crate::saves::SaveRam;
use crate::slots::{SlotFormat, Snapshot};
use anyhow::{Context, Result};
use durian_core::{NeoGeo, SCREEN_H, SCREEN_W, Settings, VISIBLE_W};
use std::path::{Path, PathBuf};

/// The fixed picture of the frontend (slots, library art, thumbnails): 4:3.
pub const PIC_W: usize = 256;
pub const PIC_H: usize = 192;

/// The columns the game window shows: the middle `VISIBLE_W` of the LSPC's 320.
pub const FRAME_W: usize = VISIBLE_W;
pub const FRAME_H: usize = SCREEN_H;
const LEFT: usize = (SCREEN_W - VISIBLE_W) / 2;

/// durian-core's save-state format. `NeoGeo::save_state` is bincode of the machine with no
/// version field of its own, so the slot header carries this number: raise it whenever
/// durian-core's state layout changes, so older slots are listed as an older version, not loaded.
pub const STATE_VERSION: u32 = 5; // 2: the YM2610 carries the FM core (M4); 3: the RTC (M5); 4: BIOS screens; 5: cab settings

/// Durian's slot files: `DURN`, [`STATE_VERSION`], a 256x192 BGR555 picture.
pub const NEO_SLOTS: SlotFormat =
    SlotFormat { magic: *b"DURN", core_version: STATE_VERSION, emulator: env!("CARGO_PKG_VERSION"), frame_w: PIC_W, frame_h: PIC_H };

/// Where a session that quits mid-game keeps its place (`<set>.s9.state`): past the eight
/// slots, so the slot lists never show it.
pub const RESUME_SLOT: u8 = 9;

/// The library's only system tag.
pub const SYSTEM_NEOGEO: &str = "neogeo";

/// The game a file belongs to, for its save file: the set name (the file stem).
pub fn game_key(rom: &Path) -> String {
    rom.file_stem().map(|s| s.to_string_lossy().into_owned()).filter(|s| !s.is_empty()).unwrap_or_else(|| "game".into())
}

/// The save file of `rom`'s set in `saves_dir`.
pub fn save_path(saves_dir: &Path, rom: &Path) -> PathBuf {
    saves_dir.join(format!("{}.sav", game_key(rom)))
}

/// 0RGB -> BGR555 (the top 5 of each 8 bits).
pub fn bgr555(p: u32) -> u16 {
    (((p >> 19) & 31) | ((p >> 11) & 31) << 5 | ((p >> 3) & 31) << 10) as u16
}

/// FNV-1a 64 of the non-volatile memory: the save file is owed when it changes. (The HLE writes
/// backup RAM directly, so a flag on the bus would miss its writes.)
fn nvram_hash(ng: &NeoGeo) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in ng.board.card.iter().chain(&ng.board.bram) {
        h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// A game in the frontend: the machine, the file it plays, the host's buttons for it (re-applied
/// after every reset and state load, CORE-ABI's rule (d)) and its last picture.
pub struct Console {
    pub ng: NeoGeo,
    /// The zip set or `.neo` file.
    pub image: PathBuf,
    buttons: u16,
    /// The visible frame, 0RGB, `FRAME_W` x `FRAME_H`.
    frame: Vec<u32>,
    /// The non-volatile memory's hash when the save file last matched it.
    saved_hash: u64,
}

impl Console {
    pub fn new(ng: NeoGeo, image: &Path) -> Console {
        let saved_hash = nvram_hash(&ng);
        let mut c = Console { ng, image: image.to_path_buf(), buttons: 0, frame: vec![0; FRAME_W * FRAME_H], saved_hash };
        c.refresh_frame();
        c
    }

    /// Opens a zip set (its parent's zip beside it) or a `.neo` file and powers the machine on.
    pub fn open(image: &Path) -> Result<Console> {
        Console::open_with(image, Settings::default())
    }

    /// [`Console::open`] as an MVS or an AES.
    pub fn open_with(image: &Path, settings: Settings) -> Result<Console> {
        let cart = durian_test::open_cart(image)?;
        Ok(Console::new(NeoGeo::with_settings(cart, settings), image))
    }

    pub fn run_frame(&mut self) {
        self.ng.run_frame();
        self.refresh_frame();
    }

    /// Take the visible columns of the machine's frame.
    fn refresh_frame(&mut self) {
        for (y, row) in self.frame.as_chunks_mut::<FRAME_W>().0.iter_mut().enumerate() {
            row.copy_from_slice(&self.ng.frame[y * SCREEN_W + LEFT..y * SCREEN_W + LEFT + FRAME_W]);
        }
    }

    /// Audio made since the last call, stereo frames at `config::AUDIO_RATE`, appended to `out`.
    pub fn drain_audio(&mut self, out: &mut Vec<[i16; 2]>) {
        let a = self.ng.drain_audio();
        out.extend(a.as_chunks::<2>().0.iter().copied());
    }

    /// The buttons held (player 1, `input::NEO_BUTTONS` order: `durian_core::input`'s bits).
    pub fn set_buttons(&mut self, mask: u16) {
        self.buttons = mask & crate::input::ALL;
        self.ng.set_input(self.buttons as u32);
    }

    /// MVS (true) or AES.
    pub fn mvs(&self) -> bool {
        self.ng.settings.mvs
    }

    /// Power cycle: the same cart booted afresh as `settings` says (the MVS/AES switch takes
    /// effect here); the memory card, the backup RAM and the host's buttons stay.
    /// Sets the MVS calendar clock to the host's local time, as a real board's battery-kept RTC
    /// would read (the window does this at every power-on; headless runs keep the fixed date).
    pub fn set_host_calendar(&mut self) {
        self.ng.set_calendar(host_calendar(chrono::Local::now().naive_local()));
    }

    pub fn power_cycle(&mut self, settings: Settings) {
        let nvram = self.ng.nvram();
        let cart = std::mem::take(&mut self.ng.board.cart);
        self.ng = NeoGeo::with_settings(cart, settings);
        self.ng.load_nvram(&nvram);
        // the boot reads the backup RAM: start over from it
        self.ng.reset();
        self.ng.set_input(self.buttons as u32);
        self.refresh_frame();
    }

    pub fn frame_count(&self) -> u64 {
        self.ng.frames
    }

    pub fn save_state(&self) -> Vec<u8> {
        self.ng.save_state()
    }

    /// Load a state (the machine is untouched on failure); the live memory card stays (durian-core
    /// keeps it), the host's buttons are re-applied and the picture is the state's.
    pub fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        self.load_state_keep_picture(data)?;
        // the state carries no picture: the next frame draws it, so draw one now from the
        // restored machine without running it (its VRAM and palettes are the state's)
        self.redraw();
        Ok(())
    }

    /// [`Console::load_state`] without the picture (run-ahead shows the later one).
    pub fn load_state_keep_picture(&mut self, data: &[u8]) -> Result<(), String> {
        self.ng.load_state(data)?;
        self.ng.set_input(self.buttons as u32);
        Ok(())
    }

    /// Draws every active line from the machine's current VRAM, palettes and LSPC registers.
    fn redraw(&mut self) {
        let NeoGeo { board, frame, .. } = &mut self.ng;
        for v in 0..SCREEN_H {
            let s = if board.lspc.board_fix { &board.sfix[..] } else { &board.cart.s[..] };
            board.lspc.render_line(v, &mut frame[v * SCREEN_W..(v + 1) * SCREEN_W], &board.cart.c, s);
        }
        self.refresh_frame();
    }

    /// The visible frame: 0RGB, `FRAME_W` x `FRAME_H`.
    pub fn frame(&self) -> (&[u32], usize, usize) {
        (&self.frame, FRAME_W, FRAME_H)
    }

    /// The frontend's picture: the visible frame filled into 256x192 (each dot the average of
    /// the frame's dots it covers), 0RGB.
    pub fn picture_0rgb(&self) -> Vec<u32> {
        fit_4_3(&self.frame, FRAME_W, FRAME_H)
    }

    /// The frontend's picture as BGR555 (slot files).
    pub fn picture(&self) -> Vec<u16> {
        self.picture_0rgb().into_iter().map(bgr555).collect()
    }

    /// The frontend's picture as packed RGB8 (the launcher's slot `.png`, title captures).
    pub fn picture_rgb(&self) -> Vec<u8> {
        self.picture_0rgb().into_iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, p as u8]).collect()
    }

    /// The cart's NGH number (`NGH-0201`), else the set name.
    pub fn code(&self) -> String {
        code_of(&self.ng.board.cart)
    }

    /// The memory card or the backup RAM changed since the last call.
    pub fn save_dirty(&mut self) -> bool {
        let h = nvram_hash(&self.ng);
        let dirty = h != self.saved_hash;
        self.saved_hash = h;
        dirty
    }

    /// The save file's bytes: the card, then the backup RAM.
    pub fn save_data(&self) -> Option<Vec<u8>> {
        Some(self.ng.nvram())
    }

    /// Restore a save file (a short file fills what it covers) and boot again from it: the HLE
    /// reads the backup RAM at power-on.
    pub fn load_save(&mut self, data: &[u8]) {
        if data.len() != durian_core::NVRAM_SIZE {
            eprintln!("warning: a {}-byte save file is not {} bytes; using what it covers", data.len(), durian_core::NVRAM_SIZE);
        }
        self.ng.load_nvram(data);
        self.ng.reset();
        self.ng.set_input(self.buttons as u32);
        self.saved_hash = nvram_hash(&self.ng);
    }
}

/// `fw` x `fh` 0RGB -> 256x192 0RGB, each dot the box average of the source dots under it.
pub fn fit_4_3(src: &[u32], fw: usize, fh: usize) -> Vec<u32> {
    let mut out = vec![0u32; PIC_W * PIC_H];
    if fw == 0 || fh == 0 || src.len() < fw * fh {
        return out;
    }
    for y in 0..PIC_H {
        let (y0, y1) = (y * fh / PIC_H, ((y + 1) * fh / PIC_H).max(y * fh / PIC_H + 1));
        for x in 0..PIC_W {
            let (x0, x1) = (x * fw / PIC_W, ((x + 1) * fw / PIC_W).max(x * fw / PIC_W + 1));
            let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
            for sy in y0..y1.min(fh) {
                for &p in &src[sy * fw + x0..sy * fw + x1.min(fw)] {
                    r += p >> 16 & 0xFF;
                    g += p >> 8 & 0xFF;
                    b += p & 0xFF;
                    n += 1;
                }
            }
            let n = n.max(1);
            out[y * PIC_W + x] = ((r + n / 2) / n) << 16 | ((g + n / 2) / n) << 8 | ((b + n / 2) / n);
        }
    }
    out
}

/// A running machine as the generic save and slot code sees it (the traits are foreign, so a
/// local wrapper carries the impls).
pub struct Machine<'a> {
    pub c: &'a mut Console,
    /// The picture as BGR555, made when `Snapshot::picture` first asks for it.
    picture: std::cell::OnceCell<Vec<u16>>,
}

impl<'a> Machine<'a> {
    pub fn new(c: &'a mut Console) -> Self {
        Machine { c, picture: std::cell::OnceCell::new() }
    }
}

impl Snapshot for Machine<'_> {
    fn save_state(&self) -> Vec<u8> {
        self.c.save_state()
    }
    fn load_state(&mut self, body: &[u8]) -> Result<(), String> {
        self.c.load_state(body)
    }
    fn frame_count(&self) -> u64 {
        self.c.frame_count()
    }
    fn picture(&self) -> &[u16] {
        self.picture.get_or_init(|| self.c.picture())
    }
    /// The slot's `.png` for the Fruit Basket launcher: the 4:3 picture.
    fn picture_rgb(&self) -> Option<Vec<u8>> {
        Some(self.c.picture_rgb())
    }
}

impl SaveRam for Machine<'_> {
    fn save_dirty(&mut self) -> bool {
        self.c.save_dirty()
    }
    fn save_data(&self) -> Option<Vec<u8>> {
        self.c.save_data()
    }
    fn load_save(&mut self, data: &[u8]) {
        self.c.load_save(data);
    }
}

/// The slots of `rom`.
pub fn scan_slots(rom: &Path) -> crate::slots::SlotSet {
    NEO_SLOTS.scan(rom)
}

/// A cart's NGH number from its header (`NGH-0201`), else its set name in capitals.
pub fn code_of(cart: &durian_core::Cart) -> String {
    match cart.header() {
        Some(h) => format!("NGH-{:04X}", h.ngh),
        None => cart.name.to_ascii_uppercase(),
    }
}

/// The title and subtitle the library shows for `e`. A MAME-style set is named by its short set
/// name (`mslug.zip`), so a file name the library could only show as `mslug` gets the set
/// database's title instead, split by the library's own rules (`Metal Slug` · `Super
/// Vehicle-001`). Any other name is the library's.
pub fn display_name(e: &crate::library::LibraryEntry) -> (String, String) {
    let stem = e.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    if e.unreadable.is_none()
        && e.title == stem
        && e.subtitle.is_empty()
        && let Some(set) = durian_core::cart::set::SetDb::get().find(&stem)
        && let Some(d) = crate::library::names::from_file_name(&format!("{}.zip", set_title(&set.title)))
    {
        return (d.title, d.subtitle);
    }
    (e.title.clone(), e.subtitle.clone())
}

/// A set database title as a name: the first of its alternate titles (`Puzzle Bobble /
/// Bust-A-Move`), without the board-number tags (`(NGM-063 ~ NGH-063)`, `(Neo-Geo, NGM-083)`).
fn set_title(title: &str) -> String {
    let mut t = title.split(" / ").next().unwrap_or(title).to_string();
    while let Some(open) = t.rfind(" (") {
        let tag = &t[open + 2..];
        if tag.contains("NGM") || tag.contains("NGH") || tag.contains("Neo-Geo") {
            t.truncate(open);
        } else {
            break;
        }
    }
    t.trim().to_string()
}

/// `path` is a system ROM's own zip (`neogeo.zip`, `aes.zip`), not a game: the library leaves it
/// out (Durian needs no system ROM and never opens one).
pub fn is_system_rom_set(path: &Path) -> bool {
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) && matches!(stem.as_str(), "neogeo" | "aes")
}

/// The library's save id: every cart has the memory card and the backup RAM.
pub fn save_kind() -> String {
    "nvram".to_string()
}

/// Longer save name for the library details row.
pub fn save_name(save: &str) -> &'static str {
    match save {
        "nvram" => "memory card and backup RAM",
        _ => "no save",
    }
}

/// The system on a case's label.
pub fn system_tag() -> &'static str {
    "NEO"
}

/// Frames a title capture runs (15 s of game time: past the eye-catcher's place and into most
/// attract loops' title).
pub const CAPTURE_FRAMES: u32 = 900;

/// The library's view of the Neo Geo: MAME-style zip sets (a clone's parent zip beside it) and
/// `.neo` files; the set's title from the set database, the NGH number, slot pictures, and title
/// captures run headless. The system ROM's own zip is listed as unreadable (Durian needs none).
pub struct NeoGeoPlatform;

/// A 256x192 BGR555 picture as art.
pub fn art_from_frame(fb: &[u16]) -> Art {
    Art::new(PIC_W, PIC_H, crate::pixels::bgr555_frame_rgb(&fb[..PIC_W * PIC_H]))
}

impl Platform for NeoGeoPlatform {
    fn extensions(&self) -> &'static [&'static str] {
        &["zip", "neo"]
    }

    fn probe(&self, path: &Path) -> RomInfo {
        self.probe_system(path).0
    }

    /// The cart's header, tagged [`SYSTEM_NEOGEO`]; a file that does not load has no tag.
    fn probe_system(&self, path: &Path) -> (RomInfo, String) {
        let rom_len = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        match durian_test::open_cart(path) {
            Ok(cart) => {
                let header_title = if cart.title != cart.name { cart.title.clone() } else { String::new() };
                let info = RomInfo { rom_len, code: code_of(&cart), version: 0, save: save_kind(), header_title, unreadable: None };
                (info, SYSTEM_NEOGEO.to_string())
            }
            Err(e) => (RomInfo { rom_len, unreadable: Some(format!("{e:#}")), ..RomInfo::default() }, String::new()),
        }
    }

    fn slot_art(&self, rom: &Path) -> Option<Art> {
        NEO_SLOTS.scan(rom).latest().map(|m| art_from_frame(&m.frame_full[..]))
    }

    /// Run `rom` for [`CAPTURE_FRAMES`] and write the picture to `out` (temp file + rename).
    fn capture_title(&self, rom: &Path, out: &Path) -> Result<Art> {
        let mut c = Console::open(rom)?;
        for _ in 0..CAPTURE_FRAMES {
            c.ng.run_frame();
        }
        c.refresh_frame();
        let rgb = c.picture_rgb();
        if let Some(dir) = out.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        let tmp = out.with_extension("png.tmp");
        std::fs::write(&tmp, crate::slots::encode_png(PIC_W, PIC_H, &rgb)?).with_context(|| format!("writing {}", tmp.display()))?;
        std::fs::rename(&tmp, out).with_context(|| format!("renaming {}", tmp.display()))?;
        Ok(Art::new(PIC_W, PIC_H, rgb))
    }
}

/// The calendar for a host date and time (years outside 2000-2099 wrap into it, as the chip's
/// two-digit year does).
pub fn host_calendar(t: chrono::NaiveDateTime) -> durian_core::rtc::Calendar {
    use chrono::{Datelike, Timelike};
    let year = 2000 + (t.year().rem_euclid(100)) as u32;
    durian_core::rtc::Calendar::from_civil(year, t.month(), t.day(), t.hour(), t.minute(), t.second())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::library::capture::read_png;
    use crate::library::scan::scan_collect;
    use crate::saves::SaveManager;
    use crate::slots::slot_path;
    use std::fs;

    /// Durian's own `hello` (tests/roms, MIT): it boots through the HLE BIOS, prints on the fix
    /// layer and counts frames.
    pub const HELLO: &[u8] = include_bytes!("../../tests/roms/bin/hello.neo");

    pub fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("durian-frontend-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// `hello.neo` written as `<dir>/<name>`.
    pub fn hello_in(dir: &Path, name: &str) -> PathBuf {
        let p = dir.join(name);
        fs::write(&p, HELLO).unwrap();
        p
    }

    pub fn console() -> Console {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let dir = temp_dir(&format!("console-{}", N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        Console::open(&hello_in(&dir, "hello.neo")).unwrap()
    }

    #[test]
    fn hello_shows_its_text_after_a_while() {
        let mut c = console();
        for _ in 0..60 {
            c.run_frame();
        }
        let (f, w, h) = c.frame();
        assert_eq!((w, h), (304, 224));
        let cream = durian_core::video::color_rgb(0x3FED);
        assert!(f.contains(&cream), "the text in cream");
        assert_eq!(c.picture_0rgb().len(), PIC_W * PIC_H);
        assert_eq!(c.code(), "NGH-0999");
    }

    #[test]
    fn fit_4_3_averages_and_fills() {
        let src: Vec<u32> = (0..512 * 240).map(|i| if i % 2 == 0 { 0xFF0000 } else { 0x000000 }).collect();
        let out = fit_4_3(&src, 512, 240);
        assert_eq!(out.len(), 256 * 192);
        assert_eq!(out[0], 0x800000, "two dots, one red one black");
        let one = fit_4_3(&[0x123456], 1, 1);
        assert!(one.iter().all(|&p| p == 0x123456), "a single dot fills the picture");
        assert!(fit_4_3(&[], 0, 0).iter().all(|&p| p == 0));
    }

    #[test]
    fn saves_are_per_set_in_the_data_dir() {
        let saves = Path::new("D:/data/durian/saves");
        assert_eq!(save_path(saves, Path::new("E:/neogeo/mslug.zip")), saves.join("mslug.sav"));
        assert_eq!(save_path(saves, Path::new("E:/other/mslug.neo")), saves.join("mslug.sav"), "one set, one save");
        assert_eq!(game_key(Path::new("")), "game");
    }

    #[test]
    fn slot_format_is_durn_and_resume_is_slot_9() {
        assert_eq!(&NEO_SLOTS.magic, b"DURN");
        assert_eq!((NEO_SLOTS.frame_w, NEO_SLOTS.frame_h), (256, 192));
        assert!(RESUME_SLOT as usize > crate::slots::SLOTS, "outside the eight slots");
        let p = slot_path(Path::new("C:/Games/mslug.zip"), RESUME_SLOT);
        assert_eq!(p, PathBuf::from("C:/Games/mslug.s9.state"));
    }

    #[test]
    fn probes_good_and_broken_files() {
        let dir = temp_dir("probe");
        hello_in(&dir, "hello.neo");
        fs::write(dir.join("broken.neo"), [0u8; 16]).unwrap();
        fs::write(dir.join("junk.zip"), b"not a zip").unwrap();
        let got = scan_collect(std::slice::from_ref(&dir), &[], &NeoGeoPlatform);
        assert_eq!(got.len(), 3, "{got:?}");
        let good = got.iter().find(|e| e.path.ends_with("hello.neo")).unwrap();
        assert_eq!((good.code.as_str(), good.save.as_str()), ("NGH-0999", "nvram"));
        assert!(good.unreadable.is_none());
        for bad in ["broken.neo", "junk.zip"] {
            assert!(got.iter().find(|e| e.path.ends_with(bad)).unwrap().unreadable.is_some(), "{bad}");
        }
        assert_eq!(NeoGeoPlatform.probe_system(&dir.join("broken.neo")).1, "", "an unreadable file has no tag");
        let _ = fs::remove_dir_all(&dir);
    }

    /// The M3 gate for the save file: hello's first boot leaves its block in backup RAM, the
    /// save file is written, and the next session (a fresh console reading the file) boots
    /// straight into the game without USER command 0.
    #[test]
    fn the_save_file_round_trips_and_the_next_boot_reads_it() {
        let d = temp_dir("sav");
        let sav = d.join("hello.sav");
        let mut c = console();
        let mut mgr = SaveManager::new(sav.clone());
        assert!(!mgr.load(&mut Machine::new(&mut c)).unwrap(), "no save file yet");
        for _ in 0..30 {
            c.run_frame();
        }
        mgr.poll(&mut Machine::new(&mut c));
        assert!(mgr.is_pending(), "the boot wrote hello's block to backup RAM");
        assert!(mgr.flush(&mut Machine::new(&mut c)).unwrap());
        let on_disk = fs::read(&sav).unwrap();
        assert_eq!(on_disk.len(), durian_core::NVRAM_SIZE);
        assert!(!mgr.flush(&mut Machine::new(&mut c)).unwrap(), "nothing new to write");

        let mut fresh = console();
        assert!(SaveManager::new(sav.clone()).load(&mut Machine::new(&mut fresh)).unwrap());
        assert!(!fresh.save_dirty(), "loading does not dirty the save");
        fresh.ng.hle.trace = Some(Vec::new());
        for _ in 0..30 {
            fresh.run_frame();
        }
        let trace = fresh.ng.hle.trace.as_ref().unwrap();
        assert!(!trace.iter().any(|t| t.contains("SYSTEM_RETURN")), "the block was read: command 2 directly ({trace:?})");
        assert!(fresh.ng.guest_log().unwrap().contains("hello: 2/2 passed"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn slots_round_trip_a_real_machine_and_keep_the_card() {
        use crate::slots::SlotError;
        let rom = temp_dir("slots-rt").join("game.neo");
        let mut c = console();
        for _ in 0..40 {
            c.run_frame();
        }
        let frame = c.frame_count();
        let picture = c.picture();
        let meta = NEO_SLOTS.save(&Machine::new(&mut c), &rom, 2, 458).unwrap();
        assert_eq!((meta.slot, meta.frame, meta.play_secs), (2, frame, 458));
        assert!(meta.broken.is_none());
        assert_eq!(meta.frame_full, picture, "the picture is the 4:3 copy in BGR555");
        let pic = read_png(&rom.with_file_name("game.s2.png")).expect("slot picture");
        assert_eq!((pic.w, pic.h), (PIC_W, PIC_H));
        // a card save made after the state survives loading it
        c.ng.board.card[9] = 7;
        for _ in 0..5 {
            c.run_frame();
        }
        let m2 = NEO_SLOTS.load(&mut Machine::new(&mut c), &rom, 2).unwrap();
        assert_eq!((c.frame_count(), m2.frame), (frame, frame));
        assert_eq!(c.ng.board.card[9], 7, "the live card stays");
        // a state holds no picture: the load redraws it from the state's VRAM, which is the
        // frame's end (hello rewrites its counter's digits after the lines were drawn), so all but
        // those few dots match the saved picture
        let same = c.picture().iter().zip(&picture).filter(|(a, b)| a == b).count();
        assert!(same * 100 >= picture.len() * 99, "the state's picture, redrawn: {same} of {} dots", picture.len());
        // a future state version is listed, not loaded
        let mut bytes = NEO_SLOTS.encode(10, 0, 1, &vec![0u16; PIC_W * PIC_H], &c.save_state());
        bytes[32..36].copy_from_slice(&(STATE_VERSION + 1).to_le_bytes());
        fs::write(slot_path(&rom, 3), &bytes).unwrap();
        assert!(NEO_SLOTS.read_meta(&rom, 3).unwrap().broken.unwrap().contains("state format"));
        fs::write(slot_path(&rom, 4), b"nonsense").unwrap();
        assert!(matches!(NEO_SLOTS.load(&mut Machine::new(&mut c), &rom, 4), Err(SlotError::Corrupt(_))));
    }

    #[test]
    fn buttons_and_saves_survive_reset_and_load() {
        let mut c = console();
        c.set_buttons(crate::input::A);
        c.run_frame();
        let s = c.save_state();
        c.ng.set_input(0);
        c.load_state(&s).unwrap();
        assert_eq!(c.ng.board.input, crate::input::A as u32, "the buttons as the host holds them");
        c.ng.board.card[1] = 9;
        c.power_cycle(c.ng.settings);
        assert_eq!(c.frame_count(), 0, "a fresh boot");
        assert_eq!(c.ng.board.input, crate::input::A as u32);
        assert_eq!(c.ng.board.card[1], 9, "the card stays across a power cycle");
        assert!(c.save_dirty(), "and is still owed to its file");
    }

    #[test]
    fn the_host_clock_sets_the_calendar() {
        let t = chrono::NaiveDate::from_ymd_opt(2027, 3, 14).unwrap().and_hms_opt(15, 9, 26).unwrap();
        let c = host_calendar(t);
        assert_eq!((c.year, c.month, c.day, c.weekday, c.hour, c.minute, c.second), (0x27, 0x03, 0x14, 0, 0x15, 0x09, 0x26), "a Sunday");
    }

    #[test]
    fn the_mvs_aes_switch_is_a_power_cycle() {
        let mut c = console();
        assert!(c.mvs(), "MVS by default");
        for _ in 0..30 {
            c.run_frame();
        }
        let bram = c.ng.board.bram.clone();
        c.power_cycle(Settings { mvs: false, ..Default::default() });
        assert!(!c.mvs());
        assert_eq!(c.ng.board.bram, bram, "the backup RAM stays");
        for _ in 0..30 {
            c.run_frame();
        }
        assert_eq!(c.ng.board.read8(0x10FD82), 0, "BIOS_MVS_FLAG: AES");
        assert!(c.ng.guest_log().unwrap().contains("hello: 2/2 passed"));
    }

    #[test]
    fn audio_has_the_emulated_length() {
        let mut c = console();
        let mut out = Vec::new();
        for _ in 0..60 {
            c.run_frame();
            c.drain_audio(&mut out);
        }
        let want = 60.0 * crate::config::AUDIO_RATE as f64 / crate::config::fps();
        assert!((out.len() as f64 - want).abs() <= 2.0, "{} vs {want}", out.len());
    }

    #[test]
    fn sets_show_their_database_title() {
        assert_eq!(set_title("Puzzle Bobble / Bust-A-Move (Neo-Geo, NGM-083)"), "Puzzle Bobble");
        assert_eq!(set_title("Samurai Shodown II / Shin Samurai Spirits - Haohmaru Jigokuhen (NGM-063 ~ NGH-063)"), "Samurai Shodown II");
        assert_eq!(set_title("The King of Fighters '96 (NGM-214)"), "The King of Fighters '96");
        assert_eq!(set_title("Metal Slug - Super Vehicle-001"), "Metal Slug - Super Vehicle-001");
        assert_eq!(set_title("Some Game (Japan)"), "Some Game (Japan)", "a region stays");
        let e = |stem: &str, title: &str| crate::library::LibraryEntry {
            path: PathBuf::from(format!("E:/neogeo/{stem}.zip")),
            size: 1,
            mtime: 1,
            title: title.into(),
            subtitle: String::new(),
            code: String::new(),
            version: 0,
            save: save_kind(),
            rom_len: 1,
            unreadable: None,
        };
        assert_eq!(display_name(&e("mslug", "mslug")), ("Metal Slug".to_string(), "Super Vehicle-001".to_string()));
        assert_eq!(display_name(&e("pbobblen", "pbobblen")).0, "Puzzle Bobble");
        assert_eq!(display_name(&e("Metal Slug (World)", "Metal Slug")).0, "Metal Slug", "a named file keeps its name");
        assert_eq!(display_name(&e("homebrew", "homebrew")).0, "homebrew", "not a known set");
    }

    #[test]
    fn system_rom_zips_are_not_games() {
        assert!(is_system_rom_set(Path::new("E:/neogeo/neogeo.zip")));
        assert!(is_system_rom_set(Path::new("E:/neogeo/AES.ZIP")));
        assert!(!is_system_rom_set(Path::new("E:/neogeo/mslug.zip")));
        assert!(!is_system_rom_set(Path::new("E:/neogeo/neogeo.neo")), "a .neo is a cart");
    }

    #[test]
    fn colours() {
        assert_eq!(bgr555(0xFF0000), 0x001F);
        assert_eq!(bgr555(0x0000FF), 0x7C00);
        assert_eq!((save_name("nvram"), save_name("none")), ("memory card and backup RAM", "no save"));
    }

    #[test]
    fn title_capture_and_cover_are_named_by_the_stem() {
        let dir = temp_dir("capture");
        let rom = hello_in(&dir, "hello.neo");
        let captures = dir.join("cache").join("captures");
        let capture = captures.join("title.png");
        let art = NeoGeoPlatform.capture_title(&rom, &capture).expect("title capture");
        assert_eq!((art.w, art.h), (PIC_W, PIC_H));
        crate::library::capture::write_cover(&captures, &rom, &capture);
        assert!(crate::library::capture::cover_path(&captures, &rom).is_file(), "the cover");
        let _ = fs::remove_dir_all(&dir);
    }
}

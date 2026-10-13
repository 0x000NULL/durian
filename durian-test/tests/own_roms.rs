//! Durian's own test programs (tests/roms, built by scripts/build-test-roms.ps1 and committed in
//! tests/roms/bin): the build is current, and every program loads.

use sha2::{Digest, Sha256};
use std::path::Path;

/// bin/MANIFEST lists the sha256 of every source and output; a stale build fails here. Rebuild
/// with `pwsh -File scripts/build-test-roms.ps1` and commit tests/roms/bin.
#[test]
fn own_roms_are_current() {
    let root = durian_test::workspace();
    let manifest = std::fs::read_to_string(root.join("tests/roms/bin/MANIFEST")).expect("tests/roms/bin/MANIFEST");
    let mut listed = Vec::new();
    for line in manifest.lines() {
        let (hash, path) = line.split_once("  ").expect("sha256sum line");
        let data = std::fs::read(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
        let got = format!("{:x}", Sha256::digest(&data));
        assert_eq!(got, hash, "{path} changed since the test programs were built: rebuild tests/roms");
        listed.push(path.to_string());
    }
    // every source under tests/roms is in the manifest
    fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                if p.file_name().unwrap() != "bin" && p.file_name().unwrap() != "build" {
                    walk(&p, root, out);
                }
            } else {
                out.push(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut sources = Vec::new();
    walk(&root.join("tests/roms"), &root, &mut sources);
    for s in sources {
        assert!(listed.contains(&s), "{s} is not in tests/roms/bin/MANIFEST: rebuild tests/roms");
    }
}

#[test]
fn hello_loads() {
    let ng = durian_test::open(&durian_test::workspace().join("tests/roms/bin/hello.neo")).unwrap();
    let h = ng.board.cart.header().expect("header");
    assert_eq!(h.ngh, 0x0999);
    assert_eq!(h.p_size as usize, ng.board.cart.p.len());
    // the S ROM is Durian's font
    assert_eq!(&ng.board.cart.s[..4096], include_bytes!("../../durian-core/src/video/font.bin"));
}

/// hello's M1 (tests/roms/common/m1.s) through the sound board: it echoes commands with bit 7
/// set, answers $01 (prepare switch) with $01 from its RAM loop, and $03 resets it.
#[test]
fn hello_m1_answers_the_handshake() {
    use durian_core::sound::Sound;
    let ng = durian_test::open(&durian_test::workspace().join("tests/roms/bin/hello.neo")).unwrap();
    let m = &ng.board.cart.m;
    let mut s = Sound::new();
    let mut audio = Vec::new();
    s.run(2000, m, &[], &[], &mut audio);
    s.send_command(0x10);
    s.run(2000, m, &[], &[], &mut audio);
    assert_eq!(s.reply, 0x90);
    s.send_command(0x01);
    s.run(2000, m, &[], &[], &mut audio);
    assert_eq!(s.reply, 0x01);
    assert!(s.z80.pc >= 0xFFFD, "waits in RAM: pc {:04x}", s.z80.pc);
    s.send_command(0x03);
    s.run(2000, m, &[], &[], &mut audio);
    assert!(s.z80.pc < 0x100, "reset to the start: pc {:04x}", s.z80.pc);
    s.send_command(0x22);
    s.run(2000, m, &[], &[], &mut audio);
    assert_eq!(s.reply, 0xA2, "answers again after the reset");
}

/// lspc (tests/roms/lspc) passes its own checks: the VRAM ports, the raster counter, VBlank's line,
/// auto-animation and the timer IRQ. Its screen is a golden (tests/golden.toml).
#[test]
fn lspc_passes_its_checks() {
    let ng = durian_test::run(&durian_test::workspace().join("tests/roms/bin/lspc.neo"), 400).unwrap();
    let log = ng.guest_log().expect("lspc wrote its log");
    assert!(log.contains("lspc: 6/6 passed"), "{log}");
    assert!(!log.contains("FAIL"), "{log}");
    assert_eq!(ng.watchdog_resets, 0);
    // the dark-bit swatches (row 4, y 200): checkerboards of a colour with and without the dark
    // bit, which clears the shared LSB of the 6-bit DAC, so each half is 4 levels darker
    let colours = |x0: usize| {
        let mut c: Vec<u32> = (200..216).flat_map(|y| (x0..x0 + 16).map(move |x| (x, y))).map(|(x, y)| ng.frame[y * 320 + x]).collect();
        c.sort();
        c.dedup();
        c
    };
    assert_eq!(colours(100), [0x828282, 0x868686], "grey $0888 / $8888");
    assert_eq!(colours(124), [0xFB0000, 0xFF0404], "red $4F00 / $CF00");
}

/// rtc (tests/roms/rtc) passes its own checks on an MVS: READ_CALENDAR reads the fixed test date
/// and counts, SETUP_CALENDAR sets it across a year end, and the raw uPD4990A lines read the time,
/// set it, and show the time pulse.
#[test]
fn rtc_passes_its_checks() {
    let ng = durian_test::run(&durian_test::workspace().join("tests/roms/bin/rtc.neo"), 420).unwrap();
    let log = ng.guest_log().expect("rtc wrote its log");
    assert!(log.contains("rtc: 6/6 passed"), "{log}");
    assert_eq!(ng.watchdog_resets, 0);
}

/// timer (tests/roms/timer): the timer IRQ at its pixel (M7). A frame-start reload of 106
/// lines + 40 pixels interrupts in line $152; a repeat of 768 pixels, two lines apart. A model
/// that counts the timer a line at a time interrupts lines late.
#[test]
fn timer_interrupts_at_its_pixel() {
    let ng = durian_test::run(&durian_test::workspace().join("tests/roms/bin/timer.neo"), 120).unwrap();
    let log = ng.guest_log().expect("timer wrote its log");
    assert!(log.contains("timer: 152 154 156 158 15A 15C"), "{log}");
    assert!(log.contains("timer: 2/2 passed"), "{log}");
    assert_eq!(ng.watchdog_resets, 0);
}

/// raster (tests/roms/raster): the LSPC's pipeline (M7, wiki "Rendering logic"). A write early in
/// active line 100 moves a full-height bar from X 40 to X 120 and makes a second bar at X 200
/// visible. Line 100's sprites were drawn during line 99, so the move shows from line 101; line
/// 101 was parsed during line 99, so the new bar shows from line 102.
#[test]
fn sprites_follow_the_lspc_pipeline() {
    let ng = durian_test::run(&durian_test::workspace().join("tests/roms/bin/raster.neo"), 60).unwrap();
    let log = ng.guest_log().expect("raster wrote its log");
    assert!(log.contains("raster: write in line 174") && log.contains("raster: 1/1 passed"), "{log}");
    let frame = &ng.frame;
    let backdrop = frame[300];
    let lit = |x: usize, v: usize| frame[v * durian_core::SCREEN_W + x] != backdrop;
    let first = |x: usize| (0..durian_core::SCREEN_H).find(|&v| lit(x, v));
    assert!(lit(48, 0) && lit(48, 100) && !lit(48, 101), "the bar at X 40 until line 100");
    assert_eq!(first(128), Some(101), "the move shows from line 101");
    assert_eq!(first(208), Some(102), "the new bar shows from line 102");
    assert!(lit(128, 223) && lit(208, 223), "both to the bottom");
}

/// dips (tests/roms/dips): the soft DIPs its header describes, as the system ROM gives them. On
/// an MVS the defaults on the first boot, then values changed in the backup RAM (a settings
/// menu's edit) after a reboot from the save file; an out-of-range value reads as its default;
/// an AES always plays the defaults.
#[test]
fn dips_get_their_soft_dips() {
    use durian_core::bios::softdip::Kind;
    use durian_core::{NeoGeo, Settings};
    let path = durian_test::workspace().join("tests/roms/bin/dips.neo");
    let boot = |mvs: bool, nvram: Option<&[u8]>| {
        let mut ng = NeoGeo::with_settings(durian_test::open_cart(&path).unwrap(), Settings { mvs, ..Default::default() });
        if let Some(n) = nvram {
            ng.load_nvram(n);
            ng.reset();
        }
        for _ in 0..30 {
            ng.run_frame();
        }
        let log = ng.guest_log().expect("dips wrote its log");
        let line = log.lines().find(|l| l.starts_with("dips: ") && !l.contains("passed")).unwrap().to_string();
        (ng, line)
    };
    let (mut first, line) = boot(true, None);
    assert_eq!(line, "dips: 0130FFFF03FF02000001000000000000", "the defaults");
    let (table, values) = first.soft_dips().unwrap();
    let names: Vec<&str> = table.settings.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["TIMER", "COUNTER", "LIVES", "HOW TO PLAY", "NEXT PAGE", "DIFFICULTY"]);
    assert_eq!(table.settings[4].kind, Kind::NextPage);
    assert_eq!(table.settings[5].kind, Kind::Choice(vec!["EASY".into(), "NORMAL".into(), "HARD".into()]));

    // a settings edit: TIMER 2:45, LIVES "1", DIFFICULTY HARD
    let mut v = values;
    table.settings[0].put(&mut v, 0x0245);
    table.settings[2].put(&mut v, 0);
    table.settings[5].put(&mut v, 2);
    first.set_soft_dips(v);
    let (second, line) = boot(true, Some(&first.nvram()));
    assert_eq!(line, "dips: 0245FFFF03FF00000002000000000000", "the edited values after a reboot");

    // LIVES out of range in the backup RAM: its default
    let mut nvram = second.nvram();
    let at = durian_core::board::CARD_SIZE + durian_core::bios::softdip::BRAM_OFFSET + 6;
    nvram[at] = 9;
    let (_, line) = boot(true, Some(&nvram));
    assert_eq!(line, "dips: 0245FFFF03FF02000002000000000000", "an out-of-range value reads as the default");

    // an AES has no settings menu
    let (_, line) = boot(false, Some(&second.nvram()));
    assert_eq!(line, "dips: 0130FFFF03FF02000001000000000000", "the defaults on an AES");
}

/// cardui (tests/roms/cardui): the system ROM's memory card screens. The harness answers each
/// screen as a player would (`press` picks the buttons for the screen showing) and reads the
/// answers the program logs after CARD_ERROR.
fn cardui(mvs: bool, protect: bool, press: impl Fn(&durian_core::bios::ui::Task) -> &'static [&'static str]) -> (String, Vec<u8>) {
    use durian_core::{NeoGeo, Settings};
    let path = durian_test::workspace().join("tests/roms/bin/cardui.neo");
    let mut ng = NeoGeo::with_settings(durian_test::open_cart(&path).unwrap(), Settings { mvs, ..Default::default() });
    ng.board.card_write_protect = protect;
    let mut step = 0;
    for f in 0..1500u32 {
        let buttons = match &ng.hle.ui {
            // a press every 8 frames, held 4, once the screen has settled; one button of the list
            // at a time, in order
            Some(u) if u.frames >= 12 && f % 8 < 4 => {
                let list = press(&u.task);
                let name = list[step % list.len().max(1)];
                if f % 8 == 3 {
                    step += 1;
                }
                durian_core::input::bit(name).unwrap()
            }
            Some(_) => 0,
            None => {
                step = 0;
                0
            }
        };
        ng.set_input(buttons);
        ng.run_frame();
        if ng.guest_log().is_some_and(|l| l.contains("cardui: 1/1 passed")) {
            break;
        }
    }
    let log = ng.guest_log().unwrap_or_default();
    let answers = log.lines().filter_map(|l| l.strip_prefix("cardui ")).collect::<Vec<_>>().join(", ");
    assert_eq!(ng.watchdog_resets, 0);
    (answers, ng.board.card.clone())
}

#[test]
fn the_card_screens_answer_as_the_player_chooses() {
    use durian_core::bios::card;
    use durian_core::bios::ui::Task;
    // MVS: the message closes with A; the save formats silently; the full card's first save goes
    let (a, c) = cardui(true, false, |t| match t {
        Task::DeleteMenu { .. } => &["A"],
        _ => &["A"],
    });
    assert_eq!(a, "load: 81, save: 00, big: 00", "MVS, delete to make room");
    let saves: Vec<(u8, u16, u8)> = card::saves(&c).iter().map(|&e| card::entry_of(&c, e)).collect();
    assert_eq!(saves.iter().map(|s| (s.0, s.1)).collect::<Vec<_>>(), [(1, 0x0994)], "only the big save");
    // MVS: cancel the menu
    let (a, _) = cardui(true, false, |t| match t {
        Task::DeleteMenu { .. } => &["B"],
        _ => &["A"],
    });
    assert_eq!(a, "load: 81, save: 00, big: 84", "MVS, cancel");
    // AES: YES formats (LEFT moves the cursor from NO), then delete to make room
    let (a, _) = cardui(false, false, |t| match t {
        Task::FormatAsk { yes: false, .. } => &["LEFT"],
        _ => &["A"],
    });
    assert_eq!(a, "load: 81, save: 00, big: 00", "AES, format, delete");
    // AES: NO leaves the card unformatted, and the big save asks again
    let (a, c) = cardui(false, false, |_| &["A"]);
    assert_eq!(a, "load: 81, save: 81, big: 81", "AES, no format");
    assert!(c.iter().all(|&b| b == 0), "the card untouched");
    // write-protected: the messages time out without a press
    let (a, _) = cardui(true, true, |_| &["UP"]);
    assert_eq!(a, "load: 81, save: 85, big: 85", "write-protected");
}

/// howto (tests/roms/howto): HOW_TO_PLAY runs its command list as a system ROM screen and
/// returns when it ends (166 frames of waits), then the game's screen is back.
#[test]
fn how_to_play_runs_its_list_and_returns() {
    use durian_core::bios::ui::Task;
    let mut ng = durian_test::open(&durian_test::workspace().join("tests/roms/bin/howto.neo")).unwrap();
    let mut lit = std::collections::BTreeSet::new();
    for _ in 0..260 {
        ng.run_frame();
        if let Some(Task::HowToPlay(h)) = ng.hle.ui.as_ref().map(|u| &u.task) {
            lit.insert((h.joystick, h.buttons));
            assert!(ng.board.lspc.board_fix, "the system ROM's fix tiles");
        }
    }
    let log = ng.guest_log().expect("howto wrote its log");
    assert!(log.contains("howto: 1/1 passed"), "{log}");
    assert!(lit.contains(&(0xFF, 0)) && lit.contains(&(0, 1)) && lit.contains(&(0, 0x0F)), "the lights it went through: {lit:?}");
    assert!(ng.hle.ui.is_none() && !ng.board.lspc.board_fix, "the game's fix layer is back");
    assert_eq!(ng.watchdog_resets, 0);
}

/// The cabinet settings (free play, coinage, demo sound) reach the backup RAM and the DIPs at
/// every power-on and survive the boot (the coinage arithmetic: `bios::calls` tests; coins
/// through SYSTEM_IO: the mslug-mvs-coin golden).
#[test]
fn the_cab_settings_apply_at_power_on() {
    use durian_core::bios::calls::{Cab, Coinage};
    use durian_core::{NeoGeo, Settings};
    let path = durian_test::workspace().join("tests/roms/bin/hello.neo");
    let cab = Cab { free_play: false, coinage: [Coinage { coins: 2, credits: 1 }, Coinage { coins: 1, credits: 3 }], demo_sound: false };
    let mut ng = NeoGeo::with_settings(durian_test::open_cart(&path).unwrap(), Settings { cab, ..Default::default() });
    for _ in 0..30 {
        ng.run_frame();
    }
    assert_eq!(Cab::read(&ng.board), cab, "the boot keeps them");
    assert_eq!(ng.board.bram[0x46], 1, "SOUND_STOP for a silent demo");
    // a save file from before (blank backup RAM) loads, and the power-on puts them back
    ng.load_nvram(&vec![0; durian_core::NVRAM_SIZE]);
    ng.reset();
    for _ in 0..30 {
        ng.run_frame();
    }
    assert_eq!(Cab::read(&ng.board), cab);
    // free play, and back to the defaults
    let mut free = NeoGeo::with_settings(
        durian_test::open_cart(&path).unwrap(),
        Settings { cab: Cab { free_play: true, ..Cab::default() }, ..Default::default() },
    );
    free.run_frame();
    assert_eq!(free.board.dips & 0x40, 0, "hard DIP 7 down");
    assert_eq!(Cab::read(&free.board), Cab { free_play: true, ..Cab::default() });
}

//! A memory card save in a commercial game (`DURIAN_ROMS`, local only): Blazing Star saves its
//! 24-byte block (its title, then 4 bytes of its own) at the game over, onto a blank card that the
//! system ROM's CARD_ERROR formats. Its next boot, from the save file, searches, finds and loads
//! it, and does not save again. The M5 card debt; COMPAT "Memory card". On an AES the
//! system ROM asks before it formats; the harness answers YES.

use durian_core::bios::ui::Task;
use durian_core::{NeoGeo, Settings};
use durian_test::InputScript;

const SAVE_FRAME_BY: u32 = 5300;

struct Session {
    ng: NeoGeo,
    /// The card calls ("card command ..." trace lines), each with the bytes at BIOS_CARD_START.
    calls: Vec<(String, Vec<u8>)>,
}

fn session(mvs: bool, nvram: Option<&[u8]>, frames: u32) -> Session {
    let dir = durian_test::roms_dir().unwrap();
    let cart = durian_test::open_cart(&dir.join("blazstar.zip")).unwrap();
    let mut ng = NeoGeo::with_settings(cart, Settings { mvs, ..Default::default() });
    if let Some(n) = nvram {
        ng.load_nvram(n);
        ng.reset();
    }
    ng.hle.trace = Some(Vec::new());
    let script = InputScript::load(&durian_test::workspace().join("tests/inputs/blazstar-coin.toml")).unwrap();
    let mut calls = Vec::new();
    for f in 0..frames {
        // the script plays; a system ROM screen is answered as a player would: the AES format
        // question LEFT to YES, then A
        let buttons = match &ng.hle.ui {
            Some(u) if u.frames >= 12 && f % 8 < 4 => match u.task {
                Task::FormatAsk { yes: false, .. } => durian_core::input::LEFT,
                _ => durian_core::input::A,
            },
            Some(_) => 0,
            None => script.buttons(f).unwrap(),
        };
        ng.set_input(buttons);
        ng.run_frame();
        let lines: Vec<String> = ng.hle.trace.as_mut().unwrap().drain(..).filter(|l| l.contains("card command")).collect();
        for l in lines {
            let start = (ng.board.read16(0x10FDC8) as u32) << 16 | ng.board.read16(0x10FDCA) as u32;
            let bytes = (0..24).map(|i| ng.board.read8(start + i)).collect();
            calls.push((l.trim().to_string(), bytes));
        }
    }
    Session { ng, calls }
}

#[test]
fn blazing_star_saves_to_the_card_and_loads_it_after_a_reboot() {
    if durian_test::roms_dir().is_none() {
        eprintln!("DURIAN_ROMS unset: skipped");
        return;
    }
    for mvs in [true, false] {
        let first = session(mvs, None, SAVE_FRAME_BY);
        let save = first
            .calls
            .iter()
            .find(|(l, _)| l.starts_with("card command 3 NGH 0239"))
            .unwrap_or_else(|| panic!("mvs {mvs}: no save: {:?}", first.calls));
        assert_eq!(&save.1[..12], b"BLAZING STAR", "mvs {mvs}: the save block");
        let at = first.ng.board.card.windows(12).position(|w| w == b"BLAZING STAR").expect("the save is on the card");

        // the next boot, from the save file, with the block's last 4 bytes changed on the card: the
        // load must bring the card's bytes, not the game's own
        let mut nvram = first.ng.nvram();
        nvram[at + 20..at + 24].copy_from_slice(&[0x12, 0x34, 0x56, 0x78]);
        let second = session(mvs, Some(&nvram), 1500);
        let load = second
            .calls
            .iter()
            .find(|(l, _)| l.starts_with("card command 2 NGH 0239"))
            .unwrap_or_else(|| panic!("mvs {mvs}: no load: {:?}", second.calls));
        assert!(load.0.ends_with("-> 00"), "mvs {mvs}: {}", load.0);
        assert_eq!(&load.1[..12], b"BLAZING STAR");
        assert_eq!(&load.1[20..], &[0x12, 0x34, 0x56, 0x78], "mvs {mvs}: loaded from the card");
        assert!(!second.calls.iter().any(|(l, _)| l.starts_with("card command 3")), "mvs {mvs}: found its save, no new one");
    }
}

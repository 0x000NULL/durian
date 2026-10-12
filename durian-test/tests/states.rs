//! Save states and the save file (M3): a state reloads to the same frames, and the backup RAM and
//! memory card in a save file carry over into a fresh machine (a new session of the player).

use durian_core::{NVRAM_SIZE, NeoGeo, Settings};
use std::path::Path;

fn frames_after(ng: &mut NeoGeo, n: u32) -> Vec<u64> {
    (0..n)
        .map(|_| {
            ng.run_frame();
            durian_test::frame_hash(ng)
        })
        .collect()
}

fn round_trip(path: &Path, warm: u32) {
    let mut ng = durian_test::run(path, warm).unwrap();
    let state = ng.save_state();
    ng.drain_audio();
    let want = frames_after(&mut ng, 120);
    let audio_len = ng.drain_audio().len();
    // a fresh machine on the same cart, somewhere else entirely, loads the state
    let mut other = durian_test::run(path, 7).unwrap();
    other.load_state(&state).unwrap();
    other.drain_audio();
    let got = frames_after(&mut other, 120);
    assert_eq!(got, want, "{}: frames after the load", path.display());
    assert_eq!(other.drain_audio().len(), audio_len, "{}: audio after the load", path.display());
    assert_eq!(other.frames, ng.frames);
}

#[test]
fn a_state_reloads_to_the_same_frames() {
    round_trip(&durian_test::workspace().join("tests/roms/bin/lspc.neo"), 300);
}

#[test]
fn exit_titles_reload_to_the_same_frames() {
    let Some(dir) = durian_test::roms_dir() else {
        eprintln!("DURIAN_ROMS unset: skipped");
        return;
    };
    for set in ["mslug", "samsho2", "pbobblen"] {
        round_trip(&dir.join(format!("{set}.zip")), 500);
    }
}

#[test]
fn a_bad_state_is_refused() {
    let mut ng = durian_test::run(&durian_test::workspace().join("tests/roms/bin/hello.neo"), 5).unwrap();
    assert!(ng.load_state(b"not a state").is_err());
    let mut s = ng.save_state();
    s.truncate(s.len() / 2);
    assert!(ng.load_state(&s).is_err());
}

#[test]
fn a_load_keeps_the_memory_card() {
    let mut ng = durian_test::run(&durian_test::workspace().join("tests/roms/bin/hello.neo"), 5).unwrap();
    let state = ng.save_state();
    ng.board.card[0..4].copy_from_slice(b"SAVE");
    ng.load_state(&state).unwrap();
    assert_eq!(&ng.board.card[0..4], b"SAVE", "removable media is never rolled back");
}

/// The MVS backup RAM persists: hello's first boot runs USER command 0 and leaves its block in
/// backup RAM; a new machine given that save file boots straight into command 2.
#[test]
fn backup_ram_survives_a_new_session() {
    let path = durian_test::workspace().join("tests/roms/bin/hello.neo");
    let cart = || durian_test::open_cart(&path).unwrap();
    let mut first = NeoGeo::with_settings(cart(), Settings::default());
    for _ in 0..30 {
        first.run_frame();
    }
    let save = first.nvram();
    assert_eq!(save.len(), NVRAM_SIZE);

    let mut second = NeoGeo::with_settings(cart(), Settings::default());
    second.load_nvram(&save);
    second.reset();
    second.hle.trace = Some(Vec::new());
    for _ in 0..30 {
        second.run_frame();
    }
    let trace = second.hle.trace.as_ref().unwrap();
    assert!(!trace.iter().any(|t| t.contains("SYSTEM_RETURN")), "command 2 directly: {trace:?}");
    assert!(second.guest_log().unwrap().contains("hello: 2/2 passed"));

    // without the save file, the first boot again
    let mut fresh = NeoGeo::with_settings(cart(), Settings::default());
    fresh.hle.trace = Some(Vec::new());
    for _ in 0..30 {
        fresh.run_frame();
    }
    assert!(fresh.hle.trace.as_ref().unwrap().iter().any(|t| t.contains("SYSTEM_RETURN")));
}

#[test]
fn a_card_only_file_keeps_the_backup_ram() {
    let mut ng = durian_test::run(&durian_test::workspace().join("tests/roms/bin/hello.neo"), 30).unwrap();
    let bram = ng.board.bram.clone();
    ng.load_nvram(&[0x5A; 0x800]);
    assert!(ng.board.card.iter().all(|&b| b == 0x5A));
    assert_eq!(ng.board.bram, bram);
}

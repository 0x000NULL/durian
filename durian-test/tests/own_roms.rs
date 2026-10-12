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

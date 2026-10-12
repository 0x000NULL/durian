//! The M1 gate: Durian's own `hello` boots through the HLE BIOS (USER command 0, SYSTEM_RETURN,
//! command 2) into its main loop, with no BIOS file, and shows its text on the fix layer.

use durian_core::{NeoGeo, Settings};

fn hello(settings: Settings) -> NeoGeo {
    let cart = durian_test::open_cart(&durian_test::workspace().join("tests/roms/bin/hello.neo")).unwrap();
    let mut ng = NeoGeo::with_settings(cart, settings);
    ng.hle.trace = Some(Vec::new());
    for _ in 0..60 {
        ng.run_frame();
    }
    ng
}

/// The fix map's text on row `row` (tile numbers as ASCII), columns 0-39.
fn fix_row(ng: &NeoGeo, row: usize) -> String {
    (0..40).map(|col| (ng.board.lspc.vram[0x7000 + col * 32 + row] & 0xFF) as u8 as char).collect()
}

fn check(ng: &NeoGeo) {
    let log = ng.guest_log().expect("hello wrote its log");
    assert!(log.contains("hello: 2/2 passed"), "{log}");
    assert!(!log.contains("FAIL"), "{log}");
    assert_eq!(ng.hle.crashed, None);
    assert_eq!(ng.watchdog_resets, 0);
    assert!(ng.hle.missing.is_empty(), "{:X?}", ng.hle.missing);
    let trace = ng.hle.trace.as_ref().unwrap();
    assert_eq!(&trace[..2], &["C00402 BOOT", "C00444 SYSTEM_RETURN"], "{trace:?}");
    assert!(fix_row(ng, 27).contains("Hello from Durian"), "{}", fix_row(ng, 27));
    // the main loop runs: its VBlank counter (shown at column 34) passed 50
    let count = u32::from_str_radix(fix_row(ng, 27)[34..38].trim(), 16).unwrap();
    assert!((55..=60).contains(&count), "{count}");
    // the picture shows it: the title in the seed colour, the text in cream, on ink
    assert!(ng.frame.contains(&durian_core::video::color_rgb(0x3D32)));
    assert!(ng.frame.contains(&durian_core::video::color_rgb(0x3FED)));
}

#[test]
fn hello_boots_through_the_hle_bios_mvs() {
    let ng = hello(Settings::default());
    check(&ng);
    // MVS: the backup RAM now holds the game's block, so a reset skips command 0
    assert_eq!(&ng.board.bram[0x124..0x126], &[0x09, 0x99]);
}

#[test]
fn hello_boots_through_the_hle_bios_aes() {
    let mut ng = hello(Settings { mvs: false, country: 0, ..Default::default() });
    check(&ng);
    assert_eq!(ng.board.read8(0x10FD82), 0, "BIOS_MVS_FLAG: AES");
}

#[test]
fn mvs_reboot_skips_command_0() {
    let mut ng = hello(Settings::default());
    ng.reset();
    ng.hle.trace = Some(Vec::new());
    for _ in 0..5 {
        ng.run_frame();
    }
    let trace = ng.hle.trace.as_ref().unwrap();
    assert_eq!(&trace[..1], &["C00402 BOOT"]);
    assert!(!trace.iter().any(|t| t.contains("SYSTEM_RETURN")), "command 2 directly: {trace:?}");
    assert!(ng.guest_log().unwrap().contains("hello: 2/2 passed"));
}

//! The watchdog against the exit titles (`DURIAN_ROMS`, local only).
//!
//! KOF '96 and Blazing Star use the watchdog as a security check (wiki "Watchdog", "As a security
//! measure"). On an MVS's first boot their USER command 0 writes the backup RAM, then waits with
//! interrupts off (about 18 frames) for the watchdog to reset
//! the machine. So a first boot resets exactly once, and a boot from that backup RAM never does.
//!
//! A coin in KOF '96's demo makes its DEMO_END clear work RAM, palette queue included; its title
//! (command 3) rebuilds the queue before it enables interrupts. Entered with interrupts on, VBlank
//! ran the empty queue off the end of RAM and the watchdog reset the machine (COMPAT "SR on USER
//! calls").

use durian_core::NeoGeo;
use durian_test::InputScript;

/// A coin at frame 600, START at 700, then A every 20 frames: the coin-up path into play.
fn coin_up() -> InputScript {
    toml::from_str(
        r#"
        [[step]]
        at = 600
        buttons = ["COIN"]
        frames = 4
        [[step]]
        at = 700
        buttons = ["START"]
        frames = 4
        [[step]]
        at = 800
        buttons = ["A"]
        frames = 3
        every = 20
        until = 2000
        "#,
    )
    .unwrap()
}

/// Watchdog resets in `frames` frames of the coin-up script, from `nvram` if given.
fn resets(set: &str, nvram: Option<&[u8]>, frames: u32) -> (u32, Vec<u8>) {
    let dir = durian_test::roms_dir().unwrap();
    let mut ng: NeoGeo = durian_test::open(&dir.join(format!("{set}.zip"))).unwrap();
    if let Some(n) = nvram {
        ng.load_nvram(n);
        ng.reset();
    }
    durian_test::run_with_input(&mut ng, &coin_up(), frames, |_, _| {}).unwrap();
    (ng.watchdog_resets, ng.nvram())
}

#[test]
fn security_checks_reset_once_and_a_coin_up_never_does() {
    if durian_test::roms_dir().is_none() {
        eprintln!("DURIAN_ROMS unset: skipped");
        return;
    }
    for set in ["kof96", "blazstar"] {
        let (first, nvram) = resets(set, None, 2000);
        assert_eq!(first, 1, "{set}: the first boot's security reset, and no other");
        let (second, _) = resets(set, Some(&nvram), 2000);
        assert_eq!(second, 0, "{set}: no reset from an initialised backup RAM, coin-up included");
    }
}

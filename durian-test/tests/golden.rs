//! Screenshot goldens (tests/golden.toml): each program or set runs headless with its input script
//! (if any) and the picture's hash must match at every shot.
//! `DURIAN_GOLDEN_RECORD=1` writes each shot to target/golden/<program>-<name>.png and prints the
//! hashes for review; it never edits the file (pin by hand, after review of
//! the contact sheet). A shot with `hash = ""` is awaiting review: it is recorded, never compared,
//! and listed in the output so it cannot be mistaken for a passing golden.

use durian_core::{NeoGeo, Settings};
use durian_test::InputScript;
use std::path::Path;

#[derive(serde::Deserialize)]
struct Golden {
    #[serde(default)]
    program: Vec<Program>,
}

#[derive(serde::Deserialize)]
struct Program {
    name: String,
    /// Relative to DURIAN_ROMS, or to the repository with `in_repo = true` (the own .neo programs
    /// in tests/roms/bin).
    path: String,
    #[serde(default)]
    in_repo: bool,
    /// The AES (home) system instead of the MVS.
    #[serde(default)]
    aes: bool,
    input: Option<String>,
    frames: u32,
    shot: Vec<Shot>,
}

#[derive(serde::Deserialize)]
struct Shot {
    frame: u32,
    name: String,
    hash: String,
}

#[test]
fn golden_screenshots() {
    let root = durian_test::workspace();
    let golden: Golden = toml::from_str(&std::fs::read_to_string(root.join("tests/golden.toml")).unwrap()).unwrap();
    let roms = durian_test::roms_dir();
    if roms.is_none() {
        // commercial sets are local only (never in CI); DURIAN_TESTS_REQUIRED covers the suites
        eprintln!("DURIAN_ROMS unset: only the in-repo programs");
    }
    let record = std::env::var("DURIAN_GOLDEN_RECORD").as_deref() == Ok("1");
    let out = root.join("target/golden");
    if record {
        std::fs::create_dir_all(&out).unwrap();
    }
    let mut failures = Vec::new();
    let mut pending = Vec::new();
    let mut checked = 0;
    let mut expected = 0;
    for p in &golden.program {
        let base = match (p.in_repo, &roms) {
            (true, _) => root.clone(),
            (false, Some(r)) => r.clone(),
            (false, None) => continue,
        };
        expected += p.shot.len();
        let script = match &p.input {
            Some(i) => InputScript::load(&root.join("tests/inputs").join(i)).unwrap(),
            None => InputScript::default(),
        };
        let cart = durian_test::open_cart(&base.join(Path::new(&p.path))).unwrap_or_else(|e| panic!("{}: {e:#}", p.name));
        let mut ng = NeoGeo::with_settings(cart, Settings { mvs: !p.aes, ..Default::default() });
        durian_test::run_with_input(&mut ng, &script, p.frames, |f, ng| {
            for s in p.shot.iter().filter(|s| s.frame == f) {
                let got = format!("{:016x}", durian_test::frame_hash(ng));
                checked += 1;
                if record {
                    durian_test::write_png(ng, &out.join(format!("{}-{}.png", p.name, s.name))).unwrap();
                    println!("{} {} frame {}: {got}", p.name, s.name, s.frame);
                }
                if s.hash.is_empty() {
                    pending.push(format!("{} {} (frame {}): {got}", p.name, s.name, s.frame));
                } else if got != s.hash {
                    failures.push(format!("{} {} (frame {}): {got}, want {}", p.name, s.name, s.frame, s.hash));
                }
            }
        })
        .unwrap();
    }
    assert_eq!(checked, expected, "a shot's frame is past its program's frame count");
    println!("goldens: {checked} shots, {} failing, {} awaiting review", failures.len(), pending.len());
    for p in &pending {
        println!("  awaiting review: {p}");
    }
    assert!(failures.is_empty(), "golden mismatches:\n  {}", failures.join("\n  "));
}

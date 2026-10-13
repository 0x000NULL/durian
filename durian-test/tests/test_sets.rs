//! Durian's test sets (`durian_test::test_sets`, the release's durian-hello.zip and
//! durian-helloc.zip): the database knows them, they build byte for byte the same every time,
//! and they boot through the harness's zip path like hello.neo.

use durian_core::cart::set::SetDb;
use durian_test::test_sets::{assets, clone_p, hello_chips};
use sha2::{Digest, Sha256};

/// The assets' sha256s, pinned: a change here changes the release's files.
const PINNED: [(&str, &str); 4] = [
    ("durian-hello.neo", "b4ef927d7354417505f14e8162e786672eac899a47a4be7b5a3dd50a6caeaae3"),
    ("durian-hello.zip", "b08d542ab6b86c0206f3a548e03776fbc8941644e21d0265f8a845387c85c754"),
    ("durian-helloc.zip", "0becebbad1689fa850f145641734eece620fab70956b5bd63f7528718281d2fd"),
    ("durian-hello.NOTICE.txt", "847bfcfc884944b80aa3135acef425ff51a8a8cbd57fb560a65d5a6722a0ffe9"),
];

#[test]
fn the_database_knows_both_sets() {
    let db = SetDb::get();
    let crc = crc32;
    let parent: Vec<u32> = hello_chips().iter().map(|(_, b)| crc(b)).collect();
    let clone = crc(&clone_p().1);
    assert_eq!(db.identify("whatever", &parent).map(|s| s.name.as_str()), Some("durianhello"));
    let mut all = parent.clone();
    all.push(clone);
    assert_eq!(db.identify("durianhelloc", &all).map(|s| s.name.as_str()), Some("durianhelloc"));
    let c = db.find("durianhelloc").unwrap();
    assert_eq!(c.parent.as_deref(), Some("durianhello"));
    assert_eq!(c.title, "Durian Hello (clone)");
}

#[test]
fn the_assets_are_pinned_and_deterministic() {
    let a = assets();
    let b = assets();
    for ((name, bytes), (_, again)) in a.iter().zip(&b) {
        assert_eq!(bytes, again, "{name} builds the same every time");
        let got = format!("{:x}", Sha256::digest(bytes));
        println!("{name}: {got}");
        let want = PINNED.iter().find(|(n, _)| n == name).expect("pinned").1;
        if !want.is_empty() {
            assert_eq!(got, want, "{name} changed: the release's file changes with it");
        }
    }
}

/// The parent boots to hello's picture; the clone, with the parent beside it under any name,
/// to its own; a clone without its parent says so.
#[test]
fn they_boot_through_the_zip_path() {
    let dir = std::env::temp_dir().join(format!("durian-test-sets-{}", std::process::id()));
    // start empty: a stale zip beside the clone would hide a missing parent
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, bytes) in assets() {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    let frame = |name: &str| {
        let ng = durian_test::run(&dir.join(name), 60).unwrap();
        durian_test::frame_hash(&ng)
    };
    let neo = frame("durian-hello.neo");
    assert_eq!(frame("durian-hello.zip"), neo, "the set is hello");
    // the clone finds its parent by CRC under the release's names, and under the set names
    let clone = frame("durian-helloc.zip");
    assert_ne!(clone, neo, "the clone's own greeting");
    std::fs::rename(dir.join("durian-hello.zip"), dir.join("durianhello.zip")).unwrap();
    std::fs::rename(dir.join("durian-helloc.zip"), dir.join("durianhelloc.zip")).unwrap();
    assert_eq!(frame("durianhelloc.zip"), clone);
    // without its parent
    std::fs::remove_file(dir.join("durianhello.zip")).unwrap();
    let err = durian_test::open_cart(&dir.join("durianhelloc.zip")).unwrap_err().to_string();
    assert!(err.contains("clone of durianhello") && err.contains("durianhello.zip"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

fn crc32(b: &[u8]) -> u32 {
    let mut c = !0u32;
    for &x in b {
        c ^= x as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}

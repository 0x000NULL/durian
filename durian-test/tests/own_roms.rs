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
    let h = ng.cart.header().expect("header");
    assert_eq!(h.ngh, 0x0999);
    assert_eq!(h.p_size as usize, ng.cart.p.len());
    // the S ROM is Durian's font
    assert_eq!(&ng.cart.s[..4096], include_bytes!("../../durian-core/src/video/font.bin"));
}

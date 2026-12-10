//! Durian's own test sets as zips (MIT, from `tests/roms/bin/hello.neo`): the release assets
//! `durian-hello.zip` (set `durianhello`) and `durian-helloc.zip` (set `durianhelloc`, a clone of
//! it holding only its own P ROM, whose greeting reads "Hello from clone!"). Their entries are in
//! `scripts/setdb-durian.txt`. Built deterministically (member order, a fixed timestamp, deflate)
//! so the release's sha256s stay put; `tests/test_sets.rs` pins them. docs/ffi-v1.4.md.

use durian_core::cart::neo;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, System, ZipWriter};

const HELLO: &[u8] = include_bytes!("../../tests/roms/bin/hello.neo");

/// Where hello's greeting starts in its P ROM (68000 order), and what the clone reads there.
const GREETING: &[u8] = b"Hello from Durian";
const CLONE_GREETING: &[u8] = b"Hello from clone!";

/// A chip dump: its name in the set and its bytes.
pub type Chip = (&'static str, Vec<u8>);

fn word_swap(b: &[u8]) -> Vec<u8> {
    b.chunks(2).flat_map(|w| [w[1], w[0]]).collect()
}

/// The parent's chips, as a set's dumps: P word-swapped, S, M, C as its two byte lanes.
pub fn hello_chips() -> Vec<Chip> {
    let (cart, _) = neo::parse(HELLO, "hello.neo").expect("hello.neo");
    let c1: Vec<u8> = cart.c.iter().step_by(2).copied().collect();
    let c2: Vec<u8> = cart.c.iter().skip(1).step_by(2).copied().collect();
    vec![("dh-p1.p1", word_swap(&cart.p)), ("dh-s1.s1", cart.s.clone()), ("dh-m1.m1", cart.m.clone()), ("dh-c1.c1", c1), ("dh-c2.c2", c2)]
}

/// The clone's own chip: hello's P with the greeting changed (the same length).
pub fn clone_p() -> Chip {
    let (cart, _) = neo::parse(HELLO, "hello.neo").expect("hello.neo");
    let mut p = cart.p.clone();
    let at = p.windows(GREETING.len()).position(|w| w == GREETING).expect("hello's greeting");
    p[at..at + GREETING.len()].copy_from_slice(CLONE_GREETING);
    ("dhc-p1.p1", word_swap(&p))
}

/// A zip of `chips`, in order, deflated or stored, every member dated 1980-01-01 and marked as
/// made on Unix, so the bytes do not depend on the host.
pub fn zip_of(chips: &[Chip], method: CompressionMethod) -> Vec<u8> {
    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(method).last_modified_time(DateTime::default()).system(System::Unix);
    for (name, data) in chips {
        z.start_file(*name, opts).expect("zip member");
        z.write_all(data).expect("zip write");
    }
    z.finish().expect("zip finish").into_inner()
}

/// The release assets: (file name, bytes).
pub fn assets() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("durian-hello.neo", HELLO.to_vec()),
        ("durian-hello.zip", zip_of(&hello_chips(), CompressionMethod::Deflated)),
        ("durian-helloc.zip", zip_of(&[clone_p()], CompressionMethod::Deflated)),
        ("durian-hello.NOTICE.txt", NOTICE.as_bytes().to_vec()),
    ]
}

pub const NOTICE: &str = "Durian's test sets (MIT License, Copyright (c) 2026 Ethan Aldrich)

durian-hello.neo   Durian's own test program `hello` (tests/roms/hello), as a .neo.
durian-hello.zip   The same chips as a MAME-style set, `durianhello` (Durian's own: not a MAME
                   set). Through fb_durian_create_files it boots to the same picture.
durian-helloc.zip  A clone of it, `durianhelloc`, holding only its own P ROM; it needs
                   durian-hello.zip as its parent. Its greeting reads \"Hello from clone!\".

They exist so the Fruit Basket apps' CIs can test loading a set and finding a clone's parent
(CORE-ABI v1.4, docs/ffi-v1.4.md in the durian repository). No BIOS file is involved: Durian
has an HLE BIOS only.
";

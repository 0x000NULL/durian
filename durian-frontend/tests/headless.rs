//! The headless runner end to end: `durian --headless --frames N --dump out.png hello.neo` exits
//! 0, prints a 16-digit frame hash and writes the visible picture; `--aes` runs the home system;
//! `--bench` prints its one line; a broken file exits 2.

use std::process::Command;

const HELLO: &[u8] = include_bytes!("../../tests/roms/bin/hello.neo");

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("durian-{tag}-{}", std::process::id()));
    // start empty: a pid can come back on CI with an earlier run's files still there
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn hash(out: &std::process::Output) -> String {
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8(out.stdout.clone()).unwrap();
    assert_eq!(stdout.trim().len(), 16, "frame hash line: {stdout:?}");
    stdout.trim().to_string()
}

#[test]
fn headless_dumps_the_picture() {
    let dir = scratch("headless");
    let rom = dir.join("hello.neo");
    std::fs::write(&rom, HELLO).unwrap();
    let png = dir.join("out.png");
    let out =
        Command::new(env!("CARGO_BIN_EXE_durian")).args(["--headless", "--frames", "30", "--dump"]).arg(&png).arg(&rom).output().unwrap();
    let mvs = hash(&out);
    let dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&png).unwrap()));
    let info = dec.read_info().unwrap();
    assert_eq!((info.info().width, info.info().height), (320, 224), "durian-test's picture: the whole LSPC frame");
    // the same frame as an AES: hello's screen is the same, the boot path is the AES's
    let out = Command::new(env!("CARGO_BIN_EXE_durian")).args(["--headless", "--frames", "30", "--aes"]).arg(&rom).output().unwrap();
    assert_eq!(hash(&out).len(), mvs.len());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn bench_prints_one_line() {
    let dir = scratch("bench");
    let rom = dir.join("hello.neo");
    std::fs::write(&rom, HELLO).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_durian")).args(["--bench", "90", "--no-audio"]).arg(&rom).output().unwrap();
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let line = String::from_utf8(out.stdout).unwrap();
    assert!(line.starts_with("bench \"hello\" frames=90 fps=") && line.contains(" p99=") && line.contains(" hash="), "{line}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn bad_file_exits_2() {
    let dir = scratch("badrom");
    let bad = dir.join("short.neo");
    std::fs::write(&bad, [0u8; 16]).unwrap();
    let st = Command::new(env!("CARGO_BIN_EXE_durian")).arg("--headless").arg(&bad).status().unwrap();
    assert_eq!(st.code(), Some(2));
    std::fs::remove_dir_all(&dir).ok();
}

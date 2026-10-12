//! CORE-ABI v1.3 for `fb_durian_*` (fruit-basket-ios docs/CORE-ABI.md, "Tests each FFI crate
//! ships", and docs/ffi-v1.4-draft.md here), with Durian's own MIT test programs: no commercial
//! carts.

use durian_core::input;
use durian_ffi::*;
use std::ptr::{null, null_mut};

const HELLO: &[u8] = include_bytes!("../../tests/roms/bin/hello.neo");
const RTC: &[u8] = include_bytes!("../../tests/roms/bin/rtc.neo");
const SAVE: usize = durian_core::NVRAM_SIZE;

/// The framebuffer FNV-1a 64 of hello.neo after 60 frames with no input (the apps' golden),
/// approved 2026-10-12 (M6).
const HELLO_GOLDEN: Option<u64> = Some(0xfef1_1178_55f6_38ce);

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

fn create(rom: &[u8]) -> *mut FbCore {
    let mut st = FbStatus::ErrPanic;
    let c = unsafe { fb_durian_create(rom.as_ptr(), rom.len(), null(), 0, &mut st) };
    assert_eq!(st, FbStatus::Ok);
    assert!(!c.is_null());
    c
}

fn frame(c: *mut FbCore) -> Vec<u8> {
    let (mut w, mut h) = (0, 0);
    unsafe { fb_durian_frame_size(c, &mut w, &mut h) };
    let p = unsafe { fb_durian_framebuffer(c) };
    unsafe { std::slice::from_raw_parts(p, (w * h * 4) as usize) }.to_vec()
}

fn run(c: *mut FbCore, n: u32) {
    for _ in 0..n {
        assert_eq!(unsafe { fb_durian_run_frame(c) }, FbStatus::Ok);
    }
}

fn save(c: *mut FbCore) -> Vec<u8> {
    let (mut p, mut n) = (null_mut(), 0);
    assert_eq!(unsafe { fb_durian_state_save(c, &mut p, &mut n) }, FbStatus::Ok);
    let v = unsafe { std::slice::from_raw_parts(p, n) }.to_vec();
    unsafe { fb_durian_buffer_free(p, n) };
    v
}

fn sram(c: *mut FbCore) -> Vec<u8> {
    let mut out = vec![0u8; SAVE];
    assert_eq!(unsafe { fb_durian_sram_read(c, out.as_mut_ptr(), out.len()) }, SAVE);
    out
}

#[test]
fn versions() {
    assert_eq!(fb_durian_abi_version(), 1);
    assert_eq!(fb_durian_abi_minor(), 3);
}

#[test]
fn null_safety() {
    let n = null_mut::<FbCore>();
    unsafe {
        assert_eq!(fb_durian_info(n), FbInfo::default());
        assert_eq!(fb_durian_display(n), FbDisplay::default());
        let (mut w, mut h) = (9, 9);
        fb_durian_frame_size(n, &mut w, &mut h);
        assert_eq!((w, h), (0, 0));
        assert_eq!(fb_durian_reset(n), FbStatus::ErrArg);
        assert_eq!(fb_durian_run_frame(n), FbStatus::ErrArg);
        assert!(fb_durian_framebuffer(n).is_null());
        let mut buf = [0i16; 8];
        assert_eq!(fb_durian_audio_read(n, buf.as_mut_ptr(), 4), 0);
        fb_durian_set_input(n, 0, 0xFFF);
        assert_eq!(fb_durian_sram_size(n), 0);
        assert_eq!(fb_durian_sram_read(n, buf.as_mut_ptr().cast(), 8), 0);
        assert_eq!(fb_durian_sram_write(n, [0u8; 4].as_ptr(), 4), FbStatus::ErrArg);
        assert!(!fb_durian_sram_dirty(n));
        let (mut p, mut l) = (null_mut(), 0);
        assert_eq!(fb_durian_state_save(n, &mut p, &mut l), FbStatus::ErrArg);
        assert_eq!(fb_durian_state_load(n, [0u8; 4].as_ptr(), 4), FbStatus::ErrArg);
        fb_durian_buffer_free(null_mut(), 0);
        fb_durian_destroy(n);
        assert!(fb_durian_create(null(), 0, null(), 0, null_mut()).is_null());
    }
}

#[test]
fn garbage_is_refused() {
    let mut st = FbStatus::Ok;
    let junk = vec![0u8; 4096];
    assert!(unsafe { fb_durian_create(junk.as_ptr(), junk.len(), null(), 0, &mut st) }.is_null());
    assert_eq!(st, FbStatus::ErrRom);
    // a .neo whose sizes do not add up
    let mut short = HELLO.to_vec();
    short.truncate(HELLO.len() - 1);
    assert!(unsafe { fb_durian_create(short.as_ptr(), short.len(), null(), 0, &mut st) }.is_null());
    assert_eq!(st, FbStatus::ErrRom);
    let c = create(HELLO);
    run(c, 3);
    let before = frame(c);
    assert_eq!(unsafe { fb_durian_state_load(c, junk.as_ptr(), junk.len()) }, FbStatus::ErrState);
    // another cart's state
    let other = create(RTC);
    let s = save(other);
    assert_eq!(unsafe { fb_durian_state_load(c, s.as_ptr(), s.len()) }, FbStatus::ErrState);
    // another version's, and a damaged one
    let mut mine = save(c);
    mine[4] ^= 1;
    assert_eq!(unsafe { fb_durian_state_load(c, mine.as_ptr(), mine.len()) }, FbStatus::ErrState);
    mine[4] ^= 1;
    mine.truncate(mine.len() / 2);
    assert_eq!(unsafe { fb_durian_state_load(c, mine.as_ptr(), mine.len()) }, FbStatus::ErrState);
    run(c, 0);
    assert_eq!(frame(c), before, "a refused state changes nothing");
    unsafe {
        fb_durian_destroy(other);
        fb_durian_destroy(c);
    }
}

#[test]
fn info_display_and_frame() {
    let c = create(HELLO);
    let info = unsafe { fb_durian_info(c) };
    assert_eq!(info, FbInfo { width: 304, height: 224, fps_num: 15_625, fps_den: 264, sample_rate: 48_000, ports: 2 });
    let d = unsafe { fb_durian_display(c) };
    assert_eq!((d.base_width, d.base_height, d.max_width, d.max_height, d.tv_par_num, d.tv_par_den), (304, 224, 304, 224, 56, 57));
    assert_eq!(d.flags, FB_DISPLAY_ASPECT_4_3, "fixed size, 4:3");
    run(c, 120);
    let f = frame(c);
    assert_eq!(f.len(), 304 * 224 * 4);
    assert!(f.chunks(4).all(|p| p[3] == 255), "A = 255");
    let first = &f[..4];
    assert!(f.chunks(4).any(|p| p != first), "not one colour once hello has drawn");
    // the crop: the frame's first column is the LSPC's ninth
    let ng = machine(unsafe { &*c });
    let p = ng.frame[8];
    assert_eq!(&f[..4], &[(p >> 16) as u8, (p >> 8) as u8, p as u8, 255]);
    let ptr = unsafe { fb_durian_framebuffer(c) };
    run(c, 1);
    assert_eq!(unsafe { fb_durian_framebuffer(c) }, ptr, "the pointer stays");
    unsafe { fb_durian_destroy(c) };
}

#[test]
fn audio_is_48_khz() {
    let c = create(HELLO);
    run(c, 60);
    let mut buf = vec![0i16; 2 * 60_000];
    while unsafe { fb_durian_audio_read(c, buf.as_mut_ptr(), 4096) } > 0 {}
    // the ring holds 200 ms at most, so read as it plays
    let mut total = 0;
    for _ in 0..120 {
        run(c, 1);
        total += unsafe { fb_durian_audio_read(c, buf.as_mut_ptr(), 60_000) };
    }
    let seconds = 120.0 * 264.0 / 15_625.0;
    let rate = total as f64 / seconds;
    assert!((rate - 48_000.0).abs() < 48_000.0 * 0.02, "{rate} frames a second");
    unsafe { fb_durian_destroy(c) };
}

#[test]
fn state_round_trip() {
    let c = create(HELLO);
    run(c, 60);
    let s = save(c);
    assert_eq!(&s[..4], b"DURN");
    assert_eq!(u32::from_le_bytes(s[4..8].try_into().unwrap()), durian_core::STATE_VERSION);
    println!("state: {} bytes", s.len());
    run(c, 60);
    let want = fnv1a(&frame(c));
    assert_eq!(unsafe { fb_durian_state_load(c, s.as_ptr(), s.len()) }, FbStatus::Ok);
    run(c, 60);
    assert_eq!(fnv1a(&frame(c)), want);
    unsafe { fb_durian_destroy(c) };
}

#[test]
fn buttons_by_position_survive_reset_and_load() {
    // A east = B, B south = A, Select, Start, L = COIN, X north = D, Y west = C, L3 = SERVICE
    assert_eq!(neo_buttons(1), input::B);
    assert_eq!(neo_buttons(2), input::A);
    assert_eq!(neo_buttons(4 | 8), input::SELECT | input::START);
    assert_eq!(neo_buttons(0xF0), input::RIGHT | input::LEFT | input::UP | input::DOWN);
    assert_eq!(neo_buttons(1 << 9 | 1 << 10 | 1 << 11 | 1 << 14), input::COIN | input::D | input::C | input::SERVICE);
    assert_eq!(neo_buttons(1 << 8 | 1 << 12 | 1 << 13 | 1 << 15 | 1 << 16), 0, "R, L2, R2, R3 and Analog do nothing");
    let c = create(HELLO);
    unsafe {
        fb_durian_set_input(c, 0, 1 << 3); // Start
        fb_durian_set_input(c, 1, 1 << 9); // L: player 2's coin
        fb_durian_set_input(c, 2, 0xFFFF); // no third port
    }
    let want = input::START | input::COIN << input::P2_SHIFT;
    let held = move || machine(unsafe { &*c }).board.input;
    assert_eq!(held(), want);
    let s = save(c);
    machine_mut(unsafe { &mut *c }).set_input(0);
    assert_eq!(unsafe { fb_durian_state_load(c, s.as_ptr(), s.len()) }, FbStatus::Ok);
    assert_eq!(held(), want);
    machine_mut(unsafe { &mut *c }).set_input(0);
    assert_eq!(unsafe { fb_durian_reset(c) }, FbStatus::Ok);
    assert_eq!(held(), want);
    unsafe { fb_durian_destroy(c) };
}

#[test]
fn the_save() {
    let c = create(HELLO);
    assert_eq!(unsafe { fb_durian_sram_size(c) }, SAVE, "the card then the backup RAM");
    assert_eq!(unsafe { fb_durian_sram_write(c, [0u8; 100].as_ptr(), 100) }, FbStatus::ErrSave, "only its size");
    // a save from elsewhere: a card byte and a backup RAM byte
    let mut img = sram(c);
    img[0] = 0x5A;
    img[durian_core::board::CARD_SIZE + 0x8000] = 0x77;
    assert_eq!(unsafe { fb_durian_sram_write(c, img.as_ptr(), img.len()) }, FbStatus::Ok);
    assert!(!unsafe { fb_durian_sram_dirty(c) });
    run(c, 30);
    // hello's boot writes nothing new to it once the block exists
    let after_boot = sram(c);
    assert_eq!((after_boot[0], after_boot[durian_core::board::CARD_SIZE + 0x8000]), (0x5A, 0x77));
    run(c, 2);
    assert!(!unsafe { fb_durian_sram_dirty(c) }, "nothing written since the read");
    // a game's write (hello does not save: write as it would)
    machine_mut(unsafe { &mut *c }).board.card[1] = 0x33;
    run(c, 1);
    assert!(unsafe { fb_durian_sram_dirty(c) });
    assert_eq!(sram(c)[..2], [0x5A, 0x33]);
    assert!(!unsafe { fb_durian_sram_dirty(c) }, "read clears it");
    // a state load keeps the card; a reset keeps the save
    let s = save(c);
    machine_mut(unsafe { &mut *c }).board.card[2] = 0x44;
    assert_eq!(unsafe { fb_durian_state_load(c, s.as_ptr(), s.len()) }, FbStatus::Ok);
    assert_eq!(unsafe { fb_durian_reset(c) }, FbStatus::Ok);
    let out = sram(c);
    assert_eq!(&out[..3], &[0x5A, 0x33, 0x44]);
    assert_eq!(out[durian_core::board::CARD_SIZE + 0x8000], 0x77);
    unsafe { fb_durian_destroy(c) };
}

/// The golden the apps pin: hello.neo after 60 frames, no input, FNV-1a 64 over the frame. Until
/// it is pinned, two cores must agree on it. `DURIAN_FFI_PNG=<path>` writes the frame for review.
#[test]
fn hello_golden() {
    let hash = || {
        let c = create(HELLO);
        run(c, 60);
        let f = frame(c);
        unsafe { fb_durian_destroy(c) };
        f
    };
    let f = hash();
    let h = fnv1a(&f);
    println!("hello.neo after 60 frames: FNV-1a 64 {h:016x}");
    assert_eq!(fnv1a(&hash()), h, "deterministic");
    if let Ok(p) = std::env::var("DURIAN_FFI_PNG") {
        let file = std::io::BufWriter::new(std::fs::File::create(p).unwrap());
        let mut enc = png::Encoder::new(file, 304, 224);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&f).unwrap();
    }
    if let Some(want) = HELLO_GOLDEN {
        assert_eq!(h, want);
    }
}

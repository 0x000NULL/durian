//! Durian's C ABI for the Fruit Basket mobile apps: `fb_durian_*`, as specified by fruit-basket-ios
//! `docs/CORE-ABI.md`: all of v1.0 and v1.1, plus v1.3's 4:3 display flag. Nothing of v1.2 (one
//! screen, no touch, no lid). The v1.4 calls Durian needs (zip sets through `FbFile`, the
//! machine, the calendar, the cabinet) are drafted in `docs/ffi-v1.4-draft.md` and arrive when
//! the apps agree it; until then `fb_durian_abi_minor()` reports 3. This crate is an rlib; each
//! app's one native library links it. Never add frontend dependencies here: it must build for
//! aarch64-apple-ios(-sim) and aarch64-linux-android.
//!
//! Every function accepts a NULL core and returns an error or zero. No panic crosses the
//! boundary: each body runs under `catch_unwind`, and a panic poisons the core, so every later
//! call returns `FB_ERR_PANIC` or zero until `fb_durian_destroy`.
//!
//! The frame is the middle 304 of the LSPC's 320 columns, 224 lines, converted once per frame
//! into a fixed RGBA buffer; the picture is 4:3. Buttons are host inputs: the core keeps the
//! last masks the app set and re-applies them after a reset and a state load.
//!
//! Sound: the YM2610 mix at 44.1 kHz, resampled here to 48 kHz (linear, 160/147), paced by
//! emulated cycles.
//!
//! The save (`sram_*`) is the desktop's save file: the memory card, then the backup RAM
//! (`durian_core::NVRAM_SIZE` bytes). A state never restores the memory card.
//!
//! # Safety
//!
//! The functions are `unsafe` because they take raw pointers. Every pointer must be NULL or valid
//! for the documented length for the duration of the call; a core must come from
//! `fb_durian_create`, not yet destroyed, and be used from one thread at a time. A state buffer
//! goes back through `fb_durian_buffer_free` with the length it was returned with.

#![allow(clippy::missing_safety_doc)] // the shared contract above covers every function

use std::cell::Cell;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};

use durian_core::{NVRAM_SIZE, NeoGeo, SCREEN_H, SCREEN_W, Settings, VISIBLE_W, input};

pub const ABI_VERSION: u32 = 1;
/// The minor CORE-ABI version implemented: v1.3 (the 4:3 flag) until v1.4 is agreed.
pub const ABI_MINOR: u32 = 3;
/// The core's version string, for the apps' about screens.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// What `fb_durian_audio_read` produces.
pub const SAMPLE_RATE: u32 = 48_000;
/// The rate the core mixes at.
const CORE_RATE: u32 = 44_100;
/// The audio ring keeps at most this many stereo frames (200 ms); older ones are dropped.
pub const AUDIO_CAP: usize = SAMPLE_RATE as usize / 5;
/// The picture: the visible 304 of 320 columns, 224 lines.
pub const WIDTH: u32 = VISIBLE_W as u32;
pub const HEIGHT: u32 = SCREEN_H as u32;
const FRAME_BYTES: usize = (WIDTH * HEIGHT * 4) as usize;
/// The 68000's 12 MHz over 264 lines of 768 cycles, reduced (59.1856 Hz).
pub const FPS: (u32, u32) = (15_625, 264);
/// The pixel aspect that makes 304 x 224 a 4:3 picture: 304 * 56/57 = 298.67 = 224 * 4/3.
pub const TV_PAR: (u32, u32) = (56, 57);
/// Durian's state format: magic, version, the cart's identity, then the machine.
pub const STATE_MAGIC: [u8; 4] = *b"DURN";

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FbStatus {
    Ok = 0,
    ErrArg = 1,
    ErrRom = 2,
    ErrBios = 3,
    ErrState = 4,
    ErrSave = 5,
    ErrPanic = 6,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FbInfo {
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    pub sample_rate: u32,
    pub ports: u32,
}

/// CORE-ABI v1.1 `FbDisplayFlags`, unchanged. The 4:3 bit is the v1.3 constant
/// [`FB_DISPLAY_ASPECT_4_3`], not a variant here.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FbDisplayFlags {
    DisplayVariableSize = 1 << 0,
}

/// v1.3. In `FbDisplay.flags`: every frame fills a 4:3 picture, whatever its size.
pub const FB_DISPLAY_ASPECT_4_3: u32 = 2; // 1 << 1

/// CORE-ABI v1.1 `FbDisplay`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FbDisplay {
    pub base_width: u32,
    pub base_height: u32,
    pub max_width: u32,
    pub max_height: u32,
    pub tv_par_num: u32,
    pub tv_par_den: u32,
    pub flags: u32,
}

/// A CORE-ABI mask bit and the Neo Geo control it drives (`durian_core::input`), by position as
/// the desktop maps a pad (the Neo Geo pad's arc: A at the bottom, B on the right, C on the
/// left, D at the top); COIN on L and SERVICE on L3, where the desktop puts them.
const MASK_TO_NEO: [(u32, u32); 12] = [
    (0, input::B),        // A (east)
    (1, input::A),        // B (south)
    (2, input::SELECT),   // Select
    (3, input::START),    // Start
    (4, input::RIGHT),    // Right
    (5, input::LEFT),     // Left
    (6, input::UP),       // Up
    (7, input::DOWN),     // Down
    (9, input::COIN),     // L
    (10, input::D),       // X (north)
    (11, input::C),       // Y (west)
    (14, input::SERVICE), // L3
];

/// One player's Neo Geo controls (player 1's bits) for a CORE-ABI mask.
pub fn neo_buttons(mask: u32) -> u32 {
    MASK_TO_NEO.iter().filter(|(b, _)| mask & (1 << b) != 0).fold(0, |p, &(_, neo)| p | neo)
}

fn fnv1a(bytes: &[u8]) -> u64 {
    fnv1a_from(0xcbf2_9ce4_8422_2325, bytes)
}

fn fnv1a_from(h: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(h, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// 44.1 kHz to 48 kHz, linear: each output frame sits `frac / 160` of the way from the previous
/// input frame to the current one, and the position advances 147/160 of an input frame.
#[derive(Default)]
struct Resampler {
    prev: [i16; 2],
    cur: [i16; 2],
    frac: u32,
}

impl Resampler {
    const OUT: u32 = SAMPLE_RATE / 300; // 160
    const IN: u32 = CORE_RATE / 300; // 147

    fn push(&mut self, s: [i16; 2], out: &mut VecDeque<[i16; 2]>) {
        self.prev = self.cur;
        self.cur = s;
        while self.frac < Self::OUT {
            let lerp = |a: i16, b: i16| (a as i32 + (b as i32 - a as i32) * self.frac as i32 / Self::OUT as i32) as i16;
            out.push_back([lerp(self.prev[0], self.cur[0]), lerp(self.prev[1], self.cur[1])]);
            self.frac += Self::IN;
        }
        self.frac -= Self::OUT;
    }
}

/// One emulated Neo Geo behind an opaque `FbCore*`.
pub struct FbCore {
    ng: NeoGeo,
    poisoned: Cell<bool>,
    /// The machine the next power-on brings up (a host setting).
    settings: Settings,
    /// The cart's identity, which states carry.
    cart_id: u64,
    /// RGBA8888, 304 x 224, tightly packed.
    rgba: Vec<u8>,
    audio: VecDeque<[i16; 2]>,
    resampler: Resampler,
    /// The save's hash when the app last read or wrote it, and whether it changed since.
    save_hash: Cell<u64>,
    save_dirty: Cell<bool>,
    /// Host inputs, re-applied after reset and state load.
    masks: [u32; 2],
}

impl FbCore {
    fn new(cart: durian_core::Cart, settings: Settings) -> FbCore {
        let ngh = cart.header().map_or(0, |h| h.ngh);
        let cart_id = fnv1a_from(fnv1a(&cart.p), &ngh.to_le_bytes());
        let ng = NeoGeo::with_settings(cart, settings);
        let mut core = FbCore {
            ng,
            poisoned: Cell::new(false),
            settings,
            cart_id,
            rgba: vec![0xFF; FRAME_BYTES],
            audio: VecDeque::with_capacity(AUDIO_CAP),
            resampler: Resampler::default(),
            save_hash: Cell::new(0),
            save_dirty: Cell::new(false),
            masks: [0; 2],
        };
        core.save_hash.set(core.nvram_hash());
        core.apply_inputs();
        core.convert_frame();
        core
    }

    fn nvram_hash(&self) -> u64 {
        fnv1a_from(fnv1a(&self.ng.board.card), &self.ng.board.bram)
    }

    fn apply_inputs(&mut self) {
        let mask = neo_buttons(self.masks[0]) | neo_buttons(self.masks[1]) << input::P2_SHIFT;
        self.ng.set_input(mask);
    }

    /// Power-on with the same cart, as the host settings say: the save and the buttons stay.
    fn reset(&mut self) {
        let nvram = self.ng.nvram();
        let cart = std::mem::take(&mut self.ng.board.cart);
        self.ng = NeoGeo::with_settings(cart, self.settings);
        self.ng.load_nvram(&nvram);
        // the boot reads the backup RAM: start over from it
        self.ng.reset();
        self.audio.clear();
        self.resampler = Resampler::default();
        self.apply_inputs();
        self.convert_frame();
    }

    fn state_save(&self) -> Vec<u8> {
        let machine = self.ng.save_state();
        let mut out = Vec::with_capacity(16 + machine.len());
        out.extend_from_slice(&STATE_MAGIC);
        out.extend_from_slice(&durian_core::STATE_VERSION.to_le_bytes());
        out.extend_from_slice(&self.cart_id.to_le_bytes());
        out.extend_from_slice(&machine);
        out
    }

    fn load_state(&mut self, data: &[u8]) -> FbStatus {
        let Some(machine) = parse_state(data, self.cart_id) else { return FbStatus::ErrState };
        if self.ng.load_state(machine).is_err() {
            return FbStatus::ErrState;
        }
        // audio queued before the load belongs to the old timeline
        self.audio.clear();
        self.resampler = Resampler::default();
        self.apply_inputs();
        FbStatus::Ok
    }

    fn convert_frame(&mut self) {
        let left = (SCREEN_W - VISIBLE_W) / 2;
        for (y, row) in self.rgba.chunks_exact_mut(WIDTH as usize * 4).enumerate() {
            let src = &self.ng.frame[y * SCREEN_W + left..][..VISIBLE_W];
            for (d, &p) in row.chunks_exact_mut(4).zip(src) {
                d.copy_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8, 0xFF]);
            }
        }
    }

    fn run_frame(&mut self) {
        self.ng.run_frame();
        let h = self.nvram_hash();
        if h != self.save_hash.get() {
            self.save_hash.set(h);
            self.save_dirty.set(true);
        }
        for s in self.ng.drain_audio().chunks_exact(2) {
            self.resampler.push([s[0], s[1]], &mut self.audio);
        }
        let excess = self.audio.len().saturating_sub(AUDIO_CAP);
        self.audio.drain(..excess);
        self.convert_frame();
    }

    fn info(&self) -> FbInfo {
        FbInfo { width: WIDTH, height: HEIGHT, fps_num: FPS.0, fps_den: FPS.1, sample_rate: SAMPLE_RATE, ports: 2 }
    }

    fn display(&self) -> FbDisplay {
        FbDisplay {
            base_width: WIDTH,
            base_height: HEIGHT,
            max_width: WIDTH,
            max_height: HEIGHT,
            tv_par_num: TV_PAR.0,
            tv_par_den: TV_PAR.1,
            flags: FB_DISPLAY_ASPECT_4_3,
        }
    }
}

/// A cart as durian-core takes it from one file in memory: a `.neo`.
fn load(rom: &[u8]) -> Option<durian_core::Cart> {
    if !durian_core::cart::neo::is_neo(rom) {
        return None;
    }
    let (cart, _) = durian_core::cart::neo::parse(rom, "game.neo").ok()?;
    cart.validate().ok()?;
    Some(cart)
}

/// Splits a state into its machine bytes, if its magic, version and cart identity match.
fn parse_state<'a>(data: &'a [u8], cart_id: u64) -> Option<&'a [u8]> {
    let take = |d: &'a [u8], n: usize| (d.len() >= n).then(|| d.split_at(n));
    let (magic, rest) = take(data, 4)?;
    let (version, rest) = take(rest, 4)?;
    let (id, machine) = take(rest, 8)?;
    (magic == STATE_MAGIC
        && u32::from_le_bytes(version.try_into().ok()?) == durian_core::STATE_VERSION
        && u64::from_le_bytes(id.try_into().ok()?) == cart_id)
        .then_some(machine)
}

/// The machine behind a core, for this crate's tests (not part of the C ABI).
#[doc(hidden)]
pub fn machine(core: &FbCore) -> &NeoGeo {
    &core.ng
}

/// The machine behind a core, mutable, for this crate's tests (not part of the C ABI).
#[doc(hidden)]
pub fn machine_mut(core: &mut FbCore) -> &mut NeoGeo {
    &mut core.ng
}

/// Run `f` on a live core: `dead` for NULL or a poisoned core, and on a panic (which poisons it).
unsafe fn with_ref<T>(core: *const FbCore, dead: T, f: impl FnOnce(&FbCore) -> T) -> T {
    let Some(c) = (unsafe { core.as_ref() }) else { return dead };
    if c.poisoned.get() {
        return dead;
    }
    match catch_unwind(AssertUnwindSafe(|| f(c))) {
        Ok(v) => v,
        Err(_) => {
            c.poisoned.set(true);
            dead
        }
    }
}

unsafe fn with_mut<T>(core: *mut FbCore, dead: T, f: impl FnOnce(&mut FbCore) -> T) -> T {
    let Some(c) = (unsafe { core.as_mut() }) else { return dead };
    if c.poisoned.get() {
        return dead;
    }
    match catch_unwind(AssertUnwindSafe(|| f(&mut *c))) {
        Ok(v) => v,
        Err(_) => {
            c.poisoned.set(true);
            dead
        }
    }
}

/// The status for a call on `core` that cannot run: NULL is a bad argument, poisoned a panic.
unsafe fn dead_status(core: *const FbCore) -> FbStatus {
    if core.is_null() { FbStatus::ErrArg } else { FbStatus::ErrPanic }
}

/// The status for a bad argument: `FB_ERR_ARG`, or `FB_ERR_PANIC` if the core is poisoned.
unsafe fn bad_arg(core: *const FbCore) -> FbStatus {
    match unsafe { core.as_ref() } {
        Some(c) if c.poisoned.get() => FbStatus::ErrPanic,
        _ => FbStatus::ErrArg,
    }
}

unsafe fn bytes<'a>(ptr: *const u8, len: usize) -> Option<&'a [u8]> {
    if ptr.is_null() || len == 0 { None } else { Some(unsafe { std::slice::from_raw_parts(ptr, len) }) }
}

fn give(core: Option<FbCore>, status: FbStatus, out: *mut FbStatus) -> *mut FbCore {
    let (ptr, status) = match core {
        Some(c) => (Box::into_raw(Box::new(c)), FbStatus::Ok),
        None => (std::ptr::null_mut(), status),
    };
    if let Some(out) = unsafe { out.as_mut() } {
        *out = status;
    }
    ptr
}

#[unsafe(no_mangle)]
pub extern "C" fn fb_durian_abi_version() -> u32 {
    ABI_VERSION
}

/// v1.1+: 3 (4 once v1.4 is agreed).
#[unsafe(no_mangle)]
pub extern "C" fn fb_durian_abi_minor() -> u32 {
    ABI_MINOR
}

/// Create a core from a `.neo` in memory, as an MVS in the USA. `bios` is ignored: Durian has an
/// HLE BIOS only and never takes a BIOS file. Anything that is not a valid `.neo` is
/// `FB_ERR_ROM`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_durian_create(
    rom: *const u8,
    rom_len: usize,
    _bios: *const u8,
    _bios_len: usize,
    out: *mut FbStatus,
) -> *mut FbCore {
    let Some(rom) = (unsafe { bytes(rom, rom_len) }) else { return give(None, FbStatus::ErrArg, out) };
    let core = catch_unwind(|| load(rom).map(|cart| FbCore::new(cart, Settings::default())));
    give(core.ok().flatten(), FbStatus::ErrRom, out)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_durian_destroy(core: *mut FbCore) {
    if !core.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(core) })));
    }
}

/// 304 x 224, 15625/264 fps (59.1856 Hz), 48 kHz, two ports.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_durian_info(core: *const FbCore) -> FbInfo {
    unsafe { with_ref(core, FbInfo::default(), FbCore::info) }
}

/// v1.1. Constant: base = max = 304 x 224, pixel aspect 56/57, always 4:3
/// (`FB_DISPLAY_ASPECT_4_3`), fixed size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_durian_display(core: *const FbCore) -> FbDisplay {
    unsafe { with_ref(core, FbDisplay::default(), FbCore::display) }
}

/// v1.1. Always 304 x 224; a NULL or poisoned core writes 0 x 0. NULL pointers are skipped.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_durian_frame_size(core: *const FbCore, width: *mut u32, height: *mut u32) {
    let (w, h) = unsafe { with_ref(core, (0, 0), |_| (WIDTH, HEIGHT)) };
    if let Some(p) = unsafe { width.as_mut() } {
        *p = w;
    }
    if let Some(p) = unsafe { height.as_mut() } {
        *p = h;
    }
}

/// Power-on with the same cart: the save and the buttons stay.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_durian_reset(core: *mut FbCore) -> FbStatus {
    let dead = unsafe { dead_status(core) };
    unsafe {
        with_mut(core, dead, |c| {
            c.reset();
            FbStatus::Ok
        })
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_durian_run_frame(core: *mut FbCore) -> FbStatus {
    let dead = unsafe { dead_status(core) };
    unsafe {
        with_mut(core, dead, |c| {
            c.run_frame();
            FbStatus::Ok
        })
    }
}

/// The frame, RGBA8888, 304 x 224, row stride 1216. The pointer is the same for the core's
/// lifetime.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_durian_framebuffer(core: *const FbCore) -> *const u8 {
    unsafe { with_ref(core, std::ptr::null(), |c| c.rgba.as_ptr()) }
}

/// Stereo frames at 48 kHz, interleaved L, R.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_durian_audio_read(core: *mut FbCore, out: *mut i16, max_frames: usize) -> usize {
    if out.is_null() || max_frames == 0 {
        return 0;
    }
    unsafe {
        with_mut(core, 0, |c| {
            let n = max_frames.min(c.audio.len());
            let dst = std::slice::from_raw_parts_mut(out.cast::<[i16; 2]>(), n);
            for (d, s) in dst.iter_mut().zip(c.audio.drain(..n)) {
                *d = s;
            }
            n
        })
    }
}

/// Ports 0 and 1 (players 1 and 2, coin slots 1 and 2), by position: A east = B, B south = A,
/// Select, Start, the D-pad, L = COIN, X north = D, Y west = C, L3 = SERVICE. An AES ignores
/// COIN, an MVS SELECT. A host input: kept across reset and state load.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_durian_set_input(core: *mut FbCore, port: u32, mask: u32) {
    if port > 1 {
        return;
    }
    unsafe {
        with_mut(core, (), |c| {
            c.masks[port as usize] = mask;
            c.apply_inputs();
        })
    }
}

/// The save: the memory card then the backup RAM, always `durian_core::NVRAM_SIZE` (67584).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_durian_sram_size(core: *const FbCore) -> usize {
    unsafe { with_ref(core, 0, |_| NVRAM_SIZE) }
}

/// Copies up to `cap` bytes of the save; returns the bytes copied. Clears the dirty flag.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_durian_sram_read(core: *const FbCore, out: *mut u8, cap: usize) -> usize {
    if out.is_null() || cap == 0 {
        return 0;
    }
    unsafe {
        with_ref(core, 0, |c| {
            let save = c.ng.nvram();
            let n = cap.min(save.len());
            std::ptr::copy_nonoverlapping(save.as_ptr(), out, n);
            c.save_dirty.set(false);
            n
        })
    }
}

/// Restores the save (after create, before the first frame): exactly 67584 bytes, else
/// `FB_ERR_SAVE`. The machine powers on again from it, as the boot reads the backup RAM.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_durian_sram_write(core: *mut FbCore, data: *const u8, len: usize) -> FbStatus {
    let Some(data) = (unsafe { bytes(data, len) }) else { return unsafe { bad_arg(core) } };
    let dead = unsafe { dead_status(core) };
    unsafe {
        with_mut(core, dead, |c| {
            if data.len() != NVRAM_SIZE {
                return FbStatus::ErrSave;
            }
            c.ng.load_nvram(data);
            c.reset();
            c.save_hash.set(c.nvram_hash());
            c.save_dirty.set(false);
            FbStatus::Ok
        })
    }
}

/// True if the game wrote the memory card or the backup RAM since the last
/// `fb_durian_sram_read`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_durian_sram_dirty(core: *const FbCore) -> bool {
    unsafe { with_ref(core, false, |c| c.save_dirty.get()) }
}

/// Durian's state: `DURN`, the state version, the cart's identity, the machine (the backup RAM
/// with it, not the memory card). Free with `fb_durian_buffer_free`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_durian_state_save(core: *mut FbCore, out: *mut *mut u8, out_len: *mut usize) -> FbStatus {
    if out.is_null() || out_len.is_null() {
        return unsafe { bad_arg(core) };
    }
    let dead = unsafe { dead_status(core) };
    unsafe {
        with_mut(core, dead, |c| {
            let state = c.state_save().into_boxed_slice();
            *out_len = state.len();
            *out = Box::into_raw(state).cast::<u8>();
            FbStatus::Ok
        })
    }
}

/// Loads a state of this cart; another cart's, another version's or garbage is `FB_ERR_STATE`
/// and changes nothing. The memory card and the buttons stay; the picture shows until the next
/// `run_frame` draws the state's.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_durian_state_load(core: *mut FbCore, data: *const u8, len: usize) -> FbStatus {
    let Some(data) = (unsafe { bytes(data, len) }) else { return unsafe { bad_arg(core) } };
    let dead = unsafe { dead_status(core) };
    unsafe { with_mut(core, dead, |c| c.load_state(data)) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn fb_durian_buffer_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) })));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_resampler_makes_160_of_147() {
        let mut out = VecDeque::new();
        let mut r = Resampler::default();
        for i in 0..44_100 {
            r.push([(i % 1000) as i16, -((i % 1000) as i16)], &mut out);
        }
        assert!((47_999..=48_001).contains(&out.len()), "{}", out.len());
    }
}

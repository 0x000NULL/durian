//! Durian: a Neo Geo (MVS/AES cartridge) emulator core with a clean-room HLE BIOS.
//!
//! No dependencies by default (feature `savestate` adds serde + bincode). Carts come in through
//! [`cart`]: `.neo` files and MAME-style zip sets, assembled by the caller from bytes.

pub mod audio;
pub mod board;
pub mod cart;
pub mod cpu;
pub mod input;
pub mod sound;
pub mod video;

pub use cart::{Area, Cart, CartError};

/// The LSPC's picture: 320 x 224, of which the middle 304 columns are visible on most
/// cabinets (games keep the 8 columns each side clear).
pub const SCREEN_W: usize = 320;
pub const SCREEN_H: usize = 224;
/// The visible width reported to frontends (CORE-ABI per-frame size).
pub const VISIBLE_W: usize = 304;

/// The machine. M0: a cart and a frame buffer; the CPUs, the HLE BIOS and the LSPC arrive at M1+.
pub struct NeoGeo {
    pub cart: Cart,
    /// 0RGB8888, `SCREEN_W` x `SCREEN_H`.
    pub frame: Vec<u32>,
    pub frames: u64,
    /// The held buttons (`input`).
    pub input: u32,
}

impl NeoGeo {
    pub fn new(cart: Cart) -> NeoGeo {
        NeoGeo { cart, frame: vec![0; SCREEN_W * SCREEN_H], frames: 0, input: 0 }
    }

    /// Sets the held buttons for the next frames (`input` bits).
    pub fn set_input(&mut self, mask: u32) {
        self.input = mask;
    }

    /// Runs one video frame.
    pub fn run_frame(&mut self) {
        self.frames += 1;
    }
}

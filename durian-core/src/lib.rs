//! Durian: a Neo Geo (MVS/AES cartridge) emulator core with a clean-room HLE BIOS.
//!
//! No dependencies by default (feature `savestate` adds serde + bincode). Carts come in through
//! [`cart`]: `.neo` files and MAME-style zip sets, assembled by the caller from bytes. The machine
//! is [`NeoGeo`]: the 68000 and the [`board::Board`] it sees (LSPC, sound board, I/O), with the
//! system ROM replaced by [`bios`] (docs/HLE-BIOS.md).

pub mod audio;
pub mod bios;
pub mod board;
pub mod cart;
pub mod cpu;
pub mod input;
pub mod sound;
pub mod video;

pub use cart::{Area, Cart, CartError};

use board::Board;
use cpu::m68k::M68k;
use video::lspc;

/// The LSPC's picture: 320 x 224, of which the middle 304 columns are visible on most
/// cabinets (games keep the 8 columns each side clear).
pub const SCREEN_W: usize = 320;
pub const SCREEN_H: usize = 224;
/// The visible width reported to frontends (CORE-ABI per-frame size).
pub const VISIBLE_W: usize = 304;
/// 68000 clocks (12 MHz) per line: 1536 master clocks / 2.
pub const CPU_CLOCKS_PER_LINE: u64 = 768;
/// Z80 T-states (4 MHz) per line: 1536 / 6.
pub const Z80_T_PER_LINE: u32 = 256;
/// The first active line, counted from the frame's first line (counter $110).
pub const FIRST_ACTIVE_LINE: u32 = (lspc::ACTIVE_COUNTER - lspc::FIRST_COUNTER) as u32;
/// Frames without a watchdog kick before the system resets (wiki "Watchdog": about 8 frames).
pub const WATCHDOG_FRAMES: u32 = 8;

/// The machine's configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// MVS (arcade: coins, backup RAM, soft DIPs) or AES (home).
    pub mvs: bool,
    /// 0 Japan, 1 USA, 2 Europe.
    pub country: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { mvs: true, country: 1 }
    }
}

pub struct NeoGeo {
    pub cpu: M68k,
    pub board: Board,
    pub hle: bios::Hle,
    pub settings: Settings,
    /// 0RGB8888, `SCREEN_W` x `SCREEN_H`.
    pub frame: Vec<u32>,
    pub frames: u64,
    /// 44.1 kHz stereo frames produced since the last `drain_audio`.
    pub audio: Vec<i16>,
    /// Watchdog resets so far.
    pub watchdog_resets: u32,
}

impl NeoGeo {
    pub fn new(cart: Cart) -> NeoGeo {
        NeoGeo::with_settings(cart, Settings::default())
    }

    pub fn with_settings(cart: Cart, settings: Settings) -> NeoGeo {
        let board = Board::new(cart, bios::image(settings.mvs, settings.country), settings.mvs);
        let mut ng = NeoGeo {
            cpu: M68k::new(),
            board,
            hle: bios::Hle::new(settings.country),
            settings,
            frame: vec![0; SCREEN_W * SCREEN_H],
            frames: 0,
            audio: Vec::new(),
            watchdog_resets: 0,
        };
        ng.reset();
        ng
    }

    /// The cart.
    pub fn cart(&self) -> &Cart {
        &self.board.cart
    }

    /// The reset line: the BIOS's vectors come back and the 68000 restarts through the HLE boot.
    /// Work RAM is cleared by the boot; backup RAM and the memory card survive.
    pub fn reset(&mut self) {
        let trace = self.hle.trace.take();
        self.hle = bios::Hle::new(self.settings.country);
        self.hle.trace = trace;
        self.board.bios_vectors = true;
        self.board.p_bank = 0;
        self.board.watchdog = 0;
        self.board.sound.reset();
        self.cpu.reset(&mut self.board);
    }

    /// Sets the held buttons for the next frames (`input` bits).
    pub fn set_input(&mut self, mask: u32) {
        self.board.input = mask;
    }

    /// Takes the audio produced so far (44.1 kHz, interleaved stereo).
    pub fn drain_audio(&mut self) -> Vec<i16> {
        std::mem::take(&mut self.audio)
    }

    /// Runs the 68000 until the board's clock reaches `end`, answering HLE trampolines.
    fn run_cpu(&mut self, end: u64) {
        while self.board.clock < end {
            let ipl = self.board.lspc.irq_level();
            self.cpu.ipl = ipl;
            let pc = self.cpu.instruction_pc();
            if (bios::BASE..bios::BASE + 0x2000).contains(&pc)
                && !self.cpu.stopped
                && !self.cpu.halted
                && !self.cpu.pending_trace
                && ipl <= ((self.cpu.sr >> 8) & 7) as u8
                && bios::Hle::is_entry(pc)
            {
                self.hle.dispatch(pc, &mut self.cpu, &mut self.board);
                // the trampoline's NOP runs with interrupts held off, so a call that changed SR
                // cannot be re-entered by an interrupt taken in front of it
                self.cpu.ipl = 0;
                self.cpu.step(&mut self.board);
                continue;
            }
            self.cpu.step(&mut self.board);
        }
    }

    /// Runs the 68000 to `end` on the board clock (diagnostics and tests).
    pub fn run_cpu_for_test(&mut self, end: u64) {
        self.run_cpu(end);
    }

    /// Runs one video frame (264 lines).
    pub fn run_frame(&mut self) {
        let start = self.board.clock;
        for line in 0..lspc::LINES {
            self.board.lspc.line = line;
            if line == lspc::VBLANK_LINE {
                self.board.lspc.vblank();
                self.board.watchdog += 1;
                if self.board.watchdog > WATCHDOG_FRAMES {
                    self.watchdog_resets += 1;
                    self.reset();
                }
            }
            self.run_cpu(start + (line as u64 + 1) * CPU_CLOCKS_PER_LINE);
            self.board.lspc.run_timer(lspc::LINE_PIXELS as u64);
            let Board { sound, cart, .. } = &mut self.board;
            let vb = if cart.v2.is_empty() { &cart.v1 } else { &cart.v2 };
            sound.run(Z80_T_PER_LINE, &cart.m, &cart.v1, vb, &mut self.audio);
            if (FIRST_ACTIVE_LINE..FIRST_ACTIVE_LINE + SCREEN_H as u32).contains(&line) {
                let v = (line - FIRST_ACTIVE_LINE) as usize;
                let row = &mut self.frame[v * SCREEN_W..(v + 1) * SCREEN_W];
                let Board { lspc, cart, sfix, .. } = &mut self.board;
                let s = if lspc.board_fix { &sfix[..] } else { &cart.s[..] };
                lspc.render_line(v, row, &cart.c, s);
            }
        }
        self.frames += 1;
    }

    /// The guest's self-check log (Durian's test programs: "DLOG" at $10E000), if present.
    pub fn guest_log(&self) -> Option<String> {
        let r = &self.board.ram[0xE000..];
        if &r[..4] != b"DLOG" {
            return None;
        }
        let len = (u16::from_be_bytes([r[4], r[5]]) as usize).min(0x7F0);
        Some(String::from_utf8_lossy(&r[6..6 + len]).into_owned())
    }
}

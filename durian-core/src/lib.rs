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
pub mod rtc;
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

/// The layout version of [`NeoGeo::save_state`]: the frontend's slots and durian-ffi's states
/// carry it, and refuse another. 2: the YM2610 carries the FM core (M4); 3: the RTC (M5);
/// 4: BIOS screens; 5: cab settings; 6: the timer on the 68000 clock (M7).
pub const STATE_VERSION: u32 = 6;

/// The save file's size ([`NeoGeo::nvram`]): the memory card, then the backup RAM.
pub const NVRAM_SIZE: usize = board::CARD_SIZE + 0x10000;

/// The machine's configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub struct Settings {
    /// MVS (arcade: coins, backup RAM, soft DIPs) or AES (home).
    pub mvs: bool,
    /// 0 Japan, 1 USA, 2 Europe.
    pub country: u8,
    /// The operator's settings (free play, coinage, demo sound), applied at every power-on.
    pub cab: bios::calls::Cab,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { mvs: true, country: 1, cab: bios::calls::Cab::default() }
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
        // the operator's settings, as the boot will find them
        self.settings.cab.apply(&mut self.board);
        self.cpu.reset(&mut self.board);
    }

    /// Sets the MVS calendar clock (the frontend: the host's local time at power-on; tests keep
    /// the fixed default, `rtc::Calendar::default`).
    pub fn set_calendar(&mut self, c: rtc::Calendar) {
        self.board.rtc.set(c);
    }

    /// The game's soft DIPs for the machine's region (`bios::softdip`) and their values: the
    /// backup RAM's on an MVS (the defaults before the game's first boot), the defaults on an AES.
    /// `None` when the cart describes none.
    pub fn soft_dips(&self) -> Option<(bios::softdip::Table, [u8; bios::softdip::VALUES])> {
        use bios::softdip::{BRAM_OFFSET, VALUES};
        let t = bios::softdip::table(&self.board.cart, self.settings.country)?;
        // the backup RAM's values once the game has its block (slot 0 holds its NGH)
        let ngh = self.board.cart.header().map(|h| h.ngh).unwrap_or(0);
        let owned = u16::from_be_bytes([self.board.bram[0x124], self.board.bram[0x125]]) == ngh;
        let v = if self.settings.mvs && owned {
            t.checked(self.board.bram[BRAM_OFFSET..BRAM_OFFSET + VALUES].try_into().unwrap())
        } else {
            t.defaults()
        };
        Some((t, v))
    }

    /// Keeps soft-DIP values in the backup RAM (an MVS; an AES has none). The game reads them at
    /// the next power-on, as from an MVS's settings menu.
    pub fn set_soft_dips(&mut self, values: [u8; bios::softdip::VALUES]) {
        use bios::softdip::{BRAM_OFFSET, VALUES};
        if self.settings.mvs {
            self.board.bram[BRAM_OFFSET..BRAM_OFFSET + VALUES].copy_from_slice(&values);
        }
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
            // the timer IRQ at its pixel (wiki "Timer interrupt"), before the next instruction
            self.board.lspc.run_timer_to(self.board.clock);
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
                self.board.lspc.vblank(start + line as u64 * CPU_CLOCKS_PER_LINE);
                self.board.watchdog += 1;
                if self.board.watchdog > WATCHDOG_FRAMES {
                    self.watchdog_resets += 1;
                    self.reset();
                }
            }
            self.run_cpu(start + (line as u64 + 1) * CPU_CLOCKS_PER_LINE);
            let Board { sound, cart, .. } = &mut self.board;
            let vb = if cart.v2.is_empty() { &cart.v1 } else { &cart.v2 };
            sound.run(Z80_T_PER_LINE, &cart.m, &cart.v1, vb, &mut self.audio);
            // the LSPC's pipeline (wiki "Rendering logic"): at the end of each line it shows this
            // line (its line buffer, with the fix layer and the palettes as they are now), draws
            // the next line's sprites into the other line buffer, and parses the line after that
            let v = line as isize - FIRST_ACTIVE_LINE as isize;
            let active = |v: isize| (0..SCREEN_H as isize).contains(&v);
            let Board { lspc, cart, sfix, .. } = &mut self.board;
            if active(v) {
                let v = v as usize;
                let s = if lspc.board_fix { &sfix[..] } else { &cart.s[..] };
                lspc.output(v, &mut self.frame[v * SCREEN_W..(v + 1) * SCREEN_W], s);
            }
            if active(v + 1) {
                lspc.render_sprites((v + 1) as usize, &cart.c);
            }
            if active(v + 2) {
                lspc.parse((v + 2) as usize);
            }
        }
        self.frames += 1;
    }

    /// The non-volatile memory, as a save file holds it: the memory card (2 KiB) then the backup
    /// RAM (64 KiB, the MVS's settings, bookkeeping and the games' blocks; unused on AES).
    pub fn nvram(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(NVRAM_SIZE);
        v.extend_from_slice(&self.board.card);
        v.extend_from_slice(&self.board.bram);
        v
    }

    /// Restores [`NeoGeo::nvram`] bytes. A short file fills what it covers (a card-only file
    /// keeps the backup RAM as it is).
    pub fn load_nvram(&mut self, data: &[u8]) {
        let (card, bram) = data.split_at(data.len().min(board::CARD_SIZE));
        self.board.card[..card.len()].copy_from_slice(card);
        let n = bram.len().min(self.board.bram.len());
        self.board.bram[..n].copy_from_slice(&bram[..n]);
    }

    /// The machine's state: the 68000, the board (RAM, backup RAM, the LSPC, the sound board)
    /// and the HLE. The cart, the system ROM image, the SFIX and the memory card are not in it.
    #[cfg(feature = "savestate")]
    pub fn save_state(&self) -> Vec<u8> {
        let s = StateRef {
            cpu: &self.cpu,
            board: &self.board,
            hle: &self.hle,
            settings: self.settings,
            frames: self.frames,
            watchdog_resets: self.watchdog_resets,
        };
        bincode::serialize(&s).expect("a NeoGeo always serializes")
    }

    /// Restores a [`NeoGeo::save_state`] state. The cart, the system ROM image and the memory
    /// card stay (the card is removable media: a load never rolls a save back). The picture
    /// keeps showing until the next frame redraws it.
    #[cfg(feature = "savestate")]
    pub fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        let s: State = bincode::deserialize(data).map_err(|e| e.to_string())?;
        let mut board = s.board;
        if board.ram.len() != self.board.ram.len() || board.bram.len() != self.board.bram.len() {
            return Err("not a Durian state".into());
        }
        std::mem::swap(&mut board.cart, &mut self.board.cart);
        std::mem::swap(&mut board.bios, &mut self.board.bios);
        std::mem::swap(&mut board.sfix, &mut self.board.sfix);
        std::mem::swap(&mut board.card, &mut self.board.card);
        board.card_inserted = self.board.card_inserted;
        board.card_write_protect = self.board.card_write_protect;
        board.lspc.refresh_rgb();
        let trace = self.hle.trace.take();
        self.cpu = s.cpu;
        self.board = board;
        self.hle = s.hle;
        self.hle.trace = trace;
        self.settings = s.settings;
        self.frames = s.frames;
        self.watchdog_resets = s.watchdog_resets;
        self.audio.clear();
        Ok(())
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

#[cfg(feature = "savestate")]
#[derive(serde::Serialize)]
struct StateRef<'a> {
    cpu: &'a M68k,
    board: &'a Board,
    hle: &'a bios::Hle,
    settings: Settings,
    frames: u64,
    watchdog_resets: u32,
}

#[cfg(feature = "savestate")]
#[derive(serde::Deserialize)]
struct State {
    cpu: M68k,
    board: Board,
    hle: bios::Hle,
    settings: Settings,
    frames: u64,
    watchdog_resets: u32,
}

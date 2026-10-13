//! Durian's HLE system ROM (docs/HLE-BIOS.md): the image in the $C00000 window, whose entry
//! points are real `NOP; RTS` / `NOP; RTE` trampolines, and the Rust that runs before each
//! trampoline's `NOP` executes (`Hle::dispatch`). The HLE steers the 68000 only through its
//! architectural state: it pushes the return address the `RTS` will pop, and it sets A7 and SR.

pub mod calls;
pub mod card;
pub mod howto;
pub mod softdip;
pub mod ui;

use crate::board::Board;
use crate::cpu::m68k::M68k;

pub const BASE: u32 = 0xC00000;
pub const SIZE: usize = 0x20000;

/// The documented entry points (wiki "BIOS calls").
pub const BOOT: u32 = 0xC00402;
pub const SYSTEM_INT1: u32 = 0xC00438;
pub const SYSTEM_INT2: u32 = 0xC0043E;
pub const SYSTEM_RETURN: u32 = 0xC00444;
pub const SYSTEM_IO: u32 = 0xC0044A;
pub const CREDIT_CHECK: u32 = 0xC00450;
pub const CREDIT_DOWN: u32 = 0xC00456;
pub const READ_CALENDAR: u32 = 0xC0045C;
pub const SETUP_CALENDAR: u32 = 0xC00462;
pub const CARD: u32 = 0xC00468;
pub const CARD_ERROR: u32 = 0xC0046E;
pub const HOW_TO_PLAY: u32 = 0xC00474;
pub const CHECKSUM_LOOP: u32 = 0xC0047A;
pub const FIX_CLEAR: u32 = 0xC004C2;
pub const LSP_1ST: u32 = 0xC004C8;
pub const MESS_OUT: u32 = 0xC004CE;
pub const CONTROLLER_SETUP: u32 = 0xC004D4;

/// Durian's own trampolines (outside the documented table).
/// The BIOS's interrupt and exception handlers (its vector table points here).
pub const VBLANK: u32 = 0xC00600;
pub const TIMER: u32 = 0xC00606;
pub const IRQ3: u32 = 0xC0060C;
pub const EXCEPTION: u32 = 0xC00612;
/// The idle loop the BIOS parks the 68000 in: `STOP #$2000; BRA.S idle`.
pub const IDLE: u32 = 0xC00700;
/// The wait loop of the system ROM's own screens (`ui.rs`): `NOP; RTS`, re-armed each pass.
pub const UI_WAIT: u32 = 0xC00720;
/// Continuations: the HLE returns here after calling game code.
pub const CONT_BASE: u32 = 0xC01000;
pub const CONT_COUNT: u32 = 16;

/// BIOS RAM (wiki "BIOS RAM locations").
pub mod ram {
    pub const SYSTEM_MODE: u32 = 0x10FD80;
    pub const SYSRET_STATUS: u32 = 0x10FD81;
    pub const MVS_FLAG: u32 = 0x10FD82;
    pub const COUNTRY_CODE: u32 = 0x10FD83;
    pub const GAME_DIP: u32 = 0x10FD84;
    pub const P1STATUS: u32 = 0x10FD94;
    pub const STATCURNT: u32 = 0x10FDAC;
    pub const STATCHANGE: u32 = 0x10FDAD;
    pub const USER_REQUEST: u32 = 0x10FDAE;
    pub const USER_MODE: u32 = 0x10FDAF;
    pub const CREDIT_DEC: u32 = 0x10FDB0;
    pub const START_FLAG: u32 = 0x10FDB4;
    pub const PLAYER_MOD: u32 = 0x10FDB6;
    pub const MESS_POINT: u32 = 0x10FDBE;
    pub const MESS_BUSY: u32 = 0x10FDC2;
    pub const CARD_COMMAND: u32 = 0x10FDC4;
    pub const CARD_ANSWER: u32 = 0x10FDC6;
    pub const CARD_START: u32 = 0x10FDC8;
    pub const CARD_SIZE: u32 = 0x10FDCC;
    pub const CARD_FCB: u32 = 0x10FDCE;
    pub const CARD_SUB: u32 = 0x10FDD0;
    pub const YEAR: u32 = 0x10FDD2;
    pub const COMPULSION_TIMER: u32 = 0x10FDDA;
    pub const COMPULSION_FRAME_TIMER: u32 = 0x10FDDB;
    pub const FRAME_COUNTER: u32 = 0x10FE88;
    pub const STATCURNT_RAW: u32 = 0x10FEDC;
    pub const STATCHANGE_RAW: u32 = 0x10FEDD;
    pub const INT1_SKIP: u32 = 0x10FEE3;
    pub const INT1_FRAME_COUNTER: u32 = 0x10FEE4;
    pub const MESS_BUFFER: u32 = 0x10FF00;
    /// The BIOS's stack top (and the boot SSP).
    pub const STACK: u32 = 0x10F300;
}

const NOP: u16 = 0x4E71;
const RTS: u16 = 0x4E75;
const RTE: u16 = 0x4E73;

fn put16(img: &mut [u8], addr: u32, v: u16) {
    let o = (addr - BASE) as usize;
    img[o..o + 2].copy_from_slice(&v.to_be_bytes());
}

fn put32(img: &mut [u8], addr: u32, v: u32) {
    let o = (addr - BASE) as usize;
    img[o..o + 4].copy_from_slice(&v.to_be_bytes());
}

/// Every address the HLE answers, with the instruction that follows its `NOP`.
pub fn trampolines() -> Vec<(u32, u16)> {
    let mut t = vec![(BOOT, RTS), (SYSTEM_INT1, RTE), (SYSTEM_INT2, RTE)];
    for a in [
        SYSTEM_RETURN,
        SYSTEM_IO,
        CREDIT_CHECK,
        CREDIT_DOWN,
        READ_CALENDAR,
        SETUP_CALENDAR,
        CARD,
        CARD_ERROR,
        HOW_TO_PLAY,
        CHECKSUM_LOOP,
        FIX_CLEAR,
        LSP_1ST,
        MESS_OUT,
        CONTROLLER_SETUP,
    ] {
        t.push((a, RTS));
    }
    t.extend([(VBLANK, RTE), (TIMER, RTE), (IRQ3, RTE), (EXCEPTION, RTE), (UI_WAIT, RTS)]);
    for k in 0..CONT_COUNT {
        t.push((CONT_BASE + 6 * k, RTS));
    }
    t
}

/// Builds the 128 KiB image. `mvs` and `country` fill $C00400/$C00401.
pub fn image(mvs: bool, country: u8) -> Vec<u8> {
    let mut img = vec![0u8; SIZE];
    // the jump table's unlisted slots and the CD-only calls are plain RTS on cart systems
    let mut a = 0xC00480;
    while a <= 0xC006FC {
        put16(&mut img, a, RTS);
        a += 6;
    }
    // vectors: SSP, boot, exceptions, the three autovectored IRQs, the rest
    put32(&mut img, BASE, ram::STACK);
    put32(&mut img, BASE + 4, BOOT);
    for v in 2..64u32 {
        let target = match v {
            25 => VBLANK,
            26 => TIMER,
            27 => IRQ3,
            _ => EXCEPTION,
        };
        put32(&mut img, BASE + 4 * v, target);
    }
    img[0x400] = if mvs { 0x80 } else { 0x00 };
    img[0x401] = country;
    for (addr, next) in trampolines() {
        put16(&mut img, addr, NOP);
        put16(&mut img, addr + 2, next);
        put16(&mut img, addr + 4, NOP);
    }
    // the idle loop: STOP #$2000 / BRA.S -6
    put16(&mut img, IDLE, 0x4E72);
    put16(&mut img, IDLE + 2, 0x2000);
    put16(&mut img, IDLE + 4, 0x60FA);
    img
}

/// What the BIOS is doing between game calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub enum Phase {
    /// Before the boot trampoline ran.
    PowerOn,
    /// A USER command is running in the game.
    User(u8),
    /// The game is playing (PLAYER_START accepted).
    Game,
}

/// Work the HLE resumes when game code it called returns to a continuation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub enum Resume {
    /// Nothing to do: the continuation just returns.
    Nothing,
    /// PLAYER_START returned: deduct credits for the players still flagged.
    AfterPlayerStart,
    /// DEMO_END returned: the BIOS leaves the demo itself (SYSTEM_RETURN's path), dropping
    /// whatever the game was doing.
    AfterDemoEnd,
}

#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub struct Hle {
    pub phase: Phase,
    /// 0 Japan, 1 USA, 2 Europe.
    pub country: u8,
    /// Continuation slots in use.
    pub resume: [Option<Resume>; CONT_COUNT as usize],
    /// Calls the HLE does not implement yet, each logged once (COMPAT).
    pub missing: Vec<u32>,
    /// An exception reached the BIOS's handler (a guest crash): its vector address, once.
    pub crashed: Option<u32>,
    /// `--trace-bios`: every call, for diagnostics.
    pub trace: Option<Vec<String>>,
    /// A system ROM screen in progress (`ui.rs`).
    pub ui: Option<ui::Ui>,
}

impl Hle {
    pub fn new(country: u8) -> Hle {
        Hle {
            phase: Phase::PowerOn,
            country,
            resume: [None; CONT_COUNT as usize],
            missing: Vec::new(),
            crashed: None,
            trace: None,
            ui: None,
        }
    }

    /// Whether `pc` is an HLE trampoline.
    pub fn is_entry(pc: u32) -> bool {
        if !(BASE..BASE + 0x2000).contains(&pc) {
            return false;
        }
        matches!(
            pc,
            BOOT | SYSTEM_INT1
                | SYSTEM_INT2
                | SYSTEM_RETURN
                | SYSTEM_IO
                | CREDIT_CHECK
                | CREDIT_DOWN
                | READ_CALENDAR
                | SETUP_CALENDAR
                | CARD
                | CARD_ERROR
                | HOW_TO_PLAY
                | CHECKSUM_LOOP
                | FIX_CLEAR
                | LSP_1ST
                | MESS_OUT
                | CONTROLLER_SETUP
                | VBLANK
                | TIMER
                | IRQ3
                | EXCEPTION
                | UI_WAIT
        ) || (CONT_BASE..CONT_BASE + 6 * CONT_COUNT).contains(&pc) && (pc - CONT_BASE).is_multiple_of(6)
    }

    fn log(&mut self, s: impl FnOnce() -> String) {
        if let Some(t) = self.trace.as_mut() {
            t.push(s());
        }
    }

    /// Runs the call whose trampoline the 68000 is about to execute.
    pub fn dispatch(&mut self, pc: u32, cpu: &mut M68k, b: &mut Board) {
        self.log(|| format!("{pc:06X} {}", call_name(pc)));
        match pc {
            BOOT => self.boot(cpu, b),
            SYSTEM_RETURN => self.system_return(cpu, b),
            SYSTEM_INT1 => self.system_int1(cpu, b),
            SYSTEM_INT2 => {
                b.lspc.write(0xC, 2, b.clock);
                b.lspc.mode = (b.lspc.mode & 0x00FF) | 0x4000;
            }
            SYSTEM_IO => self.system_io(cpu, b),
            CREDIT_CHECK => calls::credit_check(b),
            CREDIT_DOWN => calls::credit_down(b),
            READ_CALENDAR => calls::read_calendar(b),
            SETUP_CALENDAR => calls::setup_calendar(b),
            FIX_CLEAR => calls::fix_clear(b),
            CARD => {
                let args = (b.read8(ram::CARD_COMMAND), b.read16(ram::CARD_FCB), b.read16(ram::CARD_SUB), b.read16(ram::CARD_SIZE));
                let answer = card::card(b, self.country);
                self.log(|| format!("  card command {} NGH {:04X} sub {:04X} size {} -> {answer:02X}", args.0, args.1, args.2, args.3));
            }
            CARD_ERROR => {
                if let Some(task) = card::card_error(b, self.country) {
                    self.log(|| format!("  screen {task:?}"));
                    self.ui = Some(ui::Ui::open(b, task));
                    Self::push32(cpu, b, UI_WAIT);
                }
            }
            HOW_TO_PLAY => {
                self.ui = Some(ui::Ui::open(b, ui::Task::HowToPlay(howto::HowTo::new())));
                Self::push32(cpu, b, UI_WAIT);
            }
            UI_WAIT => {
                if let Some(mut u) = self.ui.take() {
                    if u.step(b, self.country) {
                        self.ui = Some(u);
                        Self::push32(cpu, b, UI_WAIT);
                    } else {
                        u.close(b);
                    }
                }
            }
            LSP_1ST => calls::lsp_1st(b),
            MESS_OUT => calls::mess_out(b),
            CONTROLLER_SETUP => calls::controller_setup(b),
            VBLANK => self.bios_vblank(cpu, b),
            TIMER => b.lspc.write(0xC, 2, b.clock),
            IRQ3 => b.lspc.write(0xC, 1, b.clock),
            EXCEPTION => {
                if self.crashed.is_none() {
                    self.crashed = Some(cpu.pc);
                }
            }
            p if (CONT_BASE..CONT_BASE + 6 * CONT_COUNT).contains(&p) => {
                let k = ((p - CONT_BASE) / 6) as usize;
                if let Some(r) = self.resume[k].take() {
                    self.resume_after(r, cpu, b);
                }
            }
            _ => {
                if !self.missing.contains(&pc) {
                    self.missing.push(pc);
                }
            }
        }
    }

    fn push32(cpu: &mut M68k, b: &mut Board, v: u32) {
        cpu.a[7] = cpu.a[7].wrapping_sub(4);
        b.write16(cpu.a[7], (v >> 16) as u16);
        b.write16(cpu.a[7] + 2, v as u16);
    }

    /// Calls game routine `addr`; when it returns, `r` runs, then the trampoline's own RTS
    /// returns to whoever called the BIOS.
    fn call_game(&mut self, cpu: &mut M68k, b: &mut Board, addr: u32, r: Resume) {
        let k = self.resume.iter().position(|s| s.is_none()).unwrap_or(0);
        self.resume[k] = Some(r);
        Self::push32(cpu, b, CONT_BASE + 6 * k as u32);
        Self::push32(cpu, b, addr);
    }

    /// Starts USER command `cmd`: a fresh stack, the request byte, and the RTS into $122.
    fn call_user(&mut self, cpu: &mut M68k, b: &mut Board, cmd: u8) {
        self.phase = Phase::User(cmd);
        b.write8(ram::USER_REQUEST, cmd);
        // the game owns VBlank while its USER code runs
        b.write8(ram::SYSTEM_MODE, 0x80);
        // interrupts off: the game enables them when its init is done (a title may rebuild its
        // palette queue first; COMPAT "SR on USER calls")
        cpu.set_sr(0x2700);
        cpu.a[7] = ram::STACK;
        Self::push32(cpu, b, 0x122);
    }

    fn boot(&mut self, cpu: &mut M68k, b: &mut Board) {
        calls::init_hardware(b);
        calls::init_bios_ram(b, self.country);
        let need_init = calls::init_backup_ram(b);
        calls::load_soft_dips(b, self.country, need_init);
        calls::controller_setup(b);
        // the cart takes over: its vectors, its fix ROM (its M1 has run from power-on)
        b.bios_vectors = false;
        b.lspc.board_fix = false;
        // command 0 on AES always, on MVS when the backup RAM has no block for this game
        let first = if !b.mvs || need_init { 0 } else { 2 };
        self.call_user(cpu, b, first);
    }

    fn system_return(&mut self, cpu: &mut M68k, b: &mut Board) {
        let next = match self.phase {
            // after init (and the skipped eye-catcher): the demo
            Phase::User(0) | Phase::User(1) => 2,
            // the demo ended: the title if there are credits (MVS), else the demo again
            Phase::User(2) if b.mvs && calls::credits(b) > 0 => 3,
            // the title or a game ended: back to the demo
            _ => 2,
        };
        self.call_user(cpu, b, next);
    }

    /// The system-mode VBlank: acknowledge, MESS_OUT, SYSTEM_IO.
    fn system_int1(&mut self, cpu: &mut M68k, b: &mut Board) {
        b.lspc.write(0xC, 4, b.clock);
        b.watchdog = 0;
        let c = b.read8(ram::INT1_FRAME_COUNTER);
        b.write8(ram::INT1_FRAME_COUNTER, c.wrapping_add(1));
        if b.read8(ram::INT1_SKIP) == 0 {
            if b.read8(ram::MESS_BUSY) == 0 {
                calls::mess_out(b);
            }
            self.system_io(cpu, b);
        }
    }

    /// The BIOS's own VBlank (while its vector table is in): acknowledge and kick.
    fn bios_vblank(&mut self, _cpu: &mut M68k, b: &mut Board) {
        b.lspc.write(0xC, 4, b.clock);
        b.watchdog = 0;
    }

    fn system_io(&mut self, cpu: &mut M68k, b: &mut Board) {
        calls::read_inputs(b);
        let frame = b.read16(ram::FRAME_COUNTER) as u32 * 0x10000 + b.read16(ram::FRAME_COUNTER + 2) as u32;
        let frame = frame.wrapping_add(1);
        b.write16(ram::FRAME_COUNTER, (frame >> 16) as u16);
        b.write16(ram::FRAME_COUNTER + 2, frame as u16);
        // MVS: coins first (an AES has no coin slot)
        if b.mvs && calls::count_coins(b) {
            // COIN_SOUND, then (in the demo) DEMO_END, after which the BIOS leaves the demo
            if self.phase == Phase::User(2) {
                self.call_game(cpu, b, 0x12E, Resume::AfterDemoEnd);
            }
            self.call_game(cpu, b, 0x134, Resume::Nothing);
            return;
        }
        let pressed = b.read8(ram::STATCHANGE) & 0x05;
        if pressed != 0 && matches!(self.phase, Phase::User(2) | Phase::User(3)) {
            // an MVS starts the players with credits; an AES has none to count, so START starts
            let flags = if b.mvs { calls::start_flags(b, pressed) } else { calls::aes_start_flags(pressed) };
            if flags != 0 {
                b.write8(ram::START_FLAG, flags);
                self.call_game(cpu, b, 0x128, Resume::AfterPlayerStart);
            }
        }
    }

    fn resume_after(&mut self, r: Resume, cpu: &mut M68k, b: &mut Board) {
        match r {
            Resume::Nothing => {}
            Resume::AfterDemoEnd => {
                self.resume = [None; CONT_COUNT as usize];
                self.system_return(cpu, b);
            }
            Resume::AfterPlayerStart => {
                if b.read8(ram::START_FLAG) != 0 {
                    calls::credit_down(b);
                    self.phase = Phase::Game;
                }
            }
        }
    }
}

/// A call's name for traces.
pub fn call_name(pc: u32) -> &'static str {
    match pc {
        BOOT => "BOOT",
        SYSTEM_INT1 => "SYSTEM_INT1",
        SYSTEM_INT2 => "SYSTEM_INT2",
        SYSTEM_RETURN => "SYSTEM_RETURN",
        SYSTEM_IO => "SYSTEM_IO",
        CREDIT_CHECK => "CREDIT_CHECK",
        CREDIT_DOWN => "CREDIT_DOWN",
        READ_CALENDAR => "READ_CALENDAR",
        SETUP_CALENDAR => "SETUP_CALENDAR",
        CARD => "CARD",
        CARD_ERROR => "CARD_ERROR",
        HOW_TO_PLAY => "HOW_TO_PLAY",
        CHECKSUM_LOOP => "CHECKSUM_LOOP",
        FIX_CLEAR => "FIX_CLEAR",
        LSP_1ST => "LSP_1ST",
        MESS_OUT => "MESS_OUT",
        CONTROLLER_SETUP => "CONTROLLER_SETUP",
        VBLANK => "(bios vblank)",
        TIMER => "(bios timer)",
        IRQ3 => "(bios irq3)",
        EXCEPTION => "(exception)",
        _ => "(continuation)",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_layout() {
        let img = image(true, 1);
        assert_eq!(&img[0..8], &[0x00, 0x10, 0xF3, 0x00, 0x00, 0xC0, 0x04, 0x02]);
        assert_eq!(img[0x400], 0x80);
        assert_eq!(img[0x401], 1);
        assert_eq!(&img[0x444..0x448], &[0x4E, 0x71, 0x4E, 0x75], "SYSTEM_RETURN: NOP; RTS");
        assert_eq!(&img[0x438..0x43C], &[0x4E, 0x71, 0x4E, 0x73], "SYSTEM_INT1: NOP; RTE");
        assert_eq!(&img[0x480..0x482], &[0x4E, 0x75], "unlisted slots: RTS");
        // the VBlank vector (level 1 autovector, $64)
        assert_eq!(u32::from_be_bytes(img[0x64..0x68].try_into().unwrap()), VBLANK);
        for (a, _) in trampolines() {
            assert!(Hle::is_entry(a), "{a:06X}");
            assert!(!Hle::is_entry(a + 2));
        }
    }
}

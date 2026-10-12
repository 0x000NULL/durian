//! The system ROM's own screens (docs/HLE-BIOS.md "BIOS screens"): CARD_ERROR's messages, the
//! home system's format question and the full-card delete menu (wiki "CARD ERROR"), and
//! HOW_TO_PLAY (`howto.rs`).
//!
//! A screen runs inside the game's call: the call returns into the `UI_WAIT` trampoline
//! (`NOP; RTS`), whose dispatch steps the screen and pushes `UI_WAIT` again until the screen is
//! done; then its `RTS` returns to the game. The 68000 keeps running the game's interrupts, and
//! the screen kicks the watchdog every frame, as the system ROM's own wait loops must.
//!
//! A screen draws on the fix layer from the board's SFIX (the card screens: Durian's opaque font at
//! `video::OPAQUE_FONT` in fix palettes 14 and 15; HOW_TO_PLAY: its own tiles and palettes). It
//! saves the fix map, the 16 fix palettes, the backdrop and the fix switch, and puts them back
//! when it ends, so the game's screen is as it was.

use super::card;
use super::howto::{self, HowTo};
use crate::board::Board;
use crate::input;
use crate::video::OPAQUE_FONT;

/// 68000 cycles a frame (768 a line, 264 lines).
pub const FRAME_CYCLES: u64 = 768 * 264;
/// A message shows this many frames unless a button closes it (3 s).
pub const MESSAGE_FRAMES: u32 = 180;
/// Buttons are ignored for this many frames after a screen opens, so a press already held does
/// not close it.
const SETTLE_FRAMES: u32 = 10;

const FIX_MAP: u16 = 0x7000;
const FIX_WORDS: usize = 40 * 32;
/// Fix palettes: 15 for text, 14 for the highlighted line.
const PAL_TEXT: u16 = 15;
const PAL_HIGHLIGHT: u16 = 14;

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub enum Task {
    /// One of the wiki's messages.
    Message(Message),
    /// An AES asks before it formats (the wiki: "confirmation is required on home systems").
    /// `yes`: the cursor is on YES.
    FormatAsk { yes: bool, fat_error: bool },
    /// The card is full: pick a save to delete, or cancel. `cursor` indexes `entries` (the
    /// directory entries shown) and then CANCEL.
    DeleteMenu { cursor: usize, entries: Vec<usize> },
    /// HOW_TO_PLAY's animation.
    HowToPlay(HowTo),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub enum Message {
    NoData,
    CardError,
    WriteProtected,
}

impl Message {
    pub fn text(self) -> &'static str {
        match self {
            Message::NoData => "NO DATA FOR THIS GAME.",
            Message::CardError => "ERROR ON MEMORY CARD.",
            Message::WriteProtected => "MEMORY CARD WRITE PROTECTED.",
        }
    }
}

/// A screen in progress.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub struct Ui {
    pub task: Task,
    /// Frames shown.
    pub frames: u32,
    last_frame: u64,
    held: u32,
    saved_map: Vec<u16>,
    saved_pal: Vec<u16>,
    saved_board_fix: bool,
}

impl Ui {
    /// Opens `task` over the game's screen.
    pub fn open(b: &mut Board, task: Task) -> Ui {
        let saved_map = (0..FIX_WORDS).map(|i| b.lspc.vram_read(FIX_MAP + i as u16)).collect();
        // the 16 fix palettes, then the backdrop
        let saved_pal = (0..256).chain([0xFFF]).map(|i| b.lspc.palette_read(i)).collect();
        let ui = Ui {
            task,
            frames: 0,
            last_frame: b.clock / FRAME_CYCLES,
            held: b.input,
            saved_map,
            saved_pal,
            saved_board_fix: b.lspc.board_fix,
        };
        b.lspc.board_fix = true;
        if let Task::HowToPlay(h) = &ui.task {
            h.open(b);
        } else {
            // Durian's chrome (docs/branding): Cream on Night, the highlight in Night seed
            for (pal, ink) in [(PAL_TEXT, howto::CREAM), (PAL_HIGHLIGHT, howto::NIGHT_SEED)] {
                b.lspc.palette_write(pal as usize * 16 + 1, ink);
                b.lspc.palette_write(pal as usize * 16 + 15, howto::NIGHT);
            }
            ui.draw(b);
        }
        ui
    }

    /// Puts the game's fix layer back.
    pub fn close(self, b: &mut Board) {
        for (i, &v) in self.saved_map.iter().enumerate() {
            b.lspc.vram_write(FIX_MAP + i as u16, v);
        }
        for (i, &v) in (0..256).chain([0xFFF]).zip(&self.saved_pal) {
            b.lspc.palette_write(i, v);
        }
        b.lspc.board_fix = self.saved_board_fix;
    }

    /// One pass of the wait loop: on a new frame, read the buttons and act. Returns whether the
    /// screen stays open.
    pub fn step(&mut self, b: &mut Board, country: u8) -> bool {
        let frame = b.clock / FRAME_CYCLES;
        if frame == self.last_frame {
            return true;
        }
        self.last_frame = frame;
        self.frames += 1;
        b.watchdog = 0;
        let now = b.input;
        let pressed = now & !self.held;
        self.held = now;
        let pressed = if self.frames < SETTLE_FRAMES { 0 } else { pressed };
        let open = match &mut self.task {
            Task::HowToPlay(h) => return h.step(b) && self.frames < howto::MAX_FRAMES,
            Task::Message(_) => self.frames < MESSAGE_FRAMES && pressed & (input::A | input::B | input::START) == 0,
            Task::FormatAsk { yes, .. } => {
                if pressed & (input::LEFT | input::RIGHT) != 0 {
                    *yes = !*yes;
                }
                if pressed & input::A != 0 {
                    if *yes {
                        card::format(&mut b.card, country);
                        card::card(b, country);
                    }
                    false
                } else {
                    pressed & input::B == 0
                }
            }
            Task::DeleteMenu { cursor, entries } => {
                let n = entries.len() + 1;
                if pressed & input::UP != 0 {
                    *cursor = (*cursor + n - 1) % n;
                }
                if pressed & input::DOWN != 0 {
                    *cursor = (*cursor + 1) % n;
                }
                if pressed & input::B != 0 || (pressed & input::A != 0 && *cursor == entries.len()) {
                    false
                } else if pressed & input::A != 0 {
                    card::delete_entry(&mut b.card, entries[*cursor]);
                    if card::card(b, country) == card::FULL {
                        // still no room: the menu again, without the deleted save
                        *entries = card::saves(&b.card);
                        *cursor = 0;
                        true
                    } else {
                        false
                    }
                } else {
                    true
                }
            }
        };
        if open {
            self.draw(b);
        }
        open
    }

    fn draw(&self, b: &mut Board) {
        // the whole map blank (the SFIX's empty tile), then a box of opaque spaces
        for i in 0..FIX_WORDS {
            b.lspc.vram_write(FIX_MAP + i as u16, 0x0FF);
        }
        let mut lines: Vec<(String, bool)> = Vec::new();
        match &self.task {
            Task::HowToPlay(h) => return h.draw(b),
            Task::Message(m) => lines.push((m.text().into(), false)),
            Task::FormatAsk { yes, fat_error } => {
                lines.push((if *fat_error { "ERROR ON MEMORY CARD." } else { "MEMORY CARD NOT FORMATTED." }.into(), false));
                lines.push(("FORMAT IT?".into(), false));
                lines.push((String::new(), false));
                lines.push((if *yes { "> YES      NO  " } else { "  YES    > NO  " }.into(), true));
            }
            Task::DeleteMenu { cursor, entries } => {
                lines.push(("MEMORY CARD FULL.".into(), false));
                lines.push(("DELETE A SAVE TO MAKE ROOM:".into(), false));
                lines.push((String::new(), false));
                // up to 8 rows around the cursor
                let first = cursor.saturating_sub(7).min(entries.len().saturating_sub(7));
                for (k, &e) in entries.iter().enumerate().skip(first).take(8) {
                    let (sub, ngh, _) = card::entry_of(&b.card, e);
                    let title = card::title_of(&b.card, e);
                    lines.push((format!("{} {:04X}-{:X} {}", if k == *cursor { '>' } else { ' ' }, ngh, sub, title), k == *cursor));
                }
                let on = *cursor == entries.len();
                lines.push((format!("{} CANCEL", if on { '>' } else { ' ' }), on));
            }
        }
        let rows = lines.len() as u16 + 2;
        let top = 15 - rows / 2;
        for row in top..top + rows {
            for col in 2..38u16 {
                b.lspc.vram_write(FIX_MAP + col * 32 + row, (PAL_TEXT << 12) | (OPAQUE_FONT + b' ' as u16));
            }
        }
        for (k, (text, hi)) in lines.iter().enumerate() {
            let text: String = text.chars().take(34).collect();
            let col = 20 - (text.len() as u16).div_ceil(2);
            let pal = if *hi { PAL_HIGHLIGHT } else { PAL_TEXT };
            for (i, ch) in text.bytes().enumerate() {
                let t = OPAQUE_FONT + (ch & 0x7F) as u16;
                b.lspc.vram_write(FIX_MAP + (col + i as u16) * 32 + top + 1 + k as u16, (pal << 12) | t);
            }
        }
    }
}

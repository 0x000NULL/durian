//! HOW_TO_PLAY ($C00474; wiki "HOW TO PLAY"): the system ROM builds a how-to-play screen on the
//! fix layer and animates it from the game's command list at $10F300, one longword a command:
//!
//! - `$000000PP` type 0, loop control: PP < $FF sets the loop counter (the loop starts after it);
//!   $FF counts down and goes back to the loop's start until the counter reaches 0;
//! - `$000001PP` type 1, the joystick arrows lit (bit 0 Up, then anticlockwise: Up-Left, Left,
//!   Down-Left, Down, Down-Right, Right, Up-Right);
//! - `$000002PP` type 2, the buttons lit (bit 0 A, B, C, D);
//! - after type 1 or 2, a null longword and a word: wait that many frames;
//! - any other longword: a pointer to a MESS_OUT command list (the text box's lines), always
//!   followed by a word: wait that many frames;
//! - `$00000000` (where a command is due): the end.
//!
//! The screen is the wiki's tilemap (38 x 14 blocks of 8x16: a page-7 tile over its page-8 twin)
//! with Durian's own tiles (`scripts/make-howto-tiles.py`, SFIX pages 7-8) and colours
//! ([`PALETTES`]). The arrows light by changing palette 0's colours 5-12; a button lights by
//! moving its tiles from palette $A to $B. It runs as a system ROM screen (`ui.rs`): the call
//! returns when the list ends (or after 60 s, a list that never ends).

use super::calls;
use crate::board::Board;

/// The command list.
pub const LIST: u32 = 0x10F300;
/// A list that never ends stops after this many frames (60 s).
pub const MAX_FRAMES: u32 = 3600;

/// The wiki's tilemap: each block's low byte (as `scripts/make-howto-tiles.py`).
pub const TILEMAP: [[u8; 38]; 14] = {
    const R0: [u8; 38] = [0xFF; 38];
    const R1: [u8; 38] = [
        0xFF, 0x00, 0x01, 0x04, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x05, 0x06, 0x07, 0x07,
        0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07, 0x07,
    ];
    const R2: [u8; 38] = [
        0xFF, 0x02, 0x03, 0x08, 0x09, 0x09, 0x09, 0x09, 0x09, 0x09, 0x09, 0x09, 0x09, 0x09, 0x09, 0x09, 0x09, 0x09, 0x09, 0x0A, 0x0B, 0x0B,
        0x0B, 0x0B, 0x0B, 0x0B, 0x0B, 0x0B, 0x0B, 0x0B, 0x0B, 0x0B, 0x0B, 0x0B, 0x0B, 0x0B, 0x0B, 0x0B,
    ];
    const R3: [u8; 38] = [
        0xFF, 0x03, 0x03, 0x0C, 0x0D, 0x0E, 0x0F, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x0F, 0x0F, 0x0F, 0x0F, 0x0F, 0x0F, 0x0F, 0x0F, 0x0F,
        0x0F, 0x0F, 0x0F, 0x0F, 0x0F, 0x0F, 0x0F, 0x0F, 0x0F, 0x0F, 0x0F, 0x0F, 0x0F, 0x63, 0x64, 0x65,
    ];
    const R4: [u8; 38] = [
        0xFF, 0x03, 0x03, 0x0C, 0x5C, 0x5D, 0x5D, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x5D, 0x5D, 0x5D, 0x5D, 0x5D, 0x5D, 0x5D, 0x5D, 0x2C,
        0x2D, 0x2E, 0x2F, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x5D, 0x5D, 0x5D, 0x5D, 0x5D,
    ];
    const R5: [u8; 38] = [
        0xFF, 0x03, 0x03, 0x0C, 0x5D, 0x5D, 0x5D, 0x1C, 0x1D, 0x1E, 0x1F, 0x20, 0x21, 0x5D, 0x5D, 0x5D, 0x5D, 0x5D, 0x38, 0x39, 0x3A, 0x3B,
        0x3C, 0x3D, 0x3E, 0x3F, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x5D, 0x5D, 0x5D, 0x5D, 0x5D,
    ];
    const R6: [u8; 38] = [
        0xFF, 0x03, 0x03, 0x0C, 0x5E, 0x5D, 0x5D, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x5D, 0x5D, 0x5D, 0x5D, 0x5D, 0x47, 0x48, 0x49, 0x4A,
        0x4B, 0x4C, 0x4D, 0x4E, 0x4F, 0x50, 0x51, 0x52, 0x53, 0x54, 0x55, 0x5D, 0x5D, 0x5D, 0x5D, 0x5D,
    ];
    const R7: [u8; 38] = [
        0xFF, 0x03, 0x03, 0x0C, 0x5F, 0x5D, 0x5D, 0x5D, 0x28, 0x29, 0x2A, 0x2B, 0x5D, 0x5D, 0x5D, 0x5D, 0x5D, 0x5D, 0x56, 0x57, 0x58, 0x59,
        0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x59, 0x5A, 0x5B, 0x5D, 0x5D, 0x5D, 0x5D, 0x5D,
    ];
    const R8: [u8; 38] = [
        0xFF, 0x68, 0x69, 0x0C, 0x60, 0x61, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62,
        0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x62, 0x66, 0x67,
    ];
    const R9: [u8; 38] = [
        0xFF, 0x6A, 0x6B, 0x6C, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D,
        0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x6D, 0x76, 0x77, 0x77, 0x77,
    ];
    const fn text_row(a: u8, b: u8, c: u8, d: u8) -> [u8; 38] {
        let mut r = [0x20u8; 38];
        r[0] = 0xFF;
        r[1] = a;
        r[2] = b;
        r[3] = c;
        r[34] = d;
        let mut i = 35;
        while i < 38 {
            r[i] = d + 1;
            i += 1;
        }
        r
    }
    const R13: [u8; 38] = {
        let mut r = [0x75u8; 38];
        r[0] = 0xFF;
        r[1] = 0xFF;
        r[2] = 0xFF;
        r[3] = 0x74;
        r[34] = 0x7E;
        r[35] = 0xFF;
        r[36] = 0xFF;
        r[37] = 0xFF;
        r
    };
    [
        R0,
        R1,
        R2,
        R3,
        R4,
        R5,
        R6,
        R7,
        R8,
        R9,
        text_row(0x03, 0x03, 0x6F, 0x78),
        text_row(0x6E, 0x03, 0x70, 0x7A),
        text_row(0x72, 0x73, 0x71, 0x7C),
        R13,
    ]
};

/// The buttons' tiles (wiki "HOW TO PLAY": the A, B, C and D tiles).
fn button_of(tid: u8) -> Option<usize> {
    match tid {
        0x38..=0x3B | 0x47..=0x4B | 0x56..=0x58 => Some(0),
        0x2C..=0x2F | 0x3C..=0x3E | 0x4C | 0x4D => Some(1),
        0x30..=0x33 | 0x3F..=0x42 | 0x4E..=0x51 => Some(2),
        0x34..=0x37 | 0x43..=0x46 | 0x52..=0x55 => Some(3),
        _ => None,
    }
}

/// Whether block row `by`'s `tid` is the text box's interior (the 8x16 font's spaces).
fn text_space(by: usize, tid: u8) -> bool {
    tid == 0x20 && (10..=12).contains(&by)
}

/// The fix palette of a tile's half (0: its page-7 tile).
fn palette_of(tid: u8, half: usize) -> u16 {
    match tid {
        0x10..=0x15 if half == 0 => 0xD,
        0x10..=0x2B => 0x0,
        0x2C..=0x5B => 0xA,
        0x04..=0x06 | 0x08..=0x0A | 0x6C | 0x6D | 0x6F..=0x71 | 0x74..=0x76 | 0x78 | 0x7A | 0x7C | 0x7E => 0xC,
        _ => 0xD,
    }
}

/// A colour word from 8-bit components (wiki "Colors": 5 bits each, their low bits apart; the
/// dark bit clear).
pub const fn rgb(c: u32) -> u16 {
    let (r, g, b) = ((c >> 19) & 31, (c >> 11) & 31, (c >> 3) & 31);
    (((r & 1) << 14) | ((g & 1) << 13) | ((b & 1) << 12) | ((r >> 1) << 8) | ((g >> 1) << 4) | (b >> 1)) as u16
}

const ARROW_OFF: u16 = rgb(0x203878);
const ARROW_ON: u16 = rgb(0x78C8F8);
/// Durian's chrome colours (docs/branding/README.txt): Night, Cream, Night seed; the sprite's red.
pub const NIGHT: u16 = rgb(0x141414);
pub const CREAM: u16 = rgb(0xEDE6D6);
pub const NIGHT_SEED: u16 = rgb(0xE5483C);
pub const SEED_RED: u16 = rgb(0xD03828);
const BACKDROP: u16 = NIGHT;

/// The screen's fix palettes: (palette, colour, word). The make-howto-tiles.py preview uses the
/// same colours.
pub const PALETTES: [(u16, usize, u16); 27] = [
    // 0: the joystick (5-12, the arrows, are set by the lights)
    (0x0, 1, rgb(0x302820)),
    (0x0, 2, rgb(0x58504A)),
    (0x0, 3, rgb(0x3A3632)),
    (0x0, 4, SEED_RED),
    (0x0, 13, rgb(0xF0E8D8)),
    (0x0, 15, 0x8000),
    // 9: the text box's 8x16 text
    (0x9, 1, CREAM),
    // $A: the buttons, dim; $B: lit
    (0xA, 1, rgb(0x983020)),
    (0xA, 2, rgb(0xA08820)),
    (0xA, 3, rgb(0x307830)),
    (0xA, 4, rgb(0x284890)),
    (0xA, 5, rgb(0x3A3632)),
    (0xA, 6, rgb(0x181410)),
    (0xA, 7, CREAM),
    (0xB, 1, rgb(0xF85840)),
    (0xB, 2, rgb(0xF8E040)),
    (0xB, 3, rgb(0x60E060)),
    (0xB, 4, rgb(0x58A0F8)),
    (0xB, 5, rgb(0x3A3632)),
    (0xB, 6, rgb(0xF8F8F0)),
    (0xB, 7, rgb(0x181410)),
    // $C: the frames
    (0xC, 1, CREAM),
    (0xC, 2, BACKDROP),
    (0xC, 3, rgb(0x181614)),
    // $D: the panel and the background
    (0xD, 1, rgb(0x3A3632)),
    (0xD, 4, rgb(0x181614)),
    (0xF, 15, BACKDROP),
];

/// The screen's state.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub struct HowTo {
    /// The next command.
    pub pc: u32,
    loop_at: u32,
    count: u8,
    /// Frames left to wait.
    wait: u32,
    pub joystick: u8,
    pub buttons: u8,
}

impl HowTo {
    pub fn new() -> HowTo {
        HowTo { pc: LIST, loop_at: LIST, count: 0, wait: 0, joystick: 0, buttons: 0 }
    }

    /// Sets the screen's colours and draws it.
    pub fn open(&self, b: &mut Board) {
        for &(pal, i, c) in PALETTES.iter() {
            b.lspc.palette_write(pal as usize * 16 + i, c);
        }
        b.lspc.palette_write(0xFFF, BACKDROP);
        self.draw(b);
    }

    /// The fix map (Durian's fix layer is 40 x 32; the screen fills the visible 38 x 28) and the
    /// lights.
    pub fn draw(&self, b: &mut Board) {
        for i in 0..40 * 32u16 {
            b.lspc.vram_write(0x7000 + i, 0x0FF);
        }
        for (by, row) in TILEMAP.iter().enumerate() {
            for (bx, &tid) in row.iter().enumerate() {
                let col = bx as u16 + 1;
                let line = 2 + 2 * by as u16;
                let (top, bottom) = if tid == 0xFF {
                    (0x07FF, 0x07FF)
                } else if text_space(by, tid) {
                    (0x9920, 0x9A20)
                } else {
                    let lit = button_of(tid).is_some_and(|k| self.buttons >> k & 1 != 0);
                    let pal = |half| if lit { 0xB } else { palette_of(tid, half) };
                    ((pal(0) << 12) | 0x700 | tid as u16, (pal(1) << 12) | 0x800 | tid as u16)
                };
                b.lspc.vram_write(0x7000 + col * 32 + line, top);
                b.lspc.vram_write(0x7000 + col * 32 + line + 1, bottom);
            }
        }
        self.lights(b);
    }

    /// The lights alone: the buttons' tiles (rows 4-7) and the arrows' colours, leaving the text
    /// box's lines as MESS_OUT wrote them.
    fn refresh(&self, b: &mut Board) {
        for (by, row) in TILEMAP.iter().enumerate().take(8).skip(4) {
            for (bx, &tid) in row.iter().enumerate() {
                let Some(k) = button_of(tid) else { continue };
                let pal = if self.buttons >> k & 1 != 0 { 0xB } else { 0xA };
                let (col, line) = (bx as u16 + 1, 2 + 2 * by as u16);
                b.lspc.vram_write(0x7000 + col * 32 + line, (pal << 12) | 0x700 | tid as u16);
                b.lspc.vram_write(0x7000 + col * 32 + line + 1, (pal << 12) | 0x800 | tid as u16);
            }
        }
        self.lights(b);
    }

    fn lights(&self, b: &mut Board) {
        for k in 0..8 {
            b.lspc.palette_write(5 + k, if self.joystick >> k & 1 != 0 { ARROW_ON } else { ARROW_OFF });
        }
    }

    /// One frame: wait, or run commands up to the next wait. Returns whether the list goes on.
    pub fn step(&mut self, b: &mut Board) -> bool {
        if self.wait > 0 {
            self.wait -= 1;
            return true;
        }
        let read32 = |b: &mut Board, a: u32| (b.read16(a) as u32) << 16 | b.read16(a + 2) as u32;
        for _ in 0..256 {
            let v = read32(b, self.pc);
            self.pc += 4;
            if v == 0 {
                return false;
            }
            if v > 0xFFFF {
                // a text line, then its wait
                calls::mess_out_list(b, v);
                self.wait = b.read16(self.pc) as u32;
                self.pc += 2;
            } else {
                let p = v as u8;
                match (v >> 8) as u8 {
                    0 if p == 0xFF => {
                        self.count = self.count.saturating_sub(1);
                        if self.count > 0 {
                            self.pc = self.loop_at;
                        }
                    }
                    0 => {
                        self.count = p;
                        self.loop_at = self.pc;
                    }
                    1 => self.joystick = p,
                    2 => self.buttons = p & 15,
                    _ => {}
                }
                if matches!(v >> 8, 1 | 2) && read32(b, self.pc) == 0 {
                    self.pc += 4;
                    self.wait = b.read16(self.pc) as u32;
                    self.pc += 2;
                }
            }
            if self.wait > 0 {
                self.refresh(b);
                self.wait -= 1;
                return true;
            }
        }
        self.refresh(b);
        true
    }
}

impl Default for HowTo {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cart;

    fn board() -> Board {
        Board::new(Cart::default(), vec![0; 0x20000], true)
    }

    fn put32(b: &mut Board, a: u32, v: u32) {
        b.write16(a, (v >> 16) as u16);
        b.write16(a + 2, v as u16);
    }

    #[test]
    fn the_wikis_example_blinks_and_ends() {
        let mut b = board();
        // all arrows lit, then 3 times: off 8 frames, on 8 frames; A pressed; end
        let list: [u32; 9] = [0x0000_0200, 0x0000_01FF, 0x0000_0003, 0x0000_0100, 0, 0x0000_01FF, 0, 0x0000_00FF, 0x0000_0201];
        let mut a = LIST;
        for (i, &v) in list.iter().enumerate() {
            put32(&mut b, a, v);
            a += 4;
            // the waits after the null longwords
            if v == 0 && i > 0 {
                b.write16(a, 8);
                a += 2;
            }
        }
        put32(&mut b, a, 0);
        let mut h = HowTo::new();
        h.open(&mut b);
        let mut lit = Vec::new();
        let mut frames = 0;
        while h.step(&mut b) {
            lit.push(h.joystick);
            frames += 1;
            assert!(frames < 200);
        }
        assert_eq!(frames, 3 * 16, "3 blinks of 8 + 8 frames");
        assert_eq!(lit.iter().filter(|&&j| j == 0xFF).count(), 24);
        assert_eq!(h.buttons, 1, "A lit at the end");
        // the list ended on the frame that lit A: show that state to look at it
        h.refresh(&mut b);
        // the screen: tile $7FF on the edge, the joystick's $710 in palette D's upper half
        assert_eq!(b.lspc.vram_read(0x7000 + 32 + 2), 0x07FF);
        assert_eq!(b.lspc.vram_read(0x7000 + 8 * 32 + 2 + 6), 0xD710);
        // A's tiles lit (palette $B), B's dim
        assert_eq!(b.lspc.vram_read(0x7000 + 19 * 32 + 2 + 10), 0xB738);
        assert_eq!(b.lspc.vram_read(0x7000 + 22 * 32 + 2 + 8), 0xA72C);
        // the text box's interior: the 8x16 font's spaces
        assert_eq!(b.lspc.vram_read(0x7000 + 10 * 32 + 22), 0x9920);
    }
}

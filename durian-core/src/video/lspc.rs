//! The LSPC2 (wiki: "LSPC", "VRAM", "Sprites", "Fix layer", "Palettes", "Auto animation",
//! "Timer interrupt", "Display timing", "Sprites per line limit", "Sprite shrinking").
//!
//! VRAM is 64K + 2K words reached through REG_VRAMADDR/RW/MOD. The picture is built a line at a
//! time from the sprite control blocks (SCB1 tile maps at $0000, SCB2 shrink at $8000, SCB3 Y,
//! sticky bit and height at $8200, SCB4 X at $8400), the fix map at $7000, the C and S ROMs and
//! the palette RAM. Choices the documentation leaves open are in COMPAT "LSPC".

use super::{color_rgb, l0};

/// Lines per frame (NTSC) and pixels per line.
pub const LINES: u32 = 264;
pub const LINE_PIXELS: u32 = 384;
/// The raster counter (REG_LSPCMODE bits 7-15) of a frame's first line; it counts $0F8..$1FF.
pub const FIRST_COUNTER: u16 = 0x0F8;
/// The first active line's counter and the number of active lines.
pub const ACTIVE_COUNTER: u16 = 0x110;
pub const ACTIVE_LINES: usize = 224;
/// The line (0-based from the frame's first line) at which VBlank begins: the bottom border.
pub const VBLANK_LINE: u32 = (0x1F0 - FIRST_COUNTER) as u32;
/// Sprites the LSPC scans per frame, and per line.
pub const SPRITES: usize = 381;
pub const SPRITES_PER_LINE: usize = 96;
pub const W: usize = 320;

/// Pending interrupt bits (REG_IRQACK's order).
pub const IRQ_RESET: u8 = 1;
pub const IRQ_TIMER: u8 = 2;
pub const IRQ_VBLANK: u8 = 4;

/// The horizontal shrink masks (wiki "Sprite shrinking"): bit 15 - j set = pixel j drawn.
const HSHRINK: [u16; 16] = {
    const ROWS: [[u8; 16]; 16] = [
        [0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0],
        [0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0],
        [0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0],
        [0, 0, 1, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0],
        [0, 0, 1, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 0],
        [0, 0, 1, 0, 1, 0, 1, 0, 1, 0, 0, 0, 1, 0, 1, 0],
        [0, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0],
        [1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0],
        [1, 0, 1, 0, 1, 0, 1, 0, 1, 1, 1, 0, 1, 0, 1, 0],
        [1, 0, 1, 1, 1, 0, 1, 0, 1, 1, 1, 0, 1, 0, 1, 0],
        [1, 0, 1, 1, 1, 0, 1, 0, 1, 1, 1, 0, 1, 0, 1, 1],
        [1, 0, 1, 1, 1, 0, 1, 1, 1, 1, 1, 0, 1, 0, 1, 1],
        [1, 0, 1, 1, 1, 0, 1, 1, 1, 1, 1, 0, 1, 1, 1, 1],
        [1, 1, 1, 1, 1, 0, 1, 1, 1, 1, 1, 0, 1, 1, 1, 1],
        [1, 1, 1, 1, 1, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
        [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
    ];
    let mut out = [0u16; 16];
    let mut h = 0;
    while h < 16 {
        let mut j = 0;
        while j < 16 {
            if ROWS[h][j] != 0 {
                out[h] |= 1 << (15 - j);
            }
            j += 1;
        }
        h += 1;
    }
    out
};

/// 68000 cycles in one pixel clock: the timer counts 6 MHz pixels (wiki "Timer interrupt"), the
/// 68000 runs at 12 MHz.
pub const CYCLES_PER_PIXEL: u64 = 2;

/// No sprite pixel in the line buffer (the backdrop shows).
const EMPTY: u16 = 0xFFFF;

#[cfg_attr(feature = "savestate", derive(serde::Serialize, serde::Deserialize))]
pub struct Lspc {
    /// $0000-$7FFF (slow) and $8000-$87FF (fast); the fast zone mirrors every 2K words.
    pub vram: Box<[u16]>,
    pub addr: u16,
    pub modulo: u16,
    /// The last value written to REG_LSPCMODE.
    pub mode: u16,
    pub timer_reload: u32,
    /// The 68000 clock at which the timer reaches 0 (its value + 1 pixels after its reload);
    /// `None` while stopped. The machine checks it before every instruction, so the IRQ comes
    /// at its pixel, mid-line.
    pub timer_due: Option<u64>,
    pub anim_timer: u8,
    pub anim_counter: u8,
    /// REG_IRQACK-ordered pending bits.
    pub irq: u8,
    /// Palette RAM: 2 banks x 256 palettes x 16 colours.
    pub palettes: Box<[u16]>,
    pub pal_bank: usize,
    /// REG_SHADOW: darken the output.
    pub shadow: bool,
    /// REG_BRDFIX: the fix layer reads Durian's SFIX font instead of the cart's S ROM.
    pub board_fix: bool,
    /// The line being drawn (0-based from the frame's first line).
    pub line: u32,
    #[cfg_attr(feature = "savestate", serde(skip, default = "rgb_default"))]
    rgb: Box<[u32]>,
    #[cfg_attr(feature = "savestate", serde(skip, default = "l0::build"))]
    l0: Box<[u8; 0x10000]>,
    /// The sprite lists of the next two lines (by line parity): a count, then sprite numbers.
    /// Mid-frame only: a frame boundary leaves none pending, so states skip them.
    #[cfg_attr(feature = "savestate", serde(skip, default = "lists_default"))]
    lists: Box<[[u16; 1 + SPRITES_PER_LINE]; 2]>,
    /// The two line buffers (by line parity, 512 pixels each): one being drawn, one shown.
    #[cfg_attr(feature = "savestate", serde(skip, default = "sprbuf_default"))]
    sprbuf: Box<[u16]>,
}

#[cfg(feature = "savestate")]
fn rgb_default() -> Box<[u32]> {
    vec![0; 8192].into_boxed_slice()
}

#[cfg(feature = "savestate")]
fn lists_default() -> Box<[[u16; 1 + SPRITES_PER_LINE]; 2]> {
    Box::new([[0; 1 + SPRITES_PER_LINE]; 2])
}

#[cfg(feature = "savestate")]
fn sprbuf_default() -> Box<[u16]> {
    vec![EMPTY; 1024].into_boxed_slice()
}

impl Default for Lspc {
    fn default() -> Self {
        Self::new()
    }
}

/// A sprite's resolved position for the line being drawn.
#[derive(Clone, Copy, Default)]
struct Placed {
    x: u16,
    y: u16,
    height: u16,
    vshrink: u8,
}

impl Lspc {
    pub fn new() -> Lspc {
        let mut l = Lspc {
            vram: vec![0; 0x10000].into_boxed_slice(),
            addr: 0,
            modulo: 0,
            mode: 0,
            timer_reload: 0,
            timer_due: None,
            anim_timer: 0,
            anim_counter: 0,
            irq: 0,
            palettes: vec![0; 8192].into_boxed_slice(),
            pal_bank: 0,
            shadow: false,
            board_fix: false,
            line: 0,
            rgb: vec![0; 8192].into_boxed_slice(),
            l0: l0::build(),
            lists: Box::new([[0; 1 + SPRITES_PER_LINE]; 2]),
            sprbuf: vec![EMPTY; 1024].into_boxed_slice(),
        };
        l.refresh_rgb();
        l
    }

    /// Recomputes the RGB cache (after a state load).
    pub fn refresh_rgb(&mut self) {
        for i in 0..8192 {
            self.rgb[i] = color_rgb(self.palettes[i]);
        }
    }

    fn vram_index(a: u16) -> usize {
        if a & 0x8000 != 0 { 0x8000 | (a as usize & 0x7FF) } else { a as usize }
    }

    pub fn vram_read(&self, a: u16) -> u16 {
        self.vram[Self::vram_index(a)]
    }

    pub fn vram_write(&mut self, a: u16, v: u16) {
        self.vram[Self::vram_index(a)] = v;
    }

    /// The raster counter (REG_LSPCMODE bits 7-15) for the current line.
    pub fn counter(&self) -> u16 {
        FIRST_COUNTER + self.line as u16
    }

    /// A word read of $3C0000 + `reg` (reg = 0, 2 ... 14; the odd registers mirror the first four).
    pub fn read(&self, reg: u32) -> u16 {
        match reg & 0x6 {
            0 | 2 => self.vram_read(self.addr),
            4 => self.modulo,
            _ => (self.counter() << 7) | (self.anim_counter as u16 & 7),
        }
    }

    /// The timer's period in 68000 cycles: its reload value + 1 pixels.
    fn timer_period(&self) -> u64 {
        (self.timer_reload as u64 + 1) * CYCLES_PER_PIXEL
    }

    /// A word write to $3C0000 + `reg` at 68000 clock `now`.
    pub fn write(&mut self, reg: u32, v: u16, now: u64) {
        match reg & 0xE {
            0x0 => self.addr = v,
            0x2 => {
                self.vram_write(self.addr, v);
                // the modulo stays within the address's zone (wiki "VRAM")
                self.addr = (self.addr & 0x8000) | (self.addr.wrapping_add(self.modulo) & 0x7FFF);
            }
            0x4 => self.modulo = v,
            0x6 => self.mode = v,
            0x8 => self.timer_reload = (self.timer_reload & 0xFFFF) | (v as u32) << 16,
            0xA => {
                self.timer_reload = (self.timer_reload & 0xFFFF_0000) | v as u32;
                if self.mode & 0x20 != 0 {
                    self.timer_due = Some(now + self.timer_period());
                }
            }
            0xC => self.irq &= !(v as u8 & 7),
            _ => {} // REG_TIMERSTOP: PAL only
        }
    }

    /// A palette RAM word write (`index` 0..4095 in the current bank).
    pub fn palette_write(&mut self, index: usize, v: u16) {
        let i = self.pal_bank * 4096 + (index & 0xFFF);
        self.palettes[i] = v;
        self.rgb[i] = color_rgb(v);
    }

    pub fn palette_read(&self, index: usize) -> u16 {
        self.palettes[self.pal_bank * 4096 + (index & 0xFFF)]
    }

    /// The highest pending interrupt level that is enabled (3 reset, 2 timer, 1 VBlank), or 0.
    pub fn irq_level(&self) -> u8 {
        if self.irq & IRQ_RESET != 0 {
            3
        } else if self.irq & IRQ_TIMER != 0 {
            2
        } else if self.irq & IRQ_VBLANK != 0 {
            1
        } else {
            0
        }
    }

    /// Runs the timer up to 68000 clock `now`: each time it reaches 0 it raises the timer IRQ
    /// (when enabled) and reloads in repeat mode, else stops.
    pub fn run_timer_to(&mut self, now: u64) {
        while let Some(due) = self.timer_due {
            if due > now {
                return;
            }
            if self.mode & 0x10 != 0 {
                self.irq |= IRQ_TIMER;
            }
            self.timer_due = if self.mode & 0x80 != 0 { Some(due + self.timer_period()) } else { None };
        }
    }

    /// The start of VBlank (the bottom border): the VBlank IRQ, the frame-start timer reload and
    /// the auto-animation tick.
    /// `now` is the line's start on the 68000 clock.
    pub fn vblank(&mut self, now: u64) {
        self.irq |= IRQ_VBLANK;
        if self.mode & 0x40 != 0 {
            self.timer_due = Some(now + self.timer_period());
        }
        if self.anim_timer == 0 {
            self.anim_timer = (self.mode >> 8) as u8;
            self.anim_counter = self.anim_counter.wrapping_add(1) & 7;
        } else {
            self.anim_timer -= 1;
        }
    }

    /// Draws active line `v` (0..224) into `out` (320 pixels, 0RGB) in one go: the sprite list,
    /// the sprites and the output all from the state now (tests and redraws; the machine runs
    /// the three steps on their own lines: `parse`, `render_sprites`, `output`).
    /// `c` is the sprite ROM (pair-interleaved), `s` the fix ROM in use.
    pub fn render_line(&mut self, v: usize, out: &mut [u32], c: &[u8], s: &[u8]) {
        self.parse(v);
        self.render_sprites(v, c);
        self.output(v, out, s);
    }

    /// Every sprite's position this line would use, sticky chains resolved, and its shrunk
    /// width (horizontal shrink + 1).
    fn placements(&self, out: &mut [(Placed, u16); SPRITES]) {
        let mut placed = Placed::default();
        let mut prev_width = 16u16;
        for (i, slot) in out.iter_mut().enumerate() {
            let scb2 = self.vram[0x8000 + i];
            let scb3 = self.vram[0x8200 + i];
            if scb3 & 0x40 != 0 && i > 0 {
                // sticky: right of the previous sprite (its shrunk width), its Y, height and
                // vertical shrink
                placed.x = (placed.x + prev_width) & 0x1FF;
            } else {
                placed = Placed { x: self.vram[0x8400 + i] >> 7, y: scb3 >> 7, height: scb3 & 0x3F, vshrink: scb2 as u8 };
            }
            prev_width = ((scb2 >> 8) & 0xF) + 1;
            *slot = (placed, prev_width);
        }
    }

    /// The line within a sprite's 512-line window for active line `v`: Y counts up from 496 at
    /// the top border, and sprite lines count from the top border, 16 lines above the first
    /// active line.
    fn window_line(placed: &Placed, v: usize) -> u16 {
        ((v + 16) as u16 + placed.y + 16) & 0x1FF
    }

    /// The parse for active line `v` (wiki "Rendering logic": two lines ahead): the sprites, in
    /// VRAM order, whose window covers the line, at most 96 (the later ones are skipped, wiki
    /// "Sprites per line limit").
    pub fn parse(&mut self, v: usize) {
        let mut placed = [(Placed::default(), 0u16); SPRITES];
        self.placements(&mut placed);
        let list = &mut self.lists[v & 1];
        let mut n = 0;
        for (i, (p, _)) in placed.iter().enumerate() {
            if p.height == 0 {
                continue;
            }
            let rows = if p.height >= 32 { 512 } else { p.height * 16 };
            if Self::window_line(p, v) < rows {
                list[1 + n] = i as u16;
                n += 1;
                if n == SPRITES_PER_LINE {
                    break;
                }
            }
        }
        list[0] = n as u16;
    }

    /// Draws the sprites `parse` listed for active line `v` into its line buffer (wiki: the line
    /// before it is shown), from their attributes now. A sprite moved since the parse is drawn
    /// where it is now, at the row the line falls on.
    pub fn render_sprites(&mut self, v: usize, c: &[u8]) {
        let mut placed = [(Placed::default(), 0u16); SPRITES];
        self.placements(&mut placed);
        let buf = &mut self.sprbuf[(v & 1) * 512..][..512];
        buf[..W].fill(EMPTY);
        let c_tiles = c.len() / 128;
        if c_tiles == 0 {
            return;
        }
        let anim_off = self.mode & 0x08 != 0;
        let list = &self.lists[v & 1];
        for &i in &list[1..1 + list[0] as usize] {
            let i = i as usize;
            let (p, width) = placed[i];
            let hshrink = (width - 1) as usize;
            let n = Self::window_line(&p, v);
            let z = p.vshrink as usize;
            let (tile_idx, row) = if n < 256 {
                let e = self.l0[z * 256 + n as usize];
                ((e >> 4) as usize, (e & 0xF) as usize)
            } else {
                let e = self.l0[z * 256 + (!n as usize & 0xFF)];
                (((e >> 4) ^ 0x1F) as usize, ((e & 0xF) ^ 0xF) as usize)
            };
            let lo = self.vram[i * 64 + tile_idx * 2];
            let attr = self.vram[i * 64 + tile_idx * 2 + 1];
            let mut tile = lo as usize | ((attr as usize >> 4) & 0xF) << 16;
            if !anim_off {
                if attr & 0x8 != 0 {
                    tile = (tile & !7) | (self.anim_counter as usize & 7);
                } else if attr & 0x4 != 0 {
                    tile = (tile & !3) | (self.anim_counter as usize & 3);
                }
            }
            let tile = tile % c_tiles;
            let row = if attr & 2 != 0 { row ^ 15 } else { row };
            let pal = (attr >> 8) << 4;
            let pixels = sprite_row(c, tile, row);
            let hflip = attr & 1 != 0;
            let mask = HSHRINK[hshrink];
            let mut x = p.x as usize;
            for j in 0..16 {
                if mask & (1 << (15 - j)) == 0 {
                    continue;
                }
                let px = pixels[if hflip { 15 - j } else { j }];
                if px != 0 && x < W {
                    buf[x] = pal | px as u16;
                }
                x = (x + 1) & 0x1FF;
            }
        }
    }

    /// Shows active line `v`: its line buffer, then the fix layer over it, drawn now from the fix
    /// map (in real time, wiki "Rendering logic"), through the palettes as they are now.
    pub fn output(&mut self, v: usize, out: &mut [u32], s: &[u8]) {
        let buf = &mut self.sprbuf[(v & 1) * 512..][..512];
        // the fix layer, over everything: column-major map, 8 x 8 tiles, palettes 0-15
        let fy = v + 16;
        let (frow, fline) = (fy >> 3, fy & 7);
        let s_tiles = s.len() / 32;
        if s_tiles > 0 {
            for col in 0..40 {
                let e = self.vram[0x7000 + col * 32 + frow];
                let base = (e as usize & 0xFFF) % s_tiles * 32;
                let pal = (e >> 12) << 4;
                for px in 0..8 {
                    let half = if px < 4 { 16 } else { 0 };
                    let b = s[base + half + ((px >> 1) & 1) * 8 + fline];
                    let ci = if px & 1 == 0 { b & 0xF } else { b >> 4 };
                    if ci != 0 {
                        buf[col * 8 + px] = pal | ci as u16;
                    }
                }
            }
        }
        let bank = self.pal_bank * 4096;
        let backdrop = self.rgb[bank + 0xFFF];
        for (o, &p) in out[..W].iter_mut().zip(buf[..W].iter()) {
            *o = if p == EMPTY { backdrop } else { self.rgb[bank + p as usize] };
        }
        if self.shadow {
            for o in &mut out[..W] {
                // REG_SHADOW: half intensity (COMPAT "LSPC": the DAC's exact drop is not documented)
                *o = (*o >> 1) & 0x7F7F7F;
            }
        }
    }
}

/// One 16-pixel row of sprite tile `tile` (wiki "Sprite graphics format"): colour indices,
/// left to right. Blocks: 0 top-right, 1 bottom-right, 2 top-left, 3 bottom-left; each 8-pixel
/// row holds planes 0/1 in the odd chip and 2/3 in the even chip; the leftmost pixel is bit 0.
#[inline]
fn sprite_row(c: &[u8], tile: usize, row: usize) -> [u8; 16] {
    let mut out = [0u8; 16];
    let base = tile * 128;
    for (half, x0) in [(2usize, 0usize), (0, 8)] {
        let block = half + (row >> 3);
        let k = base + (block * 16 + (row & 7) * 2) * 2;
        let (p0, p2, p1, p3) = (c[k], c[k + 1], c[k + 2], c[k + 3]);
        for b in 0..8 {
            out[x0 + b] = ((p0 >> b) & 1) | ((p1 >> b) & 1) << 1 | ((p2 >> b) & 1) << 2 | ((p3 >> b) & 1) << 3;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A C ROM holding one 16x16 tile (index 1) whose pixel (x, y) has colour (x + y) & 15 | 1.
    fn c_rom() -> Vec<u8> {
        let mut c = vec![0u8; 256];
        for y in 0..16 {
            for x in 0..16 {
                let ci = (((x + y) & 15) | 1) as u8;
                let block = if x < 8 { 2 } else { 0 } + (y >> 3);
                let k = 128 + (block * 16 + (y & 7) * 2) * 2;
                let b = x & 7;
                c[k] |= (ci & 1) << b;
                c[k + 2] |= ((ci >> 1) & 1) << b;
                c[k + 1] |= ((ci >> 2) & 1) << b;
                c[k + 3] |= ((ci >> 3) & 1) << b;
            }
        }
        c
    }

    fn sprite(l: &mut Lspc, i: usize, x: u16, screen_y: i32, height: u16, tile: u16, attr: u16) {
        for t in 0..32 {
            l.vram[i * 64 + t * 2] = tile;
            l.vram[i * 64 + t * 2 + 1] = attr;
        }
        l.vram[0x8000 + i] = 0x0FFF;
        // the Y field puts the sprite's first line at active line screen_y
        let yf = (496 - 16 - screen_y).rem_euclid(512) as u16;
        l.vram[0x8200 + i] = yf << 7 | height;
        l.vram[0x8400 + i] = x << 7;
    }

    fn setup() -> (Lspc, Vec<u8>) {
        let mut l = Lspc::new();
        for ci in 0..16 {
            l.palette_write(16 + ci, 0x0100 * ci as u16); // palette 1: red ramp
        }
        l.palette_write(0xFFF, 0x000F); // backdrop: blue
        (l, c_rom())
    }

    #[test]
    fn colour_words() {
        assert_eq!(color_rgb(0x8000), 0x000000);
        assert_eq!(color_rgb(0x7FFF), 0xFFFFFF);
        assert_eq!(color_rgb(0x0F00) >> 16, 0xF7); // red 11110 + NOT dark = 61/63
    }

    #[test]
    fn sprite_pixels_flip_and_backdrop() {
        let (mut l, c) = setup();
        sprite(&mut l, 1, 10, 20, 1, 1, 0x0100);
        let mut out = [0u32; 320];
        l.render_line(20, &mut out, &c, &[]);
        assert_eq!(out[9], color_rgb(0x000F), "backdrop left of the sprite");
        for x in 0..16 {
            assert_eq!(out[10 + x], color_rgb(0x0100 * ((x as u16 & 15) | 1)), "x {x}");
        }
        assert_eq!(out[26], color_rgb(0x000F));
        // hflip
        l.vram[64 + 1] = 0x0101;
        l.render_line(20, &mut out, &c, &[]);
        assert_eq!(out[10], color_rgb(0x0100 * 15));
        // line 5 of the tile, vflip: row 10
        l.vram[64 + 1] = 0x0102;
        l.render_line(25, &mut out, &c, &[]);
        assert_eq!(out[10], color_rgb(0x0100 * ((10 & 15) | 1)));
        // above and below the 1-tile sprite: backdrop
        l.render_line(19, &mut out, &c, &[]);
        assert_eq!(out[10], color_rgb(0x000F));
        l.render_line(36, &mut out, &c, &[]);
        assert_eq!(out[10], color_rgb(0x000F));
    }

    #[test]
    fn sticky_chains_and_priority() {
        let (mut l, c) = setup();
        sprite(&mut l, 1, 100, 50, 2, 1, 0x0100);
        sprite(&mut l, 2, 0, 0, 0, 1, 0x0100);
        l.vram[0x8200 + 2] = 0x40; // sticky: follows sprite 1
        let mut out = [0u32; 320];
        l.render_line(60, &mut out, &c, &[]);
        let row = (60 - 50) as u16;
        assert_eq!(out[116], color_rgb(0x0100 * ((row & 15) | 1)));
        // a later sprite covers an earlier one
        sprite(&mut l, 3, 100, 50, 1, 1, 0x0101);
        l.render_line(50, &mut out, &c, &[]);
        assert_eq!(out[100], color_rgb(0x0100 * 15));
    }

    #[test]
    fn horizontal_shrink_and_line_limit() {
        let (mut l, c) = setup();
        sprite(&mut l, 1, 0, 10, 1, 1, 0x0100);
        l.vram[0x8001] = 0x00FF; // hshrink 0: one pixel, source column 8
        let mut out = [0u32; 320];
        l.render_line(10, &mut out, &c, &[]);
        assert_eq!(out[0], color_rgb(0x0100 * 9));
        assert_eq!(out[1], color_rgb(0x000F));
        // 97 sprites on one line: the 97th is skipped
        let (mut l, c) = setup();
        for i in 1..=97 {
            sprite(&mut l, i, 300, 10, 1, 1, 0x0100);
        }
        l.vram[0x8400 + 97] = 0; // the 97th sits alone at x 0
        l.render_line(10, &mut out, &c, &[]);
        assert_eq!(out[0], color_rgb(0x000F));
        l.vram[0x8200 + 50] = 0; // free a slot
        l.render_line(10, &mut out, &c, &[]);
        assert_eq!(out[0], color_rgb(0x0100));
        // a sprite shrunk to one pixel still costs its 16 (wiki "Sprites per line limit"): 96
        // of them ahead in VRAM order still push the 97th out
        let (mut l, c) = setup();
        for i in 1..=96 {
            sprite(&mut l, i, 300, 10, 1, 1, 0x0100);
            l.vram[0x8000 + i] = 0x00FF; // hshrink 0
        }
        sprite(&mut l, 97, 0, 10, 1, 1, 0x0100);
        l.render_line(10, &mut out, &c, &[]);
        assert_eq!(out[0], color_rgb(0x000F), "the 97th is skipped behind 96 one-pixel sprites");
    }

    #[test]
    fn vertical_shrink_halves_a_tile() {
        let (mut l, c) = setup();
        sprite(&mut l, 1, 0, 0, 1, 1, 0x0100);
        l.vram[0x8001] = 0x0F7F; // vshrink $7F: 128 of 256 lines, every other one
        let mut out = [0u32; 320];
        let mut rows = Vec::new();
        for v in 0..8 {
            l.render_line(v, &mut out, &c, &[]);
            rows.push(out[0]);
        }
        // source rows kept at $7F within a tile: 8 lines out of 16, in order
        let want: Vec<u32> = (0..16u16).filter(|&r| l0::rank(r as u8) <= 0x7F).map(|r| color_rgb(0x0100 * ((r & 15) | 1))).collect();
        assert_eq!(rows, want);
    }

    #[test]
    fn fix_layer_over_sprites() {
        let (mut l, c) = setup();
        sprite(&mut l, 1, 0, 0, 2, 1, 0x0100);
        l.palette_write(2, 0x7FFF); // fix palette 0, colour 2: white
        // tile 1 of the S ROM: colour 2 at pixel (0, y) and (5, y)
        let mut s = vec![0u8; 64];
        for y in 0..8 {
            s[32 + 16 + y] |= 0x02; // pixel 0: half 1, column 0, low nibble
            s[32 + y] |= 0x20; // pixel 5: half 0, column 0, high nibble
        }
        // map column 0 and 1, row 2 (active line 0)
        l.vram[0x7000 + 2] = 0x0001;
        l.vram[0x7000 + 32 + 2] = 0x0001;
        let mut out = [0u32; 320];
        l.render_line(0, &mut out, &c, &s);
        assert_eq!(out[0], 0xFFFFFF);
        assert_eq!(out[5], 0xFFFFFF);
        assert_eq!(out[8], 0xFFFFFF);
        assert_eq!(out[1], color_rgb(0x0100), "sprite shows through transparent fix pixels");
    }

    #[test]
    fn vram_ports_and_modulo_zone() {
        let mut l = Lspc::new();
        l.write(0, 0x7FFF, 0);
        l.write(4, 1, 0);
        l.write(2, 0xAAAA, 0);
        l.write(2, 0xBBBB, 0);
        assert_eq!(l.vram[0x7FFF], 0xAAAA);
        assert_eq!(l.vram[0x0000], 0xBBBB, "the modulo wraps within the slow zone");
        l.write(0, 0x8000, 0);
        l.write(2, 0x1234, 0);
        assert_eq!(l.read(2), 0x0000, "address moved on");
        l.write(0, 0x8800, 0);
        assert_eq!(l.read(0), 0x1234, "the fast zone mirrors every 2K words");
    }

    #[test]
    fn timer_modes_and_irq_ack() {
        let mut l = Lspc::new();
        l.mode = 0x10 | 0x20 | 0x80; // enable, reload on write, repeat
        l.write(0x8, 0, 0);
        l.write(0xA, 383, 1000); // one line: 384 pixels, 768 cycles from now
        l.run_timer_to(1000 + 767);
        assert_eq!(l.irq, 0);
        l.run_timer_to(1000 + 768);
        assert_eq!(l.irq, IRQ_TIMER, "at its pixel");
        assert_eq!(l.irq_level(), 2);
        l.write(0xC, 2, 1800);
        assert_eq!(l.irq, 0);
        l.run_timer_to(1000 + 2 * 768);
        assert_eq!(l.irq, IRQ_TIMER, "repeat mode reloads from the expiry, not from the ack");
        l.vblank(2000);
        assert_eq!(l.irq_level(), 2, "timer outranks VBlank");
        l.write(0xC, 7, 2000);
        assert_eq!(l.irq_level(), 0);
        // one-shot: no reload
        l.mode = 0x10 | 0x20;
        l.write(0xA, 9, 5000);
        l.run_timer_to(6000);
        assert_eq!((l.irq, l.timer_due), (IRQ_TIMER, None));
        // frame-start reload at VBlank
        l.write(0xC, 7, 6000);
        l.mode = 0x10 | 0x40;
        l.vblank(10_000);
        assert_eq!(l.timer_due, Some(10_000 + 20));
    }

    #[test]
    fn auto_animation() {
        let mut l = Lspc::new();
        l.mode = 0x0200; // tick every 3 frames
        let mut counts = Vec::new();
        for _ in 0..7 {
            l.vblank(0);
            counts.push(l.anim_counter);
        }
        assert_eq!(counts, [1, 1, 1, 2, 2, 2, 3]);
        assert_eq!(l.read(6) & 7, 3);
    }
}

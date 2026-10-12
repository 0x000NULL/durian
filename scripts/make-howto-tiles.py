#!/usr/bin/env python3
"""Durian's HOW_TO_PLAY screen (MIT, drawn for Durian): the SFIX tiles of pages 7 and 8.

The wiki ("HOW TO PLAY") gives the screen's tilemap: 38 x 14 blocks of 8x16, each block a page-7
tile over the page-8 tile of the same low byte, and which palette each group of tiles uses
(the joystick 0, the buttons A dim / B lit, the frames C, the rest D; the text box's interior is
the 8x16 font's spaces, palette 9; the black edge is tile $7FF). It does not give the art, so this
draws Durian's own: a panel with a joystick ring (its 8 arrows in palette 0 colours 5-12, Up then
anticlockwise) and the four buttons in the Neo Geo arc, a header bar and a text box. The same
tilemap is `durian-core/src/bios/howto.rs` (TILEMAP), and the palettes' colours are its PALETTES.

Writes durian-core/src/video/howto.bin: page 7 then page 8 (256 tiles of 32 bytes each, 16 KB)
in the dev wiki's fix tile format (as scripts/make-font.py). A repeated tile id must draw the
same everywhere; the script refuses to write otherwise.

    python scripts/make-howto-tiles.py [--check] [--png preview.png]
"""
import os, struct, sys, zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "durian-core", "src", "video", "howto.bin")
FONT = os.path.join(ROOT, "durian-core", "src", "video", "font.bin")

# The wiki's tilemap: the low byte of each 8x16 block, 14 rows of 38 (screen columns 1-38).
TILEMAP = """
FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF FF
FF 00 01 04 05 05 05 05 05 05 05 05 05 05 05 05 05 05 05 06 07 07 07 07 07 07 07 07 07 07 07 07 07 07 07 07 07 07
FF 02 03 08 09 09 09 09 09 09 09 09 09 09 09 09 09 09 09 0A 0B 0B 0B 0B 0B 0B 0B 0B 0B 0B 0B 0B 0B 0B 0B 0B 0B 0B
FF 03 03 0C 0D 0E 0F 10 11 12 13 14 15 0F 0F 0F 0F 0F 0F 0F 0F 0F 0F 0F 0F 0F 0F 0F 0F 0F 0F 0F 0F 0F 0F 63 64 65
FF 03 03 0C 5C 5D 5D 16 17 18 19 1A 1B 5D 5D 5D 5D 5D 5D 5D 5D 2C 2D 2E 2F 30 31 32 33 34 35 36 37 5D 5D 5D 5D 5D
FF 03 03 0C 5D 5D 5D 1C 1D 1E 1F 20 21 5D 5D 5D 5D 5D 38 39 3A 3B 3C 3D 3E 3F 40 41 42 43 44 45 46 5D 5D 5D 5D 5D
FF 03 03 0C 5E 5D 5D 22 23 24 25 26 27 5D 5D 5D 5D 5D 47 48 49 4A 4B 4C 4D 4E 4F 50 51 52 53 54 55 5D 5D 5D 5D 5D
FF 03 03 0C 5F 5D 5D 5D 28 29 2A 2B 5D 5D 5D 5D 5D 5D 56 57 58 59 59 59 59 59 59 59 59 59 59 5A 5B 5D 5D 5D 5D 5D
FF 68 69 0C 60 61 62 62 62 62 62 62 62 62 62 62 62 62 62 62 62 62 62 62 62 62 62 62 62 62 62 62 62 62 62 62 66 67
FF 6A 6B 6C 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 6D 76 77 77 77
FF 03 03 6F 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 78 79 79 79
FF 6E 03 70 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7A 7B 7B 7B
FF 72 73 71 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 20 7C 7D 7D 7D
FF FF FF 74 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 7E FF FF FF
"""
MAP = [[int(v, 16) for v in row.split()] for row in TILEMAP.strip().splitlines()]
assert len(MAP) == 14 and all(len(r) == 38 for r in MAP)

FRAMES = {0x04, 0x05, 0x06, 0x08, 0x09, 0x0A, 0x6C, 0x6D, 0x6F, 0x70, 0x71, 0x74, 0x75, 0x76, 0x78, 0x7A, 0x7C, 0x7E}
BUTTONS = {
    "A": set(range(0x38, 0x3C)) | set(range(0x47, 0x4C)) | set(range(0x56, 0x59)),
    "B": set(range(0x2C, 0x30)) | set(range(0x3C, 0x3F)) | {0x4C, 0x4D},
    "C": set(range(0x30, 0x34)) | set(range(0x3F, 0x43)) | set(range(0x4E, 0x52)),
    "D": set(range(0x34, 0x38)) | set(range(0x43, 0x47)) | set(range(0x52, 0x56)),
}


def text_space(by, tid):
    """Whether block row `by`'s `tid` is the text box's interior: the 8x16 font's space (palette
    9, tiles $920/$A20), not a page-7/8 tile. Elsewhere $20 is one of the joystick's tiles."""
    return tid == 0x20 and 10 <= by <= 12


def palette(tid, half):
    """The fix palette of a tile id's half (0 = page 7, the upper 8 lines)."""
    if 0x10 <= tid <= 0x2B:
        return 0xD if (tid <= 0x15 and half == 0) else 0x0
    if 0x2C <= tid <= 0x5B:
        return 0xA
    if tid in FRAMES:
        return 0xC
    return 0xD


# --- colour indices in each palette (their colours: howto.rs PALETTES) ---------------------------
D_PANEL, D_BG = 1, 4
C_LINE, C_FILL, C_BG = 1, 2, 3
J_RING_DARK, J_RING_LIGHT, J_PANEL, J_BALL, J_ARROW0, J_BALL_HI = 1, 2, 3, 4, 5, 13
B_BODY = {"A": 1, "B": 2, "C": 3, "D": 4}
B_PANEL, B_RIM, B_LETTER = 5, 6, 7

JOY = (80, 90)
BUTTON_AT = {"A": (160, 104, 12), "B": (189, 88, 11), "C": (216, 86, 12), "D": (248, 86, 12)}


def font_glyph(ch):
    """The 8x8 glyph of `ch` from font.bin, as rows of booleans."""
    t = open(FONT, "rb").read()[ord(ch) * 32:ord(ch) * 32 + 32]
    rows = []
    for y in range(8):
        row = []
        for x in range(8):
            half = 1 if x < 4 else 0
            col = (x >> 1) & 1
            v = t[(half << 4) | (col << 3) | y]
            row.append(((v >> 4) if x & 1 else (v & 15)) != 0)
        rows.append(row)
    return rows


GLYPHS = {k: font_glyph(k) for k in "ABCD"}


def inside_round_box(x, y, x0, y0, x1, y1, r):
    """Whether (x, y) is in the box x0..x1, y0..y1 (inclusive) with corners of radius r."""
    if not (x0 <= x <= x1 and y0 <= y <= y1):
        return False
    cx = min(max(x, x0 + r), x1 - r)
    cy = min(max(y, y0 + r), y1 - r)
    return (x - cx) ** 2 + (y - cy) ** 2 <= r * r


def frame_pixel(x, y, box):
    x0, y0, x1, y1, r = box
    if not inside_round_box(x, y, x0, y0, x1, y1, r):
        return C_BG
    if not inside_round_box(x, y, x0 + 2, y0 + 2, x1 - 2, y1 - 2, max(r - 2, 0)):
        return C_LINE
    return C_FILL


HEADER = (26, 19, 157, 44, 5)
TEXTBOX = (28, 151, 275, 216, 3)


def joystick_pixel(x, y):
    import math
    dx, dy = x - JOY[0], y - JOY[1]
    d2 = dx * dx + dy * dy
    if d2 <= 6.5 ** 2:
        return J_BALL_HI if (dx + 2) ** 2 + (dy + 2) ** 2 <= 2 * 2 else J_BALL
    # the 8 arrows on the ring: Up, then anticlockwise (screen y grows down)
    for k in range(8):
        a = math.radians(90 + 45 * k)
        ux, uy = math.cos(a), -math.sin(a)
        # along and across the arrow's axis
        along = dx * ux + dy * uy
        across = -dx * uy + dy * ux
        if 13 <= along <= 21 and abs(across) <= (21 - along) * 0.75 + 0.5:
            return J_ARROW0 + k
    if d2 <= 21.5 ** 2:
        return J_RING_LIGHT if d2 <= 18.5 ** 2 else J_RING_DARK
    return J_PANEL


def button_pixel(x, y, tid):
    for name, ids in BUTTONS.items():
        if tid in ids:
            bx, by, r = BUTTON_AT[name]
            dx, dy = x - bx, y - by
            # radii minus half a pixel: no single-pixel bumps on the axes
            if dx * dx + dy * dy > (r - 0.5) ** 2:
                return B_PANEL
            if dx * dx + dy * dy > (r - 2.5) ** 2:
                return B_RIM
            gx, gy = dx + 4, dy + 4
            if 0 <= gx < 8 and 0 <= gy < 8 and GLYPHS[name][gy][gx]:
                return B_LETTER
            return B_BODY[name]
    return B_PANEL


def pixel(x, y):
    """(tile id, half, colour index) of screen pixel (x, y), x 0-303, y 0-223."""
    tid = MAP[y // 16][x // 8]
    half = (y % 16) // 8
    pal = palette(tid, half)
    if tid == 0xFF:
        return tid, half, 15
    if text_space(y // 16, tid):
        return tid, half, 0
    if pal == 0xC:
        return tid, half, frame_pixel(x, y, HEADER if y < 48 else TEXTBOX)
    if pal == 0x0:
        return tid, half, joystick_pixel(x, y)
    if pal == 0xA:
        return tid, half, button_pixel(x, y, tid)
    return tid, half, D_PANEL if (x >= 24 and 48 <= y < 144) else D_BG


def encode(rows):
    out = bytearray(32)
    for y, row in enumerate(rows):
        for x, v in enumerate(row):
            half = 1 if x < 4 else 0
            col = (x >> 1) & 1
            out[(half << 4) | (col << 3) | y] |= (v & 15) << (4 if x & 1 else 0)
    return bytes(out)


def build():
    tiles = {}  # (page, low byte) -> 8 rows
    bad = []
    for by in range(14):
        for bx in range(38):
            for half in range(2):
                rows = [[pixel(bx * 8 + x, by * 16 + half * 8 + y)[2] for x in range(8)] for y in range(8)]
                tid = MAP[by][bx]
                if tid == 0xFF or text_space(by, tid):
                    continue
                key = (7 + half, tid)
                if key in tiles and tiles[key] != rows:
                    bad.append(f"${key[0]}{tid:02X} at block {bx + 1},{by}")
                tiles.setdefault(key, rows)
    if bad:
        sys.exit("tiles drawn differently at their repeats: " + ", ".join(bad[:12]))
    black = [[15] * 8 for _ in range(8)]
    tiles[(7, 0xFF)] = black
    tiles[(8, 0xFF)] = black
    data = bytearray(2 * 256 * 32)
    for (page, tid), rows in tiles.items():
        at = ((page - 7) * 256 + tid) * 32
        data[at:at + 32] = encode(rows)
    return bytes(data)


# preview colours (0RGB), matching howto.rs PALETTES with the lights off
PREVIEW = {
    0x0: {1: 0x302820, 2: 0x58504A, 3: 0x3A3632, 4: 0xD03828, 13: 0xF0E8D8, 15: 0x000000, **{k: 0x203878 for k in range(5, 13)}},
    0xA: {1: 0x983020, 2: 0xA08820, 3: 0x307830, 4: 0x284890, 5: 0x3A3632, 6: 0x181410, 7: 0xEDE6D6},
    0xC: {1: 0xEDE6D6, 2: 0x141414, 3: 0x181614},
    0xD: {1: 0x3A3632, 4: 0x181614},
}


def png(path):
    w, h = 304, 224
    raw = bytearray()
    for y in range(h):
        raw.append(0)
        for x in range(w):
            tid, half, i = pixel(x, y)
            if text_space(y // 16, tid):
                c = 0x141414
            elif tid == 0xFF:
                c = 0x000000
            else:
                c = PREVIEW.get(palette(tid, half), {}).get(i, 0xFF00FF)
            raw += bytes([(c >> 16) & 255, (c >> 8) & 255, c & 255])
    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF)
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b""))


if __name__ == "__main__":
    data = build()
    if "--png" in sys.argv:
        png(sys.argv[sys.argv.index("--png") + 1])
    if "--check" in sys.argv:
        with open(OUT, "rb") as f:
            if f.read() != data:
                sys.exit(f"{OUT} is stale: run scripts/make-howto-tiles.py")
        print("howto.bin is current")
    else:
        with open(OUT, "wb") as f:
            f.write(data)
        print(f"wrote {OUT} ({len(data)} bytes)")

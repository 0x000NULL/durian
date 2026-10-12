#!/usr/bin/env python3
"""Sprite tiles for Durian's LSPC test program: writes tests/roms/lspc/c.bin (C ROM, chip pairs
interleaved byte by byte as .neo stores C). MIT, drawn for Durian.

Tiles:
  0       blank
  1       orientation: 4x4 blocks of colours 1-14 (block x + 4 * block y), row 0 and column 0 in 15
  16-23   solid colours 1-8 with a colour-15 frame (auto-animation: tile = base | counter)
  24      horizontal ramp: column x in colour 1 + x % 15 (shows horizontal shrink)
  25      vertical ramp: row y in colour 1 + y % 15 (shows vertical shrink)
  26      checkerboard 1/2 (dark-bit swatches)

    python scripts/make-lspc-tiles.py [--check]
"""
import os, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "tests", "roms", "lspc", "c.bin")
TILES = 32


def put(c, tile, x, y, ci):
    """Sets pixel (x, y) of `tile` to colour index `ci` (wiki "Sprite graphics format")."""
    block = (2 if x < 8 else 0) + (y >> 3)
    k = tile * 128 + (block * 16 + (y & 7) * 2) * 2
    b = x & 7
    for plane, off in ((0, 0), (1, 2), (2, 1), (3, 3)):
        if ci >> plane & 1:
            c[k + off] |= 1 << b


def build():
    c = bytearray(TILES * 128)
    for y in range(16):
        for x in range(16):
            put(c, 1, x, y, 15 if x == 0 or y == 0 else 1 + (x >> 2) + 4 * (y >> 2) - (1 if (x >> 2) + 4 * (y >> 2) == 15 else 0))
            for k in range(8):
                frame = x in (0, 15) or y in (0, 15)
                put(c, 16 + k, x, y, 15 if frame else k + 1)
            put(c, 24, x, y, 1 + x % 15)
            put(c, 25, x, y, 1 + y % 15)
            put(c, 26, x, y, 1 + ((x >> 2) + (y >> 2)) % 2)
    return bytes(c)


data = build()
if "--check" in sys.argv:
    cur = open(OUT, "rb").read() if os.path.exists(OUT) else b""
    sys.exit(0 if cur == data else "c.bin is stale: run scripts/make-lspc-tiles.py")
os.makedirs(os.path.dirname(OUT), exist_ok=True)
open(OUT, "wb").write(data)
print(f"wrote {OUT} ({len(data)} bytes)")

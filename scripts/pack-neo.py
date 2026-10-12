#!/usr/bin/env python3
"""Packs raw P/S/M/V1/V2/C files into a .neo (ROM-FORMAT.md). P is given in 68000 order and
stored word byte-swapped, as .neo wants; C is given already pair-interleaved.

    pack-neo.py OUT.neo --name NAME --ngh 0x0999 --p p.bin --s s.bin --m m.bin [--v1 ..] [--v2 ..] [--c c.bin]
"""
import argparse, struct

ap = argparse.ArgumentParser()
ap.add_argument("out")
ap.add_argument("--name", required=True)
ap.add_argument("--maker", default="Durian")
ap.add_argument("--year", type=int, default=2026)
ap.add_argument("--ngh", type=lambda s: int(s, 0), required=True)
for k in ("p", "s", "m", "v1", "v2", "c"):
    ap.add_argument("--" + k)
a = ap.parse_args()
blobs = []
for k in ("p", "s", "m", "v1", "v2", "c"):
    path = getattr(a, k)
    data = open(path, "rb").read() if path else b""
    if k == "p":
        if len(data) % 2:
            data += b"\0"
        data = bytes(b for i in range(0, len(data), 2) for b in (data[i + 1], data[i]))
    blobs.append(data)
head = b"NEO\x01" + struct.pack("<6I", *(len(b) for b in blobs)) + struct.pack("<4I", a.year, 0, 0, a.ngh)
head += a.name.encode()[:32].ljust(33, b"\0") + a.maker.encode()[:16].ljust(17, b"\0")
head = head.ljust(0x1000, b"\0")
with open(a.out, "wb") as f:
    f.write(head + b"".join(blobs))

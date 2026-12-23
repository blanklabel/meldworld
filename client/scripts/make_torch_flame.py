#!/usr/bin/env python3
"""Greys, because the game multiplies each frame by its theme's flame colour."""
import math
import os
import struct
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(os.path.dirname(HERE), "crates/meld-client/assets/fx/torch")
SIZE = 24
FRAMES = 4
SHADES = [(0.0, 96), (0.30, 160), (0.58, 214), (0.80, 255)]


def shade(x, y, frame):
    """0 for clear, else a grey. `y` runs up from the base."""
    up = y / (SIZE - 3)
    if up > 1.0:
        return 0
    turn = 2 * math.pi * frame / FRAMES
    lean = math.sin(turn + up * 4.2) * 2.6 * up
    width = 5.2 * math.sin(math.pi * min(1.0, 0.24 + up * 0.80)) ** 0.8
    width *= 1.0 + 0.16 * math.sin(turn * 2 + up * 9.0)
    if width <= 0.3:
        return 0
    off = abs(x - (SIZE - 1) / 2 - lean) / width
    if off > 1.0:
        return 0
    heat = (1.0 - off) * (1.15 - up)
    grey = 0
    for floor, value in SHADES:
        if heat >= floor:
            grey = value
    return grey


def png(path, rows):
    raw = b"".join(b"\0" + bytes(v for px in row for v in px) for row in rows)
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    head = struct.pack(">IIBBBBB", len(rows[0]), len(rows), 8, 6, 0, 0, 0)
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def main():
    os.makedirs(OUT, exist_ok=True)
    for frame in range(FRAMES):
        rows = []
        for r in range(SIZE):
            greys = [shade(x, SIZE - 1 - r, frame) for x in range(SIZE)]
            rows.append([(g, g, g, 255 if g else 0) for g in greys])
        png(os.path.join(OUT, f"{frame}.png"), rows)


if __name__ == "__main__":
    main()

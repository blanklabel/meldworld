#!/usr/bin/env python3
"""Draw the inn's bed, seen from its foot end, in three pictures: `bed.png`, the
`blanket.png` that goes over whoever is in it (grey, for the game to colour) and `footboard.png`.

Regenerate:  python3 client/scripts/make_bed.py
"""
import pathlib
import random

from menu_paint import INK, blank, mix, ramp, save

OUT = pathlib.Path(__file__).resolve().parent.parent / "crates/meld-client/assets/ui"
W, H = 64, 104
WOOD, SHEET, WOOL = ramp((126, 78, 44)), ramp((206, 200, 196)), ramp((176, 176, 176))
FOLD = 50


def box(px, x0, y0, x1, y1, tones, cut=1):
    """A block with an ink edge, a lit top and left, and its corners off."""
    for y in range(y0, y1):
        for x in range(x0, x1):
            near = min(x - x0, y - y0, x1 - 1 - x, y1 - 1 - y)
            if min(x - x0, x1 - 1 - x) + min(y - y0, y1 - 1 - y) < cut:
                continue
            lit, dark = x - x0 == 1 or y - y0 == 1, x1 - 1 - x == 1 or y1 - 1 - y == 1
            px[y][x] = INK if near == 0 else tones[3] if lit else tones[1] if dark else tones[2]


def bed():
    px, r = blank(W, H), random.Random(7)
    box(px, 0, 0, W, 22, WOOD, 3)
    for y in range(3, 20):
        for x in range(3, W - 3):
            if x % 10 == 4:
                px[y][x] = WOOD[1]
            elif r.random() < 0.08:
                px[y][x] = mix(WOOD[2], WOOD[1], 0.5)
    box(px, 3, 14, W - 3, H - 4, SHEET)
    box(px, 10, 16, W - 10, 40, ramp((232, 226, 214)), 3)
    for y in range(36, 39):
        for x in range(14, W - 14):
            px[y][x] = SHEET[2]
    return px


def blanket():
    px = blank(W, H)
    box(px, 1, FOLD, W - 1, H - 9, WOOL, 2)
    for y in range(FOLD + 1, FOLD + 8):
        for x in range(3, W - 3):
            px[y][x] = WOOL[4] if y < FOLD + 6 else WOOL[1]
    for y in range(FOLD + 10, H - 11):
        for x in range(4, W - 4):
            across, down = (x - 4) % 14, (y - FOLD - 10) % 12
            if across == 0 or down == 0:
                px[y][x] = WOOL[1]
            elif across == 1 or down == 1:
                px[y][x] = WOOL[3]
    return px


def footboard():
    px = blank(W, H)
    box(px, 0, H - 12, W, H, WOOD, 2)
    return px


if __name__ == "__main__":
    save(OUT / "bed.png", bed())
    save(OUT / "blanket.png", blanket())
    save(OUT / "footboard.png", footboard())

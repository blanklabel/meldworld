#!/usr/bin/env python3
"""Bake the numbers on a combatant's health ring from the menus' pixel font.

    python3 client/scripts/make_digit_atlas.py

`ring_digits.rs` prints them on the ring as decals, so they are textures rather than text. Each
is one glyph of `make_menu_font.py` with an ink outline baked in: a number crosses green, red and
bare metal in one fight, and only a light glyph on a dark edge reads on all three. One file per
glyph, so a decal can never pick up its neighbour.
"""
import pathlib

from make_menu_art import INK, save
from make_menu_font import glyphs

OUT = pathlib.Path(__file__).resolve().parents[1] / "crates/meld-client/assets/fx/digits"

# The order is the contract: `ring_digits::CHARS` picks a file by position.
CHARS = "0123456789/-"
# Square, with room for seven rows and an outline. `ring_digits::CELL_TEXELS` is the same number.
CELL = 9
FACE, FOOT = (255, 252, 236), (226, 214, 184)


def cell(rows):
    w = len(rows[0])
    left, ink = (CELL - w) // 2, set()
    for y, row in enumerate(rows[:7]):
        ink |= {(left + x, y + 1) for x, c in enumerate(row) if c == "#"}
    px = [[None] * CELL for _ in range(CELL)]
    for x, y in ink:
        for dy in (-1, 0, 1):
            for dx in (-1, 0, 1):
                if 0 <= x + dx < CELL and 0 <= y + dy < CELL:
                    px[y + dy][x + dx] = INK
    for x, y in ink:
        px[y][x] = FACE if y < 5 else FOOT
    return px


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    art = glyphs()
    for i, ch in enumerate(CHARS):
        save(OUT / f"{i}.png", cell(art[ch][1]))
    print(f"{OUT}/  {len(CHARS)} files of {CELL}x{CELL}px for {CHARS!r}")


if __name__ == "__main__":
    main()

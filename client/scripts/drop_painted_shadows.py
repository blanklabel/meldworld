#!/usr/bin/env python3
"""Take the ground shadow out of a PixelLab sprite set.

PixelLab sometimes paints a grey shadow under a creature, in some frames and not in others, so it
comes and goes as the creature moves and lies on top of the shadow the game casts. This clears flat
grey that reaches in from outside the ink outline, near the feet, and nothing else.

    python3 client/scripts/drop_painted_shadows.py <creature-dir>... [--between]

--between also clears the same greys where legs close them in. Leave it off for a body with grey of
its own down there. Running it again changes nothing.
"""
import argparse, collections, pathlib
from pad_sprites import read_png, write_png


def shadowy(p):
    hi, lo = max(p[:3]), min(p[:3])
    return p[3] > 0 and hi - lo <= 16 and 62 <= hi <= 172


def clean(path, between):
    w, h, px = read_png(path)
    px = bytearray(px)
    at = lambda x, y: px[(y * w + x) * 4 : (y * w + x) * 4 + 4]
    rows = [y for y in range(h) if any(px[(y * w + x) * 4 + 3] > 40 for x in range(w))]
    if not rows:
        return 0
    floor = rows[0] + (rows[-1] - rows[0]) * 7 // 10
    open_ = collections.deque(
        (x, y) for y in range(floor, h) for x in range(w)
        if shadowy(at(x, y)) and any(
            not (0 <= x + i < w and 0 <= y + j < h) or at(x + i, y + j)[3] == 0
            for i, j in ((1, 0), (-1, 0), (0, 1), (0, -1)))
    )
    gone, greys = set(open_), collections.Counter()
    while open_:
        x, y = open_.popleft()
        greys[bytes(at(x, y)[:3])] += 1
        for i, j in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            n = (x + i, y + j)
            if 0 <= n[0] < w and floor <= n[1] < h and n not in gone and shadowy(at(*n)):
                gone.add(n)
                open_.append(n)
    if len(gone) < 12:
        return 0
    if between:
        same = {c for c, n in greys.items() if n >= 12}
        gone |= {(x, y) for y in range(floor, h) for x in range(w) if bytes(at(x, y)[:3]) in same}
    for x, y in gone:
        px[(y * w + x) * 4 : (y * w + x) * 4 + 4] = b"\0\0\0\0"
    write_png(path, w, h, bytes(px))
    return len(gone)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("dirs", nargs="+", type=pathlib.Path)
    ap.add_argument("--between", action="store_true")
    a = ap.parse_args()
    for d in a.dirs:
        cleared = {f.relative_to(d): n for f in sorted(d.rglob("*.png")) if (n := clean(f, a.between))}
        print(f"{d.name}: {len(cleared)} frames, {sum(cleared.values())} pixels")


if __name__ == "__main__":
    main()

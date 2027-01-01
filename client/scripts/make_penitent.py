#!/usr/bin/env python3
"""Draw the Hollow Bishop's Penitents (DG-214): one kneeling over a candle, and one on its feet.

    python3 client/scripts/make_penitent.py

Writes `fx/words/penitent_kneels.png` and `fx/words/penitent_stands.png`, on the canvas and at the
pixel size of the creatures they stand beside (see `make_headstone.py`), and the candle that burns
round the Bishop for each one praying (`bosses/hollowbishop_vigil/candle.png`) and the drop for each one drunk (`hollowbishop_bowl/drop.png`).
"""
import math
from pathlib import Path
from make_briarlord_looks import ART, noise
from pad_sprites import write_png

OUT = ART.parent / "fx/words"
SIZE, FOOT, CX = 184, 138, 92
INK = (18, 12, 18)
SACK = [(58, 42, 40), (92, 70, 58), (130, 102, 78), (168, 138, 102), (204, 176, 134), (236, 214, 172)]
ROPE = [(70, 48, 30), (122, 88, 48), (178, 138, 78)]
SKIN = [(58, 62, 66), (104, 112, 108), (158, 166, 152), (206, 212, 190)]
WAX = [(150, 128, 96), (214, 198, 158), (250, 242, 212)]
WINE = [(70, 8, 22), (128, 18, 34), (190, 40, 46), (246, 132, 116)]
FIRE = [(226, 120, 34), (255, 206, 96), (255, 250, 220)]
VOID = [(10, 7, 12), (16, 11, 18)]


def ball(cx, cy, rx, ry):
    def at(x, y):
        u, v = (x - cx) / rx, (y - cy) / ry
        return (u, v) if u * u + v * v <= 1 else None
    return at


def robe(cx, top, bottom, above, below, bow=1.0):
    """Hangs from `above` wide to `below` wide."""
    def at(x, y):
        if not top <= y <= bottom:
            return None
        t = (y - top) / (bottom - top)
        u = (x - cx) / (above + (below - above) * t ** bow)
        return (u, t * 0.6 - 0.2) if abs(u) <= 1 else None
    return at


def limb(x0, y0, x1, y1, r0, r1):
    long = math.dist((x0, y0), (x1, y1)) or 1
    def at(x, y):
        t = max(0, min(1, ((x - x0) * (x1 - x0) + (y - y0) * (y1 - y0)) / long ** 2))
        dx, dy = x - (x0 + (x1 - x0) * t), y - (y0 + (y1 - y0) * t)
        r = r0 + (r1 - r0) * t
        return (dx / r, dy / r) if math.hypot(dx, dy) <= r else None
    return at


def draw(parts):
    """`(shape, tones, folds)`, back to front, lit from the upper left, with ink round each."""
    seen = {}
    for n, (shape, tones, folds) in enumerate(parts):
        for y in range(SIZE):
            for x in range(SIZE):
                at = shape(x, y)
                if at:
                    lit = 0.56 - 0.30 * at[0] - 0.26 * at[1] + folds * (noise(x // 2 + n * 40, y // 13, 61 + n) - 0.5)
                    lit -= 0.30 * max(0, abs(at[0]) - 0.8) / 0.2
                    seen[x, y] = (n, tones[max(0, min(len(tones) - 1, int(lit * len(tones))))])
    out = {}
    for (x, y), (n, c) in seen.items():
        beside = [seen.get(p) for p in ((x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1))]
        hot = c in FIRE
        out[x, y] = INK if not hot and any(b is None or b[0] < n and b[1] not in FIRE for b in beside) else c
    return out


def candle(x, foot, tall):
    return [(limb(x, foot - tall, x, foot, 2.6, 2.8), WAX, 0.2), (ball(x, foot - tall - 6, 2.8, 5.2), FIRE, 0.5), (ball(x, foot - tall - 4.6, 1.3, 2.6), FIRE[1:], 0)]


def kneels():
    return draw([
        (robe(CX, 96, FOOT, 15, 31, 0.62), SACK, 0.55),
        (ball(CX, 101, 20, 13), SACK, 0.4),
        (limb(CX - 17, 104, CX - 4, 118, 6.5, 5), SACK, 0.4),
        (limb(CX + 17, 104, CX + 4, 118, 6.5, 5), SACK, 0.4),
        (ball(CX - 16, 133, 11, 6), SACK, 0.4),
        (ball(CX + 16, 133, 11, 6), SACK, 0.4),
        (ball(CX, 88, 14, 15), SACK, 0.35),
        (ball(CX, 94, 8.5, 9), VOID, 0),
        *candle(CX, 118, 7),
        (ball(CX - 3, 118, 4.5, 4), SKIN, 0.2),
        (ball(CX + 3, 118, 4.5, 4), SKIN, 0.2),
    ])


def stands():
    eyes = [(ball(CX + d, 60, 1.7, 1.4), FIRE[1:], 0) for d in (-4, 4)]
    return draw([
        (robe(CX, 74, FOOT, 14, 23, 0.8), SACK, 0.6),
        (ball(CX, 80, 21, 12), SACK, 0.4),
        (limb(CX - 18, 82, CX - 27, 104, 6.5, 6), SACK, 0.4),
        (limb(CX + 18, 82, CX + 29, 68, 6.5, 6), SACK, 0.4),
        (ball(CX - 28, 109, 4, 5), SKIN, 0.2),
        (limb(CX + 31, 63, CX + 31, 36, 2.2, 2.2), ROPE, 0.3),
        (ball(CX + 31, 63, 4.4, 4.4), SKIN, 0.2),
        (limb(CX + 31, 36, CX + 43, 50, 1.6, 1.6), ROPE, 0.6),
        (limb(CX + 31, 36, CX + 37, 56, 1.6, 1.6), ROPE, 0.6),
        (limb(CX + 31, 36, CX + 23, 51, 1.6, 1.6), ROPE, 0.6),
        (robe(CX, 102, 106, 17, 17), ROPE, 0.5),
        (limb(CX - 6, 106, CX - 8, 124, 2, 1.6), ROPE, 0.5),
        (ball(CX, 59, 14.5, 17), SACK, 0.35),
        (ball(CX, 62, 9, 11), VOID, 0),
        *eyes,
    ])


def save(path, size, colors, dx=0, dy=0):
    out = bytearray(size * size * 4)
    for (x, y), c in colors.items():
        i = ((y + dy) * size + x + dx) * 4
        out[i : i + 4] = bytes((*c, 255))
    path.parent.mkdir(parents=True, exist_ok=True)
    write_png(path, size, size, bytes(out))


def main():
    save(OUT / "penitent_kneels.png", SIZE, kneels())
    save(OUT / "penitent_stands.png", SIZE, stands())
    save(ART / "hollowbishop_vigil/candle.png", 24, draw(candle(12, 20, 7)))
    save(ART / "hollowbishop_bowl/drop.png", 24, draw([(robe(12, 4, 14, 0.6, 5.6), WINE, 0.2), (ball(12, 14.5, 6, 6), WINE, 0.2)]))


if __name__ == "__main__":
    main()

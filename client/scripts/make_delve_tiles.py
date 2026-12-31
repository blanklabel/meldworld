#!/usr/bin/env python3
"""One sheet of tiles for each kind of place a delve can be: `fx/delve/<look>.png`, and
`<look>_glow.png` for what is lit.

Every sheet is laid out alike, which is `delve_looks::Tile`:

    rows 0-1   four wall faces, two pillars, two special faces, each one wide and two high
    row  2     eight floors
    row  3     two caps, two trims, four materials
    rows 4-5   eight tall cards
    rows 6-7   sixteen small cards
"""
import math
import random
from pathlib import Path

from make_town_tiles import (
    BLOOD, BRASS, CLAY, FIRE, IRON, MOSS, N, PALE, SAND, SOIL, SPORE, STONE, TEAL, WOOD, Pic, courses, creep, lerp,
    save,
)

OUT = Path(__file__).resolve().parent.parent / "crates/meld-client/assets/fx/delve"
SIDE = 8 * N

SEA = [(24, 46, 58), (46, 84, 92), (84, 130, 130), (128, 172, 162), (184, 214, 196)]
DEEP = [(10, 30, 48), (18, 58, 80), (30, 96, 116), (70, 156, 164), (170, 230, 220)]
ALGA = [(16, 44, 40), (28, 74, 58), (48, 110, 74), (88, 150, 90), (144, 196, 120)]
CORAL = [(92, 30, 50), (152, 54, 70), (206, 92, 92), (238, 142, 120), (255, 200, 170)]
MUD = [(22, 20, 18), (40, 35, 27), (62, 53, 37), (86, 75, 50), (114, 102, 68)]
ROT = [(20, 22, 18), (38, 39, 29), (60, 58, 41), (84, 80, 56), (112, 108, 76)]
SANDSTONE = [(76, 50, 36), (124, 86, 54), (168, 124, 76), (202, 160, 102), (230, 198, 138)]
LAPIS = [(18, 28, 66), (30, 52, 112), (48, 86, 160), (90, 140, 200), (150, 200, 230)]
BARK = [(30, 19, 17), (54, 34, 26), (82, 53, 36), (112, 76, 48), (146, 104, 64)]
RESIN = [(104, 44, 10), (172, 84, 16), (228, 138, 32), (255, 190, 72), (255, 234, 160)]
LEAF = [(72, 26, 16), (124, 46, 20), (180, 80, 26), (216, 122, 36), (240, 174, 70)]
ICE = [(28, 52, 92), (56, 98, 146), (100, 152, 194), (158, 204, 230), (224, 244, 252)]
SNOW = [(112, 136, 172), (152, 176, 206), (190, 210, 230), (220, 234, 246), (248, 252, 255)]
BASALT = [(16, 13, 17), (31, 26, 31), (50, 43, 48), (74, 65, 68), (104, 93, 92)]
LAVA = [(96, 18, 8), (180, 44, 10), (240, 100, 18), (255, 176, 50), (255, 240, 150)]
STEEL = [(18, 20, 26), (36, 40, 48), (60, 66, 76), (92, 100, 110), (138, 148, 156)]
RUST = [(38, 20, 16), (74, 38, 24), (118, 60, 32), (160, 90, 46), (196, 130, 74)]
ARC = [(10, 50, 80), (20, 110, 150), (50, 190, 220), (150, 240, 250), (235, 255, 255)]
HAZARD = [(48, 38, 14), (110, 84, 20), (190, 146, 28), (226, 184, 50), (250, 222, 110)]
BONE = [(58, 40, 44), (104, 80, 76), (152, 126, 110), (194, 170, 144), (228, 210, 182)]
CHITIN = [(26, 12, 30), (50, 24, 54), (82, 42, 82), (120, 68, 112), (166, 108, 150)]
SLURRY = [(110, 36, 30), (184, 76, 34), (240, 136, 52), (255, 192, 98), (255, 236, 176)]
ROSE = [(54, 18, 32), (96, 34, 50), (144, 60, 72), (188, 100, 102), (226, 156, 148)]
VELVET = [(38, 6, 18), (76, 12, 28), (122, 20, 38), (166, 38, 52), (208, 76, 80)]
ROSEGOLD = [(82, 42, 34), (136, 78, 58), (190, 120, 88), (228, 168, 126), (252, 216, 178)]
CREAM = [(122, 92, 88), (162, 130, 120), (198, 170, 156), (224, 202, 186), (244, 230, 214)]
MARBLE = [(98, 96, 106), (142, 140, 148), (182, 180, 184), (212, 210, 208), (240, 238, 230)]
GOLD = [(74, 50, 20), (134, 94, 30), (194, 146, 50), (236, 196, 92), (255, 236, 164)]
MERCURY = [(60, 66, 80), (104, 112, 128), (156, 166, 180), (206, 214, 224), (248, 252, 255)]
HALO = [(140, 96, 24), (214, 164, 50), (255, 220, 110), (255, 242, 180), (255, 255, 240)]
FERN = [(18, 40, 24), (32, 68, 34), (54, 100, 44), (88, 138, 56), (138, 182, 84)]
ONYX = [(7, 8, 16), (15, 18, 32), (27, 32, 55), (48, 57, 90), (96, 114, 160)]
SLATE = [(20, 24, 40), (36, 43, 66), (58, 68, 98), (90, 103, 136), (146, 162, 196)]
OLDGOLD = [(54, 38, 18), (100, 72, 28), (154, 114, 42), (204, 164, 70), (252, 226, 140)]
STARLIGHT = [(58, 78, 130), (104, 134, 196), (168, 198, 240), (218, 234, 255), (255, 252, 238)]
WORN = [(24, 20, 32), (44, 39, 54), (68, 61, 78), (96, 88, 104), (140, 132, 146)]
HUSK = [(78, 70, 88), (114, 104, 120), (150, 140, 150), (184, 176, 180), (218, 212, 212)]
# The All-Father's own colours, in the order `delve_looks::HUES` has them.
SLIMES = [
    [(10, 48, 32), (24, 102, 46), (58, 164, 58), (130, 218, 86), (222, 255, 180)],
    [(16, 30, 86), (30, 62, 160), (54, 110, 224), (116, 178, 252), (216, 238, 255)],
    [(42, 18, 76), (82, 36, 138), (132, 66, 198), (190, 128, 240), (240, 216, 255)],
    [(72, 10, 30), (138, 20, 44), (206, 46, 62), (246, 108, 104), (255, 214, 200)],
    [(92, 52, 6), (164, 104, 10), (226, 164, 28), (252, 214, 80), (255, 248, 190)],
    [(6, 54, 66), (10, 106, 116), (24, 168, 162), (88, 224, 206), (210, 255, 242)],
]


def at(ramp, k, step=3):
    """The colour `k` along a ramp of five, in steps so that it stays pixel art."""
    k = max(0.0, min(3.999, round(k * step) / step))
    return lerp(ramp[int(k)], ramp[int(k) + 1], k % 1)


class Wave:
    """Smooth noise that joins up with itself across a tile, from -1 to 1."""

    def __init__(self, r, w=32, h=32, least=1, most=4, n=7):
        self.w, self.h = w, h
        self.parts = [
            (r.choice([-1, 1]) * r.randint(least, most), r.randint(0, most), r.uniform(0, math.tau), r.uniform(0.5, 1))
            for _ in range(n)
        ]
        self.total = sum(p[3] for p in self.parts) * 0.62

    def __call__(self, x, y):
        s = sum(a * math.sin(math.tau * (i * x / self.w + j * y / self.h) + q) for i, j, q, a in self.parts)
        return max(-1.0, min(1.0, s / self.total))


def fill(p, ramp, tone, grain=0.18, step=3, lit=False):
    for y in range(p.h):
        for x in range(p.w):
            k = tone(x, y)
            if k is None:
                continue
            c = at(ramp, k + p.r.uniform(-grain, grain), step)
            p.dot(x, y, c, c if lit else None)


def cells(p, n, squash=1.0, h=None):
    """Seeds of a pattern of cells that joins up with itself, and a lookup of the two nearest."""
    h = h or p.h
    seeds = []
    rows = max(1, round(n * h / p.w))
    for j in range(rows):
        for i in range(n):
            seeds.append((
                (i + 0.5 + p.r.uniform(-0.34, 0.34) + (j % 2) * 0.5) * p.w / n,
                (j + 0.5 + p.r.uniform(-0.30, 0.30)) * h / rows,
                p.r.random(),
            ))

    def look(x, y):
        near = []
        for sx, sy, t in seeds:
            dx = (x - sx + p.w / 2) % p.w - p.w / 2
            dy = (y - sy + h / 2) % h - h / 2
            near.append((math.hypot(dx, dy * squash), dx, dy, t))
        near.sort()
        return near[0], near[1][0] - near[0][0]

    return look


def facets(p, ramp, n, base, spread, seam, lit_seam=None, squash=0.8, joint=1.0):
    """Broken rock or ice: flat cells, each its own tone, lit from the upper left."""
    look = cells(p, n, squash)
    for y in range(p.h):
        for x in range(p.w):
            (_, dx, dy, t), gap = look(x, y)
            if gap < joint:
                if lit_seam and lit_seam(x, y):
                    p.glow(x, y, lit_seam(x, y))
                else:
                    p.dot(x, y, at(ramp, seam))
                continue
            k = base + (t - 0.5) * spread - (dx + dy) * 0.07 + (0.7 if gap < joint + 1.2 and dx + dy < 0 else 0)
            p.dot(x, y, at(ramp, k + p.r.uniform(-0.12, 0.12)))


def foot(p, high, dark):
    """Dirt and damp gather at the foot of a wall."""
    for y in range(p.h - high, p.h):
        t = (y - (p.h - high)) / high
        for x in range(p.w):
            p.shade(x, y, 1 - dark * t)


def growth(p, ramp, high, thick=0.85, ragged=5):
    w = Wave(p.r, most=3)
    for x in range(p.w):
        top = high + w(x, 0) * ragged
        for y in range(p.h):
            left = top - (p.h - 1 - y)
            if left > 0 and p.r.random() < thick * min(1, 0.4 + left / 5):
                p.dot(x, y, ramp[p.r.choice([1, 1, 2, 2, 3])])


def band(p, y0, y1, ramp, tone=2.3):
    """A moulding: light above, dark below."""
    for y in range(y0, y1):
        for x in range(p.w):
            k = tone + (1.2 if y == y0 else 0) - (1.3 if y == y1 - 1 else 0)
            p.dot(x, y, at(ramp, k + p.r.uniform(-0.15, 0.15)))
    for x in range(p.w):
        p.shade(x, y1, 0.65)


def blocks(p, ramp, high, least, most, base=2):
    """Courses for a face taller than one tile, joined to itself at the sides."""
    courses(p, ramp, high, least, most, base)


def cracks(p, c, n, long, lit=None):
    for _ in range(n):
        x, y, a = p.r.uniform(0, p.w), p.r.uniform(0, p.h), p.r.uniform(0, math.tau)
        for _ in range(p.r.randint(long // 2, long)):
            p.dot(x % p.w, y % p.h, c, lit)
            x += math.cos(a)
            y += math.sin(a)
            a += p.r.uniform(-0.6, 0.6)


def column(p, ramp, flutes=5, base=2.1, grain=0.15):
    """A round shaft, lit from the left."""
    for y in range(p.h):
        for x in range(p.w):
            u = (x + 0.5) / p.w * 2 - 1
            k = base + 1.1 * math.cos((u + 0.45) * 1.5) - 0.9
            if flutes:
                k += 0.55 * math.cos(math.tau * flutes * (x + 0.5) / p.w)
            p.dot(x, y, at(ramp, k + p.r.uniform(-grain, grain)))


# --- cards: pictures with nothing behind them ---------------------------------------------

def blade(p, x, y, high, lean, ramp, wide=2.0, lit=False):
    """One leaf, reed or tongue, from its root up."""
    for i in range(int(high)):
        t = i / high
        cx = x + lean * t * t * high
        half = wide * (1 - t) ** 0.7 * 0.5
        for d in range(math.floor(-half), math.ceil(half) + 1):
            if abs(d) <= half + 0.3:
                c = at(ramp, 1.2 + 2.0 * t - 0.6 * (d > 0))
                p.dot(cx + d, y - i, c, c if lit else None)


def tuft(p, n, high, ramp, spread=0.5, wide=2.0, x0=None, lit=False):
    mid = p.w / 2 if x0 is None else x0
    for i in range(n):
        u = (i + 0.5) / n * 2 - 1 + p.r.uniform(-0.1, 0.1)
        blade(p, mid + u * p.w * 0.16, p.h - 1, high * p.r.uniform(0.6, 1.0) * (1 - 0.3 * abs(u)), u * spread, ramp, wide, lit)


def vine(p, ramp, n, leafy=0.7, flowers=None):
    for _ in range(n):
        x, y = p.r.uniform(2, p.w - 2), 0
        for _ in range(p.r.randint(int(p.h * 0.45), p.h - 2)):
            p.dot(x, y, ramp[0])
            if p.r.random() < leafy:
                s = p.r.choice([-1, 1])
                c = p.r.choice([1, 2, 2, 3])
                for dx, dy in ((s, 0), (2 * s, 0), (s, 1), (s, -1)):
                    p.dot(x + dx, y + dy, ramp[c])
            if flowers and p.r.random() < 0.10:
                for dx, dy in ((0, 0), (1, 0), (0, 1), (1, 1)):
                    p.dot(x + dx, y + dy, flowers[3 if dx + dy == 0 else 2])
            y += 1
            x += p.r.choice([-1, 0, 0, 0, 1]) * 0.8


def cap_shroom(p, x, y, high, wide, stem, ramp, lit=True):
    for i in range(int(high)):
        for d in range(-1, 2):
            p.dot(x + d, y - i, at(stem, 3.0 - (d + 1) * 0.8))
    top = y - high
    for dy in range(-int(wide * 0.62), 2):
        half = wide * math.sqrt(max(0, 1 - (dy / (wide * 0.62 + 0.01)) ** 2)) if dy < 0 else wide * 0.92
        for d in range(-int(half), int(half) + 1):
            k = 2.4 - dy * 0.12 - d / wide * 0.7 - (1.5 if dy == 1 else 0)
            c = at(ramp, k)
            spot = (d * 5 + dy * 11) % 13 == 0
            p.dot(x + d, top + dy, ramp[4] if spot else c, (ramp[4] if spot else c) if lit else None)


def shard(p, x, y, high, wide, lean, ramp, lit=False):
    """A crystal: a light face, a dark one, and a bright edge between them."""
    for i in range(int(high)):
        t = i / high
        half = wide * (1.0 if t < 0.62 else (1 - t) / 0.38) * 0.5
        cx = x + lean * i
        for d in range(math.floor(-half), math.ceil(half) + 1):
            if abs(d) > half + 0.2:
                continue
            k = 3.2 if d < -half * 0.15 else 4 if abs(d) <= max(0.5, half * 0.15) else 1.7
            c = at(ramp, k - 0.7 * (1 - t))
            p.dot(cx + d, y - i, c, c if lit else None)


def heap(p, ramp, high, wide=15, lumps=9):
    for i in range(lumps):
        r0 = p.r.uniform(2.5, 5)
        u = p.r.uniform(-1, 1)
        x = p.w / 2 + u * (wide - r0)
        y = p.h - 1 - r0 * 0.4 - p.r.uniform(0, 1) * high * (1 - abs(u))
        for dy in range(-6, 7):
            for dx in range(-6, 7):
                d = math.hypot(dx, dy)
                if d < r0 and y + dy < p.h:
                    p.dot(x + dx, y + dy, at(ramp, 2.4 - (dx + dy) * 0.22 - (0.8 if d > r0 - 1 else 0)))


def skull(p, x, y, ramp=BONE):
    for dy in range(8):
        for dx in range(8):
            if (dx in (0, 7) and dy in (0, 5, 6, 7)) or (dy == 7 and dx % 2 == 0):
                continue
            p.dot(x + dx, y + dy, ramp[4 if dy < 4 else 3])
    for ox in (2, 5):
        for oy in (3, 4):
            p.dot(x + ox, y + oy, ramp[0])


def bones(p, ramp=BONE):
    for _ in range(4):
        x, y, a, n = p.r.uniform(8, 24), p.r.uniform(20, 28), p.r.uniform(-0.5, 0.5), p.r.uniform(4, 6)
        for i in range(-int(n), int(n) + 1):
            p.dot(x + math.cos(a) * i, y + math.sin(a) * i, ramp[3])
            p.dot(x + math.cos(a) * i, y + math.sin(a) * i + 1, ramp[1])
    skull(p, p.r.randrange(9, 16), 18, ramp)


def puff(p, ramp, lit=False):
    for y in range(p.h):
        for x in range(p.w):
            d = math.hypot(x - 15.5, y - 15.5)
            if d < 14 and p.r.random() < (1 - d / 14) * 0.8:
                c = at(ramp, 3.6 - d * 0.12)
                p.dot(x, y, c, c if lit else None)


def disc(p, ramp, r0, lit=False, x=15.5, y=15.5, light=0.10):
    for v in range(p.h):
        for u in range(p.w):
            d = math.hypot(u - x, v - y)
            if d < r0:
                c = at(ramp, 2.5 - (u - x + v - y) * light - (1.2 if d > r0 - 1.3 else 0))
                p.dot(u, v, c, c if lit else None)


def pot(p, ramp, trim, x=16, high=19, wide=8.0):
    for i in range(high):
        t = i / (high - 1)
        half = wide * (0.55 + 0.45 * math.sin(math.pi * min(1, t * 1.18) ** 0.8)) if t < 0.82 else wide * 0.52
        if t > 0.93:
            half = wide * 0.72
        for d in range(-int(half), int(half) + 1):
            c = trim if 0.42 < t < 0.56 or t > 0.93 else ramp
            p.dot(x + d, p.h - 1 - i, at(c, 2.5 - d / wide * 1.4))


# --- the places ---------------------------------------------------------------------------

def nothing(p):
    pass


def ruin():
    """Cut stone that a forest has been pulling apart for a thousand years."""
    grey = [(34, 40, 38), (58, 68, 60), (86, 98, 84), (114, 126, 106), (146, 156, 130)]

    def face(kind):
        def go(p):
            blocks(p, grey, 16, 13, 20)
            band(p, 4, 9, grey, 2.6)
            if kind == 1:
                cracks(p, grey[0], 3, 26)
            if kind == 2:
                for y in range(16, 44):
                    half = 8 if y > 24 else 8 * math.sqrt(max(0, 1 - ((24 - y) / 8.5) ** 2))
                    for x in range(32):
                        d = abs(x - 15.5)
                        if d < half:
                            p.dot(x, y, at(grey, 0.4 + (0.5 if y > 40 else 0)))
                        elif d < half + 2:
                            p.dot(x, y, at(grey, 3.4 if x < 16 else 2.4))
                pot(p, CLAY, BRASS, 16, 0)
                for y in range(28, 43):
                    for x in range(12, 20):
                        if math.hypot(x - 15.5, (y - 31) * 1.2) < 4 or (y > 33 and abs(x - 15.5) < 3.2):
                            p.dot(x, y, at(MOSS, 2.2 - (x - 15) * 0.25))
            growth(p, MOSS, 15 + 5 * (kind == 3), 0.8, 7)
            w = Wave(p.r)
            for x in range(32):
                for y in range(int(3 + 3 * w(x, 0))):
                    p.dot(x, y, MOSS[p.r.choice([1, 2, 2, 3])])
            if kind == 3:
                vine(p, FERN, 4, 0.8)
            foot(p, 14, 0.4)
        return go

    def pillar(p):
        column(p, grey, 0)
        for y in (6, 7, 30, 31, 56, 57):
            for x in range(32):
                p.shade(x, y, 0.72 if y % 2 else 1.25)
        for y in range(12, 27):
            for x in range(4, 28):
                if (x + y) % 8 == 0 or (x - y) % 8 == 0:
                    p.shade(x, y, 0.7)
        growth(p, MOSS, 18, 0.8, 8)
        vine(p, FERN, 2, 0.8)

    def floor(i):
        def go(p):
            look = cells(p, 2 if i % 3 else 3)
            wet = Wave(p.r)
            for y in range(32):
                for x in range(32):
                    (_, dx, dy, t), gap = look(x, y)
                    if gap < 2.0 or (i >= 5 and wet(x, y) > 0.25 - 0.1 * (i - 5)):
                        p.dot(x, y, at(FERN, 0.9 + 1.1 * p.r.random() + 0.5 * wet(x, y)))
                    else:
                        p.dot(x, y, at(grey, 1.9 + (t - 0.5) * 0.9 - (dx + dy) * 0.04 + (0.6 if gap < 3.2 and dx + dy < 0 else 0) + p.r.uniform(-0.15, 0.15)))
            for _ in range(3 + 3 * (i > 4)):
                x, y = p.r.randrange(4, 28), p.r.randrange(6, 30)
                for s in (-1, 0, 1):
                    for d in range(p.r.randint(2, 4)):
                        p.dot(x + s * d * 0.7, y - d, FERN[min(4, 2 + d // 2)])
            if i == 7:
                for _ in range(3):
                    x, y = p.r.randrange(4, 28), p.r.randrange(4, 28)
                    c = p.r.choice([(214, 170, 210), (236, 214, 130), (230, 236, 240)])
                    for dx, dy in ((0, 0), (1, 0), (0, 1), (-1, 0), (0, -1)):
                        p.dot(x + dx, y + dy, c if dx or dy else (250, 220, 120))
        return go

    def cap(p):
        blocks(p, grey, 16, 13, 18)
        w = Wave(p.r)
        fill(p, MOSS, lambda x, y: 1.6 + w(x, y) if w(x, y) > -0.25 else None, 0.5)

    def trim(p):
        band(p, 0, 31, grey, 2.4)
        growth(p, MOSS, 10)

    def root(p):
        fill(p, BARK, lambda x, y: 2.0 + 0.9 * math.sin(math.tau * (3 * x / 32 + 0.12 * math.sin(math.tau * y / 32))), 0.25)
        fill(p, MOSS, lambda x, y: 1.8 if (x * 7 + y * 3) % 31 < 5 and x < 16 else None, 0.4)

    def ferns(p):
        for s in range(-5, 6):
            blade(p, 16, 31, 24 - abs(s) * 1.5, s * 0.17, FERN, 3.4)

    def flowers(p):
        tuft(p, 7, 18, FERN, 0.4)
        for _ in range(5):
            x, y = p.r.randrange(6, 26), p.r.randrange(10, 20)
            for dx, dy in ((0, 0), (1, 0), (0, 1), (-1, 0), (0, -1)):
                p.dot(x + dx, y + dy, (206, 170, 230) if dx or dy else (255, 236, 150))

    def shrooms(p):
        for x, h, w in ((9, 7, 5), (20, 12, 7), (26, 5, 4)):
            cap_shroom(p, x, 31, h, w, PALE, CORAL, False)

    return dict(
        faces=[face(i) for i in range(4)], pillars=[pillar, pillar], special=[face(2), face(3)],
        floors=[floor(i) for i in range(8)], caps=[cap, cap], trims=[trim, trim],
        mats=[lambda p: blocks(p, grey, 16, 14, 20), root, lambda p: fill(p, MOSS, lambda x, y: 1.9, 0.8), lambda p: blocks(p, CLAY, 8, 9, 14)],
        tall=[lambda p: vine(p, FERN, 6), lambda p: vine(p, MOSS, 9, 0.9, CORAL), lambda p: tuft(p, 9, 56, FERN, 0.25, 3.0), lambda p: vine(p, FERN, 3, 0.9)],
        small=[ferns, flowers, shrooms, lambda p: tuft(p, 10, 15, FERN, 0.5), lambda p: heap(p, grey, 12), lambda p: pot(p, CLAY, BRASS), bones],
    )


def temple():
    """A drowned temple: pale sea-green stone, carved with waves, and the water still running."""

    def wave_band(p, y0):
        band(p, y0, y0 + 11, SEA, 2.7)
        for x in range(32):
            u = x % 16
            a = u / 16 * math.tau
            crest = y0 + 6 - 2.6 * math.sin(a)
            for d in range(3):
                p.dot(x, crest + d, GOLD[4 - d] if d < 2 else SEA[0])
            if 3 < u < 9:
                p.dot(x, y0 + 7 - 2 * math.sin(a * 2), SEA[1])

    def face(kind):
        def go(p):
            blocks(p, SEA, 16, 15, 22)
            wave_band(p, 7)
            if kind == 1:
                cracks(p, SEA[0], 2, 26)
            if kind == 2:
                for y in range(22, 52):
                    for x in range(5, 27):
                        edge = x in (5, 26) or y in (22, 51)
                        if edge:
                            p.dot(x, y, SEA[4] if x == 5 or y == 22 else SEA[1])
                # A fish, leaping.
                for y in range(27, 48):
                    for x in range(8, 25):
                        dx, dy = x - 15.5, y - 36
                        a = math.hypot(dx * 0.85 + dy * 0.35, dy * 1.5 - dx * 0.5)
                        if a < 6.8:
                            p.dot(x, y, at(SEA, 3.7 - (dx + dy) * 0.14 - (0.9 if (x + y * 2) % 4 == 0 else 0)))
                for d in range(6):
                    for s in range(-d // 2 - 1, d // 2 + 2):
                        p.dot(8 + 1 - d * 0.3 + s * 0.3, 41 + d * 0.8 + s, SEA[3])
                p.dot(20, 33, SEA[0])
            if kind == 3:
                for i in range(3):
                    for y in range(24, 60):
                        x = 7 + i * 9 + round(math.sin(y * 0.5 + i))
                        p.dot(x, y, ALGA[1])
                        p.dot(x + 1, y, ALGA[2])
            # The line the water once stood at, and what grew under it.
            w = Wave(p.r)
            for x in range(32):
                line = 45 + round(2 * w(x, 0))
                p.shade(x, line, 1.3)
                for y in range(line + 1, 64):
                    p.shade(x, y, 0.74)
            growth(p, ALGA, 11, 0.85, 4)
        return go

    def pillar(p):
        column(p, SEA, 5, 2.5)
        for y0 in (0, 55):
            for y in range(y0, y0 + 9):
                for x in range(32):
                    p.dot(x, y, at(SEA, 3.4 - x * 0.06 - (1.5 if y == y0 + 8 else 0) + (0.6 if y == y0 else 0)))
        for y in (10, 11, 12, 53):
            for x in range(32):
                p.dot(x, y, at(GOLD, 3.2 - x * 0.05 - (y - 10) * 0.4 if y < 20 else 2.2))
        growth(p, ALGA, 14, 0.7, 5)

    def spout(p):
        face(0)(p)
        for y in range(64):
            for x in range(32):
                d = math.hypot(x - 15.5, y - 27)
                if d < 12:
                    k = 2.9 - (x - 15.5 + y - 27) * 0.08 + (0.6 if 9.5 < d else 0) - (1.6 if d > 11 else 0)
                    if 7.5 < d < 9.5 and int(math.atan2(y - 27, x - 15.5) * 6 + 40) % 3 == 0:
                        k = 1
                    p.dot(x, y, at(GOLD if d > 9.5 else SEA, k))
        for ox in (10, 18):
            for y in range(22, 26):
                for x in range(ox, ox + 4):
                    p.glow(x, y, TEAL[3 if y < 24 else 4])
        for y in range(29, 36):
            for x in range(11, 21):
                p.dot(x, y, SEA[0])

    def floor(i):
        def go(p):
            half = 16 if i < 6 else 8
            for y in range(32):
                for x in range(32):
                    u, v = x % half, y % half
                    odd = (x // half + y // half) % 2
                    k = 2.3 + 0.5 * odd - (u + v) * 0.02 * 16 / half
                    ramp = SEA
                    if half == 8:
                        ramp = [SEA, DEEP, SEA, GOLD][(x // 8 * 3 + y // 8 * 5 + i) % 4 if i == 7 else (x // 8 + y // 8) % 2]
                    if u == half - 1 or v == half - 1:
                        k = 0.5
                    elif u == 0 or v == 0:
                        k += 0.6
                    if ramp is GOLD:
                        k -= 0.6
                    p.dot(x, y, at(ramp, k + p.r.uniform(-0.14, 0.14)))
            if i in (2, 5):
                cracks(p, SEA[0], 2, 20)
            if i in (3, 4, 5):
                w = Wave(p.r)
                fill(p, ALGA, lambda x, y: 1.7 if w(x, y) > 0.5 else None, 0.6)
            if i == 1:
                for y in range(32):
                    for x in range(32):
                        d = math.hypot(x - 15.5, y - 15.5)
                        a = math.atan2(y - 15.5, x - 15.5)
                        r0 = 8 + 3.5 * abs(math.cos(a * 4))
                        if d < r0:
                            p.dot(x, y, at(GOLD if d > r0 - 1.5 or d < 3 else DEEP, 2.6 - (x + y - 31) * 0.03))
        return go

    def cap(p):
        blocks(p, SEA, 32, 32, 32)
        w = Wave(p.r)
        fill(p, ALGA, lambda x, y: 1.6 if w(x, y) > 0.45 else None, 0.6)

    def trim(p):
        wave_band(p, 0)
        q = Pic(p.r)
        blocks(q, SEA, 16, 16, 22)
        for y in range(12, 32):
            for x in range(32):
                p.dot(x, y, q.px[y][x])

    def kelp(p):
        for i in range(5):
            x0 = 5 + i * 5.5
            for y in range(p.r.randrange(4, 26), 64):
                x = x0 + 2.4 * math.sin(y * 0.22 + i * 1.3)
                p.dot(x, y, ALGA[1])
                p.dot(x + 1, y, ALGA[2])
                if y % 5 == i % 5:
                    s = 1 if y % 10 < 5 else -1
                    for d in range(1, 5):
                        p.dot(x + s * d, y - d * 0.6, ALGA[min(4, 2 + d // 2)])

    def coral(p):
        def branch(x, y, a, n, wide):
            for _ in range(int(n)):
                for d in range(-int(wide), int(wide) + 1):
                    p.dot(x + d, y, at(CORAL, 2.5 - d * 0.8 + (31 - y) * 0.03))
                x += math.cos(a)
                y += math.sin(a)
                a += p.r.uniform(-0.14, 0.14)
            if n > 5:
                branch(x, y, a - 0.55, n * 0.68, wide * 0.7)
                branch(x, y, a + 0.55, n * 0.68, wide * 0.7)
        branch(16, 31, -math.pi / 2, 9, 1.8)

    def lily(p):
        for y in range(32):
            for x in range(32):
                d, a = math.hypot(x - 15.5, y - 15.5), math.atan2(y - 15.5, x - 15.5)
                if d < 13 and not (abs(a - 0.6) < 0.22 and d > 2):
                    p.dot(x, y, at(ALGA, 2.6 - (0.9 if d > 11.6 else 0) + (0.7 if abs(math.sin(a * 4)) < 0.12 else 0)))

    def lotus(p):
        for ring, n, k in ((12, 8, 0), (8, 6, 1), (4, 5, 2)):
            for i in range(n):
                a = i / n * math.tau + ring
                for d in range(ring):
                    for s in (-1, 0, 1):
                        w = 1 if 2 < d < ring - 2 else 0
                        x = 15.5 + math.cos(a) * d - math.sin(a) * s * w * 1.2
                        y = 15.5 + math.sin(a) * d + math.cos(a) * s * w * 1.2
                        c = at(CORAL, 2.4 + k * 0.6 + d * 0.06)
                        p.glow(x, y, c) if k else p.dot(x, y, c)
        disc(p, FIRE, 2.4, True)

    def shell(p):
        for y in range(16, 32):
            for x in range(4, 28):
                dx, dy = x - 15.5, 31 - y
                d, a = math.hypot(dx, dy), math.atan2(dy, dx)
                if d < 13.5 + abs(math.sin(a * 5)):
                    p.dot(x, y, at(CORAL, 3.4 if abs(math.sin(a * 5)) > 0.35 else 1.9))

    return dict(
        faces=[face(i) for i in range(4)], pillars=[pillar, pillar], special=[spout, face(2)],
        floors=[floor(i) for i in range(8)], caps=[cap, cap], trims=[trim, trim],
        mats=[lambda p: blocks(p, SEA, 32, 32, 32, 3), lambda p: fill(p, GOLD, lambda x, y: 2.4 + (y < 3) - (y > 28), 0.25), lambda p: fill(p, ALGA, lambda x, y: 1.9, 0.7), lambda p: fill(p, CORAL, lambda x, y: 2.2, 0.6)],
        tall=[kelp, lambda p: vine(p, ALGA, 6, 0.8), kelp, lambda p: vine(p, ALGA, 3, 0.9)],
        small=[coral, lily, lotus, shell, lambda p: tuft(p, 8, 22, ALGA, 0.35, 2.4), lambda p: heap(p, SEA, 12), lambda p: pot(p, SEA, GOLD), bones],
    )


def swamp():
    """No stone at all: banks of mud held up by drowned roots."""

    def tangle(p, n, ramp=ROT):
        for i in range(n):
            x, wide = p.r.uniform(0, 32), p.r.uniform(1.5, 3.4)
            sway, q = p.r.uniform(2, 5), p.r.uniform(0, math.tau)
            y0 = p.r.randrange(0, p.h // 3)
            for y in range(y0, p.h):
                cx = x + sway * math.sin(y * 0.11 + q)
                w = wide * (0.7 + 0.5 * y / p.h)
                for d in range(-int(w) - 1, int(w) + 2):
                    if abs(d) <= w:
                        k = 2.5 - d / w * 1.3 - (0.7 if (y * 3 + d * 7 + i) % 11 == 0 else 0)
                        p.dot((cx + d) % 32, y, at(ramp, k))
                p.shade(int((cx + w + 1) % 32), y, 0.6)

    def face(kind):
        def go(p):
            w = Wave(p.r, h=64)
            fill(p, MUD, lambda x, y: 1.4 + 0.8 * w(x, y) + (0.5 if y % 13 < 2 else 0), 0.3)
            tangle(p, 4 + kind)
            top = Wave(p.r)
            for x in range(32):
                for y in range(int(8 + 5 * top(x, 0))):
                    p.dot(x, y, MOSS[p.r.choice([0, 1, 1, 2, 3])])
            if kind == 2:
                for x, y, s in ((7, 40, 4), (22, 28, 5), (14, 50, 3)):
                    for dy in range(-s, 1):
                        for dx in range(-s, s + 1):
                            if math.hypot(dx, dy * 1.4) < s:
                                p.glow(x + dx, y + dy, at(SPORE, 3.4 + dy * 0.3))
            foot(p, 22, 0.55)
        return go

    def trunk(p):
        q = Wave(p.r, h=64)
        for y in range(64):
            for x in range(32):
                u = (x + 0.5) / 16 - 1
                k = 1.9 + 0.9 * math.cos((u + 0.4) * 1.6) - 0.6
                k += 0.8 * math.sin(math.tau * (4 * x / 32 + 0.35 * q(x, y)))
                p.dot(x, y, at(ROT, k + p.r.uniform(-0.2, 0.2)))
        fill(p, MOSS, lambda x, y: 1.7 if q(x + 9, y) > 0.35 and x < 20 else None, 0.7)

    def floor(i):
        def go(p):
            w, v = Wave(p.r), Wave(p.r, most=2)
            for y in range(32):
                for x in range(32):
                    if v(x, y) > 0.62 - 0.12 * i:
                        p.dot(x, y, at(MOSS, 1.0 + w(x, y) * 0.8 + p.r.uniform(-0.5, 0.6)))
                    else:
                        p.dot(x, y, at(MUD, 1.9 + w(x, y) * 0.8 + p.r.uniform(-0.25, 0.25)))
            if i % 3 == 1:
                x, y = p.r.uniform(0, 32), 0
                while y < 32:
                    for d in range(3):
                        p.dot((x + d) % 32, y, ROT[[3, 2, 0][d]])
                    x += p.r.uniform(-1.2, 1.2)
                    y += 1
            for _ in range(4):
                x, y = p.r.randrange(3, 29), p.r.randrange(5, 31)
                for d in range(p.r.randint(2, 5)):
                    p.dot(x + d * 0.4, y - d, MOSS[min(4, 2 + d // 2)])
        return go

    def cap(p):
        w = Wave(p.r)
        fill(p, MOSS, lambda x, y: 1.4 + w(x, y), 0.6)
        for _ in range(16):
            x, y = p.r.randrange(32), p.r.randrange(32)
            for d in range(4):
                p.dot((x + d % 2) % 32, (y - d) % 32, MOSS[min(4, 2 + d // 2)])

    def roots(p):
        fill(p, ROT, lambda x, y: 0.9, 0.3)
        tangle(p, 12)

    def hang(p):
        for x in range(1, 31):
            if p.r.random() < 0.25:
                continue
            n = p.r.randrange(10, 58) * (0.6 + 0.4 * math.sin(x * 0.4))
            for y in range(int(n)):
                if (y * 3 + x) % 7:
                    p.dot(x + (y % 9 == 0), y, at([ROT[1], MOSS[1], MOSS[2], MOSS[3], MOSS[4]], 2.0 - y / 40 + p.r.uniform(-0.6, 0.6)))

    def reeds(p):
        for _ in range(9):
            x = p.r.uniform(5, 27)
            n = p.r.uniform(30, 58)
            blade(p, x, 63, n, p.r.uniform(-0.12, 0.12), MOSS, 2.2)
        for _ in range(4):
            x, top = p.r.uniform(7, 25), p.r.randrange(6, 22)
            for y in range(top, 63):
                p.dot(x, y, MOSS[1])
            for y in range(top + 2, top + 12):
                for d in (-1, 0, 1):
                    p.dot(x + d, y, BARK[3 if d < 0 else 2 if d == 0 else 1])

    def glowcaps(p):
        for x, h, w in ((8, 9, 5), (20, 17, 8), (27, 6, 4)):
            cap_shroom(p, x, 31, h, w, PALE, SPORE)

    def pads(p):
        for x, y, s in ((10, 12, 7), (22, 20, 6), (12, 25, 4)):
            for dy in range(-s, s + 1):
                for dx in range(-s, s + 1):
                    if math.hypot(dx, dy) < s and not (dx > 0 and abs(dy) < dx * 0.3):
                        p.dot(x + dx, y + dy, at(MOSS, 2.3 - (0.8 if math.hypot(dx, dy) > s - 1.3 else 0) - dy * 0.05))

    def knees(p):
        for x, h, w in ((9, 13, 5), (18, 21, 7), (26, 10, 4)):
            for i in range(h):
                half = w * (1 - i / h) ** 0.6 * 0.5
                for d in range(-int(half), int(half) + 1):
                    p.dot(x + d, 31 - i, at(ROT, 2.7 - d / max(1, half) * 1.2))

    return dict(
        faces=[face(i) for i in range(4)], pillars=[trunk, trunk], special=[face(2), face(3)],
        floors=[floor(i) for i in range(8)], caps=[cap, cap], trims=[cap, roots],
        mats=[lambda p: fill(p, MUD, lambda x, y: 1.8, 0.5), roots, lambda p: fill(p, MOSS, lambda x, y: 1.6, 0.8), lambda p: fill(p, SPORE, lambda x, y: 2.8, 0.4, lit=True)],
        tall=[hang, hang, reeds, reeds],
        small=[glowcaps, pads, knees, lambda p: tuft(p, 11, 26, MOSS, 0.3), lambda p: heap(p, MUD, 10), lambda p: tuft(p, 8, 14, MOSS, 0.6), bones],
    )


def tomb():
    """A buried king's halls: painted sandstone, and the desert coming in."""

    def glyph(p, x, y, kind):
        inks = [LAPIS[2], BLOOD[3], GOLD[1], ALGA[2]]
        c = inks[kind % 4]
        shapes = [
            ["..###..", ".#...#.", "#..#..#", ".#...#.", "..###..", "...#...", "..#.#.."],
            ["#......", "##...#.", "#####..", ".#.##..", ".#..#..", "##..##.", "......."],
            [".#####.", "#.....#", "#######", "...#...", "..###..", "...#...", "...#..."],
            ["...#...", "..###..", ".#.#.#.", "#..#..#", "...#...", "..#.#..", ".##.##."],
            ["~.~.~.~", ".~.~.~.", ".......", "#######", ".......", "~.~.~.~", ".~.~.~."],
            ["..##...", ".#..#..", "....#..", "..##...", ".#.....", ".#####.", "......."],
        ]
        for j, row in enumerate(shapes[kind % len(shapes)]):
            for i, ch in enumerate(row):
                if ch != ".":
                    p.dot(x + i, y + j, c)

    def face(kind):
        def go(p):
            blocks(p, SANDSTONE, 16, 14, 20)
            band(p, 3, 8, SANDSTONE, 2.8)
            for x in range(32):
                p.dot(x, 5, LAPIS[2] if (x // 4) % 2 else GOLD[3])
                p.dot(x, 6, LAPIS[1] if (x // 4) % 2 else GOLD[2])
            for x in range(32):
                for y in range(20, 42):
                    p.shade(x, y, 1.10)
                p.dot(x, 19, SANDSTONE[0])
                p.dot(x, 42, SANDSTONE[0])
            if kind != 3:
                for i in range(3):
                    for j in range(2):
                        glyph(p, 2 + i * 10, 22 + j * 10, p.r.randrange(24))
            else:
                # Somebody important, walking the way they always do.
                for y in range(20, 42):
                    for x in range(9, 24):
                        body = abs(x - 16) < 3 and 26 < y < 35 or abs(x - 16) < 2.4 and 21 < y < 26
                        legs = y >= 35 and (abs(x - 14 + (y - 35) * 0.3) < 1.2 or abs(x - 18 - (y - 35) * 0.3) < 1.2)
                        arm = y in (28, 29) and 16 < x < 23
                        if body or legs or arm:
                            p.dot(x, y, BLOOD[3] if y < 31 else PALE[4] if y < 36 else BLOOD[3])
                for y in range(20, 38):
                    p.dot(23, y, GOLD[3])
                for x in range(13, 20):
                    p.dot(x, 20, LAPIS[2])
            if kind == 1:
                cracks(p, SANDSTONE[0], 3, 30)
            growth(p, SANDSTONE, 7, 0.9, 5)
            foot(p, 10, 0.25)
        return go

    def pillar(p):
        column(p, SANDSTONE, 6, 2.5)
        for y0, c in ((2, LAPIS), (6, GOLD), (10, BLOOD), (30, GOLD), (33, LAPIS), (52, BLOOD), (56, GOLD)):
            for y in range(y0, y0 + 3):
                for x in range(32):
                    p.dot(x, y, at(c, 3.0 - x * 0.06 - (y - y0) * 0.3))
        for i in range(4):
            glyph(p, 1 + i * 8, 17, p.r.randrange(24))
            glyph(p, 1 + i * 8, 40, p.r.randrange(24))

    def false_door(p):
        blocks(p, SANDSTONE, 16, 14, 20)
        for n, (x0, y0) in enumerate(((3, 10), (6, 15), (9, 20))):
            for y in range(y0, 64):
                for x in range(x0, 32 - x0):
                    p.dot(x, y, at(SANDSTONE, 2.7 - n * 0.55))
                p.dot(x0, y, SANDSTONE[4 - n])
                p.dot(31 - x0, y, SANDSTONE[0])
        # The face on the lid.
        for y in range(24, 62):
            for x in range(9, 23):
                d = math.hypot((x - 15.5) * 1.1, (y - 31) * 0.95)
                if d < 6.6:
                    stripe = d > 4.2 or y < 27
                    p.dot(x, y, (LAPIS[2] if y % 2 else GOLD[3]) if stripe else GOLD[4 if x < 16 else 3])
                elif y > 34 and abs(x - 15.5) < 6.5 - (y - 34) * 0.09:
                    p.dot(x, y, [LAPIS[2], GOLD[3], BLOOD[2], GOLD[3]][(y // 2 + abs(int(x - 15.5)) // 2) % 4])
        for x in (13, 17):
            p.glow(x, 31, FIRE[4])

    def floor(i):
        def go(p):
            half = 32 if i % 2 else 16
            w = Wave(p.r)
            for y in range(32):
                for x in range(32):
                    u, v = x % half, y % half
                    k = 2.2 + 0.35 * ((x // half + y // half) % 2) + 0.3 * w(x, y)
                    if u == half - 1 or v == half - 1:
                        k = 0.7
                    elif u == 0 or v == 0:
                        k += 0.6
                    p.dot(x, y, at(SANDSTONE, k + p.r.uniform(-0.15, 0.15)))
            if i in (2, 4):
                cracks(p, SANDSTONE[0], 2, 18)
            if i == 3:
                for y in range(32):
                    for x in range(32):
                        d = math.hypot(x - 15.5, y - 15.5)
                        if 10 < d < 12.5 or d < 4 or (5 < d < 10 and int((math.atan2(y - 15.5, x - 15.5) + math.pi) / math.tau * 24) % 3 == 0):
                            p.dot(x, y, LAPIS[2] if 10 < d < 12.5 else GOLD[2])
            if i > 4:
                fill(p, SAND, lambda x, y: 2.6 + w(x + 5, y) if w(x, y) > 0.7 - 0.25 * (i - 4) else None, 0.3)
        return go

    def cap(p):
        blocks(p, SANDSTONE, 16, 16, 20, 3)
        w = Wave(p.r)
        fill(p, SAND, lambda x, y: 2.8 if w(x, y) > 0.1 else None, 0.4)

    def trim(p):
        band(p, 0, 32, SANDSTONE, 2.8)
        for x in range(32):
            for y in range(8, 24):
                d = abs((x % 16) - 7.5) * 1.1 + (y - 8) * 0.0
                if d < 5.5 - abs(y - 16) * 0.35:
                    p.dot(x, y, LAPIS[2] if d < 2.5 else GOLD[3])

    def jackal(p):
        for y in range(64):
            for x in range(32):
                dx = x - 15.5
                ears = y < 14 and (abs(dx + 5) < (y - 1) * 0.22 or abs(dx - 5) < (y - 1) * 0.22)
                head = 10 < y < 24 and abs(dx) < 7.2 - max(0, y - 17) * 0.7
                collar = 24 <= y < 30 and abs(dx) < 9
                body = 30 <= y < 56 and abs(dx) < 8.5 - (y - 30) * 0.05
                base = y >= 56
                if base:
                    p.dot(x, y, at(SANDSTONE, 3.0 - dx * 0.04 - (1.5 if y == 63 else 0) + (0.8 if y == 56 else 0)))
                elif collar:
                    p.dot(x, y, [GOLD[3], LAPIS[2], GOLD[2]][(y + int(abs(dx)) // 2) % 3])
                elif ears or head or body:
                    p.dot(x, y, at(BASALT, 2.7 - dx * 0.14 + (0.6 if body and y % 7 == 0 else 0)))
        for x in (12, 19):
            for d in range(2):
                p.glow(x + d - 1, 17, FIRE[4 - d])

    return dict(
        faces=[face(i) for i in range(4)], pillars=[pillar, pillar], special=[false_door, face(3)],
        floors=[floor(i) for i in range(8)], caps=[cap, cap], trims=[trim, trim],
        mats=[lambda p: blocks(p, SANDSTONE, 16, 16, 22, 3), lambda p: fill(p, GOLD, lambda x, y: 2.4 + (y < 3) - (y > 28), 0.25), lambda p: fill(p, SAND, lambda x, y: 2.6 + 0.6 * math.sin(math.tau * (y * 3 + 3 * math.sin(math.tau * x / 32)) / 32), 0.3), lambda p: fill(p, BASALT, lambda x, y: 2.2, 0.3)],
        tall=[jackal, lambda p: vine(p, BARK, 2, 0.2), jackal],
        small=[lambda p: pot(p, CLAY, LAPIS, 16, 22), lambda p: pot(p, SANDSTONE, BLOOD, 14, 17, 7), lambda p: heap(p, SANDSTONE, 13), lambda p: heap(p, SAND, 9), lambda p: heap(p, GOLD, 9), lambda p: tuft(p, 7, 14, BARK, 0.6, 1.4), bones],
    )


def amber():
    """The inside of a hollow tree, bleeding resin."""

    def bark(p, veins, h=64):
        w = Wave(p.r, h=h, most=3)
        for y in range(p.h):
            for x in range(p.w):
                u = 5 * x / 32 + 0.45 * w(x, y)
                ridge = math.sin(math.tau * u)
                k = 1.8 + 1.3 * ridge
                if veins and ridge < -0.86:
                    t = w(x + 11, y)
                    if t > 0.5:
                        p.glow(x, y, at(RESIN, 2.2 + 1.4 * t))
                        continue
                p.dot(x, y, at(BARK, k + p.r.uniform(-0.3, 0.3)))

    def knot(p, x0, y0, s, lit):
        for y in range(p.h):
            for x in range(p.w):
                d = math.hypot(x - x0, (y - y0) * 0.72)
                if d < s:
                    if lit and d < s - 3:
                        p.glow(x, y, at(RESIN, 3.9 - d * 0.32 - (x - x0) * 0.08))
                    else:
                        p.dot(x, y, at(BARK, 1.2 + 1.8 * (int(d) % 3 == 0)))

    def face(kind):
        def go(p):
            bark(p, kind in (1, 2))
            if kind == 2:
                knot(p, 16, 28, 11, True)
            if kind == 3:
                knot(p, 13, 34, 8, False)
                for y0 in (18, 30, 44):
                    for x in range(18, 32):
                        for d in range(3):
                            p.dot(x, y0 + d - (x - 18) * 0.12, at(LEAF, 3.2 - d))
            growth(p, LEAF, 8, 0.8, 4)
            foot(p, 14, 0.4)
        return go

    def trunk(p):
        bark(p, True)
        for y in range(64):
            for x in range(32):
                u = (x + 0.5) / 16 - 1
                p.shade(x, y, 0.62 + 0.5 * math.cos((u + 0.4) * 1.3))

    def floor(i):
        def go(p):
            w = Wave(p.r)
            fill(p, SOIL, lambda x, y: 1.2 + 0.6 * w(x, y), 0.3)
            for _ in range(16 + 11 * i):
                x, y, a = p.r.uniform(0, 32), p.r.uniform(0, 32), p.r.uniform(0, math.tau)
                k = p.r.uniform(0.5, 2.7)
                for d in range(-2, 3):
                    for s in (0, 1):
                        if abs(d) == 2 and s:
                            continue
                        p.dot((x + math.cos(a) * d - math.sin(a) * s) % 32, (y + math.sin(a) * d + math.cos(a) * s) % 32, at(LEAF, k - 0.5 * s))
            if i % 4 == 2:
                x = p.r.uniform(6, 26)
                for y in range(32):
                    cx = x + 4 * math.sin(math.tau * y / 32)
                    for d in range(-2, 3):
                        p.dot((cx + d) % 32, y, at(BARK, 2.8 - (d + 2) * 0.6))
        return go

    def cap(p):
        for y in range(32):
            for x in range(32):
                d = math.hypot(x - 15.5, y - 15.5)
                p.dot(x, y, at(BARK, 2.6 + 0.9 * math.sin(d * 1.3)))
        for _ in range(26):
            x, y, k = p.r.randrange(32), p.r.randrange(32), p.r.uniform(1, 3.6)
            for dx, dy in ((0, 0), (1, 0), (0, 1), (2, 1)):
                p.dot((x + dx) % 32, (y + dy) % 32, at(LEAF, k))

    def drip(p):
        for i in range(6):
            x, n = p.r.uniform(3, 29), p.r.randrange(14, 60)
            for y in range(n):
                w = 1.6 * (1 - y / n) + (1.8 if y > n - 5 else 0)
                for d in range(-int(w), int(w) + 1):
                    p.glow(x + d, y, at(RESIN, 2.6 - d * 0.5 + (0.8 if y > n - 5 else 0)))

    def lump(p):
        for x, h, w, a in ((9, 14, 6, -0.12), (17, 24, 8, 0.02), (25, 12, 6, 0.18)):
            shard(p, x, 31, h, w, a, RESIN, True)

    def bracket(p):
        for y0, half in ((12, 9), (20, 12), (28, 8)):
            for d in range(-half, half + 1):
                for v in range(5):
                    if v < 5 * math.sqrt(1 - (d / (half + 0.5)) ** 2):
                        p.dot(16 + d, y0 + v, at(LEAF, 3.6 - v * 0.7))

    def garland(p):
        for i in range(8):
            x, n = p.r.uniform(2, 30), p.r.randrange(16, 60)
            for y in range(n):
                p.dot(x, y, BARK[1])
                if y % 3 == i % 3:
                    s = p.r.choice([-1, 1])
                    k = p.r.uniform(1.2, 3.7)
                    for dx, dy in ((s, 0), (2 * s, 0), (s, 1), (2 * s, 1), (3 * s, 1)):
                        p.dot(x + dx, y + dy, at(LEAF, k))

    return dict(
        faces=[face(i) for i in range(4)], pillars=[trunk, trunk], special=[face(2), face(3)],
        floors=[floor(i) for i in range(8)], caps=[cap, cap], trims=[lambda p: bark(p, False, 32), lambda p: bark(p, True, 32)],
        mats=[lambda p: bark(p, False, 32), lambda p: fill(p, RESIN, lambda x, y: 2.4 - (x + y) * 0.02, 0.3, lit=True), lambda p: floor(7)(p), lambda p: fill(p, BARK, lambda x, y: 2.8 + 0.6 * math.sin(math.hypot(x - 16, y - 16) * 1.4), 0.2)],
        tall=[garland, drip, garland, drip],
        small=[lump, bracket, lambda p: heap(p, LEAF, 9), lambda p: tuft(p, 8, 20, LEAF, 0.45, 2.6), lambda p: cap_shroom(p, 16, 31, 12, 9, PALE, LEAF, False), lambda p: heap(p, BARK, 9), bones],
    )


def ice():
    """A cave in a glacier."""

    def face(kind):
        def go(p):
            facets(p, ICE, 2 + kind % 2, 2.0, 1.7, 2.9, None, 0.5, 0.7)
            for y in range(64):
                for x in range(32):
                    p.shade(x, y, 1.12 - 0.42 * y / 64)
            if kind == 2:
                # Somebody who did not get out.
                for y in range(18, 56):
                    for x in range(6, 26):
                        dx = x - 15.5
                        if math.hypot(dx, y - 24) < 4.4 or (28 < y < 46 and abs(dx) < 5) or (45 < y < 56 and 0.8 < abs(dx) < 4.2) or (30 < y < 34 and abs(dx) < 8):
                            p.dot(x, y, at(ICE, 0.35 + 0.3 * p.r.random()))
            if kind == 3:
                cracks(p, ICE[4], 5, 30)
            top = Wave(p.r)
            for x in range(32):
                for y in range(int(7 + 4 * top(x, 0))):
                    p.dot(x, y, at(SNOW, 3.4 - y * 0.12 + p.r.uniform(-0.2, 0.2)))
            growth(p, SNOW, 7, 1.0, 5)
        return go

    def pillar(p):
        for y in range(64):
            for x in range(32):
                u = (x + 0.5) / 16 - 1
                k = 2.4 + 1.2 * math.cos((u + 0.5) * 2.2) - 0.6 + 0.6 * math.sin(math.tau * 3 * x / 32 + y * 0.05)
                p.dot(x, y, at(ICE, k + p.r.uniform(-0.12, 0.12)))
        cracks(p, ICE[4], 3, 22)

    def floor(i):
        def go(p):
            w = Wave(p.r, most=2)
            fill(p, SNOW, lambda x, y: 2.6 + 0.7 * w(x, y), 0.16)
            if i % 3 == 0:
                q = Pic(p.r)
                facets(q, ICE, 3, 2.5, 1.0, 3.9)
                for y in range(32):
                    for x in range(32):
                        if w(x, y) < -0.15:
                            p.dot(x, y, q.px[y][x])
            for _ in range(5):
                x, y = p.r.randrange(32), p.r.randrange(32)
                p.dot(x, y, SNOW[4])
                p.dot((x + 1) % 32, y, SNOW[1])
        return go

    def cap(p):
        w = Wave(p.r, most=2)
        fill(p, SNOW, lambda x, y: 3.0 + 0.6 * w(x, y), 0.15)

    def icicles(p):
        x = 1
        while x < 31:
            n, w = p.r.randrange(8, 52) * p.r.choice([0.5, 1, 1]), p.r.uniform(2, 5)
            for y in range(int(n)):
                half = w * (1 - y / n) * 0.5 + 0.3
                for d in range(-int(half + 0.5), int(half + 0.5) + 1):
                    if abs(d) <= half + 0.2:
                        p.dot(x + w / 2 + d, y, at(ICE, 3.7 if d < 0 else 4 if d == 0 else 2.2))
            x += w + p.r.uniform(-0.5, 1)

    def crystals(p):
        for x, h, w, a in ((8, 15, 6, -0.25), (13, 24, 7, -0.06), (20, 29, 8, 0.06), (26, 14, 6, 0.28)):
            shard(p, x, 31, h, w, a, ICE, True)

    return dict(
        faces=[face(i) for i in range(4)], pillars=[pillar, pillar], special=[face(2), face(3)],
        floors=[floor(i) for i in range(8)], caps=[cap, cap], trims=[cap, lambda p: facets(p, ICE, 3, 2.6, 1.2, 3.9)],
        mats=[lambda p: facets(p, ICE, 2, 2.6, 1.0, 3.9), cap, lambda p: fill(p, ICE, lambda x, y: 3.2, 0.3, lit=True), lambda p: facets(p, STONE, 3, 2, 1, 0.5)],
        tall=[icicles, icicles, icicles, icicles],
        small=[crystals, lambda p: heap(p, SNOW, 9), lambda p: heap(p, ICE, 12), lambda p: heap(p, SNOW, 5), lambda p: tuft(p, 7, 18, ICE, 0.7, 2.4), lambda p: heap(p, STONE, 10), bones],
    )


def lava():
    """Raw black rock, and what is under it."""

    def ember(p, reach):
        w = Wave(p.r, h=p.h)

        def seam(x, y):
            t = (y - (p.h - reach)) / reach + 0.35 * w(x, y)
            return at(LAVA, 0.6 + 2.8 * t) if t > 0.15 else None
        return seam

    def face(kind):
        def go(p):
            facets(p, BASALT, 3 + kind % 2, 1.9, 1.7, 0.2, ember(p, [5, 30, 60, 12][kind]), 0.7, 1.1)
            for y in range(40, 64):
                t = (y - 40) / 24
                for x in range(32):
                    c = p.px[y][x]
                    if c and not p.lit[y][x]:
                        p.px[y][x] = lerp(c, LAVA[1], 0.24 * t * t)
        return go

    def pillar(p):
        """Basalt columns."""
        for y in range(64):
            for x in range(32):
                u = x % 11
                step = y - [3, 9, 0][min(2, x // 11)]
                k = 2.8 - u * 0.24 if step > 0 else 3.6
                if u == 10:
                    k = 0
                if step % 19 == 0:
                    k = 0.6
                p.dot(x, y, at(BASALT, k + p.r.uniform(-0.2, 0.2)))

    def floor(i):
        def go(p):
            w = Wave(p.r)

            def seam(x, y):
                return at(LAVA, 1.6 + 1.6 * w(x, y)) if i >= 5 and w(x, y) > -0.1 else None
            facets(p, BASALT, 3 if i % 2 else 2, 2.1, 1.1, 0.4, seam, 1.0, 1.0)
        return go

    def cap(p):
        facets(p, BASALT, 3, 1.4, 1.2, 0.2)

    def spikes(p):
        for x, h, w in ((7, 26, 7), (17, 52, 11), (26, 34, 8)):
            for i in range(h):
                half = w * (1 - i / h) * 0.5
                for d in range(-int(half + 0.5), int(half + 0.5) + 1):
                    k = 3.0 - (d / max(half, 1)) * 1.4 - (0.6 if (i + d) % 7 == 0 else 0)
                    c = at(BASALT, k)
                    p.dot(x + d, 63 - i, lerp(c, LAVA[1], max(0, 0.4 - i / 30)))

    def glass(p):
        dark = [BASALT[0], BASALT[0], (40, 30, 48), (90, 70, 104), (210, 180, 220)]
        for x, h, w, a in ((8, 16, 7, -0.2), (16, 27, 8, 0.03), (25, 15, 6, 0.25)):
            shard(p, x, 31, h, w, a, dark)

    def coals(p):
        heap(p, BASALT, 8)
        for y in range(32):
            for x in range(32):
                if p.px[y][x] and p.r.random() < 0.18:
                    p.glow(x, y, LAVA[p.r.choice([1, 2, 2, 3])])

    return dict(
        faces=[face(i) for i in range(4)], pillars=[pillar, pillar], special=[face(2), face(1)],
        floors=[floor(i) for i in range(8)], caps=[cap, cap], trims=[cap, pillar_top(BASALT)],
        mats=[lambda p: facets(p, BASALT, 3, 2.2, 1.2, 0.3), lambda p: fill(p, LAVA, lambda x, y: 2.6, 0.7, lit=True), cap, lambda p: facets(p, BASALT, 2, 1.4, 1, 0.1)],
        tall=[spikes, spikes, spikes, spikes],
        small=[glass, coals, lambda p: heap(p, BASALT, 13), glass, lambda p: heap(p, BASALT, 7), coals, lambda p: bones(p, [BASALT[0], BASALT[1], BASALT[3], (134, 118, 108), (170, 152, 136)])],
    )


def pillar_top(ramp):
    def go(p):
        for y in range(32):
            for x in range(32):
                hexed = (x + (y // 10 % 2) * 6) % 11 == 0 or y % 10 == 0
                p.dot(x, y, at(ramp, 0.3 if hexed else 3.0 + p.r.uniform(-0.3, 0.3)))
    return go


def machine():
    """The inside of a clockwork god that stopped."""

    def plate(p, x0, y0, x1, y1, ramp, tone=2.0):
        for y in range(y0, y1):
            for x in range(x0, x1):
                k = tone + 0.35 * math.sin((x - y) * 0.2) + (1.1 if x == x0 or y == y0 else 0)
                if x == x1 - 1 or y == y1 - 1:
                    k = 0.3
                p.dot(x, y, at(ramp, k + p.r.uniform(-0.16, 0.16)))
        for x in (x0 + 2, x1 - 4):
            for y in (y0 + 2, y1 - 4):
                p.dot(x, y, ramp[4])
                p.dot(x + 1, y, ramp[3])
                p.dot(x, y + 1, ramp[3])
                p.dot(x + 1, y + 1, ramp[0])

    def rusted(p, much):
        w = Wave(p.r, h=p.h)
        for y in range(p.h):
            for x in range(p.w):
                if w(x, y) > 1 - much and p.r.random() < 0.7 and p.px[y][x] and not p.lit[y][x]:
                    p.dot(x, y, at(RUST, 1.6 + w(x, y) + p.r.uniform(-0.4, 0.4)))

    def stripes(p, y0, y1):
        for y in range(y0, y1):
            for x in range(p.w):
                p.dot(x, y, at(HAZARD, 2.6) if (x + y) % 16 < 8 else at(IRON, 0.8))
        for x in range(p.w):
            p.dot(x, y0, IRON[0])

    def face(kind):
        def go(p):
            plate(p, 0, 0, 32, 10, BRASS, 1.9)
            if kind == 0:
                plate(p, 0, 10, 32, 54, STEEL)
            elif kind == 1:
                plate(p, 0, 10, 16, 54, STEEL, 2.2)
                plate(p, 16, 10, 32, 32, STEEL, 1.8)
                plate(p, 16, 32, 32, 54, RUST, 2.0)
            elif kind == 2:
                plate(p, 0, 10, 32, 54, STEEL)
                for y in range(16, 44):
                    for x in range(5, 27):
                        p.dot(x, y, at(STEEL, 0.2) if (y - 16) % 5 > 1 else at(STEEL, 3.2 - (y - 16) % 5))
                    if (y - 16) % 5 == 3:
                        for x in range(6, 26):
                            p.glow(x, y, at(LAVA, 1.2 + 0.04 * (y - 16)))
            else:
                plate(p, 0, 10, 32, 54, BRASS, 1.7)
                for cx, cy, s in ((10, 22, 7), (23, 21, 5), (12, 40, 5), (23, 38, 7)):
                    turn = p.r.uniform(-2.2, 0.4)
                    for y in range(cy - s, cy + s + 1):
                        for x in range(cx - s, cx + s + 1):
                            d = math.hypot(x - cx, y - cy)
                            if d < s - 1.2:
                                p.glow(x, y, ARC[3] if d > s - 2.6 and (x + y) % 2 else PALE[4])
                            elif d < s + 0.4:
                                p.dot(x, y, BRASS[4 if x + y < cx + cy else 1])
                    for d in range(s - 1):
                        p.dot(cx + math.cos(turn) * d, cy + math.sin(turn) * d, BLOOD[2])
            rusted(p, 0.42)
            stripes(p, 54, 61)
            for y in range(61, 64):
                for x in range(32):
                    p.dot(x, y, IRON[0])
        return go

    def beam(p):
        for y in range(64):
            for x in range(32):
                flange = x < 8 or x > 23
                k = (3.0 - (x % 24) * 0.14) if flange else 1.3
                if x in (8, 9):
                    k = 0.3
                p.dot(x, y, at(RUST if not flange else STEEL, k + p.r.uniform(-0.15, 0.15)))
        for y in range(4, 64, 8):
            for x in (3, 27):
                for dx, dy, c in ((0, 0, 4), (1, 0, 3), (0, 1, 3), (1, 1, 0)):
                    p.dot(x + dx, y + dy, STEEL[c])
        for y in range(64):
            for x in range(10, 22):
                if (y + x) % 20 < 3 or (y - x) % 20 < 3:
                    p.dot(x, y, at(STEEL, 2.6))
        rusted(p, 0.5)

    def furnace(p):
        plate(p, 0, 0, 32, 64, IRON, 1.8)
        for y in range(64):
            for x in range(32):
                d = math.hypot(x - 15.5, y - 32)
                if d < 13:
                    if d > 10:
                        p.dot(x, y, at(BRASS, 2.6 - (x + y - 47) * 0.07))
                    elif (x - 3) % 6 < 2:
                        p.dot(x, y, IRON[0])
                    else:
                        p.glow(x, y, at(FIRE, 4.4 - d * 0.18 - (32 - y) * 0.10))
        for y in range(4, 14):
            for x in range(8, 24):
                p.dot(x, y, at(BRASS, 2.8 - (y - 4) * 0.2))
        for x in range(10, 22, 3):
            p.glow(x, 9, ARC[3])
            p.glow(x + 1, 9, ARC[4])

    def floor(i):
        def go(p):
            if i in (3, 6):
                for y in range(32):
                    for x in range(32):
                        a, b = x % 8, y % 8
                        if x in (0, 31) or y in (0, 31):
                            p.dot(x, y, at(BRASS, 1.6))
                        elif a < 2 or b < 2:
                            p.dot(x, y, at(STEEL, 3.0 - max(a if a < 2 else 0, b if b < 2 else 0) * 0.9))
                        elif i == 6:
                            c = at(LAVA, 1.2 + p.r.uniform(-0.5, 0.5))
                            p.glow(x, y, c)
                        else:
                            p.dot(x, y, IRON[0])
                return
            ramp = [STEEL, STEEL, BRASS, None, STEEL, RUST, None, STEEL][i]
            if i % 2:
                plate(p, 0, 0, 32, 32, ramp, 1.9)
            else:
                plate(p, 0, 0, 16, 32, ramp, 1.9)
                plate(p, 16, 0, 32, 32, ramp, 2.1)
            for y in range(4, 28, 6):
                for x in range(5 + (y // 6 % 2) * 3, 28, 6):
                    if i in (0, 1, 7):
                        p.dot(x, y, ramp[3])
                        p.dot(x + 1, y + 1, ramp[3])
                        p.dot(x + 2, y + 1, ramp[0])
            if i == 7:
                for y in range(12, 20):
                    for x in range(32):
                        if (x + y) % 12 < 6:
                            p.dot(x, y, at(HAZARD, 2.0 + p.r.uniform(-0.5, 0.3)))
            rusted(p, 0.38)
        return go

    def cap(p):
        plate(p, 0, 0, 32, 32, STEEL, 1.6)
        for x in range(4, 28, 4):
            for y in range(6, 26):
                p.dot(x, y, STEEL[0])
        rusted(p, 0.45)

    def pipe(ramp):
        """Along it from left to right, with a flange at each end."""
        def go(p):
            for y in range(32):
                for x in range(32):
                    v = (y + 0.5) / 32
                    k = 0.6 + 3.2 * math.exp(-((v - 0.30) / 0.24) ** 2)
                    if x < 5:
                        k += 0.5 if x not in (0, 4) else -1.0
                    p.dot(x, y, at(ramp, k + p.r.uniform(-0.15, 0.15)))
            rusted(p, 0.35)
        return go

    def gear(p):
        for y in range(32):
            for x in range(32):
                dx, dy = x - 15.5, y - 15.5
                d, a = math.hypot(dx, dy), math.atan2(dy, dx)
                tooth = 15.6 if math.sin(a * 10) > -0.1 else 12.6
                hole = 5.2 < d < 9.6 and abs(math.sin(a * 2.5)) > 0.42
                if d < tooth and not hole and d > 1.8:
                    k = 2.3 - (dx + dy) * 0.07 - (1.0 if d > tooth - 1.1 or 9.6 < d < 10.4 else 0)
                    p.dot(x, y, at(BRASS, k + p.r.uniform(-0.15, 0.15)))
                elif d <= 1.8:
                    p.dot(x, y, IRON[1])

    def valve(p):
        for y in range(32):
            for x in range(32):
                dx, dy = x - 15.5, y - 15.5
                d, a = math.hypot(dx, dy), math.atan2(dy, dx)
                if 9.5 < d < 12.5 or d < 3 or (d < 10 and abs(math.sin(a * 2)) * d < 2.0):
                    p.dot(x, y, at(BLOOD, 2.9 - (dx + dy) * 0.07))

    def cables(p):
        for i in range(7):
            x, sway, q = 4 + i * 4, p.r.uniform(0.6, 2.6), p.r.uniform(0, 6)
            c = [IRON, RUST, IRON, BLOOD, IRON, HAZARD, IRON][i]
            for y in range(p.r.choice([64, 64, 50, 40])):
                cx = x + sway * math.sin(y * 0.09 + q)
                p.dot(cx, y, c[3])
                p.dot(cx + 1, y, c[1])
            if y < 60:
                for dx, dy in ((0, 1), (-1, 2), (1, 2), (0, 3)):
                    p.glow(cx + dx, y + dy, ARC[4])

    return dict(
        faces=[face(i) for i in range(4)], pillars=[beam, beam], special=[furnace, face(3)],
        floors=[floor(i) for i in range(8)], caps=[cap, cap], trims=[lambda p: plate(p, 0, 0, 32, 32, BRASS), lambda p: stripes(p, 0, 32)],
        mats=[lambda p: plate(p, 0, 0, 32, 32, STEEL), pipe(BRASS), pipe(RUST), pipe(STEEL)],
        tall=[cables, cables, cables, cables],
        small=[gear, valve, lambda p: heap(p, BRASS, 11), lambda p: heap(p, RUST, 12), lambda p: plate(p, 2, 6, 30, 32, RUST), lambda p: disc(p, ARC, 8, True), bones],
    )


def hive():
    """Where the dead are rendered down: petrified bone, and warm amber behind it."""

    def comb(p, n, base, lit_over, h=None):
        look = cells(p, n, 0.85)
        w = Wave(p.r, h=p.h)
        for y in range(p.h):
            for x in range(p.w):
                (d, dx, dy, t), gap = look(x, y)
                hole = d < 32 / n * (0.20 + 0.17 * t)
                if hole:
                    if t > lit_over:
                        p.glow(x, y, at(SLURRY, 3.3 - d * 0.35 + 0.3 * w(x, y)))
                    else:
                        p.dot(x, y, at(CHITIN, 0.4 + 0.1 * d))
                else:
                    k = base - (dx + dy) * 0.09 + 0.5 * w(x, y) - (0.9 if gap < 1.0 else 0)
                    if d < 32 / n * (0.20 + 0.17 * t) + 1.3:
                        k += 0.9 if dx + dy > 0 else -1.0
                    p.dot(x, y, at(BONE, k + p.r.uniform(-0.15, 0.15)))

    def face(kind):
        def go(p):
            comb(p, [4, 3, 5, 3][kind], 2.3, [0.72, 0.5, 0.85, 0.94][kind])
            if kind == 3:
                for y in range(64):
                    for x in range(32):
                        half = 9 * math.sin(math.pi * min(1, max(0, (y - 12) / 42)))
                        d = abs(x - 15.5)
                        if d < half:
                            p.glow(x, y, at(SLURRY, 2.8 - d * 0.2 - abs(y - 34) * 0.03)) if (x * 3 + y) % 9 else p.dot(x, y, SLURRY[0])
                        elif d < half + 2.4:
                            p.dot(x, y, at(CHITIN, 3.2 if x < 16 else 2))
            w = Wave(p.r)
            for x in range(32):
                for y in range(int(5 + 3 * w(x, 0))):
                    p.dot(x, y, at(CHITIN, 2.4 - y * 0.2))
            growth(p, CHITIN, 10, 0.95, 6)
        return go

    def rib(p):
        for y in range(64):
            for x in range(32):
                u = (x + 0.5) / 16 - 1
                k = 2.8 + 1.1 * math.cos((u + 0.4) * 1.7) - 0.9 - (1.2 if y % 16 in (0, 1) else 0) + (0.5 if y % 16 == 2 else 0)
                p.dot(x, y, at(BONE, k + p.r.uniform(-0.15, 0.15)))

    def floor(i):
        def go(p):
            look = cells(p, 3 if i % 2 else 2, 1.0)
            for y in range(32):
                for x in range(32):
                    (d, dx, dy, t), gap = look(x, y)
                    ramp = CHITIN if (i + int(t * 5)) % 4 else BONE
                    k = 2.3 - d * 0.10 - (dx + dy) * 0.05 + (0.6 if gap < 2.4 else 0)
                    if gap < 1.1:
                        if i >= 5 and t > 0.4:
                            p.glow(x, y, at(SLURRY, 1.4 + t))
                            continue
                        k = 0
                    p.dot(x, y, at(ramp, k + p.r.uniform(-0.15, 0.15)))
        return go

    def cap(p):
        comb(p, 4, 1.8, 2)

    def web(p):
        for a in range(9):
            t = a / 8 * math.pi
            for d in range(60):
                p.dot(15.5 + math.cos(t) * d * 0.55, math.sin(t) * d, BONE[4])
        for ring in range(8, 60, 9):
            for i in range(160):
                t = i / 160 * math.pi
                sag = 1 - 0.12 * abs(math.sin(t * 8))
                if p.r.random() < 0.88:
                    p.dot(15.5 + math.cos(t) * ring * 0.55 * sag, math.sin(t) * ring * sag, BONE[3])

    def eggs(p):
        for x, y, s in ((9, 25, 6), (22, 26, 5), (16, 20, 7), (26, 29, 3), (5, 30, 3)):
            for dy in range(-9, 9):
                for dx in range(-8, 9):
                    d = math.hypot(dx, dy * 0.78)
                    if d < s and y + dy < 32:
                        k = 3.4 - (dx + dy) * 0.14 - (1.5 if d > s - 1.1 else 0)
                        c = at(SLURRY, k)
                        p.dot(x + dx, y + dy, c, c if d < s - 2 else None)

    return dict(
        faces=[face(i) for i in range(4)], pillars=[rib, rib], special=[face(3), face(1)],
        floors=[floor(i) for i in range(8)], caps=[cap, cap], trims=[lambda p: fill(p, CHITIN, lambda x, y: 2.2 + 0.7 * math.sin(math.tau * y / 8), 0.2), cap],
        mats=[lambda p: fill(p, BONE, lambda x, y: 2.8 + 0.5 * math.sin(math.tau * y / 16), 0.25), lambda p: fill(p, SLURRY, lambda x, y: 2.7, 0.4, lit=True), lambda p: fill(p, CHITIN, lambda x, y: 2.0 + 0.6 * math.sin(math.tau * x / 16), 0.3), cap],
        tall=[web, web, web, web],
        small=[eggs, lambda p: heap(p, CHITIN, 10), bones, lambda p: heap(p, BONE, 10), lambda p: tuft(p, 7, 22, CHITIN, 0.6, 3.0), eggs, bones],
    )


def velvet():
    """A palace with a devil's heart under the floor. It would like you to stay."""

    def damask(p, y0, y1):
        for y in range(y0, y1):
            for x in range(32):
                u, v = (x + (16 if (y // 16) % 2 else 0)) % 32 - 15.5, y % 16 - 7.5
                a = math.hypot(u * 0.8, v) - 3.2 * abs(math.cos(2 * math.atan2(v, u)))
                k = 2.3 if a < 2.6 else 1.4
                p.dot(x, y, at(VELVET, k + p.r.uniform(-0.12, 0.12)))

    def face(kind):
        def go(p):
            damask(p, 0, 42)
            band(p, 2, 7, ROSEGOLD, 2.8)
            band(p, 38, 42, ROSEGOLD, 2.8)
            for y in range(42, 64):
                for x in range(32):
                    u = x % 16
                    k = 2.0 + (0.9 if u == 2 or y == 45 else 0) - (1.2 if u == 13 or y == 59 else 0)
                    if u in (0, 15) or y in (43, 62):
                        k = 1.0
                    p.dot(x, y, at(ROSE, k + p.r.uniform(-0.12, 0.12)))
            if kind == 2:
                for y in range(10, 36):
                    for x in range(5, 27):
                        d = math.hypot((x - 15.5) / 9.5, (y - 22.5) / 12)
                        if d < 0.80:
                            p.dot(x, y, at(CREAM, 1.2 + 2.2 * max(0, 1 - abs((x + y) % 26 - 10) / 6)))
                        elif d < 1.06:
                            p.dot(x, y, at(ROSEGOLD, 3.6 - (x + y - 24) * 0.06))
            if kind == 3:
                heart(p, 15.5, 22, 9)
            if kind == 1:
                w = Wave(p.r, h=64)
                fill(p, BLOOD, lambda x, y: 0.8 if y < 38 and y > 7 and w(x, y) > 0.55 else None, 0.3)
        return go

    def heart(p, cx, cy, s):
        for y in range(p.h):
            for x in range(p.w):
                u, v = (x - cx) / s, -(y - cy) / s + 0.1
                a = (u * u + v * v - 0.62) ** 3 - u * u * v ** 3 * 1.1
                if a < 0:
                    p.glow(x, y, at([VELVET[2], VELVET[3], (240, 70, 80), (255, 140, 120), (255, 214, 180)], 1.4 + 1.8 * v - u * 0.8))
                elif a < 0.09:
                    p.dot(x, y, at(ROSEGOLD, 3.2 - u))

    def pillar(p):
        column(p, CREAM, 6, 2.6)
        for y0, y1 in ((0, 9), (54, 64), (28, 32)):
            for y in range(y0, y1):
                for x in range(32):
                    p.dot(x, y, at(ROSEGOLD, 3.5 - x * 0.07 - (1.4 if y == y1 - 1 else 0)))
        for y in range(10, 53):
            x = 15.5 + 13 * math.sin(y * 0.22)
            if math.cos(y * 0.22) > -0.6:
                p.dot(x, y, FERN[1])
                p.dot(x + 1, y, FERN[2])
                if y % 7 == 0:
                    for dx, dy in ((0, 0), (1, 0), (0, 1), (1, 1), (-1, 0), (0, -1)):
                        p.dot(x + dx, y + dy, VELVET[4 if dx + dy == 0 else 3])

    def floor(i):
        def go(p):
            for y in range(32):
                for x in range(32):
                    u, v = x % 16, y % 16
                    odd = (x // 16 + y // 16) % 2
                    k = 2.2 + 0.35 * math.sin((x * 2 + y + i * 9) * 0.23) * math.sin((x - y * 2) * 0.17)
                    if u == 15 or v == 15:
                        k -= 1.4
                    elif u == 0 or v == 0:
                        k += 0.6
                    p.dot(x, y, at(CREAM if odd else ROSE, k + p.r.uniform(-0.1, 0.1)))
            for _ in range([0, 2, 0, 4, 9, 1, 14, 5][i]):
                x, y, c = p.r.randrange(31), p.r.randrange(31), p.r.choice([2, 3, 3, 4])
                for dx, dy in ((0, 0), (1, 0), (0, 1)):
                    p.dot(x + dx, y + dy, VELVET[c])
            if i in (5, 7):
                cracks(p, (255, 110, 90), 2, 22, (200, 50, 46))
        return go

    def cap(p):
        fill(p, ROSE, lambda x, y: 1.8 + (1.4 if x in (2, 3) or y in (2, 3) else 0) - (1.2 if x in (0, 31) or y in (0, 31) else 0), 0.15)

    def drape(p):
        for y in range(64):
            for x in range(32):
                pull = 1 - 0.42 * math.exp(-((y - 42) / 11) ** 2)
                u = (x - 15.5) / 15.5 / pull
                if abs(u) > 1 or (y > 60 and (x // 2) % 2):
                    continue
                k = 2.0 + 1.5 * math.sin(u * 11 + 0.6) - 0.4 * abs(u)
                if 40 <= y < 44 or y >= 57 or y < 4:
                    p.dot(x, y, at(ROSEGOLD, 2.6 + 0.8 * math.sin(u * 11)))
                else:
                    p.dot(x, y, at(VELVET, k + p.r.uniform(-0.1, 0.1)))

    def grass(p):
        tuft(p, 12, 28, ROSEGOLD, 0.45, 2.0)

    def roses(p):
        tuft(p, 6, 16, FERN, 0.5)
        for x, y in ((8, 14), (16, 9), (24, 15), (13, 20), (21, 21)):
            for dy in range(-3, 4):
                for dx in range(-3, 4):
                    d = math.hypot(dx, dy)
                    if d < 3.4:
                        p.dot(x + dx, y + dy, VELVET[4 if int(d * 2 + math.atan2(dy, dx)) % 2 else 2])

    return dict(
        faces=[face(i) for i in range(4)], pillars=[pillar, pillar], special=[face(3), face(2)],
        floors=[floor(i) for i in range(8)], caps=[cap, cap], trims=[lambda p: fill(p, ROSEGOLD, lambda x, y: 2.6 + (y < 3) - (y > 28), 0.2), cap],
        mats=[lambda p: fill(p, CREAM, lambda x, y: 2.8, 0.3), lambda p: fill(p, ROSEGOLD, lambda x, y: 2.8 + 0.5 * math.sin(x * 0.4), 0.2), lambda p: fill(p, VELVET, lambda x, y: 2.0 + 0.8 * math.sin(x * 0.8), 0.15), lambda p: fill(p, ROSE, lambda x, y: 2.0, 0.2)],
        tall=[drape, lambda p: vine(p, FERN, 5, 0.8, VELVET), drape, lambda p: vine(p, FERN, 3, 0.8, VELVET)],
        small=[grass, roses, lambda p: pot(p, ROSEGOLD, CREAM), grass, lambda p: heap(p, VELVET, 5), roses, bones],
    )


def panopticon():
    """A prison the gods built. Every stone of it is still watching."""

    def eye(p, cx, cy, s, open_, lit=True):
        look = p.r.uniform(-0.3, 0.3)
        for y in range(p.h):
            for x in range(p.w):
                u, v = (x - cx) / s, (y - cy) / s
                lid = open_ * (1 - u * u) if abs(u) < 1 else -1
                if abs(v) < lid:
                    d = math.hypot(u - look, v)
                    if d < 0.16:
                        p.dot(x, y, GOLD[0])
                    elif d < 0.42:
                        c = at(HALO, 3.2 - d * 4)
                        p.glow(x, y, c) if lit else p.dot(x, y, at(GOLD, 2))
                    else:
                        p.dot(x, y, at(MARBLE, 3.9 - abs(v) * 2.5))
                elif abs(u) < 1.12 and abs(v) < (max(lid, 0) + 0.24):
                    p.dot(x, y, at(MARBLE, 1.0 if v > 0 else 1.6))

    def face(kind):
        def go(p):
            blocks(p, MARBLE, 32, 32, 32, 3)
            w = Wave(p.r, h=64, most=3)
            for y in range(64):
                for x in range(32):
                    if abs(w(x, y)) < 0.05:
                        p.shade(x, y, 0.84)
            band(p, 3, 7, GOLD, 2.7)
            if kind == 0:
                eye(p, 15.5, 26, 12, 0.62)
            elif kind == 1:
                for cx, cy, s, o in ((8, 18, 6.5, 0.6), (23, 26, 7, 0.55), (9, 38, 7, 0.12), (24, 47, 6, 0.6)):
                    eye(p, cx, cy, s, o)
            elif kind == 2:
                cracks(p, MARBLE[0], 4, 34)
                eye(p, 16, 30, 10, 0.08)
            else:
                for y in range(12, 56):
                    for x in range(4, 28):
                        if x in (4, 27) or y in (12, 55):
                            p.dot(x, y, GOLD[3 if x == 4 or y == 12 else 1])
                        elif (x - 4) % 5 < 2:
                            p.dot(x, y, GOLD[3 if (x - 4) % 5 == 0 else 1])
                        else:
                            p.dot(x, y, (14, 13, 20))
                p.glow(13, 30, HALO[3])
                p.glow(18, 30, HALO[3])
            band(p, 57, 61, GOLD, 2.2)
            foot(p, 10, 0.25)
        return go

    def pillar(p):
        column(p, MARBLE, 6, 2.9)
        for y0 in (0, 12, 50, 58):
            for y in range(y0, y0 + 5):
                for x in range(32):
                    p.dot(x, y, at(GOLD, 3.5 - x * 0.07 - (1.2 if y == y0 + 4 else 0)))
        eye(p, 15.5, 31, 10, 0.6)

    def floor(i):
        def go(p):
            w = Wave(p.r, most=3)
            for y in range(32):
                for x in range(32):
                    k = 2.9 - (1.7 if x == 31 or y == 31 else 0) + (0.5 if x == 0 or y == 0 else 0) - (0.5 if abs(w(x, y)) < 0.06 else 0)
                    p.dot(x, y, at(MARBLE, k + p.r.uniform(-0.08, 0.08)))
            if i in (1, 5):
                for y in range(32):
                    for x in range(32):
                        d = math.hypot(x - 15.5, y - 15.5)
                        if 10.5 < d < 12.4 or (x in (15, 16) and d > 12) or (y in (15, 16) and d > 12):
                            p.dot(x, y, at(GOLD, 3.0 - (x + y) * 0.02))
                if i == 5:
                    eye(p, 15.5, 15.5, 9, 0.6)
            if i in (2, 6):
                cracks(p, MARBLE[0], 3, 22)
            if i == 3:
                for y in range(32):
                    for x in range(32):
                        if x in (15, 16) or y in (15, 16):
                            p.dot(x, y, GOLD[3 if x == 15 or y == 15 else 1])
        return go

    def cap(p):
        blocks(p, MARBLE, 32, 32, 32, 3)
        for y in range(32):
            for x in range(32):
                if x in (2, 3) or y in (2, 3):
                    p.dot(x, y, at(GOLD, 2.6))

    def chains(p):
        for x0, n in ((7, 60), (16, 40), (25, 52)):
            for y in range(n):
                u = y % 8
                if u < 6:
                    p.dot(x0 - (0 < u < 5), y, GOLD[3])
                    p.dot(x0 + (0 < u < 5), y, GOLD[1])

    def rays(p):
        for i in range(12):
            a = i / 12 * math.tau
            for d in range(6, 15 if i % 2 else 11):
                p.glow(15.5 + math.cos(a) * d, 15.5 + math.sin(a) * d, HALO[3 if d < 10 else 2])
        disc(p, HALO, 5, True)

    return dict(
        faces=[face(i) for i in range(4)], pillars=[pillar, pillar], special=[face(3), face(1)],
        floors=[floor(i) for i in range(8)], caps=[cap, cap], trims=[lambda p: fill(p, GOLD, lambda x, y: 2.6 + (y < 3) - (y > 28), 0.2), cap],
        mats=[lambda p: blocks(p, MARBLE, 32, 32, 32, 3), lambda p: fill(p, GOLD, lambda x, y: 2.7 + 0.7 * math.sin(x * 0.4), 0.2), lambda p: fill(p, HALO, lambda x, y: 3.0, 0.3, lit=True), lambda p: fill(p, MERCURY, lambda x, y: 2.8 + math.sin(y * 0.5 + math.sin(x * 0.4)), 0.2)],
        tall=[chains, chains, chains, chains],
        small=[lambda p: heap(p, MARBLE, 13), rays, lambda p: heap(p, GOLD, 8), lambda p: eye(p, 15.5, 20, 13, 0.6), lambda p: heap(p, MARBLE, 7), rays, bones],
    )


def still():
    """Where the Shifts come from: black polished stone, old gold, and nothing that moves."""

    def polish(p, ramp=ONYX, base=1.3, sheen=True):
        w = Wave(p.r, h=p.h, most=2)
        for y in range(p.h):
            for x in range(p.w):
                k = base + 0.45 * w(x, y)
                if sheen and (x + y // 2) % 32 in (6, 7, 8, 11):
                    k += 0.55
                p.dot(x, y, at(ramp, k + p.r.uniform(-0.04, 0.04), 4))

    def stars(p, n):
        for _ in range(n):
            x, y = p.r.randrange(2, p.w - 2), p.r.randrange(2, p.h - 2)
            p.dot(x, y, STARLIGHT[1], STARLIGHT[0])

    def arc(p, cx, cy, r, a0=0.0, a1=math.tau, tone=2.4):
        for i in range(int(r * 12)):
            a = a0 + (a1 - a0) * i / (r * 12)
            x, y = round(cx + math.cos(a) * r), round(cy + math.sin(a) * r)
            if 0 <= x < p.w and 0 <= y < p.h:
                lit = math.cos(a + 2.3)
                c = at(OLDGOLD, tone + 1.2 * lit)
                p.dot(x, y, c, at(OLDGOLD, 1.0) if lit > 0.75 else None)

    def rule(p, y, tone=2.6):
        for x in range(p.w):
            p.dot(x, y, at(OLDGOLD, tone + p.r.uniform(-0.3, 0.3)))
            p.dot(x, y + 1, at(OLDGOLD, tone - 1.6))

    def face(kind):
        def go(p):
            polish(p)
            stars(p, 3 if kind else 1)
            if kind == 2:
                arc(p, 15.5, 30, 11, -0.6, 3.9, tone=1.9)
                cracks(p, SLATE[2], 1, 20)
            elif kind == 3:
                arc(p, 15.5, 30, 12)
                arc(p, 15.5, 30, 8, tone=1.8)
                p.glow(15, 30, OLDGOLD[4])
                p.glow(16, 30, OLDGOLD[4])
            rule(p, 1, 2.9)
            rule(p, 48, 2.0)
            foot(p, 10, 0.3)
        return go

    def pillar(p):
        for y in range(p.h):
            for x in range(p.w):
                u = (x + 0.5) / p.w * 2 - 1
                k = 1.0 + 1.3 * math.cos((u + 0.45) * 1.5)
                if x in (8, 9):
                    k += 1.2
                p.dot(x, y, at(ONYX, k, 4))
        for y0 in (2, 30, 58):
            rule(p, y0, 2.8)

    def floor(i):
        def go(p):
            polish(p, SLATE, 1.05, sheen=i == 2)
            if i in (1, 4):
                stars(p, 2)
            if i == 3:
                for x in range(32):
                    p.dot(x, 31, at(ONYX, 1.0))
                for y in range(32):
                    p.dot(31, y, at(ONYX, 1.0))
            if i == 5:
                arc(p, 15.5, 15.5, 5, tone=1.8)
            if i == 6:
                cracks(p, ONYX[1], 2, 18)
            if i == 7:
                stars(p, 5)
        return go

    def cap(ring):
        def go(p):
            polish(p, ONYX, 2.7, sheen=False)
            stars(p, 1)
            if ring:
                stars(p, 2)
        return go

    def broken(p):
        facets(p, SLATE, 3, 2.0, 1.4, 0.8)
        # Caught by starlight, or it is lost against the black it hangs in.
        for y in range(p.h):
            for x in range(p.w):
                p.lit[y][x] = tuple(int(c * 0.34) for c in p.px[y][x][:3])

    def gold(p):
        fill(p, OLDGOLD, lambda x, y: 2.7 + 0.8 * math.sin(x * 0.4 + y * 0.1), 0.15)
        for x, y in ((5, 7), (21, 18), (12, 27)):
            p.glow(x, y, OLDGOLD[4])

    def star(p):
        fill(p, STARLIGHT, lambda x, y: 3.2, 0.3, lit=True)

    def nothing_hangs(p):
        pass

    def chips(p):
        for x, y, r in ((8, 25, 4), (19, 28, 3), (25, 23, 2)):
            for dy in range(-r, r + 1):
                for dx in range(-r, r + 1):
                    if abs(dx) + abs(dy) <= r:
                        p.dot(x + dx, y + dy, at(SLATE, 2.6 - (dx + dy) * 0.3))

    def ring(p):
        arc(p, 15.5, 22, 9, tone=2.8)
        arc(p, 15.5, 22, 6, tone=1.8)

    return dict(
        faces=[face(i) for i in range(4)], pillars=[pillar, pillar], special=[face(3), face(0)],
        floors=[floor(i) for i in range(8)], caps=[cap(False), cap(True)],
        trims=[lambda p: (polish(p), rule(p, 14)), cap(False)],
        mats=[lambda p: polish(p, ONYX, 1.7), gold, star, broken],
        tall=[nothing_hangs] * 4,
        small=[chips, ring, chips, ring, chips, ring, chips],
    )


def gathering():
    """Where the little ones come home: dark stone worn round and wet, and the trails they left."""

    def glass(p, x, y, hue, k, shine=0.34):
        c = at(SLIMES[hue], k)
        p.dot(x, y, c, tuple(int(v * shine) for v in c))

    def bead(p, x, y, r, hue):
        for dy in range(-r - 1, r + 2):
            for dx in range(-r - 1, r + 2):
                d = math.hypot(dx, dy * 1.12)
                if d <= r + 0.3:
                    glass(p, x + dx, y + dy, hue, 2.3 - (dx + dy) * 1.1 / max(r, 1) + (1.0 if dy > r * 0.45 else 0))
                elif d <= r + 1.25:
                    p.dot(x + dx, y + dy, SLIMES[hue][0] if dy < 0 else WORN[0])
        p.glow(x - max(1, r // 2), y - max(1, r // 2), SLIMES[hue][4])
        if r > 2:
            p.glow(x - r // 2 + 1, y - r // 2, SLIMES[hue][4])

    def drip(p, x, y0, y1, hue):
        phase = p.r.uniform(0, math.tau)
        for y in range(y0, y1):
            cx = x + round(1.4 * math.sin(y * 0.17 + phase))
            half = 2 if y > y1 - 9 or (y // 7) % 3 == 0 else 1
            p.dot(cx - half - 1, y, SLIMES[hue][0])
            p.dot(cx + half, y, WORN[0])
            for d in range(-half, half):
                glass(p, cx + d, y, hue, 2.8 if d == -half else 1.8, 0.16)
            if y % 23 == 2:
                p.glow(cx - half, y, SLIMES[hue][4])
        bead(p, x + round(1.4 * math.sin(y1 * 0.17 + phase)), y1 + 1, 3, hue)

    def scallops(p, n, base, squash=1.25, edge=1.6):
        """Stone that running wet has scooped out, dish by dish."""
        look = cells(p, n, squash)
        w = Wave(p.r, h=p.h, most=2)
        for y in range(p.h):
            for x in range(p.w):
                (_, dx, dy, t), gap = look(x, y)
                k = base + (dx * 0.55 + dy * squash * 0.8) * 0.09 + 0.35 * w(x, y) + (t - 0.5) * 0.3
                if gap < edge and abs(dy) > abs(dx) * 0.5:
                    k = base + (1.1 if dy > 0 else -0.95)
                p.dot(x, y, at(WORN, k + p.r.uniform(-0.07, 0.07), 3))

    def wet(p, n, long):
        for _ in range(n):
            x, y = p.r.randrange(2, p.w - 2), p.r.randrange(2, p.h - long - 2)
            for i in range(p.r.randint(2, long)):
                p.shade(x, y + i, 1.45 if i else 1.9)

    def face(kind):
        def go(p):
            scallops(p, 2 + (kind % 2), 1.9)
            wet(p, 5, 7)
            foot(p, 14, 0.34)
            if kind == 0:
                bead(p, p.r.randrange(8, 24), p.r.randrange(40, 54), 1, p.r.randrange(6))
            elif kind == 1:
                bead(p, 9, 22, 2, 4)
                bead(p, 22, 41, 3, 5)
                bead(p, 19, 52, 1, 3)
            elif kind == 2:
                drip(p, 13, 0, 20, 2)
                bead(p, 25, 49, 2, 3)
            else:
                drip(p, 11, 0, 30, 0)
            seam = Wave(p.r, most=2)
            hue = (kind * 2 + 5) % 6
            for x in range(32):
                top = 62.2 - 2.6 * seam(x, 0)
                for y in range(int(top), 64):
                    glass(p, x, y, hue, 3.0 if y == int(top) else 1.9, 0.20)
                if top < 63:
                    p.dot(x, int(top) - 1, WORN[0])
        return go

    def pillar(hue):
        def go(p):
            for y in range(p.h):
                for x in range(p.w):
                    u = (x + 0.5) / p.w * 2 - 1
                    k = 1.1 + 1.6 * math.cos((u + 0.45) * 1.5) + 0.45 * math.sin(y * 0.33 + 1.3 * math.sin(x * 0.4))
                    p.dot(x, y, at(WORN, k + p.r.uniform(-0.07, 0.07)))
            wet(p, 6, 9)
            drip(p, 9, 0, 17, hue)
        return go

    def floor(i):
        def go(p):
            w, fine = Wave(p.r, most=2, least=1), Wave(p.r, least=2, most=4)
            for y in range(32):
                for x in range(32):
                    k = 2.3 + 0.28 * w(x, y) + 0.12 * fine(x, y) + p.r.uniform(-0.09, 0.09)
                    p.dot(x, y, at(WORN, k, 4))

            def dish(cx, cy, r, deep=0.55):
                for y in range(int(cy - r) - 1, int(cy + r) + 2):
                    for x in range(int(cx - r) - 1, int(cx + r) + 2):
                        dx, dy = x - cx, (y - cy) * 1.2
                        d = math.hypot(dx, dy)
                        side = (dx + dy) / max(d, 0.1)
                        if d < r - 1.4:
                            p.shade(x % 32, y % 32, 1 + deep * 0.22 * side * d / r - deep * 0.1)
                        elif d < r:
                            p.shade(x % 32, y % 32, 1.3 if side > 0.3 else 0.68 if side < -0.3 else 0.9)

            if i == 1:
                dish(21, 11, 8, 0.35)
            elif i == 2:
                dish(10, 12, 9)
                dish(24, 23, 7)
            elif i == 3:
                for _ in range(9):
                    x, y, r = p.r.randrange(3, 29), p.r.randrange(3, 29), p.r.choice([1, 2, 2, 3])
                    for dy in range(-r, r + 2):
                        for dx in range(-r - 1, r + 2):
                            d = math.hypot(dx, dy * 1.3)
                            if d <= r:
                                p.dot(x + dx, y + dy, at(WORN, 2.9 - (dx + dy) * 0.5 / r + p.r.uniform(-0.1, 0.1)))
                            elif d <= r + 1.2 and dy >= 0:
                                p.dot(x + dx, y + dy, WORN[1])
            elif i == 4:
                for x, y, r in ((7, 9, 1), (23, 25, 2), (27, 6, 1)):
                    bead(p, x, y, r, p.r.randrange(6))
            elif i == 5:
                dish(16, 16, 11, 0.5)
                dish(16, 16, 5, 0.4)
            elif i == 6:
                for _ in range(11):
                    x, y = p.r.randrange(2, 30), p.r.randrange(2, 30)
                    p.dot(x, y, WORN[0])
                    p.dot(x + 1, y, WORN[1])
                    p.dot(x, y + 1, WORN[3])
                    p.dot(x + 1, y + 1, WORN[4])
            elif i == 7:
                hue = p.r.randrange(6)
                for x in range(3, 30):
                    y = 16 + 5 * math.sin(x * 0.2)
                    for d in range(-2, 3):
                        if p.r.random() < 0.85 - 0.2 * abs(d):
                            here = p.px[int(y + d)][x]
                            p.dot(x, y + d, lerp(here, SLIMES[hue][2], 0.3))
        return go

    def cap(second):
        def go(p):
            scallops(p, 2, 1.45, squash=1.0, edge=1.2)
            if second:
                bead(p, 11, 20, 1, 5)
        return go

    def trim(p):
        scallops(p, 3, 1.5)
        for x in (4, 13, 27):
            drip(p, x, 0, 7 + (x * 5) % 13, (x // 5) % 6)

    def stone(base):
        def go(p):
            scallops(p, 2, base, squash=1.0, edge=1.1)
            wet(p, 6, 5)
        return go

    def husk(p):
        fill(p, HUSK, lambda x, y: 2.2 + 0.7 * math.sin(x * 0.5 + 2 * math.sin(y * 0.25)) - (0.9 if (x + 2 * y) % 13 == 0 else 0), 0.12)

    def swatch(hue):
        def go(p):
            for y in range(32):
                for x in range(32):
                    # Lathes and discs take their pieces from the foot of a tile.
                    k = 2.0 + 0.6 * (y / 31 < 0.45) + 0.22 * math.sin(math.tau * x / 16) + p.r.uniform(-0.06, 0.06)
                    glass(p, x, y, hue, k, 0.36)
            for x, y in ((3, 25), (4, 25), (3, 26), (19, 29), (27, 23), (11, 4), (12, 4)):
                p.glow(x, y, SLIMES[hue][4])
        return go

    def strands(first):
        def go(p):
            for n, x in enumerate(((10,), (20,), (8, 23), (14,))[first % 4]):
                hue = (first + n * 3) % 6
                long = p.r.randrange(18, 30) if n else p.r.randrange(30, 46)
                for y in range(long):
                    cx = x + round(math.sin(y * 0.11 + n))
                    half = 3 if y < 5 or y > long - 8 else 2
                    p.dot(cx - half - 1, y, SLIMES[hue][0])
                    p.dot(cx + half, y, SLIMES[hue][0])
                    for d in range(-half, half):
                        glass(p, cx + d, y, hue, 2.8 if d == -half + 1 and y % 19 > 4 else 1.8, 0.14)
                bead(p, x + round(math.sin(long * 0.11 + n)), long + 2, 4, hue)
        return go

    def drops(hue):
        def go(p):
            for x, y, r in ((12, 27, 3), (21, 28, 2)):
                bead(p, x, y, r, hue)
        return go

    return dict(
        faces=[face(i) for i in range(4)], pillars=[pillar(5), pillar(2)], special=[face(3), face(1)],
        floors=[floor(i) for i in range(8)], caps=[cap(False), cap(True)], trims=[trim, trim],
        mats=[stone(2.3), stone(1.5), husk, stone(2.9)],
        tall=[strands(0), strands(3), strands(1), strands(4)],
        small=[drops(i) for i in range(6)] + [nothing, nothing] + [swatch(i) for i in range(6)],
    )


CARROT = [(110, 42, 16), (176, 74, 22), (228, 116, 36), (250, 158, 72), (255, 204, 134)]
CLOVER = [(24, 52, 26), (40, 84, 36), (66, 120, 46), (106, 158, 62), (160, 200, 96)]
LOAM = [(34, 22, 20), (58, 38, 30), (88, 60, 44), (120, 86, 60), (156, 118, 82)]


GLOAM = [(20, 14, 24), (38, 28, 40), (60, 45, 58), (86, 68, 80), (120, 100, 108)]
PELT = [(48, 40, 50), (86, 76, 86), (130, 118, 124), (176, 164, 166), (222, 214, 210)]
FINGER = [(66, 34, 44), (122, 72, 78), (172, 118, 114), (210, 164, 152), (238, 208, 192)]
SINEW = [(34, 14, 22), (66, 28, 38), (102, 50, 56), (142, 84, 82), (184, 130, 120)]
MEAT = [(40, 8, 22), (82, 18, 36), (130, 36, 54), (180, 74, 84), (226, 136, 130)]
VOID = [(4, 3, 12), (10, 8, 26), (22, 16, 46), (44, 32, 78), (96, 74, 140)]


def warren(wrong=False):
    """The Rabbit Run: loam and roots kept tidy by somebody small, and looked out of from every hole.

    Gone wrong, what grew is hair, what hung to dry is fingers, and the family has no eyes left."""
    soil, grass, veg = (GLOAM, PELT, FINGER) if wrong else (LOAM, CLOVER, CARROT)
    wood, paper = (SINEW, ROT) if wrong else (BARK, CREAM)

    def loam(p, base=2.0, pebbles=7):
        w, fine = Wave(p.r, h=p.h, most=3), Wave(p.r, h=p.h, least=2, most=5)
        for y in range(p.h):
            for x in range(p.w):
                layer = 0.35 * math.sin(y * 0.42 + 1.6 * w(x, y))
                p.dot(x, y, at(soil, base + layer + 0.35 * fine(x, y) + p.r.uniform(-0.16, 0.16)))
        for _ in range(pebbles):
            x, y, r = p.r.randrange(2, p.w - 3), p.r.randrange(3, p.h - 3), p.r.choice([1, 1, 2])
            for dy in range(-r, r + 1):
                for dx in range(-r, r + 1):
                    if abs(dx) + abs(dy) <= r:
                        p.dot(x + dx, y + dy, at(PALE, 2.2 - (dx + dy) * 0.6))
                p.shade(x + r, y + dy + 1, 0.7)

    def root(p, x, y0, y1, thick):
        phase = p.r.uniform(0, math.tau)
        for y in range(y0, y1):
            t = (y - y0) / max(1, y1 - y0)
            cx = x + 3.0 * math.sin(y * 0.16 + phase)
            half = max(0.6, thick * (1 - 0.6 * t))
            for d in range(-round(half), round(half) + 1):
                p.dot(cx + d, y, at(wood, 2.8 - (d / max(half, 1) + 1) * 0.9 + p.r.uniform(-0.2, 0.2)))
            p.shade(int(cx + half) + 1, y, 0.6)

    def scratched(p, x, y):
        """One of them, drawn with a claw."""
        for dx, dy in ((0, 0), (0, -1), (1, -2), (1, -3), (1, -4), (4, -4), (4, -3), (4, -2), (5, -1), (5, 0), (4, 1), (3, 2), (2, 2), (1, 1),
                       (1, 3), (0, 4), (0, 5), (0, 6), (1, 7), (2, 7), (3, 7), (4, 7), (5, 6), (5, 5), (5, 4), (4, 3)):
            p.dot(x + dx, y + dy, soil[4])
            p.dot(x + dx + 1, y + dy, soil[0])

    def turf(p):
        for x in range(p.w):
            for y in range(6 + p.r.randrange(13) if wrong else 3 + p.r.randrange(4)):
                p.dot(x, y, grass[p.r.choice([1, 2, 2, 3]) if y else 3])

    def face(kind):
        def go(p):
            loam(p)
            if kind != 2:
                root(p, 6 + 5 * kind, 0, 30 + 7 * kind, 1.6)
                root(p, 25 - 2 * kind, 0, 18 + 5 * kind, 1.1)
            if kind == 2:
                for i in range(4):
                    scratched(p, 2 + 7 * i, 26 + 3 * (i % 2))
            if kind == 3 or wrong:
                for x, y in ((10, 38), (15, 38)) if not wrong else [(p.r.randrange(3, 27), p.r.randrange(22, 58)) for _ in range(3 + 3 * kind)]:
                    p.glow(x, y, (236, 60, 60))
                    p.glow(x + 1, y, (255, 120, 90))
            turf(p)
            foot(p, 14, 0.36)
            creep(p, 4, 0.7, grass)
        return go

    def pillar(base):
        def go(p):
            for y in range(p.h):
                for x in range(p.w):
                    u = (x + 0.5) / p.w * 2 - 1
                    k = base + 1.3 * math.cos((u + 0.45) * 1.5) + 0.6 * math.sin(x * 0.9 + 1.7 * math.sin(y * 0.13))
                    p.dot(x, y, at(wood, k + p.r.uniform(-0.15, 0.15)))
        return go

    def print_(p, x, y, lean=0):
        for dx, dy in ((-3, 0), (-3, 1), (-3, 2), (3, 0), (3, 1), (3, 2), (-1, 6), (-1, 7), (1, 9), (1, 10)):
            p.shade(x + dx + lean * dy // 6, y + dy, 0.66)

    def floor(i):
        def go(p):
            w, fine = Wave(p.r, most=2, least=1), Wave(p.r, least=2, most=5)
            green = (0.35, 0.9, -0.4, 0.6, -0.2, 1.2, 0.2, -0.6)[i]
            for y in range(32):
                for x in range(32):
                    k = 0.35 * fine(x, y) + p.r.uniform(-0.2, 0.2)
                    if w(x, y) + 0.6 * p.r.uniform(-1, 1) < green - 0.35:
                        p.dot(x, y, at(grass, 1.75 + k))
                    else:
                        p.dot(x, y, at(soil, 2.55 + k))
            if i in (2, 4, 7):
                print_(p, 9, 6, 1)
                if i != 4:
                    print_(p, 22, 17, -1)
            if i in (1, 5):
                for _ in range(5 if i == 5 else 2):
                    x, y = p.r.randrange(3, 28), p.r.randrange(3, 28)
                    for dx, dy in ((0, -1), (-1, 0), (1, 0), (0, 1)):
                        p.dot(x + dx, y + dy, (FINGER[3] if wrong else SNOW[4]))
                    p.dot(x, y, FINGER[1] if wrong else GOLD[3])
        return go

    def cap(second):
        def go(p):
            w = Wave(p.r, most=3)
            for y in range(32):
                for x in range(32):
                    p.dot(x, y, at(grass, 1.7 + 0.6 * w(x, y) + p.r.uniform(-0.45, 0.45)))
            for _ in range(5 if second else 2):
                x, y = p.r.randrange(2, 29), p.r.randrange(2, 29)
                for dx, dy in ((0, 0), (1, 0), (0, 1)):
                    p.dot(x + dx, y + dy, SNOW[4])
        return go

    def trim(p):
        loam(p, 1.7, 3)
        for x in (5, 14, 24):
            root(p, x, 0, 14 + x % 9, 1.0)
        turf(p)

    def carrot_skin(p):
        for y in range(32):
            for x in range(32):
                ring = 0.9 if (y * 3 + int(2 * math.sin(x * 0.7))) % 17 == 0 else 0
                p.dot(x, y, at(veg, 2.4 - ring + 0.5 * math.sin(x * 0.35) + p.r.uniform(-0.12, 0.12)))

    def plank(p):
        for y in range(32):
            for x in range(32):
                p.dot(x, y, at(WOOD, 2.6 + 0.7 * math.sin(y * 0.9 + 1.4 * math.sin(x * 0.12)) - (1.4 if y % 11 == 10 else 0) + p.r.uniform(-0.14, 0.14)))

    def curtain(p):
        for x in (5, 11, 17, 22, 27):
            root(p, x, 0, p.r.randrange(30, 60), 1.1)

    def daisies(p):
        tuft(p, 7, 17, grass)
        for x, y in ((9, 15), (16, 10), (22, 16)):
            for dx, dy in ((0, -2), (-2, 0), (2, 0), (0, 2), (-1, -1), (1, -1), (-1, 1), (1, 1)):
                p.dot(x + dx, y + dy, SNOW[4])
            p.dot(x, y, GOLD[3])

    def portrait(kind):
        """The family. Each has one thing wrong with it."""
        def go(p):
            for y in range(32):
                for x in range(32):
                    p.dot(x, y, at(paper, 2.0 - 0.05 * abs(x - 15.5) - 0.03 * y + p.r.uniform(-0.1, 0.1)))
            fur = (SNOW, SLATE, HUSK)[kind]
            ears = (12, 19) if kind != 1 else (9, 16, 22)
            if wrong:
                for _ in range(26):
                    x, y = p.r.randrange(3, 29), p.r.randrange(2, 31)
                    for d in range(p.r.randrange(3, 8)):
                        p.dot(x + d // 2, y + d, soil[0])
            for ex in ears:
                for y in range(3, 16):
                    for d in (-1, 0, 1):
                        p.dot(ex + d, y, fur[3 if d < 1 else 2])
                    if y > 4:
                        p.dot(ex, y, ROSE[3])
            disc(p, fur, 6.5, x=15.5, y=17, light=0.12)
            for y in range(23, 32):
                half = 5 + (y - 23) * 0.8
                for x in range(int(15.5 - half), int(16.5 + half) + 1):
                    p.dot(x, y, at((VELVET, LAPIS, MOSS)[kind], 2.4 - (x - 15.5) * 0.08))
            if wrong:
                for x0 in (12, 18):
                    for y in range(14, 27):
                        for d in (-1, 0, 1):
                            if y < 18 or d == 0:
                                p.dot(x0 + d, y, (16, 4, 8) if y < 18 else BLOOD[1])
            elif kind == 2:
                for x in range(10, 22):
                    for y in range(14, 20):
                        if (x * 5 + y * 3) % 7 < 5:
                            p.dot(x, y, soil[1])
            else:
                for x in (13, 18) if kind == 0 else (11, 15, 19):
                    p.dot(x, 16, (30, 14, 24) if kind == 0 else BLOOD[2])
                    p.dot(x, 17, (30, 14, 24) if kind == 0 else BLOOD[2])
                p.dot(15, 19, ROSE[3])
                p.dot(16, 19, ROSE[3])
        return go

    def leafy(p):
        fill(p, grass, lambda x, y: 2.6 + 0.7 * math.sin(x * 0.6 + y * 0.3), 0.3)

    def deep(p):
        for y in range(32):
            for x in range(32):
                d = math.hypot(x - 15.5, y - 15.5)
                if d < 15.8:
                    p.dot(x, y, lerp((8, 5, 8), soil[0], max(0, d - 10) / 6))

    def watching(p):
        for x0 in (8, 20):
            for y in range(12, 19):
                for x in range(x0, x0 + 5):
                    if math.hypot((x - x0 - 2) / 2.4, (y - 15) / 3.4) <= 1:
                        p.glow(x, y, (255, 226, 150) if y < 15 else (244, 160, 90))
            for y in range(13, 18):
                p.dot(x0 + 2, y, (20, 6, 12))

    return dict(
        faces=[face(i) for i in range(4)], pillars=[pillar(1.4), pillar(1.9)], special=[face(2), face(3)],
        floors=[floor(i) for i in range(8)], caps=[cap(False), cap(True)], trims=[trim, trim],
        mats=[lambda p: loam(p, 2.3, 4), pillar(1.8), carrot_skin, plank],
        tall=[curtain] * 4,
        small=[daisies, lambda p: tuft(p, 9, 20, grass, 0.7), nothing, lambda p: tuft(p, 6, 26, grass, 0.3, 1.4),
               portrait(0), portrait(1), portrait(2), nothing, leafy, deep, watching],
    )



def inside_it():
    """What the Rabbit Run turns out to be: fur outside in, gums, eyes, and a sky that is no sky."""

    def fur(p, base=2.2, part=None):
        w, fine = Wave(p.r, h=p.h, most=3), Wave(p.r, h=p.h, least=2, most=6)
        for y in range(p.h):
            for x in range(p.w):
                lock = math.sin(x * math.tau / 32 * 5 + 2.2 * w(x, y) + 0.10 * y)
                k = base + 0.75 * lock + 0.45 * fine(x, y) + p.r.uniform(-0.3, 0.3)
                if part and abs(x - part) < 9:
                    k -= 0.10 * (9 - abs(x - part))
                p.dot(x, y, at(PELT, k))

    def meat(p, base=2.0):
        w = Wave(p.r, h=p.h, least=1, most=4)
        for y in range(p.h):
            for x in range(p.w):
                bump = math.sin(x * math.tau / 32 * 4 + 1.4 * w(x, y)) * math.sin(y * math.tau / 32 * 4 + 1.4 * w(y % p.w, x))
                p.dot(x, y, at(MEAT, base + 0.8 * bump + 0.4 * w(x, y) + p.r.uniform(-0.12, 0.12)))
        for _ in range(p.h // 5):
            p.dot(p.r.randrange(p.w), p.r.randrange(p.h), (255, 206, 200))

    def star(p, x, y, big=False):
        c = p.r.choice([(255, 244, 220), (210, 200, 255), (255, 180, 220)])
        p.glow(x, y, c)
        if big:
            for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                p.glow(x + dx, y + dy, tuple(v // 2 for v in c))

    def sky(p, inside=lambda x, y: True, n=22):
        w, haze = Wave(p.r, h=p.h, most=3), Wave(p.r, h=p.h, least=1, most=2)
        for y in range(p.h):
            for x in range(p.w):
                if inside(x, y):
                    cloud = max(0, w(x, y) + 0.5 * haze(x, y) - 0.15)
                    c = at(VOID, 0.5 + 1.9 * cloud + p.r.uniform(-0.1, 0.1))
                    p.dot(x, y, c, c if cloud > 0.35 else None)
        for i in range(n):
            x, y = p.r.randrange(1, p.w - 1), p.r.randrange(1, p.h - 1)
            if inside(x, y):
                star(p, x, y, i % 6 == 0)

    def eye(p, cx, cy, rx, ry, slit=0.22, hue=HALO):
        for y in range(p.h):
            for x in range(p.w):
                u, v = (x - cx) / rx, (y - cy) / ry
                d = math.hypot(u, v)
                if d < 1:
                    if abs(u) < slit * math.sqrt(max(0, 1 - v * v)):
                        p.dot(x, y, (10, 3, 14))
                    else:
                        ring = 0.35 * math.sin(math.atan2(v, u) * 13)
                        p.glow(x, y, at(hue, 3.5 - 2.6 * d + ring))
                elif d < 1.3:
                    p.dot(x, y, at(MEAT, 1.0 + (0.9 if v < 0 else 0)))
        p.glow(int(cx - rx * 0.4), int(cy - ry * 0.4), (255, 255, 255))

    def face(kind):
        def go(p):
            if kind == 1:
                fur(p, 2.1, 16)
                gash = lambda y: 6.5 * math.sin(math.pi * min(1, max(0, (y - 12) / 44))) + 0.8 * math.sin(y * 0.7)
                for y in range(12, 57):
                    half = gash(y)
                    for x in range(32):
                        d = abs(x - 15.5)
                        if d < half:
                            p.dot(x, y, VOID[0])
                        elif d < half + 2.6:
                            p.dot(x, y, at(MEAT, 2.6 - (d - half) * 0.4))
                    if y % 4 == 0 and half > 2:
                        for side in (-1, 1):
                            for i in range(int(half * 0.8)):
                                for t in range(2 if i < half * 0.4 else 1):
                                    p.dot(15.5 + side * (half - i), y + t, at(BONE, 3.9 - i * 0.35))
            elif kind == 3:
                w = Wave(p.r, h=64, least=1, most=4)
                fur(p)
                sky(p, lambda x, y: math.hypot((x - 15.5) / 12, (y - 34) / 20) + 0.22 * w(x, y) < 0.95, 40)
            else:
                fur(p)
                for cx, cy, r in (((9, 26, 4.5), (22, 40, 6)) if kind == 0 else ((8, 20, 3.5), (21, 22, 6), (10, 38, 5.5), (24, 44, 3.5), (13, 53, 3))):
                    eye(p, cx, cy, r, r * p.r.uniform(0.55, 1.0), 0.24)
            for x in range(32):
                for y in range(int(3 + 2.5 * math.sin(x * math.tau / 16) ** 2)):
                    p.dot(x, y, at(MEAT, 2.8 - y * 0.35))
            foot(p, 14, 0.5)
        return go

    def rib(p):
        for y in range(64):
            for x in range(32):
                u = (x + 0.5) / 16 - 1
                p.dot(x, y, at(BONE, 1.9 + 1.2 * math.cos((u + 0.4) * 1.7) - (1.0 if y % 16 < 2 else 0) + p.r.uniform(-0.18, 0.18)))
        for _ in range(3):
            x = p.r.randrange(32)
            for y in range(p.r.randrange(20, 60)):
                p.dot(x + 1.5 * math.sin(y * 0.3), y, MEAT[2])

    def floor(i):
        def go(p):
            if i in (3, 5):
                w = Wave(p.r)
                meat(p, 1.6)
                sky(p, lambda x, y: w(x, y) > (-0.1 if i == 5 else 0.15), 26)
            elif i == 2:
                fur(p, 1.8)
            else:
                meat(p, 1.7 + 0.15 * (i % 3))
            if i == 6:
                eye(p, 16, 16, 9, 6)
            if i == 4:
                for _ in range(7):
                    x, y = p.r.randrange(3, 28), p.r.randrange(6, 30)
                    for h in range(5):
                        for d in range(-(2 - h // 2), 3 - h // 2):
                            p.dot(x + d, y - h, at(BONE, 2.2 + h * 0.35 - d * 0.3))
        return go

    def gums(p):
        meat(p, 2.3)
        for x0 in range(0, 32, 8):
            long = p.r.randrange(10, 20)
            for y in range(4, 4 + long):
                half = 3.4 * (1 - ((y - 4) / long) ** 2)
                for d in range(-round(half), round(half) + 1):
                    p.dot(x0 + 4 + d, y, at(BONE, 3.3 - d * 0.3 - (y - 4) * 0.03))

    def gut(p):
        for x in (6, 13, 19, 26):
            long, phase = p.r.randrange(26, 58), p.r.uniform(0, 6)
            for y in range(long):
                cx = x + 2.2 * math.sin(y * 0.17 + phase)
                for d in (-1, 0, 1):
                    p.dot(cx + d, y, at(MEAT, 2.6 - (d + 1) * 0.6 + 0.5 * math.sin(y * 0.8)))
            eye(p, int(x + 2.2 * math.sin(long * 0.17 + phase)), min(59, long + 2), 3.4, 3.4, 0.3)

    def deep(p):
        sky(p, lambda x, y: math.hypot(x - 15.5, y - 15.5) < 15.8, 26)

    def lashes(p):
        eye(p, 16, 25, 6, 4)
        tuft(p, 7, 18, PELT, 1.0, 1.2)

    return dict(
        faces=[face(i) for i in range(4)], pillars=[rib, rib], special=[face(1), face(2)],
        floors=[floor(i) for i in range(8)], caps=[lambda p: fur(p, 1.7), lambda p: fur(p, 2.1)], trims=[gums, gums],
        mats=[meat, lambda p: fill(p, BONE, lambda x, y: 2.9 + 0.4 * math.sin(math.tau * y / 16), 0.2), fur, sky],
        tall=[gut] * 4,
        small=[lashes, nothing, nothing, lambda p: tuft(p, 8, 24, PELT, 0.7, 1.4),
               lambda p: eye(p, 15.5, 15.5, 15, 15, 0.20), lambda p: eye(p, 15.5, 15.5, 15, 15, 0.45, STARLIGHT), lambda p: eye(p, 15.5, 15.5, 15, 15, 0.10, LAVA),
               nothing, fur, deep, nothing],
    )


LOOKS = {
    "overgrown_ruin": ruin,
    "drowned_temple": temple,
    "swamp": swamp,
    "buried_tomb": tomb,
    "hollow_tree": amber,
    "ice_cave": ice,
    "lava_cave": lava,
    "machine_works": machine,
    "bone_hive": hive,
    "velvet_hall": velvet,
    "panopticon": panopticon,
    "still_point": still,
    "gathering": gathering,
    "rabbit_run": warren,
    "long_burrow": lambda: warren(True),
    "inside_it": inside_it,
}


def sheet(name, look):
    r = random.Random(name)
    parts = look()
    px = [[None] * SIDE for _ in range(SIDE)]
    lit = [[None] * SIDE for _ in range(SIDE)]

    def lay(draw, col, row, high=1):
        p = Pic(random.Random(r.random()), N, N * high)
        p.seed = r.randrange(1 << 16)
        draw(p)
        for y in range(p.h):
            for x in range(p.w):
                px[row * N + y][col * N + x] = p.px[y][x]
                lit[row * N + y][col * N + x] = p.lit[y][x]

    for i, d in enumerate(parts["faces"] + parts["pillars"] + parts["special"]):
        lay(d, i, 0, 2)
    for i, d in enumerate(parts["floors"]):
        lay(d, i, 2)
    for i, d in enumerate(parts["caps"] + parts["trims"] + parts["mats"]):
        lay(d, i, 3)
    for i, d in enumerate(parts["tall"]):
        lay(d, i, 4, 2)
    for i, d in enumerate(parts["small"]):
        lay(d, i % 8, 6 + i // 8)
    save(OUT / f"{name}.png", px, 0)
    save(OUT / f"{name}_glow.png", lit, 255)


if __name__ == "__main__":
    import sys

    OUT.mkdir(parents=True, exist_ok=True)
    for name, look in LOOKS.items():
        if len(sys.argv) < 2 or name in sys.argv[1:]:
            sheet(name, look)

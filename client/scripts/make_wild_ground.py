#!/usr/bin/env python3
"""The ground of the open world: `ground/atlas/<biome>.png`, and `ground/cliff_<biome>.png` for
where it is steep.

A picture is four rows of four. A row is one material, and the four in it join up with each
other on every side, so any may lie beside any. `ground_biome.wesl` picks the row by the lie of
the land and the column by the square: the first row is most of a biome, the second its other
half, the third lies in patches and the fourth is rare.

Clear pixels shine. The corner of a row's gutter holds what the whole row comes to from far off.
"""
import math
import random
import struct
import sys
import zlib
from multiprocessing import Pool
from pathlib import Path

from make_delve_tiles import (
    ALGA, ARC, BARK, BASALT, BONE, CHITIN, FERN, GOLD, HALO, ICE, LAVA, LEAF, MARBLE, MERCURY, MUD, RESIN, ROSE,
    ROSEGOLD, ROT, RUST, SANDSTONE, SEA, SLURRY, SNOW, STEEL, VELVET, Wave, at,
)
from make_town_tiles import BRASS, MOSS, PALE, SAND, SOIL, STONE, Pic, lerp

OUT = Path(__file__).resolve().parent.parent / "crates/meld-client/assets/ground"
C, PAD, GRID = 64, 1, 4
STRIDE = C + 2 * PAD
SIDE = STRIDE * GRID

GRASS = [(26, 48, 26), (42, 74, 34), (62, 102, 44), (88, 134, 56), (132, 172, 80)]
LUSH = [(18, 38, 26), (30, 60, 34), (44, 84, 42), (64, 112, 50), (100, 148, 66)]
DUNE = [(136, 88, 48), (176, 124, 70), (208, 158, 94), (228, 186, 118), (244, 212, 150)]
CLAYPAN = [(92, 56, 40), (138, 88, 58), (176, 120, 78), (200, 148, 98), (218, 172, 122)]
ASH = [(24, 20, 23), (42, 36, 39), (64, 56, 58), (88, 78, 78), (116, 104, 100)]
FROST = [(56, 56, 66), (84, 84, 94), (116, 118, 128), (152, 156, 166), (196, 202, 212)]
PEAT = [(20, 20, 15), (35, 34, 23), (52, 49, 32), (72, 67, 43), (98, 92, 58)]
BOG = [(12, 20, 18), (20, 34, 28), (32, 50, 38), (54, 78, 56), (120, 150, 110)]
STRAW = [(54, 42, 26), (86, 68, 40), (122, 100, 58), (156, 132, 80), (190, 168, 110)]
BLUSH = [(84, 36, 40), (130, 62, 56), (178, 98, 76), (216, 142, 104), (244, 190, 142)]
HEART = [(46, 14, 24), (78, 24, 36), (114, 38, 48), (148, 58, 62), (184, 88, 82)]


class Square(Pic):
    """One square of ground. What is near its sides is the same in all four of a row."""

    def __init__(self, seed, n):
        super().__init__(random.Random(f"{seed} {n}"), C, C)
        self.same = random.Random(f"{seed}")

    @staticmethod
    def inside(x, y, by=14):
        return max(0.0, min(1.0, (min(x, y, C - 1 - x, C - 1 - y) - 3) / by))

    def noise(self, least=1, most=4, n=8):
        a, b = Wave(self.same, C, C, least, most, n), Wave(self.r, C, C, least, most, n)

        def go(x, y):
            t = self.inside(x, y)
            return a(x, y) * (1 - t) + b(x, y) * t if t > 0 else a(x, y)
        return go

    def spots(self, n):
        """Places all over it, and a source of chance for each."""
        for _ in range(n):
            x, y, s = self.same.uniform(0, C), self.same.uniform(0, C), self.same.random()
            if self.inside(x, y, 8) >= 1:
                x, y, s = self.r.uniform(12, C - 12), self.r.uniform(12, C - 12), self.r.random()
            yield x, y, random.Random(s)

    def middle(self, n, gap=9):
        """Places only this one of the four has."""
        for _ in range(n):
            yield self.r.uniform(gap, C - gap), self.r.uniform(gap, C - gap)

    def put(self, x, y, c, lit=False):
        self.dot(x % C, y % C, c, c if lit else None)

    def dim(self, x, y, k):
        self.shade(int(x) % C, int(y) % C, k)

    def base(self, ramp, tone, grain=0.14, step=3):
        for y in range(C):
            for x in range(C):
                self.dot(x, y, at(ramp, tone(x, y) + self.r.uniform(-grain, grain), step))

    def stones(self, ramp, across, joint, base=2.2, spread=1.0, rise=0.05, squash=1.0, low=None, seam=None, only=None):
        """Stones, plates or cracked mud. `low` is what lies between them, `seam` what shines there."""
        step = C / across
        seeds = []
        for j in range(across):
            for i in range(across):
                a, b, t = self.same.uniform(-0.36, 0.36), self.same.uniform(-0.32, 0.32), self.same.random()
                if 0 < i < across - 1 and 0 < j < across - 1:
                    a, b, t = self.r.uniform(-0.36, 0.36), self.r.uniform(-0.32, 0.32), self.r.random()
                seeds.append(((i + 0.5 + a + (j % 2) * 0.5) * step, (j + 0.5 + b) * step, t))
        for y in range(C):
            for x in range(C):
                if only and not only(x, y):
                    continue
                near = []
                for sx, sy, t in seeds:
                    dx = (x - sx + C / 2) % C - C / 2
                    dy = (y - sy + C / 2) % C - C / 2
                    if abs(dx) < step * 2 and abs(dy) < step * 2:
                        near.append((math.hypot(dx, dy * squash), dx, dy, t))
                near.sort()
                (_, dx, dy, t), gap = near[0], near[1][0] - near[0][0]
                if gap < joint:
                    hot = seam(x, y) if seam else None
                    if hot:
                        self.glow(x, y, hot)
                    elif low:
                        self.dot(x, y, low(x, y))
                    else:
                        self.dot(x, y, at(ramp, 0.3 + 0.5 * gap / joint))
                    continue
                k = base + (t - 0.5) * spread - (dx + dy) * rise * 8 / step
                k += 0.75 if gap < joint + 1.3 and dx + dy < 0 else -0.5 if gap < joint + 1.3 else 0
                self.dot(x, y, at(ramp, k + self.r.uniform(-0.1, 0.1)))


def grass(p, ramp, blades, long=4, tone=1.55, wave=0.5, tips=3.4):
    w = p.noise()
    p.base(ramp, lambda x, y: tone + wave * w(x, y), 0.22)
    for x, y, r in sorted(p.spots(blades), key=lambda s: s[1]):
        n = r.randint(max(2, long - 2), long + 1)
        lean = r.choice([-0.4, -0.2, 0, 0.2, 0.4])
        k = tone + 0.7 + wave * w(x, y) + r.uniform(-0.3, 0.4)
        p.put(x, y + 1, at(ramp, tone - 0.9))
        for i in range(n):
            p.put(x + lean * i, y - i, at(ramp, k + (tips - tone - 0.9) * i / n))


def petals(p, colours, n, eye=(250, 224, 130)):
    for x, y in p.middle(n):
        c = p.r.choice(colours)
        for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            p.put(x + dx, y + dy, c if dy < 1 else lerp(c, (30, 20, 40), 0.3))
        p.put(x, y, eye)


LEAFLET = [((0, 0), (1, 0), (0, 1), (1, 1), (2, 1)), ((0, 0), (1, 0), (2, 0), (1, 1)), ((1, 0), (0, 1), (1, 1), (1, 2)), ((0, 0), (1, 0), (1, 1), (2, 1), (2, 2))]


def leaves(p, ramp, n, low=1.4, high=3.8):
    for x, y, r in p.spots(n):
        k, bits = r.uniform(low, high), r.choice(LEAFLET)
        flip = r.choice([-1, 1])
        for dx, dy in bits:
            p.dim(x + dx * flip + 1, y + dy + 1, 0.72)
        for i, (dx, dy) in enumerate(bits):
            p.put(x + dx * flip, y + dy, at(ramp, k + (0.5 if i == 0 else 0)))


def sticks(p, ramp, n, long=9):
    for x, y, r in p.spots(n):
        a, m = r.uniform(0, math.tau), r.randint(long // 2, long)
        for i in range(m):
            p.dim(x + math.cos(a) * i, y + math.sin(a) * i * 0.7 + 1, 0.66)
            p.put(x + math.cos(a) * i, y + math.sin(a) * i * 0.7, at(ramp, 2.7 - 0.8 * (i % 3 == 2)))
            a += r.uniform(-0.15, 0.15)


def pebbles(p, ramp, n, least=1.2, most=3.0):
    for x, y, r in p.spots(n):
        q, t = r.uniform(least, most), r.uniform(1.8, 2.8)
        for dy in range(-4, 5):
            for dx in range(-4, 5):
                if math.hypot(dx, dy * 1.25) < q:
                    p.put(x + dx, y + dy, at(ramp, t - (dx + dy * 1.4) * 0.42 / max(q, 1) * 1.2))
        for dx in range(-int(q), int(q) + 1):
            p.dim(x + dx + 1, y + q * 0.8 + 1, 0.70)


def crack(p, c, n, long, lit=None, both=None):
    for x, y in p.middle(n, 13):
        a = p.r.uniform(0, math.tau)
        for _ in range(p.r.randint(long // 2, long)):
            if not (2 < x < C - 3 and 2 < y < C - 3):
                break
            p.dot(x, y, c, lit)
            if both:
                p.dot(x, y + 1, both)
            x, y, a = x + math.cos(a), y + math.sin(a), a + p.r.uniform(-0.6, 0.6)


def ripples(p, ramp, n, tone=2.3, deep=0.9, wander=0.10):
    """Sand or snow that the wind has combed, in a direction that carries on next door."""
    w = p.noise(1, 2)
    def go(x, y):
        s = math.sin(math.tau * (n * y / C + x / C + wander * n * w(x, y)))
        return tone + deep * (s if s > 0 else s * 0.45) + 0.25 * w(y, x)
    p.base(ramp, go, 0.10)


# --- the biomes ---------------------------------------------------------------------------

def forest():
    def short(p):
        grass(p, GRASS, 230, 3, 1.75, 0.45)
        leaves(p, LEAF, 3)

    def long(p):
        grass(p, LUSH, 330, 6, 1.5, 0.5, 3.8)

    def earth(p):
        w = p.noise()
        p.base(SOIL, lambda x, y: 1.9 + 0.6 * w(x, y), 0.25)
        pebbles(p, PALE, 9, 1.0, 2.2)
        sticks(p, BARK, 4)
        leaves(p, LEAF, 14)
        leaves(p, FERN, 12, 1.2, 2.6)

    def flowers(p):
        grass(p, GRASS, 240, 4, 1.9, 0.4)
        leaves(p, FERN, 26, 2.2, 3.4)
        petals(p, [(236, 236, 240), (222, 176, 226), (240, 206, 108), (150, 176, 236)], 9)
    return [short, long, earth, flowers]


def desert():
    def combed(p):
        ripples(p, DUNE, 7)

    def smooth(p):
        w = p.noise(1, 3)
        p.base(DUNE, lambda x, y: 2.5 + 0.4 * w(x, y), 0.16)
        pebbles(p, SANDSTONE, 5, 0.8, 1.6)

    def pan(p):
        p.stones(CLAYPAN, 5, 1.3, 2.6, 0.7, 0.03)

    def gravel(p):
        w = p.noise()
        p.base(DUNE, lambda x, y: 1.9 + 0.5 * w(x, y), 0.3)
        pebbles(p, SANDSTONE, 60, 1.0, 2.8)
        pebbles(p, PALE, 14, 1.0, 2.4)
    return [combed, smooth, pan, gravel]


def ashfall():
    def cinders(p):
        w = p.noise()
        p.base(ASH, lambda x, y: 1.6 + 0.6 * w(x, y), 0.35)
        pebbles(p, BASALT, 46, 1.0, 2.8)
        for x, y in p.middle(5):
            p.put(x, y, LAVA[2], True)

    def rock(p):
        p.stones(BASALT, 5, 1.2, 2.3, 1.2, 0.05)

    def split(p):
        w = p.noise(1, 3)
        p.stones(BASALT, 6, 2.0, 1.7, 1.0, 0.05, 1.0, None, lambda x, y: at(LAVA, 1.9 + 1.5 * w(x, y)) if w(x, y) > -0.35 else at(LAVA, 0.2))

    def drift(p):
        ripples(p, FROST, 4, 1.7, 0.5, 0.16)
        pebbles(p, BASALT, 8, 1.0, 2.0)
    return [cinders, rock, split, drift]


def tundra():
    def snow(p):
        w = p.noise(1, 3)
        p.base(SNOW, lambda x, y: 3.0 + 0.6 * w(x, y), 0.12)
        for x, y, r in p.spots(16):
            p.put(x, y, SNOW[4])
            p.put(x + 1, y + 1, SNOW[1])

    def combed(p):
        ripples(p, SNOW, 5, 2.5, 0.8, 0.13)

    def ice(p):
        w = p.noise(1, 3)
        p.stones(ICE, 3, 0.9, 2.7, 0.9, 0.02, 1.0, lambda x, y: ICE[4])
        crack(p, ICE[4], 4, 24, None, ICE[1])
        for y in range(C):
            for x in range(C):
                if w(x, y) > 0.5:
                    p.dot(x, y, at(SNOW, 2.8 + w(x, y)))

    def thaw(p):
        w = p.noise()
        p.base(FROST, lambda x, y: 1.3 + 0.7 * w(x, y), 0.3)
        pebbles(p, STONE, 12, 1.0, 2.6)
        for x, y, r in p.spots(70):
            for i in range(r.randint(2, 6)):
                p.put(x + i * r.choice([-0.3, 0.3]), y - i, at(STRAW, 1.6 + i * 0.4))
        for y in range(C):
            for x in range(C):
                if w(y, x) > 0.42:
                    p.dot(x, y, at(SNOW, 2.6 + 1.4 * w(y, x)))
    return [snow, combed, ice, thaw]


def mire():
    def moss(p):
        grass(p, [lerp(a, b, 0.45) for a, b in zip(PEAT, MOSS)], 200, 3, 1.7, 0.7)
        leaves(p, ALGA, 16, 1.4, 2.8)

    def mud(p):
        w = p.noise()
        p.base(PEAT, lambda x, y: 1.9 + 0.8 * w(x, y), 0.22)
        sticks(p, ROT, 5, 11)
        leaves(p, ROT, 16)

    def puddles(p):
        w = p.noise(1, 3)
        def tone(x, y):
            return w(x, y) + 0.1
        for y in range(C):
            for x in range(C):
                k = tone(x, y)
                up = tone(x, y - 1) if y else k
                if k > 0.12:
                    p.dot(x, y, at(BOG, 1.3 + 0.8 * math.sin(math.tau * (y / 16 + 0.3 * w(y, x))) * (k > 0.25)))
                elif k > 0.02:
                    p.dot(x, y, at(PEAT, 3.2 if up < k else 0.6))
                else:
                    p.dot(x, y, at(PEAT, 1.7 - 1.2 * k + p.r.uniform(-0.2, 0.2)))
        for x, y in p.middle(5):
            for dx in range(-3, 4):
                for dy in range(-2, 3):
                    if math.hypot(dx, dy * 1.4) < 3 and not (dx > 0 and dy == 0):
                        p.put(x + dx, y + dy, at(ALGA, 2.6 - dy * 0.4))

    def reeds(p):
        w = p.noise()
        p.base(PEAT, lambda x, y: 1.3 + 0.5 * w(x, y), 0.25)
        sticks(p, STRAW, 58, 13)
    return [moss, mud, puddles, reeds]


def amber():
    GILT = [(120, 66, 14), (176, 108, 24), (218, 152, 44), (244, 194, 82), (255, 228, 140)]

    def litter(p):
        w = p.noise()
        p.base(LEAF, lambda x, y: 1.0 + 0.5 * w(x, y), 0.4)
        leaves(p, LEAF, 330, 1.0, 3.6)
        leaves(p, GILT, 22, 1.8, 3.4)

    def bare(p):
        w = p.noise()
        p.base(SOIL, lambda x, y: 1.5 + 0.6 * w(x, y), 0.25)
        sticks(p, BARK, 9, 11)
        leaves(p, LEAF, 60, 1.0, 3.2)

    def grassy(p):
        grass(p, STRAW, 220, 5, 1.6, 0.5)
        leaves(p, LEAF, 34)

    def gold(p):
        w = p.noise()
        p.base(GILT, lambda x, y: 1.0 + 0.5 * w(x, y), 0.4)
        leaves(p, GILT, 320, 1.0, 3.8)
        leaves(p, LEAF, 24, 1.4, 3.2)
    return [litter, bare, grassy, gold]


def engine():
    COPPER = [(44, 26, 20), (92, 50, 32), (146, 84, 48), (186, 122, 74), (222, 168, 112)]
    PATINA = [(30, 48, 46), (50, 82, 76), (78, 118, 106), (112, 152, 136), (156, 190, 170)]

    def plates(ramp, rust, across):
        def go(p):
            step = C // across
            w = p.noise()
            for y in range(C):
                for x in range(C):
                    u, v = x % step, (y + (x // step) * step // 2) % step
                    i, j = x // step, ((y + (x // step) * step // 2) % C) // step
                    t = random.Random(f"{i} {j}").uniform(-0.4, 0.4)
                    k = 2.2 + t + 0.3 * w(x, y)
                    k += 0.9 if u == 0 or v == 0 else -1.5 if u == step - 1 or v == step - 1 else 0
                    bolt = (u in (3, 4) or u in (step - 5, step - 4)) and (v in (3, 4) or v in (step - 5, step - 4))
                    if bolt:
                        k += 1.0 if u % 2 and v % 2 else -0.8
                    p.dot(x, y, at(rust if w(x, y) > 0.35 and not bolt else ramp, k + p.r.uniform(-0.12, 0.12)))
        return go

    def scrap(p):
        w = p.noise()
        p.base(RUST, lambda x, y: 1.0 + 0.5 * w(x, y), 0.4)
        pebbles(p, BRASS, 46, 1.0, 2.8)
        pebbles(p, COPPER, 30, 1.0, 2.4)
        pebbles(p, STEEL, 26, 1.0, 2.4)
        for x, y in p.middle(5, 11):
            q = p.r.uniform(4, 7)
            for dy in range(-8, 9):
                for dx in range(-8, 9):
                    d, a = math.hypot(dx, dy), math.atan2(dy, dx)
                    rim = q + (1.2 if math.sin(a * 8) > 0 else 0)
                    if q * 0.35 < d < rim:
                        p.put(x + dx, y + dy, at(BRASS, 2.6 - (dx + dy) * 0.13 - (0.9 if d < q * 0.5 else 0)))

    def grate(p):
        for y in range(C):
            for x in range(C):
                u, v = x % 8, y % 8
                k = 2.5 if u == 0 or v == 0 else 1.6 if u == 1 or v == 1 else None
                p.dot(x, y, at(STEEL, k) if k else (9, 9, 13))
        for x, y in p.middle(4, 8):
            x, y = int(x) // 8 * 8, int(y) // 8 * 8
            for dx in range(2, 8):
                for dy in range(2, 8):
                    p.put(x + dx, y + dy, ARC[1], True)
    return [plates(COPPER, PATINA, 2), plates(STEEL, RUST, 4), scrap, grate]


def cradle():
    def pores(p, x0, x1, n, hot):
        for x, y in p.middle(n, 9):
            q = p.r.uniform(x0, x1)
            for dy in range(-6, 7):
                for dx in range(-6, 7):
                    d = math.hypot(dx, dy * 1.2)
                    if d < q:
                        if hot and d < q - 1:
                            p.put(x + dx, y + dy, at(SLURRY, 2.6 - dy * 0.2), True)
                        else:
                            p.put(x + dx, y + dy, at(BONE, 0.3))
                    elif d < q + 1.2:
                        p.put(x + dx, y + dy, at(BONE, 3.4 if dy > 0 else 1.0))

    def bone(p):
        w = p.noise()
        p.base(BONE, lambda x, y: 2.1 + 0.6 * w(x, y), 0.16)
        pores(p, 1.2, 3.2, 14, False)

    def cells(p):
        p.stones(CHITIN, 5, 1.2, 2.0, 0.9, 0.05)

    def vats(p):
        w = p.noise(1, 3)
        p.stones(CHITIN, 5, 2.2, 1.6, 0.8, 0.05, 1.0, None, lambda x, y: at(SLURRY, 2.0 + 1.3 * w(x, y)))

    def web(p):
        w = p.noise()
        p.base(BONE, lambda x, y: 1.3 + 0.4 * w(x, y), 0.2)
        for y in range(C):
            for x in range(C):
                a = math.sin(math.tau * (2 * x + y) / C + 1.6 * w(x, y))
                b = math.sin(math.tau * (x - 3 * y) / C + 1.6 * w(y, x))
                if abs(a) < 0.10 or abs(b) < 0.10:
                    p.dot(x, y, at(BONE, 3.8))
    return [bone, cells, vats, web]


def hearth():
    def rose(p):
        grass(p, BLUSH, 260, 5, 1.9, 0.45, 3.9)

    def deep(p):
        grass(p, HEART, 320, 7, 1.7, 0.5, 3.9)

    def skin(p):
        w = p.noise(1, 3)
        p.base(ROSE, lambda x, y: 2.2 + 0.7 * w(x, y), 0.12)
        for y in range(C):
            for x in range(C):
                if abs(w(x, y)) < 0.05:
                    p.dot(x, y, at(VELVET, 2.4))

    def strewn(p):
        grass(p, BLUSH, 220, 4, 2.0, 0.4, 3.9)
        leaves(p, VELVET, 40, 1.8, 3.8)
        petals(p, [(250, 226, 224), (232, 110, 118), (206, 62, 80)], 8, (255, 236, 176))
    return [rose, deep, skin, strewn]


def seraph():
    def flags(p):
        w = p.noise()
        for y in range(C):
            for x in range(C):
                u, v = x % 32, y % 32
                t = random.Random(f"{x // 32} {y // 32}").uniform(-0.25, 0.25)
                k = 2.6 + t + 0.4 * w(x, y) + (0.6 if u == 0 or v == 0 else -1.6 if u == 31 or v == 31 else 0)
                k -= 0.6 if abs(w(y, x)) < 0.04 else 0
                p.dot(x, y, at(MARBLE, k + p.r.uniform(-0.08, 0.08)))
        crack(p, MARBLE[0], 3, 26)

    def broken(p):
        p.stones(MARBLE, 6, 1.4, 2.4, 1.2, 0.05, 1.0, lambda x, y: at(STONE, 0.8 + p.r.random() * 0.5))

    def gilt(p):
        flags(p)
        for y in range(C):
            for x in range(C):
                d = math.hypot((x % 32) - 15.5, (y % 32) - 15.5)
                if 9.5 < d < 12 or x % 32 in (15, 16) and d > 12 or y % 32 in (15, 16) and d > 12:
                    p.dot(x, y, at(GOLD, 2.8 - ((x % 32) + (y % 32) - 31) * 0.03))

    def tears(p):
        w = p.noise(1, 3)
        flags(p)
        for y in range(C):
            for x in range(C):
                k = w(x, y)
                if k > 0.15:
                    c = at(MERCURY, 2.4 + math.sin(math.tau * (y / 16 + 0.4 * w(y, x))) + (k < 0.22))
                    p.dot(x, y, c, c if k > 0.3 else None)
    return [flags, broken, gilt, tears]


BIOMES = {
    "forest": forest, "desert": desert, "ashfall": ashfall, "tundra": tundra, "mire": mire, "amber_wood": amber,
    "seized_engine": engine, "nestiphian_cradle": cradle, "hearth_plains": hearth, "seraphic_oubliette": seraph,
}


# --- where it is steep --------------------------------------------------------------------

def crags(ramp, across, base=1.9, spread=1.3, squash=0.62, seam=None):
    return lambda p: p.stones(ramp, across, 1.1, base, spread, 0.09, squash, None, seam and seam(p))


def beds(ramp, n, tone=2.1, deep=0.8):
    """Rock laid down in layers."""
    def go(p):
        w = p.noise(1, 2)
        tones = [random.Random(f"{ramp} {i}").uniform(-0.7, 0.7) for i in range(n)]
        for y in range(C):
            for x in range(C):
                v = (y + 5 * w(x, y)) % C
                i, f = int(v * n / C) % n, (v * n / C) % 1
                k = tone + tones[i] + (deep if f < 0.16 else -deep * 1.3 if f > 0.86 else 0)
                p.dot(x, y, at(ramp, k + p.r.uniform(-0.12, 0.12)))
        crack(p, ramp[0], 3, 14)
    return go


def shafts(ramp, wide):
    def go(p):
        for y in range(C):
            for x in range(C):
                i, u = x // wide, x % wide
                step = (y + random.Random(f"s{i}").randrange(C)) % 32
                k = 2.9 - 2.0 * u / wide - (1.8 if u == wide - 1 else 0) + (0.8 if step == 0 else -1.0 if step == 31 else 0)
                p.dot(x, y, at(ramp, k + p.r.uniform(-0.14, 0.14)))
    return go


def over(under, ramp, share, tone=2.2, blades=0):
    """Something growing or lying on the ledges."""
    def go(p):
        under(p)
        w = p.noise(1, 3)
        for y in range(C):
            for x in range(C):
                if w(x, y) > 1 - 2 * share + p.r.uniform(-0.12, 0.12):
                    top = w(x, y - 1) <= 1 - 2 * share if y else False
                    p.dot(x, y, at(ramp, tone + (0.8 if top else 0) + p.r.uniform(-0.5, 0.5)))
        for x, y, r in p.spots(blades):
            for i in range(r.randint(2, 7)):
                p.put(x, y + i, at(ramp, 3.2 - i * 0.35))
    return go


PAVING = [(40, 38, 40), (78, 74, 74), (112, 107, 102), (146, 140, 130), (178, 171, 156)]


def bridge():
    def flags(p):
        p.stones(PAVING, 4, 1.4, 2.5, 1.0, 0.04)
    def small(p):
        p.stones(PAVING, 8, 1.3, 2.2, 1.1, 0.05)
    return [flags, small, over(flags, MOSS, 0.35, 1.9, 24), over(small, SOIL, 0.25, 2.0)]


def ashlar(ramp, course, tone=2.3):
    """Cut blocks in courses, `course` texels high, each a little out of true."""
    def draw(p):
        rows = C // course
        w = p.noise(5, 18, 6)
        for j in range(rows):
            wide = 21 if j % 2 else 32
            off = 9 * (j % 2)
            for y in range(j * course, (j + 1) * course):
                for x in range(C):
                    i, u = divmod((x + off) % C, wide)
                    long = min(wide, C - i * wide)
                    v = y - j * course
                    t = tone + 0.7 * (random.Random(f"{i} {j}").random() - 0.5) + 0.35 * w(x, y)
                    if v == 0 or u == 0:
                        t = 0.2
                    elif v == 1 or u == 1:
                        t += 0.8
                    elif v >= course - 2 or u >= long - 2:
                        t -= 0.9
                    p.put(x, y, at(ramp, t))
    return draw


def cliffs(name):
    hot = lambda p: (lambda w: lambda x, y: at(LAVA, 2.0 + 1.4 * w(x, y)) if w(x, y) > 0.1 else None)(p.noise(1, 3))
    warm = lambda p: (lambda w: lambda x, y: at(SLURRY, 2.0 + 1.4 * w(x, y)) if w(x, y) > 0.0 else None)(p.noise(1, 3))
    crag = [(38, 42, 40), (62, 68, 62), (90, 98, 86), (120, 128, 110), (152, 160, 136)]
    copper = [(44, 26, 20), (92, 50, 32), (146, 84, 48), (186, 122, 74), (222, 168, 112)]
    return {
        "bridge": [ashlar(PAVING, 16), over(ashlar(PAVING, 16), MOSS, 0.28, 2.0, 20), ashlar(PAVING, 8), ashlar(PAVING, 16, 1.8)],
        "forest": [crags(crag, 4), over(crags(crag, 4), MOSS, 0.42, 2.0, 30), over(crags(crag, 5), FERN, 0.6, 2.0, 60), crags(crag, 6)],
        "desert": [beds(SANDSTONE, 5), beds(CLAYPAN, 7), over(beds(SANDSTONE, 5), DUNE, 0.35, 2.6), crags(SANDSTONE, 5)],
        "ashfall": [shafts(BASALT, 16), crags(BASALT, 4), crags(BASALT, 5, seam=hot), over(crags(BASALT, 5), ASH, 0.4)],
        "tundra": [crags(FROST, 4), over(crags(FROST, 4), SNOW, 0.42, 3.0), crags(ICE, 4, 2.5, 1.1), over(crags(FROST, 5), SNOW, 0.62, 3.0)],
        "mire": [crags(PEAT, 4, 2.2), over(crags(PEAT, 4, 2.0), MOSS, 0.5, 1.8, 50), shafts(ROT, 8), over(crags(PEAT, 5, 2.0), ALGA, 0.35, 1.8, 30)],
        "amber_wood": [crags(BARK, 4, 2.3), over(crags(STONE, 4), LEAF, 0.45, 2.2), shafts(BARK, 8), over(crags(BARK, 5), RESIN, 0.2, 2.0)],
        "seized_engine": [BIOMES["seized_engine"]()[0], shafts(copper, 16), BIOMES["seized_engine"]()[1], BIOMES["seized_engine"]()[2]],
        "nestiphian_cradle": [BIOMES["nestiphian_cradle"]()[0], crags(CHITIN, 4, 2.0), crags(BONE, 5, 2.2, seam=warm), shafts(BONE, 16)],
        "hearth_plains": [crags(ROSE, 4), over(crags(ROSE, 4), BLUSH, 0.5, 2.4, 60), beds(ROSEGOLD, 5), over(crags(ROSE, 5), HEART, 0.4, 2.0, 40)],
        "seraphic_oubliette": [crags(MARBLE, 4, 2.4), shafts(MARBLE, 16), beds(MARBLE, 4, 2.4), over(crags(MARBLE, 5, 2.4), GOLD, 0.2, 2.6)],
    }[name]


# --- laying them out ----------------------------------------------------------------------

def write(path, px, side=SIDE):
    raw = b"".join(b"\0" + bytes(v for c in row for v in c) for row in px)

    def chunk(tag, data):
        body = tag + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))
    head = struct.pack(">IIBBBBB", side, side, 8, 6, 0, 0, 0)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def chart(name):
    """What the map in the corner draws for a biome: its first two materials, softened."""
    a, b = Square(f"{name} ground 0", 0), Square(f"{name} ground 1", 0)
    draws = BIOMES[name]()
    draws[0](a)
    draws[1](b)
    flat = [sum(c[k] for row in a.px for c in row) / C / C for k in range(3)]

    def dot(x, y):
        c = (b if (x // 8 * 5 + y // 8 * 3) % 7 == 0 else a).px[y % C][x % C]
        return (*(round(c[k] * 0.45 + flat[k] * 0.55) for k in range(3)), 255)
    write(OUT / f"chart_{name}.png", [[dot(x, y) for x in range(64)] for y in range(64)], 64)


def atlas(job):
    path, name, rows = job
    draws = cliffs(name) if rows == "cliff" else bridge() if name == "bridge" else BIOMES[name]()
    px = [[(0, 0, 0, 255)] * SIDE for _ in range(SIDE)]
    for j, draw in enumerate(draws):
        total, n = [0.0] * 3, 0
        for i in range(GRID):
            p = Square(f"{name} {rows} {j}", i)
            draw(p)
            for y in range(-PAD, C + PAD):
                for x in range(-PAD, C + PAD):
                    c, lit = p.px[y % C][x % C], p.lit[y % C][x % C]
                    px[j * STRIDE + PAD + y][i * STRIDE + PAD + x] = (*c, 60 if lit else 255)
            for row in p.px:
                for c in row:
                    n += 1
                    for k in range(3):
                        total[k] += (c[k] / 255) ** 2.2
        px[j * STRIDE][0] = (*(round((t / n) ** (1 / 2.2) * 255) for t in total), 255)
    write(OUT / path, px)


if __name__ == "__main__":
    names = sys.argv[1:] or list(BIOMES)
    jobs = [(f"atlas/{n}.png", n, "ground") for n in [*names, "bridge"]] + [(f"cliff_{n}.png", n, "cliff") for n in [*names, "bridge"]]
    with Pool(6) as pool:
        pool.map(atlas, jobs, 1)
        pool.map(chart, names, 1)

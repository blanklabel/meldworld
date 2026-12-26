#!/usr/bin/env python3
"""What stands and grows in the open world: `fx/wild/<biome>.png`, and `<biome>_glow.png` for what
is lit.

Every sheet is laid out alike, which is what `wild::tiles` reads:

    rows 0-1   six faces of rock, bark or iron, each one wide and two high
    rows 2-3   sixteen materials
    rows 4-5   eight tall plants
    rows 6-7   sixteen small ones
"""
import math
import random
import sys
from multiprocessing import Pool
from pathlib import Path

from make_delve_tiles import (
    ALGA, ARC, BARK, BASALT, BONE, CHITIN, CORAL, FERN, GOLD, HALO, ICE, LAVA, LEAF, MARBLE, MERCURY, RESIN, ROSE,
    ROT, RUST, SANDSTONE, SIDE, SLURRY, SNOW, STEEL, VELVET, Wave, at, blade, bones, cap_shroom, cells, column,
    cracks, disc, facets, fill, growth, heap, shard, tuft,
)
from make_town_tiles import BRASS, MOSS, N, PALE, SOIL, SPORE, STONE, Pic, lerp, save
from make_wild_ground import ASH, BLUSH, CLAYPAN, DUNE, FROST, GRASS, HEART, LUSH, PEAT, STRAW

OUT = Path(__file__).resolve().parent.parent / "crates/meld-client/assets/fx/wild"
CRAG = [(38, 42, 40), (62, 68, 62), (90, 98, 86), (120, 128, 110), (152, 160, 136)]
COPPER = [(44, 26, 20), (92, 50, 32), (146, 84, 48), (186, 122, 74), (222, 168, 112)]
PATINA = [(30, 48, 46), (50, 82, 76), (78, 118, 106), (112, 152, 136), (156, 190, 170)]


# --- materials ----------------------------------------------------------------------------

def rock(ramp, n=3, base=2.0, spread=1.2, over=None, high=16, seam=None):
    """Broken rock. `over` grows up it from the foot, or lies on it from the top."""
    def go(p):
        facets(p, ramp, n, base, spread, 0.3, seam and seam(p), 0.75, 1.1)
        if over:
            growth(p, over, high, 0.9, 7)
    return go


def topped(under, ramp, deep, tone=2.6):
    def go(p):
        under(p)
        w = Wave(p.r)
        for x in range(p.w):
            drop = deep * (1 + 0.7 * w(x, 0)) + p.r.uniform(-1, 1)
            for y in range(p.h):
                if y < drop:
                    p.dot(x, y, at(ramp, tone + 0.5 - 1.2 * y / max(drop, 1) + p.r.uniform(-0.3, 0.3)))
                elif y < drop + 2:
                    p.shade(x, y, 0.7)
    return go


def beds(ramp, n):
    def go(p):
        w = Wave(p.r, p.w, p.h, 1, 2)
        tones = [p.r.uniform(-0.7, 0.7) for _ in range(n)]
        for y in range(p.h):
            for x in range(p.w):
                v = (y + 4 * w(x, y)) % p.h * n / p.h
                k = 2.2 + tones[int(v) % n] + (0.8 if v % 1 < 0.14 else -1.1 if v % 1 > 0.88 else 0)
                p.dot(x, y, at(ramp, k + p.r.uniform(-0.12, 0.12)))
        cracks(p, ramp[0], 2, 14)
    return go


def soft(ramp, tone=2.4, wave=0.5, grain=0.16, lit=False):
    def go(p):
        w = Wave(p.r, p.w, p.h, 1, 3)
        fill(p, ramp, lambda x, y: tone + wave * w(x, y), grain, 3, lit)
    return go


def combed(ramp, n, tone=2.5, deep=0.8):
    def go(p):
        w = Wave(p.r, p.w, p.h, 1, 2)
        fill(p, ramp, lambda x, y: tone + deep * math.sin(math.tau * (n * y / p.h + 0.4 * w(x, y))), 0.12)
    return go


def bark(ramp, over=None):
    def go(p):
        w = Wave(p.r, p.w, p.h, 0, 2)
        fill(p, ramp, lambda x, y: 2.0 + 1.1 * math.sin(math.tau * (4 * x / p.w + 0.35 * w(x, y))) - 0.5 * ((y + int(6 * w(y, x))) % 13 == 0), 0.2)
        if over:
            growth(p, over, 14, 0.7, 8)
    return go


def shaft(ramp):
    def go(p):
        for y in range(p.h):
            for x in range(p.w):
                step = (y + 11 * (x // 16)) % 32
                k = 2.9 - 1.9 * (x % 16) / 16 - (1.6 if x % 16 == 15 else 0) + (0.8 if step == 0 else -1.0 if step == 31 else 0)
                p.dot(x, y, at(ramp, k + p.r.uniform(-0.14, 0.14)))
    return go


def turf(ramp, n=90, long=4):
    def go(p):
        fill(p, ramp, lambda x, y: 1.7, 0.4)
        for _ in range(n):
            x, y, m = p.r.randrange(p.w), p.r.randrange(p.h), p.r.randint(2, long)
            for i in range(m):
                p.dot(x, (y - i) % p.h, at(ramp, 1.8 + 1.8 * i / m))
    return go


def strewn(ramp, back):
    def go(p):
        fill(p, back, lambda x, y: 1.0, 0.4)
        for _ in range(110):
            x, y, k = p.r.randrange(p.w), p.r.randrange(p.h), p.r.uniform(1.0, 3.8)
            for dx, dy in ((0, 0), (1, 0), (1, 1), (0, 1)):
                p.dot((x + dx) % p.w, (y + dy) % p.h, at(ramp, k + (dx + dy == 0) * 0.5))
    return go


def plate(ramp, rust, bolts=True):
    def go(p):
        w = Wave(p.r, p.w, p.h)
        for y in range(p.h):
            for x in range(p.w):
                v = y % 32
                k = 2.3 + 0.3 * w(x, y) + (0.9 if x == 0 or v == 0 else -1.4 if x == 31 or v == 31 else 0)
                if bolts and (x in (3, 4, 27, 28)) and v in (3, 4, 27, 28):
                    k += 1.0 if x % 2 and v % 2 else -0.7
                p.dot(x, y, at(rust if w(x, y) > 0.4 else ramp, k + p.r.uniform(-0.12, 0.12)))
    return go


def pores(ramp, hot=None, n=9):
    def go(p):
        soft(ramp, 2.4, 0.6)(p)
        for _ in range(n * p.h // 32):
            x, y, q = p.r.uniform(4, 28), p.r.uniform(5, p.h - 5), p.r.uniform(1.4, 4)
            for dy in range(-6, 7):
                for dx in range(-6, 7):
                    d = math.hypot(dx, dy * 0.85)
                    if d < q:
                        if hot and d < q - 0.8:
                            p.glow(x + dx, y + dy, at(hot, 2.8 - dy * 0.2))
                        else:
                            p.dot(x + dx, y + dy, at(ramp, 0.2))
                    elif d < q + 1.2:
                        p.dot(x + dx, y + dy, at(ramp, 3.6 if dy > 0 else 1.2))
    return go


def spotted(ramp, spots):
    def go(p):
        soft(ramp, 2.2, 0.4)(p)
        for _ in range(7):
            x, y, q = p.r.uniform(3, 29), p.r.uniform(3, 29), p.r.uniform(1.5, 3.4)
            for dy in range(-4, 5):
                for dx in range(-4, 5):
                    if math.hypot(dx, dy) < q:
                        p.dot(x + dx, y + dy, at(spots, 3.4 - (dx + dy) * 0.15))
    return go


def gills(ramp, lit=False):
    return lambda p: fill(p, ramp, lambda x, y: 2.0 + 1.0 * math.sin(math.tau * x / 5.33), 0.15, 3, lit)


def molten(p):
    look = cells(p, 3)
    for y in range(p.h):
        for x in range(p.w):
            (_, dx, dy, t), gap = look(x, y)
            p.glow(x, y, at(LAVA, 1.7 + t * 0.9 if gap > 2.4 else 3.6))


def gaze(p):
    """A marble face with an eye in it."""
    rock(MARBLE, 2, 2.7, 0.5)(p)
    for y in range(p.h):
        for x in range(p.w):
            dx, dy = x - 15.5, y - 22
            lid = 9.5 * (1 - (dx / 14.5) ** 2) if abs(dx) < 14.5 else 0
            d = math.hypot(dx, dy)
            if abs(dy) < lid + 1.8:
                p.dot(x, y, at(GOLD, 3.0 - dy * 0.08))
            if abs(dy) < lid:
                p.dot(x, y, at(MARBLE, 3.6 - abs(dx) * 0.05))
                if d < 6.6:
                    p.glow(x, y, at(HALO, 3.4 - d * 0.35))
                if d < 2.8:
                    p.dot(x, y, (16, 12, 22))
            elif abs(dx + 3) < 1.6 and 0 < dy < 34 or abs(dx - 5) < 1.2 and 0 < dy < 22:
                p.dot(x, y, at(MERCURY, 3.2))


# --- plants -------------------------------------------------------------------------------

def reeds(ramp, n, head=None, spread=0.22):
    def go(p):
        for i in range(n):
            x = 5 + 22 * i / max(1, n - 1) + p.r.uniform(-1.5, 1.5)
            high, lean = p.r.uniform(0.6, 0.98) * p.h, (x - 16) / 16 * spread + p.r.uniform(-0.06, 0.06)
            blade(p, x, p.h - 1, high, lean, ramp, 2.2)
            if head:
                for j in range(int(high * 0.74), int(high * 0.94)):
                    t = j / high
                    for d in (-1, 0, 1):
                        p.dot(x + lean * t * t * high + d, p.h - 1 - j, at(head, 2.9 - d * 0.7))
    return go


def fern(ramp, n=9, high=26, spread=0.62):
    def go(p):
        for i in range(n):
            u = i / (n - 1) * 2 - 1
            long = high * (1 - 0.35 * abs(u))
            for j in range(int(long)):
                t = j / long
                x, y = p.w / 2 + u * spread * long * t * (1.4 - 0.4 * t), p.h - 1 - j * (1 - 0.45 * abs(u) * t)
                p.dot(x, y, at(ramp, 1.4 + 2.0 * t))
                if j % 2:
                    for d in range(1, max(2, int(3.6 * (1 - t) + 0.8))):
                        p.dot(x + d, y + d * 0.5, at(ramp, 1.6 + 1.7 * t))
                        p.dot(x - d, y + d * 0.5, at(ramp, 2.1 + 1.7 * t))
    return go


def flowers(ramp, colours, n=5, high=17, eye=(255, 232, 140), lit=False):
    def go(p):
        tuft(p, 7, high * 0.8, ramp, 0.45)
        for i in range(n):
            x = 6 + 20 * i / max(1, n - 1) + p.r.uniform(-1.5, 1.5)
            y = p.h - high * p.r.uniform(0.75, 1.25)
            for j in range(int(y), p.h - 2):
                t = (j - y) / (p.h - y)
                p.dot(x + (p.w / 2 - x) * t * 0.6, j, at(ramp, 1.8))
            c = p.r.choice(colours)
            for dx in range(-2, 3):
                for dy in range(-2, 3):
                    if 0 < abs(dx) + abs(dy) < 3 and not (abs(dx) == 1 and abs(dy) == 1 and dy > 0):
                        s = lerp(c, (30, 20, 40), 0.25) if dy > 0 else c
                        p.dot(x + dx, y + dy, s, s if lit else None)
            p.dot(x, y, eye)
    return go


def spray(ramp, blooms, n=2):
    """Tall stems with bells down them."""
    def go(p):
        reeds(ramp, 4, None, 0.5)(p)
        for i in range(n):
            x, high = 11 + 10 * i + p.r.uniform(-1, 1), p.h * p.r.uniform(0.8, 0.95)
            for j in range(int(high)):
                p.dot(x, p.h - 1 - j, at(ramp, 1.8))
                t = j / high
                if t > 0.4 and j % 4 < 3:
                    for d in range(-int(3.6 * (1.25 - t)), int(3.6 * (1.25 - t)) + 1):
                        p.dot(x + d, p.h - 1 - j, at(blooms, 3.4 - (j % 4) * 0.7 - d * 0.2))
    return go


def twigs(ramp, n=5, lit=None, leaf=None):
    """A little dead tree."""
    def go(p):
        def grow(x, y, a, long, wide):
            for i in range(int(long)):
                x, y = x + math.cos(a), y + math.sin(a)
                a += p.r.uniform(-0.14, 0.14)
                for d in range(max(1, round(wide * (1 - i / long * 0.5)))):
                    p.dot(x + d, y, at(ramp, 2.7 - d * 0.7))
            if wide > 0.9:
                for s in (-1, 1):
                    grow(x, y, a + s * p.r.uniform(0.35, 0.8), long * p.r.uniform(0.55, 0.8), wide * 0.62)
            else:
                for _ in range(3 if leaf else 1):
                    c = lit and lit[3] or leaf and at(leaf, p.r.uniform(1.4, 3.6))
                    if c:
                        q, r = x + p.r.uniform(-2, 2) * bool(leaf), y + p.r.uniform(-2, 2) * bool(leaf)
                        for dx, dy in ((0, 0), (1, 0), (0, 1)):
                            p.dot(q + dx, r + dy, c, c if lit else None)
        grow(p.w / 2, p.h - 1, -math.pi / 2, p.h * 0.28, 3.2 if p.h > 40 else 2.2)
    return go


def pads(ramp, bloom=None):
    """Seen from above."""
    def go(p):
        for x, y, q in ((10, 11, 8), (23, 20, 7), (9, 26, 5)):
            for dy in range(-9, 10):
                for dx in range(-9, 10):
                    d, a = math.hypot(dx, dy), math.atan2(dy, dx)
                    if d < q and not -0.4 < a - q % 3 < 0.3:
                        p.dot(x + dx, y + dy, at(ramp, 2.6 - (dx + dy) * 0.05 - (0.9 if d > q - 1.3 else 0) + (0.6 if int(a * 5) % 3 == 0 else 0)))
        if bloom:
            disc(p, bloom, 3.4, False, 11, 10)
    return go


def scrap(ramp, teeth=9, r0=11, hub=True):
    def go(p):
        for y in range(32):
            for x in range(32):
                d, a = math.hypot(x - 15.5, y - 19.5), math.atan2(y - 19.5, x - 15.5)
                rim = r0 + (2 if math.sin(a * teeth) > 0 else 0)
                spoke = min(abs(math.sin(a * 2 + 0.6)) * d, 99) < 1.8
                if r0 * 0.68 < d < rim or hub and d < 4 and d > 1.6 or spoke and 4 <= d < r0:
                    p.dot(x, y, at(ramp, 2.6 - (x + y - 35) * 0.05 - (1 if d > rim - 1.2 else 0)))
    return go


def caps(stem, ramp, lit=False, sizes=((8, 8, 5), (19, 14, 7), (27, 6, 4))):
    def go(p):
        for x, h, w in sizes:
            cap_shroom(p, x, p.h - 1, h * p.h / 32, w, stem, ramp, lit)
    return go


def quills(ramp, lit=False):
    def go(p):
        for x, h, w, a in ((7, 0.5, 6, -0.25), (12, 0.8, 7, -0.07), (20, 0.95, 8, 0.05), (26, 0.45, 6, 0.27)):
            shard(p, x, p.h - 1, h * p.h * (1 if p.h < 40 else 0.8), w, a, ramp, lit)
    return go


def eggs(p):
    for x, y, q in ((9, 22, 7), (22, 20, 8.5), (16, 26, 6)):
        for dy in range(-12, 13):
            for dx in range(-9, 10):
                d = math.hypot(dx, dy * 0.75) / q
                if d < 1 and y + dy < 32:
                    c = at(SLURRY, 3.2 - (dx + dy) * 0.12 - (1.4 if d > 0.82 else 0))
                    p.glow(x + dx, y + dy, c)


def feather(p):
    for i in range(26):
        t = i / 25
        x, y = 8 + 15 * t, 30 - 22 * t + 5 * math.sin(t * 3)
        for d in range(-int(4.5 * math.sin(t * 2.8 + 0.2)), int(4.5 * math.sin(t * 2.8 + 0.2)) + 1):
            p.dot(x + d * 0.5, y + d, at(MARBLE, 3.8 - abs(d) * 0.3 - (d > 0) * 0.5))
        p.dot(x, y, GOLD[3])


def coils(p):
    """A snapped spring."""
    for i in range(p.h * 5):
        t = i / (p.h * 5)
        x, y = 15.5 + 9 * (1 - t * 0.6) * math.cos(t * 40), p.h - 1 - t * p.h * 0.9 + 3 * math.sin(t * 40)
        near = math.sin(t * 40) > 0
        for d in (0, 1):
            p.dot(x, y + d, at(BRASS, 3.4 - d if near else 1.5 - d))


def wires(p):
    for i, ramp in enumerate((VELVET, STEEL, HALO, STEEL, COPPER)):
        x, a = 6 + 5 * i, p.r.uniform(-0.3, 0.3)
        for j in range(int(p.h * p.r.uniform(0.45, 0.95))):
            a += p.r.uniform(-0.12, 0.12) - a * 0.05
            x += a
            for d in (0, 1):
                p.dot(x + d, p.h - 1 - j, at(ramp, 2.6 - d))
        for dx, dy in ((0, 0), (1, 0), (0, 1), (1, 1), (0, -1)):
            p.glow(x + dx, p.h - 1 - j + dy, ARC[3])


# --- the biomes ---------------------------------------------------------------------------

def none(p):
    pass


def forest():
    return dict(
        faces=[rock(CRAG), topped(rock(CRAG), MOSS, 16), rock(CRAG, 4, 2.2, 1.0, FERN, 20), rock(CRAG, 2), bark(BARK, MOSS), bark(BARK)],
        stuff=[turf(MOSS), turf(GRASS), soft(PALE), spotted(CORAL, PALE), gills(PALE), soft(SOIL), strewn(LEAF, SOIL)],
        tall=[reeds(LUSH, 9), fern(FERN, 11, 46, 0.42), spray(FERN, [(70, 34, 84), (112, 58, 130), (160, 92, 176), (204, 144, 214), (240, 206, 244)]), reeds(GRASS, 7, None, 0.4), twigs(BARK, 5, None, FERN)],
        small=[
            lambda p: tuft(p, 9, 17, GRASS, 0.6), lambda p: tuft(p, 11, 22, LUSH, 0.5), fern(FERN), lambda p: tuft(p, 7, 12, FERN, 0.7),
            flowers(FERN, [(238, 238, 244), (250, 246, 220)]), flowers(FERN, [(196, 150, 230), (158, 120, 214)], 4, 20), flowers(FERN, [(246, 208, 84), (240, 170, 60)], 6, 14),
            caps(PALE, CORAL), lambda p: heap(p, CRAG, 8), lambda p: heap(p, LEAF, 5), flowers(FERN, [(126, 164, 238), (98, 134, 220)], 6, 15),
        ])


def desert():
    CACTUS = [(26, 48, 36), (44, 82, 54), (70, 118, 72), (108, 154, 92), (168, 196, 130)]
    return dict(
        faces=[beds(SANDSTONE, 6), beds(CLAYPAN, 9), topped(beds(SANDSTONE, 6), DUNE, 12), rock(SANDSTONE), bark([lerp(a, b, 0.5) for a, b in zip(BARK, STRAW)]), column_of(CACTUS)],
        stuff=[soft(DUNE, 2.7, 0.4), combed(DUNE, 4), soft(BONE, 3.0), beds(CLAYPAN, 4), soft(SANDSTONE), soft(CACTUS)],
        tall=[reeds(STRAW, 8, None, 0.5), twigs(STRAW), spray(CACTUS, CORAL, 1), reeds(CACTUS, 7, CORAL, 0.7)],
        small=[
            lambda p: tuft(p, 8, 17, STRAW, 0.9), lambda p: tuft(p, 11, 12, STRAW, 1.0), twigs(STRAW), lambda p: tuft(p, 9, 15, CACTUS, 1.1, 4.0),
            lambda p: heap(p, SANDSTONE, 9), lambda p: heap(p, CLAYPAN, 6), bones, flowers(CACTUS, [(236, 96, 110), (250, 150, 90)], 3, 12),
        ])


def column_of(ramp):
    return lambda p: column(p, ramp, 6, 2.4)


def ashfall():
    seam = lambda p: (lambda w: lambda x, y: at(LAVA, 1.8 + 1.6 * w(x, y)) if w(x, y) > 0.12 else None)(Wave(p.r, p.w, p.h))
    char = [BASALT[0], BASALT[0], BASALT[1], BASALT[2], BASALT[3]]
    dark = [BASALT[0], (28, 22, 34), (48, 36, 58), (96, 76, 112), (214, 186, 226)]
    return dict(
        faces=[rock(BASALT), rock(BASALT, 3, 1.7, 1.0, None, 0, seam), shaft(BASALT), topped(rock(BASALT), ASH, 10, 2.8), bark(char), rock(dark, 2, 2.2, 1.4)],
        stuff=[soft(ASH, 2.3, 0.6, 0.3), molten, rock(BASALT, 3, 2.5, 0.7), soft(dark), soft(LAVA, 2.8, 0.6, 0.3, True)],
        tall=[twigs(char, 5, LAVA), twigs(char), quills(dark), quills(BASALT)],
        small=[
            coals, quills(dark), lambda p: heap(p, BASALT, 11), lambda p: heap(p, ASH, 6), embergrass,
            lambda p: bones(p, [BASALT[0], BASALT[1], BASALT[3], (134, 118, 108), (170, 152, 136)]), twigs(char, 5, LAVA), lambda p: heap(p, BASALT, 6),
        ])


def coals(p):
    heap(p, BASALT, 8)
    for y in range(32):
        for x in range(32):
            if p.px[y][x] and p.r.random() < 0.2:
                p.glow(x, y, LAVA[p.r.choice([1, 2, 2, 3])])


def embergrass(p):
    tuft(p, 10, 19, [BASALT[0], BASALT[1], BASALT[1], BASALT[2], BASALT[3]], 0.7)
    for x in range(32):
        for y in range(1, 32):
            if p.px[y][x] and not p.px[y - 1][x] and p.r.random() < 0.6:
                p.glow(x, y, LAVA[p.r.choice([2, 3])])


def tundra():
    return dict(
        faces=[rock(FROST), topped(rock(FROST), SNOW, 18, 3.2), rock(ICE, 2, 2.6, 1.3), topped(rock(ICE, 2, 2.6), SNOW, 10, 3.2), bark(BARK, SNOW), rock(FROST, 4, 2.0, 1.2, SNOW, 12)],
        stuff=[soft(SNOW, 3.2), combed(SNOW, 3, 2.9, 0.6), soft(ICE, 3.0, 0.4, 0.2, True), rock(ICE, 2, 2.8, 1.0), soft(FROST)],
        tall=[reeds(STRAW, 7, None, 0.4), quills(ICE, True), twigs(BARK, 5, SNOW), reeds([lerp(a, b, 0.6) for a, b in zip(STRAW, ICE)], 9, None, 0.5)],
        small=[
            lambda p: heap(p, SNOW, 9), lambda p: tuft(p, 7, 17, STRAW, 0.8), quills(ICE, True), lambda p: heap(p, FROST, 9), twigs(BARK, 5, None, CORAL),
            lambda p: tuft(p, 9, 13, [lerp(a, b, 0.7) for a, b in zip(STRAW, ICE)], 0.8), lambda p: heap(p, SNOW, 5), lambda p: heap(p, ICE, 9), bones,
        ])


def mire():
    CAT = [(46, 24, 16), (78, 42, 24), (112, 64, 34), (142, 88, 48), (176, 120, 72)]
    SEDGE = [(28, 34, 18), (50, 58, 28), (78, 86, 40), (110, 116, 56), (150, 152, 84)]
    return dict(
        faces=[rock(PEAT, 3, 2.3), topped(rock(PEAT, 3, 2.3), MOSS, 18), bark(ROT, MOSS), bark(ROT), bark(PEAT, ALGA), rock(ROT)],
        stuff=[turf(MOSS), soft(PEAT, 2.2, 0.7, 0.25), soft(PALE, 2.8), spotted([(56, 20, 40), (96, 34, 54), (142, 54, 66), (184, 86, 84), (222, 136, 116)], PALE), gills(SPORE, True), spotted(ALGA, SPORE), soft(SPORE, 3.0, 0.5, 0.2, True)],
        tall=[reeds(SEDGE, 6, CAT), reeds(SEDGE, 9), reeds(ALGA, 7, None, 0.4), fern(ALGA, 11, 44, 0.42)],
        small=[
            lambda p: tuft(p, 10, 20, SEDGE, 0.6), lambda p: tuft(p, 8, 13, MOSS, 0.8), caps(PALE, SPORE, True), pads(ALGA), fern(ALGA), lambda p: heap(p, PEAT, 7),
            flowers(SEDGE, [(212, 200, 226), (180, 160, 206)], 3, 18), pads(ALGA, CORAL), bones, lambda p: heap(p, MOSS, 5),
        ])


def amber():
    HONEY = [(120, 66, 14), (176, 108, 24), (218, 152, 44), (244, 194, 82), (255, 228, 140)]
    return dict(
        faces=[rock(STONE, 3, 2.0), topped(rock(STONE, 3, 2.0), LEAF, 16), bark(BARK), bark(BARK, LEAF), rock(RESIN, 2, 2.4, 1.2), rock(STONE, 4, 2.0, 1.2, LEAF, 14)],
        stuff=[strewn(LEAF, LEAF), strewn(HONEY, LEAF), soft(RESIN, 2.8, 0.6, 0.2, True), soft(PALE), spotted(LEAF, PALE), gills(PALE), bark(BARK)],
        tall=[reeds(STRAW, 9, None, 0.35), twigs(BARK, 5, None, LEAF), twigs(BARK, 5, None, HONEY), fern(LEAF, 11, 42, 0.42)],
        small=[
            lambda p: heap(p, LEAF, 7), lambda p: tuft(p, 9, 17, STRAW, 0.7), fern(LEAF), lambda p: heap(p, HONEY, 6), caps(PALE, LEAF), quills(RESIN, True),
            lambda p: tuft(p, 11, 12, HONEY, 0.8), lambda p: heap(p, STONE, 8), twigs(BARK, 5, None, LEAF),
        ])


def engine():
    return dict(
        faces=[plate(COPPER, PATINA), plate(STEEL, RUST), shaft(COPPER), column_of(BRASS), plate(RUST, COPPER), column_of(STEEL)],
        stuff=[plate(BRASS, COPPER, False), scraps, soft([(8, 8, 12), (14, 14, 22), (26, 24, 40), (58, 48, 84), (130, 120, 170)], 1.8, 1.2), soft(BRASS, 2.6, 0.6), soft(COPPER, 2.4, 0.6), soft(PATINA), soft(ARC, 3.2, 0.5, 0.2, True)],
        tall=[wires, coils, wires, coils],
        small=[scrap(BRASS), scrap(RUST, 7, 9), lambda p: heap(p, COPPER, 9), lambda p: heap(p, STEEL, 8), scrap(STEEL, 11, 10, False), lambda p: heap(p, PATINA, 6), lambda p: heap(p, BRASS, 10)],
    )


def scraps(p):
    fill(p, RUST, lambda x, y: 1.0, 0.5)
    for _ in range(26):
        x, y, q, ramp = p.r.uniform(0, 32), p.r.uniform(0, 32), p.r.uniform(1.4, 3.6), p.r.choice([BRASS, COPPER, STEEL, RUST])
        for dy in range(-4, 5):
            for dx in range(-4, 5):
                if math.hypot(dx, dy) < q and not (q > 2.6 and math.hypot(dx, dy) < 1.1):
                    p.dot((x + dx) % 32, (y + dy) % 32, at(ramp, 2.6 - (dx + dy) * 0.3))


def cradle():
    return dict(
        faces=[pores(BONE), pores(BONE, SLURRY), rock(CHITIN), shaft(BONE), column_of(BONE), rock(CHITIN, 4, 2.2)],
        stuff=[soft(BONE, 2.8), soft(CHITIN, 2.4), soft(SLURRY, 2.9, 0.6, 0.2, True), gills(CHITIN), pores(BONE, None, 6)],
        tall=[webs, quills(BONE), quills(CHITIN), webs],
        small=[eggs, lambda p: heap(p, BONE, 9), bones, lambda p: tuft(p, 8, 20, CHITIN, 0.8, 3.0), quills(BONE), lambda p: heap(p, CHITIN, 8), eggs],
    )


def webs(p):
    for i in range(7):
        a = -0.35 - 2.45 * i / 6
        for d in range(int(p.h * 0.9)):
            p.dot(15.5 + math.cos(a) * d, p.h - 1 + math.sin(a) * d, BONE[3])
    for q in range(9, p.h, 9):
        for i in range(90):
            a = -0.35 - 2.45 * i / 89
            sag = q - 2.5 * abs(math.sin(i / 89 * math.pi * 6))
            p.dot(15.5 + math.cos(a) * sag, p.h - 1 + math.sin(a) * sag, BONE[4])


def hearth():
    WHITE = [(250, 236, 230), (244, 214, 206)]
    return dict(
        faces=[rock(ROSE), topped(rock(ROSE), BLUSH, 18), rock(VELVET, 3, 2.2), bark(HEART), beds(ROSE, 6), rock(ROSE, 4, 2.0, 1.2, BLUSH, 16)],
        stuff=[turf(BLUSH), turf(HEART), soft(VELVET, 2.8, 0.7), soft(BLUSH, 3.0), soft([(120, 20, 30), (190, 50, 50), (240, 110, 80), (255, 170, 120), (255, 226, 180)], 2.6, 0.7, 0.2, True)],
        tall=[reeds(BLUSH, 11, None, 0.4), reeds(HEART, 9, None, 0.35), reeds(BLUSH, 7, VELVET, 0.4), spray(HEART, VELVET)],
        small=[
            lambda p: tuft(p, 11, 22, BLUSH, 0.6), lambda p: tuft(p, 9, 16, BLUSH, 0.8), lambda p: tuft(p, 10, 23, HEART, 0.5), flowers(FERN, [VELVET[3], VELVET[4]], 4, 20, VELVET[1]),
            flowers(HEART, WHITE, 5, 17), lambda p: heap(p, VELVET, 4), flowers(HEART, [(255, 170, 130), (255, 206, 150)], 6, 14, (255, 250, 220), True),
        ])


def seraph():
    GLASS = [(96, 116, 136), (136, 160, 180), (176, 200, 216), (214, 232, 242), (250, 254, 255)]
    return dict(
        faces=[rock(MARBLE, 3, 2.6, 0.9), gaze, column_of(MARBLE), shaft(MARBLE), column_of(GOLD), rock(MARBLE, 2, 2.8, 0.7)],
        stuff=[soft(MARBLE, 3.2, 0.4), soft(GOLD, 2.7, 0.8), soft(MERCURY, 2.8, 1.0, 0.1), soft(HALO, 3.2, 0.4, 0.2, True), soft(GLASS, 3.0), soft(STONE, 1.4)],
        tall=[quills(GLASS), reeds(GOLD, 6, None, 0.3), quills(MARBLE), quills(GLASS)],
        small=[
            quills(GLASS), lambda p: heap(p, MARBLE, 11), feather, watcher, lambda p: heap(p, GOLD, 6), lambda p: tuft(p, 7, 18, GOLD, 0.6), lambda p: heap(p, MARBLE, 6),
        ])


def watcher(p):
    disc(p, MARBLE, 11, False, 15.5, 21)
    disc(p, HALO, 5.4, True, 15.5, 20)
    disc(p, [(16, 12, 22)] * 5, 2.4, False, 15.5, 20)


BIOMES = {
    "forest": forest, "desert": desert, "ashfall": ashfall, "tundra": tundra, "mire": mire, "amber_wood": amber,
    "seized_engine": engine, "nestiphian_cradle": cradle, "hearth_plains": hearth, "seraphic_oubliette": seraph,
}


def sheet(name):
    r, parts = random.Random(name), BIOMES[name]()
    px = [[None] * SIDE for _ in range(SIDE)]
    lit = [[None] * SIDE for _ in range(SIDE)]

    def lay(draw, col, row, high=1):
        p = Pic(random.Random(r.random()), N, N * high)
        draw(p)
        for y in range(p.h):
            for x in range(p.w):
                px[row * N + y][col * N + x] = p.px[y][x]
                lit[row * N + y][col * N + x] = p.lit[y][x]

    for i, d in enumerate(parts["faces"]):
        lay(d, i, 0, 2)
    for i, d in enumerate(parts["stuff"]):
        lay(d, i % 8, 2 + i // 8)
    for i, d in enumerate(parts["tall"]):
        lay(d, i, 4, 2)
    for i, d in enumerate(parts["small"]):
        lay(d, i % 8, 6 + i // 8)
    save(OUT / f"{name}.png", px, 0)
    save(OUT / f"{name}_glow.png", lit, 255)


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    with Pool(6) as pool:
        pool.map(sheet, sys.argv[1:] or list(BIOMES), 1)

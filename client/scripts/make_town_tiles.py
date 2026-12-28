#!/usr/bin/env python3
"""The tiles Last City is built from: `town_tiles.png`, and `town_glow.png` for what is lit.

The order of `TILES` is the order of `town::Tile`, which a test checks.
"""
import math
import random
import struct
import zlib
from pathlib import Path

N, ACROSS, DOWN = 32, 16, 5
OUT = Path(__file__).resolve().parent.parent / "crates/meld-client/assets/fx"

STONE = [(48, 45, 58), (74, 70, 84), (100, 96, 110), (124, 119, 131), (148, 143, 150)]
PALE = [(66, 60, 62), (100, 92, 88), (134, 124, 114), (160, 150, 136), (184, 174, 156)]
WOOD = [(36, 24, 22), (58, 38, 30), (84, 56, 40), (110, 76, 50), (138, 100, 64)]
PLASTER = [(94, 78, 68), (126, 106, 86), (156, 134, 106), (178, 156, 124), (196, 176, 142)]
SLATE = [(30, 36, 50), (46, 56, 74), (64, 78, 98), (84, 100, 120), (108, 126, 144)]
CLAY = [(56, 28, 28), (90, 44, 38), (126, 64, 48), (156, 86, 60), (184, 112, 78)]
VERD = [(26, 46, 50), (42, 74, 74), (62, 104, 98), (88, 138, 124), (126, 172, 150)]
BRASS = [(58, 38, 26), (98, 66, 36), (144, 102, 50), (186, 142, 72), (230, 194, 118)]
IRON = [(20, 20, 27), (34, 34, 43), (52, 53, 64), (78, 80, 94), (112, 116, 130)]
MOSS = [(38, 52, 30), (56, 76, 38), (78, 102, 48), (104, 130, 62), (136, 160, 84)]
SOIL = [(38, 28, 24), (56, 42, 34), (76, 58, 44), (98, 76, 56), (120, 96, 72)]
SAND = [(96, 78, 58), (124, 102, 74), (148, 124, 90), (168, 144, 106), (188, 166, 126)]
FIRE = [(120, 40, 18), (196, 84, 28), (240, 146, 50), (255, 196, 96), (255, 234, 170)]
TEAL = [(16, 58, 66), (28, 104, 112), (52, 160, 160), (110, 214, 204), (200, 250, 238)]
SPORE = [(34, 66, 26), (62, 116, 36), (108, 172, 52), (164, 220, 88), (222, 252, 160)]
ICE = [(28, 92, 122), (58, 150, 178), (104, 204, 216), (172, 240, 240), (238, 255, 252)]
BLOOD = [(46, 14, 20), (88, 24, 30), (136, 38, 40), (178, 62, 52), (214, 104, 78)]


def lerp(a, b, t):
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


class Pic:
    def __init__(self, r, w=N, h=N, back=None):
        self.r, self.w, self.h = r, w, h
        self.px = [[back] * w for _ in range(h)]
        self.lit = [[None] * w for _ in range(h)]

    def dot(self, x, y, c, lit=None):
        x, y = int(math.floor(x)), int(math.floor(y))
        if 0 <= x < self.w and 0 <= y < self.h:
            self.px[y][x] = c
            self.lit[y][x] = lit

    def glow(self, x, y, c):
        self.dot(x, y, c, c)

    def rect(self, x0, y0, x1, y1, c):
        for y in range(y0, y1):
            for x in range(x0, x1):
                self.dot(x, y, c)

    def shade(self, x, y, k):
        if 0 <= x < self.w and 0 <= y < self.h and self.px[y][x]:
            self.px[y][x] = tuple(min(255, round(v * k)) for v in self.px[y][x])

    def beam(self, x0, y0, x1, y1, ramp=WOOD):
        """A timber with its light side up and left, and a dark line round it."""
        tall = y1 - y0 > x1 - x0
        for y in range(y0, y1):
            for x in range(x0, x1):
                across = x - x0 if tall else y - y0
                along = y if tall else x
                k = 3 if across <= 1 else 2
                if (along * 7 + across * 13 + self.r.randrange(3)) % 11 == 0:
                    k -= 1
                if across == (x1 - x0 if tall else y1 - y0) - 1:
                    k = 1
                self.dot(x, y, ramp[k])
        edge = [(x, y1) for x in range(x0, x1)] + [(x1, y) for y in range(y0, y1)]
        for x, y in edge:
            self.shade(x, y, 0.72)


def courses(p, ramp, high, least, most, base=2):
    """Cut stone in courses, that carries on from one tile into the next."""
    y = 0
    row = 0
    while y < p.h:
        x, start = 0, p.r.randrange(least) + (row % 2) * (least // 2)
        cuts = []
        while x < p.w:
            wide = min(p.r.randrange(least, most + 1), p.w - x)
            if p.w - x - wide < least // 2:
                wide = p.w - x
            cuts.append((x, wide))
            x += wide
        for x, wide in cuts:
            tone = base + p.r.choice([-1, 0, 0, 0, 1]) * (p.r.random() < 0.8)
            c = lerp(ramp[max(tone, 1)], ramp[2], p.r.random() * 0.5)
            for v in range(high):
                for u in range(wide):
                    px = (x + u + start) % p.w
                    if v == high - 1 or u == wide - 1:
                        p.dot(px, y + v, ramp[0])
                        continue
                    k = 1.0
                    if v == 0 or u == 0:
                        k = 1.22
                    elif v == high - 2 or u == wide - 2:
                        k = 0.80
                    if p.r.random() < 0.10:
                        k *= p.r.choice([0.86, 1.10])
                    p.dot(px, y + v, tuple(min(255, round(a * k)) for a in c))
        y += high
        row += 1


def creep(p, up, thick, ramp=MOSS):
    """Growth from the foot of the tile."""
    tops = [up * (0.55 + 0.45 * math.sin(x * 0.7 + p.r.random() * 1.6)) for x in range(p.w)]
    for x in range(p.w):
        for y in range(p.h):
            left = tops[x] - (p.h - 1 - y)
            if left > 0 and p.r.random() < thick * min(1.0, 0.35 + left / 5):
                p.dot(x, y, ramp[p.r.choice([1, 1, 2, 2, 3])])


def cobbles(p, ramp, cells, joint):
    """Rounded stones set close, seamless on every side."""
    step = p.w / cells
    seeds = []
    for j in range(cells):
        for i in range(cells):
            seeds.append((
                (i + 0.5 + p.r.uniform(-0.28, 0.28) + (j % 2) * 0.5) * step,
                (j + 0.5 + p.r.uniform(-0.22, 0.22)) * step,
                p.r.choice([1.6, 2, 2, 2.3, 2.7]),
            ))
    for y in range(p.h):
        for x in range(p.w):
            near = []
            for sx, sy, tone in seeds:
                dx = (x - sx + p.w / 2) % p.w - p.w / 2
                dy = (y - sy + p.h / 2) % p.h - p.h / 2
                near.append((math.hypot(dx, dy * 1.12), dx, dy, tone))
            near.sort()
            gap = near[1][0] - near[0][0]
            _, dx, dy, tone = near[0]
            if gap < joint:
                p.dot(x, y, ramp[0])
                continue
            tone += -0.10 * (dx + dy * 1.4)
            if gap < joint + 1.2:
                tone -= 0.5
            tone += p.r.uniform(-0.12, 0.12)
            tone = max(0.6, min(3.6, tone))
            p.dot(x, y, lerp(ramp[int(tone)], ramp[int(tone) + 1], tone % 1))


def plaster(p):
    waves = [(p.r.choice([1, 2, 3]), p.r.choice([1, 2, 3]), p.r.uniform(0, math.tau)) for _ in range(5)]
    for y in range(p.h):
        for x in range(p.w):
            v = sum(math.sin(math.tau * (a * x + b * y) / 32 + q) for a, b, q in waves) / 5
            tone = 2.9 + v * 0.9 + p.r.uniform(-0.16, 0.16)
            tone = max(1.0, min(3.9, round(tone * 3) / 3))
            p.dot(x, y, lerp(PLASTER[int(tone)], PLASTER[int(tone) + 1], tone % 1))


def shingles(p, ramp, high=8, wide=8):
    for y in range(p.h):
        row = y // high
        for x in range(p.w):
            u, v = (x + (row % 2) * (wide // 2)) % wide, y % high
            i = ((x + (row % 2) * (wide // 2)) % p.w) // wide
            tone = [2.0, 2.5, 1.6, 2.2, 2.8, 1.9, 2.4][(row * 3 + i * 5 + p.seed) % 7]
            tone += (v - high * 0.4) * 0.11
            if u == 0 or v == high - 1 or (v == high - 2 and u in (1, wide - 1)):
                tone = 0.3
            elif u == 1:
                tone += 0.5
            if v == 0:
                tone = min(tone, 1.0)
            tone = max(0, min(3.9, tone + p.r.uniform(-0.1, 0.1)))
            p.dot(x, y, lerp(ramp[int(tone)], ramp[int(tone) + 1], tone % 1))


def boards(p, ramp, wide=8, upright=True):
    for i in range(0, 32, wide):
        tone = p.r.choice([1.7, 2.0, 2.3])
        for a in range(wide):
            for b in range(32):
                k = tone + (0.6 if a == 0 else 0) + (-0.4 if a == wide - 2 else 0)
                if (b + i * 3) % 23 < 2 and a % 3 == 1:
                    k -= 0.5
                if p.r.random() < 0.10:
                    k -= 0.4
                k = 0 if a == wide - 1 else max(0, min(3.9, k))
                x, y = (i + a, b) if upright else (b, i + a)
                p.dot(x, y, lerp(ramp[int(k)], ramp[int(k) + 1], k % 1))


def pane(p, x0, y0, x1, y1, ramp=FIRE, bars=(1, 1), on=1.0):
    """Glass lit from inside, brightest low in the middle, with somebody's things behind it."""
    cx, cy = (x0 + x1 - 1) / 2, y1 - (y1 - y0) * 0.35
    far = math.hypot(x1 - x0, y1 - y0) * 0.62
    for y in range(y0, y1):
        for x in range(x0, x1):
            t = 1 - math.hypot(x - cx, y - cy) / far
            tone = max(0.6, min(3.99, 1.3 + t * 2.7)) * on
            tone = round(tone * 2) / 2
            c = lerp(ramp[int(tone)], ramp[min(int(tone) + 1, 4)], tone % 1)
            p.glow(x, y, c)
    for i in range(1, bars[0] + 1):
        x = x0 + round((x1 - x0) * i / (bars[0] + 1))
        for y in range(y0, y1):
            p.dot(x, y, WOOD[1])
    for i in range(1, bars[1] + 1):
        y = y0 + round((y1 - y0) * i / (bars[1] + 1))
        for x in range(x0, x1):
            p.dot(x, y, WOOD[1])


def framed(p, x0, y0, x1, y1, ramp=WOOD):
    p.beam(x0 - 3, y0 - 3, x1 + 3, y0, ramp)
    p.beam(x0 - 3, y0, x0, y1, ramp)
    p.beam(x1, y0, x1 + 3, y1, ramp)
    p.beam(x0 - 4, y1, x1 + 4, y1 + 3, ramp)
    for x in range(x0 - 4, x1 + 5):
        p.shade(x, y1 + 4, 0.7)




def stone(p):
    courses(p, STONE, 8, 9, 15)


def stone_moss(p):
    stone(p)
    creep(p, 15, 0.8)


def stone_big(p):
    courses(p, STONE, 16, 14, 20)


def pale(p):
    courses(p, PALE, 16, 14, 20)


def coping(p):
    for y in range(32):
        for x in range(32):
            k = 3.0 + p.r.uniform(-0.3, 0.3) - (0.9 if y > 26 else 0) + (0.6 if y < 3 else 0)
            if x == 31 or y == 31:
                k = 0
            p.dot(x, y, lerp(STONE[int(k)], STONE[min(int(k) + 1, 4)], k % 1))


def cobble(p):
    cobbles(p, STONE, 4, 1.1)


def cobble_moss(p):
    cobble(p)
    for y in range(32):
        for x in range(32):
            if p.px[y][x] == STONE[0] and p.r.random() < 0.8:
                p.dot(x, y, MOSS[p.r.choice([0, 1, 1])])
            elif math.hypot(x - 16, y - 17) < 9 + p.r.uniform(-4, 3) and p.r.random() < 0.5:
                p.dot(x, y, MOSS[p.r.choice([1, 1, 2])])


def flags(p):
    cobbles(p, PALE, 2, 1.2)


def sand(p):
    for y in range(32):
        for x in range(32):
            v = math.sin(math.tau * (x + 2 * y) / 32) * 0.3 + math.sin(math.tau * (3 * x - y) / 32) * 0.25
            k = 2.2 + v + p.r.uniform(-0.35, 0.35)
            p.dot(x, y, lerp(SAND[int(k)], SAND[int(k) + 1], k % 1))


def bed(p):
    """A planted bed: soil, leaves and a few flowers."""
    for y in range(32):
        for x in range(32):
            p.dot(x, y, SOIL[p.r.choice([0, 1, 1, 2])])
    for _ in range(58):
        x, y, c = p.r.randrange(32), p.r.randrange(32), p.r.choice([1, 2, 2, 3])
        for d in range(p.r.randrange(2, 5)):
            p.dot((x + d % 2) % 32, (y - d) % 32, MOSS[min(4, c + (d == 0))])
    for _ in range(5):
        x, y = p.r.randrange(2, 30), p.r.randrange(2, 30)
        c = p.r.choice([(206, 154, 196), (226, 196, 116), (150, 170, 220)])
        for dx, dy in ((0, 0), (1, 0), (0, 1), (-1, 0), (0, -1)):
            p.dot(x + dx, y + dy, c if dx or dy else (250, 236, 190))


def void(p):
    for y in range(32):
        for x in range(32):
            p.dot(x, y, (9, 8, 13))


def wall_plain(p):
    plaster(p)
    p.beam(0, 0, 32, 4)
    for x in range(32):
        p.shade(x, 5, 0.86)


def wall_worn(p):
    plaster(p)
    under = Pic(p.r)
    courses(under, CLAY, 5, 7, 10)
    edge = [9 + 2.5 * math.sin(a * 0.9 + p.r.random()) for a in range(40)]
    for y in range(32):
        for x in range(32):
            a = math.atan2(y - 19, x - 14)
            d = edge[int((a + math.pi) * 6)] - math.hypot(x - 14, (y - 19) * 1.3)
            if d > 0:
                p.dot(x, y, under.px[y][x])
            elif d > -1.2:
                p.dot(x, y, PLASTER[4])
    p.beam(0, 0, 32, 4)


def wall_post(p):
    plaster(p)
    p.beam(0, 0, 32, 4)
    p.beam(13, 4, 19, 32)


def wall_brace(p, flip=False):
    plaster(p)
    for i in range(-2, 34):
        for w in range(-3, 3):
            x = i + w
            y = 32 - i
            c = WOOD[3 if w == -3 else 1 if w == 2 else 2]
            p.dot(31 - x if flip else x, y, c)
    p.beam(0, 0, 32, 4)


def wall_brace_back(p):
    wall_brace(p, True)


def clad(p):
    boards(p, WOOD, 8, True)


def planks(p):
    boards(p, WOOD, 8, False)


def timber(p):
    for y in range(32):
        for x in range(32):
            k = 2.2 + (0.9 if y % 16 < 2 else 0) - (1.6 if y % 16 > 13 else 0)
            if (x * 5 + (y % 16) * 11) % 37 < 4:
                k -= 0.6
            k = max(0, min(3.9, k + p.r.uniform(-0.2, 0.2)))
            p.dot(x, y, lerp(WOOD[int(k)], WOOD[int(k) + 1], k % 1))


def window(p):
    plaster(p)
    p.beam(0, 0, 32, 4)
    pane(p, 9, 9, 23, 25, bars=(1, 1))
    framed(p, 9, 9, 23, 25)


def window_dim(p):
    plaster(p)
    p.beam(0, 0, 32, 4)
    pane(p, 10, 9, 22, 25, bars=(1, 1), on=0.55)
    for y in range(9, 25):
        for x in list(range(3, 9)) + list(range(23, 29)):
            p.dot(x, y, VERD[1 if y % 3 == 0 else 2])
    framed(p, 10, 9, 22, 25)


def window_dark(p):
    plaster(p)
    p.beam(0, 0, 32, 4)
    for y in range(9, 25):
        for x in range(9, 23):
            p.dot(x, y, SLATE[0 if (x + y) % 9 < 6 else 1])
    p.rect(15, 9, 17, 25, WOOD[1])
    p.rect(9, 16, 23, 18, WOOD[1])
    framed(p, 9, 9, 23, 25)


def window_stone(p):
    """Tall and pointed, leaded, in a stone wall."""
    stone(p)
    for y in range(3, 30):
        half = 7 if y > 11 else 7 * math.sqrt(max(0, 1 - ((11 - y) / 8.5) ** 2))
        for x in range(32):
            d = abs(x - 15.5)
            if d < half:
                t = 1 - math.hypot((x - 15.5) / 9, (y - 19) / 17)
                k = max(0.8, min(3.9, 1.2 + 2.6 * t))
                if (x + y) % 6 == 0 or (x - y) % 6 == 0:
                    p.dot(x, y, IRON[1])
                else:
                    p.glow(x, y, lerp(FIRE[int(k)], FIRE[int(k) + 1], k % 1))
            elif d < half + 2.6:
                p.dot(x, y, STONE[4 if x < 16 else 3])


def window_shop(p):
    """A wide shop window. It runs on into the next."""
    boards(p, WOOD, 8, True)
    pane(p, 0, 7, 32, 25, bars=(3, 0))
    for x, h, c in ((5, 6, VERD), (12, 8, CLAY), (20, 5, SLATE), (27, 7, BRASS)):
        for y in range(25 - h, 25):
            for d in range(-2, 2):
                p.dot(x + d, y, c[1 if d == 1 else 2])
    p.beam(0, 3, 32, 7)
    p.beam(0, 25, 32, 29)


def round_window(p):
    stone(p)
    for y in range(32):
        for x in range(32):
            d = math.hypot(x - 15.5, y - 15.5)
            if d < 8.5:
                k = max(0.8, 3.7 - d * 0.32)
                p.glow(x, y, lerp(TEAL[int(k)], TEAL[int(k) + 1], k % 1))
                if abs(x - 15.5) < 1 or abs(y - 15.5) < 1:
                    p.dot(x, y, BRASS[1])
            elif d < 11.5:
                a = math.atan2(y - 15.5, x - 15.5)
                p.dot(x, y, BRASS[4 if a < -1.2 and a > -2.8 else 2 if d < 10.5 else 1])


def door(p):
    """One wide and two high: 32 by 64."""
    q = Pic(p.r)
    stone(q)
    for y in range(64):
        for x in range(32):
            p.dot(x, y, q.px[y % 32][x])
    for y in range(9, 64):
        half = 11 if y > 19 else 11 * math.sqrt(max(0, 1 - ((19 - y) / 10.5) ** 2))
        for x in range(32):
            d = abs(x - 15.5)
            if d < half:
                k = 2.2 + (0.5 if (x + 2) % 6 == 0 else 0) - (1.8 if (x + 2) % 6 == 5 else 0)
                k = max(0, k + p.r.uniform(-0.25, 0.25))
                p.dot(x, y, lerp(WOOD[int(k)], WOOD[int(k) + 1], k % 1))
            elif d < half + 3.2:
                p.dot(x, y, STONE[0] if (y // 6 + int(d < half + 1)) % 7 == 0 else STONE[4 if x < 16 else 3])
    for y in (27, 48):
        for x in range(5, 27):
            p.dot(x, y, IRON[4])
            p.dot(x, y + 1, IRON[2])
            p.dot(x, y + 2, IRON[1])
    for x in range(12, 20):
        for y in range(16, 23):
            if x in (15, 16):
                p.dot(x, y, IRON[1])
            else:
                p.glow(x, y, FIRE[3])
    for dx, dy in ((0, 0), (1, 0), (0, 1), (1, 1)):
        p.dot(22 + dx, 38 + dy, BRASS[4 - dy])


def slate(p):
    shingles(p, SLATE)


def slate_moss(p):
    shingles(p, SLATE)
    for _ in range(7):
        x, y = p.r.randrange(32), p.r.randrange(32)
        for _ in range(16):
            p.dot((x + p.r.randrange(-3, 4)) % 32, (y + p.r.randrange(-2, 3)) % 32, MOSS[p.r.choice([1, 1, 2])])


def clay(p):
    shingles(p, CLAY, 8, 8)


def verdigris(p):
    """Seamed copper plate, gone green."""
    for y in range(32):
        for x in range(32):
            k = 2.3 + 0.5 * math.sin(math.tau * (x + y * 2) / 32) + p.r.uniform(-0.25, 0.25)
            if x % 16 == 0:
                k = 3.8
            if x % 16 in (1, 15):
                k = 0.7
            if y == 31:
                k = 0.4
            if (x * 7 + y * 3) % 61 < 3:
                p.dot(x, y, BRASS[1])
                continue
            k = max(0, min(3.9, k))
            p.dot(x, y, lerp(VERD[int(k)], VERD[int(k) + 1], k % 1))


def brick(p):
    courses(p, CLAY, 6, 8, 11)


def brass(p):
    """Riveted plate."""
    for y in range(32):
        for x in range(32):
            k = 2.0 + 0.4 * math.sin(math.tau * (x - y) / 32) + p.r.uniform(-0.2, 0.2)
            if x in (0, 1) or y in (0, 1):
                k = 3.2
            if x in (30, 31) or y in (30, 31):
                k = 0.7
            p.dot(x, y, lerp(BRASS[int(k)], BRASS[int(k) + 1], k % 1))
    for x in (5, 15, 25):
        for y in (5, 26):
            p.dot(x, y, BRASS[4])
            p.dot(x + 1, y + 1, BRASS[0])


def iron(p):
    for y in range(32):
        for x in range(32):
            k = 1.9 + p.r.uniform(-0.3, 0.3) + (0.8 if x % 16 < 2 else 0) - (1.0 if x % 16 > 13 else 0)
            p.dot(x, y, lerp(IRON[int(max(k, 0))], IRON[int(max(k, 0)) + 1], max(k, 0) % 1))


def awning(p, ramp):
    for y in range(32):
        for x in range(32):
            c = ramp if (x // 8) % 2 == 0 else PALE
            k = 2.6 - (0.8 if x % 8 == 7 else 0) + (0.5 if x % 8 == 1 else 0) - y * 0.02 + p.r.uniform(-0.15, 0.15)
            if y > 26 and (x % 8 in (0, 7) or y > 29 and x % 8 in (1, 6)):
                p.dot(x, y, None)
                continue
            p.dot(x, y, lerp(c[int(k)], c[int(k) + 1], k % 1))


def awning_red(p):
    awning(p, BLOOD)


def awning_teal(p):
    awning(p, VERD)


def grille(p):
    for y in range(32):
        for x in range(32):
            a, b = x % 8, y % 16
            if a < 3:
                p.dot(x, y, IRON[[4, 3, 1][a]])
            elif b < 3:
                p.dot(x, y, IRON[[3, 2, 1][b]])


def crate(p):
    boards(p, WOOD, 8, False)
    for y in range(32):
        for x in range(32):
            if abs(x - y) < 3:
                p.dot(x, y, WOOD[3 if x > y else 2])
    p.beam(0, 0, 32, 4)
    p.beam(0, 28, 32, 32)
    p.beam(0, 0, 4, 32)
    p.beam(28, 0, 32, 32)


def furnace(p):
    """The mouth of the forge: 64 by 32."""
    q = Pic(p.r)
    brick(q)
    for y in range(32):
        for x in range(64):
            p.dot(x, y, q.px[y][x % 32])
    for y in range(4, 32):
        for x in range(64):
            d = math.hypot((x - 31.5) / 24, (y - 30) / 25)
            if d < 1:
                t = 1 - math.hypot((x - 31.5) / 25, (y - 31) / 22)
                k = max(0.0, min(3.95, 0.4 + t * 4.0 + 0.4 * math.sin(x * 0.9) * math.cos(y * 0.7)))
                k = round(k * 2) / 2
                p.glow(x, y, lerp(FIRE[int(k)], FIRE[min(4, int(k) + 1)], k % 1))
            elif d < 1.14:
                p.dot(x, y, STONE[3 if (x + y) % 9 else 0])


def flasks(p):
    """A shelf of what the alembic has made."""
    p.rect(0, 0, 32, 32, WOOD[1])
    for shelf in (15, 31):
        for x in range(32):
            p.dot(x, shelf, WOOD[4])
            p.dot(x, shelf - 1, WOOD[3])
        for i, ramp in enumerate(p.r.sample([SPORE, TEAL, FIRE, SPORE, BLOOD, TEAL], 4)):
            x, h = 4 + i * 8, p.r.randrange(5, 9)
            for y in range(shelf - 1 - h, shelf - 1):
                half = 1 if y < shelf - h + 1 else 3
                for d in range(-half, half):
                    k = 3 if d == -half + 1 else 2
                    if half == 1:
                        p.dot(x + d, y, PALE[3])
                    else:
                        p.glow(x + d, y, ramp[k])


def vault(p):
    """The strongroom door: 64 by 64."""
    q = Pic(p.r)
    stone_big(q)
    for y in range(64):
        for x in range(64):
            p.dot(x, y, q.px[y % 32][x % 32])
            dx, dy = x - 31.5, y - 31.5
            d, a = math.hypot(dx, dy), math.atan2(dy, dx)
            light = 0.8 * math.cos(a + 2.35)
            if d < 29:
                if d > 25.5:
                    p.dot(x, y, IRON[1 + (light > 0)])
                elif d > 23:
                    p.glow(x, y, TEAL[3 if int((a + math.pi) * 12) % 3 else 2])
                elif d > 17:
                    k = max(0, min(3.9, 2.0 + light + p.r.uniform(-0.2, 0.2)))
                    p.dot(x, y, lerp(BRASS[int(k)], BRASS[int(k) + 1], k % 1))
                    if int((a + math.pi) / math.tau * 12 * 4) % 4 == 0 and 19 < d < 21.5:
                        p.dot(x, y, BRASS[4])
                elif d > 15.5:
                    p.dot(x, y, BRASS[0])
                else:
                    k = max(0, min(3.9, 1.8 + light * 0.9 + p.r.uniform(-0.2, 0.2)))
                    p.dot(x, y, lerp(IRON[int(k)], IRON[int(k) + 1], k % 1))
                    spoke = abs(math.sin(a * 2.5)) * d
                    if d < 12 and (spoke < 1.6 or 9.5 < d < 11.8):
                        p.dot(x, y, BRASS[4 if light > 0.1 else 2])
                    if d < 4:
                        p.glow(x, y, TEAL[4 if d < 2 else 3])


def notices(p):
    """What is pinned to the board: 64 by 64."""
    q = Pic(p.r)
    planks(q)
    for y in range(64):
        for x in range(64):
            p.dot(x, y, q.px[y % 32][x % 32])
    spots = [(3, 4, 15, 19), (21, 2, 14, 16), (38, 5, 21, 25), (5, 27, 18, 15), (26, 22, 11, 15),
             (3, 45, 13, 16), (19, 41, 19, 20), (41, 34, 18, 13), (42, 50, 16, 12)]
    for x0, y0, w, h in spots:
        tint = p.r.choice([PALE, PALE, PLASTER, SAND])
        lean = p.r.choice([-1, 0, 0, 1])
        for y in range(h):
            for x in range(w):
                dx = x0 + x + (lean * y) // 9
                p.dot(dx, y0 + y, tint[4 if y < h - 2 else 3])
                p.shade(dx + 1, y0 + y + 1, 0.9)
        for y in range(4, h - 3, 3):
            for x in range(2, w - 2 - p.r.randrange(4)):
                if p.r.random() < 0.85:
                    p.dot(x0 + x + (lean * y) // 9, y0 + y, WOOD[1])
        if w > 17 and h > 18:
            for y in range(8):
                for x in range(9):
                    if math.hypot(x - 4, y - 3.5) < 4:
                        p.dot(x0 + 5 + x, y0 + 4 + y, BLOOD[2 if (x + y) % 3 else 1])
        p.dot(x0 + w // 2, y0 + 1, BLOOD[4])
        p.dot(x0 + w // 2, y0 + 2, BLOOD[2])


def names(p):
    """Cut into the Vanguard Wall and still bright."""
    courses(p, PALE, 32, 32, 32, 2)
    y = 4
    while y < 28:
        x = 3 + p.r.randrange(3)
        while x < 27:
            for d in range(p.r.randrange(2, 7)):
                if x + d < 29:
                    p.glow(x + d, y, BRASS[4] if p.r.random() < 0.8 else FIRE[3])
                    p.dot(x + d, y + 1, PALE[1])
            x += p.r.randrange(5, 9)
        y += 4


def laurel(p):
    """The crown over the names: 64 by 32."""
    q = Pic(p.r)
    pale(q)
    for y in range(32):
        for x in range(64):
            p.dot(x, y, q.px[y][x % 32])
    for side in (-1, 1):
        for i in range(13):
            a = 0.35 + i * 0.2
            x, y = 31.5 + side * math.sin(a) * 14, 16 + math.cos(a) * 12
            for d in range(4):
                p.glow(x + side * d * 0.8, y - d * 0.9, BRASS[4 if d < 2 else 3])
                p.dot(x - side * d * 0.7, y - d * 0.4, BRASS[2])
    for i in range(9):
        for d in range(-(8 - i) // 3, (8 - i) // 3 + 1):
            p.glow(31.5 + d, 20 - i, FIRE[4 if i > 4 else 3])


def ivy(p):
    for _ in range(9):
        x, y = p.r.randrange(32), 0
        for _ in range(p.r.randrange(14, 32)):
            p.dot(x % 32, y, MOSS[0])
            if p.r.random() < 0.75:
                s = p.r.choice([-1, 1])
                c = p.r.choice([1, 2, 2, 3])
                for dx, dy in ((s, 0), (2 * s, 0), (s, -1), (s, 1)):
                    p.dot((x + dx) % 32, y + dy, MOSS[c])
            y += 1
            x += p.r.choice([-1, 0, 0, 0, 1])


def bloom(p):
    """A clump of flowers standing up out of the bottom edge."""
    for i in range(11):
        x, tall = 2 + i * 2.7 + p.r.uniform(-1, 1), p.r.randrange(9, 25)
        lean = p.r.uniform(-0.12, 0.12)
        for y in range(tall):
            p.dot(int(x + lean * y) % 32, 31 - y, MOSS[1 if y < 5 else 2])
            if y in (4, 9, 14) and y < tall - 4:
                for d in (1, 2):
                    p.dot(int(x + lean * y + d * p.r.choice([-1, 1])) % 32, 31 - y - d // 2, MOSS[3])
        cx, cy = int(x + lean * tall), 31 - tall
        petal, heart = p.r.choice([(BLOOD[4], BRASS[4]), (PALE[4], BRASS[4]), (BRASS[4], BLOOD[3])])
        for dx, dy in ((-2, 0), (-1, 0), (1, 0), (2, 0), (0, -2), (0, -1), (0, 1), (0, 2), (-1, -1), (1, -1), (-1, 1), (1, 1)):
            p.glow((cx + dx) % 32, cy + dy, petal)
        p.glow(cx % 32, cy, heart)


def banner(p, ramp, mark):
    for y in range(64):
        for x in range(4, 28):
            if y > 63 - abs(x - 15.5) * 0.9 - 2 and y > 50:
                continue
            k = 2.2 + 0.5 * math.sin(x * 0.7) + p.r.uniform(-0.1, 0.1) - (1.3 if x in (4, 27) else 0)
            p.dot(x, y, lerp(ramp[int(max(0, k))], ramp[int(max(0, k)) + 1], max(0, k) % 1))
            if x in (6, 25):
                p.dot(x, y, BRASS[3])
    mark(p)
    p.beam(1, 0, 31, 3)


def crest(p):
    for y in range(14, 40):
        for x in range(9, 23):
            d = math.hypot(x - 15.5, (y - 26) * 0.8)
            if 5 < d < 7 or abs(x - 15.5) < 1 and 16 < y < 38:
                p.dot(x, y, BRASS[4 if x < 16 else 3])


def banner_red(p):
    banner(p, BLOOD, crest)


def banner_teal(p):
    banner(p, VERD, crest)


def lantern(p):
    for y in range(32):
        for x in range(32):
            if x in (0, 1, 30, 31) or y in (0, 1, 30, 31) or x in (15, 16):
                p.dot(x, y, IRON[2])
            else:
                t = 1 - math.hypot((x - 15.5) / 20, (y - 18) / 20)
                p.glow(x, y, lerp(FIRE[2], FIRE[4], max(0, min(1, t))))


def straw(p):
    for y in range(32):
        for x in range(32):
            k = 2.0 + ((x * 5 + y * 3 + p.r.randrange(4)) % 9) * 0.2
            p.dot(x, y, lerp(SAND[int(k)], SAND[min(4, int(k) + 1)], k % 1))
    for y in (7, 8, 23, 24):
        for x in range(32):
            p.dot(x, y, WOOD[2 + y % 2])


def target(p):
    straw(p)
    for y in range(32):
        for x in range(32):
            d = math.hypot(x - 15.5, y - 15.5)
            if d < 13:
                c = BLOOD if int(d / 3.3) % 2 == 0 else PALE
                p.dot(x, y, c[3 if x + y < 30 else 2])


def water(p, ramp):
    """Dark, with a few long glints on it, so that the tile does not show."""
    glint = [(p.r.randrange(32), p.r.randrange(32), p.r.randrange(4, 11)) for _ in range(7)]
    for y in range(32):
        for x in range(32):
            v = math.sin(math.tau * y / 32 + 1.5 * math.sin(math.tau * x / 32))
            k = round((1.0 + v * 0.2) * 3) / 3
            p.glow(x, y, lerp(ramp[int(k)], ramp[int(k) + 1], k % 1))
    for x, y, n in glint:
        for i in range(n):
            p.glow((x + i) % 32, y, ramp[3 if 0 < i < n - 1 else 2])


def wound(p):
    water(p, TEAL)


def pool(p):
    water(p, SPORE)


def crystal(p):
    """Faint planes at two slants. Anything bolder shows as a net on a crystal this big."""
    for y in range(32):
        for x in range(32):
            a, b = (x + y // 2) % 16, (x - y + 5) % 32
            tone = 1.40 + 0.16 * (a < 6) + 0.14 * (b < 11)
            p.glow(x, y, lerp(ICE[int(tone)], ICE[int(tone) + 1], tone % 1))
    x, y = p.r.randrange(4, 28), p.r.randrange(4, 28)
    p.glow(x, y, ICE[3])
    p.glow(x, y - 1, ICE[2])


def crystal_door(p):
    """A pointed way in, with light coming out of it. One wide and two high."""
    for y in range(3, 64):
        half = min(11.0, (y - 3) * 0.55)
        for x in range(32):
            d = abs(x - 15.5)
            if d < half - 2.5:
                k = 2.3 + 1.5 * (1 - d / 11) * (y / 64)
                k = round(k * 4) / 4
                p.glow(x, y, lerp(ICE[int(k)], ICE[min(4, int(k) + 1)], k % 1))
            elif d < half - 1.2:
                p.dot(x, y, ICE[0])
            elif d < half + 2.5:
                p.glow(x, y, ICE[3 if x < 16 else 2])
            elif d < half + 3.6:
                p.dot(x, y, ICE[0])


def ember(p):
    """What shows at the foot of the Underfold's stair."""
    for y in range(32):
        for x in range(32):
            k = max(0, min(3.9, (y / 31) ** 2 * 2.3 + p.r.uniform(-0.15, 0.15)))
            p.glow(x, y, lerp((18, 9, 14), FIRE[int(k)], min(1, (y / 31) ** 1.6 + 0.02)))


def stair(p):
    for y in range(32):
        for x in range(32):
            v = y % 8
            k = [3.6, 3.0, 2.8, 2.6, 1.2, 1.0, 0.8, 0.0][v] + p.r.uniform(-0.15, 0.15)
            if x % 16 == (15 if (y // 8) % 2 else 7) and v < 7:
                k -= 0.8
            k = max(0, min(3.9, k))
            p.dot(x, y, lerp(STONE[int(k)], STONE[int(k) + 1], k % 1))


TILES = [
    (stone, 1, 1), (stone_moss, 1, 1), (stone_big, 1, 1), (pale, 1, 1),
    (coping, 1, 1), (cobble, 1, 1), (cobble_moss, 1, 1), (flags, 1, 1),
    (sand, 1, 1), (bed, 1, 1), (void, 1, 1), (wall_plain, 1, 1),
    (wall_worn, 1, 1), (wall_post, 1, 1), (wall_brace, 1, 1), (wall_brace_back, 1, 1),
    (clad, 1, 1), (planks, 1, 1), (timber, 1, 1), (window, 1, 1),
    (window_dim, 1, 1), (window_dark, 1, 1), (window_stone, 1, 1), (window_shop, 1, 1),
    (round_window, 1, 1), (slate, 1, 1), (slate_moss, 1, 1), (clay, 1, 1),
    (verdigris, 1, 1), (brick, 1, 1), (brass, 1, 1), (iron, 1, 1),
    (awning_red, 1, 1), (awning_teal, 1, 1), (grille, 1, 1), (crate, 1, 1),
    (flasks, 1, 1), (names, 1, 1), (ivy, 1, 1), (lantern, 1, 1),
    (straw, 1, 1), (target, 1, 1), (wound, 1, 1), (pool, 1, 1),
    (ember, 1, 1), (stair, 1, 1), (furnace, 2, 1),
    (laurel, 2, 1), (door, 1, 2), (banner_red, 1, 2), (banner_teal, 1, 2),
    (vault, 2, 2), (notices, 2, 2), (crystal, 1, 1), (crystal_door, 1, 2),
    (bloom, 1, 1),
]


def places():
    """Where each tile goes: the first free spot, in reading order."""
    taken, at = set(), []
    for _, w, h in TILES:
        spot = next(
            (c, r)
            for r in range(DOWN - h + 1)
            for c in range(ACROSS - w + 1)
            if all((c + i, r + j) not in taken for i in range(w) for j in range(h))
        )
        taken |= {(spot[0] + i, spot[1] + j) for i in range(w) for j in range(h)}
        at.append(spot)
    return at


def save(path, rows, alpha, solid=lambda x, y: 255):
    raw = bytearray()
    for y, row in enumerate(rows):
        raw.append(0)
        for x, c in enumerate(row):
            raw += bytes([*c, solid(x, y)]) if c else bytes([0, 0, 0, alpha])

    def chunk(tag, data):
        body = tag + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    head = struct.pack(">IIBBBBB", len(rows[0]), len(rows), 8, 6, 0, 0, 0)
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b"")
    )


def main():
    wide, high = ACROSS * N, DOWN * N
    face = [[None] * wide for _ in range(high)]
    glow = [[None] * wide for _ in range(high)]
    for i, ((draw, w, h), (c, r)) in enumerate(zip(TILES, places())):
        p = Pic(random.Random(1000 + i), w * N, h * N)
        p.seed = i
        draw(p)
        for y in range(h * N):
            for x in range(w * N):
                face[r * N + y][c * N + x] = p.px[y][x]
                glow[r * N + y][c * N + x] = p.lit[y][x]
    save(OUT / "town_tiles.png", face, 0)
    save(OUT / "town_glow.png", glow, 255)


if __name__ == "__main__":
    main()

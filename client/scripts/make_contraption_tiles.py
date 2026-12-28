#!/usr/bin/env python3
"""What traps and puzzle pieces are fitted with: `contraptions.png`, and `_glow.png` for what is lit.

It is laid out as `make_delve_tiles.py` lays out a floor's own sheet, so `delve_build` can cut from
it: materials from row 3, pictures in rows 6 and 7. Their stone is the floor's own, so rows 0 and 1
are free for what grows on Nestiph's (DG-96).
"""
import math
import random

from make_delve_tiles import GOLD, HAZARD, LAVA, RUST, Wave, at, cracks, fill
from make_town_tiles import BLOOD, BRASS, IRON, MOSS, N, OUT, SPORE, TEAL, WOOD, Pic, save

SIDE = 8 * N
FLESH = [(24, 46, 62), (42, 82, 98), (72, 128, 138), (118, 178, 178), (188, 230, 220)]
PLUM = [(44, 22, 62), (80, 40, 104), (126, 70, 150), (176, 114, 196), (228, 180, 238)]
CHERRY = [(92, 18, 40), (156, 36, 56), (214, 70, 76), (248, 126, 112), (255, 206, 180)]
AZURE = [(20, 38, 104), (34, 70, 166), (62, 118, 222), (118, 178, 250), (206, 234, 255)]


def iron(p):
    w = Wave(p.r)
    fill(p, IRON, lambda x, y: 2.2 + 0.7 * w(x, y) - (1.2 if y % 16 == 15 else 0) + (0.7 if y % 16 == 0 else 0))
    for y in (4, 20):
        for x in range(4, N, 8):
            p.dot(x, y, IRON[4])
            p.dot(x, y + 1, IRON[0])


def rusty(p):
    w = Wave(p.r)
    fill(p, RUST, lambda x, y: 1.7 + 1.3 * w(x, y), 0.3)
    for _ in range(60):
        p.dot(p.r.randrange(N), p.r.randrange(N), IRON[p.r.choice([1, 2, 3])])


def brass(p):
    w = Wave(p.r)
    fill(p, BRASS, lambda x, y: 2.5 + 0.8 * w(x, y) + (0.6 if (x + y) % 16 == 0 else 0))


def wood(p):
    w = Wave(p.r, most=2)
    fill(p, WOOD, lambda x, y: 0.3 if x % 8 == 7 else 2.3 + 0.9 * math.sin((x * 1.3 + 2 * w(x // 8 * 8, y)) * 1.7) * 0.6)


def acid(p):
    """A bright pool, darker in the hollows between its bubbles."""
    w = Wave(p.r, most=3)
    fill(p, SPORE, lambda x, y: 2.5 + 1.3 * w(x, y), 0.1, lit=True)
    for _ in range(9):
        x, y, r = p.r.randrange(3, N - 3), p.r.randrange(3, N - 3), p.r.choice([1.5, 2, 2.6])
        for a in range(24):
            q = a / 24 * math.tau
            p.glow(x + math.cos(q) * r, y + math.sin(q) * r, SPORE[4 if math.sin(q) < 0 else 1])


def dark(p):
    p.rect(0, 0, N, N, (9, 8, 12))
    cracks(p, (18, 16, 22), 5, 12)


def gold(p):
    w = Wave(p.r)
    fill(p, GOLD, lambda x, y: 2.6 + 1.1 * w(x, y))


def vine(p):
    w = Wave(p.r)
    fill(p, [(30, 34, 24), (50, 58, 32), (76, 86, 42), (108, 112, 56), (146, 142, 78)], lambda x, y: 1.9 + w(x, y) + (0.8 if x % 8 == 2 else 0), 0.3)


def ring(p, r, wide, ramp, k):
    for y in range(N):
        for x in range(N):
            d = math.hypot(x - 15.5, y - 15.5)
            if r - wide <= d < r:
                p.glow(x, y, at(ramp, k))


def strokes(p, lines, ramp, k):
    for x0, y0, x1, y1 in lines:
        n = int(max(abs(x1 - x0), abs(y1 - y0))) + 1
        for i in range(n + 1):
            x, y = x0 + (x1 - x0) * i / n, y0 + (y1 - y0) * i / n
            p.glow(x, y, at(ramp, k))
            p.glow(x + 1, y, at(ramp, k - 0.8))


def rune(p):
    """A flame in a circle, for the trap that burns."""
    ring(p, 15.5, 2, LAVA, 2.4)
    ring(p, 11.6, 1, LAVA, 1.6)
    strokes(p, [(15, 5, 9, 16), (9, 16, 12, 23), (12, 23, 19, 23), (19, 23, 22, 16), (22, 16, 18, 12), (18, 12, 15, 5), (15, 14, 13, 19), (15, 14, 18, 19)], LAVA, 3.2)
    for i in range(12):
        a = i / 12 * math.tau
        p.glow(15.5 + math.cos(a) * 12.8, 15.5 + math.sin(a) * 12.8, LAVA[4])


def emblem(p):
    """The foot of whoever should stand here."""
    for y in range(N):
        for x in range(N):
            sole = ((x - 15) / 4.2) ** 2 + ((y - 13) / 6.5) ** 2 < 1
            heel = ((x - 15.5) / 3.4) ** 2 + ((y - 24) / 3.0) ** 2 < 1
            if sole or heel:
                p.glow(x, y, at(TEAL, 3.0 if (x + y) % 5 else 2.4))


def scuffs(p):
    """Ground somebody has been at."""
    cracks(p, (22, 19, 24), 9, 13)
    cracks(p, (58, 52, 54), 4, 7)
    for _ in range(34):
        a, d = p.r.uniform(0, math.tau), p.r.uniform(2, 14)
        p.dot(15 + math.cos(a) * d, 15 + math.sin(a) * d, p.r.choice([(40, 35, 38), (74, 66, 64), (96, 86, 78)]))


def leaves(p):
    for _ in range(40):
        x, y, c = p.r.randrange(2, N - 3), p.r.randrange(2, N - 3), MOSS[p.r.choice([1, 2, 2, 3])]
        for dx, dy in ((0, 0), (1, 0), (0, 1), (1, 1), (2, 1)):
            p.dot(x + dx, y + dy, c)
    for _ in range(9):
        x, y = p.r.randrange(3, N - 3), p.r.randrange(3, N - 3)
        for dx, dy, k in ((0, 0, 4), (1, 0, 3), (0, 1, 3), (1, 1, 2)):
            p.dot(x + dx, y + dy, BLOOD[k])


def arrow(p):
    """Cut into a block, to say it can be pushed."""
    for y in range(6, 26):
        half = (y - 5) * 0.62 if y < 17 else 3.2
        for x in range(N):
            if abs(x - 15.5) <= half:
                p.glow(x, y, at(HAZARD, 2.6 if x < 15 else 2.0))


def ember(p):
    """Something burning under a crust."""
    w = Wave(p.r, most=3)
    fill(p, LAVA, lambda x, y: 2.4 + 1.5 * w(x, y), 0.15, lit=True)


def flesh(ramp):
    """Slime stretched thin: soft light and shade, a few runs down it, and bubbles held in it."""
    def draw(p):
        w, runs = Wave(p.r, most=2), Wave(p.r, most=2)
        for y in range(N):
            for x in range(N):
                k = 2.1 + 0.7 * w(x, y) + (0.7 if abs(runs(x, y // 6)) < 0.07 else 0)
                p.dot(x, y, at(ramp, k, 2), at(ramp, k * 0.4, 2))
        for _ in range(5):
            x, y, r = p.r.randrange(N), p.r.randrange(N), p.r.choice([2.3, 2.9, 3.6])
            for dy in range(-5, 6):
                for dx in range(-5, 6):
                    d = math.hypot(dx, dy)
                    if d <= r:
                        k = 3.8 if math.hypot(dx + r * 0.4, dy + r * 0.4) < r * 0.4 else 1.3 if d > r - 1 else 2.8
                        p.dot((x + dx) % N, (y + dy) % N, at(ramp, k), at(ramp, k * 0.6))
    return draw


def broth(ramp):
    """What a pool is filled with."""
    def draw(p):
        w = Wave(p.r, most=2)
        fill(p, ramp, lambda x, y: 2.1 + 1.2 * w(x, y), 0.06, lit=True)
        for _ in range(7):
            x, y, r = p.r.randrange(3, N - 3), p.r.randrange(3, N - 3), p.r.choice([1.5, 2.0])
            for a in range(20):
                q = a / 20 * math.tau
                p.glow(x + math.cos(q) * r, y + math.sin(q) * r, ramp[4 if math.sin(q) < 0 else 1])
    return draw


def splat(p):
    """A puddle, run out where it could."""
    arms = [(p.r.uniform(0, math.tau), p.r.uniform(1.5, 4.5), p.r.randint(3, 6)) for _ in range(5)]
    for y in range(N):
        for x in range(N):
            dx, dy = x - 15.5, y - 15.5
            a, d = math.atan2(dy, dx), math.hypot(dx, dy)
            far = 9.5 + sum(k * max(0, math.cos(a - b)) ** (n * 3) for b, k, n in arms)
            if d < far:
                p.dot(x, y, at(FLESH, 0.9 if d > far - 1.4 else 3.4 if dx + dy < -9 and d > far - 4 else 2.2 + 0.3 * math.sin(d)))


def shade(p):
    """The shadow of something overhead."""
    for y in range(N):
        for x in range(N):
            d = math.hypot(x - 15.5, y - 15.5)
            if d < 11 or (d < 15 and (x + y) % 2 == 0):
                p.dot(x, y, (14, 14, 24) if d < 9 else (24, 26, 38))


def gullet(p):
    """Down, and round."""
    for y in range(N):
        for x in range(N):
            dx, dy = x - 15.5, y - 15.5
            d, a = math.hypot(dx, dy), math.atan2(dy, dx)
            if d < 15.8:
                fold = math.sin(a * 5 + d * 0.55)
                p.dot(x, y, (8, 12, 20) if d < 5 else at(FLESH, max(0.0, (d - 5) * 0.16 + 0.55 * fold)))


HOTIRON = [(72, 20, 14), (140, 36, 12), (214, 70, 12), (255, 132, 26), (255, 204, 84)]
# The railway's lamps (DG-95): dark, middle, the color it shines, its glint.
GLASS = {
    "red": [(58, 8, 14), (130, 14, 22), (236, 22, 30), (255, 130, 110)],
    "blue": [(10, 22, 60), (20, 52, 130), (36, 112, 240), (160, 210, 255)],
    "amber": [(62, 40, 6), (140, 90, 8), (250, 176, 12), (255, 234, 130)],
    "green": [(8, 44, 20), (16, 100, 40), (36, 208, 76), (170, 255, 180)],
    "violet": [(38, 14, 62), (84, 30, 134), (172, 60, 244), (226, 176, 255)],
}


def hot(p):
    w = Wave(p.r, most=3)
    fill(p, HOTIRON, lambda x, y: 2.4 + 1.2 * w(x, y), 0.2, lit=True)


def glass(name, lit):
    def draw(p):
        ramp = GLASS[name]
        for y in range(N):
            for x in range(N):
                rib = (x + y) % 8 < 2
                c = ramp[(1 if rib else 2)] if lit else ramp[0 if rib else 1]
                if (x % 16, y % 16) in ((3, 3), (4, 3), (3, 4)):
                    c = ramp[3] if lit else ramp[2]
                p.dot(x, y, c, c if lit else None)
    return draw


def spark(p):
    for y in range(N):
        for x in range(N):
            c = (232, 252, 255) if (x * 3 + y) % 7 < 3 else (90, 196, 255)
            p.glow(x, y, c)


def soot(p):
    w = Wave(p.r, most=3)
    fill(p, [(10, 9, 12), (20, 18, 22), (32, 30, 36), (52, 50, 58), (84, 82, 92)], lambda x, y: 1.6 + 1.4 * w(x, y), 0.5)


def steel(p):
    w = Wave(p.r)
    fill(p, [(52, 56, 68), (96, 102, 118), (144, 152, 168), (192, 200, 214), (236, 240, 248)], lambda x, y: 2.6 + 0.6 * w(x, y), 0.2)


def steam(p):
    w = Wave(p.r, most=3)
    fill(p, [(120, 118, 128), (150, 148, 158), (182, 180, 190), (212, 212, 220), (240, 240, 246)], lambda x, y: 2.6 + 1.2 * w(x, y), 0.15)

# Slake's table (DG-97).
VELVET = [(46, 6, 20), (92, 12, 32), (146, 22, 46), (196, 44, 62), (236, 98, 96)]
CREAM = [(132, 112, 104), (178, 158, 140), (216, 200, 176), (242, 230, 206), (255, 250, 236)]
GLAZE = [(60, 24, 12), (112, 50, 20), (170, 88, 32), (220, 140, 56), (252, 206, 116)]
GRAPES = [(36, 12, 54), (70, 26, 98), (112, 50, 146), (162, 94, 194), (222, 170, 240)]
ICING = [(150, 56, 92), (206, 98, 134), (242, 154, 178), (255, 204, 212), (255, 240, 240)]
TONGUE = [(112, 20, 48), (174, 44, 72), (224, 86, 104), (248, 142, 146), (255, 212, 206)]
PLATE = [(70, 72, 92), (122, 128, 152), (176, 184, 206), (220, 226, 240), (255, 255, 255)]


def velvet(p):
    """Damask: gold lozenges on crimson, each with a flower in it."""
    w = Wave(p.r)
    fill(p, VELVET, lambda x, y: 2.2 + 0.6 * w(x, y))
    for y in range(N):
        for x in range(N):
            d = abs((x + 0.5) % 16 - 8) + abs((y + 0.5) % 16 - 8)
            if 7.4 < d < 8.6:
                p.dot(x, y, GOLD[2 if (x + y) % 3 else 3])
            elif d < 2.2:
                p.dot(x, y, GOLD[4 if d < 1.2 else 3])


def linen(p):
    w = Wave(p.r)
    fill(p, CREAM, lambda x, y: 2.6 + 0.5 * w(x, y) - (0.8 if x % 8 == 7 else 0) + (0.5 if x % 8 == 2 else 0), 0.1)


def heaped(ramps, r):
    """Round things piled on one another."""
    def draw(p):
        p.rect(0, 0, N, N, ramps[0][0])
        for _ in range(int(900 / (r * r))):
            x, y, ramp = p.r.randrange(N), p.r.randrange(N), p.r.choice(ramps)
            for dy in range(-int(r) - 1, int(r) + 2):
                for dx in range(-int(r) - 1, int(r) + 2):
                    d = math.hypot(dx, dy)
                    if d <= r:
                        k = 4 if math.hypot(dx + r * 0.4, dy + r * 0.4) < r * 0.33 else 0.6 if d > r - 0.8 else 2.6 - (dx + dy) * 0.5 / r
                        p.dot((x + dx) % N, (y + dy) % N, at(ramp, k))
    return draw


def glazed(p):
    w = Wave(p.r, most=3)
    fill(p, GLAZE, lambda x, y: 2.3 + 1.2 * w(x, y) + (1.2 if (x + y * 2) % 13 == 0 else 0), 0.2)


def icing(p):
    w = Wave(p.r, most=2)
    fill(p, ICING, lambda x, y: 2.8 + 0.7 * w(x, y) + (0.9 if y % 11 < 2 else 0), 0.1)
    for x, y in ((4, 6), (15, 6), (26, 6), (9, 17), (21, 17), (4, 28), (15, 28), (26, 28)):
        for dx, dy, k in ((0, 0, 4), (1, 0, 3), (0, 1, 3), (1, 1, 2)):
            p.dot(x + dx, y + dy, CHERRY[k - 1])


def tongue(p):
    """What the carpet is."""
    w = Wave(p.r, most=3)
    for y in range(N):
        for x in range(N):
            k = 2.2 + 0.9 * w(x, y) + (1.1 if (x * 5 + y * 3) % 17 == 0 else 0) - (1.2 if y in (15, 16) else 0)
            p.dot(x, y, at(TONGUE, k, 2), at(TONGUE, k * 0.35, 2))


def silver(p):
    w = Wave(p.r)
    fill(p, PLATE, lambda x, y: 2.5 + 0.9 * w(x, y), 0.1)


def wine(p):
    w = Wave(p.r, most=3)
    fill(p, VELVET, lambda x, y: 2.3 + 1.2 * w(x, y), 0.05, lit=True)


def framed(shapes):
    """A painting of one dish, in a gold frame."""
    def draw(p):
        p.rect(0, 0, N, N, (26, 16, 30))
        for i in range(3):
            for k in range(i, N - i):
                for x, y in ((k, i), (k, N - 1 - i), (i, k), (N - 1 - i, k)):
                    c = GOLD[[2, 4, 1][i]]
                    p.dot(x, y, c, tuple(v // 4 for v in c))
        for cx, cy, rx, ry, ramp in shapes:
            for y in range(4, N - 4):
                for x in range(4, N - 4):
                    dx, dy = (x + 0.5 - cx) / rx, (y + 0.5 - cy) / ry
                    d = dx * dx + dy * dy
                    if d <= 1:
                        k = 4 if (dx + 0.4) ** 2 + (dy + 0.4) ** 2 < 0.12 else 2.9 - (dx + dy) * 0.9
                        c = at(ramp, k)
                        p.dot(x, y, c, tuple(v // 3 for v in c))
    return draw


PLATED = (16, 25, 10.5, 2.4, GOLD)
BIRD = framed([PLATED, (15, 19, 8, 5.6, GLAZE), (23.5, 16, 2.4, 4.2, GLAZE), (24.5, 11.5, 1.8, 1.8, CREAM), (9, 22.6, 2, 2, MOSS), (21, 23, 2, 2, MOSS)])
FRUIT = framed([PLATED, *[(x, y, 3.2, 3.2, GRAPES) for x, y in ((9, 21), (14.5, 21), (20, 21), (12, 16), (17.5, 16), (14.5, 11))], (24, 20, 3, 3.4, MOSS), (17, 7.6, 3.2, 1.4, MOSS)])
CAKE = framed([PLATED, (16, 20.5, 9, 4, ICING), (16, 15.5, 6.6, 3.6, ICING), (16, 11, 4.2, 3.2, ICING), (16, 7, 1.9, 1.9, CHERRY)])
FEAST = [velvet, linen, heaped([GRAPES, GRAPES, MOSS, CHERRY], 3.4), glazed, icing, tongue, silver, wine]


def cloud(p):
    """Perfume from above: solid in the middle, and thinning out in dots."""
    w = Wave(p.r, most=3)
    order = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]
    for y in range(N):
        for x in range(N):
            far = math.hypot(x - 15.5, y - 15.5) / 15.5
            much = 1.25 - far * 1.35 + 0.35 * w(x, y)
            if far < 0.98 and much > (order[y % 4][x % 4] + 0.5) / 16:
                p.dot(x, y, at(PLATE, 2.6 + 1.2 * much))


PORTRAITS = [BIRD, FRUIT, CAKE, cloud]

CAP = [(44, 24, 54), (78, 44, 88), (118, 70, 128), (160, 104, 166), (208, 160, 206)]
BONE = [(74, 58, 58), (118, 98, 88), (164, 144, 124), (206, 190, 164), (240, 230, 206)]
ROT = [(20, 14, 18), (38, 28, 28), (60, 46, 38), (88, 70, 50), (122, 104, 74)]
SPROUT = [(28, 58, 34), (46, 94, 46), (78, 140, 62), (126, 190, 88), (190, 232, 138)]
ROOT = [(38, 22, 22), (66, 40, 32), (100, 64, 44), (138, 94, 60), (180, 134, 88)]
SAP = [(120, 50, 12), (196, 92, 16), (246, 148, 32), (255, 200, 84), (255, 238, 170)]
HUSK = [(40, 38, 40), (66, 62, 62), (94, 90, 86), (124, 120, 112), (160, 156, 146)]
PETAL = [(124, 74, 98), (176, 118, 138), (220, 170, 180), (244, 212, 212), (255, 244, 238)]
MURK = [(8, 6, 14), (18, 12, 28), (32, 20, 46), (52, 32, 70), (84, 54, 104)]
GLOW = [(14, 74, 92), (28, 138, 156), (72, 206, 210), (152, 244, 236), (226, 255, 250)]


def capskin(ramp, lit=False):
    """The top of a mushroom, with pale warts on it."""
    def draw(p):
        w = Wave(p.r, most=2)
        fill(p, ramp, lambda x, y: 1.9 + 0.8 * w(x, y), 0.1, lit=lit)
        for _ in range(9):
            x, y, r = p.r.randrange(N), p.r.randrange(N), p.r.choice([1.2, 1.8, 2.5])
            for dy in range(-3, 4):
                for dx in range(-3, 4):
                    if math.hypot(dx, dy) <= r:
                        c = ramp[4] if lit else at(BONE, 3.4 if dx + dy < 0 else 2.4)
                        p.dot((x + dx) % N, (y + dy) % N, c, c if lit else None)
    return draw


def gills(p):
    fill(p, BONE, lambda x, y: (0.8, 2.2, 3.2, 2.4)[x % 4], 0.25)


def grain(ramp, sap=None):
    """Fibers running up it. `sap` is what shines between them."""
    def draw(p):
        w = Wave(p.r, most=2)
        for y in range(N):
            for x in range(N):
                k = 2.1 + 0.9 * math.sin((x + 1.6 * w(x, y)) * 0.98) + 0.3 * w(y, x)
                if sap and k < 1.55:
                    c = at(sap, 1.6 + 2.2 * (1.55 - k))
                    p.glow(x, y, c)
                else:
                    p.dot(x, y, at(ramp, k))
    return draw


def rot(p):
    w = Wave(p.r, most=4)
    fill(p, ROT, lambda x, y: 1.7 + 1.5 * w(x, y), 0.35)
    for _ in range(26):
        p.dot(p.r.randrange(N), p.r.randrange(N), p.r.choice([BONE[2], SPROUT[1], CAP[2]]))


def sprout(p):
    """New green, with small leaves turned every way."""
    w = Wave(p.r, most=3)
    fill(p, SPROUT, lambda x, y: 1.4 + 0.9 * w(x, y), 0.3)
    for _ in range(34):
        x, y, d = p.r.randrange(N), p.r.randrange(N), p.r.choice([1, -1])
        for k, c in enumerate((3, 4, 3)):
            p.dot((x + k) % N, (y + d * k) % N, SPROUT[c])


def petal(p):
    w = Wave(p.r, most=2)
    fill(p, PETAL, lambda x, y: 2.8 + 0.9 * w(x, y) - (0.8 if (x + y) % 11 == 0 else 0), 0.15)


def shine(ramp):
    def draw(p):
        w = Wave(p.r, most=2)
        fill(p, ramp, lambda x, y: 2.8 + 1.0 * w(x, y), 0.1, lit=True)
    return draw


def murk(p):
    """Black fur, that no light gets to the bottom of."""
    w = Wave(p.r, most=4)
    fill(p, MURK, lambda x, y: 1.3 + 1.1 * w(x, y) + (0.9 if (x * 5 + y * 3) % 13 == 0 else 0), 0.4)


def blossom(p):
    """A flower from above."""
    for y in range(N):
        for x in range(N):
            dx, dy = x - 15.5, y - 15.5
            d, a = math.hypot(dx, dy), math.atan2(dy, dx)
            if d < 3.4:
                p.glow(x, y, SAP[3 if dx + dy < 0 else 2])
            elif d < 9 + 6 * abs(math.cos(a * 2.5)):
                p.dot(x, y, at(PETAL, 1.6 + d * 0.17 - (1.2 if abs(math.sin(a * 2.5)) > 0.93 else 0)))


GARDEN = [capskin(CAP), gills, grain(BONE), capskin(SPORE, True), rot, sprout, grain(ROOT), grain(ROOT, SAP),
          petal, shine(SPORE), shine(SAP), capskin(GLOW, True), murk, grain(HUSK), blossom]
MATERIALS = [iron, rusty, brass, wood, acid, dark, gold, vine]
YARD = [hot, glass("red", True), glass("blue", True), glass("amber", True), glass("green", True), glass("violet", True), spark, soot,
        glass("red", False), glass("blue", False), glass("amber", False), glass("green", False), glass("violet", False), steel, steam]
PICTURES = [rune, emblem, scuffs, leaves, arrow, ember, flesh(FLESH), flesh(PLUM), broth(CHERRY), broth(AZURE), broth(PLUM), splat, shade, gullet]


def main():
    px = [[None] * SIDE for _ in range(SIDE)]
    lit = [[None] * SIDE for _ in range(SIDE)]
    for (row, draws) in ((0, GARDEN), (1, FEAST), (2, PORTRAITS), (3, MATERIALS), (4, YARD), (6, PICTURES)):
        for i, draw in enumerate(draws):
            p = Pic(random.Random(7000 + row * 40 + i))
            draw(p)
            for y in range(N):
                for x in range(N):
                    down, along = (row + i // 8) * N + y, i % 8 * N + x
                    px[down][along], lit[down][along] = p.px[y][x], p.lit[y][x]
    save(OUT / "contraptions.png", px, 0)
    save(OUT / "contraptions_glow.png", lit, 255)


if __name__ == "__main__":
    main()

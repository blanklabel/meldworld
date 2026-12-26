#!/usr/bin/env python3
"""What the trees of Last City are made of: `tree_tiles.png`.

The order of `TILES` is the order of `trees::Tile`, which a test checks. How solid a leaf is
says when it goes as a tree fades: see `trees::live`.
"""
import math
import random

from make_town_tiles import MOSS, OUT, Pic, lerp, save

N, ACROSS, DOWN = 64, 4, 3

RED = [(58, 18, 30), (98, 28, 34), (148, 44, 36), (194, 72, 40), (228, 112, 52), (250, 164, 84)]
GOLD = [(96, 50, 28), (150, 88, 32), (200, 132, 40), (232, 174, 54), (248, 208, 84), (255, 236, 142)]
GREEN = [(22, 36, 34), (34, 56, 40), (52, 80, 46), (78, 108, 54), (112, 140, 66), (156, 176, 92)]
BARK = [(30, 22, 26), (46, 34, 34), (68, 50, 44), (92, 70, 56), (118, 94, 72)]
BIRCH = [(58, 52, 58), (116, 108, 108), (160, 152, 146), (194, 186, 174), (218, 210, 196)]

# A leaf hangs from its first row, and `+` is the vein that catches the light.
LEAVES = [
    ["..o..", ".o+o.", "oo+oo", ".o+o.", "..o.."],
    [".oo..", "oo+o.", ".o+oo", "..ooo", "...o."],
    ["..oo.", ".o+oo", "oo+o.", "ooo..", ".o..."],
    [".o.o.", "oo+oo", ".o+o.", "..o.."],
    [".oo.", "o++o", "oo+o", ".oo."],
]


def leaf(p, x, y, ramp, k):
    """One leaf, darker along its lower edge so that each stands off the next."""
    shape = p.r.choice(LEAVES)
    for j, row in enumerate(shape):
        for i, c in enumerate(row):
            if c == ".":
                continue
            under = j + 1 == len(shape) or i >= len(shape[j + 1]) or shape[j + 1][i] == "."
            tone = k + (1 if c == "+" else 0) - (1 if under else 0)
            p.dot(x + i, y + j, ramp[max(0, min(5, tone))])


def cluster(p, ramp):
    """A spray of leaves: dark behind and below, light in front and above."""
    mid = p.w / 2 - 2
    spots = []
    for _ in range(190):
        a, far = p.r.uniform(0, math.tau), math.sqrt(p.r.random())
        lump = 0.80 + 0.20 * math.sin(a * 3 + p.seed) + p.r.uniform(-0.06, 0.06)
        spots.append((math.cos(a) * far * lump, math.sin(a) * far * lump * 0.86, far))
    for deep in (True, False):
        for x, y, far in sorted(spots, key=lambda s: -s[1]):
            k = 1 if deep else round(2.6 - y * 1.7 + p.r.uniform(-0.7, 0.7))
            if not deep and p.r.random() < 0.22:
                continue
            leaf(p, round(mid + x * mid), round(mid + y * mid) + (2 if deep else 0), ramp, min(k, 5))


def mass(p, ramp):
    """Leaves with no gaps, for what is behind the sprays. It carries on on every side."""
    p.rect(0, 0, p.w, p.h, ramp[0])
    big = Pic(p.r, p.w * 3, p.h * 3)
    for _ in range(420):
        x, y, k = p.r.randrange(p.w), p.r.randrange(p.h), p.r.choice([0, 1, 1, 1, 2])
        state = p.r.getstate()
        for dx in (0, p.w):
            for dy in (0, p.h):
                p.r.setstate(state)
                leaf(big, x + dx, y + dy, ramp, k)
    for y in range(p.h):
        for x in range(p.w):
            c = big.px[y + p.h][x + p.w]
            if c:
                p.dot(x, y, c)


def bark(p):
    """Long plates with dark splits between them."""
    split = [p.r.uniform(-1, 1) for _ in range(8)]
    for y in range(p.h):
        for x in range(p.w):
            wave = 1.6 * math.sin(math.tau * y / 32 + split[x // 8] * 3) + math.sin(math.tau * y / 16 + x // 8)
            u = (x + round(wave)) % 8
            k = [0.2, 2.6, 3.4, 3.0, 2.6, 2.2, 1.6, 0.9][u] + p.r.uniform(-0.25, 0.25)
            if (y + 11 * (x // 8)) % 21 < 2 and u > 0:
                k -= 1.3
            k = max(0, min(3.9, k))
            p.dot(x, y, lerp(BARK[int(k)], BARK[int(k) + 1], k % 1))
    for _ in range(90):
        p.dot(p.r.randrange(p.w), p.r.randrange(p.h), MOSS[p.r.choice([0, 1, 1])])


def birch(p):
    """Pale, with short dark marks across it."""
    for y in range(p.h):
        for x in range(p.w):
            k = 2.9 + 0.5 * math.sin(math.tau * x / 32) + p.r.uniform(-0.3, 0.3)
            p.dot(x, y, lerp(BIRCH[int(k)], BIRCH[min(4, int(k) + 1)], k % 1))
    for _ in range(26):
        x, y, n = p.r.randrange(p.w), p.r.randrange(p.h), p.r.randrange(3, 11)
        for i in range(n):
            p.dot((x + i) % p.w, y, BIRCH[0])
            if 1 < i < n - 2 and n > 6:
                p.dot((x + i) % p.w, (y + 1) % p.h, BIRCH[1])


def litter(p, ramp):
    """Fallen leaves, thick in the middle and thin at the edge."""
    for _ in range(120):
        a, far = p.r.uniform(0, math.tau), p.r.random() ** 0.75
        x, y = 30 + math.cos(a) * far * 29, 30 + math.sin(a) * far * 29
        leaf(p, round(x), round(y), ramp, p.r.choice([1, 2, 2, 3, 4]))


def falling(p):
    """One leaf of each kind, for those on their way down."""
    for i, ramp in enumerate((RED, GOLD)):
        leaf(p, i * 32 + 2, 2, ramp, 3)


def solid(x, y):
    """Which leaves go first, in an even pattern."""
    order = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]][y % 4][x % 4]
    return 140 + round(order * 115 / 15)


TILES = [
    ("red", lambda p: cluster(p, RED)), ("gold", lambda p: cluster(p, GOLD)), ("green", lambda p: cluster(p, GREEN)),
    ("bark", bark),
    ("red_mass", lambda p: mass(p, RED)), ("gold_mass", lambda p: mass(p, GOLD)), ("green_mass", lambda p: mass(p, GREEN)),
    ("birch", birch),
    ("red_litter", lambda p: litter(p, RED)), ("gold_litter", lambda p: litter(p, GOLD)),
    ("falling", falling),
]


def main():
    face = [[None] * (ACROSS * N) for _ in range(DOWN * N)]
    for i, (_, draw) in enumerate(TILES):
        p = Pic(random.Random(2000 + i), N, N)
        p.seed = i
        draw(p)
        for y in range(N):
            for x in range(N):
                face[i // ACROSS * N + y][i % ACROSS * N + x] = p.px[y][x]
    save(OUT / "tree_tiles.png", face, 0, solid)


if __name__ == "__main__":
    main()

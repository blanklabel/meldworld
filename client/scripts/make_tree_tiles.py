#!/usr/bin/env python3
"""What the trees of Last City and the Shifting Lands are made of: `tree_tiles.png`.

The order of `TILES` is the order of `trees::Tile`, which a test checks. How solid a leaf is
says when it goes as a tree fades: see `trees::live` and `wild_trees::live`.
"""
import math
import random

from make_town_tiles import MOSS, OUT, Pic, lerp, save

N, ACROSS, DOWN = 64, 4, 8

RED = [(58, 18, 30), (98, 28, 34), (148, 44, 36), (194, 72, 40), (228, 112, 52), (250, 164, 84)]
GOLD = [(96, 50, 28), (150, 88, 32), (200, 132, 40), (232, 174, 54), (248, 208, 84), (255, 236, 142)]
ROSE = [(92, 30, 62), (144, 54, 90), (198, 90, 124), (232, 134, 160), (250, 180, 194), (255, 222, 224)]
GREEN = [(22, 36, 34), (34, 56, 40), (52, 80, 46), (78, 108, 54), (112, 140, 66), (156, 176, 92)]
BARK = [(30, 22, 26), (46, 34, 34), (68, 50, 44), (92, 70, 56), (118, 94, 72)]
OAK = [(18, 40, 36), (28, 66, 44), (44, 96, 50), (70, 130, 56), (110, 164, 66), (160, 198, 96)]
SPRING = [(40, 56, 34), (64, 88, 38), (98, 126, 44), (136, 162, 56), (174, 196, 80), (210, 224, 124)]
AMBER = [(84, 34, 22), (134, 58, 26), (184, 88, 32), (222, 124, 42), (246, 164, 66), (255, 206, 112)]
OLIVE = [(28, 32, 26), (46, 50, 32), (70, 72, 40), (98, 96, 50), (128, 122, 66), (160, 150, 92)]
PINE = [(14, 30, 34), (22, 46, 44), (32, 66, 54), (48, 90, 64), (74, 116, 74), (112, 146, 92)]
SNOW = [(52, 70, 104), (86, 112, 150), (134, 164, 198), (182, 206, 228), (220, 234, 244), (246, 251, 255)]
WILLOW = [(40, 52, 32), (62, 78, 36), (92, 108, 44), (126, 140, 56), (162, 170, 78), (198, 202, 116)]
HANGING = [(40, 54, 56), (64, 84, 82), (92, 114, 108), (124, 146, 134), (156, 174, 158), (186, 200, 182)]
GREY = [(34, 28, 34), (56, 48, 52), (86, 76, 74), (120, 108, 100), (154, 142, 130)]
CACTUS = [(20, 48, 40), (32, 76, 50), (50, 106, 58), (80, 140, 68), (124, 176, 90)]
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


def bark(p, ramp=BARK, moss=90):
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
            p.dot(x, y, lerp(ramp[int(k)], ramp[int(k) + 1], k % 1))
    for _ in range(moss):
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


def bough(p, ramp, top):
    """Needles hanging from the first row, in fronds that end in points, lighter on `top`."""
    fronds = [(32, 62, 17), (10, 52, 13), (54, 54, 13), (21, 58, 14), (43, 60, 14)]
    for n, (mid, long, wide) in enumerate(fronds):
        lean = p.r.uniform(-0.10, 0.10)
        for y in range(-10, long, 2):
            t = max(0, y) / long
            half = wide * (0.75 + 0.5 * t) * (1 - t ** 3)
            stem = mid + lean * y
            for side in (-1, 1):
                far = max(2, half * p.r.uniform(0.75, 1.1))
                for i in range(round(far)):
                    x, at = round(stem + side * i), y + round(i * 0.75)
                    if not 0 <= x < p.w or not 0 <= at < p.h:
                        continue
                    k = 1.2 + n * 0.35 + 1.7 * i / far + p.r.uniform(-0.4, 0.4)
                    over = i < far * 0.86 and t < 0.93 and (y // 2 + n) % 4 != 0
                    if over:
                        p.dot(x, at, top[max(1, min(5, round(k + 1.4 - t * 0.7)))])
                    else:
                        p.dot(x, at, ramp[max(0, min(5, round(k)))])
                        if at + 1 < p.h:
                            p.dot(x, at + 1, ramp[0])


def strands(p, ramp, many, bushy):
    """Thin things hanging down, each as long as it likes."""
    for n in range(many):
        x0, long = p.r.uniform(1, p.w - 3), p.r.uniform(0.55, 1.0) * p.h
        top = round(p.r.uniform(0, 0.2) * p.h) if bushy else 0
        wave, k0 = p.r.uniform(0, math.tau), 1 + 2.6 * n / many
        for y in range(top, round(long)):
            x = round(x0 + 1.5 * math.sin(wave + y / 11))
            t = y / long
            k = k0 + (0.7 if (y + n * 5) % 7 < 3 else -0.3) - 0.8 * t
            p.dot(min(p.w - 1, x), y, ramp[max(0, min(5, round(k)))])
            if bushy and y % 3 < 2 and t < 0.94:
                p.dot(max(0, x - 1 - (y // 3) % 2), y, ramp[max(0, min(5, round(k - 1)))])
                p.dot(min(p.w - 1, x + 1 + (y // 3 + 1) % 2), y, ramp[max(0, min(5, round(k + 1)))])
            elif t < 0.7:
                p.dot(min(p.w - 1, x + 1), y, ramp[max(0, min(5, round(k - 1)))])


def cactus(p):
    """Ribs from top to bottom, with a row of spines down each."""
    for y in range(p.h):
        for x in range(p.w):
            u = x % 8
            k = [0.3, 1.5, 2.4, 3.2, 3.3, 2.6, 1.7, 0.9][u] + p.r.uniform(-0.2, 0.2)
            p.dot(x, y, lerp(CACTUS[int(k)], CACTUS[min(4, int(k) + 1)], k % 1))
    for rib in range(p.w // 8):
        for y in range(rib * 3 % 8, p.h, 8):
            p.dot(rib * 8 + 3, y, (238, 230, 196))
            p.dot(rib * 8 + 4, y, (206, 196, 158))
            p.dot(rib * 8 + 2, y - 1 if y else p.h - 1, (222, 212, 176))


def bloom(p):
    """Two flowers, a pink and a yellow."""
    kinds = [((122, 32, 84), (196, 62, 122), (244, 132, 170)), ((168, 84, 28), (232, 152, 44), (255, 214, 110))]
    for i, ramp in enumerate(kinds):
        cx, cy = 16 + i * 32, 48
        for a in range(5):
            turn = math.pi * (0.12 + 0.76 * a / 4)
            for d in range(13):
                for w in range(-3, 4):
                    if abs(w) > 3.2 * math.sin(math.pi * (d + 2) / 15):
                        continue
                    x = cx + math.cos(turn) * d - math.sin(turn) * w
                    y = cy - math.sin(turn) * d - math.cos(turn) * w
                    p.dot(round(x), round(y), ramp[2 if d > 8 or w == 0 else 1 if d > 3 else 0])
        p.rect(cx - 2, cy - 5, cx + 2, cy - 2, (255, 240, 170))


BARE = {"bark", "birch", "dead", "cactus"}


def solid(x, y):
    """Which leaves go first, in an even pattern. The dark middles go before the last of the
    leaves, or whoever is behind them stays hidden. Wood stays."""
    i = y // N * ACROSS + x // N
    name = TILES[i][0] if i < len(TILES) else ""
    if name in BARE:
        return 255
    order = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]][y % 4][x % 4]
    return 140 + round(order * (100 if name.endswith("_mass") else 115) / 15)


TILES = [
    ("red", lambda p: cluster(p, RED)), ("gold", lambda p: cluster(p, GOLD)), ("green", lambda p: cluster(p, GREEN)),
    ("bark", bark),
    ("red_mass", lambda p: mass(p, RED)), ("gold_mass", lambda p: mass(p, GOLD)), ("green_mass", lambda p: mass(p, GREEN)),
    ("birch", birch),
    ("red_litter", lambda p: litter(p, RED)), ("gold_litter", lambda p: litter(p, GOLD)),
    ("falling", falling),
    ("oak", lambda p: cluster(p, OAK)), ("oak_mass", lambda p: mass(p, OAK)),
    ("spring", lambda p: cluster(p, SPRING)), ("spring_mass", lambda p: mass(p, SPRING)),
    ("amber", lambda p: cluster(p, AMBER)), ("amber_mass", lambda p: mass(p, AMBER)),
    ("olive", lambda p: cluster(p, OLIVE)), ("olive_mass", lambda p: mass(p, OLIVE)),
    ("needles", lambda p: bough(p, PINE, [PINE[i] for i in (1, 1, 2, 3, 4, 5)])), ("needle_mass", lambda p: mass(p, PINE)),
    ("snowy", lambda p: bough(p, PINE, SNOW)), ("snow_mass", lambda p: mass(p, SNOW)),
    ("willow", lambda p: strands(p, WILLOW, 26, True)), ("moss", lambda p: strands(p, HANGING, 20, False)),
    ("dead", lambda p: bark(p, GREY, 0)),
    ("cactus", cactus), ("bloom", bloom),
    ("rose", lambda p: cluster(p, ROSE)), ("rose_mass", lambda p: mass(p, ROSE)),
    ("willow_leaf", lambda p: cluster(p, WILLOW)),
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

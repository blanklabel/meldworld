#!/usr/bin/env python3
"""What the props are cut from: `props.png`, and `props_glow.png` for what is lit.

Eight tiles across, in the order of `MATERIALS` and then `PICTURES`, which start on row 5 and have
nothing behind them. `props.rs` names them in the same order, and a test there holds the two together.
"""
import math
import random

from make_delve_tiles import ALGA, ARC, BARK, BASALT, BONE, CORAL, GOLD, ICE, LAPIS, LAVA, MUD, RESIN, RUST, SANDSTONE, SNOW, Wave, at, cracks, fill
from make_town_tiles import BLOOD, BRASS, IRON, MOSS, N, OUT, PALE, SLATE, SOIL, SPORE, TEAL, VERD, WOOD, Pic, save

SIDE = 8 * N
HEART = [(46, 20, 26), (78, 34, 38), (112, 52, 50), (144, 74, 62), (176, 104, 80)]
ORE = [(64, 20, 20), (110, 36, 28), (156, 58, 38), (194, 88, 54), (226, 132, 88)]
SALT = [(120, 118, 134), (164, 160, 172), (202, 198, 204), (230, 228, 230), (252, 250, 246)]
ROSY = [(110, 62, 66), (152, 92, 92), (190, 126, 120), (216, 160, 148), (244, 204, 186)]
PULP = [(110, 72, 40), (156, 110, 60), (196, 150, 88), (222, 182, 118), (240, 212, 154)]
HIDE = [(40, 24, 20), (66, 40, 30), (94, 60, 42), (124, 84, 58), (152, 110, 78)]


def rough(ramp, k=2.1, much=1.1, grain=0.35):
    def draw(p):
        w = Wave(p.r)
        fill(p, ramp, lambda x, y: k + much * w(x, y), grain)
    return draw


def cut(ramp, k=2.2, much=0.8, veins=None):
    """Rock: broad flat faces with a light edge above each crack."""
    def draw(p):
        w = Wave(p.r, most=3)
        fill(p, ramp, lambda x, y: k + much * w(x, y), 0.2)
        cracks(p, ramp[0], 5, 11)
        if veins:
            cracks(p, veins, 3, 13)
    return draw


def layers(ramp, step, k=2.3):
    """Laid down a bed at a time, each lit along its top and dark below."""
    def draw(p):
        w = Wave(p.r, most=2)
        edge = [p.r.uniform(-0.5, 0.5) for _ in range(N)]
        fill(p, ramp, lambda x, y: k + 0.5 * w(x, y) + edge[y // step] + (1.0 if y % step == 0 else -1.5 if y % step == step - 1 else 0), 0.2)
    return draw


def bark(ramp, furrow=5):
    def draw(p):
        w = Wave(p.r, most=2)
        def k(x, y):
            u = (x + 1.6 * math.sin(y * 0.4 + x // furrow * 2.1)) % furrow
            return 2.5 + 0.7 * w(x, y) - (1.9 if u < 1 else 0) + (0.6 if 1 <= u < 2 else 0)
        fill(p, ramp, k, 0.3)
    return draw


def rings(p):
    """The end of a cut log, bark and all, out to the edge of the tile."""
    w = Wave(p.r, most=2)
    for y in range(N):
        for x in range(N):
            d = math.hypot(x - 15.5, y - 15.5) + 0.7 * w(x, y)
            p.dot(x, y, BARK[1 if d < 15.2 else 0] if d > 13.6 else at(PULP, 3.2 - (1.3 if int(d) % 3 == 0 else 0)))


def crystal(ramp, shine=0.0):
    """Long facets, each one light down one side."""
    def draw(p):
        wide = [p.r.randrange(4, 9) for _ in range(8)]
        def k(x, y):
            left = 0
            for i, n in enumerate(wide):
                if x < left + n:
                    return 1.5 + (i * 7 % 3) * 0.8 + (1.4 if x == left else 0) + 0.5 * math.sin(y * 0.2 + i)
                left += n
            return 2
        fill(p, ramp, k, 0.15)
        if shine:
            for y in range(N):
                for x in range(N):
                    if p.px[y][x]:
                        p.lit[y][x] = tuple(int(c * shine) for c in p.px[y][x])
    return draw


def lit(ramp, k=2.4, much=1.4):
    def draw(p):
        w = Wave(p.r, most=3)
        fill(p, ramp, lambda x, y: k + much * w(x, y), 0.12, lit=True)
    return draw


def veined(ramp, hot, n=5):
    """Dark rock with something burning, or growing, in its cracks."""
    def draw(p):
        cut(ramp)(p)
        for _ in range(n):
            x, y, a = p.r.randrange(N), p.r.randrange(N), p.r.uniform(0, math.tau)
            for _ in range(15):
                p.glow(x % N, y % N, hot[3])
                p.glow((x + 1) % N, y % N, hot[1])
                a += p.r.uniform(-0.7, 0.7)
                x, y = x + math.cos(a), y + math.sin(a)
    return draw


def plate(ramp, rivets=None):
    def draw(p):
        w = Wave(p.r)
        def k(x, y):
            rim = 1.1 if min(x, y) == 0 else -1.4 if max(x, y) == N - 1 else 0
            return 2.2 + 0.9 * w(x, y) + rim
        fill(p, ramp, k, 0.3)
        for x in (4, 27) if rivets else ():
            for y in (4, 27):
                p.dot(x, y, rivets[4])
                p.dot(x, y + 1, rivets[0])
    return draw


def planks(ramp, wide=8):
    def draw(p):
        w = Wave(p.r, most=2)
        fill(p, ramp, lambda x, y: 0.4 if y % wide == wide - 1 else 2.3 + (y // wide * 5 % 3 - 1) * 0.4 + 0.8 * w(x // 5, y) + (0.8 if y % wide == 0 else 0), 0.2)
    return draw


def metal(ramp):
    """Beaten metal, bright along the middle."""
    def draw(p):
        w = Wave(p.r)
        fill(p, ramp, lambda x, y: 2.6 + 0.7 * w(x, y) + 0.7 * math.cos((y - 12) * 0.2), 0.15)
    return draw


def coins(p):
    p.rect(0, 0, N, N, GOLD[1])
    for _ in range(90):
        x, y = p.r.randrange(N), p.r.randrange(N)
        for dy in range(-2, 3):
            for dx in range(-3, 4):
                d = (dx / 3.2) ** 2 + (dy / 2.2) ** 2
                if d <= 1:
                    p.dot((x + dx) % N, (y + dy) % N, GOLD[4 if dy < 0 and d > 0.4 else 0 if dy > 0 and d > 0.6 else 3])


def enamel(ramp):
    """Lacquer, with a fine gold line and a stud in each quarter."""
    def draw(p):
        w = Wave(p.r)
        fill(p, ramp, lambda x, y: 2.1 + 0.6 * w(x, y), 0.15)
        for i in range(N):
            for q in (2, N - 3):
                p.dot(i, q, GOLD[3])
                p.dot(q, i, GOLD[2])
        for x in (9, 22):
            for y in (9, 22):
                for dx, dy, c in ((0, 0, 4), (1, 0, 3), (0, 1, 2), (1, 1, 1)):
                    p.dot(x + dx, y + dy, GOLD[c])
    return draw


def runes(p):
    """Standing stone, with a line of cut letters that shine."""
    cut(SLATE, 2.4)(p)
    x0 = 12
    for y0 in (3, 13, 23):
        bits = [(p.r.randrange(4), p.r.randrange(4)) for _ in range(3)]
        for dy in range(7):
            p.glow(x0 + 3, y0 + dy, TEAL[3])
        for a, b in bits:
            for i in range(4):
                p.glow(x0 + 3 + i, y0 + a + (i if b % 2 else -i) % 7, TEAL[4 if i < 2 else 2])
        for i in range(3):
            p.glow(x0 + 2 - i, y0 + 2 + i, TEAL[2])


def leather(p):
    w = Wave(p.r)
    fill(p, HIDE, lambda x, y: 2.2 + 0.7 * w(x, y) + (1.0 if y % 6 == 1 else -1.4 if y % 6 == 4 else 0), 0.2)


def dark(p):
    p.rect(0, 0, N, N, (12, 10, 14))
    cracks(p, (24, 20, 26), 4, 10)



def blade(p, x, y, a, long, wide, ramp, k=2.2):
    for i in range(int(long * 2)):
        t = i / (long * 2)
        r = wide * math.sin(min(1, t * 1.25 + 0.12) * math.pi) ** 0.7
        cx, cy = x + math.cos(a) * i / 2, y - math.sin(a) * i / 2
        for j in range(int(-r * 2), int(r * 2) + 1):
            q = j / 2
            p.dot(cx - math.sin(a) * q, cy - math.cos(a) * q, at(ramp, k + (1.0 if q < 0 else -0.5) + (0.7 if abs(q) < 0.4 else 0) + t * 0.6))


def bloom(ramp, heart, petals=5, r=11):
    def draw(p):
        for i in range(petals):
            blade(p, 15.5, 15.5, i / petals * math.tau + 0.3, r, 3.9, ramp, 2.0)
        for y in range(11, 21):
            for x in range(11, 21):
                d = math.hypot(x - 15.5, y - 15.5)
                if d < 3.2:
                    p.glow(x, y, heart[4 if d < 1.6 else 2])
    return draw


def herb(ramp, n=9, wide=2.2):
    """A tuft standing on the bottom edge."""
    def draw(p):
        for i in range(n):
            a = math.pi * (0.16 + 0.68 * (i + 0.5) / n)
            blade(p, 15.5 + 3 * math.cos(a), 31, a + p.r.uniform(-0.1, 0.1), p.r.uniform(17, 27), wide, ramp, 1.6 + i % 3 * 0.5)
    return draw


def frond(ramp):
    """Lichen: stubby arms that fork."""
    def draw(p):
        def arm(x, y, a, long, k):
            for i in range(int(long)):
                for q in (-1, 0, 1):
                    p.dot(x + math.cos(a) * i - math.sin(a) * q, y - math.sin(a) * i - math.cos(a) * q, at(ramp, k + (0.9 if q < 0 else -0.6 if q > 0 else 0) + i * 0.06))
            if long > 5:
                for d in (-0.5, 0.45):
                    arm(x + math.cos(a) * long, y - math.sin(a) * long, a + d, long * 0.62, k + 0.5)
        for i in range(5):
            arm(15.5 + (i - 2) * 2.4, 31, math.pi / 2 - (i - 2) * 0.33, 11, 1.4)
    return draw


def rose(p):
    for y in range(N):
        for x in range(N):
            dx, dy = x - 15.5, y - 15.5
            d, a = math.hypot(dx, dy), math.atan2(dy, dx)
            if d < 13 + 1.5 * math.sin(a * 5):
                swirl = (d * 0.62 + a / math.tau * 3) % 3 / 3
                p.dot(x, y, at(CORAL if swirl > 0.8 and d > 3 else BLOOD, 1.0 + 2.6 * swirl + (0.7 if dy < 0 else 0) - (1.2 if d > 11.6 else 0)))


def leafage(ramp, n=26):
    def draw(p):
        for _ in range(n):
            x, y = p.r.uniform(5, 27), p.r.uniform(5, 27)
            if math.hypot(x - 16, y - 16) < 13:
                blade(p, x, y, p.r.uniform(0, math.tau), 6, 2.2, ramp, p.r.choice([0.9, 1.6, 2.2]))
    return draw


def litter(ramp):
    def draw(p):
        for _ in range(48):
            a, d = p.r.uniform(0, math.tau), 14 * math.sqrt(p.r.random())
            x, y, k = 15.5 + math.cos(a) * d, 15.5 + math.sin(a) * d, p.r.choice([1, 2, 2, 3])
            for dx, dy, up in ((0, 0, 1), (1, 0, 0), (0, 1, 0), (1, 1, -1)):
                p.dot(x + dx, y + dy, ramp[max(0, min(4, k + up))])
    return draw


def lock(p):
    """A round plate with a keyhole."""
    for y in range(N):
        for x in range(N):
            d = math.hypot(x - 15.5, y - 15.5)
            if d < 13:
                p.dot(x, y, GOLD[0] if d > 11.8 else at(GOLD, 3.0 - (y - 15) * 0.09 + (0.8 if 9 < d < 10.4 else 0)))
    for y in range(9, 25):
        half = 3.2 if y < 15 else 1.6 + (y - 15) * 0.16
        for x in range(N):
            if abs(x - 15.5) < half:
                p.dot(x, y, (18, 12, 14))


def curl(p):
    """Two leaves on the tip of a shoot."""
    blade(p, 15.5, 27, 0.55, 15, 4.2, SPORE, 2.2)
    blade(p, 15.5, 27, math.pi - 0.45, 15, 4.2, SPORE, 1.7)
    for y in range(22, 32):
        p.dot(15, y, SPORE[3])
        p.dot(16, y, SPORE[1])


MATERIALS = [
    ("BASALT", layers(BASALT, 8)), ("GRANITE", cut(SLATE, 2.6, veins=SLATE[4])), ("SANDSTONE", layers(SANDSTONE, 6, 2.7)), ("SHALE", layers(HIDE, 4, 1.9)),
    ("RIME", cut(ICE, 3.2, veins=SNOW[4])), ("BARK", bark(BARK)), ("RINGS", rings), ("BOGWOOD", bark(MUD, 6)),
    ("HEARTWOOD", bark(HEART)), ("REDSTONE", cut(ORE)), ("CINDER", veined(BASALT, LAVA)), ("PEATIRON", cut(IRON, 2.0, 1.2, veins=IRON[4])),
    ("SALT", crystal(SALT)), ("BLUE", crystal(LAPIS, 0.35)), ("COOLANT", crystal(ICE, 0.4)), ("RESIN", lit(RESIN)),
    ("RUST", plate(RUST, IRON)), ("VERDIGRIS", plate(VERD, BRASS)), ("BRASS", metal(BRASS)), ("SOIL", rough(SOIL, 1.6)),
    ("GILT", rough(ROSY, 2.5, 1.0, 0.9)), ("THORN", bark([(14, 11, 16), (26, 20, 28), (40, 32, 42), (60, 48, 60), (86, 70, 84)])), ("BONE", veined(BONE, SPORE, 6)), ("EMBER", lit(LAVA)),
    ("PLANKS", planks(WOOD)), ("IRON", metal(IRON)), ("AZURE", enamel(LAPIS)), ("SCARLET", enamel(BLOOD)),
    ("GOLD", metal(GOLD)), ("COINS", coins), ("GLASS", lit(TEAL, 2.0, 0.9)), ("BELLOWS", leather),
    ("POST", bark(WOOD, 7)), ("RUNES", runes), ("RUBY", crystal(CORAL, 0.4)), ("DARK", dark),
    ("PULP", planks(PULP, 5)), ("ASH", rough([(28, 24, 26), (46, 40, 42), (68, 60, 60), (92, 84, 82), (120, 110, 106)], 1.7)), ("STONE", cut(PALE, 2.0)), ("SHOOT", rough(SPORE, 2.9, 0.7, 0.2)),
]
PICTURES = [
    ("BLOOM", bloom(LAPIS, RESIN)), ("HERB", herb(MOSS)), ("FROND", frond(SNOW)), ("ROSE", rose), ("LEAVES", leafage(MOSS)), ("PETALS", litter(BLOOD)), ("LOCK", lock),
    ("CURL", curl), ("CHIPS", litter(PULP)), ("TWIGS", herb(BARK, 5, 0.6)), ("GRIT", litter(SOIL)), ("REEDS", herb(ALGA, 7, 1.0)), ("SPLINTERS", litter(ICE)),
]


def main():
    px = [[None] * SIDE for _ in range(SIDE)]
    glow = [[None] * SIDE for _ in range(SIDE)]
    for first, tiles in ((0, MATERIALS), (5, PICTURES)):
        for i, (_, draw) in enumerate(tiles):
            row, col = first + i // 8, i % 8
            p = Pic(random.Random(9100 + first * 100 + i))
            draw(p)
            for y in range(N):
                for x in range(N):
                    px[row * N + y][col * N + x] = p.px[y][x]
                    glow[row * N + y][col * N + x] = p.lit[y][x]
    save(OUT / "props.png", px, 0)
    save(OUT / "props_glow.png", glow, 255)


if __name__ == "__main__":
    main()

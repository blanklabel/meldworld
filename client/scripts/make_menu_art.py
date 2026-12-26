#!/usr/bin/env python3
"""Draw the menus' frames and one picture per item, in the town's grain.

    python3 client/scripts/make_menu_art.py

Writes `assets/ui/<skin>.png` (nine-slice frames, `glass::Skin`), `assets/ui/items.png` (a sheet of
24-pixel pictures) and `assets/ui/items.txt` (whose picture each cell is, in order). A style a
player can earn (`meld_proto::styles`) has its own frames in `assets/ui/<style>/`, and every style
has `sample.png`: its wheel and its rings, small, for the menu's Look page.
"""
import math
import pathlib
import random
import struct
import zlib

OUT = pathlib.Path(__file__).resolve().parents[1] / "crates/meld-client/assets/ui"
N, ACROSS = 24, 12


def save(path, rows):
    raw = bytearray()
    for row in rows:
        raw.append(0)
        for c in row:
            raw += bytes([*c, 255][:4]) if c else b"\0\0\0\0"
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))
    head = struct.pack(">IIBBBBB", len(rows[0]), len(rows), 8, 6, 0, 0, 0)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b""))


def mix(a, b, t):
    return tuple(max(0, min(255, round(x + (y - x) * t))) for x, y in zip(a, b))


def ramp(c):
    """Five tones: shadows lean violet and lights lean yellow, like the sprites."""
    return [mix(c, (24, 12, 34), 0.72), mix(c, (34, 18, 44), 0.42), c, mix(c, (255, 236, 190), 0.34), mix(c, (255, 250, 228), 0.70)]


# ------------------------------------------------------------------ frames --
INK = (20, 13, 18)
WOOD = [(48, 31, 28), (74, 49, 37), (100, 68, 46), (128, 90, 58), (158, 116, 74)]
BRASS = [(74, 48, 28), (124, 84, 40), (176, 128, 60), (222, 176, 96), (252, 226, 158)]
DARK = (37, 27, 33)


def blank(w, h, c=None):
    return [[c] * w for _ in range(h)]


def ring(px, i, tl, br):
    w, h = len(px[0]), len(px)
    for x in range(i, w - i):
        px[i][x], px[h - 1 - i][x] = tl, br
    for y in range(i + 1, h - 1 - i):
        px[y][i], px[y][w - 1 - i] = tl, br


def frame():
    r = random.Random(4)
    w = 48
    px = blank(w, w, DARK)
    for y in range(w):
        for x in range(w):
            seam = (y - 12) % 12
            v = 0.0 if seam else -0.35
            v += 0.10 if seam == 1 else 0.0
            v += r.choice([0, 0, 0, 0.05, -0.06])
            px[y][x] = mix(DARK, (0, 0, 0) if v < 0 else (150, 110, 100), abs(v))
    for i, (tl, br) in enumerate([(INK, INK), (WOOD[4], WOOD[1]), (WOOD[3], WOOD[2]), (WOOD[2], WOOD[2]), (WOOD[2], WOOD[3]), (WOOD[1], WOOD[1]), (INK, INK), ((26, 18, 24), (52, 38, 44))]):
        ring(px, i, tl, br)
    for k in range(80):
        side, a, d = r.randrange(4), r.randrange(12, w - 12), r.choice([2, 3, 4])
        x, y = [(a, d), (a, w - 1 - d), (d, a), (w - 1 - d, a)][side]
        px[y][x] = WOOD[r.choice([1, 1, 3])]
    for cx, cy in [(0, 0), (1, 0), (0, 1), (1, 1)]:
        for y in range(11):
            for x in range(11):
                if x + y > 14 or (x > 6 and y > 6):
                    continue
                X, Y = (w - 1 - x if cx else x), (w - 1 - y if cy else y)
                edge = x == 0 or y == 0 or x + y == 14 or (x == 6 and y >= 7) or (y == 6 and x >= 7) or x == 10 or y == 10
                lit = BRASS[3] if (x == 1 or y == 1) and not (cx or cy) else BRASS[2]
                if cx and cy:
                    lit = BRASS[1]
                px[Y][X] = INK if edge else lit
        X, Y = (w - 1 - 4 if cx else 3), (w - 1 - 4 if cy else 3)
        px[Y][X], px[Y][X + 1], px[Y + 1][X], px[Y + 1][X + 1] = BRASS[4], BRASS[3], BRASS[3], BRASS[0]
    return px


def boxed(w, fill, rings, noise=0.0, seed=1, cut=1):
    r = random.Random(seed)
    px = blank(w, w, fill)
    if noise:
        for y in range(w):
            for x in range(w):
                px[y][x] = mix(fill, r.choice([(0, 0, 0), (255, 236, 200)]), r.random() * noise)
    for i, (tl, br) in enumerate(rings):
        ring(px, i, tl, br)
    for i in range(cut):
        for j in range(cut - i):
            for y, x in [(i, j), (i, w - 1 - j), (w - 1 - i, j), (w - 1 - i, w - 1 - j)]:
                px[y][x] = None
    return px


def paper():
    r = random.Random(9)
    w, base = 40, (224, 203, 160)
    px = blank(w, w, base)
    for y in range(w):
        for x in range(w):
            px[y][x] = mix(base, r.choice([(150, 112, 70), (250, 238, 206)]), r.choice([0, 0, 0, 0.05, 0.09]))
    for i, k in enumerate([0.62, 0.30, 0.16, 0.08]):
        c = mix(base, (120, 78, 44), k)
        ring(px, i, c, mix(c, (90, 54, 34), 0.18))
    for a in range(10, w - 10):
        for y, x in [(0, a), (w - 1, a), (a, 0), (a, w - 1)]:
            if r.random() < 0.16:
                px[y][x] = None
    for i in range(3):
        for j in range(3 - i):
            for y, x in [(i, j), (i, w - 1 - j), (w - 1 - i, j), (w - 1 - i, w - 1 - j)]:
                px[y][x] = None
    return px


SKINS = {
    "frame": frame,
    "plate": lambda: boxed(12, (28, 20, 26), [((14, 9, 13), (62, 45, 46)), ((21, 14, 19), (34, 25, 31))], 0.04, 2),
    "button": lambda: boxed(14, WOOD[1], [(INK, INK), (WOOD[3], WOOD[0]), (WOOD[2], WOOD[1])], 0.05, 3),
    "button_on": lambda: boxed(14, (122, 78, 38), [(BRASS[4], BRASS[3]), (INK, INK), (BRASS[2], (92, 56, 30))], 0.05, 3),
    "slot": lambda: boxed(14, (24, 17, 23), [(INK, INK), (WOOD[3], WOOD[2]), (WOOD[1], WOOD[1]), ((10, 6, 10), (42, 31, 37))], 0.05, 5),
    "slot_on": lambda: boxed(14, (92, 58, 36), [(BRASS[4], BRASS[4]), (BRASS[3], BRASS[2]), (INK, INK), ((66, 40, 28), (134, 88, 48))], 0.05, 5),
    "paper": paper,
    "tag": lambda: boxed(8, (238, 214, 156), [((96, 62, 36), (96, 62, 36)), ((252, 238, 196), (206, 172, 114))]),
    "sign": lambda: boxed(20, WOOD[1], [(INK, INK), (BRASS[3], BRASS[1]), (INK, INK), (WOOD[3], WOOD[0]), (WOOD[2], WOOD[1])], 0.06, 7, 2),
}


STONE = [(17, 34, 44), (28, 54, 65), (43, 80, 90), (66, 112, 118), (108, 156, 154)]
GREEN = [(16, 58, 58), (32, 98, 90), (62, 148, 128), (120, 202, 170), (208, 246, 220)]
DEEP = (17, 30, 42)


def drowned_frame():
    r = random.Random(11)
    w = 48
    px = blank(w, w, DEEP)
    # Blocks ten rows high and twenty long, each course half a block along from the last. The
    # middle twenty pixels are what repeats.
    for y in range(w):
        course, down = (y - 14) // 10, (y - 14) % 10
        for x in range(w):
            along = (x - 14 + 10 * (course % 2)) % 20
            tone = 0.10 * (((course % 2) * 7 + (x - 14 + 10 * (course % 2)) // 20) % 2)
            v = -0.42 if down == 0 or along == 0 else 0.13 if down == 1 or along == 1 else tone * 0.5
            v += r.choice([0, 0, 0, 0.05, -0.07])
            px[y][x] = mix(DEEP, (0, 4, 10) if v < 0 else (96, 158, 160), abs(v))
    rims = [(INK, INK), (STONE[4], STONE[1]), (STONE[0], STONE[0]), (STONE[0], STONE[0]), (STONE[0], STONE[0]), (STONE[0], STONE[0]), (STONE[0], STONE[0]), (STONE[0], STONE[0]), (STONE[2], STONE[1]), (INK, INK), ((12, 22, 32), (34, 60, 70))]
    for i, (tl, br) in enumerate(rims):
        ring(px, i, tl, br)
    wave = ["..ggg.....", ".g...g....", "g..g.g....", "g..ggg...g", "gg......gg", "dggggggggd"]
    for a in range(10, w - 10):
        for d, row in enumerate(wave):
            c = {"g": GREEN[3], "d": GREEN[2]}.get(row[(a - 14) % 10])
            if c:
                low = mix(c, GREEN[1], 0.45)
                px[2 + d][a], px[w - 3 - d][a], px[a][2 + d], px[a][w - 3 - d] = c, low, c, low
    for cx in (0, 1):
        for cy in (0, 1):
            for y in range(13):
                for x in range(13):
                    d, a = math.hypot(x + 1, y + 1), math.degrees(math.atan2(y + 1, x + 1))
                    if d > 13.2:
                        continue
                    X, Y = (w - 1 - x if cx else x), (w - 1 - y if cy else y)
                    rib = (a / 15.0) % 1.0
                    if d > 12.2 or x == 0 or y == 0:
                        c = INK
                    elif d > 11.0:
                        c = GREEN[4] if not (cx or cy) else GREEN[3]
                    elif d < 4.4:
                        c = GREEN[3] if d < 3.2 else GREEN[1]
                    else:
                        c = GREEN[1] if rib < 0.34 else GREEN[3] if rib < 0.7 else GREEN[2]
                    if cx and cy and c not in (INK,):
                        c = mix(c, GREEN[0], 0.30)
                    px[Y][X] = c
    return px


def drowned_paper():
    r = random.Random(12)
    w, base = 40, (198, 218, 200)
    px = blank(w, w, base)
    for y in range(w):
        for x in range(w):
            px[y][x] = mix(base, r.choice([(112, 150, 138), (238, 248, 232)]), r.choice([0, 0, 0, 0.05, 0.09]))
    for i, k in enumerate([0.66, 0.36, 0.22, 0.12, 0.06]):
        c = mix(base, (44, 104, 104), k)
        ring(px, i, c, mix(c, (24, 66, 74), 0.18))
    for i in range(3):
        for j in range(3 - i):
            for y, x in [(i, j), (i, w - 1 - j), (w - 1 - i, j), (w - 1 - i, w - 1 - j)]:
                px[y][x] = None
    return px


STYLES = {
    "drowned_temple": {
        "frame": drowned_frame,
        "plate": lambda: boxed(12, (14, 26, 36), [((7, 14, 22), (40, 68, 76)), ((11, 21, 30), (22, 38, 48))], 0.04, 2),
        "button": lambda: boxed(14, STONE[1], [(INK, INK), (STONE[3], STONE[0]), (STONE[2], STONE[1])], 0.05, 3),
        "button_on": lambda: boxed(14, (28, 104, 102), [(GREEN[4], GREEN[3]), (INK, INK), (GREEN[2], (16, 66, 70))], 0.05, 3),
        "slot": lambda: boxed(14, (12, 23, 32), [(INK, INK), (STONE[3], STONE[2]), (STONE[1], STONE[1]), ((5, 10, 16), (28, 48, 56))], 0.05, 5),
        "slot_on": lambda: boxed(14, (24, 78, 82), [(GREEN[4], GREEN[4]), (GREEN[3], GREEN[2]), (INK, INK), ((14, 52, 58), (48, 118, 114))], 0.05, 5),
        "paper": drowned_paper,
        "tag": lambda: boxed(8, (196, 226, 206), [((36, 82, 82), (36, 82, 82)), ((230, 248, 234), (146, 188, 172))]),
        "sign": lambda: boxed(20, STONE[1], [(INK, INK), (GREEN[3], GREEN[1]), (INK, INK), (STONE[3], STONE[0]), (STONE[2], STONE[1])], 0.06, 7, 2),
    },
}


def sample(board, trim, lit, vessel, scaled):
    """A style's wheel and its ring, as its shaders draw them, from straight above."""
    r = random.Random(3)
    out = blank(80, 40)
    hues = {2: (150, 52, 48)}
    for y in range(40):
        for x in range(40):
            u, v = x - 19.5, y - 19.5
            d, turn = math.hypot(u, v), (math.atan2(u, v) / math.tau + 1 + 1 / 12) % 1 * 6
            slot, edge = int(turn), min(turn % 1, 1 - turn % 1) / 6 * math.tau * d
            if 10 <= d < 19.5 and slot != 3 and edge > 0.7:
                near = min(d - 10, 19.5 - d, edge - 0.7)
                face = hues.get(slot, board[1] if int(d) % 4 else board[0])
                out[y][x] = INK if near < 1 else (lit if slot in hues else trim) if near < 2 else mix(face, (0, 0, 0), r.random() * 0.16)
            if 11 <= d < 18.5:
                near, away = min(d - 11, 18.5 - d), abs(math.atan2(u, v)) / math.pi
                pool = (52, 196, 96) if away < 0.66 else (28, 30, 44)
                if scaled and near >= 2 and (int(d) + int(math.atan2(u, v) * 14 / 3 + 40)) % 2:
                    pool = mix(pool, (0, 0, 0), 0.22)
                light = 0.26 if u + v < -8 else 0
                out[y][40 + x] = INK if near < 1 else mix(vessel, (255, 255, 255), light) if near < 2 else mix(pool, (255, 255, 255), light)
    return out


SAMPLES = {
    "timber": lambda: sample((WOOD[0], WOOD[1]), BRASS[2], BRASS[4], (104, 100, 116), False),
    "drowned_temple": lambda: sample((STONE[0], STONE[1]), GREEN[2], GREEN[4], GREEN[2], True),
}


# ------------------------------------------------------------------- items --
class Pic:
    def __init__(self):
        self.px = blank(N, N)

    def dot(self, x, y, c):
        x, y = int(math.floor(x)), int(math.floor(y))
        if 0 <= x < N and 0 <= y < N:
            self.px[y][x] = c

    def poly(self, pts, c, hard=0.0):
        """A filled outline, lit from the top left."""
        t = ramp(c) if isinstance(c, tuple) else c
        xs, ys = [p[0] for p in pts], [p[1] for p in pts]
        x0, x1, y0, y1 = min(xs), max(xs), min(ys), max(ys)
        for y in range(N):
            for x in range(N):
                a, b, inside = x + 0.5, y + 0.5, False
                for (ax, ay), (bx, by) in zip(pts, pts[1:] + pts[:1]):
                    if (ay > b) != (by > b) and a < (bx - ax) * (b - ay) / (by - ay) + ax:
                        inside = not inside
                if inside:
                    k = ((a - x0) / max(1, x1 - x0) + (b - y0) / max(1, y1 - y0)) / 2 + hard
                    self.px[y][x] = t[3] if k < 0.30 else t[2] if k < 0.68 else t[1]

    def ball(self, cx, cy, rx, ry, c, shine=True):
        t = ramp(c) if isinstance(c, tuple) else c
        for y in range(N):
            for x in range(N):
                u, v = (x + 0.5 - cx) / rx, (y + 0.5 - cy) / ry
                if u * u + v * v <= 1:
                    k = u * 0.55 + v * 0.75
                    self.px[y][x] = t[1] if k > 0.42 else t[2] if k > -0.34 else t[3]
        if shine:
            self.dot(cx - rx * 0.4, cy - ry * 0.45, t[4])
            self.dot(cx - rx * 0.4 + 1, cy - ry * 0.45, t[4])

    def line(self, x0, y0, x1, y1, w, c):
        n = math.hypot(x1 - x0, y1 - y0) or 1
        dx, dy = (y1 - y0) / n * w / 2, -(x1 - x0) / n * w / 2
        self.poly([(x0 + dx, y0 + dy), (x1 + dx, y1 + dy), (x1 - dx, y1 - dy), (x0 - dx, y0 - dy)], c)

    def loop(self, cx, cy, r, w, c, a0=0, a1=360):
        t = ramp(c)
        for i in range(a0, a1, 4):
            for k in range(int(w * 2)):
                a, q = math.radians(i), r - k / 2
                s = math.cos(a) * 0.5 + math.sin(a) * 0.8
                self.dot(cx + math.cos(a) * q, cy + math.sin(a) * q, t[3] if s < -0.35 else t[1] if s > 0.45 else t[2])

    def done(self):
        out = [row[:] for row in self.px]
        for y in range(N):
            for x in range(N):
                if self.px[y][x]:
                    continue
                near = [self.px[b][a] for a, b in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] if 0 <= a < N and 0 <= b < N and self.px[b][a]]
                if near:
                    out[y][x] = mix(near[0], (14, 8, 16), 0.82)
        return out


STEEL, HAFT, GOLD, HIDE, BONE = (150, 162, 184), (122, 80, 50), (222, 170, 72), (140, 92, 58), (222, 206, 170)
GLASS, CORK, LEAF = (170, 206, 214), (158, 112, 70), (92, 156, 76)


def flask(c):
    def d(p):
        p.poly([(10, 4), (14, 4), (14, 10), (10, 10)], GLASS)
        p.poly([(9.5, 2), (14.5, 2), (14.5, 5), (9.5, 5)], CORK)
        p.ball(12, 15, 7.5, 7, GLASS, False)
        for y in range(13, 22):
            for x in range(N):
                if p.px[y][x] and math.hypot(x + 0.5 - 12, (y + 0.5 - 15) * 1.07) < 6.4:
                    t = ramp(c)
                    p.px[y][x] = t[4] if y == 13 else t[3] if x < 10 else t[2] if x < 15 else t[1]
        p.line(8, 12, 7, 15, 1.4, (246, 252, 250))
    return d


def vial(c):
    def d(p):
        p.poly([(9, 2), (15, 2), (15, 5), (9, 5)], CORK)
        p.poly([(9, 5), (15, 5), (16, 8), (16, 21), (8, 21), (8, 8)], GLASS)
        p.poly([(9, 10), (15, 10), (15, 20), (9, 20)], c)
        p.line(10, 11, 10, 17, 1.2, ramp(c)[4])
    return d


def jar(c):
    def d(p):
        p.poly([(5, 10), (19, 10), (20, 13), (19, 21), (5, 21), (4, 13)], (206, 190, 164))
        p.poly([(5, 14), (19, 14), (19, 18), (5, 18)], c)
        p.poly([(4, 6), (20, 6), (20, 10), (4, 10)], c)
        p.poly([(10, 3), (14, 3), (14, 6), (10, 6)], c)
    return d


def ingot(c):
    def d(p):
        p.poly([(3, 19), (6, 13), (15, 13), (14, 19)], c)
        p.poly([(14, 19), (15, 13), (21, 13), (21, 19)], ramp(c)[1])
        p.poly([(7, 13), (9, 8), (18, 8), (17, 13)], c, -0.2)
        p.line(9, 10, 15, 10, 1.4, ramp(c)[4])
    return d


def scroll(p):
    p.poly([(6, 5), (18, 5), (18, 19), (6, 19)], (232, 212, 168))
    for y in (8, 13, 15):
        p.line(8, y + 0.5, 16, y + 0.5, 1, (150, 112, 74))
    p.poly([(4, 3), (20, 3), (20, 6), (4, 6)], (206, 178, 126))
    p.poly([(4, 18), (20, 18), (20, 21), (4, 21)], (206, 178, 126))
    p.ball(12, 11, 3, 3, (92, 196, 222))


def book(p):
    p.poly([(4, 4), (18, 3), (20, 5), (20, 20), (6, 21), (4, 19)], (108, 70, 150))
    p.poly([(6, 19), (20, 18), (20, 20), (6, 21)], (236, 222, 186))
    p.poly([(9, 7), (15, 7), (15, 13), (9, 13)], GOLD)
    p.ball(12, 10, 1.8, 1.8, (150, 230, 240))


def bomb(p):
    p.ball(11, 15, 7.5, 7, (176, 86, 54))
    p.poly([(7, 7), (15, 7), (15, 10), (7, 10)], (132, 62, 44))
    p.line(12, 7, 17, 3, 1.6, (206, 178, 126))
    p.ball(18, 3.5, 2.6, 2.6, (255, 176, 60))


def axe(p):
    p.line(7, 21, 15, 4, 2.4, HAFT)
    p.poly([(13, 3), (20, 2), (22, 7), (20, 13), (15, 10), (11, 8)], STEEL)


def dart(p):
    p.line(4, 20, 17, 7, 1.8, HAFT)
    p.poly([(15, 6), (21, 3), (18, 9)], STEEL)
    p.ball(13, 11, 2.6, 2.6, (110, 112, 126))
    p.poly([(2, 18), (6, 16), (8, 18), (6, 22)], (196, 72, 60))


def caltrops(p):
    for x, y in [(8, 9), (16, 11), (10, 17)]:
        for a in (200, 320, 80):
            r = math.radians(a)
            p.line(x, y, x + math.cos(r) * 6, y + math.sin(r) * 6, 2, STEEL)


def sword(p):
    p.poly([(20, 2), (22, 4), (10, 17), (7, 14)], (196, 206, 222))
    p.line(20, 4, 10, 14, 1, (245, 248, 252))
    p.line(4, 11, 13, 20, 2.6, GOLD)
    p.line(7, 17, 3, 21, 2.6, HAFT)
    p.ball(3, 21, 1.8, 1.8, GOLD)


def dagger(p):
    p.poly([(19, 3), (20, 5), (12, 15), (9, 12)], (196, 206, 222))
    p.line(7, 11, 13, 17, 2.4, GOLD)
    p.line(9, 15, 5, 19, 2.8, (104, 54, 62))


def spear(p):
    p.line(3, 21, 17, 7, 2, HAFT)
    p.poly([(14, 8), (16, 4), (22, 2), (20, 8), (16, 10)], (196, 206, 222))
    p.line(13, 8, 16, 11, 2, (196, 72, 60))


def staff(p):
    p.line(5, 22, 14, 9, 2.4, HAFT)
    p.loop(16, 7, 5, 2, HAFT, 110, 420)
    p.ball(16, 7, 2.8, 2.8, (112, 222, 170))


def globe(p):
    p.poly([(7, 21), (17, 21), (15, 17), (9, 17)], GOLD)
    p.ball(12, 11, 7.5, 7.5, (128, 92, 210))
    p.ball(12, 11, 3, 3, (206, 170, 250))


def gauntlet(p):
    p.poly([(7, 13), (17, 13), (19, 21), (5, 21)], HIDE)
    p.poly([(5, 6), (18, 5), (19, 13), (6, 14)], STEEL)
    for x in (8, 11.5, 15):
        p.line(x, 5, x, 11, 1, (92, 100, 122))
    p.poly([(3, 9), (6, 8), (8, 13), (5, 14)], STEEL)


def parry(p):
    p.poly([(15, 2), (18, 3), (13, 15), (10, 14)], (196, 206, 222))
    p.loop(9, 17, 5, 2, GOLD, 180, 380)
    p.line(10, 15, 6, 21, 2.8, (62, 74, 104))


def bow(p):
    p.loop(8, 12, 10.5, 2.2, (150, 96, 54), -72, 72)
    p.line(11, 2.5, 11, 21.5, 0.9, (226, 218, 200))
    p.line(3, 12, 20, 12, 1.4, (206, 178, 126))
    p.poly([(19, 9), (23, 12), (19, 15)], STEEL)


def whip(p):
    p.line(4, 21, 9, 15, 3, HAFT)
    p.loop(13, 11, 6.5, 2, (128, 66, 52), 120, 440)
    p.loop(14, 11, 3, 1.4, (128, 66, 52), 0, 300)


def sling(p):
    p.line(4, 3, 11, 15, 1.4, HIDE)
    p.line(20, 3, 13, 15, 1.4, HIDE)
    p.ball(12, 17, 5.5, 3.6, HIDE, False)
    p.ball(12, 15.5, 3.4, 3.2, (150, 150, 160))


def hammer(p):
    p.line(6, 21, 14, 8, 2.6, HAFT)
    p.poly([(8, 5), (13, 1), (22, 9), (18, 14)], STEEL)


def shield(p):
    p.poly([(3, 4), (12, 2), (21, 4), (20, 13), (12, 22), (4, 13)], STEEL)
    p.poly([(6, 6), (12, 5), (18, 6), (17, 12), (12, 18), (7, 12)], (72, 104, 162))
    p.line(12, 5, 12, 18, 2, GOLD)
    p.line(7, 9.5, 17, 9.5, 2, GOLD)


def helm(p):
    p.poly([(4, 12), (6, 6), (12, 3), (18, 6), (20, 12), (20, 20), (15, 20), (14, 13), (10, 13), (9, 20), (4, 20)], STEEL)
    p.poly([(10, 14), (14, 14), (14, 20), (10, 20)], (30, 22, 32))
    p.line(12, 2, 12, 11, 2, (196, 72, 60))


def plate(p):
    p.poly([(3, 4), (9, 3), (12, 6), (15, 3), (21, 4), (20, 11), (18, 12), (18, 21), (6, 21), (6, 12), (4, 11)], STEEL)
    p.line(12, 7, 12, 20, 1, (92, 100, 122))
    p.line(7, 15, 17, 15, 1.6, GOLD)


def robe(p):
    p.poly([(8, 3), (16, 3), (21, 9), (18, 12), (16, 10), (19, 21), (5, 21), (8, 10), (6, 12), (3, 9)], (108, 78, 156))
    p.poly([(10, 3), (14, 3), (13, 21), (11, 21)], (218, 190, 130))
    p.line(8, 13, 16, 13, 2, GOLD)


def boots(p):
    p.poly([(4, 3), (10, 3), (10, 14), (13, 17), (13, 20), (3, 20), (4, 14)], HIDE)
    p.poly([(13, 4), (19, 4), (19, 15), (22, 18), (22, 21), (12, 21), (13, 15)], HIDE)
    p.line(4, 6, 10, 6, 1.6, (206, 178, 126))
    p.line(13, 7, 19, 7, 1.6, (206, 178, 126))


def ringpic(p):
    p.loop(12, 15, 7, 2.6, GOLD)
    p.poly([(8, 6), (10, 2), (14, 2), (16, 6), (12, 10)], (208, 70, 92))
    p.dot(11, 4, (255, 224, 224))


def petal(c):
    def d(p):
        for a in range(0, 360, 72):
            r = math.radians(a - 90)
            p.ball(12 + math.cos(r) * 5, 11 + math.sin(r) * 5, 4, 4, c, False)
        p.ball(12, 11, 2.8, 2.8, GOLD)
        p.line(12, 18, 12, 22, 1.6, LEAF)
    return d


def shell(c):
    def d(p):
        p.ball(12, 13, 9, 7.5, c)
        p.line(12, 6, 12, 20, 1.2, ramp(c)[0])
        p.line(5, 10, 19, 10, 1.2, ramp(c)[0])
        p.poly([(9, 3), (15, 3), (14, 7), (10, 7)], ramp(c)[1])
    return d


def shard(c):
    def d(p):
        p.poly([(9, 20), (6, 11), (10, 2), (14, 11), (13, 20)], c)
        p.poly([(13, 20), (14, 12), (18, 7), (20, 14), (17, 20)], ramp(c)[1])
        p.line(10, 5, 9, 15, 1, ramp(c)[4])
        p.poly([(4, 18), (20, 18), (18, 21), (6, 21)], (96, 92, 110))
    return d


def cog(p):
    for a in range(0, 360, 45):
        r = math.radians(a)
        p.line(12, 12, 12 + math.cos(r) * 10, 12 + math.sin(r) * 10, 4, (190, 134, 64))
    p.ball(12, 12, 7.5, 7.5, (190, 134, 64), False)
    p.ball(12, 12, 3, 3, (40, 28, 30), False)


def antler(p):
    p.line(12, 22, 11, 12, 3, BONE)
    for a, b, c, e in [(11, 13, 4, 7), (4, 8, 4, 2), (7, 10, 9, 4), (11, 13, 18, 8), (18, 9, 20, 2), (15, 11, 14, 4)]:
        p.line(a, b, c, e, 2.2, BONE)


def fang(c):
    def d(p):
        p.poly([(5, 3), (15, 3), (18, 9), (16, 16), (9, 22), (12, 14), (10, 8)], c)
        p.poly([(4, 2), (16, 2), (17, 6), (5, 7)], (120, 70, 66))
    return d


def quill(c):
    def d(p):
        p.poly([(20, 2), (21, 8), (15, 15), (8, 18), (9, 11)], c)
        p.line(4, 22, 19, 4, 1.4, (238, 228, 204))
    return d


def pelt(c):
    def d(p):
        p.poly([(3, 5), (8, 7), (12, 3), (16, 7), (21, 5), (18, 12), (21, 20), (15, 18), (12, 22), (9, 18), (3, 20), (6, 12)], c)
        p.poly([(9, 9), (15, 9), (14, 16), (10, 16)], ramp(c)[3])
    return d


def drop(c):
    def d(p):
        p.poly([(12, 1), (17, 9), (12, 14), (7, 9)], c)
        p.ball(12, 14.5, 7, 7, c)
    return d


def cap(c):
    def d(p):
        p.poly([(9, 11), (15, 11), (16, 21), (8, 21)], (226, 210, 178))
        p.ball(12, 9, 9.5, 6.5, c)
        for x, y in [(8, 6), (14, 5), (17, 9), (11, 10)]:
            p.ball(x, y, 1.4, 1.2, (246, 236, 208), False)
        for y in range(14, 16):
            for x in range(N):
                if p.px[y][x] and not 8 <= x <= 15:
                    p.px[y][x] = None
    return d


def pile(c):
    def d(p):
        p.poly([(3, 20), (8, 12), (12, 8), (16, 12), (21, 20)], c)
        for x, y in [(9, 15), (13, 12), (15, 17), (7, 18), (12, 18)]:
            p.dot(x, y, ramp(c)[4])
    return d


def strand(c):
    def d(p):
        for k in (0, 5, 10):
            p.loop(4 + k, 12, 7, 2, c, -60, 60)
        p.poly([(5, 10), (19, 10), (19, 14), (5, 14)], GOLD)
    return d


def thorn(c):
    def d(p):
        p.line(4, 20, 20, 5, 2.6, c)
        for x, y, a, b in [(8, 16, 5, 10), (12, 12, 18, 16), (15, 9, 12, 3)]:
            p.poly([(x - 1.5, y - 1.5), (x + 1.5, y + 1.5), (a, b)], (196, 66, 70))
    return d


def collar(p):
    p.loop(12, 11, 9, 3, GOLD)
    p.ball(12, 20, 2.8, 2.8, (208, 70, 92))


def stave(p):
    p.line(4, 19, 18, 4, 4, (176, 112, 60))
    p.line(7, 21, 21, 7, 4, (156, 96, 54))


def spark(c):
    def d(p):
        p.poly([(13, 1), (5, 13), (11, 13), (8, 23), (19, 9), (13, 9), (17, 1)], c)
    return d


def ward(p):
    shell((92, 120, 190))(p)
    p.ball(12, 13, 3, 3, (222, 176, 96))


def coin(p):
    p.ball(12, 12, 9.5, 9.5, GOLD, False)
    p.loop(12, 12, 7, 1, (178, 122, 46))
    p.poly([(12, 6), (16, 12), (12, 18), (8, 12)], (252, 226, 158))


def inn(p):
    p.poly([(2, 7), (5, 7), (5, 21), (2, 21)], HAFT)
    p.poly([(4, 14), (22, 14), (22, 19), (4, 19)], HAFT)
    p.poly([(5, 11), (22, 11), (22, 16), (5, 16)], (176, 62, 66))
    p.poly([(5, 9), (11, 9), (11, 13), (5, 13)], (240, 232, 214))
    p.ball(18, 5, 3.6, 3.6, (240, 222, 150), False)
    p.ball(16.6, 4.2, 3, 3, (240, 222, 150), False)


def bag(p):
    p.ball(12, 15, 8.5, 7.5, HIDE)
    p.poly([(8, 5), (16, 5), (15, 9), (9, 9)], HIDE)
    p.line(7, 9, 17, 9, 2, GOLD)


def party(p):
    for x, c in [(6, (72, 104, 162)), (18, (156, 62, 66)), (12, (92, 150, 84))]:
        up = 0 if x == 12 else 3
        p.poly([(x - 4.5, 21), (x - 4, 14 + up), (x + 4, 14 + up), (x + 4.5, 21)], c)
        p.ball(x, 9 + up, 3.6, 3.8, (226, 174, 132), False)


def chart(p):
    p.poly([(2, 5), (8, 3), (8, 19), (2, 21)], (232, 212, 168))
    p.poly([(8, 3), (15, 5), (15, 21), (8, 19)], (206, 178, 126))
    p.poly([(15, 5), (22, 3), (22, 19), (15, 21)], (232, 212, 168))
    for x, y in [(4, 16), (6, 13), (9, 13), (12, 10), (15, 11)]:
        p.dot(x, y, (150, 70, 50))
    p.line(16, 7, 20, 11, 1.6, (190, 50, 46))
    p.line(20, 7, 16, 11, 1.6, (190, 50, 46))


def horn(p):
    p.poly([(3, 9), (7, 9), (13, 4), (13, 20), (7, 15), (3, 15)], GOLD)
    p.loop(12, 12, 6, 1.4, (238, 228, 204), -40, 40)
    p.loop(12, 12, 9.5, 1.4, (238, 228, 204), -40, 40)


def palette(p):
    p.ball(12, 12, 10, 8, HAFT, False)
    p.ball(15.5, 15.5, 2, 1.8, (52, 32, 30), False)
    for x, y, c in [(6, 11, (236, 84, 70)), (10, 7.5, (244, 200, 84)), (15, 7.5, (92, 196, 104)), (18.5, 11, (104, 156, 250))]:
        p.ball(x, y, 1.9, 1.7, c, False)


def lock(p):
    p.loop(12, 9, 5.5, 2, STEEL, 180, 361)
    p.poly([(5, 10), (19, 10), (19, 21), (5, 21)], GOLD)
    p.poly([(11, 13), (13, 13), (13, 18), (11, 18)], (40, 28, 30))


def skull(p):
    p.ball(12, 10, 8.5, 8, BONE)
    p.poly([(8, 15), (16, 15), (15, 21), (9, 21)], BONE)
    p.ball(8.5, 11, 2.2, 2.4, (40, 26, 34), False)
    p.ball(15.5, 11, 2.2, 2.4, (40, 26, 34), False)
    for x in (10, 13):
        p.line(x + 0.5, 17, x + 0.5, 21, 1, (96, 80, 72))


def crown(p):
    p.poly([(3, 19), (3, 6), (8, 12), (12, 4), (16, 12), (21, 6), (21, 19)], GOLD)
    p.ball(12, 15, 1.8, 1.8, (208, 70, 92))


def stairs(p):
    for i in range(4):
        p.poly([(3 + i * 4.5, 5 + i * 4), (21, 5 + i * 4), (21, 9 + i * 4), (3 + i * 4.5, 9 + i * 4)], mix((176, 170, 186), (70, 62, 84), i / 3))


def portal(p):
    p.ball(12, 12, 8, 10.5, (66, 142, 214), False)
    p.ball(12, 12, 5, 7.5, (150, 220, 246), False)
    p.ball(12, 12, 2.4, 4.6, (240, 252, 255), False)


def glasspic(p):
    p.poly([(5, 2), (19, 2), (19, 5), (5, 5)], HAFT)
    p.poly([(5, 19), (19, 19), (19, 22), (5, 22)], HAFT)
    p.poly([(7, 5), (17, 5), (13, 12), (17, 19), (7, 19), (11, 12)], GLASS)
    p.poly([(9, 15), (15, 15), (17, 19), (7, 19)], (232, 178, 84))
    p.poly([(9, 7), (15, 7), (12, 12)], (232, 178, 84))


def tick(p):
    p.line(4, 12, 10, 19, 3.4, (104, 196, 92))
    p.line(10, 19, 21, 4, 3.4, (104, 196, 92))


# The order wheel's five. Small on purpose: at three pixels a texel they are the wheel's own
# grain. a..e are the order's colour dark to light (`battle_radial`'s `INTENT_*`).
def order(c, rows, metal=GOLD):
    tones = dict(zip("abcde", ramp(c))) | dict(zip("fgh", ramp(metal)[1:4])) | dict(zip("ij", ramp(HAFT)[1:3]))
    tones |= dict(zip("kl", ramp(CORK)[2:4])) | dict(zip("uvw", (mix(GLASS, (20, 16, 30), 0.72), *ramp(GLASS)[2:4])))

    def d(p):
        x0, y0 = (N - max(map(len, rows))) // 2, (N - len(rows)) // 2
        for y, row in enumerate(rows):
            for x, t in enumerate(row):
                if t != ".":
                    p.dot(x0 + x, y0 + y, tones[t])
    return d


# Laid along its wedge, which runs down to the right.
order_attack = order((255, 87, 71), [
    "eee.........",
    "cdee........",
    "cddee.......",
    ".cddee......",
    "..cddee.....",
    "...cddee.hh.",
    "....cddehhg.",
    ".....cdhhg..",
    ".....ghhgj..",
    ".....gf.ijj.",
    ".........ijg",
    "..........gg",
])
order_skill = order((107, 158, 255), [
    "......e.......",
    "......e....e..",
    ".....eed..eee.",
    ".....eed...e..",
    "....eeddc.....",
    "..eeeeeddcc...",
    "eeeeeeeeddddcc",
    "..ddddedccc...",
    "....ddccb.....",
    ".e...dcb......",
    "eee..dcb......",
    ".e....c.......",
    "......b.......",
    "..............",
])
order_item = order((97, 242, 133), [
    "....llkkk....",
    "....lkkkk....",
    ".....wuv.....",
    ".....wuv.....",
    "....wuuuv....",
    "...wuuuuuv...",
    "..weeeeeeev..",
    ".wddddddccbv.",
    ".wdedddcccbv.",
    ".wdeddccccbv.",
    ".wdddcccbbbv.",
    "..wccccbbbv..",
    "...vvvvvvv...",
])
order_defend = order((184, 209, 242), [
    "hhhhhggggg",
    "heeeebbbbf",
    "hedddaabbf",
    "hedddaabbf",
    "hedddaabbf",
    "hedddaabbf",
    "hhddcaabff",
    ".hddcaabf.",
    ".hhdcaaff.",
    "..hhcaff..",
    "...hhff...",
])
order_flee = order((255, 184, 77), [
    "........eed",
    "........edd",
    "c..eeddd.c.",
    "..ee.eddd..",
    "..e.eedd.dd",
    "ccc.edd...d",
    "...eeddd...",
    "c..ed..dd..",
    "..ed....d..",
    ".ed.....dd.",
])


BRONZE = (74, 164, 142)
drowned_attack = order((255, 87, 71), [
    "ee..ee......",
    "edd..ed.....",
    ".ddd..dd....",
    "...dd..dc...",
    "e...ddddc...",
    "ed...ddc....",
    ".dd.ddhg....",
    "..dddchhg...",
    "...ccc.ghg..",
    "........ghg.",
    ".........ghg",
    "..........gf",
], BRONZE)
drowned_skill = order((107, 158, 255), [
    "....eeeee....",
    "..eeddddddc..",
    ".edd.....dcc.",
    ".ed..eee..cc.",
    "ed..eddddc.cb",
    "ed.ed...dc.cb",
    "ed.ed.ed.c.cb",
    "ed.ddc..cc.cb",
    ".dc.dccccb.b.",
    ".ddc.....bb..",
    "..ddcccccb...",
    "....ccbbb....",
])
drowned_item = order((82, 235, 133), [
    "...hhhhgf...",
    "....hggf....",
    "..hh.hg.gg..",
    ".h..hhgf..f.",
    ".h.hhdcgf.f.",
    "..hhedccgf..",
    "..heeddccf..",
    "..heddccbf..",
    "...heddcf...",
    "...hedccf...",
    "....hdcf....",
    ".....hf.....",
    "....hhgf....",
], BRONZE)
drowned_defend = order((184, 209, 242), [
    "...edcdc..",
    ".edcedcdb.",
    "edccedccdb",
    "edccedccdb",
    "edccedccdb",
    "eedcedcdbb",
    ".edcedcdb.",
    "..edcdcb..",
    "...edcb...",
    ".hhhhhggf.",
    "..hgggff..",
], BRONZE)
drowned_flee = order((255, 184, 77), [
    ".....ee....",
    "....eedd...",
    "e..eeedddd.",
    "dd.eddddade",
    ".dddddddddd",
    ".dcdddcddc.",
    "dc.cccccc..",
    "c...ccc....",
    ".....cc....",
])

ITEMS = {
    "chits": coin, "town_portal": scroll, "inn_rest": inn, "insight_mote": book,
    "bloom_salve": jar((206, 88, 104)), "ichor_salve": jar((106, 142, 62)), "waking_salt": pile((232, 236, 244)),
    "clarity_draught": flask((108, 190, 226)), "panacea": flask((244, 206, 96)), "elixir": flask((236, 108, 196)),
    "bulwark_tonic": vial((92, 128, 196)), "cradle_tonic": vial((214, 160, 84)), "mending_draught": flask((214, 66, 72)),
    "verdant_draught": flask((96, 184, 84)), "stagblood_draught": flask((150, 40, 50)), "ghostdust": pile((186, 178, 226)),
    "fury_philtre": vial((238, 116, 48)), "cinderblood_philtre": vial((196, 48, 40)), "velvet_philtre": vial((150, 62, 124)),
    "rimeglass_vial": vial((158, 222, 240)), "scarab_ward": ward, "quintessence": globe, "arc_flask": flask((122, 226, 236)),
    "francisca": axe, "plumbata": dart, "caltrops": caltrops, "fire_pot": bomb,
    "heartoak_stave": stave, "dune_ingot": ingot((206, 160, 88)), "cinder_ingot": ingot((190, 84, 56)),
    "rime_ingot": ingot((140, 186, 214)), "peat_ingot": ingot((112, 104, 84)), "brass_ingot": ingot((222, 176, 80)),
    "bone_ingot": ingot((216, 204, 176)), "gilt_ingot": ingot((246, 206, 92)),
    "forest_bloom_petal": petal((230, 128, 164)), "sun_scarab_husk": shell((206, 148, 58)), "ember_cinder": shard((234, 104, 48)),
    "frost_shard": shard((142, 208, 238)), "bog_ichor": drop((104, 148, 62)), "stag_antler": antler, "tinder_pelt": pelt((186, 96, 56)),
    "rook_quill": quill((58, 56, 82)), "sentry_cog": cog, "coupler_fang": fang((176, 184, 200)), "arc_residue": spark((120, 224, 240)),
    "grub_fat": drop((232, 214, 160)), "bloat_sac": drop((170, 122, 140)), "midwife_cap": cap((176, 72, 92)),
    "velvet_strand": strand((150, 62, 124)), "rose_thorn": thorn((86, 116, 62)), "gilded_collar": collar,
    "sword": sword, "dagger": dagger, "spear": spear, "thrown_spear": dart, "staff": staff, "globe": globe, "gauntlet": gauntlet,
    "parry_blade": parry, "bow": bow, "whip": whip, "sling": sling, "hammer": hammer, "shield": shield,
    "main_hand": sword, "off_hand": shield, "head": helm, "chest": plate, "robe": robe, "legs": boots, "accessory": ringpic,
    "ui_bag": bag, "ui_party": party, "ui_map": chart, "ui_guide": book, "ui_sound": horn, "ui_look": palette, "ui_lock": lock, "ui_skull": skull,
    "ui_crown": crown, "ui_stairs": stairs, "ui_portal": portal, "ui_clock": glasspic, "ui_done": tick,
    "order_attack": order_attack, "order_skill": order_skill, "order_item": order_item, "order_defend": order_defend,
    "order_flee": order_flee,
    "drowned_temple_attack": drowned_attack, "drowned_temple_skill": drowned_skill, "drowned_temple_item": drowned_item,
    "drowned_temple_defend": drowned_defend, "drowned_temple_flee": drowned_flee,
}


def main():
    OUT.mkdir(exist_ok=True)
    for name, draw in SKINS.items():
        save(OUT / f"{name}.png", draw())
    for style, skins in STYLES.items():
        (OUT / style).mkdir(exist_ok=True)
        for name, draw in skins.items():
            save(OUT / style / f"{name}.png", draw())
    for style, draw in SAMPLES.items():
        (OUT / style).mkdir(exist_ok=True)
        save(OUT / style / "sample.png", draw())
    down = -(-len(ITEMS) // ACROSS)
    sheet = blank(ACROSS * N, down * N)
    for i, draw in enumerate(ITEMS.values()):
        p = Pic()
        draw(p)
        for y, row in enumerate(p.done()):
            sheet[i // ACROSS * N + y][i % ACROSS * N:i % ACROSS * N + N] = row
    save(OUT / "items.png", sheet)
    (OUT / "items.txt").write_text("\n".join(ITEMS) + "\n")


if __name__ == "__main__":
    main()

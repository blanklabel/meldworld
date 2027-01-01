#!/usr/bin/env python3
"""Slake in his later stages, and the three things Velvetmaw sets before people.

    python3 client/scripts/make_slake_looks.py

Writes `bosses/slake_candlelit` (gold leaf), `bosses/slake_flushed` (full of wine), `bosses/slake_porcelain`
(a glazed mask of himself, mended with gold) and `bosses/slake_starving` (what was under it) as
`make_termina_looks.py` does for Termina, and the dishes into `bosses/slake`.
"""
import math
import sys
from concurrent.futures import ProcessPoolExecutor
from functools import cache

import numpy as np
from make_briarlord_looks import ART, FRAMES, noise, spread
from make_colossus_looks import Statue, tone
from make_headstone import png
from make_pyrewarden_looks import hue as plain_hue
from make_railway import Scene, ball, capsule, cone, oval, render, ring
from make_slimeling import WAYS

CLIPS = ["attack", "cast", "idle"]
hue = cache(plain_hue)
LEAF = [(58, 30, 8), (112, 64, 14), (170, 108, 26), (214, 156, 48), (244, 200, 96), (255, 232, 158), (255, 250, 220)]
PLUM = [(16, 8, 22), (34, 16, 44), (58, 28, 70), (88, 46, 100), (126, 76, 138)]
STEEL = [(40, 44, 58), (82, 90, 110), (134, 146, 166), (190, 202, 216), (240, 248, 255)]
WINE = [(34, 4, 18), (76, 10, 32), (124, 22, 44), (170, 42, 58), (210, 82, 82), (238, 138, 122), (255, 200, 180)]
LINEN = [(70, 56, 52), (126, 108, 96), (178, 160, 142), (220, 206, 184), (250, 242, 224)]
SPILT = (92, 8, 30)
GLAZE = [(70, 84, 112), (128, 146, 176), (178, 196, 218), (214, 228, 240), (238, 246, 252), (255, 255, 255)]
COBALT = [(10, 18, 54), (18, 36, 98), (30, 62, 148), (56, 102, 196), (120, 166, 232)]
SEAM = [(196, 138, 30), (255, 214, 96)]
SOOT = [(8, 7, 11), (20, 18, 25), (36, 33, 42), (56, 52, 62), (82, 76, 86), (116, 108, 116)]
EMBER = [(120, 22, 10), (206, 62, 16), (255, 140, 36), (255, 226, 130)]
RAG = [(12, 12, 20), (30, 30, 42), (52, 52, 68), (80, 80, 98), (112, 112, 130)]
TARNISH = [(14, 26, 24), (28, 52, 44), (50, 86, 70), (86, 128, 100), (132, 170, 132)]
ROT = [(22, 16, 20), (46, 34, 34), (74, 58, 48), (104, 86, 62)]
HOLE = (-1, -1, -1)


class Him(Statue):
    def __init__(self, path):
        super().__init__(path)
        self.sole = max(y for _, y in self.on)
        feet = [x for x, y in self.on if y > self.sole - 10]
        self.middle = (min(feet) + max(feet)) // 2

    def write(self, path, colors):
        self.px = bytearray(self.px) if not hasattr(self, "blank") else bytearray(self.blank)
        self.blank = bytes(self.px)
        for x, y in self.on:
            if (x, y) not in colors:
                i = (y * self.w + x) * 4
                self.px[i : i + 4] = bytes(4)
        super().write(path, colors)
        self.px = bytearray(self.blank)

    def part(self, p):
        """Across from his middle, and up from the floor."""
        return p[0] - self.middle, self.sole - p[1]

    def kind(self, p):
        h, s, v = hue(self.on[p])
        x, up = self.part(p)
        held = abs(x) > 46 and up > 70
        if v < 0.16:
            return "line"
        if (h >= 325 or h < 6) and s > 0.5 and (not held or up < 100 and v < 0.66):
            return "cloth"
        if 260 <= h < 325 and s > 0.25 and up < 130:
            return "cloth"
        if 24 <= h <= 62 and s > 0.56 and not (held and v > 0.9 and s > 0.75):
            return "gold"
        if 200 <= h < 285 and v < 0.5 and not held:
            return "hair"
        if 6 <= h <= 36 and 0.12 < s <= 0.66:
            return "skin"
        return "held" if held else "metal"

    def level(self, p):
        """How light it is, with the whole of a ramp for his skin."""
        v = hue(self.on[p])[2]
        return max(0.0, (v - 0.42) / 0.60) if self.kind(p) == "skin" else v

    def dressed(self, ramps, more=None):
        out = {}
        for p in self.on:
            k = self.kind(p)
            v = self.level(p)
            got = more(p, k, v) if more else None
            ramp = ramps.get(k)
            out[p] = got or (tone(ramp, v) if ramp else self.on[p])
        return out

    def candlelit(self):
        def leaf(p, k, v):
            if k == "skin":
                x, y = p[0] // 5, p[1] // 5
                sheet = 0.10 * (noise(x, y, 201) - 0.5)
                edge = (p[0] % 5 == 0 or p[1] % 5 == 0) and noise(x, y, 202) < 0.30
                return tone(LEAF, v * 0.94 + sheet - (0.12 if edge else 0))
        return self.dressed({"cloth": PLUM, "gold": STEEL, "metal": STEEL, "hair": [(20, 10, 8), (44, 24, 16), (84, 48, 26), (140, 86, 40)]}, leaf)

    def flushed(self):
        def stained(p, k, v):
            x, up = self.part(p)
            if k == "skin":
                return tone(WINE, v * 0.95 + 0.07 * (noise(p[0] // 3, p[1] // 3, 211) - 0.5))
            if k == "cloth":
                runs = noise(p[0] // 2, 0, 212) * 60 + noise(p[0] // 4, 1, 213) * 40
                wet = up > 150 - runs
                return tone([SPILT, *WINE[1:4]], v * 1.2) if wet else tone(LINEN, v * 1.5)
        return self.dressed({"hair": [(20, 4, 14), (48, 10, 26), (90, 20, 42), (140, 40, 60)]}, stained)

    @staticmethod
    @cache
    def crazed(p, cell, seed):
        """On a crack in the glaze. Every cell leans on its neighbors."""
        x, y = p
        near = []
        for i in range(x // cell - 1, x // cell + 2):
            for j in range(y // cell - 1, y // cell + 2):
                near.append(math.dist(p, ((i + noise(i, j, seed)) * cell, (j + noise(i, j, seed + 1)) * cell)))
        near.sort()
        return near[1] - near[0] < 1.05

    def porcelain(self):
        def glazed(p, k, v):
            if k == "skin":
                if self.crazed(p, 19, 221):
                    return SEAM[1 if v > 0.5 else 0]
                return tone(GLAZE, v * 0.97)
            if k == "cloth":
                a, b = p[0] % 12 - 6, p[1] % 12 - 6
                if 2.6 < math.hypot(a, b) < 3.9 or math.hypot(a, b) < 1.2:
                    return tone(GLAZE, 0.3 + v)
                return tone(COBALT, v * 1.35)
        return self.dressed({"gold": [SEAM[0], SEAM[0], SEAM[1], (255, 244, 190)], "hair": COBALT, "metal": GLAZE, "held": GLAZE}, glazed)

    def ribs(self, p):
        x, up = self.part(p)
        if not (142 < up < 204 and abs(x) < 27):
            return False
        bow = (x / 27) ** 2 * 7
        return (up + bow) % 9 < 2.6 and abs(x) > 2

    def starving(self):
        def hollow(p, k, v):
            x, up = self.part(p)
            if k == "skin":
                if self.ribs(p):
                    return tone(EMBER, 0.2 + 0.8 * v * (1 - abs(x) / 50))
                if self.crazed(p, 15, 231) and noise(p[0] // 9, p[1] // 9, 232) < 0.45:
                    return EMBER[1 if v > 0.5 else 0]
                return tone(SOOT, 0.12 + v * 0.86)
            if k == "cloth":
                torn = up < 110 and noise(p[0] // 3, p[1] // 4, 233) < 0.36 * (1 - up / 120)
                return HOLE if torn else tone(RAG, v * 1.25)
            if k == "held" and noise(p[0] // 2, p[1] // 2, 234) < 0.25:
                return (14, 12, 14)
        out = self.dressed({"gold": TARNISH, "metal": TARNISH, "hair": SOOT, "held": ROT}, hollow)
        out = {p: c for p, c in out.items() if c is not HOLE}
        for p in self.eyes():
            out[p] = EMBER[3]
        return out

    def eyes(self):
        """The bright specks in his face."""
        for p, c in self.on.items():
            x, up = self.part(p)
            if abs(x) < 15 and 226 < up < 250 and min(c) > 190 and hue(c)[1] < 0.3:
                yield p


SILVER = [(46, 52, 70), (92, 102, 124), (146, 158, 180), (200, 212, 226), (246, 250, 255)]
CRUST = [(66, 28, 12), (112, 54, 20), (164, 90, 32), (212, 134, 54), (246, 190, 100), (255, 232, 168)]
GILT = [(84, 48, 10), (142, 92, 20), (204, 148, 36), (244, 204, 84), (255, 244, 180)]
CREAM = [(150, 96, 98), (204, 152, 142), (238, 200, 182), (255, 234, 216), (255, 250, 242)]
CHERRY = [(70, 4, 18), (136, 12, 30), (206, 30, 44), (248, 92, 84), (255, 196, 180)]
GREENS = [(20, 48, 18), (40, 84, 26), (72, 124, 38), (116, 170, 60)]
BONES = [(150, 130, 110), (206, 190, 166), (244, 236, 218)]


class Dish(Scene):
    def add(self, sdf, ramp):
        """`render` wants five tones."""
        super().add(sdf, [ramp[round(k / 4 * (len(ramp) - 1))] for k in range(5)])


def platter(s, wide):
    s.add(oval((0, 2.5, 0), (wide * 0.45, 3, wide * 0.3)), SILVER)
    s.add(oval((0, 6, 0), (wide, 3.2, wide * 0.68)), SILVER)
    s.add(oval((0, 7.6, 0), (wide * 0.84, 2.6, wide * 0.55)), SILVER[1:])


def roast():
    s = Dish()
    platter(s, 32)
    for k in range(9):
        a = k / 9 * math.tau
        s.add(oval((math.cos(a) * 23, 10.5, math.sin(a) * 14), (7, 3.2, 5)), GREENS)
    s.add(oval((0, 20, 0), (21, 13, 13)), CRUST)
    s.add(oval((-7, 24, 2), (11, 9.5, 10)), CRUST)
    for side in (-1, 1):
        s.add(oval((11, 19, side * 10), (11, 7.5, 6)), CRUST)
        s.add(capsule((19, 21, side * 10), (29, 28, side * 8), 2.3, 1.9), BONES)
        s.add(ball((30, 29, side * 8), 3.3), BONES)
        s.add(oval((-8, 20, side * 12), (9, 5, 4)), CRUST)
    for x, z in ((-20, 11), (16, 15), (-2, 17)):
        s.add(ball((x, 12.5, z), 4.2), CHERRY)
    return s


def goblet():
    s = Dish()
    s.add(oval((0, 2.5, 0), (15, 3.5, 12)), GILT)
    s.add(capsule((0, 4, 0), (0, 22, 0), 4.4, 2.8), GILT)
    s.add(ball((0, 14, 0), 5.2), GILT)
    s.add(oval((0, 37, 0), (16, 18, 14)), GILT)
    s.add(cone(42, 53, 15.5, 17.5), GILT)
    s.add(oval((0, 53.5, 0), (17.5, 2.6, 15)), GILT[2:])
    s.add(oval((0, 55.2, 0.5), (14.2, 1.8, 11.6)), CHERRY[:3])
    for k in range(5):
        a = k / 5 * math.pi + 0.3
        s.add(ball((math.cos(a) * 15.5, 38, math.sin(a) * 13.5), 2.9), CHERRY if k % 2 else SILVER[2:])
    s.add(capsule((15.5, 51, 7), (16.5, 40, 8), 1.7, 2.5), CHERRY[1:])
    return s


def sweet():
    s = Dish()
    platter(s, 29)
    for y, wide, tall in ((15, 22, 8), (28, 16, 7), (39, 10.5, 6)):
        s.add(cone(y - tall, y + tall - 1, wide, wide * 0.96, squash=0.74), CREAM)
        for k in range(11):
            a = k / 11 * math.tau
            s.add(ball((math.cos(a) * wide * 0.97, y + tall - 1.5, math.sin(a) * wide * 0.72), wide * 0.2), CHERRY[2:] if k % 2 else CREAM)
    s.add(oval((0, 46.5, 0), (8, 4.5, 6.5)), CREAM)
    s.add(ball((0, 53, 1), 5), CHERRY)
    s.add(capsule((0, 57, 1), (4, 64, 1), 0.9), GREENS)
    return s


BILL = """
..kkkkkkkkkkk...
.kpppppppppppk..
.kwwwwwwwwwwwpk.
..kwiiiiwwiiwpk.
..kwwwwwwwwwwpk.
..k111111w111pk.
..kwwwwwwwwwwpk.
..k222222w222pk.
..kwwwwwwwwwwpk.
..k333333w333pk.
..kwwwwwwwwwwpk.
..kwwwwwwwwsspk.
.kwwwwwwwwwsspk.
kpppppppppppkk..
.kkkkkkkkkkkk...
""".split()
INK = {"k": (58, 34, 26), "p": (206, 176, 128), "w": (246, 230, 190), "i": (96, 62, 46), "s": (200, 26, 40)}


def bill(had):
    """What somebody has had: a line of it in red for each."""
    out = np.zeros((24, 24, 4), np.uint8)
    for y, row in enumerate(BILL):
        for x, c in enumerate(row):
            if c != ".":
                rgb = INK["s" if int(c) <= had else "w"] if c.isdigit() else INK[c]
                out[y + 4, x + 4] = (*rgb, 255)
    return out


DISHES = {"roast": roast, "goblet": goblet, "sweet": sweet}
LOOKS = [None, "candlelit", "flushed", "porcelain", "starving"]
# Where each starts on him, across and up from the floor, and what runs ahead of it.
FROM = {"candlelit": ((0, 236), LEAF[6]), "flushed": ((0, 196), WINE[5]), "porcelain": ((0, 212), SEAM[1]), "starving": ((0, 172), EMBER[2])}


def dishes(to):
    for name, draw in DISHES.items():
        png(str(to / f"{name}.png"), render(draw(), WAYS["south"]))
    for had in (1, 2, 3):
        png(str(to / f"bill_{had}.png"), bill(had))


def wears(body, name):
    return getattr(body, name)() if name else dict(body.on)


def draw(n):
    """Everything of one look, and the change into it from the one before."""
    it, was, name = ART / "slake", LOOKS[n - 1], LOOKS[n]
    at, (source, edge) = ART / f"slake_{name}", FROM[name]
    stand = Him(it / "rotations/south.png")
    clips = {clip: [Him(it / f"animations/{clip}/south/frame_{f:03}.png") for f in range(FRAMES)] for clip in CLIPS}
    away = lambda body, p: math.dist(body.part(p), source) + 30 * noise(p[0] // 4, p[1] // 4, 240 + n)
    far = {p: away(stand, p) for p in stand.on}
    order = {p: d / max(far.values()) for p, d in far.items()}
    before, after = wears(stand, was), wears(stand, name)
    stand.write(at / "rotations/south.png", after)
    for clip, frames in clips.items():
        for f, body in enumerate(frames):
            body.write(at / f"animations/{clip}/south/frame_{f:03}.png", wears(body, name))
    for f in range(FRAMES):
        step = after if f == FRAMES - 1 else spread(stand, before, after, order, (f + 1) / FRAMES * 1.08, edge)
        stand.write(at / f"animations/change/south/frame_{f:03}.png", {p: c for p, c in step.items() if c})
    for f, body in enumerate([stand, *clips["attack"]]):
        now, old = wears(body, name), wears(body, was)
        both = {p: now.get(p, c) if away(body, p) < 46 else c for p, c in old.items()}
        body.write(at / f"animations/showing/south/frame_{f:03}.png", both)


def main():
    dishes(ART / "slake")
    if "dishes" not in sys.argv:
        with ProcessPoolExecutor(4) as pool:
            list(pool.map(draw, range(1, len(LOOKS))))


if __name__ == "__main__":
    main()

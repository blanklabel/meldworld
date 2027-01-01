#!/usr/bin/env python3
"""Nestiph in her later stages, and what sprouts from the dead beside her.

    python3 client/scripts/make_nestiph_looks.py

Writes `bosses/nestiph_budding` (moss closing over her), `bosses/nestiph_swarming` (gone to fungus) and
`bosses/nestiph_blooming` (in flower) as `make_termina_looks.py` does for Termina, and three kinds of
growth into `bosses/nestiph`, each `shut`, `up` and `open`.
"""
import math
import sys

from make_briarlord_looks import ART, FRAMES, noise, spread
from make_colossus_looks import tone
from make_headstone import png
from make_pyrewarden_looks import Warden, hue
from make_railway import Scene, ball, capsule, cone, oval, render
from make_slimeling import WAYS

CLIPS = ["attack", "cast", "idle"]
MOSS = [(12, 20, 10), (26, 44, 16), (44, 72, 22), (68, 104, 30), (100, 142, 44), (146, 186, 70), (198, 226, 116)]
ROT = [(20, 12, 14), (46, 28, 26), (78, 50, 38), (114, 78, 52), (152, 112, 72), (192, 156, 106), (232, 206, 156)]
GILL = [(40, 18, 22), (96, 38, 36), (154, 62, 44), (206, 102, 58), (240, 158, 92)]
SKIN = [(30, 20, 34), (62, 44, 66), (100, 76, 102), (142, 114, 138), (184, 158, 174), (222, 202, 208), (250, 238, 236)]
PETAL = [(74, 14, 48), (132, 26, 78), (190, 46, 110), (230, 90, 146), (250, 150, 184), (255, 208, 220)]
HEART = [(255, 250, 200), (255, 214, 92), (214, 146, 40)]
BUD = [(250, 150, 184), (190, 46, 110)]
POLLEN = [(120, 70, 20), (170, 106, 28), (214, 146, 40), (255, 200, 80), (255, 236, 160)]
STALK = [(92, 62, 44), (136, 100, 66), (178, 142, 98), (214, 184, 136), (240, 220, 178)]
BONE = [(84, 66, 54), (134, 112, 88), (180, 158, 126), (216, 198, 164), (244, 232, 206)]
SPARK = (206, 255, 130)
SHOULDERS, HIPS, KNEES = 52, 124, 178


class Her(Warden):
    def __init__(self, path):
        super().__init__(path)
        legs = sorted(x for x, y in self.on if y > 190)
        self.middle = legs[len(legs) // 2]
        self.top = max(y for _, y in self.on) - 232
        self.heart = (self.middle, self.top + 88)

    def part(self, p):
        """Across from her middle, and down from her crown."""
        return p[0] - self.middle, p[1] - self.top

    def bare(self, c):
        h, s, _ = hue(c)
        return s < 0.3 or 180 <= h <= 260

    def on_her_middle(self, p):
        x, y = self.part(p)
        return SHOULDERS - 2 <= y <= HIPS + 8 and abs(x) <= 31

    def cover(self, p, seed):
        """Above 0 and it has grown over her here. All of her trunk, and less of her further out."""
        x, y = self.part(p)
        if y < SHOULDERS - 4:
            return 0.20 - noise(p[0] // 2, p[1] // 2, seed)
        if self.on_her_middle(p):
            return 1.0
        out = max(0, abs(x) - 31) / 46 + max(0, y - HIPS) / 120
        return 0.95 - 0.75 * out - 0.8 * noise(x // 4, y // 4, seed)

    def dots(self, cell, seed, share):
        """Places to grow something, the same ones in every frame."""
        for i in range(-9, 10):
            for j in range(0, 34):
                if noise(i, j, seed) < share:
                    x = self.middle + i * cell + int(noise(i, j, seed + 1) * cell)
                    y = self.top + j * cell + int(noise(i, j, seed + 2) * cell)
                    if (x, y) in self.on and not self.face(x, y):
                        yield x, y, noise(i, j, seed + 3)

    def scale(self, x, y, wide, tall, seed):
        """How far out on the topmost plate lying here, which way, and which plate. They overlap downward."""
        best = (1.0, 0, 0.5)
        for j in range(y // tall + 1, y // tall - 2, -1):
            for i in range(x // wide - 1, x // wide + 2):
                a = (i + 0.5 * (j % 2) + 0.9 * noise(i, j, seed)) * wide
                b = (j + 0.7 * noise(i, j, seed + 1)) * tall
                size = 0.8 + 0.45 * noise(i, j, seed + 2)
                far = math.hypot((x - a) / (wide * 0.72 * size), (y - b) / (tall * 0.95 * size))
                if far < 1:
                    return far, y - b, noise(i, j, seed + 3)
        return best

    def face(self, x, y):
        a, b = self.part((x, y))
        return abs(a) < 15 and 14 < b < 50

    def budding(self):
        out = {}
        for p, c in self.on.items():
            v = max(c) / 255
            if self.bare(c):
                over = self.cover(p, 141)
                rough = 0.16 * (noise(p[0] // 2, p[1] // 2, 142) - 0.5) + 0.12 * (noise(*p, 143) - 0.5)
                soft = (0.34 + 0.34 * v) if self.on_her_middle(p) else v * 0.9
                out[p] = tone(MOSS, soft + rough) if over > 0 else tuple(int(k * w) for k, w in zip(c, (0.86, 0.98, 0.84)))
            else:
                out[p] = tuple(min(255, int(k * w)) for k, w in zip(c, (1.05, 1.1, 0.8)))
        for x, y, r in self.dots(9, 144, 0.34):
            if self.cover((x, y), 141) > 0.1:
                for a, b in ((0, 0), (1, 0), (0, 1), (1, 1)):
                    if (x + a, y + b) in out:
                        out[x + a, y + b] = BUD[(a + b) // 2]
        return out

    def teeming(self):
        out = {}
        for p, c in self.on.items():
            h, s, v = hue(c)
            x, y = self.part(p)
            if self.bare(c):
                if self.cover(p, 141) > 0.0:
                    far, down, which = self.scale(x, y, 12, 9, 153)
                    soft = 0.45 + 0.35 * v if self.on_her_middle(p) else v
                    lit = soft * (0.62 + 0.5 * far) + 0.10 * (which - 0.5)
                    out[p] = GILL[0] if far > 0.93 else ROT[6] if far > 0.80 and down > 0 else tone(GILL if which > 0.72 else ROT, lit)
                else:
                    out[p] = tone(ROT, v * 0.92)
            elif 55 <= h <= 170 and s > 0.3:
                out[p] = tone(GILL, v * 0.95)
            else:
                out[p] = tone(ROT, v)
        for x, y, r in self.dots(13, 151, 0.42):
            self.cap(out, x, y, 3 + int(r * 4))
        return out

    def cap(self, out, x, y, wide):
        for a in range(-wide, wide + 1):
            high = int(round(math.sqrt(max(0, 1 - (a / (wide + 0.4)) ** 2)) * wide * 0.72))
            for b in range(high + 1):
                u = 0.55 + 0.45 * b / max(1, high) - 0.18 * a / wide
                out[x + a, y - b] = tone(GILL, u)
            out[x + a, y + 1] = GILL[0] if abs(a) == wide else ROT[6] if a % 2 else ROT[4]
        for b in (2, 3):
            out[x, y + b] = ROT[5]
        if wide > 3:
            out[x - 1, y - int(wide * 0.5)] = ROT[6]

    def blooming(self):
        out = {}
        for p, c in self.on.items():
            h, s, v = hue(c)
            x, y = self.part(p)
            if self.bare(c):
                if self.cover(p, 141) > 0.05:
                    far, down, which = self.scale(x, y, 13, 11, 163)
                    soft = 0.5 + 0.3 * v if self.on_her_middle(p) else v
                    out[p] = PETAL[0] if far > 0.95 else tone(PETAL, soft * (0.48 + 0.72 * far) + 0.16 * (which - 0.5))
                else:
                    out[p] = tone(SKIN, v * 1.0 + 0.06)
            elif 55 <= h <= 170 and s > 0.3:
                out[p] = tone(PETAL, v * 0.98) if y < 70 else tone(MOSS, v)
            else:
                out[p] = tone(MOSS, v * 0.8)
        for x, y, r in self.dots(17, 161, 0.36):
            self.flower(out, x, y, 4 + int(r * 4), r)
        for a, b, wide in ((-25, 57, 8), (25, 57, 8), (-15, 10, 7), (14, 9, 7), (0, 3, 8), (0, HIPS - 2, 8)):
            self.flower(out, self.middle + a, self.top + b, wide, a * 0.07 + 0.3)
        return out

    def flower(self, out, x, y, wide, turn):
        for a in range(-wide, wide + 1):
            for b in range(-wide, wide + 1):
                far, way = math.hypot(a, b), math.atan2(b, a) + turn
                reach = wide * (0.66 + 0.34 * abs(math.cos(way * 2.5)))
                if far > reach:
                    continue
                if far < wide * 0.26:
                    out[x + a, y + b] = HEART[0 if b < 0 else 1]
                elif far < wide * 0.38:
                    out[x + a, y + b] = HEART[2]
                else:
                    crease = abs(math.cos(way * 2.5)) < 0.30
                    out[x + a, y + b] = PETAL[1] if reach - far < 0.9 else PETAL[2] if crease else tone(PETAL, 0.66 + 0.30 * far / wide - 0.02 * b)


def mound(s, wide, ramp):
    s.add(oval((0, 2, 0), (wide, 8, wide * 0.7)), ramp)
    for k in range(7):
        a = k / 7 * math.tau + 0.4
        s.add(oval((math.cos(a) * wide * 0.72, 4 + 3 * noise(k, 1, 171), math.sin(a) * wide * 0.5), (8, 6, 7)), ramp)


def toadstools(state):
    s = Scene()
    mound(s, 24, MOSS[:5])
    grown = {"shut": 0.62, "up": 0.95, "open": 1.12}[state]
    for x, z, tall, wide in ((-3, 2, 44, 18), (15, 6, 27, 11), (-18, 7, 23, 10), (6, 14, 15, 7)):
        t, w = tall * grown, wide * (0.62 if state == "shut" else 1.0 if state == "up" else 1.2)
        s.add(capsule((x * 0.7, 4, z), (x, t, z), 4.4 * wide / 18 + 1.4, 3.2 * wide / 18 + 1.2), STALK)
        s.add(oval((x, t + 1, z), (w, w * (0.95 if state == "shut" else 0.55), w)), GILL)
        s.add(cone(t - 3.5, t - 1, w * 0.9, w * 0.98, x=x, z=z), ROT[5] if state != "open" else SPARK, flat=True)
        for k in range(4):
            a = k * 1.7 + x
            s.add(ball((x + math.cos(a) * w * 0.55, t + w * 0.36, z + abs(math.sin(a)) * w * 0.6), 1.5 + wide / 14), ROT[6], flat=True)
    return s


def blossom(state):
    s = Scene()
    mound(s, 22, MOSS[:5])
    tall = {"shut": 30, "up": 42, "open": 46}[state]
    s.add(capsule((-4, 4, 0), (0, tall, 2), 4.2, 3.2), MOSS[1:6])
    for side in (-1, 1):
        s.add(oval((side * 13, 15, 7), (11, 3.4, 6)), MOSS[2:7])
    n, out = 8, {"shut": 0.0, "up": 12.0, "open": 20.0}[state]
    if state == "shut":
        s.add(oval((0, tall + 10, 2), (10, 16, 10)), PETAL[1:])
        s.add(oval((0, tall + 1, 2), (10.5, 8, 10.5)), MOSS[1:6])
        return s
    for k in range(n):
        a = k / n * math.tau + 0.2
        x, y = math.cos(a) * out, math.sin(a) * out * 0.82
        s.add(oval((x, tall + 9 + y, 4 - abs(y) * 0.05), (9.5, 9.5, 4.5)), PETAL[1:])
    s.add(ball((0, tall + 9, 7), 9 if state == "up" else 11), POLLEN if state == "up" else (255, 252, 214), flat=state == "open")
    return s


def bones(state):
    """Ribs, and what has come up between them."""
    s = Scene()
    mound(s, 25, MOSS[:5])
    for k in range(4):
        x = -15 + k * 10
        for side in (-1, 1):
            s.add(capsule((x, 6, side * 9), (x + 1.5, 20 - k, side * 8), 2.1, 1.8), BONE)
            s.add(capsule((x + 1.5, 20 - k, side * 8), (x + 3, 25 - k, side * 2), 1.8, 1.2), BONE)
    s.add(oval((25, 8, 8), (9, 8, 8)), BONE)
    for side in (-1, 1):
        s.add(ball((26 + side * 3.2, 9, 15.2), 2.2), ROT[0], flat=True)
    open_ = {"shut": 0.5, "up": 1.0, "open": 1.35}[state]
    for k, (x, z, tall) in enumerate(((-12, 2, 30), (-1, 0, 42), (10, 3, 33))):
        t = tall * (0.7 + 0.3 * min(1.0, open_))
        s.add(capsule((x * 0.6, 6, z), (x, t, z), 2.6, 2.0), MOSS[1:6])
        r = 7.5 * open_
        for j in range(5 if state != "shut" else 0):
            a = j / 5 * math.tau + k
            s.add(oval((x + math.cos(a) * r, t + 3 + math.sin(a) * r, z + 3), (5.6, 5.6, 3.2)), PETAL[1:])
        if state == "shut":
            s.add(oval((x, t + 4, z + 2), (5, 8, 5)), PETAL[1:])
        else:
            s.add(ball((x, t + 3, z + 6), 4.6), (255, 252, 214) if state == "open" else HEART[1], flat=True)
    return s


GROWTHS = [toadstools, blossom, bones]


def growths(to):
    for n, draw in enumerate(GROWTHS):
        for state in ("shut", "up", "open"):
            png(str(to / f"growth_{n}_{state}.png"), render(draw(state), WAYS["south"]))


def main():
    it = ART / "nestiph"
    growths(it)
    if "growths" in sys.argv:
        return
    stand = Her(it / "rotations/south.png")
    clips = {clip: [Her(it / f"animations/{clip}/south/frame_{f:03}.png") for f in range(FRAMES)] for clip in CLIPS}
    looks = [None, "budding", "swarming", "blooming"]
    drawn = {name: getattr(stand, name)() if name else stand.on for name in looks}
    edge = {"budding": MOSS[6], "swarming": GILL[4], "blooming": PETAL[5]}
    for n, name in enumerate(looks[1:], 1):
        was, at = looks[n - 1], ART / f"nestiph_{name}"
        before, after = drawn[was], drawn[name]
        climb = (lambda p: 232 - stand.part(p)[1]) if name != "blooming" else (lambda p: stand.from_heart(*p))
        far = {p: climb(p) + 34 * noise(p[0] // 4, p[1] // 4, 180 + n) for p in {**before, **after}}
        order = {p: max(0.0, d) / max(far.values()) for p, d in far.items()}
        stand.write(at / "rotations/south.png", after)
        for clip, frames in clips.items():
            for f, body in enumerate(frames):
                body.write(at / f"animations/{clip}/south/frame_{f:03}.png", getattr(body, name)())
        for f in range(FRAMES):
            step = spread(stand, before, after, order, (f + 1) / FRAMES * 1.08, edge[name]) if f < FRAMES - 1 else after
            stand.write(at / f"animations/change/south/frame_{f:03}.png", {p: c for p, c in step.items() if c})
        for f, body in enumerate([stand, *clips["attack"]]):
            now, old = getattr(body, name)(), getattr(body, was)() if was else body.on
            started = lambda p: body.part(p)[1] > 118 + 46 * noise(p[0] // 3, p[1] // 3, 190 + n)
            both = {p: now[p] if p in now and started(p) else c for p, c in old.items()}
            body.write(at / f"animations/showing/south/frame_{f:03}.png", both)


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""The Mire Drowned with its dead climbing out round it (DG-216) and at the bottom of its own water (DG-218), and
one of the Drowned.

    python3 client/scripts/make_mire_looks.py

Writes `bosses/miredrowned_teeming` and `bosses/miredrowned_under`, the water and the hand round a leg with it, as `make_bishop_looks.py` does for the Bishop, and
`fx/words/drowned.png` as `make_penitent.py` does his Penitents.
"""
import colorsys
import math
from make_briarlord_looks import ART, CLEAR, FRAMES, noise, spread
from make_penitent import CX, FOOT, OUT, SIZE, ball, draw, limb, robe, save
from pad_sprites import read_png, write_png

CLIPS = ["attack"]
PALE = [(14, 22, 28), (38, 58, 64), (74, 100, 102), (120, 150, 146), (172, 200, 190), (222, 240, 228)]
FLESH = [(8, 14, 20), (20, 36, 42), (36, 60, 64), (58, 88, 88), (88, 122, 116), (128, 162, 148)]
WEED = [(6, 16, 12), (14, 38, 24), (26, 64, 36), (46, 96, 48), (82, 136, 62)]
RAG = [(10, 12, 18), (22, 28, 36), (38, 48, 56), (58, 72, 78)]
GLOW = [(26, 120, 116), (60, 196, 178), (150, 244, 220), (236, 255, 248)]
ABYSS = [(4, 8, 20), (10, 22, 40), (18, 42, 64), (30, 70, 92), (52, 108, 124), (94, 160, 166)]
LAMP = [(20, 90, 130), (50, 190, 214), (150, 250, 240), (240, 255, 255)]
BOG = [(24, 74, 74), (32, 92, 90), (44, 112, 106), (92, 162, 146), (176, 230, 206)]
WATER = [(30, 92, 100), (74, 158, 158), (160, 226, 214)]


class Bog:
    def __init__(self, path):
        self.w, self.h, self.px = read_png(path)
        self.on = {(x, y): self.at(x, y) for y in range(self.h) for x in range(self.w) if self.px[(y * self.w + x) * 4 + 3] >= CLEAR}
        self.top = min(y for _, y in self.on)
        self.foot = max(y for _, y in self.on)
        self.middle = sum(x for x, _ in self.on) / len(self.on)

    def at(self, x, y):
        i = (y * self.w + x) * 4
        return tuple(self.px[i : i + 3])

    def risen(self, f=0):
        """Everything soft gone the color of deep water, weed off its antlers, and water running out of its eyes."""
        out = {}
        tall = self.foot - self.top
        for (x, y), c in self.on.items():
            v, kind = max(c) / 255, stuff(c)
            low = (y - self.top) / tall
            if kind == "ink":
                out[x, y] = c
            elif kind == "light":
                out[x, y] = tone(GLOW, v)
            elif kind == "moss":
                out[x, y] = tone(WEED, v * 1.5)
            elif kind == "rag":
                out[x, y] = tone(RAG, v * 1.5)
            else:
                out[x, y] = tone(PALE if low < 0.55 and v > 0.62 else FLESH, v * 1.05)
        self.weed(out, f)
        self.weeps(out, f)
        return out

    def under(self, f=0):
        """Down where it lives: black water for flesh, its weed and rags afloat, and a light in its ribs."""
        out = {}
        tall = self.foot - self.top
        heart = (self.middle, self.top + 0.50 * tall)
        for (x, y), c in self.on.items():
            v, kind = max(c) / 255, stuff(c)
            if kind == "ink":
                out[x, y] = c
            elif kind == "light":
                out[x, y] = tone(LAMP, 0.35 + v * 0.7)
            elif kind == "moss":
                out[x, y] = tone(WEED[:4], v * 1.3)
            else:
                near = math.hypot((x - heart[0]) / 26, (y - heart[1]) / 20)
                beat = 0.10 * math.sin(f / FRAMES * 2 * math.pi)
                lit = near < 0.62 + beat + 0.20 * noise(x // 2, y // 2, 75) and kind != "rag" and v > 0.30
                pale = y < self.top + 0.36 * tall and v > 0.60
                out[x, y] = tone(LAMP, v * 0.95) if lit else tone(PALE[:5] if pale else ABYSS, v * 1.05)
        self.afloat(out, f)
        return out

    def afloat(self, out, f):
        """Strands off everything that has an upper edge, all of them reaching for the surface."""
        for x in range(self.w):
            if noise(x // 2, 3, 76) < 0.66:
                continue
            over = [y for (px, y) in self.on if px == x and y < self.top + 110 and (x, y - 1) not in self.on]
            if not over:
                continue
            y0, long = min(over), int(8 + 26 * noise(x // 2, 4, 77))
            for k in range(long):
                sway = round(3.0 * (k / long) * math.sin(k * 0.30 + x * 0.7 - f / FRAMES * 2 * math.pi))
                p = (x + sway, y0 - 1 - k)
                for q in [p, (p[0] + 1, p[1])] if k < 0.65 * long else [p]:
                    if q not in self.on and 0 <= q[0] < self.w and q[1] >= 0:
                        out[q] = LAMP[1] if k == long - 1 and noise(x, 5, 78) > 0.6 else WEED[4 - int(3.4 * k / long)]

    def weed(self, out, f):
        for x in range(self.w):
            if noise(x // 2, 0, 71) < 0.62:
                continue
            under = [y for (px, y) in self.on if px == x and y < self.top + 74 and (x, y + 1) not in self.on]
            if not under:
                continue
            y0, long = min(under), int(5 + 20 * noise(x // 2, 1, 72))
            for k in range(long):
                sway = round(1.4 * (k / long) ** 1.5 * (1 if (f + x // 6) % 8 < 4 else -1))
                p = (x + sway, y0 + 1 + k)
                if p not in self.on:
                    out[p] = WEED[0] if k == long - 1 else WEED[1 + int(3 * noise(x, k // 3, 73))]

    def weeps(self, out, f):
        eyes = [p for p, c in self.on.items() if stuff(c) == "light" and p[1] < self.top + 60]
        for side in (-1, 1):
            eye = [p for p in eyes if (p[0] - self.middle) * side > 0]
            if not eye:
                continue
            x, y = sum(p[0] for p in eye) // len(eye), max(p[1] for p in eye)
            for k in range(1, 30):
                for dx in (0, side):
                    p = (x + dx, y + k)
                    if p in self.on:
                        out[p] = WATER[2] if (k - f) % 8 < 2 else WATER[1 - (dx != 0)]

    def write(self, path, colors):
        out = bytearray(self.px)
        for (x, y), c in colors.items():
            i = (y * self.w + x) * 4
            out[i : i + 4] = bytes((*c, 255)) if c else bytes(4)
        path.parent.mkdir(parents=True, exist_ok=True)
        write_png(path, self.w, self.h, bytes(out))


def stuff(c):
    h, s, v = colorsys.rgb_to_hsv(*(x / 255 for x in c))
    h *= 360
    if v < 0.13:
        return "ink"
    if 90 <= h <= 215 and s > 0.28 and v > 0.40:
        return "light"
    if 52 <= h <= 130 and s > 0.40:
        return "moss"
    return "rag" if v < 0.40 and s > 0.30 else "bone"


def tone(ramp, t):
    return ramp[max(0, min(len(ramp) - 1, int(t * len(ramp))))]


def drowned():
    """Hauling itself out: one arm over the edge, the other after somebody."""
    pool = [(24, 66, 70), (40, 104, 106), (66, 146, 142), (120, 200, 188)]
    eyes = [(ball(CX + d, 88, 2.0, 1.6), GLOW[2:], 0) for d in (-6, 3)]
    crown, hair = (CX - 1, 71), []
    for k, (dx, foot) in enumerate([(-19, 118), (-16, 126), (-13, 112), (-9, 98), (10, 100), (13, 116), (16, 124), (18, 110)]):
        bend = CX - 1 + dx * 0.86
        hair += [(limb(crown[0] + dx * 0.35, crown[1], bend, 86, 3.4, 3.0), WEED, 0.9), (limb(bend, 86, CX - 1 + dx, foot, 3.0, 0.9), WEED, 0.9)]
    claw = lambda x, y, tips: [(limb(x, y, x + dx, y + dy, 2.1, 1.0), PALE[1:5], 0.3) for dx, dy in tips]
    return draw([
        (ball(CX, FOOT - 3, 46, 9), pool, 1.1),
        (robe(CX, 108, FOOT - 3, 20, 15, 0.8), FLESH[1:], 0.7),
        (ball(CX, 108, 27, 11), FLESH[1:], 0.6),
        *[(limb(CX - 11, 117 + 5 * k, CX + 10, 118 + 5 * k, 1.2, 1.0), FLESH[:2], 0) for k in range(3)],
        (limb(CX + 23, 107, CX + 38, 88, 6.0, 4.6), FLESH[1:], 0.5),
        (limb(CX + 38, 88, CX + 46, 62, 4.6, 3.0), FLESH[2:], 0.5),
        (ball(CX + 46.5, 58, 4.4, 5), PALE[1:5], 0.3),
        *claw(CX + 46, 56, [(-7, -7), (-3, -12), (2, -13), (7, -9), (8, -2)]),
        (limb(CX - 23, 108, CX - 40, 104, 6.0, 5.0), FLESH[1:], 0.5),
        (limb(CX - 40, 104, CX - 45, 129, 5.0, 3.4), FLESH[2:], 0.5),
        (ball(CX - 46, 133, 5.4, 3.8), PALE[1:5], 0.3),
        *claw(CX - 46, 133, [(-9, 2), (-6, 5), (0, 6), (6, 5)]),
        *hair[:8],
        (ball(CX - 1, 85, 13, 16), PALE[1:], 0.45),
        (ball(CX - 8, 93, 4, 5), FLESH[1:3], 0),
        (ball(CX + 7, 93, 4, 5), FLESH[1:3], 0),
        (ball(CX - 6, 87, 4.6, 4.6), RAG[:1], 0),
        (ball(CX + 4, 87, 4.6, 4.6), RAG[:1], 0),
        (ball(CX - 1, 98.5, 3.6, 5), RAG[:1], 0),
        *eyes,
        *hair[8:],
        (ball(CX - 1, 71, 12, 5), WEED, 0.9),
        (limb(CX - 3, 70, CX - 5, 92, 2.6, 0.9), WEED, 0.9),
        (ball(CX, FOOT - 1, 30, 4.4), pool[1:], 1.1),
    ])


def water():
    """A tile of it, four world units across."""
    n = 128
    out = bytearray()
    for y in range(n):
        for x in range(n):
            a, b = 2 * math.pi * x / n, 2 * math.pi * y / n
            bend = 0.9 * math.sin(2 * a + 1.3) + 0.5 * math.sin(5 * a + 2 * b)
            v = 0.55 * math.sin(6 * b + bend) + 0.45 * math.sin(11 * b - 1.4 * bend + 3 * math.sin(a + 0.7))
            v += 0.5 * math.sin(3 * a + 2.0 * math.sin(4 * b)) * math.sin(2 * b + 0.4)
            k = 4 if v > 1.14 else 3 if v > 0.86 else 2 if v > 0.30 else 1 if v > -0.55 else 0
            out += bytes((*BOG[k], (224, 226, 230, 238, 246)[k]))
    write_png(ART / "miredrowned_teeming/water.png", n, n, bytes(out))


GRIP = 24


def hand():
    """Out of the water, and round somebody's leg."""
    x, y = CX, FOOT
    whole = draw([
        (ball(x, y - 2.5, 11, 3.4), WATER, 0.9),
        (limb(x + 3, y - 3, x + 1.5, y - 10, 3.0, 2.4), FLESH[2:], 0.4),
        (ball(x + 1, y - 11.5, 4.4, 3.4), PALE[1:5], 0.3),
        *[(limb(x - 2.5 + 2.4 * k, y - 13, x - 6 + 3.2 * k, y - 18.5 + abs(k - 1.5), 1.3, 1.0), PALE[2:], 0.2) for k in range(4)],
        (limb(x + 4.5, y - 11, x + 8.5, y - 14, 1.4, 1.0), PALE[2:], 0.2),
        (ball(x, y - 1.6, 7, 1.7), WATER[1:], 1.0),
    ])
    left, top = int(CX) - GRIP // 2, FOOT + 1 - GRIP
    return {(px - left, py - top): c for (px, py), c in whole.items() if 0 <= px - left < GRIP and 0 <= py - top < GRIP}


def look(name, stand, clips, before, after, glow, early):
    """How it stands and strikes, the change from `before`, and `before` with this one coming through."""
    at = ART / f"miredrowned_{name}"
    was, now = before(stand, 0), after(stand, 0)
    # The water takes it from the feet up.
    order = {(x, y): (stand.foot - y) / (stand.foot - stand.top) * 0.9 + 0.1 * noise(x // 2, y // 3, 4) for x, y in set(was) | set(now)}
    stand.write(at / "rotations/south.png", now)
    for clip, drawn in clips.items():
        for f, body in enumerate(drawn):
            body.write(at / f"animations/{clip}/south/frame_{f:03}.png", after(body, f))
    for f in range(FRAMES):
        stand.write(at / f"animations/change/south/frame_{f:03}.png", spread(stand, was, now, order, (f + 1) / FRAMES * 1.08, glow))
    for f, body in enumerate([stand, *clips["attack"]]):
        old, new = before(body, f), after(body, f)
        line = body.foot - 0.30 * (body.foot - body.top)
        both = {p: new.get(p) if early(body, p, line) else old.get(p) for p in set(old) | set(new)}
        body.write(at / f"animations/showing/south/frame_{f:03}.png", {p: c for p, c in both.items() if c})


def main():
    it = ART / "miredrowned"
    stand = Bog(it / "rotations/south.png")
    clips = {clip: [Bog(it / f"animations/{clip}/south/frame_{f:03}.png") for f in range(FRAMES)] for clip in CLIPS}
    eyes = lambda body, p: p in body.on and stuff(body.on[p]) == "light"
    look("teeming", stand, clips, lambda b, f: b.on, Bog.risen, GLOW[2], lambda b, p, line: p[1] > line or eyes(b, p))
    look("under", stand, clips, Bog.risen, Bog.under, LAMP[2], lambda b, p, line: p[1] > line or eyes(b, p))
    save(OUT / "drowned.png", SIZE, drowned())
    save(ART / "miredrowned_teeming/hand.png", GRIP, hand())
    water()


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Draw the slimes that live on the All-Father's floor (DG-89): the Shepherd, the Learner and the
Full One.

Regenerate:  python3 client/scripts/make_gathering.py
"""
import os

import numpy as np

import make_slimeling as small
from make_headstone import FOOT, SIZE, X, Y, grow, png

CX, OUTLINE, FRAMES, WAYS = small.CX, small.OUTLINE, small.FRAMES, small.WAYS

SHEPHERD = [(24, 40, 40), (38, 64, 58), (58, 94, 78), (92, 134, 104), (156, 192, 146)]
FULL = [(70, 30, 44), (112, 52, 64), (164, 86, 92), (212, 134, 130), (248, 196, 180)]
# Clear, and the game dyes it with whatever hurt it last (`battle::learned_hue`).
LEARNER = [(52, 56, 74), (84, 90, 112), (124, 132, 156), (172, 180, 200), (226, 232, 242)]


class Body:
    """A slime of any size, and somewhere to draw on it."""

    def __init__(self, ramp, rx, ry, wide=1.0, tall=1.0, lift=0.0, lean=0.0, clear=0.0):
        self.img = np.zeros((SIZE, SIZE, 4), np.uint8)
        self.ramp, self.rx, self.ry = ramp, rx * wide, ry * tall
        self.foot = FOOT - lift
        self.cy = self.foot - self.ry * 0.82
        self.x = X - CX - lean * np.clip((self.foot - Y) / (2 * self.ry), 0, 1.2)
        self.y = Y - self.cy
        u, v = self.x / self.rx, self.y / self.ry
        d = np.sqrt((u / (1 + 0.14 * np.clip(v, 0, 1) * (lift < 2))) ** 2 + v**2)
        self.body = (d <= 1.0) & (Y <= self.foot)
        tone = 2.4 - u * 1.0 - v * 1.6 - np.clip(d - 0.76, 0, 1) * 4.4
        tone += 1.9 * np.exp(-(((u - 0.36) / 0.40) ** 2 + ((v - 0.54) / 0.22) ** 2))
        tone -= clear * np.exp(-((d / 0.66) ** 4))
        self.put(self.body, np.array(ramp, np.uint8)[np.clip(np.round(tone), 0, 4).astype(int)])

    def put(self, where, colour):
        rgb = np.broadcast_to(np.array(colour, np.uint8), (SIZE, SIZE, 3))
        self.img[where, :3], self.img[where, 3] = rgb[where], 255

    def oval(self, cx, cy, rx, ry, colour):
        self.put(self.body & (((self.x - cx) / rx) ** 2 + ((self.y - cy) / ry) ** 2 <= 1.0), colour)

    def child(self, cx, cy, r, ramp, eyes=True, over=False):
        """A little one inside it, or sat on it."""
        d = np.sqrt((self.x - cx) ** 2 + ((self.y - cy) * 1.08) ** 2)
        clip = np.ones_like(self.body) if over else self.body
        self.put(clip & (d <= r + 1.2), OUTLINE if over else self.ramp[0])
        for n, k in ((1, 1.0), (2, 0.82), (3, 0.5)):
            off = np.sqrt((self.x - cx + (n - 1) * 0.9) ** 2 + ((self.y - cy + (n - 1) * 0.9) * 1.08) ** 2)
            self.put(clip & (d <= r) & (off <= r * k), ramp[n])
        self.put(clip & (np.abs(self.x - cx + r * 0.45) <= 0.9) & (np.abs(self.y - cy + r * 0.5) <= 0.9), (255, 255, 255))
        if eyes:
            for side in (-1, 1):
                self.put(clip & (np.abs(self.x - cx - side * r * 0.36) <= 0.9) & (np.abs(self.y - cy - 0.5) <= 1.4), OUTLINE)

    def shine(self):
        big = self.rx > 34
        u, v = self.x + self.rx * (0.60 if big else 0.46), self.y + self.ry * (0.60 if big else 0.56)
        long, thick = (0.17, 0.075) if big else (0.27, 0.10)
        bar = ((u * 0.8 - v * 0.6) / (self.rx * long)) ** 2 + ((v * 0.8 + u * 0.6) / (self.rx * thick)) ** 2 <= 1.0
        self.put(self.body & bar, (255, 255, 255))
        self.oval(-self.rx * 0.72, -self.ry * 0.12, self.rx * 0.07 + 0.6, self.rx * 0.07 + 0.6, self.ramp[4])

    def done(self):
        solid = self.img[..., 3] > 0
        self.put(grow(solid) & ~solid, OUTLINE)
        return self.img


def eyes(b, way, apart, size, height, lid=0.0, blink=False):
    dx, dy = way
    if dy <= -0.5:
        return
    for side in (-1, 1):
        if abs(dx) > 0.9 and side == np.sign(-dx):
            continue
        ex, ey = dx * b.rx * 0.52 + side * apart * (1 - 0.5 * abs(dx)), height
        if blink:
            b.put(b.body & (np.abs(b.x - ex) <= size) & (np.abs(b.y - ey) < 0.9), OUTLINE)
            continue
        b.oval(ex, ey, size, size * 1.35, OUTLINE)
        b.put(b.body & (np.abs(b.x - ex + size * 0.3) <= size * 0.32) & (np.abs(b.y - ey + size * 0.5) <= size * 0.34), (255, 255, 255))
        if lid:
            b.put(b.body & (np.abs(b.x - ex) <= size + 1) & (b.y >= ey - size * 1.6) & (b.y <= ey - size * 1.6 + size * lid), b.ramp[1])


def shepherd(way, w=1.0, t=1.0, up=0, lean=0.0, blink=False, gape=0.0):
    b = Body(SHEPHERD, 45, 38, w, t, up, lean, clear=1.5)
    dx, dy = way
    kin = small.COLOURS
    b.child(-dx * 8 + 15, 11 + up * 0.4, 8.5, kin["slimeling_teal"], eyes=False)
    b.child(-dx * 8 - 17, 13 - up * 0.3, 7.5, kin["slimeling_violet"], eyes=False)
    b.child(-dx * 8 + 1, 19, 6.5, kin["slimeling_red"], eyes=False)
    eyes(b, way, 13, 4.6, -6 - 2 * dy, lid=1.1, blink=blink)
    if gape and dy > 0:
        b.oval(0, 7, 14 * gape, 9 * gape, OUTLINE)
        b.oval(0, 10, 9 * gape, 5 * gape, b.ramp[1])
    b.shine()
    b.child(-9 - dx * 5, -b.ry - 5, 8.5, kin["slimeling_green"], eyes=dy > -0.5, over=True)
    b.child(10 - dx * 5, -b.ry - 3.5, 7.5, kin["slimeling_blue"], eyes=dy > -0.5, over=True)
    return b.done()


def learner(way, w=1.0, t=1.0, up=0, lean=0.0, blink=False, gape=0.0):
    ramp = LEARNER
    b = Body(ramp, 27, 30, w, t, up, lean, clear=0.5)
    dx, dy = way
    r = np.sqrt((b.x / b.rx) ** 2 + (b.y / b.ry) ** 2)
    for at in (0.60, 0.84):
        b.put(b.body & (np.abs(r - at) < 0.028) & (b.y > -b.ry * 0.3), b.ramp[4])
    if dy > -0.5:
        ex, ey = dx * 13, -3 - 2 * dy
        wide = 1 - 0.42 * abs(dx)
        if blink:
            b.put(b.body & (np.abs(b.x - ex) <= 11 * wide) & (np.abs(b.y - ey) < 1.1), OUTLINE)
        else:
            k = 1 + 0.22 * gape
            b.oval(ex, ey, 13 * wide * k, 12 * k, OUTLINE)
            b.oval(ex, ey, 11.4 * wide * k, 10.4 * k, (240, 240, 232))
            b.oval(ex + dx * 2.5, ey + 0.5, 7.4 * wide, 7.6, ramp[1])
            b.oval(ex + dx * 2.5, ey + 0.5, 5.6 * wide, 5.8, ramp[3])
            b.oval(ex + dx * 3, ey + 0.5, 3.0 * wide, 3.2 + 1.6 * gape, OUTLINE)
            b.oval(ex + dx * 2.5 - 3, ey - 3, 1.7, 1.7, (255, 255, 255))
    else:
        b.oval(0, 1, 8, 8, b.ramp[3])
        b.oval(0, 1, 5, 5, b.ramp[4])
    b.shine()
    return b.done()


WOOD, IRON, GOLD = [(66, 38, 26), (112, 68, 40), (152, 98, 56)], (64, 62, 76), (240, 196, 84)


def full_one(way, w=1.0, t=1.0, up=0, lean=0.0, blink=False, gape=0.0):
    b = Body(FULL, 39, 37, w, t, up, lean, clear=2.2)
    dx, dy = way
    cx, cy = -dx * 6, 9 + up * 0.35
    u, v = b.x - cx + b.y * 0.12, b.y - cy - b.x * 0.10
    box = (np.abs(u) <= 17) & (np.abs(v) <= 11.5)
    b.put(b.body & (np.abs(u) <= 18.4) & (np.abs(v) <= 12.9), OUTLINE)
    b.put(b.body & box, WOOD[1])
    b.put(b.body & box & (v < -3), WOOD[2])
    b.put(b.body & box & (np.mod(np.floor(v), 5) == 0), WOOD[0])
    b.put(b.body & box & ((np.abs(np.abs(u) - 12) <= 1.6) | (np.abs(v + 3) <= 1.0)), IRON)
    b.put(b.body & (np.abs(u) <= 3) & (np.abs(v + 1.5) <= 3.4), GOLD)
    b.put(b.body & (np.abs(u) <= 0.9) & (np.abs(v + 1.0) <= 1.4), OUTLINE)
    eyes(b, way, 11, 3.6, -15 - dy, blink=blink)
    if dy > -0.5:
        b.oval(dx * 20, -7, 2.4 + 5 * gape, 1.6 + 3 * gape, OUTLINE)
    b.shine()
    return b.done()


def waddle(f):
    return [(1.00, 1.00, 0), (1.05, 0.95, 0), (1.09, 0.90, 0), (1.02, 0.99, 0),
            (0.96, 1.06, 1), (0.98, 1.04, 1), (1.02, 0.98, 0), (1.05, 0.94, 0)][f]


def sets():
    yield "learner", learner, small.crawl
    yield "shepherd", shepherd, waddle
    yield "full_one", full_one, waddle


def main(root=small.ROOT):
    for name, draw, gait in sets():
        def write(rel, img):
            path = os.path.join(root, name, rel)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            png(path, img)

        for way, d in WAYS.items():
            write(f"rotations/{way}.png", draw(d))
            for f in range(FRAMES):
                w, t, up = gait(f)
                write(f"animations/walk/{way}/frame_{f:03d}.png", draw(d, w, t, up, d[0] * (4 if up else -2), f == 2))
        for f in range(FRAMES):
            w, t, up, g = small.lunge(f)
            write(f"animations/attack/south/frame_{f:03d}.png", draw(WAYS["south"], w, t, up, gape=g))


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Draw the small slimes the All-Father is a heap of (DG-87), one set a colour.

Canvas, footing and PNG writer are make_headstone.py's, so they stand beside the other creature
sheets with no numbers of their own. Needs only numpy.

Regenerate:  python3 client/scripts/make_slimeling.py
Writes assets/creatures/slimeling*/ (eight ways, a hop, and a lunge drawn once).
"""
import os

import numpy as np

from make_headstone import FOOT, SIZE, X, Y, grow, png

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../crates/meld-client/assets/creatures")
CX = 92
OUTLINE = (22, 16, 32)
FRAMES = 8

# Darkest to lightest. The gold one is the one that goes home, and the one that follows you.
COLOURS = {
    "slimeling_green": [(26, 58, 58), (48, 96, 76), (78, 138, 82), (106, 174, 93), (166, 218, 146)],
    "slimeling_blue": [(34, 42, 82), (54, 68, 128), (78, 102, 172), (102, 142, 208), (160, 198, 232)],
    "slimeling_red": [(74, 32, 58), (122, 52, 76), (174, 76, 90), (219, 106, 107), (240, 166, 152)],
    "slimeling_violet": [(58, 34, 92), (92, 54, 134), (134, 80, 176), (176, 110, 208), (216, 164, 232)],
    "slimeling": [(92, 54, 44), (146, 88, 54), (198, 132, 68), (230, 176, 80), (248, 220, 140)],
    "slimeling_teal": [(26, 52, 74), (44, 88, 110), (66, 126, 144), (98, 168, 178), (158, 214, 214)],
}
CORES = {
    "slimeling_green": (206, 255, 150),
    "slimeling_blue": (160, 240, 255),
    "slimeling_red": (255, 190, 130),
    "slimeling_violet": (255, 176, 255),
    "slimeling": (255, 250, 190),
    "slimeling_teal": (196, 255, 226),
}
WAYS = {
    "south": (0.0, 1.0), "south-east": (0.7, 0.7), "east": (1.0, 0.0), "north-east": (0.7, -0.7),
    "north": (0.0, -1.0), "north-west": (-0.7, -0.7), "west": (-1.0, 0.0), "south-west": (-0.7, 0.7),
}


def slime(ramp, core, way, wide=1.0, tall=1.0, lift=0.0, lean=0.0, blink=False, gape=0.0):
    img = np.zeros((SIZE, SIZE, 4), np.uint8)
    rx, ry = 21.0 * wide, 19.0 * tall
    foot = FOOT - lift
    cy = foot - ry * 0.80
    x = X - CX - lean * np.clip((foot - Y) / (2 * ry), 0, 1.2)
    y = Y - cy
    sag = 1.0 + 0.16 * np.clip(y / ry, 0, 1) * (1.0 if lift < 2 else 0.2)
    d = np.sqrt((x / (rx * sag)) ** 2 + (y / ry) ** 2)
    body = (d <= 1.0) & (Y <= foot)
    tone = 2.5 - (x / rx) * 1.0 - (y / ry) * 1.7 - np.clip(d - 0.72, 0, 1) * 3.4
    tone += 2.2 * np.exp(-(((x / rx - 0.34) / 0.42) ** 2 + ((y / ry - 0.52) / 0.24) ** 2))
    step = np.clip(np.round(tone), 0, 4).astype(int)
    for i, c in enumerate(ramp):
        img[body & (step == i)] = (*c, 255)

    dx, dy = way
    kx, ky = -dx * 3.0, (1.5 if dy > 0 else -1.0)
    k = np.sqrt((x - kx) ** 2 + ((y - ky) * 1.1) ** 2)
    if dy < 0.5:
        img[body & (k <= 6.6)] = (*ramp[3], 255)
        img[body & (k <= 4.4)] = (*ramp[4], 255)
        img[body & (k <= 2.6)] = (*core, 255)
    else:
        img[body & (np.abs(k - 8.6) <= 0.9) & (y > ky)] = (*ramp[4], 255)

    if dy > -0.5:
        for side in (-1, 1):
            ex = dx * 12.0 + side * 6.4 * (1.0 - 0.55 * abs(dx))
            if abs(dx) > 0.9 and side == np.sign(-dx):
                continue
            ey = 0.5 - 1.5 * dy
            if blink:
                img[body & (np.abs(x - ex) <= 2.6) & (np.abs(y - ey - 1) < 0.9)] = (*OUTLINE, 255)
                continue
            eye = ((x - ex) / 3.0) ** 2 + ((y - ey) / 4.3) ** 2 <= 1.0
            img[body & eye] = (*OUTLINE, 255)
            img[body & (np.abs(x - ex + 0.8) <= 1.0) & (np.abs(y - ey + 1.8) <= 1.0)] = (255, 255, 255, 255)
        if gape > 0:
            m = ((x - dx * 12.0) / (4.6 * gape)) ** 2 + ((y - 8.5) / (4.2 * gape)) ** 2 <= 1.0
            img[body & m] = (*OUTLINE, 255)
            img[body & m & (y > 9.5)] = (*ramp[1], 255)

    shine = (((x + rx * 0.42) * 0.8 + (y + ry * 0.52) * 0.6) / 6.2) ** 2 + (
        ((y + ry * 0.52) * 0.8 - (x + rx * 0.42) * 0.6) / 2.5
    ) ** 2 <= 1.0
    img[body & shine] = (255, 255, 255, 255)
    dot = (x + rx * 0.66) ** 2 + (y + ry * 0.12) ** 2 <= 2.4
    img[body & dot] = (*ramp[4], 255)

    img[grow(body) & ~body] = (*OUTLINE, 255)
    return img


def crawl(f):
    """It gathers itself, goes, and lands: (wide, tall, lift)."""
    return [
        (1.00, 1.00, 0), (1.12, 0.86, 0), (1.18, 0.78, 0), (0.94, 1.10, 1),
        (0.86, 1.20, 4), (0.90, 1.14, 4), (1.02, 1.00, 1), (1.12, 0.88, 0),
    ][f]


def lunge(f):
    return [
        (1.00, 1.00, 0, 0.0), (1.14, 0.84, 0, 0.0), (1.24, 0.70, 0, 0.2), (0.88, 1.22, 5, 1.0),
        (0.96, 1.16, 8, 1.3), (1.16, 0.90, 3, 1.1), (1.22, 0.76, 0, 0.5), (1.06, 0.94, 0, 0.0),
    ][f]


def crack():
    """Where one goes through the floor: a split just wide enough, and what it leaves on the edge."""
    n = 84
    y, x = np.mgrid[0:n, 0:n] - (n - 1) / 2.0
    img, glow = np.zeros((n, n, 4), np.uint8), np.zeros((n, n, 4), np.uint8)
    along = x * 0.94 + y * 0.34
    across = -x * 0.34 + y * 0.94
    bend = 3.6 * np.sin(along * 0.17) + 1.9 * np.sin(along * 0.41 + 1.3) + np.where(np.floor(along / 5) % 2 == 0, 1.0, -1.0)
    wide = 8.6 * np.clip(1 - (np.abs(along) / 37.0) ** 1.7, 0, 1) + 1.3 * np.sin(along * 0.9)
    d = np.abs(across - bend)
    inside = (d < wide) & (np.abs(along) < 37)
    for k, (cx, cy, dx, dy, long) in enumerate([(-15, -4, -0.5, -0.9, 15), (12, 5, 0.35, 0.95, 17), (20, 1, 0.8, -0.6, 12), (-24, 2, -0.6, 0.8, 11)]):
        t = (x - cx) * dx + (y - cy) * dy
        off = np.abs(-(x - cx) * dy + (y - cy) * dx + 1.4 * np.sin(t * 0.7 + k))
        inside |= (t > 0) & (t < long) & (off < 2.0 * (1 - t / long) + 0.5)
    lip = inside.copy()
    for _ in range(2):
        lip |= np.roll(lip, 1, 0) | np.roll(lip, -1, 0) | np.roll(lip, 1, 1) | np.roll(lip, -1, 1)
    lip &= ~inside
    img[lip] = (74, 68, 82, 255)
    img[lip & np.roll(inside, -2, axis=0)] = (126, 118, 132, 255)
    img[inside] = (16, 10, 20, 255)
    img[inside & (d < wide * 0.55)] = (6, 3, 9, 255)
    ramp, wet = COLOURS["slimeling"], np.zeros((n, n), bool)
    for cx, cy, rx, ry in [(-9, 9, 7, 3.4), (3, 11, 5, 2.6), (14, -6, 5.5, 2.6), (-2, -8, 4, 2.0), (25, 11, 2.4, 1.4), (-22, 13, 2.0, 1.2)]:
        wet |= ((x - cx) / rx) ** 2 + ((y - cy) / ry) ** 2 <= 1
    for cx, long in [(-9, 9), (3, 7), (14, 6)]:
        wet |= (np.abs(x - cx) <= 1.3) & (np.abs(across - bend) < wide + 3) & (np.abs(y) < long)
    img[wet] = (*ramp[1], 255)
    img[wet & ~np.roll(wet, 1, axis=0)] = (*ramp[3], 255)
    img[wet & np.roll(wet, 1, axis=0) & ~np.roll(wet, 2, axis=0)] = (*ramp[2], 255)
    glow[..., 3] = 255
    glow[wet] = (*(int(c * 0.35) for c in ramp[2]), 255)
    glow[inside & ~wet & (d < wide * 0.34)] = (58, 40, 10, 255)
    out = os.path.join(ROOT, "../fx/delve")
    png(os.path.join(out, "crack.png"), img)
    png(os.path.join(out, "crack_glow.png"), glow)


def main():
    crack()
    n = 0
    for name, ramp in COLOURS.items():
        base, core = os.path.join(ROOT, name), CORES[name]

        def write(rel, img):
            path = os.path.join(base, rel)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            png(path, img)

        for way, d in WAYS.items():
            write(f"rotations/{way}.png", slime(ramp, core, d))
            for f in range(FRAMES):
                w, t, up = crawl(f)
                img = slime(ramp, core, d, w, t, up, lean=d[0] * (3 if up else -2), blink=f == 2)
                write(f"animations/walk/{way}/frame_{f:03d}.png", img)
                n += 1
        for f in range(FRAMES):
            w, t, up, g = lunge(f)
            write(f"animations/attack/south/frame_{f:03d}.png", slime(ramp, core, WAYS["south"], w, t, up, gape=g))
    print(f"{len(COLOURS)} colours, {n} walking frames")


if __name__ == "__main__":
    main()

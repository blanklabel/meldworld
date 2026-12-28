#!/usr/bin/env python3
"""Draw the three who wait at Slake's table (DG-97): the Waiter, the Chair and the Guest.

Built as `make_railway.py` builds its three, of solids seen from a little above.

Regenerate:  python3 client/scripts/make_banquet.py
"""
import math
import os
from multiprocessing import Pool

import numpy as np

from make_headstone import png
from make_railway import Scene, ball, box, capsule, cone, oval, render, ring
from make_slimeling import FRAMES, ROOT, WAYS

VELVET = [(52, 8, 22), (96, 14, 32), (146, 24, 44), (192, 44, 58), (232, 92, 88)]
GOLD = [(82, 46, 18), (142, 88, 28), (204, 142, 44), (244, 196, 82), (255, 238, 164)]
SILVER = [(60, 62, 82), (108, 114, 138), (160, 168, 190), (208, 214, 230), (250, 252, 255)]
BLACK = [(16, 12, 20), (28, 22, 34), (44, 36, 52), (64, 54, 74), (92, 80, 102)]
LINEN = [(128, 110, 118), (170, 152, 150), (208, 194, 184), (236, 226, 212), (255, 250, 240)]
MASK = [(150, 124, 116), (190, 164, 150), (224, 202, 184), (246, 230, 212), (255, 250, 238)]
FLESH = [(98, 44, 52), (148, 78, 74), (196, 122, 102), (228, 164, 132), (250, 206, 170)]
ROAST = [(58, 24, 14), (102, 46, 20), (156, 80, 30), (204, 124, 52), (240, 180, 96)]
GRAPE = [(34, 14, 52), (62, 26, 88), (98, 46, 128), (142, 82, 172), (200, 146, 220)]
LEAF = [(18, 44, 22), (34, 76, 32), (62, 116, 46), (106, 158, 66), (168, 206, 108)]
MAW = (58, 6, 20)
TOOTH = (255, 244, 214)
EYE = (255, 206, 72)
WINE = (186, 16, 52)


def waiter(step=0.0, bob=0.0, lift=0.0, throw=0.0, lean=0.0, open_=0.0):
    s = Scene()
    for side in (-1, 1):
        swing, up = step * side * 7, max(0.0, step * side) * 3
        s.add(capsule((side * 4.5, 32, 0), (side * 4.8, 5 + up, swing), 3.0, 2.3), BLACK)
        s.add(oval((side * 4.8, 2.6 + up, swing + 3), (3.2, 2.6, 6.5)), GOLD)
    y, z = bob, lean * 7
    s.add(capsule((0, 34 + y, 0), (0, 58 + y, z * 0.6), 8.0, 10.0), VELVET)
    s.add(oval((0, 48 + y, 5.4 + z * 0.4), (5.0, 11, 5.4)), LINEN)
    for k in range(4):
        s.add(ball((0, 40 + 5 * k + y, 10.6 + z * 0.4 - abs(k - 1.5) * 0.5), 1.3), GOLD)
    for side in (-1, 1):
        s.add(capsule((side * 5, 36 + y, -5), (side * 8, 13 + y, -11 - step * side * 3), 5.0, 1.6), VELVET)
        s.add(ball((side * 11.5, 61 + y, z * 0.6), 4.6), GOLD)
        s.add(capsule((side * 4.0, 64 + y, z * 0.7 + 1), (side * 8.5, 73 + y, z - 3), 2.4, 1.0), GOLD)
    head = (0, 77 + y, z)
    s.add(capsule((0, 62 + y, z * 0.6), (0, 72 + y, z), 3.4), LINEN)
    s.add(oval(head, (7.6, 9.6, 7.6)), BLACK)
    s.add(oval((0, 76.5 + y, z + 3.2), (6.6, 8.8, 5.6)), MASK)
    for side in (-1, 1):
        s.add(capsule((side * 4.6, 80 + y, z + 8.0), (side * 1.8, 79 + y, z + 9.0), 1.0), MAW, flat=True)
        s.add(capsule((side * 4.6, 74.6 + y, z + 7.6), (0, 71.6 + y, z + 8.8), 1.0), MAW, flat=True)
        s.add(capsule((side * 4, 85 + y, z - 1), (side * 10, 92 + y, z - 3), 2.2, 0.6), GOLD)
    s.add(capsule((-11.5, 60 + y, z * 0.6), (-13.5, 47 + y, -3), 3.2), VELVET)
    s.add(capsule((-13.5, 47 + y, -3), (-5, 43 + y, -9), 2.8), VELVET)
    tray = np.array([13.0 - throw * 4, 57 + y + lift * 22 - throw * 12, 15 + z + throw * 15])
    s.add(capsule((11.5, 60 + y, z * 0.6), (17, 50 + y + lift * 12, 5 + throw * 6), 3.2), VELVET)
    s.add(capsule((17, 50 + y + lift * 12, 5 + throw * 6), tray - (0, 4, 0), 2.8), VELVET)
    s.add(ball(tray - (0, 4, 0), 3.6), LINEN)
    s.add(cone(tray[1] - 1.5, tray[1] + 1.5, 15.5, 17.0, x=tray[0], z=tray[2]), SILVER)
    s.add(ring(tray + (0, 1.2, 0), 16.4, 1.3, (0, 1, 0)), GOLD)
    if open_ > 0:
        s.add(oval(tray + (0, 6, 0), (9.5, 7.5, 9.5)), ROAST)
        for k in range(6):
            a = k / 6 * math.tau
            s.add(ball(tray + (math.sin(a) * 11.0, 4.0, math.cos(a) * 11.0), 3.2), [GRAPE, LEAF, VELVET][k % 3])
    dome = tray + (open_ * 10, 1.5 + open_ * 15, open_ * 6)
    flat = float(dome[1])
    s.add(lambda p: np.maximum(oval(dome, (13.5, 14.5, 13.5))(p), flat - p[:, 1]), SILVER)
    s.add(cone(flat, flat + 2.6, 14.0, 13.8, x=dome[0], z=dome[2]), GOLD)
    s.add(ball(dome + (0, 16, 0), 2.8), GOLD)
    return s


def chair(step=0.0, bob=0.0, snap=0.0, gape=0.0, lean=0.0, awake=False):
    """Only a chair, until it is `awake`."""
    s = Scene()
    for sx in (-1, 1):
        for sz in (-1, 1):
            up = max(0.0, step * sx * sz) * 5
            foot = (sx * 18, 3 + up, sz * 13 + step * sx * sz * 3 + 2)
            s.add(capsule((sx * 15, 20 + bob, sz * 11), (sx * 20, 12 + up, sz * 14), 3.6, 3.0), GOLD)
            s.add(capsule((sx * 20, 12 + up, sz * 14), foot, 3.0, 2.4), GOLD)
            s.add(ball(foot, 4.0), GOLD)
            for k in (-1, 0, 1):
                s.add(capsule((foot[0] + k * 2.4, 2 + up, foot[2] + 2), (foot[0] + k * 3.2, 1.2 + up, foot[2] + 6), 1.4, 0.7), GOLD)
    y = bob
    tuft = lambda q: 1.7 * (((np.round((q[:, 0] + q[:, 1]) / 9) * 9 - q[:, 0] - q[:, 1]) ** 2 < 1.4) | ((np.round((q[:, 0] - q[:, 1]) / 9) * 9 - q[:, 0] + q[:, 1]) ** 2 < 1.4))
    s.add(box((0, 21 + y, 0), (21, 4.5, 17), 3), GOLD)
    s.add(box((0, 28 + y, 2), (18, 5.5, 16), 5), VELVET)
    z = -13 + lean * 9
    s.add(box((0, 58 + y, z), (20.5, 29, 5.5), 5), GOLD)
    s.add(box((0, 58 + y, z + 3.0), (17, 25, 5.0), 4.5), VELVET, band=tuft)
    if awake:
        s.add(oval((0, 48 + y, z + 7.0), (13.5, 5.0 + gape * 8, 3.6)), MAW, flat=True)
        for k in range(7):
            x = -10.8 + 3.6 * k
            edge = (5.0 + gape * 8) * math.sqrt(max(0.05, 1 - (x / 13.5) ** 2))
            for up in (-1, 1):
                root = (x, 48 + y + up * edge, z + 9.4)
                s.add(capsule(root, (x * 0.96, 48 + y + up * edge * (0.45 if gape > 0.2 else 0.1), z + 11.4), 1.9, 0.5), TOOTH, flat=True)
    for side in (-1, 1):
        if awake:
            s.add(ball((side * 8, 68 + y, z + 8.0), 3.4), EYE, flat=True)
            s.add(ball((side * 7.4, 67.6 + y, z + 11.0), 1.4), MAW, flat=True)
            s.add(capsule((side * 13, 74 + y, z + 7.5), (side * 4, 70.6 + y, z + 9.4), 1.7), GOLD)
        s.add(capsule((side * 12, 86 + y, z), (side * 21, 98 + y, z - 1), 4.0, 1.0), GOLD)
        s.add(ball((side * 20, 86 + y, z), 4.2), GOLD)
        elbow = (side * 23, 43 + y, -2)
        hand = (side * (22 - snap * 16), 42 + y + snap * 6, 17 + snap * 9)
        s.add(capsule((side * 20, 45 + y, z + 4), elbow, 4.4), VELVET)
        s.add(capsule(elbow, hand, 4.6, 4.0), VELVET)
        s.add(capsule((side * 21, 24 + y, 10), (side * 22.5, 40 + y, 9), 2.6), GOLD)
        s.add(ball(hand, 5.0), GOLD)
        for k in (-1, 0, 1):
            s.add(capsule((hand[0] + k * 2.6, hand[1], hand[2] + 3), (hand[0] + k * 3.0 - side * snap * 3, hand[1] - 4, hand[2] + 8), 1.7, 0.8), GOLD)
    s.add(oval((0, 88 + y, z), (10, 6, 5)), GOLD)
    s.add(ball((0, 89 + y, z + 4.6), 3.6), WINE, flat=True)
    return s


def guest(step=0.0, bob=0.0, swell=1.0, bite=0.0, slam=0.0, lean=0.0):
    s = Scene()
    for side in (-1, 1):
        up = max(0.0, step * side) * 4
        s.add(capsule((side * 13, 17, 2), (side * 15, 6 + up, 3 + step * side * 6), 7.5, 5.5), BLACK)
        s.add(oval((side * 15, 3.4 + up, 7 + step * side * 6), (5.4, 3.4, 8.5)), GOLD)
    y, r, roll = bob, 25.0 * swell, step * 2.0
    s.add(oval((roll, 36 + y, lean * 3), (r + 1.5, 25 * swell, r)), VELVET, band=lambda q: 1.5 * (np.abs(q[:, 0]) % 9 < 1.3))
    s.add(oval((roll, 32 + y, lean * 3 + 5), (r * 0.62, 17 * swell, r * 0.90)), LINEN)
    for k in range(4):
        up = 20 + 8 * k
        s.add(ball((roll, up + y, lean * 3 + 5 + r * 0.90 * math.sqrt(max(0.0, 1 - ((up - 32) / (17 * swell)) ** 2))), 2.2), GOLD)
    s.add(ring((roll, 24 + y, lean * 3), r * 0.93, 2.6, (0, 1, 0.12)), GOLD)
    top = 60 + y + (swell - 1) * 24
    s.add(oval((roll, top, lean * 5), (17, 8.5, 14)), LINEN)
    head = (roll, top + 13, lean * 8 + 2)
    s.add(oval(head, (12.5, 11.5, 11.5)), FLESH)
    s.add(oval((roll, top + 5.5, head[2] + 2), (13.5, 6.5, 11)), FLESH)
    s.add(oval((roll, head[1] - 4.5, head[2] + 9.6), (7.5, 2.4 + bite * 4.6, 3.6)), MAW, flat=True)
    for k in range(5):
        x = roll - 5 + 2.5 * k
        s.add(ball((x, head[1] - 2.8 + bite * 3.6, head[2] + 12.6), 1.2), TOOTH, flat=True)
    s.add(ball((roll, head[1] + 1.5, head[2] + 12), 3.0), FLESH)
    for side in (-1, 1):
        s.add(ball((roll + side * 5, head[1] + 4.2, head[2] + 9.6), 1.9), EYE, flat=True)
        s.add(ball((roll + side * 8.6, head[1] - 1.0, head[2] + 7.6), 3.8), FLESH)
        s.add(ball((roll + side * 12.5, head[1] - 1, head[2]), 2.4), GOLD)
    s.add(ring((roll, head[1] + 8.4, head[2] - 1), 9.4, 2.2, (0, 1, 0.1)), GOLD)
    for k in range(7):
        a = k / 7 * math.tau
        at = np.array((roll + math.sin(a) * 9.4, head[1] + 10, head[2] - 1 + math.cos(a) * 9.4))
        s.add(capsule(at, at + (math.sin(a) * 2, 6, math.cos(a) * 2), 2.2, 0.7), [GRAPE, LEAF][k % 2])
    for side in (-1, 1):
        fist = np.array((roll + side * (r + 7 - slam * 6 - bite * (8 if side > 0 else 0)), 38 + y + bite * (20 if side > 0 else 4) - slam * 18, 14 + slam * 12 + bite * (5 if side > 0 else 0)))
        elbow = (roll + side * (r + 7), 38 + y + slam * 6, 1)
        s.add(capsule((roll + side * r * 0.72, 55 + y, 0), elbow, 6.6, 6.0), VELVET)
        s.add(capsule(elbow, fist, 5.6, 4.6), VELVET)
        s.add(ball(fist, 5.4), FLESH)
        s.add(ring(fist, 5.2, 1.3, (0.2, 0.4, 1)), GOLD)
        if side > 0:
            s.add(capsule(fist, fist + (0, 9, 2), 1.7), LINEN)
            s.add(oval(fist + (0, 16, 2), (6.6, 9.0, 6.6)), ROAST)
            s.add(ball(fist + (-1, 6, 4), 2.2), LINEN)
        else:
            s.add(capsule(fist + (0, 2, 1), fist + (0, 9, 1), 1.6), GOLD)
            s.add(cone(fist[1] + 8, fist[1] + 20, 4.0, 7.6, x=fist[0], z=fist[2] + 1), GOLD)
            s.add(oval(fist + (0, 19.6, 1), (6.4, 2.0, 6.4)), WINE, flat=True)
    return s


def turn(f):
    return f / FRAMES * math.tau


KINDS = {
    "waiter": (
        waiter,
        lambda f: dict(step=math.sin(turn(f)), bob=abs(math.cos(turn(f))) * 2 - 1),
        [dict(), dict(lift=0.3, open_=0.2, lean=-0.3), dict(lift=0.8, open_=0.5, lean=-0.6), dict(lift=1.0, open_=1.0, lean=-0.8),
         dict(lift=0.6, throw=0.6, open_=1.0, lean=0.8), dict(throw=1.2, open_=1.0, lean=1.4), dict(throw=0.6, open_=0.4, lean=0.7), dict()],
    ),
    "chair": (
        chair,
        lambda f: dict(step=math.sin(turn(f)), bob=abs(math.cos(turn(f))) * 3 - 1, gape=0.12, awake=True),
        [dict(), dict(awake=True, gape=0.3, bob=-2, lean=-0.3), dict(awake=True, gape=0.7, bob=-3, lean=-0.5), dict(awake=True, gape=1.0, snap=0.3, bob=3),
         dict(awake=True, gape=1.0, snap=0.9, bob=5, lean=0.8), dict(awake=True, snap=1.0, bob=1, lean=1.1), dict(awake=True, snap=0.6, gape=0.2, lean=0.5), dict()],
    ),
    "guest": (
        guest,
        lambda f: dict(step=math.sin(turn(f)), bob=abs(math.cos(turn(f))) * 3 - 1),
        [dict(), dict(bite=0.7), dict(bite=1.0, swell=1.05), dict(bite=0.6, swell=1.12, bob=3, lean=-0.4),
         dict(swell=1.10, slam=-0.8, bob=6, lean=-0.4, bite=0.5), dict(slam=1.0, bob=-2, lean=1.2), dict(slam=0.6, lean=0.6), dict()],
    ),
}


def one(job):
    name, rel, pose, way = job
    path = os.path.join(ROOT, name, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    png(path, render(KINDS[name][0](**pose), WAYS[way]))


def main():
    jobs = []
    for name, (_, walk, strike) in KINDS.items():
        for way in WAYS:
            jobs.append((name, f"rotations/{way}.png", {}, way))
            jobs += [(name, f"animations/walk/{way}/frame_{f:03d}.png", walk(f), way) for f in range(FRAMES)]
        jobs += [(name, f"animations/attack/south/frame_{f:03d}.png", strike[f], "south") for f in range(FRAMES)]
    with Pool(4) as pool:
        pool.map(one, jobs, chunksize=4)


if __name__ == "__main__":
    main()

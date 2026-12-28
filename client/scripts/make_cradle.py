#!/usr/bin/env python3
"""Draw the mushroom folk who keep Nestiph's floor (DG-96): a Triplet, the Taken and the Sower.

They worship her for what comes after rot, so on each of them something new is growing.

Regenerate:  python3 client/scripts/make_cradle.py
"""
import math
import os

import numpy as np

from make_headstone import png
from make_railway import Scene, ball, box, capsule, cone, length, oval, render, ring
from make_slimeling import FRAMES, ROOT, WAYS

CAP = [(44, 24, 54), (78, 44, 88), (118, 70, 128), (160, 104, 166), (208, 160, 206)]
ROSE = [(84, 28, 44), (136, 48, 62), (188, 82, 84), (226, 130, 116), (250, 188, 164)]
BONE = [(74, 58, 58), (118, 98, 88), (164, 144, 124), (206, 190, 164), (240, 230, 206)]
FLESH = [(52, 54, 66), (82, 86, 100), (116, 122, 134), (154, 160, 166), (200, 204, 200)]
BARK = [(38, 22, 22), (66, 40, 32), (100, 64, 44), (138, 94, 60), (180, 134, 88)]
MOSS = [(28, 58, 34), (46, 94, 46), (78, 140, 62), (126, 190, 88), (190, 232, 138)]
RAGS = [(34, 38, 52), (52, 60, 80), (76, 88, 110), (106, 120, 140), (150, 164, 178)]
STEEL = [(44, 46, 58), (80, 84, 98), (120, 126, 140), (166, 172, 184), (220, 226, 232)]
SPORE = (164, 230, 72)
SPORE_HOT = (226, 255, 160)
SAP = (255, 176, 52)
PETAL = (250, 206, 214)
DARK = (22, 14, 26)


def cap(s, at, wide, high, ramp, warts=7, lean=0.0, turn=0.0):
    """A domed top with gills under it."""
    x, y, z = at
    tilt = lambda q: q[:, 1] - y - lean * (q[:, 2] - z)
    dome = oval((x, y, z), (wide, high, wide))
    s.add(lambda q: np.maximum(dome(q), -tilt(q)), ramp)
    under = oval((x, y, z), (wide * 0.96, high * 0.34, wide * 0.96))
    ribs = lambda q: 1.4 * (np.arctan2(q[:, 0] - x, q[:, 2] - z) % 0.42 < 0.16)
    s.add(lambda q: np.maximum(under(q), tilt(q) - 0.4), BONE, band=ribs)
    for i in range(warts):
        a, up = i * 2.4 + turn, 0.25 + 0.6 * ((i * 0.618) % 1)
        side = math.sqrt(max(0.0, 1 - up * up))
        p = (x + math.sin(a) * wide * side, y + up * high, z + math.cos(a) * wide * side)
        s.add(ball(p, 1.5 + 1.1 * ((i * 0.37) % 1)), BONE)


def flower(s, at, r=2.6):
    for i in range(5):
        a = i / 5 * math.tau
        s.add(ball((at[0] + math.cos(a) * r, at[1] + math.sin(a) * r, at[2]), r * 0.72), PETAL, flat=True)
    s.add(ball((at[0], at[1], at[2] + 1.6), r * 0.62), SAP, flat=True)


def triplet(step=0.0, bob=0.0, lean=0.0, reach=0.0, squat=0.0):
    """Small and stout, with the cord that joins it to the other two."""
    s = Scene()
    y = bob - squat * 4
    for side in (-1, 1):
        lift = max(0.0, step * side) * 4
        s.add(capsule((side * 6, 12 + y, 0), (side * 7, 3 + lift, step * side * 6), 3.8, 3.2), BONE)
        s.add(oval((side * 7, 2.6 + lift, step * side * 6 + 2), (4.4, 2.8, 6.2)), BARK)
    grain = lambda q: 0.9 * (np.sin(np.arctan2(q[:, 0], q[:, 2]) * 11) > 0.6)
    s.add(capsule((0, 13 + y, 0), (0, 32 + y, lean * 5), 11.5, 9.0), BONE, band=grain)
    face = (0, 29 + y, lean * 5 + 8.4)
    for side in (-1, 1):
        s.add(oval((side * 4.0, face[1], face[2]), (2.1, 2.9, 1.8)), DARK, flat=True)
        s.add(ball((side * 3.6, face[1] + 0.8, face[2] + 1.7), 1.0), SPORE_HOT, flat=True)
        hand = (side * (13 + reach * 2), 19 + y + reach * 15, 5 + reach * 11 - step * side * 4)
        s.add(capsule((side * 9, 25 + y, lean * 3), hand, 3.0, 2.6), BONE)
        s.add(ball(hand, 3.6), BONE)
    s.add(box((0, face[1] - 6.0, face[2] + 0.4), (3.4, 1.0 + reach * 1.6, 1.4), 0.8), DARK, flat=True)
    cap(s, (0, 37 + y, lean * 7), 20, 17, ROSE, warts=9, lean=-0.10)
    cord = [(0, 53 + y, lean * 7 - 3), (-6, 60 + y, lean * 7 - 9), (-13, 59 + y, lean * 7 - 13), (-17, 52 + y, lean * 7 - 15)]
    for a, b in zip(cord, cord[1:]):
        s.add(capsule(a, b, 1.9, 1.6), MOSS)
    s.add(ball(cord[-1], 3.4), SPORE, flat=True)
    for side, up in ((1, 58), (1.6, 55)):
        s.add(capsule((side * 6, 50 + y, lean * 7 + 3), (side * 8, up + y, lean * 7 + 4), 1.3), BONE)
        s.add(oval((side * 8, up + 1 + y, lean * 7 + 4), (3.4, 2.4, 3.4)), ROSE)
    return s


def taken(step=0.0, bob=0.0, lean=0.0, raise_=0.0, puff=0.0):
    """Somebody who came down here before, and is walked about by what grew in them."""
    s = Scene()
    y, z = bob, lean * 7
    for side in (-1, 1):
        lift = max(0.0, step * side) * 3
        drag = 5 if side > 0 else 8
        s.add(capsule((side * 5, 30 + y, 0), (side * 6.5, 17 + y * 0.5, 2 + step * side * 3), 4.0, 3.4), RAGS)
        s.add(capsule((side * 6.5, 17 + y * 0.5, 2 + step * side * 3), (side * 7, 4 + lift, step * side * drag), 3.4, 3.0), STEEL if side < 0 else BARK)
        s.add(box((side * 7, 3 + lift, step * side * drag + 2.5), (4.0, 3, 6.5), 2), BARK)
    torn = lambda q: 1.6 * ((q[:, 0] * 3 + q[:, 1]) % 13 < 1.8)
    s.add(capsule((0, 32 + y, 0), (0, 52 + y, z), 9.0, 11.0), RAGS, band=torn)
    s.add(box((-1, 51 + y, z + 1), (10.5, 6.5, 9.0), 4), STEEL)
    s.add(cone(29 + y, 32.5 + y, 10.2, 10.0), BARK)
    s.add(capsule((-12, 55 + y, z), (-17, 40 + y, z - 1 - step * 4), 3.6, 3.0), STEEL)
    s.add(capsule((-17, 40 + y, z - 1 - step * 4), (-15, 28 + y, z + 4 - step * 5), 3.0, 2.8), FLESH)
    elbow = (18, 45 + y + raise_ * 16, z + 6)
    hand = (14 - raise_ * 4, 38 + y + raise_ * 36, z + 17 + raise_ * 4)
    s.add(capsule((12, 55 + y, z), elbow, 4.2, 4.0), MOSS)
    s.add(capsule(elbow, hand, 4.0, 3.2), BARK)
    for k in (-1, 0, 1):
        s.add(capsule(hand, (hand[0] + k * 4, hand[1] - 5 + raise_ * 9, hand[2] + 5), 1.6, 0.8), BARK)
    s.add(oval((17, 60 + y, z - 2), (7, 4.5, 7)), CAP)
    s.add(oval((10, 63 + y, z - 6), (4.5, 3.5, 4.5)), CAP)
    head = (-1.5, 64 + y, z + 7)
    s.add(oval(head, (8.2, 8.8, 8.2)), FLESH)
    s.add(ball((head[0] - 3.3, head[1] + 0.5, head[2] + 7.2), 1.9), DARK, flat=True)
    s.add(ball((head[0] + 3.4, head[1] + 0.8, head[2] + 7.0), 2.5), SPORE, flat=True)
    s.add(box((head[0], head[1] - 4.6, head[2] + 6.6), (2.6, 1.0 + puff * 2.4, 1.6), 0.8), SPORE if puff > 0.4 else DARK, flat=True)
    cap(s, (1.5, 73 + y, z - 1), 14.5 + puff * 2.5, 13 + puff * 2, CAP, warts=8, lean=0.42, turn=0.7)
    flower(s, (-8, 53 + y, z + 11.5), 2.4)
    if puff > 0.5:
        for i in range(7):
            a = i * 2.4
            far = 6 + 10 * puff * ((i * 0.618) % 1)
            s.add(ball((math.cos(a) * far, head[1] - 4 + math.sin(a) * far * 0.6, head[2] + 12 + 4 * puff), 1.8 + 1.4 * ((i * 0.37) % 1)), SPORE_HOT if i % 3 == 0 else SPORE, flat=True)
    return s


def sower(step=0.0, bob=0.0, lean=0.0, cast=0.0):
    """Tall, slow and robed, with a basket of what she is about to plant."""
    s = Scene()
    y, z = bob, lean * 8
    for side in (-1, 0, 1):
        s.add(capsule((side * 6, 10 + y, 0), (side * (9 + step * side), 1.6, 6 - abs(side) * 5 + step * 4), 3.4, 1.8), BARK)
    folds = lambda q: 1.3 * (np.sin(np.arctan2(q[:, 0], q[:, 2]) * 9) > 0.45)
    s.add(cone(5 + y, 48 + y, 17, 8.5, z=z * 0.4, squash=0.9), MOSS, band=folds)
    s.add(cone(4 + y, 8 + y, 18, 17.2, z=z * 0.2, squash=0.9), BARK)
    s.add(capsule((0, 46 + y, z * 0.7), (0, 58 + y, z), 8.0, 6.0), BONE)
    s.add(ring((0, 50 + y, z * 0.8), 8.4, 1.8, (0, 1, 0)), BARK)
    flower(s, (0, 50 + y, z * 0.8 + 10.0), 2.4)
    head = (0, 63 + y, z + 3)
    s.add(oval(head, (7.0, 8.5, 7.0)), BONE)
    for side in (-1, 1):
        s.add(oval((side * 3.0, head[1] + 0.5, head[2] + 6.4), (2.1, 1.3, 1.5)), SAP, flat=True)
    cap(s, (0, 73 + y, z - 2), 23, 11, CAP, warts=11, lean=0.30)
    s.add(cone(80 + y, 92 + y, 6.0, 1.2, z=z - 3), CAP)
    for i in range(9):
        a = i / 9 * math.tau + 0.2
        top = (math.sin(a) * 21.5, 72 + y + math.cos(a) * 6.5, z - 2 + math.cos(a) * 21.5)
        if abs(math.sin(a)) < 0.5 and math.cos(a) > 0:
            continue
        s.add(capsule(top, (top[0], top[1] - 7 - 3 * (i % 3), top[2]), 0.9, 0.6), MOSS)
        s.add(ball((top[0], top[1] - 8 - 3 * (i % 3), top[2]), 1.7), SPORE, flat=True)
    basket = (-13, 33 + y, z * 0.5 + 9)
    s.add(cone(basket[1] - 7, basket[1] + 3, 6.0, 9.0, x=basket[0], z=basket[2]), BARK, band=lambda q: 1.4 * (q[:, 1] % 4 < 1.5))
    for i in range(5):
        a = i / 5 * math.tau
        s.add(oval((basket[0] + math.cos(a) * 4.4, basket[1] + 5, basket[2] + math.sin(a) * 4.4), (3.0, 4.2, 3.0)), CAP)
    s.add(ball((basket[0], basket[1] + 8, basket[2]), 2.6), SPORE, flat=True)
    s.add(capsule((-8, 54 + y, z * 0.8), (-16, 42 + y, z * 0.5 + 3), 3.0, 2.6), BONE)
    s.add(capsule((-16, 42 + y, z * 0.5 + 3), (-13, 37 + y, basket[2] + 3), 2.6, 2.2), BONE)
    elbow = (16 + cast * 2, 45 + y + cast * 14, z * 0.6 + 3 + cast * 5)
    hand = (12 + cast * 4, 36 + y + cast * 20, z + 12 + cast * 12)
    s.add(capsule((8, 54 + y, z * 0.8), elbow, 3.0, 2.6), BONE)
    s.add(capsule(elbow, hand, 2.6, 2.2), BONE)
    s.add(oval((hand[0], hand[1] + 3, hand[2] + 2), (3.6, 5.0, 3.6)), CAP)
    s.add(ball((hand[0], hand[1] + 4, hand[2] + 5.4), 1.6), SPORE, flat=True)
    if cast > 0.7:
        for i in range(5):
            s.add(ball((hand[0] - 3 + 3 * i, hand[1] - 5 - 4 * (i % 3), hand[2] + 6 + i), 1.6), SPORE_HOT, flat=True)
    return s


def walk_triplet(f):
    k = f / FRAMES * math.tau
    return dict(step=math.sin(k), bob=abs(math.sin(k)) * 4)


def walk_taken(f):
    k = f / FRAMES * math.tau
    return dict(step=math.sin(k), bob=abs(math.cos(k)) * 2 - 1, lean=0.25 + 0.15 * math.sin(k))


def walk_sower(f):
    k = f / FRAMES * math.tau
    return dict(step=math.sin(k), bob=math.cos(k * 2) * 1.2, lean=0.1 * math.sin(k))


STRIKE_TRIPLET = [
    dict(), dict(squat=0.6, lean=-0.4), dict(squat=1.0, lean=-0.7), dict(bob=9, lean=0.6, reach=0.6),
    dict(bob=6, lean=1.3, reach=1.0), dict(squat=0.5, lean=1.0, reach=0.8), dict(squat=0.2, lean=0.4, reach=0.3), dict(),
]
STRIKE_TAKEN = [
    dict(), dict(lean=-0.4, raise_=0.2), dict(lean=-0.8, raise_=0.6, puff=0.2), dict(lean=-0.9, raise_=0.9, puff=0.4),
    dict(lean=0.8, raise_=0.5, puff=1.0), dict(lean=1.1, raise_=0.2, puff=0.9), dict(lean=0.5, puff=0.3), dict(),
]
STRIKE_SOWER = [
    dict(), dict(lean=-0.3, cast=0.2), dict(lean=-0.6, cast=0.6), dict(lean=-0.5, cast=1.0),
    dict(lean=0.7, cast=0.9), dict(lean=1.0, cast=0.4), dict(lean=0.4, cast=0.1), dict(),
]


def draw_all(jobs, root=ROOT):
    for name, draw, walk, strike in jobs:
        def write(rel, img):
            path = os.path.join(root, name, rel)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            png(path, img)

        for way, d in WAYS.items():
            write(f"rotations/{way}.png", render(draw(), d))
            for f in range(FRAMES):
                write(f"animations/walk/{way}/frame_{f:03d}.png", render(draw(**walk(f)), d))
        for f in range(FRAMES):
            write(f"animations/attack/south/frame_{f:03d}.png", render(draw(**strike[f]), WAYS["south"]))


if __name__ == "__main__":
    draw_all((
        ("triplet", triplet, walk_triplet, STRIKE_TRIPLET),
        ("taken", taken, walk_taken, STRIKE_TAKEN),
        ("sower", sower, walk_sower, STRIKE_SOWER),
    ))

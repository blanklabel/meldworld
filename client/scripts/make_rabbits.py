#!/usr/bin/env python3
"""Draw what is chased down the Rabbit Run (DG-200): the rabbit, more wrong each time it gets
away, and the Hindmost, which was fishing with it.

Built as `make_railway.py` builds its three, of solids seen from a little above.

Regenerate:  python3 client/scripts/make_rabbits.py [name ...] [--sheet FILE]
"""
import math
import os
import sys
from multiprocessing import Pool

import numpy as np

from make_headstone import png
from make_railway import Scene, ball, capsule, oval, render
from make_slimeling import FRAMES, ROOT, WAYS

WHITE = [(120, 112, 138), (170, 162, 180), (214, 208, 216), (242, 238, 238), (255, 255, 252)]
GREY = [(78, 74, 96), (118, 114, 134), (160, 156, 168), (198, 194, 200), (232, 228, 230)]
ASH = [(48, 42, 62), (78, 70, 92), (114, 106, 124), (152, 146, 158), (198, 192, 200)]
PITCH = [(12, 8, 22), (24, 16, 40), (40, 28, 62), (62, 46, 90), (98, 78, 128)]
PINK = [(132, 68, 84), (180, 104, 116), (222, 146, 150), (244, 184, 182), (255, 216, 210)]
RAW = [(66, 14, 34), (112, 26, 48), (162, 46, 64), (206, 84, 90), (244, 146, 132)]
EYE = (28, 14, 24)
RED = (226, 26, 48)
GLOW = (255, 226, 110)
MAW = (44, 4, 22)
TOOTH = (255, 246, 222)


def ears(s, root, fur, inner, back=0.0, long=26.0, droop=(0.0, 0.0), count=2):
    """Straight up from `root`, or laid back along the body as it runs."""
    for k in range(count):
        side = (k - (count - 1) / 2) * 2 / max(count - 1, 1)
        x, y, z = root
        tilt = back + droop[k % 2]
        tip = (x + side * (6 + 3 * (count - 2)), y + long * math.cos(tilt), z - long * math.sin(tilt))
        s.add(capsule((x + side * 3.6, y, z), tip, 3.8, 2.6), fur)
        mid = lambda t: (x + side * 3.6 + (tip[0] - x - side * 3.6) * t, y + (tip[1] - y) * t + 2.0 * math.sin(tilt), z + (tip[2] - z) * t + 2.4 * math.cos(tilt))
        s.add(capsule(mid(0.18), mid(0.86), 2.2, 1.4), inner)


def running(s, run, fur, thin=1.0):
    """Fore and hind legs of something at a gallop: `run` from 0, gathered, to 1, stretched out."""
    for side in (-1, 1):
        fore, hind = -4 + 26 * run, 4 - 26 * run
        s.add(capsule((side * 5.5, 17, 12), (side * 5.5, 4 + 5 * run, 13 + fore), 4.2 * thin, 3.0 * thin), fur)
        s.add(oval((side * 8.5, 16, -9), (6.5 * thin, 10.5, 9.5)), fur)
        s.add(capsule((side * 8.5, 9, -9), (side * 8, 3.4 + 5 * run, -9 + hind), 4.0 * thin, 3.2 * thin), fur)


def white_rabbit(run=None, up=0.0, kick=0.0, ear=0.0):
    s = Scene()
    going = run is not None
    if going:
        running(s, run, WHITE)
        s.add(oval((0, 21, 0), (11.5, 11 - 1.5 * run, 17 + 4 * run)), WHITE)
        head, back = (0, 31 + 2 * run, 20 + 4 * run), 1.0 + 0.35 * run
    else:
        for side in (-1, 1):
            s.add(oval((side * 9, 11, -3), (7.5, 11, 11)), WHITE)
            s.add(oval((side * 9, 3.6, 7 + kick * 16), (4.4, 3.6, 9.0)), WHITE)
            s.add(capsule((side * 4.6, 20, 9), (side * 4.6, 4 + kick * 14, 13 + kick * 9), 4.0, 3.0), WHITE)
        s.add(oval((0, 20 + kick * 4, -1), (12.5, 16, 14)), WHITE)
        head, back = (0, 41 + kick * 5, 9 - kick * 3), 0.10 + ear
    s.add(ball((0, 19, -19 - (4 * run if going else 0)), 6.2), WHITE)
    x, y, z = head
    s.add(oval(head, (9.6, 9.2, 10.0)), WHITE)
    for side in (-1, 1):
        s.add(oval((side * 3.4, y - 3.6, z + 7.4), (3.8, 3.2, 3.6)), WHITE)
        s.add(ball((side * 7.6, y + 1.6, z + 5.0), 2.6), EYE, flat=True)
        s.add(ball((side * 8.6, y + 2.9, z + 6.4), 0.95), TOOTH, flat=True)
    s.add(ball((0, y - 1.4, z + 10.4), 1.7), PINK)
    ears(s, (0, y + 6, z - 2), WHITE, PINK, back)
    return lifted(s, up)


def odd_rabbit(run=None, up=0.0, kick=0.0, ear=0.0):
    """Nearly right: an ear too many, both eyes in front, and it smiles."""
    s = Scene()
    going = run is not None
    if going:
        running(s, run, GREY, 0.9)
        s.add(oval((0, 21, 0), (11, 10.5 - 1.5 * run, 19 + 5 * run)), GREY)
        head, back = (0, 32 + 2 * run, 22 + 5 * run), 0.85 + 0.3 * run
    else:
        for side in (-1, 1):
            s.add(oval((side * 9, 11, -3), (7.0, 11, 11)), GREY)
            s.add(oval((side * 9, 3.6, 8 + kick * 14), (4.2, 3.6, 10.5)), GREY)
            s.add(capsule((side * 4.6, 22, 9), (side * 5.4, 4 + kick * 16, 14 + kick * 10), 3.7, 2.8), GREY)
        s.add(oval((0, 22 + kick * 4, -1), (12, 18, 13)), GREY)
        head, back = (0, 45 + kick * 5, 9 - kick * 2), 0.06 + ear
    s.add(ball((0, 19, -20 - (5 * run if going else 0)), 5.6), GREY)
    x, y, z = head
    s.add(oval(head, (10.6, 10.0, 9.6)), GREY)
    for side in (-1, 1):
        s.add(ball((side * 4.4, y + 2.4, z + 7.6), 3.4), TOOTH, flat=True)
        s.add(ball((side * 4.4, y + 2.4, z + 9.9), 1.9), RED, flat=True)
    s.add(ball((0, y + 7.4, z + 6.4), 1.9), RED, flat=True)
    s.add(oval((0, y - 4.4, z + 7.2), (8.4, 2.4 + kick * 2.4, 3.4)), MAW, flat=True)
    for k in range(7):
        s.add(ball((-6.3 + 2.1 * k, y - 3.4 - kick * 0.8, z + 9.4 - abs(k - 3) * 0.55), 1.15), TOOTH, flat=True)
    ears(s, (0, y + 6, z - 2), GREY, PINK, back, long=30, count=3)
    return lifted(s, up)


def tall_rabbit(run=None, up=0.0, kick=0.0, ear=0.0):
    """It has stood up, and there is too much of it."""
    s = Scene()
    going = run is not None
    swing = math.cos((run or 0.0) * math.pi) if going else 0.0
    lean = 9.0 if going else kick * 7
    for side in (-1, 1):
        step = swing * side
        knee = (side * 8, 27 + max(0.0, step) * 6, 5 + step * 12)
        foot = (side * 7, 4 + max(0.0, step) * 7, step * 15 - 2)
        s.add(capsule((side * 5, 44, 0), knee, 4.6, 3.4), ASH)
        s.add(capsule(knee, foot, 3.2, 2.6), ASH)
        s.add(oval((foot[0], foot[1] - 0.6, foot[2] + 6), (3.8, 3.2, 10)), ASH)
        elbow = (side * (17 + kick * 3), 55 + kick * 16, 2 + lean * 0.5 - step * 8)
        hand = (side * (13 - kick * 6), 33 + kick * 36, 9 + lean + kick * 20 - step * 13)
        s.add(capsule((side * 7, 72, lean * 0.7), elbow, 3.2, 2.6), ASH)
        s.add(capsule(elbow, hand, 2.6, 2.2), ASH)
        for k in (-1, 0, 1):
            tip = (hand[0] + k * 3.4, hand[1] - 6 + kick * 3, hand[2] + 4 + kick * 3)
            s.add(capsule(hand, tip, 1.6, 0.7), ASH)
    ribs = lambda q: 1.5 * ((q[:, 1] % 7 < 1.7) & (q[:, 2] > 0))
    s.add(capsule((0, 46, 0), (0, 72, lean * 0.7), 9.0, 8.6), ASH, band=ribs)
    s.add(ball((0, 45, -10), 5.0), GREY)
    x, y, z = 0, 90, lean + 2
    s.add(capsule((0, 74, lean * 0.7), (0, y - 6, z - 1), 3.6), ASH)
    s.add(oval((0, y, z), (10, 11.5, 9.6)), ASH)
    for side in (-1, 1):
        s.add(ball((side * 5.2, y + 3.0, z + 6.2), 3.8), GLOW, flat=True)
        s.add(ball((side * 5.2, y + 3.0, z + 9.2), 1.5), EYE, flat=True)
    s.add(oval((0, y - 6.0, z + 6.2), (4.6, 3.6 + kick * 5.0, 4.4)), MAW, flat=True)
    for k in range(4):
        s.add(capsule((-3 + 2 * k, y - 3.2, z + 9.6), (-3 + 2 * k, y - 6.4, z + 9.8), 1.0, 0.5), TOOTH, flat=True)
    ears(s, (0, y + 8, z - 2), ASH, RAW, (0.55 if going else 0.05) + ear, long=34, droop=(0.0, 0.5))
    return lifted(s, up)


def not_a_rabbit(run=None, up=0.0, kick=0.0, ear=0.0):
    """What is left of the disguise is mostly the ears."""
    s = Scene()
    going = run is not None
    t = (run or 0.0) * math.pi
    for side in (-1, 1):
        for k, out in enumerate((-16, -2, 13)):
            beat = math.cos(t + k * 2.1 + (side > 0) * math.pi) if going else 0.0
            high = 34 + max(0.0, beat) * 7 + (kick * 15 if k == 2 else 0)
            knee = (side * (25 + kick * 2), high, out * 1.3 + beat * 6)
            foot = (side * (30 - (kick * 14 if k == 2 else 0)), 2.6 + max(0.0, beat) * 8 + (kick * 24 if k == 2 else 0), out * 2.0 + beat * 9 + (kick * 17 if k == 2 else 0))
            s.add(capsule((side * 7, 27, out * 0.8), knee, 4.0, 2.8), PITCH)
            s.add(capsule(knee, foot, 2.8, 1.3), PITCH)
    s.add(oval((0, 26, -3), (14, 13, 21)), PITCH)
    for a, b, c, r in ((-7, 36, -8, 5.5), (6, 37, 2, 4.8), (3, 35, -16, 5.2)):
        s.add(ball((a, b, c), r), ASH)
    for k, (a, b, c) in enumerate(((-11, 31, 4), (12, 30, -4), (-12, 28, -12), (9, 36, 8), (-3, 39, 0), (12, 27, 9))):
        s.add(ball((a, b, c), 2.7), GLOW if k % 2 else RED, flat=True)
        s.add(ball((a * 1.17, b + 1.0, c + 1.6), 1.1), EYE, flat=True)
    x, y, z = 0, 42 + kick * 5, 17 + kick * 4
    s.add(oval((0, y, z), (12, 12.5, 10.5)), PITCH)
    gape = 2.6 + kick * 4.6
    s.add(oval((0, y - 0.5, z + 7.0), (gape, 11.0, 5.0)), MAW, flat=True)
    for k in range(6):
        h = y - 8.5 + 3.3 * k
        w = gape * math.sqrt(max(0.05, 1 - ((h - y + 0.5) / 11.0) ** 2))
        for side in (-1, 1):
            s.add(capsule((side * w, h, z + 10.4), (side * w * 0.2, h - 0.8, z + 12.0), 1.35, 0.4), TOOTH, flat=True)
    for side in (-1, 1):
        for k in range(3):
            s.add(ball((side * (6.6 + k * 1.4), y + 7.0 - k * 5.0, z + 7.4 - k * 1.6), 2.3 - 0.3 * k), GLOW, flat=True)
    ears(s, (0, y + 8, z - 3), PITCH, RAW, (0.7 if going else 0.1) + ear, long=36, count=4)
    return lifted(s, up)


def hindmost(sway=0.0, breath=0.0, gape=0.25, reach=0.0, rear=0.0, blink=0.0):
    """All of it. The rabbit is on the end of the stalk."""
    s = Scene()
    b = breath * 2
    s.add(oval((0, 34, -6), (60 + b, 40, 46)), PITCH)
    hair = lambda q: 1.3 * ((q[:, 0] * 0.9 + q[:, 1] * 0.35) % 8 < 1.6)
    s.add(oval((0, 76 + b, -10 - rear * 4), (47 + b, 52 + b, 37)), PITCH, band=hair)
    s.add(oval((sway * 2, 122 + b + rear * 6, -10 + reach * 4), (31, 27, 26)), PITCH, band=hair)
    for k in range(9):
        a = (k - 4) / 4
        root = np.array((sway * 2 + a * 25, 136 + b + rear * 6 - abs(a) * 15, -12))
        tip = root + (a * 20 + sway * 5, 41 - abs(a) * 14 + (k % 2) * 9, -8 - (k % 3) * 4)
        fur = (PITCH, ASH, GREY)[k % 3]
        s.add(capsule(root, tip, 6.4, 3.6), fur)
        s.add(capsule(root + (tip - root) * 0.2 + (0, 0, 4.6), root + (tip - root) * 0.86 + (0, 0, 3.0), 3.6, 1.9), RAW)
    y0, wide, high = 74 + b, 12 + gape * 13, 40 + gape * 5
    front = 25 - rear * 4
    s.add(oval((0, y0, front), (wide + 4.5, high + 4, 9)), RAW)
    s.add(oval((0, y0, front + 4), (wide, high, 8)), MAW, flat=True)
    s.add(oval((0, y0 - high * 0.42, front + 8), (wide * 0.62, high * 0.34, 6)), RAW)
    for k in range(11):
        h = (k - 5) / 5.4
        w = wide * math.sqrt(max(0.04, 1 - h * h))
        for side in (-1, 1):
            big = 4.0 if k % 2 else 3.0
            root = (side * w, y0 + h * high, front + 10)
            s.add(capsule(root, (side * w * (0.30 + 0.25 * (k % 2)), y0 + h * high - 2, front + 13), big, 0.8), TOOTH, flat=True)
    r = np.random.default_rng(3)
    spots = [(-14, 128, 2.0), (13, 131, 2.3), (0, 119, 3.0), (-24, 116, 1.4), (24, 114, 1.7), (-5, 138, 1.3), (-38, 86, 2.0), (39, 92, 1.7),
             (-35, 60, 1.6), (37, 55, 2.2), (-46, 40, 1.8), (48, 34, 1.5), (-32, 104, 1.5), (31, 74, 1.2), (-28, 28, 1.4), (26, 24, 1.7)]
    for n, (x, y, k) in enumerate(spots):
        near = 34.0
        body = s.field(np.array([[x + sway, y + b + rear * (6 if y > 100 else 0), z] for z in np.linspace(60, -20, 161)])).min(1)
        z = np.linspace(60, -20, 161)[int(np.argmax(body < 0))] if (body < 0).any() else near
        at = np.array((x + sway, y + b + rear * (6 if y > 100 else 0), z - 0.6))
        shut = blink > 0.5 and n % 3 == 0
        s.add(oval(at, (2.6 * k, (0.7 if shut else 2.6) * k, 2.0 * k)), (PINK if n % 4 == 2 else [GLOW, RED][n % 2]), flat=n % 4 != 2)
        if not shut:
            s.add(oval(at + (0, 0, 1.7 * k), (0.8 * k, 2.0 * k, 0.9 * k)), EYE, flat=True)
    for side in (-1, 1):
        for low, out in ((92, 0), (60, 1)):
            grab = reach * (1.0 if (side > 0) != (out == 1) else 0.55)
            shoulder = (side * 40, low + b, -2)
            elbow = np.array((side * (74 - grab * 12), low + 20 + grab * 28 - out * 26, 14))
            hand = np.array((side * (66 - grab * 34), low - 34 + grab * 46 - out * 12, 38 + grab * 16))
            hand[1] = max(hand[1], 7)
            s.add(capsule(shoulder, elbow, 8.0, 5.4), [PITCH, ASH][out])
            s.add(capsule(elbow, hand, 5.4, 4.2), [PITCH, ASH][out])
            s.add(ball(hand, 6.4), [PITCH, ASH][out])
            for k in range(4):
                a = (k - 1.5) * 0.5
                s.add(capsule(hand, hand + (math.sin(a) * 12 - side * grab * 4, -8 + grab * 5, 9 * math.cos(a) + 2), 2.6, 0.9), GREY)
    at = np.array((sway * 2, 144 + b + rear * 6, -14.0))
    bend = [at, at + (26 + sway * 5, 36, 8), at + (54 + sway * 9, 26, 26), at + (62 + sway * 13, -4 + reach * 8, 44)]
    for a, c, ra, rc in zip(bend, bend[1:], (4.6, 3.4, 2.6), (3.4, 2.6, 1.8)):
        s.add(capsule(a, c, ra, rc), RAW)
    hang = bend[-1] + (sway * 3, -13, 0)
    s.add(capsule(bend[-1], hang + (0, 9, 0), 1.8, 1.4), RAW)
    x, y, z = hang
    s.add(oval((x, y - 4, z), (8, 10.5, 8)), WHITE)
    s.add(oval((x, y + 7, z + 3), (7, 6.6, 7)), WHITE)
    for side in (-1, 1):
        s.add(capsule((x + side * 2.8, y + 12, z + 1), (x + side * 6, y + 27, z - 2), 2.8, 1.9), WHITE)
        s.add(capsule((x + side * 3.4, y + 14, z + 3), (x + side * 5.6, y + 24, z), 1.4, 0.9), PINK)
        s.add(ball((x + side * 4.6, y + 8, z + 8.2), 1.7), EYE, flat=True)
        s.add(capsule((x + side * 5, y - 11, z + 1), (x + side * 5.6, y - 20, z + 2), 3.0, 2.2), WHITE)
        s.add(capsule((x + side * 6, y - 1, z + 4), (x + side * 8, y - 9, z + 6), 2.2, 1.7), WHITE)
    s.add(ball((x, y + 5.6, z + 10), 1.2), PINK)
    return s


def lifted(s, up):
    if up:
        s.parts = [(lambda p, f=f: f(p - (0, up, 0)), *rest) for f, *rest in s.parts]
    return s


def gallop(f):
    """One bound to a loop: gathered, away, stretched out, down."""
    a = f / FRAMES * math.tau
    return dict(run=0.5 - 0.5 * math.cos(a), up=max(0.0, math.sin(a - 0.5)) * 9)


def stride(f):
    a = f / FRAMES * 2
    return dict(run=a, up=abs(math.sin(a * math.pi)) * 3)


KICK = [dict(), dict(ear=0.25), dict(ear=0.5, kick=0.15), dict(ear=0.2, kick=0.6, up=5), dict(kick=1.0, up=8), dict(kick=0.8, up=4),
        dict(kick=0.3), dict()]
KINDS = {
    "white_rabbit": (white_rabbit, gallop, KICK),
    "odd_rabbit": (odd_rabbit, gallop, KICK),
    "tall_rabbit": (tall_rabbit, stride, KICK),
    "not_a_rabbit": (not_a_rabbit, stride, KICK),
}

wave = lambda f, k=1: math.sin(f / FRAMES * math.tau * k)
BOSS = {
    "idle": [dict(sway=wave(f), breath=wave(f, 1) * 0.5, gape=0.22 + 0.08 * wave(f), blink=float(f == 5)) for f in range(FRAMES)],
    "attack": [dict(), dict(rear=0.4, gape=0.35), dict(rear=1.0, gape=0.5, sway=-0.5), dict(rear=0.6, reach=0.4, gape=0.8), dict(reach=1.0, gape=1.0, sway=0.6),
               dict(reach=0.9, gape=0.8, sway=0.4), dict(reach=0.4, gape=0.4), dict()],
    "cast": [dict(), dict(gape=0.5, breath=0.6), dict(gape=0.8, breath=1.0, rear=0.4), dict(gape=1.2, rear=1.0, sway=-0.8, breath=1.0),
             dict(gape=1.35, rear=1.0, sway=0.9, breath=1.4), dict(gape=1.2, rear=0.8, sway=-0.6, breath=1.0), dict(gape=0.6, rear=0.3), dict()],
}
BIG = dict(size=256, foot=247, across=(2, 254), down=(2, 254))


def one(job):
    path, name, pose, way = job
    os.makedirs(os.path.dirname(path), exist_ok=True)
    png(path, picture(name, pose, way))


def picture(name, pose, way):
    if name == "hindmost":
        return render(hindmost(**pose), WAYS[way], **BIG)
    return render(KINDS[name][0](**pose), WAYS[way])


def jobs(names):
    for name in names:
        if name == "hindmost":
            root = os.path.join(ROOT, "../bosses", name)
            yield from ((os.path.join(root, f"rotations/{way}.png"), name, {}, way) for way in WAYS)
            for clip, poses in BOSS.items():
                yield from ((os.path.join(root, f"animations/{clip}/south/frame_{f:03d}.png"), name, p, "south") for f, p in enumerate(poses))
            continue
        root, (_, walk, strike) = os.path.join(ROOT, name), KINDS[name]
        for way in WAYS:
            yield os.path.join(root, f"rotations/{way}.png"), name, {}, way
            yield from ((os.path.join(root, f"animations/walk/{way}/frame_{f:03d}.png"), name, walk(f), way) for f in range(FRAMES))
        yield from ((os.path.join(root, f"animations/attack/south/frame_{f:03d}.png"), name, p, "south") for f, p in enumerate(strike))


def sheet(path):
    """A look at all of them, to judge by."""
    rows = [[picture(n, {}, w) for w in ("south", "south-east", "north")] + [picture(n, KINDS[n][1](f), "east") for f in (0, 2, 4)] + [picture(n, KICK[4], "south")] for n in KINDS]
    small = np.concatenate([np.concatenate(r, 1) for r in rows], 0)
    big = np.concatenate([picture("hindmost", p, "south") for p in ({}, BOSS["attack"][4], BOSS["cast"][4])] + [picture("hindmost", {}, "east")], 1)
    w = max(small.shape[1], big.shape[1])
    fill = lambda a: np.concatenate([a, np.zeros((a.shape[0], w - a.shape[1], 4), np.uint8)], 1)
    out = np.concatenate([fill(small), fill(big)], 0)
    back = np.array([86, 104, 84], np.uint8)
    seen = out[..., 3:] > 0
    flat = np.where(seen, out[..., :3], back)
    png(path, np.concatenate([flat, np.full((*flat.shape[:2], 1), 255, np.uint8)], 2))


def main():
    args = sys.argv[1:]
    if "--sheet" in args:
        return sheet(args[args.index("--sheet") + 1])
    with Pool(4) as pool:
        pool.map(one, list(jobs(args or [*KINDS, "hindmost"])), chunksize=4)


if __name__ == "__main__":
    main()

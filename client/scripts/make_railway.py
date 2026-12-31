#!/usr/bin/env python3
"""Draw the three who work Termina's railway (DG-95): the Signalman, the Winder and the Boiler.

Each is a few solids, looked at from a little above, so all eight ways agree with each other.

Regenerate:  python3 client/scripts/make_railway.py
"""
import math
import os

import numpy as np

from make_headstone import FOOT, SIZE, grow, png
from make_slimeling import FRAMES, ROOT, WAYS

OUTLINE = (20, 14, 22)
IRON = [(30, 30, 42), (50, 52, 68), (76, 80, 100), (110, 118, 140), (164, 172, 190)]
COAT = [(24, 28, 40), (38, 46, 62), (56, 68, 88), (80, 96, 116), (124, 140, 156)]
BRASS = [(62, 40, 26), (108, 72, 36), (156, 110, 52), (200, 154, 76), (244, 208, 128)]
RUST = [(48, 26, 22), (84, 44, 32), (122, 66, 42), (158, 94, 56), (192, 130, 78)]
LEATHER = [(36, 24, 24), (60, 40, 34), (88, 60, 44), (120, 86, 60), (158, 120, 84)]
SKIN = [(52, 56, 46), (84, 92, 70), (118, 130, 96), (154, 168, 124), (192, 204, 160)]
PALE = [(112, 100, 84), (150, 138, 112), (188, 176, 144), (220, 210, 176), (244, 238, 212)]
RED = (232, 24, 40)
REDHOT = (255, 84, 80)
LENS = (80, 224, 232)
FIRE = (255, 130, 24)
FLAME = (255, 204, 48)
SOOT = [(12, 10, 14), (20, 18, 24), (30, 28, 34), (44, 42, 50), (60, 58, 66)]


def length(v):
    return np.sqrt((v * v).sum(-1))


def ball(c, r):
    c = np.array(c, float)
    return lambda p: length(p - c) - r


def oval(c, r):
    c, r = np.array(c, float), np.array(r, float)
    return lambda p: (length((p - c) / r) - 1.0) * r.min()


def capsule(a, b, ra, rb=None):
    a, b = np.array(a, float), np.array(b, float)
    rb = ra if rb is None else rb
    ab = b - a

    def f(p):
        t = np.clip(((p - a) @ ab) / (ab @ ab), 0, 1)
        return length(p - a - t[:, None] * ab) - (ra + (rb - ra) * t)

    return f


def box(c, half, round_=1.0, turn=0.0):
    c, half = np.array(c, float), np.array(half, float) - round_
    k, s = math.cos(turn), math.sin(turn)

    def f(p):
        q = p - c
        q = np.stack([q[:, 0] * k - q[:, 1] * s, q[:, 0] * s + q[:, 1] * k, q[:, 2]], 1)
        d = np.abs(q) - half
        return length(np.maximum(d, 0)) + np.minimum(d.max(1), 0) - round_

    return f


def cone(y0, y1, r0, r1, x=0.0, z=0.0, squash=1.0):
    """Upright, cut off flat at both ends."""
    def f(p):
        t = np.clip((p[:, 1] - y0) / (y1 - y0), 0, 1)
        side = np.hypot(p[:, 0] - x, (p[:, 2] - z) / squash) - (r0 + (r1 - r0) * t)
        return np.maximum(side, np.maximum(y0 - p[:, 1], p[:, 1] - y1))

    return f


def ring(c, r, thick, normal):
    c, n = np.array(c, float), np.array(normal, float)
    n /= np.linalg.norm(n)

    def f(p):
        q = p - c
        h = q @ n
        return np.hypot(length(q - h[:, None] * n) - r, h) - thick

    return f


class Scene:
    def __init__(self):
        self.parts = []

    def add(self, sdf, ramp, flat=False, band=None):
        self.parts.append((sdf, ramp, flat, band))

    def field(self, p):
        return np.stack([s(p) for s, *_ in self.parts], 1)


PITCH = math.radians(20)
LIGHT = np.array([-0.55, 0.75, 0.50]) / np.linalg.norm([-0.55, 0.75, 0.50])


def render(scene, way, size=SIZE, foot=FOOT, across=(22, 162), down=(8, 156)):
    dx, dy = way
    norm = math.hypot(dx, dy)
    dx, dy = dx / norm, dy / norm
    to_local = np.array([[dy, 0, -dx], [0, 1, 0], [dx, 0, dy]])
    xs, ys = np.arange(*across), np.arange(*down)
    px, py = np.meshgrid(xs, ys)
    px, py = px.ravel(), py.ravel()
    right = np.array([1.0, 0, 0])
    up = np.array([0, math.cos(PITCH), -math.sin(PITCH)])
    ray = np.array([0, -math.sin(PITCH), -math.cos(PITCH)])
    start = np.outer(px - size / 2 + 0.5, right) + np.outer(foot - py - 0.5, up) - ray * 200

    t = np.zeros(len(px))
    hit = np.zeros(len(px), bool)
    live = np.arange(len(px))
    for _ in range(90):
        p = (start[live] + t[live, None] * ray) @ to_local.T
        d = scene.field(p).min(1)
        hit[live[d < 0.25]] = True
        t[live] += np.maximum(d * 0.8, 0.2)
        live = live[(d >= 0.25) & (t[live] < 320)]
        if not len(live):
            break

    img = np.zeros((size, size, 4), np.uint8)
    depth = np.full((size, size), 1e9)
    idx = np.nonzero(hit)[0]
    p = (start[idx] + t[idx, None] * ray) @ to_local.T
    part = scene.field(p).argmin(1)
    for i, (sdf, ramp, flat, band) in enumerate(scene.parts):
        of = part == i
        if not of.any():
            continue
        q, at = p[of], idx[of]
        if flat:
            colour = np.tile(np.array(ramp, np.uint8), (len(q), 1))
        else:
            e = 0.5
            n = np.stack([sdf(q + np.eye(3)[k] * e) - sdf(q - np.eye(3)[k] * e) for k in range(3)], 1)
            n /= np.maximum(length(n), 1e-6)[:, None]
            tone = 0.9 + 3.1 * np.clip((n @ to_local) @ LIGHT, 0, 1) + 0.5 * np.clip(n[:, 1], 0, 1)
            if band:
                tone -= band(q)
            colour = np.array(ramp, np.uint8)[np.clip(np.round(tone), 0, 4).astype(int)]
        img[py[at], px[at], :3], img[py[at], px[at], 3] = colour, 255
        depth[py[at], px[at]] = t[at]

    solid = img[..., 3] > 0
    for ax, by in ((0, 1), (0, -1), (1, 1), (1, -1)):
        behind = solid & np.roll(solid, by, ax) & (depth - np.roll(depth, by, ax) > 5.0)
        img[behind, :3] = OUTLINE
    img[grow(solid) & ~solid] = (*OUTLINE, 255)
    return img


def signalman(step=0.0, bob=0.0, reach=0.0, raise_=0.0, lean=0.0):
    s = Scene()
    for side in (-1, 1):
        swing = step * side * 7
        lift = max(0.0, step * side) * 3
        s.add(capsule((side * 6, 24, 0), (side * 6.5, 4 + lift, swing), 3.2), IRON)
        s.add(box((side * 6.5, 3 + lift, swing + 2), (4.5, 3, 7), 2), IRON)
    y = bob
    plates = lambda q: 1.6 * ((q[:, 1] - y) % 11 < 1.8)
    s.add(cone(15 + y, 58 + y, 14.5, 8.0, z=lean * 2, squash=0.8), COAT, band=plates)
    s.add(cone(14 + y, 18 + y, 15.2, 14.8, squash=0.8), BRASS)
    s.add(box((0, 62 + y, lean * 4), (12.5, 5, 7.5), 3), COAT)
    for side in (-1, 1):
        s.add(ball((side * 12.5, 63 + y, lean * 4), 4.5), IRON)
        for k in range(3):
            s.add(ball((side * 3.5, 30 + 10 * k + y, 11.6 - 2.0 * k), 1.5), BRASS)
    s.add(cone(66 + y, 70 + y, 4, 4, z=lean * 5), IRON)
    head = (0, 77 + y, lean * 7)
    s.add(box(head, (7, 8, 7), 4), IRON)
    for side in (-1, 1):
        s.add(ball((side * 3, head[1] + 1, head[2] + 6.6), 1.4), REDHOT, flat=True)
    s.add(cone(83 + y, 91 + y, 8.0, 9.5, z=lean * 7), COAT)
    s.add(cone(83 + y, 85.5 + y, 8.6, 8.6, z=lean * 7), BRASS)
    s.add(box((0, 83 + y, lean * 7 + 8), (7.5, 1.4, 5), 1), IRON)
    s.add(ball((0, 88 + y, lean * 7 + 9.0), 2.0), BRASS)
    hand = (13, 52 + y + raise_ * 26, 15 + reach * 14 + lean * 6)
    s.add(capsule((13, 62 + y, lean * 4), (16, 50 + y + raise_ * 10, 7 + reach * 5), 3.4), COAT)
    s.add(capsule((16, 50 + y + raise_ * 10, 7 + reach * 5), hand, 2.8), IRON)
    s.add(capsule((-13, 62 + y, lean * 4), (-17, 42 + y, -2 - step * 4), 3.4), COAT)
    s.add(ball((-17, 40 + y, -2 - step * 4), 3.6), IRON)
    lamp = (hand[0] - 2, hand[1] + 4, hand[2] + 7)
    s.add(ball(lamp, 10.5), RED, flat=True)
    s.add(ball((lamp[0] - 3.5, lamp[1] + 3.5, lamp[2] + 8.6), 2.6), REDHOT, flat=True)
    for normal in ((1, 0, 0), (0, 0, 1)):
        s.add(ring(lamp, 10.8, 1.1, normal), BRASS)
    s.add(cone(lamp[1] + 8.5, lamp[1] + 12.5, 6.5, 3.0, x=lamp[0], z=lamp[2]), BRASS)
    s.add(cone(lamp[1] - 12.5, lamp[1] - 8.5, 3.5, 6.5, x=lamp[0], z=lamp[2]), BRASS)
    return s


def winder(step=0.0, bob=0.0, turn=0.0, reach=0.0, lean=0.0):
    s = Scene()
    for side in (-1, 1):
        swing = step * side * 8
        lift = max(0.0, step * side) * 5
        hip, knee = (side * 7, 17 + bob, -3), (side * 9, 10 + bob * 0.5 + lift, 5 + swing * 0.5)
        foot = (side * 8, 2.5 + lift, swing - 1)
        s.add(capsule(hip, knee, 3.0), LEATHER)
        s.add(capsule(knee, foot, 2.6), IRON)
        s.add(oval((foot[0], foot[1], foot[2] + 3), (4.2, 2.8, 6.5)), LEATHER)
    y, z = bob, lean * 8
    s.add(capsule((0, 20 + y, -5), (0, 30 + y, 3 + z), 10.5, 12), LEATHER)
    s.add(cone(18 + y, 22 + y, 11, 11, z=-3), BRASS)
    head = (0, 40 + y, 13 + z)
    s.add(oval(head, (11.5, 10, 10)), SKIN)
    s.add(oval((0, head[1] + 5.5, head[2] - 2), (12.5, 7, 11)), LEATHER)
    for side in (-1, 1):
        eye = (side * 5.8, head[1] + 0.5, head[2] + 9.0)
        s.add(ball((eye[0], eye[1], eye[2] - 0.5), 4.6), LENS, flat=True)
        s.add(ball((eye[0] - 1.5, eye[1] + 1.8, eye[2] + 4.0), 1.3), (232, 255, 255), flat=True)
        s.add(ring((eye[0], eye[1], eye[2] + 1.2), 5.2, 1.4, (0, 0, 1)), BRASS)
        s.add(capsule((side * 10.5, head[1] + 4, head[2] - 2), (side * 18, head[1] + 10, head[2] - 9), 3.0, 0.6), SKIN)
        hand = (side * (5 + reach * 3), 24 + y + reach * 12, 18 + z + reach * 9)
        s.add(capsule((side * 10, 30 + y, 3 + z), (side * 13, 23 + y, 9 + z), 2.8), LEATHER)
        s.add(capsule((side * 13, 23 + y, 9 + z), hand, 2.4), SKIN)
        s.add(ball(hand, 3.2), SKIN)
    s.add(capsule((0, 30 + y, -8), (0, 46 + y, -18), 3.0), BRASS)
    s.add(ball((0, 30 + y, -9), 5), IRON)
    across = np.array([math.cos(turn), 0.0, math.sin(turn)])
    up = np.array([0.0, 0.84, -0.54])
    top = np.array([0.0, 48 + y, -19.0])
    face = np.cross(across, up)
    for side in (-1, 1):
        s.add(ring(top + across * side * 8.5 + up * 6.0, 7.5, 2.7, face), BRASS)
    s.add(ball(top, 4.2), BRASS)
    return s


def boiler(step=0.0, bob=0.0, swell=1.0, flare=0.0, lean=0.0):
    s = Scene()
    for side in (-1, 1):
        lift = max(0.0, step * side) * 4
        swing = step * side * 6
        s.add(capsule((side * 14, 16, 0), (side * 15, 5 + lift, swing), 5.5), IRON)
        s.add(box((side * 15, 3.5 + lift, swing + 3), (7.5, 3.5, 9), 2.5), RUST)
    y, r = bob, 23.0 * swell
    roll = step * 1.5
    seams = lambda q: 1.5 * (np.abs(np.arctan2(q[:, 0], q[:, 2]) % (math.pi / 3) - math.pi / 6) < 0.035)
    s.add(cone(14 + y, 54 + y, r, r, x=roll, z=lean * 3), RUST, band=seams)
    s.add(oval((roll, 14 + y, lean * 3), (r, 6, r)), IRON)
    s.add(oval((roll, 54 + y, lean * 3), (r, 11 * swell, r)), IRON)
    for at in (17, 52):
        s.add(cone(at + y - 2, at + y + 2.5, r + 1.6, r + 1.6, x=roll, z=lean * 3), IRON)
        for k in range(10):
            a = k / 10 * math.tau + 0.3
            s.add(ball((roll + math.sin(a) * (r + 1.8), at + y, lean * 3 + math.cos(a) * (r + 1.8)), 1.7), BRASS)
    z = r + lean * 3
    s.add(cone(60 + y, 76 + y, 6.5, 6.0, x=roll - 6, z=-8), IRON)
    s.add(cone(74 + y, 79 + y, 8.5, 8.5, x=roll - 6, z=-8), RUST)
    s.add(ball((roll + 9, 63 + y, -2), 5), BRASS)
    dial = (roll, 45 + y, z + 1)
    s.add(oval(dial, (11, 11, 3.5)), PALE)
    s.add(ring((dial[0], dial[1], dial[2] + 2), 11.0, 2.0, (0, 0, 1)), BRASS)
    a = -1.0 + 2.2 * flare + step * 0.2
    tip = (dial[0] + math.sin(a) * 8, dial[1] + math.cos(a) * 8, dial[2] + 4.5)
    s.add(capsule((dial[0], dial[1], dial[2] + 4.5), tip, 1.2), (150, 24, 30), flat=True)
    s.add(ball((dial[0], dial[1], dial[2] + 4.5), 2.0), IRON)
    s.add(box((roll, 25 + y, z - 0.5), (13 + flare * 2, 8 + flare * 2, 3), 2), SOOT)
    s.add(box((roll, 24 + y, z + 1.2), (10.5 + flare * 2, 5.5 + flare * 2, 2), 1), FIRE, flat=True)
    s.add(box((roll, 21 + y, z + 2.0), (9 + flare * 2, 2.4 + flare * 3, 1.5), 1), FLAME, flat=True)
    for k in (-1, 0, 1):
        s.add(box((roll + k * 5.5, 25 + y, z + 3.6), (1.2, 8 + flare * 2, 1.2), 0.6), IRON)
    for side in (-1, 1):
        hand = (roll + side * (r + 8), 24 + y + flare * 16, 4 + step * side * 5)
        s.add(capsule((roll + side * r * 0.9, 38 + y, 0), hand, 3.6), IRON)
        s.add(ball(hand, 5.0), RUST)
    return s


def walk_signalman(f):
    k = f / FRAMES * math.tau
    return dict(step=math.sin(k), bob=abs(math.cos(k)) * 2 - 1)


def walk_winder(f):
    k = f / FRAMES * math.tau
    return dict(step=math.sin(k), bob=abs(math.sin(k)) * 3, turn=f / FRAMES * math.pi, lean=0.3)


def walk_boiler(f):
    k = f / FRAMES * math.tau
    return dict(step=math.sin(k), bob=abs(math.cos(k)) * 2.5 - 1)


STRIKE_SIGNALMAN = [
    dict(), dict(raise_=0.4, lean=-0.3), dict(raise_=0.9, lean=-0.6), dict(raise_=1.0, reach=0.2, lean=-0.6),
    dict(raise_=0.3, reach=1.0, lean=0.8), dict(raise_=-0.6, reach=1.2, lean=1.4), dict(raise_=-0.3, reach=0.8, lean=0.8), dict(),
]
STRIKE_WINDER = [
    dict(), dict(lean=-0.4, turn=0.4), dict(lean=-0.6, turn=0.8, bob=2), dict(lean=0.4, reach=0.6, turn=1.3, bob=5),
    dict(lean=1.0, reach=1.0, turn=1.8, bob=4), dict(lean=0.8, reach=1.0, turn=2.3), dict(lean=0.3, reach=0.4, turn=2.7), dict(),
]
STRIKE_BOILER = [
    dict(), dict(swell=1.04, flare=0.2, bob=-2), dict(swell=1.1, flare=0.4, bob=-3), dict(swell=1.16, flare=0.7, bob=-3),
    dict(swell=1.08, flare=1.3, bob=4, lean=1.0), dict(swell=1.0, flare=1.5, bob=2, lean=1.6),
    dict(swell=1.0, flare=0.8, lean=0.6), dict(),
]


def main(root=ROOT):
    for name, draw, walk, strike in (
        ("signalman", signalman, walk_signalman, STRIKE_SIGNALMAN),
        ("winder", winder, walk_winder, STRIKE_WINDER),
        ("boiler", boiler, walk_boiler, STRIKE_BOILER),
    ):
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
    main()

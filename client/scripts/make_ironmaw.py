#!/usr/bin/env python3
"""Draw Ironmaw (DG-215): an iron lion with a trap for a jaw and a mane of loose needles that
stands along the field of the magnet inside it.

Regenerate:  python3 client/scripts/make_ironmaw.py [folder]
"""
import math
import os
import pathlib
import sys
from multiprocessing import Pool

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.environ.get("SCRIPTS", HERE))
from make_headstone import png
from pad_sprites import read_png, write_png
from make_railway import LIGHT, OUTLINE, PITCH, Scene, ball, box, capsule, grow, length, oval, ring
from make_slimeling import FRAMES, WAYS

SIZE, FOOT = 180, 160
HIDE = [(26, 26, 38), (46, 48, 64), (74, 80, 100), (112, 122, 142), (172, 184, 198)]
PLATE = [(38, 38, 52), (66, 72, 92), (102, 112, 134), (150, 162, 180), (214, 224, 232)]
DARK = [(14, 13, 20), (24, 24, 34), (38, 39, 52), (56, 59, 76), (86, 91, 108)]
COPPER = [(56, 26, 22), (104, 50, 32), (156, 84, 46), (202, 126, 66), (242, 186, 114)]
TOOTH = [(92, 88, 92), (140, 138, 138), (190, 188, 180), (228, 226, 214), (252, 250, 240)]
NEEDLE = [(34, 40, 56), (60, 74, 98), (96, 118, 144), (146, 174, 196), (214, 236, 244)]
CORE, HOT, EYE = (38, 190, 222), (196, 250, 255), (255, 196, 40)
MOUTH = (18, 40, 58)


def turned(sdf, at, pitch=0.0, roll=0.0):
    """`sdf` turned about `at`: nose down by `pitch`, over to one side by `roll`."""
    a, b = math.cos(pitch), math.sin(pitch)
    c, d = math.cos(roll), math.sin(roll)
    back = np.array([[1, 0, 0], [0, a, b], [0, -b, a]]) @ np.array([[c, d, 0], [-d, c, 0], [0, 0, 1]])
    at = np.asarray(at, float)
    return lambda p: sdf((p - at) @ back.T + at)


def put(v, at, pitch=0.0, roll=0.0):
    """Where a point goes when `turned` turns what it is on."""
    a, b = math.cos(pitch), math.sin(pitch)
    c, d = math.cos(roll), math.sin(roll)
    back = np.array([[1, 0, 0], [0, a, b], [0, -b, a]]) @ np.array([[c, d, 0], [-d, c, 0], [0, 0, 1]])
    return (np.asarray(v, float) - at) @ back + at


class Beast(Scene):
    def __init__(self):
        super().__init__()
        self.needles = []


def ironmaw(step=None, bob=0.0, gape=0.18, nod=0.0, reach=0.0, rear=0.0, bristle=0.0, shake=0.0, sway=0.0, blaze=0.0, crouch=0.0):
    s = Beast()
    y, z = bob - crouch * 9, reach * 13
    s.add(oval((0, 57 + y, -20), (25, 23, 42)), HIDE)
    s.add(oval((0, 60 + y, 14 + z * 0.4), (31, 27, 25)), HIDE)
    for k in range(4):
        at = -6 - 15 * k
        s.add(turned(box((0, 78 + y - k * 1.6, at), (17 - k * 2, 3.2, 8.4), 2.6), (0, 78 + y, at), -0.16), PLATE)
    s.add(ball((0, 82 + y, -27), 6.5), CORE, flat=True)
    s.add(ring((0, 82 + y, -27), 7.4, 2.4, (0, 1, 0)), COPPER)

    for side in (-1, 1):
        for fore in (True, False):
            swing = lift = 0.0
            if step is not None:
                a = step * math.tau + (0 if (side > 0) == fore else math.pi)
                swing, lift = math.cos(a) * 10, max(0.0, math.sin(a)) * 7
            if fore:
                up = rear * (1.0 if side > 0 else 0.25)
                hip = (side * 30, 62 + y, 16 + z * 0.4)
                knee = np.array((side * 38, 36 + y * 0.6 + lift * 0.6 + up * 22, 12 + swing * 0.5 + up * 14))
                foot = np.array((side * 37, 7 + lift + up * 40, 24 + swing + up * 22))
                s.add(oval(hip, (14.5, 17, 15)), PLATE)
                s.add(ball((side * 41, 65 + y, 24 + z * 0.4), 4.2), COPPER)
                s.add(capsule(hip, knee, 11, 8.5), HIDE)
                s.add(capsule(knee, foot, 7.6, 9.5), DARK)
                for k in range(3):
                    s.add(ring(knee + (foot - knee) * (0.22 + 0.2 * k), 9.0, 2.2, foot - knee), COPPER)
            else:
                hip = (side * 21, 54 + y, -46)
                knee = np.array((side * 28, 32 + y * 0.5 + lift * 0.5, -36 + swing * 0.5))
                foot = np.array((side * 27, 6 + lift, -48 + swing))
                s.add(oval(hip, (13, 19, 17)), PLATE)
                s.add(capsule(hip, knee, 10, 7), HIDE)
                s.add(capsule(knee, foot, 6.2, 7.5), DARK)
            foot = foot + (0, 0, 5)
            s.add(oval(foot, (11.5, 7.0, 11)), PLATE)
            for k in (-1, 0, 1):
                toe = foot + (k * 7.2, -1.4, 8.6)
                s.add(ball(toe, 4.4), PLATE)
                s.add(capsule(toe + (0, 0.4, 3), toe + (0, -3.4, 9.5), 2.4, 0.7), TOOTH)

    tail = [np.array((0, 68 + y, -56)), np.array((sway * 8 + 10, 72 + y, -72)), np.array((sway * 18 + 26, 86 + y, -77)), np.array((sway * 24 + 38, 106 + y, -70))]
    for a, b, ra, rb in zip(tail, tail[1:], (5.4, 4.4, 3.6), (4.4, 3.6, 3.0)):
        s.add(capsule(a, b, ra, rb), DARK)
        s.add(ring((a + b) / 2, (ra + rb) / 2 + 0.6, 1.8, b - a), COPPER)
    for side in (-1, 1):
        s.add(capsule(tail[-1], tail[-1] + (side * 7, 8, 0), 3.4, 3.0), PLATE)
        s.add(capsule(tail[-1] + (side * 7, 8, 0), tail[-1] + (side * 4.5, 18, 0), 3.0, 1.0), TOOTH)

    neck = np.array((0, 74.0 + y + rear * 8, 24 + z * 0.7))
    h = lambda v: put(np.asarray(v, float) + (0, y + rear * 10, z), neck, nod, shake * 0.22)
    big = 1.16
    on = lambda f: turned(lambda p: f((p - neck) / big + neck) * big, neck, nod, shake * 0.22)
    d = np.array((0, y + rear * 10, z))
    s.add(on(oval(d + (0, 76, 36), (21, 19, 20))), HIDE)
    s.add(on(box(d + (0, 84, 45), (15, 6, 15), 5)), PLATE)
    s.add(on(box(d + (0, 74.5, 60), (10.5, 6.6, 13), 4.5)), PLATE)
    s.add(on(box(d + (0, 77, 72.6), (6.5, 3.6, 2.6), 2)), DARK)
    for side in (-1, 1):
        s.add(on(capsule(d + (side * 2.5, 82.5, 61), d + (side * 17, 92.5, 50), 3.6, 3.2)), PLATE)
        s.add(on(oval(d + (side * 9.8, 82.0, 59.0), (5.2, 4.0, 3.6))), DARK)
        s.add(on(oval(d + (side * 9.6, 81.6, 61.4), (4.0, 2.5, 2.8))), EYE, flat=True)
        s.add(on(capsule(d + (side * 15, 92, 38), d + (side * 21, 102, 33), 5.0, 2.6)), PLATE)
        s.add(on(oval(d + (side * 12.5, 70, 56), (8, 8, 11))), PLATE)

    hinge = d + (0, 68, 44)
    low = gape * 0.80
    jaw = lambda f: on(turned(f, hinge, low))
    s.add(on(oval(d + (0, 64 - gape * 6, 53), (13.5, 7 + gape * 8, 12))), MOUTH, flat=True)
    s.add(on(oval(d + (0, 63 - gape * 8, 57), (8.5, 2 + gape * 9, 9))), CORE, flat=True)
    if blaze > 0:
        s.add(on(ball(d + (0, 62 - gape * 8, 60 + blaze * 5), 4 + blaze * 7)), HOT, flat=True)
    s.add(jaw(box(d + (0, 55.5, 60), (17.5, 4.4, 17), 4)), DARK)
    s.add(jaw(box(d + (0, 54, 75), (14, 5.6, 4.5), 3)), PLATE)
    for side in (-1, 1):
        s.add(jaw(capsule(d + (side * 19, 66, 44), d + (side * 16.5, 57, 70), 5.0, 4.2)), PLATE)
        s.add(on(oval(d + (side * 21.5, 68, 45), (4.5, 9.6, 9.6))), COPPER)
        for k in range(8):
            a = k / 8 * math.tau + gape * 1.4
            s.add(on(ball(d + (side * 22, 68 + math.sin(a) * 10, 45 + math.cos(a) * 10), 2.5)), COPPER)
        s.add(on(ball(d + (side * 25.5, 68, 45), 3.6)), DARK)
        for k in range(4):
            root = d + (side * (15.6 - k * 0.5), 58, 54 + k * 6.6)
            s.add(jaw(capsule(root, root + (-side * 0.6, 8.6 + (k == 3) * 5, 0.8), 3.2, 0.7)), TOOTH)
        for k in range(3):
            root = d + (side * (11.6 - k * 0.8), 69, 57 + k * 6.6)
            s.add(on(capsule(root, root + (side * 0.8, -8.0 - (k == 2) * 5, 0.8), 3.0, 0.7)), TOOTH)
    for k in (-1, 1):
        s.add(jaw(capsule(d + (k * 4.8, 58, 76), d + (k * 4.8, 65.5, 77), 2.8, 0.7)), TOOTH)
        s.add(on(capsule(d + (k * 4.0, 69, 72), d + (k * 4.0, 63, 73), 2.6, 0.7)), TOOTH)

    r = np.random.default_rng(7)
    for row, (count, long, back, lean) in enumerate(((26, 27, 34, 0.05), (30, 36, 28, 0.35), (32, 42, 21, 0.62), (28, 40, 13, 0.95))):
        for k in range(count):
            a = (k + 0.5 * (row % 2) + r.uniform(-0.25, 0.25)) / count * math.tau
            out = np.array((math.sin(a), math.cos(a) * 0.95, 0.0))
            most = long * (1 + 0.34 * bristle) * r.uniform(0.82, 1.14) * (1.0 + 0.16 * math.cos(a))
            root = np.array((0, 73.0, back)) + out * (19 + row)
            mid = root + out * most * 0.55 + (0, 0, -most * lean * 0.32)
            slack = (1 - bristle) * 0.16
            tip = mid + out * most * 0.45 + (0, -most * slack, -most * lean * (0.30 + 0.34 * (1 - bristle)))
            s.needles.append((h(root), h(mid), h(tip), 2.7 + 0.3 * (row % 2), math.sin(a), k))
    return s


def seen(way):
    dx, dy = WAYS[way]
    n = math.hypot(dx, dy)
    dx, dy = dx / n, dy / n
    return np.array([[dy, 0, -dx], [0, 1, 0], [dx, 0, dy]])


UP = np.array([0, math.cos(PITCH), -math.sin(PITCH)])
RAY = np.array([0, -math.sin(PITCH), -math.cos(PITCH)])


def render(scene, way, dress):
    """As `make_railway.render`, with the needles laid in by depth: a hundred more solids would be
    a hundred times as slow."""
    to_local = seen(way)
    px, py = np.meshgrid(np.arange(SIZE), np.arange(SIZE))
    px, py = px.ravel(), py.ravel()
    middle = 9 * WAYS[way][0]
    start = np.outer(px - SIZE / 2 + 0.5 + middle, [1.0, 0, 0]) + np.outer(FOOT - py - 0.5, UP) - RAY * 200

    def march(live, t, near):
        hit = np.zeros(len(px), bool)
        for _ in range(80):
            p = (start[live] + t[live, None] * RAY) @ to_local.T
            d = scene.field(p).min(1)
            hit[live[d < near]] = True
            t[live] += np.maximum(d * 0.85, 0.2)
            live = live[(d >= near) & (t[live] < 330)]
            if not len(live):
                break
        return hit

    # Every fourth ray first, stopped a little short; the rest start where their neighbours stopped.
    few = np.nonzero((px % 4 == 2) & (py % 4 == 2))[0]
    t = np.full(len(px), 90.0)
    close = march(few, t, 5.0)
    rough = np.where(close, t, 1e9).reshape(SIZE, SIZE)[2::4, 2::4]
    wide = np.pad(rough, 1, constant_values=1e9)
    rough = np.min([wide[1 + j:1 + j + rough.shape[0], 1 + i:1 + i + rough.shape[1]] for i in (-1, 0, 1) for j in (-1, 0, 1)], 0)
    t = rough.repeat(4, 0).repeat(4, 1).ravel() - 7
    hit = march(np.nonzero(t < 1e8)[0], t, 0.25)
    img, depth = np.zeros((SIZE, SIZE, 4), np.uint8), np.full((SIZE, SIZE), 1e9)
    idx = np.nonzero(hit)[0]
    p = (start[idx] + t[idx, None] * RAY) @ to_local.T
    part = scene.field(p).argmin(1)
    for i, (sdf, ramp, flat, _) in enumerate(scene.parts):
        of = part == i
        if not of.any():
            continue
        q, at = p[of], idx[of]
        if flat:
            colour = np.tile(np.array(dress["flat"].get(ramp, ramp), np.uint8), (len(q), 1))
        else:
            n = np.stack([sdf(q + np.eye(3)[k] * 0.5) - sdf(q - np.eye(3)[k] * 0.5) for k in range(3)], 1)
            n /= np.maximum(length(n), 1e-6)[:, None]
            tone = 0.7 + 3.3 * np.clip((n @ to_local) @ LIGHT, 0, 1) + 0.5 * np.clip(n[:, 1], 0, 1)
            tone = np.clip(np.round(tone), 0, 4).astype(int)
            colour = dress["solid"](ramp, q)[np.arange(len(q)), tone]
        img[py[at], px[at], :3], img[py[at], px[at], 3] = colour, 255
        depth[py[at], px[at]] = t[at]

    def flat_at(v):
        w = np.asarray(v) @ to_local
        return np.array((w[0] - middle + SIZE / 2 - 0.5, FOOT - 0.5 - w @ UP, 200 + w @ RAY))

    strokes = []
    for root, mid, tip, wide, side, k in scene.needles:
        a, m, b = flat_at(root), flat_at(mid), flat_at(tip)
        strokes.append((a[2] + b[2], a, m, b, wide, side, k))
    for _, a, m, b, wide, side, k in sorted(strokes, key=lambda v: -v[0]):
        ramp = np.array(dress["needle"](side), np.uint8)
        n = int(max(np.abs(b[:2] - a[:2]).max(), 4) * 1.6)
        done = {}
        for i in range(n + 1):
            u = i / n
            at = a + (m - a) * (u / 0.55) if u < 0.55 else m + (b - m) * ((u - 0.55) / 0.45)
            half = wide * (1 - u) ** 0.6 * 0.62
            along = (b - a)[:2] / max(np.hypot(*(b - a)[:2]), 1e-6)
            across = np.array((-along[1], along[0]))
            lit = across if across @ (LIGHT[0], -LIGHT[1]) > 0 else -across
            for w in np.arange(-half - 0.9, half + 0.95, 0.5):
                x, y = np.round(at[:2] + lit * w).astype(int)
                if not (0 <= x < SIZE and 0 <= y < SIZE) or depth[y, x] < at[2] - 1.0 and (y, x) not in done:
                    continue
                edge = abs(w) > half
                if edge and (y, x) in done:
                    continue
                tone = min(4, max(0, int(round(1.2 + 1.6 * (w > 0) + u * 2.2 - (k % 3 == 0)))))
                img[y, x, :3], img[y, x, 3] = (OUTLINE if edge else ramp[tone]), 255
                depth[y, x], done[(y, x)] = at[2], True

    solid = img[..., 3] > 0
    for ax, by in ((0, 1), (0, -1), (1, 1), (1, -1)):
        behind = solid & np.roll(solid, by, ax) & (depth - np.roll(depth, by, ax) > 6.0)
        img[behind, :3] = OUTLINE
    img[grow(np.pad(solid, 1))[1:-1, 1:-1] & ~solid] = (*OUTLINE, 255)
    return img


def plain(ramp, q):
    return np.tile(np.array(ramp, np.uint8), (len(q), 1, 1))


RED = [(52, 14, 22), (104, 22, 32), (162, 36, 42), (212, 66, 60), (252, 148, 128)]
BLUE = [(14, 22, 62), (24, 44, 116), (38, 78, 172), (74, 126, 218), (160, 204, 255)]
EMBER = [(70, 14, 16), (146, 30, 18), (224, 74, 22), (255, 152, 44), (255, 234, 160)]
SOOTY = {id(HIDE): DARK, id(PLATE): HIDE}


def halved(ramp, q):
    """One side of it north and the other south, and bare iron where they meet."""
    out = plain(ramp, q)
    if ramp is HIDE or ramp is PLATE or ramp is DARK:
        out[q[:, 0] > 2.5], out[q[:, 0] < -2.5] = np.array(RED, np.uint8), np.array(BLUE, np.uint8)
    return out


ITSELF = dict(flat={}, solid=plain, needle=lambda side: NEEDLE)
POLES = dict(flat={CORE: (236, 236, 250), HOT: (255, 255, 255), EYE: (255, 244, 170)}, solid=halved, needle=lambda side: RED if side > 0 else BLUE)
BURNT = dict(flat={CORE: (255, 112, 24), HOT: (255, 236, 150), EYE: (255, 70, 30)}, solid=lambda ramp, q: plain(SOOTY.get(id(ramp), ramp), q), needle=lambda side: EMBER)

LOOKS = {"ironmaw": ITSELF, "ironmaw_poles": POLES, "ironmaw_mane": BURNT}
wave = lambda f, k=1: math.sin(f / FRAMES * math.tau * k)
CLIPS = {
    "attack": [dict(), dict(crouch=0.5, rear=0.3, gape=0.3), dict(rear=1.0, gape=0.5, bristle=0.4), dict(rear=0.9, gape=0.7, reach=0.3, bristle=0.5),
               dict(rear=0.1, reach=1.0, gape=0.6, nod=0.12, crouch=0.5), dict(reach=0.9, gape=0.3, nod=0.16, crouch=0.7), dict(reach=0.4, crouch=0.3), dict()],
    "devour": [dict(), dict(gape=0.5, rear=0.3, nod=-0.1), dict(gape=0.95, rear=0.6, nod=-0.22, bristle=0.4), dict(gape=1.0, reach=0.7, rear=0.3, nod=-0.1, bristle=0.5),
               dict(gape=0.0, reach=1.0, nod=0.10, crouch=0.4), dict(gape=0.05, reach=0.8, shake=1.0, crouch=0.3), dict(gape=0.1, reach=0.5, shake=-1.0), dict()],
    "reactor_roar": [dict(), dict(crouch=0.5, gape=0.1, bristle=0.2, nod=0.1), dict(crouch=0.7, gape=0.3, bristle=0.5, nod=0.14, blaze=0.2), dict(gape=0.8, rear=0.5, nod=-0.2, bristle=0.9, blaze=0.6),
                     dict(gape=1.0, rear=0.6, nod=-0.26, bristle=1.0, blaze=1.0, shake=0.3), dict(gape=1.0, rear=0.6, nod=-0.24, bristle=1.0, blaze=0.9, shake=-0.3),
                     dict(gape=0.6, rear=0.3, bristle=0.5, blaze=0.3), dict(bristle=0.15)],
}


def walk(f):
    return dict(step=f / FRAMES, bob=abs(wave(f)) * 2 - 1, sway=wave(f), nod=wave(f, 2) * 0.03)


def picture(pose, way="south", look="ironmaw"):
    return render(ironmaw(**pose), way, LOOKS[look])


STUCK = {
    "blade": [
        "......kk",
        ".....kwk",
        "....kwsk",
        "...kwsk.",
        "k.kwsk..",
        "kgwsk...",
        ".kgk....",
        "khkgk...",
        "hhk.k...",
        "kk......",
    ],
    "plate": [
        ".kk..kk.",
        "kwwkkssk",
        "kwwsssdk",
        "kwssssdk",
        ".kwssdk.",
        ".kwssdk.",
        ".kssddk.",
        "..kddk..",
        "...kk...",
    ],
}


def stuck(path, art):
    """Two of the picture's pixels to a dot, so it stands out against the needles."""
    tones, size = {"k": (14, 12, 18), "w": (244, 246, 250), "s": (176, 186, 200), "d": (104, 114, 134), "g": (224, 172, 62), "h": (120, 72, 40), "n": (46, 54, 76), "r": (240, 62, 50)}, 24
    out = bytearray(size * size * 4)
    top, left = size - len(art) * 2, (size - len(art[0]) * 2) // 2
    for y in range(len(art) * 2):
        for x in range(len(art[0]) * 2):
            c = art[y // 2][x // 2]
            if c != ".":
                at = ((top + y) * size + left + x) * 4
                out[at : at + 4] = bytes((*tones[c], 255))
    write_png(path, size, size, bytes(out))


def struck_out(art):
    """The blade gone dull, with a red line through it: whoever wears it has no weapon."""
    rows = [list(row.translate(str.maketrans("wsgh", "ddnn"))) for row in art]
    for y, row in enumerate(rows):
        for x in (y - 2, y - 1, y):
            if 0 <= x < len(row):
                row[x] = "r"
    return ["".join(row) for row in rows]


def seen_again(path):
    w, h, px = read_png(pathlib.Path(path))
    return np.frombuffer(px, np.uint8).reshape(h, w, 4).copy()


def turning(was, now, order, to, edge):
    """`now` where `order` is under `to`, and a bright line where it is coming through."""
    out = np.where((order < to)[..., None], now, was)
    line = (order >= to - 0.07) & (order < to) & (out[..., 3] > 0) & (to < 1.05)
    if edge:
        out[line, :3] = edge
    return out


def changes(root):
    """How it goes from each look to the next, and the first of the next showing in an attack."""
    ys, xs = np.mgrid[0:SIZE, 0:SIZE]
    grain = np.random.default_rng(5).random((SIZE // 3, SIZE // 3)).repeat(3, 0).repeat(3, 1)
    seam = np.abs(xs - SIZE / 2) / 84 + grain * 0.12
    neck = np.hypot(xs - SIZE / 2, ys - 92) / 100 + grain * 0.10
    for before, look, order, edge in (("ironmaw", "ironmaw_poles", seam, (255, 250, 236)), ("ironmaw_poles", "ironmaw_mane", neck, (255, 236, 150))):
        frames = lambda at: [f"{root}/{at}/rotations/south.png"] + [f"{root}/{at}/animations/attack/south/frame_{f:03d}.png" for f in range(FRAMES)]
        pairs = [(seen_again(a), seen_again(b)) for a, b in zip(frames(before), frames(look))]
        for clip, drawn in (
            ("change", [turning(*pairs[0], order, (f + 1) / FRAMES * 1.2, edge) for f in range(FRAMES)]),
            ("showing", [turning(was, now, order, 0.24, None) for was, now in pairs]),
        ):
            os.makedirs(f"{root}/{look}/animations/{clip}/south", exist_ok=True)
            for f, img in enumerate(drawn):
                png(f"{root}/{look}/animations/{clip}/south/frame_{f:03d}.png", img)


def one(job):
    path, pose, way, look = job
    if os.environ.get("KEEP") and os.path.exists(path):
        return
    os.makedirs(os.path.dirname(path), exist_ok=True)
    png(path, picture(pose, way, look))


def jobs(root):
    for look in LOOKS:
        at = os.path.join(root, look)
        ways = WAYS if look == "ironmaw" else ["south"]
        yield from ((f"{at}/rotations/{way}.png", {}, way, look) for way in ways)
        yield from ((f"{at}/animations/{clip}/south/frame_{f:03d}.png", p, "south", look) for clip, poses in CLIPS.items() for f, p in enumerate(poses))
        yield from ((f"{at}/animations/walk/{way}/frame_{f:03d}.png", walk(f), way, look) for way in ways for f in range(FRAMES) if look == "ironmaw")


def main():
    root = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "../crates/meld-client/assets/bosses")
    with Pool(4) as pool:
        pool.map(one, list(jobs(root)), chunksize=2)
    changes(root)
    for name, art in STUCK.items():
        stuck(pathlib.Path(root, "ironmaw_poles", f"{name}.png"), art)
    stuck(pathlib.Path(root, "ironmaw_poles", "gone.png"), struck_out(STUCK["blade"]))


if __name__ == "__main__":
    main()

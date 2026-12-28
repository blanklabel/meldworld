#!/usr/bin/env python3
"""Draw what lives on Ometus's floor (DG-100): the Echo, a gray copy of every hero; the Late One, a
stone giant under a stopped clock; and the Undone, broken and mended with gold and never quite
finished falling apart.

Regenerate:  python3 client/scripts/make_echoes.py
then:        python3 client/scripts/sync_creature_chars.py
"""
import os
import pathlib
from concurrent.futures import ProcessPoolExecutor

import numpy as np

from make_headstone import SIZE, X, Y, grow, noise, png
from pad_sprites import read_png

ASSETS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../crates/meld-client/assets")
WAYS = ["south", "south-east", "east", "north-east", "north", "north-west", "west", "south-west"]
FRAMES = 8

ASH = [(14, 16, 28), (44, 48, 70), (88, 94, 124), (146, 154, 186), (214, 222, 244)]
STONE = [(8, 8, 16), (22, 22, 38), (42, 42, 66), (70, 70, 102), (116, 118, 156)]
PORCELAIN = [(34, 30, 52), (92, 86, 118), (150, 146, 172), (204, 202, 216), (246, 244, 248)]
GOLD = [(120, 74, 18), (206, 148, 40), (255, 214, 104), (255, 244, 190)]


def load(path):
    w, h, px = read_png(pathlib.Path(path))
    img, off = np.frombuffer(bytes(px), np.uint8).reshape(h, w, 4), (w - SIZE) // 2
    return img[off : off + SIZE, off : off + SIZE].copy()


def light(img):
    return (img[..., :3] @ np.array([0.30, 0.55, 0.15])) / 255.0


def ramped(img, ramp, lift=1.0):
    """The picture in one material, its own light and shade kept."""
    solid = img[..., 3] >= 128
    v = light(img)
    top = np.percentile(v[solid], 97) if solid.any() else 1.0
    tone = np.clip(v / max(top, 0.05) * lift, 0, 1) * 4
    out = np.zeros_like(img)
    out[..., :3] = np.array(ramp, np.uint8)[np.round(tone).astype(int)]
    out[..., 3] = np.where(solid, 255, 0)
    return out


def feet(solid):
    rows = np.where(solid.any(1))[0]
    return (rows[0], rows[-1]) if len(rows) else (0, SIZE - 1)


def echo(img, f, way):
    out = ramped(img, ASH, 1.05)
    solid = out[..., 3] > 0
    top, foot = feet(solid)
    gone = np.clip((Y - (foot - 0.30 * (foot - top))) / (0.30 * (foot - top)), 0, 1)
    out[solid & ((X + Y) % 2 == 0) & (gone > 0.25)] = 0
    out[solid & (X % 2 == 0) & (gone > 0.72)] = 0
    return out


CRACKS = (noise(41, 13) + noise(57, 21)) / 2
STEEP = np.hypot(*np.gradient(CRACKS))
CRACKED = (np.abs(CRACKS - np.median(CRACKS)) < 0.6 * STEEP) & (STEEP > np.percentile(STEEP, 18))


def seams(solid, dx, dy):
    """Cracks that stay where they are on the body as it moves."""
    return solid & np.roll(CRACKED, (dy, dx), (0, 1))


def middle(solid):
    ys, xs = np.nonzero(solid)
    return int(xs.mean()), int(ys.min())


def gilded(out, where, bright=1):
    shade = np.where(light(out) > 0.30, bright + 1, bright)
    out[where, :3] = np.array(GOLD, np.uint8)[np.clip(shade, 0, 3)][where]


def late(img, f, way):
    out = ramped(img, STONE, 1.15)
    solid = out[..., 3] > 0
    cx, top = middle(solid)
    inner = solid & ~grow(~solid)
    gilded(out, seams(inner, cx - 92, top - 52))
    wide = 0.55 if way in ("east", "west") else 1.0
    r = np.hypot((X - cx) / wide, Y - top - 14)
    turn = np.degrees(np.arctan2(Y - top - 14, (X - cx) / wide)) % 30
    dial = (np.abs(r - 34) < 1.3) | ((np.abs(r - 29.5) < 2.4) & ((turn < 3.5) | (turn > 26.5)))
    rim = grow(dial) & ~dial
    back = ~solid & (Y < top + 26)
    out[back & rim] = (*GOLD[0], 255)
    out[back & dial] = (*GOLD[2], 255)
    return out


PIECES = [(-15, 12, 9, 8, -7, -5), (13, 4, 8, 9, 8, -7), (-8, -3, 7, 6, -3, -11), (15, 26, 7, 8, 10, 0), (-17, 34, 7, 9, -9, 1), (5, 46, 8, 7, 4, 4)]


def undone(img, f, way):
    out = ramped(img, PORCELAIN, 1.0)
    solid = out[..., 3] > 0
    cx, top = middle(solid)
    inner = solid & ~grow(~solid)
    gilded(out, seams(inner, cx - 92, top - 52))
    whole = out.copy()
    for k, (px, py, w, h, dx, dy) in enumerate(PIECES):
        far = 0.55 + 0.45 * np.sin((f / FRAMES + k / len(PIECES)) * 2 * np.pi)
        cut = np.abs((X - cx - px) + 0.4 * (Y - top - py)) <= w / 2
        cut &= np.abs(Y - top - py) <= h / 2
        cut &= whole[..., 3] > 0
        out[cut] = 0
        ys, xs = np.nonzero(cut)
        ty, tx = ys + round(dy * far), xs + round(dx * far)
        ok = (ty >= 0) & (ty < SIZE) & (tx >= 0) & (tx < SIZE)
        out[ty[ok], tx[ok]] = whole[ys[ok], xs[ok]]
        edge = np.zeros((SIZE, SIZE), bool)
        edge[ty[ok], tx[ok]] = True
        edge &= grow(~edge)
        gilded(out, edge, 0)
    return out


def jobs():
    heroes = sorted(os.listdir(os.path.join(ASSETS, "characters")))
    for hero in heroes:
        if os.path.isdir(os.path.join(ASSETS, "characters", hero, "animations/attack")):
            yield f"grey_echo_{hero}", f"characters/{hero}", echo
    yield "late_one", "creatures/dune_colossus_pack_leader", late
    yield "undone", "creatures/ice_revenant", undone


def draw(job):
    name, source, how = job
    source, to = os.path.join(ASSETS, source), os.path.join(ASSETS, "creatures", name)

    def each(rel, f, way):
        path = os.path.join(to, rel)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        png(path, how(load(os.path.join(source, rel)), f, way))

    for way in WAYS:
        each(f"rotations/{way}.png", 0, way)
        for f in range(FRAMES):
            each(f"animations/walk/{way}/frame_{f:03d}.png", f, way)
    for f in range(FRAMES):
        each(f"animations/attack/south/frame_{f:03d}.png", f, "south")
    return name


def main():
    with ProcessPoolExecutor(5) as pool:
        for name in pool.map(draw, jobs()):
            print(name, flush=True)


if __name__ == "__main__":
    main()

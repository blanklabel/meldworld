#!/usr/bin/env python3
"""Draw one of Nestiph's pods, ripe and cut down.

Canvas, footing and PNG writer are make_headstone.py's. Needs only numpy.

Regenerate:  python3 client/scripts/make_pod.py
Writes assets/fx/words/pod_{ripe,cut}.png.
"""
import os

import numpy as np

from make_headstone import CX, FOOT, OUT, SIZE, X, Y, grow, line, noise, png, shift

OUTLINE = (22, 18, 20)
RIND = [(58, 42, 62), (92, 68, 90), (134, 104, 118), (174, 144, 142), (210, 188, 172), (242, 230, 206)]
DRY = [(52, 40, 40), (84, 64, 56), (120, 94, 74), (156, 128, 98), (192, 166, 128)]
FLESH = [(38, 66, 40), (66, 116, 50), (120, 178, 60), (190, 230, 96), (240, 255, 184)]
ROOT = [(40, 30, 34), (66, 50, 48), (96, 76, 62)]


def paint(img, where, tone, colours):
    step = np.clip(np.round(tone), 0, len(colours) - 1).astype(int)
    for i, c in enumerate(colours):
        img[where & (step == i)] = (*c, 255)


def roots(img, reach):
    rng = np.random.default_rng(5)
    for k in range(9):
        side = -1 if k % 2 else 1
        x, y, pts = CX + side * rng.uniform(2, 14), FOOT - 9.0, []
        for _ in range(7):
            pts.append((x, min(y, FOOT)))
            x += side * rng.uniform(2, reach / 5)
            y += rng.uniform(0, 3.4)
        m = line(pts, 3)
        img[m] = (*ROOT[1], 255)
        img[line([(a, b - 1) for a, b in pts])] = (*ROOT[2], 255)


def ripe():
    img = np.zeros((SIZE, SIZE, 4), np.uint8)
    roots(img, 26)
    cy, rx, ry = 95, 29, 43
    dx, dy = (X - CX) / rx, (Y - cy) / ry
    waist = 1.0 - 0.30 * np.clip(-dy, 0, 1) ** 1.5
    d = np.sqrt((dx / waist) ** 2 + dy**2)
    body = d <= 1.0
    ribs = np.cos(dx / np.sqrt(np.clip(1.05 - dy**2, 0.05, 1)) * 7.0)
    tone = 3.1 - dx * 1.5 - dy * 1.1 - d**3 * 1.3 + ribs * 0.7 + (noise(41, 5) - 0.5) * 1.3
    paint(img, body, tone, RIND)
    lip = np.abs(X - CX - 2 - np.sin(Y / 7.0) * 2.5)
    wide = 9.5 * np.sqrt(np.clip(1 - ((Y - 97) / 34.0) ** 2, 0, 1))
    gap = body & (lip <= wide)
    glow = 4.4 - lip / np.maximum(wide, 1) * 3.4 + (noise(42, 4) - 0.5) * 1.6
    paint(img, gap, glow, FLESH)
    img[grow(gap) & ~gap & body] = (*OUTLINE, 255)
    img[shift(grow(gap), -2, 0) & ~grow(gap) & body] = (*RIND[5], 255)
    for y0 in range(70, 128, 8):
        rib = np.abs(Y - y0 - np.abs(X - CX - 2) * 0.35) <= 1
        img[rib & gap & (noise(44, 3) > 0.28)] = (*RIND[5], 255)
    for y0, r in ((78, 3), (92, 4), (107, 4), (120, 3)):
        bead = (X - CX - 2 - np.sin(y0 / 7.0) * 2.5) ** 2 + (Y - y0) ** 2 <= r * r
        img[bead & gap] = (*FLESH[4], 255)
    stalk = (np.abs(X - CX + (cy - ry - Y) * 0.5) <= 3) & (Y > 43) & (Y < cy - ry + 5)
    paint(img, stalk, 2.4 - (X - CX) * 0.4, RIND)
    solid = img[:, :, 3] > 0
    img[grow(solid) & ~solid] = (*OUTLINE, 255)
    return img


def cut():
    img = np.zeros((SIZE, SIZE, 4), np.uint8)
    roots(img, 26)
    petals = [(-1.15, 40, 9), (1.10, 42, 9), (-0.62, 50, 10), (0.58, 47, 10), (-0.05, 34, 12)]
    for k, (lean, long, wide) in enumerate(petals):
        t = np.clip((FOOT - 4 - Y) / long, 0, 1)
        mid = CX + lean * 30 * t**1.7
        half = wide * np.sin(np.clip(t * 0.86 + 0.14, 0, 1) * np.pi) ** 0.7
        off = (X - mid) / np.maximum(half, 0.5)
        ragged = (noise(47 + k, 3) - 0.5) * 7
        leaf = (np.abs(off) <= 1) & (Y > FOOT - 4 - long + ragged) & (Y <= FOOT - 4)
        inside = off * np.sign(lean) < -0.15
        tone = 2.4 - off * 1.0 - (1 - t) * 1.3 + (noise(52 + k, 4) - 0.5) * 1.6
        paint(img, leaf, tone, DRY)
        paint(img, leaf & inside, tone + 0.4, [(60, 34, 48), (98, 56, 70), (134, 84, 92), (164, 116, 114)])
        img[grow(leaf) & ~leaf & (Y <= FOOT)] = (*OUTLINE, 255)
    bud = ((X - CX) / 6.0) ** 2 + ((Y - FOOT + 17) / 8.0) ** 2
    paint(img, bud <= 1, 4.2 - bud * 3.0 - (X - CX) * 0.15, FLESH)
    img[grow(bud <= 1) & ~(bud <= 1)] = (*OUTLINE, 255)
    solid = img[:, :, 3] > 0
    img[grow(solid) & ~solid] = (*OUTLINE, 255)
    return img


if __name__ == "__main__":
    png(os.path.join(OUT, "pod_ripe.png"), ripe())
    png(os.path.join(OUT, "pod_cut.png"), cut())
    print(OUT)

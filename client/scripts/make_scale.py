#!/usr/bin/env python3
"""Draw one of the Ashen Leviathan's scale plates, shut and with its hide bare.

Canvas, footing and PNG writer are make_headstone.py's. Needs only numpy.

Regenerate:  python3 client/scripts/make_scale.py
Writes assets/fx/words/scale_{shut,bare}.png.
"""
import os

import numpy as np

from make_headstone import CX, FOOT, OUT, SIZE, X, Y, grow, noise, png, shift

OUTLINE = (22, 18, 24)
IRON = [(38, 34, 44), (58, 54, 66), (84, 80, 92), (114, 110, 120), (150, 146, 150), (192, 188, 184)]
EMBER = [(120, 34, 20), (196, 66, 26), (250, 140, 50)]
HIDE = [(150, 40, 44), (206, 74, 58), (242, 122, 78), (255, 186, 116), (255, 236, 178)]
ASH = [(44, 40, 46), (68, 62, 68), (96, 90, 94), (128, 122, 122)]
HALF, TOP = 33, 44


def kite(shrink=0.0):
    u = (Y - TOP - shrink) / (FOOT - 4 - TOP - shrink)
    wide = (HALF - shrink) * np.where(u < 0.42, np.sqrt(np.clip(u / 0.42, 0, 1)), 1.0 - 0.55 * np.clip((u - 0.42) / 0.58, 0, 1) ** 1.6)
    return (u >= 0) & (u <= 1) & (np.abs(X - CX) <= wide)


def lames(img, where):
    """Rows of overlapping scales, highest row on top."""
    pitch, row_h = 17, 13
    for r in reversed(range(8)):
        y0 = TOP - 8 + r * row_h
        off = pitch // 2 if r % 2 else 0
        for k in range(-3, 4):
            cx = CX + k * pitch + off
            dx, dy = (X - cx) / 10.5, (Y - y0) / 17.0
            one = (dy >= 0) & (np.abs(dx) <= 1) & (dy <= 1 - 0.55 * np.abs(dx) ** 2.2) & where
            tone = 1.7 - dx * 1.2 + (0.4 - dy) * 1.8 + (noise(3 + r, 3) - 0.5) * 1.2
            tone = np.where(np.abs(dx) < 0.10, tone + 1.0, tone)
            step = np.clip(tone.round(), 0, 5).astype(int)
            for i, c in enumerate(IRON):
                img[one & (step == i)] = (*c, 255)
            edge = one & ~shift(one, 0, -1)
            img[edge] = (*IRON[4], 255)
            under = shift(one, 0, 2) & ~one & where
            img[under] = (*OUTLINE, 255)


def draw(bare):
    img = np.zeros((SIZE, SIZE, 4), np.uint8)
    body = kite()
    lames(img, body)
    if bare:
        inner = kite(9.0) & (Y < FOOT - 16)
        ragged = inner & (noise(12, 5) + np.clip((HALF - 6 - np.abs(X - CX)) / 9, 0, 1) > 0.62)
        d = np.sqrt(((X - CX) / 23.0) ** 2 + ((Y - 84) / 36.0) ** 2)
        tone = 4.3 - d * 3.8 + (noise(13, 7) - 0.5) * 1.5
        vein = np.abs(noise(14, 9) - 0.5) < 0.035
        tone = np.where(vein, tone - 1.3, tone)
        step = np.clip(tone.round(), 0, 4).astype(int)
        for i, c in enumerate(HIDE):
            img[ragged & (step == i)] = (*c, 255)
        img[grow(ragged) & ~ragged & body] = (*OUTLINE, 255)
        lip = shift(grow(ragged), -1, -1) & ~grow(ragged) & body
        img[lip] = (*IRON[5], 255)
    else:
        seam = body & (img[:, :, 0] == OUTLINE[0]) & (noise(15, 5) > 0.66)
        img[seam] = (*EMBER[0], 255)
        img[seam & (noise(16, 3) > 0.62)] = (*EMBER[1], 255)
    heap = ((X - CX) / 36.0) ** 2 + ((Y - FOOT + 1) / (9 + noise(31, 6) * 6)) ** 2 <= 1.0
    heap &= Y <= FOOT + (noise(33, 5) * 3).astype(int) - 1
    clod = np.clip(noise(32, 4) * 4.6 - (Y - FOOT + 9) * 0.09, 0, 3.99).astype(int)
    for i, c in enumerate(ASH):
        img[heap & (clod == i)] = (*c, 255)
    img[heap & (noise(34, 3) > 0.86)] = (*EMBER[2 if bare else 1], 255)
    solid = img[:, :, 3] > 0
    img[grow(solid) & ~solid] = (*OUTLINE, 255)
    return img


if __name__ == "__main__":
    for name, bare in (("shut", False), ("bare", True)):
        png(os.path.join(OUT, f"scale_{name}.png"), draw(bare))
    print(OUT)

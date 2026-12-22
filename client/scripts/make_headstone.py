#!/usr/bin/env python3
"""Draw the Sepulcher's headstone, whole and in three stages of breaking.

Same canvas and pixel size as the creature sheets it stands beside (184px, the art filling the
middle half, a quarter of clear canvas under its feet), so it goes through the arena's ordinary
billboard and grounding rule with no numbers of its own. Needs only numpy.

Regenerate:  python3 client/scripts/make_headstone.py
Writes assets/fx/words/headstone_<0..3>.png.
"""
import os
import struct
import zlib

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(os.path.dirname(HERE), "crates/meld-client/assets/fx/words")
SIZE = 184
FOOT = 138  # the row its base stands on: 24.8% of the canvas is clear below it
CX = 90
HALF, TOP, SPRING = 27, 47, 74  # half width, crown row, where the arch starts
DEPTH = 9  # how much of its right flank shows

OUTLINE = (24, 22, 34)
STONE = [(52, 52, 70), (74, 76, 95), (98, 102, 120), (124, 129, 144), (152, 158, 168), (184, 190, 194)]
MOSS = [(44, 62, 46), (66, 92, 54), (98, 128, 66)]
EARTH = [(40, 30, 32), (62, 46, 42), (88, 66, 54), (112, 86, 66)]
GLOW = [(52, 120, 104), (110, 206, 166), (206, 255, 226)]


def noise(seed, cell):
    rng = np.random.default_rng(seed)
    n = SIZE // cell + 2
    g = rng.random((n, n))
    y, x = np.mgrid[0:SIZE, 0:SIZE] / cell
    yi, xi = y.astype(int), x.astype(int)
    fy, fx = y - yi, x - xi
    fy, fx = fy * fy * (3 - 2 * fy), fx * fx * (3 - 2 * fx)
    top = g[yi, xi] * (1 - fx) + g[yi, xi + 1] * fx
    low = g[yi + 1, xi] * (1 - fx) + g[yi + 1, xi + 1] * fx
    return top * (1 - fy) + low * fy


Y, X = np.mgrid[0:SIZE, 0:SIZE]


def slab(dx=0):
    x = X - CX - dx
    body = (np.abs(x) <= HALF) & (Y >= SPRING) & (Y <= FOOT - 8)
    arch = (x / HALF) ** 2 + ((Y - SPRING) / (SPRING - TOP)) ** 2 <= 1.0
    return body | (arch & (Y < SPRING))


def line(points, width=1):
    m = np.zeros((SIZE, SIZE), bool)
    for (x0, y0), (x1, y1) in zip(points[:-1], points[1:]):
        n = int(max(abs(x1 - x0), abs(y1 - y0))) + 1
        for t in np.linspace(0, 1, n * 2):
            x, y = round(x0 + (x1 - x0) * t), round(y0 + (y1 - y0) * t)
            m[y : y + width, x : x + width] = True
    return m


def crack(rng, start, angle, length, step=5):
    pts = [start]
    while length > 0:
        a = angle + rng.uniform(-0.75, 0.75)
        pts.append((pts[-1][0] + np.cos(a) * step, pts[-1][1] + np.sin(a) * step))
        length -= step
    return pts


def grow(m):
    out = m.copy()
    for dy, dx in ((1, 0), (-1, 0), (0, 1), (0, -1)):
        out |= np.roll(np.roll(m, dy, 0), dx, 1)
    return out


def shift(m, dx, dy):
    return np.roll(np.roll(m, dy, 0), dx, 1)


def draw(stage):
    img = np.zeros((SIZE, SIZE, 4), np.uint8)
    face = slab()
    flank = np.zeros_like(face)
    for d in range(1, DEPTH + 1):
        flank |= shift(slab(), d, -(d // 3))
    flank &= ~face

    gone = np.zeros_like(face)
    if stage >= 2:
        gone |= (X - CX) + (TOP + 30 - Y) * 0.9 + noise(5, 5) * 9 > 33
    if stage >= 3:
        gone |= ((CX - X) + (TOP + 38 - Y) * 0.8 + noise(9, 6) * 10 > 32) & (Y < TOP + 40)
        gone |= (np.abs(Y - (100 + (X - CX) * 0.35 + noise(3, 6) * 6)) < 2.2) & (X > CX - 8)
    face &= ~gone
    flank &= ~gone

    grain, blot = noise(1, 3), noise(2, 11)
    tone = 2.9 + (blot - 0.5) * 1.6 + (grain - 0.5) * 1.3
    tone += np.clip((CX - 6 - X) / 26, -1, 1) * 0.55 + np.clip((SPRING - Y) / 34, -0.9, 0.8) * 0.6
    rim = face & ~shift(face, 2, 2)
    low = face & ~shift(face, -2, -2)
    tone = np.where(rim, tone + 1.5, tone)
    tone = np.where(low, tone - 1.2, tone)

    inner = np.abs(X - CX) <= HALF - 6
    panel = inner & (Y > 88) & (Y < 122)
    edge = panel & ~(shift(panel, 1, 1) & shift(panel, -1, -1))
    tone = np.where(panel, tone - 0.55, tone)
    tone = np.where(edge & (Y < 90), tone - 1.4, tone)
    tone = np.where(edge & (Y > 119), tone + 1.0, tone)
    cross = ((np.abs(X - CX) <= 2) & (Y >= 58) & (Y <= 83)) | ((np.abs(X - CX) <= 8) & (np.abs(Y - 66) <= 2))
    tone = np.where(shift(cross, 1, 1) & ~cross, tone + 1.3, tone)
    tone = np.where(cross, tone - 2.0, tone)
    for row, span in ((95, 15), (102, 11), (109, 13), (115, 6)):
        words = (np.abs(X - CX) <= span) & (Y >= row) & (Y < row + 2) & (noise(row, 3) > 0.36)
        tone = np.where(words, tone - 1.7, tone)
        tone = np.where(shift(words, 0, 2) & ~words, tone + 0.7, tone)

    step = np.clip(tone.round(), 0, 5).astype(int)
    for i, c in enumerate(STONE):
        img[face & (step == i)] = (*c, 255)
    dark = np.clip((tone - 1.9).round(), 0, 2).astype(int)
    for i in range(3):
        img[flank & (dark == i)] = (*STONE[i], 255)

    rng = np.random.default_rng(40)
    cracks = [
        [crack(rng, (CX + 9, TOP + 6), 1.9, 46), crack(rng, (CX - 1, TOP + 30), 0.4, 18)],
        [crack(rng, (CX - 25, 92), 0.25, 44), crack(rng, (CX - 6, 97), 1.5, 30)],
        [crack(rng, (CX + 24, 116), 2.9, 36), crack(rng, (CX - 14, 70), 1.2, 52), crack(rng, (CX + 2, 84), 0.2, 24)],
    ]
    for level in range(stage):
        for pts in cracks[level]:
            m = line(pts, 2 if stage - level >= 2 else 1) & (face | flank)
            img[(shift(m, 1, 1) & face & ~m)] = (*STONE[4], 255)
            img[m] = (*OUTLINE, 255)
            if stage == 3:
                img[m & (noise(17, 4) > 0.42)] = (*GLOW[1], 255)
    if stage >= 2:
        broken = (face | flank) & grow(gone)
        img[broken] = (*STONE[5], 255)
        img[broken & (noise(8, 3) > 0.55)] = (*STONE[3], 255)

    moss = face & (noise(21, 7) + np.clip((Y - 96) / 60, -0.4, 0.5) + np.clip((CX - X) / 90, -0.3, 0.3) > 0.93)
    for i, c in enumerate(MOSS):
        img[moss & (np.clip(((grain + (rim * 0.4)) * 3), 0, 2.99).astype(int) == i)] = (*c, 255)

    w = 41 + (noise(30, 8)[FOOT] * 6)
    heap = ((X - CX - 4) / w) ** 2 + ((Y - FOOT + 1) / (11 + noise(31, 6) * 7)) ** 2 <= 1.0
    heap &= Y <= FOOT + (noise(33, 5) * 3).astype(int) - 1
    clod = np.clip((noise(32, 4) * 4.6 - (Y - FOOT + 9) * 0.09), 0, 3.99).astype(int)
    for i, c in enumerate(EARTH):
        img[heap & (clod == i)] = (*c, 255)
    if stage >= 2:
        for x, y, r in ((CX + 38, FOOT - 5, 5), (CX + 28, FOOT - 1, 3), (CX - 37, FOOT - 3, 4))[: stage]:
            chip = np.abs(X - x) + np.abs(Y - y) * 1.3 <= r
            img[chip] = (*STONE[3], 255)
            img[chip & (Y < y - 1)] = (*STONE[5], 255)
            img[chip & (Y > y + 1)] = (*STONE[1], 255)

    solid = img[:, :, 3] > 0
    img[grow(solid) & ~solid] = (*OUTLINE, 255)
    return img


def png(path, a):
    h, w, _ = a.shape
    raw = b"".join(b"\0" + a[y].tobytes() for y in range(h))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)))
        f.write(chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    for s in range(4):
        png(os.path.join(OUT, f"headstone_{s}.png"), draw(s))
    print(OUT)

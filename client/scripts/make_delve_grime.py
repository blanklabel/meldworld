#!/usr/bin/env python3
"""Greys, because the game multiplies each picture by its theme's colours."""
import math
import random
import struct
import zlib
from pathlib import Path

N = 32
OUT = Path(__file__).resolve().parent.parent / "crates/meld-client/assets/fx/grime"


class Page:
    def __init__(self):
        self.px = {}

    def dot(self, x, y, v):
        x, y = math.floor(x), math.floor(y)
        if 0 <= x < N and 0 <= y < N:
            self.px[x, y] = max(self.px.get((x, y), 0), v)

    def line(self, x0, y0, x1, y1, v):
        steps = int(max(abs(x1 - x0), abs(y1 - y0))) + 1
        for i in range(steps + 1):
            t = i / steps
            self.dot(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, v)

    def save(self, name):
        raw = bytearray()
        for y in range(N):
            raw.append(0)
            for x in range(N):
                v = self.px.get((x, y))
                raw += bytes([v, v, v, 255] if v else [0, 0, 0, 0])

        def chunk(tag, data):
            body = tag + data
            return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

        head = struct.pack(">IIBBBBB", N, N, 8, 6, 0, 0, 0)
        OUT.mkdir(parents=True, exist_ok=True)
        (OUT / f"{name}.png").write_bytes(
            b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b"")
        )


def web(r):
    """A quarter of a web, spun into the top left corner."""
    p = Page()
    spokes = [0, 0.27, 0.58, 0.88, 1.2, math.pi / 2]
    reach = [31, 27, 30, 25, 28, 30]
    reach = [n - r.randrange(4) for n in reach]
    for a, n in zip(spokes, reach):
        p.line(0, 0, math.cos(a) * n, math.sin(a) * n, 235)
    for ring in (7, 13, 19, 25):
        for i in range(len(spokes) - 1):
            if ring > 13 and r.random() < 0.18:
                continue
            a, b = spokes[i], spokes[i + 1]
            for s in range(25):
                t = s / 24
                d = ring * (1 - 0.2 * math.sin(math.pi * t))
                ang = a + (b - a) * t
                p.dot(math.cos(ang) * d, math.sin(ang) * d, 190)
    return p


def crack(r):
    p = Page()

    def run(x, y, a, left, wide):
        while left > 0 and 0 <= x < N and 0 <= y < N:
            p.dot(x, y, 60)
            if wide:
                p.dot(x + 1, y, 95)
            x += math.cos(a)
            y += math.sin(a)
            a += r.uniform(-0.55, 0.55)
            left -= 1
            if r.random() < 0.22 and left > 4:
                run(x, y, a + r.choice([-1, 1]) * r.uniform(0.6, 1.2), left * 0.55, False)

    a = r.uniform(0, math.tau)
    run(16, 16, a, 17, True)
    run(16, 16, a + math.pi + r.uniform(-0.5, 0.5), 15, True)
    run(16, 16, a + math.pi / 2 + r.uniform(-0.5, 0.5), 9, False)
    return p


def blob(r, lobes, size):
    """How far a ragged edge stands from the middle, by angle."""
    waves = [(k, r.uniform(0, math.tau), r.uniform(0.02, 0.08)) for k in range(2, 2 + lobes)]
    return lambda a: size * (1 + sum(m * math.sin(k * a + q) for k, q, m in waves))


def stain(r):
    p = Page()
    edge = blob(r, 6, 11)
    for y in range(N):
        for x in range(N):
            dx, dy = x - 15.5, y - 15.5
            left = edge(math.atan2(dy, dx)) - math.hypot(dx, dy)
            if left > 2.5 or (left > -2 and (x + y) % 2 == 0):
                p.dot(x, y, 150 if left > 5 else 200)
    return p


def bones(r):
    p = Page()
    for _ in range(4):
        x, y, a, n = r.uniform(8, 24), r.uniform(12, 25), r.uniform(0, math.tau), r.uniform(4, 6)
        dx, dy = math.cos(a) * n, math.sin(a) * n
        p.line(x - dx, y - dy + 1, x + dx, y + dy + 1, 110)
        p.line(x - dx, y - dy, x + dx, y + dy, 225)
        for s in (-1, 1):
            for ox, oy in ((0, 0), (1, 0), (0, 1), (-1, 0)):
                p.dot(x + dx * s + ox, y + dy * s + oy, 240)
    sx, sy = r.randrange(9, 18), r.randrange(6, 12)
    for y in range(8):
        for x in range(8):
            if (x in (0, 7) and y in (0, 5, 6, 7)) or (y == 7 and x % 2 == 0):
                continue
            p.px[sx + x, sy + y] = 245 if y < 5 else 205
    for ox in (2, 5):
        for oy in (3, 4):
            p.px[sx + ox, sy + oy] = 30
    p.px[sx + 4, sy + 6] = 60
    return p


def creep(r):
    """Growth climbing from the foot of a wall."""
    p = Page()
    tops = [r.uniform(4, 9)]
    while len(tops) < N:
        tops.append(min(26, max(2, tops[-1] + r.uniform(-2.6, 2.6))))
    for x, h in enumerate(tops):
        for y in range(N):
            up = N - 1 - y
            if up < h - 2 or (up < h + 3 and (x + y) % 2 == 0) or (up < h + 8 and r.random() < 0.07):
                p.dot(x, y, 235 if (x * 7 + y * 5) % 11 < 3 else 180 if up > h - 5 else 130)
    return p


def vein(r):
    p = Page()

    def run(x, y, a, left):
        while left > 0 and 0 <= x < N and 0 <= y < N:
            p.dot(x, y, 255 if left > 6 else 170)
            if left > 14:
                p.dot(x + 1, y, 200)
            x += math.cos(a)
            y += math.sin(a)
            a += r.uniform(-0.4, 0.4) + (-math.pi / 2 - a) * 0.08
            left -= 1
            if r.random() < 0.13 and left > 7:
                run(x, y, a + r.choice([-0.8, 0.8]), left * 0.6)

    run(r.randrange(12, 20), N - 1, -math.pi / 2, 30)
    return p


def chain(r):
    p = Page()
    for x, n in ((r.randrange(6, 12), r.randrange(17, 28)), (r.randrange(19, 26), r.randrange(10, 20))):
        for y in range(n):
            if y % 4 in (0, 3):
                p.dot(x, y, 170)
                p.dot(x + 1, y, 120)
            else:
                p.dot(x - 1, y, 200)
                p.dot(x + 2, y, 110)
        for k in range(9):
            a = math.tau * k / 9
            p.dot(x + 0.5 + math.cos(a) * 2.6, n + 2.5 + math.sin(a) * 2.6, 190)
    return p


if __name__ == "__main__":
    for i, draw in enumerate((web, crack, stain, bones, creep, vein, chain)):
        for v in range(3):
            draw(random.Random(i * 100 + v + 5)).save(f"{draw.__name__}_{v}")

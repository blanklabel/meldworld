"""What the menus' pictures are drawn with (`make_menu_art.py`, `menu_looks.py`)."""
import math
import random
import struct
import zlib

N = 24


def save(path, rows):
    raw = bytearray()
    for row in rows:
        raw.append(0)
        for c in row:
            raw += bytes([*c, 255][:4]) if c else b"\0\0\0\0"
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))
    head = struct.pack(">IIBBBBB", len(rows[0]), len(rows), 8, 6, 0, 0, 0)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b""))


def mix(a, b, t):
    return tuple(max(0, min(255, round(x + (y - x) * t))) for x, y in zip(a, b))


def ramp(c):
    """Five tones: shadows lean violet and lights lean yellow, like the sprites."""
    return [mix(c, (24, 12, 34), 0.72), mix(c, (34, 18, 44), 0.42), c, mix(c, (255, 236, 190), 0.34), mix(c, (255, 250, 228), 0.70)]


INK = (20, 13, 18)


def blank(w, h, c=None):
    return [[c] * w for _ in range(h)]


def ring(px, i, tl, br):
    w, h = len(px[0]), len(px)
    for x in range(i, w - i):
        px[i][x], px[h - 1 - i][x] = tl, br
    for y in range(i + 1, h - 1 - i):
        px[y][i], px[y][w - 1 - i] = tl, br


def boxed(w, fill, rings, noise=0.0, seed=1, cut=1):
    r = random.Random(seed)
    px = blank(w, w, fill)
    if noise:
        for y in range(w):
            for x in range(w):
                px[y][x] = mix(fill, r.choice([(0, 0, 0), (255, 236, 200)]), r.random() * noise)
    for i, (tl, br) in enumerate(rings):
        ring(px, i, tl, br)
    for i in range(cut):
        for j in range(cut - i):
            for y, x in [(i, j), (i, w - 1 - j), (w - 1 - i, j), (w - 1 - i, w - 1 - j)]:
                px[y][x] = None
    return px


def sample(board, trim, lit, vessel, mark=None):
    """A style's wheel and its ring, as its shaders draw them, from straight above."""
    r = random.Random(3)
    out = blank(80, 40)
    hues = {2: (150, 52, 48)}
    for y in range(40):
        for x in range(40):
            u, v = x - 19.5, y - 19.5
            d, turn = math.hypot(u, v), (math.atan2(u, v) / math.tau + 1 + 1 / 12) % 1 * 6
            slot, edge = int(turn), min(turn % 1, 1 - turn % 1) / 6 * math.tau * d
            if 10 <= d < 19.5 and slot != 3 and edge > 0.7:
                near = min(d - 10, 19.5 - d, edge - 0.7)
                face = hues.get(slot, board[1] if int(d) % 4 else board[0])
                out[y][x] = INK if near < 1 else (lit if slot in hues else trim) if near < 2 else mix(face, (0, 0, 0), r.random() * 0.16)
            if 11 <= d < 18.5:
                near, away = min(d - 11, 18.5 - d), abs(math.atan2(u, v)) / math.pi
                pool = (52, 196, 96) if away < 0.66 else (28, 30, 44)
                if mark and near >= 2 and mark(int(d) - 11, int(math.atan2(u, v) * 14 + 120)):
                    pool = mix(pool, (0, 0, 0), 0.22)
                light = 0.26 if u + v < -8 else 0
                out[y][40 + x] = INK if near < 1 else mix(vessel, (255, 255, 255), light) if near < 2 else mix(pool, (255, 255, 255), light)
    return out


class Pic:
    def __init__(self):
        self.px = blank(N, N)

    def dot(self, x, y, c):
        x, y = int(math.floor(x)), int(math.floor(y))
        if 0 <= x < N and 0 <= y < N:
            self.px[y][x] = c

    def poly(self, pts, c, hard=0.0):
        """A filled outline, lit from the top left."""
        t = ramp(c) if isinstance(c, tuple) else c
        xs, ys = [p[0] for p in pts], [p[1] for p in pts]
        x0, x1, y0, y1 = min(xs), max(xs), min(ys), max(ys)
        for y in range(N):
            for x in range(N):
                a, b, inside = x + 0.5, y + 0.5, False
                for (ax, ay), (bx, by) in zip(pts, pts[1:] + pts[:1]):
                    if (ay > b) != (by > b) and a < (bx - ax) * (b - ay) / (by - ay) + ax:
                        inside = not inside
                if inside:
                    k = ((a - x0) / max(1, x1 - x0) + (b - y0) / max(1, y1 - y0)) / 2 + hard
                    self.px[y][x] = t[3] if k < 0.30 else t[2] if k < 0.68 else t[1]

    def ball(self, cx, cy, rx, ry, c, shine=True):
        t = ramp(c) if isinstance(c, tuple) else c
        for y in range(N):
            for x in range(N):
                u, v = (x + 0.5 - cx) / rx, (y + 0.5 - cy) / ry
                if u * u + v * v <= 1:
                    k = u * 0.55 + v * 0.75
                    self.px[y][x] = t[1] if k > 0.42 else t[2] if k > -0.34 else t[3]
        if shine:
            self.dot(cx - rx * 0.4, cy - ry * 0.45, t[4])
            self.dot(cx - rx * 0.4 + 1, cy - ry * 0.45, t[4])

    def line(self, x0, y0, x1, y1, w, c):
        n = math.hypot(x1 - x0, y1 - y0) or 1
        dx, dy = (y1 - y0) / n * w / 2, -(x1 - x0) / n * w / 2
        self.poly([(x0 + dx, y0 + dy), (x1 + dx, y1 + dy), (x1 - dx, y1 - dy), (x0 - dx, y0 - dy)], c)

    def loop(self, cx, cy, r, w, c, a0=0, a1=360):
        t = ramp(c)
        for i in range(a0, a1, 4):
            for k in range(int(w * 2)):
                a, q = math.radians(i), r - k / 2
                s = math.cos(a) * 0.5 + math.sin(a) * 0.8
                self.dot(cx + math.cos(a) * q, cy + math.sin(a) * q, t[3] if s < -0.35 else t[1] if s > 0.45 else t[2])

    def done(self):
        out = [row[:] for row in self.px]
        for y in range(N):
            for x in range(N):
                if self.px[y][x]:
                    continue
                near = [self.px[b][a] for a, b in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] if 0 <= a < N and 0 <= b < N and self.px[b][a]]
                if near:
                    out[y][x] = mix(near[0], (14, 8, 16), 0.82)
        return out


STEEL, HAFT, GOLD, HIDE, BONE = (150, 162, 184), (122, 80, 50), (222, 170, 72), (140, 92, 58), (222, 206, 170)


GLASS, CORK, LEAF = (170, 206, 214), (158, 112, 70), (92, 156, 76)


# The order wheel's five. Small on purpose: at three pixels a texel they are the wheel's own
# grain. a..e are the order's colour dark to light (`battle_radial`'s `INTENT_*`).
def order(c, rows, metal=GOLD, other=LEAF):
    tones = dict(zip("abcde", ramp(c))) | dict(zip("fgh", ramp(metal)[1:4])) | dict(zip("mno", ramp(other)[1:4])) | dict(zip("ij", ramp(HAFT)[1:3]))
    tones |= dict(zip("kl", ramp(CORK)[2:4])) | dict(zip("uvw", (mix(GLASS, (20, 16, 30), 0.72), *ramp(GLASS)[2:4])))

    def d(p):
        x0, y0 = (N - max(map(len, rows))) // 2, (N - len(rows)) // 2
        for y, row in enumerate(rows):
            for x, t in enumerate(row):
                if t != ".":
                    p.dot(x0 + x, y0 + y, tones[t])
    return d

#!/usr/bin/env python3
"""The Pyrewarden in his later stages (DG-212), and the Cinders that fall from his fire.

    python3 client/scripts/make_pyrewarden_looks.py

Writes `bosses/pyrewarden_unlit` (his fire gone from him and his core open) and
`bosses/pyrewarden_cloaked` (alight all over) as `make_colossus_looks.py` does for the Colossus, and
`bosses/pyrewarden/cinder_0` to `cinder_3`, one Cinder burning.
"""
import colorsys, math
from make_briarlord_looks import ART, FRAMES, noise, spread
from make_colossus_looks import Statue, tone
from pad_sprites import write_png

CLIPS = ["attack", "ember_burst", "furnace_slam"]
ASH = [(10, 11, 13), (34, 36, 40), (56, 58, 62), (80, 82, 84), (108, 108, 108), (140, 138, 134), (176, 172, 164)]
RUST = [(20, 14, 14), (52, 34, 28), (82, 54, 40), (112, 78, 56), (140, 104, 76), (170, 134, 102)]
FIRE = [(255, 248, 210), (255, 214, 96), (255, 146, 34), (222, 74, 18), (138, 30, 16)]
CHAR = [(16, 8, 10), (44, 18, 18), (78, 30, 22), (118, 46, 26), (166, 70, 30), (214, 110, 42)]
BLUE = [(232, 255, 255), (120, 240, 250), (60, 160, 240)]
SIDES = [(-1, 0), (1, 0), (0, -1), (0, 1)]


def hue(c):
    h, s, v = colorsys.rgb_to_hsv(*(k / 255 for k in c))
    return h * 360, s, v


def burns(c):
    h, s, v = hue(c)
    return 170 <= h <= 245 and s > 0.35 and v > 0.7 or min(c) > 170 and c[2] >= c[0] + 10


def whole(out):
    """Without the shreds that were the edges of flames."""
    for need in (5, 5, 4):
        beside = lambda x, y: sum((x + a, y + b) in out for a in (-1, 0, 1) for b in (-1, 0, 1)) - 1
        out = {p: c for p, c in out.items() if beside(*p) >= need}
    left, best = set(out), set()
    while left:
        piece, tips = set(), [left.pop()]
        while tips:
            x, y = p = tips.pop()
            piece.add(p)
            for q in [(x + a, y + b) for a, b in SIDES]:
                if q in left:
                    left.remove(q)
                    tips.append(q)
        best = max(best, piece, key=len)
    return {p: out[p] for p in best}


class Warden(Statue):
    def __init__(self, path):
        super().__init__(path)
        self.fire = {p for p, c in self.on.items() if burns(c)}
        body = [p for p in self.on if p not in self.fire]
        self.top = min(y for _, y in body)
        self.core = {p for p, c in self.on.items() if c[0] > 200 and c[2] < 90 and c[1] < 200 and hue(c)[1] > 0.7}
        self.middle = sum(x for x, _ in self.core) / len(self.core) if self.core else sum(x for x, _ in body) / len(body)
        self.heart = (self.middle, sum(y for _, y in self.core) / len(self.core) if self.core else self.top + 47)

    def from_heart(self, x, y):
        return math.dist((x, y), self.heart)

    def on_him(self, p):
        """Fire painted on his armor, and not a flame standing off it."""
        solid = lambda a, b: any((q := (p[0] + a * k, p[1] + b * k)) in self.on and q not in self.fire for k in range(1, 14))
        return solid(-1, 0) and solid(1, 0) or solid(0, -1) and solid(0, 1)

    def unlit(self):
        """Gone cold, with the core standing open."""
        out = {}
        for p, c in self.on.items():
            if p in self.fire:
                if self.on_him(p):
                    out[p] = FIRE[0 if (far := self.from_heart(*p)) < 5 else 1 if far < 8.5 else 2] if self.from_heart(*p) < 11 else ASH[1 + (max(c) > 235)]
                continue
            far, warm = self.from_heart(*p), c[0] > c[2] + 12
            crack = abs(noise(p[0] // 3, p[1] // 3, 61) - 0.5) < 0.09
            if far < 5:
                out[p] = FIRE[0]
            elif far < 8.5:
                out[p] = FIRE[1]
            elif far < 11:
                out[p] = FIRE[2]
            elif far < 13.5 or far < 24 and crack and max(c) > 30:
                out[p] = FIRE[3]
            elif far < 15:
                out[p] = FIRE[4]
            else:
                out[p] = tone(RUST if warm else ASH, max(c) / 255 * 0.95)
        return whole(out)

    def cloaked(self):
        """Fire all over him, and what was blue gone to gold. Only the core is blue."""
        out = {}
        for p, c in self.on.items():
            x, y = p
            far = self.from_heart(x, y)
            if p in self.fire:
                v = max(c) / 255 + (0.25 if min(c) > 150 else 0) - 0.18
                out[p] = tone(FIRE[::-1], v * 0.95)
            elif far < 4.5:
                out[p] = BLUE[0]
            elif far < 7:
                out[p] = BLUE[1]
            elif far < 9:
                out[p] = BLUE[2]
            else:
                out[p] = tone(CHAR, max(c) / 255 * 1.05)
        for x in range(int(self.middle) - 66, int(self.middle) + 67):
            tops = [y for a, y in self.on if a == x and (a, y) not in self.fire]
            if not tops:
                continue
            high = int(3 + noise(x // 3, 0, 62) * 9 + noise(x, 1, 63) * 5)
            for k in range(1, high):
                u = k / high
                if noise(x // 2, k // 2 + int(self.top), 64) > u * 0.7:
                    out.setdefault((x + int(math.sin(k * 0.5 + x * 0.3) * 1.4), min(tops) - k), FIRE[1 if u < 0.25 else 2 if u < 0.6 else 3])
        return out

    def write(self, path, colors):
        kept = self.px
        self.px = bytes(len(kept))
        super().write(path, {(x, y): c for (x, y), c in colors.items() if 0 <= x < self.w and 0 <= y < self.h})
        self.px = kept


def cinder(path, beat):
    """A coal with a face, and a flame on it that leans about."""
    size, out = 96, {}
    mid, low = size / 2, 78
    for y in range(size):
        for x in range(size):
            dx, dy = x - mid, y - low
            sway = math.sin(beat * math.pi / 2 + (low - y) * 0.13) * (low - y) * 0.10
            up = low - 12 - y
            tall = 34 + 4 * math.sin(beat * math.pi / 2 + 1)
            wide = 15 * (1 - max(0.0, up) / tall) ** 0.75 if up < tall else -1
            fx = abs(dx - sway) + 2.2 * noise(x // 3, y // 3 + beat * 7, 65)
            if up > -4 and fx < wide:
                u = fx / max(wide, 1) * 0.75 + max(0, up) / tall * 0.55
                out[x, y] = FIRE[0 if u < 0.30 else 1 if u < 0.55 else 2 if u < 0.85 else 3]
            coal = (dx / 17) ** 2 + ((dy + 2) / 13) ** 2 + 0.16 * noise(x // 3, y // 3, 66)
            if coal < 1.05 and dy < 9:
                crack = abs(noise(x // 3, y // 3, 67) - 0.5) < 0.12
                out[x, y] = FIRE[2 if crack and coal < 0.8 else 4] if crack else CHAR[1 if coal < 0.75 else 0]
                if -7 <= dy <= -2 and 4 <= abs(dx) <= 8:
                    out[x, y] = FIRE[0 if dy > -7 + (8 - abs(dx)) * 0.6 else 4]
                if 2 <= dy <= 4 and abs(dx) <= 6 - abs(dy - 3):
                    out[x, y] = FIRE[1]
    px = bytearray(size * size * 4)
    for (x, y), c in out.items():
        i = (y * size + x) * 4
        px[i : i + 4] = bytes((*c, 255))
    write_png(path, size, size, bytes(px))


def main():
    it = ART / "pyrewarden"
    stand = Warden(it / "rotations/south.png")
    clips = {clip: [Warden(it / f"animations/{clip}/south/frame_{f:03}.png") for f in range(FRAMES)] for clip in CLIPS}
    bare, cloaked = stand.unlit(), stand.cloaked()

    def ranked(key, over):
        far = {p: key(*p) for p in over}
        most = max(far.values())
        return {p: d / most for p, d in far.items()}

    leaves = ranked(lambda x, y: 150 - stand.from_heart(x, y) + 30 * noise(x // 3, y // 3, 68), {**stand.on, **bare})
    catches = ranked(lambda x, y: stand.from_heart(x, y) + 24 * noise(x // 3, y // 3, 69), {**stand.on, **bare, **cloaked})
    for name, before, after, order, edge in [("unlit", stand.on, bare, leaves, BLUE[1]), ("cloaked", bare, cloaked, catches, FIRE[0])]:
        at = ART / f"pyrewarden_{name}"
        look = getattr(Warden, name)
        stand.write(at / "rotations/south.png", after)
        for clip, drawn in clips.items():
            for f, body in enumerate(drawn):
                body.write(at / f"animations/{clip}/south/frame_{f:03}.png", look(body))
        for f in range(FRAMES):
            step = spread(stand, before, after, order, (f + 1) / FRAMES * 1.08, edge) if f < FRAMES - 1 else after
            stand.write(at / f"animations/change/south/frame_{f:03}.png", {p: c for p, c in step.items() if c})
        for f, body in enumerate([stand, *clips["attack"]]):
            now, was = look(body), body.on if name == "unlit" else body.unlit()
            near = lambda p: body.from_heart(*p) + 7 * noise(p[0] // 2, p[1] // 2, 70) < 25
            body.write(at / f"animations/showing/south/frame_{f:03}.png", {p: now.get(p, c) if near(p) else c for p, c in was.items()})
    for f in range(4):
        cinder(it / f"cinder_{f}.png", f)


if __name__ == "__main__":
    main()

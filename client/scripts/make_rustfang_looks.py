#!/usr/bin/env python3
"""Rustfang with its plates off (DG-210): the hot frame underneath, wearing none to three of them.

    python3 client/scripts/make_rustfang_looks.py

Writes `bosses/rustfang_bare`, and `bosses/rustfang_welded` for when it burns hot enough to weld, as
`make_colossus_looks.py` does for the Colossus. In each, `worn1` to `worn3` are the same pictures with
that many plates picked back up.
"""
import math
from make_briarlord_looks import ART, FRAMES, noise, spread
from make_colossus_looks import Statue, tone

CLIPS = ["attack", "slam", "overcharge"]
IRON = [(8, 7, 9), (22, 18, 20), (38, 31, 32), (56, 45, 43), (78, 62, 56), (104, 82, 70)]
HOT = [(255, 226, 150), (255, 150, 48), (214, 74, 22), (120, 32, 16)]
STEEL = [(16, 18, 24), (50, 56, 68), (86, 94, 108), (128, 138, 150), (178, 186, 194), (226, 230, 232)]
WELD = (255, 176, 74)
SIDES = [(-1, 0), (1, 0), (0, -1), (0, 1)]
PALE = 170


def cold(c):
    return c[2] > c[0] + 40


class Bear(Statue):
    def __init__(self, path, middle=None):
        super().__init__(path)
        solid = [p for p, c in self.on.items() if not cold(c)]
        # An antenna goes up as it slams; the box on its back is where the row is wide.
        wide = [y for y in range(self.h) if sum(b == y for _, b in solid) > 12]
        self.top = min(wide)
        row = [x for x, y in solid if self.top + 2 <= y <= self.top + 12]
        self.middle = sum(row) / len(row)
        # What it breathes out is ringed in cold light, and is not the bear.
        self.blast = {p for p, c in self.on.items() if cold(c)}
        tips = list(self.blast)
        while tips:
            x, y = tips.pop()
            for a, b in SIDES:
                p = (x + a, y + b)
                if p in self.on and p not in self.blast and min(self.on[p]) >= PALE and abs(p[0] - self.middle) < 32:
                    self.blast.add(p)
                    tips.append(p)
        self.body = {p: c for p, c in self.on.items() if p not in self.blast}
        # One frame of its blow is a white flash.
        self.flash = sum(min(c) >= PALE for c in self.body.values()) > 0.6 * len(self.body)

    def plate(self, x, y):
        """Which plate a pixel is part of: 0 and 1 its shoulders, 2 the box on its back, 3 what never comes back."""
        dx, dy = x - self.middle, y - self.top
        if abs(dx) > 25 and dy < 42:
            return 0 if dx < 0 else 1
        if abs(dx) < 15 and dy < 17:
            return 2
        return 3 if abs(dx) > 34 or dy > 66 else None

    def worn(self, plates, hot=False):
        if self.flash:
            return self.on
        foot = max(y for _, y in self.body) - 12
        gone = {p for p in self.body if (k := self.plate(*p)) is not None and k >= plates}
        kept = {p for p in self.body if p not in gone}
        inner = set(gone)
        for _ in range(4):
            whole = kept | inner
            inner = {(x, y) for x, y in inner if all((x + a, y + b) in whole for a, b in SIDES if b < 1 or y < foot)}
        out = {}
        for p in kept | inner:
            x, y = p
            c, k = self.body[p], self.plate(x, y)
            light = max(c) / 200
            if k is not None and k < plates:
                edge = any((q := (x + a, y + b)) in self.body and self.plate(*q) != k for a, b in SIDES)
                out[p] = WELD if edge and noise(x, y, 41) > 0.25 else tone(STEEL, light * 0.92)
                continue
            rim = any((x + a, y + b) not in kept and (x + a, y + b) not in inner for a, b in SIDES)
            deep = math.hypot((x - self.middle) * 1.1, y - self.top - 48)
            if rim:
                out[p] = IRON[0]
            elif max(c) < 12:
                out[p] = HOT[min(3, int(deep / (34 if hot else 17) + noise(x // 2, y // 2, 42) * 1.4))]
            elif p in inner and (y + int(abs(x - self.middle)) // 3) % 5 == 0:
                out[p] = HOT[2 if hot else 3]
            elif hot and deep + 9 * noise(x // 3, y // 3, 45) < 27:
                out[p] = HOT[1 if deep < 9 else 2 if deep < 18 else 3] if light < 0.75 else HOT[0 if deep < 14 else 1]
            else:
                out[p] = tone(IRON, light * 0.95)
        out.update({p: self.on[p] for p in self.blast})
        return out

    def write(self, path, colors):
        whole = self.px
        self.px = bytes(len(whole))
        super().write(path, colors)
        self.px = whole


def main():
    it = ART / "rustfang"
    stand = Bear(it / "rotations/south.png")
    clips = {clip: [Bear(it / f"animations/{clip}/south/frame_{f:03}.png") for f in range(FRAMES)] for clip in CLIPS}
    looks = {"bare": False, "welded": True}
    for name, hot in looks.items():
        for worn in range(4):
            at = ART / f"rustfang_{name}" / (f"worn{worn}" if worn else "")
            stand.write(at / "rotations/south.png", stand.worn(worn, hot))
            for clip, drawn in clips.items():
                for f, body in enumerate(drawn):
                    body.write(at / f"animations/{clip}/south/frame_{f:03}.png", body.worn(worn, hot))
    comes_off = {(x, y): min(1.0, (abs(x - stand.middle) / 70 + (y - stand.top) / 130 + noise(x // 4, y // 4, 43) * 0.5) / 2) for x, y in stand.on}
    heats = {(x, y): min(1.0, math.hypot(x - stand.middle, y - stand.top - 48) / 85 + noise(x // 3, y // 3, 46) * 0.2) for x, y in stand.on}
    for name, before, order in [("bare", stand.on, comes_off), ("welded", stand.worn(0), heats)]:
        after = stand.worn(0, looks[name])
        for f in range(FRAMES):
            step = spread(stand, before, after, order, (f + 1) / FRAMES * 1.08, HOT[1]) if f < FRAMES - 1 else after
            stand.write(ART / f"rustfang_{name}/animations/change/south/frame_{f:03}.png", {p: c for p, c in step.items() if c})
    inside = lambda body, x, y: all((x + a, y + b) in body.on for a, b in SIDES)
    for f, body in enumerate([stand, *clips["attack"]]):
        seams = {p: HOT[1 if noise(p[0] // 3, p[1] // 3, 44) > 0.4 else 2] if max(c) < 12 and inside(body, *p) else c for p, c in body.on.items()}
        body.write(ART / f"rustfang_bare/animations/showing/south/frame_{f:03}.png", seams)
        near = lambda x, y: math.hypot(x - body.middle, (y - body.top - 52) * 0.8) + 9 * noise(x // 3, y // 3, 47)
        for n, at in enumerate(["", "worn1/", "worn2/", "worn3/"]):
            cold, hot = body.worn(n), body.worn(n, True)
            lit = {p: hot.get(p, c) if near(*p) < 14 else c for p, c in cold.items()}
            body.write(ART / f"rustfang_welded/{at}animations/showing/south/frame_{f:03}.png", lit)


if __name__ == "__main__":
    main()

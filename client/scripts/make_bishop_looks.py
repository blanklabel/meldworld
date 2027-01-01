#!/usr/bin/env python3
"""The Hollow Bishop in his later stages (DG-214): his own frames by candlelight, and at the bowl.

    python3 client/scripts/make_bishop_looks.py

Writes `bosses/hollowbishop_vigil` and `bosses/hollowbishop_bowl` as `make_briarlord_looks.py` does
for the Briar Lord, with his two other clips as well.
"""
import colorsys, math
from make_briarlord_looks import ART, CLEAR, FRAMES, noise, spread
from pad_sprites import read_png, write_png

CLIPS = ["attack", "bone_nova", "soulfire"]
WHITE, FLAME, EMBER = (255, 250, 220), (255, 206, 96), (232, 128, 40)
LINEN = [(30, 22, 26), (74, 58, 56), (124, 102, 88), (172, 150, 122), (214, 196, 160), (246, 236, 206)]
GILT = [(52, 30, 18), (112, 66, 24), (170, 108, 36), (218, 156, 56), (250, 204, 96), (255, 238, 164)]
WINE = [(14, 4, 10), (40, 8, 18), (76, 12, 26), (118, 20, 34), (164, 34, 42), (206, 66, 58)]
TARNISH = [(16, 12, 14), (38, 30, 32), (64, 50, 48), (92, 72, 62), (124, 98, 78), (160, 130, 100)]
BLOOD, HOT = (196, 16, 30), (255, 84, 64)


class Priest:
    def __init__(self, path):
        self.w, self.h, self.px = read_png(path)
        self.on = {(x, y): self.at(x, y) for y in range(self.h) for x in range(self.w) if self.px[(y * self.w + x) * 4 + 3] >= CLEAR}
        body = [(x, y) for (x, y), c in self.on.items() if stuff(c) in ("cloth", "gilt")]
        self.top = min(y for _, y in body)
        self.middle = sum(x for x, _ in body) / len(body)
        self.foot = max(y for _, y in body)

    def at(self, x, y):
        i = (y * self.w + x) * 4
        return tuple(self.px[i : i + 3])

    def vigil(self, f=0):
        """White linen and gilt, with every green light he had burning gold."""
        out = {}
        for p, c in self.on.items():
            v, kind = max(c) / 255, stuff(c)
            if kind == "fire":
                out[p] = WHITE if v > 0.85 else FLAME if v > 0.5 else EMBER
            elif kind == "gilt":
                out[p] = tone(GILT, v * 1.25)
            elif kind == "cloth":
                out[p] = tone(LINEN, v * 1.9)
            else:
                out[p] = c
        return out

    def bowl(self, f=0):
        """Wine to the hem, the gold gone dull, the lantern out, and the bowl running over."""
        out, brim = {}, self.brim()
        for p, c in self.on.items():
            v, kind = max(c) / 255, stuff(c)
            if kind == "fire":
                lantern = p[0] < self.middle
                out[p] = (30, 24, 30) if lantern and v > 0.5 else (18, 14, 20) if lantern else HOT if v > 0.75 else BLOOD
            elif kind == "gilt":
                out[p] = tone(TARNISH, v * 1.1)
            elif kind == "cloth":
                out[p] = tone(WINE, v * 1.7)
            elif kind == "linen":
                stain = noise(p[0] // 2, p[1] // 5, 51) * 34 < p[1] - self.top - 60
                out[p] = tone(WINE, v * 0.9) if stain else c
            else:
                out[p] = c
        if brim:
            left, right, y = brim
            for x in range(left, right + 1):
                out[x, y] = HOT if (x + f) % 3 else (255, 170, 140)
                out[x, y + 1] = BLOOD
                runs = int(11 * noise(x, 0, 52) ** 2 + 1.5 * noise(x, f, 53))
                for k in range(2, 2 + runs):
                    if (x, y + k) in self.on or noise(x, 1, 54) > 0.6:
                        out[x, y + k] = BLOOD
        return out

    def brim(self):
        """The bowl is the last grey thing out to his left hand."""
        far = [p for p, c in self.on.items() if p[0] > self.middle + 28 and stuff(c) in ("iron", "fire") and max(c) > 44 and p[1] < self.top + 72]
        if len(far) < 20:
            return None
        right = max(x for x, _ in far)
        cup = [p for p in far if p[0] > right - 15]
        top = min(y for _, y in cup) + 4
        row = [x for x, y in cup if abs(y - top) <= 1]
        return (min(row) + 1, max(row) - 1, top) if row and max(row) - min(row) > 5 else None

    def write(self, path, colors):
        out = bytearray(self.px)
        for (x, y), c in colors.items():
            i = (y * self.w + x) * 4
            out[i : i + 4] = bytes((*c, 255)) if c else bytes(4)
        path.parent.mkdir(parents=True, exist_ok=True)
        write_png(path, self.w, self.h, bytes(out))


def stuff(c):
    """What a color of his is: his light, his gold, his robes, his linen and bone, or his iron."""
    h, s, v = colorsys.rgb_to_hsv(*(x / 255 for x in c))
    h *= 360
    if v < 0.10:
        return "ink"
    if 80 <= h <= 215 and s > 0.38 and v > 0.3:
        return "fire"
    if 14 <= h <= 60 and s > 0.42:
        return "gilt"
    if (h >= 250 or h < 14) and s > 0.22:
        return "cloth"
    return "linen" if v > 0.5 else "iron"


def tone(ramp, t):
    return ramp[max(0, min(len(ramp) - 1, int(t * len(ramp))))]


def main():
    he = ART / "hollowbishop"
    frames = lambda clip: [Priest(he / f"animations/{clip}/south/frame_{f:03}.png") for f in range(FRAMES)]
    stand = Priest(he / "rotations/south.png")
    clips = {clip: frames(clip) for clip in CLIPS}
    lamp = [p for p, c in stand.on.items() if stuff(c) == "fire" and p[0] < stand.middle]
    lamp = (sum(x for x, _ in lamp) / len(lamp), sum(y for _, y in lamp) / len(lamp))
    far = {p: math.dist(p, lamp) + 12 * noise(p[0] // 2, p[1] // 2, 2) for p in stand.on}
    out = {p: d / max(far.values()) for p, d in far.items()}
    left, right, y = stand.brim()
    cup = ((left + right) / 2, y)
    poured = {p: math.dist(p, cup) + 12 * noise(p[0] // 2, 0, 3) for p in stand.bowl()}
    pour = {p: d / max(poured.values()) for p, d in poured.items()}
    for name, before, order, edge in [("vigil", stand.on, out, WHITE), ("bowl", stand.vigil(), pour, HOT)]:
        at = ART / f"hollowbishop_{name}"
        look = getattr(Priest, name)
        stand.write(at / "rotations/south.png", look(stand))
        for clip, drawn in clips.items():
            for f, body in enumerate(drawn):
                body.write(at / f"animations/{clip}/south/frame_{f:03}.png", look(body, f))
        for f in range(FRAMES):
            step = spread(stand, before, look(stand), order, (f + 1) / FRAMES * 1.08, edge)
            stand.write(at / f"animations/change/south/frame_{f:03}.png", step)
        for f, body in enumerate([stand, *clips["attack"]]):
            was, now = (body.on if name == "vigil" else body.vigil(f)), look(body, f)
            if name == "vigil":
                early = {p: now[p] if stuff(body.on[p]) == "fire" else c for p, c in was.items()}
            else:
                early = {p: now[p] if p in now and p[0] > body.middle + 26 else c for p, c in was.items()}
            body.write(at / f"animations/showing/south/frame_{f:03}.png", early)


if __name__ == "__main__":
    main()

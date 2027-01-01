#!/usr/bin/env python3
"""Ometus in his later stages: what shines in him is whoever he has brought back, and then the hour.

    python3 client/scripts/make_ometus_looks.py

Writes `bosses/ometus_signalled` (Termina's furnace), `bosses/ometus_overgrown` (Nestiph's garden),
`bosses/ometus_feasting` (Slake's table), `bosses/ometus_sanded`, `bosses/ometus_noon` and
`bosses/ometus_undone` as `make_slake_looks.py` does for Slake.
"""
import math
from concurrent.futures import ProcessPoolExecutor

from make_briarlord_looks import ART, FRAMES, noise, spread
from make_colossus_looks import tone
from make_slake_looks import CLIPS, Him, hue

FURNACE = [(120, 20, 6), (206, 52, 10), (255, 118, 26), (255, 190, 78), (255, 244, 196)]
ENGINE = [(8, 14, 12), (16, 32, 28), (28, 54, 46), (48, 84, 70), (84, 124, 104)]
BRASS = [(44, 22, 8), (92, 50, 16), (150, 92, 30), (206, 146, 58), (246, 208, 118)]
SOOT = [(8, 7, 9), (22, 18, 20), (40, 32, 32), (62, 50, 46)]
SIGNAL = [(70, 4, 8), (150, 12, 16), (230, 36, 30), (255, 130, 100)]

SPORE = [(40, 92, 14), (96, 164, 24), (168, 224, 48), (222, 252, 116), (250, 255, 212)]
BARK = [(14, 12, 8), (32, 26, 16), (56, 46, 26), (84, 72, 40), (120, 108, 64)]
MOSS = [(26, 40, 16), (52, 78, 28), (88, 120, 44), (134, 162, 72), (188, 204, 122)]
PETAL = [(96, 18, 62), (170, 44, 106), (232, 98, 156), (255, 182, 212)]
LEAF = [(12, 32, 14), (22, 58, 24), (42, 92, 34), (78, 134, 50)]

WINE = [(110, 4, 30), (182, 16, 48), (240, 54, 76), (255, 142, 140), (255, 230, 216)]
VELVET = [(18, 4, 14), (42, 10, 28), (74, 18, 44), (112, 32, 62), (156, 60, 90)]
CHINA = [(84, 74, 96), (142, 130, 152), (196, 186, 202), (234, 226, 234), (255, 252, 248)]
GILT = [(84, 48, 10), (152, 98, 20), (220, 164, 44), (255, 226, 120)]
LINEN = [(80, 62, 60), (140, 120, 110), (196, 178, 160), (238, 226, 206)]

SAND = [(150, 92, 30), (206, 146, 58), (244, 200, 104), (255, 232, 164), (255, 250, 226)]
STONE = [(40, 28, 20), (72, 52, 36), (108, 82, 56), (148, 116, 80), (190, 158, 114)]
PALE = [(78, 60, 44), (124, 100, 74), (172, 146, 108), (212, 188, 146), (244, 228, 192)]
BRONZE = [(26, 30, 28), (48, 58, 52), (80, 96, 82), (126, 142, 116)]

MARBLE = [(120, 126, 148), (168, 174, 194), (208, 214, 228), (236, 240, 248), (255, 255, 255)]
NIGHT = [(4, 6, 22), (10, 16, 48), (20, 32, 84), (40, 64, 138)]
SUN = [(150, 92, 12), (214, 150, 28), (255, 206, 70), (255, 240, 164)]
DUSK = [(60, 64, 112), (96, 102, 156), (140, 148, 196), (190, 196, 226)]

VOID = [(5, 4, 14), (11, 8, 28), (20, 14, 46), (34, 24, 70), (54, 40, 100)]
STAR = [(150, 120, 255), (226, 214, 255), (255, 255, 255)]
RIFT = [(66, 14, 120), (128, 36, 206), (190, 92, 255), (230, 176, 255), (255, 246, 255)]
ASH = [(40, 36, 52), (78, 72, 96), (126, 118, 146), (182, 176, 198), (236, 232, 246)]
DIM = [(24, 20, 34), (52, 44, 66), (86, 76, 104), (130, 120, 150)]
GONE = (-1, -1, -1)


class Ometus(Him):
    def kind(self, p):
        h, s, v = hue(self.on[p])
        if v > 0.80 and (s < 0.16 or 160 <= h <= 205) or 165 <= h <= 205 and s > 0.45 and v > 0.34:
            return "light"
        if 24 <= h <= 58 and s > 0.50 and v > 0.30:
            return "gold"
        if v < 0.13:
            return "line"
        if (h >= 255 or h < 22) and s > 0.16 and v < 0.48 and self.part(p)[1] < 118:
            return "cloth"
        if v > 0.34 and s < 0.34 and not 90 <= h <= 250:
            return "bone"
        return "hide"

    def level(self, p):
        v = hue(self.on[p])[2]
        return {"light": (v - 0.30) / 0.70, "bone": (v - 0.25) / 0.62, "hide": v / 0.52, "cloth": v / 0.50}.get(self.kind(p), v)

    def signalled(self):
        def lamps(p, k, v):
            if k == "gold":
                return tone(SIGNAL, v)
            if k == "hide" and p[1] % 9 == 0 and p[0] % 7 == 3:
                return BRASS[3]
        return self.dressed({"light": FURNACE, "bone": BRASS, "hide": ENGINE, "cloth": SOOT}, lamps)

    def overgrown(self):
        def grown(p, k, v):
            n = noise(p[0] // 5, p[1] // 5, 301)
            if k in ("bone", "hide") and n > 0.62:
                return tone(MOSS if noise(p[0] // 2, p[1] // 2, 302) > 0.3 else LEAF, v)
            if k in ("bone", "hide") and noise(p[0] // 3, p[1] // 3, 303) > 0.975:
                return PETAL[2 if v > 0.4 else 1]
        return self.dressed({"light": SPORE, "bone": MOSS, "hide": BARK, "gold": PETAL, "cloth": LEAF}, grown)

    def feasting(self):
        def spilt(p, k, v):
            x, up = self.part(p)
            if k == "cloth" and up > 104 - noise(p[0] // 2, 0, 311) * 42:
                return tone(WINE[:3], v)
            if k == "bone" and noise(p[0] // 2, p[1] // 9, 312) > 0.93:
                return WINE[1]
        return self.dressed({"light": WINE, "bone": CHINA, "hide": VELVET, "gold": GILT, "cloth": LINEN}, spilt)

    def sanded(self):
        def worn(p, k, v):
            x, up = self.part(p)
            if k != "light":
                band = (p[1] + int(3 * math.sin(p[0] / 7))) % 11 < 2
                grain = 0.10 * (noise(*p, 321) - 0.5) - (0.10 if band else 0)
                if up < 46 and noise(p[0] // 2, p[1] // 2, 322) > 0.35 + up / 60:
                    return GONE if noise(*p, 323) > 0.45 else SAND[2]
                ramp = {"bone": PALE, "hide": STONE, "gold": BRONZE, "cloth": STONE}.get(k)
                return ramp and tone(ramp, v + grain)
        return self.dressed({"light": SAND}, worn)

    def noon(self):
        def struck(p, k, v):
            if k == "light":
                return (255, 244, 190) if noise(*p, 331) > 0.985 else tone(NIGHT[::-1], v * 0.96)
            if k == "line":
                return DUSK[0]
        return self.dressed({"bone": SUN, "hide": MARBLE, "gold": NIGHT, "cloth": DUSK}, struck)

    def undone(self):
        def night(p, k, v):
            if k in ("hide", "cloth", "line"):
                n = noise(*p, 341)
                if n > 0.989:
                    return STAR[2 if n > 0.997 else 1 if n > 0.993 else 0]
                haze = 0.22 * max(0.0, math.sin(p[0] / 17 + p[1] / 23) * math.sin(p[1] / 13 - p[0] / 29))
                return tone(VOID, (0 if k == "line" else v * 0.7) + haze)
        return self.dressed({"light": RIFT, "bone": ASH, "gold": DIM}, night)


LOOKS = [None, "signalled", "overgrown", "feasting", "sanded", "noon", "undone"]
# Where each starts on him, across and up from the floor, and what runs ahead of it.
FROM = {
    "signalled": ((0, 122), FURNACE[3]),
    "overgrown": ((0, 0), SPORE[3]),
    "feasting": ((0, 214), WINE[3]),
    "sanded": ((0, 300), SAND[3]),
    "noon": ((0, 150), SUN[3]),
    "undone": ((-60, 20), STAR[1]),
}


def wears(body, name):
    got = getattr(body, name)() if name else dict(body.on)
    return {p: c for p, c in got.items() if c is not GONE}


def draw(n):
    """Everything of one look, and the change into it from the one before."""
    it, was, name = ART / "ometus", LOOKS[n - 1], LOOKS[n]
    at, (source, edge) = ART / f"ometus_{name}", FROM[name]
    stand = Ometus(it / "rotations/south.png")
    clips = {clip: [Ometus(it / f"animations/{clip}/south/frame_{f:03}.png") for f in range(FRAMES)] for clip in CLIPS}
    away = lambda body, p: math.dist(body.part(p), source) + 30 * noise(p[0] // 4, p[1] // 4, 340 + n)
    far = {p: away(stand, p) for p in stand.on}
    order = {p: d / max(far.values()) for p, d in far.items()}
    near = sorted(far.values())[len(far) // 7]
    before, after = wears(stand, was), wears(stand, name)
    stand.write(at / "rotations/south.png", after)
    for clip, frames in clips.items():
        for f, body in enumerate(frames):
            body.write(at / f"animations/{clip}/south/frame_{f:03}.png", wears(body, name))
    for f in range(FRAMES):
        step = after if f == FRAMES - 1 else spread(stand, before, after, order, (f + 1) / FRAMES * 1.08, edge)
        stand.write(at / f"animations/change/south/frame_{f:03}.png", {p: c for p, c in step.items() if c})
    for f, body in enumerate([stand, *clips["attack"]]):
        now, old = wears(body, name), wears(body, was)
        both = {p: now.get(p, c) if away(body, p) < near else c for p, c in old.items()}
        body.write(at / f"animations/showing/south/frame_{f:03}.png", both)


def main():
    with ProcessPoolExecutor(4) as pool:
        list(pool.map(draw, range(1, len(LOOKS))))


if __name__ == "__main__":
    main()

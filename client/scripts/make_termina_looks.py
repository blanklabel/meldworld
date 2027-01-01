#!/usr/bin/env python3
"""Termina in her later stages, and the parts that are bolted to her.

    python3 client/scripts/make_termina_looks.py

Writes `bosses/termina_stoked` (open at the belly, and running hot) and `bosses/termina_cold` (switched
off) as `make_pyrewarden_looks.py` does for the Pyrewarden, and her Lamp, Piston and Boiler into
`bosses/termina`, each `on`, `lit` with the current in it, and `dark`. The Boiler also heats up in three.
"""
import math

import numpy as np

from make_briarlord_looks import ART, FRAMES, noise, spread
from make_colossus_looks import tone
from make_headstone import FOOT, png
from make_pyrewarden_looks import Warden, hue, whole
from make_railway import BRASS, IRON, RUST, SOOT, Scene, ball, box, capsule, cone, oval, render, ring
from make_slimeling import WAYS

CLIPS = ["attack", "cast", "idle"]
HOT = [(18, 10, 12), (46, 24, 24), (78, 38, 30), (118, 54, 34), (168, 80, 36), (222, 124, 48), (255, 186, 92)]
FIRE = [(255, 248, 210), (255, 214, 96), (255, 146, 34), (222, 74, 18), (138, 30, 16)]
OFF = [(10, 11, 15), (24, 27, 35), (40, 45, 56), (58, 65, 78), (80, 88, 102), (106, 115, 128), (142, 150, 160)]
DULL = [(20, 17, 18), (46, 41, 38), (74, 67, 60), (104, 95, 84), (134, 124, 110)]
PALE = [(18, 17, 22), (42, 38, 46), (66, 60, 68), (92, 84, 90), (116, 108, 112)]
BLUE = [(232, 255, 255), (120, 240, 250), (60, 160, 240)]
BELLY = 66


class Engine(Warden):
    def __init__(self, path):
        super().__init__(path)
        self.heart = (self.middle, self.top + BELLY)

    def stoked(self):
        """Her steel gone to hot iron, what ran blue running orange, and a fire behind the gears."""
        out = {}
        for p, c in self.on.items():
            h, s, _ = hue(c)
            far, v = self.from_heart(*p), max(c) / 255
            if p in self.fire:
                out[p] = FIRE[0 if min(c) > 170 else 1 if v > 0.9 else 2]
            elif far < 15 and max(c) > 26:
                lick = far / 15 + 0.35 * (noise(p[0] // 2, p[1] // 2, 81) - 0.5)
                out[p] = FIRE[1 if lick < 0.35 else 2 if lick < 0.7 else 3] if v < 0.62 else tone(HOT, v)
            elif 150 <= h <= 260 or s < 0.18:
                out[p] = tone(HOT, v * 0.98 + max(0.0, 0.24 * (1 - far / 60)))
            else:
                out[p] = tuple(min(255, int(k * w)) for k, w in zip(c, (1.08, 0.88, 0.72)))
        return out

    def cold(self):
        out = {}
        for p, c in self.on.items():
            h, s, v = hue(c)
            if p in self.fire:
                if self.on_him(p):
                    out[p] = OFF[1]
            elif 25 <= h <= 62 and s > 0.4:
                out[p] = tone(DULL, v * 0.92)
            elif (h < 25 or h > 330) and s > 0.35:
                out[p] = tone(PALE, v * 0.95)
            else:
                out[p] = tone(OFF, v * 0.86)
        return whole(out)


def bolts(img, at, seed, reach):
    """Current jumping off `at`, as the arcs on her own armor do."""
    for n in range(5):
        x, y = at
        way = n / 5 * math.tau + noise(n, seed, 82)
        for k in range(int(reach * (0.7 + 0.5 * noise(n, seed, 83)))):
            if k % 5 == 0:
                turn = (noise(k, n + seed * 7, 84) - 0.5) * 2.2
            x, y = x + math.cos(way + turn), y + math.sin(way + turn)
            i, j = int(y), int(x)
            if 1 <= i < img.shape[0] - 1 and 1 <= j < img.shape[1] - 1:
                img[i, j] = (*BLUE[0 if k % 5 else 1], 255)
                if not img[i, j + 1, 3]:
                    img[i, j + 1] = (*BLUE[2], 255)


def foot(s, wide):
    s.add(box((0, 3, 0), (wide, 3.5, wide * 0.8), 1.5), IRON)
    for side in (-1, 1):
        for deep in (-1, 1):
            s.add(ball((side * (wide - 3), 6.5, deep * (wide * 0.8 - 3)), 1.8), BRASS)
        s.add(capsule((side * (wide - 2), 4, -4), (side * (wide + 9), 1.5, -10), 2.0), SOOT)


def lamp(state):
    s = Scene()
    foot(s, 13)
    s.add(cone(5, 50, 4.5, 3.4), IRON)
    for y in (16, 30, 44):
        s.add(cone(y - 1.5, y + 1.5, 5.6, 5.6), BRASS)
    glass, shine = {"on": ((206, 40, 44), (255, 120, 104)), "lit": ((255, 222, 130), (255, 252, 226)), "dark": ((40, 18, 24), (74, 40, 46))}[state]
    s.add(ball((0, 64, 2), 14), glass, flat=True)
    s.add(ball((-5, 69, 13.0), 3.6), shine, flat=True)
    for normal in ((1, 0, 0), (0, 0, 1)):
        s.add(ring((0, 64, 2), 14.4, 1.5, normal), BRASS)
    s.add(cone(75, 82, 9.5, 4.0, z=2), BRASS)
    s.add(cone(48, 53, 5, 9, z=2), BRASS)
    return s, 64


def piston(state):
    s = Scene()
    foot(s, 17)
    out = {"on": 14, "lit": 26, "dark": 4}[state]
    s.add(cone(6, 44, 14, 14), IRON)
    for y in (10, 27, 43):
        s.add(cone(y - 2, y + 2, 15.6, 15.6), BRASS)
    s.add(cone(44, 46 + out, 5.5, 5.5), [(96, 104, 120), (130, 140, 158), (168, 178, 194), (204, 214, 226), (240, 246, 252)])
    s.add(box((0, 51 + out, 0), (17, 7.5, 12), 2.5), RUST)
    s.add(box((0, 57 + out, 0), (18.5, 2.5, 13), 1), IRON)
    glow = {"on": (255, 146, 34), "lit": (255, 244, 190), "dark": (34, 26, 30)}[state]
    for y in (18.5, 35):
        s.add(box((0, y, 13.2), (6.5, 2.2, 2), 0.8), glow, flat=True)
    return s, 40


def kettle(state, heat=0):
    s = Scene()
    foot(s, 18)
    r = 19.0 * (1 + 0.075 * heat)
    shell = [RUST, RUST, [(70, 28, 20), (118, 44, 26), (164, 66, 32), (206, 98, 44), (240, 146, 76)], [(128, 34, 18), (190, 62, 22), (236, 104, 32), (255, 160, 62), (255, 220, 132)]][heat]
    seams = lambda q: 1.5 * (np.abs(np.arctan2(q[:, 0], q[:, 2]) % (math.pi / 3) - math.pi / 6) < 0.04)
    s.add(cone(9, 46, r, r), shell, band=seams)
    s.add(oval((0, 46, 0), (r, 11 + 2 * heat, r)), shell if heat == 3 else IRON)
    for y in (12, 45):
        s.add(cone(y - 2, y + 2, r + 1.5, r + 1.5), BRASS)
    s.add(cone(54, 68, 5.0, 4.6, x=-7, z=-4), IRON)
    s.add(cone(66, 70, 6.8, 6.8, x=-7, z=-4), RUST)
    s.add(oval((0, 37, r + 0.5), (8.5, 8.5, 3)), (236, 226, 196), flat=True)
    s.add(ring((0, 37, r + 2), 8.6, 1.7, (0, 0, 1)), BRASS)
    a = -2.1 + 1.35 * heat if state != "lit" else 1.2
    s.add(capsule((0, 37, r + 4), (math.sin(a) * 6.5, 37 + math.cos(a) * 6.5, r + 4), 1.1), (176, 24, 30), flat=True)
    fire = {"on": (255, 146, 34), "lit": (255, 244, 190), "dark": (30, 24, 28)}[state]
    s.add(box((0, 20, r), (10, 5.5, 2.5), 1.5), fire if heat < 2 else FIRE[1], flat=True)
    for k in (-1, 0, 1):
        s.add(box((k * 5.0, 20, r + 2.2), (1.1, 6, 1.1), 0.5), IRON)
    return s, 36


def parts(to):
    for name, draw in (("lamp", lamp), ("piston", piston), ("boiler", kettle)):
        for state in ("on", "lit", "dark"):
            scene, mid = draw(state)
            img = render(scene, WAYS["south"])
            if state == "dark":
                grey = img[..., :3].mean(-1, keepdims=True)
                img[..., :3] = (img[..., :3] * 0.35 + grey * 0.25).astype(np.uint8)
            if state == "lit":
                bolts(img, (img.shape[1] / 2, FOOT - mid), len(name), 44)
            png(str(to / f"{name}_{state}.png"), img)
    for heat in (1, 2, 3):
        png(str(to / f"boiler_hot_{heat}.png"), render(kettle("on", heat)[0], WAYS["south"]))


def main():
    it = ART / "termina"
    stand = Engine(it / "rotations/south.png")
    clips = {clip: [Engine(it / f"animations/{clip}/south/frame_{f:03}.png") for f in range(FRAMES)] for clip in CLIPS}
    stoked, cold = stand.stoked(), stand.cold()

    def ranked(key, over):
        far = {p: key(*p) for p in over}
        most = max(far.values())
        return {p: d / most for p, d in far.items()}

    opens = ranked(lambda x, y: stand.from_heart(x, y) + 24 * noise(x // 3, y // 3, 85), {**stand.on, **stoked})
    fades = ranked(lambda x, y: 170 - stand.from_heart(x, y) + 24 * noise(x // 3, y // 3, 86), {**stand.on, **cold})
    for name, before, after, order, edge in [("stoked", stand.on, stoked, opens, FIRE[0]), ("cold", stoked, cold, fades, FIRE[3])]:
        at = ART / f"termina_{name}"
        look = getattr(Engine, name)
        stand.write(at / "rotations/south.png", after)
        for clip, drawn in clips.items():
            for f, body in enumerate(drawn):
                body.write(at / f"animations/{clip}/south/frame_{f:03}.png", look(body))
        for f in range(FRAMES):
            step = spread(stand, before, after, order, (f + 1) / FRAMES * 1.08, edge) if f < FRAMES - 1 else after
            stand.write(at / f"animations/change/south/frame_{f:03}.png", {p: c for p, c in step.items() if c})
        for f, body in enumerate([stand, *clips["attack"]]):
            now, was = look(body), body.on if name == "stoked" else body.stoked()
            near = lambda p: body.from_heart(*p) + 7 * noise(p[0] // 2, p[1] // 2, 87) < 24
            early = (lambda p: near(p)) if name == "stoked" else (lambda p: p[1] - body.top > 104 + 12 * noise(p[0] // 2, 0, 88))
            body.write(at / f"animations/showing/south/frame_{f:03}.png", {p: now.get(p, c) if early(p) else c for p, c in was.items()})
    parts(it)


if __name__ == "__main__":
    main()

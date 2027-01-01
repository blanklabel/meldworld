#!/usr/bin/env python3
"""The Choirmother in her later stages (DG-211), and the Choristers who stand behind her.

    python3 client/scripts/make_choirmother_looks.py

Writes `bosses/choirmother_gilt` (lit by every candle there is) and `bosses/choirmother_white` (all
voice) as `make_colossus_looks.py` does for the Colossus, and `bosses/choirmother/chorister` with one of
her choir singing, drawing breath and hushed.
"""
import math
from make_briarlord_looks import ART, FRAMES, noise, spread
from make_colossus_looks import Statue, tone

CLIPS = ["attack", "grasp", "wail"]
NIGHT = [(12, 6, 14), (34, 16, 34), (62, 28, 52), (98, 48, 66), (142, 82, 78), (196, 140, 100), (244, 210, 150)]
GILT = [(255, 246, 200), (250, 200, 92), (190, 122, 40)]
SNOW = [(36, 34, 62), (112, 112, 158), (164, 166, 206), (204, 206, 234), (228, 230, 248), (246, 246, 255), (255, 255, 255)]
VOID = (18, 10, 40)
ROBE = [(14, 10, 24), (48, 28, 64), (84, 48, 98), (124, 78, 130), (170, 122, 160), (218, 186, 200), (246, 232, 226)]
DUST = [(14, 14, 20), (38, 38, 48), (60, 60, 72), (84, 84, 96), (110, 110, 122), (140, 140, 150), (172, 172, 180)]
SIDES = [(-1, 0), (1, 0), (0, -1), (0, 1)]


def light(c):
    return (c[0] * 0.3 + c[1] * 0.6 + c[2] * 0.1) / 255


class Nun(Statue):
    def __init__(self, path):
        super().__init__(path)
        head = [x for (x, y) in self.on if y < self.top + 20 and light(self.on[x, y]) > 0.5]
        self.middle = sum(head) / len(head) if head else self.middle
        self.rows = {}
        for x, y in self.on:
            self.rows.setdefault(y, []).append(x)

    def face(self, x, y):
        return ((x - self.middle) / 7.5) ** 2 + ((y - self.top - 14) / 9.5) ** 2 < 1

    def rim(self, x, y):
        return any((x + a, y + b) not in self.on for a, b in SIDES)

    def gilt(self):
        """Wine-dark cloth with its edges in gold, as if every candle in the place had been lit."""
        out = {}
        for (x, y), c in self.on.items():
            t = light(c)
            if self.face(x, y):
                out[x, y] = c if t < 0.35 else tone(NIGHT, 0.45 + t * 0.55)
            elif t > 0.62:
                out[x, y] = GILT[0 if t > 0.86 else 1]
            elif t > 0.44 and noise(x, y, 51) > 0.35:
                out[x, y] = GILT[2]
            else:
                out[x, y] = tone(NIGHT, t * 1.25)
        return self.crowned(out, GILT, 17)

    def white(self):
        """Nothing left of her but voice: white all through, and dark where her eyes and mouth are."""
        out = {}
        for (x, y), c in self.on.items():
            t = light(c)
            if self.face(x, y):
                out[x, y] = VOID if t < 0.30 else SNOW[6]
            elif self.rim(x, y) and t < 0.2:
                out[x, y] = SNOW[0]
            else:
                out[x, y] = tone(SNOW, 0.34 + (1 - t) * 0.62) if t > 0.06 else SNOW[1]
        return self.crowned(out, [SNOW[6], SNOW[5], SNOW[2]], 21)

    def crowned(self, out, tones, wide):
        at = (self.middle, self.top + 12)
        for k in range(240):
            way = k / 240 * math.tau
            ray = 3 if k % 20 < 4 else 0
            for far in range(wide, wide + 1 + ray):
                p = (round(at[0] + math.cos(way) * far), round(at[1] + math.sin(way) * far))
                if p not in self.on and p[1] < self.top + 22:
                    out[p] = tones[min(2, far - wide)]
        return out

    def chorister(self, hushed=False, breath=False):
        """A small one of her, with only the hands it was born with, folded away."""
        ramp = DUST if hushed else ROBE
        out = {}
        for (x, y), c in self.on.items():
            dx, dy = abs(x - self.middle), y - self.top
            wide = 12 if dy < 22 else 15 + (dy - 22) * 0.10 if dy < 62 else 19 + (dy - 62) * 0.42
            if dx > wide + noise(y // 2, 0, 52) * 1.5 or dy > 108:
                continue
            t = light(c)
            sag = 3 if hushed and dy < 24 else 0
            if self.face(x, y):
                own = ramp[1] if t < 0.3 else tone(ramp, 0.55 + t * 0.45)
                if dx < 3 and 17 <= dy <= 22:
                    own = ramp[5 if hushed or breath else 0]
                if hushed and 9 <= dy <= 13 and dx > 1:
                    own = ramp[4]
            else:
                edge = dx > wide - 1.5 or self.rim(x, y)
                own = ramp[0] if edge else tone(ramp, 0.16 + t * 0.9)
            out[x, y + sag] = own
        return out

    def write(self, path, colors):
        whole = self.px
        self.px = bytes(len(whole))
        super().write(path, {(x, y): c for (x, y), c in colors.items() if 0 <= x < self.w and 0 <= y < self.h})
        self.px = whole


def main():
    it = ART / "choirmother"
    stand = Nun(it / "rotations/south.png")
    clips = {clip: [Nun(it / f"animations/{clip}/south/frame_{f:03}.png") for f in range(FRAMES)] for clip in CLIPS}
    gilt, white = stand.gilt(), stand.white()
    mouth = (stand.middle, stand.top + 20)

    def ranked(key, over):
        far = {p: key(*p) for p in over}
        most = max(far.values())
        return {p: d / most for p, d in far.items()}

    climbs = ranked(lambda x, y: 200 - y + 40 * noise(x // 3, y // 3, 53), {**stand.on, **gilt})
    sung = ranked(lambda x, y: math.dist((x, y), mouth) + 14 * noise(x // 2, y // 2, 54), {**stand.on, **gilt, **white})
    for name, before, after, order, edge in [("gilt", stand.on, gilt, climbs, GILT[0]), ("white", gilt, white, sung, SNOW[6])]:
        at = ART / f"choirmother_{name}"
        look = getattr(Nun, name)
        stand.write(at / "rotations/south.png", after)
        for clip, drawn in clips.items():
            for f, body in enumerate(drawn):
                body.write(at / f"animations/{clip}/south/frame_{f:03}.png", look(body))
        for f in range(FRAMES):
            step = spread(stand, before, after, order, (f + 1) / FRAMES * 1.08, edge) if f < FRAMES - 1 else after
            stand.write(at / f"animations/change/south/frame_{f:03}.png", {p: c for p, c in step.items() if c})
        for f, body in enumerate([stand, *clips["attack"]]):
            now, was = look(body), body.on if name == "gilt" else body.gilt()
            near = lambda x, y: math.dist((x, y), (body.middle, body.top + 14)) + 8 * noise(x // 2, y // 2, 55)
            body.write(at / f"animations/showing/south/frame_{f:03}.png", {p: now.get(p, was.get(p)) if near(*p) < 26 else was.get(p, now.get(p)) for p in {**was, **now} if (p in was or near(*p) < 26)})
    at = it / "chorister"
    stand.write(at / "singing.png", stand.chorister())
    stand.write(at / "breath.png", stand.chorister(breath=True))
    stand.write(at / "hushed.png", stand.chorister(hushed=True))


if __name__ == "__main__":
    main()

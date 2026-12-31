#!/usr/bin/env python3
"""The Gloamhound in its later stages (DG-209): gone to shadow, and with the last light in its throat.

    python3 client/scripts/make_gloamhound_looks.py

Writes `bosses/gloamhound_smoke` and `bosses/gloamhound_ember` as `make_colossus_looks.py` does for
the Colossus. `gloamhound_smoke/shade` is what it calls up: the same shadow with violet eyes.
"""
import math
from make_briarlord_looks import ART, FRAMES, noise, spread
from make_colossus_looks import Statue, tone

CLIPS = ["attack", "howl", "pounce"]
SMOKE = [(9, 6, 16), (15, 10, 27), (25, 18, 45), (40, 29, 72), (74, 55, 122)]
EMBER = [(11, 8, 10), (23, 16, 19), (41, 28, 30), (66, 45, 42), (98, 70, 58)]
GLOW = [(255, 246, 206), (255, 204, 92), (232, 122, 34), (140, 44, 18)]
HOWLED = (118, 104, 148)
RIM, MIST = (116, 86, 186), (52, 37, 92)
RED, HOT = (255, 58, 34), (255, 212, 158)
VIOLET, PALE = (142, 104, 255), (222, 206, 255)


def red(c):
    return c[0] > 150 and c[1] < 90


class Hound(Statue):
    def __init__(self, path):
        super().__init__(path)
        self.eyes = {p for p, c in self.on.items() if red(c)}
        self.eye_line = sum(y for _, y in self.eyes) / max(1, len(self.eyes)) if self.eyes else self.top + 42

    def rimmed(self, p):
        x, y = p
        return (x, y - 1) not in self.on or (x - 1, y) not in self.on and noise(y, 3, 4) > 0.35

    def eyed(self, out, iris, spark):
        """A pair of eyes a size larger, with a hot middle."""
        for x, y in self.eyes:
            for p in [(x, y), (x, y - 1)]:
                if p in self.on:
                    out[p] = iris
        for side in (-1, 1):
            own = [p for p in self.eyes if (p[0] - self.middle) * side > 0]
            if own:
                mid = (round(sum(x for x, _ in own) / len(own)), round(sum(y for _, y in own) / len(own)))
                out[mid] = spark
        return out

    def smoke(self, iris=RED, spark=HOT):
        """Flat black, coming off at the back and going to nothing at the feet."""
        out = {}
        bottom = max(y for _, y in self.on)
        for (x, y), c in self.on.items():
            sinks = (y - (bottom - 16)) / 16
            if sinks > 0 and noise(x // 2, y // 2, 21) < sinks * 0.75:
                continue
            out[x, y] = RIM if self.rimmed((x, y)) and y < bottom - 14 else tone(SMOKE, max(c) / 165 * 0.9)
        for x in range(int(self.middle) - 22, int(self.middle) + 23):
            tops = [y for (a, y) in self.on if a == x]
            if not tops:
                continue
            high = int(noise(x // 2, 0, 22) ** 2 * 15)
            for k in range(1, high):
                if noise(x // 2, k // 2, 23) > k / high * 0.8:
                    out[x + int(math.sin(k * 0.6 + x) * 1.2), min(tops) - k] = MIST if k > 2 else SMOKE[2]
        return self.eyed(out, iris, spark) if iris else out

    def shade(self):
        return self.smoke(VIOLET, PALE)

    def blink(self):
        return self.smoke(None)

    def chest(self):
        return self.middle, self.eye_line + 30

    def ember(self):
        """Lit from behind, and by what it has swallowed: that shows in its chest, past the dark of its head."""
        at, eyes = self.chest(), self.eye_line
        howls = sum(c == HOWLED for c in self.on.values()) > 40
        out = {}
        for (x, y), c in self.on.items():
            dx, dy = x - at[0], y - at[1]
            head = (dx / 11.5) ** 2 + ((y - eyes - 5) / 16.5) ** 2
            deep = math.hypot(dx * 1.15, dy) + 5 * noise(x // 2, y // 2, 24)
            bone = abs((dy + 0.5 * abs(dx)) % 8 - 4) < 0.6
            body = tone(EMBER, max(c) / 165 * 0.95)
            if c == HOWLED and howls:
                out[x, y] = GLOW[2] if noise(x // 2, y // 2, 29) > 0.35 else GLOW[3]
            elif self.rimmed((x, y)) and y < at[1] + 34:
                out[x, y] = GLOW[1] if y < eyes and noise(x, y, 25) > 0.3 else GLOW[2] if y < at[1] else GLOW[3]
            elif head < 1:
                out[x, y] = GLOW[2] if head > 0.80 and y > eyes + 8 else body
            elif deep < 6:
                out[x, y] = GLOW[0]
            elif deep < 11:
                out[x, y] = GLOW[1]
            elif deep < 15:
                out[x, y] = GLOW[2]
            elif deep < 19 or bone and deep < 25:
                out[x, y] = GLOW[3]
            else:
                out[x, y] = body
        return self.eyed(out, GLOW[1], GLOW[0])

    def write(self, path, colors):
        # Smoke stands where the hound did not, and leaves gaps where it did.
        self.px = bytearray(self.px)
        for x, y in self.on:
            if (x, y) not in colors:
                i = (y * self.w + x) * 4
                self.px[i : i + 4] = bytes(4)
        inside = {(x, y): c for (x, y), c in colors.items() if c and 0 <= x < self.w and 0 <= y < self.h}
        super().write(path, inside)
        self.px = self.kept

    @property
    def kept(self):
        return self._kept

    def keep(self):
        self._kept = bytes(self.px)
        return self


def main():
    it = ART / "gloamhound"
    load = lambda path: Hound(path).keep()
    stand = load(it / "rotations/south.png")
    clips = {clip: [load(it / f"animations/{clip}/south/frame_{f:03}.png") for f in range(FRAMES)] for clip in CLIPS}

    def ranked(key, over):
        far = {p: key(*p) for p in over}
        most = max(far.values())
        return {p: d / most for p, d in far.items()}

    smoked, lit = stand.smoke(), stand.ember()
    up = ranked(lambda x, y: 140 - y + 30 * noise(x // 2, y // 5, 26), {**stand.on, **smoked})
    throat = stand.chest()
    out = ranked(lambda x, y: math.dist((x, y), throat) + 18 * noise(x // 3, y // 3, 27), {**stand.on, **smoked})
    for name, before, after, order, edge in [("smoke", stand.on, smoked, up, RIM), ("ember", smoked, lit, out, GLOW[0])]:
        at = ART / f"gloamhound_{name}"
        look = getattr(Hound, name)
        stand.write(at / "rotations/south.png", after)
        for clip, drawn in clips.items():
            for f, body in enumerate(drawn):
                body.write(at / f"animations/{clip}/south/frame_{f:03}.png", look(body))
        for f in range(FRAMES):
            step = {p: c for p, c in spread(stand, before, after, order, (f + 1) / FRAMES * 1.08, edge).items() if c}
            if f == FRAMES - 1:
                step = after
            stand.write(at / f"animations/change/south/frame_{f:03}.png", step)
        for f, body in enumerate([stand, *clips["attack"]]):
            now = look(body)
            if name == "smoke":
                foot = max(y for _, y in body.on)
                early = {p: now.get(p) if p[1] > foot - 26 - 14 * noise(p[0] // 2, 0, 28) else c for p, c in body.on.items()}
            else:
                early = {**body.smoke()}
                early.update({p: c for p, c in now.items() if c in GLOW[:3] and math.dist(p, body.chest()) < 13})
            body.write(at / f"animations/showing/south/frame_{f:03}.png", {p: c for p, c in early.items() if c})
    at = ART / "gloamhound_smoke/shade"
    stand.write(at / "south.png", stand.shade())
    stand.write(at / "blink.png", stand.blink())
    for f, body in enumerate(clips["attack"]):
        body.write(at / f"attack_{f}.png", body.shade())


if __name__ == "__main__":
    main()

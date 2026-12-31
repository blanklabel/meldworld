#!/usr/bin/env python3
"""The Weeping Colossus in its later stages (DG-207): its own frames in the rain, and lit from inside.

    python3 client/scripts/make_colossus_looks.py

Writes `bosses/weepingcolossus_rain` and `bosses/weepingcolossus_bright` as `make_briarlord_looks.py`
does for the Briar Lord, with its two other clips as well.
"""
import colorsys, math
from make_briarlord_looks import ART, CLEAR, FRAMES, noise, spread
from pad_sprites import read_png, write_png

CLIPS = ["attack", "chain_sweep", "sorrow_quake"]
WHITE, GOLD, AMBER = (255, 252, 226), (255, 206, 92), (206, 122, 34)
WET = [(9, 12, 20), (20, 27, 41), (33, 45, 64), (50, 67, 90), (74, 97, 122), (112, 140, 164), (186, 212, 228)]
WARM = [(20, 14, 14), (52, 40, 36), (88, 70, 60), (126, 104, 88), (164, 140, 118), (200, 178, 150), (236, 220, 190)]


class Statue:
    def __init__(self, path):
        self.w, self.h, self.px = read_png(path)
        self.on = {(x, y): self.at(x, y) for y in range(self.h) for x in range(self.w) if self.px[(y * self.w + x) * 4 + 3] >= CLEAR}
        self.top = min(y for _, y in self.on)
        self.middle = sum(x for x, _ in self.on) / len(self.on)
        self.gold = {p for p, c in self.on.items() if lit(*c)}

    def at(self, x, y):
        i = (y * self.w + x) * 4
        return tuple(self.px[i : i + 3])

    def rain(self):
        """Dark and running with water: a bright edge wherever the light catches it, and its own light put out."""
        out = {}
        for (x, y), c in self.on.items():
            t = max(c) / 255
            if (x, y) in self.gold:
                out[x, y] = (150, 186, 206) if t > 0.75 else (84, 108, 132)
                continue
            runs = noise(x, 0, 5) > 0.72 and noise(x, (y + int(noise(x, 1, 6) * 9)) // 9, 7) > 0.45
            out[x, y] = tone(WET, t * 0.92 + (0.16 if runs and t > 0.2 else 0))
        return out

    def bright(self):
        """Warm stone, split along the cracks it had and a great many more."""
        at = (round(self.middle), self.top)
        split = {(x + at[0], y + at[1]): far for (x, y), far in CRACKS.items()}
        hot = self.gold | {p for p, far in split.items() if far < 0.55}
        out = {}
        for (x, y), c in self.on.items():
            beside = [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
            if (x, y) in hot:
                out[x, y] = WHITE
            elif (x, y) in split or max(c) >= 30 and any(p in hot for p in beside):
                out[x, y] = GOLD
            elif max(c) >= 30 and any(p in split for p in beside):
                out[x, y] = AMBER
            else:
                out[x, y] = WARM[0] if max(c) < 30 else tone(WARM, max(c) / 255 * 0.95)
        return out

    def write(self, path, colors):
        out = bytearray(self.px)
        for (x, y), c in colors.items():
            i = (y * self.w + x) * 4
            out[i : i + 4] = bytes((*c, 255))
        path.parent.mkdir(parents=True, exist_ok=True)
        write_png(path, self.w, self.h, bytes(out))


def lit(r, g, b):
    h, s, v = colorsys.rgb_to_hsv(r / 255, g / 255, b / 255)
    return 24 <= h * 360 <= 62 and s > 0.42 and v > 0.5


def tone(ramp, t):
    return ramp[max(0, min(len(ramp) - 1, int(t * len(ramp))))]


def grow():
    """Cracks from the chest outward, forking as they go: how far along its crack each pixel is, 0 to 1."""
    out, tips = {}, [(0.0, 46.0, math.radians(d), 0.0) for d in (-158, -112, -22, 24, 68, 112, 158)]
    while tips:
        x, y, way, gone = tips.pop()
        turn = 0
        while gone < 1:
            step = len(out) + int(gone * 50)
            if turn == 0:
                way += (noise(step, int(x), 11) - 0.5) * 1.5
                turn = 3 + int(noise(step, int(y), 12) * 5)
                if 0.12 < gone < 0.75 and noise(step, 1, 13) > 0.62:
                    tips.append((x, y, way + (0.9 if noise(step, 2, 14) > 0.5 else -0.9), gone + 0.2))
            x, y, turn, gone = x + math.cos(way), y + math.sin(way), turn - 1, gone + 1 / 85
            if not (abs(x) < 15 and 12 < y < 40):
                out.setdefault((round(x), round(y)), gone)
    return out


TEAR = """
....k....
....k....
...kgk...
...kgk...
..kgwgk..
..kgwgk..
.kgwwggk.
.kgwwggk.
kggwwggak
kggwggaak
kgggggaak
.kggaaak.
..kkkkk..
"""


def tear(path):
    """A golden tear, standing on the bottom edge of its picture."""
    tones = {"k": (74, 38, 10), "g": GOLD, "w": WHITE, "a": AMBER}
    lines, size = TEAR.split(), 24
    out = bytearray(size * size * 4)
    for row, line in enumerate(lines):
        for i, c in enumerate(line):
            if c != ".":
                at = ((size - len(lines) + row) * size + i + 7) * 4
                out[at : at + 4] = bytes((*tones[c], 255))
    write_png(path, size, size, bytes(out))


def main():
    it = ART / "weepingcolossus"
    frames = lambda clip: [Statue(it / f"animations/{clip}/south/frame_{f:03}.png") for f in range(FRAMES)]
    stand = Statue(it / "rotations/south.png")
    clips = {clip: frames(clip) for clip in CLIPS}
    chest = (stand.middle, stand.top + 44)

    def ranked(key):
        far = {p: key(*p) for p in stand.on}
        most = max(far.values())
        return {p: d / most for p, d in far.items()}

    down = ranked(lambda x, y: y - stand.top + 26 * noise(x // 2, 0, 2))
    out = ranked(lambda x, y: math.dist((x, y), chest) + 22 * noise(x // 3, y // 3, 3))
    for name, before, order, edge in [("rain", stand.on, down, (206, 230, 242)), ("bright", stand.rain(), out, WHITE)]:
        at = ART / f"weepingcolossus_{name}"
        look = Statue.rain if name == "rain" else Statue.bright
        stand.write(at / "rotations/south.png", look(stand))
        for clip, drawn in clips.items():
            for f, body in enumerate(drawn):
                body.write(at / f"animations/{clip}/south/frame_{f:03}.png", look(body))
        for f in range(FRAMES):
            step = spread(stand, before, look(stand), order, (f + 1) / FRAMES * 1.08, edge)
            stand.write(at / f"animations/change/south/frame_{f:03}.png", step)
        for f, body in enumerate([stand, *clips["attack"]]):
            was, now = (body.on if name == "rain" else body.rain()), look(body)
            if name == "rain":
                early = {p: now[p] if p[1] - body.top < 24 + 20 * noise(p[0] // 2, 0, 2) else c for p, c in was.items()}
            else:
                early = {p: now[p] if now[p] in (WHITE, GOLD) and math.dist(p, (body.middle, body.top + 44)) < 34 else c for p, c in was.items()}
            body.write(at / f"animations/showing/south/frame_{f:03}.png", early)
    tear(ART / "weepingcolossus_rain/tear.png")


CRACKS = grow()

if __name__ == "__main__":
    main()

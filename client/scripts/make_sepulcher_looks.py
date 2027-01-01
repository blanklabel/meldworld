#!/usr/bin/env python3
"""The Sepulcher in its later stages (DG-213): its own frames alight with grave-fire, and caked in clay.

    python3 client/scripts/make_sepulcher_looks.py

Writes `bosses/sepulcher_wisp` and `bosses/sepulcher_clay` as `make_briarlord_looks.py` does for the
Briar Lord, with its two other clips as well, and the light that goes round it for each grave.
"""
import math
from make_briarlord_looks import ART, CLEAR, FRAMES, noise, spread
from pad_sprites import read_png, write_png

CLIPS = ["attack", "phantom", "rend"]
INK, FAR, NIGHT, DEEP, MID, HIGH, EYES = (20, 13, 18), (16, 14, 26), (28, 28, 48), (44, 48, 76), (70, 80, 112), (116, 132, 158), (190, 255, 120)
WHITE, GREEN, FIRE, DIM = (246, 255, 226), (190, 255, 120), (104, 206, 112), (40, 112, 86)
WISP = {INK: (6, 14, 20), FAR: (8, 22, 28), NIGHT: (12, 36, 42), DEEP: (18, 56, 58), MID: FIRE, HIGH: GREEN, EYES: WHITE}
CLAY = {INK: (18, 11, 9), FAR: (30, 20, 16), NIGHT: (46, 31, 24), DEEP: (72, 50, 36), MID: (104, 76, 52), HIGH: (146, 114, 78), EYES: (255, 214, 92)}
BONE = {INK: (18, 11, 9), FAR: (24, 15, 12), NIGHT: (58, 46, 36), DEEP: (142, 126, 98), MID: (206, 194, 162), HIGH: (246, 239, 214), EYES: (255, 214, 92)}
TURF = [(58, 84, 40), (92, 126, 52), (142, 172, 74)]


class Panther:
    def __init__(self, path):
        self.w, self.h, self.px = read_png(path)
        self.on = {(x, y): self.at(x, y) for y in range(self.h) for x in range(self.w) if self.px[(y * self.w + x) * 4 + 3] >= CLEAR}
        self.top = min(y for _, y in self.on)
        self.middle = sum(x for x, _ in self.on) / len(self.on)

    def at(self, x, y):
        i = (y * self.w + x) * 4
        return tuple(self.px[i : i + 3])

    def wisp(self, f=0):
        """Grave-fire in every place the light caught it, and licking up off its back."""
        out = {p: near(WISP, c) for p, c in self.on.items()}
        back = {}
        for x, y in self.on:
            back[x] = min(y, back.get(x, y))
        for x, y in back.items():
            if abs(x - self.middle) < 4 and y < self.top + 30:
                continue
            tall = int(7 * noise(x // 2, f, 21) ** 2 + 2 * noise(x, f, 22))
            for k in range(1, tall + 1):
                if 0 <= y - k and (x, y - k) not in out:
                    out[x, y - k] = GREEN if k <= tall * 0.35 else FIRE if k <= tall * 0.7 else DIM
        return out

    def face(self):
        """The middle of its eyes, or of where they would be. Nothing in the frames where it is all light."""
        eyes = [p for p, c in self.on.items() if c == EYES]
        if len(eyes) > 60:
            return None
        if len(eyes) > 2:
            return sum(x for x, _ in eyes) / len(eyes), sum(y for _, y in eyes) / len(eyes)
        return self.middle, self.top + 47

    def clay(self, f=0):
        """Earth and turf all over it, and none left on its skull."""
        out, face, back = {}, self.face(), {}
        for (x, y), c in self.on.items():
            back[x] = min(y, back.get(x, y))
            far = (round(x - self.middle), y - self.top)
            skull = face and abs(x - face[0]) <= 8.5 and -9 <= y - face[1] <= 10 - abs(x - face[0]) * 0.5
            bare = skull or noise(far[0] // 3, far[1] // 4, 31) > 0.88
            clod = not bare and c in (DEEP, MID) and noise(far[0] // 2, far[1] // 2, 32) > 0.82
            out[x, y] = CLAY[NIGHT] if clod else near(BONE if bare else CLAY, c)
        if not face:
            return out
        for x, y in back.items():
            if abs(x - self.middle) < 3 or y > face[1] - 6:
                continue
            tall = int(5 * noise(x, 0, 41))
            for k in range(-2, tall):
                if y - k >= 0 and (k > 0 or noise(x, k, 42) > 0.3):
                    out[x, y - k] = TURF[min(2, max(0, k))]
        return out

    def write(self, path, colors):
        out = bytearray(self.px)
        for (x, y), c in colors.items():
            i = (y * self.w + x) * 4
            out[i : i + 4] = bytes((*c, 255)) if c else bytes(4)
        path.parent.mkdir(parents=True, exist_ok=True)
        write_png(path, self.w, self.h, bytes(out))


def near(tones, c):
    return tones[min(tones, key=lambda t: math.dist(t, c))]


LIGHT = [
    "....k....",
    "...kd....",
    "...kfk...",
    "..kfgk...",
    "..kfgfk..",
    ".kfggfk..",
    ".kfgwgfk.",
    "kfgwwgfk.",
    "kfgwwwgfk",
    "kfgwwwgfk",
    "kdfgwgfdk",
    ".kdfgfdk.",
    "..kkkkk..",
]


def light(path):
    """A grave-light, standing on the bottom edge of its picture."""
    tones, size = {"k": (8, 34, 32), "d": DIM, "f": FIRE, "g": GREEN, "w": WHITE}, 24
    out = bytearray(size * size * 4)
    for row, line in enumerate(LIGHT):
        for i, c in enumerate(line):
            if c != ".":
                at = ((size - len(LIGHT) + row) * size + i + 7) * 4
                out[at : at + 4] = bytes((*tones[c], 255))
    write_png(path, size, size, bytes(out))


def main():
    it = ART / "sepulcher"
    frames = lambda clip: [Panther(it / f"animations/{clip}/south/frame_{f:03}.png") for f in range(FRAMES)]
    stand = Panther(it / "rotations/south.png")
    clips = {clip: frames(clip) for clip in CLIPS}
    far = {p: math.dist(p, (stand.middle, stand.top + 46)) + 14 * noise(p[0] // 2, p[1] // 2, 2) for p in stand.wisp()}
    out = {p: d / max(far.values()) for p, d in far.items()}
    foot = max(y for _, y in stand.on)
    up = {p: (foot - p[1] + 18 * noise(p[0] // 2, 0, 3)) / (foot - stand.top + 18) for p in stand.wisp()}
    for name, before, order, edge in [("wisp", stand.on, out, WHITE), ("clay", stand.wisp(), up, (246, 239, 214))]:
        at = ART / f"sepulcher_{name}"
        look = Panther.wisp if name == "wisp" else Panther.clay
        stand.write(at / "rotations/south.png", look(stand))
        for clip, drawn in clips.items():
            for f, body in enumerate(drawn):
                body.write(at / f"animations/{clip}/south/frame_{f:03}.png", look(body, f))
        for f in range(FRAMES):
            gone = dict.fromkeys(before)
            step = spread(stand, before, gone | look(stand), order, (f + 1) / FRAMES * 1.08, edge)
            stand.write(at / f"animations/change/south/frame_{f:03}.png", step)
        for f, body in enumerate([stand, *clips["attack"]]):
            was, now = (body.on if name == "wisp" else body.wisp(f)), look(body, f)
            if name == "wisp":
                early = {p: now[p] if now[p] in (GREEN, WHITE) and math.dist(p, (body.middle, body.top + 44)) < 22 else c for p, c in was.items()}
            else:
                early = {p: now[p] if p in now and p[1] > body.top + 62 - 14 * noise(p[0] // 2, 0, 3) else c for p, c in was.items()}
            body.write(at / f"animations/showing/south/frame_{f:03}.png", early)
    light(ART / "sepulcher_wisp/light.png")


if __name__ == "__main__":
    main()

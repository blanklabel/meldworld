#!/usr/bin/env python3
"""The Briar Lord met again (DG-197): his own frames in iron and in bone.

    python3 client/scripts/make_briarlord_looks.py

Writes `bosses/briarlord_iron` and `bosses/briarlord_bone`, facing south as a boss does in a fight:
how he stands, his `attack`, the `change` into this look from the one before, and `showing`, the one
before with this look coming through (its first frame stands, the rest are the attack).
"""
import colorsys, math, pathlib
from pad_sprites import read_png, write_png

ART = pathlib.Path(__file__).resolve().parents[1] / "crates/meld-client/assets/bosses"
FRAMES = 8
CLEAR, INK = 128, (8, 7, 11)


def ramp(colors):
    return [tuple(int(c[i : i + 2], 16) for i in (0, 2, 4)) for c in colors.split()]


IRON = {
    "skin": ramp("2b3a4c 4f6a82 86a6ba bcd3de f4fbff"),
    "hair": ramp("151c26 2c3a4a 5b7488"),
    "coat": ramp("141a24 26323f 3f5263 6d8798 b4ccd6 f4fbff"),
    "legs": ramp("10151d 1f2933 384854 6b808c"),
    "cloth": ramp("2a333d 56656f 93a5ad d6e2e6 ffffff"),
    "trim": ramp("7a4a1c c8863a ffd27a fff3c8"),
    "ink": [(10, 14, 20)],
}
BONE = {
    "skin": ramp("4a4034 8d7f66 c9bc9c eee6cd fffbea"),
    "hair": ramp("08070b 121018 221d2b"),
    "coat": ramp("08070b 0f0d14 19161f 2a2433 433a50 6b5f7d"),
    "legs": ramp("08070b 100e15 1b1822 2c2736"),
    "cloth": ramp("3d352b 7d705a b8aa8b e2d8bc fbf5e0"),
    "trim": ramp("5a1016 a01822 e8323a ff8a70"),
    "ink": [INK],
}
BONES = {"k": INK, "d": (92, 80, 62), "m": (150, 136, 108), "b": (206, 194, 162), "w": (246, 239, 214), "r": (255, 74, 48)}
SKULL = """
......kkkkkkkkk......
....kkbbwwwwwbbkk....
...kbbwwwwwwwwbbmk...
..kbwwwwwwwwwwwbbmk..
.kbwwwwwwwwwwwwbbbmk.
.kbwwwwwwwwwwwwwbbmk.
kbwwwwwwwwwwwwwwbbbmk
kbwwwwkwwwwwwwwwbbbmk
kbwwwwwkwwwwwwwwbbbmk
kbbwwwwkwwwwwwwbbbbmk
kbbbwwwwwwwwwwwbbbmmk
kmbkkkkkbwbkkkkkbbmmk
kmkkkkkkkwkkkkkkkbmdk
kmkkkkkkkwkkkrrkkbmdk
kmkkkkkkkbkkkrrkkbmdk
kmkkkkkkbkbkkkkkkmmdk
.kmkkkkbkkkbkkkkbmdk.
.kmmbbbbkkkbbbbbmmdk.
..kmbbbbkbkbbbbmmdk..
..kkmbbbbbbbbbmmdkk..
...kwkwkwkwkwkwkdk...
...kwkwkwkwkwkwkdk...
...kkkkkkkkkkkkkkk...
...kbkbkbkbkbkbkdk...
...kmbbbbbbbbbmmdk...
....kmbbbbbbbmmdk....
.....kkmmmmmddkk.....
.......kkkkkkk.......
""".split()
RIB = ["kbwwbkkwkkbwwbk", "bmkkkbbmbbkkkmb", "kkkkkkkmkkkkkkk"]
# Where his hands are: how far from the middle, and how far down from the top of his head.
WIDE, RAISED, FOLDED = (33, 60, 8, 40), (14, 30, 11, 37), (0, 17, 27, 45)
HANDS = [WIDE] * 4 + [RAISED] + [FOLDED] * 3
# His head is drawn round this column in every frame, and only ever moves up and down.
MIDDLE = 121
HEAD = len(SKULL)


def region(r, g, b, below_the_belt):
    h, s, v = colorsys.rgb_to_hsv(r / 255, g / 255, b / 255)
    h *= 360
    if v < 0.13:
        return "ink", 0
    if 36 <= h <= 58 and s > 0.5 and v > 0.4:
        return "trim", (v - 0.4) / 0.6
    if (h >= 300 or h < 6) and s > 0.5:
        return "coat", (v - 0.13) / 0.75
    if 6 <= h < 36 and s > 0.32:
        return ("skin", (v - 0.3) / 0.65) if v > 0.42 else ("hair", (v - 0.13) / 0.3)
    if (180 <= h <= 260 and s > 0.25) or (below_the_belt and 80 <= h <= 330 and s < 0.5):
        return "legs", (v - 0.13) / 0.45
    return "cloth", (v - 0.13) / 0.8


def noise(x, y, layer=0):
    n = (x * 374761393 + y * 668265263 + layer * 982451653) & 0xFFFFFFFF
    n = ((n ^ (n >> 13)) * 1274126177) & 0xFFFFFFFF
    return ((n ^ (n >> 16)) & 0xFFFF) / 65535


class Body:
    def __init__(self, path, hands):
        self.folded = hands == FOLDED
        self.w, self.h, self.px = read_png(path)
        self.on = [(x, y) for y in range(self.h) for x in range(self.w) if self.px[(y * self.w + x) * 4 + 3] >= CLEAR]
        self.top = min(y for _, y in self.on)
        self.kind = {(x, y): region(*self.at(x, y), y > self.top + 62) for x, y in self.on}
        near, far, high, low = hands
        reached = lambda x, y: near <= abs(x - MIDDLE) <= far and high <= y - self.top <= low
        self.hands = [p for p in self.on if self.kind[p][0] == "skin" and reached(*p)]

    def at(self, x, y):
        i = (y * self.w + x) * 4
        return self.px[i : i + 3]

    def to_a_hand(self, x, y):
        return min((math.hypot(x - a, y - b) for a, b in self.hands), default=99.0)

    def painted(self, look):
        out = {}
        for p in self.on:
            kind, t = self.kind[p]
            tones = look[kind]
            out[p] = tones[max(0, min(len(tones) - 1, int(t * len(tones))))]
        if look is BONE:
            self.bones(out)
        return out

    def bones(self, out):
        if not self.folded:
            for row in range(24):
                for i, c in enumerate(RIB[row % 3]):
                    p = (MIDDLE - 7 + i, self.top + 30 + row)
                    if p in out:
                        out[p] = BONES[c]
        for row, line in enumerate(SKULL):
            for i, c in enumerate(line):
                p = (MIDDLE - 10 + i, self.top + row)
                if c != "." and p in out:
                    out[p] = BONES[c]
                elif c == "." and row < 12:
                    out[p] = None

    def write(self, path, colors):
        out = bytearray(self.px)
        for (x, y), c in colors.items():
            i = (y * self.w + x) * 4
            out[i : i + 4] = bytes((*c, 255)) if c else bytes(4)
        path.parent.mkdir(parents=True, exist_ok=True)
        write_png(path, self.w, self.h, bytes(out))


def cracked(x, y):
    """Where the iron splits: thin, crooked lines with nothing regular about them."""
    bent = lambda a, b, s: math.sin(a * 0.23 + 2.1 * math.sin(b * 0.17 + s)) + math.sin(a * 0.11 - b * 0.19 + s * 2)
    return abs(bent(x, y, 0.7)) < 0.07 or abs(bent(y, x, 3.1)) < 0.06


def spread(body, before, after, order, u, edge):
    """`before` giving way to `after`, `u` of the way through `order`."""
    out = {}
    for p in set(before) | set(after):
        d = order[p] if p in order else 1.0
        out[p] = after.get(p, before.get(p)) if d < u else before.get(p)
        if u - 0.06 < d < u and out[p] and u < 1.0:
            out[p] = edge
    return out


ROSE = """
......kkkkkk......
....kkllwwllkk....
...klwwkkkkwllk...
..klwkkllllkkwlk..
..kwkkllwwllkkwk..
..kwkllkkkklllkk..
..klkklkwwkklklk..
..kllkklkkllkllk..
...kllkkllkkllk...
...kkllkkkkllkk...
....kkllllllkk....
......kkkkkk......
.kkk....km........
kllmk...km..kkk...
kkllmk..km.kmllk..
..kkllk.kmkmlkk...
....kklkkmklk.....
.......kkmkk......
........km........
...k....km....k...
....kk..km..kk....
......kkkmkk......
"""


def rose(path):
    """An iron rose, standing on the bottom edge of its picture."""
    tone = {"k": INK, "m": (96, 124, 150), "l": (172, 202, 222), "w": (244, 252, 255)}
    lines, size = ROSE.split(), 24
    out = bytearray(size * size * 4)
    for row, line in enumerate(lines):
        for i, c in enumerate(line):
            if c != ".":
                at = ((size - len(lines) + row) * size + i + 3) * 4
                out[at : at + 4] = bytes((*tone[c], 255))
    write_png(path, size, size, bytes(out))


def main():
    his = ART / "briarlord"
    stand = Body(his / "rotations/south.png", WIDE)
    swings = [Body(his / f"animations/attack/south/frame_{f:03}.png", HANDS[f]) for f in range(FRAMES)]
    plain = {p: tuple(stand.at(*p)) for p in stand.on}
    chest = (MIDDLE, stand.top + 42)

    def ranked(key):
        far = {p: key(*p) for p in stand.on}
        most = max(far.values())
        return {p: d / most for p, d in far.items()}

    looks = {
        "iron": (IRON, plain, ranked(lambda x, y: stand.to_a_hand(x, y) + 5 * noise(x // 2, y // 2)), (255, 250, 226)),
        "bone": (BONE, stand.painted(IRON), ranked(lambda x, y: 0.45 * math.dist((x, y), chest) + 70 * noise(x // 5, y // 7, 4)), INK),
    }
    for name, (look, before, order, edge) in looks.items():
        at = ART / f"briarlord_{name}"
        after = stand.painted(look)
        stand.write(at / "rotations/south.png", after)
        for f in range(FRAMES):
            swings[f].write(at / f"animations/attack/south/frame_{f:03}.png", swings[f].painted(look))
            step = spread(stand, before, after, order, (f + 1) / FRAMES * 1.08, edge)
            stand.write(at / f"animations/change/south/frame_{f:03}.png", step)
        for f, body in enumerate([stand, *swings]):
            iron = body.painted(IRON)
            if name == "iron":
                early = {p: iron[p] for p in body.on if body.to_a_hand(*p) < 3 + 4 * noise(*p)}
            else:
                early = {p: INK if cracked(p[0], p[1] - body.top) else c for p, c in iron.items()}
            body.write(at / f"animations/showing/south/frame_{f:03}.png", early)
    rose(ART / "briarlord_iron/rose.png")


if __name__ == "__main__":
    main()

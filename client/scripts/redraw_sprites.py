#!/usr/bin/env python3
"""Correct sprite sets that PixelLab got wrong and that need no new drawing.

    python3 client/scripts/redraw_sprites.py [name...]

Five old bosses are brought to the look of the rest: a dark outline and a few flat tones. The
caged leader walks in her cage. Each is drawn from the set as it was at `FROM`, so this can be
run again.
"""
import colorsys, functools, io, math, pathlib, subprocess, sys, tarfile
from concurrent.futures import ProcessPoolExecutor
from drop_painted_shadows import clean
from pad_sprites import read_png, write_png

FROM = "a938eba0"
ROOT = pathlib.Path(__file__).resolve().parents[2]
ART = "client/crates/meld-client/assets"
INK = (20, 13, 18)


# Each says what a color becomes; None keeps it, even at the edge, for what is lit from inside.
def tones(ramp, light, darkest=0.0, lightest=1.0):
    k = (light - darkest) / (lightest - darkest)
    return ramp[max(0, min(len(ramp) - 1, int(k * len(ramp))))]


def leviathan(h, s, v):
    if 40 <= h <= 75 and v > 0.7:
        return (255, 214, 96) if s < 0.75 else (255, 160, 44)
    return tones([(26, 16, 24), (44, 28, 36), (66, 42, 48), (96, 58, 56), (150, 66, 44)], v * (0.45 + h / 60), 0.35, 1.0)


def gloamhound(h, s, v):
    if s > 0.5 and v > 0.4:
        return None
    return tones([(20, 15, 30), (34, 27, 50), (52, 43, 74), (78, 67, 106), (118, 104, 148)], v, 0.10, 0.58)


def sepulcher(h, s, v):
    if s > 0.45 and v > 0.45:
        return (190, 255, 120)
    return tones([(16, 14, 26), (28, 28, 48), (44, 48, 76), (70, 80, 112), (116, 132, 158)], v, 0.06, 0.36)


def ironmaw(h, s, v):
    if s > 0.30:
        return None
    return tones([(30, 26, 48), (58, 62, 90), (92, 106, 134), (134, 152, 174), (182, 200, 214)], v, 0.15, 1.0)


def rustfang(h, s, v):
    if s > 0.35:
        return None
    return tones([(30, 18, 24), (62, 34, 34), (104, 54, 40), (146, 84, 54), (166, 128, 104), (196, 184, 172)], v, 0.10, 0.92)


BOSSES = {"ashenleviathan": leviathan, "gloamhound": gloamhound, "sepulcher": sepulcher, "ironmaw": ironmaw, "rustfang": rustfang}


def regrain(path, tone):
    w, h, px = read_png(path)

    @functools.lru_cache(maxsize=None)
    def new(r, g, b):
        hue, s, v = colorsys.rgb_to_hsv(r / 255, g / 255, b / 255)
        return tone(hue * 360, s, v)

    solid = [px[i] >= 110 for i in range(3, len(px), 4)]
    out = bytearray(len(px))
    for y in range(h):
        for x in range(w):
            i = y * w + x
            if solid[i]:
                edge = x in (0, w - 1) or y in (0, h - 1) or not (solid[i - 1] and solid[i + 1] and solid[i - w] and solid[i + w])
                was = px[i * 4 : i * 4 + 3]
                now = new(*was)
                out[i * 4 : i * 4 + 4] = bytes((*(INK if edge and now else now or was), 255))
    write_png(path, w, h, bytes(out))


def bend(art, gone, lift, aside):
    """`art` without its `gone` rows, `lift` pixels off the ground, each row moved `aside(share up)`."""
    w, h, px = art
    out, y = bytearray(len(px)), h - lift
    for row in (r for r in reversed(range(h)) if r not in gone):
        y -= 1
        if y < 0:
            break
        d = aside(row)
        for x in range(max(0, -d), min(w, w - d)):
            i = (row * w + x) * 4
            if px[i + 3]:
                out[(y * w + x + d) * 4 : (y * w + x + d) * 4 + 4] = px[i : i + 4]
    return bytes(out)


def body(art):
    w, h, px = art
    rows = [y for y in range(h) if any(px[(y * w + x) * 4 + 3] > 127 for x in range(w))]
    return rows[0], rows[-1]


def cage(art, i):
    top, foot = body(art)
    a = i / 8 * math.tau
    lean = 5 * math.sin(a)
    return bend(art, set(), round(4 * abs(math.sin(a))), lambda r: round(lean * (foot - r) / (foot - top)))


WALKS = {"thorn_paramour_pack_leader": cage}


def redraw(name):
    kind = "bosses" if name in BOSSES else "creatures"
    old = subprocess.run(["git", "archive", FROM, f"{ART}/{kind}/{name}"], cwd=ROOT, capture_output=True, check=True)
    tarfile.open(fileobj=io.BytesIO(old.stdout)).extractall(ROOT, filter="data")
    home = ROOT / ART / kind / name
    if kind == "bosses":
        for f in home.rglob("*.png"):
            regrain(f, BOSSES[name])
        return name
    if name == "thorn_paramour_pack_leader":
        for f in [*home.glob("rotations/*.png"), *home.glob("animations/attack/*/*.png")]:
            clean(f, False)
    for f in home.glob("animations/walk/*/frame_*.png"):
        art = read_png(home / "rotations" / f"{f.parent.name}.png")
        write_png(f, art[0], art[1], WALKS[name](art, int(f.stem[-3:])))
    return name


if __name__ == "__main__":
    with ProcessPoolExecutor(6) as pool:
        for done in pool.map(redraw, sys.argv[1:] or [*BOSSES, *WALKS]):
            print(done)

#!/usr/bin/env python3
"""Fit one of the All-Father's PixelLab shapes to the game, and draw him pouring into it from his heap.

    python3 client/scripts/pour_allfather.py heap|giant|beast|heads <folder>

<folder> holds south.png, and idle/ and attack/ of eight frames each if it has them.
Do the heap first: the others rise out of it. Writes assets/bosses/allfather[_<shape>]/. Needs numpy
and pillow.
"""
import pathlib
import sys

import numpy as np
from PIL import Image, ImageOps

BOSSES = pathlib.Path(__file__).resolve().parent.parent / "crates/meld-client/assets/bosses"
FRAMES = 8
FOOT = 147 / 170  # how far down its canvas every shape stands
FACINGS = ("south", "south-east", "east", "north-east", "north", "north-west", "west", "south-west")


def fitted(im, foot, side):
    """`im` with its feet where the heap's are. Padded, never scaled."""
    out = Image.new("RGBA", (side, side))
    out.paste(im, ((side - im.width) // 2, round(side * FOOT) - foot))
    return out


def squashed(im, wide, tall, wave):
    """`im` pushed down onto its feet, its sides running."""
    a = np.asarray(im)
    n, foot = len(a), round(len(a) * FOOT)
    y, x = np.mgrid[0:n, 0:n]
    lean = wave * np.sin(y / n * 26 + wave * 3) * (foot - y) / n
    sy = np.round(foot - (foot - y) / max(tall, 0.02)).astype(int)
    sx = np.round((x - n / 2 - lean * n * 0.05) / wide + n / 2).astype(int)
    ok = (sx >= 0) & (sx < n) & (sy >= 0) & (sy < n)
    out = np.zeros_like(a)
    out[ok] = a[sy[ok], sx[ok]]
    out[..., 3] = np.where(out[..., 3] > 127, 255, 0)
    return Image.fromarray(out)


def pour(heap, shape):
    for k in range(FRAMES):
        u = k / (FRAMES - 1)
        rise = 1 - (1 - max(0.0, (u - 0.2) / 0.8)) ** 2
        out = squashed(heap, 1 + 0.12 * u, max(0.0, 1 - 1.05 * u), 2 * u) if u < 0.95 else Image.new("RGBA", heap.size)
        if rise > 0:
            up = 0.12 + 0.88 * rise + 0.06 * np.sin(np.pi * rise)
            out.alpha_composite(squashed(shape, 1 + 0.55 * (1 - rise), up, 3 * (1 - rise)))
        yield out


def main():
    name, src = sys.argv[1], pathlib.Path(sys.argv[2])
    south = Image.open(src / "south.png").convert("RGBA")
    foot = south.getbbox()[3]
    side = max(round(foot / FOOT), south.width)
    to = BOSSES / ("allfather" if name == "heap" else f"allfather_{name}")
    clips = {}
    for clip in ("idle",) if name == "heap" else ("idle", "attack"):
        frames = [Image.open(p).convert("RGBA") for p in sorted((src / clip).glob("*.png"))][-FRAMES:] or [south] * FRAMES
        assert len(frames) == FRAMES, f"{clip} has {len(frames)} frames"
        clips[clip] = [fitted(f, foot, side) for f in frames]
    south = fitted(south, foot, side)
    still = {"south": south}
    if name == "heap":
        # A mountain has no back: from behind it is itself, turned over.
        still = {f: south if k < 4 else ImageOps.mirror(south) for k, f in enumerate(FACINGS)}
    else:
        heap = Image.open(BOSSES / "allfather/rotations/south.png").convert("RGBA").resize((side, side), Image.NEAREST)
        clips["change"] = list(pour(heap, south))
    (to / "rotations").mkdir(parents=True, exist_ok=True)
    for facing, im in still.items():
        im.save(to / f"rotations/{facing}.png", optimize=True)
    for clip, frames in clips.items():
        at = to / f"animations/{clip}/south"
        at.mkdir(parents=True, exist_ok=True)
        for k, f in enumerate(frames):
            f.save(at / f"frame_{k:03}.png", optimize=True)
    print(name, south.size, south.getbbox(), sum(p.stat().st_size for p in to.rglob("*.png")) // 1024, "KB")


if __name__ == "__main__":
    main()

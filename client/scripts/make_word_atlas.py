#!/usr/bin/env python3
"""Bake the boss words' letter atlas from the game's own font.

`boss_words.rs` draws every letter as a quad of one mesh, and one shader paints them all as
stone, plate, scale or flame. That wants a DISTANCE FIELD rather than a picture of a letter: the
same texel then gives a crisp edge at any size, a halo, a crack, a flame that hugs the stroke,
and a bolder weight than the bundled Regular face has.

Needs only numpy: the outlines are read straight out of the TrueType file and the distance to
them is exact.

Regenerate:  python3 client/scripts/make_word_atlas.py
Writes assets/fx/words/glyphs.png and src/boss_glyphs.rs (the letters' widths).
"""
import os
import struct
import zlib

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
CRATE = os.path.join(os.path.dirname(HERE), "crates/meld-client")
FONT = os.path.join(CRATE, "assets/fonts/JetBrainsMonoNerdFont-Regular.ttf")
OUT = os.path.join(CRATE, "assets/fx/words/glyphs.png")
RUST = os.path.join(CRATE, "src/boss_glyphs.rs")

FIRST, LAST = 32, 126
# The clef. Named, never a codepoint: see `icons.rs`.
CLEF = "music_clef_treble"
COLS = 12
CELL_W, CELL_H = 80, 112
CAP = 60.0  # cap height in texels
BASELINE = 82  # texels down from the top of a cell
SPREAD = 14.0  # texels of distance either side of the edge


class Font:
    def __init__(self, path):
        self.b = open(path, "rb").read()
        n = struct.unpack(">H", self.b[4:6])[0]
        self.t = {}
        for i in range(n):
            tag, _, off, length = struct.unpack(">4sIII", self.b[12 + 16 * i : 28 + 16 * i])
            self.t[tag.decode()] = (off, length)
        head = self.t["head"][0]
        self.upm = struct.unpack(">H", self.b[head + 18 : head + 20])[0]
        long_loca = struct.unpack(">h", self.b[head + 50 : head + 52])[0]
        count = struct.unpack(">H", self.b[self.t["maxp"][0] + 4 : self.t["maxp"][0] + 6])[0]
        loca = self.t["loca"][0]
        if long_loca:
            self.loca = struct.unpack(f">{count + 1}I", self.b[loca : loca + 4 * (count + 1)])
        else:
            half = struct.unpack(f">{count + 1}H", self.b[loca : loca + 2 * (count + 1)])
            self.loca = [2 * v for v in half]
        self.count = count

    def cmap(self):
        base = self.t["cmap"][0]
        out = {}
        for i in range(struct.unpack(">H", self.b[base + 2 : base + 4])[0]):
            _, _, off = struct.unpack(">HHI", self.b[base + 4 + 8 * i : base + 12 + 8 * i])
            p = base + off
            if struct.unpack(">H", self.b[p : p + 2])[0] != 4:
                continue
            segs = struct.unpack(">H", self.b[p + 6 : p + 8])[0] // 2
            read = lambda at, f: struct.unpack(f">{segs}{f}", self.b[at : at + 2 * segs])
            ends, starts = read(p + 14, "H"), read(p + 16 + 2 * segs, "H")
            deltas, ranges = read(p + 16 + 4 * segs, "h"), read(p + 16 + 6 * segs, "H")
            for s in range(segs):
                for c in range(starts[s], min(ends[s], 0xFFFE) + 1):
                    if ranges[s] == 0:
                        g = (c + deltas[s]) & 0xFFFF
                    else:
                        at = p + 16 + 6 * segs + 2 * s + ranges[s] + 2 * (c - starts[s])
                        g = struct.unpack(">H", self.b[at : at + 2])[0]
                        g = (g + deltas[s]) & 0xFFFF if g else 0
                    if g:
                        out.setdefault(c, g)
        return out

    def named(self, name):
        p = self.t["post"][0]
        n = struct.unpack(">H", self.b[p + 32 : p + 34])[0]
        idx = struct.unpack(f">{n}H", self.b[p + 34 : p + 34 + 2 * n])
        at, end, names = p + 34 + 2 * n, p + self.t["post"][1], []
        while at < end:
            length = self.b[at]
            names.append(self.b[at + 1 : at + 1 + length].decode("latin1"))
            at += 1 + length
        for g, i in enumerate(idx):
            if i >= 258 and names[i - 258].split("-")[-1] == name:
                return g
        raise SystemExit(f"no glyph named {name}")

    def contours(self, g):
        """Every contour of a glyph as a closed polyline in font units."""
        at, end = self.t["glyf"][0] + self.loca[g], self.t["glyf"][0] + self.loca[g + 1]
        if at == end:
            return []
        n = struct.unpack(">h", self.b[at : at + 2])[0]
        p = at + 10
        if n < 0:
            return self.composite(p)
        ends = struct.unpack(f">{n}H", self.b[p : p + 2 * n])
        p += 2 * n
        p += 2 + struct.unpack(">H", self.b[p : p + 2])[0]
        total, flags = ends[-1] + 1, []
        while len(flags) < total:
            f = self.b[p]
            p += 1
            flags.append(f)
            if f & 8:
                flags += [f] * self.b[p]
                p += 1
        axes = []
        for short, same in ((2, 16), (4, 32)):
            v, vals = 0, []
            for f in flags:
                if f & short:
                    v += self.b[p] if f & same else -self.b[p]
                    p += 1
                elif not f & same:
                    v += struct.unpack(">h", self.b[p : p + 2])[0]
                    p += 2
                vals.append(v)
            axes.append(vals)
        out, start = [], 0
        for e in ends:
            pts = [(axes[0][i], axes[1][i], flags[i] & 1) for i in range(start, e + 1)]
            start = e + 1
            out.append(self.flatten(pts))
        return out

    def composite(self, p):
        out = []
        while True:
            flags, g = struct.unpack(">HH", self.b[p : p + 4])
            p += 4
            fmt, size = (">hh", 4) if flags & 1 else (">bb", 2)
            dx, dy = struct.unpack(fmt, self.b[p : p + size])
            p += size
            m = [1.0, 0.0, 0.0, 1.0]
            n = 1 if flags & 8 else 2 if flags & 0x40 else 4 if flags & 0x80 else 0
            v = [x / 16384 for x in struct.unpack(f">{n}h", self.b[p : p + 2 * n])]
            p += 2 * n
            if n == 1:
                m = [v[0], 0, 0, v[0]]
            elif n == 2:
                m = [v[0], 0, 0, v[1]]
            elif n == 4:
                m = v
            for c in self.contours(g):
                x, y = c[:, 0], c[:, 1]
                out.append(np.stack([x * m[0] + y * m[2] + dx, x * m[1] + y * m[3] + dy], 1))
            if not flags & 0x20:
                return out

    @staticmethod
    def flatten(pts):
        full = []
        for i, (x, y, on) in enumerate(pts):
            px, py, pon = pts[i - 1]
            if not on and not pon:
                full.append(((x + px) / 2, (y + py) / 2, 1))
            full.append((x, y, on))
        first = next(i for i, q in enumerate(full) if q[2])
        full = full[first:] + full[:first] + [full[first]]
        out, i = [full[0][:2]], 1
        while i < len(full):
            if full[i][2]:
                out.append(full[i][:2])
                i += 1
                continue
            a, c, b = np.array(out[-1]), np.array(full[i][:2]), np.array(full[i + 1][:2])
            for t in np.linspace(0, 1, 9)[1:]:
                out.append(tuple((1 - t) ** 2 * a + 2 * t * (1 - t) * c + t * t * b))
            i += 2
        return np.array(out, float)


def field(contours, w, h):
    """Signed distance in texels, positive inside, by the nonzero winding rule."""
    ys, xs = np.mgrid[0:h, 0:w] + 0.5
    best, wind = np.full((h, w), 1e9), np.zeros((h, w), int)
    for c in contours:
        for (x0, y0), (x1, y1) in zip(c[:-1], c[1:]):
            dx, dy = x1 - x0, y1 - y0
            t = np.clip(((xs - x0) * dx + (ys - y0) * dy) / max(dx * dx + dy * dy, 1e-9), 0, 1)
            best = np.minimum(best, np.hypot(xs - x0 - t * dx, ys - y0 - t * dy))
            side = dx * (ys - y0) - dy * (xs - x0)
            wind += ((y0 <= ys) & (y1 > ys) & (side > 0)).astype(int)
            wind -= ((y0 > ys) & (y1 <= ys) & (side < 0)).astype(int)
    return np.where(wind != 0, best, -best)


def png_gray(path, a):
    h, w = a.shape
    raw = b"".join(b"\0" + a[y].tobytes() for y in range(h))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 0, 0, 0, 0)))
        f.write(chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def main():
    font = Font(FONT)
    cmap = font.cmap()
    glyphs = [cmap.get(c, 0) for c in range(FIRST, LAST + 1)] + [font.named(CLEF)]
    rows = -(-len(glyphs) // COLS)
    sheet = np.zeros((rows * CELL_H, COLS * CELL_W), np.uint8)
    cap = max(p[:, 1].max() for p in font.contours(cmap[ord("H")]))
    ink = []
    for i, g in enumerate(glyphs):
        cs, scale = font.contours(g), CAP / cap
        if not cs:
            ink.append((0.0, 0.0))
            continue
        lo = min(c[:, 0].min() for c in cs)
        hi = max(c[:, 0].max() for c in cs)
        if i == len(glyphs) - 1:
            bottom, top = min(c[:, 1].min() for c in cs), max(c[:, 1].max() for c in cs)
            scale = (CELL_H - 2 * SPREAD) / (top - bottom)
            cs = [c - [0, bottom] - [0, (CELL_H - BASELINE - SPREAD) / scale] for c in cs]
        # Centred on its own ink: letters are spaced by width, not the monospace grid.
        mid = (lo + hi) / 2
        cs = [np.stack([(c[:, 0] - mid) * scale + CELL_W / 2, BASELINE - c[:, 1] * scale], 1) for c in cs]
        d = field(cs, CELL_W, CELL_H)
        r, c = divmod(i, COLS)
        texels = np.clip(0.5 + d / (2 * SPREAD), 0, 1) * 255
        sheet[r * CELL_H : (r + 1) * CELL_H, c * CELL_W : (c + 1) * CELL_W] = texels.round()
        ink.append(((hi - lo) * scale / CAP,))
    png_gray(OUT, sheet)
    with open(RUST, "w") as f:
        f.write("//! GENERATED by `client/scripts/make_word_atlas.py`; run it rather than editing this.\n\n")
        f.write(f"pub(crate) const FIRST: u32 = {FIRST};\n")
        f.write(f"pub(crate) const COLS: usize = {COLS};\npub(crate) const ROWS: usize = {rows};\n")
        f.write("/// The clef's cell, after the last letter.\n")
        f.write(f"pub(crate) const CLEF: usize = {len(glyphs) - 1};\n")
        f.write("/// A cell's size, and how far below its middle the baseline sits, in cap heights.\n")
        f.write(f"pub(crate) const CELL: (f32, f32) = ({CELL_W / CAP:.4}, {CELL_H / CAP:.4});\n")
        f.write(f"pub(crate) const BASELINE: f32 = {(BASELINE - CELL_H / 2) / CAP:.4};\n")
        f.write("/// Each letter's ink width in cap heights, from [`FIRST`].\n")
        f.write(f"pub(crate) const INK: [f32; {len(ink)}] = [\n")
        for k in range(0, len(ink), 10):
            f.write("    " + ", ".join(f"{v[0]:.3f}" for v in ink[k : k + 10]) + ",\n")
        f.write("];\n")
    print(f"{OUT}: {sheet.shape[1]}x{sheet.shape[0]}, {os.path.getsize(OUT) // 1024} KB")


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""The Ashen Leviathan (DG-198): a worm of fire under black crust, longer than the room it comes up in.

    python3 client/scripts/make_worm.py [out folder]

It is modelled as a tube of rings along a curve and drawn at the sprites' own grain. Writes
`bosses/ashenleviathan` (its rings shut), `ashenleviathan_risen` (up out of a floor it has melted) and
`ashenleviathan_drawing` (its fire climbing to its mouth), each with its clips. Under `maps/` is a
map of each picture, from which `worm.rs` lights and breaks its rings: red is the ring from
the tail up, green what the pixel is (`SEAM`, `PATCH`, a `SPLIT` in a patch, `THROAT`, or skin), and blue its own shade.
"""
import math, sys
from pathlib import Path
import numpy as np
from pad_sprites import write_png

ART = Path(__file__).resolve().parent.parent / "crates/meld-client/assets/bosses"
W, H, FLOOR = 180, 180, 154
RINGS = 11
CRUST = np.array([(7, 5, 8), (19, 14, 17), (34, 26, 28), (52, 40, 40), (74, 58, 54), (102, 82, 74), (138, 116, 102)])
FIRE = np.array([(54, 12, 12), (112, 24, 14), (182, 50, 16), (236, 104, 26), (255, 172, 56), (255, 228, 132), (255, 252, 220)])
FLESH = np.array([(30, 6, 10), (66, 14, 16), (112, 28, 22), (160, 52, 30)])
TOOTH = np.array([(70, 52, 48), (150, 126, 104), (214, 196, 164), (250, 242, 220)])
TURNS = {"south": 0, "south-east": 45, "east": 90, "north-east": 135, "north": 180, "north-west": 225, "west": 270, "south-west": 315}


SEAM, PATCH, SPLIT, THROAT, LOOSE = 250, 160, 200, 90, 30


def noise(x, y, layer=0):
    n = (np.asarray(x).astype(np.int64) * 374761393 + np.asarray(y).astype(np.int64) * 668265263 + layer * 982451653) & 0xFFFFFFFF
    n = ((n ^ (n >> 13)) * 1274126177) & 0xFFFFFFFF
    return ((n ^ (n >> 16)) & 0xFFFF) / 65535


def lumps(x, y, layer=0):
    """Smooth noise, about one lump a unit."""
    i, j = np.floor(x), np.floor(y)
    f, g = x - i, y - j
    f, g = f * f * (3 - 2 * f), g * g * (3 - 2 * g)
    a = noise(i, j, layer) * (1 - f) + noise(i + 1, j, layer) * f
    b = noise(i, j + 1, layer) * (1 - f) + noise(i + 1, j + 1, layer) * f
    return a * (1 - g) + b * g


class Pose:
    """How it holds itself: where its mouth is, how wide that is, and how much of it is lit."""

    def __init__(self, reach=34.0, high=92.0, sway=0.0, gape=0.55, lit=0.2, bow=1.0, sunk=0.0, spit=0.0, hot=0.0, drip=0.0):
        self.__dict__.update({k: v for k, v in locals().items() if k != "self"})


def curve(p, u):
    """Up out of the floor behind, over, and down to the viewer. x across, y up, z toward."""
    a, b = np.array([30.0 * p.bow, -16, -40.0]), np.array([44 * p.bow - p.sway, p.high * 1.05, -58.0])
    c, d = np.array([p.sway - 18 * p.bow, p.high * 1.16, -34.0]), np.array([p.sway - 12 * p.bow, p.high * 0.72, p.reach])
    u = u[:, None]
    out = (1 - u) ** 3 * a + 3 * u * (1 - u) ** 2 * b + 3 * u * u * (1 - u) * c + u ** 3 * d
    return out - np.array([0.0, p.sunk, 0.0])


def ramp(tones, t):
    return tones[np.clip((t * len(tones)).astype(int), 0, len(tones) - 1)]


class Canvas:
    def __init__(self, turn):
        self.color, self.deep, self.map = np.zeros((H, W, 3), int), np.full((H, W), -1e9), np.zeros((H, W, 3), int)
        self.on = np.zeros((H, W), bool)
        self.turn, self.pitch = math.radians(turn), math.radians(24)

    def see(self, p):
        x, y, z = p[..., 0], p[..., 1], p[..., 2]
        z = z + 34
        x, z = x * math.cos(self.turn) + z * math.sin(self.turn), z * math.cos(self.turn) - x * math.sin(self.turn) - 34
        up = y * math.cos(self.pitch) - z * math.sin(self.pitch)
        return x, up, z * math.cos(self.pitch) + y * math.sin(self.pitch)

    def put(self, p, colors, marks=None, floor=True):
        marks = np.zeros(colors.shape, int) if marks is None else marks
        x, up, near = self.see(p)
        keep = (p[..., 1] > -1) if floor else np.ones(x.shape, bool)
        i, j, near, colors, marks = np.round(W / 2 + x)[keep].astype(int), np.round(FLOOR - up)[keep].astype(int), near[keep], colors[keep], marks[keep]
        ok = (i >= 0) & (i < W) & (j >= 0) & (j < H)
        i, j, near, colors, marks = i[ok], j[ok], near[ok], colors[ok], marks[ok]
        order = np.argsort(near)
        i, j, near, colors, marks = i[order], j[order], near[order], colors[order], marks[order]
        front = near > self.deep[j, i]
        i, j, near, colors, marks = i[front], j[front], near[front], colors[front], marks[front]
        self.deep[j, i], self.color[j, i], self.map[j, i], self.on[j, i] = near, colors, marks, True

    def outlined(self):
        """A dark line round it, and wherever one part of it stands well in front of another."""
        out, marks = self.color.copy(), self.map.copy()
        for axis, step in [(0, 1), (0, -1), (1, 1), (1, -1)]:
            beside, there = np.roll(self.deep, step, axis), np.roll(self.on, step, axis)
            loose = self.map[..., 1] == LOOSE
            edge = self.on & ~loose & (~there | (beside > self.deep + 9) & ~np.roll(loose, step, axis))
            out[edge], marks[edge] = CRUST[0], 0
        return out, marks

    def save(self, folder, path):
        for at, what in zip([folder / path, folder / "maps" / path], self.outlined()):
            at.parent.mkdir(parents=True, exist_ok=True)
            px = np.zeros((H, W, 4), np.uint8)
            px[..., :3], px[..., 3] = what, self.on * 255
            write_png(at, W, H, px.tobytes())


def draw(p, turn=0, floor="crack"):
    c = Canvas(turn)
    coil(c, p)
    light = np.array([-0.45, 0.80, 0.40])
    u, a = np.meshgrid(np.linspace(0, 1, 620), np.linspace(0, math.tau, 520, endpoint=False), indexing="ij")
    line = np.linspace(0, 1, 620)
    mid = curve(p, line)
    way = np.gradient(mid, axis=0)
    way /= np.linalg.norm(way, axis=1)[:, None]
    side = np.cross(way, np.array([0.0, 0.25, 1.0]))
    side /= np.linalg.norm(side, axis=1)[:, None]
    over = np.cross(side, way)
    along = line * RINGS
    within = along % 1
    wide = 21 + 4 * np.sin(line * math.pi) - 5 * np.clip((line - 0.86) / 0.14, 0, 1) ** 2 * (1 - p.gape)
    wide = wide * (0.90 + 0.15 * within ** 0.7)
    normal = np.cos(a)[..., None] * side[:, None] + np.sin(a)[..., None] * over[:, None]
    skin = mid[:, None] + normal * wide[:, None, None]
    lean = np.clip((normal * light).sum(-1), -1, 1) * 0.5 + 0.5
    ring, seam = np.floor(along)[:, None], within[:, None]
    glow = np.full(u.shape, p.lit)
    warp = lumps(u * 46, a * 5.5, 3) * 0.10
    crack = np.abs(lumps(u * 30 + 9, a * 4.4, 5) - 0.5)
    split = crack < 0.052
    gap = seam + warp < 0.20
    opened = (np.abs(a - math.pi / 2 - 0.1) < 1.15 + 0.3 * lumps(u * 60, a * 3, 8)) & (seam > 0.2)
    crusted = ramp(CRUST, lean ** 1.25 * 0.86 + 0.20 * (seam - 0.5) + 0.22 * (lumps(u * 60, a * 9, 7) - 0.5))
    shade = 0.10 * lumps(u * 50, a * 7, 9) - (seam * 0.5 * gap)
    burns = gap | (split & (seam < 0.9))
    colors = np.where(burns[..., None], ramp(FIRE, np.clip(glow * 0.72 + shade + 0.1, 0, 0.999)), crusted)
    molten = 0.42 * lumps(u * 44, a * 6, 10) + 0.12 * lean
    what = np.where(opened, np.where(burns, SPLIT, PATCH), np.where(burns, SEAM, 0))
    own = np.where(opened, molten, np.where(burns, shade + 0.15, lean))
    c.put(skin, colors, np.stack([np.broadcast_to(ring + 1, u.shape), what, np.clip(own * 255, 0, 255)], -1).astype(int))
    for k in range(1, RINGS):
        i = int((k + 0.55) / RINGS * 619)
        for off in (-0.62, 0.0, 0.62):
            root = mid[i] + (over[i] * -math.cos(off) + side[i] * math.sin(off)) * wide[i] * 0.94
            out = over[i] * -math.cos(off) + side[i] * math.sin(off) - way[i] * 0.7
            s, t = np.meshgrid(np.linspace(0, 1, 40), np.linspace(-1, 1, 17), indexing="ij")
            spine = root + out * (s * (9 if off else 13))[..., None] + way[i] * (t * (1 - s) * 3.2)[..., None]
            c.put(spine, ramp(CRUST, 0.75 - 0.45 * s + 0.15 * (t < 0)))
    lip, r = 15 + 8 * p.gape, np.linspace(0, 1, 90)
    m, a = np.meshgrid(r, np.linspace(0, math.tau, 420, endpoint=False), indexing="ij")
    face = np.cos(a)[..., None] * side[-1] + np.sin(a)[..., None] * over[-1]
    hollow = mid[-1] + way[-1] * (2 - 13 * (1 - m ** 2) * p.gape)[..., None] + face * (m * lip)[..., None]
    heat = np.clip(0.95 * (1.15 - m * 1.25) + p.hot + 0.10 * lumps(m * 9, a * 5, 11), 0, 0.999)
    throat = np.where((heat > 0.30)[..., None], ramp(FIRE, heat), ramp(FLESH, np.clip(m * 0.9 + 0.12 * np.sin(m * 40), 0, 0.999)))
    rim = m > 0.90
    throat = np.where(rim[..., None], ramp(CRUST, np.clip(0.35 + 0.5 * face[..., 1] + 0.1, 0, 0.999)), throat)
    inside = np.where(rim, 0, THROAT)
    c.put(hollow, throat, np.stack([np.full(m.shape, RINGS), inside, np.clip(heat * 255, 0, 255)], -1).astype(int))
    for row, (many, long, at, off) in enumerate([(13, 11 + 4 * p.gape, 0.98, 0.0), (11, 8 + 2 * p.gape, 0.72, 0.5), (8, 5, 0.46, 0.2)]):
        for k in range(many):
            b = (k + off) / many * math.tau
            out = math.cos(b) * side[-1] + math.sin(b) * over[-1]
            across = -math.sin(b) * side[-1] + math.cos(b) * over[-1]
            root = mid[-1] + way[-1] * (3 - 13 * (1 - at ** 2) * p.gape) + out * lip * at
            s, t = np.meshgrid(np.linspace(0, 1, 44), np.linspace(-1, 1, 21), indexing="ij")
            tip = (way[-1] * 0.55 - out * (0.50 + 0.35 * (1 - p.gape))) * long
            fang = root + tip * s[..., None] + across * (t * (1 - s ** 1.4) * (3.0 - 0.6 * row))[..., None] + way[-1] * 1.5
            c.put(fang, ramp(TOOTH, np.clip(0.42 + 0.5 * s - 0.28 * (t > 0.2) + 0.15 * out[1] - 0.12 * row, 0, 0.999)))
    ground(c, p, floor)
    if p.spit > 0:
        spat(c, p, mid[-1], way[-1])
    return c


def coil(c, p):
    """More of it, going back under the floor behind."""
    u, a = np.meshgrid(np.linspace(0.02, 0.98, 300), np.linspace(0, math.pi, 260), indexing="ij")
    line = u[:, 0]
    mid = np.stack([26 * p.bow - 78 * p.bow * line, 34 * np.sin(line * math.pi) - 6 - p.sunk, -46 - 8 * np.sin(line * math.pi)], -1)
    way = np.gradient(mid, axis=0)
    way /= np.linalg.norm(way, axis=1)[:, None]
    side = np.array([0.0, 0.0, 1.0])
    over = np.cross(side, way) * np.sign(-p.bow)
    within = (line * 6) % 1
    wide = (13 + 3 * np.sin(line * math.pi)) * (0.90 + 0.16 * within ** 0.7)
    normal = np.cos(a)[..., None] * side + np.sin(a)[..., None] * over[:, None]
    lean = np.clip((normal * np.array([-0.45, 0.80, 0.40])).sum(-1), -1, 1) * 0.5 + 0.5
    seam = within[:, None]
    gap = seam + lumps(u * 30, a * 5.5, 13) * 0.10 < 0.22
    split = np.abs(lumps(u * 22, a * 4.4, 15) - 0.5) < 0.04
    hot = ramp(FIRE, np.clip(0.10 + p.lit * 0.45 + 0.12 * lumps(u * 30, a * 6, 14), 0, 0.999))
    colors = np.where((gap | split)[..., None], hot, ramp(CRUST, lean ** 1.25 * 0.72 + 0.16 * (lumps(u * 40, a * 8, 16) - 0.5)))
    c.put(mid[:, None] + normal * wide[:, None, None], colors)


def ground(c, p, kind):
    """What it came up through."""
    far, mid = (58, 0) if kind == "melt" else (50, 0)
    n = 60000
    g = np.arange(n)
    a, r = g * 2.399963, np.sqrt((g + 0.5) / n)
    x, z = mid + np.cos(a) * r * far, np.sin(a) * r * far * 0.60 - 42
    edge = far * (0.74 + 0.26 * lumps(a % math.tau * 2.4, a * 0, 20)) / far
    keep = r < edge
    rim = (edge - r)[keep]
    heat = 0.30 + p.lit * 0.25 + (0.32 if kind == "melt" else 0.0) + 0.35 * lumps(x[keep] / 6, z[keep] / 6, 21) - 0.5 * (rim < 0.10)
    slab = lumps(x[keep] / 9 + 4, z[keep] / 7, 22) > (0.62 if kind == "melt" else 0.42)
    colors = np.where((slab | (rim < 0.07))[..., None], ramp(CRUST, 0.24 + 0.34 * noise(x[keep] // 3, z[keep] // 3, 23) * (rim > 0.05)), ramp(FIRE, np.clip(heat, 0, 0.99)))
    c.put(np.stack([x[keep], np.full(keep.sum(), -0.5), z[keep]], -1), colors)
    for k in range(15):
        b = (k + 0.4 * noise(k, 1, 24)) / 15 * math.tau
        root = np.array([mid + math.cos(b) * far * 0.88, 0.0, math.sin(b) * far * 0.56 - 42])
        tall, wide = 8 + 9 * noise(k, 2, 25), 5 + 5 * noise(k, 3, 26)
        s, t = np.meshgrid(np.linspace(0, 1, 50), np.linspace(-1, 1, 50), indexing="ij")
        out, across = np.array([math.cos(b) * 0.55, 1.0, math.sin(b) * 0.45]), np.array([-math.sin(b), 0.12, math.cos(b)])
        slab = root + out * (s * tall * (1 - 0.35 * np.abs(t + 0.3)))[..., None] + across * (t * wide * (1 - 0.35 * s))[..., None]
        c.put(slab, np.where((s < 0.12)[..., None], FIRE[2], ramp(CRUST, 0.30 + 0.32 * s + 0.16 * (t < -0.1) + 0.12 * noise(s * 9 // 1, t * 5 // 1, 27))))


def spat(c, p, at, way):
    n = 1700
    g = np.arange(n)
    far, a = noise(g, 1, 30) ** 0.7 * 62 * p.spit, noise(g, 2, 31) * math.tau
    wide = (5 + far * 0.42) * np.sqrt(noise(g // 3, 3, 32))
    fall = far ** 2 * 0.006
    x = at + way * far[:, None] + np.stack([np.cos(a) * wide, np.sin(a) * wide * 0.8 - fall, np.zeros(n)], -1)
    marks = np.zeros(x.shape, int)
    marks[:, 1] = LOOSE
    c.put(x, ramp(FIRE, np.clip(1.10 - far / 90 - 0.30 * noise(g // 3, 4, 33), 0.42, 0.999)), marks)


LOOKS = {
    "": dict(lit=0.12, gape=0.60),
    "risen": dict(lit=0.30, gape=0.75, high=99.0),
    "drawing": dict(lit=0.35, gape=1.0, high=106.0, reach=30.0),
}
FULL = dict(reach=34.0, high=92.0, sway=0.0, gape=0.55, lit=0.2)
# As it strikes: how far forward, how high, and how wide its mouth goes.
STRIKE = [(0, 0, 0), (-12, 8, 0.1), (-22, 14, 0.25), (-24, 15, 0.4), (16, -30, 0.4), (26, -44, 0.1), (16, -24, -0.2), (6, -6, 0)]


def held(look, **more):
    """That look standing still, with some of it added to."""
    base = {**FULL, **LOOKS[look]}
    for k, v in more.items():
        base[k] = base.get(k, 0.0) + v
    base["gape"] = min(1.0, max(0.05, base["gape"]))
    return Pose(**base)


def strike(look):
    return [held(look, reach=a, high=b, gape=c) for a, b, c in STRIKE]


def charge(look):
    rise, spit, hot = [0, 3, 6, 9, 4, 0, 0, 0], [0, 0, 0, 0, 0.55, 1.0, 0.7, 0.2], [0, 0.05, 0.1, 0.2, 0.4, 0.4, 0.3, 0.1]
    return [held(look, high=rise[f], spit=spit[f], hot=hot[f], gape=-0.35 if f < 4 else 0.4) for f in range(8)]


def change(look):
    """Down through the floor and up out of a molten one, or rearing back to breathe in."""
    if look == "risen":
        down = [("", "crack", 6), ("", "crack", 34), ("", "crack", 84), ("", "melt", 150), ("risen", "melt", 130), ("risen", "melt", 62), ("risen", "melt", -8), ("risen", "melt", 0)]
        return [(held(l, sunk=n, gape=-0.4 if f < 4 else 0.3), g) for f, (l, g, n) in enumerate(down)]
    return [(held("risen" if f < 4 else look, high=[0, -8, -14, -8, 6, 16, 10, 0][f], lit=[0, 0.1, 0.2, 0.4, 0.6, 0.6, 0.3, 0][f], gape=[0, -0.2, -0.5, -0.6, -0.3, 0, 0, 0][f]), "melt") for f in range(8)]


def main():
    root = Path(sys.argv[1]) if len(sys.argv) > 1 else ART
    before = ""
    for look in LOOKS:
        at = root / ("ashenleviathan" + (look and "_" + look))
        floor = "melt" if look else "crack"
        for way, turn in TURNS.items() if not look else [("south", 0)]:
            draw(held(look), turn, floor).save(at, f"rotations/{way}.png")
            for f in range(0 if look else 8):
                u = f / 8 * math.tau
                draw(held(look, sway=7 * math.sin(u), high=5 * math.cos(u)), turn, floor).save(at, f"animations/walk/{way}/frame_{f:03}.png")
        for name, poses in [("attack", strike(look)), ("cinder_charge", charge(look))]:
            for f, p in enumerate(poses):
                draw(p, 0, floor).save(at, f"animations/{name}/south/frame_{f:03}.png")
        if look:
            for f, (p, g) in enumerate(change(look)):
                draw(p, 0, g).save(at, f"animations/change/south/frame_{f:03}.png")
            for f, p in enumerate([held(before)] + strike(before)):
                p.lit += 0.25
                draw(p, 0, "melt").save(at, f"animations/showing/south/frame_{f:03}.png")
        before = look


if __name__ == "__main__":
    main()

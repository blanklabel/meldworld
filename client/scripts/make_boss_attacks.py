#!/usr/bin/env python3
"""Give the end bosses an attack and a cast, posed from the one picture each stands in.

    python3 client/scripts/make_boss_attacks.py [boss...]

Limbs are cut out of rotations/south.png, turned about their joints and put back, so every pixel
but the light they throw is the boss's own. Writes animations/{attack,cast}/south.
"""
import math, pathlib, random, sys
from concurrent.futures import ProcessPoolExecutor
from pad_sprites import read_png, write_png

ART = pathlib.Path(__file__).resolve().parents[1] / "crates/meld-client/assets/bosses"
N = 256
FINE = 4


def inside(poly, x, y):
    hit, j = False, len(poly) - 1
    for i in range(len(poly)):
        (xi, yi), (xj, yj) = poly[i], poly[j]
        if (yi > y) != (yj > y) and x < (xj - xi) * (y - yi) / (yj - yi) + xi:
            hit = not hit
        j = i
    return hit


def cut(art, poly):
    """Take what lies in `poly` out of `art` and return it."""
    xs, ys = [p[0] for p in poly], [p[1] for p in poly]
    took = {}
    for y in range(max(0, min(ys)), min(N, max(ys) + 1)):
        for x in range(max(0, min(xs)), min(N, max(xs) + 1)):
            if (x, y) in art and inside(poly, x + 0.5, y + 0.5):
                took[x, y] = art.pop((x, y))
    return took


def doubled(part):
    """Twice the size with its diagonals kept, so a turned limb has clean edges."""
    out = {}
    for (x, y), c in part.items():
        a, b, l, r = (part.get(p) for p in ((x, y - 1), (x, y + 1), (x - 1, y), (x + 1, y)))
        out[2 * x, 2 * y] = a if l == a and l != b and a != r and a else c
        out[2 * x + 1, 2 * y] = r if a == r and a != l and r != b and r else c
        out[2 * x, 2 * y + 1] = l if b == l and b != r and l != a and l else c
        out[2 * x + 1, 2 * y + 1] = b if r == b and r != a and b != l and b else c
    return out


def about(joint, degrees):
    """Clockwise on screen, as (a, b, c, d, e, f): x' = ax + by + e, y' = cx + dy + f."""
    s, c = math.sin(math.radians(degrees)), math.cos(math.radians(degrees))
    x, y = joint
    return (c, -s, s, c, x - c * x + s * y, y - s * x - c * y)


def then(m, n):
    """`n` first, then `m`."""
    a, b, c, d, e, f = m
    p, q, r, s, t, u = n
    return (a * p + b * r, a * q + b * s, c * p + d * r, c * q + d * s, a * t + b * u + e, c * t + d * u + f)


def moved(m, p):
    a, b, c, d, e, f = m
    return a * p[0] + b * p[1] + e, c * p[0] + d * p[1] + f


def draw(onto, fine, box, m):
    x0, y0, x1, y1 = box
    corners = [moved(m, p) for p in ((x0, y0), (x1, y0), (x0, y1), (x1, y1))]
    a, b, c, d, e, f = m
    for y in range(int(min(p[1] for p in corners)) - 1, int(max(p[1] for p in corners)) + 2):
        for x in range(int(min(p[0] for p in corners)) - 1, int(max(p[0] for p in corners)) + 2):
            u, v = x + 0.5 - e, y + 0.5 - f
            got = fine.get((int((a * u + c * v) * FINE // 1), int((b * u + d * v) * FINE // 1)))
            if got:
                onto[x, y] = got


def mirrored(poly, about_x):
    return [(2 * about_x - x, y) for x, y in poly]


class Rig:
    def __init__(self, middle, waist, limbs, light, burns, throws, attack, cast):
        """`limbs`: name -> (outline, joint, the limb it hangs from or None). `waist` is where the
        body bends. `light` is the colors it throws, dark to bright, `burns` says which of its own
        colors flare, and `throws` draws what leaves its hands."""
        self.middle, self.waist, self.limbs, self.light = middle, waist, limbs, light
        self.burns, self.throws, self.clips = burns, throws, {"attack": attack, "cast": cast}


def both(middle, limbs, **own):
    """Each limb and its mirror image. `own` is an outline that is not one."""
    out = {}
    for name, (outline, joint, hangs) in limbs.items():
        out["l_" + name] = (outline, joint, hangs and "l_" + hangs)
        out["r_" + name] = (mirrored(outline, middle), (2 * middle - joint[0], joint[1]), hangs and "r_" + hangs)
    for name, outline in own.items():
        out[name] = (outline, *out[name][1:])
    return out


def placed(rig, turns):
    mats = {}
    for name, (_, joint, hangs) in rig.limbs.items():
        side = 1 if joint[0] < rig.middle else -1
        m = about(joint, side * turns.get(name, turns.get(name[2:], 0)))
        mats[name] = then(mats[hangs], m) if hangs else m
    return mats


def dot(onto, x, y, r, color):
    for j in range(round(y - r), round(y + r) + 1):
        for i in range(round(x - r), round(x + r) + 1):
            if (i - x) ** 2 + (j - y) ** 2 <= r * r + 0.3:
                onto[i, j] = color


def bolt(onto, a, b, light, dice, wide=1):
    steps = max(3, int(math.dist(a, b) / 9))
    at = a
    for i in range(1, steps + 1):
        u, off = i / steps, 0 if i == steps else dice.uniform(-7, 7)
        to = (a[0] + (b[0] - a[0]) * u + off, a[1] + (b[1] - a[1]) * u + off * 0.4)
        for k in range(int(math.dist(at, to)) + 1):
            v = k / max(1, int(math.dist(at, to)))
            x, y = at[0] + (to[0] - at[0]) * v, at[1] + (to[1] - at[1]) * v
            dot(onto, x, y, wide, light[1])
            onto[round(x), round(y)] = light[2]
        at = to


def lightning(onto, hands, body, light, k, dice):
    for x, y in hands:
        away = -1 if x < N / 2 else 1
        for _ in range(1 + int(2 * k)):
            bolt(onto, (x, y), (x + away * dice.uniform(-16, 30), y + dice.uniform(40, 100) * k), light, dice)
        dot(onto, x, y, 2 + 3 * k, light[1])
        dot(onto, x, y, 1 + 2 * k, light[2])


def spores(onto, hands, body, light, k, dice):
    crown = [(p[0], p[1]) for p in dice.sample(sorted(body), 400) if p[1] < 45]
    for x, y in (crown[:14] + hands * 9)[: int(8 + 26 * k)]:
        a, far = dice.uniform(-math.pi, 0), dice.uniform(6, 46) * k
        x, y, r = x + far * math.cos(a), y + far * math.sin(a), dice.choice((0.6, 1.0, 1.6, 2.2))
        dot(onto, x, y, r + 0.9, light[0])
        dot(onto, x, y, r, light[1])
        onto[round(x), round(y)] = light[2]


def wine(onto, hands, body, light, k, dice):
    for x, y in hands:
        for _ in range(int(3 + 7 * k)):
            a, far = dice.uniform(-2.6, -0.5), dice.uniform(6, 34) * k
            px, py = x + far * math.cos(a), y - 6 + far * math.sin(a) + 10 * k * k
            dot(onto, px, py, dice.choice((0.6, 1.0, 1.5)), dice.choice(((112, 14, 40), (176, 24, 58), light[1])))
        for i in range(-4, 5):
            if abs(i) <= 5 * k:
                onto[round(x + i), round(y)] = onto[round(x), round(y + i)] = light[2]


def shards(onto, hands, body, light, k, dice):
    lightning(onto, hands, body, light, 0.7 * k, dice)
    for _ in range(int(22 * k)):
        a, far = dice.uniform(0, 2 * math.pi), dice.uniform(70, 122)
        x, y, r = 122 + far * math.cos(a), 118 + far * math.sin(a), dice.randint(1, 3)
        for i in range(-r, r + 1):
            for j in range(-2 * (r - abs(i)), 2 * (r - abs(i)) + 1):
                onto[round(x + i), round(y + j)] = light[2] if i < 0 else light[1]


def posed(art, rig, limbs, frame, before, dice):
    """`frame`: `turns` in degrees by limb, outward; `low`, how many rows come out of its legs;
    `lean`, how far its head goes aside; `front`, limbs drawn over the body; `trail`, limbs that
    leave one; `hot` and `throw`, 0..1. `before` is the turns of the frame before."""
    turns, front, low = frame.get("turns", {}), frame.get("front", ()), frame.get("low", 0)
    mats, out = placed(rig, turns), {}
    for name in reversed([n for n in rig.limbs if n not in front]):
        draw(out, *limbs[name], mats[name])
    out.update(art)
    for name in reversed([n for n in rig.limbs if n in front]):
        draw(out, *limbs[name], mats[name])
    if frame.get("hot"):
        hot = [p for p, c in out.items() if rig.burns(*c)]
        for x, y in hot:
            for p in ((x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)):
                if p in out and frame["hot"] > 0.5:
                    out[p] = rig.light[1]
        out.update((p, rig.light[2]) for p in hot)
    foot, top = max(y for _, y in art), min(y for _, y in art)
    gone = [int(rig.waist + (foot - 14 - rig.waist) * (i + 0.5) / low) for i in range(low)]

    def settle(x, y):
        up = max(0.0, min(1.0, (foot - y) / (foot - top)))
        return x + round(frame.get("lean", 0) * up), y + sum(1 for g in gone if g >= y)

    hand = lambda mats, n: settle(*moved(mats[n], rig.limbs[n][0][0]))
    out = {settle(x, y): c for (x, y), c in out.items() if y not in gone}
    for name in frame.get("trail", ()):
        path = []
        for i in range(61):
            u = i / 60
            at = {k: before.get(k, 0) + (turns.get(k, 0) - before.get(k, 0)) * u for k in {*before, *turns}}
            x, y = hand(placed(rig, at), name)
            path.append((x, y, 5.5 * u))
        joint = rig.limbs[name][1][0]
        far, room = max(abs(p[0] - joint) for p in path), min(joint, N - joint) - 8
        if far > room:  # A long arm swings nearer the body than it is, to stay in the picture.
            near = 30
            pull = lambda d: d if d < near else near + (d - near) * (room - near) / (far - near)
            path = [(joint + math.copysign(pull(abs(x - joint)), x - joint), y, r) for x, y, r in path]
        for x, y, r in path:
            dot(out, x, y, r, rig.light[1])
        for x, y, r in path[30:]:
            dot(out, x, y, r - 2.2, rig.light[2])
    if frame.get("throw"):
        rig.throws(out, [hand(mats, n) for n in frame["hands"]], set(out), rig.light, frame["throw"], dice)
    return out


def write(path, picture):
    px = bytearray(N * N * 4)
    for (x, y), c in picture.items():
        if 0 <= x < N and 0 <= y < N:
            px[(y * N + x) * 4 : (y * N + x) * 4 + 4] = bytes(c[:3]) + b"\xff"
    path.parent.mkdir(parents=True, exist_ok=True)
    write_png(path, N, N, bytes(px))


def pieces(points):
    left, out = set(points), []
    while left:
        edge, seen = [left.pop()], set()
        while edge:
            x, y = edge.pop()
            seen.add((x, y))
            for p in ((x + i, y + j) for i in (-1, 0, 1) for j in (-1, 0, 1)):
                if p in left:
                    left.remove(p)
                    edge.append(p)
        out.append(seen)
    return sorted(out, key=len, reverse=True)


def taken_apart(boss, rig):
    w, h, px = read_png(ART / boss / "rotations/south.png")
    assert (w, h) == (N, N), boss
    art = {(i % N, i // N): tuple(px[i * 4 : i * 4 + 3]) for i in range(N * N) if px[i * 4 + 3] > 127}
    whole = pieces(art)[0]
    parts = {name: cut(art, outline) for name, (outline, _, _) in reversed(rig.limbs.items())}
    for stray in pieces(art)[1:]:
        if not stray <= whole:
            continue
        near = lambda part: min(math.dist(a, b) for a in list(stray)[:6] for b in part)
        home = min(parts.values(), key=near)
        home.update({p: art.pop(p) for p in stray})
    fine = {}
    for name, part in parts.items():
        xs, ys = [p[0] for p in part], [p[1] for p in part]
        fine[name] = (doubled(doubled(part)), (min(xs), min(ys), max(xs) + 1, max(ys) + 1))
    return art, fine


def swing(up, down, hand, low=7, lean=6, lift=0.7, **more):
    """Draw back, lift, bring it down and stand again. `up` and `down` are turns, and `lift` how
    far up it is seen on the way."""
    part = lambda turns, k: {n: v * k for n, v in turns.items()}
    limbs = tuple(up)
    return [
        dict(turns=part(up, 0.15), low=3, lean=-lean // 3),
        dict(turns=part(up, lift), low=1, lean=-lean, **more),
        dict(turns=up, lean=-lean, hot=0.4, **more),
        dict(turns=up, lean=-lean, hot=1, throw=0.35, hands=hand, **more),
        dict(turns=down, low=low, lean=lean, trail=hand, hot=1, front=limbs),
        dict(turns=down, low=low, lean=lean, throw=0.8, hands=hand, front=limbs),
        dict(turns=part(down, 0.7), low=low // 2, lean=lean // 2, front=limbs),
        dict(turns=part(down, 0.3), low=1),
    ]


def call(up, hands, first=0.3, lift=0.8, last=0.6, **more):
    """Gather, open its arms and let go."""
    part = lambda k: {n: v * k for n, v in up.items()}
    return [
        dict(turns=part(-0.08), low=4),
        dict(turns=part(first), low=2, hot=0.4, **more),
        dict(turns=part(lift), hot=0.4, throw=0.3, hands=hands, **more),
        dict(turns=up, hot=1, throw=0.6, hands=hands, **more),
        dict(turns=part(1.05), hot=1, throw=1.0, hands=hands, **more),
        dict(turns=up, hot=1, throw=0.8, hands=hands, **more),
        dict(turns=part(last), low=1, hot=0.4, **more),
        dict(turns=part(last / 3), low=2),
    ]


blue = lambda r, g, b: b > 200 and g > 150
# Each limb's first point is its hand, where the light it throws starts.
RIGS = {
    "termina": Rig(
        125, 128,
        both(125, {
            "arm": ([(76, 116), (78, 100), (84, 91), (99, 91), (98, 108), (94, 121), (82, 121)], (91, 90), None),
            "fore": ([(76, 164), (59, 138), (60, 100), (80, 99), (84, 108), (95, 113), (95, 123), (89, 134), (88, 168), (72, 171)], (86, 110), "arm"),
        }),
        [(38, 96, 190), (74, 190, 255), (206, 250, 255)], blue, lightning,
        swing({"l_arm": 125, "l_fore": 25}, {"l_arm": 14, "l_fore": -22}, ("l_fore",)),
        call({"arm": 105, "fore": 42}, ("l_fore", "r_fore")),
    ),
    "nestiph": Rig(
        125, 124,
        both(125, {
            "arm": ([(90, 100), (88, 80), (96, 70), (104, 76), (106, 90), (102, 110), (90, 112)], (100, 74), None),
            "fore": ([(88, 158), (80, 140), (76, 96), (90, 97), (101, 104), (100, 122), (95, 138), (97, 168), (80, 170)], (96, 106), "arm"),
        }),
        [(58, 106, 20), (150, 196, 44), (232, 246, 150)], lambda r, g, b: g > 130 and g > r + 20 and b < 90, spores,
        swing({"l_arm": 110, "l_fore": 30}, {"l_arm": 42, "l_fore": 8}, ("l_fore",), low=5),
        call({"arm": 100, "fore": 40}, ("l_fore", "r_fore")),
    ),
    "slake": Rig(
        118, 128,
        both(118, {
            "main": ([(54, 145), (45, 131), (62, 131), (66, 122), (74, 110), (79, 98), (97, 99), (95, 112), (86, 128), (79, 146), (64, 153), (62, 158), (46, 158)], (89, 97), None),
            "high": ([(70, 32), (62, 22), (80, 22), (80, 49), (72, 56), (73, 68), (80, 64), (85, 64), (84, 80), (62, 81), (55, 60), (56, 30)], (84, 73), None),
            "mid": ([(38, 70), (28, 58), (49, 58), (60, 76), (69, 86), (78, 81), (84, 84), (80, 100), (66, 104), (49, 96), (28, 86)], (81, 90), None),
            "low": ([(40, 108), (28, 98), (58, 101), (70, 101), (80, 95), (84, 106), (76, 118), (62, 126), (28, 124)], (79, 105), None),
        }, r_high=[(186, 32), (178, 18), (201, 18), (201, 50), (184, 62), (182, 79), (158, 82), (156, 64), (168, 68), (175, 58), (176, 40)]),
        [(150, 60, 24), (246, 178, 44), (255, 244, 190)], lambda r, g, b: r > 220 and 150 < g < 235 and b < 110, wine,
        swing({"l_main": 62, "l_low": 26, "l_mid": 16, "l_high": 8}, {"l_main": 4, "l_low": 0, "l_mid": -8, "l_high": -10}, ("l_main",)),
        call({"high": 12, "mid": 24, "low": 30, "main": 42}, ("l_high", "r_high", "l_mid", "r_mid")),
    ),
    "ometus": Rig(
        122, 152,
        both(122, {
            "fore": ([(52, 212), (20, 122), (36, 120), (42, 132), (52, 134), (66, 146), (67, 176), (60, 190), (72, 215), (72, 226), (66, 242), (34, 242), (28, 190)], (56, 146), None),
        }),
        [(56, 96, 116), (132, 214, 226), (222, 255, 255)], lambda r, g, b: b > 215 and g > 215, shards,
        swing({"l_fore": 158}, {"l_fore": -8}, ("l_fore",), low=9, lift=0.95, front=("l_fore",)),
        call({"fore": 158}, ("l_fore", "r_fore"), first=0.12, lift=0.95, last=0.12, front=("l_fore", "r_fore")),
    ),
}


def make(boss):
    rig = RIGS[boss]
    art, limbs = taken_apart(boss, rig)
    for clip, frames in rig.clips.items():
        before = {}
        for i, frame in enumerate(frames):
            picture = posed(art, rig, limbs, frame, before, random.Random(f"{boss} {clip} {i}"))
            write(ART / boss / "animations" / clip / "south" / f"frame_{i:03}.png", picture)
            before = frame["turns"]
    return boss


if __name__ == "__main__":
    with ProcessPoolExecutor() as pool:
        print(*pool.map(make, sys.argv[1:] or RIGS))

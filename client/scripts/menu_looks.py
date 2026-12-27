"""The looks a player can earn (`meld_proto::styles`): each one's frames, its order icons, and its
wheel and rings as the Look page shows them. `make_menu_art.py` writes them out.
"""
import math
import random

from menu_paint import BONE, GOLD, INK, blank, boxed, mix, order, ramp, ring, sample

EDGE, TILE, WIDE = 14, 20, 48


def skins(frame, paper, stone, trim, on, dark, page, ink):
    """The nine surfaces of a look from its two metals (five tones each), what lights up, its
    darkest boards and its parchment."""
    deep, glow = mix(dark, (0, 0, 0), 0.45), mix(on, (0, 0, 0), 0.34)
    return {
        "frame": frame,
        "plate": lambda: boxed(12, mix(dark, (0, 0, 0), 0.14), [(deep, stone[2]), (mix(dark, (0, 0, 0), 0.3), stone[1])], 0.04, 2),
        "button": lambda: boxed(14, stone[1], [(INK, INK), (stone[3], stone[0]), (stone[2], stone[1])], 0.05, 3),
        "button_on": lambda: boxed(14, on, [(trim[4], trim[3]), (INK, INK), (trim[2], glow)], 0.05, 3),
        "slot": lambda: boxed(14, mix(dark, (0, 0, 0), 0.2), [(INK, INK), (stone[3], stone[2]), (stone[1], stone[1]), (deep, stone[1])], 0.05, 5),
        "slot_on": lambda: boxed(14, mix(on, dark, 0.3), [(trim[4], trim[4]), (trim[3], trim[2]), (INK, INK), (glow, trim[1])], 0.05, 5),
        "paper": paper,
        "tag": lambda: boxed(8, page, [(ink, ink), (mix(page, (255, 255, 255), 0.5), mix(page, ink, 0.3))]),
        "sign": lambda: boxed(20, stone[1], [(INK, INK), (trim[3], trim[1]), (INK, INK), (stone[3], stone[0]), (stone[2], stone[1])], 0.06, 7, 2),
    }


def boards(dark, light, tone, seed):
    """The middle of a frame. `tone(x, y)` is -1..1 on a tile twenty pixels each way."""
    r = random.Random(seed)
    px = blank(WIDE, WIDE, dark)
    for y in range(WIDE):
        for x in range(WIDE):
            v = tone((x - EDGE) % TILE, (y - EDGE) % TILE) + r.choice([0, 0, 0, 0.05, -0.07])
            px[y][x] = mix(dark, light if v > 0 else mix(dark, (0, 0, 0), 0.8), min(1, abs(v)))
    return px


def band(px, at, rows, tones):
    """A strip laid along all four sides, its first row outermost. The far sides are darker."""
    for a in range(WIDE):
        for d, row in enumerate(rows):
            c = tones.get(row[(a - EDGE) % len(row)])
            if c:
                low = mix(c, (0, 0, 0), 0.24)
                px[at + d][a], px[WIDE - 1 - at - d][a], px[a][at + d], px[a][WIDE - 1 - at - d] = c, low, c, low


def corners(px, rows, tones, upright=False):
    """The top left corner's picture, turned into the other three. `upright` keeps it the right way
    up at the bottom."""
    for cx in (0, 1):
        for cy in (0, 1):
            for y, row in enumerate(rows):
                for x, k in enumerate(row):
                    if k in tones:
                        c = tones[k]
                        if c != INK and cx and cy:
                            c = mix(c, (0, 0, 0), 0.20)
                        px[WIDE - len(rows) + y if cy and upright else WIDE - 1 - y if cy else y][WIDE - 1 - x if cx else x] = c


def plates(seed, count, size=TILE):
    """Broken plates that meet again across a tile's edge: which one a point is on, and how far
    it is from the crack beside it."""
    r = random.Random(seed)
    spots = [(r.random() * size, r.random() * size) for _ in range(count)]

    def at(x, y):
        def away(s):
            dx, dy = abs(x + 0.5 - s[0]), abs(y + 0.5 - s[1])
            return math.hypot(min(dx, size - dx), min(dy, size - dy))
        near = sorted((away(s), i) for i, s in enumerate(spots))
        return near[0][1], near[1][0] - near[0][0]
    return at


def page(base, speck, edge, steps, seed):
    r = random.Random(seed)
    w = 40
    px = blank(w, w, base)
    for y in range(w):
        for x in range(w):
            px[y][x] = mix(base, r.choice([speck, mix(base, (255, 255, 255), 0.6)]), r.choice([0, 0, 0, 0.05, 0.09]))
    for i, k in enumerate(steps):
        c = mix(base, edge, k)
        ring(px, i, c, mix(c, (0, 0, 0), 0.12))
    for i in range(3):
        for j in range(3 - i):
            for y, x in [(i, j), (i, w - 1 - j), (w - 1 - i, j), (w - 1 - i, w - 1 - j)]:
                px[y][x] = None
    return px


STONE = [(17, 34, 44), (28, 54, 65), (43, 80, 90), (66, 112, 118), (108, 156, 154)]


GREEN = [(16, 58, 58), (32, 98, 90), (62, 148, 128), (120, 202, 170), (208, 246, 220)]


DEEP = (17, 30, 42)


def drowned_frame():
    r = random.Random(11)
    w = 48
    px = blank(w, w, DEEP)
    # Blocks ten rows high and twenty long, each course half a block along from the last. The
    # middle twenty pixels are what repeats.
    for y in range(w):
        course, down = (y - 14) // 10, (y - 14) % 10
        for x in range(w):
            along = (x - 14 + 10 * (course % 2)) % 20
            tone = 0.10 * (((course % 2) * 7 + (x - 14 + 10 * (course % 2)) // 20) % 2)
            v = -0.42 if down == 0 or along == 0 else 0.13 if down == 1 or along == 1 else tone * 0.5
            v += r.choice([0, 0, 0, 0.05, -0.07])
            px[y][x] = mix(DEEP, (0, 4, 10) if v < 0 else (96, 158, 160), abs(v))
    rims = [(INK, INK), (STONE[4], STONE[1]), (STONE[0], STONE[0]), (STONE[0], STONE[0]), (STONE[0], STONE[0]), (STONE[0], STONE[0]), (STONE[0], STONE[0]), (STONE[0], STONE[0]), (STONE[2], STONE[1]), (INK, INK), ((12, 22, 32), (34, 60, 70))]
    for i, (tl, br) in enumerate(rims):
        ring(px, i, tl, br)
    wave = ["..ggg.....", ".g...g....", "g..g.g....", "g..ggg...g", "gg......gg", "dggggggggd"]
    for a in range(10, w - 10):
        for d, row in enumerate(wave):
            c = {"g": GREEN[3], "d": GREEN[2]}.get(row[(a - 14) % 10])
            if c:
                low = mix(c, GREEN[1], 0.45)
                px[2 + d][a], px[w - 3 - d][a], px[a][2 + d], px[a][w - 3 - d] = c, low, c, low
    for cx in (0, 1):
        for cy in (0, 1):
            for y in range(13):
                for x in range(13):
                    d, a = math.hypot(x + 1, y + 1), math.degrees(math.atan2(y + 1, x + 1))
                    if d > 13.2:
                        continue
                    X, Y = (w - 1 - x if cx else x), (w - 1 - y if cy else y)
                    rib = (a / 15.0) % 1.0
                    if d > 12.2 or x == 0 or y == 0:
                        c = INK
                    elif d > 11.0:
                        c = GREEN[4] if not (cx or cy) else GREEN[3]
                    elif d < 4.4:
                        c = GREEN[3] if d < 3.2 else GREEN[1]
                    else:
                        c = GREEN[1] if rib < 0.34 else GREEN[3] if rib < 0.7 else GREEN[2]
                    if cx and cy and c not in (INK,):
                        c = mix(c, GREEN[0], 0.30)
                    px[Y][X] = c
    return px


def drowned_paper():
    r = random.Random(12)
    w, base = 40, (198, 218, 200)
    px = blank(w, w, base)
    for y in range(w):
        for x in range(w):
            px[y][x] = mix(base, r.choice([(112, 150, 138), (238, 248, 232)]), r.choice([0, 0, 0, 0.05, 0.09]))
    for i, k in enumerate([0.66, 0.36, 0.22, 0.12, 0.06]):
        c = mix(base, (44, 104, 104), k)
        ring(px, i, c, mix(c, (24, 66, 74), 0.18))
    for i in range(3):
        for j in range(3 - i):
            for y, x in [(i, j), (i, w - 1 - j), (w - 1 - i, j), (w - 1 - i, w - 1 - j)]:
                px[y][x] = None
    return px


BRONZE = (74, 164, 142)


drowned_attack = order((255, 87, 71), [
    "ee..ee......",
    "edd..ed.....",
    ".ddd..dd....",
    "...dd..dc...",
    "e...ddddc...",
    "ed...ddc....",
    ".dd.ddhg....",
    "..dddchhg...",
    "...ccc.ghg..",
    "........ghg.",
    ".........ghg",
    "..........gf",
], BRONZE)


drowned_skill = order((107, 158, 255), [
    "....eeeee....",
    "..eeddddddc..",
    ".edd.....dcc.",
    ".ed..eee..cc.",
    "ed..eddddc.cb",
    "ed.ed...dc.cb",
    "ed.ed.ed.c.cb",
    "ed.ddc..cc.cb",
    ".dc.dccccb.b.",
    ".ddc.....bb..",
    "..ddcccccb...",
    "....ccbbb....",
])


drowned_item = order((82, 235, 133), [
    "...hhhhgf...",
    "....hggf....",
    "..hh.hg.gg..",
    ".h..hhgf..f.",
    ".h.hhdcgf.f.",
    "..hhedccgf..",
    "..heeddccf..",
    "..heddccbf..",
    "...heddcf...",
    "...hedccf...",
    "....hdcf....",
    ".....hf.....",
    "....hhgf....",
], BRONZE)


drowned_defend = order((184, 209, 242), [
    "...edcdc..",
    ".edcedcdb.",
    "edccedccdb",
    "edccedccdb",
    "edccedccdb",
    "eedcedcdbb",
    ".edcedcdb.",
    "..edcdcb..",
    "...edcb...",
    ".hhhhhggf.",
    "..hgggff..",
], BRONZE)


drowned_flee = order((255, 184, 77), [
    ".....ee....",
    "....eedd...",
    "e..eeedddd.",
    "dd.eddddade",
    ".dddddddddd",
    ".dcdddcddc.",
    "dc.cccccc..",
    "c...ccc....",
    ".....cc....",
])


DROWNED_SKINS = {
    "frame": drowned_frame,
    "plate": lambda: boxed(12, (14, 26, 36), [((7, 14, 22), (40, 68, 76)), ((11, 21, 30), (22, 38, 48))], 0.04, 2),
    "button": lambda: boxed(14, STONE[1], [(INK, INK), (STONE[3], STONE[0]), (STONE[2], STONE[1])], 0.05, 3),
    "button_on": lambda: boxed(14, (28, 104, 102), [(GREEN[4], GREEN[3]), (INK, INK), (GREEN[2], (16, 66, 70))], 0.05, 3),
    "slot": lambda: boxed(14, (12, 23, 32), [(INK, INK), (STONE[3], STONE[2]), (STONE[1], STONE[1]), ((5, 10, 16), (28, 48, 56))], 0.05, 5),
    "slot_on": lambda: boxed(14, (24, 78, 82), [(GREEN[4], GREEN[4]), (GREEN[3], GREEN[2]), (INK, INK), ((14, 52, 58), (48, 118, 114))], 0.05, 5),
    "paper": drowned_paper,
    "tag": lambda: boxed(8, (196, 226, 206), [((36, 82, 82), (36, 82, 82)), ((230, 248, 234), (146, 188, 172))]),
    "sign": lambda: boxed(20, STONE[1], [(INK, INK), (GREEN[3], GREEN[1]), (INK, INK), (STONE[3], STONE[0]), (STONE[2], STONE[1])], 0.06, 7, 2),
}


MOSSY = [(30, 37, 32), (47, 57, 48), (72, 86, 70), (108, 124, 98), (156, 170, 134)]
IVY = [(28, 48, 26), (54, 88, 40), (94, 138, 58), (150, 188, 88), (226, 238, 162)]


def ruin_frame():
    at = plates(21, 7)
    moss = plates(5, 5)

    def tone(x, y):
        which, gap = at(x, y)
        return -0.5 if gap < 1.0 else 0.16 if gap < 2.0 else 0.05 * (which % 3)
    px = boards((25, 33, 28), (108, 128, 92), tone, 23)
    for y in range(WIDE):
        for x in range(WIDE):
            a, b = (x - EDGE) % TILE, (y - EDGE) % TILE
            if moss(a, b)[0] == 0 and at(a, b)[1] < 2.6:
                px[y][x] = mix(px[y][x], IVY[1], 0.34)
    for i, (tl, br) in enumerate([(INK, INK), (MOSSY[4], MOSSY[1]), *[(MOSSY[1], MOSSY[1])] * 6, (MOSSY[3], MOSSY[0]), (INK, INK), ((15, 20, 17), (50, 62, 48))]):
        ring(px, i, tl, br)
    band(px, 2, [
        "...ll..........lk...",
        "..lkkd...l....lkkd..",
        "v..kdvv..kl...kddv..",
        "vv..vv.vv.kd.vvd..vv",
        ".vvvv...vvvvvv.kl..v",
        "...d......kd...ld...",
    ], {"v": IVY[1], "d": IVY[1], "k": IVY[2], "l": IVY[3]})
    corners(px, [
        "..IIII.......",
        ".IlkkdII.....",
        "IlkkdIlkI....",
        "IkkdIlkkdII..",
        "IkdIwwIkdlkI.",
        "IdIwwpwwIkkdI",
        ".IlIwppwIkdI.",
        ".IkkIwwIldI..",
        "..IkdIIlkdI..",
        "..IlkddkdI...",
        "...IkkdII....",
        "....IdI......",
        ".....I.......",
    ], {"I": INK, "d": IVY[1], "k": IVY[2], "l": IVY[3], "w": (240, 226, 206), "p": (222, 164, 72)})
    return px


RUIN = {
    "skins": skins(ruin_frame, lambda: page((216, 216, 178), (142, 154, 100), (74, 96, 46), [0.66, 0.34, 0.2, 0.1], 24), MOSSY, IVY, (74, 106, 44), (25, 33, 28), (222, 226, 178), (66, 88, 42)),
    "sample": lambda: sample((MOSSY[0], MOSSY[1]), IVY[2], IVY[4], (122, 88, 56), lambda d, a: (a + abs(d - 3)) % 5 == 0),
    "icons": {
        # A briar for a blade.
        "attack": order((255, 87, 71), [
            "ee..........",
            "edd.b.......",
            ".eddb.......",
            "..eddc......",
            ".bbcddc.....",
            "....cddcb...",
            "....b.cdco..",
            ".......cnoo.",
            "......onmij.",
            ".......o.jij",
            "..........ji",
            "...........i",
        ]),
        # A blue moth.
        "skill": order((107, 158, 255), [
            "...e.....d...",
            "....e...d....",
            ".ee..b.b..dd.",
            "edddeb.bedddc",
            "edwddbbbddwdc",
            "eddddbabddddc",
            ".edddbabdddc.",
            "..ecdbabdcc..",
            ".edddbabdddc.",
            ".edwd.b.dwdc.",
            "...e.....d...",
        ]),
        # An acorn.
        "item": order((97, 242, 133), [
            ".....jj...",
            "....ji....",
            "..llllkk..",
            ".lklklkkj.",
            "llklklkkkj",
            "kkkkkkkjjj",
            ".eedddccb.",
            ".eedddccb.",
            ".edddcccb.",
            "..eddccb..",
            "...ddcb...",
            "....cb....",
        ]),
        # A round of broken stone with moss in the crack.
        "defend": order((184, 209, 242), [
            "..eeeedd..",
            ".edddddcc.",
            "eddddbdccb",
            "edddnoddcb",
            "eddbnddccb",
            "eddcnoddcb",
            "edddbndccb",
            "ddccnobccb",
            ".dcccbccb.",
            "..cccbbb..",
        ]),
        # A finch.
        "flee": order((255, 184, 77), [
            "ee.........",
            "edee.......",
            ".eddde..ee.",
            "..edddeeade",
            "..cddddddhh",
            "...cdddddd.",
            "d..ccddddc.",
            "dddccccdc..",
            ".cc..ccc...",
        ]),
    },
}


SAND = [(58, 42, 30), (84, 62, 42), (122, 92, 60), (168, 130, 84), (214, 176, 120)]
GILT = [(92, 58, 22), (146, 96, 34), (206, 148, 52), (244, 198, 92), (255, 240, 176)]
LAPIS = [(18, 34, 78), (30, 58, 122), (54, 96, 170)]


def tomb_frame():
    glyphs = ["##.#", "#..#", ".##.", "...."], [".#..", "####", ".#..", ".#.."], ["#.#.", ".#.#", "#.#.", "...."], [".##.", "#..#", ".##.", ".#.."]

    def tone(x, y):
        # Two courses, one plain and one cut with signs.
        if y in (0, 10) or (x == 0 if y < 10 else x == 10):
            return -0.46
        if y in (1, 11):
            return 0.12
        if 13 <= y <= 16 and glyphs[x // 5][y - 13][min(3, x % 5)] == "#" and x % 5 < 4:
            return -0.34
        return 0.05 if y < 10 else 0.0
    px = boards((41, 30, 23), (178, 132, 84), tone, 31)
    for i, (tl, br) in enumerate([(INK, INK), (GILT[3], GILT[1]), *[(SAND[1], SAND[1])] * 6, (GILT[2], GILT[0]), (INK, INK), ((26, 18, 14), (74, 54, 38))]):
        ring(px, i, tl, br)
    band(px, 2, [
        "ggggggggggggggggggdg",
        "bBBbdrRrdbBBbd.s..dg",
        "bBBbdrRrdbBBbdsss.dg",
        "bBbbdrrrdbBbbd.s..dg",
        "bbbbdrrrdbbbbd.s..dg",
        "dddddddddddddddddddd",
    ], {"g": GILT[2], "d": GILT[0], "b": LAPIS[0], "B": LAPIS[1], "r": (112, 38, 26), "R": (176, 70, 44), "s": SAND[3]})
    corners(px, [
        "IIIIIIIIIIII..",
        "ILLLLLLLLLLI..",
        "ILyyyIbbIggI..",
        "ILyLyyIBBIgI..",
        "ILyyyyIBBIgI..",
        "ILIyyyIBbIgI..",
        "ILbIIIIbIggI..",
        "ILbBBBbIggI...",
        "ILIbbbIggI....",
        "ILgIIIggI.....",
        "ILgggggI......",
        "IIIIIII.......",
    ], {"I": INK, "L": GILT[4], "y": GILT[3], "g": GILT[2], "b": LAPIS[1], "B": LAPIS[2]})
    return px


TOMB = {
    "skins": skins(tomb_frame, lambda: page((232, 206, 150), (166, 124, 66), (128, 82, 34), [0.7, 0.2, 0.46, 0.12, 0.06], 32), SAND, GILT, (142, 92, 30), (41, 30, 23), (244, 218, 150), (104, 64, 26)),
    "sample": lambda: sample((SAND[0], SAND[1]), GILT[2], GILT[4], GILT[2], lambda d, a: (a % 4 if a % 4 < 3 else 1) + 2 == d),
    "icons": {
        # A khopesh.
        "attack": order((255, 87, 71), [
            ".eeee.......",
            "eddddde.....",
            "ed..cddd....",
            ".....cdd....",
            ".....cdd....",
            "....cddc....",
            "....cdcgh...",
            ".....chhhg..",
            "......ghgij.",
            ".......gfjij",
            "..........jh",
            "..........hg",
        ]),
        # The eye that watches over the dead.
        "skill": order((107, 158, 255), [
            "...eeeed....",
            ".eedddddcc..",
            "ed..eed...c.",
            "..eewwwdc...",
            ".eewbbwwdcc.",
            "eewwbawwvdcb",
            ".ddwbbwwdcb.",
            "...ddddcb...",
            "....d..c....",
            "....d...cc..",
            "..ddc.......",
        ]),
        # A jar for what the dead will want.
        "item": order((97, 242, 133), [
            "..e....c..",
            "..ed..dc..",
            "..edddcc..",
            "..eaddac..",
            "..hhhggf..",
            ".eedddccb.",
            "eedddccccb",
            "ehhhhgggfb",
            "eedddccccb",
            ".edddcccb.",
            ".edddcccb.",
            "..hhhggf..",
        ]),
        # A scarab.
        "defend": order((184, 209, 242), [
            "b...hg...b",
            ".b.hhgf.b.",
            "..heeddf..",
            "beddecdcbb",
            ".eddecdcb.",
            "beddecdcbb",
            ".eddecdcb.",
            "b.ddecdc.b",
            "..ddecdb..",
            "...decb...",
        ]),
        # A winged sandal.
        "flee": order((255, 184, 77), [
            "eee........",
            ".eddde.....",
            "ee.cddde...",
            ".eddcdddc..",
            "...dddcdd..",
            ".ee..ccd.ij",
            "..dddcc.jij",
            ".....cijij.",
            "..jjjjijii.",
            ".iiiiiiiii.",
        ]),
    },
}


ICE = [(28, 46, 78), (44, 70, 108), (74, 112, 154), (124, 170, 206), (190, 226, 244)]
RIME = [(76, 104, 134), (128, 160, 186), (176, 206, 224), (218, 238, 246), (252, 255, 255)]


def ice_frame():
    at = plates(41, 6)

    def tone(x, y):
        which, gap = at(x, y)
        return 0.17 if gap < 0.7 else -0.08 if gap < 1.6 else [0.0, 0.05, -0.12, 0.03, 0.08, -0.06][which]
    px = boards((22, 34, 58), (134, 184, 222), tone, 42)
    for i, (tl, br) in enumerate([(INK, INK), (RIME[4], RIME[1]), *[(ICE[1], ICE[1])] * 6, (ICE[3], ICE[0]), (INK, INK), ((14, 22, 40), (46, 70, 104))]):
        ring(px, i, tl, br)
    band(px, 2, [
        "wwwwwwwwwwwwwwwwwwww",
        "wrrwwwwrwwwwrrwwwrww",
        "r.irrrw..rwri.rrw.rw",
        "..i.irr...ri...ir..r",
        "....i.r...i.....i...",
        "......i.............",
    ], {"w": RIME[4], "r": RIME[3], "i": ICE[3]})
    corners(px, [
        "IIIIIIIIIIIII",
        "IwwwwwwwwwwwI",
        "IwbbbbwbbbbrI",
        "IwbwbbwbbwbrI",
        "IwbbwbwbwbbrI",
        "IwbbbwwwbbbrI",
        "IwwwwwiwwwwrI",
        "IwbbbwwwbbbrI",
        "IwbbwbwbwbbrI",
        "IwbwbbwbbwbrI",
        "IwbbbbwbbbbrI",
        "IwrrrrrrrrrrI",
        "IIIIIIIIIIIII",
    ], {"I": INK, "w": RIME[4], "r": RIME[2], "i": ICE[3], "b": ICE[2]})
    return px


COLD = {
    "skins": skins(ice_frame, lambda: page((216, 230, 238), (150, 182, 206), (76, 118, 160), [0.62, 0.3, 0.18, 0.08], 43), ICE, RIME, (56, 112, 164), (22, 34, 58), (220, 236, 244), (56, 92, 132)),
    "sample": lambda: sample((ICE[0], ICE[1]), RIME[2], RIME[4], RIME[2], lambda d, a: (a + d) % 7 == 0 or (a - d) % 7 == 0),
    "icons": {
        # A shard with a grip bound to it.
        "attack": order((255, 87, 71), [
            "e...........",
            "eed.........",
            ".eedd.......",
            ".edddc......",
            "..eddcc..h..",
            "...eddcchg..",
            "....edcchf..",
            ".....cchhg..",
            "....hhhggji.",
            "...hg.ffijji",
            ".........iji",
            "..........i.",
        ], (188, 208, 224)),
        # A snowflake.
        "skill": order((107, 158, 255), [
            "......e......",
            "....e.e.d....",
            ".ee..eed..dd.",
            ".eed..d..ddd.",
            "..eed.d.ddc..",
            ".e..ddwdd..c.",
            "eeeeewwwccccb",
            ".d..ddwcc..b.",
            "..ddc.c.ccb..",
            ".ddc..c..ccb.",
            ".dd..ccb..bb.",
            "....c.c.b....",
            "......b......",
        ]),
        # A fir under snow.
        "item": order((97, 242, 133), [
            "....w.....",
            "...wwv....",
            "...edc....",
            "..wwddc...",
            "..edddcc..",
            "...edcc...",
            ".wwwddcvv.",
            ".eedddccb.",
            "..edddcc..",
            "wwwddddcvv",
            "eeddddcccb",
            "....ij....",
            "....ij....",
        ]),
        # A shield cut from one block.
        "defend": order((184, 209, 242), [
            "eeeeeddddc",
            "eeedddcccb",
            "eeedddcccb",
            "eedewdcbcb",
            "eedwwdcbcb",
            "ededdccbbb",
            "eddddccccb",
            ".ddcdcbcb.",
            ".dcccbbcb.",
            "..dccbbb..",
            "...dcbb...",
            "....cb....",
        ]),
        # A hare.
        "flee": order((255, 184, 77), [
            ".....ee.e..",
            "......ed.d.",
            ".......eddd",
            "..eeeeeddad",
            "eeddddddddc",
            "edddddddcc.",
            ".cdddcddc..",
            "ccc..c..cc.",
            "c...cc...cc",
        ]),
    },
}


BASALT = [(30, 24, 29), (48, 39, 45), (72, 60, 66), (104, 88, 92), (150, 130, 128)]
EMBER = [(96, 24, 14), (168, 48, 18), (232, 96, 26), (255, 166, 58), (255, 236, 160)]


def lava_frame():
    at = plates(54, 5)

    def tone(x, y):
        which, gap = at(x, y)
        return -0.7 if gap < 1.0 else 0.14 if gap < 2.0 else 0.05 * (which % 3) - 0.04
    px = boards((30, 23, 28), (124, 100, 104), tone, 52)
    for y in range(WIDE):
        for x in range(WIDE):
            a, b = (x - EDGE) % TILE, (y - EDGE) % TILE
            if at(a, b)[1] < 0.8 and (a * 7 + b * 3) % 20 < 7:
                px[y][x] = mix(EMBER[0], EMBER[1], 0.4)
    for i, (tl, br) in enumerate([(INK, INK), (BASALT[4], BASALT[1]), *[(BASALT[1], BASALT[1])] * 6, (BASALT[3], BASALT[0]), (INK, INK), ((18, 12, 16), (58, 44, 48))]):
        ring(px, i, tl, br)
    band(px, 2, [
        "kkkoskkkkkkoskkkkkos",
        "kssossssskossssskoss",
        "ssoesssssoesssssoess",
        "seeossssseossssseoss",
        "yossoeessyossoessyos",
        "oddddoeeyoddddoeyodd",
    ], {"k": BASALT[3], "s": BASALT[2], "d": BASALT[0], "o": EMBER[1], "e": EMBER[2], "y": EMBER[3]})
    corners(px, [
        "IIIIIIIIIIIII.",
        "IkkkkkkkkkkkI.",
        "IkssssssssdI..",
        "IksIIIIIsdI...",
        "IksIeyyeIsI...",
        "IksIywweIdI...",
        "IksIywyeIsI...",
        "IksIeeeoIdI...",
        "IksdIIIIsdI...",
        "IksdsdsdsI....",
        "IkdIIdIIdI....",
        "IkI..I..I.....",
        "II............",
    ], {"I": INK, "k": BASALT[4], "s": BASALT[2], "d": BASALT[1], "o": EMBER[1], "e": EMBER[2], "y": EMBER[3], "w": EMBER[4]})
    return px


FORGE = {
    "skins": skins(lava_frame, lambda: page((226, 200, 176), (150, 106, 84), (86, 34, 24), [0.86, 0.5, 0.26, 0.12], 53), BASALT, EMBER, (146, 50, 20), (30, 23, 28), (246, 210, 168), (92, 36, 24)),
    "sample": lambda: sample((BASALT[0], BASALT[1]), EMBER[2], EMBER[4], (92, 78, 84), lambda d, a: (a + (d // 2) * 3) % 8 < 1 or d == 4 and a % 8 < 5),
    "icons": {
        # An axe out of the fire.
        "attack": order((255, 87, 71), [
            "...ee.......",
            "..eddd......",
            ".eddddc.....",
            "eedddcji....",
            "eddddcij....",
            "eddcccjij...",
            ".dcci.cjij..",
            "...j...cjij.",
            "........cjij",
            ".........cji",
            "..........gg",
            "...........f",
        ]),
        # The hottest flame there is.
        "skill": order((107, 158, 255), [
            ".....e......",
            ".....ee.....",
            "..e..ede....",
            "..ed.edd..d.",
            ".eed.eddd.d.",
            ".eddddwddddc",
            "eedddwwwdddc",
            "eddwdwwwwdcc",
            ".ddwwwwwwdc.",
            ".ddcwwwwccb.",
            "..dccwwcc...",
            "....ccbb....",
        ]),
        # A stone with green in its heart.
        "item": order((97, 242, 133), [
            "...ooonn...",
            ".oonnnnnnm.",
            "onnddcdnnnm",
            "onedddedcnm",
            "onddweddcnm",
            "oneddeddbnm",
            "onddcddcbmm",
            "nnncdcbbnmm",
            ".nnmbbbnmm.",
            "...mmmmm...",
        ], GILT[2], (112, 98, 106)),
        # A plate of glass from the fire, still burning inside.
        "defend": order((184, 209, 242), [
            "e........c",
            "ee.eddc.cc",
            "eeedddcccb",
            "edddoodccb",
            "eddoooncbb",
            "edcoonncbb",
            ".dcdnndcb.",
            ".ddcddccb.",
            "..dccccb..",
            "...dccb...",
            "....cb....",
        ], GILT[2], (255, 140, 52)),
        # A spark that got away.
        "flee": order((255, 184, 77), [
            "e..e.......",
            ".d..dd.....",
            "..d..cdd...",
            "e..cdddddc.",
            ".dd.ddeeedc",
            "...cddeeedd",
            ".e.cdeeewdd",
            "..dccddeedc",
            "....ccdddc.",
            "......ccc..",
        ]),
    },
}


PEAT = [(32, 27, 19), (52, 44, 29), (80, 68, 43), (116, 100, 64), (162, 146, 98)]
SPORE = [(66, 70, 18), (118, 122, 30), (178, 184, 52), (222, 230, 104), (250, 255, 198)]


def twist():
    """Two roots wound round each other, one turn to a tile."""
    rows = [["."] * TILE for _ in range(6)]
    for a in range(TILE):
        c = math.cos((a + 0.5) / TILE * 2 * math.pi)
        falling = a < TILE // 2
        for lead in ([-1, 1] if falling else [1, -1]):
            y = 2.5 - lead * 1.75 * c
            for d in range(6):
                if abs(d - y) < 1.15:
                    rows[d][a] = "l" if d < y - 0.4 else "d" if d > y + 0.4 else "m"
    for a in (0, 10):
        rows[2][a], rows[3][a] = "y", "g"
        rows[2][(a - 1) % TILE], rows[3][(a - 1) % TILE] = "g", "g"
    return ["".join(r) for r in rows]


def mire_frame():
    def tone(x, y):
        v = math.sin(2 * math.pi * (y / 10 + 0.16 * math.sin(2 * math.pi * x / 20)))
        pad = math.hypot((x - 13) / 1.5, y - 6)
        if pad < 3.2 and not (x > 13 and y == 6):
            return 0.17 if pad > 2.4 else 0.11
        return 0.09 if v > 0.86 else -0.3 if v < -0.86 else 0.0
    px = boards((27, 29, 20), (150, 160, 84), tone, 61)
    for i, (tl, br) in enumerate([(INK, INK), (PEAT[4], PEAT[1]), *[(PEAT[0], PEAT[0])] * 6, (PEAT[3], PEAT[0]), (INK, INK), ((16, 17, 11), (54, 56, 36))]):
        ring(px, i, tl, br)
    band(px, 2, twist(), {"l": PEAT[4], "m": PEAT[3], "d": PEAT[1], "g": SPORE[2], "y": SPORE[4]})
    corners(px, [
        "....IIIIII...",
        "..IIlyyyllII.",
        ".IlyywwyylllI",
        "IlyywwyylgglI",
        "IlyyyylllgggI",
        "IglwwllgyylgI",
        "IgglllggllgdI",
        "IIggggggggdII",
        ".IIIcbbcIIII.",
        "...IcbbkI....",
        "...IcbbkI....",
        "...IccbkI....",
        "....IIII.....",
    ], {"I": INK, "d": SPORE[0], "g": SPORE[1], "l": SPORE[2], "y": SPORE[3], "w": SPORE[4], "c": (232, 222, 184), "b": (190, 176, 132), "k": (128, 112, 78)})
    return px


MIRE = {
    "skins": skins(mire_frame, lambda: page((210, 208, 166), (150, 146, 84), (88, 80, 38), [0.66, 0.36, 0.2, 0.1], 62), PEAT, SPORE, (112, 114, 32), (27, 29, 20), (220, 220, 172), (80, 74, 34)),
    "sample": lambda: sample((PEAT[0], PEAT[1]), SPORE[1], SPORE[4], PEAT[3], lambda d, a: a % 9 < 4 and 1 < d < 5),
    "icons": {
        # A fishing spear.
        "attack": order((255, 87, 71), [
            "eee.........",
            "edd.ee......",
            "ed.ddd......",
            ".edddc.ee...",
            ".eddcddd....",
            "..d.dcc.....",
            "..e.d.ij....",
            "..ed..jij...",
            "...d...jij..",
            "........jij.",
            ".........jij",
            "..........ji",
        ]),
        # A water lily.
        "skill": order((107, 158, 255), [
            "......e......",
            "...e.ede.d...",
            "...eddeddd...",
            ".e.edwdddc.d.",
            ".eededwddcdc.",
            "..eddwwddcc..",
            "..nedwwddcm..",
            ".onnddddccmm.",
            "..nnnnnnmmm..",
            "....nnmmm....",
        ]),
        # A frog.
        "item": order((97, 242, 133), [
            "..ee...ee..",
            ".ewad.dwac.",
            ".edddddddc.",
            "edddddddccb",
            "eaddddddacb",
            "eeaaaaaaccb",
            ".eeeeeddcb.",
            ".deeeeddcb.",
            "edcddddcbcb",
            ".dd....bcb.",
        ]),
        # A turtle's shell.
        "defend": order((184, 209, 242), [
            "...eeeed...",
            ".eedaadccc.",
            ".edaeedacc.",
            "edaeedddacb",
            "aaeedddcaaa",
            "edaddddcacb",
            "eddaddcaccb",
            ".ddcaaaccb.",
            ".dccaaccbb.",
            "...ccbbb...",
        ]),
        # A fish.
        "flee": order((255, 184, 77), [
            "e.....edd...",
            "ed...eeeed..",
            "edd.eedddddc",
            ".ddeddddwadd",
            "..ddcdcddddd",
            ".cddddcddaa.",
            "ccc.cdddccc.",
            "cc...cccc...",
            "c.....cc....",
        ]),
    },
}


BARK = [(40, 20, 17), (66, 34, 24), (100, 54, 34), (146, 84, 50), (196, 128, 78)]
AMBER = [(120, 50, 12), (188, 96, 18), (240, 156, 36), (255, 206, 92), (255, 244, 190)]


def tree_frame():
    def tone(x, y):
        knot = math.hypot((x - 6) / 1.0, (y - 12) / 1.7)
        if knot < 3.4:
            return -0.34 if int(knot * 1.3) % 2 else 0.1
        v = math.sin(2 * math.pi * (x / 5 + 0.22 * math.sin(2 * math.pi * y / 20)))
        return -0.26 if v > 0.8 else 0.07 if v < -0.7 else 0.0
    px = boards((36, 20, 16), (150, 88, 54), tone, 71)
    for i, (tl, br) in enumerate([(INK, INK), (BARK[4], BARK[1]), *[(BARK[1], BARK[1])] * 6, (BARK[3], BARK[0]), (INK, INK), ((22, 11, 9), (70, 40, 28))]):
        ring(px, i, tl, br)
    band(px, 2, [
        "skkksskkkskksskkkssk",
        "ks.Ioeeo.Iksds.r.kss",
        "s.IoywyeoI.sdrRRr.sd",
        "d.IoeyeeoI.drRrRRr.d",
        "dd.Ioeeo.Iddd.rr.ddd",
        "dddd.II.ddddddr.dddd",
    ], {"k": BARK[3], "s": BARK[2], "d": BARK[0], "I": INK, "o": AMBER[1], "e": AMBER[2], "y": AMBER[3], "w": AMBER[4], "r": (150, 40, 22), "R": (214, 78, 34)})
    corners(px, [
        "IIIIIIIIIIII.",
        "IkkkkkkkkkksI",
        "IkIIIIIIIIksI",
        "IkIoeeeeoIksI",
        "IkIeywwyeoIsI",
        "IkIewyIyeeIsI",
        "IkIeyIIIyeIsI",
        "IkIeyyIyyoIsI",
        "IkIoeIyIeoIsI",
        "IkkIoeeooIsdI",
        "IkskIIIIIsdI.",
        "IsssssssddI..",
        ".IIIIIIIII...",
    ], {"I": INK, "k": BARK[4], "s": BARK[3], "d": BARK[1], "o": AMBER[1], "e": AMBER[2], "y": AMBER[3], "w": AMBER[4]})
    return px


TREE = {
    "skins": skins(tree_frame, lambda: page((236, 212, 164), (196, 134, 72), (132, 62, 26), [0.64, 0.34, 0.2, 0.1], 72), BARK, AMBER, (182, 92, 20), (36, 20, 16), (244, 220, 170), (124, 60, 26)),
    "sample": lambda: sample((BARK[0], BARK[1]), AMBER[1], AMBER[3], BARK[3], lambda d, a: d in (2, 4)),
    "icons": {
        # An arrow.
        "attack": order((255, 87, 71), [
            "eeee........",
            "eddddc......",
            "edwdc.......",
            "edddc.......",
            ".dcciji.....",
            ".c..jiji....",
            ".....jiji...",
            "......jij.d.",
            ".......jidd.",
            "........ddic",
            ".......dddcj",
            "........cc..",
        ]),
        # An owl.
        "skill": order((107, 158, 255), [
            "..e.....d..",
            ".eeddddddd.",
            ".edeeddeec.",
            "eewwedwwecb",
            "edwaedwaecb",
            "eddeebeeccb",
            "edddwbdwccb",
            "eddwdwdwdcb",
            ".eddwdwdcb.",
            ".edddddccb.",
            "...ddddc...",
            "...k.k.....",
        ], BONE),
        # A green apple.
        "item": order((97, 242, 133), [
            ".....j.nn..",
            ".....inno..",
            "..eedidddc.",
            ".eeddddddcc",
            "eewdddddccb",
            "ewddddddccb",
            "edddddddccb",
            "eddddddcccb",
            ".eddddddcb.",
            "..ddddccb..",
            "..ccd.cbb..",
        ]),
        # A slice of trunk.
        "defend": order((184, 209, 242), [
            "..eeeedd..",
            ".ebbbbbbd.",
            "ebddddddbc",
            "ebdbbbbdbc",
            "ebdbedbdbc",
            "ebdbddbdbc",
            "dbdbbbbdbb",
            "dbddddddbb",
            ".cbbbbbbb.",
            "..cccbbb..",
        ]),
        # A squirrel.
        "flee": order((255, 184, 77), [
            "..eee.......",
            ".eeddd...e..",
            ".edcddd.eded",
            ".dd.cdd.ddad",
            "..d..dd.dddd",
            "....ddddddc.",
            "...cddddddc.",
            "...ccddddc..",
            "....ccc.cc..",
        ]),
    },
}


SHELL = [(38, 22, 46), (60, 36, 70), (90, 57, 101), (132, 91, 142), (184, 144, 188)]
MARROW = [(100, 76, 64), (152, 126, 102), (202, 180, 148), (236, 220, 190), (255, 250, 232)]
HONEY = [(148, 70, 14), (222, 130, 26), (255, 196, 80), (255, 240, 176)]


def comb(x, y):
    """The cell of a honeycomb a point is in, meeting itself every twenty, and how far it is from
    the wall."""
    away = sorted((math.hypot(x + 0.5 - (10 * i + 5 * (j % 2)), (y + 0.5 - 10 * j) * 0.94), i % 2 + 2 * (j % 2)) for i in range(-1, 4) for j in range(-1, 4))
    return away[0][1], away[1][0] - away[0][0]


def hive_frame():
    def tone(x, y):
        which, gap = comb(x, y)
        return 0.2 if gap < 1.2 else -0.42 if gap < 2.6 else [-0.12, 0.0, -0.05, -0.16][which]
    px = boards((36, 21, 44), (158, 112, 166), tone, 81)
    for y in range(WIDE):
        for x in range(WIDE):
            which, gap = comb((x - EDGE) % TILE, (y - EDGE) % TILE)
            if which == 3 and gap > 3.4:
                px[y][x] = mix(px[y][x], HONEY[0], 0.42 if gap < 6 else 0.62)
    for i, (tl, br) in enumerate([(INK, INK), (MARROW[4], MARROW[1]), *[(SHELL[0], SHELL[0])] * 6, (SHELL[3], SHELL[0]), (INK, INK), ((22, 12, 28), (70, 42, 80))]):
        ring(px, i, tl, br)
    band(px, 2, [
        "bbbbbbbbbbbbbbbbbbbb",
        "dwwwwwbddwbddwwbddwb",
        ".wwwwbd..wb..wwbd.wb",
        "..wwbb.h.wb...wb..wb",
        "..wwb..H..b.h.wb.hb.",
        "...b...h...H...b.H..",
    ], {"w": MARROW[4], "b": MARROW[2], "d": MARROW[0], "h": HONEY[1], "H": HONEY[2]})
    corners(px, [
        "...IIIIIII...",
        "..IwwwwwwwI..",
        ".IwbbbbbbbwI.",
        "IwbbIIIIIbbwI",
        "IwbIhhyyhIbdI",
        "IwbIhyYYyhIdI",
        "IwbIhyYyyhIdI",
        "IwbIhhyyhoIdI",
        "IwbbIohhoIbdI",
        ".IwbbIIIIbdI.",
        "..IbbbbbbdI..",
        "...IdddddI...",
        "....IIIII....",
    ], {"I": INK, "w": MARROW[4], "b": MARROW[2], "d": MARROW[0], "o": HONEY[0], "h": HONEY[1], "y": HONEY[2], "Y": HONEY[3]})
    return px


HIVE = {
    "skins": skins(hive_frame, lambda: page((232, 220, 204), (172, 140, 170), (96, 58, 104), [0.62, 0.32, 0.18, 0.08], 82), SHELL, MARROW, (120, 66, 134), (36, 21, 44), (238, 226, 208), (98, 62, 106)),
    "sample": lambda: sample((SHELL[0], SHELL[1]), MARROW[2], MARROW[4], MARROW[2], lambda d, a: (a + (3 if d > 3 else 0)) % 6 == 0 or d == 3),
    "icons": {
        # A stinger.
        "attack": order((255, 87, 71), [
            "e...........",
            "eed.........",
            ".eddd.......",
            "..edddc.....",
            "..eedddcc...",
            "...eeddddc..",
            "....edddddo.",
            ".....eddoonn",
            "......doonnm",
            ".......onnmm",
            "........nmm.",
        ], GOLD, SHELL[3]),
        # The queen's crown.
        "skill": order((107, 158, 255), [
            ".....ee....",
            ".e...ed...d",
            ".ee.eedd.dd",
            ".ed.eddd.dc",
            ".eddeddddcc",
            ".edddwwddcc",
            ".edddwaddcb",
            "..eddddddb.",
            "..aaaaaaab.",
            "..eedwddc..",
        ]),
        # A pot of what they make.
        "item": order((97, 242, 133), [
            "...llllk..",
            "..jjjjjii.",
            ".eeedddcc.",
            "eeddddddcb",
            "ewdabbadcb",
            "ewabddbacb",
            "edabddbacb",
            "eddabbadcb",
            ".edddddcb.",
            "..ddcccb..",
        ]),
        # A skull.
        "defend": order((184, 209, 242), [
            "..eeeeddd..",
            ".eeddddddc.",
            "eedddddddcb",
            "edaaddaadcb",
            "edaaddaadcb",
            "eddddaddccb",
            ".ddddaddcb.",
            "..dadadab..",
            "..dadcdcb..",
            "...ccccb...",
        ]),
        # A wasp.
        "flee": order((255, 184, 77), [
            "...vww......",
            "...vwww.ww..",
            "....vwwwwv..",
            ".....vwwv...",
            ".ddaddaddee.",
            "cddaddaddeae",
            ".cdaddaddddd",
            "..cdacdacc..",
            ".....c..c...",
        ]),
    },
}


MARBLE = [(44, 41, 39), (72, 67, 62), (122, 114, 102), (180, 172, 152), (236, 230, 208)]
HALO = [(110, 78, 28), (168, 124, 44), (222, 176, 76), (250, 218, 130), (255, 248, 212)]


def watch_frame():
    def tone(x, y):
        if x == 0 or y == 0:
            return -0.42
        away = math.hypot(x - 10, y - 10)
        if abs(away - 6.5) < 0.6:
            return 0.16
        almond = 2.4 * (1 - ((x - 10) / 4.6) ** 2)
        if abs(x - 10) < 5 and abs(abs(y - 10) - almond) < 0.6:
            return 0.2
        return 0.13 if away < 1.3 else 0.07 if x == 1 or y == 1 else 0.0
    px = boards((42, 40, 38), (190, 172, 128), tone, 91)
    for i, (tl, br) in enumerate([(INK, INK), (MARBLE[4], MARBLE[2]), *[(MARBLE[3], MARBLE[3])] * 6, (HALO[2], HALO[0]), (INK, INK), ((26, 24, 22), (76, 70, 62))]):
        ring(px, i, tl, br)
    band(px, 2, [
        "mmmmmmmmmmmmmmmmmmmm",
        "mssggggssmmssssssssm",
        "sggwwwwggsmssssssssm",
        "gwwwyIIwwgmggggggggm",
        "sggwwwwggsmsgsggsgsm",
        "sssggggsssssssssssss",
    ], {"m": MARBLE[3], "s": MARBLE[2], "g": HALO[0], "w": HALO[4], "y": HALO[2], "I": INK})
    corners(px, [
        "....IIIII....",
        "..IIgyyygII..",
        ".IgyyIIIyygI.",
        ".IyyIwwwIyyI.",
        "IgyIwwwwwIygI",
        "IyIwwgggwwIyI",
        "IyIwwgIgwwIoI",
        "IyIwwgggwwIoI",
        "IgyIwwwwwIogI",
        ".IyyIwwwIyoI.",
        ".IgyyIIIyooI.",
        "..IIgooogII..",
        "....IIIII....",
    ], {"I": INK, "o": HALO[1], "g": HALO[2], "y": HALO[3], "w": HALO[4]})
    return px


WATCH = {
    "skins": skins(watch_frame, lambda: page((236, 230, 212), (196, 180, 138), (122, 96, 48), [0.6, 0.3, 0.18, 0.08], 92), MARBLE, HALO, (134, 104, 44), (42, 40, 38), (240, 232, 206), (110, 84, 38)),
    "sample": lambda: sample((MARBLE[0], MARBLE[1]), HALO[1], HALO[4], MARBLE[3], lambda d, a: a % 8 == 0 or (d == 3 and a % 8 in (3, 4, 5))),
    "icons": {
        # A feather with an edge on it.
        "attack": order((255, 87, 71), [
            "eee.........",
            "edded.......",
            "eddddd......",
            ".eddeddc....",
            "..ddddedc...",
            "..eddddddc..",
            "...ddcdehc..",
            "....ddcdhcc.",
            ".....ccchgc.",
            ".........ggf",
            "..........gf",
        ]),
        # An eye with wings.
        "skill": order((107, 158, 255), [
            ".ee.......dd.",
            ".ddd.eed.ddd.",
            "edddeddddddcc",
            ".eddwwwwwdcc.",
            "edddwwaawddcb",
            ".ecdwwaawdcc.",
            "..edwwwwwdc..",
            ".e.edddddc.c.",
            ".....ccc.....",
        ]),
        # A chalice.
        "item": order((97, 242, 133), [
            "eeeeeddddc",
            "ewaaaaaadc",
            "ewddddddcb",
            ".eddddddc.",
            "..eddddc..",
            "...eddc...",
            "....dc....",
            "....dc....",
            "...eddc...",
            "..eddccb..",
        ]),
        # A padlock.
        "defend": order((184, 209, 242), [
            "...eedd...",
            "..ed..dc..",
            "..e....c..",
            "..e....c..",
            "eeddddddcc",
            "eddddddddb",
            "edddaadddb",
            "edddaadccb",
            "eddddadccb",
            ".ddccccbb.",
        ]),
        # A stolen key.
        "flee": order((255, 184, 77), [
            ".eeedd......",
            "eeddddc.....",
            "ed...ddddddd",
            "ed...cdddddc",
            "ddc.ccc.dc.d",
            "dddcccb.c..c",
            ".cccbb......",
        ]),
    },
}


IRON = [(28, 32, 36), (48, 55, 61), (78, 88, 96), (120, 132, 140), (176, 188, 194)]
LAMP = [(18, 66, 78), (34, 112, 128), (74, 174, 188), (150, 228, 232), (230, 255, 255)]
HAZARD = [(150, 98, 18), (232, 172, 38), (255, 216, 96)]


def works_frame():
    def tone(x, y):
        if y == 0 or x == 0:
            return -0.5
        if (x in (2, 18)) and (y in (2, 18)):
            return 0.34
        if x in (3, 19) and y in (3, 19):
            return -0.4
        a, b = x % 5, y % 5
        lean = a == b if (x // 5 + y // 5) % 2 else a == 4 - b
        return 0.13 if lean and 1 <= a <= 3 and 4 < x < 16 else 0.06 if y == 1 or x == 1 else 0.0
    px = boards((29, 33, 37), (124, 140, 150), tone, 101)
    for i, (tl, br) in enumerate([(INK, INK), (IRON[4], IRON[1]), *[(IRON[1], IRON[1])] * 6, (IRON[3], IRON[0]), (INK, INK), ((16, 19, 22), (56, 64, 70))]):
        ring(px, i, tl, br)
    rows = ["i" * TILE] + ["".join("hyyyk"[(a + d) % 10] if (a + d) % 10 < 5 else "k" for a in range(TILE)) for d in range(4)] + ["s" * TILE]
    band(px, 2, rows, {"i": IRON[2], "s": IRON[0], "y": HAZARD[1], "h": HAZARD[2], "k": (30, 28, 28)})
    corners(px, [
        "IIIIIIIIIIIII",
        "IlllllllllliI",
        "IliiiiiiiiisI",
        "IliiIIIIIiisI",
        "IliIllliiIisI",
        "IliIlliisIisI",
        "IliIIIIIIIisI",
        "IliIliissIisI",
        "IliIiisssIisI",
        "IliiIIIIIiisI",
        "IliiiiiiiiisI",
        "IisssssssssdI",
        "IIIIIIIIIIIII",
    ], {"I": INK, "l": IRON[4], "i": IRON[3], "s": IRON[2], "d": IRON[1]})
    return px


WORKS = {
    "skins": skins(works_frame, lambda: page((212, 218, 214), (150, 164, 164), (62, 78, 84), [0.6, 0.32, 0.18, 0.08], 102), IRON, LAMP, (34, 100, 116), (29, 33, 37), (214, 228, 226), (52, 78, 86)),
    "sample": lambda: sample((IRON[0], IRON[1]), IRON[3], HAZARD[2], HAZARD[1], lambda d, a: a % 7 == 0),
    "icons": {
        # A spanner.
        "attack": order((255, 87, 71), [
            "ee.e........",
            "ed.ed.......",
            "edddd.......",
            ".edddc......",
            "..ddddc.....",
            "....cddc....",
            ".....cddc...",
            "......cddcc.",
            ".......cdddd",
            "........dd.c",
            "........cdc.",
        ]),
        # A cog.
        "skill": order((107, 158, 255), [
            "....eedd....",
            ".ee.eddd.dc.",
            ".eeedddddcc.",
            "..eddaaddc..",
            "eeddaaaaddcc",
            "eddaawwaadcb",
            "ddddaaaaccbb",
            "..cddaaccb..",
            ".ddccccccbb.",
            ".dc.cccb.bb.",
            "....ccbb....",
        ]),
        # An oil can.
        "item": order((97, 242, 133), [
            ".jjj.....ee.",
            "..d.....ed..",
            ".edd...ed...",
            "eedddc.dc...",
            "eddddcdc.dd.",
            "ewddddc...dc",
            "ewddddc...dc",
            "edddddcdddc.",
            "eddddccb....",
            "ddddcccb....",
        ]),
        # A porthole.
        "defend": order((184, 209, 242), [
            "..eeeddd..",
            ".eedbbdcc.",
            "eedaaaadcc",
            "edaawvaadc",
            "ebawvaaabc",
            "ebavaaaabb",
            "edaaaaaacb",
            "dddaaaaccb",
            ".dccbbccb.",
            "..ccbbbb..",
        ]),
        # An engine.
        "flee": order((255, 184, 77), [
            "eeee....dd..",
            "edvdd...dd..",
            "edvddddddddc",
            "edddeddddddc",
            "eddddddddddc",
            "cccccccccccb",
            ".aea.aea.aea",
            ".aaa.aaa.aaa",
        ]),
    },
}


VELVET = [(48, 14, 26), (80, 22, 38), (120, 36, 54), (170, 66, 82), (216, 132, 142)]
LACE = [(126, 84, 62), (180, 134, 98), (224, 186, 146), (246, 224, 196), (255, 250, 238)]


def velvet_frame():
    def tone(x, y):
        fold = abs(abs(x - 10) + abs(y - 10) - 10)
        if min(math.hypot(x - 10, y), math.hypot(x - 10, y - 20), math.hypot(x, y - 10), math.hypot(x - 20, y - 10)) < 1.5:
            return 0.34
        inside = abs(x - 10) + abs(y - 10) < 10
        return -0.34 if fold < 0.6 else 0.1 if fold < 2.6 and (x + y < 20) == inside else 0.0
    px = boards((50, 16, 28), (206, 110, 124), tone, 111)
    for i, (tl, br) in enumerate([(INK, INK), (LACE[3], LACE[0]), *[(VELVET[1], VELVET[1])] * 6, (LACE[2], LACE[0]), (INK, INK), ((30, 8, 16), (88, 32, 48))]):
        ring(px, i, tl, br)
    band(px, 2, [
        "cccccccccccccccccccc",
        "wcwwccwwcwwcwwccwwcw",
        "wc..ww..cwwc..ww..cw",
        ".wc.cc.cw..wc.cc.cw.",
        "..wwccww....wwccww..",
        "....ww........ww....",
    ], {"w": LACE[3], "c": LACE[2]})
    corners(px, [
        "IIIIIIIIIIIII",
        "IggggggggggoI",
        "IgvvvvvvvvvoI",
        "IgvhhvvhhvvoI",
        "IghwhhhhhhvoI",
        "IghhhhhhhrvoI",
        "IghhhhhhrrvoI",
        "IgvhhhhrrvvoI",
        "IgvvhhrrvvvoI",
        "IgvvvhrvvvvoI",
        "IgvvvvvvvvvoI",
        "IoooooooooooI",
        "IIIIIIIIIIIII",
    ], {"I": INK, "g": LACE[3], "o": LACE[1], "v": VELVET[0], "h": (222, 74, 98), "r": (150, 36, 62), "w": (255, 206, 212)}, upright=True)
    return px


SALON = {
    "skins": skins(velvet_frame, lambda: page((244, 226, 214), (214, 162, 156), (138, 56, 70), [0.62, 0.32, 0.18, 0.08], 112), VELVET, LACE, (158, 48, 78), (50, 16, 28), (250, 230, 218), (136, 52, 70)),
    "sample": lambda: sample((VELVET[0], (92, 62, 62)), LACE[1], LACE[4], LACE[2], lambda d, a: (a + d) % 6 == 0 or (a - d) % 6 == 0),
    "icons": {
        # A rose, thorns and all.
        "attack": order((255, 87, 71), [
            ".eedd.......",
            "eeddbdc.....",
            "edbddbc.....",
            "eddbbdcc....",
            "dbddddcb....",
            ".ccdccbm....",
            "..ccbb.mn...",
            ".....nn.mm..",
            ".....on.nmm.",
            ".........nm.",
            "..........nm",
        ]),
        # A mask.
        "skill": order((107, 158, 255), [
            "e..........d",
            "ee..eedd..dd",
            "eedddwwddddc",
            "edaaaddaaadc",
            "edaaaddaaacb",
            "eddaaddaaccb",
            ".dddd..dccb.",
            "..dd....cb..",
        ]),
        # A teapot.
        "item": order((97, 242, 133), [
            ".....ee.....",
            "...eeddcc...",
            "dd.edddddc..",
            ".ddeddddddcc",
            "..ddwddddc.c",
            "..edwddddc.c",
            "..edddddddc.",
            "...eddddcb..",
            "...ccccbb...",
        ]),
        # A cover for a dish.
        "defend": order((184, 209, 242), [
            ".....ee.....",
            ".....dd.....",
            "...eeeddd...",
            "..eewdddcc..",
            ".eewddddddc.",
            ".ewdddddddc.",
            "eedddddddccb",
            "eddddddddccb",
            "bbbbbbbbbbbb",
            ".eeddddddcc.",
        ]),
        # A slipper.
        "flee": order((255, 184, 77), [
            "dd..........",
            "edd.........",
            "eddd........",
            "cdddd.......",
            "c.eddddd....",
            "c..eddddddd.",
            "c...ccdddddd",
            "c.....cccccb",
        ]),
    },
}


LOOKS = {
    "drowned_temple": {
        "skins": DROWNED_SKINS,
        "sample": lambda: sample((STONE[0], STONE[1]), GREEN[2], GREEN[4], GREEN[2], lambda d, a: (d + 1 + a // 3) % 2),
        "icons": {"attack": drowned_attack, "skill": drowned_skill, "item": drowned_item, "defend": drowned_defend, "flee": drowned_flee},
    },
    "overgrown_ruin": RUIN,
    "buried_tomb": TOMB,
    "ice_cave": COLD,
    "lava_cave": FORGE,
    "swamp": MIRE,
    "hollow_tree": TREE,
    "bone_hive": HIVE,
    "panopticon": WATCH,
    "machine_works": WORKS,
    "velvet_hall": SALON,
}

"""The looks earned from the major bosses: Termina, Nestiph, Slake and Ometus of the Still Point, and
the All-Father. Made as `menu_looks.py` makes the rest, with the boss's own face at every corner.
"""
import math

from menu_looks import band, boards, corners, page, plates, skins
from menu_paint import BONE, INK, blank, mix, order, ring, sample

STEEL = [(22, 26, 40), (38, 48, 68), (62, 82, 104), (104, 136, 152), (168, 204, 210)]
BRASS = [(96, 58, 24), (158, 104, 36), (214, 158, 58), (248, 208, 108), (255, 244, 190)]
SPARK = [(30, 92, 150), (74, 190, 236), (206, 250, 255)]


def termina_frame():
    def tone(x, y):
        course, down = y // 10, y % 10
        along = (x + 10 * course) % 20
        if down == 0 or along == 0:
            return -0.5
        if down in (2, 8) and along % 5 == 2:
            return 0.42
        return 0.12 if down == 1 or along == 1 else 0.0
    px = boards((25, 30, 45), (128, 164, 186), tone, 121)
    for i, (tl, br) in enumerate([(INK, INK), (BRASS[3], BRASS[1]), *[(STEEL[0], STEEL[0])] * 6, (BRASS[2], BRASS[0]), (INK, INK), ((14, 17, 28), (52, 66, 90))]):
        ring(px, i, tl, br)
    # Her line, with a signal lit beside every fourth sleeper.
    band(px, 2, [
        "kkkkkkkkkkkkkkkkkkkk",
        "llllllllllllllllllll",
        "ssskkssskkssskkcwckk",
        "tttkktttkktttkkccckk",
        "mmmmmmmmmmmmmmmmmmmm",
        "kkkkkkkkkkkkkkkkkkkk",
    ], {"k": (20, 22, 34), "l": STEEL[4], "m": STEEL[3], "s": (134, 84, 50), "t": (98, 58, 38), "c": SPARK[1], "w": SPARK[2]})
    corners(px, [
        "IIIIIIIIIIIIII",
        "IbhbbbbbbbbhbI",
        "IhhbbbbbbbbhhI",
        "IhjbbbggbbbjhI",
        "IhjjbgyygbjjhI",
        "IbhjjgccgjjhbI",
        "IbbhrgccgrhbbI",
        "IbbbrrggrrbbbI",
        "IbbbrwrrwrbbbI",
        "IbbbbreerbbbbI",
        "IbbbberrebbbbI",
        "IgbbbbeebbbbgI",
        "IyggbbbbbbggyI",
        "IIIIIIIIIIIIII",
    ], {"I": INK, "b": STEEL[1], "h": (142, 118, 132), "j": (92, 76, 98), "g": BRASS[2], "y": BRASS[4], "r": (206, 92, 48), "e": (138, 48, 32), "c": SPARK[1], "w": SPARK[2]}, upright=True)
    return px


TERMINA = {
    "skins": skins(termina_frame, lambda: page((228, 222, 206), (170, 164, 156), (92, 70, 44), [0.62, 0.32, 0.18, 0.08], 122), STEEL, BRASS, (164, 74, 38), (25, 30, 45), (238, 224, 184), (104, 68, 34)),
    "sample": lambda: sample((STEEL[0], (66, 46, 40)), BRASS[1], BRASS[4], BRASS[2], lambda d, a: a % 5 < 2),
    "icons": {
        # Lightning.
        "attack": order((255, 87, 71), [
            "....eeeed",
            "...eeddd.",
            "...eddd..",
            "..eddd...",
            "..edddeed",
            ".eddddddc",
            "....dddc.",
            "...dddc..",
            "..eddc...",
            "..ddc....",
            "..dc.....",
        ]),
        # Her helm, horns and all.
        "skill": order((107, 158, 255), [
            ".c.........c.",
            ".cc.......cc.",
            ".cdd.dgd.ddc.",
            "..cddghgddc..",
            "...ddghgdd...",
            "...dwdddwd...",
            "...dddddcc...",
            "....ddccc....",
            ".....ccb.....",
        ]),
        # A signalman's lamp.
        "item": order((97, 242, 133), [
            "...edc...",
            "..e...c..",
            ".eedddcc.",
            ".cbbbbbb.",
            ".deeeedc.",
            ".deewedc.",
            ".deeeedc.",
            ".cbbbbbb.",
            ".edddddc.",
            "eeddddccb",
        ]),
        # Her breastplate.
        "defend": order((184, 209, 242), [
            "ee......dc",
            "eed....ddc",
            "eeddeeddcc",
            ".eddddddc.",
            ".eddwwdcc.",
            ".eddwwdcb.",
            "..eddddc..",
            "..cbbbbc..",
            "..eddddc..",
            "...dccb...",
        ]),
        # A ticket for the way back.
        "flee": order((255, 184, 77), [
            "eeeeeddddddd",
            "eddbdddddddd",
            ".edbdbbbbdc.",
            ".ddbdddddcc.",
            "eddbdbbbdddc",
            "dddbdddddddc",
            "dccccccccccb",
        ]),
    },
}


ASHEN = [(34, 39, 37), (58, 67, 63), (94, 107, 101), (142, 157, 149), (198, 211, 201)]
CAP = [(110, 88, 58), (164, 138, 96), (214, 192, 146), (240, 226, 186), (255, 251, 230)]
VINE = [(40, 60, 14), (74, 108, 22), (122, 164, 34), (178, 214, 70), (236, 250, 170)]


def nestiph_frame():
    torn = plates(131, 9)

    def tone(x, y):
        which, crack = torn(x, y)
        # Threads of her, grown through everything.
        return 0.34 if crack < 0.7 else 0.12 if crack < 1.6 else -0.05 * (which % 3)
    px = boards((28, 34, 31), (136, 156, 142), tone, 131)
    for i, (tl, br) in enumerate([(INK, INK), (ASHEN[4], ASHEN[1]), *[(ASHEN[0], ASHEN[0])] * 6, (ASHEN[3], ASHEN[0]), (INK, INK), ((18, 22, 20), (58, 70, 62))]):
        ring(px, i, tl, br)
    band(px, 2, [
        "vvrvvvrrvvvvrvvvrrvv",
        "rvvlrrvvlrrvvvlrrvvr",
        ".r.s..v..r.vs..s..r.",
        "...s.lv....vs.lvl...",
        ".wwwww....wwww......",
        "ccwwwcc...ccwcc.....",
    ], {"r": (92, 66, 44), "v": VINE[1], "l": VINE[3], "s": CAP[2], "w": CAP[3], "c": CAP[1]})
    corners(px, [
        "IIIIIIIIIIIIII",
        "IbwwwbbbbwwwbI",
        "IwwwwwbbwwwwwI",
        "IccscbvvbcsccI",
        "IbbsbvvvvbsbbI",
        "IbbvvllllvvbbI",
        "IbbvlfffflvbbI",
        "IbbvfaffafvbbI",
        "IbbvlfffflvbbI",
        "IbbvvfddfvvbbI",
        "IbvbvbffbvbvbI",
        "IvlbbvbbvbblvI",
        "IbvbbbbbbbbvbI",
        "IIIIIIIIIIIIII",
    ], {"I": INK, "b": (38, 46, 42), "w": CAP[3], "c": CAP[1], "s": CAP[2], "v": VINE[1], "l": VINE[3], "f": (190, 204, 198), "a": (20, 26, 24), "d": (110, 124, 120)}, upright=True)
    return px


NESTIPH = {
    "skins": skins(nestiph_frame, lambda: page((238, 234, 216), (176, 186, 150), (84, 96, 62), [0.6, 0.3, 0.18, 0.08], 132), ASHEN, CAP, (92, 128, 32), (28, 34, 31), (242, 238, 212), (78, 92, 46)),
    "sample": lambda: sample((ASHEN[0], ASHEN[1]), CAP[1], CAP[4], ASHEN[4], lambda d, a: a % 7 < 3 and d in (2, 3)),
    "icons": {
        # One of her thorns.
        "attack": order((255, 87, 71), [
            "eeee........",
            "edddde......",
            "..eddddc....",
            "....ddddc...",
            ".....edddc..",
            "..m...dddc..",
            "...mm.dddc..",
            ".....nddcb..",
            "....eddcbn..",
            "...ddccb.no.",
            "....cbb.....",
        ]),
        # A mushroom letting go its spores.
        "skill": order((107, 158, 255), [
            "....eeedd....",
            "..eeeddddcc..",
            ".eewdddwddcc.",
            ".edddddddddc.",
            ".cbbbbbbbbbb.",
            ".....edc.....",
            "..e..edc..e..",
            ".....edc.....",
            "....eddcc....",
        ]),
        # A seed pod, split.
        "item": order((97, 242, 133), [
            "....n.....",
            "..ee.dc...",
            ".eed.ddc..",
            "eedbbdddc.",
            "eddbwbddc.",
            "eddbwbddcb",
            "edddbbdccb",
            ".edddddcb.",
            "..eddccb..",
            "...ccb....",
        ]),
        # A bud, shut tight.
        "defend": order((184, 209, 242), [
            "....ee....",
            "...eddc...",
            "..eedddc..",
            ".eedebddc.",
            ".edebddbc.",
            "eedebddbcc",
            "edddebdbcb",
            ".dddebccb.",
            "n.dccccb.n",
            ".nn.mm.nn.",
        ]),
        # A dandelion clock.
        "flee": order((255, 184, 77), [
            "..e.e.e.....",
            "e.ddedd.d...",
            ".eeddddd....",
            "eddewdddc...",
            ".edddddd....",
            "e.ddddd.cc..",
            "..d.d.c..cc.",
            "...........c",
        ]),
    },
}


WINE = [(40, 12, 34), (68, 20, 50), (104, 32, 68), (150, 58, 92), (204, 122, 146)]
RICH = [(120, 66, 14), (186, 112, 22), (238, 172, 44), (255, 218, 104), (255, 248, 196)]
GEM = [(120, 20, 96), (206, 48, 158), (255, 160, 226)]


def slake_frame():
    def tone(x, y):
        # Damask: one great leaf to every knot of the cloth.
        v = math.cos(math.pi * x / 10) + math.cos(math.pi * y / 10)
        return 0.24 if 0.36 < abs(v) < 0.68 else 0.30 if abs(v) > 1.93 else 0.10 if 1.30 < abs(v) < 1.60 else 0.0
    px = boards((40, 12, 34), (224, 150, 92), tone, 141)
    for i, (tl, br) in enumerate([(INK, INK), (RICH[4], RICH[1]), *[(WINE[0], WINE[0])] * 6, (RICH[3], RICH[1]), (INK, INK), ((24, 6, 20), (92, 34, 58))]):
        ring(px, i, tl, br)
    band(px, 2, [
        "yyyyyyyyyyyyyyyyyyyy",
        "oggoogggoogggoogggoo",
        "yppyg......gyppyg...",
        "ypdy.gy..yg.ypdy.gyy",
        ".yy....yy....yy.....",
        ".w......w....w......",
    ], {"y": RICH[2], "g": RICH[3], "o": RICH[1], "p": GEM[1], "d": GEM[0], "w": (255, 246, 232)})
    corners(px, [
        "IIIIIIIIIIIIII",
        "IbybbbbbbbbybI",
        "IyybbbyybbbyyI",
        "IyobybppbyboyI",
        "IoyyyyppyyyyoI",
        "IbogygyygygobI",
        "IbbyqyyyyqybbI",
        "IbbkffffffkbbI",
        "IbbkfaffafkbbI",
        "IbbkfffsffkbbI",
        "IbbbkkskkkbbbI",
        "IybbbkkkkbbbyI",
        "IyybbbkkbbbyyI",
        "IIIIIIIIIIIIII",
    ], {"I": INK, "b": WINE[1], "y": RICH[2], "g": RICH[4], "o": RICH[1], "p": GEM[1], "q": GEM[2], "k": (34, 26, 44), "f": (238, 182, 150), "s": (184, 112, 92), "a": (70, 30, 16)}, upright=True)
    return px


SLAKE = {
    "skins": skins(slake_frame, lambda: page((250, 236, 206), (226, 180, 112), (128, 60, 60), [0.62, 0.32, 0.18, 0.08], 142), WINE, RICH, (168, 108, 24), (40, 12, 34), (255, 238, 196), (122, 52, 54)),
    "sample": lambda: sample((WINE[0], WINE[1]), RICH[2], RICH[4], RICH[3], lambda d, a: a % 6 == 0 or (a % 6 in (1, 5) and d == 3)),
    "icons": {
        # A carving knife.
        "attack": order((255, 87, 71), [
            "ee..........",
            "edde........",
            "edddde......",
            ".edddddc....",
            "..cddddd....",
            "...ccdddd...",
            ".....ccdg...",
            ".......ghg..",
            "........gij.",
            ".........ii.",
        ]),
        # His crown.
        "skill": order((107, 158, 255), [
            "......e......",
            ".e...ede...d.",
            ".ed..ddd..dc.",
            ".edd.ddc.ddc.",
            ".eddedddcddc.",
            ".edddddddddc.",
            "..dwddwddwc..",
            "..edddddddc..",
            "..cccccccbb..",
        ]),
        # An apple off his table.
        "item": order((97, 242, 133), [
            "....i.nn..",
            "....inno..",
            "..edi.dd..",
            ".eeddcddc.",
            "eewddddddc",
            "ewwdddddcc",
            "eddddddddc",
            "eddddddccb",
            ".ddddddcb.",
            "..dcc.cb..",
        ]),
        # A cask.
        "defend": order((184, 209, 242), [
            "..eeeddc..",
            ".bbbbbbbb.",
            ".edbddbdc.",
            "eedbddbdcc",
            "eedbddbdcc",
            "eedbddbdcb",
            "eedbddbdcb",
            ".edbddbdc.",
            ".bbbbbbbb.",
            "..dddccb..",
        ]),
        # A chair pushed back.
        "flee": order((255, 184, 77), [
            "ed.......",
            "edc......",
            "edc......",
            "edc......",
            "eddddddd.",
            "eddddddcc",
            "dcccccccb",
            "dc.....cb",
            "c.......b",
        ]),
    },
}


VOID = [(16, 16, 25), (31, 32, 46), (53, 56, 74), (89, 95, 114), (143, 153, 168)]
SKULL = [(84, 74, 62), (132, 120, 98), (182, 170, 142), (220, 212, 186), (250, 248, 230)]
TEAR = [(42, 104, 122), (112, 214, 222), (226, 255, 252)]


def ometus_frame():
    def tone(x, y):
        # Rings that no longer meet, and what is left of the stars.
        d, a = math.hypot(x - 10, y - 10), math.degrees(math.atan2(y - 10, x - 10)) % 360
        if (x, y) in ((1, 2), (18, 15), (3, 17)):
            return 0.55
        if abs(d - 8.2) < 0.6 and not 200 < a < 262:
            return 0.24
        if abs(d - 4.6) < 0.6 and not 20 < a < 110:
            return 0.17
        return 0.32 if d < 0.8 else 0.0
    px = boards((15, 15, 24), (150, 176, 196), tone, 151)
    for i, (tl, br) in enumerate([(INK, INK), (SKULL[4], SKULL[1]), *[(VOID[0], VOID[0])] * 6, (SKULL[3], SKULL[0]), (INK, INK), ((8, 8, 14), (48, 52, 70))]):
        ring(px, i, tl, br)
    # Chain, and here and there a link with the light coming through it.
    band(px, 2, [
        "....................",
        ".lllll.....lllll....",
        "l.....h...l.....t...",
        "hh...llllhhh...wtlth",
        "h.....m...h.....t...",
        ".hhhhm.....hhhhm....",
    ], {"l": VOID[4], "h": VOID[3], "m": VOID[2], "t": TEAR[1], "w": TEAR[2]})
    corners(px, [
        "IIIIIIIIIIIIII",
        "IhbbbbbbbbbbhI",
        "IhjbbbbbbbbjhI",
        "IhjhbwwwwbhjhI",
        "IbhjowggwojhbI",
        "IbbhwwggwwhbbI",
        "IbbbwwwwwwbbbI",
        "IbbbtTwwTtbbbI",
        "IbbbwtwwtwbbbI",
        "IbbbstddtsbbbI",
        "IbbbbtwwtbbbbI",
        "IbbbbtdwtbbbbI",
        "IbbbbtbbtbbbbI",
        "IIIIIIIIIIIIII",
    ], {"I": INK, "b": VOID[0], "h": VOID[3], "j": VOID[2], "w": SKULL[3], "s": SKULL[1], "d": (30, 24, 28), "g": (226, 172, 74), "o": (184, 128, 44), "t": TEAR[1], "T": TEAR[2]}, upright=True)
    return px


OMETUS = {
    "skins": skins(ometus_frame, lambda: page((226, 224, 212), (150, 164, 172), (54, 56, 72), [0.66, 0.36, 0.2, 0.08], 152), VOID, SKULL, (48, 104, 120), (15, 15, 24), (232, 232, 216), (58, 60, 78)),
    "sample": lambda: sample((VOID[0], VOID[1]), SKULL[1], SKULL[4], SKULL[3], lambda d, a: a % 8 == 0 or (a % 8 == 2 and a % 24 > 7)),
    "icons": {
        # A scythe of bone.
        "attack": order((255, 87, 71), [
            ".....eeeee..",
            "..eeddddddg.",
            ".eddddcc.gh.",
            "edddc...gh..",
            "edc....gh...",
            "ec....gh....",
            "c....gh.....",
            "....gh......",
            "...gh.......",
            "...f........",
        ], BONE),
        # An hourglass.
        "skill": order((107, 158, 255), [
            "eeeeddddc",
            ".eaaaaac.",
            "..eaaac..",
            "...ewc...",
            "...dwc...",
            "..dawac..",
            ".dawwwac.",
            ".dwwwwwc.",
            "eeeddddcc",
        ]),
        # One of his tears.
        "item": order((97, 242, 133), [
            "....e.....",
            "....ed....",
            "...edd....",
            "..eeddc...",
            "..ewddcc..",
            ".eewdddcc.",
            ".ewdddddc.",
            ".edddddcb.",
            "..ddddcb..",
            "...ccbb...",
        ]),
        # A skull.
        "defend": order((184, 209, 242), [
            "..eeeddd..",
            ".eedddddc.",
            "eeddddddcc",
            "edddddddcc",
            "eaaddaadcb",
            "eaaddaadcb",
            ".dddaadcb.",
            ".eddddddc.",
            "..dadadc..",
            "..cacacb..",
        ]),
        # The hour, taken back.
        "flee": order((255, 184, 77), [
            "e..eddc...",
            "eeddddddc.",
            "eeddc..ddc",
            "eeed....dc",
            "........dc",
            "........cc",
            ".dd....dcb",
            "..dddddcb.",
            "...ccccb..",
        ]),
    },
}


TILE = 20
GOO = [(24, 38, 54), (44, 74, 98), (74, 122, 142), (112, 176, 184), (178, 234, 230)]
BLOBS = {
    "r": [(134, 48, 60), (222, 96, 92), (255, 196, 180)],
    "o": [(158, 92, 28), (240, 172, 58), (255, 236, 176)],
    "g": [(40, 100, 44), (92, 180, 70), (206, 246, 176)],
    "b": [(50, 74, 140), (92, 134, 208), (196, 222, 255)],
    "v": [(98, 52, 134), (182, 106, 216), (240, 204, 255)],
}


def blob(px, cx, cy, r, hue, k=1.0):
    """One of the slimes in him: lit from the upper left, and sunk in the goo all round."""
    deep, skin, light = BLOBS[hue]
    for y in range(int(cy - r) - 1, int(cy + r) + 2):
        for x in range(int(cx - r) - 1, int(cx + r) + 2):
            u, v = (x + 0.5 - cx) / r, (y + 0.5 - cy) / r
            if math.hypot(u, v) > 1 or not (0 <= y < len(px) and 0 <= x < len(px[0])):
                continue
            c = light if math.hypot(u + 0.36, v + 0.40) < 0.30 else deep if u * 0.5 + v > 0.52 else skin
            px[y][x] = mix(px[y][x], c, k)


def father_frame():
    w = 48
    px = blank(w, w, (19, 29, 41))
    for tx in range(-1, 3):
        for ty in range(-1, 3):
            for cx, cy, r, hue in [(5, 6, 3.6, "b"), (15, 12, 4.4, "g"), (13, 2, 2.4, "v"), (5, 16, 2.6, "o")]:
                blob(px, 14 + tx * TILE + cx, 14 + ty * TILE + cy, r, hue, 0.13)
    # Goo right round, fat at the bottom, running off the top edge and thin down the sides.
    drip = [0, 0, 1, 4, 5, 5, 4, 1, 0, 0, 1, 2, 2, 1, 0, 0, 1, 1, 0, 0]
    swell = [0, 1, 1, 2, 2, 2, 1, 1, 0, 0, 0, 1, 2, 2, 1, 1, 0, 0, 0, 0]
    ragged = [0, 0, 1, 1, 1, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 1, 1, 0, 0]
    for a in range(w):
        i = (a - 14) % TILE
        for side, more in enumerate((drip, ragged, swell, ragged)):
            for d in range(8 + more[i]):
                last = d == 7 + more[i]
                c = INK if d == 0 else GOO[4] if d == 1 and side in (0, 3) else GOO[3] if d == 1 else GOO[3] if last and side in (1, 2) else GOO[1] if last else GOO[2]
                y, x = [(d, a), (a, w - 1 - d), (w - 1 - d, a), (a, d)][side]
                if min(x, y, w - 1 - x, w - 1 - y) == d:
                    px[y][x] = c
    for d in range(6, 11):
        px[d][18] = GOO[3 if d > 8 else 4]
    for hues, at in [("rov", lambda a, d: (14 + a, d)), ("gbr", lambda a, d: (14 + a, w - d)), ("vgo", lambda a, d: (d, 14 + a)), ("brg", lambda a, d: (w - d, 14 + a))]:
        for a, r, hue in zip((2.5, 9, 14.5), (2.5, 2.0, 2.5), hues):
            blob(px, *at(a, 4.5 if r > 2 else 5), r, hue)
    tones = {"I": INK, "k": (19, 29, 41), "d": GOO[1], "m": GOO[2], "l": GOO[3], "p": GOO[4], "e": (14, 16, 34)}
    tones |= {"r": BLOBS["r"][1], "R": BLOBS["r"][2], "o": BLOBS["o"][1], "g": BLOBS["g"][1], "G": BLOBS["g"][2], "v": BLOBS["v"][1], "V": BLOBS["v"][2]}
    corners(px, [
        "IIIIIIIIIIIIII",
        "IkkkkkIIIkIIII",
        "IkkkIIpplIgGgI",
        "IkkIpplllmIggI",
        "IkIppVlrRllIkI",
        "IkIplvlrrllmII",
        "IIpllllllllldI",
        "IIppplllppplmI",
        "IplIeplpIepmdI",
        "IplIeplpIepmdI",
        "IplllppppllmdI",
        "IpllpIIIIplmdI",
        "IlmpIdmmdIpmdI",
        "IIIIIIIIIIIIII",
    ], tones, upright=True)
    return px


FATHER = {
    "skins": skins(father_frame, lambda: page((226, 238, 234), (164, 198, 196), (54, 92, 106), [0.6, 0.3, 0.18, 0.08], 162), GOO, GOO, (150, 82, 184), (19, 29, 41), (232, 244, 240), (50, 86, 100)),
    "sample": lambda: sample((GOO[1], (34, 56, 76)), GOO[3], GOO[4], GOO[3], lambda d, a: a % 9 in (0, 8) or (a % 9 in (4, 5) and d == 3)),
    "icons": {
        # One of them, thrown.
        "attack": order((255, 87, 71), [
            "e...........",
            "dee..e......",
            ".ddeeeee....",
            "...eewwddd..",
            ".edewwddddc.",
            "..ddwdddddc.",
            "e..eddaddadc",
            "dd.dddaddadc",
            "..dcdddddddc",
            "....cddddcc.",
            ".....ccccc..",
        ]),
        # What grows on him, and what jumps off it.
        "skill": order((107, 158, 255), [
            "e....eeed...",
            ".e..ewwddd.e",
            "...ewwddddc.",
            "...eddddddc.",
            "ee.eddddddc.",
            "...cddddcc.e",
            ".e..cccccb..",
            "e....dc.....",
            ".....dc.....",
            "....ddcc....",
            "..eddddccc..",
            ".cccccccccb.",
        ]),
        # A small one, minding its own business.
        "item": order((97, 242, 133), [
            "....ed....",
            "...eddc...",
            "..ewdddc..",
            ".eewddddc.",
            ".eddddddc.",
            "eddaddaddc",
            "eddaddadcb",
            "edddddddcb",
            "dddddddccb",
            ".ccccccbb.",
        ]),
        # His face, which nothing gets through.
        "defend": order((184, 209, 242), [
            "...eeeed...",
            "..ewwdddd..",
            ".ewddddddc.",
            ".edddddddc.",
            "eeeddddeedc",
            "edaaddeaadc",
            "edaaddeaacc",
            "eddeeeeddcc",
            "edeaaaaecc.",
            "dce.ddc.ecb",
            "dc..dc...cb",
            ".c...c....b",
        ]),
        # The one that crawls away.
        "flee": order((255, 184, 77), [
            ".......eed..",
            "......ewddc.",
            ".....edddddc",
            ".....ddddadc",
            ".d.ddddddddc",
            "dd.dcccccccb",
        ]),
    },
}


BOSS_LOOKS = {"termina": TERMINA, "nestiph": NESTIPH, "slake": SLAKE, "ometus": OMETUS, "allfather": FATHER}

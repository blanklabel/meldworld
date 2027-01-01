#!/usr/bin/env python3
"""Draw the menus' frames and one picture per item, in the town's grain.

    python3 client/scripts/make_menu_art.py

Writes `assets/ui/<skin>.png` (nine-slice frames, `glass::Skin`), `assets/ui/items.png` (a sheet of
24-pixel pictures) and `assets/ui/items.txt` (whose picture each cell is, in order). A style a
player can earn (`meld_proto::styles`) has its own frames in `assets/ui/<style>/`, and every style
has `sample.png`: its wheel and its rings, small, for the menu's Look page. Those styles are in
`menu_looks.py`, and the major bosses' in `menu_boss_looks.py`.
"""
import math
import pathlib
import random
import sys

sys.dont_write_bytecode = True
from menu_boss_looks import BOSS_LOOKS
from menu_looks import LOOKS as FLOOR_LOOKS
from menu_paint import BONE, CORK, GLASS, GOLD, HAFT, HIDE, INK, LEAF, N, STEEL, Pic, blank, boxed, mix, order, ramp, ring, sample, save

LOOKS = FLOOR_LOOKS | BOSS_LOOKS
OUT = pathlib.Path(__file__).resolve().parents[1] / "crates/meld-client/assets/ui"
ACROSS = 12


# ------------------------------------------------------------------ frames --
WOOD = [(48, 31, 28), (74, 49, 37), (100, 68, 46), (128, 90, 58), (158, 116, 74)]
BRASS = [(74, 48, 28), (124, 84, 40), (176, 128, 60), (222, 176, 96), (252, 226, 158)]
DARK = (37, 27, 33)


def frame():
    r = random.Random(4)
    w = 48
    px = blank(w, w, DARK)
    for y in range(w):
        for x in range(w):
            seam = (y - 12) % 12
            v = 0.0 if seam else -0.35
            v += 0.10 if seam == 1 else 0.0
            v += r.choice([0, 0, 0, 0.05, -0.06])
            px[y][x] = mix(DARK, (0, 0, 0) if v < 0 else (150, 110, 100), abs(v))
    for i, (tl, br) in enumerate([(INK, INK), (WOOD[4], WOOD[1]), (WOOD[3], WOOD[2]), (WOOD[2], WOOD[2]), (WOOD[2], WOOD[3]), (WOOD[1], WOOD[1]), (INK, INK), ((26, 18, 24), (52, 38, 44))]):
        ring(px, i, tl, br)
    for k in range(80):
        side, a, d = r.randrange(4), r.randrange(12, w - 12), r.choice([2, 3, 4])
        x, y = [(a, d), (a, w - 1 - d), (d, a), (w - 1 - d, a)][side]
        px[y][x] = WOOD[r.choice([1, 1, 3])]
    for cx, cy in [(0, 0), (1, 0), (0, 1), (1, 1)]:
        for y in range(11):
            for x in range(11):
                if x + y > 14 or (x > 6 and y > 6):
                    continue
                X, Y = (w - 1 - x if cx else x), (w - 1 - y if cy else y)
                edge = x == 0 or y == 0 or x + y == 14 or (x == 6 and y >= 7) or (y == 6 and x >= 7) or x == 10 or y == 10
                lit = BRASS[3] if (x == 1 or y == 1) and not (cx or cy) else BRASS[2]
                if cx and cy:
                    lit = BRASS[1]
                px[Y][X] = INK if edge else lit
        X, Y = (w - 1 - 4 if cx else 3), (w - 1 - 4 if cy else 3)
        px[Y][X], px[Y][X + 1], px[Y + 1][X], px[Y + 1][X + 1] = BRASS[4], BRASS[3], BRASS[3], BRASS[0]
    return px


def paper():
    r = random.Random(9)
    w, base = 40, (224, 203, 160)
    px = blank(w, w, base)
    for y in range(w):
        for x in range(w):
            px[y][x] = mix(base, r.choice([(150, 112, 70), (250, 238, 206)]), r.choice([0, 0, 0, 0.05, 0.09]))
    for i, k in enumerate([0.62, 0.30, 0.16, 0.08]):
        c = mix(base, (120, 78, 44), k)
        ring(px, i, c, mix(c, (90, 54, 34), 0.18))
    for a in range(10, w - 10):
        for y, x in [(0, a), (w - 1, a), (a, 0), (a, w - 1)]:
            if r.random() < 0.16:
                px[y][x] = None
    for i in range(3):
        for j in range(3 - i):
            for y, x in [(i, j), (i, w - 1 - j), (w - 1 - i, j), (w - 1 - i, w - 1 - j)]:
                px[y][x] = None
    return px


SKINS = {
    "frame": frame,
    "plate": lambda: boxed(12, (28, 20, 26), [((14, 9, 13), (62, 45, 46)), ((21, 14, 19), (34, 25, 31))], 0.04, 2),
    "button": lambda: boxed(14, WOOD[1], [(INK, INK), (WOOD[3], WOOD[0]), (WOOD[2], WOOD[1])], 0.05, 3),
    "button_on": lambda: boxed(14, (122, 78, 38), [(BRASS[4], BRASS[3]), (INK, INK), (BRASS[2], (92, 56, 30))], 0.05, 3),
    "slot": lambda: boxed(14, (24, 17, 23), [(INK, INK), (WOOD[3], WOOD[2]), (WOOD[1], WOOD[1]), ((10, 6, 10), (42, 31, 37))], 0.05, 5),
    "slot_on": lambda: boxed(14, (92, 58, 36), [(BRASS[4], BRASS[4]), (BRASS[3], BRASS[2]), (INK, INK), ((66, 40, 28), (134, 88, 48))], 0.05, 5),
    "paper": paper,
    "tag": lambda: boxed(8, (238, 214, 156), [((96, 62, 36), (96, 62, 36)), ((252, 238, 196), (206, 172, 114))]),
    "sign": lambda: boxed(20, WOOD[1], [(INK, INK), (BRASS[3], BRASS[1]), (INK, INK), (WOOD[3], WOOD[0]), (WOOD[2], WOOD[1])], 0.06, 7, 2),
}


# ------------------------------------------------------------------- items --
def flask(c):
    def d(p):
        p.poly([(10, 4), (14, 4), (14, 10), (10, 10)], GLASS)
        p.poly([(9.5, 2), (14.5, 2), (14.5, 5), (9.5, 5)], CORK)
        p.ball(12, 15, 7.5, 7, GLASS, False)
        for y in range(13, 22):
            for x in range(N):
                if p.px[y][x] and math.hypot(x + 0.5 - 12, (y + 0.5 - 15) * 1.07) < 6.4:
                    t = ramp(c)
                    p.px[y][x] = t[4] if y == 13 else t[3] if x < 10 else t[2] if x < 15 else t[1]
        p.line(8, 12, 7, 15, 1.4, (246, 252, 250))
    return d


def vial(c):
    def d(p):
        p.poly([(9, 2), (15, 2), (15, 5), (9, 5)], CORK)
        p.poly([(9, 5), (15, 5), (16, 8), (16, 21), (8, 21), (8, 8)], GLASS)
        p.poly([(9, 10), (15, 10), (15, 20), (9, 20)], c)
        p.line(10, 11, 10, 17, 1.2, ramp(c)[4])
    return d


def jar(c):
    def d(p):
        p.poly([(5, 10), (19, 10), (20, 13), (19, 21), (5, 21), (4, 13)], (206, 190, 164))
        p.poly([(5, 14), (19, 14), (19, 18), (5, 18)], c)
        p.poly([(4, 6), (20, 6), (20, 10), (4, 10)], c)
        p.poly([(10, 3), (14, 3), (14, 6), (10, 6)], c)
    return d


def ingot(c):
    def d(p):
        p.poly([(3, 19), (6, 13), (15, 13), (14, 19)], c)
        p.poly([(14, 19), (15, 13), (21, 13), (21, 19)], ramp(c)[1])
        p.poly([(7, 13), (9, 8), (18, 8), (17, 13)], c, -0.2)
        p.line(9, 10, 15, 10, 1.4, ramp(c)[4])
    return d


def scroll(p):
    p.poly([(6, 5), (18, 5), (18, 19), (6, 19)], (232, 212, 168))
    for y in (8, 13, 15):
        p.line(8, y + 0.5, 16, y + 0.5, 1, (150, 112, 74))
    p.poly([(4, 3), (20, 3), (20, 6), (4, 6)], (206, 178, 126))
    p.poly([(4, 18), (20, 18), (20, 21), (4, 21)], (206, 178, 126))
    p.ball(12, 11, 3, 3, (92, 196, 222))


def book(p):
    p.poly([(4, 4), (18, 3), (20, 5), (20, 20), (6, 21), (4, 19)], (108, 70, 150))
    p.poly([(6, 19), (20, 18), (20, 20), (6, 21)], (236, 222, 186))
    p.poly([(9, 7), (15, 7), (15, 13), (9, 13)], GOLD)
    p.ball(12, 10, 1.8, 1.8, (150, 230, 240))


def bomb(p):
    p.ball(11, 15, 7.5, 7, (176, 86, 54))
    p.poly([(7, 7), (15, 7), (15, 10), (7, 10)], (132, 62, 44))
    p.line(12, 7, 17, 3, 1.6, (206, 178, 126))
    p.ball(18, 3.5, 2.6, 2.6, (255, 176, 60))


def axe(p):
    p.line(7, 21, 15, 4, 2.4, HAFT)
    p.poly([(13, 3), (20, 2), (22, 7), (20, 13), (15, 10), (11, 8)], STEEL)


def dart(p):
    p.line(4, 20, 17, 7, 1.8, HAFT)
    p.poly([(15, 6), (21, 3), (18, 9)], STEEL)
    p.ball(13, 11, 2.6, 2.6, (110, 112, 126))
    p.poly([(2, 18), (6, 16), (8, 18), (6, 22)], (196, 72, 60))


def caltrops(p):
    for x, y in [(8, 9), (16, 11), (10, 17)]:
        for a in (200, 320, 80):
            r = math.radians(a)
            p.line(x, y, x + math.cos(r) * 6, y + math.sin(r) * 6, 2, STEEL)


def sword(p):
    p.poly([(20, 2), (22, 4), (10, 17), (7, 14)], (196, 206, 222))
    p.line(20, 4, 10, 14, 1, (245, 248, 252))
    p.line(4, 11, 13, 20, 2.6, GOLD)
    p.line(7, 17, 3, 21, 2.6, HAFT)
    p.ball(3, 21, 1.8, 1.8, GOLD)


def dagger(p):
    p.poly([(19, 3), (20, 5), (12, 15), (9, 12)], (196, 206, 222))
    p.line(7, 11, 13, 17, 2.4, GOLD)
    p.line(9, 15, 5, 19, 2.8, (104, 54, 62))


def spear(p):
    p.line(3, 21, 17, 7, 2, HAFT)
    p.poly([(14, 8), (16, 4), (22, 2), (20, 8), (16, 10)], (196, 206, 222))
    p.line(13, 8, 16, 11, 2, (196, 72, 60))


def staff(p):
    p.line(5, 22, 14, 9, 2.4, HAFT)
    p.loop(16, 7, 5, 2, HAFT, 110, 420)
    p.ball(16, 7, 2.8, 2.8, (112, 222, 170))


def cond_journey(p):
    p.line(4, 21, 10, 17, 2, HIDE)
    p.line(12, 15, 16, 12, 1.8, HIDE)
    p.line(18, 9, 19, 5, 1.6, HIDE)
    p.poly([(16, 2), (23, 4), (16, 7)], (196, 72, 60))
    p.line(16, 2, 16, 11, 1.4, HAFT)
    p.poly([(2, 17), (3, 10), (9, 10), (10, 17)], (72, 104, 162))
    p.ball(6, 6.5, 3.4, 3.6, (226, 174, 132), False)


def cond_carry(p):
    bag(p)
    p.line(4, 4, 20, 21, 2.8, (206, 52, 48))
    p.line(20, 4, 4, 21, 2.8, (206, 52, 48))


def cond_not_naive(p):
    p.poly([(2, 3), (7, 5), (12, 4), (17, 5), (22, 3), (21, 13), (16, 21), (8, 21), (3, 13)], (84, 62, 108))
    p.poly([(5, 9), (11, 12), (6, 14)], (252, 214, 84))
    p.poly([(19, 9), (13, 12), (18, 14)], (252, 214, 84))
    for x in (9, 12, 15):
        p.poly([(x - 1.4, 16), (x + 1.4, 16), (x, 20)], BONE)


def cond_only_reds(p):
    p.poly([(12, 2), (21, 9), (12, 22), (3, 9)], (206, 40, 46))
    p.poly([(12, 5), (17, 9), (12, 17), (7, 9)], (246, 104, 92))
    p.line(9, 8, 12, 6, 1.4, (255, 226, 214))


def globe(p):
    p.poly([(7, 21), (17, 21), (15, 17), (9, 17)], GOLD)
    p.ball(12, 11, 7.5, 7.5, (128, 92, 210))
    p.ball(12, 11, 3, 3, (206, 170, 250))


def gauntlet(p):
    p.poly([(7, 13), (17, 13), (19, 21), (5, 21)], HIDE)
    p.poly([(5, 6), (18, 5), (19, 13), (6, 14)], STEEL)
    for x in (8, 11.5, 15):
        p.line(x, 5, x, 11, 1, (92, 100, 122))
    p.poly([(3, 9), (6, 8), (8, 13), (5, 14)], STEEL)


def parry(p):
    p.poly([(15, 2), (18, 3), (13, 15), (10, 14)], (196, 206, 222))
    p.loop(9, 17, 5, 2, GOLD, 180, 380)
    p.line(10, 15, 6, 21, 2.8, (62, 74, 104))


def bow(p):
    p.loop(8, 12, 10.5, 2.2, (150, 96, 54), -72, 72)
    p.line(11, 2.5, 11, 21.5, 0.9, (226, 218, 200))
    p.line(3, 12, 20, 12, 1.4, (206, 178, 126))
    p.poly([(19, 9), (23, 12), (19, 15)], STEEL)


def whip(p):
    p.line(4, 21, 9, 15, 3, HAFT)
    p.loop(13, 11, 6.5, 2, (128, 66, 52), 120, 440)
    p.loop(14, 11, 3, 1.4, (128, 66, 52), 0, 300)


def sling(p):
    p.line(4, 3, 11, 15, 1.4, HIDE)
    p.line(20, 3, 13, 15, 1.4, HIDE)
    p.ball(12, 17, 5.5, 3.6, HIDE, False)
    p.ball(12, 15.5, 3.4, 3.2, (150, 150, 160))


def hammer(p):
    p.line(6, 21, 14, 8, 2.6, HAFT)
    p.poly([(8, 5), (13, 1), (22, 9), (18, 14)], STEEL)


def shield(p):
    p.poly([(3, 4), (12, 2), (21, 4), (20, 13), (12, 22), (4, 13)], STEEL)
    p.poly([(6, 6), (12, 5), (18, 6), (17, 12), (12, 18), (7, 12)], (72, 104, 162))
    p.line(12, 5, 12, 18, 2, GOLD)
    p.line(7, 9.5, 17, 9.5, 2, GOLD)


def helm(p):
    p.poly([(4, 12), (6, 6), (12, 3), (18, 6), (20, 12), (20, 20), (15, 20), (14, 13), (10, 13), (9, 20), (4, 20)], STEEL)
    p.poly([(10, 14), (14, 14), (14, 20), (10, 20)], (30, 22, 32))
    p.line(12, 2, 12, 11, 2, (196, 72, 60))


def plate(p):
    p.poly([(3, 4), (9, 3), (12, 6), (15, 3), (21, 4), (20, 11), (18, 12), (18, 21), (6, 21), (6, 12), (4, 11)], STEEL)
    p.line(12, 7, 12, 20, 1, (92, 100, 122))
    p.line(7, 15, 17, 15, 1.6, GOLD)


def robe(p):
    p.poly([(8, 3), (16, 3), (21, 9), (18, 12), (16, 10), (19, 21), (5, 21), (8, 10), (6, 12), (3, 9)], (108, 78, 156))
    p.poly([(10, 3), (14, 3), (13, 21), (11, 21)], (218, 190, 130))
    p.line(8, 13, 16, 13, 2, GOLD)


def boots(p):
    p.poly([(4, 3), (10, 3), (10, 14), (13, 17), (13, 20), (3, 20), (4, 14)], HIDE)
    p.poly([(13, 4), (19, 4), (19, 15), (22, 18), (22, 21), (12, 21), (13, 15)], HIDE)
    p.line(4, 6, 10, 6, 1.6, (206, 178, 126))
    p.line(13, 7, 19, 7, 1.6, (206, 178, 126))


def ringpic(p):
    p.loop(12, 15, 7, 2.6, GOLD)
    p.poly([(8, 6), (10, 2), (14, 2), (16, 6), (12, 10)], (208, 70, 92))
    p.dot(11, 4, (255, 224, 224))


def petal(c):
    def d(p):
        for a in range(0, 360, 72):
            r = math.radians(a - 90)
            p.ball(12 + math.cos(r) * 5, 11 + math.sin(r) * 5, 4, 4, c, False)
        p.ball(12, 11, 2.8, 2.8, GOLD)
        p.line(12, 18, 12, 22, 1.6, LEAF)
    return d


def shell(c):
    def d(p):
        p.ball(12, 13, 9, 7.5, c)
        p.line(12, 6, 12, 20, 1.2, ramp(c)[0])
        p.line(5, 10, 19, 10, 1.2, ramp(c)[0])
        p.poly([(9, 3), (15, 3), (14, 7), (10, 7)], ramp(c)[1])
    return d


def shard(c):
    def d(p):
        p.poly([(9, 20), (6, 11), (10, 2), (14, 11), (13, 20)], c)
        p.poly([(13, 20), (14, 12), (18, 7), (20, 14), (17, 20)], ramp(c)[1])
        p.line(10, 5, 9, 15, 1, ramp(c)[4])
        p.poly([(4, 18), (20, 18), (18, 21), (6, 21)], (96, 92, 110))
    return d


def cog(p):
    for a in range(0, 360, 45):
        r = math.radians(a)
        p.line(12, 12, 12 + math.cos(r) * 10, 12 + math.sin(r) * 10, 4, (190, 134, 64))
    p.ball(12, 12, 7.5, 7.5, (190, 134, 64), False)
    p.ball(12, 12, 3, 3, (40, 28, 30), False)


def antler(p):
    p.line(12, 22, 11, 12, 3, BONE)
    for a, b, c, e in [(11, 13, 4, 7), (4, 8, 4, 2), (7, 10, 9, 4), (11, 13, 18, 8), (18, 9, 20, 2), (15, 11, 14, 4)]:
        p.line(a, b, c, e, 2.2, BONE)


def fang(c):
    def d(p):
        p.poly([(5, 3), (15, 3), (18, 9), (16, 16), (9, 22), (12, 14), (10, 8)], c)
        p.poly([(4, 2), (16, 2), (17, 6), (5, 7)], (120, 70, 66))
    return d


def quill(c):
    def d(p):
        p.poly([(20, 2), (21, 8), (15, 15), (8, 18), (9, 11)], c)
        p.line(4, 22, 19, 4, 1.4, (238, 228, 204))
    return d


def pelt(c):
    def d(p):
        p.poly([(3, 5), (8, 7), (12, 3), (16, 7), (21, 5), (18, 12), (21, 20), (15, 18), (12, 22), (9, 18), (3, 20), (6, 12)], c)
        p.poly([(9, 9), (15, 9), (14, 16), (10, 16)], ramp(c)[3])
    return d


def drop(c):
    def d(p):
        p.poly([(12, 1), (17, 9), (12, 14), (7, 9)], c)
        p.ball(12, 14.5, 7, 7, c)
    return d


def cap(c):
    def d(p):
        p.poly([(9, 11), (15, 11), (16, 21), (8, 21)], (226, 210, 178))
        p.ball(12, 9, 9.5, 6.5, c)
        for x, y in [(8, 6), (14, 5), (17, 9), (11, 10)]:
            p.ball(x, y, 1.4, 1.2, (246, 236, 208), False)
        for y in range(14, 16):
            for x in range(N):
                if p.px[y][x] and not 8 <= x <= 15:
                    p.px[y][x] = None
    return d


def pile(c):
    def d(p):
        p.poly([(3, 20), (8, 12), (12, 8), (16, 12), (21, 20)], c)
        for x, y in [(9, 15), (13, 12), (15, 17), (7, 18), (12, 18)]:
            p.dot(x, y, ramp(c)[4])
    return d


def soul_urn(p):
    clay, soul = (196, 120, 78), (132, 226, 236)
    p.loop(5.5, 11.5, 3.5, 1.8, clay)
    p.loop(18.5, 11.5, 3.5, 1.8, clay)
    p.poly([(9, 9), (15, 9), (18, 12), (17, 16), (14, 20), (10, 20), (7, 16), (6, 12)], clay)
    p.poly([(8, 20), (16, 20), (16, 22), (8, 22)], GOLD)
    p.poly([(8, 7), (16, 7), (16, 9), (8, 9)], GOLD)
    p.ball(12, 14, 2, 2.4, soul, False)
    p.poly([(9.5, 5), (10.5, 2.5), (12.5, 0.5), (12.5, 2.5), (14.5, 4), (14, 7), (10, 7)], soul)


def strand(c):
    def d(p):
        for k in (0, 5, 10):
            p.loop(4 + k, 12, 7, 2, c, -60, 60)
        p.poly([(5, 10), (19, 10), (19, 14), (5, 14)], GOLD)
    return d


def thorn(c):
    def d(p):
        p.line(4, 20, 20, 5, 2.6, c)
        for x, y, a, b in [(8, 16, 5, 10), (12, 12, 18, 16), (15, 9, 12, 3)]:
            p.poly([(x - 1.5, y - 1.5), (x + 1.5, y + 1.5), (a, b)], (196, 66, 70))
    return d


def collar(p):
    p.loop(12, 11, 9, 3, GOLD)
    p.ball(12, 20, 2.8, 2.8, (208, 70, 92))


def tusk(p):
    p.poly([(3, 19), (9, 15), (14, 9), (17, 2), (21, 4), (20, 12), (15, 19), (8, 23)], BONE)
    p.poly([(2, 18), (8, 14), (11, 21), (6, 23)], (120, 70, 66))


def pod(p):
    p.line(12, 22, 12, 17, 2, LEAF)
    p.ball(12, 11, 7, 8.5, (176, 140, 84))
    for x in (9, 12, 15):
        p.line(x, 5 if x == 12 else 7, x, 18 if x == 12 else 16, 1, ramp((176, 140, 84))[1])
    p.poly([(8, 5), (12, 1), (16, 5), (12, 7)], (150, 196, 92))


def core(shell, heart):
    def d(p):
        p.ball(12, 12, 10, 9, shell)
        p.ball(12, 13, 4.5, 4.5, heart)
    return d


def scale(c):
    def d(p):
        p.poly([(12, 1), (20, 6), (20, 13), (12, 23), (4, 13), (4, 6)], c)
        p.poly([(12, 5), (17, 8), (17, 12), (12, 19), (7, 12), (7, 8)], ramp(c)[1])
        p.poly([(12, 6), (16, 9), (12, 17), (8, 9)], c)
        p.line(12, 2, 12, 21, 1.2, ramp(c)[4])
    return d


def wisp(p):
    c = (112, 92, 168)
    p.poly([(12, 1), (18, 8), (20, 15), (17, 22), (14, 18), (12, 23), (10, 18), (7, 22), (4, 15), (6, 8)], c)
    for x in (9, 14):
        p.ball(x + 0.5, 11.5, 1.6, 2.2, (238, 232, 250), False)


def stone(p):
    p.poly([(5, 6), (12, 2), (19, 6), (22, 14), (17, 21), (8, 22), (2, 14)], (116, 104, 112))
    p.ball(12, 12, 4.5, 4.5, (246, 140, 56))
    for a, b, c, e in [(12, 8, 11, 3), (16, 13, 21, 15), (9, 15, 6, 20)]:
        p.line(a, b, c, e, 1.4, (246, 140, 56))


def tooth(p):
    c = (178, 220, 236)
    p.poly([(4, 3), (20, 3), (19, 10), (15, 16), (12, 23), (9, 16), (5, 10)], c)
    p.line(9, 5, 11, 15, 1.4, ramp(c)[4])
    p.poly([(3, 2), (21, 2), (20, 6), (4, 6)], (98, 118, 150))


def totem(p):
    c = (128, 92, 56)
    p.poly([(7, 11), (17, 11), (18, 22), (6, 22)], c)
    p.ball(12, 9, 8, 5, (108, 152, 74))
    for x in (7, 17):
        p.ball(x, 4.5, 2.6, 2.6, (108, 152, 74), False)
        p.ball(x, 4.5, 1.2, 1.2, (246, 216, 96), False)
    p.line(6, 11, 18, 11, 1.2, ramp((108, 152, 74))[0])
    p.line(8, 17, 16, 17, 1.4, (214, 92, 60))


def sac(p):
    c = (150, 92, 176)
    p.poly([(9, 1), (15, 1), (14, 8), (10, 8)], (206, 132, 140))
    p.ball(12, 15, 8.5, 7.5, c)
    p.ball(12, 17, 5.5, 4, (164, 214, 78), False)


def stave(p):
    p.line(4, 19, 18, 4, 4, (176, 112, 60))
    p.line(7, 21, 21, 7, 4, (156, 96, 54))


def spark(c):
    def d(p):
        p.poly([(13, 1), (5, 13), (11, 13), (8, 23), (19, 9), (13, 9), (17, 1)], c)
    return d


def lidded(wood, band):
    def draw(p):
        p.poly([(2, 12), (22, 12), (22, 21), (2, 21)], wood)
        p.poly([(2, 11), (4, 5), (20, 5), (22, 11)], wood)
        p.line(2, 12, 22, 12, 2, band)
        for x in (6, 18):
            p.line(x, 6, x, 20, 2, band)
        p.poly([(10, 10), (14, 10), (14, 16), (10, 16)], band)
    return draw


def ward(p):
    shell((92, 120, 190))(p)
    p.ball(12, 13, 3, 3, (222, 176, 96))


def coin(p):
    p.ball(12, 12, 9.5, 9.5, GOLD, False)
    p.loop(12, 12, 7, 1, (178, 122, 46))
    p.poly([(12, 6), (16, 12), (12, 18), (8, 12)], (252, 226, 158))


def inn(p):
    p.poly([(2, 7), (5, 7), (5, 21), (2, 21)], HAFT)
    p.poly([(4, 14), (22, 14), (22, 19), (4, 19)], HAFT)
    p.poly([(5, 11), (22, 11), (22, 16), (5, 16)], (176, 62, 66))
    p.poly([(5, 9), (11, 9), (11, 13), (5, 13)], (240, 232, 214))
    p.ball(18, 5, 3.6, 3.6, (240, 222, 150), False)
    p.ball(16.6, 4.2, 3, 3, (240, 222, 150), False)


def bag(p):
    p.ball(12, 15, 8.5, 7.5, HIDE)
    p.poly([(8, 5), (16, 5), (15, 9), (9, 9)], HIDE)
    p.line(7, 9, 17, 9, 2, GOLD)


def party(p):
    for x, c in [(6, (72, 104, 162)), (18, (156, 62, 66)), (12, (92, 150, 84))]:
        up = 0 if x == 12 else 3
        p.poly([(x - 4.5, 21), (x - 4, 14 + up), (x + 4, 14 + up), (x + 4.5, 21)], c)
        p.ball(x, 9 + up, 3.6, 3.8, (226, 174, 132), False)


def chart(p):
    p.poly([(2, 5), (8, 3), (8, 19), (2, 21)], (232, 212, 168))
    p.poly([(8, 3), (15, 5), (15, 21), (8, 19)], (206, 178, 126))
    p.poly([(15, 5), (22, 3), (22, 19), (15, 21)], (232, 212, 168))
    for x, y in [(4, 16), (6, 13), (9, 13), (12, 10), (15, 11)]:
        p.dot(x, y, (150, 70, 50))
    p.line(16, 7, 20, 11, 1.6, (190, 50, 46))
    p.line(20, 7, 16, 11, 1.6, (190, 50, 46))


def horn(p):
    p.poly([(3, 9), (7, 9), (13, 4), (13, 20), (7, 15), (3, 15)], GOLD)
    p.loop(12, 12, 6, 1.4, (238, 228, 204), -40, 40)
    p.loop(12, 12, 9.5, 1.4, (238, 228, 204), -40, 40)


def palette(p):
    p.ball(12, 12, 10, 8, HAFT, False)
    p.ball(15.5, 15.5, 2, 1.8, (52, 32, 30), False)
    for x, y, c in [(6, 11, (236, 84, 70)), (10, 7.5, (244, 200, 84)), (15, 7.5, (92, 196, 104)), (18.5, 11, (104, 156, 250))]:
        p.ball(x, y, 1.9, 1.7, c, False)


def lock(p):
    p.loop(12, 9, 5.5, 2, STEEL, 180, 361)
    p.line(6.5, 8, 6.5, 12, 2, STEEL)
    p.line(17.5, 8, 17.5, 12, 2, STEEL)
    p.poly([(5, 10), (19, 10), (19, 21), (5, 21)], GOLD)
    p.poly([(11, 13), (13, 13), (13, 18), (11, 18)], (40, 28, 30))


def skull(p):
    p.ball(12, 10, 8.5, 8, BONE)
    p.poly([(8, 15), (16, 15), (15, 21), (9, 21)], BONE)
    p.ball(8.5, 11, 2.2, 2.4, (40, 26, 34), False)
    p.ball(15.5, 11, 2.2, 2.4, (40, 26, 34), False)
    for x in (10, 13):
        p.line(x + 0.5, 17, x + 0.5, 21, 1, (96, 80, 72))


def paw(p):
    p.ball(12, 16, 6.2, 5.2, (224, 172, 112))
    for x, y in ((4.6, 10.5), (9, 5.6), (15, 5.6), (19.4, 10.5)):
        p.ball(x, y, 2.5, 3.1, (224, 172, 112))


def crown(p):
    p.poly([(3, 19), (3, 6), (8, 12), (12, 4), (16, 12), (21, 6), (21, 19)], GOLD)
    p.ball(12, 15, 1.8, 1.8, (208, 70, 92))


def elite_eye(p):
    p.line(12, 19, 15, 23, 1.6, (168, 44, 52))
    p.line(9, 18, 6, 22, 1.4, (168, 44, 52))
    p.ball(12, 11, 9, 9, (232, 222, 200))
    p.ball(12, 11, 5, 5.4, (214, 142, 40))
    p.ball(12, 11, 1.7, 4.4, (24, 16, 22), False)


def red_draw(p):
    p.poly([(4, 21), (3, 13), (9, 8), (15, 8), (21, 13), (20, 21)], (178, 40, 48))
    p.poly([(9, 8), (6, 3), (12, 5), (18, 3), (15, 8)], (208, 70, 66))
    p.line(8, 8, 16, 8, 1.8, GOLD)
    p.ball(12, 15, 3, 3.2, (60, 14, 24), False)


def stairs(p):
    for i in range(4):
        p.poly([(3 + i * 4.5, 5 + i * 4), (21, 5 + i * 4), (21, 9 + i * 4), (3 + i * 4.5, 9 + i * 4)], mix((176, 170, 186), (70, 62, 84), i / 3))


def portal(p):
    p.ball(12, 12, 8, 10.5, (66, 142, 214), False)
    p.ball(12, 12, 5, 7.5, (150, 220, 246), False)
    p.ball(12, 12, 2.4, 4.6, (240, 252, 255), False)


def glasspic(p):
    p.poly([(5, 2), (19, 2), (19, 5), (5, 5)], HAFT)
    p.poly([(5, 19), (19, 19), (19, 22), (5, 22)], HAFT)
    p.poly([(7, 5), (17, 5), (13, 12), (17, 19), (7, 19), (11, 12)], GLASS)
    p.poly([(9, 15), (15, 15), (17, 19), (7, 19)], (232, 178, 84))
    p.poly([(9, 7), (15, 7), (12, 12)], (232, 178, 84))


def tick(p):
    p.line(4, 12, 10, 19, 3.4, (104, 196, 92))
    p.line(10, 19, 21, 4, 3.4, (104, 196, 92))


def bellows(p):
    p.poly([(2, 7), (15, 3), (15, 8), (4, 11)], HAFT)
    p.poly([(4, 11), (15, 8), (15, 17), (4, 13)], (156, 74, 58))
    p.poly([(4, 13), (15, 17), (15, 21), (2, 17)], HAFT)
    for x in (7, 10, 13):
        p.line(x, 10, x, 15, 1.2, (104, 44, 40))
    p.line(15, 12, 22, 12, 3, STEEL)


def trough(p):
    p.poly([(2, 10), (22, 10), (19, 21), (5, 21)], HAFT)
    p.poly([(4, 10), (20, 10), (18, 14), (6, 14)], (92, 156, 206))
    for x, y in ((8, 6), (12, 3), (16, 6)):
        p.ball(x, y, 2, 2.4, (206, 214, 226), False)


def crack(p):
    p.poly([(3, 3), (21, 3), (21, 21), (3, 21)], STEEL)
    for a, b in (((13, 2), (9, 8)), ((9, 8), (14, 12)), ((14, 12), (10, 16)), ((10, 16), (13, 22))):
        p.line(*a, *b, 2.6, (255, 150, 48))


def arrow(turns):
    def d(p):
        pts = [(12, 2), (21, 12), (15, 12), (15, 22), (9, 22), (9, 12), (3, 12)]
        for _ in range(turns):
            pts = [(24 - y, x) for x, y in pts]
        p.poly(pts, (236, 232, 222))
    return d


# Laid along its wedge, which runs down to the right.
order_attack = order((255, 87, 71), [
    "eee.........",
    "cdee........",
    "cddee.......",
    ".cddee......",
    "..cddee.....",
    "...cddee.hh.",
    "....cddehhg.",
    ".....cdhhg..",
    ".....ghhgj..",
    ".....gf.ijj.",
    ".........ijg",
    "..........gg",
])
order_skill = order((107, 158, 255), [
    "......e.......",
    "......e....e..",
    ".....eed..eee.",
    ".....eed...e..",
    "....eeddc.....",
    "..eeeeeddcc...",
    "eeeeeeeeddddcc",
    "..ddddedccc...",
    "....ddccb.....",
    ".e...dcb......",
    "eee..dcb......",
    ".e....c.......",
    "......b.......",
    "..............",
])
order_item = order((97, 242, 133), [
    "....llkkk....",
    "....lkkkk....",
    ".....wuv.....",
    ".....wuv.....",
    "....wuuuv....",
    "...wuuuuuv...",
    "..weeeeeeev..",
    ".wddddddccbv.",
    ".wdedddcccbv.",
    ".wdeddccccbv.",
    ".wdddcccbbbv.",
    "..wccccbbbv..",
    "...vvvvvvv...",
])
order_defend = order((184, 209, 242), [
    "hhhhhggggg",
    "heeeebbbbf",
    "hedddaabbf",
    "hedddaabbf",
    "hedddaabbf",
    "hedddaabbf",
    "hhddcaabff",
    ".hddcaabf.",
    ".hhdcaaff.",
    "..hhcaff..",
    "...hhff...",
])
order_flee = order((255, 184, 77), [
    "........eed",
    "........edd",
    "c..eeddd.c.",
    "..ee.eddd..",
    "..e.eedd.dd",
    "ccc.edd...d",
    "...eeddd...",
    "c..ed..dd..",
    "..ed....d..",
    ".ed.....dd.",
])


# What a body is under, worn over its head in a fight: a small dark plate edged in the condition's
# color. `icons::BADGE` is how far across it is.
def ail(c, rows, other=BONE):
    tones = dict(zip("abcde", ramp(c))) | dict(zip("fgh", ramp(other)[1:4]))

    def d(p):
        lo, hi = 5, 18
        for y in range(lo, hi + 1):
            for x in range(lo, hi + 1):
                edge, corner = x in (lo, hi) or y in (lo, hi), x in (lo, hi) and y in (lo, hi)
                if not corner:
                    p.dot(x, y, (tones["d"] if y == lo or x == lo else tones["b"]) if edge else (44, 34, 46))
        x0, y0 = (N - max(map(len, rows))) // 2, (N - len(rows)) // 2
        for y, row in enumerate(rows):
            for x, t in enumerate(row):
                if t != ".":
                    p.dot(x0 + x, y0 + y, tones[t])
    return d


AILS = {
    "ail_open": ail((255, 214, 90), [
        "ddd....ccc",
        "dddd..cccc",
        "ddd....ccc",
        "dd..ee..cc",
        "ddd.e..ccc",
        "ddd..e.ccc",
        "dd..ee..cc",
        ".d..e...c.",
        "..d....c..",
        "...d..c...",
    ]),
    "ail_blazed": ail((255, 209, 89), [
        "....d.....",
        "....d.....",
        "..dddddc..",
        "..d....c..",
        "ddd.ee.ccc",
        "..d.ee.c..",
        "..d....c..",
        "..dccccc..",
        "....c.....",
        "....c.....",
    ]),
    "ail_hunted": ail((255, 84, 64), [
        "...dddd...",
        ".dd....cc.",
        ".d..ee..c.",
        "d..d..c..c",
        "d.e.ff.e.c",
        "d.e.ff.e.c",
        "d..c..b..c",
        ".c..ee..b.",
        ".cc....bb.",
        "...cccc...",
    ]),
    "ail_no_cover": ail((255, 128, 102), [
        "eeeed.dddd",
        "eeddd..ccb",
        "eedd..cccb",
        "eed..dcccb",
        "eedd..cccb",
        ".eddd..cb.",
        ".eedd.cbb.",
        "..ed..cb..",
        "...d.cb...",
        ".....b....",
    ]),
    "ail_distracted": ail((196, 176, 255), [
        "..eeeeee..",
        ".ed....de.",
        "ed..ff..dc",
        "d..fggf..c",
        "d..fggf..c",
        "dc..ff..cb",
        ".dc....cb.",
        "..cccccc..",
    ], other=(96, 70, 190)),
    "ail_haste": ail((255, 226, 110), [
        ".....eed..",
        "....eed...",
        "...eed....",
        "..eeddddc.",
        "..ddddcc..",
        "....dcc...",
        "...dcc....",
        "...cc.....",
        "..cb......",
        "..b.......",
    ]),
    "ail_steadied": ail((170, 236, 184), [
        "....ed....",
        "...eedd...",
        "..eeddcc..",
        ".eed..dcc.",
        "....ed....",
        "...eedd...",
        "..eeddcc..",
        ".eed..dcc.",
    ]),
    "ail_braced": ail((176, 206, 255), [
        "eeeeddddcc",
        "ed.....hcc",
        "ed....hgbb",
        "ed...hg.cb",
        "ed.fhg..cb",
        ".d.fg..cb.",
        ".dffff.cb.",
        "..df..cb..",
        "...dccb...",
        "....cb....",
    ]),
    "ail_slowed": ail((132, 196, 212), [
        "........e.e",
        "...ddd..d.d",
        "..dcccc.dd.",
        ".dcbbbbcddd",
        ".dcb.cbcddd",
        ".dcbccbcdd.",
        ".dccccccdd.",
        "hhhgggggggf",
        ".gggggggff.",
    ], other=(196, 170, 130)),
    "ail_wasting": ail((242, 90, 154), [
        ".eed..ddc.",
        "eddd.ddccc",
        "eddd..dccb",
        "eddd.dcccb",
        ".edd..dcb.",
        "..dd.dcb..",
        "...d..b...",
        "....d.....",
    ]),
    "ail_poison": ail((148, 230, 102), [
        "..eeeeee..",
        ".eeeddddc.",
        ".eddddddc.",
        ".eaaddaac.",
        ".daaddaac.",
        ".ddddddcc.",
        "..ddaacc..",
        "..dcdcdc..",
        "..dcdcdc..",
    ]),
    "ail_burn": ail((255, 124, 48), [
        "....d.....",
        "....dd....",
        "..c.ddd...",
        "..cdddd.c.",
        ".ccdeeddc.",
        ".cddeeedcc",
        ".cdeeeedcc",
        ".ccdeeddc.",
        "..ccddcc..",
    ]),
    "ail_barrier": ail((115, 199, 255), [
        "eeeeeddddd",
        "eedddccccb",
        "eedddccccb",
        "eedddccccb",
        "eedddccccb",
        ".edddcccb.",
        ".eeddccbb.",
        "..eddccb..",
        "...edcb...",
        "....cb....",
    ]),
    "ail_regen": ail((112, 240, 142), [
        "...eedd...",
        "...eddc...",
        "...eddc...",
        "eeeeddcccc",
        "eddddddccb",
        "ddddddcccb",
        "dcccddcbbb",
        "...ddcb...",
        "...dccb...",
        "...ccbb...",
    ]),
    "ail_again": ail((178, 190, 226), [
        "...eee....",
        "...eee.bb.",
        "....e..bb.",
        "..eeeee.b.",
        ".e.eee.ebb",
        "...eee.bb.",
        "...e.e.b.b",
        "..ee.eeb.b",
    ]),
    "ail_late": ail((255, 206, 92), [
        "...cddc...",
        ".cd.e..dc.",
        ".d..e...d.",
        "c...e....c",
        "d...eeee.d",
        "c........c",
        ".d......d.",
        ".cd....dc.",
        "...cddc...",
    ]),
    "ail_undoes": ail((240, 236, 248), [
        "...ddddd..",
        "..dd...dd.",
        ".dd.....d.",
        "eeeee...dd",
        ".eee....dd",
        "..e.....d.",
        "..cc...dd.",
        "...ccccc..",
    ]),
    "ail_foreseen": ail((255, 222, 120), [
        "...cccc...",
        ".cc....cc.",
        "c..deed..c",
        "c..dffd..c",
        "c..deed..c",
        ".cc....cc.",
        "...cccc...",
    ]),
    "ail_lit": ail((255, 214, 96), [
        "....cc....",
        "...c..c...",
        "..cccccc..",
        "..deeeed..",
        "..deffed..",
        "..deffed..",
        "..deeeed..",
        "..dddddd..",
        "..cccccc..",
    ]),
    "ail_heat": ail((255, 82, 52), [
        "....cc....",
        "...ceec...",
        "...cddc...",
        "...cddc...",
        "...cddc...",
        "..cddddc..",
        ".cddeeddc.",
        ".cddeeddc.",
        "..cddddc..",
        "...cccc...",
    ]),
    "ail_wound_up": ail((222, 176, 80), [
        ".ccc..ccc.",
        "cd.dccd.dc",
        "cd.dccd.dc",
        ".ccddddcc.",
        "....dd....",
        "....dd....",
        "..eeddcc..",
        "....dd....",
        "....cc....",
    ]),
    "ail_spored": ail((160, 226, 72), [
        ".....e....",
        "..c....c..",
        "....dd....",
        "..ddeedd..",
        ".deedddcd.",
        ".cccccccc.",
        "...bddb..c",
        "c..bddb...",
        "...bddb.c.",
        "...cccc...",
    ]),
    "ail_in_bloom": ail((250, 170, 190), [
        "...cddc...",
        "..cdeedc..",
        "cdccddccdc",
        "deedffdeed",
        "deedffdeed",
        "cddcccc.dc",
        "..cdeedc..",
        "..cdeedc..",
        "...cddc...",
    ]),
    "ail_held": ail((214, 60, 76), [
        "dd......dd",
        "ddd....ddd",
        ".ddd..ddd.",
        ".cdd..ddc.",
        ".cdeeeedc.",
        ".cdeeeedc.",
        ".cddeeddc.",
        "..cccccc..",
        "..c....c..",
        "..c....c..",
    ]),
    "ail_plate": ail((206, 214, 232), [
        "....cc....",
        "....dd....",
        "..ddeedd..",
        ".ddeeeddd.",
        ".deeddddc.",
        "ddeedddccc",
        "ddddddcccc",
        "..........",
        "eeddddddcc",
    ]),
    "ail_served": ail((250, 196, 96), [
        "e.e.e...dd",
        "e.e.e..ddd",
        "eeeee..ddd",
        ".ddd...ddd",
        "..d....ddc",
        "..d.....c.",
        "..d.....c.",
        "..d.....c.",
        "..c.....c.",
    ]),
    "ail_courses": ail((232, 140, 62), [
        "......ee..",
        "..ddd.eee.",
        ".deeddde..",
        "deeddddd..",
        "deddddddc.",
        "dddddddcc.",
        ".dddddcc..",
        "..ccccc...",
        "eeeeeeeeee",
    ]),
    "ail_greedy": ail((255, 206, 72), [
        "...dddd...",
        "..deeeed..",
        ".deeddddc.",
        ".dedccddc.",
        ".deddddcc.",
        ".deccddcc.",
        ".ddddddcc.",
        "..dddccc..",
        "...cccc...",
    ]),
    "ail_blinded": ail((150, 158, 190), [
        "........hh",
        "..eeee.hh.",
        ".ed...hhc.",
        "ed..ahh..c",
        "d..ahha..c",
        "dc.hha..cb",
        ".chh...cb.",
        ".hhcccc...",
        "hh........",
    ], other=(255, 96, 84)),
    "ail_dread": ail((186, 160, 236), [
        "...eeee...",
        "..eeeedd..",
        ".eeeeeddd.",
        ".eaaeaadd.",
        ".eaaeaadc.",
        ".eeeeeddc.",
        ".eeaaaddc.",
        ".edaaadcc.",
        ".edddddcc.",
        ".d.dd.cc.c",
    ]),
    "ail_confused": ail((255, 176, 226), [
        "..eeeee...",
        ".ed...dd..",
        "ed..e..dc.",
        "d..ddd..c.",
        "d.d..d..c.",
        "d.d.dc..c.",
        "dc.c...cc.",
        ".cc...cb..",
        "..ccccb...",
    ]),
    "ail_frenzied": ail((255, 74, 58), [
        "dd......cc",
        "eddd..dccb",
        ".eddddccb.",
        ".dhhddhhc.",
        ".dhhddhhc.",
        ".ddddcccc.",
        ".dhfhfhfc.",
        ".daaaaaac.",
        ".dfhfhfhc.",
        "..ddcccc..",
    ]),
    "ail_paralyzed": ail((255, 232, 96), [
        "...ggg....",
        "e..ggg..e.",
        "de.ggg.ed.",
        ".d..g..d..",
        "de.ggg.ed.",
        "d.ggggg.d.",
        "ed..g..de.",
        ".d.g.g.d..",
        "d..g.g..d.",
    ], other=(150, 170, 206)),
    "ail_evasion": ail((206, 232, 255), [
        "......eed.",
        "ccc...eed.",
        "....eddd..",
        "bb.e.ddd.d",
        "...e.ddcd.",
        "ccc..dcc..",
        "....dd.cc.",
        "bb.dd...c.",
        "..dd....cc",
    ]),
}


# What a creature is weak to and strong against: one picture for each `DamageType`, a broken guard
# and a whole one to lead the two rows, and the marks laid over what heals it or does nothing.
def weak_spot(p):
    p.poly([(3, 3), (21, 3), (21, 12), (12, 22), (3, 12)], (206, 92, 84))
    p.poly([(6, 6), (18, 6), (18, 11), (12, 18), (6, 11)], (244, 186, 140))
    for a, b in (((14, 1), (9, 8)), ((9, 8), (15, 12)), ((15, 12), (11, 23))):
        p.line(*a, *b, 2.4, [INK] * 5)


def strong_against(p):
    p.poly([(3, 3), (21, 3), (21, 12), (12, 22), (3, 12)], (84, 132, 206))
    p.poly([(6, 6), (18, 6), (18, 11), (12, 18), (6, 11)], (186, 214, 246))


def mark_heals(p):
    p.line(18, 12, 18, 23, 3.4, (88, 232, 112))
    p.line(12.5, 17.5, 23.5, 17.5, 3.4, (88, 232, 112))


def mark_nothing(p):
    p.line(2, 2, 22, 22, 2.8, (240, 84, 76))


def harm_blunt(p):
    p.line(3, 21, 12, 12, 3.4, HAFT)
    for x, y in ((15, 2), (21, 8), (9, 8), (15, 14), (10, 3), (20, 13), (20, 3)):
        p.ball(x, y, 2, 2, STEEL, False)
    p.ball(15, 8, 5.6, 5.6, (150, 158, 178))


def harm_slash(p):
    for x, n in ((0, 0), (6, 2), (12, 0)):
        p.poly([(x + 9, 2 + n), (x + 7, 12), (x + 1, 22 - n), (x + 3, 11)], (236, 240, 248))


def harm_pierce(p):
    p.line(3, 21, 15, 9, 2.6, HAFT)
    p.poly([(22, 2), (19, 13), (15, 9), (11, 5)], (206, 216, 232))
    for x, y in ((1, 18), (3.5, 15.5)):
        p.line(x, y, x + 1, y + 4, 2, (226, 92, 78))
        p.line(x + 1, y + 4, x + 5, y + 5, 2, (226, 92, 78))


def harm_water(p):
    p.poly([(12, 1), (18, 10), (6, 10)], (72, 148, 236))
    p.ball(12, 14.5, 7.4, 7.4, (72, 148, 236))


def harm_ice(p):
    c = (156, 222, 250)
    for i in range(3):
        a = math.radians(30 + 60 * i)
        u, v = math.cos(a), math.sin(a)
        p.line(12 - u * 10, 12 - v * 10, 12 + u * 10, 12 + v * 10, 2.2, c)
        for s in (-1, 1):
            for t in (-0.7, 0.7):
                q = a + t
                x, y = 12 + s * u * 5, 12 + s * v * 5
                p.line(x, y, x + s * math.cos(q) * 4.4, y + s * math.sin(q) * 4.4, 1.8, c)


def flame(outer, inner):
    def d(p):
        p.poly([(13, 1), (17, 7), (20, 12), (20, 17), (16, 22), (8, 22), (4, 17), (4, 12), (7, 7), (9, 11), (11, 7)], outer)
        p.poly([(12, 11), (16, 16), (15, 20), (9, 20), (8, 16)], inner)
    return d


def harm_infernal(p):
    for m in (lambda x: x, lambda x: 24 - x):
        p.poly([(m(8), 11), (m(3), 9), (m(1), 2), (m(6), 6), (m(11), 8)], (224, 206, 176))
    p.poly([(5, 9), (19, 9), (19, 16), (12, 23), (5, 16)], (176, 24, 40))
    for x in (8, 14):
        p.poly([(x, 12), (x + 3, 12), (x + 3, 15), (x, 15)], [(255, 214, 96)] * 5)


def harm_lightning(p):
    p.poly([(14, 1), (5, 13), (11, 13), (8, 23), (20, 9), (13, 9), (18, 1)], (255, 222, 78))


def harm_wind(p):
    c = (178, 236, 214)
    p.line(2, 9, 14, 9, 2.4, c)
    p.loop(14, 6, 4, 2.2, c, -160, 90)
    p.line(2, 14, 18, 14, 2.4, c)
    p.loop(17, 17.5, 4, 2.2, c, -90, 150)
    p.line(4, 19, 11, 19, 2.4, c)


def harm_earth(p):
    p.poly([(1, 21), (7, 9), (12, 14), (14, 21)], (128, 92, 62))
    p.poly([(7, 21), (12, 6), (16, 2), (20, 9), (23, 21)], (168, 122, 78))


def harm_poison(p):
    c = (132, 214, 84)
    p.ball(12, 9.5, 8.5, 7.8, c)
    p.poly([(7, 14), (17, 14), (16, 22), (8, 22)], c)
    for x in (8.5, 15.5):
        p.ball(x, 10.5, 2.4, 2.8, [INK] * 5, False)
    for x in (10, 13):
        p.poly([(x, 18), (x + 1, 18), (x + 1, 22), (x, 22)], [INK] * 5)


def harm_celestial(p):
    for i in range(8):
        a, r = math.radians(45 * i), 11 if i % 2 == 0 else 8.5
        u, v = math.cos(a), math.sin(a)
        p.poly([(12 + u * r, 12 + v * r), (12 - v * 2.6, 12 + u * 2.6), (12 + v * 2.6, 12 - u * 2.6)], (255, 214, 110))
    p.ball(12, 12, 4.6, 4.6, (255, 246, 206))


def harm_shadow(p):
    for y in range(N):
        for x in range(N):
            u, v = x + 0.5, y + 0.5
            if math.hypot(u - 11, v - 12) <= 10 and math.hypot(u - 15.5, v - 9.5) > 8:
                p.dot(x, y, ramp((134, 88, 206))[3 if u + v < 14 else 2 if u + v < 27 else 1])


def harm_mind(p):
    c = (246, 146, 186)
    for x, y, r in ((7, 9, 5), (17, 9, 5), (6, 14, 4.6), (18, 14, 4.6), (12, 7, 5), (12, 15, 5)):
        p.ball(x, y, r, r, c, False)
    p.line(12, 3, 12, 20, 1.6, [ramp(c)[0]] * 5)
    for a, b in (((5, 10), (9, 8)), ((6, 15), (9, 13)), ((15, 8), (19, 10)), ((15, 13), (18, 15))):
        p.line(*a, *b, 1.4, [ramp(c)[1]] * 5)


def harm_ethereal(p):
    c = (150, 226, 240)
    p.ball(12, 19, 2.4, 2.4, c, False)
    p.poly([(9, 5), (15, 5), (17, 13), (19, 18), (5, 18), (7, 13)], c)
    p.ball(12, 4, 2, 2, c, False)
    for turn in (-40, 140):
        p.loop(12, 11, 11.2, 1.6, (222, 246, 250), turn, turn + 80)


HARMS = {
    "ui_weak": weak_spot, "ui_strong": strong_against, "mark_heals": mark_heals, "mark_nothing": mark_nothing,
    "harm_blunt": harm_blunt, "harm_slash": harm_slash, "harm_pierce": harm_pierce, "harm_water": harm_water,
    "harm_ice": harm_ice, "harm_fire": flame((244, 104, 40), (255, 222, 104)), "harm_lightning": harm_lightning,
    "harm_wind": harm_wind, "harm_earth": harm_earth, "harm_poison": harm_poison, "harm_infernal": harm_infernal,
    "harm_celestial": harm_celestial, "harm_shadow": harm_shadow, "harm_mind": harm_mind, "harm_ethereal": harm_ethereal,
}


ITEMS = {
    "elite_eye": elite_eye, "red_draw": red_draw,
    "chits": coin, "town_portal": scroll, "inn_rest": inn, "insight_mote": book,
    "bloom_salve": jar((206, 88, 104)), "ichor_salve": jar((106, 142, 62)), "waking_salt": soul_urn,
    "clarity_draught": flask((108, 190, 226)), "panacea": flask((244, 206, 96)), "elixir": flask((236, 108, 196)),
    "bulwark_tonic": vial((92, 128, 196)), "cradle_tonic": vial((214, 160, 84)), "mending_draught": flask((214, 66, 72)),
    "verdant_draught": flask((96, 184, 84)), "stagblood_draught": flask((150, 40, 50)), "ghostdust": pile((186, 178, 226)),
    "fury_philtre": vial((238, 116, 48)), "cinderblood_philtre": vial((196, 48, 40)), "velvet_philtre": vial((150, 62, 124)),
    "rimeglass_vial": vial((158, 222, 240)), "scarab_ward": ward, "quintessence": globe, "arc_flask": flask((122, 226, 236)),
    "francisca": axe, "plumbata": dart, "caltrops": caltrops, "fire_pot": bomb,
    "heartoak_stave": stave, "dune_ingot": ingot((206, 160, 88)), "cinder_ingot": ingot((190, 84, 56)),
    "rime_ingot": ingot((140, 186, 214)), "peat_ingot": ingot((112, 104, 84)), "brass_ingot": ingot((222, 176, 80)),
    "bone_ingot": ingot((216, 204, 176)), "gilt_ingot": ingot((246, 206, 92)),
    "forest_bloom_petal": petal((230, 128, 164)), "sun_scarab_husk": shell((206, 148, 58)), "ember_cinder": shard((234, 104, 48)),
    "frost_shard": shard((142, 208, 238)), "bog_ichor": drop((104, 148, 62)), "stag_antler": antler, "tinder_pelt": pelt((186, 96, 56)),
    "rook_quill": quill((58, 56, 82)), "sentry_cog": cog, "coupler_fang": fang((176, 184, 200)), "arc_residue": spark((120, 224, 240)),
    "grub_fat": drop((232, 214, 160)), "bloat_sac": drop((170, 122, 140)), "midwife_cap": cap((176, 72, 92)),
    "velvet_strand": strand((150, 62, 124)), "rose_thorn": thorn((86, 116, 62)), "gilded_collar": collar,
    "boar_tusk": tusk, "spore_pod": pod, "ooze_core": core((112, 176, 92), (222, 236, 128)), "wyrm_scale": scale((204, 150, 74)),
    "shade_essence": wisp, "golem_core": stone, "frost_pelt": pelt((164, 190, 214)), "glacier_tooth": tooth, "frog_totem": totem,
    "venom_sac": sac,
    "sword": sword, "dagger": dagger, "spear": spear, "thrown_spear": dart, "staff": staff, "globe": globe, "gauntlet": gauntlet,
    "parry_blade": parry, "bow": bow, "whip": whip, "sling": sling, "hammer": hammer, "shield": shield,
    "main_hand": sword, "off_hand": shield, "head": helm, "chest": plate, "robe": robe, "legs": boots, "accessory": ringpic,
    "ui_bag": bag, "ui_party": party, "ui_map": chart, "ui_guide": book, "ui_sound": horn, "ui_look": palette, "ui_lock": lock, "ui_skull": skull, "ui_pack": paw,
    "ui_crown": crown, "ui_stairs": stairs, "ui_portal": portal, "ui_clock": glasspic, "ui_done": tick,
    "order_attack": order_attack, "order_skill": order_skill, "order_item": order_item, "order_defend": order_defend,
    "order_flee": order_flee,
    "chest_normal": lidded(HAFT, STEEL), "chest_blue": lidded((62, 112, 196), GOLD), "chest_red": lidded((190, 48, 52), GOLD),
    "bellows": bellows, "trough": trough, "crack": crack,
    "arrow_up": arrow(0), "arrow_right": arrow(1), "arrow_down": arrow(2), "arrow_left": arrow(3),
    "cond_journey": cond_journey, "cond_carry": cond_carry, "cond_not_naive": cond_not_naive, "cond_only_reds": cond_only_reds,
    **AILS,
    **HARMS,
    **{f"{style}_{verb}": draw for style, look in LOOKS.items() for verb, draw in look["icons"].items()},
}


def main():
    OUT.mkdir(exist_ok=True)
    for name, draw in SKINS.items():
        save(OUT / f"{name}.png", draw())
    (OUT / "timber").mkdir(exist_ok=True)
    save(OUT / "timber/sample.png", sample((WOOD[0], WOOD[1]), BRASS[2], BRASS[4], (104, 100, 116)))
    for style, look in LOOKS.items():
        (OUT / style).mkdir(exist_ok=True)
        for name, draw in look["skins"].items():
            save(OUT / style / f"{name}.png", draw())
        save(OUT / style / "sample.png", look["sample"]())
    down = -(-len(ITEMS) // ACROSS)
    sheet = blank(ACROSS * N, down * N)
    for i, draw in enumerate(ITEMS.values()):
        p = Pic()
        draw(p)
        for y, row in enumerate(p.done()):
            sheet[i // ACROSS * N + y][i % ACROSS * N:i % ACROSS * N + N] = row
    save(OUT / "items.png", sheet)
    (OUT / "items.txt").write_text("\n".join(ITEMS) + "\n")


if __name__ == "__main__":
    main()

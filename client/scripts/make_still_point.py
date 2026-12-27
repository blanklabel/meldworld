#!/usr/bin/env python3
"""Compose the music of The Still Point's first three floors and of The Gathering, with `make_bosses.py`'s instruments.

Each opens like every other floor (5-1-2-5), and ends on the tune of the boss waiting on it, far off.

Regenerate:  python3 client/scripts/make_still_point.py [theme ...] [--wav DIR]
Writes assets/music/dungeon_<theme>.ogg.
"""
import numpy as np

from make_bosses import ALLFATHER, ALLFATHER_CHORDS, NESTIPH, SLAKE, TERMINA, passed_round, whistle
from make_dungeons import Desk, anvil, fiddle, flute, glass, glide, gust, heart, main, pad, pluck, reed, shake, skin, tick
from make_sfx import RATE, bar, bubble, plate, thump
from make_victory import bass, brass, chord, chord_at, choir, harmony, hertz, strings, tower_bell, voicing

TERMINA_PLAN = ("C#m|A|C#m|G#m|C#m|A|F#m|G#", "E|B|F#m|C#m|A|E|D|G#", "C#m|C#m|D|C#m|A|F#m|G#|G#", "C#m|C#m|A|G#|C#m|E|D|G#")
TERMINA_WAIT = """G#4:.5 C#5:.5 D#5:.5 G#5:2.5 | F#5:1 E5:1 C#5:2 | E5:1.5 D#5:.5 C#5:1 G#4:1 | B4:3 r:1 |
                  G#4:.5 C#5:.5 D#5:.5 G#5:2.5 | A5:1.5 G#5:.5 E5:2 | F#5:1 A5:1 C#6:1 A5:1 | G#5:3 r:1"""
TERMINA_ROAD = """B5:2 G#5:2 | F#5:3 D#5:1 | A5:2 F#5:1 C#5:1 | E5:3 r:1 | C#6:2 A5:1 E5:1 | B5:2 G#5:2 | A5:1 F#5:1 D5:2 | C5:3 r:1"""

NESTIPH_PLAN = ("Ebm|B|Abm|Bb|Ebm|B", "Gb|Db|Abm|Ebm|B|Bb", "Ebm|E|Ebm|Abm|B|Bb")
NESTIPH_SEED = """Bb4:1.5 Eb5:1.5 F5:1.5 Bb5:4.5 | Ab5:3 Gb5:1.5 Eb5:4.5 | Eb5:3 Ab5:3 B5:3 | Bb5:4.5 F5:4.5 |
                  Gb5:3 F5:1.5 Eb5:4.5 | Eb5:1.5 Gb5:1.5 B5:3 Bb5:3"""
NESTIPH_HUM = """Bb4:4.5 Db5:4.5 | Ab4:6 F4:3 | B4:3 Ab4:3 Eb4:3 | Gb4:6 Bb3:3 | Eb4:3 Gb4:3 B4:3 | D5:4.5 Bb4:4.5"""

SLAKE_PLAN = ("Ab|Dbm|Ab|Eb7|Ab|Fm", "Db|Ab|Bbm|Eb7|Fm|Eb7", "Ab|A|Ab|Dbm|Eb|Eb7")
SLAKE_DOOR = """Eb4:1.5 Ab4:1.5 Bb4:2 Eb5:5 | E5:3 Db5:2 Ab4:2 B4:3 | C5:3 Eb5:2 Ab5:2 Eb5:3 | Db5:3 Bb4:2 G4:2 Bb4:3 |
                Eb4:1.5 Ab4:1.5 Bb4:2 Eb5:5 | F5:3 Eb5:2 C5:2 Ab4:3"""
SLAKE_ROOM = """F5:3 Ab5:2 Db6:2 C6:3 | C6:3 Ab5:2 Eb5:5 | Db5:3 F5:2 Bb5:2 Ab5:3 | G5:5 Bb4:5 | Ab5:3 G5:2 F5:2 C5:3 | Db5:3 Eb5:2 G5:2 r:3"""


def cells(text, *which):
    bars = text.split("|")
    return " ".join(bars[k] for k in which)


def termina_floor():
    """C sharp minor: a platform at night. An engine breathes in the dark, one goes by without stopping, and hers is next."""
    mix = Desk(96, 128, 61)
    r = mix.r
    plan = harmony(mix, "|".join(TERMINA_PLAN), 4)
    mix.part("lead", 0, 0.1, 0.5).line(TERMINA_WAIT, lambda m, s: reed(r, m, s, 0.8, False))
    mix.line(TERMINA_ROAD, lambda m, s: fiddle(r, m, s, 0.8), 32, -0.2, up=-12)
    mix.part("hers", -4, -0.35, 1.0).line(TERMINA, lambda m, s: brass(r, m, s, 0.6, 3, True), 96, up=-12)
    mix.line(TERMINA, lambda m, s: choir(r, m, s, 0.5), 96, 0.6, 0.5)
    mix.part("wire", -8, 0.3, 0.6).arp(plan, lambda m: pluck(r, m, 0.4, 0.6, 0.6, 2.4), 56, 5, (0, 2, 4, 3, 1, 3, 4, 2), 0.5, 0, 64, sway=0.6)
    mix.arp(plan, lambda m: pluck(r, m, 0.4, 0.6, 0.6, 2.4), 56, 5, (0, None, 4, None, 1, None, 3, None), 0.5, 96, 128, sway=0.6)
    mix.part("night", -6, 0, 0.8).chords(plan, lambda m, s: pad(r, m, s, 0.7, 900), 49, 4)
    mix.part("ground", -4, 0, 0.2)
    for a, b in ((0, 64), (96, 128)):
        mix.roots([p for p in plan if a <= p[0] < b], lambda m: bass(r, m, 0.5, 0.8, 0.3), 37, ((0, 0), (1.5, 7), (2.5, 12)))
    mix.part("breath", -9, -0.3, 0.5)
    for beat in range(0, 64, 4):
        mix.put(gust(r, 1.5, 300, 2600), beat, 0.1, 1.0)
        mix.put(gust(r, 1.1, 500, 3800), beat + 2.5, 0.1, 0.5)
    mix.part("train", -3, 0, 0.6)
    beat = 64.0
    while beat < 95.5:
        near = np.exp(-(((beat - 79) / 7.5) ** 2))
        side = np.clip((beat - 79) / 12, -0.9, 0.9)
        for k in range(4):
            mix.put(shake(r, (1.0, 0.45, 0.65, 0.45)[k], 0.16, 200, 1200 + 2600 * near), beat + k * 0.25, side, 0.15 + near)
        mix.put(thump(74, 0.3, 14, 2.4), beat, side, 0.1 + 1.1 * near)
        for b in (0, 0.25):
            mix.put(plate(r, 495, 0.2, 26), beat + b, side, 0.6 * near)
        beat += 1.0
    mix.part("whistle", -9, 0, 1.0)
    for at, secs, side, gain in ((30, 0.9, -0.8, 0.35), (70, 1.3, -0.6, 0.8), (75, 0.5, -0.3, 1.0), (92, 1.1, 0.8, 0.35), (124, 1.6, -0.2, 0.5)):
        mix.put(whistle(r, secs), at, side, gain)
    mix.part("signals", -8, 0, 0.9)
    for n, (at, m) in enumerate(((14, 85), (15, 80), (46, 88), (47, 83), (62, 85), (63, 80), (94, 85), (95, 80), (110, 86), (111, 85))):
        mix.put(bar(hertz(m), 1.4, 3.0, 0.3), at, 0.6 * (-1) ** n)
    mix.part("iron", -13, 0.4, 0.9)
    for at in (7, 23, 39, 55, 103, 119):
        mix.put(anvil(r, 311, 0.6, 1.6), at)
    mix.part("clock", -17, -0.5, 0.5).drum("a.b.", 0.5, {"a": lambda: tick(r, 1500), "b": lambda: tick(r, 1900, 0.6)}, 0, 64)
    return mix.master(2.8, -16.5)


def nestiph_floor():
    """E flat minor in nine: a garden humming itself to sleep. A seed, a hum over it, then her own tune from three sides."""
    mix = Desk(138, 162, 62)
    r = mix.r
    plan = harmony(mix, "|".join(NESTIPH_PLAN), 9)
    mix.part("lead", 0, 0.1, 0.6).line(NESTIPH_SEED, lambda m, s: flute(r, m, s, 0.7, 0.18))
    mix.put(glide(r, NESTIPH_HUM, mix.beat, 0.8), 54, -0.1)
    mix.part("dew", -5, 0, 0.9).line(NESTIPH_SEED, lambda m, s: glass(m, s, 0.4), 3, -0.5, up=12)
    mix.line(NESTIPH_HUM, lambda m, s: glass(m, s, 0.35), 57, 0.5, up=12)
    hers = cells(NESTIPH, 0, 1, 2, 3, 4) + " F5:3 D5:3 Bb4:3"
    mix.part("hers", -2, 0, 1.0)
    for k, (play, up, side, gain) in enumerate(((lambda m, s: choir(r, m, s, 0.7), -12, -0.6, 1.0), (lambda m, s: glass(m, s, 0.6), 0, 0.0, 0.8),
                                                (lambda m, s: flute(r, m, s, 0.6, 0.25), 0, 0.7, 0.6))):
        mix.line(hers, play, 108 + 1.5 * k, side, gain, up=up)
    mix.part("roots", -5, 0, 0.5).arp(plan, lambda m: pluck(r, m, 0.6, 0.6, 0.6, 2.0), 51, 5, (0, 2, 4, 1, 3, 4, 2, 3, 1), 1, 0, 108, sway=0.7)
    mix.arp(plan, lambda m: pluck(r, m, 0.6, 0.55, 0.6, 2.0), 51, 5, (0, None, 2, 4, None, 3, 1, None, 2), 1, 108, 162, sway=0.7)
    mix.part("loam", -6, 0, 0.7).chords(plan, lambda m, s: pad(r, m, s, 0.7, 800), 51, 4)
    mix.part("low", -10, 0, 0.3).chords(plan, lambda m, s: pad(r, m, s, 0.8, 500), 39, 1)
    mix.part("kin", -11, 0, 0.9).chords([p for p in plan if p[0] >= 54], lambda m, s: choir(r, m, s * 0.95, 0.5), 58, 3)
    mix.part("heart", -10, 0, 0.2)
    for beat in range(0, 162, 9):
        mix.put(heart(1.0), beat)
        mix.put(heart(0.6), beat + 1.2)
    mix.part("regrow", -8, 0, 0.8)
    for at in (54, 108, 162):
        for i, m in enumerate(voicing(chord_at(plan, at - 1), 63, 4)):
            x = pluck(r, m, 0.9, 0.8, 0.8, 1.6)[::-1]
            mix.put(x, at - 4 + i + 1 - len(x) / RATE / mix.beat, (-0.7, 0.7, -0.3, 0.3)[i], 0.6 + 0.1 * i)
    mix.part("buds", -14, 0, 0.8)
    for beat in (6, 19, 33, 47, 60, 75, 91, 104, 118, 131, 147, 158):
        side = r.uniform(-0.8, 0.8)
        for k in range(int(r.uniform(3, 7))):
            mix.put(bubble(r, 260 + 60 * k, 0.08), beat + k * r.uniform(0.18, 0.3), side + 0.05 * k, 0.6)
    mix.part("spores", -17, 0, 0.7)
    for k, beat in enumerate(range(0, 162, 27)):
        mix.put(gust(r, 7, 1500, 6500), beat, 0.7 * (-1) ** k)
    return mix.master(3.2, -16.5)


def slake_floor():
    """A flat in ten, 3+2+2+3: the hall before the guests sit down. Too warm, too polite, and something under it is hungry."""
    mix = Desk(150, 180, 63)
    r = mix.r
    plan = harmony(mix, "|".join(SLAKE_PLAN), 10)
    mix.part("lead", 0, 0.1, 0.45).line(SLAKE_DOOR, lambda m, s: reed(r, m, s, 0.75, False), up=0)
    mix.line(SLAKE_ROOM, lambda m, s: fiddle(r, m, s, 0.75), 60, -0.2, up=-12)
    his = cells(SLAKE, 0, 1, 2, 3, 4, 7)
    mix.part("his", -2, 0, 0.9).line(his, lambda m, s: reed(r, m, s, 0.7), 120, -0.4, up=-12)
    mix.put(glide(r, his, mix.beat, 0.5), 120, 0.4, 0.45)
    mix.part("harp", -6, 0, 0.5).arp(plan, lambda m: pluck(r, m, 0.5, 0.6, 0.8, 2.4), 56, 5, (0, 2, 4, 1, 3, 2, 4, 3, 1, 2), 1, sway=0.6)
    mix.part("lute", -9, -0.35, 0.4)
    for at, _, name in plan:
        for b in (3, 5, 7):
            for k, m in enumerate(voicing(name, 56, 4)):
                mix.put(pluck(r, m, 0.3, 0.6, 1.0, 5.0), at + b + 0.05 * k)
    mix.part("velvet", -7, 0, 0.7).chords(plan, lambda m, s: pad(r, m, s, 0.7, 1000), 56, 4)
    mix.part("bows", -10, 0, 0.6).chords([p for p in plan if p[0] >= 60], lambda m, s: strings(r, m, s, 0.6, 0.3), 56, 3)
    mix.part("step", -8, 0, 0.2).roots(plan, lambda m: pluck(r, m, 1.0, 0.9, 0.45, 1.8), 37, ((0, 0), (5, 7)))
    mix.part("hands", -11, 0.2, 0.3)
    hands = {"d": lambda: skin(r, 70, 0.9, 0.5, 0.15), "t": lambda: skin(r, 300, 0.5, 0.16, 0.7), "k": lambda: skin(r, 300, 0.25, 0.12, 0.7)}
    mix.drum("d....t.t..", 1, hands, 60, 120)
    mix.drum("d.k.d.kt.kd.k.t.k.t.", 0.5, hands, 120, 170)
    mix.part("cups", -13, 0, 0.9)
    for beat in (8, 27, 38, 49, 66, 77, 88, 97, 109, 118, 126, 133, 139, 146, 151, 157, 162, 166):
        side = r.uniform(-0.9, 0.9)
        mix.put(glass(int(r.choice((92, 96, 99))), 0.2, 0.7), beat, side)
        mix.put(glass(int(r.choice((95, 104))), 0.2, 0.5), beat + 0.3, side + 0.08)
    mix.part("belly", -9, 0, 0.6)
    for at in (55, 115, 172):
        for k in range(9):
            mix.put(bubble(r, 70 + 9 * k * (k < 6), 0.22), at + 0.42 * k, -0.2 + 0.05 * k, 0.6 + 0.4 * np.sin(k))
        mix.put(gust(r, 2.4, 70, 260), at)
    mix.part("bell", -12, 0.4, 0.9)
    for beat in range(0, 180, 60):
        mix.put(tower_bell(chord(chord_at(plan, beat))[0] + 60, 0.8, 4.0), beat)
    return mix.master(2.6, -16.5)


def gathering():
    """F minor: a long way down, and warm. Small voices hand a tune along in the dark, more of them every time, and something large hums it back."""
    mix = Desk(84, 112, 64)
    r = mix.r
    plan = harmony(mix, "|".join([ALLFATHER_CHORDS] * 7), 4)
    one, two, three, _ = ALLFATHER
    mix.part("little", 0, 0, 0.7)
    passed_round(mix, one, 0, 12)
    passed_round(mix, one, 32, 12)
    passed_round(mix, two, 48, 0, 0.8)
    passed_round(mix, one, 64, 12)
    passed_round(mix, three, 64, 12, 0.6)
    passed_round(mix, one, 80, 12)
    passed_round(mix, three, 80, 12, 0.7)
    passed_round(mix, two, 80, 0, 0.7)
    mix.part("him", -2, 0, 0.8)
    mix.line(one, lambda m, s: choir(r, m, s, 0.7), 16, 0.0, up=-12)
    mix.line(one, lambda m, s: choir(r, m, s, 0.8), 80, 0.0, up=-12)
    mix.line(one, lambda m, s: brass(r, m, s, 0.5, 3, True), 80, 0.0, 0.5, up=-24)
    mix.line(one, lambda m, s: choir(r, m, s, 0.6), 96, 0.2, up=-12)
    mix.part("lull", -5, 0.2, 0.6).line(two, lambda m, s: fiddle(r, m, s, 0.6), 16, -0.3, up=-12)
    mix.line(two, lambda m, s: flute(r, m, s, 0.6, 0.18), 64, 0.4)
    mix.line(two, lambda m, s: fiddle(r, m, s, 0.7), 96, -0.4, up=-12)
    mix.part("warm", -7, 0, 0.7).chords(plan, lambda m, s: pad(r, m, s, 0.7, 800), 48, 4)
    mix.part("breath", -13, 0, 0.6)
    for k, beat in enumerate(range(0, 112, 8)):
        mix.put(gust(r, 3.4, 80, 380), beat, 0.4 * (-1) ** k)
        mix.put(gust(r, 2.6, 120, 520), beat + 4.5, -0.4 * (-1) ** k, 0.7)
    mix.part("heart", -8, 0, 0.3).drum("X..x....", 1, {"X": lambda: heart(0.9), "x": lambda: heart(0.5)})
    mix.part("tread", -7, 0, 0.2).roots([p for p in plan if p[0] >= 32], lambda m: pluck(r, m, 1.0, 0.8, 0.4, 1.8), 41, ((0, 0), (2.5, 7)))
    mix.part("patter", -12, 0.2, 0.3)
    mix.drum("o..o.o..", 0.5, {"o": lambda: skin(r, 190, 0.4, 0.16, 0.2)}, 48, 64)
    mix.drum("o.xo.oxo", 0.5, {"o": lambda: skin(r, 190, 0.5, 0.16, 0.2), "x": lambda: skin(r, 260, 0.4, 0.12, 0.3)}, 64, 96)
    mix.part("drip", -11, 0, 0.8)
    for _ in range(74):
        mix.put(bubble(r, r.uniform(150, 620), r.uniform(0.06, 0.17)), r.uniform(0, 111), r.uniform(-0.9, 0.9), r.uniform(0.3, 1))
    return mix.master(3.2, -16.8)


THEMES = [termina_floor, nestiph_floor, slake_floor, gathering]


if __name__ == "__main__":
    main(THEMES, "dungeon")

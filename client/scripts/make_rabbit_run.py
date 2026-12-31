#!/usr/bin/env python3
"""Compose and perform the music of the Rabbit Run (DG-200): a music-hall chase, and what it turns into.

An original tune, played as a British dance band played one in 1939 and heard off the record: two
men singing it close together with no words, saxophones, a clarinet that answers them, a banjo and a
piano on the off beat. It is in the manner of the songs of that year and is none of them. It opens on
the first four notes of the victory theme, as every floor does, and the Hindmost has the same tune
with its third note crushed.
There is one of the chase for each time the rabbit has got away, each less right than the last.

Regenerate:  python3 client/scripts/make_rabbit_run.py [--chase] [--wav DIR]
Writes assets/music/dungeon_rabbit_run*.ogg and assets/music/boss_hindmost.ogg.
"""
import os
import sys
from concurrent.futures import ProcessPoolExecutor

import numpy as np

from make_bosses import Arena, clap
from make_dungeons import Desk, chord_at, fiddle, glass, glide, heart, make, pad, pluck, reed, shake, skin, tick, voicing, wood
from make_sfx import band, voice
from make_victory import RATE, bass, brass, choir, chord, crash, gong, harmony, held, hertz, kick, notes, snare, strings, tower_bell, war_drum

HOP = """C5:.5 F5:.5 G5:.5 C6:1 A5:.5 F5:.5 r:.5 | D6:.5 C6:.5 A5:.5 F5:1 A5:.5 C5:1 |
         D5:.5 F5:.5 Bb5:.5 D6:1 Bb5:.5 F5:.5 r:.5 | C6:.5 Bb5:.5 A5:.5 C5:1 F5:.5 A5:1 |
         G5:.5 Bb5:.5 E5:.5 G5:1 C5:.5 E5:.5 r:.5 | A5:.5 C6:.5 F5:.5 A5:1 C5:.5 F5:1 | """
ROUND = "B4:.5 D5:.5 G5:.5 B5:1 A5:.5 G5:.5 F5:.5 | E5:.5 F5:.5 G5:.5 Bb5:.5 C6:1 r:1"
HOME = "G5:.5 Bb5:.5 E5:.5 G5:.5 C6:.5 Bb5:.5 G5:.5 E5:.5 | F5:1 C6:.5 A5:.5 F5:1 r:1"
# The same tune as two men can sing it: fewer notes, an octave down, and a breath in every bar.
SUNG = """C4:.5 F4:.5 G4:.5 C5:1 A4:1 r:.5 | D5:1 C5:.5 A4:.5 F4:1.5 r:.5 | D4:.5 F4:.5 Bb4:.5 D5:1 Bb4:1 r:.5 | C5:1 Bb4:.5 A4:.5 F4:1.5 r:.5 |
          G4:.5 Bb4:.5 E4:.5 G4:1 E4:1 r:.5 | A4:.5 C5:.5 F4:.5 A4:1 F4:1 r:.5 | """
SUNG_ROUND = "D4:.5 G4:.5 B4:1 A4:.5 G4:1 r:.5 | E4:.5 F4:.5 G4:.5 Bb4:.5 C5:1.5 r:.5"
SUNG_HOME = "G4:.5 Bb4:.5 E4:.5 G4:.5 C5:1 Bb4:.5 G4:.5 | F4:1 C5:.5 A4:.5 F4:1.5 r:.5"
# What the clarinet says while they breathe.
ANSWER = """r:3 F5:.5 A5:.5 | C6:.5 r:2.5 F5:.5 Ab5:.5 | Bb5:.5 r:2.5 Bb5:.5 B5:.5 | C6:.5 A5:.5 F5:.5 r:1.5 G5:.5 A5:.5 |
            Bb5:.5 r:2.5 E5:.5 G5:.5 | C6:.5 r:2.5 A5:.5 Ab5:.5 | G5:.5 r:2.5 F5:.5 D5:.5 | E5:.5 r:1.5 C6:.5 Bb5:.5 G5:.5 E5:.5"""
CREEP = """D5:1 r:.5 D5:.25 E5:.25 F5:1 D5:1 | A5:1 r:.5 G#5:.5 A5:1 F5:1 | E5:1 r:.5 E5:.25 F5:.25 G5:1 E5:1 | C#5:1 E5:1 A5:1 r:1 |
           Bb5:1 r:.5 A5:.25 Bb5:.25 D6:1 Bb5:1 | G5:1 E5:1 C5:1 E5:1 |
           F5:.5 A5:.5 C6:.5 F6:1 C6:.5 A5:.5 F5:.5 | E5:.5 G5:.5 Bb5:.5 C6:.5 r:2"""

SOUR = """C5:.5 F5:.5 Gb5:.5 C6:1 Ab5:.5 F5:.5 r:.5 | Db6:.5 C6:.5 Ab5:.5 F5:1 Ab5:.5 C5:1 |
          Db5:.5 F5:.5 Bb5:.5 Db6:1 Bb5:.5 F5:.5 r:.5 | C6:.5 Bb5:.5 Ab5:.5 C5:1 F5:.5 Ab5:1 |
          Gb5:.5 Bb5:.5 E5:.5 G5:1 C5:.5 E5:.5 r:.5 | Ab5:.5 C6:.5 F5:.5 Ab5:1 C5:.5 F5:1 |
          Db5:.5 F5:.5 Gb5:.5 Bb5:1 Ab5:.5 Gb5:.5 F5:.5 | E5:.5 F5:.5 G5:.5 Bb5:.5 C6:1 r:1"""
SLOW = """C5:1 F5:1 Gb5:1 C6:2 Ab5:1 F5:2 | Db6:1 C6:1 Ab5:1 F5:2 Ab5:1 C5:2 |
          Gb5:1 Bb5:1 E5:1 G5:2 C5:1 E5:2 | Ab5:1 F5:1 Db5:1 C5:3 r:2"""


FLAT = {"A4": "Ab4", "D5": "Db5", "D4": "Db4"}


def soured(text):
    return " ".join(":".join((FLAT.get(name, name), beats)) for name, beats in (w.split(":") for w in text.replace("|", " ").split()))


# What each escape does to it, from none to four. The tune comes apart by degrees: strings slip,
# notes land a step out, a second clarinet follows that is neither with the first nor in its key,
# the harmony goes over to the Hindmost's, and the turntable cannot hold its speed.
BPM = (176, 184, 190, 196, 112)
WRONG = (0, 0.07, 0.18, 0.32, 0.45)
SLIP = (0, 0.07, 0.17, 0.28, 0.38)
GHOST = (0, 0.3, 0.5, 0.75, 0.9)
APART = (0, 0.18, 0.45, 0.9, 1.0)
LATE = (0, 0.03, 0.07, 0.13, 0.27)
WOW = (0.0009, 0.004, 0.011, 0.022, 0.038)
WORN = (0.55, 0.8, 1.2, 1.7, 2.4)
SWING = 0.62


class Band(Desk):
    """Every off beat comes late, as a dance band's does."""

    def put(self, x, beat, *a, **k):
        whole, part = divmod(beat, 1)
        late = part * SWING / 0.5 if part < 0.5 else SWING + (part - 0.5) * (1 - SWING) / 0.5
        super().put(x, whole + late, *a, **k)


def singer(r, m, secs, vel=0.8, first="oo"):
    """One man near the microphone, with a breath of vibrato once a note has settled."""
    env = held(secs, 0.035, 0.07, 0.93)
    t = np.arange(len(env)) / RATE
    sway = 0.006 * np.clip((t - 0.18) / 0.2, 0, 1) * np.sin(2 * np.pi * 5.3 * t + r.uniform(0, 6))
    pitch = hertz(m) * (1 + r.normal(0, 0.0015) + sway - 0.035 * np.exp(-t * 30))
    tongue = 1 - 0.8 * np.exp(-((t - 0.012) / 0.012) ** 2)
    return voice(pitch, [(0, first), (0.05, "oo"), (0.13, "ah"), (9, "ah")], r, 0.012, 1.25) * env * tongue * vel * 0.2


def sax(r, m, secs, vel=0.8):
    """The sweet kind: every note scooped, and a vibrato as wide as the lapels."""
    env = held(secs, 0.03, 0.07, 0.9)
    t, f = np.arange(len(env)) / RATE, hertz(m)
    sway = 0.011 * np.clip((t - 0.1) / 0.15, 0, 1) * np.sin(2 * np.pi * r.uniform(5.4, 6.0) * t + r.uniform(0, 6))
    phase = 2 * np.pi * np.cumsum(f * (1 + r.normal(0, 0.002) + sway - 0.03 * np.exp(-t * 26))) / RATE
    out = 0.0
    for k in range(1, min(18, int(8000 / f)) + 1):
        hz = k * f
        horn = 1 + 2.0 * np.exp(-((np.log(hz / 620) / 0.45) ** 2)) + 1.2 * np.exp(-((np.log(hz / 1500) / 0.35) ** 2))
        out = out + np.sin(phase * k) * horn / k / (1 + (hz / 3200) ** 2)
    return (out + 0.12 * band(r.noise(len(env) / RATE + 0.01)[: len(env)], 1200, 5000)) * env * vel * 0.16


def below(plan, at, m, steps):
    """The note of the chord `steps` under `m`, never nearer than a third."""
    root, shape = chord(chord_at(plan, at % 128))
    pcs = {(root + i) % 12 for i in shape}
    return [n for n in range(int(m) - 3, int(m) - 30, -1) if n % 12 in pcs][steps]


def section(mix, text, plan, play, at, voices, gain=0.8):
    """`text` with `voices` more under it, all moving together."""
    for beat, m, beats in notes(text)[0]:
        for k in range(voices + 1):
            note = m if k == 0 else below(plan, at + beat, m, k - 1)
            mix.put(play(note, beats * mix.beat * 0.92), at + beat, 0.3 * (k - voices / 2), gain if k else 1.0)


def shellac(x, lap):
    """Off a ten-inch record: no top, no bottom, hardly any left and right, and a needle in it."""
    n, r = x.shape[1], np.random.default_rng(78 + lap)
    level = np.sqrt((x**2).mean())
    middle, sides = x.mean(0), (x[0] - x[1]) / 2
    hz = np.fft.rfftfreq(n, 1 / RATE)
    tone = 1 / (1 + (130 / np.maximum(hz, 1)) ** 4) / (1 + (hz / 5600) ** 6) * (1 + 0.7 * np.exp(-((np.log(np.maximum(hz, 1) / 2100) / 0.55) ** 2)))
    cut = lambda s: np.fft.irfft(np.fft.rfft(s) * tone, n)
    middle, sides = np.tanh(cut(middle) / level * 0.42) / 0.42 * level, cut(sides) * 0.45
    dust = np.zeros(n)
    ticks = r.integers(0, n, int(n / RATE * 16 * WORN[lap]))
    dust[ticks] = r.normal(0, 1, len(ticks)) * r.exponential(1, len(ticks))
    turns = round(n / RATE * 78 / 60)
    for k in range(turns):
        dust[int((k + 0.3) * n / turns)] += 3.0 * WORN[lap]
    hiss = r.normal(0, 1, n) * (1 + 0.35 * np.sin(2 * np.pi * turns * np.arange(n) / n))
    needle = np.fft.irfft(np.fft.rfft(dust * 1.9 + hiss * 0.016 * WORN[lap]) / (1 + (900 / np.maximum(hz, 1)) ** 4) / (1 + (hz / 5200) ** 4), n)
    out = np.stack([middle + sides, middle - sides]) + needle * level
    out *= level / np.sqrt((out**2).mean())
    over = np.maximum(np.abs(out) - 0.7, 0)
    return np.sign(out) * (np.minimum(np.abs(out), 0.7) + 0.28 * np.tanh(over / 0.28))


def warp(x, depth):
    """A record that drags and hurries. It is back in step by the end, so the file still loops."""
    if not depth:
        return x
    n = x.shape[1]
    t = np.arange(n) / n
    secs = n / RATE
    slow, quick = round(secs / 3.9), round(secs / 1.1)
    read = np.arange(n) + n * depth * (np.sin(2 * np.pi * slow * t) / (2 * np.pi * slow) + 0.35 * np.sin(2 * np.pi * quick * t) / (2 * np.pi * quick))
    around = np.concatenate([x, x[:, :2]], axis=1)
    return np.array([np.interp(read % n, np.arange(n + 2), side) for side in around])


def backward(x, mix, at, beats):
    a, b, soft = int(at * mix.beat * RATE), int((at + beats) * mix.beat * RATE), int(0.012 * RATE)
    fade = np.ones(b - a)
    fade[:soft], fade[-soft:] = np.linspace(0, 1, soft), np.linspace(1, 0, soft)
    x[:, a:b] = x[:, a:b][:, ::-1] * fade


def chase(lap):
    """F major, two in a bar: sung, then played, then crept about in, then everybody."""
    mix = Band(BPM[lap], 128, 1939)
    r = mix.r
    luck = np.random.default_rng(1940 + lap)
    off = lambda m: m + (luck.choice([-1, 1]) if luck.random() < WRONG[lap] else 0) + luck.normal(0, 1) * SLIP[lap] * 0.6
    first, second = "F|F|Bb|F|C7|F|G7|C7", "F|F|Bb|F|C7|F|C7|F"
    middle = "Dm|Dm|A7|A7|Gm|C7|F|C7"
    opening, home, creep = HOP + ROUND, HOP + HOME, CREEP
    sung, sung_home = SUNG + SUNG_ROUND, SUNG + SUNG_HOME
    if lap >= 2:
        second, middle = "F|Fm|Bbm|F|C7|Fm|Gb|C7", "Dm|Dm|A7|Bbm|Gm|Gb|Fm|C7"
    if lap >= 3:
        first = second = "Fm|Fm|Bbm|Fm|C7|Fm|Gb|C7"
        home, sung_home = SOUR, soured(sung_home)
    if lap == 4:
        opening, sung = SOUR, soured(sung)
    plan = harmony(mix, "|".join((first, second, middle, second)), 4)
    down = -0.5 * lap if lap >= 3 else 0
    mix.part("first man", 2, -0.12, 0.12 + 0.12 * lap)
    for at, text in ((0, sung), (96, sung_home)):
        mix.line(text, lambda m, s: singer(r, off(m) + down * 0.3, s), at)
    mix.part("second man", -1.5, 0.16, 0.12 + 0.12 * lap)
    for at, text in ((0, sung), (96, sung_home)):
        for beat, m, beats in notes(text)[0]:
            mix.put(singer(r, off(below(plan, at + beat, m, 0)) - APART[lap], beats * mix.beat * 0.94), at + beat + LATE[lap])
    mix.part("saxes", 1, 0, 0.25 + 0.1 * lap)
    section(mix, home, plan, lambda m, s: sax(r, off(m) - 12, s), 32, 2)
    mix.part("saxes under", -8, 0, 0.3)
    section(mix, home, plan, lambda m, s: sax(r, off(m) - 12, s, 0.6), 96, 2)
    for at in range(0, 32, 4):
        for k, m in enumerate(voicing(chord_at(plan, at), 53, 3)):
            mix.put(sax(r, off(m), mix.beat * 3.4, 0.35), at, 0.3 * (k - 1), 0.6)
    mix.part("clarinet", -4, 0.35, 0.3 + 0.12 * lap)
    for at, text in ((0, ANSWER), (96, ANSWER)):
        mix.line(text, lambda m, s: reed(r, off(m), s * 0.8, 0.8), at)
    if lap:
        mix.part("follower", -13 + 3 * lap, -0.5, 0.4 + 0.1 * lap)
        for at, text in ((0, opening), (32, home), (96, home)):
            mix.line(text, lambda m, s: reed(r, off(m) - APART[lap], s * 0.8, 0.7), at + LATE[lap], 0, GHOST[lap])
    mix.part("bars", -9, -0.35, 0.3 + 0.15 * lap)
    ring = (lambda m, s: glass(off(m) + 12, s, 0.5)) if lap >= 3 else (lambda m, s: wood(off(m) + 12, 0.8, 0.35))
    for at in (32, 96):
        mix.line(home, ring, at)
    mix.part("mute", 0, 0.15, 0.3 + 0.1 * lap).line(creep, lambda m, s: brass(r, off(m), s * 0.7, 0.75, 1), 64)
    mix.part("creep", -4, -0.2, 0.3 + 0.1 * lap).line(creep, lambda m, s: reed(r, off(m), s * 0.5, 0.8), 64, up=-12)
    mix.line(creep, lambda m, s: pluck(r, off(m), 0.3, 0.6, 1.1, 5.0), 64 + LATE[lap], 0.5)
    mix.part("horns", -5, 0.35, 0.3)
    for bar in range(9, 16, 2):
        for beat, m in ((3, 69), (3.5, 72)):
            mix.put(brass(r, m - 0.25 * lap, 0.12 + 0.1 * lap, 0.8, 2, True), bar * 4 + beat)
    mix.part("banjo", -6, 0.3, 0.15)
    strings_off = (0, 0.5 * SLIP[lap], -1.3 * SLIP[lap], SLIP[lap])
    for at in range(1, 128, 2):
        chord_now = voicing(chord_at(plan, at), 57, 3)
        for k, m in enumerate(chord_now + [chord_now[0] + (1 if lap >= 3 else 12)]):
            mix.put(pluck(r, m + strings_off[k], 0.1, 0.7, 1.2, 11.0), at + (0.012 + 0.012 * lap) * k)
    mix.part("piano", -7, -0.3, 0.2)
    for at in range(1, 128, 2):
        for k, m in enumerate(voicing(chord_at(plan, at), 62, 3)):
            mix.put(pluck(r, m + strings_off[k], 0.16, 0.8, 0.9, 6.0), at)
    mix.part("oom", -3, 0, 0.12).roots(plan, lambda m: pluck(r, m - 0.5 * SLIP[lap], 0.4, 1.0, 0.6, 3.0), 36, ((0, 0), (2, 6 if lap >= 3 else 7)))
    mix.part("tuba", -6, 0.1, 0.12).roots(plan, lambda m: brass(r, m - 0.5 * SLIP[lap], mix.beat * 0.6, 0.55, 1, True), 41, ((0, 0), (2, 6 if lap >= 3 else 7)))
    mix.part("feet", -11, 0, 0.25)
    limp = ("x.xxx.x.", "x.xxx.x.", "x.xxx..x", "x.xx..x.x.x", "x....x..")[lap]
    mix.drum(limp, 0.5, {"x": lambda: tick(r, 900, 0.8)}, 32, 64)
    mix.drum("x...x...", 0.5, {"x": lambda: tick(r, 700, 0.8)}, 64, 96)
    mix.drum(limp[:-1] + "x", 0.5, {"x": lambda: tick(r, 1000, 0.8)}, 96, 128)
    if lap < 4:
        mix.part("brush", -12, -0.2, 0.15).drum(".oxo", 1, {"o": lambda: snare(r, 0.5), "x": lambda: shake(r, 0.5, 0.2)}, 0, 88)
        mix.drum(".o.o.ooo", 1, {"o": lambda: snare(r, 0.6)}, 96, 128)
        mix.part("gun", -3, 0.2, 0.35)
        for at in (30, 62, 94, 95, 126):
            mix.put(snare(r, 1.0, 0.16), at)
            mix.put(skin(r, 150, 0.9, 0.2, 0.4), at)
    mix.part("slide", -8 + lap, 0.2, 0.4)
    for at, text in ((61, "F5:.5 F4:1"), (93, "C5:.5 C6:1.5")):
        mix.put(glide(r, text, mix.beat * (1 + 0.4 * lap), 0.7), at)
    if lap >= 2:
        mix.part("under it", (-13, -9, -5)[lap - 2], 0, 0.7)
        for at in range(0, 128, 8):
            for k, m in enumerate((41, 47.1, 54.15)[: lap]):
                mix.put(pad(r, m, 8 * mix.beat, 0.8, 600), at, 0.5 * (-1) ** k)
    if lap >= 3:
        mix.part("voices", (-7, -3)[lap - 3], 0, 0.9)
        for at in (0, 64) if lap == 3 else (0, 32, 64, 96):
            mix.line(SLOW, lambda m, s: choir(r, m - 0.3, s, 0.9), at, -0.3)
            mix.line(SLOW, lambda m, s: choir(r, m - 6 + 0.2, s, 0.7), at + 0.5, 0.4, 0.7)
        mix.part("heart", (-9, -4)[lap - 3], 0, 0.3).drum("X..x....", 0.5, {"X": lambda: heart(1.0), "x": lambda: heart(0.6)})
        Arena.again(mix, 40, 41, 1)
        Arena.again(mix, 40, 42, 1)
        Arena.stop(mix, 59, 1)
    x = mix.master(1.1 + 0.6 * lap, -16.0)
    for at in ((), (), (), (60, 108), (28, 60, 92, 116))[lap]:
        backward(x, mix, at, 4)
    return shellac(warp(x, WOW[lap]), lap)


def rabbit_run():
    return chase(0)


def rabbit_run_1():
    return chase(1)


def rabbit_run_2():
    return chase(2)


def rabbit_run_3():
    return chase(3)


def rabbit_run_4():
    return chase(4)


def hindmost():
    """F minor: the chase again on a box that is running down, and then all of it at once."""
    mix = Arena(152, 160, 200)
    r = mix.r
    eight, wide = "Fm|Fm|Bbm|Fm|C7|Fm|Gb|C7", "Fm|Fm|Fm|Fm|Gb|C7|Fm|Fm"
    plan = harmony(mix, "|".join((eight, eight, wide, eight, eight)), 4)
    mix.part("box", 0, 0, 0.7).line(SOUR, lambda m, s: glass(m + 12, s, 0.7), 0, -0.2)
    mix.line(SOUR, lambda m, s: glass(m + 12.4, s, 0.5), 0.06, 0.4, 0.6)
    mix.line(SOUR, lambda m, s: glass(m + 12, s, 0.6), 128, 0.3)
    mix.part("reeds", -1, 0.1, 0.35).line(SOUR, lambda m, s: reed(r, m, s * 0.8, 0.9, False), 32)
    mix.line(SOUR, lambda m, s: reed(r, m - 0.35, s * 0.8, 0.7, False), 32, -0.4)
    mix.line(SOUR, lambda m, s: reed(r, m, s * 0.8, 0.9, False), 96, 0.2)
    mix.part("brass", 1, 0, 0.45)
    mix.brasses(SLOW, plan, 64, 1.0, up=-12)
    mix.brasses(SOUR, plan, 128, 0.95)
    mix.part("voices", -4, 0, 0.8).line(SLOW, lambda m, s: choir(r, m, s, 1.0), 64)
    mix.line(SOUR, lambda m, s: choir(r, m, s, 0.8), 128, 0, 0.7)
    mix.part("wail", -6, 0, 0.8)
    for at, side in ((48, -0.6), (112, 0.6), (144, -0.3)):
        mix.put(glide(r, "C5:2 Gb5:3 F5:3 | Ab5:3 G5:2 E5:3", mix.beat, 0.8), at, side)
    mix.part("run", -5, 0, 0.25).chug(plan, "XxxXxxXx", 0.5, 48, 3, 32, 64)
    mix.chug(plan, "X.x.X.x.", 0.5, 48, 3, 64, 96)
    mix.chug(plan, "XxxXxxXx", 0.5, 48, 3, 96, 160)
    mix.part("ground", -7, 0, 0.2).roots([p for p in plan if p[0] >= 32], lambda m: bass(r, m, 0.3, 1.0, 0.7), 29, ((0, 0), (1, 0), (2, 7), (3, 1)))
    mix.part("dark", -11, 0, 0.5).chords(plan, lambda m, s: pad(r, m, s, 0.8, 700), 41, 3)
    mix.part("feet", -4, 0, 0.25)
    mix.drum("X..x....", 0.5, {"X": lambda: heart(1.0), "x": lambda: heart(0.6)}, 0, 32)
    gallop = {"X": lambda: war_drum(r, 0.9, 0.6), "x": lambda: skin(r, 110, 0.7, 0.25, 0.4), "o": lambda: snare(r, 0.9)}
    mix.drum("X.xXo.xxX.xXo.xo", 0.25, gallop, 32, 64)
    mix.drum("X...x...X.x.o...", 0.25, gallop, 64, 96)
    mix.drum("X.xXo.xxX.xXoxxo", 0.25, gallop, 96, 160)
    mix.part("kicks", -9, 0, 0.1).drum("x.", 1, {"x": lambda: kick(1.0)}, 96, 160)
    mix.part("claps", -12, 0.4, 0.4).drum(".x", 1, {"x": lambda: clap(r, 1.0)}, 128, 160)
    mix.part("turn", -5, 0, 0.7)
    for at in (32, 64, 96, 128):
        mix.put(crash(r, 0.9), at, 0.3)
        mix.put(gong(r, 0.8), at, -0.3)
    for at, m in ((0, 41), (16, 42), (72, 41), (88, 42)):
        mix.put(tower_bell(m, 0.7, 5.0), at)
    mix.part("bows", -9, -0.5, 0.4).line(SOUR, lambda m, s: strings(r, m, s, 0.9, 0.03), 128, up=-12)
    mix.again(100, 104, 2)
    mix.again(100, 106, 2)
    mix.stop(127, 1)
    return mix.master(2.0, -14.8)


if __name__ == "__main__":
    wav = sys.argv[sys.argv.index("--wav") + 1] if "--wav" in sys.argv else None
    if wav:
        os.makedirs(wav, exist_ok=True)
    only_chase = "--chase" in sys.argv
    runs = [(play, "dungeon", wav) for play in (rabbit_run, rabbit_run_1, rabbit_run_2, rabbit_run_3, rabbit_run_4)]
    with ProcessPoolExecutor(3) as pool:
        for line in pool.map(make, runs + [(hindmost, "boss", wav)] * (not only_chase)):
            print(line, flush=True)

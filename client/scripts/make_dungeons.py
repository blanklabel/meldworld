#!/usr/bin/env python3
"""Compose and perform a looping theme for each kind of dungeon floor, with `make_victory.py`'s orchestra.

Each has its own scale, meter and instruments, and each opens on the first four notes of the
victory theme (5-1-2-5), so that winning sounds like the answer to wherever you were.

Regenerate:  python3 client/scripts/make_dungeons.py [theme ...] [--wav DIR]
Writes assets/music/dungeon_<theme>.ogg.
"""
import os
import sys
from concurrent.futures import ProcessPoolExecutor

import numpy as np

import vorbis
from make_sfx import OUT as SFX, RATE, band, bar, bubble, strike, thump, ts, water_drop
from make_victory import (CHORDS, Mix, bass, brass, chord, chord_at, choir, gong, harmony, held, hertz,
                          notes, strings, tower_bell, voicing, war_drum, write)

CHORDS.update({"dim": (0, 3, 6), "sus": (0, 5, 7), "maj7": (0, 4, 7, 11), "m7": (0, 3, 7, 10)})


def pluck(r, m, secs, vel=0.7, bright=0.9, decay=2.0, bend=0.0):
    """Harp to oud: `bright` is how many overtones the finger finds, `decay` how fast it dies."""
    f, n = hertz(m), min(3.2, max(secs, 0.25) + 5 / decay * 0.5)
    t, out = ts(n), 0.0
    phase = 2 * np.pi * f * (t + bend * (1 - np.exp(-t * 30)) / 30)
    for k in range(1, min(18, int(11000 / f)) + 1):
        out = out + np.sin(phase * k * (1 + 0.00008 * k * k)) / k ** (2.0 - bright) * np.exp(-t * decay * (0.6 + 0.4 * k))
    nail = band(r.noise(n), 900, 5000) * np.exp(-t * 190)
    return (out + 0.25 * nail) * np.minimum(t / 0.002, 1) * np.clip((n - t) / 0.08, 0, 1) * vel * 0.4


def flute(r, m, secs, vel=0.7, breath=0.10):
    env = held(secs, 0.055, 0.10, 0.92)
    t, f = np.arange(len(env)) / RATE, hertz(m)
    vib = 0.005 * np.clip((t - 0.25) / 0.3, 0, 1) * np.sin(2 * np.pi * r.uniform(4.6, 5.3) * t)
    phase = 2 * np.pi * np.cumsum(f * (1 + vib - 0.012 * np.exp(-t * 45))) / RATE
    tone = sum(a * np.sin(phase * k) for k, a in ((1, 1), (2, 0.32), (3, 0.13), (4, 0.04)))
    air = band(r.noise(len(env) / RATE + 0.01)[: len(env)], f * 1.5, min(f * 6, 12000)) * (1 + 3 * np.exp(-t * 28))
    return (tone + breath * 6 * air) * env * vel * 0.3


def reed(r, m, secs, vel=0.7, odd=True):
    """A clarinet, or with `odd` off the two beating reeds of an accordion."""
    env = held(secs, 0.05, 0.09, 0.95)
    t, f, out = np.arange(len(env)) / RATE, hertz(m), 0.0
    for cents in (0,) if odd else (-7, 7):
        phase = 2 * np.pi * f * 2 ** (cents / 1200) * t + r.uniform(0, 6)
        phase = phase + 0.12 * np.clip((t - 0.3) / 0.3, 0, 1) * np.sin(2 * np.pi * 5 * t)
        for k in range(1, min(16, int(9000 / f)) + 1):
            out = out + np.sin(phase * k) / k ** 1.15 * (0.12 if odd and k % 2 == 0 else 1) / (1 + (k * f / 3000) ** 2)
    return out * env * vel * (0.35 if odd else 0.2)


def fiddle(r, m, secs, vel=0.8):
    env = held(secs, 0.06, 0.10, 0.93)
    t, f = np.arange(len(env)) / RATE, hertz(m)
    vib = 0.007 * np.clip((t - 0.15) / 0.25, 0, 1) * np.sin(2 * np.pi * r.uniform(5.2, 5.9) * t)
    phase = 2 * np.pi * np.cumsum(f * (1 + vib - 0.03 * np.exp(-t * 32))) / RATE
    out = 0.0
    for k in range(1, min(22, int(11000 / f)) + 1):
        hz = k * f
        body = 1 + 1.3 * np.exp(-((np.log(hz / 520) / 0.4) ** 2)) + 1.1 * np.exp(-((np.log(hz / 2600) / 0.4) ** 2))
        out = out + np.sin(phase * k) / k * body
    return (out + 0.5 * band(r.noise(len(env) / RATE + 0.01)[: len(env)], 2000, 7000)) * env * vel * 0.2


def glass(m, secs, vel=0.6):
    f, n = hertz(m), min(secs + 1.6, 4.0)
    x = strike(n, [(f, 1), (f * 2.0, 0.25), (f * 2.76, 0.4), (f * 5.4, 0.14)], 1.5, 0.8)
    return x * np.minimum(ts(n) / 0.004, 1) * vel * 0.4


def wood(m, vel=0.7, secs=0.5):
    f = hertz(m)
    return strike(secs, [(f, 1), (f * 3.93, 0.35), (f * 9.2, 0.1)], 9.0, 1.2) * np.minimum(ts(secs) / 0.002, 1) * vel * 0.6


def pipe(m, secs, vel=0.6):
    env = held(secs, 0.035, 0.16, 1.0)
    t, f = np.arange(len(env)) / RATE, hertz(m)
    ranks = ((0.5, 0.5), (1, 1), (2, 0.7), (3, 0.3), (4, 0.4), (6, 0.16), (8, 0.18))
    return sum(a * np.sin(2 * np.pi * f * k * t + k) for k, a in ranks if f * k < 12000) * env * vel * 0.2


def pad(r, m, secs, vel=0.6, dark=1200, players=4):
    n = secs + 0.9
    t, out = ts(n), 0.0
    env = np.clip(t / 0.8, 0, 1) ** 1.5 * np.clip((n - t) / 1.1, 0, 1) ** 1.5
    for _ in range(players):
        phase = 2 * np.pi * hertz(m) * (1 + r.normal(0, 0.003)) * t + r.uniform(0, 6)
        for k in range(1, 9):
            out = out + np.sin(phase * k) / k / (1 + (k * hertz(m) / dark) ** 2)
    return out * env * vel * 0.12


def glide(r, text, beat, vel=0.8):
    """One unbroken voice that slides between its notes, for something that is not breathing."""
    line, beats = notes(text)
    n = int(beats * beat * RATE)
    want, loud, t = np.zeros(n), np.zeros(n), np.arange(n) / RATE
    for at, m, length in line:
        a, b = int(at * beat * RATE), int((at + length) * beat * RATE)
        want[a:], loud[a:b] = m, 1
    lag = np.exp(-np.arange(int(0.4 * RATE)) / (0.05 * RATE))
    want = np.convolve(np.r_[np.full(len(lag), want[0]), want], lag / lag.sum())[len(lag) : len(lag) + n]
    soft = np.hanning(int(0.16 * RATE))
    loud = np.convolve(loud, soft / soft.sum(), "same")
    phase = 2 * np.pi * np.cumsum(hertz(want + 0.18 * np.sin(2 * np.pi * 5.1 * t))) / RATE
    return sum(a * np.sin(phase * k) for k, a in ((1, 1), (2, 0.35), (3, 0.2), (4, 0.06))) * loud * vel * 0.4


def skin(r, f, vel=1.0, secs=0.45, slap=0.4):
    """A hand on a drum: low `f` with little slap is the palm, high with more is the fingers."""
    head = band(r.noise(secs), f * 4, min(f * 30, 9000)) * np.exp(-ts(secs) * 60)
    return (thump(f, secs, 11, 2.0) + slap * 2 * head) * vel * 0.8


def shake(r, vel=1.0, secs=0.09, lo=4500, hi=12000):
    t = ts(secs)
    return band(r.noise(secs), lo, hi) * np.minimum(t / 0.012, 1) * np.exp(-t * 45) * vel


def tick(r, f, vel=1.0):
    secs = 0.07
    return (strike(secs, [(f, 1), (f * 2.3, 0.6), (f * 3.7, 0.3)], 60) + band(r.noise(secs), 2500, 9000) * np.exp(-ts(secs) * 220)) * vel * 0.4


def anvil(r, f=620, vel=1.0, secs=1.4):
    parts = [(f * k, 1 / (1 + i * 0.3)) for i, k in enumerate((1, 1.51, 2.34, 3.17, 4.61, 6.02))]
    return (strike(secs, parts, 3.4, 0.9) + band(r.noise(secs), 2000, 9000) * np.exp(-ts(secs) * 90)) * vel * 0.25


def gust(r, secs, lo, hi, vel=1.0):
    return band(r.noise(secs), lo, hi) * np.sin(np.pi * ts(secs) / secs) ** 2 * vel


def heart(vel=1.0):
    return thump(62, 0.4, 13, 1.6) * vel


class Desk(Mix):
    """A `Mix` in named parts, each brought to the loudness it asks for whatever plays it."""

    def __init__(self, bpm, beats, seed):
        super().__init__(bpm, beats, seed)
        self.parts, self.now = {}, None

    def part(self, name, level, pan=0.0, room=0.3):
        self.now = name
        self.parts[name] = (np.zeros((2, self.n)), level, pan, room)
        return self

    def put(self, x, beat, pan=0.0, gain=1.0, room=None):
        side, _, middle, _ = self.parts[self.now]
        i = (int(beat * self.beat * RATE) + np.arange(len(x))) % self.n
        lean = np.clip(middle + pan, -1, 1)
        for ear, g in enumerate((np.cos((lean + 1) * np.pi / 4), np.sin((lean + 1) * np.pi / 4))):
            np.add.at(side[ear], i, x * g * gain)

    def chords(self, plan, play, low, count, spread=0.6, gain=1.0):
        for at, beats, name in plan:
            for k, m in enumerate(voicing(name, low, count)):
                self.put(play(m, beats * self.beat), at, spread * (-1) ** k * (0.4 + 0.2 * k), gain)

    def roots(self, plan, play, low, hits):
        """`hits` is (beat, steps up from the root) for each note of every chord."""
        for at, beats, name in plan:
            root = low + (chord(name)[0] - low) % 12
            for b, up in hits:
                if b < beats:
                    self.put(play(root + up), at + b)

    def arp(self, plan, play, low, count, order, step, start=0.0, end=None, sway=0.0):
        end = self.beats if end is None else end
        for k in range(int(round((end - start) / step))):
            if order[k % len(order)] is None:
                continue
            at = start + k * step
            m = voicing(chord_at(plan, at), low, count)[order[k % len(order)]]
            self.put(play(m), at, sway * np.sin(k * 0.9), 1.0 if k % len(order) == 0 else 0.8)

    def drum(self, pattern, step, sounds, start=0.0, end=None):
        """'x..o' with a sound for each letter, over and over from `start` to `end`."""
        end = self.beats if end is None else end
        for k in range(int(round((end - start) / step))):
            hit = pattern[k % len(pattern)]
            if hit in sounds:
                self.put(sounds[hit](), start + k * step)

    def master(self, secs=2.0, level=-16.5):
        hz = np.fft.rfftfreq(self.n, 1 / RATE)
        hear = hz**2 / (hz**2 + 110**2) * (1 + 0.6 * np.exp(-((np.log(np.maximum(hz, 1) / 3000) / 0.7) ** 2)))
        block = RATE // 10
        for x, want, _, room in self.parts.values():
            heard = np.stack([np.fft.irfft(np.fft.rfft(s) * hear, self.n) for s in x])
            power = (heard[:, : self.n // block * block] ** 2).sum(0).reshape(-1, block).mean(1)
            live = power[power > power.max() * 1e-3]
            gain = 10 ** (want / 20) / np.sqrt(live.mean())
            self.dry += x * gain
            self.wet += x * gain * room
        return super().master(secs, level)


def forest():
    """D dorian: a harp under a flute, curious more than afraid. The first dungeon anyone sees."""
    mix = Desk(100, 80, 21)
    r = mix.r
    plan = harmony(mix, "Dm|C|Dm|G|Dm|F|C|Am|F|C|G|Dm|F|C|Em|Am|Dm|G|Dm|Am", 4)
    lead = """A4:.5 D5:.5 E5:.5 A5:1.5 G5:.5 F5:.5 | G5:1 E5:.5 C5:1.5 D5:1 | A4:.5 D5:.5 E5:.5 F5:1.5 E5:.5 D5:.5 | B4:3 r:1 |
              A4:.5 D5:.5 E5:.5 A5:1.5 B5:.5 C6:.5 | A5:1.5 F5:.5 C5:1 F5:1 | G5:1 E5:1 D5:.5 C5:.5 G4:1 | A4:3 r:1"""
    answer = """C5:1.5 D5:.5 F5:1 A5:1 | G5:1.5 E5:.5 C5:2 | B4:1 D5:1 G5:1 B5:1 | A5:3 F5:1 |
                C6:1.5 A5:.5 F5:1 A5:1 | G5:1 E5:1 C5:1 E5:1 | G5:1.5 E5:.5 B4:2 | C5:1 B4:1 A4:2"""
    last = "r:2 A4:.5 D5:.5 E5:1 | B4:3 r:1 | r:2 A4:.5 D5:.5 F5:1 | E5:3 r:1"
    mix.part("lead", 0, 0.15, 0.4).line(lead, lambda m, s: flute(r, m, s))
    mix.line(last, lambda m, s: flute(r, m, s, 0.6), 64)
    mix.part("answer", -1, -0.2, 0.4).line(answer, lambda m, s: fiddle(r, m, s), 32, up=-12)
    mix.line(answer, lambda m, s: flute(r, m, s, 0.35), 32, 0.4)
    mix.part("harp", -6, 0, 0.4).arp(plan, lambda m: pluck(r, m, 0.6), 50, 6, (0, 2, 3, 4, 5, 4, 3, 2), 0.5, sway=0.5)
    mix.part("strings", -11, 0, 0.5).chords(plan, lambda m, s: pad(r, m, s), 53, 4)
    mix.part("bass", -7, 0, 0.1).roots(plan, lambda m: pluck(r, m, 0.9, 0.9, 0.5, 2.2), 36, ((0, 0), (1.5, 7), (2.5, 12)))
    hand = {"o": lambda: skin(r, 88, 0.9, slap=0.1), "t": lambda: skin(r, 240, 0.5, 0.2)}
    mix.part("drum", -10, -0.3, 0.25).drum("o..t..o.o..t.t..", 0.25, hand, 0, 64)
    mix.part("shaker", -20, 0.5, 0.2).drum("xoxo", 0.5, {"x": lambda: shake(r, 0.6), "o": lambda: shake(r)}, 32, 64)
    mix.part("water", -15, 0, 0.8)
    for beat, side in ((3, 0.7), (14.5, -0.6), (31, 0.3), (47.5, -0.8), (65, 0.6), (67.5, -0.4), (73, 0.8), (78.5, -0.7)):
        mix.put(water_drop(), beat, side)
    return mix.master(2.4)


def desert():
    """D hijaz over a drone: an oud, a reed flute and a maqsum on hand drums."""
    mix = Desk(96, 80, 22)
    r = mix.r
    plan = harmony(mix, "D|D|Eb|D|D|Cm|Eb|D|Gm|Gm|D|D|Cm|Eb|D|D|D|D|Eb|D", 4)
    lead = """A4:.5 D5:.5 Eb5:.5 A5:1.5 G5:.25 F#5:.25 Eb5:.5 | D5:2.5 r:.5 Eb5:.25 F#5:.25 G5:.5 | Bb5:1 A5:.5 G5:1 Eb5:.5 G5:1 | F#5:3 r:1 |
              A4:.5 D5:.5 Eb5:.5 A5:1.5 Bb5:.5 A5:.5 | C6:1 Bb5:.5 A5:.5 G5:1 Eb5:1 | G5:.75 A5:.25 G5:.5 F#5:.5 Eb5:2 | D5:3 r:1"""
    solo = """G4:.5 A4:.5 Bb4:.5 D5:1.5 C5:.5 Bb4:.5 | A4:.5 Bb4:.5 G4:3 | F#4:.5 G4:.5 A4:.5 D5:1.5 C5:.5 A4:.5 | F#4:3 r:1 |
              G4:.5 C5:.5 Eb5:1 D5:.5 C5:.5 Bb4:.5 C5:.5 | Bb4:1 G4:1 Eb5:1 Bb4:1 | A4:.5 D5:.5 Eb5:.5 D5:.5 C5:.5 Bb4:.5 A4:.5 G4:.5 | F#4:1 Eb4:1 D4:2"""
    riff = """D4:.5 D4:.25 Eb4:.25 F#4:.5 G4:.5 A4:1 r:1 | D4:.5 D4:.25 Eb4:.25 F#4:.5 A4:.5 D5:1 r:1 |
              Eb4:.5 G4:.25 Bb4:.25 Eb5:.5 D5:.5 C5:.5 Bb4:.5 A4:.5 G4:.5 | F#4:.5 G4:.25 F#4:.25 Eb4:1 D4:2"""
    oud = lambda m, s: pluck(r, m, s, 0.8, 1.15, 3.4, 0.03)
    mix.part("lead", 0, 0.2, 0.45).line(lead, lambda m, s: flute(r, m, s, 0.7, 0.2))
    mix.part("oud", -1, -0.25, 0.25).line(lead, oud, up=-12, gain=0.6)
    mix.line(solo, oud, 32)
    mix.line(riff, oud, 64)
    mix.part("drone", -9, 0, 0.4).chords([(b, 8, "Dsus") for b in range(0, 80, 8)], lambda m, s: reed(r, m, s, 0.6, False), 38, 3)
    mix.part("strings", -11, 0, 0.5).chords([p for p in plan if p[0] >= 32], lambda m, s: pad(r, m, s), 55, 3)
    hands = {"d": lambda: skin(r, 74, 1.0, 0.5, 0.15), "t": lambda: skin(r, 330, 0.55, 0.16, 0.8), "k": lambda: skin(r, 330, 0.25, 0.12, 0.8)}
    mix.part("drum", -5, 0, 0.2).drum("d.t.k.t.d.k.t.kk", 0.25, hands, 8)
    mix.part("riq", -17, 0.5, 0.25).drum("x.oxx.o.", 0.25, {"x": lambda: shake(r, 1, 0.12, 6000, 14000), "o": lambda: shake(r, 0.5)}, 32)
    mix.part("wind", -19, 0, 0.3)
    for beat, side in ((0, -0.7), (14, 0.7), (30, -0.4), (46, 0.6), (62, -0.7)):
        mix.put(gust(r, 7, 400, 1600), beat, side)
    return mix.master(1.9)


def ashfall():
    """C minor: low brass over war drums and an ostinato that keeps leaning on its semitone."""
    mix = Desk(84, 64, 23)
    r = mix.r
    plan = harmony(mix, "Cm|Cm|Ab|G|Cm|Cm|Db|G|Fm|Cm|Db|Ab|Fm|Cm|Db|G", 4)
    lead = """G3:1 C4:1 D4:.5 G4:1.5 | F4:1 Eb4:.5 D4:.5 C4:2 | Eb4:1 Ab4:2 G4:1 | D4:3 r:1 |
              G3:1 C4:1 D4:.5 G4:1.5 | Ab4:1 G4:.5 F4:.5 Eb4:2 | F4:1 Ab4:1 Db5:2 | B4:3 r:1"""
    answer = """C5:2 Ab4:1 F4:1 | G4:3 Eb4:1 | F4:1 Ab4:1 Db5:2 | C5:3 r:1 |
                C5:1 Db5:1 C5:1 Ab4:1 | G4:2 Eb4:2 | Db5:2 F5:2 | D5:2 B4:2"""
    mix.part("lead", 0, -0.15, 0.4).line(lead, lambda m, s: brass(r, m, s, 0.85, 3))
    mix.line(answer, lambda m, s: brass(r, m, s, 0.85, 2), 32, up=-12)
    mix.part("choir", -3, 0.15, 0.6).line(answer, lambda m, s: choir(r, m, s, 0.8), 32)
    mix.part("under", -12, 0, 0.5).chords(plan, lambda m, s: pad(r, m, s, 0.6, 700), 43, 4)
    mix.part("engine", -9, 0, 0.15)
    for at, beats, name in plan:
        root = 36 + (chord(name)[0] - 36) % 12
        for k, up in enumerate((0, 0, 12, 0, 1, 0, 3, 1)):
            mix.put(bass(r, root + up, mix.beat * 0.45, 0.8 if k % 4 else 1.0, 0.6), at + k / 2)
    mix.part("bows", -5, 0.3, 0.3)
    for at, beats, name in plan:
        root = 48 + (chord(name)[0] - 48) % 12
        for k, up in enumerate((0, 0, 12, 0, 1, 0, 3, 1)):
            mix.put(strings(r, root + up, mix.beat * 0.22, 0.8 if k % 4 else 1.0, 0.012), at + k / 2)
    mix.part("drums", -11, 0, 0.35)
    for start in range(0, 64, 4):
        for b, v in ((0, 1), (0.75, 0.5), (1.5, 0.8), (2.5, 0.6), (3, 0.9)) if start % 16 < 12 else ((0, 1), (1.5, 0.7), (3, 0.6), (3.25, 0.7), (3.5, 0.8), (3.75, 0.9)):
            mix.put(war_drum(r, v), start + b, 0.25 * (-1) ** int(b * 4))
    mix.part("anvil", -9, 0.4, 0.5)
    for start in range(32, 64, 4):
        mix.put(anvil(r, 540), start + 2)
        mix.put(anvil(r, 700, 0.5), start + 3.5, -0.7)
    mix.part("gong", -10, 0, 0.4)
    for start in (0, 32):
        mix.put(gong(r, 1.0), start)
    mix.part("embers", -22, 0, 0.3)
    for _ in range(150):
        mix.put(shake(r, r.uniform(0.2, 1), 0.02, 2500, 11000), r.uniform(0, 63), r.uniform(-0.9, 0.9))
    return mix.master(2.2, -16.0)


def tundra():
    """E minor, slow and mostly empty: glass, a far choir and the wind."""
    mix = Desk(68, 64, 24)
    r = mix.r
    plan = harmony(mix, "Em|C|G|D|Em|C|Am|B|C|G|Am|Em|C|D|Em|Em", 4)
    lead = """B4:1 E5:1 F#5:1 B5:1 | G5:3 r:1 | B4:1 D5:1 G5:1 A5:1 | F#5:3 r:1 | B4:1 E5:1 F#5:1 B5:1 | C6:2 B5:1 G5:1 |
              A5:1.5 G5:.5 E5:1 C5:1 | D#5:3 r:1 | E5:2 G5:2 | D5:3 B4:1 | C5:1 E5:1 A5:2 | G5:3 r:1 | E5:1 G5:1 C6:2 | A5:1 F#5:1 D5:2 | E5:3 r:1 | r:4"""
    second = "r:32 | C5:2 E5:2 | B4:3 G4:1 | A4:2 C5:2 | B4:3 r:1 | C5:2 E5:2 | F#4:2 A4:2 | G4:4 | r:4"
    mix.part("lead", 0, 0.1, 0.6).line(lead, lambda m, s: glass(m, s))
    mix.part("breath", -4, -0.1, 0.6).line(lead, lambda m, s: flute(r, m, s, 0.6, 0.16))
    mix.part("choir", -7, -0.3, 0.8).line(second, lambda m, s: choir(r, m, s, 0.6))
    mix.part("strings", -7, 0, 0.6).chords(plan, lambda m, s: pad(r, m, s, 0.6, 1500), 52, 5)
    mix.part("ice", -14, 0, 0.7).arp(plan, lambda m: glass(m, 0.4, 0.5), 76, 5, (0, None, 2, 4, None, 3, 1, None), 0.5, sway=0.8)
    mix.part("low", -9, 0, 0.3).chords(plan, lambda m, s: pad(r, m, s, 0.8, 500), 38, 1)
    mix.part("drum", -13, 0, 0.7)
    for start in range(0, 64, 8):
        mix.put(war_drum(r, 0.8, 1.4), start)
        mix.put(war_drum(r, 0.4, 1.2), start + 5.5)
    mix.part("wind", -14, 0, 0.3)
    for k, beat in enumerate(range(0, 64, 7)):
        mix.put(gust(r, 9, 350 + 90 * (k % 3), 1100 + 300 * (k % 3)), beat, 0.7 * (-1) ** k)
    return mix.master(3.2, -17.0)


def mire():
    """G minor in five, so the ground is never quite where the foot lands."""
    mix = Desk(100, 80, 25)
    r = mix.r
    plan = harmony(mix, "Gm|Gm|Eb|Gm|Gm|Cm|Eb|D|Cm|Gm|Db|Gm|Cm|Eb|D7|D7", 5)
    lead = """D4:.5 G4:.5 A4:1 D5:2 Db5:1 | Bb4:1 A4:.5 G4:3.5 | Eb4:1 G4:1 Bb4:2 A4:1 | G4:4 r:1 |
              D4:.5 G4:.5 A4:1 D5:2 Eb5:1 | C5:1.5 Bb4:.5 G4:2 Eb4:1 | Bb4:1 G4:1 Eb4:1 Bb3:2 | A3:2 F#4:2 r:1"""
    answer = """Eb5:2 C5:1 G4:2 | D5:3 Bb4:2 | Db5:2 Ab4:1 F4:2 | G4:4 r:1 |
                C5:1 Eb5:1 G5:2 F5:1 | Eb5:2 Bb4:1 G4:2 | F#4:1 A4:1 C5:1 Eb5:2 | D5:3 r:2"""
    mix.part("lead", 0, -0.15, 0.35).line(lead, lambda m, s: reed(r, m, s))
    mix.line(answer, lambda m, s: reed(r, m, s, 0.6), 40, up=-12)
    mix.part("answer", -2, 0.3, 0.5).line(answer, lambda m, s: flute(r, m, s, 0.6, 0.18), 40)
    mix.part("marimba", -5, 0.2, 0.3).arp(plan, lambda m: wood(m), 55, 4, (0, None, 2, 1, None, 0, 3, None, 2, 1), 0.5, sway=0.4)
    mix.part("bass", -5, 0, 0.15).roots(plan, lambda m: pluck(r, m, 0.8, 0.9, 0.4, 2.6), 36, ((0, 0), (1.5, 0), (3, 7), (4.5, 6)))
    mix.part("under", -13, 0, 0.5).chords(plan, lambda m, s: pad(r, m, s, 0.6, 800), 50, 3)
    mud = {"o": lambda: skin(r, 66, 0.9, 0.5, 0.1), "t": lambda: skin(r, 190, 0.5, 0.2, 0.3), "x": lambda: shake(r, 0.5, 0.14, 1500, 6000)}
    mix.part("drum", -9, -0.2, 0.3).drum("o.xt.xo.tx", 0.5, mud)
    mix.part("bubbles", -14, 0, 0.4)
    for _ in range(46):
        mix.put(bubble(r, r.uniform(170, 520), r.uniform(0.06, 0.16)), r.uniform(0, 79), r.uniform(-0.9, 0.9), r.uniform(0.3, 1))
    return mix.master(2.0)


def amber_wood():
    """An A minor waltz for a fiddle and an accordion, at the end of autumn."""
    mix = Desk(116, 96, 26)
    r = mix.r
    plan = harmony(mix, "Am|Am|Dm|Dm|G|G|C|E7|Am|Am|Dm|Dm|F|E7|Am|Am|F|F|C|C|Dm|Dm|Am|Am|F|G|C|Am|Dm|E7|Am|E7", 3)
    lead = """E4:.5 A4:.5 B4:.5 E5:1.5 | D5:.5 C5:.5 A4:2 | D5:1 F5:1 A5:1 | G5:.5 F5:.5 D5:2 | B4:.5 D5:.5 G5:2 | F5:.5 D5:.5 B4:2 | C5:1 E5:1 G5:1 | G#5:1.5 E5:1.5 |
              E4:.5 A4:.5 B4:.5 E5:1.5 | C5:.5 B4:.5 A4:2 | F5:1 A5:1 D6:1 | C6:.5 A5:.5 F5:2 | A5:1 C6:1 A5:1 | G#5:2 B5:1 | A5:3 | A5:2 r:1"""
    answer = """C5:1.5 A4:.5 F4:1 | A4:3 | G4:1.5 C5:.5 E5:1 | E5:3 | F5:1 E5:1 D5:1 | A4:3 | C5:1 B4:1 A4:1 | E4:3 |
                A4:1 C5:1 F5:1 | G5:1.5 F5:.5 D5:1 | E5:2 C5:1 | A4:3 | D5:1 F5:1 A5:1 | G#5:1 F5:1 D5:1 | C5:1 B4:1 A4:1 | B4:2 r:1"""
    guitar = lambda m: pluck(r, m, 0.4, 0.7, 0.8, 4.0)
    mix.part("lead", 0, 0.15, 0.35).line(lead, lambda m, s: fiddle(r, m, s))
    mix.part("answer", -1, -0.2, 0.35).line(answer, lambda m, s: reed(r, m, s, 0.7, False), 48)
    mix.part("high", -7, 0.5, 0.5).line(answer, lambda m, s: fiddle(r, m, s, 0.5), 48, up=12)
    mix.part("bass", -7, 0, 0.15).roots(plan, lambda m: pluck(r, m, 0.7, 0.9, 0.5, 2.4), 36, ((0, 0),))
    mix.part("guitar", -8, -0.35, 0.3)
    for at, _, name in plan:
        for b in (1, 2):
            for k, m in enumerate(voicing(name, 55, 4)):
                mix.put(guitar(m), at + b + k * 0.02, 0, 1.0 if b == 1 else 0.8)
    mix.part("squeeze", -14, -0.1, 0.4).chords([p for p in plan if p[0] < 48], lambda m, s: reed(r, m, s * 0.96, 0.5, False), 57, 3)
    mix.part("strings", -13, 0, 0.5).chords([p for p in plan if p[0] >= 48], lambda m, s: pad(r, m, s), 57, 3)
    mix.part("leaves", -18, 0.3, 0.2).drum(".xo", 1.0, {"x": lambda: shake(r, 1, 0.16, 2200, 9000), "o": lambda: shake(r, 0.6, 0.12, 2200, 9000)})
    for _ in range(60):
        mix.put(shake(r, r.uniform(0.1, 0.5), 0.03, 1800, 8000), r.uniform(0, 95), r.uniform(-0.9, 0.9))
    return mix.master(1.8)


def seized_engine():
    """B minor in seven eighths. Every eighth bar the machine jams, and starts again."""
    mix = Desk(126, 98, 27)
    r = mix.r
    bars = "Bm|Bm|G|A|Bm|Bm|Em|F#|Em|Em|Bm|Bm|G|G|F#|F#|Bm|Bm|G|A|Bm|Bm|Em|F#|Bm|Bm|Bm|F#"
    plan = harmony(mix, bars, 3.5)
    lead = """F#4:.5 B4:.5 C#5:.5 F#5:2 | E5:.5 D5:.5 C#5:.5 B4:2 | D5:.5 G5:1 F#5:.5 D5:1.5 | C#5:1.5 E5:2 |
              F#4:.5 B4:.5 C#5:.5 F#5:2 | F#5:.5 E5:.5 D5:.5 F#5:2 | G5:1.5 E5:1 B4:1 | A#4:1 r:2.5"""
    answer = """B4:3.5 | G4:1.5 B4:2 | D5:3.5 | F#5:3.5 | G5:1.5 F#5:1 D5:1 | B4:3.5 | C#5:1.5 E5:2 | A#4:2 r:1.5"""
    jams = [7 * 3.5, 15 * 3.5, 23 * 3.5]
    runs = [(0, jams[0]), (jams[0] + 3.5, jams[1]), (jams[1] + 3.5, jams[2]), (jams[2] + 3.5, 98)]
    mix.part("lead", 0, 0.1, 0.3)
    for at in (0, 56):
        mix.line(lead, lambda m, s: brass(r, m, s, 0.65, 2), at)
        mix.line(lead, lambda m, s: glass(m, s, 0.35), at, up=12)
    mix.part("answer", -4, -0.1, 0.5).line(answer, lambda m, s: strings(r, m, s, 0.8, 0.12), 28)
    mix.part("gears", -5, 0, 0.25)
    for a, b in runs:
        mix.arp(plan, lambda m: 0.6 * wood(m, 0.8) + 0.25 * bar(hertz(m + 12), 0.5, 7.0, 0.3), 59, 5, (0, 2, 3, 1, 2, 4, 3), 0.5, a, b, 0.5)
    mix.part("bass", -5, 0, 0.1)
    for a, b in runs:
        for at in np.arange(a, b, 3.5):
            root = 35 + (chord(chord_at(plan, at))[0] - 35) % 12
            for beat, up in ((0, 0), (1, 0), (1.5, 12), (2.5, 7)):
                mix.put(bass(r, root + up, mix.beat * 0.4, 0.8, 0.7), at + beat)
    mix.part("clock", -12, 0, 0.2)
    for a, b in runs:
        mix.drum("aBbaBbb", 0.5, {"a": lambda: tick(r, 1900), "B": lambda: tick(r, 2600, 0.7), "b": lambda: tick(r, 2600, 0.45)}, a, b)
    mix.part("press", -6, 0, 0.3)
    for a, b in runs:
        mix.drum("k..k.s.", 0.5, {"k": lambda: thump(52, 0.3, 13, 3.0), "s": lambda: 0.5 * anvil(r, 430, 0.8, 0.5)}, a, b)
    mix.part("jam", -9, 0, 0.5)
    for at in jams:
        mix.put(anvil(r, 210, 1.6, 2.0), at)
        mix.put(thump(41, 0.9, 5, 4.0), at)
        mix.put(0.8 * gust(r, 1.3, 2500, 9000), at + 0.5, 0.5)
    mix.part("turn", -14, -0.5, 0.3)
    for at in jams:
        for k in range(5):
            mix.put(tick(r, 1500, 0.4 + 0.15 * k), at + 1.5 + 2.0 * (1 - 0.72**k) / 0.8)
    return mix.master(1.5, -16.0)


def nestiphian_cradle():
    """F sharp minor over a heartbeat, for a voice that slides instead of breathing."""
    mix = Desk(76, 64, 28)
    r = mix.r
    plan = harmony(mix, "F#m|G|F#m|C|F#m|G|Am|C#7|Bm|C|F#m|G|Bm|C|Am|C#7", 4)
    lead = """C#4:1 F#4:1 G#4:.5 C#5:1.5 | D5:2 B4:1 G4:1 | A4:1 G#4:1 F#4:2 | G4:2 E4:1 r:1 |
              C#4:1 F#4:1 G#4:.5 C#5:1.5 | D5:1 G5:2 D5:1 | E5:1.5 C5:.5 A4:2 | G#4:3 r:1 |
              D5:2 F#5:2 | E5:1 G5:2 E5:1 | C#5:3 A4:1 | B4:2 D5:2 | F#5:1 D5:1 B4:2 | C5:1 E5:1 G5:2 | E5:1 C5:1 A4:1 E4:1 | F5:3 r:1"""
    mix.part("lead", 0, 0.1, 0.6).put(glide(r, lead, mix.beat), 0)
    mix.part("choir", -6, 0, 0.7).chords(plan, lambda m, s: choir(r, m, s * 0.95, 0.6), 54, 3)
    mix.part("wet", -8, 0, 0.4).arp(plan, lambda m: pluck(r, m, 0.2, 0.8, 0.45, 7.0, -0.06), 54, 5, (0, 3, 1, None, 4, 2, None, 1), 0.5, sway=0.7)
    mix.part("low", -9, 0, 0.3).chords(plan, lambda m, s: pad(r, m, s, 0.8, 600), 42, 1)
    mix.part("heart", -12, 0, 0.2)
    for beat in range(0, 64, 2):
        mix.put(heart(1.0), beat)
        mix.put(heart(0.65), beat + 0.38)
    mix.part("legs", -15, 0, 0.4)
    for start in (3, 9.5, 14, 21, 27.5, 30, 37, 42.5, 46, 53, 58.5, 61.5):
        side = r.uniform(-0.9, 0.9)
        for k in range(int(r.uniform(4, 10))):
            mix.put(tick(r, r.uniform(1100, 1500), r.uniform(0.3, 1)), start + k * 0.09, side + 0.05 * k)
    return mix.master(2.8, -16.5)


def hearth_plains():
    """An F major lullaby that is too kind, with one chord in it that should not be there."""
    mix = Desk(72, 64, 29)
    r = mix.r
    plan = harmony(mix, "F|Dm|Bb|C|F|Am|Bb|C|Dm|Am|Bb|F|Gm|C|Dbmaj7|Dbmaj7", 4)
    lead = """C5:.66667 F5:.66667 G5:.66666 C6:2 | A5:1.5 F5:.5 D5:2 | Bb5:1 A5:1 F5:1 D5:1 | E5:3 r:1 |
              C5:.66667 F5:.66667 G5:.66666 C6:2 | E6:1 C6:1 A5:2 | D6:1 Bb5:1 F5:2 | G5:3 r:1 |
              F5:1.5 E5:.5 D5:2 | C5:1 E5:1 A5:2 | Bb5:1.5 A5:.5 F5:2 | A5:3 r:1 | G5:1 Bb5:1 D6:2 | C6:1 G5:1 E5:2 | F5:2 Ab5:2 | C6:3 r:1"""
    mix.part("lead", 0, 0.1, 0.45).line(lead, lambda m, s: fiddle(r, m, s, 0.7), up=-12)
    mix.part("box", -6, -0.3, 0.4).line(lead, lambda m, s: bar(hertz(m), 1.2, 3.4, 0.2) * 0.3, up=12)
    mix.part("harp", -7, 0, 0.45).arp(plan, lambda m: pluck(r, m, 0.7, 0.6, 0.8, 1.8), 53, 6, (0, 2, 3, 4, 5, 4, 3, 2, 4, 3, 2, 1), 1 / 3, sway=0.5)
    mix.part("strings", -8, 0, 0.55).chords(plan, lambda m, s: pad(r, m, s, 0.6, 1100), 53, 4)
    mix.part("choir", -10, 0, 0.7).chords([p for p in plan if p[0] >= 32], lambda m, s: choir(r, m, s * 0.95, 0.5), 60, 3)
    mix.part("bass", -8, 0, 0.15).roots(plan, lambda m: pluck(r, m, 1.4, 0.9, 0.4, 1.6), 36, ((0, 0), (2, 7)))
    mix.part("heart", -12, 0, 0.2)
    for start in (24, 26, 28, 30, 56, 57.5, 59, 60.5, 62):
        mix.put(heart(1.0), start)
        mix.put(heart(0.7), start + 0.36)
    return mix.master(2.6, -16.5)


def seraphic_oubliette():
    """D minor for organ, choir and bells: a cathedral built to keep something in."""
    mix = Desk(66, 64, 30)
    r = mix.r
    plan = harmony(mix, "Dm|Bb|F|C|Dm|Gm|A|A|Bb|C|Dm|F|Gm|Dm|A|A", 4)
    lead = """A4:1 D5:1 E5:1 A5:1 | F5:2 D5:2 | C5:1 F5:1 A5:2 | G5:3 r:1 | A4:1 D5:1 E5:1 A5:1 | Bb5:2 G5:1 D5:1 | E5:2 C#5:2 | A4:3 r:1 |
              D5:1 F5:1 Bb5:2 | G5:1 E5:1 C5:2 | F5:1 A5:1 D6:2 | C6:2 A5:2 | Bb5:1 G5:1 D5:2 | F5:2 D5:2 | E5:1 C#5:1 A4:2 | C#5:3 r:1"""
    mix.part("lead", 0, 0, 0.7).line(lead, lambda m, s: choir(r, m, s, 0.9))
    mix.line(lead, lambda m, s: choir(r, m, s, 0.5), 0, -0.3, 0.5, up=-12)
    mix.part("organ", -5, 0, 0.5).chords(plan, lambda m, s: pipe(m, s * 0.97), 50, 4, 0.4)
    mix.part("run", -8, 0.2, 0.5).arp(plan, lambda m: pipe(m, mix.beat * 0.22, 0.6), 62, 5, (0, 2, 4, 2, 1, 3, 2, 3), 0.5, 32, 64)
    mix.part("pedal", -6, 0, 0.3).chords(plan, lambda m, s: pipe(m, s * 0.97, 0.8), 36, 1)
    mix.part("bell", -6, 0.35, 0.7)
    for start in range(0, 64, 8):
        mix.put(tower_bell(74 if start % 16 == 0 else 69, 0.8, 3.6), start)
    mix.part("strings", -12, 0, 0.6).chords([p for p in plan if p[0] >= 32], lambda m, s: strings(r, m, s, 0.6, 0.3), 69, 3)
    mix.part("shards", -17, 0, 0.8)
    for start in (6.5, 14.5, 22, 30, 38.5, 47, 54, 62):
        side = r.uniform(-0.6, 0.6)
        for k in range(7):
            mix.put(glass(100 - k * 2 + int(r.uniform(0, 3)), 0.1, r.uniform(0.3, 1)), start + k * r.uniform(0.09, 0.15), side + 0.05 * k)
    return mix.master(3.4, -16.5)


def drowned_temple():
    """A boat song in F minor for a flute and its echo, a cello, and a bell still ringing under water."""
    mix = Desk(84, 72, 31)
    r = mix.r
    plan = harmony(mix, "Fm|Bb|Fm|Eb|Ab|Eb|Bb|C|Db|Ab|Eb|Fm|Db|Ab|Bb|C|Fm|Bb|Fm|Eb|Db|Eb|Fm|Fm", 3)
    lead = """C5:.5 F5:.5 G5:.5 C6:1.5 | Bb5:1 F5:.5 D5:1.5 | C5:.5 F5:.5 Ab5:.5 G5:.5 F5:1 | G5:2 r:1 |
              C5:.5 Eb5:.5 Ab5:.5 C6:1.5 | Bb5:1 G5:.5 Eb5:1.5 | D5:.5 F5:.5 Bb5:.5 Ab5:.5 F5:1 | E5:2.5 r:.5"""
    answer = """F4:1.5 Ab4:1.5 | C5:2 Ab4:1 | Bb4:1.5 G4:1.5 | Ab4:2.5 r:.5 |
                Db5:1.5 F5:1.5 | Eb5:2 C5:1 | D5:1.5 Bb4:1 F4:.5 | G4:2.5 r:.5"""
    last = """C5:.5 F5:.5 G5:.5 C6:1.5 | D6:1 Bb5:.5 F5:1.5 | Ab5:.5 G5:.5 F5:.5 C5:1.5 | Eb5:2 r:1 |
              F5:.5 Ab5:.5 Db6:.5 C6:.5 Ab5:1 | Bb5:1 G5:.5 Eb5:1.5 | F5:2.5 r:.5 | r:3"""
    mix.part("lead", 0, 0.1, 0.6)
    for text, at in ((lead, 0), (last, 48)):
        for late, side, loud in ((0, 0, 1), (0.75, -0.7, 0.32), (1.5, 0.6, 0.15)):
            mix.line(text, lambda m, s: flute(r, m, s, 0.7, 0.07), at + late, side, loud)
    mix.part("answer", -1, -0.15, 0.5).line(answer, lambda m, s: fiddle(r, m, s), 24, up=-12)
    mix.part("choir", -9, 0.1, 0.9).chords([p for p in plan if p[0] >= 24], lambda m, s: choir(r, m, s * 0.95, 0.5), 53, 3)
    mix.part("harp", -7, 0, 0.6).arp(plan, lambda m: pluck(r, m, 0.5, 0.6, 0.7, 2.0), 53, 5, (0, 1, 2, 3, 4, 3, 2, 3, 4, 3, 2, 1), 0.25, sway=0.7)
    mix.part("bass", -7, 0, 0.2).roots(plan, lambda m: pluck(r, m, 1.0, 0.9, 0.4, 1.8), 36, ((0, 0), (1.5, 7), (2.5, 12)))
    mix.part("deep", -11, 0, 0.6).chords(plan, lambda m, s: pad(r, m, s, 0.7, 520), 48, 4)
    mix.part("bell", -10, 0.45, 0.9)
    for beat in range(0, 72, 12):
        mix.put(tower_bell(65 if beat % 24 == 0 else 60, 0.8, 4.0), beat)
    mix.part("water", -15, 0, 0.7)
    for beat in (2.2, 8.6, 17.4, 23.1, 29.7, 38.3, 44.8, 50.5, 59.2, 66.4, 70.1):
        mix.put(water_drop(), beat, r.uniform(-0.8, 0.8))
    for start in (5, 20, 33, 47, 62):
        side = r.uniform(-0.7, 0.7)
        for k in range(9):
            mix.put(bubble(r, 220 + 45 * k, 0.09), start + k * r.uniform(0.10, 0.17), side + 0.04 * k, 0.5)
    mix.part("tide", -17, 0, 0.3)
    for k, beat in enumerate(range(0, 72, 6)):
        mix.put(gust(r, 6, 180, 700), beat, 0.7 * (-1) ** k)
    return mix.master(3.2, -16.5)


def still_point():
    """B flat, under the Underfold: one note that never leaves, a clock that does not go on, and gold rings turning."""
    mix = Desk(50, 80, 32)
    r = mix.r
    plan = harmony(mix, "Bbsus|Bbsus|Gbmaj7|Bbsus|Ebm7|Bbsus|Gbmaj7|Bbsus", 10)
    # The victory tune, whole the first time and afterwards stopping short of its last note.
    tune = """r:4 F5:2 Bb5:2 C6:2 F6:5 r:5 | r:4 F5:2 Bb5:2 C6:5 r:7 | r:6 F4:2 Bb4:3 r:9 | r:4 F5:3 Bb5:3 C6:3 F6:4 r:3"""
    mix.part("lead", 0, 0.1, 0.9).line(tune, lambda m, s: glass(m, s, 0.6))
    mix.part("breath", -6, -0.3, 0.9).line(tune, lambda m, s: flute(r, m, s, 0.4, 0.2), up=-12)
    mix.part("stone", -1, 0, 0.5).chords([(at, 10, "Bbsus") for at in range(0, 80, 10)], lambda m, s: pad(r, m, s, 0.8, 420), 34, 2, 0.3)
    mix.part("air", -5, 0, 0.8).chords(plan, lambda m, s: pad(r, m, s, 0.6, 1300), 53, 4)
    mix.part("far", -11, 0, 1.0).chords([p for p in plan if p[2] != "Bbsus"], lambda m, s: choir(r, m, s * 0.9, 0.5), 58, 3)
    mix.part("rings", -7, 0, 0.9)
    for beat, m, side in ((0, 58, -0.6), (17, 65, 0.7), (33, 54, -0.2), (50, 63, 0.4), (67, 58, -0.7)):
        mix.put(tower_bell(m, 0.6, 9.0), beat, side)
    # Three ticks, and it never gets to the fourth.
    mix.part("clock", -15, 0.35, 0.7)
    for start in (12, 28, 46, 71):
        for k in range(3):
            mix.put(tick(r, 1250, 0.9 - 0.2 * k), start + 0.833 * k)
    mix.part("pieces", -13, 0, 1.0)
    for beat, m, side in ((7.3, 89, 0.8), (15.8, 94, -0.7), (23.1, 82, 0.5), (37.6, 87, -0.9), (43.2, 96, 0.3),
                          (55.7, 80, -0.4), (63.4, 92, 0.9), (76.2, 85, -0.6)):
        mix.put(glass(m, 0.2, 0.5), beat, side)
        mix.put(wood(m - 36, 0.7, 0.9), beat + 0.4, side * 0.5)
    mix.part("deep", -14, 0, 0.6)
    for k, beat in enumerate(range(0, 80, 16)):
        mix.put(gust(r, 22, 60, 300 + 60 * (k % 2)), beat, 0.5 * (-1) ** k)
    return mix.master(4.5, -17.0)


THEMES = [forest, desert, ashfall, tundra, mire, amber_wood, seized_engine, nestiphian_cradle, hearth_plains,
          seraphic_oubliette, drowned_temple, still_point]


def make(job):
    play, kind, wav = job
    name = f"{kind}_{play.__name__}"
    x = play()
    if wav:
        write(os.path.join(wav, f"{name}.wav"), x)
        return f"{name}: {x.shape[1] / RATE:.2f}s"
    data = vorbis.encode(x, RATE, block=2048, quality=getattr(play, "quality", 0.6), loop=True)
    with open(os.path.join(os.path.dirname(SFX), f"music/{name}.ogg"), "wb") as f:
        f.write(data)
    return f"{name}: {x.shape[1] / RATE:.2f}s, {len(data) // 1024} KB"


def main(themes, kind):
    args = sys.argv[1:]
    wav = args.pop(args.index("--wav") + 1) if "--wav" in args else None
    if wav:
        os.makedirs(wav, exist_ok=True)
    names = [a for a in args if a != "--wav"]
    with ProcessPoolExecutor(5) as pool:
        for line in pool.map(make, [(t, kind, wav) for t in themes if not names or t.__name__ in names]):
            print(line, flush=True)


if __name__ == "__main__":
    main(THEMES, "dungeon")

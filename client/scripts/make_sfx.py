#!/usr/bin/env python3
"""Synthesize every sound effect in the game from arithmetic. Nothing here is a recording.

Each function in CUES returns one mono cue; the names are the keys `src/sfx.rs` plays them by.
Every cue is levelled to the same loudness, so one volume there fits all of them.

Regenerate:  python3 client/scripts/make_sfx.py [name ...]
Writes assets/sfx/<name>.ogg. `--check` prints length, peak and level without writing.
"""
import os
import sys

import numpy as np

import vorbis

RATE = 32000
HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(os.path.dirname(HERE), "crates/meld-client/assets/sfx")
CUES = {}


def cue(level=-19.0, room=0.18):
    def add(f):
        CUES[f.__name__] = (f, level, room)
        return f

    return add


class Rng:
    """A fresh generator per cue, so regenerating one never changes another."""

    def __init__(self, seed):
        self.r = np.random.default_rng(seed)

    def noise(self, secs):
        return self.r.standard_normal(int(secs * RATE))

    def __getattr__(self, name):
        return getattr(self.r, name)


def ts(secs):
    return np.arange(int(secs * RATE)) / RATE


def curve(secs, *points):
    """Straight lines through (time, value)."""
    return np.interp(ts(secs), [p[0] for p in points], [p[1] for p in points])


def band(x, lo, hi, soft=0.25):
    f = np.fft.rfftfreq(len(x), 1 / RATE) + 1e-6
    g = 1 / (1 + (lo / f) ** (2 / soft)) / (1 + (f / hi) ** (2 / soft))
    return np.fft.irfft(np.fft.rfft(x) * g, len(x))


def sweep(x, centres, width=0.7):
    """Noise through a band whose centre moves: overlapping slices, each filtered whole."""
    n, hop = 1024, 256
    x = np.concatenate([np.zeros(n), x, np.zeros(n)])
    out, w = np.zeros(len(x)), np.hanning(n)
    f = np.fft.rfftfreq(n, 1 / RATE) + 1
    for i in range(0, len(x) - n, hop):
        c = centres[min(max(i - n // 2, 0), len(centres) - 1)]
        g = np.exp(-((np.log(f / c) / width) ** 2))
        out[i : i + n] += np.fft.irfft(np.fft.rfft(x[i : i + n] * w) * g, n) * w
    return out[n:-n] / 1.5


def tone(freqs, shape=None):
    p = 2 * np.pi * np.cumsum(freqs) / RATE
    return np.sin(p) if shape is None else shape(p)


def strike(secs, partials, decay, spread=1.0):
    """A struck body: (frequency, loudness) partials, the high ones dying first."""
    t, out = ts(secs), 0.0
    low = min(f for f, _ in partials)
    for f, a in partials:
        out = out + a * np.sin(2 * np.pi * f * t + f) * np.exp(-t * decay * (f / low) ** (0.55 * spread))
    return out


def hit(secs, attack, decay):
    t = ts(secs)
    return np.minimum(t / attack, 1.0) * np.exp(-np.maximum(t - attack, 0) * decay)


def put(out, x, at, gain=1.0):
    i = int(at * RATE)
    n = min(len(x), len(out) - i)
    if n > 0:
        out[i : i + n] += gain * x[:n]


VOWELS = {
    "ah": ((800, 1.0, 90), (1150, 0.55, 110), (2900, 0.14, 150), (3900, 0.08, 180)),
    "oo": ((350, 1.0, 70), (640, 0.35, 80), (2700, 0.05, 150), (3700, 0.03, 180)),
    "ee": ((310, 1.0, 70), (2200, 0.3, 120), (2960, 0.24, 140), (3900, 0.1, 180)),
}


def voice(pitch, vowels, r, breath=0.04, wide=1.0):
    """A sung line: harmonics of `pitch` through the resonances of a moving mouth."""
    n = len(pitch)
    t = np.arange(n) / RATE
    at = np.array([v[0] for v in vowels])
    phase, out = 2 * np.pi * np.cumsum(pitch) / RATE, np.zeros(n)
    forms = [
        [np.interp(t, at, [VOWELS[v[1]][k][j] for v in vowels]) for j in range(3)] for k in range(4)
    ]
    for h in range(1, int(5200 / pitch.min()) + 1):
        f = pitch * h
        gain = sum(a / (1 + ((f - c) / (b * wide)) ** 2) for c, a, b in forms)
        out += np.sin(phase * h) * gain / h**0.35 * (f < 5200)
    return out + breath * band(r.noise(n / RATE), 1500, 6000) * 1.0


def room_on(x, r, amount, secs=0.9, bright=4200):
    n = int(secs * RATE)
    tail = band(r.standard_normal(n), 180, bright) * np.exp(-np.arange(n) / RATE * 6.5 / secs)
    tail[: int(0.012 * RATE)] = 0
    tail /= np.sqrt((tail**2).sum())
    size = 1 << int(np.ceil(np.log2(len(x) + n)))
    wet = np.fft.irfft(np.fft.rfft(x, size) * np.fft.rfft(tail, size), size)[: len(x) + n // 2]
    return np.concatenate([x, np.zeros(n // 2)]) + amount * 3 * wet


def finish(x, level):
    """High-pass, level by the loudest quarter second, round the peaks off, fade the ends."""
    x = band(x, 38, 14000)
    w = int(0.25 * RATE)
    power = np.convolve(band(x, 150, 9000) ** 2, np.ones(w) / w, "same")
    x = x * 10 ** (level / 20) / np.sqrt(power.max() + 1e-12)
    x = np.tanh(x / 0.84) * 0.84
    keep = np.nonzero(np.abs(x) > 0.0015)[0]
    x = x[: keep[-1] + 1]
    edge = min(int(0.05 * RATE), len(x) // 4)
    x[-edge:] *= np.linspace(1, 0, edge) ** 2
    x[:64] *= np.linspace(0, 1, 64)
    return np.concatenate([np.zeros(192), x])


def debris(r, secs, count, lo, hi, late=1.0):
    """Many small knocks, crowded at the start."""
    out = np.zeros(int(secs * RATE))
    for _ in range(count):
        f = r.uniform(lo, hi)
        k = strike(0.12, [(f, 1), (f * 1.73, 0.6), (f * 2.61, 0.3)], r.uniform(40, 90))
        put(out, k, (secs - 0.13) * r.random() ** (1 + late), r.uniform(0.15, 1))
    return out


def grit(r, secs, rate, lo, hi):
    """Dry stick and slip: a click train that never settles."""
    n = int(secs * RATE)
    x = np.zeros(n)
    at = 0.0
    while at < secs:
        i = int(at * RATE)
        if i < n:
            x[i] = r.uniform(0.3, 1) * r.choice([-1, 1])
        at += r.exponential(1 / rate)
    return band(x, lo, hi) * 12


@cue()
def thorn_creak():
    """Green wood bending: slips that speed up as it takes the strain."""
    r = Rng(1)
    out = np.zeros(int(1.5 * RATE))
    at = 0.03
    while at < 1.35:
        f = 210 + 260 * at + r.uniform(-25, 25)
        k = strike(0.09, [(f, 1), (f * 2.3, 0.7), (f * 3.9, 0.5), (f * 6.1, 0.25)], 55)
        put(out, k, at, 0.35 + 0.6 * np.sin(np.pi * at / 1.4))
        at += (0.052 - 0.024 * at) * r.uniform(0.75, 1.3)
    leaves = sweep(r.noise(1.5), curve(1.5, (0, 2500), (1.5, 5200))) * curve(1.5, (0, 0), (0.7, 0.5), (1.5, 0))
    return out + 0.5 * leaves


@cue(-17)
def thorn_lash():
    r = Rng(2)
    out = np.zeros(int(0.8 * RATE))
    whip = sweep(r.noise(0.34), np.geomspace(700, 7000, int(0.34 * RATE)), 0.4) * curve(0.34, (0, 0), (0.28, 1), (0.34, 0))
    put(out, whip, 0, 1.3)
    put(out, band(r.noise(0.2), 900, 9000) * hit(0.2, 0.001, 45), 0.28, 2.2)
    put(out, strike(0.4, [(95, 1), (170, 0.6)], 14), 0.28, 1.8)
    put(out, debris(r, 0.4, 14, 900, 2600), 0.3, 0.5)
    return out


@cue()
def thorn_wither():
    r = Rng(3)
    dry = grit(r, 1.0, 130, 900, 6500) * curve(1.0, (0, 1), (0.3, 0.7), (1, 0))
    sag = strike(0.8, [(330, 1), (505, 0.5)], 9) * 0.4
    put(dry, sag, 0.02)
    return dry


def line(secs, notes, vib=0.012):
    """A sung pitch line through (time, hertz), sliding between notes, with vibrato that opens."""
    t = ts(secs)
    p = np.exp(np.interp(t, [n[0] for n in notes], np.log([n[1] for n in notes])))
    return p * (1 + vib * np.sin(2 * np.pi * 5.3 * t) * np.clip(t * 1.5 - 0.2, 0, 1))


PHRASE = [(0, 440), (0.55, 440), (0.68, 523), (1.15, 523), (1.3, 659), (1.95, 659), (2.1, 587), (2.6, 587), (2.75, 494), (3.5, 494)]


@cue(-21, room=0.55)
def song():
    """A minor phrase, one voice with a second under it."""
    r = Rng(4)
    mouth = [(0, "oo"), (0.5, "ah"), (1.3, "ah"), (2.1, "oo"), (3.5, "oo")]
    env = curve(3.5, (0, 0), (0.18, 0.8), (1.3, 1), (2.6, 0.75), (3.5, 0))
    top = voice(line(3.5, PHRASE), mouth, r) * env
    low = voice(line(3.5, [(a, f / 2 * (1.189 if f > 600 else 1)) for a, f in PHRASE], 0.009), mouth, r) * env
    return top + 0.45 * low


@cue(-20, room=0.4)
def song_falter():
    r = Rng(5)
    p = line(1.3, [(0, 587), (0.25, 560), (0.55, 415), (1.3, 190)], 0.05)
    shake = 1 - 0.7 * (np.sin(2 * np.pi * 9 * ts(1.3)) > 0.2) * np.clip(ts(1.3) * 2, 0, 1)
    return voice(p, [(0, "ah"), (1.3, "oo")], r, 0.2) * band(shake, 1, 60) * curve(1.3, (0, 0), (0.05, 1), (0.6, 0.6), (1.3, 0))


@cue(-17, room=0.6)
def song_swell():
    r = Rng(6)
    out, env = 0, curve(2.0, (0, 0), (0.9, 0.8), (1.4, 1), (2.0, 0))
    for k, (f, g) in enumerate([(220, 0.8), (440, 1), (523, 0.8), (659, 0.9), (880, 0.6)]):
        p = line(2.0, [(0, f * 0.97), (0.5, f), (2.0, f * 1.003)], 0.014 + 0.002 * k)
        out = out + g * voice(p, [(0, "oo"), (0.8, "ah"), (2.0, "ah")], r)
    return out * env


@cue(-18)
def fire_whoosh():
    r = Rng(7)
    c = curve(1.3, (0, 180), (0.35, 1500), (1.3, 300))
    x = sweep(r.noise(1.3), c, 0.9) * curve(1.3, (0, 0), (0.3, 1), (0.6, 0.55), (1.3, 0))
    low = band(r.noise(1.3), 45, 160) * curve(1.3, (0, 0), (0.32, 1), (1.3, 0))
    return x + 1.6 * low + 0.35 * grit(r, 1.3, 40, 1500, 8000) * curve(1.3, (0, 0), (0.4, 1), (1.3, 0.2))


@cue(-27, room=0.05)
def fire_bed():
    r = Rng(8)
    flutter = 1 + 0.5 * band(r.noise(2.4), 2, 9) * 8
    x = band(r.noise(2.4), 90, 700) * flutter + 0.55 * grit(r, 2.4, 22, 1200, 8000)
    return x * curve(2.4, (0, 0), (0.3, 1), (2.0, 1), (2.4, 0))


@cue(-18)
def fire_flare():
    r = Rng(9)
    c = curve(0.6, (0, 500), (0.09, 2600), (0.6, 500))
    return sweep(r.noise(0.6), c, 0.8) * hit(0.6, 0.07, 6.5) + 1.2 * band(r.noise(0.6), 50, 170) * hit(0.6, 0.05, 9)


@cue(-15)
def fire_burst():
    r = Rng(10)
    boom = tone(np.geomspace(130, 38, int(1.4 * RATE))) * hit(1.4, 0.004, 4.5)
    roar = sweep(r.noise(1.4), np.geomspace(3200, 220, int(1.4 * RATE)), 1.0) * hit(1.4, 0.01, 3.2)
    return 1.1 * boom + 1.5 * roar + 0.4 * grit(r, 1.4, 90, 1200, 8000) * hit(1.4, 0.05, 2.5)


@cue(-22)
def fire_out():
    r = Rng(11)
    hiss = sweep(r.noise(1.2), np.geomspace(6500, 1800, int(1.2 * RATE)), 0.6) * hit(1.2, 0.03, 3.5)
    return hiss + 0.2 * grit(r, 1.2, 25, 1500, 8000) * curve(1.2, (0, 1), (1.2, 0))


@cue(-22, room=0.35)
def hush():
    """A long shh that a lid closes over."""
    r = Rng(12)
    c = curve(1.5, (0, 5200), (0.6, 4300), (1.5, 420))
    x = sweep(r.noise(1.5), c, 0.5) * curve(1.5, (0, 0), (0.12, 1), (0.7, 0.8), (1.5, 0))
    lid = band(r.noise(1.5), 50, 210) * curve(1.5, (0, 0), (0.9, 0.5), (1.25, 1), (1.5, 0))
    return x + 0.8 * lid


@cue(-18, room=0.5)
def hush_jolt():
    r = Rng(13)
    bell = strike(0.9, [(196, 1), (311, 0.8), (466, 0.7), (739, 0.4), (1180, 0.2)], 6)
    return bell + 1.2 * band(r.noise(0.9), 60, 600) * hit(0.9, 0.002, 26)


@cue(-20, room=0.5)
def hush_lift():
    r = Rng(14)
    x = sweep(r.noise(1.2), np.geomspace(350, 5600, int(1.2 * RATE)), 0.5) * curve(1.2, (0, 0), (0.8, 1), (1.2, 0))
    return 0.6 * x + 0.8 * strike(1.2, [(392, 1), (587, 0.7), (784, 0.5)], 3.5) * curve(1.2, (0, 0), (0.4, 1), (1.2, 1))


@cue(-16, room=0.6)
def hush_seal():
    r = Rng(15)
    slam = strike(1.1, [(58, 1.4), (87, 0.9), (139, 0.6)], 6) + band(r.noise(1.1), 60, 900) * hit(1.1, 0.002, 18)
    toll = strike(1.1, [(147, 0.7), (175, 0.6), (233, 0.5), (351, 0.3)], 3)
    return slam + 0.6 * toll


@cue(-18, room=0.45)
def crypt_grind():
    """A slab dragged over stone, juddering, then dropping home."""
    r = Rng(16)
    secs, out = 2.1, np.zeros(int(2.4 * RATE))
    judder = np.zeros(int(secs * RATE))
    at = 0.0
    while at < secs:
        put(judder, hit(0.12, 0.012, 24), at, r.uniform(0.5, 1))
        at += r.uniform(0.045, 0.085)
    rub = band(r.noise(secs), 70, 420) * 1.5 + band(r.noise(secs), 500, 2200) * 0.55
    ring = sweep(r.noise(secs), 640 + 90 * np.sin(2 * np.pi * 0.9 * ts(secs)), 0.12) * 0.8
    put(out, (rub + ring) * judder * curve(secs, (0, 0), (0.25, 0.8), (1.6, 1), (2.1, 0.2)), 0)
    put(out, strike(0.4, [(62, 1), (101, 0.7), (167, 0.4)], 11) + band(r.noise(0.4), 80, 800) * hit(0.4, 0.002, 30), 1.98, 1.6)
    return out


@cue(-18)
def stone_crack():
    r = Rng(17)
    x = band(r.noise(0.5), 700, 8000) * hit(0.5, 0.001, 60) + strike(0.5, [(420, 0.7), (690, 0.5), (1130, 0.4)], 34)
    put(x, debris(r, 0.42, 9, 700, 2200), 0.05, 0.5)
    return x


@cue(-16, room=0.3)
def stone_shatter():
    r = Rng(18)
    out = np.zeros(int(1.3 * RATE))
    put(out, band(r.noise(0.5), 90, 5000) * hit(0.5, 0.002, 17), 0, 1.4)
    put(out, strike(0.6, [(74, 1), (121, 0.7)], 10), 0, 1.3)
    put(out, debris(r, 1.2, 46, 320, 2400), 0.03, 0.7)
    return out


@cue(-16, room=0.6)
def grave_moan():
    """What was under the stone, let out."""
    r = Rng(19)
    p = line(1.8, [(0, 92), (0.6, 131), (1.8, 78)], 0.03)
    v = voice(p, [(0, "oo"), (0.6, "ah"), (1.8, "oo")], r, 0.5, 1.6)
    under = voice(p * 1.06, [(0, "oo"), (0.7, "ah"), (1.8, "oo")], r, 0.2, 1.6)
    return (v + 0.7 * under) * curve(1.8, (0, 0), (0.35, 1), (1.0, 0.8), (1.8, 0))


def bubble(r, f, secs):
    t = ts(secs)
    p = f * (1 + 1.1 * (t / secs) ** 1.6)
    return tone(p) * np.sin(np.pi * np.minimum(t / secs, 1)) ** 0.6 * np.exp(-t * 9)


@cue(-24, room=0.12)
def bubbles():
    r = Rng(20)
    secs = 2.6
    out = band(r.noise(secs), 60, 260) * 0.12 * curve(secs, (0, 0), (0.4, 1), (2.2, 1), (2.6, 0))
    at = 0.05
    while at < secs - 0.25:
        for k in range(r.integers(1, 5)):
            size = r.uniform(0.05, 0.14)
            put(out, bubble(r, 26 / size * r.uniform(0.8, 1.3), size), at + 0.055 * k, r.uniform(0.3, 1))
        at += r.uniform(0.12, 0.42)
    return out


@cue(-20)
def water_drop():
    """The water sinking away: bubbles running down, then a gulp."""
    r = Rng(21)
    out = sweep(r.noise(1.3), np.geomspace(2200, 260, int(1.3 * RATE)), 0.7) * curve(1.3, (0, 0), (0.1, 0.6), (0.9, 0.3), (1.3, 0))
    for k in range(13):
        put(out, bubble(r, 620 * 0.89**k, 0.09), 0.08 * k, 0.8)
    put(out, bubble(r, 105, 0.2), 1.05, 1.5)
    return out


@cue(-15, room=0.3)
def wave():
    r = Rng(22)
    c = curve(2.0, (0, 260), (0.75, 1500), (0.95, 3200), (2.0, 900))
    x = sweep(r.noise(2.0), c, 1.0) * curve(2.0, (0, 0), (0.7, 0.55), (0.86, 1), (1.2, 0.55), (2.0, 0))
    low = band(r.noise(2.0), 40, 170) * curve(2.0, (0, 0), (0.8, 0.8), (0.9, 1.2), (2.0, 0))
    return x + 1.4 * low


@cue(-18, room=0.7)
def howl():
    """One howl, and the two that answer it from further off."""
    r = Rng(23)
    out = np.zeros(int(2.9 * RATE))
    mouth = [(0, "oo"), (0.5, "ah"), (1.6, "oo")]
    for at, up, gain, secs in ((0, 1.0, 1.0, 1.6), (1.0, 1.19, 0.4, 1.4), (1.25, 0.89, 0.42, 1.6)):
        p = line(secs, [(0, 250 * up), (0.35, 470 * up), (secs * 0.7, 455 * up), (secs, 300 * up)], 0.014)
        x = voice(p, mouth, r, 0.12) * curve(secs, (0, 0), (0.3, 1), (secs * 0.7, 0.8), (secs, 0))
        put(out, x, at, gain)
    return out


@cue(-20, room=0.4)
def shade_tear():
    r = Rng(24)
    x = sweep(r.noise(0.7), np.geomspace(4200, 320, int(0.7 * RATE)), 0.45) * hit(0.7, 0.02, 5)
    return x + 0.5 * tone(np.geomspace(520, 140, int(0.7 * RATE))) * hit(0.7, 0.02, 7)


@cue(-20, room=0.7)
def shade_fade():
    r = Rng(25)
    p = line(1.3, [(0, 430), (0.3, 460), (1.3, 175)], 0.03)
    return voice(p, [(0, "ah"), (1.3, "oo")], r, 0.35) * curve(1.3, (0, 0), (0.08, 1), (1.3, 0))


IRON = [(1, 1), (1.51, 0.8), (2.27, 0.75), (3.36, 0.55), (4.73, 0.4), (6.9, 0.22), (9.3, 0.12)]


def plate(r, f, secs=0.7, decay=7.0):
    x = strike(secs, [(f * m * r.uniform(0.985, 1.015), a) for m, a in IRON], decay)
    return x + 0.8 * band(r.noise(secs), 1500, 9000) * hit(secs, 0.001, 90)


@cue(-17, room=0.3)
def plates_clang():
    """Plates slamming shut one after another, the last the heaviest."""
    r = Rng(26)
    out = np.zeros(int(1.5 * RATE))
    for k, at in enumerate((0, 0.1, 0.19, 0.27, 0.34)):
        put(out, plate(r, r.uniform(260, 420), 0.5, 11), at, 0.5 + 0.08 * k)
    put(out, plate(r, 168, 1.0, 5), 0.45, 1.3)
    put(out, strike(0.4, [(64, 1), (97, 0.6)], 13), 0.45, 1.2)
    return out


@cue(-18)
def plate_hit():
    r = Rng(27)
    x = plate(r, 340, 0.6, 11)
    put(x, plate(r, 905, 0.3, 18), 0.09, 0.35)
    return x


@cue(-17, room=0.3)
def plates_fall():
    r = Rng(28)
    out = np.zeros(int(1.6 * RATE))
    put(out, plate(r, 210, 0.8, 7), 0, 1)
    for _ in range(11):
        put(out, plate(r, r.uniform(330, 980), 0.4, 13), 1.15 * r.random() ** 1.4 + 0.05, r.uniform(0.2, 0.6))
    return out


@cue(-16, room=0.35)
def plates_lock():
    r = Rng(29)
    out = np.zeros(int(1.1 * RATE))
    put(out, plate(r, 128, 1.0, 5), 0.06, 1.2)
    put(out, strike(0.6, [(52, 1.4), (79, 0.8)], 9), 0.06, 1.3)
    put(out, plate(r, 610, 0.2, 30), 0, 0.5)
    return out


@cue(-20)
def scales_close():
    """A shuffle of dry hard edges running down a long body."""
    r = Rng(30)
    out = np.zeros(int(1.4 * RATE))
    for k in range(34):
        at = 1.15 * (k / 34) ** 0.8
        f = 1500 - 700 * at + r.uniform(-120, 120)
        put(out, strike(0.09, [(f, 1), (f * 1.62, 0.7), (f * 2.9, 0.4)], 65), at, r.uniform(0.4, 0.9))
    put(out, strike(0.3, [(88, 1), (133, 0.6)], 14), 1.15, 1.4)
    return out


@cue(-19)
def scale_break():
    r = Rng(31)
    x = strike(0.4, [(760, 1), (1240, 0.7), (2130, 0.5), (3300, 0.25)], 26) + band(r.noise(0.4), 1200, 9000) * hit(0.4, 0.001, 70)
    put(x, strike(0.2, [(1650, 1), (2600, 0.5)], 40), 0.12, 0.3)
    return x


@cue(-20, room=0.35)
def breath_in():
    r = Rng(32)
    c = np.geomspace(260, 1900, int(2.4 * RATE))
    x = sweep(r.noise(2.4), c, 0.45) * curve(2.4, (0, 0), (1.9, 1), (2.4, 0))
    throat = band(r.noise(2.4), 55, 150) * (1 + 0.7 * np.sin(2 * np.pi * 17 * ts(2.4))) * curve(2.4, (0, 0), (2.0, 1), (2.4, 0))
    return x + 0.9 * throat


@cue(-18)
def breath_choke():
    r = Rng(33)
    out = np.zeros(int(1.1 * RATE))
    for at, g in ((0, 1), (0.2, 0.8), (0.36, 0.9), (0.62, 0.45)):
        put(out, sweep(r.noise(0.2), np.geomspace(1500, 300, int(0.2 * RATE)), 0.8) * hit(0.2, 0.008, 19), at, g)
        put(out, tone(np.geomspace(150, 70, int(0.2 * RATE)), lambda p: np.tanh(3 * np.sin(p))) * hit(0.2, 0.01, 17), at, 0.5 * g)
    return out


@cue(-14, room=0.4)
def breath_blast():
    r = Rng(34)
    roar = sweep(r.noise(2.0), curve(2.0, (0, 700), (0.12, 2600), (2.0, 260)), 1.1) * curve(2.0, (0, 0), (0.05, 1), (0.9, 0.7), (2.0, 0))
    growl = tone(curve(2.0, (0, 95), (2.0, 48)), lambda p: np.tanh(4 * np.sin(p) + np.sin(p * 1.49))) * curve(2.0, (0, 0), (0.05, 1), (2.0, 0))
    return 1.5 * roar + 0.45 * band(growl, 50, 900) + 0.3 * grit(r, 2.0, 80, 1200, 8000) * curve(2.0, (0, 1), (2.0, 0))


@cue(-16)
def jaws_snap():
    r = Rng(35)
    out = np.zeros(int(0.9 * RATE))
    put(out, sweep(r.noise(0.2), np.geomspace(300, 1500, int(0.2 * RATE)), 0.6) * curve(0.2, (0, 0), (0.18, 1), (0.2, 0)), 0, 0.8)
    for k in range(5):
        put(out, strike(0.12, [(540 + 130 * k, 1), (1330 + 170 * k, 0.5)], 60), 0.19 + 0.006 * k, 0.6)
    put(out, strike(0.5, [(70, 1.2), (118, 0.8), (203, 0.4)], 12) + band(r.noise(0.5), 200, 3500) * hit(0.5, 0.001, 45), 0.19, 1.4)
    return out


@cue(-20)
def jaws_strain():
    r = Rng(36)
    x = grit(r, 0.6, 85, 180, 2600) * curve(0.6, (0, 0.2), (0.35, 1), (0.6, 0))
    return x + 0.7 * tone(np.geomspace(70, 118, int(0.6 * RATE)), lambda p: np.tanh(3 * np.sin(p))) * curve(0.6, (0, 0), (0.3, 1), (0.6, 0))


@cue(-16)
def jaws_break():
    r = Rng(37)
    out = np.zeros(int(1.0 * RATE))
    for at, g in ((0, 1), (0.07, 0.7)):
        put(out, band(r.noise(0.3), 400, 7000) * hit(0.3, 0.001, 50) + strike(0.3, [(260, 1), (610, 0.7), (990, 0.5)], 30), at, g)
    howl_ = tone(np.geomspace(310, 90, int(0.7 * RATE)), lambda p: np.tanh(2.5 * np.sin(p) + 0.8 * np.sin(1.51 * p)))
    put(out, band(howl_, 120, 1800) * hit(0.7, 0.05, 5), 0.1, 0.55)
    return out


@cue(-15)
def jaws_crunch():
    r = Rng(38)
    out = np.zeros(int(0.9 * RATE))
    put(out, strike(0.6, [(56, 1.3), (92, 0.8)], 10), 0.02, 1.6)
    for _ in range(26):
        put(out, band(r.noise(0.05), 500, 5500) * hit(0.05, 0.001, 110), 0.34 * r.random() ** 1.3, r.uniform(0.4, 1.4))
    return out


@cue(-20, room=0.3)
def fold_shut():
    """Stone settling in on itself, ever smaller."""
    r = Rng(39)
    out = np.zeros(int(1.5 * RATE))
    for k in range(6):
        f = 78 * 1.22**k
        put(out, strike(0.3, [(f, 1), (f * 1.7, 0.6)], 14) + 0.5 * band(r.noise(0.3), 150, 1300) * hit(0.3, 0.02, 20), 1.05 * (1 - 0.74**k) * 1.25, 1 - 0.1 * k)
    return out


@cue(-25, room=0.6)
def weep():
    r = Rng(40)
    secs = 2.8
    out = np.zeros(int(secs * RATE))
    for at, f in ((0.0, 233), (1.15, 208)):
        p = line(1.3, [(0, f * 1.12), (0.4, f * 1.18), (1.3, f * 0.86)], 0.03)
        put(out, voice(p, [(0, "oo"), (0.5, "ah"), (1.3, "oo")], r, 0.3) * curve(1.3, (0, 0), (0.3, 1), (1.3, 0)), at, 0.8)
    for at in (0.5, 0.9, 1.6, 2.05, 2.5):
        put(out, bubble(r, r.uniform(900, 1500), 0.06), at, 0.7)
    return out


@cue(-25, room=0.3)
def rain():
    """Steady water on stone, and the heavier drops that land near by."""
    r = Rng(207)
    secs = 2.6
    gust = 0.85 + 0.15 * np.sin(2 * np.pi * ts(secs) / 1.3)
    out = (band(r.noise(secs), 700, 4200) * 0.55 + band(r.noise(secs), 160, 650) * 0.5) * gust
    for at in np.sort(r.uniform(0.1, secs - 0.3, 28)):
        put(out, bubble(r, r.uniform(700, 2300), 0.035), at, r.uniform(0.25, 0.9))
    return out * curve(secs, (0, 0.3), (0.3, 1), (secs - 0.2, 1), (secs, 0.35))


@cue(-15, room=0.35)
def crack_wide():
    r = Rng(41)
    out = np.zeros(int(1.5 * RATE))
    for k, at in enumerate((0, 0.09, 0.15)):
        put(out, band(r.noise(0.4), 300, 8000) * hit(0.4, 0.001, 34), at, 0.6 + 0.35 * k)
    put(out, strike(0.9, [(49, 1.4), (83, 1), (131, 0.6)], 6), 0.15, 1.7)
    put(out, debris(r, 1.2, 34, 260, 1700), 0.17, 0.6)
    return out


@cue(-18, room=0.4)
def stone_settle():
    r = Rng(42)
    out = band(r.noise(1.2), 60, 380) * curve(1.2, (0, 0), (0.2, 1), (1.2, 0))
    put(out, strike(0.6, [(55, 1.3), (88, 0.8)], 9), 0.25, 1.3)
    put(out, debris(r, 0.9, 10, 260, 900), 0.25, 0.4)
    return out


def iron(secs, f, decay):
    return strike(secs, [(f, 1), (f * 1.004, 0.7), (f * 2.32, 0.6), (f * 3.87, 0.35), (f * 5.43, 0.15)], decay)


@cue(-18, room=0.35)
def signal_bell():
    r = Rng(107)
    out = np.zeros(int(1.3 * RATE))
    put(out, iron(1.3, 740, 3.2) + 0.5 * band(r.noise(1.3), 1200, 4500) * hit(1.3, 0.001, 90), 0)
    put(out, strike(0.2, [(150, 1), (265, 0.7), (610, 0.4)], 38) + band(r.noise(0.2), 200, 1800) * hit(0.2, 0.001, 70), 0.17, 0.9)
    return out


def chuffs(r, secs, ats, swell):
    out = np.zeros(int(secs * RATE))
    for k, at in enumerate(ats):
        puff = band(r.noise(0.22), 250, 2400) * hit(0.22, 0.02, 17)
        put(out, puff, at, swell(at) * (1.0 if k % 4 == 0 else 0.6))
    return out


def joints(r, secs, ats, swell):
    out = np.zeros(int(secs * RATE))
    for at in ats:
        for late, g in ((0.0, 1.0), (0.085, 0.75)):
            knock = strike(0.14, [(105, 1), (178, 0.6), (420, 0.3)], 34) + 0.5 * band(r.noise(0.14), 300, 2000) * hit(0.14, 0.001, 80)
            put(out, knock, at + late, g * swell(at))
    return out


def whistle(r, pitch):
    n = len(pitch)
    x = sum(a * tone(pitch * k) for k, a in ((1, 1.0), (1.26, 0.8), (1.5, 0.65), (2.0, 0.25)))
    return x + 1.6 * band(r.noise(n / RATE)[:n], 700, 2600)


@cue(-24, room=0.12)
def train_bed():
    r = Rng(108)
    secs = 2.0
    swell = lambda at: 0.6 + 0.4 * at / secs
    rumble = band(r.noise(secs), 45, 220) * 0.55 * (1 + 0.3 * np.sin(2 * np.pi * 7.3 * ts(secs)))
    out = rumble + joints(r, secs, (0.04, 0.5, 0.96, 1.42), swell) + 0.6 * chuffs(r, secs, np.arange(8) * 0.24, swell)
    return out * curve(secs, (0, 0.3), (0.12, 1), (1.75, 1), (2.0, 0.15))


@cue(-16, room=0.3)
def train_pass():
    r = Rng(109)
    secs = 2.4
    near = curve(secs, (0, 0.5), (0.45, 1), (1.0, 0.55), (2.4, 0))
    rush = sweep(r.noise(secs), curve(secs, (0, 700), (0.45, 2400), (2.4, 250)), 1.0) * near
    wheels = joints(r, secs, (0.05, 0.3, 0.52, 0.74, 1.0, 1.3, 1.66), lambda at: np.interp(at, [0, 0.5, 2.0], [0.7, 1.0, 0.15]))
    pitch = curve(secs, (0, 440), (0.4, 436), (0.75, 372), (2.4, 355))
    toot = whistle(r, pitch) * curve(secs, (0, 0), (0.06, 0.8), (0.45, 1), (1.0, 0.45), (1.9, 0), (2.4, 0))
    return 1.1 * rush + wheels + 0.3 * toot


@cue(-14, room=0.3)
def train_hit():
    r = Rng(110)
    out = np.zeros(int(1.5 * RATE))
    toot = whistle(r, curve(0.34, (0, 430), (0.34, 470))) * curve(0.34, (0, 0), (0.02, 0.7), (0.32, 1), (0.34, 0))
    put(out, toot, 0, 0.3)
    put(out, band(r.noise(0.6), 90, 4200) * hit(0.6, 0.002, 14), 0.33, 2.2)
    put(out, strike(0.9, [(62, 1.4), (97, 0.9), (158, 0.6)], 7), 0.33, 2.0)
    put(out, iron(1.1, 208, 4.5), 0.33, 0.8)
    put(out, debris(r, 0.7, 16, 500, 2200), 0.37, 0.6)
    return out


def click(r, f):
    return strike(0.06, [(f, 1), (f * 1.71, 0.6), (f * 2.9, 0.25)], 120) + 0.6 * band(r.noise(0.06), 900, 4200) * hit(0.06, 0.001, 200)


@cue(-20, room=0.15)
def cog_wind():
    r = Rng(111)
    out = np.zeros(int(0.8 * RATE))
    at = 0.0
    for turn, clicks in enumerate((4, 5)):
        for k in range(clicks):
            put(out, click(r, 1150 + 60 * k + 140 * turn + r.uniform(-40, 40)), at, 0.6 + 0.08 * k)
            at += 0.052
        put(out, strike(0.12, [(310, 1), (520, 0.5)], 40), at, 0.7)
        at += 0.13
    return out


@cue(-17, room=0.25)
def cog_snap():
    r = Rng(112)
    out = np.zeros(int(1.6 * RATE))
    put(out, band(r.noise(0.2), 500, 4500) * hit(0.2, 0.001, 55), 0, 1.6)
    put(out, strike(0.9, [(236, 1), (389, 0.7), (641, 0.6), (1067, 0.3)], 6), 0, 1.0)
    spin = tone(curve(1.0, (0, 620), (1.0, 70)), lambda p: np.tanh(2 * np.sin(p))) * curve(1.0, (0, 0.6), (1.0, 0))
    put(out, band(spin, 80, 2200), 0.03, 0.35)
    at, gap = 0.08, 0.035
    while at < 1.45:
        put(out, click(r, 1350 - 520 * at), at, 0.9 - 0.45 * at)
        at += gap
        gap *= 1.14
    return out


def squelch(r, secs, count):
    out = np.zeros(int(secs * RATE))
    for _ in range(count):
        size = r.uniform(0.035, 0.08)
        put(out, bubble(r, r.uniform(180, 700), size), (secs - 0.09) * r.random(), r.uniform(0.2, 1))
    return out


@cue(-19, room=0.15)
def pod_split():
    r = Rng(113)
    out = np.zeros(int(1.2 * RATE))
    stretch = sweep(r.noise(0.55), np.geomspace(250, 900, int(0.55 * RATE)), 0.35) * curve(0.55, (0, 0.25), (0.5, 1), (0.55, 0))
    put(out, stretch * (1 + 0.6 * np.sin(2 * np.pi * np.cumsum(curve(0.55, (0, 14), (0.55, 34))) / RATE)), 0, 0.8)
    put(out, squelch(r, 0.5, 14), 0.02, 0.45)
    put(out, band(r.noise(0.3), 250, 3200) * hit(0.3, 0.003, 22), 0.52, 1.6)
    put(out, tone(curve(0.3, (0, 190), (0.3, 60))) * hit(0.3, 0.004, 13), 0.52, 1.2)
    put(out, squelch(r, 0.55, 22), 0.55, 0.7)
    return out


@cue(-20, room=0.15)
def pod_wither():
    r = Rng(114)
    secs = 1.1
    crumple = grit(r, secs, 240, 700, 4800) * curve(secs, (0, 1), (0.15, 0.8), (0.55, 0.45), (1.1, 0))
    fold = band(r.noise(secs), 110, 600) * hit(secs, 0.01, 7)
    put(crumple, debris(r, 0.7, 16, 500, 1500), 0.05, 0.35)
    return crumple + 1.1 * fold


@cue(-20, room=0.4)
def spore_bloom():
    r = Rng(115)
    secs = 1.8
    puff = sweep(r.noise(secs), curve(secs, (0, 420), (0.2, 1300), (1.8, 800)), 0.9) * curve(secs, (0, 0), (0.05, 1), (0.5, 0.35), (1.8, 0))
    rise = 0
    for f, g in ((466, 1.0), (494, 0.8), (698, 0.6), (932, 0.3)):
        rise = rise + g * tone(f * curve(secs, (0, 0.92), (1.8, 1.22)) * (1 + 0.012 * np.sin(2 * np.pi * 6.7 * ts(secs) + f)))
    shimmer = rise * (1 + 0.5 * np.sin(2 * np.pi * 11 * ts(secs))) * curve(secs, (0, 0), (0.25, 0.25), (1.1, 1), (1.8, 0))
    return 1.3 * puff + 0.16 * shimmer


def glass(secs, f, decay):
    return strike(secs, [(f, 1), (f * 1.003, 0.8), (f * 2.32, 0.35), (f * 4.25, 0.12)], decay, 0.8)


@cue(-21, room=0.4)
def goblet():
    r = Rng(116)
    out = glass(1.6, 1046, 2.6)
    put(out, band(r.noise(0.05), 1500, 4500) * hit(0.05, 0.001, 150), 0, 0.5)
    put(out, strike(0.15, [(190, 1), (320, 0.5)], 45), 0, 0.3)
    return out


@cue(-17, room=0.12)
def gulp():
    r = Rng(117)
    out = np.zeros(int(1.0 * RATE))
    slurp = sweep(r.noise(0.26), np.geomspace(350, 1500, int(0.26 * RATE)), 0.4) * curve(0.26, (0, 0.3), (0.23, 1), (0.26, 0))
    put(out, slurp, 0, 0.8)
    throat = tone(curve(0.4, (0, 260), (0.14, 75), (0.24, 68), (0.4, 210)), lambda p: np.tanh(2.2 * np.sin(p)))
    put(out, band(throat, 50, 900) * curve(0.4, (0, 0), (0.04, 1), (0.2, 0.7), (0.3, 1), (0.4, 0)), 0.27, 1.2)
    put(out, bubble(r, 130, 0.16), 0.5, 0.9)
    put(out, squelch(r, 0.2, 5), 0.29, 0.5)
    put(out, band(r.noise(0.25), 200, 1100) * hit(0.25, 0.04, 14), 0.68, 0.35)
    return out


@cue(-14, room=0.35)
def gorge():
    r = Rng(118)
    secs = 1.9
    pitch = curve(1.5, (0, 82), (0.3, 128), (0.8, 96), (1.5, 52))
    growl = tone(pitch, lambda p: np.tanh(4 * np.sin(p) + 1.4 * np.sin(p * 1.51) + np.sin(p * 0.5)))
    throat = voice(pitch * 1.5, [(0, "oo"), (0.35, "ah"), (1.5, "oo")], r, 0.5, 2.2)
    belch = (0.8 * band(growl, 50, 1400) + 0.5 * throat) * (1 + 0.45 * band(r.noise(1.5), 14, 40) * 6)
    out = np.zeros(int(secs * RATE))
    put(out, belch * curve(1.5, (0, 0), (0.07, 1), (0.9, 0.8), (1.5, 0)), 0)
    put(out, strike(0.5, [(72, 1.2), (121, 0.8)], 10) + band(r.noise(0.5), 150, 3000) * hit(0.5, 0.001, 24), 0.95, 1.6)
    for _ in range(9):
        f = r.uniform(700, 1900)
        put(out, glass(0.4, f, 12) + 0.6 * band(r.noise(0.4), 900, 4500) * hit(0.4, 0.001, 80), 0.97 + 0.5 * r.random() ** 2, r.uniform(0.15, 0.45))
    return out


@cue(-18, room=0.8)
def tick():
    r = Rng(119)
    out = np.zeros(int(1.0 * RATE))
    put(out, strike(0.5, [(212, 1), (347, 0.8), (583, 0.6), (1420, 0.35)], 22), 0, 1.0)
    put(out, band(r.noise(0.1), 900, 4200) * hit(0.1, 0.001, 140), 0, 1.2)
    put(out, strike(0.5, [(68, 1), (109, 0.5)], 11), 0, 1.1)
    return out


def still_bell(secs):
    return strike(secs, [(392, 1), (393.2, 0.8), (784.5, 0.45), (941, 0.35), (1176, 0.2), (1578, 0.1)], 1.7, 0.7)


@cue(-19, room=0.0)
def rewind():
    r = Rng(120)
    secs = 1.3
    back = still_bell(secs)[::-1].copy()
    suck = sweep(r.noise(secs), np.geomspace(250, 3200, len(back)), 0.6) * curve(secs, (0, 0.05), (1.0, 0.25), (1.3, 1))
    return back + 0.45 * suck


@cue(-20, room=0.6)
def moment_pass():
    r = Rng(121)
    out = still_bell(2.6)
    put(out, band(r.noise(0.08), 700, 2800) * hit(0.08, 0.001, 90), 0, 0.3)
    return out * curve(2.6, (0, 1), (1.6, 1), (2.6, 0))


#
# One small instrument carries the interface and every reward: a struck wooden bar with a
# bright ring (`bar`), tuned to A minor / C major so the cues sit with one another. Bodies,
# doors and floors are noise and knocks, so nothing in the world sounds like a menu.


C5, D5, E5, G5, A5, B5 = 523.25, 587.33, 659.26, 783.99, 880.0, 987.77


def blob(r, f, secs=0.16, up=1.9):
    """Something soft leaving the ground, or finding it: a low wet note that bends."""
    x = tone(curve(secs, (0, f), (secs * 0.35, f * up), (secs, f * 0.8)), lambda p: np.sin(p + 0.7 * np.sin(p * 2)))
    return x * hit(secs, 0.008, 3.2 / secs) + 0.35 * squelch(r, secs, 4)


@cue(-20, room=0.25)
def slime_roll():
    """Three of them coming loose, one after another, and landing."""
    r = Rng(401)
    out = np.zeros(int(1.3 * RATE))
    put(out, squelch(r, 0.5, 16), 0.0, 0.8)
    for k, (at, f) in enumerate(((0.12, 210), (0.36, 262), (0.60, 172))):
        put(out, blob(r, f, 0.17, 2.1), at, 0.9)
        put(out, blob(r, f * 0.55, 0.2, 0.7), at + 0.28, 1.0 - 0.1 * k)
    return out


@cue(-26, room=0.2)
def slime_hop():
    r = Rng(402)
    out = np.zeros(int(1.25 * RATE))
    for at, f, loud in ((0.0, 190, 0.9), (0.31, 235, 0.7), (0.58, 165, 1.0), (0.90, 215, 0.6)):
        put(out, blob(r, f, 0.12, 1.7), at, loud)
        put(out, band(r.noise(0.06), 300, 1600) * hit(0.06, 0.002, 60), at + 0.17, 0.35 * loud)
    return out


@cue(-17, room=0.25)
def slime_pop():
    r = Rng(403)
    out = np.zeros(int(0.7 * RATE))
    put(out, tone(curve(0.09, (0, 240), (0.09, 980))) * hit(0.09, 0.004, 30), 0, 0.9)
    put(out, band(r.noise(0.14), 500, 6000) * hit(0.14, 0.001, 38), 0.05, 1.4)
    put(out, squelch(r, 0.45, 18), 0.07, 0.8)
    for k in range(5):
        put(out, bubble(r, 420 + 160 * r.random(), 0.07), 0.16 + 0.08 * k, 0.4)
    return out


@cue(-17, room=0.4)
def slime_home():
    """Swallowed, and he is the bigger for it."""
    r = Rng(404)
    out = np.zeros(int(1.3 * RATE))
    slurp = sweep(r.noise(0.34), np.geomspace(1500, 260, int(0.34 * RATE)), 0.4) * curve(0.34, (0, 0.2), (0.28, 1), (0.34, 0))
    put(out, slurp, 0, 0.9)
    swell = tone(curve(0.8, (0, 62), (0.25, 96), (0.8, 110)), lambda p: np.tanh(1.8 * np.sin(p) + 0.6 * np.sin(p * 2)))
    put(out, band(swell, 45, 700) * curve(0.8, (0, 0), (0.08, 1), (0.4, 0.7), (0.8, 0)), 0.30, 1.3)
    put(out, squelch(r, 0.4, 10), 0.32, 0.6)
    return out


@cue(-20, room=0.45)
def slime_sulk():
    """He looks for them, and there is nobody."""
    r = Rng(405)
    secs = 1.4
    pitch = curve(secs, (0, 150), (0.25, 172), (1.4, 78))
    moan = voice(pitch, [(0, "oo"), (0.5, "ah"), (1.4, "oo")], r, 0.35, 1.8)
    out = moan * curve(secs, (0, 0), (0.12, 1), (0.8, 0.7), (secs, 0))
    put(out, squelch(r, 0.7, 12), 0.5, 0.35)
    return out


@cue(-16, room=0.55)
def slime_call():
    """One low call, and then all the little ones turning round."""
    r = Rng(406)
    secs = 1.9
    pitch = curve(1.4, (0, 68), (0.35, 104), (0.9, 98), (1.4, 70))
    low = tone(pitch, lambda p: np.tanh(2.4 * np.sin(p) + 0.8 * np.sin(p * 1.5)))
    call = 0.9 * band(low, 45, 900) + 0.7 * voice(pitch * 2, [(0, "oo"), (0.4, "ah"), (1.4, "oo")], r, 0.4, 2.0)
    out = np.zeros(int(secs * RATE))
    put(out, call * curve(1.4, (0, 0), (0.12, 1), (0.95, 0.9), (1.4, 0)), 0)
    for k in range(6):
        put(out, blob(r, 230 + 60 * (k * 5 % 6), 0.13, 1.8), 0.85 + 0.13 * k, 0.55)
    return out


@cue(-17, room=0.35)
def slime_form():
    """All of it letting go, running, and holding again."""
    r = Rng(407)
    secs = 1.5
    run = sweep(r.noise(1.0), np.geomspace(260, 1300, int(1.0 * RATE)), 0.6) * curve(1.0, (0, 0.2), (0.3, 1), (0.8, 0.9), (1.0, 0))
    out = np.zeros(int(secs * RATE))
    put(out, run, 0, 0.45)
    put(out, squelch(r, 1.05, 46), 0, 0.9)
    for k in range(9):
        put(out, blob(r, 120 + 26 * k, 0.11, 1.6), 0.05 + 0.105 * k, 0.35)
    put(out, thump(74, 0.45, 9, 1.8), 1.0, 1.4)
    put(out, squelch(r, 0.4, 12), 1.0, 0.7)
    return out


def bar(f, secs=0.5, decay=9.0, ring=0.22):
    return strike(secs, [(f, 1), (f * 2.0, 0.28), (f * 3.93, ring), (f * 9.2 if f < 420 else f * 5.4, ring * 0.3)], decay)


def tune(secs, notes, decay=7.0, ring=0.22):
    """(time, hertz, loudness) struck one after another."""
    out = np.zeros(int(secs * RATE))
    for at, f, g in notes:
        put(out, bar(f, min(secs - at, 1.1), decay, ring), at, g)
    return out


def thump(f, secs=0.3, decay=16.0, drop=1.9):
    """A body taking a blow: a low note falling as it lands."""
    t = ts(secs)
    return tone(f * (1 + (drop - 1) * np.exp(-t * 38))) * hit(secs, 0.002, decay)


def slap(r, lo, hi, secs=0.12, decay=45.0):
    return band(r.noise(secs), lo, hi) * hit(secs, 0.001, decay)


def coin(r, f, secs=0.35):
    return strike(secs, [(f, 1), (f * 1.52, 0.7), (f * 2.31, 0.35)], 15 * r.uniform(0.9, 1.1), 0.5)


def pad(secs, freqs, attack, decay):
    """Soft held notes: for care, and nothing that hurts."""
    t = ts(secs)
    out = 0
    for k, f in enumerate(freqs):
        out = out + (np.sin(2 * np.pi * f * t + k) + 0.25 * np.sin(4 * np.pi * f * t)) * (1 + 0.15 * np.sin(2 * np.pi * (4 + k) * t))
    return out * hit(secs, attack, decay) / len(freqs)


@cue(-31, room=0.0)
def ui_move():
    r = Rng(43)
    return strike(0.06, [(1150, 1), (2300, 0.25)], 90) + 0.25 * slap(r, 1500, 4500, 0.06, 160)


@cue(-25, room=0.0)
def ui_press():
    r = Rng(44)
    out = np.zeros(int(0.16 * RATE))
    put(out, strike(0.14, [(420, 1), (840, 0.5), (1670, 0.3)], 42) + 0.4 * slap(r, 700, 3500, 0.14, 120), 0)
    return out


@cue(-24, room=0.0)
def ui_refuse():
    """Two dull knocks on a shut lid."""
    r = Rng(45)
    out = np.zeros(int(0.3 * RATE))
    for at, f in ((0, 190), (0.095, 160)):
        put(out, strike(0.18, [(f, 1), (f * 1.48, 0.8), (f * 2.7, 0.5)], 26) + 0.7 * slap(r, 250, 1200, 0.18, 70), at)
    return out


@cue(-26, room=0.05)
def ui_open():
    r = Rng(46)
    out = tune(0.42, [(0, E5 / 2, 0.8), (0.055, A5 / 2, 1)], 14, 0.15)
    put(out, sweep(r.noise(0.2), np.geomspace(900, 3200, int(0.2 * RATE)), 0.6) * hit(0.2, 0.05, 18), 0, 0.5)
    return out


@cue(-27, room=0.05)
def ui_close():
    r = Rng(47)
    out = tune(0.36, [(0, E5 / 2, 1.2), (0.05, A5 / 4, 1.1)], 20, 0.08)
    put(out, sweep(r.noise(0.16), np.geomspace(2200, 400, int(0.16 * RATE)), 0.6) * hit(0.16, 0.012, 20), 0, 0.5)
    put(out, thump(150, 0.15, 30, 1.2), 0.05, 0.6)
    return out


@cue(-22, room=0.06)
def buy():
    """Coins put down on a counter, and the thing pushed across it."""
    r = Rng(48)
    out = np.zeros(int(0.6 * RATE))
    for k, at in enumerate((0, 0.05, 0.085)):
        put(out, coin(r, 1750 * r.uniform(0.9, 1.12), 0.25), at, 0.5 - 0.1 * k)
    put(out, strike(0.3, [(145, 1), (236, 0.7), (410, 0.4)], 20), 0.17, 1.5)
    put(out, slap(r, 200, 1500, 0.2, 35), 0.17, 0.5)
    return out


@cue(-23, room=0.1)
def coins():
    """Coins coming your way: a rising handful."""
    r = Rng(49)
    out = np.zeros(int(0.75 * RATE))
    for k in range(7):
        put(out, coin(r, 1350 * 1.075**k * r.uniform(0.98, 1.03), 0.4), 0.052 * k + r.uniform(0, 0.012), 0.55 + 0.06 * k)
    return out


@cue(-22, room=0.05)
def equip():
    """A strap pulled through and a buckle seated."""
    r = Rng(50)
    out = np.zeros(int(0.45 * RATE))
    put(out, sweep(r.noise(0.17), np.geomspace(700, 2600, int(0.17 * RATE)), 0.5) * hit(0.17, 0.012, 10), 0, 0.9)
    put(out, strike(0.25, [(610, 1), (980, 0.7), (1710, 0.4)], 26), 0.16, 0.7)
    put(out, thump(150, 0.2, 24), 0.16, 0.8)
    return out


@cue(-17, room=0.2)
def anvil():
    """A blow that landed: iron rings, and there is weight under it."""
    r = Rng(51)
    out = strike(0.9, [(640, 1), (1015, 0.6), (1733, 0.45), (2610, 0.22)], 7, 0.8)
    put(out, thump(120, 0.3, 17), 0, 1.6)
    put(out, slap(r, 1200, 6000, 0.1, 70), 0, 0.8)
    return out


@cue(-21, room=0.08)
def anvil_miss():
    """The same hammer on cold metal: dead, flat, no ring."""
    r = Rng(52)
    return strike(0.3, [(233, 1), (318, 0.8), (575, 0.4)], 26) + thump(90, 0.3, 22) + 0.4 * slap(r, 300, 1800, 0.3, 45)


@cue(-21, room=0.1)
def brew():
    """A cork, a pour, and it settles."""
    r = Rng(53)
    out = np.zeros(int(1.1 * RATE))
    put(out, tone(np.geomspace(330, 760, int(0.05 * RATE))) * hit(0.05, 0.004, 40), 0, 1.6)
    for k in range(13):
        put(out, bubble(r, 330 + 34 * k + r.uniform(-40, 40), 0.09), 0.1 + 0.055 * k, 0.4 + 0.02 * k)
    put(out, bar(G5, 0.3, 14), 0.8, 0.35)
    return out


@cue(-29, room=0.08)
def step_stone():
    r = Rng(54)
    out = 0.6 * thump(140, 0.13, 42, 1.3) + 1.1 * slap(r, 500, 2600, 0.13, 75)
    put(out, slap(r, 700, 2600, 0.06, 90), 0.045, 0.3)
    return out


@cue(-30, room=0.0)
def step_grass():
    r = Rng(55)
    return sweep(r.noise(0.17), curve(0.17, (0, 1200), (0.06, 2600), (0.17, 1500)), 0.6) * hit(0.17, 0.018, 26) + 0.5 * thump(105, 0.17, 40, 1.2)


@cue(-30, room=0.0)
def step_sand():
    r = Rng(56)
    return band(r.noise(0.2), 350, 2300) * hit(0.2, 0.022, 21) + 0.4 * thump(90, 0.2, 38, 1.2)


@cue(-29, room=0.0)
def step_snow():
    r = Rng(57)
    return grit(r, 0.19, 420, 600, 3800) * hit(0.19, 0.02, 15) + 0.4 * thump(100, 0.19, 38, 1.2)


@cue(-29, room=0.0)
def step_mud():
    r = Rng(58)
    out = band(r.noise(0.24), 160, 900) * hit(0.24, 0.012, 26)
    put(out, bubble(r, 240, 0.09), 0.07, 0.9)
    return out + 0.6 * thump(95, 0.24, 32, 1.2)


@cue(-30, room=0.12)
def step_metal():
    r = Rng(59)
    return strike(0.26, [(310, 1), (497, 0.6), (873, 0.35)], 24) + 0.8 * thump(120, 0.26, 36, 1.2) + 0.2 * slap(r, 900, 3500, 0.26, 90)


@cue(-18, room=0.45)
def door_open():
    """A bolt thrown somewhere, then stone dragged aside."""
    r = Rng(60)
    out = np.zeros(int(1.5 * RATE))
    put(out, strike(0.3, [(210, 1), (346, 0.8), (720, 0.4)], 18), 0, 1.0)
    drag = band(r.noise(1.1), 70, 700) * (1 + 0.6 * np.sin(2 * np.pi * 13 * ts(1.1))) * curve(1.1, (0, 0), (0.1, 1), (0.85, 0.8), (1.1, 0))
    put(out, drag, 0.14, 0.9)
    put(out, thump(62, 0.4, 11), 1.05, 1.5)
    return out


@cue(-21, room=0.45)
def stairs():
    """Feet going down and away."""
    r = Rng(61)
    out = np.zeros(int(1.3 * RATE))
    for k in range(5):
        put(out, 0.7 * thump(150 * 0.93**k, 0.2, 26, 1.3) + 1.2 * slap(r, 400, 2200, 0.2, 60), 0.19 * k, 1 - 0.15 * k)
    return out


@cue(-15, room=0.2)
def trap():
    """A catch lets go and something heavy arrives."""
    r = Rng(62)
    out = np.zeros(int(0.8 * RATE))
    put(out, strike(0.12, [(1250, 1), (2040, 0.6)], 55), 0, 0.6)
    put(out, slap(r, 400, 6000, 0.2, 38), 0.05, 1.4)
    put(out, thump(105, 0.45, 11, 2.2), 0.05, 2.0)
    return out


@cue(-22, room=0.12)
def disarm():
    r = Rng(63)
    out = np.zeros(int(0.5 * RATE))
    for at, f in ((0, 1500), (0.09, 1240), (0.19, 900)):
        put(out, strike(0.12, [(f, 1), (f * 1.6, 0.4)], 60), at, 0.6)
    put(out, thump(180, 0.2, 24, 1.2), 0.2, 1)
    return out


@cue(-19, room=0.22)
def chest_open():
    """Latch, hinge, and a warm breath of what is inside."""
    r = Rng(64)
    out = np.zeros(int(1.0 * RATE))
    put(out, strike(0.2, [(520, 1), (845, 0.6)], 32), 0, 0.8)
    put(out, thump(125, 0.25, 20), 0.0, 1.0)
    at = 0.12
    while at < 0.42:
        f = 280 + 520 * at
        put(out, strike(0.07, [(f, 1), (f * 2.3, 0.5), (f * 3.8, 0.3)], 60), at, 0.35)
        at += 0.026 * r.uniform(0.8, 1.2)
    put(out, tune(0.5, [(0, C5, 0.5), (0.06, G5, 0.5)], 8), 0.44, 0.9)
    return out


@cue(-24, room=0.08)
def gather():
    """A stem snapped and dropped in the bag."""
    r = Rng(65)
    out = np.zeros(int(0.32 * RATE))
    put(out, slap(r, 800, 4500, 0.1, 80) + 0.6 * strike(0.1, [(730, 1), (1290, 0.5)], 60), 0)
    put(out, thump(170, 0.18, 28, 1.2) + 0.3 * slap(r, 300, 1200, 0.18, 40), 0.11, 0.8)
    return out


@cue(-25, room=0.06)
def pickup():
    r = Rng(66)
    out = np.zeros(int(0.3 * RATE))
    put(out, tone(np.geomspace(260, 640, int(0.07 * RATE))) * hit(0.07, 0.004, 30), 0, 1.2)
    put(out, tone(np.geomspace(390, 940, int(0.07 * RATE))) * hit(0.07, 0.004, 30), 0.06, 0.8)
    put(out, slap(r, 500, 2500, 0.08, 70), 0, 0.5)
    return out


@cue(-19, room=0.25)
def notice():
    """Something has seen you: a snort and a low rising growl."""
    r = Rng(67)
    p = curve(0.62, (0, 95), (0.2, 150), (0.62, 112))
    growl = tone(p, lambda a: np.tanh(2.2 * np.sin(a) + 1.1 * np.sin(1.49 * a)))
    x = band(growl, 90, 1100) * (1 + 0.6 * np.sin(2 * np.pi * 27 * ts(0.62))) * hit(0.62, 0.015, 5.5)
    return x + 0.8 * band(r.noise(0.62), 500, 2200) * hit(0.62, 0.008, 17)


@cue(-22, room=0.12)
def loot_common():
    return tune(0.45, [(0, C5, 0.8), (0.07, E5, 0.8)], 12)


@cue(-21, room=0.2)
def loot_rare():
    return tune(0.75, [(0, C5, 0.8), (0.075, E5, 0.8), (0.15, G5, 1)], 8)


@cue(-20, room=0.32)
def loot_epic():
    x = tune(1.15, [(0, C5, 0.8), (0.08, E5, 0.8), (0.16, G5, 0.9), (0.24, C5 * 2, 1.1)], 5.5)
    return x + 0.5 * pad(1.15, [C5 / 2, G5 / 2], 0.2, 3.5)


@cue(-18, room=0.45)
def loot_legendary():
    r = Rng(68)
    x = tune(1.9, [(0, C5, 0.8), (0.09, E5, 0.8), (0.18, G5, 0.9), (0.27, B5, 1.0), (0.42, C5 * 2, 1.3), (0.42, E5 * 2, 0.6)], 4)
    x += 0.8 * pad(1.9, [C5 / 4, C5 / 2, G5 / 2], 0.4, 2)
    shimmer = sweep(r.noise(1.9), curve(1.9, (0, 2500), (0.6, 4800), (1.9, 3500)), 0.35) * curve(1.9, (0, 0), (0.45, 0.5), (1.9, 0))
    return x + 0.35 * shimmer


@cue(-17, room=0.3)
def fight_start():
    """Two drums and a drawn edge."""
    r = Rng(69)
    out = np.zeros(int(1.0 * RATE))
    put(out, thump(92, 0.4, 11), 0, 1.4)
    put(out, thump(118, 0.5, 9), 0.17, 1.8)
    put(out, slap(r, 200, 1400, 0.2, 35), 0.17, 0.7)
    put(out, strike(0.7, [(1180, 1), (1890, 0.5), (2790, 0.25)], 8, 0.5), 0.17, 0.25)
    return out


@cue(-15, room=0.35)
def ambush():
    """Wrong-footed: a stab from above onto a falling low note."""
    r = Rng(70)
    out = np.zeros(int(1.2 * RATE))
    for f, g in ((622, 0.8), (659, 0.8), (311, 1)):
        put(out, tone(np.full(int(0.8 * RATE), f), lambda p: np.tanh(1.8 * np.sin(p))) * hit(0.8, 0.004, 6), 0, 0.4 * g)
    put(out, thump(110, 0.9, 5, 2.4), 0, 2.0)
    put(out, slap(r, 300, 5000, 0.25, 26), 0, 0.9)
    return out


@cue(-18, room=0.28)
def surprise():
    """You have the jump: quick feet, then a bright stop."""
    r = Rng(71)
    out = np.zeros(int(0.95 * RATE))
    for k in range(3):
        put(out, thump(150 + 20 * k, 0.12, 40, 1.3) + 0.3 * slap(r, 600, 2600, 0.12, 70), 0.07 * k, 0.8)
    put(out, tune(0.7, [(0, G5, 0.9), (0.0, C5 * 2, 1.0), (0.0, E5, 0.6)], 6), 0.23, 1)
    return out


@cue(-17, room=0.1)
def hit_blunt():
    r = Rng(72)
    return 1.2 * thump(128, 0.35, 15) + 1.7 * slap(r, 250, 1500, 0.35, 34) + 0.5 * strike(0.35, [(330, 1), (590, 0.6)], 26) + 0.3 * slap(r, 1500, 4000, 0.35, 90)


@cue(-17, room=0.1)
def hit_slash():
    r = Rng(73)
    out = sweep(r.noise(0.36), np.geomspace(4600, 900, int(0.36 * RATE)), 0.5) * hit(0.36, 0.005, 17) * 1.3
    put(out, strike(0.3, [(1480, 1), (2230, 0.5)], 24), 0, 0.25)
    return out + 1.1 * thump(150, 0.36, 20)


@cue(-17, room=0.08)
def hit_pierce():
    r = Rng(74)
    out = np.zeros(int(0.32 * RATE))
    put(out, slap(r, 1400, 5000, 0.08, 110), 0, 1.1)
    put(out, strike(0.2, [(340, 1), (690, 0.6)], 34), 0.012, 0.9)
    put(out, thump(170, 0.28, 22, 1.5), 0.012, 1.3)
    return out


@cue(-17, room=0.15)
def hit_water():
    r = Rng(75)
    out = sweep(r.noise(0.55), curve(0.55, (0, 900), (0.08, 1900), (0.55, 420)), 0.8) * hit(0.55, 0.008, 9) + 1.0 * thump(110, 0.55, 14)
    for k in range(6):
        put(out, bubble(r, r.uniform(420, 900), 0.08), 0.1 + 0.055 * k, 0.45)
    return out


@cue(-17, room=0.2)
def hit_ice():
    r = Rng(76)
    out = np.zeros(int(0.65 * RATE))
    put(out, slap(r, 900, 5200, 0.12, 60), 0, 0.9)
    put(out, thump(135, 0.3, 19), 0, 1.2)
    for k in range(9):
        f = r.uniform(1300, 3000)
        put(out, strike(0.22, [(f, 1), (f * 1.47, 0.4)], 26), 0.02 + 0.32 * r.random() ** 1.5, r.uniform(0.15, 0.45))
    return out


@cue(-17, room=0.12)
def hit_fire():
    r = Rng(77)
    roar = sweep(r.noise(0.62), curve(0.62, (0, 700), (0.06, 1900), (0.62, 330)), 0.9) * hit(0.62, 0.01, 7.5)
    return 1.3 * roar + 1.2 * thump(100, 0.62, 12) + 0.3 * grit(r, 0.62, 80, 1200, 5500) * hit(0.62, 0.04, 6)


@cue(-17, room=0.2)
def hit_lightning():
    r = Rng(78)
    out = np.zeros(int(0.6 * RATE))
    for at, g in ((0, 1.3), (0.06, 0.6), (0.11, 0.9), (0.19, 0.5), (0.24, 0.6)):
        put(out, slap(r, 1400, 5200, 0.05, 130), at, g)
    buzz = tone(np.full(int(0.4 * RATE), 233.0) * (1 + 0.5 * (r.noise(0.4) > 1.2)), lambda p: np.sign(np.sin(p)))
    put(out, band(buzz, 400, 3400) * hit(0.4, 0.002, 7), 0.0, 0.5)
    put(out, thump(120, 0.3, 24, 2.3), 0, 1.5)
    return out


@cue(-18, room=0.12)
def hit_wind():
    r = Rng(79)
    out = sweep(r.noise(0.55), curve(0.55, (0, 500), (0.12, 2100), (0.55, 700)), 0.35) * hit(0.55, 0.012, 7)
    return 1.3 * out + 0.9 * thump(125, 0.55, 18)


@cue(-16, room=0.18)
def hit_earth():
    r = Rng(80)
    out = np.zeros(int(0.8 * RATE))
    put(out, thump(82, 0.6, 9, 2.0), 0, 1.9)
    put(out, slap(r, 150, 1000, 0.3, 22), 0, 1.0)
    put(out, debris(r, 0.65, 16, 260, 1100), 0.04, 0.6)
    return out


@cue(-18, room=0.1)
def hit_poison():
    """Wet and wrong: a splat that keeps working."""
    r = Rng(81)
    out = band(r.noise(0.65), 250, 1700) * hit(0.65, 0.004, 24) + 1.1 * thump(120, 0.65, 18)
    for k in range(5):
        t = ts(0.12)
        b = tone(np.linspace(520 - 50 * k, 250 - 20 * k, len(t))) * hit(0.12, 0.01, 22)
        put(out, b, 0.07 + 0.095 * k, 0.55 - 0.06 * k)
    return out


@cue(-17, room=0.35)
def hit_holy():
    r = Rng(82)
    out = np.zeros(int(0.9 * RATE))
    put(out, thump(130, 0.35, 17), 0, 1.4)
    put(out, slap(r, 700, 4200, 0.15, 45), 0, 0.6)
    put(out, tune(0.85, [(0, A5, 0.8), (0, E5 * 2, 0.6), (0, A5 / 2, 0.5)], 6, 0.35), 0, 0.7)
    return out


@cue(-17, room=0.35)
def hit_dark():
    """The sound goes in before it comes out."""
    r = Rng(83)
    out = band(tone(np.geomspace(190, 55, int(0.8 * RATE)), lambda p: np.tanh(2.6 * np.sin(p) + 1.2 * np.sin(1.06 * p))), 60, 900) * hit(0.8, 0.006, 6)
    return 1.5 * out + 0.6 * thump(88, 0.8, 9) + 0.9 * sweep(r.noise(0.8), np.geomspace(1700, 260, int(0.8 * RATE)), 0.5) * hit(0.8, 0.006, 9)


@cue(-18, room=0.3)
def hit_mind():
    """Two close notes beating against each other inside a skull."""
    r = Rng(84)
    t = ts(0.7)
    x = (np.sin(2 * np.pi * 466 * t) + np.sin(2 * np.pi * 494 * t) + 0.5 * np.sin(2 * np.pi * 932 * t * (1 - 0.12 * t))) * hit(0.7, 0.004, 7)
    return 0.7 * x + 1.7 * thump(120, 0.7, 16) + 0.3 * slap(r, 700, 2600, 0.7, 50)


@cue(-20, room=0.2)
def hit_heavy():
    """Goes under a blow that took a real share of the health it landed on."""
    r = Rng(85)
    return 2.0 * thump(92, 0.6, 9, 2.2) + 0.6 * slap(r, 120, 700, 0.6, 20)


@cue(-17, room=0.25)
def crit():
    """A crack and a bright ring: only a critical has both."""
    r = Rng(86)
    out = np.zeros(int(0.7 * RATE))
    put(out, slap(r, 900, 6000, 0.1, 60), 0, 1.6)
    put(out, tune(0.65, [(0, E5 * 2, 0.9), (0.035, A5 * 2, 0.8)], 9, 0.1), 0, 0.6)
    put(out, thump(155, 0.25, 22), 0, 1.0)
    return out


@cue(-22, room=0.2)
def weak():
    """Found it: glass struck and sliding up, brighter than any bar of wood."""
    n = int(0.5 * RATE)
    up = np.minimum(np.geomspace(0.72, 1.7, n), 1.0)
    out = (tone(1568 * up) + 0.5 * tone(2349 * up)) * hit(0.5, 0.003, 9)
    put(out, strike(0.3, [(2637, 1), (3951, 0.35)], 14), 0.09, 0.5)
    return out


@cue(-21, room=0.08)
def resist():
    """It did not care: a dull knock and nothing after."""
    r = Rng(87)
    return strike(0.25, [(205, 1), (297, 0.9), (512, 0.8)], 30) + 0.8 * slap(r, 250, 1100, 0.25, 55)


@cue(-24, room=0.06)
def miss():
    r = Rng(88)
    return sweep(r.noise(0.3), curve(0.3, (0, 700), (0.1, 2400), (0.3, 800)), 0.35) * hit(0.3, 0.045, 14)


@cue(-21, room=0.12)
def guard():
    """A shield set, not struck."""
    r = Rng(89)
    return strike(0.7, [(392, 0.8), (631, 1), (1048, 0.7), (1733, 0.35)], 6.5) + 0.8 * thump(130, 0.7, 20, 1.3) + 0.3 * slap(r, 400, 2000, 0.7, 55)


@cue(-18, room=0.15)
def counter():
    """The shield, and the answer straight off it."""
    r = Rng(90)
    out = np.zeros(int(0.6 * RATE))
    put(out, strike(0.2, [(455, 1), (762, 0.6), (1210, 0.4)], 22), 0, 1)
    put(out, sweep(r.noise(0.22), np.geomspace(1200, 4200, int(0.22 * RATE)), 0.45) * hit(0.22, 0.03, 18), 0.07, 1.1)
    put(out, thump(145, 0.3, 18), 0.13, 1.6)
    return out


@cue(-22, room=0.4)
def heal():
    """Soft, rising and warm. Nothing in it is struck hard, so it cannot be heard as a blow."""
    x = pad(1.0, [C5, E5, G5], 0.09, 4)
    x += 0.6 * tune(1.0, [(0.0, C5, 0.6), (0.09, E5, 0.6), (0.18, G5, 0.8), (0.27, C5 * 2, 0.7)], 7, 0.08)
    return x


@cue(-21, room=0.35)
def barrier():
    """Glass drawn up around someone."""
    r = Rng(91)
    t = ts(0.8)
    up = np.sin(2 * np.pi * np.cumsum(np.geomspace(330, 660, len(t))) / RATE) * hit(0.8, 0.05, 5)
    out = 0.8 * up + 0.35 * sweep(r.noise(0.8), np.geomspace(900, 3600, len(t)), 0.3) * hit(0.8, 0.12, 6)
    put(out, bar(E5, 0.55, 9, 0.5), 0.16, 0.7)
    return out


@cue(-23, room=0.3)
def boon():
    return tune(0.65, [(0, A5 / 2, 0.7), (0.06, C5, 0.7), (0.12, E5, 0.9)], 9, 0.12) + 0.25 * pad(0.65, [A5 / 2, E5], 0.08, 6)


@cue(-22, room=0.35)
def cure():
    """Something lifted off: a low note let go into a high one."""
    r = Rng(92)
    out = np.zeros(int(0.85 * RATE))
    put(out, sweep(r.noise(0.4), np.geomspace(500, 3600, int(0.4 * RATE)), 0.4) * hit(0.4, 0.06, 7), 0, 0.7)
    put(out, tune(0.7, [(0.0, E5, 0.5), (0.12, A5, 0.7), (0.18, E5 * 2, 0.6)], 7, 0.15), 0, 1)
    return out


@cue(-21, room=0.15)
def ail_venom():
    r = Rng(93)
    out = np.zeros(int(0.7 * RATE))
    for k in range(7):
        t = ts(0.11)
        put(out, tone(np.linspace(360 - 22 * k, 190 - 10 * k, len(t))) * hit(0.11, 0.008, 20), 0.075 * k, 0.9 - 0.08 * k)
    return out + 0.35 * band(r.noise(0.7), 600, 2600) * hit(0.7, 0.01, 7)


@cue(-20, room=0.12)
def ail_bind():
    """Pulled tight."""
    r = Rng(94)
    out = np.zeros(int(0.6 * RATE))
    at = 0.0
    while at < 0.32:
        f = 240 + 520 * at
        put(out, strike(0.08, [(f, 1), (f * 2.1, 0.6), (f * 3.7, 0.3)], 50), at, 0.5 + at)
        at += max(0.034 - 0.06 * at, 0.012) * r.uniform(0.85, 1.15)
    put(out, thump(105, 0.25, 20), 0.33, 1.4)
    return out


@cue(-21, room=0.25)
def ail_senses():
    """A bell heard through a wall, going out of tune."""
    t = ts(0.75)
    f = 740 * (1 - 0.18 * t)
    x = tone(f) + 0.7 * tone(f * 1.06)
    return x * hit(0.75, 0.006, 5) * (1 + 0.5 * np.sin(2 * np.pi * 11 * t))


@cue(-20, room=0.4)
def ail_mind():
    """A low voice saying nothing."""
    r = Rng(95)
    p = line(0.95, [(0, 156), (0.35, 147), (0.95, 110)], 0.03)
    return voice(p, [(0, "ah"), (0.95, "oo")], r, 0.15) * hit(0.95, 0.018, 3.4)


@cue(-22, room=0.1)
def turn_ready():
    """Heard more than anything else in a fight, so it is two round notes and gone."""
    return tune(0.4, [(0, E5, 0.7), (0.065, A5, 0.85)], 13, 0.1)


@cue(-19, room=0.25)
def surge():
    """A free turn: the ready call, running."""
    r = Rng(96)
    out = tune(0.8, [(0, E5, 0.7), (0.05, A5, 0.8), (0.1, C5 * 2, 0.9), (0.15, E5 * 2, 1.0)], 8, 0.15)
    put(out, sweep(r.noise(0.3), np.geomspace(700, 4200, int(0.3 * RATE)), 0.4) * hit(0.3, 0.1, 9), 0, 0.8)
    return out


@cue(-19, room=0.12)
def knock():
    """Shoved back down the line: a blow and a skid."""
    r = Rng(97)
    out = np.zeros(int(0.55 * RATE))
    put(out, thump(140, 0.25, 20), 0, 1.5)
    skid = sweep(r.noise(0.42), np.geomspace(2200, 480, int(0.42 * RATE)), 0.4) * hit(0.42, 0.02, 8)
    put(out, skid, 0.05, 0.9)
    return out


@cue(-18, room=0.3)
def stagger():
    """Down and open: it wobbles instead of ringing."""
    t = ts(0.9)
    f = 420 * np.exp(-0.5 * t) * (1 + 0.09 * np.sin(2 * np.pi * 7.5 * t))
    return tone(f) * hit(0.9, 0.006, 4.5) + 0.5 * tone(f * 1.5) * hit(0.9, 0.006, 7) + 1.5 * thump(98, 0.9, 11)


@cue(-20, room=0.2)
def foe_down():
    """A body, then its dust."""
    r = Rng(98)
    out = np.zeros(int(0.8 * RATE))
    put(out, thump(100, 0.35, 14, 1.5), 0, 1.6)
    put(out, slap(r, 180, 900, 0.3, 24), 0, 0.7)
    put(out, sweep(r.noise(0.6), np.geomspace(2600, 700, int(0.6 * RATE)), 0.6) * hit(0.6, 0.06, 7), 0.07, 0.5)
    return out


@cue(-16, room=0.5)
def hero_down():
    """One of yours: the only falling tune in a fight."""
    out = np.zeros(int(1.5 * RATE))
    put(out, thump(84, 0.6, 8, 1.7), 0, 1.9)
    put(out, tune(1.4, [(0, E5 / 2, 0.9), (0.17, C5 / 2, 0.9), (0.36, A5 / 4, 1.2)], 4, 0.1), 0.02, 0.9)
    return out


@cue(-18, room=0.45)
def raised():
    """The same three notes, climbing back."""
    x = tune(1.4, [(0, A5 / 4, 0.8), (0.13, C5 / 2, 0.8), (0.26, E5 / 2, 0.9), (0.39, A5 / 2, 1.1), (0.52, E5, 0.9)], 4, 0.12)
    return x + 0.6 * pad(1.4, [A5 / 2, E5], 0.35, 3)


@cue(-26, room=0.1)
def low_health():
    """A heartbeat, twice."""
    out = np.zeros(int(0.85 * RATE))
    for at, g in ((0, 1), (0.16, 0.7), (0.52, 0.85)):
        put(out, thump(92, 0.22, 21, 1.5) + 0.6 * thump(230, 0.22, 34, 1.3), at, g)
    return out


@cue(-22, room=0.1)
def drink():
    """Cork and two swallows."""
    r = Rng(99)
    out = np.zeros(int(0.6 * RATE))
    put(out, tone(np.geomspace(300, 820, int(0.05 * RATE))) * hit(0.05, 0.004, 35), 0, 1.4)
    for at in (0.15, 0.31):
        put(out, tone(np.geomspace(210, 430, int(0.1 * RATE))) * hit(0.1, 0.02, 24), at, 1.0)
        put(out, band(r.noise(0.1), 300, 1300) * hit(0.1, 0.02, 32), at, 0.3)
    return out


@cue(-21, room=0.08)
def throw():
    r = Rng(100)
    out = np.zeros(int(0.5 * RATE))
    for k in range(3):
        put(out, sweep(r.noise(0.17), np.geomspace(800 + 250 * k, 2600 + 300 * k, int(0.17 * RATE)), 0.35) * hit(0.17, 0.03, 18), 0.085 * k, 0.8)
    return out


@cue(-20, room=0.25)
def wind_up():
    """A creature gathering itself. It climbs, so it says soon without saying what."""
    r = Rng(101)
    n = int(1.1 * RATE)
    x = band(tone(np.geomspace(85, 190, n), lambda p: np.tanh(2 * np.sin(p) + 0.9 * np.sin(2.02 * p))), 80, 1200)
    pulse = 0.55 + 0.45 * np.sin(np.cumsum(np.linspace(6, 19, n)) * 2 * np.pi / RATE)
    x = x * pulse * curve(1.1, (0, 0.35), (0.95, 1), (1.1, 0))
    return x + 0.35 * sweep(r.noise(1.1), np.geomspace(400, 2400, n), 0.4) * curve(1.1, (0, 0.1), (0.95, 1), (1.1, 0))


@cue(-19, room=0.35)
def focus():
    """A Psyker sets something turning: a hum that finds its pitch."""
    t = ts(0.9)
    f = 233 * (1 + 0.5 * np.exp(-t * 7))
    return (tone(f) + 0.6 * tone(f * 1.503) + 0.35 * tone(f * 2.99)) * hit(0.9, 0.02, 4) * (1 + 0.3 * np.sin(2 * np.pi * 8 * t))


@cue(-16, room=0.5)
def big_call():
    """The once-a-fight abilities, whoever owns them: a horn over a drum."""
    r = Rng(102)
    out = np.zeros(int(1.5 * RATE))
    n = int(1.2 * RATE)
    horn = 0
    for f, g in ((220, 1), (330, 0.8), (440, 0.7)):
        p = f * (1 - 0.06 * np.exp(-ts(1.2) * 20))
        horn = horn + g * tone(p, lambda a: np.tanh(1.6 * np.sin(a) + 0.4 * np.sin(2 * a)))
    put(out, band(horn, 120, 2200) * curve(1.2, (0, 0), (0.02, 0.8), (0.25, 1), (1.2, 0)), 0, 0.6)
    put(out, thump(80, 0.7, 7), 0, 1.8)
    put(out, slap(r, 200, 1500, 0.25, 30), 0, 0.5)
    return out


@cue(-17, room=0.4)
def victory():
    x = tune(2.1, [(0, G5 / 2, 0.8), (0.13, C5, 0.9), (0.26, E5, 0.9), (0.39, G5, 1.0), (0.65, E5, 0.8), (0.78, C5 * 2, 1.2), (0.78, G5, 0.7), (0.78, C5, 0.7)], 4, 0.2)
    out = x + 0.6 * np.concatenate([np.zeros(int(0.78 * RATE)), pad(1.32, [C5 / 2, G5 / 2, C5], 0.06, 2.6)])[: len(x)]
    put(out, thump(98, 0.5, 9), 0, 1.0)
    put(out, thump(98, 0.6, 8), 0.78, 1.4)
    return out


@cue(-18, room=0.4)
def level_up():
    """A run up a ladder, one rung more than you expect."""
    notes = [C5 / 2, D5 / 2, E5 / 2, G5 / 2, A5 / 2, C5, E5, G5]
    x = tune(1.4, [(0.055 * k, f, 0.6 + 0.06 * k) for k, f in enumerate(notes)] + [(0.5, C5 * 2, 1.2), (0.5, E5, 0.6)], 5, 0.2)
    return x + 0.4 * pad(1.4, [C5, G5], 0.5, 3)


@cue(-17, room=0.6)
def defeat():
    out = np.zeros(int(2.3 * RATE))
    for at, f, g in ((0, 220, 0.9), (0.42, 196, 0.9), (0.84, 174.6, 0.9), (1.26, 164.8, 1.1)):
        put(out, 1.4 * bar(f, 1.0, 3.6, 0.3) + 0.4 * bar(f * 1.189, 1.0, 4.5, 0.05), at, g)
        put(out, thump(90, 0.4, 10, 1.3), at, 0.6)
    return out


@cue(-18, room=0.45)
def unlock():
    """A key turning, then somewhere new."""
    out = np.zeros(int(1.6 * RATE))
    for at in (0, 0.07):
        put(out, strike(0.15, [(880, 1), (1420, 0.5)], 45), at, 0.5)
    put(out, tune(1.4, [(0, E5, 0.8), (0.12, A5, 0.9), (0.24, C5 * 2, 1), (0.36, E5 * 2, 1.0)], 4.5, 0.2), 0.17, 1)
    return out + 0.5 * np.concatenate([np.zeros(int(0.17 * RATE)), pad(1.43, [A5 / 2, E5], 0.3, 2.6)])[: len(out)]


@cue(-18, room=0.5)
def home():
    """Out alive: the floor lets go and the town is there."""
    r = Rng(103)
    n = int(1.9 * RATE)
    x = sweep(r.noise(1.9), curve(1.9, (0, 400), (0.7, 2600), (1.9, 900)), 0.4) * curve(1.9, (0, 0.1), (0.6, 0.7), (1.9, 0))
    x = 0.7 * x[:n] + pad(1.9, [C5 / 2, G5 / 2, E5], 0.03, 1.6)
    return x + 0.8 * tune(1.9, [(0.0, C5 / 2, 0.8), (0.55, G5, 0.9), (0.7, E5, 0.8), (0.85, C5, 1.0)], 4, 0.15)


@cue(-18, room=0.45)
def floor_clear():
    """The way on opens: a weight lifted and two sure notes."""
    out = np.zeros(int(1.3 * RATE))
    put(out, thump(76, 0.6, 8), 0, 1.5)
    put(out, tune(1.2, [(0, G5 / 2, 0.9), (0.14, C5, 1.1), (0.14, G5, 0.6)], 4.5), 0.03, 1)
    return out


@cue(-22, room=0.12)
def clock_low():
    """Wood on wood, tick and tock."""
    return tune(0.62, [(0, 620, 1.0), (0.31, 490, 0.9)], 24, 0.3)


@cue(-15, room=0.75)
def clock_toll():
    """A grandfather clock at the end of a stone hall: the hammer drawn back, then the bell."""
    r = Rng(105)
    out = np.zeros(int(4.4 * RATE))
    put(out, strike(0.12, [(410, 1), (980, 0.5)], 45), 0, 0.35)
    for f, g in ((98, 1.0), (98.9, 0.7)):
        bell = strike(4.2, [(f, 1.0), (f * 2.01, 0.9), (f * 2.41, 0.75), (f * 3.02, 0.5), (f * 4.1, 0.35), (f * 5.43, 0.2)], 0.75, 0.9)
        put(out, bell, 0.13, g)
    put(out, band(r.noise(0.3), 300, 2600) * hit(0.3, 0.001, 38), 0.13, 1.1)
    return out


@cue(-20, room=0.3)
def rumble():
    """The floor giving: a low roll that swells and lets go, with grit shaken loose."""
    r = Rng(106)
    env = curve(3.6, (0, 0), (0.7, 0.8), (1.5, 1), (2.3, 0.7), (3.6, 0))
    low = band(r.noise(3.6), 42, 150) * (1 + 3 * band(r.noise(3.6), 3, 9))
    return (2.2 * low + 0.5 * band(r.noise(3.6), 150, 420) + 0.25 * grit(r, 3.6, 45, 700, 4500)) * env


@cue(-21, room=0.3)
def joined():
    """Somebody knocks and comes in."""
    out = np.zeros(int(0.9 * RATE))
    for at in (0, 0.1):
        put(out, strike(0.14, [(230, 1), (370, 0.6), (640, 0.3)], 32), at, 1)
    put(out, tune(0.65, [(0, D5, 0.7), (0.07, A5, 0.8)], 8), 0.22, 0.8)
    return out


@cue(-21, room=0.15)
def fled():
    """Feet, fast, and gone."""
    r = Rng(104)
    out = np.zeros(int(0.75 * RATE))
    for k in range(7):
        put(out, 0.6 * thump(135, 0.1, 45, 1.3) + 1.2 * slap(r, 500, 2400, 0.1, 80), 0.082 * k, 1 - 0.11 * k)
    return out


@cue(-21, room=0.3)
def lullaby():
    """A music box, winding down over the beds."""
    notes = [(0, G5, 1), (0.34, E5, 0.8), (0.68, C5, 0.8), (1.02, E5, 0.8), (1.36, G5, 0.9), (1.96, A5, 1), (2.28, G5, 0.8), (2.62, E5, 0.8), (3.0, C5, 1)]
    out = tune(3.9, notes, 4.0, 0.3)
    for at, f in ((0, C5 / 2), (0.68, G5 / 4), (1.36, C5 / 2), (1.96, A5 / 4), (3.0, C5 / 2)):
        put(out, bar(f, min(3.9 - at, 1.1), 3.5, 0.1), at, 0.6)
    return out


@cue(-22, room=0.12)
def snore():
    """In through the nose, rattling; out through the lips, whistling."""
    r = Rng(161)
    out = np.zeros(int(1.9 * RATE))
    t = ts(0.95)
    flap = 0.25 + 0.75 * np.abs(np.sin(np.pi * np.cumsum(curve(0.95, (0, 21), (0.95, 30))) / RATE)) ** 3
    swell = np.sin(np.pi * np.clip(t / 0.95, 0, 1) ** 1.4)
    rattle = band(r.noise(0.95), 90, 420) + 0.5 * band(r.noise(0.95), 600, 1500)
    put(out, rattle * flap * swell, 0)
    t = ts(0.8)
    away = np.sin(np.pi * np.clip(t / 0.8, 0, 1) ** 0.6)
    put(out, 0.35 * band(r.noise(0.8), 500, 2200) * away, 1.05)
    put(out, 0.10 * tone(curve(0.8, (0, 980), (0.8, 620))) * away, 1.05)
    return out


def render(name):
    make, level, room = CUES[name]
    return finish(room_on(make(), Rng(1000 + len(name)), room), level)


def main():
    check = "--check" in sys.argv
    names = [a for a in sys.argv[1:] if a != "--check"] or list(CUES)
    os.makedirs(OUT, exist_ok=True)
    total = 0
    for name in names:
        x = render(name)
        size = 0
        if not check:
            data = vorbis.encode(x, RATE)
            with open(os.path.join(OUT, f"{name}.ogg"), "wb") as f:
                f.write(data)
            size = len(data)
            total += size
        rms = 20 * np.log10(np.sqrt((x**2).mean()))
        print(f"{name:14} {len(x) / RATE:5.2f}s  peak {np.abs(x).max():.2f}  rms {rms:6.1f} dB  {size / 1024:5.1f} KB")
    print(f"{len(names)} cues, {total // 1024} KB")


if __name__ == "__main__":
    main()

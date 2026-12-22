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

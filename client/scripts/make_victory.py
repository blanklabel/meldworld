#!/usr/bin/env python3
"""Compose and perform the victory themes from arithmetic, like `make_sfx.py`: no recordings.

A fanfare that every win plays to its last note (`Track::opening` in `music.rs`), then a march that
leads back to its start. In C major, because the loot and level-up cues sound on top of it.

Regenerate:  python3 client/scripts/make_victory.py [out dir]
Writes assets/music/victory.ogg and victory_boss.ogg, or uncompressed copies in the directory.
"""
import os
import sys
import wave

import numpy as np

import vorbis
from make_sfx import OUT as SFX, RATE, Rng, band, bar, strike, thump, ts, voice

STEPS = {"C": 0, "D": 2, "E": 4, "F": 5, "G": 7, "A": 9, "B": 11}
CHORDS = {"": (0, 4, 7), "m": (0, 3, 7), "7": (0, 4, 7, 10)}


def midi(name):
    n = STEPS[name[0]] + name.count("#") - name.count("b")
    return 12 * (int(name[-1]) + 1) + n


def hertz(m):
    return 440.0 * 2 ** ((m - 69) / 12)


def chord(name):
    """(root pitch class, intervals)"""
    cut = 2 if name[1:2] in ("#", "b") else 1
    root = STEPS[name[0]] + (name[1:2] == "#") - (name[1:2] == "b")
    return root % 12, CHORDS[name[cut:]]


def notes(text):
    """'G4:.5 r:1 C5:2' to (beat, midi, beats), and how long the line is."""
    at, out = 0.0, []
    for word in text.replace("|", " ").split():
        name, beats = word.split(":")
        beats = float(beats)
        if name != "r":
            out.append((at, midi(name), beats))
        at += beats
    return out, at


def voicing(name, low, count):
    """The chord's notes stacked upward from `low`."""
    root, shape = chord(name)
    pcs = {(root + i) % 12 for i in shape}
    return [m for m in range(low, low + 40) if m % 12 in pcs][:count]


def under(name, top, count):
    """Harmony notes directly below a melody note."""
    root, shape = chord(name)
    pcs = {(root + i) % 12 for i in shape}
    return [m for m in range(top - 3, top - 24, -1) if m % 12 in pcs][:count]


def held(secs, attack, release, sag=0.82):
    t = ts(secs + release)
    up = np.minimum(t / attack, 1) ** 0.7
    body = sag + (1 - sag) * np.exp(-np.maximum(t - attack, 0) * 9)
    return up * body * np.clip((secs + release - t) / release, 0, 1) ** 1.5


def brass(r, m, secs, vel=0.8, players=3, warm=False):
    """Louder is brighter, which is most of what makes brass sound like brass."""
    f0, env = hertz(m), held(secs, 0.045 if warm else 0.028, 0.09)
    t, out = np.arange(len(env)) / RATE, 0.0
    bright = np.clip(vel * env, 0, 1)
    centre, slope = (620, 0.62) if warm else (1450, 0.40)
    for _ in range(players):
        late = r.uniform(0, 0.012)
        vib = 0.0045 * np.clip((t - 0.22) / 0.25, 0, 1) * np.sin(2 * np.pi * r.uniform(5.0, 5.8) * t + r.uniform(0, 6))
        pitch = f0 * (1 + r.normal(0, 0.0022) + vib - 0.022 * np.exp(-(t + late) * 42))
        phase = 2 * np.pi * np.cumsum(pitch) / RATE + r.uniform(0, 6)
        for k in range(1, min(22, int(12500 / f0)) + 1):
            shape = 1 + 1.5 * np.exp(-((np.log(k * f0 / centre) / 0.65) ** 2))
            out = out + np.sin(phase * k) * shape / k**0.55 * np.exp(-(k - 1) * slope * (1.32 - bright))
    return out * env * vel / players * 0.33


def strings(r, m, secs, vel=0.6, attack=0.07):
    f0, env = hertz(m), held(secs, attack, 0.16, 0.95)
    t, out = np.arange(len(env)) / RATE, 0.0
    for _ in range(5):
        vib = 0.004 * np.sin(2 * np.pi * r.uniform(4.8, 6.2) * t + r.uniform(0, 6))
        phase = 2 * np.pi * np.cumsum(f0 * (1 + r.normal(0, 0.0035) + vib)) / RATE + r.uniform(0, 6)
        for k in range(1, min(14, int(9000 / f0)) + 1):
            out = out + np.sin(phase * k) / k / (1 + (k * f0 / 3400) ** 2)
    return out * env * vel * 0.12


def choir(r, m, secs, vel=0.6):
    env = held(secs, 0.11, 0.25, 0.95)
    t, out = np.arange(len(env)) / RATE, 0.0
    for _ in range(3):
        pitch = hertz(m) * (1 + r.normal(0, 0.004) + 0.006 * np.sin(2 * np.pi * r.uniform(4.9, 5.7) * t + r.uniform(0, 6)))
        out = out + voice(pitch, [(0, "oo"), (0.12, "ah"), (9, "ah")], r, 0.01, 1.3)
    return out * env * vel * 0.10


def bass(r, m, secs, vel=0.8, growl=0.5):
    f0, n = hertz(m), int((secs + 0.05) * RATE)
    t = np.arange(n) / RATE
    out = sum(np.sin(2 * np.pi * f0 * k * t) / k * np.exp(-t * (1.6 + 2.6 * k * (1 - growl))) for k in range(1, 11))
    out = np.tanh(out * (1 + growl)) * np.minimum(t / 0.004, 1) * np.clip((secs + 0.05 - t) / 0.05, 0, 1)
    return out * vel * 0.5


def timpani(r, m, vel=1.0, secs=1.5):
    f = hertz(m)
    drum = strike(secs, [(f, 1), (f * 1.5, 0.6), (f * 1.99, 0.4), (f * 2.44, 0.22)], 2.6, 1.2)
    head = band(r.noise(secs), 90, 900) * np.exp(-ts(secs) * 42)
    return (drum * np.minimum(ts(secs) / 0.003, 1) + 0.8 * head) * vel * 0.55


def snare(r, vel=1.0, secs=0.22):
    t = ts(secs)
    wires = band(r.noise(secs), 1400, 9500) * np.exp(-t * 21)
    return (0.75 * wires + 0.55 * thump(190, secs, 26, 1.5)) * vel * 0.55


def kick(vel=1.0):
    return thump(52, 0.32, 13, 3.4) * vel * 0.95


def crash(r, vel=1.0, secs=2.6):
    t = ts(secs)
    metal = sum(np.sin(2 * np.pi * f * t + f) for f in r.uniform(2600, 9800, 26)) / 26
    return (band(r.noise(secs), 3200, 14500) * 0.8 + metal) * np.exp(-t * 2.1) * np.minimum(t / 0.002, 1) * vel * 0.42


def bell(m, secs, vel=0.6):
    return bar(hertz(m), min(secs + 0.9, 1.8), 3.4, 0.2) * vel * 0.3


class Mix:
    """A stereo desk. Whatever rings past the end wraps to the start, so the file loops clean."""

    def __init__(self, bpm, beats, seed):
        self.beat, self.beats = 60 / bpm, beats
        self.n = int(round(beats * self.beat * RATE))
        self.dry, self.wet = np.zeros((2, self.n)), np.zeros((2, self.n))
        self.r = Rng(seed)

    def put(self, x, beat, pan=0.0, gain=1.0, room=0.3):
        i = (int(beat * self.beat * RATE) + np.arange(len(x))) % self.n
        for side, g in enumerate((np.cos((pan + 1) * np.pi / 4), np.sin((pan + 1) * np.pi / 4))):
            np.add.at(self.dry[side], i, x * g * gain)
            np.add.at(self.wet[side], i, x * g * gain * room)

    def line(self, text, play, at=0.0, pan=0.0, gain=1.0, room=0.3, short=0.94, up=0):
        for beat, m, beats in notes(text)[0]:
            self.put(play(m + up, beats * self.beat * short), at + beat, pan, gain, room)

    def master(self, secs=1.7, level=-14.3):
        out = []
        for side in (0, 1):
            tail = band(self.r.standard_normal(int(secs * RATE)), 160, 5200) * np.exp(-ts(secs) * 6.9 / secs)
            tail[: int(0.018 * RATE)] = 0
            tail = np.resize(np.pad(tail, (0, max(0, self.n - len(tail)))), self.n)
            tail /= np.sqrt((tail**2).sum())
            out.append(self.dry[side] + 1.5 * np.fft.irfft(np.fft.rfft(self.wet[side]) * np.fft.rfft(tail), self.n))
        x = np.array([band(s, 34, 15000) for s in out])
        x *= 10 ** (level / 20) / np.sqrt((x**2).mean())
        over = np.maximum(np.abs(x) - 0.6, 0)
        x = np.sign(x) * (np.minimum(np.abs(x), 0.6) + 0.38 * np.tanh(over / 0.38))
        return x


def harmony(mix, bars, size):
    """'C | F G' to (beat, beats, chord): a bar is split evenly between its chords."""
    out = []
    for n, cell in enumerate(bars.split("|")):
        names = cell.split()
        for k, name in enumerate(names):
            out.append((n * size + k * size / len(names), size / len(names), name))
    return out


def chord_at(plan, beat):
    return [c for at, _, c in plan if at <= beat + 1e-6][-1]


def war_drum(r, vel=1.0, secs=0.9):
    skin = band(r.noise(secs), 60, 420) * np.exp(-ts(secs) * 24)
    return (thump(46, secs, 5.5, 2.4) + 0.9 * skin) * vel * 0.9


def gong(r, vel=1.0, secs=5.0):
    t = ts(secs)
    low = sum(np.sin(2 * np.pi * f * t + f) * np.exp(-t * (0.7 + f / 900)) for f in (82, 123, 171, 233, 311, 402))
    wash = band(r.noise(secs), 500, 6000) * np.minimum(t / 0.5, 1) * np.exp(-t * 1.6)
    return (0.16 * low + 0.35 * wash) * np.minimum(t / 0.01, 1) * vel


def tower_bell(m, vel=0.7, secs=3.0):
    f = hertz(m)
    return strike(secs, [(f, 1), (f * 2, 0.6), (f * 2.4, 0.4), (f * 3, 0.3), (f * 4.2, 0.18), (f * 5.4, 0.1)], 1.5, 0.9) * vel * 0.16


def crown(boss=False):
    """Heroic march: full brass, timpani, snare. The hook climbs 5-1-2-5 and opens out. For a
    boss it climbs a second time, past where it stopped, with a choir, bells and war drums."""
    hook = "G4:.5 C5:.5 D5:.5 G5:2 F5:.25 E5:.25 | D5:.75 F5:.25 Bb5:2 A5:.5 G5:.5 | A5:1 F5:.5 A5:.5 B5:1 G5:.5 B5:.5 | C6:3 r:1"
    opening = "C | Bb | F G | C |"
    if boss:
        hook = hook.replace("r:1", "G5:.5 B5:.5") + " | C5:.5 Eb5:.5 Ab5:2 G5:.25 Ab5:.25 Bb5:.5 | D5:.5 F5:.5 Bb5:2 Bb5:.5 D6:.5 | E6:6 r:2"
        opening += "Ab | Bb | C | C |"
    song = """G4:.5 C5:.5 D5:.5 G5:1.5 E5:.5 D5:.5 | C5:1.5 E5:.5 A5:1 G5:1 | F5:.5 E5:.5 F5:.5 A5:1.5 G5:.5 F5:.5 | D5:3 r:1 |
              G4:.5 C5:.5 D5:.5 G5:1.5 E5:.5 D5:.5 | F5:1.5 D5:.5 Bb5:1 A5:1 | A5:1 G5:.5 F5:.5 G5:1 D5:1 | E5:3 r:1"""
    lift = """C5:2 F5:1 A5:1 | B5:1.5 A5:.5 G5:2 | G5:1 E5:1 B4:1 E5:1 | A5:3 G5:1 |
              F5:1.5 G5:.5 A5:1 C6:1 | D6:1.5 C6:.5 A5:1 F#5:1 | G5:2 A5:.5 B5:.5 C6:.5 D6:.5 | D6:2 r:2"""
    go = 32 if boss else 16
    mix = Mix(138, go + 64, 11)
    r = mix.r
    plan = harmony(mix, opening + "C | Am | F | G | C | Bb | F G | C |" + "F | G | Em | Am | F | D7 | G | G", 4)
    trumpets = lambda m, s: brass(r, m, s, 0.92)
    horns = lambda m, s: brass(r, m, s, 0.72, 3, True)
    mix.line(hook, trumpets, 0, 0.12, 0.95)
    mix.line(song, trumpets, go, 0.12, 0.8)
    mix.line(lift, horns, go + 32, -0.25, 1.15, up=-12)
    mix.line(lift, lambda m, s: strings(r, m, s, 0.9), go + 32, 0.2, 1.0, 0.4)
    for text, at in ((hook, 0), (song, go)):
        for beat, m, beats in notes(text)[0]:
            for k, low in enumerate(under(chord_at(plan, at + beat), m, 2)):
                mix.put(horns(low, beats * mix.beat * 0.92), at + beat, (-0.35, 0.4)[k], 0.5)
    for at, beats, name in plan:
        root = 36 + chord(name)[0]
        for k, m in enumerate(voicing(name, 55, 4)):
            mix.put(strings(r, m, beats * mix.beat, 0.6), at, (-0.6, 0.5, -0.3, 0.6)[k], 0.75, 0.45)
        mix.put(brass(r, root + (12 if root < 41 else 0), beats * mix.beat * 0.6, 0.7, 2, True), at, -0.1, 0.75, 0.2)
        if at >= go:
            for b in np.arange(0, beats, 1.0):
                mix.put(bass(r, root + (7 if b % 2 else 0), mix.beat * 0.8, 0.8, 0.25), at + b, 0, 0.6, 0.1)
                for m in voicing(name, 60, 3):
                    mix.put(strings(r, m, mix.beat * 0.22, 0.8, 0.012), at + b + 0.5, 0.45, 0.6)
    landing = go - 4 - 4 * boss
    for at, vel in ((0, 1), (1.5, 1), (4, 0.9), (5, 0.8), (8, 0.8), (10, 0.9), (landing, 1.2), (go, 1), (go + 16, 1), (go + 32, 1), (go + 48, 1)):
        mix.put(timpani(r, 36 + chord(chord_at(plan, at))[0], vel), at, -0.2, 0.9, 0.35)
    for at, vel in ((1.5, 0.9), (landing, 1.1), (go, 0.7), (go + 32, 0.9), (go + 48, 0.6)):
        mix.put(crash(r, vel), at, 0.3, 0.7)
    march = ((0, 0.9), (1, 0.45), (1.5, 0.35), (1.75, 0.35), (2, 0.8), (3, 0.5), (3.25, 0.3), (3.5, 0.45), (3.75, 0.35))
    for start in range(0, go + 64, 4):
        if start in (go - 4, go + 60) or (boss and start < go):
            continue
        for b, v in march:
            mix.put(snare(r, v), start + b, 0.15, 0.4 if start < go + 32 else 0.32)
        if start >= go:
            mix.put(kick(0.8), start, 0, 0.7, 0.05)
            mix.put(kick(0.7), start + 2, 0, 0.7, 0.05)
    for start in (go - 2, go + 62):
        for k in range(16):
            mix.put(snare(r, 0.2 + 0.05 * k), start + k / 8, 0.15, 0.55)
            if k % 2 == 0:
                mix.put(timpani(r, 43, 0.25 + 0.05 * k, 0.8), start + k / 8, -0.2, 0.7)
    for beat, m, beats in notes(song)[0]:
        mix.put(bell(m + 12, beats * mix.beat, 0.5), go + beat, 0.5, 0.55, 0.5)
    if boss:
        coronation(mix, plan, hook, lift, go)
    return mix.master(2.4 if boss else 1.7)


def coronation(mix, plan, hook, lift, go):
    r = mix.r
    sing = lambda m, s: choir(r, m, s, 0.9)
    mix.line(hook, sing, 0, -0.15, 0.8, 0.55)
    mix.line(hook, sing, 0, 0.3, 0.5, 0.55, up=-12)
    mix.line(lift, sing, go + 32, -0.1, 0.8, 0.55)
    for at, beats, name in plan:
        for k, m in enumerate(voicing(name, 52, 4)):
            mix.put(choir(r, m, beats * mix.beat, 0.6), at, (-0.7, 0.6, -0.4, 0.5)[k], 0.6 if at < go else 0.35, 0.6)
        mix.put(brass(r, 36 + chord(name)[0], beats * mix.beat * 0.8, 0.85, 2, True), at, 0.1, 0.6, 0.25)
    for start in range(0, go + 64, 4):
        hits = ((0, 1), (1.5, 0.6), (2.5, 0.75), (3, 0.5), (3.5, 0.6)) if start < go - 8 else ((0, 1),) if start < go else ((0, 0.8), (2, 0.55))
        for b, v in hits:
            mix.put(war_drum(r, v), start + b, (0.25, -0.25)[b % 1 == 0], 0.85, 0.35)
    for at, m in ((0, 60), (4, 58), (8, 60), (12, 60), (16, 56), (20, 58), (24, 60), (26, 67), (28, 64), (go, 60), (go + 32, 60), (go + 48, 60)):
        mix.put(tower_bell(m + 12), at, 0.4, 1.0, 0.6)
    for k, start in enumerate(np.arange(16, 24, 0.5)):
        up = voicing(chord_at(plan, start), 60 + k // 2, 3)
        mix.put(strings(r, up[k % 3], mix.beat * 0.4, 1.0, 0.012), start, -0.4, 0.9)
    for at, vel in ((16, 0.8), (20, 0.8)):
        mix.put(crash(r, vel), at, -0.3, 0.6)
    mix.put(gong(r, 0.9), go - 8, 0, 0.9, 0.4)


def write(path, x):
    with wave.open(path, "wb") as w:
        w.setnchannels(2)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes((np.clip(x.T, -1, 1) * 32767).astype("<i2").tobytes())


def main():
    if sys.argv[1:]:
        os.makedirs(sys.argv[1], exist_ok=True)
    for name, boss in (("victory", False), ("victory_boss", True)):
        x = crown(boss)
        if sys.argv[1:]:
            write(os.path.join(sys.argv[1], f"{name}.wav"), x)
            continue
        data = vorbis.encode(x, RATE, block=2048, quality=0.8, loop=True)
        with open(os.path.join(os.path.dirname(SFX), f"music/{name}.ogg"), "wb") as f:
            f.write(data)
        print(f"{name}: {x.shape[1] / RATE:.1f}s, {len(data) // 1024} KB")


if __name__ == "__main__":
    main()

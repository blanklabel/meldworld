#!/usr/bin/env python3
"""Measure the sound cues, since a script cannot listen to them.

Reads the shipped files (through macOS `afconvert`; elsewhere it renders them afresh) and how
loud `src/sfx.rs` plays each one, then checks:

  start     interface cues and blows are at strength within 20 ms
  body      a blow carries weight at 80-250 Hz
  bright    nothing keeps a large share of its energy above 5 kHz
  apart     cues that must not be mistaken for one another do not measure alike
  sum       the busiest moments, over the music, never clip

Run:  python3 client/scripts/check_sfx.py [-v]      exits 1 if anything fails
"""
import os
import re
import shutil
import subprocess
import sys
import tempfile
import wave

import numpy as np

import make_sfx
from make_sfx import RATE

HERE = os.path.dirname(os.path.abspath(__file__))
CLIENT = os.path.join(os.path.dirname(HERE), "crates/meld-client")
LEAD = 192 / RATE

BLOWS = [n for n in make_sfx.CUES if n.startswith("hit_")]
PROMPT = BLOWS + ["crit", "weak", "resist", "guard", "counter", "turn_ready", "knock", "anvil", "anvil_miss",
                  "ui_move", "ui_press", "ui_refuse", "ui_open", "ui_close", "buy", "coins", "pickup"]
APART = [("heal", b) for b in BLOWS] + [
    ("crit", "hit_blunt"), ("crit", "hit_slash"), ("crit", "hit_pierce"), ("weak", "resist"),
    ("hero_down", "raised"), ("hero_down", "foe_down"), ("victory", "defeat"), ("ambush", "surprise"),
    ("ui_press", "ui_refuse"), ("ui_open", "ui_close"), ("anvil", "anvil_miss"), ("turn_ready", "weak"),
    ("turn_ready", "boon"), ("turn_ready", "pickup"), ("heal", "barrier"), ("cure", "ail_venom"),
    ("miss", "hit_wind"), ("guard", "resist"), ("notice", "wind_up"), ("low_health", "hit_blunt"),
    ("clock_low", "step_stone"), ("loot_common", "loot_legendary"),
    ("hit_blunt", "hit_slash"), ("hit_slash", "hit_pierce"), ("hit_fire", "hit_ice"), ("hit_fire", "hit_lightning"),
    ("hit_holy", "hit_dark"), ("ail_venom", "ail_bind"), ("ail_senses", "ail_mind"),
]
# Two of the boss cues are nothing but air: a flame going out and a breath held.
AIRY = {"fire_out", "hush"}
TOGETHER = 0.15
# (seconds, cue) of what one busy instant can really ask for, before the voice limit.
BUSY = {
    "an all-enemy critical on a weakness": [(0, "hit_fire"), (0, "hit_heavy"), (0, "crit"), (0, "weak"), (0, "foe_down"), (0.03, "turn_ready")],
    "a boss's blow that drops a hero": [(0, "breath_blast"), (0, "hit_fire"), (0, "hit_heavy"), (0, "hero_down"), (0.02, "low_health"), (0.05, "turn_ready")],
    "a capstone landing": [(0, "big_call"), (0.0, "hit_holy"), (0, "hit_heavy"), (0, "crit"), (0, "stagger")],
    "the last blow, the tally and a level": [(0, "hit_earth"), (0, "hit_heavy"), (0, "foe_down"), (0, "victory"), (1.75, "loot_legendary"), (1.85, "level_up")],
    "a trap under a chase": [(0, "trap"), (0, "low_health"), (0, "notice"), (0.02, "step_stone"), (0.05, "ambush")],
    "a menu mashed": [(0, "ui_press"), (0, "ui_open"), (0.02, "ui_move"), (0.03, "ui_refuse"), (0.05, "buy"), (0.06, "coins")],
}


def in_game():
    """How loud the game plays each file, read from `src/sfx.rs` so the two cannot drift."""
    src = open(os.path.join(CLIENT, "src/sfx.rs")).read()
    files = dict(re.findall(r"^\s*(\w+) = \"(\w+)\",", src, re.M))
    base = float(re.search(r"const VOLUME: f32 = ([\d.]+)", src).group(1))
    gains = {f: base for f in files.values()}
    for names, gain in re.findall(r"^\s*([\w| \n]+?) => (?:ui|fx)\(([\d.]+)", src, re.M):
        for n in re.findall(r"\w+", names):
            gains[files[n]] = base * float(gain)
    return gains


def decoded(path):
    with tempfile.TemporaryDirectory() as d:
        out = os.path.join(d, "x.wav")
        subprocess.run(["afconvert", "-f", "WAVE", "-d", f"LEI16@{RATE}", "-c", "1", path, out], check=True)
        with wave.open(out) as w:
            return np.frombuffer(w.readframes(w.getnframes()), "<i2") / 32768


def load(name):
    path = os.path.join(make_sfx.OUT, f"{name}.ogg")
    return decoded(path) if shutil.which("afconvert") and os.path.exists(path) else make_sfx.render(name)


def spectrum(x):
    return np.fft.rfftfreq(len(x), 1 / RATE), np.abs(np.fft.rfft(x)) ** 2


def heard(x):
    """A-weighted, roughly what an ear makes of it."""
    f = np.fft.rfftfreq(len(x), 1 / RATE) + 1e-3
    a = 12194**2 * f**4 / ((f**2 + 20.6**2) * np.sqrt((f**2 + 107.7**2) * (f**2 + 737.9**2)) * (f**2 + 12194**2))
    return np.fft.irfft(np.fft.rfft(x) * a * 1.259, len(x))


def loudness(x, secs=0.125):
    w = int(secs * RATE)
    return 10 * np.log10(np.convolve(heard(x) ** 2, np.ones(w) / w).max() + 1e-12)


def start(x):
    """Milliseconds from the game asking until the cue is within 6 dB of its early peak."""
    env = np.convolve(np.abs(x), np.ones(64) / 64, "same")
    return 1000 * np.argmax(env > 0.5 * env[: int(0.12 * RATE)].max()) / RATE


def share(x, lo, hi):
    f, p = spectrum(x)
    return p[(f >= lo) & (f < hi)].sum() / p.sum()


def print_of(x):
    """A small picture of a sound: loudness by third-octave-ish band over 12 moments."""
    x = np.concatenate([x, np.zeros(RATE)])[: int(0.9 * RATE)]
    edges = np.geomspace(60, 9000, 17)
    cols = []
    for part in np.array_split(x, 12):
        f, p = spectrum(part * np.hanning(len(part)))
        cols.append([p[(f >= a) & (f < b)].sum() for a, b in zip(edges, edges[1:])])
    m = np.array(cols)
    return np.maximum(10 * np.log10(m / m.max() + 1e-9), -45)


def apart(a, b):
    return np.sqrt(((print_of(a) - print_of(b)) ** 2).mean())


def mix(events, sounds, gains, secs=None):
    end = secs or max(at + len(sounds[c]) / RATE for at, c in events)
    out = np.zeros(int(end * RATE) + 1)
    for at, c in events:
        # `crowd` in `src/sfx.rs`: what starts together shares the room.
        crowd = sum(at - TOGETHER < other <= at for other, _ in events)
        make_sfx.put(out, sounds[c] * gains[c] * crowd ** -0.46, at)
    return out


def moments():
    src = open(os.path.join(CLIENT, "src/sfx.rs")).read()
    files = dict(re.findall(r"^\s*(\w+) = \"(\w+)\",", src, re.M))
    return {files[n] for n in re.findall(r"^\s*(\w+) => fx\([\d.]+, Moment", src, re.M)}


def duck(events, sounds, big, n):
    """The music's level under `events`, eased the way `music::follow_volumes` eases it."""
    want = np.full(n, 0.5)
    for at, c in events:
        if c in big:
            a = int(at * RATE)
            want[a : a + len(sounds[c])] = 0.5 * 0.45
    out, level, frame = np.empty(n), 0.5, RATE // 60
    for i in range(0, n, frame):
        level += (want[i] - level) * (1 - np.exp(-(12.0 if want[i] < level else 1.8) / 60))
        out[i : i + frame] = level
    return out


def over_music(events, sounds, gains, big, track):
    """Highest peak of `events` over a track, started at 200 places in it."""
    x = mix(events, sounds, gains)
    under = duck(events, sounds, big, len(x))
    return max(np.abs(x + under * track[at : at + len(x)]).max() for at in np.linspace(0, len(track) - len(x) - 1, 200).astype(int))


def main():
    gains = in_game()
    sounds = {n: load(n) for n in make_sfx.CUES}
    bad = []
    if "-v" in sys.argv:
        print(f"{'cue':15} {'secs':>5} {'peak':>5} {'start':>6} {'played':>7} {'80-250':>7} {'>5k':>5}")
        for n, x in sounds.items():
            print(f"{n:15} {len(x) / RATE:5.2f} {np.abs(x).max():5.2f} {start(x):4.0f}ms {loudness(x * gains[n]):6.1f}  {share(x, 80, 250):6.0%} {share(x, 5000, 16000):5.0%}")
    for n, x in sounds.items():
        if np.abs(x).max() > 0.97:
            bad.append(f"{n} peaks at {np.abs(x).max():.2f}")
        if share(x, 5000, 16000) > 0.12 and n not in AIRY:
            bad.append(f"{n} keeps {share(x, 5000, 16000):.0%} of its energy above 5 kHz")
    for n in PROMPT:
        if start(sounds[n]) > 20:
            bad.append(f"{n} takes {start(sounds[n]):.0f} ms to start")
    for n in BLOWS:
        if share(sounds[n], 80, 250) < 0.2:
            bad.append(f"{n} has {share(sounds[n], 80, 250):.0%} of its energy at 80-250 Hz")
    pairs = sorted((apart(sounds[a], sounds[b]), a, b) for a, b in APART)
    print("closest pairs that must stay apart: " + ", ".join(f"{a}/{b} {d:.1f} dB" for d, a, b in pairs[:4]))
    bad += [f"{a} and {b} measure {d:.1f} dB apart" for d, a, b in pairs if d < 7]
    if shutil.which("afconvert"):
        big = moments()
        tracks = [decoded(os.path.join(CLIENT, f"assets/music/{t}.ogg")) for t in ("battle", "overworld", "town")]
        for what, events in BUSY.items():
            top = max(over_music(events, sounds, gains, big, t) for t in tracks)
            print(f"{what}: peak {top:.2f} over the loudest track")
            if top > 1.0:
                bad.append(f"{what} clips at {top:.2f}")
    for b in bad:
        print("FAIL", b)
    print(f"{len(sounds)} cues, {len(bad)} failures")
    sys.exit(bool(bad))


if __name__ == "__main__":
    main()

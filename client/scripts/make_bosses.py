#!/usr/bin/env python3
"""Compose and perform a looping fight theme for each named boss, with `make_dungeons.py`'s instruments.

The victory theme climbs 5-1-2-5. Every boss has that tune with its third note crushed flat, so
beating one puts it right.

Regenerate:  python3 client/scripts/make_bosses.py [boss ...] [--wav DIR]
Writes assets/music/boss_<key>.ogg.
"""
import numpy as np

from make_dungeons import (Desk, anvil, fiddle, glide, gust, heart, main, pad, pipe, pluck, reed, shake, skin,
                           tick, wood)
from make_sfx import RATE, band, bubble, plate, thump, ts, water_drop
from make_victory import (bass, brass, chord, chord_at, choir, crash, gong, harmony, kick, notes, snare,
                          strings, timpani, tower_bell, under, voicing)


class Arena(Desk):
    def brasses(self, text, plan, at=0.0, vel=0.9, up=0, warm=False):
        """A tune in brass with two more under it in harmony."""
        for beat, m, beats in notes(text)[0]:
            secs = beats * self.beat * 0.92
            self.put(brass(self.r, m + up, secs, vel, 3, warm), at + beat, 0.1)
            for k, low in enumerate(under(chord_at(plan, at + beat), m + up, 2)):
                self.put(brass(self.r, low, secs, vel * 0.8, 2, True), at + beat, (-0.4, 0.45)[k], 0.5)

    def chug(self, plan, pattern, step, low=48, count=3, start=0.0, end=None, vel=0.8):
        """Short bows on the whole chord: 'X' leans on it, 'x' does not."""
        end = self.beats if end is None else end
        for k in range(int(round((end - start) / step))):
            hit = pattern[k % len(pattern)]
            if hit == ".":
                continue
            at = start + k * step
            for i, m in enumerate(voicing(chord_at(plan, at), low, count)):
                self.put(strings(self.r, m, step * self.beat * 0.6, vel, 0.010), at, (-0.5, 0.0, 0.5, 0.2)[i], 1.0 if hit == "X" else 0.55)

    def roll(self, at, beats, play, step=0.25):
        n = int(beats / step)
        for k in range(n):
            self.put(play(0.25 + 0.75 * k / n), at + k * step)

    def stop(self, at, beats):
        """Everything already played is cut dead, and only the room is left."""
        a, b, soft = int(at * self.beat * RATE), int((at + beats) * self.beat * RATE), int(0.006 * RATE)
        gate = np.zeros(b - a)
        gate[:soft], gate[-soft:] = np.linspace(1, 0, soft), np.linspace(0, 1, soft)
        for side, *_ in self.parts.values():
            side[:, a:b] *= gate


def war_drum(r, vel=1.0, secs=0.9):
    """Tuned above the fanfare's, whose drums play alone; under a whole fight those are only rumble."""
    head = band(r.noise(secs), 130, 2600) * np.exp(-ts(secs) * 38)
    return (thump(74, secs, 8.5, 2.2) + 0.35 * thump(148, secs, 14, 1.6) + 1.1 * head) * vel * 0.9


def clap(r, vel=1.0):
    t = ts(0.12)
    return band(r.noise(0.12), 900, 5200) * (np.exp(-t * 60) + 0.6 * np.exp(-np.maximum(t - 0.011, 0) * 55) * (t > 0.011)) * vel


def briarlord():
    """G minor: a court dance for a harpsichord made of thorns, and the fiddles it drags along."""
    mix = Arena(132, 128, 41)
    r = mix.r
    plan = harmony(mix, "Gm|Gm|Cm|F|Bb|Eb|Cm|D7|Gm|F|Eb|D|Gm|Cm|D7|Gm|Bb|F|Gm|Dm|Eb|Bb|Cm|D7|Gm|Cm|F|Bb|Eb|Adim|D7|Gm", 4)
    lead = """D5:.5 G5:.5 Ab5:.5 D6:1 C6:.25 Bb5:.25 A5:.5 F#5:.5 | G5:.5 A5:.25 Bb5:.25 G5:.5 D5:.5 Bb4:1 r:1 |
              C5:.5 Eb5:.5 G5:.5 C6:1 Bb5:.25 Ab5:.25 G5:.5 Eb5:.5 | A5:.5 C6:.25 A5:.25 F5:.5 C5:.5 A4:1 r:1 |
              D5:.5 F5:.5 Bb5:.5 D6:1 C6:.25 Bb5:.25 A5:.5 F5:.5 | G5:.5 Bb5:.5 Eb6:1 D6:.5 C6:.5 Bb5:.5 G5:.5 |
              Eb5:.5 G5:.5 C6:.5 Eb6:.5 D6:.5 C6:.5 Bb5:.5 A5:.5 | F#5:1 A5:1 D6:1.5 r:.5 |
              D6:.5 Bb5:.5 G5:.5 D5:.5 D6:.5 Bb5:.5 G5:1 | C6:.5 A5:.5 F5:.5 C5:.5 C6:.5 A5:.5 F5:1 |
              Bb5:.5 G5:.5 Eb5:.5 Bb4:.5 Bb5:.5 G5:.5 Eb5:1 | A5:1 F#5:.5 D5:.5 A5:.5 Bb5:.5 C6:1 |
              Bb5:.5 D6:.5 G6:1 F6:.5 Eb6:.5 D6:1 | Eb6:.5 C6:.5 G5:1 Ab5:.5 G5:.5 Eb5:1 |
              D5:.5 F#5:.5 A5:.5 C6:.5 Bb5:.5 A5:.5 G5:.5 F#5:.5 | G5:3 r:1"""
    court = """D5:1.5 Eb5:.5 F5:2 | C5:1.5 D5:.5 A4:2 | Bb4:1.5 C5:.5 D5:1 G5:1 | F5:1.5 E5:.5 D5:2 |
               Eb5:1.5 F5:.5 G5:1 Bb5:1 | F5:1.5 Eb5:.5 D5:2 | C5:1 Eb5:1 G5:1 C5:1 | A4:1 C5:1 F#5:1.5 r:.5"""
    chase = """Bb5:.5 A5:.25 G5:.25 D6:1 Bb5:.5 A5:.25 G5:.25 D5:1 | Eb6:.5 D6:.25 C6:.25 G5:1 Eb6:.5 D6:.25 C6:.25 G5:1 |
               A5:.5 G5:.25 F5:.25 C6:1 A5:.5 G5:.25 F5:.25 C5:1 | D6:.5 C6:.25 Bb5:.25 F5:1 D6:.5 C6:.25 Bb5:.25 F5:1 |
               G5:.5 F5:.25 Eb5:.25 Bb5:1 G5:.5 F5:.25 Eb5:.25 Bb4:1 | C6:.5 Bb5:.25 A5:.25 Eb5:1 C6:.5 Bb5:.25 A5:.25 Eb5:1 |
               D5:.5 F#5:.5 A5:.5 C6:.5 D6:1 F#5:1 | G5:3 r:1"""
    mix.part("fiddles", 0, 0.15, 0.35)
    mix.line(lead, lambda m, s: fiddle(r, m, s, 0.9), 0, -0.15)
    mix.line(chase, lambda m, s: fiddle(r, m, s, 0.9), 96, -0.15)
    mix.line(chase, lambda m, s: fiddle(r, m, s, 0.7), 96, 0.4, 0.6, up=-12)
    mix.part("court", 0, -0.1, 0.5).brasses(court, plan, 64, 0.7, warm=True)
    mix.part("thorns", -4, 0.1, 0.25).arp(plan, lambda m: pluck(r, m, 0.3, 0.7, 1.25, 5.0), 55, 5, (0, 2, 4, 2, 3, 1, 2, 1), 0.25, sway=0.5)
    mix.part("ground", -5, 0, 0.15).roots(plan, lambda m: bass(r, m, 0.36, 0.8, 0.3), 36, ((0, 0), (1, 12), (2, 7), (3, 12)))
    mix.part("bows", -8, 0, 0.3).chug(plan, ".x.x.x.x", 0.5)
    mix.part("drums", -6, 0, 0.3)
    mix.drum("x..x..o.", 0.5, {"x": lambda: war_drum(r, 0.9, 0.6), "o": lambda: snare(r, 0.8)}, 0, 64)
    mix.drum("x...o...", 0.5, {"x": lambda: war_drum(r, 0.8, 0.6), "o": lambda: snare(r, 0.5)}, 64, 96)
    mix.drum("x.ox..o.x.ox.ooo", 0.25, {"x": lambda: war_drum(r, 0.9, 0.6), "o": lambda: snare(r, 0.8)}, 96)
    mix.part("lash", -9, 0.5, 0.5)
    for beat in (30, 62, 94, 126):
        mix.put(gust(r, 0.25, 1500, 9000), beat, 0, 0.7)
        mix.put(clap(r, 1.6), beat + 0.5)
    return mix.master(1.8, -15.0)


def gloamhound():
    """C minor in six: hunting horns, except that you are what they are hunting. The lights go out in the middle."""
    mix = Arena(190, 192, 42)
    r = mix.r
    hunt, turn, dark = "Cm|Cm|Ab|Fm|Cm|Cm|Db|G", "Ab|Bb|Eb|Cm|Fm|G|Cm|G", "Cm|Cm|Db|Db|Cm|Cm|Fm|G"
    plan = harmony(mix, "|".join((hunt, hunt, turn, hunt, dark, dark, turn, hunt)), 3)
    horn = """G4:.5 C5:1 Db5:.5 G5:1 | G5:1.5 Eb5:1.5 | C5:1 Eb5:.5 Ab5:1.5 | Ab5:1 G5:.5 F5:1.5 |
              G4:.5 C5:1 Db5:.5 G5:1 | C6:1.5 G5:1.5 | Ab5:1 F5:.5 Db5:1 F5:.5 | D5:1.5 G5:1 r:.5"""
    run = """C6:1 Bb5:.5 Ab5:1.5 | Bb5:1 Ab5:.5 F5:1.5 | G5:1 Ab5:.5 Bb5:1.5 | G5:1 F5:.5 Eb5:1.5 |
             Ab5:1 G5:.5 F5:1 Ab5:.5 | B5:1.5 D6:1.5 | C6:2.5 r:.5 | B5:1 D5:.5 G5:1 r:.5"""
    howl = "G4:1 C5:2 | Eb5:3 | F5:2 Db5:1 | Ab4:2.5 r:.5 | G4:1 C5:2 | G5:3 | Ab5:1.5 F5:1.5 | G5:1 D5:1.5 r:.5"
    mix.part("horns", 0, 0, 0.5)
    for at in (24, 72, 168):
        mix.brasses(horn, plan, at, 0.85, warm=at == 24)
    mix.part("run", 0, 0, 0.35)
    for at in (48, 144):
        mix.line(run, lambda m, s: strings(r, m, s, 1.0, 0.03), at, -0.3)
        mix.line(run, lambda m, s: fiddle(r, m, s), at, 0.3, 0.5)
        mix.line(run, lambda m, s: brass(r, m, s, 0.7, 2, True), at, 0, 0.6, up=-12)
    mix.part("howl", -5, 0, 0.8)
    for at, late, side, loud in ((96, 0, -0.1, 1), (96, 1.5, 0.75, 0.3), (120, 0, 0.1, 1), (120, 1.0, -0.8, 0.45), (120, 2.0, 0.8, 0.3)):
        mix.put(glide(r, howl, mix.beat), at + late, side, loud)
    mix.part("gallop", -5, 0, 0.2)
    for a, b, v in ((0, 96, 0.9), (96, 120, 0.45), (120, 192, 0.9)):
        mix.chug(plan, "X.xX.x", 0.5, 48, 3, a, b, v)
    mix.part("paws", -5, 0, 0.25)
    hits = {"X": lambda: war_drum(r, 0.9, 0.5), "x": lambda: skin(r, 95, 0.6, 0.3, 0.3), "o": lambda: skin(r, 170, 0.7, 0.25, 0.8)}
    mix.drum("X.xo.x", 0.5, hits, 0, 96)
    mix.drum("X....x", 0.5, {"X": lambda: heart(0.6), "x": lambda: heart(0.35)}, 96, 120)
    mix.drum("X.xo.x", 0.5, hits, 120)
    mix.part("ground", -6, 0, 0.1).roots(plan, lambda m: bass(r, m, 0.38, 0.8, 0.6), 36, ((0, 0), (1.5, 0), (2.5, 7)))
    mix.part("dark", -14, 0, 0.8).chords([p for p in plan if 96 <= p[0] < 144], lambda m, s: choir(r, m, s, 0.6), 48, 4)
    mix.part("cut", -7, 0.2, 0.5)
    for at in (24, 48, 72, 144, 168):
        mix.put(crash(r, 0.8), at)
    mix.roll(141, 3, lambda v: snare(r, v))
    mix.roll(21, 3, lambda v: snare(r, v))
    return mix.master(2.2, -15.0)


def rustfang():
    """E phrygian, and slow: plates dropped in steps, a bass gone brown, everything knocked out of true."""
    mix = Arena(100, 96, 43)
    r = mix.r
    plan = harmony(mix, "Em|F|Em|F|Em|G|F|Em|Am|Am|Em|Em|F|F|Bb|B|Em|F|Em|F|Gm|F|Bb|B", 4)
    lead = """B4:1 E5:.5 F5:.5 B5:2 | A5:1 C6:.5 A5:.5 F5:2 | E5:1 G5:.5 F5:.5 E5:1 B4:1 | C5:1.5 A4:.5 F4:1.5 r:.5 |
              B4:1 E5:.5 F5:.5 B5:2 | D6:1 B5:.5 G5:.5 D5:2 | C6:1 A5:.5 F5:.5 A5:1 C6:1 | B5:3 r:1"""
    oil = """E4:1.5 A4:.5 C5:1 B4:1 | A4:1.5 C5:.5 E5:2 | B4:1.5 E5:.5 G5:1 F#5:1 | E5:1.5 G4:.5 B4:2 |
             C5:1.5 F5:.5 A5:1 G5:1 | F5:1.5 A4:.5 C5:2 | D5:1 F5:1 Bb5:2 | B4:1 D#5:1 F#5:1.5 r:.5"""
    last = """B5:1.5 G5:.5 E5:1 B5:1 | C6:1.5 A5:.5 F5:1 C6:1 | B5:.5 G5:.5 E5:1 F5:.5 G5:.5 B5:1 | A5:1.5 F5:.5 C5:2 |
              D5:1 G5:.5 A5:.5 Bb5:2 | A5:1 F5:1 C6:2 | D6:1.5 Bb5:.5 F5:1 D5:1 | D#5:1 F#5:1 B5:1.5 r:.5"""
    mix.part("lead", 0, 0, 0.35).brasses(lead, plan, 0, 0.95)
    mix.brasses(last, plan, 64, 0.95)
    mix.part("oil", 0, -0.2, 0.6).line(oil, lambda m, s: reed(r, m, s, 0.9), 32)
    mix.line(oil, lambda m, s: reed(r, m - 0.35, s, 0.7), 32, 0.5, 0.6, up=-12)
    grind = ((0, 0), (0.75, 0), (1.5, 7), (2, 0), (2.5, 1), (3.5, 6))
    mix.part("fang", -2, 0, 0.15).roots(plan, lambda m: np.tanh(3.0 * bass(r, m, 0.4, 0.9, 0.95)) * 0.5, 40, grind)
    mix.roots(plan, lambda m: reed(r, m, 0.3, 0.5), 52, grind)
    mix.part("plates", -3, 0, 0.5)
    for bar in range(24):
        quiet = 0.55 if 8 <= bar < 16 else 1.0
        mix.put(plate(r, 210, 0.9, 5.0), bar * 4 + 1, -0.6, quiet)
        mix.put(plate(r, 168, 1.1, 4.0), bar * 4 + 3, 0.6, quiet)
        if bar % 2:
            mix.put(anvil(r, 410, 0.9), bar * 4 + 3.5, 0.3, quiet)
    mix.part("stamp", -4, 0, 0.3).drum("X..x..X.x.X.....", 0.25, {"X": lambda: war_drum(r, 1.0), "x": lambda: war_drum(r, 0.6)})
    mix.part("ratchet", -13, 0.3, 0.2).drum("xxoxxxox", 0.25, {"x": lambda: tick(r, 1900, 0.6), "o": lambda: tick(r, 1300, 1.0)})
    mix.part("bows", -7, 0, 0.4).chug(plan, "XxxXxxXx", 0.5, 52, 3, 64)
    mix.part("steam", -14, 0, 0.6)
    for k, beat in enumerate((15, 31, 47, 63, 79, 95)):
        mix.put(gust(r, 0.9, 2500, 11000), beat - 0.5, 0.7 * (-1) ** k)
    return mix.master(1.6, -15.0)


def choirmother():
    """A minor: a waltz that starts as a lullaby and does not let go of whoever answers it."""
    mix = Arena(150, 144, 44)
    r = mix.r
    plan = harmony(mix, "Am|Am|F|F|Dm|Dm|E|E|Am|Am|F|G|Dm|Bb|E|E|Am|G|F|E|Am|G|F|E|Dm|Am|Dm|Am|Bb|F|E|E|"
                        "Am|Bb|Am|Bb|Am|F|Dm|E|Am|Bb|Am|Gm|F|Dm|E|E", 3)
    lull = """E4:1 A4:1 Bb4:1 | E5:2.5 r:.5 | C5:1 F5:1 E5:1 | C5:2.5 r:.5 | D5:1 F5:1 A5:1 | F5:2 D5:1 | B4:1 E5:1 D5:1 | B4:2.5 r:.5 |
              E4:1 A4:1 C5:1 | E5:2 D5:1 | C5:1 A4:1 C5:1 | D5:2 B4:1 | F5:1.5 E5:.5 D5:1 | D5:1 F5:1 Bb5:1 | G#5:2 E5:1 | E5:2.5 r:.5"""
    full = """A5:2 E5:1 | G5:2 D5:1 | F5:1 A5:1 C6:1 | B5:2 G#5:1 | C6:2 A5:1 | B5:1 D6:1 B5:1 | A5:1 C6:1 A5:1 | G#5:2.5 r:.5 |
              D6:2 A5:1 | C6:2 A5:1 | F5:1 A5:1 D6:1 | C6:2 E5:1 | D5:1 F5:1 Bb5:1 | A5:2 C6:1 | B5:1 G#5:1 E5:1 | E5:2.5 r:.5"""
    whirl = """A5:.5 B5:.5 C6:.5 B5:.5 A5:1 | Bb5:.5 C6:.5 D6:.5 C6:.5 Bb5:1 | C6:1 A5:1 E5:1 | F5:1 D5:1 Bb4:1 |
               A5:.5 B5:.5 C6:.5 D6:.5 E6:1 | C6:1 A5:1 F5:1 | D5:1 F5:1 A5:1 | G#5:2 r:1 |
               E6:1 C6:1 A5:1 | D6:1 Bb5:1 F5:1 | C6:1 A5:1 E5:1 | D6:1 Bb5:1 G5:1 | C6:1.5 Bb5:.5 A5:1 | F5:1 A5:1 D6:1 | G#5:1 B5:1 D6:1 | E6:2 r:1"""
    sing = lambda m, s: choir(r, m, s, 1.0)
    mix.part("mother", -3, 0, 0.8)
    mix.put(glide(r, lull, mix.beat, 0.6), 0)
    mix.line(lull, sing, 0, 0, 0.8)
    mix.part("choir", 2, 0, 0.7)
    for text, at in ((full, 48), (whirl, 96)):
        mix.line(text, sing, at, -0.3)
        mix.line(text, sing, at, 0.35, 0.8, up=-12)
    mix.part("whirl", -2, 0.2, 0.4).line(whirl, lambda m, s: fiddle(r, m, s, 0.9), 96)
    mix.line(full, lambda m, s: strings(r, m, s, 0.9), 48, -0.3)
    mix.part("harp", -7, 0, 0.5).arp(plan, lambda m: pluck(r, m, 0.5, 0.6, 0.8, 2.4), 57, 5, (0, 2, 4, 3, 2, 1), 0.5, sway=0.7)
    mix.part("organ", -8, 0, 0.7).chords([p for p in plan if p[0] >= 48], lambda m, s: pipe(m, s * 0.95), 48, 4)
    mix.part("low", -5, 0, 0.3).roots(plan, lambda m: strings(r, m, 0.7, 0.9, 0.03), 36, ((0, 0),))
    mix.roots([p for p in plan if p[0] >= 48], lambda m: bass(r, m, 0.5, 0.7, 0.3), 36, ((0, 0),))
    mix.part("sway", -8, 0, 0.3).chug(plan, ".xx", 1, 57, 3, 0, None, 0.8)
    mix.part("drums", -5, 0, 0.4)
    mix.drum("x.....x...o.", 0.5, {"x": lambda: war_drum(r, 0.8, 0.6), "o": lambda: skin(r, 120, 0.7)}, 48, 96)
    mix.drum("x..ooox..o.o", 0.5, {"x": lambda: war_drum(r, 1.0, 0.6), "o": lambda: snare(r, 0.7)}, 96)
    mix.part("bells", -9, 0.4, 0.8)
    for beat, m in ((0, 69), (12, 65), (24, 69), (36, 62), (48, 57), (60, 57), (72, 62), (84, 58), (96, 57), (108, 57), (120, 57), (132, 53)):
        mix.put(tower_bell(m, 0.8, 3.5), beat)
    mix.part("cut", -9, 0, 0.5)
    mix.roll(45, 3, lambda v: timpani(r, 40, v, 0.8))
    for beat in (48, 96, 120):
        mix.put(crash(r, 0.8), beat, 0.3)
    return mix.master(2.8, -15.0)


def pyrewarden():
    """D, in flamenco's twelve: guitars and hands goading a fire that wants to be struck."""
    mix = Arena(210, 192, 45)
    r = mix.r
    plan = harmony(mix, "D D Eb D|D D Eb D|Gm F Eb D|Gm F Eb D|D D Eb D|Cm Bb Eb D|Gm F Eb D|Gm F Eb D|"
                        "Gm Gm Cm Cm|F F Bb Bb|Eb Eb Cm Cm|D D Eb D|Gm F Eb D|Gm F Eb D|Cm Bb Eb D|D D D D", 12)
    call = "A4:1 D5:1 Eb5:1 A5:3 G5:1 F#5:1 Eb5:1 D5:2 r:1"
    fall = "D6:1.5 C6:.5 Bb5:1 C6:1.5 Bb5:.5 A5:1 Bb5:1.5 A5:.5 G5:1 F#5:2 r:1"
    step = "Bb5:1 G5:1 D5:1 A5:1 F5:1 C5:1 G5:1 Eb5:1 Bb4:1 A4:2 r:1"
    lift = "Eb5:1 G5:1 C6:1 D6:1.5 C6:.5 Bb5:1 Bb5:1 G5:1 Eb5:1 F#5:2 r:1"
    lead = " | ".join((call, "A4:1 D5:1 F#5:1 A5:2 Bb5:1 Bb5:1 A5:.5 G5:.5 Eb5:1 D5:2 r:1", fall, step, call, lift, fall, step))
    blaze = """D5:2 G5:1 Bb5:3 C6:2 G5:1 Eb5:3 | C5:2 F5:1 A5:3 Bb5:2 F5:1 D5:3 | Bb4:2 Eb5:1 G5:3 C6:1.5 Bb5:.5 G5:1 Eb5:3 |
               D6:1 A5:1 F#5:1 D5:3 Eb5:1 G5:1 Bb5:1 A5:2 r:1"""
    last = " | ".join((fall, step, lift, "D5:.5 Eb5:.5 F#5:.5 G5:.5 A5:.5 Bb5:.5 A5:3 D6:3 r:3"))
    mix.part("guitar", 0, -0.1, 0.3).line(lead, lambda m, s: pluck(r, m, s + 0.3, 1.0, 1.15, 2.2, 0.02), 0)
    mix.line(lead, lambda m, s: pluck(r, m, s + 0.3, 0.9, 1.05, 2.2, 0.02), 0, 0.3, 0.5, up=-12)
    mix.line(last, lambda m, s: pluck(r, m, s + 0.3, 1.0, 1.15, 2.2, 0.02), 144)
    mix.part("blaze", 0, 0.1, 0.4).brasses(blaze, plan, 96, 0.9)
    mix.brasses(last, plan, 144, 0.95)
    mix.part("fiddle", -3, 0.3, 0.4).line(" | ".join((fall, step)), lambda m, s: fiddle(r, m, s, 0.9), 72)
    mix.line(blaze, lambda m, s: strings(r, m, s, 0.9), 96, -0.2)
    accents = {0: 1.0, 3: 0.8, 6: 0.9, 8: 0.7, 10: 1.0}
    mix.part("strum", -4, 0.2, 0.25)
    for beat in range(192):
        vel = accents.get(beat % 12, 0.35)
        for k, m in enumerate(voicing(chord_at(plan, beat), 50, 5)):
            mix.put(pluck(r, m, 0.35, vel, 1.1, 5.0), beat + 0.05 * (k if beat % 2 == 0 else 4 - k), 0.05 * k)
    mix.part("hands", -8, -0.3, 0.3)
    for beat in np.arange(0, 192, 0.5):
        vel = accents.get(beat % 12, 0.0) or (0.35 if beat % 1 else 0.2)
        mix.put(clap(r, vel), beat, 0.4 * (-1) ** int(beat * 2))
    mix.part("box", -5, 0, 0.25)
    for bar in range(16):
        for beat, vel in accents.items():
            hard = war_drum(r, vel, 0.6) if bar >= 8 else skin(r, 80, vel, 0.4, 0.3)
            mix.put(hard, bar * 12 + beat)
        for beat in (4.5, 5, 7, 9, 11, 11.5):
            mix.put(skin(r, 210, 0.5, 0.2, 1.2), bar * 12 + beat, 0.2)
    mix.part("ground", -5, 0, 0.1).roots(plan, lambda m: bass(r, m, 0.4, 0.85, 0.5), 36, ((0, 0), (1.5, 7), (2, 0)))
    mix.part("bows", -8, 0, 0.35).chug(plan, "Xxx", 0.5, 57, 3, 96)
    mix.part("fire", -17, 0, 0.3)
    for k in range(32):
        mix.put(gust(r, 2.6, 250, 2200), k * 6, r.uniform(-0.6, 0.6), 0.5 + 0.5 * (k >= 16))
    for beat in np.sort(np.array([r.uniform(0, 192) for _ in range(150)])):
        mix.put(tick(r, r.uniform(1500, 5200), 0.5), beat, r.uniform(-0.8, 0.8))
    mix.part("cut", -8, 0.3, 0.5)
    for beat in (24, 72, 96, 144, 168):
        mix.put(crash(r, 0.8), beat)
    return mix.master(1.7, -15.0)


def sepulcher():
    """D minor over a bass that keeps going down: an organ, a bell, and bones that will not lie still."""
    mix = Arena(96, 96, 46)
    r = mix.r
    plan = harmony(mix, "Dm|Dm|C|C|Bb|Gm|A|A|Dm|A|Dm|C|Bb|F|Gm|A|Dm|C|Bb|A|Gm|Dm|Eb|A", 4)
    bones = """A4:.5 D5:.25 D5:.25 Eb5:.5 A5:.5 F5:.25 E5:.25 D5:.5 A4:1 | F5:.25 E5:.25 F5:.25 G5:.25 A5:.5 F5:.5 D5:.5 F5:.5 A5:1 |
               G4:.5 C5:.25 C5:.25 D5:.5 G5:.5 E5:.25 D5:.25 C5:.5 G4:1 | E5:.25 D5:.25 E5:.25 F5:.25 G5:.5 E5:.5 C5:.5 E5:.5 G5:1 |
               F4:.5 Bb4:.25 Bb4:.25 C5:.5 F5:.5 D5:.25 C5:.25 Bb4:.5 F4:1 | G4:.5 Bb4:.5 D5:.5 G5:.5 Bb5:.25 A5:.25 G5:.5 D5:1 |
               A4:.5 C#5:.5 E5:.5 A5:.5 G5:.25 F5:.25 E5:.5 C#5:1 | E5:.25 F5:.25 E5:.25 D5:.25 C#5:.5 E5:.5 A4:2"""
    dirge = "D4:2 F4:2 | A4:3 r:1 | G4:2 E4:2 | C4:3 r:1 | D4:2 F4:2 | Bb4:2 G4:2 | A4:2 C#5:2 | E5:3 r:1"
    death = """D5:1.5 E5:.5 F5:1 A5:1 | G5:.5 F5:.5 E5:1 C#5:1 A4:1 | D5:1 F5:.5 A5:.5 D6:2 | C6:1 Bb5:.5 A5:.5 G5:1 E5:1 |
               D5:1 F5:1 Bb5:1.5 A5:.5 | A5:1 F5:1 C5:2 | Bb4:1 D5:1 G5:1 Bb5:1 | A5:2 C#5:1 E5:1"""
    rise = """A4:1 D5:.5 Eb5:.5 A5:2 | G5:1 E5:.5 F5:.5 G5:2 | F5:1 D5:.5 F5:.5 Bb5:2 | A5:1 E5:1 C#5:2 |
              D5:1 G5:.5 A5:.5 Bb5:2 | A5:1 F5:1 D5:2 | G5:1 Bb5:1 Eb5:2 | E5:1 C#5:1 A4:1.5 r:.5"""
    mix.part("bones", 0, 0.2, 0.35).line(bones, lambda m, s: wood(m + 12, 1.0, 0.4), 0)
    mix.line(bones, lambda m, s: wood(m, 1.0, 0.4), 0, -0.5, 0.7)
    mix.part("rattle", -3, 0.2, 0.3).arp(plan, lambda m: wood(m, 0.9, 0.35), 74, 4, (0, 1, 2, 3, 2, 3, 1, 2), 0.25, 32, sway=0.7)
    mix.part("dirge", -3, -0.1, 0.6).line(dirge, lambda m, s: brass(r, m, s, 0.75, 3, True), 0, up=-12)
    mix.line(dirge, lambda m, s: choir(r, m, s, 0.8), 0)
    mix.part("death", 0, -0.1, 0.5).line(death, lambda m, s: fiddle(r, m, s, 0.95), 32)
    mix.part("rise", 0, 0, 0.5).brasses(rise, plan, 64, 0.95)
    mix.line(rise, lambda m, s: choir(r, m, s, 0.9), 64, -0.3, 0.8)
    mix.part("organ", -6, 0, 0.8).chords(plan, lambda m, s: pipe(m, s * 0.96), 45, 4)
    mix.part("pedal", -7, 0, 0.4).roots(plan, lambda m: pipe(m, 1.1, 0.9), 38, ((0, 0), (2, 0)))
    mix.part("bell", -6, 0.3, 0.9)
    for beat in range(0, 96, 8):
        mix.put(tower_bell(62 if beat % 16 == 0 else 57, 1.0, 5.0), beat)
    mix.part("spade", -4, 0, 0.35)
    mix.drum("X.....x.X...x...", 0.25, {"X": lambda: war_drum(r, 1.0), "x": lambda: war_drum(r, 0.6)}, 0, 64)
    mix.drum("X..x..X.X..x.xxx", 0.25, {"X": lambda: war_drum(r, 1.0), "x": lambda: war_drum(r, 0.6)}, 64)
    mix.drum("....o.......o...", 0.25, {"o": lambda: snare(r, 0.8)}, 32)
    mix.part("bows", -8, 0, 0.35).chug(plan, "XxxxXxxx", 0.25, 50, 3, 64)
    mix.part("cut", -8, 0, 0.6)
    for beat in (0, 32, 64):
        mix.put(gong(r, 0.9), beat)
    mix.roll(62, 2, lambda v: timpani(r, 45, v, 0.8))
    return mix.master(3.2, -15.0)


def hollowbishop():
    """B minor: an organ at full tilt that is made to stop, over and over, in the middle of a word."""
    mix = Arena(120, 128, 47)
    r = mix.r
    plan = harmony(mix, "Bm|Bm|G|F#|Bm|Em|F#|F#|Bm|A|G|F#|Em|Bm|C|F#|G|D|Em|Bm|G|D|C#dim|F#|Bm|C|Bm|C|Bm|Em|F#|Bm", 4)
    word = """F#4:.5 B4:.5 C5:.5 F#5:1.5 E5:.5 D5:.5 | D5:.5 C#5:.5 B4:1 F#4:2 | G4:.5 B4:.5 D5:.5 G5:1.5 F#5:.5 E5:.5 | C#5:1 A#4:1 F#4:2 |
              F#4:.5 B4:.5 D5:.5 F#5:.5 B5:2 | G5:.5 E5:.5 B4:.5 E5:.5 G5:2 | A#4:.5 C#5:.5 F#5:.5 A#5:.5 C#6:2 | F#5:2 r:2"""
    chant = """B4:2 D5:1 C#5:1 | A4:2 C#5:2 | B4:2 D5:1 G4:1 | F#4:4 | E4:2 G4:1 B4:1 | D5:2 B4:2 | C5:2 E5:1 G5:1 | F#5:3 r:1"""
    high = """D5:1 G5:1 B5:2 | A5:1 F#5:1 D5:2 | G5:1 B5:1 E5:2 | F#5:1 D5:1 B4:2 | B4:1 D5:1 G5:1 B5:1 | D6:2 A5:2 | G5:1 E5:1 C#5:2 | A#4:1 C#5:1 F#5:2"""
    last = """B5:1.5 F#5:.5 D5:1 B5:1 | C6:1.5 G5:.5 E5:1 C6:1 | D6:1.5 B5:.5 F#5:1 D6:1 | E6:1.5 C6:.5 G5:1 E5:1 |
              D5:.5 F#5:.5 B5:.5 D6:.5 C#6:.5 B5:.5 F#5:1 | G5:.5 B5:.5 E6:.5 D6:.5 B5:1 G5:1 | A#5:1 C#6:1 F#5:1 A#5:1 | B5:3 r:1"""
    mix.part("word", 0, 0, 0.7)
    for text, at in ((word, 0), (last, 96)):
        mix.line(text, lambda m, s: pipe(m, s, 1.0), at, -0.2)
        mix.line(text, lambda m, s: pipe(m, s, 1.0), at, 0.25, 0.8, up=-12)
    mix.part("chant", 0, 0, 0.9)
    for up, side in ((0, -0.4), (-12, 0.4), (-12, -0.1)):
        mix.line(chant, lambda m, s: choir(r, m, s, 1.0), 32, side, up=up)
    mix.part("crozier", 0, 0.1, 0.5).brasses(high, plan, 64, 0.9)
    mix.part("answer", -3, 0, 0.6).brasses(last, plan, 96, 0.85)
    mix.line(last, lambda m, s: choir(r, m, s, 1.0), 96, -0.4, 0.9)
    mix.part("fingers", -5, 0, 0.45).arp(plan, lambda m: pipe(m, 0.09, 0.9), 59, 5, (4, 0, 3, 0, 2, 0, 3, 1), 0.25, 0, 32, sway=0.5)
    mix.arp(plan, lambda m: pipe(m, 0.09, 0.9), 59, 5, (4, 0, 3, 0, 2, 0, 3, 1), 0.25, 64, sway=0.5)
    mix.part("full", -8, 0, 0.8).chords(plan, lambda m, s: pipe(m, s * 0.96), 47, 4)
    mix.part("pedal", -5, 0, 0.3).roots(plan, lambda m: pipe(m, 0.42, 1.0), 30, ((0, 0), (1, 0), (2, 7), (3, 0)))
    mix.part("drums", -5, 0, 0.45)
    mix.drum("X...x.X.", 0.5, {"X": lambda: war_drum(r, 0.9), "x": lambda: snare(r, 0.6)}, 0, 32)
    mix.drum("X.......", 0.5, {"X": lambda: war_drum(r, 0.9)}, 32, 64)
    mix.drum("X..xo.x.", 0.5, {"X": lambda: war_drum(r, 1.0), "x": lambda: war_drum(r, 0.6), "o": lambda: snare(r, 0.9)}, 64)
    mix.part("bows", -9, 0, 0.4).chug(plan, "XxxxXxxx", 0.5, 54, 3, 64)
    for at in (14, 30, 62, 94):
        mix.stop(at, 2)
    mix.part("after", -11, 0.4, 1.0)
    for at, m in ((15, 78), (31, 78), (63, 77), (95, 78)):
        mix.put(tower_bell(m, 0.7, 2.0), at)
    mix.part("cut", -7, 0, 0.6)
    for at in (0, 16, 64, 96):
        mix.put(crash(r, 0.7), at, 0.3)
        mix.put(timpani(r, 35 if at else 47, 1.0), at, -0.2)
    return mix.master(3.6, -15.0)


def ironmaw():
    """F minor in three, three and two: a riff that opens, opens, and shuts."""
    mix = Arena(126, 128, 48)
    r = mix.r
    plan = harmony(mix, "Fm|Fm|Gb|Fm|Fm|Fm|Db|C|Fm|Gb|Fm|Gb|Bbm|Fm|Gb|C|Db|Ab|Bbm|Fm|Db|Ab|Gb|C|Fm|Fm|Gb|Gb|Fm|Fm|Bbm C|Fm", 4)
    low = """C4:1.5 F4:1.5 Gb4:1 | C5:3 r:1 | Bb4:1.5 Gb4:1.5 Db4:1 | C4:3 r:1 | C4:1.5 F4:1.5 Ab4:1 | C5:1.5 Ab4:1.5 F4:1 |
             F4:1.5 Ab4:1.5 Db5:1 | E5:1.5 C5:1.5 G4:1"""
    bite = """F5:1.5 C5:1.5 Ab4:1 | Gb5:1.5 Db5:1.5 Bb4:1 | Ab5:1.5 F5:1.5 C5:1 | Bb5:1.5 Gb5:1.5 Db5:1 |
              Db6:1.5 Bb5:1.5 F5:1 | C6:1.5 Ab5:1.5 F5:1 | Bb5:1.5 Gb5:1.5 Bb5:1 | G5:3 r:1"""
    hold = "F5:3 Ab5:1 | Eb5:3 C5:1 | Db5:3 F5:1 | C5:3 r:1 | F5:2 Ab5:2 | C6:2 Ab5:2 | Bb5:2 Gb5:2 | G5:3 r:1"
    last = """C5:1.5 F5:1.5 Gb5:1 | C6:3 r:1 | Db6:1.5 Bb5:1.5 Gb5:1 | Db5:3 r:1 | C5:1.5 F5:1.5 Ab5:1 | C6:2 Ab5:1 F5:1 |
              Db5:1 F5:1 E5:1 G5:1 | F5:3 r:1"""
    mix.part("low", 0, 0, 0.35).line(low, lambda m, s: brass(r, m, s, 1.0), 0, -0.15)
    mix.line(low, lambda m, s: brass(r, m, s, 1.0), 0, 0.2, up=-12)
    mix.part("bite", 0, 0, 0.35).brasses(bite, plan, 32, 0.95)
    mix.brasses(last, plan, 96, 1.0)
    mix.part("hold", 0, 0, 0.6).line(hold, lambda m, s: strings(r, m, s, 1.0), 64, -0.3)
    mix.line(hold, lambda m, s: choir(r, m, s, 1.0), 64, 0.3, 0.9)
    mix.line(hold, lambda m, s: brass(r, m, s, 0.8, 3, True), 64, 0, 0.8, up=-12)
    jaw = ((0, 0), (1.5, 0), (3, 1), (3.5, 0))
    mix.part("jaw", -2, 0, 0.15).roots(plan, lambda m: np.tanh(2.6 * bass(r, m, 0.42, 0.95, 0.9)) * 0.5, 41, jaw)
    mix.roots(plan, lambda m: brass(r, m, 0.3, 0.9, 2), 53, jaw)
    mix.part("teeth", -5, 0, 0.4)
    for bar in range(32):
        soft = 0.5 if 16 <= bar < 24 else 1.0
        for beat, side, f in ((3, -0.6, 320), (3.5, 0.6, 250)):
            mix.put(plate(r, f, 0.4, 13.0), bar * 4 + beat, side, soft)
            mix.put(clap(r, 1.2), bar * 4 + beat, side, soft)
    mix.part("drums", -3, 0, 0.3)
    mix.drum("X..X..Xx", 0.5, {"X": lambda: war_drum(r, 1.0), "x": lambda: war_drum(r, 0.7)})
    mix.drum("..o...o...o.oo..", 0.25, {"o": lambda: skin(r, 150, 0.6, 0.25, 0.8)}, 32)
    mix.part("bows", -7, 0, 0.3).chug(plan, "XxxXxxXx", 0.5, 53, 3)
    mix.part("cut", -7, 0.2, 0.5)
    for at in (0, 32, 64, 96):
        mix.put(crash(r, 0.9), at)
    for at in (30, 62, 94, 126):
        mix.roll(at, 2, lambda v: snare(r, v))
    return mix.master(1.7, -15.0)


def weepingcolossus():
    """C minor. Seven seconds shut, all stone and footsteps, then seven open, with the light and the weeping out."""
    mix = Arena(480 / 7, 64, 49)
    r = mix.r
    plan = harmony(mix, "Cm|Cm|Ab|Eb|Cm|Cm|Fm|Cm|Ab|Ab|Bb|Eb|Fm|G|Cm|G", 4)
    shut = ("G3:1 C4:1 Db4:1 G4:1 | Eb4:2 C4:1.5 r:.5", "G3:1 C4:1 Eb4:1 G4:1 | C5:2 G4:1.5 r:.5",
            "Ab3:1 C4:1 Eb4:1 Ab4:1 | C5:2 Ab4:1.5 r:.5", "Ab3:1 C4:1 F4:1 Ab4:1 | B4:2 G4:1.5 r:.5")
    weep = ("Eb6:1.5 D6:.5 C6:1 Ab5:1 | G5:1 Bb5:1 Eb5:1.5 r:.5", "C6:1.5 Bb5:.5 Ab5:1 F5:1 | Eb5:1 G5:1 C5:1.5 r:.5",
            "D6:1.5 C6:.5 Bb5:1 F5:1 | Bb5:1 Eb6:1 G5:1.5 r:.5", "G5:1 Ab5:.5 G5:.5 Eb6:1 C6:1 | B5:1 D6:1 G5:1.5 r:.5")
    opened = [p for p in plan if p[0] % 16 >= 8]
    for k in range(4):
        a, b = 16 * k, 16 * k + 8
        mix.part(f"stone{k}", 0, 0, 0.5).line(shut[k], lambda m, s: brass(r, m, s, 0.85, 4, True), a, -0.2)
        mix.line(shut[k], lambda m, s: brass(r, m, s, 0.95, 2), a, 0.25, 0.7, up=-12)
        mix.part(f"weep{k}", 1.5, 0, 0.7)
        mix.put(glide(r, weep[k], mix.beat, 0.7), b, 0, 0.7)
        mix.line(weep[k], lambda m, s: fiddle(r, m, s, 0.9), b, -0.35)
        mix.line(weep[k], lambda m, s: strings(r, m, s, 1.0), b, 0.35, 1.0, up=-12)
    mix.part("light", -4, 0, 0.8).chords(opened, lambda m, s: choir(r, m, s, 0.8), 55, 4)
    mix.chords(opened, lambda m, s: strings(r, m, s, 0.7), 55, 4)
    mix.part("tears", -7, 0, 0.7)
    for a in (8, 24, 40, 56):
        mix.arp(plan, lambda m: pluck(r, m, 0.5, 0.7, 0.8, 2.0), 67, 5, (4, 3, 2, 1, 3, 2, 1, 0), 0.25, a, a + 8, sway=0.8)
    mix.part("depth", -8, 0, 0.5).chords(plan, lambda m, s: pad(r, m, s, 0.9, 420), 36, 3)
    mix.part("feet", -4, 0, 0.6)
    for a in (0, 16, 32, 48):
        for beat, vel in ((0, 1.0), (2, 0.9), (4, 1.0), (6, 0.9), (7, 0.6), (7.5, 0.7)):
            mix.put(war_drum(r, vel, 1.4), a + beat, 0.15 * (-1) ** int(beat / 2))
            mix.put(thump(56, 1.2, 4.5, 1.8), a + beat, 0, 0.6 * vel)
        for beat in np.arange(8, 16, 1.0):
            mix.put(war_drum(r, 0.45 if beat % 2 else 0.8), a + beat)
    mix.part("bows", -6, 0, 0.4)
    for a in (8, 24, 32, 40, 48, 56):
        mix.chug(plan, "Xxxx", 0.25, 48, 3, a, a + 8, 0.9)
    mix.part("ground", -6, 0, 0.2).roots(opened, lambda m: bass(r, m, 0.7, 0.8, 0.3), 36, ((0, 0), (1, 0), (2, 7), (3, 0)))
    mix.part("grind", -13, 0, 0.5)
    for a in (0, 16, 32, 48):
        mix.put(gust(r, 6.5, 70, 420), a, -0.3)
        mix.put(gust(r, 1.6, 200, 1600), a + 6.6, 0.3, 0.9)
    mix.part("crack", -5, 0, 0.7)
    for a in (8, 24, 40, 56):
        mix.put(crash(r, 1.0, 3.4), a, 0.2)
        mix.put(tower_bell(chord(chord_at(plan, a))[0] + 60, 1.0, 5.0), a, -0.3)
    return mix.master(3.2, -15.0)


def miredrowned():
    """G minor: a crew's song in six, sung by the crew after the water came up. It keeps coming up."""
    mix = Arena(160, 144, 50)
    r = mix.r
    verse, chorus = "Gm|Gm|F|F|Gm|Gm|D|D|Eb|Eb|Bb|F|Gm|D|Gm|Gm", "Cm|Cm|Gm|Gm|Eb|F|D|D|Cm|Cm|Gm|Bb|Eb|D|Gm|Gm"
    plan = harmony(mix, "|".join((verse, chorus, verse)), 3)
    song = """D4:.5 G4:1 Ab4:.5 D5:1 | Bb4:1 A4:.5 G4:1.5 | C5:1 A4:.5 F4:1 A4:.5 | C5:1.5 A4:1.5 | D4:.5 G4:1 Bb4:.5 D5:1 | G5:1 F5:.5 D5:1.5 |
              F#4:1 A4:.5 D5:1 C5:.5 | A4:2.5 r:.5 | Eb5:1 G5:.5 Bb5:1.5 | G5:1 F5:.5 Eb5:1.5 | D5:1 F5:.5 Bb4:1.5 | C5:1 A4:.5 F4:1.5 |
              Bb4:1 A4:.5 G4:1 Bb4:.5 | A4:1 F#4:.5 D4:1.5 | G4:2.5 r:.5 | r:3"""
    haul = """G4:1.5 C5:1 Eb5:.5 | G5:1.5 Eb5:1.5 | D5:1 Bb4:.5 G4:1.5 | D5:2.5 r:.5 | Bb4:1 Eb5:.5 G5:1.5 | A5:1 F5:.5 C5:1.5 | D5:1 F#5:.5 A5:1.5 | F#5:2.5 r:.5 |
              G5:1 Eb5:.5 C5:1.5 | Eb5:1 D5:.5 C5:1.5 | Bb4:1 D5:.5 G5:1.5 | F5:1 D5:.5 Bb4:1.5 | G4:1 Bb4:.5 Eb5:1.5 | D5:1 C5:.5 A4:1.5 | G4:2.5 r:.5 | r:3"""
    box = lambda m, s: reed(r, m, s, 0.9, False)
    crew = lambda m, s: choir(r, m, s, 1.0)
    mix.part("box", 0, 0.15, 0.35).line(song, box, 0)
    mix.line(song, box, 96)
    mix.line(song, box, 96, -0.4, 0.7, up=12)
    mix.part("crew", 1, 0, 0.8)
    for text, at in ((haul, 48), (song, 96)):
        for up, side in ((0, -0.4), (-12, 0.35), (-12, -0.1)):
            mix.line(text, crew, at, side, up=up)
    mix.part("deck", -1, -0.1, 0.4).line(haul, lambda m, s: brass(r, m, s, 0.75, 3, True), 48, up=-12)
    mix.brasses(song, plan, 96, 0.85)
    mix.part("squeeze", -8, 0.3, 0.3)
    for beat in np.arange(0, 144, 1.5):
        for k, m in enumerate(voicing(chord_at(plan, beat), 55, 3)):
            mix.put(reed(r, m, 0.14, 0.7, False), beat + 1.0, 0.2 * k)
    mix.part("ground", -4, 0, 0.15).roots(plan, lambda m: bass(r, m, 0.42, 0.85, 0.5), 31, ((0, 0), (1.5, 7)))
    mix.part("stomp", -4, 0, 0.35)
    mix.drum("X..x..", 0.5, {"X": lambda: skin(r, 62, 1.0, 0.5, 0.2), "x": lambda: skin(r, 88, 0.8, 0.4, 0.5)}, 0, 48)
    mix.drum("X.xo.x", 0.5, {"X": lambda: war_drum(r, 0.9), "x": lambda: skin(r, 88, 0.5), "o": lambda: snare(r, 0.6)}, 48, 96)
    mix.drum("X.xO.x", 0.5, {"X": lambda: war_drum(r, 1.0), "x": lambda: war_drum(r, 0.5), "O": lambda: snare(r, 0.9)}, 96)
    mix.part("bows", -8, 0, 0.35).chug(plan, "X.xX.x", 0.5, 50, 3, 48)
    mix.part("water", -11, 0, 0.5)
    for start in range(0, 144, 4):
        side, rise = r.uniform(-0.7, 0.7), 0.35 + 0.65 * start / 144
        for k in range(7):
            mix.put(bubble(r, 150 + 45 * k, 0.1), start + r.uniform(0, 1) + k * r.uniform(0.15, 0.25), side, rise)
    for beat in (3, 11, 19, 26, 34, 43):
        mix.put(water_drop(), beat, r.uniform(-0.8, 0.8))
    mix.part("tide", -13, 0, 0.4)
    for k in range(24):
        mix.put(gust(r, 3.4, 120, 500 + 60 * k), k * 6, 0.6 * (-1) ** k, 0.25 + 0.75 * k / 24)
    mix.part("bell", -8, 0.4, 0.9)
    for beat in (0, 24, 48, 72, 96, 108, 120, 132):
        mix.put(tower_bell(55, 1.0, 4.0), beat)
    mix.part("cut", -8, 0, 0.5)
    for beat in (48, 96, 120):
        mix.put(crash(r, 0.8), beat, 0.3)
    return mix.master(2.2, -15.0)


def ashenleviathan():
    """D minor, everything at once: the last thing in the Underfold. It stops to breathe in, and you should worry."""
    mix = Arena(150, 192, 51)
    r = mix.r
    plan = harmony(mix, "Dm|Dm|Bb|A|Dm|F|Gm|A|Dm|C|Bb|F|Gm|Dm|Eb|A|F|C|Dm|Am|Bb|F|Gm|A|F|C|Dm|Bb|Gm|Bb|A|A|"
                        "Dm|Eb|Dm|Eb|Dm|Bb|F|C|Dm|Bb|Gm|A|Dm|Eb|A|Dm", 4)
    lead = """A4:1 D5:.5 Eb5:.5 A5:2 | F5:.5 E5:.5 D5:1 A4:2 | Bb4:1 D5:.5 F5:.5 Bb5:2 | A5:1.5 G5:.5 E5:1 C#5:1 |
              A4:1 D5:.5 E5:.5 F5:1.5 G5:.5 | A5:2 C6:1 A5:1 | Bb5:1 A5:.5 G5:.5 D5:2 | E5:2 C#5:1.5 r:.5 |
              D5:1 F5:1 A5:1 D6:1 | C6:1.5 G5:.5 E5:2 | D5:1 F5:1 Bb5:1 D6:1 | C6:1.5 A5:.5 F5:2 |
              G5:1 Bb5:1 D6:2 | A5:1 F5:1 D5:2 | Eb5:1 G5:1 Bb5:2 | A5:3 r:1"""
    soar = """A5:3 F5:1 | G5:3 E5:1 | F5:2 D5:1 F5:1 | E5:3 r:1 | D5:2 F5:1 Bb5:1 | A5:2 F5:1 C5:1 | Bb4:1 D5:1 G5:1 Bb5:1 | A5:3 r:1 |
              C6:3 A5:1 | G5:2 C6:1 E5:1 | D5:1 F5:1 A5:1 D6:1 | D6:2 Bb5:2 | D6:1.5 Bb5:.5 G5:2 | F5:1 Bb5:1 D6:2 | C#6:2 E5:1 A5:1 | A5:2 C#5:1 E5:1"""
    last = """D6:1.5 A5:.5 F5:1 D6:1 | D6:1.5 Bb5:.5 F5:1 Bb5:1 | C6:1.5 A5:.5 F5:1 A5:1 | G5:1 C6:1 E5:2 |
              A4:1 D5:.5 Eb5:.5 A5:2 | Bb5:1 D6:1 F5:2 | G5:1 Bb5:1 D6:2 | C#6:1.5 A5:.5 E5:2 |
              D6:1 A5:1 F5:1 D5:1 | Eb5:1 G5:1 Bb5:1 Eb6:1 | E5:1 A5:1 C#6:1 A5:1 | D5:3 r:1"""
    loud = [p for p in plan if not 128 <= p[0] < 144]
    mix.part("lead", 0, 0, 0.4).brasses(lead, plan, 0, 0.95)
    mix.brasses(last, plan, 144, 1.0)
    mix.part("soar", 0, 0, 0.5).line(soar, lambda m, s: strings(r, m, s, 1.0), 64, -0.3)
    mix.line(soar, lambda m, s: strings(r, m, s, 1.0), 64, 0.35, up=-12)
    mix.line(soar, lambda m, s: brass(r, m, s, 0.8, 3, True), 64, 0, 0.8, up=-12)
    mix.part("choir", -2, 0, 0.7)
    for text, at in ((lead, 0), (soar, 64), (last, 144)):
        mix.line(text, lambda m, s: choir(r, m, s, 1.0), at, -0.4)
        mix.line(text, lambda m, s: choir(r, m, s, 1.0), at, 0.4, up=-12)
    mix.part("mass", -8, 0, 0.6).chords(loud, lambda m, s: choir(r, m, s, 0.7), 50, 4)
    mix.part("scales", -5, 0, 0.3)
    for a, b in ((0, 128), (144, 192)):
        mix.arp(plan, lambda m: strings(r, m, 0.09, 1.0, 0.008), 57, 5, (0, 1, 2, 3, 4, 3, 2, 1), 0.25, a, b, sway=0.7)
    mix.part("bows", -6, 0, 0.25)
    for a, b in ((0, 128), (144, 192)):
        mix.chug(plan, "XxxXxxXx", 0.5, 45, 3, a, b)
    mix.part("ground", -4, 0, 0.12).roots(loud, lambda m: bass(r, m, 0.34, 0.9, 0.6), 36, ((0, 0), (0.5, 0), (1.5, 0), (2, 7), (3, 0), (3.5, 12)))
    mix.part("drums", -2, 0, 0.35)
    for a, b in ((0, 64), (144, 192)):
        mix.drum("X.xX..X.x.X.X.xx", 0.25, {"X": lambda: war_drum(r, 1.0, 0.7), "x": lambda: war_drum(r, 0.55, 0.5)}, a, b)
        mix.drum("....o.......o...", 0.25, {"o": lambda: snare(r, 1.0)}, a, b)
    mix.drum("X.....x.X...x...", 0.25, {"X": lambda: war_drum(r, 1.0), "x": lambda: war_drum(r, 0.6)}, 64, 128)
    mix.drum("X...", 1, {"X": lambda: kick(1.0)}, 0, 128)
    mix.part("breath", -1, 0, 0.9)
    for k in range(4):
        mix.put(gust(r, 6.4 - 1.3 * k, 90 * 2**k, 420 * 2**k), 128 + 3.2 * k, 0.4 * (-1) ** k, 0.5 + 0.25 * k)
    for k, beat in enumerate(np.arange(128, 144, 1.0)):
        mix.put(heart(0.8 + 0.03 * k), beat)
        if k % 2 == 0:
            mix.put(heart(0.5 + 0.03 * k), beat + 0.3)
    mix.part("dread", -6, 0, 0.9).chords([p for p in plan if 128 <= p[0] < 144], lambda m, s: choir(r, m, s, 0.7), 45, 5)
    mix.part("blast", -3, 0, 0.6)
    mix.roll(140, 4, lambda v: snare(r, v))
    mix.roll(140, 4, lambda v: timpani(r, 45, v, 0.8), 0.5)
    mix.put(gust(r, 2.4, 200, 7000), 143.6, 0, 1.0)
    for at in (0, 32, 64, 96, 144, 176):
        mix.put(crash(r, 1.0), at, 0.3)
        mix.put(timpani(r, 38, 1.0), at, -0.3)
    mix.put(gong(r, 1.0), 144)
    mix.part("bells", -8, 0.4, 0.8)
    for beat in list(range(0, 128, 16)) + [144, 160, 176]:
        mix.put(tower_bell(chord(chord_at(plan, beat))[0] + 60, 1.0, 3.5), beat)
    return mix.master(2.4, -14.6)


THEMES = [gloamhound, rustfang, choirmother, pyrewarden, sepulcher, hollowbishop, ironmaw, weepingcolossus, miredrowned,
          ashenleviathan, briarlord]


if __name__ == "__main__":
    main(THEMES, "boss")

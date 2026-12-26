#!/usr/bin/env python3
"""Cut the four screen themes into loops from the clips they came as.

The clips (Google generative audio, 30 s and 3 min mp3s, in git at SOURCE) were never made to loop:
three stop mid-phrase and the party song fades out. Each loop here is made of stretches of its clip,
joined where the music on both sides of the join is the same or on a downbeat.

Regenerate (macOS, for afconvert):  python3 client/scripts/loop_music.py [track ...] [--wav DIR]
"""
import os
import subprocess
import sys
import tempfile
import wave

import numpy as np

import vorbis

SOURCE = "4fb616af"
MUSIC = "client/crates/meld-client/assets/music"
NOTE = "Made with Google generative AI (trainedAlgorithmicMedia); cut to loop by loop_music.py from the mp3 in git " + SOURCE
RATE = 44100

# Stretches in seconds, played in order and round again. `over` fades the end of the last stretch
# across the start of the first, for an opening that comes round again in the clip.
TRACKS = {
    # 92 BPM, 15 bars: to the end, back four bars, then round to the opening on a downbeat.
    "battle": dict(play=[(0.046, 30.106), (19.671, 28.770)], over=0),
    # 140 BPM, 16 bars.
    "overworld": dict(play=[(0.036, 0.036 + 64 * 60 / 140)], over=0.35),
    # 80 BPM, 8 bars, which is the whole phrase: the clip is this and the start of it again.
    "town": dict(play=[(0.055, 24.055)], over=0.9),
    # 120 BPM, 86 bars. The song comes back to its opening here, then ends.
    "party_screen": dict(play=[(0.040, 172.040)], over=1.5),
}
CUT = 0.020


def clip(name):
    root = subprocess.check_output(["git", "rev-parse", "--show-toplevel"], text=True).strip()
    mp3 = subprocess.check_output(["git", "show", f"{SOURCE}:{MUSIC}/{name}.mp3"], cwd=root)
    with tempfile.TemporaryDirectory() as d:
        with open(f"{d}/a.mp3", "wb") as f:
            f.write(mp3)
        subprocess.run(["afconvert", "-f", "WAVE", "-d", f"LEI16@{RATE}", f"{d}/a.mp3", f"{d}/a.wav"], check=True)
        with wave.open(f"{d}/a.wav") as w:
            return os.path.join(root, MUSIC), np.frombuffer(w.readframes(-1), "<i2").reshape(-1, 2).T / 32768


def looped(x, play, over):
    at = lambda s: int(round(s * RATE))
    parts = [x[:, at(a) : at(b)].copy() for a, b in play]
    n = at(CUT)
    up = np.sin(np.linspace(0, np.pi / 2, n))
    for i, part in enumerate(parts):
        into = at(play[(i + 1) % len(play)][0])
        if i + 1 < len(parts) or not over:
            part[:, -n:] = part[:, -n:] * up[::-1] + x[:, into - n : into] * up
    if over:
        n, end = at(over), at(play[-1][1])
        up = np.sin(np.linspace(0, np.pi / 2, n))
        parts[0][:, :n] = parts[0][:, :n] * up + x[:, end : end + n] * up[::-1]
    return np.clip(np.concatenate(parts, 1), -1, 1)


def main():
    args = sys.argv[1:]
    wav = args.pop(args.index("--wav") + 1) if "--wav" in args else None
    for name in [a for a in args if a != "--wav"] or TRACKS:
        folder, x = clip(name)
        x = looped(x, **TRACKS[name])
        if wav:
            os.makedirs(wav, exist_ok=True)
            with wave.open(f"{wav}/{name}.wav", "wb") as w:
                w.setnchannels(2)
                w.setsampwidth(2)
                w.setframerate(RATE)
                w.writeframes((x.T * 32767).astype("<i2").tobytes())
            continue
        data = vorbis.encode(x, RATE, block=2048, quality=0.8, loop=True, note=NOTE)
        with open(f"{folder}/{name}.ogg", "wb") as f:
            f.write(data)
        print(f"{name}: {x.shape[1] / RATE:.2f}s, {len(data) // 1024} KB", flush=True)


if __name__ == "__main__":
    main()

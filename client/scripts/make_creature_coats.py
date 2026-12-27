#!/usr/bin/env python3
"""Give a creature kind another look by recoloring one of its sets, so a population is not one
animal stamped out many times.

    python3 client/scripts/make_creature_coats.py [name...]

Each coat is drawn from the set it names, every frame, pixel for pixel. Pixels that glow
(`glow.rs`) and near-black outlines keep their color unless the coat says `hot`. After adding one,
run `sync_creature_chars.py`; `world_render::creature_art_key` then deals it out like any other.
"""
import colorsys, functools, pathlib, re, sys
from concurrent.futures import ProcessPoolExecutor
from pad_sprites import read_png, write_png

CLIENT = pathlib.Path(__file__).resolve().parents[1] / "crates/meld-client"
ART = CLIENT / "assets/creatures"
F = r"([\d.]+)"
GLOWS = [
    (m[1], *map(float, m.groups()[1:]))
    for m in re.finditer(rf'\("(\w+)", Glow {{ hue: \({F}, {F}\), least_sat: {F}, least_val: {F}', (CLIENT / "src/glow.rs").read_text())
]

# coat: (drawn from, [(hues from, to, least saturation, hue turned by, saturation x, value x)], hot).
# A gray body has no hue to turn, so there it is (hue, saturation) to paint it.
COATS = {
    "bog_ooze_baby": ("bog_ooze", [(0, 70, 0.10, 52, 0.75, 0.92)], False),
    "bog_serpent_slither": ("bog_serpent", [(62, 175, 0.12, 118, 0.80, 1.05), (30, 62, 0.12, -8, 0.7, 1.05)], False),
    "bog_stinger_piercer": ("bog_stinger", [(14, 62, 0.40, -26, 1.05, 0.95)], False),
    "cinder_imp_pack_leader": ("cinder_imp", [(330, 62, 0.45, 196, 0.85, 1.08)], True),
    "forest_bloom_stalker_adult": ("forest_bloom_stalker", [(0, 60, 0.12, 74, 0.75, 0.88)], False),
    "sporeling_sprout": ("sporeling", [(335, 28, 0.42, 232, 0.85, 1.05)], False),
    "thornback_boar_charger": ("thornback_boar", [(0, 62, 0.10, 0, 0.30, 0.72)], False),
    "verdant_ooze_pack_leader": ("verdant_ooze", [(178, 275, 0.10, 128, 1.35, 1.10)], False),
    "amber_stag_charred": ("amber_stag", [(345, 40, 0.30, -8, 0.70, 0.50)], False),
    "arc_phantom_violet": ("arc_phantom", [(170, 275, 0.06, 62, 1.1, 1.0)], True),
    "bloat_carrier_drowned": ("bloat_carrier", [(0, 360, 0, (262, 0.26), 1, 1.0)], False),
    "cog_sentry_brass": ("cog_sentry", [(70, 220, 0.04, (34, 0.47), 1, 1.12)], False),
    "gilded_hound_silvered": ("gilded_hound", [(20, 62, 0.15, 180, 0.35, 1.05)], False),
    "leaf_rook_sooty": ("leaf_rook", [(0, 62, 0.20, (232, 0.24), 1, 0.62)], False),
    "rail_hound_brass": ("rail_hound", [(180, 270, 0.05, 178, 1.5, 1.0)], False),
    "rot_grub_bluebelly": ("rot_grub", [(0, 80, 0.08, 165, 0.60, 0.95)], False),
    "spore_midwife_blushcap": ("spore_midwife", [(60, 330, 0, (352, 0.34), 1, 1.0)], False),
    "thorn_paramour_rosebound": ("thorn_paramour", [(0, 360, 0, (346, 0.42), 1, 1.0)], False),
    "tinder_wolf_russet": ("tinder_wolf", [(0, 360, 0, (15, 0.50), 1, 1.0)], False),
    "velvet_lure_indigo": ("velvet_lure", [(320, 360, 0.30, -80, 0.95, 1.0)], False),
}


def within(h, lo, hi):
    return lo <= h <= hi if lo <= hi else h >= lo or h <= hi


def recolor(source, rules, hot):
    glow = next((g for g in GLOWS if source.startswith(g[0])), None)

    @functools.lru_cache(maxsize=None)
    def new(r, g, b):
        h, s, v = colorsys.rgb_to_hsv(r / 255, g / 255, b / 255)
        d = h * 360
        if v < 0.10 or (glow and not hot and within(d, glow[1], glow[2]) and s >= glow[3] and v >= glow[4]):
            return r, g, b
        for lo, hi, least, turn, sat, val in rules:
            if s >= least and within(d, lo, hi):
                tone = (turn[0] / 360, turn[1]) if isinstance(turn, tuple) else ((d + turn) % 360 / 360, min(1, s * sat))
                out = colorsys.hsv_to_rgb(*tone, min(1, v * val))
                return tuple(round(c * 255) for c in out)
        return r, g, b

    return new


def dye(coat):
    source, rules, hot = COATS[coat]
    new, to = recolor(source, rules, hot), ART / coat
    for f in sorted((ART / source).rglob("*.png")):
        w, h, px = read_png(f)
        out = bytearray(px)
        for i in range(0, len(px), 4):
            if px[i + 3]:
                out[i : i + 3] = bytes(new(*px[i : i + 3]))
        at = to / f.relative_to(ART / source)
        at.parent.mkdir(parents=True, exist_ok=True)
        write_png(at, w, h, bytes(out))
    return coat


if __name__ == "__main__":
    sys.argv[1:] = sys.argv[1:] or list(COATS)
    with ProcessPoolExecutor(6) as pool:
        for done in pool.map(dye, sys.argv[1:]):
            print(done)

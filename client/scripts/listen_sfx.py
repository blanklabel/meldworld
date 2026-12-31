#!/usr/bin/env python3
"""One HTML file that plays every sound cue, and a few scenes made of them, at the levels the
game plays them. Opens from disk. macOS only (it decodes and encodes through `afconvert`).

Run:  python3 client/scripts/listen_sfx.py <out.html>
"""
import base64
import html
import os
import subprocess
import sys
import tempfile
import wave

import numpy as np

import check_sfx
import make_sfx
from make_sfx import RATE

GROUPS = [
    ("Menus and town", {
        "ui_move": "the cursor moves to another row, or the mouse arrives on a button",
        "ui_press": "anything is pressed, a menu page turns, a volume changes",
        "ui_refuse": "the game says no: too few chits, nothing to forge",
        "ui_open": "a menu or a shop counter opens",
        "ui_close": "it closes",
        "buy": "chits leave your purse",
        "coins": "chits come in: a sale, a reward, a chest with only money in it",
        "equip": "a piece of gear is put on",
        "anvil": "a forge blow lands on the yellow band; also a forged or repaired piece",
        "anvil_miss": "a forge blow lands off the band",
        "brew": "a potion is made",
        "joined": "another player joins your lobby or your fight",
        "unlock": "the card for a new class or party slot",
    }),
    ("Walking a floor", {
        "step_stone": "footsteps in the city and on stone floors",
        "step_grass": "footsteps in forest, field, Amber Wood and Hearth Plains",
        "step_sand": "footsteps on desert and ash",
        "step_snow": "footsteps on tundra",
        "step_mud": "footsteps in the mire",
        "step_metal": "footsteps in the Seized Engine",
        "door_open": "a dungeon door gives way (no delve has doors yet)",
        "stairs": "you arrive on another floor or level",
        "trap": "the party is hurt with nobody fighting it",
        "disarm": "a trap beside you is made safe (no delve has traps yet)",
        "chest_open": "a chest opens; what was in it follows half a second later",
        "gather": "one unit comes off a plant or a vein",
        "pickup": "something is picked up off the ground",
        "notice": "a pack sees you and comes, or a losing leader calls for help",
        "loot_common": "the best piece in a haul was common",
        "loot_rare": "... rare; also a finished hunt",
        "loot_epic": "... epic",
        "loot_legendary": "... legendary",
        "floor_clear": "the floor's goal is met and the way on opens",
        "clock_low": "a floor's time limit: at 60, 30 and 20 seconds, then every second from 10",
        "home": "you got out with your haul",
    }),
    ("A fight: how it opens and ends", {
        "fight_start": "an ordinary fight",
        "ambush": "they caught you: they move first",
        "surprise": "you caught them: you move first",
        "victory": "won, for a player with the music off; anyone else hears music/victory.ogg",
        "level_up": "each hero's LEVEL UP card",
        "fled": "you ran",
        "defeat": "the party fell",
    }),
    ("A fight: blows, by what they are made of", {
        "hit_blunt": "hammers, fists and anything untyped",
        "hit_slash": "swords and claws",
        "hit_pierce": "spears, arrows and fangs",
        "hit_fire": "fire and infernal",
        "hit_ice": "ice",
        "hit_water": "water",
        "hit_lightning": "lightning",
        "hit_wind": "wind",
        "hit_earth": "earth",
        "hit_poison": "poison",
        "hit_holy": "celestial",
        "hit_dark": "shadow",
        "hit_mind": "mind and ethereal",
    }),
    ("A fight: laid over the blow", {
        "hit_heavy": "it took a third of somebody's health or more",
        "crit": "a critical hit",
        "weak": "it found a weakness",
        "resist": "it was resisted, or did nothing at all",
        "miss": "dodged",
        "knock": "knocked back down the turn order, or pinned",
        "stagger": "knocked all the way back: wide open",
        "foe_down": "a creature falls",
        "hero_down": "a hero falls",
        "low_health": "one of your heroes drops below a third, once per crossing",
    }),
    ("A fight: turns and help", {
        "turn_ready": "one of your heroes is waiting for an order (silent on auto-battle)",
        "surge": "five good blows running: a free turn",
        "guard": "Defend",
        "counter": "a guard answers with a swing",
        "heal": "health comes back",
        "barrier": "a Barrier goes up",
        "boon": "any other good effect: haste, regen, evasion and the rest",
        "cure": "a condition is lifted",
        "raised": "a fallen hero stands up",
        "drink": "an item is used on yourself or an ally",
        "throw": "an item is thrown; the blow follows in its own element",
        "focus": "a Psyker casts or deepens a Focus",
        "big_call": "any once-a-fight ability, or a two-hero combo",
        "wind_up": "a creature is gathering something big (a boss uses its own sounds instead)",
    }),
    ("A fight: conditions, by family", {
        "ail_venom": "poison, burn, wasting",
        "ail_bind": "slowed, webbed, chilled, bound",
        "ail_senses": "marked, distracted, blinded",
        "ail_mind": "dread, frenzy, confusion, paralysis",
    }),
    ("Bosses (from the boss branch, unchanged)", {
        "thorn_creak": "Thorns: winding tighter", "thorn_lash": "Thorns: not answered", "thorn_wither": "Thorns: answered",
        "song": "The song, under the whole move", "song_falter": "The song: answered", "song_swell": "The song: not answered",
        "fire_whoosh": "Fire: it catches", "fire_bed": "Fire: burning under the move", "fire_flare": "Fire: struck while it burns",
        "fire_burst": "Fire: not answered", "fire_out": "Fire: put out",
        "hush": "The hush: closing over", "hush_jolt": "The hush: it starts, or is struck", "hush_lift": "The hush: answered", "hush_seal": "The hush: not answered",
        "crypt_grind": "The crypt: the slab drags open", "stone_crack": "Stone: struck", "stone_shatter": "The crypt: answered", "grave_moan": "The crypt: not answered",
        "bubbles": "Drowning: air going up", "water_drop": "Drowning: the water sinks away", "wave": "Drowning: not answered",
        "howl": "The pack: the call", "shade_tear": "The pack: a shade tears loose", "shade_fade": "The pack: a shade goes",
        "plates_clang": "Plates: slamming shut", "plate_hit": "Plates: struck", "plates_fall": "Plates: knocked off", "plates_lock": "Plates: not answered",
        "scales_close": "Scales: closing along the body", "scale_break": "Scales: one breaks",
        "breath_in": "Breath: drawing in", "breath_choke": "Breath: choked off", "breath_blast": "Breath: not answered",
        "jaws_snap": "Jaws: they shut", "jaws_strain": "Jaws: pulled against", "jaws_break": "Jaws: forced open", "jaws_crunch": "Jaws: not answered",
        "fold_shut": "The fold: closing in", "weep": "The fold: underneath it", "rain": "The rain that mends him", "crack_wide": "The fold: broken open", "stone_settle": "The fold: settled",
    }),
]


def steps(cue, start, end, every=0.36):
    return [(float(t), cue) for t in np.arange(start, end, every)]


SCENES = [
    ("A short fight", "battle", "a normal opening, three turns, a weakness, a guard and counter, a heal, a boss-sized blow, the win", [
        (0.3, "fight_start"),
        (3.0, "turn_ready"), (3.7, "ui_press"), (4.0, "ui_press"), (4.4, "hit_slash"),
        (5.6, "turn_ready"), (6.2, "ui_move"), (6.4, "ui_press"), (6.9, "hit_fire"), (6.9, "weak"), (6.9, "knock"),
        (8.2, "hit_blunt"), (9.0, "turn_ready"), (9.5, "ui_press"), (9.7, "guard"),
        (10.8, "hit_pierce"), (10.8, "counter"), (12.0, "wind_up"),
        (12.8, "turn_ready"), (13.3, "ui_press"), (13.9, "heal"),
        (15.2, "hit_dark"), (15.2, "hit_heavy"), (15.55, "low_health"), (16.4, "ail_venom"),
        (17.2, "turn_ready"), (17.8, "ui_press"), (18.3, "drink"), (18.3, "cure"),
        (19.6, "big_call"), (19.6, "hit_holy"), (19.6, "hit_heavy"), (19.6, "crit"), (19.6, "foe_down"),
        (19.7, "victory"), (20.9, "loot_rare"), (23.2, "level_up"),
    ]),
    ("A boss's turn", "battle", "the breath draws in, the party fails to stop it, a hero falls and is raised", [
        (0.3, "breath_in"), (2.6, "turn_ready"), (3.4, "ui_press"), (3.8, "hit_ice"), (3.8, "fire_flare"),
        (5.2, "hit_slash"), (6.8, "breath_blast"), (6.8, "hit_fire"), (6.8, "hit_heavy"), (6.8, "hero_down"),
        (8.6, "turn_ready"), (9.3, "ui_press"), (9.7, "raised"), (11.0, "hit_mind"), (12.2, "barrier"),
        (13.4, "hit_slash"), (13.4, "crit"), (13.4, "stagger"), (14.4, "surge"),
    ]),
    ("A floor walk", "overworld", "down the stairs, a plant, a chest, a pack turns on you and gets there first", [
        (0.2, "stairs"), *steps("step_grass", 1.6, 4.6), (5.0, "gather"), (6.1, "gather"),
        *steps("step_grass", 7.0, 9.6), (9.9, "chest_open"), (10.45, "loot_epic"),
        *steps("step_grass", 12.2, 14.2), (14.2, "notice"), *steps("step_grass", 14.6, 16.2, 0.3), (16.3, "ambush"),
    ]),
    ("The clock runs out on you", "overworld", "a timed floor's last ten seconds, and the goal met with two to spare", [
        *steps("step_stone", 0.2, 8.0, 0.33), *[(float(t), "clock_low") for t in range(0, 9)], (8.4, "floor_clear"),
    ]),
    ("A shop visit", "town", "across the plaza, browse, buy, be refused, sell, put it on, then the anvil", [
        *steps("step_stone", 0.2, 2.6), (2.9, "ui_open"), (3.7, "ui_move"), (3.95, "ui_move"), (4.2, "ui_move"),
        (4.8, "ui_press"), (4.95, "buy"), (6.2, "ui_move"), (6.7, "ui_press"), (6.85, "ui_refuse"),
        (8.0, "ui_press"), (8.15, "coins"), (9.6, "ui_press"), (9.75, "equip"), (10.9, "ui_close"),
        *steps("step_stone", 11.3, 12.9), (13.1, "ui_open"),
        (14.2, "anvil"), (15.1, "anvil"), (16.0, "anvil_miss"), (16.9, "anvil"), (18.0, "boon"), (19.2, "ui_close"),
    ]),
]

CSS = """
:root{color-scheme:dark}
body{margin:0;background:#0b0e1c;color:#e6e9f5;font:16px/1.45 -apple-system,system-ui,sans-serif}
main{max-width:1060px;margin:0 auto;padding:32px 20px 80px}
h1{color:#ffdb66;font-size:28px;margin:0 0 6px}h2{color:#ffdb66;font-size:19px;margin:34px 0 10px;border-bottom:1px solid #39415f;padding-bottom:6px}
p{margin:6px 0;color:#aab2cf;max-width:75ch}
.grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(320px,1fr));gap:8px}
button.cue{display:flex;gap:12px;align-items:baseline;text-align:left;background:#141a30;color:inherit;border:1px solid #39415f;border-radius:8px;padding:9px 12px;font:inherit;cursor:pointer}
button.cue:hover{border-color:#ffdb66}button.on{background:#4a4020;border-color:#ffdb66}
button b{flex:none;font:600 13px ui-monospace,Menlo,monospace;color:#ffdb66;min-width:104px}
button span{font-size:14px;color:#c9d0e8}
.bar{position:sticky;top:0;background:#0b0e1cee;padding:12px 0;display:flex;flex-wrap:wrap;gap:18px;align-items:center;border-bottom:1px solid #39415f;z-index:1}
input[type=range]{width:180px;vertical-align:middle}
.bar button{background:#141a30;color:inherit;border:1px solid #39415f;border-radius:8px;padding:6px 14px;font:inherit;cursor:pointer}
"""

JS = """
let ctx, master; const live = new Map(), bufs = new Map();
const vol = document.getElementById('vol');
function out(){ if(!ctx){ ctx = new (window.AudioContext||window.webkitAudioContext)(); master = ctx.createGain(); master.connect(ctx.destination);} ctx.resume(); master.gain.value = +vol.value; return ctx; }
vol.oninput = () => master && (master.gain.value = +vol.value);
async function buf(id){ if(!bufs.has(id)){ const s = atob(AUDIO[id]); const a = new Uint8Array(s.length); for(let i=0;i<s.length;i++) a[i]=s.charCodeAt(i); bufs.set(id, await out().decodeAudioData(a.buffer)); } return bufs.get(id); }
function stop(id){ const n = live.get(id); if(n){ n.onended = null; n.stop(); live.delete(id); document.querySelectorAll('[data-id="'+id+'"]').forEach(b=>b.classList.remove('on')); } }
async function play(id, scene){ out(); const was = live.has(id); stop(id); if(scene){ [...live.keys()].forEach(stop); if(was) return; }
  const n = ctx.createBufferSource(); n.buffer = await buf(id); n.connect(master); n.start(); live.set(id, n);
  const b = document.querySelector('[data-id="'+id+'"]'); b.classList.add('on'); n.onended = () => { live.delete(id); b.classList.remove('on'); }; }
document.querySelectorAll('button.cue').forEach(b => b.onclick = () => play(b.dataset.id, b.dataset.scene === '1'));
document.getElementById('stop').onclick = () => [...live.keys()].forEach(stop);
"""


def wav(x, path):
    with wave.open(path, "wb") as w:
        w.setparams((1, 2, RATE, 0, "NONE", ""))
        w.writeframes((np.clip(x, -1, 1) * 32767).astype("<i2").tobytes())


def packed(x, small):
    with tempfile.TemporaryDirectory() as d:
        path = os.path.join(d, "a.wav")
        wav(x, path)
        if small:
            path, src = os.path.join(d, "a.m4a"), path
            subprocess.run(["afconvert", "-f", "m4af", "-d", "aac", "-b", "96000", src, path], check=True)
        return base64.b64encode(open(path, "rb").read()).decode()


def scene(events, track, sounds, gains, big):
    x = check_sfx.mix(events, sounds, gains)
    x = np.concatenate([x, np.zeros(RATE)])
    music = check_sfx.decoded(os.path.join(check_sfx.CLIENT, f"assets/music/{track}.ogg"))
    music = np.tile(music, 1 + len(x) // len(music))[: len(x)]
    fade = np.minimum(1, np.arange(len(x))[::-1] / RATE)
    return (x + check_sfx.duck(events, sounds, big, len(x)) * music) * fade


def main():
    told = [c for _, cues in GROUPS for c in cues]
    odd = set(told) ^ set(make_sfx.CUES)
    if odd or len(told) != len(set(told)):
        sys.exit(f"cues without exactly one line here: {sorted(odd)}")
    gains, big = check_sfx.in_game(), check_sfx.moments()
    sounds = {n: check_sfx.load(n) for n in make_sfx.CUES}
    audio = {n: packed(x * gains[n], False) for n, x in sounds.items()}
    row = '<button class="cue" data-id="{}" data-scene="{}"><b>{}</b><span>{}</span></button>'
    body = ["<h2>Scenes, with the music under them</h2><p>These are the ones to judge first. Press again to stop.</p><div class=grid>"]
    for i, (name, track, what, events) in enumerate(SCENES):
        x = scene(events, track, sounds, gains, big)
        print(f"{name}: {len(x) / RATE:.0f} s, peak {np.abs(x).max():.2f}")
        audio[f"scene{i}"] = packed(x, True)
        body.append(row.format(f"scene{i}", 1, html.escape(name), html.escape(what)))
    body.append("</div>")
    for name, cues in GROUPS:
        body.append(f"<h2>{html.escape(name)}</h2><div class=grid>")
        body += [row.format(c, 0, c, html.escape(what)) for c, what in cues.items()]
        body.append("</div>")
    data = "const AUDIO={" + ",".join(f'"{k}":"{v}"' for k, v in audio.items()) + "};"
    page = f"""<!doctype html><html lang=en><meta charset=utf-8><meta name=viewport content="width=device-width"><title>Meldworld sounds</title><style>{CSS}</style>
<main><h1>Meldworld sounds</h1><p>Every sound effect at the level the game plays it, so a footstep is quiet here because it is quiet there. All of them are made by a script; none is a recording.</p>
<div class=bar><label>Volume <input id=vol type=range min=0 max=1.5 step=0.05 value=1></label><button id=stop>Stop</button></div>
{''.join(body)}</main><script>{data}{JS}</script></html>"""
    out = sys.argv[1]
    os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
    open(out, "w").write(page)
    print(f"{len(sounds)} cues, {len(SCENES)} scenes, {os.path.getsize(out) / 1e6:.1f} MB: {out}")


if __name__ == "__main__":
    main()

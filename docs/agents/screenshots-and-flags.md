# Screenshots and every `MELD_*` flag

How to see what you changed, and the flags that put the game in the state you want. Part of the notes indexed in [`AGENTS.md`](../../AGENTS.md).

## Taking a screenshot

For anything the game renders (HD-2D art, HUD/UI, overworld, battle screen),
**verify by NATIVE screenshot**. There is no browser client and no DOM to inspect —
Bevy paints to its own window — so the loop is: boot the self-contained binary with the
flags that put the game in the state you want, ask it for a frame over the file channel,
and read the PNG.

```sh
# One binary, no Postgres, no port: server baked in, assets embedded.
# `own-server` instead of `embedded-server` reads the art from disk (set BEVY_ASSET_ROOT to
# client/crates/meld-client) and does not repack all of it whenever one picture changes.
(cd client && cargo build -p meld-client --release --features embedded-server)
# Boot it in the state you want to look at…
MELD_AUTOPLAY=1 MELD_BIOME=forest MELD_SEED=424242 MELD_START_LEVEL=45 \
  MELD_PARTY=hunter,psyker,resonant,hunter client/target/release/meld-client &
# …then ask for a frame: touch the request file, wait for the PNG.
touch /tmp/meld-game-shot-request      # → /tmp/meld-game-latest.png
```

⚠️ **TWENTY AGENTS SHARE `/tmp`, SO THE REQUEST FILE IS ANSWERED BY WHOEVER POLLS FIRST.**
Every running client watches the same three paths, and a capture you asked for can be
another agent's Join screen — byte-identical run after run, which reads as your own change
having broken the renderer. `MELD_SHOT_CHANNEL=<dir>` moves the look file, the request and
the capture into a directory of your own; use it for every measurement, and `pgrep -fl
meld-client` before believing a frame. Also check `pmset -g log | grep "Display is turned"`
— with the display off every capture is black whatever the code does.

`/tmp/meld-game-look.json` sets the survey camera (`cam_pitch`, `cam_dist`, `fog_start`,
`fog_end`, `orbit`) so a whole stretch of the maze is in frame rather than the
over-the-shoulder default. `client/scripts/view_biome.sh <biome> [seed] [frames]` wraps
the whole dance for one biome.

## The flags

**Every dev/QA toggle is a `MELD_*` env var.** The `?query=` half of each flag went with
the wasm client, and `flags.rs` is one reader per flag now instead of two.
`MELD_PARTY` / `MELD_CLASS` preset the party, `MELD_AUTOPLAY` self-drives the loop, and
`MELD_CITY` (+ `MELD_WALL` for the Vanguard Wall, `MELD_SHOP` for the counter,
`MELD_FORGE` for the Forge & Alembic, `MELD_YARD` for the Drill Yard, `MELD_CITY_AT=<n>` to
stand at district `n`) parks in Last City
— handy for deterministic screenshot states. `MELD_TALLY` holds an extraction haul on
screen, since the real one rolls off on a timer long enough to be gone before a capture
lands. `MELD_YARD` does two more things for the same reason: it stands the town tour down
(a modal card nothing presses for you, centred on the panel you asked to look at), and it
stands the ACCOUNT up to four slots and the full roster client-side — an in-memory account
is always a brand-new one, so the only frame the party screen could otherwise produce is
one hero beside one class, which is not a size at which a layout can be judged.
`MELD_SCREEN=lobby|descend|died|extracted|field` opens on a full-screen card that otherwise takes
a whole run to reach, and `MELD_INVENTORY=1 MELD_MENU=<page>` opens the menu on that page.
**`MELD_PURSE=<chits>`** gives a new in-memory account that much money, some of every material,
both trades and every unlock, so a counter has something to sell and buy. `MELD_HURT=1` with it
starts a dive hurt, with the second hero fallen. `MELD_CONDITIONS_OPEN=<n>` with it leaves the
delve conditions past the `n`th shut.
**`<MELD_SHOT_CHANNEL>/meld-game-hands`** plays the game for you: put lines such as `press Buy`,
`key Tab`, `hold W 2`, `type AB12`, `wait 1`, `shot 3`, `list` and `lint` in that file and they are done in order
with the real mouse and keyboard ([`hands.rs`](../../client/crates/meld-client/src/hands.rs)). Use it on any
menu you change: a picture shows how a button looks and never that pressing it does nothing.

Build your **party of four** on the Join screen (keys 1–4 cycle each slot's class),
or preset it with `MELD_PARTY=explorer,psyker,resonant,explorer` /
`MELD_CLASS=psyker` (lead). `MELD_AUTOPLAY` self-drives the
loop for demos/screenshots.

⚠️ **Autoplay takes no onboarding, and that is load-bearing for this loop.** The town
tour and the "Before You Dive" card are modal, nothing presses their buttons for you, and
`city_input` returns early while a tour step is open — so autoplay used to sit in the hub
forever and every "biome" screenshot ever taken this way was of the plaza. Both now opt
out under `autoplay_flag()`. If a new onboarding card appears, give it the same guard.

## Worlds, delves and fights on demand

Two server-side env overrides (read only at the server boundary; `meld-world` stays
pure) let you load a SPECIFIC world on demand instead of random-walking into it:

- **`MELD_BIOME=<forest|desert|ashfall|tundra|mire>`** pins *every* section to that
  biome (and forces the tutorial off), so you can inspect one biome's maze directly.
- **`MELD_SEED=<u64>`** fixes the world layout for reproducible screenshots/repros, and every
  dungeon in it: the Nth descent of a fresh process is always the same one. Unpinned, the
  clock goes into each descent's seed.
- **`MELD_BUILD=1`** is the **building sandbox**, and it is the only way to examine the
  build loop by hand. One flag implies effectively unlimited structural stock (999 of every
  wood and stone), no wildlife, no tutorial, and — the part nobody guesses — it **stands you
  off the clear path**. A run starts every avatar at the ORIGIN, the origin is on the trail,
  and `nothing_may_be_built_on_the_clear_path` refuses every build there: so a fresh dive's
  build row does nothing, and it looks exactly like a broken button rather than a rule.
  Combine with `MELD_PARTY` for the crew — `MELD_BUILD=1
  MELD_PARTY=smithwright,keeper,explorer,resonant` is the whole crafting bench in one line
  (a Smithwright and a Keeper are what the FIELD BENCH rows need; raising a wall or an
  anchor is not class-gated at all).
- **`MELD_BARREN=1`** strips every creature from the world, every tick (a delve's packs are
  still drawn but stand still and start no fight). Art and shader
  work does not want wildlife: a boar standing in front of the water is the frame you were
  trying to take, and a capture retried until the fauna wanders off is a capture taken
  against whatever happened to be on screen. It is also the cheap way to hold a deep world
  open — `step_creatures` is the expensive half of the tick — so a survey shot at the
  frontier costs a fraction of a populated one. Per-tick rather than at generation because
  the world STREAMS; a one-time clear looks barren near the hub and quietly repopulates
  further out, which is the worst of both.
- **`MELD_DELVE_SEED=<u64>`** replays one dungeon. Every descent logs
  `delve.descend delve=<name> seed=<n>` at info; run with `MELD_DELVE=<name>
  MELD_DELVE_SEED=<n>` to get its floors, goals, bosses, shops, levels, chests and nodes
  again. It covers every descent in the process. Chest contents roll from that seed, the
  chest and the account, so the same account gets the same loot back.
- **`MELD_DELVE_FLOOR=<grid|d<N>|shop>`** starts a delve on that floor; `:boss` after it starts
  beside its boss, `:trap` beside one of its traps, `:packs` between two packs on its trail,
  `:stair` just west of its stair down. `:<x>,<y>` starts on that square.
- **`MELD_COACH=1`** with `MELD_AUTOPLAY` shows the first delve's lessons and asks at its
  stairs, as for a new player (`delve_coach.rs`). Autoplay alone has neither. Nobody answers
  the stair, so the run stops there. The two lessons that stop a fight (`guide.rs`, DG-104) never
  come under autoplay: use `meld-game-hands` on a fresh account to see them.
- **`MELD_SPLIT=split|spores|howl`** with `MELD_BATTLE=1` shows a slime coming apart, a fungus growing
  another or a wolf calling one, over and over. These three are wind-ups with no tell (`growing.rs`).
- **`MELD_WINDOW_AT=<x>,<y>`** with `MELD_WINDOWED=1` creates the window there, in desktop
  pixels, without taking the keyboard, so a run opens on the screen its watcher wants. Add
  `MELD_OFFSCREEN=1` to keep it under the other windows and still capture.
- **`MELD_LOOK=<look>`** draws every delve floor as that kind of place (`meld_proto::looks`, e.g.
  `drowned_temple`), and `MELD_ARENA` takes a look as well as a biome (DG-76).
- **`MELD_GOAL=<clock|gate|claws|blades|light>[:<seconds>]`** has every delve floor show that
  goal with that much of its clock left (drawing only), and **`MELD_GOAL_AGE=<seconds>`** holds
  it that far into coming down (DG-64). `MELD_GOAL=clock:20` is a floor falling in. With `MELD_ARENA` the mockup
  fight happens on that floor.
- **`MELD_FOUND=<tier>[:<rarity>]`** starts a dive with a found piece for every slot of every hero, worn by
  nobody, so putting loot on can be tried.
- **Traps and puzzle pieces are [`contraptions.rs`](../../client/crates/meld-client/src/contraptions.rs)**,
  cut from the floor's own stone and joined to the nearest wall. `trap:<kind>:hidden` is one only a
  Shifter is sent (DG-81): run with a Shifter in `MELD_PARTY` to see it, without one to be hit by it. `MELD_PIECES=1` lays every one of them out round the player. `MELD_PIECES=his` lays out the All-Father's own (DG-89), which are alive (`Life`). `MELD_PIECES=hers` lays out Termina's railway with a train going round it (DG-95). `MELD_PIECES=grown` lays out what is on Nestiph's floor (DG-96, `growths.rs`).
- **Ometus's floor (DG-100) repeats whatever is done on it**: ghosts, stones, two-plate gates and a bell's bridge
  (`meld_dungeon_run::echoes`, drawn by `echo_fx.rs`), and three creatures (`meld_battle::again`). Go there with
  `MELD_DELVE=underfold MELD_DELVE_FLOOR=d14:<x>,<y>`: bridge `70,38`, stones `13,60`, plate `10,24`. `delve_sim`'s `heeds`
  is a player who knows the rule.
- **`MELD_RIGGED=1`** makes every delve trap that can rig its room do it (DG-59);
  `MELD_RIGGED=<room>` makes each of them that room. `MELD_ROOM=<room>` with
  `MELD_ARENA=<theme>` holds the battle mockup in it, striking every three seconds;
  `MELD_ROOM=<room>:<seconds>` holds its clock at that many seconds left. Rooms:
  `acid_mist`, `poison_darts`, `furnace`, `crushing_walls`.
- **`MELD_DUNGEON=<name>`** forces which authored dungeon a descent loads (any
  `[[floor]]` def in the content pool, e.g. `guardia_forest`), so you can screenshot
  a *specific* dungeon instead of whichever the entrance rolled.

- **`MELD_END_FIGHT=1`** (+ optional `MELD_END_FIGHT_AT=<distance>`, default 30) drops
  **the end fight** — EW's three named bosses — next to the hub instead of an hour's walk
  out at d3200. It only moves WHERE the encounter is placed: the bosses carry authored
  absolute stats (`set_piece`), so the fight you meet at d30 is numerically the one you
  would meet at d3200. Keep `MELD_END_FIGHT_AT` above `[ai] hub_safe_radius` (13) or no
  creature spawns there to promote and nothing is placed at all.
- ⚠️ **`MELD_GEAR_TIER` WAS INERT, and the measurements taken through it are suspect.**
`form_run` dressed the party, then `flush_gear_loads` mirrored the real (usually empty) Vault
into the world a tick later and overwrote it — so the flag held only until the first gear load
landed. Measured today at tier 3: a level-28 party's skills did **-103 and -127 dressed, and
-103 and -127 undressed**, identical to the digit, over an 80-turn fight against an 83-turn
one. The dressing is now applied wherever `gear_bonuses` is written (`dress_for_dev`), not
once at form_run. **Anything concluded from a "geared vs ungeared" comparison should be
re-measured** — including the end-fight note that an ungeared level-100 party lasted 26
hero-turns to a geared party's 25, which is exactly the reading an inert flag produces.

**`MELD_GEAR_TIER=<n>`** dresses every hero as though wearing a full six-slot set of
  tier-`n` insured epics, without a Vault full of them. The end fight is tuned as a **gear
  check** (tier-32 gear is ~3.5x survivability there), so without this the only observable
  case is the ungeared one — which is exactly the number that does not need checking.
  ⚠️ **Neither flag gets you an automatic screenshot OF the fight.** Autoplay walks the
  clear path and the bosses sit at a scattered creature position, so it does not reliably
  collide with them; the placement is verified by
  `lowering_the_floor_brings_the_end_fight_to_the_hub` rather than by a captured frame.
  Watching the fight itself still wants a `qa/` bot that steers into it — which is what a
  real tuning pass should use anyway, since it can report rounds and damage rather than a
  picture.

Combine with `MELD_AUTOPLAY` + the file-channel screenshot request. The wrapper
`client/scripts/view_biome.sh <biome> [seed] [frames]` boots the embedded binary with
those flags, sets a pulled-back survey camera via `LOOK_FILE`, and drops
`/tmp/meld-biome-<biome>-<n>.png`. Density ramps with distance (the hub ring is
deliberately sparse), so let it walk out a few frames to see the maze thicken.

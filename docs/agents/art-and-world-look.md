# Art, sprites and how the world is drawn

Sprite size and glow, shadows, the sky, creature looks, and the town and open-world meshes. Part of the notes indexed in [`AGENTS.md`](../../AGENTS.md).

## Sprites: glow, shadows and size

**A SPRITE'S EMISSIVE LAYER IS ITS OWN TEXTURE, SET AT CONSTRUCTION.** An emissive on a textured billboard paints the whole quad (see
[`overworld-play.md`](overworld-play.md), "Interacting"). That trap bit
three times before it was closed: the whole-sprite reach pulse, the condition rim, and the
battle night glow — which handed `emissive` to every `SpriteQuad` in the arena, heroes AND
creatures. A hero self-illuminates because it CARRIES a lamp (a co-located point light
cannot light the billboard it sits inside) and `animate_chars` sets its `emissive_texture`
beside each frame; a plain creature has no `CharSprite`, so its emissive was untextured and
the glow was added FLAT across the quad — every creature rendered as a solid white
silhouette at night, and the Explorer's lantern read as a bug that erased the art.
`hd2d::sprite_material` now gives every sprite billboard its own texture as its emissive
layer (a no-op while `emissive` stays BLACK, which is the default), so a glow MODULATES the
art by construction rather than by a caller remembering; and the battle glow is gated on
`PlayerGlowSprite`, because what lights a creature is the party's lamps — chiefly the
Explorer's, the one with the reach to cross the arena — and not itself.
A creature that burns from inside is the one exception (`glow::GLOWS`, DG-61): its emissive
layer is a MASK of its own art, black wherever the art does not burn, built the first time a
frame is shown. Add a kind there; `something_burns_in_every_kind_that_should_and_never_all_of_it`
refuses a row that lights most of the body.

**SPRITE BILLBOARDS CAST REAL SUN SHADOWS, AND THE REASON THEY DIDN'T WAS STALE.** #88
tagged every billboard `NotShadowCaster` because a camera-facing quad's shadow was seen to
swing across the ground as it re-oriented, and gave each sprite a soft contact disc instead.
Re-measured by RENDERING it rather than reasoning about it: sweeping `cam_yaw` 50 degrees at
a frozen sun leaves every tree's shadow pointing the same way in world space — **the swing
does not reproduce**. Three things had moved underneath that decision: the sun sits at a
steeper pitch, ambient stopped flooding the shadows flat (260 -> 80), and until the grounding
fix every sprite HOVERED above its own contact disc, so the disc read as a smudge rather than
as the character's shadow. `sprite_material` was already `AlphaMode::Mask(0.5)`, so a shadow
is cut to the sprite's own silhouette — a tree casts a tree, for free.
⚠️ **The cost is darkness in dense cover**: inside a bank of forest shadow at a low sun, mean
luminance 28 with **56% of the frame under 16/255**, against mean 92 on the lit side.
`[MELD_WORLD_FEEL] ambient` fills shadow interiors and is the first knob to raise if deep
forest reads unplayable rather than atmospheric. `Look::billboard_shadows` toggles it LIVE
through `LOOK_FILE`, so it A/Bs inside one running game.
⚠️ **And a `#[serde(default)]` on a new `Look` field is a trap**: the derive form resolves to
`bool::default()` (false), NOT to `Look::default()` — so a field that reads as enabled in the
source is disabled for everyone who has ever run the game and has a `LOOK_FILE` on disk.
Name the default function.

**A SPRITE'S ON-SCREEN SIZE IS ITS CANVAS FILL, NOT ITS PIXEL HEIGHT.** A character
billboard maps the WHOLE png onto a fixed quad, so what sets how big something draws is
the FRACTION of the canvas its art fills. Every shipped class is ~90px of art centred on
a 184px canvas — a **48% fill** — because PixelLab used to inflate its canvas ~40% past
the requested `size`. **It no longer does**: ask for 96 and you get 96px of canvas with
the character edge to edge, and that class walks into the party at roughly TWICE the size
of everyone beside it. Nothing in a preview catches it, because a thumbnail is
normalised. Generate at `size: 96`, then `client/scripts/pad_sprites.py` to 184 —
**padding, never scaling**, since pixel art must not be resampled;
`client/scripts/install_class_sprite.sh` does the whole dance. Asking for `size: 184`
instead is the same too-big result at double the detail, which then clashes with the
chunkier pixels beside it. See [`docs/asset-pipeline.md`](../asset-pipeline.md).

## The sky and the night

**THE SKY BELONGS TO THE WORLD, NOT TO THE VIEWER** (`FS-5`). Time of day and the weather
phase were a per-client animation accumulating wall-clock, so two people on the same patch
of ground could disagree about whether it was night and whether it was raining — and
nothing could be *gated* on the time of day, because there was no such fact.
[`meld_proto::sky`](../../shared/meld-proto/src/sky.rs) is the one registry both sides read:
everything is a pure function of `(seed, world tick)`, which is the clock CANON §W2 already
insists on ("never wall-clock") and is what makes a world that slept wake at the right hour
by construction. The magnitudes ride `run.started` because the client has no `balance.toml`
— including `tick_ms`, since every duration in the struct is in ticks and a client guessing
the server's cadence would drift by design. **Nothing about the sky is sent per frame**: the
server restates the tick every `[weather] sky_sync_ticks` and the client derives the rest
locally, because a sky the server interpolated *for* you is a second clock that can disagree
with the first.
⚠️ **The CADENCE is global and only the PRECIPITATION is local.** `[weather] rain_chance` is
per-biome (a desert is 0.05, a mire 0.90), but the phases turn over at the same tick
everywhere: per-biome phase lengths would jump the weather as you crossed a boundary and put
a party spread over two cells back to disagreeing about the time. What stays client-side is
the SMOOTHING — how fast the trees ease into a gust is a look, on `WorldFeel` with the rest.
⚠️ Weather still has **no mechanical effect**; that is the rest of `FS-2`.

**A NIGHT BUG NEEDS A NIGHT YOU CAN PIN.** `MELD_WORLD_FEEL="sky_t=0.0"` opens the session
at midnight (`0.25` sunrise, `0.5` noon, `0.75` sunset) — the same argument as `MELD_TALLY`
holding a haul on screen. Nightfall is otherwise minutes into a session and gone again
before a capture lands, which is exactly how a bug that only shows in the dark reached a
release with nobody having seen it. `MELD_BATTLE=1` is the fixture: three creatures and an
Explorer lead, no server, deterministic.

## Creature looks and poses

**A KIND IS SEVERAL LOOKS, AND EACH ANIMAL KEEPS ITS OWN** (`DG-88`,
`world_render::creature_art_key`). Every set in `assets/creatures` that starts with a kind's name is
one of its looks. A body is dealt one by its id on the map, with a shade of its own and a size a little
off its kind's (`individual`, and `stature::SIZES`, where every new kind needs a row: all the art fills its frame alike), and the fight is told that id (`seen:<id>`), so what you walk up to is what you
fight. `_pack_leader` sets are for leaders. Young ones (`YOUNG`) are for minions, and for any body of a
dungeon pack but the first; `dealt` hands a dungeon pack every look before it repeats one. A kind
needs two ordinary looks or more, and a test refuses the same picture twice:
`client/scripts/make_creature_coats.py` recolors a set into another look. Sets nobody is wearing are
let go (`CREATURE_SETS_KEPT`), because all of them together are over a gigabyte.

The WALK is drawn eight ways because the overworld shows a creature from every angle; the ATTACK is
drawn once, facing south, because the arena faces the party (`hd2d::load_creature_clips`).
`client/scripts/redraw_sprites.py` holds the corrections made to art PixelLab got wrong.

**A BODY THAT IS NOT WALKING OR STRIKING IS POSED FROM ITS ONE STANDING PICTURE** (`DG-88`,
[`poses.rs`](../../client/crates/meld-client/src/poses.rs)). Breathing, flinching and slumping take whole
rows of pixels out of it, so the feet stay put and nothing is resampled; `CharSprite::stance` says
which. Never scale a body's quad to make it breathe: the ring, the badges and the turn bar follow it.
A new sprite set can come with a grey ground shadow painted in, under the one the game casts:
`client/scripts/drop_painted_shadows.py` takes it out. The conditions over a fighter's head are cells
on the item sheet (`ail_*`), and a new one needs its own. So does a new kind of damage (`harm_*`).

## The town and the open world

**The town is one mesh made of one picture** (`DG-66`, [`town.rs`](../../client/crates/meld-client/src/town.rs)).
`client/scripts/make_town_tiles.py` draws the tiles and `town::plan` lays every street, house and
district out of them, so the whole place is one draw and at the sprites' own grain. A new building
is a function there, not a model. The trees are
[`trees.rs`](../../client/crates/meld-client/src/trees.rs), made the same way from `make_tree_tiles.py`,
and thin out when the player is behind one. The Shifting Lands' trees and cacti are
[`wild_trees.rs`](../../client/crates/meld-client/src/wild_trees.rs): a few shapes and four materials for
all of them, so never give one a material of its own. `plan` also says where a body cannot stand
(`Town::blocks`), and its tests hold what is easy to break by moving something: every district can
be walked to, nobody stands in a wall, and travelling never leaves you behind a building as the
camera sees it. Street lights cast no shadows: four that did made the town unplayable. It is
always the last of the light there (`world_render::TOWN_HOUR`).
The heroes an account has unlocked practise in the Drill Yard
([`drill_yard.rs`](../../client/crates/meld-client/src/drill_yard.rs), `DG-149`), all but the one the
player is walking about as; a new class needs a row in `PRACTICE`.

**The open world is drawn the same way** (`DG-78`, [`wild.rs`](../../client/crates/meld-client/src/wild.rs)).
`make_wild_ground.py` draws each biome's ground, cliffs and map colour, and the bridges;
`make_wild_tiles.py` draws what its rocks and plants are cut from. A tile is one world unit (32
pixels) in both, so nothing is stretched. Rocks are shapes built per biome and obstacle kind
(`wild::build`): a new one is a function there, and a test holds it to about the width it blocks.
Grass, flowers and rubble (`wild::floor`, `wild::bends`) come from the biome under each square, never
grow where a fight is being fought, and cast no shadows. Trees are not in it.
What is there to be used (what can be gathered, chests, dropped loot, benches, player buildings) is
[`props.rs`](../../client/crates/meld-client/src/props.rs) (`DG-83`), cut from `make_prop_tiles.py`'s
sheet; `MELD_PROPS=1` lays one of each out round the player. A new material or structure needs a
shape there, and a test fails until it has one. The gate home is the town's own (`town::outer_gate`).
There are no 3D model files.
Anything solid that is put down outdoors carries a [`Settled`](../../client/crates/meld-client/src/settle.rs)
(`DG-85`), which leans it with the hill and lets it down until no edge of it hangs in the air. A
child that has to lie on the ground under it goes at `flat_under`.
`MELD_WORLD_FEEL="hour=0.4"` holds a dive at an hour in fair weather; `sky_t` cannot, because the
server's clock sets the sky.

# Battle effects and motion

Shaders, bursts, washes, footwork, wind-ups, deaths and how a condition is shown. Part of the notes indexed in [`AGENTS.md`](../../AGENTS.md).

## Conditions on a body

**A condition repaints the readout.** Statuses are not just icons: a hero's cell and a
creature's HP bar take the condition's colour, from a palette named after things rather than
built from primaries — poison purple, marked mustard, slow blue sage, rage red for
**afflictions**; barrier steel blue, regen rosemary green for **boons**. Warm-to-sour means
something is being done TO you, cool herb/metal means something is helping, so a glance sorts
the party before you read a word. An affliction outranks a boon, and being hit or being the
active hero outranks both. `condition_tint` owns it; anything the engine slows (`web`/`chill`/
`bind`) also wears a **snail**, because a crawling gauge with no icon was indistinguishable
from a slow one. The **fighter itself** wears the colour too, as a rim around its own sprite
(`update_condition_rims`) — the tint on the party strip alone went unnoticed in play, because
in a fight the eye is on the arena.

## Ability effects

**AN ABILITY LOOKS LIKE WHAT IT IS, IN THREE TIERS — AND ONLY TWO OF THEM ARE SHADERS**
([`battle_fx.rs`](../../client/crates/meld-client/src/battle_fx.rs)). Dragon Quest is the
reference and the right one for HD-2D billboards: short, punchy, readable, a colour wash on
the big spells and nothing that outlasts the turn.
**(1) Sprite reactions** — a body carrying boons swells and breathes, a `frenzied` one
swells harder, and rage reddens. Transform and material writes on the billboard that
already exists; no shader, and it is where most of the readability comes from.
**(2) Impact bursts** — ONE WGSL material with a `kind` uniform (`ability_fx.wgsl`) on a
camera-facing quad over whoever was struck, covering all sixteen damage types. One shader
rather than one per element, for the reason a registry beats a list everywhere else here.
**(3) The screen wash** — the same idea full-frame (`screen_wash.wgsl`) on a quad parented
to the battle camera, and ONLY for a blow that landed on three or more bodies, because a
wash on every basic attack is a strobe. A camera-locked quad rather than a post-process
`ViewNode` on purpose: cleanup is then the same `despawn::<BattleFxRoot>` every other
battle entity uses instead of a render-graph edge somebody has to remember to remove.

⚠️ **EVERYTHING IS ADDITIVE AND ALPHA-CAPPED, WHICH IS THE FOURTH TIME THIS TRAP HAS BEEN
CLOSED.** `sprite_material`'s note records the first three: a full-quad effect painting over
the art. An impact sits directly on top of a sprite, so its alpha is clamped (0.85) and the
wash's whole budget is `WASH_PEAK` = 0.22 of the frame — the first cut of the wash multiplied
the element's authored colour (up to 3.4, deliberately over 1.0 so a small additive burst
blooms) across every pixel and **painted the entire arena flat orange with the sprites inside
it**. The wash normalises the tint to a HUE and takes its intensity from the budget, so
choosing a hotter element can never make it louder.

⚠️ **AND THE CLIENT COULD NOT TELL A FIREBALL FROM A SWORD.** `battle.action_resolved`
carries `action` — the `BattleActionKind` (Attack / Skill / Item), never the ability — and a
creature's kit lives in `meld-world`, which the client does not have. So the element rides
the wire as `damage_type`, stamped centrally by `Battle::stamped` off `apply_typed_damage`
(the one point every typed blow passes through) rather than threaded through twelve
resolvers: a resolver that lands a new kind of blow gets its VFX the day it is written.
The `kind` numbers are a uniform shared with two WGSL files, so renumbering one side draws
fire where ice should be, silently — `the_kind_numbers_match_the_shader` reads the shader's
own constants, and `the_blow_tells_the_client_what_it_was_made_of` asserts the PAYLOAD a
session receives rather than the engine's own struct (this repo ships features that are
generated correctly and never consumed — see `bridges`, `pack:` and the whole inland-water
system).

⚠️ **THE STAMP IS TAKEN, NOT READ, AND UPKEEP HAS TO TAKE IT TOO.** A burn or poison tick
runs inside `start_of_turn` through `apply_typed_damage` like everything else, so it SETS
the element — and when the fighter dies to its own DoT that upkeep rides its OWN resolution.
Left unconsumed there, the Fire would be taken by the next thing `stamped` saw and a hero's
sword swing would be reported as fire. `upkeep_only` takes it as well, which is also the
right look: a poison tick draws a small poison puff. And `apply_damage` — the untyped
physical path, eleven call sites — stamps the ACTOR's own weapon type, or those abilities
land with no effect at all.

**THE LUNGE GOES AT THE DEFENDER.** It rode `SpriteQuad::forward`, fixed at spawn as the way
that hero's whole row faces, so an attacker stepped generically "toward the enemies" whoever
it was actually swinging at — in a five-body pack that reads as a twitch. `HitFx::act_target`
records who was hit. The RECOIL still rides `forward`: being knocked back is about which way
you face, and the attacker's aim is not a fact the victim's sprite has access to.

**CARE GETS ITS OWN SHAPE, NOT AN IMPACT SHAPE.** A slash or a plume over an ally the healer
just tended reads as the healer attacking them — but drawing NOTHING left the most common
friendly action in the game with no visual on its target at all, just a green number. A mend
draws the holy COLUMN (`queue_mend`), at ~half a blow's loudness, never shakes the camera, and
washes the screen only when it reached three or more bodies. Only when the action did nothing
else: an ability that damages *and* heals is a blow.

## Motion, wind-ups and the camera

**EACH ABILITY MOVES ITS FIGHTER IN ITS OWN WAY** (`DG-188`,
[`footwork.rs`](../../client/crates/meld-client/src/footwork.rs)): one table says who rushes in, runs past, charges, leaps,
comes out behind, runs the whole line, weaves, flickers, jumps or stands. A new ability needs a row, and a
test fails until it has one. Every move lands its blow at the same moment, and the numbers, the effect, the
health ring and a death all wait for it. It is only a look: who is hit and how hard is the server's.

**YOU CAN SEE THE BIG ONE COMING.** A telegraphed creature ability shouted a bubble and did
nothing else to the creature, so the one mechanic in the game *built to be reacted to* was a
line of text over a sprite that looked exactly as it had a moment earlier. A channeling body
now swells and winds UP, and the pulse **quickens** as the cast approaches — the beat itself
says "soon", so it needs no cast bar over the arena. The source is the `flashing` callout that
already draws the shout (`HitFx::charging`), never a second piece of state beside it: a
creature cannot then be shouting without winding up, or winding up with nothing on screen
saying why. It outranks every other swell on the body, because whatever else is true of a
creature, the thing about to land is what you have to answer.

**THE CAMERA FEELS A HEAVY BLOW.** A per-sprite shake says "that body was hit"; only the
camera says "that hit was BIG", and the arena had just the first. `BattleFx::shake` is an
IMPULSE on the resource rather than a property of a cast, so the loudest blow of a frame wins
instead of a five-target sweep shaking five times over. Applied to the camera's TRANSLATION
after `looking_at` — rotating it swings the whole arena and reads as the world moving rather
than as impact — and cleared by `reset_battle_fx`, or it follows the camera onto the
overworld where nothing is hitting anybody. A **crit** lifts both the burst and the shake:
the number already says CRIT!, and text being the loudest feedback in a fight is the gap.

## Checking a shader

⚠️ **`make check` NEVER BOOTS THE APP, so a WGSL error ships green.** `MELD_BATTLE=1` also
drains and refills a hero on a loop (`mock_ring_liquid`), because the two things a feet ring
exists to show — the bed a hit opens and the green flowing back over it — are unreachable in
a still frame otherwise. `MELD_FX=<element>|all`
fires casts on a loop inside the `MELD_BATTLE` mockup — which otherwise resolves nothing, so
a battle effect is unreachable in a screenshot. It re-fires just UNDER the burst's own TTL,
because a capture is one frame at an arbitrary moment and a cadence longer than the effect
means most screenshots catch the gap and report the shader as broken.

## Deaths

**A DEAD HERO LEAVES A HEADSTONE; ONLY A CREATURE DISSOLVES** (`DG-63`, `graves.rs`). Its soul,
its own art gone pale, goes up as the stone comes up where it stood. A hero can be raised, so
something has to hold its place, and raising it takes the stone away.

**A creature comes apart into its own pixels, and every boss does it in its own way**
([`deaths.rs`](../../client/crates/meld-client/src/deaths.rs)). A new kind needs a line in `KINDS`, which
gives it one of a few shared manners; a new boss needs a row in `BOSSES` that is like no other. Tests
fail until they have one. The results wait for the last of it. `MELD_BATTLE=1 MELD_DEATH=<kind or
boss>[@<seconds>]` shows one, and `!` after the name brings the results up behind it.

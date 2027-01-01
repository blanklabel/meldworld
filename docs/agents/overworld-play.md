# Playing in the open world

The interact key, harvesting, field stations, going home, packs, clashes, wounds, watching and joining fights. Part of the notes indexed in [`AGENTS.md`](../../AGENTS.md).

## Interacting

**[E] is the one interact key** on the overworld — it does whatever is in reach
(gather a node, open a chest, descend an entrance, extract at the deep portal, join a
nearby fight) and stops a channel if one is running. Priority is urgency then
proximity: a teammate's fight outranks scenery because it closes. The HUD shows a
prompt *only* when something is in reach, plus a **progress bar** that fills once per
channel payout (per unit while gathering, once while extracting — `fill_ms` on
`run.channel_started`). Touch gets the same thing as one contextual **Interact** button
that hides when nothing is in reach.
**[V] WATCHES** a fight in reach instead of entering it (`SOC-3`) — its own key rather than
a rung on `[E]`, because `[E]` already *joins* and the two are opposite decisions: joining
puts your heroes in the queue and can kill them, watching costs nothing. Collapsing them
onto one key would mean a player who wanted to look walked into a fight instead.

**Everything you can act on is over your head, and the thing in reach glows.** The interact
prompt, the boon prompt, the channel bar and each tick's payout ("+1 bog myrrh") live on a
mostly-see-through plate above the player, because that is where you are looking while you
work — and every prompt on it is its own tappable chip, so touch has a target per action.
There is no corner Interact/Boon button and no corner channel bar any more; the corner keeps
only Menu. Whatever `[E]` would act on wears a slow, infrequent **rim glow** (a copy of its
own sprite, slightly larger, drawn behind it) so "in reach" is visible without a HUD line —
and it **throws light** on the same breath, so the ground near it brightens and the affordance
survives being half behind a tree. Note that emissive on a TEXTURED billboard paints the whole
quad, which is what made the old whole-sprite pulse erase the art — the rim is an unlit
alpha-blended copy instead. Which animation FRAME lights up is set by `animate_chars` beside
the base texture, never mirrored from another system: `illuminate_players` lives in a different
system tuple with no ordering against it, so reading the texture from there was a frame stale
on whichever frames the scheduler ran it first, and the hero juddered in the dark.

## Harvesting and field stations

**A HARVEST BANKS ONE UNIT PER TICK AS ITS OWN STACK.** `advance_harvests` pushes rather
than merging, so ore you just dug up is six stacks of one and never one stack of six.
Anything that spends materials must therefore sum **across stacks** (`spend_material`) —
looking for a single stack holding the whole cost is what made a 6-ore structure and a
3-ore field forge both unbuildable from freshly-gathered ore, while refusing a player who
was carrying exactly enough. One KIND though, never a mix: a structure records what it was
built from so packing it down hands back the same stock.

**Field stations (MS-1).** Raising one **takes time**: it is a channel like harvesting
(`[forge] station_setup_ms`), the stock is spent up front, and stepping away loses the
work — so where and when you build is a real decision. Packing one up is its own channel
and hands back part of the stock, and only its owner may do it. A crafter who carries the
stock can raise a bench in the maze from the menu's **Map** column — a smith's **forge** (ore, gated on Forging) or a Keeper's
**alembic** (reagents, gated on Alchemy). It then stands in the world for everyone
(`station:<kind>:<jobs>`), and **anyone** standing at it can ask for work with `[E]`: the
**station owner's** skill is what the job is done at and takes the XP, while the piece and
the stock are always the requester's — ownership never moves. The work is **played**
([`smithy.rs`](../../client/crates/meld-client/src/smithy.rs), graded by `meld_proto::realtime::TempoBand::landed`):
making a piece is bellows, hammer, quench, mending one is closing cracks, and how it went decides
what it is worth. In town a player makes and mends by hand for very little, or pays the smith for a
plain job with nothing to play (`DG-147`). `MELD_HEAT=1` opens a sample. Deeper work is harder; the
crafter's own level and every other **Smithwright** (at a forge) or **Keeper** (at a
still) in the party make it easier again. The bench's temporary boon is its own prompt and
its own button — **[N]** asks for a smith's **edge** on a worn piece or a Keeper's
**tonic** for the whole party, both lasting the dive and no longer. A set-up alembic also
radiates a **regen field** over anyone standing near it.

## Getting out, and gathering

The overworld is not a single-file corridor: it's a tall (±`lateral_half_extent`),
scroll-in-every-direction map. Creatures **scatter across ±y** (area 0 stays on the
centre line for the deterministic tutorial), so you explore in 2D to find fights and
nodes. Placement + roaming live in `meld-world::Arena::generate` / `step_creatures`;
the snapshot tags entities on `avatar_state` — `mob:<kind>:<faction>`, `portal`,
`resource:<kind>`, `obstacle:<kind>:<radius>`.

- **Extraction is mostly the Town Portal item.** There is a **single fixed portal**,
  deep at the end of the last area (`Arena::portal`). The primary way home is the
  **Town Portal** consumable (`begin_extraction { method: "town_portal" }`): it works
  from anywhere, is checked at channel start and **consumed on completion** (not on
  interrupt). Each dive starts with `starting_town_portals`; felled creatures drop
  more at `town_portal_drop_chance`. `E` is the deep portal; **going home has no hotkey** —
  it is the menu's Map column ("Return to town"), because spending an item belongs somewhere
  a player can find. `T` is NOT the Town Portal any more: in town it is the guided
  **tutorial** dive, which is the collision to know about.
- **Harvestable resource nodes** (`ResourceNode`) scatter through every area (area 0
  gets one guaranteed starter node) and hold **finite stock**. `run.harvest { entity_id }`
  opens a **channel** (MS-2) that hands over **one unit per tick** while you stand still:
  each unit banks the node's `material` into the run backpack (extract to keep it; feeds
  Forging/Alchemy crafting) and credits the node's Meld `skill` its `xp`. Stock + tick
  pace come from the material's **class** (`[harvest]`: reagent = quick units, ore = a
  slower dig). Interruption is strict but costs only the tick in flight — moving, a
  battle, `run.cancel_harvest` or walking out of range ends it and keeps every banked
  unit. Biome→node ids in `resources_for_biome`; stats under `[resource.<kind>]`.
- **Materials are one registry** ([`meld_proto::materials`](../../shared/meld-proto/src/materials.rs)):
  every material key with a **class** — `reagent`/`ore` (harvest nodes), **`refined`**
  (smelted stock) and **`trophy`** (the part a felled creature leaves,
  `[creature.*] loot_kind`, and the place's own, `place_material`) — plus a tier per biome band. The class is what recipes
  and the Forge gate on: Alchemy's **trophy line** takes monster parts; the **smelt
  line** turns 2 raw ore into 1 `refined` (Forging, gated by band); the Forge builds
  from *refined* stock plus an optional *trophy* **catalyst** (a tier past the smith's
  own reach); and the **Broker** (`/v1/vendors/broker`) buys any material for chits +
  Mercantile XP. So Forging's pipeline is `harvest ore → smelt → forge`. A drop key missing
  from the registry is loot nothing can spend, and unit tests fail on it. Design:
  [`proposals/crafting-and-professions.md`](../proposals/crafting-and-professions.md).
- The run backpack rides the wire on `run.backpack_update` (added/removed changes with
  a `cause`); the client mirrors it into `RunBackpack` for the overworld HUD.

**There is no hotkey for going home.** A Town Portal is an *item*, so spending one is an
explicit choice on the menu's **Map** column ("Return to town", enabled only while you
hold one) — the primary way out of a dive belongs somewhere a player can find, not on a
key they have to be told about. The deep portal stays an `[E]` world interaction, and
walking west into the city wedge is still an instant free return (no channel, no item).

## Joining and watching a fight

Each player is their **own battle-party** (`form_run` adds one party per player), so
touching a creature pulls only YOUR heroes. A teammate near an ongoing fight opts in
with `run.join_battle` (server checks they're within `[ai] join_radius` of
`ActiveInstance::battle_pos`) — touching a creature while a fight is in progress does
nothing. Fighting players show a ⚔ marker + a "Press [J]" prompt on the overworld;
joiners stand in the arena beside or across from your party.

**A FIGHT IN REACH CAN BE WATCHED, NOT ONLY JOINED** (`SOC-3`). Joining is a commitment —
it puts your heroes in the queue, splits the XP and can kill them — so the only way to
learn whether the party over there was winning used to be walking into it.
`run.watch_battle` / `run.stop_watching` open a read-only feed on the nearest fight within
`[ai] watch_radius`, which is deliberately WIDER than `join_radius`: you can see further
than you can reach, and looking costs nothing. **Two sources, one feed** — another
player's battle, or a creature-vs-creature **clash** (below) — both arriving as a
`battle.started` carrying `spectating: true` and no combatants.

**Every battle broadcast asks ONE audience funnel** (`audience_of` = fighters +
`BattleSlot::spectators`). That is the whole design: a watcher gains each new event type
the day it is added rather than the day somebody remembers to add them to its call site.
`gauge_update_msgs` had re-derived the party filter inline, and a watcher receiving
everything *except* the thing that moves reads as the fight having frozen. **`fighters_of`
is the separate, narrower list** — a watcher did not flee, did not clear the dungeon, and
earns no XP or loot, so `battle.ended` never reaches them (it carries somebody else's
haul); `battle.watch_ended` closes their screen instead, with a reason. They own no
combatant, so `handle_submit` refuses them on the same "Not a combatant." path an
impostor's action takes — there is no second spectator guard to keep in sync.

## Clashes, packs and factions

**A CLASH IS DERIVED FROM BLOWS, NEVER FROM PROXIMITY** (`CR-2`, `meld_world::Clash`).
Plenty of hostiles stand inside each other's reach without ever swinging, and a ⚔ over
each of those is noise a player learns to ignore in one dive — so `record_clashes` folds
in the hits a `step_creatures` pass actually landed. It lingers `[ai]
clash_linger_seconds` past its last blow, because creatures trade on a *cadence* and a
marker that blinked out between swings would drop the ⚔ (and any watcher) every
`skirmish_attack_interval`. Membership is by ENTITY ID so `prune_defeated` may compact
`monsters` underneath a live clash, and a clash of one is not a fight. It rides the
snapshot as `mob:<kind>:<faction>:clash` and gets an **HP bar that is NOT perk-gated** — a
clash resolves in seconds and "wait it out or step in" is undecidable from an unmarked
creature. A watched clash is anchored on a **body**, not a clash id (`clash:<anchor>`):
membership changes every few seconds, so an id would go stale under the watcher, while a
body is either still swinging or its fight is over.

**A PACK WAS NOTHING BUT PROXIMITY, AND PROXIMITY DECAYS** (`CR-11`). `encounter_class` said
`leader`/`minion` and nothing linked them, so what made a pack one encounter was only that
`group_around` reached `[ai] group_radius` from whoever you touched — while each member drew its
own wander destination inside its own `leash_radius` disc (**9.0, against a group radius of 6.5**).
Measured with nobody in the world: **10,128 bodies pulled at spawn, 5,583 two minutes later, and a
fifth of all leaders standing alone**. Members carry their pack's id now and roam a `pack_leash`
disc around their **leader's spawn point** — a fixed anchor, held under half of `group_radius` by
test, because the leader's own position drifting would drag the radius its minions are measured
against along with it. **The reason this went unseen is the lesson**: every pack test in the repo
ran on a freshly generated arena that had never been STEPPED. A world-gen assertion is not a
world assertion.

**AND A MIXED PACK WAS SPAWNED AT WAR WITH ITSELF.** `mixed_chance` makes some of the littles a
different *species*, and a species carries its own **faction** — which is the field `CR-2` reads to
decide who hunts whom. So **57% of packs (1,253 of 2,196)** held something hostile to their own
leader and ate themselves before any player arrived: of the leaders left alone after the anchor fix,
**42 of 48 had every pack member killed**, not wandered off. A pack runs with its leader
(`join_pack` hands the faction down) — species variety kept, hostility not. The undead rite already
had exactly this rule ("a rite's retinue is its own dead, whatever the local wildlife is"); it was
ordinary packs that never got it. Regrowth eroded them the same way, handing back a plain `standard`
loner, so `Fallen` carries the pack, the rank and the class.

⚠️ **AND MOST OF THE TURF WAR YOU COULD SEE WAS PACKS EATING THEMSELVES.** The two `CR-2`
clash tests stepped the world 0.2 s and expected a brawl — which worked because the first
one a stepped world produced was almost always a mixed pack murdering itself three units
from its own spawn. Real cross-faction clashes still happen everywhere (measured: the first
lands at ~2.6 s, since placement's group-radius spacing keeps hostile spawns apart on
purpose and they have to wander into each other), so the tests step until one appears rather
than staging one — hand-placing two hostile creatures would prove nothing about whether a
player ever meets one. If you are eyeballing how lively the world looks, expect fewer ⚔ than
before, and that is the bug being gone rather than the feature.

**LIKE DOES NOT FIGHT LIKE, AND A FACTION IS NOT A SPECIES** (`CR-13`). `HOSTILE_PAIRS` is an
allow-list of who dislikes whom, not "different means enemies" — `beast` and `construct`
simply ignore each other, which is what lets a mixed pack keep both identities. But a
creature's faction is handed DOWN: `become_boss` gives a rite's retinue the boss's lineage
and `join_pack` conscripts a minion, so faction is a property of the pack, never of the
kind. Measured across three seeded worlds: **all 15 species held more than one faction, and
every one of them held two that are hostile to each other** — a `thornback_boar` in a
construct-led pack would hunt an ordinary boar beside it. `creatures_at_odds` /
`battle_at_odds` check SPECIES first and unconditionally, and all four call sites (two
overworld, two in battle) go through them, because a pack that walks past each other outside
and then tears itself apart when the fight starts is the worst of both.
⚠️ `CR-11` made this worse before it made it better: handing the leader's faction down
unconditionally fixed the inside of a pack and widened the outside from two factions per
species to five. **Conscription is the exception now** — a minion keeps its own faction
unless it is genuinely at war with its leader. ⚠️ Which is exactly why the UNDEAD RITE
writes `faction = "undead"` on its retinue **explicitly** rather than leaving it to
`join_pack`: an ordinary pack is an alliance, but a rite is a RAISING, so it conscripts
unconditionally — including the species the hostility table happens not to mind. Relying on
the helper silently let living retainers into a rite. The one deliberate omission: a RISEN boar and
a living boar are the same species and so will not fight; adding `UNDEAD` as a carve-out is
a one-line change, in one place, if that reads wrong in play.

**A LOSING LEADER CALLS, AND THE CALL COSTS ITS TURN.** The reach is `pack_call_radius`,
deliberately far past a group radius — that is the whole value: a pack thinned by drift, by a turf
war, or by the party's opening turns gets its bodies back, and clearing the littles first stops
being a free line. Armed by EITHER reading of losing (HP under `pack_call_hp_fraction`, **or** no
living minions left), because a pack fight has two lines and covering one makes the call invisible
to whoever took the other. Once a fight, capped, and priced by the only thing a creature has to
spend — a free reinforcement is the pack's health written twice. **It is deliberately NOT an
authored ability**: an ordinary leader has no kit at all, and an ability's `weight` is read as its
RARITY elsewhere (`CN-7`'s rebuke picks the rarest), so a new low-weight row would silently change
what every boss that got it answers an interruption with. The engine only spends the turn and
reports `Event::Howled` — it has no overworld, exactly as it has no idea what a creature is
carrying (`Stolen`) — and arrivals come through `Battle::join`, the raid-merge door, built by the
one shared `meld_run::enemy_fighters` so a called creature is not a second, thinner kind of enemy.
⚠️ **`Battle::tick` never drained `pending_events`** — only `submit` did — so anything a
CREATURE's turn reported was silently dropped; the call is the first event to travel that path.

## Wounds

**A CREATURE'S WOUND PERSISTS, AND IT CLOSES** (`CR-2`). A skirmish it survived and a fight
a party fled from both leave it hurt, so softening something up and coming back for it is a
real play — and so is walking away from a fight you were losing knowing what it cost. Three
places used to leak the damage and every one of them was silent:

- A creature that survived a player's battle resumed roaming at FULL. The wound now rides
  back as a **fraction** (`Battle::combatant_health` keyed through
  `BattleSlot::monster_combatants`) rather than the raw battle number. The two are the same
  number today, but the fraction is what the rule IS — and it is what kept this honest while
  `encounter_party_scale` multiplied the pool, where writing 3000-of-13200 onto a 3000 HP
  creature left it untouched and writing the raw remainder killed it.
- `build_battle` built the enemy's **max** HP from its **current** hp, and `Fighter::new`
  sets `hp = max_hp` — so a creature at half entered the fight at "full" with half the pool.
  The damage was real (it died to less) and completely invisible: the bar read 100%, and an
  execute scaling with missing HP found none missing.
- On the overworld the HP bar was gated behind the Hunter's `intel >= 2`, so an ungeared
  party could not tell a creature at 20% from one at 100%.

**A wound is an EVENT the world is reporting, not intel a perk buys** — same argument as the
⚔ and the QUARRY plate, and `nameplates_wanted` holds all four to it. The perk still reads
the bar on untouched creatures, which is the 95% case where sizing one up matters.

`Arena::mend_creatures` closes it at `[ai] creature_regen_fraction_per_sec` of max per
second, making the opportunity **time-bound**: without it the world is strip-minable by
attrition (walk a ring, chip everything, come home to a map of half-dead things), which is
the opposite of a living world. It is **suspended while the creature is clashing or in a
battle** — nothing mends while it is still being hit, and the clash's own
`clash_linger_seconds` is exactly what covers the gap between one blow and the next.
Sub-1 HP is banked per creature (`regen_accum`), or the mechanic rounds to nothing on any
creature under a few hundred max HP — which is every creature in the on-ramp; and a creature
at full carries no debt forward, so a healthy stretch cannot bank a burst for the moment
something finally hits it.

## Markers and payouts

**A mob tag's markers are a SET.** `held`, `clash` and the per-viewer `quarry` all append
to the same tail, so `parse_mob_state` reads every trailing part. Reading only the first
meant a pinned creature that was also your quarry silently lost its QUARRY plate —
depending on which marker happened to be appended earlier, which looks like a rendering
glitch on the one creature you most care about seeing.

**A payout the player is never shown is a payout that did not happen.** Ground loot
(`cause: pickup:<kind>`) was auto-collected in silence, so a creature felled by another
creature that left something behind was indistinguishable from one that left nothing —
the only trace was a counter ticking off-screen. `net::payout_of` is the ONE place a
backpack-change `cause` is classified (`Chest` / `Harvest` / `Pickup`), because the three
inline `starts_with` checks it replaced were already subtly different from each other,
which is how a fourth payout gets added and greeted by none of the surfaces meant to greet
it. Bookkeeping (a spend, a craft, a death) is deliberately NOT a payout: a banner over
something the player just watched themselves do trains them to dismiss banners.

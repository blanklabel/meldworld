# Dungeons (Hand-Designed Sub-Spaces)

A **dungeon** is a hand-authored, multi-floor sub-space — the opposite pole from the infinite seeded overworld. As you roam the streaming overworld, a biome section can host a **dungeon entrance**; stepping up to it and choosing to descend drops your group into the dungeon's own space, laid out by a designer with **puzzles, stairs, traps, a boss, and treasure**. It is a **committed space**: no Town Portal reaches inside, so you leave only by walking to a **marked door** — the authored end-exit, or the entrance you came in by — or by **dying**. Every dungeon is a **per-entry-fresh** copy shared by the group that entered it (up to 4), so co-op parties each get their own run at the content.

**Source:** GDD.md §2.1 (the maze); CANON.md §D25 (dungeons), §D26 (dungeon mode, floor goals), §D6 (death/durability), §S (server-authoritative); ROADMAP WG-1. Design of record: [`../proposals/dungeons.md`](../proposals/dungeons.md).

**Related:** [world-generation.md](./world-generation.md) (the overworld the entrance sits in, distance→difficulty), [run-lifecycle.md](./run-lifecycle.md) (death ends the run the same way), [combat-atb.md](./combat-atb.md) (the boss fight runs on the ATB engine), [../interfaces/realtime-protocol/run-social.md](../interfaces/realtime-protocol/run-social.md) (`run.enter_dungeon`, `run.open_chest`).

> **Authored, not generated.** Seeded generation decides only *whether* a section hosts an entrance, *which* dungeon from the biome pool, and the *loot rolls*. The layout, puzzles, traps, boss, and treasure placements are fixed by the author and compiled into the binary behind a build-time **solvability gate** — a dungeon that has no route from entrance to exit fails the build, so every shipped dungeon is provably completable.

---

## Entrances

**Source:** CANON.md §D25; world-generation.md (per-section streaming).

- As the overworld streams, each **non-tutorial** section (the initial chain and every streamed section) is rolled once for an entrance: with probability `dungeon_spawn_chance` **[TUNABLE]** it hosts one, drawn from its biome's authored pool. A biome with no authored dungeons never spawns one. The tutorial (first-dive) world is entrance-free.
- The entrance is placed on the section's **guaranteed clear path** (a reachable, walkable spot) and streams to clients as a `entrance:<dungeon>` world entity.
- Rolls are **deterministic** in the section seed: the same world re-rolls the same entrances.

## Entry — collision-based, co-op, per-entry-fresh

**Source:** CANON.md §D25; proposals/dungeons.md §3–§4.

- Descent is **collision-based** — **walking into an entrance** descends, the same way touching a resource node harvests it. The client sends `run.enter_dungeon { entity_id }` on contact (a generous ~1.5-tile reach; `F` remains as an explicit fallback), deduped so it fires once per doorway. Because entry is decided **client-side**, only players who actually walk in descend — headless bots (which never run the client) are never pulled in, so the core loop is unaffected. The server rejects the descent (with an error) if the caller is already in a dungeon, in battle, or out of range.
- On entry, a **fresh subinstance** of the authored dungeon is created and **stamped** with a difficulty: `effective_distance(floor) = entry_distance + floor × dungeon_depth_level_step` **[TUNABLE]**, where `entry_distance` is the entrance's overworld floored distance. Everything inside (boss, traps, rolled loot) scales off this stamp — **never** the meaningless dungeon-local position; deeper floors are harder *and* richer.
- **Group entry:** every teammate gathered at the entrance (active, in the overworld, within `[ai] join_radius`) descends **together** into that one subinstance — a co-op group of up to 4. A dungeon already in progress is **not** joinable afterward.
- Each entering player's overworld avatar is **frozen at the entry position** while they are inside; it is restored there on exit (you return exactly where you came in).
- Because each entry mints a fresh copy, several groups (or the same group re-entering) each get their **own** dungeon with its own boss and treasure.

## The committed space — exits and Town Portal

**Source:** CANON.md §D25 (committed space), §D6.

- **No Town Portal inside a dungeon.** `run.begin_extraction` is rejected while you are in a dungeon. A delve's monsters never drop one.
- You leave only by:
  - the authored **end-exit** — stepping onto it returns you (and only you) to the overworld at your entry position; or
  - **the door you came in by** — the floor-0 entrance is also a way out (`at_exit`). Turning back is not a reward: you leave with exactly what you are carrying, and you have not extracted. It exists so that *losing the thread* stops being fatal in a space that refuses a Town Portal; or
  - **death** — a wipe ends the run exactly like an overworld death (see below).
- Both kinds of way out are **drawn** — each rides the floor snapshot as a `portal` prop. An exit a player cannot see is an exit that does not exist, and floor 0 always carries the entrance, so every floor a group can reach shows at least one marked way home.
- The entrance is **disarmed on arrival** (`Occupant::arrived_on`), so descending does not bounce you straight back out; it re-arms once you step off the cell.
- Moving **up/down among floors** (via stairs) is free; only *leaving* is gated.

## Traversal — movement, puzzles, stairs

**Source:** CANON.md §D25; proposals/dungeons.md §"Puzzle vocabulary".

- **Movement** inside a dungeon is scoped to the current floor: you slide along walls, and a **closed door/gate blocks** passage.
- **Puzzles** are emitters wired to barriers by a boolean `when` grammar. Reaching an emitter activates it, and any barrier whose condition then holds opens:
  - **Emitters:** `lever` (latches on), `plate` (pressed), `key` (`has_key`), `boss_dead` (the boss defeated).
  - **Barriers:** `door` / `gate`, opening when `when` holds and staying open. A `mover` is the one barrier that **shuts again**: it is open exactly while its `when` holds.
  - **Timers:** a `timer` is active for `ticks` world ticks after its `started_by` emitter fires, then stops. Only a `mover` may name one, so a timed way through is a door that drops when the clock runs out. Pressing the trigger again after the clock has run out **starts it again**, so a missed window can be retried. (The Sunken Vault's sluice is the first.)
  - **Grammar:** `all[…]`, `any[…]`, `not X`, `seq[…]` (in order), `count(n, […])` (N-of-M), plus atoms and `has_key(id)` / `boss_dead(id)`. `not` is refused on a door or gate (it would open at the start and never shut); it belongs on a mover.
  - Ordered/`all` plate gates enable **co-op puzzles** — e.g. a gate needing bodies on several plates.
  - **No mover can strand anyone.** The validator proves an exit is reachable from every reachable cell with every mover shut, and a hero standing on a mover when it shuts can always walk off it: the cell you are standing in never blocks your own step.
- **Stairs** join floors: stepping onto a stair endpoint transitions you to its paired endpoint on the neighbouring floor. Stairs are the only way to change floor.

## Traps

**Source:** CANON.md §D25; proposals/dungeons.md §5.

- Every trap starts **armed**. Stepping onto an armed trap's cell **fires it**, dealing HP damage to the stepping player's party: `dungeon_trap_damage` **[TUNABLE]** base, scaled up by the floor's `effective_distance`. Firing does not disarm it (a persistent hazard); it fires again on re-entering the cell.
- A trap fires only when you **enter** its cell, not while you linger on it.
- **Disarmable** traps (authored flag) can be neutralised via a **Dex check the Shifter is far better at**: `p = dex / dex_divisor (+ shifter_bonus)`, clamped; on success the trap is inert, on **failure it springs**. A non-disarmable trap can't be disarmed — you route around it. The player verb is `run.disarm_trap`, aimed at a trap within `interaction_radius_tiles`; the check uses the nimblest hero still standing, and each attempt is a fresh roll.
- A trap that reduces the party to 0 HP is a **death** (below).

## Boss combat

**Source:** CANON.md §D25; combat-atb.md.

- Entering the **boss's cell** starts a boss fight (once, until the boss is dead) through the normal ATB battle engine. The boss is an **FS-4 named boss** whose combat stats are scaled to the dungeon's stamped `effective_distance`.
- Everything in a dungeon group fights on **one side**: a body at odds with the group's first takes that one's faction, so a mixed roster never fights itself.
- **Victory** marks the boss dead (`boss_dead(id)` becomes true — which can unlock a gated chest) and returns the survivors to the dungeon.
- **Defeat** (a wipe) ends the run in **death** (below).

## Treasure

**Source:** CANON.md §D25; proposals/dungeons.md §6; economy.md (chest loot S2).

- A dungeon chest is looted with `run.open_chest { entity_id }` while standing by it, **once**, and only if its `when` condition holds — most vaults are gated on `boss_dead`, so **you loot the vault by first killing the boss**.
- Contents are **rolled** (material + chits + gear, scaled to the stamped `effective_distance`, richer than an open-world chest) and/or **authored** (fixed designer contents). A rolled chest is drawn from the descent's seed, the chest and the player, so each player and each descent gets their own, in every dungeon. `[loot] party_gear_share` of rolled gear is for a class in the player's party, and the rest for any class. The reward banks into the run **backpack** (`run.backpack_update`) — extract it to keep it, lose it on death like any other haul.

## Death & exit

**Source:** CANON.md §D25, §D6; run-lifecycle.md.

- **Death in a dungeon** (a trap wipe or a lost boss fight) ends the run identically to an overworld death: `run.member_result { died }`, the backpack forfeited, the death-durability sink applied. The player is dropped from the dungeon; if the dungeon empties, it is discarded.
- **Clearing the dungeon** (reaching the end-exit) returns you to the overworld at your entry position, carrying whatever you looted — you have **not** extracted, so you still have to make it home or die.

## Wire surface

**Source:** CANON.md §I, §S; interfaces/realtime-protocol.

- **C2S:** `run.enter_dungeon { entity_id }` (deliberate descent), `run.open_chest { entity_id }` (also loots dungeon chests), `movement.move_intent` (scoped to the dungeon while inside).
- **S2C:** an in-dungeon player's `world.snapshot` is scoped to their dungeon floor — the floor is mapped onto existing entity tags (walls/closed doors as obstacles, the exit as a portal, chest/boss as their usual tags).
- **S2C:** `world.dungeon_scene { active, theme, floor, width, height }` — the client's cue to re-skin the whole environment as a **secluded, themed space** rather than the open overworld. Sent on descent and on every floor change (`active = true`, with the floor's biome `theme` + grid bounds), and once on exit/death (`active = false`). It is **purely presentational**: the authoritative playable floor is still the `snapshot` walls. Given the theme + bounds, the client (client-side only) swaps the ground/sky mood and rings the play area with a dense, collision-free biome enclosure — for a `forest` dungeon, a Guardia-Forest-style canopy: low shrubs at the clearing rim (so the hero stays visible) rising to towering trees that fill the frame, so no overworld shows through. It is emitted only on a transition (diffed against the last-sent scene), never every tick.

## Client rendering — the secluded space

**Source:** ROADMAP WG-1/DG-6b; presentation only (no gameplay rides on it).

Driven by `world.dungeon_scene`, the client renders an in-dungeon floor as an enclosed, themed space you explore room-by-room — a **Dragon-Quest-style dungeon**, not the open overworld:

- **Tight camera.** Inside a dungeon the follow camera pulls in **close and steeper** (a tight rig, distinct from the pulled-back overworld survey) so you see only the room/corridor around you and must move to reveal what's around the corner — the sense of exploration. Close fog seals the far view. (Overworld framing is unchanged.)
- **Interior maze walls** (the `dungeon_wall`/`dungeon_door` obstacle cells) render as **solid, tile-filling wall blocks wearing a tiling cobblestone-masonry texture** — a full cube slightly over-sized so adjacent wall cells merge into one continuous fitted-stone wall (a floor reads as enclosed rooms + corridors, not scattered rocks). The masonry is tinted per biome (mossy for `forest`/`mire`, sandstone for `desert`, basalt for `ashfall`, ice-rimed for `tundra`); doors are shorter, browner blocks (a legible opening). The tight camera keeps the hero visible over the near walls.
- **Floor** is the overworld biome ground tile showing through (sand in a desert dungeon, mossy stone in a mire, etc.), dimmed by the dungeon light — the same seamless per-biome ground art the overworld uses, so a desert dungeon stands on sand without any extra floor mesh.
- **Enclosure:** beyond the walls, the play area is ringed by a deep, collision-free biome belt whose prop height ramps with distance — a low rim rising to a tall backdrop (a forest canopy / boulder ridge) — so the overworld never shows through an opening, even if you glance out.
- **Mood:** the sky/light dim to a themed, enclosed half-light; overworld terraces and biome-edge cliff/treeline framing are hidden while underground and restored on exit.
- **The boss** (a `mob:<boss-key>:hostile` cell whose sprite is an authored named boss, e.g. `hollowbishop`) renders as an **animated, camera-facing `CharSprite`** — its 8-direction idle/walk frames driven by `animate_chars`, looming larger than a hero — not the single frozen billboard the fallback creatures use. Regular single-art creatures keep the billboard. When the authored sprite is one of the ten named bosses ([`meld_proto::bosses`](../../shared/meld-proto/src/bosses.rs)) the cell also carries the `:boss:<key>` token the overworld uses, so it wears its **title** on a name plate down here too; bespoke art that is not a named boss stays untitled rather than being labelled a guess.

## Delves — long dungeons built to be run again

A dungeon file may declare `delve = true` (DG-11). A delve is still a hand-authored dungeon with the rules above, plus:

- **Never placed in the world.** It is left out of every biome's pool. It is reached from the Last City (see Dungeon mode below). The development switches still work: `MELD_DELVE=<name>` starts a dive inside it with a full test party, and `MELD_DUNGEON=<name>` loads it from any entrance.
- **Each floor states its own `biome` and monster `levels = [low, high]`.** The creatures, bosses, gathering materials and scenery come from that biome. Each creature's level is drawn from the range; a boss takes the top of it. Chests and traps scale off the middle.
- **Fights pay by level.** Experience, chits, materials and gear are worked out from the monsters fought, not from where the entrance stood.
- **A delve's packs move** (DG-19). Each wanders within `delve_pack_leash_tiles` of its spawn cell, stands a while (`delve_pack_rest_ticks`), and wanders again. It sees a player within `delve_pack_sight_tiles` with open floor between, and then runs them down at `delve_pack_chase_speed` (a hero walking away on open floor outruns it), giving up past `delve_pack_chase_leash_tiles` from home. A Phoenix Guard or Iron Hull in the party shrinks that sight as it shrinks an overworld creature's aggro radius. Nothing walks through a wall or a shut door.
- **A pack's fight starts when it reaches you** (`delve_pack_touch_tiles`, never through a wall), checked every tick. Whose back it was decides how it opens, read off the way the party and the pack last moved, as in the open world: one that came up **behind** the party **ambushes** it (the creatures open on full gauges), unless a Rift Knight is in it; the party coming up behind a pack is a **surprise** (the party opens on full gauges), and so is walking into one a Psyker has pinned; anything else, face to face, rolls as usual. (DG-38: it used to be "a pack that reached you by chasing ambushes you", and a delve pack chases whatever it sees, so every fight down here opened with the creatures acting first.) A player in a fight, or in the grace period after one, is neither seen nor touched, and a pack in a fight holds still. A pack that gets up again starts at its spawn cell.
- **A boss counts towards the unlocks a champion earns** (`DG-23`), in any dungeon: beating one earns the Rift Knight, and beating one of undead lineage (the choirmother, sepulcher, hollowbishop or miredrowned, any of which The Underfold may draw) also earns the Phoenix Guard, each once the account holds its third party slot. Every class can be unlocked in dungeon mode.
- **A dungeon fight counts toward the Bounty Board's hunts** (`DG-24`), as a fight in the wild does. Every monster in a won fight counts by its own kind and encounter class, including the extra monsters a co-op group adds, since the party fought them too. A **boss** is built as a Gatekeeper and counts as one, so beating any dungeon boss finishes *Unseat the Keeper*; it also counts as clearing a dungeon, which a won pack does not. In a delve this makes the forest, desert and mire kill hunts, *The Vaults Below* and *Unseat the Keeper* finishable; the depth hunts and the elite hunt are not, since a delve has no depth and no elites.
- **A boss does not move.** Its fight starts from two cells off (`[worldgen] delve_fight_reach`), never through a wall, and holds off during the grace period after a battle. It starts the moment that ends if someone is still standing there.
- **One boss, one fight.** A player who walks up to a boss or pack another is already fighting does not start a second battle; they join it with `run.join_battle`, from within `[ai] join_radius` of someone fighting on the same floor of the same delve. Nobody outside the delve can join.
- **A boss puts a trial to the party and has a room of its own** (`FS-4`). Its fight opens a timed test the party answers or pays for, unless it is `wasting`. A delve's file may draw a room for each boss as `[arena.<boss>]` (`@` the boss, `#` a wall), raised round it wherever the draw stands it; one that shuts off any ground or does not fit a floor the boss may be drawn to is refused. See [`boss-trials.md`](../proposals/boss-trials.md).
- **A player is sent the stretch of floor round the party**, `delve_view_tiles` either way of any member, not the whole floor; the floor plan remembers the walls, stairs and doors it has passed.
- **Co-op grows the fight, not the pay.** Each player past the first adds `delve_coop_foes_per_player` monsters to every group (up to `delve_coop_max_foes`), and a boss, being one body, gains `delve_coop_boss_hp_per_player` of the health it was drawn with, as each joins its fight and once for each. A group does not grow for someone who joins it late. What each hero is paid, and the loot rolled, are those of the group as drawn. This is the delve's own rule: `encounter_party_scale` stays retired everywhere else.
- **A group is on the map as the group it is.** Every monster of a `spawn * <count>` is drawn, the strongest where the group stands and the rest a step off it, and all of them fight. In The Underfold each is two or three, spread across floors of 121 by 85 with passages seven cells wide, wide enough for a full co-op table to walk abreast.
- **`chests = n` / `nodes = n` on a floor** make a different `n` of the drawn spots turn up on each descent.
- **Gathering nodes** (`node` in the legend) give units into the backpack the same way overworld nodes do.
- **Map shorthand:** `spawn * <count>`, `chest *` and `node *` make a new object at every cell bearing the symbol.
- **`xp_percent` on a floor** scales what its fights pay. Floors are ten monster levels apart, so at normal pay a party falls further behind with each; the percentages are set so that beating everything on a floor once takes four heroes about ten levels further (level 10 by floor one's stair, 100 at the bottom).
- **Beaten packs get up again** after `[worldgen] delve_respawn_secs`, though never within `delve_respawn_clear_tiles` of a player. Bosses stay down, as does anything a door is waiting on.
- **Fog of war** (DG-20). A hero sees `[worldgen] delve_sight_tiles` cells round itself, never through stone or a shut door; an Explorer's lantern adds `delve_lantern_sight_mult` cells per unit of brightness over the base lantern (one at level 1, climbing with level), and a dark floor sees only its own `dungeon_dark_sight` plus the lantern. Everything any of the group has seen stays **explored** for all of it. The party is sent the layout it has explored (walls, doors, stairs, ways out) and what stands on the floor (creatures, chests, nodes, traps, a boss) **only while one of it can see that cell now**: a server-side cull, as on a dark floor. The snapshot carries the fog round the player (`fog`: never seen, explored, in sight), and the client draws unexplored floor black and explored floor out of sight dimmed.
- **The corner map becomes a floor plan:** walls, doors, stairs and ways out, filled in as the party walks and remembered floor by floor. Monsters, chests and nodes appear on it under the same Explorer map tiers as the overworld map.
- **Walls are drawn low**, so a wide passage does not hide the party behind the wall in front of it.
- **A delve is its group's own (DG-40).** A run that starts in a delve gets a world of its own with no overworld in it, so two groups who name one seed get the same floors and never meet, queue or share chat. It is not listed, saved or restored, and goes when its last player leaves.
- **The floor is level and bare.** None of the world above reaches into a delve: no hills or water, no trees, grass, rocks, clouds, skyline or weather. Heroes and creatures are drawn smaller than outdoors, to the scale of the passages.
- **Nobody stands in a wall.** A hero keeps its own width from the stone (`meld_proto::delve`, shared by the server and the client's prediction), is eased into a doorway met off-centre, and the rest of the party walks in file where the leader walked.

### Class perks in a delve

**Source:** `CL-4`. Every class earns at least one perk that does something on a delve floor. Each perk says where it works: **in a delve**, **in the world**, or **everywhere**. The list is `meld_proto::perks`; the class cards read it, and a test fails if a class has nothing that works in a delve. The levels each perk is earned at are `[perks]` tunables.

- **Explorer** (everywhere): the lantern widens the party's sight on a delve floor, and the map is the floor plan.
- **Hunter**: in a delve, each pack's plate says **how many** stand in it and **which kinds**, and a boss's plate says what it is **weak to**, worst first. In the world it reads a creature's level, then its HP. Threat sense (flagging dangerous creatures from further off) works in the world.
- **Shifter** (in a delve): senses **armed traps** nearby; senses the **stairs, pads and ways out** within `shifter_way_radius_*` cells, which go on the floor plan as explored before anyone has walked there; and can tell whether an **unopened chest holds gear and how rare**. The read is the opening the chest will make for that player, so it is exact. Sensing dungeon entrances works in the world.
- **Psyker** (everywhere): pins a creature or a **delve pack** where it stands, within its hold radius and in sight. A pinned pack does not move, chase or wander until the pin runs out, and walking into it opens the fight as a **surprise**. The cooldown and the number of pins held are the overworld's. Mind Link works in the world.
- **Resonant** (everywhere): regenerates its own HP between fights.
- **Smithwright** and **Keeper** (everywhere): a field forge or alembic **can be raised on a delve floor**, at the hero's place on it, and anyone in the delve uses it as in the world. It stays on that floor, is drawn only there, and goes with the delve when the run ends; it is never saved with a world. Moving or a fight starting stops the setup channel. The Keeper's gathering bonus works on delve nodes and its still's regen field reaches whoever stands near it on the floor. Ore and reagent sense work in the world.
- **Phoenix Guard** and **Iron Hull** (everywhere): packs see the party from a shorter range. An Iron Hull also **hears** packs within `iron_hull_hear_radius_*` cells: they are sent and drawn even out of sight and behind walls.
- **Rift Knight** (everywhere): **never ambushed**. A pack or creature that runs the party down opens an ordinary rolled fight instead. Its ledge-drop perk is gone (there are no ledges since terraced verticality was retired); pulling in ground loot works in the world.

**The Underfold** (`content/delve/underfold.dungeon.toml`): ten floors, levels 1-10 down to 91-100, a boss on floors 2, 4, 6, 8 and 10 with an exit beyond each, and at least two routes through every floor. **Each run draws its floors** (CANON D27, `meld_dungeon::draw`): the first floor and the last stay where they are, and between them boss floors trade places with boss floors and the rest with the rest. Monster levels belong to the depth, and climb across each floor from where the party arrives (the entrance, or a stair down from above) to the fight furthest from it: the nearest pack is at the bottom of the floor's range and the furthest at its top (DG-38; they used to be drawn evenly, which put level-8 packs at the door of the first floor). The XP a depth pays belongs to it too: a smaller floor pays more for each monster. Every floor without a boss draws an escape clock (the fastest walk to the way on times `delve_escape_walk_mult`, plus `delve_escape_secs_per_pack` a pack), a level gate (`delve_reach_level_share` of the way through the floor's levels), a hold against waves of its own packs (`delve_survive_*`, see Floor goals), a clear, or no goal at all.

**The Sunken Garden** (`content/delve/sunken_garden.dungeon.toml`, `DG-21`) is the first delve a player goes down, built so a lone level-1 Explorer can clear its early floors and leave with a party:

- **Floor 1** (levels 1-2) and **floor 2** (2-5) meet a lone hero one or two creatures at a time. Floor 2 holds a small boss (`hp_percent` sizes it against an ordinary boss of its level), with an exit beyond it.
- **Floor 3** (5-9) holds its way on shut until a hero is level 10 (`reach_level`), the bar that earns the second party slot. An exit stands beside its stair, and taking it earns the Hunter.
- **Floor 4** (10-14) ends on a boss that strikes as hard as an ordinary boss of its level, with its health cut (`hp_percent`), and **asks for a healer** (`DG-22`). It is authored `wasting = true`, which adds a **Wasting Bite** to that one boss: the bitten hero loses `[battle] wasting_dot_fraction` of its max HP each turn until **another hero heals it**. No heal a hero gives itself closes the wound, potions included (a Venom cure such as a Panacea does), and it drains faster than an Explorer can mend. Played 60 times over with no potions, a lone level 10-12 hero never wins, an Explorer and a Hunter win fewer than one in ten (nobody can tend the Explorer), and an Explorer and a Resonant win nine in ten or more, on auto-battle included. A lone hero who goes down there therefore wipes, and the wipe earns the Resonant (`PartyWipe`); the exit on floor 3 is the way home for one who would rather not. Any healer answers it, so finishing the delve still never waits on a wipe.
- Floors 1-2 pay `xp_percent` under 100, so level 10 arrives on floor 3 rather than before the first boss.

## Dungeon mode — the first release

**Source:** CANON.md §D26 (release order, floor goals), §D22 (Run Level), §D6 (death). **Status:** the entrance (`DG-12`), floor goals (`DG-13`), the locked world-mode entrance (`DG-16`) and the first delve (`DG-21`) are built.

The game ships first as **dungeon mode**: a run is an expedition down a delve's floors, set out on from the Last City. The persistent overworld is **world mode**, a later release.

### Setting out and coming home

- **The Last City has a mouth for each delve**: **The Sunken Garden** ("the first delve: earn your party here") and **The Underfold** ("ten floors, deeper and harder"), districts on the travel column that the player walks to and enters with `[E]`. Entering starts a delve run for the player's party. `[ENTER]` anywhere in town, and the city's Delve button, go down the delve the account is steered to: the Sunken Garden until it is finished, then the Underfold. `run.enter_maze` and `lobby.create` carry the delve's name (`delve`); a dive naming none, or naming something that is not a delve, goes down the gentlest.
- **The Sunken Garden is the way in** (`DG-21`). An account has finished it once it owns the second slot and the Hunter (`meld_proto::delves::first_delve_done`). The Resonant needs a wipe, so it is not part of finishing: a lone hero who never loses would otherwise be held in the garden for good. Until then:
  - On login the client goes straight down it instead of stopping in town. This happens once per launch; a player who comes home part-way is left in town, to field the Hunter they just earned, for instance.
  - The server sends every dungeon-mode dive down it, whatever delve was asked for, if anyone in the party has not finished it. A veteran who brings a new player along goes down the garden with them.
  - The Underfold's mouth does not open, and says why. A co-op lobby is always a dungeon-mode lobby while world mode is locked, and takes its whole group down one delve together. Exactly the group goes in: a dungeon-mode run sets out from a shared world's hub, and nobody else standing there is swept along.
- **Every hero starts the run at level 1** and levels inside it (D22). Levels do not carry from one run to the next.
- **A way home is an extraction.** Stepping onto any way out of a delve, an authored exit or the entrance on the first floor, returns the party to the Last City and banks the backpack, exactly as any extraction does.
- **A party wipe ends the run** and the backpack is lost, as any death (D6).
- **World mode's entrance is in town too, shown and locked.** **The Threshold**, the barred archway to the north ("world mode: not open yet"), names what it leads to and says it is not open yet; pressing `[E]` on it does nothing but say so and point at The Underfold. Nothing in town starts a world-mode run: not the Threshold, not `[ENTER]`, not a co-op lobby, and not `[T]`, since the guided practice dive is a world-mode run and is locked with it. World mode stays reachable for development: `MELD_AUTOPLAY` still dives into the world, and the server still accepts a world dive (`qa/` and `mcp/` drive it).

### Floor goals

Each delve floor declares the **goal** that opens its **way on**: its stair down, and any exit beyond it. Until the goal is met the way on is shut, and the floor says what it is waiting for.

- **Beat the boss** (`beat_boss`). The floor's named boss must be defeated. The Underfold's boss floors (2, 4, 6, 8, 10) declare it; their doors held by `boss_dead` are gone. The content gate refuses `beat_boss` on a floor with no boss, or where a boss stands only beyond the way on.
- **Beat the clock** (`time_limit`, seconds authored per floor). The clock starts the first time any member of the party sets foot on the floor and stops the moment any member reaches its way on. Fights along the way are optional: it is a race. **If the clock runs out it is a TPK**: every hero falls, the run ends as a party wipe does, the backpack is lost, and every per-fall cost (the durability tax, the ephemeral burn) is charged for every hero. The clock runs on world ticks, never wall-clock, so it is the same for every player and replayable, and it **keeps running during battles**. In a co-op group the clock is **shared**: one countdown for everyone, started when the first member sets foot on the floor. A party that reaches the way on in time is safe; any party still on the floor when it runs out is TPK'd. The time left is on screen for the whole floor.
- **Reach a level** (`reach_level`, level `L` authored per floor). The way on opens once **one hero in the party** is at least level `L` (DG-36, owner decision 2026-12-21; it used to ask every hero, which let one fallen hero who stopped earning XP lock a party on the floor). Until then the hero nearest `L`, and by how much, is on screen. **Each party is judged on its own**: in a co-op group, a party with a hero at `L` may go on while any party without one is left behind. A party may therefore leave its allies and finish the dungeon without them.
- **Clear** (`clear = true`, DG-36). The way on opens once every pack on the floor (every level of it, DG-35) is beaten. A pack beaten on a clear floor never gets back up (`delve_respawn_secs` does not apply), so the floor empties as the party works through it. The packs still standing are on screen. The content gate refuses a clear on a floor with no packs, and a clear with a hold, whose waves stand beaten packs back up. Server-side: `DungeonInstance::packs_left`.
- **Survive** (`survive`, seconds per floor, DG-32). The floor sends **waves of its own packs** at the party and the way on opens when the hold runs out. The clock is the same shared one a time limit uses: it starts the first time any member sets foot on the floor and keeps running through fights. The first wave comes as it starts and another every `[worldgen] delve_survive_wave_secs`: the `delve_survive_wave_packs` packs that can walk to the party soonest, standing ones first, then beaten ones, which get back up at their spawn for it (never within `delve_respawn_clear_tiles` of a player). A pack sent in a wave walks the maze to the nearest player on its floor from anywhere, through any distance, and keeps coming until it reaches them or the floor is held; while every player on the floor is in a fight, it waits. Running out is not a loss here: a party that is still standing when the hold ends has held, and the packs it was sent go home. Dying to a wave is an ordinary party wipe. The content gate refuses a hold on a floor with no packs, and a floor with both `survive` and `time_limit`, which would share one clock. Server-side: `DungeonInstance::send_waves`.

A party in a fight when the clock runs out falls where it stands in that fight: alone, it loses the fight on the spot; beside allies, the fight goes on without it and the TPK lands when it ends. Each hero's fall is counted once, by the fight. A party that arrives on a floor after its clock has run out is TPK'd on arrival.

The goals and their progress reach the client on `world.floor_goal`, and the dive screen's goal line names them: what is still to do, which heroes are short of the level and by how much, and the time left.

A floor may declare **more than one goal**, and then all of them must hold. Only a combination that can be met is allowed: the content gate refuses one it can show cannot be (a time limit shorter than the walk to the way on, say). A floor with no goal declared is open, as every floor is today.

### The Underfold: a drawn delve

CANON D27. **The Underfold** replaces the Long Stair's name (content key `underfold`, `MELD_DELVE=underfold`). The Stabilizers hold only the surface; below it the planes still fold and slide, so no two descents meet the same floors in the same order.

- **The run seed draws the floors.** Which authored floor stands at each depth, and what goal it carries, are drawn from the run seed, never a global RNG, so a run is replayable and every member of a co-op group meets the same Underfold. With `MELD_SEED` pinned the Nth descent of a fresh process draws the same Underfold; unpinned, the clock goes into each descent's seed. Each descent logs that seed, and `MELD_DELVE_SEED=<n>` draws it again. The first floor (with the entrance) and the last (the final boss) stay where they are; between them boss floors trade places with boss floors and the rest with the rest, so a boss still stands every other depth.
- **Depth sets the monsters' levels; the floor sets the place.** A floor's monster levels come from the depth it was drawn to, with the same ten-levels-a-depth climb as before. Its map, biome, routes, chests and nodes come with the floor.
- **Boss floors are about beating the boss.** A boss floor is drawn like any other, but its goal is always `beat_boss`.
- **Which boss stands there is drawn too, and the harder ones only deeper** (DG-34). The delve's `boss_tiers` lists named bosses easiest tier first; the Underfold's follow the boss registry's own order (`meld_proto::bosses`). Counting its boss floors from the top, a tier's bosses may stand on the boss floor of their own rank or the next one down: never shallower, so a harder boss is only met deeper, and never further down, so the deep floors do not draw the easiest. Past the last tier, the last two stay open. No boss is met twice in a run, and the last floor keeps the boss authored on it. The boss's level still comes from the depth; the tier decides its kit, lineage and title. The content gate refuses `boss_tiers` on a delve that is not drawn, an empty tier, or a boss in two tiers.
- **A middle boss is a few creatures of its level, not a gatekeeper** (DG-28). The Underfold's boss floors above the last stand their boss at `hp_percent = 18`, about four creatures of its level against the overworld gatekeeper's 22. Played with a party of four at the floor's arrival level (`mcp/`, no gear, kit policy): at full size no boss above the last could be finished; at 25% a boss that mends a share of itself (Choirmother's Hymn, 20% every 16 s) stalls the party; at 18% 20 of 26 boss fights were won, and the losses were Pyrewarden (both fights at depth 4, one of two at depth 6), Gloamhound and Sepulcher (one each). Wearing gear of its depth (`gear_tier`), the party beat Gloamhound, Sepulcher and Pyrewarden at depth 6, and Pyrewarden at depth 4 one time in two. The last boss keeps its full size. `a_delve_boss_is_a_few_creatures_of_its_level` holds the band.
- **Dread can be bought off** (DG-28). Choirmother's Choir of the Lost dreads the whole party, dread holds until cured, and her kit lands only Mind blows, which never shake it, so a party without the Resonant's Sanctuary (level 35) could not finish her at any size. The **Clarity Draught** (lifts dread, rage and confusion) is on the Apothecary's shelf and in `delve_shop_stock`, at `price_clarity_draught`. `a_delver_can_buy_what_lifts_dread` holds both. With two draughts a hero, a level-51 party beat her at depth 6 both times; her Mournful Hymn heals 20% every 16 s, so it now waits until she is below half health, like every other boss heal. At depth 4 a level-40 party then beats her; a level-31 party, nine levels under her, still cannot once she is below half.
- **Every other floor draws its goal:**
  - **Escape**: D26's `time_limit` race, unchanged. Reach the way on before the clock runs out, or the party is lost.
  - **Reach a level**: D26's `reach_level`, opened by one hero at the level (DG-36).
  - **Survive**: hold out against waves of the floor's own packs until the way on opens (DG-32). The hold is as many waves as it takes to send `delve_survive_pack_share` of the floor's packs, `delve_survive_wave_packs` a wave: 15% of a 58-pack floor is nine packs, five waves, 7:30.
  - **Clear** (DG-36): beat every pack on the floor (`clear = true`). On a clear floor a beaten pack stays down, so the count only falls; the way on opens at zero, and the packs still standing are on screen.
  - **No goal** (DG-36): just a floor. Its way on is open from the start.
- **A drawn goal's number is derived, not authored.** The time limit comes from the floor's walk to its way on plus an allowance for fighting; the level target comes from the monster levels of the depth the floor was drawn to; the hold from the floor's pack count. Each of the five is drawn equally often; a floor with no packs that draws a hold or a clear takes an escape clock instead. A new floor needs no goal numbers written for it.
- **Shop floors** stand between floors (DG-33): a safe stop with no goal, no monsters and a vendor. The Underfold authors one shop floor (`shop = true`, a `vendor` object); it is no depth of its own, and each run stands `delve_shop_floors` copies of it in gaps between floors that the run seed picks (never before the first floor or after the last, never two in a row). Reaching one rests nobody for free: the vendor keeps an **inn** (DG-36, owner decision 2026-12-21), the first row of its counter, which rests the party for chits carried this dive: every hero back to full HP, the fallen raised, afflictions lifted. It costs `delve_inn_chits_per_level` times the deepest monster level on the floor above (300 chits after the first floor, about six fights' pay there), as often as the party pays for it. The vendor also sells `delve_shop_stock` (the Apothecary's shelf plus the Waking Salt, and no Town Portal, which is refused inside a dungeon) for the **chits carried this dive**, so spending them here takes them out of the risk of dying, and what is bought is at risk instead. Prices are the town price times `1 + delve_shop_markup_per_depth` per floor above the shop: 1.5x after the second floor, 3x after the eighth. A vendor stands only on a shop floor, and a shop floor holds no spawns, bosses or goals (the validator refuses all three). `MELD_DELVE_FLOOR=shop` (or a floor index) starts a `MELD_DELVE` party there.
- **A floor may be several levels** (DG-35): a small dungeon of its own, its levels joined by stairs. Content marks each lower level `continues = true`. The draw moves the whole floor as one, every level takes the depth's monster levels, and the XP the depth pays is shared across all of them by monster count. **The goal is judged at the last level**: only its stair down is the way on, the upper levels' stairs are always open, and the HUD names the place as "Floor 3, level 1 of 3" with the floor's goal beside it. An **escape clock runs across every level**: it starts on whichever level a party first stands, it allows for the walk through all of them, and a party still on any level of the floor when it runs out is lost. A **hold** starts only on the last level, where its waves are. The validator refuses a level that continues nothing (the first grid, a shop, or the grid after a shop) and a goal or boss on any level but the last. The Underfold's desert floor (levels 21-30) is three levels: the first of its old map, a gallery and a crossroads.
- **Beating a floor pays** (DG-36, owner decision 2026-12-21). The first time a party goes down from a floor's last level, every standing hero banks `delve_floor_clear_levels` of their next level (a fallen hero banks nothing, as in a fight). On an **escape** floor the payout scales with the clock left: `delve_floor_clear_escape_floor` of it for a party that made the way on as the clock ran out, rising to all of it for one that left at once, so the faster a party is out, the more the floor pays. Shop floors pay nothing. Server-side: `DungeonInstance::clears_floor`, `WorldActor::pay_floor_clear`.
- **The Sunken Garden is not drawn.** Its floors and goals stay authored, because its floor-3 `reach_level` is how a new account earns party slot 2.

Building order, one PR each: this design; the rename; seeded floor order and goals (escape and reach a level); the survive goal; shop floors; depth-gated bosses (built, DG-34); multi-level floors (built, DG-35).


## Tunables

`[worldgen]`: `dungeon_spawn_chance`, `dungeon_depth_level_step`, `dungeon_trap_damage`, `delve_respawn_secs`, `delve_respawn_clear_tiles`, `delve_fight_reach`, `delve_pack_wander_speed`, `delve_pack_chase_speed`, `delve_pack_leash_tiles`, `delve_pack_chase_leash_tiles`, `delve_pack_sight_tiles`, `delve_pack_rest_ticks`, `delve_pack_touch_tiles`, `delve_view_tiles`, `delve_sight_tiles`, `delve_lantern_sight_mult`, `delve_coop_foes_per_player`, `delve_coop_max_foes`, `delve_coop_boss_hp_per_player`, `floor_goal_sync_ticks`, `delve_escape_walk_mult`, `delve_escape_secs_per_pack`, `delve_reach_level_share`, `delve_survive_wave_secs`, `delve_survive_wave_packs`, `delve_survive_pack_share`, `delve_shop_floors`, `delve_shop_stock`, `delve_shop_markup_per_depth`, `delve_inn_chits_per_level`, `delve_floor_clear_levels`, `delve_floor_clear_escape_floor`. `[consumable]`: `price_waking_salt` (the delve shop's Waking Salt), `price_clarity_draught` (DG-28). `[perks]`: the class perks above, including `shifter_way_sense_at`, `shifter_way_radius_base`/`_per_level`, `iron_hull_hear_radius_base`/`_per_level` and `rift_knight_unambushed_at`. `[ai]`: `join_radius` (group entry). `[world]`: `interaction_radius_tiles` (entrance/chest reach). Boss scaling reuses `[world_scaling]` + `[encounters]` (Gatekeeper multipliers); disarm reuses a Dex-check tunable.

## Edge cases

- **Empty biome pool:** a biome with no authored dungeon never spawns an entrance — no error, just no dungeon there.
- **Latecomers:** a teammate who arrives at the entrance *after* the group descended cannot join that copy (per-entry-fresh, not-joinable-in-progress). They may start their own fresh copy.
- **Unsolvable content is impossible to ship:** the build-time solvability gate rejects any dungeon with no entrance→exit route, so a committed space is never a dead end by construction.
- **Boss already dead:** re-entering the boss cell after victory does not restart the fight; the gated chest stays unlocked.
- **Difficulty is position-independent inside:** two dungeons entered at the same overworld distance scale identically regardless of their internal layout size, because everything reads the stamped `effective_distance`.

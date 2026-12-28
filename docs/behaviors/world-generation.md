# World Generation

Meldworld's overworld is an infinite radial plane expanding outward from the Center Hub. Every `MazeInstance` generates its own copy of the world from a per-instance seed: terrain, monster placement, chest placement, chokepoints, Gatekeeper arenas, and extraction portals are all deterministic functions of `(instance seed, chunk coordinates)`. Difficulty, monster level, and loot rarity are pure functions of `distance` — the Euclidean distance from the world origin (Center Hub) in tile units, **floored to an integer for all threshold checks**. This file specifies generation determinism, the scaling formulas, biome banding, chunk streaming, chokepoint and Gatekeeper guarantees, extraction portal placement, loot banding, and infinite scaling past the final curated hub.

**Source:** GDD.md §3, §8; CANON.md §B (Distance → difficulty, Hubs & run levels, Biome bands), §D15, §G (MazeInstance, Chunk, Distance), §S

Related: [run-lifecycle.md](./run-lifecycle.md) (what happens at portals and Gatekeepers), [combat-atb.md](./combat-atb.md) (how `mlevel`/`stat_mult` feed battles), [../interfaces/realtime-protocol.md](../interfaces/realtime-protocol.md) (`world.*` chunk sync messages).

> **Model status — precursor vs. target.** This file specifies the **current build**: one
> shared, ephemeral `MazeInstance`, regenerated per run and discarded on close. CANON
> [§W](../CANON.md) (D19–D23) defines the **target** it evolves toward — a *persistent,
> player-seeded* **World** that persists as **seed + event log** and periodically
> **Shifts** (regions swap biome mid-run, damaging + wiping what's inside). Wherever this
> spec says a world is ephemeral or a biome is fixed for a run, read it as *precursor*
> behavior; the persistent-world + Shift rules are canon-authoritative for the target and
> fold in here as they ship. Server plan: [`../proposals/server-scaling.md`](../proposals/server-scaling.md).

---

## Flow: Deterministic Seeded Generation

**Source:** GDD.md §3; CANON.md §G (MazeInstance, Chunk), §D12, §S (Rust server owns world gen)

1. At maze-entry time, the server creates a `MazeInstance` and assigns it a world seed (server-generated; the client never supplies or computes seeds).
2. All world content for that instance — tile layout, biome detailing, monster spawns, chest spawns, chokepoint geometry, Gatekeeper arenas, procedural extraction portals — is derived deterministically from `(instance_seed, chunk_coords)`. Regenerating the same chunk for the same instance always yields identical content.
3. Two different `MazeInstance`s (even for the same party, back to back) have different seeds and therefore different world layouts, except for the **structural guarantees** below (hub positions, Gatekeeper arena distances, biome band boundaries), which hold in every instance regardless of seed.
4. World generation is entirely server-side. Clients receive generated chunk data over the realtime channel and render it; they never generate or validate world content themselves.
5. Instance world state is ephemeral: it lives in server memory (with periodic snapshots for crash recovery only) and is discarded when the instance closes. Nothing about a generated world persists across instances. *(Precursor model. Target: a persistent player-seeded World stored as seed + event log — CANON §W1/§W5.)*

### Structural guarantees (seed-independent)

| Guarantee | Value | Tunability |
|-----------|-------|------------|
| Departure hubs exist at | `distance = 0, 500, 1000, 1500, 2000, 2500, 3250` (**7**, `meld_proto::hubs::HUBS`) | registry-defined |
| Gatekeeper arenas exist at | one at every **biome border**, on the clear path, every run (`gatekeeper_min_distance` floors how shallow one may stand). The `500·k − 1` arena ladder is the original design and is not what generation does. | structural |
| Biome band order | see Biome Bands table below | structural (content-extensible) |
| No hubs beyond `d = 3250` | infinite scaling zone only; `base_run_level` is capped at `max_hero_level` (255) there | registry-defined |
| Endgame scaling formula shape | exponential (see Infinite Scaling) | structural |

**Source:** CANON.md §B (Hubs & run levels, Biome bands, Distance → difficulty)

---

## Radial layout, web-of-trails & per-section streaming

**Source:** CANON.md §B (Distance → difficulty, Hubs & run levels), §G (MazeInstance, Chunk, Distance), §S. Roadmap WG-2/WG-3/WG-4 (shipped); design + research in [`../design-notes/worldgen-research.md`](../design-notes/worldgen-research.md).

This section specifies three shipped behaviors of the current build (WG-4 + streaming) that refine the seeded-generation and chunk-streaming flows above. All three preserve the invariants already stated here: difficulty stays `distance = floor(hypot(x, y))`, generation stays deterministic per seed, and world content stays server-authoritative.

### Radial infinite layout (WG-4)

1. The overworld opens **radially** from the Center Hub (Last City): the world fans outward across a wide arc (`radial_arc_degrees` **[TUNABLE]**, ~340°) in every direction except a western sliver reserved for Last City.
2. A point's **radius** is its distance from the hub, and difficulty rides that radius exactly as `distance = floor(hypot(x, y))` — the radial layout is a presentation of the same distance axis, not a new one. Content is stored in Cartesian corridor coordinates and *bent* into the arc as a post-process; the eastward corridor `x` becomes radius and lateral `y` becomes an angle across the arc. Storage stays Cartesian so obstacle/terrace rejection and seam-stitching stay correct against the un-bent corridor.
3. **Last City is anchored to the west** by a return border: crossing west of `west_return_border` (a world-x threshold, streamed on `WorldBounds`) returns the player to Last City as an instant free extraction home — the backpack is kept and banked, with no channel, item cost, or death penalty (extraction method `west_return`; see [run-lifecycle.md](./run-lifecycle.md)). The boundary is drawn as a city wall + gate so it is visible before it is crossed.

### Web-of-trails overworld

1. The overworld is **not a single carved corridor**. In addition to the guaranteed hub→portal **clear path** (the backbone; see Chokepoint guarantees), generation weaves a **web of extra trails** — branches, loops, and spurs off the backbone — so the field reads as an interconnected maze of routes with real junctions and choices, not one lane.
2. Only the backbone `path` carries the feasibility guarantee; the `web` edges are additional traversable routes layered on top. Both are streamed to the client as faint trails (`run.started.path` + `run.started.web`, and each streamed section extends them). Obstacles and terraces are kept clear of both the backbone and the web so every drawn trail stays walkable.

### Per-section streaming

1. The world is generated as a stream of independent **sections**. Each section `n` is generated from its **own** derived seed `section_seed(run_seed, n)`, so one section's RNG draws never perturb another's, and any single section reproduces exactly from `(run_seed, n)`.
2. Sections are generated **on demand** as the player advances outward (`ensure_frontier`, keyed off the player's radius): the initial chain streams at run start, and new content **rings** are generated just-in-time as the frontier is approached. The world is therefore **endless** — a run has no fixed length, and difficulty keeps scaling with radius as far as the player pushes — while remaining fully reproducible from `run_seed`.
3. Streamed sections stitch continuously onto the existing world: a new section's clear path starts where the previous section's ended, and its fresh tail is bent into the same arc the initial disk used, so the backbone, the trail web, and the terrain read as one continuous place across seams.

### Density under the fan

1. Bending a fixed-width corridor into an arc means **anything placed per unit of corridor is smeared thinner as the radius grows** — at radius 230 the arc spans roughly 1400 world units where the corridor spans 56. Placement therefore compensates: a section's corridor is walked **once per corridor-width of arc** for creatures (`creature_radial_lane_cap` **[TUNABLE]**), and its maze-fill count is scaled by the section's whole **area** stretch (`maze_radial_scale_cap` **[TUNABLE]**). Both caps bound the multiplier, because the stretch grows without limit in a world that streams outward forever.
2. **The fill thins along TWO axes, and both must be answered.** The arc is one. The other is that a maze-fill count is stated per **section** while sections grow with depth (`area_length_growth` — 13 world units thick near the hub against 184 by radius 1560), so the same count also spreads over ever more *radial* extent. Their product is exactly the section's world area over a base-length section's, and it is defined in exactly one place (`maze_fill_scale`) because it has two callers — section generation and a Shift's re-scatter — and a Shift that re-scatters at a stale density is undetectable without measuring the ring it landed on. Answering only the arc left the deep world thinning to a quarter of its designed density.
3. **Density is specified as a player-facing quantity: mean prop spacing.** A biome that claims a dense wood must keep its trunks within a few world units of each other *at every depth*, and that is what is held by test — out past the radius where the compensation cap begins to bind, and with the biome pinned so the measurement is of the compensation rather than of which biome a seed happened to draw. A per-section *count* is not a density, and a ratio against the shallow ring measures the deliberate compromise in the cap rather than the property.
4. **A dungeon section is still a section of its own biome.** Its room dividers are laid *over* the biome's fill, not instead of it. Laying them instead was coherent while a section was a short corridor holding a few rooms; once a section is an annular band spanning the whole arc, a couple of dividers are a rounding error across it, and with a dungeon every Nth section that made a fixed fraction of the whole world open ground. Door gaps still sit on the clear path, so connectivity is unaffected either way.
5. **Spacing is measured in the bent frame, never the corridor frame.** Corridor `y` is an *angle*, so a tangential gap is worth the arc-stretch times what it measures: two props a few corridor-units apart can end up hundreds of world units apart at depth. A corridor-space adjacency test therefore rejects placements that are nowhere near each other, which starves the fill — the observable symptom being a biome whose density claims a dense maze and renders open ground.
6. **So is the CLEAR TUBE, and it is the same rule.** The guaranteed route's slit is authored narrow — just wide enough to pass, so the backbone reads as one trail among the web rather than a cleared lane — and "is this on the trail" must therefore be asked in world units too. Asked in the corridor frame it fans out with depth into a cleared swath hundreds of world units wide, centred on the one line every player walks: the ring keeps its designed density, every prop of it lands beyond the horizon, and the biome renders as open ground no matter how much fill is added. Because a *ring* measurement cannot see that, density is additionally held as a **band along the trail against that ring's own density** — the quantity a player actually meets. The tube is asked in exactly one place (`clear_of_routes`), for the same reason `maze_fill_scale` is: it has four callers — the sparse scatter, the maze fill, a Shift's re-scatter and the build refusal — and four copies of a frame convention drift silently.
7. **A group is only ever a pack.** Because touching a creature pulls every creature within `[ai] group_radius` into the fight, placement refuses to put a standard spawn inside another's pull radius (measured in the bent frame, plus a `pack_spread` margin so a pack's satellites cannot reach a neighbour). Encounter size is decided by the `[[encounters.group_ramp]]` table, never by geometry — otherwise the shallow band promises duels and delivers whatever happens to have landed nearby.
8. Both checks are spatially indexed rather than scanned, since the world has no bound and a linear scan would be quadratic in dive depth.

This is the concrete, shipped realization of the abstract "Chunk Streaming" flow below: per-section seeds are the deterministic chunking, and `ensure_frontier` is the on-demand generation.

---

## Distance → Difficulty Formulas

All formulas operate on integer `distance` (`d`), the floored Euclidean distance from world origin in tile units. All constants are **[TUNABLE]** server config unless marked structural.

**Source:** CANON.md §B (Distance → difficulty), §G (Distance); GDD.md §3

| Quantity | Formula | Examples | Tunability |
|----------|---------|----------|------------|
| Loot/monster tier band | `tier(d) = floor(d / 100)` | d=0→0, d=99→0, d=100→1, d=499→4 | [TUNABLE] |
| Monster level | `mlevel(d) = max(1, round(d / 12.5))` | d=0→1, d=500→40, d=1000→80, d=5000→400 | [TUNABLE] |
| Monster **attack** scale | `stat_mult(d) = (1 + d/500)^stat_mult_exp`, exp = **2.0** | d=0→1.0, d=500→4.0, d=3200→55.4 | [TUNABLE] |
| Monster **defence** scale | `def_mult(d) = (1 + d/500)^def_mult_exp`, exp = **0.7** | d=500→1.62, d=3200→4.65 | [TUNABLE] |
| Monster **HP** scale | `max(1, 1 + hp_per_tier × (d/tier_divisor − 0.5))`, `hp_per_tier` = **5.4** | d=500→22.3, d=3200→171 | [TUNABLE] |
| Shallow on-ramp (all three) | ramps `onboarding_floor` (0.6) at `d=0` → 1.0 at `onboarding_distance` (200); exactly 1.0 past it | [TUNABLE] |

Notes:

- `mlevel(500) = 40` deliberately matches `base_run_level` of the D500 Hub (see [run-lifecycle.md](./run-lifecycle.md)), so monsters at a hub's distance are level-matched to a fresh run started from that hub.
- **Creature power is three different curves, not one.** Each stat is scaled against the hero
  stat that opposes it, and those do not share a shape: HP is opposed by party damage (gear,
  linear in `tier`), attack by hero HP/defence (level), armour by hero attack (gently). A single
  `^1.25` for all three — the formula this table used to state — is wrong on all three counts,
  and sizing a set piece against it produced a boss roughly 14x harder than any party can bring.
  **Read `[world_scaling]` in `balance/balance.toml`, not this table, before tuning against depth.**
- HP is linear in **`d`**, not in the floored integer `tier(d)`: riding the floored tier made it a
  staircase with a `hp_per_tier`-sized riser, so one unit of walking across a band boundary turned
  an 8-second fight into a 40-second one. The `− 0.5` runs the line through each band's centre.
- The `d > 5000` exponential endgame branch below is **original design and is not implemented**;
  the curves above continue unbounded past 5000 as written.

---

## Biome Bands

Difficulty is a pure function of `distance` (below); the **biome is a difficulty-neutral *skin*** — it picks the section's theme (creature/resource/obstacle tables) but never its difficulty, since creature stats scale from `distance` via `stat_mult` at spawn. So biome *ordering* is randomized per run without affecting fairness (roadmap WG-2/WG-3; rationale in [`../design-notes/worldgen-research.md`](../design-notes/worldgen-research.md)). *(This stays true under the target model's **Shift**: a Shift retiles a region to a new biome-skin — the biome still carries no steady-state difficulty; the Shift's Force damage + creature/collectable wipe is a discrete **hazard event**, not the biome band's difficulty. CANON §W2.)*

- **Tutorial run** (an account's first dive, gated on the persistent `has_dived` flag): biomes walk the **fixed distance bands** in the table below — the gentle Forest→Desert→… onboarding (plus the centred, single-creature area 0). The seed is still server-random; the tutorial shapes the biome *order* and area-0 structure, not a fixed world.
- **Every other run:** each section draws a biome per `section_seed`, excluding the previous section's biome (no adjacent repeat). The *start* biome is randomized too (WG-2), and the *order* varies per run (WG-3). The fixed table below is the tutorial order and the difficulty-band reference; it is no longer the biome order for non-tutorial runs.

**Source:** CANON.md §B (Biome bands); GDD.md §3

The **skin set** is `field`, `forest`, `desert`, `ashfall`, `tundra`, `mire`. Field and Forest are deliberately the *same* ground — shared fauna, flora, ground texture and dungeon pool — separated only by fill density (`field_obstacle_mult` vs `forest_obstacle_mult`): grassland you can see across, and a wood you cannot. That contrast is the content, so the ratio between them is held by test. A biome may also be gated outward by `[biome_gate]`, which holds a harsher theme back until the party has had room to grow; the gate never changes a biome's difficulty, only where it may be drawn.

**Every biome looks like a place of its own** (DG-78). It has its own ground of four materials, its own cliffs, its own rocks for each kind of obstacle, its own plants and litter, and its own colour on the map. Where two biomes meet, the border is ragged. Rock is drawn about as wide as it blocks. What glows by day (lava, spores, amber fluid) lights itself at night. Nothing grows on a bridge, in water, on a cliff, or where a fight is being fought. All of this is drawing: it changes nothing about where anything stands.

**Nothing lives in the Seraphic Oubliette**, so no Gatekeeper stands at a border inside it.

| Distance band | Biome |
|---------------|-------|
| 0–100 | Forest |
| 100–300 | Desert |
| 300–500 | Ashfall |
| 500–1000 | Tundra |
| 1000–1500 | Mire |
| 1500+ | Repeating themed bands defined by content tables, one per 500 distance |

Band boundaries use integer `distance` thresholds (a tile at floored distance exactly 100 is in the Desert band, consistent with `tier(100) = 1` starting a new band).

---

## Flow: Chunk Streaming

**Source:** GDD.md §3; CANON.md §G (Chunk), §B (Networking targets), §D12, §S

1. The overworld is partitioned into square `Chunk`s of **64×64 tiles [TUNABLE]**.
2. Chunks are generated **on demand**: the server generates a chunk the first time any party member's position (or interest radius) requires it. Nothing is pre-generated for the whole (infinite) world.
3. The server streams chunk content to each client over the realtime channel for chunks within the client's interest radius (**2 chunks [TUNABLE]**, a non-binding performance target). See [../interfaces/realtime-protocol.md](../interfaces/realtime-protocol.md), `world.*` messages.
4. Generated chunks are cached in server memory for the lifetime of the `MazeInstance`. Because generation is deterministic, the server may evict and regenerate distant chunks freely with no observable difference — except for **mutable overlay state** (dropped items, opened chests, cleared flags, deployed `WardItem`s, sleeping avatars), which is instance state tracked independently of the deterministic base terrain.
5. When the instance closes (see [run-lifecycle.md](./run-lifecycle.md) for close conditions), all chunks and overlay state for that instance are **discarded**. The world is never persisted. *(Precursor model; in the target, structures/damage/harvest deltas persist as the world's event log — CANON §W5.)*

---

## Chokepoint Generation Guarantees

**Source:** GDD.md §3; CANON.md §B (Hubs & run levels)

1. Procedural generation forces geographic chokepoints (bridges, canyon passes, etc.) at intervals so that outward travel funnels players through shared narrow routes. Chokepoint frequency and geometry are content-table driven **[TUNABLE]**.
2. Guarantee: the maze is never a fully open plane — every path from a hub to the next tier band crosses at least one generated chokepoint.
3. Guarantee (reachability): generation never produces an unreachable ring; for every `distance` there exists at least one traversable path from the Center Hub, subject only to Gatekeeper blockers (below). The traversable path may change **elevation** (it can climb a plateau and descend again), but every such level change on the guaranteed path is served by a ramp connector, so the route is always completable — verified across seeds by the `meld-world` clear-path tests. See [`verticality.md`](./verticality.md) (CANON D24).

---

## Flow: Gatekeeper Arena Placement

**Source:** GDD.md §3, §4; CANON.md §B (Hubs & run levels: Gatekeeper arenas), §G (GatekeeperBoss)

1. At `distance = 500·k − 1` for `k = 1..10` (structural), generation places a `GatekeeperBoss` arena.
2. The arena is a **full-width chokepoint blocker**: it spans the entire traversable width of its distance ring. There is no path from `d < 500·k − 1` to `d ≥ 500·k` that avoids the arena.
3. Each instance tracks a **per-instance clear flag** per Gatekeeper arena. While the flag is unset, the arena blocks passage; touching the `GatekeeperBoss` starts (or merges into) its Battle (see [combat-atb.md](./combat-atb.md)).
4. When the Gatekeeper is defeated, the instance's clear flag for that arena is set, the blocker opens, and all members of the instance may pass for the remainder of the instance. The flag is instance-scoped ephemeral state — a new run faces the Gatekeeper again.
5. Persistent consequences of a Gatekeeper kill (e.g. a `ClassEmblem` drop such as "Emblem of the Dragoon", Outer Hub unlock eligibility) are separate from the clear flag: the emblem drops into the killer's loot as run loot, and hub unlocks are account-level progression (GDD.md §4). Only those persistent effects survive the instance.

---

## Extraction Portal Placement

**Source:** CANON.md §D15; GDD.md §2.2

| Rule | Value | Tunability |
|------|-------|------------|
| Deterministic portals | One extraction portal at **every Hub**, including the Center Hub | [TUNABLE] (part of D15) |
| Procedural portals | ~1 portal per **200-distance band** per instance, placed deterministically from the instance seed | [TUNABLE] |
| Escape item | `ripcord_scroll` extracts from anywhere (no portal needed) via a 10 s interruptible channel — see [run-lifecycle.md](./run-lifecycle.md) | [TUNABLE] |

Procedural portal positions are a function of the instance seed: the same instance always has portals in the same places; different instances differ. Portals are usable by any member of the instance's `Party` and are never consumed by use.

---

## Loot Rarity Banding

**Source:** CANON.md §B (Distance → difficulty: loot rarity); GDD.md §3, §2.2

1. Loot rarity weights shift **one band per tier**: each increment of `tier(d)` shifts the rarity weight table one band toward rarer outcomes **[TUNABLE]**.
2. **Red-chest ramp:** `GearItem`s with `insurance: red` reach their full drop chance at the **red-chest floor** `d = 300` **[TUNABLE]** and ramp in below it: `[loot] gear_hub_mult` of the chance at the hub, linear to `gear_ramp_start_mult` of it at `gear_ramp_start_distance` (40), then linear to all of it at the floor. There is no depth at which gear cannot drop, and a piece's tier follows its depth, so an early one is weak. Both chests and monster drops use the one ramp, so a chest is never a way around the curve. Every distance at or past the floor gets exactly `gear_drop_chance`, so the ramp is additive to deep tuning.
   - The floor is **not** a hard cutoff, because it cannot be reached by most of a dive: with `area_count = 8` the chain's deep portal lands at `d ≈ 342–384`, so a cutoff at 300 leaves roughly 85% of every dive unable to drop gear at all. `d = 300` is where the gear game *lives*; the ramp is what stops it from being the only place gear exists.
3. **Potion drops:** a felled encounter or an opened chest may also yield one potion, at `[loot] potion_drop_chance` **[TUNABLE]**, drawn from the consumables whose own tier is `≤ tier(d)` — so the hub ring yields the Apothecary basics and the deep bands open the trophy line. Each tier under the best allowed is `[loot] potion_weight_per_tier_below` **[TUNABLE]** as likely as the one above it, so a deep fight seldom pays a basic. Excludes the Revive and Experience consumables, which roll separately at `[consumable] world_revive_item_chance` / `world_xp_item_chance`. Rolled on its own RNG sub-stream, so it cannot perturb the chit/trophy/gear rolls.
4. **Materials** (`DG-103`): a won fight is worth `material_per_creature × creatures × (1 + tier(d) × material_qty_per_tier)` of its distance band's trophy, at the Broker's price, times the encounter's loot spike. It is paid in what was felled: one of each creature's own part (`[creature.*] loot_kind`), cheapest first, and the rest in the material of the place (`meld_world::place_material`), which is the floor's biome in a delve and the distance band in the open. A part dearer than what is left drops that often instead, so a level-15 fight with a mire creature is still worth a level-15 fight, and may hand over no material at all. A chest holds no creature and pays all of it in the place's material. A creature felled by another leaves its part on the ground, and a thief's Steal takes a creature's own part, once.
5. Resource stratification (GDD.md §4): low-tier raw materials required for base crafting spawn only near the Center Hub; high-tier hubs drop rare materials. Exact material tables are content-defined.
6. All loot rolls are server-side (CANON.md §S); the client is informed of results only.

---

## Infinite Scaling (d > 5000)

**Source:** GDD.md §8; CANON.md §B (Distance → difficulty, Hubs & run levels), §D3

1. Past the final curated Outer Hub at `d = 5000`, generation continues indefinitely: no further hubs, no further Gatekeeper arenas (structural).
2. Monster stats follow the exponential branch: `stat_mult(d) = stat_mult(5000) × 1.5^((d − 5000)/500)`.
3. Monsters in the infinite zone drop "Prestige" cosmetic aura items (content-defined tables) **[TUNABLE]**.
4. The maximum integer `distance` reached by the instance during a run feeds the `VanguardBoard` (highest distance per instance per season); leaderboard mechanics are out of scope here.

---

## Invariants

1. **Determinism:** For a fixed instance seed, chunk content (base terrain, spawns, portals, arenas) is identical no matter when, in what order, or how many times chunks are generated.
2. **Server authority:** No world content is ever generated, decided, or validated client-side.
3. **Ephemerality:** No generated world data survives instance close; the only cross-instance world facts are the structural guarantees (hub/arena distances, biome bands). *(Precursor invariant — relaxed in the target model, where a World persists its seed + event-log delta; CANON §W5.)*
4. **Monotone difficulty:** `tier`, `mlevel`, and `stat_mult` are non-decreasing in `d`.
5. **Gatekeeper impassability:** while an arena's per-instance clear flag is unset, no movement path crosses its distance ring (movement validation is server-side and enforces this).
6. **Red-chest floor:** no `insurance: red` gear ever spawns at `d < 300`.
7. **Integer thresholds:** every distance comparison (tiers, biomes, red-chest floor, arena placement, hub placement) uses floored integer `distance`.

---

## Edge Cases

- **d exactly at a band boundary:** boundaries are half-open low-inclusive by convention of `tier(d) = floor(d/100)` — e.g. `d = 100` is tier 1/Desert, `d = 300` is the first distance where red gear drops at its full rate.
- **`mlevel` rounding:** `round(d / 12.5)` uses round-half-to-nearest; `d ≤ 6` yields `mlevel = 1` only via the `max(1, …)` clamp (`round(0/12.5) = 0`).
- **Chunk eviction vs. mutable state:** if the server regenerates an evicted chunk, opened-chest/cleared/dropped-item overlay state must still be reflected — deterministic regeneration alone is not sufficient for chunks that were mutated.
- **Party members far apart:** each member streams their own interest radius; the same instance may have many disjoint generated regions concurrently.
- **Gatekeeper arena chunk spans:** an arena at `d = 499` may span multiple chunks; generation must place the full-width blocker coherently across chunk borders regardless of which chunk is generated first.
- **Portal in an unvisited band:** a procedural portal "exists" deterministically even if its chunk was never generated; it becomes observable only when the chunk streams in.
- **d > 5000 numeric growth:** `stat_mult` grows exponentially without bound; implementations must use saturating/floating-point-safe math and define behavior at extreme distances (overflow must not wrap).
- **Gap (not resolved by CANON):** exact chokepoint frequency, arena interior layout, and Prestige drop tables are content-team deliverables; specs constrain only the guarantees above.

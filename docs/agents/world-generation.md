# World generation

Cells, biomes, the clear path, density, passes, ranges and the order the generator works in. Part of the notes indexed in [`AGENTS.md`](../../AGENTS.md).

## Biome terrain and the clear path

- **Biome terrain.** Each area (≥1) is scattered with impassable `Obstacle`s —
  biome-specific trees/cliffs/water/lava (`obstacles_for_biome`, `[worldgen]` radius
  tunables). Movement collides with them and **slides** (`Arena::apply_move`); roaming
  creatures avoid them too. A **guaranteed clear path** (`Arena::path`, a meandering
  polyline hub→portal) is carved first and obstacles are rejection-sampled to never
  enter its `path_clear_radius` tube — so a route to the exit is *always* feasible by
  construction (unit-tested across seeds). The client draws the path as a faint trail
  (sent on `run.started`, field `path`).

**A CLEAR PATH IS A WORLD DISTANCE, AND IT WAS ASKED IN THE CORRIDOR FRAME.**
`path_clear_radius` is authored at 1.9 — deliberately narrow, "was a 4.0 highway that read as
a corridor" — but "is this on the trail" was measured where corridor `y` is an ANGLE, so the
cleared tube fanned out with depth: **22 world units wide at d60 and 438 at d1200**, swept
along the one line every player walks. That, not density, is why *"every biome just kinda
looks like a big open field"*: the deep ring kept its designed terrain and **not one prop of
it was within sight of the trail** (measured, forest-pinned: 0.0 props per 1000 u² within 50
units of the trail at d200, d550 AND d1200, against ring densities of 13.1 / 5.2 / 2.5).
Raising `maze_radial_scale_cap` could never have fixed it — more props, all still excluded
from the player's own neighbourhood — which is exactly why the earlier arithmetic fixes
changed nothing past ~d550 and the cap got blamed. `clear_of_routes` measures it in WORLD
units now and is the ONE place the rule is asked; it had **four** copies (sparse scatter, maze
fill, the Shift's re-scatter, the build refusal), all four wrong the same way. Fourth instance
of the bent-frame trap, after the tree spacing that asked for 392 and placed 90, the creature
grouping, and the divider walls. ⚠️ **A RING MEASUREMENT CANNOT SEE THIS** — the ring-density
guard passed for the whole life of the bug, because it was true. Density is held as a **band
along the trail against that ring's own density** (`the_trail_holds_its_terrain_at_every
_depth`), which is the quantity a player meets.

⚠️ **AND A TEST WAS WRITTEN IN THE SAME WRONG FRAME, WHICH IS WHY NOTHING CAUGHT IT.**
`the_way_out_survives_every_shift` corridorized each prop and measured against
`corridor_path` — checking the fanned swath rather than the tube a player walks — so it
agreed with the broken placement and went green for as long as both were wrong. Its
generation-time twin (`no_obstacle_intrudes_the_clear_path_and_the_ends_stay_grounded`) had
always measured world-against-world and stayed green throughout, which is what proves
feasibility was never actually broken. **When a guard and the code it guards share a frame
convention, the guard is not evidence** — find the assertion that measures the same property
a different way and see whether IT agrees. Feasibility cannot regress from this fix by
construction: the tube's MINIMUM half-width is unchanged at 1.9, which is what it always was
along the radial axis; only the sideways excess is gone.

⚠️ **AND A COVERAGE MEASUREMENT NEARLY RETIRED THE REAL FIX, BY MEASURING A DIFFERENT BUG.**
`WG-6`'s other half is to concentrate the fill in a band along the route. A naive measurement
said that was already pointless — a 55-unit band around the route network appeared to cover
100% of a ring out to d550 and 62-90% deep, so the band *is* the ring. It is an artifact of
the WEB: its trail nodes are offset by `wrng.range(6.0, lat)` in **corridor** units, and
corridor y is an ANGLE, so at depth one fork sweeps thousands of world units across the fan.
Summed per ring, the web runs **18,000-24,000 units against the backbone's 222-2,430**.
Backbone alone, coverage at 55 units is **26% / 15% / 2% / 11%** at d200 / d550 / d900 /
d1200 — so the ring's interior really is unreachable and the band is still the fix. **Convert
the web offsets through the arc stretch before trusting any coverage number**, or you are
measuring the fan rather than the trails. Third instrument in one sitting to hand back a
confident number about something it was not looking at. **The offsets are world units now**
(`web_offset_min`/`max`/`web_spur_offset`, converted through `tangential_scale`): median web
edge 43-81 world units at every depth, ~600-1,024 of web per ring against 18,000-24,000
before. ⚠️ **Density at depth is `WG-11`'s question now, not `WG-6`'s** — under a cell graph
the answer is per-cell fill rather than a band, and the taper shrinks the deep rings that
made the problem.

## Creature density

- **AND `monster_spacing` IS NOT THE DENSITY KNOB WHERE IT MATTERS.** `lanes` is purely
geometric — arc width over corridor width, capped by `creature_radial_lane_cap` — and never
reads `monster_spacing`, so past the cap your nearest creature is in an ADJACENT LANE rather
than up the corridor. Swept at depth: raising spacing 6.5 -> 8.5 (+31%) moved the median gap
between encounters 20.4 -> 21.9 (+7%), while dropping the lane cap 24 -> 12 moved it to 26.9
and halved the population. So the knob whose NAME promises "how far apart is everything" is
close to inert deep, and the one that delivers it is the compensation cap. Tune the cap for
the deep world and `monster_spacing` for the shallow bands, where `arc_stretch` is under the
cap and the corridor gap really is the spacing. The sweep table lives in `balance.toml` so
the next person does not turn the wrong dial.

⚠️ **RETUNING CREATURE DENSITY MOVES EVERY SEEDED WORLD.** Lane 0 draws from the section's
MAIN rng stream, so changing how many creatures are placed shifts everything drawn after it
— the clear path included. A per-seed assertion about world geometry will therefore break on
some seed eventually, and that is the assertion being wrong rather than the world:
`a_distance_is_a_ring_so_the_naive_landing_misses_the_route` asserted every seed lands
>100u off `(reach, 0)` and broke when seed 99's path came to cross the centre line at
exactly that ring (corridor `y = 0` maps to angle 0, so the gap is EXACTLY zero). A path
that never crossed its own centre line would be the real bug. It asserts the DISTRIBUTION
now — 14 of 15 seeds land 178-1892u off — which is what actually proves the fan bends.

## Density and biome character

**Density is a per-AREA question, and the fan distorts it.** WG-4 bends a fixed-width
  corridor into an arc that grows with radius, so anything placed *per unit of corridor* is
  smeared ever thinner outward: at r=230 the arc is ~1400 units across. Both creatures and
  maze fill compensate (`creature_radial_lane_cap`, `maze_radial_scale_cap`) — creatures by
  walking the corridor once per corridor-width of arc, obstacles by scaling their count. The
  trap is the other half: **any spacing/adjacency check must be asked in the BENT frame**,
  because corridor y is an *angle*. Comparing raw corridor distance is what made the forest
  ask for 392 trees and place 90 (a wood that read as a field), and it is why creature
  placement measures separation in world space. Both use a grid rather than a scan, since the
  world streams outward without bound. Two invariants are held by test: density-per-unit-area
  must not collapse with depth, and no two standard spawns sit inside `[ai] group_radius` of
  each other — a PACK is the only thing that may make a group, or the encounter ramp promises
  duels and quietly hands out fives.

- **Field and Forest are the same ground, different tree counts.** They share fauna, flora,
  ground texture and dungeon pool; only `field_obstacle_mult` vs `forest_obstacle_mult` (1.3
  vs 7.0) separates grassland you can see across from a wood you cannot. That contrast IS the
  content, and a test holds the ratio.

- **EACH BIOME MAZES WITH A DIFFERENT PRIMITIVE, and that is the design rather than a set of
  densities.** Three mechanisms can wall a player in — scattered fill
  (`biome_obstacle_mult`), impassable **RANGES** (`TERRACE_MULT`, which gates the range roll)
  and standing **WATER** (`biome_water_mult`) — and which one a biome uses is what makes it
  feel like a place: **field and desert wide open; forest its trees; ashfall ranges of
  mountains; the mire water and trees; the tundra trees AND mountains**, the one biome that
  uses two. Two biomes with the same obstacle count read nothing alike if one of them got
  mountains instead, so the character is asserted as ORDERINGS across the three levers
  (`each_biome_mazes_with_its_own_primitive`) and never as values — every number involved is
  a `[TUNABLE]`.
  ⚠️ **Raising a biome's mountains means THINNING its scatter, not stacking both.** Ashfall
  shipped at `ashfall_obstacle_mult` 6.0 *and* the highest terrace weight, which is a choked
  rock field that happens to be steep — the opposite of a mountain pass you route around.
  ⚠️ And `TERRACE_MULT` buys RANGES today, not terraces: `[worldgen] terraces_per_area` is
  **0**, so the weight's only live effects are the range roll and the Shift's `reroll_peaks`.
  Reading it as "how many terraces" is reading a retired mechanic.

## The order the generator works in

⚠️ **THE GENERATOR HAS A DEPENDENCY ORDER, AND EVERY NEW WORLD FEATURE COLLIDES WITH IT.**
A section is built in passes — terrain, peaks, straits, lobes, ranges, water, the clear path,
props, creatures, chests — and each pass can invalidate what an earlier one placed, *including
in an earlier section*, because a region ring is 250 units thick while an early section is
20 + 7i. Adding `WG-7`'s ranges surfaced **seven** of these at once, and the rule is not "place
things in the right order" (there isn't one) but **decide, per pair, which side yields**:

| the collision | who yields | why |
|---|---|---|
| water over a drawn trail | the water (a river node becomes a **ford**) | the route is feasibility |
| a strait over a drawn trail | **neither — the trail is SPANNED** (`coast::Bridge`); the strait is refused only when the crossing is too long to bridge | a strait cannot yield locally, but the route can be carried over it; a causeway is not a bridge |
| a range over a drawn trail | the **segment is dropped** — and dropping it IS a pass | same rule as the ford |
| a range over standing water | the range | a mountain full of lake is nonsense either way round |
| a range over **props** | the **props are deleted** | a tree is scenery; when a mountain rises the trees on it are gone |
| a range over creatures / nodes / chests | the range | a creature carries a pack and a difficulty gate, a chest is a reward |
| a **peak** over a range | the peak is not raised | its summit reward is the only reason to climb, and `nudge_to_walkable` would shove it off |

The tell that you have hit one is a guarantee that holds in isolation and fails in a full
world. And the reason props resolve OPPOSITELY to creatures is the whole point: yielding is not
a default, it is a judgement about which thing carries meaning.

## Ground a player can reach

⚠️ **AND EVERY GUARANTEE HERE IS ABOUT THE ROUTE, WHICH A WORLD THAT IS ONE CORRIDOR
SATISFIES PERFECTLY.** Reported from play as *"the mountains cut off most of the world."*
Measured: seed 1 could reach **62.8%** of its own walkable ground on foot, against 99.6-100%
on four other seeds — and **nothing in this file was violated**. A range cuts its own passes
(`ridge_passes_*`) and every one of them held; a river guarantees its fords; a strait
guarantees its isthmus. What nothing owned was their COMPOSITION: a range reaches BACK into
sections already generated, so a later one's body stands in an earlier one's gap, and both
subsystems stay green. **ROUTABLE IS NOT EXPLORABLE**, and until `open_sealed_ground` there
was no assertion anywhere that a player can leave the trail and come back a different way.
The repair floods from the hub once every blocker for a section is down and drops the range
segment holding a severed pocket; the flood is the **whole disc**, because a band-scoped one
cannot see a seal that formed retroactively at r=301 while the section raising its last wall
sits at r=900 (the same cross-section reach as the river that walks 364 units into its
neighbour). It costs ~13% of generation and only fires where a range was raised.

⚠️ **AND TWO WAYS TO MEASURE IT WRONG, both of which produced confident numbers first.**
**Flood wider than you judge** — cutting both at the same radius scores a pocket that
reconnects further out as severed (seed 1 read 73% at a 700-unit cut and 100% at 1200); the
tell is **zero seal cells with ground still stranded**, since a real wall always leaves
blocked ground touching both sides. And **scatter is not a barrier** — at any affordable cell
size the grid cannot resolve the gaps between trunks, so counting trees makes a wood read as
solid and the flood dies inside the hub ring at 0.1% reached. Deliberate prop WALLS are
counted and, measured, seal nothing on any seed. ⚠️ `BlockField::with_ridges(items, ridges)`
puts its first argument in the PROPS half, which `ridge_blocks` does not consult — passing
barriers there tests nothing and reports it as a clean result.

⚠️ **AND "A RANGE YIELDS TO THE ROUTE" WAS SCOPED TO ONE SECTION, SO THE TRAIL COULD END.**
`push_section` retires the ranges it raised when A* cannot reach its own exit — correct, and
useless for a section that raised NONE, which then had no fallback at all: `astar_route`
stops where it can and the trail is a **stub**. A range reaches BACK across sections, so
scoping the yield to the current one always left this hole; it needs a seed whose blocking
range sits in an earlier band, which is why it hid. Measured on seed 1: the world streamed to
d1333 with its guaranteed route ending at **d945**, each successive section escaping further
BACKWARDS (x=825, 705, 585 against targets of 1098/1204/1332) — so `route_point_at(1269)`
answered d945, and the deep portal, the Gatekeeper in the pass and the end fight were all
unreachable past that ring. `retire_range_blocking` drops whatever stands on the direct line
to the exit, wherever it was raised, bounded by `route_yield_max_ranges`: a section still
unroutable after that has something other than a range in the way.

⚠️ **A REPAIR CUTS A DOOR; IT DOES NOT KNOCK THE WALL DOWN.** Both repairs above first
shipped by DELETING the offending range segment, which fixes connectivity by removing the
maze — measured, that cost 24% of the world's mountain footprint and 51% of seed 1's, taking
away exactly the ranges that make a deep band read as ashfall or tundra.
[`meld_proto::terrain::Ridge`] already says how a way through is made — *"a pass is the GAP
BETWEEN TWO RIDGES, not a property of one"* — so `cut_pass_through_range` splits the spine at
the point that wanted through, leaving `ridge_pass_width` of gap and the wall standing either
side. The route's door goes where its own direct line meets the wall, which is where a door
belongs. ⚠️ **And a short flank is NARROWED, not dropped**: requiring `3 x half_width` of
length before keeping a flank is demolition wearing a door's clothes, since with
`ridge_half_width_max` near 50 that floor is 150 units a side and any spine under ~300 lost
both flanks. The no-cone rule is about the ASPECT, so a flank keeps its length and gives up
width — and its height with it, because a range is authored at a fixed aspect and a narrower
one is a proportionally lower one.

⚠️ **`open_sealed_ground` AND THE ROUTE GUARD DIFFERENT PREDICATES, AND THE SEAM IS REAL.**
The flood asks `WALKABLE_SLOPE` at `player_radius`; A* asks the stricter `ROUTE_SLOPE` at
`route_pad`. So ground can be walkable-connected while staying unroutable, and the
explorability guard will happily pass a world whose guaranteed trail is a stub. They are
guarding different properties on purpose — a player may scramble where the trail may not —
but do not read either as covering the other.

⚠️ **AND A CHECK THAT WALKS CAN BE SLID PAST.** `backbone_feasible` ran its probe for 100,000
iterations, and `apply_move` slides along whatever refuses a step — so a route crossing open sea
could be ground around a few units at a time until the probe reached the portal and the world
was declared feasible. It samples the route's own vertices now, BEFORE walking it. A gate whose
only instrument is a simulated walker measures persistence, not feasibility.

## Cells and biomes

**A BIOME IS A PROPERTY OF A CELL, NOT OF A RADIUS RING** ([`meld_proto::regions`]).
One decomposition of the WG-4 fan into cells with adjacency, and everything that asks
"which part of the world is this, and what is next to it" asks it: the biome a patch of
ground wears, the Shift's blast radius, an anchor's hold, and the routes a maze gets
carved along. Polar cells rather than a Voronoi because the world **streams outward
without bound** — a cell has to be derivable from a position alone, in constant time, at
any radius, with no state — and because their boundaries are analytic, which is what lets a
range or a ravine be DRAWN along one. Sector count rides the radius so cell AREA stays
roughly constant (8 cells around the arc at r=400, 65 at r=3000), ring boundaries wobble
with bearing so they do not read as arcs, and adjacent cells drawing the same biome merge
on sight — so the pattern is organic blobs rather than a grid. Measured over eight seeds,
a full circle at fixed radius crosses 2-4 biomes at r=400 (where `[biome_gate]` holds four
of six themes out on purpose) and 6 with 51-61 boundaries at r=3000; the ring world it
replaces reads **1 and 1 at every radius**.

⚠️ **`meld_proto::regions` IS u32/f32 ONLY, AND THAT IS STRUCTURAL.** WGSL has no 64-bit
integer, and the ground shader has to reach the same answer as the server or it paints a
world the server does not collide with — so every hash here is 32-bit wrapping arithmetic
that mirrors line for line into `ground_biome.wgsl`. The two are held together by
`the_region_decomposition_matches_the_shader` (salts, sector cap, key packing, warp
harmonics, read out of the shader source) and by `every_region_helper_is_actually_called`,
because this repo has already shipped a whole water feature invisible behind an unused
WGSL function.

⚠️ **`Area.biome` IS ONLY A SECTION'S REPRESENTATIVE THEME.** A section spans many cells,
so anything that SCATTERS asks the cell under its own feet — creature rosters, obstacle
kinds, node yields, water density — and so do the client's grass placement, minimap and
HUD label (`world_render::biome_at_world`, one function, so they cannot disagree with the
floor they are drawn on). What still reads the representative is the HUD's band summary,
the tutorial's authored progression, and `MELD_BIOME`. **Density is drawn for a section's
DENSEST cell and thinned back per cell on acceptance** — sizing to the representative
instead would cap a forest cell inside a desert band at desert density, which is the ring
world wearing a patchwork's clothes. The old taper-toward-the-next-RING is deleted rather
than adapted: a cell's neighbour is not ahead of it and behind it, it is all around it.

## Sections, height and the micro maze

- **Per-section seeds & streaming.** Each area is a **section** generated from its OWN
  seed `section_seed(run_seed, n)` (`meld-world`), so sections are independent +
  reproducible. `Arena::ensure_frontier` streams new sections on demand as the player
  advances (endless past the initial `area_count` chain; the deep portal stays at the
  chain's end). The game loop streams new sections' terrain each tick.

- ⚠️ **TERRACED VERTICALITY IS DELETED, AND THIS ENTRY USED TO DESCRIBE IT AS LIVE.**
  Each section carried a `Terrain` elevation grid plus `Connector`s (slope/ladder/rope),
  cliffs were impassable walls, and a connector was the only way to change level. All of it
  is gone (`WG-11` stage 5) — the grid, the connectors, their wire fields
  (`TerrainSection.levels`/`connectors`/`cell`/`cols`/`rows`/`y_min`, `ConnectorDto`), the
  client's stepped ground+cliff mesh and connector props, and seven `[worldgen]` tunables.
  It was **provably unreachable**: `raise_terrace` was the only writer of a level and it ran
  `terraces_per_area × biome_terrace_mult = 0` times, so the grid was all zeros and the
  client's mesh sat behind an `if any(level > 0)` that could never fire. The only thing still
  exercising it was a TEST FIXTURE — `corridor_balance()` set `terraces_per_area = 3.0` —
  which is a retired mechanism kept alive where no player could see it.
  **Relief is the continuous heightmap plus PEAKS**, both world-space and both cell-agnostic,
  which is what "cells replace `Area` as the structural unit" means for terrain.
  `area_level_at` survives as one function returning 0, and `SnapshotEntity.level` /
  `STEP_HEIGHT` survive as an entity property that is always 0 — a level is still a real
  concept in a dungeon, and the day something raises ground again there is one place that
  answers for it. [`docs/proposals/verticality.md`](../proposals/verticality.md) and
  [`docs/behaviors/verticality.md`](../behaviors/verticality.md) are marked RETIRED.

- **THE MICRO MAZE: what stands inside a pass** (`WG-11` stage 6). A walled cell boundary is
  a run of capsule segments and the GAPS between them are the passes — so a gap is otherwise
  a doorway you run through without noticing, and the macro maze reads as arbitrary gates
  rather than as terrain. `push_pass_parts` furnishes a mouth with one of three shapes — a
  **chicane** (offset stubs, so you weave), **pillars** (a broken line across it) or a
  **throat** (clusters squeezing the middle) — built from the CELL's own material, so a
  forest pass chokes with trees and an ashfall pass with rock.
  ⚠️ **It runs AFTER the route is drawn, and that is load-bearing**: `astar_route` collides
  with ranges and terrain but **not with obstacles** (see its `routable`), so a part placed
  before the route is one the guaranteed trail runs straight through. Placed after, every
  piece is refused from the clear tube by `clear_of_routes`, so feasibility stays structural
  exactly as it does for a range. No piece may seal its own pass (`pass_part_min_gap`) — a
  gap nobody fits through is a wall with a rumour of a door, which is the failure
  `ridge_pass_width` prevents one scale up.
  ⚠️ **A mouth is owned by the BOUNDARY, not by the section holding the capsule.** Recording
  it after the section clip measured 3-5 furnished mouths in a world holding 46-77 wall
  segments: a boundary is walled across a whole cell edge while a section emits only the
  piece inside its own radius band, so two consecutive surviving segments rarely landed in
  one section and the pass between them was real in the world and invisible from either side
  of the bookkeeping. Ownership is settled by the MOUTH's own radius instead.
  ⚠️ **Measured, it is still SPARSE**: 4-8 furnished mouths and 14-35 pieces per world out to
  d1600. The mechanism is built and tested; its density rides on the wall density
  (`ridge_max_per_section = 6`, deliberately conservative and **never tuned against play**),
  because more walls is more passes is more mouths.

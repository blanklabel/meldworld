# Lasting worlds, the Shift, and building

How a world outlives its divers, how land changes, and what players build. Part of the notes indexed in [`AGENTS.md`](../../AGENTS.md).

## A world outlives its divers

- **A WORLD OUTLIVES ITS DIVERS, AND THE SHIFT IS WHY IT CAN.** The `WorldActor` is no
  longer torn down when the last run ends (CANON §W1): it keeps its seed, its streamed
  sections, its cleared ground and its Shift schedule, and it keeps ticking with nobody
  in it. It outlives the **process** too — `worlds` in Postgres stores four integers and a
  small JSON delta, never the map, because §W5's whole claim is that the baseline is a
  pure function of the seed. Restoring is the *normal* build reading its seed off disk:
  regenerate, stream the frontier back out, **replay the Shift log**, then re-apply what
  players changed. The log stores each Shift's *span* and not just its generation because
  `shift_region` picks the least-recently-disturbed section half the time — at restore
  every section exists at once, so re-deriving the span would pick differently than a
  world that grew into it did. That is history, and history has to be written down. What used to justify the teardown was that a felled creature never came back, so
  the second dive found an empty map — that is answered by content now, not by amnesia.
  **A tutorial world is the one exception** and still dies with its diver, because
  persisting the guided first dive hands the next player a corridor someone already walked.
  Two things ship with persistence rather than after it, because a world nobody refreshes
  is strictly *worse* than an ephemeral one: **regrowth** (`Arena::regrow` — a slain
  creature's ground is banked by `prune_defeated` into `Arena::fallen`, a few fields
  rather than a corpse the AI and the snapshot walk every tick, and a fresh one of the
  species stands back up there; nodes re-stock, chests re-seal far more slowly because
  treasure is the one thing farming must not print), and **the Shift**.

## The Shift

- **The Shift is scheduled from `(seed, generation)` and driven by the TICK COUNTER,
  never wall-clock** (CANON §W2, structural — [`meld_world::shift`]). That is not a style
  point: it is what lets two integers replay a world's entire history, which is what makes
  §W5 persistence cheap. `WorldActor::tick_count` is the world clock; `meld-world` stays
  pure and is *handed* the tick rather than reading one.

  ⚠️ **A REGION IS A PATCH OF CELLS, AND THIS PARAGRAPH USED TO SAY OTHERWISE.** It read "a
  region is a whole SECTION span … it is section-granular for a concrete reason: the client
  already keys its ground shader and biome label off per-section radius rings, so re-sending
  `world.terrain_section` **is** the retile and the Shift needed no new rendering path at
  all." True when written; **false from `WG-7` on**, which made a cell's biome ANALYTIC —
  derived from the grid, the seed and the `[biome_gate]`, so a streaming world needs no
  lookup table. From then until `WG-11` a Shift swapped `Area.biome`, re-scattered the props,
  dealt Force damage and announced *"Mire became Desert"* — and **the ground stayed mire for
  the life of the world**, because nothing on the wire could move a derivation that only
  reads the seed. Desert scrub standing on mire, the label agreeing with the scrub, and the
  whole server-side suite green because the Shift is *applied* correctly. **The comment was
  the reason nobody looked.**

  `meld_proto::regions::Repaints` is the delta that moves it — a sorted cell→biome map
  consulted INSIDE the one resolver (`Grid::biome_of`), so forgetting it is a compile error
  rather than a stale answer, and mirrored line-for-line into `rg_biome_of` in both ground
  shaders. **The order is the rule**, held by test on both sides: the **capstone outranks a
  repaint** (the end of the world stays one place whatever the weather does) and a **repaint
  outranks the seed**. It rides `run.started` (the accumulated delta, so a joiner agrees with
  everyone standing there) and `world.shift` (what just changed), windowed NEAREST-FIRST into
  the shader because a world accumulates repaints without bound while only nearby cells can
  be on screen.

  The region's **depth** is still a section span (1-3 contiguous, CANON's 1d6
  Tiny…Cataclysmic table); what is new is that it also has a **bearing wedge**
  (`Arena::shift_patch`), sized off the same `roll.sections` — about one cell on a side for a
  Tiny Shift, three for a Cataclysmic — so the size table means the same thing in both axes.
  Repainting cells on a full annulus would have fixed "the ground never changes" and handed
  back the concentric rings `WG-7` and `WG-11` exist to retire, in the one moment the player
  is watching the land change. **The cell set is the region's definition and everything asks
  it** — the Force blast, the wipe, the re-scatter, the repaint — because a radius test
  beside a cell test is two answers to "is this inside", and the difference is a creature
  that died to a Shift that never reached it.
  ⚠️ Two consequences worth knowing: `reroll_props` takes the region's share of the
  section's own **tapered** arc (a ring's worth of props strewn into a wedge is that wedge
  over-filled), and `reroll_peaks` was pushing a **CORRIDOR** point into the world-space
  `peaks` list, so a Shift's mountain rose most of the way around the fan at depth — the
  bent-frame trap again.
  **The props are RE-SCATTERED and the mountains RE-CUT, not reskinned** (`reroll_props`
  / `reroll_peaks`): the incoming biome strews its own count at its own density in its own
  places, so a wood becoming desert genuinely thins instead of turning into
  differently-coloured trees in the same spots. **Elevation is the heightmap plus PEAKS**
  — discrete terraces are retired (`[worldgen] terraces_per_area = 0`), so a peak is what
  "the land changed shape" has to mean, and it is biome-weighted through the same
  `biome_terrace_mult` generation uses: Ashfall raises ranges where Desert flattens them.
  A peak is a **smooth walkable dome** (`height <= radius * PEAK_MAX_ASPECT`), which is
  exactly why it is safe to re-roll mid-run where re-rolling the height FIELD would not
  be: a per-region height offset would tear at the ring's edge into a wall nobody can
  cross, and the clear path crosses that edge. Peaks are keyed **per section** on the
  client now — a re-sent section replaces its own mountains rather than growing a second
  one beside each of the first, which is what re-sending for a retile would otherwise do.
  Placement rejects the clear-path tube exactly as generation does, so the way out stays
  feasible **by construction** — but a prop can still land on a player standing off-trail,
  and the answer is to **move the player, not to constrain the world**: `rescue_stranded`
  walks anyone a prop landed on — or anyone the ground rose under — back to the region's
  entry (the clear-path waypoint at its inner edge, open ground, level 0, on the route they
  were already following) and the server sends them a `movement.position_correction`,
  because the local avatar chases the snapshot exponentially and a teleport with no
  correction renders as a second-long slide with the camera along for the ride.
  **The trail is safe from the rescue, and that is the rule worth knowing**: the
  clear-path tube holds no prop and no raised ground by construction, so a player who
  stayed on the route is never moved and a Shift costs them only HP. Walking off-trail is
  what puts you somewhere the world can rearrange out from under you. Force damage is a **fraction of
  each hero's own max HP** scaled by the region's size, and a party wiped by one dies
  through `world_death` (the dungeon-trap path, renamed — it is now also how you die to
  the weather). **The `[biome_gate]` is checked SIDEWAYS too**: the gate that holds the
  tundra's armoured bruisers outward on the way out would otherwise let a Shift drop them
  onto the d80 on-ramp. Half of every Shift's picks are least-recently-disturbed so the
  churn cannot pool in one ring while the rest of the world becomes a museum, and half are
  uniform so it is not simply "it always lands where you aren't". Bounty marks, chests and
  raised stations survive: contesting a Shift is what BD-3's **anchors** are for, and
  `apply_shift` is the one place a pin will have to be consulted.

## Structures and anchors

- **WHAT PLAYERS BUILD IS ONE PRIMITIVE** (CANON D21/§W3, BD-2). A `Structure` is
  HP-bearing and destructible and a `function` tag varies its role —
  [`meld_proto::structures`] is the registry both sides read, `[building]` holds the
  magnitudes, and the handler branches on the function for its NUMBERS and nothing else.
  CANON is explicit that this is a discipline, not a convenience: *do not build towns,
  anchors, portals and camps as separate systems*. A new buildable is a row in that table.
  A `wall`'s `blocks` flag joins terrain in **`Arena::blocking_field`** — ONE list built in
  ONE place, because the alternative was tried and failed inside a single release: the
  collision line went into `step_creatures_with_aggro` and not into `apply_move`, so walls
  stopped creatures while players strolled through them. A comment saying "some call site
  will forget" does not stop a call site forgetting; a shared function does. It rides the
  snapshot as one `structure:<function>:<hp>:<building>` tag for the same reason.
  **You cannot wall someone in**, answered twice over: a blocking structure is REFUSED
  within `no_build_near_player` of anyone else (an anchor is exempt — it does not block, so
  it cannot pen anyone), and the spacing rule keeps a ring escapable
  (`min_spacing > 2 x (structure_footprint + player_radius)`, true by 0.6 units and by
  accident until a test made it a rule — one rings a player with the tightest legal cage
  and walks them out, another closes the gap to prove the first can fail).
  **And when something puts a player inside geometry anyway, the world walks them out**:
  `Arena::rescue_trapped` is the Shift's rescue with no event behind it, swept on
  `stuck_check_ticks`. Both rescues share one `trapped_at`, which reads `blocking_field` —
  two copies of "what blocks" drift, and the drift is invisible until a player is standing
  in the difference.
  Placement is validated BEFORE the stock is spent, and **nothing may be built on the
  clear path** — the route out is feasible by construction everywhere else, and a
  player-built wall across it is the one thing in the world that could seal the exit.
  A structure goes up weak and ramps to full, and the ramp never heals damage taken
  mid-build, or a besieged wall repairs itself for free. **Anyone may repair; only the
  owner may demolish** — hauling ore to a teammate's anchor is the co-op verb, while taking
  something down is a decision about someone else's work. MS-1's field benches are the one
  pre-primitive holdout; folding them in is `BD-6`.

- **AN ANCHOR IS PERMANENCE YOU KEEP PAYING FOR** (BD-3). It holds every section its
  `pin_radius` reaches and the Shift due there does not land — but it does **not change
  the schedule**, only the outcome: the cadence stays a pure function of the seed
  (§W2/§W5) and the suppression is the *event*, which is why a held Shift never reaches
  the replay log. Every Shift it turns aside takes `shift_hold_damage_fraction` of its own
  max HP, so an anchor nobody hauls ore out to falls on its own and hands the ground back.
  Without that, BD-3 would be "plant one, forget the region" — the opposite of the loop it
  is named for. Creatures do not siege structures yet (`BD-4`), so the weather is currently
  an anchor's only enemy.

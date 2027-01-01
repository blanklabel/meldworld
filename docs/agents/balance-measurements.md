# Balance: what has been measured

Party size, gear, raid bosses, the end fight and potions, with the numbers behind them. Read before you retune anything. Part of the notes indexed in [`AGENTS.md`](../../AGENTS.md).

## Creatures do not scale to the party

⚠️ **A CREATURE DOES NOT SCALE TO THE PARTY FACING IT, AND THIS FILE USED TO SAY IT DID.**
`encounter_party_scale` ([1.0, 1.9, 3.0, 4.4] on creature HP, indexed by hero count) is
**retired**. A creature's HP, attack, defence, speed and XP are fixed by its LEVEL, which is
fixed by its DISTANCE — and nothing anywhere reads how many heroes are standing in front of
it (`a_creature_is_the_same_creature_however_many_heroes_face_it`,
`nothing_about_the_party_reaches_the_creature_it_is_fighting`).

The old argument was that four heroes bring four times the damage, so a flat encounter makes a
full party's fights the shortest in the game. That is true, and **it is fine — a shorter fight
is what mustering buys.** Scaling the world to the party is what made depth mean less every
time a hero was added, and depth is the only difficulty axis this game has. So the early game
IS easy, and it balances later because you have to walk further to find anything.

**SO WHEN DO YOU REALLY NEED FOUR HEROES? MEASURED: AROUND d300 / LEVEL 24.**
`party_size_sweep` plays the real encounter the world generates nearest a ring, at the level
that depth grants, over FIVE worlds per cell — ungeared, no potions, attack-only, so read
every number as a FLOOR (gear is ~3.5x survivability and the starting kit ~42% more
effective HP again):

| depth | lvl | foes | 1 hero | 2 | 3 | 4 |
|---|---|---|---|---|---|---|
| 25-100 | 3-9 | 1 | won 5/5, 88-92% left | 5/5 | 5/5 | 5/5, ~100% |
| 150 | 13 | 1 | 4/5, 60% | 4/5, 74% | 4/5, 87% | **5/5, 96%** |
| 200 | 17 | 2 | 4/5, 42% | 5/5, 58% | 5/5, 82% | **5/5, 93%** |
| **300** | **24** | **3** | **0/5** | 3/5 | 3/5 | **5/5, 92%** |
| 400+ | 32+ | 4-5 | 0/5 | 0-1/5 | 0-2/5 | 1-4/5 |

The shape: **the first 100 tiles are a solo game**, one hero clears everything at ~90% health.
**d150-200 is where a lone hero starts losing fights** — still winnable, but on 42% health
against a party of four's 93%. **d300 is the wall**: a lone hero wins nothing, and only a full
party clears it comfortably. Past d400 the floor policy loses at every size, which is where
gear, skills and potions stop being optional rather than where the game ends.

⚠️ **The sweep levels the party WITH the depth (`base_run_level`), and real play does not.**
A continuous expedition reaches ~d1150 at level ~43, so a real player at d1200 is roughly
half the level this table assumes. The real wall arrives EARLIER than d300 for anyone who
walked there. ⚠️ And five seeds is not optional: the first cut sampled one world per depth
and read as non-monotonic (d400 lost at every size while d600 and d800 won), because which
species and formation stand nearest a ring is a coin toss — the same lesson recorded twice in
[`world-generation.md`](world-generation.md) and [`water-and-coast.md`](water-and-coast.md).

**The XP split is what keeps it honest.** A fixed creature pays a fixed pool, divided among the
heroes still STANDING: a lone hero kills it in four times the turns for four times the share,
so **XP per hero per unit of real time is identical at every party size**. Only fight LENGTH
moves. ⚠️ `fights_per_level` therefore reads as a hero's own effort — a full party needs four
times the fights, each about a quarter as long.

⚠️ **RETIRING IT MOVED EVERY AUTHORED BOSS NUMBER, and forgetting that would have been the
regression.** Gatekeepers and the end fight were tuned by PLAYING them with a party of four,
which met the 4.4x on top — so leaving those constants alone would have made the apex a
quarter of the fight it was measured to be. The old full-party multiple is folded into the
authored numbers instead (`gatekeeper_hp_mult` 5.0 → 22.0, `end_fight_boss_hp` 1000 → 4400),
where it now says what it means: **this is how big the boss IS**. Depth escalates it from
there. It is the same declaration `warbands` already makes one tier up — a boss says how many
parties it is for, and a lone hero loses to a Gatekeeper because they brought one hero, not
because the world resized itself down to meet them.

## Ward, gear and the deep measurements

⚠️ **`ward` from Mnd alone makes LEVEL the elemental defence, which is why the Aegis affix
matters.** Measured on
the end fight, adding ward took the geared party from 33 hero-turns to 43 (+30% survival) —
real, and it applies equally to a party wearing nothing, because Mnd does not come from loot.
Gear now gates *physical* ability damage through `def`; for gear to gate the elemental half it
needs a **ward affix**, which does not exist yet. That is the remaining piece of `EW-0`'s
gear-check story.

⚠️ **THIS PARAGRAPH USED TO SAY ABILITIES BYPASS ARMOUR. THEY DO NOT — verify against
the code, not against this file.** Every damage path except two goes through
`apply_ability_damage`, which subtracts `def` for physical types and **`ward`** for
everything elemental or psychic, then applies the target's `damage_modifiers`. The two
exceptions are deliberate and narrow: a **basic attack** subtracts `def` itself inside
`physical_hit`, and a **burn/poison DoT** is a fraction of the victim's OWN max HP, already
scaled to the target. Creature abilities are not an exception — they route through
`apply_ability_damage` like everything else.

**MEASURED, with the flag working** (`mcp/`, seed 424242, level-25 party, same two
`forest_bloom_stalker` at d308, `kit` policy):

| | ungeared | tier-32 |
|---|---|---|
| hero-turns | 85 | **47** |
| HP lost | 376 | **172** |
| heroes down | 1 | 0 |
| outcome | losing, boss at 72% | **victory** |

The decisive line is the same all-enemy ability landing on the same four heroes: **`-25, -26,
-7, -13` ungeared against `-0, -0, -7, -0` geared.** Gear does not merely blunt ability
damage, it can null it — and the per-hero spread tracks each one's own `def`/`ward`, which is
the mitigation visibly working target by target.

**How the false claim survived is the lesson.** Its evidence was "an ungeared level-100 party
lasted 26 hero-turns to a geared party's 25" — taken through `MELD_GEAR_TIER` while that flag
was **inert**: `flush_gear_loads` mirrored the empty Vault over the dressing a tick later, so
*both* sides of that comparison were undressed. A broken instrument produced a number, the
number became a documented rule, and the rule justified not looking again. Two errors holding
each other up, and the pair survived several releases.

⚠️ **The numbers above are from d308, and until `AX-6` the deep end could not be reached
at all — by the harness OR by a player.** `new_game {start_level: 100}` never booted, and the
cause was not the harness: `step_creatures`' **damage pass** scanned every creature for every
creature, so at d1269 (10,650 creatures, all of them retained because the world streams
outward without bound) that was ~113 million pair tests per 100 ms tick and **1,708 ms a tick
in release** on a single-task loop. Now 7.5 ms. **It was the same bug as the one already fixed
in the movement pass twenty lines above it** — one rule, two call sites, one fixed.
`the_creature_step_stays_linear_in_the_creature_count` holds the scaling as a ratio.

**MEASURED AT LEVEL 100 once it booted** (`mcp/`, seed 424242, d1269, the same seeded
`bog_stinger` pack — a 4,550 HP minion beside a 17,213 HP leader — `kit` policy):

| | ungeared | tier-32 |
|---|---|---|
| hero-turns | 62 | **40** |
| HP lost | **641** | **173** |
| heroes lost | 1 (the psyker) | 0 |
| outcome | victory | victory |

**3.7x less damage taken**, which corroborates `EW-0`'s long-standing "gear buys 3.5x
survivability" — a claim that was *right all along* and could not be checked until the deep
world became enterable. Set against the stale note it replaces ("ungeared 26 hero-turns to a
geared 25"), the real figures are 62 against 40 turns and a 3.7x damage gap.

The lesson worth keeping: a deep measurement had never been taken because the deep world
could not be *entered*, and that is why every number in this file about deep content came from
the shallow end. Any deep claim written before `AX-6` should be re-measured rather than
trusted — including the ones in this file.

## The end fight

**AND THE END FIGHT HAS NOW BEEN FOUGHT** — the first time, by anyone. Reaching it took two
more fixes (`AX-7`): the deep start landed 600-1,811 units of arc off the world's own route,
and `MELD_END_FIGHT_AT` did not compose with `MELD_START_LEVEL` (the frontier pump streamed
with the un-overridden balance, so the fight went to d3200 whatever the flag asked for).
Level-100 party, seed 424242, the three bosses at d1300, `kit` policy:

| | ungeared | tier-32 |
|---|---|---|
| hero-turns | 23 | 20 |
| HP lost | **2,141 — the whole party** | **624 of 2,141** |
| outcome | **DEFEAT** | **victory, 71% HP left** |

The gear check is the decisive fact about this encounter: the same party against the same
three bosses loses everything undressed and wins comfortably dressed. ⚠️ It is the authored
STATS at a shallower level, though, not the whole authored fight — `set_piece` fixes hp/atk/xp
absolutely, but `def`/`ward`/speed still ride the placement distance and the deep-gated
abilities come online by monster level, so the real d3200 bosses carry ~1.7x the defence
(`(1 + d/500)^0.7`: 4.15 against 2.45). Treat the table as a **lower bound**.

## Raid bosses

**A RAID BOSS DECLARES HOW MANY PARTIES IT IS FOR.** `gatekeeper_hp_mult` was 10x and
commented "sized to the party over a merge", so every gatekeeper was secretly a four-party
boss and none of them said so — measured, a level-40 party ground a 66,792 HP gatekeeper for
**464 turns**. The scale is declared now ([`meld_proto::warbands`](../../shared/meld-proto/src/warbands.rs)):
1 party unlabelled, **Colossus** (2), **Leviathan** (3), **Worldbreaker** (4), capped there
because `merge_cap_parties` is 4. ONE number is the source of both the size and
the name, so they cannot disagree about how big the fight is. HP and XP ride the count and
**attack does not** — a raid boss is a longer fight for more people, not one that one-shots
whoever arrives first. `gatekeeper_hp_mult` is **per party** (22.0), because a boss must stay a
real fight for ONE party (`outgrowing_a_fight_lets_you_stomp_it` holds parity to 20+ rounds).
⚠️ **The reason a static multiple works: NOTHING ELSE scales a creature to the crowd in front
of it** — a sixteen-hero merge faces the pool this constant and `warbands` declare, while
bringing 4x the damage, which is what makes "sized for N parties" expressible as HP at all.
⚠️ **22.0, not the 5.0 it read while `encounter_party_scale` was live**: every measurement
behind that number was taken by a party of FOUR meeting a further 4.4x, so retiring the party
ramp without folding it in here would have made every boss in the game a quarter of the fight
it was tuned to be. It rides the snapshot as a `parties:<n>` marker in
the same SET as `boss:`/`held`/`clash`/`quarry`, and the plate shows it TOPMOST — the only line
up there a player has to act on before engaging.

**AND THE WIDE HALF OF ITS KIT DOES RIDE THE COUNT, AND HAS TO.** "Attack does not scale" is
an argument about SINGLE TARGETS: a swing lands on one hero, so scaling it deletes whoever
arrives before the merge fills. Followed through, the same reasoning is the argument FOR
scaling the wide half — **a single-target blow is divided by the crowd in front of it and an
all-enemy one is divided by nothing.** So the raid tier as first shipped made a boss *easier*
per hero the more help you brought. Measured over five seeds, **12.5%** of an unlabelled
gatekeeper's turns go wide, which puts a Worldbreaker at sixteen heroes on **52%** of the
per-hero pressure that boss applies to a lone party — while carrying 20x the health. Four
times the damage went in and each hero felt half the answer back.
`Fighter::raid_parties` buys **CADENCE, never magnitude**: the party-wide rows come
round sooner and are rolled oftener (`[encounters] raid_wide_*_per_party`), every number a
hero takes is the one an ordinary gatekeeper deals, and the telegraph is never shortened.
That is what makes it safe where scaling attack is not — nothing here can turn a hit into a
one-shot.
⚠️ **THE BIAS IS APPLIED TO THE ROLL, NEVER TO THE POOL, AND THAT IS LOAD-BEARING.** An
ability's authored `weight` is read for a SECOND purpose — `signature_ability` picks the
rarest one as `CN-7`'s rebuke — so scaling weights in the kit silently changes what counts as
a boss's signature, and changes it in the worst direction: the rows a raid tier makes common
are exactly the wide capstones. Measured on the roster, five of ten bosses had their rebuke
downgraded from their apocalypse (SERMON OF SILENCE, THE DEPTHS RECLAIM, IRONMAW RAMPAGE,
COLLAPSING SORROW, ASHFALL APOCALYPSE) to a small single-target poke, so a **Worldbreaker
answered an interruption more weakly than the ordinary version of itself**. The pool stays
authored content and the encounter biases how it is rolled; magnitudes, telegraphs and level
gates are then untouched *by construction* rather than by test. A raid tier changes how often
you see an ability, never what an ability IS. Measured wide share climbs **12.5% → 23.5% → 32.9% → 41.8%** across the four rungs,
taking a full raid to ~132% of the one-party baseline per hero and an under-manned party to
~164%. The test **plays the fight** and asserts the RATIO (`per_hero`), never the rates.
⚠️ **The heroes in that harness must actually SWING**: a defending party never drops the boss
below its own `hp_threshold_pct` rows, so its enrage half never unlocks and the wide share
reads low. Playing it is also the only thing that found the gap below — three bosses in ten
(`sepulcher`, `rustfang`, `gloamhound`) had their ONLY party-wide ability gated at level 45
while `gatekeeper_min_distance` puts the first gate boss at 24, so a third of Worldbreakers
were labelled raid bosses that could only ever hit one hero at a time. Existence in the pool
is not reachability: `every_boss_can_go_wide_at_the_level_a_gatekeeper_is_first_met` derives
the rung from balance and rejects an hp-gated row as the answer.

⚠️ **A BOSS RIDES THE WIRE AS ITS HOST CREATURE.** `become_boss` sets `boss_kind`, but the
overworld snapshot tag is `mob:<monster_kind>:<faction>` and nothing carries the boss identity
out — so an end-fight boss, a Gatekeeper and an FS-4 named bounty boss all render as ordinary
wildlife until the battle starts, where `boss_kind` finally drives the fighter's kit and name.
It is the `pack:` lesson again: a token nothing renders is a token that does not exist to the
player. Note for harness work: `look` shows the `encounter_class` bracket, so the only way to
find one from outside is `[world_end]` / `[gatekeeper]`, never the name.

## Potions, and how to tune

**A potion heals a fraction of the DRINKER's max HP, so who drinks it is a real decision.**
`item_heal_fraction` is 0.4, which is 417 HP on a level-100 Phoenix Guard (1042 max) and 113
on a Psyker (282) — the same bottle, 3.7x apart. A hero may pour one into somebody else (the
engine takes `ally_target`, and the client's Item row opens the ally picker), and the pouch it
comes from is the ACTING hero's, because the shared bag is out of reach in a fight. So triage
means "where does the most HP come back", not "who looks worst": healing the
proportionally-worst hero measurably turned a won end fight into a loss at 67%. Starting
potions are dealt into pouches round-robin, so the kit is ~1130 HP of healing on a 2648 HP
party — **any combat measurement that does not drink understates the party by ~42%**.

**Tune against a PLAYED fight, not a spreadsheet** — `mcp/` exists for this and a run costs
about a minute. The end fight shipped impossible three times from arithmetic, and the last
time the arithmetic was *correct*: its test asserted "clears in 15-35 rounds" and "survives
3-8 hits" side by side and never divided them. A balance test that checks two magnitudes
independently has not checked the fight; assert the RATIO.

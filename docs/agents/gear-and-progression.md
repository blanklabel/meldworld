# Gear, unlocks and progression

What falls and burns, affixes, party slots, hubs and levels, hero names. Part of the notes indexed in [`AGENTS.md`](../../AGENTS.md).

## What a hero's death costs

**A HERO'S DEATH IS WHAT COSTS YOU, NOT THE RUN'S.** The durability tax is charged per
FALL on that hero's own equipped insured pieces (`insured_death_decay`, CANON D6), so a
party that loses a hero and wins anyway still pays — which is what makes repair a standing
cost rather than a bill only a lost dive presents. It used to fire on the run's terminal
transition and chew *every* hero's kit, so a careful player never met the sink at all. A
**wipe is not a case**: it is four heroes falling, so the whole-player path is gone rather
than sitting beside the new one and billing the same deaths twice. A fall is **counted** by
the engine at the one Ko point (`Battle::fall`), never inferred from `hp == 0` at battle
end — that read cannot tell a hero raised and killed again (pays twice, compounding) from
one who fell once, calls a hero still down from the *last* fight a fresh casualty, and
counts a party that **fled** as dead, since fleeing clears `alive` with everyone alive. The
two deaths with no battle to end — a dungeon trap and a Shift's Force blast — credit the
same tax through the same write.

## Gear and affixes

⚠️ **AN AFFIX ON GEAR YOU FOUND THIS DIVE USED TO DO NOTHING.** The fold from affixes to
stats lived in `meld-db`, so it only ever ran on VAULT rows; run loot reached the fight
through `effective_gear_bonus`, which copied `atk`/`def`/`spd` and dropped everything else —
no brand, no ward, no synergy, no keyword, for the whole dive you were carrying the piece.
Worst for the **EPHEMERAL** tier, which only ever exists inside a run and burns on the way
home: its entire affix payload, the widest in the game, could never once apply. It is one
function now (`meld_proto::equipment::fold_affixes`) called by both paths, and a weapon found
this dive contributes its FAMILY too, or a bow you just picked up does not reach. Same shape
as the twice-declared `GearBonus` below: a property that reaches the Vault and not the fight.

**`equipped_hero_slot` DOES NOT SAY A PIECE IS WORN** (`DG-73`). A found piece takes the slot and
the stored one keeps its hero while it is set aside, so the menus ask `overlays::wearing`, which
follows the server's `without_displaced`. The starting kit is one "Novice Blade" for every class;
`icons::piece` names and draws it as what its wearer really holds, and it fights as that too
(`equipment::starter_weapon`, `DG-75`).

**AN AFFIX POOL WITH NOTHING RARE IN IT HAS NOTHING TO CHASE.** Draws are **weighted** by
affix class (`[affix] weight_stat` … `weight_synergy`) and taken **without replacement**.
Both halves were wrong: a uniform pool put every reachable key on 32-34% of a deep
legendary, so `brand` — which decides what damage type your attacks ARE — was exactly as
common as `masterwork`, extra durability; and the loop `continue`d past a duplicate key,
silently eating the line, so a nominal 5 delivered 4.29 and the gap grew with the count.
Filler sits at 1.0 and the build-defining classes below it, which puts an element at ~13%
and a keyword or synergy at ~9% of a standard legendary. The test asserts the **ordering**,
never the rates — the weights are `[TUNABLE]` and the shape is the rule.

**EVERY FIELDABLE CLASS HAS EXACTLY ONE KEYWORD AFFIX**, and each lands on a state the
engine already models rather than new machinery: the Explorer's `pace_setter` (gauge
part-filled at battle start), the Hunter's `adrenaline_primed`, the Psyker's `focus_slot`,
the Resonant's `mender_regen` (points of max HP on its innate regen — the only innate regen
in the game), the Shifter's `runner_dodge` (PERMANENT dodge, not the decaying Evasion boon
anyone can roll), the Phoenix Guard's `undead_bane` (read off the ATTACKER, since it is the
wearer's zeal), the Smithwright's `tempered_start` (walks in already Tempered) and the
Keeper's `grafted_bloom` (spell power, because its damage rides Mnd). It was a two-class
feature for a long time, so six of eight classes drew from a pool with no twist in it at
all; `every_class_has_exactly_one_keyword_affix` reads the roster rather than a list.

**EPHEMERAL IS THE BUILD-DEFINING TIER, AND IT BURNS TWICE.** It goes when you reach the
city (any way home — extract, walk in, or abandon) **and when the hero wearing it falls**,
which is the same trigger `GR-2`'s durability tax uses. That double risk is what pays for
what it grants: `[affix] count_ephemeral_bonus` extra affixes on top of its rarity's count,
so the tier's gift is **width** — the widest build in the game, holdable for one dive, on a
hero that survives — rather than the bigger single number `ephemeral_power_mult` already
gave it. An ephemeral piece is **never Common** (structural, not a tunable: a common carries
zero affixes, and a piece that burns twice for one inflated stat is worse than the drop
beside it). The per-fall burn is RUN-side (`PlayerRun::burn_equipped_ephemeral`) because gear
found this dive does not reach the `gear` table until extraction — the piece it matters most
for lives only in the run — and it takes **that hero's own equipped pieces only**. Every
surface that reports a fall names what burned (`GearWorn.ephemeral_burned`): a cost the
player is never shown reads as the game cheating, and this is the largest one in the game.

**A GEAR DROP IS ROLLED FOR A CLASS SOMEBODY CAN PLAY.** `meld_world::CLASS_KEYS` is the pool
`roll_creature_loot` picks a drop's `class_key` from, and every drop is class-LOCKED
(`can_wear` refuses another class's piece), so the pool and the fieldable roster have to be
the same set. They were not: it held five classes with no kit, no stats and no unlock
(`dragoon`, `sage`, `ranger`, `alchemist_knight`, `bard`) and **omitted the Hunter** — so five
drops in twelve were wearable by nobody alive, a Hunter hero could never find a single piece
of gear, and a synergy affix could name a `bard` ally that can never be in a party. It is the
eight fieldable classes now, held against `meld_proto::unlocks` by
`every_fieldable_class_can_find_gear` (which also refuses a class with no authored nouns, or
its drops are all called "Trinket"). A class added to the roster and not here is a hero that
can never find loot.

⚠️ **`GearBonus` is defined TWICE** — `meld_db::GearBonus` and `meld_run::GearBonus`, bridged
by `effective_gear_bonus`. A property added to one and not the other is a bow that reaches in
the Vault and not in the fight.

## Party slots and unlocks

**THE PARTY SLOTS ARE ONE LADDER** (`DG-107`): any ONE hero at level 10, 20 and 30 opens the second,
third and fourth. Never ask for several heroes at a level to open a slot: encounter XP is a fixed
pool split among whoever stands, so a bar for N heroes costs N times the fights. The last stand on
the Sunken Garden's floor 6 gives no slot; it opens The Underfold (`delve_underfold`), and a party
gets there with four.

**The two crafters are earned by gathering, and a delve is enough** (`DG-166`): any ore earns the
Smithwright, emptying one node earns the Keeper. Both need the third slot first.

## Towns give services, not levels

**LEVEL AT DISTANCE IS RETIRED — a town grants SERVICES, not levels** (PG-2 → `BD-5`).
There is one departure point, the **Center Hub**, and it starts every hero at level 1. The
six authored deep hubs (d500 … d3250) and the `vanguard` "have you been there" gate are
gone, along with the idea behind them.

**The longer you are out there, the stronger you tend to be.** Level comes from XP earned on
the expedition, never from where you set off — which is why `AD-7` prices punching above your
weight. A **player-built forward town** is worth building for what it lets you *do*: rest at
an **inn** across sessions, **swap party members**, **resupply**, and buy an **NPC garrison**
with chits. Players do not log off mid-dive, so an inn is a **save point that can be
destroyed** — if the town falls while you are resting in it, you go with it. That one rule is
what makes the garrison worth paying for, and it makes depth *accumulated risk*: the deeper
you are, the more session boundaries your town has to survive.

The authored ladder was also self-defeating, not merely unfashionable: **d3200 ground demands
~level 251** to survive four basic hits from a *standard* creature (a level-100 hero survives
**1.4**), and levels are dive-scoped — so the d3250 hub could only be unlocked by a party
that had already walked to d3250 at level 1. It required what it was meant to grant. Supply
(`1 + 0.078d`, linear) does clear the terrain's quadratic demand at every old rung, crossing
at **d≈3350**; that crossing is the real reason ~d3250 is the structural end of the game.

⚠️ **`base_run_level` / `hubs::start_level` are now DEV/QA instruments only.** Nothing in
play reads them — they are the inverse of `MELD_START_LEVEL`, which sets a DISTANCE and lets
the level follow, and they are how deep content is measured at all. Held against each other
by a distance sweep. **Watch the arithmetic before flattening anything:** level costs are
stated in FIGHTS (`fights_per_level` climbs 2 → 21 by level 100, then **plateaus** to 31 at
the cap) and deep fights are 4.4-creature packs, so a *continuous* expedition reaches only
~d1150 / level ~43 in four hours, and the whole 1 → 255 climb is ~5,100 at-level fights
(~127 hours). The inn is what makes that a ladder instead of a wall — the session boundary
was the problem, not the curve's shape.

## Heroes: names and stats

- **Names persist per account** (`heroes` table, one row per slot; seeded on register).
  Loaded into the session on connect (`flush_hero_loads`), attached to the run, and
  ridden into battle on each ally combatant's `statuses` as `name:<name>`. Rename via
  `run.rename_hero` (realtime — updates the run + session + persists + re-sends the
  roster) or `PUT /v1/heroes/:slot`. The party builder / inventory party screen edit them.
- **Attributes live on the party screen, not the battle HUD.** The server sends the
  caller's roster (`run.party` → `HeroView` name/class/level/Str/Mnd/Dex/Wll/HP) at run
  start and on level-up; the client shows it in the inventory overlay. The battle cell
  deliberately omits stats.

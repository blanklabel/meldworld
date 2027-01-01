# Classes, abilities and perks

Every class, the ability registry, how kits are built, overworld perks, and levelling. Part of the notes indexed in [`AGENTS.md`](../../AGENTS.md).

## The classes

**Classes** (per-hero; stats in `[player.<key>]`, kit in `meld-battle`):

- **Explorer** — the **default** class: the Explorers map and anchor the unstable world
  ([`docs/lore/factions.md`](../lore/factions.md)). Its kit is **tempo and stability**
  rather than burst, and its opener is a **mark**, not a bigger hit: Trailblaze blazes its
  target so *every* ally hits it harder for a window (`marked`, `[battle] explorer_mark_*`)
  — the order whose belief is that nobody accomplishes it alone should be paid for helping.
  Then Field Dressing (L5), Misdirection (L10, the creature is **distracted**: it swings wide and
  the party can leave), Stable Ground
  (L20, party Barrier — deliberately **not** an Anchor: that is the setting's load-bearing
  artifact, takes three orders to make, and only an Explorer of Serin may set one), Safe
  Passage (L35, party **Evasion** — the Guides get you through untouched, they do not
  bandage you afterwards), A World Known (L50, a real **haste** — every ally's gauge fills faster while it holds),
  **Now** (L75, the Globemaster's one call per fight: every ally acts *immediately*,
  refused on the second ask), and **The World Entire** (L100, every enemy marked AND the
  party hastened in one turn). See
  `Battle::resolve_explorer_kit`.
- **Hunter** — the martial baseline (disposal-of-dangerous-creatures guild).
  Front-line bruiser with the standard Attack / Defend / Item / Skill menu. It has no resource
  until it earns one: each basic **Attack** banks **Adrenaline**, and **every** skill SPENDS it —
  Power Strike (heavy hit), Second Wind (L5, self-heal), Snare (L10, damage + ATB-gauge drain),
  Frenzy (L20, biggest hit, biggest cost), Crushing Blow (L35, *upgrades* Power Strike) and
  Apex Predator (L50, *upgrades* Frenzy — the same blow against every enemy). Past 50 it
  learns only **once-a-fight calls**, never more DPS: Iron Lung (L75, a deep self-heal that
  leaves Regen) and Pin the Prey (L100, the whole pack snared at once). A skill is rejected
  unless its Adrenaline cost is banked.
  See `Battle::resolve_hunter` (the Adrenaline resolver, shared with nothing else).
- **Psyker** — psychic channeler. Instead of the martial kit it manages **Foci**: Gravity Well
  (armour-ignoring damage tick), Kinetic Aegis (L5, grants **Barrier**), Mind Spike (L10,
  stronger), Temporal Anchor (L20, drains the enemy's ATB gauge), out through Kinetic Wave
  (L35), Thermal Flux (L50), Matter Dissolution (L75), Phase Shift (L100), Dominate Mind
  (L150), Reality Collapse (L200) to **Event Horizon** (L255, no enemy gauge may pass
  halfway while it is held). See `Battle::resolve_psyker`.
- **Resonant** — healer, and **the best healer by rule**: nothing else may out-heal it
  (`the_healer_is_the_best_healer` holds the Keeper's and the Smithwright's numbers under
  its own). Innate **Regen**, plus ally-auto-targeting skills: Transfuse (L1), Regen Boon (L5)
  and Ward (L10, **Barrier**), all three paid from its own HP (`DG-168`), out through Mend All (L20),
  Sanctuary (L35), Revitalize (L50), Lifewell (L75), Bloodbond (L100), Martyr (L150) and
  Eternal Bloom (L200) to **Second Life** (L255, once a fight: a *fallen* ally stands back
  up). See `Battle::resolve_resonant`.
- **Shifter** — rogue / fortune-explorer ("Runner"). Fast, fragile front-line skirmisher and the only
  class with innate dodge (base Dex clears the dodge floor). Str/atk-driven kit: Backstab (heavy strike
  that pierces most armour), Flicker (L5, self **Evasion** blink), Steal (L10), Ransack (L20,
  damage + drains the enemy's ATB gauge), then its upgrades — Mug (L35, *upgrades* Steal) and
  Assassinate (L50, *upgrades* Backstab, ignoring armour *entirely*). Its one deep call is
  **Grand Larceny** (L100, once a fight: a Mug against every enemy, and every pocket picked).
  See `Battle::resolve_skill` (the `flicker`/`backstab`/`ransack` arms).
- **Smithwright** — **The Foundry's** builder, and the first of the two profession
  classes (MS-1). A front-line support: Hammer Fall (a staggering blow with the tool
  itself), Quench (L5, self **Barrier**), Plant the Bulwark (L10, **party** Barrier),
  Tempering Blow (L20, an ally's atk for the fight), Slag Spray (L35, all-enemy,
  armour-ignoring), The One True Forge (L50, party heal + Barrier), Anvil Chorus (L75,
  Tempering Blow for the *whole* party) and The Great Work (L100, party heal + Barrier +
  atk together). Out of combat it is
  the class that **raises the field forge**, and a second Smithwright in the party makes
  the anvil's rhythm easier for whoever is working it. See `Battle::resolve_smithwright`.
- **Keeper** — the **Order of the Open Flower's** grower, the other profession class. A
  between-fights mender: Thornlash (damage + gauge drain), Poultice (L5, heal + Regen),
  Bloomfield (L10, **party** Regen), Root Snare (L20, damage + a long wait), Vital Draught
  (L35, Barrier + Regen), Terra's Gift (L50, party heal + Barrier + gauge), Thorn Grove
  (L75, the order's only all-enemy answer: Mnd damage + a drain on each) and World Tree
  (L100, party heal + Barrier + Regen). Its damage
  rides **Mnd**, not Str. Out of combat it **raises the alembic**, whose regen field is
  the only rest a party without a Resonant gets. See `Battle::resolve_keeper`.
  *Both now have their own 8-direction sprite set (`CL-3`), as does every other fieldable
  class — the Explorer's folder used to be a byte-copy of the Hunter's, and four orders
  had no folder at all and silently wore its coat through `class_frames`' fallback.*
- **Iron Hull** — the **Order of the Iron Hull's** ascetic monk: **no armour and no
  weapon**. It wears Light or Robe, fights with bound hands (`Gauntlet` — wraps, not a
  held thing, landing the same Blunt as `UNARMED_ATTACK_TYPE`), and survives by not being
  hit. Deliberately NOT a second Phoenix Guard: the Guard stands still and absorbs, this
  order rides a blow and returns it (the **Doctrine of Equilibrium**).
  ⚠️ **Its Dex MUST clear `dodge_dex_floor`** — that check is a `<=`, so a dodge class
  written at exactly the floor has its whole defensive plan evaluate to ZERO, silently.
  It shipped that way for one commit: unarmoured, unarmed, and undodging.
  **UNARMORED DEFENCE** is the other half (the D&D monk's): `def` gains a per-level term
  nothing else has, sized to out-climb plate slowly — which does not dethrone the wall,
  because the Guard still has far more HP and heavy armour carries `weight_profile`
  resistances a robe does not. Equal `def` is not equal toughness. Every damage multiplier sits *below* the
  Guard's and is paid back in TEMPO — Oar-Fighter, Sea-Legs (L5, self Evasion), Swell-Step
  (L10, damage + drain), Structural Rooting (L20, the heaviest self Barrier in the game,
  bought by giving up mobility), Kinetic Shock (L35, takes the turn outright), Hull
  Resonance (L50, party Barrier), **The Resonant Wake** (L75) and **Toll of the Deep**
  (L100). Its structural trade is the **acoustic** half: both capstones land as
  `Ethereal`, the only sound-shaped damage in the game, so a melee order with no armour
  owns the one martial answer to a back rank that is not a bow. See
  `Battle::resolve_iron_hull`.
- **Rift Knight** — the **Wall Defense Force's** Rift Drop-Trooper: a dragoon whose leap
  is a TELEPORT. **Polearms only** — the issued shock lance, two-handed, so no off-hand
  and (since `Spear` deliberately does not reach) no ranged answer at all. That is the
  class rather than a gap in it: a drop-trooper does not shoot over the front line, it
  teleports past it. Blink Lance → Kinetic Payload (L35), Recall Blade (L5), Dimensional Dive
  → Breach Point (L50), Blast-Gate Lockout (L20, party Barrier), and the two deep calls,
  Phase Delay (L75) and Grand Cataclysm (L100). **`Fighter::phased_until` is the
  primitive**: the knight leaves the field entirely — unreachable AND unable to act —
  which is what lets it carry the highest single-target numbers in the game, because its
  damage-per-turn is nothing like its damage-per-blow. Tune
  `rift_knight_dive_untargetable_ticks` before any multiplier: the window buys survival
  and costs tempo at once. Its four single-target skills (`footwork::Move::Behind`) come out behind the
  target and stab it in the back, for `behind_damage_mult` if it is winding up (`DG-171`). See `Battle::resolve_rift_knight`.
- **Phoenix Guard** — the Last City's **anti-undead** order. The tankiest, slowest class
  (most HP + armour, no dodge), and every damaging ability of theirs hits **undead**
  `phoenix_guard_undead_mult` harder. Its ladder is the order's rank ladder: Silvered
  Strike (Initiate), Rite of Rest (Purifier L5, self **Barrier**), Holy Censure
  (Exemplar L10, zeroes the gauge), Purging Light (Luminary L20, **all-enemy**), Unbroken
  Vigil (Redeemer L35, **party** Barrier), Eradication (Apotheosis L50, an execute that
  scales with the target's missing HP), Hallowed Ground (L75, all-enemy damage that zeroes
  *every* gauge) and Phoenix Ascendant (L100, heavy all-enemy fire + party Barrier). See `Battle::resolve_phoenix_guard`.
  *The kinetic/oar kit it used to carry belongs to the **Order of the Iron Hull**, a
  future monk class whose `iron_hull` key is reserved.*

**PHASING IS NOT DEATH AND NOT FLEEING.** A Rift Knight mid-Dive is removed from reach and
from the queue, and it must be modelled as neither of the two things that already remove a
fighter: flee clears `alive`, so a diving hero would count toward a **party wipe and end the
fight its own ability was meant to win**. `Fighter::phased_until` is its own flag, enforced
in `choose_target` — server-side, like the blindness cull, because the client is not the
thing deciding who a creature swings at. And the reach filter **falls back to the full list
when it would empty**: a party of four Rift Knights can all be gone at once, and a creature
with nobody to swing at is the same unbounded soft-lock a gauge CAP causes. Being
unreachable is worth a turn, never the fight.

## Adding a class

**A CLASS IS TEN PLACES, NOT ONE.** The kit is the visible half; the rest is what makes it
fieldable at all, and most of it fails loudly if you forget (which is the point). The enum
variant, `[player.<key>]` stats, weapon families + armour weights, the `class_key` mapping,
the kit in `meld-battle`, an `ability_effects` arm, an **unlock** (a class with no trigger
can never be played), **`meld_world::CLASS_KEYS` + authored gear nouns** (or the class can
never find loot), **exactly one keyword affix**, and an **overworld perk**. The battle menu
and targeting need nothing: both read `meld_proto::skills`, which is the
never-reintroduce-a-list-of-ability-keys rule paying for itself.

New classes: add the enum variant (`meld-proto` `CharacterClass`), `[player.<key>]` stats +
any `[battle]` tunables, the `class_key` mapping (`meld-run`), the kit in `meld-battle`, and the
client menu branch (`menu_entries` keyed off the active hero's `class:` status).

## The ability registry

**Abilities are one registry.** [`meld_proto::skills`](../../shared/meld-proto/src/skills.rs)
owns every ability's key, name, owning class, unlock level, **org rank**, **description**
and **`target`** (Enemy / Ally / Caster / AllEnemies / Party). The server gates on it, the battle menu builds its rows and tooltips
from it, and the party screen lists each hero's ladder from it — so a kit is defined
once, **in ladder order** — `skills_for_class` sorts by unlock, because the table is
written in authoring order and the Explorer's `Now` (49) sits above `A World Known`
(36) in it.

**Nobody stops learning, and the archetype governs WIDTH not depth.** Every class learns
something at **50 and again at 100** — five of the eight used to stop at 25
or 36 against a level cap of 255, so levelling stopped paying for most of the roster. What
still separates a martial class from a caster is how it gets there: a **martial** class
(Hunter, Shifter) climbs via `upgrades`, so Frenzy *becomes* Apex Predator and its menu
stays lean; **hybrid** may field 8 and **caster** 11 (`menu_width`). A martial class's
*repeatable* rows stop improving at 50 — everything it learns after is a **once-a-fight
call**, not more DPS, which is what "it scales on gear" means mechanically. Tests hold both
halves.

**A once-a-fight call is spent CENTRALLY** (`resolve_skill`, on any successful resolve), not
by each arm remembering to push its own key — that was a list, and an ability left off it is
simply infinite. `is_once_per_battle`: Now, The World Entire, Iron Lung, Pin the Prey, Grand
Larceny, Hallowed Ground, Second Life.

**Two hand-written lists used to shadow this registry, and both had gone stale.** The
engine dispatched `resolve_skill` by a per-class list of keys, where an unlisted ability
fell past every arm and returned "unknown skill" — a row that is in the menu, costs a turn
and does nothing. The client picked targeting from another list that still named the Iron
Hull's `root` / `toll_of_the_deep`, so the Phoenix Guard's self-cast Rite of Rest and its
all-enemy Purging Light both asked the player to aim at a single creature. Both now ask the
registry (`skill_owner`, `target_of`). **Never reintroduce a list of ability keys** — a
list is a list a new ability gets left off, silently.

**Unlock levels are ROUND** — `skills::RUNGS` = 1 / 5 / 10 / 20 / 35 / 50 / 75 / 100 / 150 /
200 / 255. Squares (1/4/9/16/25/36/49) are retired: a player counting to their next ability
should count in tens, and `49` was the only thing standing between the deep rung and a
legible **50**. `ladder_top` is 255 for a caster and 100 for everyone else — so each new
ability costs a step up in commitment rather than an ever-flatter trickle. A test holds
EVERY class in the registry to it: a hand-written list of classes is a list a new class
gets left off, which is exactly how the Smithwright and the Keeper shipped on
1 / 4 / 12 / 20 / 28 / 36. The **org ranks** are a separate, far slower ladder
(1 / 25 / 65 / 115 / 165 / 215) and gate nothing — they are standing, not power.

**A description without a number is flavour.** The registry can only say what KIND of
thing an ability is — magnitudes are `[TUNABLE]`s and `meld-proto` is shared with a
client that has no `balance.toml` — so every row read as mood: "A heavy blow. Spends
Adrenaline." never said 40 of 100, and you could not tell Power Strike from Frenzy
without pressing one and being refused.
[`meld_run::ability_effects`](../../server/crates/meld-run/src/ability_effects.rs) formats the
magnitudes from balance and they ride the roster (`run.party` → `abilities`), so the
battle tooltip and the Abilities panel both show prose then numbers, and a retuned
`[TUNABLE]` retunes the tooltip. A new ability with no arm there **fails a test** rather
than shipping a blank line. The two halves also have to agree: the registry had shipped
Sanctuary promising Barrier while granting Regen, and Revitalize advertising "no HP cost
to you" while charging 30% of the heal — `the_prose_and_the_numbers_agree` is what
catches that now.

## Perks outside a fight

**Crafters have a SECOND ladder, and it is the perk system.** Every class earns an
overworld perk that scales with run level — the Explorer's lantern and map, the Hunter's
prey-sense (level, HP, battle gauge — and threat sense, which is the same eye at range),
the Shifter's Shift-sense, the Resonant's walking
regen, the Phoenix Guard's bulwark — and the two PROFESSION classes had none at all, which
is the pair whose whole identity is what they do between fights. `compute_perks` is now a
free function (it reads only balance) so it is unit-tested, and
`no_class_walks_the_overworld_with_nothing` reads the class list off the registry rather
than a hand-written one, because the two that were missing were missing for a whole
release and nothing said so.

- **Smithwright** — *Prospector's Eye* (ore veins revealed past the interest radius),
  *Efficient Setup* (benches raise quicker and cost less stock), *Travelling Forge*
  (packing one up returns the WHOLE stock, not the salvage), *The Long Shift* (its benches
  serve extra jobs before they are spent).
- **Keeper** — *Forager's Path* (reagent beds revealed at range), *Green Thumb* (a tick
  sometimes pays two units), *Rooted Ground* (the alembic's regen field reaches further and
  heals harder), *The Whole Vein* (a unit sometimes costs the bed no stock).

**A PERK SAYS WHERE IT WORKS, BECAUSE THE FIRST RELEASE IS A DELVE** (`CL-4`).
`compute_perks` was written for the overworld, and in a delve half the roster's perks read
fields a delve never fills: the Hunter's intel tiers, the Shifter's entrance and item sense,
the Psyker's pin (it read `arena.monsters` only), the crafters' node sense, the Rift Knight's
ledge drop. [`meld_proto::perks`](../../shared/meld-proto/src/perks.rs) is the registry: every perk
carries a `Venue` (delve / world / both), the class cards print it (`class_blurb`), and
`every_class_has_a_perk_in_a_delve` reads the class list off `skills::all_classes`. The delve
halves are all server-side reads of the delve's own state: a Hunter's plate gets a pack's
size and kinds and a boss's weaknesses (`group:`/`kinds:`/`weak:` tokens), a Shifter marks
the floor's stairs explored and reads a chest's EXACT contents (the roll is seeded per player,
so reading it is the opening it will make), an Iron Hull's party is sent packs behind walls,
a Psyker pins a PACK (`PackBody::pinned_until`, skipped by `step_packs`) into a Surprise, and
a Rift Knight is never ambushed. ⚠️ **Benches stand in a delve now**: a `Station` carries
`delve: Option<(key, floor)>`, `station_at`/the overworld snapshot/the world save all ask
`in_world()`, and `close_delve_benches` drops them when the delve ends — a bench placed at
the frozen overworld avatar while its owner stood on floor 3 was the bug that forced the
question. **Ask `bench_site(pid)`, never the avatar**, for where a crafter is.

**A passive must not do the job the class is FOR.** The Resonant's walking regen used to
mend the whole party between fights, so a party carrying the best healer in the game never
needed healing and its kit went unspent. It now tends **only the Resonants themselves**; the
Keeper's alembic field still reaches everyone, because a field is a PLACE you choose to
stand rather than something you get for bringing someone. Both pour through `pour_regen`,
which takes the eligible slots — the two sources bank their sub-1 remainders separately, or
the field's overflow would heal straight through the Resonant-only rule.

**The Psyker's overworld perk is a VERB, because seeing is taken.** Its threat sense moved
to the Hunter (where it stopped duplicating the intel lane), and the map is the Explorer's,
so what is left for the order of manifestations is **telekinesis**: tap a creature and it is
PINNED where it stands. It stops moving, chasing and skirmishing — but it is still touchable
and still fights, because a pin is an opening the party chooses to take, not a way to delete
an encounter. Engaging a pinned creature opens the fight with **every hero's gauge full**
(`build_battle(.., surprise)`), which is the entire reason to spend one. Held on a
**cooldown**, and the numbers answer one question: *can a Psyker keep everything it can
reach pinned forever?* To sustain N pins you must lay one every `seconds / N`, so the
cooldown stays above that line at **every level** — a test walks 1..=255, because the first
tuning passed at level 1 and failed at 255. **Mind Link** (a later rung) force-includes
co-op teammates in the snapshot at any distance — positions only, since the map belongs to
the Explorer.

A crafter reads only the half of the world its own trade is built on — the Foundry sees
`ore`, the Open Flower sees `reagent`, keyed off the material registry's class. Node-sense
is **force-included** in that player's snapshot the way the portal is, never by widening the
shared interest cull, which would show everyone everything. Both harvest perks roll off
`hash_str(node) ^ hash_str(player) ^ tick` so the outcome is reproducible rather than
wall-clock.

## The Psyker's Foci

**A Focus can grow ASPECTS, and that is what makes the Psyker a controller.** A manifestation
in the class doc is a chain with prerequisites, not one effect: Gravity Well is Pressure,
then **Gravity** on what is being crushed, then **Anchor** on what is already slowed.
`SkillDef.requires` names the parent; an aspect may only be cast onto a target already
holding it, occupies its own Focus slot, and falls when the parent does
(`drop_orphaned_aspects` loops — a chain is three deep). It takes the parent's OWN target
**only when it lands on the same side**: Gravity drags what Pressure is crushing, but
Acceleration hurries an ALLY while its parent grinds an enemy, so it keeps its own aim.
Seven aspects ship — Gravity/Anchor, **Shield** (the ward covers the party), **Acceleration**
(fills an ally's gauge), **Freeze** (slows, and pins anything already slowed), **Brittle**
(strips ONE elemental resistance a turn, for good) and **Blackout** (its own blows go wide).
**Accuracy lives on the DEFENDER here** (`roll_dodge` reads the ATTACKER's `distracted` /
`blinded` off `active_actor`), so "it cannot see" has to land as a bonus to whoever it is
swinging at — a creature has no dodge of its own to take away (`Fighter::dodge` is only ever
set for heroes).
The doc's REACTION aspects (Dampen, Static, Vent, Flicker, Rewind) and its POSITIONAL ones
(Push, Pull, Warp) stay unbuilt: this engine has no reactions and no battlefield positions,
and reinventing them as something else wearing the name is worse than leaving them out. Both tiers of slow are
**rates, never caps**, and the strongest wins rather than stacking. An aspect is **not a
menu row**: `skills_for_class_at` excludes it, `aspects_of` returns it, and the battle menu
lists it indented under a parent that is currently held — so the menu grows in DEPTH without
growing in width, and you can never press something the engine would refuse.

**Mind's Eye and Dual Manifestation are ONE mechanic** — a cast that does not spend the
turn (`Fighter::free_casts`). Mind's Eye seeds the pool at battle start from the hero's
level; Dual Manifestation tops it back up each Psyker turn. Only a cast that LANDED spends
one, or a refused aspect would quietly burn the opening. **Expansion** widens an offensive
Focus across the line for a share of the tick: a controller should get wider with level,
and hitting one target harder is what the Hunter and Shifter are for.

## Auto-battle and tactics

**AUTO-BATTLE IS EVERYONE'S, FROM THE FIRST FIGHT.** `[T]` (and its tile in the command
window) queues each un-ordered hero's class default — the same heuristics `MELD_AUTOPLAY`
drives. It used to be called TACTICS and was gated on an Phoenix Guard standing in the line,
which made the one convenience in the game that answers "I have fought this pack forty times"
a reward for fielding one particular class; worse, the toggle, its keyboard hint and its tile
were all simply ABSENT for every other party, so most players never learned it existed. A
comfort control is not a power: it queues exactly the orders a player could queue by hand, at
the speed the ATB already allows.

**What auto does is [`meld_proto::tactics`](../../shared/meld-proto/src/tactics.rs)** (`TX-2`): one rule
list per class, read top to bottom on that hero's own turn. It picks abilities by what they are for
(`SkillDef::does`), so a new ability needs that tag and no other change, and
`blows_are_what_they_say` holds each `Strike` number to the engine. It must never see a boss's
`trial` tokens: finding out what a boss wants is the player's job. Each hero has
their own **tactic** (`TX-4`, [`tactics_panel.rs`](../../client/crates/meld-client/src/tactics_panel.rs)), as
in Dragon Quest: Follow orders, or a stance (Steady, All out, Careful, Save strength). [G] opens the
table in a fight, it is a page of the menu too, and [T] switches everybody. Ask `BattleData::tactic`
who is on auto, never whether auto-battle is on. Auto gives one order every `BEAT_MS`, so it is no
quicker than a person.

## Levelling and attributes

- **The XP curve is stated in FIGHTS, not points**: level `L` costs
  `fights_per_level_base` same-level encounters, plus one more every
  `fights_per_level_ramp` levels (`[runs]` in balance; `meld-run::fights_per_level`).
  `xp_to_next` multiplies that by what a same-level encounter actually pays, so
  retuning creature XP retunes the ladder with it instead of silently desyncing.
  At the shipped values a level costs 2 fights at first and level 10 — the gate on
  your **second party slot** — costs 22, with the ramp biting later (65 to L20, 128
  to L30). `PlayerRun::award_hero_xp` levels each hero on victory.
- **AND IT PLATEAUS PAST 100, WITHOUT GOING FLAT.** Two slopes, the same shape the
  punch-up bonus uses: `fights_per_level_ramp` to `fights_per_level_knee` (100), then the
  gentler `fights_per_level_ramp_late` (15) after it — 21 fights a level at 100 rising to
  31 at the cap, where one rate forever wanted 52. Past 100 a level buys **stats alone**
  (a martial class's ability ladder tops out there, `skills::ladder_top`), so an
  ever-steeper price is a rising charge for a shrinking reward. It still rises, though,
  and that half is load-bearing: out-levelling the ground is the route `AD-7` opened for
  a party that cannot get the gear, so a deep ladder that went free would make grinding
  strictly better than the loot chase it is meant to be an alternative to. The knee bends
  only what comes after it — every level below 100 costs exactly what it did before, held
  by test.
- **An encounter is a POOL divided among the heroes still STANDING.** The last survivor
  of a bad fight banks the whole thing — a fight that nearly killed you is worth what it
  cost. `award_hero_xp` takes `shares` (the living count) SEPARATELY from `party_size`
  (which only sizes the per-hero vectors); they used to be one argument
  (`party_size.max(slot + 1)`), so a lone survivor in slot 3 still divided by four and
  three-quarters of the pool evaporated. Each hero also carries its **own** banked XP and
  its own next-level bar on `run.party` — those were one shared run-level pair, which is
  why the split was invisible from inside the game.
- **Encounter XP is a FIXED pool, split across the heroes still standing.** A creature
  pays its own `xp_reward` and nothing multiplies it — not the party, not a co-op joiner.
  Paired with `encounter_party_scale`'s retirement
  ([`balance-measurements.md`](balance-measurements.md)), that makes the rate honest:
  a lone hero banks the whole pool over four times the turns, each of four banks a
  quarter over one, so **XP per hero per unit of real time is the same at every party
  size** and only the fight LENGTH moves. What mustering buys is survival, not speed.
  ⚠️ Read `fights_per_level` as a hero's own effort: a full party needs four times the
  fights a solo hero does, each roughly a quarter as long.
- **Four attributes** (`[player.<key>]`: base + `*_per_level`): **Str**→physical atk,
  **Mnd**→manifestation/spell power, **Dex**→ATB speed + dodge, **Wll**→HP + defence. A hero's
  attribute = base + per-level gain × (level−1). Each derived stat = *class base stat* +
  (attribute − base attribute) × coefficient (`[attributes]`), so **a level-1 hero has exactly
  its class base stats** (nothing shifts) and every level's auto-gained attributes become growth.
  Derivation lives in `meld-run::party_fighters`; the `Fighter` carries `str_/mnd/dex/wll`,
  `spell_power` (Mnd-driven, used by Psyker Foci instead of `atk`) and `dodge`. Attributes ride the
  wire on `statuses` (`str:`/`mnd:`/`dex:`/`wll:`), shown in the battle party cell.
- **Skill unlocks by level**: the single source of truth is `meld_proto::skills::unlock_level`
  (server rejects a locked skill in `resolve_skill`; client greys the menu row). Second Wind L4,
  Mind Spike L10, Temporal Anchor L20, Regen Boon L5, Ward L10; every class's ladder sits on
  `skills::RUNGS` (1 / 5 / 10 / 20 / 35 / 50 / 75 / 100 / 150 / 200 / 255), not the org
  ranks, and every class has a rung at **50** and at **100**.
- *Deferred*: MP (the ATB adaptation has no cast resource yet — Mnd would gate it later).

# Combat rules

What the engine in `meld-battle` holds to: conditions, damage types, ranks, defence, openings, wind-ups, the gauge and lasting effects. Part of the notes indexed in [`AGENTS.md`](../../AGENTS.md).

## Conditions, cures and reviving

**AND THE FIRST AFFLICTION WAITS UNTIL d200** (`[encounters] affliction_min_distance`,
read as a creature level through `Scaling::mlevel` = **16**, mirrored as
`abilities::AFFLICTION_MIN_LEVEL`). Mire is `[biome_gate]` **0**, so a bog serpent's Venom
Fang and a bog stinger's Sting were `min_level 1` — you could be permanently poisoned by
roughly the first thing you met, with no cure reachable at that depth. Poison **damage** is
deliberately untouched: it resolves and is over, so it is a hit like any other, and gating
the TYPE would empty a swamp creature's kit.
⚠️ **The lazy version of this fix is caught by an invariant that already existed**: raising
those rows outright left four kinds with nothing authored to do below 16, and every pool
must open by level 4 (`every_creature_kind_has_a_pool_and_all_pools_are_well_formed`). So a
signature row is **SPLIT** rather than moved — the bite, the sting and the claw keep their
damage at level 1 and the VENOM is a row of its own at 16, on a longer cooldown at a lower
weight. A creature gains venom with depth instead of going quiet without it.
⚠️ And the weights matter beyond their own rate: an ability's `weight` is read a second time
as its RARITY (`signature_ability`, `CN-7`'s rebuke), so a new low-weight row on a BOSS can
silently change what that boss answers an interruption with.

**An AFFLICTION does not wear off; a BOON does.** Poison, a web, a mark, a dread — these hold
until something CURES them, because outlasting a debuff by standing still is not a decision.
Haste, Barrier, Regen and Evasion still expire and decay, or the opening turns of a fight would
be the whole fight. The classification is `meld_proto::statuses` (`AFFLICTIONS` / `BOONS`), read
by both sides, and an unknown condition is treated as a BOON on purpose: a new boon mistaken for
an affliction becomes permanent and breaks every fight, while the reverse merely keeps the old
timer.

**A cure answers a CONDITION, not a checklist.** `statuses::Family` — Venom (poison, burn),
Bindings (slowed/web/chill/bind), Senses (marked/distracted/blinded), Mind (dread/frenzied) —
and each mender row lifts ONE: the Keeper's **Poultice** (5) draws venom, the Resonant's
**Sanctuary** (35) calms a mind. Only a **Panacea** answers all four, and it is priced like it;
a cheap bottle that cured everything would make every affliction a non-event. Every affliction
must belong to a family (`every_affliction_belongs_to_a_family`) or nothing can lift it.

**A revive has to be REACHABLE.** The only one in the game was the Resonant's level-255
capstone, so a party that lost a hero at level 20 had nothing but a rare Soul Urn drop.
The Resonant's **Revitalize** (50) raises one fallen ally and the Keeper's **Terra's Gift** (50)
raises them all — both through `raise_fallen`, which resets the gauge so you come back at the
END of the queue rather than with a free turn. A party row that can raise is the only kind whose
targets include the dead; every other one skips them, because healing a corpse does nothing.

**A blow brings you round; care takes the wheel back.** A physical hit clears `dread` and
`confused` from whoever takes it — creature or hero — and any healing ends `frenzied`. Both are
how a party answers a condition without carrying the right bottle, and both cut in the enemy's
favour too. `dread` forbids acting on ENEMIES and nothing else (defend, drink, mend yourself or
an ally, even swing at one, all still yours); `confused` swings at the wrong person; `frenzied`
takes the choice away and attacks on its own; `paralyzed` skips the turn, and **a wholly
paralysed party is a DEFEAT** — otherwise nobody can act while the creatures work through them,
which is the unbounded soft-lock a gauge CAP used to cause.

**BLINDNESS IS ENFORCED SERVER-SIDE, because people will hack the client.** A blinded party is
not SENT the creatures — `snapshot_msgs` drops them into the same `hidden` set that hides
another player's bounty mark. The client's blackout is presentation on top of that, and a
patched client that skips the mask still learns nothing. `check_touch` runs off server positions
regardless, so **you walk into what you cannot see and the fight starts anyway**. Any future
"you cannot see X" condition belongs in that cull, never in the renderer alone.

⚠️ **AN AFFLICTION ENDS WITH THE FIGHT IT WAS TAKEN IN, AND THIS FILE TWICE SAID OTHERWISE.**
`timed_statuses` lives on the `Fighter`, which is rebuilt per fight, so a condition dies with the
battle unless something carries it. Nothing does any more: the end-of-battle harvest into
`hero_afflictions` is gone (owner's call, after play). Wounds still carry — `hero_hp` is written
back exactly as before — and so does everything else the run remembers; it is CONDITIONS that
stop at the bell.

The rule it replaces ("no free cleanse between fights any more than a free heal") reads well and
played badly: take venom in a fight you won, walk out with no antidote in the bag, and the hero
dies on the road with nothing you can do. **A condition with no reachable answer is not a
decision, it is a delayed loss** — and the cures meant to answer it (Poultice, Sanctuary,
Panacea) are not reliably in reach at the depth where venom starts to bite. Note the tension with
"outlasting a debuff by standing still is not a decision" above: both cannot be fully true, and
the one that survives contact with play wins.

`hero_afflictions` itself STAYS — it is what a cure writes through, and what a lingering
dungeon-trap venom would use. It is simply no longer fed from the end of a battle, and it is
CLEARED there rather than left stale, or a hero who walked out of a poisoned fight would be
re-poisoned at the start of the next one.

## Weapons and damage types

**A CLASS DOES NOT HAVE A DAMAGE TYPE — ITS WEAPON DOES** (`ItemFamily::damage_type`). That
is the only way `ArmorWeight` becomes a *loadout* decision instead of a table: plate turns an
edge and fears a hammer, mail defeats a cut and lets a spike through, so the **sling is the
answer to plate and the bow the answer to mail**. Typed by class, every Hunter arrow cut like
a sword and the two ranged families were mechanically identical.
`UNARMED_ATTACK_TYPE` (Blunt) is the fallback for a hand with no physical answer of its own —
a caster's focus, a shield, nothing at all — and it is Blunt rather than `None` **on purpose**:
`DamageType::None` bypasses the modifier map entirely (every resistance and immunity ignored)
and now the rank trade too, so it is not a neutral default, it is TRUE damage. Three classes
dealt it for a whole release because the type came from a hand-written table of classes.
There is no path to it for a hero any more.

**The Keeper's damage is MIND**, like the Psyker's Foci — both are Mnd casters and both go
through `apply_ability_damage` with `DamageType::Mind`. It used to take the PHYSICAL path
while its own comments said it rode Mnd, which answered `def` instead of `ward` and, once
creatures had ranks, halved it against an enemy rear — the one thing a caster is supposed to
be immune to. A caster gives up nothing against a back rank; that is the rule, and the Keeper
is a caster.

**A WEAPON IS A HAND; A THROWABLE IS A POUCH.** Reach is permanent because it is what the
weapon IS. **All-enemy is a limited consumable and never a weapon property** — a basic attack
that hit everything would scale with pack size, beat a single-target weapon at about four
enemies, and make the back rank, the group tier and the whole level-20-and-up AoE ability
ladder pointless. So `ConsumableEffect::ThrownAll` carries it: francisca, plumbatae, caltrops
(forged) and fire pots (brewed), each landing its OWN damage type so they answer armour
differently from one another. They are **class-gated to the two professions**, which is the
first thing a Smithwright or a Keeper does in a fight that is theirs alone — and a hero who
cannot use one is REFUSED rather than fizzling, since a spent item that did nothing is the
cruellest reading of "you can use items". Outside a fight they are refused too: there is
nothing to throw them at. Reach is not the Hunter's private property (the Shifter throws and
slings); what the Hunter has is the **bow**.

**REACH AND SWEEP ARE TWO AXES, NOT ONE "RANGED" FAMILY.** Reach is *can it get there*
(`ItemFamily::reaches_past_the_front` — bow, sling, thrown spear), sweep is *how many does
it hit* (`sweeps_a_rank` — the whip and its kin). **A sweep takes ONE RANK OF ONE GROUP** —
not the whole group and not the field: the intersection of the two structures an encounter
already has rather than a third one beside them. It is deliberately NOT paired with reach, and
that is where the decision lives: a lash is long but not airborne, so sweeping the front rank
lands full while sweeping the back runs into the rank's own protection — and somebody else's
flank turns the second into the first. The extras take `[battle] sweep_share` and never crit,
because a sweep is a wide blow rather than several good ones. **`sweep_share` is UNTUNED** —
sweep output is `share x rank size` and rank size is itself untuned, so the tests hold the
RELATIONSHIP (lose to one body, beat a full rank) rather than the value. Bundling them would make every ranged weapon a crowd-clearer and every
crowd-clearer ranged. Reach is the MARTIAL answer to a back rank, which until now was a
caster's problem and a swordsman's wall — and it is the ATTACKER's property, resolved inside
the one reach rule, so one archer never exposes the rear to the rest of the party.
**Reach cancels the rank in BOTH directions**: the target's rank does not protect against it
(`softened_by_rank`) and the shooter's own rank does not weaken it (`rank_attack_mult`) — an
archer that gave up half its damage for standing where archers stand would be a class with
no reason to use its own weapon.
`Spear` deliberately does NOT reach despite being the two-handed reach weapon: granting it
would silently buff every Explorer holding one, which is a balance change wearing a
refactor's clothes. **All-enemy is not a weapon property** — a basic attack that hits
everything scales with pack size, beats a single-target weapon at about four enemies, and
makes the back rank, the group tier and the entire level-20-and-up AoE ability ladder
pointless. It belongs on limited thrown consumables.

## Dying

**A FATAL BLOW STARTS A FALL BELOW ZERO, NOT A DEATH** (`DG-46`, `DG-60`, `meld_battle::fade`).
The HP the fighter had runs out while it falls to minus its max HP: one clock seen two ways, and
the end of it is the death. It starts as far down as the blow's overkill, so a harder blow is
quicker. It still acts, slowly, and only healing that digs it back above zero saves it, which is
meant to be hard (owner's rule). Change HP through
`spend`, `mend` and `pay`, never by writing `hp`, or the two readings come apart.
`Battle::fall` is the one way anybody dies, so "is it dead" is `alive` and never "did that
blow do enough". Anything that picks a target prefers one
that is not fading, and anything that heals prefers one that is. `MELD_BATTLE=1
MELD_FADING=creature|hero|saved` shows it.

## Groups, ranks and being surrounded

**AN ENCOUNTER IS PACKS OF GROUPS, AND A RANK IS RELATIVE.** A **pack** is how the fight got
assembled (what `group_around` pulled in) and is only provenance; a **group** — enemies of
the same type and their minions — is the addressable unit, and it is derived at BATTLE
ASSEMBLY rather than carried through the world. That is deliberate: a group is a property of
the encounter (the same creature belongs to a different one depending on who it ended up
standing with), and there are sixteen places a spawn is created against exactly one place a
battle is built.

**Reach is resolved in ONE function** (`softened_by_rank`), inside the one funnel every hit
already passes through (`apply_damage_reaching`). Rank, damage type and flank state decide
it together. A second copy of that rule at any other call site is the exact drift that has
bitten this repo twice — the wall-collision line that went into one mover and not the other,
and the two copies of "what blocks".

**WHOEVER IS SURROUNDED HAS NO COVER** (`DG-62`, owner's rule). Heroes are surrounded while two
packs that came in separately both stand (`Fighter::front`), creatures while two parties do. A
surrounded back row takes a physical blow in full and nobody steps in front of it; it keeps the
damage it gives up by standing back. One function decides it for both sides
(`Battle::look_round`), it ends when one side of them is clear, and it rides `statuses` as
`surrounded`. It counts who is standing and not who has struck: the old flank needed both
parties to hit the same group, lasted the whole fight, never applied to heroes and was never drawn.

**CREATURES STAND IN RANKS TOO.** A pack of three or more forms two: the leader and the
front half hold the line, the rest stand behind (`MonsterSpawn::back_row`, carried into the
fight as `Fighter::back_row`). It is the SAME trade a hero's back row makes, in the same
engine code — half the physical damage taken, half the physical damage dealt — so a pack's
rear shrugs off a sword and is answered by a spell, an elemental brand or reach, with no new
combat code at all. A creature fighting **alone is always in front**, or a lone spawn would
be half-immune to every sword in the game for free. A formation is also what makes a big
pack legible: five abreast already spans the battle screen, so the client draws the rear as
its own inset rank rather than one long line.

**The back row is a TRADE.** Standing in the back rank halves the **physical** damage you
take and halves the **physical** damage you deal (`back_row_damage_mult` /
`back_row_attack_mult`). It used to only do the first, so the optimal formation was the
whole party standing back for a flat 2x effective HP — nothing reached past the row and
nothing was given up for it. A spell, a Focus or an elemental breath reaches the back rank
at **full force** (`DamageType::is_physical`), so a caster gives up nothing there — which
is why the back row is a caster's home and the front line is a martial's — and a weapon
carrying an elemental `brand` keeps full damage from the back. Every physical swing reads
its power through `phys_atk`; a call site that touches `.atk` directly is a swing nobody
charged for. **A class missing from `hero_attack_type` deals TRUE damage** (`None` bypasses
the modifier map entirely) — the Hunter, Smithwright and Keeper all were, for a long time.

## Armour, `def` and `ward`

**What you WEAR decides what hurts you, and it is the same rule for a creature's hide.**
Armour has a weight (`ArmorWeight`: heavy / medium / light / robe) and each weight answers
the three physical types differently — plate turns an edge and fears a hammer, mail defeats a
cut and lets a spike through, padded leather soaks impact and opens to a blade, and a robe is
not armour at all (worst against every physical type, best against fire, ice, lightning and
mind). The SHAPE lives in `meld_proto::equipment::weight_profile` as signed steps so a client
can render it; the size of a step is `[armor_resist] step`, because a coefficient is balance's.
Steps are **per piece** and fold through `fold_damage_modifiers` (1 + Σ(m−1), clamped 0..2),
so a full plate set is an identity and one piece is a nudge — and a class allowed two weights
has a real mixed-loadout decision. Keep a full set well inside the clamp: at 0.0 or 2.0 a
resistance stops being a trade and becomes a switch.

Creatures answer the same question through `abilities::Body` (Rigid / Plated / Hide / Soft /
Amorphous), in ABSOLUTE multipliers rather than steps, because a creature is one body and
nothing stacks. **The physical half of a creature's profile is no longer authored per kind**
— it was, and it was wrong in the same direction nearly everywhere: every colossus, golem and
ice maw RESISTED blunt, because the table had been written as "a tough thing resists physical"
instead of by material. A hammer is what breaks stone. A per-kind *elemental* entry still
overrides the body; a per-kind *physical* one is rejected by
`the_per_kind_table_no_longer_authors_physical_types`.

Every weight and every body must resist something AND fear something — that is the rule, not a
property of the current numbers (`every_armor_weight_is_a_trade`, `a_body_is_a_trade`). A robe
must also be worse against every physical type than real armour is against its own weakest,
or cloth is just a cuirass with better rolls, which is what the first draft accidentally was.

**Resistance is the defensive stat that actually works**, which is why it is the answer to the
gear-gate problem in [`balance-measurements.md`](balance-measurements.md): ability damage skips `def` entirely but always passes
`modifier_for`. Measured on the end fight, though, plate is the WRONG armour there — those
bosses lead with fire and hammers, and plate is weak to blunt, so a dressed party gains far
less than its armour value suggests. That is the system working: it made "what do I wear
against this" a question with an answer.

**`def` answers a blade; `ward` answers a spell.** Two defensive stats, each subtracted from
its own half of the damage types: `def` (from **Wll**) from physical, `ward` (from **Mnd**)
from everything elemental or psychic, `DamageType::None` from neither. Both are bounded by
`damage_floor_fraction`, so stacking either is a discount and never an immunity — immunity is
what `damage_modifiers` is for. This is why **Mnd has a defensive half**, the way Dex buys
dodge as well as speed: a caster is no longer simply squishy.

The mitigation lives in ONE place, `apply_ability_damage`. Two paths deliberately do not use
it: a basic attack subtracts `def` itself (along with the defend reduction and its crit), and
a burn/poison DoT is a fraction of the victim's OWN max HP, already scaled to the target.
Everything else — every hero skill, every creature ability — goes through it. **Before this,
non-physical ability damage was subtracted by nothing at all**, because `def` was only ever
consulted for a basic attack; a boss that fought with fire and breath ignored every point of
armour a party had earned. Creatures get a `ward` too, at `[armor_resist]
creature_ward_fraction` of their `def` — under 1.0 on purpose, so casting stays the answer to
something armoured rather than being deleted by giving every creature a magic shield.

**Gear answers elements through two affixes**: "of the Aegis" (flat `ward`) and "of the
Furnace" (extra damage DEALT of one element) — the offensive twin of "of Warding"'s resist.
`brand` decides what your attacks ARE and Furnace decides what that is worth, so the two are a
build: brand to ice and stack ice power to answer something that shrugs off fire. Both roll
straight off the `AFFIXES` pool, and `every_affix_can_actually_roll_on_something` holds every
affix in the registry to being reachable loot rather than paper.

## How a creature picks a target

**A creature fights to a PROFILE** (`meld_proto::TargetProfile`, CR-9): Weakest, Random,
Backline, Role, GangUp. **At most ONE creature per encounter may be `Role`**
(`cap_role_hunters`): profiles roll independently, so a pack of five could all reach "kill
the healer first", which is not five decisions but one applied five times. Measured — a
capped pack puts **20%** of its damage on the healer where an uncapped one put **100%**. Set from the kind's own nature, then the encounter class (a
champion is smarter than its escort), then a level roll — deeper creatures are smarter on
average — seeded off the creature's own id so it never flickers and never perturbs another
roll. `choose_target` is the ONE place a creature picks; it was two near-identical copies,
so an ambusher hunted the back rank with its claws and the weakest hero with its breath. A
**gang-up mark is shouted** when set or moved, because a pack converging on your healer
with no explanation reads as the game cheating.

## How a fight opens

**A FIGHT OPENS ON A ROLL, AND AN AMBUSH IS THE MIRROR OF A SURPRISE**
(`meld_battle::Opening`). Every gauge used to start at 0, so the first round was a pure
function of `speed_stat` — the same encounter opened the same way forever, and "who went
first" was computed rather than *happening*. Three arms of one mechanism, an enum rather
than two booleans because `Surprise | Ambush` is not a state a fight can be in:

- **Rolled** — everyone rolls, capped at `[battle] initiative_max` (0.45) well under a full
  gauge. A roll decides the ORDER of the opening and must never hand out a free turn.
  **Advantage (`initiative_advantage_rolls`, kept-best) goes to INNATE DODGE** — one rule
  instead of a list of class keys, so the Shifter, the Iron Hull and anything wearing the
  Shifter's `runner_dodge` affix all get it, and a dodge class added later gets it for free
  rather than being left off the list. If you are quick enough to dodge a blow you are
  quick enough to see it coming. ⚠️ Dex is deliberately NOT a bonus on top: Dex already
  buys `speed_stat`, so a quick hero reaches its turn sooner from the same roll, and a Dex
  term here would charge one stat twice and make the roll decorative.
- **Surprise** — the party chose the moment (a Psyker's pin): heroes full, creatures zero.
- **Ambush** — something hunted the party down and reached it: creatures full, heroes zero.
  Triggered off `MonsterSpawn::hunting`, which the mover writes every step from its OWN
  targeting decision. "Is it aggressive" was the cheap approximation and it answers yes for
  a sleeping boar a player deliberately walked into — the one case that is plainly not an
  ambush. Recomputed rather than latched: a creature that lost interest is not lying in
  wait. **A pin outranks a hunt** — if the party stopped the thing where it stood, the party
  chose the moment whatever that creature wanted a moment ago.

**AND A FIGHT DOES NOT START SWINGING.** Nothing acts and no gauge moves for
`[battle] open_grace_ms` (2000) — the beat in which the arena appears, the initiative lands,
and the player reads what is in front of them. Reported from play as *"creatures now attack
you as soon as a fight starts"*; the roll sharpened it rather than causing it, since an
AMBUSH opens on a full gauge and used to resolve on tick 1, before the battle screen had
finished arriving. ⚠️ It holds **both sides**, so the order the roll decided survives it
exactly — a grace that paused only the creatures would hand the party the first move for
free and make an ambush unlosable. ⚠️ And it lives in the ENGINE rather than in the server
loop, because every driver has to see the pacing the player does: a `qa/` bot or `mcp/`
harness that skipped it would be measuring a different game. It cost seven existing engine
tests, which counted ticks from the bell — `Battle::skip_opening` is test-only and
deliberately private.

⚠️ **NOTHING IN AN OPENING ARMS THE GAUGE-KNOCK REBUKE.** `staggered` and the
`gauge_guard_turns` countdown are armed by a gauge being TAKEN; an opening is a gauge being
GIVEN. An ambushed party is not owed a rebuke and an ambushing creature has not been
interrupted — the same distinction that keeps a naturally-empty gauge from arming it.

⚠️ **AND IT RIDES `battle.started` AS A WORD, because a mechanic nobody is told about does
not exist.** An ambush costs the party a whole round and a surprise hands it one; both were
invisible until the client shouted them, since the only tell was gauges starting somewhere
different. A watcher is told nothing — the opening was not theirs.

**A SIDED OPENING STILL ROLLS WITHIN THE SIDE.** `Opening::Surprise` / `Ambush` used to set
every fighter on the favoured side to exactly 1.0 and every other to exactly 0.0 — reported
from play as *"it appears everyone starts at the same point"*, and literally true: those two
openings are most of the fights a player walks into (`approach_of` answers one or the other
whenever somebody is hit from behind), so four heroes shared one instant and the turn-order
bar drew them stacked on a single pixel. Each side now rolls and is RANKED within itself,
spaced across `[battle] opening_spread` from its own anchor. Who moves first is untouched —
the whole favoured side still outruns the whole other side by construction — and the best
roll on the favoured side lands on exactly 1.0, so a surprise still hands you a turn NOW
rather than one a few ticks away, which for a lone hero is the entire reward for spending a
pin. ⚠️ `opening_spread` must stay well under 0.5 or the two bands meet and an ambushed hero
acts before the creature that ambushed it. The advantage-to-innate-dodge rule lives in ONE
place (`best_roll`) that both openings call; written separately, `hand_the_opening` silently
dropped it and a Shifter's edge stopped existing in exactly the fights it is best in.

## Resisting, winning and walking on

**A RESISTED BLOW SPEEDS ITS TARGET UP** (`DG-45`): whoever resists it, hero or creature,
charges at `[battle] resist_haste_mult` for `resist_haste_ticks` (`steadied` on the wire). It
is the other half of a weakness pinning its target, and being hit again extends it without
stacking it.

**NOTHING STARTS A FIGHT WITH A WINNER WHO IS STILL READING THE RESULTS** (`DG-45`). The
re-entry grace starts at the winner's first step (`reading_results`), because the tally and
level-up cards outlast any fixed grace. ⚠️ A `battle.started` that lands under those cards must
put them away (`overlays::a_new_fight_begins`): closing one walks the player out of the arena
while the server still has them in battle, and a client whose moves are ignored walks in a
circle.

## Wind-ups and sending a creature back

**A WIND-UP SHOWS WHAT ANSWERS IT, AND A CREATURE ABOUT TO ACT CAN BE SENT BACK** (`DG-67`,
`DG-123`, `combat-atb.md`). Every ordinary creature winds up one heavy blow from level 1
(`abilities::heavy_windup`), of one of four kinds (`Tell`): **jaws** want that hero to Defend,
**plates** each stop one whole hit and break, an **eye** wants a crit, and a **swollen** creature wants leaving
alone. A knock stops any of them. A **boss** has all four, each on an ability of its own, and the answer
only weakens its blow; answering its own move is what leaves it lying open (`DG-195`). The Sunken Garden's
Briar Lord is left out of all of it, for good (`bosses::fights_as_he_always_did`). The rules are `meld_battle::tells` and the numbers
`[windups]`; a new creature needs a kind, and `every_biome_asks_for_more_than_one_answer` holds the
mix. Any hero's blow in the last quarter of the bar sends a creature back, once a turn, but never a
boss. It is shown and never spelled out (owner's rule: obvious to look at, not told in words):
`threats.rs` draws the kind's mark on the floor and a crack to whoever it is for. Only Tansy and the
Crystal Tower say it in words. `turn_preview.rs` throws faces down the turn bar to where the blow
being aimed would send its target, from numbers the server sends on `run.party`, so a skill that
knocks needs an arm in `ability_effects::knock` (`knocks_are_what_they_say.rs` fights with each one
to check). `MELD_BATTLE=1 MELD_WINDUP=<jaws|guarded|all|plates|eye|swell>:<seconds left>
MELD_AIM=attack|skill` shows it.

⚠️ **ANYTHING THAT DELAYS A CREATURE NEEDS A LIMIT COUNTED IN ITS OWN TURNS.** Four heroes act
about once a second, so a limit in ticks lets them hold one creature still for the whole fight.

## Recoil, pins, streaks and counters

**A GOOD BLOW STAGGERS, AND FIVE IN A ROW BLAZE AHEAD** (`UX-15`). Three reactions hang off
the finished resolution, in ONE place (`Battle::answer_the_blow`, called from `stamped` —
the funnel every resolution already passes through on its way out, which is why the damage
type is stamped there too):

- **RECOIL and PINNED — TWO EFFECTS, NOT ONE.** A **critical hit** knocks its target
  BACKWARDS down the turn order (`recoil_gauge_loss`); a blow that finds what it is **weak
  to** freezes the gauge where it is (`pinned_ticks`) without taking anything away. The split
  is what makes them readable apart at a glance — knocked back versus held still — and it is
  the honest reading of each: a crit landed harder than it should have, while hitting
  something's weakness is the moment it seizes up. A blow that is BOTH recoils, since losing
  ground is the worse of the two. ⚠️ **One guard covers both (`flinch_guard_ticks`) and it is
  load-bearing** — gauge denial in this engine composed into a 464-hero-turn lock once, and
  small frequent effects are that bug reached from the other direction: four heroes branded
  into one weakness would otherwise hold a creature still for the whole fight. The guard is
  WIDER than the hold, so a pinned fighter is guaranteed windows in which it charges
  normally. ⚠️ **Neither arms the rebuke**, unlike `deny_gauge`: a knock is a turn TAKEN by
  an ability that spent its own turn doing it, while these happen several times a round — a
  rebuke on each would make a boss's *scarcest* ability its most common one, the exact
  failure the raid tier's note warns about since `weight` is read as rarity. ⚠️ And **a turn
  that has already arrived cannot be jostled**: at a full gauge the fighter owns its turn (a
  hero is `awaiting`, its menu is on screen), so taking ground there would CANCEL a turn
  rather than delay one. Cancelling is what a knock is, and it is priced like one.
- **PUSHED ALL THE WAY BACK IS A STAGGER.** A recoil that reaches the start of the track sets
  the `staggered` flag the engine already had, so "down means open" (`staggered_damage_mult`)
  applies however the target got there — nothing new to reason about. It rides the wire now,
  because a rule the player can only infer from damage numbers is a rule nobody learns.
- **AND A SPELL CAN CRIT.** The roll lived only inside `resolve_attack`, so the entire
  ability half of the game — every hero skill, every creature ability, every Focus — could
  not land one: the crit stat was worth nothing to a caster, and the recoil above would have
  been a martial-only mechanic. It is rolled in `apply_ability_damage`, the one funnel every
  ability's damage passes through, so an ability written tomorrow crits the day it is
  written. Per TARGET rather than per cast, which falls out of that. ⚠️ A DoT deliberately
  still cannot crit: burn and poison are a fraction of the victim's OWN max HP and never come
  through there.
- **THE CATCH-UP.** `surge_streak` (5) consecutive damaging resolutions that found a
  weakness or crit fill the striker's gauge outright. Counted per RESOLUTION, never per
  body — an all-enemy blow that finds three weaknesses is one good blow — so the streak is
  five consecutive TURNS and a party that has worked out what it is fighting gets a free one
  out of knowing. A turn that deals no damage at all (a heal, a guard, a buff) neither builds
  nor breaks it. It rides the wire as `streak:<n>` and `surged`, because a streak nobody can
  watch fill is one nobody learns exists.
- **THE COUNTER.** While BRACED, the first blow that lands on you may be answered with a free
  swing. ⚠️ **It rides Wll, deliberately against the obvious reading of Dex.** The classes
  that actually press Defend are the dense ones — the Phoenix Guard carries the most Wll in
  the game and no dodge at all — while the Shifter is all Dex and never guards, because its
  whole answer to a blow is not being there; a Dex riposte would hand the best counters to
  the class that never earns them. It is also the mirror of Mnd buying `ward` as well as
  spell power: Dex already buys speed, dodge, crit and the initiative advantage, and Wll
  bought HP and armour and nothing you could DO. **ONE per guard**, so a turn spent guarding
  returns at most one blow and a counter cannot scale with the size of the pack hitting you
  — the same argument that keeps all-enemy damage off weapons and on limited throwables.

⚠️ **A DoT TICK IS NOT A GOOD HIT.** Upkeep builds its own resolution (`upkeep_only`) and
never reaches `answer_the_blow`, so poison cannot flinch, cannot feed a streak and cannot be
countered — otherwise a burn would be the cheapest tempo weapon in the game. ⚠️ **And the
effects are read from a SNAPSHOT taken at entry**: a counter appends its own Damage effects
to the same resolution, and re-reading them would let a counter flinch, feed a streak, or be
countered back, which for two braced fighters is an infinite volley.

## Guarding

**A GUARD BUYS TEMPO AS WELL AS SKIN** (`UX-14`). Defending leaves a fighter **BRACED** —
its gauge fills at `[battle] defend_haste_mult` from the moment it guards until its own next
turn — because halving one incoming blow is a trade you make only when the alternative is
dying, which made Defend the row nobody pressed. A RATE like every other gauge modifier here,
so it can no more lock a gauge than a slow can, and it multiplies alongside a haste rather
than replacing it (the two are bought separately, one with this hero's own turn). Cleared in
`reset_gauge` — the ONE place every resolved turn passes through — rather than by each
resolver remembering to, which is also why a second Defend re-arms it cleanly. It is its own
flag rather than `defending`, which eleven call sites clear the moment the fighter SWINGS:
the tempo half is bought by the turn you spent, not by the stance you are still holding. It
rides the wire as `braced` so the HUD can draw it, and the 15-second auto-defend braces too.

## Taking a gauge, and the answer to it

**A GAUGE KNOCK COSTS ONE TURN, AND THE BOSS ANSWERS.** Gauge denial was implemented by hand
at **fourteen** call sites and nothing checked what chaining them did: measured, a party's
Ransack (116 casts) and Holy Censure (34) held a 66,792 HP gatekeeper at 29% gauge for **464
hero-turns** — it never acted once, so a boss fight cost zero HP and ran forever. Three rules
now, all through the one funnel `deny_gauge`:

- **The knock works.** Taking a turn is the play those abilities are for.
- **TWO WINDOWS, not one.** `staggered` runs from the knock until it next acts; the
  `gauge_guard_turns` countdown comes up as it DOES and outlives the recovery turn. One flag
  was wrong: cleared by acting, the party re-knocked the instant the boss stood and *every*
  boss turn became a rebuke. Counted in TURNS rather than ticks because creature `speed_stat`
  is a fixed 40-125 while a hero's climbs with Dex — a timer can lapse before a slow
  creature's gauge refills and the lock resumes, while "it always gets turns" is
  unconditional (`a_creature_keeps_getting_turns_however_hard_the_party_denies_it`).
- **DOWN MEANS OPEN.** A staggered fighter takes `staggered_damage_mult` more from
  everything, in `apply_damage_reaching` — the one point every hit passes through, where the
  blaze bonus already lives. Without it a knock buys only tempo, which is thin for an ability
  that could have been damage.
- **THE REBUKE:** a creature whose turn was taken answers with the **rarest thing in its
  book** — its lowest-weight eligible ability — on its next turn, past its cooldown (the
  cooldown paces a boss's own rhythm; this is the fight answering an interruption). Rarest
  rather than biggest is the design: "an attack it would not normally do" IS the low-weight
  entry, so the variety falls out of the 52 kits already authored instead of a new field on
  all of them, and a boss whose scarcest entry is a self-heal comes back up and MENDS
  (`the_rarest_thing_in_a_boss_book_is_not_always_damage` holds the roster to that variety).
  **A boss answers with the wind-up it has used least instead** (`Battle::rebuke`, `DG-195`): knocked
  back every round, it had been using the same one of its four for 60 to 95% of a fight. Count them in
  a played fight before saying a boss has variety.
  Armed only where a kit EXISTS, so the rule is universal while the effect stays a boss
  mechanic and nothing needs a flag saying it is one. It is **not a reaction** (this engine deliberately has none — the Psyker doc's Dampen/
  Static/Vent are left unbuilt rather than reinvented wearing the name): a flag consumed when
  the creature takes its OWN turn.

A gauge emptied NATURALLY never arms any of it — not a fight's opening (everyone starts at 0),
not a spent turn, not a drain that takes nothing from an empty gauge — or the first knock of
every fight would bounce. ⚠️ **Dominate Mind's authored permanent lock is gone**: its comment
said "takes the turn outright, every turn it is held", which is the same unbounded lock at
level 150, and Event Horizon at 255 slows the RATE for exactly that reason.

**A gauge CAP is a soft-lock; slow the RATE instead.** Creature `speed_stat` is a fixed
constant (40–125) that never scales with distance, while a hero's climbs with Dex — so a
deep hero takes several turns per creature turn. Anything that pins a creature's gauge to a
ceiling therefore knocks it back below the line every time it approaches one, and it never
acts again. Event Horizon slows the fill RATE (`HORIZON_STATUS`, through the same
`status_slow_mult` a web or chill uses), which cannot lock; Hallowed Ground zeroes every
gauge outright and is gated to once a fight for the same reason.

## Refused orders

**A REFUSAL IS FREE, AND IT HANDS THE TURN BACK.** A rejected action must not move a single
field, and `submit` used to do its damage before it knew whether the action was legal: it
recorded the `action_id` as seen and ran `start_of_turn` (the DoT tick, the
Barrier decay) and only THEN resolved — so a refusal ticked the venom and decayed the Barrier
and **threw those events away** with the early return (the client's HP silently wrong), burned
the `action_id` so the identical retry came back `DuplicateAction`, and left the hero
`awaiting` on a full gauge. That last one is the lock-out: the client drops a hero from its
`ready` set the moment it fires an order, and `battle.turn_ready` only fires on the
not-ready → ready TRANSITION, which already happened — so the hero went uncommandable until
the 15 s auto-defend spent its turn. **Pressing Second Wind one Adrenaline short read,
correctly, as the ability locking that hero out of the fight**, and it is the row that exposed
it because it is the one you reach for when a hero is HURT, which is exactly when it has been
taking hits instead of landing them and has nothing banked.
Two rules now: `Battle::precheck` runs every foreseeable refusal (unlock, once-a-fight,
Adrenaline affordability, a target-less attack) with `&self` BEFORE anything mutates — the
per-resolver checks stay authoritative behind it — and `handle_submit` re-emits `TurnReady`
through the ordinary audience funnel on ANY `Err`, so every refusal cause, including ones
added later, hands the turn back through one point instead of each new check remembering to.
`hunter_skill_cost` is one table read by both the precheck and the resolver, because a
precheck that waves through what the resolver refuses is the same turn-eating bug wearing a
guard's clothes. ⚠️ **AUTOPLAY DOES NOT GO THROUGH THE MENU**, so the greying that protects a
human never protected it: its `HUNTER_SKILLS` carried its own unlock levels, stale against
the round `RUNGS` (Second Wind 2 for 5, Snare 2 for 10, Frenzy 3 for 20), and an autoplaying
Hunter spent most of its fight submitting abilities it had not learned. Levels come from the
registry now — a hand-written level beside a registry that owns levels is the "never a list of
ability keys" rule wearing a tuple.

## Lasting effects and magnitudes

**Every lasting effect answers to ONE ceiling: `[battle] max_effect_stacks` = 5.** Regen,
Barrier, Evasion and the fight-long attack buff all count stacks on the `Fighter`, and a
grant past the ceiling is REFUSED rather than silently wasted — so "how many of these can I
hold" is one number a player learns once instead of four they discover. Everything goes
through `grant_regen` / `grant_barrier` / `grant_evasion` / `grant_atk`; **never write
`fighter.regen += x` at a call site**, because the ceiling lives in the helper and a direct
write is a stack nobody counted. Consumables answer to it too — a stack is a stack whether
it came from a spell or a bottle.

**Regen DECAYS, like the Barrier beside it** (`regen_decay_fraction`, floor 1, every
`regen_fades_every_ms`), and it drips on its own clock, not on turns (`DG-60`). It was the
one lasting effect in the game with neither decay nor expiry: `regen +=` accumulated without
limit and never faded, so a healer spending turns on it bought permanent, ever-growing party
sustain — measured at 5 stacks healing 150 HP a turn, forever. When an effect drains to
nothing its stacks come back, so a long fight can be re-tended rather than capped for good.
A Mending Draught is not that Regen (`UX-51`, `grant_mending`): fading in whole points gave a small
hero half the share a big one got, so it is a set share of max HP, spread evenly and never fading.

**A fight-long attack buff is a share of `base_atk`** (snapshot at battle start), so five
stacks is a linear 5x the single bonus. Computed off the CURRENT attack and added it would
compound instead — five Anvil Chorus casts to 1.76x and ten to 3.1x.

**A PASSIVE must not beat a spent TURN, and nothing party-wide may out-heal the healer.**
`synergy_party_regen` was flat 3 — 7.5% of a level-1 hero, granted to EVERY hero for free,
nearly **4x the Resonant's own innate regen** (`resonant_regen_fraction`, 2%) and 5x what a
whole turn of the Keeper's party-wide Bloomfield buys. Played through `mcp/`, it made a
standard on-ramp encounter arithmetic rather than a fight: 24 HP of party healing against 25
points of incoming damage, so a four-hero party lost 12 HP of 176 across 32 hero-turns.
Both synergy grants are fractions now, and
`a_free_synergy_is_worth_less_than_a_spent_turn` holds the ordering.

**Every magnitude that lands on a hero is a FRACTION, never flat points.** A hero runs 40
max HP and 12 atk at level 1 to ~535 and ~309 at level 100, so a flat grant is a third of a
hero early and a rounding error late. That is not hypothetical: the Keeper's heals were flat,
so World Tree — its level-100 capstone — restored 4.9% of a hero where the Resonant's
restored 85%, and the class stopped being a healer around level 30. The Smithwright's
`+4 atk` Tempering Blow was worth 33% at level 1 and 1.6% at 100. Barrier decay was flat too,
so a deep hero's Barrier outlasted the fight. `Battle::scaled_to` / `grant_regen` are the one
way to turn a fraction into a grant; `every_magnitude_that_lands_on_a_hero_is_a_fraction`
fails on any tunable that reads like points.

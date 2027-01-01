# Combat: Instanced ATB Battles

Combat never happens on the overworld canvas. Touching an enemy pulls the toucher's party into a server-side `Battle` entity, rendered as an ATB (Active Time Battle) subscreen overlay. All ATB math — gauge timers, damage, status, loot rolls — is computed server-side on a fixed tick; clients render state and submit action intents only (CANON.md §D11). Battles run in real time whether or not the player is looking at them: walking away from the device does not pause the fight.

**Source:** GDD.md §5, §6; CANON.md §B (ATB combat), §D5, §D11, §G (Battle), §S

Related: [run-lifecycle.md](./run-lifecycle.md) (what victory/defeat/flee do to the run), [disconnect-handling.md](./disconnect-handling.md) (auto-flee/auto-defend on disconnect), [world-generation.md](./world-generation.md) (`mlevel`/`stat_mult` inputs), [../interfaces/realtime-protocol.md](../interfaces/realtime-protocol.md) (`battle.*` messages).

---

## Flow: Battle Creation on Touch

**Source:** GDD.md §5; CANON.md §G (Battle), §D11

1. On the overworld, a player avatar and a monster come into contact (either may initiate movement; contact detection is server-validated).
2. The server creates a `Battle` entity containing the touching player's party-side combatants and the monster encounter group (composition, `mlevel(d)`, `stat_mult(d)` from the touch position's `distance` — see [world-generation.md](./world-generation.md)).
3. The involved players' clients are switched to the ATB subscreen overlay via `battle.*` S2C messages; the overworld avatar is marked in-battle at its position.
4. All combatant ATB gauges start at 0. The server tick loop (below) begins immediately.
5. Special creation cases:
   - Touching an enemy **already in a battle** triggers a **battle merge** (below), not a new battle.
   - A monster touching a **sleeping avatar** creates a battle in which the sleeper permanently auto-defends — see [disconnect-handling.md](./disconnect-handling.md).
   - Touching a `GatekeeperBoss` creates (or merges into) its arena battle; flee is disabled (below).

---

## Server-Authoritative ATB Loop

**Source:** CANON.md §B (ATB combat), §D11, §S

1. The server advances every active `Battle` on a **100 ms tick [TUNABLE]**.
2. Each tick, every living combatant's ATB gauge increases by `speed_stat × rate_mult / gauge_fill_divisor` (`gauge_fill_divisor` = 5200 **[TUNABLE]**). `rate_mult` is the fighter's haste/slow multiplier — a real haste fills faster, and `web`/`chill`/`bind`/Event Horizon fill slower. Slows are **rates, never caps** (a cap knocks a creature back below the line forever and soft-locks the fight), and the strongest slow wins rather than stacking. The gauge is **full at 1.0**; it does not accumulate past full.
3. When a combatant's gauge is full:
   - **Monsters/NPC combatants:** the server selects and resolves their action (AI policy is content-defined).
   - **Players:** the combatant becomes eligible to act; the client is prompted. The gauge stays full until an action resolves or the turn timeout fires.
4. After a combatant's action resolves, their gauge resets to 0 and refills.
5. Battle state deltas are pushed to all participating clients event-driven, with a 1 Hz keepalive (non-binding perf target, CANON.md §B Networking targets).
6. Clients submit **intents only** (`battle.*` C2S); the server validates legality (actor alive, gauge full, target valid, item present in `Backpack`) and computes every outcome. Client-computed results are never trusted.

---

## Actions and Resolution Ordering

**Source:** GDD.md §5; CANON.md §B (ATB combat), §D11

| Action | Requirements | Effect |
|--------|--------------|--------|
| `attack` | gauge full; living target | Weapon damage to target (server damage formula, content-defined) |
| `skill` | gauge full; class skill known at current `run_level` build; any resource costs met | Skill effect (damage/heal/status per content tables) |
| `item` | gauge full; consumable present in actor's `Backpack` | Consumes the item from the Backpack; applies its effect. A Psyker's Foci fire on the turn too |
| `defend` | gauge full | Damage-reduction stance until the actor's next action (reduction value content-defined) |
| `flee` | gauge full; encounter is not a `GatekeeperBoss` | Attempts escape per the flee formula below |

Resolution ordering rules:

1. Actions resolve **serially**, one at a time, in the order the server accepts them (server receipt order for player intents; tick order for AI actors whose gauges fill on the same tick). There are no simultaneous resolutions. *(Ordering is a spec-level resolution of a canon gap — flagged in Edge Cases.)*
2. An action legal when submitted but illegal when it comes up for resolution (target already dead, actor stunned/dead) is dropped; a dropped player action leaves the gauge full and the player may re-submit.
3. `item` consumption from the `Backpack` happens at resolution time, atomically with the effect. A hero who dies or loses control of its turn before using the item keeps it. A revive aimed at somebody who is not a fallen hero goes to the first hero who is.
4. **A REFUSED ACTION COSTS THE ACTOR NOTHING AND RETURNS ITS TURN.** A rejected intent must not change a single field: no start-of-turn upkeep (no DoT tick, no Barrier decay), no `action_id` recorded as seen (so re-sending the identical order is not a duplicate), no gauge reset. Every refusal the server can see coming is therefore checked **before** any mutation, and the rejection is accompanied by a fresh `battle.turn_ready` for that actor.

   The `turn_ready` re-emission is required, not cosmetic: a client marks a hero as no-longer-ready the moment it sends the order, and `turn_ready` is otherwise only emitted on the not-ready→ready *transition*, which has already happened. Without it a refused action leaves the actor with a full gauge that the client believes is spent — the hero cannot be commanded and loses its turn to the 15 s auto-defend, so any refusal reads to the player as the ability they pressed locking that hero out of the fight.

### What an ability looks like (DG-52)

Every hero ability has its own look, drawn by the client from `ability` on
`battle.action_resolved` (`ability_scene.rs`, `ability_scene.wesl`). The table there has one row for
each ability in the shared registry, and a test holds the two together. The look is only a look: it
changes no rule and delays no turn.

- **Size comes from the registry, never from a list.** A once-a-fight call, or one learned at level
  100 or later, takes the whole picture for 2.3 s with its name in large letters. One learned at 35
  or later, or that lands on a whole side, takes it for 1.3 s with a smaller name. Every other
  ability changes only the ground around its target, for 0.8 s.
- **What stays small.** Another party's ability, the same ability again within 9 s, and anything
  within 0.6 s of the last look that took the picture. So no run of abilities flashes more than
  three times in a second.
- **A boss's open move keeps the screen.** Until it ends, hero looks stay by their targets and no
  names are drawn, because the move's words are what the player has to read.
- Health rings, wheel, target gems and numbers are never bent or tinted.
- A Psyker's Focus has a look on the turn it is cast, and none on later turns.
- **The Psyker's body plays the spell too.** Casting or reinforcing one plays that spell's own
  animation; an aspect plays the one it deepens. A spell with no animation of its own, a hold and a
  revoke play the basic attack.
- **An ability with no animation borrows one.** An upgrade plays the ability it replaces. Any other
  blow plays the basic attack, and any other help plays the first help its class has art for, or
  nothing if it has none: a body never swings to heal.
- **A boss plays its own animation for each ability** (`boss_moves`), and its plain attack for the
  rest. Every ability of a named boss has a look too, which stays round whoever it hit.
- **No body is hidden behind the turn bar.** The camera steps back until the tallest thing a creature
  does is below it, and the party stays where it was on the screen (`stature::make_room`).
- `MELD_BATTLE=1 MELD_ABILITY=<key>`, `<key>@<seconds>` or `all` shows them. `MELD_BOSS=termina
  MELD_ABILITY=third_rail` shows a boss's.
  `MELD_FEEL="ability_scene=0.5"` draws half of each, and 0 none.

### Turn timeout

An actor whose gauge is full and who submits no action within **15 s [TUNABLE]** automatically performs `defend` (gauge resets to 0). This repeats indefinitely — an unresponsive player perpetually auto-defends while enemies keep acting.

**Source:** CANON.md §B (ATB combat: turn timeout)

---

## Fading: a fatal blow takes a fighter below zero (DG-46, DG-60)

The same rule for heroes and creatures, resolved on the server's battle tick.

1. A blow for all the HP a fighter has left, or more, does not kill it. It keeps the HP it had and starts **fading**. The blow's **overkill** (what it did beyond that HP) puts it that far **below zero**. A blow a metal plate stops does nothing (DG-172).
2. From there it goes on falling, and the HP it had runs out. These are **one clock**: HP reaches 0 at the moment the fall reaches **minus its max HP**, and that is the death.
3. The overkill, as a share of max HP, sets how long that takes: from `fade_ms_max` at none down to `fade_ms_min` at `fade_overkill_full` or more. **[TUNABLE]**
4. More damage comes off the HP that is left and goes onto the fall at once, and whichever it brings nearer its end moves the clock. So a second blow always makes death come sooner. **A blow for all the HP left kills at once**, and so does one that reaches minus max HP: a blow for twice a full fighter's health kills with no fading at all.
5. **A fading fighter still acts**, slowly: the gauge fills at `fade_gauge_mult` **[TUNABLE]**, a rate and never a cap. A hero and a **boss** do whatever they like with the turn. **Any other creature hurts nobody** while it fades (DG-108): no basic attack, and only the abilities it has that take no health and rob nobody (a heal, a shield, haste, a web, a fright). With none of those its turn passes. A blow it was winding up is dropped (`interrupted`). Healed out of the fade, it fights as before.
6. **A heal has to dig the fighter out.** It climbs back up from where the fall has got to, and **saves** only if it ends **above zero**, with what is above zero as its HP. Less than that raises the fall and the HP left with it, which buys time. So a big heal, or a quick one, is what saves somebody hit hard.
7. **Regen** saves only a fighter who is below zero by less than one drip. Further down it does nothing: it neither slows the fall nor holds anybody in it.
8. That death is the only one there is: it is what counts a fall, charges durability, breaks a pack and decides who has won.

What follows from it:

- **Ending the fight.** A side has lost when its last fighter dies, not when its last fighter starts fading. A fight against nothing but fading creatures ends by itself, and only a boss among them can still win it first. A party that is wholly paralysed loses, fading or not.
- **Poison and burns** can start a fade. They never restart one.
- **Fleeing.** A fading hero can flee, or see the fight won, and leaves it with what HP is left. A skittish creature that is fading does not run. A creature still fading when the party leaves survives with what it had.
- **Targets.** A creature picks by its own profile among the heroes that are not fading, and among all of them only if every one is. A party-wide blow lands on everybody. A blow whose target has gone looks for a creature that is not fading; care with no target goes to an ally that is.
- **Bosses.** A fading boss is in Extremis whatever its HP. Its open trial is dropped with nobody paying for it, and it opens no other. A cast already in the air lands if the boss lives that long. A body it summoned counts as felled once it is fading, and a fading hero is not asked to answer a trial while another stands.
- **Missing-HP effects** (Eradication) read the HP there is, so they grow as it drains.
- **A mender's own price** can be paid below zero, and takes the mender further down. It never kills outright.
- **Pack leaders** lead until they die, but cannot call while fading.

It rides `statuses` as `fading:<ms left>:<HP below zero>`, beside the `hp` that is left. It is neither an affliction nor a boon, so no cure lifts it. `status_applied` says `fading` when it starts and `saved` when a heal stops it.

On screen only the fall is shown: the health ring empties, and fills again from the front, black burning red at its leading end, with the number below zero (`-12/40`) running down like Regen backwards. When it is full and red the body is dead.

---

## Regen

Regen gives HP back on a clock of its own, every `regen_every_ms` (2 s), whoever's turn it is. **[TUNABLE]** Each grant is a small share of the holder's max HP and at least 1, so for a hero of the first floors it is 1 HP every 2 seconds. It stacks up to `max_effect_stacks`, sheds `regen_decay_fraction` of itself (at least 1) every `regen_fades_every_ms`, and never falls below what the holder was born with (a Resonant's own). It gives nothing at full health.

A Mending Draught (`UX-51`) drips on the same clock but does not fade: it gives `mending_share` of the drinker's max HP, spread evenly over `mending_ms`, so every hero gets the same share. It counts as one stack until it is spent, a second one adds its HP and starts the time again, and a drip at full health is wasted.

---

## Trapped rooms (DG-55, DG-59)

A fight can be held inside a trap, and the trap takes part in it. Each room is a row of `meld_proto::rooms`, and its numbers are `[rooms]` in balance. **[TUNABLE]**

| Room | What it does |
|---|---|
| **Acid Mist** | Every `acid_every_ms`, `acid_hp` to **every body in the fight**, as poison: 1 HP every 2 seconds |
| **Poison Darts** | Every `dart_every_ms`, one body at random, hero or creature, loses `dart_hp` and is **poisoned** until cured |
| **Furnace** | Every `blast_every_ms` (60 s), every body loses `blast_share` of its max HP, as fire |
| **Crushing Walls** | `crush_after_ms` (2 min) into the fight, **every hero dies**. Creatures do not. |

1. The clock starts when the opening beat ends, and runs through everyone's turns. Heroes who join late join the clock as it stands.
2. The Furnace and the Crushing Walls **show their clock**. Beating the pack or fleeing before it runs out is the answer to the walls.
3. The Furnace measures its share against an **average hero** when that is smaller than the body's own health, so waiting cannot win a fight against something huge.
4. All but the walls are damage of the room's element. A resistance, weakness or immunity counts, and metal plates do not stop it. A body that **absorbs** the element is healed instead: both oozes absorb poison in every fight, and a bog serpent does at half strength. A body that poison cannot hurt is not poisoned by a dart.
5. It is nobody's blow: it cannot crit, is not softened by `ward`, and sets off no recoil, streak or counter.
6. It can start a fade and end a fight, on either side. A body already fading is left to its countdown, and a Rift Knight out of the field is not touched. The walls are the exception: they kill a hero in either state, outright.

Gauges, turns and orders carry on through a strike.

Where rooms are found: [dungeons.md](./dungeons.md). Server-side: `meld_battle::room`.

---

## Flee

**Source:** CANON.md §B (ATB combat: flee); GDD.md §5

```
flee_chance = clamp(0.60 − 0.10 × max(0, encounter_tier − party_tier), 0.05, 0.60)
```

- Base **60%**, minus **10% per tier** the encounter is above the party's level tier, never below **5%** **[TUNABLE]**.
- `encounter_tier` = `tier(d)` of the encounter's spawn distance. `party_tier` is the tier equivalent of the party's level: `floor(avg_run_level / 8)` (derived by inverting `mlevel(d) = d/12.5` through `tier(d) = floor(d/100)`; spec-level derivation — flagged in Edge Cases).
- **Gatekeepers: flee is disabled** — the `flee` action is not offered/accepted in a `GatekeeperBoss` battle.
- A successful flee removes the fleeing player's side from the battle and returns their avatars to the overworld (see Outcomes). A failed flee consumes the actor's turn (gauge resets to 0).
- **Flee has a toll (economy.md S1).** The run **continues** — you are not dead — but fleeing spills part of your haul: on a successful flee each fleeing player forfeits `flee_chit_loss_fraction` of their un-banked chits **[TUNABLE]** (default **0.5**), and every non-permanent item they carry (Party Inventory material, **every hero's pouch**, and red-chest looted gear) is independently dropped with probability `flee_item_drop_chance` **[TUNABLE]** (default **0.25**). Both containers are rolled: an exempt pouch would make "stuff the potions onto the heroes" a way to flee for free. Insured (blue) equipped gear is owned, not carried, and is never at risk. This is what makes fleeing a real decision rather than a free reset; the toll is applied server-side and mirrored to the client via `run.backpack_update` (removals for the **inventory half only** + negative `chits_delta`), a fresh `run.pouches` when any pouch spilled, and a fresh `run.gear` snapshot — with the `battle.ended`/`fled` message reporting everything dropped from both.
- The **forced flee** applied to a disconnected party in a standard encounter bypasses this formula and always succeeds (structural) — see [disconnect-handling.md](./disconnect-handling.md). The chit/item toll above is scoped to a **player-initiated** flee.

---

## Battle Merge (Expandable Party / Raid)

**Source:** GDD.md §5; CANON.md §B (ATB combat: battle merge), §D5, §D13

1. If a player touches an enemy that is already in a `Battle` (including a `GatekeeperBoss`), their party **joins that battle** — the battle merges parties; the `MazeInstance`s themselves are never merged (CANON.md §D13).
2. **Any battle holds up to `merge_cap_parties` (4) players' parties**, 16 heroes, whatever it is against **[TUNABLE]** (CANON.md §D5). They may come in at any time while the fight lasts, from within `[ai] join_radius` of it. One that would exceed the cap does not join, and its player is told the fight is full.
3. Every joining combatant **enters at gauge 0**.
4. **No mid-fight rescale:** enemy stats, HP, and composition do not change when parties join or leave.
5. **Another pack may join the other side** (DG-57): in a delve, a pack already running the party down when a fight starts joins that fight ([dungeons.md](./dungeons.md)). Its bodies enter at gauge 0 as groups of their own, wearing `front:<n>`, the order their pack came in. At most one creature in a battle hunts the party's roles, late arrivals included.
6. Gatekeeper HP pools are **sized for 8 combatants at spawn**, regardless of how many actually fight.
7. The battle UI expands to show all active parties; battle state is synced to every participating client.

---

## Rows, Cover and Being Surrounded

The same rule for heroes and creatures.

1. A fighter stands in the front row or the back. **The back row has cover**: a physical blow does it `back_row_damage_mult` of its damage, and a creature aiming at it strikes somebody in front instead, except `back_row_target_weight` of the time. **[TUNABLE]** Spells, elemental blows and weapons that reach past the front ignore cover.
2. It pays for that: the back row's own physical blows do `back_row_attack_mult` of their damage, unless the weapon reaches. **[TUNABLE]**
3. **Whoever is surrounded has no cover** (DG-62). The back row takes physical blows in full and nobody steps in front of it. It still pays for standing back.
   - **Heroes** are surrounded while creatures of two packs that came in separately are both standing.
     Up to four packs can be round them (DG-119), one on each side: left, right, ahead, and behind, on the camera's side.
   - **Creatures** are surrounded while heroes of two parties are both standing.
4. It ends as soon as one side is clear, and cover comes back.
5. **Enemies at the party's back hit harder** (DG-108). A surrounded party faces the earliest pack still standing. Anything a creature of another pack does to a hero does `behind_damage_mult` of its damage. **[TUNABLE]** When the pack they face is down they turn to the next one, and its blows are ordinary again. Heroes get nothing for standing behind a creature.
   On screen the heroes stand facing that pack. When only one side is left, the camera swings round until it is straight ahead and everybody walks to their new places (UX-39, `arena_turn.rs`).

A surrounded fighter wears `surrounded` in `statuses`. On screen, a back-row fighter without its cover wears a broken shield.

---

## "Walking Away Doesn't Pause"

**Source:** GDD.md §5; CANON.md §B (ATB combat)

1. A `Battle` advances on the server tick regardless of player attention, input, app focus, or connectivity.
2. Enemy gauges fill and enemy actions resolve normally while a player is unresponsive; the player's own full gauge converts to `defend` every 15 s (turn timeout).
3. There is no pause mechanic anywhere in maze combat. The only ways a battle stops affecting a player are its terminal outcomes (victory, defeat, flee) or the disconnect rules in [disconnect-handling.md](./disconnect-handling.md).

---

## Flow: External Heal Injection (Overworld → Battle)

**Source:** GDD.md §6; CANON.md §S

1. Player B, on the overworld and **not** in the battle, drops a consumable (e.g. a health potion) from their `Backpack` onto Player A's in-battle avatar sprite.
2. The server validates: item exists in B's `Backpack`; A is in an active battle in the same instance; drop position coincides with A's avatar.
3. The item is consumed from B's `Backpack` and its effect is applied to A **inside the ATB battle immediately** (next tick), without consuming any combatant's turn or gauge.
4. All battle participants see the effect via battle state sync. Ordinary backpack drops (not onto a battle sprite) simply place the item on the overworld for pickup (GDD.md §6) and do not interact with battles.

---

## Battle Outcomes

**Source:** GDD.md §2.2, §5; CANON.md §B (ATB combat, Death & durability), §G

| Outcome | Trigger | Battle effect | Run-lifecycle consequence ([run-lifecycle.md](./run-lifecycle.md)) |
|---------|---------|---------------|--------------------------------------------------------------------|
| Victory | All enemy combatants dead (fading is not dead) | Battle ends; server rolls loot (banded by `tier(d)`, red floor `d ≥ 300`) into participants' `Backpack`s; XP awarded; `ClassEmblem` drops on Gatekeeper kills; per-instance Gatekeeper clear flag set | Runs stay `active`; run-level-ups applied |
| Defeat | All combatants on a player side dead (fading is not dead) | That side's players are removed; battle ends when no player side remains (monsters persist) | Each defeated player's run → `died` (backpack + run levels deleted, blue gear at ×0.9 durability) |
| Flee (voluntary) | Successful `flee` roll | Fleeing side removed; avatars return to overworld near the encounter; no loot, no XP for the fled encounter | Run stays `active` |
| Forced flee (disconnect, standard encounter) | Disconnect grace expiry | Always succeeds (structural); avatar left `sleeping` on overworld | Run stays `active`; see [disconnect-handling.md](./disconnect-handling.md) |
| Partial outcome (merged battles) | One party wiped/fled while another fights on | Battle continues for remaining parties; outcomes applied per side as they occur | Per-player consequences as above |

---

## XP and Run-Level-Up During Runs

**Source:** CANON.md §B (Hubs & run levels: XP); GDD.md §2.2, §4

1. Victory awards combat XP to each surviving participant (per-monster XP values are content-defined **[TUNABLE]**).
2. XP accumulates against `xp_to_next(L)`; the curve is stated in **fights**, not points: level `L` costs `[runs] fights_per_level_base` same-level encounters plus one more every `fights_per_level_ramp` levels, and one more every `fights_per_level_ramp_late` levels once past `fights_per_level_knee`. `xp_to_next(L)` multiplies that by what a same-level encounter actually pays (`meld_run::xp_to_next`), so retuning creature XP retunes the ladder with it. At shipped values (base 2, ramp 5, knee 100, late ramp 15): L10 costs 22 at-level fights, L20 65, L30 128, L100 21 and L255 31 — the deep ladder **plateaus** rather than flattening. On crossing the threshold the hero levels (multiple levels per battle possible), up to `[runs] max_hero_level` = 255 **[TUNABLE]**.
   The encounter pays a **pool divided among the heroes still standing** (`award_hero_xp` takes the living count separately from party size), so the last survivor of a bad fight banks all of it. Each hero carries its own banked XP and its own next-level bar.
3. `run_level` gains are ephemeral: they exist only within the current run and are deleted at any terminal transition (even `extracted` — extraction banks the Backpack, never the level).
4. Combat XP is entirely separate from `MeldSkill` XP (which is credited only in hubs and on extraction).

---

## A Shifter's two blades (DG-133)

A Shifter with blades in its hands strikes twice: a basic attack, Backstab, Assassinate, Ransack, Mug and Grand Larceny each land as two hits that add up to what one used to do. Each hit is dodged on its own, and in a basic attack each can be a critical. A combo the first hit sets off counts for both. With a sling or a thrown spear in the main hand it is still one hit. On the wire the status `other_hand` comes between the two in the list of effects, and the client shows the second a beat later.

---

## An order is only asked for when it will be taken (DG-132)

A hero's gauge is sent as full only while the server will accept an order for them. In the opening beat after a surprise a hero can already have a full gauge, and is shown just short of it until the beat is over. A refused order sends `battle.turn_ready` again, and the client offers that hero's orders again at once.

---

## Wind-ups and cutting in (DG-67)

1. Every ordinary creature knows one heavy blow from level 1, and always winds it up. A wind-up lasts at least `windup_ticks_min` (3 s), whatever the ability says. While it is in the air the creature's gauge does not fill. If it is for one hero it names them when it starts and hits them; if they fall or leave the field first it turns on somebody else, and names them while they can still answer it. Whoever joins or starts watching mid-fight is told of every blow in the air. An ordinary creature's hits `[windups] hits` times as hard as its ability says.
2. **What answers it is the ability's own** (`DG-123`, `DG-195`). Every ability that is wound up names its kind; there is no default. What it does fits the creature: a drain feeds it, a charge runs down the hero it was aimed at, a lunge sets a hero back. No ordinary creature's heavy blow leaves an affliction. Each kind is drawn its own way on the floor. All the numbers are in `[windups]`.
   - **Jaws** close round the feet of the hero they are for. No blow stops them. A guard leaves `jaws_guarded` of what a guard already lets through, and the creature is staggered. They land `jaws_notice_ticks` after that hero's next turn comes up, so there is always a turn to guard in. If that would take longer than `jaws_ticks_max`, they go for whoever acts soonest instead.
   - **Plates** stand round the creature. Each stops one whole hit and breaks, however hard the hit was, and takes an equal share off the blow (`DG-135`). A skill that lands several times breaks one, but each of a Shifter's two blades breaks its own. Whatever else the hit does (a knock, a mark) still happens, and poison or fire already on the creature is not stopped. With all of them gone the blow is stopped. There are `plates` of them, and one more for every `plates_every_levels` of the creature's levels, up to `plates_most`. A stopped hit carries the effect status `blocked`.
   - **An eye** opens in front of the creature. Any critical hit on it stops the blow, and nothing else a hero lands does. Hits on it are more likely to be critical, by `eye_crit_first` as it opens and up to `eye_crit_last` as it strikes.
   - **Swollen** creatures want leaving alone. The first hero to strike one is hit by the blow `swell_bursts_ticks` later. If nobody has by `swell_ticks`, it goes flat: the turn is lost and it is staggered. What a Psyker already holds on it does not burst it.
   - A skill that knocks a turn back stops any of them.
   - What rides on the blow goes with it: a heal or a gauge loss shrinks by the same share, and a status or a theft takes hold that often.
3. **Stopped** means the blow is lost with its cooldown spent, the creature starts from an empty gauge, and it is staggered until it acts. It earns no rebuke. It then has the same guard as a knocked one (`gauge_guard_turns`): its next wind-up cannot be stopped, so that one is told as jaws whatever it would have been. A swell stays a swell.
4. **A boss's wind-up is weakened by its answer and never stopped by it** (`DG-195`). Only a knock stops one. It keeps its own kind, is not staggered or knocked by being answered, and spends its turn as usual. Every named boss has all four kinds, each on an ability of its own, by the level a delve first stands it at.
   - Unanswered, it hits `boss_hits` times as hard as its ability says.
   - **Jaws:** a guard leaves `jaws_guarded` of what a guard already lets through.
   - **Plates:** a boss has `boss_plates` of them at any level. Each takes an equal part of what lies above `boss_answered`, so with all of them off that share still lands. Plates that are gone stop nothing more.
   - **Eye:** a crit shuts it, and `boss_answered` lands. The mark comes down at once (`tell_met`).
   - **Swell:** left alone it still goes off, for `boss_answered`. Struck, it bursts on whoever struck it, at full.
   - **Knocked back, a boss answers with the wind-up it has used least** in that fight, of those it could use now. Any other creature still answers with its rarest ability.
   - **A wind-up never contradicts an open move** (`Watch::bars`). No plates or eye starts while the move wants blows held; no swell while it wants blows on the boss, or forbids the same order twice running. A rebuke that would break this waits.
   - A boss nobody can beat (the garden's last) stops winding up once its patience runs out, and plates no longer stop its blows, so its fight still ends.
   - The Sunken Garden's Briar Lord has none of this. His fight never changes (`bosses::fights_as_he_always_did`): his wind-ups all want a guard, and an answered move staggers him.
5. A guarding hero takes `defend_damage_reduction` off abilities as well as basic attacks. The first delve's guide tells new players what answers each kind ([dungeons.md](dungeons.md), `DG-104`).
6. A hero's blow on a creature at or past `cut_off_from` of its gauge, whose turn has not arrived, takes `cut_off_gauge_loss` off it. This happens once per turn of that creature's own. Creatures cannot do it to heroes, and nobody can do it to a boss: a party would do better swinging than answering its trial.
7. On the wire: `winding:<pct>` while winding up, where the number is how much of it is broken; `tell:jaws`, `tell:plates:<left>:<of>`, `tell:eye` or `tell:swell` beside it, unless nothing answers it; `tell_met` beside that once a boss's eye is shut; `trial_lies_open` on a boss lying open after its move was answered; `gauge_guard` while it cannot be stopped; `cut_off` once it has been held back this turn. A blow that did either carries the effect status `interrupted` or `cut_off`. A swollen creature that is struck sends a second `battle.telegraph_started`, with who it will burst on.

---

## Metal plates (DG-172)

What a Ward, a Quench or a Bulwark puts on a hero is a number of plates, not hit points.

1. A plate stops **one whole blow**, however big, and breaks. A blow it stops brings nothing else with it: no poison, no lost turn, no theft.
2. **Mind and Ethereal** attacks go straight through, and say so. So does poison or fire already burning on the hero, and whatever a rigged room does.
3. A hero carries at most `[battle] max_effect_stacks`. One falls off by itself every `plate_lasts_turns` of their own turns.
4. How many each ability gives is in `balance.toml` under the names that end in `_plates`. A Psyker's Kinetic Aegis puts one back a turn, up to one for each of its stacks, and its Shield puts one a turn on whichever hero has the fewest.
5. They are drawn as steel in front of the hero's feet, one for each blow left, and a broken one is flung off.

---

## Stabbed in the back (DG-171)

A Rift Knight's Blink Lance, Dimensional Dive and their upgrades go through a rift, come out behind the target and strike from there. A creature that is winding up a blow has its back open: the stab does `[battle] behind_damage_mult` times as much, and says so. The knight is seen to leave and to come back, its ring waits where it stood, and after a Dive it stays gone for as long as it carries `phased`.

---

## Where an ability takes its fighter (DG-188)

1. Every hero ability has one way of moving: up to whoever it is for and back, through them and round, a leap, out behind them, along the whole line, from side to side, a flicker, a jump, or none. A Shifter's Backstab and Assassinate come out behind the target.
2. Creature moves named for one (a pounce, a gore, a trample, a bite) travel too. The rest strike from where they stand.
3. It is drawn by the client and changes no rule. Damage numbers, the ability's effect, the health ring and a death wait until the body arrives. Health rings stay where their fighter stands.

---

## The pack's mark (DG-155)

Creatures that gang up share one mark and shout when it is set or moves. Whoever it is on carries `hunted` for as long as it holds, and a thin red ring with four points round it lies on the ground under them. It goes when they fall or when fewer than two that gang up are left standing: one creature is no pack, and the last of one marks nobody (`DG-190`).

---

## Creatures that multiply (DG-169)

1. **Slimes split.** An ordinary slime brought to `[multiplying] split_at` of its health starts to pull itself in two. When it is done there are two, each with all the health the one had left at that moment and `split_atk` of its strength. A half can split again, `splits` times in all. What ailed the whole one is gone from both halves, and what helped it stays (`DG-191`). On screen, both rings count down from what the whole one had while the halves move apart.
   - **A hit while it is straining counts on both halves** (`DG-204`): it is taken off the whole one, so both come out smaller. One that kills it leaves none.
2. **Fungus replicates.** A sporeling or myconid spends its second turn, and every `bud_every_turns`th after it, throwing spores to grow a copy with `bud_hp` of its health and `bud_atk` of its strength, `buds` times. A copy grows none of its own.
3. **Tinder wolves call** (`DG-204`). A wolf howls on its second turn, and every `call_every_turns`th after it, and another runs in with `call_hp` of its health and `call_atk` of its strength, `calls` times. One that was called calls nobody.
4. **All three are wind-ups** (`DG-204`). They last `windup_ticks`, or until `windup_notice_ticks` after the next hero's turn if that is longer, so a lone hero has time for a hit, and never more than `windup_ticks_max`. A knock stops one: a slime has to act before it can try again, and a fungus or a wolf waits its turns over again. No tell stands on the floor and no words are said. A slime is seen pulling apart, a fungus throwing more and more spores into the air, and a wolf sending rings out from its head. On the wire it is `winding:0` with `grows:split`, `grows:spores` or `grows:howl`, and a `battle.telegraph_started` with an empty `callout_text`. A called wolf carries `called:<who>`.
5. None of it happens past `crowd` creatures standing (fewer on a delve floor that sets its own `crowd`), and no boss does either. What they add pays no more experience or loot.

---

## Invariants

1. **Server authority:** every gauge value, damage number, status application, flee roll, loot roll, and XP award is computed server-side; clients submit intents and render results.
2. **Real-time only:** battles never pause; gauge fill is a pure function of ticks elapsed and `speed_stat`.
3. **One action per full gauge:** an actor can have at most one action resolve per gauge fill; the gauge resets to 0 on resolution (including auto-defend).
4. **No mid-fight rescale:** enemy stats and HP never change due to merge, leave, disconnect, or party size after spawn.
5. **Merge caps are hard:** a battle never exceeds 2 instances / 8 players (normal) or 4 instances / 16 players (Gatekeeper) [TUNABLE values, hard once configured].
6. **Gatekeeper no-flee:** `flee` is never accepted in a `GatekeeperBoss` battle — including disconnect handling (auto-defend, never auto-flee).
7. **Loot flows to Backpack only:** battle rewards never write to the `Vault` directly ([run-lifecycle.md](./run-lifecycle.md) invariant 2).
8. **Battles are ephemeral:** a `Battle` lives in instance memory and is discarded with the instance; no battle state persists.

---

## Edge Cases

- **Resolution ordering is a canon gap:** CANON defines gauge mechanics but not what happens when several gauges fill on one tick; this spec mandates serial resolution in server-acceptance order. Flagged for design confirmation.
- **`party_tier` definition is derived:** CANON says "per tier the encounter is above party level tier" without defining a level→tier mapping; this spec uses `floor(avg_run_level / 8)`. Flagged for design confirmation.
- **Target dies before action resolves:** action is dropped; player actions may be re-submitted (gauge remains full), so a dropped action never silently wastes a turn.
- **Action refused on submission** (an ability that belongs to another class (`DG-25`; a hero casts its own class's kit and nothing else, whatever the client sends), ability not yet unlocked, a once-a-fight call already spent, a resource cost the actor cannot pay, an item that is no use in a fight or belongs to another class, a revive with nobody fallen, no target given): the actor keeps its turn, its `action_id`, and its exact state, and is re-announced as ready — see Resolution ordering rule 4. A refusal is free however many times it is repeated.
- **Item drop race:** if B's heal lands the same tick A's side is defeated, defeat wins (terminal outcomes resolve before external injections queued later in the tick); the item is not consumed if the effect cannot apply.
- **Merge attempt above cap:** no error subscreen; the toucher simply does not enter the battle and remains on the overworld.
- **All players in a merged battle disconnect:** disconnect rules apply per side; a Gatekeeper battle can proceed with every player side auto-defending until wipe or reconnect ([disconnect-handling.md](./disconnect-handling.md)).
- **Speed extremes:** `speed_stat ≥ 400` fills the gauge in a single tick; implementations must still enforce one resolution per fill (no multi-action per tick from overshoot).
- **15 s timeout vs. flee:** auto-defend (timeout) is not a flee; an AFK player in a standard encounter stays in battle indefinitely until the enemy kills them or an ally intervenes — only a *disconnect* triggers forced flee.
- **Fled-encounter monster state:** after a voluntary/forced flee, the monster remains on the overworld (with its current HP — no rescale/reset rule in canon; flagged as a content decision).
- **Zero-player battle:** if every player side flees or wipes, the `Battle` entity ends; monsters return to overworld behavior.

# Conditions — what holds you, what it does, and what lifts it

An **affliction** does not wear off. A **boon** does. That asymmetry is the whole design: waiting
out a debuff by standing still is not a decision, while a buff that never faded would make the
opening turns of a fight the entire fight.

The classification lives in [`meld_proto::statuses`](../../shared/meld-proto/src/statuses.rs) and
both sides read it. An unrecognised condition counts as a **boon** on purpose — a new boon
mistaken for an affliction becomes permanent and breaks every fight, while the reverse merely
keeps the old timer.

## Afflictions

| Condition | In battle | On the road | Family |
|---|---|---|---|
| `poison` | Damage each turn, a fraction of your own max HP | **Bites per step.** Floors at 1 HP — it grinds, it does not finish | Venom |
| `burn` | As poison, fire-typed | As poison | Venom |
| `wasting` | `wasting_dot_fraction` of your own max HP each turn, more than a hero can mend alone. Only a boss authored `wasting = true` inflicts it (`DG-22`) | As poison | Venom |
| `slowed` / `web` / `chill` / `bind` | Gauge fills slower | **Drags a march** to `bindings_move_mult` of your speed | Bindings |
| `paralyzed` | **Cannot act.** The gauge fills and the turn is spent standing there. Each held turn you try to break it, on **Will** | — | Bindings |
| `marked` | Everyone hits you harder | — | Senses |
| `distracted` | You swing wide | **Reverses the movement controls** (keyboard/stick; a tap destination is left alone) | Senses |
| `blinded` | You swing wide | **The server stops sending you creatures.** Most of the screen is black | Senses |
| `dread` | **Cannot act on ENEMIES.** Defend, drink, mend yourself or an ally, even swing at one — all still yours | — | Mind |
| `confused` | **Your order is replaced by a random one**: a random action from your own kit, at a random living combatant, friend or foe | — | Mind |
| `frenzied` | **Control is taken away** — it attacks on its own | — | Mind |

## Boons (these still expire, deliberately)

`hasted`, `barrier`, `regen`, `evasion`, `insight`.

## How hurt a creature is (DG-37)

A creature is **Injured** at `[battle] injured_hp_fraction` (half) of its max HP and in
**Extremis** at `extremis_hp_fraction` (a tenth). Neither is applied or cured: both are read off
its health every time, so healing it back over the line ends them. They ride the wire as
`injured` / `extremis`, and the client never names them: the pool in the creature's health ring
turns **yellow** once it is Injured and **orange** in Extremis (`battle_rings::pool_rgb`; owner
decision 2026-12-21, after nobody read the words EXTREMIS! or INJURED! as anything). A hero has
neither.

They are the only two health gates a creature ability has (`MonsterAbility::when`). The old
per-ability thresholds (35% to 70%) all became Injured, so a player learns two moments in every
fight instead of six. Extremis includes Injured: an Injured skill stays in the pool to the end.

Every named boss has one skill for each (`every_boss_has_an_injured_and_an_extremis_skill`). The
Extremis one is a telegraphed last stand, a heavy blow on the whole party with a long cooldown,
so a party that sees it coming can finish the boss before it lands. It never heals, or a boss
could climb back out of the stand it is meant to end on, and it is never the boss's rebuke: the
rebuke ignores conditions, so a boss at full health would answer an interruption with its last
stand. Ordinary species get theirs later.

## What lifts an affliction

A cure answers a **condition**, not a checklist. A poultice draws venom out and has nothing to
say about being blinded.

| Answer | Lifts |
|---|---|
| Keeper **Poultice** (rung 5) | Venom |
| Resonant **Sanctuary** (rung 35) | Mind |
| **Clarity Draught** | Mind |
| **Panacea** (tier 3) | Everything, and priced like it |
| **A physical hit** | `dread`, `confused` — on a creature as much as a hero |
| **Any healing** | `frenzied` |
| **Another hero's healing**, a skill or a poured potion | `wasting` |
| **Will** | `paralyzed`, a small chance each held turn |

The last four matter most: they are the answers that are not a bottle. A martial party with no
mender can slap a frightened ally back into the fight, and the same works on the creature it is
hitting.

## Rules worth knowing before you touch this

- **A wholly paralysed party is a DEFEAT.** Paralysis skips the turn, so without it nobody can
  act while the creatures work through them — the unbounded soft-lock a gauge *cap* used to
  cause. Paralysis is also the one affliction with a way out that is not a cure, and its break
  chance is capped below 1.0 so curing it never becomes pointless.
- **Confusion does NOT roll `Item`.** Drinking your last Panacea by accident spends something you
  cannot get back — a different and much crueller mechanic than swinging at the wrong person.
- **Blindness is enforced server-side.** People will hack the client, so a blinded party is not
  *sent* the creatures. `check_touch` still runs off server positions: you walk into what you
  cannot see and the fight starts anyway. Any future "you cannot see X" belongs in that cull,
  never in the renderer alone.
- **Afflictions are run-scoped**, carried on `hero_afflictions` beside `hero_hp`, so walking away
  from what poisoned you is not a cure.
- Magnitudes are `[affliction]` and `[battle]` `[TUNABLE]`s. `base_ward` is 0 for martials and 1
  for casters because ward is subtracted FLAT: at 4 it floored an early creature ability from 4
  damage to 1 and made a starting party nearly immune to the elemental half of the game.

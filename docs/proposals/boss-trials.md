# Boss trials and arenas

> **Status: live on the server (FS-4, EW-0).** Every delve boss that is not `wasting` is armed,
> its room is an arena, and the fights have been [played](#played). The client performs each line
> over the fight ([On screen](#on-screen)). What remains is in [What is left](#what-is-left).

A **trial** is a timed test a boss opens on its own turn. The party answers it and leaves the
boss open, or pays. Each boss has its own, as a row in one registry
([`meld_proto::trials`](../../shared/meld-proto/src/trials.rs)) that the engine, the client and
the harness all read. Numbers are in `[boss_trials]`.

**Finding out what each one wants is the game.** The words act out the threat and never give an
instruction or a count, and a test holds them to that. What teaches is the cost: the first miss
hurts, each one after it hurts more, and a party that never works it out usually loses.

Before this, ten of the eleven bosses asked nothing of the player beyond curing dread.

## Rules

- **Armed by the spawn, off by default.** `MonsterSpawn.trial` is false unless set. World
  gatekeepers, bounties and the end fight keep the fights they were measured with. A `wasting`
  boss is never armed. An unarmed fight draws no extra dice.
- **Opens on the boss's own turn**, in place of an ability and ahead of a pending rebuke, never
  during a cast. It is not in the ability pool, so nothing about the rebuke changes.
- **`Channel`** freezes the boss's gauge while the trial is open. **`Acts`** lets it keep fighting.
- **Answered:** the boss's gauge empties and it is `staggered` until it next acts. This does not
  go through `deny_gauge`, so no rebuke is armed. A cast already in the air lands first.
- **Missed:** paid once, when the window ends. Every cost to a hero is a share of its max HP. A
  Barrier soaks it; armour and rank do not.
- **Void, and nothing is paid:** the boss dies or reaches Extremis, the named hero falls or their
  player leaves, or a marked hero becomes unable to act. None opens after Extremis.
- **Someone must be able to answer.** A hero who is down, paralysed, frenzied or confused, or whose
  player has gone, is never marked. `Guards` and `Blows` ask only for what the heroes able to act could give, and
  less if one falls or leaves. If nobody is able, the trial does not open.
- **A grudge.** Each miss adds one, up to `grudge_max`, and each answer takes one off. A miss
  costs `miss_growth` more for each grudge held before it, never past `miss_max`, so a hero at
  full health lives through any one of them. From the second grudge on, the boss also takes
  less of every blow (`grudge_hide`) and deals more (`grudge_wrath`). The first miss therefore
  costs only what it costs.
- **After a miss the next trial comes sooner** (`again_ticks`), so the lesson is repeated while it
  is fresh.
- **It always ends.** Past `rage_after_ticks` (six minutes) no more trials open and every blow by
  either side grows by the same step, over and over, until one side falls. Each time a boss with
  trials heals itself, by its kit or by a missed trial, the heal is worth `self_heal_fade` of the
  one before. Both apply only to a fight with trials.
- **Dread** is lifted from heroes when a trial that wants striking opens, and cannot land on them
  while it is open, because a dreaded hero is refused every attack on an enemy.
- **A turn nobody ordered** (the 15-second timeout, a frenzy, a confused swing) can land a blow
  but neither answers nor offends.
- **A Psyker's Defend counts.** Ticks from a Focus it holds never offend; casting or reinforcing
  one does.
- **A gauge knock** during a `Damage` trial takes a fixed slice off the bar, once per turn.
- **An all-enemy blow does a quarter to a body** (`body_splash_mult`), so a body falls to whoever
  aims at it and not to a party that never noticed it.
- **Summoned bodies** are worth nothing and fall when the trial closes or the boss dies.

## The trials

| Boss | Asks for | Mode | Shell | If missed |
|---|---|---|---|---|
| **briarlord** | `Marked`: the named hero Defends | Channel | yes | 30% to that hero, 10% if guarding |
| **gloamhound** | `Body`: kill two shades, from Injured | Acts | yes | 18% to all |
| **rustfang** | `Blows`: two damaging turns a hero | Acts | yes | 18% to all |
| **choirmother** | `Damage`: 15% of her max HP | Channel | | She heals 8% |
| **pyrewarden** | `RefrainStrikes`: do not strike it | Channel | yes | 12% to all per strike, to 35% |
| **sepulcher** | `Body`: break the headstone | Acts | yes | 8% to the held hero each boss turn, then 18% |
| **hollowbishop** | `RefrainSkills`: use no skills | Channel | | 12% per skill to whoever used it, to 35% |
| **ironmaw** | `Damage`: 15% of its max HP | Acts | | 8% to the held hero each boss turn, then 18% |
| **weepingcolossus** | `Timing`: strike when the light shows | Channel | while shut | 18% to all |
| **miredrowned** | `Guards`: one Defend a hero | Acts | | 18% to all |
| **ashenleviathan** | `Blows`, then `Damage` once Injured | Channel | first only | 18% to all |

Costs are the first miss of a fight.

**The colossus** folds shut for seven seconds and then cracks open for seven. A blow while it is
shut is halved and makes it ask for two more; blows while it is open crack it, and it takes half
as many as there are heroes. Cracked, it lies helpless for what is left of the window, so the
party that waited and then all struck at once gets the longest opening.

**The briarlord is shelled while he points**, because otherwise the named hero could stall on
their Defend while everyone else hit an idle boss.

A **shell** halves what the boss takes. The words each boss says are in the registry, the same
ones the client performs. No two bosses share a watch, a mode and an opening.

Any party can answer all of them: `Damage`, `Blows`, `Body` and `Timing` need only attacks, `Marked` and
`Guards` need Defend, `RefrainStrikes` leaves Defend, healing and items, `RefrainSkills` also
leaves Attack.

**Windows** (100 ms ticks): 180 to break, kill, guard together or answer a mark, 120 to
refrain, 70 shut and 70 open for the colossus. A turn may take a person 15 seconds and one person commands up to four
heroes. A marked window holds two turns for the slowest class at its base speed, one if webbed.

## On the wire

No new messages. Tokens ride `statuses`:

| Token | On | Meaning |
|---|---|---|
| `trial:<watch>` | boss | One is open: `damage`, `blows`, `marked`, `body`, `guards`, `no_strikes`, `no_skills`, `wait` |
| `trial_left:<0-100>` | boss | How much is left to do, in tens. Absent for `no_strikes` and `no_skills`, and for `wait` until it cracks |
| `trial_count:<n>` | boss | Blows or guards still wanted. For `wait`, only once it cracks |
| `trial_offences:<n>` | boss | Strikes or skills it forbade, or blows struck too soon |
| `trial_secs:<n>` | boss | Seconds left |
| `trial_clock:<left>/<of>` | boss | Seconds the words have left to run, of how many. The window, or for `wait` the time until it cracks |
| `trial_grudge:<n>` | boss | Misses not yet answered for |
| `trial_rage:<n>` | boss | Steps past `rage_after_ticks` |
| `trial_mark` | hero | The hero it names |
| `summoned` | body | Called by a trial, worth nothing |

- **Opening:** a `Channel` sends `battle.telegraph_started` with the tell and the true end tick; an `Acts`
  sends `battle.action_resolved` with the tell as its callout and a `trial_opened` status.
- **Closing:** `battle.action_resolved` from the boss with `trial_answered`, `trial_missed` or
  `trial_over` (void, no words), then the bodies' `ko`, then damage or healing.
- **Bodies** arrive in `battle.reinforcements`.
- **Joining late** (`run.join_battle`), the player gets `battle.started` with the tokens, the mark and
  the bodies on it, then the opening message again with the time that is left. A watcher would get
  the same, but a fight in a dungeon cannot be watched. A joiner does not raise what an open trial
  wants.
- **There is no way back into a fight after a disconnect**: the run is over, and that player's heroes
  stay on the 15-second timeout, which never counts as an answer. So nothing is asked of them.
- **A boss grows for each player who joins** (`delve_coop_boss_hp_per_player`, once each): those
  already fighting are told in `battle.party_joined`'s `grown_enemies`.

## On screen

- **The line is the interface.** `boss_words.rs` performs it over the fight: what it is made of, how
  far the window has run and what the party has done about it all show in the letters. The words
  come from the registry, and no bubble repeats them. There is no bar, no count and no hint.
- **`trial_feed.rs` drives it from the server alone.** The opening and the verdict are messages, the
  rest is the tokens. A boss that dies, a trial called off or a new fight drops the line.
- **The whole picture changes with it** (`DG-50`, `boss_scene.rs` and `boss_scene.wesl`). Each move
  has a look of its own, which builds with the clock, answers the party's blows and ends one way or
  the other with the move:

  | Boss | While the move runs | Missed |
  |---|---|---|
  | Briarlord | All but the named hero falls out of focus as thorns close in | |
  | Gloamhound | The lights go out; each shade put down gives some back | |
  | Rustfang | Browned, and cut into plates knocked out of true | The plates jump |
  | Choirmother | A warm dream, seen double | |
  | Pyrewarden | Heat haze and embers, more for every blow he is fed | |
  | Sepulcher | Moonlight and rising mist | |
  | Hollow Bishop | Everything goes grey; answered, the colour comes back out from him | |
  | Ironmaw | Teeth close in from above and below | They snap shut |
  | Weeping Colossus | The edges of the picture fold in | |
  | Miredrowned | Water climbs the screen | It goes under |
  | Ashenleviathan | Scales cover the picture, and fall with each blow | |
  | Ashenleviathan's breath | The picture is dragged to its mouth, far out of focus | A blast of heat |

  - It changes the scene and never the state of the fight. It is drawn after the solid things and
    before the see-through ones, so the words, target gems, orders and HP digits stay sharp. Rings are
    solid, so their shaders write an alpha of 2, which the pass leaves alone.
  - Tests hold every move to a look, no look to more than three flashes a second, and the middle
    of the picture to a least light and a most blur.
  - The camera wears it only while a move runs, so a fight without one pays nothing.
  - `MELD_FEEL="boss_scene=0.5"` draws half of it, and 0 none.
- **Bodies** are a headstone that rises and breaks, and shades in the hound's own outline.
- **A grudge** burns in the ring at the boss's feet, hotter with each miss and cooler with each answer.
- **Auto-battle carries on through a trial** (`DG-49`). It knows nothing of what is asked and keeps
  swinging, so it passes the moves that want blows and pays for the ones that want a guard or
  restraint. Switching it off for the player left every hero idle while the boss wound up, and read
  as the fight having stopped.
- **A boss is lit by its own move.** A dungeon's arena is dark whatever the hour (`dungeon_dark`), so a
  boss glows with its own colours (`boss_glow`) and brightens while its move is open
  (`boss_glow_trial`), as do the bodies it brings. All three are in `feel.rs`, and
  `MELD_FEEL="boss_glow=1.3,boss_glow_trial=3.8"` tries others without a build.
- **Numbers keep to their own side of the line.** A hero's stay below it, the boss's stay by the boss
  and under the turn bar.
- **With other parties in the fight** the boss stands in the middle of a ring, so the line stands below
  the party. The briar comes from the hero's own side and stops under the allies' panel, so that a
  teammate's name can be read. Somebody who joins gets the line at once and no "FIGHT!" card.
- **To look at one:** `MELD_DELVE=underfold MELD_DELVE_BOSS=<key>` starts beside that boss in a real
  draw (`sunken_garden` for the briarlord). The boss waits 2.5 seconds before it is met
  (`BESIDE_BOSS_GRACE_MS`), so that the client has the floor and draws the fight on it. A wire test
  has to wait it out too. With `MELD_AUTOPLAY` set:
  - `MELD_TRIALS=answer` or `miss` picks the ending. Unset, the party plays on as if nothing was asked.
  - `MELD_AUTO_BATTLE=1` starts with the player's auto-battle on, to see it play through a move.
  - `MELD_LOBBY=<code>` joins that co-op group instead of diving alone, against a server named by
    `MELD_SERVER` (a build without `embedded-server`), and `MELD_JOIN_AFTER=<seconds>` stands beside a
    teammate's fight that long before joining it.
- `MELD_WORDS` performs a line in the battle mockup, and `MELD_BATTLE=coop2` adds a joined party.
  `MELD_OFFSCREEN=1` with `MELD_VSYNC=0` captures while somebody is using the machine: a covered
  window captures black.

## Arenas

Each boss of The Underfold has a room of its own, drawn in the delve's file as `[arena.<boss>]`: `@` is
the boss, `#` a wall that stands there, `.` whatever the floor already has. The draw decides which boss
stands on which floor, so the shape follows the boss and is raised round it once the draw is
made. A test refuses one that stands on anything, shuts off any ground, or does not fit every floor its
boss may be drawn to, and another walks a party up to each boss and on to the way out.

| Boss | Room |
|---|---|
| gloamhound | Two kennels, their doors toward it |
| rustfang | Thick plates in stepped halves |
| choirmother | Rows of pews before the singers' stalls |
| pyrewarden | A ring of braziers |
| sepulcher | Rows of graves |
| hollowbishop | A colonnade and an apse behind him |
| ironmaw | Toothed jaws above and below |
| weepingcolossus | Two halves of a shell, not quite shut |
| miredrowned | Ripples spreading out |
| ashenleviathan | Ribs, then the jaws, in the last hall |

The Sunken Garden is not drawn, so its two rooms are in its floors: thorn hedges round the briarlord,
kennels for the gloamhound.

An arena is a look and an approach. Nothing in a fight has a position, so it changes no number.

## Measured

`cargo test -p meld-run --test boss_trials -- --ignored --nocapture` prints the table. Real
engine, ungeared, two Clarity Draughts a hero and no healing potions, boss sizes read from the
delve files. One person gives every order, one each two seconds (`PACE=0` for instant orders).

Mixed is Explorer, Hunter, Psyker, Resonant. Four damage is Hunter, Shifter, Rift Knight, Hunter.
No healer is Phoenix Guard, Hunter, Shifter, Smithwright. Two Psykers adds a Phoenix Guard and a
Resonant.

**Plays.** *Answers* does what is asked. *Learns* ignores the first two trials and answers the
rest. *Ignores* plays its kit at the boss as if nothing had been said. *Misses* also guards
through trials that want striking, since a party that just attacks answers those by accident.

Percent of 240 fights won by the four parties at the boss's own level. "Never" is *ignores*, or
*misses* where plain attacking is the answer:

| Boss, level | No trial | Answers | Learns | Never |
|---|---|---|---|---|
| gloamhound 20 | 100 | 100 | 93 | 79 |
| gloamhound 40 | 63 | 60 | 50 | 39 |
| rustfang 20 | 100 | 100 | 100 | 11 (misses) |
| rustfang 40 | 99 | 100 | 100 | 4 (misses) |
| choirmother 40 | 15 | 91 | 91 | 11 (misses) |
| choirmother 60 | 27 | 95 | 96 | 16 (misses) |
| pyrewarden 40 | 69 | 95 | 89 | 0 |
| pyrewarden 60 | 95 | 99 | 88 | 2 |
| sepulcher 60 | 85 | 97 | 86 | 76 |
| sepulcher 80 | 37 | 83 | 64 | 42 |
| hollowbishop 60 | 95 | 100 | 99 | 50 |
| hollowbishop 80 | 47 | 93 | 92 | 2 |
| ironmaw 80 | 17 | 49 | 51 | 5 (misses) |
| weepingcolossus 80 | 5 | 83 | 79 | 17 |
| miredrowned 80 | 27 | 45 | 33 | 33 |
| ashenleviathan 100 | 50 | 50 | 50 | 2 (misses) |

| All bosses | No trial | Answers | Learns | Ignores | Misses |
|---|---|---|---|---|---|
| At level | 58 | 84 | 79 | 51 | 14 |
| Nine levels under | 38 | 71 | 61 | 34 | 6 |

**Fights unfinished after ten minutes**, of 3,840 at level: 202 with no trial, none with one,
whatever the play. Nine levels under: 224 and none. Two things sustained them: a last hero who
heals more than one boss can hurt, dealing nothing, and Choirmother's own heal, worth more than a
party that leans on a Psyker can deal. Moving the rage from six minutes to seven and a half moved
no total by more than two points, so only a fight that was going nowhere is settled by it.

Wins of 60 by party, as **no trial / answers / learns / ignores / misses**:

| Boss, level | Party level | Mixed | Four damage | No healer | Two Psykers |
|---|---|---|---|---|---|
| gloamhound 20 | 11 | 59/56/54/3/2 | 53/59/42/37/15 | 55/56/39/11/15 | 60/49/54/54/48 |
| gloamhound 20 | 20 | 60/60/55/24/0 | 60/60/57/57/47 | 60/60/55/53/2 | 60/60/57/56/54 |
| rustfang 20 | 11 | 60/60/60/56/0 | 54/60/60/60/0 | 33/54/54/54/0 | 60/60/60/60/1 |
| rustfang 20 | 20 | 60/60/60/60/0 | 60/60/60/60/0 | 60/60/60/60/0 | 60/60/60/60/28 |
| choirmother 40 | 31 | 0/41/42/36/0 | 7/56/56/56/0 | 0/55/55/55/0 | 0/14/14/16/2 |
| choirmother 40 | 40 | 0/48/48/48/0 | 38/55/55/55/0 | 0/60/60/60/0 | 0/56/56/57/28 |
| gloamhound 40 | 31 | 1/1/0/0/0 | 22/35/5/4/0 | 11/6/1/0/0 | 11/3/5/5/5 |
| gloamhound 40 | 40 | 48/43/25/0/0 | 60/58/55/55/6 | 0/0/0/0/0 | 44/43/41/39/39 |
| pyrewarden 40 | 31 | 32/60/60/0/0 | 3/60/28/0/0 | 0/54/15/0/0 | 57/60/60/0/0 |
| pyrewarden 40 | 40 | 60/60/60/0/0 | 46/60/54/0/0 | 0/49/40/0/0 | 60/60/60/0/0 |
| rustfang 40 | 31 | 60/59/53/27/0 | 53/60/60/60/0 | 1/5/5/5/0 | 60/60/60/60/6 |
| rustfang 40 | 40 | 60/60/60/54/0 | 60/60/60/60/0 | 59/60/60/60/0 | 60/60/60/60/10 |
| choirmother 60 | 51 | 0/49/47/50/0 | 12/46/46/46/0 | 0/55/55/55/0 | 18/58/58/58/44 |
| choirmother 60 | 60 | 8/56/58/53/0 | 25/56/56/56/0 | 6/58/58/58/0 | 28/60/60/60/40 |
| hollowbishop 60 | 51 | 3/60/60/0/0 | 55/60/60/53/53 | 26/60/60/11/11 | 60/60/60/9/9 |
| hollowbishop 60 | 60 | 51/60/60/0/0 | 59/60/59/58/58 | 60/60/60/58/58 | 60/60/60/4/4 |
| pyrewarden 60 | 51 | 0/60/60/0/0 | 52/55/46/1/1 | 14/53/31/0/0 | 0/60/49/0/0 |
| pyrewarden 60 | 60 | 60/60/60/0/0 | 60/60/52/5/5 | 49/59/40/0/0 | 60/60/60/0/0 |
| sepulcher 60 | 51 | 38/47/16/2/0 | 23/37/35/36/0 | 33/47/13/8/0 | 59/60/54/49/6 |
| sepulcher 60 | 60 | 60/60/57/50/1 | 40/55/49/49/7 | 46/59/42/25/3 | 60/60/60/60/9 |
| hollowbishop 80 | 71 | 0/20/11/0/0 | 27/58/59/2/2 | 0/59/56/0/0 | 59/60/60/0/0 |
| hollowbishop 80 | 80 | 3/46/45/0/0 | 51/59/58/7/7 | 5/60/59/0/0 | 54/60/60/0/0 |
| ironmaw 80 | 71 | 0/0/0/0/0 | 22/41/41/41/0 | 0/0/0/0/0 | 0/33/33/34/6 |
| ironmaw 80 | 80 | 7/13/18/20/0 | 33/46/46/46/4 | 0/0/0/0/0 | 3/59/59/60/9 |
| miredrowned 80 | 71 | 0/0/0/0/0 | 23/40/14/14/14 | 0/0/0/0/0 | 0/37/0/0/0 |
| miredrowned 80 | 80 | 0/2/0/0/0 | 30/47/29/29/29 | 0/0/0/0/0 | 35/60/51/51/51 |
| sepulcher 80 | 71 | 0/29/24/17/0 | 8/24/16/13/0 | 1/39/9/0/0 | 55/60/60/60/7 |
| sepulcher 80 | 80 | 5/52/48/15/0 | 15/38/26/23/1 | 15/51/21/5/0 | 56/60/60/60/32 |
| weepingcolossus 80 | 71 | 0/25/12/5/1 | 0/42/44/0/0 | 0/50/41/0/0 | 0/60/60/14/0 |
| weepingcolossus 80 | 80 | 0/26/34/5/4 | 10/56/45/2/0 | 0/58/53/0/0 | 2/60/58/36/13 |
| ashenleviathan 100 | 91 | 60/60/60/36/0 | 0/0/0/0/0 | 0/0/0/0/0 | 60/60/60/60/0 |
| ashenleviathan 100 | 100 | 60/60/60/54/7 | 0/0/0/0/0 | 0/0/0/0/0 | 60/60/60/60/0 |

In company and in gear (every hero in six rolled epics of the boss's depth). "Players" each
command a mixed party at their own pace, and the boss has grown for them:

| Boss, level | Party | No trial | Answers | Learns | Ignores | Misses |
|---|---|---|---|---|---|---|
| rustfang 40 | 1 players | 60 | 60 | 60 | 54 | 0 |
| rustfang 40 | 2 players | 60 | 60 | 60 | 60 | 3 |
| rustfang 40 | 4 players | 60 | 60 | 60 | 60 | 0 |
| rustfang 40 | mixed, geared | 60 | 60 | 60 | 60 | 1 |
| rustfang 40 | damage, geared | 60 | 60 | 60 | 60 | 0 |
| rustfang 40 | no healer, geared | 60 | 60 | 60 | 60 | 0 |
| rustfang 40 | two Psykers, geared | 60 | 60 | 60 | 60 | 5 |
| weepingcolossus 80 | 1 players | 0 (30 unfinished) | 26 | 34 | 5 | 4 |
| weepingcolossus 80 | 2 players | 4 (31 unfinished) | 50 | 57 | 5 | 3 |
| weepingcolossus 80 | 4 players | 19 (20 unfinished) | 60 | 60 | 0 | 0 |
| weepingcolossus 80 | mixed, geared | 2 (25 unfinished) | 43 | 56 | 10 | 1 |
| weepingcolossus 80 | damage, geared | 10 | 53 | 53 | 2 | 0 |
| weepingcolossus 80 | no healer, geared | 0 | 57 | 55 | 0 | 0 |
| weepingcolossus 80 | two Psykers, geared | 58 | 60 | 60 | 60 | 40 |
| miredrowned 80 | 1 players | 0 (38 unfinished) | 2 | 0 | 0 | 0 |
| miredrowned 80 | 2 players | 4 (31 unfinished) | 17 | 4 | 0 | 0 |
| miredrowned 80 | 4 players | 25 (22 unfinished) | 24 | 8 | 5 | 5 |
| miredrowned 80 | mixed, geared | 7 (27 unfinished) | 14 | 1 | 0 | 0 |
| miredrowned 80 | damage, geared | 46 | 51 | 54 | 54 | 54 |
| miredrowned 80 | no healer, geared | 3 | 7 | 5 | 5 | 5 |
| miredrowned 80 | two Psykers, geared | 60 | 60 | 60 | 60 | 60 |

The lone Explorer against the briarlord (level 5). *Delays* keeps hitting while marked and guards
at the last moment:

| Explorer level | No trial | Answers | Learns | Ignores | Delays |
|---|---|---|---|---|---|
| 2 | 0 | 54 | 0 | 0 | 0 |
| 3 | 3 | 60 | 14 | 0 | 59 |
| 4 | 59 | 60 | 56 | 0 | 60 |
| 5 | 60 | 60 | 60 | 0 | 60 |

What the numbers say:

- **Ignoring now halves a party's wins or worse** against most bosses. It does not yet for
  gloamhound, sepulcher at 60 or miredrowned: a strong enough party kills those before the misses
  add up. Making them bigger (`hp_percent`) is what would close it.
- **Late learners nearly catch up** (79% against 84%), except against sepulcher 80, miredrowned and
  gloamhound 40, where two misses are most of what a party can afford.
- **Answering makes most bosses easier than no trial at all**, because a channelling boss is not
  attacking. If that is unwanted, `hp_percent` is the place to take it back.
- **Stalling on the briarlord's mark no longer pays.** Below level 4 a lone Explorer must answer
  him nearly every time, and at level 2 every time.
- A boss is still close to certain or close to hopeless depending on the party, above all at level
  80. Trials cannot fix that; `hp_percent` and the kits can.
- Two seconds an order is a guess, and played fights should replace it.

## Played

Through the real server with the `meld-mcp` harness (`trials: "answer"` or `"ignore"`), world seed 424242,
ungeared, orders given at once. Mixed party unless said. "Ignored" plays the harness's usual kit.

| Boss, level | Answered: HP lost, end | Ignored: HP lost, end |
|---|---|---|
| briarlord, lone Explorer 3 | 16 of 50, won | 50 of 50, lost at the third thorns |
| briarlord, lone Explorer 4 | 12 of 55, won | 55 of 55, lost at the third thorns |
| briarlord, lone Explorer 5 | 14 of 60, won | 60 of 60, lost at the third thorns |
| gloamhound 20 | 40 of 541, won | 111, won, one hero fell |
| rustfang 20 | 71 of 541, won | 66, won |
| choirmother 40 | 44 of 941, won | 218, won |
| pyrewarden 40 | 0 of 941, won | 941, lost at the third blaze |
| sepulcher 60 | 271 of 1341, won | 318, won |
| hollowbishop 60 | 0 and 307 of 1341, won | 157, won |
| ironmaw 80 | 198 of 1741, won | 512, won |
| weepingcolossus 80 | 0 of 1741, won | 286, won |
| miredrowned 80 | 675 of 1741, won | 790, won |
| ashenleviathan 100 | 130 of 2141, won | 455, won |

- **"Ignored" is often an answer.** Rustfang, Choirmother and the leviathan want blows or damage, and
  a party that simply fights gives them. So do the gloamhound's shades and the headstone when somebody
  aims at the weakest enemy. Only a party that guards through the trial misses those.
- **Gloamhound, sepulcher at 60 and miredrowned are easy to ignore**, as measured. Miredrowned at 80
  died before the first flood came down, and before the second when the party used no skills.
- **Two players** (rustfang 20, the second joining mid-trial): the joiner heard the line and saw the
  tokens with 15 seconds left. With both guarding throughout, the misses cost 18%, 27% and 36%.

**How long a person has.** From the line to the end of the window: 18 seconds to break, kill, guard or
answer a mark, 12 to refrain, 7 shut and 7 open for the colossus. A hero who has just acted waits
for a gauge first: 4.5 seconds for a level 5 Explorer, and at level 80 from 1.5 for a Hunter to 5.5 for a
Resonant. Marks, guards, bodies and blows leave time to read the line and think. The two tight ones
are a `Refrain`, where any order given before the line sinks in is already an offence, and the
colossus, whose 7 open seconds hold several turns of a quick hero but one of a slow one. It wants half
as many blows as there are heroes, so one person ordering four still cracks it. The client's
auto-battle knows nothing of trials and plays on through them.

## What is left

1. **Client extras.** A card with the boss's title as its fight begins, and a fog and ambient
   tint of its own for each boss's fight. Neither may hint at the trial.
2. **Inert statuses.** `corrode`, `curse`, `numb`, `resolve`, `burn_ward`, `stagger` and
   `sand_veil` are authored on boss kits and nothing in combat reads them. Remove or rework them.

## Owner decisions

1. **Class emblems: undecided.** `class_emblem_drops` is always empty, every class can already be
   unlocked in a delve, and boss kills already count toward two of them. The recommendation is to
   drop emblems and count those triggers as the unlock path. That amends CANON and
   `meta-progression.md`.
2. **The colossus's early blow.** Two extra blows for each one struck too soon makes a careless
   party miss outright. One would be kinder and lets a fast party ignore the question.
3. **World bosses.** Trials are for delves only in this release. The end fight can opt in with the
   same flag once it is re-measured.

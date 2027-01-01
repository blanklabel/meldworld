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

**Auto-battle must not answer one** (`DG-56`). If a party that only swings, uses its kit and heals
usually gets through a move, the move is too simple. A test plays the client's own auto-battle
against every row of the registry with every kind of party ([Auto-battle](#auto-battle)).
Since bosses strike through their moves (DG-116) a party on auto-battle now and then heals or falls in
a way that happens to answer one, so the test allows it one in five and no more. A party that learns a
boss's moves late wins 78% as often as one that knows them, where it was over 80%.

Before this, ten of the eleven bosses asked nothing of the player beyond curing dread.

## Rules

- **Armed by the spawn, off by default.** `MonsterSpawn.trial` is false unless set. World
  gatekeepers, bounties and the end fight keep the fights they were measured with. A `wasting`
  boss is never armed. An unarmed fight draws no extra dice.
- **Opens on the boss's own turn**, in place of an ability and ahead of a pending rebuke, never
  during a cast. It is not in the ability pool, so nothing about the rebuke changes.
- **The boss goes on attacking through its own move** (DG-116, DG-217, owner's rule), with its whole kit: it attacks, casts and winds up as it does between moves. So that its moves are not all it does, its bar fills `acts_quicker` as fast, `opens_charged` of it is left as a move opens, and each blow of its own does `acts_softer` of its damage. What a missed move costs is not softened. `a_boss_attacks_and_casts_around_its_moves` holds how often. Only a boss that is lying open stands still. The garden's Briar Lord has none of this and strikes only plain blows while his is open. A **`Channel`** row is drawn as a wind-up; an **`Acts`** row is not. Its wind-ups never ask the opposite of the open move (`DG-195`, [combat-atb.md](../behaviors/combat-atb.md)).
- **Answered:** the boss lies open (`DG-195`). Its gauge empties and stands still for `open_ticks`, and it takes
  `open_damage_mult` of every blow. A colossus cracked early stays open to the end of its window, if that is longer.
  The wait for the next move starts when the opening ends. This does not go through `deny_gauge`, so no rebuke is
  armed. A cast already in the air lands first.
- **Missed:** paid once, when the window ends. Every cost to a hero is a share of its max HP. A
  Barrier soaks it; armour and rank do not.
- **Void, and nothing is paid:** the boss dies or reaches Extremis, the named hero falls or their
  player leaves, or a hero who must guard becomes unable to act (the song lets go only of one who is fading). None opens after Extremis.
- **Someone must be able to answer.** A hero who is down, paralysed, frenzied or confused, or whose
  player has gone, is never marked. Whatever is counted by the hero (plates, blows, guards) asks only for
  what the heroes able to act could give, and less if one falls or leaves. If nobody is able, the
  trial does not open.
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
- **A Psyker's Defend counts**, and its menu has one. Ticks from a Focus it holds neither answer nor
  offend: they lift no plate, crack no stone and break no silence. Casting or reinforcing one is a
  blow, at whatever it is sent at.
- **A gauge knock** during a `Brace` counts for `knock_break_share` of it, once per turn, while the held
  hero guards.
- **An all-enemy blow does a quarter to a body** (`body_splash_mult`) and a Focus does nothing to one it
  was not sent at, so a body falls to whoever aims at it and not to a party that never noticed it.
- **Summoned bodies** are worth nothing and fall when the trial closes or the boss dies.

## The trials

| Boss | Asks for | Mode | Shell | If missed |
|---|---|---|---|---|
| **briarlord** | `Marked`: the named hero Defends | Channel | yes | 30% to that hero, 10% if guarding |
| **gloamhound** | `Body`: kill two shades | Acts | yes | 18% to all |
| **gloamhound**, second stage | `Among`: strike the one with red eyes, once a hero | Acts | yes | 18% to all, and 6% for each wrong blow |
| **gloamhound**, third stage | `Prey`: whoever it comes for guards, and the others strike while it hangs | Acts | yes | 24% to each it catches with no guard, as it catches them |
| **rustfang** | `Plates`: every hero's plate up at once | Acts | yes | 18% to all |
| **rustfang**, second stage | `Reach`: strike while its arm is out for a plate, and at no other time | Acts | no | a plate for it each time, and 10% to whoever struck too soon |
| **rustfang**, third stage | `Patched`: as `Plates`, for as many as it is wearing | Acts | yes | 18% to all |
| **choirmother** | `Wake`: a friend's blow on the hero she took | Acts | yes | She heals 8% |
| **choirmother**, second stage | `Duet`: the same, before the hero has sung for her too often | Acts | yes | She heals 8%, and keeps the voices |
| **choirmother**, third stage | `Verse`: nobody singing as the breath ends | Acts | no | 6% to all, and 8% for each voice |
| **pyrewarden** | `RefrainStrikes`: do not strike it, and guard once | Acts | yes | 12% to all per strike, and per hero who never guarded, to 35% |
| **pyrewarden**, second stage | `Passed`: whoever the fire is on guards, and the others strike | Acts | no | 14% to each hero it burns, as it burns them |
| **pyrewarden**, third stage | `Both`: the hero who burns as he does strikes three times, and nobody else at all | Acts | yes | 18% to all, and 8% to each other hero who strikes |
| **sepulcher** | `Body`: break the headstone | Acts | yes | 8% to the held hero each boss turn, then 18% |
| **sepulcher**, second stage | `Haunted`: break the two headstones and leave their ghosts alone | Acts | yes | The ghosts stay |
| **sepulcher**, third stage | `Burrows`: strike the grave it is stirring under, three times | Acts | nothing reaches it | 26% to the hero it comes up under, 12% if guarding |
| **hollowbishop** | `Silence`: no blow, no skill, nothing thrown | Acts | | 12% per sound to whoever made it, to 35% |
| **hollowbishop**, second stage | `Kneels`: strike each Penitent to its feet, or leave them praying | Acts | | Nothing; they pray on |
| **hollowbishop**, third stage | `Collects`: strike each one before he drinks it, and guard if he asks for you | Acts | yes | Each one drunk makes his next spell bigger; 30% to a hero he drinks from |
| **ironmaw** | `Brace`: strike while the held hero guards | Acts | yes | 8% to the held hero each boss turn, then 10% |
| **ironmaw**, second stage | `Poles`: two heroes are drawn together; one guards and the other has just struck | Acts | no | 22% to both, and it takes something more |
| **ironmaw**, third stage | `Spikes`: guard as the needle meant for you comes | Acts | no | 18% for each one not caught |
| **weepingcolossus** | `Timing`: guard while it is shut, strike when the light shows | Acts | while shut | 18% to all |
| **weepingcolossus**, second stage | `Chained`: each of the two tied heroes strikes while the other guards | Acts | yes | 28% to both |
| **weepingcolossus**, third stage | `Wings`: the hero inside strikes twice, then all strike out of a guard | Acts | yes | It mends |
| **miredrowned** | `Guards`: one Defend a hero | Acts | | 18% to all |
| **miredrowned**, second stage | `Holds`: a held hero guards; whoever is free kills what holds the others | Acts | no | 35% to each hero still held with no guard up |
| **miredrowned**, third stage | `Sinks`: guard until you reach the bottom, then strike | Acts | no | 30% to all |
| **ashenleviathan** | `Bare`: strike the one bare ring of three | Acts | yes | 11% to all |
| **ashenleviathan**, second stage | `Under`: whoever it stops under guards | Acts | yes | 24% to that hero, 8% if guarding |
| **ashenleviathan**, third stage | `Inhale`: strike while its fire is at a broken ring, or all guard when it reaches the mouth | Acts | yes | 11% to each, 6% if guarding |
| **termina** | `Signals`: whoever is lit guards, one after another | Acts | yes | 18% to all |
| **termina**, second stage | `Body`: bring down the Cogwright, who mends her | Acts | yes | She heals 8%, and keeps what he put back |
| **termina**, third stage | `ColdStart`: strike the part the current is in, and no other | Acts | yes | She heals 6% for each part still on her |
| **termina**, third stage | `Express`: as `Signals`, twice round | Acts | yes | 18% to all |
| **nestiph** | `Pods`: have all three cut at once | Acts | yes | 18% to all |
| **nestiph**, Injured | `Wake`: a friend's blow on the hero the spores took | Acts | yes | She heals 8% |
| **slake** | `Feed`: one blow a hero and no more, with a guard, then leave him be | Channel | yes | Too few: 18% to all. Too many: he heals |
| **slake**, Injured | `Marked`: the named hero Defends | Acts | yes | 30% to that hero, 10% if guarding |
| **allfather** | `Homeward`: cut down the three that crawl home before they get there | Acts | | Each one home heals him 2% and teaches him |
| **allfather**, Injured | `Homecoming`: the same for six at once | Channel | | as above |
| **ometus** | `Echo`: no hero does the same thing twice running | Acts | | 12% to all for each time one did, to 35% |
| **ometus**, stages 2 to 4 | `Signals`, `Pods` and `Feed`, in four fifths of the time | mixed | yes | as theirs |

Costs are the first miss of a fight.

**The fire** wants no strikes, and one guard from every hero who takes a turn while it burns, whatever
else they do with their other turns. A hero who had no turn owes none. Holding back used to be
enough, and a party of healers did that without reading anything.

**The colossus** folds shut for seven seconds and then cracks open for seven. A blow while it is
shut is halved and makes it ask for two more; blows while it is open crack it, if the
hero strikes straight out of a guard, and it takes half as many as there are heroes. Cracked, it lies helpless for what is left of the window, so the
party that waited and then all struck at once gets the longest opening.

**Rustfang's plates** open only to a blow from a hero who guarded on the turn before; any other blow
bounces and costs the striker 4%. A lifted plate drops again after 14 seconds, and it is answered
when as many are up as there are heroes able to act, one from each. A lone hero must have two up.
Plates that any blow could lift, only all at once, were tried first: gauges fall into step, and
auto-battle passed that with most parties even when a plate stayed up for half a second.

**The Choirmother's song** takes one hero, whose turns are lost to it and whose orders she refuses
(but for Flee). Another hero's blow on them wakes them for 4% of their HP, whatever the striker's
strength, and can neither fell nor fade them. Healing them does nothing. A lone hero, or one with
nobody left able to strike, breaks the song by guarding.

**Ironmaw's jaws** give only while the hero in them stands in a guard. What the others do then counts,
to 3% of its HP or two blows from each of them, whichever comes first, so a party of healers can still force them. The guard
lasts until that hero acts again, and may be renewed. Held with nobody to help, a hero forces them
alone by guarding three times.

**The leviathan's rings** rise as three bodies, of which one shows bare hide. A blow on that one counts
and the bare spot moves to another; a blow on a shut one burns the striker for 8%. It wants one
blow a hero and never fewer than two. All-enemy blows do neither. None can be killed, and the
leviathan itself is shelled.

**Its breath** climbs its body a ring at a time, and waits at each ring a party has broken. Three blows
struck while it waits empty it; one struck at any other time drives it on and makes it take one more.
If it gets to the mouth, every hero able to act must be standing in a guard before it comes out.
Missed, a hero in one still pays only 6%.

**Termina's signals** light one hero at a time, and only that hero's guard passes the light on. A
guard from anybody else sets the line back to the first lamp.

**Nestiph's pods** come up again eleven seconds after they are cut, so three cut one at a time are
never all down. A party smaller than three gets longer. Her Vatmother, her seed and her death
(`DG-221`) are in [dungeons.md](../behaviors/dungeons.md).

**Slake** wants exactly one blow a hero, and never fewer than two. Then he has to be left alone for
seven seconds, and everyone who takes a turn while the table is laid must have guarded in one of
them. That last rule is what auto-battle cannot do by luck. His dishes, his copying and his bill
(`DG-222`) are in [dungeons.md](../behaviors/dungeons.md), and so are all of Ometus's (`DG-223`).

**The All-Father's slimes** (DG-87) roll off him, hit as they go, and crawl back. The first is home after
`homeward_first_ticks` and the rest one by one. One that gets there heals him and **teaches** him: whatever
kind of blow last struck it, he takes `taught_mult` of from then on, down to `taught_floor`. So half-killing
one is worse than leaving it, and a party that mixes its blows loses less.

**He takes another shape** (`[forms]`, `abilities::Form`) each time a wave is over, never one twice until he
has worn all three, and drops whatever he was winding up:

| Shape | Fights | Weak to | Shrugs off |
|---|---|---|---|
| Giant | slowly, one hero at a time and very hard | Blunt | Pierce |
| Beast | quickly, after whoever is weakest | Pierce | Slash |
| Many-headed | everybody at once | Slash | Blunt |

**Ometus's moment** reads each hero against their own last turn: a second attack running, a second
guard, a second use of the same skill all count against them. After a hero's first turn, one of any two must
be a guard.

**The briarlord is shelled while he points**, because otherwise the named hero could stall on
their Defend while everyone else hit an idle boss.

A **shell** halves what the boss takes. The words each boss says are in the registry, the same
ones the client performs. No two bosses share a watch, a mode and an opening.

Any party can answer all of them with Attack and Defend alone (for a Psyker, a Focus and Defend), but
for one: four Resonants cannot break the headstone. `RefrainStrikes` also leaves healing and items,
and `Silence` leaves items that are not thrown.

**Windows** (100 ms ticks): 240 for the plates, 180 to brace, find the bare scale, kill, guard together or
answer a mark, 120 to wake a friend or to refrain, 90 and 90 for the breath, 70 shut and 70 open for the colossus. A turn may take a person 15 seconds and one person commands up to four
heroes. A marked window holds two turns for the slowest class at its base speed, one if webbed.

## On the wire

No new messages. Tokens ride `statuses`:

| Token | On | Meaning |
|---|---|---|
| `trial:<watch>` | boss | One is open: `plates`, `wake`, `brace`, `bare`, `under`, `inhale`, `marked`, `body`, `guards`, `no_strikes`, `silence`, `wait` |
| `trial_left:<0-100>` | boss | How much is left to do, exact where it is counted and in tens where not. `plates` can go back up. Absent for `no_strikes` and `silence`, and for `wait` until it cracks |
| `trial_count:<n>` | boss | Plates, blows or guards still wanted. For `wait`, only once it cracks |
| `trial_offences:<n>` | boss | Strikes or sounds it forbade, or blows struck too soon |
| `trial_secs:<n>` | boss | Seconds left |
| `trial_clock:<left>/<of>` | boss | Seconds the words have left to run, of how many. The window, for `wait` the time until it cracks, and for `inhale` only once it is at the mouth |
| `trial_grudge:<n>` | boss | Misses not yet answered for |
| `trial_rage:<n>` | boss | Steps past `rage_after_ticks` |
| `trial_mark` | hero | The hero it names, took or holds |
| `trial_lies_open` | boss | Its move was answered and it lies open |
| `trial_guard` | hero | Stands in a guard that `plates`, `brace` or `inhale` reads |
| `trial_bare` | body | The ring with its hide showing |
| `trial_hold` | boss | For `inhale`, its fire is at a broken ring |
| `trial_ring:<n>` | boss | `inhale`: how far its fire has climbed, 10 at the mouth |
| `trial_cracks:<n>` | boss | Rings of it broken, for the rest of the fight |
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
  | The Briar Lord, met again | The same thorns: green, then iron, then bone. The finger swings from hero to hero, and a beckoning hand draws light off the hero it wants | |
  | Gloamhound | The lights go out; each shade put down gives some back. In smoke, eyes open between the letters and one pair is red. At the last, all goes dark but one hero lit from behind | |
  | Rustfang | Browned, and cut into plates knocked out of true. In pieces, the plates lie on the floor and an arm comes down for them | The plates jump |
  | Choirmother | A warm dream, seen double. With a hero singing for her, a stave runs from her to them; at the last it all goes pale, and a light stands on each Chorister still singing | |
  | Pyrewarden | Heat haze and embers, more for every blow he is fed. Then the fire is on a hero and flies to the next; at the last a line of blue runs to him and one of orange to the hero who burns as he does | |
  | Sepulcher | Moonlight and rising mist. Lit green, the words lie down flat and sit up again; dug up, they stand in earth with something going about under them | |
  | Hollow Bishop | Everything goes grey; answered, the colour comes back out from him. Later the words go down on their knees by candlelight, and are drawn down into his bowl | |
  | Ironmaw | Teeth close in from above and below. Later the words are needles, half drawn to each of two heroes, and then a mane of hot ones that it throws | They snap shut |
  | Weeping Colossus | The edges of the picture fold in. In the rain the words are strung on a chain between two heroes; split with light, stone wings close round one | |
  | Miredrowned | Water climbs the screen. Later arms come up out of a pool under the words and pull them down, a length for each hero held. Last, the whole picture is under water, the words adrift in it, and both go dark as the breath runs out | It goes under |
  | Ashenleviathan | Scales cover the picture, and fall with each blow | |
  | Ashenleviathan's breath | The picture is dragged to its mouth, out of focus, and only the worm stays sharp; held, all of it is sharp and hot. Under the floor, cracks open at one hero's feet and then another's | A blast of heat |
  | Termina's signals | Night, and a head lamp getting nearer | It comes through |
  | Termina's cold start | Cold and dark, with one part of her lit at a time and current running to it | All of her lights up |
  | Termina's Cogwright | Brass wheels bite in from two corners, slower as she is hurt | They spin up |
  | Nestiph's pods | Green, and breathing | It bursts |
  | Nestiph's spores | Out of focus, with spores falling | |
  | Nestiph's Vatmother | Yellow-green and sour | A green flash |
  | Nestiph's seed | Grey, with light only on the hero who has it | It flowers over everybody |
  | Nestiph, down | Almost no color, and more of it as each body is about to open | All the color comes back with her |
  | Slake's table | Drapes down both sides, drawn in as he waits | |
  | Slake's dishes | Warm, and colder as they are left | A red flash as he eats |
  | Slake's chair | Dark but for the one it is for | |
  | Slake, copied | Cold and silver, gold while it counts | A red flash |
  | Slake's bill | Dark but for whoever is next | A red flash |
  | Ometus, already done | Sand, and darker as it runs out | A flash of sand |
  | Ometus's still point | Bright gold while the hours are lit, then blue and dark | A blue flash |
  | The All-Father's slimes | Dim and green while they are out; violet and closing in when he calls them all | They close over it |
  | Ometus's moment | Nearly grey, and doubled by a moment ago | |

  - It changes the scene and never the state of the fight. It is drawn after the solid things and
    before the see-through ones, so the words, target gems, orders and HP digits stay sharp. Rings are
    solid, so their shaders write an alpha of 2, which the pass leaves alone.
  - Tests hold every move to a look, no look to more than three flashes a second, and the middle
    of the picture to a least light and a most blur.
  - The camera wears it only while a move runs, so a fight without one pays nothing.
  - `MELD_FEEL="boss_scene=0.5"` draws half of it, and 0 none.
- **What has been done, and can be undone, shows too.** A plate lifts off the line and hangs there until it
  drops back. Whoever stands in a guard the move reads has steel light at their feet. The jaws are
  pushed apart only while the held hero is braced. The hero the song took sways, ringed by notes.
  When the breath is held the pull stops dead, the sound with it, and the line stands swollen and
  hot.
- **A blow can be aimed at the taken hero** by any order aimed at an enemy: with the keys, by its gem or by
  clicking them. They come after the enemies, so the cursor starts where it always did.
- **Ometus wears the others' looks** for the moves he takes from them.
- **Bodies** are a headstone that rises and breaks, shades in the hound's own outline, and three scale
  plates, the bare one open on glowing hide.
- **A grudge** burns in the ring at the boss's feet, hotter with each miss and cooler with each answer.
- **Auto-battle carries on through a trial** (`DG-49`). It knows nothing of what is asked and keeps
  swinging, so it pays for nearly every one of them. Switching it off for the player left every hero idle while the boss wound up, and read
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
- `MELD_WORDS` performs a line in the battle mockup, and `MELD_BATTLE=coop2` adds a joined party. `MELD_ARENA=<theme>` holds that
  mockup in a delve of that theme.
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

*The tables here were played before a hero struck down faded instead of falling (DG-46), which
makes every fight somewhat more forgiving.*

***Seven bosses' moves changed in DG-56**: Rustfang, Choirmother, pyrewarden, the Hollow Bishop, ironmaw,
the colossus and the leviathan. Read nothing about them from [Before DG-56](#before-dg-56) or
[Played](#played). The same change fixed a hero whose gauge was drained while it waited for its order
and who then never acted again, so any boss that drains gauges was easier or harder for it. The *misses*
player is gone: `ignores` answers nothing now.*

### Auto-battle

`cargo test -p meld-run --test boss_trials -- --ignored --nocapture --exact table_of_verdicts` plays the
client's own auto-battle, order for order, at each boss's levels, with 24 parties: the four above, four
of each class and each class alone, 20 fights apiece. How many of the moves it was shown it
answered, and how many a party that does what is asked did (the two see different numbers of moves
because their fights run differently):

| Boss | Auto-battle | Answers |
|---|---|---|
| briarlord | 0 of 1,379 | 1,734 of 1,734 |
| gloamhound | 0 of 372 | 1,337 of 1,410 |
| rustfang | 0 of 1,891 | 5,015 of 5,020 |
| choirmother | 0 of 15,295 | 10,316 of 10,316 |
| pyrewarden | 0 of 3,354 | 5,427 of 5,427 |
| sepulcher | 0 of 1,593 | 3,515 of 4,182 |
| hollowbishop | 0 of 3,416 | 6,004 of 6,004 |
| ironmaw | 0 of 654 | 2,332 of 2,463 |
| weepingcolossus | 0 of 2,137 | 3,162 of 3,162 |
| miredrowned | 0 of 471 | 3,006 of 3,006 |
| ashenleviathan | 0 of 2,477 | 3,599 of 3,675 |
| ashenleviathan's breath | 0 of 600 | 166 of 168 |

`auto_battle_does_not_answer_a_boss_s_move` allows none, for any party. The misses among
*Answers* are nearly all four Resonants, who cannot break a headstone or force the jaws in time.

### Before DG-56

`cargo test -p meld-run --test boss_trials -- --ignored --nocapture` prints the table. Real
engine, ungeared, two Clarity Draughts a hero and no healing potions, boss sizes read from the
delve files. One person gives every order, one each two seconds (`PACE=0` for instant orders).

Mixed is Explorer, Hunter, Psyker, Resonant. Four damage is Hunter, Shifter, Rift Knight, Hunter.
No healer is Phoenix Guard, Hunter, Shifter, Smithwright. Two Psykers adds a Phoenix Guard and a
Resonant.

**Plays.** *Answers* does what is asked. *Learns* ignores the first two trials and answers the
rest. *Ignores* plays its kit at the boss as if nothing had been said. *Misses* also guarded
through trials that wanted striking, since a party that just attacked answered those by accident.

Percent of 240 fights won by the four parties at the boss's own level. "Never" is *ignores*, or
*misses* where plain attacking is the answer:

| Boss, level | No trial | Answers | Learns | Never |
|---|---|---|---|---|
| gloamhound 20 | 100 | 100 | 98 | 90 |
| gloamhound 40 | 68 | 71 | 58 | 43 |
| rustfang 20 | 100 | 100 | 100 | 10 (misses) |
| rustfang 40 | 83 | 95 | 95 | 3 (misses) |
| choirmother 40 | 15 | 91 | 91 | 11 (misses) |
| choirmother 60 | 27 | 95 | 96 | 16 (misses) |
| pyrewarden 40 | 62 | 92 | 82 | 0 |
| pyrewarden 60 | 77 | 96 | 82 | 0 |
| sepulcher 60 | 79 | 94 | 83 | 68 |
| sepulcher 80 | 28 | 70 | 46 | 37 |
| hollowbishop 60 | 89 | 100 | 99 | 23 |
| hollowbishop 80 | 42 | 89 | 77 | 0 |
| ironmaw 80 | 28 | 52 | 52 | 10 (misses) |
| weepingcolossus 80 | 0 | 74 | 71 | 6 |
| miredrowned 80 | 40 | 51 | 42 | 42 |
| ashenleviathan 100 | 50 | 50 | 50 | 2 (misses) |

| All bosses | No trial | Answers | Learns | Ignores | Misses |
|---|---|---|---|---|---|
| At level | 55 | 82 | 76 | 49 | 13 |
| Nine levels under | 34 | 69 | 57 | 33 | 6 |

**Fights unfinished after ten minutes**, of 3,840 at level: 204 with no trial, none with one,
whatever the play. Nine levels under: 229 and none. Two things sustained them: a last hero who
heals more than one boss can hurt, dealing nothing, and Choirmother's own heal, worth more than a
party that leans on a Psyker can deal. Moving the rage from six minutes to seven and a half moved
no total by more than two points, so only a fight that was going nowhere is settled by it.

Wins of 60 by party, as **no trial / answers / learns / ignores / misses**:

| Boss, level | Party level | Mixed | Four damage | No healer | Two Psykers |
|---|---|---|---|---|---|
| ashenleviathan 100 | 91 | 60/60/60/36/0 | 0/0/0/0/0 | 0/0/0/0/0 | 60/60/60/60/0 |
| ashenleviathan 100 | 100 | 60/60/60/54/7 | 0/0/0/0/0 | 0/0/0/0/0 | 60/60/60/60/0 |
| choirmother 40 | 31 | 0/41/42/36/0 | 7/56/56/56/0 | 0/55/55/55/0 | 0/14/14/16/2 |
| choirmother 40 | 40 | 0/48/48/48/0 | 38/55/55/55/0 | 0/60/60/60/0 | 0/56/56/57/28 |
| choirmother 60 | 51 | 0/49/47/50/0 | 12/46/46/46/0 | 0/55/55/55/0 | 18/58/58/58/44 |
| choirmother 60 | 60 | 8/56/58/53/0 | 25/56/56/56/0 | 6/58/58/58/0 | 28/60/60/60/40 |
| gloamhound 20 | 11 | 59/57/57/4/1 | 57/59/49/47/19 | 59/58/44/24/17 | 60/57/59/57/46 |
| gloamhound 20 | 20 | 60/60/59/41/1 | 60/60/60/60/46 | 60/60/58/58/21 | 60/60/60/57/57 |
| gloamhound 40 | 31 | 8/4/0/0/0 | 47/56/22/22/0 | 26/26/3/0/0 | 18/23/16/16/12 |
| gloamhound 40 | 40 | 48/45/35/0/0 | 60/59/60/60/7 | 7/19/0/0/0 | 50/49/45/44/43 |
| hollowbishop 60 | 51 | 1/56/60/0/0 | 52/56/60/24/24 | 7/60/60/1/1 | 60/60/60/2/2 |
| hollowbishop 60 | 60 | 42/60/60/0/0 | 60/60/59/49/49 | 52/60/60/6/6 | 60/60/60/1/1 |
| hollowbishop 80 | 71 | 0/17/10/0/0 | 17/49/47/0/0 | 0/56/13/0/0 | 59/60/60/0/0 |
| hollowbishop 80 | 80 | 3/37/23/0/0 | 47/57/58/0/0 | 0/60/46/0/0 | 52/60/60/0/0 |
| ironmaw 80 | 71 | 1/1/1/0/0 | 28/45/45/45/0 | 0/0/0/0/0 | 0/39/39/39/8 |
| ironmaw 80 | 80 | 8/16/16/18/0 | 38/49/49/49/6 | 0/0/0/0/0 | 22/60/60/60/20 |
| miredrowned 80 | 71 | 0/0/0/0/0 | 37/50/32/32/32 | 0/0/0/0/0 | 10/54/24/24/24 |
| miredrowned 80 | 80 | 1/4/0/0/0 | 44/55/47/47/47 | 0/4/0/0/0 | 53/60/56/56/56 |
| pyrewarden 40 | 31 | 9/60/60/0/0 | 1/53/17/0/0 | 0/46/10/0/0 | 39/60/59/0/0 |
| pyrewarden 40 | 40 | 58/60/60/0/0 | 32/59/51/0/0 | 0/42/26/0/0 | 60/60/60/0/0 |
| pyrewarden 60 | 51 | 0/59/60/0/0 | 41/48/35/0/0 | 2/43/13/0/0 | 0/58/42/0/0 |
| pyrewarden 60 | 60 | 60/60/60/0/0 | 55/56/46/1/1 | 10/55/31/0/0 | 60/60/60/0/0 |
| rustfang 20 | 11 | 60/60/59/53/0 | 34/60/60/60/0 | 6/53/53/53/0 | 60/60/60/60/1 |
| rustfang 20 | 20 | 60/60/60/60/0 | 60/60/60/60/0 | 60/60/60/60/0 | 60/60/60/60/24 |
| rustfang 40 | 31 | 60/55/43/9/0 | 14/41/41/41/0 | 0/0/0/0/0 | 60/60/60/60/0 |
| rustfang 40 | 40 | 60/60/60/50/0 | 60/60/60/60/0 | 20/50/50/50/0 | 60/60/60/60/8 |
| sepulcher 60 | 51 | 26/36/8/0/0 | 15/33/24/23/0 | 21/37/10/4/0 | 58/59/46/28/1 |
| sepulcher 60 | 60 | 60/60/53/45/0 | 30/52/46/45/2 | 40/55/41/15/0 | 60/60/60/60/5 |
| sepulcher 80 | 71 | 0/16/10/7/0 | 3/18/9/6/0 | 0/7/0/0/0 | 55/60/60/60/5 |
| sepulcher 80 | 80 | 0/38/23/5/0 | 10/29/19/23/0 | 4/43/10/1/0 | 54/60/60/60/17 |
| weepingcolossus 80 | 71 | 0/22/9/3/0 | 0/41/29/0/0 | 0/29/30/0/0 | 0/60/57/6/0 |
| weepingcolossus 80 | 80 | 0/20/32/4/4 | 0/51/35/0/0 | 0/47/45/0/0 | 0/60/60/12/4 |

In company and in gear (every hero in six rolled epics of the boss's depth). "Players" each
command a mixed party at their own pace, and the boss has grown for them:

| Boss, level | Party | No trial | Answers | Learns | Ignores | Misses |
|---|---|---|---|---|---|---|
| rustfang 40 | 1 players | 60 | 60 | 50 | 0 |
| rustfang 40 | 2 players | 60 | 60 | 59 | 57 | 3 |
| rustfang 40 | 4 players | 60 | 60 | 60 | 60 | 0 |
| rustfang 40 | mixed, geared | 60 | 60 | 60 | 60 | 1 |
| rustfang 40 | damage, geared | 60 | 60 | 60 | 60 | 0 |
| rustfang 40 | no healer, geared | 60 | 60 | 60 | 60 | 0 |
| rustfang 40 | two Psykers, geared | 60 | 60 | 60 | 60 | 3 |
| weepingcolossus 80 | 1 players | 0 (30 unfinished) | 20 | 32 | 4 | 4 |
| weepingcolossus 80 | 2 players | 3 (34 unfinished) | 42 | 56 | 0 | 4 |
| weepingcolossus 80 | 4 players | 15 (25 unfinished) | 59 | 59 | 0 | 0 |
| weepingcolossus 80 | mixed, geared | 0 (24 unfinished) | 32 | 44 | 5 | 0 |
| weepingcolossus 80 | damage, geared | 4 | 47 | 43 | 0 | 0 |
| weepingcolossus 80 | no healer, geared | 0 | 58 | 47 | 0 | 0 |
| weepingcolossus 80 | two Psykers, geared | 56 | 60 | 60 | 30 | 7 |
| miredrowned 80 | 1 players | 1 (36 unfinished) | 4 | 0 | 0 | 0 |
| miredrowned 80 | 2 players | 8 (26 unfinished) | 23 | 4 | 1 | 1 |
| miredrowned 80 | 4 players | 28 (24 unfinished) | 31 | 38 | 37 | 37 |
| miredrowned 80 | mixed, geared | 19 (24 unfinished) | 30 | 11 | 11 | 11 |
| miredrowned 80 | damage, geared | 51 | 57 | 53 | 53 | 53 |
| miredrowned 80 | no healer, geared | 38 | 48 | 46 | 46 | 46 |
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

- **Leaving a move unanswered costs wins at every boss.** It costs least at gloamhound 20 and
  miredrowned, where a party of pure damage kills the boss before the misses add up.
- **Late learners nearly catch up** (76% against 82%), except against sepulcher 80, miredrowned and
  gloamhound 40, where two misses are most of what a party can afford.
- **Answering made most bosses easier than no trial at all**, because a channelling boss did not
  attack. Since DG-116 it does, so every number in this section was measured against a gentler fight.
- **Each boss has its own size** (`boss_hp_percent` in the delve file, AD-8). All were 18% of a
  gatekeeper. Gloamhound, ironmaw and miredrowned were the walls and shrank; the rest, but for
  Choirmother, grew until an unanswered move had time to cost something. At 26% sepulcher at 80
  beat three parties in five that answered it, so it stands at 21%.
- **Stalling on the briarlord's mark no longer pays.** Below level 4 a lone Explorer must answer
  him nearly every time, and at level 2 every time.
- A boss is still close to certain or close to hopeless depending on the party, above all at level
  80. Trials cannot fix that; the kits can.
- Two seconds an order is a guess, and played fights should replace it.

**Inside a run.** The run simulator (`meld-server`'s `game/delve_sim.rs`) meets each boss at the depth
it can be drawn to, with the ungeared party a run brings there: about four levels under the boss, one
order a second, the healing potions a run carries. 120 fights a cell, over three balanced parties
(Explorer, Hunter, Resonant and a Phoenix Guard or a Shifter; Phoenix Guard, Hunter, Resonant,
Psyker), begun at full HP. *Learns* here ignores the first time it meets each move. Percent won,
then percent of the party's HP the fight cost:

| Boss | Answers | Learns | Ignores |
|---|---|---|---|
| gloamhound, depth 2 | 100 / 16 | 100 / 21 | 82 / 36 |
| rustfang, depth 2 | 100 / 6 | 100 / 24 | 45 / 70 |
| gloamhound, depth 4 | 92 / 25 | 84 / 34 | 52 / 63 |
| rustfang, depth 4 | 100 / 11 | 100 / 14 | 50 / 61 |
| choirmother, depth 4 | 100 / 6 | 100 / 7 | 4 / 91 |
| pyrewarden, depth 4 | 100 / 5 | 100 / 6 | 4 / 94 |
| choirmother, depth 6 | 99 / 8 | 100 / 5 | 30 / 72 |
| pyrewarden, depth 6 | 100 / 2 | 100 / 3 | 1 / 92 |
| sepulcher, depth 6 | 100 / 9 | 100 / 14 | 44 / 67 |
| hollowbishop, depth 6 | 100 / 25 | 100 / 23 | 36 / 74 |
| sepulcher, depth 8 | 100 / 10 | 98 / 16 | 42 / 66 |
| hollowbishop, depth 8 | 100 / 21 | 100 / 24 | 30 / 78 |
| ironmaw, depth 8 | 100 / 32 | 100 / 46 | 85 / 57 |
| weepingcolossus, depth 8 | 100 / 15 | 100 / 14 | 55 / 60 |
| miredrowned, depth 8 | 97 / 40 | 93 / 51 | 60 / 63 |
| ashenleviathan, depth 10 | 100 / 3 | 100 / 2 | 0 / 78 |

Gloamhound, sepulcher and miredrowned are from AD-8, the rest from DG-56, at the same sizes. Begun at 90% HP, in AD-8, no win rate moved by more than nine points.

## Played

Through the real server with the `meld-mcp` harness (`trials: "answer"` or `"ignore"`), world seed 424242,
ungeared, orders given at once, before AD-8 sized each boss (all stood at 18%, the briarlord at 25%).
Mixed party unless said. "Ignored" plays the harness's usual kit.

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

- **"Ignored" was often an answer**, which is what DG-56 set out to end. Rustfang, Choirmother and the
  leviathan wanted blows or damage, and a party that simply fights gives them.
- **Gloamhound, sepulcher at 60 and miredrowned were easy to ignore** at that size. Miredrowned at 80
  died before the first flood came down, and before the second when the party used no skills.
- **Two players** (rustfang 20, the second joining mid-trial): the joiner heard the line and saw the
  tokens with 15 seconds left. With both guarding throughout, the misses cost 18%, 27% and 36%.

**How long a person has.** From the line to the end of the window: 24 seconds for the plates, 18 to brace, find
the bare scale, kill, guard or answer a mark, 12 to wake a friend or refrain, 9 and 9 for the breath, 7 shut
and 7 open for the colossus. A hero who has just acted waits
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

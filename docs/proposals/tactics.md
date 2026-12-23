# Tactics: making auto-battle better and controllable

A design, nothing built yet (spike, 2026-12-22). Claims about today's auto come from reading the code. Those about timing are marked **(reasoned)** and need a test before anyone relies on them.

The delve simulator comes with DG-11. `battle.rs` and `main.rs` below are in `client/crates/meld-client/src/`. `lib.rs` is `server/crates/meld-battle/src/lib.rs`.

## The short version

- Auto plays badly for reasons that have nothing to do with a missing screen. It decides each order one turn too early, four of the ten classes only ever swing, and nobody drinks, raises, cures or guards. Fix those first.
- Then add two layers: a **party stance** changed with one key in a fight, and an optional **rule list per hero** ("when this, do that, to them"), first match wins. Good defaults mean nobody has to open the screen.
- Decide orders on the client, with the rules engine as plain code in `meld-proto`, so the game, the simulator and the test bots all run the same thing. The server stays in charge and learns nothing new except how to store the rules.
- Tactics never see a boss's special move. Finding out what a boss wants stays the player's job.
- Auto waits a short beat between orders, so an attentive player stays ahead.

## What auto does badly today

Auto is one on/off flag (`AutoBattle(bool)`, main.rs:2850). When on, the client picks an order for each hero (`autoplay_kind`, battle.rs:1688) and a target (`default_target`, battle.rs:1665), and sends it as an ordinary order. The server does not know auto exists.

### For every class

| Problem | Where |
|---|---|
| **Orders are chosen a whole gauge early.** Auto refills a hero's order as soon as the last one is sent, because it only checks "alive and nothing queued", not "it is this hero's turn". The effects of the last action have not come back yet, so every choice is about the turn before. **(reasoned)** | battle.rs:2126-2149; statuses arrive with the gauge update, netglue.rs ~728 |
| Never drinks, raises the fallen, cures, guards or flees. | battle.rs:1688 |
| Never uses a party skill, an all-enemy skill or a once-a-fight call, at any level. | the per-class functions below |
| Hits the first living enemy in the list, not the most hurt or the marked one. | battle.rs:1665 |
| Two healers both pick the same wounded ally. | battle.rs:1665 |
| **A frightened hero gets stuck.** The engine refuses any order aimed at an enemy while a hero has dread, then hands the turn back. Auto sends the same attack again, and again, until the 15-second auto-guard. **(reasoned)** | lib.rs:2135-2162; `TurnReady`, netglue.rs:543 |
| All or nothing. While auto is on, the keyboard branch returns early, so no hero can be ordered by key. | battle.rs:2149 |
| Switching off does not clear orders already queued, so up to one more auto order per hero still goes out. | battle.rs:2814, 3933 |
| Not remembered between sessions. | main.rs:404 |

### Per class

| Class | What it does | What it wastes | Where |
|---|---|---|---|
| Explorer | Marks an unmarked target, else swings | Marks twice in a row (decided early). Never heals, distracts, shields, hastes, or calls Now | main.rs:2127 |
| Hunter | Below 40% health Second Wind; from level 20 only Frenzy and Attack | Never uses Snare, Crushing Blow (35), Apex Predator (50), Iron Lung or Pin the Prey. Skill keys and costs are written by hand | main.rs:2089, 2106 |
| Psyker | Fills Focus slots in unlock order, then reinforces to two, then holds forever | With two slots it takes Gravity Well and one more and never swaps for a stronger one. Decided early, it casts a Focus it already holds, and that turn does nothing | main.rs:2169; lib.rs:3824 |
| Resonant | Transfuse if anyone is under 70%, else swings | Pays its own health for every heal. Never Regen Boon, Ward, Mend All, Revitalize or Sanctuary | main.rs:2066 |
| Shifter | Flicker if it has no evasion, else Backstab | Flickers twice (decided early). Still asks for Backstab after Assassinate replaces it at 50. Never Steal, Ransack or Grand Larceny | main.rs:2149 |
| Phoenix Guard | The newest single-target strike | From 10 to 49 that is Holy Censure every turn. Its gauge knock bounces while the target is guarded, and each one that lands arms a boss's rebuke (lib.rs:6284). From 50 it is Eradication, which is weak on a healthy target | main.rs:2158 |
| Smithwright, Keeper, Iron Hull, Rift Knight | **Attack, always** | The whole kit. Worst for the Keeper, whose damage comes from Mind and not from its swing | battle.rs:1688, the `_ =>` arm |

The existing test (`auto_battle_only_orders_what_the_server_would_accept`, main.rs:3380) proves auto's orders are legal. Nothing tests that they are any good.

## What to borrow, what to avoid

From my own knowledge of these games.

| Game | Borrow | Avoid |
|---|---|---|
| Final Fantasy XII gambits | One target, one condition, one action, read top to bottom. Each line can be switched off on its own | Buying conditions in shops: early gambits are dull because the useful words are missing |
| Dragon Age: Origins tactics | Presets by role that you can open and edit | Slots tied to level and skill points; long nested lists; rules that jump to other rules |
| Dragon Quest orders | A few plain party orders, changed mid-fight, and "follow orders" to take one hero yourself | An order you cannot see inside when it does something silly |
| Pillars of Eternity | Per-hero scripts that work untouched, and an off switch per hero | A full condition editor with many clauses per line |
| Unicorn Overlord | Two small conditions per skill, and a preview of what will happen | The game becoming the editor: fights you only watch |

The common lesson: the presets are what most people use, and the list is for the few who enjoy it. Both must be the same system underneath, so a preset can be opened and changed.

## Design

### 1. The model: a stance and a rule list

**Stance** is for the whole party, one press, four choices:

| Stance | Heals below | Potions | Once-a-fight calls | Resource |
|---|---|---|---|---|
| All out | 35% | to raise only | at once | spends as it comes |
| Steady (default) | 60% | below 35% | elites and bosses | spends as it comes |
| Careful | 75% | below 50% | elites and bosses | keeps a heal in hand; guards when hurt and nobody can heal |
| Save strength | 60% | never | never | cheapest useful order |

"Heal first" from the brief is folded into Careful: as a fifth stance it would differ by one number. All four rows are starting values to be measured, not decided.

**Rules** belong to one hero. Each line is WHEN, DO, TO. The first line that applies *and can be done right now* wins. Below the player's lines sit the class's own defaults, and below those a plain Attack, or a guard if attacking is refused. So a list can never leave a hero idle. At most six lines.

A stance fills in the defaults. A player's own lines are read first and a stance never edits them.

**The vocabulary**, checked against what the client is sent (`build_wire_statuses`, lib.rs:501, plus health, gauge and level on every combatant):

| WHEN | Read from |
|---|---|
| Always | - |
| An ally is below 75 / 50 / 25% | `hp`, `max_hp` |
| I am below 75 / 50 / 25% | `hp`, `max_hp` |
| An ally is down | `hp` of 0 |
| An ally has an affliction | `statuses::is_affliction` |
| Three or more enemies | living non-players |
| An elite or a boss is here | `enc:`, `boss:` |
| My resource is full | `adrenaline:` with `adrenaline_max:`; `focus_slots:` with `focus:` |

| DO | Read from |
|---|---|
| Attack | - |
| Best blow | the skill registry, by level and cost |
| One named skill | the registry; follows its own upgrades, so Backstab becomes Assassinate |
| Heal, Raise, Cure, Protect | the new skill tag (below), then the hero's own pouch if the stance allows |
| Use a potion | `held_potions`, battle.rs:2075 |
| Guard | - |

| TO | Read from |
|---|---|
| Most hurt enemy (default) | lowest share of health |
| Marked enemy | `marked` |
| Leader or boss | `pack:leader`, `boss:` |
| Most hurt ally, Myself | `hp`, `max_hp` |

One thing is missing from the code. The registry says who a skill lands on (`Target`) but not what it is *for*, which is why the simulator and `mcp` each keep a hand-written list of healing skills. "Heal" and "Protect" need a small purpose tag on `SkillDef` (shared/meld-proto/src/skills.rs:124).

**Left out on purpose**, because the client does not know it or should not tell:

- *Weak to fire.* Weaknesses are not sent in battle.
- *An enemy is about to act.* Enemy gauges are sent, but the display is earned by the Hunter. A rule would leak it.
- *Which enemy a Focus is on.* Not sent.
- *The enemy with the fewest health points.* Bodies a boss summons have the fewest, so this answers those special moves by accident. "Most hurt" uses the share of health instead.
- *Anything about a boss's special move.* See section 4.

**Defaults per class** (Steady), all built from the vocabulary above:

| Class | In order |
|---|---|
| Explorer | mark if unmarked; party shield or haste against an elite or boss; heal below 50%; swing |
| Hunter | self-heal below 40%; best blow it can pay for, all-enemy with three or more; swing |
| Psyker | strongest attack Focus, then a ward, then its aspects; replaces a weaker Focus; reinforces; holds |
| Resonant | raise; party heal if two are hurt; single heal; ward against an elite or boss; swing |
| Shifter | best blow; Evasion when it has none and is below 75%; swing |
| Phoenix Guard | Eradication below 50% health; knock only when the target is not guarded; Silvered Strike otherwise; party shield against a boss |
| Smithwright | party shield or attack boost against an elite or boss; heal below 50%; its own strike |
| Keeper | raise; heal; party regen in a long fight; its Mind-based strike, not a swing |
| Iron Hull | Evasion when it has none; best blow |
| Rift Knight | best blow; the dive when it is below 50% |

"Unmarked", "not guarded" and "has none" are built into the defaults, not offered as words on the screen: a rule that would repeat an effect already in place simply counts as "cannot be done now".

### 2. Client or server: the client

**Recommendation: decide on the client**, in a pure module `meld_proto::tactics` with no Bevy and no I/O.

| | Client | Server |
|---|---|---|
| Trust | Nothing new. Orders pass the checks a person's do (`handle_submit`, game.rs:10303) | Nothing gained: a script can already press buttons |
| Load | None | Per hero per turn on the one task that must not wait |
| Disconnect | Rules stop, today's behaviour applies | The party would keep playing with nobody there |
| Simulator and bots | Same module, called directly | Same |

The disconnect row decides it. The spec says a leaver's heroes only guard, or the party flees, and that "the client cannot influence it after the connection is gone" (docs/behaviors/disconnect-handling.md). Server-side tactics would make closing the game a way to play.

**Co-op.** Each player's client runs their own heroes. Healing rules may look at a friend's heroes, as today. Two clients can still heal the same ally in the same moment. One client can avoid doubling up among its own heroes; across clients it is rare and cheap, so it can wait.

### 3. Manual and auto together

- Auto becomes per hero. **[T]** still switches the whole party.
- **Take one turn:** with auto on, press the hero's number, or click them. That hero waits, the wheel opens, you give one order, and they go back to auto. Everyone else carries on.
- **Keep one hero:** press the same number again. They stay manual until you press it once more. This is how someone plays their favourite and lets the rest run.
- If you take a hero and give no order, the 15-second auto-guard applies as it does now.
- Taking a hero, or switching auto off, throws away their unsent auto order.
- A small mark in the hero's ring shows auto or manual. No words.
- A boss's special move changes none of this (DG-49).

### 4. Bosses' special moves

The client is told a great deal: `trial:<what it watches>`, a clock and a count. `trials::answer()` turns those into the right response. A rule built on it would solve every boss for everyone on day one, and the design of those moves is that "finding out what each one wants is the game" (docs/proposals/boss-trials.md).

**Recommendation: tactics do not know a special move is happening.** The engine's input has the `trial` tokens removed before any rule sees it, and a test holds that. There is no "when a boss winds up" word either: it would fire on ordinary wind-ups and boss moves alike, and the player would learn from it which is which.

Auto then passes moves that want blows and pays for ones that want a guard or restraint. That is the reason to take a hero over, or switch auto off, at the right moment.

A later option: once you have answered a boss's move yourself, a word for *that* move appears. It rewards discovery rather than replacing it. It is TX-10, and the owner has to want it.

### 5. Balance

Two things must hold: **auto never beats attentive play, and leaving the game running never pays.**

- **A beat.** Auto has no reaction time today, while the simulator models a person at one order a second for the whole party (`pace: 10` ticks, delve_sim.rs:85). A perfect policy with zero delay could beat a good player on speed alone. Auto should give one order at a time with a beat between them, starting at about 0.7 seconds. It is a client-side number, so it shapes normal play and does not stop a cheat.
- **Bosses** are where attention pays, because of section 4.
- **Idling** is DG-48's job. Better auto makes it matter more: a party that heals itself lasts longer unattended. TX-2 should not ship before DG-48.

**How to measure.** Add an `auto` player to the simulator that calls `meld_proto::tactics`, with each stance and the beat as settings. Run it beside the simulator's sensible player (`choose`, delve_sim.rs:1373), same seeds, same parties, ungeared and geared. Compare floors reached, deaths, health left after each boss, potions used and time taken. Assert only the order, never the values:

1. New default auto gets further than today's auto.
2. The attentive player gets at least as far as any stance.
3. Against bosses, a player who learns the moves keeps more health than any stance.
4. No stance is best at everything.

If the second fails, make the beat longer before making auto stupider. A hero doing something daft reads as a bug; a short pause does not.

### 6. The screen

**In the dungeon:** a "Tactics" row in the main menu. **In town:** a Tactics chip in the Drill Yard. One drawing function serves both. In a fight there is no screen: only the stance, on the corner chip beside auto, changed with **[G]** (free in battle today).

Three columns, using `glass::columns_fixed` so nothing jumps while the cursor moves:

```
 MENU            TACTICS                                    TO
 Inventory       All out  [Steady]  Careful  Save           
 Party           ---------------------------------          > most hurt ally
 Map             [1 Ada]  2 Bo   3 Cy   4 Dee               myself
 Quests                                                     
[Tactics]        1  ally below 50%    + heal     hurt ally  
 Guide           2  boss here         * Ward     hurt ally  
                 3  always            / best     hurt foe   
                 +                                          
                 ...............................
                 then: Resonant's own habits                
```

- **Few words.** No sentences and no help text. Skills and potions show their icon and name. The right column holds only the choices for the part under the cursor. For a named skill it also shows the ability line the menu already has.
- **It must not teach the answer.** No recommended badges and no hints about bosses.
- **Keys:** up and down for lines, left and right for the part, Enter to choose, `[` and `]` to move a line, Backspace to remove it, Space to switch it off, 1-4 for the hero, Esc back.
- **Mouse:** every line, part and choice is its own chip. Wheel scrolls. No dragging in the first version.
- A line the hero cannot use yet is dim but still selectable.
- "Reset" puts one hero back to their habits.

### 7. Saving

- **Per account**, by hero slot and class. Change slot 2 from Hunter to Keeper and back, and the Hunter's lines are still there.
- Stored as small JSON with word keys, one row per slot and class, plus the stance. The server checks size and shape and never runs it.
- **An unknown word is skipped, kept and shown dim**, never an error. A later version may rename a skill, and nobody should lose their list for it.
- **With saved parties:** saving a party also stores its stance and lines; loading puts them back. `party_loadouts` gained its gear column this way (meld-db/src/lib.rs:396). Renaming must not take a fresh snapshot, the trap that endpoint already avoids.
- **Sharing:** not in the first release. Word keys make a paste-in code easy later.

### 8. Unlocks

**Everything from the start**: all six lines, every word. Auto-battle used to need a Phoenix Guard in the party and that was removed because a comfort is not a power. The same holds here. Growth comes anyway, because skills unlock by level and each one is a new thing to put in a line.

## Tasks

TX-1 to TX-10 on the Golem board, workstream *Auto-battle and tactics*. First release: TX-1 to TX-6.

## Questions only the owner can decide

1. **May tactics ever answer a boss's special move?** I recommend no for the first release. Later, at most, a word for a move the player has already answered by hand (TX-10).
2. **Should auto pause briefly between orders?** I recommend yes, about 0.7 seconds, tuned by the simulator. It keeps attentive play ahead without making auto do silly things. The cost is that easy fights on auto run a little slower than today.
3. **Is the rule screen in the first release, or only better habits and the stances?** I recommend habits and stances first, then the screen. They fix most of what is wrong, add almost no words, and will show whether people want more control.

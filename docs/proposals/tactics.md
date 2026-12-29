# Tactics: making auto-battle better and controllable

A design (spike, 2026-12-22). TX-1 is built: orders are chosen on the hero's own turn, a frightened hero guards, and switching off takes back what auto had ordered. TX-2 is built: `meld_proto::tactics` holds one engine and each class's habits, and the client runs it. TX-3 and TX-5 are built: auto gives one order every 0.7 seconds (`tactics::BEAT_MS`), there are four stances, and the simulator plays with both (`Player::auto` in delve_sim.rs). TX-4 is built the way Dragon Quest does it (Don, 2026-12-29): every hero has a tactic of their own, one of the stances or "Follow orders", and they are saved with the account. The rule lists and their screen are not. Claims about today's auto come from reading the code. Those about timing are marked **(reasoned)** and need a test before anyone relies on them.

The delve simulator comes with DG-11. `battle.rs` and `main.rs` below are in `client/crates/meld-client/src/`. `lib.rs` is `server/crates/meld-battle/src/lib.rs`.

## The short version

- Auto played badly for reasons that had nothing to do with a missing screen. Those came first and are fixed.
- Then add two layers: a **stance** for each hero, changed in a fight or from the menu, and an optional **rule list per hero** ("when this, do that, to them"), first match wins. Good defaults mean nobody has to open the screen.
- Decide orders on the client, with the rules engine as plain code in `meld-proto`, so the game, the simulator and the test bots all run the same thing. The server stays in charge and learns nothing new except how to store the rules.
- Tactics never see a boss's special move. Finding out what a boss wants stays the player's job.
- Auto waits a short beat between orders, so an attentive player stays ahead.

## What was wrong with auto, and what still is

Fixed by TX-1 and TX-2: orders chosen a turn early; four classes that only ever swung; nobody drinking, raising, curing or shielding; two healers on one ally; frightened heroes stuck. `auto_battle_plays_a_real_fight` fights every class at every rung in the real engine and holds that no order is refused.

Still true:

| Problem | Where |
|---|---|
| All or nothing. While auto is on, no hero can be ordered by key. | `menu_keyboard` in battle.rs |
| Not remembered between sessions. | `AutoBattle` in main.rs |
| Four healers with nobody to hurt anything can fight forever. | the Resonant's habits |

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

**Stance** is how a hero plays when auto-battle gives its orders. Each hero has their own, and the ones Dragon Quest uses are the pattern:

| Stance | Heals below | Potions | Once-a-fight calls | Shielding |
|---|---|---|---|---|
| All out | 15% | the dying, and to raise | at once | never |
| Steady (default) | 35%, and each class's own line | below 35% | elites and bosses | as the class does |
| Careful | 75% | below 50% | elites and bosses | whenever it can |
| Save strength | 50% | the dying only | never | as the class does |

They are in `Stance` in `shared/meld-proto/src/tactics.rs`. Measured in the delve simulator (about 12 Underfold runs a row, 2026-12-29), a party of Explorer, Hunter, Resonant and Phoenix Guard in good gear:

| Who plays | Floors beaten | Seconds a fight | Health left after a fight | Potions a run |
|---|---|---|---|---|
| Somebody paying attention | 10.9 | 29 | 95% | 29 |
| Swings only | 1.0 | 24 | 91% | 0 |
| All out | 1.9 | 20 | 91% | 7 |
| Steady | 3.6 | 21 | 95% | 15 |
| Careful | 3.1 | 24 | 95% | 12 |
| Save strength | 4.1 | 21 | 95% | 8 |

The runs vary a lot, so read the order and not the numbers. All out had the shortest fights in all six setups tried, and Careful the most health left (or level with the most) in all six. `every_stance_is_good_at_its_own_thing_and_none_beats_paying_attention` holds that.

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

The registry says what a skill is *for* as well as who it lands on (`SkillDef::does`), the main thing first. The simulator and `mcp` still keep a hand-written list of healing skills.

**Left out on purpose**, because the client does not know it or should not tell:

- *Weak to fire.* Weaknesses are not sent in battle.
- *An enemy is about to act.* Enemy gauges are sent, but the display is earned by the Hunter. A rule would leak it.
- *Which enemy a Focus is on.* Not sent.
- *The enemy with the fewest health points.* Bodies a boss summons have the fewest, so this answers those special moves by accident. "Most hurt" uses the share of health instead.
- *Anything about a boss's special move.* See section 4.

**Defaults per class** are the rule lists in `shared/meld-proto/src/tactics.rs`. Every class first raises the fallen, heals or drinks below 35%, and cures.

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

Built, in `tactics_panel.rs`. It follows Dragon Quest's tactics:

- **Every hero has one tactic:** Follow orders (the player chooses each move, and what a new account starts with), Steady, All out, Careful or Save strength.
- **[G]** in a fight opens a table of heroes and tactics, with a row for everyone. The menu's **Tactics** page is the same table. The fight does not wait for it.
- **[T]** puts everybody on Follow orders, and pressed again gives each hero back the tactic they had.
- A hero's **number** takes that hero back in the middle of a fight. The others fight on.
- Taking a hero back throws away their unsent auto order.
- A hero on Follow orders who is given none guards after 15 seconds, as before.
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

**In the dungeon:** a "Tactics" row in the main menu. **In town:** a Tactics chip in the Drill Yard. One drawing function serves both. In a fight there is only the tactics table (section 3).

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
- Built for the tactics: `players.tactics`, one word per hero slot, sent on `tactics.kept` and saved on `tactics.set`. An unknown word is a hero on Follow orders. The rest of this section is for the rule lists.
- Stored as small JSON with word keys, one row per slot and class. The server checks size and shape and never runs it.
- **An unknown word is skipped, kept and shown dim**, never an error. A later version may rename a skill, and nobody should lose their list for it.
- **With saved parties:** saving a party also stores its stance and lines; loading puts them back. `party_loadouts` gained its gear column this way (meld-db/src/lib.rs:396). Renaming must not take a fresh snapshot, the trap that endpoint already avoids.
- **Sharing:** not in the first release. Word keys make a paste-in code easy later.

### 8. Unlocks

**Everything from the start**: all six lines, every word. Auto-battle used to need a Phoenix Guard in the party and that was removed because a comfort is not a power. The same holds here. Growth comes anyway, because skills unlock by level and each one is a new thing to put in a line.

## Tasks

TX-1 to TX-10 on the Golem board, workstream *Auto-battle and tactics*. First release: TX-1 to TX-6.

## Questions for the owner

1. **May tactics ever answer a boss's special move?** I recommend no for the first release. Later, at most, a word for a move the player has already answered by hand (TX-10).
2. **Should auto pause briefly between orders?** I recommend yes, about 0.7 seconds, tuned by the simulator. It keeps attentive play ahead without making auto do silly things. The cost is that easy fights on auto run a little slower than today.
3. **Is the rule screen in the first release?** Answered by Don, 2026-12-22: no, it comes after. TX-1 to TX-6 are the first release; TX-7 (the screen), TX-8 and TX-10 wait.

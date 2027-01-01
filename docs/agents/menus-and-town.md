# Menus and Last City

Chips, columns, icons, styles, saved parties, the town's districts, hunts and bounties. Part of the notes indexed in [`AGENTS.md`](../../AGENTS.md).

## Buttons that say what they do

**A CONTROL WITH NO HOVER STATE READS AS SCENERY.** Every town counter spawned its rows
as real `Button`s that really fired and repainted NOTHING under the cursor, so the one
signal a mouse user has that a thing is pressable was absent from every menu in the city —
reported from play as *"I can't use the forge or anything"*, while the clicks were landing.
Hover had been solved FIVE times privately (the Equip tab's gear rows, its categories, its
unequip and back rows, the party screen's formation toggle), each with its own idea of the
rest colour, which is why a worn gear chip hovered gold and came back transparent. It is
the chip's own property now — `glass::ChipBase` carries the fill it repaints back to,
`chip`/`chip_sized`/`row_chip`/`inset` all set it, and ONE ungated `repaint_hovered_chips`
lights every chip in the game. A chip cannot be spawned without hover, so a new panel gets
it the day it is written rather than the day somebody remembers. Three states, not two:
rest, hover and **held** (`CHIP_PRESS`) — a click that looks identical to arriving says
nothing happened.

**AND A CHIP IS A PROMISE THAT PRESSING IT DOES SOMETHING.** Two kinds of lie were live at
once. A row that CANNOT ACT must be dim and say why *before* it is pressed: the anvil's
`[F] forge from nothing refined` was `enabled` unconditionally, so an empty Vault got a
bright row and a live Forge button and the only way to learn it could not work was to press
it — the rule the shelf has had since `EC-2` (`(short)`), applied one counter over. Dim is
still PICKABLE, deliberately: a row you cannot act on is a row you are still allowed to
READ, and only the commit stands down. And a nav chip that goes NOWHERE must not be a chip:
every entry was spawned as a `Button` while the handler was gated on `city.shop_open`, so
the Forge's three column headings, the Wall's season and the Bounty Board's own
**Hunts / Bounties** pair were pressable and inert. A tab NAMES its action (`CounterTab`)
exactly as a row does; a legend draws as text. ⚠️ Build the tabs ABOVE a counter's
empty/loading early returns — the hunts side showed no Bounties chip at all, so **the Den
was reachable only by knowing `[B]`**, a key printed in the footer of the side you were
already on.
⚠️ **Adding hover made the dead chips WORSE before it made them better**, and that is the
order to expect: a control that lit up and did nothing was a louder lie than the label it
had been. Anything that makes affordance visible has to land together with the greying, or
it advertises every remaining gap.

## Gear in words

**GEAR SAYS WHAT IT DOES IN PLAIN WORDS** (`UX-44`,
[`gear_card.rs`](../../client/crates/meld-client/src/gear_card.rs)). Opening a slot works like a shop:
pressing a piece takes it in hand, the right column says what it does and how it compares with what
is worn, and only "Put on" changes anything. The Equipment list draws the same card. Its numbers are
folded by the fight's own functions, so they cannot say something the fight does not do. A new affix
needs a sentence in `affix`, and a test fails until it has one.

## The look of the menus

**THE MENUS ARE TIMBER, BRASS AND PARCHMENT, AND THINGS ARE PICTURES FIRST** (`DG-71`). Every
surface is a nine-slice picture drawn by `client/scripts/make_menu_art.py` (`glass::Skin`), and
every line of text is set in a pixel font from `make_menu_font.py`; both scripts write into
`assets/ui` and `assets/fonts`, so change the script and run it, never the picture. Spawn a surface
through a [`glass.rs`](../../client/crates/meld-client/src/glass.rs) builder and it gets the look, the
hover and the font with no more code.

**Every item, class, creature and shopkeeper has a picture** and one place draws it:
[`icons.rs`](../../client/crates/meld-client/src/icons.rs) (`spawn_icon` by kind, `Art` for the rest).
The world's own sprite is used where there is one; the item sheet covers everything else. A new
item needs a cell in `make_menu_art.py`, and a test fails until it has one. Keep words to a name, a
number and one short sentence: the picture says what it is.

**AN ITEM'S REAL EFFECT COMES FROM THE SERVER** (`UX-50`, `meld_run::item_effects`). Its `description`
is flavor and must not be the only thing a player is shown: a counter row made with
`CounterRow::item` gets the numbers by itself, and anything else asks `PartyRoster::supply_effect`. A new
`ConsumableEffect` needs a line there, and `items_are_what_they_say` uses every item in a real fight to
check it. The Soul Urn's key is still `waking_salt`, because saved accounts hold it.
`MELD_BATTLE=items` shows the item page of a fight.

**THE MENUS, WHEEL, RINGS AND ORDER ICONS EACH WEAR A STYLE** (`UX-33`, `meld_proto::styles`),
earned as an unlock, kept on the account, and picked on the menu's **Look** page
([`wardrobe.rs`](../../client/crates/meld-client/src/wardrobe.rs)). A style only changes how things look:
red strikes, blue is a skill, green mends and health's own colours stay the same in all of them, and
only the player's own heroes wear it. A new one is a row in `STYLES` with its unlock, a folder of
frames and five order icons drawn in `client/scripts/menu_looks.py` (a major boss's in
`menu_boss_looks.py`), a line in `glass::STYLE_ART`, and
its patterns in `ring_styles.wesl`, which knows a style by its place in `STYLES`. `MELD_STYLE=<style>`
puts it on without a server; `MELD_PURSE` earns them all.

**THE SAME UNLOCK COLORS A HERO, AND SKIN IS FREE** (`UX-47`,
[`dyes.rs`](../../client/crates/meld-client/src/dyes.rs)). Each party slot wears a style's colors and one of
`styles::SKINS`, picked on the Look page and seen by everybody. A frame is recolored when it is first
shown: color says what a pixel is, and what is round it keeps eyes, hair and masks as they were
drawn. A new style needs a row in `DYES`, a new skin one in `TONES`, and a new class one in `WEAVES`.
Look at a new row close up, from the front, at an angle and from behind. Draw the player's own heroes
with `Wardrobe::hero`, never `Art::Class`.

## Saved parties

**A SAVED PARTY IS ONLY AS REAL AS ITS EDGES** (`PT-4`). The Drill Yard's named
compositions (save / load / delete / rename, per account, with the gear each was wearing)
had been shipped for a while and still read as absent, because four small things each broke
it on their own: the panel rebuilt on `loadouts.list.len()`, so **the two edits that keep the
count identical — overwriting a name and renaming one — were exactly the two that never
repainted**; `delete_loadout` fired its re-read *alongside* the DELETE (the same race
`save_loadout` had already found and fixed, with the comment still sitting above it), so a
deleted row lingered; the slot cursor never advanced, so mustering four heroes was
click-a-slot-then-a-class four times over and clicking a class with no slot chosen
overwrote whichever one the cursor was left on; and the name field was a bare `Text` node
with no caret and no placeholder, indistinguishable from a label. **A RENAME IS NOT
SAVE-THEN-DELETE**: a save captures the party's gear *as it is right now*, so that shortcut
re-snapshots the equipment as the price of fixing a typo — and remembering a kit you are not
wearing is the whole reason a loadout stores gear. It is its own endpoint, and it refuses a
name already in use rather than silently eating the other saved party.

## The town menu and its districts

**Town has ONE menu, and it is a line for each thing.** The list of districts, what you have
banked, and the few things that need no walk (Delve, Co-op, Exit) are one slim panel in the
corner. The player's own menu (gear, party, look) is a button in the bottom right, as in a dive, and
stays there at a counter too (`city::CornerMenu`). Click a district or press its number to go there; the one you are in reads as selected.
Walking works the same way: travel lands you inside the district's radius, so `[E]` behaves
identically. `TRAVEL_KEYS` is held against `CITY_DISTRICTS` by a test, because the list advertises
its keys and a district past the end of them would silently have none.

**A district's name is fiction; the player still has to be told what the room is for.**
"The Drill Yard" and "The Vault-Deep" are canon (§G) and stay, so every `District` also carries a
`kind`, the word or two at the end of its line in the menu, and a **`purpose`**, a short phrase.
The walk-up prompt is `name - purpose  [E] <verb>` (`district_prompt`), and every counter carries
a `subtitle` under its title.

**The Crystal Tower is where a player looks things up** (`DG-105`,
[`library.rs`](../../client/crates/meld-client/src/library.rs)): fighting, conditions, supplies, materials,
classes, and a bestiary of what the account has killed (`DG-106`, `GET /v1/bestiary`). Its pages read
the registries, so a new item is there with no more work; a new condition needs a row in `CONDITIONS`,
and a test fails until it has one. Never list, count or hint at a creature that has not been killed.

## Three columns

**The three-column convention.** ⚠️ **IT FIXES THE HORIZONTAL AXIS AND, UNTIL `PT-7`, LEFT
THE VERTICAL ONE FREE — WHICH IS THE SAME BUG.** A cascade screen centres its columns row,
and the row is as tall as its tallest column, so a detail column describing whatever is
HOVERED re-measures the row on every hover and slides every column — including the one the
cursor is on ("everyone is kinda bouncing around as you highlight them"). `glass::
columns_fixed(height)` pins it and `glass::column` fills the height it is given, scrolling
its own overflow. Opt-in, because a counter with three rows in it would become a
window-height empty window; reach for it on any screen whose detail column changes
with the cursor. The same rule applies INSIDE a column: the Drill Yard's role sentence
keeps three lines of room whether it needs them or not, or the stat bars under it move.
Every cascade screen is **nav | main | detail** at fixed
fractions of the window — **1/6, 1/2, 1/3**, which tile it exactly (asserted at compile time
in [`glass.rs`](../../client/crates/meld-client/src/glass.rs)). Fractions, not content-sizing,
and every column's SLOT is spawned even when empty: the menu's row used to have no width at
all, so opening a third column re-centred the whole thing and clicking a nav item moved the
nav item you just clicked. Nothing shrinks; only `main` grows, so it absorbs whatever the
minimum widths leave over. Build new panels out of `glass::columns()` + `glass::column()`
rather than hand-rolled widths, and use `glass::row_chip` for list rows (full width,
left-aligned) and `glass::chip` for tabs. **Every shop is one of these**, in
town and in a delve: it builds a `CounterView` (keeper, purse, rows) and
[`counter_panel.rs`](../../client/crates/meld-client/src/counter_panel.rs) draws it, with the keeper on
the left, the goods in the middle and the one in hand on the right. A row says why it cannot be had
(`blocked`) before it is pressed. The travel column stands down while a counter is open.

## Hunts and bounties

**The board tells you what to go and do, and pays when you come home.** The Bounty
Board district used to be the one thing in town that said "come back later"; it is now
eight posted **hunts** (`AD-4`) — fell N of a kind, fell N elites or a Gatekeeper, reach
a depth, extract from a depth, clear a dungeon. A hunt is ONE registry
([`meld_proto::hunts`](../../shared/meld-proto/src/hunts.rs)) that both sides read: the server
credits progress through `HuntGoal::credits` and the board builds its rows from the same
defs, so the board cannot advertise a condition the server does not check. Every credit
comes off server-owned state — the carcass's own `monster_kind`, the validated avatar,
the run's own record — and is announced as it happens (`run.hunt_progress`), because a
goal you cannot watch fill is a goal you forget you have. **Progress survives death**
(what a dive costs you is your Backpack, not your standing), but the **reward is taken at
the board**, once per account, which is what makes finishing one a reason to come home.
A hunt names a **quarry**; only its goal carries a count, and `objective` formats the
sentence — a number written twice is a number that will disagree with itself. Reward
magnitudes are `[hunt]` `[TUNABLE]`s resolved server-side and ridden onto the wire, and the
**deep hunts pay a rolled piece** as well — through the same `rolled_gear` path the Forge
uses, never the epic pool, because a champion must stay the better *source* of a great item.

**A goal you cannot find is not a goal.** Every hunt row carries a `where_to_look` line
derived from the tables the world generates from (`biomes_of_creature` + `[biome_gate]`,
`gatekeeper_min_distance`), never written down twice — "Fell 6 Dune Wyrms" would otherwise
send a level-1 player hunting a desert the world holds until d400. A **Gatekeeper is
already guaranteed**: one stands in the pass at every biome border, on the clear path,
every run — that was true long before anything said it out loud. In the field the quarry of
an unfinished hunt is **force-included in that player's own snapshot** and tagged
`mob:<kind>:<faction>:quarry` (the portal/node-sense pattern — never a wider shared cull,
which would show everyone everything), and the client floats a QUARRY plate over it. A
**Hunter** senses it from much further out. Screenshot flag: `MELD_HUNTS` / `?hunts`.

**The Den posts contracts with your name on them.** A hunt is a checklist everyone shares;
a **bounty** ([`meld_proto::bounties`](../../shared/meld-proto/src/bounties.rs)) is generated for
ONE player against a **hunter rank** — the `hunting` Meld skill, raised only by finished
board work, so the ladder asks "how many marks have you put down" rather than "what level
is your party". Every bounty ends in a **boss fight**: an FS-4 named boss wearing a rolled
epithet ("Ironmaw the Unburied"), promoted by the contract's own `power` rather than the
Gatekeeper constants, sighted at a depth the rank earned, in the open or at the bottom of a
descent. It stands in the world for its owner ALONE — `MonsterSpawn.owner` keeps it out of
every other player's snapshot *and* out of their `check_touch`, so co-op can fight beside
you but cannot trigger your contract. Contracts expire and re-roll lazily on read
(`[bounty] active_slots` / `window_hours`); only a *standing* one expires, because a felled
mark is owed its reward however long the walk home takes. The menu's **Quests** column is
gated on owning `class_hunter` — the menu never advertises what you have not earned — and
is reading-only, because the reward is taken at the board.

# MELDWORLD Roadmap (frozen)

> **FROZEN. This file is no longer the worklist.** What we're building next lives only
> on the Golem board: project **Meldworld** (`5c45f964-0b57-4957-8ad0-1199157efc63`), one
> task per item, named by its ID. This file is kept as history: the worklist as it stood
> when the board took over, and the measured notes behind every finished item. Board
> tasks may point at an entry here for background. **Do not add items, tick boxes or
> record progress here**; do it on the task. The instructions below describe how this
> file used to work.

> **This is the live worklist.** It sits above the milestone plan in
> [`BUILD-PLAN.md`](BUILD-PLAN.md) (which decomposes teams/tasks) and below the
> design vision in [`GDD.md`](GDD.md) / [`CANON.md`](CANON.md). Where this roadmap
> and the spec disagree on *intent*, the spec wins — this doc tracks **what we're
> building next and whether it's done**, not new canon. When an item's design
> hardens, fold it into CANON with a §/D-number and a `behaviors/…` file, the way
> verticality and Last City are graduating.

## How to use this roadmap (agents: read this)

- **Every item is a checkbox with a stable ID** (e.g. `LC-2`, `GR-3`). Cite the ID
  in your branch name, commit, and PR title/body — `Fix reversed walk direction
  (LC-2)`.
- **Check the box in the same PR that lands the item.** When you finish an item,
  flip `- [ ]` → `- [x]` here and, if it changed observable behavior, add/adjust
  its `behaviors/` or `interfaces/` spec. A merged item with an unchecked box is a
  bug in this file — fix it.
- **Partial progress stays unchecked.** Use the sub-bullets to record *what's
  done vs. what remains*; only tick the top box when the whole item is shippable
  and verified (screenshot for anything the client renders — see
  [`CLAUDE.md`](../CLAUDE.md) "Visual verification"; a QA test for server rules).
- **Respect the concurrency rules** ([`CLAUDE.md`](../CLAUDE.md) → "Working
  alongside other agents"): additive edits to `balance.toml` / `meld-proto` /
  specs, unique `MELD_ADDR`, rebase on `main` before PR. This file is a merge
  hotspot — keep your edit to *your* item's line.
- **Status legend:** `- [ ]` not started · `- [ ]` + 🟡 note = partially built ·
  `- [x]` done. IDs are permanent; don't renumber.
- **The work is tracked on the Golem board too.** Project **Meldworld**
  (`5c45f964-0b57-4957-8ad0-1199157efc63`) holds one task per open item, named by its
  ID, in five workstreams: *Dungeon mode: the expedition loop*, *Dungeon floors: bosses,
  traps and challenge*, *Between dives: Last City, gear and progression*, *Platform:
  multiplayer, scale, performance and monetization*, and *World mode (future release)*.
  Claim the item's task before you start, attach the PR to it, and submit it when the
  PR merges. This file stays the record of what is built; the board is who is on what.
  The first release is **dungeon mode**, so prefer the dungeon workstreams over world mode.

Ordering below is roughly by dependency and value, not a hard sequence — several
epics can run in parallel. **Phase 1 (right below) is the curated MVP cut — aim agents
there first; the epics after it are the longer-term vision.**

---

## Phase 1 — Path to Playable (fun first)

**The MVP cut. Aim agents here first.** The build already has the core loop (dive → ATB
fights → extract-or-die → bank → dive again), five classes, biomes + verticality, co-op +
raid-merge, and elites/gatekeepers. What it lacks — to be a game people *want to keep
playing* — is a **reward loop that pays off** and **polish**, not more world-sim. Phase 1
closes exactly that gap. **Everything under the CR / BD / SC / EW / SOC / MON epics below
is the *vision*, deferred until Phase 1 proves the core is fun.**

> **How to read this section:** items already defined in their epics are **referenced by
> ID** (`→ **AD-1**`) — do the work there and **tick the box in its epic**, not here.
> `P1-*` items are **net-new** and checked here. Ordered by leverage.

**① Make loot a chase — the #1 retention lever.** Every dive should produce something
exciting; today's drops are flat stat sticks.
→ **AD-1** (gear affixes — the star) · **GR-1** (7 equipment slots — affixes need them) ·
**GR-5** (class-locked kit + two-handed — gives affixes a *class* to twist) ·
**GR-6** (Ephemeral instead of "red", with a tooltip — a trust fix) ·
**GR-2** (durability & the wipe — the repair sink + "you lose what you didn't extract").

**② Close the economy loop — make the Vault mean something.** dive → loot →
craft/upgrade/spend → dive stronger. Without this the persistent half is inert.
→ **MS-1** (crafting: Forging/Alchemy/Mercantile — turn your haul into gear + repairs) ·
**LC-4** (manage/equip/craft inventory inside town — its home) ·
**EC-1** (player stalls — sell your surplus; *may trail — crafting is the must-have, the
market is the multiplier*).

**③ A reason to dive beyond "deeper" — purpose + a scoreboard.**
- [x] **P1-1 — Turn on the Vanguard board (basic).** The seasonal deepest-distance
  leaderboard ([`behaviors/endgame-seasons.md`](behaviors/endgame-seasons.md)) is live,
  end to end: the `vanguard` table in `meld-db` (per-season best, monotonic, earliest-
  `achieved_at` tie-break) with 13-week season math (`season_at`);
  `WorldActor::post_vanguard` feeds it off **validated movement** via `DbWrite::Vanguard`
  (a write only on a new deepest tile — never on the loop, no client-submitted score);
  `GET /v1/leaderboards/vanguard[/:season|/me]` serve the live + archived boards; and the
  **Vanguard Wall** in Last City lights with the season's top names ([E] at the wall, or
  `MELD_WALL`/`?wall` for a screenshot frame). Verified by `qa/tests/vanguard_board.rs`
  (real wire + HTTP, Postgres), `meld-db`/`city` unit tests, and a native city screenshot.
  Deviations from the full designed surface — per-player rather than per-instance entries,
  integer season index, unpaginated top 100 — are tabled in
  [`interfaces/http-api/leaderboards.md`](interfaces/http-api/leaderboards.md) and close
  with `AD-6`.
- → **AD-4** (Hunt Board) at a **light first cut**: a handful of "kill X / reach depth Y /
  clear this dungeon" hunts, not the full system. 🟡 *The light cut ships* — eight posted
  hunts, credited off real kills/depth/extractions/dungeon clears and claimed at the
  Bounty Board; `AD-4` stays open for the rest of the system (see its epic).

**④ Polish the feel — as important as any new system.** A slice becomes "want to play"
through feel & clarity, not more mechanics.
- [x] **P1-2 — Combat & moment-to-moment feel pass.** Hit feedback/juice, damage/heal
  readability, turn/telegraph clarity, pacing — make the ATB *feel* good, not just be
  correct. Screenshot/video-verify (CLAUDE.md "Visual verification").
  - **Most of the juice was already there** and nobody had recorded it: the struck sprite
    flashes white, recoils and judders, the attacker lunges and plays its own action clip,
    and the numbers carry a vocabulary (`CRIT!` gold, `WEAK!` big and shaking, `RESIST!` /
    `IMMUNE!` / `ABSORB!` behind the Psyker's threat-sight). #216 gave conditions a palette
    on the cells, the creature bars and the sprites themselves; #227 got the victory menu
    out of the way. What was missing was narrower than the line suggested.
  - **A number now belongs to the combatant it landed on.** `render_hit_fx` anchored by
    *identity* — `monster_combatant` (only ever `enemies.first()`) drew top-centre and
    everything else fell through `your_ids.position(…).unwrap_or(0)`, so every enemy past
    the first, and every joined ally, printed its damage over **hero slot 0's cell**. Packs
    are standard and the level-50/75/100 rungs added a wave of all-enemy abilities, so one
    Purging Light sprayed its whole sweep onto the first hero. Each number is now projected
    over its own arena actor, the way `render_enemy_panel` already hangs the HP bars — the
    class of bug, not the instance. The hero-cell path survives only as a fallback, and
    only for a hero we actually field: printing someone else's number on slot 0 was the
    fault.
  - **Simultaneous hits stack instead of overstriking.** `Hit::stack` records how many live
    numbers already shared that target, and each is lifted clear (`stack_step`, held above
    the font size by test) with an alternating sway — an all-enemy sweep used to resolve
    four numbers onto one pixel.
  - **Turn clarity is the enemy's own ATB gauge, not a turn-order list.** It already ships:
    a second bar under each foe's name/HP, gated on Predator's Eye's top tier
    (`hunter_intel_atb_at`, run level 6). Left with the **Hunter** per `CL-2` — sizing up
    prey is the guild's trade — and the stale comment calling it the Explorer's is fixed.
  - **The feel is tunable at last** (`meld_client::feel`). The timings and magnitudes were
    bare `const`s plus magic literals inside the animation systems, so dialing them in was
    a recompile per guess. One `BattleFeel` resource with the shipped values as defaults
    and a runtime override — `MELD_FEEL="lunge_ttl=0.5,number_rise=70"` / `?feel=`. A bad
    knob warns and is skipped rather than failing the boot. Authoritative pacing
    (`tick_ms`, `gauge_fill_divisor`, `turn_timeout_ms`) stays in `balance.toml`, since it
    is a rule rather than a look. `number_height` was picked *with* the dial: 2.0 put every
    number through the sprite's own art, 3.1 clears the head and sits just off the target
    diamond.
  - Verified natively (`MELD_BATTLE`, whose mockup is now the fixture for both bugs — a
    second **live** enemy that is not `enemies.first()`, and two numbers on one target).
- [x] **P1-3 — New-player onboarding & progression legibility.** The first hour: teach the
  loop, and make "am I getting stronger?" legible (gear power, level, what to do next).
  - ✅ *One bug off it: **the tutorial is a property of the WORLD and it never said so.***
    `wants_tutorial` is read only when a world is CREATED, so a player who pressed ENTER
    landed in whatever world was live — a guided one if anyone else was mid-tutorial — and
    the client armed its walkthrough off **its own `[T]` keypress** instead. Two ways to end
    up apparently stuck in the tutorial: a `[T]` dive whose `enter_maze` was refused left
    the arm flag set and put a walkthrough over the NEXT, randomized dive; and a normal dive
    that joined a live tutorial world got the guided world with no walkthrough and no
    explanation. `run.started` now carries `tutorial` (additive, defaults false) and the
    client arms from that fact alone; the intent flag is gone. **The deeper cause is
    single-world:** while `GameState` holds one `Option<WorldActor>`, "give me a normal run"
    cannot be honoured while a tutorial world is up — that is `SC-3`'s multi-world.
  - ✅ *The guided dive now teaches equipping and extracting.* Its first chest always holds a
    weapon one of the party can wear (`meld_world::starter_gear`, +3 attack against the
    starting blade's +1), an **Equip** step asks for it to be put on, "Keep going" leads to a
    **bring it home** step, and the extraction screen lists what was banked. The first-dive
    briefing says how to get home.
  - ✅ *Gear says whether it is an upgrade:* the equip picker compares each piece with what
    that hero wears, and the loot report names the hero who gains most from each drop.
  - ✅ *The first fight explains the screen:* turn bar, health rings, aiming and auto-battle,
    ahead of and after the four verbs.
  - ✅ *One bug off it: **a found helm replaced the whole suit.*** The Vault loadout reached
    the run as one total, so loot worn mid-dive overwrote all defence (or speed) with its own
    number, and "equip best" never compared against the Vault. `GearBonus` now keeps each
    worn piece, loot sets aside only what is in its own category, and brings its own ward,
    drawback and set membership.
  - ✅ *Playtest follow-ups:* the equip step now points at one button at a time (a glow, an
    arrow and a line in the menu's first column) and confirms with an "Equipped!" card; the
    coaching sits under the menu rather than over it; and a fight starting shuts the menu,
    which had been left over the battle with no way to close it. The dungeon step now says what
    the door looks like and shows it, and doors are an archway icon on both maps rather than a
    dot. They stay **the Shifter's to see, except on a practice dive**, where any party with a map
    gets them and the minimap pins the one being asked for to its edge. Practice-dive nodes
    now glow, and the first node and chest sit ~7 tiles apart rather than ~2.
  - ✅ *One bug off it: **the dive stuck on "A creature is near".*** Only a hand-given order
    finished that step, so auto battle never did, and a creature reaching the party early left
    it asking for a fight already won. The step now ends with the fight, an early fight gets
    the explainer, and auto battle waits while the explainer is up.
  - ✅ *One bug off it: **sprites could be under the ground.*** They were placed on the smooth
    height field while the mesh draws flat triangles on a 5-unit lattice, which on the beach
    ramp round the hub differ by more than a pickup is tall. Entities now stand on the drawn
    triangle (`drawn_height`).
  - ✅ *The dive screen says what to do next.* One line at the top, the first that applies: raise
    a fallen hero (only with a Waking Salt in hand), put on a found upgrade, the accepted hunt
    closest to done, else push farther out. It names the distance only to a party with the
    Explorer's map, and stays off a practice dive, which has its own steps.
  - ✅ *Levels are on screen.* A strip carries each hero's level and experience bar and calls out
    what a fight paid; the party menu says how far the next level is and what it teaches.
- → **LC-2** (fix the reversed-walk bug — a visible rough edge new players hit). ✅ *done.*

**Definition of done (Phase 1):** a new player can — with a friend — dive, get *exciting*
loot, come home to **craft/upgrade and spend**, chase a **scoreboard + a couple of
goals**, and have the moment-to-moment **feel good**. An early-access-worthy loop standing
entirely on today's build, **before** any ecology, building, persistence, bosses, or guilds.

**Explicitly deferred (the vision — later phases):** `CR` (living ecology), `BD` (building
& sieges), `SC-3` (world persistence), `EW` (end-world bosses), `SOC` (guilds), the Shift,
`MON`. They layer on *after* Phase 1 proves the core is fun.

> **Where Phase 1 stands (audited against the code, 2026-08-20).** ① is **in** — `AD-1`,
> `GR-1`, `GR-2`, `GR-3`, `GR-5` all verified and closed; only `GR-6`'s wording tail is
> open (the loot report still shows gear as bare names, and the Ephemeral tooltip is
> hover-only, so **touch has no path to it at all**). ② is **in** bar the multiplier —
> `MS-1`'s crafting/Forge/Broker and `LC-4`'s in-town inventory ship; `EC-1` player stalls
> is the one untouched piece, and Phase 1 itself says it may trail. ③ is **in** — the
> Vanguard board (`P1-1`) plus the light Hunt Board cut (`AD-4`). ④ is where the gap is:
> `P1-2`'s feel pass and `LC-2` are done, and so is **`P1-3`** — onboarding and progression
> legibility (see its notes). One 🟡 tail outside Phase 1 is also genuinely small:
> `PG-1` wants Psi Points + the Shifter's entrance beacon. (`DG-4`, the other, is closed.)

---

## Epic LC — Last City (the persistent hub)

The hub is named **The Last City**. This supersedes the "The Weld" working name in
[`proposals/last-city.md`](proposals/last-city.md); that proposal is otherwise the
design of record (fiction, districts, the presence/ward-sharding plan, the
additive `town.*` wire surface). M0 shipped: a walkable HD-2D plaza that closes
the dive→extract→dive loop. This epic finishes M1–M3.

- [ ] **LC-1 — Finish the hub so hundreds of players sync and interact.** Stand up
  the **town presence loop** (a separate, lighter loop from the authoritative maze
  loop — *do not touch `game.rs`'s no-locks model*, CANON §S): ward-sharded
  presence + proximity chat + emotes over the additive `town.*` messages, render
  other players' avatars in **The Commons**. See
  [`proposals/last-city.md`](proposals/last-city.md) "how a 4-player game hosts a
  city of hundreds" (M1) and its wire/HTTP surface section.
  - 🟡 *Chat landed early, additively, ahead of the presence loop* — `chat.say` /
    `chat.line` in [`meld_proto::realtime::chat`](../shared/meld-proto/src/realtime.rs),
    handled at the **Router** level in `game.rs` (never the world: a world-scoped handler
    swallows every line said by anyone not currently in a maze, which is most people most
    of the time). Two channels, `party` (the people you are among — in the maze with you,
    or in town with you) and `world`. Deliberately **not** proximity yet: distance makes a
    line silently vanish, and "did that send?" is the worst first experience of a chat
    box; LC-1's ward sharding is what narrows it later. Sender and timestamp are stamped
    server-side, because a chat line's whole value is trusting who it came from. Driven by
    AX-1's `say` / `chat` tools, so an agent and a human in one world can actually talk.
    **Remains:** the town presence loop, proximity scoping, emotes, and rendering other
    players in The Commons.
- [x] **LC-2 — Fix the reversed walk direction.** In Last City the hero sprite walked
  *opposite* the pressed arrow. The camera-relative basis in `city::city_move` took the
  screen-right vector as `(fwd.y, -fwd.x)`, which at yaw 0 is **-x** (west) where the
  camera's right is +x — so A/D, and the walk-facing derived from the motion vector,
  both came out mirrored. It is `(-fwd.y, fwd.x)` now, the same convention
  `overworld`'s own mover has always used, so the two screens cannot disagree about
  which way is right.
  - The basis is a **tested function** rather than four lines inside a system
    (`planar_basis`): W at yaw 0 points into the screen (-z), D points east (+x), and
    the pair stays orthonormal and correctly handed at every yaw. A sign error here is
    invisible in a still screenshot — it only shows as motion — so the guard has to be
    a test, not a captured frame.
- [x] **LC-3 — Adopt "The Last City" as the canonical name.** Renamed "The Weld" in
  all in-game UI/labels + client code, the proposal's name line, and added a CANON
  glossary entry (§G) for **The Last City**. District names kept.
- [x] **LC-4 — Interact with your inventory inside town.** Open and manage the
  Vault + equipped gear + (pre-dive) loadout from within Last City — the Vault-Deep
  district UI reading the live `GET /v1/vault` / `/vault/gear`, plus equip/unequip.
  Prereq for GR-1/PT-1/PT-2/SV-1 having a home. (Depends on GR-1's slot model.)
  **Shipped:** `[V]`/`[E]` at the Vault-Deep opens the three-column menu in town (the City
  state registers `menu::render_main_menu` and the whole equip flow, not just
  `render_overlay`, whose Inventory arm is empty — with only the latter registered the vault
  looked like it would not open at all), the material and gear lists read the live endpoints,
  and named loadouts save/apply from the Drill Yard.
  **Equip/unequip was the last piece, and it was broken until #218:** every hero starts
  dressed in all six slots, and `set_equipped` refused a full slot with a 409 — so *every*
  press in the picker was a refusal on a slot that is always occupied, and nothing displayed
  the reason. A full capacity-1 slot now SWAPS (the displaced piece returns to the Vault);
  only a full multi-capacity category still refuses, since there the player is choosing which
  ring comes off. Vault writes report through `ServerMsg::VaultNotice`, so a refusal is spoken
  where the press happened rather than on a HUD line behind the panel.
- [ ] **LC-5 — Rebuild Last City as a friendly *authored space*.** A city is an
  authored, multi-room space you walk around in — mechanically the **friendly
  profile** of the same substrate as WG-1 dungeons (authored glyph-grid + manifest
  layout, placed interactables, a server-known space you're "in"), minus the
  hostile layer (no traps/boss/committed-path/solvability/loot). Today the city is
  **client-local** (hand-placed props, no server sim); this makes its **layout an
  authored content file** (agent-editable, the same format the DG-2 codegen
  compiles) and, when the LC-1 presence work lands, models it as a *space* on the
  shared runtime. **Note the opposite sharing model:** a city is **one persistent
  space shared by many** (LC-1's hard presence-at-scale problem, solved by SC-3
  world-sharding + the ward-sharded presence loop), *not* per-entry-fresh ≤4 like a
  dungeon — the dungeon runtime is a foundation, not a solution, for that scale.
  Factor the shared **authored-space core** out from under `meld-dungeon` when
  DG-3's space runtime lands. Design:
  [`proposals/dungeons.md`](proposals/dungeons.md) §"one authored-space substrate"
  + [`proposals/last-city.md`](proposals/last-city.md). Depends on DG-2/DG-3.

---

## Epic PT — Party & loadout management

Right now the party is fixed at dive time; players can't rearrange or save teams.

- [x] **PT-5 — The Drill Yard on the three-column convention, and a visible cursor.**
  Reported from play as *"the party screen text keeps expanding and retracting"*: the
  panel was one centred auto-width column, so the whole screen re-measured whenever the
  detail text changed — which it does on hover, so picking a class moved the classes.
  - *Shipped:* `glass::columns()` at the standard 1/6 · 1/2 · 1/3 — nav is the party
    read top-to-bottom, main is the roster, detail is the class on the far right; saved
    parties along the bottom under all three. The cursor highlight repaints in place, so
    nothing rebuilds on a click. `glass::caret` is one blinking cursor for every typable
    box (loadout name, hero rename, both login fields) — a still `_` in a UI with no
    focus ring is another glyph in the string.

- [x] **PT-7 — The party is the main column, and the class palette is a dialog.**
  Reported from play as *"the party screen is a train wreck... the name text box keeps
  opening and closing with the cursor blink"*. Two faults, one screen. The **field**: a
  caret is `"|"` for half a cycle and `""` for the other half, so an empty field's text
  node had no glyphs and therefore no HEIGHT — the box collapsed and sprang open in time
  with the blink, re-flowing the panel under it. The **layout**: `PT-5` put the four
  heroes in the 1/6 nav (38px portraits) and ten classes you are not choosing between in
  half the window, which is the screen's subject at its smallest.
  - *Shipped:* every text field that carries a caret is a FIXED shape whatever is in it
    (the name box has a height; an emptied rename buffer keeps an ellipsis under the
    cursor). Nav is the saved parties — a list you scroll, which is what a nav is
    everywhere else here. Main is the party: four big cards. Clicking a hero opens a
    class picker FOR THAT HERO, so the class lands on the hero you pointed at rather than
    on wherever the cursor was left; the picker covers nav+main and deliberately not the
    detail column, so the class you are hovering is still described beside it. Esc or
    Cancel backs out, and the name field stands down while it is up.
  - *And the columns stopped moving.* Reported next as *"everyone is kinda bouncing around
    as you highlight them"*: `PT-5` fixed the horizontal axis and left the vertical one
    content-sized, so the row was as tall as its tallest column and a vertically-centred row
    moves EVERY column when the detail text under the cursor changes length. `glass::
    columns_fixed` pins the row's height (opt-in: a three-row counter would otherwise be a
    window-height pane of empty glass) and `glass::column` fills it and scrolls its own
    overflow; the role sentence keeps three lines of room whether it needs them or not, so
    the stat bars and the kit under it hold still too. Measured on two captures pinned to
    two different classes (`MELD_YARD_FOCUS`): the panel's edges and the HP bar land on the
    same pixel row in both.
  - *Also:* the district nameplates are their own UI root and were drawing "The Forge &
    Alembic" straight through the panel's nav column — they stand down under a modal now,
    the way the travel column already does. And `MELD_YARD` pins this screen for a capture
    (it stands the tour down and the account up; `MELD_YARD_PICK=<slot>` opens the picker),
    because an in-memory account is a brand-new one and one hero beside one class is not a
    size at which a layout can be judged.

- [x] **PT-8 — A rename is click, type, Enter — for a hero and for a saved party.**
  Reported from play as *"I can't rename more than one hero in a party… once you hit enter
  it should just save"* and *"rename button for parties doesn't work"*. Three faults on one
  screen, and the two that were reproducible are the same fault: a rename that does not
  behave like a rename.
  - *The saved-party rename was not an edit.* It applied whatever happened to be in the
    NAME field at the instant you clicked it, so the ordinary gesture — click "rename",
    then type — did nothing, and its only complaint ("Type the new name first.") went to
    the town status strip, which the yard's own scrim is drawn over. **A button whose
    entire response to a click is invisible is a button that does not work.** It arms an
    edit now (`CityUi::loadout_rename`), prefills the field with the name the party HAS,
    and **Enter commits** — the same gesture the hero card beside it already used. Esc
    drops it, the heading says which of its two jobs the field is doing, and the panel owns
    the edit's lifetime rather than the five places that write `party_open`.
  - *A rename from TOWN wrote nothing the player could see.* The Drill Yard wrote the local
    copy and the menu's own `[R]` did not — and a run-less rename is answered with an EMPTY
    roster, which is exactly when `hero_name_at` falls back to `AccountHeroNames`. So the
    same action stuck in one place and reverted in the other. One `commit_hero_rename` now,
    so a third screen offering a rename cannot get half of it.
  - *And the hero name was filed under the wrong slot on the way back.* `get_hero_names` /
    `get_hero_rows` read `ORDER BY slot` packed straight into a `Vec`, dropping the slot —
    so any gap in the `heroes` rows shifts every later hero one place left, and the next
    rename of "hero 2" lands on slot 1. That is *literally* "renaming a second hero
    overwrites the first". Register seeds all four slots, which is the only reason it held;
    it was one migration or one older account away from not holding, and the failure is
    silent and looks like the button. Both reads are slot-INDEXED now, through one
    `place_by_slot`.
  - ⚠️ **The first repro of "can't rename more than one" was the HARNESS**, not the game:
    `ButtonInput::press` only records `just_pressed` when the key was not already down and
    the test helper never released, so a second `Enter` in one test fired nothing. It cost
    an hour of chasing a bug the code did not have. The tests tap (press *and* release);
    driven through the real window with real clicks, four heroes rename in a row.

- [x] **PT-6 — Your last party is the default, with its gear.** The composition was
  already persisted per slot (`heroes.class_key`) and already seeded back, but the seed
  reads `UnlocksRes` — which arrives over the WEBSOCKET while the hero roster arrives
  over HTTP. Roster first meant "owns nothing, one slot": every saved class rewritten to
  Explorer and the party truncated to one hero, once, for the session.
  - *Shipped:* the seed and the newcomer prompt both wait for BOTH fetches, and a roster
    recorded before later slots were earned is padded to the width the server fields.

- [x] **PT-1 — Change party rows (front / back row).** Let a player assign each
  hero to a front or back row and swap them, with the row affecting combat
  (melee reach / damage taken / target priority — pick the rule, add its
  `[TUNABLE]`, cite it in `combat-atb`). Server-authoritative; rides existing
  party/roster surface. Editable in Last City (LC-4) and on the party screen.
  - *Shipped:* `run.set_formation`, persisted on `heroes.back_row`, the toggle on each
    hero's own cell, `row:back` on the wire, and back-row heroes rendered deeper as
    busts. Both combat rules chosen: **damage taken** and **target priority**.
  - **The row is a TRADE, and it was not.** `back_row_damage_mult` halved every incoming
    blow and nothing was given up for it, so the optimal formation was the whole party in
    the back rank for a flat **2x effective party HP** — `handle_set_formation` has no
    rule against it and needs none, because the trade is the rule. Now: only a
    **physical** blow is stopped by the rank (a spell, a Focus or an elemental breath
    reaches it at full force), and a back-row hero gives up half its own **physical**
    output in return. A caster loses nothing standing back, which is exactly why the back
    row is a caster's home and the front line is a martial's — and a hero whose weapon
    carries an elemental `brand` (`AD-3`) keeps full damage from the back, which is a real
    reason to want one.
  - **Three classes had been dealing TRUE damage.** `hero_attack_type` listed five classes
    and fell through to `DamageType::None`, which bypasses the modifier map entirely — the
    **Hunter** (the martial baseline, and where the Explorer's kit moved in #206), the
    **Smithwright** and the **Keeper** were all missing, so all three ignored every
    creature resistance and immunity and would have held the front line for free.
    `no_fielded_class_swings_untyped` reads the class list off the registry now.
- [x] **CR-9 — Creatures fight to a profile, not one rule.** Every creature in the game
  picked its target the same way — lowest HP, with a back-row redirect — so a party
  learned one lesson at the hub and it held to the deep. Five profiles
  (`meld_proto::TargetProfile`): **Weakest** (finish the wounded), **Random**
  (unpredictable rather than stupid), **Backline** (hunts the rank on purpose — the
  counter to hiding every caster behind a wall), **Role** (the healer first, then the
  casters — not more damage, damage spent where the party can least afford it), and
  **GangUp** (the pack shares one mark and commits to it).
  - **Three inputs, in order of authority:** the kind's own nature (an ambusher slips
    past the line, a pack animal converges, a big mindless body swings at whatever is in
    front of it); then the **encounter class** — an Elite, Gatekeeper or boss is smarter
    than its escort whatever its kind; then **level**, because deeper creatures are
    smarter *on average* (`[ai] smart_*`: a share of ordinary spawns rolls tactical past
    a floor, climbing to a cap). Rolled off the creature's own id, so the same creature in
    the same fight always thinks the same way and promoting one cannot shift any other
    roll in the battle.
  - **A gang-up mark is announced.** A pack converging on your healer with no explanation
    reads as the game cheating, so the mark is shouted on the turn it is set *or moved*
    (`Resolution::callout_text`, the same bubble a telegraphed ability uses) — and it can
    move: `gang_switch_chance` lets a pack switch to a better target mid-fight instead of
    committing to one hero until it dies.
  - **One targeting function, finally.** The rule existed as two near-identical copies —
    one inline in `resolve_monster_turn`, one in `pick_weakest_hostile` for abilities — so
    a creature could hunt the back rank with its claws and the weakest hero with its
    breath. `choose_target` is the single place a creature decides.
- [x] **PT-4 — The Drill Yard's saved parties actually behave like saved parties.**
  Reported from play: "we can't rename or save multiple parties… we can't name parties…
  and slot picking is generally weird." `PT-2` had shipped the whole feature — named save,
  load, delete, per-account, with gear — so what was broken was the *edges*, and four of
  them were each individually enough to make the feature read as absent:
  - **No rename existed at all.** The only route was save-under-the-new-name and delete the
    old, which **re-snapshots the gear** — and remembering a kit you are not currently
    wearing is the entire reason a loadout stores gear, so correcting a typo rewrote the
    loadout's contents. Now `POST /v1/party/loadouts/:name/rename` keeps what was stored,
    and **refuses a name already in use** rather than silently eating the other saved party.
  - **Overwriting a save, and renaming one, showed nothing.** The panel rebuilt on
    `loadouts.list.len()`, so the two edits that leave the count identical were exactly the
    two that never repainted. Keyed on the names now.
  - **Delete raced its own re-read.** `save_loadout` re-reads *inside* the write's callback
    (a race someone had already found and fixed, with the comment still there); `delete`
    fired the read alongside the DELETE, so a deleted row could stay on screen.
  - **The slot cursor never advanced**, so mustering four heroes was click-a-slot-then-a-
    class four times over, and clicking a class without picking a slot first silently
    overwrote whichever slot the cursor was left on. It advances and wraps now, so picking
    four classes in a row does the obvious thing.
  - The name field was a bare `Text` node with no caret, no focus ring and no placeholder —
    indistinguishable from a label until you happened to type into it. It says
    `type a name…` when empty.
- [x] **PT-2 — Save, name, and swap party loadouts in town.** Named compositions
  AND the gear they wore, saved and re-applied at the Drill Yard (whose placeholder
  had promised "build templates" all along). `party_loadouts` + HTTP CRUD +
  `POST /:name/apply`.
  - **The client never names gear — not on save, not on load.** Save captures the
    equipped set server-side from `get_gear`; load sends only a NAME and the server
    replays its own captured ids through `set_equipped`, which scopes every lookup to
    the owner and refuses broken or class-illegal pieces. A client that could name the
    gear could name gear it does not own and have it equipped on the next load.
  - **Load-time re-validation, not save-time trust.** A loadout is a promise made in
    the past: gear gets wrecked, sold and lost, and unlocks change. Anything that no
    longer qualifies is skipped and reported (`gear_missing`), so the worst case is an
    empty slot rather than a wrong one. Compositions are re-clamped the same way.
  - Rows are NOT part of a loadout yet — they persist per hero slot already, so
    folding them in is additive when `PT-1` wants it.

---

## Epic GR — Gear & items (permanent, ephemeral, consumable)

The stakes engine. Some gear is insured and persists; some is loot that always
burns on death/leave; some is single-use. See
[`interfaces/data-models/gear-item-models.md`](interfaces/data-models/gear-item-models.md)
(blue/red gear, durability, gems, consumables already sketched).

- [x] **GR-1 — Full equipment slot system.** Seven slots per hero — **Head, two Hands,
  Chest, Legs, two Accessory** — shipped as **six categories** with a per-category
  capacity, which is the same loadout in one fewer concept: `meld_proto::equipment::SLOTS`
  is `main_hand / off_hand / head / chest / legs / accessory`, and `category_capacity`
  gives `accessory` **2** (ACCESSORY_1/2) and everything else 1. One list, so "equip best",
  the client's category columns and the server's checks cannot disagree about what a hero
  wears.
  - Persistence is an **idempotent, additive** migration rather than a new table: the old
    three-category rows map forward in place (`weapon → main_hand`, `armor → chest`,
    `accessory` keeps its name), so no Vault breaks and re-running the migration matches
    nothing. Derivation reads the whole set (`equipped_gear_bonuses`, and
    `meld-run::party_fighters` through it); the equip flow SWAPS a full capacity-1 slot
    and only refuses a full multi-capacity category, where the player is genuinely choosing
    which ring comes off (`LC-4`).
- [x] **GR-2 — Durability & the wipe.** The stakes engine's other half: gear that
  wears out, and a wipe that costs you. Ties to the crafter repair economy (MS-1)
  and GDD §7 "Durability Sink."
  - **THE TAX IS PER HERO DEATH, NOT PER WIPE**, which is the change that made
    durability a repair sink instead of a death penalty. It was scoped to the run's
    terminal transition, and it chewed *every* hero's kit when it fired — so a party
    that lost a hero, won anyway, extracted and went home paid **nothing**, and a
    careful player never met the sink at all. Now a hero going down charges
    `max_durability × (1 - insured_death_decay)` on **that hero's own** equipped
    insured pieces, whatever the fight's outcome. A **wipe is no longer a case**: it
    is four heroes falling, so it arrives as four charges and the whole-player path
    is gone — keeping both would bill the same deaths twice.
  - **A fall is counted, not inferred.** `Fighter::falls` increments at the single Ko
    point inside the one damage funnel, so a hero **raised and killed again pays
    twice** (the erosion compounds) while a hero *already* down when a fight starts
    pays nothing for staying down, and a party that **flees** pays nothing at all —
    fleeing clears `alive` without anybody dying, which is exactly what an
    end-of-fight `hp == 0` read gets wrong in both directions. A blow landing on a
    body already on the floor is not a second fall either, or an all-enemy sweep
    would bill a corpse once per hit.
  - **The two deaths with no battle** — a sprung dungeon trap and the Force blast of
    a Shift (CANON §W2) — never pass through the engine, so they credit the same tax
    through the same write rather than growing a second rule.
  - **Already shipped, and the item's old "Remaining" list was simply stale:** the
    repair sink exists twice over (chits at `POST /v1/vault/gear/:id/repair`, the
    smith's heat at a forge, both bounded by `base_max_durability`); max-durability
    loss is the `base_max` / `max` pair; **breaking** is enforced at equip *and* in
    derivation (a piece at 0 contributes nothing); and the wipe rule is whole —
    backpack and pouches deleted, equipped **standard** gear destroyed outright,
    ephemeral burned on every way home, only insured coming back, since
    `bank_extraction` is the one path that banks.
  - **DURABILITY IS MEASURED IN DEATHS, AND EVERY PIECE HAS ITS OWN NUMBER.** The loss
    is flat POINTS (`durability_loss_per_fall`), not a fraction of current max — which
    is what makes `max_durability` mean "deaths left in it"
    (`ceil(durability / loss)`). A fraction could not express craftsmanship at all:
    every piece lasted the same number of falls and none of them ever actually reached
    zero. Durability is now rolled per drop
    (`gear_base_durability` ± `gear_durability_jitter`) at **~3 deaths on average**,
    spread 2–4, and **`of Masterwork`** — a new `Quality` affix class, the only one
    that changes nothing about a fight — lifts a piece to 4–6. Held by
    `a_piece_of_gear_survives_about_three_deaths_and_no_two_are_alike`, which asserts
    the mean, the spread and that masterwork buys whole deaths rather than rounding.
    Issued kit (the starter set, Requisition stock) stays deliberately uniform — it is
    the dullest gear in the game by design.
  - ⚠️ **The repair economy has not been re-checked against the new lifetime.** Three
    deaths per piece across a six-slot set is a far larger chit drain than the old
    ~28-wipe erosion, and `repair_chit_cost_per_point` was tuned against the latter.
    That is the intended direction — a sink that bites — but the *magnitude* wants a
    played dive, not arithmetic.
  - **THE PLAYER IS TOLD, ON THE CARD THEY ARE ALREADY READING.** `battle.ended`
    carries `gear_worn` — per fallen hero: name, falls, and points off each insured
    piece — on **every** outcome, since a hero that went down in a fight you won went
    down all the same. The after-action card gains a warning-coloured line under the
    haul ("Kestrel fell — kit worn -30 durability"), so the report is a balance sheet
    rather than a list of winnings; a clean win shows nothing, because a warning on
    every fight is a warning nobody reads. **A TPK gets it itemised on the death
    screen** with "Repair at the Forge before your next dive." — the wipe is where the
    bill is largest and the one a player cannot infer, since every hero paid at once.
    The **harness** prints it too (`— cost: Kestrel fell (-30 durability)`): the sink's
    bearability is the number this mechanic is tuned against, and a harness that cannot
    see the bill cannot measure it. `run.member_result.durability_loss_applied` was
    also made truthful — it is no longer a synonym for `died`, since an extraction
    after a hero fell reports `true`.
  - ⚠️ **The card reports the CHARGE, not what broke.** The loop holds only the
    aggregate gear bonus, never per-piece durability, so it can say "-30 each" but not
    "your greaves are scrap". Breakage still surfaces in the Vault. Closing that wants
    the DB write to report back up to the loop, which is a bigger wire than this
    earns.
  - Spec: CANON §D6 rewritten, `behaviors/run-lifecycle.md` Death flow gained "The
    durability tax is per HERO death, not per wipe". Held by `meld-battle`'s fall
    counter tests, `meld-db`'s `a_hero_falling_taxes_that_heros_gear_and_nobody_elses`,
    and `meld-server`'s `hero_fall_tax_tests` (the headline one being *a hero that
    fell pays even when the party wins*).
- [x] **GR-5 — Class-locked equipment & two-handed weapons.** Every equippable item
  declares a **family** (sword/shield/spear/staff/globe/gauntlet/dagger/parry_blade)
  and every class declares which families it may wear, so classes read as classes:
  Explorer sword+shield *or* two-handed spear, Resonant staff (2H), Psyker globe (2H),
  Phoenix Guard gauntlet+shield, Shifter dagger with **two** legal off-hands (second dagger
  or parrying blade). A **two-handed** weapon occupies `main_hand` and reserves
  `off_hand` (409 + offer-to-unequip, never a silent stat loss). Armor uses **weight
  classes** (heavy/medium/light/robe) with a per-class allowed *set* so most drops fit
  more than one hero, **plus rare class-exclusive signature pieces** that ignore the
  weight table and carry a class-flavored keyword affix (the armor arm of `AD-1`
  uniques). Enforced server-side at equip, in derivation, and at loot generation —
  never client-side (CANON §S).
  Design: [`proposals/gear-identity.md`](proposals/gear-identity.md) §1.
  - 🟡 *Landed:* the shared legality table (`meld_proto::equipment` — families, hands,
    weights, `check_equip` naming the rule that failed), `gear.family` /
    `gear.armor_weight` columns (additive; an item with no descriptor stays
    unrestricted, so no Vault breaks), the generator rolling a class-appropriate
    family/weight per drop — and **never rolling an off-hand for a two-handed class**
    (no dead drops) — plus the client tooltip line ("staff (two-handed)", "heavy
    armor"). Enforcement is authoritative in **derivation**
    (`equipped_gear_bonuses`): illegal gear grants nothing. Nouns that contradicted
    the families were fixed (Psyker Focus Rod → Psi-Orb, Resonant Ward Scepter → Ward
    Stave, Phoenix Guard Warhammer → Kinetic Gauntlet).
  - *Also shipped:* the equip **UX** — `GET /v1/heroes` returns each slot's class so the
    Equip tab knows the rules in town too; a row this hero's class cannot wear renders
    dim with the reason (`-- too heavy`, `-- cannot wield`) and a press does nothing,
    reading the same `meld_proto::equipment` table the server enforces so the UI can
    never disagree with it; and picking a two-handed weapon **puts the off-hand away for
    you** instead of returning a 409. Screenshot-verifiable via
    `MELD_INVENTORY_TAB=equip`.
  - **Signature pieces are authored, which was the last named gap.** Two ladders, not one:
    the 30-relic **class-signature** catalog (`class_signature_name`, gated behind
    `class_signature_min_tier` and rolled independently of rarity, so a signature can itself
    come up Legendary) and the `AD-1` **uniques**, three of which are class-exclusive ARMOR
    carrying a class-flavoured keyword affix — Fury's Yoke (chest), Hollow Crown (head, two
    extra Focus slots), Gutterstep (legs). A class-locked unique never lands on another
    class's drop, held by test.
  - **One deviation, on purpose:** a signature piece does **not** bypass `ArmorWeight` — it
    is class-*locked* and its weight is rolled class-appropriately, which reaches the same
    place (the piece is wearable by exactly the class it was authored for) without a second
    legality path for `check_equip` to disagree with. The stray-descriptor audit is a
    standing maintenance clause, not undone work.
- [x] **GR-7 — Persist a hero's class per slot.** Today the party is chosen per dive and
  gear equips to a *slot*, so in town the server cannot say what class hero 2 is — which
  is why `GR-5` can only enforce at derivation. Persist a class per hero row (the
  `heroes` table already holds name + `back_row`), so a hero becomes a character rather
  than a slot. Unlocks: equip-time legality (`GR-5`), saved loadouts (`PT-2`), and
  per-hero progression later. Party choice at dive time becomes *which* heroes you take.
  - *Shipped:* `heroes.class_key` (additive), written from the **resolved** party in
    `form_run` (so default mixed parties are recorded too) via `DbWrite::HeroClass` —
    the party you take down is the roster you come home with. `set_equipped` now
    refuses an illegal equip with the **rule that failed**
    (`EquipResult::ClassLocked(Legality)` → a `409` that says "cannot wield that kind of
    weapon" / "cannot wear armor that heavy" / "belongs to another class"), and
    `TwoHandedConflict` enforces both-hands-or-neither in either equip order. A hero with
    no recorded class is never locked out (derivation stays the backstop). The starter kit
    no longer hands a buckler to a two-handed class.
- [x] **GR-6 — "Red" becomes "Ephemeral" (and says so).** Rename `Insurance::Red` →
  **`Ephemeral`** and `Blue` → **`Insured`** on the wire (serde alias keeps old
  payloads parsing) and in every player-facing string; the Blue-Chest/Red-Chest
  *fiction* stays in CANON §G but stops being the label a player must decode. Every
  gear row shows the word plus a hover / press-and-hold tooltip — Ephemeral:
  "**Vanishes when the run ends** — win or lose." A player must never lose an item
  they didn't know was temporary. Unblocks `GR-3`.
  Design: [`proposals/gear-identity.md`](proposals/gear-identity.md) §2.
  - 🟡 *Landed:* the enum rename with `blue`/`red` serde aliases, `Insurance::label()`
    / `tooltip()` as the single source of player-facing copy, the API normalizing stored
    chest colours to `insured`/`ephemeral` on the wire, and the gear tooltip showing
    **Ephemeral — "Vanishes when the run ends - win or lose."** on its own amber line
    (an unparseable word reads as Ephemeral: wrongly believing an item is safe costs the
    player the item).
  - **The tally says it now.** `LootReport.gear` was `Vec<String>` — bare names — so the one
    surface that appears at the exact moment a player is deciding what to risk was the one
    surface that did not say the word. It carries `(name, Insurance)` off the wire (which
    had it all along and the client was throwing away), each row wears the tier in its own
    colour, and the full sentence is spelled out **once** under a haul that contains
    anything ephemeral rather than per row. The death screen and the flee status line report
    it too, because a hero falling now BURNS its ephemeral kit and that is the moment the
    word matters most.
  - **And a phone can finally read it.** The tooltip fired on `Interaction::Hovered`, which
    touch never reports — so on a phone there was no path to the sentence at all, for the
    one warning in the game a player cannot afford to miss. A **press-and-hold**
    (`GEAR_HOLD_SECS`, 0.3s) opens the same panel, anchored to the ROW rather than to a
    cursor (a finger is already covering the row) and flipped above it in the lower half of
    the screen so a list near the bottom does not open its detail off-screen. Hover still
    wins where both exist, and the two anchor differently on purpose.
  - One `insurance_color` for every surface that speaks a tier, so the amber that means
    "this burns" cannot drift between the tooltip, the tally and the death screen.
- [x] **GR-3 — Ephemeral items/gear.** `Insurance::Ephemeral` is the flag, and it is
  enforced on **every** way a dive can end rather than at one chokepoint —
  `db.burn_ephemeral_gear` fires from `DbWrite::Death` (a wipe takes it exactly as any
  other trip home would), from extraction, from **walking** into the city wedge, and from
  abandoning a run mid-dive. It is the strongest gear in the game *because* it can never be
  banked; surviving extraction would make it merely the best loot.
  - The rule is spoken where a player would otherwise be surprised by it: a Forge reroll on
    an ephemeral piece is **refused with the reason** ("Ephemeral gear burns when you reach
    the city — a reroll would burn with it") rather than sold and then burned.
  - The word itself is `GR-6`, which is still open: the tooltip says Ephemeral, the loot
    report does not.
- [x] **GR-4 — Consumable potions that do more than heal.** Six potions
  (`meld_proto::consumables`), each reusing a state the ATB engine already models so a
  potion is content rather than new machinery: **Bloom Salve** (part heal), **Elixir**
  (full heal), **Bulwark Tonic** (Barrier — drink *before* the blow), **Mending Draught**
  (Regen), **Ghostdust** (Evasion), **Fury Philtre** (banked Adrenaline; inert on any
  class without it, exactly like the matching affix). Magnitudes are `[consumable]`
  `[TUNABLE]`s. `resolve_item` reads the registry instead of treating every item as a
  heal, and an unknown item id still heals so an older client is never stranded.
  - *Inventory half done too:* consumption was already server-side (an Item action is
    checked against the run backpack and spends one, `battle_item`), but the client's
    Items page was a hardcoded `Salve`/`Elixir` pair — and **`salve` was not a real item
    kind**, so that row could only ever answer "Out of salve". The page is now built from
    the run backpack: only potions the party carries, with counts ("Bloom Salve x3"), and
    a `(no potions)` row when empty, so it can never offer what the server will refuse.
    The starting kit and the consumable/material split now use registry keys instead of
    string literals, so a new potion is never mistaken for a crafting material.
- [x] **GR-8 — Loot that actually drops.** Two faucets were plumbed but shut, so a dive
  produced almost nothing you had not paid for — the bug in Epic ①'s "every dive should
  produce something exciting" was not that drops were *flat*, it was that there were
  none.
  - *Gear was gated above where anyone plays.* `roll_creature_loot` refused gear below
    `red_chest_floor_distance` = 300, but the 8-area chain's deep portal sits at
    `d ≈ 342–384` — two tunables set independently and never checked against each other.
    Measured: **0 gear in 2000 kills at every depth up to d=299**, 34% from d=300, i.e.
    the chase existed only in the stretch you cross on the way out, and dungeon chests
    inherited the same gate. The hard cutoff is now a **ramp** (`[loot]
    gear_ramp_start_distance` = 40, `gear_ramp_start_mult` = 0.15): 5% at d=40 climbing
    to the full 35% at d=300. CANON §B's intent is preserved — deep is still where the
    gear game lives — and the ramp reaches exactly 1.0 at the floor, so every deep drop
    rate is untouched (held by test).
  - *Potions had no drop path at all.* Every one of the eleven was shop- or craft-only:
    after the starting 3 salves + 1 elixir, a dive yielded no consumable it had not
    bought or brewed. A kill or a chest now also drops one at `[loot]
    potion_drop_chance` = 0.18, from the pool whose own `ConsumableDef::tier` is at or
    below `tier(d)` — the hub ring gives the Apothecary basics, the deep bands open the
    trophy line, so the drop softens the K3 sink without replacing it. The pool is
    derived from the registry (a new potion joins by existing) and excludes Revive and
    Experience, which already have their own faucets and would otherwise double-roll.
  - The potion draw takes its **own RNG sub-stream**: a draw from the shared one would
    have shifted every gear/rarity/affix roll above it. A test turns potions off and
    asserts the rest of the loot is byte-identical.
  - **Remains:** `class_emblem_drops` is `vec![]` at all three call sites — a wire field
    nothing has ever filled. Gatekeeper emblems belong to `FS-4`/`MP-1`.
- [x] **GR-9 — Two containers: the Party Inventory and the hero pouches.** A hero can
  only use what **that hero** is carrying in a fight. Everything found lands in the
  shared **Party Inventory**, which is **unbounded** — a slot cap punishes finding
  things, which is the opposite of what loot is for. Each hero has a capped **pouch**,
  and moving items between the two is an overworld action, both directions
  (`run.move_item`). The scarcity is **reach**, not capacity: the pouch cap is what
  turns "who is carrying the heals" into a decision you make before the fight.
  - *What was there before:* `backpack_slots` (40) and `hero_pouch_slots` (10) summed
    into ONE flat number over ONE `Vec`, so the "pouch per hero" was capacity arithmetic
    rather than a container — nothing tracked which hero carried what, and both the
    client menu and the server's battle Item action read the whole pile. The two-tier
    model existed only in the comment beside the two tunables.
  - `PlayerRun::pouches` is now a real per-hero container, `run.pouches` rides the wire
    as a whole snapshot (small and bounded, so cheaper than reconciling deltas), and the
    battle Item action is checked and spent against `pouch_qty`/`spend_from_pouch` for
    the **acting** hero — resolved from `player_combatants`' party-slot order. The
    acting hero's pouch pays even when the potion targets an ally.
  - `backpack_slots` is **gone** rather than left dead: a tunable claiming to cap a
    container nothing caps is the same class of bug as `GR-8`'s gear floor.
  - **Death takes both**, by the same rule — a pouch is not a safe-deposit box, so no
    arrangement of your items survives a wipe, and `lost` reports them together. The
    flee toll and a creature's steal reach pouches too (the steal tries a hero *first*,
    since that is where the potions now live); `move_item` mints real `item_id`s because
    the flee roll is keyed on them and blank ids would share one roll. A flee reports the
    two halves **separately** — `backpack_update` removals for the inventory, a fresh
    `run.pouches` for the rest — since a pouch loss announced against the shared
    inventory would decrement a bag stack the client's mirror really does hold.
  - *Field use stays generous:* out of combat **either** container is in reach, spending
    the drinker's own copy first, so a potion you already handed out is never stranded.
    The starting kit is dealt into pouches round-robin (balance's totals spent, not
    multiplied per hero) so the first fight needs no transfer ritual; Town Portals stay
    in the inventory, since extraction is a menu action.
  - *Client:* the menu's column is **Party Inventory**, listing the shared stock plus
    every hero's pouch (`3/10`, tap to take back); picking an item opens **GIVE TO** and,
    for a field-usable one, **DRINK NOW**. Staging is no longer gated on
    `usable_in_field` — that gate made the fight-only potions, the exact ones that need a
    pouch, the ones you could not put in one. The battle Items page reads
    `held_potions(backpack, active_slot)`.
- [ ] **GR-4b — Consumable healing items (legacy line).** Field/battle-usable heal items that are
  **consumed on use** (decrement + destroy at zero). Wire into the existing async
  battle-injection path (GDD §6; [`behaviors/async-interaction.md`](behaviors/async-interaction.md))
  and direct self-use. Stackable in the backpack; add `[TUNABLE]` heal amounts.
  - Battle use ships (finite, inventory-backed; `qa/tests/potions_are_finite.rs`).
  - **Field use ships** — `run.use_item { item_kind, hero_slot }` heals / full-heals /
    revives / pours an Insight Mote out of combat, from the menu's Items column.
    Effects that only exist inside a fight (Barrier/Regen/Evasion/Adrenaline) are
    refused, and a potion that would change nothing is refused rather than consumed
    (`qa/tests/field_item.rs`).
  - Still open: the **async battle-injection** path (a teammate posting an item into
    someone else's fight) — that is what keeps this box unticked.

---

## Epic SV — Persistence & the Safety Deposit Box

- [ ] **SV-1 — Safety Deposit Box (persistent stash) in Last City.** A guaranteed-
  persistent storage in town, separate from what you carry into the maze, so
  paying/committed players never lose gear they chose *not* to risk. New persistent
  container model + deposit/withdraw HTTP + a Last City district UI (Vault-Deep
  annex). Interacts with GR-2/GR-3: only what's in the box or extracted survives a
  wipe; anything carried in and not extracted is at risk.

---

## Epic CL — Classes

- [ ] **PG-1 — Progression foundation: a ladder that reaches 255, and dead heroes earn
  nothing.** Design: [`proposals/progression-and-unlocks.md`](proposals/progression-and-unlocks.md).
  - *Shipped:* the level curve **is its design statement** — level L takes
    `fights_per_level_base` fights against a same-level encounter plus one more every
    `fights_per_level_ramp` levels, with the XP number **derived** from the encounter
    tables rather than tuned separately, so creature XP and the ladder cannot drift apart.
    Two earlier shapes are retired: doubling every level made the 255 cap unreachable by
    construction, and `L + 1` charged 54 at-level fights for the level-10 second party
    slot — most of a first session spent in the game's least interesting configuration. XP stays
    **dive-scoped** (depth is the meta-progression: a deeper hub starts a run at a higher
    `base_run_level`). **A level-up raises nobody** — it tops up the living, and the fallen
    come back on a **Waking Salt**; the world also sprinkles **Insight Motes** (bankable
    XP). `[runs] max_hero_level = 255`.
  - *Also shipped:* **per-hero levels inside the run** — each hero climbs its own ladder
    from `base_run_level`, so the hero doing the killing is the one that gets stronger, and
    **a fallen hero earns nothing**; the player's headline level follows their best hero.
    `PlayerRun::heroes_at_level` is what the slot rules will count. And the one thing that
    *does* persist: **`class_bests`**, the best level ever reached per class — monotonic, so
    a shallow dive never lowers a record earned deep.
  - *Also shipped:* the **undead rite** — the encounter the Phoenix Guard unlock will
    hang off. Bosses now have a **lineage of their own** (`abilities::boss_faction`:
    Choirmother/Hollowbishop/Miredrowned/Sepulcher are *undead*; Ironmaw/Rustfang/
    Gloamhound/Weeping Colossus/Pyrewarden are *constructs*) instead of inheriting the
    faction of whatever creature they were promoted from. Past tier 4 a spawn can become
    an **undead boss with four undead minions** (`[encounters] undead_rite_*`) — a pack
    with a champion at its head, harder than an Elite and short of a Gatekeeper, and
    fenced off so no ordinary pack merges into it. Every boss also gained a **deep-gated
    ability** (level 45+) and a **palette band** that darkens with the level it is met at
    (`boss_palette_band` → `boss_band:<n>` on the wire → the client's material tint), so
    the same named boss escalates in both kit and look.
  - *Also shipped:* **Iron Hull → Phoenix Guard.** The Order of the Phoenix Guard
    walks out of fires nothing else survives, which is why the class is earned by
    surviving the undead rite. Key is `phoenix_guard` everywhere (wire, balance,
    sprites); `iron_hull` stays a serde alias so heroes persisted under the old key
    keep their class rather than silently falling back.
  - *Also shipped:* the **unlock system** (`CL-1`). `meld_proto::unlocks` is the
    registry both sides read — eight unlocks, each carrying its trigger, the line a
    locked party-builder row shows, and the line its banner shows. A new account
    starts with ONE slot and the Explorer; slots open at 1×L10 / 2×L20 / 3×L30
    (counted *simultaneously* in a dive), and the four earned classes each wait on
    the slot that seats them. `WorldEffect::Milestone` reports the fact, the Router
    grants it against the session's in-memory set (so a milestone fired every tick
    still only grants once), `DbWrite::Unlocks` persists it off the tick, and
    `run.enter_maze` CLAMPS a requested party to what the account owns rather than
    rejecting it. Client: a `run.unlocked` banner in the house style and a "Still to
    earn" block on the party screen.
  - *Also shipped:* **one menu look** — `meld_client::glass`, the single definition
    of the frosted-glass menu surface (fill, edge, radius, scrim, selected/hover),
    replacing sixteen hand-rolled panel colours across five files. Every menu now
    imports it: inventory/equip/status, the battle command cross, the level-up
    screen, the unlock banner, the city title + Apothecary shelf, Join and Lobby,
    and the overworld HUD. Selection is one gold wash everywhere.
  - *Also shipped:* **the ability ladder + tooltips, and the faction canon behind
    them.** [`docs/lore/factions.md`](lore/factions.md) is now the source of truth for
    the nine orders and their six-rank ladders; every order gates its senior ranks at
    character level **5 / 9 / 13 / 17**, and that IS the ability ladder — an ability
    arrives as a promotion. `meld_proto::skills` became a real registry (key, name,
    class, unlock, **rank**, **description**), so the server's gate, the battle menu's
    rows *and tooltips*, and the party screen's per-hero ladder are one definition
    instead of four hand-maintained lists.
  - *Also shipped:* **the Hunter, reintroduced** — the guild whose mission ("disposal
    of dangerous non-civilian creatures", "adrenaline junkies") is the game's core
    loop, so it carries the martial Adrenaline kit. Unlocked by **extracting** (the
    hall pays on evidence, not stories). The **Explorer** keeps the starting slot and
    gains its own order-true kit: tempo and stability (Trailblaze → Field Dressing →
    Read the Ground → Stable Ground → Safe Passage → **A World Known**, which fills every
    ally's gauge).
  - *Also shipped:* the **Phoenix Guard's anti-undead kit** — Silvered Strike, Rite of
    Rest, Holy Censure, Purging Light, Unbroken Vigil (party Barrier), Eradication (an
    execute) — plus a standing `phoenix_guard_undead_mult` against the risen, which is
    what makes it a counter rather than a re-skin. Its old kinetic kit is **reserved
    for the Order of the Iron Hull**, a future monk class; `iron_hull` is no longer a
    deserialization alias, so that class can claim its own key.
  - *Also shipped:* **the three-column menu** (`menu.rs`) — a Dragon-Quest-remake
    cascade. Column one is the nav (*Items / Materials / Party / Map*); choosing one
    opens column two to its right; from Party, a hero's **Equipment** or
    **Abilities** button opens column three. The nav never leaves, so Back steps out
    one column at a time. Party shows HP, the class's own resource (this ATB
    adaptation has no MP), EXP and stats, with the formation toggle on the hero's own
    cell. **The org rank rides beside the class name** — `Explorer - Pioneer` — scaled
    from the lore's D&D levels (cap 20) to ours (cap 255): ranks at 1/25/65/115/165/215.
  - *Also shipped:* **unlock hints removed everywhere.** No locked ability rows, no
    "reach level N", no trigger text — the Abilities pane lists only what a hero has.
    Discovery is the fun.
  - *Also shipped:* **abilities spread to ~100** on square-number levels (1, 4, 9,
    16, 25, 36…), which on the `L + 1` fights-per-level curve makes each new ability
    cost a step up in commitment rather than an ever-flatter trickle.
  - *Also shipped:* **the crafters' overworld ladder (MS-1's second half).** Every other
    class earns an overworld perk that scales with run level; the two PROFESSION classes —
    the pair whose whole identity is what they do between fights — earned nothing for
    walking around. Smithwright: *Prospector's Eye*, *Efficient Setup*, *Travelling Forge*,
    *The Long Shift*. Keeper: *Forager's Path*, *Green Thumb*, *Rooted Ground*, *The Whole
    Vein*. Each reads only its own trade's materials (`ore` vs `reagent`, off the material
    registry) and is force-included in that player's snapshot rather than widening the
    shared interest cull. `compute_perks` became a free function so the whole system is
    finally unit-tested, and `no_class_walks_the_overworld_with_nothing` reads the class
    list off the registry — the two missing classes were missing for a release.
  - *Also shipped:* **every party-wide capstone is a once-a-fight call.** Eternal Bloom,
    Phoenix Ascendant, Anvil Chorus, The Great Work, World Tree and Hallowed Ground join
    Now, The World Entire, Iron Lung, Pin the Prey, Grand Larceny and Second Life.
    `a_party_wide_capstone_is_a_once_a_fight_call` checks the RULE rather than the list —
    a class's deepest rung, if it covers the whole party or every enemy, must be gated
    (Psyker Foci excepted: a Focus is held, and its limit is the slot).
  - *Also shipped:* **an encounter is a POOL divided among the heroes still STANDING.**
    The last survivor of a bad fight banks the whole thing — risk against reward, since
    the party-assembly loop iterates the full ROSTER, so that survivor still meets a
    four-hero encounter alone (`a_fight_is_scoped_to_the_roster_even_when_only_one_hero_is_left`
    pins the pairing: scale encounters to the living later and the risk half silently
    disappears). `award_hero_xp` takes `shares` separately from `party_size` — they were
    one argument (`party_size.max(slot + 1)`), so a lone survivor in slot 3 still divided
    by four and three-quarters of the pool evaporated. That separation also retired the
    pre-multiply hack at the mote sites.
  - *Also shipped:* **the split is visible, and `pacing_arc` measures it.** Every
    `HeroView` reported one shared run-level `xp`/`xp_to_next`, so four heroes sharing a
    pool showed the identical number a lone hero did — the test's own header had recorded
    that as "all four sizes banked the same 124 XP" and concluded the split could not be
    seen from inside the game. Each hero now carries its own banked XP and its own bar.
    The test had two further faults only that exposed: it read `xp`, which is the
    REMAINDER after a level-up spends its cost (a solo dive that banked 185 reported 61),
    and it asserted XP *per fight*, which is not a claim the balance makes — an encounter
    pays `encounter_party_scale` BEFORE the split, so a full party's per-hero share is
    ~1.1x a lone hero's. The cost of fielding four is TIME, and that is measured now:
    **4.83 / 1.85 / 1.63 / 1.30 XP per second** at one to four heroes, a monotone decline.
    ⚠️ **Void from CR-14 on**: with scaling retired the rate is flat across party size, not
    declining, and those figures were all taken against scaled encounters.
  - *Also shipped:* **one stack ceiling, and Regen finally decays.** `regen +=`
    accumulated without limit and never faded — the only lasting effect in the game with
    neither decay nor expiry — so turns spent on it bought permanent, ever-growing party
    sustain (measured: 5 stacks healing 150 HP a turn, forever). Regen now sheds
    `regen_decay_fraction` a turn like the Barrier beside it, and **every** lasting effect
    (Regen, Barrier, Evasion, the fight-long attack buff, and the consumables that grant
    them) answers to `[battle] max_effect_stacks` = 5, refused past the ceiling rather than
    silently wasted. All of it routes through four `grant_*` helpers so a call site cannot
    add a stack nobody counted.
  - *Also shipped:* **the flat-magnitude fault.** Some grants were fractions of max HP and
    scaled with level; others were flat points and did not. A hero runs 40 max HP / 12 atk
    at level 1 to ~535 / ~309 at 100, so the flat ones decayed to nothing: the Keeper's
    World Tree restored **4.9%** of a hero where the Resonant's Eternal Bloom restored
    **85%** — the Keeper stopped being a healer around level 30 — and the Smithwright's
    `+4 atk` Tempering Blow went from +33% to +1.6%. Barrier decay was flat too, so a deep
    hero's Barrier outlasted the fight. Every one is now a fraction of the recipient
    (`Battle::scaled_to` / `grant_regen`), and **the Resonant is the best healer by rule** —
    `the_healer_is_the_best_healer` holds both crafters' numbers under the healer's.
  - *Also shipped:* **round rungs.** `skills::RUNGS` = 1 / 5 / 10 / 20 / 35 / 50 / 75 / 100 /
    150 / 200 / 255, replacing squares — a player counting to their next ability counts in
    tens, and 49 became a legible **50**. `ladder_top` is 255 for a caster, 100 for the rest,
    so the casters genuinely learn most: Psyker **Event Horizon** and Resonant **Second
    Life** land at 255.
  - *Also shipped:* **once-a-fight calls, spent centrally.** A martial class's repeatable
    rows stop improving at 50 and gear carries it from there; what it learns after is one
    dramatic call per fight — Hunter **Pin the Prey** (the pack snared at once) and Shifter
    **Grand Larceny** (a Mug against every enemy, every pocket picked), plus Iron Lung and
    The World Entire. `resolve_skill` marks them spent on any successful resolve rather than
    each arm pushing its own key, which was a list an ability could fall off and be infinite.
  - *Also shipped:* **every class learns at 50 and at 100.** Five of the eight stopped
    at 25 or 36 — the Hunter, Shifter, Phoenix Guard, Smithwright and Keeper all ran
    out of ladder while the level cap is 255 — so levelling stopped paying for most of
    the roster. Thirteen new abilities close it: Explorer **The World Entire**;
    Hunter **Iron Lung** / **Apex Predator** / **Pin the Prey**; Shifter **Assassinate** /
    **Grand Larceny**; Phoenix Guard **Hallowed Ground** / **Phoenix Ascendant**;
    Smithwright **Anvil Chorus** / **The Great Work**; Keeper **Thorn Grove** /
    **World Tree**; Psyker **Event Horizon**; Resonant **Second Life**.
  - *Also shipped:* **archetype now governs menu WIDTH, not ladder depth.** The Dragon
    Quest lesson it encoded — a martial class's late game is its weapon, not a longer
    menu — survives in *how* a class reaches the top: martial (Hunter, Shifter) gets
    there through `upgrades`, so Frenzy becomes Apex Predator and the menu stays four
    rows; hybrid may field 8, caster 10. `menu_width` replaces `ladder_ceiling`, and
    tests hold both halves: every class learns at 49 and 100, and no class outgrows its
    width. "More abilities" still cannot quietly become "ten each".
  - *Also shipped:* **the registry owns targeting and routing.** `SkillDef.target`
    (Enemy / Ally / Caster / AllEnemies / Party) replaced two hand-written lists that
    had both gone stale against it: the engine's per-class dispatch in `resolve_skill`,
    where an unlisted key fell through every arm and came back "unknown skill" — a row
    in the menu that cost a turn and did nothing — and the client's `order_side`, which
    still named the Iron Hull's `root` / `toll_of_the_deep`, so the Phoenix Guard's
    self-cast Rite of Rest and all-enemy Purging Light both asked the player to aim at
    one creature. Tests: every registered ability resolves, and prose and targeting
    agree.
  - *Also shipped:* the **Resonant's full caster ladder** — Mend All (16), Sanctuary
    (25), Revitalize (36), Lifewell (49), Bloodbond (64), Martyr (81) and Eternal
    Bloom (100). Seven abilities of one shape (heal / Regen / Barrier, on one ally or
    all, paid out of the healer's own HP), so they resolve from a table rather than
    seven near-identical engine arms.
  - *Also shipped:* **upgrade chains** — how a martial class progresses without its
    menu growing. `SkillDef.upgrades` marks an ability as REPLACING an earlier one, and
    `skills_for_class_at` drops anything superseded, so a Shifter with **Mug** no
    longer carries **Steal**: the row improved rather than multiplied. Shifter
    Steal (4) → Mug (25, the same theft with a hit on the way past); Hunter
    Power Strike (1) → Crushing Blow (16) and Snare (9) → Pin the Prey (25). Tests
    hold the invariants: an upgrade unlocks later than what it replaces, belongs to the
    same class, hits harder, and the menu's row count does not change.
  - ⚠️ **The deep ladder is authored ahead of what is reachable, on purpose.** XP is
    dive-scoped, and `departure_hub_distance` is hard-coded to the Center Hub in
    `game.rs`, so `base_run_level` is always 1 and every hero starts every dive at
    level 1. On the `L + 1` fights-per-level curve that puts level 16 at ~152 fights
    *in one dive* and level 100 out of reach entirely. **Deeper departure hubs are the
    unblocker** (a hub at distance D starts every hero at `1 + 0.078 × D`), and they
    are a later feature. The persistence they need is already in place: `class_bests`
    holds the best level ever reached per class and the Vanguard board holds the
    deepest distance banked. Until hubs land, the ladder past ~16 is content waiting
    on a system — not a mis-tuned curve to be rescaled.
  - *Also shipped:* **the Psyker's manifestation ladder to 100**, taken from the
    canonical class doc and scaled off its D&D tiers: **Kinetic Wave** (25, grinds the
    whole line), **Thermal Flux** (36, fire-typed so elemental profiles decide),
    **Matter Dissolution** (49, damage *and* permanent armour corrosion), **Phase
    Shift** (64, Evasion it keeps topping up), **Dominate Mind** (81, takes the turn
    outright rather than slowing it) and **Reality Collapse** (100, the line, harder,
    armour irrelevant). Focus slots now grow 2 → 5 across the same span. The client's
    hand-kept four-entry manifest list is gone — every surface reads the registry, so
    it cannot silently stop offering what the engine learned to resolve.
  - *Also shipped:* **the aspect chains are finished.** Seven aspects across six
    manifestations — Gravity Well's Pressure → Gravity → Anchor, plus **Shield** (Kinetic
    Aegis: the Barrier covers the whole party), **Acceleration** (Temporal Anchor: fills an
    ALLY's gauge — the only Focus in the kit that helps someone, and the reason an aspect
    inherits its parent's target only when it lands on the same side), **Freeze** (Thermal
    Flux: slows, and pins anything already slowed), **Brittle** (Matter Dissolution: strips
    every elemental resistance permanently) and **Blackout** (Dominate Mind: it cannot dodge
    at all — checked before the roll, because "cannot dodge" that still rolls is a promise
    the engine breaks one time in twenty).
  - *Balance pass on the above, and it found four things.* **Blackout was dead code** — it
    read as "the target cannot dodge", but `Fighter::dodge` is only ever set for heroes and
    no creature ability grants Evasion, so it took away something no creature had. A blinded
    creature's own blows go wide instead, which is what this engine can express. **Brittle
    was stronger than its source** (all resistances at once vs the doc's one) and now takes
    the strongest one per turn. **Shield reached other players' heroes** in co-op, a property
    the game reserves to set bonuses; it is scoped to its caster's own party, and
    `the_smithwright_is_the_best_party_warder` now guards that axis the way
    `the_healer_is_the_best_healer` guards the other. And **`cap_role_hunters`** holds an
    encounter to one role-hunter: measured, a capped pack puts 20% of its damage on the
    healer where an uncapped one put 100%.
  - **Remains from the Psyker doc:** Psi Points as a real cost, and the Psychic Strain save
    that threatens a Focus when the Psyker is hit. The doc's REACTION aspects (Dampen,
    Static, Vent, Flicker, Rewind) and POSITIONAL ones (Push, Pull, Warp) are deliberately
    **not** built: this engine has no reactions and no battlefield positions, so they would
    have to be reinvented as something else wearing the name.
  - *Also shipped:* **the overworld perk swap** (`CL-2`) — each perk now sits with the
    class whose fantasy it is. The **minimap** moved to the **Explorer** ("a world
    known" — the order that maps the world carries the map). The **predator's eye**
    (mob level → HP → battle ATB reveal) moved to the **Hunter**, whose entire trade is
    sizing up prey. The **Shifter** got Shift-sense instead: it reveals **dungeon
    entrances** within its own radius (plotted on the minimap in the Runner's colour,
    limited by the Runner's sense rather than the map's reach) and, from level 2, reads
    an item's **permanence** before it is picked up — "check the weight".
  - *Also shipped:* **the Shifter actually steals.** Steal/Mug reported only tempo
    before; the engine now raises `Event::Pilfered` — the mirror of the `Stolen` event a
    creature raises when it robs a hero — and the server settles it: chits scaled off
    the creature's tier (a deep theft is worth the trip) plus a rolled chance at the
    biome's combat material. The engine stays pure: it reports that a pocket was
    picked and never learns what was in it. `submit` drains a small pending-events
    buffer so a resolver deep in the call tree can report a fact without threading a
    return value through every signature.
  - **Remains (Shifter):** the world-space entrance beacon and the in-world
    permanence tell. The perk rides the wire and gates the minimap; the extra
    presentation is client rendering, not a rule.
- [x] **PT-4 — the pacing arc: solo is quick, a full party is long.** Two levers, one
  intent. **Encounter XP is now SPLIT across the party** (`xp_split_across_party`)
  rather than paid to every hero in full — a lone hero absorbs the whole lesson, four
  share it. And **creatures scale with the size of the party facing them**
  (`encounter_party_scale = [1.0, 1.9, 3.0, 4.4]`), superlinearly: four heroes bring
  ~4x the damage, so a flat encounter would make a full party's fights the *shortest*
  in the game. Together they give the intended arc — the solo era levels fast on short
  fights (which is the tutorial), and by the time four slots are unlocked the runs are
  long. Indexed to the same progression the player feels, since slots open at 1 hero
  L10 / 2 at L20 / 3 at L30.
  - ⚠️ **HALF OF THIS IS SUPERSEDED BY CR-14.** `encounter_party_scale` is retired: a
    creature is fixed by its level and nothing reads the party size. The XP split
    stays and is what makes the flat encounter honest — a fixed pool over a
    proportionally shorter fight is the same XP per second at every party size. The
    arc now runs the other way: **a full party's fights are the SHORT ones**, and what
    mustering buys is survival rather than speed. Every measured figure below (per-fight
    seconds, XP per second) was taken against scaled encounters and is void.
  - *Measured, not assumed:* a Gravity Well **cannot** be triple-stacked — the cap is
    2, per the class doc. At realistic level/distance pairs a single stack kills an
    ordinary creature in 5 turns at level 1, 2 by level 10, and 1 by level 25; a
    double stack roughly halves that. The Psyker outscaling creatures is the same
    hero-power-vs-distance divergence noted above, not a stacking bug.
  - *Played, not calculated:* `qa/tests/pacing_arc.rs` drives a real bot through a real
    dive at one, two, three and four heroes and asserts the arc holds — every size can
    win, the lone hero levels faster per fight, and the full party's fights run longer.
    The arithmetic behind these two levers was right and the game was still unplayable
    once (creature attack was scaled by party size and wiped level-1 parties), so the
    numbers get checked by playing them.
- [x] **PG-2 — RETIRED: the authored deep hubs are deprecated, superseded by `BD-5`.** The
  six authored rows (d500 … d3250) and the `vanguard` "have you been there" gate are gone;
  `meld_proto::hubs` keeps the **Center Hub** as the one unloseable floor and
  `start_level(distance)`, which is the whole load-bearing part. A **player-built forward
  town** supplies the distance instead. Three reasons, in order of weight:
  - **The gate becomes physical.** An authored hub was scenery that appeared once you
    qualified, so qualification needed a server-owned all-time distance record. You cannot
    raise a town where you cannot stand — the structure *is* the proof, and a bookkeeping
    mechanism becomes a consequence.
  - **The ladder becomes a loop.** An unlocked hub was permanent and free. A town is
    HP-bearing, Shift-exposed and siege-able (`BD-2`/`BD-3`), so a deep departure point is
    permanence you keep paying for — and an anchor beside it finally means something.
  - **The authored top rung required what it was meant to grant.** Measured: d3200 ground
    demands ~level 251 to survive four basic hits from a *standard* creature (a level-100
    hero takes 1.4), and levels are dive-scoped — so the d3250 hub could only ever be
    unlocked by a party that had already walked to d3250 at level 1. The supply curve
    (`1 + 0.078d`, linear) does stay above the terrain's demand (quadratic) at every old
    rung, crossing at **d~3350** — which is the real reason ~d3250 is the structural end of
    the game — but nothing could climb it from the bottom.
  - **What is still unbuilt is now `BD-5`'s**, and the blockers are unchanged:
    spawn-at-distance, frontier generation around that distance, and extraction (the deep
    portal, the west-return border) still assuming d0 is the start.
- [ ] ~~**PG-2 (original scoping, kept for the rationale)**~~ `base_run_level(distance)`
  has always existed and is tested; `departure_hub_distance` is hard-coded to `0` in
  `game.rs`, so every hero starts every dive at level 1 and everything above roughly level
  16 — which is now most of the game's abilities — is authored ahead of what any player can
  reach (see `PG-1`'s ⚠️ note). A hub at distance D starts every hero at
  `1 + 0.078 × D`. This is the unblocker, and it is small, because every part already
  exists.
  - **A hub is somewhere you have BEEN.** Not a purchase and not a trigger: the gate is
    your own deepest recorded distance. The record is already server-owned and already
    written off **validated movement** — the `vanguard` table (`P1-1`), which cannot be
    client-submitted. Read the **all-time** max across seasons, never the live season: a
    season reset must not revoke a hub you demonstrably reached.
  - **Build it as a LOOKUP, not a hub entity.** The run reads one integer. Server-owned
    hubs are rows in "what is the deepest departure point available to this account";
    when `BD-5` lands, a player's forward town becomes another row and nothing is
    rewritten. Do **not** give a hub its own placement/ownership/lifecycle model — that
    is the `Structure` primitive, and `BD-2`'s discipline is explicit (*one primitive,
    many functions — do not build towns, anchors, portals, camps as separate systems*).
  - ⚠️ **HELD OFF.** The registry, the all-time distance read and the "have you been there"
    gate all exist and are tested, but `form_run` ignores them and the chooser is gone: it
    was **half-wired**, because `add_avatar` spawns every dive at the ORIGIN regardless, so
    departing from a deep hub handed out a level-40 party in the tutorial ring — a
    level-select with fiction on it. Finishing it needs spawn-at-distance *and* frontier
    generation around that distance, and extraction (the deep portal, the west-return
    border) still assumes d0 is the start. It may also not be needed: the end-world depth is
    about an hour away on foot, so the ladder it was meant to unblock may not need
    unblocking. Left inert rather than half-live.
  - *Built and inert:* `meld_proto::hubs` (seven hubs, d0 → d3250), `deepest_distance_ever` reading
    `MAX(max_distance)` across every season, `run.enter_maze { hub }`, and `[H]` at the
    Threshold cycling only the hubs you have stood on. `game.rs`'s hard-coded `0` is gone.
    **Clamped, never rejected** — the same shape as `party` being clamped to owned classes:
    a client naming a hub it has not earned gets the deepest one it has, so a stale client
    still gets a dive. No new persistence: the `vanguard` table was already the record.
    The chooser needs a starting level to display and the client has no `balance.toml`, so
    `hubs::start_level` carries the formula — checked against the real `base_run_level` at
    every hub by `the_hub_chooser_agrees_with_the_real_curve`, because a copied formula is
    a formula that drifts.
  - **The end of the game sits at d≈3250** by the LEVEL curve: `base_run_level` reaches
    the `max_hero_level` cap of **255** at **d3256**, where `mlevel(d) = 260` — creature
    level matched to the hero ceiling. Past there a deeper hub buys nothing while creatures
    scale forever.
  - ⚠️ **The "combat ratios hold the whole way out" claim that used to sit here was wrong.**
    It used `stat_mult = (1+d/500)^1.25` from AGENTS.md, which was stale in three ways: the
    real attack exponent is **2.0**, defence is **0.7**, and creature HP is a separate
    LINEAR curve (`1 + 5.4 × tier`). At d3200 that is 55x attack and **171x HP**, not the
    12x the old formula gave. What actually holds is narrower and more interesting: for a
    **hub-matched** party the fight LENGTH stays flat (~15 rounds per ordinary creature from
    d200 to d3200) while durability erodes gracefully (18 hits-to-drop at d200 → 3.5 at
    d3200). For a party that walked or fought out **without** hubs it does not hold at all —
    ~37 rounds per creature and 1.2 hits-to-drop at d3200. **The deep world is tuned for
    hub-fed parties.** That is the real argument for hubs, and it is why the end fight is
    authored with absolute stats instead of a multiple of its surroundings.
  - **Build order, and why the player-built version is not this item.** `BD-5`'s forward
    town *sustains* Run Level — it is a second **source** for the same integer, not a
    different system. But it is the sixth link in its own chain and gated behind the two
    largest deferred epics:
    `SC-3` (world persistence — *a town that dies at instance-close is pointless*; PR-a
    and PR-b landed, the `WorldActor`-as-its-own-task boundary, multi-world, hub handoff
    and Postgres hibernation remain) → `CR-4` (the sim budget `BD-0` must fit inside with
    no new budget) → `BD-1` (wood/stone) → `BD-2` + `BD-9` (the `Structure` primitive and
    builder mode, built together) → `BD-4` (creatures siege structures, extends `CR-2`) →
    **`BD-5`** (towns, and the forward-town Run Level rule) → `BD-7` (persistence wiring)
    → `BD-11` (NPC garrisons, so a hub survives its owner being offline) → `SOC` (guild
    ownership). Ship `PG-2` server-owned now so the ladder is reachable; the lookup is
    what lets `BD-5` add to it instead of replacing it.
- [x] **P1-4 — The board records HOW you got deep, and going quietly is a title.**
  The Vanguard record was a distance and a timestamp, which made two completely different
  runs look identical: 500 encounters and none reach the same tile. A posting now carries
  its **route** — the level it was reached at, fights taken, and fights fled — additive
  columns with defaults, so postings made before this simply report nothing about theirs.
  - 🩹 *Follow-up fix:* `vanguard_me`'s SELECT never listed the five new columns its row
    mapping reads, so `/v1/leaderboards/vanguard/me` panicked with `ColumnNotFound` and
    500'd for **every** player on Postgres — `main` was red on `qa/tests/vanguard_board.rs`.
    A `sqlx::Row` resolves `get` against the RESULT SET rather than the table, so adding a
    column to the schema and to the struct compiles cleanly and fails at runtime; the
    in-memory backend has its own path, which is why nothing local caught it.
  - **The walk is a PLAYSTYLE, not an exploit.** A player outruns every chaser in the game
    (`chase_speed` 4.2 against `avatar_speed` 6.0) and fights are opt-in, so slipping deep
    untouched is real and skilful — and it costs you: you arrive at your hub's base level
    with nothing learned and nothing looted. The **Pacifist** title
    (`UnlockKind::Title` — the first unlock that grants no power at all) marks reaching 500
    deep having taken no fight whatsoever. A **fled** fight still counts as a fight taken,
    because `PlayerRun::fights` increments when a battle is ASSEMBLED rather than when it
    is won: the Pacifist is people who were never seen, not people who ran.
  - The milestone rides the same high-water mark as the depth hunt, so both are asked once
    per new deepest tile rather than on every step of the walk out.
- [x] **CL-1 — Class unlock system.** Classes are account-persistent unlocks.
  [`meld_proto::unlocks`](../shared/meld-proto/src/unlocks.rs) is the one registry both
  sides read — every unlock carries its trigger, the line a locked party-builder row shows
  ("how do I earn this") and the line its banner shows ("what does it mean for me"), so the
  UI can never promise a condition the server does not check. A new account starts with ONE
  slot and the Explorer; slots open at 1xL10 / 2xL20 / 3xL30 counted *simultaneously* in a
  dive, and each earned class waits on the slot that seats it (a class you cannot field is
  not a reward). `WorldEffect::Milestone` reports the fact, the **Router** grants it against
  the session's in-memory set (so a milestone fired every tick still grants once),
  `DbWrite::Unlocks` persists it off the tick, and `run.enter_maze` **clamps** a requested
  party to what the account owns rather than rejecting it — an unowned class becomes an
  Explorer instead of a failed dive.
  - **The two designed sources were replaced by triggers, deliberately.** Rather than
    Gatekeeper emblems and an `EC-2` hire, an unlock hangs off something the player was
    going to do anyway — extract once (Hunter), lose a run to a wipe (Resonant: the wipe IS
    the lesson, so it pays out on the first one), enter a dungeon (Shifter), survive the
    undead rite (Phoenix Guard), forge a piece (Smithwright) — so an unlock reads as
    recognition rather than a chore. The emblem faucet is still tracked, as the
    `class_emblem_drops` gap under `GR-8` / `FS-4`; nothing about it blocks the system.
- [ ] **CL-2 — Overworld class perks ("party sense") — deepen the system.** 🟡
  *Partial:* an overworld class-perk system already ships (`[perks]` in balance;
  `game.rs::compute_perks`) — each class's *presence* in the party grants an
  earned overworld capability that scales with the shared `run_level`: the
  **Explorer grants the minimap** (+ mob/portal dots, coverage grows with level),
  the **Hunter grants creature intel**, the **Shifter** reads doors and loot,
  Phoenix Guard shrinks creature aggro range, Resonant grants walking regen, and the
  two crafters read their own trade's materials. **This is where overworld map-reveal
  and threat-reading belong — they're *what a class can do*, a reason to bring it, not
  universal UI.** Remaining: tier them across run level, surface them clearly in the
  HUD, and fold it into CANON with a §/D-number. Anything giving map/threat
  *awareness in the maze* should extend this system, not bypass it. (Contrast UX-1,
  which is town-only, and UX-2, which is universal accessibility.)
  - 🟡 *Threat sense is the Hunter's now.* Marking elites/gatekeepers and aggressive
    mobs, and the widened mob reveal radius, sat with the **Psyker** — where it
    duplicated the Hunter's whole trade (reading a creature before you commit),
    stopped growing at run level 3, and had half of itself invisible: you cannot tell
    you are seeing further than you otherwise would. It is the long-range half of the
    predator's eye, so it lives beside `hunter_intel`. The client's elemental verdicts
    (`WEAK!`/`RESIST!`/`IMMUNE!`) ride the same gate — what a creature is made of is
    the same question as what level it is. `psyker_*` stays a serde alias so a message
    in flight from an older server still parses.
  - 🟡 *A passive must not do the job the class is FOR.* The Resonant's walking regen
    healed the **whole party**, so a party carrying the best healer in the game never
    needed healing between fights and its kit went unspent. It now tends only the
    **Resonants themselves**. A Keeper's alembic field still reaches everyone standing
    in it — a field is a PLACE you choose to stand, not something you get for bringing
    someone — so the two sources bank their sub-1 remainders separately, or the field's
    overflow would heal straight through the Resonant-only rule.
  - 🟡 *The Psyker reaches out and holds things.* Seeing went to the Hunter and the map
    is the Explorer's, so what is left for the order of manifestations is a **verb**:
    tapping a creature **pins** it where it stands (`run.psyker_hold`). It stops moving,
    chasing and skirmishing — but it is still touchable and still fights, because a pin
    is an opening the party chooses to take rather than a way to delete an encounter.
    Engaging a pinned creature opens the fight with **every hero's gauge full**, which is
    the whole reason to spend one. On a **cooldown**, not a cost, and the numbers answer
    one question: *can a Psyker keep everything it can reach pinned forever?* To sustain
    N pins you must lay one every `seconds / N`, so the cooldown stays above that line —
    held by a test that walks **every level 1..=255**, because the first tuning of these
    numbers passed at level 1 and failed at 255. **Mind Link** (a later rung)
    force-includes co-op teammates in the snapshot at any distance, positions only. The
    pin is announced in the world as a `HELD` plate: an affordance you cannot read is one
    you will not use, and the opening expires.
  - *Design note for whatever comes next:* every class now earns something on the
    overworld, so `no_class_walks_the_overworld_with_nothing` is back to covering the
    whole roster with no carve-out.

- [x] **CL-3 — Every fieldable class has its own face, and so does the shallow bestiary.**
  The roster was ten and the art was five: `explorer/` was a **byte-identical copy of
  `hunter/`** (same md5, same PixelLab character id), and `smithwright`, `keeper`,
  `iron_hull` and `rift_knight` had no folder at all, so four orders silently wore the
  Explorer's coat through `class_frames`' fallback. Five bespoke 8-direction sets now
  ship — idle rotations, a walk cycle and a battle attack, `v3` custom so held gear
  survives the swing — drawn to each order's lore.
  - ⚠️ **The sizing rule this cost us, now written down** (`docs/asset-pipeline.md`): a
    billboard maps the WHOLE png onto a fixed quad, so on-screen size is the **fraction
    of the canvas the art fills**, not the art's pixel height. The shipped sets are ~90px
    of art centred on 184 (**48% fill**) because PixelLab used to inflate its canvas ~40%
    past the requested size. **It no longer does**, so a fresh class fills its frame and
    renders ~1.9x too big — invisible in a preview, because a thumbnail is normalised.
    `pad_sprites.py` pads (never scales); `install_class_sprite.sh` runs it every time.
  - **Two hand-written class lists are gone**, both already drifted: `world_render`'s art
    list held six keys, and `mocks::PARTY_CLASSES` held eight against `CLASS_INFO`'s ten
    — so **the Iron Hull and the Rift Knight could not be mustered at all**, and their art
    would have been unreachable even once it existed. Both derive from `CLASS_INFO` now.
  - **A creature is TWO characters.** `<kind>` and `<kind>_minion`: a pack's leader and
    its runts are the same species at 1.7x and 0.45x HP, and scaling one sprite only ever
    made a bigger or smaller copy of the same animal. Which set a spawn uses comes off
    `encounter_class` (overworld) and `pack:minion` (battle) — both already on the wire,
    neither being drawn, so out in the world a pack was five identical bodies and the
    hierarchy only appeared once you touched it.
  - **Walk turns, attack does not.** Eight facings for the walk because the overworld
    shows a creature from every angle; one south-facing attack because the arena always
    faces the party. Driven by `client/scripts/gen_creature_sprites.py`, ordered by how
    close to the hub a species lives so an interrupted run finishes the shallow end first.

- [x] **CL-4 — The Briar Lord, the fae, and a lineage table that means something.**
  An eleventh named boss (`meld_proto::bosses`) and a reworked lineage set.
  - **`shade` is folded into `undead`** — it was one creature and a word the fiction never
    defined, and a shade IS one of the risen. ⚠️ That has a real mechanical consequence:
    the Phoenix Guard's `undead_bane` now bites the desert's shades, because that bonus
    tests this exact string. **`wyrm` becomes `draconic`**, a bloodline rather than one
    body plan. **`slime` is new**, and its appetite is its character: at war with
    everything that lives, and with neither `construct` nor `undead`, because worked iron
    and dry bone are equally not food — so a slime among golems or among the risen is the
    one place it stands quietly.
  - The Briar Lord is **`DUNGEON_ONLY`**, a new distinction that is load-bearing rather
    than flavour: the end fight draws its peers from "every named boss", so without it a
    boss whose entire identity is that you must go down into its barrow would turn up
    standing in a field at d3200. Placed in **Verdant Barrow** — a barrow *is* a fairy
    mound — which also ends a duplication, since both forest dungeons had been sharing
    `hollowbishop`.
  - Its kit is **control, not tonnage**: bind, charm, and take back what you spend.
    `Bindings` and `Mind` afflictions do not wear off, so it is the reason to carry a
    Keeper's Poultice or a Resonant's Sanctuary down there. Fire and cold iron burn it;
    **Earth heals it outright**, so fighting it on its own ground with the wrong damage
    feeds it. Its rarest row — the rebuke `signature_ability` picks — is a *heal*.
  - `bosses_of_faction` had been a **second hand-written copy** of the ten keys sitting
    four lines under `ALL_BOSSES`; it reads the roster now.

---

## Epic EC — Player-driven economy & vendors

Gives chits a sink and players a market. See
[`behaviors/economy.md`](behaviors/economy.md) (stalls, contracts, escrow, taxes,
conservation invariants).

- [ ] **EC-1 — Player-to-player selling (stalls / player-led economy).** Deploy a
  Stall from the Vault, atomic taxed purchase, offline persistence, close/refund —
  end-to-end per [`behaviors/economy.md`](behaviors/economy.md) "Stall Lifecycle,"
  surfaced in Last City's Market district. All trades escrowed + atomic (no
  free-form trade window). This is the M1 economy half of Last City.
- [ ] **EC-2 — Town vendors: power goods + class hires (the chit sink).**
  - 🟡 *The first vendor is open:* **The Apothecary** (the Market Tiers district, which was
    a "stalls open in M1" notice) stocks the lowest-tier basics for chits — a heal, a
    Barrier, a Regen, and a way home — over `GET /v1/vendors/apothecary` +
    `POST /v1/vendors/apothecary/buy`. The purchase is atomic (chits leave and goods
    arrive in one transaction, so a failed buy can never bill for nothing), the price
    table **is** the stock list (a client cannot buy off-menu by naming an item), and the
    shelf shows what you cannot afford *before* you spend the keypress. Deliberately
    cheap: a player who died with nothing can walk back out equipped.
    `MELD_SHOP`/`?shop` opens it for screenshots. NPC
  vendors in Last City that sell genuinely powerful things — the deliberate
  **chit sink** that makes chits worth chasing — and that **sell class unlocks**
  (you "hire" a recruit to unlock a class, feeding CL-1). Distinct from player
  stalls (EC-1): curated, always-available, chit-priced. Add vendor inventory
  config + purchase HTTP.

---

## Epic MS — Meld skills & harvesting

The persistent non-combat progression (GDD §4.1). Three skills exist and persist
XP; harvesting exists but is instant.

- [ ] **MS-1 — Finish & flesh out the Meld skills.**
  - 🟡 *The crafters earn something for walking around:* every other class had an overworld
    perk that scales with run level — the Explorer's lantern and map, the Hunter's
    prey-sense, the Shifter's Shift-sense, the Psyker's threat-sense, the Resonant's
    walking regen, the Phoenix Guard's bulwark — and the two PROFESSION classes, whose
    whole identity is what they do BETWEEN fights, had none. Smithwright: *Prospector's
    Eye*, *Efficient Setup*, *Travelling Forge*, *The Long Shift*. Keeper: *Forager's
    Path*, *Green Thumb*, *Rooted Ground*, *The Whole Vein*. Each reads only its own
    trade's materials (`ore` vs `reagent`, off the material registry) and is
    force-included in that player's snapshot rather than widening the shared interest
    cull. **Remaining:** the perks are passive; the crafter *actions* a bench cannot
    already do (field repair away from an anvil, a tonic without a still) are still open.
  - 🟡 *Recipes are real:* crafting was ONE hardcoded recipe that credited every craft to
    Forging regardless of what it made. There is now a recipe registry (seven recipes:
    six potions + the Town Portal), `POST /v1/crafting/craft {recipe}` runs any of them,
    `GET /v1/crafting/recipes` lists them with inputs, and each credits the skill it
    actually belongs to — **a potion credits Alchemy**. Bring **Forging/Smithing,
  Alchemy, and Mercantile** to real depth: recipes, gear crafting with stat
  variance, gem/materia synthesis + socketing, durability repair scaling with
  Forging level, and the mercantile tax/stall-gate effects. UIs live in Last
  City's Forge & Alembic. Spec: [`behaviors/meta-progression.md`](behaviors/meta-progression.md)
  §4.1 + [`interfaces/http-api/crafting-meld.md`](interfaces/http-api/crafting-meld.md).
  - 🟡 *The Forge is open (Forging side):* `POST /v1/crafting/forge` makes a piece of
    gear for a chosen slot + class, where **Forging level is the lever on both reach and
    quality** — it sets the tier a smith can work at (`forgeable_tier`) and how tightly
    the stat rolls (`variance_at`: an apprentice is erratic, a master dependable).
    `POST /v1/vault/gear/:id/reroll` buys **another draw on a piece's affixes** (stats
    untouched — a smith sells a chance, not a better item), gated behind
    `reroll_min_forging_level`. `POST /v1/vault/gear/:id/repair` buys back max durability
    a death chewed, restoring more per repair the better the smith
    (`repair_points_per_forging_level`) and billing only for what it actually restored —
    `GR-2`'s repair sink. Crafted gear is **insured**, and never a unique or set piece:
    those are chased, not made. All three are atomic (a smith who cannot pay keeps their
    materials) and credit Forging XP. Knobs in `[forge]`.
  - 🟡 *Combat drops have a sink, and Mercantile has an XP source:* felling a creature
    banked one of five **combat drops** that nothing could spend — no recipe named them,
    the Forge treated every material as interchangeable, no vendor bought anything.
    Materials are now a **registry with a class** (`meld_proto::materials`: `reagent` /
    `ore` / **`trophy`** = the combat drops, plus a tier per biome band), which is what
    lets a recipe or a vendor ask for a monster part specifically. On top of it:
    a **trophy potion line** (six recipes keyed on monster parts, each a step up its
    effect's own dose ladder via `ConsumableDef::potency`, capped by a Quintessence that
    takes one part from all five biomes); **trophies as the Forge's catalyst** — the
    Forge now needs an *ore* for the body and takes an optional *trophy* that buys
    `catalyst_tier_bonus` tiers past the smith's own reach and the epic affix pool, so
    **levelling raises the floor and monster parts raise the ceiling**; **permanent level
    gates on recipes** (`RecipeDef::min_level`, refused `403` naming the missing level);
    and **the Broker** (`GET /v1/vendors/broker`, `POST /v1/vendors/broker/sell`) — an
    NPC that BUYS any material at a Mercantile-scaled floor price, which is Mercantile's
    first XP source anywhere in the game. Knobs in `[material]`, `[forge] catalyst_*`,
    `[consumable] potency_per_step`, `[meld] mercantile_xp_per_sale`; new economy source
    **S3** in [`behaviors/economy.md`](behaviors/economy.md). Design of record:
    [`proposals/crafting-and-professions.md`](proposals/crafting-and-professions.md).
  - 🟡 *The smelt line — Forging finally has a craft ladder:* Forging had **one** recipe
    in the entire game (the Town Portal) against Alchemy's thirteen, and the Foundry's
    **Smelter** caste had no mechanic at all. Raw ore is now volatile: a fourth material
    class **`refined`** (one form per ore, each in its ore's own band so smelting cannot
    launder shallow material into deep gear), five `forging` smelt recipes at **two raw
    for one refined**, and **the Forge builds from refined stock** — refusing raw ore
    with a message naming the smelt to run. A Smithwright's pipeline is now
    `harvest ore → smelt → forge`. The `min_level` ladder rises by band (1/2/4/6/8),
    which is the decision: ore you cannot yet work is ore worth banking. Refined stock
    out-prices its ore at the Broker (`[material] sale_refined_mult`) because a Smelter's
    labour is in it.
  - 🟡 *The Forge & Alembic is open (the client half):* crafting was HTTP-only — every
    recipe, the anvil and the Broker were unreachable from the game. The district in Last
    City now opens a real panel: the recipe book from `GET /v1/crafting/recipes` with the
    cursor on a row, **have/need per input** (`1/2 dune_iron` is the whole answer to
    "what am I missing"), a locked row naming the level it wants, and ENTER to craft. The
    **anvil** line cycles the slot with `[S]`, arms a trophy quench with `[C]`, and forges
    with `[F]`, spending the deepest refined stock in the Vault rather than making anyone
    type a material name. Every refusal comes back in the server's own words. Screenshot
    flag: `MELD_FORGE` / `?forge`.
  - 🟡 *The counter turns around, and the smith takes work in:* the last two HTTP-only
    corners of the economy are reachable. **Selling** is the Requisition counter viewed
    from the other side — `[B]` flips it, and the sell list is the Broker's quotes
    **intersected with what the Vault actually holds**, richest stack first, because a
    price for something you do not carry is noise. **Reroll and repair** are the smith's
    two services on a piece you already own, so the anvil keeps one on a **bench**:
    left/right walk the Vault, `[R]` buys another draw on its affixes (spending the
    deepest refined stock, as `[F]` does), `[P]` buys back the max durability a death
    chewed off. The bench index is taken modulo the Vault, so a stale cursor left by a
    sold or lost piece cannot index out of range. Both replies come back through the
    same line every other refusal uses — a re-drawn affix list, or what the mend cost.
  - 🟡 *A smith takes only the work the tier allows, and charges by depth:* both
    services were tier-blind and flat-priced. **Repair is now insured-only** — insured
    is the only tier that erodes (yours forever, a little less whole each death), so
    `standard` gear is refused with "never wears down" and `ephemeral` with "burns when
    you reach the city". **Reroll** takes `standard` or `insured` but not `ephemeral`
    (a re-draw that burns on the walk home is chits into a hole), and its material cost
    now **climbs with the piece's tier** (`[forge] reroll_material_per_tier`): re-drawing
    a deep item is a bigger job than a starter blade. The server computes each piece's
    cost and it rides the gear row as `reroll_cost`, so the client advertises the real
    number without owning the formula — and only advertises the keys the tier can
    actually take. **Ownership never moves**: both calls act on gear the caller already
    owns, asserted over the wire.
  - 🟡 *The forge goes into the field, and a smith becomes a service:* crafting only
    existed in Last City, so a profession was something you did between dives rather than
    a role in one. A smith who **carries ore** can now raise a **field station**
    (`run.build_station`) where they stand — an explicit menu choice in the Map column,
    like the Town Portal, because it spends what you gathered. Once it stands it is a
    place in the world (`station:smith:<jobs>`), and **anyone** standing at it can ask
    for work (`run.smith_request` → `run.smith_result`): the STATION OWNER's Forging
    level is the skill the job is done at and they take the XP, while the piece is always
    the requester's own. **Ownership never moves** — structurally, not by rule: every
    Vault call is scoped to the requester's player id, so a station cannot reach into
    anyone else's gear. Finite `station_uses` keep the city anvil the cheaper place to
    work in bulk. The world half is pure (`Arena::place_station` / `station_at` /
    `spend_station_use` — one bench to a spot, same elevation, within reach); the DB half
    runs off the tick in `flush_smith_jobs`, so the loop never parks on Postgres. Knobs:
    `[forge] station_min_forging_level`, `station_ore_cost`, `station_uses`,
    `station_radius`.
  - 🟡 *Smithing is a rhythm, not a purchase:* every service was an instant
    transaction — press the key, pay, done — so a master smith was someone who had
    clicked more, not someone who was good at it. Working metal is now a **heat**: the
    bar is **red**, a marker sweeps it, and each blow has one **yellow** band to strike
    on. Quality is the blows that landed, and it is what the work is worth — a flawless
    heat rolls a re-draw from the **epic** affix pool (the same reach a trophy catalyst
    buys, paid in skill instead of monster parts), a missed one from `common`; a repair
    gives back between `repair_quality_floor` and all of the smith's reach.
    **Difficulty rides the piece MINUS the smiths**: a deeper item takes more blows on a
    narrower band at a faster sweep, while the smith's own Forging level and every other
    smith in the party widen the yellow and slow it down again — which is what makes
    bringing a second smith worth a party slot. The schedule is the **server's** (seeded,
    pure, in `meld_world::tempo`) and so is every grade; a client draws the bar and
    reports where the marker was, and blows past the last one are ignored, so spam can
    neither raise nor lower a heat. Both surfaces use it — the city anvil and a field
    station, same message, same rules — and a smith who walks away mid-heat is graded on
    what they actually struck. Knobs in `[tempo]`.
  - 🟡 *A smith can put a temporary edge on your kit:* the third service, and the
    field forge's own — `enhance` sharpens a piece a hero is **wearing** for the rest of
    the dive, scaled by the heat's quality. It is deliberately **never a Vault write**:
    the bonus lives in the run and dies with it, so a temporary buff cannot become a way
    to launder power home, and it is worth asking a smith for on the way *in*. Kept apart
    from the gear mirror so re-equipping cannot wipe it. Knobs in `[forge] enhance_*`.
  - 🟡 *The Keeper gets the same idea, as a cook:* the Open Flower's half of field
    crafting. An **alembic** is raised from **reagents** you carry and gated on
    **Alchemy** (`station_min_alchemy_level`), and brewing at one is a **cook** — the same
    graded bar, at the **recipe's own level** instead of a gear tier — where quality buys
    **extra doses** (`[tempo] cook_bonus_doses`): a good cook feeds more people from the
    same reagents. A forge cannot cook and a still cannot mend; the bench you are standing
    at decides what may be asked of it, and its owner's skill is what the work is done at.
    The Map column now offers both benches, each naming the stock it wants.
  - 🟡 *A bench is a commitment, and the boon is a button:* raising one was
    instant, which made it a thing you dropped while running rather than a place you
    chose. Setup and teardown are now **channels** (`station_setup_ms` /
    `station_teardown_ms`) that break on movement, a battle or `[E]` like every other
    channel, and they ride the same progress bar; the stock is spent up front, so an
    interrupted build costs you the materials. Packing up is the owner's alone and hands
    back `station_teardown_refund` of **the same stock it was built from** (the bench
    remembers). The temporary boon moved out of the bench UI onto its own **prompt and
    touch button** — `[N]` for a smith's edge or a Keeper's tonic — because it is a
    one-press favour, not a screen to open.
  - 🟡 *A set-up still is somewhere to rest:* an alembic radiates a **regen field**
    (`alembic_field_radius` / `alembic_regen_per_sec`) that stacks with the Resonant's
    perk, so a party with no healer has somewhere to stand; and its Keeper can pour a
    **tonic** — the still's answer to the forge's edge, spread across the whole party as
    +atk/+def/+regen scaled by the cook, for this dive only.
  - 🟡 *The two profession classes are real:* `smithwright` and `keeper` are
    playable, with their orders' own six-rung ladders from the lore
    ([`lore/factions.md`](lore/factions.md)) — Indentured Extractor → Master of the
    Foundry, Sprout → Terra. A Smithwright is a front-line support (staggering hammer,
    party Barrier, and a buff that makes somebody *else* hit harder); a Keeper is a mender
    whose damage rides **Mnd** and whose two attacks buy time rather than kills. Both are
    **earned**: forge a piece rather than finding one, or work a node dry — the two things
    those orders actually recruit on. `[player.smithwright]` / `[player.keeper]` stats,
    `[smithwright]` / `[keeper]` kits. They are also what the station easing counts now:
    a second Smithwright at a forge is a second pair of hands, which is the party-slot
    payoff the professions design promised. *No sprites yet — both fall back to the
    Explorer's until the art lands.*
  - **Remains:** gem/materia synthesis + socketing (no socket model exists yet); the
    mercantile tax / stall-gate effects (want `EC-1` stalls first);
    and the crafting-depth layers the proposal scopes: recipe *discovery*,
    *experimentation* (the volatility gamble on smelting), and the **maker's mark** that
    gives a master crafter a reputation instead of a spreadsheet.
  - 🟡 *Trophy supply tracks the fight:* a trophy was a flat **one per encounter** at any
    depth against any pack, while chits in the same roll scaled with both — so the new
    crafting inputs had no supply curve. `CreatureLoot` now carries a `material_qty`
    scaled by pack size × distance band × the elite/gatekeeper spike, drawn **without**
    RNG (so it cannot shift the gear roll that follows it in the same stream, and a
    crafter can plan a hunt). `[loot] material_per_creature`, `material_qty_per_tier`.
  - **Non-combat classes:** answered in the proposal — **no** (hero levels reset every
    dive and a party slot is a combat slot; professions belong on the permanent Meld
    ladder). What to build instead: **profession rank titles**, plus gathering **yield
    lenses on the `[perks]` system that already exists** — every class already has an
    overworld perk, so a gathering specialization is one more entry, not a new concept.
    The model: three material sources, each with a *find* lens (all shipping: Explorer
    node dots, Hunter creature intel, Shifter dungeon/item sense) and a *yield* lens
    (none shipping: Open Flower → reagents, Hunter → trophies, Shifter → salvage).
    Base materials stay **ungated**; the specialist multiplies yield and solely produces
    a **rare byproduct**, gated on a run-level rank rather than mere presence.
    Profession homes are settled in the lore: **Forging → The Foundry**, **Alchemy → The
    Open Flower**, and **Mercantile → no order at all, by design** (merchants are just
    merchants — its ladder is market *standing*, not a promotion).
    Forging's home order is **The Foundry** (the city's quota-driven industrial branch):
    its Extractors / Smelters / Smithwrights castes *are* the Forging pipeline, and its
    rank ladder already lands on the 1/2/5/9/13/17 rungs. Ore stays ungated until it is
    playable. The Smelters also name a missing mechanic worth building — a **raw → refined
    smelting tier**, which is where Forging's absent recipe line (it has exactly one
    recipe today, vs Alchemy's thirteen) should come from. Prior art surveyed there.
- [x] **MS-2 — Harvesting takes time in the field.** ✅ Instant `run.harvest` is now a
  **channel**: it opens a repeating gather that hands over **one unit per tick** while
  the player stands still, and a node holds **finite stock** rather than being a
  one-tap flag. Pace and stock are per **material class** (`[harvest]`) — a reagent
  patch is several quick units, an ore vein is more units at a slower pace, which is the
  rhythm that separates the two gathering professions. **Interruption is strict but
  cheap:** moving, a battle (either dragged in or opting in), `run.cancel_harvest`, or
  walking out of range ends it and loses only the tick in flight — every unit already
  banked stays banked. That turns "do I dare start" (a cliff) into "how long do I dare
  stay" (a slope), and makes partial-harvesting a real play: nibble a dangerous vein and
  come back. Also, the input layer it needed: **[E] is now the one interact key** on the
  overworld (gather, open, descend, extract at the deep portal, join) with a **contextual
  prompt** that only appears when something is in reach — replacing walk-into
  auto-collect, the static control list, and the per-action keys. A **channel progress
  bar** fills once per payout (`fill_ms` on `run.channel_started`), touch gets the same
  thing as one contextual **Interact** button, and **going home lost its hotkey**: a Town
  Portal is an item, so it is now an explicit "Return to town" row in the menu's Map
  column. Spec: [`behaviors/run-lifecycle.md`](behaviors/run-lifecycle.md)
  "Flow: Harvesting".
  - 🟡 *The Map column carries a real map:* the column was three readouts
    (distance / tier / biome). It now draws **where this dive has been** — a per-run
    memory of walked cells plus the landmarks seen on the way (portal always, chests at
    map tier 2, nodes at 3, dungeon doors while a Runner's Shift-sense is in the party),
    projected on one scale for both axes so a straight march reads as a straight line.
    It is the **Explorer's**: `explorer_map` gates both what is drawn *and* what is
    recorded, and a landmark is only learned from inside the map's own reach — otherwise
    a map would know the whole instance the moment it loaded, which is the opposite of
    exploring. Client-side by design (a memory of a walk is not world state), and blanked
    on `run.started`, because the previous run's world no longer exists.
  - *Next for this surface (stage 2):* click/tap a node directly to target it, and node
    stock in the HUD.
  - *Found and fixed on the way:* an in-flight **extraction** channel survived a battle
    start (`start_battle` never cleared it), so you could Town-Portal out *mid-fight*
    and bank the backpack — a free escape past `flee_chit_loss_fraction` /
    `flee_item_drop_chance`. A battle now breaks both channels.
  - **Why it was load-bearing.** The profession design pays a stacked specialist
    in **tempo** rather than yield — four **Keepers** (Open Flower) gather/plant faster,
    four **Smithwrights** (Foundry) build/repair/smelt/forge faster
    ([`proposals/crafting-and-professions.md`](proposals/crafting-and-professions.md)
    §2.3a). An instant action cannot be accelerated, so every profession verb needs a
    duration before either class can exist: harvest (here), smelting, building, repair,
    planting. Also the reason the field half of gathering has any tension at all — the
    creature-aggro geometry only bites while you are committed to a channel.
- [x] **MS-3 — Harvesting grants XP.** Already implemented: `run.harvest` banks the
  node's material **and** credits the node's Meld skill XP (`resource.<kind>` →
  `skill`; see [`CLAUDE.md`](../CLAUDE.md) "Harvestable resource nodes"). *Revisit
  when MS-1/MS-2 land to tune XP curves and confirm per-skill crediting.*

---

## Epic WG — World structure & generation

Make the world feel bigger, less predictable, and legibly anchored on Last City.
Spec: [`behaviors/world-generation.md`](behaviors/world-generation.md) (radial
distance model, biome bands, per-section streaming, verticality). Research +
design for this epic: [`proposals/worldgen-wg.md`](proposals/worldgen-wg.md).

- [x] **WG-1 — Dungeons.** ✅ *Full hand-designed dungeons ship.* 🟡 *Shipped as dungeon sections:* every Nth procedural
  section is now a **dungeon** — rooms divided by walls with a single door on the
  clear path (connectivity guaranteed by construction, like a biome seam), packed
  denser with creatures and ending in a **guaranteed loot chest**, all rendered by
  the normal obstacle/creature path (`meld-world`, `[worldgen] dungeon_*`, unit-tested).
  **Now building the full version** — separately-instanced, **hand-designed** (not
  procgen) dungeons: a per-biome pool of authored multi-floor set-pieces with traps,
  puzzles, a boss, and treasure; entered through a **chanced entrance** in the
  streaming overworld; a **per-entry-fresh subinstance** shared by a group of up to 4;
  a **committed space** (no Town Portal, exit-at-the-end returns to the entrance,
  death = back to town); authored via a **glyph-grid + manifest compiled with a
  solvability gate**; loot both **rolled** (scaled by distance-to-Last-City + floor
  depth) and **authored**. Full design + decisions: [`proposals/dungeons.md`](proposals/dungeons.md).
  - [x] **DG-1** — pure `meld-dungeon` crate: `DungeonDef` model, glyph-grid +
    manifest parser, the condition grammar (`all`/`any`/`not`/`seq`/`count` +
    `has_key`/`boss_dead`/`room_clear`), emitters (lever/plate/key/pedestal/boss)
    + barrier receivers (door/gate/chest), and the validator incl. the
    entrance→exit **solvability search** across the floor stack. `forest_barrow`
    sample + 16 unit tests, all green. (`spawn`/`mover`/`timer` receivers land with
    the runtime in DG-4.)
  - [x] **DG-2** — `build.rs` codegen: new `meld-dungeon-content` crate whose build
    script runs the real parser+validator (incl. the solvability gate) over every
    `content/**/*.dungeon.toml` — **a malformed or unsolvable dungeon is a compile
    error** — and embeds the validated defs as a `&'static` registry (`all()` /
    `for_biome()` / `by_name()`). Content pool: `verdant_barrow` + `guardia_forest`
    (forest), `sunken_vault` + `world_of_ruin` (desert), `ocean_palace` (mire) —
    `guardia_forest` is a compact 2-floor forest maze; `ocean_palace` a 4-floor
    Chrono-Trigger Ocean Palace recreation; **`world_of_ruin`** a LARGE (~20 min) FF6
    World-of-Ruin archipelago — **playtime comes from mandatory combat + gated
    backtracking**: six dragon bosses each guard a switch (all six open the tower
    bridge), then a three-boss tower gauntlet behind boss-gated doors ends at Kefka +
    the vault (9 bosses, 13 treasures). All authored purely in the glyph grid, gate-
    verified solvable, rendered by the DG-6b re-skin. Tests green; gate-failure verified.
    - *(content) THE POOL COVERS EVERY BIOME A DUNGEON CAN BE ROLLED IN, and it did not.*
      `roll_entrance` returns `None` for a biome with an empty pool, and a streamed
      section reads that as "no dungeon here" — indistinguishable from a failed spawn
      roll. **Three of the seven ordinary biomes were in that state**: `ashfall` (whose
      `[biome_gate]` of 250 is exactly `dungeon_min_distance`, making it the SHALLOWEST
      biome a dungeon can appear in), `tundra` (550), and `amber_wood` (gated at 0, so
      reachable on the first step of a dive). Every section of those three rolled for an
      entrance and hosted nothing, with the whole suite green — a feature with no
      instances passes every test it has. Five more recreations of the genre's
      best-known dungeons close it, each exercising a different corner of the DG-1
      vocabulary: **`bleak_falls_barrow`** (tundra — Skyrim; `all[seq[P1,P2,P3], L1]`,
      the pillar order AND the lever, plus the Golden Claw as `has_key`),
      **`chaos_sanctuary`** (ashfall — Diablo II; the five seals as `all[L1..L5]`, three
      of them behind a one-cell choke with a super-unique in it),
      **`water_temple`** (mire — Ocarina of Time; the three water levels as three
      FLOORS, since a monotone barrier can express a level that only ever falls, and
      Dark Link gating the Longshot), **`forest_temple`** (amber_wood — Ocarina of Time;
      the four Poe sisters as `all[boss_dead x4]`, a hub you leave and return to four
      times — no prior content used `boss_dead` inside an `all[…]`), and
      **`the_deadmines`** (forest — WoW; a three-floor descent to the Ironclad Cove,
      `boss_dead` → `all[L1,L2]` → `has_key` chained across the three floors). Between
      them they also lean on the primitive the pool had barely touched: it used TWO trap
      kinds, `thorns` and `dart`, so four of the six four-sprite sets had shipped and
      never once been shown to a player. All six are in use now, the barrow's Hall of
      Stories carrying the most at eleven. Every one is gate-verified solvable and
      soloable except the Water Temple's OPTIONAL two-body vault — nothing on a critical
      path wants a second body, because a dungeon takes no Town Portal and a co-op gate
      between a solo player and the boss key seals them in.
      `every_biome_a_dungeon_can_appear_in_has_a_dungeon_to_place` holds the coverage
      against `regions::BIOMES`, exempting only the four deep world-boss arenas (and
      asserting they are the deep ones). Two more free-string holes closed with it:
      `[boss.*] sprite` and `[trap.*] kind` both select client art by name and neither
      was checked, so a typo rendered a set-piece boss as a hashed 32px billboard —
      which is what `twingolem` did in the Ocean Palace for a long time. The bespoke
      sprite list moved to `meld_proto::bosses::DUNGEON_SPRITES` (one registry both
      sides read) and `every_authored_boss_sprite_has_art` /
      `every_authored_trap_kind_has_art` hold the content to it.
  - [x] **DG-3** — runtime subinstance. ✅ *DG-3a (the pure engine) shipped:*
    `meld-dungeon-run` — the `Location` model, a live `DungeonInstance` (barrier/
    emitter puzzle state that opens doors/gates as the group solves them, stairs
    between floors, end-exit detection, the committed-space rule, and the
    per-floor `effective_distance` difficulty stamp), and **seeded entrance
    placement** from the biome pool (`roll_entrance`). Pure + deterministic; 14
    unit tests + doctest. **DG-3b (the `game.rs` wiring, on the merged SC-3
    `WorldActor`) — in progress, staged like SC-3 was:**
    - *(1/n) — entrances appear ✅* Each non-tutorial section (the initial chain +
      streamed ones, via a high-water mark) rolls a chanced entrance from its biome
      pool (`dungeon_spawn_chance`) on the clear path; streamed to clients as
      `entrance:<dungeon>`. (`place_entrance` in `meld-dungeon-run`, tested.)
    - *(2/n) — enter / move / exit ✅* The `WorldActor` owns per-player `Location` +
      live `DungeonInstance`s. A **deliberate** `run.enter_dungeon` (new C2S; never
      automatic on walking past) descends: the dungeon is stamped at the entry's
      distance and the avatar frozen at the entry spot. Inside, movement routes
      through the dungeon (slide + wall collision via `try_move`), reaching a
      lever/plate/key/boss **auto-opens** its gated doors, **stairs** move between
      floors, and the **end-exit** returns you to the overworld exactly where you
      entered. Town Portal is rejected while `InDungeon` (committed space). The
      in-dungeon snapshot is scoped to the floor (crude render — walls/doors as
      obstacles, exit as portal, chest/boss tags — pending DG-6b). New qa test
      `dungeon_enter` drives it end-to-end; core-loop qa stays green.
    - *(3/n) group entry ✅* — descending via `run.enter_dungeon` pulls in every
      teammate gathered at the entrance (within `[ai] join_radius`) into the same
      fresh subinstance — a co-op group of up to 4 enters together. qa
      `dungeon_group_enter` (two bots, one enter, both inside).
    - *(3/n) trap damage + death ✅* — stepping onto an armed trap fires it
      (`spring_trap`), dealing `dungeon_trap_damage` scaled by the floor's stamped
      distance to the party; a wipe ends the run in death exactly like an overworld
      death (`run.member_result died`, backpack forfeited, durability sink), routed
      through the existing `release_from_run`. qa `dungeon_trap_death`.
    - *(3/n) dungeon combat ✅* — entering the boss's cell starts a boss fight: the
      authored boss (scaled to the dungeon's stamped distance, FS-4 named-boss
      mechanics via its sprite/`boss_kind`) vs the party, through the existing ATB
      battle engine. On **victory** the boss is marked dead (`boss_dead` — unlocking
      its gated chest) and survivors return to the dungeon; on **defeat** the run
      dies. Dungeon fixups run *after* the shared `handle_battle_end` (guarded by a
      `BattleSlot.dungeon` tag — overworld battles byte-identical). qa
      `dungeon_boss_battle` (descend → cross floors → kill the boss).
    - *(3/n) chest loot ✅* — `run.open_chest` on a dungeon chest (`dchest-<id>`)
      banks `resolve_chest`'s reward into the run backpack (rolled material/chits/gear
      at the dungeon's stamped distance + authored contents), gated on the chest's
      `when` (the `boss_dead` vault unlocks on the kill) and openable once.
      `DungeonInstance::chest_openable`/`open_chest` unit-tested.
    - *(client) DG-6b — entrances + secluded-space interior render ✅* — the client
      recognizes `entrance:<dungeon>` and draws a distinct **glowing violet
      stone-archway doorway** (vs the exit portal's blue), fixing the bug where
      unknown tags fell through to a player avatar; **walk into one to descend**
      (collision-based, like harvesting — client-side, so bots are never pulled in;
      `F` is a fallback) via `run.enter_dungeon`. Inside, a new **`world.dungeon_scene`** cue (theme +
      bounds, emitted on descent/floor-change/exit) re-skins the whole environment as
      a **secluded, themed space** — a `forest` dungeon renders as a Guardia-Forest
      canopy: interior maze walls become **low foliage** (so the hero stays visible),
      the play area is ringed by a deep collision-free forest bowl (low rim → towering
      backdrop) that fills the frame so no overworld shows even zoomed out, the sky
      dims, and overworld terraces/cliffs are hidden underground. Non-forest themes
      keep tinted stone masonry. Native-screenshot verified. DG-7 (CANON D25 +
      `behaviors/dungeons.md`) ✅ merged. With 3/n + the client render done, dungeons
      are **complete end-to-end** (co-op entry, traverse, puzzles, stairs, traps,
      death, boss combat, loot, exit, rendered) — WG-1 ticks.
  - [x] **DG-4** — traps + puzzles live. ✅ *DG-4a (the engine):* the trap state machine
    (armed→disarmed), `spring_trap` (fires on contact, severity rides the stamped distance)
    and `attempt_disarm` (the **Dex check the Shifter is far better at**; failure springs
    it). Trap hits land through `apply_trap_hit` and can kill a party via `world_death`.
    *DG-4b closed by its neighbours and one last pass:* the disarm verb is
    `run.disarm_trap` (DG-9); `spawn`, `timer` and the redesigned `mover` are live (DG-10);
    and the specced `run.interact` was never needed, since every emitter fires on CONTACT
    and `[E]` already covers the deliberate verbs (entrances, chests). The close-out pass:
    - *No dungeon used a timer or a mover*, so both passed every test while no player
      could meet one. The **Sunken Vault's sluice** is the first: a lever starts a 4 s
      clock, a sand-gate stands open while it runs, and the cistern behind it holds a chest
      and its own ladder down, so the gate dropping behind a party never seals it in.
      `the_sunken_vault_sluice_is_run_at_a_walk_and_retried_when_missed` walks it at the
      game's real pace.
    - *A missed window shut the way for the rest of the dungeon.* The trigger stays active,
      so a fresh press could never be seen. Pressing it after the clock runs out now
      re-arms the timer: a timed door is retryable, like a combination lock.
    - *A hero on a mover when it shut was stuck there for good.* The stranding proof
      counts that cell as safe because "they step off", but a step is a fraction of a cell
      and `try_move` asked only whether the destination was walkable. The cell you are
      standing in never blocks your own step now, in `try_move` and in the shared
      `meld_proto::delve::slide`, so the client's delve prediction agrees with the server.
  - [x] **DG-5** — loot: `DungeonInstance::resolve_chest` turns a chest's
    `ChestLoot` into a reward scaled by the floor's `effective_distance` (deeper =
    richer, off the *stamped* distance not local position) — **rolled** (reuses
    `roll_creature_loot`), **authored** (fixed designer contents), and **hybrid**
    (guaranteed + rolled). Pure, in `meld-dungeon-run`; tunables (richness / rarity)
    are driver params so no `balance.toml` churn. 5 tests. (Wiring the reward into
    the run backpack is part of DG-3b.)
  - [x] **DG-6** — client rendering. ✅ *DG-6a (visualizer) shipped:* `meld-dungeon-viz`
    renders any `DungeonDef` to a top-down **SVG** (walls, entrance/exit, stairs,
    traps, levers/plates, doors/gates, keys, boss, treasure, legend) — see an
    authored dungeon without running the game; `dungeon-preview` bin dumps the whole
    pool. The reference the in-game view matches. *DG-6b (live Bevy render) shipped:*
    the entrance archway billboard + the in-dungeon stone/timber masonry render, both
    native-screenshot verified.
  - [x] **DG-7** — spec: **CANON D25** (dungeons — hand-authored committed
    sub-spaces) + `behaviors/dungeons.md` (full observable-behavior spec) + the
    `run.enter_dungeon` interface entry.
  - [ ] **DG-8 — THERE ARE THREE KINDS OF DUNGEON, and they are in very different
    states.** Owner's taxonomy, recorded because the code did not distinguish them and
    two of the three are absent from play:
    - **Through-dungeons** — a cave *through* a mountain: procedural, instanced, and the
      PASSAGE past a barrier. Does not exist. The hard half shipped in `#329`: ranges are
      genuinely impassable (steeper than `WALKABLE_SLOPE`; `astar_route` goes around), so
      "a barrier with exactly one way through" is now expressible.
    - **Hand-crafted instances** — scattered anywhere, *including dead ends*, because they
      make the world interesting and carry great loot. This is `DG-3`, and it was **absent
      from every world ever generated**: entrances were anchored with `path.get(i)` where
      `i` is a SECTION index, but the bent trail densifies to ~171-226 vertices PER
      SECTION, so section 22's entrance landed 33 units from the hub instead of 2,099 and
      `dungeon_min_distance` (250) rejected it. Measured: **0 of 22 sections, both seeds.**
      The only dungeon anyone ever met was the tutorial's deliberate exception, which reads
      as rarity rather than as a total outage. ✅ *Fixed* — `entrance_anchor` selects by
      DISTANCE and prefers the web's spurs and dead ends; held by
      `an_entrance_anchors_inside_its_own_section`, verified to fail on the old code.
    - **Overworld dungeons** — procedural for now (hand-crafted someday), placed **along
      the correct route** to force a gate with a **gatekeeper that must be beaten**. Half
      exists, and the missing half is the point: a `Seam` is created at every biome border
      with a gap on the clear path and a gatekeeper standing in the door — but seams are
      **cleared** in the radial world (`self.seams.clear()`, "straight-wall biome seams
      don't survive the bend"), so nothing blocks. The code says it outright: *"the
      boundary is just a cross-fade + a Gatekeeper **you can round**."* So the boss spawns
      on your route and you walk past it; `AGENTS.md`'s "a Gatekeeper is guaranteed" is
      true about SPAWNING, not about fighting.

    ⚠️ **All three collapse into one mechanism, which is why this is a taxonomy and not
    three features:** *an overworld dungeon is a range across the route whose only passage
    is a through-dungeon, with the gatekeeper inside it.* That makes completion mandatory
    **by construction** rather than by a rule — the same discipline as a strait's
    guaranteed isthmus or a river's fords, except the guaranteed pass is a dungeon you have
    to clear. It is also exactly what `proposals/world-shape-and-exploration.md` §4.0a
    concluded a barrier must be: *"structured, not a threshold on noise — a range with a
    spine, a river with a channel — and it must carry a guaranteed pass."* This also
    answers what should become of `dungeon_every`'s whole-section procedural dungeon: not
    "local" in some vague sense — it should become **the pass**.
  - [x] **DG-9 — THE PROMISED VOCABULARY, MADE REACHABLE.** ✅ Two mechanics DG-1 and
    DG-4 specced, whose engines shipped, and which no player could ever touch. Both were
    found by surveying the genre's famous dungeons against what this engine can express.
    - **`seq[…]` now means IN ORDER.** Its arm was `all(active.contains)` and the runtime
      evaluated barriers through that same `eval` against a `HashSet<Id>` — a set has no
      order — so "step the plates in order", which DG-1 calls first-class, was enforced
      nowhere and `sunken_vault` had advertised it since DG-2 without checking.
      `DungeonInstance::activation_order` + `Condition::eval_ordered` (subsequence match,
      so a detour mid-combination is forgiven). **A wrong guess is retryable**: `activate`
      used to return early on an already-active emitter, which was invisible while `seq`
      meant `all` and would have been a SOFT-LOCK the moment order was enforced — a party
      that guessed wrong could never re-press the plates, in a space that takes no Town
      Portal. Consecutive presses of one emitter dedupe (so jiggling on a plate cannot
      evict an earlier press) and the log is capped. The **solvability search keeps reading
      `seq` order-agnostically, which is exact rather than a concession**: reachability
      there is monotone, so when the last element goes active all of them are
      simultaneously reachable and a party could have walked them in the authored order.
      The one exception — `seq[P1,P1]`, unsatisfiable under press-dedupe and invisible to
      an order-agnostic search — is now refused at build time.
    - **A trap can be DISARMED.** `attempt_disarm` shipped with DG-4a and had **no call
      site anywhere outside its own crate**, so every `disarmable = true` in every
      authored dungeon was inert and a trap was a pure hazard, always. The Shifter's
      trap-SENSE was then built, tuned and shipped on top of that gap — its own balance
      comment frames it as serving "the Shifter's whole disarm advantage", an advantage
      that had never once existed in play. Now `run.disarm_trap` → `disarm_dungeon_trap`,
      on `[E]` beside every other thing you do by standing near it (a trap has no
      competing action, so it needs no key of its own), reached from BESIDE the cell
      because stepping on it is what springs it. The party's nimblest LIVING hero rolls,
      with the Shifter bonus if a living Runner is along — class presence gating a
      capability is the rule `perks_for` already uses — and Dex comes from `party_views`,
      so it is the same derivation the party panel shows. **Failure springs the trap**
      through the same `apply_trap_hit` a stepped-on one uses, so the durability tax and
      the wipe path cannot drift. Autoplay is excluded: it must not gamble the party away.
      `[worldgen] dungeon_disarm_dex_divisor` / `_shifter_bonus`.
  - [x] **DG-10 — THE MECHANICS THE FAMOUS DUNGEONS WANTED.** ✅ *Complete.* Every item
    came out of surveying the genre's best-known dungeons against what this engine could
    express, and each is named for the dungeon it was blocking:
    - [x] **`room_clear` + `spawn` — A ROOM CAN BE HELD BY A FIGHT.** ✅ `room_clear` sat
      in the DG-1 grammar with **no runtime implementation at all** (zero references
      anywhere), and a dungeon could place a `Boss` and nothing else — so "a fight guards
      this door" and "a BOSS guards this door" were the same sentence, and
      `world_of_ruin` needs NINE bosses to fill twenty minutes for exactly that reason.
      `ObjectKind::Spawn { count }` places ordinary creatures; walking in starts the
      fight; winning satisfies `room_clear(id)`. It is the **same mechanism as a boss seen
      from the other side** — one `start_dungeon_battle`, and `finish_dungeon_battle`
      activates one `cleared_id`, so `boss_dead` and `room_clear` cannot drift apart.
      A spawn names no creature KIND: the roster comes from the biome exactly as a boss's
      stat base does, which keeps `meld-dungeon` a pure leaf (it has no way to check a
      creature key), stops a typo becoming content that compiles and spawns nothing, and
      lets a dungeon work in whatever biome it lands in.
      `meld_world::dungeon_creature_kind` is the ONE rule the snapshot and the battle both
      ask, so **what you walk up to is what you fight** (asserted); the guards are drawn
      fanned around the cell, because `count` bodies stacked on one point read as one
      creature, which is the fact a party needs before walking in. `room_clear` now
      demands a `Clearable` referent — pointing it at a chest used to parse and then fail
      the solvability search with "these barriers can never open", a true error naming the
      wrong cause. First content on it: **`tomb_of_horrors`** (desert — D&D's Tomb of
      Horrors, and the first recreation in this pool that is not a video game), whose doors
      are held by ordinary guards and whose Green Devil's mouth is a `disarmable = false`
      pit with treasure beside it. `the_pool_exercises_the_vocabulary_it_ships` keeps the
      mechanic from rotting back into dead content.
    - [x] **PUSHABLE BLOCKS** — *the most common puzzle in the genre*: Zelda top to bottom,
      Pokémon's Victory Road, Sokoban rooms. ✅ `ObjectKind::Block` is impassable, shoves
      one cell when you walk into it along an axis, and **presses a plate it lands on** —
      which is a BODY a party does not have to bring, and the reason `water_temple` had to
      keep its co-op vault off the critical path. ⚠️ **The solvability search treats a
      block as a WALL, deliberately.** Proving what a push can reach is Sokoban
      (PSPACE-complete) and a generous approximation would certify a route nobody can
      walk, in a space with no Town Portal. So the gate proves the dungeon solvable with
      **nothing moved**, and a block can only ever ADD options. The cost is real and worth
      stating: a block cannot be load-bearing, and a plate parked behind one will not
      compile — the first fixture written for it failed on exactly that.
    - [x] **`mover` — REDESIGNED, BECAUSE ITS SUBSTRATE WAS DELETED.** ✅ DG-4b specced it
      as "reuses verticality's `Terrain`/`Connector`/`level`" and `WG-11` stage 5 retired
      all of it, so the entry pointed at nothing. In a GRID, "raise a bridge" and "drop a
      wall" are the same act — a cell's passability changing — so a mover is a barrier
      that can CLOSE rather than a piece of moving geometry. It is the only non-monotone
      thing in the model, which is why it is its own object.
      ⚠️ Its safety is a hard gate: the validator proves that from EVERY cell a party can
      reach, an exit is still reachable **with every mover shut**, so no sequence of
      closings can strand anyone. That is strictly stronger than searching orderings and
      costs one reverse flood. A party standing ON a closing mover is not sealed in — they
      step off — so its own cell counts as safe when a neighbour is.
    - [x] **`not` WAS A SILENT LIE, AND IS NOW A COMPILE ERROR.** ✅ `open` never shrinks
      for a door or a gate, in the runtime or the search, so `door.when = "not L1"` reads
      as "shut once the lever is pulled" and does the opposite: opens at the start, stays
      open forever. Nothing said so, and no content had tried it, which is the only reason
      it went unnoticed. `not` is refused on a latching barrier and pointed at `mover`.
    - [x] **`timer`** — *FF7's Temple of the Ancients clock room, Zelda's timed switches.*
      ✅ `Timer { ticks, started_by }` is active for a window after its trigger fires, and
      then is not. Driven by the WORLD tick, so a timed door is as replayable as everything
      else down there. It is the one emitter that leaves the `active` set, so only a MOVER
      may name it (a latching door told to open "while the clock runs" is the `not` lie
      again) and it is refused inside a `seq[…]`, whose log is a record of PRESSES. Its
      safety costs nothing extra: a timer can only act through a mover, and the stranding
      proof already assumes every mover shut.
    - [x] **DARKNESS** — *Blackreach, Grimrock.* ✅ A floor may be `dark`, and then the
      party is only SENT what it can see. ⚠️ A cull, not a shader — the same rule blindness
      follows, because a client told everything and merely declining to draw it is a client
      that can be patched. The Explorer's lantern buys RADIUS
      (`[worldgen] dungeon_dark_sight`, `dungeon_dark_lantern_mult`), which makes the order
      whose whole fantasy is a lantern the answer to an unlit floor.
    - [x] **`pedestal` IS AN ITEM SINK NOW** — *Resident Evil's crests and emblems.* ✅ It
      was in the grammar as an "item sink" and was a walk-over emitter identical to a
      lever. `Pedestal { wants }` names a `Key` placed in the same dungeon: standing on it
      empty-handed does nothing, and what it opens is SOMEWHERE ELSE — a remote effect,
      which is the difference from a door gated on `has_key`, and what makes fetching the
      thing a journey. It wants a KEY rather than a free-text item name so the solvability
      search can reason about it: an unreachable idol is a compile error rather than a
      party sealed in. It does NOT consume the key — the active set is monotone and the
      fixpoint depends on that. A pedestal may also be a bare atom in a condition, which it
      could not before, so the whole object was inert: nothing could name it, and setting
      the idol down opened nothing.
    - [x] **TELEPORT PADS, AND ONE-WAY ONES** — *Wizardry, Etrian Odyssey, Grimrock, Silph
      Co.* ✅ `Teleporter { one_way }`: two pads like a stair, with the stair's one
      constraint dropped, so the ends may sit on the SAME floor — which is what makes it a
      maze tool rather than a way between levels. ⚠️ The link map is DIRECTED, in the
      runtime and in the solvability search alike: if the gate walked a pad in a direction
      the engine refuses it would certify an exit reachable by a route nobody can take, in
      a space with no Town Portal. The two maps are separate implementations of that rule
      and are held together by their observable behaviour at both layers.
    - [x] **A TRAP YOU HAVE ALREADY MET STAYS FOUND.** ✅ Only `shifter_trap_radius` ever
      put a trap in the snapshot, so a party with no Runner never saw one — not even one
      that had just hit them. A corridor was a memory test, and `DG-9`'s disarm was
      Shifter-only in practice. Springing one or reaching for one now marks it found for
      the whole group; a disarmed trap is furniture and stays unmarked.

    - **A trap you already SPRUNG should stay visible to the party that found it.** Only
      `shifter_trap_radius` ever puts a trap in the snapshot, so a party with no Runner
      cannot see one — which means `DG-9`'s disarm is, in practice, gated on having a
      Shifter along, and a party without one can step on the same armed trap twice with
      nothing on screen to say it is there. Small, and it is the difference between "the
      Shifter is better at traps" and "traps only exist for a Shifter".
  - [x] **DG-11 — The delve: a ten-floor rogue-lite dungeon.** ✅ *The delve itself
    ships; what it was waiting on is split into `DG-12`-`DG-15`.* A delve is a dungeon kept out of the world's pool, whose
    floors state their own biome and monster levels, whose fights pay by those levels, and
    whose chests and gathering nodes turn up in different places each run. **The Long
    Stair** is the first (levels 1-100, bosses on floors 2/4/6/8/10, a way home past each).
    Beaten packs get up again, each floor is worth about ten levels, and the corner map
    draws the floor as it is walked.
    Try it with `MELD_DELVE=long_stair`; behaviour in
    [`behaviors/dungeons.md`](behaviors/dungeons.md). Its three open items became their
    own: how players reach it (`DG-12`), tuning the difficulty curve (`DG-14`), and more
    delves picked per run (`DG-15`).
  - **DUNGEON MODE IS THE FIRST RELEASE** (CANON **D26**, owner decision 2026-12-11). The
    game ships as an expedition roguelite down a delve's floors, entered from the Last City;
    the persistent overworld becomes **world mode**, a later release, behind a locked town
    entrance. Each delve floor declares a **goal** that opens its way on: beat the boss,
    beat the clock (running out ends the run like a wipe), or reach a level (every hero at
    least `L`). Behaviour: [`behaviors/dungeons.md`](behaviors/dungeons.md) §Dungeon mode.
    The items below are the work, each with a task on the Golem board.
  - [x] **DG-12 — The dungeon-mode entrance in the Last City.** A district on the travel
    column (with a plain-language purpose, like every district) that starts a delve run for
    the party with `[E]` and no env var. A delve's **way home becomes an extraction**: it
    returns the party to the Last City and banks the backpack. ⚠️ Today a delve exit only
    drops the player back at the overworld spot they entered from (`exit_dungeon`), which
    in dungeon mode is nowhere; that has to change with the entrance, not after it.
    Done when a player in town can walk to it, run a delve and come home with their haul,
    shown by a `qa/` test or a native screenshot.
  - [x] **DG-13 — Floor goals: what opens a floor's way on.** A delve floor declares
    `beat_boss`, `time_limit` (seconds) or `reach_level` (`L`) in its TOML; the server keeps
    the way on shut until it holds; the goal and its progress (time left, heroes short of
    `L`) reach the client. The clock runs on world ticks, starts when the party first sets
    foot on the floor and stops when anyone reaches the way on, and does not pause for
    battles; running out is a TPK (every hero falls, every per-fall cost charged).
    `reach_level` counts every hero and gates **each party on its own**, so in co-op a
    party that qualifies goes on and leaves the rest behind. A floor may declare several
    goals, all of which must hold, and the content gate refuses a combination it can show
    cannot be met. The Long Stair's boss floors move onto `beat_boss` and play exactly as
    today. In co-op the clock is shared: one countdown from the first arrival, and any
    party still on the floor at zero is TPK'd.
    - Landed with DG-12: **The Long Stair** district sends `run.enter_maze {dungeon_mode}`,
      and any way out of a delve extracts to town. Floor goals are validated at build time
      (`check_time_limits` walks a lower bound against `avatar_speed_tiles_per_sec`), gated
      in `meld-dungeon-run`, and fed to the client on `world.floor_goal`. A co-op lobby is
      created for either mode (`lobby.create {dungeon_mode}`), and a clock that runs out
      mid-fight puts the party down in that fight (`Battle::fell_where_they_stand`).
  - [ ] **DG-14 — Tune the Long Stair's difficulty curve.** Play it (the `mcp/` harness),
    record a table per floor here, land tuning in the delve TOML / `balance.toml` with a
    test that holds the intended shape as ratios, and have a fresh party reach floor 10.
  - [ ] **DG-15 — More delves, one picked per run.** At least three delves in different
    biomes, mixing the three floor goals once `DG-13` lands; the dungeon-mode entrance
    picks one per run from the run seed (never a global RNG); `MELD_DELVE` still forces a
    named one; each passes the solvability gate and has been played to its last floor.
  - [x] **DG-16 — World mode's entrance in town, shown and locked.** A separate, named
    entrance for world mode that says it is not open yet; `[E]` on it does nothing else.
    Walking out of the city stops starting a world-mode run, so dungeon mode is the only
    way out until world mode ships. Native screenshot of both entrances.
    - Done: **The Threshold** is the barred world-mode archway and says so; `[ENTER]`,
      the Delve button and every co-op lobby now start dungeon mode; `[T]`'s practice
      dive is a world-mode run and is locked with it. Client-side only: `MELD_AUTOPLAY`
      and the server's world dive (what `qa/` and `mcp/` use) still reach world mode.
- [x] **WG-2 — Random starting biome (except the first run).** Every dive now starts
  in a random biome, *except* an account's very first dive — the gentle Forest-first
  onboarding (fixed biome order + centred area-0), gated on the persistent
  `players.has_dived` flag. `meld-world::section_biome` + `meld-server` `form_run`.
  (Hades/RoR2 model — see [`proposals/worldgen-wg.md`](proposals/worldgen-wg.md).)
- [x] **WG-3 — Randomized biome ordering.** The biome *theme* order is now drawn per
  run from the run seed (uniform per section, no adjacent repeat) while difficulty stays
  a pure function of `distance` — biomes are difficulty-neutral skins (creatures scale via
  `stat_mult`). `meld-world::section_biome`, unit-tested for determinism + variety.
- [x] **WG-4 — Radial spread with Last City always to the west.** The world opens
  outward across ~**340°** and **Last City sits just to the west**, marked by a
  **castle wall + gate** with the city skyline behind it; cross the western border
  and you step **right back into the city** — the one permanent, safe anchor in a
  world that worsens in every other direction. Establishes the city↔maze boundary
  (ties LC-1's presence loop to the maze exit; reframes the Threshold entry).
  **Shipped (screenshot-verified):**
  - **Radial + infinite:** the generated corridor is bent into a ~340° arc around
    the hub (`radialize`: corridor `x` → radius so difficulty is unchanged, lateral
    `y` → angle), and `ensure_frontier` streams new content rings endlessly outward
    keyed off the player's radius (`stream_radial_section`) — genuinely infinite AND
    monotonically harder outward (difficulty stays a pure function of `distance`).
    Unit-tested (`wg4_radial_world_streams_endlessly_outward`). Ground plane follows
    the player so the endless fan always has ground underfoot.
  - **Western anchor:** crossing `west_return_border` (now −20, a deliberate walk
    west across open ground, not an accidental step) returns you to Last City as an
    **instant free extraction home** — you **keep your backpack** (banked to the
    Vault), no channel, no death penalty, no item cost.
  - **The wall + gate:** a real Kenney castle wall (Pirate-Kit stone segments +
    gatehouse + towers/pennants) spans the border, with a **city skyline behind it**
    (towers + crypt buildings) glimpsed through the open gate — so the boundary is
    visible before you cross it. All GLBs sit at `y=0` (no floating).
  - **Biome presentation matches the section:** ground texture + HUD label are keyed
    off the ACTUAL per-section biome (streamed on `TerrainSection.biome`, radial LUT
    in `ground_biome.wgsl`), cross-fading at real section boundaries; each biome has
    its own fill density/props + edge taper (forest→open desert→Ashfall rock).
  **Authored climbable mountains + summit rewards:** the procedural cliff-mesas were
  flattened (they read as an accidental corridor), so verticality is now delivered by
  *intentional* landmark peaks — smooth raised-cosine domes summed into the terrain
  (`meld_proto::terrain::peak_height`, mirrored in `ground_biome.wgsl`), kept under the
  walkable-slope aspect (`PEAK_MAX_ASPECT`) so you climb them (zero collision cost). A
  section's clear-path crest raises one (`path_climb_chance`, out past `peak_min_distance`)
  and CROWNS its summit with a reward — a gate-boss (`peak_boss_chance`) or a guaranteed
  treasure chest. Peaks bend with the fan alongside the chests/monsters and ride the wire
  on `run.started.peaks` + `TerrainSection.peaks`, so ground + entity Y raise together and
  the reward sits on top. Screenshot-verified (a Lv-boss atop a desert mountain).
  `[worldgen]`: `peak_radius`, `peak_min_distance`, `path_climb_chance`, `peak_boss_chance`.
  **Density is a per-AREA question, and the fan distorts it (fixed #217):** bending a
  fixed-width corridor into an arc means anything placed *per unit of corridor* is smeared
  ever thinner outward — at r=230 the arc is ~1400 units across. Both creatures and maze fill
  now compensate (`creature_radial_lane_cap`, `maze_radial_scale_cap`: the corridor is walked
  once per corridor-width of arc). The half that is easy to miss is that **any spacing or
  adjacency check must be asked in the BENT frame**, because corridor `y` is an *angle*:
  comparing raw corridor distance is what made the forest ask for 392 trees and place 90, a
  wood that read as a field. Both checks are indexed (`SpotGrid`/`BlockGrid`), since the world
  streams outward without bound and a linear scan is quadratic in dive depth. Two invariants
  are held by test — density-per-unit-area must not collapse with depth, and no two standard
  spawns sit inside `[ai] group_radius` of each other, because a PACK is the only thing that
  may make a group or the encounter ramp promises duels and quietly hands out fives.
  **A FIELD biome joins the rotation:** the forest's ground, fauna, flora and dungeon pool at
  `field_obstacle_mult` 1.3 instead of 7.0 — grassland you can see across and a wood you
  cannot, which is the contrast the two exist for.
  **Remaining (minor cosmetic):** re-homing biome-seam walls into the radial layout
  (see `proposals/worldgen-wg.md` "Known cosmetic follow-up").
  See [`proposals/worldgen-wg.md`](proposals/worldgen-wg.md); fold into
  [`behaviors/world-generation.md`](behaviors/world-generation.md) when built.
- [x] **WG-6 — The maze holds its terrain at depth: the FRAME fixes.** ✅ *Every bent-frame
  bug in this item is closed. **Density at depth moved to `WG-11`**, where the cell unit and
  the teardrop taper make it a different question with a better answer — see the note at the
  end of this item.* Reported from play: *"every biome just kinda looks like… a
  big open field."* Measured, seed 424242, streamed to d1700 — obstacles per 1000 u² by
  ring: **7.38** at r=40-100 falling to **1.49** past r=800, a 4.5x collapse, mean prop
  spacing 5.9 → 13.0 tiles. Stated the way a player meets it — obstacles within 40 world
  units of `route_point_at(d)`, standing on the world's own route, biome pinned to forest:

  | standing at | before | after | reads as |
  |---|---|---|---|
  | d60 | 69 | **136** | a wood |
  | d200 | 42 | **65** | a wood |
  | d550 | 11 | 11 | parkland |
  | d900 | 3 | 3 | a field with three trees in it |
  | d1200 | **0** | **0** | a plain |

  ⚠️ **Past ~d550 the arithmetic fixes change nothing, because the cap binds either way** —
  so the shallow rings roughly double, every fourth ring stops being a plain, and the deep
  world, where the game is actually played, is as empty as it was. Two bugs, both fixed:
  - *Every FOURTH RING of the world had no terrain in it at all.* `dungeon_every = 4`
    marks every 4th section a procedural dungeon and the maze fill was skipped for one
    ("rooms-and-corridors instead of the scattered fill") — true when a section was a
    20-tile corridor with three rooms, false once WG-4 made it an annular band spanning
    the whole 340°, where two divider walls are a rounding error. Dungeon sections
    averaged **0.167** per 1000 u² against **4.92** for ordinary ones — a **30x** gap —
    and section 16 (forest, the densest fill multiplier in the table) held **29 props
    across 900,893 u²**, a mean spacing of **88 tiles**. The walls are laid OVER the
    biome now, door gaps still on the clear path, so connectivity is untouched.
  - *Density thinned along two axes and only one was compensated.* The arc stretch was;
    the fact that `obstacles_per_area` is a count per SECTION while sections grow from 13
    units thick to 184 by d1560 was not, at all. Their product is exactly the section's
    world area over the base area's, and it now lives in ONE function
    (`maze_fill_scale`) — it had been written twice, in `push_section` and in the Shift's
    `reroll_props`, which is the same one-rule-two-call-sites drift this repo has already
    been bitten by three times. A Shift re-scattering at a stale density is invisible
    until someone measures the ring it landed on.
  - *The guard only covered the shallow end.* `the_world_does_not_empty_out_as_it_fans_
    open` samples to r=280 — inside the radius where the compensation still holds. The new
    guard pins **mean prop spacing** (the quantity a player experiences; a wood has trunks
    4 tiles apart, a plain has them 50) out to d1500, with the biome PINNED so it measures
    the compensation rather than the per-seed biome lottery, plus a vacuity check.
  - ⚠️ *What did NOT get fixed, and why the cap stayed at 24.* The deep ring is still ~3x
    short of the shallow one, and `maze_radial_scale_cap` is the obvious lever — but
    `ensure_frontier` runs **inside the authoritative tick**, and streaming one deep
    section is already a **181 ms stall on a 100 ms tick** at the current cap, over budget
    by 1.8x whenever a player walks into new ground and before any of this was touched. At
    60 it is 372 ms and at 120 it is 652 ms. (World *generation* is not the problem —
    best-of-5 in release is unchanged by these fixes, inside the noise on a shared box; an
    early "4x slower" reading was measurement noise from concurrent runs.) So the cap is
    gated on `SC-2`/`CR-4` taking that stall off the loop — **and it is the wrong lever
    regardless**: the fill is spread uniformly across a ring whose arc is
    ~7,000 units at r=1200, almost none of which any player can reach. The real fix is to
    spend the SAME budget along the route network (`Arena::path` + `corridor_web`) with a
    band width, which buys the density at no extra count at all and grows linearly rather
    than quadratically with depth. Specced in
    [`proposals/world-shape-and-exploration.md`](proposals/world-shape-and-exploration.md) §3.
  - *And the divider walls are no longer walls.* A wall steps `dungeon_wall_radius * 1.8`
    ≈ 2.0 units in corridor y — and corridor y is an **ANGLE**, so at r=1200 that step is
    ~250 world units: a line of rocks a quarter-kilometre apart. Same bent-frame mistake
    the maze fill already learned ("the forest asked for 392 trees and placed 90"): the
    count was compensated, the SPACING never was. Deliberately not fixed by making the
    wall real (a genuine ring wall at r=1200 is ~3,600 props, twice per section) — a
    ring-scale "room" is a category error, and the decision (retire `dungeon_every`, or
    make a procedural dungeon a LOCAL enclosure placed on the route like a DG-3 entrance)
    belongs with `WG-7`.
  - ⚠️ **RE-MEASURED, AND IT IS A MID-GAME PROBLEM, NOT A DEEP-END ONE.** Props on the
    route, 240x240 box, seed 424242: **0.01026/u² at d200 → 0.00069 at d800 (6.7%) →
    0.00005 at d3200 (0.5%)**. The maze is effectively gone within about an hour's walk.
    Creatures decay the same way — 104% of designed at d200, **6% by d3200** — which is
    `CR-4`'s half. The content exists (13,516 creatures and 42,812 props at d3800); it is
    spread around a ring ~19,900 units of arc wide that a ~56-unit corridor walks through.
  - ⚠️ **THE OWNER'S CONSTRAINT KILLS THE NAIVE VERSION: "you shouldn't be able to tell
    you're off trail, otherwise it loses being a maze."** A dense band hugging the backbone
    would OUTLINE the route — you would read the maze by seeing where props thin out, and
    `path_clear_radius` is deliberately 1.9 so the trail is "one trail among the web", not a
    visible lane. Two consequences:
    - **The band is sized by VISIBILITY, not by budget.** It must be wider than the distance
      you see *clearly* (`Look::fog_start`, 200) so its outer edge falls inside the fog and
      no boundary is ever visible. The affordability argument survives that widening intact,
      because the saving was never that the band is narrow — it is that the count grows with
      **route length** instead of with the **arc**: a 400-wide band is ~10% of the ring at
      d800 and ~2.4% at d3200. Linear instead of quadratic is what removes the cap.
    - **It must follow the route NETWORK, not the backbone line**, so the real backbone is
      indistinguishable from any other branch through the dense region.
  - ✅ **AND THE WEB HAD THE SAME BUG AS THE FILL, WHICH WOULD HAVE MADE THIS LOOK LIKE A
    NULL RESULT — now fixed.** Offsets are drawn in WORLD units (`[worldgen] web_offset_min`
    / `web_offset_max` / `web_spur_offset`) and converted through `tangential_scale`, so a
    fork is the same takeable branch at every radius. Measured: median web edge **43-81 world
    units at every depth**, total web per ring **~600-1,024 against 18,000-24,000 before**.
    Guarded by `a_fork_is_a_branch_you_can_see_at_every_depth`, which holds the RATIO across
    depth rather than a length, and fails on the old frame. The spur's *x* kick needed no
    conversion — x is the radial axis and is 1:1 with world. Fifth and last instance of the
    trap in this item. ⚠️ *Noticed while measuring:* `dungeon_every = 4` gives a dungeon
    section NO web at all (`n = 0 if is_dungeon`), so every fourth ring of the world still has
    no branches — the same category error `WG-8`/`WG-11` already own.
  - *The original finding, for the record:* Web trail nodes are offset from the backbone by `wrng.range(6.0, lat)` in
    **corridor** units — and corridor y is an ANGLE, the full ±28 mapping to the full ±150°
    fan. The conversion is `r·half/lateral`: ~3.7 at the hub, ~75 at d800. So the *smallest*
    fork, meant to be a branch you can see and take, is ~22 world units out near the hub and
    **~450 at d800** — already past `fog_start`; the largest is a couple of thousand.
    `web_trails_per_area`'s stated purpose ("an interconnected maze of routes, not one
    lane") holds near the hub and quietly stops being true with depth, which is part of why
    the deep world reads as a straight shot. **Convert web offsets through the arc stretch
    as part of this item**, or "follow the network" samples a network that has already
    spread across the ring.
  - ⚠️ **The detour budget (§4.3) is not the binding constraint it was written to be**, and
    that matters for `WG-7`: measured, ashfall's ranges cost **+7%** route length while the
    baseline is **~5.9x the radial depth in EVERY biome, barriers or none**. The meander is
    what makes the walk long. So a route network is affordable only if it **replaces** part
    of that meander rather than adding to it — the difference between a maze and a long
    corridor with walls.
  - ✅ **AND THE NEAR HALF OF IT WAS A FRAME BUG, NOW FIXED.** The re-measurement above —
    "props on the route, 0.5% of designed at d3200" — is measuring a **cleared swath**, not a
    thin ring. `path_clear_radius` (1.9, deliberately narrow: "was a 4.0 highway that read as
    a corridor") was asked in the CORRIDOR frame, where `y` is an ANGLE, so the tube fanned
    out with depth: **22 world units wide at d60 and 438 at d1200**, swept along the one line
    every player walks. A 240x240 box on the route at depth sits ENTIRELY inside it. Measured,
    forest-pinned, props per 1000 u² by tangential offset from the trail:

    | d | <50u | <200u | <400u | ring |
    |---|---|---|---|---|
    | 200 | **0.0** | 10.3 | 11.4 | 13.1 |
    | 550 | **0.0** | 1.0 | 3.5 | 5.2 |
    | 1200 | **0.0** | 0.0 | 0.1 | 2.5 |

    Fixed by `clear_of_routes`, which measures the tube in WORLD units and is the ONE place
    that rule is asked — it had four copies (sparse scatter, maze fill, the Shift's
    re-scatter, the build refusal), all four wrong the same way. Props within 40 world units
    of `route_point_at(d)`: **d60 38→51, d200 22→40, d550 0→31, d900 0→9, d1200 0→13**, at
    the same prop count (23,901 against 23,913) and perf-neutral (3408 ms against 3371 ms to
    stream to d1200, best-of-3 of best-of-5). Feasibility cannot regress by construction: the
    tube's MINIMUM half-width is unchanged at 1.9, which is what it always was along the
    radial axis; only the sideways excess is gone. Fourth instance of the bent-frame trap.
    **This does NOT complete the item** — it restores the trail to its ring's own density, and
    how much the ring has at depth is still the cap's question and still the band's.
  - ⚠️ *And a TEST was written in the same wrong frame, which is why nothing caught it.*
    `the_way_out_survives_every_shift` corridorized each prop and measured against
    `corridor_path` — the fanned swath rather than the tube a player walks — so it agreed
    with the broken placement and went green for as long as both were wrong. Its
    generation-time twin (`no_obstacle_intrudes_the_clear_path_and_the_ends_stay_grounded`)
    always measured world-against-world and stayed green throughout, which is what proves
    feasibility was never actually broken. New guard
    `the_trail_holds_its_terrain_at_every_depth` holds a band along the trail against that
    ring's OWN density — a ring measurement passed for the whole life of the bug — and proves
    its own non-vacuity by asserting the band it samples sits inside the swath the
    corridor-frame rule cleared. `rect_intrudes_path` had the same mixed frame (corridor
    terrace corners against the already-bent `self.path`) and is fixed too; inert today at
    `terraces_per_area = 0`, which is exactly why it was worth closing before Phase B/C
    inherits a guard that has never rejected anything.
  - ⚠️ **A COVERAGE MEASUREMENT THAT SAID "THE BAND IS ALREADY THE RING" WAS MEASURING THE
    WEB BUG.** Taken naively, a 55-unit band around the route network covers 100% of a ring
    to d550 and 62-90% deep — which would retire the band entirely. It is an artifact: the
    web edges summed into it are 18,000-24,000 units per ring against the backbone's
    222-2,430, because of the corridor-frame web offset above. **Backbone only, the coverage
    is 26% / 15% / 2% / 11% at d200 / d550 / d900 / d1200.** So the band is NOT redundant and
    this item stands — but any coverage number taken before the web offsets are converted is
    measuring the fan, not the trails.
  - ➡️ **DENSITY AT DEPTH IS `WG-11`'S NOW, AND THE ANSWER CHANGES SHAPE.** This item specced
    a **band** of fill along the route network, because the ring's interior is unreachable —
    true of a *ring* world. Under `WG-11`'s cell graph it is the wrong unit twice over, and a
    third thing removes the need for it:
    - **The cell is the natural anchor.** "Fill the cells that are reachable, at biome
      density" falls out of the graph for free, where a band needs a route-relative sampler
      that `WG-11` would immediately replace.
    - **More of the world becomes worth visiting**, so the premise weakens: dead ends hold
      dungeons, three boss arenas sit at unknown bearings, and exploration is the point.
      Thinning everything but the through-route would starve exactly the ground that design
      wants people wandering into.
    - **The taper attacks it from the other end.** Deep rings get SMALLER instead of
      quadratically larger, so the density deficit and the `maze_radial_scale_cap` pressure
      both shrink without spending a prop. The band was buying what the taper gives away.
    ⚠️ **What survives intact is the owner's constraint** — *"you shouldn't be able to tell
    you're off trail, otherwise it loses being a maze"* — and it gets EASIER: per-cell density
    is not a corridor of props hugging a line, so there is nothing to outline the route with.
    It is carried into `WG-11` as an invariant rather than left in this item's bullets.
    ⚠️ And the ring is still ~8x thinner deep than shallow, with the cap at 24 gated on
    `SC-2`/`CR-4` taking the `ensure_frontier` stall off the tick. That stays true; it is just
    no longer this item's to answer. Creature density decaying the same way (104% of designed
    at d200, 6% by d3200) is `CR-4`'s.

- [ ] **WG-7 — The world is radial; the regions and the routes should not be.** Not a bug
  — a decision about what the world *is*, which is why it is not folded into `WG-6`. Today
  a section is a radius band spanning the entire 340° arc and biome is drawn per section,
  so **every angle is the same content**: two players walking out on different bearings see
  statistically identical worlds, there is nothing to walk *toward*, and "exploring" reduces
  to holding W. Biomes are 20-180 units thick, so a biome is a stripe you cross rather than
  a region you are *in* — which also defeats the per-biome density contrast `WG-6` protects,
  since open grassland versus a wood you cannot see across only lands if you are in one long
  enough to notice. **Direction (the owner's): keep the WORLD radial — CANON §B, distance
  *is* difficulty, is load-bearing and does not move — and make the REGIONS shaped and the
  ROUTES obstructed, so you walk around rivers and mountain ranges to reach the end of the
  world.**
  - ✅ *The REGIONS half ships.* [`meld_proto::regions`] partitions the fan into cells with
    adjacency, and a biome is a property of a CELL rather than of a radius band — so "every
    angle is the same content" is no longer true: measured over eight seeds, a full circle at
    fixed radius crosses 2-4 biomes at r=400 and 6 with 51-61 boundaries at r=3000, against
    1 and 1 before. Cell area is held roughly constant as the fan widens (8 cells around the
    arc at r=400, 65 at r=3000), so a biome is a region you are *in* rather than a stripe you
    cross, which is what the per-biome density contrast `WG-6` protects needed to land. The
    same decomposition is the substrate the Shift's blast radius, an anchor's hold and the
    carved routes will read. **Still open, and why this stays unchecked: the ROUTES half** —
    ranges and ravines drawn along cell boundaries, with passes and through-dungeons, so you
    walk *around* terrain instead of over it.
  - ⚠️ **AND THE GATE DOES NOT EXIST — the gatekeeper is avoidable.** A `Seam` is created at
    every biome border with a gap on the clear path and a gatekeeper standing in the door,
    but seams are **cleared** in the radial world (`self.seams.clear()` — "straight-wall
    biome seams don't survive the bend"). The source states the consequence plainly: *"the
    boundary is just a cross-fade + a Gatekeeper **you can round**."* So the boss spawns on
    your route and you walk past it, and `AGENTS.md`'s "a Gatekeeper is guaranteed" is true
    about SPAWNING rather than about fighting. Making it mandatory is now buildable because
    ranges are impassable — see **`DG-8`**, where the three dungeon kinds collapse into one
    mechanism: a range across the route whose only passage is a through-dungeon with the
    gatekeeper inside it. Mandatory by construction, not by a rule.
  - ⚠️ *The finding that reframed it — **now partly answered, and this note was stale for
    several merges.*** It read: *every source of impassable large-scale terrain is set to
    zero* (`terrain::CLIFF_HEIGHT = 0.0`, `[worldgen] terraces_per_area = 0.0`,
    `max_level = 0`), so nothing could stop you or make you turn and a mountain was
    something you walked *over*, never *around*. **Those three constants are still zero,
    but the conclusion no longer holds:** `WG-7`'s first barriers ship — **RANGES** are
    linear-falloff capsules steeper than `WALKABLE_SLOPE` by construction (so impassable,
    and `astar_route` goes around them), and straits, bays, lakes and rivers block through
    the same `Shore::is_land` every mover asks. What is still missing is not barriers but
    their ORGANISATION: they are rolled per section rather than drawn along cell boundaries,
    so the world obstructs you without yet offering *a small number of real routes* to the
    end of the world.
  - ✅ *And each biome now mazes with its own PRIMITIVE* (owner's direction: "Field and
    Desert should feel wide open… Ashfall should basically feel like ranges of mountains…
    forest style should use their trees… mires should use water and trees… tundras should
    use trees and mountains"). Measured, five seeds streamed to d900, biome pinned:

    | biome | ranges | props | basins | props/u² on route | walk ÷ depth |
    |---|---|---|---|---|---|
    | field | 17 | 17,983 | 20 | 0.00065 | 5.94 |
    | desert | 7 | 11,420 | 15 | 0.00041 | 5.99 |
    | forest | 37 | 90,605 | 17 | **0.00321** | 5.78 |
    | ashfall | **93** | 33,965 | 11 | 0.00101 | 6.38 |
    | tundra | **55** | 51,828 | 29 | 0.00183 | 5.99 |
    | mire | 15 | **93,181** | **65** | **0.00336** | 5.89 |

    Ashfall's scatter was *thinned* as its ranges rose, because a choked rock field and a
    wall of mountain are two different biomes; the tundra is the one that mazes with both.
    Held by `each_biome_mazes_with_its_own_primitive` as ORDERINGS, never values.
  - ⚠️ *The detour budget (§4.3) is not the binding constraint it was written to be.* It
    exists so barriers cannot tax the walk — measured, ashfall's ranges cost **+7%** route
    length (6.38 against a 5.78-5.99 baseline). But **the baseline itself is ~5.9× the
    radial depth in every biome, barriers or none**: the meander is what makes the walk
    long, not the terrain. So a route network is affordable *only if it replaces part of
    that meander rather than adding to it* — which is the difference between a maze and a
    long corridor with walls, and wants deciding before the routes half is built.
  - *And the machinery is already built and already correct.* `terrain::height` is a pure
    function of world position with a per-run offset (**the terrain is already 2D, not
    radially banded** — only the biome skin and the props are); `routable`/`walkable` are
    slope thresholds over it; and `Arena::astar_route` already routes the guaranteed
    backbone **around** unroutable ground *honestly*, costing each edge along its BENT arc
    so it cannot leap a 2u cliff ring where one corridor cell spans hundreds of world units.
    Feasibility-by-construction already survives detours. The mesas were switched off for a
    **rendering** reason — a vertical face stair-steps on the coarse ground grid — so the
    blocker is how a cliff is DRAWN, not the world model.
  - *Measured, before designing on top of it:* share of a 1200x1200 patch that
    `terrain::routable` refuses — **0.00%** as shipped (no point in the overworld is
    unroutable, so no barrier of any kind exists), **1.05%** with the old mesas switched
    back on at their original mask, **6.73%** with the mask widened. So the old mesas were
    mechanically pointless as well as ugly — at 1% coverage you never walk around anything
    — and widening only yields *more scattered blobs*: an isotropic threshold over a sum of
    sines cannot make a long connected ridge with a pass in it at any amplitude. **A
    barrier therefore has to be STRUCTURED** (a range spine, a river channel) and carry a
    **guaranteed pass** like `Seam` does — which also makes coverage free of feasibility
    risk, instead of rolling dice against the route and relying on `generate_with`'s twelve
    terrain-offset re-rolls to notice a sealed one.
  - *Water first, and LAKES before rivers — ponds already exist, they are just capped at
    puddle scale.* `pond`/`bog_pool`/`frozen_pond` are real placed obstacle kinds (the
    field/forest scatter list is `["tree", "boulder", "pond"]`; the **mire's whole fill is
    `bog_pool`**), so impassable water as terrain is shipped and already reads well. But
    every scatter and fill placement draws `radius` from `obstacle_min_radius` …
    `obstacle_max_radius` = **1.1-2.8**, so **the largest body of water in the game is 5.6
    units across.** A lake is that same primitive with a bigger radius, and it is nearly
    free to draw: water already renders as `hd2d::blob_mesh(28)` ("organic pool outline,
    not a circle") scaled by `r * 2.0` with the animated per-biome material — no new mesh,
    material, shader or collision path. A river is *not* free the same way (the blob scales
    uniformly, so a channel needs its own geometry), which is why lakes come first. A lake
    is also the **best-behaved barrier for the detour budget**: convex, so routing around
    one costs `πr / 2r` = **π/2 ≈ 1.57x** the straight line, bounded — where a ridge or a
    river can force an arbitrarily long detour.
  - ⚠️ *But you cannot just raise the radius, and it is measured.* `BlockField::new` sets
    its spatial-hash cell from the **largest radius in the world** (`cell =
    (max_radius * 2).max(8.0)`), so one big body coarsens the grid for every prop
    everywhere and pushes `blocks()` back toward the linear scan whose removal is
    documented three lines above it (the pass that cost 1.7 s a tick). On a world streamed
    to d1300 (23,069 props, 11,836 creatures), adding **one** water body parked at
    (9000, 9000) where it blocks nothing: baseline **15.8 ms** per tick → r=30 **15.5 ms**
    (free) → r=80 **18.0 ms** → r=150 **23.6 ms (+50%)**. So water up to ~60 units across
    is free today; larger needs `BlockField` to bucket by **radius tier** first. And that
    is required for the deep world — at r=1200 the arc is ~7,000 units, so a lake that
    gates anything is hundreds of units across. Same shape as the density bug above: a
    fixed size in a world whose scale keeps growing.
  - *A barrier must be placed BEFORE the path.* Obstacles are currently *rejected* from the
    clear-path tube, so a lake placed by the ordinary scatter would never cross your route
    and never make you turn — it would be scenery you walk past, which is what a pond
    already is. Barriers get placed first and the route drawn around them.
  - *Water can BE the region boundary.* A connected lake+river network partitions the ring,
    which is the "regions with shapes" idea below achieved through topology rather than a
    separate biome field — one system, two jobs, and a boundary you can see and stand on.
    That is also the sharper feasibility hazard: connectedness is what water *is*, and a
    connected impassable network is exactly what disconnects a graph, so fords and
    isthmuses must be generator-level guarantees rather than repairs.
  - *Rivers next, and they dodge that art bug — the rendering already ships.* A river is a
    depression, a water plane and a ford, so no vertical face for the coarse ground grid to
    stair-step. And there is nothing to draw: water is already **animated textured ground
    geometry** (`WorldAssets::water_mats` → `MeshMaterial3d`, swept by `animate_water`), in
    three biome-shaped variants — `pond`/`ground/water_clear.png`,
    `bog_pool`/`water_bog.png`, `frozen_pond`/`water_ice.png` — so a channel takes its
    region's own water tile for free (ice through tundra, bog through mire), and
    `water_mat` already falls back to `pond` for an unknown kind, so a new `river` renders
    on day one. There is even `models/nature/cliff_waterfall_rock.glb` for a channel
    crossing elevation, and the mire's whole fill is already impassable water — "a flooded
    region you route around" is shipped and played, just scattered into pools instead of
    drawn into a channel. **The barrier is new; the rendering is not.** It is also the
    stronger barrier: a mountain gives a detour *around*, a river gives *"follow it until
    you find a crossing"*, which is the lateral decision the world has none of. What is new
    is the construct — `height` is a sum of sines and has no long connected channels, so a
    river wants a seeded polyline / ridged-noise channel with a signed distance folded into
    `routable`; A* then handles it for free, and the fords are the gaps. Same contract the
    existing `Seam` already honours, generalized from "a ring wall with one door" to "an
    arbitrary barrier with a pass." Mountains return as `CLIFF_HEIGHT` raised **and widened
    into ranges** (a range is what you walk around; a butte is what you walk past), gated on
    cliff-face rendering. `WG-5` is the same feature from the content side.
  - *Regions with shapes = biome as a 2D field, the same pattern `height` already uses:* one
    pure function of world position, mirrored between Rust and the WGSL ground shader,
    seeded per run. The client is closer than it looks — `ground_biome.wgsl` **already picks
    biome per fragment from world position** and cross-fades; it just resolves it through a
    32-entry `rings: array<vec4<f32>>` of `(outer_radius, biome)`. Replace the ring lookup
    with `biome_at(x, z)` and the table goes away. Voronoi gives a guaranteed minimum region
    size (regions with real extent) and the cross-fade free via distance-to-second-nearest.
    `[biome_gate]` stays a **radial gate**, so the on-ramp and CANON §B are untouched.
  - ⚠️ *Costs to accept first.* **The Shift is radius-banded in the renderer as well as the
    model** — `apply_shift` retiles a section span and re-sends `world.terrain_section`, and
    the shader relies on a region being an annulus, so CANON §W2's granularity, its
    rendering, and §W5's span-based replay log all move. And **props/creatures are placed
    per section from that section's biome**, so a section becomes a patchwork and
    `creatures_for_biome`/`resources_for_biome`/`fill_kind_for_biome` get asked per
    placement — mechanical, but at every placement site.
  - *Give the fan a COASTLINE (the ocean).* Measured at seed 424242 to d600: the arc is
    340°, the wedge behind Last City spans **20°**, there is **zero** content outside the
    fan (0 obstacles / 0 creatures / 0 nodes of 11,704 / 3,745 / 36), and the movement
    clamp is a **SQUARE** (`x_min`/`x_max`/`lateral` = ±rmax) rather than the arc — so a
    player can walk off the side of the world into empty ground until an invisible
    rectangle stops them. A boundary nobody can see does not exist to them. The version
    worth building is the fan's **coastline**, not a backdrop behind town: the fan has two
    edges at *every* radius, so one body of water runs out along both and closes behind the
    city where they meet (Last City at the head of a bay). Nearly free — an ocean is **pure
    boundary**, the best case for the edge representation above (2,110 rim colliders +3%
    against one filled disc's +63%), and the animated water already ships in three
    biome-keyed variants. It also retires a magic number: make **the shore** the
    west-return instead of `west_return_border = -20.0`, an invisible line in an empty
    field. ⚠️ Two limits: it is a **frame, not a destination** (it says which way is out;
    nothing to walk toward), and **the coastline may never be seen** — all content is inside
    the fan and the clear path runs radially, so nothing draws a player sideways. Behind the
    city it pays immediately; along the arc edges it only pays once this item's angular
    structure gives a reason to travel laterally. Ocean and wedges are complements.
  - [x] *SHIPPED — **CONTINENTS**: the fan is no longer one landmass.* The coastline below
    gave the world an edge; this gives it INTERIOR structure, which is the half that
    changes how you walk. One early return in `coast::is_ocean` — *inside the arc, land,
    always* — was what made the whole fan a single continent: every bearing solid ground
    from the hub to the frontier, and the only reachable water the framing gap behind Last
    City. A [`Strait`](../shared/meld-proto/src/coast.rs) is an inland sea filling an
    annular sector (a radius band × a span of bearing) pierced by **isthmuses**; the
    continent is the land between two of them.
    - *It is a TERM IN `sea_depth`, not a second answer beside `is_ocean`* —
      `sea_depth_with` is `max(ocean, strait)`, a signed-distance union, and
      `strait_depth` is a `min` of three **world-unit** margins with the angular span
      multiplied by `r` into an arc. That keeps the field continuous, so the ground
      shader's beach ramp still has a gradient to ramp over; a BOOLEAN strait would render
      as the vertical wall of water this file already shipped once (#307).
      `a_straits_shoreline_has_a_beach_rather_than_a_cliff` holds it to 0.5-unit steps.
    - *Which is also why it was cheap:* four systems already read `coast` rather than
      keeping their own shoreline, so carving here bought all of them — `astar_route`
      land-checks every bent edge and bends to an isthmus **by itself**, `apply_move`
      collides against the same predicate, and both ground shaders already tint and ramp
      the signed field. Still **analytic**, so `BlockField`'s cell is untouched.
    - *Feasibility is by CONSTRUCTION, and it is what makes this not the retired `Seam`.*
      A seam was a full-width wall with ONE door and was removed for funnelling the world
      into a corridor. A strait's span always stops `STRAIT_FAN_MARGIN` of arc inside the
      fan (so you can round either end) and always carries isthmuses at least
      `MIN_BRIDGE_HALF_WIDTH` wide — **four ways past every barrier**. So meeting a coast
      is a decision: cross where you can see, or follow the shore to a crossing you
      cannot. That lateral choice is the thing a purely radial world has never had, and it
      is the first time two players walking out on different bearings see different
      worlds — this item's opening complaint. A strait that would fail
      `strait_is_crossable` is not cut at all: no barrier beats a sealed one.
    - *A strait fits inside ONE section's radius band*, with dry shores either side, which
      is what gives A* two land endpoints to route a crossing between. Straits start at
      `STRAIT_MIN_REACH` so CANON §B keeps the on-ramp.
    - ⚠️ *Three latent bugs it made visible rather than caused.* **Creatures did not
      respect the shoreline** — `apply_move` ran candidates through `t_walkable` (terrain
      AND coast) while `step_creatures` checked obstacles and elevation only, the same
      one-rule-two-call-sites split as the wall-collision line that stopped creatures and
      let players walk through. **The obstacle retain was two byte-identical copies**
      (`radialize` / `ensure_frontier`), so the sea test would have gone into one of them;
      it is `retain_placeable_obstacles` now. And **`nudge_to_walkable` did not mean dry**,
      so a chest nudged off a cliff could land in the sea.
    - ⚠️ *A fix for the sea must not quietly become a fix for terrain.* The first attempt
      nudged creatures with `nudge_to_walkable`, which also pulls them off CLIFFS — which
      they have always been allowed to stand on — and that moved every creature in every
      seeded world; three unrelated pack/formation tests went red proving it. Creatures get
      `nudge_ashore` (water only), and placement rejects a wet spot where it already
      rejects a crowded one, so the spot grid stays consistent and no post-hoc nudge
      disturbs the spacing that check exists to protect.
  - [x] *SHIPPED — **the coast has a shape**, and **inland water**.* Three more terms in the
    same signed field, which is why each was nearly free.
    - **Bays and isles are one primitive** (`coast::Lobe`, a disc that edits the shoreline;
      `LOBE_BAY` adds water, `LOBE_ISLE` adds land). A bay is the best-behaved barrier
      available — convex, so routing around costs a bounded π/2 ≈ 1.57x — but it carries no
      isthmus, so it is bounded to `BAY_LAND_SHARE` of the local half-arc and always leaves
      dry ground to the fan's centre line. ⚠️ It needed an ABSOLUTE cap too: the share is a
      share of the half-arc, which grows linearly with depth, so at r=2000 a 0.30 share is a
      1,500-unit "bay" that no `nudge_ashore` can walk a creature out of — and a creature was
      found standing in exactly that. An isle is honestly scenery; it stands outside the fan.
    - **Inland water is nine names and two mechanisms** (`coast::Basin` standing,
      `coast::RiverNode` flowing). Neither has a `kind`, because the names are emergent: size
      makes a pond a lake, **slope makes a lake a bog** (a basin fills to the terrain's own
      CONTOUR, so the same level floods wide over flat ground — nothing authored a marsh),
      biome names an oasis and an ice tarn, and a lagoon is a basin whose contour reaches the
      sea. Same discipline CANON D21 sets for `Structure`.
    - **The laws hold by construction.** A river is gradient descent on `terrain::height`, so
      it runs downhill because that is the generator's only move; it ends at the sea or in a
      hollow it cannot climb out of, and such a hollow IS a lake. Fords are a cadence, not a
      roll — connectedness is what a river is, and a connected impassable line is what
      disconnects a world.
    - ⚠️ *`Shore::sea` vs `Shore::water` is load-bearing.* `sea` drives the ground's dip
      toward a globally-zero sea level; a basin sits at its own elevation with its hollow
      already in the heightmap, so folding it in excavates every lake below its own bed.
    - ⚠️ *Two bugs worth remembering.* The route-avoidance check compared the CORRIDOR-space
      path against WORLD-space water, silently always passed, and put the clear path in a
      lake at the same waypoint three runs running. And the first fix for it — bounding every
      body to its section's band — passed the entire suite while cutting a world from 13-15
      lakes of mean radius ~115 to **3-5 of radius 44**, because every assertion only asked
      whether water existed. The floors are measured now.
  - [x] *SHIPPED — the coastline and the peninsula, as one shared constant.*
    [`meld_proto::coast`](../shared/meld-proto/src/coast.rs) owns the shoreline **and the
    neck**, because the geometry is authored in two scenes that cannot see each other (the
    arena is server truth; Last City is a separate `Screen`) and two hand-placed shorelines
    drift exactly the way every other duplicated rule in this repo has. The sea is an
    **analytic boundary, never colliders** — so it is O(1) to ask, and it never touches
    `BlockField`, whose cell is sized from the largest radius in the world (one r=150 disc,
    parked where it blocked nothing, measured **+63%** on the creature tick; an ocean made
    of geometry would have been the most expensive object in the game).
    - *The neck is not authored as a width — it falls out of the geometry.* Near the hub
      the western gap is a narrow wedge, too tight to hold a channel, so the land closes
      across it. That bridge IS the neck, it is the only way in or out on foot, and it is
      why the city is defensible — a siege (`BD-4`/`BD-8`) has exactly one axis.
    - ⚠️ *The arc had to widen, 340° → 300°.* **A peninsula is not expressible at 340°**:
      the gap's half-width is `r·tan(gap_half)`, so at r=30 it was `30·tan(10°)` ≈ **5.3
      units** — the fan came around to within a few units of due west and there was no room
      for a sea beside the neck at all. The world loses 12% of its angular extent; density
      per unit area is preserved (the compensation rides the arc) and is in fact a small
      **win** at depth, since a narrower fan means less arc-stretch and the cap binds later.
    - *The channel is a guarantee, not a tuning accident.* The spit is bounded to
      `CHANNEL_LAND_SHARE` of the local gap, so there is open water on both flanks at every
      depth it exists — whatever the arc is retuned to. The first draft authored a fixed
      width and silently swallowed the sea near the neck (7.6 units of water at d=50); the
      test caught it. Same discipline as the clear path's guaranteed route and the `Seam`'s
      guaranteed door.
    - *Placement needs no rejection pass.* `radialize` clamps every bent position to
      `|theta| <= arc_half`, and the fan is land by definition — so nothing the world places
      can land in the sea **by construction**. Held by test anyway.
    - *Movement and routing go through the one funnel:* `t_walkable` gains `on_land`, and
      `astar_route`'s cell and edge tests gain the same predicate, so the guaranteed
      backbone bends around water exactly as it bends around cliffs. No second copy of
      "what blocks".
    - *The client mirrors it from the same module* — the ground shader carries `coast` /
      `coast_w` in its uniform (fed from the server's own arc) rather than baking the
      numbers, so **the sea the player sees is the sea the server collides with**. The sea
      bed drops away from the shore so water sits visibly below land, with a pale surf line
      at the waterline so the shore is something you can aim at.
    - [x] *Last City's own scene has its coast.* The city is laid out in its own
      coordinates and cannot sample `is_ocean` (its ground is a hand-placed plaza, not the
      world's terrain), so it takes its shoreline from `coast::CITY_SHORE_HALF_WIDTH` /
      `CITY_TIP_REACH` — water on both flanks and ahead past the tip. The constants are
      held against the real spit by `the_city_actually_fits_on_its_own_spit`, which is what
      keeps this from being a second hand-placed shoreline that drifts from the world's.
      ⚠️ The water sits just ABOVE the grass, not below it: the city's ground plane runs
      well past the shoreline, so water tucked underneath is simply invisible — which is
      how the first attempt shipped.
    - ~~🟡 *Not done: Last City's own scene has no coast yet.*~~ It is laid out in its own
      coordinates, so painting the world's sea into it would put water through the plaza.
      The neck and the channel are walked in the ARENA, which is where this ships; giving
      the city scene its matching shore is follow-up.
  - *And the form the ocean should take: **Last City as a PENINSULA**.* Strictly better
    than "water behind the city", because it answers that idea's own objection — a coast
    along the arc edges would be seen by almost nobody, while a peninsula puts the coast
    where the player stands **every run**. The geometry already almost is one: the fan is
    340° centred east and the gap is 20° centred west, so the city sits in a *notch with
    world on both sides*; fill that wedge and everything beyond the fan with water and the
    city is a spit reaching west into open sea, with the fan's two edges (±170°) as its
    coastline — and **the neck is the hub itself**, already where every run begins, so the
    Threshold becomes a geographic fact rather than a UI affordance. The fiction pays for
    the geometry: a peninsula is *defensible* (water on three sides, one landward
    approach), which is a reason for this to be the *Last* city — and it pre-loads
    `BD-4`/`BD-8`, where the neck is the siege front and the only axis an assault can come
    from. ⚠️ **The city is a SEPARATE SCENE, not continuous world** (`Screen::City` has its
    own scene/move/camera; `EnterMaze` is a screen transition), so the peninsula is
    authored **twice** — city coast and arena water — and the two must agree or the illusion
    breaks the moment you dive. Same drift shape as the `terrain.rs` ↔ WGSL mirror: **put
    the coastline behind one shared constant.** Two calls: is the neck a walk you make every
    run (proposed *no* — keep `Enter` as the fast path, let the neck be the diegetic route,
    as the Threshold already works), and a city on a peninsula is a **port**, so say no to
    boats on purpose rather than by omission.
  - *The constraint that makes it fun rather than a tax:* **a detour budget.** Route length
    to depth `d` must stay under a bounded multiple of `d`, held by test across seeds — a
    barrier that cannot be afforded is not placed. Depth is already a time sink (a
    continuous expedition reaches only ~d1150 in four hours), so unbounded detours turn
    "walk around the mountain" into a toll. Paired with `WG-6`'s criterion (props in view
    along the route must not collapse with depth), those two pin both halves of "it feels
    like a place": the ground has things on it, and the ground makes you turn.
  - Full design in
    [`proposals/world-shape-and-exploration.md`](proposals/world-shape-and-exploration.md) §4.
- [ ] **WG-8 — Overworld dungeons: maze regions assembled from authored parts.**
  ⚠️ **ABSORBED BY `WG-11`** — this is the MICRO half of that design (authored parts inside a
  pass), and its macro assumptions (bounded regions dropped into otherwise-open ground) are
  superseded by the cell-graph maze. Build it as `WG-11` stage 6, not on its own.
  A maze
  does not have to be a global property of a biome. Making dense fill *impassable*
  everywhere would turn the overworld into corridors — but that only follows if density is
  global. **Bounded regions with derived openings** answer it: a biome feels like a maze
  *in some spots* and stays open elsewhere. A region is assembled from **authored design
  parts** laid out so it can only be entered and left through a **few openings derived when
  it is put together** (Diablo's trick: preset pieces give authored legibility, derived
  connections stop it being the same place twice). Explicitly **not a sublayer** — you do
  not descend into it and the rest of the world does not unload.
  - *The substrate already exists and already makes the right guarantee.*
    [`meld-dungeon`](../server/crates/meld-dungeon/) is a glyph-grid + legend format with a
    parser, semantic checks and a build-time-compiled content pool
    (`meld-dungeon-content`). Its headline check is a bounded fixpoint growing `active`
    (emitters reached) and `open` (barriers whose condition holds), re-flooding
    reachability until nothing changes, proving *some* order of operations opens a route
    from entrance to exit — because "a dungeon is a committed space, so an unsolvable one
    would be a trap with no way out, so this is a hard gate." That is exactly "a couple of
    defined ways in and out, guaranteed to connect", already built.
  - *What changes:* **openings replace stairs** (no floor stack, so the `>`/`<` pair check
    becomes a boundary-opening check, derived at assembly); and the guarantee gets
    **stronger** — a descent dungeon is DIRECTED (enter → clear → exit) while an overworld
    region is **permeable** (in from the north, out to the west, or cut through as a
    shortcut), so the query becomes **all-pairs reachability between openings**. Still a
    hard gate: a region you can enter and not leave is a trap in the middle of the world.
  - ⚠️ *Prefabs are rectangular and this world BENDS.* A glyph grid is an array in some
    frame; corridor `y` is an ANGLE, so a part laid out naively at r=1200 is smeared into an
    arc. Same mistake the repo has now made three times — the tree spacing that asked for
    392 and placed 90, the creature grouping, and `WG-6`'s dungeon divider walls that are
    currently a line of rocks ~250 world units apart. **The assembler lays parts out in
    WORLD space, or bends per cell.**
  - *Two properties easy to miss:* **co-op works inside it with no instance transition** —
    it is just world, so it is in the snapshot, the interest cull and `check_touch`, and
    `join_battle`/`watch_battle`/clash markers all already apply, where a `DG-3` descent
    dungeon is its own space a teammate outside cannot see or join. And **"in some spots" is
    load-bearing for PERFORMANCE too**: a maze region is far denser in blocking props than
    open ground, and prop density is what makes `blocks()` expensive, so bounded regions are
    affordable where carpeting the world would not be.
  - *This REPLACES something broken rather than adding beside it.* `dungeon_every = 4` makes
    every fourth RING a procedural "dungeon" whose divider walls are a rounding error across
    340° of arc (`WG-6` measured those rings 30x emptier than ordinary ones, and concluded a
    ring-scale "room" is a category error whose fix is *retire it, or make it a LOCAL
    enclosure on the route*). This is that second option: retire the ring-dungeon, put
    prefab maze regions in its place.
  - *Open:* **on the clear path or off it** — on-path is a GATE (mandatory, tuned for
    everyone), off-path is OPTIONAL content that can be harder and pay better, like side
    terraces and treasure already do; default proposed **off-path/optional**, with a
    mandatory one at a biome seam later where a pass and a Gatekeeper already exist. Also:
    does region size ride depth (the same trap as `WG-6` — a fixed size in a world whose
    scale grows is negligible at r=1200, where the arc is ~7,000 units), and do parts carry
    authored encounters or take the normal distance-driven placement (CANON §B).
  - Full design in
    [`proposals/world-shape-and-exploration.md`](proposals/world-shape-and-exploration.md) §5.
- [ ] **WG-5 — Mountains as a content pillar (the "new dungeon").** 🟡 *Backlog.* WG-4
  shipped authored climbable mountains as **landmarks** — a raised dome with a single
  boss/chest on the summit. The bigger idea: promote a mountain into a **destination
  with its own content**, the open-air sibling of a WG-1 dungeon. A climb becomes a
  multi-stage ascent (switchback route, mid-slope guardians/elites, environmental
  hazards, a real summit encounter + reward tier that scales with the peak's distance),
  a **committed space** you enter and clear rather than a prop you walk over. Likely
  reuses the DG authored-space substrate (glyph-grid/manifest for the climb route +
  placed encounters) projected onto the terrain dome, minus the enclosed walls. Design
  TBD — fold into [`proposals/verticality.md`](proposals/verticality.md) +
  [`proposals/dungeons.md`](proposals/dungeons.md) when picked up. Depends on the DG
  space runtime (DG-3) for the encounter/space model.

- [ ] **WG-9 — A vocabulary of landforms (mesa, butte, hoodoo, arch…).** 🟡 *Backlog —
  captured from the owner's direction, explicitly for a future build.* Named rock
  formations as terrain vocabulary: **mesa, butte, hoodoo, sea stack, arch/natural bridge,
  wave rock, columnar basalt, volcanic plug, glacial erratic, inselberg.**

  **Why it is not `WG-6`/`WG-7`, and why it matters:** those two are about *walls* and
  *routes* — making you turn. This is about **silhouette and navigation**. Field and desert
  are now deliberately the most open biomes in the game (measured 0.00065 and 0.00041
  props/u² on the route, against a wood's 0.00321), and open country needs landmarks to be
  *interesting* rather than merely *empty*. A mesa visible two sections away is a thing to
  steer by and a place to remember; it must NOT become a maze wall, or it contradicts
  "field and desert should feel wide open". Landmarks also already carry a reward
  affordance — an authored peak is crowned with a boss or a chest on its summit.

  **Ten names, four mechanisms** (the `Basin`/`RiverNode` discipline — do not build ten
  systems):
  - **Flat top + steep sides** — mesa (broad), butte (narrow). One primitive, different
    footprint. This *is* the retired terrace, done properly.
  - **Spire** — hoodoo, volcanic plug, columnar basalt (a *cluster* of spires), sea stack
    (a spire standing offshore; `coast::LOBE_ISLE` already places offshore land).
  - **Steep dome** — inselberg: the existing `terrain::peak_height` raised-cosine dome with
    its walkable cap (`PEAK_MAX_ASPECT`) lifted, so it is climbed at a cost or not at all.
  - **A placement rule, not geometry** — glacial erratic: an ordinary boulder prop authored
    deliberately *out of biome* (granite sitting on tundra flat). Costs no new machinery at
    all; it is a scatter table entry and a story.

  ⚠️ **Two of the ten cannot be a heightmap, at any resolution.** `terrain::height` is
  single-valued — one y per (x, z) — so an **arch** (a hole under it) and a **wave rock**
  (an overhanging face) are not expressible as a height field. They need real geometry, or
  a trick. The trick may be cheap for the arch specifically: `terrain::bridge_surface`
  already draws a raised walkable deck with a void beneath it (water renders under the
  parapets), so a natural arch is close to *a bridge whose abutments are terrain* — shipped
  code, reused.

  ⚠️ **The prerequisite is a RENDERING problem, and it is the same one that retired the
  mesas.** Quoting the source: *"even sparse, they rendered as stair-stepped blocky WALLS
  (the coarse ground grid can't smooth an 11u vertical face)."* Every flat-top and every
  spire form hits exactly that. Measured (`proposals/world-shape-and-exploration.md` §4.0a),
  the cliff mask, slope collision and A* routing **all still work** — so this is not "the
  world needs new geometry", it is *how a vertical face is drawn*, which is a much smaller
  problem. Settle that before authoring any of the forms above.

  Biome fit, so each formation reads as somewhere: mesa/butte/hoodoo/wave rock → **desert**
  (the high desert this vocabulary comes from); columnar basalt + volcanic plug →
  **ashfall**; sea stack → any **coast** (straits and bays exist now); glacial erratic +
  inselberg → **tundra**. Note this gives the two *breather* biomes their identity without
  spending any of the openness that makes them breathers.

- [ ] **WG-11 — The client render budget, and the instrument to see it.** 🟡 *Opened by
  `#337`, which raised two of these numbers without being able to measure the effect.*

  ⚠️ **NOTHING HERE MAY BE TUNED THROUGH AN INSTRUMENT THAT HAS NOT BEEN CHECKED.** This
  repo has now paid FOUR times for exactly that (`MELD_GEAR_TIER` inert for a release while
  conclusions were drawn through it; the MCP harness reporting an empty backpack whatever
  you carried; and both render flags below). The instruments exist now — see the ✅ item —
  but the standing rule is the one that survived: **uncap, verify the flag moves something,
  and prefer a same-process A/B** before believing a number.


  - ✅ **The instrument exists now, and TWO-THIRDS OF IT WAS LYING.** `MELD_FPS=1` had
    landed, but the two flags that answer *where* a frame goes could not:
    - ⚠️ **`MELD_WIN` WAS INERT.** `mode: default_window_mode()` was unconditional, so the
      window always took the monitor's own video mode and `resolution` stayed what its own
      comment calls it — the *windowed fallback*, never applied. The pixel count was
      identical with and without the flag, so the fill-rate A/B the comment promises
      answered "not fill-rate-bound" whatever the frame was really doing. It drops to
      `Windowed` when asked now. **Third instance of the inert-instrument trap** this file
      already records twice (`MELD_GEAR_TIER`, the MCP backpack).
    - ⚠️ **AND `frame_time` WAS MEASURING THE DISPLAY, NOT THE RENDERER.** Bevy's default
      is `PresentMode::AutoVsync` and nothing overrode it, so a GPU that finishes inside
      the refresh interval reports the interval. Measured through the cap, **30x fewer
      pixels AND 15.5x fewer ground vertices BOTH read as "no change"** — two hypotheses
      apparently refuted by a clamp. `MELD_VSYNC=0` uncaps it; uncapped, the same two arms
      moved -69% and -74%. **Uncap before concluding anything about a frame.**
    - **`MELD_GROUND_SUB=<n>`** overrides the ground plane's subdivisions, because that
      cost is pixel-INDEPENDENT and `MELD_WIN` structurally cannot see it: the plane is one
      mesh of 161,604 vertices and every vertex runs `total_height` **five** times (once to
      displace, four for `terrain_normal`'s finite differences), each walking every landform
      loop. Measurement only — it desyncs `GROUND_CELL`.

  - **What the instruments say so far, and why it is not yet a tuning target.** Every run
    was taken on a box at load average 29-49 (about five concurrent agents), where
    identical configs drifted 24 -> 35 ms between back-to-back runs and a 92 ms "uncapped
    baseline" turned out to be pure contamination. The one trustworthy reading is a
    SAME-PROCESS A/B flipping `LOOK_FILE` toggles, which is immune to that drift: **DoF and
    bloom are free** (~0-1 ms against a 14->51 ms within-phase swing), and billboard
    shadows were the largest toggle at ~2.3 ms. So the distance-legibility work below costs
    nothing to switch on. **Re-measure the uncapped arms on a quiet box before tuning
    anything** — that is now a five-minute job rather than an arithmetic exercise.

  - **Structural findings that do not depend on the clock.** The sun has no
    `CascadeShadowConfig`, so it is Bevy's default **4 cascades** over 150 units at 2048 —
    and the ground being ONE 2000x2000 mesh means it cannot be culled out of any of them.
    `fog_end` is 500, so ~80% of those 161,604 vertices sit in pure fog colour. Tightening
    the cascades makes near shadows *sharper* at the same time as cheaper.

  - ✅ **Landed (perf pass, Sep 2026).** Everything below was structural — none of it needed
    the clock to be trusted:
    - **The fragment shader's basin loop recomputed the ground per basin.** `inland_water_at`
      called `terrain_height_wgsl + peak_dome + ridge_wedge` INSIDE its 16-basin loop for a
      value that does not depend on the basin — ~900 iterations per ground FRAGMENT. Hoisted;
      the loop is now ~72.
    - **Two sun cascades ending at the fog** (`hd2d::sun_cascades`), not Bevy's default four
      to 150 units. Each cascade is a full pass over the 161k-vertex displaced ground.
    - **Point-light shadow maps off** for the four party lamps, the creature lamp, the two
      target markers and the plaza monoliths — six render passes each, up to eight of them in
      a night battle. The two carried lanterns (overworld Explorer, city hero) keep theirs.
    - **`[profile.release]`**: thin LTO and one codegen unit, in both workspaces. There was no
      release profile at all.
    - **`terrain_height` stopped allocating.** Every landform table is an `Arc<Vec<_>>` behind
      its `RwLock`; a snapshot of the shoreline is seven refcount bumps where it was six `Vec`
      clones — per entity per frame, and ~31,000 allocations per minimap repaint.
    - **The ground uniform's windows re-cut only when their inputs move**, the grass shares
      three materials (225 draw calls → 3), and the billboard yaw, particle visibility, star
      visibility and hero-glow writes happen only when the value moved, so a standing camera
      dirties nothing.
    - **UI redraws on change.** Thirteen immediate-mode panels rebuilt their node trees every
      frame. The battle, city and overworld panels now gate on `is_changed()` (with
      `advance_hit_fx`/`advance_atb_flash` touching their resources only when something is
      live, so the flag means what it says), the action plate keeps a content key and is
      MOVED to follow the head, and mob nameplates are a per-creature pool moved in place.
    - **Ground detail instances keep their model for life.** Reassigning a slot's
      `WorldAssetRoot` re-instantiated a GLB hierarchy; walking crossed a cell every second
      or two and re-derived a whole row of the 17x17 window at once. Cells are dealt to
      parked instances of the right model instead — the hitch profile this item recorded
      ("p90 425 ms, worst 3,732 ms") was this.
    - **Standing things are not re-grounded every frame.** `sync_overworld_sprites` ran
      `terrain_height` per entity per frame; it runs only for an entity whose feet moved or
      when the height field's epoch changed.
    - **The landform windows are view-culled at the fog** (this item's own "net-faster fix,
      identified and not done"): anything whose nearest point is past `fog_end + 60` is
      dropped before the slot cut, so the shader's per-fragment loops run over what can be
      seen. The point-light shadow map is 512² (the two carried lanterns have a 14-unit range),
      and the corner map's offscreen camera renders only while a map is on screen — it drew its
      5,184 tiles every frame in every state.

  - ✅ **MEASURED ON A QUIET BOX (Sep 11, load 7-15, M3 Pro, 3200x2000 px, `MELD_VSYNC=0`).**
    Walking the night forest: **mean 17-19 ms, p95 22 ms**; the day forest **mean 20.6 ms,
    p95 33 ms, worst 35 ms, no `SPIKE` lines** over a two-minute walk. The same-process look
    A/B (`LOOK_FILE` toggles, 25 s each, baseline re-taken at the end) puts every toggle
    inside 2 ms: billboard shadows ~2, bloom ~2, fog ~2, DoF ~1.5, `fog_end` 500→300 ~2 —
    and the two baselines differ by 1.5 ms, so none of those is a lever any more. The frame
    is broadly distributed now rather than owned by one system; the next step, if 60 Hz at
    full retina is ever short, is the storage-buffer landform tables below, not a toggle.
    The static battle mockup (`MELD_BATTLE=1`) reads mean 29 ms at load 15 — the four hero
    lamps plus the arena's post stack at full resolution — which is the one scene still
    above a 60 Hz frame on this GPU.
  - Server, same box: `tick_budget_at_depth` **2.8 ms mean** at d1269 with one player
    (creatures 2.1 ms, snapshot 0.6 ms, 3.6 KB per tick), from 77 ms before the pass.

  **The known cost.** The ground shader runs SEVEN landform loops per fragment (bridges,
  ridges, peaks, basins, rivers, straits, lobes), each iteration doing distance math, over
  most of the screen. `#337` took the worst case from ~106 to ~124 iterations per ground
  pixel, and render-unload from ~230 props in radius to ~580, on an integrated GPU.

  **The fix that makes it net-faster, identified and not done:** the counts are
  slot-FILLED, not view-CULLED. The uploads sort nearest-first and then truncate to the slot
  count, so a mire uploads 16 basins when only **11** can be within `fog_end`, and 40 river
  nodes when **31** can. Dropping anything past `fog_end` makes the count the *visible*
  number and takes the worst case to **~70-75** — below where it started.

  **And the reason a cap exists at all:** a WGSL *uniform* cannot hold an unbounded array. A
  **storage buffer** can. Moving the landform tables there removes every slot count, and
  with them the whole class of bug `#337` fixed — a landform the CPU collides with and the
  GPU never draws. Bigger change; the right end state.

  **Distance legibility (owner's ask: "a blur style effect… after 300 it looks blurry and
  distant").** The effect is **depth of field** — the tilt-shift/miniature look HD-2D is
  built on — not bloom, which is the glow around bright pixels. It is already fully wired
  and ON by default in overworld, city and battle (`DepthOfFieldMode::Bokeh`, `aperture` 2.2,
  `focus` tracking `cam_dist`, `dof_sensor` 0.05), so the work is not "add it" but "make it
  bite". By arithmetic the current numbers produce almost no far blur: at fov 36° with sensor
  0.05 the focal length is ~77 mm and the circle of confusion for something 300 units out
  with focus at 26 is negligible — physically correct, visually nothing. Bigger `dof_sensor`
  and lower `aperture` both increase it; both are live-tunable via `LOOK_FILE` /
  `MELD_FEEL`, so this wants eyeballing on a real frame rather than deriving. Pairs with
  `WG-6`: blurring the distance is far cheaper than populating it, and it is the other half
  of why the unpopulated ring read as empty. `fog_start`/`fog_end` are now 200/500 (owner).

- [ ] **WG-12 — Entering the world is a silent multi-second hang.** Reported from play:
  the client sits on *"stepping through The Threshold…"* with no indication anything is
  happening, and the owner's direction is **"we should not regenerate the world for seeds"**
  plus **"we need some indicator that the world is being generated"**. Two halves:
  - **Do not regenerate.** `restore_world` regenerates the baseline from the seed and
    streams the frontier back out on every restore (§W5's claim is that the baseline is a
    pure function of the seed, which is what makes persistence cheap) — and `generate_with`
    re-rolls the terrain offset up to twelve times looking for a feasible world. Worth
    measuring what a cold enter actually costs before choosing between caching the generated
    sections and making feasibility structural enough not to need re-rolls.
  - [x] **Say something while it happens.** ✅ **DONE.** A static string is indistinguishable
    from a hang — which is exactly how the frozen-game-loop bug in `#332` presented, and why
    it was reported as a WebSocket error. `run.generating` is that progress signal:
    `Arena::generate_reporting` hands each real pass (`maze` / `section i of n` / `bend` /
    `route` / `restart`, with the section's own biome) to an observer, and the server puts it
    on the wire *as it happens* — `emit_now`, not the loop's dispatch, because the loop is
    blocked solid through generation and anything batched would arrive beside `run.started`
    saying nothing. The descent screen names the pass, one clause on what that pass does, and
    an **honest** bar driven by the section count rather than a timer. Two guards: the
    narrated world must be byte-identical to the quiet one (the callback is the caller's I/O
    and cannot touch a draw), and every step in `Generating::STEPS` must have words on the
    client.
  - **MEASURED, which this item said nobody had done:** the initial eight-section chain is
    **3.4–4.2 s in RELEASE** (seeds 424242 / 1 / 7, on a loaded box), and `generate_with`
    re-rolls the whole world up to **twelve** times looking for a feasible route — so the
    worst case is a multiple of that. This is the number the "do not regenerate" half above
    has to beat.
  - The first half is still open: a cold enter still regenerates from the seed and still
    re-rolls for feasibility. What changed is that the wait is now legible, and a re-draw
    says so instead of looking like the first attempt hanging.
  - ⚠️ **AND "LEGIBLE" WAS ONLY TRUE OF A WORLD NOBODY HAD SAVED.** Reported from play at
    **135 s** on the wordless fallback. `restore_world` passed `None` for the observer, so
    the narration reached only a *fresh* world — while a **restored** one does strictly more
    work (the whole generator, re-rolls included, then the frontier streamed back out and
    the Shift log replayed) and said nothing through all of it. Once §W5 is on that is most
    dives. Both extra passes carry a count and are narrated now (`stream`, `shift`, added to
    `Generating::STEPS`), the baseline is forwarded verbatim because it is the same passes,
    and the bar keys on whether a pass HAS a count rather than on the literal `"section"` —
    named, it left the two longest passes in the game pinned at zero. Two smaller edges with
    it: the silent state printed the static subtitle back at the player verbatim, at a
    smaller size over an empty bar (which is the whole of what a restore ever showed), and
    `MELD_DESCEND` could only stage a count for `section`, so the new frames were
    unreachable for a screenshot. All three are held by test.
  - **The 135 s itself is the first half's, not this one's.** Narrating a wait does not
    shorten it; it only stops it reading as a hang. Worth measuring where a restore actually
    spends that time — the twelve-re-roll feasibility loop, or `ensure_frontier`'s
    `want * 4 + 64` bounded calls — before choosing what to cache.

- [ ] **WG-10 — Scatter that makes sense, and nodes that sit somewhere.** 🟡 *Backlog —
  owner's direction, alongside `WG-9`.* Three parts; the status differs sharply between
  them, and the middle one is already done.

  - ⚠️ **The client's cosmetic ground detail has NO biome awareness at all, and it is the
    scatter a player actually sees underfoot.** `DetailKit` is a single flat
    `Vec<(Handle<WorldAsset>, f32)>` and `tile_ground_detail` never reads a biome — the pool
    is *purple flowers, red flowers, two bushes, red and tan mushroom groups, two small
    rocks, two flat stones*. So **temperate meadow decoration scatters on desert sand, on
    ashfall lava and on tundra snow**. This is what "scatter per biome isn't done yet"
    refers to, and it is the most visible half.
    **No new art is needed to fix it.** The library already holds 12 rocks, 5 stones, 3
    mushrooms, 2 stumps, 2 logs, 2 bushes, 2 flowers and 2 cacti, which is enough to author
    a pool per biome today: desert = cacti + rock + flat stone (no flowers, no fungus);
    ashfall = bare rock and stone only; mire = fungus, bushes, logs, stumps; tundra = rock
    and stone, sparse; field/forest keep the current temperate pool, with stumps and logs
    added to the wood. It is a data table and a lookup, not an art request.
  - ✅ *The SERVER's props are already per biome* — `obstacles_for_biome` gives each biome
    its own kinds (desert dune/rock_spire/cactus, mire mire_tree/mire_root/fungal_wall,
    tundra snow_tree/ice_spire/snow_drift…), `#328` gave them per-biome ART (autumn, swamp
    and snow trees, four rocks), and `#334` made the DENSITY per biome a design rule. So
    "scatter per biome" is half shipped: the big props yes, the ground litter no.
  - ⚠️ **A harvest node has no relationship to the ground it stands on.** Placement draws a
    uniform random `x` along the section and a uniform random `y` inside
    `resource_lateral_spread`, rejects only unstandable ground, then picks the KIND
    **uniformly at random** from the biome's list. So `peat_iron` (an ore) and `bog_myrrh` (a
    reagent) are equally likely on any square foot of the mire, and an ore vein is as likely
    in an open meadow as against a rock face. Nothing is wrong, and nothing means anything.
    **Direction: give each material CLASS an affinity for terrain the generator already
    knows.** `meld_proto::materials` already classes every material (`reagent` / `ore` /
    `refined` / `trophy`), and placement already has the height field and `Shore` in hand —
    so **ore prefers high and steep ground** (a vein is exposed where rock is) and
    **reagents prefer low and wet ground** (things grow near water). That is a weighting on
    a position already being drawn, needs no new data, and would make a crafter's
    node-sense perk read as knowledge of the land rather than a radar.
    Ore against a range's flank is the evocative case and needs care: `#329` culls scatter
    from unwalkable slopes, so the affinity must aim at *walkable* steep ground beside a
    range rather than on it.

---

## Epic FS — Field survival & environment

Make time in the field a living, dangerous place worth screenshotting.

- [ ] **WG-11 — The world is a maze you hold open.** 🟡 *Stages -1 through **9** landed
  (#339-#341, #344, #353, #355-#358, #360-#368, #377, #380); links and the prison
  end-game remain —
  [`proposals/the-world-is-a-maze.md`](proposals/the-world-is-a-maze.md). Owner's direction;
  supersedes `WG-7`'s ROUTES half and absorbs `WG-8` wholesale.* ⚠️ **Wall density was bounded by the MOVER, and is not any more.**
  ⚠️ *And the number that set the old bound was misread here: "at cap 48 mean excursion
  falls to 2.07" was the **worst seed**, not the mean — the mean was 2.56, well over the
  2.1 floor. One unlucky seed against a per-seed guard, not the wildlife giving up.* The
  mover now COMMITS to a side when it deflects, so a creature traces a thicket's boundary
  instead of bouncing along its inside; measured, excursion is then **flat in the cap**
  (2.68/2.23 at 56, 2.68/2.23 at 72, 2.69/2.23 at 96). The cap is **72**, and what bounds
  it now is COST at depth rather than movement. Reported from play, after
  `WG-6` landed: *"it doesn't feel maze like at all… just feels like weird rings on a map
  with some paths through… nothing should really be a ring at all particularly now that
  biomes are cells."* Correct on both counts, and the cause is structural: **cells decide
  the biome LABEL and the prop KINDS, while `Area` — a radius band — is still the unit of
  everything structural** (elevation, dungeon-ness, the Shift's region, streaming, the
  terrain wire message, density compensation). Cells were painted onto a ring substrate.
  - *The world:* forest mazes with trees, ashfall with mountain ranges, tundra with both,
    mire with trees and water — while **field and desert maze with nothing** and are the
    open crossings between. Everything funnels to **d3200, the end of the world and the
    prison biome**. Only a couple of routes reach it; the rest of the branches are **dead
    ends that end in dungeons and other things worth finding**, which is what makes going
    north or south worth doing at all.
  - *The macro maze is the CELL GRAPH* — each shared boundary a pass or a barrier,
    connectivity guaranteed by construction, deliberately not a tree, with terminal
    branches. *The micro maze is authored parts inside a pass* (the old `WG-8`), because a
    cell is ~260 units across at r=400 and cannot make a 20-unit corridor.
  - ✅ *Stage 7 — **the world is EXPLORABLE, not merely routable.*** Reported from play:
    *"seems like we need multiple explorable paths… make it so the mountains can't cut off
    most of the world they do in seed 1."* Measured, and true: seed 1 could reach **62.8%**
    of its own walkable ground, against 99.6-100% on seeds 7/42/99/424242. **No guarantee in
    the repo was violated** — every range cuts its own passes, and every one of them held.
    The failure is COMPOSITION: a range reaches BACK into sections already generated, so a
    later range's body stands in an earlier one's gap, and each subsystem's own test stays
    green. Every existing guarantee is about *the guaranteed route staying feasible*, which a
    world that is one corridor and nothing else satisfies perfectly — so nothing was asking
    the question at all. `Arena::open_sealed_ground` floods from the hub after each section's
    blockers are down and drops the range segment holding any severed pocket; the flood is
    the **whole disc**, because a band-scoped one cannot see a seal that formed retroactively
    at r=301 while the section raising its last wall sits at r=900. Cost, measured A/B on the
    tunable: streaming to d1500 goes **5.01 s → 5.67 s**, and only sections that actually
    raised a range pay it. Every sampled seed now reaches 100%.
    `the_world_is_explorable_and_not_just_routable` is the guard, and it FAILS at 27% stranded
    with the repair disabled. ⚠️ Two traps for whoever tunes this: **flood wider than you
    judge** (cutting both at the same radius counts a pocket that reconnects further out as
    severed — the tell is zero seal cells with ground still stranded), and **scatter is not a
    barrier** (at any affordable cell size the grid cannot resolve the gaps between trunks, so
    counting trees makes a wood read as solid and the flood dies in the hub ring, at 0.1%).
    Prop walls ARE counted and, measured, seal nothing on any seed: stage 6's mouths work.
    ⚠️ *And it exposed a bigger one beside it:* **"a range yields to the route" only ever
    covered ranges the SAME section raised**, so a section that raised none had no fallback and
    its trail ended as a STUB — seed 1 streamed to d1333 with its guaranteed route ending at
    **d945**, which is what made `route_point_at(1269)` answer d945 and left the deep portal,
    the Gatekeeper and the end fight unreachable past that ring. Fixed by scope, not by
    judgement (`retire_range_blocking`, `route_yield_max_ranges`).
  - ⚠️ **MEASURED: THE MAZE HAS NEVER BEEN CONNECTED, AND WAS NEVER TRYING TO BE.**
    `regions::pass_open` rolls each boundary independently at the biome's `porosity`, and its
    own doc says so outright — *"connectivity is NOT this function's job"*, delegated to the
    routes carved through the world, which cut their own gaps. Measured over the teardrop's
    **172 land cells / 475 boundaries** (mean degree 5.52), against the shipped
    `[region_barrier]` table:

    | porosity | boundaries open | components | largest holds |
    |---|---|---|---|
    | 0.30 ashfall | 147/475 | **37** | 28% |
    | 0.35 mire | 172/475 | 21 | 38% |
    | 0.38 tundra | 188/475 | 17 | 57% |
    | 0.55 forest | 258/475 | 7 | 97% |
    | 0.92 field | 422/475 | 1 | 100% |
    | 1.00 all open | 475/475 | 1 | 100% |

    The **floor** is `(N-1)/E` = **0.360** — the share a perfect spanning tree needs, below
    which no arrangement connects — so **ashfall (0.30) and mire (0.35) are unconnectable by
    construction**, and the independent roll is far worse than the floor besides, because a
    random graph needs `mean_degree x p > ln(N)` (≈0.94 here) to be whole. An ashfall region
    is **37 islands**. That is the root cause of everything stage 7 repaired: the repair was
    patching a symptom of a design with disconnection built in. Reported by
    `tests/the_maze_graph.rs` (`--ignored`). ⚠️ The last-row check matters and caught an
    instrument error: at p=1.00 the graph IS whole, so the adjacency is sound. An earlier run
    of this report said the end of the world was its own component, because it classified a
    cell as land by its MIDPOINT — and `span` returns bearings over the FULL fan while
    `sectors` counts against the TAPERED one, so a 5-sector ring at d2750 (each wedge 1.05 rad)
    read as entirely ocean against a 0.05-rad corridor. **A cell is land if its wedge
    INTERSECTS the corridor.**

  - ✅ *Stage 9 — **PER-CELL GROUND, THEN COALESCE IT.*** **LANDED.** Every item below is in
    `main`. What shipped, and what it measured:
    - **A relief mass is a POINT, not a disc** — a disc's one radius must be the minimum over a
      cell's walled neighbours (or it seals a pass) and so under-reaches the rest; 220 of 1312
      pairs met. The roadmap had said "lobed" all along.
    - **The ground grows MASS TO MASS**: ranges 35 → 143, mean |cos| spine/boundary 0.720 →
      0.609, near-parallel walls 63% → 20%, passes blocked 0.
    - **`ridge_pass_width` is a minimum SEPARATION**, and a maze wall is continuous; the stage-6
      pass mouth moved to the OPEN boundaries, which is what a mountain pass is.
    - **Cell-scoped dungeons** (the minimaze) — 433-831 pieces across 25-45 cells, interior a
      spanning tree so every open boundary stays connected by construction. This is what
      `dungeon_every` could never be.
    - **Coalescence**: a cluster of water boundaries becomes a lake; the ISLAND comes free (a
      degree-1 cell in a flooded region is a dead end reached by one ford). Rare by
      construction — a spanning tree leaves ~2 walled boundaries a cell, so 3-of-4 is the tail.
    - **A cell's WET SHARE** fills its low ground, level = the share's quantile of the cell's own
      terrain. Mire 8.4% → 21.8%; a zero-share desert moved 0.1 as the control.
    - **Place from the FINISHED ground** (nodes), re-validated rather than moved so the RNG
      stream is untouched.
    - **Density blends across a cell edge** — closing `regions::edge_distance` and
      `biome_transition_width`, both of which had no consumer at all.
    - **Explorability guard restored** (stage 7 deleted it with `open_sealed_ground`): 98.0 /
      98.7 / 99.3%.
    - **Performance**: worst section 1881 → 971 ms (A* river index), then OFF the authoritative
      tick entirely; creature step 4.8-5.3 → 3.1-3.5 ms with the water indexed, so the wet share
      costs nothing. `MAX_RIDGES` measured fine (worst 5 of 16 within one interest radius).
    - ⚠️ **Deferred deliberately:** the `sector_bounds` bearing warp. This item's own text says
      the masses defuse it ("an exact radial edge stops mattering… the warp may never be
      needed"), and warping it re-rolls every seeded world.
    - ✅ **A BIOME MUST SAY HOW IT MAZES** (follow-up, reported from play as *"the amount of
      trees in the fall biome doesn't really feel like a forest"*). Five of the eleven biomes
      had NO entry in the density table and silently drew the fallback — including
      `seraphic_oubliette`, the exclusive band the whole walk out is pointed at. Measured,
      `amber_wood` (a fall WOOD, with its own amber trees authored) drew **11.8 props per
      1000 u² against open grassland's 12.5**: an autumn forest thinner than a meadow.
      Now 17.1, beside forest's 17.3.
      - ⚠️ **AND THAT NUMBER DID NOT ANSWER THE REPORT, BECAUSE IT IS A RING MEASUREMENT.**
        17.1 is averaged over whole rings at every depth; a player walks a ROUTE. Measured
        that way over five seeds, props within 30 units of the route COLLAPSE with depth —
        **122.7 at d0-200 against 10.0 at d800-1000**, and a wood at d1000 shows 14 in sight
        where one at d100 shows 154. The fall wood was two faults on top of each other and
        this bullet only found the first. It is the same trap this stage records twice
        already (`WG-6`'s trail band, and the guard that agreed with the broken placement
        because both shared a frame): **a ring measurement cannot see what a player meets.**
      - And the MINIMAZE — stage 9's fourth mazing primitive — shipped **uniform at one rate
        everywhere**, which is the one thing this item's own rule forbids. It is per-biome now:
        a wood threads (0.55), the swamp's water already mazes it (0.22), ranges do ashfall
        (0.10), a plain stays open (0.04) and the end-of-world arena has none, because a maze
        around the last fight hides the thing the walk was for. Forest interiors went 458 →
        1116 pieces, desert 135 → 38. Explorability held at 97.7 / 98.6 / 99.3%.
      - `every_biome_says_how_it_mazes` reads the source for both tables, because "somebody
        made a decision here" is not observable from a function's output — a biome deliberately
        set to the fallback VALUE is fine, one that was never asked about is not.
    - ✅ **THE DEPTH COLLAPSE, AND WHAT ACTUALLY BOUNDS IT.** Reported from play a second time:
      *"in your tests it's nice dense woods, but when I play the REAL GAME the forests are
      really sparse."* Two fixes, and one finding worth more than both.
      - **A finer interior.** `minimaze_grid` 3 → 5. The spanning tree is why 3 was too few: a
        k x k interior has `2k(k-1)` internal edges and the tree OPENS `k²-1`, so a 3x3 leaves
        **four walls** — measured, 19 pieces in a cell 125 units across. A 5x5 leaves 16, with
        the ~25-unit corridors stage 6 says the design wants and a macro cell cannot make.
      - **A creature steers around a tree.** The mover tried the step, then WORLD-X, then
        WORLD-Y, then gave up — and its own comment already admitted the result ("grinding
        against the same tree for the rest of the dive"). World axes have nothing to do with
        which way a creature FACES, and in cover both are blocked at once. It fans around its
        heading now (0, ±40°, ±75°, ±110°) and re-rolls its destination immediately when boxed
        in, rather than pushing at the wall until the leg times out.
      - ⚠️ **THE DENSITY THIS WORLD CAN HOLD IS SET BY HOW WELL CREATURES WALK, NOT BY WHAT IT
        COSTS TO DRAW.** `maze_radial_scale_cap` was 24 for two reasons that are both retired —
        the blocking field is cached and generation is prefetched off the tick — so the real
        ceiling is the mover: `a_wandering_creature_actually_goes_somewhere` (~1.9 of a 9.0
        leash means "not moving") read 2.03 at cap 32 and 1.81 at 40 with the old slide, and
        passes both with the fan, failing at 48. So the cap is 40, one step under the new
        ceiling, and the deep world roughly doubles: props within 30u of the route go 10.0 →
        20.3 at d800 and 11.3 → 21.7 at d1000. Creature step **3.1 ms at 46,320 props**,
        unchanged from 3.1 at 27,600. **Raise the mover before raising the cap again.**
    - ⚠️ **The lesson worth carrying:** the wet share reuses `Basin`, so it INHERITS every rule a
      basin already had — the sea field, peaks, ranges, the trail, creatures, nodes — and it
      shipped inheriting none of them. Each came back as a gate failure. When a new feature
      borrows an existing primitive, read that primitive's guards first.
 Owner's direction, and it is the
    answer to what stage 8 shipped looking like: *"straight mountain lines and weird circular
    water features."* Both are the same mistake — a landform DRAWN as a global shape. A range
    is a capsule laid along a cell boundary, so it is straight; a strait is
    `[r_c, r_half, th_c, th_half]`, an annular sector, so it is a circle. Neither has anything
    to do with the ground it stands on.
    - *The pipeline is **maze → seed material along the walled boundaries → COALESCE**.* The
      maze stays authoritative about WHERE a wall belongs — it is not reduced to a bias — and
      what changes is that a boundary gets **material seeded along it** (water, mountain,
      props) rather than a capsule drawn down it. The shape comes from the sweep afterwards.
    - *Then sweep the whole map and union what touches.* The landform is **discovered**:
      | the maze walled | coalescence makes |
      |---|---|
      | a LINE of water boundaries | a river |
      | a CLUSTER of water boundaries | a lake with a ragged edge |
      | a cell ENCLOSED by water | that lake's **island** |
      | a line of mountain boundaries | a range that wanders |
    - ⚠️ **THE ISLAND IS WHY THIS IS THE RIGHT SHAPE, and it is already load-bearing
      elsewhere.** The maze guarantees no cell has degree 0, so a wholly sealed island cannot
      happen — but a **degree-1 cell can, and that is a DEAD END**. So a dead end in a wet
      region becomes an island reached by a single ford. This item already says dead ends are
      where the reward goes and `maze_braid` spends them deliberately; an island with treasure
      on it, reachable by one causeway, is what a dead end in a flooded region already IS.
      Nobody places it.
    - *A cell still carries its own **wetness share** and prop density* — that is the ambient
      the boundaries structure, and it is the same unit the biome already uses, so there is no
      scale mismatch.
    - ⚠️ **COALESCENCE CROSSES BIOMES, AND THAT IS WHAT RETIRES THE SQUARES.** A mire cell and
      a forest cell that both grew water get ONE lake spanning both, so a region's identity
      comes from what is growing there rather than from a flat colour per tile, and the border
      stops being a line where one thing ends.
    - ⚠️ **BUT THE GROUND MUST BLEND TOO, OR THE SQUARES SURVIVE IN THE RENDERING.**
      `biome_at` returns exactly ONE biome per position, so the ground texture snaps at a cell
      edge — the landforms would bleed while the colour still switched, which is most of what
      reads as squares on the survey map. `regions` already has *"distance from (x, z) to the
      nearest cell boundary, in WORLD units, and the cell on the other side of it"*, so a
      blend weight is a smoothstep over that distance and it mirrors into WGSL as the existing
      function plus a lerp.
    - ⚠️ **A SPOKE BOUNDARY IS AN EXACT RADIAL RAY, AND THAT IS THE BIGGEST TELL.** `warp_at`
      perturbs a RING's radius by a sum of two sines, deliberately, *"so they do not read as
      arcs"* — but `sector_bounds` is pure arithmetic on the sector index, so **half of every
      cell's edges are dead-straight lines from the hub** and no amount of coalescence hides
      one. The missing half is the mirror of what exists: rings wobble with BEARING, so sectors
      must wobble with RADIUS. Same shape of function, same cost, same WGSL mirror. And it is
      safe for the same reason the existing warp is: `Grid::span` is already documented as the
      **nominal** extent of a cell, since `warp_at` already makes the true inner/outer
      bearing-dependent — so a bearing warp is the same approximation on the other axis rather
      than a new kind of lie, and `neighbours`/`cell_at` already tolerate it.
    - ⚠️ **SOME CELLS ARE A MINIMAZE INSIDE THE MAZE — and that is what a DUNGEON is.**
      Owner's direction. A cell's interior is not always open ground: some hold their own maze,
      which gives **selective depth** instead of globally finer cells — structure where it is
      interesting rather than halving `ring_step` again and paying for it everywhere. Stage 6's
      `push_pass_parts` is already this one scale down (a mouth furnished with a chicane,
      pillars or a throat).
      - *It answers the dungeon question stage 8 had to back out of.* `dungeon_every` was
        reverted because a dungeon was a whole radius BAND — a ring of the world, the exact
        artifact `WG-11` retires. A cell whose INTERIOR is a maze is cell-scoped by
        construction, and this item already says the reward belongs at the end of a dead-end
        cell. "Some cells are a minimaze" and "enable dungeons properly" are one feature.
      - ⚠️ **THE INTERIOR MAZE MUST CONNECT EVERY ONE OF THAT CELL'S OPEN BOUNDARIES.** The
        macro maze guarantees the world is whole on the assumption that entering a cell means
        you can cross it. An interior joining two of three passes and not the third voids that
        guarantee and puts the world back to islands — the failure this whole arc exists to
        remove. Satisfiable the same way the macro one is: a spanning tree over the cell's
        sub-cells with the **pass mouths as terminals**, so every entrance is in the tree by
        construction rather than by a check afterwards.
    - ⚠️ **PLACE FROM THE MAZE, DO NOT VALIDATE AGAINST THE GROUND.** Owner's direction:
      *"shouldn't you only plant creatures within the maze corridors? we literally know what
      and where those are."* Creature placement DOES reject water and unstandable ground —
      but at the moment it runs, so anything laid afterwards invalidates it. That is the shape
      of nearly every bug this arc has produced: a range in the sea, a creature drowned by a
      water wall laid later, props culled by a range that rose after them.
      **The portal is the one placement that never breaks**, and the reason is that it is
      DERIVED — taken from the route, then forced to be the clear path's last vertex. Creatures,
      nodes and chests should come from the maze's own walkable cell interiors the same way,
      which deletes the ordering sensitivity instead of patching it.
      ⚠️ It re-rolls every creature position in every seeded world, so it wants its own branch
      and its own gate.
    - ⚠️ **THE EDGE IS NOT A PLACE — NOTHING IS EVER POSITIONED RELATIVE TO IT.** An earlier
      draft of this said "seed the material off the line, with lateral jitter", and that is
      still wrong for the same reason stage 8 was: it treats a boundary as somewhere to put
      things. A boundary is a **statement about connectivity**. So the material goes in the
      CELL'S BODY, and the maze decides only whether neighbouring masses **touch**:
      - boundary **walled** → the two cells' masses grow toward each other until they MEET,
        giving a continuous barrier with no line in it;
      - boundary **open** → they stay apart, and the way through is **the gap between two
        masses** — which is what a mountain pass actually is.

      A cell with three walled boundaries grows a lobed mass reaching toward three neighbours;
      one with a single walled boundary grows a spur. Every shape is blob-derived, so no edge
      is ever traced and none can be seen.
    - ⚠️ **THIS DEFUSES THE SPOKE-RAY PROBLEM, which is worth the ordering.** If nothing is
      positioned relative to a boundary, an exact radial edge stops mattering — so the
      `sector_bounds` bearing warp drops from "the biggest tell" to "nice later". That matters
      because warping it re-rolls EVERY seeded world (it feeds `span`, `neighbours`, `cell_at`
      and the maze's own adjacency), which is the hazard that got `radial_arc_degrees` backed
      out at 300° → 280°. Do the masses first; the warp may never be needed.
    - ✅ **DONE — the spine runs MASS TO MASS.** Measured on seed 424242: ranges in the world
      **35 → 143**, mean |cos| between a spine and its boundary **0.720 → 0.609**, near-parallel
      walls (tracing the grid) **63% → 20%**, passes blocked by a range **0**. A maze wall is
      CONTINUOUS with it, and the stage-6 pass mouth moved to the OPEN boundaries — those gaps
      are what a mountain pass is, and stage 6's own gaps no longer exist to furnish.
      - ⚠️ **A 4x RANGE COUNT MAKES THE `MAX_RIDGES` WINDOW URGENT, not academic.** 143 ranges
        against 16 uniform slots: a range past the window renders FLAT while `ridge_blocks`
        still refuses it, which is an invisible wall a player walks into. The window is already
        nearest-first, so the question is answerable server-side and cheaply — **how many
        ranges stand within one interest radius (128 units) of a player?** If that is under 16
        the window is sufficient and the GPU cost never has to be paid. Measure that before
        touching the bound.
    - ⚠️ **`ridge_pass_width` CHANGES MEANING.** Today a pass is a length subtracted from a
      drawn spine. Under masses it is a **minimum separation** between two blobs — a constraint
      to verify rather than a gap to author — and A* still needs `route_pad` through whatever
      it leaves.
    - *Prop and creature density blend at a cell edge too*, or a hard change in what is growing
      (and in how often you are ambushed) is felt at a line even when nothing is seen.
    - ⚠️ **APPEARANCE BLENDS; DECISIONS STAY DISCRETE.** A creature roster, a node's yield, an
      obstacle's KIND and the maze's own material choice each have to resolve to ONE answer —
      blend those and you get half-desert half-forest wildlife and a wall made of two materials
      at once. So `biome_at` keeps returning one biome for gameplay and a separate blend weight
      drives the shader and the coalescence. The same split as `Area.biome` being a section's
      representative theme while the scatter asks the cell under its own feet.
    - *WATER IS A WALL MATERIAL, and a cell's **wet share** is the ambient around it.* ⚠️ An
      earlier draft of this item called for *"water as GROUND"* — a cell's base state being
      wet with land carved through it. **That was never asked for and is struck.** The owner's
      direction is that water paints the maze's BARRIERS (*"paint the maze boundary in a mire
      with water… e.g. a wall"*), and when asked how much of a mire should be water the answer
      chosen was explicitly **walls only, accepting that surface coverage stays far below
      80%**. So `WallMaterial::Water` (stage 8) is the mechanism, and stage 9 only changes its
      SHAPE — the channel is seeded from the cell's body and coalesced rather than drawn down
      the boundary.
    - *A cell's **wet share** decides how readily it holds standing water*, as `height < level`
      where the level is that share's quantile of the cell's own terrain, interpolated between
      neighbours. That is the local lever the downhill basin walk never had — water fills the
      low ground (a noise threshold puts ponds on hillsides) and a mire beside a forest gets a
      shore that wanders instead of a cell-edge ring. It is the AMBIENT the coalesced channels
      structure, not a replacement for them.
    - ✅ **DONE — water walls are LIVE**, and mass-to-mass for free (a channel shares the same
      spine a range does, so stage 9's shape change covered both). What had kept them gated was
      a drowned creature, and the last of THREE causes was `dry_companion`: every pack minion,
      rite retinue and end-fight peer was placed against the SNAPSHOT while its leader was
      placed against the current water — so a minion could be dropped into a channel the leader
      had just been kept out of. All three were the same bug one layer apart: a fact captured
      at one moment and consumed at another.
    - ⚠️ **AND `the_mire_is_the_wettest_biome` BEING ~8-14% IS THE CHOSEN OUTCOME, NOT A GAP.**
      Stage 8 carried it as unfinished work for a while on the strength of the struck
      "water as ground" idea. Walls-only was picked deliberately; the swamp reads as a maze you
      ford rather than as a flood.
    - *What it DELETES:* `basin_chance`, `basin_radius_min`/`max`, `biome_basin_mult` and the
      downhill basin walk — a lake becomes a cell with a high wet share. Also the whole class
      of bug behind stage 8's mire work, where **a basin (radius 45-190) was bigger than a cell
      (125)** so one lake spilled across three cells and per-seed biome wetness stopped being
      answerable at all.
    - ⚠️ **Three things to get right, all of them load-bearing:**
      - **A PEAK IS DELIBERATELY WALKABLE** (`terrain.rs`: *"a range is authored to block; a
        peak is authored to be climbed"*, flanks under `WALKABLE_SLOPE`). A relief blob meant
        to WALL needs a steeper aspect — a parameter or a sibling primitive. Reusing
        `peak_height` gives organic mountains you can stroll over.
      - **THE COALESCENCE PASS MUST CHECK ITS OWN WORK.** An emergent wall may not actually
        block, and "feasible by luck" is what this whole arc exists to remove. The instrument
        already exists (the connectivity flood), so the sweep verifies and hands unblocked
        boundaries to the prop fallback — the same shape as the bridging pass checking whether
        its deck really carries the trail.
      - **THE CAUSEWAY MUST BE GUARANTEED LAND.** A* needs `route_pad` of dry ground and a cell
        at 0.8 wet has almost none, so the route's tube has to be CARVED OUT of the water field
        the way it is already carved out of props.
    - ⚠️ **The level must be SHIPPED, not derived per fragment**: a quantile needs sampling and
      sorting, which a shader cannot do. One float per cell, ridden like `Repaints` rides
      biomes — and the mirror gets a test against the FIELD, never against the other copy of
      itself, because that is exactly how `coast::city_sea_depth` drifted for 31 merges.
    - ⚠️ **AND THE PER-TICK COST OF WALKING AROUND IS ITS OWN PROBLEM — probably the bigger
      one.** Owner's point, and reading the hot path bears it out: **`blocking_field()` is
      rebuilt from scratch inside `step_creatures_with_aggro` AND inside `apply_move_with`**.
      Each rebuild collects every obstacle in the world (**35,000-58,000** at d900-d3400) into
      a fresh `Vec`, extends it with structures, appends `ridge_discs()`, and builds a fresh
      spatial hash. `apply_move_with` is called from `handle_move`, once per movement intent —
      so a tick pays **1 + N rebuilds for N players**, and the cost grows with how much world
      has streamed in. That is exactly why it would bite while walking and never show in a
      generation benchmark.
      - ⚠️ **READ FROM THE CODE, NOT MEASURED.** Get the number before the fix — this stage has
        already produced several confident wrong inferences.
      - *The fix, if it measures as expected:* cache the field and invalidate on mutation. What
        mutates it is a short closed list — generation, building and demolition, the Shift,
        regrowth, prop culls — and everything else, every tick of movement, is a READ.
        `creature_spots` already lives cached on the `Arena`, so the pattern exists.
      - *Stage 9 pushes the same term twice*, via more ranges (more `ridge_discs` per rebuild)
        and more relief overall. Measure it BEFORE this stage lands or the regression and the
        baseline are inseparable.
    - ⚠️ **PERFORMANCE IS A GATE ON THIS STAGE, NOT A FOLLOW-UP.** Measured during stage 8:
      section streaming stalls the **authoritative tick for 1.2-1.5 s** (a comment claimed 181
      ms), and **A\* is 93-96% of a deep section's cost** — the band-filter and sampling fix
      took the worst section 2,108 ms → 490 ms, which is still **5x over the 100 ms tick**.
      - *Stage 9 makes A\* worse by construction.* Per-cell relief means more ranges, and
        `ridge_discs` is consulted on EVERY A* sample — that is the 93-96% term. Mass-to-mass
        spines are also longer than boundary-length ones, so each covers more discs. Measure
        ranges-per-world and A* cost after the MASS change and before coalescence lands on top,
        or the two are indistinguishable.
      - *And no amount of A\* tuning fixes a 490 ms section on a 100 ms tick.* Taking
        generation OFF the authoritative tick — a background task producing sections, the loop
        consuming finished ones — is the structural answer. It was deferred when A* got 4.3x
        faster, which was right then and will not survive this stage.
      - ⚠️ **Re-baseline first.** Stage 7's deletion removed `open_sealed_ground`, which was
        O(radius² x landforms) and cost 13% of generation, so several stage-8 figures are stale
        in OUR favour. Do not quote them as current.
    - ⚠️ **`MAX_RIDGES` CANNOT BE REMOVED, ONLY RAISED — it is a WGSL uniform array bound.**
      The per-section DESIGN cap (`ridge_max_per_section`) is gone, and rightly: a budget that
      truncates the maze is incoherent once topology decides what a wall is. This is a
      different thing wearing a similar name — `RIDGE_SLOTS = MAX_RIDGES * 2` sizes a uniform
      array, which needs a compile-time bound. ⚠️ Raising it is not free either: `ridge_height`
      loops EVERY slot per fragment, so 16 → 48 triples that loop in the ground shader.
      Measure the GPU cost before changing it. A range past the window renders FLAT while
      `ridge_blocks` still refuses it, so this number is a correctness bound, not just fidelity.
    - *The topology:* **Houston's algorithm** (Robin Houston — Aldous-Broder until ~⅓ of the
      grid is carved, then Wilson's, taking the fast half of each and inheriting Wilson's
      UNIFORM spanning tree). ⚠️ At this size the performance argument is moot and the quality
      one is the point: measured, the teardrop holds **156 land cells** (208 total), funnelling
      to a SINGLE cell by d3000 — so any algorithm runs in microseconds. ⚠️ And a spanning tree
      is a **perfect** maze, one path between any two cells, which is the opposite of the
      "deliberately not a tree, with terminal branches" this item already asks for and of the
      *"multiple explorable paths"* the owner asked for directly. **Braiding is not optional**:
      knock out a share of walls to make loops, keep some dead ends for the dungeons.
    - *The grid halves* — `ring_step` and `cell_width` 250 → 125, so ~156 land cells becomes
      ~600 and the maze is a labyrinth rather than a 10-14 decision route network. Key packing
      survives (`Cell::key` is `ring << 7 | sector`, peak sectors ~24 → ~50 against
      `MAX_SECTORS` 128). ⚠️ Watch the noise floor `Grid::sectors`' own comment warns about: at
      125 a biome blob is half as wide, and that function exists because a bug once cut the
      deep corridor into 3-unit cells.
    - *Then EXPRESS the maze, most organic first* — a resolution chain, not a biome lookup:
      **(1) reuse what is already lying on the edge** (a strait, a lake shore, a mountain that
      already runs along a maze boundary IS that wall — free, and the most organic outcome
      available); **(2) add the biome's own landform** where nothing coincides (a range in
      ashfall, a water channel in mire, a lake spur where the terrain has a hollow);
      **(3) fall back to props and built walls** where terrain cannot express it — a treeline,
      a rock line, an explicit wall. The passes invert identically: a strait's **isthmus**, a
      river's **ford**, a range's **gap** and a treeline's **opening** are one thing seen
      through four materials, and every one of those primitives already exists. What is missing
      is only the topology telling them where to be.
    - *Water is a wall material* (`WallMaterial::Water`), which is what makes the mire a
      wetland maze: `RiverNode` is already a polyline with a half-width where **a chain break
      IS a ford** — a wall with doors, already collided against by `apply_move`, already
      land-checked by `astar_route`, already drawn. ⚠️ Verified `river_depth` reads no elevation
      and no flow direction, so reusing chains as walls costs a doc correction (not every chain
      descends the terrain any more) and no invariant. ⚠️ It needs a `drown_proof` row: boundary
      channels go down before creatures, nodes and chests are placed, and that sweep is scoped
      to "the water just added".
    - *The per-section wall CAPS come out.* `ridge_max_per_section` and
      `prop_wall_max_per_section` truncate the maze to a budget, which is incoherent once
      topology decides what is a wall — and halving `ring_step` doubles the boundaries inside a
      section, so the caps would silently bind harder and leave MORE boundaries with LESS
      walling. Disabling ranges becomes `ridge_chance = 0`, one meaning per tunable.
      ⚠️ **`MAX_RIDGES` is 16 and the shader window is nearest-first**, so a range past the
      sixteenth renders as flat ground while `ridge_blocks` still refuses it — measure ranges
      in view before raising the population.
    - *What this DELETES:* `open_sealed_ground`, `route_yield_max_ranges`,
      `cut_pass_through_range`, `connectivity_max_carves`. All of stage 7 exists to repair
      topology that was never planned; under maze-first it is dead code, and
      `the_world_is_explorable_and_not_just_routable` becomes a cheap assertion that the
      algorithm did its job rather than a repair's guard.
  - *The teardrop:* rather than choosing which portion of the deep band is the prison —
    today `EXCLUSIVE` makes it the WHOLE annulus past d3000, ~15,700 units of arc you can
    arrive at anywhere along — **taper the land** by making `arc_half_rad` a function of
    radius in `coast::sea_depth`. Then "only the prison draws out here" and "the world
    funnels to a point" are one sentence, with no special case: `is_land` is already what
    movement, routing, placement and the shader ask. Deep rings get SMALLER, so
    `maze_radial_scale_cap` stops binding as a side effect.
  - *The loop:* the Shift erodes a found route → **anchor** it → an anchored route is a
    **ROAD** (fast travel, so you never re-solve ground you paid for) → player towns on held
    routes **link by teleport, and a link requires the route to still be held**. Town Portal
    still only ever returns you to the Hub; warping to a player town **costs chits every
    time** (a recurring sink), and you may only warp to a town **you have reached on foot**
    — without that, the first crew to solve the maze builds a ladder to d3200 for the whole
    server. ⚠️ `anchor_pin_radius = 90.0` pins a DISC; under a maze an anchor must hold
    **passes**, so a route of N cells costs N anchors and N upkeep.
  - ⚠️ *What it breaks:* a real route **doubles back**, and `route_point_at`/`path_y_at`
    assume the route crosses each ring exactly once; `ensure_frontier` streams by max radius
    and assumes outward progress; **"endless" ends** (CANON §B needs the amendment, not a
    quiet test edit); and `Area` stops being the structural unit, which reaches the client.
  - ⚠️ *The tension to watch:* a funnel makes the centre line geometrically shortest, so the
    taper itself is a reason to just head east — the thing the maze exists to prevent. Gentle
    taper through the mid-world, passes near the point deliberately off-axis, and a
    **tortuosity floor and ceiling** held by test.

  - *It also inherits `WG-6`'s density-at-depth question*, and answers it differently: not a
    band along the route, but **fill the cells that are reachable, at biome density**, with
    the taper shrinking the deep rings that made the problem. The constraint that killed the
    band comes with it as an invariant — **you must not be able to read the route from where
    the props thin out**. ⚠️ *Still unheld by any test.*
  - 🟢 **LANDED (#339-#341, #344):** the boundary maze (`pass_open`, orderless and pure in
    `(seed, a, b)`, with `[region_barrier]` porosity per biome — field and desert are the
    crossings, ashfall is a hunt for a pass); the **teardrop taper** (`coast::arc_half_at`,
    mirrored into both ground shaders); a wandering shoreline that is never a ruler edge; the
    **ring dungeons retired** (`dungeon_every = 0`) for dead-end cells paying a chest tier
    bonus; anchored routes reading as **roads**; the bend funnelled through one definition;
    **a Shift that finally repaints the ground** (`regions::Repaints` — it never did, because
    `WG-7` made a cell's biome analytic and the Shift predates it) with its region now a patch
    of cells; and **stage 5's `Area` cleanup + stage 6's micro maze** (below).
  - 🟢 **STAGE 5 — `Area` stops deciding things.** Its roles were *elevation, dungeon-ness,
    the Shift's region, streaming, the terrain wire message, density compensation*. The
    Shift's region is cells and density was already per-cell; **terraced verticality is
    deleted outright** — grid, connectors, cliffs-as-walls, the wire fields, the client's
    cliff mesh, six `Arena` fields, seven tunables and the `Terrain`/`Connector`/
    `ConnectorKind` types. It was provably unreachable (`raise_terrace` ran zero times), and
    relief is the heightmap plus peaks, which is world-space and cell-agnostic. Dungeon-ness
    is dead by tunable and left alone — a feature behind a knob, not a structural unit.
    ⚠️ **STREAMING DELIBERATELY STAYS RADIUS-BANDED.** `ensure_frontier` streams outward
    because the world *grows* outward, and every landform it delivers is already world-space
    — the section is a delivery envelope, not a decision. The breakages named above
    (`route_point_at`/`path_y_at` assuming one crossing per ring; `ensure_frontier` assuming
    outward progress) only bite once routes double back, and they do not yet: A* routes each
    section from its entry to `(end_x - setback, 0)`, so progress is monotonic. Latent, and it
    belongs with the stage that makes a route double back.
  - 🟢 **STAGE 6 — the MICRO maze.** The gaps in a walled boundary *are* the passes, and a
    bare gap is a doorway you run through without noticing. `push_pass_parts` furnishes a
    mouth with a **chicane**, **pillars** or a **throat**, from the cell's own material. It
    runs AFTER the route (A* does not collide with obstacles, so a part placed earlier is one
    the trail runs through), is refused from the clear tube, and may never seal its own pass.
    ⚠️ **Measured, it is SPARSE** — 4-8 furnished mouths and 14-35 pieces per world out to
    d1600 — because its density rides on `ridge_max_per_section = 6`, deliberately
    conservative and never tuned against play.
  - ⬜ **WHAT REMAINS:** **stage 7** (player towns + teleport links, with `BD-5`);
    **wall-density tuning** (the cheapest real win — stage 6's sparseness rides on it);
    the **prison end-game** (Termina/Nestiph/Slake exist as bosses with biomes, but the raid
    scoping of §3.6b and the opening mechanic of §3.6a are unbuilt — there is no prison gate
    in the code); and the two invariants the design asks for by test (a **tortuosity floor
    AND ceiling**, and the props-thinning constraint above).
  - 🟢 **LANDED so far:** the boundary maze (`pass_open`, orderless, pure in `(seed, a, b)`,
    with `[region_barrier]` porosity per biome so field and desert are the crossings and
    ashfall is a hunt for a pass); the **teardrop taper** (`coast::arc_half_at` — the fan's
    half-angle is a function of radius, mirrored into both ground shaders, so "only the
    prison draws out here" and "the world funnels to a point" are one sentence); a wandering
    shoreline that is never a ruler edge; **the ring dungeons retired** (`dungeon_every = 0`)
    in favour of dead-end cells paying a chest tier bonus; anchored routes reading as
    **roads**; and the bend funnelled through one definition (it was inlined eight times).
  - 🟢 **AND A SHIFT NOW REPAINTS THE GROUND — it never did.** `WG-7` made a cell's biome
    ANALYTIC (a pure function of the grid, the seed and the gate, which is what lets a world
    stream with no lookup table), and the Shift predates it: it swapped `Area.biome`,
    re-scattered the props, dealt Force damage and printed *"Mire became Desert"* while the
    **floor stayed mire for the life of the world**. Nothing failed, because the Shift is
    *applied* correctly — the stale comment on `world.shift` even said the retile repaints
    the ground "for free". `regions::Repaints` is the delta (capstone > repaint > seed, held
    by test, mirrored into `rg_biome_of`), and in the same change **a Shift's region became a
    patch of cells** rather than a whole annulus — repainting a ring would have handed back
    the rings in the one moment the player is watching the land change.
- [ ] **FS-1 — Camping in the field.** An item or mechanic to make a temporary
  safe rest in the maze (heal/regroup/pass time, with risk — think
  Warding-Tent/Sanctuary-Campfire family from GDD §5, generalized to a solo rest).
  Define what camping restores and how it can be interrupted.
- [ ] **FS-2 — Weather that does something, per biome.** Weather should have
  **mechanical** effects in the field (visibility, movement, encounter/harvest
  modifiers, elemental interactions) and be **biome-appropriate** — deserts should
  rarely rain; each biome gets its own weather table. Seeded + server-authoritative
  so it's fair. New `[worldgen]`/`[weather]` tunables.
  - 🟡 **The SHARED half landed with `FS-5`; the MECHANICAL half is what is left.** The
    storm cycle was client-side, unseeded and not per-biome, so two clients in one world
    could disagree about whether it was raining. It is now derived from `(seed, tick)` by
    both sides through [`meld_proto::sky`](../shared/meld-proto/src/sky.rs), and it is
    **biome-appropriate**: `[weather] rain_chance` is a per-biome chance that a given
    cycle's storm actually wets that biome, so a desert spends nearly all its storms windy
    and dry (0.05) where a mire is soaked (0.90).
    - ⚠️ **The CADENCE is global and only the precipitation is local**, which is the whole
      trick. Per-biome phase lengths would put each biome on its own calendar — the sky
      would jump as you walked across a boundary, and a party spread over two cells would
      be back to disagreeing about the time, which is the bug this system exists to fix.
    - **Still to build:** the mechanical effects — visibility, movement, encounter and
      harvest modifiers, elemental interactions — plus the rest of a per-biome weather
      *table* (today a biome varies only in how often it rains, not in what falls).
- [ ] **FS-3 — Richer environmental effects (and they emit light).** Expand ambient
  HD-2D life like the **night fireflies**, and make such effects **light sources**
  (the fireflies should actually emit light), plus more per-biome/per-time-of-day
  flourishes. Client HD-2D pass — see the HD-2D pipeline notes; verify by native
  screenshot at night.
  - 🟡 *The named half shipped:* **fireflies emit light** — every fourth mote carries a warm
    `PointLight` (few and short-range on purpose: overflowing the light clusters flickers),
    so they cast a real glow instead of only being emissive. Stars fade in at night, a dim
    cool moon replaces the sun's directional fill, Ashfall sifts ash, and ground detail is
    biome-gated. What is left is the open-ended part — *more* flourishes, and hanging them
    off a real time-of-day (`FS-5`) rather than each client's own sky.
  - ✅ *And the dark is legible again:* the battle screen's night glow was handed to every
    `SpriteQuad`, heroes AND creatures. A hero self-illuminates because it CARRIES a lamp
    (a co-located point light cannot light the billboard it sits inside) and its material
    is emissive-TEXTURED by `animate_chars`; a plain creature's was not, so the glow was
    added flat across the quad and the whole enemy row rendered as solid white
    silhouettes — the Explorer's lantern read as a bug that erased the art. The glow is
    gated on `PlayerGlowSprite` now, and `hd2d::sprite_material` gives EVERY sprite
    billboard its own texture as its emissive layer, so the trap is closed by
    construction rather than by remembering. `MELD_WORLD_FEEL="sky_t=0.0"` pins the
    opening time of day, which is what makes "verify by native screenshot at night"
    a thing you can actually do — nightfall is otherwise minutes in and gone again
    before a capture lands, which is how this shipped unseen.
- [ ] **FS-4 — Gatekeepers & unique bosses.** 🟡 *Shipped Elites + Gatekeepers:* the
  (previously dormant) `EncounterClass` pipeline is now live — a fraction of creatures
  roll **Elite** champions (tougher, ~3× loot) and a **Gatekeeper** boss guards every
  biome-border pass (a wall of HP on the door, unavoidable, with a fat guaranteed
  reward). Every champion also rolls an **affix** (Swift / Brutal / Armored / Giant /
  Vicious) that twists the fight and rides its battle name, so no two feel the same.
  Stats + loot scale via `[encounters]`; the client sizes + tints them distinctly;
  the merge cap already differs for gatekeepers. `meld-world`
  (`promote` + placement), `meld-server` (loot spike), unit-tested. **Remaining:**
  unique *boss mechanics* (special attack patterns, not just big stats), **class-emblem**
  drops feeding CL-1, and a proper boss arena.
  See [`behaviors/combat-atb.md`](behaviors/combat-atb.md) battle merge.
  - ✅ **A RAID BOSS SAYS IT IS ONE** (the "party-scaled HP over a full merge" line, closed).
    `gatekeeper_hp_mult` was 10.0 and commented *"sized to the party over a merge"* — so every
    gatekeeper was secretly a four-party boss and none of them mentioned it. Measured through
    `mcp/`: a level-40 party ground a **66,792 HP** gatekeeper for **464 turns** with nothing on
    screen to warn it. The scale is a declared property now
    ([`meld_proto::warbands`](../shared/meld-proto/src/warbands.rs)): 1 party unlabelled, then
    **Colossus** (2), **Leviathan** (3), **Worldbreaker** (4), capped there because
    `merge_cap_gatekeeper_instances` is 4 — a boss sized for more parties than may legally
    merge is one nobody can bring enough people to.
    - **One number is the source of the size AND the name**, so a four-party wall can never be
      labelled a two-party one; that mismatch is the entire bug. HP and XP ride the count,
      **attack does not** — a raid boss is a longer fight for more people, not one that
      one-shots whoever arrives first, and XP has to scale or the raid is the worst use of
      everybody's time.
    - `gatekeeper_hp_mult` now means **per party**, at **5.0**: an ordinary gatekeeper is a
      wall one party can finish, a Worldbreaker is 20x. 2.5 was tried first and
      `outgrowing_a_fight_lets_you_stomp_it` caught it — that test holds a boss at parity to
      20+ rounds and 2.5 folded one in twelve.
      - ⚠️ **CR-14 raised it to 22.0.** Every number in this bullet was measured by a party
        of FOUR meeting `encounter_party_scale`'s further 4.4x; with that retired the
        constant has to carry the multiple, or the boss is a quarter of the fight it was
        tuned to be. The fight a party meets is unchanged.
    - ⚠️ **Why a static multiple works at all:** `encounter_party_scale` is a four-entry table
      indexed by hero count and **clamped to its length**, so creature HP stops growing past
      four heroes. A sixteen-hero merge faces the same pool a lone party of four does while
      bringing four times the damage. Without that clamp the table is superlinear — more
      people would make the fight *harder* and raid content would be structurally
      inexpressible as HP. It is also why multiplying by the party count does not double-count
      the merge.
      - ⚠️ **CR-14 removed the table entirely, which makes this simpler rather than wrong.**
        Nothing anywhere scales a creature to the crowd in front of it now, so "sized for N
        parties" is expressible as HP by construction rather than by a clamp holding.
    - **It announces itself before the touch.** `parties:<n>` rides the mob tag as a
      `key:value` in the same SET as `boss:` / `held` / `clash` / `quarry`, and the client
      floats the title and "N parties" at the TOP of the plate in the loudest colour — the one
      line there a player must act on before engaging. Ungated, like the ⚔ and the QUARRY
      plate: the world reporting a fact, not intel a perk buys. Battle names stack outward,
      "Colossus Vicious Ironmaw" — scale, twist, identity.
    - **Not yet:** nothing *enforces* bringing help; a solo party is warned, not refused. And
      no raid has been PLAYED — four parties merged on one gatekeeper is `qa/tests/raid_merge.rs`
      territory and is where a real measurement belongs.
  - ✅ **AND ITS ABILITIES ANSWER THE CROWD** (the "attack does not scale" line, followed
    through). Sizing a raid boss purely in HP made it *easier* per hero the more help you
    brought, which is the opposite of raid content. "Attack does not scale" is an argument
    about SINGLE TARGETS — a swing lands on one hero, so scaling it deletes whoever arrives
    before the merge fills — and taken seriously it is the argument FOR scaling the wide half:
    **a single-target blow is divided by the crowd in front of it and an all-enemy one is
    divided by nothing.**
    - **MEASURED**, playing world-generated gatekeepers out over five seeds: **12.5%** of an
      unlabelled boss's turns go wide, which puts a **Worldbreaker at sixteen heroes on 52%**
      of the per-hero pressure that same boss applies to a lone party — while carrying 20x the
      health. Four times the damage went in and each hero felt half the answer back.
    - `Fighter::raid_parties` buys **CADENCE, never magnitude**: the party-wide rows
      come round sooner and are rolled oftener (`[encounters] raid_wide_weight_per_party` /
      `raid_wide_cooldown_per_party`), every number a hero takes is the one an ordinary
      gatekeeper deals, and a shortened cooldown never undercuts its own telegraph. Nothing
      here can turn a hit into a one-shot, which is exactly why it is safe where scaling attack
      is not. Single-target rows are left strictly alone — raising them would be the
      attack-scaling mistake wearing a cooldown's clothes.
    - ⚠️ **THE BIAS IS ON THE ROLL, NOT THE POOL — a crossing with `CN-7`, caught by rebasing.**
      An ability's authored `weight` is read for a second purpose: `signature_ability` picks the
      rarest one as the rebuke. Scaling weights in the kit therefore changes what counts as a
      boss's signature, in the worst direction — the rows a raid tier makes common are exactly
      the wide capstones. Measured on the roster, **five of ten bosses** had their rebuke
      downgraded from their apocalypse (SERMON OF SILENCE, THE DEPTHS RECLAIM, IRONMAW RAMPAGE,
      COLLAPSING SORROW, ASHFALL APOCALYPSE) to a small single-target poke, so a Worldbreaker
      answered an interruption *more weakly* than the ordinary version of itself. The pool stays
      authored content now and the encounter biases how it is rolled, which also makes
      "magnitudes, telegraphs and level gates untouched" true by construction rather than by
      test. `a_raid_tier_never_changes_what_a_bosss_signature_is` is the guard.
    - Wide share climbs **12.5% → 23.5% → 32.9% → 41.8%** across the four rungs, taking a full
      raid to ~132% of the one-party per-hero baseline and an under-manned party to ~164% — a
      raid boss is the *worse* fight now, not merely the longer one. The test **plays** the
      fight and asserts the **ratio** (`per_hero`), never the rates.
    - ⚠️ **THREE BOSSES IN TEN COULD NOT GO WIDE AT ALL**, and only playing it found that:
      `sepulcher`, `rustfang` and `gloamhound` had their ONLY party-wide ability gated at
      **level 45** while `gatekeeper_min_distance` puts the first gate boss at **24** — so a
      third of Worldbreakers were labelled raid bosses that could only ever hit one hero at a
      time. Each has its mid-tier wide row now (the rung the other seven already had), and
      `every_boss_can_go_wide_at_the_level_a_gatekeeper_is_first_met` derives the required rung
      from balance and refuses an hp-gated row as the answer — existence in the pool is not
      reachability.
    - ⚠️ **A harness whose heroes only DEFEND under-samples the wide half**: the boss never
      drops below its own `hp_threshold_pct` rows, so its enrage abilities never unlock. That
      artifact hid the level-45 gap through the first two measurement passes.
    - **Still not enforced, and still unplayed as a real merge**: this closes the arithmetic,
      not `qa/tests/raid_merge.rs`. Sixteen heroes actually converging on one gatekeeper is
      where the per-hero figures above get confirmed against a played raid rather than a model.
  - ✅ **A boss NAMES ITSELF on the overworld.** `boss_kind` reached the client only at
    battle assembly, so an end-fight peer, a Gatekeeper standing in the pass and an
    `AD-4` bounty mark all rode the snapshot as the host creature they overlay
    (`mob:bog_stinger:beast`) and drew as ordinary wildlife — the thing the whole walk
    out is pointed at was invisible as anything special until you touched it. Exactly
    the failure mode the `pack:` token had. The identity now rides the tag as
    `mob:<kind>:<faction>:boss:<key>` (a `key:value` token in the same SET as `held` /
    `clash` / `quarry`, so it composes with them), the client renders the **boss sprite
    set** from it (`boss_frames`) instead of the host's billboard and floats its
    **title** on an ungated name plate, and `mcp/`'s `look` prints the title beside the
    host kind — matching a boss by name was impossible before, which is how the gap was
    found. Keys and titles are one shared registry
    ([`meld_proto::bosses`](../shared/meld-proto/src/bosses.rs)) that the client, the
    engine's `boss_display_name` and the asset loader all read, and both Gatekeeper
    placements now go through `become_boss` — writing `boss_kind` directly had left
    every gate boss wearing its host's LINEAGE, which is the bug `become_boss` exists
    to prevent.
- [x] **FS-5 — Day/night cycle as a first-class system.** ⚠️ *Was: the sun already rises,
  client-side only.* `advance_sky` accumulated wall-clock into a 10-minute day per client
  and ran its own storm machine seeded off nothing — so two people standing on the same
  patch of ground could disagree about whether it was night and whether it was raining,
  and nothing could be *gated* on the time of day because there was no such fact.
  - **The clock is the world's tick counter**, which already exists and is already what
    CANON §W2 insists everything be scheduled against ("never wall-clock"). The Shift is
    scheduled that way for the same reason, and it buys the same two properties here: a
    world replays identically from `(seed, tick)`, and a world that slept wakes at the
    right hour **by construction** rather than by anyone remembering to advance a clock.
  - **[`meld_proto::sky`](../shared/meld-proto/src/sky.rs) is the one registry both sides
    read** — time of day, the four-phase cycle, super-storm severity and per-biome
    precipitation, all pure functions of `(seed, tick)`. Its magnitudes ride `run.started`
    for the same reason `regions`' do (the client has no `balance.toml`), including
    `tick_ms`: every duration in the struct is in ticks, so the struct says how long one
    is rather than letting the client guess the server's cadence and drift by design.
  - **Nothing about the sky is sent per frame.** The server restates the tick every
    `[weather] sky_sync_ticks`; the client runs its own estimate forward and derives
    everything locally. A 60 Hz sky on the wire would be absurd, and a sky the server
    interpolated *for* the client would be a second clock able to disagree with the first.
    The correction is a SNAP, not a nudge — both sides hold the same integer.
  - **What stays a look stays client-side.** How fast a given client eases the trees into
    a gust is smoothing, not a fact, and stays on `WorldFeel` with the rest of the look —
    the same line `BattleFeel` draws. So does `MELD_WORLD_FEEL="sky_t=…"`, which still
    pins a night for a screenshot when there is no world clock to read.
  - ⚠️ **Weather still has NO mechanical effect** — no visibility, movement, harvest or
    elemental modifier. That is the rest of `FS-2`. What landed is the shared,
    authoritative sky those rules have to hang off.
- [ ] **FS-6 — Biome hazards: let the field itself hurt you.** The overworld cannot
  currently damage anyone — all damage lives in the ATB battle — which is why
  [`lore/biomes.md`](lore/biomes.md)'s 27 biomes are unbuildable: nearly every one is
  defined by a hazard, not by scenery. Generalise the one out-of-battle damage path that
  already exists (`apply_trap_hit`, today reachable only from authored dungeon traps)
  into placed overworld hazards. **Start with H-0: make Ashfall's existing `lava`
  obstacle actually hurt** — no new placement, wire field, or art, and it answers whether
  a field that hurts is *fun* before anything expensive is built. Hazards MUST be
  rejection-sampled out of `Arena::path`'s clear tube exactly like obstacles, with the
  existing property test extended to cover them, or guaranteed extraction quietly stops
  being guaranteed. Design, primitives + sequencing:
  [`proposals/biome-hazards.md`](proposals/biome-hazards.md).

---

## Epic CR — Creatures & the living world

Make the overworld feel inhabited, not decorated. Creatures already roam, belong
to **factions**, take real damage in hostile-faction skirmishes (their `hp/max_hp`
is a live bar), and leash to their spawn / stop roaming when `in_battle` — see
`meld-world::Arena::step_creatures` / `MonsterSpawn`. This epic builds the ecology
on top. **Hard constraint (the user's, and correct): keep it tightly instanced and
budgeted so the creature sim never threatens the single-owner loop or the server**
— see CR-4.

> **Design doc:** [`proposals/living-ecology.md`](proposals/living-ecology.md) now
> specs this whole epic end-to-end — the CR-4 sim budget (LOD/caps/determinism), turf
> wars + ground loot (CR-2), diets/needs/sleep (CR-3 + FS-5), flora growth, breeding &
> growth stages, herds/alphas/swarms/splitting, materials-for-crafting (MS-1), and the
> bestiary (CR-5) — with a phased build plan (E0 first) and CANON deltas. Boxes stay
> unchecked until code lands.
>
> **Build order & the `SC-3` dependency (doc §J).** Most of the ecology (E0–E2, E5)
> pays off **within a single run** and builds on today's ephemeral world **now**
> (E2 needs **FS-5** first). The *durable* payoff — the trophic **cascade** where an
> over-farmed region stays thin **across sessions** (doc §I) — is gated on **SC-3**
> world persistence: the ecology overlay is the writer of SC-3's *"population diffs"*
> seed-delta line. Deterministic seed-gen (shipping) is **not** persistence; the
> cascade needs SC-3's event log. Build the sim on the precursor, wire persistence when
> SC-3 lands (no sim rework). A **wiped region always recovers** via a colonization
> trickle seeded from the biome table (local extinction possible; global impossible).


- [x] **CR-17 — A fight opens on whose BACK it was.** Reported from play: *"every fight
  starts as an ambush."* True — the opening was read off `MonsterSpawn::hunting`, which
  is set for any creature with a hero inside its aggro radius, an order of magnitude
  wider than touch range. So every fight with an aggressive creature was an ambush and
  the `CR-15` initiative roll never got a turn.
  - *Shipped:* an avatar and a creature each carry a `facing`, and `approach_of` reads
    the pair — it came at your back = Ambush, you came at its back = Surprise, near
    face-on = Rolled. A Psyker's pin still outranks both. The rear arc is deliberately
    wider than a hemisphere: at 0.0 every encounter is a back-stab one way or the other
    and `Approach::Even` becomes unreachable.

- [x] **CR-10 — A wandering creature actually goes somewhere.** Reported from play:
  *"creature movement in the overworld makes no sense whatsoever."* The wander
  DESTINATION was re-rolled inside the movement pass on **every tick** — a fresh angle
  ten times a second at the 100 ms authoritative tick — so every creature in the world
  was chasing a point that teleported around its leash faster than it could walk. It
  walked at full speed and stayed put. Measured over 30 s, 400 creatures, no players in
  the arena to chase:

  | | before | after |
  |---|---|---|
  | path walked | 47.8 tiles (full speed throughout) | 28.8 (it pauses now) |
  | net displacement | **0.87 tiles** | 4.63 |
  | furthest from start | **1.93 tiles** | 7.30 (leash is 9.0) |
  | straightness (net/path) | 0.018 | 0.186 |

  98% of the motion cancelled itself out, and because the client picks its 8-way facing
  off frame-to-frame movement (`hd2d::animate_chars`), the sprites **spun on the spot**
  as well. Epic CR's own header said *"creatures already roam"* — that is the assumption
  this retires.
  - *The destination outlives the tick that picked it* (`MonsterSpawn::wander_to`), and a
    leg is bounded by TIME as well as by arrival (`[ai] wander_leg_seconds`) — a
    destination can walk a creature into a rock, where the per-axis slide leaves it
    grinding against the same tree for the rest of the dive.
  - *It stands still sometimes* (`wander_pause_chance` / `wander_pause_seconds`). A
    creature that walks every tick reads as machinery; the pause is what makes it read
    as grazing, and it is cheap to lose in a refactor because nothing else observes it.
  - *The destination is drawn from the leash DISC, not its rim* (`sqrt` for a uniform
    draw over the area), so a creature crosses its territory instead of only ever
    visiting the edge. The old `y * 0.4` axis squash is gone: `home` is world-space, and
    in the radial fan a squashed y biased every creature into walking radially (in/out)
    when tangential movement is what reads as roaming.
  - Both halves are held by test, and the density one carries a **vacuity check** that
    puts the per-tick re-roll back and proves the new bar fails — anything that
    reintroduces destination churn fails however it is written.
  - *Why nobody had seen it.* `MELD_AUTOPLAY`/`?autoplay` could never leave town —
    `city_input` returns early while a town-tour step is open, and the tour opens on every
    account in the in-memory embedded build — so `view_biome.sh` and every `?autoplay`
    screenshot had been capturing the hub. `render_town_tour`'s half of that landed on
    `main` concurrently and `main`'s version is kept; this branch adds the same rule for
    the "Before You Dive" card, which nothing had covered.

- [ ] **CR-1 — Per-creature distance modifiers + deep-biome palette & rarity.**
  Beyond the global `stat_mult(d)`, give each creature its own distance-scaled
  modifier table, so pushing *further out than usual* meaningfully changes what you
  face. Signal it visually: deeper/harder zones get a **randomized, shifted color
  palette** so a dangerous variant reads at a glance, and those tougher creatures
  drop **higher-rarity** gear (GR) and collectables (CR-5). Loot rarity scales with
  distance. *Accessibility: the palette is a bonus cue, never the only one — pair it
  with a redundant non-color signal (level tag / nameplate / icon), see UX-2.*
- [x] **CR-8 — The shallow ring is an on-ramp, in the RANDOMIZED world.** The tutorial
  is opt-in, so a returning player's real second dive is the randomized world — and
  measured there, a level-1 solo won **28%** of its opening fight. Three causes, all
  fixed, all measured rather than reasoned about:
  - **Champions had no distance gate.** Elites were gated only on "not the first
    creature of an area"; peak Gatekeepers only on `hub_safe_radius` (13 units), so a
    `gatekeeper_hp_mult` (10x) boss could stand a few paces from the hub; and seam
    Gatekeepers mount every biome boundary, the first of which is d=100. Now
    `elite_min_distance` / `gatekeeper_min_distance`.
  - **Biome rosters are not interchangeable** even though their scaling is: at the
    same distance and level, forest led with a 32 HP / atk 7 `sporeling` and tundra
    with a 120 HP / atk 14 / def 9 `glacier_maw`. `[biome_gate]` holds ashfall, desert
    and tundra outward.
  - **Bruiser armour could not be distance-balanced.** Flat `def 9` erased 75% of a
    level-1 hero's hit and ~0% of a level-40's, so the "same power budget" the balance
    file claimed was never true. Tankiness moved into HP (def 8-9 -> 3, HP ~120 -> ~155).
  - Plus `[world_scaling] onboarding_floor`/`onboarding_distance`: creature power ramps
    from 0.6 at the hub to full by d=200, and is **exactly 1.0** past it, so the deep
    game is untouched. Result: level-1 solo **83%**, level 3+ 100%, while an *ungeared*
    four-hero level-20 party still only wins 83% of deep fights at ~59s.
- [x] **CR-6 — Encounter packs: a leader and its minions (fights stop being duels).**
  Creatures were placed one at a time at `monster_spacing` gaps, so `group_around`
  almost never caught a second one and every fight was a party-of-four versus **one**
  creature — the root cause of "fights are too easy", of nobody needing heals, and of
  thin per-fight XP (the battle already sums each creature's reward, so a duel pays for
  one creature). A share of spawns now come as a **leader** (1.7× HP, 1.2× atk — a step
  above standard, below an Elite) surrounded by 2–5 **minions** (0.45× HP, 0.6× atk:
  the "one big spider with four little ones"), clustered inside `[ai] group_radius` so
  touching any of them pulls the whole pack in. `pack_mixed_chance` makes some minions a
  *different* species than their leader (mixed groups). Pack frequency and size scale
  with tier; never in the spawn section or the tutorial, so onboarding stays calm.
  Group size follows an explicit **distance ramp** (`[[encounters.group_ramp]]`), not a
  dice roll, so progression is a readable curve: **duels to 150** (learn the ATB one
  creature at a time) → **duos 150–250** (same species) → **mixed triples 250–350** →
  **quads 350–500** → **fives past 500**. Each band carries its own `chance` (some spawns
  stay solo, so a band has texture) and `mixed_chance` (species mixing ramps too). A pack
  also clears `[ai] group_radius` behind it, so two adjacent packs can't merge into an
  accidental eight-creature fight. Measured per band: 1.01 / 1.57 / 2.04 / 2.96 / 3.75
  creatures per fight, biggest 2 / 2 / 3 / 4 / 5 — up from a flat ~1.08 everywhere.
  `the_encounter_ramp_climbs_band_by_band` prints the table for tuning
  (`cargo test -p meld-world the_encounter_ramp -- --nocapture`).
  Feeds `P1-2` (combat feel) and is the placement half of the ecology epic's
  herds/alphas line.
- [x] **CR-7 — Pack AI: a pack fights like a pack (and clearing one is a decision).**
  Placement made packs exist (`CR-6`); this makes them *behave*. Three rules, all
  `[encounters]` `[TUNABLE]`s, carried into battle on `Fighter::pack_role`:
  - A **minion hits harder while its leader lives** (`pack_aura_atk_mult`) and softer
    once the pack has routed (`pack_rout_atk_mult`), so breaking the big one is felt
    immediately.
  - A **leader is shielded by its living minions** (`pack_guard_per_minion`, capped by
    `pack_guard_cap` so a big pack is never immune) — clearing the littles first is the
    other valid line.
  - **Killing the leader routs the littles**: they lose the aura and bolt when they drop
    low, announced per minion as a `routed` status so the client can show the moment the
    fight turns.
  Which order is better depends on the pack, which is the point — a pack fight is a
  *decision* instead of just more HP. Lone creatures, elites, gatekeepers and heroes are
  untouched by all three rules (tested).
- [x] **CL-1 — The two reserved orders land: the Iron Hull monk and the Rift Knight.**
  Both keys had been *reserved* rather than recycled for a long time — `iron_hull` because
  the Phoenix Guard was wearing a kit borrowed from that order (its balance keys are still
  named `phoenix_guard_swell_*` / `_root_*` / `_shock_*` / `_toll_*` after it), and
  `rift_knight` because the Wall Defense Force lore named it. The reservation existed so
  that a hero persisted under either key would never silently wake up as the wrong class;
  this is that day, and the enum test flips from "must not deserialise" to "must
  deserialise to ITSELF".
  - **Order of the Iron Hull** (Hybrid, 8 rows) — **no armour, no weapon**: Light/Robe
    only, bound hands rather than the lore's oar, and it survives by not being hit.
    ⚠️ Its Dex was first written at exactly `dodge_dex_floor`, which is a `<=` — so the
    whole "rides a blow rather than eating it" design evaluated to **zero dodge**,
    silently, behind a stat line that looked deliberate. **Unarmored Defence** (the D&D
    monk's) is the other half: a per-level `def` term nothing else in the game has, sized
    to out-climb plate slowly. Rows: Oar-Fighter · Sea-Legs · Swell-Step ·
    Structural Rooting · Kinetic Shock · Hull Resonance · The Resonant Wake · Toll of the
    Deep. The order's authored rank perks became the ladder, remapped from the lore's
    D&D-style L5/9/13/17 onto `skills::RUNGS`. **It is not a second Phoenix Guard**: the
    Guard stands and absorbs, this order rides and returns, so every damage multiplier
    sits *below* the Guard's and is paid back in tempo. Its structural trade is the
    acoustic half — the Resonant Wake and the bell land as **Ethereal**, the only
    sound-shaped damage in the game, so a melee order with no armour owns the one martial
    answer to a back rank that is not a bow.
  - **Rift Knight** (Martial, 6 rows) — **polearms only**, two-handed, so no off-hand and
    no ranged answer at all (`Spear` deliberately does not reach). That is the class, not
    a gap in it: a drop-trooper teleports past the front line instead of shooting over it.
    Rows: Blink Lance → Kinetic Payload · Recall Blade ·
    Dimensional Dive → Breach Point · Blast-Gate Lockout · Phase Delay · Grand Cataclysm.
    A dragoon whose leap is a teleport. **`Fighter::phased_until` is the new primitive**:
    the knight leaves the field entirely — unreachable and unable to act — which is what
    lets it carry the highest single-target numbers in the game without being a balance
    problem, because its damage-per-turn is nothing like its damage-per-blow. Phasing is
    deliberately NOT modelled as fleeing (which clears `alive`): a diving hero that read as
    dead would count toward a party wipe and end the fight its own ability was meant to
    win. And the reach filter FALLS BACK when it would empty — a creature with nobody to
    swing at is the same unbounded stall a gauge cap causes.
  - Two lore features are deliberately **left unbuilt** rather than reinvented wearing
    their names: Flicker Step is a *reaction* and Impact Rupture is *positional*, and this
    engine has neither (the Psyker's Dampen/Static/Vent are unbuilt for the same reason).
    The lore's Force damage is **Ethereal**, never `DamageType::None` — None bypasses the
    modifier map entirely and is TRUE damage, which three classes dealt by accident for a
    whole release.
  - Everything a class needs, not just the kit: unlocks (`EliteFelled`, a fully-wired
    milestone that *no unlock consumed*, now the Rift Knight's; four heroes at 40 for the
    order whose doctrine is endurance), stat blocks, weapon families and armour weights,
    one keyword affix each (`rooted_start`, `breach_primed`), gear nouns + `CLASS_KEYS` (or
    the class can never find loot), `ability_effects` lines, and overworld perks — the
    Iron Hull's Resonant Wake deterrent and Hull-Listening, the Rift Knight's loot Recall
    and **Inertial Nullification**, which lets it step off a terrace anywhere. That last is
    a new traversal verb and is strictly DOWNWARD: "no free climbing" is what keeps a
    terrace real terrain, and falling is the half that cannot skip content.
  - The battle menu and targeting needed **no client change at all** — both read
    `meld_proto::skills`. That is the "never reintroduce a list of ability keys" rule
    paying for itself.
- [x] **CR-13 — Like does not fight like, and a faction is not a species.** Reported from
  play: "we need to be careful that 'like' monsters don't attack each other… certain
  monsters from different factions may not attack other factions and may actually join a
  pack." Half of that already held — `HOSTILE_PAIRS` is an allow-list, so `beast` and
  `construct` genuinely ignore each other — and half was broken everywhere.
  - **A creature's faction is handed down, not inherited from its kind.** `become_boss`
    gives a rite's retinue the boss's lineage; `join_pack` conscripts a minion. Measured
    over three seeded worlds: **all 15 species held more than one faction, and every one of
    them held two that are hostile to each other**, so two of the same animal would hunt
    each other for no reason a player could read.
  - ⚠️ **`CR-11` widened this from two factions per species to five** by handing the
    leader's faction down unconditionally — it fixed the inside of a pack and broke the
    outside.
  - `creatures_at_odds` / `battle_at_odds` check **species first and unconditionally**, and
    all four call sites (overworld chase, the overworld damage pass, and two in battle) go
    through them — one rule, one function, because a pack that ignores itself outside and
    brawls the moment a fight starts is the worst of both.
  - **Conscription is now the exception**: a minion keeps its own faction unless it is
    genuinely at war with its leader, so a boar can follow a golem and still be a boar.
    That is the "may actually join a pack" half, and it falls straight out of the allow-list
    already being sparse.
  - ⚠️ **The undead rite therefore conscripts EXPLICITLY**, not via `join_pack`. Making
    conscription conditional broke a canon rule on the way past — "a rite's retinue is its
    own dead, whatever the local wildlife is" — because a species the table does not mind
    (construct beside undead) would have kept its own name and walked into the set-piece
    alive. An ordinary pack is an alliance; a rite is a raising.
  - Packs at war with their own leader: **0**. Turf war survives (cross-faction clashes
    still fire), held by a non-vacuity assert so the test cannot quietly stop proving
    anything.
  - Deliberately NOT carved out: a risen boar and a living boar are the same species and so
    will not fight. One line, in one place, if that reads wrong in play.
- [x] **CR-12 — Fewer packs, and room to walk between them.** Reported from play, right
  after `CR-11` landed: "maybe we should lower the number of spawned packs and put more
  space in between creatures." Both halves were right, and `CR-11` is *why* — packs used to
  come apart (45% of a pack gone in two minutes, a fifth of leaders alone), so the authored
  pack chances had never once been what a player actually met. Fixing cohesion made every
  one of them land at full strength for the first time, and the deep world went to **78% of
  all encounters being groups of ~4**.
  - Pack `chance` down across the ramp (0.55/0.7/0.8/0.85 → 0.4/0.5/0.55/0.6), which
    restores roughly the frequency players were experiencing before while keeping it a
    deliberate curve instead of an accident of drift.
  - **`monster_spacing` turned out to be nearly inert at depth**, which is the finding worth
    keeping. `lanes` is purely geometric and never reads it, so past
    `creature_radial_lane_cap` the nearest creature is in an adjacent LANE, not up the
    corridor. Swept: spacing 6.5→8.5 (+31%) bought +7% gap; lane cap 24→12 bought +32% and
    halved the population. Both were moved — spacing to 8.5 for the shallow bands where the
    cap does not bind, the cap to 16 for the deep world where it does.
  - Measured end to end (seed 424242, two minutes of world time). Groups: 8/45/64/74/77% →
    2/38/54/55/55% by band. Median gap between encounters: 13.3/13.6/15.1/16.2/21.6 →
    11.9/14.3/19.1/19.3/25.9, which finally clears `[ai] aggro_radius` (11.0) by more than
    one chase length instead of barely one.
  - ⚠️ **Total creatures fall 11,581 → 6,134 (−47%), and nothing was scaled to compensate.**
    XP is summed per creature, so that is roughly half the XP per unit of ground walked, on
    a curve that already puts four continuous hours at ~d1150 / level ~43. If pace matters
    more than crowding, the pack `chance` alone costs ~20% and the lane cap is the
    expensive half.
  - Retuning density **moves every seeded world** (lane 0 draws from the section's main rng
    stream), which broke a per-seed geometry assertion —
    `a_distance_is_a_ring_so_the_naive_landing_misses_the_route` now asserts the
    distribution (14 of 15 seeds land 178-1892u off route) rather than requiring every seed
    to.
- [x] **CR-11 — A pack stays a pack, and calls for the rest of it.** Reported from play:
  "packs exist, but a lot of the time there is no one in one." Two causes, both measured,
  and neither visible to any existing test because **every pack test ran on a freshly
  generated arena that had never been stepped**:
  - **Nothing knew a pack was a pack.** `encounter_class` said `leader`/`minion` and
    nothing linked them, so the only thing making a pack one encounter was that
    `group_around` happened to reach `[ai] group_radius` from whoever you touched — while
    each member independently drew its wander destination inside its own
    `leash_radius` **disc of 9.0, against a group radius of 6.5**. Two members could
    legitimately stand 21 apart. Measured over three seeds with no player in the world:
    2,189 leaders pulled **10,128 bodies at spawn (4.63 each) and 5,583 two minutes later
    (2.55)** — 45% of every pack gone, and **440 leaders (20%) standing entirely alone**.
    Members now carry their pack's identity (`MonsterSpawn::pack`, by id — `prune_defeated`
    compacts underneath live membership) and roam a `pack_leash` disc around their
    **leader's spawn point**, a fixed anchor held under half of `group_radius` by test.
  - **A mixed pack was spawned at war with itself and ate itself before anyone arrived.**
    `mixed_chance` makes some littles a different *species*, and species carry their own
    faction — which is the field `CR-2` reads to decide who hunts whom. **1,253 of 2,196
    packs (57%)** held a faction hostile to their own leader, and of the leaders still
    standing alone after the anchor fix, **42 of 48 had every pack member killed** rather
    than merely wandered off. A pack runs with its leader now: species variety kept,
    hostility not. The undead rite already had this rule; ordinary packs never got it.
  - Regrowth kept eroding them too — a felled leader or minion grew back as a plain
    `standard` loner — so `Fallen` carries the pack, the rank and the class, and the delta
    persists them (`serde(default)`, so a world stored before this still loads).
  - Together: lone leaders **440 → 20**, and the 20 that remain are the ecology working
    (15 lost a turf war), so the test asserts a **rate** rather than zero.
  - **THE CALL.** A leader that is losing spends its **turn** shouting, and its pack
    answers from `pack_call_radius` — deliberately far past a group radius, which is the
    whole point: a pack thinned by drift, by a turf war, or by the party's opening turns can
    get its bodies back. Armed by **either** reading of losing (its HP under
    `pack_call_hp_fraction`, *or* no living minions left), because a pack fight has two
    lines and covering one would make the call invisible to whoever took the other. Once a
    fight, capped at `pack_call_max`, and priced by the only thing a creature has to spend —
    a free reinforcement is just the pack's health written twice. It is **not** an authored
    ability: an ordinary leader has no kit, and an ability's `weight` is read as its *rarity*
    elsewhere (`CN-7`'s rebuke), so a new low-weight row would silently change what every
    boss that got it answers an interruption with. Arrivals come through `Battle::join` —
    the raid-merge door — built by the one shared `meld_run::enemy_fighters`, and ride the
    wire as `battle.reinforcements` with a shout over the caller, because creatures
    appearing from nowhere reads as the game cheating.
  - Found on the way: `Battle::tick` never drained `pending_events` (only `submit` did), so
    anything a **creature's** turn reported was silently dropped.
- [x] **CR-2 — Creatures fight each other, visibly, with consequences.** Hostile factions
  skirmish, lose `hp`, and **drop loot where they fall**
  (`GroundLoot`, auto-collected within `[ai] loot_pickup_radius`). ✅ *The clash is now
  VISIBLE and WATCHABLE.* A clash (`meld_world::Clash`) is derived from the blows a
  `step_creatures` pass actually lands — never from proximity, because plenty of hostiles
  stand inside each other's reach without swinging and a marker over each of those is
  noise. It lingers `[ai] clash_linger_seconds` past its last blow, since creatures trade
  on a cadence and a marker that strobed between swings would be worse than none. Its
  creatures ride the snapshot tagged `mob:<kind>:<faction>:clash`, and the client draws
  them the ⚔ a fighting player already wears **plus an HP bar that is not perk-gated** — a
  clash resolves in seconds and whether to wait it out is a decision you cannot make from
  an unmarked creature. `[V]` then WATCHES it through the same spectator feed a player's
  fight uses (`SOC-3`). And the loot it leaves **says so**: auto-pickup was silent, so a
  creature that died fighting another creature and left something behind was
  indistinguishable from one that left nothing — it now raises the same report a chest
  does.
  - **Damage PERSISTS, and the wound is visible.** Three places leaked it. (1) A creature
    that survived a player's fight — a flee, or a party wipe — resumed roaming at full,
    so softening something up and coming back for it was impossible and fleeing a
    nearly-won fight reset it. It now carries its battle HP back as a **fraction**
    (`Battle::combatant_health` + `BattleSlot::monster_combatants`), never the raw
    number — which was load-bearing while `encounter_party_scale` multiplied the pool by
    the party size (a four-hero party chewed through several times the health the spawn
    actually has), and is the rule the write-back still holds now that CR-14 has retired
    it. (2) `build_battle`
    built the enemy's *max* HP from its *current* hp, and `Fighter::new` sets
    `hp = max_hp` — so a creature at half entered the fight at "full" with half the pool.
    The damage was real (it died to less) and completely invisible: the bar read 100% and
    an execute scaling with missing HP found none missing. (3) On the overworld the bar
    was gated behind the Hunter's `intel >= 2`, so an ungeared party could not tell a
    creature at 20% from one at 100%. A **wound is an event the world is reporting**, like
    the ⚔ and the QUARRY plate, so it shows for everyone; the perk still reads the bar on
    untouched creatures, which is the 95% case where sizing one up matters.
  - **And it CLOSES.** `Arena::mend_creatures` mends
    `[ai] creature_regen_fraction_per_sec` (0.01) of max per second, so a half-dead
    creature is whole again in ~50s — a window you can run across. Without it the world
    is strip-minable by attrition (walk a ring, chip everything, come home to a map of
    half-dead things), which is the opposite of a living world. Suspended while it is
    clashing or in a battle — nothing mends while it is still being hit, and the clash's
    own linger is exactly what covers the gap between one blow and the next. Sub-1 HP is
    banked per creature (`regen_accum`) or the whole mechanic rounds to nothing on any
    creature under a few hundred max HP, which is every creature in the on-ramp; a
    creature at full carries no debt forward, so a healthy stretch cannot bank a burst.
  - The harness reads it too (`look` shows `(clashing, -43%)`), because a decision about
    where to walk that the harness cannot see is a decision nobody can measure.
- [x] **CR-14 — A creature does not scale to the party facing it.** Reported from play:
  *"we shouldn't be scaling the encounters with the party size… each creature should have a
  fixed EXP and a fixed health and fixed attributes for the level it is. So yes you will have
  an easy time if you stay early in the game… but it'll balance later."* Retires
  `encounter_party_scale` ([1.0, 1.9, 3.0, 4.4] on creature HP, indexed by hero count) — the
  balance key, the loader field, the `party_scale` argument threaded through
  `enemy_fighters`, and `BattleSlot::party_scale`. A creature's HP, attack, defence, speed
  and XP are now fixed by its level, which is fixed by its distance.
  - **The old argument was right and did not matter.** Four heroes bring four times the
    damage, so a flat encounter makes a full party's fights the shortest in the game — and
    a shorter fight is exactly what mustering should buy. Scaling the world to the party is
    what made DEPTH mean less every time a hero was added, and depth is the only difficulty
    axis this game has.
  - **The XP split is what keeps it honest.** A fixed creature pays a fixed pool divided
    among the heroes still STANDING, so a lone hero banks the whole thing over four times
    the turns and each of four banks a quarter over one: **XP per hero per unit of real time
    is identical at every party size**, and only fight length moves. ⚠️ `fights_per_level`
    therefore reads as a hero's own effort — a full party needs four times the fights, each
    about a quarter as long.
  - ⚠️ **It moved every authored boss number, and forgetting that would have been the
    regression.** Gatekeepers and the end fight were tuned by PLAYING them with a party of
    four, which met the 4.4x on top, so leaving those constants alone would have made the
    apex a quarter of the fight it was measured to be. The old full-party multiple is folded
    into the authored numbers (`gatekeeper_hp_mult` 5.0 → **22.0**, `end_fight_boss_hp`
    1000 → **4400**), where it says what it means: this is how big the boss IS, and depth
    escalates it from there. Same declaration `warbands` already makes one tier up — a boss
    says how many parties it is for, and **a lone hero loses to a Gatekeeper because they
    brought one hero, not because the world resized itself down to meet them.**
  - **MEASURED — you really need four heroes around d300 / level 24.** `party_size_sweep`
    plays the real encounter nearest a ring at the level that depth grants, over five worlds
    per cell, ungeared and attack-only (a FLOOR — gear is ~3.5x survivability and the kit
    ~42% more effective HP again). d25-d100 a lone hero clears everything at ~90% health;
    d150-200 it starts dropping fights and finishes on 42% against a full party's 93%; at
    **d300 a lone hero wins 0/5 and a full party 5/5 at 92%**. Past d400 the floor policy
    loses at every size, which is where gear and potions stop being optional.
    - ⚠️ The sweep levels the party WITH the depth; real play does not (~d1150 at level 43),
      so the real wall arrives earlier for anyone who walked there.
    - ⚠️ Five seeds per cell is not optional — one world per depth read as non-monotonic
      (d400 lost at every size while d600 and d800 won) because which species and formation
      stand nearest a ring is a coin toss.
    - ⚠️ And its first cut scored WINS AS LOSSES: the outcome comes back from `submit`, not
      from the next `tick`, since the killing blow ends the fight inside the call that lands
      it. It reported a level-3 party of four losing to one creature at d25.
  - Three tests asserted the retired rule and are replaced by two asserting the new one:
    `a_creature_is_the_same_creature_however_many_heroes_face_it` (every stat, at every
    party size) and `nothing_about_the_party_reaches_the_creature_it_is_fighting` (roster
    size and who is down both leave it untouched). `qa/tests/pacing_arc.rs` had the arc
    **inverted** — it held that a full party's fights are LONGER — and now holds the two
    claims the design actually makes: a full party's fights are shorter, and XP per second
    is flat across party size.
- [x] **CR-15 — A fight opens on a roll, and an ambush is the mirror of a surprise.**
  Reported from play: *"seems like we need to randomize battle order… we should roll
  everyone's initiative (with someone like the Shifter having advantage)"*, then *"then we
  could figure out ambush (monsters all attack first) or surprise (party attacks first)"*.
  - Every gauge used to start at 0, so the first round was a pure function of `speed_stat`
    — the same encounter opened the same way forever. `meld_battle::Opening` is three arms
    of one mechanism (an enum, not two booleans: `Surprise | Ambush` is not a state).
  - **Rolled** caps at `[battle] initiative_max` (0.45), well under a full gauge: a roll
    decides the ORDER and must never hand out a free turn. **Advantage goes to INNATE
    DODGE** rather than to a named class — the Shifter, the Iron Hull and the `runner_dodge`
    affix all earn it, and a dodge class added later gets it instead of being left off a
    list. ⚠️ Dex is deliberately not a bonus on top: it already buys `speed_stat`.
  - **Ambush** rides `MonsterSpawn::hunting`, written every step from the mover's own
    targeting decision. "Is it aggressive" was the cheap approximation and answers yes for
    a sleeping boar a player walked into. **A pin outranks a hunt.**
  - ⚠️ **An opening arms none of the gauge-knock rebuke**: `staggered` is armed by a gauge
    being TAKEN, and an opening is one being GIVEN.
  - ⚠️ **And it rides `battle.started` as a word**, because both openings were otherwise
    invisible — the only tell was gauges starting somewhere different.
- [x] **CR-18 — The first affliction waits until d200.** Poison and web do not wear off
  (`meld_proto::statuses`: an affliction holds until something CURES it), and the cures that
  answer them — a Keeper's **Poultice** (L5), a Resonant's **Sanctuary** (L35), a bought
  antidote — are not reliably in a party's hands in the on-ramp. Mire is `[biome_gate]` **0**,
  so a `bog_serpent`'s Venom Fang and a `bog_stinger`'s Sting were both `min_level 1`: you
  could be permanently poisoned by roughly the first thing you met, with nothing in the game
  you could do about it. That is the "condition with no reachable answer is a delayed loss"
  argument this repo already made when it stopped afflictions carrying between fights.
  - *Shipped:* `[encounters] affliction_min_distance = 200` and
    `abilities::AFFLICTION_MIN_LEVEL` (16 = `mlevel(200)`). Eight rows moved up to it —
    `web_bind`, `toxic_spores`, `venom_fang`, `sting`, `silt_claw`, `bog_miasma`,
    `bramble_bind`, `briar_court`. Poison **damage** is untouched: it resolves and is over,
    so it is a hit like any other, and gating the type would have emptied a swamp creature's
    whole kit. `no_affliction_lands_before_the_depth_it_is_gated_to` derives the level from
    balance rather than writing 16 down twice — the same construction
    `every_boss_can_go_wide_at_the_level_a_gatekeeper_is_first_met` uses.
  - *And the existing invariant caught the lazy version.* Raising those rows outright left
    four kinds — the stalker, the serpent, the stinger and the miredrowned — with **nothing
    authored to do** below level 16, which
    `every_creature_kind_has_a_pool_and_all_pools_are_well_formed` already forbids (every
    pool must open by level 4). So the signature rows are SPLIT instead: the bite, the sting
    and the claw stay at level 1 and keep their damage, and the venom is a row of its own at
    16 (`venom_fang`, `venom_sting`, `rot_claw`), on a longer cooldown and a lower weight so
    it reads as the notable version rather than a coin flip. The stalker gains a
    `thorn_lash`. A creature gains venom with depth instead of going quiet without it — and
    the weights were chosen to leave every boss's `signature_ability` rebuke (`CN-7`, the
    rarest row) exactly where it was.

- [x] **CR-16 — Four bugs from the battle work, and the slot ladder that CR-14 broke.**
  - **The party-slot bars had to come down.** `encounter_party_scale` had been almost
    exactly cancelling the XP split (per-hero rate 0.95x / 1.00x / 1.10x); retiring it made
    it 1/n, so a bar asking for N heroes at level L costs **N x** the fights one hero needs.
    The old ladder raised level AND count together and they multiplied: `3 @L30` was **384**
    at-level fights in ONE dive (levels are dive-scoped) and `4 @L40` was **844**, against
    22 for the first bar. And they landed past the wall — the fourth slot at level 30, the
    fight that wants four heroes at level 24. Now **2 @L14 / 3 @L18 / 4 @L20** (74 / 165 /
    260 fights). `every_hero_bar_lands_before_the_wall_it_exists_for` holds the ceiling.
  - **Characters bounced when idle.** `react_to_conditions` wrote the sprite quad's
    `Transform`, and `hd2d::place_billboards` writes `translation.y` + `scale` on every
    `HeroBillboard` — the same entity, unordered, so the scale alternated between 1.6 and
    ~1.05 frame to frame. The exact night-glow bug AGENTS.md warns about, reintroduced.
    Scaling the quad about its own grounded centre also un-grounds it, so it was a vertical
    bob twice over. The swell moved to the actor ROOT: it sits at `y = 0`, nothing else
    writes its scale, and the body grows UPWARD FROM ITS FEET.
  - **Dead heroes got level-up screens.** `hero_level_ups` mapped over the whole of
    `party_classes` and gave every hero the RUN's `old`/`new` — so a hero that fell (and
    earned nothing, since `award_hero_xp` only pays those standing) still got a card, and a
    hero behind the party read the leader's statline. It takes `(slot, from, to)` per hero
    that actually rose now, so a card for a hero that did not is unaskable.
  - **A fight opened swinging.** `[battle] open_grace_ms` (2000): nothing acts and no gauge
    moves for the first beat. Holds BOTH sides so the initiative order survives — pausing
    only the creatures would make an ambush unlosable. In the ENGINE, not the server loop,
    so `qa/` and `mcp/` see the pacing the player does; it cost seven engine tests that
    counted ticks from the bell (`Battle::skip_opening`, test-only and private).
  - **No way out of the co-op lobby.** Escape was handled only in the in-lobby branch, and
    the code-entry branch early-`return`s — so a player who opened co-op by mistake and had
    not yet typed a code was stuck. Escape now leaves from both, the LEAVE button shows in
    both, and the screen says `[ESC] back to the city`.
- [x] **UX-6 — The fight says how it opened, and finishes on its own screen.**
  - **The opening is a POP-UP.** `CR-15` shipped the ambush/surprise tell as a head-height
    `Callout` over hero slot 0 — the same bubble a poison tick draws, in the corner of the
    arena, at the one instant the eye is everywhere at once because the battle screen has
    just arrived. An ambush costs the party a whole round and a surprise hands it one, so
    it gets the middle of the frame: `BattleOpening` + `render_opening_card`, red for an
    ambush and green for a surprise, over the beat `[battle] open_grace_ms` already holds
    still for, and each arm says WHO MOVES FIRST rather than only shouting a word.
    Deliberately not a `glass::scrim`, and — measured by rendering it — deliberately
    **below the pack**: the first cut sat a third of the way down, squarely over the
    creatures and their HP bars, hiding the formation the grace beat exists for you to read.
  - **And the level-up plays where it was earned.** The tally already drew over the arena
    and gated the walk back out; the stat screens it earned did not — they were registered
    on Overworld/City/Ended and *despawned on the way INTO* a fight, so a victory read
    `tally -> the world -> LEVEL UP! over a world you are already walking around in`. The
    gate is handed from one card to the other (`LevelUpQueue::gate_return`), so a fight
    reads `tally -> LEVEL UP! -> the world`, all of it on the screen it happened on. The
    CL-1 unlock banner deliberately does NOT come along: a class unlock is ACCOUNT news
    that merely landed during a fight, and a modal "you may now field a Resonant" over a
    corpse-strewn arena is an interruption rather than a reward.
  - ⚠️ **And the command menu came back between the two cards.** It is hidden while the
    tally is up, and the tally now goes down before the stat screens play — so Attack/Flee
    reappeared under them, and the stat screen's own footer reads `[Space] next hero` while
    Space is what `menu_keyboard` takes as ATTACK. Mashing through the scroll queued an
    order per hero into a finished fight. `battle::results_showing` is one predicate asked
    by both the keyboard guard and `rebuild_command_menu`'s `show`.
  - ⚠️ **A root with no z is a root the battle HUD draws through.** Moving the stat block
    into the arena put it among the battle HUD's other UI roots, and Bevy orders separate
    roots arbitrarily — the enemy nameplates and their HP bars came out straight through
    the middle of "HP 52 -> 62". It carries an explicit `GlobalZIndex` (95) now, under the
    tally's 100, and a test holds both bounds. On the overworld it had nothing to collide
    with, which is why it had never needed one.
  - `MELD_OPENING=ambush|surprise` is the screenshot fixture, on the same argument as
    `MELD_FX`: the card is raised by a `battle.started` the static mockup never receives,
    so it was otherwise unreachable in a capture. `feel.opening_ttl` is the one dial.
- [ ] **CR-3 — Living ecology: diets, needs, and breeding.** Creatures have a
  **diet class — carnivore / omnivore / herbivore** — that drives behavior: they
  eat (hunt prey / graze nodes), sleep (tied to FS-5 day/night), and **breed**,
  spawning more of their kind in an area **up to a hard cap**. Predator/prey
  pressure keeps populations dynamic instead of static. Everything is
  server-authoritative and seeded. **Must respect the CR-4 budget** — population
  caps and per-area instancing are load-bearing, not polish.
- [ ] **CR-4 — Ecology simulation budget & instancing (the guardrail).** Before
  CR-2/CR-3 ship, define the perf envelope: creature sim stays **per-area /
  per-instance**, hard population caps, a bounded tick cost, and it must **never**
  block or contend with the authoritative maze loop (CANON §S — one task owns
  ephemeral state, no locks; memory: game-loop-perf). Simulate only near active
  players; freeze/serialize distant areas. This item is the explicit answer to
  "keep it highly instanced so we don't crash servers." Add a QA load test.
  - ⚠️ **MEASURED: creature density on the route falls to 6% of designed by d3200** (104%
    at d200, 60% at d800, 18% at d1600). Same cause as `WG-6`'s props — spread across the
    ring, capped by `creature_radial_lane_cap` — so a world with terrain fixed by `WG-6`
    would still have almost nothing living in it. Route-relative placement is half the
    answer.
  - **Owner's direction for the other half: spawn, then CATCH UP.** *"we should only really
    spawn those and then when a player gets close do a catch-up to the clock to see where
    they are and what they're doing."* That is what makes dense creatures affordable — stop
    stepping the whole world, and fast-forward only what a player comes near.
    ⚠️ One wrinkle before it is designed: `step_creatures` is **stateful** (positions
    accumulate tick by tick), so catch-up is not free arithmetic. Either make wander a
    closed-form function of tick (evaluate position at any T directly) or REPLAY a bounded
    number of ticks for creatures entering the interest radius — replay is simpler and
    naturally bounded. The subtlety is that clashes (`CR-2`), regrowth and mending currently
    tick globally, so unsimulated creatures stop fighting each other off-screen. That may be
    an improvement: measured, most visible turf war was mixed packs killing themselves
    (`CR-11`).
- [ ] **CR-5 — Bestiary / codex & collectables.** A persistent, account-level
  record of creatures encountered/killed and **collectables** dropped by rarer/
  deeper creatures (CR-1) — discovery as its own progression and completionist hook,
  and a natural home for the "higher-rarity collectables" the loot scaling produces.
  New persistent model + HTTP; surfaces in Last City.

---

## Epic SL — The Shifting Lands (a world that persists, and churns)

The two halves of CANON §W that make everything downstream possible. A **world is a
place** (§W1): it outlives the divers in it, so the ground you cleared is the ground
you come back to. That is what `BD`'s towns and anchors are built *on* — and it is
also what would turn the map into a strip mine, which is why the **Shift** (D20/§W2)
ships in the same breath: regions periodically swap biome, deal Force damage to
whatever stands in them, and wipe their creatures and collectables. What grows back
belongs to the new land.

> The scheduler is a **pure function of `(world_seed, shift_generation)`** driven by
> the server tick counter, never wall-clock (§W2, structural). That is not a style
> point: it is what makes §W5 persistence cheap — the baseline comes from the seed,
> the schedule comes from the seed, and only what *players* did has to be written
> down.

- [x] **SL-1 — A world outlives its divers.** The `WorldActor` is no longer torn down
  when the last run ends (`remove_from_instance`); it keeps ticking, keeps its seed,
  its streamed sections, its felled creatures and its Shift schedule. A **tutorial**
  world is the one exception and still dies with its diver — the guided first dive is
  onboarding, not a world, and persisting it would hand the next player a corridor
  someone had already walked. Gated on `[world_persist] enabled`.
  - **Regrowth ships with it, not after it** (`Arena::regrow`), because a world nobody
    ever refreshes is strictly worse than an ephemeral one. `prune_defeated` now banks a
    slain creature's *ground* (`Arena::fallen` — a few fields, not a corpse the AI and
    the snapshot walk every tick) and a fresh one of the same species stands back up
    there after `creature_regrow_ticks`; spent nodes re-stock, opened chests re-seal far
    more slowly (treasure is the one thing farming must not print). A **bounty mark**
    never regrows: a contract is one creature, and a second one would make it farmable.
  - **It outlives the process too (§W5).** A `worlds` row holds four integers and a small
    JSON delta — **never the map**, because the baseline is a pure function of the seed.
    Restoring is the *normal* build reading its seed off disk (`restore_world`):
    regenerate, stream the frontier back out, **replay the Shift log**, then re-apply the
    dug-out nodes, opened chests, felled ground and raised stations. The save goes down
    `db_writes` like everything else — the 100 ms tick never waits on Postgres — on a
    cadence measured in *world* ticks, so a world nobody is standing in (exactly the case
    persistence exists for) is written at the same rate as a busy one.
    `a_hibernated_world_comes_back_the_same_place` checks the biomes, the re-scattered
    props' positions, the spent nodes and the felled ground all round-trip, and
    `a_saved_world_stores_the_delta_and_not_the_map` holds the write small.
    - The **Shift log stores each Shift's span, not just its generation**, and that is the
      one thing about the Shift that is not re-derivable from the seed: `shift_region`
      picks the least-recently-disturbed section half the time, so which sections a Shift
      reached depends on how far the world had streamed when it landed. At restore every
      section exists at once, so re-deriving would pick differently.
    - `world_key` is a column rather than an assumed singleton, so `SC-3`'s multi-world
      work adds rows rather than a schema.
- [x] **SL-2 — The Shift.** [`meld_world::shift`](../server/crates/meld-world/src/shift.rs)
  is a pure scheduler: `roll(seed, generation)` draws the cadence (jittered), the
  location, the size, the incoming biome and the Force damage, and `land_tick` folds
  the cadences so a generation's tick is derivable from nothing but the seed.
  `Arena::apply_shift` lands it and `WorldActor::advance_shift` drives it off
  `tick_count`.
  - **A region is a whole SECTION span**, 1-3 contiguous (`[shift] min/max_sections`) —
    the game's translation of CANON's 1d6 Tiny…Cataclysmic table. A section is a radius
    ring in the WG-4 fan and the client already keys its ground shader and biome HUD off
    per-section rings, so re-sending `world.terrain_section` *is* the retile: the Shift
    needed no new rendering path at all.
  - **The props are re-scattered and the mountains re-cut, not reskinned.** The incoming
    biome strews its own count at its own density in its own places, so a wood becoming
    desert genuinely thins out instead of turning into differently-coloured trees in the
    same spots. Placement rejects the clear-path tube exactly as generation does, so the
    way out stays feasible **by construction** (`the_way_out_survives_every_shift` walks 25
    generations and checks every surviving prop against the tube).
  - **Elevation is the heightmap plus PEAKS, so peaks are what re-cutting the ground
    means.** Discrete terraces are retired (`[worldgen] terraces_per_area = 0`), and a peak
    is biome-weighted through the same `biome_terrace_mult` generation uses — so the Shift
    inherits the contrast for free: Ashfall raises ranges where Desert flattens them. A
    peak is a **smooth walkable dome**, which is exactly why it is safe to re-roll mid-run
    where re-rolling the height *field* would not be: a per-region height offset would tear
    at the ring's edge into a wall nobody can cross, and the clear path crosses that edge.
    `a_re_cut_mountain_is_still_walkable` holds the aspect ratio after 30 Shifts.
    - Fixed on the way: the client **appended** a streamed section's peaks, so a re-sent
      section (which is how a Shift retiles) would have grown a second mountain beside each
      of the first. Peaks are keyed per section now, and re-sending is idempotent.
  - **The new land can land on you, and the answer is to move the player.**
    `rescue_stranded` walks anyone a fresh prop was strewn on top of — or anyone the ground
    rose under — back to the region's entry, the clear-path waypoint at its inner edge:
    open ground, level 0, on the route they were already following. The server follows with
    a `movement.position_correction` so the client snaps rather than sliding across the map
    for a second. **The trail is safe from this**, which is the emergent rule worth
    knowing: the tube holds no prop and no raised ground by construction, so staying on the
    route means a Shift costs you only HP.
  - **The tell is a real window** (`[shift] warning_ticks`, 10 s): `world.shift_warning`
    goes to everyone in the world, naming the ring and what it is about to become, and a
    test holds the window long enough to actually walk out of the widest region it can
    roll. A Shift you cannot escape is a dice roll.
  - **Force damage is a fraction of each hero's own max HP**, scaled by the region's
    size — the every-magnitude-that-lands-on-a-hero-is-a-fraction rule. A party wiped by
    one dies through `world_death` (the trap path, renamed: it is now also how you die to
    the weather).
  - **The `[biome_gate]` holds sideways too.** A Shift may not drop the tundra's armoured
    bruisers onto the d80 on-ramp; the gate that holds harsh themes outward on the way
    *out* is checked on the way *sideways*, and a test walks 60 generations to prove it.
    Nor may one land inside `safe_radius` of the hub.
  - **Half the picks are least-recently-disturbed**, so the churn cannot pool in one ring
    while the rest of the world becomes a museum — and half are uniform, so it is not
    simply "it always lands where you aren't".
  - Bounty marks, chests and player-raised stations survive a Shift. Contesting one is
    what **BD-3**'s anchors are *for*; that is its fight, not this one's.
- [x] **SL-4 — World pacing: the Shift, the sun and the rain all slowed down.** Three
  numbers that were all too fast to read as weather.
  - **A Shift every ~20 minutes** (`[shift] cadence_ticks`), up from ~5. Long enough that
    one is an event you remember rather than something you stop reading; short enough that
    a region you stripped is refreshed within a session.
  - **A day is 10 minutes**, up from 3.5 — the sun used to strobe, and you could watch dawn
    and dusk inside one fight.
  - **It rains ~3% of the time instead of ~8%**, and a storm arrives every ~11 minutes
    instead of every ~4. The dry spell is the only number that moved, because it is the one
    that governs the rate; the storm itself was never the problem.
  - These are a *look*, so they follow `BattleFeel`'s precedent rather than going into
    `balance.toml`: a `WorldFeel` resource with the shipped values as defaults and a runtime
    override (`MELD_WORLD_FEEL="day_len=900,fair_secs=800"` / `?worldfeel=`). They had
    drifted into a bare `const` plus four magic literals inside `advance_sky`, which is
    exactly what made dialing them in a recompile per guess. The Shift's cadence stays in
    `balance.toml`, because when the world rearranges is a *rule*.

- [x] **SL-3 — The Shift you can see.** The doomed region **burns on the ground itself**,
  brightest at its two edges, so the boundary is a line you can see and run across rather
  than a number in a message. It rides the ground shader's existing `BiomeParams` uniform
  (`shift = (inner, outer, intensity, 0)`) because a Shift region *is* a radius ring and
  the ground is already painted in rings — no second coordinate system to keep in sync,
  and a world with nothing pending pays one compare per fragment.
  - **Urgency rides time-left, not window length**, so a 10 s tell and a 30 s one are both
    frantic in their last second: the throb quickens as the deadline closes, then the swap
    flashes and decays. One `ShiftTell` resource drives the ground, the HUD countdown and
    the flash, so the three cannot disagree about which ring is in danger.
  - The countdown sits on the line that already answers *where am I*, because what a tell
    raises is *am I in it* — the burning ring answers *where is it*. It shouts when the
    server says you are inside and mentions it otherwise; `caught` is the server's fact,
    never the client's guess.
  - `the_ground_uniform_matches_the_shader_that_reads_it` holds the Rust and WGSL
    declarations of that buffer against each other. They are two hand-written copies of
    one layout and nothing checked them at build time; a mismatch surfaces as a wgpu
    validation failure at material load — a black world, found by screenshot.

---

## Epic BD — Building, towns & the anchor-defense loop

Players **harvest** wood + stone, **build** structures, cluster them into **towns**,
and plant **anchors** that pin ground against the Shift **while defended** — the
"sim / world-builder / desperate roguelite" pillar (CANON §W). Graduates the canon
foundation that already exists: the one `Structure` primitive + its `function` tag
(**D21 / §W3**), the `Structure` model, and the world model that persists it (§W5).
**Discipline (§W3):** one primitive, many functions — *do not build towns, anchors,
portals, camps as separate systems.* **Shares the `CR-4` sim budget** (a siege is the
same always-running-when-unwatched spatial workload as the ecology).

> **Design doc:** [`proposals/building-and-sieges.md`](proposals/building-and-sieges.md)
> — harvest→structures→towns→anchors→siege end-to-end, plus a **builder mode** (the
> construction UX — BD-9), **building up** (buildable verticality extending D24 — BD-10),
> and **hireable NPC garrisons** that defend while owners are offline (BD-11, the
> mechanical layer under AX-3's smart agents). Phased plan (BD-0 first) + CANON deltas.
> **The `SC-3` gate (doc §L):** this is the most persistence-dependent epic — a town
> that dies at instance-close is pointless. Harvest (BD-1) + a within-run camp ship on
> the precursor; **anchors + real towns need `SC-3` world persistence** (structures are
> *the* content of the §W5 event log). Build the sim against the WorldActor now; wire
> persistence when SC-3 lands (no sim rework).

- [ ] **BD-0 — Siege/build sim inside the `CR-4` budget (guardrail).** Prove structures
  are entities the ecology LOD/interest-index/freeze model covers and the siege step
  fits the existing per-tick ceiling with **no new budget**. Build with `CR-4`/`E0` as
  one budget effort.
- [x] **BD-1 — Harvest wood & stone.** ✅ Two new material classes (`Wood`, `Stone`) with
  `MaterialClass::is_structural`, seven new gatherable nodes, and the structural-material
  table living on `StructureDef::material` — so a **palisade is timber and an anchor is
  masonry**, and holding ground takes both.
  - **Wood does not exist in every biome, and that is the content.** There is no timber in
    the desert, the ashfall or the tundra, because those bands grow `cactus`, `cinder_rock`
    and `ice_spire` rather than trees — so a builder out there hauls wood in or builds in
    stone. It is the first thing in the game that makes one biome's *ground* worth more to
    you than another's, and `resources_for_biome` and `obstacles_for_biome` now tell the
    same story.
  - **One material per structure**, because a `Structure` records the kind it was built
    from so packing it down returns the same stock (D21). A two-material recipe would make
    a refund a judgement about proportions instead of a fact; the decision lives one level
    up, in needing both to raise a town.
  - **Repair is paid in the structure's own stock**, so an anchor deep in the ash is a
    logistics problem rather than a chore. Both the build and repair handlers read
    `def.material` — "everything is built from ore" had been hardcoded in two functions
    while `balance.toml`'s own comment called it a placeholder.
  - ⚠️ *Gathered from deadfall nodes, not from felling the standing trees you can see.*
    Standing timber belongs to the ecology's `Flora` (CR, unbuilt); building a parallel
    harvestable-obstacle system beside it is how you get two answers to "what is a tree".
    When CR lands, wood should move onto the trees. `clay` is also deferred — a third
    material with no consumer is paper.
- [x] **BD-2 — The `Structure` primitive: place → build → HP → repair → demolish.**
  One entity, one `function` tag, one lifecycle — the discipline D21 mandates rather than
  a convenience. [`meld_proto::structures`](../shared/meld-proto/src/structures.rs) is the
  registry both sides read; `[building]` holds the magnitudes; the handler branches on the
  function key for its *numbers* and nothing else. Ships `anchor` and `wall`: two functions
  so "one primitive, many functions" is tested rather than asserted, and `wall`'s `blocks`
  flag joins terrain in `Arena::blocking_field` — one list, one place.
  - **You cannot wall a player in**, and it is answered twice. A blocking structure is
    **refused** within `[building] no_build_near_player` of another player — the spacing
    rule is a promise about geometry and says nothing about penning somebody in one block
    at a time while they stand still. An `anchor` is exempt: it does not block, so it
    cannot cage anyone, and gating it would only stop a party holding ground together.
    Underneath that, spacing keeps a ring escapable (`min_spacing > 2 x
    (structure_footprint + player_radius)`, true by 0.6 world units and by accident until
    a test made it a rule — one rings a player with the tightest legal cage and walks them
    out, another closes the gap to prove the first can fail).
  - **And if something puts a player inside geometry anyway, the world walks them out.**
    `Arena::rescue_trapped` is the Shift's own rescue with no event behind it, swept every
    `stuck_check_ticks`: whatever the cause — a spawn, a correction, a buildable nobody has
    written yet — being stuck is not something a player should have to close the game over.
    Both rescues share one `trapped_at` predicate, which reads `blocking_field`, because
    two copies of "what blocks" drift and the drift is invisible until somebody is standing
    in it. Active avatars only: nobody gets yanked out of a fight by a safety net.
  - **Placement is validated before the stock is spent** — a refusal that also charged you
    is the worst kind — and every refusal is a sentence you can act on rather than a bare
    no. **Nothing may be built on the clear path**: the route out is feasible by
    construction everywhere else, and a player-built wall across it would be the one thing
    in the world that could seal the exit, on purpose.
  - **It goes up weak and ramps**, so planting one in front of an oncoming Shift is a
    gamble on whether it finishes. The ramp never heals damage taken mid-build, or a
    besieged wall would repair itself for free while the siege was still landing.
  - **Anyone may repair; only the owner may demolish.** Hauling ore out to a teammate's
    anchor is the co-op verb this epic exists for; taking something down is a decision
    about someone else's work. Demolish refunds a share, never all — a full refund makes
    moving free.
  - Rides the snapshot as one `structure:<function>:<hp>:<building>` tag, so a new function
    needs no new render path and cannot be forgotten by one. Persisted in the §W5 delta.
  - **Not yet:** upgrade tiers (wood → stone → metal), and `stash`/`portal`/`workshop`.
    MS-1's field benches are still their own lifecycle — folding them in is `BD-6`, which
    owns field crafting. A paper row nothing honours would be worse than the honest gap.
- [x] **BD-3 — Anchors & the Shift-pin loop.** An anchor holds every section its
  `pin_radius` reaches, and the Shift due there **does not land**. The headline loop, and
  the thing that makes a structure mean something.
  - **An anchor does not change the SCHEDULE, it changes the OUTCOME.** The natural cadence
    stays a pure function of the seed (§W2/§W5) and the suppression is the *event* — which
    is also why a held Shift never reaches the replay log: nothing about the world changed
    except anchor HP, and that already rides the delta.
  - **Holding costs, and that is the whole design.** Every Shift an anchor turns aside
    takes `[building] shift_hold_damage_fraction` of its own max HP out of it. So an anchor
    is not permanence you buy once — it is permanence you keep paying for, in ore hauled
    back out to it. An unmaintained one falls on its own and hands the ground back. Without
    this, BD-3 would be "plant one, never think about this region again", the exact opposite
    of the loop it is named for; a test walks an anchor to its death to prove it both
    survives more than one Shift and does not survive forever.
  - `world.shift_held` names the cost to everyone in the world, so the payoff of the whole
    building epic is a thing you watch happen rather than a thing you infer.
  - **Not yet:** creatures do not siege structures — that is `BD-4`, and until it lands the
    Shift is the only thing that attacks an anchor. Enough for the loop to be a loop, but it
    means an anchor's only enemy is the weather.
- [ ] **BD-4 — Walls, gates, towers & the siege.** Creatures path to and attack
  structures (extends `CR-2`); walls/gates soak; towers auto-defend; repair races
  attrition; always-running-when-unwatched freeze + catch-up (shared `CR-4`).
- [ ] **BD-5 — Forward towns: the forward base, and the save point that can be destroyed.**
  A town = a cluster of the `BD-2` primitive, **guild-owned** with permissions (**SOC**).
  **LEVEL AT DISTANCE IS RETIRED.** A town does not grant a starting level and there is no
  departure ladder: *the longer you are out there, the stronger you tend to be* — level comes
  from XP earned on the expedition, which is what `AD-7`'s punch-up bonus prices. What a town
  sells is the ability to **not go home**:
  - **Inn — rest.** Restores HP/MP in full, clears every status effect (afflictions do not
    expire on their own, so this is the one reliable cure on the road), and confers a
    **`rested` bonus: extra XP for an hour.** Deliberately NOT a level save — a saved level
    is durable per-player state that a destructible building would then be able to erase,
    which is too much for a player to hold in their head and too much for the world to be
    responsible for. An inn is a classic inn.
  - **Party swap.** Change composition without walking home — the only place outside the
    Center Hub that the party builder opens.
  - **Vendor.** Resupply potions and Town Portals forward, so a long expedition is a supply
    problem rather than a round trip.
  - **NPC garrison, bought with chits.** You are not defending property, you are defending
    your sleeping self. Pairs with `BD-4` sieges and `BD-3` anchors (the Shift is the other
    thing that can take a town).
  - **`portal`** = plantable extraction (evolves D15).
  - **Why the arithmetic needs the inn.** Level costs are stated in FIGHTS
    (`fights_per_level` climbs 2 → 21 by level 100, then plateaus to 31 at the cap — see
    `AD-9`), and deep fights are 4.4-creature packs at ~18 hero-hits each — so pricing every
    level at its own depth, a *continuous* expedition reaches only **~d1150 / level ~43 in
    four hours**, and the 255 cap is ~127 hours. Without an inn, everything above level ~43
    is unreachable by construction — most of the ability ladder and all of `EW`. With one,
    that 127 hours is an MMO-scale ladder spread over many sessions, and **depth becomes
    accumulated risk**: the deeper you are, the more session boundaries your town has to
    survive. `AD-9` bent the deep half of the curve rather than flattening the whole thing;
    the shape below 100 is not the problem, the session boundary is.
  - **DECIDED:**
    - **Anyone may use a town** — inn, vendor, party swap, no permissions on the door. This
      is safe *because the portal is the gate, not the door*: a town grants no levels, so
      walking to a deep one still means surviving the terrain to get there, and arriving
      hands you nothing you did not earn. The "one player's deep town is everyone's
      shortcut" risk dies with level-at-distance.
    - **A town persists beyond wipes**, and the relationship is ONE-DIRECTIONAL: a town
      falling wipes everyone resting in it, but a player being wiped leaves the town
      standing. Durable infrastructure, fragile expedition.
    - **Portals into a town are guild- or party-owned and cost chits.** The town is public
      once you have walked there; *fast* entry is owned and paid for. This is the only
      shortcut in the design, and it is priced.
  - **THE CATCH-UP MECHANISM IS `fights_per_level`, NOT A NEW SYSTEM.** A wipe leaves a
    player at level 1 while the ground outside the town still demands 244, and the fix is
    not saved state, a rejoin floor, or a catch-up buff — it is that **the marginal cost of
    a level is wrong.** The ramp used to climb 2 → 51 with one slope, so catching up cost
    what the original climb cost, because it *is* the original climb. Measured (carried by a
    4-hero party, punch-up bonus at its cap):

    | `fights_per_level_ramp` | one level @L244 | catch-up at d3200 | hrs to d3200 | hrs to cap |
    |---|---|---|---|---|
    | 5, no knee (the old shape) | 28.5 enc | 2179 | 160 | 170 |
    | **5 to L100, then 15 (shipped, `AD-9`)** | **17.1** | **1659** | **122** | **127** |
    | 25 | 6.3 | 512 | 39 | 41 |
    | **flat (no ramp)** | **1.1** | **126** | **11.5** | **11.9** |

    `AD-9` took the second row: a quarter off the whole climb and 40% off the marginal cost
    of a deep level, without touching a single level below 100. It is a **dent in** this
    problem, not an answer to it — 1659 encounters is still not a catch-up mechanism, so the
    row below it stays on the table.
    Flattening closes three problems with one tunable: power-levelling a wiped teammate
    becomes viable at **every** depth (~1 encounter per level rather than 28), a continuous
    expedition can actually reach the deep world, and the catch-up gap closes with **no
    stored state and nothing destructible to remember**. It also makes the social mechanism
    the obvious one — *your guild walks you back up* — rather than a rule.
  - **It is surgical, which is the argument for it.** Cumulative at-level fights: level 5 is
    unchanged (8), level 10 goes 22 → 18, and every meaningful delta lands past level ~20 —
    exactly the region nothing can currently reach. This is not a rebalance of the played
    game; it makes the unplayed part playable. The stated design goal ("most players reach
    doubles before the run that kills them") survives intact.
  - **Consequence to accept on purpose:** levels become cheap, so **level stops being the
    long-term progression and gear becomes it** — which is already the stated intent past
    d2300 ("levels matter less, gear matters more") and what `AD-7`'s punch-up bonus prices.
  - ⚠️ **Measure before shipping.** One tunable, fully reversible, but it is the master
    progression curve: play it through `mcp/` first. This repo shipped the end fight
    impossible three times off arithmetic, and the last time the arithmetic was correct.
  - **What this retires.** `base_run_level(distance)` and `meld_proto::hubs::start_level` keep
    no gameplay role — a town grants services, not levels. Both survive only as the
    `MELD_START_LEVEL` dev/QA instrument, which must keep working: it is how deep content is
    measured at all, and this repo has already shipped one balance pass taken through a
    broken instrument.
- [ ] **BD-6 — Field crafting & storage.** `stash` (siege-able field storage),
  `workshop` (`MS-1` Forge/Alembic in the field), `hearth` (respawn/rally aura).
- [ ] **BD-7 — Persistence wiring.** Structures / anchor-altered Shifts / harvest state
  into the §W5 event log; hibernate/reload; **season GC**. No sim rework.
  - 🟡 **Nearly all of it landed on `SL-1`, not on `SC-3`** — worth knowing before anyone
    plans around the old dependency. `worlds` in Postgres stores seed + `tick_count` +
    `shift_generation` + section count + one JSON `delta`, and the delta already carries
    **structures** (`StructureDto`: function, owner, position, elevation, hp/max_hp,
    placed_tick), the **landed-Shift log** as `(generation, first_section, last_section)`
    spans, node stock, opened chests, fallen ground and field stations. `restore_world`
    regenerates the baseline from the seed, streams the frontier back out, replays the
    Shifts and re-applies the delta; a world hibernates when empty and reloads on its
    first joiner.
  - **Remains:** **season GC** (nothing ever prunes a `worlds` row), and more than one
    world key — persistence is wired for the single `WORLD_KEY`, and multi-world is still
    `SC-3`'s.
- [ ] **BD-8 — Sieges at scale & world bosses.** Mega-siege bounded by the realm cap;
  world-boss town sieges; **AX-3** agent garrisons hold towns while owners are offline.
  Endgame.
- [ ] **BD-9 — Builder mode (the construction UX).** The client build sub-mode over the
  overworld: a **palette** (greyed by affordability), a **ghost** that snaps to grid /
  adjacency / level, **rotate** + **level-select**, confirm → `run.build` intent,
  **server validation with reasons**, and an edit/upgrade/repair/demolish sub-mode
  (permission-gated for guild builds). **Companion to BD-2** — you can't build without
  it; build them together. Client UX + intents; ships on the precursor.
- [ ] **BD-10 — Building up (buildable verticality).** `floor`/`platform`, `pillar`/
  `stilt` support + buildable `stair`/`ladder`/`ramp` connectors; a **support rule** (no
  floating floors) + `max_build_level`; collapse-on-support-loss; verticality as a
  **defensive advantage** (creatures can't free-climb, must breach the base). **Extends
  CANON D24** — same integer-level axis, no-free-climbing preserved. Follows BD-2/BD-4.
- [ ] **BD-11 — NPC garrison hire (defend while offline).** `barracks` + a hire vendor
  (**EC-2**/**CL-1**); `GarrisonUnit` tiers that **patrol + fight the siege on the shared
  `CR-4` budget** (`garrison_cap`) **while owners are offline**; **upkeep** (new economy
  sink) + permanent loss on death; guild towns pay from the guild vault (**SOC**).
  **AX-3** is the smart-agent controller for the same unit. Follows BD-4.

---

## Epic EW — End-world bosses & the true end (Ometus)

The keystone the whole loop points at (CANON §W's "seasonal push to a far end-world
boss"). **Three known end-world bosses — Termina** (machine-devil), **Nestiph**
(rebirth-goddess), **Slake** (desire-demon) — and defeating all three unlocks the
**true end boss, Ometus**, the forgotten evil behind every Shift. Two **hidden** bosses
give the non-combat personas their own apex: **All-Father** (mountain-slime origin — the
Gatherer/ecology endgame) and **Terim** (god of crafting & building — the Builder/Crafter
endgame). Apex of `FS-4`'s "unique boss mechanics"; the season's climax; the demand
spike that makes the whole economy cohere.

> **Design docs:** [`proposals/endgame-bosses.md`](proposals/endgame-bosses.md) (the
> roster, mechanics, unlock ladder, scale, seasons, and the lore reconciliation) and
> [`proposals/core-loop-and-personas.md`](proposals/core-loop-and-personas.md) (why
> every persona's output feeds this, and how the hidden bosses close the loop).
> **Lore note:** the bestiary already seeds **Nestiph** (the Chitin-Kilns "Nestiphian
> Cradle") and **Ometus** — a call is needed on Slake inheriting Ometus's desire domain
> so Ometus can be elevated to the meta-antagonist (see the doc's reconciliation).

- [ ] **EW-0 — Boss framework (extends `FS-4`).** 🟡 *A first cut of the END FIGHT ships:*
  past `[encounters] end_fight_min_distance` (d3200) one encounter becomes **three named
  bosses standing together** — peers, not a boss with a retinue — guaranteed rather than
  rolled and placed **once per instance**, because it is the thing the walk out is pointed
  at. d3200 is where it sits because `base_run_level` reaches the 255 cap at d3256: the last
  distance that is a fair fight by construction. Reports as Gatekeeper-class, so it is not
  fleeable like trash.
  - **Felling it ends the dive.** Three **insured** pieces go into the run's loot and the
    player is enqueued for an already-due extraction — the same route `west_return` uses, so
    the tested banking path carries everything home rather than a second one being written.
    Heroes come back at level 1 because levels were only ever dive-scoped; nothing resets
    them.
  - **A wood star and a clear time** land on the Vanguard posting (`record_world_end`).
    Wood is the first rung on purpose: three of the world's bosses is the current top of the
    game, and the material leaves room above it for whatever the real end is worth. A deeper
    posting later in the season keeps a star already earned — the star is for the fight, not
    the tile.
  - **The omen is deliberately unexplained:** *"Three of them fell together. The land is not
    stabilized."* What that means is `EW-4`'s to answer, and the roster it will answer with
    (Termina / Nestiph / Slake → Ometus) is already designed in
    [`proposals/endgame-bosses.md`](proposals/endgame-bosses.md).
  - *Retuned after checking it against the real curves, which found four things.* It was
    sized as `x4 of a local creature`, and at d3200 a local creature already runs ~10k HP
    and two-shots a hero — so the fight was **442 rounds and a 0.3-round wipe**, i.e.
    impossible. It is **authored** now (`set_piece`, absolute HP/atk) because a set piece is
    not a promoted spawn — and it is tuned as a **GEAR CHECK**, because the apex should
    expect really good loot. At 3900 HP / 420 atk each, a level-100 party in tier-32 insured
    gear gets a ~25-round fight surviving ~5 hits; the same party wearing nothing dies in 1.5
    hits and would need 43 rounds. **Gear buys 3.5x survivability**, and
    `the_end_fight_is_a_gear_check` pins that MULTIPLE rather than the raw numbers, so a
    retune has to preserve the shape. *(The `3900 HP / 420 atk` above is stale — balance.toml
    is the source of truth and now reads 1000/210. Read the tunable, not this line.)*
    ✅ **The gear check is REAL, and this section was right while AGENTS.md and balance.toml
    were wrong.** Both of those claimed ability damage bypasses armour, citing "ungeared 26
    hero-turns to a geared 25" — a number taken through `MELD_GEAR_TIER` while it was inert,
    so both sides were undressed. Re-measured with the flag working (`mcp/`, seed 424242,
    level 25, the same fight at d308): **ungeared lost 376 HP over 85 turns and was losing
    with a hero down; tier-32 won in 47 turns having lost 172**, and the same all-enemy
    ability landed `-25/-26/-7/-13` ungeared against `-0/-0/-7/-0` geared. Gear gates ability
    damage and at that tier can null it. Both stale claims are corrected in place.
    ✅ **And re-measured AT LEVEL 100** — the level this fight is authored for, which nothing
    could reach until `AX-6` (seed 424242, d1269, the same seeded `bog_stinger` pack: a 4,550
    HP minion beside a 17,213 HP leader). **Ungeared: 62 turns, 641 HP lost, the psyker down.
    Tier-32: 40 turns, 173 HP lost, nobody lost.** That is **3.7x less damage taken**, so this
    section's "gear buys 3.5x survivability" was correct to within measurement noise and had
    simply never been checkable. The claim that displaced it — "ungeared 26 hero-turns to a
    geared 25" — was an artefact of an inert flag twice over.
    ✅ **AND THE END FIGHT ITSELF HAS NOW BEEN FOUGHT** — the first time, by anyone, at any
    level. It took `AX-7`'s two fixes to reach it (the deep start landed off the world's own
    route; `MELD_END_FIGHT_AT` and `MELD_START_LEVEL` did not compose, so the fight was placed
    at d3200 whatever the flag asked). Level-100 party, seed 424242, the three bosses placed
    at d1300, `kit` policy:

    | | ungeared | tier-32 |
    |---|---|---|
    | hero-turns | 23 | 20 |
    | HP lost | **2,141 (the whole party)** | **624 of 2,141** |
    | outcome | **DEFEAT** | **victory, 71% HP left** |

    So the gear check is real and it is the *decisive* thing about this encounter: the same
    party, same seed, same three bosses, loses everything undressed and wins comfortably in
    tier-32. That is **at least 3.4x** less damage taken (a floor, not a figure — the ungeared
    party died, so the incoming total exceeds the 2,141 it had to give), which lands on this
    section's long-standing "~3.5x survivability" from a third independent direction.
    ⚠️ **This is the authored STATS at a shallower level, not the whole authored fight.**
    `set_piece` overrides hp/atk/xp absolutely, so those three numbers are exactly what d3200
    would field — but `def`, `ward` and speed still ride the placement distance, and the boss's
    deep-gated abilities come online by monster level. At d1300 the bosses are level 105 with a
    defence multiplier of `(1 + 1300/500)^0.7 = 2.45` against d3200's `4.15`, so the real
    encounter carries **~1.7x the defence** and a wider ability pool. Read the table above as a
    *lower bound* on the authored fight's difficulty.
    ⚠️ **`damage_floor_fraction` (0.25) bounds the attack number.** Defence can never cut a
    blow below a quarter of the attacker's power, so past `hero_def / 0.75` (~1205 with full
    tier-32 armour) **more armour buys nothing and the fight stops caring what you wear**.
    The first pass at "make it really hard" put boss attack near 1000, which floored straight
    through the gear: geared and bare both died in ~2 hits and the gate silently vanished.
    On this damage model **"harder" means more HP, not more attack** — attack past the floor
    threshold is where difficulty stops being a conversation with the player's build.
    **`"world_end"` was missing from `creature_target_profile`**, so the biggest fight in the
    game got no champion promotion and rolled its profile like trash; it is `Role` now, and
    `cap_role_hunters` leaves exactly one of the three hunting the healer — three doing it
    independently ends the fight in a round.
    **The victory handler returned early**, so felling it skipped XP, class records, hunt
    credit and ordinary drops — it paid less than a boar. It ends the run LAST now, after
    every reward has landed. Ending the run is the point: this is a roguelite, so the apex
    banks and sends you home.
    **Three insured pieces were the wrong reward alone**: `rolled_gear` cannot produce a
    unique or a set piece by design, so the apex was a worse *source* than a Gatekeeper at
    d300. `end_fight_loot_mult` (14.0, above a Gatekeeper's 9.0) makes it the best in the
    game; the guaranteed pieces are the floor, not the prize.
  - *Hardened against the build that deleted it.* **Four Psykers cleared it in 6 rounds
    against the intended 25, taking no hits at all** — because Foci ignore defence outright
    and ride Mnd, which comes from levelling rather than loot, so neither the armour nor the
    gear gate was in their path; and one Gravity Vortex plus an Anchor left each boss acting
    **0.3 times in the whole fight**, so the encounter's entire danger never happened. Two
    authored defences, neither of which touches the class:
    - **Three different wards.** Each of the three shrugs off one damage family — mind /
      physical / elemental (`end_fight_ward_mult`), merged ON TOP of its own kind's profile
      so it keeps its identity. Rotated, never rolled, so the encounter always covers all
      three and no seed hands out a free run. `no_single_damage_family_clears_the_end_fight`
      holds it. This roughly halves a Psyker stack's rate against the boss that wards it,
      and makes a MIXED party the answer.
    - **A slow floor** (`end_fight_slow_floor`, above both `status_slow_mult` and
      `psyker_anchor_slow_mult`, or the clamp would do nothing). A set piece is not a big
      creature: control can delay it, not remove it from the fight.
  - ⚠️ **What is NOT closed: action economy.** A Psyker's Dex growth puts it at speed ~247
    by level 100 against a creature's fixed ~100, so four of them take roughly **ten actions
    per boss action**. The wards and the floor cut the stack from ~6 rounds to ~11 against
    an intended 25, and the bosses now get real turns — but an all-caster party is still
    about twice as fast as the martial party the fight is tuned for, and takes little damage.
    Fully closing that means the Dex→speed curve or the class itself, which is every fight in
    the game rather than this encounter, and is not a call to make inside a set piece.
  - 🟡 *A bot harness exists but does not yet measure it* (`qa/tests/end_fight.rs`,
    `#[ignore]`d with the reason). It drives a real party, finds encounters, commands every
    hero and reports turns / HP lost / outcome — and it immediately found two things nobody
    knew:
    - **A level-1 four-hero party loses its first non-tutorial fight.** Acting on 24 of 24
      turns, it deals ~240 into one level-2 216 HP creature at d14 and still loses to
      dodges. The tutorial's on-ramp is doing far more work than anyone had measured, and a
      player who skips it is not on a gentle curve — they are on a coin flip.
    - **A bot cannot drive a Psyker.** `action: "attack"` resolves through `resolve_psyker`
      with no op, which is `hold`, so a Psyker party does nothing at all (13 turns, no
      damage). Measuring the caster stack that broke this encounter needs the bot to cast
      Foci. *Now solved* — the wire form is `cast:<kind>` / `reinforce:<kind>`, and the MCP
      harness (`mcp/`) speaks it.
  - ✅ **TUNED BY PLAYING IT, and the model turned out to be right all along.** Every pass
    above was arithmetic; `mcp/` walked a level-100 party in tier-32 gear into all three
    bosses and fought them. First measurement: **14 hero-turns, wiped, 11.5%** of their
    health removed. Then the reason, which was sitting inside the test the whole time —
    `the_end_fight_is_a_gear_check` asserted "clears in 15–35 rounds" and "a geared hero
    survives 3–8 hits" **side by side and never divided them**. 3.5 / 25 = 14%, which is
    what the fight measured. The model was correct; the arithmetic stopped one line early.
    - Retuned `end_fight_boss_hp` 3900 → **1000** and `end_fight_boss_atk` 420 → **210**.
      Incoming scales with the attack number and party output does not, so **attack buys
      fight LENGTH and HP buys the win condition** — HP alone cannot fix it, because
      survival is pinned at ~14 hero-turns whatever the bosses' health is. Measured at the
      new values: **25 hero-turns, one boss dead, a second at 77/4400, 75% removed** — the
      reference party loses, and one that focus-fires instead of spreading across three
      bosses wins.
    - **Potions are part of the reference party, and they decide it.** The starting kit
      (`starting_salves` 3 + `starting_elixirs` 1, dealt into pouches round-robin) is ~1130 HP
      of healing on a 2648 HP party — 42% of its effective health. Four runs of the same
      geared party at the new values, differing only in potion use: never drinks → defeat at
      75%; drinks on itself → victory, one hero left; pours into the lowest-% hero → defeat
      at 67%; pours where the most HP returns → victory in 37 hero-turns *or* defeat at 76%,
      **run to run at an identical seed**. That last part is the finding: ATB is real-time,
      so the order actions land in is not reproducible and the reference policy is on a coin
      flip. A competent player wins reliably, a careless one does not — the shape wanted, but
      a single run is not a verdict, and future tuning should take several.
      - A potion heals a fraction of the DRINKER's max HP, so the same bottle is 417 on the
        Phoenix Guard and 113 on the Psyker. Cross-hero pouring already worked end to end
        (engine `ally_target`, client Item row opens the ally picker); only the harness's
        policy was drinking on self.
    - `the_end_fight_is_a_gear_check` is replaced by
      **`the_end_fight_is_hard_and_winnable`**, which does the division and is calibrated
      from played runs rather than re-derived. Against the old numbers it now says: *"needs
      110 hero-turns to kill and survives 14 — 7.8x more fight than party, i.e.
      unwinnable."* It cannot silently encode a loss again.
  - 🔴 **The gear check does not exist, and no tuning can create it.** Measured: an
    **UNGEARED** level-100 party lasted **26 hero-turns to the geared party's 25**, removing
    67% against 75%. Gear bought nothing. The cause is general, not a set-piece problem:
    **a creature's ABILITY damage never subtracts hero defence.** `apply_typed_damage`
    applies the target's `damage_modifiers` and `min_damage` and stops; only the basic
    `Attack` action goes through `physical_hit`'s `atk - def`. These three bosses deal
    almost all their damage through abilities (`Cinder Lash`, `Crush Bite`, `Ash Maw`,
    `Pyre Eruption`), so armour is close to irrelevant to them — and `end_fight_boss_atk` is
    therefore not a gear dial at all.
    - This looks like an oversight rather than a design: nothing documents abilities as
      armour-ignoring, and the Psyker's Foci are called out *specifically* for ignoring
      armour, which would be a meaningless distinction if every ability already did.
    - **Option (c) has now SHIPPED as a general mechanic** — armour answers damage TYPES.
      Every `ArmorWeight` carries a physical stance (plate turns an edge and fears a hammer;
      mail defeats a cut and lets a spike through; leather soaks impact and opens to a blade;
      a robe is worst at all three and best against fire/ice/lightning/mind), folded per piece
      through `fold_damage_modifiers`, with the shape in
      `meld_proto::equipment::weight_profile` and the step size in `[armor_resist]`.
      Creatures answer the same question through `abilities::Body`. Held by
      `every_armor_weight_is_a_trade`, `the_physical_triangle_holds`, `a_body_is_a_trade` and
      `worn_resistance_reaches_the_fighter_the_engine_asks`.
      - **It does not rescue THIS fight, for a legible reason.** Measured with resistances
        live: geared 33 hero-turns / 76%, ungeared 29 / 68%, fire-warded 28 / 77% — all
        inside the coin-flip band. These bosses lead with **fire and hammers**, and plate is
        weak to blunt, so the armour a Phoenix Guard can wear is close to the worst answer
        available. Which is the mechanic working: "what do I wear against this" now has an
        answer, and for this encounter the answer is "not plate".
      - **`def`/`ward` split shipped.** `def` (Wll) is subtracted from physical damage and a
        new `ward` (Mnd) from everything elemental or psychic, in one place
        (`apply_ability_damage`) — so ability damage is mitigated at all, which it previously
        was not. Measured: the geared party went from 33 hero-turns to **43**, two bosses down
        and the third at 376/4400 (**97%**), and an ungeared run WON at 42 turns. Both inside
        the coin-flip band, which is the point: **`ward` is an attribute, so it makes LEVEL
        the elemental defence, not gear.** A **ward affix on gear** is the missing piece for
        the apex to be a loot check on its elemental half.
      - The fight is now materially closer to winnable than when it was tuned (210/1000 was
        set before ability damage was mitigated at all), so it wants re-measuring across
        SEVERAL runs before any further retune.
      - ✅ **THE GEAR GATE NOW EXISTS**, and it took two affixes to get there: **"of the
        Aegis"** (flat `ward`) and **"of the Furnace"** (extra damage DEALT of one element,
        the offensive twin of "of Warding"). Both roll off the registry pool, so adding them
        was enough — `every_affix_can_actually_roll_on_something` proves every affix in the
        game is reachable loot rather than paper. Measured on the same boss trio:
        **geared → VICTORY in 39 hero-turns with the tank untouched at 1042/1042; ungeared →
        defeat at 76%, whole party dead.** That is a qualitative difference, not the coin flip
        the earlier runs were.
      - ⚠️ **The trio is ROLLED, so "the end fight" is several fights.** A second seed drew
        Hollow Bishop / Gloamhound / Ashen Leviathan instead, and the same geared party lost
        in 16 hero-turns having removed 40% — because Gloamhound is `Body::Amorphous` and
        halves all physical damage, which a martial party cannot answer. Every number above is
        therefore *one trio*, and the apex's difficulty has a spread nobody had measured.
        A tuning pass should sample trios, or the encounter should constrain the draw.
      - **Remaining for a real apex gate:** either bosses whose damage armour can answer, or
        elemental wards that a full set actually rolls (epics roll one biome-themed
        quarter-resist; `MELD_GEAR_WARD` models a prepared set in the harness). Still NOT
        done: (a) routing ability damage through `def` — the bigger, possibly more correct
        fix, which changes every fight in the game and belongs to whoever owns the damage
        model.
  - **Remains:** the `WorldBoss` defs themselves, the raid-scale merge cap, the three-boss
    unlock gate, and the arena hook. This cut reuses the FS-4 named bosses and the ordinary
    encounter path instead. `WorldBoss` defs, raid-scale merge cap,
  the three-boss unlock gate on `World`, the arena hook. The apex of FS-4's unique-boss
  work.
- [ ] **EW-1 — Termina** (Seized Engine/Brass Corpse arena; machine/rail/reassembly).
- [ ] **EW-2 — Nestiph** (Chitin-Kilns arena; reanimation/spore-mind-control/rebirth).
- [ ] **EW-3 — Slake** (Hearth-Plains/Lotus-Engine arena; temptation/gluttony/will-save).
- [ ] **EW-4 — The unlock gate + Ometus.** All-three → the path opens; **Ometus** the true
  end boss + its **Shift consequence** (quiet the Shift for the season? — doc §Open).
  - ✅ **The desolation past d3000 is INTENDED — do not "fix" it.** Reported as a possible
    bug ("no enemies out there") and confirmed deliberate: past `[biome_gate]`
    `seraphic_oubliette = 3000` the world is one EXCLUSIVE biome whose creature roster and
    resource roster are both empty, by authorial intent — *"NOTHING LIVES IN THE OUBLIETTE.
    It is a prison built to hold one thing… the emptiness IS the content."* Owner concurs:
    it should read as an end-of-the-world dungeon you enter. Note it sits on top of an
    already-collapsed curve (`WG-6`/`CR-4`), so the emptiness begins long before d3000 for
    reasons that are NOT intended.
  - ✅ **And the loop the owner described already works:** winning the end fight fires an
    immediate extraction — `Extraction { completes_at: now_ms(), method: "world_end" }`, no
    channel — plus `end_fight_reward_pieces` rolled at `end_fight_reward_tier`. "Beat it and
    end up back in town with sweet loot" is shipped, not aspirational.
- [ ] **EW-5 — Hidden: All-Father.** Ecology-discovery unlock (CR migration/swarm); the
  Gatherer apex + rewards (rare mats, a slime companion, CR-5 completion).
- [ ] **EW-6 — Hidden: Terim.** Craft/build-mastery unlock (MS/BD); the Builder-Crafter
  apex + legendary recipes / blueprints / maker's-marks.
- [ ] **EW-7 — Seasonal wiring.** Ladder reset per season, Vanguard boss-kill lines,
  first-clear titles/prestige. Rides seasons (D8) + §W5 GC (needs `SC-3`).

---

## Epic CN — Conditions that matter (afflictions, cures, revives)

Afflictions used to expire on a timer, which made outlasting one the correct play and made
most of them decoration. They now **hold until cured**, boons still fade, cures answer a
CONDITION rather than a checklist, and two menders can raise the fallen at a reachable rung.

- [x] **CN-1 — Afflictions hold, boons fade, and cures are specific.** `meld_proto::statuses`
  classifies every condition and groups afflictions into four families — Venom, Bindings,
  Senses, Mind. Each mender row lifts one (Keeper's Poultice draws venom at rung 5; the
  Resonant's Sanctuary calms a mind at 35); only a tier-3 **Panacea** answers all four. An
  unknown condition counts as a BOON on purpose: a new boon mistaken for an affliction becomes
  permanent and breaks every fight, the reverse merely keeps the old timer.
- [x] **CN-2 — A revive you can reach.** The only one was the Resonant's level-255 capstone, so
  losing a hero at level 20 left a rare Waking Salt as the only hope. **Revitalize** (50) raises
  one, **Terra's Gift** (50) raises them all, both through `raise_fallen` — the gauge resets, so
  you return at the END of the queue rather than with a free turn.
- [x] **CN-3 — Afflictions are RUN-scoped, and the road feels them.** They ride
  `hero_afflictions` beside `hero_hp`, harvested when a fight ends and re-applied when the next
  begins, so walking away from what poisoned you is not a cure. On the overworld **Venom** bites
  per STEP (charged by distance, not time — there is no waiting it out, so time would only
  punish existing) and **Bindings** drags a march to `bindings_move_mult` of its speed
  (`apply_move` normalises only magnitudes above 1, so a sub-unit heading is the hook —
  `a_sub_unit_heading_moves_you_less_far` guards it).
  - ⚠️ Venom floors at **1 HP** rather than killing: ending a run needs a
    `WorldEffect::ReleaseFromRun` and `handle_move` returns messages, not effects. A poison that
    can finish a party should go through the same teardown a defeat uses.
  - ✅ **Coming home is a cure, and it was leaking.** Run-scoped means the RUN — but
    `remove_from_instance` cleared `hero_hp`, `party_classes`, `hero_names`, `hero_rows` and
    `extraction` and **not `hero_afflictions`**, and since `SL-1` the world outlives its
    divers, so the map outlived the run that filled it: a party that died poisoned came home,
    dived again and **started the next run still poisoned** — with no creature to blame and
    nothing to lift it, because afflictions do not expire. The whole list is now one named
    method (`WorldActor::forget_player`) with a test, because it is a LIST and a list is what
    gets an entry left off it. Clearing on extraction too, for the same reason: both ways out
    end the run.
- [x] **CN-7 — A gauge knock costs ONE turn, and the boss answers.** Gauge denial was
  fourteen hand-written subtractions across every resolver and nothing checked what chaining
  them did. Measured through `mcp/`: a party's Ransack (116 casts) and Holy Censure (34) held
  a **66,792 HP** gatekeeper at 29% gauge for **464 hero-turns** — it never acted once, so a
  boss fight cost the party zero HP and ran forever. The repo already knew the shape:
  `hallowed_ground` is gated once-a-fight with the comment that a deep Phoenix Guard casting
  it on repeat "means nothing on the other side ever acts again". Against ONE enemy, Censure
  is that ability four rungs earlier and unrestricted.
  - **One funnel** (`deny_gauge`), because a rule at fourteen call sites is the drift this
    repo has been bitten by twice.
  - **The knock still works** — taking a turn is the play those abilities are for — and then
    the guard comes up. **TWO WINDOWS:** `staggered` from the knock until it next acts, and
    `gauge_guard_turns` counting down as it ACTS, so the guard outlives the recovery turn.
    One flag was wrong: cleared by acting, the party re-knocked the instant the boss stood
    and *every* boss turn became a rebuke. Counted in turns rather than ticks, because
    creature `speed_stat` is a fixed 40-125 while a hero's climbs with Dex — a timer can
    lapse before a slow creature's gauge refills and the lock resumes, while "it always gets
    turns" is unconditional.
  - **Down means open.** A staggered fighter takes `staggered_damage_mult` (1.35) more from
    everything, applied in `apply_damage_reaching` — the one point every hit passes through,
    where the blaze bonus already lives. That is what a knock BUYS beyond tempo; without it,
    spending a turn on denial is thin for an ability that could have been damage.
  - **THE REBUKE:** a creature whose turn was taken answers with the **rarest thing in its
    book** — its lowest-weight eligible ability — next turn, past its cooldown. So leaning on
    denial means eating something it would not normally do. **Rarest rather than biggest** is
    the design: that phrase IS the low-weight entry, so the variety comes out of the 52 kits
    already authored rather than a new field on all of them, and a boss whose scarcest entry
    is a self-heal comes back up and MENDS while one whose scarcest is a telegraphed ruin
    comes back swinging. Both announce themselves (a telegraph shouts; an instant has its own
    callout). `the_rarest_thing_in_a_boss_book_is_not_always_damage` holds the roster to
    actually having that variety — if every boss's scarcest ability were damage the mechanic
    would be one note. **Not a reaction:** this engine has none by design, so it is a flag
    consumed on the creature's own turn.
  - A gauge emptied **naturally** arms none of it — not a fight's opening, not a spent turn,
    not a drain that takes nothing — or the first knock of every fight would bounce.
  - ⚠️ **Dominate Mind's authored permanent lock is gone.** Its own comment said "takes the
    turn outright, every turn it is held" — the same unbounded lock at level 150, where its
    senior Event Horizon slows the RATE precisely to avoid it. It now takes a turn and waits
    one. The comment and its test were updated rather than left lying.
  - **Not measured in play:** whether a signature every other turn is too punishing. The lever
    is whether the rebuke bypasses the cooldown.
- [x] **CN-4 — The conditions themselves, as designed.** `dread` was applied by six boss
  abilities and **did nothing at all**; `frenzied` was never applied by anything. Both are now
  specified:
  - **Dread** — the hero may not attack or use abilities on ENEMIES, but may still defend, drink,
    heal itself or an ally, or even hit an ally. It keeps agency and removes what matters.
  - **Confused** — acts, but may hit the wrong target.
  - **Frenzied** — control is taken away (auto-attacks), damage up, accuracy down. **Any healing
    reverts it.** A candidate affix: bank extra Adrenaline while frenzied, which would make it a
    build rather than only a punishment.
  - **Paralyzed** — cannot act; the gauge fills and the turn is skipped. **A whole party
    paralyzed is an instant death**, which is what stops it being an unbounded soft-lock.
  - **A physical hit clears `dread` and `confused`** — on a creature as much as a hero. Being
    struck brings you round, and it gives a martial party an answer that is not a bottle.
- [x] **CN-5 — The overworld conditions.** `distracted` reverses the movement heading (the
  keyboard/stick one only — reversing a tap-to-move destination reads as the game ignoring your
  click, not as a condition). `blinded` drops a four-panel mask leaving a small clear circle.
  - **Blindness is enforced SERVER-SIDE, because people will hack the client.** A blinded party
    is simply not sent the creatures (`snapshot_msgs` adds them to the same `hidden` set that
    hides another player's bounty mark) — a client-side blackout is a suggestion a patched
    client ignores. `check_touch` still runs off server positions, so **you walk into what you
    cannot see and the fight starts anyway**, which is the whole idea.
  - **The mask is spawned IDEMPOTENTLY**, because it is spawned on every entry to the
    overworld and the panels are opaque. Returning from a battle used to stack another four on
    the first four — `update_blind_mask` shows all of them — so a blinded party got strictly
    darker with every fight it walked out of, and the entity count grew for the whole session.
  - Afflictions ride `HeroView.afflictions`, so the client knows them out of combat.
- [x] **CN-6 — Cures out of combat.** A cure drunk on the road WAS refused ("Nothing has
  hold of you out here") because until CN-3 nothing persisted. It now lifts the family it names
  and re-sends the roster so the client sees it, and is still refused when it would lift NOTHING
  — a bottle that does nothing stays corked. A Barrier before a fight stays refused while boons
  fade, which is the part of the original "why can't I just drink a potion" that remains right.

## Epic AD — Adventure depth (gear, affixes, synergy & the chase)

The Adventurer's retention layers — what turns "a working dive" into "one more dive."
**Builds come from party composition + gear/affixes + synergies, NOT stat/talent trees**
(a player runs *four* heroes — four talent pages is the wrong depth; attributes stay
auto-gained). A **team-composition ARPG.** The affixed-gear chase is also the connective
tissue between personas (adventurers chase it, crafters roll it via `MS-1`, merchants
trade it, Terim drops the recipes). **Not gated on `SC-3`** — account/run-level, ships on
the current build.

> **Design doc:** [`proposals/adventure-depth.md`](proposals/adventure-depth.md) — the
> affix system, party synergies, elemental affinities, the Hunt Board, keystone
> modifiers, and the leaderboard suite. Refines the Adventurer section of
> [`proposals/core-loop-and-personas.md`](proposals/core-loop-and-personas.md) (which
> had overstated the persona as "whole").

- [x] **AD-1 — Gear affixes & the loot chase (the star).** Server-rolled affixes in three
  classes — **stat / keyword (twist a class mechanic) / synergy (reference allies)** — from
  distance-banded tiered pools; **uniques** (build-defining + a tradeoff) and **sets**
  (party-wide bonuses). Extends `GR-1` + gear-item-models; rolled/rerolled by crafting
  (`MS-1`). *Highest-leverage item — it's what "crazy grinding" runs on.* Past a
  `[TUNABLE]` tier floor, drops roll **qualities, not magnitudes** — damage types
  (`AD-3`, riding the dormant `gear.damage_modifiers` column), on-hit statuses reusing
  states the ATB already models (Barrier/Regen/Evasion/gauge-drain), keyword affixes
  that twist a class mechanic, and synergy affixes that reference allies (→ party
  builds, `AD-2`). Early bands stay legible for new players (`P1-3`); builds bloom deep.
  Design: [`proposals/gear-identity.md`](proposals/gear-identity.md) §3.
  - 🟡 *Shipped — the affix engine, all five classes live:* the registry
    (`meld_proto::affixes` — keys, what each twists, the name suffix it lends) with the
    numbers as `[affix]` `[TUNABLE]`s; the seeded roll in `meld-world::roll_affixes`,
    **tier-gated per affix class** (stat 0 → element 3 → ward 4 → keyword 6 → synergy 8)
    so the early game stays a legible ladder and builds bloom deep; a `gear.affixes`
    column and the wire/`GearView` field; folding in `equipped_gear_bonuses`. What each
    class *does*: **stat** → atk/def/spd; **element** → a resist, riding the
    `damage_modifiers` plumbing; **ward** → the hero starts each battle already holding
    Barrier/Regen/Evasion; **keyword** → twists one class's mechanic (Explorer banks
    Adrenaline pre-fight, Psyker gains a Focus slot) and is inert on any other class;
    **synergy** → pays out only when the ally it names is in *this* party, resolved at
    battle assembly. Items are renamed by their defining affix ("… of the Bulwark"), and
    the tooltip lists one line per affix.
  - 🟡 *Also shipped — the two chase tiers:* **uniques** (`meld_proto::uniques` — five
    authored named items, each with fixed affixes **and a drawback**, so equipping one is
    a trade rather than an upgrade; they drop **only from a reward spike** — elite /
    Gatekeeper / boss — because a chase item farmable from trash is not a chase) and
    **sets** (a piece can belong to a set; completing one pays **every hero in the
    party**, including other players' heroes in a merged raid — the only bonus in the
    game that reaches past its owner, which is what makes assembling one a group
    project). Drawbacks are floored so a build can be lopsided without being
    unplayable, and the tooltip shows a unique's cost in red right under its upside.
  - *Complete:* affix rerolling landed with the Forge (`MS-1`), and the elemental half
    with the `brand` affix (`AD-3`). Affixes, uniques, sets, damage types and rerolling
    are all live.
  - ⚠️ **AND AN AFFIX ON GEAR FOUND THIS DIVE DID NOTHING AT ALL.** The affix→stat fold
    lived in `meld-db`, so it only ever ran on VAULT rows; run loot reached the fight through
    `effective_gear_bonus`, which copied `atk`/`def`/`spd` and dropped the rest — no brand,
    no ward, no synergy, no keyword, for the whole dive you were carrying the piece. Which
    means the **ephemeral tier's affixes could never once apply**: it only exists inside a
    run and burns on the way home, so its entire payload was decorative and its only real
    effect was the 1.6x stat. (Anything measured about ephemeral affixes before this — the
    "4.00 affixes on an ephemeral legendary" in the commit above included — was counting
    lines that did nothing in a fight.) One fold now
    (`meld_proto::equipment::fold_affixes`), called by both paths, and a weapon found this
    dive contributes its FAMILY too, or a bow you just picked up does not reach. Same shape
    as the twice-declared `GearBonus` this repo already warns about.
  - ✅ **THE POOL IS A HIERARCHY, NOT A COIN FLIP.** Measured on the flat pool: all 13
    reachable keys landed on **32-34%** of a deep legendary, so `brand` was exactly as
    common as `masterwork` and a wide roll was more random lines rather than a build worth
    chasing. Draws are now **weighted** per affix class (`[affix] weight_stat` …
    `weight_synergy`, parallel to the existing tier floors) and taken **without
    replacement** — which also retires a silent tax: the loop used to `continue` past a
    duplicate key and eat the line, so a nominal 5 delivered 4.29, a nominal 6 delivered
    4.97, and `count_ephemeral_bonus` meant less the more of it you asked for. Now a
    standard legendary weapon reads stat 38-40%, masterwork 33%, a ward 21%, an element
    **13%**, a keyword or synergy **9%**, and every count lands exactly. The test holds the
    ORDERING, not the rates.
  - ✅ **EVERY CLASS HAS A KEYWORD AFFIX NOW.** The class-mechanic lane was a two-class
    feature — the Hunter's Adrenaline and the Psyker's Focus slot — so six of the eight
    fieldable classes drew from a pool with no twist in it, and the most characterful affix
    class was one most heroes could never find. Six new ones, each reusing a state the
    engine already models (the discipline `GR-4`'s potions were built on): Explorer
    **pace_setter** (gauge part-filled at battle start), Resonant **mender_regen** (points
    of max HP on the only innate regen in the game), Shifter **runner_dodge** (PERMANENT
    dodge, not the decaying boon anyone can roll), Phoenix Guard **undead_bane** (read off
    the ATTACKER — the wearer's zeal, not a property of the target), Smithwright
    **tempered_start** (walks in already Tempered), Keeper **grafted_bloom** (spell power,
    because its damage rides Mnd). `every_class_has_exactly_one_keyword_affix` reads the
    roster, not a list.
  - ✅ **EPHEMERAL IS THE BUILD-DEFINING TIER, and it is now priced like one.** It was the
    strongest *number* in the game (`ephemeral_power_mult` 1.6) and nothing else — affix
    count came from rarity alone, and rarity is rolled INDEPENDENTLY of insurance, so an
    ephemeral **common** was reachable: a piece that burns on the way home, carries zero
    affixes, and is strictly worse than the standard drop beside it. Three changes make the
    tier what it was described as:
    - **Never common** (structural, not a tunable): the tier that defines a run always
      carries a build.
    - **`[affix] count_ephemeral_bonus`** — two extra lines on top of its rarity's count, so
      an ephemeral legendary reads 5 affixes where the insured legendary beside it reads 3.
      What the tier buys is WIDTH, which is what a build is; a bigger single number is what
      `ephemeral_power_mult` was already for. The strongest synergies in the game are now
      ones you can only hold together for a single dive.
    - **It burns when its WEARER falls**, not only when the run ends — the same trigger
      `GR-2`'s durability tax uses, and the thing that prices the extra affixes: a build hung
      off an ephemeral piece is a build a single bad turn can unmake. Run-side
      (`PlayerRun::burn_equipped_ephemeral`), because gear found this dive does not reach the
      `gear` table until extraction — the piece it matters most for lives only in the run —
      with `Db::burn_hero_ephemeral_gear` as the backstop for a red row that outlived an
      earlier run. It takes **that hero's own equipped pieces only**: a party losing its
      Shifter does not burn what the Resonant is wearing.
    - The loss is **named** on the wire (`GearWorn.ephemeral_burned`) and on every surface
      that reports a fall, because "you lost some gear" does not tell a player which build
      just ended.
  - ⚠️ **Fixed after the fact: "of Fury" was locked to a class with no Adrenaline.**
    `adrenaline_primed` banks Adrenaline and its `only_class` said **Explorer** — but
    `party_fighters` grants `adrenaline_max` to the **Hunter** and nobody else, so the one
    class the affix could roll for was the one class it did nothing for, and `furys_yoke`
    (a class-exclusive chase unique that pays **25 max HP** for it) was a strict downgrade
    for its own wearer. The engine had moved Adrenaline off the Explorer a while ago with a
    comment explaining why; the affix table was the second copy nobody moved.
  - **How it survived is the lesson, again.** Two tests covered it and both compared the
    wrong values with each other: proto's asserted the unique's `only_class` matched its
    affix's (Explorer == Explorer), and `meld-run`'s asserted
    `f.adrenaline == 4.min(f.adrenaline_max)` on an **Explorer**, i.e. `0 == 0`, under the
    name "keyword affixes reach the fighter". The guard is now asked of the ENGINE — build
    the affix's own owning class and assert the grant actually lands — and the proto-side
    check walks every class-locked unique in the table instead of two named ones.
- [x] **AD-2 — Party synergies + surfacing.** Class-pair + affix-driven synergies; the
  party screen shows **active synergies** (the build feedback loop). Depends on AD-1 + `PT-1`.
  Three layers, all live (`meld_proto::synergies`; magnitudes in `[adventure]`):
  - **Class-pair synergies** — passive while both classes are in the party: *Fortress
    Front* (Phoenix Guard + Psyker → every hero opens each fight warded), *Blood and Balm*
    (Resonant + Explorer → party Regen), *Covering Blink* (Shifter + Resonant → back-row
    Evasion). Applied at battle assembly, the only place that sees the whole comp.
  - **Sequenced combos** — one hero's ability primes a target and a *specific* follow-up
    cashes it in inside a `combo_window_ticks` window: **Cut the Snare** (Explorer Snare →
    Shifter Backstab, +60%), **Crush the Pinned** (Psyker Gravity Well → Phoenix Guard Kinetic
    Shock, +50%), **Follow the Stagger** (Phoenix Guard Swell Strike → Explorer Frenzy, +50%),
    **Press the Slowed** (Shifter Ransack → Explorer Power Strike, +40%). Three of the four
    need *two different heroes*, so turn order becomes a party decision instead of four
    independent menus. Primers ride the existing `timed_statuses`, are consumed on payoff,
    and expire; the payoff is checked before priming so nothing primes itself.
  - **Surfacing** — `run.party` carries the active synergies and runnable combos (server
    describes them, so the words can never drift from the rules) and the party screen lists
    them: "Cut the Snare : Snare (Explorer) then Backstab (Shifter) (+60% on the payoff)".
  - Note: `PT-1` was *not* a real dependency for surfacing; back-row placement already
    exists and `Covering Blink` reads it.
- [ ] **AD-3 — Elemental affinities & resistances.** Damage-type weak/resist/immune on
  creatures/biomes; resist/convert affixes; **telegraphed** (`UX-2`). Makes biomes a
  combat *decision*. Extends [`behaviors/combat-atb.md`](behaviors/combat-atb.md).
  - 🟡 *Mostly already built, and now two-way:* creature kinds already had typed basic
    attacks (`creature_basic_attack_type`) and elemental profiles
    (`creature_damage_modifiers`), the engine already applied weak/resist/immune/absorb
    (`apply_typed_damage` → `ModifierFlag`), and the flag already reached the client. The
    missing half was that **heroes' attacks were untyped**, so a party could only ever
    *resist* an element, never exploit one. The `brand` affix (AD-1 Element class, weapons
    only — armour does not decide what your swing is) types a hero's basic attack, so a
    creature's profile now cuts both ways and the `resist` affix has an offensive
    counterpart.
  - **Remains:** biome-level affinities beyond per-kind profiles, convert affixes
    (turn damage from one element into another), and the `UX-2` telegraphing pass so a
    player can *see* the matchup before committing a turn.
- [ ] **AD-4 — The Hunt Board.** Directed combat goals (named creatures/dungeons/depth) —
  the mid-game spine; ties `CR-5` bestiary, `FS-4`, `DG`; co-op/guild hunts (`SOC`).
  - 🟡 *The light first cut ships (Phase 1 ③), and the Bounty Board is a real district:*
    the one thing in Last City that told you to come back later ("gathering contracts
    arrive in M2") is now eight posted hunts you can read, work and be paid for. A hunt
    is one registry (`meld_proto::hunts`) both sides read — server credits progress
    against `HuntGoal::credits`, the board draws its rows from the same defs — so the
    board can never advertise a condition the server does not check. Five goal kinds
    cover what a dive is actually made of: fell N of a **kind**, fell N of an
    **encounter class** (elite / gatekeeper), **reach** a depth, **extract from** a
    depth, **clear** a dungeon. Every credit is read off server-owned state (the
    carcass's own kind, the validated avatar, the run's own record) — there is no
    client-submitted progress path — and it is announced as it happens
    (`run.hunt_progress`), because a goal you cannot watch fill is a goal you forget you
    have. Progress survives death: what a dive costs you is your Backpack, not your
    standing with a board.
  - *A hunt has to be **taken*** — `POST /v1/hunts/:key/accept`, and only an accepted hunt
    is credited. Every posted hunt used to track itself from the moment the account
    existed (the first credit INSERTed the row), so the board read as eight jobs somebody
    had signed you up for and the word "accept" had nothing behind it. Crediting an
    unaccepted hunt now creates nothing at all; accepting starts it at 0 and is never
    retroactive, and a second press is a no-op rather than a reset. The board's Accept /
    Claim / Paid state is the row's own commit button.
  - *The reward is taken at the board, not granted on completion*, so finishing a hunt
    is a reason to come **home** — `POST /v1/hunts/:key/claim` pays chits + a material
    stack into the Vault, once per account, with the claim stamp and the payout in one
    transaction so two presses cannot both be paid. Magnitudes are `[hunt]` `[TUNABLE]`s
    resolved server-side and ridden onto the wire, so a retuned reward retunes what the
    row promises. Chits minted here are economy source **S4**
    ([`behaviors/economy.md`](behaviors/economy.md)); the faucet is bounded by the size
    of the roster rather than by grinding, which is what a repeatable board would have
    to solve before it ships. Spec:
    [`behaviors/hunt-board.md`](behaviors/hunt-board.md) +
    [`interfaces/http-api/hunts.md`](interfaces/http-api/hunts.md). Screenshot flag:
    `MELD_HUNTS` / `?hunts`. Verified by `qa/tests/hunt_board.rs` (a real kill over the
    real wire → the board over HTTP), `meld-db` claim/credit unit tests, and a
    `meld-world` test holding every hunt's quarry against the creatures the world
    actually spawns — a hunt naming a creature nothing spawns is a contract that can
    never be filled.
  - 🟡 *The deep hunts pay a piece, and the quarry can be tracked:* a board that paid
    only chits paid in the currency the Broker already prints, and a hunt naming a
    creature you could not find was a goal you could not act on. Tier-3+ hunts now hand
    over a **rolled piece** — insured, at the hunt's own band, for a class you actually
    field, in a slot that class can wear — through the *same* generator the Forge uses
    (`meld_world::rolled_gear`, factored out so there is one roll path) and in the same
    transaction as the payout. Never from the **epic** pool: a champion stays the better
    *source* of a great item, and the board's promise is reliability, not superiority.
    Only the deep hunts pay it, so the board reads as a ladder.
  - 🟡 *And it tells you where to go:* every row carries a `where_to_look` line derived
    from the tables the world generates from (`biomes_of_creature` + `[biome_gate]`,
    `gatekeeper_min_distance`, `elite_min_distance`) rather than written down twice — so
    "Fell 6 Dune Wyrms" is no longer a level-1 player hunting a desert the world holds
    until d400. **A Gatekeeper was already guaranteed** (one stands in the pass at every
    biome border, on the clear path, every run) — nothing had ever said so. In the field
    the quarry of an unfinished hunt is **force-included in that player's own snapshot**
    and tagged `:quarry` (the portal/node-sense pattern, never a wider shared cull), so it
    is trackable rather than stumbled upon; a **Hunter** senses it from much further out
    (`[hunt] quarry_sense_hunter_radius`), which is the guild's whole trade. Marking stops
    the moment the hunt is finished.
  - 🟡 *And the Den posts contracts with your name on them (bounties):* the fixed board is
    a checklist everyone shares, so it has no ladder. A **bounty** is generated *for you*
    against a **hunter rank** — a persistent track (the `hunting` Meld skill) that only
    finished board work raises, so the question is "how many marks have you put down",
    not "what level is your party". **Every bounty ends in a boss fight**: one of `FS-4`'s
    ten named bosses wearing a rolled **epithet** ("Ironmaw the Unburied"), promoted by the
    contract's own power rather than the Gatekeeper constants and always affixed, so a
    deep-rank mark is worse than the door it walked past. It is sighted at a depth the rank
    has earned, in the open **or at the bottom of a descent** (where the mark *is* what
    keeps the door: the first dungeon its owner descends at or past the sighted depth
    builds its boss from the contract, so a descent contract is never also standing in the
    open) — and it stands in the world for **that player alone**: `MonsterSpawn.owner` keeps it out of every other player's
    snapshot and out of their touch check, so in co-op the party can fight it beside you
    but only you can trigger it. Contracts **expire and re-roll** (`[bounty] active_slots`
    / `window_hours`), lazily on read, so the offers are always live with no scheduler;
    only a *standing* one expires, because a felled mark is owed its reward however long
    the walk home takes. Paid at the board like a hunt — chits, the band's trophy, a rolled
    piece from `reward_gear_from_rank` up, and the rank XP, all in one transaction.
  - 🟡 *The menu grows a **Quests** column, and it appears with the Hunter:* the board is
    the Den's, so `MenuSection::Quests` is gated on owning `class_hunter` rather than
    sitting there greyed out — the menu's own rule is that it never advertises what you
    have not earned. It lists the standing contracts (mark, where, how hard, what it pays,
    how long is left) and everything settled. Reading only: the reward is taken at the
    Bounty Board, so a finished contract says so instead of handing you power mid-run.
  - **Remains (the full system):** an explicit *accept* step, bestiary ties (`CR-5`),
    co-op and guild hunts (`SOC`), reputation, and hunt leaderboard points (`AD-6`).
- [x] **AD-7 — Punching up pays, and it does not decay.** The reward half of "distance is
  the difficulty axis": an encounter ABOVE a hero's level pays a bonus on the same
  `xp_after_level_gap` funnel that already taxes one below it — +5 levels 1.05x, +10 1.10x,
  +20 1.25x, capped at `xp_up_max`. This is the lever for a party that cannot get the gear:
  out-level the ground instead of out-gearing it.
  - **Why it had to be explicit.** A deeper encounter always paid more, but the *ratio* is
    what "fighting up pays" means, and `base_xp`'s `(1 + d/500)^1.5` flattens — per creature
    a +20-level fight paid **1.82x at hero level 1 and 1.11x at 235**. The lure to punch up
    was strongest in the shallows, where the gap is most likely to simply kill you, and
    weakest in the deep game, where out-levelling is the only route left. Backwards on both
    counts. The new term is flat across levels, which is the property the test holds.
  - ⚠️ **The route it opens is still closed past d2300, and not by XP.** Creature attack
    rides `(1 + d/500)^2.0` while a hero's HP is LINEAR in level, so difficulty (hero-hits
    to kill it ÷ its hits to kill you) runs 1.22 at the hub, sags to **0.68 at d400** — the
    easiest ground in the game — then climbs to **4.37 at d3250**. Parity at d2300 needs
    level 270 against a cap of 255, so past there no amount of grinding reaches it and gear
    is the only answer. Reopening it is a change to the master difficulty curve, not a
    knob: the exponent sets only the ramp's steepness, and every value that reopens the deep
    end also flattens the mid-game to a walk (`exp=1.6` puts d1600 at 0.34). Wants a played
    measurement before anything ships — see `AD-8`.
- [ ] **AD-8 — The difficulty curve as a designed shape, not an emergent one.** Today the
  ratio above is an accident of two curves that were never fitted to each other (creature
  attack quadratic in depth, hero HP linear in level, hero attack tracking creature HP so
  exactly that **every creature takes ~17.8 hero-hits at every depth from d100 out** — which
  is also why a single standard creature at d346 is an 80-turn fight). Give the ramp a stated
  target instead: hard at the hub, very hard at the end, parity always reachable inside the
  level cap, with gear the accelerator rather than the toll. Tune against played fights
  (`mcp/`), never a spreadsheet — the end fight shipped impossible three times that way.
- [x] **AD-9 — The ladder plateaus past 100 (it does not flatten).** `fights_per_level`
  had one slope for a 255-level ladder — one more at-level fight every 5 levels, forever —
  so level 255 cost **52 fights** where level 100 cost 21, and the climb kept getting
  steeper long after it stopped buying anything new. Now it has two, the same knee-and-
  second-slope shape `AD-7`'s punch-up bonus uses: `fights_per_level_ramp` (5) up to
  `fights_per_level_knee` (100), then `fights_per_level_ramp_late` (15) past it. 21 fights
  a level at 100, 31 at the cap; the whole 1 → 255 climb drops from **6,833 at-level
  fights to 5,109** (~170 h → ~127 h).
  - **Why 100 is the knee.** Past it a level buys **stats and nothing else** — a martial
    class's ability ladder tops out at 100 (`skills::ladder_top`) — so an ever-steeper
    price there is a rising charge for a shrinking reward. Below it nothing changed: the
    knee bends only what comes after it, and a test walks 1..=100 asserting the old
    arithmetic exactly, because the opening act was tuned deliberately (level 10, the gate
    on your second party slot, still costs 22) and this is not a retune of it.
  - **Why it must not go flat.** Out-levelling the ground is the route `AD-7` opened for a
    party that cannot get the gear — the only one left past d2300. A deep ladder that cost
    nothing would make grinding strictly better than the loot chase it is meant to be an
    *alternative* to, so the curve still rises past the knee; the test holds both halves
    (monotonic in fights AND in XP, and a strictly gentler slope after the knee).
  - Does not repair `BD-5`'s catch-up problem, and does not claim to: a wiped teammate at
    d3200 still needs ~1,659 encounters, down from ~2,179. That row stays open.
- [ ] **AD-5 — Keystone modifiers.** Opt-in challenge scaling for better loot; seeds from
  `FS-4` champion affixes; feeds the keystone leaderboard.
- [ ] **AD-6 — Leaderboard suite.** Generalize the Vanguard board into **boss / keystone /
  hunt / guild** boards (seasonal, titles/cosmetics). Extends
  [`behaviors/endgame-seasons.md`](behaviors/endgame-seasons.md).

---

## Epic SOC — Multiplayer: parties & guilds

> **Terminology:** in this codebase **"party"** already means one player's team of
> up to four *heroes* (mixed classes). The systems below are about grouping
> *players* — so this doc calls them **"co-op groups"** and **"guilds."** Don't
> overload "party." Today, players form up through an ephemeral **co-op lobby**
> (join code, `run.join_battle`, the Threshold) — `meld-server::game.rs` `Lobby` /
> `LobbyMember`. These items make grouping durable and social.

> **Design doc:** [`proposals/parties-and-guilds.md`](proposals/parties-and-guilds.md)
> now specs both items end-to-end (models, HTTP + realtime surface, tunables, phased
> build plan, CANON deltas). The boxes stay unchecked until code lands.

- [ ] **SOC-1 — Co-op group system.** A real, managed player group that outlives a
  single dive: invite/accept, a named roster, group presence in Last City, dive
  together into one instance, and stay grouped across runs — built on the existing
  lobby rather than replacing it. Clarify how a group maps onto the 4-player
  instance cap and the expandable-party raid merge (GDD §5;
  [`behaviors/combat-atb.md`](behaviors/combat-atb.md)).
  - Design: [`proposals/parties-and-guilds.md`](proposals/parties-and-guilds.md)
    Part A — Phase 1 (group ≤4 = one instance) is the first ship; raid groups
    (5–16 via merge) are Phase 2.
- [x] **SOC-3 — Watch a fight you are not in.** A nearby fight could only be JOINED, and
  joining is a commitment: it puts your heroes in the queue, splits the XP and can kill
  them. So the only way to find out whether the party over there was winning was to walk
  into it. `run.watch_battle` / `run.stop_watching` open a read-only feed on the nearest
  fight within `[ai] watch_radius` — deliberately WIDER than `join_radius`, because you can
  see further than you can reach and looking costs nothing. Two sources, one feed: another
  player's battle, or a creature-vs-creature **clash** (`CR-2`).
  - The watcher is enrolled in the `BattleSlot`'s own `spectators` and rides **one audience
    funnel** (`audience_of`), which every battle broadcast asks. That is the whole design:
    a watcher gains each new event type the day it is added rather than the day somebody
    remembers their call site. The gauges used to re-derive the party filter inline — a
    watcher who received everything *except* the thing that moves reads as the fight having
    frozen — so that copy is gone.
  - `fighters_of` stays separate and narrower. A watcher did not flee, did not clear the
    dungeon, and earns no XP or loot; `battle.ended` never reaches them, because it carries
    somebody else's haul. `battle.watch_ended` closes the screen instead, with a reason
    (`finished` / `out_of_range` / `own_battle` / `stopped`).
  - They own no combatant, so `handle_submit` refuses every action they could send on the
    same "Not a combatant." path an impostor's takes — no separate spectator guard to keep
    in sync. A clash's `battle_id` is namespaced `clash:<anchor>` so it cannot collide with
    a real battle, and is anchored on a BODY rather than a clash identity: a clash gains
    and loses members every few seconds, so an id for it would go stale underneath the
    watcher.
  - Client: `[V]` on the overworld (its own key — `[E]` already *joins*, and collapsing the
    two would walk a player who wanted to look into a fight instead), a WATCHING banner
    over the arena, `[V]`/`[Esc]` to look away. Harness: `interact watch` /
    `interact stop_watching`.
- [ ] **SOC-2 — Guild system.** Persistent player organizations: membership +
  roles, a guild identity/tag, and a home in Last City. Later hooks (scope as it
  firms up): shared guild bank/stash (relates to SV-1), guild bounties (EC/economy),
  and a guild line on the Vanguard board
  ([`behaviors/endgame-seasons.md`](behaviors/endgame-seasons.md)). New persistent
  models + HTTP; fold into CANON when the design hardens.
  - Design: [`proposals/parties-and-guilds.md`](proposals/parties-and-guilds.md)
    Parts B–D — the Charterhouse (registration), ranks/permissions, guild vault +
    immutable audit log, composed-heraldry flags, and guild chat.

---

## Epic UX — Universal interface (town nav & accessibility)

Small but high-leverage interface work — the parts that must work for **everyone,
regardless of party**. Note the deliberate split from classes: **map/threat
awareness *in the maze* is a class perk (CL-2), not universal UI.** These items are
only the things that can't be class-gated.


- [x] **UX-7 — The tally says what the fight was worth, and why.** The level-gap XP
  scaling was already correct and completely invisible, and `battle.ended` reported the
  encounter's RAW pool — before the split across standing heroes and before the gap — so
  the number on screen was one nobody received.
  - *Shipped:* the award now reports what was banked, with `base_xp` and named signed
    percentages beside it: OUTMATCHED / OUTGROWN for the level axis, plus FLAWLESS (not a
    point of party HP lost) and OUTNUMBERED. Both new bonuses are `[TUNABLE]` and held by
    test below the punch-up ceiling — a flawless win is usually a fight you had already
    outgrown, and a bonus for it that out-earned depth would pay you to farm the shallows.

- [x] **UX-8 — The avatar rubber-bands while the world moves cleanly.** The local player
  is the only entity that EXTRAPOLATES; everything else renders a tick behind, interpolated
  between two received samples. Its velocity was a difference of two snapshot positions
  over the gap between two RECEIPTS, so jitter landed straight on the extrapolated target
  — and a player who let go of the key kept that velocity for the whole clamp window and
  glided a stride past themselves before being yanked back.
  - *Shipped:* the direction comes from `Steer` (exact, and zero the instant the key is
    released) and only the magnitude is measured, smoothed by an EMA over a clamped dt. It
    decays to nothing within two ticks when the walk is blocked, so the avatar no longer
    extrapolates into a tree and gets snapped out of it.

- [x] **UX-9 — A hero you can recognise in the arena, and every hero that acts animates.**
  Your own party is locked facing the monsters and the battle camera sits behind it, so
  the world→screen lookup resolved to `north` and every hero rendered as the back of its
  sprite. Separately, `auto_fire_queued` cleared a hero's ready/queued flags whether or
  not `fire_order` built anything — and it builds nothing for an aimed order with no live
  target — so that hero never swung while everyone beside it landed a blow.
  - *Shipped:* `CharSprite::view_dir` overrides the pose in screen space to a front
    three-quarter angled inward, separately from `facing` so the lunge and recoil still
    aim at the defender. An unaimable order is HELD rather than spent, and
    `drive_battle_action_clips` spends only the clips it actually played.

- [x] **UX-10 — A stone town that stays stone, lit after dark.** The ground shader has no
  world region to ask inside Last City, so it fell through to forest grass: the hub was a
  meadow with one cobbled square in it, derived from a table a Meld repaints.
  - *Shipped:* the dry shelf is paved as static geometry (a grid, not a slab — the shelf
    ramps to the waterline) with two gardens cut out of it and the strand left bare; the
    fountain joins the district anchors in the one soft-collide list; and the townsfolk,
    the city avatar and the monoliths all light at night off `illuminate_players` and the
    same `Sky`, which they simply were not carrying.

- [x] **UX-11 — The party faces the fight square-on.** Reported from play as *"I don't
  know why the characters are 3/4 turning towards the enemies… should just have them face
  straight ahead"*. `#382` posed each hero a notch inward (3/5, north-east / north-west) to
  trade squareness for legibility — from dead behind a Hunter and an Explorer are two dark
  silhouettes, and the battle screen is where telling them apart decides what you press.
  Played, it read as the party twisting away from the creature it was fighting: the row
  stopped looking like a LINE, which costs more than the silhouettes buy.
  - *Shipped:* no pose override at all. A battle hero is already LOCKED facing the fight,
    and the world→screen lookup resolves that to its own back — so the world facing is the
    only statement of the rule, and it holds on every edge at once. The retired override
    was picked off `root.x`, a SOUTH-edge idea, so a joined ally on the west or east edge
    got a pose chosen for somebody else's line; its test only ever asked about the south
    and agreed. `every_party_edge_is_drawn_looking_at_the_fight` asks the mapping instead.
    Hero 1 still faces the camera while it awaits your order (`face_cam`, unchanged).

- [x] **UX-12 — The anvil is clickable, and the bench is a row per service.** Reported
  from play as *"I can't actually click on anything at the Forge & Alembic counter"*.
  `craft_view` draws its recipe book and then pushes the anvil and the bench as rows
  *past* the end of it, while `commit_counter_pick` resolved a picked row by looking its
  index up in `craft.recipes` — so every one of those rows picked, raised a Confirm
  button, found nothing, and silently cleared the pick. `[F] forge from <stock>` is the
  row that earns the **Smithwright** (`CL-1`'s `GearForged` milestone), so an unlock was
  keyboard-only and looked like a dead button. The bench was worse: one line advertising
  four keys, pasted in from `bench_line`, which is the FIELD forge's status strip — where
  there are no rows to tap.
  - *Shipped:* a row NAMES its own action (`CounterRow::action`) and the counter's commit
    arm resolves it by name, so a tier that hides `[P] repair` cannot shift what a click
    on the row above it means — the index arithmetic is never reproduced. `[S]`, `[C]`
    and the bench cursor are **switches** (`instant`): they spend nothing and another
    press undoes them, so they act on the press rather than asking for a confirm, while
    everything that spends keeps it. The bench is now a row per service — the piece, then
    `[R] reroll` and `[P] repair` when the tier can take them — so repair and reroll are
    tappable for the first time. `run_craft_action` is the ONE implementation, reached by
    the key and by the button; the keyboard arms of `city_input` were it, which is why the
    two halves could disagree about what exists at all.
    `every_actionable_row_at_the_forge_names_its_own_action` holds the invariant.
  - *And it took a rule down to one copy on the way out.* `bench_line` had exactly one
    caller, so replacing it left a dead function — and that was the tell: which services
    a tier can take was written THREE times (that strip, the new rows, and the overworld
    station, which builds its own line and had the rule inline). `bench_services` is the
    one answer both surfaces ask, so a tier added to `Insurance` cannot reach the city
    bench and miss the field forge.
  - *Still keyboard-shaped:* the Forge's three nav chips ("Recipes", "Anvil", "Bench") are
    legends rather than tabs — all three sections are in `main` at once — and
    `counter_click`'s nav arm is gated on `city.shop_open`, so pressing one does nothing.

- [x] **UX-13 — The fight says who goes next, the menu only asks when somebody is
  waiting, and auto-battle is everyone's.** An ATB fight's whole shape is *everybody
  charges at once*, and none of it was on screen: the only gauges drawn were the four
  hero bars along the bottom edge and — for a party whose Hunter had bought the TOP rung
  of Predator's Eye — a 5px bar under each foe's HP. Meanwhile the command window was up
  for the entire fight (`pick_active` fell back to "any un-ordered live hero"), so the one
  thing it has to say — *somebody is waiting on you* — was never news; and the auto-battle
  toggle was gated on an Phoenix Guard standing in the line, which hid a comfort control
  behind one class.
  - *Shipped:* a **charging line** across the top of the arena
    ([`turn_order.rs`](../client/crates/meld-client/src/turn_order.rs)). Every combatant
    rides one shared track as its own south-facing sprite — the SAME art the arena spawns,
    resolved the same way — sliding left to right with its gauge and dragging a sparkling
    charge line behind it; foes take the lane above the rail and your party the lane below.
    At the GO end the icon **bounces and glows** until the turn is spent. It rebuilds only
    when the CAST changes and eases between the server's ten gauge updates a second, so the
    motion is a slide rather than a tick.
  - *The command menu is an EVENT now.* `pick_active` returns a hero only when that hero's
    gauge is full and it has no order locked in, so the panel appears when a turn comes up
    and goes away when it is spent. One predicate (`commandable`) answers for the panel,
    TAB, the number keys and a tap on a party cell, so none of them can offer a hero the
    panel would then refuse to draw.
  - ⚠️ *And `ready` had to stop being a latch.* It was set by `battle.turn_ready` and
    cleared only when this client fired something — but a turn can end with no message to
    this client at all (the 15 s auto-defend, a paralysis, a frenzy). Latched, that left a
    hero permanently "ready", which was harmless while the panel was always up and would
    now leave it up forever offering orders the server refuses. It is re-derived from every
    `gauge_update` instead, with a hero mid-round-trip held in `acting` so the panel does
    not flicker back over a hero that is already swinging.
  - *Auto-battle is universal.* No class gate, and no fight in which the toggle, its
    keyboard hint and its tile are simply absent. It queues exactly the orders a player
    could queue by hand, at the speed the ATB already allows — a comfort control, not a
    power.
  - ⚠️ *Not verified by screenshot.* The box's display was asleep for the whole session
    (`Monitor removed` → Bevy closes the window → every capture is black), so the geometry
    is held by unit test (`turn_order`'s five) rather than by a frame. Worth one capture
    next time somebody is at the machine.

- [x] **UX-14 — Defend buys tempo as well as skin.** Halving one incoming blow is a trade
  a player makes only when the alternative is dying, so Defend was the row nobody pressed:
  it spent a turn and bought nothing you could see afterwards.
  - *Shipped:* a guard leaves the fighter **BRACED** — its gauge fills at `[battle]
    defend_haste_mult` from the moment it defends until its own next turn, so guarding is
    also how you come back round sooner. It is a RATE, like every other gauge modifier in
    this engine, so it can no more lock a gauge than a slow can; it multiplies alongside a
    haste rather than replacing it, because the two are bought separately. Cleared in
    `reset_gauge` — the one place every resolved turn passes through — rather than by each
    resolver remembering to, and it rides the wire as `braced` so the party HUD draws it.
    The 15-second auto-defend braces too: a hero that ran out of clock at least gets the
    tempo back.

- [x] **UX-15 — A good blow staggers, five in a row blaze ahead, and a guard can answer.**
  Hitting a creature's weakness was worth a damage multiplier and nothing else, so "what is
  this thing made of" was an arithmetic question rather than a tempo one, and Defend bought
  half a blow and a faster gauge but never anything you could *do*.
  - ⚠️ *The flinch became TWO effects, and crits learned to fire from spells.* A **critical
    hit** (from a weapon or, now, any ability) knocks its target BACKWARDS down the turn
    order; a blow that finds what it is **weak to** freezes the gauge where it is without
    taking anything away. Knocked back versus held still is the read, and a recoil that
    reaches the start of the track leaves the target **staggered** — the flag the engine
    already had, so "down means open" applies however it got there. Crits are rolled in
    `apply_ability_damage` now, the one funnel every ability's damage passes through: they
    used to exist only inside `resolve_attack`, so the whole caster half of the game could
    not land one.
  - *And the bar draws each one as what it IS.* A pinned fighter is pressed against a little
    wall standing across its lane, lit where its icon touches; a staggered one has purple
    neon raining down on it, dark at each line's edge and light at its core, shoving the body
    into the floor of its lane; and a recoiled one is punched by a grey ball thrown in from
    the right that stops dead on contact and follows through. All three from one `UiMaterial`
    with a `kind`. ⚠️ A coloured ring was the first cut for the first two — the best a rounded
    rectangle can do, and it looked it — and the punch's **hitstop** lives in Rust so it can
    be tested, because a blow at a constant speed reads as something passing by.
  - *Shipped, all three through ONE funnel* (`Battle::answer_the_blow`, called from
    `stamped`, which every resolution already passes through): a **FLINCH** takes
    `[battle] flinch_gauge_loss` off anything hit where it is weak or crit; a **CATCH-UP**
    fills the striker's gauge after `surge_streak` (5) consecutive good resolutions; and a
    **COUNTER** lets a braced fighter answer the first blow that lands on it.
  - ⚠️ *The flinch has its own guard, and that is the whole safety argument.* Gauge denial
    here composed into a 464-hero-turn lock once; a small frequent knock is that same bug
    from the other side, so `flinch_guard_ticks` bounds four heroes branded into one
    weakness to one flinch per window. It arms no rebuke and no `staggered` (a knock is a
    turn taken by an ability that spent its own; a flinch is the consequence of a good hit,
    and a rebuke on each would make a boss's rarest ability its most common), and it can
    never take a turn that has already arrived.
  - *The counter rides **Wll**, against the obvious reading of Dex*: the classes that press
    Defend are the dense ones, and a Dex riposte would hand the best counters to the Shifter,
    which never guards. It is the mirror of Mnd buying `ward` as well as spell power — Wll
    bought HP and armour and nothing you could DO. One per guard, so it cannot scale with
    the size of the pack hitting you.

- [x] **UX-16 — Everyone stops starting at the same point, and the held beat says what it
  is.** Reported from play as *"it appears everyone starts at the same point"* and *"the
  whole screen is frozen and then it suddenly flickers and starts"*. Both were real and
  both were measured before they were touched.
  - *The opening:* `Rolled` already spread properly, but `Surprise` and `Ambush` set every
    fighter on the favoured side to exactly 1.0 and every other to exactly 0.0 — and those
    two are most of the fights a player walks into, since `approach_of` answers one or the
    other whenever somebody is struck from behind. Each side now rolls and is RANKED within
    itself across `[battle] opening_spread`. Who moves first is untouched by construction,
    and the best roll on the favoured side still lands on exactly a full gauge, so a
    surprise still hands you a turn *now* — which for a lone hero is the whole reward for
    having spent a pin to get it.
  - *The beat:* `open_grace_ms` holds the arena still for two seconds and the ordinary
    opening drew no card, so a deliberate pause was indistinguishable from a hang. A
    **FIGHT!** card fills it, in ordinary title gold rather than the alarm colours the two
    openings that cost or bought you a round wear.
  - *And the bar grew more rails:* **four at most, ever** — what you are fighting, your own
    party, everybody else's heroes (all of them on ONE line; a merge fields sixteen across
    four parties and a rail each would be a stave), and anyone **charging faster than they
    should be**: braced, hastened, or fresh off a catch-up. The lane says SPEED, the colour
    says SIDE, and the ally rail only exists in co-op, so a solo dive draws three.
  - *A fast fighter BURNS,* and it is a shader: `turn_fire.wgsl`, a `UiMaterial` with an
    additive blend. A tongue of flame with a white-hot core on the sprite, licking back down
    that fighter's own charge line in that line's colour. ⚠️ **Four `Node`-built cuts were
    made and thrown away first** — a bolt as bridging segments (a torn ribbon), a bolt as
    runs plus joints (a square wave), a comet as stacked lozenges (a smudge) and forty ember
    particles (a row of dots). A UI node is an alpha-blended rounded rectangle, and fire
    needs a colour that ramps and light that adds; only a material does both. It also
    replaced ~47 CPU-moved nodes per fast fighter with one quad.
  - ⚠️ *Three things the tests could not have found, all caught by finally LOOKING:* every
    fighter at a full gauge drew on the same pixel (two ready heroes rendered as one icon —
    on the bar whose whole point is that a turn arriving does not stop anybody else's); the
    per-lane rails drew four empty lines behind the filled ones; and in co-op the bar and
    the ally strip drew straight through each other. `make check` was green for all three.

- [x] **UX-17 — Every chip lights under the cursor, and a control that cannot act says
  so.** Reported from play as *"I can't use the forge or anything"* — while the clicks were
  landing. Hover had been solved five times privately (the Equip tab's gear rows, its
  categories, the unequip and back rows, the party screen's formation toggle) and the whole
  of Last City was not one of the five, so every town counter — the Forge, the Apothecary,
  the Broker, the Bounty Board, the Vanguard Wall — repainted **nothing** under the cursor.
  The one signal a mouse user has that a thing is pressable was absent from every menu in
  the city, and `UX-12`'s counters read exactly as dead as the status line they replaced.
  - *Shipped:* `glass::ChipBase` is the fill a chip repaints back to, carried by the chip
    itself and set by `chip` / `chip_sized` / `row_chip` / `inset`, with ONE
    `repaint_hovered_chips` registered ungated on `Update`. A chip cannot now be spawned
    without hover, so a new panel gets it the day it is written rather than the day
    somebody remembers — the `audience_of` / `blocking_field` argument, one screen over.
    A third state came with it (`CHIP_PRESS`): rest, hover and *held* were two states
    doing three jobs, so a click looked identical to merely arriving. The five private
    implementations are deleted, which also fixed a worn gear chip hovering gold and
    coming back **transparent** — each of them had its own idea of the rest colour, and
    `GearButton::worn` existed only to feed that guess.
  - *And greying is the other half.* The anvil's `[F] forge from nothing refined` was
    `enabled` unconditionally, so a fresh account got a bright row and a live **Forge**
    button and learned it could not work by pressing it; same for `[R] reroll` with no
    refined stock, and for a quench armed with no trophy. All three are dim and labelled
    `(short)` now, with the fix named in the detail column — the rule the shelf has had
    since `EC-2`. Still PICKABLE while dim, deliberately: a row you cannot act on is a row
    you are still allowed to read, and only the commit stands down.
  - *And it closed the dead chips `UX-12` shipped knowing about.* Every nav entry was
    spawned as a `Button` while `counter_click`'s nav arm was gated on `city.shop_open`,
    so the Forge's three column headings, the Wall's season and — worse — the Bounty
    Board's own **Hunts / Bounties** pair were pressable and inert. Survivable while
    nothing lit; a chip that lights and does nothing is a worse lie than a label. A tab
    NAMES its action (`CounterTab`) exactly as a row does and the handler resolves it by
    name, legends draw as text, and the tabs are built ABOVE the empty/loading early
    returns — the hunts side previously showed no Bounties chip at all, so **the Den was
    reachable only by knowing `[B]`**, a key printed in the footer of the side you were
    already on. `every_nav_chip_either_turns_the_counter_around_or_is_not_a_chip` holds
    both halves, since an action nothing handles is as dead as no action at all.

- [x] **UX-18 — The turn track tells the truth: a tell that lapses stops showing, a
  stagger costs a turn, and the catch-up runs rather than teleports.** Reported from play
  as four separate complaints that turned out to be three mechanics and one stale tell.
  - *A tell that outlives its effect is a lie.* Lapsed `timed_statuses` were swept only as
    a fighter took **its own turn**, so every timed tell rode the wire from the tick it
    expired until that body next acted — for a slow creature, seconds. The bar drew the
    little wall holding a gauge that had long since resumed filling, which made `pinned`
    (the one mechanic whose entire job is to be read) say the opposite of what the engine
    was doing. `expire_statuses` is swept for everybody every tick now, ahead of anything
    that reads one, so `hasted`, `marked` and every future timed tell mean *right now*.
  - *And a hold is as long as the blow was heavy.* `pinned_ticks` was flat, so a graze and
    the biggest hit of the fight held a body for exactly as long. It is interpolated across
    the share of the target's OWN max HP the blow took (`pinned_ticks_min`/`_max`) — the
    same argument as every other magnitude that lands on a fighter. The max stays under
    `flinch_guard_ticks`, which is what guarantees a pinned fighter windows in which it
    charges normally.
  - *A stagger costs a WHOLE TURN.* A recoil that bottoms the gauge out has nothing left to
    take, so the overflow is paid in TIME: held at zero for exactly the charge it would have
    made (`stagger_turn_fraction`), icon parked at the left of the track for the whole of
    it. It cannot chain into the unbounded lock `flinch_guard_ticks` exists to prevent,
    because a second recoil finds an empty gauge and takes nothing — bounded by arithmetic
    rather than by a guard.
  - *The catch-up sprints; it does not teleport.* `surge_gauge = 1.0` moved the icon from
    wherever it stood to the GO end inside one frame, which reads as the bar having broken
    rather than as a reward — reported as characters getting stuck at the end of the track.
    It is `surge_haste_mult` now, a rate until that fighter's own next turn, and the bar's
    fast lane already draws a fighter moving quicker than it should be.
  - *Every condition at once.* The floating badges CYCLED one at a time on a 1.5 s timer, so
    a body carrying two looked exactly like a body carrying one — a target blazed and then
    misdirected read as only misdirected, which is precisely the pair a player sets up on
    purpose and then has to verify. All of them draw, in a row centred on the sprite.
  - *And the description follows the mouse.* The command panel already drew the registry's
    prose and the server's magnitudes for whichever row `menu.cursor` was on — and the
    cursor moved only with the arrow keys, so a player reading the menu with a mouse got the
    description of a row their pointer was nowhere near. Hovering moves the SAME cursor, so
    the highlight, the tooltip and [Enter] cannot disagree about which row is being asked
    about.
  - *A broken piece is dim and says why.* The server has always refused one; the equip
    picker drew it bright, gold and pressable, so the only way to learn it could not be worn
    was to click it and watch nothing happen — `UX-17`'s anvil, one screen over. Answered
    ahead of the class rules, because brokenness is a fact about the PIECE and it is the one
    refusal there that the player can act on.
  - *Two rows retuned with it:* Misdirection deals ordinary damage (1.1x → 1.0) and steals a
    tenth of the gauge rather than half — what the row buys is `distracted`, and paying it a
    damage multiplier on top made the control button also the best attack. Snare likewise
    drops to a tenth, and gains what it was named for: `snared`, a drag counted in the
    target's OWN turns (`explorer_snare_turns`) rather than to a tick deadline, because
    creature `speed_stat` is fixed while a hero's climbs with Dex.

- [x] **GR-10 — Gear you can see, change in the field, and buy for a class you have
  earned.** Six complaints from play that are one story: the equipment system is reachable
  only by knowing where to look, and half of what it offers does nothing when pressed.
  - *A Vault equip never reached a dive already under way.* The loop refreshes
    `gear_bonuses` from `pending_gear_load`, and that queue was pushed to in exactly two
    places — a player connecting and a run forming. Every Vault write lives on the HTTP
    side, which had no way to reach the loop at all, so equipping a piece while standing in
    the maze wrote Postgres, re-rendered the row as worn, and changed nothing about the hero
    holding it until the next dive. `meld_api::GearDirty` is the note HTTP leaves and the
    loop collects — the mirror of `WorldBoard`, and a handoff rather than a query for the
    same reason: the loop must never wait on a web request. Equip, unequip, equip-best and
    **repair** all leave it; a piece mended off zero starts contributing again exactly as an
    equip does.
  - *Equipment had no screen of its own.* A hero's kit was reachable three columns deep,
    under *Party → that hero → Equipment*, which answers "what is this hero wearing" and
    cannot answer "what do I own" — so a player who has just picked a sword up has no screen
    that will admit it exists until they guess which of four heroes to open. The menu has an
    **Equipment** section now, listing every piece from both sources with its durability, its
    source and who is wearing it. Deliberately reading-only: putting something on needs a
    hero's class and a hero's slot, so it stays where the hero is.
  - *A broken piece looked exactly like a wearable one.* The server has always refused one;
    the picker drew it bright, gold and pressable. It is dim and says why, ahead of the class
    rules — brokenness is a fact about the PIECE, so it holds even where the class rules give
    up, and it is the one refusal there the player can act on.
  - *"Equip best" gave no sign it had fired.* Dressing a hero is a round-trip, and its most
    common outcome — *nothing spare beats what this hero already wears* — changes nothing on
    screen. The press now answers immediately and locally, and the server's own words
    overwrite it; the panel's notice line also FADES (it was drawn on `!is_empty()`, so a
    message from minutes ago sat under the button and every press looked like the last one).
  - *Repair had no screen and no way to choose.* The smith's bench held ONE piece at a time,
    cycled with left/right, mended by `[P]` — a key printed on the side you were already on.
    The Forge has two sides now, **Workshop** and **Repair**, and the repair side lists every
    mendable piece with its durability, worst first, because the list exists to be triaged.
    Picked-then-confirmed like every other row that spends chits, since a repair's cost
    scales with the points missing and that is exactly the number the detail column shows.
  - *The Requisition stocked only the classes you were already fielding*, which is the
    `AD-7` trap — offering the answer to somebody who no longer needs it — for the one
    counter whose job is getting a player who died with nothing back out of the gate. It
    stocks every class the ACCOUNT has earned now, through `unlocks::classes_owned` so it
    and the party builder cannot disagree about which classes exist. Each row says **who can
    use it** (with one shelf per class, the class is the only thing separating two otherwise
    identical rows), the shelf is no longer truncated to four, and a purchase **equips in one
    step** when a hero of that class is on the roster — through `set_equipped`, so every
    legality rule still applies and a refusal leaves the piece in the Vault rather than
    lying about having dressed anybody.

- [x] **UX-19 — Town scrolls, the camera arrives the same way twice, and the gate says
  where your kit is.** Three reports about the hub that are three different things.
  - *No menu in town could be scrolled, and it is not a town bug.* `Overflow::scroll_y()`
    only CLIPS — Bevy repositions a node's children by its `ScrollPosition` and **nothing
    anywhere in this client ever wrote one**, a gap `tutorial_predive` had already written
    down and worked around rather than closed. Every long list in the game was cut off at
    the panel's edge with no way to reach the rest. `glass::scroll_hovered` is ONE ungated
    system for every scrollable node, exactly as `repaint_hovered_chips` is one for every
    chip — a node that can scroll gets scrolling the day it is spawned rather than the day
    somebody wires it per screen. It hit-tests the cursor itself rather than going through
    `Interaction`, which exists only on `Button`s; **innermost wins**, since columns nest and
    scrolling the outer one moves the thing the player is not looking at.
  - *The camera arrived at a different angle every time.* The city and the overworld share
    ONE `hd2d::Look` and the overworld lets the player drag it, so you walked into town at
    whatever angle you left the maze at — and `city_move` takes its basis from `cam_yaw`, so
    WASD pointed somewhere different too. The town is an AUTHORED space, so arriving at it
    looks the same every time now (`city_frame_camera`); turning the camera while you are
    there is still yours. ⚠️ The framing is CAPTURED on first sight rather than hardcoded, so
    a `LOOK_FILE` survey camera still wins — a constant would have silently overridden every
    `MELD_CITY` screenshot, which is the whole reason that file exists.
  - *Nothing told you where to check your kit before diving.* The party-and-gear screen is
    `[V]` from anywhere in town — a key you have to already know — and standing at the gate
    about to leave is exactly the moment you want it and the one place that never mentioned
    it. The Threshold names it now, and its purpose line says what the room is for.

- [x] **PG-4 — A hero the party grows into starts where the dive started.** Reported from
  play as levelling up on the field and then gaining another level after the first fight —
  and it is a real double-grant, not a card arriving late. `PlayerRun`'s per-hero vectors
  (`hero_levels` / `hero_xp`) are grown LAZILY, seeded from `run_level`, and `run_level` is
  `max(hero_levels)`: it climbs the moment ANY hero advances. A Mote is drunk by one hero
  and grows the vectors to just that slot, so the first fight that grows them the rest of
  the way created every remaining hero at the party's BEST level, having fought nothing.
  `PlayerRun::start_level` holds the level the dive began at and is what a hero who has
  earned nothing is now worth; the two answers only ever agreed until the first level-up,
  which is exactly why one of them had to be written down.

- [x] **UX-20 — The fight reads on the bodies fighting it: health at the feet, orders around
  the hero.** The battle screen answered every question somewhere other than where it was
  asked. "How is the Knight doing" meant looking away from the Knight — down to a row of hero
  cells along the bottom edge, or up at a plate floating over a creature — and a party of four
  against a pack of five put **nine** readouts around the edges of a fight happening in the
  middle. The orders were the same mistake: a glass panel in the centre of the arena, a long
  way from the body it was about to act with, covering the fight while you read it.
  - *Health is a RING on the ground at the feet* ([`battle_rings.rs`](../client/crates/meld-client/src/battle_rings.rs),
    `feet_ring.wgsl`), read as **liquid**: a green pool, the red bed a hit opens under it, and
    a dark vessel holding both, with gradients between the three rather than cuts. It lies on
    the GROUND, so it foreshortens with the scene instead of floating in front of it, and it
    costs no screen real estate at all. **Green is life and red is what life cost** — which
    side a body is on moved to the ring's outer hairline, because the body standing inside the
    ring answers that already.
  - *The pool is centred on the FRONT and empties toward the back.* A clock-style bar starting
    at the front puts the empty half exactly where the player is looking and where the number
    is written; draining symmetrically keeps the arc nearest the camera — the one never behind
    the body — full until the fighter is nearly gone.
  - *And the number is written INSIDE the stroke, along its curve.* Per glyph, placed by
    projecting the ring's own circle and turned to the tangent under it, so the digits are part
    of the bar describing them rather than a second object to read. The rotation is taken from
    the projection and never from the angle: the ring is an ELLIPSE on screen, so the tangent
    at an angle is not that angle, and computing it by hand lays the number flat at the front
    and leans it the wrong way at the sides.
  - *The bed HOLDS before it closes.* Without the hold a blow worth a fifth of a bar shows for
    about a third of a second, on a ring the eye has not reached yet — measured, most captures
    missed it outright, and so would a player who was watching the creature. Held, the ring
    slides from green to red and then drains.
  - *Orders are a WHEEL around the acting hero* ([`battle_radial.rs`](../client/crates/meld-client/src/battle_radial.rs)
    + `command_wheel.wgsl`): a ring of wedges lying on the ground with the body standing in it,
    Attack on the arc nearest the camera and the rest round the rim. Five pills floating near a
    hero are five things that happen to be nearby; a divided ring is ONE thing that belongs to
    it. UI cannot draw a wedge — a `Node` is an alpha-blended rounded rectangle — so the ring is
    a ground material and each label is UI text projected onto its own wedge, the same split
    the health ring's curved digits use.
  - ⚠️ *The wheel sits BEHIND the body by half its own radius.* The party stands 20-110px from
    the bottom edge of the frame and a ground wheel has a front, so centred on the feet its
    near wedge lands ~115px BELOW them and runs off the screen — and at a token set-back it
    lands on the health ring's own HP digits instead, which want the same arc of the same body.
  - ⚠️ *It is concentric OUTSIDE the health ring, which the reference art is not* — there the
    health arcs are the wheel's own rim. Nesting it that way is not merely tight, it is
    impossible at this camera: the health band's inner wall is 0.567 world units out, which
    caps an inner wheel at about 73px of screen radius for five words.
  - ⚠️ *And the arrows stopped being a cross.* The d-pad mapped `ArrowDown` to FLEE and
    `ArrowRight` to DEFEND, which is the hazard `swallow_the_key_you_walked_in_on` exists to
    catch: walk into a creature holding south and the fight ended before you had looked at it.
    ←/→ run the cursor round the wheel and Enter picks — it WRAPS, because a wheel has no ends
    and a cursor that stopped at one would invent a seam the player cannot see — and Flee is
    off the arrows altogether, which retires the worst reading of that hazard rather than
    guarding it twice. Every wedge carries its own letter key, so no direct press is hidden.
  - *The ring follows the body.* The lunge, the recoil and the shake are written onto the
    sprite BILLBOARD, and the ring is that billboard's SIBLING — so a hero stepped forward to
    swing and left its health bar standing behind it. `ring_follows_body` copies the sprite's
    own horizontal offset rather than re-deriving the motion, and the curved digits and the
    wheel both anchor on the RING, so all three travel together.
  - *Barrier, danger and impact are drawn on the ring itself.* Temp HP is a steel-blue lining
    on the inner wall (it is a shell in front of health, so it belongs on the health readout and
    inside the stroke, which is what a blow meets first); under a third of a bar the pool boils
    and embers, agitating the liquid rather than recolouring it, since green still means life
    at one hit point; and a blow sends a narrow bright line across the stroke. Each of the three
    is a state the body is in, and none of them repeats what the turn bar already says.
  - *And the hero's NAME goes inside the circle*, in its own side's colour — which is the one
    fact the liquid gave up when green became life, restored in the one piece of ground in the
    arena that belongs to exactly one fighter and has nothing else drawn on it.
  - *The bottom party HUD is gone with the thing it duplicated*, and the auto-battle toggle
    moved to its own corner: it is a decision about the whole FIGHT, and it used to live in a
    panel that only exists while one particular hero is being asked for an order — so it
    blinked out exactly when a player reaches for it.
  - `MELD_BATTLE=1` drains and refills a hero on a loop (`mock_ring_liquid`), for the same
    reason `MELD_FX` tours the casts: the two things the ring exists to show are the two a
    still frame cannot otherwise contain.

- [x] **CN-9 — The opening beat says who everybody is.** Reported from play as the first
  couple of seconds of a fight showing nothing but Explorer sprites — and *a couple of
  seconds* is `[battle] open_grace_ms` exactly, which is the whole tell.
  - The server broadcasts a `battle.gauge_update` every tick whether or not the engine
    returned any events, and that message serializes `Battle::gauge_views`, which reads each
    fighter's `statuses_cache`. The refresh that fills that cache sat at the END of `tick`,
    past the grace's early return — so for the entire opening beat the cache stayed the
    **empty vector every `Fighter` is born with**.
  - **An empty status list is not "no news" on the far side.** The client assigns it
    wholesale (`c.statuses = statuses`), so every combatant lost its `class:`, its
    `row:back`, its barrier, its pack role and its attributes at once. `spawn_hero_actor`
    falls back to the default class when `class:` is absent, so the arena opened as a line
    of Explorers and corrected itself the instant the grace ended and real statuses flowed.
  - `refresh_all_wire_statuses` is called on **every** path out of `tick` now. The
    per-fighter signature check makes it a no-op unless something moved, which is what makes
    it safe to call on a path where by definition nothing has.
  - ⚠️ The regression test asserts the PAYLOAD a session would receive during the grace
    rather than the engine's own struct — the same reason `the_blow_tells_the_client_what_it
    _was_made_of` does. Without the fix it fails with `[]`, which is the bug stated exactly.

- [x] **UX-21 — The wheel is the ring: tiles in the circle, a meter that rolls, and waves that
  run the way the level is going.** `UX-20` shipped the wheel as five plates floating near the
  hero rather than as the ring's own faces, the push-out was invisible behind a set-back that
  put the hero at the front edge of its own menu, and the "liquid" was an ambient swell that
  read as a bar refusing to hold still. All three came back from play as not landing.
  - *A tile IS a wedge.* The wedge is the button's face — the UI carries only an icon, a word
    and a hit box, and both the cursor and the hover are drawn by `command_wheel.wgsl`. A
    rectangle lit on top of a sector is what made the tiles read as plates parked near a hero.
  - *The wheel is centred on the body, and the CAMERA paid for it.* Setting it back kept the
    near wedge on screen and cost the only thing the shape is for. `battle_camera` aims nearer
    the party (`z = 0.4`, was `-1.6`), which lifts the formation off the bottom edge — the fix
    that does not deform the thing being drawn. Its inner wall also has to clear the health
    band's outer one, or the wheel is drawn over the bar it grew out of.
  - *The menu is laid out on the ARENA.* Enemies are north of every hero and the way out is
    south, so **Flee takes the south wedge**, **Attack and Skill the two facing the enemy
    line**, and **Item and Defend the flanks** — both are things you do to yourself and neither
    has a direction. Asserted by BEARING rather than by array index.
  - *The meter ROLLS* (EarthBound's): the shown level counts toward the real one and the digits
    read the shown level, so the number and the liquid cannot disagree about how far through a
    hit they are. A second blow part-way through only moves the target, so the roll carries on
    from where it had got to rather than restarting.
  - *And the waves run the way the level is going, only while it is going.* The ripple's
    amplitude IS the flow, so a settled bar is flat; its phase runs in the axis the pool drains
    along, so a crest travels toward the empty end while draining and back toward full while
    filling. The ambient swell it replaces is deleted, with the reason recorded in the shader.
  - ⚠️ *One bug worth the note:* the hover uniform was added AFTER `tint` in the Rust and
    BEFORE it in the WGSL. `AsBindGroup` packs one `#[uniform(100)]` struct in DECLARATION
    order, so the shader read one member's bytes as another's — a wedge in completely the wrong
    colour, no error anywhere. The field order of that struct is an ABI.

- [x] **CL-4 — Regen belongs to the mender, and an aura wears the pose of the body under
  it.** Two reports, one shape: a thing that is supposed to belong to one class or one body
  leaking onto everything around it.
  - *Everyone started the fight with regen whenever a Resonant was in the party.* The
    "Blood and Balm" SYNERGY (Resonant + Hunter) granted `PartyRegen` to **every** hero at
    the bell — which is why it read as *occasional*: it fired only when a Hunter happened to
    stand beside her. That undid three rules at once: the Resonant is the only class with an
    innate regen, deepening it (`mender_regen`) is the only twist nobody else can spend, and
    its walking regen out on the overworld already tends only Resonants. The effect is
    `MenderRegen` now and lands on Resonants alone — the pairing deepens the mender rather
    than handing her row to people who did not train for it.
  - ⚠️ **The overworld half was already correct and must stay as it is.** `pour_regen` takes
    the Resonant-only slot list for the walking regen; the second, party-wide call is the
    KEEPER's alembic field, which is deliberately everyone's because a field is a PLACE you
    choose to stand.
  - *An aura faced the camera while the body faced away.* A condition rim is a tinted COPY
    of the sprite, and its texture was cloned once when the condition landed — so it froze
    on whichever frame the body was on and never turned again. The body kept walking and
    turning underneath a silhouette that did not.
  - The rim's material is handed to `CharSprite::rim` and written by `hd2d::animate_chars`
    **in the same breath as the base frame**, exactly as `emissive_texture` is. Mirroring it
    from the system that owns the rim instead is a system in a different tuple with no
    ordering against the animator — which is the judder that note already records. Its
    staleness is checked on the rim's OWN material, because a rim spawned mid-walk starts on
    a stale pose while the body's material is already correct.

- [x] **UX-22 — A felled creature comes apart.** A body that simply stops being drawn is
  the one moment in a fight with no feedback at all: the thing you have been hitting is
  replaced by nothing between two frames, and the KO! number is the only evidence it was
  ever there.
  - GPU particles (`bevy_hanabi`), which is the **fourth** VFX tier and the only one that
    is not a quad — a pack of five going down at once costs a handful of draw calls rather
    than hundreds of entities. Motes start scattered through the body's own volume, are
    thrown outward and a little up, then fall under gravity with drag, shrinking and fading.
  - **ONE asset for every death, tinted per burst** through a hanabi *property* read off
    the body's own `SpriteQuad::base`. The same argument the impact shader makes for its
    `kind` uniform: an `EffectAsset` per creature kind is a pipeline per creature kind,
    compiled the first time each one dies — a hitch mid-fight, once per species, forever.
  - ⚠️ **Enemies only.** A hero going down is somebody you are about to raise, and showering
    your own party in ash reads as a loss rather than as the setback it is.
  - ⚠️ **A one-shot effect does not clean itself up.** `SpawnerSettings::once` emits and then
    sits there, so every creature felled in a fight would leave an idle effect entity behind
    for the rest of it — `BattleFxRoot` only collects them when the whole fight ends.
    `DeathBurstTtl` ages each one out at the particle lifetime plus a beat.
  - ⚠️ **`make check` cannot see this one.** It never boots the app, and hanabi builds its
    pipeline at runtime — so the rule that earns a burst is pulled out as `is_enemy_death`
    and tested directly, which is the half a gate *can* hold. The burst itself still needs a
    captured frame.

- [x] **UX-31 — Aiming happens in the arena: the gem is the target picker.**
  - ⚠️ *Renumbered TWICE, and the second time was my own mistake.* `main` landed its own UX-24
    (the Shift's debris) while this was in flight, and UX-25/26 with it — so this moved to
    **UX-27**, which #428 (*Going home is the dissolve*) had taken about an hour earlier. For a
    while `ROADMAP.md` had one ID naming two different pieces of work, which is the one thing a
    stable ID may not do. The older claim keeps the number; this is **UX-31**. The commits and
    the PR title still say UX-24 and UX-27 — the ID moved, the work did not.
  - ⚠️ **The lesson is the renumbering rule, stated properly**: a number is not reserved until
    it is merged, so on rebase read the numbers off `main` *as merged* rather than off the diff
    you were working against — mine were taken from a stale view, which is how the second
    collision happened after the first had already been noticed. Same failure the
    UX-18 → UX-20 → UX-21 shuffle hit.
  - *The Target page is gone.* While an order is in flight every body it can legally land on
    wears a floating gem over its own head, in that order's own colour, and the one under the
    cursor burns brightest and spins. ←/→ walk the line (↑/↓ too, since that page used to be a
    list), Enter commits, clicking a body has always worked. The page it replaces was a column
    of `Bog Stinger  31/48` rows — every fact in it already drawn on the body it belongs to.
  - *Red strikes, blue is a skill, green mends*, from the `INTENT_*` constants the command
    wheel already wears. ⚠️ An order's colour comes from the SIDE it lands on, not its name:
    "a skill is blue" is wrong for the whole mender roster, whose kit is skills aimed at
    allies. `intent_hue` asks `order_side` rather than growing a list of ability keys.
  - *The gem is a mesh again* (`hd2d::diamond_mesh`) — a revert of #83's billboard swap, asked
    for by name. A faceted solid glints as it turns; a flat diamond on a camera-facing quad
    shows the same silhouette from every angle. It is also what lets the tint work.
  - *A hero is a target too*, and the gem **casts its own colour** — its own `PointLight`,
    deliberately not a `NightLamp`, since a readout cannot go out because the sun is up.
  - ⚠️ *Two things only a captured frame could find*: the gem hung at quad height and so
    floated a body-length above big creatures (`hd2d::sprite_head_y` now derives the art's top
    from the same constant that grounds its feet), and a dim gem beside a bright one read as
    "two diamonds going at once" rather than as a cursor among options.
  - *The turn tracker's FAST rail is only drawn while somebody is on it*, like the ally rail.
    Its own comment argued for permanence — an appearing rail resizes the panel mid-read — and
    that cost is still paid; an empty line across nearly every fight was worse.
  - `MELD_AIM=attack|skill|heal` is the fixture, in Update rather than at startup.

- [x] **UX-23 — A felled body leaves, and a blow leaves the mark its weapon makes.**
  - *A felled creature stayed standing for the rest of the fight.* `sync_battle_actors`
    keyed its roster on `(id, class)` with **no HP filter at all**, so every body that ever
    entered the fight kept its actor — `UX-22`'s death burst played over a corpse that never
    left. Dropping the dead outright is the other failure, and the one the burst exists to
    prevent: the body would pop out of existence on the frame it fell. The roster is the
    LIVING plus whatever is still dissolving, and `mark_dying` (ordered before the rebuild)
    is what puts a fallen body in the second group — so the two halves agree by construction.
  - *A body is sucked away rather than switched off*: it collapses inward and lifts as it
    fades, over `DISSOLVE_SECS`, then its actor is despawned. **Heroes too** — a hero falling
    is the same event from the other side, and a party member that simply stopped being drawn
    was the same silent pop. ⚠️ The material has to stop being `AlphaMode::Mask` for the fade
    to exist at all: a cutout ignores alpha until it crosses the threshold and then vanishes
    at once, which is a pop wearing a fade's clothes.
  - *Every unelemental blow drew a PROHIBITION SIGN.* The shader's physical branch was a
    diagonal slash through the middle plus an expanding `shock_ring` — a circle with a line
    through it, the universal "no", on most of the blows in the game. It said *denied* at the
    exact moment something had connected.
  - **The three weapon types now draw three marks**, because a sword, a hammer and a spear
    leave three different ones: a **cut** top-left to bottom-right, thrown off centre so it
    is a stroke rather than a symbol; the **punch** the turn bar already throws at a recoiled
    icon, a solid core with a squeezed compression ring and no cut anywhere; and an
    **open-bottomed chevron** with two trailing lines parallel to its own sides, all three
    from one distance expression so they cannot drift apart. They shared one kind and differed
    only in colour temperature — which is the channel already spent on what was HIT.
  - **And the debris is tinted by lineage** (`HitSparks`, normal and crit). Red for animals,
    green for fungus, from `meld_proto::factions::faction_rgb` — authored, replacing a hash
    of the faction NAME into a hue, which was stable, reproducible and completely arbitrary.
    A player learns "the mushroom thing bursts green" in one fight; nobody learns a hash.
  - ⚠️ A hero gets its own steel rather than the unknown-lineage bone white, which is
    reserved as the tell that a faction is missing from the table.

- [x] **UX-24 — When the land moves, you see it move.** A Shift re-scatters a region's
  props, re-cuts its mountains and takes Force damage off every hero standing in it, and
  the client answered all of that with a banner and a glow on the ground — so the one event
  where the WORLD acts looked like a notification, while a single sword blow throws sparks.
  - The ground throws itself up: `world_fx::ShiftDust`, the same `bevy_hanabi` the death
    burst uses, ~23,000 motes across the view.
  - **IT GOES UP AS WHAT WAS THERE AND COMES DOWN AS WHAT ARRIVES.** The throw carries the
    OUTGOING biome's colour and each mote crosses to the INCOMING one as it falls, so a mire
    becoming desert is green thrown up and sand drifting back — the Shift is a substitution,
    and this is the only place a player can watch it happen. Written in the update pass,
    since a colour that changes over a particle's own life is not a birth-time attribute;
    it replaces `ColorOverLifetimeModifier` rather than sitting beside it, because that
    modifier overwrites what this computes. Colours come from the new authored
    `meld_proto::regions::biome_rgb`, mirroring `factions::faction_rgb`.
  - **A boom, then a float**: heavy drag against light gravity, so the throw is spent at
    once and what is left drifts down slowly enough to watch it change. Big gravity with
    light drag is a fountain, which is the same motion in both directions.
  - ⚠️ **THE FOOTPRINT IS THE CAMERA'S, NOT A DISC.** A disc around the look point covers
    the bottom of the frame and stops short of the horizon, because perspective puts the top
    half of the screen on ground a hundred units further out — reported from play as the
    effect only covering the bottom half. `dust_points` walks the view's own ground wedge
    instead: forward from behind the look point out to the furnished edge, opening sideways
    as it goes.
  - ⚠️ **INTERSECT, NEVER CLAMP.** Clamping every offset that fell outside the region
    stacked them all onto its boundary, drawing the landing as one blob sitting on a circle.
    Candidates outside the region are DROPPED, so you can see the edge of the Shift.
  - ⚠️ **ADDITIVE, the fifth time this trap has been closed** — and the death burst (`UX-22`)
    was carrying it too, shipped unverified: a blended particle quad is an opaque CARD over
    the art, which drew as sheets of white paper standing in the forest. Both are additive
    now, and both take a generated soft round texture, because an untextured hanabi particle
    is a SQUARE and reads as one.
  - ⚠️ **An additive effect is LIFTED to a floor, never flattened to a hue.** Ashfall's
    grey-brown added to a night forest is nothing at all; normalising to the brightest
    channel was the overcorrection, washing every desaturated biome near-white so an ashfall
    Shift looked like snow. Scaling until the brightest channel clears a floor keeps the
    ratios.
  - ⚠️ **And a landing nobody is near throws nothing** — most Shifts a session hears about
    are elsewhere in the world, and debris past the interest radius is a draw call for ground
    that is not furnished.
  - `MELD_SHIFT=<to>` or `<from>:<to>` lands one on a loop for a capture. ⚠️ **Its synthetic
    region must not clip the view**: the first cut used a ±90-unit band around the party's
    own radius, far smaller than a real region, so `dust_points` correctly refused the far
    half of the ground and the effect drew across the bottom of the screen only. That reads
    exactly like a broken effect and was a broken FIXTURE.

- [x] **UX-25 — The weather covers what you can see.** Rain, snow, ashfall and the drifting
  motes were each a few hundred mesh entities whose `Transform` was rewritten every frame —
  and each was confined to a volume sized for a much tighter camera than this game uses:
  **rain 18 units, snow and ash 34, motes 62, against ~200 units of ground on screen.**
  Reported from play as the weather only covering a small part of the screen, which is
  exactly what it was doing; rain's own comment called the disc deliberate ("so the shower
  tracks the cloud rather than filling the screen"), and that reads as a bug at this camera.
  - ⚠️ **The fix is not a bigger number of nodes.** Holding the old density over the ground a
    player can see needs ~31,000 drops against the 460 the CPU path could afford — the same
    wall the turn bar's fire hit at forty ember nodes per fighter. They are `bevy_hanabi`
    emitters now, spawning on a disc ABOVE the camera and falling through the view.
  - ⚠️ **The emitters follow the camera and the particles do NOT.** `SimulationSpace::Global`
    detaches a particle from its emitter as it spawns, so the spawn volume tracks the view
    while the snow already falling stays where it was. Simulated locally, a turn of the
    camera would drag the whole snowfall around with it.
  - ⚠️ **Falling weather hangs off the camera; the motes stand on the GROUND.** Rain, snow and
    ash are born above the camera's own y and fall past it, which keeps them out of the
    terrain on raised ground. Fireflies are the opposite case and hanging them off the
    camera's y put them fourteen units up, hovering above the treeline.
  - ⚠️ **A GPU particle cannot light anything**, and a firefly that throws no light is a
    yellow dot. The motes are particles and the glow is `FIREFLY_LAMPS` real `PointLight`s
    drifting among them — few, short-range and never casters, because this scene has already
    overflowed the GPU cluster index list once and a shadowed point light is six scene passes
    a frame. They are lit by NIGHT, not by the clock alone.
  - **A night super-storm throws LIGHTNING** — only the storm that covers the whole area,
    and only after dark, because a flash that lights nothing up is a white rectangle. The
    strike is two beats, the stroke and its echo: one clean fade reads as the screen fading
    to white.
  - `MELD_WEATHER=rain|storm|snow|ash` forces a kind on. Whether it is raining is a pure
    function of `(world_seed, world tick)` (`FS-5`), so a session either walks into a storm or
    does not — measured, a fresh mire world sat at `weather = 0` for as long as anyone
    watched, and the weather is the one effect that cannot be reached by standing somewhere.

- [x] **UX-26 — A payout leaves the thing that paid it.** Opening a chest, digging a unit
  out of a node and walking over dropped loot were all the same event to the eye: a line of
  text over your own head. Nothing connected the reward to the thing that gave it, so a
  chest you had just opened looked exactly like one you had not — the same complaint
  `net::payout_of` was written to answer one layer down, where ground loot was collected in
  silence.
  - Motes are thrown FROM the source ALONG the line to the player, which is what makes it
    read as collection rather than as scenery sparkling. The source is whatever is in
    REACH — the one predicate the interact prompt already asks, so a harvest, a chest and a
    pickup all find their own origin without a second rule.
  - ⚠️ Loot lying on the ground has nothing in reach to have come from, so it falls back to
    the player's own feet rather than inventing a source: a burst thrown from the wrong
    place is worse than one thrown from under you.
  - Each kind wears its own colour (`payout_rgb`) — gold for treasure, green for what you
    dug up, pale for something that was merely lying there. Three is a distinction the eye
    can hold in one dive, and `every_payout_has_its_own_colour` keeps them apart.
  - The motes rise rather than fall: gravity here would read as the reward being dropped on
    the floor.

- [x] **UX-27 — Going home is the dissolve, run backwards.** Extraction is the act a whole
  dive is pointed at — the moment the loot in your bag stops being at risk — and the client
  drew it as a progress bar. `UX-23` already gave this game a vocabulary for a body being
  drawn up into nothing when it falls; this is the same motion, CHOSEN rather than suffered,
  so the two read as opposites of one idea.
  - Motes are born on a ring on the GROUND around the hero rather than in a cloud around
    them — they have to be seen leaving the floor for the column to read as a lift instead
    of as a glow the hero is standing in — then accelerate up and are pulled INWARD to the
    hero's own axis. The inward pull is the half that makes it a funnel rather than a
    fountain, and the taper is what says something is taking you.
  - ⚠️ **The emitter is moved and gated, never respawned.** An extraction can be interrupted,
    which is the whole tension of it; tearing the emitter down would delete the motes already
    in the air, so a cancelled extraction would blink out instead of falling apart.
  - ⚠️ The channel's method only ever survived as a status STRING ("extracting..." /
    "gathering..."), so `Session::extracting` carries it instead: deciding what to draw by
    parsing prose back out of a label is a rule that breaks the day somebody rewords it.
  - `MELD_EXTRACT=1` holds the plume up for a capture — extracting for real needs a Town
    Portal in the bag or an hour's walk to the deep portal, and the channel is over in
    seconds.

- [x] **UX-28 — A level is earned by a body, so it lands on one.** The level-up scroll is a
  centred card naming a hero and printing what moved — and the hero it names is standing
  right there in the arena the XP was earned in, doing nothing. `UX-19` went to some trouble
  to play that card WHERE the fight happened rather than over a world you are already walking
  around in; this is the other half of that argument.
  - A gold burst rises off that hero's own body, from a ring at its FEET rather than a cloud
    on the sprite, so the art stays readable and the lift is something happening TO them.
    It slows as it climbs rather than falling back: nothing about a level goes away again.
  - The card and the wire already share a name for a hero (`name:` — `CL-1`), so
    `levelling_body` matches on that rather than inventing a second identifier. ⚠️ It must
    match a PLAYER's body: a creature can be called anything, and a burst on something across
    the field is worse than no burst at all.
  - ⚠️ It fires on the card CHANGING hero, not on the card being up, or a scroll through four
    heroes would re-fire on every frame it was on screen.

- [x] **UX-29 — The fight's own states get their own particles.** Two things the engine
  models carefully and the arena never showed.
  - **A Barrier** is temp HP that goes UP when somebody spends a turn on it and BREAKS when
    it is spent. It rode the wire as `barrier:<n>` and drew as a steel-blue line inside the
    health ring — a readout of a number, with no moment attached to either end of it. It now
    CLOSES onto the body (motes drawn inward, which is the whole difference between a shell
    forming and a shell breaking) and SHATTERS outward and falls, in the same steel blue the
    ring already wears so the two are plainly the same thing.
  - **The catch-up** (`UX-15`): five good blows in a row fill the striker's gauge outright,
    and only the turn bar reacted — so the reward for having worked out what you are fighting
    was a bar moving slightly faster. It throws a white-gold burst, the same currency the
    level-up spends, because both are the game handing something back for playing well.
  - ⚠️ **All three fire on an EDGE, never on a state.** `barrier:<n>` is restated in every
    gauge update, so drawing it while it is HELD would light the shell ten times a second.
  - ⚠️ **A combatant with no previous state has not changed**: a fresh body carrying a
    Barrier is a hero who walked in wearing one, not one that was just raised. The map is
    rebuilt each pass, so a body that leaves stops being tracked and one that returns is new.
  - ⚠️ Broken, not merely decayed: a Barrier ticks down at the start of its holder's turn, so
    only the step that empties it is worth showing.
  - `MELD_STATES=1` cycles the three edges in the battle mockup, which sets its statuses once
    and never moves them — every one of these is otherwise unreachable in a still frame, and
    the cadence sits just UNDER the bursts' own lives for the reason `mock_battle_fx` does.

- [x] **UX-30 — What you have banked is a second ring, inside the first.** Health is painted on
  the ground a fighter stands on (`UX-20`) and the class RESOURCE — the thing a player of that
  class actually watches between turns — had nowhere at all: a Hunter's Adrenaline existed only
  as a number greying out menu rows, and a Psyker's held Focus only as indented entries on a
  page that is not on screen during anybody else's turn. A second, thinner hoop lies inside the
  health ring and fills from the same arc, so both readouts are on the body and read at the
  front ([`battle_rings.rs`](../client/crates/meld-client/src/battle_rings.rs) +
  `resource_ring.wgsl`).
  - ⚠️ **INSIDE, BECAUSE OUTSIDE IS FULL.** The health tube reaches 0.915 and the command
    wheel's inner wall stands at 0.941 — 0.026 apart, the tightest number in `battle_radial`
    and the thing `UX-27` spent its last change buying. The hole in the middle is the only
    ground left, and it is the right place anyway: the resource matters most on the hero being
    asked for an order, which is exactly when the wheel is open around it.
  - ⚠️ **IT IS CHARGE, NOT LIQUID.** The health ring is a pool with a surface, a bed and waves;
    this has no surface, flickers harder the more of it there is, and runs a light round itself
    at capacity. Drawn in the same language, two concentric tori read as **two rings stacked on
    one body** — the exact reading the health ring's own glass shell was deleted for. The gap
    between them is wider than the hoop itself and the hoop is under 70% of the tube's
    thickness, both asserted at COMPILE TIME beside the constants.
  - ⚠️ **AND IT IS THE FRONT ARC ONLY, WHICH ONLY A RENDER COULD HAVE SHOWN.** The hoop is 0.98
    across with a hero standing in the middle of it, so about the front HALF is ever on screen
    and a robed class hides the rest — run a 0..1 level round the whole circle and half its
    range lands where nothing can be seen. Measured: a Psyker holding two of four slots drew
    exactly like one holding none, and a Hunter at 75 exactly like one at 100 (Frenzy costs 80).
    **Both fill directions were tried and both failed the same way**, which is the tell that the
    direction was never the problem. The rear is discarded — it was never on screen, so it costs
    nothing — and the range is laid across the arc that can be seen, ending where the projected
    ellipse is widest, sized to the WORST sprite rather than the average.
  - ⚠️ **THE RESOURCE IS READ OFF THE WIRE, NEVER OFF A CLASS NAME.** `resource_of` asks for
    `adrenaline_max:` and `focus_slots:`, which only a fighter that HAS the thing ever sends —
    so a class that gains a resource gets a hoop the day the server sends one. The obvious
    `match class {…}` is the hand-written list of ability keys this repo has already deleted
    twice, wearing a different hat.
  - **Adrenaline carries no notches and Focus does.** Slots are whole things, so the hoop is
    divided into them and "two of four held" is countable. Adrenaline banks 25 a swing against
    costs of 30/35/40/80, so notches at any granularity would advertise a grid the prices do
    not sit on — three notches filled would read as *affordable* and buy nothing.
  - ⚠️ **ONE FOLLOW SYSTEM, REGISTERED PER HOOP** (`AtTheFeetOf`). A ring that is not driven is
    a ring that stays behind when the body lunges and hangs over the body when it falls — which
    has already shipped once here, as the glass shell that carried no `CombatantRing` and left
    an empty bar on every corpse. Whether the hoop is drawn at all is ONE predicate
    (`resource_shown`), so it can be asserted rather than buried in a system nothing can build
    a `World` for.
  - `MELD_BATTLE=1` puts the Hunter in the ACTIVE slot on purpose: the hoop's hard case is the
    one where the command wheel is open around the same body, and with an Explorer there it was
    unreachable in a capture. `mock_resource` walks the Adrenaline up in swings and spends it in
    one, because a still frame cannot show a bar filling.

- [x] **UX-32 — The HP number is printed on the glass tube, not aimed at it.** A combatant's
  health is a ring of liquid at its feet and the number belongs IN that stroke. Getting it there
  was screen-space text: the ring was projected to the viewport, a font size was derived from
  the projected arc, and each glyph was placed and rotated by sampling the projection either
  side of itself. Every property the number should have had for free was a calculation that
  could be wrong, and in turn each one was. It is a `ForwardDecal` now
  ([`ring_digits.rs`](../client/crates/meld-client/src/ring_digits.rs)), projected onto whatever
  is under it — so it takes the tube's curvature from the tube, and it is world-space, so it
  cannot drift when the camera moves because it is not placed relative to the camera at all.
  - ⚠️ **THE BLOCKER ON THIS HAD BEEN DEAD FOR A LONG TIME AND NOBODY RE-CHECKED.** A forward
    decal needs a `DepthPrepass`, which this camera lacked because the ground displaces in its
    vertex stage and the prepass would rasterise it flat. The recorded prerequisite was "a
    prepass vertex entry applying the same `total_height`" — and `ground_prepass.wgsl` was
    written later for an unrelated reason (the terrain was shadowing itself with that same
    undisplaced sheet) and does exactly that. Both passes take their vertex stage from the SAME
    hook, so the blocker died the day that file landed. **A recorded blocker is a fact with a
    timestamp on it.** Verified by rendering the overworld either side of the change, which is
    the only thing that could have shown the failure it used to cause.
  - ⚠️ **AND IT REVEALED THAT `DepthOfField` HAS NEVER RUN** — the fourth inert instrument this
    repo has found, after `MELD_GEAR_TIER`, `MELD_WIN` and the MCP backpack. DoF reads the depth
    texture; with no prepass the authored tilt-shift did nothing, for its whole life. The
    prepass switched it on by accident and at `aperture` 2.2 it blurred the entire arena,
    pixel art included. Set to 0 (off), plumbing kept, any positive f-stop turns it on — it may
    well be wanted (it is a signature HD-2D effect) but it is a LOOK change and deserves its own
    pass rather than riding in on this one.
  - ⚠️ **AND IT USES OUR OWN DECAL MATERIAL, NOT `bevy_pbr`'s.** `get_forward_decal_info`
    recovers a decal's scale as the SUM OF ITS MATRIX'S BASIS COLUMNS, which is `(sx, sy, sz)`
    only when the rotation is identity; it then divides the tangent by that to build a TBN and
    parallax-corrects the UV in tangent space. Every glyph quad here is rotated, each one
    differently, so the correction is skewed by an orientation-dependent amount — glyphs at one
    end of every number smeared, then vanished, antisymmetrically along the arc. **Four rounds
    of constant-tuning moved which digits were lost and never fixed it**, which is the tell that
    it was never a constant. `ring_digit.wgsl` projects orthographically along the quad's own
    normal instead: read the prepass depth, rebuild the world point under the pixel, drop it
    into the quad's frame, use the in-plane coordinates as the UV. No tangent space, so nothing
    for a rotation to corrupt — correct AND shorter, and a fragment outside its own box is
    rejected rather than smeared.
  - ⚠️ **AND A DECAL NEEDS A `depth_bias`.** The quads stand `CLEARANCE` off the tube, which at
    the far rank is inside the depth buffer's precision — a distant creature's trailing digits
    resolved against the tube behind them and were never drawn. Found by making the shader say
    what it was doing (flat colours on the out-of-box and no-depth branches showed NO quad
    fragments there at all) plus a one-shot log proving placement was fine; A/B'd in one binary
    at one window size, since the first two captures differed in resolution and depth precision
    was the thing in question. Bias 0 draws `44/6`; bias 1000 draws `44/60`.
  - **One decal per GLYPH, not one per number.** A single quad carrying the whole label is half
    the draw calls and only touches the tube in the middle, so the ends of the number hang off
    into the hole and smear down the ground. Per glyph, each quad sits over its own nearly-flat
    stretch of tube.
  - ⚠️ **The atlas's transparent margin is load-bearing.** Under OIT — which this camera runs —
    `pbr.wgsl` discards the fragment into `oit_draw` *before* the decal's edge-fade alpha is
    applied, so the fade that stops a decal printing on distant geometry never runs. What keeps
    the digits on the tube is that a fragment which misses it lands in margin.
  - The glyphs are baked from the game's own font by `client/scripts/make_digit_atlas.py`.
    JetBrains Mono is MONOSPACE, which is what makes a uniform grid exact and lets a glyph be
    picked with nothing but a `uv_transform` offset; eleven immutable materials and a handle
    swap, never a material write, since `Assets::get_mut` rebuilds a bind group.
  - ⚠️ **AND I "FIXED" THE ORIENTATION ONCE WHEN IT WAS ALREADY RIGHT.** The first capture
    looked rotated a half turn, so both basis axes were negated — which is a real half turn, and
    made it genuinely wrong. What that capture was showing was the DoF blur above, on a
    twenty-pixel number. Settled by sweeping the sign in one process with the glyphs temporarily
    blown up fivefold, where `1 / 4` is unambiguous. **A blurred thumbnail is not evidence.**

- [ ] **UX-1 — Last City minimap & compass (town-only).** A minimap and compass
  **for Last City itself** so players can navigate the hub — locate the districts
  (Vault-Deep, Market, Forge/Alembic, Bounty Board, Drill Yard, Vanguard Wall),
  the Threshold gate out, vendors, and other players. Universal (the city is safe,
  social, and shared — nothing to gate). Distinct from the maze minimap, which is
  the Shifter's overworld perk (CL-2). Client UX over the Last City scene
  ([`proposals/last-city.md`](proposals/last-city.md)).
- [x] **UX-5 — An ability looks like what it is, and the HUD builds from the centre.**
  Reported from play: *"when you're hit with a fireball, the screen shows you're getting hit
  by a fireball… if a creature buffs, maybe make their sprite bigger; if they rage, turn the
  sprite redder"*, and *"make sure the menu boxes line up properly with party's that are two
  or 3 — basically build out from the center"*. Dragon Quest is the reference.
  - **Three tiers, two shaders** ([`battle_fx.rs`](../client/crates/meld-client/src/battle_fx.rs)):
    sprite swell/breath/rage on the billboard that already exists (no shader, and where most
    of the readability comes from); ONE WGSL impact material with a `kind` uniform covering
    all sixteen damage types (`ability_fx.wgsl`); and a camera-locked full-frame wash
    (`screen_wash.wgsl`) for a blow that landed on three or more bodies. A camera-locked
    quad rather than a post-process `ViewNode`, so teardown is the same
    `despawn::<BattleFxRoot>` every other battle entity uses.
  - ⚠️ **The client could not tell a fireball from a sword.** `battle.action_resolved` carries
    the `BattleActionKind`, never the ability, and creature kits live in `meld-world`. So
    `damage_type` rides the wire, stamped centrally by `Battle::stamped` off
    `apply_typed_damage` — the one point every typed blow passes through — rather than
    threaded through twelve resolvers.
  - ⚠️ **Additive and alpha-capped, which is the fourth closing of this trap.** The first cut
    of the wash multiplied the element's authored colour (up to 3.4, deliberately over 1.0 so
    a small burst blooms) across every pixel and painted the whole arena flat orange with the
    sprites inside it. It normalises to a HUE now and takes its intensity from a `WASH_PEAK`
    budget of 0.22, so a hotter element can never make it louder.
  - ⚠️ **`make check` never boots the app**, so a WGSL error would ship green.
    `MELD_FX=<element>|all` fires casts on a loop inside the `MELD_BATTLE` mockup, which
    otherwise resolves nothing at all — and re-fires just under the burst's TTL, because a
    capture is one frame and a slower cadence means most screenshots catch the gap.
  - **The lunge goes AT the defender** (`HitFx::act_target`); it rode `SpriteQuad::forward`,
    fixed at spawn, so an attacker stepped generically toward the enemy row whoever it was
    hitting. The recoil still rides `forward` — being knocked back is about which way you
    face, and the attacker's aim is not a fact the victim's sprite has access to.
  - **A mend draws care in its own shape** (`queue_mend`), and
    **`frenzied` reddens** — the tint was Hunter-Adrenaline only, so the condition that takes
    the choice away and swings on its own had no visual at all.
  - ⚠️ **A burn tick would have leaked Fire onto the next sword swing.** A DoT runs through
    `apply_typed_damage` like everything else and, when it kills its host, rides its own
    resolution that `stamped` never saw. `upkeep_only` consumes it now; `apply_damage` (the
    untyped physical path) stamps the actor's own weapon type.
  - ⚠️ **`SC-5`'s pre-cull deleted bounty marks.** An FS-4 mark is force-included in its
    owner's snapshot with NO distance test — that is what makes a contract findable — and it
    is sighted at the depth the hunter's rank earned, usually well past the interest radius.
    It is the one entity that needs an unconditional exemption from a positional cull, and
    `a_bounty_mark_survives_the_cull_however_far_out_it_stands` holds it (with an ownerless
    control at the same spot, or the exemption quietly becomes "build the whole world").
    `a_perk_still_reaches_past_the_cull_that_was_added_under_it` covers the other half — the
    SC-1 equivalence oracle cannot, because it compares culls over a list already built.
  - **The camera feels a heavy blow, a crit looks like one, and a telegraph winds up.** A
    per-sprite shake says "that body was hit"; only the camera says "that hit was BIG".
    `BattleFx::shake` is an impulse on the resource rather than a property of a cast, so the
    loudest blow of a frame wins instead of a five-target sweep shaking five times — applied
    to the camera's TRANSLATION after `looking_at`, since rotating it swings the whole arena.
    A **telegraph** now swells the channeling body with a *quickening* pulse, read off the
    same `flashing` callout that draws its shout: the one mechanic built to be reacted to was
    a line of text over an unchanged sprite.
  - **Care got its own shape.** The first cut drew nothing on a healed ally, on the argument
    that an impact shape over a friend reads as an attack. Right about the shape, wrong about
    the conclusion — it left the most common friendly action in the game with no visual on its
    target at all. A mend draws the holy COLUMN at ~half a blow's loudness and never shakes.
  - **The party HUD** spawned four slots and filled the empty ones with flex-grow spacers, so
    two heroes bunched against the left edge with a hole on the right. A cell is a quarter of
    the row at every party size now and the row centres them. The arena already had this
    right; it was the HUD alone.
- [ ] **UX-2 — Accessibility & non-color legibility.** Danger and state must never
  depend on **color alone** — CR-1's deep-biome palette shift is a *bonus* cue, so
  pair it with universally-available redundant signals (creature level tags,
  nameplates, threat icons) and a colorblind-safe palette option. Baseline
  readability for all players; the *richer* HP/threat intel on top of this is the
  Explorer's class perk (CL-2). Bake this in while the difficulty-signaling systems
  (CR-1) are being built, not as a retrofit.
- [x] **UX-3 — A login screen you can actually log in on.** The account fields took
  no typing at all: nothing ever set `LoginFocus`, so every keystroke was discarded.
  A field is now focused on arrival, TAB reaches the fields from cold, and clicking
  one focuses it. The screen also moved onto a glass panel over a looping baked-video
  backdrop, because 12 px hint text over the live 3D overworld was unreadable
  ([`asset-pipeline.md`](asset-pipeline.md) for how a clip is baked).
- [x] **UX-4 — The controls move off the field and into a Guide column.** The
  permanent control list across the top of the overworld contradicted the HUD's own
  rule (show only what you can do *right now*); it is now the menu's fifth nav
  column, which is also where the one control that has no key — going home costs a
  Town Portal — can finally be written down. In its place, the **distance** reads
  under the minimap, so the difficulty axis sits with the reading of the ground.
  Both ride the Explorer's map perk, and everyone still has distance on the Map
  column.

---

## Epic MON — Monetization

Revenue features. **Design guardrail:** keep the competitive core (the Vanguard
board, extract-or-die stakes, the player economy) fair — lean toward
convenience/persistence/cosmetic value over raw power, and be explicit in each
item about where it sits on the pay-for-power line, since that's the retention
risk. These are the owner's calls to make; this epic just tracks them honestly.

- [ ] **MON-1 — Subscription-gated Vault.** Put the persistent **Vault** (chits,
  materials, gear storage — [`behaviors/economy.md`](behaviors/economy.md),
  [`interfaces/data-models/`](interfaces/data-models/)) behind a subscription.
  Decide the free-tier fallback carefully — what happens to a lapsed subscriber's
  banked items, and how this interacts with the Safety Deposit Box (SV-1) and the
  death/extract loop (a player who can't bank has no extract-or-die tension). Needs
  a billing/entitlement layer + entitlement checks on the Vault HTTP surface.
- [ ] **MON-2 — Private persistent instance for you + your guild (premium tier).**
  A higher tier gives a player and their **guild** (SOC-2) their *own* instance of
  Meldworld, which unlocks things the shared ephemeral world can't:
  - **Pinned seeds** — reuse a fixed `run_seed` so the world *doesn't* reshuffle
    every session (the opposite of WG-2/WG-3's per-run randomization). Technically
    cheap: world gen is already fully deterministic from the seed
    (`section_seed(run_seed, n)`), so a persistent instance just fixes the seed.
  - **Buildable camps** — set up / build persistent camps in the field (generalizes
    FS-1 camping), which **creatures may attack and try to destroy** (ties to the
    ecology, CR-2/CR-3, and the ward/tent family in GDD §5). This is the big
    architectural lift: today a `MazeInstance` is **ephemeral, discarded on close**
    (CANON §S); a persistent instance keeps mutable world state across sessions —
    new persistence + lifecycle, kept off the authoritative maze tick.
  - **Better performance** — a dedicated/less-crowded instance for the paying group.
    Reconcile with the CR-4 sim budget and the single-owner loop model.

  Scope this as its own design doc before building — it touches guilds, world-gen
  determinism, ecology, and instance lifecycle at once.

---

## Epic SC — Server scale & simulation capacity

Lift the authoritative server's concurrency ceiling *without* breaking the
single-owner/no-locks loop (CANON §S). Full plan + a forward-compat analysis of
overworld hazards and sieged player towns in
[`proposals/server-scaling.md`](proposals/server-scaling.md). Today: no admission
cap, one task drives one global `MazeInstance`; the binding cost is the per-client
overworld snapshot (**O(sessions × entities)** every tick), not the world sim.
Directly underpins CR-4 (sim budget), MON-2 (persistent camps/instances), and LC-1
(hundreds synced in the hub).

- [ ] **SC-1 — Interest index for the snapshot (chunk grid).** 🟡 *Core landed:* the
  per-player linear entity scan in `meld-server::snapshot_msgs` now runs off a
  per-tick chunk grid (cell = `chunk_size`), turning **O(sessions × E)** →
  **O(sessions × visible)** — behaviour-identical to the old scan (proven by a
  300-trial equivalence unit test vs. a naive oracle + an always-include invariant
  test), reusing the `HashMap<(i32,i32), Vec<_>>` pattern from
  `Arena::step_creatures_with_aggro`. Also the broadphase overworld projectiles/traps
  (FS) + dungeon traps (DG-3/DG-4) reuse. **Remaining:** a per-chunk serialize cache
  (second-order — dedup identical chunk bytes across viewers) and a QA bot-ramp load
  test to quantify the win.
- [x] **SC-5 — Build the snapshot for the audience, not for the world.** SC-1 fixed the
  per-player *query* and left the per-tick *build* alone: `snapshot_msgs` materialised a
  `SnapshotEntity` — with its `format!` tag — for every creature, obstacle, node, chest,
  station and structure in the arena, and only then culled. The world streams outward
  without bound, so that is not a constant: **measured in release at d1269 (4,940
  creatures, 37,076 obstacles), 8.9 ms of a 15.0 ms tick, ten times a second.**
  - ⚠️ **And it cost the same 8.5 ms while the only player was in a battle and received
    none of it** — reported from play as "the world is still streaming while I'm
    fighting". A player in a fight is on the battle screen driven by battle messages; a
    player in a dungeon gets that space's own snapshot. Neither is an audience.
  - `WorldActor::snapshot_audience` computes the recipients and each one's WIDEST reach
    (interest radius, the Psyker/Iron Hull mob reveal, a hunt's quarry sense, a crafter's
    node sense) up front, and nothing outside the union of those discs is built at all.
    Every per-player filter downstream is narrower than its own entry in that union, so
    the cull is a superset of all of them **by construction** and no player loses an
    entity a perk had earned.
  - **Measured after:** roaming 8.9 → **1.26 ms**, in a fight 8.5 → **0.035 ms**; the
    whole tick 15.0 → **6.3 ms**. Guarded by
    `a_snapshot_is_built_only_for_players_who_can_receive_one` (structural: the audience
    is empty in a fight, and its reach really bounds) and
    `a_fight_does_not_pay_to_build_a_world_nobody_is_looking_at` (a ratio, not a duration
    — same reason `the_creature_step_stays_linear_in_the_creature_count` is one).
- [x] **SC-6 — Creatures step at the rate somebody can see them.** `step_creatures` stepped
  every creature in the world every tick: measured with the new `MELD_TICK_STATS` profiler at
  d1269 (5,842 creatures, one player) it was **44.8 ms of a 100 ms tick**, and the player
  could see 128 units of it. Three changes, all in `Arena::step_creatures_with_aggro`:
  - **Two rates.** A creature within `[ai] creature_active_radius` (240) of ANY avatar steps
    every tick; everything further out steps once every `[ai] creature_far_slices` (10)
    ticks with the accumulated `dt` — the same ground covered in one hop — and only
    WANDERS: no player to chase (none is within its aggro radius, by construction) and no
    skirmish, because a turf war nobody can see is a bill rather than a living world. A world
    with nobody in it keeps the full rate, so every world-gen test that steps a world still
    measures what it always did.
  - **No strings copied.** Both passes snapshotted every creature's faction and kind into a
    `Vec<(Position, String, bool, i32, String)>` so one creature could be read while another
    was moved — ~23,000 heap allocations a tick. They are a read-only DECISION phase over
    `&self.monsters` and a mutating APPLY phase now, which is what the copy stood in for.
  - **The skirmish grids index only the near creatures**, and the clash index does too.
    Both grids were `HashMap<cell, Vec<idx>>` over all 5,842 alive creatures, and together
    cost 6 ms of the 11 that remained after the first two changes.
  - **Measured after:** creatures 44.8 → **3.5 ms** mean; the whole tick 77 → **5.5 ms**. The
    residue was ~2.8 ms in `free()` for the ~700 creatures that step — the shoreline and
    obstacle tests a candidate step pays. `meld_world::profile` counts the phases so that
    cost is read as work.
  - **The shoreline is asked once per thirty units, not once per step.** Every water term is
    a signed distance or bounded by one, so a dry answer of depth `-d` holds for any point
    within `d`. A creature remembers where it last asked and the margin it got
    (`MonsterSpawn::dry_at` / `dry_margin`) and skips the walk over every landform in reach
    while a one-unit hop stays inside thirty units of margin — the basin term that follows
    the terrain gradient only matters inside a basin's radius, where the rim distance is what
    the margin came from.
- [x] **SC-7 — Delta snapshots: send what changed, not the world.** A full `world.snapshot`
  re-sent every static tree, rock, chest and node in the interest disc at 10 Hz — **70.9 KB
  per tick, 709 KB/s per player** at d1269 — and the client re-parsed and re-inserted all of
  it. `movement.snapshot_mode {delta: true}` (the Bevy client sends it on
  `session.authenticated`; the QA bots and the MCP harness do not, and keep full snapshots)
  switches a session to deltas: `WorldActor::snap_baseline` remembers a content stamp per
  entity per player, and each tick sends only new or changed rows plus `removed` ids. **The
  first snapshot after any gap — a battle, a dungeon, a connection — is always full**, so a
  client can never hold a world it was never sent. Client-side the map is upserted rather
  than rebuilt, and the message parses typed straight from the wire text instead of through
  a `serde_json::Value` and back. **Measured:** 70.9 → **3.6 KB per tick** (709 → 36 KB/s).
  - The pre-cull's obstacle scan is off a chunk grid too (`StaticGrid`, rebuilt only when the
    obstacle list changes): it tested all 109,496 obstacles against the audience every tick
    for the ~1,000 in reach. Snapshot build 2.0 → **0.78 ms**; the whole tick at d1269 with
    one player is **4.3 ms** mean, from 77 before this pass.
- [x] **SC-8 — A clock on the tick.** The loop had no timing of its own; every number in this
  file about the tick came from a one-off test. `MELD_TICK_STATS=1` logs per-phase mean/max
  every five seconds (`meld_server::prof`, `target: meld_tick`), and
  `tick_budget_at_depth` (`cargo test --release -p meld-server -- --ignored --nocapture
  tick_budget_at_depth`) is the standing benchmark every loop change gets its before/after
  from: a d1269 world, one walking player, 200 ticks, phase costs and snapshot bytes.
- [x] **SC-9 — The frontier holds a walker; it does not freeze the tick.** `WG-11` stage 9 moved
  world generation onto a prefetch thread and kept a synchronous fallback for the case where a
  player reaches the streamed edge before the job lands — which generated up to four sections
  INLINE on the 100 ms tick (measured 971 ms a section, 5.5 s worst advance at cap 72), freezing
  every player, battle and message in the world for that long. Three changes:
  - **`Arena::apply_move_with` refuses a radial step past `cursor - [worldgen]
    frontier_hold_margin`** (the slide lets a walker move along the edge). So `reach` cannot
    pass `cursor` on foot, and the one player who outran generation waits a beat at the edge
    while everyone else keeps playing. `a_walker_is_held_at_the_streamed_edge` holds it.
  - **The prefetch is kicked two lookaheads out**, not one, so a slow section is absorbed while
    the player still has a whole lookahead of streamed ground to cross. Generation is faster than
    walking per unit (0.092 s against 0.167 s), so the deeper horizon costs nothing sustained.
  - **The fallback that remains — a placement past the edge (a deep start, a rescue, a dungeon
    exit) — generates ONE section a tick** (`ensure_frontier_budgeted`) and logs a `warn` with
    its cost, so a stall is a single section long and is visible in the log.
  - `drown_proof` built an occupancy grid of every creature in the world once per pack in the
    band, wet or dry (packs × creatures, per section, growing with depth); dry packs are skipped
    before the grid is built.
- [x] **SC-10 — A material is written when it moves, not every frame.** A `trace_chrome`
  profile of a night walk (the first per-system profile of the client) put 6.0 ms a frame —
  25 ms worst — into `prepare_erased_assets<StandardMaterial>` on the RENDER thread, which is
  the frame's critical path: every `Assets::get_mut` flags the asset modified and the render
  world rebuilds its bind group. Six systems did that per frame with nothing changed —
  `animate_chars` re-set the same texture on every character in view, `pulse_collectibles`
  and `update_reach_halo` breathed a continuous emissive/alpha into every node part and halo,
  `animate_battle_actors` rewrote every arena sprite's tint and glow, `update_condition_rims`
  its rims, and the sky system the one cloud. All read before they write; the continuous
  pulses are quantised (1/40 of emissive strength, 1/64 of alpha, 1/256 of the day) so a slow
  breathe lands a few writes a second per material rather than sixty.
  - **And a night fight rendered THIRTY-SEVEN views a frame.** `illuminate_players` enabled a
    cube shadow map on every lit lamp, and a night battle holds six (four heroes, a boss, a
    leader) — 36 extra scene passes, 187 command buffers a frame. The strongest lit lamp is the
    one caster now (`shadow_point_light_0`, six faces, beside the sun's two cascades). Measured
    on the `MELD_BATTLE=1` night fixture, render-thread time per frame **18.6 ms → 3.0 ms**,
    and the arena's material writes went with it.
- [ ] **SC-2 — Sim/IO split (in-process).** The instance task publishes an
  immutable `Arc<WorldSnapshot>` per tick; a worker pool does cull + serialize +
  send in parallel across cores. Decouples sim cadence from snapshot cadence
  (enables sub-stepped projectiles). Single-owner invariant preserved — workers
  only read a frozen copy.
- [ ] **SC-9 — A LOBBY YOU CAN BROWSE: worlds you can SEE, not codes you have to be
  told.** ⚠️ *Renumbered from `SC-4`, which was already taken.* `SC-1`…`SC-4` are
  [`proposals/server-scaling.md`](proposals/server-scaling.md)'s four levers A–D in
  order, and the gateway item below is Lever D; this one was added later and collided
  with it. Two items sharing an ID defeats the point of having stable ones — a branch
  named for `SC-4` could mean either. (It briefly went to `SC-6`, which `#393` took for
  creature LOD in the meantime — hence `SC-9`. **Take the next free number in the epic,
  never the next number after the last one you can see**: five of these were allocated
  concurrently on different branches.)
   🟡 *Unblocked:* `SC-3`'s multi-world slice landed, so the two things this item
  said did not exist now do — **a seed on the wire** (`run.enter_maze { seed }`,
  `lobby.create { seed }`, echoed back as `Started.world_seed`) and **a reader**
  (`Db::list_worlds`). What is still missing is the BROWSER: an HTTP listing under
  `/v1/`, live occupancy per world, and a per-world board. `WORLD_KEY = "default"` is
  gone — a world's key is its seed.
  Recorded because the co-op that EXISTS reads as a placeholder for this and is easy to
  mistake for a broken version of it. What ships today is a **private code party**: `[C]`
  opens the lobby, `lobby.create` mints a 6-char code, friends `lobby.join` it, the host
  starts a shared dive. There is no discovery, and the mental model people arrive with —
  *a seed is an instance, browse the instances, see who is on each* — is not a half-built
  version of that, it is a different feature. What it wants, none of which exists:
  - ✅ **A seed on the wire.** Landed with `SC-3`: `run.enter_maze { seed }` and
    `lobby.create { seed }` name a world, the lobby shows it to every member, and
    `Started.world_seed` reports the one you actually entered. "Play seed 424242 with me"
    is sayable — by typing it into the lobby's World field.
  - ✅ **A listing.** `GET /v1/worlds` merges the LIVE worlds (from the loop's published
    snapshot) with the HIBERNATED ones (`Db::list_worlds`). Open to anyone: which worlds
    exist is not private, and requiring a session would mean you cannot see where your
    friends are before logging in — which is exactly when you want to know. A tutorial
    corridor is never listed; it is onboarding rather than a place.
  - ✅ **Occupancy.** `meld_api::WorldBoard` is an `Arc<RwLock<Vec<WorldRow>>>` the game
    loop publishes to each tick and the HTTP handler reads. A SNAPSHOT rather than a
    query: answering an HTTP request by asking the loop would put a round-trip on the one
    task that must never wait, to produce a number that is a tick old either way.
    ⚠️ **It is a cache and it is allowed to be a tick stale** — fine for choosing a world,
    and never to be read for a decision the loop owns. Admission still goes through
    `form_run`, always.
  - ✅ **The browser.** The lobby screen lists the worlds under the two entry fields —
    seed, `N divers` / `empty` / `asleep`, and `N waiting` when there is a queue — and a
    number key fills the World field with that seed. It FILLS rather than dives: you still
    pick your party and still press ENTER, so a mis-key costs a keystroke rather than a
    dive. A full world says so on the list rather than at the moment you are refused,
    which is the point of having a browser at all.
    ⚠️ The list is re-asked each time the screen opens, never cached for the session: a
    world list frozen at whatever it was the first time you looked is worse than no list,
    because it reads as current.
  - **Occupancy.** Nothing counts players per world. "3 divers on this seed" is the single
    line that makes a browser worth opening rather than a list of numbers.
  - ✅ **A per-world board.** `vanguard_world` (season, world_key, player) + `GET
    /v1/leaderboards/world/:seed`. A SEPARATE table rather than a `world_key` column on
    `vanguard`: the seasonal board's primary key is `(season, player_id)` — one best per
    player — and a per-world board needs one best per player PER WORLD, so folding them
    together means changing that key, which is a migration rather than an additive
    column. They are also genuinely different boards, which is what this item said.
    - **One event posts BOTH.** `DbWrite::Vanguard` carries the world key, so the Wall
      and the world board are two queries over the same fact rather than two call sites
      that can drift about which run it was. A world-board write failing does not lose
      the seasonal posting — that is the one with a season riding on it.
    - A world nobody has dived returns an **empty board, not a 404**: the world exists
      (you can dive into it), it simply has no history yet, and 404 would read as "no
      such world".
    - ⚠️ `star`/`clear_ms` are deliberately absent per-world: the end fight is a GLOBAL
      milestone — one encounter at the end of the world — so a per-world board has
      nothing to say about it.
    - Held by `a_worlds_board_ranks_only_that_world`, which is the property that makes it
      worth having: a deep run in one world must NOT appear on another's board, and the
      same player carries an independent best in each world they have dived.
    - ⚠️ Route is `:seed`, not `{seed}` — axum 0.7, where the braces form is not a path
      parameter and the route silently 404s with an empty body.
  - 🔴 *The original note, for the record.* The Vanguard Wall
    shows the GLOBAL seasonal leaderboard
    (`/v1/leaderboards/vanguard`); `VanguardEntry` has no world or seed field. A
    per-instance table is a different query, and arguably the better one — a board scoped
    to the world you are standing in is a reason to keep diving THAT world.
  ⚠️ Scope it against `SC-3` rather than bolting it onto the lobby: the hard parts
  (worlds are seeded, persistent and replayable from `(seed, generation)`) are already
  built, and the temptation is to fake a browser over one world and inherit a shape that
  cannot hold many.

- [ ] **SC-3 — World sharding (`Router` + `WorldActor`).** Split `GameState` into a
  routing/matchmaking supervisor and one actor per **world/realm** (each its own
  tick, no locks). A **world** = one **player-seeded** persistent overworld + its
  players + monsters + **player towns built on it** (towns are content, not their
  own shard). Worlds are player-created & capped; scale = **many worlds**, a full
  one queues (no auto-fork — unique towns). Pure single-actor refactor first, then
  multi-world + hub handoff. Load becomes **O(N × M)** not **O(N²)**. Makes world
  shards **persistent by default — they hibernate to Postgres when empty and store
  only the *seed delta*** (built/damaged/harvested/population diffs, not the map;
  worldgen regenerates the baseline) — the current `runs.is_empty() ⇒ instance =
  None` is wrong for a buildable/sieged world. Only a player's run/backpack stays
  ephemeral (level resets to 1 on death *or* extraction). Underpins MON-2 camps +
  pinned seeds. Add a two-world isolation QA test.
  - 🟡 *In progress — PR-a + PR-b landed:* PR-a (#129) extracted the `WorldActor`
    struct; PR-b then moved **all** world-touching client handlers (`move` / `submit` /
    `join_battle` / `harvest` / `open_chest` / `equip_loot` / `rename_hero` /
    `set_formation` / `begin_extraction`) from `impl GameState` onto `impl WorldActor`,
    each returning `(Vec<Outgoing>, Vec<WorldEffect>)`; `GameState` is now the **Router**
    (sessions / lobbies / routing) that applies the returned effects. Still one task
    (single-owner/no-locks invariant intact).
  - 🟢 **MULTI-WORLD LANDED — a world's name is its SEED, and there are many.**
    `world: Option<WorldActor>` is `worlds: HashMap<String, WorldActor>` keyed by
    [`WorldActor::key`] (a seed in decimal; a guided corridor is the same seed in its own
    namespace, `tutorial:<seed>`, so onboarding and a persistent world can never collide
    on one key). `run.enter_maze { seed }`
    and `lobby.create { seed }` name one; the world you actually LAND in still rides back
    on `Started.world_seed`, because a client that displays what it asked for looks
    identical while being wrong. **Still one task** — it ticks N worlds now, so
    single-owner/no-locks (CANON §S) survives verbatim.
    - **The routing entry moved onto the session.** `Session.in_instance: bool` is
      `Session.world: Option<String>` — the honest shape while there was one world, and a
      routing bug the moment there are two, since every world-bound handler would have to
      guess which world the caller meant. `world_of` / `world_of_mut` is the ONE lookup.
    - ⚠️ **It was a chat leak too.** `chat.say`'s `Party` channel filtered on
      `s.in_instance == mine` — *are we both in some run* — so two parties in different
      seeds would have heard each other. It is `s.world == mine` now.
    - ⚠️ **And a disconnect ordering bug fell out of it.** The `Disconnected` arm removed
      the session *before* the world work; with the world reachable only through the
      session, that silently skipped the abandoned-run ephemeral burn and left the leaver
      enrolled in a world nothing could drop them from. The session now outlives it.
    - **An empty world hibernates OUT OF MEMORY** (`[world_persist] dormant_after_ticks`).
      A world outliving its divers is the point (§W1), but "outlives" cannot mean "ticks
      forever": the creature step is the expensive half of a tick (15.8 ms at d1300) and
      does not care whether anyone is watching, so N idle deep worlds would cost the
      budget N times over. Evicted worlds are saved and stood back up on the next dive,
      through the same `restore` path a server restart uses — `Db::list_worlds` reads them
      all at boot rather than the one key somebody thought to ask for.
    - ✅ **A full world QUEUES** (CANON §W1). A world holds unique player-built
      structures, so it can never be auto-forked into a second copy under the same name;
      waiting is the only honest answer, and this is the one place in the game where it
      is the answer at all. `run.queued` carries the position AND `seats_needed`, because
      the queue holds GROUPS — being second in line behind a party of four is a longer
      wait than being second implies — and `run.leave_queue` gets you out.
      - ⚠️ **A queue that can be jumped is not a queue.** `fits` counts the people
        already WAITING against the cap, not just the ones seated: a fresh arrival that
        only checked live occupancy would walk straight past the line into the seat it
        was waiting for.
      - ⚠️ **The head of the line either goes in or nobody does.** Skipping a party of
        four to admit a solo behind them is the unfairness that gets noticed, and on a
        world with steady solo churn it starves the big group forever.
      - ⚠️ **Only a NAMED world queues.** An unnamed dive is a matchmaking request, and
        `choose_world` has already overflowed it into a world with room — putting
        somebody who asked for "anywhere" in a line for one particular place would be
        answering a question they did not ask.
      - ⚠️ **ADMISSION AND ARRIVAL ARE DIFFERENT QUESTIONS, and conflating them LIVELOCKS.**
        `form_run` takes an `admitting` flag: on an arrival the queue counts against you,
        on an admission out of `drain_queue` nobody waiting is ahead of you — you ARE the
        head, and the cap was checked before you were popped. Asking the arrival question
        on an admission re-queues the popped group at the BACK, the loop pops the next one
        and does the same, forever. It was found by `a_latecomer_cannot_jump_the_line`
        HANGING rather than failing, which is the tell worth remembering.
      - `drain_queue` is the ONLY admission path once a seat frees, so a freed seat
        cannot be taken by a fresh arrival that never queued. Disconnecting drops you
        out of the line and moves everyone behind you up — a position nobody restates is
        a position that goes stale on screen.
    - ⚠️ **An UNNAMED dive is a matchmaking request, not a request for solitude.**
      `choose_world` packs unnamed divers into the FULLEST world with room (packed, not
      spread — a shared world with people in it is the thing worth having); only a NAMED
      seed shards, and only a named world refuses when full, because somebody who asked
      for "anywhere" should be given anywhere. Rolling a private world per unnamed diver
      compiles, passes every isolation test, and quietly stops the game being multiplayer
      for everyone who has not been told seeds exist — which is every `qa/` bot that
      meets another one.
    - Held by `game::sharding_tests` (8, in CI) and `qa/two_worlds.rs`. Both halves are
      asserted: two seeds never see each other, AND one seed is one place — the isolation
      test alone passes perfectly if `seed` is parsed and ignored and every diver gets a
      private world.
  - 🟡 **b1-B, step 1: the Router stops reading world internals to admit anybody.**
    `GameState::seated` (world key → player ids) is the Router's own roster, and the cap,
    the queue and the browser's occupancy all read it rather than `w.run.runs.len()`.
    The Router is the only thing that admits and releases, so it already knows without
    asking — and that is precisely what lets a world move onto its own task without
    admission becoming a round-trip. A Router that had to ask each world how full it was
    before answering a dive would be waiting on the very tasks it is decoupling from.
    - ⚠️ **It is a MIRROR, and mirrors drift.** Every roster removal today either goes
      through `remove_from_instance` or announces itself as `WorldEffect::ReleaseFromRun`
      (a battle death, walking home into the city), and both land in it. A future path
      that drops a player from `run.runs` without doing either would inflate the count and
      hold seats nobody occupies — the world fills with ghosts and queues people against
      divers who left. `the_routers_roster_matches_the_worlds_own` walks a mixed sequence
      and holds the two answers together at each step, including the reverse direction (a
      roster entry for a world that no longer exists).
  - 🟡 **b1-B, step 2a: the world takes the haul off the run; the Router banks it.**
    `WorldActor::harvest_extractions` does the pure state mutation (backpack, pouches,
    looted gear come off the run and leave as `Banked`); the Router turns that into Vault
    rows because it owns Postgres and may await. The same split
    `WorldEffect::SmithJob` already makes, and the second of the two hard Router→world
    reaches removed. Verified by the real `qa/extraction` bot against Postgres
    (`extraction_banks_loot_into_the_vault`), not just unit tests — the code moved is
    exactly the path that puts loot in the Vault, and `qa/` is not in CI.
    **Remaining for b1-B — and NONE of it pays off until all of it is done**, which is
    why it wants to be one deliberate piece rather than the tail of a long session:
    - `form_run` builds the world and then reads it back to compose `run.started`. Under
      a task boundary the world composes it and it returns as an ordinary `Outgoing`.
    - The tick, `hibernate_worlds` and `publish_worlds` move INTO the world: it ticks,
      saves and publishes its own row.
    - `handle_client` becomes send-only; replies arrive later on the effect channel.
      Ordering is preserved by one channel per world.
    - Two small synchronous reads remain (`abandoned` on disconnect, `open_heat_tier`).
    Plus hub handoff. *(The admission queue and the dormancy catch-up
    below have since landed.)*
  - ✅ **BUILT — a dormant world catches up in CLOSED FORM, never by replaying ticks.**
    `WorldActor::advance_to(target)`, called the moment a world is stood back up (off
    disk, or after `dormant_after_ticks` evicted it). Measured: a simulated DAY of
    dormancy catches up in ~3 s, against the ~3.8 h replaying it would cost — held by
    `a_dormant_world_wakes_up_at_now` as a ratio-of-absurdity bound rather than a
    benchmark, since the box is shared.
    - **Wall-clock enters at exactly ONE place** — `WorldSave.updated_at_ms` (stamped by
      Postgres's own `now()` in the same statement, so it cannot disagree with the row)
      turned into a target tick at the world boundary. Everything past that line is a
      pure function of `(seed, tick)` again, so CANON §W2 survives and §W5 persistence
      stays two integers and a small delta.
    - **Only the Shift iterates**, and it must: `shift_region` picks least-recently-
      disturbed half the time, so order is history. Regrowth is `regrow(target)` in ONE
      call (it partitions on `now - felled_tick`, so it was already tick-absolute), and
      creature mending is rate × elapsed and saturating.
    - ⚠️ **`max_catchup_shifts` caps the REPLAY, never the SCHEDULE.** The generation
      counter advances over every Shift that landed — it is a pure function of the seed
      and must not desynchronise because of how much work we chose to do — and only the
      last N are applied, since an older Shift's re-scatter is largely overwritten by the
      newer ones on top of it. Held by
      `capping_the_replay_does_not_desynchronise_the_schedule`.
    - ⚠️ **The Force blast has nobody to hit, and that is load-bearing.** A live Shift
      damages the heroes standing in it; a dormant world has no divers *by definition* —
      that is why it is dormant — so that half is a no-op rather than something
      `advance_to` reimplements. **If a world ever sleeps with players in it, this is the
      first assumption that breaks.**
    - ⚠️ **An evicted world is stamped on the way out.** `world_save` leaves
      `updated_at_ms` at 0 because Postgres fills it in; the in-memory eviction path never
      goes through Postgres, and a 0 there reads as "asleep since 1970" — a fifty-six-year
      catch-up on the one task that owns every world.
    - *Ecology and raids still do not exist*, so what is built is the HOOK, not the
      contents: a new subsystem catches up by adding a pass to `advance_to`, and one that
      cannot supply a closed form has to declare its saturation horizon.
  - 🔴 *The original design note, for the record.* Asked for directly — a world asleep for a while should wake to
    "now", with its Shifts, regrowth, conflicts and (later) fields and raids having
    happened. Replaying the sim cannot do it, and the arithmetic is not close: the tick is
    100 ms and the measured creature step at d1300 (11,836 creatures) is **15.8 ms**, so
    | dormant | ticks | CPU to replay |
    |---|---|---|
    | 1 hour | 36,000 | **~9.5 min** |
    | 1 day | 864,000 | ~3.8 h |
    | 1 week | 6,048,000 | **~26 h** |
    — on a single-owner task that ticks nothing else meanwhile. An HOUR of dormancy is
    already an unacceptable login cost, so catch-up-by-stepping is dead at any dormancy
    worth having.
    - *Almost nothing needs stepping, which is what makes it tractable.* **Shifts** are
      already closed-form and already EXACT: `shift::land_tick(seed, g)` is pure in
      `(seed, g)` with no running state (its own doc notes a world left up for a *year*
      folds ~100k `u64` adds), so you enumerate the generations landing in
      `(last_tick, now]` and apply each — ~504 for a dormant week, each a section re-roll
      rather than a tick. This is the one subsystem you genuinely iterate, and you MUST:
      `shift_region` picks least-recently-disturbed half the time, so order is history and
      cannot be collapsed. **Regrowth / node re-stock / creature mending** are rate ×
      elapsed, clamped — and they SATURATE (`creature_regen_fraction_per_sec = 0.01` is a
      full heal in 100 s), so past ~2 minutes the answer is not an approximation, it is a
      fixed point. **Structures** fall out of the Shift enumeration for free: an anchor pays
      `shift_hold_damage_fraction` per Shift held, so ~4 held Shifts (~80 min) kills an
      untended one, deterministically.
    - *So the contract is a per-subsystem `advance_to(tick)`, and anything that cannot
      supply a closed form must declare a **saturation horizon** past which its state is a
      fixed point.* That is also what makes CAPPING the catch-up honest rather than a
      cheat — past a few days every rate has clamped and every untended structure has
      already fallen, so more dormancy changes nothing.
    - *And CANON §W2 survives it.* Wall-clock enters at exactly ONE place — converting
      elapsed real time into a target tick, at the world boundary, the same discipline that
      confines `MELD_*` reads there and keeps `meld-world` pure. Everything inside stays a
      pure function of `(seed, tick)`, so the same wake-time reproduces the same world and
      §W5 persistence stays two integers.
    - *Ecology (food, fields, population diffs) and raids do not exist yet* — Epic E is
      itself gated on this item — so what to build now is the HOOK, not the contents.
  - ✅ *"Let the player change the seed in town" — the multi-world slice above is what
    answered it.* Recorded here as it was written, because the reasoning is still the
    reason it could not be a button: a world **outlives its divers** (§W1) and holds
    player-built structures, so while there was exactly one live world a seed-change
    button did not reload *your* world, it destroyed *everyone's*. The non-destructive
    shape named below — `world_key = seed` plus hibernate-and-restore — is exactly what
    shipped. The seed as a readable NAME had already landed separately
    (`Started.world_seed` → the menu's Map column); what was missing was making it
    *choosable*, which `run.enter_maze { seed }` and `lobby.create { seed }` now are.
  - 🔴 *The original note, for the record.* Asked
    for as "it would cause a game reload"; in today's build it is heavier than that. A world
    **outlives its divers** by design (§W1) and holds player-built structures (BD-2
    buildings, BD-3 anchors, forward towns), and there is exactly one live world
    (`WORLD_KEY = "default"`, `world: Option<WorldActor>`) — so a seed-change button today
    does not reload *your* world, it destroys *everyone's*. The non-destructive shape is
    `world_key = seed` plus hibernate-and-restore (which already works), i.e. this item's
    multi-world slice. What ships ahead of it is the seed as a **readable name**: on the
    wire as the world's own fact and shown on the menu's Map column, so "come to world
    12345" is a thing a player can say.
- [ ] **SC-4 — Cross-process sim + gateways (only when one box can't hold it).**
  Keep the sim central/authoritative; push per-client fan-out to horizontally-scaled
  gateway processes next to the sockets. Determinism makes live instance migration
  a `serde` call; the 100 ms/15 s-ATB clock tolerates the extra hop. Scope as its
  own doc before building.

---

## Epic AX — Agent play (MCP)

Make **AI agents first-class players** via an MCP over the existing wire protocol.
MELDWORLD is an unusually good agent-play target: combat is **server-authoritative**
with a clean `meld-proto` C2S-intent / S2C-state boundary, there's already a **`qa/`
headless-bot framework** driving the real wire, the **turn-based ATB** (100 ms tick,
15 s window) needs *reasoning, not reflexes*, and the **async economy** (stalls,
bounty contracts) is built for offline actors. **PvE-only** (no player-vs-player)
keeps agent participation low-risk. Sequenced so the cheap QA layer lands over
today's protocol; the living-world layer follows **SC-3**. Focus **adventure first**,
then the rest.

- [x] **AX-6 — FIXED: the harness could not boot the levels it exists to measure, and the
  cause was a quadratic server pass, not the harness.** `new_game {start_level: 100}` never
  started. The obvious diagnosis was wrong twice over: world generation to d1269 takes **0.7s**,
  and a release build was no faster than debug. The real cause was `step_creatures`' **damage
  pass** ("adjacent hostile creatures trade blows") scanning every creature for every creature
  — at d1269 that is 10,650 creatures, so ~**113 million pair tests per 100 ms tick**, each one
  a *string* faction compare. Measured **1,708 ms a tick in release** against a 100 ms budget,
  on a single-task game loop, so `run.started` was never sent.
  - **It is the same bug as the one already fixed above it.** The *movement* pass carries a
    spatial grid and a comment saying it "was O(monsters²), which grew unbounded as the endless
    world streamed in". The damage pass **twenty lines below** was left as a full scan — this
    repo's signature failure mode: one rule, two call sites, one of them fixed.
  - **d1269: 1,708 ms → 7.5 ms a tick (228x). d308: 28.8 → 1.2 ms.** Verified end to end: a
    fresh binary boots `start_level: 100` and lands the party at d1269.
    `the_creature_step_stays_linear_in_the_creature_count` guards it as a *ratio* (8x the
    creatures must not cost 59x the time), since an absolute duration bound is either flaky or
    useless.
  - ⚠️ **This was never only a harness problem.** Every creature ever generated stays in the
    arena, so *any player* who walked out to d1269 met the same 1.7s tick. The deep world was
    unplayable for reasons that had nothing to do with balance — and because the harness could
    not boot there either, nothing could observe it. That is why every deep number in these
    docs came from the shallow end.
- [x] **AX-7 — A DISTANCE IS A RING, so the deep start was landing off the world's own
  route.** `MELD_START_LEVEL` streamed the frontier out and then set every avatar to
  `(reach, 0)`. WG-4 bends corridor y into an ANGLE, so a distance is a whole ring and
  `(reach, 0)` is one arbitrary point on it — while the clear path crosses that ring
  somewhere else entirely. Measured across five seeds at d1269, the old landing stood
  **600 to 1,811 units of arc** off the route. It now lands on `Arena::route_point_at`,
  which is the same lookup the Shift's rescue already used to find a region's entry
  (`region_entry` calls it now, rather than owning a second copy).
  - **What that made unreachable.** Everything the world anchors to its route, from a
    party started deep: the deep portal, the Gatekeeper standing in the pass — and the
    **end fight**. At seed 424242 / d1269 the bosses stand at angle **-87°** while the
    party stood at 0, roughly 1,700 units of arc away and far outside the interest cull, so
    `look` never saw them and `walk toward:<id>` could not steer at an entity absent from
    the snapshot (measured: 120 seconds of walking, zero units moved). That is why the end
    fight had never once been *played* — by the harness or by anyone — despite
    `MELD_END_FIGHT_AT` existing precisely to make it reachable.
  - ⚠️ **The flag still does not guarantee the fight is in front of you.** The end fight
    replaces the first *standard* spawn past its floor, and spawns scatter across the fan,
    so its angle is a roll of the dice: at floor 1269 it is 1,700u from the route landing,
    at 1300 it is **143u**, at 1330 it is 2,049u. Landing on the route is necessary and not
    sufficient. Placing the encounter *on* the route — the way the portal is — is the
    follow-up, and is a change to world generation rather than to a dev flag.
  - Two tests hold it: the landing is one of the route's own waypoints and sits at the
    depth that was asked for (checked in the CORRIDOR frame, since comparing raw world x is
    the exact mistake the fan punishes), and — kept deliberately — the naive `(reach, 0)`
    really is hundreds of units off-route, so if the fan is ever flattened the test says so
    instead of quietly preserving a fix nothing needs.
## Not on this roadmap yet (tracked elsewhere)

Endgame breadth — the Vanguard Board leaderboard, the infinite zone past d=5000,
Prestige auras, and seasonal wipes — is specced in
[`behaviors/endgame-seasons.md`](behaviors/endgame-seasons.md) and staged in
[`BUILD-PLAN.md`](BUILD-PLAN.md) M5, but is intentionally *after* the epics above.
Disconnect/resume, sleeping avatars, and wards
([`behaviors/disconnect-handling.md`](behaviors/disconnect-handling.md)) similarly
follow the core-loop work. Pull an item up into an epic here when it becomes the
next thing to build.

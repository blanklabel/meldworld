# AGENTS.md — AI Agent Context for MELDWORLD

> Symlinked as `CLAUDE.md` so Claude Code and other tools read the same file.
> This is the convention-of-record for any AI agent working in this repo. Keep it
> accurate; prune what isn't followed. For deep dives, read the spec docs linked
> in [Deep Dives](#deep-dives) — don't duplicate them here.

## What this is

**MELDWORLD** is an instanced, asynchronous MMO roguelite with turn-based **ATB**
combat, built **all-in-Rust** (server + Bevy client + shared wire types). The core
loop is **extract-or-die**: dive into a procedurally-generated maze from the Center
Hub, march outward through biome areas fighting creatures, and either extract your
loot at a portal (banked to a persistent Vault) or die and lose your backpack.
Difficulty, monster level, and loot scale purely with **distance** from the origin.

This started as an **architecture spike** and has grown into a working vertical
slice on the real stack — the core loop plus Last City, verticality, per-character
gear, and extraction all ship. Trust the **code** for what's live and the
[Golem board](#the-roadmap-is-the-golem-board) for what's next.

## Docs live in `docs/`

All design, spec, and planning docs live under [`docs/`](docs/) — start at its
index, [`docs/README.md`](docs/README.md). Only `AGENTS.md`/`CLAUDE.md` and the
repo `README.md` stay at the root. If you cite a doc in a code comment, use its
`docs/…` path.

## The roadmap is the Golem board

What we're building next lives **only** on the Golem board: project **Meldworld**
(`5c45f964-0b57-4957-8ad0-1199157efc63`), one task per item, named by a stable ID
(`DG-17`, `SOC-4`, …) and filed under a workstream. There is no roadmap file to keep in
step with it. **When you pick up work:**

- Claim its task (or post one, under the right workstream, with the next free ID for
  its epic); cite the **ID** in your branch name, commits and PR title.
- Attach the PR to the task, and update its `behaviors/`/`interfaces/` spec if
  observable behavior changed.
- Submit the task when the PR merges. That is what marks it done.
- The first release is **dungeon mode**, so the dungeon workstreams come before
  *World mode (future release)*.

[`docs/ROADMAP.md`](docs/ROADMAP.md) is **frozen history**: the worklist as it stood
when the board took over, with the measured notes behind every finished item. Many
board tasks still point at an entry there for background. Read it; never add to it or
tick it.

## Spec hierarchy — read this before changing behavior

Behavior is specified top-down; **on conflict, the higher doc wins**:

1. [`GDD.md`](docs/GDD.md) — the game design vision (source of truth for *intent*).
2. [`CANON.md`](docs/CANON.md) — authoritative resolutions of every gap/ambiguity/name in the GDD. **CANON wins over GDD.** Names, enums, formulas, and `[TUNABLE]` constants live here. If you're implementing a rule, find its CANON §/D-number.
3. [`behaviors/`](docs/behaviors/) + [`interfaces/`](docs/interfaces/) — the spec: observable behavior (behaviors) and wire/data contracts (interfaces). Each references its CANON source.
4. [`BUILD-PLAN.md`](docs/BUILD-PLAN.md) — milestones (M0–M…) and task IDs (T1–T6) the code is executed against.

*What to build next* comes from the Golem board (above); the
four docs here specify *how it must behave*. When you add or change a gameplay
rule, cite its spec (`combat-atb.md`, `CANON §B`, etc.) in the code comment, as the
existing code does.

## Workspace layout

Cargo workspace; the Bevy client is a **separate workspace** under `client/`
(sharing only `meld-proto`) so its heavy Bevy deps don't burden the server.

```
shared/meld-proto/          wire types: envelope {type,seq,ts,payload}, C2S/S2C messages,
                            HTTP DTOs, enums, validators, golden round-trip tests
balance/balance.toml        EVERY [TUNABLE] constant — no gameplay literal lives in code
server/crates/
  meld-balance/             typed balance.toml loader (Balance struct)
  meld-db/                  Postgres persistence (accounts + bcrypt, Vault, gear, meld-skills)
  meld-api/                 HTTP API (axum): auth, players/me, realtime-ticket mint, vault/crafting
  meld-battle/              server-authoritative ATB engine (100 ms tick) — pure, deterministic, no I/O
  meld-world/               overworld: seeded procedural areas, monster placement, movement, touch
  meld-run/                 run/instance lifecycle + battle assembly (party → Fighters)
  meld-server/              WS gateway + session handshake + the authoritative game loop + HTTP mount
client/crates/meld-client/  Bevy client (native); screens: Join → Overworld → Battle → Ended
qa/                         headless bot framework + Postgres-backed conformance/integration tests (T6)
```

The authoritative game loop is [`meld-server/src/game.rs`](server/crates/meld-server/src/game.rs):
one Tokio task owns all ephemeral state (sessions + every live world), is fed
`ServerEvent`s over an mpsc channel, advances the ATB on the 100 ms tick, and fans
authoritative `*.*` messages back per session. **Exactly one task touches the state, so
there are no locks** (CANON §S).

**THERE ARE MANY WORLDS, AND A WORLD'S NAME IS ITS SEED** (`SC-3`, CANON §W1). `GameState`
is the **Router** — sessions, lobbies, routing — and `worlds: HashMap<String, WorldActor>`
is the shard table; a world's key is its seed in decimal, and a guided corridor is the same
seed in its own namespace (`tutorial:<seed>`) so onboarding and a persistent world can never
collide on one key. Still ONE task: it ticks N worlds, so the no-locks invariant is untouched.
⚠️ **An UNNAMED dive is a matchmaking request, not a request for solitude.** `choose_world`
packs unnamed divers into the fullest world with room; only a NAMED seed shards. Rolling a
private world per unnamed diver compiles, passes every isolation test, and quietly stops the
game being multiplayer for everyone who has not been told seeds exist — which is every `qa/`
bot that meets another one.
⚠️ **Reach a world through `world_of` / `world_of_mut`, never by picking one out of the
map.** "The world" stopped being a thing that exists the moment there were two, and a
handler that grabs an arbitrary entry is a player acting on somebody else's world. The
routing entry is `Session.world: Option<String>` — it was `in_instance: bool`, which was
honest with one world and is a routing bug with two, since every world-bound handler would
have to guess which world the caller meant. It is also what scopes party chat: the `Party`
channel filtered on `in_instance == in_instance` ("are we both in some run"), so two parties
in different seeds heard each other.
**THE WORLDS ARE BROWSABLE, AND OCCUPANCY IS WHY** (`SC-9`). `GET /v1/worlds` merges the
live worlds with the hibernated ones; the lobby screen lists them and a number key fills
the World field. The loop publishes occupancy into `meld_api::WorldBoard`
(`Arc<RwLock<..>>`) each tick and the HTTP handler reads it — a SNAPSHOT, never a query,
because answering an HTTP request by asking the loop would put a round-trip on the task
that must never wait. ⚠️ **It is a cache and may be a tick stale**: fine for choosing a
world, never for a decision the loop owns. Admission goes through `form_run`, always.

**A FULL WORLD QUEUES; IT DOES NOT REFUSE** (CANON §W1) — a world holds unique
player-built structures, so it can never be auto-forked into a second copy under the same
name. ⚠️ Three rules the queue only works because of: `fits` counts the people already
WAITING against the cap (a fresh arrival that checked only live occupancy would walk past
the line into the seat it was waiting for); the head of the line either goes in or nobody
does (skipping a party of four to admit a solo starves the big group on a world with solo
churn); and **only a NAMED world queues**, because an unnamed dive already overflowed into
a world with room and putting them in a line for one particular place answers a question
they did not ask. `drain_queue` is the ONLY admission path once a seat frees.

⚠️ **Anything that reads the world from a player id needs that player's SESSION to still
exist.** The `Disconnected` arm removed the session before doing its world work, which was
free while the world was a field on the Router and silently skipped the abandoned-run
ephemeral burn once it was not.
A world **outlives its divers** (§W1) but not forever: an empty one hibernates out of memory
after `[world_persist] dormant_after_ticks`, because the creature step is the expensive half
of a tick and does not care whether anybody is watching. It wakes at **now**, in CLOSED FORM
(`WorldActor::advance_to`) — replaying a dormant day would be ~3.8 h of CPU on the one task
and it costs ~3 s instead. Only the Shift iterates (its order is history); regrowth is
`regrow(target)` in one call and mending is rate × elapsed and saturating.
⚠️ **Wall-clock enters at exactly ONE place** — `WorldSave.updated_at_ms` becoming a target
tick at the world boundary — so CANON §W2 holds and everything past that line is a pure
function of `(seed, tick)`. A NEW subsystem catches up by adding a pass to `advance_to`, and
one that cannot supply a closed form must declare its saturation horizon.
⚠️ **`max_catchup_shifts` caps the REPLAY, never the SCHEDULE**: the generation counter
advances over every Shift that landed, or the world comes back on a different calendar than
one that never slept.
⚠️ **A dormant world has no divers by definition, so a Shift's Force blast has nobody to hit
** — `advance_to` leans on that rather than reimplementing it. If a world ever sleeps with
players in it, that is the first assumption to break.

## How to run

A `Makefile` wraps the Postgres + server + client wiring:

```sh
make play         # boot Postgres (your saves) + server + the native window (assets PACKED, release)
make play-dev     # same, but a debug build that hot-reloads loose assets from disk (dev loop)
make play-solo    # self-contained native window: server baked in, no Postgres, no setup
make dist         # build the shippable single-file QA binary (server + assets embedded)
make release VERSION=v0.1.0   # tag latest main + push → CI builds win/mac/linux + cuts a Release
make smoke        # headless: drive the whole loop through the real client netcode (exits 0 on victory)
make server       # server only
make test         # the Postgres-backed QA suite
make stop         # stop the local server (Postgres left running, reused across runs)
make help         # list every task
```

### On Windows

- **`make play` needs `MELD_PGSOCK` set to a native Windows path**, e.g.
  `MELD_PGSOCK=C:/code/meldworld/target/pg-sock make play`. `serve.sh` defaults the Postgres
  socket directory to `/tmp/meldworld-pg`, and that path sits inside the `-o "-p … -k …"`
  argument handed to `pg_ctl`, so Git Bash never translates it and native `postgres.exe`
  fails with *could not create lock file "/tmp/meldworld-pg/.s.PGSQL.5433.lock"*.
- **Never force the DX12 backend (`WGPU_BACKEND=dx12`).** Without `dxcompiler.dll` beside
  the game, Bevy falls back to the **FXC** shader compiler, which compiles this game's
  pipelines for **about two minutes on every launch**, with nothing cached between runs:
  black screen, then sky only, then the world popping in piece by piece, the ground last.
  Measured on an i5-10300H/RTX 3050 laptop, same build: DX12 still had not drawn the
  ground at +115 s and ran at ~15 FPS; the default, **Vulkan**, drew the whole world by
  +8 s and ran at ~75 FPS with no stalls. Leave the backend alone and wgpu picks Vulkan.
  (DX12 had been forced to dodge a Vulkan "Out of Memory" crash; that was VRAM exhausted
  by the whole art library loading at startup, and is fixed.)
- **Don't build while a Postgres-backed game is running.** A heavy compile has taken the
  throwaway Postgres down mid-session with `0xC0000142` (`STATUS_DLL_INIT_FAILED`), after
  which every login is an internal server error. Stop it first
  (`pg_ctl -D target/pg stop -m fast`); `serve.sh` restarts it on the next `make play`.
- **`Can't select current monitor on window creation` is harmless** and fires every launch.

### Self-contained QA / demo binary (`make dist` / `make play-solo`)

For handing the game to someone who just wants to *play it* — remote QA, a
demo — there is a single-file native build that needs **no Postgres, no server
process, no Rust toolchain, and no files beside it**. `make dist` produces one
executable (`dist/meldworld-<os>-<arch>`); the tester runs it and the game window
opens. `make play-solo` builds and runs it in place for a quick local try.

It's the `meld-client` binary built with the `embedded-server` feature (native
only): `main()` boots the whole authoritative server on a background thread with
an **in-memory** DB ([`meld-db`](server/crates/meld-db/src/lib.rs) `Backend::Mem`,
selected by a `memory://` URL) and the **embedded** balance
([`meld-balance`](server/crates/meld-balance/src/lib.rs) `EMBEDDED_DEFAULT`), on
an ephemeral localhost port; [`bevy_embedded_assets`](client/crates/meld-client/src/main.rs)
bakes all 84 MB of assets into the file. Everything is **ephemeral** — accounts,
Vault, progression live in RAM and reset on exit (a clean slate every launch),
which is what you want for QA. The party/flag env vars (`MELD_PARTY`,
`MELD_CLASS`, `MELD_AUTOPLAY`) still apply. This does **not** touch the normal
server/Postgres path — default builds are unchanged.

`make dist` builds for the host OS/arch only. For **cross-platform** binaries
(Windows `.exe`, macOS, Linux on x86-64 and ARM64) there's a `dist` GitHub Actions workflow
([`.github/workflows/dist.yml`](.github/workflows/dist.yml)) that runs the same
`embedded-server` release build on each native runner — no flaky cross-compiling. It also builds
the phone apps (below).
It runs on every merge to `main` (binaries are downloadable run artifacts — the
"latest main" build), on demand from the Actions tab ("dist" → "Run workflow"),
and on a `v*` tag (which also attaches every platform's file to a GitHub Release, and makes none if one of them failed).
`make release VERSION=v0.1.0` is the one-liner for the tag path: it tags the
latest `origin/main` and pushes, and CI does the rest.

**The phone apps** are the same game with its server inside (`own-server`), and their assets
beside it as files. `client/scripts/build_android.sh` makes the APK from the `meld-android` crate,
which lists its own dependencies, so a new one in `meld-client` goes there too.
`client/scripts/build_ios.sh sim|device` makes an app for the simulator or an unsigned `.ipa`, which a
phone refuses until it is signed. A crate with no phone support belongs in `meld-client`'s
`cfg(not(any(target_os = "android", target_os = "ios")))` list. With no name or password, Play
starts as a guest on the phone's own server, unless somebody typed in another one. A phone's keyboard comes up only for a box marked
`TypingBox` ([`phone_keys.rs`](client/crates/meld-client/src/phone_keys.rs), `SC-31`), which also keeps the box
above the keyboard and turns what is written into keys, so a new box needs the marker and no more.

**Which server the game plays on** is decided in [`server.rs`](client/crates/meld-client/src/server.rs)
(`SC-20`): `MELD_SERVER`, else the Server box as somebody last changed it, else the `MELD_DEFAULT_SERVER`
it was built with, else our own `play.meldworld.net` in a build with its own server (`SC-33`), else this computer.
Such a build starts its own server unless `MELD_SERVER` names another one on this computer, and plays
there as a guest when no name is typed. Autoplay and capture runs never read or keep the box, and never go to our server. Addresses are read by
`meld_proto::address`, for the game and for agents alike. Only certificates from public authorities are
trusted, so a home-made one is refused.

**The public server** is packed by `make host-package` from [`host/`](host/) and run as
[`docs/hosting.md`](docs/hosting.md) says. It is closed to addresses not in `MELD_ALLOWED`, because
sign-up has no limit yet. Asked to stop, the server ends without ending anybody's run as a death and
waits for what the loop queued to be saved, so a new write belongs in `DbWrite` or an awaited call,
never in a loose `tokio::spawn`.

**There is no browser client.** The wasm build is removed — `make play` runs the
NATIVE window against a local server, and every dev/QA toggle is a `MELD_*` env var
(the `?query=` half of each flag went with it). `make play`/`make play-dev` need a
local Postgres (`initdb`/`pg_ctl`/`createdb` on PATH); `make play-solo` needs
nothing but the Rust toolchain.

**[E] is the one interact key** on the overworld — it does whatever is in reach
(gather a node, open a chest, descend an entrance, extract at the deep portal, join a
nearby fight) and stops a channel if one is running. Priority is urgency then
proximity: a teammate's fight outranks scenery because it closes. The HUD shows a
prompt *only* when something is in reach, plus a **progress bar** that fills once per
channel payout (per unit while gathering, once while extracting — `fill_ms` on
`run.channel_started`). Touch gets the same thing as one contextual **Interact** button
that hides when nothing is in reach.
**[V] WATCHES** a fight in reach instead of entering it (`SOC-3`) — its own key rather than
a rung on `[E]`, because `[E]` already *joins* and the two are opposite decisions: joining
puts your heroes in the queue and can kill them, watching costs nothing. Collapsing them
onto one key would mean a player who wanted to look walked into a fight instead.

**A HARVEST BANKS ONE UNIT PER TICK AS ITS OWN STACK.** `advance_harvests` pushes rather
than merging, so ore you just dug up is six stacks of one and never one stack of six.
Anything that spends materials must therefore sum **across stacks** (`spend_material`) —
looking for a single stack holding the whole cost is what made a 6-ore structure and a
3-ore field forge both unbuildable from freshly-gathered ore, while refusing a player who
was carrying exactly enough. One KIND though, never a mix: a structure records what it was
built from so packing it down hands back the same stock.

**Field stations (MS-1).** Raising one **takes time**: it is a channel like harvesting
(`[forge] station_setup_ms`), the stock is spent up front, and stepping away loses the
work — so where and when you build is a real decision. Packing one up is its own channel
and hands back part of the stock, and only its owner may do it. A crafter who carries the
stock can raise a bench in the maze from the menu's **Map** column — a smith's **forge** (ore, gated on Forging) or a Keeper's
**alembic** (reagents, gated on Alchemy). It then stands in the world for everyone
(`station:<kind>:<jobs>`), and **anyone** standing at it can ask for work with `[E]`: the
**station owner's** skill is what the job is done at and takes the XP, while the piece and
the stock are always the requester's — ownership never moves. The work is **played**
([`smithy.rs`](client/crates/meld-client/src/smithy.rs), graded by `meld_proto::realtime::TempoBand::landed`):
making a piece is bellows, hammer, quench, mending one is closing cracks, and how it went decides
what it is worth. In town a player makes and mends by hand for very little, or pays the smith for a
plain job with nothing to play (`DG-147`). `MELD_HEAT=1` opens a sample. Deeper work is harder; the
crafter's own level and every other **Smithwright** (at a forge) or **Keeper** (at a
still) in the party make it easier again. The bench's temporary boon is its own prompt and
its own button — **[N]** asks for a smith's **edge** on a worn piece or a Keeper's
**tonic** for the whole party, both lasting the dive and no longer. A set-up alembic also
radiates a **regen field** over anyone standing near it.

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
capstone, so a party that lost a hero at level 20 had nothing but a rare Waking Salt drop.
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

**A condition repaints the readout.** Statuses are not just icons: a hero's cell and a
creature's HP bar take the condition's colour, from a palette named after things rather than
built from primaries — poison purple, marked mustard, slow blue sage, rage red for
**afflictions**; barrier steel blue, regen rosemary green for **boons**. Warm-to-sour means
something is being done TO you, cool herb/metal means something is helping, so a glance sorts
the party before you read a word. An affliction outranks a boon, and being hit or being the
active hero outranks both. `condition_tint` owns it; anything the engine slows (`web`/`chill`/
`bind`) also wears a **snail**, because a crawling gauge with no icon was indistinguishable
from a slow one. The **fighter itself** wears the colour too, as a rim around its own sprite
(`update_condition_rims`) — the tint on the party strip alone went unnoticed in play, because
in a fight the eye is on the arena.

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

**DELVE RULES FROM PLAY** (`DG-112` to `DG-117`, `DG-122`, `behaviors/dungeons.md`): every floor with a pack has
an elite; chests come red and blue as they do in the open world; stairs between floors only go down; a
boss leaves gear every time and goes on striking through its own moves; a fading creature creeps along
the bar and may only do what hurts nobody; and a pack does not see behind itself until it is after
somebody, which is the only way to surprise one.

**AN ELITE WEARS WHAT IT IS** (`DG-202`, [`elites.rs`](client/crates/meld-client/src/elites.rs)): its twist
(Swift, Brutal, ...) picks its colors, and the element its kind fights with goes round it and lights the floor.
Regenerating, Burning and Poisonous do something in the fight (`DG-206`, `meld_battle::kindled`), and only a
dungeon's elites have them. A new twist goes in `meld_proto::elites::TWISTS` and needs colors and an effect; a
new creature that burns, poisons, freezes or shocks goes in `element_of`.
`MELD_BATTLE=elite:Swift+dune_wyrm,+sporeling` shows up to three, and `MELD_DELVE_FLOOR=d<N>:elite` starts beside a
floor's own.

**A HERO'S DEATH IS WHAT COSTS YOU, NOT THE RUN'S.** The durability tax is charged per
FALL on that hero's own equipped insured pieces (`insured_death_decay`, CANON D6), so a
party that loses a hero and wins anyway still pays — which is what makes repair a standing
cost rather than a bill only a lost dive presents. It used to fire on the run's terminal
transition and chew *every* hero's kit, so a careful player never met the sink at all. A
**wipe is not a case**: it is four heroes falling, so the whole-player path is gone rather
than sitting beside the new one and billing the same deaths twice. A fall is **counted** by
the engine at the one Ko point (`Battle::fall`), never inferred from `hp == 0` at battle
end — that read cannot tell a hero raised and killed again (pays twice, compounding) from
one who fell once, calls a hero still down from the *last* fight a fresh casualty, and
counts a party that **fled** as dead, since fleeing clears `alive` with everyone alive. The
two deaths with no battle to end — a dungeon trap and a Shift's Force blast — credit the
same tax through the same write.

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

⚠️ **AN AFFIX ON GEAR YOU FOUND THIS DIVE USED TO DO NOTHING.** The fold from affixes to
stats lived in `meld-db`, so it only ever ran on VAULT rows; run loot reached the fight
through `effective_gear_bonus`, which copied `atk`/`def`/`spd` and dropped everything else —
no brand, no ward, no synergy, no keyword, for the whole dive you were carrying the piece.
Worst for the **EPHEMERAL** tier, which only ever exists inside a run and burns on the way
home: its entire affix payload, the widest in the game, could never once apply. It is one
function now (`meld_proto::equipment::fold_affixes`) called by both paths, and a weapon found
this dive contributes its FAMILY too, or a bow you just picked up does not reach. Same shape
as the twice-declared `GearBonus` below: a property that reaches the Vault and not the fight.

**`equipped_hero_slot` DOES NOT SAY A PIECE IS WORN** (`DG-73`). A found piece takes the slot and
the stored one keeps its hero while it is set aside, so the menus ask `overlays::wearing`, which
follows the server's `without_displaced`. The starting kit is one "Novice Blade" for every class;
`icons::piece` names and draws it as what its wearer really holds, and it fights as that too
(`equipment::starter_weapon`, `DG-75`).

**AN AFFIX POOL WITH NOTHING RARE IN IT HAS NOTHING TO CHASE.** Draws are **weighted** by
affix class (`[affix] weight_stat` … `weight_synergy`) and taken **without replacement**.
Both halves were wrong: a uniform pool put every reachable key on 32-34% of a deep
legendary, so `brand` — which decides what damage type your attacks ARE — was exactly as
common as `masterwork`, extra durability; and the loop `continue`d past a duplicate key,
silently eating the line, so a nominal 5 delivered 4.29 and the gap grew with the count.
Filler sits at 1.0 and the build-defining classes below it, which puts an element at ~13%
and a keyword or synergy at ~9% of a standard legendary. The test asserts the **ordering**,
never the rates — the weights are `[TUNABLE]` and the shape is the rule.

**EVERY FIELDABLE CLASS HAS EXACTLY ONE KEYWORD AFFIX**, and each lands on a state the
engine already models rather than new machinery: the Explorer's `pace_setter` (gauge
part-filled at battle start), the Hunter's `adrenaline_primed`, the Psyker's `focus_slot`,
the Resonant's `mender_regen` (points of max HP on its innate regen — the only innate regen
in the game), the Shifter's `runner_dodge` (PERMANENT dodge, not the decaying Evasion boon
anyone can roll), the Phoenix Guard's `undead_bane` (read off the ATTACKER, since it is the
wearer's zeal), the Smithwright's `tempered_start` (walks in already Tempered) and the
Keeper's `grafted_bloom` (spell power, because its damage rides Mnd). It was a two-class
feature for a long time, so six of eight classes drew from a pool with no twist in it at
all; `every_class_has_exactly_one_keyword_affix` reads the roster rather than a list.

**EPHEMERAL IS THE BUILD-DEFINING TIER, AND IT BURNS TWICE.** It goes when you reach the
city (any way home — extract, walk in, or abandon) **and when the hero wearing it falls**,
which is the same trigger `GR-2`'s durability tax uses. That double risk is what pays for
what it grants: `[affix] count_ephemeral_bonus` extra affixes on top of its rarity's count,
so the tier's gift is **width** — the widest build in the game, holdable for one dive, on a
hero that survives — rather than the bigger single number `ephemeral_power_mult` already
gave it. An ephemeral piece is **never Common** (structural, not a tunable: a common carries
zero affixes, and a piece that burns twice for one inflated stat is worse than the drop
beside it). The per-fall burn is RUN-side (`PlayerRun::burn_equipped_ephemeral`) because gear
found this dive does not reach the `gear` table until extraction — the piece it matters most
for lives only in the run — and it takes **that hero's own equipped pieces only**. Every
surface that reports a fall names what burned (`GearWorn.ephemeral_burned`): a cost the
player is never shown reads as the game cheating, and this is the largest one in the game.

**A GEAR DROP IS ROLLED FOR A CLASS SOMEBODY CAN PLAY.** `meld_world::CLASS_KEYS` is the pool
`roll_creature_loot` picks a drop's `class_key` from, and every drop is class-LOCKED
(`can_wear` refuses another class's piece), so the pool and the fieldable roster have to be
the same set. They were not: it held five classes with no kit, no stats and no unlock
(`dragoon`, `sage`, `ranger`, `alchemist_knight`, `bard`) and **omitted the Hunter** — so five
drops in twelve were wearable by nobody alive, a Hunter hero could never find a single piece
of gear, and a synergy affix could name a `bard` ally that can never be in a party. It is the
eight fieldable classes now, held against `meld_proto::unlocks` by
`every_fieldable_class_can_find_gear` (which also refuses a class with no authored nouns, or
its drops are all called "Trinket"). A class added to the roster and not here is a hero that
can never find loot.

⚠️ **`GearBonus` is defined TWICE** — `meld_db::GearBonus` and `meld_run::GearBonus`, bridged
by `effective_gear_bonus`. A property added to one and not the other is a bow that reaches in
the Vault and not in the fight.

⚠️ **A CREATURE DOES NOT SCALE TO THE PARTY FACING IT, AND THIS FILE USED TO SAY IT DID.**
`encounter_party_scale` ([1.0, 1.9, 3.0, 4.4] on creature HP, indexed by hero count) is
**retired**. A creature's HP, attack, defence, speed and XP are fixed by its LEVEL, which is
fixed by its DISTANCE — and nothing anywhere reads how many heroes are standing in front of
it (`a_creature_is_the_same_creature_however_many_heroes_face_it`,
`nothing_about_the_party_reaches_the_creature_it_is_fighting`).

The old argument was that four heroes bring four times the damage, so a flat encounter makes a
full party's fights the shortest in the game. That is true, and **it is fine — a shorter fight
is what mustering buys.** Scaling the world to the party is what made depth mean less every
time a hero was added, and depth is the only difficulty axis this game has. So the early game
IS easy, and it balances later because you have to walk further to find anything.

**THE PARTY SLOTS ARE ONE LADDER** (`DG-107`): any ONE hero at level 10, 20 and 30 opens the second,
third and fourth. Never ask for several heroes at a level to open a slot: encounter XP is a fixed
pool split among whoever stands, so a bar for N heroes costs N times the fights. The last stand on
the Sunken Garden's floor 6 gives no slot; it opens The Underfold (`delve_underfold`), and a party
gets there with four.

**NOBODY DIES IN THE SUNKEN GARDEN BEFORE ITS LAST FIGHT** (`DG-180`, `meld_battle::guardian`): Tansy stands a
party up again, in a fight or on a trap, and says what it did wrong (`what_went_wrong.rs`). A finished
garden can be played again as a new account has it (`DG-181`, `run.enter_maze { replay }`); anything a
delve saves about the account's heroes or their gear goes through `WorldActor::write_for`, which
keeps a replay's to itself.

**The two crafters are earned by gathering, and a delve is enough** (`DG-166`): any ore earns the
Smithwright, emptying one node earns the Keeper. Both need the third slot first.

**IN A DELVE, STORED GEAR STAYS IN THE VAULT** (`DG-152`, `meld_api::Carried`). A party has what it came
down wearing; the Vault clerk on a shop floor puts things in and takes them out for a fee by their worth.
Any new way to equip Vault gear must ask `Carried::left_behind`, or it is a way round the fee.

**A slot can bring somebody with it, in the middle of the dive** (`unlocks::JOINERS`,
`game/joiners.rs`, `joining.rs`). In the garden each of the three is met in the middle of something
instead (`DG-126`, a floor's `meet`): a Resonant runs into floor 3's boss fight, a Hunter is already
fighting floor 4's elite, a Shifter stops the party at a trap on floor 5. Anything kept per hero has to grow in
`WorldActor::take_seat`, and a new list of them that does not is a hero with no health, no row or no
pouch.

**SO WHEN DO YOU REALLY NEED FOUR HEROES? MEASURED: AROUND d300 / LEVEL 24.**
`party_size_sweep` plays the real encounter the world generates nearest a ring, at the level
that depth grants, over FIVE worlds per cell — ungeared, no potions, attack-only, so read
every number as a FLOOR (gear is ~3.5x survivability and the starting kit ~42% more
effective HP again):

| depth | lvl | foes | 1 hero | 2 | 3 | 4 |
|---|---|---|---|---|---|---|
| 25-100 | 3-9 | 1 | won 5/5, 88-92% left | 5/5 | 5/5 | 5/5, ~100% |
| 150 | 13 | 1 | 4/5, 60% | 4/5, 74% | 4/5, 87% | **5/5, 96%** |
| 200 | 17 | 2 | 4/5, 42% | 5/5, 58% | 5/5, 82% | **5/5, 93%** |
| **300** | **24** | **3** | **0/5** | 3/5 | 3/5 | **5/5, 92%** |
| 400+ | 32+ | 4-5 | 0/5 | 0-1/5 | 0-2/5 | 1-4/5 |

The shape: **the first 100 tiles are a solo game**, one hero clears everything at ~90% health.
**d150-200 is where a lone hero starts losing fights** — still winnable, but on 42% health
against a party of four's 93%. **d300 is the wall**: a lone hero wins nothing, and only a full
party clears it comfortably. Past d400 the floor policy loses at every size, which is where
gear, skills and potions stop being optional rather than where the game ends.

⚠️ **The sweep levels the party WITH the depth (`base_run_level`), and real play does not.**
A continuous expedition reaches ~d1150 at level ~43, so a real player at d1200 is roughly
half the level this table assumes. The real wall arrives EARLIER than d300 for anyone who
walked there. ⚠️ And five seeds is not optional: the first cut sampled one world per depth
and read as non-monotonic (d400 lost at every size while d600 and d800 won), because which
species and formation stand nearest a ring is a coin toss — the same lesson recorded twice
below for world geometry.

**The XP split is what keeps it honest.** A fixed creature pays a fixed pool, divided among the
heroes still STANDING: a lone hero kills it in four times the turns for four times the share,
so **XP per hero per unit of real time is identical at every party size**. Only fight LENGTH
moves. ⚠️ `fights_per_level` therefore reads as a hero's own effort — a full party needs four
times the fights, each about a quarter as long.

⚠️ **RETIRING IT MOVED EVERY AUTHORED BOSS NUMBER, and forgetting that would have been the
regression.** Gatekeepers and the end fight were tuned by PLAYING them with a party of four,
which met the 4.4x on top — so leaving those constants alone would have made the apex a
quarter of the fight it was measured to be. The old full-party multiple is folded into the
authored numbers instead (`gatekeeper_hp_mult` 5.0 → 22.0, `end_fight_boss_hp` 1000 → 4400),
where it now says what it means: **this is how big the boss IS**. Depth escalates it from
there. It is the same declaration `warbands` already makes one tier up — a boss says how many
parties it is for, and a lone hero loses to a Gatekeeper because they brought one hero, not
because the world resized itself down to meet them.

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
gear-gate problem below: ability damage skips `def` entirely but always passes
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

⚠️ **`ward` from Mnd alone makes LEVEL the elemental defence, which is why the Aegis affix
matters.** Measured on
the end fight, adding ward took the geared party from 33 hero-turns to 43 (+30% survival) —
real, and it applies equally to a party wearing nothing, because Mnd does not come from loot.
Gear now gates *physical* ability damage through `def`; for gear to gate the elemental half it
needs a **ward affix**, which does not exist yet. That is the remaining piece of `EW-0`'s
gear-check story.

⚠️ **THIS PARAGRAPH USED TO SAY ABILITIES BYPASS ARMOUR. THEY DO NOT — verify against
the code, not against this file.** Every damage path except two goes through
`apply_ability_damage`, which subtracts `def` for physical types and **`ward`** for
everything elemental or psychic, then applies the target's `damage_modifiers`. The two
exceptions are deliberate and narrow: a **basic attack** subtracts `def` itself inside
`physical_hit`, and a **burn/poison DoT** is a fraction of the victim's OWN max HP, already
scaled to the target. Creature abilities are not an exception — they route through
`apply_ability_damage` like everything else.

**MEASURED, with the flag working** (`mcp/`, seed 424242, level-25 party, same two
`forest_bloom_stalker` at d308, `kit` policy):

| | ungeared | tier-32 |
|---|---|---|
| hero-turns | 85 | **47** |
| HP lost | 376 | **172** |
| heroes down | 1 | 0 |
| outcome | losing, boss at 72% | **victory** |

The decisive line is the same all-enemy ability landing on the same four heroes: **`-25, -26,
-7, -13` ungeared against `-0, -0, -7, -0` geared.** Gear does not merely blunt ability
damage, it can null it — and the per-hero spread tracks each one's own `def`/`ward`, which is
the mitigation visibly working target by target.

**How the false claim survived is the lesson.** Its evidence was "an ungeared level-100 party
lasted 26 hero-turns to a geared party's 25" — taken through `MELD_GEAR_TIER` while that flag
was **inert**: `flush_gear_loads` mirrored the empty Vault over the dressing a tick later, so
*both* sides of that comparison were undressed. A broken instrument produced a number, the
number became a documented rule, and the rule justified not looking again. Two errors holding
each other up, and the pair survived several releases.

⚠️ **The numbers above are from d308, and until `AX-6` the deep end could not be reached
at all — by the harness OR by a player.** `new_game {start_level: 100}` never booted, and the
cause was not the harness: `step_creatures`' **damage pass** scanned every creature for every
creature, so at d1269 (10,650 creatures, all of them retained because the world streams
outward without bound) that was ~113 million pair tests per 100 ms tick and **1,708 ms a tick
in release** on a single-task loop. Now 7.5 ms. **It was the same bug as the one already fixed
in the movement pass twenty lines above it** — one rule, two call sites, one fixed.
`the_creature_step_stays_linear_in_the_creature_count` holds the scaling as a ratio.

**MEASURED AT LEVEL 100 once it booted** (`mcp/`, seed 424242, d1269, the same seeded
`bog_stinger` pack — a 4,550 HP minion beside a 17,213 HP leader — `kit` policy):

| | ungeared | tier-32 |
|---|---|---|
| hero-turns | 62 | **40** |
| HP lost | **641** | **173** |
| heroes lost | 1 (the psyker) | 0 |
| outcome | victory | victory |

**3.7x less damage taken**, which corroborates `EW-0`'s long-standing "gear buys 3.5x
survivability" — a claim that was *right all along* and could not be checked until the deep
world became enterable. Set against the stale note it replaces ("ungeared 26 hero-turns to a
geared 25"), the real figures are 62 against 40 turns and a 3.7x damage gap.

The lesson worth keeping: a deep measurement had never been taken because the deep world
could not be *entered*, and that is why every number in this file about deep content came from
the shallow end. Any deep claim written before `AX-6` should be re-measured rather than
trusted — including the ones in this file.

**AND THE END FIGHT HAS NOW BEEN FOUGHT** — the first time, by anyone. Reaching it took two
more fixes (`AX-7`): the deep start landed 600-1,811 units of arc off the world's own route,
and `MELD_END_FIGHT_AT` did not compose with `MELD_START_LEVEL` (the frontier pump streamed
with the un-overridden balance, so the fight went to d3200 whatever the flag asked for).
Level-100 party, seed 424242, the three bosses at d1300, `kit` policy:

| | ungeared | tier-32 |
|---|---|---|
| hero-turns | 23 | 20 |
| HP lost | **2,141 — the whole party** | **624 of 2,141** |
| outcome | **DEFEAT** | **victory, 71% HP left** |

The gear check is the decisive fact about this encounter: the same party against the same
three bosses loses everything undressed and wins comfortably dressed. ⚠️ It is the authored
STATS at a shallower level, though, not the whole authored fight — `set_piece` fixes hp/atk/xp
absolutely, but `def`/`ward`/speed still ride the placement distance and the deep-gated
abilities come online by monster level, so the real d3200 bosses carry ~1.7x the defence
(`(1 + d/500)^0.7`: 4.15 against 2.45). Treat the table as a **lower bound**.

**A RAID BOSS DECLARES HOW MANY PARTIES IT IS FOR.** `gatekeeper_hp_mult` was 10x and
commented "sized to the party over a merge", so every gatekeeper was secretly a four-party
boss and none of them said so — measured, a level-40 party ground a 66,792 HP gatekeeper for
**464 turns**. The scale is declared now ([`meld_proto::warbands`](shared/meld-proto/src/warbands.rs)):
1 party unlabelled, **Colossus** (2), **Leviathan** (3), **Worldbreaker** (4), capped there
because `merge_cap_parties` is 4. ONE number is the source of both the size and
the name, so they cannot disagree about how big the fight is. HP and XP ride the count and
**attack does not** — a raid boss is a longer fight for more people, not one that one-shots
whoever arrives first. `gatekeeper_hp_mult` is **per party** (22.0), because a boss must stay a
real fight for ONE party (`outgrowing_a_fight_lets_you_stomp_it` holds parity to 20+ rounds).
⚠️ **The reason a static multiple works: NOTHING ELSE scales a creature to the crowd in front
of it** — a sixteen-hero merge faces the pool this constant and `warbands` declare, while
bringing 4x the damage, which is what makes "sized for N parties" expressible as HP at all.
⚠️ **22.0, not the 5.0 it read while `encounter_party_scale` was live**: every measurement
behind that number was taken by a party of FOUR meeting a further 4.4x, so retiring the party
ramp without folding it in here would have made every boss in the game a quarter of the fight
it was tuned to be. It rides the snapshot as a `parties:<n>` marker in
the same SET as `boss:`/`held`/`clash`/`quarry`, and the plate shows it TOPMOST — the only line
up there a player has to act on before engaging.

**AND THE WIDE HALF OF ITS KIT DOES RIDE THE COUNT, AND HAS TO.** "Attack does not scale" is
an argument about SINGLE TARGETS: a swing lands on one hero, so scaling it deletes whoever
arrives before the merge fills. Followed through, the same reasoning is the argument FOR
scaling the wide half — **a single-target blow is divided by the crowd in front of it and an
all-enemy one is divided by nothing.** So the raid tier as first shipped made a boss *easier*
per hero the more help you brought. Measured over five seeds, **12.5%** of an unlabelled
gatekeeper's turns go wide, which puts a Worldbreaker at sixteen heroes on **52%** of the
per-hero pressure that boss applies to a lone party — while carrying 20x the health. Four
times the damage went in and each hero felt half the answer back.
`Fighter::raid_parties` buys **CADENCE, never magnitude**: the party-wide rows come
round sooner and are rolled oftener (`[encounters] raid_wide_*_per_party`), every number a
hero takes is the one an ordinary gatekeeper deals, and the telegraph is never shortened.
That is what makes it safe where scaling attack is not — nothing here can turn a hit into a
one-shot.
⚠️ **THE BIAS IS APPLIED TO THE ROLL, NEVER TO THE POOL, AND THAT IS LOAD-BEARING.** An
ability's authored `weight` is read for a SECOND purpose — `signature_ability` picks the
rarest one as `CN-7`'s rebuke — so scaling weights in the kit silently changes what counts as
a boss's signature, and changes it in the worst direction: the rows a raid tier makes common
are exactly the wide capstones. Measured on the roster, five of ten bosses had their rebuke
downgraded from their apocalypse (SERMON OF SILENCE, THE DEPTHS RECLAIM, IRONMAW RAMPAGE,
COLLAPSING SORROW, ASHFALL APOCALYPSE) to a small single-target poke, so a **Worldbreaker
answered an interruption more weakly than the ordinary version of itself**. The pool stays
authored content and the encounter biases how it is rolled; magnitudes, telegraphs and level
gates are then untouched *by construction* rather than by test. A raid tier changes how often
you see an ability, never what an ability IS. Measured wide share climbs **12.5% → 23.5% → 32.9% → 41.8%** across the four rungs,
taking a full raid to ~132% of the one-party baseline per hero and an under-manned party to
~164%. The test **plays the fight** and asserts the RATIO (`per_hero`), never the rates.
⚠️ **The heroes in that harness must actually SWING**: a defending party never drops the boss
below its own `hp_threshold_pct` rows, so its enrage half never unlocks and the wide share
reads low. Playing it is also the only thing that found the gap below — three bosses in ten
(`sepulcher`, `rustfang`, `gloamhound`) had their ONLY party-wide ability gated at level 45
while `gatekeeper_min_distance` puts the first gate boss at 24, so a third of Worldbreakers
were labelled raid bosses that could only ever hit one hero at a time. Existence in the pool
is not reachability: `every_boss_can_go_wide_at_the_level_a_gatekeeper_is_first_met` derives
the rung from balance and rejects an hp-gated row as the answer.

⚠️ **A BOSS RIDES THE WIRE AS ITS HOST CREATURE.** `become_boss` sets `boss_kind`, but the
overworld snapshot tag is `mob:<monster_kind>:<faction>` and nothing carries the boss identity
out — so an end-fight boss, a Gatekeeper and an FS-4 named bounty boss all render as ordinary
wildlife until the battle starts, where `boss_kind` finally drives the fighter's kit and name.
It is the `pack:` lesson again: a token nothing renders is a token that does not exist to the
player. Note for harness work: `look` shows the `encounter_class` bracket, so the only way to
find one from outside is `[world_end]` / `[gatekeeper]`, never the name.

**A potion heals a fraction of the DRINKER's max HP, so who drinks it is a real decision.**
`item_heal_fraction` is 0.4, which is 417 HP on a level-100 Phoenix Guard (1042 max) and 113
on a Psyker (282) — the same bottle, 3.7x apart. A hero may pour one into somebody else (the
engine takes `ally_target`, and the client's Item row opens the ally picker), and the pouch it
comes from is the ACTING hero's, because the shared bag is out of reach in a fight. So triage
means "where does the most HP come back", not "who looks worst": healing the
proportionally-worst hero measurably turned a won end fight into a loss at 67%. Starting
potions are dealt into pouches round-robin, so the kit is ~1130 HP of healing on a 2648 HP
party — **any combat measurement that does not drink understates the party by ~42%**.

**Tune against a PLAYED fight, not a spreadsheet** — `mcp/` exists for this and a run costs
about a minute. The end fight shipped impossible three times from arithmetic, and the last
time the arithmetic was *correct*: its test asserted "clears in 15-35 rounds" and "survives
3-8 hits" side by side and never divided them. A balance test that checks two magnitudes
independently has not checked the fight; assert the RATIO.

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

**AN ABILITY LOOKS LIKE WHAT IT IS, IN THREE TIERS — AND ONLY TWO OF THEM ARE SHADERS**
([`battle_fx.rs`](client/crates/meld-client/src/battle_fx.rs)). Dragon Quest is the
reference and the right one for HD-2D billboards: short, punchy, readable, a colour wash on
the big spells and nothing that outlasts the turn.
**(1) Sprite reactions** — a body carrying boons swells and breathes, a `frenzied` one
swells harder, and rage reddens. Transform and material writes on the billboard that
already exists; no shader, and it is where most of the readability comes from.
**(2) Impact bursts** — ONE WGSL material with a `kind` uniform (`ability_fx.wgsl`) on a
camera-facing quad over whoever was struck, covering all sixteen damage types. One shader
rather than one per element, for the reason a registry beats a list everywhere else here.
**(3) The screen wash** — the same idea full-frame (`screen_wash.wgsl`) on a quad parented
to the battle camera, and ONLY for a blow that landed on three or more bodies, because a
wash on every basic attack is a strobe. A camera-locked quad rather than a post-process
`ViewNode` on purpose: cleanup is then the same `despawn::<BattleFxRoot>` every other
battle entity uses instead of a render-graph edge somebody has to remember to remove.

⚠️ **EVERYTHING IS ADDITIVE AND ALPHA-CAPPED, WHICH IS THE FOURTH TIME THIS TRAP HAS BEEN
CLOSED.** `sprite_material`'s note records the first three: a full-quad effect painting over
the art. An impact sits directly on top of a sprite, so its alpha is clamped (0.85) and the
wash's whole budget is `WASH_PEAK` = 0.22 of the frame — the first cut of the wash multiplied
the element's authored colour (up to 3.4, deliberately over 1.0 so a small additive burst
blooms) across every pixel and **painted the entire arena flat orange with the sprites inside
it**. The wash normalises the tint to a HUE and takes its intensity from the budget, so
choosing a hotter element can never make it louder.

⚠️ **AND THE CLIENT COULD NOT TELL A FIREBALL FROM A SWORD.** `battle.action_resolved`
carries `action` — the `BattleActionKind` (Attack / Skill / Item), never the ability — and a
creature's kit lives in `meld-world`, which the client does not have. So the element rides
the wire as `damage_type`, stamped centrally by `Battle::stamped` off `apply_typed_damage`
(the one point every typed blow passes through) rather than threaded through twelve
resolvers: a resolver that lands a new kind of blow gets its VFX the day it is written.
The `kind` numbers are a uniform shared with two WGSL files, so renumbering one side draws
fire where ice should be, silently — `the_kind_numbers_match_the_shader` reads the shader's
own constants, and `the_blow_tells_the_client_what_it_was_made_of` asserts the PAYLOAD a
session receives rather than the engine's own struct (this repo ships features that are
generated correctly and never consumed — see `bridges`, `pack:` and the whole inland-water
system).

⚠️ **THE STAMP IS TAKEN, NOT READ, AND UPKEEP HAS TO TAKE IT TOO.** A burn or poison tick
runs inside `start_of_turn` through `apply_typed_damage` like everything else, so it SETS
the element — and when the fighter dies to its own DoT that upkeep rides its OWN resolution.
Left unconsumed there, the Fire would be taken by the next thing `stamped` saw and a hero's
sword swing would be reported as fire. `upkeep_only` takes it as well, which is also the
right look: a poison tick draws a small poison puff. And `apply_damage` — the untyped
physical path, eleven call sites — stamps the ACTOR's own weapon type, or those abilities
land with no effect at all.

**THE LUNGE GOES AT THE DEFENDER.** It rode `SpriteQuad::forward`, fixed at spawn as the way
that hero's whole row faces, so an attacker stepped generically "toward the enemies" whoever
it was actually swinging at — in a five-body pack that reads as a twitch. `HitFx::act_target`
records who was hit. The RECOIL still rides `forward`: being knocked back is about which way
you face, and the attacker's aim is not a fact the victim's sprite has access to.

**CARE GETS ITS OWN SHAPE, NOT AN IMPACT SHAPE.** A slash or a plume over an ally the healer
just tended reads as the healer attacking them — but drawing NOTHING left the most common
friendly action in the game with no visual on its target at all, just a green number. A mend
draws the holy COLUMN (`queue_mend`), at ~half a blow's loudness, never shakes the camera, and
washes the screen only when it reached three or more bodies. Only when the action did nothing
else: an ability that damages *and* heals is a blow.

**EACH ABILITY MOVES ITS FIGHTER IN ITS OWN WAY** (`DG-188`,
[`footwork.rs`](client/crates/meld-client/src/footwork.rs)): one table says who rushes in, runs past, charges, leaps,
comes out behind, runs the whole line, weaves, flickers, jumps or stands. A new ability needs a row, and a
test fails until it has one. Every move lands its blow at the same moment, and the numbers, the effect, the
health ring and a death all wait for it. It is only a look: who is hit and how hard is the server's.

**YOU CAN SEE THE BIG ONE COMING.** A telegraphed creature ability shouted a bubble and did
nothing else to the creature, so the one mechanic in the game *built to be reacted to* was a
line of text over a sprite that looked exactly as it had a moment earlier. A channeling body
now swells and winds UP, and the pulse **quickens** as the cast approaches — the beat itself
says "soon", so it needs no cast bar over the arena. The source is the `flashing` callout that
already draws the shout (`HitFx::charging`), never a second piece of state beside it: a
creature cannot then be shouting without winding up, or winding up with nothing on screen
saying why. It outranks every other swell on the body, because whatever else is true of a
creature, the thing about to land is what you have to answer.

**THE CAMERA FEELS A HEAVY BLOW.** A per-sprite shake says "that body was hit"; only the
camera says "that hit was BIG", and the arena had just the first. `BattleFx::shake` is an
IMPULSE on the resource rather than a property of a cast, so the loudest blow of a frame wins
instead of a five-target sweep shaking five times over. Applied to the camera's TRANSLATION
after `looking_at` — rotating it swings the whole arena and reads as the world moving rather
than as impact — and cleared by `reset_battle_fx`, or it follows the camera onto the
overworld where nothing is hitting anybody. A **crit** lifts both the burst and the shake:
the number already says CRIT!, and text being the loudest feedback in a fight is the gap.

⚠️ **`make check` NEVER BOOTS THE APP, so a WGSL error ships green.** `MELD_BATTLE=1` also
drains and refills a hero on a loop (`mock_ring_liquid`), because the two things a feet ring
exists to show — the bed a hit opens and the green flowing back over it — are unreachable in
a still frame otherwise. `MELD_FX=<element>|all`
fires casts on a loop inside the `MELD_BATTLE` mockup — which otherwise resolves nothing, so
a battle effect is unreachable in a screenshot. It re-fires just UNDER the burst's own TTL,
because a capture is one frame at an arbitrary moment and a cadence longer than the effect
means most screenshots catch the gap and report the shader as broken.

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

**GEAR SAYS WHAT IT DOES IN PLAIN WORDS** (`UX-44`,
[`gear_card.rs`](client/crates/meld-client/src/gear_card.rs)). Opening a slot works like a shop:
pressing a piece takes it in hand, the right column says what it does and how it compares with what
is worn, and only "Put on" changes anything. The Equipment list draws the same card. Its numbers are
folded by the fight's own functions, so they cannot say something the fight does not do. A new affix
needs a sentence in `affix`, and a test fails until it has one.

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

**THE FIGHT IS READ ON THE BODIES FIGHTING IT.** There is no party HUD along the bottom edge
and no plate floating over a creature: a combatant's health is a **ring on the ground at its
feet** ([`battle_rings.rs`](client/crates/meld-client/src/battle_rings.rs) +
`feet_ring.wgsl`), and the orders for whoever is being asked are a **wheel of wedges
around that hero** ([`battle_radial.rs`](client/crates/meld-client/src/battle_radial.rs) +
`command_wheel.wgsl`), lying on the ground with the body standing in it. A readout kept
anywhere else makes "how is the Knight doing" a question you answer by looking away from the
Knight, and four heroes against a pack of five put nine of them around the edges of a fight
happening in the middle.

The ring is read as **LIQUID**: a green pool, the red bed a hit opens under it, a dark vessel
holding both, gradients rather than cuts between the three. **Green is life and red is what
life cost** — whose body it is rides the outer hairline, since the body is standing inside the
ring. The pool is centred on the arc nearest the camera and empties toward the BACK, so the
readable half stays full until the fighter is nearly gone; the HP number is written into the
stroke along its own curve, a glyph at a time, each turned to the tangent taken from the
PROJECTION (the ring is an ellipse on screen, so the tangent at an angle is not that angle).
⚠️ **AND IT RIDES THE SURFACE FACING THE VIEWER, NOT THE CENTRE-LINE.** `TEXT_RADIUS` is the
torus's MAJOR radius — the circle through the MIDDLE of the tube, where nothing is drawn — so
digits written there straddle the rim, half on the green and half over the bare ground inside
the hole. That is what *"the text isn't on the glass tube"* looks like, and two attempts to
nudge it with a constant both failed and had to: **the offset is a DIRECTION, not a height.**
The part of a fat tube a camera sees is its centre-line pushed one minor radius straight AT
the camera — outward and upward together, in proportions that change with the pitch — so it is
taken from the camera each frame and stays seated at any angle. A shade past the surface
(1.15x), because a glyph is placed by its centre and read by its mass.
**AND THE NUMBER IS A `ForwardDecal` NOW, PRINTED ONTO THE TUBE**
([`ring_digits.rs`](client/crates/meld-client/src/ring_digits.rs)). It is projected onto
whatever is under it, so it takes the tube's curvature FROM the tube instead of being told
about it — and it is a world-space object, so it cannot drift when the camera moves, because it
is not placed relative to the camera at all. The paragraph above is what the screen-space
version cost: three failed attempts at an offset that is a DIRECTION rather than a height, a
rotation that had to be sampled from the projection because a ring on the ground is an ellipse
on screen, and a whole readout rebuilt every time the camera or any body moved.
⚠️ **THIS ENTRY USED TO SAY "BLOCKED", AND THE BLOCKER HAD BEEN GONE FOR A LONG TIME.** Forward
decals need a `DepthPrepass`; this camera had none, because the ground displaces in its vertex
stage and the prepass would have rasterised it FLAT — the world renders as a strip of land over
open sky. The prerequisite written down here was "a prepass vertex entry applying the same
`total_height`" — and `ground_prepass.wgsl` was written later, for an unrelated reason (the
terrain was shadowing itself with exactly that undisplaced sheet), and does precisely that. The
shadow pass and the depth prepass take their vertex stage from the SAME hook, so the blocker
died the day that file landed and the note was the only thing still saying otherwise. **A
recorded blocker is a fact with a timestamp on it**; re-check the cause before believing one.
⚠️ **AND IT IS OUR OWN DECAL MATERIAL, NOT `bevy_pbr`'s — ONE LINE OF ITS SHADER IS WHY.**
`get_forward_decal_info` recovers a decal's scale as `(world_from_local * vec4(1,1,1,0)).xyz`,
which is the SUM OF THE MATRIX'S THREE BASIS COLUMNS and equals `(sx, sy, sz)` only when the
rotation is IDENTITY. It divides the tangent by that to build a TBN and parallax-corrects the UV
in tangent space — fine for the axis-aligned decal stamped on flat ground that the engine ships
for. Every glyph quad here is rotated, and each one differently (they follow the arc AND turn to
face the camera), so that divisor is an arbitrary vector — measured on a failing glyph,
`(0.141, -0.065, 0.280)`, negative in one axis and an order of magnitude apart between them. The
TBN is skewed by an amount that depends purely on orientation, and the UV with it: glyphs at one
end of every number came out smeared, then missing, ANTISYMMETRICALLY along the arc, worse the
further the quad stood off its surface and indifferent to the quad's size.
⚠️ **FOUR ROUNDS OF TUNING CONSTANTS MOVED WHICH DIGITS WERE LOST AND NEVER FIXED IT**, which is
the tell that it was never a constant — reported from play as *"seems like you might be hitting
your head against a wall"*, and the right answer was to read the engine's shader instead of
permuting inputs to it. `ring_digit.wgsl` projects ORTHOGRAPHICALLY ALONG THE QUAD'S OWN NORMAL:
read the prepass depth, rebuild the world point under the pixel, drop it into the quad's frame
(a dot against each column over its squared length — no matrix inverse, no assumption about the
rotation), and use the two in-plane coordinates as the UV. There is no tangent space, so there
is nothing for a rotation to corrupt; it is both correct and shorter. A fragment landing outside
its own box is REJECTED rather than smeared, which is also what makes the quads safe to overlap
and safe to hang past the tube.
⚠️ **AND A DECAL NEEDS A `depth_bias` TO WIN AGAINST THE THING IT IS PRINTED ON.** The quads
stand `CLEARANCE` off the tube, and 0.035 of a world unit is nothing at the far rank — so a
distant creature's trailing digits resolved against the tube behind them and were never drawn,
while the creature beside it was perfect. ⚠️ **It was found by making the shader SAY what it was
doing**: painting the out-of-box and no-depth branches in flat colours showed there were no quad
fragments there at all — neither on target nor missing — and a one-shot log then proved the
placement was fine (`label="44/60" placed=[0,1,2,3,4]`). Between those two facts the fragments
could only have been killed before the shader ran. A/B'd in ONE binary at one window size,
because the two captures that first suggested it were taken at different resolutions and depth
precision was exactly what was in question: bias 0 draws `44/6`, bias 1000 draws `44/60`.
⚠️ **ONE DECAL PER GLYPH, NOT ONE PER NUMBER.** A single quad carrying the whole label is half
the draw calls and is the obvious shape — and a flat quad over a CURVED arc only touches the
tube in the middle, so the ends of the number hang off into the hole and smear down the ground.
⚠️ **AND THE TRANSPARENT MARGIN IN THE ATLAS IS LOAD-BEARING.** Under Order-Independent
Transparency — which this camera runs — `pbr.wgsl` hands the fragment to `oit_draw` and
DISCARDS it *before* the decal's own edge-fade alpha is applied, so the fade that normally stops
a decal printing on distant geometry never runs. What keeps the digits on the tube is that a
fragment which misses it lands in margin.
The glyphs are baked from the menus' pixel font (`make_menu_font.py`) by
`client/scripts/make_digit_atlas.py`, one 9-texel file each. Twelve immutable materials and a handle swap,
never a material write: `Assets::get_mut` rebuilds a bind group, and that would be up to
sixty-three of them a frame for a readout that changes a few times a second.
⚠️ The red bed **holds** before it drains — a bar that starts closing on the frame it opened
shows a fifth of a bar for a third of a second, which neither a capture nor an eye catches.

⚠️ **THE VESSEL IS THE SAME TORUS AS ITS CONTENTS, AND IT WAS TWO FOR A WHILE.** The glass was
its own slightly fatter mesh — a `StandardMaterial` with `specular_transmission`/`ior`/
`thickness`, real refraction, the shape the reference art is drawn in. It does not survive the
size a feet ring actually occupies: a twenty-pixel stroke seen nearly edge-on, where two
concentric tori read as **two rings stacked on one body** rather than as liquid in a vessel
(reported from play in exactly those words). And the shell ATE the readout it was decorating —
alpha-blended over the pool it greyed it down, so a fighter at FULL health, the case with the
most green to show, drew as a bare grey ring. The two failures its own comment had recorded
(transmit everything and the empty half vanishes; tint it enough to see and the full half goes
grey) were never a narrow band to be threaded; they were the shape being wrong. `feet_ring.wgsl`
draws the empty part of the tube as empty glass instead of `discard`ing it, so vessel and
contents cannot separate — and a test asserts there is no second mesh, because re-adding one is
re-adding the bug.
⚠️ **It also fixed a corpse wearing a health bar.** `drive_rings` hides a ring at `hp == 0`, and
the shell carried no `CombatantRing`, so the hiding never reached it: every downed body kept an
empty ring at its feet for the rest of the fight. **A second entity beside the one a system
drives is a second entity that system does not drive.**

⚠️ **THE METER ROLLS; IT DOES NOT SNAP** (EarthBound's). The shown level counts toward the
real one and the DIGITS read the shown level, so the number and the liquid can never disagree
about how far through a hit they are. A second blow part-way through only moves the target, so
the meter carries on from where it had got to rather than restarting.

⚠️ **AND THE WAVES RUN THE WAY THE LEVEL IS GOING, ONLY WHILE IT IS GOING.** An ambient swell
was built first and did not land: a sine travelling round a stroke twenty pixels thick, on
textured ground, in perspective, is not liquid — it is a bar that will not hold still. The
ripple's amplitude IS the flow, so a settled bar is perfectly flat, and its phase runs in the
axis the pool drains along, so a crest travels toward the empty end while draining and back
toward full while filling.
A **Barrier** is not on the ring: its plates stand in front of the feet (`threats::drive_worn_plates`).
**The rings and the wheel are drawn in the sprites' own texels** (`DG-82`, `ring_texel.wesl`): 32 to
a world unit, an ink outline, five flat tones a colour, lit from the upper left, the wheel in the
menus' timber and brass. Never put a smooth gradient on one. The fighter's NAME sits inside the circle in its own side's colour.
⚠️ **AND THE RING FOLLOWS THE BODY.** The lunge, recoil and shake are written onto the sprite
BILLBOARD and the ring is its SIBLING, so a hero that stepped forward to swing left its health
bar behind it. `ring_follows_body` copies the sprite's own horizontal offset rather than
re-deriving the motion; the digits and the command wheel both anchor on the RING.

**AND WHAT YOU HAVE BANKED IS A SECOND RING, INSIDE THE FIRST.** The class RESOURCE — a
Hunter's Adrenaline, a Psyker's held Focus — is the number a player of that class watches
between turns, and it had nowhere: Adrenaline existed only as a figure greying out menu rows,
Focus only as indented entries on a page that is not on screen during anybody else's turn. A
thinner hoop lies INSIDE the health ring and fills from the same arc
([`battle_rings.rs`](client/crates/meld-client/src/battle_rings.rs) + `resource_ring.wgsl`).
⚠️ **Inside, because outside is full**: the health tube reaches 0.915 and the command wheel's
inner wall stands at 0.941, and the hole in the middle is the only ground left — which is the
right place anyway, since the resource matters most on the hero being asked for an order, which
is exactly when the wheel is open around it.
⚠️ **IT IS CHARGE, NOT LIQUID.** Health is a pool with a surface, a bed and waves; this has no
surface, flickers harder the more of it there is, and runs a light round itself at capacity.
Drawn in the same language two concentric tori read as **two rings stacked on one body**, which
is the exact reading the health ring's own glass shell was deleted for — so the gap between them
is wider than the hoop itself and the hoop is under 70% of the tube's thickness, both asserted at
COMPILE TIME beside the constants rather than in a test, and the MESH is built from those
constants instead of repeating them.
⚠️ **AND IT IS THE FRONT ARC ONLY, WHICH ONLY A RENDER COULD HAVE SHOWN.** The hoop is 0.98
across with a hero standing in the middle of it, so about the front HALF is ever on screen and a
robed class hides the rest outright — run a 0..1 level round the whole circle and half its range
lands where nothing can be seen. Measured: a Psyker holding two of four slots drew exactly like
one holding none, and a Hunter at 75 exactly like one at 100, which is the difference between
affording Frenzy (80) and not. **Both fill directions were tried and both failed the same way**,
which is the tell that the direction was never the problem. The tube's rear is DISCARDED (it was
never on screen, so this costs nothing) and the whole range is laid across the arc that is
actually visible, ending at the two points where the projected ellipse is widest — picked as the
WORST case, the robe, so it is fully visible for every class rather than for most of them. The
body standing inside completes the circle for the eye. ⚠️ The health ring keeps its full sweep
and does not want this: its interesting end is already at the front, and a pool needs a vessel
that goes all the way round to drain into.
⚠️ **AND THE RESOURCE IS READ OFF THE WIRE, NEVER OFF A CLASS NAME.** `resource_of` asks for
`adrenaline_max:` and `focus_slots:`, which only a fighter that HAS the thing ever sends, so a
class that gains a resource gets a hoop the day the server sends one; `match class {…}` is the
hand-written list of ability keys this repo has deleted twice, wearing a different hat. **Focus
carries division notches and Adrenaline does not** — slots are whole things and "two of four
held" is countable, while Adrenaline banks 25 a swing against costs of 30/35/40/80, so a grid at
any granularity would make three notches read as *affordable* and buy nothing.
⚠️ **ONE FOLLOW SYSTEM, REGISTERED PER HOOP** (`AtTheFeetOf`), because a ring a system does not
drive is a ring that stays behind when the body lunges and hangs over it when it falls — the
glass shell's bug, one hoop in. Whether the hoop is drawn at all is ONE predicate
(`resource_shown`), so it can be asserted instead of buried in a system nothing can build a
`World` for.
⚠️ `MELD_BATTLE=1` puts the Hunter in the ACTIVE slot deliberately: the hard case is the wheel
open around the same body, and with an Explorer there it was unreachable in a capture.
`mock_resource` banks it in swings and spends it in one, since a still frame cannot show a bar
filling.

**THE WHEEL IS LAID OUT ON THE ARENA, NOT ON A LIST.** It lies on the ground the fight is
happening on, so its bearings mean something: the enemies are north of every hero and the way
out is south. **FLEE takes the south wedge**, **ATTACK and SKILL the two facing the enemy
line**, **ITEM and DEFEND the flanks** — both are things you do to yourself and neither has a
direction. A player who has understood the arena has already understood the menu, and the
tests assert it by BEARING rather than by array index.

⚠️ **THE WHEEL IS CENTRED ON THE BODY, AND THE CAMERA PAID FOR IT.** Setting it back keeps the
near wedge on screen and costs the only thing the shape is for — the hero stops being INSIDE
its own menu. `battle_camera` aims nearer the party (`z = 0.4`, was `-1.6`) so the formation
lifts off the bottom edge and a centred ground wheel fits. ⚠️ Its inner wall must also clear
the health band's outer one (`W_IN × 0.7 × scale > 0.907`) or the wheel is drawn over the bar
it grew out of — at the first scale that left the ring as a green thread under a dark plate.
Nesting it INSIDE the ring the way the reference art does is impossible here: that caps an
inner wheel at ~73px of screen radius for five words.

**THE RING HAS A HOLE IN IT, AND THE HOLE FACES THE ENEMY.** It carries one more sector than it
has verbs and the spare one is centred on the FAR arc, so nothing stands between the hero and
the creatures it is being pointed at. ⚠️ The first cut put the hole on the NEAR arc and that was
backwards twice over: the near arc is the half you look THROUGH to read the fight, and it is
where the wheel is widest on screen, so it is at once the worst place to spend on nothing and
the best place to put buttons. ⚠️ **And the hole is what lets every bearing rule hold at once** —
with it at the front, FLEE could not also be due south and the rules genuinely fought; with it
at the back the sector opposite is due south, so **Flee is south, Attack and Skill flank the
hole facing the enemy line, and Item and Defend take the flanks**. A layout in which every
stated rule is satisfiable is the tell that the hole is on the right side.
⚠️ **TWO ORIGINS MEET IN `slot_turns` AND THEY ARE HALF A TURN APART**: sectors are numbered
from the GAP (far arc) while `wheel_point` measures from the NEAR arc. Forgetting the half turn
put FLEE exactly in the hole — the one sector nothing is drawn in.
⚠️ **THE DISC MUST NOT CAST A SHADOW.** The mesh is a full circle and the wedges are cut out in
the fragment stage — but a shadow is rasterised from the GEOMETRY, not from what the shader kept,
so the sun threw a solid disc on the ground and everything the material discards (the hub the
hero stands in, the seams, the gap) came back as a dark ellipse underneath. Reported as the
missing spot "not being transparent", which is exactly what it was: transparent, over its own
shadow. `NotShadowCaster`.

**AND THE WEDGES CARRY ICONS, NOT WORDS.** A sector seen in perspective is a different shape at
every bearing and every camera distance, and a six-character word is the thing that will not fit
the narrow ones — DEFEND ran over the hero standing beside the wheel, and each attempt to make
it fit was a smaller word in a shape that was still wrong. An icon is one glyph: it fits any
sector at any zoom by construction. What the highlighted verb IS is said once, in full, in the
CAPTION above the wheel, where there is room for a sentence.
⚠️ **AND THE ICON STEPS IN SIZE; IT DOES NOT SLIDE.** Fitted to its sector every frame, it grew and
shrank under the player's hand (*"when I scale out or scale in with the camera, the text
moves"*). Its pixels are the wheel's own, rounded down to whole screen pixels (`icon_texel`). The
five are cells on the menus' item sheet (`order_*` in `make_menu_art.py`). Perspective squashes the
far wedges, so lay a long picture along its wedge; `every_icon_fits_its_wedge` fails if one hangs
over.

⚠️ **AND THE WHEEL IS SMALL, BECAUSE A BIG ONE READS AS UNCENTRED.** A thicker band was asked
for; the only way to get one is to shrink the hole and grow the wheel, since `W_OUT` is already
at the disc's own edge and the hole is pinned by the health ring beneath it. Grown that way
(`W_IN` 0.46, scale 2.95) the band really is ~28% thicker and the outer wall lands 2.00 world
units out against heroes standing 2.7 apart — reported at once as *"the circle is TOO huge
now"*, and it also made the sectors so large that an icon at a sector's true centre read as
lost in it rather than centred on it. **The band is squeezed between the health ring's outer
wall at 0.915 and the next hero at 2.7, and only the OUTER wall can move** — so every unit the
wheel comes in is a unit off the button's depth. At scale 2.40 / `W_IN` 0.56 the inner wall is
0.941 (clear by 0.026, the tightest number here) and the band is 0.689: a calm wheel that sits
well clear of the bodies either side, bought with ~16% of the button's thickness.

⚠️ **AND THE WORD IS SIZED AND PLACED BY THE WEDGE, NOT BY A CONSTANT.** The wheel lies on the
GROUND, so its five sectors are five different shapes on screen — the near and far ones face the
camera, the side ones are nearly edge-on at a fraction of the width. Three consequences, all of
them things a fixed layout got wrong: a fixed word size that is comfortable on the near wedge is
wider than the whole sector on a side one (**DEFEND ran off its wedge and over the hero standing
beside it**); the hit box must be clamped UP to stay clickable while the word is fitted DOWN to
the sector, so the two are sized by different rules on purpose; and the band's radial midpoint
is NOT its midpoint on screen, because perspective widens the half nearer the camera's line of
sight through the hub — so `label_radius` is weighted toward the outer wall, which is what
*"all the action items are off centre"* actually was. The tilt cap matters for the same reason a
sector is not a rectangle: its far corners are the first thing a rotated word runs out of.
Every line carries a `TextShadow`, because the face beneath is dark GROUND seen in perspective
with grass, a sprite and a health ring showing through — a thin unshadowed word on that reads as
scratched into the dirt rather than printed on a face.

⚠️ **A TILE IS A WEDGE, NOT A PLATE ON ONE.** The wedge is the button's face — the UI carries
only an icon, a word and a hit box, and both the cursor and the hover are drawn by the shader.
A rectangle lit on top of a sector is what made the tiles read as five plates parked near a
hero, which is the one thing the wheel exists not to be.
⚠️ **EVERY LABEL READS LEFT TO RIGHT.** They used to take a share of the arc's tangent so they
would "belong to the curve", damped and capped because following it fully stands the side
wedges on their ends. It was wrong at any strength: on a wheel you do not read round, you read
the wedge you are pointing at — and a tilted word is also the thing that leaves a sector through
its corners, so the whole class of overhang went with the tilt.

⚠️ **AND THE ARROWS ARE NOT A D-PAD ANY MORE.** The cross mapped `ArrowDown` to FLEE and
`ArrowRight` to DEFEND — the hazard `swallow_the_key_you_walked_in_on` exists to catch. ←/→
run the cursor round the wheel (it WRAPS; a wheel has no ends), Enter picks, every wedge
carries its own letter key, and **Flee is off the arrows entirely**. Auto-battle is its own corner chip, because it
is a decision about the FIGHT and the menu it used to sit in is gone between turns.

**AND AIMING HAPPENS IN THE ARENA, NOT IN A LIST.** There is no Target page any more. While
an order is in flight every body it may legally land on wears a **floating gem** over its own
head, in that order's own colour, and the one under the cursor burns brightest and spins —
so choosing who to hit is done by looking at the fight. The page it replaces was a column of
`Bog Stinger  31/48` rows, and every fact in it is already drawn on the body it belongs to:
the name under its own ring, the numbers inside it. It was a second, worse copy of the arena,
printed over the arena. ←/→ walk the line (↑/↓ too, since that page used to be a list), Enter
commits, and clicking a body has always worked.

**RED STRIKES, BLUE IS A SKILL, GREEN MENDS** (`battle_radial`'s `INTENT_*`) — the wedge that
chooses an order and the gem that aims it wear the SAME constants, so the menu teaches the
language and the arena speaks it. ⚠️ **An order's colour comes from the side it lands on, not
from its name**: the obvious reading is "a skill is blue", and that is wrong for the whole
mender roster, whose kit is skills aimed at allies. `intent_hue` asks `order_side`, which also
keeps it from becoming the hand-written list of ability keys this repo has twice deleted.
⚠️ **The gem is a MESH** (`hd2d::diamond_mesh`), and that is a revert: #83 swapped it for a
PixelLab billboard and it was asked for back by name. A faceted solid glints facet by facet as
it turns, which is the entire read of a gem, and a flat diamond on a camera-facing quad
presents the same silhouette from every angle however fast it spins. It is also what makes the
tint work — a mesh takes its hue off its own material instead of fighting the pixels already
painted on it.
⚠️ **AND A HERO IS A TARGET TOO.** The gem was spawned on creatures alone, which was invisible
while aiming was a list and would have been fatal without one: a heal, a barrier or a poured
potion would have had nothing to put a marker on. ⚠️ **It carries its OWN light rather than a
`NightLamp`** — every other carried light in the arena is night-scaled by
`illuminate_players`, which is right for a lantern and wrong for a readout: an orb that says
*this is what your blow lands on* cannot go out because the sun is up. `highlight_target` is
its one writer, the same single-writer rule `animate_battle_actors` follows for a battle
sprite's emissive.
⚠️ `MELD_AIM=attack|skill|heal` is the fixture — aiming lives between two key presses and the
mockup resolves nothing, so the gems are otherwise unreachable in a capture. It runs in
**Update, not at startup**: `mock_battle_setup` only asks for `Screen::Battle` and
`enter_battle` resets the menu on the way in, so an order begun at startup is wiped before
anything draws — a fixture that silently does nothing, which is what `MELD_GEAR_TIER` and
`MELD_WIN` are recorded here for.

**AND THE ARENA BUILDS OUT FROM THE CENTRE.** `x = (i - (n-1)/2) * 2.7` at every party size —
the retired HUD row spawned four slots and filled the empty ones with flex-grow spacers, so
two heroes bunched against the LEFT edge with a hole on the right, which reads as a missing
panel rather than as a smaller party.

**A number belongs to the combatant it landed on — anchor to the ACTOR, never to a role.**
`render_hit_fx` used to place a floating number by identity: `monster_combatant` (which is
only ever `enemies.first()`) drew top-centre and everything else fell through a
`your_ids.position(…).unwrap_or(0)`, so every enemy past the first — and every joined ally —
printed its damage over **hero slot 0's cell**. Packs are standard and the deep rungs added a
wave of all-enemy abilities, so one Purging Light sprayed four numbers onto the first hero.
Every number is now projected over its own arena actor, the way `render_enemy_panel` hangs the
HP bars; the hero-cell path is a fallback and only for a hero we actually field. Numbers that
land together **stack** rather than overstriking, since a sweep resolves them onto one pixel.
The battle's timings and magnitudes live in one runtime-tunable place
([`feel.rs`](client/crates/meld-client/src/feel.rs) `BattleFeel`, `MELD_FEEL=` / `?feel=`) —
they are a *look*, so they stay client-side; authoritative pacing (`tick_ms`,
`gauge_fill_divisor`, `turn_timeout_ms`) is a *rule* and stays in `balance.toml`.

**Everything you can act on is over your head, and the thing in reach glows.** The interact
prompt, the boon prompt, the channel bar and each tick's payout ("+1 bog myrrh") live on a
mostly-see-through plate above the player, because that is where you are looking while you
work — and every prompt on it is its own tappable chip, so touch has a target per action.
There is no corner Interact/Boon button and no corner channel bar any more; the corner keeps
only Menu. Whatever `[E]` would act on wears a slow, infrequent **rim glow** (a copy of its
own sprite, slightly larger, drawn behind it) so "in reach" is visible without a HUD line —
and it **throws light** on the same breath, so the ground near it brightens and the affordance
survives being half behind a tree. Note that emissive on a TEXTURED billboard paints the whole
quad, which is what made the old whole-sprite pulse erase the art — the rim is an unlit
alpha-blended copy instead. Which animation FRAME lights up is set by `animate_chars` beside
the base texture, never mirrored from another system: `illuminate_players` lives in a different
system tuple with no ordering against it, so reading the texture from there was a frame stale
on whichever frames the scheduler ran it first, and the hero juddered in the dark.

**A SPRITE'S EMISSIVE LAYER IS ITS OWN TEXTURE, SET AT CONSTRUCTION.** The trap above bit
three times before it was closed: the whole-sprite reach pulse, the condition rim, and the
battle night glow — which handed `emissive` to every `SpriteQuad` in the arena, heroes AND
creatures. A hero self-illuminates because it CARRIES a lamp (a co-located point light
cannot light the billboard it sits inside) and `animate_chars` sets its `emissive_texture`
beside each frame; a plain creature has no `CharSprite`, so its emissive was untextured and
the glow was added FLAT across the quad — every creature rendered as a solid white
silhouette at night, and the Explorer's lantern read as a bug that erased the art.
`hd2d::sprite_material` now gives every sprite billboard its own texture as its emissive
layer (a no-op while `emissive` stays BLACK, which is the default), so a glow MODULATES the
art by construction rather than by a caller remembering; and the battle glow is gated on
`PlayerGlowSprite`, because what lights a creature is the party's lamps — chiefly the
Explorer's, the one with the reach to cross the arena — and not itself.
A creature that burns from inside is the one exception (`glow::GLOWS`, DG-61): its emissive
layer is a MASK of its own art, black wherever the art does not burn, built the first time a
frame is shown. Add a kind there; `something_burns_in_every_kind_that_should_and_never_all_of_it`
refuses a row that lights most of the body.

**SPRITE BILLBOARDS CAST REAL SUN SHADOWS, AND THE REASON THEY DIDN'T WAS STALE.** #88
tagged every billboard `NotShadowCaster` because a camera-facing quad's shadow was seen to
swing across the ground as it re-oriented, and gave each sprite a soft contact disc instead.
Re-measured by RENDERING it rather than reasoning about it: sweeping `cam_yaw` 50 degrees at
a frozen sun leaves every tree's shadow pointing the same way in world space — **the swing
does not reproduce**. Three things had moved underneath that decision: the sun sits at a
steeper pitch, ambient stopped flooding the shadows flat (260 -> 80), and until the grounding
fix every sprite HOVERED above its own contact disc, so the disc read as a smudge rather than
as the character's shadow. `sprite_material` was already `AlphaMode::Mask(0.5)`, so a shadow
is cut to the sprite's own silhouette — a tree casts a tree, for free.
⚠️ **The cost is darkness in dense cover**: inside a bank of forest shadow at a low sun, mean
luminance 28 with **56% of the frame under 16/255**, against mean 92 on the lit side.
`[MELD_WORLD_FEEL] ambient` fills shadow interiors and is the first knob to raise if deep
forest reads unplayable rather than atmospheric. `Look::billboard_shadows` toggles it LIVE
through `LOOK_FILE`, so it A/Bs inside one running game.
⚠️ **And a `#[serde(default)]` on a new `Look` field is a trap**: the derive form resolves to
`bool::default()` (false), NOT to `Look::default()` — so a field that reads as enabled in the
source is disabled for everyone who has ever run the game and has a `LOOK_FILE` on disk.
Name the default function.

**THE SKY BELONGS TO THE WORLD, NOT TO THE VIEWER** (`FS-5`). Time of day and the weather
phase were a per-client animation accumulating wall-clock, so two people on the same patch
of ground could disagree about whether it was night and whether it was raining — and
nothing could be *gated* on the time of day, because there was no such fact.
[`meld_proto::sky`](shared/meld-proto/src/sky.rs) is the one registry both sides read:
everything is a pure function of `(seed, world tick)`, which is the clock CANON §W2 already
insists on ("never wall-clock") and is what makes a world that slept wake at the right hour
by construction. The magnitudes ride `run.started` because the client has no `balance.toml`
— including `tick_ms`, since every duration in the struct is in ticks and a client guessing
the server's cadence would drift by design. **Nothing about the sky is sent per frame**: the
server restates the tick every `[weather] sky_sync_ticks` and the client derives the rest
locally, because a sky the server interpolated *for* you is a second clock that can disagree
with the first.
⚠️ **The CADENCE is global and only the PRECIPITATION is local.** `[weather] rain_chance` is
per-biome (a desert is 0.05, a mire 0.90), but the phases turn over at the same tick
everywhere: per-biome phase lengths would jump the weather as you crossed a boundary and put
a party spread over two cells back to disagreeing about the time. What stays client-side is
the SMOOTHING — how fast the trees ease into a gust is a look, on `WorldFeel` with the rest.
⚠️ Weather still has **no mechanical effect**; that is the rest of `FS-2`.

**A NIGHT BUG NEEDS A NIGHT YOU CAN PIN.** `MELD_WORLD_FEEL="sky_t=0.0"` opens the session
at midnight (`0.25` sunrise, `0.5` noon, `0.75` sunset) — the same argument as `MELD_TALLY`
holding a haul on screen. Nightfall is otherwise minutes into a session and gone again
before a capture lands, which is exactly how a bug that only shows in the dark reached a
release with nobody having seen it. `MELD_BATTLE=1` is the fixture: three creatures and an
Explorer lead, no server, deterministic.

**A SPRITE'S ON-SCREEN SIZE IS ITS CANVAS FILL, NOT ITS PIXEL HEIGHT.** A character
billboard maps the WHOLE png onto a fixed quad, so what sets how big something draws is
the FRACTION of the canvas its art fills. Every shipped class is ~90px of art centred on
a 184px canvas — a **48% fill** — because PixelLab used to inflate its canvas ~40% past
the requested `size`. **It no longer does**: ask for 96 and you get 96px of canvas with
the character edge to edge, and that class walks into the party at roughly TWICE the size
of everyone beside it. Nothing in a preview catches it, because a thumbnail is
normalised. Generate at `size: 96`, then `client/scripts/pad_sprites.py` to 184 —
**padding, never scaling**, since pixel art must not be resampled;
`client/scripts/install_class_sprite.sh` does the whole dance. Asking for `size: 184`
instead is the same too-big result at double the detail, which then clashes with the
chunkier pixels beside it. See [`docs/asset-pipeline.md`](docs/asset-pipeline.md).

**A KIND IS SEVERAL LOOKS, AND EACH ANIMAL KEEPS ITS OWN** (`DG-88`,
`world_render::creature_art_key`). Every set in `assets/creatures` that starts with a kind's name is
one of its looks. A body is dealt one by its id on the map, with a shade of its own and a size a little
off its kind's (`individual`, and `stature::SIZES`, where every new kind needs a row: all the art fills its frame alike), and the fight is told that id (`seen:<id>`), so what you walk up to is what you
fight. `_pack_leader` sets are for leaders. Young ones (`YOUNG`) are for minions, and for any body of a
dungeon pack but the first; `dealt` hands a dungeon pack every look before it repeats one. A kind
needs two ordinary looks or more, and a test refuses the same picture twice:
`client/scripts/make_creature_coats.py` recolors a set into another look. Sets nobody is wearing are
let go (`CREATURE_SETS_KEPT`), because all of them together are over a gigabyte.

The WALK is drawn eight ways because the overworld shows a creature from every angle; the ATTACK is
drawn once, facing south, because the arena faces the party (`hd2d::load_creature_clips`).
`client/scripts/redraw_sprites.py` holds the corrections made to art PixelLab got wrong.

**A BODY THAT IS NOT WALKING OR STRIKING IS POSED FROM ITS ONE STANDING PICTURE** (`DG-88`,
[`poses.rs`](client/crates/meld-client/src/poses.rs)). Breathing, flinching and slumping take whole
rows of pixels out of it, so the feet stay put and nothing is resampled; `CharSprite::stance` says
which. Never scale a body's quad to make it breathe: the ring, the badges and the turn bar follow it.
A new sprite set can come with a grey ground shadow painted in, under the one the game casts:
`client/scripts/drop_painted_shadows.py` takes it out. The conditions over a fighter's head are cells
on the item sheet (`ail_*`), and a new one needs its own. So does a new kind of damage (`harm_*`).

**THE MENUS ARE TIMBER, BRASS AND PARCHMENT, AND THINGS ARE PICTURES FIRST** (`DG-71`). Every
surface is a nine-slice picture drawn by `client/scripts/make_menu_art.py` (`glass::Skin`), and
every line of text is set in a pixel font from `make_menu_font.py`; both scripts write into
`assets/ui` and `assets/fonts`, so change the script and run it, never the picture. Spawn a surface
through a [`glass.rs`](client/crates/meld-client/src/glass.rs) builder and it gets the look, the
hover and the font with no more code.

**Every item, class, creature and shopkeeper has a picture** and one place draws it:
[`icons.rs`](client/crates/meld-client/src/icons.rs) (`spawn_icon` by kind, `Art` for the rest).
The world's own sprite is used where there is one; the item sheet covers everything else. A new
item needs a cell in `make_menu_art.py`, and a test fails until it has one. Keep words to a name, a
number and one short sentence: the picture says what it is.

**THE MENUS, WHEEL, RINGS AND ORDER ICONS EACH WEAR A STYLE** (`UX-33`, `meld_proto::styles`),
earned as an unlock, kept on the account, and picked on the menu's **Look** page
([`wardrobe.rs`](client/crates/meld-client/src/wardrobe.rs)). A style only changes how things look:
red strikes, blue is a skill, green mends and health's own colours stay the same in all of them, and
only the player's own heroes wear it. A new one is a row in `STYLES` with its unlock, a folder of
frames and five order icons drawn in `client/scripts/menu_looks.py` (a major boss's in
`menu_boss_looks.py`), a line in `glass::STYLE_ART`, and
its patterns in `ring_styles.wesl`, which knows a style by its place in `STYLES`. `MELD_STYLE=<style>`
puts it on without a server; `MELD_PURSE` earns them all.

**THE SAME UNLOCK COLORS A HERO, AND SKIN IS FREE** (`UX-47`,
[`dyes.rs`](client/crates/meld-client/src/dyes.rs)). Each party slot wears a style's colors and one of
`styles::SKINS`, picked on the Look page and seen by everybody. A frame is recolored when it is first
shown: color says what a pixel is, and what is round it keeps eyes, hair and masks as they were
drawn. A new style needs a row in `DYES`, a new skin one in `TONES`, and a new class one in `WEAVES`.
Look at a new row close up, from the front, at an angle and from behind. Draw the player's own heroes
with `Wardrobe::hero`, never `Art::Class`.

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

**The town is one mesh made of one picture** (`DG-66`, [`town.rs`](client/crates/meld-client/src/town.rs)).
`client/scripts/make_town_tiles.py` draws the tiles and `town::plan` lays every street, house and
district out of them, so the whole place is one draw and at the sprites' own grain. A new building
is a function there, not a model. The trees are
[`trees.rs`](client/crates/meld-client/src/trees.rs), made the same way from `make_tree_tiles.py`,
and thin out when the player is behind one. The Shifting Lands' trees and cacti are
[`wild_trees.rs`](client/crates/meld-client/src/wild_trees.rs): a few shapes and four materials for
all of them, so never give one a material of its own. `plan` also says where a body cannot stand
(`Town::blocks`), and its tests hold what is easy to break by moving something: every district can
be walked to, nobody stands in a wall, and travelling never leaves you behind a building as the
camera sees it. Street lights cast no shadows: four that did made the town unplayable. It is
always the last of the light there (`world_render::TOWN_HOUR`).
The heroes an account has unlocked practise in the Drill Yard
([`drill_yard.rs`](client/crates/meld-client/src/drill_yard.rs), `DG-149`), all but the one the
player is walking about as; a new class needs a row in `PRACTICE`.

**The open world is drawn the same way** (`DG-78`, [`wild.rs`](client/crates/meld-client/src/wild.rs)).
`make_wild_ground.py` draws each biome's ground, cliffs and map colour, and the bridges;
`make_wild_tiles.py` draws what its rocks and plants are cut from. A tile is one world unit (32
pixels) in both, so nothing is stretched. Rocks are shapes built per biome and obstacle kind
(`wild::build`): a new one is a function there, and a test holds it to about the width it blocks.
Grass, flowers and rubble (`wild::floor`, `wild::bends`) come from the biome under each square, never
grow where a fight is being fought, and cast no shadows. Trees are not in it.
What is there to be used (what can be gathered, chests, dropped loot, benches, player buildings) is
[`props.rs`](client/crates/meld-client/src/props.rs) (`DG-83`), cut from `make_prop_tiles.py`'s
sheet; `MELD_PROPS=1` lays one of each out round the player. A new material or structure needs a
shape there, and a test fails until it has one. The gate home is the town's own (`town::outer_gate`).
There are no 3D model files.
Anything solid that is put down outdoors carries a [`Settled`](client/crates/meld-client/src/settle.rs)
(`DG-85`), which leans it with the hill and lets it down until no edge of it hangs in the air. A
child that has to lie on the ground under it goes at `flat_under`.
`MELD_WORLD_FEEL="hour=0.4"` holds a dive at an hour in fair weather; `sky_t` cannot, because the
server's clock sets the sky.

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
[`library.rs`](client/crates/meld-client/src/library.rs)): fighting, conditions, supplies, materials,
classes, and a bestiary of what the account has killed (`DG-106`, `GET /v1/bestiary`). Its pages read
the registries, so a new item is there with no more work; a new condition needs a row in `CONDITIONS`,
and a test fails until it has one. Never list, count or hint at a creature that has not been killed.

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
in [`glass.rs`](client/crates/meld-client/src/glass.rs)). Fractions, not content-sizing,
and every column's SLOT is spawned even when empty: the menu's row used to have no width at
all, so opening a third column re-centred the whole thing and clicking a nav item moved the
nav item you just clicked. Nothing shrinks; only `main` grows, so it absorbs whatever the
minimum widths leave over. Build new panels out of `glass::columns()` + `glass::column()`
rather than hand-rolled widths, and use `glass::row_chip` for list rows (full width,
left-aligned) and `glass::chip` for tabs. **Every shop is one of these**, in
town and in a delve: it builds a `CounterView` (keeper, purse, rows) and
[`counter_panel.rs`](client/crates/meld-client/src/counter_panel.rs) draws it, with the keeper on
the left, the goods in the middle and the one in hand on the right. A row says why it cannot be had
(`blocked`) before it is pressed. The travel column stands down while a counter is open.

**The board tells you what to go and do, and pays when you come home.** The Bounty
Board district used to be the one thing in town that said "come back later"; it is now
eight posted **hunts** (`AD-4`) — fell N of a kind, fell N elites or a Gatekeeper, reach
a depth, extract from a depth, clear a dungeon. A hunt is ONE registry
([`meld_proto::hunts`](shared/meld-proto/src/hunts.rs)) that both sides read: the server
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
a **bounty** ([`meld_proto::bounties`](shared/meld-proto/src/bounties.rs)) is generated for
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

**LEVEL AT DISTANCE IS RETIRED — a town grants SERVICES, not levels** (PG-2 → `BD-5`).
There is one departure point, the **Center Hub**, and it starts every hero at level 1. The
six authored deep hubs (d500 … d3250) and the `vanguard` "have you been there" gate are
gone, along with the idea behind them.

**The longer you are out there, the stronger you tend to be.** Level comes from XP earned on
the expedition, never from where you set off — which is why `AD-7` prices punching above your
weight. A **player-built forward town** is worth building for what it lets you *do*: rest at
an **inn** across sessions, **swap party members**, **resupply**, and buy an **NPC garrison**
with chits. Players do not log off mid-dive, so an inn is a **save point that can be
destroyed** — if the town falls while you are resting in it, you go with it. That one rule is
what makes the garrison worth paying for, and it makes depth *accumulated risk*: the deeper
you are, the more session boundaries your town has to survive.

The authored ladder was also self-defeating, not merely unfashionable: **d3200 ground demands
~level 251** to survive four basic hits from a *standard* creature (a level-100 hero survives
**1.4**), and levels are dive-scoped — so the d3250 hub could only be unlocked by a party
that had already walked to d3250 at level 1. It required what it was meant to grant. Supply
(`1 + 0.078d`, linear) does clear the terrain's quadratic demand at every old rung, crossing
at **d≈3350**; that crossing is the real reason ~d3250 is the structural end of the game.

⚠️ **`base_run_level` / `hubs::start_level` are now DEV/QA instruments only.** Nothing in
play reads them — they are the inverse of `MELD_START_LEVEL`, which sets a DISTANCE and lets
the level follow, and they are how deep content is measured at all. Held against each other
by a distance sweep. **Watch the arithmetic before flattening anything:** level costs are
stated in FIGHTS (`fights_per_level` climbs 2 → 21 by level 100, then **plateaus** to 31 at
the cap) and deep fights are 4.4-creature packs, so a *continuous* expedition reaches only
~d1150 / level ~43 in four hours, and the whole 1 → 255 climb is ~5,100 at-level fights
(~127 hours). The inn is what makes that a ladder instead of a wall — the session boundary
was the problem, not the curve's shape.

**A WAIT NOBODY NARRATES READS AS A HANG.** Entering the world is the longest pause in the
game — measured, **3.4-4.2 s in RELEASE** for the initial `area_count` chain, and up to twelve
whole re-draws when the guaranteed route does not hold — and the client used to be sent nothing
at all until `run.started`, so the descent screen could only tick an elapsed clock. It is
narrated now (`run.generating`, `WG-12`): `Arena::generate_reporting` hands each REAL pass to an
observer (the maze decided, each section with its own biome, the bend, the route walk, a
restart) and the screen names the pass, what that pass does, and an **honest** bar driven by
whatever the pass counts. ⚠️ **It cannot travel as an ordinary `Outgoing`**: the loop is blocked solid
through generation, so anything batched into `dispatch` arrives beside `run.started` and says
nothing. `emit_now` puts it on the session's own writer, which is a SEPARATE task on a
multi-threaded runtime and therefore flushes while this thread is still generating — the only
reason a blocking call can be reported live at all. ⚠️ And the callback is the CALLER's I/O:
`meld-world` stays pure, so the narrated world must be byte-identical to the quiet one
(`narrating_generation_does_not_change_the_world`), or generation stops being replayable from
its seed and §W5 persistence goes with it.

⚠️ **A RESTORE IS THE LONGEST WAIT IN THE GAME, AND THIS FILE USED TO CALL ITS SILENCE
CORRECT** — "a restored world is replayed in one un-narrated call; the clock is what covers
those". It is not one call and the clock did not cover it. `restore_world` runs the WHOLE
generator (every pass above, re-rolls included) and *then* walks the frontier back out and
replays the Shift log — strictly more work than a fresh draw — so every re-dive into a
persisted seed, which is most dives once §W5 is on, sat on the descent screen's wordless
fallback from the first frame to the last. Both extra passes carry a count and are narrated
(`stream`, `shift`); the observer is the same one a fresh draw uses, and the baseline is
forwarded verbatim because it is the same work. The remaining silent case is the honest one:
a re-dive into a world already LIVE in memory builds nothing, so there is nothing to say and
nothing to wait for.

⚠️ **AND THE SILENT STATE MUST NOT ECHO THE SUBTITLE.** With nothing reported the screen
stacks its static line over `pass_words("")`, and those were the same sentence at two sizes
over an empty bar — which is what the whole restore wait looked like, and reads as a
half-built screen rather than as a wait
(`the_wordless_state_does_not_repeat_the_subtitle`). For the same reason the bar keys on
whether a pass HAS a count rather than on the literal `"section"`: named, it left the two
longest passes in the game pinned at zero.

`MELD_DESCEND=<step>` pins one pass, because a held screen only ever shows whichever arrived
last — and every counted pass stages with a count, or the frame the layout has to survive is
unreachable.

**There is no hotkey for going home.** A Town Portal is an *item*, so spending one is an
explicit choice on the menu's **Map** column ("Return to town", enabled only while you
hold one) — the primary way out of a dive belongs somewhere a player can find, not on a
key they have to be told about. The deep portal stays an `[E]` world interaction, and
walking west into the city wedge is still an instant free return (no channel, no item).

**A co-op group outlives its run** (`SOC-1`, `meld_server::game::groups`). The `lobby.*` lobby IS
the group: starting a run leaves everybody in it, and a dropped connection keeps its seat. So never
read "in a lobby" as "waiting to start"; ask a member's `place` (town, run or offline). Rules:
[`behaviors/dungeons.md`](docs/behaviors/dungeons.md), "Co-op groups".

Build your **party of four** on the Join screen (keys 1–4 cycle each slot's class),
or preset it with `MELD_PARTY=explorer,psyker,resonant,explorer` /
`MELD_CLASS=psyker` (lead). `MELD_AUTOPLAY` self-drives the
loop for demos/screenshots.

## Testing

```sh
make check        # ← run this before opening a PR. What CI runs, both workspaces.
make test         # DB-backed conformance suite (boots a throwaway Postgres)
```

`make check` is one command on purpose: it runs exactly what
[`.github/workflows/check.yml`](.github/workflows/check.yml) runs, so local and CI cannot
drift. Adding a check means editing the `Makefile`, not the workflow.

⚠️ **CI runs it as TWO PARALLEL JOBS** (`server` and `client`), which is why the Makefile has
`check-server` and `check-client` and `check` composes them. One job doing both halves ran
**49-83 minutes against a 75-minute timeout**, so `main` was cancelled mid-run — everything
passing — roughly a third of the time, and a gate that goes red on its own schedule trains
everyone to ignore it (the same reasoning that keeps `qa/` out of CI). The halves are
genuinely independent: separate cargo workspaces sharing only `meld-proto` by path, and
neither reads the other's output. **Put a new check in the half it belongs to**; `make check`
locally still runs both, in the same order, which is the property worth protecting.

**World tests run only for a change to the world** (owner's rule). Generating worlds was nearly all
of the wait, and the first release is the dungeons, so `make check` leaves it to `make check-world`.
CI runs those when `meld-world`'s generation files or tests change, or when the pull request has the
label `world`: add it when the generation in `meld-world/src/lib.rs` or its numbers in
`balance.toml` change. A test in `meld-world` that a delve depends on belongs in `DELVE_USES` in the
`Makefile`, and one that needs a streamed world should share it (`deep_world` in
`server/crates/meld-world/tests/the_world_has_continents.rs`).

**It covers BOTH workspaces, and that is the point.** The Bevy client is a separate cargo
workspace sharing only `meld-proto` by path, so `cargo test --workspace` at the repo root
**never touches it** — a variant added to a shared enum can pass every server-side check and
still leave the game unbuildable. `ConsumableEffect::ThrownAll` did exactly that: `main`
could not build the client for several merges before anyone tried. If you touch a shared
enum, `make check` is the only thing that will tell you.

The pieces, if you need one on its own:

```sh
cargo clippy --workspace --all-targets -- -D warnings   # server; also COMPILES the qa/ tests
cargo test --workspace --exclude meld-qa                # server, DB-free
cd client && cargo clippy -p meld-client --all-targets -- -D warnings
cd client && cargo test -p meld-client
```

Use `cd client`, not `--manifest-path client/Cargo.toml` — the latter has been observed to
report success without relinking the release binary, which then boots as a *stale* build and
fails with a balance-parse error naming a field that no longer exists. Check the binary's
mtime before believing a boot failure.

The `qa/` suite is deliberately NOT in CI: it drives real bot clients through real-time loops
with wall-clock deadlines, and those flake on a loaded shared runner — a job that goes red on
its own trains everyone to ignore the light. `make check` still *compiles* those tests, so a
broken one fails there.

**`--no-fail-fast` is not optional on the `qa/` suite.** Every test there is its own
binary, and cargo stops at the FIRST binary that fails — so one red test silently
skips every binary after it while the run still reads as a single failure. A stale
`dungeon_trap_death` masked real breakage in the potion, portal and harvest tests
that way for a whole session. `make test` passes the flag for you.

The engine (`meld-battle`) and world (`meld-world`) are pure state machines with no
wall-clock/RNG-globals/I/O, so they are exhaustively unit-tested. The `qa/` suite
drives **real headless bot clients over the real wire protocol** — no shortcuts, no
client-side combat math: `four_players_kill_monster`, `extraction`, `death_durability`,
`progression`, `raid_merge`, `auth_conformance`.

### Play it yourself: the MCP server (`mcp/`)

A `qa/` test measures a question you already knew to ask. **`meld-mcp` lets you pick up the
controller** — it boots the whole server in-process on an in-memory DB (no Postgres, no
port to collide with) and exposes the game as tools: `new_game`, `look`, `walk`, `battle`,
`abilities`, `act`, `auto_battle`, `interact`, `say`, `chat`, `wait`. Every tool is a
**player input over the real wire protocol**; nothing reaches into `MazeInstance`, because a
harness that reads the engine measures the model, and the model is what has been wrong every
previous time.

```sh
cargo build -p meld-mcp     # `.mcp.json` points at target/debug/meld-mcp
```

**It also plays beside people** (`AX-8`, [`agent-companions.md`](docs/behaviors/agent-companions.md)):
`join_game` signs in to a running server and joins a lobby by code, and `orders` (follow,
explore, hold) are carried out in real time by `mcp/src/companion.rs`. The game's own file run
with `--agent` is the same tools. `playtest.rs` puts two agents on one live server.

**A LOG YOU CANNOT ATTRIBUTE IS A LOG YOU CANNOT MEASURE FROM.** Two creatures of the same
kind share a name, so `thornback_boar -251` could be either boar — which, in a pack fight,
makes the battle log unreadable exactly where packs are the thing being measured. Duplicated
names carry their position among their own kind (`thornback_boar#1`). Playing one pack fight
produced what looked like a creature damaging its own ally; a test proved the targeting
correct (`a_creatures_all_enemy_ability_spares_its_own_faction`) and the LABEL wrong.

**A harness that cannot see the bag measures nothing about the bag.** `run.backpack_update`
rides the wire as `{changes: [{item, delta, cause}], chits_delta}`, and the harness read it
as `{added, removed}` with a `count` — both lookups missing silently, so **every `look` in
this harness reported an empty backpack no matter what you had gathered, spent or looted**,
for as long as it has existed. Any measurement taken through it that involved materials,
chits or loot was blind. The same applies to VERBS: building shipped as three player
intents (`BD-2`) with no harness verb, so the loop could not be driven at all from the tool
that exists to drive it. A player verb without a harness verb is a verb nobody measures.

`new_game` takes the DEV/QA overrides as arguments rather than env vars: `party`, `seed`,
`tutorial`, `start_level`, `gear_tier`, `end_fight_at`, `biome`. `MELD_START_LEVEL` sets a DISTANCE and lets the level follow from it (`base_run_level` and creature level both read 40 at d500), because level and depth are the same fact and a party holding one without the other cannot exist. It streams the frontier out and spawns you **on the route** at that depth (`Arena::route_point_at`) — *not* at `(reach, 0)`, which is what it used to do: WG-4 bends corridor y into an ANGLE, so a distance is a whole RING and `(reach, 0)` is one arbitrary point on it while the clear path crosses that ring somewhere else. Measured across five seeds at d1269, the old landing stood **600-1,811 units of arc off the route**, which put everything the world anchors to its route — the deep portal, the Gatekeeper in the pass, **the end fight** — a quarter-turn away from any party started deep. At seed 424242 that is why the end fight had never once been played: its bosses sit at angle -87° while the party stood at 0, outside the interest cull, and `walk toward:<id>` cannot steer at an entity absent from the snapshot (120 seconds of walking, zero units moved). Extraction still assumes d0, which is why it is a TEST flag and not a departure hub — everything past
roughly level 16 is authored for a party that walked an hour to reach it, and PG-2's hubs
are deliberately inert, so without it the only level deep content could be observed at was
1, the one level it was never tuned for.

**The clock does not stop while you think.** A fighter awaiting input stops filling its own
gauge, but everything else keeps ticking, so wall-clock between two tool calls is play-time:
33 seconds spent composing the next call is a whole boss fight, resolved by the 15-second
auto-act. Anything being *measured* must therefore happen inside ONE tool call
(`auto_battle`), or with the calls queued back-to-back. This is also why `turn_timeout_ms`
is not a safe knob to widen for an agent: a longer window is strictly more enemy turns.

**A policy that plays badly measures its own incompetence.** `auto_battle`'s stands on three
rules learned by watching it fail: a spent once-a-fight call (`spent:<key>`) must not be
re-pressed, a Hunter must ATTACK to bank the Adrenaline its skills spend (opening with its
capstone contributed literally nothing for six straight turns), and a hurt party wants its
healer to heal. Fixing those took a geared level-100 party from 4.4% to 11.5% of the end
fight — a bigger swing than most tuning changes, so read any number from a weaker policy as
a floor, not a result.

**A Psyker's `skill_kind` is an OP, not an ability key** — `cast:<kind>` / `reinforce:<kind>`
/ `revoke:<kind>`, and `resolve_psyker` silently falls through to `hold` on anything else.
Sending the bare key spends the turn doing nothing, successfully, which is exactly what a
Psyker party looked like from outside for two rounds of measurement.

### Visual verification (screenshots, not interactive driving)

For anything the game renders (HD-2D art, HUD/UI, overworld, battle screen),
**verify by NATIVE screenshot**. There is no browser client and no DOM to inspect —
Bevy paints to its own window — so the loop is: boot the self-contained binary with the
flags that put the game in the state you want, ask it for a frame over the file channel,
and read the PNG.

```sh
# One binary, no Postgres, no port: server baked in, assets embedded.
# `own-server` instead of `embedded-server` reads the art from disk (set BEVY_ASSET_ROOT to
# client/crates/meld-client) and does not repack all of it whenever one picture changes.
(cd client && cargo build -p meld-client --release --features embedded-server)
# Boot it in the state you want to look at…
MELD_AUTOPLAY=1 MELD_BIOME=forest MELD_SEED=424242 MELD_START_LEVEL=45 \
  MELD_PARTY=hunter,psyker,resonant,hunter client/target/release/meld-client &
# …then ask for a frame: touch the request file, wait for the PNG.
touch /tmp/meld-game-shot-request      # → /tmp/meld-game-latest.png
```

⚠️ **TWENTY AGENTS SHARE `/tmp`, SO THE REQUEST FILE IS ANSWERED BY WHOEVER POLLS FIRST.**
Every running client watches the same three paths, and a capture you asked for can be
another agent's Join screen — byte-identical run after run, which reads as your own change
having broken the renderer. `MELD_SHOT_CHANNEL=<dir>` moves the look file, the request and
the capture into a directory of your own; use it for every measurement, and `pgrep -fl
meld-client` before believing a frame. Also check `pmset -g log | grep "Display is turned"`
— with the display off every capture is black whatever the code does.

`/tmp/meld-game-look.json` sets the survey camera (`cam_pitch`, `cam_dist`, `fog_start`,
`fog_end`, `orbit`) so a whole stretch of the maze is in frame rather than the
over-the-shoulder default. `client/scripts/view_biome.sh <biome> [seed] [frames]` wraps
the whole dance for one biome.

**Every dev/QA toggle is a `MELD_*` env var.** The `?query=` half of each flag went with
the wasm client, and `flags.rs` is one reader per flag now instead of two.
`MELD_PARTY` / `MELD_CLASS` preset the party, `MELD_AUTOPLAY` self-drives the loop, and
`MELD_CITY` (+ `MELD_WALL` for the Vanguard Wall, `MELD_SHOP` for the counter,
`MELD_FORGE` for the Forge & Alembic, `MELD_YARD` for the Drill Yard, `MELD_CITY_AT=<n>` to
stand at district `n`) parks in Last City
— handy for deterministic screenshot states. `MELD_TALLY` holds an extraction haul on
screen, since the real one rolls off on a timer long enough to be gone before a capture
lands. `MELD_YARD` does two more things for the same reason: it stands the town tour down
(a modal card nothing presses for you, centred on the panel you asked to look at), and it
stands the ACCOUNT up to four slots and the full roster client-side — an in-memory account
is always a brand-new one, so the only frame the party screen could otherwise produce is
one hero beside one class, which is not a size at which a layout can be judged.
`MELD_SCREEN=lobby|descend|died|extracted|field` opens on a full-screen card that otherwise takes
a whole run to reach, and `MELD_INVENTORY=1 MELD_MENU=<page>` opens the menu on that page.
**`MELD_PURSE=<chits>`** gives a new in-memory account that much money, some of every material,
both trades and every unlock, so a counter has something to sell and buy. `MELD_HURT=1` with it
starts a dive hurt, with the second hero fallen. `MELD_CONDITIONS_OPEN=<n>` with it leaves the
delve conditions past the `n`th shut.
**`<MELD_SHOT_CHANNEL>/meld-game-hands`** plays the game for you: put lines such as `press Buy`,
`key Tab`, `hold W 2`, `type AB12`, `wait 1`, `shot 3`, `list` and `lint` in that file and they are done in order
with the real mouse and keyboard ([`hands.rs`](client/crates/meld-client/src/hands.rs)). Use it on any
menu you change: a picture shows how a button looks and never that pressing it does nothing.

⚠️ **A FRAME MEASUREMENT THROUGH VSYNC MEASURES THE DISPLAY.** `MELD_FPS=1` prints
`frame_time`, and Bevy presents with `AutoVsync` by default — so a GPU that finishes inside
the refresh interval reports the INTERVAL, and every A/B comes back "no change" however much
work is removed. Measured through the cap, **30x fewer pixels and 15.5x fewer ground vertices
BOTH read as no change**; uncapped (`MELD_VSYNC=0`) the same two arms moved -69% and -74%.
Two hypotheses were "refuted" by a clamp before anyone noticed. **Uncap before concluding
anything about where a frame goes** — and cap it again to play, since the uncapped renderer
is not the game's pacing.
⚠️ **AND `DepthOfField` WAS INERT FOR AS LONG AS IT EXISTED — the fourth of these.** The camera
spawned it unconditionally and it did nothing: Bevy's DoF reads the depth texture and this
camera had no prepass, so the authored tilt-shift never once ran. Adding the prepass for the HP
decals switched it on by accident, and at the authored `aperture` 2.2 it softened the whole
arena, pixel-art sprites included — which is the one thing this renderer must not do. It is
`Look::aperture = 0` (off) now, and any positive f-stop turns it on. The rule these four share:
**a feature nobody could see was never tuned**, so switching one on is a LOOK CHANGE and belongs
in its own pass rather than riding in on an unrelated one.

⚠️ **THE COST OF A FRAME IS ITS PIXELS** (`DG-85`, [`world_view.rs`](client/crates/meld-client/src/world_view.rs)).
On a Retina screen the world is drawn at 1440 lines and enlarged, and the menus at the screen's own
size by a camera of their own, so never look for the UI's camera with `Camera3d`. `MELD_LINES=<n>`
sets the lines, 0 for the screen's own. `MELD_FPS=1` prints `game only` beside each frame time: the
part that is the game's own work and not drawing. Compare whole runs of 15 seconds or more, taken in
turns; swapping something in and out several times a second does not show what the GPU pays for it.

⚠️ **And `MELD_WIN` was INERT for as long as it existed**, which is the third time this repo
has tuned through a broken instrument (`MELD_GEAR_TIER`, the MCP backpack). `mode` was
`default_window_mode()` unconditionally, so the window always took the monitor's video mode
and `resolution` stayed the *windowed fallback* its own comment names — the pixel count never
moved, and the fill-rate A/B its comment promises answered confidently about nothing. It
leaves fullscreen when asked now. `MELD_GROUND_SUB=<n>` is its counterpart for the half
`MELD_WIN` structurally cannot see: the ground is ONE mesh of 161,604 vertices, each running
`total_height` five times (once to displace, four for `terrain_normal`), and none of that
scales with pixels.
⚠️ **Any timing taken on this box while other agents build is noise** — measured at load
average 29-49, identical configs drifted 24 -> 35 ms back-to-back and produced a 92 ms
"baseline" that was pure contamination. Prefer a SAME-PROCESS A/B (`LOOK_FILE` toggles flip
live) over separate runs, and read a suspicious result as the instrument before the code.
⚠️ **AND A LIGHT-DENSE SCENE OVERFLOWS THE CLUSTER INDEX LIST, WHICH BEVY ONLY LEARNS A FRAME
LATE.** GPU clustering writes one `u32` per (froxel, light) pair into a single per-view list,
sized at 65,536 by default, and detects the overflow by reading the GPU's own count BACK — so
an overflowing scene renders with TRUNCATED light lists ("the scene lighting may have been
corrupted for a few frames") before the resize lands. Last City is over the line: a `NightLamp`
per townsperson plus the magitech pylons is ~30 point lights of real range standing in one
plaza. `ClusterCapacity` ([`main.rs`](client/crates/meld-client/src/main.rs)) sizes the list up
front, in `Plugin::finish` — the resource does not exist until `PbrPlugin::finish` builds it
from the `RenderAdapter`, so neither `build` nor a `Startup` system can reach it in time.
⚠️ **Do not round the capacity up "to be safe":** the whole list is zeroed and re-uploaded
EVERY frame, per view, so capacity is per-frame bandwidth and not a one-time allocation.
`MELD_CLUSTER_INDICES=<n>` is how it gets re-measured — set it LOW and the resize warning
reports `next_power_of_two` of the TRUE demand, since the GPU counts what it needed regardless
of what the buffer could hold, so one warning from a tiny start answers outright instead of a
ladder of doublings.

**THE TICK HAS A CLOCK NOW, AND A BENCH.** `MELD_TICK_STATS=1` logs per-phase mean/max every
five seconds (`meld_server::prof`, `target: meld_tick`); `cargo test --release -p meld-server
-- --ignored --nocapture tick_budget_at_depth` is the standing benchmark (a d1269 world, one
walking player, 200 ticks, phase costs, the inner `meld_world::profile` counters, and the
snapshot's wire size). Every change to the loop gets its before/after from there, not from a
comment. On this box read means AND maxes with the load average beside them: at load 130 the
same code drifted 2x run to run, and a 100 ms max is usually the scheduler, not the code.

**A CREATURE NOBODY CAN SEE STEPS AT A WALKING PACE.** `[ai] creature_active_radius` (240) /
`creature_far_slices` (10): near any avatar a creature steps every tick; further out it steps
once every ten ticks with the accumulated `dt` and only WANDERS — no skirmish, no player to
chase. The skirmish grids and the clash index cover only the near set. Measured at d1269
this took the creature step from 44.8 ms to 3.5 ms a tick. A world with no avatars keeps the
full rate, so the world-gen tests that step a world still measure what they always did.
⚠️ Keep the active radius above `interest_radius_chunks × chunk_size` plus the widest perk
reveal, or something a player can see moves in ten-tick hops.

**THE STREAMED EDGE IS A WALL, NOT A STALL.** `Arena::apply_move_with` refuses a radial step
past `cursor - [worldgen] frontier_hold_margin`, so a player can never outwalk generation on
foot: they are held for a beat at the edge while the prefetch thread (kicked two lookaheads
out) finishes. The synchronous fallback in the tick still exists for PLACEMENTS past the edge
(a deep start, a rescue), generates one section a tick, and logs a `warn` with its cost — a
`frontier generated on the tick` line in a play session is something to look at, not a
normal event.

**THE CLIENT RECEIVES DELTA SNAPSHOTS; THE HARNESSES RECEIVE FULL ONES.** The Bevy client
sends `movement.snapshot_mode {delta: true}` on `session.authenticated`, after which each
`world.snapshot` carries only new or changed rows plus `removed` ids (`wm::Snapshot::delta`);
the first snapshot after any gap — a battle, a dungeon, a connection — is always full. QA
bots and `mcp/` never ask and parse full snapshots as before. Measured: 70.9 KB → 3.6 KB a
tick at d1269. A new snapshot consumer that wants deltas has to keep the map itself.

**UI REDRAWS ON CHANGE, NOT ON FRAME.** Thirteen panels tore their node trees down and
rebuilt them every frame (layout plus glyph shaping, for text that changes ten times a
second at most). The pattern is `is_changed()` on every input at the top of the system —
and a resource that is aged every frame has to be touched only when something is live
(`advance_hit_fx`, `advance_atb_flash`), or its flag is always on. A plate that FOLLOWS
something (the action HUD, a mob nameplate) keeps a content key and is moved in place;
`glass::redraw_key` hashes the inputs. Write a `Transform`, `Visibility` or material only
when the value moved — a `DerefMut` write flags it changed whether or not it did, and every
flagged transform is re-propagated and re-extracted. **A material most of all**: `Assets::
get_mut` flags the asset modified and the render thread rebuilds its bind group, so a system
that re-sets the same texture or tint on every sprite in view every frame costs the frame
6 ms (measured, `SC-10`). Read with `get` first and take `get_mut` only when the value moved;
a continuous pulse gets quantised so its writes land a few times a second. **And ONE cube
shadow map per scene**: a shadowed point light is six scene passes a frame, so `illuminate_players`
lets only the strongest lit lamp cast — a night fight with six lamps ran 37 views a frame and
18.6 ms of render thread, 3.0 ms with one caster.

**`terrain_height` MUST NOT ALLOCATE.** It runs per entity that moved, per detail cell, per
grass blade, and per minimap tile; every landform table behind it is an `Arc<Vec<_>>`
(`shore_data()` is seven refcount bumps). A caller that needs an owned, sorted copy clones
the `Arc`'s contents explicitly (`(*ridges()).clone()`) so the cost is visible at the site.

⚠️ **Autoplay takes no onboarding, and that is load-bearing for this loop.** The town
tour and the "Before You Dive" card are modal, nothing presses their buttons for you, and
`city_input` returns early while a tour step is open — so autoplay used to sit in the hub
forever and every "biome" screenshot ever taken this way was of the plaza. Both now opt
out under `autoplay_flag()`. If a new onboarding card appears, give it the same guard.

#### Biome/scenario harness (native embedded build)

Two server-side env overrides (read only at the server boundary; `meld-world` stays
pure) let you load a SPECIFIC world on demand instead of random-walking into it:

- **`MELD_BIOME=<forest|desert|ashfall|tundra|mire>`** pins *every* section to that
  biome (and forces the tutorial off), so you can inspect one biome's maze directly.
- **`MELD_SEED=<u64>`** fixes the world layout for reproducible screenshots/repros, and every
  dungeon in it: the Nth descent of a fresh process is always the same one. Unpinned, the
  clock goes into each descent's seed.
- **`MELD_BUILD=1`** is the **building sandbox**, and it is the only way to examine the
  build loop by hand. One flag implies effectively unlimited structural stock (999 of every
  wood and stone), no wildlife, no tutorial, and — the part nobody guesses — it **stands you
  off the clear path**. A run starts every avatar at the ORIGIN, the origin is on the trail,
  and `nothing_may_be_built_on_the_clear_path` refuses every build there: so a fresh dive's
  build row does nothing, and it looks exactly like a broken button rather than a rule.
  Combine with `MELD_PARTY` for the crew — `MELD_BUILD=1
  MELD_PARTY=smithwright,keeper,explorer,resonant` is the whole crafting bench in one line
  (a Smithwright and a Keeper are what the FIELD BENCH rows need; raising a wall or an
  anchor is not class-gated at all).
- **`MELD_BARREN=1`** strips every creature from the world, every tick (a delve's packs are
  still drawn but stand still and start no fight). Art and shader
  work does not want wildlife: a boar standing in front of the water is the frame you were
  trying to take, and a capture retried until the fauna wanders off is a capture taken
  against whatever happened to be on screen. It is also the cheap way to hold a deep world
  open — `step_creatures` is the expensive half of the tick — so a survey shot at the
  frontier costs a fraction of a populated one. Per-tick rather than at generation because
  the world STREAMS; a one-time clear looks barren near the hub and quietly repopulates
  further out, which is the worst of both.
- **`MELD_DELVE_SEED=<u64>`** replays one dungeon. Every descent logs
  `delve.descend delve=<name> seed=<n>` at info; run with `MELD_DELVE=<name>
  MELD_DELVE_SEED=<n>` to get its floors, goals, bosses, shops, levels, chests and nodes
  again. It covers every descent in the process. Chest contents roll from that seed, the
  chest and the account, so the same account gets the same loot back.
- **`MELD_DELVE_FLOOR=<grid|d<N>|shop>`** starts a delve on that floor; `:boss` after it starts
  beside its boss, `:trap` beside one of its traps, `:packs` between two packs on its trail,
  `:stair` just west of its stair down. `:<x>,<y>` starts on that square.
- **`MELD_COACH=1`** with `MELD_AUTOPLAY` shows the first delve's lessons and asks at its
  stairs, as for a new player (`delve_coach.rs`). Autoplay alone has neither. Nobody answers
  the stair, so the run stops there. The two lessons that stop a fight (`guide.rs`, DG-104) never
  come under autoplay: use `meld-game-hands` on a fresh account to see them.
- **`MELD_SPLIT=split|spores|howl`** with `MELD_BATTLE=1` shows a slime coming apart, a fungus growing
  another or a wolf calling one, over and over. These three are wind-ups with no tell (`growing.rs`).
- **`MELD_WINDOW_AT=<x>,<y>`** with `MELD_WINDOWED=1` creates the window there, in desktop
  pixels, without taking the keyboard, so a run opens on the screen its watcher wants. Add
  `MELD_OFFSCREEN=1` to keep it under the other windows and still capture.
- **`MELD_LOOK=<look>`** draws every delve floor as that kind of place (`meld_proto::looks`, e.g.
  `drowned_temple`), and `MELD_ARENA` takes a look as well as a biome (DG-76).
- **`MELD_GOAL=<clock|gate|claws|blades|light>[:<seconds>]`** has every delve floor show that
  goal with that much of its clock left (drawing only), and **`MELD_GOAL_AGE=<seconds>`** holds
  it that far into coming down (DG-64). `MELD_GOAL=clock:20` is a floor falling in. With `MELD_ARENA` the mockup
  fight happens on that floor.
- **`MELD_FOUND=<tier>[:<rarity>]`** starts a dive with a found piece for every slot of every hero, worn by
  nobody, so putting loot on can be tried.
- **Traps and puzzle pieces are [`contraptions.rs`](client/crates/meld-client/src/contraptions.rs)**,
  cut from the floor's own stone and joined to the nearest wall. `trap:<kind>:hidden` is one only a
  Shifter is sent (DG-81): run with a Shifter in `MELD_PARTY` to see it, without one to be hit by it. `MELD_PIECES=1` lays every one of them out round the player. `MELD_PIECES=his` lays out the All-Father's own (DG-89), which are alive (`Life`). `MELD_PIECES=hers` lays out Termina's railway with a train going round it (DG-95). `MELD_PIECES=grown` lays out what is on Nestiph's floor (DG-96, `growths.rs`).
- **Ometus's floor (DG-100) repeats whatever is done on it**: ghosts, stones, two-plate gates and a bell's bridge
  (`meld_dungeon_run::echoes`, drawn by `echo_fx.rs`), and three creatures (`meld_battle::again`). Go there with
  `MELD_DELVE=underfold MELD_DELVE_FLOOR=d14:<x>,<y>`: bridge `70,38`, stones `13,60`, plate `10,24`. `delve_sim`'s `heeds`
  is a player who knows the rule.
- **`MELD_RIGGED=1`** makes every delve trap that can rig its room do it (DG-59);
  `MELD_RIGGED=<room>` makes each of them that room. `MELD_ROOM=<room>` with
  `MELD_ARENA=<theme>` holds the battle mockup in it, striking every three seconds;
  `MELD_ROOM=<room>:<seconds>` holds its clock at that many seconds left. Rooms:
  `acid_mist`, `poison_darts`, `furnace`, `crushing_walls`.
- **`MELD_DUNGEON=<name>`** forces which authored dungeon a descent loads (any
  `[[floor]]` def in the content pool, e.g. `guardia_forest`), so you can screenshot
  a *specific* dungeon instead of whichever the entrance rolled.

- **`MELD_END_FIGHT=1`** (+ optional `MELD_END_FIGHT_AT=<distance>`, default 30) drops
  **the end fight** — EW's three named bosses — next to the hub instead of an hour's walk
  out at d3200. It only moves WHERE the encounter is placed: the bosses carry authored
  absolute stats (`set_piece`), so the fight you meet at d30 is numerically the one you
  would meet at d3200. Keep `MELD_END_FIGHT_AT` above `[ai] hub_safe_radius` (13) or no
  creature spawns there to promote and nothing is placed at all.
- ⚠️ **`MELD_GEAR_TIER` WAS INERT, and the measurements taken through it are suspect.**
`form_run` dressed the party, then `flush_gear_loads` mirrored the real (usually empty) Vault
into the world a tick later and overwrote it — so the flag held only until the first gear load
landed. Measured today at tier 3: a level-28 party's skills did **-103 and -127 dressed, and
-103 and -127 undressed**, identical to the digit, over an 80-turn fight against an 83-turn
one. The dressing is now applied wherever `gear_bonuses` is written (`dress_for_dev`), not
once at form_run. **Anything concluded from a "geared vs ungeared" comparison should be
re-measured** — including the end-fight note that an ungeared level-100 party lasted 26
hero-turns to a geared party's 25, which is exactly the reading an inert flag produces.

**`MELD_GEAR_TIER=<n>`** dresses every hero as though wearing a full six-slot set of
  tier-`n` insured epics, without a Vault full of them. The end fight is tuned as a **gear
  check** (tier-32 gear is ~3.5x survivability there), so without this the only observable
  case is the ungeared one — which is exactly the number that does not need checking.
  ⚠️ **Neither flag gets you an automatic screenshot OF the fight.** Autoplay walks the
  clear path and the bosses sit at a scattered creature position, so it does not reliably
  collide with them; the placement is verified by
  `lowering_the_floor_brings_the_end_fight_to_the_hub` rather than by a captured frame.
  Watching the fight itself still wants a `qa/` bot that steers into it — which is what a
  real tuning pass should use anyway, since it can report rounds and damage rather than a
  picture.

Combine with `MELD_AUTOPLAY` + the file-channel screenshot request. The wrapper
`client/scripts/view_biome.sh <biome> [seed] [frames]` boots the embedded binary with
those flags, sets a pulled-back survey camera via `LOOK_FILE`, and drops
`/tmp/meld-biome-<biome>-<n>.png`. Density ramps with distance (the hub ring is
deliberately sparse), so let it walk out a few frames to see the maze thicken.
## Working alongside other agents (up to ~20 concurrent)

Many agents share this one repo at once. The workflow is built to make that safe — but
only if you respect two shared, machine-global resources: the **server port** and the
**local Postgres**. Read this before you run anything.

- **One worktree per agent; stay in yours.** Each agent works in its own git worktree
  under `.claude/worktrees/<slug>` on its own branch (`claude/<slug>`), branched off
  `main`. Never edit, build in, or delete files in another worktree or in the primary
  checkout — you only touch your own tree. When you're done, `make stop` (below) then
  `git worktree remove <path>` to clean up.

- **Never switch branches — one branch, one worktree.** Your worktree is pinned to
  `claude/<slug>` and *stays there*. Do **not** `git checkout <other-branch>` / `git switch` /
  `git reset --hard <other-branch>` / `git branch -f`, and never touch the primary checkout
  or another agent's worktree. The worktree model exists precisely so nobody has to switch
  branches in a shared tree — switching yanks the files out from under whatever you (and, in
  the primary checkout, the other 19 agents) were doing. Need code from another branch? Bring
  it *to* your branch with `git rebase main` / `git cherry-pick <sha>` / `git merge` — never by
  checking the other branch out. (Git refuses to check out a branch already active in another
  worktree, but don't lean on that as your only guard.)

- **Give your server a unique port.** `MELD_ADDR` is a *single fixed port* (default
  `127.0.0.1:18090`). If two agents run `make play` / `make server` / `make smoke` on the
  default, the second fails to bind. Pick a per-agent port and export it, e.g.:
  ```sh
  export MELD_ADDR=127.0.0.1:181NN   # NN unique to your worktree (18101, 18102, …)
  make server                        # or play / play-dev / smoke — all honor MELD_ADDR
  ```
  `make stop` kills only the server on *your* `MELD_ADDR` port (`lsof tcp:$PORT`), so it
  never disturbs anyone else. **Never** `pkill cargo` / `pkill meld-server` — that kills
  every agent's server on the box. Stop yours by port.

- **`make play` keeps its saves in its own Postgres** (port `5435`, data in
  `~/.meldworld/pg`), so an account outlives any worktree. It holds real progress: never
  stop, wipe or test against it.

- **Postgres is shared on purpose — don't fight it.** `make server`/`make smoke`/`make test`
  reuse a single local Postgres (port `MELD_PGPORT`, default `5433`; data under `target/pg`;
  DB `meldworld`; trust auth). Whoever boots first starts it; everyone else *reuses the one
  already listening* on that port. This is by design and is safe because:
  - the schema is idempotent + additive (concurrent boots don't clash), and
  - the QA suite isolates every run behind **unique UUID-suffixed accounts**, so many
    agents can `make test` at the same time without stepping on each other.
  Therefore: **never** `pg_ctl stop`, `dropdb meldworld`, `rm -rf target/pg`, or truncate
  tables — you'd break every other agent's server and tests. Don't write tests that assume
  an empty DB or use fixed usernames; mint a fresh UUID account like the existing tests do.
  If you genuinely need an isolated DB, set your own `MELD_PGPORT`/`MELD_PGDATA` (then you
  own that instance's lifecycle) rather than mutating the shared one.

- **Build cache & disk.** Each worktree compiles its own `target/` (several GB) — 20 of
  them is a lot of disk and 20 cold Rust builds. To share one build cache across worktrees
  on the same machine, export `CARGO_TARGET_DIR=/abs/shared/target` (Cargo serializes
  builds behind a lock, so this trades disk for occasional build waits). The Bevy client is
  a **separate** workspace under `client/` with its own target — the same applies there.
  `target/` is gitignored, so build artifacts and `target/pg` never get committed.

- **Coordinate on global files — prefer additive edits.** These are shared across every
  branch and are the main merge-conflict hotspots: `balance/balance.toml`, `meld-proto`
  wire types/enums, the spec docs (`GDD.md`, `CANON.md`, `behaviors/`, `interfaces/`),
  `AGENTS.md`, and `Cargo.lock`. *Adding* a `[TUNABLE]`, an enum variant, or a new message
  is conflict-friendly; renaming, reordering, or reformatting existing entries collides
  with everyone. Keep each change small and scoped to one crate/feature, and rebase your
  branch on `main` before opening a PR.

- **Always rebase onto latest `main` before opening a PR *and* before requesting review**
  — this is the standard, not an optional last step. `git fetch origin main && git rebase
  origin/main`, resolve conflicts, then **re-run the build + the relevant tests on the
  rebased code** (a clean rebase can still change behaviour). With ~20 branches in flight,
  `main` moves under you constantly; a stale branch merges broken. Real example: the
  concurrent-battles work and the verticality PR both edited `check_touch` in `meld-world`
  — only a rebase surfaced the same-function conflict (elevation check *and* the
  `in_battle` skip both had to survive). If your branch was cut days ago, rebase before
  you touch it again, too.

- **Commit/push only when asked** (see Conventions). Twenty branches merge more cleanly
  when each is a tight, single-purpose diff.

## Conventions

- **Server-authoritative, always** (CANON §S, D11). All combat math, movement, loot, and
  world generation happen server-side. The client sends *intents* and renders whatever
  the server reports — it never computes combat or generates world content.
- **No gameplay literal in code** (working agreement #2). Every tunable number lives in
  `balance/balance.toml` behind the `meld-balance` loader. Formula *structure* is code;
  *coefficients* are config. Adding a mechanic ⇒ add its `[TUNABLE]`s to `balance.toml`
  and a field to the `meld-balance` struct.
- **Deterministic engine.** `meld-battle` and `meld-world` must stay pure: no `Instant::now`,
  no global RNG, no I/O. Seeded PRNGs only (world gen uses a splitmix64 from the instance seed).
  This is what makes them unit-testable and the game replayable.
- **Wire protocol** (`meld-proto`): realtime envelope is `{type, seq, ts, payload}`, snake_case
  on the wire (CANON §I). Per-session monotonically-increasing `seq`. C2S = intents, S2C = authoritative state.
- **Extending combatant state without a proto change:** per-combatant extras ride the
  `Combatant.statuses: Vec<String>` field as `key:value` tokens the client parses —
  `class:<key>`, `barrier:<n>`, `regen:<n>`, `evasion:<pct>`, `adrenaline:<n>`, `adrenaline_max:<n>`,
  `focus_slots:<n>`, `focus:<kind>:<stacks>`, `pack:<leader|minion>`, and the timed tokens
  `marked` (Explorer Trailblaze: everyone hits it harder) and `distracted` (Explorer
  Misdirection: it swings wide, and the party can flee), `hasted` (a real haste — the gauge
  fills faster while it holds).
  A token nothing renders is a token that does not exist to the player: `pack:` drove
  combat (pack rout) for a long time without reaching the client, so a leader at 1.7x HP
  and its minion at 0.45x — the same species, 3.8x apart — drew at identical size and read
  as a bug. **A token that never left the server is the same bug, one step earlier**:
  `boss_kind` (FS-4) reached the client only at battle assembly, so an end-fight peer, a
  Gatekeeper in the pass and a bounty mark all rode the overworld snapshot as the host
  creature they overlay (`mob:bog_stinger:beast`) and drew as ordinary fauna — the thing
  the whole walk out is pointed at was unidentifiable until you touched it. It rides the
  mob tag now (`:boss:<key>`, a `key:value` token in the same SET as `held`/`clash`/
  `quarry`), and the client draws its sprite set and its title from
  [`meld_proto::bosses`](shared/meld-proto/src/bosses.rs) — one registry, because ten
  names copied to the far side of the wire is a copy that goes stale.
  Prefer this over adding wire fields for slice-scoped additions.
- **Distance is the difficulty axis.** `tier(d)=floor(d/100)`, `mlevel(d)=max(1,round(d/12.5))`,
  and creature power is **three different curves, not one**: attack
  `stat_mult(d)=(1+d/500)^2.0`, defence `(1+d/500)^0.7`, and HP **linear in tier**
  (`1 + 5.4 × tier(d)`). At d3200 that is 55x attack and **171x HP** — so anything sized as
  "a multiple of the local creature" out there is far bigger than it reads. The single
  `^1.25` this line used to claim was wrong on all three counts, and sizing a set piece
  against it produced a boss ~14x harder than any party can bring. **Read
  `[world_scaling]`, never this sentence, before tuning anything against depth.**
  All threshold checks use the **floored integer** distance.
- **Git worktree layout.** Work happens in worktrees under `.claude/worktrees/`. Branch off
  `main`; commit/push only when asked. Co-author trailer: `Co-Authored-By: Claude <noreply@anthropic.com>`.
  Many agents share this repo at once — see [Working alongside other agents](#working-alongside-other-agents-up-to-20-concurrent)
  for the port/Postgres/build rules that keep concurrent runs from colliding.

## Combat & class taxonomy

Use these terms consistently in code, comments, and UI.

| Term | What it is |
|------|-----------|
| **Run** | One player's ephemeral dive (`PlayerRun`): run-level, XP, backpack, result. Ends on extract or death. |
| **MazeInstance** | One seeded world + its party's runs. Ephemeral; discarded on close. |
| **Area** | A stretch of the seeded corridor in one biome, holding several creatures + a portal. Areas trend larger with depth. |
| **Party** | A player's battle team of up to `party_size_per_player` **heroes of mixed classes** (default: Explorer + Psyker + Resonant + Explorer). Each hero is commanded by its own class's menu. |
| **ATB** | The 100 ms-tick combat: each fighter's gauge fills by `speed_stat/gauge_fill_divisor`; a turn fires at gauge 1.0. Players get a 15 s window then auto-act. |
| **Barrier** | Metal plates, and "plates" to the player (`DG-172`): a **count**, never HP. Each stops one whole blow and all that rides on it, then breaks. Mind and Ethereal blows go through (`abilities::goes_through_plates`), and one falls off every `[battle] plate_lasts_turns` of the holder's turns. |
| **Regen** | HP restored every `[battle] regen_every_ms` (2 s), whoever's turn it is: 1 HP a drip for a hero of the first floors. |
| **Evasion** | A temporary dodge bonus (added to a fighter's Dex dodge) that decays a fixed amount at the start of the holder's turn. Granted by the Shifter's Flicker. |
| **Adrenaline** | **Hunter** mechanic: a banked resource (0…`hunter_adrenaline_max`) that basic **attacks** build and **skills** spend. A Hunter skill is rejected unless its cost is banked. Rides the wire as `adrenaline:<cur>` + `adrenaline_max:<max>`. Every ability that spends it is a Hunter ability, so the class that earns it must be the class that owns them — see `a_class_that_pays_in_adrenaline_is_the_class_that_earns_it`. |
| **Focus / Manifestation** | Psyker mechanic: a Psyker has N Focus slots (grows with level); each holds a persistent Manifestation that fires every Psyker turn. Each turn it also casts / reinforces / revokes one. |

**Classes** (per-hero; stats in `[player.<key>]`, kit in `meld-battle`):

- **Explorer** — the **default** class: the Explorers map and anchor the unstable world
  ([`docs/lore/factions.md`](docs/lore/factions.md)). Its kit is **tempo and stability**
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

**A CLASS IS TEN PLACES, NOT ONE.** The kit is the visible half; the rest is what makes it
fieldable at all, and most of it fails loudly if you forget (which is the point). The enum
variant, `[player.<key>]` stats, weapon families + armour weights, the `class_key` mapping,
the kit in `meld-battle`, an `ability_effects` arm, an **unlock** (a class with no trigger
can never be played), **`meld_world::CLASS_KEYS` + authored gear nouns** (or the class can
never find loot), **exactly one keyword affix**, and an **overworld perk**. The battle menu
and targeting need nothing: both read `meld_proto::skills`, which is the
never-reintroduce-a-list-of-ability-keys rule paying for itself.

**Abilities are one registry.** [`meld_proto::skills`](shared/meld-proto/src/skills.rs)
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
ledge drop. [`meld_proto::perks`](shared/meld-proto/src/perks.rs) is the registry: every perk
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

A crafter reads only the half of the world its own trade is built on — the Foundry sees
`ore`, the Open Flower sees `reagent`, keyed off the material registry's class. Node-sense
is **force-included** in that player's snapshot the way the portal is, never by widening the
shared interest cull, which would show everyone everything. Both harvest perks roll off
`hash_str(node) ^ hash_str(player) ^ tick` so the outcome is reproducible rather than
wall-clock.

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

**AND IT IS A POP-UP, NOT A BUBBLE OVER SOMEBODY'S HEAD.** The first cut of the tell was a
head-height `Callout` on hero slot 0 — the same machinery a poison tick uses, in the corner
of the arena, at the one instant the eye is everywhere at once because the battle screen has
just arrived. That is the wrong LOUDNESS for the biggest swing a fight can hand you unasked:
`BattleOpening` draws a centred card instead (red ambush, green surprise). It is **one word
and nothing else**: a second line saying who moves first was read as clutter in play, and the
turn-order bar above it already shows it.
Deliberately not a `glass::scrim` and — measured by RENDERING it — deliberately **below the
pack**: at a third of the way down the card sat squarely over the creatures and their HP
bars, hiding the formation the grace beat exists for you to read. It lives exactly
`feel.opening_ttl` (2 s), which is that beat; `MELD_OPENING=ambush|surprise` is the fixture,
since the static mockup never receives a `battle.started` to raise it.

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

**A DEAD HERO LEAVES A HEADSTONE; ONLY A CREATURE DISSOLVES** (`DG-63`, `graves.rs`). Its soul,
its own art gone pale, goes up as the stone comes up where it stood. A hero can be raised, so
something has to hold its place, and raising it takes the stone away.

**A creature comes apart into its own pixels, and every boss does it in its own way**
([`deaths.rs`](client/crates/meld-client/src/deaths.rs)). A new kind needs a line in `KINDS`, which
gives it one of a few shared manners; a new boss needs a row in `BOSSES` that is like no other. Tests
fail until they have one. The results wait for the last of it. `MELD_BATTLE=1 MELD_DEATH=<kind or
boss>[@<seconds>]` shows one, and `!` after the name brings the results up behind it.

**A NIGHT AT THE INN AND THE WAY HOME ARE BOTH THE SERVER'S WORD** (`DG-161`, `DG-162`). `slept` on
`run.shop_stock` is what puts the party to bed ([`inn.rs`](client/crates/meld-client/src/inn.rs)), and a
delve's exit asks through the same `world.stair_ask` its stairs do (`home`), only to a client that asked
to be asked.

**BEATING OMETUS BEATS THE GAME** (`DG-84`, CANON D28). Under the Underfold's tenth floor the same
run can go on down The Still Point: Termina, Nestiph, Slake, Ometus, with a way home after each.
Above it, the only ways home are at the shops (`DG-138`): never put an exit on another floor.
`bosses::MAJOR` is the order, `Trigger::BossBeaten { boss }` is how anything asks who beat which,
and `ending.rs` is what the client shows. Tune those floors by playing them (`delve_sim`), since a
party gets there hurt and at whatever level ten floors left it.

**CONDITIONS MAKE THE UNDERFOLD HARDER, AND ONLY BEATING IT OPENS THEM** (`DC-1`, CANON D30,
`meld_proto::delve_conditions`). They stack in one order, so a run carries a number of them
(`WorldActor::conditions`) and the player sets it on a slider (`conditions.rs`). The next opens only
by beating floor 10 with exactly the ones before it on. One whose `built` is false changes nothing
yet and counts for nothing: set it when the condition does what it says. All of it is **off**
(`[worldgen] delve_conditions_on`), and off means no player can tell it is there.

**A BOSS'S FIGHT CAN HAVE STAGES** (`DG-197`, `trials::STAGES`, `meld_battle::stages`,
`changing.rs`). Each has its own moves, look, weaknesses and abilities, and the boss keeps attacking
and casting through all of them. Every boss with moves does (`DG-217`, owner's rule): its bar fills `[boss_trials]
acts_quicker` as fast and its own blows do `acts_softer`, and `a_boss_attacks_and_casts_around_its_moves`
holds how often. A power that asks whether a boss is striking asks `strikes`, since a wind-up lands with
nobody acting. The Briar Lord met again on the Underfold's floors 4 and 6 is
`briarlord_returned`, never `briarlord`: the Sunken Garden's fight must not change (owner's rule), and
`the_garden_fight_move_for_move` prints a number that moves if it did. His later looks are drawn by
`make_briarlord_looks.py`; `MELD_BATTLE=1 MELD_WORDS=briarlord_returned[2|3|4][+showing|+change]` shows them.
The Weeping Colossus (`DG-207`, `sorrow.rs`, `storm.rs`) is `weepingcolossus[2|3]`, and `+dry` stops the rain
that mends it (`downpour.rs`).
The Ashen Leviathan (`DG-198`) is drawn cold by `make_worm.py`, with a map of its rings under `maps/`, and
the client lights and breaks them as the fight goes (`worm.rs`), so a new picture of it needs its map too.

**THE ALL-FATHER IS A SECRET, AND NOTHING MAY GIVE HIM AWAY** (`DG-87`, CANON D29). The way down to
him is a crack one small slime opens if it is followed, on one of the Underfold's floors 7 to 9. The
server says nothing of the crack until then, and what he leaves is hidden from every list
(`Unlock::is_secret`). His shapes are a `Form` (`forms.rs`, `form:` on the wire), drawn from PixelLab
art that `client/scripts/pour_allfather.py` fits to the game and pours out of his heap.
`MELD_WORDS=allfather[2]+giant|beast|heads` shows them, and `MELD_DELVE_FLOOR=stray|aside` goes there
(with `MELD_FOLLOW=1` autoplay follows the slime down).

**THE RABBIT RUN IS ONE FLOOR THAT TURNS INTO ANOTHER** (`DG-200`, `meld_dungeon_run::rabbit`). A rabbit
gets away four times and the fifth catch is a boss (`hindmost`). The floor's look goes through
`looks::TURNS` and its tune through `music::RUNS` as it does, both on `DungeonSceneRes::turned`, so ask
`built_as()` what to draw and never `look`. `MELD_DELVE=rabbit_run MELD_DELVE_FLOOR=d1:lap<n>` starts
behind it after `n` escapes. The tune is ours, in the style of an old song that is still in copyright:
never put that song's own notes in.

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

**AND THE GRACE BEAT SAYS WHAT IT IS.** `open_grace_ms` holds the whole arena still for two
seconds, and the ordinary opening drew no card at all — the deliberate pause was
indistinguishable from a hang (*"the whole screen is frozen and then it suddenly flickers and
starts"*). A **FIGHT!** card now fills it. ⚠️ The test that used to assert the opposite
("a card on the rolled case is a card on every fight, which is a card nobody reads") is
recorded in its replacement: the wallpaper risk is answered by LOUDNESS rather than silence —
AMBUSHED! and SURPRISE! are alarm-coloured because they cost or bought you a round, and
FIGHT! wears the ordinary title gold.

**EVERYBODY CHARGES AT ONCE, AND NOW YOU CAN SEE IT** (`UX-13`,
[`turn_order.rs`](client/crates/meld-client/src/turn_order.rs)). A charging line across the
top of the arena: every combatant rides one shared track as its own south-facing sprite —
the SAME art the arena spawns, resolved the same way, since an icon that disagreed with the
body it stands for is worse than no icon — sliding left to right with its gauge, dragging a
sparkling charge line behind it. At the GO end an icon **bounces and glows** until the turn
is spent.

**FOUR RAILS AT MOST, EVER**: what you are fighting, your own party, everybody else's heroes
(a co-op merge fields sixteen across four parties — a rail each would be a stave, so every
ally shares one), and whoever is **charging faster than they should be** — braced, hastened,
or fresh off a catch-up. So "why is that one moving quicker" is answered by where it is
standing. The lane says SPEED, the colour says SIDE, and **a rail exists only when somebody is on it**
(`LaneSet`): the ally rail when somebody else's heroes are actually here, the FAST rail only
while somebody is actually braced, hastened or fresh off a catch-up. An ordinary solo fight
draws TWO.
⚠️ **The fast rail used to be permanent, and its own comment argued for that** — a rail that
appears when a fighter hops onto it resizes the panel at the moment the player is reading it.
That cost is real and is still paid; what it bought was worse. Most fights never have anybody
fast in them, so the permanent version was an empty line across the top of nearly every fight
— the same "no empty rail under a lane" rule below, applied to the one rail that was exempt
from it. ⚠️ Whether a fighter is fast is asked through `lane_of` and never by re-reading the
statuses, or the two copies drift into the worst shape available: a rail with nobody on it, or
a fighter sent to a rail that was never drawn.
⚠️ **The lane is written EVERY FRAME, never baked in at spawn**: a fighter hops rails
mid-fight the moment a guard goes up, and rebuilding the bar for that would tear the node
tree down on a state change the animator absorbs for free. The same goes for a PILE — every
fighter at a full gauge sits on the same pixel, so two heroes whose turns came up together
drew as one icon on the very bar whose point is that one turn arriving does not stop anybody
else's. `fan_pile` spreads them, which is a bounded lie (up to `PILE_GAP` per stacked body)
told only when the truth would be invisible.
⚠️ **NO EMPTY RAIL UNDER A LANE.** The first cut drew a faint full-width line per lane for
the charge lines to run along, which put four unfilled lines across the panel on top of the
filled ones and read from play as "the additional lines". A lane is legible from what is ON
it; the only full-height line left is the GO end, which is the finish rather than a lane.
⚠️ **And anything else that wants the top of the screen starts BELOW it**
(`turn_order::bar_bottom`), asked rather than hard-coded: the bar grows a rail when allies
join, so a constant would be right solo and wrong in every merge.
**There is no strip of ally health up there** (DG-58): every ally stands in the arena with a
health ring at its feet and an icon on this bar, and a second copy of both was clutter.

**A FAST FIGHTER BURNS**, and it is a SHADER — `turn_fire.wgsl`, a `UiMaterial`
(`turn_order::FireTrail`). A tongue of flame with a white-hot core on the sprite, licking
backwards down that fighter's own charge line in that line's own colour: an ally burns
blue-white, a creature red-white, so the colour still says whose it is.

⚠️ **FOUR CUTS OF THIS WERE BUILT OUT OF `Node`s FIRST AND ALL FOUR FAILED THE SAME WAY.** A
lightning bolt as one node per segment sized to bridge its neighbour (a jump became a wide
tall block — a torn paper ribbon); the same bolt as runs plus vertical joints (a clean
stepped arc that read as a square wave printed on the panel); a comet as stacked lozenges (a
smudge under the sprite); and forty ember particles per fighter (a row of dots). **A UI node
is an alpha-blended rounded rectangle**, and fire is made of two things a rectangle cannot
do: a colour that RAMPS through a gradient, and light that ADDS where it overlaps. A
`UiMaterial` does both — `specialize` sets the additive blend, so the icon underneath is
never occluded (`sprite_material`'s trap, recorded there three times). It also replaced ~47
CPU-moved nodes per fast fighter with ONE quad whose motion is a noise field scrolling inside
it.

⚠️ **Three things that shader got wrong first, all of them invisible to every test.** The
noise was sampled at four cells across a four-hundred-pixel quad, so the "fire" was an
airbrushed cone with no structure in it. The vertical falloff ran out to the quad's own edge,
so the flame was sliced off in straight lines — a searchlight in a box. And the nose and core
were sized in UV on a quad whose width IS the fighter's charge line (~30px at the start of
the track, ~600 at the GO end), so the head glow swelled twentyfold as a fighter charged;
both are in pixels now, off `UiVertexOutput::size`.

**AND THE BAR DRAWS ALL THREE.** A recoil is a **grey ball that arcs up from the bottom
right** — the direction the fighter was charging — peaks ON the body, which is where it
lands, and falls away to the bottom left until it is off the lane. It comes in almost
transparent, is nearly solid at the moment of impact, and fades out as it passes beyond. The
apex IS the hit: that is what makes it read as the top of a swing rather than as something
flying past at the body's height. ⚠️ **The beat is the whole effect**: a blow travelling at a
constant speed reads as something passing BY, and hitstop is what makes it read as something
landing. Its whole path lives in Rust — one parameter (`punch_u`) drives the
travel, the arc, the opacity and the icon's own jolt, so the ball cannot be somewhere its
fade or its impact disagree with — rather than in the shader,
so it can be tested and so the icon's own jolt runs off the same numbers — the body does not
move at all until the ball arrives, which the first cut got wrong by decaying the knock from
the moment the effect started, sending the icon flying before the thing that hit it got
there. The overshoot then decays to nothing so the icon settles exactly on the position its
real gauge says it has, and the punch starts on the wire status's RISING edge, so one knock
draws one hit however many ticks the status rides for. A held fighter is pressed up against a **little
wall** standing across its lane, and a staggered one has **purple neon raining down on it**,
shoving its icon into the lane's floor. Both come out of ONE `UiMaterial` with a `kind`
(`turn_state.wgsl`), the way `ability_fx` carries sixteen damage types — and **staggered
outranks held**, because being wide open is the news you act on.
⚠️ **A ring was the first cut and it looked like what it was**: the best a rounded rectangle
can do. A wall says *impeded* in a way a ring around a body cannot — the thing is trying to
go somewhere and cannot — and neon bearing down says *held open* rather than merely marked.
⚠️ **Two bugs that only a captured frame could show, both in the tail.** Its direction is
handed IN, because the ball follows an arc and a tail that assumed horizontal motion hangs
off the side of the curve — and `dir` arrives already in the shader's units, so scaling its x
by the aspect a second time skewed it back toward horizontal. Then the falloff used
`max(along, 0)`, which gives every pixel IN FRONT of the ball a distance of zero, i.e. full
tail brightness: the streak drew ahead of the ball on every frame, pointing the punch
backwards.
⚠️ **Everything in that shader is measured in QUAD HEIGHTS, not in uv** — except the ball,
which is sized against the ICON it is hitting. The quad's height changes with the arc's drop,
so a ball in quad-heights silently doubled the moment the arc was made taller. These quads
are several times wider than they are tall, so a radius in raw uv draws an ellipse the width
of the lane — the punch's first cut was a forty-pixel white blob with an eighty-pixel streak
that swallowed the icon and half the rail. `UiVertexOutput` carries the node's pixel `size`,
so the aspect never has to be passed in.
⚠️ **The state quads draw OVER the icons while the charge lines draw under them.** A line
through a sprite reads as a rendering fault; rain that only shows around a sprite's edges is
not pressing on anything. Additive, so it lights the body rather than covering it.
⚠️ **Every line is spawned before every icon**, in two passes — spawn order is draw order in
a UI hierarchy, so building each fighter's line and then its icon interleaved let a LATER
fighter's charge line draw over an EARLIER fighter's sprite.
⚠️ **And an effect drawn BEHIND a sprite has to be bigger than it.** The impact was first
drawn at exactly icon size, centred, behind 30px of opaque art: it fired on 198 frames and
was invisible in every capture. The fixture has the same trap one level up — seeding it on a
body that is also carrying a white-hot flame hides it just as completely.

⚠️ **The material is written every frame while a fighter is fast**, against
`UI REDRAWS ON CHANGE`: a flame that holds still is not a flame. It is one small uniform per
fast fighter, and the quad is `Display::None` for everybody else — most of the cast, most of
a fight. Before it, the only gauges on
screen were the four hero bars along the bottom edge and a 5px enemy bar gated behind the
TOP rung of the Hunter's Predator's Eye, so "who goes next, them or me" — the question a
player asks every second of a fight — had no answer for either side. ⚠️ **Getting to go does
not stop anybody else going, and this is where that becomes visible**: an icon sitting at the
GO end while five others keep sliding toward it IS the rule
(`one_hero_thinking_does_not_stop_the_fight`). ⚠️ It **rebuilds on the CAST and animates on
the clock** — folding the gauges into its redraw key would tear the node tree down ten times
a second, which is the exact cost `UI REDRAWS ON CHANGE` exists to avoid.

**THE COMMAND MENU IS AN EVENT, NOT A FRAME.** `pick_active` hands back a hero only when that
hero's gauge is FULL and it has no order locked in; `None` hides the panel. It used to fall
back to "any un-ordered live hero", so the window was up for the whole fight asking a hero
with a quarter-full gauge what it would like to do in six seconds — and the one thing the
panel has to say, *somebody is waiting on you*, was never news. One predicate (`commandable`)
answers for the panel, TAB, the number keys and a tap on a party cell, so none of them can
offer a hero the panel would then refuse to draw.
⚠️ **`BattleData::ready` therefore had to stop being a latch.** It was set by
`battle.turn_ready` and cleared only when this client fired something — but a turn ends by
paths that send this client nothing at all (the 15 s auto-defend, a paralysis, a frenzy), so
a hero stayed "ready" forever. Harmless while the panel was always up; with the panel gated
on that set it would leave an unusable menu on screen for the rest of the fight. It is
re-derived from every `gauge_update` now, and a hero mid-round-trip sits in `acting` so the
panel does not flicker back over one that is already swinging.

**AUTO-BATTLE IS EVERYONE'S, FROM THE FIRST FIGHT.** `[T]` (and its tile in the command
window) queues each un-ordered hero's class default — the same heuristics `MELD_AUTOPLAY`
drives. It used to be called TACTICS and was gated on an Phoenix Guard standing in the line,
which made the one convenience in the game that answers "I have fought this pack forty times"
a reward for fielding one particular class; worse, the toggle, its keyboard hint and its tile
were all simply ABSENT for every other party, so most players never learned it existed. A
comfort control is not a power: it queues exactly the orders a player could queue by hand, at
the speed the ATB already allows.

**What auto does is [`meld_proto::tactics`](shared/meld-proto/src/tactics.rs)** (`TX-2`): one rule
list per class, read top to bottom on that hero's own turn. It picks abilities by what they are for
(`SkillDef::does`), so a new ability needs that tag and no other change, and
`blows_are_what_they_say` holds each `Strike` number to the engine. It must never see a boss's
`trial` tokens: finding out what a boss wants is the player's job. Each hero has
their own **tactic** (`TX-4`, [`tactics_panel.rs`](client/crates/meld-client/src/tactics_panel.rs)), as
in Dragon Quest: Follow orders, or a stance (Steady, All out, Careful, Save strength). [G] opens the
table in a fight, it is a page of the menu too, and [T] switches everybody. Ask `BattleData::tactic`
who is on auto, never whether auto-battle is on. Auto gives one order every `BEAT_MS`, so it is no
quicker than a person.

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

**A FIGHT ALSO FINISHES ON ITS OWN SCREEN.** The tally drew over the arena and gated the walk
back out (`LootReport::gate_return`); the LEVEL-UP screens it earned did not — they were
registered on Overworld/City/Ended and *despawned on the way INTO* a fight, so a victory read
`tally → the world → LEVEL UP! over a world you are already walking around in`. The gate is
HANDED from one card to the other (`LevelUpQueue::gate_return`) rather than spent, so the
sequence is `tally → LEVEL UP! → the world` and all of it happens where the XP was earned.
The CL-1 **unlock banner deliberately does not come along**: a class unlock is ACCOUNT news
that merely landed during a fight, and a modal "you may now field a Resonant" over a
corpse-strewn arena is an interruption rather than a reward.
⚠️ **AND THE COMMAND MENU CAME BACK BETWEEN THE TWO CARDS.** It is hidden while the tally
is up, and the tally now goes DOWN before the stat screens play — so Attack/Flee reappeared
under them, clickable, in a fight that was over. Worse, the stat screen's own footer reads
`[Space] next hero` and Space is exactly what `menu_keyboard` takes as ATTACK, so mashing
through the scroll queued an order per hero. `battle::results_showing` is the one predicate
both the keyboard guard and `rebuild_command_menu`'s `show` ask; hiding the WINDOW is also
what stops the click path, since with no rows spawned there is no `Interaction` to press.
⚠️ **A ROOT WITH NO Z IS A ROOT THE BATTLE HUD DRAWS THROUGH.** Bevy orders separate UI roots
arbitrarily, and the battle HUD's nameplates are roots — moving the stat block into the arena
put the enemy names and their HP bars straight through the middle of "HP 52 → 62". Both cards
carry an explicit `GlobalZIndex` (opening 90, level-up 95, tally 100); on the overworld the
stat block had nothing to collide with, which is why it had never needed one.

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

**A fight-long attack buff is a share of `base_atk`** (snapshot at battle start), so five
stacks is a linear 5x the single bonus. Computed off the CURRENT attack and added it would
compound instead — five Anvil Chorus casts to 1.76x and ten to 3.1x.

**Two hand-written lists used to shadow this registry, and both had gone stale.** The
engine dispatched `resolve_skill` by a per-class list of keys, where an unlisted ability
fell past every arm and returned "unknown skill" — a row that is in the menu, costs a turn
and does nothing. The client picked targeting from another list that still named the Iron
Hull's `root` / `toll_of_the_deep`, so the Phoenix Guard's self-cast Rite of Rest and its
all-enemy Purging Light both asked the player to aim at a single creature. Both now ask the
registry (`skill_owner`, `target_of`). **Never reintroduce a list of ability keys** — a
list is a list a new ability gets left off, silently.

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
[`meld_run::ability_effects`](server/crates/meld-run/src/ability_effects.rs) formats the
magnitudes from balance and they ride the roster (`run.party` → `abilities`), so the
battle tooltip and the Abilities panel both show prose then numbers, and a retuned
`[TUNABLE]` retunes the tooltip. A new ability with no arm there **fails a test** rather
than shipping a blank line. The two halves also have to agree: the registry had shipped
Sanctuary promising Barrier while granting Regen, and Revitalize advertising "no HP cost
to you" while charging 30% of the heal — `the_prose_and_the_numbers_agree` is what
catches that now.

New classes: add the enum variant (`meld-proto` `CharacterClass`), `[player.<key>]` stats +
any `[battle]` tunables, the `class_key` mapping (`meld-run`), the kit in `meld-battle`, and the
client menu branch (`menu_entries` keyed off the active hero's `class:` status).

## Leveling & attributes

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
  Paired with `encounter_party_scale`'s retirement (below), that makes the rate honest:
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

## Overworld: exploration, extraction & harvesting

The overworld is not a single-file corridor: it's a tall (±`lateral_half_extent`),
scroll-in-every-direction map. Creatures **scatter across ±y** (area 0 stays on the
centre line for the deterministic tutorial), so you explore in 2D to find fights and
nodes. Placement + roaming live in `meld-world::Arena::generate` / `step_creatures`;
the snapshot tags entities on `avatar_state` — `mob:<kind>:<faction>`, `portal`,
`resource:<kind>`, `obstacle:<kind>:<radius>`.

- **Biome terrain.** Each area (≥1) is scattered with impassable `Obstacle`s —
  biome-specific trees/cliffs/water/lava (`obstacles_for_biome`, `[worldgen]` radius
  tunables). Movement collides with them and **slides** (`Arena::apply_move`); roaming
  creatures avoid them too. A **guaranteed clear path** (`Arena::path`, a meandering
  polyline hub→portal) is carved first and obstacles are rejection-sampled to never
  enter its `path_clear_radius` tube — so a route to the exit is *always* feasible by
  construction (unit-tested across seeds). The client draws the path as a faint trail
  (sent on `run.started`, field `path`).

**A CLEAR PATH IS A WORLD DISTANCE, AND IT WAS ASKED IN THE CORRIDOR FRAME.**
`path_clear_radius` is authored at 1.9 — deliberately narrow, "was a 4.0 highway that read as
a corridor" — but "is this on the trail" was measured where corridor `y` is an ANGLE, so the
cleared tube fanned out with depth: **22 world units wide at d60 and 438 at d1200**, swept
along the one line every player walks. That, not density, is why *"every biome just kinda
looks like a big open field"*: the deep ring kept its designed terrain and **not one prop of
it was within sight of the trail** (measured, forest-pinned: 0.0 props per 1000 u² within 50
units of the trail at d200, d550 AND d1200, against ring densities of 13.1 / 5.2 / 2.5).
Raising `maze_radial_scale_cap` could never have fixed it — more props, all still excluded
from the player's own neighbourhood — which is exactly why the earlier arithmetic fixes
changed nothing past ~d550 and the cap got blamed. `clear_of_routes` measures it in WORLD
units now and is the ONE place the rule is asked; it had **four** copies (sparse scatter, maze
fill, the Shift's re-scatter, the build refusal), all four wrong the same way. Fourth instance
of the bent-frame trap, after the tree spacing that asked for 392 and placed 90, the creature
grouping, and the divider walls. ⚠️ **A RING MEASUREMENT CANNOT SEE THIS** — the ring-density
guard passed for the whole life of the bug, because it was true. Density is held as a **band
along the trail against that ring's own density** (`the_trail_holds_its_terrain_at_every
_depth`), which is the quantity a player meets.

⚠️ **AND A TEST WAS WRITTEN IN THE SAME WRONG FRAME, WHICH IS WHY NOTHING CAUGHT IT.**
`the_way_out_survives_every_shift` corridorized each prop and measured against
`corridor_path` — checking the fanned swath rather than the tube a player walks — so it
agreed with the broken placement and went green for as long as both were wrong. Its
generation-time twin (`no_obstacle_intrudes_the_clear_path_and_the_ends_stay_grounded`) had
always measured world-against-world and stayed green throughout, which is what proves
feasibility was never actually broken. **When a guard and the code it guards share a frame
convention, the guard is not evidence** — find the assertion that measures the same property
a different way and see whether IT agrees. Feasibility cannot regress from this fix by
construction: the tube's MINIMUM half-width is unchanged at 1.9, which is what it always was
along the radial axis; only the sideways excess is gone.

⚠️ **AND A COVERAGE MEASUREMENT NEARLY RETIRED THE REAL FIX, BY MEASURING A DIFFERENT BUG.**
`WG-6`'s other half is to concentrate the fill in a band along the route. A naive measurement
said that was already pointless — a 55-unit band around the route network appeared to cover
100% of a ring out to d550 and 62-90% deep, so the band *is* the ring. It is an artifact of
the WEB: its trail nodes are offset by `wrng.range(6.0, lat)` in **corridor** units, and
corridor y is an ANGLE, so at depth one fork sweeps thousands of world units across the fan.
Summed per ring, the web runs **18,000-24,000 units against the backbone's 222-2,430**.
Backbone alone, coverage at 55 units is **26% / 15% / 2% / 11%** at d200 / d550 / d900 /
d1200 — so the ring's interior really is unreachable and the band is still the fix. **Convert
the web offsets through the arc stretch before trusting any coverage number**, or you are
measuring the fan rather than the trails. Third instrument in one sitting to hand back a
confident number about something it was not looking at. **The offsets are world units now**
(`web_offset_min`/`max`/`web_spur_offset`, converted through `tangential_scale`): median web
edge 43-81 world units at every depth, ~600-1,024 of web per ring against 18,000-24,000
before. ⚠️ **Density at depth is `WG-11`'s question now, not `WG-6`'s** — under a cell graph
the answer is per-cell fill rather than a band, and the taper shrinks the deep rings that
made the problem.

- **AND `monster_spacing` IS NOT THE DENSITY KNOB WHERE IT MATTERS.** `lanes` is purely
geometric — arc width over corridor width, capped by `creature_radial_lane_cap` — and never
reads `monster_spacing`, so past the cap your nearest creature is in an ADJACENT LANE rather
than up the corridor. Swept at depth: raising spacing 6.5 -> 8.5 (+31%) moved the median gap
between encounters 20.4 -> 21.9 (+7%), while dropping the lane cap 24 -> 12 moved it to 26.9
and halved the population. So the knob whose NAME promises "how far apart is everything" is
close to inert deep, and the one that delivers it is the compensation cap. Tune the cap for
the deep world and `monster_spacing` for the shallow bands, where `arc_stretch` is under the
cap and the corridor gap really is the spacing. The sweep table lives in `balance.toml` so
the next person does not turn the wrong dial.

⚠️ **RETUNING CREATURE DENSITY MOVES EVERY SEEDED WORLD.** Lane 0 draws from the section's
MAIN rng stream, so changing how many creatures are placed shifts everything drawn after it
— the clear path included. A per-seed assertion about world geometry will therefore break on
some seed eventually, and that is the assertion being wrong rather than the world:
`a_distance_is_a_ring_so_the_naive_landing_misses_the_route` asserted every seed lands
>100u off `(reach, 0)` and broke when seed 99's path came to cross the centre line at
exactly that ring (corridor `y = 0` maps to angle 0, so the gap is EXACTLY zero). A path
that never crossed its own centre line would be the real bug. It asserts the DISTRIBUTION
now — 14 of 15 seeds land 178-1892u off — which is what actually proves the fan bends.

**THE WORLD HAS CONTINENTS, A SHAPED COAST, AND INLAND WATER — all one signed field.**
[`meld_proto::coast`](shared/meld-proto/src/coast.rs) owns every shoreline the game has, and
each kind is a TERM in the same function rather than a system beside it, which is why each
one cost almost nothing: `astar_route` land-checks every bent edge, `apply_move` collides
against the same predicate, and both ground shaders already ramp a beach over the magnitude.
Ask `Shore::is_land(x, z)` — a bundle, because the argument list went `(x, z, arc_half)` →
`+ straits` → `+ lobes` → `+ basins, rivers` and every addition meant revisiting ~15 call
sites.

- A **`Strait`** is an inland sea filling an annular sector, pierced by **isthmuses**; the
  CONTINENT is the land between two. Its span always stops inside the fan and it always
  carries isthmuses, so there are FOUR ways past every one — which is what keeps it from
  being the retired `Seam`, a full-width wall with one door that made the world read as a
  corridor.
- A **`Lobe`** is a disc that edits the coast: `LOBE_BAY` adds water (a bay bitten into the
  rim, bounded to `BAY_LAND_SHARE` of the local half-arc so it can never pinch the fan in
  two — it carries no isthmus), `LOBE_ISLE` adds land (an isle offshore, honestly scenery).
- A **`Basin`** is standing water filling a hollow to a **LEVEL**, and a **`RiverNode`**
  chain is flowing water. **Nine names, two mechanisms**: pond/lake/bog/marsh/lagoon/oasis
  are all the first and spring/creek/river all the second, so neither primitive has a `kind`.
  Size separates a pond from a lake; **SLOPE separates a bog from a lake for free**, because
  a basin fills to the terrain's own CONTOUR rather than being drawn as a circle (the same
  level over flat ground floods a wide ragged sheet); biome names it, since the client
  already picks its water tile per section; and a lagoon is a basin whose contour reaches the
  sea.

⚠️ **`Shore::sea` and `Shore::water` are NOT interchangeable.** `sea` is the ocean, straits
and lobes, and it is what the vertex stage dips the ground toward the sea floor over — sea
level is globally zero. `water` adds the inland bodies and is what collision and tinting ask.
A basin sits at its OWN elevation and its hollow is already in the heightmap, which is what
makes it a basin: fold it into `sea` and every lake is excavated a second time below its own
bed. The client's `terrain_height` must use `sea`; everything asking "can I stand here" must
use `water`.

**Water flows downhill BY CONSTRUCTION, not by validation.** A river is gradient descent on
`terrain::height`, so it runs downhill because downhill is the only direction the generator
can step. It ends at the sea, or in a hollow it cannot climb out of — and a hollow a river
cannot leave IS a lake, so the endorheic case builds its own terminus. "A river reaches the
ocean" is not a check that can fail. **Fords are a cadence, never a roll**
(`river_ford_every`): connectedness is what a river is, and a connected impassable line is
exactly what disconnects a world — the same contract as a strait's isthmus.

**A BRIDGE IS FORCED LAND, WHICH IS WHY NOTHING HAD TO LEARN ABOUT IT.** Where the drawn
trail would cross a strait, the crossing is SPANNED rather than the strait being refused
(`coast::Bridge`, subtracted last in `Shore::sea`) — so `is_land` stays a pure function of
position and `astar_route`, `apply_move`, `backbone_feasible` and the ground shader all
understand a bridge with no code of their own. A "walkable over water" special case would be
the first crack in a rule four systems depend on, and there isn't one. What separates it from
an ISTHMUS — which is just the sea not being there — is that the deck stands ABOVE the
waterline with water still drawn under its parapets (`terrain::bridge_surface`, mirrored into
`ground_biome.wgsl` **and** `ground_prepass.wgsl`, because a deck displaces geometry and has
to cast its own shadow). A crossing longer than `bridge_max_span` is a causeway rather than a
bridge, and there the strait yields instead.

⚠️ **AND THE FIRST CUT OF IT WAS INERT WHILE EVERY TEST PASSED.** Straits are laid BEFORE the
route, so A* simply walks around one: every world had a strait, none had the trail inside one,
**zero** bridges were built, and all four invariants went green over an empty set. A crossing
has to be CHOSEN — the direct line from a section's entry to its exit is spanned first, and A*
then takes the bridge because a bridge is land. `bridges_actually_get_built` holds the
population for exactly this reason: **a feature with no instances passes every test it has.**

⚠️ **AND A LANDFORM THE CLIENT NEVER CONSUMES DOES NOT EXIST TO THE PLAYER.** `run.started`
carries only the INITIAL CHAIN (`area_count` 8); everything past it arrives on
`world.terrain_section`, and each landform needs its own `set_section_*` on the client or it
reaches `TerrainSectionView` and stops there. `bridges` was plumbed the entire way — proto,
wire, view struct, stored into `terrain.sections` — with no consumer, and since
`strait_min_section` is 6, **every bridge past section 7 was invisible**: the shader drew open
water, `terrain_height` stood nobody on the deck, and the server's `is_land` walked the party
across it regardless. The whole server-side suite was green, because a bridge is *generated*
correctly and the client half was never asserted.
`every_streamed_landform_is_consumed` reads the handler and holds the list.

⚠️ **LAST CITY'S COAST IS A THIRD COPY OF THE SHORELINE, AND IT DRIFTED ON ONE TERM.**
The city is the one scene `is_ocean` cannot answer for — the world's shoreline, expressed in
city coordinates, runs through the plaza — so it has its own field, `coast::city_sea_depth`,
handed down `sea_anim.yzw` and re-derived in both ground shaders. The Rust field is three
terms (`min(max(flank, tip), mainland)`); the shaders carried **two**, dropping the MAINLAND
back that makes a spit join a coast somewhere. That term was added to the Rust to answer *"a
weird stretch of land behind it… it goes off forever as a small straight grass line"* and the
drawing side never got it — so for **31 merges** the placement half said "mainland" behind the
city while the shader painted open sea `SEA_DEPTH` below it, and the town rendered as a
straight-edged tongue of grass afloat with no coast at either end. Reported as **the city
floating**, and as *"the water always looks like a tiny shore in front of it"*: flanking a
ribbon, the sea can only ever be two slivers converging at the horizon.
`the_two_ground_shaders_share_one_height_field` could not catch it — it compares the two
shaders to EACH OTHER and both were equally wrong, the same blind spot that let the whole
inland-water feature ship invisible. `the_shaders_city_spit_is_the_coasts_city_spit`
reconstructs the shader's own arithmetic from the uniform and holds it against the field, and
`world_render::city_sea_uniform` is the one place the constants are packed, so a term added to
`city_sea_depth` cannot reach placement and miss drawing again. **A shoreline mirrored into
WGSL needs a test against the FIELD, not against the other copy of itself.**

**AND LEAVING TOWN IS CROSSING A BRIDGE, WHICH IS WHAT THE SHORELINE ALWAYS SAID IT WAS.**
`coast`'s own header has claimed for a long time that *"the neck is the only way in or out of
the city on foot: the Threshold stops being a UI affordance and becomes a geographic fact"* —
true of the world's spit, and invisible in the city, whose field ran a full-width mainland
straight up to the plaza. It is three shapes now: the **shelf** the town stands on, the
**causeway** that leaves it at `CAUSEWAY_HALF_WIDTH` (= `NECK_HALF_WIDTH`, because it IS that
neck), and the **mainland** on the far side of the bay. The causeway is the ribbon this
function's first draft shipped by accident, at the neck's width instead of the shore's: a
narrow strip running back for every z is a bug at 104 units wide and a bridge at 24. Both its
ends are deliberately UNBOUNDED past their seams — bounding them there put a knife-edge of
shoreline across the one place a crossing has to JOIN, and a bridge you cannot walk is a wall.
And the shore came in from 52 to **30**: the town's whole authored footprint fits inside
`|x| <= 21` while the default camera sees `|x| <= 21` at the plaza, so the ocean the city is
famous for standing in was thirty units past the edge of the picture and only a survey camera
could find it. *"Why does the water always look like a tiny shore in front of it."*

⚠️ **SO THE CITY IS ON A HEIGHT FIELD NOW, AND EVERY PLACEMENT IN IT MUST ASK.** A constant
`y` was survivable only while nothing authored came within a `BEACH_BLEND` of the water.
`city.rs::ground_at` → `world_render::city_ground_height` is the one answer, and
`terrain_height` delegates to it so the ground the shader draws, the ground the scene stands
on and the ground the avatar walks cannot be three answers. **The walk bound is the LAND**,
not a circle: walkable ground is a broad disc with a long narrow arm, and a circle either pens
you onto the shelf (the crossing becomes a backdrop) or reaches the arm and also lets you walk
out over open water beside it. `every_district_prop_and_townsperson_is_on_dry_land` is what
makes moving the shore safe — a district's whole radius and a stroller's whole range, because
the shore is a `coast` constant and the town's contents are three tables with no build-time
relationship to it.

⚠️ **THE WESTERN GAP IS OCEAN AND ONE BRIDGE, BECAUSE THE PENINSULA NEVER READ AS ONE.**
Last City stood on a spit running 260 units west of the hub, and the whole apparatus —
`NECK_HALF_WIDTH`, `CITY_HALF_WIDTH`, `PENINSULA_LENGTH`, `TIP_TAPER`, `CHANNEL_LAND_SHARE`,
`peninsula_half_width` — existed to make that shape. Its binding term was
`d · tan(gap_half) · share`, **linear in radius, which in polar coordinates draws two
perfectly STRAIGHT rays**: *"the castle is on a triangle… no peninsula looks like that… if
it's going to look that pointed it might as well just be a bridge."* And past the gate it
carried on regardless as *"a small stretch of land that moves off into the ocean endlessly"*,
because the spit outlived the only thing standing on it. It is `coast::APPROACH_HALF_WIDTH`
now: ocean west of the fan, isles from the existing `isle_chance`, and ONE span from the
hub's own shore to the city's gate. **A capsule's edges are parallel and its ends are round
by construction** — the shape a width-linear-in-radius field could not draw however much
wobble you bolt on (I tried; it is deleted). CANON survives intact and reads better: the
crossing is still the only way in or out on foot, so the Threshold is still a geographic fact
and a siege still has exactly one axis of approach.

It cost almost nothing because a **`Bridge` was already the right primitive**: forced land in
`Shore::sea`, a raised deck with parapets in `terrain::bridge_surface`, painted by both ground
shaders, collided against by `apply_move`, land-checked by `astar_route`. One function
(`coast::approach_bridge`) feeds all four consumers that must not disagree — the depth field
(so the deck is LAND), the client's bridge table (so it RISES and things stand on it), the
shaders' `coast_w.xy` endpoints (so it is DRAWN), and the overworld gatehouse (so the
stonework is on the deck and not in the surf, which it was: the rampart ran a flat ±14 across
ground 13.5 half-wide). **Both ends of the span deliberately OVERLAP** what they join —
bounding a crossing at its own seam puts a knife-edge of shoreline across the one place it
has to join, and a bridge you cannot walk onto is a wall. Same lesson the city's causeway
learned, one scene over.

⚠️ **AND THE SEA IN REACH WAS ENTIRELY BEACH — A CHANNEL GUARANTEE IS NOT A SEA GUARANTEE.**
Every shoreline spends `terrain::BEACH_BLEND` of its land side as strand and the shader only
opens water's colour over `smoothstep(0, 14, depth)`, so the strand in the western gap is a
FIXED cost at every radius while the wet band grows with `r`. Measured at the return border —
the furthest west a player can stand — **19.5 units of water against 48.3 of sand, deepest
point 5.1**, i.e. `openness` 0.30, which paints as the pale bed tile showing through. *"Why
does the water always look like a tiny shore in front of it."* The cause was the PENINSULA
eating the gap: with it retired for a bridge the same spot reads 28.0 wet against 39.8 of sand
at depth 7.4 (openness **0.54**), and **0.90 by d=60**.
`the_sea_is_wide_enough_to_see` measured `channel > 8.0` and passed for the whole life of the
bug: **a width test is not a wetness test**, the same way `NECK_REACH`'s note says a geometry
test is not a reachability test. It walks the cross-section and counts WET units and DEPTH
now, at radii inside the border. ⚠️ Its depth bound has only ~6% margin at the border (7.4
against a required 7.0) — that is the tightest number in the western gap, so read it as the
budget any future shoreline change has to fit inside.

⚠️ **AND `radial_arc_degrees` IS NOT THE KNOB FOR THIS — I TRIED 300° → 280° AND BACKED IT
OUT.** It does buy the last increment of openness at the border (0.54 → 0.90), and it broke
**three** tests to do it: `a_wandering_creature_actually_goes_somewhere` (creature excursion
tracks obstacle count inversely and the count moved **+20%** on seed 424242, in a world 6.7%
smaller — so ~28% denser terrain, and the wander mean fell 3.29 → 3.08),
`the_trail_holds_its_terrain_at_every_depth`, and
`the_route_point_at_a_depth_is_on_the_route_and_at_that_depth` — where seed 1's streamed route
lost its outer segments to ranges and `route_point_at(1269)` silently answered **d945**, 324
units off the ring it was asked for. The arc feeds `arc_stretch` feeds prop counts feeds the
RNG stream, so **it re-rolls every seeded world**; that is the real price, and the last
increment of openness is not worth it. ⚠️ The `route_point_at` gap is a live fragility even at
300° — seed 424242 answers d1252 for a requested d1269, inside a 60-unit tolerance — so
anything that moves where RANGES land can put a deep start off its own route again.

⚠️ **AND A SECOND SINGLE-SEED GUARD WAS PASSING BY LUCK.**
`a_wandering_creature_actually_goes_somewhere` measured seed 424242 alone against
`leash/3` = 3.0. Over eight seeds at the arc it was written under (300°) the means are 3.20,
2.75, 4.55, 2.66, 2.67, 4.01, 3.03, 3.45 — **three of the eight were already under the
threshold on main**, and the "4.20 with ranges" baseline in its own comment is stale. The
driver is OBSTACLE DENSITY and the excursion tracks prop count inversely (seed 7 carries
5,723 obstacles and the best wander in the sample; seed 99 carries 11,600 and one of the
worst), so prop count swings hugely by seed and any change that moves where props land walks
a single-seed bound straight through. Narrowing the fan costs ~6% of the mean (3.29 → 3.08)
and that is a **real, measured cost of buying the western ocean**. It asserts the mean over
eight seeds now: under per-tick churn EVERY seed reads ~1.9, so the mean discriminates at a
62% margin where the single-seed bound had 35% on a good seed and was negative on a bad one.

**Two guards in one change, both stochastic single-seed bounds sitting on their own edge.**
That is a pattern, not a coincidence: this world re-rolls entirely when anything upstream of
placement moves, so ANY per-seed assertion about counts, densities or distances is a coin
toss waiting to be flipped by an unrelated retune. Prefer a distribution.

⚠️ **AND THE HAZE STARTS BEYOND THE FURNISHED WORLD.** Obstacles and creatures arrive through
the snapshot interest cull at `interest_radius_chunks × chunk_size` = **128 units**, ground
detail reaches **32** (`DETAIL_K × DETAIL_CELL`), and `Look::fog_start` is **200** — so a
72-unit band of bare, fully-lit ground sits between the last tree and the first wisp of haze,
and pulling the camera back walks straight into it. Closing it properly wants a client-side
**far-field scatter** (the hashed, recycled trick `tile_ground_detail` already uses, at a
coarser cell and a bigger ring) rather than a bigger interest radius, which buys the same
pixels with bandwidth on every tick. `the_fog_starts_inside_the_populated_world` is `#[ignore]`d
against that work and holds the relationship so the two numbers cannot drift apart again.

⚠️ **AND TRUNCATION IS NOT A WINDOW.** The shader arrays are fixed while the world streams
outward without bound, so the ranges and bridges uploaded each frame must be the ones NEAREST
THE PLAYER. Both took the first N of a `BTreeMap` flattened in SECTION order — the shallowest
in the world, kept forever — while the comment above them said "windowed". Past sixteen ranges
you walk into a wall the ground renders as flat and `landform_slope` still refuses. The straits
twenty lines below had it right the whole time.

⚠️ **A BARRIER IS PLACED BEFORE THE ROUTE, BUT THE ROUTE ALREADY DRAWN ALWAYS WINS.** Straits
and bays are placed where they are drawn, so cutting them before `astar_route` is enough.
Rivers and lakes are *found* by walking downhill, up to ~364 and ~800 units, and that walk
does not respect section boundaries — so water generated for section 20 lands in section 19,
whose path is routed and whose creatures are standing. Water yields to a drawn path (a river
node on the trail becomes a **ford**); everything that can move is moved instead
(`drown_proof`, scoped to the water just added, because water accumulates and a full
re-sweep would be quadratic in the section count).

⚠️ **AND THE PATH IS IN CORRIDOR SPACE WHILE THE WATER IS IN WORLD SPACE.** Section
generation runs in the corridor frame and the bend happens afterwards, so `self.path` is
corridor coordinates while a basin is already world. The first version of that check compared
the two directly, silently always passed, and put the clear path in a lake at the same
waypoint three runs in a row. This is the same corridor-is-an-ANGLE trap as the creature
spacing below: **any distance asked between a generated entity and the path must be asked in
ONE frame.**

⚠️ **AND A GREEN SUITE IS NOT EVIDENCE THAT A GENERATOR GENERATES ANYTHING.** The first fix
for the above bounded every body to its own section's band. Every test passed. Measured, it
had cut a world out to d2400 from 13-15 lakes of mean radius ~115 to **3-5 of mean radius
44**, and river chains from full length to 2-3 nodes — a 26-unit "river" — because every
assertion only asked whether water *existed*. `a_world_holds_lakes_and_rivers_worth_the_name`
holds measured FLOORS for exactly that reason. Census before you believe a generator.

**Density is a per-AREA question, and the fan distorts it.** WG-4 bends a fixed-width
  corridor into an arc that grows with radius, so anything placed *per unit of corridor* is
  smeared ever thinner outward: at r=230 the arc is ~1400 units across. Both creatures and
  maze fill compensate (`creature_radial_lane_cap`, `maze_radial_scale_cap`) — creatures by
  walking the corridor once per corridor-width of arc, obstacles by scaling their count. The
  trap is the other half: **any spacing/adjacency check must be asked in the BENT frame**,
  because corridor y is an *angle*. Comparing raw corridor distance is what made the forest
  ask for 392 trees and place 90 (a wood that read as a field), and it is why creature
  placement measures separation in world space. Both use a grid rather than a scan, since the
  world streams outward without bound. Two invariants are held by test: density-per-unit-area
  must not collapse with depth, and no two standard spawns sit inside `[ai] group_radius` of
  each other — a PACK is the only thing that may make a group, or the encounter ramp promises
  duels and quietly hands out fives.

- **Field and Forest are the same ground, different tree counts.** They share fauna, flora,
  ground texture and dungeon pool; only `field_obstacle_mult` vs `forest_obstacle_mult` (1.3
  vs 7.0) separates grassland you can see across from a wood you cannot. That contrast IS the
  content, and a test holds the ratio.

- **EACH BIOME MAZES WITH A DIFFERENT PRIMITIVE, and that is the design rather than a set of
  densities.** Three mechanisms can wall a player in — scattered fill
  (`biome_obstacle_mult`), impassable **RANGES** (`TERRACE_MULT`, which gates the range roll)
  and standing **WATER** (`biome_water_mult`) — and which one a biome uses is what makes it
  feel like a place: **field and desert wide open; forest its trees; ashfall ranges of
  mountains; the mire water and trees; the tundra trees AND mountains**, the one biome that
  uses two. Two biomes with the same obstacle count read nothing alike if one of them got
  mountains instead, so the character is asserted as ORDERINGS across the three levers
  (`each_biome_mazes_with_its_own_primitive`) and never as values — every number involved is
  a `[TUNABLE]`.
  ⚠️ **Raising a biome's mountains means THINNING its scatter, not stacking both.** Ashfall
  shipped at `ashfall_obstacle_mult` 6.0 *and* the highest terrace weight, which is a choked
  rock field that happens to be steep — the opposite of a mountain pass you route around.
  ⚠️ And `TERRACE_MULT` buys RANGES today, not terraces: `[worldgen] terraces_per_area` is
  **0**, so the weight's only live effects are the range roll and the Shift's `reroll_peaks`.
  Reading it as "how many terraces" is reading a retired mechanic.

- **A WORLD OUTLIVES ITS DIVERS, AND THE SHIFT IS WHY IT CAN.** The `WorldActor` is no
  longer torn down when the last run ends (CANON §W1): it keeps its seed, its streamed
  sections, its cleared ground and its Shift schedule, and it keeps ticking with nobody
  in it. It outlives the **process** too — `worlds` in Postgres stores four integers and a
  small JSON delta, never the map, because §W5's whole claim is that the baseline is a
  pure function of the seed. Restoring is the *normal* build reading its seed off disk:
  regenerate, stream the frontier back out, **replay the Shift log**, then re-apply what
  players changed. The log stores each Shift's *span* and not just its generation because
  `shift_region` picks the least-recently-disturbed section half the time — at restore
  every section exists at once, so re-deriving the span would pick differently than a
  world that grew into it did. That is history, and history has to be written down. What used to justify the teardown was that a felled creature never came back, so
  the second dive found an empty map — that is answered by content now, not by amnesia.
  **A tutorial world is the one exception** and still dies with its diver, because
  persisting the guided first dive hands the next player a corridor someone already walked.
  Two things ship with persistence rather than after it, because a world nobody refreshes
  is strictly *worse* than an ephemeral one: **regrowth** (`Arena::regrow` — a slain
  creature's ground is banked by `prune_defeated` into `Arena::fallen`, a few fields
  rather than a corpse the AI and the snapshot walk every tick, and a fresh one of the
  species stands back up there; nodes re-stock, chests re-seal far more slowly because
  treasure is the one thing farming must not print), and **the Shift**.

- **The Shift is scheduled from `(seed, generation)` and driven by the TICK COUNTER,
  never wall-clock** (CANON §W2, structural — [`meld_world::shift`]). That is not a style
  point: it is what lets two integers replay a world's entire history, which is what makes
  §W5 persistence cheap. `WorldActor::tick_count` is the world clock; `meld-world` stays
  pure and is *handed* the tick rather than reading one.

  ⚠️ **A REGION IS A PATCH OF CELLS, AND THIS PARAGRAPH USED TO SAY OTHERWISE.** It read "a
  region is a whole SECTION span … it is section-granular for a concrete reason: the client
  already keys its ground shader and biome label off per-section radius rings, so re-sending
  `world.terrain_section` **is** the retile and the Shift needed no new rendering path at
  all." True when written; **false from `WG-7` on**, which made a cell's biome ANALYTIC —
  derived from the grid, the seed and the `[biome_gate]`, so a streaming world needs no
  lookup table. From then until `WG-11` a Shift swapped `Area.biome`, re-scattered the props,
  dealt Force damage and announced *"Mire became Desert"* — and **the ground stayed mire for
  the life of the world**, because nothing on the wire could move a derivation that only
  reads the seed. Desert scrub standing on mire, the label agreeing with the scrub, and the
  whole server-side suite green because the Shift is *applied* correctly. **The comment was
  the reason nobody looked.**

  `meld_proto::regions::Repaints` is the delta that moves it — a sorted cell→biome map
  consulted INSIDE the one resolver (`Grid::biome_of`), so forgetting it is a compile error
  rather than a stale answer, and mirrored line-for-line into `rg_biome_of` in both ground
  shaders. **The order is the rule**, held by test on both sides: the **capstone outranks a
  repaint** (the end of the world stays one place whatever the weather does) and a **repaint
  outranks the seed**. It rides `run.started` (the accumulated delta, so a joiner agrees with
  everyone standing there) and `world.shift` (what just changed), windowed NEAREST-FIRST into
  the shader because a world accumulates repaints without bound while only nearby cells can
  be on screen.

  The region's **depth** is still a section span (1-3 contiguous, CANON's 1d6
  Tiny…Cataclysmic table); what is new is that it also has a **bearing wedge**
  (`Arena::shift_patch`), sized off the same `roll.sections` — about one cell on a side for a
  Tiny Shift, three for a Cataclysmic — so the size table means the same thing in both axes.
  Repainting cells on a full annulus would have fixed "the ground never changes" and handed
  back the concentric rings `WG-7` and `WG-11` exist to retire, in the one moment the player
  is watching the land change. **The cell set is the region's definition and everything asks
  it** — the Force blast, the wipe, the re-scatter, the repaint — because a radius test
  beside a cell test is two answers to "is this inside", and the difference is a creature
  that died to a Shift that never reached it.
  ⚠️ Two consequences worth knowing: `reroll_props` takes the region's share of the
  section's own **tapered** arc (a ring's worth of props strewn into a wedge is that wedge
  over-filled), and `reroll_peaks` was pushing a **CORRIDOR** point into the world-space
  `peaks` list, so a Shift's mountain rose most of the way around the fan at depth — the
  bent-frame trap again.
  **The props are RE-SCATTERED and the mountains RE-CUT, not reskinned** (`reroll_props`
  / `reroll_peaks`): the incoming biome strews its own count at its own density in its own
  places, so a wood becoming desert genuinely thins instead of turning into
  differently-coloured trees in the same spots. **Elevation is the heightmap plus PEAKS**
  — discrete terraces are retired (`[worldgen] terraces_per_area = 0`), so a peak is what
  "the land changed shape" has to mean, and it is biome-weighted through the same
  `biome_terrace_mult` generation uses: Ashfall raises ranges where Desert flattens them.
  A peak is a **smooth walkable dome** (`height <= radius * PEAK_MAX_ASPECT`), which is
  exactly why it is safe to re-roll mid-run where re-rolling the height FIELD would not
  be: a per-region height offset would tear at the ring's edge into a wall nobody can
  cross, and the clear path crosses that edge. Peaks are keyed **per section** on the
  client now — a re-sent section replaces its own mountains rather than growing a second
  one beside each of the first, which is what re-sending for a retile would otherwise do.
  Placement rejects the clear-path tube exactly as generation does, so the way out stays
  feasible **by construction** — but a prop can still land on a player standing off-trail,
  and the answer is to **move the player, not to constrain the world**: `rescue_stranded`
  walks anyone a prop landed on — or anyone the ground rose under — back to the region's
  entry (the clear-path waypoint at its inner edge, open ground, level 0, on the route they
  were already following) and the server sends them a `movement.position_correction`,
  because the local avatar chases the snapshot exponentially and a teleport with no
  correction renders as a second-long slide with the camera along for the ride.
  **The trail is safe from the rescue, and that is the rule worth knowing**: the
  clear-path tube holds no prop and no raised ground by construction, so a player who
  stayed on the route is never moved and a Shift costs them only HP. Walking off-trail is
  what puts you somewhere the world can rearrange out from under you. Force damage is a **fraction of
  each hero's own max HP** scaled by the region's size, and a party wiped by one dies
  through `world_death` (the dungeon-trap path, renamed — it is now also how you die to
  the weather). **The `[biome_gate]` is checked SIDEWAYS too**: the gate that holds the
  tundra's armoured bruisers outward on the way out would otherwise let a Shift drop them
  onto the d80 on-ramp. Half of every Shift's picks are least-recently-disturbed so the
  churn cannot pool in one ring while the rest of the world becomes a museum, and half are
  uniform so it is not simply "it always lands where you aren't". Bounty marks, chests and
  raised stations survive: contesting a Shift is what BD-3's **anchors** are for, and
  `apply_shift` is the one place a pin will have to be consulted.

- **WHAT PLAYERS BUILD IS ONE PRIMITIVE** (CANON D21/§W3, BD-2). A `Structure` is
  HP-bearing and destructible and a `function` tag varies its role —
  [`meld_proto::structures`] is the registry both sides read, `[building]` holds the
  magnitudes, and the handler branches on the function for its NUMBERS and nothing else.
  CANON is explicit that this is a discipline, not a convenience: *do not build towns,
  anchors, portals and camps as separate systems*. A new buildable is a row in that table.
  A `wall`'s `blocks` flag joins terrain in **`Arena::blocking_field`** — ONE list built in
  ONE place, because the alternative was tried and failed inside a single release: the
  collision line went into `step_creatures_with_aggro` and not into `apply_move`, so walls
  stopped creatures while players strolled through them. A comment saying "some call site
  will forget" does not stop a call site forgetting; a shared function does. It rides the
  snapshot as one `structure:<function>:<hp>:<building>` tag for the same reason.
  **You cannot wall someone in**, answered twice over: a blocking structure is REFUSED
  within `no_build_near_player` of anyone else (an anchor is exempt — it does not block, so
  it cannot pen anyone), and the spacing rule keeps a ring escapable
  (`min_spacing > 2 x (structure_footprint + player_radius)`, true by 0.6 units and by
  accident until a test made it a rule — one rings a player with the tightest legal cage
  and walks them out, another closes the gap to prove the first can fail).
  **And when something puts a player inside geometry anyway, the world walks them out**:
  `Arena::rescue_trapped` is the Shift's rescue with no event behind it, swept on
  `stuck_check_ticks`. Both rescues share one `trapped_at`, which reads `blocking_field` —
  two copies of "what blocks" drift, and the drift is invisible until a player is standing
  in the difference.
  Placement is validated BEFORE the stock is spent, and **nothing may be built on the
  clear path** — the route out is feasible by construction everywhere else, and a
  player-built wall across it is the one thing in the world that could seal the exit.
  A structure goes up weak and ramps to full, and the ramp never heals damage taken
  mid-build, or a besieged wall repairs itself for free. **Anyone may repair; only the
  owner may demolish** — hauling ore to a teammate's anchor is the co-op verb, while taking
  something down is a decision about someone else's work. MS-1's field benches are the one
  pre-primitive holdout; folding them in is `BD-6`.

- **AN ANCHOR IS PERMANENCE YOU KEEP PAYING FOR** (BD-3). It holds every section its
  `pin_radius` reaches and the Shift due there does not land — but it does **not change
  the schedule**, only the outcome: the cadence stays a pure function of the seed
  (§W2/§W5) and the suppression is the *event*, which is why a held Shift never reaches
  the replay log. Every Shift it turns aside takes `shift_hold_damage_fraction` of its own
  max HP, so an anchor nobody hauls ore out to falls on its own and hands the ground back.
  Without that, BD-3 would be "plant one, forget the region" — the opposite of the loop it
  is named for. Creatures do not siege structures yet (`BD-4`), so the weather is currently
  an anchor's only enemy.

⚠️ **THE GENERATOR HAS A DEPENDENCY ORDER, AND EVERY NEW WORLD FEATURE COLLIDES WITH IT.**
A section is built in passes — terrain, peaks, straits, lobes, ranges, water, the clear path,
props, creatures, chests — and each pass can invalidate what an earlier one placed, *including
in an earlier section*, because a region ring is 250 units thick while an early section is
20 + 7i. Adding `WG-7`'s ranges surfaced **seven** of these at once, and the rule is not "place
things in the right order" (there isn't one) but **decide, per pair, which side yields**:

| the collision | who yields | why |
|---|---|---|
| water over a drawn trail | the water (a river node becomes a **ford**) | the route is feasibility |
| a strait over a drawn trail | **neither — the trail is SPANNED** (`coast::Bridge`); the strait is refused only when the crossing is too long to bridge | a strait cannot yield locally, but the route can be carried over it; a causeway is not a bridge |
| a range over a drawn trail | the **segment is dropped** — and dropping it IS a pass | same rule as the ford |
| a range over standing water | the range | a mountain full of lake is nonsense either way round |
| a range over **props** | the **props are deleted** | a tree is scenery; when a mountain rises the trees on it are gone |
| a range over creatures / nodes / chests | the range | a creature carries a pack and a difficulty gate, a chest is a reward |
| a **peak** over a range | the peak is not raised | its summit reward is the only reason to climb, and `nudge_to_walkable` would shove it off |

The tell that you have hit one is a guarantee that holds in isolation and fails in a full
world. And the reason props resolve OPPOSITELY to creatures is the whole point: yielding is not
a default, it is a judgement about which thing carries meaning.

⚠️ **AND EVERY GUARANTEE HERE IS ABOUT THE ROUTE, WHICH A WORLD THAT IS ONE CORRIDOR
SATISFIES PERFECTLY.** Reported from play as *"the mountains cut off most of the world."*
Measured: seed 1 could reach **62.8%** of its own walkable ground on foot, against 99.6-100%
on four other seeds — and **nothing in this file was violated**. A range cuts its own passes
(`ridge_passes_*`) and every one of them held; a river guarantees its fords; a strait
guarantees its isthmus. What nothing owned was their COMPOSITION: a range reaches BACK into
sections already generated, so a later one's body stands in an earlier one's gap, and both
subsystems stay green. **ROUTABLE IS NOT EXPLORABLE**, and until `open_sealed_ground` there
was no assertion anywhere that a player can leave the trail and come back a different way.
The repair floods from the hub once every blocker for a section is down and drops the range
segment holding a severed pocket; the flood is the **whole disc**, because a band-scoped one
cannot see a seal that formed retroactively at r=301 while the section raising its last wall
sits at r=900 (the same cross-section reach as the river that walks 364 units into its
neighbour). It costs ~13% of generation and only fires where a range was raised.

⚠️ **AND TWO WAYS TO MEASURE IT WRONG, both of which produced confident numbers first.**
**Flood wider than you judge** — cutting both at the same radius scores a pocket that
reconnects further out as severed (seed 1 read 73% at a 700-unit cut and 100% at 1200); the
tell is **zero seal cells with ground still stranded**, since a real wall always leaves
blocked ground touching both sides. And **scatter is not a barrier** — at any affordable cell
size the grid cannot resolve the gaps between trunks, so counting trees makes a wood read as
solid and the flood dies inside the hub ring at 0.1% reached. Deliberate prop WALLS are
counted and, measured, seal nothing on any seed. ⚠️ `BlockField::with_ridges(items, ridges)`
puts its first argument in the PROPS half, which `ridge_blocks` does not consult — passing
barriers there tests nothing and reports it as a clean result.

⚠️ **AND "A RANGE YIELDS TO THE ROUTE" WAS SCOPED TO ONE SECTION, SO THE TRAIL COULD END.**
`push_section` retires the ranges it raised when A* cannot reach its own exit — correct, and
useless for a section that raised NONE, which then had no fallback at all: `astar_route`
stops where it can and the trail is a **stub**. A range reaches BACK across sections, so
scoping the yield to the current one always left this hole; it needs a seed whose blocking
range sits in an earlier band, which is why it hid. Measured on seed 1: the world streamed to
d1333 with its guaranteed route ending at **d945**, each successive section escaping further
BACKWARDS (x=825, 705, 585 against targets of 1098/1204/1332) — so `route_point_at(1269)`
answered d945, and the deep portal, the Gatekeeper in the pass and the end fight were all
unreachable past that ring. `retire_range_blocking` drops whatever stands on the direct line
to the exit, wherever it was raised, bounded by `route_yield_max_ranges`: a section still
unroutable after that has something other than a range in the way.

⚠️ **A REPAIR CUTS A DOOR; IT DOES NOT KNOCK THE WALL DOWN.** Both repairs above first
shipped by DELETING the offending range segment, which fixes connectivity by removing the
maze — measured, that cost 24% of the world's mountain footprint and 51% of seed 1's, taking
away exactly the ranges that make a deep band read as ashfall or tundra.
[`meld_proto::terrain::Ridge`] already says how a way through is made — *"a pass is the GAP
BETWEEN TWO RIDGES, not a property of one"* — so `cut_pass_through_range` splits the spine at
the point that wanted through, leaving `ridge_pass_width` of gap and the wall standing either
side. The route's door goes where its own direct line meets the wall, which is where a door
belongs. ⚠️ **And a short flank is NARROWED, not dropped**: requiring `3 x half_width` of
length before keeping a flank is demolition wearing a door's clothes, since with
`ridge_half_width_max` near 50 that floor is 150 units a side and any spine under ~300 lost
both flanks. The no-cone rule is about the ASPECT, so a flank keeps its length and gives up
width — and its height with it, because a range is authored at a fixed aspect and a narrower
one is a proportionally lower one.

⚠️ **`open_sealed_ground` AND THE ROUTE GUARD DIFFERENT PREDICATES, AND THE SEAM IS REAL.**
The flood asks `WALKABLE_SLOPE` at `player_radius`; A* asks the stricter `ROUTE_SLOPE` at
`route_pad`. So ground can be walkable-connected while staying unroutable, and the
explorability guard will happily pass a world whose guaranteed trail is a stub. They are
guarding different properties on purpose — a player may scramble where the trail may not —
but do not read either as covering the other.

⚠️ **AND A DECK IS A STRAIGHT SEGMENT WHILE A CROSSING CAN BE A CURVE.** `bridge_span`
collapses a run of drowned trail into ONE straight capsule from its first vertex to its last,
so where the trail crosses at an angle — or bows around a range, a peak, a lake — the deck
cuts the chord and misses the middle of its own run. Measured on seed 424242: one section
found **89** drowned trail vertices, laid **one** span, and left **26** of them in open water
at r=2283. That is `the_clear_path_crosses_at_an_isthmus_and_never_swims` failing, and
**nothing downstream could have caught it**: A* had already drawn that trail and was never
asked again, and `backbone_feasible` samples the route before the deeper section that cuts the
strait even exists. **The bridging pass is the only place that knows both facts at once, so it
has to check its own work** — it verifies the deck carries the trail at the party's width (the
same clearance `astar_route` keeps from water, not a point test) and otherwise falls back to
preference 3, *do not cut the strait*. Cost, measured: **one strait per world** (14 → 13 at
d3000, 20 → 19 at d6000), so the fallback stays surgical rather than un-dividing the
continents near the trail the way refusing every bridged crossing once did.

⚠️ **AND A CHECK THAT WALKS CAN BE SLID PAST.** `backbone_feasible` ran its probe for 100,000
iterations, and `apply_move` slides along whatever refuses a step — so a route crossing open sea
could be ground around a few units at a time until the probe reached the portal and the world
was declared feasible. It samples the route's own vertices now, BEFORE walking it. A gate whose
only instrument is a simulated walker measures persistence, not feasibility.

**A BIOME IS A PROPERTY OF A CELL, NOT OF A RADIUS RING** ([`meld_proto::regions`]).
One decomposition of the WG-4 fan into cells with adjacency, and everything that asks
"which part of the world is this, and what is next to it" asks it: the biome a patch of
ground wears, the Shift's blast radius, an anchor's hold, and the routes a maze gets
carved along. Polar cells rather than a Voronoi because the world **streams outward
without bound** — a cell has to be derivable from a position alone, in constant time, at
any radius, with no state — and because their boundaries are analytic, which is what lets a
range or a ravine be DRAWN along one. Sector count rides the radius so cell AREA stays
roughly constant (8 cells around the arc at r=400, 65 at r=3000), ring boundaries wobble
with bearing so they do not read as arcs, and adjacent cells drawing the same biome merge
on sight — so the pattern is organic blobs rather than a grid. Measured over eight seeds,
a full circle at fixed radius crosses 2-4 biomes at r=400 (where `[biome_gate]` holds four
of six themes out on purpose) and 6 with 51-61 boundaries at r=3000; the ring world it
replaces reads **1 and 1 at every radius**.

⚠️ **`meld_proto::regions` IS u32/f32 ONLY, AND THAT IS STRUCTURAL.** WGSL has no 64-bit
integer, and the ground shader has to reach the same answer as the server or it paints a
world the server does not collide with — so every hash here is 32-bit wrapping arithmetic
that mirrors line for line into `ground_biome.wgsl`. The two are held together by
`the_region_decomposition_matches_the_shader` (salts, sector cap, key packing, warp
harmonics, read out of the shader source) and by `every_region_helper_is_actually_called`,
because this repo has already shipped a whole water feature invisible behind an unused
WGSL function.

⚠️ **`Area.biome` IS ONLY A SECTION'S REPRESENTATIVE THEME.** A section spans many cells,
so anything that SCATTERS asks the cell under its own feet — creature rosters, obstacle
kinds, node yields, water density — and so do the client's grass placement, minimap and
HUD label (`world_render::biome_at_world`, one function, so they cannot disagree with the
floor they are drawn on). What still reads the representative is the HUD's band summary,
the tutorial's authored progression, and `MELD_BIOME`. **Density is drawn for a section's
DENSEST cell and thinned back per cell on acceptance** — sizing to the representative
instead would cap a forest cell inside a desert band at desert density, which is the ring
world wearing a patchwork's clothes. The old taper-toward-the-next-RING is deleted rather
than adapted: a cell's neighbour is not ahead of it and behind it, it is all around it.

- **Per-section seeds & streaming.** Each area is a **section** generated from its OWN
  seed `section_seed(run_seed, n)` (`meld-world`), so sections are independent +
  reproducible. `Arena::ensure_frontier` streams new sections on demand as the player
  advances (endless past the initial `area_count` chain; the deep portal stays at the
  chain's end). The game loop streams new sections' terrain each tick.

- ⚠️ **TERRACED VERTICALITY IS DELETED, AND THIS ENTRY USED TO DESCRIBE IT AS LIVE.**
  Each section carried a `Terrain` elevation grid plus `Connector`s (slope/ladder/rope),
  cliffs were impassable walls, and a connector was the only way to change level. All of it
  is gone (`WG-11` stage 5) — the grid, the connectors, their wire fields
  (`TerrainSection.levels`/`connectors`/`cell`/`cols`/`rows`/`y_min`, `ConnectorDto`), the
  client's stepped ground+cliff mesh and connector props, and seven `[worldgen]` tunables.
  It was **provably unreachable**: `raise_terrace` was the only writer of a level and it ran
  `terraces_per_area × biome_terrace_mult = 0` times, so the grid was all zeros and the
  client's mesh sat behind an `if any(level > 0)` that could never fire. The only thing still
  exercising it was a TEST FIXTURE — `corridor_balance()` set `terraces_per_area = 3.0` —
  which is a retired mechanism kept alive where no player could see it.
  **Relief is the continuous heightmap plus PEAKS**, both world-space and both cell-agnostic,
  which is what "cells replace `Area` as the structural unit" means for terrain.
  `area_level_at` survives as one function returning 0, and `SnapshotEntity.level` /
  `STEP_HEIGHT` survive as an entity property that is always 0 — a level is still a real
  concept in a dungeon, and the day something raises ground again there is one place that
  answers for it. [`docs/proposals/verticality.md`](docs/proposals/verticality.md) and
  [`docs/behaviors/verticality.md`](docs/behaviors/verticality.md) are marked RETIRED.

- **THE MICRO MAZE: what stands inside a pass** (`WG-11` stage 6). A walled cell boundary is
  a run of capsule segments and the GAPS between them are the passes — so a gap is otherwise
  a doorway you run through without noticing, and the macro maze reads as arbitrary gates
  rather than as terrain. `push_pass_parts` furnishes a mouth with one of three shapes — a
  **chicane** (offset stubs, so you weave), **pillars** (a broken line across it) or a
  **throat** (clusters squeezing the middle) — built from the CELL's own material, so a
  forest pass chokes with trees and an ashfall pass with rock.
  ⚠️ **It runs AFTER the route is drawn, and that is load-bearing**: `astar_route` collides
  with ranges and terrain but **not with obstacles** (see its `routable`), so a part placed
  before the route is one the guaranteed trail runs straight through. Placed after, every
  piece is refused from the clear tube by `clear_of_routes`, so feasibility stays structural
  exactly as it does for a range. No piece may seal its own pass (`pass_part_min_gap`) — a
  gap nobody fits through is a wall with a rumour of a door, which is the failure
  `ridge_pass_width` prevents one scale up.
  ⚠️ **A mouth is owned by the BOUNDARY, not by the section holding the capsule.** Recording
  it after the section clip measured 3-5 furnished mouths in a world holding 46-77 wall
  segments: a boundary is walled across a whole cell edge while a section emits only the
  piece inside its own radius band, so two consecutive surviving segments rarely landed in
  one section and the pass between them was real in the world and invisible from either side
  of the bookkeeping. Ownership is settled by the MOUTH's own radius instead.
  ⚠️ **Measured, it is still SPARSE**: 4-8 furnished mouths and 14-35 pieces per world out to
  d1600. The mechanism is built and tested; its density rides on the wall density
  (`ridge_max_per_section = 6`, deliberately conservative and **never tuned against play**),
  because more walls is more passes is more mouths.

- **Extraction is mostly the Town Portal item.** There is a **single fixed portal**,
  deep at the end of the last area (`Arena::portal`). The primary way home is the
  **Town Portal** consumable (`begin_extraction { method: "town_portal" }`): it works
  from anywhere, is checked at channel start and **consumed on completion** (not on
  interrupt). Each dive starts with `starting_town_portals`; felled creatures drop
  more at `town_portal_drop_chance`. `E` is the deep portal; **going home has no hotkey** —
  it is the menu's Map column ("Return to town"), because spending an item belongs somewhere
  a player can find. `T` is NOT the Town Portal any more: in town it is the guided
  **tutorial** dive, which is the collision to know about.
- **Harvestable resource nodes** (`ResourceNode`) scatter through every area (area 0
  gets one guaranteed starter node) and hold **finite stock**. `run.harvest { entity_id }`
  opens a **channel** (MS-2) that hands over **one unit per tick** while you stand still:
  each unit banks the node's `material` into the run backpack (extract to keep it; feeds
  Forging/Alchemy crafting) and credits the node's Meld `skill` its `xp`. Stock + tick
  pace come from the material's **class** (`[harvest]`: reagent = quick units, ore = a
  slower dig). Interruption is strict but costs only the tick in flight — moving, a
  battle, `run.cancel_harvest` or walking out of range ends it and keeps every banked
  unit. Biome→node ids in `resources_for_biome`; stats under `[resource.<kind>]`.
- **Materials are one registry** ([`meld_proto::materials`](shared/meld-proto/src/materials.rs)):
  every material key with a **class** — `reagent`/`ore` (harvest nodes), **`refined`**
  (smelted stock) and **`trophy`** (the part a felled creature leaves,
  `[creature.*] loot_kind`, and the place's own, `place_material`) — plus a tier per biome band. The class is what recipes
  and the Forge gate on: Alchemy's **trophy line** takes monster parts; the **smelt
  line** turns 2 raw ore into 1 `refined` (Forging, gated by band); the Forge builds
  from *refined* stock plus an optional *trophy* **catalyst** (a tier past the smith's
  own reach); and the **Broker** (`/v1/vendors/broker`) buys any material for chits +
  Mercantile XP. So Forging's pipeline is `harvest ore → smelt → forge`. A drop key missing
  from the registry is loot nothing can spend, and unit tests fail on it. Design:
  [`proposals/crafting-and-professions.md`](docs/proposals/crafting-and-professions.md).
- The run backpack rides the wire on `run.backpack_update` (added/removed changes with
  a `cause`); the client mirrors it into `RunBackpack` for the overworld HUD.

## Fights are opt-in (no auto-pull)

Each player is their **own battle-party** (`form_run` adds one party per player), so
touching a creature pulls only YOUR heroes. A teammate near an ongoing fight opts in
with `run.join_battle` (server checks they're within `[ai] join_radius` of
`ActiveInstance::battle_pos`) — touching a creature while a fight is in progress does
nothing. Fighting players show a ⚔ marker + a "Press [J]" prompt on the overworld;
joiners stand in the arena beside or across from your party.

**A FIGHT IN REACH CAN BE WATCHED, NOT ONLY JOINED** (`SOC-3`). Joining is a commitment —
it puts your heroes in the queue, splits the XP and can kill them — so the only way to
learn whether the party over there was winning used to be walking into it.
`run.watch_battle` / `run.stop_watching` open a read-only feed on the nearest fight within
`[ai] watch_radius`, which is deliberately WIDER than `join_radius`: you can see further
than you can reach, and looking costs nothing. **Two sources, one feed** — another
player's battle, or a creature-vs-creature **clash** (below) — both arriving as a
`battle.started` carrying `spectating: true` and no combatants.

**Every battle broadcast asks ONE audience funnel** (`audience_of` = fighters +
`BattleSlot::spectators`). That is the whole design: a watcher gains each new event type
the day it is added rather than the day somebody remembers to add them to its call site.
`gauge_update_msgs` had re-derived the party filter inline, and a watcher receiving
everything *except* the thing that moves reads as the fight having frozen. **`fighters_of`
is the separate, narrower list** — a watcher did not flee, did not clear the dungeon, and
earns no XP or loot, so `battle.ended` never reaches them (it carries somebody else's
haul); `battle.watch_ended` closes their screen instead, with a reason. They own no
combatant, so `handle_submit` refuses them on the same "Not a combatant." path an
impostor's action takes — there is no second spectator guard to keep in sync.

**A CLASH IS DERIVED FROM BLOWS, NEVER FROM PROXIMITY** (`CR-2`, `meld_world::Clash`).
Plenty of hostiles stand inside each other's reach without ever swinging, and a ⚔ over
each of those is noise a player learns to ignore in one dive — so `record_clashes` folds
in the hits a `step_creatures` pass actually landed. It lingers `[ai]
clash_linger_seconds` past its last blow, because creatures trade on a *cadence* and a
marker that blinked out between swings would drop the ⚔ (and any watcher) every
`skirmish_attack_interval`. Membership is by ENTITY ID so `prune_defeated` may compact
`monsters` underneath a live clash, and a clash of one is not a fight. It rides the
snapshot as `mob:<kind>:<faction>:clash` and gets an **HP bar that is NOT perk-gated** — a
clash resolves in seconds and "wait it out or step in" is undecidable from an unmarked
creature. A watched clash is anchored on a **body**, not a clash id (`clash:<anchor>`):
membership changes every few seconds, so an id would go stale under the watcher, while a
body is either still swinging or its fight is over.

**A PACK WAS NOTHING BUT PROXIMITY, AND PROXIMITY DECAYS** (`CR-11`). `encounter_class` said
`leader`/`minion` and nothing linked them, so what made a pack one encounter was only that
`group_around` reached `[ai] group_radius` from whoever you touched — while each member drew its
own wander destination inside its own `leash_radius` disc (**9.0, against a group radius of 6.5**).
Measured with nobody in the world: **10,128 bodies pulled at spawn, 5,583 two minutes later, and a
fifth of all leaders standing alone**. Members carry their pack's id now and roam a `pack_leash`
disc around their **leader's spawn point** — a fixed anchor, held under half of `group_radius` by
test, because the leader's own position drifting would drag the radius its minions are measured
against along with it. **The reason this went unseen is the lesson**: every pack test in the repo
ran on a freshly generated arena that had never been STEPPED. A world-gen assertion is not a
world assertion.

**AND A MIXED PACK WAS SPAWNED AT WAR WITH ITSELF.** `mixed_chance` makes some of the littles a
different *species*, and a species carries its own **faction** — which is the field `CR-2` reads to
decide who hunts whom. So **57% of packs (1,253 of 2,196)** held something hostile to their own
leader and ate themselves before any player arrived: of the leaders left alone after the anchor fix,
**42 of 48 had every pack member killed**, not wandered off. A pack runs with its leader
(`join_pack` hands the faction down) — species variety kept, hostility not. The undead rite already
had exactly this rule ("a rite's retinue is its own dead, whatever the local wildlife is"); it was
ordinary packs that never got it. Regrowth eroded them the same way, handing back a plain `standard`
loner, so `Fallen` carries the pack, the rank and the class.

⚠️ **AND MOST OF THE TURF WAR YOU COULD SEE WAS PACKS EATING THEMSELVES.** The two `CR-2`
clash tests stepped the world 0.2 s and expected a brawl — which worked because the first
one a stepped world produced was almost always a mixed pack murdering itself three units
from its own spawn. Real cross-faction clashes still happen everywhere (measured: the first
lands at ~2.6 s, since placement's group-radius spacing keeps hostile spawns apart on
purpose and they have to wander into each other), so the tests step until one appears rather
than staging one — hand-placing two hostile creatures would prove nothing about whether a
player ever meets one. If you are eyeballing how lively the world looks, expect fewer ⚔ than
before, and that is the bug being gone rather than the feature.

**LIKE DOES NOT FIGHT LIKE, AND A FACTION IS NOT A SPECIES** (`CR-13`). `HOSTILE_PAIRS` is an
allow-list of who dislikes whom, not "different means enemies" — `beast` and `construct`
simply ignore each other, which is what lets a mixed pack keep both identities. But a
creature's faction is handed DOWN: `become_boss` gives a rite's retinue the boss's lineage
and `join_pack` conscripts a minion, so faction is a property of the pack, never of the
kind. Measured across three seeded worlds: **all 15 species held more than one faction, and
every one of them held two that are hostile to each other** — a `thornback_boar` in a
construct-led pack would hunt an ordinary boar beside it. `creatures_at_odds` /
`battle_at_odds` check SPECIES first and unconditionally, and all four call sites (two
overworld, two in battle) go through them, because a pack that walks past each other outside
and then tears itself apart when the fight starts is the worst of both.
⚠️ `CR-11` made this worse before it made it better: handing the leader's faction down
unconditionally fixed the inside of a pack and widened the outside from two factions per
species to five. **Conscription is the exception now** — a minion keeps its own faction
unless it is genuinely at war with its leader. ⚠️ Which is exactly why the UNDEAD RITE
writes `faction = "undead"` on its retinue **explicitly** rather than leaving it to
`join_pack`: an ordinary pack is an alliance, but a rite is a RAISING, so it conscripts
unconditionally — including the species the hostility table happens not to mind. Relying on
the helper silently let living retainers into a rite. The one deliberate omission: a RISEN boar and
a living boar are the same species and so will not fight; adding `UNDEAD` as a carve-out is
a one-line change, in one place, if that reads wrong in play.

**A LOSING LEADER CALLS, AND THE CALL COSTS ITS TURN.** The reach is `pack_call_radius`,
deliberately far past a group radius — that is the whole value: a pack thinned by drift, by a turf
war, or by the party's opening turns gets its bodies back, and clearing the littles first stops
being a free line. Armed by EITHER reading of losing (HP under `pack_call_hp_fraction`, **or** no
living minions left), because a pack fight has two lines and covering one makes the call invisible
to whoever took the other. Once a fight, capped, and priced by the only thing a creature has to
spend — a free reinforcement is the pack's health written twice. **It is deliberately NOT an
authored ability**: an ordinary leader has no kit at all, and an ability's `weight` is read as its
RARITY elsewhere (`CN-7`'s rebuke picks the rarest), so a new low-weight row would silently change
what every boss that got it answers an interruption with. The engine only spends the turn and
reports `Event::Howled` — it has no overworld, exactly as it has no idea what a creature is
carrying (`Stolen`) — and arrivals come through `Battle::join`, the raid-merge door, built by the
one shared `meld_run::enemy_fighters` so a called creature is not a second, thinner kind of enemy.
⚠️ **`Battle::tick` never drained `pending_events`** — only `submit` did — so anything a
CREATURE's turn reported was silently dropped; the call is the first event to travel that path.

**A CREATURE'S WOUND PERSISTS, AND IT CLOSES** (`CR-2`). A skirmish it survived and a fight
a party fled from both leave it hurt, so softening something up and coming back for it is a
real play — and so is walking away from a fight you were losing knowing what it cost. Three
places used to leak the damage and every one of them was silent:

- A creature that survived a player's battle resumed roaming at FULL. The wound now rides
  back as a **fraction** (`Battle::combatant_health` keyed through
  `BattleSlot::monster_combatants`) rather than the raw battle number. The two are the same
  number today, but the fraction is what the rule IS — and it is what kept this honest while
  `encounter_party_scale` multiplied the pool, where writing 3000-of-13200 onto a 3000 HP
  creature left it untouched and writing the raw remainder killed it.
- `build_battle` built the enemy's **max** HP from its **current** hp, and `Fighter::new`
  sets `hp = max_hp` — so a creature at half entered the fight at "full" with half the pool.
  The damage was real (it died to less) and completely invisible: the bar read 100%, and an
  execute scaling with missing HP found none missing.
- On the overworld the HP bar was gated behind the Hunter's `intel >= 2`, so an ungeared
  party could not tell a creature at 20% from one at 100%.

**A wound is an EVENT the world is reporting, not intel a perk buys** — same argument as the
⚔ and the QUARRY plate, and `nameplates_wanted` holds all four to it. The perk still reads
the bar on untouched creatures, which is the 95% case where sizing one up matters.

`Arena::mend_creatures` closes it at `[ai] creature_regen_fraction_per_sec` of max per
second, making the opportunity **time-bound**: without it the world is strip-minable by
attrition (walk a ring, chip everything, come home to a map of half-dead things), which is
the opposite of a living world. It is **suspended while the creature is clashing or in a
battle** — nothing mends while it is still being hit, and the clash's own
`clash_linger_seconds` is exactly what covers the gap between one blow and the next.
Sub-1 HP is banked per creature (`regen_accum`), or the mechanic rounds to nothing on any
creature under a few hundred max HP — which is every creature in the on-ramp; and a creature
at full carries no debt forward, so a healthy stretch cannot bank a burst for the moment
something finally hits it.

**A mob tag's markers are a SET.** `held`, `clash` and the per-viewer `quarry` all append
to the same tail, so `parse_mob_state` reads every trailing part. Reading only the first
meant a pinned creature that was also your quarry silently lost its QUARRY plate —
depending on which marker happened to be appended earlier, which looks like a rendering
glitch on the one creature you most care about seeing.

**A payout the player is never shown is a payout that did not happen.** Ground loot
(`cause: pickup:<kind>`) was auto-collected in silence, so a creature felled by another
creature that left something behind was indistinguishable from one that left nothing —
the only trace was a counter ticking off-screen. `net::payout_of` is the ONE place a
backpack-change `cause` is classified (`Chest` / `Harvest` / `Pickup`), because the three
inline `starts_with` checks it replaced were already subtly different from each other,
which is how a fourth payout gets added and greeted by none of the surfaces meant to greet
it. Bookkeeping (a spend, a craft, a death) is deliberately NOT a payout: a banner over
something the player just watched themselves do trains them to dismiss banners.

## Heroes: persistent names, stats on the party screen

- **Names persist per account** (`heroes` table, one row per slot; seeded on register).
  Loaded into the session on connect (`flush_hero_loads`), attached to the run, and
  ridden into battle on each ally combatant's `statuses` as `name:<name>`. Rename via
  `run.rename_hero` (realtime — updates the run + session + persists + re-sends the
  roster) or `PUT /v1/heroes/:slot`. The party builder / inventory party screen edit them.
- **Attributes live on the party screen, not the battle HUD.** The server sends the
  caller's roster (`run.party` → `HeroView` name/class/level/Str/Mnd/Dex/Wll/HP) at run
  start and on level-up; the client shows it in the inventory overlay. The battle cell
  deliberately omits stats.

## Deep Dives

- **Combat / ATB** (gauges, turns, flee, merge, statuses): [`behaviors/combat-atb.md`](docs/behaviors/combat-atb.md)
- **World generation** (distance→difficulty, biome bands, areas, portals): [`behaviors/world-generation.md`](docs/behaviors/world-generation.md)
- **Run lifecycle** (enter-maze, extraction, death durability): [`behaviors/run-lifecycle.md`](docs/behaviors/run-lifecycle.md)
- **Economy / meta / endgame / disconnect / async**: [`behaviors/`](docs/behaviors/) (`economy.md`, `meta-progression.md`, `endgame-seasons.md`, `disconnect-handling.md`, `async-interaction.md`)
- **Realtime protocol** (session, movement, battle, run/social messages): [`interfaces/realtime-protocol.md`](docs/interfaces/realtime-protocol.md) + [`interfaces/realtime-protocol/`](docs/interfaces/realtime-protocol/)
- **HTTP API** (auth, runs/world, vault/gear, crafting, economy, leaderboards): [`interfaces/http-api.md`](docs/interfaces/http-api.md) + [`interfaces/http-api/`](docs/interfaces/http-api/)
- **Data models**: [`interfaces/data-models.md`](docs/interfaces/data-models.md) + [`interfaces/data-models/`](docs/interfaces/data-models/)
- **What we're building next**: the Golem board, project Meldworld (see [The roadmap is the Golem board](#the-roadmap-is-the-golem-board)); [`ROADMAP.md`](docs/ROADMAP.md) is the frozen history of the old worklist
- **Milestones & tasks**: [`BUILD-PLAN.md`](docs/BUILD-PLAN.md)
- **Feature proposals**: [`proposals/last-city.md`](docs/proposals/last-city.md) (the hub), [`proposals/verticality.md`](docs/proposals/verticality.md), [`proposals/crafting-and-professions.md`](docs/proposals/crafting-and-professions.md) (crafting depth; why professions are Meld skills, not classes)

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

## Area notes: read the one you need

This file loads in full at the start of every session, so it holds only what every task
needs. What we learned about each part of the game is in [`docs/agents/`](docs/agents/).
**Before you change something in the left column, read the file on the right.** They record
the owner's rules, the traps already hit, and why things are as they are.

| Before you touch | Read |
|---|---|
| Running on Windows, the one-file build, phones, releases, the public server | [`running-and-releasing.md`](docs/agents/running-and-releasing.md) |
| Taking a screenshot, or any `MELD_*` flag | [`screenshots-and-flags.md`](docs/agents/screenshots-and-flags.md) |
| Playing or measuring through `mcp/` | [`playing-with-the-mcp.md`](docs/agents/playing-with-the-mcp.md) |
| `meld-server`: the game loop, worlds, queues, groups, snapshots | [`server-and-worlds.md`](docs/agents/server-and-worlds.md) |
| `meld-battle`: any rule of a fight | [`combat-rules.md`](docs/agents/combat-rules.md) |
| Retuning numbers in `balance.toml`, raid bosses, the end fight | [`balance-measurements.md`](docs/agents/balance-measurements.md) |
| A class, an ability, a perk, tactics, XP | [`classes-and-abilities.md`](docs/agents/classes-and-abilities.md) |
| Gear, affixes, party slots, unlocks | [`gear-and-progression.md`](docs/agents/gear-and-progression.md) |
| A dungeon floor, its bosses, or anything in delve mode | [`delves.md`](docs/agents/delves.md) |
| Battle rings, the order wheel, aiming, the turn bar, results | [`battle-screen.md`](docs/agents/battle-screen.md) |
| Ability effects, motion, deaths, battle shaders | [`battle-effects.md`](docs/agents/battle-effects.md) |
| Sprites, creature looks, the sky, the town and wild meshes | [`art-and-world-look.md`](docs/agents/art-and-world-look.md) |
| Frame time, lights, or a UI panel that redraws | [`performance.md`](docs/agents/performance.md) |
| Menus, counters, the town, hunts and bounties | [`menus-and-town.md`](docs/agents/menus-and-town.md) |
| Harvesting, field stations, packs, clashes, extraction, joining a fight | [`overworld-play.md`](docs/agents/overworld-play.md) |
| `meld-world` generation: cells, biomes, density, ranges, the route | [`world-generation.md`](docs/agents/world-generation.md) |
| Coast, lakes, rivers, bridges, either ground shader | [`water-and-coast.md`](docs/agents/water-and-coast.md) |
| Saved worlds, the Shift, structures, anchors | [`the-shift-and-building.md`](docs/agents/the-shift-and-building.md) |

**A new note goes in its area file, never here.** Add to this file only what every task needs,
and keep it under about 35 KB. Older comments that say "see `AGENTS.md`" about one of these
areas mean its file in `docs/agents/`.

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

**There is no browser client.** The wasm build is removed — `make play` runs the
NATIVE window against a local server, and every dev/QA toggle is a `MELD_*` env var
(the `?query=` half of each flag went with it). `make play`/`make play-dev` need a
local Postgres (`initdb`/`pg_ctl`/`createdb` on PATH); `make play-solo` needs
nothing but the Rust toolchain.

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

### Traps that catch every area

Each of these is explained in the area notes. They are listed here because they come up
whatever you are working on.

- **Never write out a list of ability keys or classes.** Ask the registry
  (`meld_proto::skills`); a list is one a new ability gets left off.
- **What the client never draws does not exist to the player.** Check that a new token, message
  or landform is consumed, not only sent.
- **A feature with no instances passes every test it has.** Count what a generator makes.
- **`make check` never boots the game**, so a broken shader passes it. Look at the game.
- **Anything that changes placement re-rolls every seeded world.** Test a distribution over
  seeds, never one seed.
- **Redraw UI and write materials only when a value changed.**
- **Slow a gauge's rate; never cap it**, and limit any delay by the creature's own turns.

## Terms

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

# The server loop and its worlds

The router, many worlds, queues, sleeping worlds, co-op groups, snapshots and what the player is told while a world is made. Part of the notes indexed in [`AGENTS.md`](../../AGENTS.md).

## Many worlds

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

## Co-op groups

**A co-op group outlives its run** (`SOC-1`, `meld_server::game::groups`). The `lobby.*` lobby IS
the group: starting a run leaves everybody in it, and a dropped connection keeps its seat. So never
read "in a lobby" as "waiting to start"; ask a member's `place` (town, run or offline). Rules:
[`behaviors/dungeons.md`](../behaviors/dungeons.md), "Co-op groups".

## The wait on the way in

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

## Keeping the tick cheap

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

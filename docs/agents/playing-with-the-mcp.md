# Playing it yourself: the MCP server (`mcp/`)

Driving the real game with tools, and how to take a measurement that means something. Part of the notes indexed in [`AGENTS.md`](../../AGENTS.md).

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

**It also plays beside people** (`AX-8`, [`agent-companions.md`](../behaviors/agent-companions.md)):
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

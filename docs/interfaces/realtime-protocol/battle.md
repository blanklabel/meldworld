# Battle Messages

> Parent: [interfaces/realtime-protocol](../realtime-protocol.md)

Instanced ATB battle sync. All combat math is server-side (CANON.md D11): the server runs a 100 ms ATB tick, fills each combatant's gauge by `speed_stat × rate_mult / gauge_fill_divisor` (5200 **[TUNABLE]**) per tick (full at 1.0), resolves actions, and broadcasts results. Clients render the Bevy battle UI (CANON.md D16) and submit action intents only. Battle S2C traffic is event-driven plus a 1 Hz `battle.gauge_update` keepalive (CANON.md §B, networking targets).

Key constants (CANON.md §B, ATB combat — all **[TUNABLE]** unless marked structural):

| Constant | Value |
|----------|-------|
| ATB server tick | 100 ms |
| Gauge fill per tick | `speed_stat × rate_mult / gauge_fill_divisor` (5200 **[TUNABLE]**), gauge full at 1.0 |
| Turn timeout | 15 s after gauge full without an action → auto-defend |
| Flee success | base 60%, −10% per tier the encounter is above the party's level tier, floor 5%; **disabled** vs Gatekeepers |
| Merge cap | 4 players' parties (16 heroes) in any battle (CANON.md D5). A fifth gets `session.error` |
| Disconnect grace | 10 s before disconnect rules fire |
| Forced flee (standard, on disconnect) | always succeeds (structural) |

Shared payload object `Combatant` is defined in the [index](../realtime-protocol.md#common-payload-objects). While in battle the avatar remains on the overworld with `avatar_state: "in_battle"` and the enemy keeps attacking even if the player stops interacting (GDD.md §5).

### `battle.started` (S2C)

A battle subscreen opened. There is **no C2S battle-start message**: battles are triggered server-side when the server's collision detection sees a player avatar touch a monster (or a roaming monster touch a sleeping avatar).

**Source:** GDD.md §5 (touching an enemy pulls the player into the ATB overlay; monsters can attack sleeping avatars); CANON.md §G (`Battle`), D11.
**Direction:** S2C — sent to every connected member of the party being pulled in. (Members already in another battle are not pulled in; the toucher's whole party joins.)

**Payload**

| Field | Type | Required | Nullable | Default | Description |
|-------|------|----------|----------|---------|-------------|
| battle_id | string (uuid) | Yes | No | — | Server-side battle entity id, cited by all subsequent battle messages. |
| encounter_class | string (enum: `standard`, `elite`, `gatekeeper`) | Yes | No | — | Drives flee availability (`gatekeeper`: flee disabled) and disconnect rules (see [Disconnect handling](#disconnect-handling-in-battle)). |
| allies | array of Combatant (1–16 items) | Yes | No | — | Player-side combatants, in turn-display order. Player gauges start at 0.0. |
| enemies | array of Combatant (min 1 item) | Yes | No | — | Monster-side combatants. Gatekeeper HP pools are sized for 8 combatants at spawn and never rescale mid-fight (CANON.md §B). |
| your_combatant_id | string (uuid) | Yes | No | — | The recipient's own combatant, for input routing. Empty for a spectator. |
| triggered_by | string (uuid) | Yes | Yes | — | Player whose touch started the battle; `null` when a monster touched a sleeping avatar. |
| spectating | boolean | No | No | `false` | This feed is being WATCHED, not fought (`SOC-3`). The recipient controls nothing: `your_combatant_ids` is empty and every `battle.submit_action` they could send is refused. A flag rather than an inference from the empty roster, because empty is also what a malformed roster looks like. |
| room | string | No | No | absent | The trapped room this is fought in, by its key in the shared registry (`acid_mist`, `poison_darts`, `furnace`, `crushing_walls`; DG-59). Sent to joiners and spectators too. |
| room_ms | integer | No | No | absent | With `room`: milliseconds until it first strikes, or next does for whoever joins part-way. |

**Example**

```json
{"type": "battle.started", "seq": 4001, "ts": 1783728100000, "payload": {"battle_id": "0197a600-0001-7abc-9def-0123456789ab", "encounter_class": "standard", "allies": [{"combatant_id": "0197a600-00aa-7abc-9def-0123456789ab", "kind": "player", "player_id": "0197a2f0-11aa-7bbb-8ccc-0d1e2f3a4b5c", "monster_kind": null, "level": 12, "hp": 340, "max_hp": 340, "gauge": 0.0, "statuses": []}], "enemies": [{"combatant_id": "0197a600-00bb-7abc-9def-0123456789ab", "kind": "monster", "player_id": null, "monster_kind": "dune_stalker", "level": 14, "hp": 410, "max_hp": 410, "gauge": 0.35, "statuses": []}], "your_combatant_id": "0197a600-00aa-7abc-9def-0123456789ab", "triggered_by": "0197a2f0-11aa-7bbb-8ccc-0d1e2f3a4b5c"}}
```

---

### `battle.watch_ended` (S2C)

The fight the recipient was WATCHING (`SOC-3`) is no longer theirs to watch. Its own message rather than a `battle.ended`: a watcher earned no XP and took no loot, so handing them an `Ended` would pop somebody else's haul over their screen as though it were theirs. This is therefore the **only** thing that closes a spectator's battle screen.

**Source:** ROADMAP `SOC-3`; opened by `run.watch_battle`.
**Direction:** S2C — sent to the one watcher whose feed closed.

**Payload**

| Field | Type | Required | Nullable | Default | Description |
|-------|------|----------|----------|---------|-------------|
| battle_id | string | Yes | No | — | The feed that closed. A watched creature clash (`CR-2`) carries a namespaced `clash:<creature_id>` rather than a battle uuid, so it can never be mistaken for a real battle. |
| reason | string (enum: `finished`, `out_of_range`, `own_battle`, `stopped`) | Yes | No | — | `finished`: the fight (or clash) resolved. `out_of_range`: the watcher walked past `[ai] watch_radius`. `own_battle`: they were pulled into, or joined, a fight of their own. `stopped`: they asked. |

**Example**

```json
{"type": "battle.watch_ended", "seq": 4210, "ts": 1783728140000, "payload": {"battle_id": "0197a600-0001-7abc-9def-0123456789ab", "reason": "finished"}}
```

A client must act on this **only while it is actually spectating**: a fight of the watcher's own can start while a feed is still closing (the server sends their `battle.started` first and the watch sweep drops the feed a tick later), and acting unconditionally would walk them straight back out of the battle they were just pulled into.

---

### `battle.reinforcements` (S2C)

A pack **leader** spent its turn calling, and creatures answered from the overworld and joined the fight against the party (`CR-11`). The enemy-side mirror of `battle.party_joined`. In a delve it also announces **another pack** that ran the party down and joined the fight (`DG-57`, `another_pack: true`): nobody called, no turn was spent, and the bullets below about the call do not apply.

**Source:** CR-11 (encounter composition); CANON.md §B (joining combatants inserted at gauge 0; enemy stats do not rescale mid-fight).
**Direction:** S2C — broadcast to the battle's whole audience (every combatant **and** every spectator), through the same `audience_of` funnel every other battle event uses.

**Server behavior**

- **The call costs the leader its turn**, and it happens at most **once per leader per battle**. A free reinforcement would only be the pack's health written twice.
- Armed when the leader is losing, by **either** reading: its HP is under `[encounters] pack_call_hp_fraction`, **or** it has no living minions left. A pack fight has two lines — focus the leader, or clear the littles first — and arming only one would make the call invisible to whoever took the other.
- Reach is `[encounters] pack_call_radius`, deliberately wider than `[ai] group_radius`: the point is to reach bodies that were never part of this encounter. Capped at `pack_call_max`, nearest-first, **its own pack before anything else of its faction**.
- Never answered by: a creature already in a battle, one on another elevation, one **pinned** by a Psyker (the party paid a cooldown for that opening), or a creature with an `owner`/`bounty` (a contract mark is one player's). A dungeon boss has no overworld creatures to call and sends nothing.
- Arrivals are inserted at `gauge: 0.0`, are locked out of roaming (`in_battle`), and **count toward the encounter's XP and loot** like any other creature in it. They are sized with the scale the battle was *built* with — a call must not rescale the encounter, exactly as a co-op joiner does not.
- Group ids continue **after** everything already fighting, so a latecomer never lands in the group of a creature already on the field (group ids drive group-target abilities).

**Payload**

| Field | Type | Required | Nullable | Default | Description |
|-------|------|----------|----------|---------|-------------|
| battle_id | string (uuid) | Yes | No | — | The battle joined. |
| called_by | string (uuid) | Yes | No | — | Combatant id of the leader that called, so the client can point the shout at the right body. |
| joining_enemies | array of Combatant (1 or more) | Yes | No | — | The new enemy-side combatants, gauges at 0.0. At most `pack_call_max` answer a call. |
| another_pack | boolean | No | No | false | Another pack joined (`DG-57`) rather than answering a call. `called_by` is then the first of the arrivals. |

**Example**

```json
{"type": "battle.reinforcements", "seq": 4231, "ts": 1783728119000, "payload": {"battle_id": "0197a600-0001-7abc-9def-0123456789ab", "called_by": "0197a600-00aa-7abc-9def-0123456789ab", "joining_enemies": [{"combatant_id": "0197a600-00dd-7abc-9def-0123456789ab", "kind": "monster", "player_id": null, "monster_kind": "thornback_boar", "level": 12, "hp": 260, "max_hp": 260, "gauge": 0.0, "statuses": ["pack:minion"]}]}}
```

---

### `battle.party_joined` (S2C)

A second (or later) party merged into an already-active battle by touching the same enemy — the raid-merge mechanic.

**Source:** GDD.md §5 (the Expandable Party); CANON.md D5 (merge caps), §B (joining party inserted at gauge 0; enemy stats do not rescale mid-fight).
**Direction:** S2C — broadcast to every combatant already in the battle **and** to the joining party (the joiners receive `battle.started` for this battle immediately before it, carrying full state; existing combatants receive only this delta).

**Server behavior**

- Merge trigger is server-detected touch, like battle start. Merging combines **battles**, not MazeInstances (CANON.md D13) — each party keeps its own instance, backpacks, and run levels.
- Joining combatants are inserted at `gauge: 0.0` (structural).
- It is also sent, to the whole audience, when one more hero joins a party already in the fight (`DG-126`). `joining_allies` is then that hero alone, and a client whose own `player_id` it carries has them to command.
- Cap: a standard/elite battle holds at most 2 instances (8 combatants); a Gatekeeper battle at most 4 instances (16) **[TUNABLE]**. A touch that would exceed the cap does **not** merge: the toucher is nudged back via `movement.position_correction` and no battle message is sent.

**Payload**

| Field | Type | Required | Nullable | Default | Description |
|-------|------|----------|----------|---------|-------------|
| battle_id | string (uuid) | Yes | No | — | The battle joined. |
| joining_instance_id | string (uuid) | Yes | No | — | MazeInstance of the joining party. |
| joining_allies | array of Combatant (1–4 items) | Yes | No | — | The new player-side combatants, gauges at 0.0. |
| grown_enemies | array of Combatant | No | No | absent | Enemies whose health grew because this party joined, as they now stand: a delve boss (`[worldgen] delve_coop_boss_hp_per_player`, once per player). |

**Example**

```json
{"type": "battle.party_joined", "seq": 4102, "ts": 1783728112000, "payload": {"battle_id": "0197a600-0001-7abc-9def-0123456789ab", "joining_instance_id": "0197a5f0-9999-7abc-9def-0123456789ab", "joining_allies": [{"combatant_id": "0197a600-00cc-7abc-9def-0123456789ab", "kind": "player", "player_id": "0197a2f0-33cc-7ddd-9eee-0f1a2b3c4d5e", "monster_kind": null, "level": 15, "hp": 402, "max_hp": 402, "gauge": 0.0, "statuses": []}]}}
```

---

### `battle.hold` (C2S)

The player is reading the battle explainer: stop their fight, or let it go on.

| Field | Type | Required | Nullable | Default | Description |
|-------|------|----------|----------|---------|-------------|
| hold | boolean | Yes | No | — | `true` stops the fight; `false` lets it go on. |

**Server behavior** — honoured only for a fight with one player in it, on the first delve or a guided dive, and for three minutes at most. The fight does not advance while held: no gauge fills and nothing acts. Sent outside a fight on the first delve, it means the opening briefing is being read: no pack sees or touches the player until they let go or take a step. No ack.

---

### `battle.submit_action` (C2S)

Submits the acting player's chosen action once their gauge is full.

**Source:** GDD.md §5 (ATB combat); CANON.md §B (ATB combat: gauge, timeout, flee), D11 (clients submit intents only).
**Direction:** C2S — legal only between a `battle.turn_ready` for the sender's combatant and the resolution of that turn.
**Idempotency:** Idempotent-by-rejection — `action_id` is a client-generated UUID unique per submission; resubmitting an `action_id` already accepted for this battle is rejected with `duplicate_action` and does not execute twice. A retry after a dropped connection should reuse the same `action_id`: if the original was accepted the retry safely fails.

**Payload**

| Field | Type | Required | Nullable | Default | Description |
|-------|------|----------|----------|---------|-------------|
| battle_id | string (uuid) | Yes | No | — | The battle being acted in. |
| action_id | string (uuid) | Yes | No | — | Client-generated idempotency key for this submission. |
| action | string (enum: `attack`, `skill`, `item`, `defend`, `flee`) | Yes | No | — | The chosen action. Determines which of the following fields are required. |
| skill_kind | string | No | Yes | null | Content-table skill identifier. Required when `action` is `skill`; must be `null` otherwise. |
| item_id | string (uuid) | No | Yes | null | Backpack item instance to consume. Required when `action` is `item`; must be `null` otherwise. |
| target_ids | array of string (uuid) | No | Yes | null | Target combatant ids. Required for `attack`, single-target `skill`s, and targeted `item`s; must be `null` for `defend` and `flee`. Multi-target skills list every target. |

**Server validation** (checked in order; first failure wins)

1. Not authenticated → `unauthorized`.
2. Unknown `battle_id`, or sender has no combatant in it → `not_found`.
3. Duplicate `action_id` → `duplicate_action`.
4. Sender's combatant gauge not full, or an action already accepted this turn → `invalid_state` ("Actor gauge is not full." / "Action already submitted for this turn.").
5. `action`/field mismatch (e.g. `item` without `item_id`) → `validation_error`.
6. `action: "flee"` in a Gatekeeper battle → `invalid_state` ("There is no escape from this one!").
7. `item_id` not in the sender's backpack, or not usable in battle → `not_found` / `validation_error`.
8. Any `target_ids` entry not a living combatant in this battle → `not_found`. (A target that dies between submission and resolution is retargeted by server rule to the next living enemy, not rejected.)

**Results in** — acceptance is signalled by the resulting `battle.action_resolved` broadcast (carrying this `action_id`); there is no separate ack. `flee` resolves as a party-wide roll: success = base 60% − 10% per tier (`tier(d) = floor(d/100)`) the encounter is above the party's level tier, floor 5% **[TUNABLE]** — on success the sender's whole party leaves via `battle.participant_left` (and `battle.ended` with `outcome: "fled"` if no allies remain); on failure the turn is consumed and `battle.action_resolved` reports `flee_success: false`. `item` actions consume the item atomically with resolution (`run.backpack_update`).

**Example**

```json
{"type": "battle.submit_action", "seq": 310, "ts": 1783728115000, "payload": {"battle_id": "0197a600-0001-7abc-9def-0123456789ab", "action_id": "0197a601-1234-7abc-9def-0123456789ab", "action": "attack", "skill_kind": null, "item_id": null, "target_ids": ["0197a600-00bb-7abc-9def-0123456789ab"]}}
```

---

### `battle.turn_ready` (S2C)

A combatant's gauge reached 1.0; if it is a player, their 15 s action window opens.

**Source:** CANON.md §B (ATB tick 100 ms; turn timeout 15 s auto-defend).
**Direction:** S2C — broadcast to all battle participants whenever any combatant's gauge fills (player or monster; monster turns resolve server-side immediately after).

**Payload**

| Field | Type | Required | Nullable | Default | Description |
|-------|------|----------|----------|---------|-------------|
| battle_id | string (uuid) | Yes | No | — | The battle. |
| combatant_id | string (uuid) | Yes | No | — | Whose gauge filled. |
| timeout_at | integer (int64, u64) | Yes | Yes | — | Unix millis when the auto-defend timeout fires (now + 15 000 ms **[TUNABLE]**). `null` for monster combatants (monsters act without a window). |

**Example**

Sent again when an order is refused, and after a Psyker's free cast (which does not end its turn). After a free cast a `battle.gauge_update` with the new Focus comes first.

```json
{"type": "battle.turn_ready", "seq": 4210, "ts": 1783728114900, "payload": {"battle_id": "0197a600-0001-7abc-9def-0123456789ab", "combatant_id": "0197a600-00aa-7abc-9def-0123456789ab", "timeout_at": 1783728129900}}
```

---

### `battle.gauge_update` (S2C)

Authoritative gauge (and HP/status drift) sync for all combatants.

**Source:** CANON.md §B (gauge fill `speed_stat × rate_mult / gauge_fill_divisor` (5200 **[TUNABLE]**) per 100 ms tick; battle updates event-driven + 1 Hz keepalive).
**Direction:** S2C — broadcast to all battle participants at least once per second (keepalive), and immediately after any event that changes gauges non-linearly (action resolution, merge, status application). Clients interpolate gauge fill between updates using each combatant's known fill rate; this message corrects drift.

**Payload**

| Field | Type | Required | Nullable | Default | Description |
|-------|------|----------|----------|---------|-------------|
| battle_id | string (uuid) | Yes | No | — | The battle. |
| server_tick | integer (int64) | Yes | No | — | ATB tick number (100 ms cadence) this state was sampled at. Clients drop updates older than the newest received. |
| combatants | array of object | Yes | No | — | One entry per living-or-KO'd combatant. |
| combatants[].combatant_id | string (uuid) | Yes | No | — | The combatant. |
| combatants[].gauge | number (double, 0.0–1.0) | Yes | No | — | Authoritative gauge fill. |
| combatants[].hp | integer (int32, ≥ 0) | Yes | No | — | Authoritative current HP. |
| combatants[].statuses | array of string | Yes | No | — | Active status identifiers. |

**Example**

```json
{"type": "battle.gauge_update", "seq": 4220, "ts": 1783728116000, "payload": {"battle_id": "0197a600-0001-7abc-9def-0123456789ab", "server_tick": 160, "combatants": [{"combatant_id": "0197a600-00aa-7abc-9def-0123456789ab", "gauge": 0.12, "hp": 340, "statuses": []}, {"combatant_id": "0197a600-00bb-7abc-9def-0123456789ab", "gauge": 0.80, "hp": 331, "statuses": []}]}}
```

---

### `battle.boss_profiles` (S2C)

What each boss still standing does with every kind of damage, as a blow landing now would find it (`UX-49`).

**Direction:** S2C, only to a fighter or watcher whose own party has a Hunter. Sent when they come into the fight and again each time it changes, as when a boss changes stage or shape, learns a kind of damage, or has a resistance stripped. Never sent for a fight with no boss.

**Payload**

| Field | Type | Required | Nullable | Default | Description |
|-------|------|----------|----------|---------|-------------|
| battle_id | string (uuid) | Yes | No | — | The battle. |
| bosses | array of object | Yes | No | — | One entry per boss still standing. Replaces what was sent before. |
| bosses[].combatant_id | string (uuid) | Yes | No | — | The boss. |
| bosses[].weak | array of string | Yes | No | — | Damage types that hurt it more, worst first. |
| bosses[].resist | array of string | Yes | No | — | Damage types that hurt it less, least first. |
| bosses[].immune | array of string | Yes | No | — | Damage types that do nothing to it. |
| bosses[].heals | array of string | Yes | No | — | Damage types that heal it. |

**Example**

```json
{"type": "battle.boss_profiles", "seq": 4221, "ts": 1783728116000, "payload": {"battle_id": "0197a600-0001-7abc-9def-0123456789ab", "bosses": [{"combatant_id": "0197a600-00bb-7abc-9def-0123456789ab", "weak": ["WATER"], "resist": ["SLASH"], "immune": ["FIRE"], "heals": []}]}}
```

---

### `battle.action_resolved` (S2C)

The authoritative outcome of one resolved action — player-submitted, monster AI, or auto-defend.

**Source:** GDD.md §5; CANON.md D11 (server computes all outcomes), §B (turn timeout auto-defend; flee math).
**Direction:** S2C — broadcast to all battle participants, in resolution order (envelope `seq` order is the authoritative action order).

**Payload**

| Field | Type | Required | Nullable | Default | Description |
|-------|------|----------|----------|---------|-------------|
| battle_id | string (uuid) | Yes | No | — | The battle. |
| action_id | string (uuid) | Yes | Yes | — | The client-submitted idempotency key; `null` for monster actions and server-initiated auto-defends. |
| actor_id | string (uuid) | Yes | No | — | The acting combatant. Gauge resets to 0.0 on resolution. |
| action | string (enum: `attack`, `skill`, `item`, `defend`, `flee`) | Yes | No | — | The resolved action. |
| auto | boolean | Yes | No | — | `true` when the server acted for the player: 15 s turn timeout, or disconnect auto-defend. Always `action: "defend"` when `true`. |
| flee_success | boolean | Yes | Yes | — | For `flee` actions, whether the roll succeeded; `null` otherwise. Success is followed by `battle.participant_left` for the fleeing party. |
| ability | string | No | No | absent | The ability this was, by its key: a hero's from the shared registry (`trailblaze`), or a creature's own (`third_rail`). A Psyker names one only on the turn it is cast. Absent for anything else. |
| effects | array of object | Yes | No | — | Per-target results, empty for `defend` and failed `flee`. |
| effects[].target_id | string (uuid) | Yes | No | — | Affected combatant. |
| effects[].kind | string (enum: `damage`, `heal`, `status_applied`, `status_removed`, `ko`, `revive`) | Yes | No | — | Effect type. `ko` accompanies the HP-zeroing effect on the same target, or arrives alone, as the dying fighter's own auto `defend`, when a fade runs out (`combat-atb.md`, Fading). |
| effects[].amount | integer (int32, ≥ 0) | Yes | Yes | — | HP delta for `damage`/`heal`; `null` for status effects and `ko`. |
| effects[].status | string | Yes | Yes | — | Status identifier for `status_applied`/`status_removed`; `null` otherwise. |
| effects[].hp_after | integer (int32, ≥ 0) | Yes | No | — | Target's authoritative HP after the effect — clients render this, never client-side math. |

**Example — auto-defend on turn timeout**

```json
{"type": "battle.action_resolved", "seq": 4290, "ts": 1783728130000, "payload": {"battle_id": "0197a600-0001-7abc-9def-0123456789ab", "action_id": null, "actor_id": "0197a600-00aa-7abc-9def-0123456789ab", "action": "defend", "auto": true, "flee_success": null, "effects": []}}
```

**Example — attack**

```json
{"type": "battle.action_resolved", "seq": 4230, "ts": 1783728115120, "payload": {"battle_id": "0197a600-0001-7abc-9def-0123456789ab", "action_id": "0197a601-1234-7abc-9def-0123456789ab", "actor_id": "0197a600-00aa-7abc-9def-0123456789ab", "action": "attack", "auto": false, "flee_success": null, "effects": [{"target_id": "0197a600-00bb-7abc-9def-0123456789ab", "kind": "damage", "amount": 96, "status": null, "hp_after": 235}]}}
```

---

### `battle.room_pulse` (S2C)

A trapped room struck (DG-55, DG-59). No fighter acted and no gauge is reset. The rule is in `behaviors/combat-atb.md`, *Trapped rooms*.

**Direction:** S2C — broadcast to all battle participants and spectators, on the room's own beat.

**Payload**

| Field | Type | Required | Nullable | Default | Description |
|-------|------|----------|----------|---------|-------------|
| battle_id | string (uuid) | Yes | No | — | The battle. |
| room | string | Yes | No | — | The room's key in the shared registry, as in `battle.started`. |
| effects | array of object | Yes | No | — | Same shape as `battle.action_resolved.effects`. A body that absorbs the room's element gets a `heal`. |
| next_ms | integer | Yes | No | — | Milliseconds until it strikes again. |

**Example**

```json
{"type": "battle.room_pulse", "seq": 4301, "ts": 1783728133000, "payload": {"battle_id": "0197a600-0001-7abc-9def-0123456789ab", "room": "acid_mist", "effects": [{"target_id": "0197a600-00aa-7abc-9def-0123456789ab", "kind": "damage", "amount": 1, "status": null, "hp_after": 339}], "next_ms": 2000}}
```

---

### `battle.external_effect` (S2C)

An effect injected into the battle from the overworld — e.g. a bystander dropped a health potion onto a battling player's sprite.

**Source:** GDD.md §6 (real-time influence: drop a health potion on Player A's active battle sprite; server intercepts and instantly heals inside the ATB subscreen); CANON.md §S.
**Direction:** S2C — broadcast to all battle participants when a valid [`social.drop_item_on_player`](run-social.md#socialdrop_item_on_player-c2s) targets one of them. Applied immediately on receipt server-side; it does not consume the target's gauge or turn.

**Payload**

| Field | Type | Required | Nullable | Default | Description |
|-------|------|----------|----------|---------|-------------|
| battle_id | string (uuid) | Yes | No | — | The battle. |
| target_id | string (uuid) | Yes | No | — | The combatant who received the effect. |
| source_player_id | string (uuid) | Yes | No | — | The overworld player who dropped the item. Not a battle participant. |
| item_kind | string | Yes | No | — | The consumed item's content identifier (e.g. `health_potion`). |
| effects | array of object | Yes | No | — | Same shape as `battle.action_resolved.effects` (target_id, kind, amount, status, hp_after). |

**Example**

```json
{"type": "battle.external_effect", "seq": 4302, "ts": 1783728118000, "payload": {"battle_id": "0197a600-0001-7abc-9def-0123456789ab", "target_id": "0197a600-00aa-7abc-9def-0123456789ab", "source_player_id": "0197a2f0-33cc-7ddd-9eee-0f1a2b3c4d5e", "item_kind": "health_potion", "effects": [{"target_id": "0197a600-00aa-7abc-9def-0123456789ab", "kind": "heal", "amount": 120, "status": null, "hp_after": 340}]}}
```

---

### `battle.participant_left` (S2C)

One party's combatants left an ongoing battle (voluntary flee success, or disconnect forced flee) while the battle continues for others.

**Source:** GDD.md §5 (auto-flee on disconnect; walking away doesn't pause the fight); CANON.md §B (forced flee always succeeds — structural).
**Direction:** S2C — broadcast to remaining battle participants and to the leavers.

**Payload**

| Field | Type | Required | Nullable | Default | Description |
|-------|------|----------|----------|---------|-------------|
| battle_id | string (uuid) | Yes | No | — | The battle. |
| combatant_ids | array of string (uuid) (min 1 item) | Yes | No | — | The combatants who left (a whole party — flee is party-scoped). |
| reason | string (enum: `fled`, `forced_flee`) | Yes | No | — | `fled` = successful flee roll; `forced_flee` = disconnect rule in a standard encounter (grace expired). |

**Server behavior** — leavers' avatars return to control at their pre-battle overworld positions (a `movement.position_correction` follows for connected leavers; disconnected leavers go `sleeping` there via `world.presence_update`). If no player combatants remain, the battle ends silently server-side (monsters return to roaming; no `battle.ended` is sent to leavers beyond their own `outcome: "fled"` copy).

**Example**

```json
{"type": "battle.participant_left", "seq": 4400, "ts": 1783728140000, "payload": {"battle_id": "0197a600-0001-7abc-9def-0123456789ab", "combatant_ids": ["0197a600-00cc-7abc-9def-0123456789ab"], "reason": "forced_flee"}}
```

---

### `battle.ended` (S2C)

Terminal resolution of the battle for the recipient's party.

**Source:** GDD.md §2 (die → backpack/run-level wipe), §5; CANON.md §B (death & durability), §G (`Battle`, `GatekeeperBoss`), GDD.md §4 (Gatekeeper drops).
**Direction:** S2C — sent to every participant (each party receives its own party-scoped rewards view) when the battle reaches a terminal state: all enemies defeated (`victory`), all player combatants KO'd (`defeat`), or the recipient's party fled (`fled` — sent to the fleeing party alongside `battle.participant_left`).

**Payload**

| Field | Type | Required | Nullable | Default | Description |
|-------|------|----------|----------|---------|-------------|
| battle_id | string (uuid) | Yes | No | — | The battle. |
| outcome | string (enum: `victory`, `defeat`, `fled`) | Yes | No | — | Terminal result for the recipient's party. |
| xp_awards | array of object | Yes | No | — | Per-player XP and run-level gains (empty on `defeat`/`fled`). Fields: `player_id` string (uuid); `xp` integer (int64, ≥ 0); `run_level_after` integer (int32, ≥ 1). Run-level XP follows the fights-based `xp_to_next(L)` (CANON.md §B, [combat-atb.md](../../behaviors/combat-atb.md)); capped at `[runs] max_hero_level` = 255. |
| loot | array of ItemStack | Yes | No | — | Items added to the recipient's own backpack (loot rolls are server-side; per-player, not shared). Mirrored by a `run.backpack_update`. Empty on `defeat`/`fled`. |
| class_emblem_drops | array of object | Yes | No | — | Gatekeeper victories only, else empty. Fields: `player_id` string (uuid); `emblem_kind` string (e.g. `emblem_of_the_dragoon`). The account-level class unlock itself is a **persistent** mutation applied server-side and visible via the HTTP API — this field is a notification. |
| gatekeeper_cleared | boolean | Yes | No | — | `true` when a Gatekeeper victory sets the per-instance clear flag opening the chokepoint (CANON.md §B); the arena terrain change arrives via re-sent `world.chunk_load`. |
| gear_worn | GearWorn[] | No (default `[]`) | No | — | What the fight COST the recipient in gear durability (CANON.md §D6, GR-2): one entry per hero **of theirs** that fell. Present on **every** outcome — victory, defeat and flee — because the tax rides the fall, not the result. Empty when nobody went down. |

**GearWorn**

| Field | Type | Notes |
|---|---|---|
| hero_slot | integer | The party slot (0-based) that fell. |
| hero_name | string | That hero's name, so the report reads as a person rather than an index. |
| falls | integer | Times this hero went down in this fight; >1 when revived and killed again. |
| durability_lost | integer | Points taken off **each** insured piece the hero was wearing — not a total across the set. |
| ephemeral_burned | string[] | Names of the **ephemeral** pieces this hero was wearing, which burned with it. Additive (default `[]`); empty for a hero wearing none, which is most of them. Insured gear pays durability and can be repaired; ephemeral gear is simply gone, and it is the widest build in the game — so the loss is named piece by piece rather than counted, because "you lost some gear" does not tell a player which build just ended. |

**Server behavior on `defeat`** — each KO'd player's run ends as `died`: backpack and run level deleted; blue-chest gear returned to the Hub at `max_durability × 0.9` (round down, floor 0; gear at 0 is unequippable until repaired) — a persistent server-side mutation (CANON.md §B, D6). A [`run.member_result`](run-social.md#runmember_result-s2c) with `result: "died"` follows immediately.

**Example — victory**

```json
{"type": "battle.ended", "seq": 4500, "ts": 1783728150000, "payload": {"battle_id": "0197a600-0001-7abc-9def-0123456789ab", "outcome": "victory", "xp_awards": [{"player_id": "0197a2f0-11aa-7bbb-8ccc-0d1e2f3a4b5c", "xp": 420, "run_level_after": 13}], "loot": [{"item_id": "0197a602-8888-7abc-9def-0123456789ab", "item_kind": "iron_ore", "quantity": 3, "insurance": null}], "class_emblem_drops": [], "gatekeeper_cleared": false, "gear_worn": [{"hero_slot": 2, "hero_name": "Kestrel", "falls": 1, "durability_lost": 30, "ephemeral_burned": ["Legendary Ashfall Warblade of Fury"]}]}}
```

---

## Disconnect handling in battle

Applied when a battling player's 10 s grace window expires (CANON.md §B; GDD.md §5). Situational, keyed on `encounter_class`:

| encounter_class | Rule | Wire effect |
|-----------------|------|-------------|
| `standard` | **Forced flee** — the disconnected player's party is force-fled; always succeeds (structural), no roll, no flee-chance math. | `battle.participant_left` (`reason: "forced_flee"`) to remaining combatants; if the whole battle was that one party, the battle simply ends for the monsters. Disconnected avatars then sleep at their pre-battle positions (`world.presence_update`). Connected party members of the disconnected player are force-fled with the party. |
| `elite`, `gatekeeper` | **Auto-defend** — no forced flee (protects boss-attempt progression). Each disconnected combatant automatically resolves `defend` (`battle.action_resolved` with `auto: true`) every time its gauge fills, until the battle ends or the player reconnects and resumes control. | Repeated auto `battle.action_resolved`; no participant departure. On reconnect within the same battle, the player resumes from the next `battle.turn_ready`. |

The 15 s turn-timeout auto-defend is independent of disconnects: a **connected** player who simply doesn't act also auto-defends when `timeout_at` passes.

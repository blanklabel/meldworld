# HTTP API: guilds

Rules: [guilds.md](../../behaviors/guilds.md). Types: `meld_proto::guilds`. All need a session token.
A refusal is `409 conflict` with the reason in `error.message`, in words for the player.

| Method | Path | Body | Answer |
|---|---|---|---|
| GET | `/v1/guilds` | | `guilds` (id, name, tag, motto, joining, members, leader; the largest first, at most 100), `founding_cost`, `max_members` |
| POST | `/v1/guilds` | `name`, `tag` | `201` with the new `id` |
| POST | `/v1/guilds/:id/act` | an act, below | `204` |

An act is one object, told apart by `do`:

| `do` | With | Who |
|---|---|---|
| `join` | | anybody without a guild: joins, asks to, or accepts an invitation |
| `leave` | | a member; or withdraws a request, or turns an invitation down |
| `invite` | `username` | member and up |
| `admit` | `username` | officer and up |
| `remove` | `username` | officer and up: puts a member out, turns a request down, or takes an invitation back |
| `set_rank` | `username`, `rank` | officer and up |
| `hand_over` | `username` | leader |
| `motto` | `text` | officer and up |
| `joining` | `how`: `open`, `ask` or `closed` | leader |
| `disband` | | leader |

Everybody an act touches who is online is sent `guild.state`.

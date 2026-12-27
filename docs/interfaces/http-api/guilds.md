# HTTP API: guilds

Rules: [guilds.md](../../behaviors/guilds.md). Types: `meld_proto::guilds`. All need a session token.
A refusal is `409 conflict` with the reason in `error.message`, in words for the player.

| Method | Path | Body | Answer |
|---|---|---|---|
| GET | `/v1/guilds` | | `guilds` (id, name, tag, flag, motto, joining, members, max_members, level, leader; the most renowned first, at most 100), `founding_cost`, `max_members` (of a new guild) |
| POST | `/v1/guilds` | `name`, `tag` | `201` with the new `id` |
| POST | `/v1/guilds/:id/act` | an act, below | `204` |
| GET | `/v1/guilds/:id/vault` | | what the guild holds, below; members only |
| POST | `/v1/guilds/:id/vault` | a move, below | `204` |
| GET | `/v1/guilds/:id/vault/ledger` | `?before=` a line's `id` | up to 50 lines, the newest first; members only |
| POST | `/v1/guilds/:id/bounties` | a deal, below | `204` |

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
| `flag` | `flag` | officer and up |
| `joining` | `how`: `open`, `ask` or `closed` | leader |
| `disband` | | leader |

Everybody an act touches who is online is sent `guild.state`.

A flag is six lower-case letters, `a` for the first choice on a list: shape, pattern, cloth, second
cloth, emblem and the emblem's color, from the lists in `meld_proto::flags`. A letter past the end of
its list is refused with `422`. The same six letters are `flag` on `guild.state` and `chat.line`, and
`player_flag` on a player's row in `world.snapshot`.

`growth` on `guild.state` is `level`, `renown` (earned since that level began), `needs` (what the next
level takes in all; absent at the top), `max_members` and `places`. Each of its `members` has
`renown`, what they have earned the guild since joining.

## Storage

`GET .../vault` answers `chits`, `items` (`[kind, count]` pairs), `gear` (as `GET /v1/vault/gear`
gives it), `places` (how many there are in all), `left` (`chits` and `items` the caller may still
take today; absent for a leader) and `log` (the ledger's newest lines).

A move is `way` (`put` or `take`) and the goods, told apart by `what`:

| `what` | With |
|---|---|
| `chits` | `amount` |
| `item` | `kind`, `amount` |
| `gear` | `id` |

A line of the ledger is `id`, `who`, `way`, `kind` (`chits`, `gear` or an item's kind),
`name` (a piece of gear only), `amount`, `chits_after`, `at` (milliseconds) and `bounty` (only when
it moved for a bounty: the chits paid for bringing it, or 0 for chits set aside or given back).

## Bounties

A deal is one object, told apart by `do`:

| `do` | With | Who |
|---|---|---|
| `post` | `kind` (a material), `amount`, `pay` (chits for each) | officer and up |
| `bring` | `id`, `amount` | any member |
| `end` | `id` | officer and up |

Those standing are `bounties` on `guild.state`: `id`, `by`, `kind`, `amount`, `brought`, `pay` and
`ends_at` (milliseconds). Everybody in the guild who is online is sent it after each deal.

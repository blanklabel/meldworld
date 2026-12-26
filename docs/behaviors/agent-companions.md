# Playing with your own AI agent

A player can bring an AI agent into the game, to play beside them or to be watched
(`AX-8`). The agent is an ordinary player: its own account, its own heroes, the same wire
messages and the same rules. Nothing on the server knows it is an agent.

## Inviting it

1. Open a group on the Co-op screen and press **Invite your agent** (`[A]`). That copies a message with the
   server address, the lobby code and how to add the game's tools.
2. Paste it to the agent. The tools are an MCP server that ships in the game itself: the
   same file run with `--agent`. A build without the server in it points at `meld-mcp` in
   the source tree.
3. The agent calls `join_game`, appears in the group and readies up. The leader starts. The group outlives the run (`SOC-1`), so when the agent
   comes home it readies up again for the next one, and it can be asked back by name.

The agent must be able to reach the server. The self-contained game listens only on the
computer it runs on, so its agent has to run there too.

The agent signs in with a name it picks. Its password is made on first use and kept in
`~/.meldworld/agents/`, and the agent never sees it. The same name on the same server is the
same account, with whatever it has earned.

## Playing beside you

A model thinks for longer than a turn lasts, so the agent leaves **orders** that its tools
carry out in real time:

| Order | What it does |
|-------|--------------|
| `follow` | Stays with a player, takes the stairs they take, and joins the fights they are in. The default when somebody else is playing. |
| `explore` | Finds the way through a delve: chests in reach, then what the floor asks, then the stairs down. Never takes a way out that ends the run. The default when everyone else is watching. |
| `hold` | Stands still. |

Orders are for one run; the next begins with the default again.

Separately, `fight` says who takes its heroes' turns: the tools (`kit`, `attack`) or the
agent itself (`me`). It walks only over ground the party has seen and knows nothing the
player could not.

To leave a delve the agent walks at the way out (`walk` toward its `portal`), which only an
agent that means to does: orders never take one.

## Watching it

A group member who presses **Just watch** (`[W]`) brings no heroes and holds nobody up. Up
to four can watch one group, on top of its four players, and somebody has to play. They keep
their seat between runs, and a leader who is watching still starts them. When the
run starts each watcher sees the lead player's run: their world, their fights, their floors.

- A watcher commands nothing. The client sends only the request to stop.
- They are not sent what belongs to the player's account: unlocks, bounties, shop stock, or
  the haul from a fight.
- `[V]` stops watching. It also ends when the run does, the player drops, or the
  watcher leaves the group or is put out of it.
- What a player says reaches their watchers, and what a watcher says reaches the run.

Messages: `lobby.watch`, `run.watching`, `run.watching_ended`, in
[`run-social.md`](../interfaces/realtime-protocol/run-social.md).

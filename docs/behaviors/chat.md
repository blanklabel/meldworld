# Chat

Players can write to each other in town, on the Co-op screen, in a delve and in a fight (`SOC-4`).
Chat carries no authority: nothing in the game reads a line.

- **Who hears it.** A line goes to one of:
  - **Group**: the sender's co-op group, wherever its members are.
  - **Guild**: the sender's [guild](guilds.md), wherever its members are.
  - **Nearby** (`party` on the wire): everybody in the same delve, or everybody in town. Somebody
    watching a run is where the player they watch is.
  - **Everyone**: every player who is online.
  - **Whisper**: one online player, by name. Both ends see whom it was for.
- **The server says who and when.** The sender hears their own line back, so every transcript is the
  server's, in its order. A line that cannot be sent is answered with the reason.
- **A line is at most 400 characters**, and control characters are dropped.
- **Flooding is stopped.** One player may send `[chat] lines_per_window` lines in `window_ms`, across
  all channels, and ask `asks_per_window` things of a group (or block that many) in the same stretch.
- **Blocking.** A player hears nothing on any channel from somebody they have blocked, and cannot be
  invited to a group by them. The one blocked is not told: their
  invitation looks as if it was sent. A name may be typed in any case. Blocks are kept with the account and can be
  undone, and work whether or not the other player is online.
- **Nothing is kept.** What was said before a player connected is not sent to them.
- **Typing takes the keyboard.** While the chat box is open no key does anything else, and the fight or
  the floor goes on. That holds if the run ends mid-word: the box stays until it is sent or closed.

# Guilds

A guild is a lasting company of players with a name, a tag and ranks (`SOC-2`). It outlives every
session: it is kept in the database and changed over HTTP, and the running game tells its members.
It gives no advantage in a fight.

- **The Charterhouse** in the Last City is where all of it is done: read about every guild, join one,
  start one, and run your own.
- **Starting one** costs `[guild] founding_cost` chits from the Vault. The name (3 to 24 letters,
  digits and spaces) and the tag (2 to 5 letters and digits) must each be unlike any other guild's,
  whatever their case. The money, the name and the tag go together or not at all.
- **One guild to a player.** Joining one withdraws every other request and invitation.
- **How people get in** is the leader's choice:
  - *Anyone can join*.
  - *Ask to join* (how a guild starts): an officer or the leader says yes.
  - *By invitation* only.

  An invitation works in all three and is answered by whoever got it, online or not. Everybody joins
  as a recruit. A guild holds `[guild] max_members`.
- **Ranks**, each able to do what the ones after it can:

  | Rank | May |
  |---|---|
  | Leader | choose how people join, hand the guild over, end it |
  | Officer | let people in, put out, promote and demote whoever ranks below, write the motto |
  | Member | invite |
  | Recruit | leave |

  Nobody acts on somebody of their own rank or above, and nobody gives a rank as high as their own.
- **There is always one leader.** A leader hands the guild to somebody before leaving, or ends it.
  When the last member leaves, the guild is over and its name and tag are free.
- **Members see each other**: who is in town, on a run or offline, as it changes.
- **Guild chat** reaches every member who is online. The tag stands before a member's name on every
  channel. An invitation from a player you have blocked is not shown.

Still to come: a shared vault, flags, and what a guild earns.

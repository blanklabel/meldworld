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
  as a recruit. How many a guild holds depends on its level.
- **Ranks**, each able to do what the ones after it can:

  | Rank | May |
  |---|---|
  | Leader | choose how people join, hand the guild over, end it, take from storage without limit |
  | Officer | let people in, put out, promote and demote whoever ranks below, write the motto, change the flag, take more a day |
  | Member | invite, take from storage |
  | Recruit | put into storage, leave |

  Nobody acts on somebody of their own rank or above, and nobody gives a rank as high as their own.
- **There is always one leader.** A leader hands the guild to somebody before leaving, or ends it.
  When the last member leaves, the guild is over and its name and tag are free.
- **Members see each other**: who is in town, on a run or offline, as it changes.
- **Guild chat** reaches every member who is online. The tag stands before a member's name on every
  channel. An invitation from a player you have blocked is not shown.


## Flag

Every guild has a flag from the moment it starts, and an officer or the leader may change it at the
Charterhouse whenever they like.

- **It is chosen, never uploaded**: a shape, a pattern, two cloths, an emblem and the emblem's color,
  each from a fixed list (`meld_proto::flags`). There is nothing to check for a bad picture.
- **It is seen** beside the guild's name in the Charterhouse, beside what its members say, and beside
  their names on a run.
- The lists may grow at their ends. They are never put in another order, or flags would change.

## Levels

A guild has a level (`SOC-6`), raised by the renown its members earn on runs. A higher level gives
room, and nothing that helps in a fight.

- **What earns renown** (`[guild] renown_*`): beating a delve floor, more the deeper it is; getting
  home from a delve, for the deepest floor beaten; beating a boss, in a dungeon or out in the world; and getting home from the Shifting
  Lands, for each 100 m reached. Members who do it together each earn it.
- **It counts at once** and stays, whatever becomes of the run. Only getting home needs getting home.
- **Going from level `n` to the next takes `n` x `level_step`**, up to `max_level`.
- **Each level gives room** for `members_per_level` more members and `places_per_level` more things in
  storage.
- **The guild's page shows what each member has earned it.** Somebody who leaves takes nothing away
  from the guild, and starts from nothing if they come back.
- **The Vanguard Wall ranks guilds by what they earned this season**
  ([endgame-seasons.md](endgame-seasons.md#guilds-this-season-soc-7)).
- **Members online are told** when the guild goes up a level. All guilds are listed with the most
  renowned first.

## Storage

A guild owns chits, items and gear together, kept in the Charterhouse.

- **Putting in and taking out** moves things between a member's own Vault and the guild's, with no
  tax. Both sides and the ledger's line change together or not at all.
- **Anybody can put in. A recruit cannot take out.** An officer and a member may each take so many
  chits and so many things a day (`[guild] officer_*_per_day`, `member_*_per_day`; a day turns at
  midnight UTC); a leader has no limit. A piece of gear counts as one thing. Putting something back
  does not buy more, and nor does leaving and joining again.
- **There is room for `[guild] storage_places`**, and more with each level: each kind of item takes one place however many
  there are, and each piece of gear takes one. Chits take none.
- **Gear changes hands whole**, with its wear, and stays for the class it was made for. A piece a
  hero wears must come off first. Starting gear and ephemeral gear cannot be given.
- **The ledger** says who moved what and when. Every member can read all of it, and nothing in it is
  ever changed.
- **A guild that holds anything cannot end**, whether by its leader ending it or its last member
  leaving. Nor can one with a bounty up.

## Bounties

A guild can pay its members for materials (`SOC-9`).

- **An officer or the leader posts one**: a material, how many, and chits for each. All the chits it
  could pay are set aside from the guild's storage at once, so it can always pay.
- **Posting counts as taking those chits out**, against what the poster's rank may take that day.
- **Any member can bring some or all of it**, recruits too, from their own Vault. They are paid for
  exactly what they bring, there and then, and it goes into the guild's storage. Several members can
  fill one between them. It is refused when storage has no place for it.
- **It ends** when it is filled, when an officer or the leader ends it, or after `[guild] bounty_days`.
  The chits nobody earned go back into storage. One that has run out pays nobody, and its chits go
  back the next time anybody looks.
- **A guild can have `[guild] bounties_at_once` up.**
- **Members online are told** when one goes up, and members who log in are told if any are up.
- **The ledger** has a line for the chits set aside, for each thing brought and what was paid for it,
  and for chits given back.
- Bringing things earns the guild no renown.

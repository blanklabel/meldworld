# Delves

Dungeon mode: floors, elites, the garden, the Underfold, the Still Point, secrets and bosses in stages. Part of the notes indexed in [`AGENTS.md`](../../AGENTS.md).

## Rules from play

**DELVE RULES FROM PLAY** (`DG-112` to `DG-117`, `DG-122`, `behaviors/dungeons.md`): every floor with a pack has
an elite; chests come red and blue as they do in the open world; stairs between floors only go down; a
boss leaves gear every time and goes on striking through its own moves; a fading creature creeps along
the bar and may only do what hurts nobody; and a pack does not see behind itself until it is after
somebody, which is the only way to surprise one.

**AN ELITE WEARS WHAT IT IS** (`DG-202`, [`elites.rs`](../../client/crates/meld-client/src/elites.rs)): its twist
(Swift, Brutal, ...) picks its colors, and the element its kind fights with goes round it and lights the floor.
Regenerating, Burning and Poisonous do something in the fight (`DG-206`, `meld_battle::kindled`), and only a
dungeon's elites have them. A new twist goes in `meld_proto::elites::TWISTS` and needs colors and an effect; a
new creature that burns, poisons, freezes or shocks goes in `element_of`.
`MELD_BATTLE=elite:Swift+dune_wyrm,+sporeling` shows up to three, and `MELD_DELVE_FLOOR=d<N>:elite` starts beside a
floor's own.

## The Sunken Garden and who joins

**NOBODY DIES IN THE SUNKEN GARDEN BEFORE ITS LAST FIGHT** (`DG-180`, `meld_battle::guardian`): Tansy stands a
party up again, in a fight or on a trap, and says what it did wrong (`what_went_wrong.rs`). A finished
garden can be played again as a new account has it (`DG-181`, `run.enter_maze { replay }`); anything a
delve saves about the account's heroes or their gear goes through `WorldActor::write_for`, which
keeps a replay's to itself.

**A slot can bring somebody with it, in the middle of the dive** (`unlocks::JOINERS`,
`game/joiners.rs`, `joining.rs`). In the garden each of the three is met in the middle of something
instead (`DG-126`, a floor's `meet`): a Resonant runs into floor 3's boss fight, a Hunter is already
fighting floor 4's elite, a Shifter stops the party at a trap on floor 5. Anything kept per hero has to grow in
`WorldActor::take_seat`, and a new list of them that does not is a hero with no health, no row or no
pouch.

## Stored gear

**IN A DELVE, STORED GEAR STAYS IN THE VAULT** (`DG-152`, `meld_api::Carried`). A party has what it came
down wearing; the Vault clerk on a shop floor puts things in and takes them out for a fee by their worth.
Any new way to equip Vault gear must ask `Carried::left_behind`, or it is a way round the fee.

## The inn and the way home

**A NIGHT AT THE INN AND THE WAY HOME ARE BOTH THE SERVER'S WORD** (`DG-161`, `DG-162`). `slept` on
`run.shop_stock` is what puts the party to bed ([`inn.rs`](../../client/crates/meld-client/src/inn.rs)), and a
delve's exit asks through the same `world.stair_ask` its stairs do (`home`), only to a client that asked
to be asked.

## The Underfold and below

**BEATING OMETUS BEATS THE GAME** (`DG-84`, CANON D28). Under the Underfold's tenth floor the same
run can go on down The Still Point: Termina, Nestiph, Slake, Ometus, with a way home after each.
Above it, the only ways home are at the shops (`DG-138`): never put an exit on another floor.
`bosses::MAJOR` is the order, `Trigger::BossBeaten { boss }` is how anything asks who beat which,
and `ending.rs` is what the client shows. Tune those floors by playing them (`delve_sim`), since a
party gets there hurt and at whatever level ten floors left it.

**CONDITIONS MAKE THE UNDERFOLD HARDER, AND ONLY BEATING IT OPENS THEM** (`DC-1`, CANON D30,
`meld_proto::delve_conditions`). They stack in one order, so a run carries a number of them
(`WorldActor::conditions`) and the player sets it on a slider (`conditions.rs`). The next opens only
by beating floor 10 with exactly the ones before it on. One whose `built` is false changes nothing
yet and counts for nothing: set it when the condition does what it says. All of it is **off**
(`[worldgen] delve_conditions_on`), and off means no player can tell it is there.

**THE ALL-FATHER IS A SECRET, AND NOTHING MAY GIVE HIM AWAY** (`DG-87`, CANON D29). The way down to
him is a crack one small slime opens if it is followed, on one of the Underfold's floors 7 to 9. The
server says nothing of the crack until then, and what he leaves is hidden from every list
(`Unlock::is_secret`). His shapes are a `Form` (`forms.rs`, `form:` on the wire), drawn from PixelLab
art that `client/scripts/pour_allfather.py` fits to the game and pours out of his heap.
`MELD_WORDS=allfather[2]+giant|beast|heads` shows them, and `MELD_DELVE_FLOOR=stray|aside` goes there
(with `MELD_FOLLOW=1` autoplay follows the slime down).

## Bosses in stages

**A BOSS'S FIGHT CAN HAVE STAGES** (`DG-197`, `trials::STAGES`, `meld_battle::stages`,
`changing.rs`). Each has its own moves, look, weaknesses and abilities, and the boss keeps attacking
and casting through all of them. Every boss with moves does (`DG-217`, owner's rule): its bar fills `[boss_trials]
acts_quicker` as fast and its own blows do `acts_softer`, and `a_boss_attacks_and_casts_around_its_moves`
holds how often. A power that asks whether a boss is striking asks `strikes`, since a wind-up lands with
nobody acting. The Briar Lord met again on the Underfold's floors 4 and 6 is
`briarlord_returned`, never `briarlord`: the Sunken Garden's fight must not change (owner's rule), and
`the_garden_fight_move_for_move` prints a number that moves if it did. His later looks are drawn by
`make_briarlord_looks.py`; `MELD_BATTLE=1 MELD_WORDS=briarlord_returned[2|3|4][+showing|+change]` shows them.
The Weeping Colossus (`DG-207`, `sorrow.rs`, `storm.rs`) is `weepingcolossus[2|3]`, and `+dry` stops the rain
that mends it (`downpour.rs`).
The Ashen Leviathan (`DG-198`) is drawn cold by `make_worm.py`, with a map of its rings under `maps/`, and
the client lights and breaks them as the fight goes (`worm.rs`), so a new picture of it needs its map too.

Termina (`DG-220`) is drawn by `make_termina_looks.py`, with her Lamp, Piston and Boiler under `bosses/termina/`.
They are bodies like any other in the fight (`meld_battle::parts`) and `bolted.rs` lights, heats and darkens them.
`MELD_WORDS=termina[2|3|4]` shows her moves. To watch the real fight under autoplay use
`MELD_DELVE_FLOOR=d11:79,18`: with `d11:boss` autoplay walks away from her.

Nestiph (`DG-221`) is drawn by `make_nestiph_looks.py`, with what sprouts beside her under `bosses/nestiph/`
(`meld_battle::sprouts`, `sprouting.rs`). `MELD_WORDS=nestiph[2|3|4|5]` shows her moves.

Slake (`DG-222`) is drawn by `make_slake_looks.py`, with his dishes and the bill under `bosses/slake/`
(`meld_battle::table`, `dining.rs`). `MELD_WORDS=slake[2|3|4|5]` shows his moves. Velvetmaw is a boss of
her own as well, so a body of that name is not always his.

Ometus (`DG-223`) is drawn by `make_ometus_looks.py` (`meld_battle::hours`, `boss_words/hours.rs`), and
`brought_back.rs` stands the shades behind him. `MELD_WORDS=ometus[2|3|4|5|6|7]` shows his moves, 7 being his
first asked again. The clock over a hero and the gray image beside one are his floor's own (`echo_fx.rs`).

**A move nobody is left to answer is not answered.** Bodies and bills are cleared when a hero goes down, so a
rule that asks only whether anything is left lets auto-battle win by losing. Ask for one real answer too.

**A boss with an `idle` loop needs one for every look.** The loop outranks its still, so without it a boss
changes only while it strikes. `every_look_has_its_art` asks for them.

## The Rabbit Run

**THE RABBIT RUN IS ONE FLOOR THAT TURNS INTO ANOTHER** (`DG-200`, `meld_dungeon_run::rabbit`). A rabbit
gets away four times and the fifth catch is a boss (`hindmost`). The floor's look goes through
`looks::TURNS` and its tune through `music::RUNS` as it does, both on `DungeonSceneRes::turned`, so ask
`built_as()` what to draw and never `look`. `MELD_DELVE=rabbit_run MELD_DELVE_FLOOR=d1:lap<n>` starts
behind it after `n` escapes. The tune is ours, in the style of an old song that is still in copyright:
never put that song's own notes in.

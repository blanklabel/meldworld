# Boss stages: every boss does more than one thing

> **Status: proposal (DG-196).** Built so far: the Briar Lord (DG-197), the Weeping Colossus
> (DG-207), the Gloamhound (DG-209), Rustfang (DG-210), the Choirmother (DG-211), the Pyrewarden (DG-212), the Ashen Leviathan (DG-198), the Sepulcher (DG-213), the Hollow Bishop (DG-214), Ironmaw (DG-215), the Mire Drowned (DG-216, DG-218) and Termina (DG-220), whose rules are in [`dungeons.md`](../behaviors/dungeons.md). It sits on the trials in
> [`boss-trials.md`](boss-trials.md) and the themed wind-ups of DG-195. The parts for
> Nestiph, Slake and Ometus are first drafts for EB-3 to EB-5.

## Why

People like the boss moves and find the fights a slog. In simulated fights (`delve_sim`, 16 a boss,
a party that misses each move once and then knows it):

| Boss | Length | Moves it has | Times one comes up | Health left at the end |
|---|---|---|---|---|
| Gloamhound | 1:22 | 1, and only after half health | 1 or 2 | 78% |
| Rustfang, floor 2 | 1:49 | 1 | 4 | 70% |
| Choirmother | 1:52 | 1 | 6 | 78% |
| Pyrewarden | 2:37 | 1 | 6 | 95% |
| Ashen Leviathan | 5:02 | 2 | 10 | 73% |
| Slake, best gear | 4:51 | 2 | 13 | 67% |

Once the move is worked out, nothing new is asked and nobody is in danger.

**As built**, before and after, 80 fights a row (`delve_sim::plan`: four parties at their floor's
levels and gear). *Learns* ignores each move the first time it meets it.
The rows before are from before DG-217 made every boss act 1.7 times as often; the rows in stages are from after it.

| Boss | | Answers | Learns | Ignores |
|---|---|---|---|---|
| Sepulcher, floor 6 | before | 80 won, 0:49 | 78 won, 1:00 | 54 won |
| | in stages | 79 won, 1:31 | 61 won, 2:41 | 0 won |
| Hollow Bishop, floor 6 | before | 80 won, 0:59 | 80 won, 1:02 | 51 won |
| | in stages | 80 won, 1:40 | 72 won, 1:51 | 8 won |
| Ironmaw, floor 8 | before | 80 won, 0:32 | 80 won, 0:42 | 71 won |
| | in stages | 80 won, 1:01 | 53 won, 1:35 | 18 won |
| Mire Drowned, floor 8 | before | 76 of 77, 0:43 | 72 of 76, 0:39 | 69 of 75 |
| | in three | 75 of 77, 1:08 | 53 of 76, 1:36 | 15 of 75 |

## The shape of every fight

**Three stages**, but five for Nestiph and for Slake and seven for Ometus (Don, 2026-12-30). The first teaches the move. The second twists it. The third puts it together with
what the boss has been building.

**A boss is always building something.** Between moves it makes itself stronger, usually out of
minions, and the party decides what to do about it. What it has built is its **power**: 0 to 5, seen
on its body and never written down. Each step makes its abilities hit harder. Its plain attack is not
changed. Solving its move knocks the power out of it. Only the Briar Lord breaks this rule.

**Killing the minions is not always the answer**, or every boss would be the same fight:

| What to do about them | Bosses |
|---|---|
| Kill them, soon | Gloamhound |
| Keep them quiet; they cannot be killed | Choirmother |
| Choose: leave them helping it, or wake them and fight them | Hollow Bishop |
| Kill few, because each one dead makes it worse | Mire Drowned |
| Strike what holds them up and not them | Sepulcher, Nestiph |
| They are your own mistakes | Pyrewarden |
| Break the one whose job you fear most | Termina |
| Do not be tempted | Slake |
| There are none: he feeds on his own death | The Briar Lord |

**What you did earlier counts later.** Each last stage is easier or harder by how the party did
before it.

### Rules

1. A stage ends at about 75% and 45% of the boss's health (every fifth or seventh of it for the longer
   fights), **or once its move has come up twice**,
   whichever is first. So no move is seen in the same form more than twice before the last stage,
   where the boss takes its moves in turn.
2. A strong party may burn through a stage. Nothing stops a big blow at the line.
3. A new stage drops whatever the boss was winding up, changes the look of the room, and gives a
   breath of about three seconds.
4. A boss's minions are worth no experience or loot, and all fall with it.
5. The rules that stand: words act out the threat and never say what to do; auto-battle cannot solve
   a move; one hero alone, or four of any class, can; nothing asked of a hero who cannot act; a boss
   never shrinks for a short party.
6. **A boss keeps fighting through its own move** (Don, 2026-12-30): it strikes, casts and winds up as it
   always does while the move is open. Nothing stops it but the breath between stages. Every boss
   with moves fills its bar `[boss_trials] acts_quicker` as fast, keeps `opens_charged` of it as a move
   opens, and does `acts_softer` of its damage with each blow of its own, wind-ups among them. A missed
   move costs what it did.
7. Abilities that open at half health and at a tenth stay as they are. Stages are about moves.
8. No blow or minion can hold a boss still. No minion may hold a hero for more than two of that
   hero's turns.
9. **How long:** 1:15 to 2:00 on floors 2 and 4, 2 to 3 minutes on 6 and 8, 3 to 4 on floor 10 and
   for Termina, about 5 for Nestiph and Slake, 7 for Ometus. The six-minute rage has to wait for the longer
   ones. Shorter by solving it, never by less health alone.

## The Sunken Garden does not change

Both of its bosses stay exactly as they are (owner's rule for the Briar Lord, 2026-12-30). He is a new
player's first boss and has one move there. The Gloamhound there is the garden's test for a healer and
has none. The fights below are for The Underfold. A fight says which it is, and never goes by the
boss's name alone.

## The Briar Lord, met again

**Floor 4 or 6 of The Underfold** (Don, 2026-12-30), drawn with the Choirmother and the Pyrewarden, while
players still remember him from the garden. He does not stand there today. He looks and sounds just as he did in
the garden, and points just as he did. Then he changes.

**He gets stronger as he dies.** He builds nothing and has no minions: his power is the health he has
lost, one step for each fifth of it. It cannot be knocked out of him. Solving his move still leaves
him open, but every blow landed makes him worse, so a party mends itself before it pushes him on.

![His three looks, recolored from the art he has](images/briarlord-looks.png)

| | |
|---|---|
| **1. The gentleman** | *"The briarlord points at {hero}."* As in the garden: that hero guards. The second time, his finger moves to somebody else half way through, and whoever it rests on when it closes is the one who needed to guard. |
| **2. Iron** | *"Did you think that was skin?"* His hands turn to metal first, then all of him. Blades and arrows ring off; hammers and lightning bite. Now he uses **both hands: one points at a hero, the other beckons one.** Whoever is pointed at guards. Whoever is beckoned has to come and strike him, and takes it badly if they hide. Each one who gets it wrong has an iron rose grow at their feet. |
| **3. Bone** | *"There was never anybody in here."* The metal goes black and falls away from the bones. The hammers still bite and so does fire. He points at everybody, one after another, twice at anyone with a rose. Each guard throws the thorn back into him, and each one thrown back brings the next one sooner. |
| **Dying** | A boss struck down fights on until he has faded, and he is never stronger than now. The harder the blow that fells him, the shorter this is, so the party saves its biggest for it. |

- **The change is something you watch.** It runs over him in the three seconds between stages. Before that
  it is already showing: metal at the fingertips as the first stage ends, black in the cracks as the
  second does. So his body says how close he is to turning.
- **Alone**, both hands are for the same hero, one after the other: guard, then strike.
- **How it is made:** the two new looks are his own frames with the colors changed, all 136 of them, by a
  script like `make_creature_coats.py`. No new drawing. Trap to avoid: his death, glow and picture in
  the bestiary go by his name, and must follow the look he died in.

## Floor 2

### The Gloamhound

A shadow with red eyes. **Builds:** *the dark*. It calls a Shade every few turns, and the room is
darker for each one standing. Each is a step of power. Putting one down brings light back. Built in
DG-209.

| | |
|---|---|
| **1. It answers itself** | *"Something answers its howl."* As now, but from the start of the fight and not only after half health: put both Shades down. |
| **2. Which one?** | *"Three pairs of eyes."* It changes places with its Shades, and all look alike but for the eyes: only the real one's are red, and they blink. A blow on the wrong one is a blow at nothing, and it bites back. |
| **3. Last light** | *"The last light goes out."* Nothing can be seen but one hero, lit from behind: the one it is coming for. It bites into a guard and hangs there, seen and open to everybody. Each Shade still up is another bite. |

### Rustfang

A bear built out of armor plate. **Builds:** *plates*. Each one on it is a step of power and slows it
a little. With none it is quick and soft. Built in DG-210. It reaches three times in a move, not once
a turn, so that there is a rest to be caught out in between.

| | |
|---|---|
| **1. Shut** | As now: guard, then strike, until every plate is up at once. |
| **2. In pieces** | *"Its plates are all over the floor."* They have come off. Every turn it reaches for one. A blow while it reaches knocks the plate away; anybody who strikes at another time only makes it angrier, so blows have to be held for the reach. |
| **3. What it got back** | It shuts again, wearing only the plates it picked up. That is how many have to be lifted. A party that let it have none finds nothing to lift. |

## Floor 4

### The Choirmother

A nun with six arms, and a choir to conduct. **Builds:** *voices*. Three Choristers stand behind her.
Each one singing adds a step of power every few turns. They cannot be killed. A blow hushes one for
about ten seconds; a blow at everybody hushes all of them for three. Built in DG-211. One is with her
from the start and the other two come in with her second stage, and a small party's blows hush for
longer, or a hero alone could never quiet three of them at once.

| | |
|---|---|
| **1. She sings** | As now: her song takes a hero, and a friend's blow wakes them. One Chorister. |
| **2. A new voice** | *"Something sings through {hero}."* Three Choristers, and the hero she takes stands with them and sings for her: another voice until somebody wakes them. |
| **3. All together** | *"Breathe in."* She draws every voice into one great verse. It is as big as the number still singing when she lets go, so the party spreads its blows and leaves nobody singing. Voices she had saved up count too. |

### The Pyrewarden

A furnace in armor, blue fire on his fists and a red core. **Builds:** *cinders*. Every blow that feeds
his fire throws out a Cinder, a small burning thing that stands by him and warms the core. Each is a
step of power. A party that makes no mistakes never sees one. Built in DG-212.

| | |
|---|---|
| **1. He cloaks himself in fire** | As now: do not feed it, and guard once. |
| **2. He throws it off** | *"The fire wants somebody new."* It leaps to a hero, and he stands bare with his core open. Now everyone else should strike as hard as they can, while whoever is burning guards to pass it on. Their blow would hand it back to him. |
| **3. Both burn** | *"Fire knows fire."* He is cloaked again and so is one hero, and only that hero's blows do not feed him: fire puts out fire. The rest guard and keep them alive. |

## Floors 6 and 8

### The Sepulcher

A panther that walks among graves. **Builds:** *the dead*. It raises what the party killed on this
floor, as ghosts, each tied to a headstone. A ghost cannot be hurt. Its stone can.

| | |
|---|---|
| **1. A grave opens** | As now: it drags a hero down, and breaking the headstone frees them. |
| **2. Old friends** | *"You have met before."* Two or three ghosts of your own kills get up. Each stone standing is a step of power. Blows at a ghost pass through; break its stone and it goes. |
| **3. It goes to ground** | *"The graves are all empty."* It sinks and cannot be reached, then comes up out of one of the graves still standing, for a different hero each time. The earth over the right one stirs first. Stones broken earlier are places it cannot use: with one left, everybody knows where. |

### The Hollow Bishop

A dead priest with a lantern and a bowl. **Builds:** *prayer*. Three Penitents kneel round him. They do
nothing but pray, and each one kneeling is a step of power. Strike one and it stops praying, gets up
and fights.

| | |
|---|---|
| **1. The sermon** | As now: make no sound. |
| **2. The congregation** | *"He says kneel, and they kneel."* The Penitents come in. There is no right answer: leave them and his spells grow, or wake them and fight more of them. In a sermon, their blows wake nobody. |
| **3. The bowl** | *"He has come to collect."* He drinks whoever is still kneeling, one at a time, and each makes his next great spell bigger. Anyone on their feet he cannot drink. A hero who has been loud all fight is asked to kneel as well, and must guard to refuse. |

### Ironmaw

A lion with a mane of iron needles that everything sticks to. **Builds:** *metal*. It pulls a weapon or
a set of plates off a hero and wears it in its mane. Each is a step of power. That hero fights
bare-handed until it is shaken loose. Nothing sticks to a caster's hands or an Iron Hull's.

| | |
|---|---|
| **1. The jaws close** | As now: the held hero guards while the others strike. Each good blow also shakes something loose. |
| **2. North and south** | *"The needles all turn."* Two heroes are drawn toward each other. When they meet, one must be standing in a guard and the other must have just struck. Two guards bounce, two blows hurt them both. |
| **3. Everything it took** | *"The whole mane stands up."* It throws all of it at once: one spike for each thing in the mane, at the hero it came from. A guard catches it and gives it back. |

### The Weeping Colossus

A stone angel in chains that does not want to fight. **Builds:** *grief*. Each time a hero falls below
half health it weeps, and that is a step of power. Healing them again takes it away, and so
does answering its move. So this is the fight for a party that keeps itself well. Built in DG-207.

| | |
|---|---|
| **1. It folds in** | As now: guard while it is shut, strike when the light shows. |
| **2. Its chains** | *"I'm so lonely."* A chain joins two heroes. What one takes, both take. A guard by either covers both, and a heal reaches both. A blow by one pulls at it while the other stands in a guard; when both have pulled, it breaks. **It rains through all of this stage, and the rain slowly mends it**, harder for each hero it grieves for. Breaking the chain stops the rain until it throws another; fire or holy light stops it for a while. |
| **3. Under its wings** | *"Free me from my shame."* It folds round one hero. Nothing can hurt them in there, and only they can see what is wrong with it: one chain runs through its heart. When they break it the wings fall open, and the others need to have a blow ready. Left too long, it pulls the chain tight and mends. |

### The Mire Drowned

A skull with antlers in a rising bog. **Builds:** *the water*. It rises by itself, and everybody guarding
sends it down. Each step of it is a step of power.

| | |
|---|---|
| **1. The water rises** | As now: everybody guards. |
| **2. The drowned** | *"They were here first."* The Drowned climb out. Each takes hold of a hero and drains them into the mire. Killing one frees that hero, **and its body raises the water**. Kill the one that matters and guard for the rest. |
| **3. Under** | *"There is no floor."* The water closes over the party. Everyone's bar runs slow and there is a breath to last. The mire swims lower down, and only a hero who guards long enough to sink reaches it. How deep it starts is how high they let the water get. |

## Floor 10

### The Ashen Leviathan (DG-198)

**Rebuilt as a fiery worm** (Don, 2026-12-30). It is a stag of embers today, so this is new art as well as
a new fight. It is longer than the room: what stands in front of the party is the end that bites. Black
crust over a body of fire, and every ring of it glows brighter toward the mouth.

**Builds:** *heat*. Each ring that glows is a step of power, and they light from the tail up. Opening one
lets the heat out of it.

| | |
|---|---|
| **1. Its rings close** | As now, with rings for scales: strike the bare one. **Each ring opened stays cracked for the whole fight.** |
| **2. It goes under** | *"The floor is hot."* It dives, and nothing can reach it. The floor swells and glows under one hero, then under another, quicker each time; whoever it stops under guards, or is thrown. It comes up where it stopped, and lies there for as long as it takes to turn round. |
| **3. It draws breath** | *"The whole room leans toward it."* It rears up and breathes in, and the glow climbs ring by ring to its mouth. A blow at a cracked ring lets some out. When it reaches the mouth, everybody guards. A party that cracked many rings can empty it before it gets there. |

What it calls today, the ring to find and the breath to guard against, both stay in it.

## The Still Point

### Termina (EB-2)

**Builds:** *herself*. Three parts are bolted on in the first minute, and each gives her something: the
**Boiler** her fire, the **Piston** a second blow each turn, the **Lamp** her signals. Break one and she loses
what it did. The Cogwright walks out and puts it back unless struck off it.

| | |
|---|---|
| **1. Signals** | As now: whoever is lit guards. The Lamp does this, so breaking it buys a rest from it. |
| **2. Repairs** | *"The Cogwright climbs out of the works."* All three parts, and him mending. The party cannot keep all three down, and picks which it can live with. Skills used near her heat the Boiler, as on her floor, until it bursts over everybody. |
| **3. Cold start** | *"All stop."* She goes dark and still, and looks beaten. Then she starts to turn over. How much health she comes back with is the parts still on her. When she is up, one last train runs, with every signal lit twice. |

A Winder that got away on her floor starts the fight with a part already mended. Built in DG-220. A move
of hers answered takes every part off her.

### Nestiph (EB-3): five gimmicks

**Builds:** *growth*. Whatever dies near her sprouts: her Grubs, her pods, and a fallen hero too. Each body
in flower is a step of power. One blow at a body clears it. A hero who is raised takes their growth
with them.

| | |
|---|---|
| **1. Pods** | As now: all of them cut at once. |
| **2. Spores** | As now: they take a hero and turn them on their friends, until a friend's blow wakes them. |
| **3. The Vatmother** | *"She never lets anything go to waste."* While the Vatmother stands, everything killed gets up again. The party stops killing the small ones and goes for what raises them. |
| **4. The seed** | *"Something of mine, in {hero}."* It drinks every heal that hero is given, and bursts over everybody if it is fed enough. Leave them hurt and it withers. The healer has to do nothing, and everyone else has to keep that hero alive. |
| **5. She dies** | *"There. Was that so hard?"* She does fall. Then everything still lying there begins to flower, and she comes up out of it. How much of her comes back is how many bodies were left. A clean floor, and she stays down. |

Built in DG-221. Each of the first four has a stage of its own. The hero with the seed has to guard, or its
bites feed it too; otherwise a party with no healer would have nothing to do.

### Slake (EB-4): five gimmicks

**Builds:** *appetite*. Every indulgence is a step of power for him, and he remembers who had it.

| | |
|---|---|
| **1. His table** | As now: one blow a hero, a guard, then leave him be. |
| **2. Try this** | *"You must be starving."* Velvetmaw comes round and sets a dish before each hero: full health, or their class's strength filled, or the next blow doubled. It is just as good as it looks. To take it, a hero attacks it; to refuse, they guard. What is refused goes back to him, and he can be struck while he eats it. |
| **3. The chair** | As now, but it is drawn out for whoever has taken the most: that hero guards. |
| **4. Do as I do** | *"Do as I do."* He lifts a knife, a plate or a cup, and does it: strikes, guards or drinks. Any hero who then does the same is his for a turn, and it goes on the bill. Anything else is an answer. He does it three times, quicker each time. |
| **5. The bill** | *"Shall we settle up?"* He reads out what everybody had. He strikes each hero once for every dish they took, and has nothing to say to one who took none. |

A greedy party, from the three chests on his floor, starts with that already on the bill.

Built in DG-222, with the lines a little different. Copying him strikes a friend instead of losing a turn.
Everybody pays for one thing at the first bill unless they sent a dish back, or a party that never met the
dishes would owe nothing.

### Ometus (EB-5): seven gimmicks

**Builds:** *what he has seen*. As on his floor: whatever the party does most is worth less on him.

Three of the seven are the others', and three are what lives on his floor: the Echo teaches the
first, the Late One the fifth and the Undone the last. So a party that learned its way there
has met all of them but one.

| | |
|---|---|
| **1. This moment** | As now: no hero does the same thing twice running. |
| **2. Her signals** | *"Far off, her signals light again."* Termina's shade, and her first move, quicker. A shade solved leaves for good. One that beats the party stays, and is a step of power. |
| **3. Her garden** | *"Her garden comes up through the floor."* Nestiph's shade, the same way. |
| **4. His table** | *"His table is laid again."* Slake's shade, the same way. |
| **5. Already done** | *"I struck you a while ago."* All of his blows are swung now and land later. Hours run out round each hero they are for, several at once and at different speeds, and each wants a guard as it ends. |
| **6. The still point** | *"Again."* The hours round him light. Everything the party does while they are lit, he does back to them in the next round, in the same order. Strike while they are lit and be in a guard when it comes round. |
| **7. He has not fallen** | *"No."* The first time he falls, he has not. He stands where he stood when the sixth began, and nothing the party has spent comes back. The first move holds again too, so nobody may repeat themselves. The second time is the last. |

Built in DG-223. What he has seen of the party is still what he saw on his floor. A guard meets only one of
the blows he has already struck. In the seventh stage he asks the first move and the sixth in turn.

### The All-Father

No change. He already changes shape, learns from what gets home and has two moves. He is where
most of this comes from.

## A hero alone

Moves that name two heroes, or one hero and the others, change for a party with one hero able to act:

| Move | Alone |
|---|---|
| Gloamhound 3 | It has nobody else to come for, so it comes back to the same hero, and hangs longer. |
| Pyrewarden 2 | The fire has nobody to go to. A guard puts it out, and he stays bare. |
| Pyrewarden 3 | The lone hero is the one burning, so their blows are safe while it lasts. |
| Choirmother 2 | As now: a guard breaks the song. |
| Choirmother 3 | A hush lasts nearly twice as long, so three of the hero's turns quiet all three. |
| Ironmaw 2 | The hero is drawn to a needle in the floor, and guards as they reach it. |
| Sepulcher 3 | The earth stirs for longer, and one blow drives it back. |
| Weeping Colossus 2 | The chain joins the hero to the Colossus. Each blow struck out of a guard pulls at it, and one struck without a guard hurts the hero. |
| Weeping Colossus 3 | The hero strikes from inside and again as it opens. |

Four heroes of one class can answer everything too: nothing here asks for a kind of damage, only for
a blow, a guard, or neither. A Psyker's Focus counts as a blow where it is aimed, as in the trials.

## What has to be built

Most of it is pieces the game has.

| Piece | Have | New |
|---|---|---|
| Stages | Moves that open at half health | Three stages, and moving on after two |
| Power | | Steps on the boss, what adds and takes them, and how each boss wears them |
| Minions that help it | Bodies a move calls, the Sower's pods, Triplets, the Winder | Ones that stay between moves |
| A move that passes from hero to hero | Termina's signals | The Pyrewarden's fire, the Briar Lord's finger |
| A boss that changes its look and what hurts it | The All-Father's shapes | The Briar Lord's recolored frames, showing through before he turns |
| Two versions of one boss | | The garden's Briar Lord and Gloamhound, unchanged |
| Two heroes tied together | | Ironmaw, the Colossus |
| Something carried to the next stage | Greed, bloom and what he has seen | Rustfang's plates, the Leviathan's rings, the graves |
| Out of reach | The Rift Knight's dive | The Sepulcher, the Mire Drowned |
| Coming back once | The Undone | Termina, Nestiph, Ometus |
| Healing that is the wrong thing to do | | Nestiph's seed |
| Reading what the boss did, and not doing it | What each hero did last | Slake's fourth |
| Several blows on their way at once | The Late One | Ometus's fifth |

Each new move also needs its look, sound and words, a row in the harness and the simulator, and the
test that auto-battle cannot solve it.

**Order.**

1. Stages and power, with **Rustfang, the Pyrewarden and the Choirmother**. Everyone who goes down meets
   two of those, and between them they try a boss with no minions, one whose minions are your
   mistakes, and one whose minions make its spells stronger. Play these before going on.
2. The Briar Lord and the Gloamhound.
3. Floors 6 and 8.
4. The Ashen Leviathan.
5. The Still Point, one at a time.

## Risks

- **Too much at once on a phone or for one person ordering four heroes.** A move and the thing it is
  building never ask for an answer in the same three seconds. Play step 1 on a phone.
- **The garden.** A test plays both its bosses before and after, move for move.
- **Too hard to read.** Power has to be seen on the body. If playtesters cannot say why the boss got
  stronger, the picture is wrong and a caption is not the fix.
- **Harder overall.** Each boss is measured again, for a party that learns, one that knows and one that
  ignores it, against the targets in [`dungeons.md`](../behaviors/dungeons.md).

## Questions for Don

1. Is moving on after a move has come twice right, or should only health end a stage?
2. Ometus getting up once is the last of his seven: good, or one trick too many at the end of the game?
3. Slake's dishes are a real temptation: a hurt party may be right to take one. Keep that, or should
   they always be a mistake?

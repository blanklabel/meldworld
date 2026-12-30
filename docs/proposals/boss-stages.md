# Boss stages: every boss does more than one thing

> **Status: proposal (DG-196).** Nothing here is built. It sits on the trials in
> [`boss-trials.md`](boss-trials.md) and the themed wind-ups of DG-195. The parts for Termina,
> Nestiph, Slake and Ometus are first drafts for EB-2 to EB-5.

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

## The shape of every fight

**Three stages.** The first teaches the move. The second twists it. The third puts it together with
what the boss has been building.

**A boss is always building something.** Between moves it makes itself stronger, usually out of
minions, and the party decides what to do about it. What it has built is its **power**: 0 to 5, seen
on its body and never written down. Each step makes its abilities hit harder. Its plain attack is not
changed. Solving its move knocks the power out of it. Only the Briar Lord breaks this rule.

**Killing the minions is not always the answer**, or every boss would be the same fight:

| What to do about them | Bosses |
|---|---|
| Kill them, soon | Gloamhound, Ashen Leviathan |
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

1. A stage ends at about 70% and 35% of the boss's health, **or once its move has come up twice**,
   whichever is first. So no move is seen in the same form more than twice before the last stage,
   where the boss takes its moves in turn.
2. A strong party may burn through a stage. Nothing stops a big blow at the line.
3. A new stage drops whatever the boss was winding up, changes the look of the room, and gives a
   breath of about three seconds.
4. A boss's minions are worth no experience or loot, and all fall with it.
5. The rules that stand: words act out the threat and never say what to do; auto-battle cannot solve
   a move; one hero alone, or four of any class, can; nothing asked of a hero who cannot act; a boss
   never shrinks for a short party.
6. Abilities that open at half health and at a tenth stay as they are. Stages are about moves.
7. No blow or minion can hold a boss still. No minion may hold a hero for more than two of that
   hero's turns.
8. **How long:** 1:15 to 2:00 on floors 2 and 4, 2 to 3 minutes on 6 and 8, 3 to 4 on floor 10 and
   for the three before Ometus, about 5 for him. Shorter by solving it, never by less health alone.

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
darker for each one standing. Each is a step of power. Putting one down brings light back.

| | |
|---|---|
| **1. It answers itself** | *"Something answers its howl."* As now, but from the start of the fight and not only after half health: put both Shades down. |
| **2. Which one?** | *"Three pairs of eyes."* It changes places with its Shades, and all look alike but for the eyes: only the real one's are red, and they blink. A blow on the wrong one is a blow at nothing, and it bites back. |
| **3. Last light** | *"The last light goes out."* Nothing can be seen but one hero, lit from behind: the one it is coming for. It bites into a guard and hangs there, seen and open to everybody. Each Shade still up is another bite. |

### Rustfang

A bear built out of armor plate. **Builds:** *plates*. Each one on it is a step of power and slows it
a little. With none it is quick and soft.

| | |
|---|---|
| **1. Shut** | As now: guard, then strike, until every plate is up at once. |
| **2. In pieces** | *"Its plates are all over the floor."* They have come off. Every turn it reaches for one. A blow while it reaches knocks the plate away; anybody who strikes at another time only makes it angrier, so blows have to be held for the reach. |
| **3. What it got back** | It shuts again, wearing only the plates it picked up. That is how many have to be lifted. A party that let it have none finds nothing to lift. |

## Floor 4

### The Choirmother

A nun with six arms, and a choir to conduct. **Builds:** *voices*. Three Choristers stand behind her.
Each one singing adds a step of power every few turns. They cannot be killed. A blow hushes one for
about ten seconds; a blow at everybody hushes all of them for three.

| | |
|---|---|
| **1. She sings** | As now: her song takes a hero, and a friend's blow wakes them. One Chorister. |
| **2. A new voice** | *"{hero} knows the words."* Three Choristers, and the hero she takes stands with them and sings for her: another voice until somebody wakes them. |
| **3. All together** | *"Breathe in."* She draws every voice into one great verse. It is as big as the number still singing when she lets go, so the party spreads its blows and leaves nobody singing. Voices she had saved up count too. |

### The Pyrewarden

A furnace in armor, blue fire on his fists and a red core. **Builds:** *cinders*. Every blow that feeds
his fire throws out a Cinder, a small burning thing that stands by him and warms the core. Each is a
step of power. A party that makes no mistakes never sees one.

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
| **2. The congregation** | *"Kneel."* The Penitents come in. There is no right answer: leave them and his spells grow, or wake them and fight more of them. In a sermon, their blows wake nobody. |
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
half health it weeps, and that is a step of power. Healing them again takes it away. So this is
the fight for a party that keeps itself well.

| | |
|---|---|
| **1. It folds in** | As now: guard while it is shut, strike when the light shows. |
| **2. Its chains** | *"It will not be alone."* A chain joins two heroes. What one takes, both take. A guard by either covers both, and a heal reaches both. A blow by both, one after the other, breaks it. |
| **3. Under its wings** | *"It only wants to keep somebody."* It folds round one hero. Nothing can hurt them in there, and it mends. Only they can see the crack from inside: when they strike, it opens, and the others need to have a blow ready. |

### The Mire Drowned

A skull with antlers in a rising bog. **Builds:** *the water*. It rises by itself, and everybody guarding
sends it down. Each step of it is a step of power.

| | |
|---|---|
| **1. The water rises** | As now: everybody guards. |
| **2. The drowned** | *"They were here first."* The Drowned climb out. Each takes hold of a hero and drains them into the mire. Killing one frees that hero, **and its body raises the water**. Kill the one that matters and guard for the rest. |
| **3. Under** | *"There is no floor."* The water closes over the party. Everyone's bar runs slow and there is a breath to last. The mire swims lower down, and only a hero who guards long enough to sink reaches it. How deep it starts is how high they let the water get. |

## Floor 10

### The Ashen Leviathan

A stag made of embers, bigger than the room. **Builds:** *its herd*. Fawns of ash come out of the falling
cinders and gather to it. Each one standing is a step of power.

| | |
|---|---|
| **1. Its scales close** | As now: strike the bare one. **Each scale opened stays open for the whole fight.** |
| **2. The herd comes in** | *"They were always part of it."* Fawns run to it, and it draws breath. It breathes in every one still standing, and the fire is that much bigger. Kill as many as can be killed, then guard. A fawn killed as it is breathed in chokes it. |
| **3. Antlers** | *"It lowers its head."* It charges over and over, at a hero it looks at first, and the ground burns behind it. It can only be hurt where the scales are open: a party that opened many has many places to strike, and one that opened few has to wait for it to turn. |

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

A Winder that got away on her floor starts the fight with a part already mended.

### Nestiph (EB-3)

**Builds:** *growth*. Whatever dies near her sprouts: her Grubs, her pods, and a fallen hero too. Each body
in flower is a step of power. One blow at a body clears it. A hero who is raised takes their growth
with them.

| | |
|---|---|
| **1. Pods** | As now: all of them cut at once. |
| **2. The Vatmother** | *"She never lets anything go to waste."* While the Vatmother stands, everything killed gets up again, and spores turn a hero on their friends. The party stops killing the small ones and goes for what raises them. |
| **3. She dies** | *"There. Was that so hard?"* She does fall. Then everything still lying there begins to flower, and she comes up out of it. How much of her comes back is how many bodies were left. A clean floor, and she stays down. |

### Slake (EB-4)

**Builds:** *appetite*. He sets a dish in front of a hero: full health, or their class's strength filled, or
the next blow doubled. It is just as good as it looks. Every one taken is a step of power for him, and
he remembers who took it.

| | |
|---|---|
| **1. His table** | As now: one blow a hero, a guard, then leave him be. |
| **2. Try this** | *"You must be starving."* Velvetmaw comes round with the dishes. To take one, a hero attacks it; to refuse, they guard. Refused dishes go to him and he is a little better for each, so he has to be interrupted eating. A chair is drawn out for whoever has taken the most. |
| **3. The bill** | *"Shall we settle up?"* He reads out what everybody had. He strikes each hero once for every dish they took, and has nothing to say to one who took none. |

A greedy party, from the three chests on his floor, starts with that already on the bill.

### Ometus (EB-5)

**Builds:** *what he has seen*. As on his floor: whatever the party does most is worth less on him.

| | |
|---|---|
| **1. This moment** | As now: no hero does the same thing twice running. |
| **2. Those who came before** | *"You have been here with her."* The shades of Termina, Nestiph and Slake come one at a time, each bringing its first move while his own rule still holds. A shade solved leaves for good. |
| **3. The still point** | *"Again."* The hours round him light. Everything the party does while they are lit, he does back to them, in the same order, in the next round. Strike while they are lit and be in a guard when it comes round. |
| **The end** | The first time he falls, he has not. He stands where he stood when the third stage began, and nothing the party has spent comes back. His floor's Undone taught this one. The second time is the last. |

### The All-Father

No change. He already changes shape, learns from what gets home and has two moves. He is where
most of this comes from.

## A hero alone

Moves that name two heroes, or one hero and the others, change for a party with one hero able to act:

| Move | Alone |
|---|---|
| Pyrewarden 2 | The fire has nobody to go to. A guard puts it out, and he stays bare. |
| Pyrewarden 3 | The lone hero is the one burning, so their blows are safe while it lasts. |
| Choirmother 2 | As now: a guard breaks the song. |
| Ironmaw 2 | The hero is drawn to a needle in the floor, and guards as they reach it. |
| Weeping Colossus 2 | The chain joins the hero to the Colossus: what one takes, both take. |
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
| Something carried to the next stage | Greed, bloom and what he has seen | Rustfang's plates, the Leviathan's scales, the graves |
| Out of reach | The Rift Knight's dive | The Sepulcher, the Mire Drowned |
| Coming back once | The Undone | Termina, Nestiph, Ometus |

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
2. Ometus getting up once: good, or one trick too many at the end of the game?
3. Slake's dishes are a real temptation: a hurt party may be right to take one. Keep that, or should
   they always be a mistake?
4. The Mire Drowned's third stage, under water, is the largest thing here to draw. Worth it?

# The Gathering: the All-Father's level

**Status:** built (DG-89); how it behaves is in `docs/behaviors/dungeons.md`. Asked for by the owner: "help make his level with unique traps and
puzzles and creatures that make sense". His hidden floor, the slime that leads there and his fight
are DG-87. This is everything between the crack and him.

## The one idea

**Everything here is going home to him.** Slimes walk past the party without looking at it. In his
fight, a slime that gets home heals him, and teaches him to resist whatever hurt it. The rooms before
him play by the same rule, so a player who has watched them already knows how to fight him. The game
never says any of it in words.

## What carries into the fight

- **A slime that was hurt and got away tells him.** Run from a fight here with one of them wounded
  and standing, and he starts his fight already resisting the kind of damage that hurt it.
- **A slime killed outright tells him nothing.** Neither does one left alone. Going back and beating
  the ones that got away puts it right.
- He starts with one lesson at most, so a bad walk makes the fight harder and never hopeless.

## Creatures

| Creature | What it does | What to do about it |
|---|---|---|
| **The homebound** | Small slimes crawling to him in lines. They pay the party no attention and cannot be fought. | Walk in behind one. |
| **The Learner** | Takes the color of the last blow that hurt it, and resists that kind until something else hurts it. | Take turns with different kinds of damage. This is his fight in small. |
| **The Shepherd** | A big slow slime with little ones behind it. Any that fall, it gathers up and puts back on their feet. | Bring it down first. |
| **The Full One** | A fat slime with a chest showing inside it. It runs for home and does not fight back. | Cut it off before it gets there, or he has the chest. |

## Traps

| Trap | What it does | How it can be seen |
|---|---|---|
| **The Drip** | A slime lets go of the ceiling. If it lands on the party, the fight opens with the slimes' turns ready and the party's not. | Its shadow on the floor grows, and it drips first. |
| **The Gulp** | A soft patch of floor swallows the party and spits it out of a mouth somewhere else on the level. No damage. | The patch breathes. (Showing a Shifter where it comes out is not built.) |

One Gulp comes out beside a chest nothing else reaches, so a player who has been swallowed once has a
reason to look at the next one.

## Puzzles

- **The skin.** A wall of skin across the way in to him. It parts for a slime and closes behind it.
  Nothing the party does opens it; walking in at the heels of one that is going home does. The line
  never stops, so there is always another to follow. From the inside it opens to anybody.
- **The pools.** A side room with a red slime, a blue one and a purple skin. The slimes can be
  shoved. Pushed together they become one purple slime, which walks home through the purple skin with
  the party behind it. (Not yellow and blue: gold is the slime that leads the way down.) The best chest on the level is in there. It is never on the only way through.

## The level

1. **The crack.** A quiet landing. One line of the homebound goes by, and there is nothing to fight.
2. **The nursery.** The Shepherd and its little ones, and the first Drip.
3. **The long crawl.** Learners, two Gulps, and the Full One running ahead.
4. **The pools.** The side room.
5. **The skin,** and then him.

The crack stays open behind the party until his fight starts, as it does now.

## What it is made from

- The homebound and the Full One walk the way DG-87's slime does (`step_stray`).
- The Gulp is a one-way teleporter with its own picture.
- The skin is a new barrier. The content check must prove that it opens, which the unending line gives
  it, and that nobody is shut in, which opening from the inside gives it.
- The pools use shoved blocks. The content check treats a block as a wall, so what they open can only
  be a side room.
- The Learner needs one new rule in the battle engine; the Shepherd uses raising the fallen, which
  heroes already have.

## Done when

Each creature, trap and puzzle works in the real game with the server deciding it. The level is
played through by a party that follows the rule and by one that does not, and the second has the
harder fight. The content check passes. The owner has seen it.

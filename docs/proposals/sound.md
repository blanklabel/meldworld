# Sound: what makes one, and what stays quiet

> **Status: first set built and wired, nobody has listened to it yet.** The numbers come from
> measurements (`client/scripts/check_sfx.py`), not from an ear. Every level and pitch below is
> meant to be argued with: hear them all with `client/scripts/listen_sfx.py <out.html>`.

## The rules

1. **A sound is news.** If nothing changed, nothing sounds. Walking is the one exception, and it is the quietest thing in the game.
2. **It says that something happened, never what to do about it.** A creature gathering itself climbs in pitch. It does not say which answer stops it.
3. **One place per family.** `sound.rs` reads each server message once and turns damage types, condition families and rarities into cues through their registries. No list of abilities anywhere, so a new ability already has a voice.
4. **Up is good, down is bad, dull is no.** A hero falling is the only falling tune in a fight, and being raised is the same notes climbing.
5. **Rare is loud, common is quiet.** Rank decides who keeps their voice when 14 are already sounding: step, detail, blow, call, moment. Moments also pull the music down to 45%.

Loudness: `-` barely there, `o` ordinary, `+` over the music, `++` music ducks under it.

## The map

| When | Sound | Loud | Repeats |
|---|---|---|---|
| **Menus and counters** | | | |
| Cursor or mouse lands on a row | `ui_move`, a wooden tick | - | fast movement drops extras; a still mouse is silent |
| Press, page turn, volume change | `ui_press` | o | every press |
| Refused | `ui_refuse`, two dull knocks | o | at most one every 0.4 s |
| Menu or counter opens / closes | `ui_open` / `ui_close` | - | once |
| Chits out / in | `buy` / `coins` | o | per purchase |
| Gear put on | `equip` | o | once per change |
| A night at the inn | `lullaby`, and `snore` twice under it | + | once per rest |
| Forge blow in / off the band | `anvil` rings / `anvil_miss` is dead | + / o | every blow |
| Potion made | `brew` | o | once |
| Typing, scrolling, tooltips, hovering a panel | **silent**: constant and never news | | |
| **On foot** | | | |
| Footsteps | `step_*`, six grounds | - | one per 2.1 units walked, about three a second, own feet only |
| Creatures' and other players' feet | **silent**: a pack would be a drum roll | | |
| Door / trap / disarm | `door_open` `trap` `disarm` | + | once each |
| Levers, plates, keys | **silent for now**: the server does not say when one is used; the door it opens speaks | | |
| Stairs, new floor or level | `stairs` | o | once |
| Chest | `chest_open`, then its best piece | o | once |
| Gathering / ground pickup | `gather` / `pickup` | - | per unit |
| A pack turns on you | `notice`, a snort and a growl | + | once per chase |
| Loot | `loot_common` … `loot_legendary` | o to ++ | only the best piece of a haul |
| Healing on foot, slow regen | **silent**; a real rest plays `heal` | | |
| **A floor's goal** | | | |
| Way on opens | `floor_clear`, two bars into the victory theme | ++ | once |
| Time limit | `clock_low` at 60, 30, 20, then every second from 10 | o | as said |
| A floor to survive | **silent clock**: time running down is good news there | | |
| **A fight opens and ends** | | | |
| Ordinary / ambushed / surprised them | `fight_start` / `ambush` / `surprise` | + / ++ / + | once |
| Victory | the victory theme (`music/victory.ogg`, or `victory_boss.ogg` if there was a named boss) in place of the fight's music; what it paid is heard one bar in | ++ | see below |
| Level up, defeat, fled, out alive | `level_up` `defeat` `fled` `home` | ++ (fled +) | once; level up per hero |
| New class or slot | `unlock` | ++ | once per card |
| **Blows** | | | |
| Any damage | `hit_*`, 13 sounds for 16 damage types | o to + | every blow; softer for a scratch |
| A third of a life or more | `hit_heavy` underneath | + | with the blow |
| Critical | `crit` over the top | + | with the blow |
| Weakness / resisted / dodged | `weak` / `resist` / `miss` | o | once per action, not per body |
| Poison or burn ticking | the element's own blow, softly | - | per turn |
| Knocked back or pinned / staggered | `knock` / `stagger` | + | once per action |
| Creature falls / hero falls / raised | `foe_down` / `hero_down` / `raised` | + / ++ / + | each |
| Own hero under a third | `low_health`, two heartbeats | + | on crossing it, never as a loop |
| **Turns and help** | | | |
| Your hero is waiting | `turn_ready`, two round notes | o | once per turn, even if an order is refused; silent on auto-battle |
| Catch-up turn | `surge` | + | rare |
| Defend / counter | `guard` / `counter` | o / + | each |
| Heal, barrier, other boon, cure | `heal` `barrier` `boon` `cure` | o | once per action |
| Conditions | `ail_venom` `ail_bind` `ail_senses` `ail_mind`, one per family | o | once per action |
| Item used / thrown | `drink` / `throw` then its blow | o | each |
| Creature winding up | `wind_up` | + | a boss uses its own voice instead |
| Bosses' moves | 57 cues, `boss_words.rs` | + | end with the fight |
| Termina's signals | `signal_bell`, one iron strike and the arm dropping | + | as each lights and is passed |
| Termina's train | `train_bed` while it comes; `train_pass` answered / `train_hit` missed | - bed, + | the bed repeats for as long as the move |
| The All-Father | `slime_roll` `slime_hop` `slime_pop` `slime_home` `slime_sulk` `slime_call` `slime_form` | + | once each |
| Nestiph's pods | `cog_wind` `cog_snap` `pod_split` `pod_wither` `spore_bloom` | + | once each |
| Slake's feast | `goblet` as a course is served, `gulp`, `gorge` when missed | + | once each |
| Ometus's time | `tick`; `rewind` when a moment repeats, `moment_pass` when it is let go | + | once each |
| Adrenaline banked, gauges filling, a streak building | **silent**: every turn has one | | |
| **Other players** | | | |
| Joins your lobby or fight | `joined` | o | each |
| Leaves, chats, fights nearby | **silent**: already on screen, never urgent | | |

## The screens' music

Battle, overworld, town and the party screen each play one track, over and over. They are cut from
AI-generated clips that were never made to loop, by `client/scripts/loop_music.py`, which says where
each join is and why. A join falls on a beat, on a downbeat or where the clip repeats itself, and a
file ends on the exact sample its first bar follows. A new track has to do the same, and
`every_track_runs_from_its_last_bar_straight_into_its_first` in `music.rs` holds them to it.

### Dungeons

A dungeon floor plays the music of the biome it is built of, or of its look where that has its own
(`OWN` in `music.rs`), and picks it up where it stopped after a fight. The Still Point's first three
floors each have their own (`BELOW`), which ends on the tune of the boss waiting there.
`client/scripts/make_dungeons.py` composes them, and `make_still_point.py` those three and The Gathering. Each opens on the first four notes of the victory
theme.

| Floor | Key and meter | Led by |
|---|---|---|
| Forest, field | D dorian, 4/4 | flute and fiddle over a harp |
| Desert | D hijaz, 4/4 | oud and a breathy flute, hand drums |
| Ashfall | C minor, 4/4 | brass over war drums |
| Tundra | E minor, 4/4, slow | glass bells, a far choir, wind |
| Mire | G minor, 5/4 | clarinet and marimba |
| Amber Wood | A minor, 3/4 | fiddle, then accordion |
| Seized Engine | B minor, 7/8 | brass over clockwork that jams every eighth bar |
| Nestiphian Cradle | F sharp minor, 4/4 | a sliding voice over a heartbeat |
| Hearth-Plains | F major, 4/4, slow | a lullaby with one wrong chord |
| Seraphic Oubliette | D minor, 4/4, slow | choir, organ, tower bells |
| Drowned Temple, in forest or mire | F minor, 6/8, slow | flute and its echo, then a cello, over a sunken bell |
| The Still Point | B flat, 4/4, very slow | glass over one held note; a clock that ticks three times and stops |
| Termina's floor | C sharp minor, 4/4 | accordion and fiddle on a night platform; an engine goes by without stopping, then her tune in far brass |
| Nestiph's floor | E flat minor, 9/8, slow | flute, then a hum over a harp; then her tune from three sides |
| The Gathering | F minor, 4/4, slow | small voices handing one tune along in the dark, and something large humming it back |
| Slake's floor | A flat, 10/8 (3+2+2+3), slow | accordion and fiddle in an empty hall; something growls, then his tune, low |

### Bosses

A fight with a named boss in it plays that boss's music from start to end; with several, the first
one's. Every other fight keeps the battle track. `client/scripts/make_bosses.py` composes them. Each
has the victory theme's first four notes with the third crushed flat, which winning puts right. A new
boss needs one: `music.rs` fails without it.

| Boss | Key and meter | Led by |
|---|---|---|
| Gloamhound | C minor, 6/8, fast | hunting horns; in the middle only howls and a heartbeat |
| Rustfang | E phrygian, 4/4, slow | brass over falling plates and a grinding bass |
| Choirmother | A minor, 3/4 | a voice alone, then a choir, then a whirling waltz |
| Pyrewarden | D phrygian, flamenco's 12 | guitars and hand claps, then brass |
| Sepulcher | D minor, 4/4 | bones, a fiddle, then brass, over organ and bell |
| Hollow Bishop | B minor, 4/4 | an organ that stops dead four times |
| Ironmaw | F minor, 3+3+2 | low brass, with jaws shutting on the last two beats |
| Weeping Colossus | C minor, 4/4, slow | seven seconds of footsteps, then seven of strings and choir, as it shuts and opens |
| Miredrowned | G minor, 6/8 | an accordion, then its crew, as the water rises |
| Ashen Leviathan | D minor, 4/4, fast | everything; it stops to breathe in before the end |
| The Briar Lord | G minor, 4/4, fast | harpsichord and fiddles |
| Termina | C sharp minor, 4/4, fast | brass over a train that chuffs faster and faster; signals light one by one |
| Nestiph | E flat minor, 9/8 | glass, then her voice, then three of her; cut down and regrown three times |
| Slake | A flat, 10/8 (3+2+2+3) | reed and fiddle at a feast that swells, then stops dead |
| Ometus | B flat phrygian, 11/8, three minutes | choir, organ and low brass; bars play twice, and the other three's tunes come back reversed and out of time |
| The All-Father | F minor, 4/4, fast | the little ones pass a tune round, then the giant, the beast and five heads in a round each have it, and then all of them at once |

## Winning

The last blow stops the battle track dead and the victory theme starts: a four-bar brass fanfare,
then a march. The results close themselves after 4 seconds and the fanfare needs 7, so it follows
the party out of the arena, finishes its last note and fades into the floor's music. Level-up
screens keep the march going. A new fight cuts it off at once. It answers to the **music** slider;
a player with music off hears the short `victory` cue instead. Level-ups and loot do not duck it,
since they are in its key (C major).

Beating a **named boss** plays a grander version. It has the same tune at the same speed, but the
fanfare climbs a second time to a higher last note and takes 14 seconds, with a choir, bells, a
gong and war drums.

`client/scripts/make_victory.py` writes both. `Track::opening`, `FADE` and `TRIUMPH` in `music.rs`
are how long a theme is owed, how it leaves and how loud it stands.

## Who gets a signature

- **Shared, by effect.** Ordinary skills sound like what they do and what they are made of. Ten classes with eight skills or more each would be ninety-odd sounds nobody could tell apart.
- **`big_call`**: the once-a-fight abilities and two-hero combos, whoever owns them.
- **`focus`**: the Psyker, whose turn is setting something up rather than hitting.
- **Next, if wanted**: one short signature per class laid over `big_call`. The Phoenix Guard, the Rift Knight's return and the Iron Hull's toll have the clearest voices in the lore.

## Changing it

| To change | Go to |
|---|---|
| How loud a cue is, how much it varies | one line per cue in `Cue::spec`, `client/crates/meld-client/src/sfx.rs` |
| What it sounds like | its function in `client/scripts/make_sfx.py`, then run that script with its name |
| When it plays | `client/crates/meld-client/src/sound.rs` |
| Voices at once, music ducking | `MAX_VOICES` and `DUCK` in `sfx.rs` |
| Whether it still measures well | `python3 client/scripts/check_sfx.py -v` |

The player's side is the menu's **Sound** column: music, effects, interface and mute, kept in
`sound.json` in the computer's own settings folder.

## Not built

- Levers, plates and keys (needs a server message). `door_open`, `trap` and `disarm` are wired, but neither delve has any of the three today.
- Class signatures, sounds placed left or right, room echo, ambience under the music.
- World mode's sounds: weather, Shifts, building, sieges, clashes seen from afar.

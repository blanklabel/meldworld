//! The parsed, validated shape of an authored dungeon.
//!
//! A dungeon is a stack of **floors** (each a fixed-width glyph grid) plus a set
//! of **objects** (levers, plates, doors, gates, traps, keys, a boss, chests,
//! stairs) placed on those grids and wired together by [`Condition`]s. This module
//! is pure data + the `Condition` semantics; parsing lives in [`crate::parse`] and
//! checking in [`crate::validate`]. See `docs/proposals/dungeons.md` (DG-1).

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

/// An author-assigned object id, unique within a dungeon (e.g. `"L1"`, `"vault"`).
pub type Id = String;

/// A single grid cell's base terrain. Interactive objects sit *on* a `Floor` cell
/// (the cell's `object` names them); a `Door`/`Gate` object makes its floor cell
/// passable only while open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tile {
    /// Impassable wall.
    Wall,
    /// Walkable ground.
    Floor,
    /// Outside the dungeon (padding / negative space) — impassable, not rendered.
    Void,
}

/// Which way a stair endpoint leads. A stair id has exactly one `Down` endpoint on
/// floor `n` and one `Up` endpoint on floor `n+1`; stepping either transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StairDir {
    /// A stair's DOWN endpoint — and, for a [`ObjectKind::Teleporter`], its ENTRY pad.
    Down,
    /// A stair's UP endpoint — and a teleporter's DESTINATION pad.
    ///
    /// The names are reused rather than a second two-variant enum being added beside
    /// them: a link has two ends, and `Placement.dir` is where that is recorded. A
    /// teleporter's legend says `from` / `to`, so an author never types "down" for a pad.
    Up,
}

/// One grid cell: base terrain plus the id of any object occupying it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cell {
    pub tile: Tile,
    pub object: Option<Id>,
}

/// One floor: a `width × height` row-major grid of [`Cell`]s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grid {
    pub width: usize,
    pub height: usize,
    pub cells: Vec<Cell>,
    /// A DARK floor (DG-10): you see only what is near you — Blackreach, Grimrock, the
    /// unlit half of every crypt in the genre.
    ///
    /// ⚠️ **It is a CULL, not a shader.** The server stops sending what the party cannot
    /// see, exactly as blindness drops creatures from `snapshot_msgs`, because a client
    /// that is told everything and merely declines to draw it is a client that can be
    /// patched. What the Explorer's lantern buys is a bigger radius, not a different
    /// renderer.
    #[serde(default)]
    pub dark: bool,
    /// This floor's biome, when it differs from the dungeon's (DG-11). Read through
    /// [`DungeonDef::floor_biome`].
    #[serde(default)]
    pub biome: Option<String>,
    /// What this floor is built as, a key of `meld_proto::looks`, when it is not for its
    /// biome to say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<String>,
    /// The floor this one hangs beside, when it is no floor of the run's own (DG-87).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aside_of: Option<usize>,
    /// The monster levels met on this floor, `[lowest, highest]` (DG-11). Absent, the
    /// floor is scaled off where the entrance stood, as every dungeon was before.
    #[serde(default)]
    pub levels: Option<[u32; 2]>,
    /// How many of the chests placed on this floor appear on a given run (DG-11).
    /// Absent, all of them do.
    #[serde(default)]
    pub chests: Option<usize>,
    /// The same for gathering nodes.
    #[serde(default)]
    pub nodes: Option<usize>,
    /// The same for traps (DG-47).
    #[serde(default)]
    pub traps: Option<usize>,
    /// What this floor's fights pay in experience, as a percentage of the usual (DG-11).
    /// A delve's floors are ten monster levels apart, and at normal pay a party falls
    /// further behind with each.
    #[serde(default)]
    pub xp_percent: Option<u32>,
    /// How hard this floor's packs hit, as a percentage of the usual (DG-11). It belongs to
    /// the depth, as `levels` does, and leaves bosses alone: they carry their own numbers.
    #[serde(default)]
    pub attack_percent: Option<u32>,
    /// How much health this floor's packs have, as a percentage of the usual (DG-93). It
    /// decides how long a fight lasts; it belongs to the depth and leaves bosses alone.
    #[serde(default)]
    pub health_percent: Option<u32>,
    /// Attack and health, as a percentage of the floor's own, of a pack that joins a fight
    /// already going (DG-57): being surrounded has to be survivable where one hero is alone.
    #[serde(default)]
    pub joiners_percent: Option<u32>,
    /// Slimes stop splitting and fungus stops growing with this many creatures standing, where
    /// that is fewer than usual.
    #[serde(default)]
    pub crowd: Option<usize>,
    /// The supplies this floor hands out (DG-118): one of each in every chest on it, and one
    /// from a fight, in place of the crafting materials either would leave (DG-124). Absent,
    /// only the ordinary rolls.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supplies: Vec<String>,
    /// A shop floor (DG-33, CANON D27): a safe stop between floors with a vendor, no
    /// monsters and no goal. A drawn delve stands it between floors its seed chooses.
    #[serde(default)]
    pub shop: bool,
    /// The next level down of the floor above (DG-35, CANON D27): a floor may be several
    /// levels, a small dungeon of its own, drawn as one and judged at its last level.
    #[serde(default)]
    pub continues: bool,
    /// What opens this floor's way on: its stair down and its exits (DG-13, CANON D26).
    #[serde(default)]
    pub meet: Option<Meeting>,
    #[serde(default)]
    pub goals: FloorGoals,
    /// The railway a train runs on (DG-95). Empty on every other floor.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rail: Vec<Track>,
}

/// One length of a floor's railway (DG-95), cell by cell. The first is where the train comes in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Track {
    pub line: Vec<(usize, usize)>,
    /// The points at its end, and the tracks they lead to: as they lie, and thrown. A track with
    /// none leaves by a tunnel, or runs into the floor's [`ObjectKind::Buffer`].
    pub points: Option<(Id, usize, usize)>,
}

/// How a floor introduces somebody to a party with a place still to fill (DG-126).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Meeting {
    /// They run into a boss fight that is going badly.
    Fight,
    /// They stop the party short of a trap, and make it safe.
    Trap,
    /// They are already fighting the floor's elite, and need help.
    Elite,
}

/// A floor's goals (DG-13, CANON D26). They stack: every one declared must hold.
///
/// `beat_boss`, `reach_level`, `survive` and `hunt_elites` keep the way on shut until they hold.
/// A floor with none of them is just a floor: its way on is open from the start.
/// `time_limit` shuts nothing: it is a race to the way on, and running out is a TPK.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FloorGoals {
    /// Every boss placed on the floor must be dead.
    #[serde(default)]
    pub beat_boss: bool,
    /// Seconds from the group's first arrival to reach the way on.
    #[serde(default)]
    pub time_limit: Option<u32>,
    /// One hero in the party must be at least this level (DG-36). Judged per party.
    #[serde(default)]
    pub reach_level: Option<u32>,
    /// Seconds from the group's first arrival that the floor sends waves of its own packs
    /// at whoever is on it (DG-32). The way on opens when they run out.
    #[serde(default)]
    pub survive: Option<u32>,
    /// Every elite on the floor must be beaten, and on this floor a beaten elite stays
    /// down (DG-219).
    #[serde(default)]
    pub hunt_elites: bool,
}

impl FloorGoals {
    pub fn any(&self) -> bool {
        self.gates() || self.time_limit.is_some()
    }

    /// Whether any goal keeps the way on shut until it holds.
    pub fn gates(&self) -> bool {
        self.beat_boss || self.reach_level.is_some() || self.survive.is_some() || self.hunt_elites
    }
}

impl Grid {
    pub fn at(&self, x: usize, y: usize) -> &Cell {
        &self.cells[y * self.width + x]
    }
}

/// Where an object sits. Most objects have exactly one placement; a stair has two
/// (a `Down` on floor `n`, an `Up` on floor `n+1`), sharing one `id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    pub id: Id,
    pub floor: usize,
    pub x: usize,
    pub y: usize,
    /// `Some` only for stair endpoints.
    pub dir: Option<StairDir>,
}

/// One item a chest yields when it holds *authored* (designer-defined) contents.
/// Exactly one of `item`/`gear` is set (checked in validation).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChestItem {
    pub item: Option<String>,
    pub gear: Option<String>,
    pub quantity: u32,
}

/// How a chest is filled (design decision §6: "generated *and* defined").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChestLoot {
    /// Rolled at open time from the dungeon's stamped effective distance.
    Rolled,
    /// Fixed designer-authored contents; no roll.
    Authored(Vec<ChestItem>),
    /// Guaranteed authored contents **plus** a rolled bonus.
    Hybrid(Vec<ChestItem>),
}

/// The type + parameters of an object. Placement (which floor/cell) is tracked
/// separately in [`Placement`]s so a stair can occupy two cells under one id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ObjectKind {
    /// A lever: an emitter that latches on when flipped (active once reached).
    Lever,
    /// A pressure plate: emitter active while stood on (`momentary`) or latching.
    Plate { momentary: bool },
    /// A carried key: an emitter satisfying `has_key(id)` once picked up.
    Key,
    /// An ITEM SINK — "carry the idol over there and set it down here" (DG-10).
    ///
    /// `wants` names a [`ObjectKind::Key`] placed in this dungeon: the pedestal activates
    /// when a party standing on it is carrying that key, and what it opens is somewhere
    /// else. That is the difference from a door gated on `has_key`, which opens where you
    /// are standing — a pedestal is a REMOTE effect, which is what makes fetching the
    /// thing a journey rather than a formality.
    ///
    /// It wants a key rather than a free-text item name on purpose: an in-dungeon object
    /// is something the solvability search can REASON about, so "the idol is unreachable"
    /// is a compile error rather than a party sealed in. It also does not CONSUME the key
    /// — the active set is monotone, and everything downstream (the search's fixpoint
    /// included) depends on that.
    Pedestal { wants: Id },
    /// A hazard. Fires on contact while armed; `disarmable` ones can be neutralised
    /// via a Dex/Shifter check (design decision §5). Not a movement barrier.
    Trap { kind: String, disarmable: bool },
    /// A barrier that opens when `when` holds.
    Door { when: Condition },
    /// A barrier that opens when `when` holds (a `Gate` is a `Door` by another
    /// name — kept distinct for authoring clarity / bigger presentation).
    Gate { when: Condition },
    /// The dungeon boss. `on_enter_spawn` reveals it when its room is entered.
    /// `hp_percent` sizes it against an ordinary boss of its level (DG-21): a delve's
    /// first boss can be one a lone hero is meant to beat. Absent, 100. `attack_percent` does
    /// the same for how hard it strikes, and `armor_percent` for how much it shrugs off: it
    /// is otherwise as armoured as the toughest creature of the floor's biome.
    /// `wasting` gives it a bite only another hero's healing closes (DG-22).
    /// `unbeatable` is the fight a party is meant to lose: nothing kills it, nobody flees it,
    /// and the haul of whoever falls to it goes home.
    Boss {
        sprite: String,
        on_enter_spawn: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hp_percent: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        attack_percent: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        armor_percent: Option<u32>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        wasting: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        unbeatable: bool,
    },
    /// An ORDINARY encounter guarding a room (DG-10): `count` creatures drawn from the
    /// dungeon's own biome roster. Walking in starts the fight; winning satisfies
    /// `room_clear(id)`.
    ///
    /// It deliberately names no creature KIND. The roster comes from the biome, exactly
    /// as [`ObjectKind::Boss`]'s stat base does, which keeps this crate a pure leaf (it
    /// has no way to check a creature key) and stops a typo becoming content that
    /// compiles and then spawns nothing. A dungeon authored this way also works whatever
    /// biome it is dropped in.
    ///
    /// ⚠️ **Before this, a dungeon could place a BOSS and nothing else.** That is why
    /// `world_of_ruin` needs NINE bosses to fill twenty minutes: mandatory combat was the
    /// only pacing tool, and the only mandatory combat was a boss.
    ///
    /// `cast` names who they are where the biome does not decide it (`meld_world::cast_kind`).
    Spawn { count: u32, cast: Option<String> },
    /// Treasure. Openable when `when` holds (or always, if `None`).
    ///
    /// One that `runs` is inside a slime (DG-89), and is gone for good if that gets home.
    Chest { when: Option<Condition>, loot: ChestLoot, runs: bool },
    /// A gathering node (DG-11). Like a spawn it names no content: the material comes
    /// from the biome of the floor it stands on. It never blocks the way.
    Node,
    /// Somebody with a counter on a shop floor (DG-33, DG-142).
    Vendor(meld_proto::keepers::Keeper),
    /// A stair linking two floors. Its two endpoints (a `Down` on floor `n`, an
    /// `Up` on floor `n+1`) share this id; the direction lives on each
    /// [`Placement`], so both endpoints register the same `Stair` kind.
    Stair,
    /// A TIMER (DG-10) — active for `ticks` after `started_by` fires, then NOT.
    ///
    /// FF7's Temple of the Ancients clock room, Zelda's timed switches: hit the lever and
    /// run, because the way through is only open for so long.
    ///
    /// ⚠️ **It is the one emitter that can go INACTIVE**, which is why only a
    /// [`ObjectKind::Mover`] may name it — a latching door told to open "while the timer
    /// runs" would open once and stay open, which is the same silent lie `not` tells. It
    /// is also refused inside a `seq[…]`, because the activation log is a record of
    /// PRESSES and a timer is not something anybody pressed.
    ///
    /// Its safety costs nothing extra: `no_closing_can_strand` already proves the worst
    /// case with every mover shut, and a timer can only act through one.
    Timer { ticks: u32, started_by: Id },
    /// A MOVER (DG-10) — "raise the bridge, drop the wall": a barrier that is open while
    /// `when` holds and **SHUTS AGAIN when it stops holding**. Sen's Fortress' rotating
    /// staircase, Link to the Past's raising bridges, the Water Temple's water levels.
    ///
    /// ⚠️ **IT IS THE ONLY NON-MONOTONE THING IN THE DUNGEON MODEL, AND THAT IS WHY IT IS
    /// ITS OWN OBJECT.** A `Door`/`Gate` LATCHES: `open` never shrinks, in the runtime or
    /// in the search. So `door.when = "not L1"` reads as "shut once the lever is pulled"
    /// and does nothing of the kind — it opens at the start and stays open forever.
    /// Validation refuses `not` on a latching barrier for exactly that reason, and points
    /// at this.
    ///
    /// ⚠️ **DG-4b specced `mover` as "reuses verticality's `Terrain`/`Connector`/`level`"
    /// and `WG-11` stage 5 DELETED all of that.** This is the redesign: in a grid, "raise
    /// a bridge" and "drop a wall" are the same act — a cell's passability changing — so a
    /// mover is a barrier that can close rather than a piece of moving geometry.
    ///
    /// Safety is a hard gate, not a convention: a dungeon takes no Town Portal, so a wall
    /// dropping behind you could seal a party in forever. The validator proves that from
    /// EVERY cell a party can reach, an exit is still reachable **with every mover shut** —
    /// so no sequence of closings can strand anyone.
    Mover { when: Condition },
    /// A PUSHABLE BLOCK (DG-10) — the genre's most-used puzzle piece: Zelda top to
    /// bottom, Pokémon's Victory Road, a hundred Sokoban rooms.
    ///
    /// It is impassable, and walking into it shoves it one cell on if the cell beyond is
    /// clear. Its real job is to **stand on a momentary plate**, which is a BODY a party
    /// does not have to bring — the thing that lets a lone player solve a gate authored
    /// for three, exactly as Zelda does it.
    ///
    /// ⚠️ **THE SOLVABILITY SEARCH TREATS A BLOCK AS A WALL, DELIBERATELY.** Proving what
    /// a push can reach is Sokoban, which is PSPACE-complete; an approximation that
    /// guessed generously would certify a route nobody can walk, and a dungeon takes no
    /// Town Portal. So the gate proves the dungeon is solvable **without moving anything**
    /// — and a block can then only ever ADD options. The cost of that soundness is real
    /// and worth stating: a block cannot be load-bearing. Never make the only route
    /// depend on pushing one; the gate will refuse it, and it is right to.
    Block,
    /// A teleport pad pair (DG-10) — the Wizardry / Etrian Odyssey / Grimrock primitive,
    /// and Silph Co.'s. Two endpoints like a stair, but with the stair's ONE constraint
    /// dropped: the ends may sit anywhere, including the same floor, which is what makes
    /// it a maze tool rather than a way between levels.
    ///
    /// `one_way` is the other half of that lineage: a pad that drops you somewhere you
    /// cannot walk back from turns a floor plan into a puzzle about where you can still
    /// get to. It is enforced in the LINK MAP, which is directed already, so the runtime
    /// and the solvability search both honour it with no code of their own.
    ///
    /// `gulp` draws it as a mouth in soft ground, and its far end as where it spits you out.
    Teleporter { one_way: bool, gulp: bool },
    /// The one small slime that ignores the party and goes home (DG-87). It opens the
    /// [`ObjectKind::Crack`] on its floor by reaching it.
    Stray,
    /// Both ends of the way to a floor hung beside a run ([`crate::draw::join_aside`]). Never
    /// part of a floor's way on.
    Crack,
    /// One square of the All-Father's skin (DG-89): shut to everyone outside it, and open to
    /// the slimes going home, whoever is at their heels and whoever is inside. `plum` parts
    /// only for what the floor's two [`ObjectKind::Lump`]s make.
    Skin { plum: bool },
    /// A slime on the ceiling, that lets go when somebody comes under it.
    Drip,
    /// One of the two slimes that can be shoved together.
    Lump { red: bool },
    /// One of the two plates that open a [`ObjectKind::Seal`] when both are stood on at once
    /// (DG-100). The ghost of whoever walked over it counts.
    Twin { ring: u8 },
    /// One square of the wall between two rings, there until its twins open it for good.
    Seal { ring: u8 },
    /// A stone that hangs over its square, falls on it, lies there and goes back up.
    Stone,
    /// Makes the floor's [`ObjectKind::Span`] whole while somebody stands at it, and a little after.
    Bell,
    /// One square of a broken bridge.
    Span,
    /// Throws one of the railway's sets of points, and throws it back (DG-95).
    Points,
    /// Where the railway stops. A train sent here goes through it, and that is what activates it.
    Buffer,
    /// A trackside signal, lit while a train is on its way.
    Lamp,
    /// A floor plate that fills with lightning and lets it go, over and over.
    Live,
    /// One lamp of the floor's signal box, pressed by standing at it.
    Signal,
    /// Shows its [`ObjectKind::Signal`]s in an order. Active once they are pressed in it.
    SignalBox,
    /// Where a Winder goes to ground.
    Den,
    /// A cap that breathes spores over whoever is beside it as it opens (DG-96).
    Cap,
    /// A bed that heals the party lying down on it, and stands up the last pack they beat.
    Softbed,
    /// One of the beds that feed a floor's [`ObjectKind::Heart`]. Cut by stepping on it.
    Bed,
    /// Where the root across the way on is fed. Active once every bed is cut at once.
    Heart,
    /// One square of a growth that draws back from light.
    Dark,
    /// A cap that can be carried, and gives light for a while.
    Glow,
    /// One square of a red carpet that is a tongue (DG-97). It rolls whoever is on it back to
    /// the end nearest the way in.
    Runner,
    /// Where a cloud of perfume hangs, and drifts round.
    Censer,
    /// A laid table. The chests near it are on it and the packs near it under its cloth. The
    /// first chest taken activates it, and each one after that brings a pack out.
    Table,
    /// Where something can be left, by a party that took too much from the table.
    Platter,
    /// A dish somebody here is waiting for, carried one at a time.
    Dish,
    /// An empty seat, under a portrait of who sits there and what they eat.
    Seat,
    /// Active once every [`ObjectKind::Seat`] on its floor has the dish it is painted with.
    Seating,
    /// A hole the rabbit of a chase stops at, one to a lap (DG-200).
    Burrow,
}

impl ObjectKind {
    /// A movement barrier while closed (needs its condition satisfied to pass).
    pub fn is_barrier(&self) -> bool {
        matches!(
            self,
            ObjectKind::Door { .. } | ObjectKind::Gate { .. } | ObjectKind::Mover { .. }
        )
    }

    /// A barrier that can SHUT again once open. Only [`ObjectKind::Mover`]; everything
    /// else latches, which is what the monotone `open` set in both the runtime and the
    /// solvability search assumes.
    pub fn can_close(&self) -> bool {
        matches!(self, ObjectKind::Mover { .. })
    }

    /// The `when` condition of a barrier / conditional chest, if any.
    pub fn condition(&self) -> Option<&Condition> {
        match self {
            ObjectKind::Door { when } | ObjectKind::Gate { when } | ObjectKind::Mover { when } => {
                Some(when)
            }
            ObjectKind::Chest { when, .. } => when.as_ref(),
            _ => None,
        }
    }

    /// The same object on a floor whose objects go by `name` of what they were called.
    pub fn renamed(&self, name: &dyn Fn(&str) -> Id) -> ObjectKind {
        let mut k = self.clone();
        match &mut k {
            ObjectKind::Door { when } | ObjectKind::Gate { when } | ObjectKind::Mover { when } => *when = when.renamed(name),
            ObjectKind::Chest { when: Some(when), .. } => *when = when.renamed(name),
            _ => {}
        }
        k
    }

    /// An emitter that becomes active simply by being reached (lever/plate/key/
    /// pedestal/boss). Used by the solvability search's fixpoint.
    pub fn activates_on_reach(&self) -> bool {
        matches!(
            self,
            ObjectKind::Lever
                | ObjectKind::Plate { .. }
                | ObjectKind::Key
                | ObjectKind::Pedestal { .. }
                | ObjectKind::Boss { .. }
                // Like a boss: the SEARCH treats a spawn you can reach as one you can
                // beat, so a door behind it is provably openable. The runtime does not
                // activate it on contact — contact starts the fight, victory clears it.
                | ObjectKind::Spawn { .. }
                | ObjectKind::Stray
                | ObjectKind::Points
                | ObjectKind::Signal
                | ObjectKind::Bed
                | ObjectKind::Table
                | ObjectKind::Dish
                | ObjectKind::Seat
        )
    }

    /// Part of Nestiph's floor, which works them itself.
    pub fn is_growth(&self) -> bool {
        matches!(
            self,
            ObjectKind::Cap | ObjectKind::Softbed | ObjectKind::Bed | ObjectKind::Heart | ObjectKind::Dark | ObjectKind::Glow
        )
    }

    /// Part of Slake's floor, which works them itself.
    pub fn is_banquet(&self) -> bool {
        matches!(
            self,
            ObjectKind::Runner
                | ObjectKind::Censer
                | ObjectKind::Table
                | ObjectKind::Platter
                | ObjectKind::Dish
                | ObjectKind::Seat
                | ObjectKind::Seating
        )
    }

    /// Part of a railway, which works them itself.
    pub fn is_railway(&self) -> bool {
        matches!(
            self,
            ObjectKind::Points
                | ObjectKind::Buffer
                | ObjectKind::Lamp
                | ObjectKind::Live
                | ObjectKind::Signal
                | ObjectKind::SignalBox
                | ObjectKind::Den
        )
    }
}

/// A boolean over emitter states — the puzzle-wiring grammar (design §"Puzzle
/// vocabulary"). Parsed from a `when = "…"` string by [`crate::parse`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Condition {
    /// Bare atom `id` — the object (a lever/plate) is active.
    Ref(Id),
    /// `has_key(id)` — the key has been picked up.
    HasKey(Id),
    /// `boss_dead(id)` — the boss has been defeated.
    BossDead(Id),
    /// `room_clear(id)` — a tagged room/group has been cleared.
    RoomClear(Id),
    /// `not c`.
    Not(Box<Condition>),
    /// `all[c, c, …]` — every sub-condition holds.
    All(Vec<Condition>),
    /// `any[c, c, …]` — at least one holds.
    Any(Vec<Condition>),
    /// `seq[id, id, …]` — the emitters were triggered in this order. (Solvability
    /// treats this as "all present"; ordering is a runtime concern — see DG-1.)
    Seq(Vec<Id>),
    /// `count(n, [c, c, …])` — at least `n` of the sub-conditions hold.
    Count(usize, Vec<Condition>),
}

impl Condition {
    /// The same condition over objects that go by `name` of what they were called.
    pub fn renamed(&self, name: &dyn Fn(&str) -> Id) -> Condition {
        let all = |cs: &[Condition]| cs.iter().map(|c| c.renamed(name)).collect();
        match self {
            Condition::Ref(id) => Condition::Ref(name(id)),
            Condition::HasKey(id) => Condition::HasKey(name(id)),
            Condition::BossDead(id) => Condition::BossDead(name(id)),
            Condition::RoomClear(id) => Condition::RoomClear(name(id)),
            Condition::Not(c) => Condition::Not(Box::new(c.renamed(name))),
            Condition::All(cs) => Condition::All(all(cs)),
            Condition::Any(cs) => Condition::Any(all(cs)),
            Condition::Seq(ids) => Condition::Seq(ids.iter().map(|id| name(id)).collect()),
            Condition::Count(n, cs) => Condition::Count(*n, all(cs)),
        }
    }

    /// Evaluate against the set of currently-active emitter ids. `has_key` /
    /// `boss_dead` / `room_clear` share the same id-membership space as `Ref`
    /// (a key is "active" once held, a boss once dead) — see the solvability search.
    pub fn eval(&self, active: &HashSet<Id>) -> bool {
        self.eval_ordered(active, None)
    }

    /// Evaluate, honouring `seq[…]` ORDER against the sequence emitters were actually
    /// triggered in. `order` is the activation log, oldest first; `None` falls back to
    /// order-agnostic evaluation (what [`eval`](Self::eval) does).
    ///
    /// ⚠️ **`seq` USED TO MEAN `all`, EVERYWHERE.** Its arm was
    /// `ids.iter().all(|id| active.contains(id))` and the RUNTIME evaluated barriers
    /// through that same function against a `HashSet<Id>` — a set has no order, so
    /// "step the plates in order", which DG-1 calls a first-class part of the grammar,
    /// was enforced nowhere. `sunken_vault` advertised it from the day DG-2 shipped and
    /// never once checked.
    ///
    /// **The SOLVABILITY search deliberately keeps passing `None`, and that is exact
    /// rather than a concession.** Reachability there is monotone (a barrier only ever
    /// opens), so once an emitter is reachable it stays reachable — which means at the
    /// moment every element of a `seq` is in `active`, all of them are *simultaneously*
    /// reachable and a party could have walked them in whatever order the author asked
    /// for. Ordering can therefore never be the thing that makes a dungeon unsolvable,
    /// and the gate does not have to search permutations to know it.
    pub fn eval_ordered(&self, active: &HashSet<Id>, order: Option<&[Id]>) -> bool {
        match self {
            Condition::Ref(id)
            | Condition::HasKey(id)
            | Condition::BossDead(id)
            | Condition::RoomClear(id) => active.contains(id),
            Condition::Not(c) => !c.eval_ordered(active, order),
            Condition::All(cs) => cs.iter().all(|c| c.eval_ordered(active, order)),
            Condition::Any(cs) => cs.iter().any(|c| c.eval_ordered(active, order)),
            Condition::Seq(ids) => match order {
                // Every id present, in this relative order — a SUBSEQUENCE of the log, so
                // stepping something unrelated in between is fine. Stepping them out of
                // order is not, and re-walking them in the right order afterwards fixes
                // it, which is how a combination lock should behave.
                Some(log) => ids.iter().all(|id| active.contains(id)) && is_subsequence(ids, log),
                None => ids.iter().all(|id| active.contains(id)),
            },
            Condition::Count(n, cs) => {
                cs.iter().filter(|c| c.eval_ordered(active, order)).count() >= *n
            }
        }
    }

    /// The largest number of MOMENTARY plates this condition needs held at once.
    ///
    /// A momentary plate is only active while someone stands on it, so a barrier
    /// wanting two or more of them at the same time cannot be opened alone however
    /// clever you are — it wants that many bodies. `any`/`count(n,…)` take the cheapest
    /// satisfying branch, because the party only has to solve it one way.
    pub fn bodies_required(&self, momentary: &dyn Fn(&str) -> bool) -> usize {
        match self {
            Condition::Ref(id) => usize::from(momentary(id)),
            Condition::HasKey(_) | Condition::BossDead(_) | Condition::RoomClear(_) => 0,
            // A `not` is satisfied by standing OFF the plate, which costs nobody.
            Condition::Not(_) => 0,
            Condition::All(cs) => cs.iter().map(|c| c.bodies_required(momentary)).sum(),
            Condition::Seq(ids) => ids.iter().filter(|id| momentary(id)).count(),
            Condition::Any(cs) => {
                cs.iter().map(|c| c.bodies_required(momentary)).min().unwrap_or(0)
            }
            Condition::Count(n, cs) => {
                let mut costs: Vec<usize> =
                    cs.iter().map(|c| c.bodies_required(momentary)).collect();
                costs.sort_unstable();
                costs.into_iter().take(*n).sum()
            }
        }
    }

    /// Every object id this condition names — with the predicate that constrains
    /// the referent's type (for validation: `has_key` must name a `Key`, etc.).
    pub fn referenced(&self, out: &mut Vec<(Id, RefKind)>) {
        match self {
            Condition::Ref(id) => out.push((id.clone(), RefKind::Activatable)),
            Condition::HasKey(id) => out.push((id.clone(), RefKind::Key)),
            Condition::BossDead(id) => out.push((id.clone(), RefKind::Boss)),
            Condition::RoomClear(id) => out.push((id.clone(), RefKind::Clearable)),
            Condition::Not(c) => c.referenced(out),
            Condition::All(cs) | Condition::Any(cs) => cs.iter().for_each(|c| c.referenced(out)),
            Condition::Seq(ids) => out.extend(ids.iter().map(|i| (i.clone(), RefKind::Activatable))),
            Condition::Count(_, cs) => cs.iter().for_each(|c| c.referenced(out)),
        }
    }
}

/// Do `needles` appear in `log` in this relative order (not necessarily adjacently)?
///
/// Greedy is correct here and the greedy choice is the EARLIEST match: taking the first
/// occurrence of each needle leaves the longest possible tail for the rest, so if any
/// embedding exists this finds one. A repeated id in `needles` therefore wants that many
/// separate activations in the log.
fn is_subsequence(needles: &[Id], log: &[Id]) -> bool {
    let mut it = log.iter();
    needles.iter().all(|n| it.any(|l| l == n))
}

/// What type a condition expects the id it names to be — used by validation to
/// reject `has_key(L1)` when `L1` is a lever, etc.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefKind {
    /// A lever or plate (something a bare `Ref` or `seq[…]` element can activate).
    Activatable,
    Key,
    Boss,
    /// A `Spawn` or a `Boss` — something a party can FIGHT and thereby clear.
    ///
    /// `room_clear` used to accept `Any`, which was harmless only because nothing in the
    /// grammar could be cleared: `room_clear(some_chest)` would parse, validate, and then
    /// fail the solvability search with "these barriers can never open" — a true error
    /// naming the wrong cause. Now it says which.
    Clearable,
    /// Any object.
    Any,
}

/// Cells from a [`ObjectKind::Table`] that its chests and its packs stand within.
pub const TABLE_REACH: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaidTable {
    pub id: Id,
    /// Where it stands: the row its chests are on, and a cell past either end.
    pub cells: Vec<(usize, usize)>,
    pub chests: Vec<Id>,
    pub under: Vec<Id>,
}

/// A fully parsed dungeon, ready to validate (and, later, to place at runtime).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DungeonDef {
    pub name: String,
    pub biome: String,
    /// One grid per floor, index 0 = the entrance level.
    pub grids: Vec<Grid>,
    /// Object id → its type/params.
    pub objects: std::collections::BTreeMap<Id, ObjectKind>,
    /// Every interactive-object placement (a stair appears twice).
    pub placements: Vec<Placement>,
    /// Overworld-entry cells (validation requires exactly one, on floor 0).
    pub entrances: Vec<Placement>,
    /// End-exit cells back to the overworld (validation requires ≥ 1).
    pub exits: Vec<Placement>,
    /// A **delve** (DG-11): a long dungeon built to be run again and again. It is never
    /// placed in the world on its own; fights in it pay by the monsters' levels, and
    /// walking next to a fight starts it.
    #[serde(default)]
    pub delve: bool,
    /// Each run draws this delve's floor order and goals from its seed (CANON D27): see
    /// [`crate::draw`].
    #[serde(default)]
    pub drawn: bool,
    /// Easiest tier first (CANON D27, DG-34). Empty, each boss floor keeps its authored boss.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boss_tiers: Vec<Vec<String>>,
    /// Boss → its size against an ordinary boss of its level, whichever floor it is drawn to,
    /// over the floor's own `hp_percent`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub boss_hp_percent: BTreeMap<String, u32>,
    /// Raised by [`crate::draw`], which leaves none here.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub arenas: BTreeMap<String, crate::arena::Arena>,
    /// The delve whose floors hang under this one's last (CANON D28): see [`crate::draw::join`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<String>,
    /// The delve whose one floor hangs beside a deep one of this delve's, found or not: see
    /// [`crate::draw::join_aside`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aside: Option<String>,
    /// The delve whose one floor some runs have in place of one of this one's: see
    /// [`crate::draw::detour`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detour: Option<String>,
    /// The first grid of the floors joined on below, once they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beyond: Option<usize>,
}

impl DungeonDef {
    /// The biome `floor` is drawn and populated from.
    pub fn floor_biome(&self, floor: usize) -> &str {
        self.grids.get(floor).and_then(|g| g.biome.as_deref()).unwrap_or(&self.biome)
    }

    /// All placements of `id` (one for most objects, two for a stair).
    pub fn placements_of<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Placement> + 'a {
        self.placements.iter().filter(move |p| p.id == id)
    }

    /// The goals declared on `floor` (none when it declares none).
    pub fn floor_goals(&self, floor: usize) -> FloorGoals {
        self.grids.get(floor).map(|g| g.goals).unwrap_or_default()
    }

    /// The cells of `floor`'s way on: the down end of each stair, and each exit. Not the
    /// entrance, which is the way back.
    pub fn way_on(&self, floor: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        let stairs = self.placements.iter().filter(move |p| {
            p.floor == floor
                && p.dir == Some(StairDir::Down)
                && matches!(self.objects.get(&p.id), Some(ObjectKind::Stair))
        });
        let exits = self.exits.iter().filter(move |e| e.floor == floor);
        stairs.chain(exits).map(|p| (p.x, p.y))
    }

    /// Whether `(x, y)` on `floor` is part of that floor's way on.
    pub fn is_way_on(&self, floor: usize, x: usize, y: usize) -> bool {
        self.way_on(floor).any(|c| c == (x, y))
    }

    /// The grids that are levels of the floor `grid` belongs to (DG-35), first to last.
    pub fn floor_span(&self, grid: usize) -> std::ops::RangeInclusive<usize> {
        let first = (0..=grid).rev().find(|&g| !self.grids.get(g).is_some_and(|g| g.continues)).unwrap_or(0);
        let last = (grid + 1..self.grids.len()).take_while(|&g| self.grids[g].continues).last().unwrap_or(grid);
        first..=last
    }

    /// Whether the way `id` leads down a delve for good: from one floor to the next, and not
    /// between two levels of one, whose goal can still be up there.
    pub fn no_way_back(&self, id: &str) -> bool {
        let ends: Vec<usize> = self.placements_of(id).map(|p| p.floor).collect();
        self.delve
            && matches!(self.objects.get(id), Some(ObjectKind::Stair))
            && matches!(ends[..], [a, b] if self.floor_span(a) != self.floor_span(b))
    }

    /// The last level of the floor `grid` belongs to: where its goal is judged.
    pub fn last_level(&self, grid: usize) -> usize {
        *self.floor_span(grid).end()
    }

    /// The depth of the floor holding grid `grid`, from 1: shops and a floor's lower
    /// levels are no depths of their own.
    /// One hung beside a floor has that floor's.
    pub fn depth_of(&self, grid: usize) -> usize {
        let grid = self.grids.get(grid).and_then(|g| g.aside_of).unwrap_or(grid);
        self.grids.iter().take(grid + 1).filter(|g| !g.shop && !g.continues).count()
    }

    /// `(floor, level, levels)`, all from 1: which floor `grid` is and which of that floor's
    /// levels. A shop is no floor of its own, so it has the number of the one above it.
    pub fn place_of(&self, grid: usize) -> (usize, usize, usize) {
        let span = self.floor_span(grid);
        (self.depth_of(grid), grid - span.start() + 1, span.end() - span.start() + 1)
    }

    /// The traps placed on `floor`.
    pub fn traps_on(&self, floor: usize) -> impl Iterator<Item = &Placement> + '_ {
        self.placements
            .iter()
            .filter(move |p| p.floor == floor && matches!(self.objects.get(&p.id), Some(ObjectKind::Trap { .. })))
    }

    /// The two plates that open the seals of `ring` on `floor`.
    pub fn twins_of(&self, floor: usize, ring: u8) -> impl Iterator<Item = &Placement> + '_ {
        self.placements.iter().filter(move |p| p.floor == floor && self.objects.get(&p.id) == Some(&ObjectKind::Twin { ring }))
    }

    /// What has to be worked for `id`, a buffer, a signal box or a heart, to go: every set of
    /// points on the way to the first, every lamp of the next, every bed of the last.
    pub fn worked_by(&self, id: &str) -> Vec<Id> {
        let Some(p) = self.placements_of(id).next() else { return Vec::new() };
        let on = |want: ObjectKind| self.placements.iter().filter(move |o| o.floor == p.floor && self.objects.get(&o.id) == Some(&want)).map(|o| o.id.clone());
        if self.objects.get(id) == Some(&ObjectKind::SignalBox) {
            return on(ObjectKind::Signal).collect();
        }
        if self.objects.get(id) == Some(&ObjectKind::Heart) {
            return on(ObjectKind::Bed).collect();
        }
        if self.objects.get(id) == Some(&ObjectKind::Seating) {
            return on(ObjectKind::Dish).chain(on(ObjectKind::Seat)).collect();
        }
        let rail = &self.grids[p.floor].rail;
        let mut out = Vec::new();
        let mut at = rail.iter().position(|t| t.points.is_none() && t.line.contains(&(p.x, p.y)));
        while let Some(to) = at {
            at = rail.iter().position(|t| t.points.as_ref().is_some_and(|(_, a, b)| *a == to || *b == to));
            out.extend(at.and_then(|i| rail[i].points.as_ref()).map(|(id, ..)| id.clone()));
        }
        out
    }

    /// `floor`'s laid table: the chests on it and the packs under it, each from west to east.
    pub fn laid_table(&self, floor: usize) -> Option<LaidTable> {
        let here = || self.placements.iter().filter(move |p| p.floor == floor);
        let table = here().find(|p| self.objects.get(&p.id) == Some(&ObjectKind::Table))?;
        let near = |want: fn(&ObjectKind) -> bool| {
            let mut found: Vec<&Placement> =
                here().filter(|p| p.x.abs_diff(table.x).max(p.y.abs_diff(table.y)) <= TABLE_REACH && self.objects.get(&p.id).is_some_and(want)).collect();
            found.sort_by_key(|p| (p.x, p.y));
            found.into_iter().map(|p| p.id.clone()).collect()
        };
        let chests: Vec<Id> = near(|k| matches!(k, ObjectKind::Chest { .. }));
        let on: Vec<(usize, usize)> = here().filter(|p| chests.contains(&p.id)).map(|p| (p.x, p.y)).collect();
        let (first, last) = (on.iter().min().copied().unwrap_or((table.x, table.y)), on.iter().max().copied().unwrap_or((table.x, table.y)));
        Some(LaidTable {
            id: table.id.clone(),
            cells: (first.0.saturating_sub(1)..=last.0 + 1).map(|x| (x, first.1)).collect(),
            chests,
            under: near(|k| matches!(k, ObjectKind::Spawn { .. })),
        })
    }

    pub fn drips_on(&self, floor: usize) -> impl Iterator<Item = &Placement> + '_ {
        self.placements.iter().filter(move |p| p.floor == floor && self.objects.get(&p.id) == Some(&ObjectKind::Drip))
    }

    /// Whether `floor` holds a boss nobody can beat, which is then the only way off it.
    pub fn last_stand(&self, floor: usize) -> bool {
        self.bosses_on(floor)
            .any(|id| matches!(self.objects.get(id), Some(ObjectKind::Boss { unbeatable: true, .. })))
    }

    /// Whether the door the party came in by leads home. Not where every way home is at an inn
    /// (DG-130).
    pub fn door_leads_home(&self) -> bool {
        let end = self.beyond.unwrap_or(self.grids.len());
        !self.delve || self.exits.iter().any(|e| e.floor < end && !self.grids[e.floor].shop)
    }

    /// Every way home from `floor`.
    pub fn ways_home(&self, floor: usize) -> impl Iterator<Item = &Placement> + '_ {
        let door = self.entrances.iter().filter(|_| self.door_leads_home());
        self.exits.iter().chain(door).filter(move |p| p.floor == floor)
    }

    /// The deepest floor with a way out on it, which is the one that finishes the dungeon.
    /// Floors joined on below are past the end.
    pub fn finishing_floor(&self) -> usize {
        let end = self.beyond.unwrap_or(self.grids.len());
        self.exits.iter().map(|p| p.floor).filter(|f| *f < end).max().unwrap_or(end.saturating_sub(1))
    }

    /// The last floor of the ones joined on below: nothing is deeper.
    pub fn bottom(&self) -> Option<usize> {
        self.beyond.and_then(|_| self.grids.iter().rposition(|g| g.aside_of.is_none()))
    }

    /// The floor hung beside this run's own.
    pub fn hidden_floor(&self) -> Option<usize> {
        self.grids.iter().position(|g| g.aside_of.is_some())
    }

    /// The bosses placed on `floor`.
    pub fn bosses_on(&self, floor: usize) -> impl Iterator<Item = &Id> + '_ {
        self.placements
            .iter()
            .filter(move |p| {
                p.floor == floor && matches!(self.objects.get(&p.id), Some(ObjectKind::Boss { .. }))
            })
            .map(|p| &p.id)
    }

    /// How many bodies this dungeon needs at once — 1 for anything a lone player can
    /// finish, more when a barrier wants several momentary plates held simultaneously.
    ///
    /// Surfaced at the entrance so a party learns a door needs three of them BEFORE
    /// committing: a dungeon takes no Town Portal, so discovering it inside means
    /// walking back out having wasted the trip.
    pub fn bodies_required(&self) -> usize {
        let momentary = |id: &str| {
            matches!(self.objects.get(id), Some(ObjectKind::Plate { momentary: true }))
        };
        self.objects
            .values()
            .filter(|k| k.is_barrier())
            .filter_map(|k| k.condition())
            .map(|c| c.bodies_required(&momentary))
            .max()
            .unwrap_or(1)
            .max(1)
    }
}

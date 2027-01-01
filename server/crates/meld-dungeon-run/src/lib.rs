//! Dungeon runtime engine (DG-3a) — the live subinstance, as a pure state machine.
//!
//! This is the runtime half of the dungeon feature: a [`DungeonInstance`] is one
//! **live** instantiation of an authored [`DungeonDef`] (from the compiled pool),
//! shared by the group that entered it, with the barrier/emitter **puzzle state**,
//! **stairs** between floors, the **end-exit**, and the **committed-space** rules
//! (no Town Portal; you leave by the exit or by dying). Plus seeded **entrance
//! placement** — as the overworld streams, a section rolls whether it hosts a
//! dungeon entrance and which dungeon from its biome's pool.
//!
//! Like `meld-battle` / `meld-world`, it is **pure and deterministic** — no I/O, no
//! wall-clock, seeded RNG only — so it is exhaustively unit-testable. The game loop
//! (**DG-3b**, once **SC-3**'s `WorldActor` lands) owns [`DungeonInstance`]s inside
//! a world's single task and drives them; the client render is **DG-6**. See
//! `docs/proposals/dungeons.md`.
//!
//! ```
//! # use meld_dungeon_run::*;
//! // A section with a forest dungeon in its pool, spawn chance 1.0, always rolls one.
//! let roll = roll_entrance(42, "forest", 1.0).unwrap();
//! let def = meld_dungeon_content::by_name(roll.dungeon).unwrap();
//! let mut d = DungeonInstance::new(1, def, /*level*/ 250, /*depth_step*/ 20);
//! let spawn = d.enter("p1");
//! assert_eq!(d.occupant("p1").unwrap().floor, 0);
//! let _ = spawn;
//! ```

pub mod cradle;
pub mod banquet;
pub mod echoes;
pub mod gathering;
pub mod rabbit;
pub mod railway;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use meld_balance::Balance;
use meld_dungeon_content::{ChestItem, ChestLoot, DungeonDef, Id, Meeting, ObjectKind, StairDir, Tile, CRACK, STRAY};
use meld_proto::common::Position;
use meld_proto::enums::Insurance;
use meld_world::{cast_kind, place_material, roll_party_chest, CreatureLoot, STRAY_KIND};

/// A unique id for a live dungeon subinstance. Minted by the driver (DG-3b) — the
/// engine never generates one, so many fresh copies of the same dungeon coexist
/// (per-entry-fresh — design §3).
pub type DungeonKey = u64;

/// Where a player is. The overworld, or inside a specific live dungeon on a
/// specific floor. The driver keeps one of these per session and scopes movement /
/// touch / snapshot to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Location {
    Overworld,
    InDungeon { key: DungeonKey, floor: usize },
}

impl Location {
    pub fn in_dungeon(&self) -> Option<(DungeonKey, usize)> {
        match self {
            Location::InDungeon { key, floor } => Some((*key, *floor)),
            Location::Overworld => None,
        }
    }
}

/// One player's presence inside a dungeon: which floor, and where on it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Occupant {
    pub floor: usize,
    pub pos: Position,
    /// The stair cell this occupant was just delivered onto, if any. A stair fires on
    /// CONTACT and lands you on its partner — which is itself a stair cell — so
    /// without this the next move re-triggers it and you ping-pong between floors
    /// forever. A move step is a fraction of a cell, so walking on never escapes by
    /// itself. Cleared as soon as they stand on any other cell.
    pub arrived_on: Option<(usize, usize)>,
    /// The level of this player's lowest hero, which a `reach_level` goal reads (DG-13).
    /// The driver keeps it current.
    pub party_level: u32,
    /// The way this player last asked to move, so a pack can be told to have come up
    /// behind them or in front. Zero until they move.
    pub facing: (f64, f64),
}

/// The centre of grid cell `(x, y)` in continuous dungeon-local coordinates
/// (1 cell = 1.0 unit), matching how the overworld places entities on a plane.
pub fn cell_center(x: usize, y: usize) -> Position {
    Position { x: x as f64 + 0.5, y: y as f64 + 0.5 }
}

/// The compass point `(dx, dy)` lies toward, with north up the map.
fn bearing(dx: f64, dy: f64) -> &'static str {
    const POINTS: [&str; 8] = ["north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west"];
    let turns = dx.atan2(-dy) / std::f64::consts::TAU;
    POINTS[(turns * 8.0).round().rem_euclid(8.0) as usize % 8]
}

/// The grid cell a position falls in, or `None` if it is off-grid (negative).
fn cell_of(p: Position) -> Option<(usize, usize)> {
    if p.x < 0.0 || p.y < 0.0 {
        return None;
    }
    Some((p.x as usize, p.y as usize))
}

/// The middle of a cell, nudged away from the walls beside it (DG-11): creatures drawn
/// round the centre of such a cell would stand partly inside the stone.
fn off_the_walls(grid: &meld_dungeon_content::Grid, x: usize, y: usize) -> Position {
    const NUDGE: f64 = 0.25;
    let wall = |dx: i64, dy: i64| {
        let (nx, ny) = (x as i64 + dx, y as i64 + dy);
        nx >= 0
            && ny >= 0
            && (nx as usize) < grid.width
            && (ny as usize) < grid.height
            && grid.at(nx as usize, ny as usize).tile == Tile::Wall
    };
    let push = |low: bool, high: bool| NUDGE * (f64::from(u8::from(low)) - f64::from(u8::from(high)));
    Position::new(
        x as f64 + 0.5 + push(wall(-1, 0), wall(1, 0)),
        y as f64 + 0.5 + push(wall(0, -1), wall(0, 1)),
    )
}

/// A time limit of `secs` in world ticks of `tick_ms`.
fn limit_ticks(secs: u32, tick_ms: u64) -> u64 {
    secs as u64 * 1000 / tick_ms.max(1)
}

/// Which independent draw of an object a call wants: the same copy and object give the same
/// answer for one stream and an unrelated one for another. Not a secret and not cryptography —
/// only a repeatable shuffle for the game.
const DRAW_OF_OBJECT: u64 = 0;
/// The stream a chest's loot is drawn on. Body levels take the streams counting up from 1.
const DRAW_OF_LOOT: u64 = u64::MAX;
/// The stream that says whether a trap has rigged the room round it (DG-59).
const DRAW_OF_RIGGING: u64 = u64::MAX - 1;
/// Whether a trap gives no sign of itself.
const DRAW_OF_HIDING: u64 = u64::MAX - 2;

/// Which of a floor's packs has its elite, and that elite's twist (DG-112).
const DRAW_OF_ELITE: u64 = u64::MAX - 3;
/// What colour a chest is.
const DRAW_OF_LID: u64 = u64::MAX - 4;
/// Which packs are of two kinds.
const DRAW_OF_MIXING: u64 = u64::MAX - 5;

/// A stable draw from a copy's seed, an object id and the stream of draws wanted.
fn mix(seed: u64, id: &str, stream: u64) -> u64 {
    let mut s = id
        .bytes()
        .fold(seed ^ 0xCBF2_9CE4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3));
    s ^= stream.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    splitmix64(&mut s)
}

/// How many presses of the activation log to keep (see `DungeonInstance::activate`).
///
/// A bound on memory, not a game rule, so it is a const rather than a `[TUNABLE]`: the log
/// exists to answer `seq[…]`, authored sequences are a handful of emitters long, and
/// consecutive presses of one emitter are deduped — so this is orders of magnitude more
/// history than any authored lock can ask about. Oldest presses fall off, which can only
/// ever cost a retry, never the dungeon.
const ACTIVATION_LOG_CAP: usize = 64;

/// The draw stream a pack's wander goals come from, offset by the tick it chooses on, so
/// it sits far clear of the per-body level draws (`index + 1`).
const WANDER_STREAM: u64 = 1 << 32;

/// Where a delve pack stands and what it is doing (DG-19). A pack moves as one body: the
/// fight it holds is still the whole group, built when somebody touches it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PackBody {
    pub floor: usize,
    pub pos: Position,
    /// Its spawn cell: what it wanders around, and where it goes back to.
    pub home: Position,
    /// Chasing a player right now. Whether it ambushes them is read off the facings.
    pub hunting: bool,
    /// Sent at the party by a survive floor's wave (DG-32) or back up once too often
    /// (DG-48): it walks the maze to them from anywhere on the floor. A wave's packs stop
    /// when the floor is held.
    pub summoned: bool,
    /// Pinned where it stands by a Psyker (`CL-4`) until this tick: it neither moves nor
    /// chases, and a fight begun against it is the party's moment.
    pub pinned_until: u64,
    /// How many times it has got up again after being beaten, this descent (DG-48).
    pub returns: u32,
    /// The way it last moved. Zero until it does.
    pub facing: (f64, f64),
    goal: Option<Position>,
    /// The tick before which it stands where it is, between one wander and the next.
    rest_until: u64,
}

/// How delve packs move, in cells and seconds (`[worldgen] delve_pack_*`).
#[derive(Debug, Clone, Copy)]
pub struct PackStep {
    pub wander_speed: f64,
    pub chase_speed: f64,
    /// How far from its spawn cell a pack wanders.
    pub leash: f64,
    /// How far from its spawn cell it will chase before giving up and going home.
    pub chase_leash: f64,
    /// How far it sees a player, before that player's party shrinks it.
    pub sight: f64,
    /// Ticks it stands still after reaching a wander goal.
    pub rest_ticks: u64,
    /// How close it comes to a fight that has no room for it yet.
    pub keeps_off: f64,
    /// How far somebody sitting down sees: a chair, or a guest at their dinner.
    pub seated_sight: f64,
    /// Whether a survive floor's waves close on a party already fighting.
    pub waves_pile_in: bool,
    pub hold: HoldOut,
    /// How near a party a pack is when that party's `Quarry::slow` starts to tell.
    pub slow_within: f64,
    pub flight: Flight,
    pub stray: StrayStep,
}

/// How the packs of a floor being held come at whoever holds it (DG-163).
#[derive(Debug, Clone, Copy)]
pub struct HoldOut {
    /// How fast a pack runs that is after somebody there.
    pub speed: f64,
    /// How many times further than elsewhere one sees.
    pub sight_mult: f64,
}

/// How the slime that goes home does it (DG-87).
#[derive(Debug, Clone, Copy, Default)]
pub struct StrayStep {
    pub speed: f64,
    /// It only goes while somebody this close can see it, and waits otherwise.
    pub watched_from: f64,
    /// It never crawls nearer to anyone than this: it waits until they are out of its way.
    pub shy: f64,
}

/// The most of an escape clock its floor may spend shaking, and falling: one part in this many.
pub const SHAKING_SHARE: u32 = 2;
pub const FALLING_SHARE: u32 = 6;

/// A floor that is about to come down frightens what lives on it (DG-64).
#[derive(Debug, Clone, Copy, Default)]
pub struct Flight {
    /// How long before an escape clock runs out it starts ([`last_of`]). Zero: never.
    pub shaking_secs: u32,
    pub tick_ms: u64,
    pub speed: f64,
    /// Packs below this share of the way up their floor's levels run; the rest stand.
    pub below: f64,
}

/// How a survive floor sends its waves (DG-32, `[worldgen] delve_survive_*`).
#[derive(Debug, Clone, Copy)]
pub struct Waves {
    pub every_secs: u32,
    pub packs: usize,
    /// A beaten pack gets back up to join a wave, but never within this many cells of a
    /// player.
    pub clear_of: f64,
}

/// What a beaten pack is like each time it gets up again (`[worldgen] delve_return_*`).
#[derive(Debug, Clone, Copy, Default)]
pub struct Returning {
    /// Monster levels it gains each time.
    pub levels: u32,
    /// From this return on it hunts the party from anywhere on its floor. Zero: never.
    pub hunts_from: u32,
}

/// A player a pack may notice: where they stand, and how far it can see them from
/// (`PackStep::sight` times that party's deterrent).
#[derive(Debug, Clone, Copy)]
pub struct Quarry {
    pub floor: usize,
    pub pos: Position,
    pub sight_mult: f64,
    /// How fast a pack comes at them once it is within `PackStep::slow_within`, as a share.
    pub slow: f64,
    /// Only a pack already running this player down still sees them (DG-57).
    pub fighting: bool,
}

/// The last `secs` of an escape clock, but never more than one part in `share` of it, in
/// milliseconds.
pub fn last_of(limit_secs: u32, secs: u32, share: u32) -> u64 {
    u64::from(secs.min(limit_secs / share.max(1))) * 1000
}

/// A live dungeon subinstance.
///
/// Holds the shared, mutable **puzzle state** (`active` emitters, `open` barriers),
/// the `occupants`, and the stamped difficulty (`level` + per-floor `depth_step`,
/// design §6). Traps' armed/disarm state and damage are **DG-4**; here traps are
/// non-blocking floor. Movement collision / interaction *timing* are the driver's
/// (DG-3b); this exposes the queries + transitions it needs.
pub struct DungeonInstance {
    /// The world tick the run down it began, for how long a floor or the run took.
    pub opened_at: u64,
    /// How many players went down together.
    pub group: usize,
    pub key: DungeonKey,
    /// What chests roll from. Never `key`: that restarts with the world, and the loot would
    /// repeat with it.
    pub descent_seed: u64,
    def: Arc<DungeonDef>,
    /// The stamped effective distance for floor 0 (the entrance's overworld
    /// distance-from-origin), the difficulty/loot axis. See [`Self::effective_distance`].
    level: i64,
    /// How much each descended floor adds to the effective distance.
    depth_step: i64,
    /// Emitter ids that are active (lever flipped / plate held / key held / boss
    /// dead). Monotone — grows as the group progresses.
    active: HashSet<Id>,
    /// The ORDER those emitters were triggered in, oldest first — what makes `seq[…]`
    /// mean "step them in order" instead of "step them". A `HashSet` cannot answer that,
    /// so before this a combination lock was just an `all[…]` wearing a promise.
    /// Monotone alongside `active`: an id is pushed exactly once, when it first fires.
    activation_order: Vec<Id>,
    /// Barrier ids (doors/gates) currently open. Monotone.
    open: HashSet<Id>,
    occupants: HashMap<String, Occupant>,
    /// Cell → its stair partner cell on the neighbouring floor (both directions).
    stair_links: HashMap<(usize, usize, usize), (usize, usize, usize)>,
    /// Trap id → armed/disarmed (DG-4). Every trap starts armed; disarming (or a
    /// future `trap.disarm` signal) makes it inert.
    traps: HashMap<Id, TrapState>,
    /// Chest ids already looted (DG-5/C) — a chest opens once.
    opened_chests: HashSet<Id>,
    /// Gear a player has bought: the shop, who, and which row (DG-109).
    sold: HashSet<(Id, Id, usize)>,
    /// When each beaten pack of a delve fell (wall-clock ms), until it stands again.
    fallen: HashMap<Id, u64>,
    /// When each timer's clock STARTED, in world ticks (DG-10). Absent until its
    /// `started_by` fires.
    timer_started: HashMap<Id, u64>,
    /// Where each pushable block currently STANDS (DG-10). Seeded from its placement and
    /// then mutable — the only piece of dungeon geometry that moves, which is why it lives
    /// here rather than being read off the grid like every other cell.
    blocks: HashMap<Id, (usize, usize, usize)>,
    /// Traps the group has FOUND — by springing one, or by disarming it.
    ///
    /// Only `shifter_trap_radius` ever put a trap in the snapshot, so a party with no
    /// Runner could not see one at all: it stepped on the same armed trap, took the hit,
    /// and had nothing on screen afterwards to say the cell was rigged. That made
    /// `DG-9`'s disarm effectively Shifter-only and turned a corridor into a memory test.
    /// Shared by the group, because a trap one member found is a trap the party knows
    /// about.
    found_traps: HashSet<Id>,
    /// This copy's own dice (DG-11): which chests and nodes appeared, what each monster's
    /// level is. Zero until [`Self::roll`], which no ordinary dungeon needs.
    seed: u64,
    /// Chests, nodes and traps that sat this run out (DG-11). Hidden, and inert.
    absent: HashSet<Id>,
    /// The packs an elite leads, at least one to a floor (DG-112).
    elites: HashSet<Id>,
    /// Units already taken from each gathering node.
    gathered: HashMap<Id, i32>,
    /// Distance per monster level, for turning a floor's `levels` into the effective
    /// distance everything else is scaled by (`[world_scaling] mlevel_divisor`).
    level_distance: f64,
    /// How many of a delve's packs hold two kinds of creature. The rest hold one.
    pub mixed_share: f64,
    pub returning: Returning,
    /// The world tick each timed floor's clock started (DG-13): the first tick anyone of
    /// the group stood on it. One clock per floor, shared by the group.
    floor_clock: HashMap<usize, u64>,
    /// Players who reached a floor's way on in time, so its clock no longer holds them.
    beat_clock: HashSet<(String, usize)>,
    /// Survive floors whose clock has run out, so their way on is open (DG-32).
    held: HashSet<usize>,
    /// How many waves each survive floor has sent.
    waves_sent: HashMap<usize, u64>,
    /// Who has beaten which floor (DG-36), so walking back up and down again does not
    /// pay for it twice.
    cleared: HashSet<(String, usize)>,
    /// Every delve pack's body (DG-19). Empty in an ordinary dungeon, whose fights stay
    /// where they were placed.
    packs: HashMap<Id, PackBody>,
    /// Steps to the crack from every cell of the floor the stray is on, and whether it has
    /// got there (DG-87).
    road_home: HashMap<(usize, usize), usize>,
    crack_open: bool,
    /// The All-Father's floor, where there is one.
    alive: Option<gathering::Gathering>,
    /// Ometus's floor, where there is one.
    echoes: Option<echoes::Echoes>,
    /// Termina's floor, where there is one.
    railway: Option<railway::Railway>,
    /// Nestiph's floor, where there is one.
    cradle: Option<cradle::Cradle>,
    /// Slake's floor, where there is one.
    banquet: Option<banquet::Banquet>,
    /// What is being chased, where something is.
    rabbit: Option<rabbit::Rabbit>,
    /// What a pack has left of its HP, where the floor itself has hurt it.
    hurt: HashMap<Id, f64>,
    /// The last tick this was stepped.
    ticked: u64,
    /// The cells the group has seen, by floor (DG-20). Shared by everyone in this copy.
    explored: HashMap<usize, HashSet<(usize, usize)>>,
}

impl DungeonInstance {
    /// Instantiate `def` as a fresh live subinstance. `level` is the stamped
    /// effective distance for floor 0 (compute it from the entrance's overworld
    /// `distance_floor()` at entry); `depth_step` is the per-floor difficulty bump.
    pub fn new(key: DungeonKey, def: &DungeonDef, level: i64, depth_step: i64) -> Self {
        Self::from_owned(key, def.clone(), level, depth_step)
    }

    /// As [`Self::new`], for a definition made for this run alone, such as a drawn delve.
    pub fn from_owned(key: DungeonKey, def: DungeonDef, level: i64, depth_step: i64) -> Self {
        let def = Arc::new(def);
        DungeonInstance {
            key,
            descent_seed: 0,
            stair_links: build_stair_links(&def),
            def: Arc::clone(&def),
            level,
            depth_step,
            opened_at: 0,
            group: 0,
            // What is under a table's cloth is not standing until it is brought out.
            active: (0..def.grids.len()).filter_map(|f| def.laid_table(f)).flat_map(|t| t.under).collect(),
            activation_order: Vec::new(),
            open: HashSet::new(),
            occupants: HashMap::new(),
            traps: def
                .objects
                .iter()
                .filter(|(_, k)| matches!(k, ObjectKind::Trap { .. }))
                .map(|(id, _)| (id.clone(), TrapState::Armed))
                .collect(),
            opened_chests: HashSet::new(),
            sold: HashSet::new(),
            fallen: HashMap::new(),
            found_traps: HashSet::new(),
            seed: 0,
            absent: HashSet::new(),
            elites: HashSet::new(),
            gathered: HashMap::new(),
            level_distance: 0.0,
            mixed_share: 0.0,
            returning: Returning::default(),
            timer_started: HashMap::new(),
            floor_clock: HashMap::new(),
            beat_clock: HashSet::new(),
            held: HashSet::new(),
            waves_sent: HashMap::new(),
            cleared: HashSet::new(),
            packs: def
                .placements
                .iter()
                .filter(|p| def.delve && matches!(def.objects.get(&p.id), Some(ObjectKind::Spawn { .. } | ObjectKind::Stray)))
                .map(|p| {
                    let home = off_the_walls(&def.grids[p.floor], p.x, p.y);
                    let body = PackBody {
                        floor: p.floor,
                        pos: home,
                        home,
                        hunting: false,
                        summoned: false,
                        pinned_until: 0,
                        returns: 0,
                        facing: (0.0, 0.0),
                        goal: None,
                        rest_until: 0,
                    };
                    (p.id.clone(), body)
                })
                .collect(),
            road_home: road_home(&def),
            crack_open: false,
            alive: gathering::Gathering::of(&def),
            echoes: echoes::Echoes::of(&def),
            railway: railway::Railway::of(&def),
            cradle: cradle::Cradle::of(&def),
            banquet: banquet::Banquet::of(&def),
            rabbit: rabbit::Rabbit::of(&def),
            hurt: HashMap::new(),
            ticked: 0,
            explored: HashMap::new(),
            blocks: def
                .placements
                .iter()
                .filter(|p| matches!(def.objects.get(&p.id), Some(ObjectKind::Block | ObjectKind::Lump { .. })))
                .map(|p| (p.id.clone(), (p.floor, p.x, p.y)))
                .collect(),
        }
    }

    /// Roll this copy's run (DG-11): on every floor that caps its chests, nodes or traps,
    /// pick that many of the placed ones and leave the rest out. `mlevel_divisor` is the
    /// distance one monster level is worth.
    pub fn roll(mut self, seed: u64, mlevel_divisor: f64) -> Self {
        self.seed = seed;
        self.level_distance = mlevel_divisor;
        self.absent.clear();
        for (floor, grid) in self.def.grids.iter().enumerate() {
            let chest: fn(&ObjectKind) -> bool = |k| matches!(k, ObjectKind::Chest { .. });
            let node: fn(&ObjectKind) -> bool = |k| matches!(k, ObjectKind::Node);
            let trap: fn(&ObjectKind) -> bool = |k| matches!(k, ObjectKind::Trap { .. });
            for (quota, wanted) in [(grid.chests, chest), (grid.nodes, node), (grid.traps, trap)] {
                let Some(quota) = quota else { continue };
                let mut ids: Vec<&Id> = self
                    .def
                    .placements
                    .iter()
                    .filter(|p| p.floor == floor && self.def.objects.get(&p.id).is_some_and(wanted))
                    .map(|p| &p.id)
                    .collect();
                // Shuffled by a hash of (run, id); the first `quota` stay.
                ids.sort_by_key(|id| mix(seed, id, DRAW_OF_OBJECT));
                self.absent.extend(ids.into_iter().skip(quota).cloned());
            }
        }
        self.traps.retain(|id, _| !self.absent.contains(id));
        if let Some(r) = &mut self.railway {
            r.roll(seed);
        }
        if let Some(b) = &mut self.banquet {
            b.roll(seed);
        }
        self
    }

    /// Give every floor of a delve its elites: one for each `packs_each` packs and never fewer
    /// than one, among the half of them furthest from where the party comes in, or the nearest of all
    /// on a floor that opens with somebody fighting it ([`Meeting::Elite`]). Creatures made
    /// for one boss's floor are only asked where nothing ordinary lives, and nobody is on the
    /// hidden floor, where each slime has a part of its own.
    pub fn with_elites(mut self, packs_each: usize) -> Self {
        if !self.def.delve {
            return self;
        }
        let hidden = self.def.hidden_floor();
        let floors = (0..self.def.grids.len()).filter(|&f| !self.def.grids[f].continues && Some(f) != hidden);
        let drawn = floors
            .flat_map(|first| {
                let span = self.def.floor_span(first);
                let packs = |ordinary: bool| -> (usize, Vec<&Id>) {
                    let mut found: Vec<(f64, &Id)> = self
                        .def
                        .placements
                        .iter()
                        .filter(|p| span.contains(&p.floor))
                        .filter(|p| match self.def.objects.get(&p.id) {
                            Some(ObjectKind::Spawn { cast, .. }) => {
                                let leads = cast_kind(cast.as_deref(), self.def.floor_biome(p.floor), 0);
                                cast.is_none() == ordinary && leads != STRAY_KIND && cast.as_deref() != Some(rabbit::CAST)
                            }
                            _ => false,
                        })
                        .map(|p| ((p.floor - first) as f64 + self.depth_into(p.floor, &p.id).unwrap_or(0.0), &p.id))
                        .collect();
                    found.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(b.1)));
                    let all = found.len();
                    // Somebody is fighting it when the party comes, so it is the first thing they see.
                    let met = self.def.grids[first].meet == Some(Meeting::Elite);
                    let (skip, take) = if met { (0, 1) } else { (all / 2, all) };
                    (all, found.into_iter().skip(skip).take(take).map(|(_, id)| id).collect())
                };
                let (mut all, mut from) = packs(true);
                if from.is_empty() {
                    (all, from) = packs(false);
                }
                from.sort_by_key(|id| mix(self.seed, id, DRAW_OF_ELITE));
                from.into_iter().take((all / packs_each.max(1)).max(1)).cloned().collect::<Vec<Id>>()
            })
            .collect();
        self.elites = drawn;
        self
    }

    /// Whether the first body of pack `id` is this floor's elite.
    pub fn has_elite(&self, id: &str) -> bool {
        self.elites.contains(id)
    }

    pub fn elite_seed(&self, id: &str) -> u64 {
        mix(self.seed, id, DRAW_OF_ELITE)
    }

    /// What colour chest `id` is, and so which kind of piece is sure to be in it: blue is
    /// insured, red is ephemeral, and the rest promise nothing (DG-113).
    pub fn chest_lid(&self, id: &str, balance: &Balance) -> Insurance {
        if !matches!(self.def.objects.get(id), Some(ObjectKind::Chest { loot: ChestLoot::Rolled | ChestLoot::Hybrid(_), .. })) {
            return Insurance::Standard;
        }
        let l = &balance.loot;
        let roll = mix(self.descent_seed, id, DRAW_OF_LID) as f64 / u64::MAX as f64;
        if roll < l.ephemeral_gear_chance {
            Insurance::Ephemeral
        } else if roll < l.ephemeral_gear_chance + l.permanent_gear_chance {
            Insurance::Insured
        } else {
            Insurance::Standard
        }
    }

    /// Whether object `id` is part of this run — false only for a chest, node or trap that
    /// sat it out.
    pub fn is_present(&self, id: &str) -> bool {
        !self.absent.contains(id)
    }

    /// The level of body `index` of the fight `id` on `floor`, within the floor's range.
    /// `None` where the floor states none. The same answer every time for one copy, so
    /// what is drawn on the floor is what is fought.
    ///
    /// It climbs with how far the fight stands from where the party arrives on the floor:
    /// drawn evenly from the range, a level-1 party walked into a level-8 pack at the door
    /// of the Underfold's first floor and died before it could act.
    pub fn drawn_level(&self, floor: usize, id: &str, index: usize) -> Option<u32> {
        let [lo, hi] = self.def.grids.get(floor)?.levels?;
        let Some(into) = self.depth_into(floor, id) else {
            let span = u64::from(hi.saturating_sub(lo)) + 1;
            return Some(lo + (mix(self.seed, id, index as u64 + 1) % span) as u32);
        };
        Some(lo + (into * f64::from(hi.saturating_sub(lo))).round() as u32)
    }

    /// The level it is fought at now: [`Self::drawn_level`], and more for each time its pack
    /// has got up again.
    pub fn creature_level(&self, floor: usize, id: &str, index: usize) -> Option<u32> {
        let gained = self.returns(id).saturating_mul(self.returning.levels);
        self.drawn_level(floor, id, index).map(|l| l.saturating_add(gained))
    }

    /// How many times pack `id` has got up again this descent.
    pub fn returns(&self, id: &str) -> u32 {
        self.packs.get(id).map_or(0, |b| b.returns)
    }

    fn hunts_for_good(&self, body: &PackBody) -> bool {
        self.returning.hunts_from > 0 && body.returns >= self.returning.hunts_from
    }

    /// Stand beaten pack `id` up at its home.
    fn stand_up(&mut self, id: &str) {
        self.fallen.remove(id);
        self.active.remove(id);
        self.hurt.remove(id);
        if let Some(c) = &mut self.cradle {
            c.stood_up(id);
        }
        // Or beating it again straight away would read as a repeated press.
        self.activation_order.retain(|other| other != id);
        let Some(&b) = self.packs.get(id) else { return };
        let up = PackBody { pos: b.home, pinned_until: 0, returns: b.returns + 1, goal: None, rest_until: 0, ..b };
        let hunts = self.hunts_for_good(&up);
        self.packs.insert(id.to_string(), PackBody { hunting: hunts, summoned: hunts, ..up });
    }

    /// How far into `floor` fight `id` stands, 0 at the nearest arrival (the entrance, or
    /// a stair up) to 1 at the fight furthest from one. `None` where it cannot be told.
    fn depth_into(&self, floor: usize, id: &str) -> Option<f64> {
        let def = &self.def;
        let arrivals: Vec<(f64, f64)> = def
            .entrances
            .iter()
            .filter(|e| e.floor == floor)
            .map(|e| (e.x as f64, e.y as f64))
            .chain(
                def.placements
                    .iter()
                    .filter(|p| p.floor == floor && p.dir == Some(StairDir::Up))
                    .map(|p| (p.x as f64, p.y as f64)),
            )
            .collect();
        let from_door = |x: usize, y: usize| {
            arrivals.iter().map(|(ax, ay)| (x as f64 - ax).hypot(y as f64 - ay)).fold(f64::INFINITY, f64::min)
        };
        let fights = def.placements.iter().filter(|p| {
            p.floor == floor && matches!(def.objects.get(&p.id), Some(ObjectKind::Spawn { .. }))
        });
        let furthest = fights.map(|p| from_door(p.x, p.y)).fold(0.0, f64::max);
        let here = def.placements.iter().find(|p| p.floor == floor && p.id == id)?;
        let near = from_door(here.x, here.y);
        (furthest.is_finite() && furthest > 0.0 && near.is_finite()).then(|| (near / furthest).clamp(0.0, 1.0))
    }

    /// The effective distance a monster of `level` is built at.
    pub fn distance_for_level(&self, level: u32) -> i64 {
        (f64::from(level) * self.level_distance).round() as i64
    }

    /// Which entry of the biome's roster body `index` of spawn `id` is drawn from. Ordinary
    /// dungeons take them in order. A delve's pack is all of one kind, drawn for it (DG-156),
    /// and in a `mixed_share` of them the first is of another.
    pub fn roster_index(&self, id: &str, index: usize) -> usize {
        if !self.def.delve {
            return index;
        }
        let kind = (mix(self.seed, id, DRAW_OF_OBJECT) % 97) as usize;
        let mixed = (mix(self.seed, id, DRAW_OF_MIXING) as f64 / u64::MAX as f64) < self.mixed_share;
        kind + usize::from(mixed && index == 0)
    }

    /// A roll for node `id`, for choosing what grows there.
    pub fn node_roll(&self, id: &str) -> u64 {
        mix(self.seed, id, DRAW_OF_OBJECT)
    }

    /// The seed for what chest `id` holds for `player` on this descent.
    pub fn chest_seed(&self, id: &str, player: &str) -> u64 {
        mix(mix(self.descent_seed, id, DRAW_OF_LOOT), player, DRAW_OF_LOOT)
    }

    /// Units left in node `id`, given a fresh node's `stock`.
    pub fn node_remaining(&self, id: &str, stock: i32) -> i32 {
        (stock - self.gathered.get(id).copied().unwrap_or(0)).max(0)
    }

    /// Take one unit from node `id`. `false` once it is empty, or if it is no node of
    /// this run.
    pub fn take_from_node(&mut self, id: &str, stock: i32) -> bool {
        if !matches!(self.def.objects.get(id), Some(ObjectKind::Node))
            || !self.is_present(id)
            || self.node_remaining(id, stock) == 0
        {
            return false;
        }
        *self.gathered.entry(id.to_string()).or_insert(0) += 1;
        true
    }

    /// Put one unit back (the Keeper's "whole vein").
    pub fn refund_node(&mut self, id: &str) {
        if let Some(n) = self.gathered.get_mut(id) {
            *n = (*n - 1).max(0);
        }
    }

    /// Whether chest `id` can be looted right now: it is a chest, its `when`
    /// condition (if any) is satisfied by the active set (e.g. `boss_dead(...)`
    /// after the boss falls), and it hasn't been opened yet (DG-5/C).
    pub fn chest_openable(&self, id: &str) -> bool {
        if self.opened_chests.contains(id) || !self.is_present(id) {
            return false;
        }
        match self.def.objects.get(id) {
            Some(ObjectKind::Chest { when, .. }) => {
                when.as_ref().is_none_or(|c| c.eval_ordered(&self.active, Some(&self.activation_order)))
            }
            _ => false,
        }
    }

    /// Mark chest `id` looted; returns `false` if it wasn't openable (sealed /
    /// already looted / not a chest).
    pub fn is_opened(&self, id: &str) -> bool {
        self.opened_chests.contains(id)
    }

    pub fn is_sold(&self, vendor: &str, player: &str, row: usize) -> bool {
        self.sold.contains(&(vendor.to_string(), player.to_string(), row))
    }

    pub fn sell(&mut self, vendor: &str, player: &str, row: usize) {
        self.sold.insert((vendor.to_string(), player.to_string(), row));
    }

    pub fn open_chest(&mut self, id: &str) -> bool {
        if !self.chest_openable(id) {
            return false;
        }
        self.opened_chests.insert(id.to_string());
        match self.banquet.as_mut().and_then(|b| b.took(id)) {
            Some(banquet::Taken::Welcome(table)) => {
                self.switch_on(&table);
            }
            Some(banquet::Taken::Woke(pack)) => {
                if let Some(home) = self.packs.get(&pack).map(|b| b.home) {
                    self.stand_pack(&pack, home, true);
                }
            }
            None => {}
        }
        true
    }

    pub fn def(&self) -> &DungeonDef {
        &self.def
    }

    pub fn name(&self) -> &str {
        &self.def.name
    }

    /// **Committed space** (design §4): there is no Town Portal inside a dungeon.
    /// The driver rejects `begin_extraction` while a player is `InDungeon`.
    pub fn town_portal_allowed(&self) -> bool {
        false
    }

    // --- occupancy -------------------------------------------------------

    /// Place a player at the entrance (floor 0). Returns their spawn position.
    /// The driver calls this for each member of the entering group.
    pub fn enter(&mut self, player_id: &str) -> Position {
        let e = &self.def.entrances[0];
        let pos = cell_center(e.x, e.y);
        // Arrive DISARMED. The door you came in by is also a way out
        // ([`Self::at_exit_for`]), so without this you would turn round and leave in
        // the same tick you entered.
        self.occupants.insert(
            player_id.to_string(),
            Occupant { floor: e.floor, pos, arrived_on: Some((e.x, e.y)), party_level: 0, facing: (0.0, 0.0) },
        );
        pos
    }

    /// Record the level of `player_id`'s lowest hero, for `reach_level`.
    pub fn set_party_level(&mut self, player_id: &str, level: u32) {
        if let Some(o) = self.occupants.get_mut(player_id) {
            o.party_level = level;
        }
    }

    /// Whether every boss on `floor` is dead.
    pub fn bosses_beaten(&self, floor: usize) -> bool {
        self.def.bosses_on(floor).all(|b| self.active.contains(b))
    }

    /// Whether `floor`'s way on is open to `player_id`: its bosses are dead and their
    /// party has reached its level. Judged per party, so one party can go on and leave
    /// another behind.
    pub fn way_on_open(&self, player_id: &str, floor: usize) -> bool {
        let goals = self.def.floor_goals(floor);
        let level = self.occupants.get(player_id).map_or(0, |o| o.party_level);
        (!goals.beat_boss || self.bosses_beaten(floor))
            && goals.reach_level.is_none_or(|l| level >= l)
            && (goals.survive.is_none() || self.held.contains(&floor))
            && (!goals.hunt_elites || self.elites_left(floor) == 0)
    }

    /// Whether `(floor, x, y)` is part of a way on that is shut to `player_id`.
    fn shut_to(&self, player_id: &str, floor: usize, x: usize, y: usize) -> bool {
        self.def.floor_goals(floor).gates()
            && self.def.is_way_on(floor, x, y)
            && !self.way_on_open(player_id, floor)
    }

    /// Ticks left on `floor`'s clock at world tick `now`, once it has started. A level
    /// above a floor's last reads the floor's clock (DG-35).
    pub fn clock_left(&self, floor: usize, now: u64, tick_ms: u64) -> Option<u64> {
        let floor = self.def.last_level(floor);
        let goals = self.def.floor_goals(floor);
        let limit = limit_ticks(goals.time_limit.or(goals.survive)?, tick_ms);
        let started = *self.floor_clock.get(&floor)?;
        Some(limit.saturating_sub(now.saturating_sub(started)))
    }

    /// Whether `player_id` has reached `floor`'s way on, so its clock no longer holds them.
    pub fn beat_the_clock(&self, player_id: &str, floor: usize) -> bool {
        self.beat_clock.contains(&(player_id.to_string(), floor))
    }

    /// Advance the timed floors' clocks to world tick `now` and return who ran out of
    /// time: everyone still on a timed floor whose clock has reached zero and who has not
    /// reached its way on. Each of those is a TPK.
    ///
    /// A survive floor's clock starts the same way, and when it runs out the floor is held:
    /// its way on opens and the packs it sent go home, but for those that hunt for good.
    ///
    /// A floor of several levels (DG-35) has one clock, kept by its last level. An escape
    /// clock starts on whichever level the group reaches first and holds every level; a
    /// hold starts on the last level, where its waves are.
    pub fn tick_floor_clocks(&mut self, now: u64, tick_ms: u64) -> Vec<String> {
        let def = Arc::clone(&self.def);
        let mut out = Vec::new();
        let mut held = Vec::new();
        for (pid, o) in &self.occupants {
            let last = def.last_level(o.floor);
            let goals = def.floor_goals(last);
            let Some(secs) = goals.time_limit.or(goals.survive) else { continue };
            if goals.survive.is_some() && o.floor != last {
                continue;
            }
            let started = *self.floor_clock.entry(last).or_insert(now);
            let over = now.saturating_sub(started) >= limit_ticks(secs, tick_ms);
            if over && goals.survive.is_some() {
                held.push(last);
            }
            if over && goals.time_limit.is_some() && !self.beat_clock.contains(&(pid.clone(), last)) {
                out.push(pid.clone());
            }
        }
        for floor in held {
            if self.held.insert(floor) {
                let from = self.returning.hunts_from;
                for b in self.packs.values_mut().filter(|b| b.floor == floor) {
                    b.summoned = from > 0 && b.returns >= from;
                }
            }
        }
        self.start_over_what_was_left();
        out.sort();
        out
    }

    /// A hold is only held by somebody standing on it: once everyone has left a survive
    /// floor its clock is gone, and starts again from the top when one of them comes back.
    fn start_over_what_was_left(&mut self) {
        let def = Arc::clone(&self.def);
        let left: Vec<usize> = self
            .floor_clock
            .keys()
            .copied()
            .filter(|f| def.floor_goals(*f).survive.is_some() && !self.held.contains(f))
            .filter(|f| !self.occupants.values().any(|o| o.floor == *f))
            .collect();
        for floor in left {
            self.floor_clock.remove(&floor);
            self.waves_sent.remove(&floor);
            for b in self.packs.values_mut().filter(|b| b.floor == floor) {
                b.summoned = false;
            }
        }
    }

    /// Whether `player` leaving `from` for `to` beats a floor (DG-36): true the first time
    /// they go down from a floor's last level, never for a shop, and never again for that
    /// floor.
    pub fn clears_floor(&mut self, player: &str, from: usize, to: usize) -> bool {
        to > from
            && self.def.hidden_floor() != Some(to)
            && self.def.last_level(from) == from
            && self.def.grids.get(from).is_some_and(|g| !g.shop)
            && self.cleared.insert((player.to_string(), from))
    }

    /// `player` leaving by an authored exit of a floor whose way on is open finishes that
    /// floor, which is the only way the bottom one is ever finished. The door they came in
    /// by finishes nothing. Returns the floor, the first time.
    pub fn clears_by_exit(&mut self, player: &str) -> Option<usize> {
        let o = self.occupants.get(player)?;
        let (floor, (x, y)) = (o.floor, cell_of(o.pos)?);
        let authored = self.def.exits.iter().any(|e| (e.floor, e.x, e.y) == (floor, x, y));
        (authored && self.finish_floor(player, floor)).then_some(floor)
    }

    /// `player` going home from wherever they stand, the last boss being down on `floor`.
    pub fn clears_by_ending(&mut self, player: &str, floor: usize) -> bool {
        self.finish_floor(player, floor)
    }

    fn finish_floor(&mut self, player: &str, floor: usize) -> bool {
        self.def.last_level(floor) == floor
            && !self.def.grids[floor].shop
            && self.def.hidden_floor() != Some(floor)
            && self.way_on_open(player, floor)
            && self.cleared.insert((player.to_string(), floor))
    }

    /// The deepest floor `player` has finished, from 1; 0 for none.
    pub fn deepest_cleared(&self, player: &str) -> usize {
        self.cleared
            .iter()
            .filter(|(p, _)| p == player)
            .map(|(_, floor)| self.def.depth_of(*floor))
            .max()
            .unwrap_or(0)
    }

    /// How many floors stand above shop `floor`, not counting other shops or a floor's
    /// lower levels: what its prices mark up by.
    pub fn depth_of_shop(&self, floor: usize) -> usize {
        self.def.grids.iter().take(floor).filter(|g| !g.shop && !g.continues).count()
    }

    /// Whether survive floor `floor` has been held.
    pub fn floor_held(&self, floor: usize) -> bool {
        self.held.contains(&floor)
    }

    /// Whether somebody is holding out on `floor` right now.
    pub fn is_under_siege(&self, floor: usize) -> bool {
        self.floor_clock.contains_key(&floor) && self.def.floor_goals(floor).survive.is_some() && !self.held.contains(&floor)
    }

    /// Send every survive floor's waves that are due by world tick `now` (DG-32): the
    /// first as the floor's clock starts, then one every `w.every_secs`. A wave is the
    /// `w.packs` packs that can walk to the party soonest, standing ones before beaten
    /// ones, which get back up for it. Returns how many packs were sent.
    pub fn send_waves(&mut self, now: u64, tick_ms: u64, w: &Waves) -> usize {
        let def = Arc::clone(&self.def);
        let every = limit_ticks(w.every_secs, tick_ms).max(1);
        let mut floors: Vec<usize> = self
            .floor_clock
            .keys()
            .copied()
            .filter(|f| def.floor_goals(*f).survive.is_some() && !self.held.contains(f))
            .collect();
        floors.sort_unstable();
        let mut sent = 0;
        for floor in floors {
            let due = now.saturating_sub(self.floor_clock[&floor]) / every + 1;
            if self.waves_sent.get(&floor).is_some_and(|n| *n >= due) {
                continue;
            }
            let players: Vec<Position> =
                self.occupants.values().filter(|o| o.floor == floor).map(|o| o.pos).collect();
            if players.is_empty() {
                continue;
            }
            self.waves_sent.insert(floor, due);
            let field = self.walk_field(floor, &players);
            let steps = |p: Position| cell_of(p).and_then(|c| field.get(&c).copied());
            let mut picks: Vec<(bool, u32, Id)> = self
                .packs
                .iter()
                .filter(|(_, b)| b.floor == floor && !b.summoned)
                .filter_map(|(id, b)| {
                    let beaten = self.active.contains(id);
                    if beaten
                        && (!self.fallen.contains_key(id)
                            || players.iter().any(|p| p.distance_to(&b.home) <= w.clear_of))
                    {
                        return None;
                    }
                    Some((beaten, steps(if beaten { b.home } else { b.pos })?, id.clone()))
                })
                .collect();
            picks.sort();
            for (beaten, _, id) in picks.into_iter().take(w.packs) {
                if beaten {
                    self.stand_up(&id);
                }
                if let Some(b) = self.packs.get_mut(&id) {
                    *b = PackBody { hunting: true, summoned: true, goal: None, rest_until: 0, ..*b };
                }
                sent += 1;
            }
        }
        sent
    }

    /// Steps from the nearest of `from` to every cell of `floor` a pack can walk.
    fn walk_field(&self, floor: usize, from: &[Position]) -> HashMap<(usize, usize), u32> {
        let mut dist = HashMap::new();
        let mut queue = std::collections::VecDeque::new();
        for c in from.iter().filter_map(|p| cell_of(*p)) {
            if dist.insert(c, 0).is_none() {
                queue.push_back(c);
            }
        }
        while let Some((x, y)) = queue.pop_front() {
            let d = dist[&(x, y)];
            for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                if nx < 0 || ny < 0 {
                    continue;
                }
                let n = (nx as usize, ny as usize);
                if !dist.contains_key(&n) && self.walkable(floor, cell_center(n.0, n.1)) {
                    dist.insert(n, d + 1);
                    queue.push_back(n);
                }
            }
        }
        dist
    }

    /// The way to the nearest of `near`: straight at one in plain sight, or else one cell down
    /// the walk to them, if that is no more than `furthest` cells.
    fn way_to(
        &self,
        body: &PackBody,
        near: Vec<Position>,
        furthest: f64,
        fields: &mut HashMap<usize, HashMap<(usize, usize), u32>>,
    ) -> Option<Position> {
        let direct = near
            .iter()
            .filter(|p| self.in_sight(body.floor, body.pos, **p))
            .min_by(|a, b| a.distance_to(&body.pos).total_cmp(&b.distance_to(&body.pos)));
        if let Some(p) = direct {
            return Some(*p);
        }
        if near.is_empty() {
            return None;
        }
        let field = fields.entry(body.floor).or_insert_with(|| self.walk_field(body.floor, &near));
        let (x, y) = cell_of(body.pos)?;
        let here = *field.get(&(x, y)).filter(|d| f64::from(**d) <= furthest)?;
        [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .filter_map(|(dx, dy)| {
                let n = ((x as i64 + dx).try_into().ok()?, (y as i64 + dy).try_into().ok()?);
                Some((*field.get(&n)?, n))
            })
            .filter(|(d, _)| *d < here)
            .min()
            .map(|(_, (nx, ny))| cell_center(nx, ny))
    }

    pub fn remove(&mut self, player_id: &str) -> Option<Occupant> {
        self.occupants.remove(player_id)
    }

    pub fn occupant(&self, player_id: &str) -> Option<&Occupant> {
        self.occupants.get(player_id)
    }

    pub fn occupants(&self) -> impl Iterator<Item = (&String, &Occupant)> {
        self.occupants.iter()
    }

    /// No one left inside — the driver despawns the instance (per-entry-fresh, so
    /// nothing persists; contrast SC-3's hibernating overworld shards).
    pub fn is_empty(&self) -> bool {
        self.occupants.is_empty()
    }

    /// Update a player's floor/position (after a validated move). No-op if absent.
    /// Leaving the cell a stair delivered them onto re-arms that stair.
    /// Point `player_id` the way their last move would have.
    pub fn set_facing(&mut self, player_id: &str, facing: (f64, f64)) {
        if let Some(o) = self.occupants.get_mut(player_id) {
            o.facing = facing;
        }
    }

    pub fn set_pos(&mut self, player_id: &str, floor: usize, pos: Position) {
        if let Some(o) = self.occupants.get_mut(player_id) {
            o.floor = floor;
            o.pos = pos;
            if o.arrived_on.is_some() && o.arrived_on != cell_of(pos) {
                o.arrived_on = None;
            }
        }
    }

    /// Place a player at a stair's far end and disarm that stair until they step off
    /// it, so arriving does not immediately send them back.
    pub fn take_stair(&mut self, player_id: &str, floor: usize, pos: Position) {
        if let Some(o) = self.occupants.get_mut(player_id) {
            if floor > o.floor && self.def.hidden_floor() != Some(floor) {
                self.beat_clock.insert((player_id.to_string(), o.floor));
            }
            o.floor = floor;
            o.pos = pos;
            o.arrived_on = cell_of(pos);
        }
    }

    /// The stair under `player_id` right now, unless it is the one that just delivered
    /// them. See [`Occupant::arrived_on`] — without this a one-cell-wide corridor
    /// bounces a player between floors forever, because a single move step never
    /// leaves the arrival cell.
    pub fn stair_dest_for(&self, player_id: &str) -> Option<(usize, Position)> {
        let o = self.occupants.get(player_id)?;
        if o.arrived_on.is_some() && o.arrived_on == cell_of(o.pos) {
            return None;
        }
        let (x, y) = cell_of(o.pos)?;
        if self.shut_to(player_id, o.floor, x, y) {
            return None;
        }
        self.stair_dest(o.floor, o.pos)
    }

    /// Move the occupant by direction `(dx, dy)` up to `step` tiles on their floor,
    /// **sliding along walls** (axis-separated) so a corridor turn doesn't stick.
    /// Cell-granular collision via [`Self::walkable`] (a closed door blocks; an open
    /// one passes). Updates + returns the new position; `None` if not an occupant.
    /// The driver computes `step = speed × sim_dt` to match overworld feel.
    pub fn try_move(&mut self, player_id: &str, dx: f64, dy: f64, step: f64) -> Option<Position> {
        let occ = *self.occupants.get(player_id)?;
        let (floor, cur) = (occ.floor, occ.pos);
        let prev_arrived = occ.arrived_on;
        let mag = (dx * dx + dy * dy).sqrt();
        let (nx, ny) = if mag > 1.0 { (dx / mag, dy / mag) } else { (dx, dy) };
        let (nx, ny) = self.led(floor, cur, (nx, ny));
        let full = Position { x: cur.x + nx * step, y: cur.y + ny * step };
        // DG-10: walking into a block SHOVES it, and only then do we ask whether the cell
        // is walkable — so the push and the step into the vacated cell are one move rather
        // than two, which is what makes shoving feel like walking rather than a verb.
        // Along the dominant axis only: a diagonal nudge must not slide a block sideways
        // out from under the player's intent.
        // It is the hero's front that touches: a delve's hero is stopped by its width, so its
        // middle never gets as far as the block.
        let front = if self.def.delve && mag > 0.0 { meld_proto::delve::BODY_RADIUS } else { 0.0 };
        let touch = if nx.abs() > ny.abs() {
            Position { x: full.x + nx.signum() * front, y: full.y }
        } else {
            Position { x: full.x, y: full.y + ny.signum() * front }
        };
        if let (Some((cx, cy)), Some((tx, ty))) = (cell_of(cur), cell_of(touch)) {
            if self.block_at(floor, tx, ty).is_some() {
                let (dxc, dyc) = (tx as i32 - cx as i32, ty as i32 - cy as i32);
                if dxc.abs() + dyc.abs() == 1 {
                    self.push_block(floor, tx, ty, dxc, dyc);
                }
            }
        }
        // Your own cell never blocks you: a mover can shut under a party, and a step is a
        // fraction of a cell. `delve::slide` carries the same rule for the client.
        let here = cell_of(cur);
        let open_to = |p: Position| {
            self.walkable(floor, p)
                && !cell_of(p).is_some_and(|(x, y)| self.shut_to(player_id, floor, x, y))
        };
        let passable = |p: Position| open_to(p) || (here.is_some() && cell_of(p) == here);
        let dest = if self.def.delve {
            // A delve's hero has a width, so no part of it hangs into a wall (DG-11).
            let open = |x: i64, y: i64| x >= 0 && y >= 0 && open_to(cell_center(x as usize, y as usize));
            let (x, y) = meld_proto::delve::slide(
                (cur.x, cur.y),
                (full.x - cur.x, full.y - cur.y),
                open,
            );
            Position { x, y }
        } else if passable(full) {
            full
        } else {
            // Slide: keep whichever single-axis component clears a wall.
            let sx = Position { x: full.x, y: cur.y };
            let sy = Position { x: cur.x, y: full.y };
            if passable(sx) {
                sx
            } else if passable(sy) {
                sy
            } else {
                cur
            }
        };
        // Keep the stair disarmed while the move stays inside the arrival cell; a
        // step is a fraction of a cell, so clearing it here unconditionally would put
        // the ping-pong straight back.
        let arrived_on = prev_arrived.filter(|c| Some(*c) == cell_of(dest));
        let facing = if mag > 1e-6 { (nx, ny) } else { occ.facing };
        self.occupants.insert(player_id.to_string(), Occupant { floor, pos: dest, arrived_on, facing, ..occ });
        Some(dest)
    }

    // --- difficulty ------------------------------------------------------

    /// The effective distance to scale a `floor`'s mobs / traps / rolled loot by:
    /// `level + floor × depth_step` (design §6). Deeper = harder *and* richer.
    pub fn effective_distance(&self, floor: usize) -> i64 {
        // A floor that states its levels is as deep as the middle of them, wherever the
        // entrance stood (DG-11).
        match self.def.grids.get(floor).and_then(|g| g.levels) {
            Some([lo, hi]) if self.level_distance > 0.0 => self.distance_for_level((lo + hi) / 2),
            _ => self.level + floor as i64 * self.depth_step,
        }
    }

    // --- spatial queries -------------------------------------------------

    /// Is `pos` on `floor` walkable? `Floor` cells are, unless occupied by a
    /// *closed* door/gate. Walls, void, and off-grid are not. Traps are walkable
    /// (a hazard, not a barrier).
    pub fn walkable(&self, floor: usize, pos: Position) -> bool {
        let Some(grid) = self.def.grids.get(floor) else { return false };
        let Some((x, y)) = cell_of(pos) else { return false };
        if x >= grid.width || y >= grid.height {
            return false;
        }
        let cell = grid.at(x, y);
        if cell.tile != Tile::Floor {
            return false;
        }
        // A block blocks where it STANDS, not where it was authored — it is the one thing
        // down here that moves, so the grid cell is only its starting point.
        if self.block_at(floor, x, y).is_some() || self.banquet.as_ref().is_some_and(|b| b.floor == floor && b.is_table((x, y))) {
            return false;
        }
        if self.echoes_on(floor).is_some_and(|e| e.shut((x, y))) {
            return false;
        }
        match &cell.object {
            None => true,
            Some(id) => match self.def.objects.get(id) {
                Some(k) if k.is_barrier() => self.open.contains(id),
                // Its authored cell is ordinary floor once it has been pushed off.
                Some(ObjectKind::Skin { .. }) => self.skin_parted(floor, x, y),
                Some(ObjectKind::Dark) => self.dark_parted(floor, x, y),
                _ => true,
            },
        }
    }

    /// Advance the dungeon's clocks (DG-10). Driven by the world tick, so it is
    /// deterministic and replayable — no wall-clock, like everything else in here.
    ///
    /// Returns the barriers that changed state, which for a timer is usually a MOVER
    /// shutting: the one place in this engine where the way through closes on its own.
    pub fn tick_timers(&mut self, now: u64) -> Vec<Id> {
        let def = Arc::clone(&self.def);
        let mut touched = false;
        for (id, kind) in &def.objects {
            let ObjectKind::Timer { ticks, started_by } = kind else { continue };
            // Start the clock the first tick after its trigger has fired.
            if !self.timer_started.contains_key(id) {
                if self.active.contains(started_by) {
                    self.timer_started.insert(id.clone(), now);
                } else {
                    continue;
                }
            }
            let started = self.timer_started[id];
            let running = now.saturating_sub(started) < *ticks as u64;
            // ⚠️ A TIMER IS THE ONE THING THAT LEAVES `active`. Everything else in that
            // set is monotone and the solvability search depends on it — which is exactly
            // why validation lets only a MOVER name a timer, and keeps one out of `seq`.
            if running {
                touched |= self.active.insert(id.clone());
            } else {
                touched |= self.active.remove(id);
            }
        }
        if touched {
            self.reeval()
        } else {
            Vec::new()
        }
    }

    /// The block standing on `(floor, x, y)`, if any.
    pub fn block_at(&self, floor: usize, x: usize, y: usize) -> Option<&Id> {
        self.blocks.iter().find(|(_, at)| **at == (floor, x, y)).map(|(id, _)| id)
    }

    /// Where every block currently stands — for the driver's snapshot.
    pub fn block_positions(&self) -> impl Iterator<Item = (&Id, (usize, usize, usize))> {
        self.blocks.iter().map(|(id, at)| (id, *at))
    }

    /// Try to shove the block on `(floor, x, y)` one cell along `(dxc, dyc)`.
    ///
    /// Returns true if it moved. The cell beyond has to be ordinary walkable floor with no
    /// other block on it — a block cannot be pushed into a wall, a shut door, or its
    /// fellow, and there is nobody on the far side to be crushed because a dungeon's
    /// occupants are all pushing from this one.
    fn push_block(&mut self, floor: usize, x: usize, y: usize, dxc: i32, dyc: i32) -> bool {
        let Some(id) = self.block_at(floor, x, y).cloned() else { return false };
        let (Ok(tx), Ok(ty)) = (usize::try_from(x as i32 + dxc), usize::try_from(y as i32 + dyc))
        else {
            return false;
        };
        let lump = self.alive.as_ref().is_some_and(|g| g.is_lump(&id));
        if let Some(other) = self.block_at(floor, tx, ty).cloned() {
            if let Some(g) = self.alive.as_mut().filter(|g| lump && g.is_lump(&other)) {
                g.join((tx, ty), &mut self.blocks);
                return true;
            }
            return false;
        }
        // `walkable` already answers walls, void, shut barriers and the block itself.
        if !self.walkable(floor, cell_center(tx, ty)) {
            return false;
        }
        self.blocks.insert(id, (floor, tx, ty));
        if let Some(g) = self.alive.as_mut().filter(|_| lump) {
            g.shoved(self.ticked);
        }
        // Landing on a plate PRESSES it — that is the whole reason to shove one, and it is
        // how a lone player answers a gate authored for three bodies.
        if let Some(obj) = self.def.grids[floor].at(tx, ty).object.clone() {
            if matches!(self.def.objects.get(&obj), Some(ObjectKind::Plate { .. })) {
                self.activate(&obj);
            }
        }
        true
    }

    /// The object id on a cell, if any (an emitter to activate, a stair to take…).
    pub fn object_at(&self, floor: usize, pos: Position) -> Option<&Id> {
        let grid = self.def.grids.get(floor)?;
        let (x, y) = cell_of(pos)?;
        if x >= grid.width || y >= grid.height {
            return None;
        }
        grid.at(x, y).object.as_ref()
    }

    /// Is the player standing on an end-exit cell (→ back to the overworld entry)?
    pub fn at_exit(&self, floor: usize, pos: Position) -> bool {
        let Some((x, y)) = cell_of(pos) else { return false };
        self.def.ways_home(floor).any(|e| (e.x, e.y) == (x, y))
    }

    /// Whether `player_id` is standing on a way out right now — an authored exit, or
    /// the entrance they came in by.
    ///
    /// The door you walked in through stays open. A dungeon refuses Town Portal
    /// ([`Self::town_portal_allowed`]), so otherwise the only ways out are the far
    /// exit or dying, and a player who could not find the exit had to throw the run
    /// away. Turning back is not a reward — you leave with exactly what you are
    /// carrying — it just stops being lost from being fatal.
    ///
    /// Suppressed on the cell they arrived on, so entering does not fire instantly.
    /// See [`Occupant::arrived_on`].
    pub fn at_exit_for(&self, player_id: &str) -> bool {
        let Some(o) = self.occupants.get(player_id) else { return false };
        if o.arrived_on.is_some() && o.arrived_on == cell_of(o.pos) {
            return false;
        }
        if cell_of(o.pos).is_some_and(|(x, y)| self.shut_to(player_id, o.floor, x, y)) {
            return false;
        }
        self.at_exit(o.floor, o.pos)
    }

    /// If `pos` on `floor` is a stair endpoint, the paired endpoint's
    /// `(floor, centre)` — the destination of "go up/down stairs". Transition is on
    /// contact (like the overworld portal); the driver moves the avatar there.
    pub fn stair_dest(&self, floor: usize, pos: Position) -> Option<(usize, Position)> {
        let (x, y) = cell_of(pos)?;
        let (df, dx, dy) = self.stair_links.get(&(floor, x, y))?;
        if !self.crack_open && self.object_at(floor, pos).is_some_and(|id| id == CRACK) {
            return None;
        }
        Some((*df, cell_center(*dx, *dy)))
    }

    // --- puzzle state ----------------------------------------------------

    /// Mark an emitter active (a reached lever/plate/key/pedestal, or a defeated
    /// boss) and re-open any barrier whose condition now holds. Returns the barrier
    /// ids that newly opened (for the driver to broadcast). No-op for non-emitters
    /// or an already-active id.
    pub fn activate(&mut self, id: &str) -> Vec<Id> {
        if let Some(rabbit) = self.rabbit.as_ref().filter(|r| r.boss == id).map(|r| r.id.clone()) {
            self.active.insert(rabbit);
        }
        let is_emitter = self.def.objects.get(id).is_some_and(|k| k.activates_on_reach() && !k.is_railway() && !k.is_growth() && !k.is_banquet());
        if !is_emitter {
            return Vec::new();
        }
        // A PEDESTAL wants something set down on it. Standing there empty-handed does
        // nothing — and it must not even count as a PRESS, or a `seq` could be advanced by
        // walking over an idol socket you cannot use. Mirrors the solvability search's own
        // rule (`meld_dungeon::validate::solvable`), which skips a reached-but-unfed
        // pedestal until its key is in hand.
        if let Some(ObjectKind::Pedestal { wants }) = self.def.objects.get(id) {
            if !self.active.contains(wants) {
                return Vec::new();
            }
        }
        // ⚠️ AN ALREADY-ACTIVE EMITTER STILL COUNTS AS A PRESS, and it has to.
        //
        // This used to return early on `active.contains(id)`, which was invisible while
        // `seq` meant `all` and became a SOFT-LOCK the moment ordering was enforced: a
        // party that walked P3-P2-P1 could never produce P1-P2-P3 in the log, re-walking
        // the plates did nothing, and a dungeon takes no Town Portal — so the only way
        // out of a guessed-wrong combination would have been to die. A combination lock
        // must be retryable.
        //
        // The trigger stays active after its clock runs out, so a missed timed door
        // could never be retried: a press after the clock has run out re-arms it.
        let def = Arc::clone(&self.def);
        for (tid, kind) in &def.objects {
            if let ObjectKind::Timer { started_by, .. } = kind {
                if started_by == id && self.timer_started.contains_key(tid) && !self.active.contains(tid) {
                    self.timer_started.remove(tid);
                }
            }
        }
        // Repeating the SAME press is still a no-op, so standing on a plate and jiggling
        // neither floods the log nor evicts an earlier press. That dedupe is what makes
        // the cap below a safety net rather than something a player can walk into.
        if self.activation_order.last().map(String::as_str) == Some(id) {
            return Vec::new();
        }
        self.switch_on(id)
    }

    fn switch_on(&mut self, id: &str) -> Vec<Id> {
        self.activation_order.push(id.to_string());
        if self.activation_order.len() > ACTIVATION_LOG_CAP {
            self.activation_order.remove(0);
        }
        self.active.insert(id.to_string());
        self.reeval()
    }

    /// Convenience: if a cell holds an activatable emitter, activate it. Returns the
    /// newly-opened barriers. (The driver decides *when* — on reach or on interact.)
    pub fn activate_at(&mut self, floor: usize, pos: Position) -> Vec<Id> {
        match self.object_at(floor, pos).cloned() {
            // A boss and a SPAWN are the `activates_on_reach` emitters that do NOT
            // activate on reach. Their active flag means `boss_dead(...)` /
            // `room_clear(...)`, set by the driver when the fight is won — so activating
            // on contact would both suppress the fight (the trigger skips an already-active
            // one) and unlock what it gates for anyone who merely walked up.
            // `activates_on_reach` stays as-is because the solvability validator needs it:
            // one you can reach is one you can beat, so doors behind it are provably
            // openable.
            Some(id)
                if matches!(
                    self.def.objects.get(&id),
                    Some(ObjectKind::Boss { .. } | ObjectKind::Spawn { .. } | ObjectKind::Stray)
                ) =>
            {
                let _ = id;
                Vec::new()
            }
            Some(id) => self.activate(&id),
            None => Vec::new(),
        }
    }

    pub fn is_active(&self, id: &str) -> bool {
        self.active.contains(id)
    }

    /// The pack `id` was beaten at `now_ms`. In a delve it gets up again later; a boss
    /// does not, nor does anything a door is waiting on.
    pub fn fell(&mut self, id: &str, now_ms: u64) {
        let pack = matches!(self.def.objects.get(id), Some(ObjectKind::Spawn { .. } | ObjectKind::Stray));
        let waited_on = self.def.objects.values().filter_map(|k| k.condition()).any(|c| {
            let mut named = Vec::new();
            c.referenced(&mut named);
            named.iter().any(|(other, _)| other == id)
        });
        let at = self.def.placements.iter().find(|p| p.id == id).map(|p| p.floor);
        if let Some(c) = self.cradle.as_mut().filter(|c| pack && at == Some(c.floor)) {
            c.beaten(id);
        }
        let floor = at.map(|f| self.def.last_level(f));
        let hunted = self.has_elite(id) && floor.is_some_and(|f| self.def.floor_goals(f).hunt_elites);
        let once = self.banquet.as_ref().is_some_and(|b| b.is_under_the_table(id));
        if self.def.delve && pack && !waited_on && !hunted && !once {
            self.fallen.insert(id.to_string(), now_ms);
        }
    }

    /// Where each elite still standing on `floor` is, on any of its levels.
    fn elites_up(&self, floor: usize) -> impl Iterator<Item = (usize, Position)> + '_ {
        let span = self.def.floor_span(floor);
        self.def
            .placements
            .iter()
            .filter(move |p| span.contains(&p.floor) && self.has_elite(&p.id) && !self.active.contains(&p.id))
            .map(|p| self.packs.get(&p.id).map_or((p.floor, cell_center(p.x, p.y)), |b| (b.floor, b.pos)))
    }

    /// The elites on `floor` still standing, for a hunt (DG-219).
    pub fn elites_left(&self, floor: usize) -> usize {
        self.elites_up(floor).count()
    }

    /// Which way the nearest elite on `floor` is from `player_id`, as the floor map is drawn:
    /// `north-east`, or `level 2` when none is left on the level they are on.
    pub fn way_to_elite(&self, player_id: &str, floor: usize) -> Option<String> {
        let o = self.occupants.get(player_id)?;
        let here = self.elites_up(floor).filter(|(level, _)| *level == o.floor).map(|(_, at)| at);
        if let Some(at) = here.min_by(|a, b| a.distance_to(&o.pos).total_cmp(&b.distance_to(&o.pos))) {
            return Some(bearing(at.x - o.pos.x, at.y - o.pos.y).to_string());
        }
        let level = self.elites_up(floor).map(|(level, _)| level).min_by_key(|l| l.abs_diff(o.floor))?;
        Some(format!("level {}", self.def.place_of(level).1))
    }

    /// Stand up every pack that fell `after_ms` ago or longer, except where a player is
    /// within `clear_of` cells: nothing appears on top of the party. Returns how many.
    pub fn respawn(&mut self, now_ms: u64, after_ms: u64, clear_of: f64) -> usize {
        if self.fallen.is_empty() {
            return 0;
        }
        let due: Vec<Id> = self
            .fallen
            .iter()
            .filter(|(_, at)| now_ms.saturating_sub(**at) >= after_ms)
            .map(|(id, _)| id.clone())
            .filter(|id| {
                !self.def.placements.iter().filter(|p| p.id == *id).any(|p| {
                    let at = Position::new(p.x as f64 + 0.5, p.y as f64 + 0.5);
                    self.occupants
                        .values()
                        .any(|o| o.floor == p.floor && o.pos.distance_to(&at) <= clear_of)
                })
            })
            .collect();
        for id in &due {
            self.stand_up(id);
        }
        due.len()
    }

    pub fn is_open(&self, id: &str) -> bool {
        self.open.contains(id)
    }

    /// The armed traps on a floor that have rigged the room round them, with the kind of each:
    /// the same ones all descent, until they are disarmed. `chance` is each kind's own.
    pub fn rigged(&self, floor: usize, chance: impl Fn(&str) -> f64) -> Vec<(&Id, &str, Position)> {
        self.def
            .placements
            .iter()
            .filter(|p| p.floor == floor && self.traps.get(&p.id) == Some(&TrapState::Armed))
            .filter_map(|p| match self.def.objects.get(&p.id) {
                Some(ObjectKind::Trap { kind, .. }) => Some((&p.id, kind.as_str(), cell_center(p.x, p.y))),
                _ => None,
            })
            .filter(|(id, kind, _)| {
                ((mix(self.seed, id, DRAW_OF_RIGGING) >> 11) as f64 / (1u64 << 53) as f64) < chance(kind)
            })
            .collect()
    }

    /// Every pack in the dungeon that walks, beaten or not.
    pub fn packs(&self) -> impl Iterator<Item = (&Id, &PackBody)> {
        self.packs.iter()
    }

    /// The body of delve pack `id`, if it is one.
    pub fn pack(&self, id: &str) -> Option<&PackBody> {
        self.packs.get(id)
    }

    /// Stand pack `id` at `pos`, beaten before or not, on somebody's trail or not. For tests
    /// and `MELD_DELVE_FLOOR`.
    pub fn stand_pack(&mut self, id: &str, pos: Position, hunting: bool) {
        self.active.remove(id);
        self.fallen.remove(id);
        if let Some(b) = self.packs.get_mut(id) {
            (b.pos, b.home, b.hunting, b.goal) = (pos, pos, hunting, None);
        }
    }

    /// Pin standing pack `id` where it is until tick `until` (`CL-4`, a Psyker's
    /// telekinesis). A pack already in a fight, or summoned by a survive floor's wave, is not
    /// pinned: a wave that could be held off by one cast is not a wave.
    pub fn pin_pack(&mut self, id: &str, until: u64) -> bool {
        if self.active.contains(id) {
            return false;
        }
        match self.packs.get_mut(id) {
            Some(b) if !b.summoned => {
                b.pinned_until = until;
                b.hunting = false;
                b.goal = None;
                true
            }
            _ => false,
        }
    }

    pub fn packs_pinned(&self, now: u64) -> usize {
        self.packs.values().filter(|b| b.pinned_until > now).count()
    }

    pub fn pinned(&self, id: &str, now: u64) -> bool {
        self.packs.get(id).is_some_and(|b| b.pinned_until > now)
    }

    /// Move every standing delve pack one tick of `dt` seconds (DG-19): toward the
    /// nearest player it can see, or around its spawn cell. `frozen` packs are in a fight
    /// and hold still. Pure: the wander goals are drawn from this copy's seed and `now`.
    pub fn step_packs(&mut self, now: u64, dt: f64, cfg: &PackStep, quarry: &[Quarry], frozen: &HashSet<Id>) {
        let ids: Vec<Id> = self
            .packs
            .iter()
            .filter(|(id, b)| !self.active.contains(*id) && !frozen.contains(*id) && b.pinned_until <= now)
            .filter(|(id, _)| !self.is_the_rabbit(id))
            .map(|(id, _)| id.clone())
            .collect();
        let mut fields = HashMap::new();
        let mut to_a_fight = HashMap::new();
        for id in ids {
            let body = self.packs[&id];
            if id == STRAY {
                self.step_stray(body, dt, &cfg.stray, quarry);
                continue;
            }
            if let Some(from) = self.flees_from(&id, &body, now, cfg, quarry) {
                let next = self.run_from(&body, from, cfg.flight.speed * dt);
                self.packs.insert(id, next);
                continue;
            }
            let sits = self.sits(&id);
            let siege = self.is_under_siege(body.floor);
            let sight = if siege { cfg.sight * cfg.hold.sight_mult } else { cfg.sight };
            let seen = if body.summoned {
                let near = |q: &&Quarry| q.floor == body.floor && ((siege && cfg.waves_pile_in) || !q.fighting);
                self.way_to(&body, quarry.iter().filter(near).map(|q| q.pos).collect(), f64::INFINITY, &mut fields)
            } else {
                quarry
                .iter()
                .filter(|q| q.floor == body.floor && !q.fighting)
                .map(|q| (q, q.pos.distance_to(&body.pos)))
                .filter(|(q, d)| *d <= if sits && !body.hunting { cfg.seated_sight } else { sight } * q.sight_mult && self.in_sight(body.floor, body.pos, q.pos))
                // Until it is after somebody it only looks the way it faces, which is what lets a
                // party come up behind it (DG-122).
                .filter(|(q, _)| body.hunting || !meld_world::is_behind(&body.pos, body.facing, &q.pos))
                .filter(|(q, _)| q.pos.distance_to(&body.home) <= cfg.chase_leash)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(q, _)| q.pos)
                .or_else(|| {
                    // Whoever it was after is held up by another pack, so it knows where they are.
                    let fights = quarry.iter().filter(|q| q.fighting && q.floor == body.floor);
                    let near: Vec<Position> = fights.map(|q| q.pos).collect();
                    let in_reach = near.iter().any(|p| p.distance_to(&body.home) <= cfg.chase_leash);
                    (body.hunting && in_reach).then(|| self.way_to(&body, near, cfg.chase_leash, &mut to_a_fight))?
                })
            };
            let mut next = body;
            next.hunting = seen.is_some() || body.summoned;
            let at_a_fight = quarry
                .iter()
                .filter(|q| q.floor == body.floor)
                .map(|q| (q.fighting, q.pos.distance_to(&body.pos)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .is_some_and(|(fighting, d)| fighting && d <= cfg.keeps_off);
            let (goal, speed) = match seen {
                Some(_) if at_a_fight => (None, 0.0),
                Some(target) => {
                    let near = |q: &&Quarry| q.floor == body.floor && q.pos.distance_to(&body.pos) <= cfg.slow_within;
                    let slow = quarry.iter().filter(near).map(|q| q.slow).fold(1.0, f64::min);
                    (Some(target), slow * if siege { cfg.hold.speed } else { cfg.chase_speed })
                }
                // Its quarry is out of reach for now, in a fight: it waits.
                None if body.summoned => (None, 0.0),
                None => {
                    if body.hunting {
                        next.goal = Some(body.home);
                    }
                    let arrived = next.goal.is_none_or(|g| g.distance_to(&body.pos) < 0.2);
                    if arrived && next.goal.is_some() {
                        next.goal = None;
                        next.rest_until = now + cfg.rest_ticks;
                    }
                    if next.goal.is_none() && now >= next.rest_until && !sits {
                        next.goal = self.wander_goal(&id, &body, now, cfg.leash);
                    }
                    (next.goal, cfg.wander_speed)
                }
            };
            if let Some(g) = goal {
                let (dx, dy) = (g.x - body.pos.x, g.y - body.pos.y);
                let dist = dx.hypot(dy);
                if dist > 1e-6 {
                    let step = (speed * dt).min(dist);
                    let floor = body.floor;
                    let open = |x: i64, y: i64| {
                        x >= 0 && y >= 0 && self.walkable(floor, cell_center(x as usize, y as usize))
                    };
                    let way = self.led(floor, body.pos, (dx / dist, dy / dist));
                    let (x, y) = meld_proto::delve::slide((body.pos.x, body.pos.y), (way.0 * step, way.1 * step), open);
                    let moved = Position { x, y };
                    next.facing = (dx / dist, dy / dist);
                    if moved.distance_to(&body.pos) < step * 0.1 && seen.is_none() {
                        // Walked into a corner it cannot round: choose again.
                        next.goal = None;
                        next.rest_until = now + cfg.rest_ticks;
                    }
                    next.pos = moved;
                }
            }
            self.packs.insert(id, next);
        }
    }

    /// It ignores everyone, and goes home while somebody follows.
    fn step_stray(&mut self, body: PackBody, dt: f64, cfg: &StrayStep, quarry: &[Quarry]) {
        let watched = quarry.iter().any(|q| {
            q.floor == body.floor
                && !q.fighting
                && q.pos.distance_to(&body.pos) <= cfg.watched_from
                && self.in_sight(body.floor, body.pos, q.pos)
        });
        let Some((x, y)) = cell_of(body.pos).filter(|_| watched) else { return };
        let left = |c: &(usize, usize)| self.road_home.get(c).copied().unwrap_or(usize::MAX);
        let next = [(x, y), (x + 1, y), (x.wrapping_sub(1), y), (x, y + 1), (x, y.wrapping_sub(1))]
            .into_iter()
            .min_by_key(left)
            .unwrap_or((x, y));
        let to = cell_center(next.0, next.1);
        let far = to.distance_to(&body.pos);
        let step = cfg.speed * dt;
        if left(&next) == 0 && far <= step {
            self.crack_open = true;
            self.active.insert(STRAY.to_string());
            return;
        }
        let facing = ((to.x - body.pos.x) / far.max(1e-6), (to.y - body.pos.y) / far.max(1e-6));
        let go = step.min(far);
        let pos = Position::new(body.pos.x + facing.0 * go, body.pos.y + facing.1 * go);
        let in_the_way = |q: &Quarry| {
            let near = q.pos.distance_to(&pos);
            q.floor == body.floor && near < cfg.shy && near < q.pos.distance_to(&body.pos)
        };
        if quarry.iter().any(in_the_way) {
            return;
        }
        self.packs.insert(STRAY.to_string(), PackBody { pos, facing, hunting: false, ..body });
    }

    /// Whether the way to the hidden floor has been found.
    pub fn crack_open(&self) -> bool {
        self.crack_open
    }

    /// The player pack `id` runs from, if its floor is coming down and it is a weaker one.
    fn flees_from(&self, id: &str, body: &PackBody, now: u64, cfg: &PackStep, quarry: &[Quarry]) -> Option<Position> {
        let flight = &cfg.flight;
        let last = self.def.last_level(body.floor);
        let limit = self.def.floor_goals(last).time_limit.filter(|_| !body.summoned)?;
        let left = self.clock_left(last, now, flight.tick_ms)? * flight.tick_ms;
        if left >= last_of(limit, flight.shaking_secs, SHAKING_SHARE) || !self.is_weak(id, body.floor, flight.below) {
            return None;
        }
        quarry
            .iter()
            .filter(|q| q.floor == body.floor && !q.fighting && self.in_sight(body.floor, body.pos, q.pos))
            .map(|q| (q.pos, q.pos.distance_to(&body.pos)))
            .filter(|(_, d)| *d <= cfg.sight)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(at, _)| at)
    }

    fn is_weak(&self, id: &str, floor: usize, below: f64) -> bool {
        let Some([lo, hi]) = self.def.grids[floor].levels else { return false };
        self.creature_level(floor, id, 0).is_some_and(|l| f64::from(l) < f64::from(lo) + below * f64::from(hi.saturating_sub(lo)))
    }

    fn run_from(&self, body: &PackBody, from: Position, step: f64) -> PackBody {
        let (dx, dy) = (body.pos.x - from.x, body.pos.y - from.y);
        let dist = dx.hypot(dy).max(1e-6);
        let away = (dx / dist, dy / dist);
        let open = |x: i64, y: i64| x >= 0 && y >= 0 && self.walkable(body.floor, cell_center(x as usize, y as usize));
        let run = [0.0f64, 0.8, -0.8, 1.5, -1.5].map(|turn| {
            let way = (away.0 * turn.cos() - away.1 * turn.sin(), away.0 * turn.sin() + away.1 * turn.cos());
            let (x, y) = meld_proto::delve::slide((body.pos.x, body.pos.y), (way.0 * step, way.1 * step), open);
            (way, Position { x, y })
        });
        let gone = |p: &Position| p.distance_to(&body.pos) >= step * 0.6;
        let (facing, pos) = run.into_iter().find(|(_, p)| gone(p)).unwrap_or((away, body.pos));
        PackBody { pos, facing, hunting: false, goal: Some(body.home), ..*body }
    }

    /// The nearest standing delve pack that is `wanted`, within `reach` cells of `pos` on
    /// `floor` with open floor between the two.
    pub fn pack_touching(
        &self,
        floor: usize,
        pos: Position,
        reach: f64,
        wanted: impl Fn(&Id, &PackBody) -> bool,
    ) -> Option<(&Id, &PackBody)> {
        self.packs
            .iter()
            .filter(|(id, b)| b.floor == floor && !self.active.contains(*id) && wanted(id, b))
            .map(|(id, b)| (id, b, b.pos.distance_to(&pos)))
            .filter(|(_, b, d)| *d <= reach && self.in_sight(floor, b.pos, pos))
            .min_by(|a, b| a.2.total_cmp(&b.2).then_with(|| a.0.cmp(b.0)))
            .map(|(id, b, _)| (id, b))
    }

    /// Open floor all the way from `a` to `b`: no wall or shut door between.
    /// Whether a cell stops the eye: stone, the void past the floor, or a shut door. A
    /// block does not, since it is no taller than a hero.
    fn opaque(&self, floor: usize, x: usize, y: usize) -> bool {
        let Some(grid) = self.def.grids.get(floor) else { return true };
        if x >= grid.width || y >= grid.height {
            return true;
        }
        let cell = grid.at(x, y);
        if cell.tile != Tile::Floor || self.echoes_on(floor).is_some_and(|e| e.sealed((x, y))) {
            return true;
        }
        cell.object
            .as_ref()
            .and_then(|id| self.def.objects.get(id).map(|k| (id, k)))
            .is_some_and(|(id, k)| {
                (k.is_barrier() && !self.open.contains(id)) || (matches!(k, ObjectKind::Skin { .. }) && !self.skin_parted(floor, x, y))
                    || (*k == ObjectKind::Dark && !self.dark_parted(floor, x, y))
            })
    }

    /// The All-Father's floor of this dungeon, if it has one.
    pub fn alive(&self) -> Option<&gathering::Gathering> {
        self.alive.as_ref()
    }

    pub fn alive_mut(&mut self) -> Option<&mut gathering::Gathering> {
        self.alive.as_mut()
    }

    /// Where chest `id` is: where it was put, unless it has got up and run.
    pub fn chest_at(&self, id: &str) -> Option<(usize, Position)> {
        let p = self.def.placements_of(id).next()?;
        let running = self.alive.as_ref().filter(|g| g.full_chest().is_some_and(|c| c == id)).and_then(|g| g.full());
        Some((p.floor, running.map_or_else(|| cell_center(p.x, p.y), |((x, y), _)| Position { x, y })))
    }

    pub fn skin_parted(&self, floor: usize, x: usize, y: usize) -> bool {
        self.alive.as_ref().is_some_and(|g| g.floor == floor && g.parted((x, y)))
    }

    /// One tick of what lives on the All-Father's floor. `free` says who may be dropped on.
    pub fn step_alive(&mut self, now: u64, dt: f64, cfg: &gathering::Living, free: &HashSet<String>) -> Vec<(String, gathering::Mishap)> {
        self.ticked = now;
        let Some(g) = &mut self.alive else { return Vec::new() };
        let people: Vec<gathering::Near<'_>> = self
            .occupants
            .iter()
            .filter(|(_, o)| o.floor == g.floor)
            .map(|(p, o)| gathering::Near { player: p, pos: o.pos, free: free.contains(p) })
            .collect();
        let his_end = self.def.bosses_on(g.floor).all(|b| self.active.contains(b));
        g.step(now, dt, cfg, &people, his_end, &mut self.blocks)
    }

    /// Ometus's floor of this dungeon, if it has one.
    pub fn echoes(&self) -> Option<&echoes::Echoes> {
        self.echoes.as_ref()
    }

    pub fn echoes_mut(&mut self) -> Option<&mut echoes::Echoes> {
        self.echoes.as_mut()
    }

    fn echoes_on(&self, floor: usize) -> Option<&echoes::Echoes> {
        self.echoes.as_ref().filter(|e| e.floor == floor)
    }

    /// One tick of Ometus's floor. Nothing `frozen`, a pack in a fight, is touched.
    pub fn step_echoes(&mut self, now: u64, cfg: &echoes::Pace, free: &HashSet<String>, frozen: &HashSet<Id>) -> Vec<echoes::Mishap> {
        let Some(e) = &mut self.echoes else { return Vec::new() };
        let mut people: Vec<gathering::Near<'_>> = self
            .occupants
            .iter()
            .filter(|(_, o)| o.floor == e.floor)
            .map(|(p, o)| gathering::Near { player: p, pos: o.pos, free: free.contains(p) })
            .collect();
        people.sort_by(|a, b| a.player.cmp(b.player));
        let mut packs: Vec<(Id, Position)> = self
            .packs
            .iter()
            .filter(|(id, b)| b.floor == e.floor && !self.active.contains(*id) && !frozen.contains(*id))
            .map(|(id, b)| (id.clone(), b.pos))
            .collect();
        packs.sort_by(|a, b| a.0.cmp(&b.0));
        e.step(now, cfg, &people, &packs)
    }

    /// Termina's floor of this dungeon, if it has one.
    pub fn railway(&self) -> Option<&railway::Railway> {
        self.railway.as_ref()
    }

    pub fn railway_mut(&mut self) -> Option<&mut railway::Railway> {
        self.railway.as_mut()
    }

    /// One tick of the railway. It opens what it breaks through or solves itself; the rest is
    /// for the driver. Nothing `frozen`, a pack in a fight, is run over.
    pub fn step_railway(&mut self, now: u64, dt: f64, cfg: &railway::Timetable, free: &HashSet<String>, frozen: &HashSet<Id>) -> Vec<railway::Mishap> {
        let Some(r) = &mut self.railway else { return Vec::new() };
        let people: Vec<gathering::Near<'_>> = self
            .occupants
            .iter()
            .filter(|(_, o)| o.floor == r.floor)
            .map(|(p, o)| gathering::Near { player: p, pos: o.pos, free: free.contains(p) })
            .collect();
        let mut packs: Vec<(Id, Position)> = self
            .packs
            .iter()
            .filter(|(id, b)| b.floor == r.floor && !self.active.contains(*id) && !frozen.contains(*id))
            .map(|(id, b)| (id.clone(), b.pos))
            .collect();
        packs.sort_by(|a, b| a.0.cmp(&b.0));
        let out = r.step(now, dt, cfg, &people, &packs);
        for m in &out {
            if let railway::Mishap::Through(id) | railway::Mishap::Solved(id) = m {
                self.switch_on(id);
            }
        }
        out
    }

    /// Nestiph's floor of this dungeon, if it has one.
    pub fn cradle(&self) -> Option<&cradle::Cradle> {
        self.cradle.as_ref()
    }

    pub fn cradle_mut(&mut self) -> Option<&mut cradle::Cradle> {
        self.cradle.as_mut()
    }

    pub fn dark_parted(&self, floor: usize, x: usize, y: usize) -> bool {
        self.cradle.as_ref().is_some_and(|c| c.floor == floor && c.parted((x, y)))
    }

    /// One tick of what grows on Nestiph's floor. It opens the root and raises the pack itself;
    /// the rest is for the driver. No pack `frozen` in a fight is breathed on.
    pub fn step_cradle(&mut self, now: u64, cfg: &cradle::Seasons, free: &HashSet<String>, frozen: &HashSet<Id>) -> Vec<cradle::Mishap> {
        let Some(c) = &mut self.cradle else { return Vec::new() };
        let people: Vec<gathering::Near<'_>> = self
            .occupants
            .iter()
            .filter(|(_, o)| o.floor == c.floor)
            .map(|(p, o)| gathering::Near { player: p, pos: o.pos, free: free.contains(p) })
            .collect();
        let packs: Vec<(Id, Position)> = self
            .packs
            .iter()
            .filter(|(id, b)| b.floor == c.floor && !self.active.contains(*id) && !frozen.contains(*id))
            .map(|(id, b)| (id.clone(), b.pos))
            .collect();
        let out = c.step(now, cfg, &people, &packs);
        for m in &out {
            match m {
                cradle::Mishap::Withered(heart) => {
                    self.switch_on(heart);
                }
                cradle::Mishap::LaidDown(_, pack) => self.raise(pack),
                _ => {}
            }
        }
        out
    }

    /// Stand pack `id` up as it was, for nothing.
    fn raise(&mut self, id: &str) {
        let was = self.returns(id);
        self.stand_up(id);
        if let Some(b) = self.packs.get_mut(id) {
            b.returns = was;
        }
        if let Some(c) = &mut self.cradle {
            c.raised(id);
        }
    }

    /// Whether pack `id` is a chair or a guest, who stay where they were put.
    fn sits(&self, id: &str) -> bool {
        matches!(self.def.objects.get(id), Some(ObjectKind::Spawn { cast: Some(c), .. }) if c == "chair" || c == "guest")
    }

    /// Which way somebody at `at` goes who means to go `want`: another, where perfume hangs.
    fn led(&self, floor: usize, at: Position, want: (f64, f64)) -> (f64, f64) {
        let led = self.banquet.as_ref().filter(|b| b.floor == floor).and_then(|b| b.led(at));
        led.map_or(want, |(toward, pull)| meld_proto::delve::turned(want, toward, pull))
    }

    /// Slake's floor of this dungeon, if it has one.
    pub fn banquet(&self) -> Option<&banquet::Banquet> {
        self.banquet.as_ref()
    }

    pub fn banquet_mut(&mut self) -> Option<&mut banquet::Banquet> {
        self.banquet.as_mut()
    }

    /// One tick of Slake's floor. It opens what it opens itself; the rest is for the driver.
    /// Nothing `frozen`, a pack in a fight, is rolled up.
    pub fn step_banquet(&mut self, now: u64, cfg: &banquet::Service, free: &HashSet<String>, frozen: &HashSet<Id>) -> Vec<banquet::Mishap> {
        let Some(mut b) = self.banquet.take() else { return Vec::new() };
        let floor = b.floor;
        let people: Vec<gathering::Near<'_>> = self
            .occupants
            .iter()
            .filter(|(_, o)| o.floor == floor)
            .map(|(p, o)| gathering::Near { player: p, pos: o.pos, free: free.contains(p) })
            .collect();
        let mut packs: Vec<(Id, Position)> = self
            .packs
            .iter()
            .filter(|(id, b)| b.floor == floor && !self.active.contains(*id) && !frozen.contains(*id))
            .map(|(id, b)| (id.clone(), b.pos))
            .collect();
        packs.sort_by(|a, b| a.0.cmp(&b.0));
        let chests = self.def.placements.iter().filter(|p| {
            p.floor == floor && matches!(self.def.objects.get(&p.id), Some(ObjectKind::Chest { .. })) && self.is_present(&p.id) && !self.is_opened(&p.id)
        });
        let offers: Vec<(f64, f64)> = chests.map(|p| gathering::centre((p.x, p.y))).chain(packs.iter().map(|(_, at)| (at.x, at.y))).collect();
        let sees = |a: (f64, f64), z: (f64, f64)| self.in_sight(floor, Position::new(a.0, a.1), Position::new(z.0, z.1));
        let out = b.step(now, cfg, &people, &packs, &offers, &sees);
        self.banquet = Some(b);
        for m in &out {
            if let banquet::Mishap::Seated(id) = m {
                self.switch_on(id);
            }
        }
        out
    }

    pub fn rabbit(&self) -> Option<&rabbit::Rabbit> {
        self.rabbit.as_ref()
    }

    pub fn is_the_rabbit(&self, id: &str) -> bool {
        self.rabbit.as_ref().is_some_and(|r| r.id == id)
    }

    /// One tick of a chase (DG-200). A rabbit in `frozen` is in a fight, and one that is pinned
    /// stays where it is until it is come up to.
    pub fn step_rabbit(&mut self, now: u64, dt: f64, cfg: &rabbit::Chase, free: &HashSet<String>, frozen: &HashSet<Id>) -> Option<rabbit::Mishap> {
        let mut r = self.rabbit.take()?;
        let mut met = None;
        if !self.active.contains(&r.boss) && !frozen.contains(&r.id) && !frozen.contains(&r.boss) {
            let people: Vec<gathering::Near<'_>> = self
                .occupants
                .iter()
                .filter(|(_, o)| o.floor == r.floor)
                .map(|(p, o)| gathering::Near { player: p, pos: o.pos, free: free.contains(p) })
                .collect();
            let floor = r.floor;
            let sees = |a: (f64, f64), z: (f64, f64)| self.in_sight(floor, Position::new(a.0, a.1), Position::new(z.0, z.1));
            let dt = if self.pinned(&r.id, now) { 0.0 } else { dt };
            met = r.step(dt, cfg, &people, sees);
        }
        self.put_the_rabbit(r);
        met
    }

    /// It has got out of the fight it was caught in, near `from`.
    pub fn rabbit_got_away(&mut self, from: Position, cfg: &rabbit::Chase) {
        if let Some(mut r) = self.rabbit.take() {
            r.got_away(from, cfg);
            self.put_the_rabbit(r);
        }
    }

    /// For tests and `MELD_DELVE_FLOOR`: as if it had got away `n` times. Where it is now.
    pub fn rabbit_after(&mut self, n: usize) -> Option<Position> {
        let mut r = self.rabbit.take()?;
        r.after(n);
        let at = r.pos();
        self.put_the_rabbit(r);
        Some(at)
    }

    fn put_the_rabbit(&mut self, r: rabbit::Rabbit) {
        if let Some(b) = self.packs.get_mut(&r.id) {
            (b.pos, b.facing) = (r.pos(), r.facing());
        }
        self.rabbit = Some(r);
    }

    /// The floor has hurt pack `id`: `cut` says what is left of it from what was. Thrown to
    /// `to`, if it was thrown.
    pub fn hurt_pack(&mut self, id: &str, cut: impl Fn(f64) -> f64, to: Option<(usize, usize)>) {
        let left = cut(self.pack_left(id));
        self.hurt.insert(id.to_string(), left);
        if let (Some(b), Some((x, y))) = (self.packs.get_mut(id), to) {
            b.pos = cell_center(x, y);
            b.goal = None;
        }
    }

    /// What pack `id` has left of its HP, from 0 to 1.
    pub fn pack_left(&self, id: &str) -> f64 {
        self.hurt.get(id).copied().unwrap_or(1.0)
    }

    /// The cells seen from `from` within `radius` (DG-20). A cell is seen when the line to
    /// its nearest point crosses nothing opaque before reaching it, so the near face of a
    /// wall is seen and what stands behind it is not.
    pub fn sight(&self, floor: usize, from: Position, radius: f64) -> Vec<(usize, usize)> {
        let Some(grid) = self.def.grids.get(floor) else { return Vec::new() };
        let span = radius.ceil() as i64 + 1;
        let (fx, fy) = (from.x.floor() as i64, from.y.floor() as i64);
        let mut seen = Vec::new();
        for y in (fy - span).max(0)..=(fy + span).min(grid.height as i64 - 1) {
            for x in (fx - span).max(0)..=(fx + span).min(grid.width as i64 - 1) {
                let (x, y) = (x as usize, y as usize);
                let near = Position {
                    x: from.x.clamp(x as f64 + 0.05, x as f64 + 0.95),
                    y: from.y.clamp(y as f64 + 0.05, y as f64 + 0.95),
                };
                if from.distance_to(&near) <= radius && self.clear_line(floor, from, near, (x, y)) {
                    seen.push((x, y));
                }
            }
        }
        seen
    }

    /// Nothing opaque between `a` and the cell `to`, which `b` lies in.
    fn clear_line(&self, floor: usize, a: Position, b: Position, to: (usize, usize)) -> bool {
        let steps = (a.distance_to(&b) * 4.0).ceil().max(1.0) as usize;
        for i in 0..=steps {
            let t = i as f64 / steps as f64;
            let Some(cell) = cell_of(Position { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t }) else {
                return false;
            };
            if cell == to {
                return true;
            }
            if self.opaque(floor, cell.0, cell.1) {
                return false;
            }
        }
        true
    }

    /// Mark what is seen from `from` as explored for the whole group (DG-20).
    pub fn reveal(&mut self, floor: usize, from: Position, radius: f64) {
        let seen = self.sight(floor, from, radius);
        self.explored.entry(floor).or_default().extend(seen);
    }

    /// A Shifter's Way Sense (`CL-4`): every way off `floor` within `radius` cells of `from`
    /// (a stair, a pad, the way in, the way out) counts as found, so it is drawn and mapped
    /// before anyone has walked into sight of it. Only the one cell each, never the route to
    /// it: knowing where the way down is does not tell you how to get there.
    pub fn sense_ways(&mut self, floor: usize, from: Position, radius: f64) {
        let def = &self.def;
        let ways: Vec<(usize, usize)> = def
            .placements
            .iter()
            .filter(|p| matches!(def.objects.get(&p.id), Some(ObjectKind::Stair | ObjectKind::Teleporter { .. })))
            .chain(def.ways_home(floor))
            .filter(|p| p.floor == floor && cell_center(p.x, p.y).distance_to(&from) <= radius)
            .map(|p| (p.x, p.y))
            .collect();
        self.explored.entry(floor).or_default().extend(ways);
    }

    /// Whether anyone in this copy has seen the cell (DG-20).
    pub fn explored(&self, floor: usize, x: usize, y: usize) -> bool {
        self.explored.get(&floor).is_some_and(|e| e.contains(&(x, y)))
    }

    pub fn in_sight(&self, floor: usize, a: Position, b: Position) -> bool {
        let steps = (a.distance_to(&b) * 3.0).ceil().max(1.0) as usize;
        (0..=steps).all(|i| {
            let t = i as f64 / steps as f64;
            self.walkable(floor, Position { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t })
        })
    }

    /// A walkable cell within `leash` of `body`'s home, in sight of where it stands.
    fn wander_goal(&self, id: &str, body: &PackBody, now: u64, leash: f64) -> Option<Position> {
        (0..6u64).find_map(|attempt| {
            let r = mix(self.seed, id, WANDER_STREAM.wrapping_add(now.wrapping_mul(8)).wrapping_add(attempt));
            let angle = (r & 0xFFFF) as f64 / 65536.0 * std::f64::consts::TAU;
            let dist = ((r >> 16) & 0xFFFF) as f64 / 65536.0 * leash;
            let at = Position { x: body.home.x + angle.cos() * dist, y: body.home.y + angle.sin() * dist };
            let (cx, cy) = cell_of(at)?;
            let centre = cell_center(cx, cy);
            // Nothing here stands about on a railway; a pack only crosses it after somebody.
            let railed = self.def.grids[body.floor].rail.iter().any(|t| t.line.contains(&(cx, cy)));
            let red = self.banquet.as_ref().is_some_and(|b| b.floor == body.floor && b.is_carpet((cx, cy)));
            (!railed && !red && self.walkable(body.floor, centre) && self.in_sight(body.floor, body.pos, centre)).then_some(centre)
        })
    }

    /// Re-evaluate every closed barrier against the current `active` set, opening
    /// those now satisfiable. Monotone, so a single pass per activation suffices
    /// (a newly-opened barrier reveals cells, but activating *those* emitters
    /// re-runs this).
    fn reeval(&mut self) -> Vec<Id> {
        let def = Arc::clone(&self.def);
        let mut opened = Vec::new();
        for (id, kind) in &def.objects {
            if !kind.is_barrier() {
                continue;
            }
            let Some(c) = kind.condition() else { continue };
            let holds = c.eval_ordered(&self.active, Some(&self.activation_order));
            if holds {
                if self.open.insert(id.clone()) {
                    opened.push(id.clone());
                }
            } else if kind.can_close() {
                // A MOVER is the one barrier that shuts again. Everything else latches —
                // `open` never shrinks for a door or a gate, which is what the monotone
                // solvability search assumes, and why `not` is refused on one.
                self.open.remove(id);
            }
        }
        opened
    }
}

// ---------------------------------------------------------------------------
// DG-4 — traps: armed/disarmed state + the Dex/Shifter disarm check
// ---------------------------------------------------------------------------

/// A trap's live state. Every trap starts [`Armed`](TrapState::Armed); a successful
/// disarm makes it [`Disarmed`](TrapState::Disarmed) (inert). Firing does *not*
/// change state — an armed trap is a persistent hazard until disarmed or routed
/// around (design §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrapState {
    Armed,
    Disarmed,
}

/// What a sprung trap does to the party. The driver maps `kind` (the authored
/// `"thorns"` / `"dart"` / `"fire"` …) to a damage type and scales damage by
/// `severity` (the floor's effective distance, so deeper traps bite harder).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrapHit {
    pub kind: String,
    pub severity: i64,
    /// Whoever was disarming it set it off.
    pub fumbled: bool,
}

/// The result of an attempted disarm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisarmOutcome {
    /// The check passed, and this kind of trap is now inert.
    Disarmed(String),
    /// The check failed — the trap fired.
    Sprung(TrapHit),
    /// This trap is authored `disarmable = false`; you must route around it.
    NotDisarmable,
    /// Already inert.
    AlreadyDisarmed,
    /// No trap on that cell.
    NotATrap,
}

impl DungeonInstance {
    /// A trap's current state, if `id` is a trap.
    pub fn trap_state(&self, id: &str) -> Option<TrapState> {
        self.traps.get(id).copied()
    }

    /// Fire the trap on `(floor, pos)` if one is there and armed — the movement
    /// path (the driver calls this when a player steps onto the cell). Returns the
    /// [`TrapHit`]; `None` if the cell has no armed trap. Does not change state
    /// (armed traps are persistent hazards).
    pub fn spring_trap(&mut self, floor: usize, pos: Position) -> Option<TrapHit> {
        let id = self.object_at(floor, pos)?.clone();
        if self.traps.get(&id) != Some(&TrapState::Armed) {
            return None;
        }
        match self.def.objects.get(&id) {
            Some(ObjectKind::Trap { kind, .. }) => {
                let hit =
                    TrapHit { kind: kind.clone(), severity: self.effective_distance(floor), fumbled: false };
                // Finding it the hard way still counts as finding it.
                self.found_traps.insert(id);
                Some(hit)
            }
            _ => None,
        }
    }

    /// Has the group found this trap — sprung it, or disarmed it? Traps are otherwise
    /// only ever revealed by a Runner's trap-sense.
    pub fn trap_found(&self, id: &str) -> bool {
        self.found_traps.contains(id)
    }

    /// The nearest armed trap on `floor` within `reach` of `from`, with nothing solid between.
    pub fn trap_ahead(&self, floor: usize, from: Position, reach: f64) -> Option<Id> {
        let armed = self.traps.iter().filter(|(_, s)| **s == TrapState::Armed);
        let here = armed.flat_map(|(id, _)| self.def.placements_of(id).filter(|p| p.floor == floor).map(move |p| (id, cell_center(p.x, p.y))));
        here.map(|(id, at)| (at.distance_to(&from), id, at))
            .filter(|(far, _, at)| *far <= reach && self.in_sight(floor, from, *at))
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(b.1)))
            .map(|(_, id, _)| id.clone())
    }

    /// Somebody who knows how has made trap `id` safe.
    pub fn make_safe(&mut self, id: &str) {
        if let Some(state) = self.traps.get_mut(id) {
            *state = TrapState::Disarmed;
            self.found_traps.insert(id.to_string());
        }
    }

    /// The pack on `floor` that has its elite, if it is still up.
    pub fn elite_pack(&self, floor: usize) -> Option<&Id> {
        self.elites.iter().filter(|id| !self.is_active(id) && self.packs.get(*id).is_some_and(|b| b.floor == floor)).min()
    }

    /// Whether trap `id` gives no sign of itself (DG-81), the same answer all descent. Once the
    /// group has found it there is nothing left to hide.
    pub fn trap_hides(&self, id: &str, chance: f64) -> bool {
        !self.trap_found(id) && ((mix(self.seed, id, DRAW_OF_HIDING) >> 11) as f64 / (1u64 << 53) as f64) < chance
    }

    /// Attempt to disarm the trap on `(floor, pos)` — the `run.interact` path. A Dex
    /// check the **Shifter** is far better at (design §5): success probability
    /// `p = dex / dex_divisor (+ shifter_bonus if a Shifter)`, clamped to
    /// `[0.05, 0.95]`. On success the trap is neutralised; **on failure it springs**.
    /// A non-disarmable trap returns [`DisarmOutcome::NotDisarmable`] (no roll).
    /// `dex_divisor` / `shifter_bonus` are driver-supplied tunables.
    #[allow(clippy::too_many_arguments)]
    pub fn attempt_disarm(
        &mut self,
        floor: usize,
        pos: Position,
        dex: i32,
        is_shifter: bool,
        dex_divisor: f64,
        shifter_bonus: f64,
        seed: u64,
    ) -> DisarmOutcome {
        let def = Arc::clone(&self.def);
        let Some(id) = self.object_at(floor, pos).cloned() else {
            return DisarmOutcome::NotATrap;
        };
        let (kind, disarmable) = match def.objects.get(&id) {
            Some(ObjectKind::Trap { kind, disarmable }) => (kind.clone(), *disarmable),
            _ => return DisarmOutcome::NotATrap,
        };
        match self.traps.get(&id) {
            None => return DisarmOutcome::NotATrap,
            Some(TrapState::Disarmed) => return DisarmOutcome::AlreadyDisarmed,
            Some(TrapState::Armed) => {}
        }
        if !disarmable {
            return DisarmOutcome::NotDisarmable;
        }
        let bonus = if is_shifter { shifter_bonus } else { 0.0 };
        let p = (dex as f64 / dex_divisor + bonus).clamp(0.05, 0.95);
        let mut s = seed;
        // Either way the party now knows the cell is rigged: they were standing over it.
        self.found_traps.insert(id.clone());
        if unit(splitmix64(&mut s)) < p {
            self.traps.insert(id, TrapState::Disarmed);
            DisarmOutcome::Disarmed(kind)
        } else {
            DisarmOutcome::Sprung(TrapHit { kind, severity: self.effective_distance(floor), fumbled: true })
        }
    }
}

// ---------------------------------------------------------------------------
// DG-5 — chest loot resolution
// ---------------------------------------------------------------------------

/// What a dungeon chest yields when opened. The driver banks `rolled` (material +
/// chits + gear, exactly like an overworld chest) and grants each `authored` item.
#[derive(Debug, Clone, PartialEq)]
pub struct ChestReward {
    /// The effective distance the roll was scaled to (`level + floor × depth_step`).
    pub effective_distance: i64,
    /// The distance-scaled roll (`Rolled` / `Hybrid` chests), else `None`.
    pub rolled: Option<CreatureLoot>,
    /// Designer-authored fixed contents (`Authored` / `Hybrid` chests), else empty.
    pub authored: Vec<ChestItem>,
    /// One each of what the floor hands out (DG-118).
    pub supplies: Vec<String>,
}

impl DungeonInstance {
    /// Resolve `chest_id`'s loot (design §6). `Rolled`/`Hybrid` chests roll off the
    /// chest's floor's [`Self::effective_distance`] — so **deeper = richer** and the
    /// whole thing rides the *dungeon's stamped distance*, not the meaningless
    /// dungeon-local position. `richness` (≈`dungeon_chest_richness`) and
    /// `loot_mult` (≈`dungeon_loot_rarity_bonus`) are driver-supplied tunables.
    /// `None` if `chest_id` is not a chest.
    pub fn resolve_chest(
        &self,
        chest_id: &str,
        balance: &Balance,
        richness: i32,
        loot_mult: f64,
        seed: u64,
    ) -> Option<ChestReward> {
        self.resolve_chest_for(chest_id, balance, richness, loot_mult, seed, &[])
    }

    /// [`Self::resolve_chest`] for the player whose heroes are `party` (class keys).
    pub fn resolve_chest_for(
        &self,
        chest_id: &str,
        balance: &Balance,
        richness: i32,
        loot_mult: f64,
        seed: u64,
        party: &[&str],
    ) -> Option<ChestReward> {
        let ObjectKind::Chest { loot, .. } = self.def.objects.get(chest_id)? else {
            return None;
        };
        let floor = self.def.placements.iter().find(|p| p.id == chest_id)?.floor;
        let effective_distance = self.effective_distance(floor);
        let place = place_material(self.def.floor_biome(floor));
        let roll = || {
            roll_party_chest(balance, effective_distance, richness, loot_mult, seed, self.chest_lid(chest_id, balance), party)
                .cut_from::<&str>(balance, place, &[], seed)
        };
        let (rolled, authored) = match loot {
            ChestLoot::Rolled => (Some(roll()), Vec::new()),
            ChestLoot::Authored(items) => (None, items.clone()),
            ChestLoot::Hybrid(items) => (Some(roll()), items.clone()),
        };
        let supplies = self.def.grids[floor].supplies.clone();
        Some(ChestReward { effective_distance, rolled, authored, supplies })
    }
}

fn road_home(def: &DungeonDef) -> HashMap<(usize, usize), usize> {
    let end = |id: &str| def.placements.iter().find(|p| p.id == id);
    match (end(STRAY), end(CRACK)) {
        (Some(from), Some(to)) => meld_dungeon_content::steps(def, from.floor, (to.x, to.y)),
        _ => HashMap::new(),
    }
}

/// Map each stair endpoint cell to its partner on the neighbouring floor (both
/// ways). Relies on validation having paired every stair (one `Down` on floor n,
/// one `Up` on floor n+1).
fn build_stair_links(def: &DungeonDef) -> HashMap<(usize, usize, usize), (usize, usize, usize)> {
    let mut by_id: HashMap<&str, Vec<&meld_dungeon_content::Placement>> = HashMap::new();
    for p in &def.placements {
        let linked = matches!(
            def.objects.get(&p.id),
            Some(ObjectKind::Stair | ObjectKind::Teleporter { .. } | ObjectKind::Crack)
        );
        if p.dir.is_some() && linked {
            by_id.entry(p.id.as_str()).or_default().push(p);
        }
    }
    let mut links = HashMap::new();
    for (id, ps) in &by_id {
        if let [a, b] = ps[..] {
            // Order-independent: `Down` is a stair's lower end and a teleporter's ENTRY.
            let (from, to) = if a.dir == Some(StairDir::Down) { (a, b) } else { (b, a) };
            links.insert((from.floor, from.x, from.y), (to.floor, to.x, to.y));
            // ⚠️ DIRECTED for a one-way pad, and this must agree with the SOLVABILITY
            // search's own link map (`meld_dungeon::validate::stair_links`). If the gate
            // walked a pad in a direction the runtime refuses, it would certify an exit
            // reachable by a route nobody can take — in a space with no Town Portal.
            let one_way = def.no_way_back(id)
                || matches!(def.objects.get(*id), Some(ObjectKind::Teleporter { one_way: true, .. }));
            if !one_way {
                links.insert((to.floor, to.x, to.y), (from.floor, from.x, from.y));
            }
        }
    }
    links
}

// ---------------------------------------------------------------------------
// Entrance placement — seeded, from the biome pool
// ---------------------------------------------------------------------------

/// The outcome of rolling a streamed section for a dungeon entrance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EntranceRoll {
    /// The chosen dungeon's `name` — feed to `meld_dungeon_content::by_name`.
    pub dungeon: &'static str,
    /// A deterministic `[0,1)` lateral fraction; the driver maps it to a concrete
    /// entrance position within the section (kept off the clear path).
    pub lateral_frac: f64,
}

/// Roll whether a streamed section hosts a dungeon entrance, and which authored
/// dungeon from its `biome` pool. Deterministic in `section_seed`. `None` if the
/// biome has no authored dungeons or the `spawn_chance` roll fails.
///
/// `spawn_chance` is a probability in `[0,1]`: `0.0` never spawns, `1.0` always
/// spawns (when the biome pool is non-empty). The driver reads it from
/// `[worldgen] dungeon_spawn_chance` (DG-3b).
pub fn roll_entrance(section_seed: u64, biome: &str, spawn_chance: f64) -> Option<EntranceRoll> {
    if spawn_chance <= 0.0 {
        return None;
    }
    // A field is the forest's open ground, so the barrows under it are the forest's
    // barrows. Without the alias a field section has an empty pool and quietly hosts no
    // authored dungeon at all — a whole biome with none would read as a broken feature.
    let pool: Vec<&'static DungeonDef> =
        meld_dungeon_content::for_biome(if biome == "field" { "forest" } else { biome }).collect();
    if pool.is_empty() {
        return None;
    }
    // Salt so this draw is independent of unrelated per-section rolls.
    let mut s = section_seed ^ 0x6D75_6E67_656F_6E00; // "…ngeon\0"
    if unit(splitmix64(&mut s)) >= spawn_chance.min(1.0) {
        return None;
    }
    let pick = (splitmix64(&mut s) % pool.len() as u64) as usize;
    let lateral_frac = unit(splitmix64(&mut s));
    Some(EntranceRoll { dungeon: pool[pick].name.as_str(), lateral_frac })
}

/// A placed dungeon entrance: which dungeon, and a concrete overworld position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EntrancePlacement {
    pub dungeon: &'static str,
    pub position: Position,
}

/// Roll **and place** a dungeon entrance for a streamed section, given the
/// section's clear-path segment `p0 → p1` (the driver passes two consecutive path
/// waypoints). The entrance sits on the segment near mid-section — a guaranteed
/// walkable, reachable spot — at a deterministic fraction in `[0.35, 0.65]` from
/// `lateral_frac`, so entrances don't all land dead-centre. `None` when
/// [`roll_entrance`] declines. Pure + deterministic in `section_seed`.
pub fn place_entrance(
    section_seed: u64,
    biome: &str,
    spawn_chance: f64,
    p0: Position,
    p1: Position,
) -> Option<EntrancePlacement> {
    let roll = roll_entrance(section_seed, biome, spawn_chance)?;
    let t = 0.35 + roll.lateral_frac * 0.30;
    let position = Position { x: p0.x + (p1.x - p0.x) * t, y: p0.y + (p1.y - p0.y) * t };
    Some(EntrancePlacement { dungeon: roll.dungeon, position })
}

/// A `[0,1)` double from a 64-bit draw (top 53 bits → mantissa).
fn unit(x: u64) -> f64 {
    (x >> 11) as f64 / (1u64 << 53) as f64
}

/// splitmix64 — the same seeded-PRNG family the world generator uses, inlined to
/// keep this crate a pure leaf.
fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn forest() -> &'static DungeonDef {
        meld_dungeon_content::by_name("verdant_barrow").expect("DG-2 forest dungeon")
    }

    fn desert() -> &'static DungeonDef {
        meld_dungeon_content::by_name("sunken_vault").expect("DG-2 desert dungeon")
    }

    fn balance() -> Balance {
        Balance::from_toml_str(Balance::EMBEDDED_DEFAULT).unwrap()
    }

    /// Find the (floor, centre) of the single placement of object `id`.
    fn cell(def: &DungeonDef, id: &str) -> (usize, Position) {
        let p = def.placements.iter().find(|p| p.id == id).unwrap();
        (p.floor, cell_center(p.x, p.y))
    }

    /// EVERY BIOME A DUNGEON CAN BE ROLLED IN MUST HAVE ONE TO ROLL.
    ///
    /// `roll_entrance` returns `None` when the biome's pool is empty, and a streamed
    /// section takes that as "no dungeon here" — indistinguishable from a failed spawn
    /// roll. So a biome with no authored content does not fail, it just quietly never has
    /// a dungeon in it, for the life of the game. **Three of the seven were in that state:**
    /// `ashfall` (the SHALLOWEST biome a dungeon can appear in — its
    /// `[biome_gate]` of 250 is exactly `dungeon_min_distance`), `tundra`, and
    /// `amber_wood` (gated at 0, so reachable on the first step of a dive). Every section
    /// of those three rolled for an entrance and hosted nothing, and the whole suite was
    /// green, because a feature with no instances passes every test it has.
    ///
    /// The exempt set is the deep WORLD-BOSS ARENAS, which are set-piece ground for `EW-1`
    /// and carry no ordinary content of any kind. It is written out rather than derived so
    /// that adding a biome forces the choice — author a dungeon, or say here why not — and
    /// it is held against `regions::BIOMES` below so it cannot rot into a stale list.
    #[test]
    fn every_biome_a_dungeon_can_appear_in_has_a_dungeon_to_place() {
        const NO_AUTHORED_DUNGEON: &[&str] = &[
            "seized_engine",       // Termina's arena
            "nestiphian_cradle",   // Nestiph's
            "hearth_plains",       // Slake's
            "seraphic_oubliette",  // Ometus', and the world's capstone band
        ];
        let b = balance();
        for name in NO_AUTHORED_DUNGEON {
            assert!(
                meld_proto::regions::biome_index(name).is_some(),
                "{name:?} is exempted from having a dungeon but is not a biome at all"
            );
        }
        // The exempt ones must be the DEEP ones: exempting a shallow biome would be
        // exempting ordinary ground a player walks through on every dive.
        let gate = |n: &str| *b.biome_gate.get(n).unwrap_or_else(|| panic!("{n} has no gate"));
        let shallowest_exempt =
            NO_AUTHORED_DUNGEON.iter().map(|n| gate(n)).min().expect("non-empty");
        for name in meld_proto::regions::BIOMES {
            if NO_AUTHORED_DUNGEON.contains(&name) {
                continue;
            }
            assert!(
                gate(name) < shallowest_exempt,
                "{name:?} is expected to carry a dungeon but is gated as deep as an \
                 exempt world-boss arena — reclassify it deliberately"
            );
            // `spawn_chance = 1.0` isolates the pool: the only remaining reason for
            // `None` is that the biome has nothing authored.
            assert!(
                roll_entrance(0xD00D, name, 1.0).is_some(),
                "biome {name:?} has NO authored dungeon, so every section of it rolls for \
                 an entrance and silently hosts none. Add a \
                 `meld-dungeon-content/content/{name}/*.dungeon.toml`, or exempt it here \
                 with the reason."
            );
        }
    }

    /// A `field` section draws from the FOREST pool through the alias, so the alias has to
    /// keep working — without it a whole biome (gated at 0, i.e. the on-ramp everyone
    /// walks) hosts no dungeon, which is the same silent hole as an empty pool.
    #[test]
    fn a_field_section_draws_the_forests_barrows() {
        let roll = roll_entrance(7, "field", 1.0).expect("field aliases to forest");
        assert!(
            meld_dungeon_content::for_biome("forest").any(|d| d.name == roll.dungeon),
            "a field entrance must name a FOREST dungeon, got {:?}",
            roll.dungeon
        );
    }

    /// `seq[P1,P2,P3]` MEANS IN ORDER, and until now it meant nothing.
    ///
    /// `sunken_vault`'s G1 has advertised "step them in order" since DG-2 while
    /// `Condition::eval`'s `Seq` arm was `all(active.contains)` and the runtime evaluated
    /// through it against a `HashSet` — so every wrong order opened the gate.
    #[test]
    fn a_combination_lock_refuses_the_wrong_order() {
        let def = desert();
        let mut d = DungeonInstance::new(1, def, 100, 20);
        d.activate("P3");
        d.activate("P2");
        d.activate("P1");
        assert!(!d.is_open("G1"), "P3-P2-P1 is not the combination");
        assert!(d.is_active("P1") && d.is_active("P2") && d.is_active("P3"), "all three ARE pressed");
    }

    #[test]
    fn a_combination_lock_opens_on_the_right_order() {
        let def = desert();
        let mut d = DungeonInstance::new(1, def, 100, 20);
        d.activate("P1");
        assert!(!d.is_open("G1"), "one of three is not the combination");
        d.activate("P2");
        d.activate("P3");
        assert!(d.is_open("G1"), "P1-P2-P3 is");
    }

    /// A WRONG GUESS MUST NOT SEAL THE PARTY IN. A dungeon takes no Town Portal, so a
    /// lock you can fail permanently is a lock that kills a run — and that is exactly what
    /// enforcing order would have shipped, because `activate` used to return early on an
    /// already-active emitter: re-walking the plates changed nothing.
    #[test]
    fn a_combination_lock_is_retryable_after_a_wrong_guess() {
        let def = desert();
        let mut d = DungeonInstance::new(1, def, 100, 20);
        for id in ["P2", "P1", "P3"] {
            d.activate(id);
        }
        assert!(!d.is_open("G1"), "wrong order, still shut");
        for id in ["P1", "P2", "P3"] {
            d.activate(id);
        }
        assert!(d.is_open("G1"), "walking them again in order opens it");
    }

    /// Unrelated presses in between are fine — the log is matched as a SUBSEQUENCE, so a
    /// party that detours to a lever mid-combination has not ruined it. (A stricter
    /// suffix match would be more lock-like and far more opaque to a player who cannot
    /// see the log.)
    #[test]
    fn a_detour_mid_combination_does_not_break_it() {
        let def = desert();
        let mut d = DungeonInstance::new(1, def, 100, 20);
        d.activate("P1");
        d.activate("L1"); // the floor's other lever, nothing to do with the gate
        d.activate("P2");
        d.activate("P3");
        assert!(d.is_open("G1"));
    }

    /// Jiggling on one plate is ONE press: it must not flood the log or evict earlier
    /// presses, or a player could walk themselves out of a combination by standing still.
    #[test]
    fn standing_on_a_plate_is_one_press_however_long_you_stand_there() {
        let def = desert();
        let mut d = DungeonInstance::new(1, def, 100, 20);
        d.activate("P1");
        for _ in 0..(ACTIVATION_LOG_CAP * 3) {
            d.activate("P1");
        }
        d.activate("P2");
        d.activate("P3");
        assert!(d.is_open("G1"), "the P1 press survived the jiggling");
    }

    /// The gate keeps evaluating `seq` order-agnostically, and that is EXACT rather than a
    /// concession: reachability there is monotone, so when the last element of a `seq`
    /// becomes active every element is simultaneously reachable and a party could have
    /// walked them in the authored order. Ordering can never make a dungeon unsolvable —
    /// which is why every shipped dungeon still passes the build gate unchanged.
    #[test]
    fn ordering_never_decides_solvability() {
        for d in meld_dungeon_content::all() {
            assert!(
                meld_dungeon_content::validate(d).is_empty(),
                "{} stayed solvable when seq started meaning order",
                d.name
            );
        }
    }

    /// A TRAP YOU HAVE ALREADY MET STAYS FOUND. Only a Runner's trap-sense ever put a
    /// trap in the snapshot, so a party without one stepped on the same armed cell, took
    /// the hit, and had nothing on screen afterwards — a corridor became a memory test and
    /// DG-9's disarm was Shifter-only in practice.
    #[test]
    fn a_trap_you_sprang_is_a_trap_you_know_about() {
        let def = forest();
        let mut d = DungeonInstance::new(1, def, 300, 20);
        let (tf, tp) = cell(def, "T1");
        assert!(!d.trap_found("T1"), "unfound before anyone touches it");
        d.spring_trap(tf, tp).expect("armed trap fires");
        assert!(d.trap_found("T1"), "stepping on it is finding it");
    }

    /// So does one you reached for and failed to defuse — you were standing over it.
    #[test]
    fn a_trap_you_tried_to_disarm_is_found_either_way() {
        let def = forest();
        let (tf, tp) = cell(def, "T1");
        for (dex, label) in [(1, "a botched attempt"), (10_000, "a clean one")] {
            let mut d = DungeonInstance::new(1, def, 300, 20);
            d.attempt_disarm(tf, tp, dex, false, 120.0, 0.35, 7);
            assert!(d.trap_found("T1"), "{label} still finds the cell");
        }
    }

    /// A ONE-WAY pad sends you one way at RUNTIME too.
    ///
    /// The link map here and the solvability search's own map in `meld-dungeon` are two
    /// implementations of the same rule; `meld_dungeon::validate`'s is private, so they are
    /// held together by their observable behaviour instead — the search refuses a route
    /// that walks a pad backwards (`a_one_way_pad_is_a_one_way_route_to_the_search`) and
    /// this proves the runtime refuses the same step. If they disagreed, the gate would
    /// certify a dungeon whose only way out is a move the engine will not make.
    #[test]
    fn a_one_way_pad_does_not_send_you_back() {
        let src = r#"
name = "oneway_rt"
biome = "forest"
[legend]
a = "teleporter TP1 from"
b = "teleporter TP1 to"
[teleporter.TP1]
one_way = true
[[floor]]
grid = """
############
#>.a##b..<##
############
"""
"#;
        let def = meld_dungeon_content::parse_and_validate(src).expect("valid");
        let d = DungeonInstance::new(1, &def, 100, 20);
        let pad = |id: &str, end: StairDir| {
            let p = def
                .placements
                .iter()
                .find(|p| p.id == id && p.dir == Some(end))
                .expect("both pads placed");
            (p.floor, cell_center(p.x, p.y))
        };
        let (ff, fp) = pad("TP1", StairDir::Down);
        let (tf, tp) = pad("TP1", StairDir::Up);
        assert!(d.stair_dest(ff, fp).is_some(), "the entry pad sends you across");
        assert!(d.stair_dest(tf, tp).is_none(), "the landing pad is just floor");
    }

    /// A two-way pad works from both ends — the default, and the safe one.
    #[test]
    fn a_two_way_pad_works_from_either_end() {
        let src = r#"
name = "twoway_rt"
biome = "forest"
[legend]
a = "teleporter TP1 from"
b = "teleporter TP1 to"
[teleporter.TP1]
[[floor]]
grid = """
############
#>.a##b..<##
############
"""
"#;
        let def = meld_dungeon_content::parse_and_validate(src).expect("valid");
        let d = DungeonInstance::new(1, &def, 100, 20);
        for end in [StairDir::Down, StairDir::Up] {
            let p = def.placements.iter().find(|p| p.dir == Some(end)).unwrap();
            assert!(d.stair_dest(p.floor, cell_center(p.x, p.y)).is_some(), "{end:?} works");
        }
    }

    /// A BLOCK GOES WHERE YOU SHOVE IT, and landing on a plate presses it. That is what
    /// lets one player answer a gate authored for three bodies — Zelda's trick, and the
    /// reason `water_temple` had to keep its co-op vault OFF the critical path.
    ///
    /// ⚠️ Note the fixture: the plate is reachable on FOOT, round the side. The gate
    /// treats a block as a wall, so a plate parked behind one is unreachable and the
    /// dungeon will not compile — which is the authoring rule a block comes with, and
    /// this test first failed on exactly that.
    #[test]
    fn shoving_a_block_onto_a_plate_presses_it() {
        let src = r#"
name = "shove"
biome = "forest"
[legend]
o = "block BK1"
"1" = "plate P1"
Y = "gate G1"
[gate.G1]
when = "P1"
[[floor]]
grid = """
##############
#>.......Y..<#
#..o.........#
#..1.........#
#............#
##############
"""
"#;
        let def = meld_dungeon_content::parse_and_validate(src).expect("valid");
        let mut d = DungeonInstance::new(1, &def, 100, 20);
        d.enter("p1");
        assert!(!d.is_open("G1"), "shut before the shove");
        assert!(d.block_at(0, 3, 2).is_some(), "the block starts above the plate");
        // East until the player stands in the block's own column, then south into it.
        while d.occupant("p1").map(|o| o.pos.x as usize) != Some(3) {
            d.try_move("p1", 1.0, 0.0, 0.25);
        }
        for _ in 0..3 {
            d.try_move("p1", 0.0, 1.0, 0.34);
        }
        assert!(d.block_at(0, 3, 2).is_none(), "it did not stay where it started");
        assert!(d.is_open("G1"), "shoving it onto the plate pressed it and opened the gate");
    }

    /// A block cannot be pushed into a wall, and the player does not walk through it —
    /// which is what makes it geometry rather than scenery.
    #[test]
    fn a_block_against_a_wall_does_not_budge() {
        let src = r#"
name = "stuck"
biome = "forest"
[legend]
o = "block BK1"
[[floor]]
grid = """
###########
#>.......o#
#.........#
#<........#
###########
"""
"#;
        let def = meld_dungeon_content::parse_and_validate(src).expect("valid");
        let mut d = DungeonInstance::new(1, &def, 100, 20);
        d.enter("p1");
        for _ in 0..30 {
            d.try_move("p1", 1.0, 0.0, 0.34);
        }
        assert!(d.block_at(0, 9, 1).is_some(), "the wall is right behind it; it is jammed");
        let at = d.occupant("p1").unwrap().pos;
        assert!(at.x < 9.0, "the player did not pass through it — they are at {at:?}");
    }

    /// A TIMED DOOR OPENS, AND THEN IT SHUTS. Hit the lever and run — FF7's clock room,
    /// Zelda's timed switches. The only thing in this engine whose way through closes on
    /// its own.
    #[test]
    fn a_timed_mover_runs_out() {
        let src = r#"
name = "clockroom"
biome = "forest"
[legend]
a = "lever L1"
M = "mover MV1"
[timer.CLK]
ticks = 10
started_by = "L1"
[mover.MV1]
when = "CLK"
[[floor]]
grid = """
##############
#>.a....M....#
#............#
#<...........#
##############
"""
"#;
        let def = meld_dungeon_content::parse_and_validate(src).expect("valid");
        let mut d = DungeonInstance::new(1, &def, 100, 20);
        d.enter("p1");
        d.tick_timers(100);
        assert!(!d.is_open("MV1"), "the clock has not been started");

        d.activate("L1");
        d.tick_timers(101);
        assert!(d.is_open("MV1"), "pulling the lever starts it and the way opens");

        d.tick_timers(105);
        assert!(d.is_open("MV1"), "still running");

        d.tick_timers(111);
        assert!(!d.is_open("MV1"), "and then it runs out and shuts again");

        d.activate("L1");
        assert!(!d.is_open("MV1"), "pressing it again does not open it on the spot");
        d.tick_timers(120);
        assert!(d.is_open("MV1"), "but it starts the clock again: a missed window can be retried");
        d.tick_timers(131);
        assert!(!d.is_open("MV1"), "and the second window runs out like the first");
    }

    /// Walked at half the real pace, so the window holds with room to spare.
    #[test]
    fn the_sunken_vault_sluice_is_run_at_a_walk_and_retried_when_missed() {
        let def = desert();
        let b = balance();
        let step = b.world.avatar_speed_tiles_per_sec / b.world.overworld_sim_hz as f64;
        let moves_per_tick = (b.battle.tick_ms * b.world.overworld_sim_hz / 1000 / 2).max(1);
        let mut d = DungeonInstance::new(1, def, 100, 20);
        d.enter("p1");
        let (lf, lever) = cell(def, "L2");
        let (_, gate) = cell(def, "SG1");
        d.set_pos("p1", lf, lever);
        d.activate_at(lf, lever);
        let mut tick = 1;
        d.tick_timers(tick);
        assert!(d.is_open("SG1"), "pulling the sluice lever opens the sand-gate");
        let mut through = false;
        for _ in 0..200 {
            for _ in 0..moves_per_tick {
                let at = d.occupant("p1").unwrap().pos;
                let (dx, dy) = if at.x < gate.x - 0.05 { (1.0, 0.0) } else { (0.0, 1.0) };
                d.try_move("p1", dx, dy, step);
            }
            tick += 1;
            d.tick_timers(tick);
            if d.occupant("p1").unwrap().pos.y > gate.y + 0.6 {
                through = true;
                break;
            }
        }
        assert!(through, "a walking party makes the gate before the clock runs out");
        assert!(d.chest_openable("cistern"), "and the cistern's chest is there to open");

        d.enter("p2");
        d.set_pos("p2", lf, lever);
        d.tick_timers(tick + 100);
        assert!(!d.is_open("SG1"), "the window has closed");
        d.activate_at(lf, lever);
        d.tick_timers(tick + 101);
        assert!(d.is_open("SG1"), "pulling the lever again starts the clock again");
    }

    #[test]
    fn a_mover_that_shuts_under_you_can_be_walked_off() {
        for delve in [false, true] {
            let src = format!(
                r#"
name = "clockroom"
biome = "forest"
delve = {delve}
[legend]
a = "lever L1"
M = "mover MV1"
[timer.CLK]
ticks = 10
started_by = "L1"
[mover.MV1]
when = "CLK"
[[floor]]
levels = [1, 10]
grid = """
##############
#>.a....M....#
#............#
#<...........#
##############
"""
"#
            );
            let def = meld_dungeon_content::parse_and_validate(&src).expect("valid");
            let mut d = DungeonInstance::new(1, &def, 100, 20);
            d.enter("p1");
            d.activate("L1");
            d.tick_timers(1);
            let (mf, mpos) = cell(&def, "MV1");
            d.set_pos("p1", mf, mpos);
            d.tick_timers(20);
            assert!(!d.is_open("MV1"), "the clock ran out with the hero on the mover");
            for _ in 0..10 {
                d.try_move("p1", 0.0, 1.0, 0.2);
            }
            let at = d.occupant("p1").unwrap().pos;
            assert!(
                cell_of(at) != cell_of(mpos),
                "delve={delve}: the hero is still inside the shut mover at {at:?}"
            );
            assert!(d.walkable(mf, at), "delve={delve}: and stepped off onto open floor");
        }
    }

    // --- entrance placement ---

    #[test]
    fn spawn_chance_bounds() {
        assert!(roll_entrance(1, "forest", 0.0).is_none(), "chance 0 never spawns");
        assert!(roll_entrance(1, "forest", 1.0).is_some(), "chance 1 always spawns (pool non-empty)");
    }

    #[test]
    fn unknown_biome_has_no_dungeons() {
        assert!(roll_entrance(1, "no_such_biome", 1.0).is_none());
    }

    #[test]
    fn roll_is_deterministic_and_picks_from_the_biome() {
        let a = roll_entrance(12345, "forest", 1.0);
        let b = roll_entrance(12345, "forest", 1.0);
        assert_eq!(a, b, "same seed → same roll");
        let r = a.unwrap();
        assert!(
            meld_dungeon_content::for_biome("forest").any(|d| d.name == r.dungeon),
            "picked dungeon belongs to the forest pool"
        );
        assert!((0.0..1.0).contains(&r.lateral_frac));
    }

    #[test]
    fn roll_varies_across_seeds() {
        // Over many seeds at a middling chance, we see both spawns and misses.
        let spawns = (0..200u64).filter(|s| roll_entrance(*s, "forest", 0.5).is_some()).count();
        assert!(spawns > 20 && spawns < 180, "≈50% of sections spawn one, got {spawns}/200");
    }

    #[test]
    fn place_entrance_sits_on_the_section_path_segment() {
        let p0 = Position { x: 10.0, y: 4.0 };
        let p1 = Position { x: 20.0, y: 4.0 };
        let pl = place_entrance(1, "forest", 1.0, p0, p1).expect("forest spawns at chance 1");
        assert!(meld_dungeon_content::by_name(pl.dungeon).is_some(), "names a real dungeon");
        // On the segment, between the 0.35 and 0.65 marks.
        assert!((13.5..=16.5).contains(&pl.position.x), "x in mid-section, got {}", pl.position.x);
        assert_eq!(pl.position.y, 4.0, "on the straight segment");
    }

    #[test]
    fn place_entrance_declines_when_the_roll_declines() {
        let p = Position { x: 0.0, y: 0.0 };
        assert!(place_entrance(1, "forest", 0.0, p, p).is_none(), "chance 0 → no entrance");
        assert!(place_entrance(1, "no_such_biome", 1.0, p, p).is_none(), "no pool → no entrance");
    }

    // --- instance: occupancy + committed space ---

    #[test]
    fn enter_places_at_the_entrance_on_floor_0() {
        let def = forest();
        let mut d = DungeonInstance::new(7, def, 250, 20);
        let spawn = d.enter("p1");
        let o = d.occupant("p1").unwrap();
        assert_eq!(o.floor, 0);
        assert_eq!(o.pos, spawn);
        let (ef, ep) = {
            let e = &def.entrances[0];
            (e.floor, cell_center(e.x, e.y))
        };
        assert_eq!((o.floor, o.pos), (ef, ep));
    }

    #[test]
    fn occupancy_lifecycle() {
        let def = forest();
        let mut d = DungeonInstance::new(7, def, 100, 10);
        assert!(d.is_empty());
        d.enter("a");
        d.enter("b");
        assert!(!d.is_empty());
        d.remove("a");
        assert!(!d.is_empty());
        d.remove("b");
        assert!(d.is_empty(), "empties when the last member leaves");
    }

    #[test]
    fn no_town_portal_in_a_dungeon() {
        let d = DungeonInstance::new(1, forest(), 0, 0);
        assert!(!d.town_portal_allowed());
    }

    #[test]
    fn try_move_slides_on_walls_and_respects_doors() {
        let def = forest(); // floor 0: `#>.t.a.X.k..........s#`, door D1 = X at cell 7, lever L1 at 5
        let mut d = DungeonInstance::new(1, def, 0, 0);
        let start = d.enter("p"); // entrance cell (1,1) → centre (1.5,1.5)
        // Into the wall row (downward) is blocked — position unchanged.
        assert_eq!(d.try_move("p", 0.0, 1.0, 0.5).unwrap(), start, "a wall blocks the move");
        // Along the open corridor (rightward) moves freely on the same row.
        let r = d.try_move("p", 1.0, 0.0, 0.5).unwrap();
        assert!(r.x > start.x && (r.y - start.y).abs() < 1e-9, "corridor is walkable");
        // A closed door blocks; opening its lever lets you through.
        d.set_pos("p", 0, Position { x: 6.5, y: 1.5 }); // just before door D1 (cell 7)
        assert_eq!(d.try_move("p", 1.0, 0.0, 1.0).unwrap(), Position { x: 6.5, y: 1.5 }, "closed door blocks");
        d.activate("L1");
        assert!(d.try_move("p", 1.0, 0.0, 1.0).unwrap().x > 6.5, "the opened door passes");
    }

    // --- instance: barriers open only when their puzzle is solved ---

    #[test]
    fn a_lever_opens_its_door() {
        let def = forest(); // door D1 opens when lever L1 is active
        let mut d = DungeonInstance::new(1, def, 0, 0);
        let (df, dpos) = cell(def, "D1");
        assert!(!d.walkable(df, dpos), "closed door blocks movement");
        let opened = d.activate("L1");
        assert!(opened.contains(&"D1".to_string()));
        assert!(d.walkable(df, dpos), "door is walkable once the lever is flipped");
    }

    #[test]
    fn a_co_op_gate_needs_all_three_plates() {
        let def = forest(); // gate G1 = all[P1,P2,P3]
        let mut d = DungeonInstance::new(1, def, 0, 0);
        assert!(d.activate("P1").is_empty(), "one plate is not enough");
        assert!(d.activate("P2").is_empty(), "two plates is not enough");
        let opened = d.activate("P3");
        assert!(opened.contains(&"G1".to_string()), "all three opens the co-op gate");
    }

    #[test]
    fn a_keyed_door_opens_once_the_key_is_held() {
        let def = forest(); // door D2 = has_key(K1)
        let mut d = DungeonInstance::new(1, def, 0, 0);
        let (df, dpos) = cell(def, "D2");
        assert!(!d.walkable(df, dpos));
        d.activate("K1");
        assert!(d.walkable(df, dpos));
    }

    #[test]
    fn activating_a_non_emitter_does_nothing() {
        let mut d = DungeonInstance::new(1, forest(), 0, 0);
        assert!(d.activate("D1").is_empty(), "you can't 'activate' a door");
        assert!(!d.is_open("D1"));
    }

    // --- instance: stairs + exit ---

    #[test]
    fn stairs_link_the_two_floors_both_ways() {
        let def = forest(); // stair S1: down on floor 0, up on floor 1
        let d = DungeonInstance::new(1, def, 0, 0);
        let down = def.placements.iter().find(|p| p.id == "S1" && p.dir == Some(StairDir::Down)).unwrap();
        let up = def.placements.iter().find(|p| p.id == "S1" && p.dir == Some(StairDir::Up)).unwrap();
        let dest = d.stair_dest(down.floor, cell_center(down.x, down.y)).unwrap();
        assert_eq!(dest, (up.floor, cell_center(up.x, up.y)), "down → up endpoint");
        let back = d.stair_dest(up.floor, cell_center(up.x, up.y)).unwrap();
        assert_eq!(back, (down.floor, cell_center(down.x, down.y)), "and back");
        assert!(d.stair_dest(0, cell_center(0, 0)).is_none(), "a wall corner is not a stair");
    }

    #[test]
    fn exit_is_detected_only_on_the_exit_cell() {
        let def = forest();
        let d = DungeonInstance::new(1, def, 0, 0);
        let e = &def.exits[0];
        assert!(d.at_exit(e.floor, cell_center(e.x, e.y)));
        assert!(!d.at_exit(0, cell_center(0, 0)));
    }

    // --- difficulty stamp ---

    #[test]
    fn effective_distance_grows_with_depth() {
        let d = DungeonInstance::new(1, forest(), 250, 20);
        assert_eq!(d.effective_distance(0), 250, "floor 0 = the stamped entry distance");
        assert_eq!(d.effective_distance(1), 270, "floor 1 adds one depth step");
        assert_eq!(d.effective_distance(3), 310);
    }

    // --- DG-5: chest loot resolution ---

    #[test]
    fn a_rolled_chest_rolls_at_its_floors_effective_distance() {
        // verdant_barrow's `vault` is a Rolled chest on floor 1.
        let def = forest();
        let d = DungeonInstance::new(1, def, 400, 25);
        let floor = def.placements.iter().find(|p| p.id == "vault").unwrap().floor;
        let r = d.resolve_chest("vault", &balance(), 4, 1.0, 99).unwrap();
        assert_eq!(r.effective_distance, d.effective_distance(floor));
        assert_eq!(r.effective_distance, 400 + floor as i64 * 25, "rides the stamp, not local position");
        assert!(r.rolled.is_some(), "a Rolled chest produces a roll");
        assert!(r.authored.is_empty());
    }

    #[test]
    fn a_hybrid_chest_grants_the_authored_relic_and_a_roll() {
        // sunken_vault's `sun_relic` is Hybrid: guaranteed relic + a roll.
        let d = DungeonInstance::new(1, desert(), 600, 30);
        let r = d.resolve_chest("sun_relic", &balance(), 4, 1.0, 7).unwrap();
        assert!(r.rolled.is_some(), "hybrid rolls too");
        assert_eq!(r.authored.len(), 1);
        assert_eq!(r.authored[0].gear.as_deref(), Some("sunspine_relic"));
    }

    #[test]
    fn a_delve_chest_pays_its_own_floors_material() {
        let def = meld_dungeon_content::by_name("underfold").unwrap();
        let (d, bal) = (DungeonInstance::new(1, def, 400, 25), balance());
        let mut floors = HashSet::new();
        for p in &def.placements {
            for loot in (0..40).filter_map(|s| d.resolve_chest(&p.id, &bal, 6, 1.0, s)?.rolled) {
                for (kind, _) in loot.materials {
                    assert_eq!(kind, place_material(def.floor_biome(p.floor)), "floor {}", p.floor);
                    floors.insert(def.floor_biome(p.floor));
                }
            }
        }
        assert!(floors.len() > 6, "{floors:?}");
    }

    /// DG-103: every monster part a recipe asks for is dropped on some floor of the first
    /// release's delves, by its ordinary creatures or by the floor itself.
    #[test]
    fn every_trophy_recipe_can_be_made_from_ordinary_delve_fights() {
        use meld_proto::materials::{is_class, MaterialClass};
        let bal = balance();
        let biomes: HashSet<&str> = ["sunken_garden", "underfold"]
            .iter()
            .filter_map(|d| meld_dungeon_content::by_name(d))
            .flat_map(|d| (0..d.grids.len()).map(|f| d.floor_biome(f)))
            .collect();
        let parts: HashSet<&str> = biomes
            .iter()
            .flat_map(|b| meld_world::creatures_for_biome(b))
            .map(|kind| bal.creature[*kind].loot_kind.as_str())
            .chain(biomes.iter().map(|b| place_material(b)))
            .collect();
        for r in meld_proto::consumables::RECIPES {
            for (kind, _) in r.inputs.iter().filter(|(k, _)| is_class(k, MaterialClass::Trophy)) {
                assert!(parts.contains(kind), "{} needs {kind}, which no delve drops", r.key);
            }
        }
    }

    #[test]
    fn chest_loot_is_deterministic_in_the_seed() {
        let d = DungeonInstance::new(1, forest(), 400, 25);
        let a = d.resolve_chest("vault", &balance(), 4, 1.0, 1234);
        let b = d.resolve_chest("vault", &balance(), 4, 1.0, 1234);
        assert_eq!(a, b, "same seed → same loot");
    }

    #[test]
    fn deeper_dungeons_out_scale_shallower_ones_on_average() {
        // Aggregate chit yield rises with the stamped distance (depth axis, design §6).
        let bal = balance();
        let sum = |level: i64| -> i64 {
            (0..64u64)
                .filter_map(|s| {
                    DungeonInstance::new(1, forest(), level, 25)
                        .resolve_chest("vault", &bal, 4, 1.0, s)
                        .and_then(|r| r.rolled)
                        .map(|l| l.chits)
                })
                .sum()
        };
        assert!(sum(1500) > sum(100), "a deep barrow out-rewards a shallow one");
    }

    #[test]
    fn a_boss_gated_chest_opens_only_after_the_boss_dies() {
        let def = forest(); // vault chest is `when = boss_dead(B1)`
        let mut d = DungeonInstance::new(1, def, 0, 0);
        assert!(!d.chest_openable("vault"), "sealed until the boss falls");
        d.activate("B1"); // boss defeated → boss_dead(B1)
        assert!(d.chest_openable("vault"), "now lootable");
        assert!(d.open_chest("vault"), "opens once");
        assert!(!d.chest_openable("vault"), "and only once");
        assert!(!d.open_chest("vault"));
    }

    #[test]
    fn the_door_you_came_in_by_is_a_way_out() {
        // A dungeon refuses Town Portal, so before this the only ways out were the far
        // exit or dying — a player who could not find the exit had to bin the run.
        let def = forest();
        let mut d = DungeonInstance::new(1, def, 0, 0);
        let spawn = d.enter("p");

        // Standing in the doorway the instant you arrive must NOT eject you.
        assert!(!d.at_exit_for("p"), "entering would bounce you straight back out");

        // Walk into the dungeon proper: no longer on a way out.
        let inside = Position { x: spawn.x + 2.0, y: spawn.y };
        d.set_pos("p", 0, inside);
        assert!(!d.at_exit_for("p"));

        // Come back to the doorway and it lets you leave.
        d.set_pos("p", 0, spawn);
        assert!(d.at_exit_for("p"), "turning back must be possible");

        // The authored far exit still works.
        let e = &def.exits[0];
        d.set_pos("p", e.floor, cell_center(e.x, e.y));
        assert!(d.at_exit_for("p"), "the far exit must still let you out");
    }

    #[test]
    fn a_stair_does_not_bounce_you_straight_back() {
        // A stair fires on CONTACT and delivers you onto its partner, which is itself
        // a stair cell. A move step is a fraction of a cell, so without disarming the
        // arrival cell the next move re-triggers it and the player ping-pongs between
        // floors forever — which is exactly what a one-cell-wide corridor produced.
        let def = forest();
        let mut d = DungeonInstance::new(1, def, 0, 0);
        d.enter("p");
        let (sf, sp) = cell(def, "S1");
        d.set_pos("p", sf, sp);

        let (df, dp) = d.stair_dest_for("p").expect("standing on a stair, it should fire");
        assert_ne!(df, sf, "the stair should take us to the other floor");
        d.take_stair("p", df, dp);
        assert_eq!(d.occupant("p").unwrap().floor, df);

        // Still inside the arrival cell: the stair stays disarmed however much we
        // shuffle, so we never bounce.
        for _ in 0..8 {
            assert!(d.stair_dest_for("p").is_none(), "bounced back off the arrival cell");
            d.try_move("p", 0.05, 0.0, 0.05);
            assert_eq!(d.occupant("p").unwrap().floor, df, "left the floor without walking off");
        }

        // Step clear of it and it re-arms, so the stair is still usable both ways.
        let far = Position { x: dp.x + 2.0, y: dp.y };
        d.set_pos("p", df, far);
        assert!(d.occupant("p").unwrap().arrived_on.is_none(), "leaving re-arms the stair");
        d.set_pos("p", df, dp);
        assert!(d.stair_dest_for("p").is_some(), "stepping back on should work again");
    }

    #[test]
    fn walking_up_to_a_boss_does_not_count_as_killing_it() {
        // A boss's active flag MEANS `boss_dead(...)`. It is in `activates_on_reach`
        // for the solvability validator's benefit (a boss you can reach is one you can
        // beat), but taking that literally at runtime let contact both suppress the
        // fight and unlock the boss-gated vault without a single blow.
        let def = forest();
        let mut d = DungeonInstance::new(1, def, 0, 0);
        d.enter("p");
        let (bf, bp) = cell(def, "B1");

        d.activate_at(bf, bp);
        assert!(!d.is_active("B1"), "standing on the boss must not mark it dead");
        assert!(!d.chest_openable("vault"), "its vault must stay sealed");

        // Killing it is what counts, and that still works.
        d.activate("B1");
        assert!(d.is_active("B1"));
        assert!(d.chest_openable("vault"));
    }

    #[test]
    fn resolving_a_non_chest_is_none() {
        let d = DungeonInstance::new(1, forest(), 100, 10);
        assert!(d.resolve_chest("L1", &balance(), 4, 1.0, 0).is_none(), "a lever is not a chest");
        assert!(d.resolve_chest("nope", &balance(), 4, 1.0, 0).is_none());
    }

    // --- DG-4: traps + disarm ---

    #[test]
    fn traps_start_armed() {
        assert_eq!(DungeonInstance::new(1, forest(), 0, 0).trap_state("T1"), Some(TrapState::Armed));
        assert_eq!(DungeonInstance::new(1, desert(), 0, 0).trap_state("T2"), Some(TrapState::Armed));
        assert_eq!(DungeonInstance::new(1, forest(), 0, 0).trap_state("L1"), None, "a lever is not a trap");
    }

    #[test]
    fn an_armed_trap_springs_on_its_cell_and_stays_armed() {
        let def = forest();
        let mut d = DungeonInstance::new(1, def, 300, 20);
        let (tf, tp) = cell(def, "T1"); // thorns, floor 0
        let hit = d.spring_trap(tf, tp).expect("armed trap fires");
        assert_eq!(hit.kind, "thorns");
        assert_eq!(hit.severity, d.effective_distance(tf), "severity rides the stamped distance");
        assert!(d.spring_trap(tf, tp).is_some(), "still armed after firing (persistent hazard)");
        // Not on an empty cell.
        let (_, entrance) = { let e = &def.entrances[0]; (e.floor, cell_center(e.x, e.y)) };
        assert!(d.spring_trap(0, entrance).is_none());
    }

    /// The smallest `seed` for which a disarm at the given odds resolves to `want`.
    fn seed_for(def: &'static DungeonDef, dex: i32, is_shifter: bool, div: f64, bonus: f64, want_disarm: bool) -> u64 {
        let (tf, tp) = cell(def, "T1");
        (0u64..10_000)
            .find(|s| {
                let mut d = DungeonInstance::new(1, def, 0, 0);
                let got = d.attempt_disarm(tf, tp, dex, is_shifter, div, bonus, *s);
                matches!(got, DisarmOutcome::Disarmed(_)) == want_disarm
            })
            .unwrap()
    }

    #[test]
    fn a_successful_disarm_neutralises_the_trap() {
        let def = forest();
        let (tf, tp) = cell(def, "T1");
        let seed = seed_for(def, 100_000, false, 100.0, 0.0, true);
        let mut d = DungeonInstance::new(1, def, 0, 0);
        assert!(matches!(d.attempt_disarm(tf, tp, 100_000, false, 100.0, 0.0, seed), DisarmOutcome::Disarmed(_)));
        assert_eq!(d.trap_state("T1"), Some(TrapState::Disarmed));
        assert!(d.spring_trap(tf, tp).is_none(), "a disarmed trap no longer fires");
        assert_eq!(
            d.attempt_disarm(tf, tp, 100_000, false, 100.0, 0.0, seed),
            DisarmOutcome::AlreadyDisarmed
        );
    }

    #[test]
    fn a_failed_disarm_springs_the_trap_and_leaves_it_armed() {
        let def = forest();
        let (tf, tp) = cell(def, "T1");
        let seed = seed_for(def, 0, false, 100.0, 0.0, false); // p clamps to 0.05
        let mut d = DungeonInstance::new(1, def, 500, 0);
        match d.attempt_disarm(tf, tp, 0, false, 100.0, 0.0, seed) {
            DisarmOutcome::Sprung(hit) => assert_eq!(hit.kind, "thorns"),
            other => panic!("expected Sprung, got {other:?}"),
        }
        assert_eq!(d.trap_state("T1"), Some(TrapState::Armed), "a fumbled disarm leaves it armed");
    }

    #[test]
    fn the_shifter_is_far_better_at_disarming() {
        let def = forest();
        let (tf, tp) = cell(def, "T1");
        // A middling Dex: base p ≈ 0.10, Shifter p ≈ 0.60.
        let count = |shifter: bool| {
            (0..300u64)
                .filter(|s| {
                    let mut d = DungeonInstance::new(1, def, 0, 0);
                    matches!(
                        d.attempt_disarm(tf, tp, 10, shifter, 100.0, 0.5, *s),
                        DisarmOutcome::Disarmed(_)
                    )
                })
                .count()
        };
        let (plain, shifter) = (count(false), count(true));
        assert!(shifter > plain * 3, "shifter {shifter} ≫ plain {plain}");
    }

    #[test]
    fn a_non_disarmable_trap_cannot_be_disarmed() {
        let def = desert(); // T2 is the dart, disarmable = false
        let (tf, tp) = cell(def, "T2");
        let mut d = DungeonInstance::new(1, def, 0, 0);
        assert_eq!(
            d.attempt_disarm(tf, tp, 100_000, true, 100.0, 0.5, 1),
            DisarmOutcome::NotDisarmable
        );
        assert_eq!(d.trap_state("T2"), Some(TrapState::Armed), "still a live hazard");
    }

    #[test]
    fn disarming_a_non_trap_cell_is_not_a_trap() {
        let def = forest();
        let (lf, lp) = cell(def, "L1");
        let mut d = DungeonInstance::new(1, def, 0, 0);
        assert_eq!(d.attempt_disarm(lf, lp, 50, false, 100.0, 0.0, 0), DisarmOutcome::NotATrap);
    }
}

#[cfg(test)]
mod delve_tests {
    use super::*;

    fn stair(seed: u64) -> DungeonInstance {
        let def = meld_dungeon_content::by_name("underfold").unwrap();
        DungeonInstance::new(1, def, 0, 25).roll(seed, 12.5)
    }

    fn here(d: &DungeonInstance, floor: usize, want: impl Fn(&ObjectKind) -> bool) -> Vec<Id> {
        d.def()
            .placements
            .iter()
            .filter(|p| p.floor == floor && d.def().objects.get(&p.id).is_some_and(&want))
            .map(|p| p.id.clone())
            .collect()
    }

    fn walk() -> PackStep {
        PackStep { wander_speed: 1.2, chase_speed: 3.0, leash: 5.0, chase_leash: 12.0, sight: 6.0, rest_ticks: 10, keeps_off: 1.2, slow_within: 6.0, hold: HoldOut { speed: 4.0, sight_mult: 2.0 }, seated_sight: 2.0, waves_pile_in: false, flight: Flight::default(), stray: StrayStep { speed: 2.0, watched_from: 9.0, shy: 1.2 } }
    }

    /// The Underfold with the hidden floor beside it, and who stands where on the slime's.
    fn beside(seed: u64) -> (DungeonInstance, usize, Position, Position) {
        let base = meld_dungeon_content::by_name("underfold").unwrap();
        let def = meld_dungeon_content::draw(base, seed, &meld_dungeon_content::DrawRules {
            tiles_per_sec: 4.0,
            escape_walk_mult: 3.0,
            escape_secs_per_pack: 20.0,
            reach_level_share: 0.5,
            survive_wave_secs: 30,
            survive_wave_packs: 1,
            survive_pack_share: 0.5,
            shop_floors: 2,
        });
        let def = meld_dungeon_content::join_aside(def, meld_dungeon_content::by_name("gathering").unwrap(), seed);
        let end = |id: &str| def.placements.iter().find(|p| p.id == id).map(|p| (p.floor, cell_center(p.x, p.y)));
        let ((floor, home), (_, crack)) = (end(STRAY).expect("a slime"), end(CRACK).expect("a crack"));
        let mut d = DungeonInstance::new(1, Box::leak(Box::new(def)), 0, 25);
        d.enter("p");
        d.set_pos("p", floor, home);
        (d, floor, home, crack)
    }

    /// Someone who walks where the slime walks, `behind` tiles back if they can.
    fn follow(d: &mut DungeonInstance, floor: usize, ticks: u64) -> u64 {
        let none = HashSet::new();
        for now in 0..ticks {
            if d.crack_open() {
                return now;
            }
            let at = d.packs[STRAY].pos;
            let at = Position::new(at.x + 0.01, at.y + 0.01);
            let q = [Quarry { floor, pos: at, sight_mult: 1.0, slow: 1.0, fighting: false }];
            d.step_packs(now, 0.1, &walk(), &q, &none);
        }
        ticks
    }

    /// DG-122.
    #[test]
    fn a_pack_does_not_notice_who_comes_up_behind_it_until_it_is_after_them() {
        let mut d = DungeonInstance::new(1, meld_dungeon_content::by_name("sunken_garden").unwrap(), 0, 0);
        let (id, home) = d
            .packs()
            .filter(|(_, b)| b.floor == 0)
            .find(|(_, b)| (1..=3).all(|n| d.walkable(0, Position::new(b.home.x - f64::from(n), b.home.y))))
            .map(|(id, b)| (id.clone(), b.home))
            .expect("a pack with open floor west of it");
        let hero = Position::new(home.x - 3.0, home.y);
        let q = [Quarry { floor: 0, pos: hero, sight_mult: 1.0, slow: 1.0, fighting: false }];
        let mut seen = |facing: (f64, f64), hunting: bool| {
            d.stand_pack(&id, home, hunting);
            let b = d.packs.get_mut(&id).unwrap();
            (b.facing, b.rest_until) = (facing, 100);
            d.step_packs(1, 0.1, &walk(), &q, &HashSet::new());
            d.packs[&id].hunting
        };
        assert!(seen((-1.0, 0.0), false), "it looked straight at them");
        assert!(seen((0.0, 1.0), false), "beside it is not behind it");
        assert!(!seen((1.0, 0.0), false), "it has eyes in the back of its head");
        assert!(seen((1.0, 0.0), true), "one already after them forgot them by turning");
        let opens = meld_world::approach_of(&hero, (1.0, 0.0), &home, (1.0, 0.0));
        assert!(matches!(opens, meld_world::Approach::AtItsBack), "unnoticed, and still no surprise");
    }

    #[test]
    fn the_slime_leads_whoever_follows_it_to_a_crack_that_was_not_there() {
        for seed in 0..40 {
            let (mut d, floor, home, crack) = beside(seed);
            assert_eq!(d.stair_dest(floor, crack), None, "seed {seed}: open before it was found");
            let took = follow(&mut d, floor, 1_200);
            assert!(d.crack_open(), "seed {seed}: from {home:?} it never got to {crack:?}");
            assert!(took > 100, "seed {seed}: gone in {took} ticks");
            let (to, _) = d.stair_dest(floor, crack).expect("a way down");
            assert_eq!(Some(to), d.def().hidden_floor());
            assert!(!d.is_present(STRAY) || d.is_active(STRAY), "seed {seed}: it is still about");
        }
    }

    #[test]
    fn it_never_crawls_into_somebody_and_goes_on_when_they_step_aside() {
        let none = HashSet::new();
        for seed in 0..12 {
            let (mut d, floor, ..) = beside(seed);
            let road = d.road_home.clone();
            let start = d.packs[STRAY].pos;
            let from = road[&cell_of(start).unwrap()];
            // Somebody standing four steps down its road.
            let ahead = |to: usize, near: Position| {
                road.iter()
                    .filter(|(_, n)| **n + 4 == to)
                    .map(|(c, _)| cell_center(c.0, c.1))
                    .min_by(|a, b| a.distance_to(&near).total_cmp(&b.distance_to(&near)))
                    .unwrap()
            };
            let q = [Quarry { floor, pos: ahead(from, start), sight_mult: 1.0, slow: 1.0, fighting: false }];
            for now in 0..200 {
                d.step_packs(now, 0.1, &walk(), &q, &none);
                assert!(d.packs[STRAY].pos.distance_to(&q[0].pos) > 1.0, "seed {seed}: it ran into them");
            }
            follow(&mut d, floor, 1_200);
            assert!(d.crack_open(), "seed {seed}: it never went on");
        }
    }

    #[test]
    fn nobody_watching_it_waits_and_killed_it_shows_nothing() {
        let (mut d, floor, _, crack) = beside(3);
        let home = d.packs[STRAY].pos;
        let none = HashSet::new();
        for now in 0..400 {
            d.step_packs(now, 0.1, &walk(), &[], &none);
        }
        assert_eq!(d.packs[STRAY].pos, home);
        d.activate(STRAY);
        follow(&mut d, floor, 400);
        assert!(!d.crack_open());
        assert_eq!(d.stair_dest(floor, crack), None);
    }

    #[test]
    fn going_down_the_crack_finishes_no_floor() {
        let (mut d, floor, _, crack) = beside(5);
        follow(&mut d, floor, 1_200);
        let (to, pos) = d.stair_dest(floor, crack).unwrap();
        let before = d.beat_clock.len();
        d.take_stair("p", to, pos);
        assert_eq!(d.beat_clock.len(), before);
        assert!(!d.clears_floor("p", floor, to));
        assert_eq!(d.stair_dest(to, pos).map(|(f, _)| f), Some(floor), "and there is a way back up");
    }

    fn packs(d: &DungeonInstance) -> Vec<(Id, PackBody)> {
        let mut v: Vec<(Id, PackBody)> = d.packs.iter().map(|(id, b)| (id.clone(), *b)).collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }

    #[test]
    fn packs_wander_off_their_spawn_and_stay_on_their_leash() {
        let mut d = stair(5);
        assert!(!d.packs.is_empty(), "a delve with no packs");
        let none = HashSet::new();
        let mut strayed = HashSet::new();
        for now in 0..600 {
            d.step_packs(now, 0.1, &walk(), &[], &none);
            for (id, b) in packs(&d) {
                assert!(d.walkable(b.floor, b.pos), "{id} stands in a wall at {:?}", b.pos);
                assert!(b.pos.distance_to(&b.home) <= walk().leash + 0.75, "{id} slipped its leash");
                if b.pos.distance_to(&b.home) > 1.0 {
                    strayed.insert(id);
                }
            }
        }
        assert!(strayed.len() * 2 > d.packs.len(), "only {} of {} packs ever moved", strayed.len(), d.packs.len());
    }

    #[test]
    fn a_pack_that_sees_you_runs_you_down_and_one_that_cannot_does_not() {
        let d0 = stair(9);
        let none = HashSet::new();
        let mut chased = 0;
        let mut hidden = 0;
        for (id, b) in packs(&d0) {
            let grid = &d0.def().grids[b.floor];
            let cells = (0..grid.width).flat_map(|x| (0..grid.height).map(move |y| (x, y)));
            for (x, y) in cells {
                let at = cell_center(x, y);
                let far = at.distance_to(&b.home);
                if !(3.0..5.0).contains(&far) || !d0.walkable(b.floor, at) {
                    continue;
                }
                let mut d = stair(9);
                let q = [Quarry { floor: b.floor, pos: at, sight_mult: 1.0, slow: 1.0, fighting: false }];
                for now in 0..40 {
                    d.step_packs(now, 0.1, &walk(), &q, &none);
                    let p = d.packs[&id];
                    assert!(d.walkable(p.floor, p.pos), "{id} chased into a wall");
                }
                let reached = d.pack_touching(b.floor, at, 1.2, |_, _| true).is_some_and(|(t, _)| *t == id);
                if d0.in_sight(b.floor, b.home, at) {
                    assert!(d.packs[&id].hunting || reached, "{id} saw ({x},{y}) and did not come");
                    chased += usize::from(reached);
                } else if !d.packs[&id].hunting {
                    hidden += 1;
                }
                break;
            }
        }
        assert!(chased > 0, "no pack ever caught anyone");
        let _ = hidden;
    }

    /// The cells of `floor` a hero can stand in.
    fn open_cells(d: &DungeonInstance, floor: usize) -> Vec<(usize, usize)> {
        let grid = &d.def().grids[floor];
        (0..grid.width)
            .flat_map(|x| (0..grid.height).map(move |y| (x, y)))
            .filter(|&(x, y)| d.walkable(floor, cell_center(x, y)))
            .collect()
    }

    /// From any standing place you see your own cell and the walls round you, and never
    /// a cell whose straight line from you runs through stone (DG-20).
    #[test]
    fn you_see_up_to_the_walls_and_not_through_them() {
        let d = stair(3);
        let mut hidden_by_stone = 0;
        for &(x, y) in open_cells(&d, 0).iter().step_by(97) {
            let eye = cell_center(x, y);
            let seen: HashSet<(usize, usize)> = d.sight(0, eye, 9.0).into_iter().collect();
            assert!(seen.contains(&(x, y)), "({x},{y}) cannot see where it stands");
            for (dx, dy) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                let (nx, ny) = ((x as i64 + dx) as usize, (y as i64 + dy) as usize);
                if d.opaque(0, nx, ny) {
                    assert!(seen.contains(&(nx, ny)), "({x},{y}) cannot see the wall beside it");
                }
            }
            for &(tx, ty) in &open_cells(&d, 0) {
                let at = cell_center(tx, ty);
                if eye.distance_to(&at) > 8.0 {
                    continue;
                }
                let steps = (eye.distance_to(&at) * 8.0).ceil() as usize;
                let blocked = (0..=steps).any(|i| {
                    let t = i as f64 / steps.max(1) as f64;
                    let p = Position { x: eye.x + (at.x - eye.x) * t, y: eye.y + (at.y - eye.y) * t };
                    let (cx, cy) = (p.x as usize, p.y as usize);
                    // Stone well inside the line, not a corner it grazes.
                    d.opaque(0, cx, cy) && (p.x.fract() - 0.5).abs() < 0.3 && (p.y.fract() - 0.5).abs() < 0.3
                });
                if blocked {
                    hidden_by_stone += 1;
                    let near = Position {
                        x: eye.x.clamp(tx as f64 + 0.05, tx as f64 + 0.95),
                        y: eye.y.clamp(ty as f64 + 0.05, ty as f64 + 0.95),
                    };
                    if !d.clear_line(0, eye, near, (tx, ty)) {
                        assert!(!seen.contains(&(tx, ty)), "({x},{y}) sees ({tx},{ty}) through stone");
                    }
                }
            }
        }
        assert!(hidden_by_stone > 0, "no wall ever stood between two places");
    }

    /// What one of the group has seen stays explored for all of them, after they move on
    /// (DG-20).
    #[test]
    fn what_the_group_has_seen_stays_explored() {
        let mut d = stair(3);
        let cells = open_cells(&d, 0);
        let (a, b) = (cells[0], cells[cells.len() - 1]);
        assert!(!d.explored(0, a.0, a.1), "explored before anyone looked");
        d.reveal(0, cell_center(a.0, a.1), 9.0);
        d.reveal(0, cell_center(b.0, b.1), 9.0);
        for (x, y) in d.sight(0, cell_center(a.0, a.1), 9.0) {
            assert!(d.explored(0, x, y), "({x},{y}) forgotten once the eye moved on");
        }
        assert!(d.explored(0, b.0, b.1));
        assert!(!d.explored(1, a.0, a.1), "a floor nobody stood on is explored");
        let far = cells.iter().find(|c| {
            cell_center(c.0, c.1).distance_to(&cell_center(a.0, a.1)) > 30.0
                && cell_center(c.0, c.1).distance_to(&cell_center(b.0, b.1)) > 30.0
        });
        if let Some(&(x, y)) = far {
            assert!(!d.explored(0, x, y), "({x},{y}) explored from thirty cells off");
        }
    }

    #[test]
    fn a_wall_hides_you_from_a_pack() {
        let d0 = stair(9);
        let none = HashSet::new();
        let (id, b) = packs(&d0).into_iter().next().unwrap();
        let grid = &d0.def().grids[b.floor];
        let behind = (0..grid.width)
            .flat_map(|x| (0..grid.height).map(move |y| cell_center(x, y)))
            .find(|at| at.distance_to(&b.home) < 4.0 && d0.walkable(b.floor, *at) && !d0.in_sight(b.floor, b.home, *at));
        let Some(at) = behind else { return };
        let mut d = stair(9);
        d.step_packs(0, 0.1, &walk(), &[Quarry { floor: b.floor, pos: at, sight_mult: 1.0, slow: 1.0, fighting: false }], &none);
        assert!(!d.packs[&id].hunting, "{id} saw through a wall");
    }

    /// DG-64: on a floor about to come down the weaker packs run from the party, the stronger
    /// come on, and before that they all do.
    #[test]
    fn a_shaking_floor_sends_the_weaker_packs_running() {
        let limit = 100u32;
        let escape = |seed| {
            let mut def = meld_dungeon_content::by_name("underfold").unwrap().clone();
            def.grids[0].goals = meld_dungeon_content::FloorGoals { time_limit: Some(limit), ..Default::default() };
            let mut d = DungeonInstance::from_owned(1, def, 0, 25).roll(seed, 12.5);
            d.enter("p");
            let _ = d.tick_floor_clocks(0, 100);
            d
        };
        let mut cfg = walk();
        cfg.flight = Flight { shaking_secs: 30, tick_ms: 100, speed: 3.0, below: 0.6 };
        let (d0, none) = (escape(9), HashSet::new());
        let (mut ran, mut stood) = (0, 0);
        for (id, b) in packs(&d0).into_iter().filter(|(_, b)| b.floor == 0) {
            let near = |x: f64, y: f64| Position { x: b.pos.x + x, y: b.pos.y + y };
            let Some(at) = [near(3.0, 0.0), near(-3.0, 0.0), near(0.0, 3.0), near(0.0, -3.0)]
                .into_iter()
                .find(|p| d0.walkable(0, *p) && d0.in_sight(0, b.pos, *p))
            else {
                continue;
            };
            let q = [Quarry { floor: 0, pos: at, sight_mult: 1.0, slow: 1.0, fighting: false }];
            let gap_after = |from: u64| {
                let mut d = escape(9);
                for now in from..from + 8 {
                    d.step_packs(now, 0.1, &cfg, &q, &none);
                    assert!(d.walkable(0, d.packs[&id].pos), "{id} ran into a wall");
                }
                (d.packs[&id].pos.distance_to(&at), d.packs[&id].hunting)
            };
            let (calm, _) = gap_after(300);
            assert!(calm < 3.0, "{id} would not come before the floor shook");
            let (gap, hunting) = gap_after(750);
            if d0.is_weak(&id, 0, 0.6) {
                assert!(!hunting && gap > calm, "{id} came on");
                ran += usize::from(gap > 3.5);
            } else {
                assert!(hunting && gap < 3.0, "{id} is strong and ran");
                stood += 1;
            }
        }
        assert!(ran > 3 && stood > 0, "{ran} ran and {stood} stood");
    }

    #[test]
    fn a_deterrent_shrinks_how_far_a_pack_sees_you() {
        let d0 = stair(9);
        let none = HashSet::new();
        let (id, b) = packs(&d0).into_iter().next().unwrap();
        let grid = &d0.def().grids[b.floor];
        let Some(at) = (0..grid.width)
            .flat_map(|x| (0..grid.height).map(move |y| cell_center(x, y)))
            .find(|at| (4.0..5.5).contains(&at.distance_to(&b.home)) && d0.walkable(b.floor, *at) && d0.in_sight(b.floor, b.home, *at))
        else {
            return;
        };
        let mut seen = stair(9);
        seen.step_packs(0, 0.1, &walk(), &[Quarry { floor: b.floor, pos: at, sight_mult: 1.0, slow: 1.0, fighting: false }], &none);
        let mut unseen = stair(9);
        unseen.step_packs(0, 0.1, &walk(), &[Quarry { floor: b.floor, pos: at, sight_mult: 0.5, slow: 1.0, fighting: false }], &none);
        assert!(seen.packs[&id].hunting && !unseen.packs[&id].hunting);
    }

    #[test]
    fn a_fight_draws_only_the_packs_already_on_its_trail() {
        let mut d = stair(9);
        let (id, b) = packs(&d).into_iter().next().unwrap();
        let from = b.pos;
        let at = [(3.0, 0.0), (-3.0, 0.0), (0.0, 3.0), (0.0, -3.0)]
            .map(|(x, y)| Position { x: from.x + x, y: from.y + y })
            .into_iter()
            .find(|p| d.in_sight(b.floor, from, *p))
            .expect("open floor");
        let fight = [Quarry { floor: b.floor, pos: at, sight_mult: 1.0, slow: 1.0, fighting: true }];
        d.step_packs(0, 0.1, &walk(), &fight, &HashSet::new());
        assert!(!d.pack(&id).unwrap().hunting, "it joined a fight it had no part in");
        d.stand_pack(&id, from, true);
        for now in 1..100 {
            d.step_packs(now, 0.1, &walk(), &fight, &HashSet::new());
        }
        let now = d.pack(&id).unwrap();
        let gap = now.pos.distance_to(&at);
        assert!(now.hunting && gap <= walk().keeps_off && gap > walk().keeps_off - 0.4, "it stands {gap} off");
    }

    #[test]
    fn a_pack_after_you_comes_round_the_corner_to_your_fight() {
        let d0 = stair(9);
        let (mut round, mut too_far) = (0, 0);
        let walk_most = walk().chase_leash;
        for (id, b) in packs(&d0) {
            let grid = &d0.def().grids[b.floor];
            let cells = (0..grid.width).flat_map(|x| (0..grid.height).map(move |y| cell_center(x, y)));
            let hidden = cells
                .filter(|at| (4.0..8.0).contains(&at.distance_to(&b.pos)) && d0.walkable(b.floor, *at))
                .map(|at| (at, d0.walk_field(b.floor, &[at]).get(&cell_of(b.pos).unwrap()).copied()))
                .find(|(at, walk)| walk.is_some_and(|w| (f64::from(w) - walk_most).abs() > 2.0) && !d0.in_sight(b.floor, b.pos, *at));
            let Some((at, Some(far))) = hidden else { continue };
            let in_reach = f64::from(far) <= walk_most;
            for after_you in [true, false] {
                let mut d = stair(9);
                d.stand_pack(&id, b.pos, after_you);
                let fight = [Quarry { floor: b.floor, pos: at, sight_mult: 1.0, slow: 1.0, fighting: true }];
                let others: HashSet<Id> = d.packs.keys().filter(|k| **k != id).cloned().collect();
                let came = (0..400).any(|now| {
                    d.step_packs(now, 0.1, &walk(), &fight, &others);
                    d.packs[&id].hunting && d.packs[&id].pos.distance_to(&at) <= walk().keeps_off
                });
                assert_eq!(came, after_you && in_reach, "{id} to a fight {far} steps off");
            }
            if in_reach { round += 1 } else { too_far += 1 }
        }
        assert!(round > 3 && too_far > 0, "{round} came round a corner, {too_far} had too far to walk");
    }

    #[test]
    fn packs_move_the_same_way_every_time_from_the_same_seed() {
        let none = HashSet::new();
        let run = || {
            let mut d = stair(21);
            for now in 0..300 {
                d.step_packs(now, 0.1, &walk(), &[], &none);
            }
            packs(&d)
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn a_pack_in_a_fight_holds_still_and_one_that_gets_up_starts_at_home() {
        let mut d = stair(4);
        let (id, _) = packs(&d).into_iter().next().unwrap();
        let none = HashSet::new();
        for now in 0..200 {
            d.step_packs(now, 0.1, &walk(), &[], &none);
        }
        let frozen: HashSet<Id> = std::iter::once(id.clone()).collect();
        let before = d.packs[&id];
        for now in 200..260 {
            d.step_packs(now, 0.1, &walk(), &[], &frozen);
        }
        assert_eq!(d.packs[&id].pos, before.pos);
        d.activate(&id);
        d.fell(&id, 1_000);
        assert!(d.pack_touching(before.floor, before.pos, 0.5, |_, _| true).is_none_or(|(t, _)| *t != id), "a beaten pack still touches");
        d.respawn(1_000_000, 1, 0.0);
        assert_eq!(d.packs[&id].pos, d.packs[&id].home);
    }

    const RETURNING: Returning = Returning { levels: 2, hunts_from: 2 };

    fn beat_and_raise(d: &mut DungeonInstance, id: &str) {
        d.activate(id);
        d.fell(id, 1_000);
        assert!(d.respawn(1_000_000, 1, 0.0) > 0);
    }

    #[test]
    fn a_pack_comes_back_stronger_and_from_the_second_time_hunts_from_anywhere() {
        let mut d = DungeonInstance::new(1, &survive_floor(), 0, 0);
        d.returning = RETURNING;
        let me = d.enter("p1");
        let quarry = [Quarry { floor: 0, pos: me, sight_mult: 1.0, slow: 1.0, fighting: false }];
        let drawn = d.drawn_level(0, "W1", 0).unwrap();
        assert_eq!(d.creature_level(0, "W1", 0), Some(drawn));

        beat_and_raise(&mut d, "W1");
        assert_eq!((d.returns("W1"), d.creature_level(0, "W1", 0)), (1, Some(drawn + 2)));
        assert_eq!(d.drawn_level(0, "W1", 0), Some(drawn), "what it pays from does not move");
        assert_eq!((d.returns("W2"), d.creature_level(0, "W2", 0)), (0, d.drawn_level(0, "W2", 0)));
        assert!(!d.packs["W1"].summoned, "the first time it only gets up");

        beat_and_raise(&mut d, "W1");
        assert_eq!(d.creature_level(0, "W1", 0), Some(drawn + 4));
        assert!(!d.pin_pack("W1", 100), "a hunt is not held off by one cast");
        let arrived = (0..600).any(|now| {
            d.step_packs(now, 0.1, &walk(), &quarry, &HashSet::new());
            d.pack_touching(0, me, 1.5, |_, _| true).is_some_and(|(id, _)| id == "W1")
        });
        assert!(arrived, "it never came: {:?}", d.packs["W1"]);
    }

    #[test]
    fn a_wave_that_raises_a_pack_counts_and_a_held_floor_does_not_call_off_a_hunt() {
        let mut d = DungeonInstance::new(1, &survive_floor(), 0, 0);
        d.returning = RETURNING;
        d.enter("p1");
        for id in ["W1", "W2"] {
            d.activate(id);
            d.fell(id, 0);
        }
        assert_eq!(hold(&mut d, 10), 1);
        assert_eq!((d.returns("W1"), d.returns("W2")), (1, 0));
        beat_and_raise(&mut d, "W1");
        let _ = hold(&mut d, 1_210);
        assert!(d.floor_held(0));
        assert!(d.packs["W1"].summoned && d.returns("W1") == 2);
    }

    /// The floors that are depths: every one but the shop, each by its first level.
    fn depths(d: &DungeonInstance) -> Vec<usize> {
        (0..d.def().grids.len()).filter(|f| !d.def().grids[*f].shop && !d.def().grids[*f].continues).collect()
    }

    #[test]
    fn a_pinned_pack_stands_still_until_the_pin_runs_out() {
        let mut d = stair(4);
        let (id, body) = packs(&d).into_iter().next().unwrap();
        let none = HashSet::new();
        let right_by = [Quarry { floor: body.floor, pos: body.pos, sight_mult: 1.0, slow: 1.0, fighting: false }];
        assert!(d.pin_pack(&id, 100));
        assert!(d.pinned(&id, 99) && !d.pinned(&id, 100));
        for now in 0..100 {
            d.step_packs(now, 0.1, &walk(), &right_by, &none);
        }
        assert_eq!(d.packs[&id].pos, body.pos, "a pinned pack moved");
        assert!(!d.packs[&id].hunting, "a pinned pack hunted");
        let moved = (100..400).any(|now| {
            d.step_packs(now, 0.1, &walk(), &[], &none);
            d.packs[&id].pos != body.pos
        });
        assert!(moved, "the pin never let go");
        d.activate(&id);
        assert!(!d.pin_pack(&id, 1_000), "a pack in a fight was pinned");
    }

    #[test]
    fn way_sense_finds_the_stairs_and_only_the_stairs() {
        let mut d = stair(3);
        let def = d.def().clone();
        let stair_at = def
            .placements
            .iter()
            .find(|p| p.floor == 0 && matches!(def.objects.get(&p.id), Some(ObjectKind::Stair)))
            .map(|p| (p.x, p.y))
            .expect("a stair on the first floor");
        let from = cell_center(stair_at.0, stair_at.1);
        assert!(!d.explored(0, stair_at.0, stair_at.1));
        d.sense_ways(0, from, 3.0);
        assert!(d.explored(0, stair_at.0, stair_at.1), "the stair was not sensed");
        let grid = &def.grids[0];
        let found = (0..grid.width).flat_map(|x| (0..grid.height).map(move |y| (x, y))).filter(|&(x, y)| d.explored(0, x, y)).count();
        assert!(found <= 3, "way sense revealed {found} cells, not just the ways");
    }

    #[test]
    fn each_run_shows_a_different_few_of_the_chests_and_nodes() {
        let chest = |k: &ObjectKind| matches!(k, ObjectKind::Chest { .. });
        let mut seen = std::collections::HashSet::new();
        for seed in 0..40 {
            let d = stair(seed);
            for floor in (0..d.def().grids.len()).filter(|f| !d.def().grids[*f].shop) {
                let g = &d.def().grids[floor];
                let shown: Vec<Id> =
                    here(&d, floor, chest).into_iter().filter(|id| d.is_present(id)).collect();
                assert_eq!(Some(shown.len()), g.chests, "floor {floor}");
                seen.extend(shown);
                let nodes = here(&d, floor, |k| matches!(k, ObjectKind::Node));
                assert_eq!(Some(nodes.iter().filter(|id| d.is_present(id)).count()), g.nodes);
            }
        }
        assert!(seen.len() > 20, "the same chests every time");
    }

    #[test]
    fn a_chest_that_sat_the_run_out_cannot_be_opened() {
        let d = stair(7);
        for id in here(&d, 0, |k| matches!(k, ObjectKind::Chest { .. })) {
            assert_eq!(d.chest_openable(&id), d.is_present(&id));
        }
    }

    #[test]
    fn monsters_stay_inside_their_floors_range_and_depth_follows() {
        let d = stair(3);
        for (floor, depth) in depths(&d).into_iter().enumerate().flat_map(|(depth, f)| {
            let span = d.def().floor_span(f);
            span.map(move |level| (level, depth))
        }) {
            let (lo, hi) = (depth as u32 * 10 + 1, depth as u32 * 10 + 10);
            let mut met = std::collections::HashSet::new();
            for id in here(&d, floor, |k| matches!(k, ObjectKind::Spawn { .. })) {
                for body in 0..3 {
                    let level = d.creature_level(floor, &id, body).unwrap();
                    assert!((lo..=hi).contains(&level), "floor {floor}: {level}");
                    met.insert(level);
                    // Drawn and fought must agree.
                    assert_eq!(d.creature_level(floor, &id, body), Some(level));
                }
            }
            assert!(met.len() > 3, "floor {floor}: every monster the same level");
            assert_eq!(d.effective_distance(floor), d.distance_for_level((lo + hi) / 2));
        }
    }

    #[test]
    fn a_floors_monsters_climb_from_its_door() {
        let d = stair(3);
        for floor in 0..d.def().grids.len() {
            let Some([lo, hi]) = d.def().grids[floor].levels else { continue };
            let fights = here(&d, floor, |k| matches!(k, ObjectKind::Spawn { .. }));
            if fights.len() < 2 {
                continue;
            }
            let mut by_depth: Vec<(f64, u32)> = fights
                .iter()
                .map(|id| (d.depth_into(floor, id).expect("depth"), d.creature_level(floor, id, 0).unwrap()))
                .collect();
            by_depth.sort_by(|a, b| a.0.total_cmp(&b.0));
            assert_eq!(by_depth[0].1, lo + ((by_depth[0].0 * f64::from(hi - lo)).round() as u32));
            assert!(by_depth[0].1 <= lo + (hi - lo) / 2, "floor {floor}: the nearest fight is not near the bottom");
            assert_eq!(by_depth.last().unwrap().1, hi, "floor {floor}: the furthest fight is not at the top");
            assert!(by_depth.windows(2).all(|w| w[0].1 <= w[1].1), "floor {floor}: a level falls going in");
        }
    }

    #[test]
    fn every_floor_with_a_pack_on_it_has_an_elite() {
        for def in meld_dungeon_content::delves() {
            for seed in 0..40 {
                let d = DungeonInstance::new(1, def, 0, 25).roll(seed, 12.5).with_elites(20);
                for first in (0..def.grids.len()).filter(|&f| !def.grids[f].continues) {
                    let span = def.floor_span(first);
                    let packs: Vec<&Id> = def
                        .placements
                        .iter()
                        .filter(|p| span.contains(&p.floor))
                        .filter(|p| matches!(def.objects.get(&p.id), Some(ObjectKind::Spawn { .. })) && !d.is_the_rabbit(&p.id))
                        .map(|p| &p.id)
                        .collect();
                    let elites = packs.iter().filter(|id| d.has_elite(id)).count();
                    if seed == 0 {
                        println!("{} grid {first} depth {}: {} packs, {elites} elite", def.name, def.depth_of(first), packs.len());
                    }
                    assert_eq!(elites, if packs.is_empty() { 0 } else { (packs.len() / 20).max(1) }, "{} grid {first} seed {seed}", def.name);
                }
            }
        }
    }

    /// DG-113: a run's chests come in every colour, and each holds what its colour says.
    #[test]
    fn a_red_or_blue_chest_holds_a_piece_of_its_own_kind() {
        let b = Balance::load_default().unwrap();
        for def in meld_dungeon_content::delves().filter(|d| d.name != "gathering") {
            let mut seen: HashMap<Insurance, usize> = HashMap::new();
            for seed in 0..60 {
                let mut d = DungeonInstance::new(1, def, 0, 25);
                d.descent_seed = seed;
                let d = d.roll(seed, 12.5);
                for (id, _) in def.objects.iter().filter(|(id, k)| {
                    d.is_present(id) && matches!(k, ObjectKind::Chest { loot: ChestLoot::Rolled | ChestLoot::Hybrid(_), .. })
                }) {
                    let lid = d.chest_lid(id, &b);
                    let gear = d.resolve_chest(id, &b, 6, 1.0, seed).unwrap().rolled.unwrap().gear;
                    match gear {
                        Some(g) => assert_eq!(g.insurance, lid, "{} {id}", def.name),
                        None => assert_eq!(lid, Insurance::Standard, "{} {id} is empty", def.name),
                    }
                    *seen.entry(lid).or_default() += 1;
                }
            }
            println!("{}: {seen:?} in 60 runs", def.name);
            assert!(seen.len() == 3 || seen.is_empty(), "{}: {seen:?}", def.name);
        }
    }

    #[test]
    fn a_node_gives_its_stock_and_no_more() {
        let mut d = stair(11);
        let id = here(&d, 0, |k| matches!(k, ObjectKind::Node))
            .into_iter()
            .find(|id| d.is_present(id))
            .unwrap();
        for _ in 0..3 {
            assert!(d.take_from_node(&id, 3));
        }
        assert!(!d.take_from_node(&id, 3));
        assert_eq!(d.node_remaining(&id, 3), 0);
    }

    #[test]
    fn going_home_from_an_inn_finishes_no_floor() {
        let def = meld_dungeon_content::by_name("sunken_garden").unwrap();
        let mut d = DungeonInstance::new(1, def, 0, 0);
        let way = &def.exits[0];
        d.enter("p1");
        assert!(d.clears_floor("p1", 2, way.floor));
        d.set_pos("p1", way.floor, cell_center(way.x, way.y));
        assert!(d.at_exit_for("p1"));
        assert_eq!((d.clears_by_exit("p1"), d.deepest_cleared("p1")), (None, 3));
    }

    #[test]
    fn a_descent_draws_its_traps_and_the_rest_are_only_floor() {
        let def = meld_dungeon_content::by_name("sunken_garden").unwrap();
        let mut picked = HashSet::new();
        for seed in 0..40 {
            let mut d = DungeonInstance::new(1, def, 0, 0).roll(seed, 12.5);
            assert_eq!(def.traps_on(0).count(), 0, "nothing on the first floor");
            for (floor, grid) in def.grids.iter().enumerate().skip(1) {
                let (here, gone): (Vec<_>, Vec<_>) = def.traps_on(floor).partition(|p| d.is_present(&p.id));
                assert_eq!((!grid.shop).then_some(here.len()), grid.traps, "seed {seed} floor {floor}");
                picked.insert(here.iter().map(|p| p.id.clone()).collect::<Vec<_>>());
                assert!(here.iter().all(|p| d.spring_trap(floor, cell_center(p.x, p.y)).is_some()));
                for p in gone {
                    assert!(d.spring_trap(floor, cell_center(p.x, p.y)).is_none());
                    assert_eq!(d.trap_state(&p.id), None);
                }
            }
        }
        assert!(picked.len() > 15, "only {} layouts in 40 descents", picked.len());
    }

    fn goal_source(goals: &str) -> String {
        format!(
            r#"
name = "goalroom"
biome = "forest"
delve = true
[legend]
b = "boss B1"
g = "spawn W1"
s = "stair S1 down"
u = "stair S1 up"
[boss.B1]
sprite = "ironmaw"
[spawn.W1]
count = 2
[[floor]]
levels = [1, 10]
{goals}
grid = """
##########
#>.g.b..s#
##########
"""
[[floor]]
levels = [11, 20]
grid = """
##########
#u......<#
##########
"""
"#
        )
    }

    fn goal_floor(goals: &str) -> DungeonDef {
        meld_dungeon_content::parse_and_validate(&goal_source(goals)).expect("valid")
    }

    /// Walk `pid` east along floor 0's corridor until they stop or change floor.
    fn walk_east(d: &mut DungeonInstance, pid: &str) {
        for _ in 0..80 {
            d.try_move(pid, 1.0, 0.0, 0.25);
            if let Some((f, p)) = d.stair_dest_for(pid) {
                d.take_stair(pid, f, p);
                return;
            }
        }
    }

    #[test]
    fn beat_boss_holds_the_stair_until_the_boss_falls() {
        let def = goal_floor("beat_boss = true");
        let mut d = DungeonInstance::new(1, &def, 0, 0);
        d.enter("p1");
        walk_east(&mut d, "p1");
        assert_eq!(d.occupant("p1").unwrap().floor, 0, "the stair is shut while the boss lives");
        assert!(d.occupant("p1").unwrap().pos.x < 8.0, "and the hero stopped short of it");
        d.activate("B1");
        walk_east(&mut d, "p1");
        assert_eq!(d.occupant("p1").unwrap().floor, 1, "the boss is dead, so the stair is open");
    }

    #[test]
    fn reach_level_is_judged_per_party() {
        let def = goal_floor("reach_level = 5");
        let mut d = DungeonInstance::new(1, &def, 0, 0);
        d.enter("strong");
        d.enter("weak");
        d.set_party_level("strong", 5);
        d.set_party_level("weak", 4);
        walk_east(&mut d, "strong");
        walk_east(&mut d, "weak");
        assert_eq!(d.occupant("strong").unwrap().floor, 1, "a party at level goes on");
        assert_eq!(d.occupant("weak").unwrap().floor, 0, "a party short of it is left behind");
        assert!(!d.way_on_open("weak", 0));
    }

    /// DG-219: a hunt's way on opens once the floor's elites are beaten, whoever else still
    /// stands, and only the elites stay down.
    #[test]
    fn a_hunt_opens_when_its_elites_are_down_and_only_they_stay_down() {
        let two_packs = goal_source("hunt_elites = true")
            .replace("#>.g.b..s#", "#>g.gb..s#")
            .replace("\"spawn W1\"", "\"spawn * 2\"")
            .replace("[spawn.W1]\ncount = 2\n", "");
        let def = meld_dungeon_content::parse_and_validate(&two_packs).expect("valid");
        let mut d = DungeonInstance::new(1, &def, 0, 0).with_elites(20);
        d.enter("p");
        let packs: Vec<Id> = def.placements.iter().map(|p| p.id.clone()).filter(|id| matches!(def.objects[id], ObjectKind::Spawn { .. })).collect();
        let (elite, other) = (packs.iter().find(|id| d.has_elite(id)).unwrap(), packs.iter().find(|id| !d.has_elite(id)).unwrap());
        assert_eq!(d.elites_left(0), 1);
        d.activate(other);
        d.fell(other, 1_000);
        assert!(!d.way_on_open("p", 0), "the elite still stands");
        assert_eq!(d.respawn(10_000_000, 1, 0.0), 1, "an ordinary pack gets back up");
        d.activate(elite);
        d.fell(elite, 1_000);
        assert_eq!((d.elites_left(0), d.way_to_elite("p", 0)), (0, None));
        assert!(d.way_on_open("p", 0), "with the other pack standing");
        assert_eq!(d.respawn(10_000_000, 1, 0.0), 0, "an elite stays down");
    }

    #[test]
    fn a_hunt_says_which_way_the_nearest_elite_is() {
        let turns = [(0.0, -5.0, "north"), (4.0, -4.0, "north-east"), (9.0, 1.0, "east"), (3.0, 3.0, "south-east"),
            (0.0, 2.0, "south"), (-2.0, 2.0, "south-west"), (-7.0, 0.0, "west"), (-7.0, -0.1, "west"), (-3.0, -3.0, "north-west")];
        for (dx, dy, says) in turns {
            assert_eq!(bearing(dx, dy), says, "{dx} {dy}");
        }
        let def = meld_dungeon_content::by_name("underfold").unwrap();
        let first = (0..def.grids.len()).find(|&f| def.last_level(f) != f && !def.grids[f].continues).expect("a floor of several levels");
        let (mut d, last) = (DungeonInstance::new(1, def, 0, 0).roll(3, 12.5).with_elites(20), def.last_level(first));
        d.enter("p");
        let at = d.elites_up(last).next().expect("an elite").0;
        let away = def.floor_span(first).find(|&l| d.elites_up(last).all(|(on, _)| on != l));
        d.set_pos("p", at, Position::new(0.0, 0.0));
        assert!(!d.way_to_elite("p", last).unwrap().contains("level"));
        if let Some(away) = away {
            d.set_pos("p", away, Position::new(0.0, 0.0));
            assert!(d.way_to_elite("p", last).unwrap().starts_with("level "));
        }
    }

    #[test]
    fn the_shared_clock_spares_whoever_reached_the_way_on() {
        let def = goal_floor("time_limit = 2");
        let mut d = DungeonInstance::new(1, &def, 0, 0);
        d.enter("quick");
        d.enter("slow");
        assert!(d.tick_floor_clocks(10, 100).is_empty(), "the clock starts on the first tick");
        assert_eq!(d.clock_left(0, 15, 100), Some(15));
        walk_east(&mut d, "quick");
        assert!(d.beat_the_clock("quick", 0));
        assert!(d.tick_floor_clocks(29, 100).is_empty(), "one tick of the two seconds is left");
        assert_eq!(d.tick_floor_clocks(30, 100), vec!["slow".to_string()], "only the party still on the floor");
    }

    /// A floor of two levels (DG-35) with `goals` on its last, then the floor after it.
    fn two_level_floor(goals: &str) -> DungeonDef {
        let src = format!(
            r#"
name = "twolevels"
biome = "forest"
delve = true
[legend]
g = "spawn W1"
s = "stair S1 down"
u = "stair S1 up"
t = "stair S2 down"
v = "stair S2 up"
[spawn.W1]
count = 2
[[floor]]
levels = [1, 10]
grid = """
##########
#>......s#
##########
"""
[[floor]]
continues = true
levels = [1, 10]
{goals}
grid = """
##########
#u..g...t#
##########
"""
[[floor]]
levels = [11, 20]
grid = """
##########
#v......<#
##########
"""
"#
        );
        meld_dungeon_content::parse_and_validate(&src).expect("valid")
    }

    /// CANON D27 (DG-35): an escape clock holds every level of its floor, and only the
    /// last level's way on beats it.
    #[test]
    fn an_escape_clock_runs_across_every_level_of_its_floor() {
        let def = two_level_floor("time_limit = 2");
        let mut d = DungeonInstance::new(1, &def, 0, 0);
        d.enter("quick");
        d.enter("slow");
        assert!(d.tick_floor_clocks(10, 100).is_empty(), "it starts on the first level");
        assert_eq!(d.clock_left(0, 15, 100), Some(15), "the first level reads the floor's clock");
        walk_east(&mut d, "quick");
        assert_eq!(d.occupant("quick").unwrap().floor, 1, "a level above the last has no goal to shut it");
        assert_eq!(d.clock_left(1, 15, 100), Some(15), "the same clock, not a fresh one");
        assert!(!d.beat_the_clock("quick", 1), "reaching the next level is not the way on");
        walk_east(&mut d, "quick");
        assert_eq!(d.occupant("quick").unwrap().floor, 2);
        assert!(d.beat_the_clock("quick", 1));
        assert_eq!(d.tick_floor_clocks(30, 100), vec!["slow".to_string()], "still on the first level");
    }

    #[test]
    fn a_hold_starts_on_the_last_level_where_its_waves_are() {
        let def = two_level_floor("survive = 60");
        let mut d = DungeonInstance::new(1, &def, 0, 0);
        d.enter("p1");
        assert!(d.tick_floor_clocks(10, 100).is_empty());
        assert_eq!(d.clock_left(0, 10, 100), None, "no hold on the level above");
        walk_east(&mut d, "p1");
        assert_eq!(d.occupant("p1").unwrap().floor, 1);
        let _ = d.tick_floor_clocks(20, 100);
        assert_eq!(d.clock_left(1, 20, 100), Some(600), "it starts as they reach it");
    }

    /// A winding hall: a pack at either far end has no line to the party at the entrance.
    fn survive_floor() -> DungeonDef {
        meld_dungeon_content::parse_and_validate(
            r#"
name = "holdroom"
biome = "forest"
delve = true
[legend]
g = "spawn W1"
h = "spawn W2"
s = "stair S1 down"
u = "stair S1 up"
[spawn.W1]
count = 1
[spawn.W2]
count = 1
[[floor]]
levels = [1, 10]
survive = 120
grid = """
############
#>........s#
##########.#
#h.........#
#.##########
#.........g#
############
"""
[[floor]]
levels = [11, 20]
grid = """
####
#u<#
####
"""
"#,
        )
        .expect("valid")
    }

    const WAVES: Waves = Waves { every_secs: 60, packs: 1, clear_of: 3.0 };

    fn hold(d: &mut DungeonInstance, now: u64) -> usize {
        let _ = d.tick_floor_clocks(now, 100);
        d.send_waves(now, 100, &WAVES)
    }

    #[test]
    fn a_hold_cannot_be_waited_out_from_another_floor() {
        let def = survive_floor();
        let mut d = DungeonInstance::new(1, &def, 0, 0);
        d.enter("p1");
        assert_eq!(hold(&mut d, 10), 1);
        d.set_pos("p1", 1, cell_center(2, 1));
        assert_eq!(hold(&mut d, 5_000), 0);
        assert!(!d.floor_held(0), "held with nobody on it");
        d.set_pos("p1", 0, cell_center(1, 2));
        assert_eq!(hold(&mut d, 5_001), 1, "it starts again from its first wave");
        assert_eq!(d.clock_left(0, 5_001, 100), Some(1_200));
    }

    #[test]
    fn a_survive_floor_sends_its_waves_on_the_clock_and_opens_when_held() {
        let def = survive_floor();
        let mut d = DungeonInstance::new(1, &def, 0, 0);
        d.enter("p1");
        assert!(!d.way_on_open("p1", 0), "shut until the floor is held");
        assert_eq!(hold(&mut d, 10), 1, "the first wave comes as the clock starts");
        assert_eq!(hold(&mut d, 11), 0);
        assert_eq!(hold(&mut d, 609), 0, "a tick short of a minute");
        assert_eq!(hold(&mut d, 610), 1, "the second wave a minute in");
        assert_eq!(packs(&d).iter().filter(|(_, b)| b.summoned).count(), 2);
        assert_eq!(d.clock_left(0, 1_000, 100), Some(210));
        assert_eq!(hold(&mut d, 1_210), 0, "the floor is held, so no third wave");
        assert!(d.floor_held(0) && d.way_on_open("p1", 0));
        assert!(packs(&d).iter().all(|(_, b)| !b.summoned), "the waves go home");
        walk_east_to_stair(&mut d);
    }

    fn walk_east_to_stair(d: &mut DungeonInstance) {
        walk_east(d, "p1");
        assert_eq!(d.occupant("p1").unwrap().floor, 1, "the way on is open");
    }

    #[test]
    fn a_wave_walks_the_maze_to_the_party() {
        let def = survive_floor();
        let mut d = DungeonInstance::new(1, &def, 0, 0);
        let me = d.enter("p1");
        let quarry = [Quarry { floor: 0, pos: me, sight_mult: 1.0, slow: 1.0, fighting: false }];
        for now in 0..400u64 {
            let _ = hold(&mut d, now);
            d.step_packs(now, 0.1, &walk(), &quarry, &HashSet::new());
            if d.pack_touching(0, me, 1.5, |_, _| true).is_some() {
                return;
            }
        }
        panic!("no wave reached the party: {:?}", packs(&d));
    }

    /// DG-165: the Iron Hull's Wake.
    #[test]
    fn a_pack_slows_as_it_nears_a_party_with_a_wake() {
        let def = survive_floor();
        let step = |slow: f64, slow_within: f64| {
            let mut d = DungeonInstance::new(1, &def, 0, 0);
            let me = d.enter("p1");
            assert_eq!(hold(&mut d, 10), 1);
            let (id, was) = packs(&d).into_iter().find(|(_, b)| b.summoned).unwrap();
            let quarry = [Quarry { floor: 0, pos: me, sight_mult: 1.0, slow, fighting: false }];
            d.step_packs(11, 0.1, &PackStep { slow_within, ..walk() }, &quarry, &HashSet::new());
            d.packs[&id].pos.distance_to(&was.pos)
        };
        assert!((step(0.5, 100.0) - step(1.0, 100.0) * 0.5).abs() < 1e-6);
        assert_eq!(step(0.5, 0.5), step(1.0, 0.5), "it has not come close yet");
    }

    /// DG-163: on a floor being held a pack runs faster and sees further, wave or not, and one
    /// sent in a wave comes on at a party already fighting. Once it is held, none of that.
    #[test]
    fn packs_come_harder_at_a_party_that_is_holding_out() {
        let def = survive_floor();
        let went = |fighting: bool, held: bool| {
            let mut d = DungeonInstance::new(1, &def, 0, 0);
            let me = d.enter("p1");
            assert_eq!(hold(&mut d, 10), 1);
            if held {
                d.held.insert(0);
            }
            let (id, was) = packs(&d).into_iter().find(|(_, b)| b.summoned).unwrap();
            let quarry = [Quarry { floor: 0, pos: me, sight_mult: 1.0, slow: 1.0, fighting }];
            d.step_packs(11, 0.1, &PackStep { waves_pile_in: true, ..walk() }, &quarry, &HashSet::new());
            d.packs[&id].pos.distance_to(&was.pos)
        };
        let (coming, joining) = (went(false, false), went(true, false));
        assert!((coming - walk().hold.speed * 0.1).abs() < 1e-6, "{coming}");
        assert_eq!(coming, joining, "a fight does not stop it");
        assert!((went(false, true) - walk().chase_speed * 0.1).abs() < 1e-6);
        assert_eq!(went(true, true), 0.0);
    }

    #[test]
    fn a_beaten_pack_gets_back_up_for_a_wave() {
        let def = survive_floor();
        let mut d = DungeonInstance::new(1, &def, 0, 0);
        d.enter("p1");
        for id in ["W1", "W2"] {
            d.activate(id);
            d.fell(id, 0);
        }
        assert_eq!(hold(&mut d, 10), 1);
        let up: Vec<_> = packs(&d).into_iter().filter(|(_, b)| b.summoned).collect();
        assert_eq!(up.len(), 1);
        assert!(!d.is_active(&up[0].0), "it stood up");
        assert_eq!(up[0].1.pos, up[0].1.home, "where it was placed");
        assert_eq!(up[0].0, "W1", "W2 is nearer by walk, but its spawn is beside the party");
        for _ in 0..30 {
            d.try_move("p1", 1.0, 0.0, 0.25);
        }
        assert_eq!(hold(&mut d, 610), 1);
        assert!(packs(&d).iter().all(|(_, b)| b.summoned), "with the party gone from beside it, W2 comes next");
    }

    #[test]
    fn a_floor_with_no_goals_is_open_and_untimed() {
        let def = goal_floor("");
        let mut d = DungeonInstance::new(1, &def, 0, 0);
        d.enter("p1");
        assert!(d.tick_floor_clocks(1_000, 100).is_empty());
        walk_east(&mut d, "p1");
        assert_eq!(d.occupant("p1").unwrap().floor, 1);
    }
}

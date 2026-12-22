//! The authoritative game loop — the Rust descendant of the Go `GameHub`.
//!
//! One task owns all ephemeral state (sessions + the single MazeInstance of the
//! slice) and is fed [`ServerEvent`]s over an mpsc channel; it advances the ATB
//! battle on the 100 ms tick and fans authoritative `*.*` messages back to each
//! session's outbound channel. Because exactly one task touches the state, there
//! are no locks (CANON.md §S: server-authoritative throughout).
//!
//! Slice simplifications (documented, promoted in later slices): a single shared
//! MazeInstance; the party is formed from the connected players at the first
//! `run.enter_maze`; chunk streaming and Gatekeepers are deferred.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use meld_balance::Balance;
use meld_battle::{Battle, Event as BattleEvent, Reject};
use meld_db::Db;
use meld_proto::equipment::GearBonus;
use meld_proto::common::{Combatant, ItemStack, LootGear, Position};
use meld_proto::enums::*;
use meld_proto::realtime::{
    battle as wb, chat as wc, lobby as wl, movement as wm, onboarding as wo, run as wr,
    session as ws, world as ww, Message,
};
use meld_proto::RawEnvelope;
use meld_dungeon_content::{ObjectKind, StairDir, Tile};
use meld_dungeon_run::{DungeonInstance, Location, TrapHit};
use meld_run::{build_battle, InstanceRun};
use meld_world::{Arena, Area};
use tokio::sync::mpsc;
use uuid::Uuid;

/// What one player forfeits when the party flees a fight: rolled per stack, so the
/// mutable borrow of the runs ends before the messages go out.
struct FleeLoss {
    pid: String,
    /// Everything spilled, both containers — the tally the `battle.ended` line shows.
    dropped: Vec<ItemStack>,
    /// Just the Party-Inventory half. The `run.backpack_update` removals must carry ONLY
    /// these: a pouch stack reported against the shared inventory would decrement a bag
    /// stack the client's mirror does hold, silently under-counting it.
    dropped_bag: Vec<ItemStack>,
    /// Whether any pouch spilled, so the pouches are re-sent only when they changed.
    pouches_changed: bool,
    lost_chits: i64,
    /// The gear still in the pack AFTER the drop roll (what the client should show).
    gear: Vec<LootGear>,
    /// Whether the roll actually took a piece, so we only persist when it did.
    gear_changed: bool,
}


/// Events fed into the game loop from connection tasks.
pub enum ServerEvent {
    /// A socket completed the `session.authenticate` handshake.
    Connected {
        player_id: String,
        username: String,
        session_id: String,
        out: mpsc::Sender<String>,
    },
    /// A socket closed.
    Disconnected { player_id: String },
    /// A parsed C2S envelope arrived.
    Client { player_id: String, raw: RawEnvelope },
}

/// A world-scoped tick/handler can't touch Router-owned state (sessions, world
/// teardown) directly — it emits these effects, which `GameState` applies. This is
/// what lets a world's logic move off `GameState` now and onto its own task later.
enum WorldEffect {
    /// A player left their run (death/extraction) — the Router clears the session's
    /// routing entry (`Session::world`) and its own roster, and drops the world only if
    /// it is one of the two that are not places (a tutorial corridor, or any world at all
    /// when persistence is off). A persistent world OUTLIVES its divers (CANON §W1).
    ReleaseFromRun(String),
    /// A hero rename must also update the caller's session cache (used to form the
    /// NEXT dive) — Router-owned, so the world emits it.
    SetSessionHeroName {
        player_id: String,
        slot: usize,
        name: String,
    },
    /// CL-1: something happened that an unlock might be waiting on. The world
    /// reports the fact; the Router owns the session + DB and decides what it
    /// grants (the world has no business knowing what an account owns).
    Milestone {
        player_id: String,
        milestone: meld_proto::unlocks::Milestone,
    },
    /// MS-1: a smith job the world has accepted (who asked, where they stood, whose
    /// skill). The Router owns the heat and the Vault, so it takes it from here.
    SmithJob(Box<SmithJob>),
    /// AD-4: something happened that a posted hunt might be counting. Same split as
    /// `Milestone` — the world reports the fact, the Router owns the board.
    Hunt {
        player_id: String,
        fact: HuntFact,
    },
    /// AD-6: a delve floor was finished, for the delve boards.
    DelveFloor {
        player_id: String,
        delve: String,
        posting: meld_db::DelvePosting,
        /// The delve's bottom floor, so the whole of it is finished.
        last_floor: bool,
    },
    /// AD-4: a bounty's mark is down. The world knows which creature it was; the Router
    /// owns the contract and the telling.
    BountyFelled {
        player_id: String,
        bounty_id: String,
        mark: String,
    },
    /// Same, for the front/back-row formation flag.
    SetSessionHeroRow {
        player_id: String,
        slot: usize,
        back: bool,
    },
}

/// What one unfinished hunt is looking for, as the snapshot asks it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum QuarryTarget {
    Kind(String),
    Class(String),
}

impl QuarryTarget {
    fn matches(&self, kind: &str, class: &str) -> bool {
        match self {
            QuarryTarget::Kind(k) => k == kind,
            QuarryTarget::Class(c) => c == class,
        }
    }
}

/// Every quarry a player is still working, from the hunts their session holds.
///
/// The board lives on the Router and the snapshot is built by the world, so this is
/// pushed across the same way `skill_levels` is — the world never reads a session.
fn quarry_targets(board: &HashMap<String, (i32, bool)>) -> Vec<QuarryTarget> {
    let mut out = Vec::new();
    for def in meld_proto::hunts::HUNTS {
        let (progress, claimed) = board.get(def.key).copied().unwrap_or((0, false));
        // A finished hunt stops marking: you are done looking, and the thing left to do
        // is walk home and be paid.
        if claimed || progress >= def.goal.target() {
            continue;
        }
        match def.goal {
            meld_proto::hunts::HuntGoal::Fell { creature, .. } => {
                out.push(QuarryTarget::Kind(creature.to_string()))
            }
            meld_proto::hunts::HuntGoal::FellClass { class, .. } => {
                out.push(QuarryTarget::Class(class.to_string()))
            }
            _ => {}
        }
    }
    out
}

/// An owned [`meld_proto::hunts::HuntEvent`], for the trip from the world to the
/// Router.
#[derive(Debug, Clone, PartialEq)]
enum HuntFact {
    Felled { creature: String, class: String },
    Depth(i32),
    Extracted(i32),
    DungeonCleared,
    /// A delve floor finished; `escape` is one that ran a clock.
    FloorCleared { mark: DelveMark, escape: bool },
    /// Home from a delve, `mark.depth` the deepest floor finished.
    DelveExtracted(DelveMark),
}

/// How far down which delve, and how long into the run, in world ticks.
#[derive(Debug, Clone, PartialEq, Eq)]
struct DelveMark {
    delve: String,
    depth: u32,
    ticks: u64,
}

impl DelveMark {
    fn of(d: &DungeonInstance, depth: usize, now: u64) -> Self {
        DelveMark { delve: d.name().to_string(), depth: depth as u32, ticks: now.saturating_sub(d.opened_at) }
    }
}

impl HuntFact {
    fn as_event(&self) -> meld_proto::hunts::HuntEvent<'_> {
        use meld_proto::hunts::HuntEvent;
        match self {
            HuntFact::Felled { creature, class } => HuntEvent::Felled { creature, class },
            HuntFact::Depth(d) => HuntEvent::Depth { distance: *d },
            HuntFact::Extracted(d) => HuntEvent::Extracted { deepest: *d },
            HuntFact::DungeonCleared => HuntEvent::DungeonCleared,
            HuntFact::FloorCleared { mark, escape } => {
                HuntEvent::FloorCleared { delve: &mark.delve, depth: mark.depth as i32, escape: *escape }
            }
            HuntFact::DelveExtracted(mark) => {
                HuntEvent::DelveExtracted { delve: &mark.delve, depth: mark.depth as i32 }
            }
        }
    }
}

/// Handle used by the gateway to feed the loop.
#[derive(Clone)]
pub struct GameHandle {
    tx: mpsc::Sender<ServerEvent>,
}

impl GameHandle {
    pub async fn send(&self, ev: ServerEvent) {
        let _ = self.tx.send(ev).await;
    }
}

/// A fire-and-forget persistence job. These writes never feed back into the game
/// state, so they run on a dedicated DB task and NEVER block the single
/// state-owning game loop on a Postgres round-trip — that inline blocking was the
/// main source of tick stalls / jitter under load (harvest XP fired on every
/// harvest, deaths, renames). Loads that *do* feed state back stay on the loop.
enum DbWrite {
    /// A delve floor finished: (player, delve, posting, whether it was the bottom one).
    DelveFloor(String, String, meld_db::DelvePosting, bool),
    /// A player's run ended in a wipe: destroy the STANDARD gear they had equipped and
    /// burn their ephemeral. Deliberately NOT the durability sink any more — that is
    /// charged per hero death (`HeroFalls`, GR-2), and a wipe is already every hero
    /// falling. Doing both would bill the same deaths twice.
    Death(String),
    /// Charge the durability tax on one hero's own equipped insured gear:
    /// (player, hero slot, how many times that hero FELL). GR-2 / CANON D6.
    ///
    /// It rides per (hero, count) rather than as a whole-party vector because the two
    /// non-battle death sources — a dungeon trap and a Shift's Force blast — put
    /// individual heroes down without a battle to end.
    HeroFalls(String, i32, u32),
    /// Permanently delete a player's EQUIPPED red-insurance gear — the spec §5
    /// canon-gap resolution: Vault-owned red gear brought back into a run is
    /// at absolute risk, burned when the run ends `died` OR `abandoned`.
    /// The run ended and this player is back in the city — burn their ephemeral gear.
    /// Sent on EVERY way home, extraction included.
    BurnEphemeral(String),
    /// Credit harvested Meld-skill XP: (player, skill, xp).
    SkillXp(String, String, i64),
    /// Persist a hero rename: (player, slot, name).
    HeroRename(String, i16, String),
    /// Persist a hero's formation rank: (player, slot, back_row).
    HeroFormation(String, i16, bool),
    /// Record a class's best level ever reached: (player, class_key, level). XP is
    /// dive-scoped; this is the achievement that survives it.
    ClassBest(String, String, i32),
    /// Persist a hero slot's class (GR-7): (player, slot, class_key). Written when
    /// a party dives, so the roster a player takes down becomes their roster in
    /// town — which is what equip-time legality checks against.
    HeroClass(String, i16, String),
    /// Mark that a player has begun their first dive (ends the tutorial world).
    Dived(String),
    /// Mark that a player has dismissed the town welcome tour (finished or skipped).
    TutorialTownSeen(String),
    /// Mark that a player has dismissed the first-dive briefing.
    TutorialRunSeen(String),
    /// Credit progress toward one posted hunt: (player, hunt key, delta, target).
    /// The session already decided this is worth writing, so the DB call is a store
    /// rather than a second ruling.
    HuntProgress(String, String, i32, i32),
    /// A bounty's mark was felled: (player, bounty id). The reward is still taken at the
    /// board — this only records that the contract is finished.
    BountyFelled(String, String),
    /// Post a new deepest distance to the Vanguard Board: (player, stamp, world key).
    ///
    /// ⚠️ **One event, BOTH boards** (`SC-9`). The seasonal Wall and the per-world board
    /// are different queries over the same fact, so they are posted from the same write
    /// rather than from two call sites that could drift about which run it was.
    /// Sent only when the run's record actually grows, so the board write rate is
    /// bounded by *progress*, not by movement (P1-1).
    Vanguard(String, wr::VanguardStamp, String),
    /// THE END FIGHT is down: the same posting, plus the wood star and the clear time.
    WorldEnd(String, wr::VanguardStamp, i64),
    /// Clear a player's pending-backpack queue: its contents were just drained
    /// into a freshly-formed run's live Backpack.
    ClearPendingBackpack(String),
    /// Persist earned unlocks: (player, keys). Fire-and-forget — the session's
    /// in-memory set is what gates THIS dive, so a slow write costs nothing.
    Unlocks(String, Vec<String>),
    /// Hibernate a world's delta (CANON §W5). Goes down this channel like everything
    /// else: the 100 ms tick must never wait on Postgres, and a save that lands a second
    /// late costs at most a second of a world nobody is standing in.
    SaveWorld(Box<meld_db::WorldSave>),
}

/// Drain the DB-write queue on its own task, serializing writes off the hot path.
async fn run_db_writer(db: Db, balance: Arc<Balance>, mut rx: mpsc::UnboundedReceiver<DbWrite>) {
    let per_fall = balance.loot.durability_loss_per_fall;
    while let Some(job) = rx.recv().await {
        match job {
            DbWrite::HeroFalls(pid, slot, falls) => {
                if let Ok(uid) = Uuid::parse_str(&pid) {
                    if let Err(e) = db.apply_hero_fall_durability(uid, slot, falls, per_fall).await {
                        tracing::error!("fall durability failed for {pid} hero {slot}: {e}");
                    }
                    // A FALL BURNS THAT HERO'S EPHEMERAL KIT. The two tiers pay for a death
                    // in the two ways they can: insured gear pays durability and can be
                    // repaired, ephemeral gear is simply gone. It is what prices the extra
                    // affixes an ephemeral piece rolls — the strongest build in the game is
                    // also the one a single bad turn can take off you, rather than something
                    // you merely have to walk home carefully.
                    match db.burn_hero_ephemeral_gear(uid, slot).await {
                        Ok(n) if n > 0 => {
                            tracing::info!("hero {slot} fell: {n} ephemeral piece(s) burned")
                        }
                        Ok(_) => {}
                        Err(e) => tracing::error!("ephemeral burn failed for {pid} hero {slot}: {e}"),
                    }
                }
            }
            DbWrite::Death(pid) => {
                if let Ok(uid) = Uuid::parse_str(&pid) {
                    // A wipe takes the two tiers a death can TAKE: standard outright,
                    // ephemeral like it would have burned on any other way home. What
                    // insured gear pays is durability, and it has already been charged
                    // per hero fall (`HeroFalls`) — including the falls that made this
                    // wipe a wipe.
                    if let Err(e) = db.destroy_equipped_standard_gear(uid).await {
                        tracing::error!("standard-gear loss failed for {pid}: {e}");
                    }
                    if let Err(e) = db.burn_ephemeral_gear(uid).await {
                        tracing::error!("ephemeral burn failed for {pid}: {e}");
                    }
                }
            }
            DbWrite::BurnEphemeral(pid) => {
                if let Ok(uid) = Uuid::parse_str(&pid) {
                    if let Err(e) = db.burn_ephemeral_gear(uid).await {
                        tracing::error!("ephemeral burn failed for {pid}: {e}");
                    }
                }
            }
            DbWrite::SkillXp(pid, skill, xp) => {
                if xp > 0 {
                    if let Ok(uid) = Uuid::parse_str(&pid) {
                        if let Err(e) = db.add_skill_xp(uid, &skill, xp).await {
                            tracing::error!("harvest skill xp failed for {pid}: {e}");
                        }
                    }
                }
            }
            DbWrite::HeroRename(pid, slot, name) => {
                if let Ok(uid) = Uuid::parse_str(&pid) {
                    if let Err(e) = db.set_hero_name(uid, slot, &name).await {
                        tracing::error!("hero rename persist failed for {pid}: {e}");
                    }
                }
            }
            DbWrite::HeroFormation(pid, slot, back_row) => {
                if let Ok(uid) = Uuid::parse_str(&pid) {
                    if let Err(e) = db.set_hero_row(uid, slot, back_row).await {
                        tracing::error!("hero formation persist failed for {pid}: {e}");
                    }
                }
            }
            DbWrite::ClassBest(pid, class_key, level) => {
                if let Ok(uid) = Uuid::parse_str(&pid) {
                    if let Err(e) = db.record_class_best(uid, &class_key, level).await {
                        tracing::error!("class best persist failed for {pid}: {e}");
                    }
                }
            }
            DbWrite::HeroClass(pid, slot, class_key) => {
                if let Ok(uid) = Uuid::parse_str(&pid) {
                    if let Err(e) = db.set_hero_class(uid, slot, &class_key).await {
                        tracing::error!("hero class persist failed for {pid}: {e}");
                    }
                }
            }
            DbWrite::Dived(pid) => {
                if let Ok(uid) = Uuid::parse_str(&pid) {
                    if let Err(e) = db.set_has_dived(uid).await {
                        tracing::error!("mark-dived persist failed for {pid}: {e}");
                    }
                }
            }
            DbWrite::TutorialTownSeen(pid) => {
                if let Ok(uid) = Uuid::parse_str(&pid) {
                    if let Err(e) = db.set_tutorial_town_seen(uid).await {
                        tracing::error!("tutorial-town-seen persist failed for {pid}: {e}");
                    }
                }
            }
            DbWrite::TutorialRunSeen(pid) => {
                if let Ok(uid) = Uuid::parse_str(&pid) {
                    if let Err(e) = db.set_tutorial_run_seen(uid).await {
                        tracing::error!("tutorial-run-seen persist failed for {pid}: {e}");
                    }
                }
            }
            DbWrite::DelveFloor(pid, delve, posting, last_floor) => {
                if let Ok(uid) = Uuid::parse_str(&pid) {
                    let season = meld_db::current_season();
                    if let Err(e) = db.record_delve_floor(uid, season, &delve, &posting, last_floor).await {
                        tracing::error!("delve-board post failed for {pid} in {delve}: {e}");
                    }
                }
            }
            DbWrite::Vanguard(pid, stamp, world_key) => {
                if let Ok(uid) = Uuid::parse_str(&pid) {
                    let season = meld_db::current_season();
                    if let Err(e) = db
                        .record_vanguard_distance(
                            uid,
                            season,
                            stamp.distance,
                            stamp.level,
                            stamp.fights,
                            stamp.flees,
                        )
                        .await
                    {
                        tracing::error!("vanguard post failed for {pid}: {e}");
                    }
                    // …and the board for the world it happened in (SC-9). A separate
                    // failure: a world board that cannot be written is not a reason to
                    // lose the seasonal posting, which is the one with a season riding
                    // on it.
                    if let Err(e) = db
                        .record_world_vanguard(
                            uid,
                            season,
                            &world_key,
                            meld_db::Posting {
                                distance: stamp.distance,
                                at_level: stamp.level,
                                fights: stamp.fights,
                                flees: stamp.flees,
                            },
                        )
                        .await
                    {
                        tracing::error!("world-board post failed for {pid} in {world_key}: {e}");
                    }
                }
            }
            DbWrite::WorldEnd(pid, stamp, clear_ms) => {
                if let Ok(uid) = Uuid::parse_str(&pid) {
                    let season = meld_db::current_season();
                    if let Err(e) = db.record_world_end(uid, season, &stamp, clear_ms).await {
                        tracing::error!("world-end post failed for {pid}: {e}");
                    }
                }
            }
            DbWrite::HuntProgress(pid, key, delta, target) => {
                if let Ok(uid) = Uuid::parse_str(&pid) {
                    if let Err(e) = db.credit_hunt(uid, &key, delta, target).await {
                        tracing::error!("hunt credit failed for {pid}: {e}");
                    }
                }
            }
            DbWrite::BountyFelled(pid, bounty_id) => {
                if let (Ok(uid), Ok(bid)) = (Uuid::parse_str(&pid), Uuid::parse_str(&bounty_id)) {
                    if let Err(e) = db.complete_bounty(uid, bid).await {
                        tracing::error!("bounty completion failed for {pid}: {e}");
                    }
                }
            }
            DbWrite::SaveWorld(w) => {
                if let Err(e) = db.save_world(&w).await {
                    tracing::error!("world save failed: {e}");
                }
            }
            DbWrite::Unlocks(pid, keys) => {
                if let Ok(uid) = Uuid::parse_str(&pid) {
                    if let Err(e) = db.grant_unlocks(uid, &keys).await {
                        tracing::error!("unlock grant failed for {pid}: {e}");
                    }
                }
            }
            DbWrite::ClearPendingBackpack(pid) => {
                if let Ok(uid) = Uuid::parse_str(&pid) {
                    if let Err(e) = db.clear_pending_backpack(uid).await {
                        tracing::error!("clear pending backpack failed for {pid}: {e}");
                    }
                }
            }
        }
    }
}

/// Spawn the game loop; returns a handle for the gateway.
pub fn spawn(
    balance: Arc<Balance>,
    db: Db,
    worlds: meld_api::WorldBoard,
    gear_dirty: meld_api::GearDirty,
) -> GameHandle {
    let (tx, rx) = mpsc::channel(1024);
    let (db_tx, db_rx) = mpsc::unbounded_channel::<DbWrite>();
    tokio::spawn(run_db_writer(db.clone(), balance.clone(), db_rx));
    tokio::spawn(async move {
        GameState::new(balance, db, db_tx, worlds, gear_dirty).run(rx).await;
    });
    GameHandle { tx }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn env_seed(name: &str) -> Option<u64> {
    std::env::var(name).ok().and_then(|v| v.trim().parse().ok())
}

/// The clock goes into an unpinned seed because a restarted server or a woken world hands
/// out the same world seed and key again (CANON D27).
fn descent_seed(replay: Option<u64>, pinned: bool, world_seed: u64, key: u64, clock: u64) -> u64 {
    if let Some(seed) = replay {
        return seed;
    }
    let seed = world_seed ^ hash_str(&format!("delve-{key}"));
    if pinned {
        seed
    } else {
        seed ^ clock
    }
}

/// The copy of `def` that `seed` makes: its floors drawn, its run rolled and its chests
/// seeded.
fn instantiate_dungeon(
    balance: &Balance,
    def: &'static meld_dungeon_content::DungeonDef,
    key: u64,
    seed: u64,
    level: i64,
) -> DungeonInstance {
    let w = &balance.worldgen;
    let depth_step = w.dungeon_depth_level_step;
    let mut dungeon = if def.drawn {
        let rules = meld_dungeon_content::DrawRules {
            tiles_per_sec: balance.world.avatar_speed_tiles_per_sec,
            escape_walk_mult: w.delve_escape_walk_mult,
            escape_secs_per_pack: w.delve_escape_secs_per_pack,
            reach_level_share: w.delve_reach_level_share,
            survive_wave_secs: w.delve_survive_wave_secs,
            survive_wave_packs: w.delve_survive_wave_packs,
            survive_pack_share: w.delve_survive_pack_share,
            shop_floors: w.delve_shop_floors,
        };
        DungeonInstance::from_owned(key, meld_dungeon_content::draw(def, seed, &rules), level, depth_step)
    } else {
        DungeonInstance::new(key, def, level, depth_step)
    };
    if def.delve {
        dungeon = dungeon.roll(seed, balance.world_scaling.mlevel_divisor);
    }
    dungeon.descent_seed = seed;
    dungeon
}

/// Item kind of the Town Portal consumable — the primary extraction method.
const TOWN_PORTAL: &str = "town_portal";

/// Per-session outbound buffer. Bounded so a slow/stuck client can't make the
/// queue (and server memory) grow without limit while its snapshots pile up. At
/// the 10 Hz tick this is ~100 s of frames; a client that falls this far behind
/// is treated as dead and dropped (see [`GameState::dispatch`]) rather than
/// stalling the loop or leaking memory. The game loop only ever `try_send`s, so
/// a slow client never back-pressures the single state-owning task.
pub(crate) const OUT_CHANNEL_CAP: usize = 1024;

/// A cheap uniform `[0,1)` roll from arbitrary material (splitmix64). Used for
/// non-authoritative rolls like loot drops (game-loop side may use wall-clock;
/// only meld-battle/meld-world must stay pure).
fn roll_unit(material: u64) -> f64 {
    let mut z = material.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

/// FNV-1a hash of a string (folds an id into the roll material).
fn hash_str(s: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// A smith's temporary EDGE on a hero's kit (MS-1 `enhance`). Run-scoped: it lives in
/// the world and dies with the dive, which is what keeps a temporary buff from becoming
/// a way to launder power home.
#[derive(Debug, Clone, Copy, Default)]
struct Edge {
    atk: i32,
    def: i32,
    spd: i32,
    /// HP restored at the start of the holder's turn — the still's line, since a tonic
    /// is not an edge on a blade.
    regen: i32,
}

/// The Vault bonus without the pieces this run's loot has taken the place of. A category
/// holds one piece (two accessories); loot fills it first and the best Vault pieces keep
/// whatever room is left.
fn without_displaced(vault: GearBonus, worn: &[&LootGear]) -> GearBonus {
    use meld_proto::equipment as eq;
    let two_hander = worn.iter().any(|g| {
        g.slot == "main_hand"
            && eq::ItemFamily::from_wire(&g.family).is_some_and(|f| f.reserves_off_hand())
    });
    let raw = |p: &eq::WornPiece| (p.atk + p.def + p.spd, p.tier);
    let mut kept: Vec<&eq::WornPiece> = Vec::new();
    for category in eq::SLOTS {
        if category == "off_hand" && two_hander {
            continue;
        }
        let taken = worn.iter().filter(|g| g.slot == category).count();
        let mut mine: Vec<&eq::WornPiece> =
            vault.pieces.iter().filter(|p| p.slot == category).collect();
        mine.sort_by_key(|p| std::cmp::Reverse(raw(p)));
        mine.truncate(eq::category_capacity(category).saturating_sub(taken));
        kept.extend(mine);
    }
    // Nothing set aside: keep the total as it came, which may hold more than its pieces
    // (the `MELD_GEAR_TIER` dressing).
    if kept.len() == vault.pieces.len() {
        return vault;
    }
    let mut bonus = GearBonus::default();
    for p in kept {
        bonus.absorb(&p.bonus);
        bonus.pieces.push(p.clone());
    }
    bonus
}

/// Combine a hero's Vault-equipped bonus (this run's baseline, loaded from the account's
/// persistent loadout at dive time) with the run loot they have equipped *this run*
/// (`run.equip_loot`). Loot takes the place of the Vault piece in its own category rather
/// than stacking on it; every other piece still counts. `hero_slot` is the party slot index
/// (0-based).
fn effective_gear_bonus(
    vault: GearBonus,
    looted: &[LootGear],
    hero_slot: i32,
    edge: Option<&Edge>,
    // The wearer's class, so a keyword affix on run loot is filtered exactly as the Vault
    // path filters one. Every caller fields a hero and therefore knows this.
    hero_class: meld_proto::enums::CharacterClass,
) -> GearBonus {
    // One type, so this is a move and not a field-by-field copy. It WAS a copy, across two
    // identical declarations, and a field added to one side compiled fine on the other while
    // the copy silently dropped it — gear that rolled in the Vault reaching nothing in the
    // fight. Anything that needs adding now has one place to be added.
    let worn: Vec<&LootGear> =
        looted.iter().filter(|g| g.equipped_hero_slot == Some(hero_slot)).collect();
    let mut bonus = without_displaced(vault, &worn);
    for g in worn {
        // Armour looted THIS run answers for damage types too — the piece is being worn,
        // so leaving its weight out would mean run-scoped plate protected nothing.
        if !g.armor_weight.is_empty() {
            bonus.armor_weights.push(g.armor_weight.clone());
        }
        bonus.atk += g.atk_bonus;
        bonus.def += g.def_bonus;
        bonus.spd += g.spd_bonus;
        // The piece it displaced took its ward, drawback and set with it, so this one has to
        // bring its own.
        bonus.modifiers.extend(g.damage_modifiers.iter().cloned());
        meld_proto::equipment::fold_chase_tiers(&mut bonus, &g.unique_key, &g.set_key);
        // AND ITS AFFIXES. This loop used to copy the three stat numbers and nothing else,
        // so every affix on a piece found THIS RUN was inert until it was banked — no
        // brand, no ward, no synergy, no keyword, for the whole dive you were carrying it.
        // Worst for the EPHEMERAL tier, which only ever exists inside a run and burns on the
        // way home: its entire affix payload, the widest in the game, could never once
        // apply. Same fold the Vault path uses, so the two cannot disagree.
        meld_proto::equipment::fold_affixes(&mut bonus, &g.affixes, Some(hero_class));
        // A weapon found this run is the hand the hero is actually fighting with, so its
        // FAMILY has to answer too — reach, damage type and sweep all come from it.
        if g.slot == "main_hand" && !g.family.is_empty() {
            bonus.main_hand = Some(g.family.clone());
        }
    }
    // The edge goes on LAST, so it sharpens whatever the hero actually ended up
    // wearing rather than being overwritten by a piece of run loot.
    if let Some(e) = edge {
        bonus.atk += e.atk;
        bonus.def += e.def;
        bonus.spd += e.spd;
        bonus.regen += e.regen;
    }
    bonus
}

/// Serialize a drop's elemental entries into the gear table's JSON column
/// format ({"FIRE":0.75}); empty entries become "{}".
fn modifiers_json(entries: &[(String, f64)]) -> String {
    if entries.is_empty() {
        return "{}".to_string();
    }
    let map: serde_json::Map<String, serde_json::Value> = entries
        .iter()
        .filter_map(|(k, v)| serde_json::Number::from_f64(*v).map(|n| (k.clone(), n.into())))
        .collect();
    serde_json::Value::Object(map).to_string()
}

/// The per-hero class composition of a player's party of `size`. The picked class
/// leads; the rest are a fixed spread so a single party mixes classes that play
/// very differently (Explorer bruiser + Psyker channeler + Resonant healer).
fn party_composition(chosen: CharacterClass, size: usize) -> Vec<CharacterClass> {
    let base = [
        chosen,
        CharacterClass::Psyker,
        CharacterClass::Resonant,
        CharacterClass::Explorer,
    ];
    (0..size.max(1)).map(|i| base[i % base.len()]).collect()
}


/// Lift one FAMILY of afflictions from a hero's carried set, returning what went.
///
/// A free function so the borrow is just the one map entry: `handle_use_item` is holding
/// several disjoint pieces of the world by the time it gets here.
fn cure_carried(
    carried: Option<&mut Vec<Vec<String>>>,
    slot: usize,
    family: meld_proto::statuses::Family,
) -> Vec<String> {
    let Some(all) = carried else {
        return Vec::new();
    };
    let Some(mine) = all.get_mut(slot) else {
        return Vec::new();
    };
    let lifted: Vec<String> = mine
        .iter()
        .filter(|n| meld_proto::statuses::cures(family, n))
        .cloned()
        .collect();
    mine.retain(|n| !meld_proto::statuses::cures(family, n));
    lifted
}

/// `MELD_POTIONS` — DEV/QA: how many of each starting potion a dive is dealt, so the apex
/// can be measured against a party that stocked up rather than an empty pouch.
fn dev_potions() -> Option<i32> {
    std::env::var("MELD_POTIONS").ok().and_then(|v| v.trim().parse::<i32>().ok()).filter(|n| *n > 0)
}

/// `MELD_TOWN_PORTALS` — DEV/QA, the same idea for the way home. Kit is BOUGHT now
/// (`[runs] starting_town_portals` is 0), so a harness that wants to exercise the portal
/// path has to be handed one rather than walking the shop first — the same reason
/// `MELD_POTIONS` exists.
fn dev_town_portals() -> Option<i32> {
    std::env::var("MELD_TOWN_PORTALS")
        .ok()
        .and_then(|v| v.trim().parse::<i32>().ok())
        .filter(|n| *n > 0)
}

/// `MELD_STOCK` — DEV/QA: start the dive carrying this many units of every STRUCTURAL
/// material (BD-1 wood and stone), so the build loop can be exercised without first walking
/// out to a deadfall and working a channel.
///
/// The same argument as `MELD_POTIONS` and `MELD_GEAR_TIER`: the thing worth measuring is
/// what happens once you HAVE the stock — whether the build menu names the right material,
/// whether the row lights up, whether the structure goes up where you are standing — and
/// gathering first is a ten-minute detour that measures the harvest channel instead. It is
/// also the only way to screenshot the build menu in a useful state.
fn dev_stock() -> Option<i32> {
    std::env::var("MELD_STOCK")
        .ok()
        .and_then(|v| v.trim().parse::<i32>().ok())
        .filter(|n| *n > 0)
        .or(if build_sandbox() { Some(SANDBOX_STOCK) } else { None })
}

/// `MELD_BUILD=1` — **the building sandbox.** One flag that makes the build loop
/// immediately playable: effectively unlimited structural stock, no wildlife, no tutorial,
/// and you START standing somewhere a structure may legally go.
///
/// Every part of that is answering something that made building unexaminable by hand:
///
/// * **Stock**, because gathering enough timber to try a palisade is a walk to a deadfall
///   and a channel per unit — that measures the harvest, not the build.
/// * **Off the trail**, and this is the one nobody would guess. A run starts you at the
///   ORIGIN, the origin is on the clear path, and `nothing_may_be_built_on_the_clear_path`
///   refuses every build there. So "I press build and nothing happens" is the expected
///   experience of a fresh dive, and it looks exactly like a broken button.
/// * **Barren**, because a creature wandering into you starts a fight and a fighter cannot
///   build.
/// * **No tutorial**, because the guided dive owns the first corridor.
///
/// The party is the existing `MELD_PARTY` — `MELD_BUILD=1 MELD_PARTY=smithwright,keeper,
/// explorer,resonant` is the whole crafting bench in one line.
fn build_sandbox() -> bool {
    static SANDBOX: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SANDBOX.get_or_init(|| std::env::var("MELD_BUILD").is_ok_and(|v| v.trim() != "0"))
}

/// How much structural stock the sandbox hands you. Not literally infinite — a number the
/// UI can still print, and a bag that says `999` reads as "as much as you like" without
/// needing a special case anywhere that counts.
const SANDBOX_STOCK: i32 = 999;

/// The guided [T]-dive's own, more patient turn timeout (vs. `balance.toml`'s
/// normal 15s auto-Defend) — see the comment at its one use site in `form_run`.
const TUTORIAL_TURN_TIMEOUT_MS: u64 = 60_000;
/// Dev-flag drops only.
const BESIDE_BOSS_GRACE_MS: u64 = 2_500;

/// A server-generated world seed. Folds a fresh v7 UUID's 16 bytes into a u64 so
/// each MazeInstance gets a distinct, unpredictable layout (CANON: seeds are
/// server-side; the client never supplies one).
/// A short, human-typeable lobby join code (server-side; not the pure engine).
fn new_lobby_code() -> String {
    Uuid::now_v7().simple().to_string()[..4].to_uppercase()
}

fn world_seed() -> u64 {
    let bytes = Uuid::now_v7().into_bytes();
    let mut seed = 0u64;
    for chunk in bytes.chunks(8) {
        let mut buf = [0u8; 8];
        buf[..chunk.len()].copy_from_slice(chunk);
        seed ^= u64::from_le_bytes(buf);
    }
    seed
}

/// One generation pass, in wire terms. The mapping lives on this side because the STAGE is
/// the world's fact and the message is the protocol's — `meld-world` names its own passes and
/// knows nothing about a socket.
fn generating_msg(stage: meld_world::GenStage) -> wr::Generating {
    use meld_world::GenStage as G;
    match stage {
        G::Maze { attempt } => gen_step("maze", 0, 0, attempt),
        G::Section { index, total, biome, attempt } => wr::Generating {
            biome: (!biome.is_empty()).then(|| biome.to_string()),
            ..gen_step("section", index as u32, total as u32, attempt)
        },
        G::Bend { attempt } => gen_step("bend", 0, 0, attempt),
        G::Route { attempt } => gen_step("route", 0, 0, attempt),
        G::Restart { attempt } => gen_step("restart", 0, 0, attempt),
    }
}

/// One narrated pass, checked against the list the client is held to covering.
///
/// The assert lives HERE rather than in `generating_msg` because `restore_world` reports two
/// passes of its own (`stream`, `shift`) that no `GenStage` produces — they are the server's
/// work, not the generator's — and a guard only one of the two producers passes through is a
/// guard the next producer is written around.
fn gen_step(step: &'static str, index: u32, total: u32, attempt: u32) -> wr::Generating {
    debug_assert!(
        wr::Generating::STEPS.contains(&step),
        "a pass the client has no words for: {step}"
    );
    wr::Generating { step: step.to_string(), index, total, biome: None, attempt }
}

/// **Put a message on the wire NOW, without going through the loop's own dispatch.**
///
/// The one thing this is for is narrating world generation (`run.generating`). Generation is
/// a single blocking call several seconds long inside the game loop, so anything returned as
/// `Outgoing` is dispatched only once the world is finished and arrives beside `run.started`,
/// saying nothing. The loop and each session's writer are **separate tasks** and the runtime
/// is multi-threaded, so a `try_send` here is picked up by the writer on another worker while
/// this thread is still generating — which is why the readout is live rather than a replay.
///
/// ⚠️ **It still takes `seq_out`**, because the wire contract is one monotonically-increasing
/// `seq` per session (CANON §I) and a message that skipped it would renumber everything after
/// it. Dropping a full buffer here is deliberately silent: a diver whose socket is already
/// backed up is dealt with by [`GameLoop::dispatch`] on the next real message, and losing a
/// progress line is not worth a disconnect.
fn emit_now(sessions: &mut HashMap<String, Session>, ids: &[String], msg_type: &str, payload: &str) {
    let ts = now_ms();
    for id in ids {
        if let Some(s) = sessions.get_mut(id) {
            let env = format!(
                "{{\"type\":\"{msg_type}\",\"seq\":{},\"ts\":{ts},\"payload\":{payload}}}",
                s.seq_out,
            );
            s.seq_out = s.seq_out.wrapping_add(1);
            let _ = s.out.try_send(env);
        }
    }
}

struct Session {
    username: String,
    out: mpsc::Sender<String>,
    /// Logical session id — surfaced in `resume` blocks (resume slice, deferred).
    #[allow(dead_code)]
    session_id: String,
    seq_out: u32,
    last_client_seq: u32,
    /// **THE ROUTING ENTRY** — which world this player is in ([`WorldActor::key`]), or
    /// `None` for town. This used to be a bare `in_instance: bool`, which was the honest
    /// shape while there was exactly one world and is a routing bug the moment there are
    /// two: every world-bound message would have to guess which world the caller meant.
    ///
    /// It is also what scopes the party channel. `chat.say`'s `Party` was
    /// `s.in_instance == mine` — "everyone who is in some run" — so with many worlds two
    /// parties in different seeds would have heard each other.
    world: Option<String>,
    /// Per-hero-slot combat bonuses from equipped gear, loaded from the DB
    /// after connect (each hero can wear different gear).
    gear_bonuses: Vec<GearBonus>,
    /// The caller's persistent Forging level, loaded with their gear. The city anvil's
    /// heat is laid out against it, so a master's bar in town is as wide as in the field.
    forging_level: Option<i32>,
    /// Class chosen at the player's most recent `run.enter_maze` (default Explorer).
    /// This is the party *lead* (slot 0).
    character_class: CharacterClass,
    /// Explicit per-hero party composition from the builder, if the client sent
    /// one; otherwise `None` and the server builds a default mixed party.
    party_comp: Option<Vec<CharacterClass>>,
    /// Per-slot persistent hero names from the builder (also stored via `/v1/heroes`).
    hero_names: Option<Vec<String>>,
    /// Per-slot persistent formation flags (`true` = back row), loaded from the DB.
    hero_rows: Option<Vec<bool>>,
    /// Has this account ever dived? Loaded from the DB on connect. The very first
    /// dive is the gentle Forest-first tutorial (fixed biome order + centred area 0;
    /// roadmap WG-2); every dive after gets a randomized biome order + start.
    /// Defaults `false` until loaded; the load lands before the first `enter_maze`.
    has_dived: bool,
    /// Whether this account has dismissed the town welcome tour (finished or
    /// skipped it) and the first-dive briefing. Loaded from the DB alongside
    /// `has_dived`; sent to the client as `onboarding.status` once loaded (never
    /// on the immediate `Connected` message — that fires before this load can
    /// possibly have landed).
    tutorial_town_seen: bool,
    tutorial_run_seen: bool,
    /// PG-2: the deepest distance this account has EVER reached, all-time. The bar every
    /// departure hub is gated on — loaded on connect from the `vanguard` record, which is
    /// written off validated movement and cannot be client-submitted.
    deepest_ever: i32,
    /// Account-permanent unlocks (roadmap CL-1) — which party slots and classes
    /// this account has earned. Loaded on connect; `None` until then, and a party
    /// built before the load lands is NOT gated (the load beats the first
    /// `enter_maze` in practice, and failing open beats locking a player out).
    unlocks: Option<Vec<String>>,
    /// Materials withdrawn from the Vault (storage chest), refreshed right
    /// before `run.enter_maze` is handled so `form_run` can drain them
    /// synchronously into the fresh run's Backpack (see `flush_pending_materials`).
    pending_materials: Vec<(String, i32)>,
    /// AD-4: progress and claimed-state per posted hunt, loaded on connect. `None`
    /// until it lands, and a hunt credited before then is simply not counted — the
    /// alternative is an in-memory zero racing the load and announcing "1/8" on a
    /// hunt the account had already finished.
    hunts: Option<HashMap<String, (i32, bool)>>,
    /// This session asked for delta snapshots (`movement.snapshot_mode`). Copied onto the
    /// world when the player enters one; the harnesses never ask and keep full snapshots.
    snap_delta: bool,
}

/// One outbound message queued for a player, before seq assignment.
///
/// `payload` is *pre-serialized once* to raw JSON and shared via `Arc`. This is
/// the hot path: a snapshot/gauge broadcast serializes its (potentially large)
/// body a single time, then every recipient clones the cheap `Arc` and
/// [`dispatch`] embeds the same bytes verbatim into each session's envelope —
/// instead of the old path, which serialized the whole body once per recipient
/// *and* again when stringifying the envelope (2×N full serializations/tick).
struct Outgoing {
    player_id: String,
    msg_type: &'static str,
    payload: Arc<serde_json::value::RawValue>,
}

/// Serialize a message body to shared raw JSON exactly once.
fn serialize_payload<M: Message>(m: &M) -> Arc<serde_json::value::RawValue> {
    Arc::from(serde_json::value::to_raw_value(m).expect("payload serializes"))
}

/// The grid `MELD_DELVE_FLOOR` names: `shop`, a grid index, or `d<N>`, the Nth floor of
/// this run's draw.
fn delve_floor_named(grids: &[meld_dungeon_content::Grid], want: &str) -> Option<usize> {
    match want {
        "shop" => grids.iter().position(|g| g.shop),
        d if d.starts_with('d') => {
            let depth = d[1..].parse::<usize>().ok()?.checked_sub(1)?;
            (0..grids.len()).filter(|&f| !grids[f].shop && !grids[f].continues).nth(depth)
        }
        n => n.parse().ok().filter(|f: &usize| *f < grids.len()),
    }
}

fn floor_of_boss(def: &meld_dungeon_content::DungeonDef, key: &str) -> Option<usize> {
    let is_it = |id: &str| matches!(def.objects.get(id), Some(ObjectKind::Boss { sprite, .. }) if sprite == key);
    def.placements.iter().find(|p| is_it(&p.id)).map(|p| p.floor)
}

/// `first_unfinished` overrides the ask: a veteran who brings a new player along goes down
/// the first delve with them.
fn delve_to_enter(asked: Option<&str>, first_unfinished: bool) -> Option<String> {
    let asked = if first_unfinished { Some(meld_proto::delves::FIRST) } else { asked };
    asked
        .and_then(meld_dungeon_content::by_name)
        .filter(|d| d.delve)
        .or_else(meld_dungeon_content::gentlest_delve)
        .map(|d| d.name.clone())
}

#[cfg(test)]
mod descent_seed_tests {
    use super::{descent_seed, dungeon_chest_reward, instantiate_dungeon};
    use meld_balance::Balance;
    use meld_dungeon_content::{DungeonDef, ObjectKind};
    use meld_dungeon_run::DungeonInstance;

    fn pinned(world_seed: u64, key: u64, clock: u64) -> u64 {
        descent_seed(None, true, world_seed, key, clock)
    }

    fn underfold(seed: u64) -> DungeonInstance {
        copy_of(meld_proto::delves::DEEP, 0, seed)
    }

    fn copy_of(name: &str, key: u64, seed: u64) -> DungeonInstance {
        let def = meld_dungeon_content::by_name(name).unwrap();
        instantiate_dungeon(&Balance::load_default().unwrap(), def, key, seed, 0)
    }

    /// What every chest of `d` holds for `pid`.
    fn chests(d: &DungeonInstance, pid: &str) -> Vec<String> {
        let balance = Balance::load_default().unwrap();
        d.def()
            .placements
            .iter()
            .filter_map(|p| dungeon_chest_reward(d, &balance, &p.id, pid))
            .map(|r| format!("{:?}", r.rolled))
            .collect()
    }

    /// How many of `a`'s chests hold the same as `b`'s.
    fn alike(a: &[String], b: &[String]) -> usize {
        assert_eq!(a.len(), b.len());
        a.iter().zip(b).filter(|(x, y)| x == y).count()
    }

    #[test]
    fn chests_follow_the_descent_seed_and_not_the_key() {
        // The Underfold redraws itself per seed, so only the loot seed is moved here.
        let first = underfold(pinned(4242, 0, 1));
        let mut other = underfold(pinned(4242, 0, 1));
        other.descent_seed = pinned(4242, 1, 1);
        let held = chests(&first, "p1");
        assert!(held.len() >= 8, "too few chests to tell: {}", held.len());
        assert!(alike(&held, &chests(&other, "p1")) <= 1, "another descent, the same loot");
        let barrows: std::collections::HashSet<_> =
            (0..32).map(|i| chests(&copy_of("verdant_barrow", 0, pinned(4242, i, 1)), "p1")).collect();
        assert!(barrows.len() > 16, "only {} different vaults in 32 descents", barrows.len());
    }

    #[test]
    fn a_seed_gives_an_account_the_same_chests_and_another_account_its_own() {
        for name in [meld_proto::delves::DEEP, "verdant_barrow"] {
            let (a, b) = (copy_of(name, 0, 9001), copy_of(name, 5, 9001));
            assert_eq!(chests(&a, "p1"), chests(&b, "p1"), "{name}");
            assert_ne!(chests(&a, "p1"), chests(&a, "p2"), "{name}");
        }
    }

    /// What the run rolled on top of its drawn floors.
    fn rolled(d: &DungeonInstance) -> Vec<(String, bool, Option<u32>, usize, u64)> {
        let def: &DungeonDef = d.def();
        def.placements
            .iter()
            .map(|p| {
                let level = matches!(def.objects.get(&p.id), Some(ObjectKind::Spawn { .. }))
                    .then(|| d.creature_level(p.floor, &p.id, 0))
                    .flatten();
                let packs = d.roster_index(&p.id, 0);
                (p.id.clone(), d.is_present(&p.id), level, packs, d.node_roll(&p.id))
            })
            .collect()
    }

    #[test]
    fn a_pinned_seed_draws_the_same_dungeon_whenever_it_is_asked() {
        let (a, b) = (underfold(pinned(4242, 0, 1_000)), underfold(pinned(4242, 0, 9_999_999)));
        assert_eq!(a.def(), b.def());
        assert_eq!(rolled(&a), rolled(&b));
    }

    #[test]
    fn another_descent_or_another_seed_is_another_dungeon() {
        let first = underfold(pinned(4242, 0, 1));
        for other in [underfold(pinned(4242, 1, 1)), underfold(pinned(4243, 0, 1))] {
            assert_ne!(first.def(), other.def());
            assert_ne!(rolled(&first), rolled(&other));
        }
    }

    #[test]
    fn unpinned_runs_differ_though_the_world_seed_and_key_repeat() {
        let at = |clock| underfold(descent_seed(None, false, 4242, 0, clock));
        assert_ne!(at(1_700_000_000_000).def(), at(1_700_000_000_001).def());
    }

    #[test]
    fn a_logged_seed_replays_its_dungeon() {
        let logged = descent_seed(None, false, 4242, 3, 1_700_000_000_000);
        let again = descent_seed(Some(logged), false, 7, 0, 5);
        assert_eq!(logged, again);
        assert_eq!(underfold(logged).def(), underfold(again).def());
        assert_eq!(rolled(&underfold(logged)), rolled(&underfold(again)));
    }
}

#[cfg(test)]
mod delve_choice_tests {
    use super::delve_to_enter;
    use meld_proto::delves::{DEEP, FIRST};

    /// DG-21: a named delve is honoured; naming nothing, or naming something that is not a
    /// delve (an ordinary dungeon, a typo), sends the party down the gentle one.
    #[test]
    fn a_dive_goes_down_the_delve_it_names_or_the_first_one() {
        assert_eq!(delve_to_enter(Some(DEEP), false).as_deref(), Some(DEEP));
        assert_eq!(delve_to_enter(Some(FIRST), false).as_deref(), Some(FIRST));
        assert_eq!(delve_to_enter(None, false).as_deref(), Some(FIRST));
        assert_eq!(delve_to_enter(Some("guardia_forest"), false).as_deref(), Some(FIRST));
        assert_eq!(delve_to_enter(Some("no_such_place"), false).as_deref(), Some(FIRST));
    }

    /// DG-21: the first delve is the way in. A party with anyone in it who has not finished
    /// it goes down it, whatever the client asked for.
    #[test]
    fn a_party_that_has_not_finished_the_first_delve_goes_down_it() {
        assert_eq!(delve_to_enter(Some(DEEP), true).as_deref(), Some(FIRST));
        assert_eq!(delve_to_enter(None, true).as_deref(), Some(FIRST));
    }
}

/// `MELD_DELVE` is set (DEV/QA), which also seats a full party whatever the account
/// has earned: a fresh one has a single hero, and that tests nothing.
fn testing_delve() -> bool {
    std::env::var_os("MELD_DELVE").is_some()
}

/// The party a delve under test fields: what was asked for, or four mixed heroes when
/// only one was (all a fresh account can ask for). `MELD_PARTY` naming one hero means it.
fn delve_test_party(asked: Option<Vec<CharacterClass>>) -> Vec<CharacterClass> {
    use CharacterClass::{Dragoon, Explorer, Hunter, Resonant};
    let named = std::env::var_os("MELD_PARTY").is_some();
    asked.filter(|p| p.len() > 1 || named).unwrap_or_else(|| vec![Explorer, Hunter, Dragoon, Resonant])
}

/// Clamp a requested party to what an account owns: at most `party_slots` heroes,
/// and every class one the player has earned. An unowned class becomes an Explorer
/// rather than an error — the dive still happens.
fn clamp_party_to_unlocks(
    party: Vec<CharacterClass>,
    owned: &[String],
) -> Vec<CharacterClass> {
    let slots = meld_proto::unlocks::party_slots(owned) as usize;
    let fieldable = meld_proto::unlocks::owned_classes(owned);
    party
        .into_iter()
        .take(slots.max(1))
        .map(|c| {
            if fieldable.contains(&c) {
                c
            } else {
                CharacterClass::Explorer
            }
        })
        .collect()
}

/// The guided [T]-dive's own clamp: up to 4 heroes, each one of the 10 "live"
/// classes (every `meld_proto::unlocks::UNLOCKS` entry with a `Class` kind) —
/// never checked against what the account has actually earned. As ephemeral as
/// any normal dive's own party choice; it never touches the account's real
/// unlocks, `AccountHeroNames`, or saved loadouts.
fn clamp_tutorial_party(party: Vec<CharacterClass>) -> Vec<CharacterClass> {
    let live: Vec<CharacterClass> = meld_proto::unlocks::UNLOCKS
        .iter()
        .filter_map(|u| match u.kind {
            meld_proto::unlocks::UnlockKind::Class(c) => Some(c),
            _ => None,
        })
        .collect();
    party
        .into_iter()
        .take(4)
        .map(|c| if live.contains(&c) { c } else { CharacterClass::Explorer })
        .collect()
}

/// The party-slot bars a run currently clears: for each distinct `HeroesAtLevel`
/// rule in the registry, the count of heroes simultaneously at-or-above it. Read
/// from the registry rather than hardcoded, so adding a fifth slot needs no server
/// change.
fn party_slot_bars(run: &meld_run::PlayerRun) -> Vec<(i32, i32)> {
    let mut bars = Vec::new();
    for u in meld_proto::unlocks::UNLOCKS {
        if let meld_proto::unlocks::Trigger::HeroesAtLevel { level, .. } = u.trigger {
            let heroes = run.heroes_at_level(level) as i32;
            if heroes > 0 && !bars.iter().any(|(h, l)| *h == heroes && *l == level) {
                bars.push((heroes, level));
            }
        }
    }
    bars
}

/// Build the `run.unlocked` message: `newly` is what to announce (empty for the
/// connect-time inventory), `owned` is everything the account has after the grant.
fn unlock_inventory(
    owned: &[String],
    newly: &[&'static meld_proto::unlocks::UnlockDef],
    banner: bool,
    deepest_ever: i32,
) -> wr::Unlocked {
    wr::Unlocked {
        unlocks: newly.iter().map(|d| meld_proto::unlocks::view(d, owned)).collect(),
        owned: owned.to_vec(),
        party_slots: meld_proto::unlocks::party_slots(owned),
        banner,
        deepest_ever,
    }
}

/// A chunk grid over a STATIC list, rebuilt only when the list's length changes — the same
/// invalidation `Arena::blockers` uses, and correct for the same reason: obstacles are only
/// ever appended (a section streams in) or replaced wholesale (a Shift re-scatters), and
/// both move the length. Cell size is `world.chunk_size`, like the interest grid.
#[derive(Default)]
struct StaticGrid {
    len: usize,
    cell: f64,
    cells: HashMap<(i32, i32), Vec<u32>>,
}

impl StaticGrid {
    fn refresh(&mut self, items: &[meld_world::Obstacle], cell: f64) -> &Self {
        if self.len != items.len() || self.cell != cell {
            self.len = items.len();
            self.cell = cell;
            self.cells.clear();
            for (i, o) in items.iter().enumerate() {
                self.cells
                    .entry(chunk_key(o.position.x, o.position.y, cell))
                    .or_default()
                    .push(i as u32);
            }
        }
        self
    }

    /// Every index in a cell some viewer's disc touches — a superset the caller narrows
    /// with the exact distance test. Sorted and deduplicated, so the output order is the
    /// list order whatever the viewers' order is (CANON §S: nothing about a snapshot may
    /// depend on hash iteration).
    fn candidates(&self, viewers: &[(Position, f64)]) -> Vec<u32> {
        let mut out: Vec<u32> = Vec::new();
        for (p, r) in viewers {
            let (x0, y0) = chunk_key(p.x - r, p.y - r, self.cell);
            let (x1, y1) = chunk_key(p.x + r, p.y + r, self.cell);
            for cx in x0..=x1 {
                for cy in y0..=y1 {
                    if let Some(v) = self.cells.get(&(cx, cy)) {
                        out.extend_from_slice(v);
                    }
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// What one delta-snapshot session was last sent: entity id → (content stamp, the tick it
/// was last visible), and the tick of the last snapshot sent at all.
#[derive(Default)]
struct SnapBaseline {
    last_tick: u64,
    seen: HashMap<String, (u64, u64)>,
}

impl SnapBaseline {
    /// Fold this tick's visible set in and return what to send: the entities that are new
    /// or changed, the ids that left, and whether this is a delta at all. A gap since the
    /// last snapshot — the player was in a battle or a dungeon, or has never had one — makes
    /// it a full snapshot, so a client can never be left holding a world it was never sent.
    fn diff(
        &mut self,
        tick: u64,
        visible: Vec<wm::SnapshotEntity>,
    ) -> (Vec<wm::SnapshotEntity>, Vec<String>, bool) {
        let contiguous = self.last_tick + 1 == tick && !self.seen.is_empty();
        self.last_tick = tick;
        if !contiguous {
            self.seen.clear();
            for e in &visible {
                self.seen.insert(e.entity_id.clone(), (snapshot_stamp(e), tick));
            }
            return (visible, Vec::new(), false);
        }
        let mut changed: Vec<wm::SnapshotEntity> = Vec::new();
        for e in visible {
            let stamp = snapshot_stamp(&e);
            match self.seen.get_mut(&e.entity_id) {
                Some(slot) => {
                    let moved = slot.0 != stamp;
                    *slot = (stamp, tick);
                    if moved {
                        changed.push(e);
                    }
                }
                None => {
                    self.seen.insert(e.entity_id.clone(), (stamp, tick));
                    changed.push(e);
                }
            }
        }
        let mut removed: Vec<String> = Vec::new();
        self.seen.retain(|id, (_, seen_at)| {
            let keep = *seen_at == tick;
            if !keep {
                removed.push(id.clone());
            }
            keep
        });
        (changed, removed, true)
    }
}

/// Everything about a snapshot row that reaches the wire, folded to one number, so an
/// unchanged row can be left out of a delta. `velocity` is always zero and is skipped.
fn snapshot_stamp(e: &wm::SnapshotEntity) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    e.position.x.to_bits().hash(&mut h);
    e.position.y.to_bits().hash(&mut h);
    e.avatar_state.hash(&mut h);
    e.level.hash(&mut h);
    e.mob_level.hash(&mut h);
    e.hp.hash(&mut h);
    e.max_hp.hash(&mut h);
    e.encounter_class.hash(&mut h);
    e.aggression.hash(&mut h);
    h.finish()
}

/// Where `grid` stands in its delve for the HUD (DG-35): the floor's number, and which
/// of its levels when it has more than one.
fn place_on_wire(def: &meld_dungeon_content::DungeonDef, grid: usize) -> (u32, u32, u32) {
    if grid >= def.grids.len() {
        return (0, 0, 0);
    }
    let (number, level, levels) = def.place_of(grid);
    let (level, levels) = if levels > 1 { (level, levels) } else { (0, 0) };
    (number as u32, level as u32, levels as u32)
}

fn out_msg<M: Message>(player_id: &str, m: &M) -> Outgoing {
    Outgoing {
        player_id: player_id.to_string(),
        msg_type: M::TYPE,
        payload: serialize_payload(m),
    }
}

/// Fan one message out to many recipients, serializing the body a single time.
/// Use this for every broadcast (snapshots, gauge updates, battle events shared
/// by a whole party) so per-tick cost is O(body) + O(recipients), not O(body ×
/// recipients).
fn broadcast<'a, M: Message>(
    player_ids: impl IntoIterator<Item = &'a str>,
    m: &M,
) -> Vec<Outgoing> {
    let payload = serialize_payload(m);
    let msg_type = M::TYPE;
    player_ids
        .into_iter()
        .map(|pid| Outgoing {
            player_id: pid.to_string(),
            msg_type,
            payload: payload.clone(),
        })
        .collect()
}

/// Who this tick's overworld snapshot is actually FOR, and how far each of them can
/// see (see [`WorldActor::snapshot_audience`]). The union of these discs bounds what
/// gets materialised at all — a world that streams outward without bound cannot afford
/// to build an entity per creature and obstacle for players who are in a fight.
struct SnapshotAudience {
    /// (position, widest radius anything can reach this viewer by) per recipient.
    viewers: Vec<(Position, f64)>,
    /// A recipient exists that has no avatar to measure from, so the cull stands down
    /// and everything is built. Defensive only.
    unbounded: bool,
}

impl SnapshotAudience {
    /// Could ANY recipient be sent something standing here?
    fn sees(&self, p: &Position) -> bool {
        self.unbounded || self.viewers.iter().any(|(v, r)| v.distance_to(p) <= *r)
    }
}

/// Chunk coordinate of a world position for the interest grid (SC-1). Cell size is
/// the balance `world.chunk_size` — the same bucketing `Arena::step_creatures` uses
/// for its skirmish spatial hash.
fn chunk_key(x: f64, y: f64, cell: f64) -> (i32, i32) {
    ((x / cell).floor() as i32, (y / cell).floor() as i32)
}

/// Build the per-tick interest grid over `entities`: chunk coord → indices into
/// `entities`. Built once per snapshot so each player's interest query touches only
/// the cells around them instead of re-scanning the whole (endless-world) entity
/// list — turning the per-player cull from O(entities) into O(visible).
fn build_interest_grid(entities: &[wm::SnapshotEntity], cell: f64) -> HashMap<(i32, i32), Vec<usize>> {
    let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (i, e) in entities.iter().enumerate() {
        grid.entry(chunk_key(e.position.x, e.position.y, cell))
            .or_default()
            .push(i);
    }
    grid
}

/// Indices of the entities visible to a viewer at (`px`, `py`), via the interest
/// grid. Behaviour-identical to a full linear distance filter (proven in the tests
/// below) but O(cells-in-range) instead of O(entities): mobs use `mob_radius` (the
/// Psyker reveal radius, always ≥ `radius`), everything else uses the base `radius`;
/// the viewer's own avatar (`own_idx`) and the portal landmark (`portal_idx`) are
/// always included. Returned sorted + deduped so the emitted snapshot preserves the
/// entities' original push order.
///
/// Why the box query is exact: any entity that passes the precise per-type test lies
/// within `mob_radius` of the viewer (`mob_radius ≥ radius`), so its cell is inside
/// the queried box — the grid can never drop a visible entity.
#[allow(clippy::too_many_arguments)]
fn interest_visible_indices(
    entities: &[wm::SnapshotEntity],
    grid: &HashMap<(i32, i32), Vec<usize>>,
    cell: f64,
    px: f64,
    py: f64,
    radius2: f64,
    mob_radius: f64,
    mob_radius2: f64,
    own_idx: Option<usize>,
    portal_idx: Option<usize>,
) -> Vec<usize> {
    let (min_cx, min_cy) = chunk_key(px - mob_radius, py - mob_radius, cell);
    let (max_cx, max_cy) = chunk_key(px + mob_radius, py + mob_radius, cell);
    let mut idxs: Vec<usize> = Vec::new();
    for cx in min_cx..=max_cx {
        for cy in min_cy..=max_cy {
            let Some(bucket) = grid.get(&(cx, cy)) else {
                continue;
            };
            for &i in bucket {
                let e = &entities[i];
                let (dx, dy) = (e.position.x - px, e.position.y - py);
                let d2 = dx * dx + dy * dy;
                let is_mob = e
                    .avatar_state
                    .as_deref()
                    .is_some_and(|s| s.starts_with("mob:"));
                if d2 <= if is_mob { mob_radius2 } else { radius2 } {
                    idxs.push(i);
                }
            }
        }
    }
    if let Some(i) = own_idx {
        idxs.push(i);
    }
    if let Some(i) = portal_idx {
        idxs.push(i);
    }
    idxs.sort_unstable();
    idxs.dedup();
    idxs
}

/// Like [`broadcast`] but for a serialize-only body (e.g. a borrowing struct that
/// can't be `DeserializeOwned`, so it isn't a [`Message`]). The wire `type` is
/// passed explicitly. Used by the per-tick gauge_update, whose body borrows each
/// fighter's cached wire-status list to avoid allocating per tick.
fn broadcast_ser<'a>(
    player_ids: impl IntoIterator<Item = &'a str>,
    msg_type: &'static str,
    m: &impl serde::Serialize,
) -> Vec<Outgoing> {
    let payload: Arc<serde_json::value::RawValue> =
        Arc::from(serde_json::value::to_raw_value(m).expect("payload serializes"));
    player_ids
        .into_iter()
        .map(|pid| Outgoing {
            player_id: pid.to_string(),
            msg_type,
            payload: payload.clone(),
        })
        .collect()
}

/// Convert a generated [`Area`] into a `world.terrain_section` wire message. The
/// client builds one stepped ground+cliff mesh from `levels` and spawns the
/// connector props. `path` carries the section's trail contribution — non-empty for
/// streamed sections (they extend the trail); the initial chain's path already
/// rides `run.started.path`, so those pass an empty vec.
/// **The world geometry one section carries** — its mountains and every piece of its
/// shoreline.
///
/// A bundle, for the reason [`meld_proto::coast::Shore`] is one: this list grows every time
/// the world learns a new shape (peaks, then straits, then bays and isles, then basins and
/// rivers), and it was passed as five positional arguments that tripped
/// `clippy::too_many_arguments` the moment inland water landed. It also had three call sites
/// each hand-rolling the same band filters.
///
/// ⚠️ **A retile must carry all of it forward.** The client REPLACES a section's geometry
/// from the message, so an empty field deletes what is still there — a Shift re-cuts
/// topography, never the coastline or the water table. Having one type for the whole payload
/// is what makes that rule statable in one place instead of five.
#[derive(Default)]
struct SectionGeometry {
    bridges: Vec<meld_proto::coast::Bridge>,
    ridges: Vec<meld_proto::terrain::Ridge>,
    peaks: Vec<[f32; 4]>,
    straits: Vec<meld_proto::coast::Strait>,
    lobes: Vec<meld_proto::coast::Lobe>,
    basins: Vec<meld_proto::coast::Basin>,
    rivers: Vec<meld_proto::coast::RiverNode>,
}

impl SectionGeometry {
    /// Everything whose own position falls in the radius band `[start, end)`.
    ///
    /// One filter for all five, because they are all selected the same way and the three
    /// call sites were writing it out separately. `push_strait` keeps a strait's whole band
    /// inside its section, and a basin and a bay likewise belong to the section holding their
    /// centre. A RIVER is the exception worth knowing: its chain crosses section boundaries,
    /// so each section carries the nodes in its own band and the client re-assembles the
    /// chain from all of them in section order.
    fn for_band(arena: &Arena, start: f64, end: f64) -> Self {
        let holds = |x: f32, z: f32| {
            let r = (x as f64).hypot(z as f64);
            r >= start && r < end
        };
        SectionGeometry {
            // A RIDGE is the other boundary-crosser, and for the same reason a river is: a
            // SPOKE range spans several rings by design. Selected on its FIRST endpoint alone,
            // so a segment reaching into the next band is carried exactly once rather than by
            // both sections — a capsule drawn twice is a mountain twice as tall.
            // A bridge, like a ridge and a river, can cross a band boundary — selected on its
            // first endpoint so a span is carried exactly once.
            bridges: arena.bridges.iter().filter(|b| holds(b[0], b[1])).copied().collect(),
            ridges: arena.ridges.iter().filter(|r| holds(r[0], r[1])).copied().collect(),
            peaks: arena.peaks.iter().filter(|p| holds(p[0], p[1])).copied().collect(),
            straits: arena.straits.iter().filter(|s| holds(s[0], s[1])).copied().collect(),
            lobes: arena.lobes.iter().filter(|l| holds(l[0], l[1])).copied().collect(),
            basins: arena.basins.iter().filter(|b| holds(b[0], b[1])).copied().collect(),
            rivers: arena.rivers.iter().filter(|n| holds(n[0], n[1])).copied().collect(),
        }
    }
}

fn terrain_section_msg(
    area: &Area,
    path: Vec<Position>,
    radial_half: f64,
    corridor_lateral: f64,
    geom: SectionGeometry,
) -> ww::TerrainSection {
    ww::TerrainSection {
        index: area.index as u32,
        start_x: area.start_x,
        end_x: area.end_x,
        path,
        biome: area.biome.to_string(),
        radial_half,
        corridor_lateral,
        bridges: geom.bridges,
        ridges: geom.ridges,
        peaks: geom.peaks,
        straits: geom.straits,
        lobes: geom.lobes,
        basins: geom.basins,
        rivers: geom.rivers,
    }
}

/// Tag each ally combatant with its hero's persistent name (`name:<name>`) so the
/// client shows names in battle. Slot = the combatant's index among its player's
/// combatants; the name comes from `WorldActor::hero_names`.
fn inject_hero_names(
    player_combatants: &HashMap<String, Vec<String>>,
    hero_names: &HashMap<String, Vec<String>>,
    allies: &mut [meld_proto::common::Combatant],
) {
    for c in allies.iter_mut() {
        let Some(pid) = &c.player_id else { continue };
        if let (Some(cids), Some(names)) =
            (player_combatants.get(pid), hero_names.get(pid))
        {
            if let Some(slot) = cids.iter().position(|x| x == &c.combatant_id) {
                if let Some(n) = names.get(slot) {
                    c.statuses.push(format!("name:{n}"));
                }
            }
        }
    }
}

fn name_heroes(
    battle: &mut meld_battle::Battle,
    player_combatants: &HashMap<String, Vec<String>>,
    hero_names: &HashMap<String, Vec<String>>,
) {
    for (pid, cids) in player_combatants {
        for (cid, name) in cids.iter().zip(hero_names.get(pid).into_iter().flatten()) {
            battle.name_hero(cid, name);
        }
    }
}

fn resolved_msg(battle_id: &str, res: &meld_battle::Resolution) -> wb::ActionResolved {
    wb::ActionResolved {
        battle_id: battle_id.to_string(),
        action_id: res.action_id.clone(),
        actor_id: res.actor_id.clone(),
        action: res.action,
        auto: res.auto,
        flee_success: res.flee_success,
        callout_text: res.callout_text.clone(),
        damage_type: res.damage_type,
        effects: res
            .effects
            .iter()
            .map(|e| wb::Effect {
                target_id: e.target_id.clone(),
                kind: e.kind,
                amount: e.amount,
                status: e.status.clone(),
                hp_after: e.hp_after,
                modifier_flag: e.modifier_flag,
            })
            .collect(),
    }
}

/// An in-progress **harvest** channel (MS-2). Unlike extraction this is *repeating*:
/// it hands over one unit every `tick_ms` until the node is empty or something stops
/// it. Interruption is strict — the tick in flight is lost — but every unit already
/// banked stays banked, so a broken gather costs one tick rather than the node. That
/// is what turns "do I dare start" into "how long do I dare stay".
struct Harvest {
    node_id: String,
    /// Wall-clock ms at which the next unit comes loose.
    next_at: u64,
    tick_ms: u64,
}

/// Raising or packing up a bench (MS-1). A station is a commitment you make in a
/// dangerous place, so both ends of its life are channels: interruptible, and visible to
/// the whole instance while you are crouched over it.
struct Building {
    completes_at: u64,
    /// `smith` / `alembic` — which bench is going up.
    kind: String,
    /// Set when packing UP: the station being dismantled.
    tearing_down: Option<String>,
    /// The stock already taken for it, which the raised bench then remembers so a
    /// teardown hands back the same material rather than something guessed at.
    stock: String,
}

/// An in-progress extraction channel (interruptible; completes → bank).
struct Extraction {
    completes_at: u64,
    /// `"portal"` or `"town_portal"` — a town-portal channel consumes one Town
    /// Portal item on completion.
    method: String,
}

/// One in-progress battle within the instance. Several run **concurrently** — a
/// party that touches a free creature starts its own; a nearby party can merge
/// into an existing one via `run.join_battle`. All the state a fight owns lives
/// here, so ending a battle is just dropping its slot (CANON §S: one task, no
/// locks — this is a plain `Vec`, not shared).
struct BattleSlot {
    battle: Battle,
    battle_id: String,
    /// Stable `entity_id`s of every creature in this encounter (the touched
    /// creature plus its nearby group), so victory marks them all defeated and
    /// awards their combined XP. Ids, not vec indices, so `Arena::prune_defeated`
    /// can compact `arena.monsters` between ticks without corrupting this battle.
    monster_ids: Vec<String>,
    /// Overworld creature `entity_id` -> its combatant id in THIS battle (`CR-2`). The
    /// bridge the wound write-back needs: `monster_ids` says which creatures are in the
    /// fight and the engine reports HP by combatant, and without a mapping between them a
    /// creature that survived (a flee) walked away with every point of damage forgotten.
    /// Empty for a dungeon boss, which is built in the battle rather than standing in the
    /// arena, so there is nothing to write back to.
    monster_combatants: HashMap<String, String>,
    /// combatant_id -> player_id, for the players in THIS battle only.
    combatant_player: HashMap<String, String>,
    /// player_id -> the combatant ids they control in THIS battle.
    player_combatants: HashMap<String, Vec<String>>,
    /// Party ids merged into this battle (raid merge).
    parties: std::collections::HashSet<u32>,
    /// Players WATCHING this fight without being in it (`SOC-3`). They receive every
    /// message a participant does — that is the whole feature — but they own no
    /// combatant, so `handle_submit` refuses them and the engine never asks them for
    /// a turn. Kept on the slot rather than beside it so a battle that ends takes its
    /// watchers with it and cannot leak a feed into the next fight.
    spectators: std::collections::HashSet<String>,
    /// Overworld position of this fight (the touched creature's spot), so a nearby
    /// teammate can opt in via `run.join_battle`.
    pos: Position,
    /// player_id -> the total HP its heroes had when the bell rang, and how many bodies
    /// stood on the far side. Both are facts about HOW the fight was fought that only
    /// exist while it is running: `hero_hp` is overwritten with the END state before the
    /// victory award is computed, and the creatures are marked defeated a line later.
    opened: HashMap<String, OpeningState>,
    /// `Some` for a DG-3b dungeon boss fight — the dungeon key + the boss object id.
    /// Drives the post-battle fixups (victory ⇒ `boss_dead`, defeat ⇒ dungeon
    /// cleanup) in `finish_dungeon_battle`. `None` for every overworld battle.
    dungeon: Option<DungeonBattle>,
}

/// One party's standing at the moment a fight opened, kept so the tally can say how it
/// was won rather than only that it was.
#[derive(Debug, Clone, Default)]
struct OpeningState {
    /// Total HP across this player's heroes. A FLAWLESS win is one that ends at the same
    /// number — not one that ends at full, since heroes carry wounds between fights and a
    /// party that walked in hurt can still take nothing.
    hp: i32,
    /// Heroes this player fielded, against `foes`, for the outnumbered bonus.
    heroes: usize,
    foes: usize,
}

/// How each party stood when the bell rang, read off the battle the moment it is built.
fn opening_state(
    battle: &Battle,
    player_combatants: &HashMap<String, Vec<String>>,
) -> HashMap<String, OpeningState> {
    // Counted off the FIGHT rather than passed in: a dungeon room spawn fields several
    // bodies and a boss one, and the two build their slots at different call sites — a
    // number handed in from each is a number one of them gets wrong.
    let foes = battle.wire_combatants().1.len();
    player_combatants
        .iter()
        .map(|(pid, cids)| {
            let hp = cids.iter().filter_map(|c| battle.combatant_hp(c)).sum();
            (pid.clone(), OpeningState { hp, heroes: cids.len(), foes })
        })
        .collect()
}

/// What a dungeon fight IS — the one description both shapes of it share.
///
/// A boss (`boss_kind: Some(sprite)`, one body) and a `DG-10` room spawn
/// (`boss_kind: None`, `count` ordinary creatures from the biome roster) are the SAME
/// mechanism seen from two sides: both end in `finish_dungeon_battle` activating
/// `cleared_id`, which is `boss_dead(id)` for one and `room_clear(id)` for the other.
/// Bundled rather than passed loose so the two can never be described differently.
struct DungeonFight<'a> {
    cleared_id: &'a str,
    boss_kind: Option<&'a str>,
    count: u32,
    biome: &'a str,
    eff_dist: i64,
    /// The floor it stands on, which is where a delve's monster levels come from.
    floor: usize,
    /// A delve pack that ran the party down opens on an ambush (DG-19).
    opening: meld_battle::Opening,
}

/// What winning a delve fight pays (DG-11). Its monsters are built for the fight rather
/// than standing in the arena, so the reward is totted up here, as they are built.
#[derive(Clone, Copy)]
struct DelvePay {
    xp: i64,
    level: i32,
    distance: i64,
    count: i32,
    loot_mult: f64,
}

/// One player's level-up to announce: the run's headline number moved, and it was ONE
/// hero that actually rose.
///
/// A named record rather than a tuple because the tuple had to carry both — the run's
/// delta for the banner and the hero's own for the stat card — and nesting them tripped
/// `clippy::type_complexity`, which was right: `(String, i32, i32, (usize, i32, i32))` does
/// not say which pair is whose, and mixing them up is exactly the bug this replaced.
struct Advanced {
    player: String,
    run_from: i32,
    run_to: i32,
    slot: usize,
    hero_from: i32,
    hero_to: i32,
}

/// A gathering node in a live dungeon, as the party reaching for it sees it.
struct DungeonNode {
    key: u64,
    id: String,
    kind: &'static str,
    remaining: i32,
}

/// Dungeon context carried by a boss-fight [`BattleSlot`] (DG-3b).
#[derive(Clone)]
struct DungeonBattle {
    key: u64,
    /// The dungeon object this fight CLEARS — a boss (`boss_dead(id)`) or a `DG-10`
    /// room spawn (`room_clear(id)`). Activated on victory. It was `boss_id` while a boss
    /// was the only thing a dungeon could make you fight.
    cleared_id: String,
    /// `Some` in a delve. Elsewhere a dungeon fight pays as it always has.
    pay: Option<DelvePay>,
    /// The bounty this door's boss IS, or empty (AD-4). A dungeon boss is built here
    /// rather than placed in the arena, so the contract rides the battle instead of a
    /// `MonsterSpawn`.
    bounty: String,
    /// Which named boss the mark fights as, for the telling.
    mark_boss: String,
    /// The boss this fight is against, if it is one. A dungeon's monsters are never in
    /// the arena, so `handle_battle_end` cannot look one up to see what it was.
    boss: Option<DungeonBossKind>,
    /// What a hunt counts when this fight is won, `(monster_kind, encounter_class)` per
    /// body, for the same reason.
    felled: Vec<(String, String)>,
    grows: Option<BossGrowth>,
}

/// Extra HP per player after the first, once each.
#[derive(Clone)]
struct BossGrowth {
    boss: String,
    share: i32,
    counted: HashSet<String>,
}

/// What beating a dungeon's boss counts as towards an unlock (DG-23).
#[derive(Clone, Copy, PartialEq, Eq)]
enum DungeonBossKind {
    Champion,
    /// A champion of undead lineage: beating it survives a rite as well.
    Risen,
}

/// What a watching session is pointed at (`SOC-3`). Two sources, one client feed:
/// both arrive as a `battle.started` the viewer controls nothing in.
#[derive(Clone, PartialEq)]
enum WatchFeed {
    /// Another player's battle, by id. Its `BattleSlot` holds the watcher too, so every
    /// message the fight already broadcasts reaches them through the one audience funnel
    /// — no per-message plumbing, and nothing to forget when a new event type lands.
    Battle(String),
    /// A creature-vs-creature clash (`CR-2`), anchored on ONE creature rather than on a
    /// clash identity. A clash gains and loses bodies as blows land, so an id for it
    /// would go stale under the watcher every few seconds; a body is either still
    /// swinging or the fight it was in is over, which is exactly the question the feed
    /// needs answered each tick.
    Clash {
        anchor: String,
        /// Who was in the feed when it was last sent, so the roster is only re-sent when
        /// it actually changed (a `battle.started` every tick would reset the client's
        /// battle screen 10 times a second).
        roster: Vec<String>,
    },
}

impl WatchFeed {
    /// The `battle_id` this feed rides on. A clash borrows its anchor's id under a
    /// `clash:` prefix so it can never collide with a real battle id — and so
    /// `handle_submit` refuses an action against it with "Unknown battle" rather than
    /// finding something to aim at.
    fn battle_id(&self) -> String {
        match self {
            WatchFeed::Battle(id) => id.clone(),
            WatchFeed::Clash { anchor, .. } => format!("clash:{anchor}"),
        }
    }
}

/// One world's authoritative state — the nucleus that SC-3 will own on its own
/// task (a `WorldActor`). Today the server runs exactly one, owned inline by
/// `GameState`; the tick and world-pure logic are being migrated onto it so the
/// eventual per-world task split is a change of transport, not a rewrite.
/// `MELD_BARREN=1` — DEV/QA: suppress every creature in the world.
///
/// Read once at the server boundary like the other `MELD_*` overrides, so `meld-world`
/// stays pure. See the call site in the world tick for why the strip is per-tick.
fn barren_world() -> bool {
    static BARREN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // The build sandbox implies it: a creature that wanders into you starts a fight, and a
    // fighter cannot build.
    *BARREN.get_or_init(|| {
        std::env::var("MELD_BARREN").is_ok_and(|v| v.trim() != "0") || build_sandbox()
    })
}

struct WorldActor {
    /// **This world's identity, and its row in `worlds`** (CANON §W1: a world's identity
    /// IS its seed). A shared world's key is its seed in decimal; a TUTORIAL world's is a
    /// minted `tutorial:<uuid>` — the guided corridor is onboarding rather than a place,
    /// it is never persisted, and two players each starting one must not land in the same
    /// one just because the roll agreed.
    ///
    /// It lives on the actor rather than only in the Router's map key so that everything
    /// the world writes about itself — `world_save` above all — names the same world the
    /// Router filed it under. A save keyed by a constant is what made multi-world
    /// impossible to add safely: every world would have overwritten every other one's row.
    key: String,
    balance: Arc<Balance>,
    /// Fire-and-forget persistence sink (a clone of `GameState`'s), so world-owned
    /// lifecycle logic (deaths, etc.) can enqueue writes without touching the Router.
    db_writes: mpsc::UnboundedSender<DbWrite>,
    arena: Arena,
    /// **A FRONTIER BEING GROWN OFF THE TICK** — `WG-11` stage 9.
    ///
    /// `tick` runs in the same `select!` arm as every other event, so generating a section
    /// here stalls battles, movement and messaging alike: measured in release, the worst
    /// section is **971 ms against a 100 ms tick**. The work goes to a blocking thread against
    /// a CLONE of the arena and comes back as the world this one would have become; see
    /// `Arena::adopt_grown` for why the merge runs grown-to-live rather than the other way.
    ///
    /// ⚠️ It is a PREFETCH, not a replacement: `stream_lookahead` is the slack it runs inside,
    /// and if a player actually reaches the frontier before the job lands, the tick still
    /// generates synchronously. A player must never be able to walk off the world because a
    /// thread was slow.
    pending_frontier: Option<tokio::sync::oneshot::Receiver<Arena>>,
    /// `MELD_TICK_STATS=1`: where the tick goes, phase by phase.
    prof: crate::prof::Prof,
    /// Players receiving DELTA snapshots (`wm::Snapshot::delta`), and what each was last
    /// sent: entity id → (content stamp, the tick it was last in their snapshot), plus the
    /// tick of their last snapshot so a gap — a battle, a dungeon — forces a full one.
    delta_players: HashSet<String>,
    snap_baseline: HashMap<String, SnapBaseline>,
    /// The obstacles bucketed by chunk, rebuilt only when the obstacle list changes (a
    /// section streams in, a Shift re-scatters). The pre-cull used to test every obstacle in
    /// the world against every viewer each tick — 109,496 of them at d1269, for ~1,000 in
    /// anyone's reach — and the world streams outward without bound.
    obstacle_grid: StaticGrid,
    run: InstanceRun,
    /// Every battle currently running in the instance. Independent parties fight
    /// separate encounters at the same time; each is one [`BattleSlot`].
    battles: Vec<BattleSlot>,
    /// player_id -> per-hero current HP (length = party_size_per_player), carried
    /// across the run's battles so wounds persist (no free heal between fights).
    /// Reset to full only when a player (re)enters the maze — a fresh dive.
    hero_hp: HashMap<String, Vec<i32>>,
    /// player_id -> per-hero AFFLICTIONS carried between encounters, parallel to `hero_hp`.
    ///
    /// Afflictions do not expire, so a poison has to outlive the fight that inflicted it — and
    /// a `Fighter` is rebuilt every battle, so the run is what remembers. This is what makes a
    /// condition something you carry down the road rather than something the next loading
    /// screen washes off.
    hero_afflictions: HashMap<String, Vec<Vec<String>>>,
    /// Players whose insured gear this run has actually charged (GR-2). The tax rides
    /// hero FALLS rather than the run's outcome, so "did this run cost durability" is
    /// no longer a synonym for "did it end in death" — a hero can go down and the party
    /// extract — and `run.member_result.durability_loss_applied` has to be told.
    durability_charged: HashSet<String>,
    /// Movement inputs since a poisoned party last took its bite — venom is charged by
    /// DISTANCE, not by time.
    venom_steps: HashMap<String, i32>,
    /// player_id -> per-hero class (the mixed party composition), parallel to
    /// `hero_hp`. Each slot's class drives its stats/kit for the whole run.
    party_classes: HashMap<String, Vec<CharacterClass>>,
    /// player_id -> per-hero equipped Vault gear bonuses — a world-local mirror of
    /// each member's `Session.gear_bonuses`, so world-owned combat/roster logic
    /// reads gear WITHOUT reaching into the Router's sessions. Seeded in `form_run`
    /// and kept in sync wherever `Session.gear_bonuses` is written (`flush_gear_loads`).
    /// Gear only changes at connect/form_run/flush and `flush_gear_loads` runs after
    /// `tick`, so within any tick this equals a live session read (behaviour-identical).
    gear_bonuses: HashMap<String, Vec<GearBonus>>,
    /// player_id -> per-hero display name (parallel to `party_classes`).
    hero_names: HashMap<String, Vec<String>>,
    /// player_id -> per-hero formation flag (`true` = back row), parallel to
    /// `party_classes`. Empty = fall back to each class's default row.
    hero_rows: HashMap<String, Vec<bool>>,
    /// player_id -> active extraction channel.
    extraction: HashMap<String, Extraction>,
    /// player -> in-progress harvest channel (MS-2).
    harvest: HashMap<String, Harvest>,
    /// player -> in-progress station setup/teardown channel (MS-1).
    building: HashMap<String, Building>,
    /// player_id -> fractional HP carried over between ticks for the Resonant
    /// "Overworld Regen" perk (regen is HP/sec but `hero_hp` is integer, so we
    /// bank the sub-1 remainder here and apply whole HP as it accrues).
    regen_accum: HashMap<String, RegenAccum>,
    /// When each player's Psyker last pinned a creature (ms), for the cooldown.
    hold_last_ms: HashMap<String, u64>,
    /// player_id -> the fight they are WATCHING (`SOC-3`). One entry per player: you
    /// cannot watch two fights at once, and a second `run.watch_battle` re-aims the
    /// same feed rather than opening another.
    watching: HashMap<String, WatchFeed>,
    /// DG-3: hand-designed dungeon entrances placed as the world streams (a chanced
    /// per-section draw from the biome's authored pool). Rendered in the overworld
    /// snapshot as `entrance:<dungeon>`; touch one to descend (`enter_dungeon`).
    entrances: Vec<DungeonEntrance>,
    /// Whether this world is the gentle first-dive tutorial — chanced entrances
    /// are suppressed there to keep onboarding clean, except for the one
    /// hand-placed entrance below (see `tutorial_entrance_placed`).
    tutorial: bool,
    /// DG-3-tutorial: place-once guard for the single forced, hand-placed
    /// dungeon entrance a tutorial run gets beyond area 0, so the guided
    /// walkthrough's "how to enter a dungeon" step has something to point at.
    /// Never set on a normal run.
    tutorial_entrance_placed: bool,
    /// DG-3b: each player's current space. Absent ⇒ overworld; `InDungeon` scopes
    /// their movement + snapshot to a live [`DungeonInstance`].
    location: HashMap<String, Location>,
    /// DG-3b: live dungeon subinstances, keyed by a minted [`DungeonKey`]. Per-entry
    /// fresh — created on entry, dropped when the last occupant leaves.
    dungeons: HashMap<u64, DungeonInstance>,
    /// Monotonic source of unique dungeon keys.
    next_dungeon_key: u64,
    /// High-water mark: sections `0..entrances_scanned` have already been rolled for
    /// a dungeon entrance (covers the initial chain on the first tick + streamed ones).
    entrances_scanned: usize,
    /// DG-6b: last `world.dungeon_scene` state sent to each player — `Some((active,
    /// floor))` — so the per-tick loop emits the re-skin cue only on a transition
    /// (descend / floor change / exit), not every tick. Purely presentational.
    dungeon_scene_sent: HashMap<String, (bool, usize)>,
    /// DG-13: the last `world.floor_goal` sent to each player, its countdown left out, so
    /// it is re-sent on a change rather than every tick.
    floor_goal_sent: HashMap<String, ww::FloorGoal>,
    /// CL-1 milestones raised by handlers that cannot return a `WorldEffect`
    /// (a descent, for one). Drained on the next `tick`, so a milestone is never
    /// lost just because its call path returns only messages.
    pending_effects: Vec<WorldEffect>,
    /// Hunt facts for players walking out of a delve, until their haul is banked.
    delve_homecomings: HashMap<String, Vec<HuntFact>>,
    /// player_id -> per-hero temporary edges a smith put on their kit this run (MS-1
    /// `enhance`). Kept apart from `gear_bonuses` on purpose: that mirror is rebuilt
    /// from Postgres whenever gear changes, and an edge must survive re-equipping.
    edges: HashMap<String, Vec<Edge>>,
    /// player_id -> persistent Meld skill levels, mirrored in at form_run. The world
    /// gates the professions' field verbs on these (raising a station, and whose skill
    /// a station's work is done at), so it must not have to ask Postgres mid-tick.
    skill_levels: HashMap<String, HashMap<String, i32>>,
    /// player_id -> wall-clock ms until which `resolve_touches` won't start them a new
    /// battle. Set on every way out of a fight (victory, defeat-with-survivors, flee) so
    /// a monster that was already adjacent can't yank the player straight back in while
    /// the previous result is still on screen, and so fleeing buys a real window to walk
    /// away instead of the fight restarting on the very next tick. `meld-world` must stay
    /// pure (no wall-clock), so this lives here and is passed into `check_touch` as an
    /// exclusion set rather than being computed inside the arena.
    battle_immune_until: HashMap<String, u64>,
    /// player_id -> the quarry of every hunt they are still working (AD-4), mirrored in
    /// from the Router's session board so the snapshot can force-include and mark it.
    quarry: HashMap<String, Vec<QuarryTarget>>,
    /// player_id -> their standing bounty contracts (AD-4), mirrored in from the DB. The
    /// world stands each mark up once the frontier reaches its sighted distance.
    bounties: HashMap<String, Vec<(String, meld_proto::bounties::BountySpec)>>,
    /// Contract ids whose mark has already been stood up in this world, so a mark is
    /// never two creatures and a felled one never comes back.
    marks_placed: std::collections::HashSet<String>,
    /// The world clock, in ticks since this world was seeded. Everything the Shifting
    /// Lands do is scheduled against it and NEVER against wall-clock (CANON §W2), which
    /// is what keeps the world deterministic and what makes `(seed, tick, generation)`
    /// enough to replay it after a restart.
    tick_count: u64,
    /// Which Shift the world is currently counting down to. Retired (incremented) the
    /// tick it lands, so the schedule is never re-derived from anything but this.
    shift_generation: u64,
    /// Whether the current generation's tell has already gone up, so the warning is
    /// announced once rather than every tick of the window.
    shift_warned: bool,
    /// Every landed Shift as `(generation, first, last)` — CANON §W5's event log, and
    /// the ONLY part of the Shift that is not re-derivable from the seed. `shift_region`
    /// picks the least-recently-disturbed span half the time, so which sections a Shift
    /// reached depends on how far the world had streamed when it landed; that is history,
    /// and history has to be written down.
    shift_log: Vec<(u64, usize, usize)>,
    /// This world's tick at its last hibernate, so the save cadence is measured in WORLD
    /// time rather than in how long the process happens to have been up. Per-world
    /// because worlds are stood up at different moments and tick independently — a single
    /// Router-wide high-water mark would let a busy world's saves suppress a quiet one's.
    last_save_tick: u64,
    /// The tick this world last had a diver in it, or `None` while one is standing in it.
    /// A world outliving its divers is the point (CANON §W1) — but "outlives" cannot mean
    /// "ticks forever": the creature step is the expensive half of a tick and does not
    /// care whether anybody is watching, so N idle deep worlds would cost the budget N
    /// times over. `hibernate_worlds` evicts one that has been empty this long.
    empty_since: Option<u64>,
}

/// CANON §W5 — everything about a world that is NOT derivable from its seed.
///
/// The baseline map (terrain, biome layout, initial placement) is regenerated from the
/// seed and never stored, and the natural Shift schedule is a pure function of
/// `(seed, generation)` — so the only things written down are the landed Shifts' chosen
/// regions (the schedule says *when* and *how big*; which sections it actually reached
/// depends on how far the world had streamed at the time, which is history rather than
/// arithmetic) and what players did to the place.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct WorldDelta {
    /// `(generation, first_section, last_section)` per landed Shift, in order. Replaying
    /// these against `shift::roll` reproduces every retiled biome and every re-scattered
    /// prop exactly, because `apply_shift` is deterministic given the roll and the span.
    shifts: Vec<(u64, usize, usize)>,
    /// Nodes that are not at full stock: `(entity_id, remaining, spent_tick)`.
    nodes: Vec<(String, i32, u64)>,
    /// Chests somebody has opened: `(entity_id, opened_tick)`.
    chests: Vec<(String, u64)>,
    /// Ground a creature used to hold and has not yet regrown into.
    fallen: Vec<FallenDto>,
    /// Field stations still standing (MS-1).
    stations: Vec<StationDto>,
    /// Player-built structures (CANON D21/§W3). The most load-bearing entry in the whole
    /// delta: an anchor IS the ground a player holds, and a world that forgot one on
    /// restart would hand their region back to the Shift for free.
    #[serde(default)]
    structures: Vec<StructureDto>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct StructureDto {
    id: String,
    function: String,
    owner: String,
    x: f64,
    y: f64,
    elevation: u8,
    hp: i32,
    max_hp: i32,
    placed_tick: u64,
    build_ticks: u64,
    ore: String,
    ore_cost: i32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct FallenDto {
    id: String,
    kind: String,
    x: f64,
    y: f64,
    min_x: f64,
    max_x: f64,
    felled_tick: u64,
    /// What it WAS (`CR-11`): the pack it ran with, that pack's anchor, its rank and its
    /// encounter class, so a world restored from its seed hands back the pack that stood
    /// there rather than a scatter of unaffiliated wildlife.
    ///
    /// `serde(default)` on every one of them, because a delta written before this existed
    /// still has to load — §W5's whole claim is that a world is replayable from its seed
    /// plus this, so a field added here must never invalidate a stored world.
    #[serde(default)]
    pack: String,
    #[serde(default)]
    pack_x: f64,
    #[serde(default)]
    pack_y: f64,
    #[serde(default)]
    back_row: bool,
    #[serde(default)]
    class: String,
    #[serde(default)]
    faction: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct StationDto {
    id: String,
    kind: String,
    x: f64,
    y: f64,
    elevation: u8,
    owner: String,
    uses_left: i32,
    stock: String,
}

/// The wire form of `[weather]` — the sky's constants, as both sides read them.
///
/// It lives here rather than on `meld_balance::Weather` because `meld-balance` is a leaf
/// config loader that does not know the wire crate, and rather than at each call site
/// because a per-field copy in two places is a sky the client and the server disagree
/// about. One function, so there is nothing to keep in sync.
fn sky_of(balance: &Balance) -> meld_proto::sky::Sky {
    let w = &balance.weather;
    meld_proto::sky::Sky {
        // The unit every other duration here is in. Sent rather than assumed: the client
        // has no `balance.toml`, and one that guessed the server's cadence would drift.
        tick_ms: balance.battle.tick_ms as u32,
        day_ticks: w.day_ticks,
        fair_ticks: w.fair_ticks,
        gust_ticks: w.gust_ticks,
        storm_ticks: w.storm_ticks,
        clearing_ticks: w.clearing_ticks,
        super_storm_in: w.super_storm_in,
        rain_chance: w.rain_chance.clone(),
    }
}

/// **A world's key is its SEED** (CANON §W1: "its identity is a player-chosen seed").
/// This is the row in `worlds` and the entry in the Router's map, and it is the same
/// string in both — see [`WorldActor::key`].
fn world_key_of(seed: u64) -> String {
    seed.to_string()
}

/// The key of a **tutorial** world — its own NAMESPACE over the same seeds.
///
/// The guided corridor is onboarding rather than a place: it dies with its divers
/// (`remove_from_instance`) and is never written to `worlds`. But it is still a world
/// people can share — joining a live tutorial world is a real, handled case — so this
/// prefixes rather than replacing the seed. Sharing a namespace with normal worlds would
/// let a guided corridor and a persistent world collide on one key, and whichever was
/// built first would silently swallow the other's divers.
fn tutorial_world_key(seed: u64) -> String {
    format!("tutorial:{seed}")
}

/// Is this key a tutorial world's? The persistence paths ask, because a tutorial world
/// must never be saved and must never be restored.
fn is_tutorial_key(key: &str) -> bool {
    key.starts_with("tutorial:")
}

/// The world above a delve (DG-40). A delve is the party's own, so the world holding it
/// has no overworld in it, is never matched into, listed, saved or restored, and goes
/// with its last diver.
///
/// Keyed by the RUN and not by the seed: two parties who name one seed get two worlds, so
/// neither can fill, queue behind or walk in on the other.
fn delve_world_key(instance_id: &str) -> String {
    format!("delve:{instance_id}")
}

fn is_delve_key(key: &str) -> bool {
    key.starts_with("delve:")
}

fn is_ephemeral_key(key: &str) -> bool {
    is_tutorial_key(key) || is_delve_key(key)
}

impl WorldActor {
    /// Fold the live world down to what §W5 actually stores.
    fn world_save(&self) -> meld_db::WorldSave {
        let delta = WorldDelta {
            shifts: self.shift_log.clone(),
            nodes: self
                .arena
                .resources
                .iter()
                .filter(|n| n.spent_tick > 0 || n.depleted())
                .map(|n| (n.entity_id.clone(), n.remaining, n.spent_tick))
                .collect(),
            chests: self
                .arena
                .chests
                .iter()
                .filter(|c| c.opened)
                .map(|c| (c.entity_id.clone(), c.opened_tick))
                .collect(),
            fallen: self
                .arena
                .fallen
                .iter()
                .map(|f| FallenDto {
                    id: f.entity_id.clone(),
                    kind: f.monster_kind.clone(),
                    x: f.home.x,
                    y: f.home.y,
                    min_x: f.area_min_x,
                    max_x: f.area_max_x,
                    felled_tick: f.felled_tick,
                    pack: f.pack.clone(),
                    pack_x: f.pack_home.x,
                    pack_y: f.pack_home.y,
                    back_row: f.back_row,
                    class: f.encounter_class.clone(),
                    faction: f.faction.clone(),
                })
                .collect(),
            stations: self
                .arena
                .stations
                .iter()
                .filter(|s| s.in_world())
                .map(|s| StationDto {
                    id: s.entity_id.clone(),
                    kind: s.kind.clone(),
                    x: s.position.x,
                    y: s.position.y,
                    elevation: s.elevation,
                    owner: s.owner_player_id.clone(),
                    uses_left: s.uses_left,
                    stock: s.stock.clone(),
                })
                .collect(),
            structures: self
                .arena
                .structures
                .iter()
                .map(|s| StructureDto {
                    id: s.entity_id.clone(),
                    function: s.function.clone(),
                    owner: s.owner_player_id.clone(),
                    x: s.position.x,
                    y: s.position.y,
                    elevation: s.elevation,
                    hp: s.hp,
                    max_hp: s.max_hp,
                    placed_tick: s.placed_tick,
                    build_ticks: s.build_ticks,
                    ore: s.ore.clone(),
                    ore_cost: s.ore_cost,
                })
                .collect(),
        };
        meld_db::WorldSave {
            world_key: self.key.clone(),
            // Stamped by the store, not by the caller — `updated_at` is `now()` in the
            // same statement, so the timestamp cannot disagree with the row it describes.
            updated_at_ms: 0,
            seed: self.arena.seed as i64,
            tick_count: self.tick_count as i64,
            shift_generation: self.shift_generation as i64,
            sections: self.arena.areas.len() as i32,
            delta: serde_json::to_string(&delta).unwrap_or_else(|_| "{}".to_string()),
        }
    }
}

/// Rebuild a hibernated world: regenerate the baseline from the seed, stream the
/// frontier back out, replay every landed Shift, then re-apply what players changed.
///
/// The replay is why the log stores each Shift's *span* and not just its generation:
/// `shift_region` picks the least-recently-disturbed section half the time, and at
/// restore every section exists at once, so re-deriving the span would pick differently
/// than a world that grew into it did. The roll itself still comes from the seed.
/// Where a hand-crafted dungeon entrance (`DG-3`) anchors inside section `[lo, hi]`: a
/// route segment whose own RADIUS falls in that band, returned as the `(p0, p1)` pair
/// [`meld_dungeon_run::place_entrance`] interpolates along.
///
/// ⚠️ **THIS WAS INDEXED BY VERTEX AND IT DELETED EVERY HAND-CRAFTED DUNGEON IN THE GAME.**
/// The old line was `path.get(i)` with `i` a SECTION index, but `push_bent_segment`
/// densifies the bent trail to roughly one vertex per world unit — 171-226 vertices PER
/// SECTION, measured. `path[22]` is therefore not "where section 22 is"; it is the 22nd
/// vertex, 33 units from the hub, while section 22's band sits 2,099 units out. The
/// doorstep guard (`dungeon_min_distance`, 250) then rejected it for being too close, so a
/// wrong-index bug was MASKED by a check doing its job on wrong coordinates and the symptom
/// was silence. Measured across two seeds: **0 of 22 sections could ever place one.** The
/// only dungeon anyone met was the tutorial's deliberate exception, which reads as rarity.
///
/// Prefers the WEB. Its spurs, loops and dead ends are where this kind of dungeon belongs —
/// scattered around the world rather than lined up along the route, which is what makes one
/// a reason to explore instead of a checklist. Falls back to the backbone for a section that
/// weaves no web (a `WG-1` dungeon section does not).
fn entrance_anchor(
    arena: &Arena,
    lo: f64,
    hi: f64,
    fallback: Position,
    seed: u64,
) -> Option<(Position, Position)> {
    let in_band = |q: &Position| {
        let d = (q.x * q.x + q.y * q.y).sqrt();
        d >= lo && d <= hi
    };
    // Derived stream: which segment is picked must not correlate with `place_entrance`'s
    // own dungeon roll, which is taken from `seed` directly.
    let pick = seed ^ 0x9E37_79B9_7F4A_7C15;
    let web: Vec<(Position, Position)> =
        arena.web.iter().copied().filter(|(a, b)| in_band(a) && in_band(b)).collect();
    if !web.is_empty() {
        return Some(web[(pick % web.len() as u64) as usize]);
    }
    let band: Vec<usize> =
        arena.path.iter().enumerate().filter(|(_, q)| in_band(q)).map(|(k, _)| k).collect();
    match band.as_slice() {
        // A section the trail does not visit anchors nothing — better no dungeon than one
        // in the middle of nowhere.
        [] => (fallback.x != 0.0 || fallback.y != 0.0).then_some((fallback, fallback)),
        ks => {
            let k = ks[(pick % ks.len() as u64) as usize];
            let a = arena.path[k];
            Some((a, arena.path.get(k + 1).copied().unwrap_or(a)))
        }
    }
}

/// Rebuild a persisted world from the four integers and the small delta §W5 keeps.
///
/// ⚠️ **THIS IS THE LONGEST WAIT IN THE GAME, AND IT USED TO BE THE SILENT ONE.** It runs
/// the whole generator (`WG-12`'s measured 3.4-4.2 s in release, times up to twelve
/// feasibility re-rolls) and *then* walks the frontier back out and replays the Shift log —
/// strictly more work than a fresh draw. It reported none of it, so a re-dive into a
/// persisted seed showed the descent screen's wordless fallback from the first frame to the
/// last: the exact case where "is this hung?" is most reasonable to ask. `on` is the same
/// observer a fresh draw narrates through, and the baseline pass is forwarded to it verbatim
/// because it is literally the same passes doing the same work.
fn restore_world(
    balance: &Balance,
    save: &meld_db::WorldSave,
    on: &mut dyn FnMut(wr::Generating),
) -> Arena {
    let mut arena =
        Arena::generate_reporting(balance, save.seed as u64, false, None, &mut |stage| {
            on(generating_msg(stage))
        });
    let want = save.sections.max(0) as usize;
    // `ensure_frontier` streams a bounded few per call (a teleport must not explode one
    // tick's work), so ask repeatedly rather than once with a huge reach.
    let mut guard = 0;
    while arena.areas.len() < want && guard < want * 4 + 64 {
        guard += 1;
        let reach = arena.areas.last().map(|a| a.end_x).unwrap_or(0.0);
        arena.ensure_frontier(balance, reach + 1.0);
        // Reported from INSIDE the loop and off `areas.len()` rather than off `guard`: a
        // call streams a bounded few, so the honest count is how much world exists, not how
        // many times we have asked for more.
        on(gen_step("stream", arena.areas.len().min(want) as u32, want as u32, 1));
    }
    let delta: WorldDelta = serde_json::from_str(&save.delta).unwrap_or_default();
    let shifts = delta.shifts.len() as u32;
    for (i, &(generation, first, last)) in delta.shifts.iter().enumerate() {
        // Counted before the skip, or a log full of shifts past the streamed end stalls the
        // bar on a number it will never leave.
        on(gen_step("shift", i as u32 + 1, shifts, 1));
        if first >= arena.areas.len() {
            continue;
        }
        let roll = meld_world::shift::roll(balance, arena.seed, generation);
        let last = last.min(arena.areas.len() - 1);
        arena.apply_shift(balance, &roll, first, last);
    }
    for (id, remaining, spent) in &delta.nodes {
        if let Some(n) = arena.resources.iter_mut().find(|n| &n.entity_id == id) {
            n.remaining = *remaining;
            n.spent_tick = *spent;
        }
    }
    for (id, opened) in &delta.chests {
        if let Some(c) = arena.chests.iter_mut().find(|c| &c.entity_id == id) {
            c.opened = true;
            c.opened_tick = *opened;
        }
    }
    // A creature the world remembers as dead must not also be standing there.
    let dead: std::collections::HashSet<&String> = delta.fallen.iter().map(|f| &f.id).collect();
    arena.monsters.retain(|m| !dead.contains(&m.entity_id));
    // ⚠️ **THE BESTIARY IS CODE AND THIS SAVE IS OLDER THAN IT.** Every other field here
    // already treats the delta as untrusted — a node or chest id that matches nothing is
    // skipped, a shift past the streamed end is skipped — and `fallen` was the one that
    // trusted it, rehydrating a species by string straight into the regrowth bank. A
    // renamed or retired creature then panicked the game loop when it came due, taking the
    // whole world down with it (see `Arena::regrow`). Dropped here as well as guarded there,
    // so the save HEALS instead of carrying a creature that can never stand up again.
    let retired = delta
        .fallen
        .iter()
        .filter(|f| !balance.creature.contains_key(&f.kind))
        .count();
    if retired > 0 {
        // Never silently: a save quietly losing content is how the next one of these goes
        // unnoticed until it is a live outage again.
        tracing::warn!(
            retired,
            "world.persist: dropped banked creatures whose species the bestiary no longer holds"
        );
    }
    arena.fallen = delta
        .fallen
        .iter()
        .filter(|f| balance.creature.contains_key(&f.kind))
        .map(|f| meld_world::Fallen {
            entity_id: f.id.clone(),
            monster_kind: f.kind.clone(),
            home: Position::new(f.x, f.y),
            area_min_x: f.min_x,
            area_max_x: f.max_x,
            pack: f.pack.clone(),
            pack_home: Position::new(f.pack_x, f.pack_y),
            back_row: f.back_row,
            encounter_class: f.class.clone(),
            faction: f.faction.clone(),
            felled_tick: f.felled_tick,
        })
        .collect();
    arena.structures = delta
        .structures
        .iter()
        .map(|s| meld_world::Structure {
            entity_id: s.id.clone(),
            function: s.function.clone(),
            owner_player_id: s.owner.clone(),
            position: Position::new(s.x, s.y),
            elevation: s.elevation,
            hp: s.hp,
            max_hp: s.max_hp,
            placed_tick: s.placed_tick,
            build_ticks: s.build_ticks,
            ore: s.ore.clone(),
            ore_cost: s.ore_cost,
        })
        .collect();
    arena.stations = delta
        .stations
        .iter()
        .map(|s| meld_world::Station {
            entity_id: s.id.clone(),
            kind: s.kind.clone(),
            position: Position::new(s.x, s.y),
            elevation: s.elevation,
            owner_player_id: s.owner.clone(),
            uses_left: s.uses_left,
            stock: s.stock.clone(),
            delve: None,
        })
        .collect();
    arena
}


/// Spend `need` units of one material `class` out of a run's backpack, deepest tier first,
/// **across stacks**. Returns the material kind actually spent.
///
/// Across stacks is the whole point. A harvest channel banks one unit per tick as its OWN
/// `ItemStack` (`advance_harvests` pushes rather than merging), so ore you gathered in the
/// field is six stacks of one — never one stack of six. Both build paths used to look for a
/// SINGLE stack holding the whole cost, which meant a structure costing 6 and a field forge
/// costing 3 were **both unbuildable from ore you had just dug up**, while reporting only
/// "takes 6 ore" to a player who was carrying exactly six.
///
/// One KIND, though, not a mix: a structure records what it was built from so packing it
/// down hands back the same stock, and a refund cannot be split across materials the player
/// no longer has a record of. So the deepest-tier kind whose TOTAL covers the cost wins.
/// Spend `need` units of `class` from the run's backpack. **Delegates to
/// [`crate::building::spend`]** — the same function the build, mend and pack-down paths use,
/// so "sum across stacks, deepest tier first" exists exactly once. It used to be written out
/// here and the field-station path called it, which is fine; what was not fine is that the
/// building handlers each had their own copy of the *selection* half.
fn spend_material(
    run: &mut meld_run::PlayerRun,
    class: meld_proto::materials::MaterialClass,
    need: i32,
) -> Option<String> {
    crate::building::spend(run, class, need)
}


/// The DEV/QA gear tier, read from the environment at the one place that asks for it.
fn dev_gear_tier() -> Option<i32> {
    std::env::var("MELD_GEAR_TIER").ok().and_then(|v| v.trim().parse::<i32>().ok())
}

/// DEV/QA: dress a party as though it were wearing a full six-slot set of tier-`n` insured
/// epics (`MELD_GEAR_TIER`), on top of whatever the Vault actually holds.
///
/// **Applied wherever `gear_bonuses` is written, not just at `form_run`.** It used to be set
/// once when the run formed, and then `flush_gear_loads` — which mirrors the real Vault into
/// the world a tick later — overwrote it with the empty set. So the flag dressed the party
/// for exactly as long as it took the first gear load to land, and every measurement taken
/// through it was of an UNGEARED party wearing the word "geared".
///
/// Measured: at tier 3 a level-28 party's skills did -103 and -127 dressed, and -103 and
/// -127 undressed. Identical to the digit.
fn dress_for_dev(
    balance: &Balance,
    classes: &[CharacterClass],
    gear: Vec<meld_db::GearBonus>,
    // The tier, passed IN rather than read from the environment here. Env belongs at the
    // server boundary (CANON §S's discipline, and every other override in this file obeys
    // it) — and a function that reads a global cannot be tested in parallel with one that
    // sets it, which is a flaky test, which is worse than no test.
    tier: Option<i32>,
) -> Vec<meld_db::GearBonus> {
            // `MELD_GEAR_TIER=<n>` — DEV/QA: dress every hero as if it were wearing a full
    // set of tier-`n` insured epics, without a Vault full of them. The end fight is
    // tuned as a GEAR CHECK, and the difference between a geared and an ungeared
    // party there is 3.5x survivability — so without this the only observable case
    // is the ungeared one, and the number that matters cannot be looked at.
    //
    // Mirrors what `equipped_gear_bonuses` derives from a real six-slot set: one
    // weapon's worth of atk, four armour pieces' worth of def, each carrying two
    // epic stat affixes.
    let gear = match tier {
        Some(tier) if tier > 0 => {
            // DRESS WITH REAL ROLLED GEAR, not with an arithmetic impression of it.
            //
            // This used to synthesise the atk/def a six-piece epic set would total, plus a
            // hand-computed `ward` line, and that was the whole instrument — so it rolled no
            // affixes at all. Which meant a "geared" party measured through this flag could
            // not see a **brand**, a **resist**, a **synergy** or a **class keyword**: every
            // AD-1 mechanic except the two stat numbers was invisible to the one tool the
            // repo tunes gear with. The flag has already been inert once
            // (`flush_gear_loads` overwrote it a tick later) and every number taken through
            // it then was of an undressed party; this is the same failure one layer in — the
            // instrument reporting a figure it was not actually measuring.
            //
            // Now each hero is dressed in six pieces from `rolled_gear`, the same function
            // the Forge crafts with, and their affixes fold through the same
            // `fold_affixes` a real drop uses. Deterministic per (tier, hero, slot), so a
            // repeat run dresses identically.
            //
            // ⚠️ This CHANGES what a given `MELD_GEAR_TIER` is worth, so tables recorded
            // against the old synthetic set are not comparable with tables recorded now.
            let l = &balance.loot;
            let af = &balance.affix;
            tracing::warn!(tier, "MELD_GEAR_TIER: heroes dressed in rolled gear (DEV/QA)");
            // `MELD_GEAR_WARD=<TYPE>` still forces an elemental ward onto every piece — what
            // a player who KNEW what they were walking into would bring. A rolled set may or
            // may not draw a resist, and the apex fight is gated on the elemental half.
            let forced_ward = std::env::var("MELD_GEAR_WARD").ok().and_then(|t| {
                let key = t.trim().to_uppercase();
                meld_proto::enums::DamageType::from_wire(&key).map(|_| key)
            });
            gear.into_iter()
                .enumerate()
                .map(|(i, vault)| {
                    let class = classes.get(i).copied().unwrap_or(CharacterClass::Explorer);
                    let ck = meld_run::class_key(class);
                    let mut b = vault;
                    // A synthetic set has no pieces to displace; loot stacks on it.
                    b.pieces.clear();
                    for slot in meld_proto::equipment::SLOTS {
                        // A two-handed class has no off-hand to fill, so dressing one would
                        // be a piece it could never wear.
                        if slot == "off_hand" && !meld_proto::equipment::has_off_hand(class) {
                            continue;
                        }
                        let seed = hash_str(&format!("devgear-{tier}-{i}-{slot}"));
                        let g = meld_world::rolled_gear(
                            balance, tier, "epic", 0.0, slot, ck, "ashfall", seed,
                        );
                        match slot {
                            "main_hand" => {
                                b.atk += g.atk_bonus;
                                if !g.family.is_empty() {
                                    b.main_hand = Some(g.family.clone());
                                }
                            }
                            "accessory" => b.spd += g.spd_bonus,
                            _ => b.def += g.def_bonus,
                        }
                        if !g.armor_weight.is_empty() {
                            b.armor_weights.push(g.armor_weight.clone());
                        }
                        // The affixes, through the one fold every other path uses.
                        meld_proto::equipment::fold_affixes(&mut b, &g.affixes, Some(class));
                        if let Some(k) = &forced_ward {
                            b.modifiers.push((k.clone(), 0.75));
                        }
                    }
                    // Keep the old flag's guarantee that a dressed set answers for elemental
                    // damage even when the rolls did not hand it an Aegis line.
                    let floor = (af.magnitude_per_tier * tier as f64 * af.count_epic as f64)
                        .round() as i32;
                    b.ward = b.ward.max(floor);
                    // And that a tier-n set is at least as strong as the synthetic one was,
                    // so a run at a given tier is never WEAKER than the recorded tables.
                    let piece = l.gear_atk_per_tier * tier as f64 * l.insured_power_mult;
                    b.atk = b.atk.max(piece.round() as i32);
                    b.def = b.def.max((4.0 * piece).round() as i32);
                    // Say what the dressing actually GRANTED, not just that it happened. A
                    // flag that reports "dressed" while granting only two stat numbers is
                    // how this instrument misled a tuning pass before; the affix-derived
                    // fields are the ones a measurement is usually about.
                    tracing::warn!(
                        hero = i,
                        class = ck,
                        atk = b.atk,
                        def = b.def,
                        ward = b.ward,
                        barrier = b.barrier,
                        regen = b.regen,
                        evasion = b.evasion,
                        brand = ?b.brand,
                        adrenaline = b.adrenaline,
                        focus_slots = b.focus_slots,
                        start_gauge_pct = b.start_gauge_pct,
                        mender_regen_pct = b.mender_regen_pct,
                        dodge_pct = b.dodge_pct,
                        undead_bane_pct = b.undead_bane_pct,
                        tempered_pct = b.tempered_pct,
                        spell_power_pct = b.spell_power_pct,
                        synergies = b.synergies.len(),
                        "MELD_GEAR_TIER: dressed"
                    );
                    b
                })
                .collect()
        }
        _ => gear,
    };
    gear
}

/// One queued request at a field station: everything the DB half needs, decided
/// already by the world half. `owner`/`smith_level` are the STATION's smith — the
/// skill the job is done at — while `requester` is whose gear it is. They are separate
/// fields precisely because they are allowed to be different players, and because the
/// only Vault ever touched is the requester's.
struct SmithJob {
    requester: String,
    owner: String,
    /// Which bench this is: `smith` (a forge) or `alembic` (a still). Empty = the city.
    kind: String,
    smith_level: i32,
    /// Other smiths in the party lending a hand — they widen the yellow.
    crew: i32,
    station_id: String,
    gear_id: String,
    service: String,
    material: String,
    /// The recipe a brew cooks (alembic only).
    recipe: String,
    client_seq: u32,
    /// The heat's quality once it has been struck and graded.
    quality: f64,
}

/// A heat waiting on its blows: the bar the server laid out, and what has landed so far.
struct OpenHeat {
    job: SmithJob,
    heat: meld_world::tempo::Heat,
    strikes: Vec<f64>,
    opened_at: u64,
}

/// A class's name as a player reads it, for a refusal that names who is missing.
fn class_label(c: CharacterClass) -> &'static str {
    match c {
        CharacterClass::Smithwright => "Smithwright",
        CharacterClass::Keeper => "Keeper",
        other => meld_run::class_key(other),
    }
}

/// A placed dungeon entrance in the overworld (DG-3).
struct DungeonEntrance {
    entity_id: String,
    /// The authored dungeon this entrance leads to (`meld_dungeon_content` name).
    dungeon: &'static str,
    position: Position,
}

/// A static dungeon-floor prop as a snapshot entity (DG-3b crude render — walls,
/// doors, exits, etc. mapped onto existing client tags until DG-6b).
/// Where a bench stands, or would (`CL-4`): a spot in the open world, or in a delve floor's
/// cells. See [`WorldActor::bench_site`].
#[derive(Debug, Clone, Copy)]
struct BenchSite {
    pos: Position,
    elevation: u8,
    delve: Option<(u64, usize)>,
}

impl BenchSite {
    /// Whether `bench` stands within `radius` of this spot, in the same place: the same
    /// delve floor, or the open world on the same level.
    fn holds(&self, bench: &meld_world::Station, radius: f64) -> bool {
        bench.delve == self.delve && bench.elevation == self.elevation && bench.position.distance_to(&self.pos) <= radius
    }
}

/// How a fight opens when something ran the party down from behind: an ambush, unless a Rift
/// Knight is along (`CL-4`, Rift-Ready), in which case it is an ordinary rolled opening.
fn caught_from_behind(perks: &wr::Perks) -> meld_battle::Opening {
    if perks.rift_knight_unambushed {
        meld_battle::Opening::Rolled
    } else {
        meld_battle::Opening::Ambush
    }
}

/// Dungeons out-reward open-world chests at equal distance (the risk premium). One number
/// for the chest that is opened and the chest a Shifter weighs before it is (`CL-4`), or the
/// sense would describe a different roll from the one the party gets.
const DUNGEON_CHEST_RICHNESS: i32 = 6;

/// What dungeon chest `chest_id` holds for `pid`: the one roll, both for the chest that is
/// opened and for the one a Shifter weighs.
fn dungeon_chest_reward(
    d: &DungeonInstance,
    balance: &Balance,
    chest_id: &str,
    pid: &str,
) -> Option<meld_dungeon_run::ChestReward> {
    d.resolve_chest(chest_id, balance, DUNGEON_CHEST_RICHNESS, 1.0, d.chest_seed(chest_id, pid))
}

/// The `:weak:<types>` marker a Hunter reads over a delve boss (`CL-4`): every damage type its
/// profile takes more than full damage from, worst first. Read off
/// `creature_damage_modifiers`, the same profile `meld-run` builds the boss's fighter with, so
/// the plate and the fight cannot disagree. Empty when it fears nothing.
fn weak_marker(kind: &str) -> String {
    let mut weak: Vec<(meld_proto::DamageType, f64)> = meld_world::abilities::creature_damage_modifiers(kind)
        .into_iter()
        .filter(|(_, m)| *m > 1.0)
        .collect();
    if weak.is_empty() {
        return String::new();
    }
    weak.sort_by(|a, b| b.1.total_cmp(&a.1));
    let names: Vec<String> = weak.iter().map(|(t, _)| format!("{t:?}").to_lowercase()).collect();
    format!(":weak:{}", names.join(","))
}

fn dungeon_prop(entity_id: String, position: Position, tag: &str) -> wm::SnapshotEntity {
    wm::SnapshotEntity {
        entity_id,
        position,
        velocity: wm::Velocity { x: 0.0, y: 0.0 },
        avatar_state: Some(tag.to_string()),
        level: Some(0),
        ..Default::default()
    }
}

impl WorldActor {
    /// The party id a player belongs to (their run's `party_id`).
    fn party_id_of(&self, player_id: &str) -> Option<u32> {
        self.run
            .runs
            .iter()
            .find(|r| r.player_id == player_id)
            .map(|r| r.party_id)
    }
    /// The battle a party is currently in, if any.
    fn battle_of_party(&self, party_id: u32) -> Option<&BattleSlot> {
        self.battles.iter().find(|b| b.parties.contains(&party_id))
    }
    /// The battle a player is currently in, if any.
    fn battle_of_player(&self, player_id: &str) -> Option<&BattleSlot> {
        let pid = self.party_id_of(player_id)?;
        self.battle_of_party(pid)
    }
    fn battle_by_id(&self, battle_id: &str) -> Option<&BattleSlot> {
        self.battles.iter().find(|b| b.battle_id == battle_id)
    }
    fn battle_by_id_mut(&mut self, battle_id: &str) -> Option<&mut BattleSlot> {
        self.battles.iter_mut().find(|b| b.battle_id == battle_id)
    }
    /// Every party id currently in some battle (union across all slots). Used to
    /// scope overworld snapshots to the players who are still roaming.
    fn parties_in_battle(&self) -> std::collections::HashSet<u32> {
        self.battles.iter().flat_map(|b| b.parties.iter().copied()).collect()
    }
    /// The players (across every merged party) in a given battle.
    /// The players FIGHTING this battle — the ones whose heroes are in it, who earn its
    /// XP, take its loot, and answer for its outcome. Never the audience: a watcher did
    /// not flee, did not clear the dungeon, and is owed nothing.
    fn fighters_of(&self, slot: &BattleSlot) -> Vec<String> {
        self.run
            .runs
            .iter()
            .filter(|r| slot.parties.contains(&r.party_id))
            .map(|r| r.player_id.clone())
            .collect()
    }

    /// Everyone this battle's messages go to: its fighters PLUS anyone watching it
    /// (`SOC-3`). This is the ONE audience funnel — every battle broadcast asks it, so a
    /// watcher gains a new message type the day it is added rather than the day someone
    /// remembers to add them to its call site. (The repo has been bitten twice by the
    /// same rule living in two places; a spectator feed missing one message reads as the
    /// fight freezing.)
    fn audience_of(&self, slot: &BattleSlot) -> Vec<String> {
        let mut who = self.fighters_of(slot);
        // A watcher who has since started their own fight is no longer audience for this
        // one — they are looking at their own screen, and the sweep will drop them this
        // tick. Filter here too so the two can never disagree mid-tick.
        who.extend(
            slot.spectators
                .iter()
                .filter(|pid| self.party_id_of(pid).is_none_or(|p| !slot.parties.contains(&p)))
                .cloned(),
        );
        who
    }

    /// A player's earned overworld class perks (Overworld Class Perks / "party
    /// sense"): class *presence* in the party gates each perk, the shared
    /// `run_level` scales its tier. Defaults (no perks) if the player isn't in
    /// the instance. See [`Self::compute_perks`] and the `[perks]` balance block.
    fn perks_for(&self, pid: &str) -> wr::Perks {
        let Some(classes) = self.party_classes.get(pid) else {
            return wr::Perks::default();
        };
        let run_level = self
            .run
            .runs
            .iter()
            .find(|r| r.player_id == pid)
            .map(|r| r.run_level)
            .unwrap_or(1);
        self.compute_perks(classes, run_level)
    }

    /// Pure mapping from (party classes × run level) → earned perks against the
    /// `[perks]` balance thresholds. A perk stays neutral unless its class is in
    /// the party. Kept deterministic + side-effect-free so it can be unit-tested.
    fn compute_perks(&self, classes: &[CharacterClass], run_level: i32) -> wr::Perks {
        compute_perks(&self.balance.perks, classes, run_level)
    }
}

/// One player's overworld-regen tick: the two sources, the party's HP caps, and which
/// slots are Resonants (the only heroes the walking regen tends).
struct RegenPlan {
    player_id: String,
    own: f32,
    field: f32,
    caps: Vec<i32>,
    healers: Vec<usize>,
}

/// Sub-1 HP banked per source. They are kept apart because they reach different heroes,
/// so a shared remainder would let the field's overflow heal through the Resonant-only
/// rule (and vice versa).
#[derive(Default)]
pub(crate) struct RegenAccum {
    own: f32,
    field: f32,
}

/// Take the whole HP out of an accumulator, leaving the remainder banked.
fn take_whole(acc: &mut f32) -> i32 {
    let whole = acc.floor();
    if whole < 1.0 {
        return 0;
    }
    *acc -= whole;
    whole as i32
}

/// Spend `budget` HP into `hps`, most-wounded living hero first. `eligible` restricts it
/// to those slots (the Resonant-only source); `None` means the whole party.
fn pour_regen(hps: &mut [i32], caps: &[i32], eligible: Option<&[usize]>, mut budget: i32) {
    while budget > 0 {
        let mut best: Option<usize> = None;
        let mut best_deficit = 0;
        for (i, h) in hps.iter().enumerate() {
            if eligible.is_some_and(|e| !e.contains(&i)) {
                continue;
            }
            let cap = caps.get(i).copied().unwrap_or(*h);
            let deficit = cap - *h;
            if *h > 0 && deficit > best_deficit {
                best_deficit = deficit;
                best = Some(i);
            }
        }
        let Some(i) = best else { break };
        hps[i] += 1;
        budget -= 1;
    }
}

/// Pure mapping from (party classes x run level) -> earned perks against the `[perks]`
/// balance thresholds. A perk stays neutral unless its class is in the party. A free
/// function rather than a method because it reads nothing but balance — which is what
/// makes it unit-testable without standing up an instance.
pub(crate) fn compute_perks(
    p: &meld_balance::Perks,
    classes: &[CharacterClass],
    run_level: i32,
) -> wr::Perks {
    {
        let has = |c: CharacterClass| classes.contains(&c);
        let lvl = run_level.max(1);
        let above = |floor: i32| (lvl - floor).max(0) as f32;
        let mut out = wr::Perks::default();
        // Explorer — the lantern, and the MAP. The order whose vision is "a world
        // known" is the one that carries the minimap (docs/lore/factions.md).
        if has(CharacterClass::Explorer) {
            out.explorer_glow = p.explorer_glow_base + p.explorer_glow_per_level * (lvl - 1) as f32;
            if lvl >= p.explorer_map_at {
                out.explorer_map = if lvl >= p.explorer_map_harvest_at {
                    3
                } else if lvl >= p.explorer_map_chests_at {
                    2
                } else {
                    1
                };
                out.explorer_map_radius = p.explorer_map_radius_base
                    + p.explorer_map_radius_per_level * above(p.explorer_map_at);
            }
        }
        // Hunter — the predator's eye. Sizing up prey before committing is the guild's
        // trade, so creature intel belongs to it rather than to the mapmakers.
        if has(CharacterClass::Hunter) {
            out.hunter_intel = if lvl >= p.hunter_intel_atb_at {
                3
            } else if lvl >= p.hunter_intel_hp_at {
                2
            } else if lvl >= p.hunter_intel_level_at {
                1
            } else {
                0
            };
            // Threat sense is the same eye at longer range: what is dangerous before it
            // is in reach. It used to be the Psyker's, where it duplicated this lane and
            // stopped growing at run level 3.
            if lvl >= p.hunter_threat_elites_at {
                out.hunter_threat = if lvl >= p.hunter_threat_aggro_at { 2 } else { 1 };
                out.hunter_reveal_radius = (p.hunter_reveal_base
                    + p.hunter_reveal_per_level * above(p.hunter_threat_elites_at) as f64)
                    as f32;
            }
        }
        // Shifter — Shift-sense. Not a map: a Runner reads the instability a door
        // leaks, and can tell what is worth carrying out before touching it.
        if has(CharacterClass::Shifter) {
            if lvl >= p.shifter_dungeon_at {
                out.shifter_dungeon_radius = p.shifter_dungeon_radius_base
                    + p.shifter_dungeon_radius_per_level * above(p.shifter_dungeon_at);
            }
            out.shifter_item_sense = lvl >= p.shifter_item_sense_at;
            if lvl >= p.shifter_trap_sense_at {
                out.shifter_trap_radius = p.shifter_trap_radius_base
                    + p.shifter_trap_radius_per_level * above(p.shifter_trap_sense_at);
            }
            if lvl >= p.shifter_way_sense_at {
                out.shifter_way_radius = p.shifter_way_radius_base
                    + p.shifter_way_radius_per_level * above(p.shifter_way_sense_at);
            }
        }
        // Psyker — telekinesis. Seeing went to the Hunter and the map is the Explorer's,
        // so what is left for the order of manifestations is a VERB: it reaches out and
        // pins a creature where it stands. Duration and count grow; the cooldown shortens
        // to a floor, because a pin with no gap between uses walks past all content.
        if has(CharacterClass::Psyker) && lvl >= p.psyker_hold_at {
            let over = above(p.psyker_hold_at);
            out.psyker_hold_seconds = (p.psyker_hold_seconds_base
                + p.psyker_hold_seconds_per_level * over)
                .min(p.psyker_hold_seconds_cap);
            out.psyker_hold_cooldown = (p.psyker_hold_cooldown_base
                - p.psyker_hold_cooldown_per_level * over)
                .max(p.psyker_hold_cooldown_floor);
            out.psyker_hold_radius = p.psyker_hold_radius;
            out.psyker_hold_targets = if lvl >= p.psyker_hold_targets_at {
                let step = p.psyker_hold_targets_per_level.max(1);
                (2 + (lvl - p.psyker_hold_targets_at) / step).min(p.psyker_hold_targets_cap) as u8
            } else {
                1
            };
            out.psyker_mind_link = lvl >= p.psyker_mind_link_at;
        }
        // Resonant — overworld regen (HP/sec).
        if has(CharacterClass::Resonant) {
            out.resonant_regen = p.resonant_regen_per_level * lvl as f32;
        }
        // Smithwright — the Foundry's half of MS-1's second ladder. It reads rock at
        // range, raises benches quicker and cheaper than anyone, gets its whole stock
        // back when it packs one up, and its benches outlast other people's.
        if has(CharacterClass::Smithwright) {
            if lvl >= p.smithwright_ore_sense_at {
                out.smithwright_ore_radius = p.smithwright_ore_radius_base
                    + p.smithwright_ore_radius_per_level * above(p.smithwright_ore_sense_at);
            }
            if lvl >= p.smithwright_setup_at {
                out.smithwright_setup_mult = p.smithwright_setup_mult;
                out.smithwright_stock_discount = p.smithwright_stock_discount;
            }
            out.smithwright_pack_full = lvl >= p.smithwright_pack_full_at;
            if lvl >= p.smithwright_bench_uses_at {
                out.smithwright_bench_uses = p.smithwright_bench_uses_bonus;
            }
        }
        // Keeper — the Open Flower's half. It reads growing things at range, takes more
        // from a bed than anyone, and its still is a place the party can actually rest.
        if has(CharacterClass::Keeper) {
            if lvl >= p.keeper_reagent_sense_at {
                out.keeper_reagent_radius = p.keeper_reagent_radius_base
                    + p.keeper_reagent_radius_per_level * above(p.keeper_reagent_sense_at);
            }
            if lvl >= p.keeper_green_thumb_at {
                out.keeper_extra_unit_chance = p.keeper_green_thumb_chance as f32;
            }
            if lvl >= p.keeper_rooted_at {
                out.keeper_field_radius_mult = p.keeper_rooted_radius_mult;
                out.keeper_field_regen_mult = p.keeper_rooted_regen_mult;
            }
            if lvl >= p.keeper_whole_vein_at {
                out.keeper_free_unit_chance = p.keeper_whole_vein_chance as f32;
            }
        }
        // Phoenix Guard — bulwark (shrinks how close creatures chase this party).
        if has(CharacterClass::PhoenixGuard) {
            let mult = 1.0 - p.phoenix_guard_aggro_reduction_per_level * lvl as f64;
            out.phoenix_guard_aggro_mult = mult.max(p.phoenix_guard_aggro_mult_floor) as f32;
        }
        // Iron Hull — the Resonant Wake, and an ear to the ground. The order's etiquette
        // made into overworld verbs: the hum that deters sea beasts deters everything else
        // too, and Hull-Listener Gloop's trick of feeling what swims beneath becomes a
        // creature sense.
        //
        // The deterrent has its OWN field rather than writing the Guard's: a party can hold
        // both orders, and one field would mean whichever arm ran last silently won.
        if has(CharacterClass::IronHull) {
            if lvl >= p.iron_hull_wake_at {
                let mult = 1.0 - p.iron_hull_wake_reduction_per_level * lvl as f64;
                out.iron_hull_aggro_mult = mult.max(p.iron_hull_wake_mult_floor) as f32;
            }
            if lvl >= p.iron_hull_listen_at {
                out.iron_hull_listen_radius = p.iron_hull_listen_radius_base
                    + p.iron_hull_listen_radius_per_level * above(p.iron_hull_listen_at);
                out.iron_hull_hear_radius = p.iron_hull_hear_radius_base
                    + p.iron_hull_hear_radius_per_level * above(p.iron_hull_listen_at);
            }
        }
        if has(CharacterClass::RiftKnight) {
            if lvl >= p.rift_knight_recall_at {
                out.rift_knight_recall_radius = p.rift_knight_recall_radius_base
                    + p.rift_knight_recall_radius_per_level * above(p.rift_knight_recall_at);
            }
            out.rift_knight_unambushed = lvl >= p.rift_knight_unambushed_at;
        }
        out
    }
}

impl WorldActor {
    /// Who can be sent an overworld entity this tick, and how far each of them can see.
    ///
    /// The union of these discs is what [`Self::snapshot_msgs`] materialises; anything
    /// outside every one of them is not built at all. A viewer's reach is the WIDEST of
    /// the ways it has of seeing something — the base interest radius, a Psyker's or an
    /// Iron Hull's mob reveal, a hunt's quarry sense, a crafter's node sense — because
    /// the per-player filters downstream each pick a subset of that, and a pre-cull
    /// tighter than any of them would silently delete an entity a perk had earned.
    ///
    /// Players **in a battle** and players **inside a dungeon** are not viewers: the
    /// first are on the battle screen driven by battle messages, the second get their
    /// own space's snapshot. A tick where every player is one or the other therefore
    /// builds nothing but avatars and the portal, which is the whole point.
    fn snapshot_audience(&self) -> SnapshotAudience {
        let cell = self.balance.world.chunk_size.max(1) as f64;
        let radius = self.balance.world.interest_radius_chunks.max(0) as f64 * cell;
        let in_battle = self.parties_in_battle();
        let mut viewers: Vec<(Position, f64)> = Vec::new();
        // A recipient with no avatar cannot be given a position, and the cull below is
        // positional — so it falls back to building the world, the same way its own
        // per-player filter falls back to sending it. Defensive: a roaming run always
        // has an avatar.
        let mut unbounded = false;
        for r in self.run.runs.iter().filter(|r| !in_battle.contains(&r.party_id)) {
            if self.dungeon_of(&r.player_id).is_some() {
                continue;
            }
            let Some(a) = self.arena.avatar(&r.player_id) else {
                unbounded = true;
                continue;
            };
            let p = self.perks_for(&r.player_id);
            let h = &self.balance.hunt;
            let quarry = match self.quarry.get(&r.player_id) {
                Some(q) if !q.is_empty() => {
                    if p.hunter_intel > 0 {
                        h.quarry_sense_hunter_radius
                    } else {
                        h.quarry_sense_radius
                    }
                }
                _ => 0.0,
            };
            let reach = radius
                .max(p.hunter_reveal_radius as f64)
                .max(p.iron_hull_listen_radius as f64)
                .max(p.smithwright_ore_radius as f64)
                .max(p.keeper_reagent_radius as f64)
                .max(quarry);
            viewers.push((a.position, reach));
        }
        SnapshotAudience { viewers, unbounded }
    }

    fn snapshot_msgs(&mut self) -> Vec<Outgoing> {
        // ⚠️ **NOTHING IS MATERIALISED FOR NOBODY.** This used to build a
        // `SnapshotEntity` — with its `format!` tag — for EVERY creature, obstacle,
        // node, chest and structure in the arena, and only then cull per player. The
        // world streams outward without bound, so that is not a constant cost: measured
        // in release at d1269 (4,940 creatures, 37,076 obstacles) it was **8.9 ms of a
        // 15.0 ms tick**, ten times a second — and it cost the same **8.5 ms while the
        // only player was in a battle and received none of it**, which is exactly the
        // "the world is still streaming while I'm fighting" the report described.
        //
        // So the cull comes FIRST. Everything below is pushed only if some viewer could
        // actually be sent it, at the widest radius that viewer has any way of seeing:
        // the base interest radius, the Psyker/Iron Hull mob reveal, a hunt's quarry
        // sense, and a crafter's node sense. The per-player filters further down are
        // unchanged and still narrower than this, so no player loses an entity — the
        // union is a superset of every individual cull by construction.
        //
        // The remaining per-entity work is one distance test against a handful of
        // viewers, which is nothing beside the string formatting it replaces.
        let cull = self.snapshot_audience();
        let mut entities: Vec<wm::SnapshotEntity> = self
            .arena
            .avatars
            .iter()
            .map(|a| wm::SnapshotEntity {
                entity_id: a.player_id.clone(),
                position: a.position,
                velocity: wm::Velocity { x: 0.0, y: 0.0 },
                avatar_state: Some(a.state.clone()),
                level: Some(a.elevation),
                ..Default::default()
            })
            .collect();
        // Every living creature is a dynamic entity too (movement-world.md:
        // snapshots carry players and monsters). We tag a monster's `avatar_state`
        // as `mob:<kind>:<faction>` so the client can colour/label it by faction;
        // that's distinct from the player states and the `portal` tag below. Slain
        // creatures are dropped from the snapshot.
        // AD-4: a hunt's quarry is force-included in its holder's own snapshot from
        // further out than anyone else sees it, so it can be tracked rather than
        // stumbled upon. Remembered here the way node-sense remembers nodes.
        let mut mob_index: Vec<(usize, Position, &str, &str)> = Vec::new();
        // A bounty MARK exists for one player (AD-4): its index is remembered here so
        // every other player's cull drops it. A contract with your name on it must not be
        // scenery in a stranger's world — or worse, a fight they can watch you lose.
        let mut mark_index: Vec<(usize, String)> = Vec::new();
        // CR-2: which creatures are actually trading blows right now. A clash is an
        // EVENT, not intel, so its marker rides the shared tag rather than a perk gate
        // — you can see a brawl in front of you without a Hunter in the party.
        let clashing: std::collections::HashSet<String> =
            self.arena.clashing().into_iter().map(String::from).collect();
        for m in self
            .arena
            .monsters
            .iter()
            // ⚠️ A BOUNTY MARK IS FORCE-INCLUDED AT ANY DISTANCE, so it must survive the
            // pre-cull unconditionally. Its owner's per-player filter adds it to `marked`
            // with NO distance test at all — a contract with your name on it is tracked
            // wherever it is standing — so culling it here by reach would silently delete
            // the one creature the whole walk out is pointed at, and only for contracts
            // sighted past the interest radius, which is most of them.
            //
            // Materialised for everyone rather than only for its owner: marks are one or
            // two per player, and the `hidden` set below already drops it from every other
            // player's snapshot. Keeping the pre-cull ignorant of WHO is the point — it is
            // a superset filter, and the per-viewer rules stay in one place.
            .filter(|m| !m.defeated && (!m.owner.is_empty() || cull.sees(&m.position)))
        {
            mob_index.push((
                entities.len(),
                m.position,
                m.monster_kind.as_str(),
                m.encounter_class.as_str(),
            ));
            if !m.owner.is_empty() {
                mark_index.push((entities.len(), m.owner.clone()));
            }
            entities.push(wm::SnapshotEntity {
                entity_id: m.entity_id.clone(),
                position: m.position,
                velocity: wm::Velocity { x: 0.0, y: 0.0 },
                // A pinned creature says so, so the party can SEE the opening it paid a
                // cooldown for — an affordance you cannot read is one you will not use.
                avatar_state: Some({
                    // Markers are a SET, appended in order and read as a set by the
                    // client: a pinned creature can also be a quarry (which the
                    // per-viewer cull appends below), and a marker that only survives
                    // when it happens to sort first is a marker that vanishes at random.
                    let mut tag = format!("mob:{}:{}", m.monster_kind, m.faction);
                    // FS-4: WHICH named boss this is, if it is one. A boss overlays a
                    // host creature, so its `monster_kind` is the wildlife it rode in on
                    // — without this the end fight, every Gatekeeper and every bounty
                    // mark ride the wire as `mob:bog_stinger:beast` and draw as ordinary
                    // fauna until you touch them. The one thing the whole walk out is
                    // pointed at was invisible as anything special. `key:value` like the
                    // combatant `statuses` tokens, and read as part of the same set, so
                    // it composes with the markers below.
                    if !m.boss_kind.is_empty() {
                        tag.push_str(&format!(":boss:{}", m.boss_kind));
                    }
                    // How many PARTIES it is sized for, when that is more than one. It rides
                    // the tag rather than a new field for the same reason `boss:` does — and
                    // it has to reach the player BEFORE the touch, because the whole failure
                    // this fixes is walking into a four-party wall with nothing on screen to
                    // say so.
                    if meld_proto::warbands::is_raid(m.expects_parties) {
                        tag.push_str(&format!(":parties:{}", m.expects_parties));
                    }
                    if m.held_for > 0.0 {
                        tag.push_str(":held");
                    }
                    if clashing.contains(&m.entity_id) {
                        tag.push_str(":clash");
                    }
                    tag
                }),
                level: Some(m.elevation),
                // Overworld mob intel (client shows each field only when the
                // viewer's Explorer/Psyker perk unlocks it — see `run.perks`).
                mob_level: Some(m.level),
                hp: Some(m.hp),
                max_hp: Some(m.max_hp),
                encounter_class: Some(m.encounter_class.clone()),
                aggression: Some(m.aggression.clone()),
            });
        }
        // The single deep extraction portal (extraction is otherwise the Town
        // Portal item). Tagged `portal` so the client renders it specially.
        entities.push(wm::SnapshotEntity {
            entity_id: "portal".to_string(),
            position: self.arena.portal,
            velocity: wm::Velocity { x: 0.0, y: 0.0 },
            avatar_state: Some("portal".to_string()),
            level: Some(0),
            ..Default::default()
        });
        // Treasure chests, tagged `chest:<tier>:<open>` (`open` = 0/1) so the client
        // draws unopened vs opened. Opened chests stay in the world (as opened).
        for c in self.arena.chests.iter().filter(|c| cull.sees(&c.position)) {
            entities.push(wm::SnapshotEntity {
                entity_id: c.entity_id.clone(),
                position: c.position,
                velocity: wm::Velocity { x: 0.0, y: 0.0 },
                avatar_state: Some(format!(
                    "chest:{}:{}",
                    c.tier(&self.balance, self.arena.seed),
                    c.opened as u8
                )),
                level: Some(c.elevation),
                ..Default::default()
            });
        }
        // Un-harvested resource nodes, tagged `resource:<kind>` for the client. Their
        // index and material CLASS are remembered so a crafter's node-sense can force
        // them into its own snapshot from further out than anyone else sees them.
        let mut node_index: Vec<(usize, Position, Option<meld_proto::materials::MaterialClass>)> =
            Vec::new();
        for n in self.arena.resources.iter().filter(|n| !n.depleted() && cull.sees(&n.position)) {
            let class = self
                .balance
                .resource
                .get(&n.kind)
                .and_then(|r| meld_proto::materials::material(&r.material))
                .map(|m| m.class);
            node_index.push((entities.len(), n.position, class));
            entities.push(wm::SnapshotEntity {
                entity_id: n.entity_id.clone(),
                position: n.position,
                velocity: wm::Velocity { x: 0.0, y: 0.0 },
                avatar_state: Some(format!("resource:{}", n.kind)),
                level: Some(n.elevation),
                ..Default::default()
            });
        }
        // Player-raised field stations, tagged `station:<kind>:<uses>` so the client can
        // draw the bench and count its remaining jobs in the prompt. A spent station is
        // gone from the snapshot, which is how it reads as used up.
        for st in self.arena.stations.iter().filter(|s| !s.spent() && s.in_world() && cull.sees(&s.position)) {
            entities.push(wm::SnapshotEntity {
                entity_id: st.entity_id.clone(),
                position: st.position,
                velocity: wm::Velocity { x: 0.0, y: 0.0 },
                avatar_state: Some(format!("station:{}:{}", st.kind, st.uses_left)),
                level: Some(st.elevation),
                ..Default::default()
            });
        }
        // Ground loot dropped by creature-vs-creature skirmishes, tagged
        // `loot:<kind>` — walk over it to auto-collect (see `collect_ground_loot`).
        for l in self.arena.ground_loot.iter().filter(|l| cull.sees(&l.position)) {
            entities.push(wm::SnapshotEntity {
                entity_id: l.entity_id.clone(),
                position: l.position,
                velocity: wm::Velocity { x: 0.0, y: 0.0 },
                avatar_state: Some(format!("loot:{}", l.kind)),
                level: None,
                ..Default::default()
            });
        }
        // Impassable biome terrain, tagged `obstacle:<kind>:<radius>` so the client
        // renders each feature at its true size (static, but sent with the snapshot
        // like the other world entities — pragmatic for the slice). Through the chunk
        // grid, so the scan is over the cells the audience can reach rather than over
        // every obstacle the world has ever streamed.
        let cell = self.balance.world.chunk_size.max(1) as f64;
        let grid = self.obstacle_grid.refresh(&self.arena.obstacles, cell);
        let candidates: Vec<u32> = if cull.unbounded {
            (0..self.arena.obstacles.len() as u32).collect()
        } else {
            grid.candidates(&cull.viewers)
        };
        for o in candidates
            .iter()
            .map(|&i| &self.arena.obstacles[i as usize])
            .filter(|o| cull.sees(&o.position))
        {
            entities.push(wm::SnapshotEntity {
                entity_id: o.entity_id.clone(),
                position: o.position,
                velocity: wm::Velocity { x: 0.0, y: 0.0 },
                avatar_state: Some(format!("obstacle:{}:{:.2}", o.kind, o.radius)),
                level: None,
                ..Default::default()
            });
        }
        // Player-built structures (CANON D21/§W3), tagged
        // `structure:<function>:<hp_pct>:<building>` — ONE tag for every function, so a
        // new function needs no new render path and cannot be forgotten by one.
        for st in self.arena.structures.iter().filter(|st| cull.sees(&st.position)) {
            entities.push(wm::SnapshotEntity {
                entity_id: st.entity_id.clone(),
                position: st.position,
                velocity: wm::Velocity { x: 0.0, y: 0.0 },
                avatar_state: Some(format!(
                    "structure:{}:{}:{}",
                    st.function,
                    st.hp_pct(),
                    u8::from(st.building(self.tick_count))
                )),
                level: Some(st.elevation),
                ..Default::default()
            });
        }
        // DG-3: hand-designed dungeon entrances, tagged `entrance:<dungeon>` — walk
        // up to descend (the enter flow lands in the next increment). Pushed before
        // the interest grid so they cull by position like any other entity.
        for e in self.entrances.iter().filter(|e| cull.sees(&e.position)) {
            entities.push(wm::SnapshotEntity {
                entity_id: e.entity_id.clone(),
                position: e.position,
                velocity: wm::Velocity { x: 0.0, y: 0.0 },
                // `entrance:<dungeon>:<bodies>` — how many heroes the doors inside
                // want held on plates at once. A dungeon takes no Town Portal, so a
                // party that learns this on the far side of the maze has wasted the
                // trip; the door says it up front.
                avatar_state: Some(format!(
                    "entrance:{}:{}",
                    e.dungeon,
                    meld_dungeon_content::by_name(e.dungeon)
                        .map(|d| d.bodies_required())
                        .unwrap_or(1)
                )),
                level: Some(0),
                ..Default::default()
            });
        }
        let server_tick = now_ms() as i64;
        // Interest management (CANON §B networking): a player only receives entities
        // within the interest radius (`interest_radius_chunks × chunk_size` tiles) of
        // their own avatar — instead of the whole world every tick, which grew
        // unbounded as the endless world streamed in. This bounds each snapshot (and
        // its per-recipient serialization) to a rolling window around the player.
        // Purely a bandwidth/CPU cull: the server stays authoritative, so nothing
        // gameplay-affecting depends on what a client is sent. The recipient's own
        // avatar and the deep portal (a navigation landmark) are always included.
        //
        // SC-1: the cull runs off a per-tick chunk grid (built once here) so each
        // player's query touches only the cells in range instead of re-scanning the
        // whole entity list — O(sessions × visible) not O(sessions × entities).
        // The same two numbers `snapshot_audience` sized the pre-cull from, so the union
        // it built and the per-player filter below cannot drift apart.
        let cell = self.balance.world.chunk_size.max(1) as f64;
        let radius = self.balance.world.interest_radius_chunks.max(0) as f64 * cell;
        let radius2 = radius * radius;
        // AD-4: which mobs are each player's QUARRY, decided before anything takes `self`
        // mutably (and so before `mob_index`'s borrows end). A Hunter senses one from much
        // further out — the guild's whole trade — but anyone holding a posted hunt knows
        // what they are looking for.
        let quarry_marks: HashMap<String, std::collections::HashSet<usize>> = self
            .run
            .runs
            .iter()
            .filter_map(|r| {
                let targets = self.quarry.get(&r.player_id).filter(|q| !q.is_empty())?;
                let pos = self.arena.avatar(&r.player_id)?.position;
                let h = &self.balance.hunt;
                let reach = if self.perks_for(&r.player_id).hunter_intel > 0 {
                    h.quarry_sense_hunter_radius
                } else {
                    h.quarry_sense_radius
                }
                .max(radius);
                let hits: std::collections::HashSet<usize> = mob_index
                    .iter()
                    .filter(|(_, mpos, kind, class)| {
                        pos.distance_to(mpos) <= reach
                            && targets.iter().any(|t| t.matches(kind, class))
                    })
                    .map(|(i, _, _, _)| *i)
                    .collect();
                (!hits.is_empty()).then(|| (r.player_id.clone(), hits))
            })
            .collect();
        let grid = build_interest_grid(&entities, cell);
        let portal_idx = entities.iter().position(|e| e.entity_id == "portal");
        // Overworld snapshots go to players NOT in any battle. A fighting party is
        // on the battle screen and driven by battle messages instead; when no battle
        // is running, `in_battle` is empty so this sends to everyone.
        let in_battle = self.parties_in_battle();
        let mut out = Vec::new();
        // Taken out for the loop below, which borrows `self` immutably throughout, and put
        // back after it. A player who is not sent a snapshot this tick keeps a stale
        // baseline, which the tick gap turns into a full snapshot next time.
        let mut baselines = std::mem::take(&mut self.snap_baseline);
        // DG-6b: emit the client re-skin cue (`world.dungeon_scene`) on a *transition*
        // only — descend / floor-change / exit. Computed up front (a `&mut self` diff
        // against the last-sent scene) so the snapshot loop below stays an immutable
        // borrow of `self`. All scene deltas precede the snapshots, so a player is in
        // dungeon mode before that space's floor geometry arrives. Purely cosmetic.
        let scene_players: Vec<String> = self
            .run
            .runs
            .iter()
            .filter(|r| !in_battle.contains(&r.party_id))
            .map(|r| r.player_id.clone())
            .collect();
        for pid in &scene_players {
            if let Some(scene) = self.dungeon_scene_delta(pid) {
                out.push(scene);
            }
        }
        for r in self
            .run
            .runs
            .iter()
            .filter(|r| !in_battle.contains(&r.party_id))
        {
            // DG-3b: a player inside a dungeon gets THAT space's snapshot (its floor
            // geometry + occupants), not the overworld cull.
            if let Some((key, floor)) = self.dungeon_of(&r.player_id) {
                let mut view = self.dungeon_view(&r.player_id, key, floor, server_tick);
                if self.delta_players.contains(&r.player_id) {
                    let base = baselines.entry(r.player_id.clone()).or_default();
                    (view.entities, view.removed, view.delta) =
                        base.diff(self.tick_count, std::mem::take(&mut view.entities));
                }
                out.push(out_msg(&r.player_id, &view));
                continue;
            }
            // Avatars are pushed first, in arena order, so an avatar's index in
            // `entities` equals its index in `arena.avatars` — reuse it as `own_idx`.
            let me = self
                .arena
                .avatars
                .iter()
                .enumerate()
                .find(|(_, a)| a.player_id == r.player_id);
            let me_pos = me.map(|(_, a)| a.position);
            let own_idx = me.map(|(i, _)| i);
            // Psyker "Threat Sense": reveal mobs beyond the normal interest radius
            // (dangerous foes sensed at range). Non-mob entities keep the base radius.
            // …and the Iron Hull's ear to the deck feels bodies moving through the ground
            // at its own range. Two orders, one widened cull, so the FURTHER of the two
            // wins rather than whichever is read second — the same reason the two aggro
            // deterrents are combined instead of overwriting each other.
            let mob_radius = {
                let p = self.perks_for(&r.player_id);
                (p.hunter_reveal_radius as f64)
                    .max(p.iron_hull_listen_radius as f64)
                    .max(radius)
            };
            let mob_radius2 = mob_radius * mob_radius;
            // A crafter reads the half of the world its own trade is built on, from
            // further out than the interest radius: the Foundry sees ORE, the Open Flower
            // sees REAGENTS. Force-included the way the portal is, rather than widening
            // the shared cull — a wider cull would show everyone everything.
            let perks = self.perks_for(&r.player_id);
            let sight = |class: &Option<meld_proto::materials::MaterialClass>| -> f64 {
                match class {
                    Some(meld_proto::materials::MaterialClass::Ore) => {
                        perks.smithwright_ore_radius as f64
                    }
                    Some(meld_proto::materials::MaterialClass::Reagent) => {
                        perks.keeper_reagent_radius as f64
                    }
                    _ => 0.0,
                }
            };
            let sensed: Vec<usize> = match me_pos {
                Some(p) if perks.smithwright_ore_radius > 0.0 || perks.keeper_reagent_radius > 0.0 => {
                    node_index
                        .iter()
                        .filter(|(_, pos, class)| {
                            let reach = sight(class);
                            reach > 0.0 && p.distance_to(pos) <= reach
                        })
                        .map(|(i, _, _)| *i)
                        .collect()
                }
                _ => Vec::new(),
            };
            let mut marked = quarry_marks.get(&r.player_id).cloned().unwrap_or_default();
            // Your own mark is always tracked and always yours; everyone else's is not in
            // your world at all.
            let mut hidden: std::collections::HashSet<usize> = std::collections::HashSet::new();
            for (idx, owner) in &mark_index {
                if owner == &r.player_id {
                    marked.insert(*idx);
                } else {
                    hidden.insert(*idx);
                }
            }
            // BLINDED, enforced at the source. A client-side blackout is a suggestion, and a
            // hacked client would simply not honour it — so a blinded party is not SENT the
            // creatures. It still walks into them: `check_touch` runs off server positions and
            // starts the fight regardless, which is the point. You cannot see what is out
            // there, and it can still find you.
            if self
                .hero_afflictions
                .get(&r.player_id)
                .is_some_and(|c| c.iter().flatten().any(|n| n == "blinded"))
            {
                for (i, e) in entities.iter().enumerate() {
                    if e.avatar_state.as_deref().is_some_and(|s| s.starts_with("mob:")) {
                        hidden.insert(i);
                    }
                }
            }
            let culled: Vec<wm::SnapshotEntity> = match me_pos {
                // Grid-indexed interest cull (SC-1): behaviour-identical to the old
                // full scan (own avatar + portal always; mobs at `mob_radius`, the
                // rest at `radius`) but O(visible) via the chunk grid.
                Some(p) => {
                    let mut idxs = interest_visible_indices(
                        &entities, &grid, cell, p.x, p.y, radius2, mob_radius, mob_radius2,
                        own_idx, portal_idx,
                    );
                    idxs.extend(sensed);
                    idxs.extend(marked.iter().copied());
                    // Mind Link (CL-2): a Psyker deep enough keeps its co-op teammates in
                    // the snapshot however far off they are. POSITIONS only — the map is
                    // the Explorer's, so this answers "where are they", never "what do
                    // they see". Force-included like the portal rather than by widening
                    // the shared cull, which would show everyone everybody.
                    if perks.psyker_mind_link {
                        idxs.extend(0..self.arena.avatars.len());
                    }
                    idxs.retain(|i| !hidden.contains(i));
                    idxs.sort_unstable();
                    idxs.dedup();
                    idxs.into_iter()
                        .map(|i| {
                            let mut e = entities[i].clone();
                            // The tag rides this player's OWN copy of the row: the same
                            // creature is not a quarry to the teammate beside them.
                            if marked.contains(&i) {
                                if let Some(st) = e.avatar_state.as_mut() {
                                    st.push_str(":quarry");
                                }
                            }
                            e
                        })
                        .collect()
                }
                // Defensive: a roaming run should always have an avatar; if not, don't
                // cull (send the full set) rather than send an empty world. Someone
                // else's mark is still not theirs to see.
                None => entities
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !hidden.contains(i))
                    .map(|(_, e)| e.clone())
                    .collect(),
            };
            // Tell this session which of ITS OWN inputs this position already contains,
            // so the client can drop those and re-apply only what is still in flight.
            // Read per recipient: the field describes the addressee, not the world.
            let last_input_seq =
                self.arena.avatar(&r.player_id).map(|a| a.last_input_seq).unwrap_or(0);
            let (entities, removed, delta) = if self.delta_players.contains(&r.player_id) {
                let base = baselines.entry(r.player_id.clone()).or_default();
                base.diff(self.tick_count, culled)
            } else {
                (culled, Vec::new(), false)
            };
            out.push(out_msg(
                &r.player_id,
                &wm::Snapshot {
                    server_tick,
                    entities,
                    last_input_seq,
                    delta,
                    removed,
                    fog: None,
                },
            ));
        }
        self.snap_baseline = baselines;
        out
    }

    /// Switch one player between full and delta snapshots. Either way the next snapshot is
    /// full, so a client that just asked is rebuilt from a baseline it is then kept up to
    /// date against.
    fn set_delta_snapshots(&mut self, player_id: &str, delta: bool) {
        self.snap_baseline.remove(player_id);
        if delta {
            self.delta_players.insert(player_id.to_string());
        } else {
            self.delta_players.remove(player_id);
        }
    }

    // --- DG-3b: dungeon subinstances (enter / move / exit + per-space snapshot) ---

    /// Put a freshly formed group straight into the delve `name` (dungeon mode, or
    /// `MELD_DELVE`): exactly the players in `party`, by the ordinary descent, through an
    /// entrance that exists only for the moment of using it.
    fn start_in_delve(&mut self, party: &[String], name: &str) {
        let Some(def) = meld_dungeon_content::by_name(name).filter(|d| d.delve) else {
            tracing::warn!(name, "MELD_DELVE names no delve");
            return;
        };
        let Some(first) = party.first() else { return };
        let Some(position) = self.arena.avatar(first).map(|a| a.position) else { return };
        self.entrances.push(DungeonEntrance {
            entity_id: format!("delve-{first}"),
            dungeon: def.name.as_str(),
            position,
        });
        let at = self.entrances.len() - 1;
        let _ = self.descend(first, at, Some(party));
        self.entrances.remove(at);
        // `MELD_DELVE_FLOOR` (DEV/QA): start where that floor's stair up arrives, or by the
        // vendor of a shop; `:boss` starts beside its boss, to measure the fight alone.
        let named = std::env::var("MELD_DELVE_FLOOR").ok().or_else(|| {
            let boss = std::env::var("MELD_DELVE_BOSS").ok()?;
            let (key, _) = self.dungeon_of(first)?;
            Some(format!("{}:boss", floor_of_boss(self.dungeons[&key].def(), &boss)?))
        });
        if let Some(want) = named {
            self.drop_to_floor(party, &want);
        }
    }

    fn drop_to_floor(&mut self, party: &[String], want: &str) {
        let Some((key, _)) = party.first().and_then(|p| self.dungeon_of(p)) else { return };
        let Some(d) = self.dungeons.get_mut(&key) else { return };
        let grids = &d.def().grids;
        let (want, at_boss) = match want.strip_suffix(":boss") {
            Some(w) => (w, true),
            None => (want, false),
        };
        let Some(floor) = delve_floor_named(grids, want) else {
            tracing::warn!(want, "MELD_DELVE_FLOOR names no floor");
            return;
        };
        let here = |p: &&meld_dungeon_content::Placement| p.floor == floor;
        let vendor = d.def().placements.iter().filter(here).find(|p| matches!(d.def().objects.get(&p.id), Some(ObjectKind::Vendor)));
        let stair = d.def().placements.iter().filter(here).find(|p| p.dir == Some(StairDir::Up));
        let boss = d.def().placements.iter().filter(here).find(|p| matches!(d.def().objects.get(&p.id), Some(ObjectKind::Boss { .. })));
        let pos = match (vendor, stair) {
            _ if at_boss && boss.is_some() => boss.map(|b| meld_dungeon_run::cell_center(b.x - 2, b.y)).unwrap(),
            (Some(v), _) => meld_dungeon_run::cell_center(v.x, v.y + 1),
            (None, Some(s)) => meld_dungeon_run::cell_center(s.x, s.y),
            (None, None) => return,
        };
        for pid in party {
            d.take_stair(pid, floor, pos);
            self.location.insert(pid.clone(), Location::InDungeon { key, floor });
            // The client learns of the floor only out of a fight; a first-tick fight drew on the overworld.
            if at_boss {
                self.battle_immune_until.insert(pid.clone(), now_ms() + BESIDE_BOSS_GRACE_MS);
            }
        }
    }

    /// The highest level among `pid`'s heroes, which a `reach_level` goal reads: one hero
    /// at the level opens the way on (DG-36).
    fn party_floor_level(&self, pid: &str) -> u32 {
        let Some(r) = self.run.runs.iter().find(|r| r.player_id == pid) else { return 0 };
        let slots = self.party_classes.get(pid).map_or(1, |c| c.len().max(1));
        (0..slots)
            .map(|i| r.hero_levels.get(i).copied().unwrap_or(r.start_level).max(1) as u32)
            .max()
            .unwrap_or(1)
    }

    /// DG-13 (CANON D26): keep every delver's party level current for `reach_level`,
    /// run the floors' shared clocks, TPK whoever is still on a floor when its clock
    /// reaches zero, and tell each delver where their floor's goals stand.
    ///
    /// A party in a fight when its clock runs out falls where it stands in that fight.
    fn tick_floor_goals(&mut self, now: u64, effects: &mut Vec<WorldEffect>) -> Vec<Outgoing> {
        let tick_ms = self.balance.battle.tick_ms.max(1);
        let delvers: Vec<String> = self.location.keys().cloned().collect();
        let levels: Vec<(String, u32)> =
            delvers.iter().map(|p| (p.clone(), self.party_floor_level(p))).collect();
        let w = &self.balance.worldgen;
        let waves = meld_dungeon_run::Waves {
            every_secs: w.delve_survive_wave_secs,
            packs: w.delve_survive_wave_packs as usize,
            clear_of: w.delve_respawn_clear_tiles,
        };
        let mut expired = Vec::new();
        for d in self.dungeons.values_mut() {
            for (pid, level) in &levels {
                d.set_party_level(pid, *level);
            }
            expired.extend(d.tick_floor_clocks(now, tick_ms));
            d.send_waves(now, tick_ms, &waves);
        }
        let mut out = Vec::new();
        for pid in expired {
            // In a fight, the party falls where it stands and the fight's own end does
            // the rest: a lone party loses it, and one beside allies is caught here once
            // the fight is over.
            if let Some(slot) = self.battles.iter_mut().find(|b| b.player_combatants.contains_key(&pid)) {
                let cids = slot.player_combatants.get(&pid).cloned().unwrap_or_default();
                slot.battle.fell_where_they_stand(&cids);
                continue;
            }
            let mut fell = Vec::new();
            if let Some(hp) = self.hero_hp.get_mut(&pid) {
                for (slot, h) in hp.iter_mut().enumerate() {
                    if *h > 0 {
                        *h = 0;
                        fell.push((pid.clone(), slot as i32));
                    }
                }
            }
            self.charge_non_battle_falls(&fell);
            out.extend(self.world_death(&pid));
            effects.push(WorldEffect::ReleaseFromRun(pid));
        }
        let heartbeat = now.is_multiple_of(self.balance.worldgen.floor_goal_sync_ticks.max(1));
        let players: Vec<String> = self.run.runs.iter().map(|r| r.player_id.clone()).collect();
        for pid in players {
            let goal = self.floor_goal_of(&pid, now, tick_ms);
            let key = goal.as_ref().map(|g| ww::FloorGoal { remaining_ms: None, ..g.clone() });
            let last = self.floor_goal_sent.get(&pid);
            match (key, goal) {
                (Some(key), Some(goal)) => {
                    let ticking = goal.remaining_ms.is_some();
                    if last != Some(&key) || (ticking && heartbeat) {
                        self.floor_goal_sent.insert(pid.clone(), key);
                        out.push(out_msg(&pid, &goal));
                    }
                }
                _ => {
                    if self.floor_goal_sent.remove(&pid).is_some() {
                        out.push(out_msg(&pid, &ww::FloorGoal::default()));
                    }
                }
            }
        }
        out
    }

    /// Where `pid`'s delve floor goals stand, or `None` off a floor with goals.
    fn floor_goal_of(&self, pid: &str, now: u64, tick_ms: u64) -> Option<ww::FloorGoal> {
        let (key, here) = self.dungeon_of(pid)?;
        let d = self.dungeons.get(&key)?;
        let floor = d.def().last_level(here);
        let goals = d.def().floor_goals(floor);
        let shop = d.def().grids.get(floor).is_some_and(|g| g.shop);
        let (number, level, levels) = place_on_wire(d.def(), here);
        if !goals.any() && !shop {
            return None;
        }
        let short = match goals.reach_level {
            Some(want) => {
                let r = self.run.runs.iter().find(|r| r.player_id == pid)?;
                let names = self.hero_names.get(pid);
                let slots = self.party_classes.get(pid).map_or(1, |c| c.len().max(1));
                let nearest = (0..slots)
                    .map(|i| (i, r.hero_levels.get(i).copied().unwrap_or(r.start_level).max(1) as u32))
                    .max_by_key(|&(i, level)| (level, std::cmp::Reverse(i)));
                nearest
                    .filter(|&(_, level)| level < want)
                    .map(|(i, level)| {
                        let name = names
                            .and_then(|n| n.get(i))
                            .cloned()
                            .unwrap_or_else(|| format!("Hero {}", i + 1));
                        (name, want - level)
                    })
                    .into_iter()
                    .collect()
            }
            None => Vec::new(),
        };
        Some(ww::FloorGoal {
            floor: here as u32,
            boss_beaten: goals.beat_boss.then(|| d.bosses_beaten(floor)),
            reach_level: goals.reach_level,
            survive_ms: goals.survive.map(|s| u64::from(s) * 1000),
            packs_left: goals.clear.then(|| d.packs_left(floor) as u32),
            short,
            time_limit_ms: goals.time_limit.map(|s| u64::from(s) * 1000),
            remaining_ms: d.clock_left(floor, now, tick_ms).map(|t| t * tick_ms),
            way_on_open: d.way_on_open(pid, floor),
            shop,
            number,
            level,
            levels,
        })
    }

    /// Move every delve pack one tick and start the fights the ones that reached a player
    /// hold (DG-19). A player in a fight, or just out of one, is neither seen nor touched.
    fn step_delve_packs(&mut self, now: u64, dt: f64) -> Vec<Outgoing> {
        let w = &self.balance.worldgen;
        let cfg = meld_dungeon_run::PackStep {
            wander_speed: w.delve_pack_wander_speed,
            chase_speed: w.delve_pack_chase_speed,
            leash: w.delve_pack_leash_tiles,
            chase_leash: w.delve_pack_chase_leash_tiles,
            sight: w.delve_pack_sight_tiles,
            rest_ticks: w.delve_pack_rest_ticks,
        };
        let touch = w.delve_pack_touch_tiles;
        let wall = now_ms();
        let keys: Vec<u64> = self.dungeons.iter().filter(|(_, d)| d.def().delve).map(|(k, _)| *k).collect();
        let mut fights: Vec<(String, u64, String, meld_battle::Opening, usize)> = Vec::new();
        let mut waiting: Vec<(String, u64, usize, Position)> = Vec::new();
        for key in keys {
            let frozen: HashSet<String> = self
                .battles
                .iter()
                .filter_map(|b| b.dungeon.as_ref())
                .filter(|db| db.key == key)
                .map(|db| db.cleared_id.clone())
                .collect();
            let free: Vec<(String, usize, Position)> = self.dungeons[&key]
                .occupants()
                .filter(|(pid, _)| {
                    self.battle_of_player(pid).is_none()
                        && !self.battle_immune_until.get(*pid).is_some_and(|until| *until > wall)
                })
                .map(|(pid, o)| (pid.clone(), o.floor, o.pos))
                .collect();
            let facing: HashMap<String, (f64, f64)> =
                self.dungeons[&key].occupants().map(|(pid, o)| (pid.clone(), o.facing)).collect();
            let caught: HashMap<String, meld_battle::Opening> =
                free.iter().map(|(pid, _, _)| (pid.clone(), caught_from_behind(&self.perks_for(pid)))).collect();
            let quarry: Vec<meld_dungeon_run::Quarry> = free
                .iter()
                .map(|(pid, floor, pos)| {
                    let p = self.perks_for(pid);
                    let sight_mult = f64::from(p.phoenix_guard_aggro_mult.min(p.iron_hull_aggro_mult));
                    meld_dungeon_run::Quarry { floor: *floor, pos: *pos, sight_mult }
                })
                .collect();
            waiting.extend(free.iter().map(|(pid, floor, pos)| (pid.clone(), key, *floor, *pos)));
            let Some(d) = self.dungeons.get_mut(&key) else { continue };
            d.step_packs(now, dt, &cfg, &quarry, &frozen);
            let mut taken: HashSet<String> = frozen;
            for (pid, floor, pos) in &free {
                if let Some((id, body)) = d.pack_touching(*floor, *pos, touch) {
                    if taken.insert(id.clone()) {
                        // A pin outranks a hunt, as it does in the open (CL-4): the party
                        // stopped the thing where it stood, so the moment is the party's.
                        // And whose back it was, read off the two facings as in the open:
                        // a delve pack chases whatever it sees, so `hunting` made every
                        // fight down here an ambush and a party never acted first.
                        let hero_facing = facing.get(pid).copied().unwrap_or((0.0, 0.0));
                        let opening = if d.pinned(id, now) {
                            meld_battle::Opening::Surprise
                        } else {
                            match meld_world::approach_of(pos, hero_facing, &body.pos, body.facing) {
                                meld_world::Approach::AtYourBack => {
                                    caught.get(pid).copied().unwrap_or(meld_battle::Opening::Ambush)
                                }
                                meld_world::Approach::AtItsBack => meld_battle::Opening::Surprise,
                                meld_world::Approach::Even => meld_battle::Opening::Rolled,
                            }
                        };
                        fights.push((pid.clone(), key, id.clone(), opening, *floor));
                    }
                }
            }
        }
        let mut out = Vec::new();
        for (pid, key, id, opening, floor) in fights {
            let Some(d) = self.dungeons.get(&key) else { continue };
            let Some(ObjectKind::Spawn { count }) = d.def().objects.get(&id) else { continue };
            let (count, biome, eff) = (*count, d.def().floor_biome(floor).to_string(), d.effective_distance(floor));
            out.extend(self.start_dungeon_battle(
                &pid,
                key,
                DungeonFight { cleared_id: &id, boss_kind: None, count, biome: &biome, eff_dist: eff, floor, opening },
            ));
        }
        // Also here, or a hero standing still beside a boss when the grace ran out never meets it.
        for (pid, key, floor, pos) in waiting {
            if self.battle_of_player(&pid).is_none() {
                out.extend(self.meet_boss(&pid, key, floor, pos).unwrap_or_default());
            }
        }
        out
    }

    /// A second player joins this fight rather than starting another.
    fn being_fought(&self, key: u64, id: &str) -> bool {
        self.battles.iter().filter_map(|b| b.dungeon.as_ref()).any(|b| b.key == key && b.cleared_id == id)
    }

    fn meet_boss(&mut self, pid: &str, key: u64, floor: usize, pos: Position) -> Option<Vec<Outgoing>> {
        let d = self.dungeons.get(&key)?;
        let boss = |id: &str| match d.def().objects.get(id) {
            Some(ObjectKind::Boss { sprite, .. }) if !d.is_active(id) && !self.being_fought(key, id) => {
                Some((id.to_string(), sprite.clone()))
            }
            _ => None,
        };
        let (id, sprite) = if d.def().delve {
            // A few cells off, so it cannot be sidled past, but not through walls or shut doors.
            let reach = self.balance.worldgen.delve_fight_reach;
            let (px, py) = (pos.x.floor() as i64, pos.y.floor() as i64);
            d.def()
                .placements
                .iter()
                .filter(|p| {
                    p.floor == floor && (p.x as i64 - px).abs() <= reach && (p.y as i64 - py).abs() <= reach
                })
                .filter(|p| {
                    let between = meld_dungeon_run::cell_center((px as usize + p.x) / 2, (py as usize + p.y) / 2);
                    d.walkable(floor, between)
                })
                .find_map(|p| boss(&p.id))?
        } else {
            boss(d.object_at(floor, pos)?)?
        };
        let (biome, eff) = (d.def().floor_biome(floor).to_string(), d.effective_distance(floor));
        Some(self.start_dungeon_battle(
            pid,
            key,
            DungeonFight {
                cleared_id: &id,
                boss_kind: Some(sprite.as_str()),
                count: 1,
                biome: &biome,
                eff_dist: eff,
                floor,
                opening: meld_battle::Opening::Rolled,
            },
        ))
    }

    /// Beaten delve packs get up again once their time is out (DG-11).
    fn respawn_delve_packs(&mut self, now: u64) {
        let after = self.balance.worldgen.delve_respawn_secs * 1000;
        let clear_of = self.balance.worldgen.delve_respawn_clear_tiles;
        for dungeon in self.dungeons.values_mut() {
            dungeon.respawn(now, after, clear_of);
        }
    }

    /// Units a fresh node of `kind` holds, by its material's class (`[harvest]`).
    fn node_stock(&self, kind: &str) -> i32 {
        let class = self
            .balance
            .resource
            .get(kind)
            .and_then(|r| meld_proto::materials::material(&r.material))
            .map(|m| m.class.wire())
            .unwrap_or("");
        self.balance.harvest.node_yield(class).0
    }

    /// The dungeon node `entity_id` (`dnode-<id>`), if `pid` stands within reach of it
    /// and it still has something to give.
    fn dungeon_node(&self, pid: &str, entity_id: &str) -> Option<DungeonNode> {
        let (key, floor) = self.dungeon_of(pid)?;
        let d = self.dungeons.get(&key)?;
        let id = entity_id.strip_prefix("dnode-")?;
        let at = d.def().placements.iter().find(|p| p.id == id)?;
        let reach = self.balance.world.interaction_radius_tiles;
        if !matches!(d.def().objects.get(id), Some(ObjectKind::Node))
            || !d.is_present(id)
            || at.floor != floor
            || d.occupant(pid)?.pos.distance_to(&meld_dungeon_run::cell_center(at.x, at.y)) > reach
        {
            return None;
        }
        let kind = meld_world::dungeon_node_kind(d.def().floor_biome(floor), d.node_roll(id));
        let remaining = d.node_remaining(id, self.node_stock(kind));
        (remaining > 0).then_some(DungeonNode { key, id: id.to_string(), kind, remaining })
    }

    fn take_dungeon_node(&mut self, pid: &str, entity_id: &str) -> Option<String> {
        let node = self.dungeon_node(pid, entity_id)?;
        let stock = self.node_stock(node.kind);
        let took = self.dungeons.get_mut(&node.key)?.take_from_node(&node.id, stock);
        took.then(|| node.kind.to_string())
    }

    fn refund_dungeon_node(&mut self, pid: &str, entity_id: &str) {
        let Some((key, _)) = self.dungeon_of(pid) else { return };
        if let (Some(d), Some(id)) = (self.dungeons.get_mut(&key), entity_id.strip_prefix("dnode-")) {
            d.refund_node(id);
        }
    }

    /// The `(key, floor)` of the dungeon a player is in, if any.
    fn dungeon_of(&self, pid: &str) -> Option<(u64, usize)> {
        match self.location.get(pid) {
            Some(Location::InDungeon { key, floor }) => Some((*key, *floor)),
            _ => None,
        }
    }

    /// Deliberate descent (`run.enter_dungeon`): `pid` must be an overworld,
    /// non-fighting player standing within reach of the named entrance. Returns an
    /// error message if not; otherwise enters. Entry is never automatic — you press
    /// to descend, so walking past an entrance never pulls you in.
    fn enter_dungeon_by_id(&mut self, pid: &str, entity_id: &str, seq: u32) -> Vec<Outgoing> {
        if self.dungeon_of(pid).is_some() {
            return vec![error(pid, ErrorCode::InvalidState, "Already in a dungeon.", Some(seq))];
        }
        if self.battle_of_player(pid).is_some() {
            return vec![error(pid, ErrorCode::InvalidState, "Resolve the battle first.", Some(seq))];
        }
        let Some(idx) = self.entrances.iter().position(|e| e.entity_id == entity_id) else {
            return vec![error(pid, ErrorCode::NotFound, "No such dungeon entrance.", Some(seq))];
        };
        let radius = self.balance.world.interaction_radius_tiles;
        let near = self
            .arena
            .avatar(pid)
            .map(|a| a.state == "active" && a.position.distance_to(&self.entrances[idx].position) <= radius)
            .unwrap_or(false);
        if !near {
            return vec![error(pid, ErrorCode::OutOfRange, "Not close enough to the entrance.", Some(seq))];
        }
        self.enter_dungeon(pid, idx)
    }

    /// Descend `pid` into the dungeon behind entrance `entrance_idx`: mint a key,
    /// instantiate the authored dungeon stamped at the entry's overworld distance,
    /// place the player at the entrance cell, and freeze their overworld avatar at
    /// the entry position (restored on exit — you return exactly where you came in).
    fn enter_dungeon(&mut self, pid: &str, entrance_idx: usize) -> Vec<Outgoing> {
        self.descend(pid, entrance_idx, None)
    }

    /// [`Self::enter_dungeon`], with the group that goes in named rather than gathered by
    /// who is standing at the door. A dungeon-mode run is set out on from a shared world's
    /// hub, where whoever else happens to be standing is not part of it.
    fn descend(&mut self, pid: &str, entrance_idx: usize, group: Option<&[String]>) -> Vec<Outgoing> {
        let Some((name, entrance_pos)) = self.entrances.get(entrance_idx).map(|e| (e.dungeon, e.position))
        else {
            return Vec::new();
        };
        // `MELD_DUNGEON=<name>` forces which authored dungeon a descent loads (dev/QA
        // screenshots of a specific dungeon), read only at the server boundary so
        // `meld-world`/`meld-dungeon` stay pure — same spirit as `MELD_BIOME`/`MELD_SEED`.
        let forced = std::env::var("MELD_DUNGEON")
            .ok()
            .and_then(|n| meld_dungeon_content::by_name(&n));
        let Some(def) = forced.or_else(|| meld_dungeon_content::by_name(name)) else {
            return Vec::new();
        };
        let level = self.arena.avatar(pid).map(|a| a.position.distance_floor()).unwrap_or(0);
        let key = self.next_dungeon_key;
        self.next_dungeon_key += 1;
        let seed = descent_seed(
            env_seed("MELD_DELVE_SEED"),
            env_seed("MELD_SEED").is_some(),
            self.arena.seed,
            key,
            now_ms(),
        );
        // `MELD_DELVE_BOSS=<key>` (DEV/QA): the first draw of this delve with that boss.
        let sought = std::env::var("MELD_DELVE_BOSS").ok().filter(|_| def.delve).and_then(|boss| {
            (0..200)
                .map(|seed| (seed, instantiate_dungeon(&self.balance, def, key, seed, level)))
                .find(|(_, d)| floor_of_boss(d.def(), &boss).is_some())
        });
        let (seed, mut dungeon) =
            sought.unwrap_or_else(|| (seed, instantiate_dungeon(&self.balance, def, key, seed, level)));
        tracing::info!(delve = %def.name, seed, key, "delve.descend: replay with MELD_DELVE_SEED");
        dungeon.opened_at = self.tick_count;
        self.dungeons.insert(key, dungeon);
        // The initiator descends, plus any teammate gathered at the entrance — a co-op
        // group of up to 4 enters *together* into one fresh subinstance (design §3;
        // `[ai] join_radius`, same proximity rule as opting into a fight). A dungeon
        // already in progress is not joinable later.
        self.place_in_dungeon(pid, key);
        let join_radius = self.balance.ai.join_radius;
        let mates: Vec<String> = self
            .arena
            .avatars
            .iter()
            .filter(|a| a.player_id != pid && a.state == "active")
            .map(|a| (a.player_id.clone(), a.position))
            .collect::<Vec<_>>()
            .into_iter()
            .filter(|(id, pos)| {
                self.dungeon_of(id).is_none()
                    && match group {
                        Some(g) => g.contains(id),
                        None => pos.distance_to(&entrance_pos) <= join_radius,
                    }
            })
            .map(|(id, _)| id)
            .collect();
        for m in mates {
            self.place_in_dungeon(&m, key);
        }
        if let Some(d) = self.dungeons.get_mut(&key) {
            d.group = d.occupants().count();
        }
        // CL-1: the Shifter is the class whose senses are ABOUT dungeons, so the
        // first descent is what earns it — for everyone who walked in, not just
        // whoever pressed the key.
        let descended: Vec<String> = self
            .arena
            .avatars
            .iter()
            .map(|a| a.player_id.clone())
            .filter(|id| self.dungeon_of(id).map(|(k, _)| k) == Some(key))
            .collect();
        for id in descended {
            self.pending_effects.push(WorldEffect::Milestone {
                player_id: id,
                milestone: meld_proto::unlocks::Milestone::DungeonEntered,
            });
        }
        Vec::new()
    }

    /// Put `pid` inside dungeon `key` at its entrance: add them as an occupant, set
    /// their `Location`, and freeze their overworld avatar at the entry position
    /// (restored on exit — you return exactly where you came in).
    fn place_in_dungeon(&mut self, pid: &str, key: u64) {
        if let Some(d) = self.dungeons.get_mut(&key) {
            d.enter(pid);
        }
        self.location.insert(pid.to_string(), Location::InDungeon { key, floor: 0 });
        if let Some(a) = self.arena.avatar_mut(pid) {
            a.state = "in_dungeon".to_string();
        }
    }

    /// Per-intent step for dungeon movement — `speed × sim_dt`, matching the
    /// overworld so the feel is consistent.
    fn dungeon_step(&self, pid: &str) -> f64 {
        let hz = self.balance.world.overworld_sim_hz.max(1) as f64;
        let speed = self.arena.avatar(pid).map(|a| a.max_speed_tiles_per_sec).unwrap_or(4.0);
        speed / hz
    }

    /// Apply a move intent for a player inside a dungeon: slide-move on their floor,
    /// auto-activate any emitter reached (opens doors/gates), take a stair on
    /// contact, and exit to the overworld on reaching the end-exit.
    fn dungeon_move(&mut self, pid: &str, intent: &wm::MoveIntent) -> Vec<Outgoing> {
        let Some((key, floor)) = self.dungeon_of(pid) else {
            return Vec::new();
        };
        // A delve says which move it has seen, as the overworld does, so the client can
        // walk ahead of the server instead of lurching from one snapshot to the next.
        if self.dungeons.get(&key).is_some_and(|d| d.def().delve) {
            if let Some(a) = self.arena.avatar_mut(pid) {
                a.last_input_seq = intent.input_seq;
            }
        }
        // Moving breaks a gather down here too (only a delve has anything to gather), and
        // raising or packing up a bench (CL-4).
        let mut broke = self.end_harvest(pid, "moved");
        broke.extend(self.end_building(pid, "moved"));
        if !broke.is_empty() {
            return broke;
        }
        let step = self.dungeon_step(pid);
        // Move + activate + stair within one scoped borrow; capture the outcome.
        let (final_floor, final_pos, exiting, cell_changed) = {
            let Some(dj) = self.dungeons.get_mut(&key) else {
                return Vec::new();
            };
            let pre = dj.occupant(pid).map(|o| o.pos);
            let Some(newpos) = dj.try_move(pid, intent.move_dir.x, intent.move_dir.y, step) else {
                return Vec::new();
            };
            dj.activate_at(floor, newpos); // reaching a lever/plate/key/boss opens gated doors
            // `_for` rather than by position: a stair delivers you onto its partner,
            // which is itself a stair, so the plain lookup re-fires it and bounces the
            // player between floors forever.
            let stair = dj.stair_dest_for(pid);
            if let Some((df, dp)) = stair {
                dj.take_stair(pid, df, dp);
            }
            let (ff, fp) = stair.unwrap_or((floor, newpos));
            // Fire an armed trap only on ENTERING a new cell (not while lingering).
            let changed = stair.is_some()
                || pre.is_none_or(|p| (p.x.floor() as i64, p.y.floor() as i64) != (fp.x.floor() as i64, fp.y.floor() as i64));
            // `_for` so the entrance you are standing on the instant you arrive does
            // not throw you straight back out.
            (ff, fp, dj.at_exit_for(pid), changed)
        };
        if final_floor != floor {
            self.location.insert(pid.to_string(), Location::InDungeon { key, floor: final_floor });
        }
        if exiting {
            return self.exit_dungeon(pid, key);
        }
        if self.dungeons.get_mut(&key).is_some_and(|d| d.def().delve && d.clears_floor(pid, floor, final_floor)) {
            if let Some(fact) = self.floor_cleared_fact(key, floor) {
                self.pending_effects.push(WorldEffect::Hunt { player_id: pid.to_string(), fact });
            }
            self.post_delve_floor(pid, key, floor);
            return self.pay_floor_clear(pid, key, floor);
        }
        // DG-3b(3/n): entering the boss's cell starts the boss fight (once, until
        // it's dead — its gated chest unlocks on victory). Guarded to cell-entry.
        if cell_changed {
            // Delve fights hold off while the party gets clear of the last one.
            let delve = self.dungeons.get(&key).is_some_and(|d| d.def().delve);
            let held = delve
                && (self.battle_of_player(pid).is_some()
                    || self.battle_immune_until.get(pid).is_some_and(|until| *until > now_ms()));
            if let Some(started) = (!held).then(|| self.meet_boss(pid, key, final_floor, final_pos)).flatten() {
                return started;
            }
            // DG-10: and walking into a ROOM SPAWN starts an ordinary fight, once, until
            // it is cleared — the same shape as the boss above, which is the point: a
            // dungeon could previously place a boss and nothing else, so "a fight guards
            // this door" and "a BOSS guards this door" were the same sentence.
            // A delve's packs move, so their touch is checked every tick in
            // `step_delve_packs`, not only when the party enters a cell.
            let spawn = self.dungeons.get(&key).filter(|_| !held && !delve).and_then(|d| {
                let id = d
                    .object_at(final_floor, final_pos)
                    .filter(|id| !d.is_active(id) && !self.being_fought(key, id))?
                    .clone();
                match d.def().objects.get(&id) {
                    Some(ObjectKind::Spawn { count }) => Some((id, *count)),
                    _ => None,
                }
            });
            if let Some((spawn_id, count)) = spawn {
                let (biome, eff) = {
                    let d = &self.dungeons[&key];
                    (d.def().floor_biome(final_floor).to_string(), d.effective_distance(final_floor))
                };
                return self.start_dungeon_battle(
                    pid,
                    key,
                    DungeonFight {
                        cleared_id: &spawn_id,
                        boss_kind: None,
                        count,
                        biome: &biome,
                        eff_dist: eff,
                        floor: final_floor,
                        opening: meld_battle::Opening::Rolled,
                    },
                );
            }
        }
        // DG-3b(3/n): an armed trap on the newly-entered cell fires (DG-4a). Damage is
        // scaled to the dungeon's stamped distance and applied to the party; a wipe
        // ends the run in death (back to town, backpack lost).
        let trap_hit = if cell_changed {
            self.dungeons.get_mut(&key).and_then(|d| d.spring_trap(final_floor, final_pos))
        } else {
            None
        };
        if let Some(hit) = trap_hit {
            return self.apply_trap_hit(pid, &hit);
        }
        Vec::new()
    }

    /// Beating a delve floor pays every standing hero a share of their next level (DG-36,
    /// CANON D27). An escape floor pays more the more of its clock was left.
    fn pay_floor_clear(&mut self, pid: &str, key: u64, floor: usize) -> Vec<Outgoing> {
        let tick_ms = self.balance.battle.tick_ms.max(1);
        let w = &self.balance.worldgen;
        let Some(d) = self.dungeons.get(&key) else { return Vec::new() };
        let goals = d.def().floor_goals(floor);
        let speed = match (goals.time_limit, d.clock_left(floor, self.tick_count, tick_ms)) {
            (Some(secs), Some(left)) => {
                let limit = (u64::from(secs) * 1000).div_ceil(tick_ms).max(1);
                let base = w.delve_floor_clear_escape_floor.clamp(0.0, 1.0);
                base + (1.0 - base) * (left as f64 / limit as f64).clamp(0.0, 1.0)
            }
            _ => 1.0,
        };
        let share = w.delve_floor_clear_levels * speed;
        let standing: Vec<usize> = match self.hero_hp.get(pid) {
            Some(hp) => (0..hp.len()).filter(|&i| hp[i] > 0).collect(),
            None => (0..self.party_classes.get(pid).map_or(1, |c| c.len().max(1))).collect(),
        };
        let size = self.party_classes.get(pid).map_or(1, |c| c.len().max(1));
        let balance = self.balance.clone();
        let Some(r) = self.run.runs.iter_mut().find(|r| r.player_id == pid) else { return Vec::new() };
        let old = r.run_level;
        let mut raised = Vec::new();
        for slot in standing {
            let before = r.hero_level(slot);
            let xp = (meld_run::xp_to_next(before, &balance) as f64 * share).round() as i64;
            if r.award_hero_xp(slot, 1, size, xp, &balance) > 0 {
                raised.push((slot, before, r.hero_level(slot)));
            }
        }
        let new = r.run_level;
        for &(slot, _, _) in &raised {
            self.cure_on_level_up(pid, slot);
        }
        let mut out = Vec::new();
        if !raised.is_empty() {
            let heroes = self.hero_level_ups(pid, &raised);
            out.push(out_msg(pid, &wr::LevelUp { new_run_level: new, levels_gained: new - old, heroes }));
        }
        let (synergies, combos) = self.party_depth(pid);
        out.push(out_msg(
            pid,
            &wr::Party {
                heroes: self.party_views(pid),
                synergies,
                combos,
                abilities: self.party_ability_views(pid),
            },
        ));
        out
    }

    /// A delve shop's inn rests the party that pays for it (DG-36, CANON D27): every hero
    /// back to full, the fallen raised, whatever had hold of them gone.
    fn rest_party(&mut self, pid: &str) -> Vec<Outgoing> {
        let full: Vec<i32> = self.party_views(pid).iter().map(|h| h.max_hp).collect();
        self.hero_hp.insert(pid.to_string(), full);
        self.hero_afflictions.remove(pid);
        let (synergies, combos) = self.party_depth(pid);
        vec![out_msg(
            pid,
            &wr::Party {
                heroes: self.party_views(pid),
                synergies,
                combos,
                abilities: self.party_ability_views(pid),
            },
        )]
    }

    /// Trade at a delve shop's vendor (DG-33): what it sells, and a purchase when one is
    /// asked for. Paid in the chits carried this dive, so what is spent here is no longer
    /// at risk and what is bought is.
    fn dungeon_shop(&mut self, pid: &str, req: wr::Shop, seq: u32) -> Vec<Outgoing> {
        let vendor = req.entity_id.strip_prefix("dvendor-").unwrap_or(&req.entity_id).to_string();
        let radius = self.balance.world.interaction_radius_tiles;
        let w = &self.balance.worldgen;
        let Some((key, _)) = self.dungeon_of(pid) else {
            return vec![error(pid, ErrorCode::InvalidState, "Not in a dungeon.", Some(seq))];
        };
        let Some(d) = self.dungeons.get(&key) else {
            return vec![error(pid, ErrorCode::InvalidState, "Not in a dungeon.", Some(seq))];
        };
        let placement = d
            .def()
            .placements
            .iter()
            .find(|p| p.id == vendor && matches!(d.def().objects.get(&p.id), Some(ObjectKind::Vendor)));
        let near = match (placement, d.occupant(pid)) {
            (Some(p), Some(o)) => {
                o.floor == p.floor && o.pos.distance_to(&meld_dungeon_run::cell_center(p.x, p.y)) <= radius
            }
            _ => false,
        };
        let Some(p) = placement.filter(|_| near) else {
            return vec![error(pid, ErrorCode::OutOfRange, "No vendor in reach.", Some(seq))];
        };
        let markup = 1.0 + w.delve_shop_markup_per_depth * d.depth_of_shop(p.floor) as f64;
        let deepest = d.def().grids[..p.floor].iter().rev().find_map(|g| g.levels).map_or(1, |[_, hi]| hi);
        let inn = (w.delve_inn_chits_per_level * f64::from(deepest)).round().max(1.0) as i64;
        let rows: Vec<wr::ShopRow> = std::iter::once(wr::ShopRow { item_kind: wr::INN_REST.to_string(), price: inn })
            .chain(w.delve_shop_stock.iter().filter_map(|k| {
                let price = (self.balance.consumable.price(k)? as f64 * markup).round() as i64;
                Some(wr::ShopRow { item_kind: k.clone(), price })
            }))
            .collect();
        let mut out = Vec::new();
        if req.item_kind.as_deref() == Some(wr::INN_REST) {
            let Some(r) = self.run.run_mut(pid) else {
                return vec![error(pid, ErrorCode::InvalidState, "Not in a run.", Some(seq))];
            };
            if r.chits < inn {
                return vec![error(pid, ErrorCode::InvalidState, "Not enough chits.", Some(seq))];
            }
            r.chits -= inn;
            out.push(out_msg(
                pid,
                &wr::BackpackUpdate { changes: Vec::new(), chits_delta: -inn, gear_added: Vec::new() },
            ));
            out.extend(self.rest_party(pid));
        } else if let Some(kind) = req.item_kind {
            let Some(row) = rows.iter().find(|r| r.item_kind == kind) else {
                return vec![error(pid, ErrorCode::NotFound, "Not for sale here.", Some(seq))];
            };
            if !(1..=99).contains(&req.quantity) {
                return vec![error(pid, ErrorCode::ValidationError, "Buy between 1 and 99.", Some(seq))];
            }
            let cost = row.price * i64::from(req.quantity);
            let Some(r) = self.run.run_mut(pid) else {
                return vec![error(pid, ErrorCode::InvalidState, "Not in a run.", Some(seq))];
            };
            if r.chits < cost {
                return vec![error(pid, ErrorCode::InvalidState, "Not enough chits.", Some(seq))];
            }
            let item = ItemStack {
                item_id: Uuid::now_v7().to_string(),
                item_kind: kind,
                quantity: req.quantity,
                insurance: None,
            };
            r.chits -= cost;
            r.backpack.push(item.clone());
            out.push(out_msg(
                pid,
                &wr::BackpackUpdate {
                    changes: vec![wr::BackpackChange { item, delta: "added".to_string(), cause: "shop".to_string() }],
                    chits_delta: -cost,
                    gear_added: Vec::new(),
                },
            ));
        }
        let chits = self.run.runs.iter().find(|r| r.player_id == pid).map_or(0, |r| r.chits);
        out.push(out_msg(pid, &wr::ShopStock { entity_id: req.entity_id, rows, chits }));
        out
    }

    /// Convert a sprung [`TrapHit`] to HP damage on the stepping player's party and
    /// apply it; a full wipe kills the run (design §5). `severity` (the floor's
    /// effective distance) scales the base `[worldgen] dungeon_trap_damage`.
    fn apply_trap_hit(&mut self, pid: &str, hit: &TrapHit) -> Vec<Outgoing> {
        let base = self.balance.worldgen.dungeon_trap_damage as f64;
        let div = self.balance.world_scaling.stat_mult_base_divisor.max(1.0);
        let dmg = (base * (1.0 + hit.severity as f64 / div)).round() as i32;
        // Who the trap put DOWN, not merely who it hurt — each of those owes the
        // durability tax on its own kit (GR-2), whether or not the party survived.
        let mut fell: Vec<(String, i32)> = Vec::new();
        let wiped = match self.hero_hp.get_mut(pid) {
            Some(hp) => {
                for (slot, h) in hp.iter_mut().enumerate() {
                    if *h > 0 {
                        *h = (*h - dmg).max(0);
                        if *h == 0 {
                            fell.push((pid.to_string(), slot as i32));
                        }
                    }
                }
                hp.iter().all(|h| *h <= 0)
            }
            None => return Vec::new(),
        };
        self.charge_non_battle_falls(&fell);
        if wiped {
            self.world_death(pid)
        } else {
            Vec::new()
        }
    }

    /// End `pid`'s run in death with no battle to end — a sprung dungeon trap, or the
    /// Force blast of a Shift that landed on them (CANON §W2): mirror the
    /// battle-defeat arm for one player — drop them from the dungeon + overworld,
    /// clear the run's haul, report `MemberResult { died }`, and queue the death
    /// durability sink. The Router then releases the session (see `handle_move`).
    fn world_death(&mut self, pid: &str) -> Vec<Outgoing> {
        if let Some((key, _)) = self.dungeon_of(pid) {
            if let Some(d) = self.dungeons.get_mut(&key) {
                d.remove(pid);
                if d.is_empty() {
                    self.dungeons.remove(&key);
                    self.close_delve_benches(key);
                }
            }
        }
        self.location.remove(pid);
        self.arena.avatars.retain(|a| a.player_id != pid);
        let mut out = Vec::new();
        let charged = self.durability_charged.contains(pid);
        if let Some(r) = self.run.runs.iter_mut().find(|r| r.player_id == pid) {
            let mut lost = r.backpack.clone();
            lost.extend(r.pouches.iter().flatten().cloned());
            let (run_id, lost_chits) = (r.run_id.clone(), r.chits);
            r.result = Some(RunResult::Died);
            r.backpack.clear();
            for pouch in r.pouches.iter_mut() {
                pouch.clear();
            }
            r.looted_gear.clear();
            r.chits = 0;
            out.push(out_msg(
                pid,
                &wr::MemberResult {
                    run_id,
                    player_id: pid.to_string(),
                    result: RunResult::Died,
                    max_distance_reached: 0,
                    banked: None,
                    lost: Some(lost),
                    chits: lost_chits,
                    gear_banked: vec![],
                    durability_loss_applied: charged,
                },
            ));
        }
        let _ = self.db_writes.send(DbWrite::Death(pid.to_string()));
        out
    }

    /// Charge the durability tax for heroes a NON-BATTLE blow just put down (GR-2):
    /// a dungeon trap, or the Force blast of a Shift. Those are the only two ways a
    /// hero dies with no battle to end, so there is no engine fall counter to read —
    /// but it is the same tax, and it goes through the same write for the same reason
    /// the engine counts falls in one place.
    fn charge_non_battle_falls(&mut self, fell: &[(String, i32)]) {
        for (pid, slot) in fell {
            let _ = self.db_writes.send(DbWrite::HeroFalls(pid.clone(), *slot, 1));
            self.durability_charged.insert(pid.clone());
        }
    }

    /// Whether `pid`'s run has ended (result recorded) — the Router uses this after
    /// a dungeon move to release a player who just died to a trap.
    fn run_ended(&self, pid: &str) -> bool {
        self.run.runs.iter().any(|r| r.player_id == pid && r.result.is_some())
    }

    /// The fact of floor `floor` of delve `key` just having been finished.
    fn floor_cleared_fact(&self, key: u64, floor: usize) -> Option<HuntFact> {
        let d = self.dungeons.get(&key)?;
        let mark = DelveMark::of(d, d.def().depth_of(floor), self.tick_count);
        let escape = d.def().floor_goals(floor).time_limit.is_some();
        tracing::info!(delve = %mark.delve, depth = mark.depth, ticks = mark.ticks, "delve floor cleared");
        Some(HuntFact::FloorCleared { mark, escape })
    }

    /// AD-6: put floor `floor` of delve `key`, just finished by `pid`, up for the boards.
    /// It stands from here on, whatever becomes of the run.
    fn post_delve_floor(&mut self, pid: &str, key: u64, floor: usize) {
        let Some(d) = self.dungeons.get(&key) else { return };
        if !meld_proto::delves::DELVES.iter().any(|delve| delve.key == d.name()) {
            return;
        }
        let def = d.def();
        let depth = def.depth_of(floor);
        let posting = meld_db::DelvePosting {
            depth: depth as i32,
            ticks: self.tick_count.saturating_sub(d.opened_at) as i64,
            group_size: d.group.max(1) as i32,
            classes: self
                .party_classes
                .get(pid)
                .map(|c| c.iter().map(|&c| meld_run::class_key(c).to_string()).collect())
                .unwrap_or_default(),
        };
        self.pending_effects.push(WorldEffect::DelveFloor {
            player_id: pid.to_string(),
            delve: d.name().to_string(),
            posting,
            last_floor: depth == def.depth_of(def.grids.len().saturating_sub(1)),
        });
    }

    /// What `pid` walking out of delve `key` amounts to, held until the haul is banked:
    /// a death on the way is no homecoming.
    fn delve_homecoming(&mut self, pid: &str, key: u64) -> Vec<HuntFact> {
        let by_exit = self.dungeons.get_mut(&key).and_then(|d| d.clears_by_exit(pid));
        if let Some(floor) = by_exit {
            self.post_delve_floor(pid, key, floor);
        }
        let mut facts: Vec<HuntFact> =
            by_exit.and_then(|floor| self.floor_cleared_fact(key, floor)).into_iter().collect();
        if let Some(d) = self.dungeons.get(&key) {
            let mark = DelveMark::of(d, d.deepest_cleared(pid), self.tick_count);
            tracing::info!(delve = %mark.delve, depth = mark.depth, ticks = mark.ticks, "delve left");
            facts.push(HuntFact::DelveExtracted(mark));
        }
        facts
    }

    /// Leave a dungeon: drop the occupant (despawning the instance if now empty —
    /// per-entry fresh), clear the location, and un-freeze the overworld avatar,
    /// which is still parked at the entry position.
    fn exit_dungeon(&mut self, pid: &str, key: u64) -> Vec<Outgoing> {
        if self.dungeons.get(&key).is_some_and(|d| d.def().delve) {
            let facts = self.delve_homecoming(pid, key);
            self.delve_homecomings.insert(pid.to_string(), facts);
        }
        if let Some(d) = self.dungeons.get_mut(&key) {
            // DG-12: a delve is a whole run, so its way out is the way home, haul banked.
            if d.def().delve {
                self.extraction.insert(
                    pid.to_string(),
                    Extraction { completes_at: now_ms(), method: "delve".to_string() },
                );
            }
            d.remove(pid);
            if d.is_empty() {
                self.dungeons.remove(&key);
                self.close_delve_benches(key);
            }
        }
        self.location.remove(pid);
        if let Some(a) = self.arena.avatar_mut(pid) {
            a.state = "active".to_string();
        }
        Vec::new()
    }

    /// DG-6b: the `world.dungeon_scene` re-skin cue for `pid`, emitted only when it
    /// changed since we last told them — on descend (`active`, with the floor's biome
    /// theme + grid bounds), on a floor change, and on exit/death (`!active`). Returns
    /// `None` when unchanged (the common per-tick case). Purely presentational: it
    /// lets the client swap ground/sky and ring the play area with a biome enclosure
    /// so no overworld shows; the authoritative floor is still the `Snapshot` walls.
    fn dungeon_scene_delta(&mut self, pid: &str) -> Option<Outgoing> {
        let desired: (bool, usize) = match self.dungeon_of(pid) {
            Some((_, floor)) => (true, floor),
            None => (false, 0),
        };
        // First time we've seen this player AND they're in the overworld ⇒ the client
        // already looks like the overworld; say nothing.
        let last = self.dungeon_scene_sent.get(pid).copied();
        if last == Some(desired) || (last.is_none() && !desired.0) {
            return None;
        }
        self.dungeon_scene_sent.insert(pid.to_string(), desired);
        let (theme, width, height) = if desired.0 {
            self.dungeon_of(pid)
                .and_then(|(key, floor)| {
                    let def = self.dungeons.get(&key)?.def();
                    let g = def.grids.get(floor)?;
                    Some((def.floor_biome(floor).to_string(), g.width as u32, g.height as u32))
                })
                .unwrap_or_default()
        } else {
            (String::new(), 0, 0)
        };
        let dungeon = self.dungeon_of(pid).and_then(|(key, _)| self.dungeons.get(&key));
        let delve = dungeon.is_some_and(|d| d.def().delve);
        let (number, level, levels) = dungeon.map_or((0, 0, 0), |d| place_on_wire(d.def(), desired.1));
        Some(out_msg(
            pid,
            &ww::DungeonScene {
                active: desired.0,
                theme,
                floor: desired.1 as u32,
                width,
                height,
                delve,
                number,
                level,
                levels,
            },
        ))
    }

    /// Build the snapshot for a player inside a dungeon floor. The floor is mapped
    /// onto existing entity tags so the client shows the space: occupants as avatars,
    /// walls + closed doors as obstacles, the end-exit as a portal, chests and the
    /// boss as their usual tags. The client re-skins the surround from the paired
    /// `world.dungeon_scene` cue (see `dungeon_scene_delta`). No interest cull (a
    /// floor is small).
    /// How bright a party's lantern is, in units of the base lantern: 0 with no Explorer,
    /// 1 at level 1, climbing with level.
    fn lantern_units(&self, perks: &wr::Perks) -> f64 {
        let base = self.balance.perks.explorer_glow_base as f64;
        if base > 0.0 { perks.explorer_glow as f64 / base } else { 0.0 }
    }

    /// How far `pid` sees on a delve floor (DG-20), in cells: further with an Explorer's
    /// lantern, and only as far as a dark floor allows.
    fn delve_sight(&self, pid: &str, key: u64, floor: usize) -> f64 {
        let wg = &self.balance.worldgen;
        let lantern = self.lantern_units(&self.perks_for(pid));
        let dark = self
            .dungeons
            .get(&key)
            .and_then(|d| d.def().grids.get(floor))
            .is_some_and(|g| g.dark);
        if dark {
            wg.dungeon_dark_sight + lantern * wg.dungeon_dark_lantern_mult
        } else {
            wg.delve_sight_tiles + lantern * wg.delve_lantern_sight_mult
        }
    }

    /// Every delve floor's explored set grows by what its occupants can see (DG-20), and by
    /// the ways off it a Shifter can feel (`CL-4`).
    fn reveal_delves(&mut self) {
        let eyes: Vec<(u64, usize, Position, f64, f64)> = self
            .dungeons
            .iter()
            .filter(|(_, d)| d.def().delve)
            .flat_map(|(key, d)| d.occupants().map(move |(pid, o)| (*key, pid.clone(), o.floor, o.pos)))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|(key, pid, floor, pos)| {
                let ways = f64::from(self.perks_for(&pid).shifter_way_radius);
                (key, floor, pos, self.delve_sight(&pid, key, floor), ways)
            })
            .collect();
        for (key, floor, pos, sight, ways) in eyes {
            if let Some(d) = self.dungeons.get_mut(&key) {
                d.reveal(floor, pos, sight);
                if ways > 0.0 {
                    d.sense_ways(floor, pos, ways);
                }
            }
        }
    }

    #[cfg(test)]
    fn dungeon_snapshot(&self, pid: &str, key: u64, floor: usize, server_tick: i64) -> Outgoing {
        out_msg(pid, &self.dungeon_view(pid, key, floor, server_tick))
    }

    fn dungeon_view(&self, pid: &str, key: u64, floor: usize, server_tick: i64) -> wm::Snapshot {
        let mut entities: Vec<wm::SnapshotEntity> = Vec::new();
        // Shifter trap sense: armed traps within the Runner's radius are revealed.
        // Server-side, because whether a trap is armed is authoritative state and a
        // client that could see every trap by asking would be a client that cheats.
        let perks = self.perks_for(pid);
        let trap_radius = perks.shifter_trap_radius as f64;
        // CL-4: the rest of what a party's classes read on a delve floor. Each is the
        // server's to decide, for the reason the trap sense is: a tag the client was sent
        // and merely declined to draw is a tag a patched client draws.
        let hear_radius = perks.iron_hull_hear_radius as f64;
        let prey_sense = perks.hunter_intel > 0;
        let tick = self.tick_count;
        // Drawn by a perk rather than by sight, so the sight culls below let them through.
        let mut sensed: HashSet<String> = HashSet::new();
        // DG-10: on an UNLIT floor the party is only sent what it can see. A cull rather
        // than a shader, for the same reason blindness is one — a client told everything
        // and merely declining to draw it is a client that can be patched. The Explorer's
        // lantern is the answer to a dark floor, and it buys RADIUS.
        let dark_sight = self
            .dungeons
            .get(&key)
            .and_then(|d| d.def().grids.get(floor))
            .filter(|g| g.dark)
            .map(|_| {
                self.balance.worldgen.dungeon_dark_sight
                    + self.lantern_units(&perks) * self.balance.worldgen.dungeon_dark_lantern_mult
            });
        let sensed_from = self
            .dungeons
            .get(&key)
            .and_then(|d| d.occupants().find(|(o, _)| *o == pid).map(|(_, occ)| occ.pos));
        // DG-20: on a delve floor the party is sent the layout it has explored, and what
        // stands on the floor only where one of it can see now. Server-side for the same
        // reason the dark floor is: a client told everything can be patched to draw it.
        let in_sight: Option<HashSet<(usize, usize)>> = self.dungeons.get(&key).filter(|d| d.def().delve).map(|d| {
            d.occupants()
                .filter(|(_, o)| o.floor == floor)
                .flat_map(|(opid, o)| d.sight(floor, o.pos, self.delve_sight(opid, key, floor)))
                .collect()
        });
        let seen = |x: usize, y: usize| in_sight.as_ref().is_none_or(|s| s.contains(&(x, y)));
        let known = |x: usize, y: usize| {
            seen(x, y) || self.dungeons.get(&key).is_some_and(|d| d.explored(floor, x, y))
        };
        let cell_under = |p: Position| (p.x.max(0.0) as usize, p.y.max(0.0) as usize);
        if let Some(d) = self.dungeons.get(&key) {
            let def = d.def();
            for (opid, occ) in d.occupants() {
                if occ.floor != floor {
                    continue;
                }
                entities.push(wm::SnapshotEntity {
                    entity_id: opid.clone(),
                    position: occ.pos,
                    velocity: wm::Velocity { x: 0.0, y: 0.0 },
                    avatar_state: Some(if self.battle_of_player(opid).is_some() { "in_battle" } else { "active" }.to_string()),
                    level: Some(0),
                    ..Default::default()
                });
            }
            // CL-4: a bench the party raised on this floor, in the tag the open world uses,
            // so the client draws it and offers its work the same way.
            for st in self.arena.stations.iter().filter(|s| !s.spent() && s.delve == Some((key, floor))) {
                entities.push(dungeon_prop(
                    st.entity_id.clone(),
                    st.position,
                    &format!("station:{}:{}", st.kind, st.uses_left),
                ));
            }
            // DG-10: pushable blocks, drawn where they STAND rather than where the grid
            // authored them — they are the one piece of dungeon geometry that moves, so
            // reading them off the cell would draw yesterday's puzzle.
            for (id, (bf, bx, by)) in d.block_positions() {
                if bf == floor && known(bx, by) {
                    entities.push(dungeon_prop(
                        format!("dblock-{id}"),
                        Position::new(bx as f64 + 0.5, by as f64 + 0.5),
                        "obstacle:dungeon_block:0.5",
                    ));
                }
            }
            if let Some(grid) = def.grids.get(floor) {
                for y in 0..grid.height {
                    for x in 0..grid.width {
                        let cell = grid.at(x, y);
                        // A pack is placed on a cell nobody may have seen, and can be heard
                        // from there (CL-4); the Spawn arm decides by where its body is.
                        let audible = hear_radius > 0.0
                            && cell.object.as_ref().is_some_and(|id| matches!(def.objects.get(id), Some(ObjectKind::Spawn { .. })));
                        if !known(x, y) && !audible {
                            continue;
                        }
                        let pos = Position::new(x as f64 + 0.5, y as f64 + 0.5);
                        if cell.tile == Tile::Wall {
                            entities.push(dungeon_prop(format!("dwall-{floor}-{x}-{y}"), pos, "obstacle:dungeon_wall:0.5"));
                            continue;
                        }
                        let Some(id) = &cell.object else { continue };
                        match def.objects.get(id) {
                            Some(k) if k.is_barrier() && !d.is_open(id) => {
                                entities.push(dungeon_prop(format!("ddoor-{id}"), pos, "obstacle:dungeon_door:0.5"));
                            }
                            Some(ObjectKind::Chest { .. }) if d.is_present(id) && seen(x, y) => {
                                let opened = def.delve && d.is_opened(id);
                                let mut tag = format!("chest:1:{}", u8::from(opened));
                                // CL-4: a Shifter checks the weight. The roll is the one
                                // opening it will make for THIS player, so it is exact.
                                if def.delve && perks.shifter_item_sense && !opened {
                                    let gear = dungeon_chest_reward(d, &self.balance, id, pid)
                                        .and_then(|r| r.rolled)
                                        .and_then(|l| l.gear)
                                        .map_or_else(|| "none".to_string(), |g| g.rarity);
                                    tag.push_str(&format!(":gear:{gear}"));
                                }
                                entities.push(dungeon_prop(format!("dchest-{id}"), pos, &tag));
                            }
                            Some(ObjectKind::Node) if d.is_present(id) && seen(x, y) => {
                                let kind = meld_world::dungeon_node_kind(def.floor_biome(floor), d.node_roll(id));
                                if d.node_remaining(id, self.node_stock(kind)) > 0 {
                                    let tag = format!("resource:{kind}");
                                    entities.push(dungeon_prop(format!("dnode-{id}"), pos, &tag));
                                }
                            }
                            Some(ObjectKind::Vendor) => {
                                entities.push(dungeon_prop(format!("dvendor-{id}"), pos, "vendor"));
                            }
                            Some(ObjectKind::Boss { sprite, .. }) if !d.is_active(id) && seen(x, y) => {
                                // A dungeon boss carries its authored sprite in the KIND
                                // slot (its art is its identity down here), and names
                                // itself with the same `boss:` token the overworld uses
                                // when that sprite is one of the ten (FS-4) — so the
                                // plate and the sprite come from one rule in both venues.
                                // Bespoke art that is not a named boss stays untitled
                                // rather than being labelled a guess.
                                let mut tag = format!("mob:{sprite}:hostile");
                                if meld_proto::bosses::is_boss(sprite) {
                                    tag.push_str(&format!(":boss:{sprite}"));
                                }
                                // CL-4: a Hunter reads what it is weak to before the fight,
                                // off the same profile the fight builds it with.
                                if prey_sense {
                                    tag.push_str(&weak_marker(sprite));
                                }
                                let mut boss = dungeon_prop(format!("dboss-{id}"), pos, &tag);
                                boss.mob_level = grid.levels.map(|[_, hi]| hi as i32);
                                entities.push(boss);
                            }
                            // DG-10: a room's guards, drawn as the biome creatures they
                            // ARE so the party can see what is keeping the door before
                            // walking into it. Gone once the room is cleared — a fight
                            // already won must not still be standing there.
                            //
                            // The kind is resolved the same way `dungeon_creature` picks
                            // it, so what you see is what you fight. A tag nothing renders
                            // is a token that does not exist to the player, and an
                            // invisible mandatory encounter is worse than none.
                            Some(ObjectKind::Spawn { count }) if !d.is_active(id) => {
                                let n = (*count).max(1) as usize;
                                let pos = match d.pack(id) {
                                    Some(body) if def.delve => body.pos,
                                    _ => pos,
                                };
                                let (px, py) = cell_under(pos);
                                let heard = def.delve
                                    && hear_radius > 0.0
                                    && sensed_from.is_some_and(|from| from.distance_to(&pos) <= hear_radius);
                                if !seen(px, py) && !heard {
                                    continue;
                                }
                                let pinned = def.delve && d.pinned(id, tick);
                                let group = (def.delve && prey_sense).then(|| {
                                    let mut kinds: Vec<&str> = (0..n)
                                        .map(|i| {
                                            meld_world::dungeon_creature_kind(def.floor_biome(floor), d.roster_index(id, i))
                                        })
                                        .collect();
                                    kinds.dedup();
                                    kinds.sort_unstable();
                                    kinds.dedup();
                                    format!(":group:{n}:kinds:{}", kinds.join(","))
                                });
                                // A delve shows one monster for the whole group: its
                                // strongest, so the level on its plate promises no less
                                // than the fight holds.
                                let drawn = if def.delve {
                                    let lead = (0..n)
                                        .max_by_key(|&i| d.creature_level(floor, id, i))
                                        .unwrap_or(0);
                                    lead..lead + 1
                                } else {
                                    0..n
                                };
                                for i in drawn {
                                    let kind = meld_world::dungeon_creature_kind(
                                        def.floor_biome(floor),
                                        d.roster_index(id, i),
                                    );
                                    // Fanned around the cell rather than stacked on its
                                    // centre: `count` bodies drawn at one point read as
                                    // ONE creature, which is the whole fact the party
                                    // needs before deciding to walk in. The fight still
                                    // triggers off the cell, so this is presentation.
                                    let a = std::f64::consts::TAU * i as f64 / n as f64;
                                    let r = if n > 1 && !def.delve { 0.30 } else { 0.0 };
                                    let at = Position::new(
                                        pos.x + r * a.cos(),
                                        pos.y + r * a.sin(),
                                    );
                                    let mut tag = format!("mob:{kind}:hostile");
                                    if pinned {
                                        tag.push_str(":held");
                                    }
                                    if let Some(g) = &group {
                                        tag.push_str(g);
                                    }
                                    let mut body = dungeon_prop(format!("dspawn-{id}-{i}"), at, &tag);
                                    if !seen(px, py) {
                                        sensed.insert(body.entity_id.clone());
                                    }
                                    body.mob_level = d.creature_level(floor, id, i).map(|l| l as i32);
                                    entities.push(body);
                                }
                            }
                            // Stairs were never sent, so nothing downstream could see
                            // them: not the client, and not a player trying to find
                            // the way down. A floor's exit being invisible is a bug
                            // whether a human or a bot is looking for it.
                            // A pad you cannot see is a pad you step on by accident, and
                            // a ONE-WAY one is the most consequential cell on the floor.
                            // Drawn as a stair, which is the nearest thing the client
                            // already renders — "something here moves you".
                            Some(ObjectKind::Teleporter { .. }) => {
                                entities.push(dungeon_prop(
                                    format!("dpad-{floor}-{id}-{x}-{y}"),
                                    pos,
                                    "stair",
                                ));
                            }
                            Some(ObjectKind::Stair) => {
                                entities.push(dungeon_prop(
                                    format!("dstair-{floor}-{id}"),
                                    pos,
                                    "stair",
                                ));
                            }
                            // An ARMED trap the Runner can read from here. A disarmed
                            // one is furniture and stays unmarked.
                            // Armed, and either the Runner reads it from here or the
                            // party already FOUND it (stepped on it, or tried to defuse
                            // it). Without the second clause a party with no Runner never
                            // saw a trap at all — not even one that had just hit them —
                            // so a corridor was a memory test and DG-9's disarm was
                            // Shifter-only in practice. A disarmed trap is furniture and
                            // stays unmarked either way.
                            Some(ObjectKind::Trap { kind, .. })
                                if seen(x, y)
                                    && d.trap_state(id) == Some(meld_dungeon_run::TrapState::Armed)
                                    && (d.trap_found(id)
                                        || (trap_radius > 0.0
                                            && sensed_from.is_some_and(|from| {
                                                from.distance_to(&pos) <= trap_radius
                                            }))) =>
                            {
                                entities.push(dungeon_prop(
                                    format!("dtrap-{id}"),
                                    pos,
                                    &format!("trap:{kind}"),
                                ));
                            }
                            _ => {}
                        }
                    }
                }
                // Both KINDS of way out, because `DungeonInstance::at_exit` accepts
                // both: the authored far exit, and the door you walked in through.
                // The entrance was never drawn, so the one exit that is always
                // reachable — the whole point of it, since a dungeon refuses a Town
                // Portal — was invisible, and a player who lost the thread had no
                // marked way back to it.
                for (n, e) in def
                    .exits
                    .iter()
                    .chain(def.entrances.iter())
                                        .filter(|e| e.floor == floor)
                    .enumerate()
                    .filter(|(_, e)| known(e.x, e.y))
                {
                    let pos = Position::new(e.x as f64 + 0.5, e.y as f64 + 0.5);
                    entities.push(dungeon_prop(format!("dexit-{floor}-{n}"), pos, "portal"));
                }
            }
        }
        // The cull, applied last so nothing can be added below it and quietly escape:
        // one rule over everything this floor emitted. The party's own avatars always
        // survive it — a player must be able to see their own heroes in the dark.
        let delve = self.dungeons.get(&key).is_some_and(|d| d.def().delve);
        let eyes: Vec<Position> = self
            .dungeons
            .get(&key)
            .map(|d| {
                d.occupants()
                    .filter(|(_, o)| o.floor == floor)
                    .map(|(_, o)| o.pos)
                    .collect()
            })
            .unwrap_or_default();
        // A delve floor is large, so a player is sent the stretch round the party rather
        // than all of it.
        if delve {
            let view = self.balance.worldgen.delve_view_tiles;
            entities.retain(|e| {
                sensed.contains(&e.entity_id)
                    || eyes.iter().any(|from| {
                    (e.position.x - from.x).abs() <= view && (e.position.y - from.y).abs() <= view
                })
            });
        }
        if let Some(sight) = dark_sight {
            entities.retain(|e| {
                e.entity_id == pid
                    || sensed.contains(&e.entity_id)
                    || eyes.iter().any(|from| {
                        let (dx, dy) = (e.position.x - from.x, e.position.y - from.y);
                        dx.hypot(dy) <= sight
                    })
            });
        }
        let fog = match (self.dungeons.get(&key), sensed_from) {
            (Some(d), Some(me)) if in_sight.is_some() => d.def().grids.get(floor).map(|grid| {
                let view = self.balance.worldgen.delve_view_tiles as i64;
                let (mx, my) = (me.x.floor() as i64, me.y.floor() as i64);
                let (x0, y0) = ((mx - view).max(0) as usize, (my - view).max(0) as usize);
                let x1 = ((mx + view) as usize).min(grid.width.saturating_sub(1));
                let y1 = ((my + view) as usize).min(grid.height.saturating_sub(1));
                let mut cells = String::with_capacity((x1 + 1 - x0) * (y1 + 1 - y0));
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        cells.push(if seen(x, y) {
                            '2'
                        } else if d.explored(floor, x, y) {
                            '1'
                        } else {
                            '0'
                        });
                    }
                }
                wm::DelveFog {
                    floor: floor as u32,
                    x0: x0 as u32,
                    y0: y0 as u32,
                    w: (x1 + 1 - x0) as u32,
                    h: (y1 + 1 - y0) as u32,
                    cells,
                }
            }),
            _ => None,
        };
        let last_input_seq = self.arena.avatar(pid).map(|a| a.last_input_seq).unwrap_or(0);
        wm::Snapshot { server_tick, entities, last_input_seq, delta: false, removed: Vec::new(), fog }
    }

    /// The caller's hero roster (name/class/level/attributes) for the party panel.
    /// Reuses `party_fighters` so the stats match combat exactly.
    /// AD-2: the class-pair synergies this player's comp has active and the combos
    /// it can run, described for the party screen. Empty when the comp is unknown
    /// (no run in flight) — the client just shows nothing.
    fn party_depth(&self, pid: &str) -> (Vec<wr::SynergyView>, Vec<wr::ComboView>) {
        use meld_proto::synergies::{self as syn, SynergyEffect as E};
        let Some(comp) = self.party_classes.get(pid) else {
            return (Vec::new(), Vec::new());
        };
        let adv = &self.balance.adventure;
        let synergies = syn::active_synergies(comp)
            .into_iter()
            .map(|s| wr::SynergyView {
                key: s.key.to_string(),
                name: s.name.to_string(),
                description: s.description.to_string(),
                effect: match s.effect {
                    E::PartyBarrier => format!(
                        "every hero opens each fight with Barrier worth {:.0}% of its own HP",
                        adv.synergy_party_barrier_fraction * 100.0
                    ),
                    E::MenderRegen => format!(
                        "your Resonants regenerate a further {:.1}% of their own HP a turn",
                        adv.synergy_party_regen_fraction * 100.0
                    ),
                    E::BackRowEvasion => format!(
                        "back-row heroes gain {}% Evasion",
                        adv.synergy_back_row_evasion
                    ),
                },
            })
            .collect();
        let combos = syn::available_combos(comp)
            .into_iter()
            .map(|c| wr::ComboView {
                key: c.key.to_string(),
                name: c.name.to_string(),
                sequence: format!(
                    "{} ({}) then {} ({})",
                    meld_proto::skills::pretty_skill(c.setup),
                    syn::pretty_class_name(c.setup_class),
                    meld_proto::skills::pretty_skill(c.payoff),
                    syn::pretty_class_name(c.payoff_class),
                ),
                description: c.description.to_string(),
                bonus_pct: ((c.damage_mult - 1.0) * 100.0).round() as i32,
            })
            .collect();
        (synergies, combos)
    }

    /// Every ability this player's classes can hold, with its magnitudes resolved from
    /// balance. The registry's prose is shared with the client, but the NUMBERS are
    /// `[TUNABLE]`s the client cannot read — so a row could say "Spends Adrenaline" and
    /// never how much, which is the only question that decides between two rows. Sent
    /// with the roster so the battle menu and the abilities panel read the same line.
    fn party_ability_views(&self, pid: &str) -> Vec<wr::AbilityView> {
        let Some(comp) = self.party_classes.get(pid) else {
            return Vec::new();
        };
        let mut out: Vec<wr::AbilityView> = Vec::new();
        for class in comp {
            for def in meld_proto::skills::skills_for_class(meld_run::class_key(*class)) {
                if out.iter().any(|a| a.key == def.key) {
                    continue;
                }
                let effect = meld_run::ability_effects::effect_line(def.key, &self.balance);
                if !effect.is_empty() {
                    let adrenaline_cost =
                        meld_run::ability_effects::adrenaline_cost(def.key, &self.balance);
                    out.push(wr::AbilityView { key: def.key.to_string(), effect, adrenaline_cost });
                }
            }
        }
        out
    }

    fn party_views(&self, pid: &str) -> Vec<wr::HeroView> {
        let inst = self;
        let Some(comp) = inst.party_classes.get(pid).cloned() else {
            return Vec::new();
        };
        let names = inst.hero_names.get(pid).cloned().unwrap_or_default();
        let rows = inst.hero_rows.get(pid).cloned().unwrap_or_default();
        // Reflect each hero's own equipped gear (Vault baseline + any run-loot
        // worn this run) so the party panel matches combat. Sourced from the world's
        // own synced mirror of the session gear (see `WorldActor::gear_bonuses`).
        let hero_bonuses = self.gear_bonuses.get(pid);
        let looted = inst
            .run
            .runs
            .iter()
            .find(|r| r.player_id == pid)
            .map(|r| r.looted_gear.as_slice())
            .unwrap_or(&[]);
        let party: Vec<meld_run::PartyMember> = comp
            .iter()
            .enumerate()
            .map(|(slot, c)| {
                let b = hero_bonuses.and_then(|v| v.get(slot)).cloned().unwrap_or_default();
                (
                    pid.to_string(),
                    String::new(),
                    *c,
                    effective_gear_bonus(b, looted, slot as i32, self.edge_for(pid, slot), *c),
                )
            })
            .collect();
        let row_overrides: Vec<Option<bool>> = rows.iter().map(|r| Some(*r)).collect();
        let fighters = meld_run::party_fighters(&party, &inst.run, &self.balance, &row_overrides);
        // Current (possibly wounded) HP persists across battles within a run —
        // `hero_hp` is the live source; a missing slot (not yet in a battle
        // this run) reads as full.
        let hp_now = inst.hero_hp.get(pid).cloned().unwrap_or_default();
        // Each hero carries its OWN banked XP and its OWN next-level bar. These used to
        // be one shared pair off the run, so the encounter split was invisible: four
        // heroes sharing a pool reported the same number a lone hero did, and the whole
        // point of the split could not be seen from inside the game.
        let run = inst.run.runs.iter().find(|r| r.player_id == pid);
        let hero_xp = run.map(|r| r.hero_xp.clone()).unwrap_or_default();
        // What still has hold of each hero, so the client can show it on the road as well as
        // in the arena — afflictions do not expire, so out here is where most of them are felt.
        let carried = inst.hero_afflictions.get(pid).cloned().unwrap_or_default();
        fighters
            .iter()
            .enumerate()
            .map(|(slot, f)| wr::HeroView {
                afflictions: carried.get(slot).cloned().unwrap_or_default(),
                slot: slot as i32,
                name: names
                    .get(slot)
                    .cloned()
                    .unwrap_or_else(|| generated_hero_name(pid, slot)),
                class_key: f.class_key.clone(),
                level: f.level,
                str_: f.str_,
                mnd: f.mnd,
                dex: f.dex,
                wll: f.wll,
                max_hp: f.max_hp,
                xp: hero_xp.get(slot).copied().unwrap_or(0),
                xp_to_next: meld_run::xp_to_next(f.level, &self.balance),
                hp: hp_now.get(slot).copied().unwrap_or(f.max_hp).clamp(0, f.max_hp),
                back_row: f.back_row,
            })
            .collect()
    }

    /// Overworld regen: restore carried hero HP over time while a party roams (not in
    /// battle). Regen is HP/sec but `hero_hp` is integer, so the sub-1 remainder is
    /// banked in `regen_accum` and whole HP is applied as it accrues, most-wounded
    /// living hero first (downed heroes at 0 HP are not revived — that needs a real
    /// fight). Purely server state.
    ///
    /// **Two sources, and they reach different people.** A Resonant's walking regen
    /// tends only the Resonants themselves: poured over the whole party it mended every
    /// wound between fights, so a party that brought a healer never needed healing and
    /// the class's own kit — the thing it is best in the game at — went unspent. A
    /// Keeper's alembic field still reaches everyone standing in it, because a field is
    /// a PLACE you choose to stand rather than a passive you get for bringing someone.
    fn apply_overworld_regen(&mut self, dt: f64) {
        // Plan first (shared borrow), then mutate hero_hp (exclusive borrow).
        let plans: Vec<RegenPlan> = {
            let in_battle = self.parties_in_battle();
            let mut v = Vec::new();
            for r in &self.run.runs {
                if in_battle.contains(&r.party_id) {
                    continue;
                }
                let own = self.perks_for(&r.player_id).resonant_regen;
                let field = self.alembic_field_regen(&r.player_id);
                if own <= 0.0 && field <= 0.0 {
                    continue;
                }
                let party = self.party_views(&r.player_id);
                v.push(RegenPlan {
                    player_id: r.player_id.clone(),
                    own,
                    field,
                    caps: party.iter().map(|h| h.max_hp).collect(),
                    healers: party
                        .iter()
                        .enumerate()
                        .filter(|(_, h)| h.class_key == meld_run::class_key(CharacterClass::Resonant))
                        .map(|(i, _)| i)
                        .collect(),
                });
            }
            v
        };
        if plans.is_empty() {
            return;
        }
        for plan in plans {
            let acc = self.regen_accum.entry(plan.player_id.clone()).or_default();
            acc.own += plan.own * dt as f32;
            acc.field += plan.field * dt as f32;
            let own_budget = take_whole(&mut acc.own);
            let field_budget = take_whole(&mut acc.field);
            if own_budget == 0 && field_budget == 0 {
                continue;
            }
            let Some(hps) = self.hero_hp.get_mut(&plan.player_id) else {
                continue;
            };
            pour_regen(hps, &plan.caps, Some(&plan.healers), own_budget);
            pour_regen(hps, &plan.caps, None, field_budget);
        }
    }

    /// The regen a live alembic is pouring over this player right now. A field is a
    /// PLACE: it only reaches `alembic_field_radius`, only on its own level, and only
    /// while the still still has brews in it — a spent bench is cold.
    fn alembic_field_regen(&self, player_id: &str) -> f32 {
        let Some(site) = self.bench_site(player_id) else { return 0.0 };
        let f = &self.balance.forge;
        // A Keeper deep enough puts ROOTS under its still: the field reaches further and
        // heals harder, which is the only rest a party without a Resonant gets.
        let perks = self.perks_for(player_id);
        let reach = f.alembic_field_radius * perks.keeper_field_radius_mult as f64;
        let warm = self
            .arena
            .stations
            .iter()
            .any(|s| s.kind == "alembic" && !s.spent() && site.holds(s, reach));
        if warm {
            f.alembic_regen_per_sec * perks.keeper_field_regen_mult
        } else {
            0.0
        }
    }

    /// Per-hero stat gains for a party level-up (old_level → new_level), for the
    /// classic JRPG "LEVEL UP!" screen. Mirrors the `party_fighters` derivation
    /// (max HP from Wll; the four attributes from `attributes_at`) so the numbers
    /// exactly match the party panel.
    /// The stat-gain cards for a level-up, **one per hero that actually gained one**.
    ///
    /// ⚠️ **IT USED TO CARD EVERY HERO, AT THE RUN'S LEVEL.** It mapped over the whole of
    /// `party_classes` and gave each of them the same `old_level`/`new_level` — the RUN's
    /// headline number, which is `max(hero_levels)`. Two lies at once:
    ///
    /// - **A hero that FELL got a level-up screen.** It earned nothing (`award_hero_xp` is
    ///   only called for heroes still standing), and a card celebrating the hero you just
    ///   watched go down is the game telling you something plainly untrue. Reported from
    ///   play as, exactly, "when the characters die they still have level up screens".
    /// - And a hero **behind** the party read its card off the leader: a hero at level 5 in
    ///   a party whose best is 12 was shown 11 → 12 and a statline it does not have. Each
    ///   hero carries its own banked XP and its own bar (`run.party`), so the card has to
    ///   come from the same place.
    ///
    /// `ups` is `(slot, from, to)` per hero that rose, so a card cannot exist for a hero
    /// that did not — the caller no longer has a way to ask for one.
    fn hero_level_ups(&self, pid: &str, ups: &[(usize, i32, i32)]) -> Vec<wr::HeroLevelUp> {
        let inst = self;
        let Some(comp) = inst.party_classes.get(pid).cloned() else {
            return Vec::new();
        };
        let names = inst.hero_names.get(pid).cloned().unwrap_or_default();
        let b = &self.balance;
        let a = &b.attributes;
        // (max_hp, str, mnd, dex, wll) for a class at a level — same formula as
        // meld_run::party_fighters (attributes_at + Wll→HP growth).
        let statline = |class: meld_proto::enums::CharacterClass, level: i32| {
            let key = meld_run::class_key(class);
            let s = b
                .player
                .get(key)
                .unwrap_or_else(|| b.player.get("explorer").expect("explorer stats"));
            let (str_, mnd, dex, wll) = s.attributes_at(level);
            let grow = |attr: i32, base: i32, coef: f64| ((attr - base) as f64 * coef).round() as i32;
            let max_hp = s.base_hp + grow(wll, s.wll, a.wll_to_hp);
            (max_hp, str_, mnd, dex, wll)
        };
        ups.iter()
            .filter_map(|&(slot, from, to)| comp.get(slot).map(|c| (slot, *c, from, to)))
            .map(|(slot, class, old_level, new_level)| {
                let (hp0, st0, mn0, dx0, wl0) = statline(class, old_level);
                let (hp1, st1, mn1, dx1, wl1) = statline(class, new_level);
                wr::HeroLevelUp {
                    slot: slot as i32,
                    name: names
                        .get(slot)
                        .cloned()
                        .unwrap_or_else(|| generated_hero_name(pid, slot)),
                    class_key: meld_run::class_key(class).to_string(),
                    level: new_level,
                    max_hp_before: hp0,
                    max_hp_after: hp1,
                    str_before: st0,
                    str_after: st1,
                    mnd_before: mn0,
                    mnd_after: mn1,
                    dex_before: dx0,
                    dex_after: dx1,
                    wll_before: wl0,
                    wll_after: wl1,
                }
            })
            .collect()
    }

    /// Start a fresh battle for every active avatar currently in contact with a free
    /// creature. Loops because several players can be touched in the same tick;
    /// `start_battle` flips the toucher's avatar and its creature to `in_battle`, so
    /// each pass resolves a distinct contact and the loop drains in ≤ (avatars)
    /// passes. Independent battles run concurrently — one party's fight never blocks
    /// another's — and teammates still opt into an *ongoing* fight via `join_battle`.
    fn resolve_touches(&mut self) -> Vec<Outgoing> {
        let mut out = Vec::new();
        // Players who just walked out of a battle (win, loss, or flee) sit out a short
        // grace window before they can be touched into another one — see
        // `battle_immune_until`. Expired entries are dropped here so the map doesn't
        // grow forever.
        let now = now_ms();
        self.battle_immune_until.retain(|_, until| *until > now);
        let immune: std::collections::HashSet<String> =
            self.battle_immune_until.keys().cloned().collect();
        let max_passes = self.arena.avatars.len();
        for _ in 0..max_passes {
            let decision = self.arena.check_touch(&immune).and_then(|(toucher, monster_idx)| {
                self.run
                    .runs
                    .iter()
                    .find(|r| r.player_id == toucher)
                    .map(|r| (toucher, r.party_id, monster_idx))
            });
            match decision {
                Some((toucher, pid, monster_idx)) => {
                    out.extend(self.start_battle(&toucher, pid, monster_idx))
                }
                None => break,
            }
        }
        out
    }

    fn start_battle(&mut self, toucher: &str, party_id: u32, monster_idx: usize) -> Vec<Outgoing> {
        // A fight breaks whatever the toucher was channeling. Without this an
        // in-flight extraction completes *during* the battle and banks the backpack,
        // which is a free escape past the flee cost (`flee_chit_loss_fraction` /
        // `flee_item_drop_chance`) — and `handle_begin_extraction` already refuses to
        // START one mid-battle, so surviving into a battle was never intended. The
        // Town Portal is only consumed on completion, so an interrupted one is kept.
        let mut broke = self.end_harvest(toucher, "battle_started");
        broke.extend(self.end_building(toucher, "battle_started"));
        if self.extraction.remove(toucher).is_some() {
            if let Some(a) = self.arena.avatar_mut(toucher) {
                if a.state == "channeling" {
                    a.state = "active".to_string();
                }
            }
            let members: Vec<String> = self.run.runs.iter().map(|r| r.player_id.clone()).collect();
            broke.extend(members.iter().map(|pid| {
                out_msg(
                    pid,
                    &wr::ChannelInterrupted {
                        player_id: toucher.to_string(),
                        reason: "battle_started".to_string(),
                    },
                )
            }));
        }
        let seed = now_ms();
        let balance = self.balance.clone();
        // Snapshot the world's own synced gear mirror before the mutable reborrow —
        // behaviour-identical to the old per-tick session read (see `gear_bonuses`).
        let bonuses = self.gear_bonuses.clone();
        let edges = self.edges.clone();
        let inst = &mut *self;

        let battle_id = Uuid::now_v7().to_string();
        let monster_combatant_id = Uuid::now_v7().to_string();

        // Assign combatant ids for the *touching* party only. This battle owns its
        // own combatant maps (a fresh slot), so concurrent battles never collide.
        let mut party: Vec<meld_run::PartyMember> = Vec::new();
        let mut combatant_player: HashMap<String, String> = HashMap::new();
        let mut player_combatants: HashMap<String, Vec<String>> = HashMap::new();
        let party_players: Vec<String> = inst
            .run
            .runs
            .iter()
            .filter(|r| r.party_id == party_id)
            .map(|r| r.player_id.clone())
            .collect();
        // Every player fields a mixed party of up to `party_size_per_player`
        // heroes (GDD: per-player party), each slot its own class from the party
        // composition. Up to PARTY_MAX players share the instance, so a full co-op
        // battle is (players × party size) combatants. Per-hero starting HP is
        // aligned with `party` (carried across the run so wounds persist).
        let mut hp_overrides: Vec<Option<i32>> = Vec::new();
        let mut row_overrides: Vec<Option<bool>> = Vec::new();
        for r in inst.run.runs.iter().filter(|r| r.party_id == party_id) {
            let hero_bonuses = bonuses.get(&r.player_id);
            let hp_vec = inst.hero_hp.get(&r.player_id).cloned().unwrap_or_default();
            let row_vec = inst.hero_rows.get(&r.player_id).cloned().unwrap_or_default();
            let comp = inst
                .party_classes
                .get(&r.player_id)
                .cloned()
                .unwrap_or_else(|| party_composition(r.character_class, hp_vec.len().max(1)));
            let mut cids = Vec::new();
            for (slot, cls) in comp.iter().enumerate() {
                let cid = Uuid::now_v7().to_string();
                combatant_player.insert(cid.clone(), r.player_id.clone());
                // Each hero wears their own gear (per-character equip slots).
                let vault_bonus = hero_bonuses.and_then(|v| v.get(slot)).cloned().unwrap_or_default();
                let bonus = effective_gear_bonus(
                    vault_bonus,
                    &r.looted_gear,
                    slot as i32,
                    edges.get(&r.player_id).and_then(|v| v.get(slot)),
                    *cls,
                );
                party.push((r.player_id.clone(), cid.clone(), *cls, bonus));
                hp_overrides.push(hp_vec.get(slot).copied());
                // Some(row) forces the saved rank; None falls back to the class default.
                row_overrides.push(row_vec.get(slot).copied());
                cids.push(cid);
            }
            player_combatants.insert(r.player_id.clone(), cids);
        }

        // The encounter is the touched creature plus every creature grouped
        // around it — they all pile in (their factions sort out who fights whom).
        let group_idxs = inst.arena.group_around(monster_idx);
        // Give each grouped creature a combatant id; the touched one leads (its id
        // is the client's default target).
        let mut enemy_members: Vec<(meld_world::MonsterSpawn, String)> = Vec::new();
        for &gi in &group_idxs {
            let cid = if gi == monster_idx {
                monster_combatant_id.clone()
            } else {
                Uuid::now_v7().to_string()
            };
            enemy_members.push((inst.arena.monsters[gi].clone(), cid));
        }
        // Put the touched creature first so `monster_combatant_id` = enemies[0].
        enemy_members.sort_by_key(|(_, cid)| *cid != monster_combatant_id);
        let enemies_ref: Vec<_> = enemy_members
            .iter()
            .map(|(m, cid)| (m, cid.clone()))
            .collect();
        // The Vanguard board reports HOW a run got deep, so an encounter is counted the
        // moment it is assembled — not on victory, because a fight you fled was still a
        // fight you took.
        for r in inst.run.runs.iter_mut() {
            if r.player_id == toucher {
                r.fights += 1;
            }
        }
        // **HOW THIS FIGHT OPENS**, read off the creature that was actually TOUCHED and not
        // off the group — pinning one of a pack does not surprise the pack, and one hunter
        // in a herd does not ambush on the herd's behalf.
        //
        // A PIN outranks a hunt: if the party stopped the thing where it stood, the party
        // chose the moment whatever that creature wanted a moment ago. Anything else the
        // party walked into is a ROLL.
        let caught = caught_from_behind(&inst.perks_for(toucher));
        let touched = &inst.arena.monsters[monster_idx];
        let opening = if touched.held_for > 0.0 {
            meld_battle::Opening::Surprise
        } else {
            // WHOSE BACK IT WAS. Read off the two facings rather than off aggro: a
            // creature's aggro radius is an order of magnitude wider than touch range,
            // so `hunting` answers yes for nearly every fight in the world and would
            // make every one of them an ambush.
            let hero = inst.arena.avatar(toucher);
            match hero.map(|a| {
                meld_world::approach_of(&a.position, a.facing, &touched.position, touched.facing)
            }) {
                Some(meld_world::Approach::AtYourBack) => caught,
                Some(meld_world::Approach::AtItsBack) => meld_battle::Opening::Surprise,
                _ => meld_battle::Opening::Rolled,
            }
        };
        let mut battle = build_battle(
            battle_id.clone(),
            &party,
            &enemies_ref,
            &inst.run,
            &balance,
            seed,
            &hp_overrides,
            &row_overrides,
            opening,
        );
        // Whatever still had hold of a hero when the last fight ended has hold of it now.
        // Afflictions do not expire, so walking away from the creature that poisoned you is
        // not a cure — a `Fighter` is rebuilt per battle, so the run is what remembers.
        for (pid, cids) in &player_combatants {
            if let Some(carried) = inst.hero_afflictions.get(pid) {
                for (slot, cid) in cids.iter().enumerate() {
                    for name in carried.get(slot).into_iter().flatten() {
                        battle.afflict(cid, name);
                    }
                }
            }
        }
        // Store the group's stable ids (indices are only valid until the next prune).
        let monster_ids: Vec<String> = group_idxs
            .iter()
            .filter_map(|&gi| inst.arena.monsters.get(gi).map(|m| m.entity_id.clone()))
            .collect();
        let battle_ref = battle;
        let slot = BattleSlot {
            opened: opening_state(&battle_ref, &player_combatants),
            battle: battle_ref,
            battle_id: battle_id.clone(),
            monster_ids,
            // Built from the SAME list the enemy fighters were, so the two cannot drift.
            monster_combatants: enemy_members
                .iter()
                .map(|(m, cid)| (m.entity_id.clone(), cid.clone()))
                .collect(),
            combatant_player,
            player_combatants,
            parties: std::iter::once(party_id).collect(),
            spectators: std::collections::HashSet::new(),
            pos: inst
                .arena
                .monsters
                .get(monster_idx)
                .map(|m| m.position)
                .unwrap_or_else(|| Position::new(0.0, 0.0)),
            dungeon: None,
        };
        let (mut allies, enemies) = slot.battle.wire_combatants();
        inject_hero_names(&slot.player_combatants, &inst.hero_names, &mut allies);

        for pid in &party_players {
            if let Some(a) = inst.arena.avatar_mut(pid) {
                a.state = "in_battle".to_string();
            }
        }
        // Lock the grouped creatures out of roaming while the fight is on.
        for &gi in &group_idxs {
            if let Some(m) = inst.arena.monsters.get_mut(gi) {
                m.in_battle = true;
            }
        }

        let encounter_class = slot.battle.encounter_class;
        tracing::info!(
            battle_id = %battle_id,
            party = party_players.len(),
            enemies = group_idxs.len(),
            triggered_by = %toucher,
            active_battles = inst.battles.len() + 1,
            "battle started"
        );

        let mut out = broke;
        for pid in &party_players {
            let yours = slot.player_combatants.get(pid).cloned().unwrap_or_default();
            out.push(out_msg(
                pid,
                &wb::Started {
                    battle_id: battle_id.clone(),
                    encounter_class,
                    allies: allies.clone(),
                    enemies: enemies.clone(),
                    your_combatant_id: yours.first().cloned().unwrap_or_default(),
                    your_combatant_ids: yours,
                    triggered_by: Some(toucher.to_string()),
                    spectating: false,
                    opening: opening.wire().to_string(),
                },
            ));
        }
        inst.battles.push(slot);
        out
    }

    /// DG-3b(3/n): start a boss fight inside a dungeon. The triggering player's party
    /// faces the authored boss (scaled to the dungeon's stamped distance, FS-4 boss
    /// mechanics via `boss_kind`). Tagged with dungeon context so `finish_dungeon_battle`
    /// unlocks the boss-gated chest on victory / cleans up on defeat.
    fn start_dungeon_battle(&mut self, pid: &str, key: u64, fight: DungeonFight<'_>) -> Vec<Outgoing> {
        let DungeonFight { cleared_id, boss_kind, count, biome, eff_dist, floor, opening } = fight;
        let seed = now_ms();
        let balance = self.balance.clone();
        let bonuses = self.gear_bonuses.clone();
        let edges = self.edges.clone();
        let Some(party_id) = self.party_id_of(pid) else {
            return Vec::new();
        };
        let builders: Vec<String> =
            self.run.runs.iter().filter(|r| r.party_id == party_id).map(|r| r.player_id.clone()).collect();
        let broke: Vec<Outgoing> = builders.iter().flat_map(|p| self.end_building(p, "battle_started")).collect();
        let inst = &mut *self;
        let battle_id = Uuid::now_v7().to_string();
        let boss_cid = Uuid::now_v7().to_string();

        let party_players: Vec<String> = inst
            .run
            .runs
            .iter()
            .filter(|r| r.party_id == party_id)
            .map(|r| r.player_id.clone())
            .collect();
        let mut party: Vec<meld_run::PartyMember> = Vec::new();
        let mut combatant_player: HashMap<String, String> = HashMap::new();
        let mut player_combatants: HashMap<String, Vec<String>> = HashMap::new();
        let mut hp_overrides: Vec<Option<i32>> = Vec::new();
        let mut row_overrides: Vec<Option<bool>> = Vec::new();
        for r in inst.run.runs.iter().filter(|r| r.party_id == party_id) {
            let hero_bonuses = bonuses.get(&r.player_id);
            let hp_vec = inst.hero_hp.get(&r.player_id).cloned().unwrap_or_default();
            let row_vec = inst.hero_rows.get(&r.player_id).cloned().unwrap_or_default();
            let comp = inst
                .party_classes
                .get(&r.player_id)
                .cloned()
                .unwrap_or_else(|| party_composition(r.character_class, hp_vec.len().max(1)));
            let mut cids = Vec::new();
            for (slot, cls) in comp.iter().enumerate() {
                let cid = Uuid::now_v7().to_string();
                combatant_player.insert(cid.clone(), r.player_id.clone());
                let vault_bonus = hero_bonuses.and_then(|v| v.get(slot)).cloned().unwrap_or_default();
                let bonus = effective_gear_bonus(
                    vault_bonus,
                    &r.looted_gear,
                    slot as i32,
                    edges.get(&r.player_id).and_then(|v| v.get(slot)),
                    *cls,
                );
                party.push((r.player_id.clone(), cid.clone(), *cls, bonus));
                hp_overrides.push(hp_vec.get(slot).copied());
                row_overrides.push(row_vec.get(slot).copied());
                cids.push(cid);
            }
            player_combatants.insert(r.player_id.clone(), cids);
        }

        for p in &party_players {
            inst.harvest.remove(p);
        }
        let boss_entity = format!("dboss-{key}-{cleared_id}");
        // A delve states each floor's monster levels: the boss is the top of the range,
        // the rest are drawn from it. `None` everywhere else.
        let delve = inst.dungeons.get(&key).filter(|d| d.def().delve);
        let (boss_hp_percent, boss_wasting) =
            match inst.dungeons.get(&key).and_then(|d| d.def().objects.get(cleared_id)) {
                Some(ObjectKind::Boss { hp_percent, wasting, .. }) => (*hp_percent, *wasting),
                _ => (None, false),
            };
        // CO-OP in a delve grows the fight with the table: each player beyond the first
        // adds monsters to a group (a boss, one body, gains health below).
        let extra_players = if delve.is_some() { party_players.len().saturating_sub(1) } else { 0 };
        let base_bodies = if boss_kind.is_some() { 1 } else { count.max(1) as usize };
        let bodies = if boss_kind.is_some() {
            1
        } else {
            let wz = &balance.worldgen;
            let grown = base_bodies + extra_players * wz.delve_coop_foes_per_player.max(0) as usize;
            grown.min((wz.delve_coop_max_foes.max(0) as usize).max(base_bodies))
        };
        let in_delve: Option<Vec<(i64, usize)>> = delve.map(|d| {
            (0..bodies)
                .map(|i| {
                    let level = match boss_kind {
                        Some(_) => d.def().grids[floor].levels.map(|[_, hi]| hi),
                        None => d.creature_level(floor, cleared_id, i),
                    };
                    let at = level.map_or(eff_dist, |l| d.distance_for_level(l));
                    (at, d.roster_index(cleared_id, i))
                })
                .collect()
        });
        // AD-4: a bounty whose venue is a DESCENT waits at the bottom of one. If this
        // player holds such a contract and the door is deep enough for it, the thing
        // keeping the door IS their mark — built from the contract, so the fight it names
        // is the fight they get.
        let mark = inst
            .bounties
            .get(pid)
            .into_iter()
            .flatten()
            .find(|(id, spec)| {
                // A delve's bosses are its own; a contract waits for an ordinary descent.
                in_delve.is_none()
                    && spec.venue == meld_proto::bounties::Venue::Dungeon
                    && !inst.marks_placed.contains(id)
                    && eff_dist >= spec.distance as i64
            })
            .map(|(id, spec)| (id.clone(), spec.clone()));
        // ONE fight, two shapes: a single boss (optionally the bounty mark waiting at the
        // bottom of this descent), or a `DG-10` room spawn of ordinary creatures. Both end
        // in `finish_dungeon_battle` activating `cleared_id`, so `boss_dead` and
        // `room_clear` are the same mechanism seen from two sides.
        let mut enemies: Vec<meld_world::MonsterSpawn> = match boss_kind {
            Some(kind) => vec![match &mark {
                Some((id, spec)) => meld_world::MonsterSpawn::bounty_mark_at(
                    &balance,
                    boss_entity,
                    spec,
                    id,
                    pid,
                    eff_dist,
                    seed,
                ),
                None => meld_world::MonsterSpawn::dungeon_boss(
                    &balance,
                    boss_entity,
                    biome,
                    kind,
                    in_delve.as_ref().map_or(eff_dist, |b| b[0].0),
                    seed,
                ),
            }],
            None => (0..bodies)
                .map(|i| {
                    let (at, index) = in_delve.as_ref().map_or((eff_dist, i), |b| b[i]);
                    meld_world::MonsterSpawn::dungeon_creature(
                        &balance,
                        format!("{boss_entity}-{i}"),
                        biome,
                        at,
                        index,
                        seed,
                    )
                })
                .collect(),
        };
        for m in &mut enemies {
            m.wasting = boss_wasting;
            m.trial = boss_kind.is_some() && in_delve.is_some() && mark.is_none() && !boss_wasting;
        }
        if let (Some(_), Some(pct)) = (boss_kind, boss_hp_percent) {
            for m in &mut enemies {
                m.max_hp = (i64::from(m.max_hp) * i64::from(pct) / 100).max(1) as i32;
                m.hp = m.max_hp;
            }
        }
        let grows = enemies.first_mut().filter(|_| boss_kind.is_some() && in_delve.is_some()).map(|m| {
            let share = f64::from(m.max_hp) * balance.worldgen.delve_coop_boss_hp_per_player;
            let share = share.round() as i32;
            m.max_hp += share * extra_players as i32;
            m.hp = m.max_hp;
            BossGrowth { boss: boss_cid.clone(), share, counted: party_players.iter().cloned().collect() }
        });
        let xp_percent = inst
            .dungeons
            .get(&key)
            .and_then(|d| d.def().grids.get(floor)?.xp_percent)
            .unwrap_or(100);
        let pay = in_delve.as_ref().map(|b| DelvePay {
            // What a hero is paid does not grow with the table: the extra monsters are
            // the extra difficulty, and a group pays as the group it was drawn as.
            xp: enemies.iter().map(|m| m.xp_reward).sum::<i64>() * i64::from(xp_percent) / 100
                * base_bodies as i64
                / enemies.len().max(1) as i64,
            level: enemies.iter().map(|m| m.level).max().unwrap_or(1),
            distance: b.iter().map(|(at, _)| *at).max().unwrap_or(eff_dist),
            count: base_bodies as i32,
            loot_mult: if boss_kind.is_some() { balance.encounters.gatekeeper_loot_mult } else { 1.0 },
        });
        // A bounty mark is a BOSS's business: it waits at the bottom of a descent, not in
        // a guard room. Only consume the contract when one was actually built.
        if boss_kind.is_some() {
            if let Some((id, _)) = &mark {
                inst.marks_placed.insert(id.clone());
            }
        }
        let boss_is_undead = enemies.iter().any(|m| m.faction == "undead");
        let cids: Vec<String> = (0..enemies.len())
            .map(|i| if i == 0 { boss_cid.clone() } else { Uuid::now_v7().to_string() })
            .collect();
        let enemies_ref: Vec<(&meld_world::MonsterSpawn, String)> =
            enemies.iter().zip(cids.iter().cloned()).collect();
        let battle = build_battle(
            battle_id.clone(),
            &party,
            &enemies_ref,
            &inst.run,
            &balance,
            seed,
            &hp_overrides,
            &row_overrides,
            // A DUNGEON BOSS is fought through a door you opened: nobody chose the moment
            // out from under anybody, so it rolls like any other fight. It must not be an
            // ambush in particular — a boss on a full gauge before the party has drawn
            // breath is the free-turn case the roll cap exists to prevent. Only a delve
            // pack that ran the party down ambushes (DG-19).
            opening,
        );
        let mut battle_ref = battle;
        name_heroes(&mut battle_ref, &player_combatants, &inst.hero_names);
        let slot = BattleSlot {
            opened: opening_state(&battle_ref, &player_combatants),
            battle: battle_ref,
            battle_id: battle_id.clone(),
            monster_ids: vec![],
            // A dungeon boss is built in the battle rather than standing in the arena, so
            // there is no overworld creature to carry its wound back to.
            monster_combatants: HashMap::new(),
            combatant_player,
            player_combatants,
            parties: std::iter::once(party_id).collect(),
            spectators: std::collections::HashSet::new(),
            pos: Position::new(0.0, 0.0),
            dungeon: Some(DungeonBattle {
                key,
                cleared_id: cleared_id.to_string(),
                pay,
                bounty: mark.as_ref().map(|(id, _)| id.clone()).unwrap_or_default(),
                mark_boss: mark.as_ref().map(|(_, s)| s.boss_kind.clone()).unwrap_or_default(),
                boss: boss_kind.map(|_| {
                    if boss_is_undead { DungeonBossKind::Risen } else { DungeonBossKind::Champion }
                }),
                felled: enemies.iter().map(|m| (m.monster_kind.clone(), m.encounter_class.clone())).collect(),
                grows,
            }),
        };
        let (mut allies, enemies) = slot.battle.wire_combatants();
        inject_hero_names(&slot.player_combatants, &inst.hero_names, &mut allies);
        for p in &party_players {
            if let Some(a) = inst.arena.avatar_mut(p) {
                a.state = "in_battle".to_string();
            }
        }
        let encounter_class = slot.battle.encounter_class;
        let mut out = broke;
        for p in &party_players {
            let yours = slot.player_combatants.get(p).cloned().unwrap_or_default();
            out.push(out_msg(
                p,
                &wb::Started {
                    battle_id: battle_id.clone(),
                    encounter_class,
                    allies: allies.clone(),
                    enemies: enemies.clone(),
                    your_combatant_id: yours.first().cloned().unwrap_or_default(),
                    your_combatant_ids: yours,
                    triggered_by: Some(pid.to_string()),
                    spectating: false,
                    opening: opening.wire().to_string(),
                },
            ));
        }
        inst.battles.push(slot);
        out
    }

    /// DG-3b(3/n): fix up dungeon state after a boss battle ends. Victory marks the
    /// boss dead (unlocking its gated chest) and returns survivors to the dungeon;
    /// defeat (a wipe) — the run already ended in `handle_battle_end` — clears the
    /// dead player's dungeon occupancy; fleeing drops them back into the dungeon.
    fn finish_dungeon_battle(&mut self, members: &[String], outcome: BattleOutcome, d: DungeonBattle) -> Vec<Outgoing> {
        match outcome {
            BattleOutcome::Victory => {
                if let Some(dj) = self.dungeons.get_mut(&d.key) {
                    // boss_dead(<id>) unlocks the vault; room_clear(<id>) opens the door.
                    dj.activate(&d.cleared_id);
                    dj.fell(&d.cleared_id, now_ms());
                }
                for pid in members {
                    if self.dungeon_of(pid).is_some() {
                        if let Some(a) = self.arena.avatar_mut(pid) {
                            a.state = "in_dungeon".to_string();
                        }
                    }
                }
            }
            BattleOutcome::Defeat => {
                for pid in members {
                    if let Some((key, _)) = self.dungeon_of(pid) {
                        if let Some(dj) = self.dungeons.get_mut(&key) {
                            dj.remove(pid);
                            if dj.is_empty() {
                                self.dungeons.remove(&key);
                                self.close_delve_benches(key);
                            }
                        }
                    }
                    self.location.remove(pid);
                }
            }
            BattleOutcome::Fled => {
                for pid in members {
                    if self.dungeon_of(pid).is_some() {
                        if let Some(a) = self.arena.avatar_mut(pid) {
                            a.state = "in_dungeon".to_string();
                        }
                    }
                }
            }
        }
        Vec::new()
    }
}

/// One member of a pre-maze co-op lobby.
struct LobbyMember {
    player_id: String,
    party: Vec<CharacterClass>,
    ready: bool,
}

/// **One request to start a dive.** Bundled rather than eight loose arguments, which is
/// what `form_run` had grown to: the seed, the tutorial flag and `admitting` are each a
/// different *kind* of thing (a world choice, a world property, a caller mode) and at
/// that width a call site is a row of positional `false, None, Some(x), false` nobody can
/// read. Clippy's arity lint is the honest messenger here, not something to silence.
struct Dive {
    party: Vec<String>,
    initiator: String,
    client_seq: Option<u32>,
    tutorial: bool,
    /// The departure hub the initiator asked for (PG-2), if any. Clamped by `form_run`.
    hub: Option<String>,
    /// **Which world** (SC-3) — a seed, the world's own identity. `None` rolls a fresh
    /// one, which is what every dive did while there was exactly one world. A REQUEST:
    /// the world actually entered rides back on `Started.world_seed`.
    seed: Option<u64>,
    /// ⚠️ **ARRIVAL or ADMISSION, and they are NOT the same question.**
    ///
    /// For an ARRIVAL the queue counts against you: everyone already waiting is ahead of
    /// you, which is what stops a latecomer walking past the line. For an ADMISSION out
    /// of `drain_queue` nobody waiting is ahead of you — you ARE the head — and the cap
    /// was checked before you were popped.
    ///
    /// Asking the arrival question on an admission is a LIVELOCK rather than a slow path:
    /// the popped group fails `fits` because of the groups still behind it, is re-queued
    /// at the BACK, and the loop pops the next one and does the same forever. Found by
    /// `a_latecomer_cannot_jump_the_line` HANGING rather than failing.
    admitting: bool,
    /// A dungeon-mode run (DG-12): the party starts inside a delve, not on the overworld.
    dungeon_mode: bool,
    /// Which delve it goes down, as asked (DG-21). Resolved by [`delve_to_enter`].
    delve: Option<String>,
}

impl Dive {
    /// Destructure into the names `form_run`'s body has always used. A shim rather than a
    /// rename of every use inside a long function: the bundle exists to fix the CALL
    /// sites, which is where eight positional arguments were actually unreadable.
    #[allow(clippy::type_complexity)]
    fn into_parts(
        self,
    ) -> (Vec<String>, String, Option<u32>, bool, Option<String>, Option<u64>, bool) {
        (
            self.party,
            self.initiator,
            self.client_seq,
            self.tutorial,
            self.hub,
            self.seed,
            self.admitting,
        )
    }

    /// A plain arrival: somebody pressed dive. Test-only — every production call site
    /// spells the bundle out, because each one sets something different and a default
    /// that hides which fields a real dive cares about is the unreadability again.
    #[cfg(test)]
    fn arriving(party: Vec<String>, initiator: &str) -> Self {
        Dive {
            party,
            initiator: initiator.to_string(),
            client_seq: None,
            tutorial: false,
            hub: None,
            seed: None,
            admitting: false,
            dungeon_mode: false,
            delve: None,
        }
    }
}

/// One group waiting for a full world (`SC-3`). Everything `form_run` will need when a
/// seat opens, captured at the moment they got in line — so admitting them later is the
/// same call it would have been at the time, rather than a second construction site.
struct QueuedGroup {
    party: Vec<String>,
    initiator: String,
    tutorial: bool,
    /// The world they are waiting for, by seed. Held here as well as in the map key so
    /// admission goes through the ordinary NAMED path and cannot be matchmade somewhere
    /// else at the last moment — the whole reason they waited is that they wanted THIS
    /// world.
    seed: u64,
}

/// **One completed extraction, harvested by the world and handed to the Router**
/// (`SC-3` b1-B).
///
/// The world owns the run state — the backpack, the pouches, the looted gear — and the
/// Router owns Postgres. So the world takes the haul off the run (which is pure state
/// mutation it can do on its own task) and the Router banks it (which awaits). That is
/// the same split `WorldEffect::SmithJob` already makes, and it is what lets extraction
/// survive the world moving off the Router's task.
struct Banked {
    player_id: String,
    run_id: String,
    items: Vec<ItemStack>,
    chits: i64,
    gear: Vec<LootGear>,
    deepest: i32,
    /// What leaving a delve was worth to the board, if this run came out of one.
    delve_facts: Vec<HuntFact>,
    /// **The roster of the extractor's OWN world**, captured at harvest rather than read
    /// globally. Who is told that somebody came home is a property of the world they came
    /// home from; a Router-wide member list would announce one seed's extraction to every
    /// other seed's divers.
    members: Vec<String>,
    /// Same reason: whose durability was charged is that world's bookkeeping.
    world_key: String,
}

/// A pre-maze co-op lobby: a group forming up before diving together.
struct Lobby {
    code: String,
    host: String,
    members: Vec<LobbyMember>,
    /// **Which world this group is going to** (SC-3), if the host named one. Settled at
    /// CREATE rather than at start, because it is the one thing a joiner has to know
    /// before readying up: which place they are agreeing to go to. `None` rolls a fresh
    /// seed at `lobby.start`, which is what every co-op dive did before worlds had names.
    seed: Option<u64>,
    /// The group is going down a delve (DG-12), settled at create like `seed`.
    dungeon_mode: bool,
    /// Which one, when the host named it (DG-21).
    delve: Option<String>,
}

struct GameState {
    balance: Arc<Balance>,
    db: Db,
    sessions: HashMap<String, Session>,
    /// Connection order, for deterministic party formation.
    order: Vec<String>,
    /// **Every live world, keyed by [`WorldActor::key`]** — SC-3's shard table. The
    /// single-owner/no-locks invariant (CANON §S) survives verbatim: this is still one
    /// task, it now ticks N worlds instead of one. A world is a self-contained
    /// `(Arena, runs, battles)`, so worlds never read each other and the isolation is
    /// structural rather than enforced.
    ///
    /// ⚠️ **Reach a world through [`GameState::world_of`] / [`world_of_mut`], never by
    /// picking one out of this map.** "The world" stopped being a thing that exists the
    /// moment there were two, and a handler that grabs an arbitrary entry is a player
    /// acting on somebody else's world.
    worlds: HashMap<String, WorldActor>,
    /// Worlds read back from Postgres at boot and not yet stood up, keyed the same way.
    /// `form_run` claims one the first time anybody dives into it: a world is only
    /// *built* in one place, and restoring is that build reading its seed and its delta
    /// from disk instead of from a fresh roll.
    restore: HashMap<String, meld_db::WorldSave>,
    /// **Groups waiting for a full world** (`SC-3`, CANON §W1), keyed by world key and
    /// held in arrival order. A world at cap queues rather than auto-forking, because it
    /// holds unique player-built structures that cannot be cloned.
    ///
    /// Keyed by GROUPS rather than players: a lobby arrives together and admitting half
    /// of it is worse than admitting none, which is the same reason the cap check counts
    /// arrivals as a block.
    queues: HashMap<String, Vec<QueuedGroup>>,
    /// **WHO THE ROUTER BELIEVES IS IN EACH WORLD** — world key -> player ids (`SC-3`
    /// b1-B). The Router's own answer to "how full is that world", kept because the
    /// Router is the only thing that admits and releases anybody: `form_run` puts people
    /// in and `remove_from_instance` takes them out, so it already knows without asking.
    ///
    /// It exists so the admission path — the cap, the queue, the browser's occupancy —
    /// never reads a world's internals. That is what lets a world move onto its own task
    /// without admission having to become a round-trip: a Router that had to ask each
    /// world how full it was before answering a dive would be waiting on the very tasks
    /// it is trying to decouple from.
    ///
    /// ⚠️ **It is a MIRROR, and mirrors drift.** Every roster removal either goes through
    /// `remove_from_instance` or announces itself as `WorldEffect::ReleaseFromRun` (a
    /// battle death, walking home), and both land here — but a future path that drops a
    /// player from `run.runs` without doing either would silently inflate the count and
    /// hold seats nobody occupies. `the_routers_roster_matches_the_worlds_own` is what
    /// makes that a test failure rather than a world that slowly fills up with ghosts.
    seated: HashMap<String, HashSet<String>>,
    /// Open co-op lobbies, keyed by join code.
    lobbies: HashMap<String, Lobby>,
    /// player_id -> the lobby code they're in.
    player_lobby: HashMap<String, String>,
    /// Players whose gear bonus needs (re)loading from the DB (post-connect).
    /// Loads feed session state back, so they stay on the loop (they only await
    /// Postgres when a player actually connects — infrequent, not per-tick).
    pending_gear_load: Vec<String>,
    /// Players whose persistent Meld skill levels the world still needs (MS-1 field
    /// stations gate on them). Drained by `flush_skill_loads` after the tick.
    pending_skill_load: Vec<String>,
    /// Players whose standing bounty contracts (AD-4) still have to be read out of the DB
    /// and handed to the world, so their marks can be stood up.
    pending_bounty_load: Vec<String>,
    /// Open heats (MS-1's smithing tempo game), keyed by job id. A heat holds the bar
    /// the server laid out and the blows reported so far; it leaves here graded, either
    /// when the last blow lands or when its window runs out.
    open_heats: HashMap<String, OpenHeat>,
    /// Graded smith jobs waiting for their Postgres half. Drained after the tick by
    /// `flush_smith_jobs`, so the loop never parks on a round-trip.
    pending_smith: Vec<SmithJob>,
    /// Monotonic source of job ids.
    next_job: u64,
    /// Players whose persistent hero names should be loaded from Postgres.
    pending_hero_load: Vec<String>,
    /// Fire-and-forget persistence sink, drained by [`run_db_writer`] off the loop.
    db_writes: mpsc::UnboundedSender<DbWrite>,
    /// SC-9 — where this loop publishes who is in which world, for `GET /v1/worlds` to
    /// read. Write-only from here: it is a snapshot for a browser, never a thing the loop
    /// asks a question of.
    board: meld_api::WorldBoard,
    /// Where the HTTP side leaves word that a player's Vault gear moved. Read-only from
    /// here, and the OPPOSITE direction to `board` above: that is this loop publishing for
    /// a web request to read, this is a web request leaving a note for this loop to
    /// collect. Drained into `pending_gear_load` each tick, so a Vault equip reaches a dive
    /// already under way through exactly the same reload a fresh connection uses.
    gear_dirty: meld_api::GearDirty,
}

impl GameState {
    fn new(
        balance: Arc<Balance>,
        db: Db,
        db_writes: mpsc::UnboundedSender<DbWrite>,
        board: meld_api::WorldBoard,
        gear_dirty: meld_api::GearDirty,
    ) -> Self {
        GameState {
            balance,
            db,
            sessions: HashMap::new(),
            order: Vec::new(),
            worlds: HashMap::new(),
            restore: HashMap::new(),
            queues: HashMap::new(),
            seated: HashMap::new(),
            lobbies: HashMap::new(),
            player_lobby: HashMap::new(),
            pending_gear_load: Vec::new(),
            pending_skill_load: Vec::new(),
            pending_bounty_load: Vec::new(),
            open_heats: HashMap::new(),
            pending_smith: Vec::new(),
            next_job: 0,
            pending_hero_load: Vec::new(),
            db_writes,
            board,
            gear_dirty,
        }
    }

    /// Publish who is in which world, for the browser (`SC-9`).
    ///
    /// One row per LIVE world — not per player — so this is a handful of small structs
    /// however many people are online. A tutorial corridor is never listed: it is
    /// onboarding rather than a place, and a browser offering to put you in somebody
    /// else's walkthrough is offering the wrong thing.
    fn publish_worlds(&self) {
        let rows: Vec<meld_proto::http::WorldRow> = self
            .worlds
            .values()
            .filter(|w| !w.tutorial && !is_ephemeral_key(&w.key))
            .map(|w| meld_proto::http::WorldRow {
                seed: w.arena.seed,
                players: self.seated_count(&w.key) as i64,
                queued: self
                    .queues
                    .get(&w.key)
                    .map_or(0, |q| q.iter().map(|g| g.party.len()).sum::<usize>())
                    as i64,
                live: true,
                reach: w.arena.areas.last().map_or(0, |a| a.end_x as i64),
                updated_at: now_ms() as i64,
            })
            .collect();
        self.board.publish(rows);
    }

    /// **The world this player is in, if any.** THE routing lookup — every world-bound
    /// handler goes through here, so "which world did the caller mean" is answered in one
    /// place off one piece of state (`Session::world`) rather than by each call site.
    fn world_of(&self, player_id: &str) -> Option<&WorldActor> {
        let key = self.sessions.get(player_id)?.world.as_ref()?;
        self.worlds.get(key)
    }

    fn world_of_mut(&mut self, player_id: &str) -> Option<&mut WorldActor> {
        let key = self.sessions.get(player_id)?.world.clone()?;
        self.worlds.get_mut(&key)
    }

    /// A world's key: its seed, in the namespace the dive belongs to.
    fn namespaced_key(&self, tutorial: bool, seed: u64) -> String {
        if tutorial {
            tutorial_world_key(seed)
        } else {
            world_key_of(seed)
        }
    }

    /// **Matchmaking for a dive that named no world.** Picks the FULLEST live world with
    /// room for the arriving group, in the matching namespace; `None` means build a new
    /// one from a fresh roll.
    ///
    /// Fullest-with-room rather than emptiest, and that is the whole design: players who
    /// did not choose a world should end up in the same one, because a shared world with
    /// people in it is the thing worth having. Spreading them out would technically
    /// balance the tick and would make every unnamed diver feel like the only person
    /// online. Ties break on the key so the choice is reproducible rather than
    /// `HashMap`-iteration-order luck.
    fn choose_world(&self, tutorial: bool, arriving: usize) -> Option<String> {
        let cap = self.balance.world.max_divers_per_world;
        self.worlds
            .values()
            .filter(|w| w.tutorial == tutorial && !is_delve_key(&w.key))
            .filter(|w| w.run.runs.len() + arriving <= cap)
            .max_by(|a, b| {
                a.run
                    .runs
                    .len()
                    .cmp(&b.run.runs.len())
                    // `max_by` keeps the LAST maximum, so reverse the key comparison to
                    // land on the lowest key rather than the highest.
                    .then_with(|| b.key.cmp(&a.key))
            })
            .map(|w| w.key.clone())
    }

    /// Does this world have room for `arriving` more divers right now?
    ///
    /// ⚠️ **A queue AHEAD of you counts against you.** Seats freed by a leaver belong to
    /// whoever has been waiting, so a fresh arrival that only checked the live occupancy
    /// would walk straight past the line — and a queue that can be jumped is not a queue,
    /// it is a lottery with extra steps.
    fn fits(&self, world_key: &str, arriving: usize) -> bool {
        let seated = self.seated_count(world_key);
        let waiting: usize =
            self.queues.get(world_key).map_or(0, |q| q.iter().map(|g| g.party.len()).sum());
        seated + waiting + arriving <= self.balance.world.max_divers_per_world
    }

    /// Put a group in line for a full world and tell them where they stand.
    fn enqueue(
        &mut self,
        world_key: String,
        party: Vec<String>,
        initiator: &str,
        tutorial: bool,
    ) -> Vec<Outgoing> {
        // A group already waiting is re-stated rather than doubled: a client that
        // re-sends `run.enter_maze` while queued must not take a second place in line.
        self.dequeue(&party, None);
        let seed = self
            .worlds
            .get(&world_key)
            .map(|w| w.arena.seed)
            .unwrap_or_else(|| world_key.parse().unwrap_or(0));
        self.queues.entry(world_key.clone()).or_default().push(QueuedGroup {
            party,
            initiator: initiator.to_string(),
            tutorial,
            seed,
        });
        self.queue_positions(&world_key)
    }

    /// Drop `party` from every line they are in. `notify` sends `run.queue_left` with
    /// that reason to whoever was actually removed.
    fn dequeue(&mut self, party: &[String], notify: Option<&str>) -> Vec<Outgoing> {
        let mut out = Vec::new();
        let mut touched: Vec<String> = Vec::new();
        for (key, groups) in self.queues.iter_mut() {
            let before = groups.len();
            groups.retain(|g| {
                let mine = g.party.iter().any(|p| party.contains(p));
                if mine {
                    if let Some(reason) = notify {
                        for pid in &g.party {
                            out.push(out_msg(pid, &wr::QueueLeft { reason: reason.to_string() }));
                        }
                    }
                }
                !mine
            });
            if groups.len() != before {
                touched.push(key.clone());
            }
        }
        self.queues.retain(|_, g| !g.is_empty());
        // Everyone behind them moved up, and a position nobody restates is a position
        // that goes stale on screen.
        for key in touched {
            out.extend(self.queue_positions(&key));
        }
        out
    }

    /// Tell everyone waiting on `world_key` where they stand.
    fn queue_positions(&self, world_key: &str) -> Vec<Outgoing> {
        let Some(groups) = self.queues.get(world_key) else { return Vec::new() };
        let cap = self.balance.world.max_divers_per_world;
        let seated = self.seated_count(world_key);
        let mut out = Vec::new();
        // Seats the groups ahead of you will take when they go in. This is why the wire
        // carries it separately from `position`: the queue holds GROUPS, so being second
        // in line behind a party of four is a longer wait than being second implies.
        let mut ahead = 0usize;
        for (i, g) in groups.iter().enumerate() {
            let needed = (seated + ahead + g.party.len()).saturating_sub(cap);
            for pid in &g.party {
                out.push(out_msg(
                    pid,
                    &wr::Queued {
                        world_seed: g.seed,
                        position: i + 1,
                        seats_needed: needed,
                    },
                ));
            }
            ahead += g.party.len();
        }
        out
    }

    /// A seat opened on `world_key` — admit whoever has been waiting longest and fits.
    ///
    /// ⚠️ **Strictly in order: the head of the line either goes in or nobody does.**
    /// Skipping a party of four to admit a solo behind them is what makes a queue
    /// unfair in exactly the way that gets noticed, and it can starve a big group
    /// forever on a world with steady solo churn.
    fn drain_queue(&mut self, world_key: &str) -> (Vec<Outgoing>, bool) {
        let cap = self.balance.world.max_divers_per_world;
        let mut out = Vec::new();
        let mut runaway = false;
        // A belt to the `admitting` brace: this loop pops, so anything that put a group
        // back would spin it. Bounded by the line's own length, so a regression costs a
        // dropped admission and a log line rather than a hung game loop.
        let mut pops_left = self.queues.get(world_key).map_or(0, |q| q.len());
        loop {
            let seated = self.seated_count(world_key);
            let Some(next) = self.queues.get(world_key).and_then(|q| q.first()) else { break };
            if seated + next.party.len() > cap {
                break;
            }
            if pops_left == 0 {
                tracing::error!(key = %world_key, "world.queue: drain did not terminate");
                runaway = true;
                break;
            }
            pops_left -= 1;
            let group = self.queues.get_mut(world_key).and_then(|q| {
                if q.is_empty() {
                    None
                } else {
                    Some(q.remove(0))
                }
            });
            let Some(group) = group else { break };
            // Anyone who disconnected while waiting is simply gone; a group with nobody
            // left in it is dropped rather than admitted as an empty run.
            let party: Vec<String> =
                group.party.into_iter().filter(|p| self.sessions.contains_key(p)).collect();
            if party.is_empty() {
                continue;
            }
            out.extend(self.form_run(Dive {
                party,
                initiator: group.initiator,
                client_seq: None,
                tutorial: group.tutorial,
                hub: None,
                seed: Some(group.seed),
                dungeon_mode: false,
                delve: None,
                // The head of the line, past the cap check above: admit, never re-queue.
                admitting: true,
            }));
        }
        self.queues.retain(|_, g| !g.is_empty());
        out.extend(self.queue_positions(world_key));
        (out, runaway)
    }

    /// How many divers the Router has seated in this world. THE answer for admission —
    /// the cap, the queue and the browser all ask here rather than reading a world.
    fn seated_count(&self, world_key: &str) -> usize {
        self.seated.get(world_key).map_or(0, |s| s.len())
    }

    /// Is this player in a run? Derived from the routing entry rather than stored beside
    /// it — two sources of truth for "am I in a world" is how a session ends up unable to
    /// dive again because a flag outlived the world it described.
    fn in_instance(&self, player_id: &str) -> bool {
        self.sessions.get(player_id).is_some_and(|s| s.world.is_some())
    }

    async fn run(mut self, mut rx: mpsc::Receiver<ServerEvent>) {
        // CANON §W5: a hibernated world reloads on first joiner. Read at boot rather than
        // lazily, because this is the one moment the loop is allowed to await Postgres —
        // once the tick is running, every DB touch goes down `db_writes`.
        if self.balance.world_persist.enabled {
            match self.db.list_worlds().await {
                Ok(saves) => {
                    for save in saves {
                        tracing::info!(
                            key = %save.world_key,
                            seed = save.seed,
                            tick = save.tick_count,
                            generation = save.shift_generation,
                            sections = save.sections,
                            "world.persist: a world was waiting"
                        );
                        self.restore.insert(save.world_key.clone(), save);
                    }
                }
                Err(e) => tracing::error!("world.persist: load failed, seeding fresh: {e}"),
            }
        }
        let tick_ms = self.balance.battle.tick_ms.max(10);
        let mut ticker = tokio::time::interval(Duration::from_millis(tick_ms));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                maybe = rx.recv() => match maybe {
                    Some(ev) => {
                        let out = self.handle_event(ev).await;
                        self.dispatch(out);
                    }
                    None => break, // all senders dropped
                },
                _ = ticker.tick() => {
                    // Every world advances on the one tick. Still ONE task, so the
                    // no-locks invariant (CANON §S) holds exactly as it did with a single
                    // world — what changed is only how many `Arena`s it owns. Collected
                    // before dispatch because applying a world's effects can tear down
                    // ANOTHER entry in the map (a last diver leaving), and that must not
                    // happen while this loop borrows it.
                    let mut out = Vec::new();
                    let mut effects = Vec::new();
                    for w in self.worlds.values_mut() {
                        let (o, e) = w.tick();
                        out.extend(o);
                        effects.extend(e);
                    }
                    self.apply_world_effects(effects);
                    self.dispatch(out);
                }
            }
            // Async DB side-effects that feed session/run state back run after
            // either arm (they only await Postgres when there is pending work —
            // a fresh connect or a completed extraction, not every tick). Deaths,
            // harvest XP and renames are fire-and-forget and go to `run_db_writer`
            // off this task, so the tick never blocks on those round-trips.
            self.expire_heats();
            // Anything the Vault changed over HTTP since the last tick queues the same
            // reload a fresh connection does. Collected immediately before the flush that
            // consumes it, so a note left mid-tick is never carried a whole tick further
            // than it has to be.
            self.pending_gear_load.extend(self.gear_dirty.drain());
            self.flush_gear_loads().await;
            self.flush_skill_loads().await;
            self.flush_smith_jobs().await;
            self.flush_hero_loads().await;
            self.flush_bounty_loads().await;
            let banked = self.complete_extractions().await;
            self.dispatch(banked);
            let mut channels = Vec::new();
            for w in self.worlds.values_mut() {
                channels.extend(w.advance_harvests());
                channels.extend(w.advance_building());
                w.respawn_delve_packs(now_ms());
            }
            self.dispatch(channels);
            self.hibernate_worlds();
            // Cheap (one small row per live world) and it has to be after the tick, or a
            // world stood up this pass is invisible to the browser until the next one.
            self.publish_worlds();
        }
    }

    /// Write each world's delta out on its OWN cadence (`[world_persist]
    /// save_every_ticks`). Measured in WORLD ticks, so a world nobody is standing in —
    /// which still shifts, still regrows, and is exactly the case persistence exists for
    /// — is saved at the same rate as a busy one, and a busy world's saves can never
    /// starve a quiet one's (the high-water mark is per-world, not per-Router).
    fn hibernate_worlds(&mut self) {
        if !self.balance.world_persist.enabled {
            return;
        }
        let every = self.balance.world_persist.save_every_ticks.max(1);
        let dormant_after = self.balance.world_persist.dormant_after_ticks;
        // Worlds that have been empty long enough go to sleep: saved, then dropped out of
        // memory so they stop costing a creature step every tick. They come back on the
        // next dive into them, through the same `restore` path a server restart uses.
        let mut asleep: Vec<String> = Vec::new();
        for w in self.worlds.values_mut() {
            if w.tutorial || is_ephemeral_key(&w.key) {
                continue;
            }
            let dormant = w
                .empty_since
                .is_some_and(|since| w.tick_count >= since + dormant_after);
            if !dormant && w.tick_count < w.last_save_tick + every {
                continue;
            }
            w.last_save_tick = w.tick_count;
            let save = w.world_save();
            if dormant {
                // Keep the save so the next diver stands the same world back up rather
                // than rolling a fresh one under the same name.
                //
                // ⚠️ **Stamp it on the way out.** `world_save` leaves `updated_at_ms` at 0
                // because Postgres fills it in from `now()` — but this copy never goes
                // through Postgres, and a 0 here reads to the wake path as "asleep since
                // 1970", which would ask `advance_to` to catch up fifty-six years.
                let mut save = save.clone();
                save.updated_at_ms = now_ms() as i64;
                self.restore.insert(w.key.clone(), save);
                asleep.push(w.key.clone());
                tracing::info!(
                    key = %w.key,
                    tick = w.tick_count,
                    "world.persist: hibernating an empty world"
                );
            }
            let _ = self.db_writes.send(DbWrite::SaveWorld(Box::new(save)));
        }
        for key in asleep {
            self.worlds.remove(&key);
            // It was empty — that is why it slept — so this only drops an empty entry.
            // Leaving it would grow the map by one key per world that ever existed.
            self.seated.remove(&key);
        }
    }

    fn dispatch(&mut self, out: Vec<Outgoing>) {
        if out.is_empty() {
            return;
        }
        let ts = now_ms();
        let mut slow: Vec<String> = Vec::new();
        for o in out {
            if let Some(s) = self.sessions.get_mut(&o.player_id) {
                // Build the envelope by embedding the already-serialized payload
                // bytes verbatim — `msg_type` is a static wire literal (no escaping
                // needed) and `RawValue::get()` is the payload's raw JSON, so the
                // (large) body is never walked again here.
                let env = format!(
                    "{{\"type\":\"{}\",\"seq\":{},\"ts\":{},\"payload\":{}}}",
                    o.msg_type,
                    s.seq_out,
                    ts,
                    o.payload.get(),
                );
                s.seq_out = s.seq_out.wrapping_add(1);
                // Non-blocking: the loop must never park on a slow socket. A full
                // buffer means the client is too far behind to catch up — drop it.
                if let Err(mpsc::error::TrySendError::Full(_)) = s.out.try_send(env) {
                    slow.push(o.player_id.clone());
                }
            }
        }
        // Force-disconnect over-buffered clients: removing the session drops its
        // `out` sender, ending the gateway writer, which triggers the normal
        // `Disconnected` cleanup path. Better a reconnect than an unbounded queue.
        for pid in slow {
            tracing::warn!("dropping slow client {pid}: outbound buffer full");
            self.sessions.remove(&pid);
        }
    }

    // --- event handling -----------------------------------------------------

    async fn handle_event(&mut self, ev: ServerEvent) -> Vec<Outgoing> {
        match ev {
            ServerEvent::Connected {
                player_id,
                username,
                session_id,
                out,
            } => {
                // The gateway already sent `session.authenticated` (seq 1), so
                // the server-side counter continues at 2.
                self.sessions.insert(
                    player_id.clone(),
                    Session {
                        username,
                        out,
                        session_id,
                        seq_out: 2,
                        last_client_seq: 0,
                        world: None,
                        gear_bonuses: Vec::new(),
                        forging_level: None,
                        character_class: CharacterClass::Explorer,
                        party_comp: None,
                        hero_names: None,
                        hero_rows: None,
                        has_dived: false,
                        tutorial_town_seen: false,
                        tutorial_run_seen: false,
                        deepest_ever: 0,
                        unlocks: None,
                        pending_materials: Vec::new(),
                        hunts: None,
                        snap_delta: false,
                    },
                );
                self.order.push(player_id.clone());
                self.pending_gear_load.push(player_id.clone());
                // The city anvil lays its heat out against the caller's own Forging
                // level, so it is needed from the moment they connect, not just on a dive.
                self.pending_skill_load.push(player_id.clone());
                self.pending_hero_load.push(player_id);
                Vec::new()
            }
            ServerEvent::Disconnected { player_id } => {
                // Drop the player from any lobby first (notifying the rest), then
                // from the instance, and only THEN from the session. The leaver's own
                // `lobby.closed` is discarded since their socket is gone.
                //
                // ⚠️ **The session has to outlive the world work.** Which world a player
                // is in now lives on their `Session` (SC-3's routing entry), so removing
                // the session first would leave `world_of` with nothing to answer from —
                // the abandoned-run burn would silently not fire and the leaver would
                // stay enrolled in a world nothing could ever drop them from. It was safe
                // in the other order only while "the world" was a field on the Router.
                let mut out = self.leave_lobby(&player_id);
                // …and out of any line they were standing in. No `run.queue_left` for
                // the leaver — their socket is gone — but everyone behind them moves up
                // and has to be told.
                out.extend(self.dequeue(std::slice::from_ref(&player_id), None));
                // A disconnect that drops a still-unresolved run ends it
                // `abandoned` — the other red-burning end (spec §5): any
                // equipped Vault-owned red gear is permanently deleted.
                let abandoned = self.world_of(&player_id).is_some_and(|inst| {
                    inst.run
                        .runs
                        .iter()
                        .any(|r| r.player_id == player_id && r.result.is_none())
                });
                if abandoned {
                    let _ = self.db_writes.send(DbWrite::BurnEphemeral(player_id.clone()));
                }
                self.remove_from_instance(&player_id);
                self.sessions.remove(&player_id);
                self.order.retain(|p| p != &player_id);
                self.pending_gear_load.retain(|p| p != &player_id);
                self.pending_skill_load.retain(|p| p != &player_id);
                self.pending_bounty_load.retain(|p| p != &player_id);
                self.pending_hero_load.retain(|p| p != &player_id);
                out
            }
            ServerEvent::Client { player_id, raw } => {
                // A dive is about to (re)seed the run's Backpack from whatever
                // materials are pending withdrawal — make sure that's fresh
                // *before* `form_run` runs synchronously inside `handle_client`
                // (see `flush_pending_materials`'s doc comment for why this can't
                // just be queued like the gear-bonus reload).
                if raw.msg_type == wr::EnterMaze::TYPE {
                    self.flush_pending_materials(&player_id).await;
                    self.ensure_starter_gear_for(&player_id).await;
                }
                self.handle_client(&player_id, raw)
            }
        }
    }

    /// Drop a player's overworld/run state from the world (on disconnect, or when
    /// their run ends).
    ///
    /// **The world is NOT torn down when the last diver leaves** (CANON §W1): it is a
    /// place, and it is still there — same seed, same ground you cleared, same Shift
    /// schedule ticking — when you or anyone else comes back. What used to justify the
    /// teardown was that a felled creature never returned and the second dive found an
    /// empty map; `Arena::regrow` and the Shift are what answer that now, and they
    /// answer it as content rather than as amnesia.
    ///
    /// A TUTORIAL world is the one exception and still dies with its diver. The guided
    /// first dive is onboarding — a fixed biome order and a centred, obstacle-free area
    /// 0 — so persisting it would hand the next player a world that had already been
    /// walked, and hand the returning one a corridor they had already seen.
    fn remove_from_instance(&mut self, player_id: &str) {
        let Some(key) = self.sessions.get_mut(player_id).and_then(|s| s.world.take()) else {
            return;
        };
        let Some(inst) = self.worlds.get_mut(&key) else {
            return;
        };
        inst.forget_player(player_id);
        if let Some(roster) = self.seated.get_mut(&key) {
            roster.remove(player_id);
        }
        // A world OUTLIVES its divers (CANON §W1) — it keeps shifting, regrowing and
        // holding what players built — so an empty one stays in the map and keeps
        // ticking, and `hibernate_worlds` is what eventually puts it to sleep. Only the
        // two worlds that are not places come down immediately: a tutorial corridor, and
        // any world at all when persistence is off (there is then nowhere for it to have
        // outlived anybody).
        if inst.run.runs.is_empty() {
            if inst.tutorial || is_ephemeral_key(&key) || !self.balance.world_persist.enabled {
                self.worlds.remove(&key);
                self.seated.remove(&key);
            } else {
                inst.empty_since = Some(inst.tick_count);
            }
        }
        // A seat just opened. Anyone waiting for THIS world moves up, and the head of
        // the line goes in if it now fits — `drain_queue` is the only admission path, so
        // a freed seat cannot be taken by a fresh arrival that never queued.
        let (admitted, _) = self.drain_queue(&key);
        self.dispatch(admitted);
    }

    /// A player's run has ended (extracted or died): release them so they can
    /// dive again from the hub. Clears the session's in-instance flag and drops
    /// their run/avatar/bookkeeping from the shared instance (tearing the
    /// instance down if they were the last one). Without this, `in_instance`
    /// stays `true` after a run ends and the next `enter_maze` is rejected with
    /// "A run is already active for you." — the extract-or-die loop can't close.
    /// CL-1: a milestone landed — work out what it unlocks for this account,
    /// persist it, and announce it. Everything is decided against the session's
    /// in-memory set, so a milestone reported every tick still only ever grants
    /// once, and the DB write can lag without letting it grant twice.
    fn grant_milestone(&mut self, player_id: &str, milestone: meld_proto::unlocks::Milestone) {
        let Some(owned) = self.sessions.get(player_id).and_then(|s| s.unlocks.clone()) else {
            return; // unlocks not loaded yet — nothing to compare against
        };
        let newly = meld_proto::unlocks::granted_by(milestone, &owned);
        if newly.is_empty() {
            return;
        }
        let keys: Vec<String> = newly.iter().map(|u| u.key.to_string()).collect();
        let mut owned = owned;
        owned.extend(keys.iter().cloned());
        owned.sort();
        if let Some(s) = self.sessions.get_mut(player_id) {
            s.unlocks = Some(owned.clone());
        }
        let _ = self
            .db_writes
            .send(DbWrite::Unlocks(player_id.to_string(), keys));
        let deepest = self.sessions.get(player_id).map(|s| s.deepest_ever).unwrap_or(0);
        let msg = unlock_inventory(&owned, &newly, true, deepest);
        self.dispatch(vec![out_msg(player_id, &msg)]);
    }

    /// AD-4: offer a fact to every posted hunt and credit the ones that want it.
    ///
    /// Decided against the session's in-memory board, like `grant_milestone`: the cap
    /// and the completion crossing are settled here, so several kills in one tick
    /// cannot each announce the same finish and the DB write can lag without paying
    /// twice. A claimed hunt is inert.
    fn credit_hunts(&mut self, player_id: &str, fact: &HuntFact) {
        let Some(board) = self.sessions.get(player_id).and_then(|s| s.hunts.clone()) else {
            return;
        };
        let ev = fact.as_event();
        let mut moved: Vec<(String, i32, i32, i32, bool)> = Vec::new();
        for def in meld_proto::hunts::HUNTS {
            // Only a taken hunt is on the board: counting one nobody took would fill it
            // here while the DB stayed at 0, and it would never be credited again.
            let Some(&(progress, claimed)) = board.get(def.key) else {
                continue;
            };
            let target = def.goal.target();
            if claimed || progress >= target {
                continue;
            }
            let delta = def.goal.credits(&ev);
            if delta <= 0 {
                continue;
            }
            let now = (progress + delta).min(target);
            moved.push((def.key.to_string(), delta, now, target, now >= target));
        }
        if moved.is_empty() {
            return;
        }
        if let Some(s) = self.sessions.get_mut(player_id) {
            if let Some(b) = s.hunts.as_mut() {
                for (key, _, now, _, _) in &moved {
                    let e = b.entry(key.clone()).or_insert((0, false));
                    e.0 = *now;
                }
            }
        }
        // A finished hunt stops being tracked, so the world's copy is refreshed from the
        // same board the credit just moved.
        let targets = self
            .sessions
            .get(player_id)
            .and_then(|s| s.hunts.as_ref())
            .map(quarry_targets);
        if let (Some(w), Some(t)) = (self.world_of_mut(player_id), targets) {
            w.quarry.insert(player_id.to_string(), t);
        }
        let mut out = Vec::new();
        for (key, delta, now, target, complete) in moved {
            let _ = self.db_writes.send(DbWrite::HuntProgress(
                player_id.to_string(),
                key.clone(),
                delta,
                target,
            ));
            let name = meld_proto::hunts::hunt(&key).map_or(key.clone(), |d| d.name.to_string());
            out.push(out_msg(
                player_id,
                &wr::HuntProgress { key, name, progress: now, target, complete },
            ));
        }
        self.dispatch(out);
    }

    /// AD-4: a bounty's mark is down. Record it and say so; the Den pays at the board.
    fn finish_bounty(&mut self, player_id: &str, bounty_id: &str, mark: &str) {
        let _ = self.db_writes.send(DbWrite::BountyFelled(
            player_id.to_string(),
            bounty_id.to_string(),
        ));
        let name = meld_world::boss_display_name(mark);
        self.dispatch(vec![out_msg(
            player_id,
            &wr::HuntProgress {
                key: format!("bounty:{bounty_id}"),
                name: format!("{name} is down"),
                progress: 1,
                target: 1,
                complete: true,
            },
        )]);
    }

    fn release_from_run(&mut self, player_id: &str) {
        // The routing entry is cleared by `remove_from_instance` itself — it is what
        // tells that function WHICH world to drop the player from, so clearing it first
        // would leave them enrolled in a world nothing can reach any more.
        self.remove_from_instance(player_id);
    }

    /// Apply the world actor's emitted [`WorldEffect`]s. World-scoped tick/handler
    /// logic can't touch the Router's sessions or tear the world down mid-borrow,
    /// so it returns these and the Router applies them once the world borrow ends.
    fn apply_world_effects(&mut self, effects: Vec<WorldEffect>) {
        for e in effects {
            match e {
                WorldEffect::ReleaseFromRun(pid) => self.release_from_run(&pid),
                WorldEffect::Milestone {
                    player_id,
                    milestone,
                } => self.grant_milestone(&player_id, milestone),
                WorldEffect::SetSessionHeroName {
                    player_id,
                    slot,
                    name,
                } => {
                    if let Some(s) = self.sessions.get_mut(&player_id) {
                        let mut v = s.hero_names.clone().unwrap_or_default();
                        while v.len() <= slot {
                            v.push(generated_hero_name(&player_id, v.len()));
                        }
                        v[slot] = name;
                        s.hero_names = Some(v);
                    }
                }
                WorldEffect::SmithJob(job) => self.open_heat(*job),
                WorldEffect::Hunt { player_id, fact } => self.credit_hunts(&player_id, &fact),
                WorldEffect::DelveFloor { player_id, delve, posting, last_floor } => {
                    let _ = self.db_writes.send(DbWrite::DelveFloor(player_id, delve, posting, last_floor));
                }
                WorldEffect::BountyFelled {
                    player_id,
                    bounty_id,
                    mark,
                } => self.finish_bounty(&player_id, &bounty_id, &mark),
                WorldEffect::SetSessionHeroRow {
                    player_id,
                    slot,
                    back,
                } => {
                    if let Some(s) = self.sessions.get_mut(&player_id) {
                        let mut v = s.hero_rows.clone().unwrap_or_default();
                        while v.len() <= slot {
                            v.push(false);
                        }
                        v[slot] = back;
                        s.hero_rows = Some(v);
                    }
                }
            }
        }
    }

    /// Say something to the other people on the server.
    ///
    /// Router-level, not world-level, and that is the point: chat has to work in town, in
    /// a lobby and mid-dive alike, and only the Router can see all three. A world-scoped
    /// handler would have silently swallowed every line said by anyone not currently in a
    /// maze — which is most people, most of the time.
    ///
    /// The sender's name and the timestamp are stamped HERE. A client that supplied either
    /// is a client that can impersonate, and a chat line is the one message whose whole
    /// value is that you can trust who it came from.
    fn handle_say(&mut self, player_id: &str, raw: RawEnvelope) -> Vec<Outgoing> {
        let req: wc::Say = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => {
                return vec![error(
                    player_id,
                    ErrorCode::ValidationError,
                    "bad chat.say",
                    Some(raw.seq),
                )]
            }
        };
        let text: String = req.text.trim().chars().take(wc::TEXT_MAX).collect();
        if text.is_empty() {
            return vec![error(
                player_id,
                ErrorCode::ValidationError,
                "nothing to say",
                Some(raw.seq),
            )];
        }
        let Some(me) = self.sessions.get(player_id) else {
            return Vec::new();
        };
        let (username, mine) = (me.username.clone(), me.world.clone());
        // `Party` is "the people you are actually among": everyone in YOUR world if you
        // are in one, everyone still in town if you are not. It compared
        // `in_instance == in_instance` — "are we both in some run" — which was the honest
        // scope while there was exactly one world and leaks the moment there are two:
        // parties in different seeds would have heard each other. `Channel::World` stays
        // server-global on purpose; it is the general channel, not "this world".
        // LC-1's ward sharding is what narrows `Party` to proximity later.
        let room: Vec<&str> = self
            .sessions
            .iter()
            .filter(|(_, s)| match req.channel {
                wc::Channel::World => true,
                wc::Channel::Party => s.world == mine,
            })
            .map(|(pid, _)| pid.as_str())
            .collect();
        broadcast(
            room,
            &wc::Line {
                player_id: player_id.to_string(),
                username,
                text,
                channel: req.channel,
                ts: now_ms(),
            },
        )
    }

    fn handle_client(&mut self, player_id: &str, raw: RawEnvelope) -> Vec<Outgoing> {
        // Per-session monotonic seq check (realtime-protocol.md §Sequencing).
        {
            let Some(s) = self.sessions.get_mut(player_id) else {
                return Vec::new();
            };
            if raw.seq <= s.last_client_seq {
                return vec![error(
                    player_id,
                    ErrorCode::SequenceError,
                    "seq must strictly increase",
                    Some(raw.seq),
                )];
            }
            s.last_client_seq = raw.seq;
        }

        match raw.msg_type.as_str() {
            ws::Heartbeat::TYPE => vec![out_msg(
                player_id,
                &ws::HeartbeatAck {
                    client_seq: raw.seq,
                    server_ts: now_ms(),
                },
            )],
            wr::EnterMaze::TYPE => self.handle_enter_maze(player_id, raw),
            // Giving up on a full world. Scoped to the CALLER only — a lobby member who
            // walks away does not drag the rest of their party out of the line with
            // them; the group simply needs one seat fewer, which `queue_positions`
            // re-states on the way out.
            wr::LeaveQueue::TYPE => {
                self.dequeue(&[player_id.to_string()], Some("left"))
            }
            wl::Create::TYPE => self.handle_lobby_create(player_id, raw),
            wl::Join::TYPE => self.handle_lobby_join(player_id, raw),
            wl::Ready::TYPE => self.handle_lobby_ready(player_id, raw),
            wl::Leave::TYPE => self.handle_lobby_leave(player_id, raw.seq),
            wl::Start::TYPE => self.handle_lobby_start(player_id, raw.seq),
            wo::TownSeen::TYPE => self.handle_onboarding_town_seen(player_id, raw.seq),
            wo::RunSeen::TYPE => self.handle_onboarding_run_seen(player_id, raw.seq),
            wr::BeginExtraction::TYPE => {
                let (out, eff) = match self.world_of_mut(player_id) {
                    Some(w) => w.handle_begin_extraction(player_id, raw),
                    None => (
                        vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))],
                        Vec::new(),
                    ),
                };
                self.apply_world_effects(eff);
                out
            }
            wr::BuildStation::TYPE => {
                let (out, eff) = match self.world_of_mut(player_id) {
                    Some(w) => w.handle_build_station(player_id, raw),
                    None => (
                        vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))],
                        Vec::new(),
                    ),
                };
                self.apply_world_effects(eff);
                out
            }
            wr::Strike::TYPE => self.handle_strike(player_id, raw),
            wr::TeardownStation::TYPE => {
                let (out, eff) = match self.world_of_mut(player_id) {
                    Some(w) => w.handle_teardown_station(player_id, raw),
                    None => (
                        vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))],
                        Vec::new(),
                    ),
                };
                self.apply_world_effects(eff);
                out
            }
            wr::SmithRequest::TYPE => {
                // In a run you work at a STATION someone raised; in town you work at the
                // city anvil, where the only smith is you. Same message, same heat, same
                // rules — the difference is only whose skill is doing it.
                let in_run = self
                    .world_of(player_id)
                    .is_some_and(|w| w.run.runs.iter().any(|r| r.player_id == player_id));
                let (out, eff) = if in_run {
                    self.world_of_mut(player_id)
                        .map(|w| w.handle_smith_request(player_id, raw))
                        .unwrap_or_default()
                } else {
                    (self.handle_anvil_request(player_id, raw), Vec::new())
                };
                self.apply_world_effects(eff);
                out
            }
            wr::Harvest::TYPE => {
                let (out, eff) = match self.world_of_mut(player_id) {
                    Some(w) => w.handle_harvest(player_id, raw),
                    None => (
                        vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))],
                        Vec::new(),
                    ),
                };
                self.apply_world_effects(eff);
                out
            }
            wr::PsykerHold::TYPE => {
                let out = match self.world_of_mut(player_id) {
                    Some(w) => w.handle_psyker_hold(player_id, raw),
                    None => {
                        vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))]
                    }
                };
                out
            }
            wr::BuildStructure::TYPE => match self.world_of_mut(player_id) {
                Some(w) => w.handle_build_structure(player_id, raw),
                None => vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))],
            },
            wr::RepairStructure::TYPE => match self.world_of_mut(player_id) {
                Some(w) => w.handle_repair_structure(player_id, raw),
                None => vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))],
            },
            wr::DemolishStructure::TYPE => match self.world_of_mut(player_id) {
                Some(w) => w.handle_demolish_structure(player_id, raw),
                None => vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))],
            },
            wr::UseItem::TYPE => {
                let (out, eff) = match self.world_of_mut(player_id) {
                    Some(w) => w.handle_use_item(player_id, raw),
                    None => (
                        vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))],
                        Vec::new(),
                    ),
                };
                self.apply_world_effects(eff);
                out
            }
            wr::MoveItem::TYPE => {
                let (out, eff) = match self.world_of_mut(player_id) {
                    Some(w) => w.handle_move_item(player_id, raw),
                    None => (
                        vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))],
                        Vec::new(),
                    ),
                };
                self.apply_world_effects(eff);
                out
            }
            wc::Say::TYPE => self.handle_say(player_id, raw),
            wr::CancelHarvest::TYPE => {
                let (out, eff) = match self.world_of_mut(player_id) {
                    Some(w) => w.handle_cancel_harvest(player_id, raw),
                    None => (
                        vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))],
                        Vec::new(),
                    ),
                };
                self.apply_world_effects(eff);
                out
            }
            wr::OpenChest::TYPE => {
                let (out, eff) = match self.world_of_mut(player_id) {
                    Some(w) => w.handle_open_chest(player_id, raw),
                    None => (
                        vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))],
                        Vec::new(),
                    ),
                };
                self.apply_world_effects(eff);
                out
            }
            wr::Shop::TYPE => match (self.world_of_mut(player_id), serde_json::from_value::<wr::Shop>(raw.payload)) {
                (Some(w), Ok(r)) => w.dungeon_shop(player_id, r, raw.seq),
                (None, _) => vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))],
                (_, Err(_)) => vec![error(player_id, ErrorCode::ValidationError, "bad shop", Some(raw.seq))],
            },
            wr::DisarmTrap::TYPE => {
                let req: Result<wr::DisarmTrap, _> = serde_json::from_value(raw.payload);
                match (self.world_of_mut(player_id), req) {
                    (Some(w), Ok(r)) => w.disarm_dungeon_trap(player_id, &r.entity_id, raw.seq),
                    (None, _) => {
                        vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))]
                    }
                    (_, Err(_)) => {
                        vec![error(player_id, ErrorCode::ValidationError, "bad disarm_trap", Some(raw.seq))]
                    }
                }
            }
            wm::SnapshotMode::TYPE => {
                let Ok(req) = serde_json::from_value::<wm::SnapshotMode>(raw.payload) else {
                    return vec![error(player_id, ErrorCode::ValidationError, "bad snapshot_mode", Some(raw.seq))];
                };
                if let Some(s) = self.sessions.get_mut(player_id) {
                    s.snap_delta = req.delta;
                }
                if let Some(w) = self.world_of_mut(player_id) {
                    w.set_delta_snapshots(player_id, req.delta);
                }
                Vec::new()
            }
            wr::WatchBattle::TYPE => {
                let (out, eff) = match self.world_of_mut(player_id) {
                    Some(w) => w.handle_watch_battle(player_id, raw),
                    None => (
                        vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))],
                        Vec::new(),
                    ),
                };
                self.apply_world_effects(eff);
                out
            }
            wr::StopWatching::TYPE => {
                let (out, eff) = match self.world_of_mut(player_id) {
                    // Nothing to stop without a world, and asking is not an error: the
                    // client fires this off the same key that opened the feed.
                    Some(w) => w.handle_stop_watching(player_id, raw),
                    None => (Vec::new(), Vec::new()),
                };
                self.apply_world_effects(eff);
                out
            }
            wr::JoinBattle::TYPE => {
                let (out, eff) = match self.world_of_mut(player_id) {
                    Some(w) => w.handle_join_battle(player_id, raw),
                    None => (
                        vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))],
                        Vec::new(),
                    ),
                };
                self.apply_world_effects(eff);
                out
            }
            wr::RenameHero::TYPE => {
                let (out, eff) = match self.world_of_mut(player_id) {
                    Some(w) => w.handle_rename_hero(player_id, raw),
                    // No active run (party-builder pre-dive path): reproduce the
                    // pre-move no-world behaviour — validate, update only the session
                    // cache (for the NEXT dive) via the effect + persist, and return
                    // an empty roster (no world → no party).
                    None => match serde_json::from_value::<wr::RenameHero>(raw.payload) {
                        Ok(req) => {
                            let party_size = self.balance.battle.party_size_per_player.max(1) as i32;
                            let name: String = req.name.trim().chars().take(24).collect();
                            if name.is_empty() || req.slot < 0 || req.slot >= party_size {
                                (
                                    vec![error(player_id, ErrorCode::ValidationError, "Invalid hero name or slot.", Some(raw.seq))],
                                    Vec::new(),
                                )
                            } else {
                                let slot = req.slot as usize;
                                let _ = self.db_writes.send(DbWrite::HeroRename(
                                    player_id.to_string(),
                                    slot as i16,
                                    name.clone(),
                                ));
                                (
                                    vec![out_msg(player_id, &wr::Party { heroes: Vec::new(), synergies: Vec::new(), combos: Vec::new(), abilities: Vec::new() })],
                                    vec![WorldEffect::SetSessionHeroName {
                                        player_id: player_id.to_string(),
                                        slot,
                                        name,
                                    }],
                                )
                            }
                        }
                        Err(_) => (
                            vec![error(player_id, ErrorCode::ValidationError, "bad rename_hero", Some(raw.seq))],
                            Vec::new(),
                        ),
                    },
                };
                self.apply_world_effects(eff);
                out
            }
            wr::SetFormation::TYPE => {
                let (out, eff) = match self.world_of_mut(player_id) {
                    Some(w) => w.handle_set_formation(player_id, raw),
                    // No active run (party-builder pre-dive path): reproduce the
                    // pre-move no-world behaviour — validate, update only the session
                    // cache (for the NEXT dive) via the effect + persist, and return
                    // an empty roster (no world → no party).
                    None => match serde_json::from_value::<wr::SetFormation>(raw.payload) {
                        Ok(req) => {
                            let party_size = self.balance.battle.party_size_per_player.max(1) as i32;
                            if req.slot < 0 || req.slot >= party_size {
                                (
                                    vec![error(player_id, ErrorCode::ValidationError, "Invalid hero slot.", Some(raw.seq))],
                                    Vec::new(),
                                )
                            } else {
                                let slot = req.slot as usize;
                                let back = req.back_row;
                                let _ = self.db_writes.send(DbWrite::HeroFormation(
                                    player_id.to_string(),
                                    slot as i16,
                                    back,
                                ));
                                (
                                    vec![out_msg(player_id, &wr::Party { heroes: Vec::new(), synergies: Vec::new(), combos: Vec::new(), abilities: Vec::new() })],
                                    vec![WorldEffect::SetSessionHeroRow {
                                        player_id: player_id.to_string(),
                                        slot,
                                        back,
                                    }],
                                )
                            }
                        }
                        Err(_) => (
                            vec![error(player_id, ErrorCode::ValidationError, "bad set_formation", Some(raw.seq))],
                            Vec::new(),
                        ),
                    },
                };
                self.apply_world_effects(eff);
                out
            }
            wr::EquipLootBest::TYPE => {
                let (out, eff) = match self.world_of_mut(player_id) {
                    Some(w) => w.handle_equip_loot_best(player_id, raw),
                    None => (
                        vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))],
                        Vec::new(),
                    ),
                };
                self.apply_world_effects(eff);
                out
            }
            wr::EquipLoot::TYPE => {
                let (out, eff) = match self.world_of_mut(player_id) {
                    Some(w) => w.handle_equip_loot(player_id, raw),
                    None => (
                        vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))],
                        Vec::new(),
                    ),
                };
                self.apply_world_effects(eff);
                out
            }
            wr::EnterDungeon::TYPE => self.handle_enter_dungeon(player_id, raw),
            wm::MoveIntent::TYPE => {
                let (out, eff) = match self.world_of_mut(player_id) {
                    Some(w) => w.handle_move(player_id, raw),
                    None => (
                        vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))],
                        Vec::new(),
                    ),
                };
                self.apply_world_effects(eff);
                out
            }
            wb::SubmitAction::TYPE => {
                let (out, eff) = match self.world_of_mut(player_id) {
                    Some(w) => w.handle_submit(player_id, raw),
                    None => (
                        vec![error(player_id, ErrorCode::NotFound, "No battle.", Some(raw.seq))],
                        Vec::new(),
                    ),
                };
                self.apply_world_effects(eff);
                out
            }
            other => vec![error(
                player_id,
                ErrorCode::ValidationError,
                format!("unknown message type: {other}"),
                Some(raw.seq),
            )],
        }
    }

    /// DG-3b: deliberate descent into a hand-designed dungeon (`run.enter_dungeon`).
    fn handle_enter_dungeon(&mut self, player_id: &str, raw: RawEnvelope) -> Vec<Outgoing> {
        let seq = raw.seq;
        let req: wr::EnterDungeon = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => {
                return vec![error(player_id, ErrorCode::ValidationError, "bad enter_dungeon", Some(seq))]
            }
        };
        let Some(inst) = self.world_of_mut(player_id) else {
            return vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(seq))];
        };
        inst.enter_dungeon_by_id(player_id, &req.entity_id, seq)
    }

    fn handle_enter_maze(&mut self, player_id: &str, raw: RawEnvelope) -> Vec<Outgoing> {
        let client_seq = raw.seq;
        // Record the caller's party choice. The party builder sends an explicit
        // `party`; otherwise `character_class` is the lead and the server builds a
        // default mixed party around it.
        let req = serde_json::from_value::<wr::EnterMaze>(raw.payload).ok();
        let solo = req.as_ref().map(|e| e.solo).unwrap_or(false);
        // Read up front (not just before `form_run` as before): the guided
        // [T]-dive's party clamp right below needs to know it's tutorial-flagged too.
        let dungeon_mode = req.as_ref().is_some_and(|e| e.dungeon_mode);
        let wants_tutorial = !dungeon_mode && req.as_ref().and_then(|e| e.tutorial).unwrap_or(false);
        let party_comp = req.as_ref().and_then(|e| e.party.clone()).filter(|p| !p.is_empty());
        let chosen = req
            .as_ref()
            .and_then(|e| e.character_class)
            .or_else(|| party_comp.as_ref().and_then(|p| p.first().copied()))
            .unwrap_or(CharacterClass::Explorer);
        let names = req
            .as_ref()
            .and_then(|e| e.names.clone())
            .filter(|n| !n.is_empty());
        // CL-1: a party is clamped to what the account has EARNED — extra slots
        // dropped, unowned classes replaced by the Explorer. Clamped rather than
        // rejected, so a stale client (or a saved party from before a wipe) still
        // gets a dive instead of an error it can't act on.
        //
        // The guided [T]-dive is the one exception: its whole point is letting a
        // brand-new account try up to 4 different classes for that single dive, so
        // it clamps against the "live" class roster instead (`clamp_tutorial_party`)
        // rather than the account's real unlocks. Never written back to the account
        // — `s.party_comp` here is exactly as ephemeral as a normal dive's own choice
        // (see `form_run`'s party-size computation for the other half of this).
        let owned = self.sessions.get(player_id).and_then(|s| s.unlocks.clone());
        let party_comp = if wants_tutorial {
            party_comp.map(clamp_tutorial_party)
        } else if testing_delve() {
            Some(delve_test_party(party_comp))
        } else {
            match (&owned, party_comp) {
                (Some(owned), Some(p)) => Some(clamp_party_to_unlocks(p, owned)),
                (_, p) => p,
            }
        };
        let chosen = match &owned {
            Some(owned)
                if !wants_tutorial && !meld_proto::unlocks::owned_classes(owned).contains(&chosen) =>
            {
                CharacterClass::Explorer
            }
            _ => chosen,
        };
        if let Some(s) = self.sessions.get_mut(player_id) {
            s.character_class = chosen;
            s.party_comp = party_comp;
            // Only override the DB-loaded names if the client explicitly sent some.
            if names.is_some() {
                s.hero_names = names;
            }
        }
        // The caller can't already be in a run.
        if self
            .sessions
            .get(player_id)
            .map(|s| s.world.is_some())
            .unwrap_or(false)
        {
            return vec![error(
                player_id,
                ErrorCode::InvalidState,
                "A run is already active for you.",
                Some(client_seq),
            )];
        }
        // Co-op is the lobby flow — you can't solo/quick-enter while in a lobby.
        if self.player_lobby.contains_key(player_id) {
            return vec![error(
                player_id,
                ErrorCode::InvalidState,
                "You're in a lobby — start the dive from there.",
                Some(client_seq),
            )];
        }
        // Solo = a private instance for just the caller. Otherwise (legacy path,
        // used by the headless bot tests) group all waiting players up to the cap.
        let party_ids: Vec<String> = if solo {
            vec![player_id.to_string()]
        } else {
            self.order
                .iter()
                .filter(|p| {
                    self.sessions
                        .get(*p)
                        .map(|s| s.world.is_none() && !self.player_lobby.contains_key(*p))
                        .unwrap_or(false)
                })
                .take(meld_proto::limits::PARTY_MAX)
                .cloned()
                .collect()
        };
        if party_ids.is_empty() {
            return vec![error(
                player_id,
                ErrorCode::InvalidState,
                "No eligible players.",
                Some(client_seq),
            )];
        }
        let wants_hub = req.as_ref().and_then(|e| e.hub.clone());
        // SC-3: which world. A request, not a fact — `Started.world_seed` says where
        // they actually landed, and a full world refuses rather than silently forking.
        let wants_seed = req.as_ref().and_then(|e| e.seed);
        self.form_run(Dive {
            party: party_ids,
            initiator: player_id.to_string(),
            client_seq: Some(client_seq),
            tutorial: wants_tutorial,
            hub: wants_hub,
            seed: wants_seed,
            admitting: false,
            dungeon_mode,
            delve: req.as_ref().and_then(|e| e.delve.clone()),
        })
    }

    /// Enroll `party_ids` into a shared MazeInstance and emit `run.started` to
    /// each. The initiator's `run.started` echoes `client_seq`. Every enrolled
    /// player's session must already carry its `character_class` / `party_comp`.
    /// Test-only shorthand for a plain ARRIVAL. Keeps the call sites readable: the
    /// bundle exists so nobody reads `false, None, Some(x), false` positionally, and a
    /// test that spells out seven fields to say "somebody pressed dive" has just moved
    /// the unreadability rather than fixed it.
    #[cfg(test)]
    fn dive_as(
        &mut self,
        party: Vec<String>,
        who: &str,
        tutorial: bool,
        seed: Option<u64>,
    ) -> Vec<Outgoing> {
        self.form_run(Dive { tutorial, seed, ..Dive::arriving(party, who) })
    }

    fn form_run(&mut self, dive: Dive) -> Vec<Outgoing> {
        let dungeon_mode = dive.dungeon_mode;
        let asked_delve = dive.delve.clone();
        let (party_ids, initiator, client_seq, wants_tutorial, wants_hub, wants_seed, admitting) =
            dive.into_parts();
        let initiator = initiator.as_str();
        // PG-2 — where this dive departs from, and therefore what level its heroes start
        // at (`meld_run::base_run_level`). This was hard-coded to the Center Hub, which is
        // why every hero started every dive at level 1 and the ladder above roughly level
        // 16 was authored ahead of anything reachable.
        //
        // **THE AUTHORED DEEP HUBS ARE RETIRED, and `wants_hub` with them.** There were six
        // (d500 … d3250) gated on the account's all-time deepest distance from the `vanguard`
        // record. `BD-5`'s player-built forward towns replace them and the gate: you cannot
        // raise a town where you cannot stand, so the structure IS the proof you were there,
        // and a departure point that is HP-bearing and Shift-exposed makes the deep ladder a
        // loop you keep paying for rather than a list you tick off once.
        //
        // The authored ladder was also self-defeating — measured, the ground at d3200 demands
        // ~level 251 to survive four basic hits from a *standard* creature, and levels are
        // dive-scoped, so its top rung could only be unlocked by a party that had already
        // walked to d3250 at level 1. It required what it was meant to grant.
        //
        // What survives is the LOOKUP: a dive reads one distance and `base_run_level` turns
        // it into a starting level. When a town supplies that distance, this is where it
        // lands — the blockers are unchanged (spawn-at-distance, frontier generation around
        // it, and extraction still assuming d0 is the start).
        let _ = wants_hub;
        // `MELD_START_LEVEL=<n>` — DEV/QA, beside MELD_END_FIGHT / MELD_GEAR_TIER / MELD_POTIONS.
        //
        // It sets a DISTANCE, and the level follows from it, because level and depth are the
        // same fact in this game and decoupling them measures a party that cannot exist. The
        // two curves already agree: `base_run_level(d) = 1 + 0.078d` and creature level
        // `= d/12.5` both read 40 at d500, so a party started at its own level's distance meets
        // creatures of its own level — which is the whole point of asking for a level at all.
        //
        // Earlier this only overrode `base_run_level`, which handed out a level-40 party
        // standing in the level-1 ring. Every "middle game" number taken that way was really a
        // measurement of over-levelled trivia: d0→d185 cost such a party 5 HP across 10 fights.
        let dev_distance = std::env::var("MELD_START_LEVEL")
            .ok()
            .and_then(|v| v.trim().parse::<i32>().ok())
            .filter(|l| *l > 1)
            .map(|l| {
                let per = self.balance.runs.base_run_level_per_distance.max(1e-6);
                let capped = l.min(self.balance.runs.max_hero_level);
                (((capped - 1) as f64) / per).round() as i32
            });
        // `MELD_COAST=<distance>` — DEV/QA: start on the SHORELINE, looking at open water.
        //
        // ⚠️ THIS EXISTS BECAUSE THE SEA WAS UNPHOTOGRAPHABLE, and that cost a full day of
        // tuning water nobody could see. Every other hard-to-reach state in this game has a
        // flag for exactly this reason — `MELD_CITY` parks in the hub, `MELD_BATTLE` stages a
        // fight, `MELD_TALLY` holds a haul that otherwise rolls off before a capture lands,
        // `MELD_WORLD_FEEL=sky_t=` pins the time of day because nightfall arrives mid-session
        // and ruins the frame. The coastline had none: autoplay walks EAST into the maze, the
        // survey camera frames whatever the party is standing on, and the water is a wedge
        // behind you. Four separate water diagnoses were tuned against frames that turned out
        // not to contain any sea at all.
        //
        // A rendering feature you cannot put on screen on demand cannot be developed, only
        // guessed at.
        let coast_distance = std::env::var("MELD_COAST")
            .ok()
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|d| *d > 0.0);
        // `MELD_WATER=<distance>` — DEV/QA: start beside the nearest INLAND body of water.
        //
        // ⚠️ THE SIBLING OF `MELD_COAST`, AND IT EXISTS FOR THE SAME REASON, ONE RELEASE
        // LATER. Lakes, bogs and rivers shipped **invisible**: `inland_depth_at` was written,
        // mirrored into both shaders, carried through the uniform, filled by the client and
        // fed by the server, and never CALLED from a fragment — so every body of fresh water
        // in the game existed in the world model, blocked movement, and drew nothing.
        //
        // Nothing caught it. The unit tests all assert on the Rust field; the shader mirror
        // test compares the two shaders to each other and both were equally unwired; and
        // there was no way to put a lake on screen on demand, because inland water starts at
        // `water_min_reach` and is sparse, while autoplay walks the clear path — which water
        // is deliberately kept OFF. So the one check that would have caught it in a second,
        // looking at it, was the one check nobody could cheaply run.
        //
        // `MELD_COAST`'s own comment already said it: a rendering feature you cannot put on
        // screen on demand cannot be developed, only guessed at. This is that lesson applied
        // to the half of the water the flag did not cover.
        let water_distance = std::env::var("MELD_WATER")
            .ok()
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|d| *d > 0.0);
        let departure_hub_distance = dev_distance.unwrap_or(0);
        let speed = self.balance.world.avatar_speed_tiles_per_sec;

        // ------------------------------------------------------------------ SC-3
        // WHICH WORLD? A world's identity is its SEED (CANON §W1), so this is settled
        // before anything is built: the initiator either named one, or a fresh roll
        // names a new one. `MELD_SEED` still wins for the QA harness, which needs a
        // reproducible layout without a client able to ask for one.
        //
        // The tutorial decision has to be hoisted here with it, because it is what
        // decides whether this dive joins a NAMED world at all — a guided corridor is
        // onboarding rather than a place, so it gets a private key nobody can name.
        let force_biome: Option<&'static str> = std::env::var("MELD_BIOME")
            .ok()
            .and_then(|v| meld_world::BIOMES.iter().copied().find(|b| *b == v.trim()));
        let tutorial = force_biome.is_none()
            && !std::env::var("MELD_NO_TUTORIAL").is_ok_and(|v| v != "0")
            // The guided dive owns the first corridor; the sandbox wants open ground.
            && !build_sandbox()
            && (wants_tutorial || std::env::var("MELD_TUTORIAL").is_ok_and(|v| v != "0"));
        let instance_id = Uuid::now_v7().to_string();
        let named = env_seed("MELD_SEED").or(wants_seed);
        // `MELD_DELVE=<name>` — DEV/QA, off unless set: the dive starts already inside
        // that delve, which is otherwise reached only through a dungeon entrance (DG-11).
        let delve = std::env::var("MELD_DELVE").ok().or_else(|| {
            // An account whose unlocks have not loaded yet is not held to it: nothing is
            // known about it, and holding it would send a veteran down the first delve.
            let first_unfinished = party_ids.iter().any(|p| {
                self.sessions
                    .get(p)
                    .and_then(|s| s.unlocks.as_deref())
                    .is_some_and(|owned| !meld_proto::delves::first_delve_done(owned))
            });
            dungeon_mode.then(|| delve_to_enter(asked_delve.as_deref(), first_unfinished)).flatten()
        });
        // DG-40: a dive that goes straight down a delve never sees the overworld, so none is
        // made for it. A DEV/QA flag that stands the party somewhere out there, or forces
        // the descent into a dungeon that exits to it, keeps the real world.
        let delve_only = !tutorial
            && dev_distance.is_none()
            && coast_distance.is_none()
            && water_distance.is_none()
            && !build_sandbox()
            && std::env::var_os("MELD_DUNGEON").is_none()
            && delve
                .as_deref()
                .is_some_and(|n| meld_dungeon_content::by_name(n).is_some_and(|d| d.delve));
        // **AN UNNAMED DIVE IS A MATCHMAKING REQUEST, NOT A REQUEST FOR SOLITUDE.**
        // "Put me somewhere" has to keep meaning what it meant when there was one world,
        // or every diver who did not type a number would get a private world and the game
        // would quietly stop being multiplayer for anyone who has not been told about
        // seeds. `choose_world` packs them into the fullest world with room; only a NAMED
        // seed shards. (This is the matchmaking half of the Router's job, per
        // `proposals/server-scaling.md` Lever C.)
        let (world_key, seed) = match named {
            _ if delve_only => {
                let seed = named.unwrap_or_else(world_seed);
                (delve_world_key(&instance_id), seed)
            }
            Some(seed) => (self.namespaced_key(tutorial, seed), seed),
            None => match self.choose_world(tutorial, party_ids.len()) {
                Some(key) => {
                    let seed = self.worlds[&key].arena.seed;
                    (key, seed)
                }
                None => {
                    let seed = world_seed();
                    (self.namespaced_key(tutorial, seed), seed)
                }
            },
        };
        // A world is CAPPED and scale is many worlds (CANON §W1) — it holds unique
        // player-built structures, so a full one can never be auto-forked into a second
        // copy under the same name. A full one QUEUES.
        //
        // The check counts the divers ALREADY there plus the ones arriving, because a
        // lobby arrives as a group and admitting half of it is worse than admitting
        // none — which is also why the queue holds groups rather than players.
        //
        // ⚠️ **Only a NAMED world queues.** An unnamed dive is a matchmaking request and
        // `choose_world` has already overflowed it into a world with room; putting
        // somebody who asked for "anywhere" in a line for one particular place would be
        // answering a question they did not ask.
        // A delve is a new world every time, so there is never a line for one.
        if !delve_only && !admitting && !self.fits(&world_key, party_ids.len()) {
            return self.enqueue(world_key, party_ids, initiator, wants_tutorial);
        }

        // Build the world on the first entry into it.
        if !self.worlds.contains_key(&world_key) {
            // The tutorial is OPT-IN, not auto-forced on a first dive: the hub OFFERS the
            // guided Forest-first onboarding (centred, obstacle-free area 0) but a normal
            // dive is a randomized run, so a returning player isn't dropped into the same
            // corridor every `make play`. `wants_tutorial` comes from the client's
            // `run.enter_maze` `tutorial` flag; `MELD_TUTORIAL=1` forces it on for
            // headless/QA.
            // `MELD_END_FIGHT=1` — bring THE END FIGHT to the hub instead of walking an hour
            // out to it. It only moves where the encounter is placed: the three bosses carry
            // AUTHORED absolute stats (`set_piece`), so the fight you meet at d30 is
            // numerically the fight you would meet at d3200. That is the whole reason this
            // harness can be a one-line override rather than a fake.
            //
            // It does NOT make the fight winnable — a starting party dies in about a hit and
            // a half, which is the tuning working. Pair it with `MELD_GEAR_TIER` below to see
            // the other side of the gear gate.
            let balance = match std::env::var("MELD_END_FIGHT") {
                Ok(v) if v != "0" => {
                    let mut b = (*self.balance).clone();
                    b.encounters.end_fight_min_distance =
                        std::env::var("MELD_END_FIGHT_AT")
                            .ok()
                            .and_then(|v| v.trim().parse::<f64>().ok())
                            .unwrap_or(30.0);
                    tracing::warn!(
                        at = b.encounters.end_fight_min_distance,
                        "MELD_END_FIGHT: the end fight is placed near the hub (DEV/QA)"
                    );
                    Arc::new(b)
                }
                _ => self.balance.clone(),
            };
            // No real server-side pause exists for the guided walkthrough's paced
            // battle-command explanation cards (client-only, cosmetic) — widen the
            // auto-Defend safety net instead, so a slow reader doesn't get a hero
            // surprise-Defended out from under them mid-explanation. Enemies still
            // act on their own schedule regardless; that's accepted, not fixed,
            // since the tutorial's one forced encounter is already deliberately
            // weak. Every battle in this instance is built from this WorldActor's
            // own `balance` (see `start_battle`), so overriding it here reaches
            // every fight in the run automatically.
            let balance = if tutorial {
                let mut b = (*balance).clone();
                b.battle.turn_timeout_ms = TUTORIAL_TURN_TIMEOUT_MS;
                Arc::new(b)
            } else {
                balance
            };
            // A world read back at boot is stood up here rather than in a second
            // construction site: restoring IS the normal build, reading its seed and its
            // delta off disk instead of off a fresh roll. A tutorial dive never claims
            // one — the guided corridor is onboarding, not a place.
            let restored = (!tutorial && !delve_only).then(|| self.restore.remove(&world_key)).flatten();
            if let Some(save) = &restored {
                tracing::info!(
                    key = %world_key,
                    seed = save.seed,
                    "world.persist: standing the saved world back up"
                );
            }
            // **THE WORLD IS DRAWN HERE, AND THE DIVERS ARE TOLD WHAT IT IS DOING.**
            //
            // Hoisted out of the `WorldActor` literal below for one reason: the reporter
            // needs `&mut self.sessions` while this runs, and a closure holding that cannot
            // sit inside a struct expression that also borrows `self`. Everything it needs
            // is already in locals (`balance`, `seed`, `tutorial`, `force_biome`).
            //
            // See `emit_now` for why these reach the socket at all: this call blocks the
            // loop for seconds, so its lines cannot travel as ordinary `Outgoing`.
            let sessions = &mut self.sessions;
            let mut say = |msg: wr::Generating| {
                if let Ok(p) = serde_json::to_string(&msg) {
                    emit_now(sessions, &party_ids, wr::Generating::TYPE, &p);
                }
            };
            let arena = match &restored {
                None if delve_only => Arena::delve_stub(&balance, seed),
                // A restore narrates too, and has MORE to say than a fresh draw: it runs the
                // same generator and then streams the frontier back out and replays the
                // Shift log on top.
                Some(save) => restore_world(&balance, save, &mut say),
                None => Arena::generate_reporting(
                    &balance,
                    seed,
                    tutorial,
                    force_biome,
                    &mut |stage| say(generating_msg(stage)),
                ),
            };
            let world = WorldActor {
                key: world_key.clone(),
                balance: balance.clone(),
                db_writes: self.db_writes.clone(),
                arena,
                pending_frontier: None,
                prof: crate::prof::Prof::from_env(),
                delta_players: HashSet::new(),
                snap_baseline: HashMap::new(),
                obstacle_grid: StaticGrid::default(),
                run: InstanceRun::new(instance_id, departure_hub_distance, &balance, now_ms()),
                battles: Vec::new(),
                hero_hp: HashMap::new(),
                hero_afflictions: HashMap::new(),
                durability_charged: HashSet::new(),
                venom_steps: HashMap::new(),
                party_classes: HashMap::new(),
                gear_bonuses: HashMap::new(),
                hero_names: HashMap::new(),
                hero_rows: HashMap::new(),
                extraction: HashMap::new(),
                harvest: HashMap::new(),
                building: HashMap::new(),
                regen_accum: HashMap::new(),
                hold_last_ms: HashMap::new(),
                watching: HashMap::new(),
                entrances: Vec::new(),
                tutorial,
                tutorial_entrance_placed: false,
                location: HashMap::new(),
                dungeons: HashMap::new(),
                next_dungeon_key: 0,
                entrances_scanned: 0,
                dungeon_scene_sent: HashMap::new(),
                floor_goal_sent: HashMap::new(),
                pending_effects: Vec::new(),
                delve_homecomings: HashMap::new(),
                skill_levels: HashMap::new(),
                quarry: HashMap::new(),
                bounties: HashMap::new(),
                marks_placed: std::collections::HashSet::new(),
                tick_count: restored.as_ref().map(|s| s.tick_count as u64).unwrap_or(0),
                shift_generation: restored
                    .as_ref()
                    .map(|s| s.shift_generation as u64)
                    .unwrap_or(0),
                shift_warned: false,
                shift_log: restored
                    .as_ref()
                    .and_then(|s| serde_json::from_str::<WorldDelta>(&s.delta).ok())
                    .map(|d| d.shifts)
                    .unwrap_or_default(),
                edges: HashMap::new(),
                battle_immune_until: HashMap::new(),
                last_save_tick: restored.as_ref().map(|s| s.tick_count as u64).unwrap_or(0),
                // Built because somebody is diving into it right now.
                empty_since: None,
            };
            self.worlds.insert(world_key.clone(), world);
            // **THE ONE PLACE WALL-CLOCK ENTERS A WORLD** (`SC-3`, and CANON §W2 survives
            // it). A world read back off disk — or evicted from memory and stood up again
            // — slept for some real amount of time, and the whole point of a world that
            // outlives its divers is that it kept changing while nobody was in it. Here
            // that elapsed time becomes a TARGET TICK, at the world boundary, exactly the
            // way `MELD_*` reads are confined here; everything past this line is a pure
            // function of `(seed, tick)` again.
            //
            // Done AFTER insertion so `advance_to` runs against the world in the map —
            // catching up a local and then inserting it would work today and silently
            // stop working the moment anything else looks the world up mid-wake.
            // A save with no timestamp is one nothing stamped — treat it as having just
            // gone to sleep rather than asking the world to catch up from the epoch. It
            // should be unreachable (both writers stamp), which is why it is a floor
            // rather than a panic: being wrong here costs a stale clock, and being wrong
            // the other way costs an unbounded Shift replay on the one task.
            if let Some(save) = restored.as_ref().filter(|s| s.updated_at_ms > 0) {
                let slept_ms = now_ms().saturating_sub(save.updated_at_ms as u64);
                let tick_ms = balance.battle.tick_ms.max(1);
                let target = (save.tick_count.max(0) as u64).saturating_add(slept_ms / tick_ms);
                if let Some(w) = self.worlds.get_mut(&world_key) {
                    w.advance_to(target);
                    // It woke at `now`, so its save cadence and its dormancy clock start
                    // from there rather than from whenever it fell asleep.
                    w.last_save_tick = w.tick_count;
                }
            }
        }
        // Every diver's first dive ends their tutorial state, so their *next* run is
        // a fresh random world. Idempotent: only the not-yet-dived are persisted.
        for pid in &party_ids {
            if let Some(s) = self.sessions.get_mut(pid) {
                if !s.has_dived {
                    s.has_dived = true;
                    let _ = self.db_writes.send(DbWrite::Dived(pid.clone()));
                }
            }
        }

        // **The routing entries.** Written before anything reads the world back, so
        // `world_of` answers for every member from here on — a member enrolled in a
        // world their session does not point at is a player the Router cannot deliver to.
        for pid in &party_ids {
            if let Some(s) = self.sessions.get_mut(pid) {
                s.world = Some(world_key.clone());
            }
        }
        // …and the Router's own roster, which is what the cap, the queue and the browser
        // read. Written beside the routing entry so the two cannot disagree about who is
        // where.
        self.seated.entry(world_key.clone()).or_default().extend(party_ids.iter().cloned());
        let inst = self.worlds.get_mut(&world_key).expect("world was just built");
        // Somebody is in it again, so the dormancy clock stops.
        inst.empty_since = None;
        let instance_id = inst.run.instance_id.clone();
        let base_run_level = inst.run.base_run_level;

        let members: Vec<(String, String, CharacterClass, String)> = party_ids
            .iter()
            .map(|pid| {
                let (username, class) = self
                    .sessions
                    .get(pid)
                    .map(|s| (s.username.clone(), s.character_class))
                    .unwrap_or((String::new(), CharacterClass::Explorer));
                (pid.clone(), username, class, Uuid::now_v7().to_string())
            })
            .collect();
        // Each player is their OWN battle-party, so touching a creature pulls only
        // that player's heroes — teammates are never auto-dragged into a fight
        // (they opt in via `run.join_battle`). They still share the instance/arena
        // and dive together.
        for member in members {
            let wants_delta = self.sessions.get(&member.0).is_some_and(|s| s.snap_delta);
            inst.set_delta_snapshots(&member.0, wants_delta);
            inst.run.add_party(vec![member]);
        }
        // Each dive starts with a stock of Town Portal items — the primary way
        // home now that there's a single, deep fixed portal.
        // A tutorial dive guarantees one, unconditionally: the walkthrough's own
        // "Go back to town"/"Exit Tutorial" buttons (`ClientCmd::TownPortal`) would
        // otherwise fail server-side with "No Town Portal item" for any real
        // player, since `starting_town_portals` is 0 by default (kit is bought, not
        // free-started). `.max(...)` rather than replacing outright preserves the
        // `MELD_TOWN_PORTALS` DEV override on a normal dive.
        let starting_tp = dev_town_portals()
            .unwrap_or(self.balance.runs.starting_town_portals)
            .max(if inst.tutorial { 1 } else { 0 });
        // Seed the starting consumables: Town Portals (extraction) + finite battle heal
        // items (Salve/Elixir), so the battle Item command is now inventory-backed.
        let starting_stock = [
            (TOWN_PORTAL, starting_tp),
            // `MELD_POTIONS=<n>` — DEV/QA, the family's fourth flag. A party that walked to
            // the end-world can shop before it dives, and a salve is 40% of a hero's max HP,
            // so the 3-salve starting kit measures an UNPREPARED party at the apex.
            ("bloom_salve", dev_potions().unwrap_or(self.balance.runs.starting_salves)),
            ("elixir", dev_potions().unwrap_or(self.balance.runs.starting_elixirs)),
            ("clarity_draught", dev_potions().unwrap_or(0)),
        ];
        // `MELD_STOCK=<n>`: every structural material, n units each. Deliberately ALL of
        // them rather than one — the interesting question is whether each structure's row
        // finds its OWN material, and a bag holding only wood cannot tell a menu that asks
        // correctly from one that asks for wood every time.
        let dev_structural: Vec<(&str, i32)> = match dev_stock() {
            None => Vec::new(),
            Some(n) => meld_proto::materials::MATERIALS
                .iter()
                .filter(|m| m.class.is_structural())
                .map(|m| (m.key, n))
                .collect(),
        };
        for (kind, qty) in starting_stock.into_iter().chain(dev_structural) {
            if qty <= 0 {
                continue;
            }
            for pid in &party_ids {
                if let Some(r) = inst.run.run_mut(pid) {
                    r.backpack.push(ItemStack {
                        item_id: Uuid::now_v7().to_string(),
                        item_kind: kind.to_string(),
                        quantity: qty,
                        insurance: None,
                    });
                }
            }
        }
        // ⚠️ THE SANDBOX HAS TO MOVE YOU OFF THE TRAIL, and this is the part nobody would
        // guess from the outside. A run starts every avatar at the ORIGIN, the origin is on
        // the clear path, and `nothing_may_be_built_on_the_clear_path` refuses every build
        // there — so a fresh dive's build button does nothing, and it looks exactly like a
        // broken button rather than a rule. Probing with the real placement rule
        // (`Arena::stand_somewhere_buildable`) rather than guessing an offset, because the
        // world also refuses trees, spacing and other players.
        if build_sandbox() {
            for pid in &party_ids {
                let ok = inst.arena.stand_somewhere_buildable(&self.balance, pid, 60.0)
                    || inst.arena.stand_somewhere_buildable(&self.balance, pid, 120.0);
                if !ok {
                    tracing::warn!(
                        player = %pid,
                        "MELD_BUILD: found nowhere buildable to start — builds will be \
                         refused until you walk off the clear path"
                    );
                } else {
                    tracing::info!(player = %pid, "MELD_BUILD: standing on buildable ground");
                }
            }
        }
        // Materials withdrawn from the Vault (storage chest) since the last dive
        // ride along into this fresh Backpack — `flush_pending_materials` (called
        // just before this handler, see `handle_event`) guarantees the session
        // field is current. Persisted clearing is fire-and-forget; it doesn't
        // block forming the run.
        for pid in &party_ids {
            let materials = self
                .sessions
                .get_mut(pid)
                .map(|s| std::mem::take(&mut s.pending_materials))
                .unwrap_or_default();
            if materials.is_empty() {
                continue;
            }
            if let Some(r) = inst.run.run_mut(pid) {
                for (item_kind, quantity) in materials {
                    r.backpack.push(ItemStack {
                        item_id: Uuid::now_v7().to_string(),
                        item_kind,
                        quantity,
                        insurance: None,
                    });
                }
            }
            let _ = self.db_writes.send(DbWrite::ClearPendingBackpack(pid.clone()));
        }
        for pid in &party_ids {
            inst.arena.add_avatar(pid.clone(), speed);
        }
        // A DEV/QA deep start has to move the party as well as its level, and the world has to
        // exist out there first: `ensure_frontier` streams a few sections per call (it caps
        // growth so a teleport cannot explode the tick), so it is pumped until it stops
        // producing rings or a bound is hit. Then the avatars are placed **on the route** at
        // that depth.
        //
        // NOT at `(reach, 0)`, which is what this used to do. The fan (WG-4) bends corridor y
        // into an angle, so a distance is a RING and `(reach, 0)` is one arbitrary point on
        // it — while the world's clear path crosses that ring somewhere else entirely.
        // Measured across five seeds, the old spawn stood **600 to 1,811 units of arc** off
        // the route. Everything the world anchors to its route is therefore a quarter-turn
        // away from a party started deep: the end fight, the deep portal, the Gatekeeper in
        // the pass. At seed 424242 / d1269 the end-fight bosses sit at angle -87 degrees
        // while the party stood at 0, which is why that fight had never once been played.
        //
        // The rest of PG-2 is still not wired — extraction still assumes d0 is the start —
        // which is exactly why this is a TEST flag and not a departure hub.
        // MELD_COAST: stream out to the requested radius and stand the party on the SHORE,
        // just inside the fan's edge, so open water is a few paces away and fills the frame
        // when the camera looks outward. The fan spans |theta| <= arc_half and everything
        // past it is sea (bar the city's spit, which is the OTHER side of the gap), so the
        // shoreline is that edge at any radius — see `meld_proto::coast::is_ocean`, the same
        // predicate the ground shader paints from and movement collides against.
        if let Some(reach) = coast_distance {
            let inst_balance = inst.balance.clone();
            for _ in 0..256 {
                if inst.arena.ensure_frontier(&inst_balance, reach + 40.0).is_empty() {
                    break;
                }
            }
            let arc_half = (inst_balance.worldgen.radial_arc_degrees.to_radians() * 0.5).max(0.0);
            // Just INSIDE the edge: on land, with the water within sight. Landing in the sea
            // would be a party standing on something it cannot walk on.
            //
            // ⚠️ **INSIDE THE COAST AT THIS RADIUS, not inside the nominal arc.** `WG-11`
            // tapers the world and makes its shoreline wander, so 97% of `arc_half` is sea
            // wherever the coast has bitten in — this harness exists to put a party ON the
            // shore, and it was putting them in the water.
            let theta = meld_proto::coast::arc_half_at(reach as f32, arc_half as f32) as f64 * 0.97;
            let landing = meld_proto::common::Position {
                x: reach * theta.cos(),
                y: reach * theta.sin(),
            };
            for pid in &party_ids {
                if let Some(a) = inst.arena.avatar_mut(pid) {
                    a.position = landing;
                    a.elevation = 0;
                }
            }
            tracing::warn!(
                distance = reach,
                theta_deg = theta.to_degrees(),
                "MELD_COAST: party started on the shoreline (DEV/QA)"
            );
        }
        // MELD_WATER: stream out, then stand the party on dry ground at the SHORE of the
        // nearest inland body — a lake, a bog or a river — so it fills the frame.
        if let Some(reach) = water_distance {
            let inst_balance = inst.balance.clone();
            for _ in 0..256 {
                if inst.arena.ensure_frontier(&inst_balance, reach + 120.0).is_empty() {
                    break;
                }
            }
            // The body whose own radius is nearest the asked-for depth. Basins first (a lake
            // photographs better than a creek), then river nodes.
            let target = inst
                .arena
                .basins
                .iter()
                .map(|b| (Position::new(b[0] as f64, b[1] as f64), b[2] as f64))
                .chain(
                    inst.arena
                        .rivers
                        .iter()
                        .map(|n| (Position::new(n[0] as f64, n[1] as f64), n[2] as f64)),
                )
                .min_by(|a, b| {
                    let da = (a.0.x.hypot(a.0.y) - reach).abs();
                    let db = (b.0.x.hypot(b.0.y) - reach).abs();
                    da.total_cmp(&db)
                });
            match target {
                Some((centre, radius)) => {
                    // Walk outward from the centre along its own bearing until we are on dry
                    // land, then step back a little so the water is in front rather than
                    // underfoot. Asked of the arena's own shoreline, so the landing cannot
                    // disagree with what the player will collide with.
                    let bearing = centre.y.atan2(centre.x);
                    let (mut landing, mut d) = (centre, radius.max(8.0));
                    for _ in 0..80 {
                        let r = centre.x.hypot(centre.y) + d;
                        let p = Position::new(r * bearing.cos(), r * bearing.sin());
                        if inst.arena.on_land(p.x, p.y) {
                            landing = p;
                            break;
                        }
                        d += 6.0;
                    }
                    for pid in &party_ids {
                        if let Some(a) = inst.arena.avatar_mut(pid) {
                            a.position = landing;
                            a.elevation = 0;
                        }
                    }
                    tracing::warn!(
                        asked = reach,
                        at_radius = landing.x.hypot(landing.y),
                        body_radius = radius,
                        basins = inst.arena.basins.len(),
                        rivers = inst.arena.rivers.len(),
                        "MELD_WATER: party started at the water's edge (DEV/QA)"
                    );
                }
                None => tracing::warn!(
                    asked = reach,
                    "MELD_WATER: no inland water within reach — nothing to stand beside"
                ),
            }
        }
        if departure_hub_distance > 0 {
            let reach = departure_hub_distance as f64;
            // `inst.balance`, NOT `self.balance`. The world was built from a CLONE carrying
            // the DEV overrides (`MELD_END_FIGHT_AT` rewrites `end_fight_min_distance` on it),
            // and every section this pump streams is generated from whatever balance it is
            // handed. Passing the un-overridden one meant `start_level` + `end_fight_at`
            // silently disagreed: the initial `generate` honoured the requested floor, then
            // every streamed section past it went back to the shipped d3200 — so the end
            // fight was placed at d3200, an hour's walk further out than the flag asked for,
            // and a party started deep never met it. Two overrides that do not compose is the
            // same one-rule-two-call-sites failure this file has been bitten by before.
            let inst_balance = inst.balance.clone();
            for _ in 0..256 {
                if inst.arena.ensure_frontier(&inst_balance, reach).is_empty() {
                    break;
                }
            }
            let landing = inst.arena.route_point_at(reach);
            for pid in &party_ids {
                if let Some(a) = inst.arena.avatar_mut(pid) {
                    a.position = landing;
                    a.elevation = 0;
                }
            }
            tracing::warn!(
                distance = departure_hub_distance,
                level = inst.run.base_run_level,
                "MELD_START_LEVEL: party started deep (DEV/QA)"
            );
        }
        // (Re)enter = a fresh dive: build each player's mixed party composition and
        // start every hero at its class's full HP. Within the run this HP persists
        // across battles (see hero_hp write-back).
        // The CAP, not the entitlement. How many heroes a player actually fields is
        // how many party slots their account has EARNED (CL-1) — clamping the chosen
        // composition down and then padding it back to the cap handed a one-slot
        // account four copies of the only class it owns.
        let party_cap = self.balance.battle.party_size_per_player.max(1);
        for pid in &party_ids {
            let (chosen, explicit, names, rows, gear, owned) = self
                .sessions
                .get(pid)
                .map(|s| {
                    (
                        s.character_class,
                        s.party_comp.clone(),
                        s.hero_names.clone(),
                        s.hero_rows.clone(),
                        s.gear_bonuses.clone(),
                        s.unlocks.clone(),
                    )
                })
                .unwrap_or((CharacterClass::Explorer, None, None, None, Vec::new(), None));
            // Unlocks not loaded yet (a dive racing the account read) falls back to
            // ONE hero rather than the cap: too few heroes is a worse dive, too many
            // is a party the account did not earn.
            //
            // The guided [T]-dive is the exception: its whole point is a real,
            // possibly-4-hero party regardless of what the account has earned.
            // `explicit` is already legality-checked against the live-class roster
            // by `clamp_tutorial_party` (in `handle_enter_maze`), not against `owned`
            // — trust its own length here instead of deriving the size from unlocks,
            // or a fresh account's correct 4-class pick would be silently truncated
            // back down to 1 right here.
            let party_size = if inst.tutorial || testing_delve() {
                explicit.as_ref().map(|p| p.len()).unwrap_or(1).clamp(1, party_cap)
            } else {
                owned
                    .as_deref()
                    .map(|o| meld_proto::unlocks::party_slots(o) as usize)
                    .unwrap_or(1)
                    .clamp(1, party_cap)
            };
            // The builder's explicit composition wins (normalized to party size,
            // padded with Explorer); otherwise build a default mixed party around
            // the lead.
            let comp = match explicit {
                Some(mut p) => {
                    p.truncate(party_size);
                    while p.len() < party_size {
                        p.push(CharacterClass::Explorer);
                    }
                    p
                }
                None => party_composition(chosen, party_size),
            };
            // GR-7: the party you take down is the roster you come home with — the
            // RESOLVED comp, so a default mixed party is recorded too. Equip-time
            // legality (GR-5) reads these rows while the player is in town.
            for (i, class) in comp.iter().enumerate() {
                let _ = self.db_writes.send(DbWrite::HeroClass(
                    pid.to_string(),
                    i as i16,
                    meld_run::class_key(*class).to_string(),
                ));
            }
            // Hero names by slot: the builder's, normalized to party size, with any
            // unnamed slot falling back to its generated name.
            let mut names = names.unwrap_or_default();
            names.truncate(party_size);
            while names.len() < party_size {
                names.push(generated_hero_name(pid, names.len()));
            }
            let hp = meld_run::starting_hp(&comp, inst.run.base_run_level, &self.balance);
            // Saved formation by slot, normalized to party size (missing = false).
            let mut rows = rows.unwrap_or_default();
            rows.truncate(party_size);
            while rows.len() < party_size {
                rows.push(false);
            }
            // Starter gear for any empty slot is handled earlier, before this
            // function runs, as a permanent Vault backfill (see
            // `ensure_starter_gear_for` / `Db::ensure_starter_gear`) — it's
            // class-unrestricted, so it already shows up in `comp`'s eventual
            // gear_bonuses load like any other equipped Vault item, in town
            // and on every dive alike, with no dive-time special-casing here.
            // A pouch per hero, from the composition that actually went in. Sized HERE
            // rather than lazily on the first XP award, because the starting kit is
            // dealt into the pouches before any fight happens.
            if let Some(r) = inst.run.run_mut(pid) {
                r.pouches = vec![Vec::new(); comp.len()];
            }
            inst.party_classes.insert(pid.clone(), comp);
            inst.hero_hp.insert(pid.clone(), hp);
            // A fresh dive owes nothing yet. Cleared when the run STARTS rather than when
            // the last one was released, because the end-of-run report is what reads it
            // and a redive in a persistent world would otherwise inherit the last dive's
            // answer.
            inst.durability_charged.remove(pid);
            let dressed_classes =
                inst.party_classes.get(pid).cloned().unwrap_or_default();
            let gear = dress_for_dev(&inst.balance, &dressed_classes, gear, dev_gear_tier());
            inst.gear_bonuses.insert(pid.clone(), gear);
            inst.hero_names.insert(pid.clone(), names);
            inst.hero_rows.insert(pid.clone(), rows);
        }
        // Deal the starting POTIONS out of the bag and into the pouches, round-robin,
        // so hero 1 can drink in the first fight without a transfer ritual first. The
        // totals are balance's (`starting_salves`/`starting_elixirs`) and the round-robin
        // spends them rather than handing each hero a full set, which would multiply the
        // starting kit by the party size. Town Portals stay in the bag: extraction is a
        // menu action, not a battle one, so a pouch slot spent on one is a slot wasted.
        let balance = self.balance.clone();
        for pid in &party_ids {
            let Some(r) = inst.run.run_mut(pid) else { continue };
            let heroes = r.pouches.len();
            if heroes == 0 {
                continue;
            }
            let kinds: Vec<(String, i32)> = r
                .backpack
                .iter()
                .filter(|i| meld_proto::consumables::is_consumable(&i.item_kind))
                .map(|i| (i.item_kind.clone(), i.quantity))
                .collect();
            let mut next = 0usize;
            for (kind, qty) in kinds {
                for _ in 0..qty {
                    if r.move_item(next % heroes, &kind, 1, true, &balance) == 0 {
                        break;
                    }
                    next += 1;
                }
            }
        }
        for pid in &party_ids {
            if let Some(s) = self.sessions.get_mut(pid) {
                s.world = Some(world_key.clone());
            }
        }
        // Roster views per player (built before the shared instance borrow below).
        let rosters: HashMap<String, Vec<wr::HeroView>> = party_ids
            .iter()
            .map(|pid| (pid.clone(), self.worlds[&world_key].party_views(pid)))
            .collect();
        let inst = &self.worlds[&world_key];

        // run.started to this party's members (spawn positions from the arena).
        let member_views: Vec<wr::Member> = party_ids
            .iter()
            .filter_map(|pid| inst.run.runs.iter().find(|r| &r.player_id == pid))
            .map(|r| wr::Member {
                player_id: r.player_id.clone(),
                username: r.username.clone(),
                character_class: r.character_class,
                spawn_position: inst
                    .arena
                    .avatar(&r.player_id)
                    .map(|a| a.position)
                    .unwrap_or(Position::new(0.0, 0.0)),
            })
            .collect();

        // Shared world framing (same for every party member): walkable bounds +
        // biome-seam chokepoints, so the client can build edge/end walls and gates.
        let (bx_min, bx_max, blat) = inst.arena.bounds();
        let world_bounds = wr::WorldBounds {
            x_min: bx_min,
            x_max: bx_max,
            lateral: blat,
            west_return_border: self.balance.worldgen.west_return_border,
            radial_arc_degrees: self.balance.worldgen.radial_arc_degrees,
        };
        let seam_views: Vec<wr::SeamView> = inst
            .arena
            .seams
            .iter()
            .map(|s| wr::SeamView {
                x: s.x,
                gap_y: s.gap_y,
                gap_half_width: s.gap_half_width,
                biome_from: s.biome_from.to_string(),
                biome_to: s.biome_to.to_string(),
            })
            .collect();

        let mut out = Vec::new();
        for pid in &party_ids {
            let run_id = inst
                .run
                .runs
                .iter()
                .find(|r| &r.player_id == pid)
                .map(|r| r.run_id.clone())
                .unwrap_or_default();
            let this_run = inst.run.runs.iter().find(|r| &r.player_id == pid);
            let backpack = this_run.map(|r| r.backpack.clone()).unwrap_or_default();
            // Starter gear (see above) already lives in `looted_gear` by this
            // point — everything else found this dive is chits/red-loot, which
            // starts empty (economy.md S1).
            let backpack_gear = this_run.map(|r| r.looted_gear.clone()).unwrap_or_default();
            out.push(out_msg(
                pid,
                &wr::Started {
                    client_seq: if pid == initiator { client_seq } else { None },
                    run_id,
                    instance_id: instance_id.clone(),
                    departure_hub_distance,
                    base_run_level,
                    members: member_views.clone(),
                    backpack,
                    chits: 0,
                    backpack_gear: backpack_gear.clone(),
                    path: inst.arena.path.clone(),
                    web: inst.arena.web.clone(),
                    bounds: Some(world_bounds.clone()),
                    seams: seam_views.clone(),
                    terrain_offset: {
                        let (ox, oz) = inst.arena.terrain_offset();
                        [ox, oz]
                    },
                    bridges: inst.arena.bridges.clone(),
                    ridges: inst.arena.ridges.clone(),
                    peaks: inst.arena.peaks.clone(),
                    // CONTINENTS (WG-7): the client's ground shader ramps a beach over the
                    // same signed field the server collides against, and its prop placement
                    // asks the same predicate — a shoreline it has not been told about is
                    // walkable ground drawn over open water.
                    straits: inst.arena.straits.clone(),
                    // This world's NAME (CANON D19). Sent so a player can see and share
                    // which world they are in — and read off the world rather than echoed
                    // back from whatever they asked for, for the same reason `tutorial` is.
                    world_seed: inst.arena.seed(),
                    // …and the coast's own shape (bays, isles), for the same reason the
                    // straits ride: the client ramps its beach over the same signed field.
                    lobes: inst.arena.lobes.clone(),
                    // …and its inland water. A basin is defined against the HEIGHTMAP, so
                    // the client can only place it because `terrain_offset` rides here too.
                    basins: inst.arena.basins.clone(),
                    rivers: inst.arena.rivers.clone(),
                    // THE SKY (FS-5). Its constants, once — a property of the world,
                    // fixed for its lifetime — plus the world clock they are read
                    // against. Everything about time of day and weather is derived from
                    // `(seed, tick)` on both sides, so nothing about the sky is sent per
                    // frame and two people in one world cannot disagree about the hour.
                    sky: Some(sky_of(&balance)),
                    world_tick: inst.tick_count,
                    // The world's own fact, not the caller's request: a joiner who asked
                    // for a normal dive still lands in a live tutorial world.
                    tutorial: inst.tutorial,
                    // HOW THIS WORLD IS PARTITIONED. The client's ground shader derives a
                    // fragment's cell from these numbers and colours it from the same gate
                    // the server spawns against — a shader told a different decomposition
                    // paints biomes the world does not hold.
                    regions: meld_proto::regions::Regions {
                        grid: inst.arena.regions(),
                        gate: meld_world::biome_gate_slice(&balance),
                        blend: balance.region.blend_width as f32,
                        force: inst.arena.forced_biome_index(),
                        // Every Shift this world has already lived through. A joiner
                        // deriving the biome from the grid alone would paint the world as
                        // the seed left it and disagree with everyone standing in it.
                        repaints: inst.arena.repaints().clone(),
                    },
                },
            ));
            if !backpack_gear.is_empty() {
                out.push(out_msg(pid, &wr::RunGear { gear: backpack_gear }));
            }
            out.extend(inst.pouches_msg(pid));
            out.push(out_msg(
                pid,
                &{
                    let (synergies, combos) = inst.party_depth(pid);
                    wr::Party {
                        heroes: rosters.get(pid).cloned().unwrap_or_default(),
                        synergies,
                        combos,
                        abilities: inst.party_ability_views(pid),
                    }
                },
            ));
            // The caller's earned overworld class perks ("party sense").
            out.push(out_msg(pid, &inst.perks_for(pid)));
            // Stream the initial chain's terrain (elevation grid + connectors) so
            // the client can build the stepped relief. Path rides run.started, so
            // these carry no path segment.
            let (rh, cl) = (inst.arena.radial_half(), inst.arena.corridor_lateral());
            for area in &inst.arena.areas {
                // Initial-chain peaks + straits ride `run.started`, so the per-section
                // messages carry none (avoids double-sending).
                out.push(out_msg(
                    pid,
                    &terrain_section_msg(area, Vec::new(), rh, cl, SectionGeometry::default()),
                ));
            }
        }
        self.pending_gear_load.extend(party_ids.iter().cloned());
        // The professions' field verbs gate on persistent Meld levels, so the world
        // needs them in hand before anyone tries to raise a station.
        self.pending_skill_load.extend(party_ids.iter().cloned());
        // AD-4: the diver's standing contracts, so their marks can stand up as the world
        // grows out to them.
        self.pending_bounty_load.extend(party_ids.iter().cloned());
        // AD-4: and the quarry of every hunt each diver is working, so the snapshot can
        // mark it from the first tick. The board was loaded on connect, when there was no
        // world to hold it — this is the handover.
        let quarry: Vec<(String, Vec<QuarryTarget>)> = party_ids
            .iter()
            .filter_map(|pid| {
                let board = self.sessions.get(pid).and_then(|s| s.hunts.as_ref())?;
                Some((pid.clone(), quarry_targets(board)))
            })
            .collect();
        if let Some(w) = self.worlds.get_mut(&world_key) {
            for (pid, targets) in quarry {
                w.quarry.insert(pid, targets);
            }
        }
        if let (Some(name), Some(w)) = (delve, self.worlds.get_mut(&world_key)) {
            w.start_in_delve(&party_ids, &name);
        }
        out
    }

    // --- co-op lobby --------------------------------------------------------

    /// Broadcast a lobby's authoritative state to all its members.
    fn broadcast_lobby(&self, code: &str) -> Vec<Outgoing> {
        let Some(lobby) = self.lobbies.get(code) else {
            return Vec::new();
        };
        let members: Vec<wl::MemberView> = lobby
            .members
            .iter()
            .map(|m| wl::MemberView {
                player_id: m.player_id.clone(),
                username: self
                    .sessions
                    .get(&m.player_id)
                    .map(|s| s.username.clone())
                    .unwrap_or_default(),
                party: m.party.clone(),
                ready: m.ready,
            })
            .collect();
        let msg = wl::State {
            code: lobby.code.clone(),
            host_player_id: lobby.host.clone(),
            members,
            seed: lobby.seed,
            dungeon_mode: lobby.dungeon_mode,
            delve: lobby.delve.clone(),
        };
        lobby
            .members
            .iter()
            .map(|m| out_msg(&m.player_id, &msg))
            .collect()
    }

    /// A member's party choice, normalized to party size (or the default mix).
    fn lobby_party(&self, party: Option<Vec<CharacterClass>>) -> Vec<CharacterClass> {
        let size = self.balance.battle.party_size_per_player.max(1);
        match party {
            Some(mut p) if !p.is_empty() => {
                p.truncate(size);
                while p.len() < size {
                    p.push(CharacterClass::Explorer);
                }
                p
            }
            _ => party_composition(CharacterClass::Explorer, size),
        }
    }

    fn handle_lobby_create(&mut self, player_id: &str, raw: RawEnvelope) -> Vec<Outgoing> {
        if self.player_lobby.contains_key(player_id)
            || self.in_instance(player_id)
        {
            return vec![error(
                player_id,
                ErrorCode::InvalidState,
                "Already in a lobby or a run.",
                Some(raw.seq),
            )];
        }
        let req = serde_json::from_value::<wl::Create>(raw.payload).ok();
        let seed = req.as_ref().and_then(|c| c.seed);
        let dungeon_mode = req.as_ref().is_some_and(|c| c.dungeon_mode);
        let delve = req.as_ref().and_then(|c| c.delve.clone());
        let party = self.lobby_party(req.and_then(|c| c.party));
        // A short, unique join code.
        let mut code = new_lobby_code();
        while self.lobbies.contains_key(&code) {
            code = new_lobby_code();
        }
        self.lobbies.insert(
            code.clone(),
            Lobby {
                code: code.clone(),
                host: player_id.to_string(),
                members: vec![LobbyMember {
                    player_id: player_id.to_string(),
                    party,
                    ready: false,
                }],
                seed,
                dungeon_mode,
                delve,
            },
        );
        self.player_lobby.insert(player_id.to_string(), code.clone());
        self.broadcast_lobby(&code)
    }

    fn handle_lobby_join(&mut self, player_id: &str, raw: RawEnvelope) -> Vec<Outgoing> {
        if self.player_lobby.contains_key(player_id)
            || self.in_instance(player_id)
        {
            return vec![error(
                player_id,
                ErrorCode::InvalidState,
                "Already in a lobby or a run.",
                Some(raw.seq),
            )];
        }
        let seq = raw.seq;
        let req: wl::Join = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => {
                return vec![error(player_id, ErrorCode::ValidationError, "bad join", Some(seq))]
            }
        };
        let code = req.code.trim().to_uppercase();
        let party = self.lobby_party(req.party);
        let Some(lobby) = self.lobbies.get_mut(&code) else {
            return vec![error(player_id, ErrorCode::NotFound, "No such lobby.", Some(seq))];
        };
        if lobby.members.len() >= meld_proto::limits::PARTY_MAX {
            return vec![error(player_id, ErrorCode::InvalidState, "Lobby is full.", Some(seq))];
        }
        lobby.members.push(LobbyMember {
            player_id: player_id.to_string(),
            party,
            ready: false,
        });
        self.player_lobby.insert(player_id.to_string(), code.clone());
        self.broadcast_lobby(&code)
    }

    fn handle_lobby_ready(&mut self, player_id: &str, raw: RawEnvelope) -> Vec<Outgoing> {
        let Some(code) = self.player_lobby.get(player_id).cloned() else {
            return vec![error(player_id, ErrorCode::InvalidState, "Not in a lobby.", Some(raw.seq))];
        };
        let ready = serde_json::from_value::<wl::Ready>(raw.payload)
            .map(|r| r.ready)
            .unwrap_or(true);
        if let Some(lobby) = self.lobbies.get_mut(&code) {
            if let Some(m) = lobby.members.iter_mut().find(|m| m.player_id == player_id) {
                m.ready = ready;
            }
        }
        self.broadcast_lobby(&code)
    }

    fn handle_lobby_leave(&mut self, player_id: &str, _seq: u32) -> Vec<Outgoing> {
        self.leave_lobby(player_id)
    }

    /// The caller dismissed the town welcome tour (finished it or ticked "don't
    /// show again"). Idempotent — only the first ack for an account is persisted.
    fn handle_onboarding_town_seen(&mut self, player_id: &str, _seq: u32) -> Vec<Outgoing> {
        if let Some(s) = self.sessions.get_mut(player_id) {
            if !s.tutorial_town_seen {
                s.tutorial_town_seen = true;
                let _ = self.db_writes.send(DbWrite::TutorialTownSeen(player_id.to_string()));
            }
        }
        Vec::new()
    }

    /// The caller dismissed the first-dive briefing. Idempotent, same shape as
    /// `handle_onboarding_town_seen`.
    fn handle_onboarding_run_seen(&mut self, player_id: &str, _seq: u32) -> Vec<Outgoing> {
        if let Some(s) = self.sessions.get_mut(player_id) {
            if !s.tutorial_run_seen {
                s.tutorial_run_seen = true;
                let _ = self.db_writes.send(DbWrite::TutorialRunSeen(player_id.to_string()));
            }
        }
        Vec::new()
    }

    /// Remove a player from whatever lobby they're in; dissolve it if empty,
    /// promote a new host if the host left, and broadcast the result.
    fn leave_lobby(&mut self, player_id: &str) -> Vec<Outgoing> {
        let Some(code) = self.player_lobby.remove(player_id) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(lobby) = self.lobbies.get_mut(&code) {
            lobby.members.retain(|m| m.player_id != player_id);
            if lobby.members.is_empty() {
                self.lobbies.remove(&code);
            } else {
                if lobby.host == player_id {
                    lobby.host = lobby.members[0].player_id.clone();
                }
                out = self.broadcast_lobby(&code);
            }
        }
        // Tell the leaver their lobby view is gone.
        out.push(out_msg(player_id, &wl::Closed {}));
        out
    }

    fn handle_lobby_start(&mut self, player_id: &str, seq: u32) -> Vec<Outgoing> {
        let Some(code) = self.player_lobby.get(player_id).cloned() else {
            return vec![error(player_id, ErrorCode::InvalidState, "Not in a lobby.", Some(seq))];
        };
        let Some(lobby) = self.lobbies.get(&code) else {
            return vec![error(player_id, ErrorCode::NotFound, "No such lobby.", Some(seq))];
        };
        if lobby.host != player_id {
            return vec![error(
                player_id,
                ErrorCode::InvalidState,
                "Only the host can start.",
                Some(seq),
            )];
        }
        if !lobby.members.iter().all(|m| m.ready) {
            return vec![error(
                player_id,
                ErrorCode::InvalidState,
                "Not everyone is ready.",
                Some(seq),
            )];
        }
        // Push each member's chosen party onto their session, then dissolve the
        // lobby and form one shared run.
        let members: Vec<(String, Vec<CharacterClass>)> = lobby
            .members
            .iter()
            .map(|m| (m.player_id.clone(), m.party.clone()))
            .collect();
        for (pid, party) in &members {
            if let Some(s) = self.sessions.get_mut(pid) {
                s.character_class = party.first().copied().unwrap_or(CharacterClass::Explorer);
                s.party_comp = Some(party.clone());
            }
            self.player_lobby.remove(pid);
        }
        let seed = lobby.seed;
        let dungeon_mode = lobby.dungeon_mode;
        let delve = lobby.delve.clone();
        self.lobbies.remove(&code);
        let ids: Vec<String> = members.into_iter().map(|(pid, _)| pid).collect();
        // Co-op dives are always the normal randomized run (the tutorial is a solo,
        // first-load onboarding — never the shared lobby path).
        // A co-op dive departs from the INITIATOR's deepest hub — the lobby leader is the
        // one whose record the run is scoped to, and `form_run` clamps it anyway.
        self.form_run(Dive {
            party: ids,
            initiator: player_id.to_string(),
            client_seq: Some(seq),
            tutorial: false,
            hub: None,
            seed,
            admitting: false,
            dungeon_mode,
            delve,
        })
    }

}

impl WorldActor {
    /// Drop everything this world remembered ABOUT ONE PLAYER's run — their avatar, their
    /// run, their combatant bookkeeping in whatever battle held them, and every per-run map
    /// keyed by their id. Called when a run ends, whichever way it ended.
    ///
    /// It is one named function because it is a LIST, and a list is what gets an entry left
    /// off it: `hero_afflictions` was missing while the five maps beside it were cleared, and
    /// since `SL-1` the world outlives its divers — so the map outlived the run that filled
    /// it. A party that died poisoned came home, dived again and started the next run still
    /// poisoned, with no creature to blame and nothing to lift it, because afflictions do not
    /// expire. **Coming home is a cure**, for a wipe and an extraction alike: both end the
    /// run, and an affliction is run-scoped (`CN-3`).
    ///
    /// Deliberately NOT here: anything about the world itself. Cleared ground, spent nodes,
    /// standing structures and the Shift schedule are the world's, not the diver's (§W1).
    /// **Take the haul off every run whose extraction channel has elapsed** (`SC-3`
    /// b1-B). Pure world-state mutation: the backpack, the pouches and the looted gear
    /// come off the run and leave as [`Banked`], which the Router turns into Vault rows.
    ///
    /// The world does this half because it owns the run; the Router does the other half
    /// because it owns Postgres and may await. Nothing here touches the DB or a session.
    fn harvest_extractions(&mut self, now: u64) -> Vec<Banked> {
        let done: Vec<(String, String)> = self
            .extraction
            .iter()
            .filter(|(_, e)| e.completes_at <= now)
            .map(|(p, e)| (p.clone(), e.method.clone()))
            .collect();
        if done.is_empty() {
            return Vec::new();
        }
        // Captured before anybody is resolved: who is told that somebody came home is the
        // roster of the world they came home from, as it stood when they left it.
        let members: Vec<String> = self.run.runs.iter().map(|r| r.player_id.clone()).collect();
        let mut banks = Vec::new();
        for (pid, method) in &done {
            self.extraction.remove(pid);
            if let Some(a) = self.arena.avatar_mut(pid) {
                a.state = "active".to_string();
            }
            let Some(r) = self.run.runs.iter_mut().find(|r| &r.player_id == pid) else {
                continue;
            };
            if r.result.is_some() {
                continue;
            }
            // A town-portal extraction spends one Town Portal item; it is consumed,
            // not banked.
            if method == "town_portal" {
                if let Some(slot) = r.backpack.iter_mut().find(|i| i.item_kind == TOWN_PORTAL) {
                    slot.quantity -= 1;
                }
                r.backpack.retain(|i| i.quantity > 0);
            }
            // A pouch comes home too: it is carried loot like anything in the bag, just
            // held by a hero instead of the party.
            let mut items = std::mem::take(&mut r.backpack);
            for pouch in std::mem::take(&mut r.pouches) {
                items.extend(pouch);
            }
            banks.push(Banked {
                player_id: pid.clone(),
                run_id: r.run_id.clone(),
                items,
                chits: std::mem::replace(&mut r.chits, 0),
                gear: std::mem::take(&mut r.looted_gear),
                deepest: r.max_distance_reached,
                delve_facts: self.delve_homecomings.remove(pid).unwrap_or_default(),
                members: members.clone(),
                world_key: self.key.clone(),
            });
            r.result = Some(RunResult::Extracted);
        }
        banks
    }

    fn forget_player(&mut self, player_id: &str) {
        self.arena.avatars.retain(|a| a.player_id != player_id);
        self.run.runs.retain(|r| r.player_id != player_id);
        // Drop the player's combatant bookkeeping from whichever battle held them.
        for slot in self.battles.iter_mut() {
            if let Some(cids) = slot.player_combatants.remove(player_id) {
                for cid in cids {
                    slot.battle.set_away(&cid);
                    slot.combatant_player.remove(&cid);
                }
            }
        }
        self.hero_hp.remove(player_id);
        self.hero_afflictions.remove(player_id);
        self.delve_homecomings.remove(player_id);
        self.party_classes.remove(player_id);
        self.hero_names.remove(player_id);
        self.hero_rows.remove(player_id);
        self.extraction.remove(player_id);
    }

    /// A LEVEL-UP CURES. Every affliction gripping the hero that just advanced is lifted —
    /// but not death: a fallen hero still needs a raise, and coming back up is the one thing
    /// levelling does not do for you.
    ///
    /// Afflictions stopped expiring on purpose (outlasting a debuff by standing still is not
    /// a decision), which left the road with only two answers to one: carry the right bottle,
    /// or find a mender. Levelling is the third, and it is the one the player earns by
    /// fighting through it — so a condition caught early in a dive is not a tax on the whole
    /// rest of the dive.
    fn cure_on_level_up(&mut self, player_id: &str, slot: usize) {
        if let Some(hero) = self.hero_afflictions.get_mut(player_id).and_then(|c| c.get_mut(slot)) {
            hero.clear();
        }
    }

    /// What the party's afflictions cost it on the road: how much of its speed it keeps, and
    /// whether venom bites on this step.
    ///
    /// Venom is counted per STEP rather than per second on purpose. There is no waiting a
    /// poison out any more — it needs a cure — so charging by time would only punish a player
    /// for existing, while charging by distance makes "march on with poison in you" the real
    /// decision it should be.
    fn affliction_toll(&mut self, pid: &str) -> (f64, bool) {
        use meld_proto::statuses::{family_of, Family};
        let carried = match self.hero_afflictions.get(pid) {
            Some(c) => c,
            None => return (1.0, false),
        };
        let mut bound = false;
        let mut venom = false;
        for slot in carried {
            for name in slot {
                match family_of(name) {
                    Some(Family::Bindings) => bound = true,
                    Some(Family::Venom) => venom = true,
                    _ => {}
                }
            }
        }
        let drag = if bound {
            self.balance.affliction.bindings_move_mult.clamp(0.05, 1.0)
        } else {
            1.0
        };
        if !venom {
            return (drag, false);
        }
        let every = self.balance.affliction.venom_steps_per_tick.max(1);
        let n = self.venom_steps.entry(pid.to_string()).or_insert(0);
        *n += 1;
        let bites = *n % every == 0;
        (drag, bites)
    }

    /// Venom takes its bite out of every hero carrying it, and can kill the run.
    /// Returns whether it actually bit, so the caller can tell the player. A bite used to be
    /// entirely silent: HP came off the roster server-side and nothing was sent, so the party
    /// arrived at the next fight nearly dead with no explanation on the way there.
    fn venom_bites(&mut self, pid: &str) -> bool {
        use meld_proto::statuses::{family_of, Family};
        let dmg = self.balance.affliction.venom_hp_per_step.max(1);
        let poisoned: Vec<usize> = match self.hero_afflictions.get(pid) {
            Some(c) => c
                .iter()
                .enumerate()
                .filter(|(_, names)| {
                    names.iter().any(|n| family_of(n) == Some(Family::Venom))
                })
                .map(|(i, _)| i)
                .collect(),
            None => return false,
        };
        if poisoned.is_empty() {
            return false;
        }
        // Ground to a knee, never finished. Ending a run needs a
        // `WorldEffect::ReleaseFromRun`, which this call site cannot emit — `handle_move`
        // returns messages, not effects — so rather than half-wire a death path, venom floors
        // at 1 HP. It still bites: you arrive at the next fight nearly dead, which is a real
        // cost and the reason to carry a cure. Making a poison able to finish a party is a
        // follow-up, and it should go through the same teardown a defeat uses.
        let mut bit = false;
        if let Some(hps) = self.hero_hp.get_mut(pid) {
            for i in poisoned {
                if let Some(h) = hps.get_mut(i) {
                    if *h > 1 {
                        *h = (*h - dmg).max(1);
                        bit = true;
                    }
                }
            }
        }
        bit
    }

    fn handle_move(
        &mut self,
        player_id: &str,
        raw: RawEnvelope,
    ) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        let intent: wm::MoveIntent = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => {
                return (
                    vec![error(
                        player_id,
                        ErrorCode::ValidationError,
                        "bad move_intent",
                        Some(raw.seq),
                    )],
                    Vec::new(),
                )
            }
        };
        // DG-3b: a player inside a dungeon moves within that space (its own
        // walkability, stairs, exit) — never the overworld arena. The no-world
        // guard is hoisted to the router, so `self` is the live world here.
        if self.dungeon_of(player_id).is_some() {
            let out = self.dungeon_move(player_id, &intent);
            // A trap wipe inside the dungeon ends the run — the Router releases the
            // session via a WorldEffect (world state was already updated by
            // `world_death` inside `dungeon_move`).
            let eff = if self.run_ended(player_id) {
                vec![WorldEffect::ReleaseFromRun(player_id.to_string())]
            } else {
                Vec::new()
            };
            return (out, eff);
        }
        // Any movement interrupts an in-progress harvest channel, exactly as it does
        // an extraction (D15): the input that breaks a channel is spent breaking it,
        // and every unit already banked stays banked.
        let harvest_broke = self.end_harvest(player_id, "moved");
        if !harvest_broke.is_empty() {
            return (harvest_broke, Vec::new());
        }
        // Raising a bench is a channel like any other: step away and it comes to nothing
        // (the stock stays spent — the materials went into the ground).
        let build_broke = self.end_building(player_id, "moved");
        if !build_broke.is_empty() {
            return (build_broke, Vec::new());
        }
        // Any movement interrupts an in-progress extraction channel (D15).
        if self.extraction.remove(player_id).is_some() {
            if let Some(a) = self.arena.avatar_mut(player_id) {
                a.state = "active".to_string();
            }
            let members: Vec<String> = self.run.runs.iter().map(|r| r.player_id.clone()).collect();
            return (
                members
                    .iter()
                    .map(|pid| {
                        out_msg(
                            pid,
                            &wr::ChannelInterrupted {
                                player_id: player_id.to_string(),
                                reason: "moved".to_string(),
                            },
                        )
                    })
                    .collect(),
                Vec::new(),
            );
        }
        // What is gripping the party is felt out here, not only in the arena. Afflictions do
        // not expire, so one caught in a fight follows the party down the road — and if the
        // road does not feel it, "you are poisoned" is a word on a HUD.
        let (drag, bleed) = self.affliction_toll(player_id);
        // Movement is ignored while in battle (avatar not `active`). A sub-unit direction is
        // used AS GIVEN by `apply_move` (it only normalises magnitudes above 1), so scaling it
        // is how being webbed or chilled slows a march.
        self.arena.apply_move(player_id, intent.move_dir.x * drag, intent.move_dir.y * drag, intent.input_seq);
        // A bite re-sends the roster. That message already carries every hero's CURRENT HP
        // and afflictions, so the party strip, the over-head condition line and the client's
        // own "somebody just took damage" flash all come off one thing the client already
        // knows how to read — no new wire type for a number that has always existed.
        let bitten = bleed && self.venom_bites(player_id);

        let deeper = self.post_vanguard(player_id);

        // WG-4: crossing the western border behind the hub returns you to Last City
        // (an instant extraction home — you keep your backpack). `complete_extractions`
        // banks it this same tick and sends the result, so no touch/battle is resolved.
        if self.west_return(player_id) {
            return (Vec::new(), deeper);
        }

        // Contact starts a battle. Checked here for an instant response to the
        // player's own move, and again every tick (see `tick`) so a creature that
        // walks into a *stationary* player also triggers the fight — otherwise
        // standing still made you immune to an aggressive creature closing on you.
        let mut out = self.resolve_touches();
        if bitten {
            let (synergies, combos) = self.party_depth(player_id);
            out.push(out_msg(
                player_id,
                &wr::Party {
                    heroes: self.party_views(player_id),
                    synergies,
                    combos,
                    abilities: self.party_ability_views(player_id),
                },
            ));
        }
        (out, deeper)
    }

    /// Post the player's current distance to the Vanguard Board when it beats
    /// their run record (roadmap P1-1, behaviors/endgame-seasons.md).
    ///
    /// The run's `max_distance_reached` is the local high-water mark, so the DB
    /// write fires once per *new* deepest tile rather than on every move — and the
    /// number never comes from the client: it is read off the server-owned avatar
    /// after movement was validated (CANON §S anti-forgery).
    fn post_vanguard(&mut self, player_id: &str) -> Vec<WorldEffect> {
        // A board per delve run is a row nobody can ever look up.
        if self.delve_only() {
            return Vec::new();
        }
        let Some(d) = self
            .arena
            .avatar(player_id)
            .map(|a| a.position.distance_floor().clamp(0, i32::MAX as i64) as i32)
        else {
            return Vec::new();
        };
        let Some(run) = self
            .run
            .runs
            .iter_mut()
            .find(|r| r.player_id == player_id && r.result.is_none())
        else {
            return Vec::new();
        };
        if d <= run.max_distance_reached {
            return Vec::new();
        }
        run.max_distance_reached = d;
        // The board records HOW you got here, not only how far. 500 fights and 0 fights are
        // the same tile and completely different runs, and going quietly is a real way to
        // travel (see `unlocks`' Pacifist) rather than an exploit to close.
        let stamp = wr::VanguardStamp {
            distance: d,
            level: run.run_level,
            fights: run.fights,
            flees: run.flees,
        };
        let _ = self
            .db_writes
            .send(DbWrite::Vanguard(player_id.to_string(), stamp, self.key.clone()));
        // A depth hunt rides the same high-water mark, so it is asked once per new
        // deepest tile rather than on every step of the walk out — and so does the
        // Pacifist, which is the same question asked of the same moment.
        let fights = run.fights;
        vec![
            WorldEffect::Hunt {
                player_id: player_id.to_string(),
                fact: HuntFact::Depth(d),
            },
            WorldEffect::Milestone {
                player_id: player_id.to_string(),
                milestone: meld_proto::unlocks::Milestone::ReachedUntouched {
                    distance: d,
                    fights,
                },
            },
        ]
    }

    /// THE END FIGHT is down (EW, first cut). The reward, the omen, and the way home.
    ///
    /// Three insured pieces go into `looted_gear` and then the player is enqueued for an
    /// already-due extraction — the same route `west_return` uses — so the tested banking
    /// path carries everything home rather than this growing a second one. Heroes come back
    /// at level 1 because levels were only ever dive-scoped; nothing has to reset them.
    fn finish_end_fight(&mut self, player_id: &str) -> Vec<Outgoing> {
        let enc = self.balance.encounters.clone();
        let balance = self.balance.clone();
        let started = self.run.started_ms;
        let Some(run) = self
            .run
            .runs
            .iter_mut()
            .find(|r| r.player_id == player_id && r.result.is_none())
        else {
            return Vec::new();
        };
        // Insured, so it survives the walk home and every death after it: this is the one
        // thing in the game handed over for felling the world's own resistance.
        for n in 0..enc.end_fight_reward_pieces.max(0) {
            let seed = hash_str(&format!("{}-end-{n}", run.run_id));
            let slots = meld_proto::equipment::SLOTS;
            let slot = slots[(n as usize) % slots.len()];
            let class_key = meld_run::class_key(run.character_class);
            let g = meld_world::rolled_gear(
                &balance,
                enc.end_fight_reward_tier,
                "epic",
                0.0,
                slot,
                class_key,
                "ashfall",
                seed,
            );
            run.looted_gear.push(LootGear {
                gear_id: Uuid::now_v7().to_string(),
                name: g.name.clone(),
                rarity: g.rarity.clone(),
                slot: g.slot.clone(),
                class_key: g.class_key.clone(),
                insurance: g.insurance,
                tier: g.tier,
                atk_bonus: g.atk_bonus,
                def_bonus: g.def_bonus,
                spd_bonus: g.spd_bonus,
                base_max_durability: g.max_durability,
                max_durability: g.max_durability,
                equipped_hero_slot: None,
                damage_modifiers: g.damage_modifiers.clone(),
                family: g.family.clone(),
                armor_weight: g.armor_weight.clone(),
                affixes: g.affixes.clone(),
                unique_key: g.unique_key.clone(),
                set_key: g.set_key.clone(),
            });
        }
        let clear_ms = (now_ms() as i64 - started as i64).max(0);
        let stamp = wr::VanguardStamp {
            distance: run.max_distance_reached,
            level: run.run_level,
            fights: run.fights,
            flees: run.flees,
        };
        let pieces = enc.end_fight_reward_pieces;
        let _ = self.db_writes.send(DbWrite::WorldEnd(
            player_id.to_string(),
            stamp,
            clear_ms,
        ));
        // Home the tested way: an already-due extraction, banked next tick.
        self.extraction.insert(
            player_id.to_string(),
            Extraction { completes_at: now_ms(), method: "world_end".to_string() },
        );
        vec![out_msg(
            player_id,
            &wr::WorldEndFelled {
                // Deliberately unexplained. Three of them stood together and it changed
                // nothing about the ground — EW-4 is what answers this.
                omen: "Three of them fell together. The land is not stabilized."
                    .to_string(),
                clear_ms,
                pieces,
            },
        )]
    }

    /// WG-4: if the player has walked WEST of the return border (behind the hub),
    /// send them home to Last City — the safe anchor is always just to the west,
    /// "behind a giant wall you can always step back through." This *abandons* the
    /// run (backpack forfeited, no death penalty): near spawn there's nothing to
    /// lose, and from deep the long walk back west is impractical, so it is never a
    /// free extraction. The client routes the `abandoned` result to the City screen.
    fn west_return(&mut self, player_id: &str) -> bool {
        let border = self.balance.worldgen.west_return_border;
        // Radial-aware: "west" is the empty city wedge due-west of the hub, NOT a
        // straight x < border line (which would slice through explorable western
        // content in the 340° fan and extract a player merely walking over to a fight).
        let west = self.arena.heading_into_city(player_id, border);
        // Already heading home? don't re-enqueue.
        if !west || self.extraction.contains_key(player_id) {
            return false;
        }
        // The city is right there to the west — step back in and KEEP your backpack.
        // This is an INSTANT free extraction home (no channel, no death penalty, no
        // item cost): near spawn it's just "I changed my mind" and you shouldn't be
        // punished for it; from deep, walking all the way back west is its own
        // gauntlet, so it's a fair "fight your way home" route. `complete_extractions`
        // banks the backpack next tick (method != "town_portal", so nothing is spent).
        self.extraction.insert(
            player_id.to_string(),
            Extraction {
                completes_at: now_ms(),
                method: "west_return".to_string(),
            },
        );
        true
    }

    /// Opt into the nearby ongoing fight (`run.join_battle`). Validates that a
    /// battle is in progress, the caller isn't already in it, and their avatar is
    /// within `join_radius` of the fight — then merges their party in.
    fn handle_join_battle(
        &mut self,
        player_id: &str,
        raw: RawEnvelope,
    ) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        let join_radius = self.balance.ai.join_radius;
        let (party_id, battle_id) = {
            if self.battles.is_empty() {
                return (vec![error(player_id, ErrorCode::InvalidState, "No fight in progress.", Some(raw.seq))], Vec::new());
            }
            let Some(pid) = self.party_id_of(player_id) else {
                return (vec![error(player_id, ErrorCode::NotFound, "No run for you.", Some(raw.seq))], Vec::new());
            };
            if self.battle_of_party(pid).is_some() {
                return (vec![error(player_id, ErrorCode::InvalidState, "You're already in a fight.", Some(raw.seq))], Vec::new());
            }
            // Join the NEAREST battle within join_radius (concurrent battles: there
            // may be several going on around the map).
            let target = self
                .battles
                .iter()
                .filter_map(|b| Some((b.battle_id.clone(), self.distance_to_battle(player_id, b)?)))
                .filter(|(_, d)| *d <= join_radius)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(id, _)| id);
            let Some(battle_id) = target else {
                return (vec![error(player_id, ErrorCode::OutOfRange, "Too far from any fight to join.", Some(raw.seq))], Vec::new());
            };
            (pid, battle_id)
        };
        // Opting into a fight breaks whatever you were channeling, same as being
        // dragged into one does.
        let mut out = self.end_harvest(player_id, "battle_started");
        // Stepping in ends watching: you are in it now, and the feed you were reading
        // is the fight you are standing in.
        out.extend(self.stop_watching(player_id, "own_battle"));
        out.extend(self.join_battle(player_id, party_id, &battle_id));
        (out, Vec::new())
    }

    /// `None` if elsewhere. In a dungeon, measured on its floor: the avatar at the door says nothing.
    fn distance_to_battle(&self, player_id: &str, battle: &BattleSlot) -> Option<f64> {
        let inside = self.dungeon_of(player_id);
        let Some(fight) = &battle.dungeon else {
            return match inside {
                None => Some(self.arena.avatar(player_id)?.position.distance_to(&battle.pos)),
                Some(_) => None,
            };
        };
        let d = self.dungeons.get(&fight.key).filter(|_| inside.is_some_and(|(key, _)| key == fight.key))?;
        let me = d.occupant(player_id)?;
        battle
            .player_combatants
            .keys()
            .filter_map(|p| d.occupant(p))
            .filter(|o| o.floor == me.floor)
            .map(|o| o.pos.distance_to(&me.pos))
            .min_by(f64::total_cmp)
    }

    /// WATCH the nearest fight in reach (`run.watch_battle`, `SOC-3`). Two things can be
    /// watched and both arrive as the same feed: another player's battle, or a
    /// creature-vs-creature clash (`CR-2`).
    ///
    /// Watching costs nothing and commits nothing — which is the whole point, and why
    /// its radius is wider than `join_radius`. Refused only when the caller is in a
    /// fight of their own (you cannot watch and swing) or is inside a dungeon, which is
    /// a committed space with its own screen.
    fn handle_watch_battle(
        &mut self,
        player_id: &str,
        raw: RawEnvelope,
    ) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        if self.location.contains_key(player_id) {
            return (
                vec![error(player_id, ErrorCode::InvalidState, "Not out here.", Some(raw.seq))],
                Vec::new(),
            );
        }
        let Some(my_party) = self.party_id_of(player_id) else {
            return (
                vec![error(player_id, ErrorCode::NotFound, "No run for you.", Some(raw.seq))],
                Vec::new(),
            );
        };
        if self.battle_of_party(my_party).is_some() {
            return (
                vec![error(player_id, ErrorCode::InvalidState, "You're in a fight of your own.", Some(raw.seq))],
                Vec::new(),
            );
        }
        let Some(pos) = self.arena.avatar(player_id).map(|a| a.position) else {
            return (
                vec![error(player_id, ErrorCode::NotFound, "No run for you.", Some(raw.seq))],
                Vec::new(),
            );
        };
        let reach = self.balance.ai.watch_radius;
        // Nearest of BOTH kinds, compared in one pass: whichever fight is closest is the
        // one you meant, and a player brawl standing beside a creature brawl should not
        // resolve by which arm of an `if` came first.
        let nearest_battle = self
            .battles
            .iter()
            .filter(|b| b.dungeon.is_none() && !b.parties.contains(&my_party))
            .map(|b| (pos.distance_to(&b.pos), WatchFeed::Battle(b.battle_id.clone())))
            .filter(|(d, _)| *d <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let nearest_clash = self
            .arena
            .clashes
            .iter()
            .filter_map(|c| {
                let anchor = c.anchor()?.clone();
                Some((pos.distance_to(&c.position), WatchFeed::Clash { anchor, roster: Vec::new() }))
            })
            .filter(|(d, _)| *d <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let feed = match (nearest_battle, nearest_clash) {
            (Some(a), Some(b)) => Some(if a.0 <= b.0 { a.1 } else { b.1 }),
            (Some(a), None) => Some(a.1),
            (None, Some(b)) => Some(b.1),
            (None, None) => None,
        };
        let Some(feed) = feed else {
            return (
                vec![error(player_id, ErrorCode::OutOfRange, "No fight close enough to watch.", Some(raw.seq))],
                Vec::new(),
            );
        };
        // Re-aiming at what you are already watching is a no-op, not a re-send: the
        // client would otherwise rebuild its battle screen on every keypress.
        if self.watching.get(player_id).is_some_and(|f| f.battle_id() == feed.battle_id()) {
            return (Vec::new(), Vec::new());
        }
        let mut out = self.stop_watching(player_id, "stopped");
        out.extend(self.open_watch(player_id, feed));
        (out, Vec::new())
    }

    /// `run.stop_watching`. Idempotent by design — the client fires it off the same key
    /// that opened the feed, so "watching nothing" is an answer, not an error.
    fn handle_stop_watching(
        &mut self,
        player_id: &str,
        _raw: RawEnvelope,
    ) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        (self.stop_watching(player_id, "stopped"), Vec::new())
    }

    /// Point `player_id` at `feed` and send them its opening roster. For a player battle
    /// this also enrolls them in that slot's `spectators`, which is what puts them on the
    /// audience funnel — from here on they receive the fight's own messages and this side
    /// has nothing per-message to remember.
    fn open_watch(&mut self, player_id: &str, feed: WatchFeed) -> Vec<Outgoing> {
        let battle_id = feed.battle_id();
        let (allies, enemies) = match &feed {
            WatchFeed::Battle(id) => {
                let Some(slot) = self.battles.iter().find(|b| &b.battle_id == id) else {
                    return Vec::new();
                };
                let (mut allies, enemies) = slot.battle.wire_combatants();
                inject_hero_names(&slot.player_combatants, &self.hero_names, &mut allies);
                (allies, enemies)
            }
            // A clash has no "our side": both mobs are somebody else's problem, so every
            // body lands on the enemy side and the arena draws them as the knot they are.
            WatchFeed::Clash { anchor, .. } => (Vec::new(), self.clash_combatants(anchor)),
        };
        if enemies.is_empty() && allies.is_empty() {
            return Vec::new();
        }
        let feed = match feed {
            WatchFeed::Clash { anchor, .. } => WatchFeed::Clash {
                roster: enemies.iter().map(|c| c.combatant_id.clone()).collect(),
                anchor,
            },
            other => other,
        };
        if let WatchFeed::Battle(id) = &feed {
            if let Some(slot) = self.battles.iter_mut().find(|b| &b.battle_id == id) {
                slot.spectators.insert(player_id.to_string());
            }
        }
        self.watching.insert(player_id.to_string(), feed);
        let told = self.trial_so_far(&battle_id, player_id);
        let mut out = vec![out_msg(
            player_id,
            &wb::Started {
                battle_id,
                encounter_class: EncounterClass::Standard,
                allies,
                enemies,
                your_combatant_id: String::new(),
                your_combatant_ids: Vec::new(),
                triggered_by: None,
                spectating: true,
                opening: meld_battle::Opening::Rolled.wire().to_string(),
            },
        )];
        out.extend(told);
        out
    }

    /// Close `player_id`'s feed, if they have one, and say why. Also un-enrolls them from
    /// the battle slot's `spectators` so a stale entry can never keep broadcasting to
    /// somebody who has walked away.
    fn stop_watching(&mut self, player_id: &str, reason: &str) -> Vec<Outgoing> {
        let Some(feed) = self.watching.remove(player_id) else {
            return Vec::new();
        };
        if let WatchFeed::Battle(id) = &feed {
            if let Some(slot) = self.battles.iter_mut().find(|b| &b.battle_id == id) {
                slot.spectators.remove(player_id);
            }
        }
        vec![out_msg(
            player_id,
            &wb::WatchEnded { battle_id: feed.battle_id(), reason: reason.to_string() },
        )]
    }

    /// Every creature swinging in the clash anchored on `anchor`, as combatants. Their
    /// gauge is the wind-up to their next blow (`skirmish_cd` against its interval), so a
    /// watched clash reads as a fight with timing rather than HP bars twitching at random.
    fn clash_combatants(&self, anchor: &str) -> Vec<Combatant> {
        let interval = self.balance.ai.skirmish_attack_interval.max(0.001);
        let Some(clash) = self.arena.clash_of(anchor) else {
            return Vec::new();
        };
        clash
            .members
            .iter()
            .filter_map(|id| self.arena.monsters.iter().find(|m| &m.entity_id == id))
            .map(|m| Combatant {
                combatant_id: m.entity_id.clone(),
                kind: CombatantKind::Monster,
                player_id: None,
                monster_kind: Some(m.monster_kind.clone()),
                level: m.level,
                hp: m.hp,
                max_hp: m.max_hp,
                gauge: (1.0 - (m.skirmish_cd / interval)).clamp(0.0, 1.0),
                // The faction rides the wire so the two sides of a brawl are legible as
                // sides. Same `key:value` convention every other per-combatant extra uses.
                statuses: vec![format!("faction:{}", m.faction)],
            })
            .collect()
    }

    /// Per-tick upkeep for every watcher (`SOC-3`): drop the feeds that are no longer
    /// watchable, and drive the ones this side has to drive itself.
    ///
    /// A player battle needs nothing here — the watcher is on its audience funnel, so it
    /// streams itself. A CLASH has no engine behind it, so its gauges and HP are sent
    /// from here; its roster is re-sent only when it actually changes, because a
    /// `battle.started` every tick would rebuild the client's battle screen ten times a
    /// second.
    fn sweep_watchers(&mut self) -> Vec<Outgoing> {
        let mut out = Vec::new();
        let reach = self.balance.ai.watch_radius;
        let watchers: Vec<(String, WatchFeed)> =
            self.watching.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        for (pid, feed) in watchers {
            // Gone from the overworld entirely — the run ended, or they descended into a
            // dungeon. Nothing to watch from in there, and the reason is not "your own
            // fight": they simply stopped standing where the feed made sense.
            let Some(mine) = self.party_id_of(&pid) else {
                out.extend(self.stop_watching(&pid, "stopped"));
                continue;
            };
            if self.location.contains_key(&pid) {
                out.extend(self.stop_watching(&pid, "stopped"));
                continue;
            }
            // Pulled into (or opted into) a fight of their own. The client must be told
            // WHY, because it has just been sent its own `battle.started` and must not act
            // on this one — see the note on `battle.watch_ended`.
            if self.battle_of_party(mine).is_some() {
                out.extend(self.stop_watching(&pid, "own_battle"));
                continue;
            }
            let Some(me) = self.arena.avatar(&pid).map(|a| a.position) else {
                out.extend(self.stop_watching(&pid, "stopped"));
                continue;
            };
            match feed {
                WatchFeed::Battle(id) => {
                    let Some(at) = self.battles.iter().find(|b| b.battle_id == id).map(|b| b.pos)
                    else {
                        // The slot is gone, so the fight is over. `battle.ended` never
                        // reaches a watcher (it carries somebody else's XP and haul), so
                        // this is the message that closes their screen.
                        out.extend(self.stop_watching(&pid, "finished"));
                        continue;
                    };
                    if me.distance_to(&at) > reach {
                        out.extend(self.stop_watching(&pid, "out_of_range"));
                    }
                }
                WatchFeed::Clash { anchor, roster } => {
                    let Some(at) = self.arena.clash_of(&anchor).map(|c| c.position) else {
                        out.extend(self.stop_watching(&pid, "finished"));
                        continue;
                    };
                    if me.distance_to(&at) > reach {
                        out.extend(self.stop_watching(&pid, "out_of_range"));
                        continue;
                    }
                    let now = self.clash_combatants(&anchor);
                    let ids: Vec<String> = now.iter().map(|c| c.combatant_id.clone()).collect();
                    if ids != roster {
                        // Somebody joined the brawl or fell out of it: re-send the roster
                        // so the arena matches the fight, and remember it so the next tick
                        // is quiet again.
                        self.watching.insert(
                            pid.clone(),
                            WatchFeed::Clash { anchor: anchor.clone(), roster: ids },
                        );
                        out.push(out_msg(
                            &pid,
                            &wb::Started {
                                battle_id: format!("clash:{anchor}"),
                                encounter_class: EncounterClass::Standard,
                                allies: Vec::new(),
                                enemies: now,
                                your_combatant_id: String::new(),
                                your_combatant_ids: Vec::new(),
                                triggered_by: None,
                                spectating: true,
                                // A CLASH is two creatures already at it — a watcher
                                // arrives mid-fight, so nobody's opening is theirs to see.
                                opening: meld_battle::Opening::Rolled.wire().to_string(),
                            },
                        ));
                        continue;
                    }
                    out.push(out_msg(
                        &pid,
                        &wb::GaugeUpdate {
                            battle_id: format!("clash:{anchor}"),
                            server_tick: self.tick_count as i64,
                            combatants: now
                                .into_iter()
                                .map(|c| wb::GaugeEntry {
                                    combatant_id: c.combatant_id,
                                    gauge: c.gauge,
                                    hp: c.hp,
                                    statuses: c.statuses,
                                })
                                .collect(),
                        },
                    ));
                }
            }
        }
        out
    }

}

impl WorldActor {
    /// Rename one of the caller's heroes: update the active run's names + the
    /// session cache (for the next dive, via a `SetSessionHeroName` effect),
    /// persist to Postgres, and re-send the roster so the party panel updates at
    /// once.
    fn handle_rename_hero(
        &mut self,
        player_id: &str,
        raw: RawEnvelope,
    ) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        let req: wr::RenameHero = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => {
                return (
                    vec![error(player_id, ErrorCode::ValidationError, "bad rename_hero", Some(raw.seq))],
                    Vec::new(),
                )
            }
        };
        let party_size = self.balance.battle.party_size_per_player.max(1) as i32;
        let name: String = req.name.trim().chars().take(24).collect();
        if name.is_empty() || req.slot < 0 || req.slot >= party_size {
            return (
                vec![error(player_id, ErrorCode::ValidationError, "Invalid hero name or slot.", Some(raw.seq))],
                Vec::new(),
            );
        }
        let slot = req.slot as usize;
        // Active run's names (so battle + panel reflect it now).
        if let Some(names) = self.hero_names.get_mut(player_id) {
            if let Some(n) = names.get_mut(slot) {
                *n = name.clone();
            }
        }
        // Session cache (used to form the next dive) — Router-owned, so emit an effect.
        let effects = vec![WorldEffect::SetSessionHeroName {
            player_id: player_id.to_string(),
            slot,
            name: name.clone(),
        }];
        let _ = self
            .db_writes
            .send(DbWrite::HeroRename(player_id.to_string(), slot as i16, name));
        (
            vec![out_msg(
                player_id,
                &{
                    let (synergies, combos) = self.party_depth(player_id);
                    wr::Party { heroes: self.party_views(player_id), synergies, combos, abilities: self.party_ability_views(player_id) }
                },
            )],
            effects,
        )
    }

    /// Set one of the caller's heroes to the front or back row: update the active
    /// run's formation + the session cache (for the next dive, via a
    /// `SetSessionHeroRow` effect), persist to Postgres, and re-send the roster so
    /// the party panel updates at once. Applies to the next battle assembled (an
    /// in-progress battle's Fighters are already built).
    fn handle_set_formation(
        &mut self,
        player_id: &str,
        raw: RawEnvelope,
    ) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        let req: wr::SetFormation = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => {
                return (
                    vec![error(player_id, ErrorCode::ValidationError, "bad set_formation", Some(raw.seq))],
                    Vec::new(),
                )
            }
        };
        let party_size = self.balance.battle.party_size_per_player.max(1) as i32;
        if req.slot < 0 || req.slot >= party_size {
            return (
                vec![error(player_id, ErrorCode::ValidationError, "Invalid hero slot.", Some(raw.seq))],
                Vec::new(),
            );
        }
        let slot = req.slot as usize;
        let back = req.back_row;
        // Active run's formation (so the panel + next battle reflect it).
        let rows = self.hero_rows.entry(player_id.to_string()).or_default();
        while rows.len() <= slot {
            rows.push(false);
        }
        rows[slot] = back;
        // Session cache (used to form the next dive) — Router-owned, so emit an effect.
        let effects = vec![WorldEffect::SetSessionHeroRow {
            player_id: player_id.to_string(),
            slot,
            back,
        }];
        let _ = self
            .db_writes
            .send(DbWrite::HeroFormation(player_id.to_string(), slot as i16, back));
        (
            vec![out_msg(
                player_id,
                &{
                    let (synergies, combos) = self.party_depth(player_id);
                    wr::Party { heroes: self.party_views(player_id), synergies, combos, abilities: self.party_ability_views(player_id) }
                },
            )],
            effects,
        )
    }
}

impl WorldActor {
    /// Equip (or unequip) a piece of this run's not-yet-banked loot gear onto a
    /// hero slot. Unlike Vault equip (HTTP, persists to Postgres, effective
    /// from the next dive), this only touches the in-memory run — no DB write,
    /// since red gear isn't owned until extraction anyway — and takes effect
    /// on the caller's very next battle via `effective_gear_bonus`.
    fn handle_equip_loot(
        &mut self,
        player_id: &str,
        raw: RawEnvelope,
    ) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        let req: wr::EquipLoot = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => {
                return (vec![error(player_id, ErrorCode::ValidationError, "bad equip_loot", Some(raw.seq))], Vec::new())
            }
        };
        if let Some(slot) = req.hero_slot {
            let party_size = self.balance.battle.party_size_per_player.max(1) as i32;
            if slot < 0 || slot >= party_size {
                return (vec![error(player_id, ErrorCode::ValidationError, "Invalid hero slot.", Some(raw.seq))], Vec::new());
            }
        }
        // This dive's class for the target slot (if equipping) — class isn't
        // persisted per hero, only chosen per dive, so `party_classes` (set at
        // `enter_maze`) is the only place this run's actual class lives.
        let hero_class: Option<String> = req.hero_slot.and_then(|slot| {
            self.party_classes
                .get(player_id)
                .and_then(|v| v.get(slot as usize))
                .map(|c| meld_run::class_key(*c).to_string())
        });
        let Some(r) = self.run.run_mut(player_id) else {
            return (vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))], Vec::new());
        };
        let Some(idx) = r.looted_gear.iter().position(|g| g.gear_id == req.gear_id) else {
            return (vec![error(player_id, ErrorCode::NotFound, "No such loot gear.", Some(raw.seq))], Vec::new());
        };
        if let Some(slot) = req.hero_slot {
            let item_class = &r.looted_gear[idx].class_key;
            if !item_class.is_empty() && hero_class.as_deref() != Some(item_class.as_str()) {
                return (vec![error(
                    player_id,
                    ErrorCode::ValidationError,
                    "Wrong class for this item.",
                    Some(raw.seq),
                )], Vec::new());
            }
            // One item per hero+category: unequip anything else this hero has
            // worn this run in the same category before wearing the new one.
            let category = r.looted_gear[idx].slot.clone();
            // Per-(hero, category) capacity mirrors the Vault rule: two
            // accessory slots (ACCESSORY_1/2), one of everything else. When
            // full, the oldest worn piece makes room for the new one.
            let cap = if category == "accessory" { 2 } else { 1 };
            loop {
                let worn: Vec<usize> = r
                    .looted_gear
                    .iter()
                    .enumerate()
                    .filter(|(i, g)| {
                        *i != idx && g.slot == category && g.equipped_hero_slot == Some(slot)
                    })
                    .map(|(i, _)| i)
                    .collect();
                if worn.len() < cap {
                    break;
                }
                r.looted_gear[worn[0]].equipped_hero_slot = None;
            }
            r.looted_gear[idx].equipped_hero_slot = Some(slot);
        } else {
            r.looted_gear[idx].equipped_hero_slot = None;
        }
        (vec![out_msg(player_id, &wr::RunGear { gear: r.looted_gear.clone() })], Vec::new())
    }

    /// The pieces one press of "equip best" should put on `hero_slot`, as `(index into
    /// `looted`, wear slot)` — the pure half of [`WorldActor::handle_equip_loot_best`],
    /// and the same four rules the Vault's own picker uses.
    ///
    /// Candidates are what NOBODY is wearing plus what this hero already has on: a press
    /// never strips a teammate, so it stays predictable and easy to undo.
    ///
    /// Loot also has to beat the Vault piece it would displace. The second list is the
    /// categories where the Vault wins outright, so any loot this hero wears there comes off.
    fn best_loot_picks(
        looted: &[LootGear],
        vault: &[meld_proto::equipment::WornPiece],
        hero_slot: i32,
        class: CharacterClass,
        weights: [f64; 3],
    ) -> (Vec<(usize, &'static str)>, Vec<&'static str>) {
        let score = |g: &LootGear| {
            meld_proto::equipment::gear_score(g.atk_bonus, g.def_bonus, g.spd_bonus, g.tier, weights)
        };
        let mut picks: Vec<(usize, &'static str)> = Vec::new();
        let mut vault_wins: Vec<&'static str> = Vec::new();
        for wear_slot in meld_proto::equipment::SLOTS {
            let best = looted
                .iter()
                .enumerate()
                .filter(|(_, g)| g.slot == wear_slot)
                .filter(|(_, g)| {
                    g.equipped_hero_slot.is_none() || g.equipped_hero_slot == Some(hero_slot)
                })
                // A piece chewed down to 0 max durability cannot be worn (CANON D6).
                .filter(|(_, g)| g.max_durability > 0)
                .filter(|(_, g)| {
                    meld_proto::equipment::can_wear(
                        class,
                        &g.slot,
                        &g.class_key,
                        &g.family,
                        &g.armor_weight,
                    )
                })
                .max_by(|(_, a), (_, b)| score(a).total_cmp(&score(b)))
                .map(|(i, _)| i);
            if let Some(i) = best {
                // The Vault piece loot would push out: the weakest one, and only once the
                // category is full.
                let held: Vec<f64> = vault
                    .iter()
                    .filter(|p| p.slot == wear_slot)
                    .map(|p| meld_proto::equipment::gear_score(p.atk, p.def, p.spd, p.tier, weights))
                    .collect();
                let displaced = (held.len() >= meld_proto::equipment::category_capacity(wear_slot))
                    .then(|| held.into_iter().min_by(f64::total_cmp))
                    .flatten();
                match displaced {
                    Some(d) if score(&looted[i]) < d => vault_wins.push(wear_slot),
                    // A tie leaves things as they are.
                    Some(d) if score(&looted[i]) == d
                        && looted[i].equipped_hero_slot != Some(hero_slot) => {}
                    _ => picks.push((i, wear_slot)),
                }
            }
        }
        // A two-hander reserves the off-hand, so drop the off-hand pick rather than wearing
        // a pair the battle would have to refuse (GR-5).
        let two_handed = picks.iter().any(|(i, wear_slot)| {
            *wear_slot == "main_hand"
                && meld_proto::equipment::ItemFamily::from_wire(&looted[*i].family)
                    .is_some_and(|f| f.reserves_off_hand())
        });
        if two_handed {
            picks.retain(|(_, wear_slot)| *wear_slot != "off_hand");
        }
        (picks, vault_wins)
    }

    /// Dress one hero in the best of THIS RUN'S loot — the run-scoped twin of the Vault's
    /// `equip-best` (HTTP).
    ///
    /// ⚠️ **"EQUIP BEST" DID NOTHING YOU COULD SEE DURING A DIVE.** The button only ever
    /// called the Vault endpoint, and a Vault loadout takes effect from the NEXT dive
    /// (vault-gear.md) — so mid-run it rearranged gear for later while ignoring every piece
    /// the dive had just turned up, which is the only gear that can change this run's
    /// fights. Reported from play as the button not working in a dive.
    ///
    /// The same rules as the Vault version, because they are the same rules: class
    /// legality (GR-5), no broken pieces, a two-hander reserves the off-hand, and only
    /// gear nobody is wearing (or that this hero already has on) — never a teammate's.
    fn handle_equip_loot_best(
        &mut self,
        player_id: &str,
        raw: RawEnvelope,
    ) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        let req: wr::EquipLootBest = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => {
                return (vec![error(player_id, ErrorCode::ValidationError, "bad equip_loot_best", Some(raw.seq))], Vec::new())
            }
        };
        let party_size = self.balance.battle.party_size_per_player.max(1) as i32;
        if req.hero_slot < 0 || req.hero_slot >= party_size {
            return (vec![error(player_id, ErrorCode::ValidationError, "Invalid hero slot.", Some(raw.seq))], Vec::new());
        }
        // This dive's class for the slot — the only place a hero's class lives mid-run.
        let class_key: Option<String> = self
            .party_classes
            .get(player_id)
            .and_then(|v| v.get(req.hero_slot as usize))
            .map(|c| meld_run::class_key(*c).to_string());
        let Some(class) = class_key
            .as_deref()
            .and_then(meld_proto::equipment::class_from_key)
        else {
            return (vec![error(player_id, ErrorCode::InvalidState, "That hero has no class.", Some(raw.seq))], Vec::new());
        };
        let weights = class_key
            .as_deref()
            .and_then(|k| self.balance.equip_best.get(k))
            .copied()
            .unwrap_or([1.0, 1.0, 1.0]);
        let slot = req.hero_slot;
        let vault = self
            .gear_bonuses
            .get(player_id)
            .and_then(|v| v.get(slot as usize))
            .map(|b| b.pieces.clone())
            .unwrap_or_default();
        let Some(r) = self.run.run_mut(player_id) else {
            return (vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))], Vec::new());
        };
        let (picks, vault_wins) =
            Self::best_loot_picks(&r.looted_gear, &vault, slot, class, weights);
        for g in r.looted_gear.iter_mut() {
            if g.equipped_hero_slot == Some(slot) && vault_wins.contains(&g.slot.as_str()) {
                g.equipped_hero_slot = None;
            }
        }
        // Everything this hero wore in a category the picks replace comes off first, so the
        // per-(hero, category) capacity can never be exceeded by a press of one button.
        for (i, wear_slot) in &picks {
            for (j, g) in r.looted_gear.iter_mut().enumerate() {
                if j != *i && g.slot == *wear_slot && g.equipped_hero_slot == Some(slot) {
                    g.equipped_hero_slot = None;
                }
            }
        }
        for (i, _) in &picks {
            r.looted_gear[*i].equipped_hero_slot = Some(slot);
        }
        (vec![out_msg(player_id, &wr::RunGear { gear: r.looted_gear.clone() })], Vec::new())
    }

    /// Merge a party into the in-progress battle (the toucher opted in via
    /// `run.join_battle`). The joiner brings their full hero composition, exactly
    /// as if they'd started the fight.
    fn join_battle(&mut self, toucher: &str, party_id: u32, battle_id: &str) -> Vec<Outgoing> {
        let balance = self.balance.clone();
        let cap =
            meld_proto::limits::PARTY_MAX * self.balance.battle.merge_cap_normal_instances.max(1) as usize;
        // Read gear from the world's own synced mirror (same data a live session
        // read returned; see `WorldActor::gear_bonuses`).
        let bonuses: HashMap<String, Vec<GearBonus>> = self.gear_bonuses.clone();
        let edges = self.edges.clone();
        if self.battle_by_id(battle_id).is_none() {
            return Vec::new();
        }

        // Build the joining party's combatants — the joiner's full hero
        // composition (parallel to `hero_hp`), just like starting a fight. These go
        // into the target battle's own combatant maps.
        let joiners: Vec<String> = self
            .run
            .runs
            .iter()
            .filter(|r| r.party_id == party_id)
            .map(|r| r.player_id.clone())
            .collect();
        let mut party: Vec<meld_run::PartyMember> = Vec::new();
        let mut hp_overrides: Vec<Option<i32>> = Vec::new();
        let mut row_overrides: Vec<Option<bool>> = Vec::new();
        let mut add_combatant_player: HashMap<String, String> = HashMap::new();
        let mut add_player_combatants: HashMap<String, Vec<String>> = HashMap::new();
        for pid in &joiners {
            let r_ref = self.run.runs.iter().find(|r| &r.player_id == pid);
            let lead = r_ref.map(|r| r.character_class).unwrap_or(CharacterClass::Explorer);
            let looted = r_ref.map(|r| r.looted_gear.as_slice()).unwrap_or(&[]);
            let comp = self
                .party_classes
                .get(pid)
                .cloned()
                .unwrap_or_else(|| vec![lead]);
            let hp_vec = self.hero_hp.get(pid).cloned().unwrap_or_default();
            let row_vec = self.hero_rows.get(pid).cloned().unwrap_or_default();
            let hero_bonuses = bonuses.get(pid);
            let mut cids = Vec::new();
            for (slot, cls) in comp.iter().enumerate() {
                let cid = Uuid::now_v7().to_string();
                add_combatant_player.insert(cid.clone(), pid.clone());
                // Each hero wears their own gear (per-character equip slots).
                let vault_bonus = hero_bonuses.and_then(|v| v.get(slot)).cloned().unwrap_or_default();
                let bonus = effective_gear_bonus(
                    vault_bonus,
                    looted,
                    slot as i32,
                    edges.get(pid).and_then(|v| v.get(slot)),
                    *cls,
                );
                party.push((pid.clone(), cid.clone(), *cls, bonus));
                hp_overrides.push(hp_vec.get(slot).copied());
                row_overrides.push(row_vec.get(slot).copied());
                cids.push(cid);
            }
            add_player_combatants.insert(pid.clone(), cids);
        }
        if party.is_empty() {
            return Vec::new();
        }
        // Merge cap: a touch that would exceed it does not merge (combat-atb.md).
        let current = self.battle_by_id(battle_id).unwrap().battle.player_count();
        if current + party.len() > cap {
            return Vec::new();
        }

        let mut fighters = meld_run::party_fighters(&party, &self.run, &balance, &row_overrides);
        // Carry each joining hero's persisted HP into the merged battle.
        for (f, hp) in fighters.iter_mut().zip(hp_overrides.iter()) {
            if let Some(h) = hp {
                f.hp = (*h).clamp(0, f.max_hp);
            }
        }

        let names = self.hero_names.clone();
        // Apply to the target battle slot, then extract what messaging needs.
        let (encounter_class, mut allies, enemies, joined_pc, grown_enemies) = {
            let slot = self.battle_by_id_mut(battle_id).unwrap();
            slot.battle.join(fighters);
            let grown_enemies: Vec<_> = slot
                .dungeon
                .as_mut()
                .and_then(|d| d.grows.as_mut())
                .and_then(|g| {
                    let new = joiners.iter().filter(|p| g.counted.insert((*p).clone())).count();
                    slot.battle.grow(&g.boss, g.share * new as i32)
                })
                .into_iter()
                .collect();
            slot.parties.insert(party_id);
            for (k, v) in add_combatant_player {
                slot.combatant_player.insert(k, v);
            }
            name_heroes(&mut slot.battle, &add_player_combatants, &names);
            for (k, v) in add_player_combatants {
                slot.player_combatants.insert(k, v);
            }
            let (allies, enemies) = slot.battle.wire_combatants();
            (slot.battle.encounter_class, allies, enemies, slot.player_combatants.clone(), grown_enemies)
        };
        inject_hero_names(&joined_pc, &self.hero_names, &mut allies);
        for pid in &joiners {
            if let Some(a) = self.arena.avatar_mut(pid) {
                a.state = "in_battle".to_string();
            }
        }

        let battle_id = battle_id.to_string();
        // Joining combatants (for party_joined to the existing side).
        let joining_allies: Vec<meld_proto::common::Combatant> = allies
            .iter()
            .filter(|c| {
                c.player_id
                    .as_ref()
                    .map(|p| joiners.contains(p))
                    .unwrap_or(false)
            })
            .cloned()
            .collect();

        let mut out = Vec::new();
        // battle.started (full state) to the joiners.
        for pid in &joiners {
            let yours = joined_pc.get(pid).cloned().unwrap_or_default();
            out.push(out_msg(
                pid,
                &wb::Started {
                    battle_id: battle_id.clone(),
                    encounter_class,
                    allies: allies.clone(),
                    enemies: enemies.clone(),
                    your_combatant_id: yours.first().cloned().unwrap_or_default(),
                    your_combatant_ids: yours,
                    triggered_by: Some(toucher.to_string()),
                    spectating: false,
                    opening: meld_battle::Opening::Rolled.wire().to_string(),
                },
            ));
        }
        for pid in &joiners {
            out.extend(self.trial_so_far(&battle_id, pid));
        }
        // battle.party_joined (delta) to everyone already in the battle.
        let members = self
            .battle_by_id(&battle_id)
            .map(|s| self.audience_of(s))
            .unwrap_or_default();
        let existing: Vec<String> = members
            .into_iter()
            .filter(|pid| !joiners.contains(pid))
            .collect();
        for pid in &existing {
            out.push(out_msg(
                pid,
                &wb::PartyJoined {
                    battle_id: battle_id.clone(),
                    joining_instance_id: self.run.instance_id.clone(),
                    joining_allies: joining_allies.clone(),
                    grown_enemies: grown_enemies.clone(),
                },
            ));
        }
        out
    }

    fn handle_submit(
        &mut self,
        player_id: &str,
        raw: RawEnvelope,
    ) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        let submit: wb::SubmitAction = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => {
                return (
                    vec![error(
                        player_id,
                        ErrorCode::ValidationError,
                        "bad submit_action",
                        Some(raw.seq),
                    )],
                    Vec::new(),
                )
            }
        };
        // Route to the battle named in the request, and only if the sender is
        // actually in it (with concurrent battles, the id disambiguates which one).
        let owned = match self.battle_by_id(&submit.battle_id) {
            Some(slot) => slot.player_combatants.get(player_id).cloned().unwrap_or_default(),
            None => {
                return (
                    vec![error(
                        player_id,
                        ErrorCode::NotFound,
                        "Unknown battle.",
                        Some(raw.seq),
                    )],
                    Vec::new(),
                )
            }
        };
        // The actor must be one of the sender's own combatants; default to their
        // first hero when the client doesn't name one (back-compat). This is also what
        // refuses a WATCHER (`SOC-3`): a spectator is on the battle's audience funnel but
        // owns nothing in it, so `owned` is empty and every action they could send lands
        // on "Not a combatant." — no separate spectator guard to keep in sync.
        let actor_cid = match &submit.actor_combatant_id {
            Some(cid) if owned.contains(cid) => cid.clone(),
            Some(_) => {
                return (
                    vec![error(
                        player_id,
                        ErrorCode::ValidationError,
                        "That combatant is not yours.",
                        Some(raw.seq),
                    )],
                    Vec::new(),
                )
            }
            None => match owned.first() {
                Some(cid) => cid.clone(),
                None => {
                    return (
                        vec![error(
                            player_id,
                            ErrorCode::NotFound,
                            "Not a combatant.",
                            Some(raw.seq),
                        )],
                        Vec::new(),
                    )
                }
            },
        };

        // Battle heal items are FINITE (inventory-backed): an Item action consumes one
        // of its item from the run backpack, and is rejected when you're out. Checked
        // BEFORE submit (reject), spent AFTER it's accepted.
        let consume_kind: Option<String> = if submit.action == BattleActionKind::Item {
            submit.item_id.clone()
        } else {
            None
        };
        // Which of the sender's heroes is acting. `owned` is built in party-slot order
        // (see `form_battle`), so its index IS the hero slot — and the hero slot is what
        // owns a pouch.
        let actor_slot = owned.iter().position(|c| c == &actor_cid).unwrap_or(0);
        if let Some(kind) = &consume_kind {
            // A hero may only drink what IT is carrying. The shared bag is out of reach
            // in a fight, so being out of heals on the hero whose turn it is is a real
            // outcome rather than a lookup that quietly succeeds from the party's stock.
            let have = self
                .run
                .run_mut(player_id)
                .map_or(0, |r| r.pouch_qty(actor_slot, kind));
            if have <= 0 {
                let name = kind.replace('_', " ");
                return (
                    vec![error(
                        player_id,
                        ErrorCode::ValidationError,
                        format!("This hero is not carrying {name}."),
                        Some(raw.seq),
                    )],
                    Vec::new(),
                );
            }
        }
        let result = {
            let battle = &mut self.battle_by_id_mut(&submit.battle_id).unwrap().battle;
            battle.submit(
                &actor_cid,
                submit.action_id.clone(),
                submit.action,
                submit.target_ids.clone(),
                submit.skill_kind.clone(),
                submit.item_id.clone(),
            )
        };
        match result {
            Ok(events) => {
                let mut out = Vec::new();
                // Accepted → spend one of the item and tell the client (so its count
                // ticks down and the menu can grey it out at zero).
                if let Some(kind) = consume_kind {
                    if let Some(r) = self.run.run_mut(player_id) {
                        r.spend_from_pouch(actor_slot, &kind);
                    }
                    // The pouch is what changed, not the bag — a `backpack_update` here
                    // would decrement a bag stack the client does not have and leave its
                    // mirror short by one.
                    out.extend(self.pouches_msg(player_id));
                }
                let (evout, eff) = self.emit_battle_events(&submit.battle_id, events);
                out.extend(evout);
                // The world can't apply Router-scoped effects (release-from-run
                // touches sessions); hand them back to the Router to apply.
                (out, eff)
            }
            Err(reject) => {
                let (code, message) = reject_to_error(&reject);
                let mut out = vec![error(player_id, code, message, Some(raw.seq))];
                // HAND THE TURN BACK. A refused action does not resolve the hero's turn, so
                // server-side it is still sitting on a full gauge `awaiting` input — but the
                // client dropped it from its `ready` set the moment it fired the order, and
                // `battle.turn_ready` is only emitted on the not-ready -> ready TRANSITION,
                // which already happened. So the hero went uncommandable until the 15 s
                // auto-defend spent its turn, and pressing Second Wind one Adrenaline short
                // read as the ability locking that hero out of the fight.
                //
                // Re-emitting through `emit_battle_events` rather than pushing a message here
                // is deliberate: `TurnReady` then reaches the same audience funnel every other
                // battle event does (fighters + spectators), so a watcher's view cannot drift
                // from the fight's. It is also the GENERAL fix — every refusal, whatever its
                // cause and whenever it is added, hands the turn back through this one point
                // rather than each new check remembering to.
                let still_owed = self
                    .battle_by_id(&submit.battle_id)
                    .is_some_and(|slot| slot.battle.awaiting_turn(&actor_cid));
                if still_owed {
                    let (evout, _) = self.emit_battle_events(
                        &submit.battle_id,
                        vec![meld_battle::Event::TurnReady { combatant_id: actor_cid.clone() }],
                    );
                    out.extend(evout);
                }
                (out, Vec::new())
            }
        }
    }

}

impl WorldActor {
    fn handle_begin_extraction(
        &mut self,
        player_id: &str,
        raw: RawEnvelope,
    ) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        let req: wr::BeginExtraction = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => {
                return (
                    vec![error(
                        player_id,
                        ErrorCode::ValidationError,
                        "bad begin_extraction",
                        Some(raw.seq),
                    )],
                    Vec::new(),
                )
            }
        };
        let now = now_ms();
        let channel_ms = self.balance.runs.extraction_channel_ms;
        if self.battle_of_player(player_id).is_some() {
            return (
                vec![error(
                    player_id,
                    ErrorCode::InvalidState,
                    "Resolve the battle first.",
                    Some(raw.seq),
                )],
                Vec::new(),
            );
        }
        // DG-3b: a dungeon is a committed space (design §4) — no Town Portal inside.
        // Exception: the guided [T]-dive walkthrough's completion screen offers
        // "Go back to town" from inside its one forced tutorial dungeon (DG-3-
        // tutorial) — a normal dive never reaches this branch, since it's gated
        // on the whole world being tutorial-flagged, not on which dungeon.
        if !self.tutorial && self.dungeon_of(player_id).is_some() {
            return (
                vec![error(
                    player_id,
                    ErrorCode::InvalidState,
                    "Can't extract from inside a dungeon — reach the exit.",
                    Some(raw.seq),
                )],
                Vec::new(),
            );
        }
        if self.extraction.contains_key(player_id) {
            return (
                vec![error(
                    player_id,
                    ErrorCode::InvalidState,
                    "Already channeling.",
                    Some(raw.seq),
                )],
                Vec::new(),
            );
        }
        // "portal" requires standing at the single deep portal; "town_portal"
        // works anywhere but requires a Town Portal item (consumed on completion).
        match req.method.as_str() {
            "portal" => {
                if !self.arena.at_portal(player_id) {
                    return (
                        vec![error(
                            player_id,
                            ErrorCode::OutOfRange,
                            "Not at the extraction portal.",
                            Some(raw.seq),
                        )],
                        Vec::new(),
                    );
                }
            }
            "town_portal" => {
                let has = self
                    .run
                    .run_mut(player_id)
                    .is_some_and(|r| r.backpack.iter().any(|i| i.item_kind == TOWN_PORTAL));
                if !has {
                    return (
                        vec![error(
                            player_id,
                            ErrorCode::InvalidState,
                            "No Town Portal item.",
                            Some(raw.seq),
                        )],
                        Vec::new(),
                    );
                }
            }
            _ => {
                return (
                    vec![error(
                        player_id,
                        ErrorCode::ValidationError,
                        "unknown extraction method",
                        Some(raw.seq),
                    )],
                    Vec::new(),
                )
            }
        }
        let completes_at = now + channel_ms;
        self.extraction.insert(
            player_id.to_string(),
            Extraction {
                completes_at,
                method: req.method.clone(),
            },
        );
        if let Some(a) = self.arena.avatar_mut(player_id) {
            a.state = "channeling".to_string();
        }
        let members: Vec<String> = self.run.runs.iter().map(|r| r.player_id.clone()).collect();
        let msgs: Vec<Outgoing> = members
            .iter()
            .map(|pid| {
                out_msg(
                    pid,
                    &wr::ChannelStarted {
                        client_seq: if pid == player_id { Some(raw.seq) } else { None },
                        player_id: player_id.to_string(),
                        method: req.method.clone(),
                        completes_at,
                        fill_ms: channel_ms,
                    },
                )
            })
            .collect();
        (msgs, Vec::new())
    }
}

impl GameState {
    /// Load equipped-gear bonuses (per hero slot) for freshly-connected players.
    /// Passes each slot's class *for this dive* (empty before any `enter_maze`)
    /// so class-restricted gear only contributes when it actually matches —
    /// see `Db::equipped_gear_bonuses`.
    async fn flush_gear_loads(&mut self) {
        let loads: Vec<String> = std::mem::take(&mut self.pending_gear_load);
        let party_size = self.balance.battle.party_size_per_player as i32;
        for pid in loads {
            if let Ok(uid) = Uuid::parse_str(&pid) {
                let hero_classes: Vec<String> = self
                    .world_of(&pid)
                    .and_then(|inst| inst.party_classes.get(&pid))
                    .map(|classes| classes.iter().map(|c| meld_run::class_key(*c).to_string()).collect())
                    .unwrap_or_default();
                if let Ok(bonuses) = self.db.equipped_gear_bonuses(uid, party_size, &hero_classes).await {
                    if let Some(s) = self.sessions.get_mut(&pid) {
                        s.gear_bonuses = bonuses.clone();
                    }
                    // Keep the world-local mirror in lock-step for any player who is
                    // currently a member of the running world. This is what makes the
                    // world copy behaviour-identical to a live session read: gear only
                    // changes here (and at form_run), and this flush runs AFTER `tick`
                    // in the loop, so a moved method never sees a stale copy mid-tick.
                    if let Some(w) = self.world_of_mut(&pid) {
                        if w.run.runs.iter().any(|r| r.player_id == pid) {
                            // Re-dress on the way in. THIS is where the dev flag used to
                            // die: `form_run` dressed the party, and this line — a tick
                            // later, with the real (often empty) Vault — put the undressed
                            // set straight back. The flag held for as long as it took the
                            // first gear load to land, and never longer.
                            let classes =
                                w.party_classes.get(&pid).cloned().unwrap_or_default();
                            let bonuses = dress_for_dev(&w.balance, &classes, bonuses, dev_gear_tier());
                            w.gear_bonuses.insert(pid.clone(), bonuses);
                        }
                    }
                }
            }
        }
    }

    /// Refresh one player's pending-backpack materials (withdrawn from the Vault
    /// storage chest) right before `run.enter_maze` is handled, so `form_run` can
    /// drain them synchronously into the fresh run's Backpack in the same call.
    /// Unlike `flush_gear_loads`, this can't be a queue-drained-next-tick load:
    /// the value is needed *this* call, not later at battle time, so it's fetched
    /// on demand for the one player about to dive.
    async fn flush_pending_materials(&mut self, pid: &str) {
        if let Ok(uid) = Uuid::parse_str(pid) {
            if let Ok(items) = self.db.get_pending_backpack(uid).await {
                if let Some(s) = self.sessions.get_mut(pid) {
                    s.pending_materials = items;
                }
            }
        }
    }

    /// Backfill any of a player's hero slots missing a piece of gear in some
    /// category with a permanent, class-unrestricted starter piece
    /// (`Db::ensure_starter_gear`) right before a dive forms. The write only
    /// needs to land before `form_run` runs (moments later, in the same
    /// call) — `gear_bonuses` itself is refreshed by the existing
    /// queue-drained-next-tick reload `form_run` already triggers
    /// (`pending_gear_load`), same as any other Vault equip change.
    async fn ensure_starter_gear_for(&mut self, pid: &str) {
        if let Ok(uid) = Uuid::parse_str(pid) {
            let party_size = self.balance.battle.party_size_per_player.max(1) as i32;
            if let Err(e) = self.db.ensure_starter_gear(uid, party_size).await {
                tracing::error!("ensure_starter_gear failed for {pid}: {e}");
            }
        }
    }

    /// A smith job at the CITY anvil: no station, and the caller is their own smith.
    /// Their persistent Forging level is looked up on the flush like everything else,
    /// so the only gate here is that the request is well-formed.
    fn handle_anvil_request(&mut self, player_id: &str, raw: RawEnvelope) -> Vec<Outgoing> {
        let seq = raw.seq;
        let req: wr::SmithRequest = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => {
                return vec![error(player_id, ErrorCode::ValidationError, "bad smith_request", Some(seq))]
            }
        };
        if !matches!(req.service.as_str(), "reroll" | "repair" | "enhance") {
            return vec![error(player_id, ErrorCode::ValidationError, "No such service.", Some(seq))];
        }
        // An edge dies with the dive, so buying one in town would be buying nothing.
        if req.service == "enhance" {
            return vec![error(
                player_id,
                ErrorCode::InvalidState,
                "An edge only lasts a dive - ask a smith in the field.",
                Some(seq),
            )];
        }
        let level = self
            .sessions
            .get(player_id)
            .and_then(|s| s.forging_level)
            .unwrap_or(1);
        self.open_heat(SmithJob {
            requester: player_id.to_string(),
            owner: player_id.to_string(),
            kind: "smith".to_string(),
            smith_level: level,
            crew: 0,
            station_id: String::new(),
            gear_id: req.gear_id,
            service: req.service,
            material: req.material,
            recipe: String::new(),
            client_seq: seq,
            quality: 0.0,
        });
        Vec::new()
    }

    /// Open a heat for an accepted smith job: lay out the bar and hand it to the smith.
    /// Nothing is spent yet — a heat that is never struck costs nothing but the walk.
    fn open_heat(&mut self, job: SmithJob) {
        let tier = self
            .open_heat_tier(&job)
            .unwrap_or(0);
        self.next_job = self.next_job.wrapping_add(1);
        let job_id = format!("heat-{}", self.next_job);
        let heat = meld_world::tempo::schedule(
            &self.balance,
            tier,
            job.smith_level,
            job.crew,
            now_ms() ^ hash_str(&job_id),
        );
        let started = wr::TempoStarted {
            job_id: job_id.clone(),
            service: job.service.clone(),
            strikes: heat.strikes,
            sweep_ms: heat.sweep_ms,
            bands: heat
                .bands
                .iter()
                .map(|b| wr::TempoBand { lo: b.lo, hi: b.hi })
                .collect(),
        };
        let requester = job.requester.clone();
        self.open_heats.insert(
            job_id,
            OpenHeat {
                job,
                heat,
                strikes: Vec::new(),
                opened_at: now_ms(),
            },
        );
        self.dispatch(vec![out_msg(&requester, &started)]);
    }

    /// The tier the heat's difficulty rides. The gear row is in Postgres, so the world
    /// cannot know it mid-tick; the run's own depth band is the honest stand-in, and it
    /// says the same thing — deeper work is harder work.
    fn open_heat_tier(&self, job: &SmithJob) -> Option<i32> {
        // A brew's difficulty is the recipe's own level — the alembic's answer to a
        // piece's tier.
        if job.service == "brew" {
            return meld_proto::consumables::recipe(&job.recipe).map(|r| r.min_level);
        }
        let w = self.world_of(&job.requester)?;
        let run = w.run.runs.iter().find(|r| r.player_id == job.requester)?;
        Some(
            meld_world::Scaling::new(&self.balance).tier(run.max_distance_reached.max(0) as i64)
                as i32,
        )
    }

    /// A blow. The client reports where the marker was; the server owns the bar, so a
    /// strike is only ever a claim about timing, never about whether it counted.
    fn handle_strike(&mut self, player_id: &str, raw: RawEnvelope) -> Vec<Outgoing> {
        let req: wr::Strike = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => {
                return vec![error(player_id, ErrorCode::ValidationError, "bad strike", Some(raw.seq))]
            }
        };
        let Some(open) = self.open_heats.get_mut(&req.job_id) else {
            return vec![error(player_id, ErrorCode::InvalidState, "No heat open.", Some(raw.seq))];
        };
        // Someone else's heat is not yours to strike.
        if open.job.requester != player_id {
            return vec![error(player_id, ErrorCode::InvalidState, "Not your heat.", Some(raw.seq))];
        }
        if open.strikes.len() < open.heat.strikes.max(0) as usize {
            open.strikes.push(req.at.clamp(0.0, 1.0));
        }
        if open.strikes.len() >= open.heat.strikes.max(0) as usize {
            self.grade_heat(&req.job_id);
        }
        Vec::new()
    }

    /// Grade a heat and queue its Postgres half.
    fn grade_heat(&mut self, job_id: &str) {
        let Some(open) = self.open_heats.remove(job_id) else { return };
        let mut job = open.job;
        job.quality = meld_world::tempo::grade(&open.heat, &open.strikes);
        self.pending_smith.push(job);
    }

    /// Grade any heat whose window has run out. A smith who walked away from the anvil
    /// gets what they actually struck — the job still happens, just badly.
    fn expire_heats(&mut self) {
        if self.open_heats.is_empty() {
            return;
        }
        let now = now_ms();
        let stale: Vec<String> = self
            .open_heats
            .iter()
            .filter(|(_, h)| now.saturating_sub(h.opened_at) as i64 > h.heat.window_ms(&self.balance))
            .map(|(id, _)| id.clone())
            .collect();
        for id in stale {
            self.grade_heat(&id);
        }
    }

    /// Mirror each fresh diver's persistent Meld skill levels into the world, so the
    /// field-station gates never have to ask Postgres mid-tick.
    async fn flush_skill_loads(&mut self) {
        let loads: Vec<String> = std::mem::take(&mut self.pending_skill_load);
        for pid in loads {
            let Ok(uid) = Uuid::parse_str(&pid) else { continue };
            let Ok(skills) = self.db.get_skills(uid).await else { continue };
            let per = self.balance.meld.xp_per_level;
            let levels: HashMap<String, i32> = skills
                .into_iter()
                .map(|(kind, xp)| (kind, meld_balance::meld_skill_level(xp, per)))
                .collect();
            if let Some(s) = self.sessions.get_mut(&pid) {
                s.forging_level = levels.get("forging").copied();
            }
            if let Some(w) = self.world_of_mut(&pid) {
                w.skill_levels.insert(pid, levels);
            }
        }
    }

    /// AD-4: the hunts this account has taken, so a kill can be credited on the tick it
    /// happens rather than at a DB round-trip. Read on connect and again at each dive,
    /// because a hunt is taken over HTTP, which the loop never hears.
    async fn load_hunt_board(&mut self, pid: &str) {
        let Ok(uid) = Uuid::parse_str(pid) else { return };
        let Ok(rows) = self.db.get_hunts(uid).await else { return };
        let board: HashMap<String, (i32, bool)> = rows
            .into_iter()
            .filter(|r| r.accepted || r.claimed)
            .map(|r| (r.hunt_key, (r.progress, r.claimed)))
            .collect();
        let targets = quarry_targets(&board);
        if let Some(s) = self.sessions.get_mut(pid) {
            s.hunts = Some(board);
        }
        if let Some(w) = self.world_of_mut(pid) {
            w.quarry.insert(pid.to_string(), targets);
        }
    }

    /// Read each pending player's standing bounty contracts and hand them to the world
    /// (AD-4). Only `active` rows travel: a felled or withdrawn contract has no mark.
    async fn flush_bounty_loads(&mut self) {
        let loads: Vec<String> = std::mem::take(&mut self.pending_bounty_load);
        for pid in loads {
            self.load_hunt_board(&pid).await;
            let Ok(uid) = Uuid::parse_str(&pid) else { continue };
            let Ok(rows) = self.db.list_bounties(uid).await else { continue };
            let specs: Vec<(String, meld_proto::bounties::BountySpec)> = rows
                .into_iter()
                .filter(|r| r.state == "active")
                .filter_map(|r| {
                    serde_json::from_str(&r.spec)
                        .ok()
                        .map(|spec| (r.bounty_id.to_string(), spec))
                })
                .collect();
            if let Some(w) = self.world_of_mut(&pid) {
                w.bounties.insert(pid, specs);
            }
        }
    }

    /// Do the Postgres half of the smith jobs the world queued this tick. The world
    /// already decided WHO may ask and WHERE they were standing; what is left is the
    /// same atomic Vault call the HTTP anvil makes — which is what keeps "ownership
    /// never moves" structural rather than a rule to remember: every call is scoped to
    /// the REQUESTER's own player id, so a station cannot touch anyone else's gear.
    async fn flush_smith_jobs(&mut self) {
        let jobs: Vec<SmithJob> = std::mem::take(&mut self.pending_smith);
        for job in jobs {
            let forge = self.balance.forge.clone();
            let Ok(requester) = Uuid::parse_str(&job.requester) else { continue };
            let gid = match Uuid::parse_str(&job.gear_id) {
                Ok(g) => g,
                // A brew names a recipe rather than a piece, so a missing gear id is only
                // an error for the smith's services.
                Err(_) if job.service == "brew" || job.service == "tonic" => Uuid::nil(),
                Err(_) => {
                    self.dispatch(vec![error(
                        &job.requester,
                        ErrorCode::ValidationError,
                        "Unknown gear.",
                        Some(job.client_seq),
                    )]);
                    continue;
                }
            };
            // A brew has no piece in it — a pot is not a gear row — so the cook is
            // resolved before anything reaches for the Vault's gear table.
            if job.service == "brew" {
                let outcome = self.cook(&job, requester).await;
                self.finish_job(job, outcome).await;
                continue;
            }
            // A tonic is poured for the whole party, so it names no piece either.
            if job.service == "tonic" {
                let outcome = self.pour_tonic(&job, requester).await;
                self.finish_job(job, outcome).await;
                continue;
            }
            let row = match self.db.get_gear_by_id(requester, gid).await {
                Ok(Some(r)) => r,
                // Not owned by the requester is the same answer as not existing: a
                // station is not a way to reach into someone else's Vault.
                _ => {
                    self.dispatch(vec![error(
                        &job.requester,
                        ErrorCode::NotFound,
                        "That is not yours to work on.",
                        Some(job.client_seq),
                    )]);
                    continue;
                }
            };
            let ins = meld_proto::enums::Insurance::from_wire(&row.insurance);
            let outcome: Result<String, String> = match job.service.as_str() {
                // A temporary EDGE. It is never a Vault write — the bonus lives in the
                // run and dies with the dive — so it cannot be a way to launder power
                // home, which is what makes it worth asking for on the way IN.
                "enhance" if job.smith_level < forge.enhance_min_forging_level => Err(format!(
                    "This smith is Forging {} - an edge wants {}.",
                    job.smith_level, forge.enhance_min_forging_level
                )),
                // An edge goes on what a hero is WEARING: there is nothing to sharpen
                // about a piece sitting in the Vault at home.
                "enhance" if row.equipped_hero_slot.is_none() => {
                    Err("Only a piece a hero is wearing can take an edge.".to_string())
                }
                "enhance" => {
                    let slot = row.equipped_hero_slot.unwrap_or(0);
                    let in_run = self
                        .world_of(&job.requester)
                        .is_some_and(|w| w.run.runs.iter().any(|r| r.player_id == job.requester));
                    if !in_run {
                        Err("An edge only lasts a dive - ask on the way in.".to_string())
                    } else {
                        let material = if job.material.is_empty() {
                            "dune_ingot".to_string()
                        } else {
                            job.material.clone()
                        };
                        let materials = [(material.clone(), forge.enhance_material_cost)];
                        match self
                            .db
                            .spend_for_service(requester, &materials, forge.enhance_chit_cost)
                            .await
                        {
                            Ok(true) => {
                                let amount = forge.enhance_bonus_base
                                    + (forge.enhance_bonus_per_quality as f64 * job.quality).floor()
                                        as i32;
                                let edge = match row.slot.as_str() {
                                    "main_hand" => Edge { atk: amount, ..Default::default() },
                                    "accessory" => Edge { spd: amount, ..Default::default() },
                                    _ => Edge { def: amount, ..Default::default() },
                                };
                                if let Some(w) = self.world_of_mut(&job.requester) {
                                    let v = w.edges.entry(job.requester.clone()).or_default();
                                    while v.len() <= slot as usize {
                                        v.push(Edge::default());
                                    }
                                    let cur = &mut v[slot as usize];
                                    cur.atk += edge.atk;
                                    cur.def += edge.def;
                                    cur.spd += edge.spd;
                                }
                                Ok(format!(
                                    "put a +{amount} edge on {} for the rest of the dive ({:.0}% heat)",
                                    row.name,
                                    job.quality * 100.0
                                ))
                            }
                            Ok(false) => Err(format!(
                                "An edge needs {} {material} and {} chits.",
                                forge.enhance_material_cost, forge.enhance_chit_cost
                            )),
                            Err(_) => Err("The forge went cold.".to_string()),
                        }
                    }
                }
                "reroll" if job.smith_level < forge.reroll_min_forging_level => Err(format!(
                    "This smith is Forging {} - a reroll wants {}.",
                    job.smith_level, forge.reroll_min_forging_level
                )),
                "reroll" if ins == Some(meld_proto::enums::Insurance::Ephemeral) => Err(
                    "Ephemeral gear burns when you reach the city - a reroll would burn with it."
                        .to_string(),
                ),
                "reroll" => {
                    let class_key = if row.class_key.is_empty() {
                        "explorer".to_string()
                    } else {
                        row.class_key.clone()
                    };
                    // The HEAT decides the pool: a flawless run reaches the epic
                    // affixes, the same reach a trophy catalyst buys — paid in skill
                    // instead of monster parts.
                    let rarity = self.balance.tempo.rarity_for(job.quality);
                    let rolled = meld_world::reroll_affixes_at(
                        &self.balance,
                        row.tier,
                        &class_key,
                        &row.slot,
                        "forest",
                        rarity,
                        now_ms() ^ hash_str(&job.gear_id),
                    );
                    let need = forge.reroll_materials(row.tier);
                    let materials = [(job.material.clone(), need)];
                    match self
                        .db
                        .reroll_gear_affixes(
                            requester,
                            gid,
                            &materials,
                            forge.reroll_chit_cost,
                            &meld_proto::affixes::to_json(&rolled),
                        )
                        .await
                    {
                        Ok(true) => Ok(format!(
                            "re-drew {} ({rarity}, {:.0}% heat) for {} {} and {}c",
                            row.name,
                            job.quality * 100.0,
                            need,
                            job.material,
                            forge.reroll_chit_cost
                        )),
                        Ok(false) => Err(format!(
                            "A reroll on a tier {} piece needs {} {} and {} chits.",
                            row.tier, need, job.material, forge.reroll_chit_cost
                        )),
                        Err(_) => Err("The forge went cold.".to_string()),
                    }
                }
                _ if ins != Some(meld_proto::enums::Insurance::Insured) => Err(
                    "Only insured gear wears down - there is nothing here to repair."
                        .to_string(),
                ),
                _ => {
                    // A missed heat still mends something (its floor) — a bad job, not a
                    // robbery — and a clean one gives the smith's full reach back.
                    let full = forge.repair_points(job.smith_level) as f64;
                    let points =
                        ((full * self.balance.tempo.repair_fraction(job.quality)).floor() as i32)
                            .max(1);
                    match self
                        .db
                        .repair_gear(requester, gid, points, forge.repair_chit_cost_per_point)
                        .await
                    {
                        Ok(0) => Err("Nothing to repair, or not enough chits.".to_string()),
                        Ok(restored) => Ok(format!(
                            "mended {} +{restored} ({:.0}% heat) for {}c",
                            row.name,
                            job.quality * 100.0,
                            restored as i64 * forge.repair_chit_cost_per_point
                        )),
                        Err(_) => Err("The forge went cold.".to_string()),
                    }
                }
            };
            self.finish_job(job, outcome).await;
        }
    }

    /// Bill the station and tell the requester. A station only pays for work that
    /// happened, and the XP goes to the OWNER whose bench it is — a field station is a
    /// service its owner provides, which is the whole reason to raise one for a party.
    async fn finish_job(&mut self, job: SmithJob, outcome: Result<String, String>) {
        let uses_left = match &outcome {
            Ok(_) => {
                // The city anvil has no station to wear out (`station_id` empty).
                let left = self
                    .world_of_mut(&job.owner)
                    .filter(|_| !job.station_id.is_empty())
                    .and_then(|w| w.arena.spend_station_use(&job.station_id))
                    .unwrap_or(0);
                let skill = if job.kind == "alembic" { "alchemy" } else { "forging" };
                let _ = self.db_writes.send(DbWrite::SkillXp(
                    job.owner.clone(),
                    skill.to_string(),
                    self.balance.forge.forge_xp_per_craft,
                ));
                left
            }
            Err(_) => self
                .world_of(&job.owner)
                .and_then(|w| {
                    w.arena
                        .stations
                        .iter()
                        .find(|s| s.entity_id == job.station_id)
                        .map(|s| s.uses_left)
                })
                .unwrap_or(0),
        };
        let (ok, message) = match outcome {
            Ok(m) => (true, m),
            Err(m) => (false, m),
        };
        let result = wr::SmithResult {
            player_id: job.requester.clone(),
            entity_id: job.station_id.clone(),
            gear_id: job.gear_id.clone(),
            service: job.service.clone(),
            ok,
            message,
            uses_left,
            quality: job.quality,
        };
        self.dispatch(vec![out_msg(&job.requester, &result)]);
    }

    /// A tonic at a Keeper's alembic: the still's answer to the forge's edge, poured
    /// across the requester's WHOLE party instead of onto one piece. Like the edge it is
    /// never a Vault write — it lasts the dive and dies with it.
    async fn pour_tonic(&mut self, job: &SmithJob, requester: Uuid) -> Result<String, String> {
        let f = self.balance.forge.clone();
        let in_run = self
            .world_of(&job.requester)
            .is_some_and(|w| w.run.runs.iter().any(|r| r.player_id == job.requester));
        if !in_run {
            return Err("A tonic only lasts a dive - ask on the way in.".to_string());
        }
        let material = if job.material.is_empty() {
            "bloom_herb".to_string()
        } else {
            job.material.clone()
        };
        let materials = [(material.clone(), f.tonic_material_cost)];
        match self.db.spend_for_service(requester, &materials, f.tonic_chit_cost).await {
            Ok(true) => {
                let (atk, def, regen) = (
                    f.tonic_amount(f.tonic_atk, job.quality),
                    f.tonic_amount(f.tonic_def, job.quality),
                    f.tonic_amount(f.tonic_regen, job.quality),
                );
                let size = self.balance.battle.party_size_per_player;
                if let Some(w) = self.world_of_mut(&job.requester) {
                    let v = w.edges.entry(job.requester.clone()).or_default();
                    while v.len() < size {
                        v.push(Edge::default());
                    }
                    for e in v.iter_mut() {
                        e.atk += atk;
                        e.def += def;
                        e.regen += regen;
                    }
                }
                Ok(format!(
                    "poured a tonic for the party: +{atk} atk, +{def} def, +{regen} regen for the rest of the dive ({:.0}% cook)",
                    job.quality * 100.0
                ))
            }
            Ok(false) => Err(format!(
                "A tonic needs {} {material} and {} chits.",
                f.tonic_material_cost, f.tonic_chit_cost
            )),
            Err(_) => Err("The pot cracked.".to_string()),
        }
    }

    /// A brew at a Keeper's alembic: the same cook the Apothecary's recipes run over
    /// HTTP, except the COOK is graded — a good one feeds more people from the same
    /// reagents (`[tempo] cook_bonus_doses`). The reagents and the doses are the
    /// requester's; the Keeper's level is what gates the pot and takes the XP.
    async fn cook(&mut self, job: &SmithJob, requester: Uuid) -> Result<String, String> {
        let Some(r) = meld_proto::consumables::recipe(&job.recipe) else {
            return Err("No such recipe.".to_string());
        };
        if r.skill != "alchemy" {
            return Err(format!("{} is smith's work, not a brew.", r.name));
        }
        if job.smith_level < r.min_level {
            return Err(format!(
                "This Keeper is {} {} - {} wants {}.",
                r.skill, job.smith_level, r.name, r.min_level
            ));
        }
        let bonus = self.balance.tempo.bonus_doses(job.quality);
        let qty = r.output_qty + bonus;
        let inputs: Vec<(String, i32)> = r
            .inputs
            .iter()
            .map(|(k, q)| ((*k).to_string(), *q))
            .collect();
        // XP goes to the Keeper, not the pot's owner, so it is credited by `finish_job`
        // rather than here.
        match self.db.craft(requester, &inputs, (r.output, qty), r.skill, 0).await {
            Ok(true) => Ok(format!(
                "brewed {qty}x {} ({:.0}% cook{})",
                r.name,
                job.quality * 100.0,
                if bonus > 0 { format!(", +{bonus} dose") } else { String::new() }
            )),
            Ok(false) => Err(format!(
                "{} wants {}.",
                r.name,
                inputs
                    .iter()
                    .map(|(k, q)| format!("{q} {k}"))
                    .collect::<Vec<_>>()
                    .join(" + ")
            )),
            Err(_) => Err("The pot cracked.".to_string()),
        }
    }

    /// Load persistent hero names + formation from Postgres for freshly-connected
    /// players.
    async fn flush_hero_loads(&mut self) {
        let loads: Vec<String> = std::mem::take(&mut self.pending_hero_load);
        for pid in loads {
            if let Ok(uid) = Uuid::parse_str(&pid) {
                if let Ok(names) = self.db.get_hero_names(uid).await {
                    if !names.is_empty() {
                        if let Some(s) = self.sessions.get_mut(&pid) {
                            s.hero_names = Some(names);
                        }
                    }
                }
                if let Ok(rows) = self.db.get_hero_rows(uid).await {
                    if !rows.is_empty() {
                        if let Some(s) = self.sessions.get_mut(&pid) {
                            s.hero_rows = Some(rows);
                        }
                    }
                }
                if let Ok(dived) = self.db.get_has_dived(uid).await {
                    if let Some(s) = self.sessions.get_mut(&pid) {
                        s.has_dived = dived;
                    }
                }
                // Onboarding: has this account already dismissed the town welcome
                // tour / first-dive briefing? Loaded here (never on the immediate
                // `Connected` message, which fires before this async load could
                // possibly have landed) and sent back below alongside the unlocks
                // sync, so the client never has to guess whether the load is done.
                let mut onboarding_status = None;
                if let (Ok(town), Ok(run)) = (
                    self.db.get_tutorial_town_seen(uid).await,
                    self.db.get_tutorial_run_seen(uid).await,
                ) {
                    if let Some(s) = self.sessions.get_mut(&pid) {
                        s.tutorial_town_seen = town;
                        s.tutorial_run_seen = run;
                    }
                    onboarding_status = Some(wo::Status { town_seen: town, run_seen: run });
                }
                if let Some(status) = onboarding_status {
                    self.dispatch(vec![out_msg(&pid, &status)]);
                }
                // PG-2: which departure hubs this account has earned by standing on them.
                if let Ok(deepest) = self.db.deepest_distance_ever(uid).await {
                    if let Some(s) = self.sessions.get_mut(&pid) {
                        s.deepest_ever = deepest;
                    }
                }
                // CL-1: what this account owns. Sent straight back with
                // `banner: false` so the party builder can grey the rows it
                // cannot field without four banners firing at login.
                if let Ok(owned) = self.db.get_unlocks(uid).await {
                    // `deepest_ever` was loaded just above, so the inventory carries the
                    // hub bar in the same message the party builder already reads.
                    let deepest =
                        self.sessions.get(&pid).map(|s| s.deepest_ever).unwrap_or(0);
                    let inventory = unlock_inventory(&owned, &[], false, deepest);
                    if let Some(s) = self.sessions.get_mut(&pid) {
                        s.unlocks = Some(owned);
                    }
                    self.dispatch(vec![out_msg(&pid, &inventory)]);
                }
                self.load_hunt_board(&pid).await;
            }
        }
    }

}

impl WorldActor {
    /// Harvest the named resource node the avatar is standing next to: bank its
    /// material into the backpack and queue its Meld-skill XP. The node vanishes
    /// from the next snapshot (server-authoritative — client just renders).
    /// Begin working a resource node (MS-2). This opens a **channel** rather than
    /// completing a gather: `advance_harvests` hands over one unit per tick while the
    /// player stays put and the node holds out.
    /// The temporary edge a smith put on this hero's kit this run, if any.
    fn edge_for(&self, player_id: &str, slot: usize) -> Option<&Edge> {
        self.edges.get(player_id).and_then(|v| v.get(slot))
    }

    /// Raise a field station where the player stands (MS-1). The ore comes out of the
    /// RUN backpack, so a field smith has to have gathered for it, and the Forging gate
    /// is checked against the builder's persistent Meld level — the profession is the
    /// skill, not the class (see `proposals/crafting-and-professions.md`).
    fn handle_build_station(
        &mut self,
        player_id: &str,
        raw: RawEnvelope,
    ) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        let seq = raw.seq;
        let reject = |code: ErrorCode, msg: &str| {
            (vec![error(player_id, code, msg, Some(seq))], Vec::new())
        };
        let req: wr::BuildStation = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => return reject(ErrorCode::ValidationError, "bad build_station"),
        };
        // Two benches, one idea: a smith's forge is built from ORE and gated on Forging,
        // a Keeper's alembic from REAGENTS and gated on Alchemy.
        let forge = self.balance.forge.clone();
        let (skill, class, what) = match req.kind.as_str() {
            "smith" => (
                "forging",
                meld_proto::materials::MaterialClass::Ore,
                ("A field forge", forge.station_min_forging_level, "ore"),
            ),
            "alembic" => (
                "alchemy",
                meld_proto::materials::MaterialClass::Reagent,
                ("A field still", forge.station_min_alchemy_level, "reagent"),
            ),
            _ => return reject(ErrorCode::ValidationError, "No such station."),
        };
        let (label, min_level, stock_word) = what;
        if self.battle_of_player(player_id).is_some() {
            return reject(ErrorCode::InvalidState, "Resolve the battle first.");
        }
        // And somebody in the party has to be able to BUILD it. A forge is a
        // Smithwright's bench and a still is a Keeper's; the skill gate below is about how
        // good the work is, not about who may set one up. Without this the menu offered
        // "Set up a smith station" to a party with no smith in it.
        let builder = match req.kind.as_str() {
            "smith" => CharacterClass::Smithwright,
            _ => CharacterClass::Keeper,
        };
        let has_builder = self
            .party_classes
            .get(player_id)
            .is_some_and(|comp| comp.contains(&builder));
        if !has_builder {
            return reject(
                ErrorCode::InvalidState,
                &format!("{label} needs a {} in the party.", class_label(builder)),
            );
        }
        let level = self.skill_levels.get(player_id).and_then(|m| m.get(skill)).copied();
        // No level loaded yet is not a pass: a station is a service, and the whole
        // point is that the smith's own skill is what the work is done at.
        if level.unwrap_or(0) < min_level {
            return reject(
                ErrorCode::InvalidState,
                &format!(
                    "{label} takes {} level {min_level}.",
                    meld_proto::affixes::pretty_class(skill)
                ),
            );
        }
        // Built from ore you are carrying — the deepest stack first, so a smith who
        // hauled good ore out does not have it spent last.
        // A Smithwright in the party raises benches cheaper and quicker (its overworld
        // perk); the discount can never take the cost below one unit of stock.
        let perks = self.perks_for(player_id);
        let need = (forge.station_ore_cost - perks.smithwright_stock_discount).max(1);
        // One duration, used for BOTH the completion time and the bar the client draws —
        // announcing the unperked length would put the progress bar out of step with the
        // bench actually arriving.
        let setup_ms = (((forge.station_setup_ms as f64) * perks.smithwright_setup_mult).round()
            as u64)
            .max(1);
        let Some(run) = self.run.runs.iter_mut().find(|r| r.player_id == player_id) else {
            return reject(ErrorCode::InvalidState, "Not in a run.");
        };
        // Summed ACROSS stacks, deepest tier first: a harvest banks one unit per tick as
        // its own stack, so a smith who gathered ore in the field never has one stack
        // holding the whole cost — this refused every bench built from freshly-dug ore and
        // said "takes 3 ore" to somebody carrying five.
        let mut have: HashMap<String, (i32, i32)> = HashMap::new();
        for item in run
            .backpack
            .iter()
            .filter(|i| i.quantity > 0 && meld_proto::materials::is_class(&i.item_kind, class))
        {
            let tier =
                meld_proto::materials::material(&item.item_kind).map(|m| m.tier).unwrap_or(0);
            have.entry(item.item_kind.clone()).or_insert((0, tier)).0 += item.quantity;
        }
        let Some(picked) = have
            .into_iter()
            .filter(|(_, (n, _))| *n >= need)
            .max_by_key(|(_, (_, tier))| *tier)
            .map(|(k, _)| k)
        else {
            return reject(
                ErrorCode::InvalidState,
                &format!("{label} takes {need} of one {stock_word} you are carrying."),
            );
        };
        let ore_kind = picked;
        let radius = forge.station_radius;
        // Refuse before charging anyone: a spot that is already taken, or a channel
        // already running, must not cost stock.
        if self.station_here(player_id, radius) {
            return reject(ErrorCode::InvalidState, "There is already a bench here.");
        }
        if self.extraction.contains_key(player_id)
            || self.harvest.contains_key(player_id)
            || self.building.contains_key(player_id)
        {
            return reject(ErrorCode::InvalidState, "Already channeling.");
        }
        let run = self
            .run
            .runs
            .iter_mut()
            .find(|r| r.player_id == player_id)
            .expect("checked above");
        spend_material(run, class, need);
        // The stock goes in NOW and the bench arrives when the channel completes — an
        // interrupted setup costs you the materials, which is what makes choosing the
        // moment (and the ground) a real decision.
        let now = now_ms();
        self.building.insert(
            player_id.to_string(),
            Building {
                completes_at: now + setup_ms,
                kind: req.kind.clone(),
                tearing_down: None,
                stock: ore_kind.clone(),
            },
        );
        self.mark_channeling(player_id);
        let update = wr::BackpackUpdate {
            changes: vec![wr::BackpackChange {
                item: ItemStack {
                    item_id: Uuid::now_v7().to_string(),
                    item_kind: ore_kind.clone(),
                    quantity: need,
                    insurance: None,
                },
                delta: "removed".to_string(),
                cause: "station".to_string(),
            }],
            chits_delta: 0,
            gear_added: Vec::new(),
        };
        let mut out = vec![out_msg(player_id, &update)];
        out.extend(self.announce_channel(
            player_id,
            &format!("build:{}", req.kind),
            now + setup_ms,
            setup_ms,
            Some(seq),
        ));
        (out, Vec::new())
    }

    /// Raise a `Structure` where the player stands (CANON D21/§W3, `BD-2`).
    ///
    /// One handler for every function, because there is one primitive: the `function` key
    /// picks the cost and the HP out of `[building]` and the rules out of the registry,
    /// and nothing else about the flow branches. That is the discipline D21 mandates — the
    /// moment this grows a `match` on function for anything but its numbers, it is broken.
    fn handle_build_structure(&mut self, player_id: &str, raw: RawEnvelope) -> Vec<Outgoing> {
        let seq = raw.seq;
        let reject = |code: ErrorCode, msg: &str| vec![error(player_id, code, msg, Some(seq))];
        let req: wr::BuildStructure = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => return reject(ErrorCode::ValidationError, "bad build_structure"),
        };
        if self.battle_of_player(player_id).is_some() {
            return reject(ErrorCode::InvalidState, "Resolve the battle first.");
        }
        if self.location.contains_key(player_id) {
            return reject(ErrorCode::InvalidState, "Not down here.");
        }
        let balance = self.balance.clone();
        let tick = self.tick_count;
        let Some(run) = self.run.runs.iter_mut().find(|r| r.player_id == player_id) else {
            return reject(ErrorCode::InvalidState, "Not in a run.");
        };
        // Everything that DECIDES anything lives in `crate::building` — validated placement
        // before the stock is spent, the material read off the registry, the cost summed
        // across stacks. This handler is left with what is genuinely about the wire.
        match crate::building::raise_at(
            &mut self.arena,
            run,
            &balance,
            &req.function,
            player_id,
            tick,
            req.at,
            req.yaw,
        ) {
            Err(why) => reject(ErrorCode::InvalidState, &why),
            Ok(charged) => vec![out_msg(
                player_id,
                &wr::BackpackUpdate {
                    changes: vec![wr::BackpackChange {
                        item: ItemStack {
                            item_id: Uuid::now_v7().to_string(),
                            item_kind: charged.kind,
                            quantity: charged.qty,
                            insurance: None,
                        },
                        delta: "removed".to_string(),
                        cause: "build".to_string(),
                    }],
                    chits_delta: 0,
                    gear_added: Vec::new(),
                },
            )],
        }
    }

    fn handle_repair_structure(&mut self, player_id: &str, raw: RawEnvelope) -> Vec<Outgoing> {
        let seq = raw.seq;
        let reject = |code: ErrorCode, msg: &str| vec![error(player_id, code, msg, Some(seq))];
        let req: wr::RepairStructure = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => return reject(ErrorCode::ValidationError, "bad repair_structure"),
        };
        if self.battle_of_player(player_id).is_some() {
            return reject(ErrorCode::InvalidState, "Resolve the battle first.");
        }
        let balance = self.balance.clone();
        let Some(run) = self.run.runs.iter_mut().find(|r| r.player_id == player_id) else {
            return reject(ErrorCode::InvalidState, "Not in a run.");
        };
        match crate::building::mend(&mut self.arena, run, &balance, &req.entity_id, player_id) {
            Err(why) => reject(ErrorCode::InvalidState, &why),
            Ok(charged) => vec![out_msg(
                player_id,
                &wr::BackpackUpdate {
                    changes: vec![wr::BackpackChange {
                        item: ItemStack {
                            item_id: Uuid::now_v7().to_string(),
                            item_kind: charged.kind,
                            quantity: charged.qty,
                            insurance: None,
                        },
                        delta: "removed".to_string(),
                        cause: "repair".to_string(),
                    }],
                    chits_delta: 0,
                    gear_added: Vec::new(),
                },
            )],
        }
    }

    /// Pack a structure you own back down, for part of its materials.
    fn handle_demolish_structure(&mut self, player_id: &str, raw: RawEnvelope) -> Vec<Outgoing> {
        let seq = raw.seq;
        let reject = |code: ErrorCode, msg: &str| vec![error(player_id, code, msg, Some(seq))];
        let req: wr::DemolishStructure = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => return reject(ErrorCode::ValidationError, "bad demolish_structure"),
        };
        if self.battle_of_player(player_id).is_some() {
            return reject(ErrorCode::InvalidState, "Resolve the battle first.");
        }
        let balance = self.balance.clone();
        let Some(run) = self.run.runs.iter_mut().find(|r| r.player_id == player_id) else {
            return reject(ErrorCode::InvalidState, "Not in a run.");
        };
        match crate::building::pack_down(
            &mut self.arena,
            run,
            &balance,
            &req.entity_id,
            player_id,
        ) {
            Err(why) => reject(ErrorCode::InvalidState, &why),
            // A refund of nothing is not worth a message about your bag.
            Ok(charged) if charged.qty <= 0 => Vec::new(),
            Ok(charged) => vec![out_msg(
                player_id,
                &wr::BackpackUpdate {
                    changes: vec![wr::BackpackChange {
                        item: ItemStack {
                            item_id: Uuid::now_v7().to_string(),
                            item_kind: charged.kind,
                            quantity: charged.qty,
                            insurance: None,
                        },
                        delta: "added".to_string(),
                        cause: "demolish".to_string(),
                    }],
                    chits_delta: 0,
                    gear_added: Vec::new(),
                },
            )],
        }
    }

    /// How many OTHER pairs of the right hands are in the party. A Smithwright helps at a
    /// forge and a Keeper at a still; anyone else is standing around holding a lamp. The
    /// requester's own party is what counts, since that is who is actually there.
    fn crew_for(&self, kind: &str) -> i32 {
        let want = if kind == "alembic" {
            CharacterClass::Keeper
        } else {
            CharacterClass::Smithwright
        };
        let hands = self
            .party_classes
            .values()
            .flatten()
            .filter(|c| **c == want)
            .count() as i32;
        // The first pair of hands IS the crafter — their own level is already the bar's
        // other input — so only the rest are a crew. Four Smithwrights is three extra
        // pairs of hands, which is exactly `extra_hands_max`.
        (hands - 1).max(0)
    }

    /// Is there a live bench within reach of where this player stands?
    fn station_here(&self, player_id: &str, radius: f64) -> bool {
        let Some(site) = self.bench_site(player_id) else { return false };
        self.arena.stations.iter().any(|s| !s.spent() && site.holds(s, radius))
    }

    /// Show an overworld avatar as channeling. Not one in a delve: its avatar is parked at
    /// the door as `in_dungeon`, which is what keeps it out of the world, and a delve
    /// channel is broken by `dungeon_move` rather than read off the avatar.
    fn mark_channeling(&mut self, player_id: &str) {
        if self.dungeon_of(player_id).is_some() {
            return;
        }
        if let Some(a) = self.arena.avatar_mut(player_id) {
            a.state = "channeling".to_string();
        }
    }

    /// Where a bench this player raised would stand (`CL-4`): on the delve floor they are
    /// on, in its cells, or at their avatar in the open. One answer for raising a bench,
    /// working at one, packing it up and standing in an alembic's field, so a bench in a
    /// delve and one in the world are reached by the same rule.
    fn bench_site(&self, player_id: &str) -> Option<BenchSite> {
        match self.dungeon_of(player_id) {
            Some((key, floor)) => {
                let pos = self.dungeons.get(&key)?.occupant(player_id)?.pos;
                Some(BenchSite { pos, elevation: 0, delve: Some((key, floor)) })
            }
            None => {
                let a = self.arena.avatar(player_id)?;
                Some(BenchSite { pos: a.position, elevation: a.elevation, delve: None })
            }
        }
    }

    fn bench_at(&self, player_id: &str, entity_id: &str, radius: f64) -> Option<&meld_world::Station> {
        let site = self.bench_site(player_id)?;
        self.arena.stations.iter().find(|s| s.entity_id == entity_id && !s.spent() && site.holds(s, radius))
    }

    /// The benches left on a delve's floors go with it (`CL-4`): nobody can reach them again.
    fn close_delve_benches(&mut self, key: u64) {
        self.arena.stations.retain(|s| s.delve.map(|(k, _)| k) != Some(key));
    }

    /// Tell the instance a channel opened. Every channel in the game says the same thing
    /// the same way, so the client's one progress bar covers all of them.
    fn announce_channel(
        &self,
        player_id: &str,
        method: &str,
        completes_at: u64,
        fill_ms: u64,
        client_seq: Option<u32>,
    ) -> Vec<Outgoing> {
        self.run
            .runs
            .iter()
            .map(|r| r.player_id.clone())
            .collect::<Vec<_>>()
            .iter()
            .map(|pid| {
                out_msg(
                    pid,
                    &wr::ChannelStarted {
                        client_seq: if pid == player_id { client_seq } else { None },
                        player_id: player_id.to_string(),
                        method: method.to_string(),
                        completes_at,
                        fill_ms,
                    },
                )
            })
            .collect()
    }

    /// Pack up a bench you are standing at: its own channel, and it hands part of the
    /// stock back. Anyone may work at a station, but only its OWNER may take it down.
    fn handle_teardown_station(
        &mut self,
        player_id: &str,
        raw: RawEnvelope,
    ) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        let seq = raw.seq;
        let reject = |code: ErrorCode, msg: &str| {
            (vec![error(player_id, code, msg, Some(seq))], Vec::new())
        };
        let req: wr::TeardownStation = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => return reject(ErrorCode::ValidationError, "bad teardown_station"),
        };
        if self.battle_of_player(player_id).is_some() {
            return reject(ErrorCode::InvalidState, "Resolve the battle first.");
        }
        if self.extraction.contains_key(player_id)
            || self.harvest.contains_key(player_id)
            || self.building.contains_key(player_id)
        {
            return reject(ErrorCode::InvalidState, "Already channeling.");
        }
        let radius = self.balance.forge.station_radius;
        let Some(station) = self.bench_at(player_id, &req.entity_id, radius) else {
            return reject(ErrorCode::OutOfRange, "No bench in reach.");
        };
        if station.owner_player_id != player_id {
            return reject(ErrorCode::InvalidState, "That bench is not yours to move.");
        }
        let kind = station.kind.clone();
        let now = now_ms();
        let ms = self.balance.forge.station_teardown_ms;
        self.building.insert(
            player_id.to_string(),
            Building {
                completes_at: now + ms,
                kind: kind.clone(),
                tearing_down: Some(req.entity_id.clone()),
                stock: String::new(),
            },
        );
        self.mark_channeling(player_id);
        (
            self.announce_channel(player_id, &format!("pack:{kind}"), now + ms, ms, Some(seq)),
            Vec::new(),
        )
    }

    /// Finish any setup/teardown channel whose time is up: the bench appears, or comes
    /// apart and hands back what `station_teardown_refund` says.
    fn advance_building(&mut self) -> Vec<Outgoing> {
        let now = now_ms();
        let due: Vec<String> = self
            .building
            .iter()
            .filter(|(_, b)| b.completes_at <= now)
            .map(|(pid, _)| pid.clone())
            .collect();
        let mut out = Vec::new();
        for pid in due {
            let Some(b) = self.building.remove(&pid) else { continue };
            if let Some(a) = self.arena.avatar_mut(&pid) {
                if a.state == "channeling" {
                    a.state = "active".to_string();
                }
            }
            let forge = self.balance.forge.clone();
            let perks = self.perks_for(&pid);
            match &b.tearing_down {
                None => {
                    let site = self.bench_site(&pid);
                    if site
                        .and_then(|site| {
                            self.arena.place_station_at(
                                &pid,
                                &b.kind,
                                forge.station_uses + perks.smithwright_bench_uses,
                                forge.station_radius,
                                &b.stock,
                                site.pos,
                                site.elevation,
                                site.delve,
                            )
                        })
                        .is_none()
                    {
                        // Someone else raised one here while this was going up. The stock
                        // is already gone, so say so rather than swallowing it.
                        out.push(error(
                            &pid,
                            ErrorCode::InvalidState,
                            "Someone raised a bench here first.",
                            None,
                        ));
                    }
                }
                Some(id) => {
                    // Only a bench with work left in it is worth salvaging, and it hands
                    // back the same stock it was built from.
                    let salvage = self
                        .arena
                        .remove_station(id)
                        .filter(|(left, _)| *left > 0)
                        // A Smithwright deep enough packs a bench up WHOLE: it gets back
                        // everything the bench was built from, not the salvage everyone
                        // else settles for.
                        .map(|(_, stock)| {
                            let refund = if perks.smithwright_pack_full {
                                (forge.station_ore_cost - perks.smithwright_stock_discount).max(1)
                            } else {
                                forge.station_teardown_refund.max(0)
                            };
                            (refund, stock)
                        });
                    if let Some((refund, kind)) = salvage.filter(|(r, _)| *r > 0) {
                        let kind = kind.as_str();
                        if let Some(run) = self.run.runs.iter_mut().find(|r| r.player_id == pid) {
                            match run.backpack.iter_mut().find(|i| i.item_kind == kind) {
                                Some(slot) => slot.quantity += refund,
                                None => run.backpack.push(ItemStack {
                                    item_id: Uuid::now_v7().to_string(),
                                    item_kind: kind.to_string(),
                                    quantity: refund,
                                    insurance: None,
                                }),
                            }
                        }
                        out.push(out_msg(
                            &pid,
                            &wr::BackpackUpdate {
                                changes: vec![wr::BackpackChange {
                                    item: ItemStack {
                                        item_id: Uuid::now_v7().to_string(),
                                        item_kind: kind.to_string(),
                                        quantity: refund,
                                        insurance: None,
                                    },
                                    delta: "added".to_string(),
                                    cause: "station".to_string(),
                                }],
                                chits_delta: 0,
                                gear_added: Vec::new(),
                            },
                        ));
                    }
                }
            }
        }
        out
    }

    /// End a setup/teardown channel early. An interrupted SETUP keeps the stock spent —
    /// the materials went into the ground — which is what makes where and when you build
    /// a real choice rather than a free action.
    fn end_building(&mut self, player_id: &str, reason: &str) -> Vec<Outgoing> {
        if self.building.remove(player_id).is_none() {
            return Vec::new();
        }
        if let Some(a) = self.arena.avatar_mut(player_id) {
            if a.state == "channeling" {
                a.state = "active".to_string();
            }
        }
        self.run
            .runs
            .iter()
            .map(|r| r.player_id.clone())
            .collect::<Vec<_>>()
            .iter()
            .map(|pid| {
                out_msg(
                    pid,
                    &wr::ChannelInterrupted {
                        player_id: player_id.to_string(),
                        reason: reason.to_string(),
                    },
                )
            })
            .collect()
    }

    /// Ask the smith whose station this is to work a piece of the REQUESTER's gear.
    /// Everything that decides whether it can happen is here (who is standing where,
    /// whether the station has jobs left); the DB half runs off the tick in
    /// `flush_smith_jobs`, because the loop must not park on Postgres.
    fn handle_smith_request(
        &mut self,
        player_id: &str,
        raw: RawEnvelope,
    ) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        let seq = raw.seq;
        let reject = |code: ErrorCode, msg: &str| {
            (vec![error(player_id, code, msg, Some(seq))], Vec::new())
        };
        let req: wr::SmithRequest = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => return reject(ErrorCode::ValidationError, "bad smith_request"),
        };
        if !matches!(
            req.service.as_str(),
            "reroll" | "repair" | "enhance" | "brew" | "tonic"
        ) {
            return reject(ErrorCode::ValidationError, "No such service.");
        }
        if self.battle_of_player(player_id).is_some() {
            return reject(ErrorCode::InvalidState, "Resolve the battle first.");
        }
        let radius = self.balance.forge.station_radius;
        let Some(station) = self.bench_at(player_id, &req.entity_id, radius) else {
            return reject(ErrorCode::OutOfRange, "No bench in reach.");
        };
        let kind = station.kind.clone();
        let owner = station.owner_player_id.clone();
        // A forge cannot cook and a still cannot mend: the bench you are standing at is
        // what decides what may be asked of it.
        let (skill, allowed): (&str, &[&str]) = match kind.as_str() {
            "alembic" => ("alchemy", &["brew", "tonic"]),
            _ => ("forging", &["reroll", "repair", "enhance"]),
        };
        if !allowed.contains(&req.service.as_str()) {
            return reject(
                ErrorCode::ValidationError,
                &format!("A {kind} does not do that."),
            );
        }
        // The station OWNER's skill is the skill the job is done at — that is the whole
        // point of asking someone else's smith. An unloaded level counts as none.
        let smith_level =
            self.skill_levels.get(&owner).and_then(|m| m.get(skill)).copied().unwrap_or(0);
        // A crew makes the bar easier to hit, and a crew is a party of the RIGHT PEOPLE:
        // every other Smithwright at a forge, every other Keeper at a still. This is what
        // the profession classes buy — hands on the work, not a bigger number.
        let crew = self.crew_for(&kind);
        (
            Vec::new(),
            vec![WorldEffect::SmithJob(Box::new(SmithJob {
                requester: player_id.to_string(),
                owner,
                kind,
                smith_level,
                crew,
                station_id: req.entity_id.clone(),
                gear_id: req.gear_id.clone(),
                service: req.service.clone(),
                material: req.material.clone(),
                recipe: req.recipe.clone(),
                client_seq: seq,
                quality: 0.0,
            }))],
        )
    }

    /// CL-2 — a Psyker pins a creature where it stands. Every gate is server-side: the
    /// party must field a Psyker deep enough, the cooldown must have run out, the creature
    /// must be in reach and on the same terrace, and the party must not already be holding
    /// its limit. A refusal is silent (an empty reply): the client greys the affordance
    /// out from the same `run.perks` numbers, so a refusal here means a stale client
    /// rather than something a player needs told.
    fn handle_psyker_hold(&mut self, player_id: &str, raw: RawEnvelope) -> Vec<Outgoing> {
        let req: wr::PsykerHold = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => {
                return vec![error(player_id, ErrorCode::ValidationError, "bad hold", Some(raw.seq))]
            }
        };
        if self.battle_of_player(player_id).is_some() {
            return Vec::new();
        }
        let perks = self.perks_for(player_id);
        if perks.psyker_hold_targets == 0 || perks.psyker_hold_seconds <= 0.0 {
            return Vec::new();
        }
        let now = now_ms();
        let cooldown_ms = (perks.psyker_hold_cooldown * 1000.0) as u64;
        if let Some(last) = self.hold_last_ms.get(player_id) {
            if now.saturating_sub(*last) < cooldown_ms {
                return Vec::new();
            }
        }
        if self.dungeon_of(player_id).is_some() {
            if self.pin_delve_pack(player_id, &req.entity_id, &perks) {
                self.hold_last_ms.insert(player_id.to_string(), now);
            }
            return Vec::new();
        }
        // Already at the limit? Count what this player is still holding.
        let live = self.arena.monsters.iter().filter(|m| m.held_for > 0.0).count();
        if live >= perks.psyker_hold_targets as usize {
            return Vec::new();
        }
        let Some(a) = self.arena.avatar(player_id) else { return Vec::new() };
        let (apos, alevel) = (a.position, a.elevation);
        let reach = perks.psyker_hold_radius as f64;
        let seconds = perks.psyker_hold_seconds as f64;
        let Some(m) = self.arena.monsters.iter_mut().find(|m| {
            m.entity_id == req.entity_id
                && !m.defeated
                && !m.in_battle
                && m.elevation == alevel
                && apos.distance_to(&m.position) <= reach
        }) else {
            return Vec::new();
        };
        m.held_for = seconds;
        self.hold_last_ms.insert(player_id.to_string(), now);
        Vec::new()
    }

    /// The Psyker's pin on a delve floor (`CL-4`): the pack `entity_id` draws as
    /// (`dspawn-<pack>-<n>`) is held where it stands for the pin's length, if it is on this
    /// floor, in reach, and in sight — a Psyker does not pin what it cannot see. The limit on
    /// how many may be held at once counts this delve's pins.
    fn pin_delve_pack(&mut self, player_id: &str, entity_id: &str, perks: &wr::Perks) -> bool {
        let Some((key, floor)) = self.dungeon_of(player_id) else { return false };
        let Some(pack) = entity_id.strip_prefix("dspawn-").and_then(|rest| rest.rsplit_once('-')).map(|(id, _)| id)
        else {
            return false;
        };
        let now = self.tick_count;
        let ticks = (f64::from(perks.psyker_hold_seconds) * 1000.0 / self.balance.battle.tick_ms.max(1) as f64)
            .ceil() as u64;
        let reach = f64::from(perks.psyker_hold_radius);
        let Some(d) = self.dungeons.get_mut(&key) else { return false };
        let Some(me) = d.occupant(player_id).map(|o| o.pos) else { return false };
        let held = d.packs_pinned(now);
        let Some(body) = d.pack(pack).copied() else { return false };
        if held >= perks.psyker_hold_targets as usize
            || body.floor != floor
            || body.pos.distance_to(&me) > reach
            || !d.in_sight(floor, me, body.pos)
        {
            return false;
        }
        d.pin_pack(pack, now + ticks)
    }

    fn handle_harvest(
        &mut self,
        player_id: &str,
        raw: RawEnvelope,
    ) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        let req: wr::Harvest = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => {
                return (
                    vec![error(
                        player_id,
                        ErrorCode::ValidationError,
                        "bad harvest",
                        Some(raw.seq),
                    )],
                    Vec::new(),
                )
            }
        };
        if self.battle_of_player(player_id).is_some() {
            return (
                vec![error(
                    player_id,
                    ErrorCode::InvalidState,
                    "Resolve the battle first.",
                    Some(raw.seq),
                )],
                Vec::new(),
            );
        }
        // One channel at a time: a player mid-extraction is not also mining.
        if self.extraction.contains_key(player_id) || self.harvest.contains_key(player_id) {
            return (
                vec![error(
                    player_id,
                    ErrorCode::InvalidState,
                    "Already channeling.",
                    Some(raw.seq),
                )],
                Vec::new(),
            );
        }
        let in_dungeon = self.dungeon_of(player_id).is_some();
        let here = if in_dungeon {
            self.dungeon_node(player_id, &req.entity_id).map(|n| (n.kind.to_string(), n.remaining))
        } else {
            self.arena.can_harvest(player_id, &req.entity_id).map(|kind| {
                let node = self.arena.resources.iter().find(|n| n.entity_id == req.entity_id);
                (kind, node.map_or(1, |n| n.remaining))
            })
        };
        let Some((kind, units)) = here else {
            return (
                vec![error(
                    player_id,
                    ErrorCode::OutOfRange,
                    "Nothing to harvest here.",
                    Some(raw.seq),
                )],
                Vec::new(),
            );
        };
        let Some(tick_ms) = self.harvest_tick_ms(&kind) else {
            return (
                vec![error(
                    player_id,
                    ErrorCode::ValidationError,
                    "unknown resource",
                    Some(raw.seq),
                )],
                Vec::new(),
            );
        };
        let now = now_ms();
        // `completes_at` is when the node would run dry if nobody interrupted — the
        // horizon the client draws its bar against, not a promise.
        let remaining = units.max(0) as u64;
        self.harvest.insert(
            player_id.to_string(),
            Harvest {
                node_id: req.entity_id.clone(),
                next_at: now + tick_ms,
                tick_ms,
            },
        );
        // A party in a dungeon keeps its `in_dungeon` state: the overworld avatar is
        // parked, and ending a gather must not stand it back up.
        if let Some(a) = self.arena.avatar_mut(player_id).filter(|_| !in_dungeon) {
            a.state = "channeling".to_string();
        }
        let members: Vec<String> = self.run.runs.iter().map(|r| r.player_id.clone()).collect();
        let msgs: Vec<Outgoing> = members
            .iter()
            .map(|pid| {
                out_msg(
                    pid,
                    &wr::ChannelStarted {
                        client_seq: if pid == player_id { Some(raw.seq) } else { None },
                        player_id: player_id.to_string(),
                        method: format!("harvest:{kind}"),
                        completes_at: now + tick_ms * remaining,
                        fill_ms: tick_ms,
                    },
                )
            })
            .collect();
        (msgs, Vec::new())
    }

    /// Put the tool down on purpose (the "click away" gesture). Already-banked units
    /// stay banked; there is nothing to lose but the tick in flight.
    /// [E] while channeling stops whatever is running, so the cancel path covers a
    /// half-raised bench as well as a gather.
    fn handle_cancel_harvest(
        &mut self,
        player_id: &str,
        _raw: RawEnvelope,
    ) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        let mut out = self.end_harvest(player_id, "cancelled");
        out.extend(self.end_building(player_id, "cancelled"));
        (out, Vec::new())
    }

    /// Drink a potion in the field (out of combat) — the overworld half of the
    /// battle Item command. Before this, a wounded party had to FIND a fight before
    /// it could heal, which is exactly backwards: you died on the walk there.
    ///
    /// Server-authoritative in the way that matters for a client someone has edited:
    /// the request names only an item kind and a hero slot, and every number — the
    /// dose, the cap, whether the effect even applies — is computed here from the
    /// registry and balance. A hacked client can ask to drink what it doesn't have,
    /// or heal a hero that doesn't exist; it gets an error, not an effect.
    fn handle_use_item(
        &mut self,
        player_id: &str,
        raw: RawEnvelope,
    ) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        use meld_proto::consumables::{self as con, ConsumableEffect as E};
        let seq = raw.seq;
        let reject = |msg: &str| {
            (
                vec![error(player_id, ErrorCode::ValidationError, msg, Some(seq))],
                Vec::new(),
            )
        };
        let req: wr::UseItem = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => return reject("bad use_item"),
        };

        // In a fight the battle Item command is the one that works: it runs on the
        // actor's turn, spends the gauge, and is visible to everyone in the fight.
        let in_battle = self.parties_in_battle();
        let fighting = self
            .run
            .runs
            .iter()
            .any(|r| r.player_id == player_id && in_battle.contains(&r.party_id));
        if fighting {
            return reject("Use it on your turn.");
        }

        let Some(def) = con::consumable(&req.item_kind) else {
            return reject("Not a potion.");
        };
        let dose = self.balance.consumable.potency_mult(def.potency);
        // Whether a potion works out here is a property of the POTION, so it is
        // answered before anything about this particular pack. "Save that one for a
        // fight" is the useful reply either way; "out of bulwark tonic" would send a
        // player looking for more of something that was never going to help.
        if matches!(def.effect, E::Barrier | E::Regen | E::Evasion | E::Adrenaline) {
            return reject("Save that one for a fight.");
        }

        let heroes = self.party_views(player_id);
        let slot = req.hero_slot;
        if slot < 0 || slot as usize >= heroes.len() {
            return reject("No such hero.");
        }
        let slot = slot as usize;
        let max_hp = heroes[slot].max_hp;
        let hp_now = heroes[slot].hp;

        // In the FIELD either container is in reach — you are standing still, so
        // rummaging in the Party Inventory is fine. Only a battle restricts a hero to
        // its own pouch, so a potion already moved onto someone is not stranded here.
        let (in_bag, in_pouch) = self
            .run
            .run_mut(player_id)
            .map_or((0, 0), |r| {
                let bag = r
                    .backpack
                    .iter()
                    .find(|i| i.item_kind == req.item_kind)
                    .map_or(0, |i| i.quantity);
                (bag, r.pouch_qty(slot, &req.item_kind))
            });
        if in_bag + in_pouch <= 0 {
            return reject(&format!("Out of {}.", req.item_kind.replace('_', " ")));
        }

        // Work out the new HP (and any XP) BEFORE spending anything, so a bottle that
        // would do nothing stays corked. A no-op that still consumed the item would be
        // the cruellest possible reading of "you can use items in the field".
        let mut new_hp: Option<i32> = None;
        let mut grant_xp: i64 = 0;
        let mut cured: Vec<String> = Vec::new();
        match def.effect {
            // You throw these AT something, and out here there is nothing to throw them at.
            // Refused rather than spent: this function's own rule is that a bottle which
            // would do nothing stays corked, and a francisca lobbed across an empty field
            // is a francisca gone.
            E::ThrownAll => return reject("Save that for a fight."),
            E::Heal | E::FullHeal => {
                if hp_now <= 0 {
                    return reject("They're down — that needs a revive.");
                }
                if hp_now >= max_hp {
                    return reject("Already at full health.");
                }
                let raw_heal = match def.effect {
                    E::FullHeal => max_hp,
                    _ => ((max_hp as f64) * self.balance.battle.item_heal_fraction * dose).round()
                        as i32,
                };
                new_hp = Some((hp_now + raw_heal).min(max_hp));
            }
            // A cure works out here now that afflictions are run-scoped — this is where most
            // of them are actually felt (venom bites per step, bindings drag a march). Still
            // refused when it would lift NOTHING, which is this function's own rule: a bottle
            // that does nothing stays corked.
            E::Cleanse | E::Panacea => {
                let family = if def.effect == E::Panacea {
                    meld_proto::statuses::Family::All
                } else {
                    meld_proto::statuses::Family::Mind
                };
                let lifted = cure_carried(
                    self.hero_afflictions.get_mut(player_id),
                    slot as usize,
                    family,
                );
                if lifted.is_empty() {
                    return reject("Nothing that would answer to it has hold of them.");
                }
                cured = lifted;
            }
            E::Revive => {
                if hp_now > 0 {
                    return reject("They're still standing.");
                }
                let fraction = (self.balance.consumable.revive_hp_fraction * dose).min(1.0);
                new_hp = Some((((max_hp as f64) * fraction).round() as i32).clamp(1, max_hp));
            }
            E::Experience => {
                grant_xp = self.balance.consumable.insight_mote_xp;
                if grant_xp <= 0 {
                    return reject("Nothing to learn.");
                }
            }
            E::Barrier | E::Regen | E::Evasion | E::Adrenaline => {
                return reject("Save that one for a fight.")
            }
        }

        let mut out = Vec::new();
        // A cure changes what the roster says about a hero, and the roster is how the client
        // learns it — including out here, where a distracted hero's controls are reversed and a
        // blinded one cannot see. Re-sent rather than patched so there is one source of truth.
        if !cured.is_empty() {
            let (synergies, combos) = self.party_depth(player_id);
            out.push(out_msg(
                player_id,
                &wr::Party {
                    heroes: self.party_views(player_id),
                    synergies,
                    combos,
                    abilities: self.party_ability_views(player_id),
                },
            ));
        }
        if let Some(hp) = new_hp {
            let hps = self.hero_hp.entry(player_id.to_string()).or_default();
            if hps.len() < heroes.len() {
                hps.resize(heroes.len(), 0);
                for (i, h) in heroes.iter().enumerate() {
                    if hps[i] == 0 && h.hp > 0 {
                        hps[i] = h.hp;
                    }
                }
            }
            hps[slot] = hp;
        }
        if grant_xp > 0 {
            let balance = self.balance.clone();
            let size = heroes.len().max(1);
            let mut leveled: Option<(i32, i32)> = None;
            let mut hero_rose: Option<(usize, i32, i32)> = None;
            if let Some(r) = self.run.runs.iter_mut().find(|r| r.player_id == player_id) {
                let old = r.run_level;
                // THAT HERO's own level, not the run's: the card is about the hero that
                // drank, and a hero behind the party used to be shown the leader's numbers.
                let hero_before = r.hero_level(slot);
                // A mote is drunk by ONE hero and pays out whole — it is not an
                // encounter pool, so it is a single share rather than a pre-multiply
                // that cancels a division.
                if r.award_hero_xp(slot, 1, size, grant_xp, &balance) > 0 {
                    leveled = Some((old, r.run_level));
                    hero_rose = Some((slot, hero_before, r.hero_level(slot)));
                }
            }
            // Advancing lifts what is gripping that hero (never their death).
            if leveled.is_some() {
                self.cure_on_level_up(player_id, slot);
            }
            if let Some((old, new)) = leveled {
                let rose: Vec<(usize, i32, i32)> = hero_rose.into_iter().collect();
                let hero_ups = self.hero_level_ups(player_id, &rose);
                out.push(out_msg(
                    player_id,
                    &wr::LevelUp {
                        new_run_level: new,
                        levels_gained: new - old,
                        heroes: hero_ups,
                    },
                ));
            }
        }

        // Spend the HERO's own copy first. Draining the shared inventory while the
        // drinker had one in their pouch would quietly unstock the party to keep one
        // hero topped up — and the pouch is the copy that will matter in the next fight.
        let from_pouch = in_pouch > 0;
        if let Some(r) = self.run.run_mut(player_id) {
            if from_pouch {
                r.spend_from_pouch(slot, &req.item_kind);
            } else {
                if let Some(stack) = r.backpack.iter_mut().find(|i| i.item_kind == req.item_kind) {
                    stack.quantity -= 1;
                }
                r.backpack.retain(|i| i.quantity > 0);
            }
        }
        if from_pouch {
            out.extend(self.pouches_msg(player_id));
        } else {
            out.push(out_msg(
                player_id,
                &wr::BackpackUpdate {
                    changes: vec![wr::BackpackChange {
                        item: ItemStack {
                            item_id: String::new(),
                            item_kind: req.item_kind,
                            quantity: 1,
                            insurance: None,
                        },
                        delta: "removed".to_string(),
                        cause: "field_item".to_string(),
                    }],
                    chits_delta: 0,
                    gear_added: Vec::new(),
                },
            ));
        }
        // The roster is how the client learns the new HP (and level) — same message
        // the party panel already listens to.
        let refreshed = self.party_views(player_id);
        let (synergies, combos) = self.party_depth(player_id);
        let abilities = self.party_ability_views(player_id);
        out.push(out_msg(player_id, &wr::Party { heroes: refreshed, synergies, combos, abilities }));
        (out, Vec::new())
    }

    /// `run.pouches` for one player, or nothing when they have no run. A whole
    /// snapshot: a pouch is `hero_pouch_slots` deep at most, so re-sending it is
    /// cheaper than reconciling deltas the client might have missed.
    fn pouches_msg(&self, player_id: &str) -> Vec<Outgoing> {
        let cap = self.balance.runs.hero_pouch_slots;
        let Some(r) = self.run.runs.iter().find(|r| r.player_id == player_id) else {
            return Vec::new();
        };
        let pouches = r
            .pouches
            .iter()
            .enumerate()
            .map(|(i, items)| wr::PouchView {
                hero_slot: i as i32,
                items: items.clone(),
                capacity: cap,
            })
            .collect();
        vec![out_msg(player_id, &wr::Pouches { pouches })]
    }

    /// Move an item between the shared bag and one hero's pouch (`run.move_item`).
    ///
    /// Refused during a battle: the whole point of the two containers is that a fight
    /// is fought with what the heroes were already carrying, so allowing a mid-fight
    /// restock would make the pouch a formality.
    fn handle_move_item(
        &mut self,
        player_id: &str,
        raw: RawEnvelope,
    ) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        let req: wr::MoveItem = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => {
                return (
                    vec![error(player_id, ErrorCode::ValidationError, "bad move_item", Some(raw.seq))],
                    Vec::new(),
                )
            }
        };
        if self.battle_of_player(player_id).is_some() {
            return (
                vec![error(
                    player_id,
                    ErrorCode::InvalidState,
                    "Not in a fight — a hero carries what they set out with.",
                    Some(raw.seq),
                )],
                Vec::new(),
            );
        }
        let balance = self.balance.clone();
        let qty = if req.quantity <= 0 { 1 } else { req.quantity };
        let slot = if req.hero_slot < 0 { usize::MAX } else { req.hero_slot as usize };
        let Some(r) = self.run.run_mut(player_id) else {
            return (
                vec![error(player_id, ErrorCode::InvalidState, "Not in a run.", Some(raw.seq))],
                Vec::new(),
            );
        };
        if slot >= r.pouches.len() {
            return (
                vec![error(player_id, ErrorCode::ValidationError, "No such hero.", Some(raw.seq))],
                Vec::new(),
            );
        }
        let moved = r.move_item(slot, &req.item_kind, qty, req.to_pouch, &balance);
        if moved == 0 {
            let why = if req.to_pouch {
                "That hero's pouch is full."
            } else {
                "The bag is full."
            };
            return (
                vec![error(player_id, ErrorCode::ValidationError, why, Some(raw.seq))],
                Vec::new(),
            );
        }
        // Both ends changed, so both are re-reported: the bag as a delta (the HUD counts
        // items) and the pouches whole.
        let item = ItemStack {
            item_id: String::new(),
            item_kind: req.item_kind.clone(),
            quantity: moved,
            insurance: None,
        };
        let mut out = vec![out_msg(
            player_id,
            &wr::BackpackUpdate {
                changes: vec![wr::BackpackChange {
                    item,
                    delta: if req.to_pouch { "removed" } else { "added" }.to_string(),
                    cause: "pouch_transfer".to_string(),
                }],
                chits_delta: 0,
                gear_added: Vec::new(),
            },
        )];
        out.extend(self.pouches_msg(player_id));
        (out, Vec::new())
    }

    /// The channel tick rate for a node kind, from its material class (`[harvest]`).
    fn harvest_tick_ms(&self, kind: &str) -> Option<u64> {
        let res = self.balance.resource.get(kind)?;
        let class = meld_proto::materials::material(&res.material)
            .map(|m| m.class.wire())
            .unwrap_or("");
        Some(self.balance.harvest.node_yield(class).1)
    }

    /// Drop `player_id`'s harvest channel and tell the instance why. Returns no
    /// messages when there was nothing running, so every interrupt site can call it
    /// unconditionally.
    fn end_harvest(&mut self, player_id: &str, reason: &str) -> Vec<Outgoing> {
        if self.harvest.remove(player_id).is_none() {
            return Vec::new();
        }
        // Only clear the *channeling* state: a channel broken by a battle must not
        // stamp `active` over the state the battle itself just set.
        if let Some(a) = self.arena.avatar_mut(player_id) {
            if a.state == "channeling" {
                a.state = "active".to_string();
            }
        }
        self.run
            .runs
            .iter()
            .map(|r| r.player_id.clone())
            .collect::<Vec<_>>()
            .iter()
            .map(|pid| {
                out_msg(
                    pid,
                    &wr::ChannelInterrupted {
                        player_id: player_id.to_string(),
                        reason: reason.to_string(),
                    },
                )
            })
            .collect()
    }

    /// Hand one unit to every harvest channel whose tick has elapsed (MS-2). Each unit
    /// is banked the instant it comes out, so an interrupt costs only the tick in
    /// flight. A channel ends here when the node runs dry (`exhausted`) or when the
    /// player is no longer beside it (`moved`) — walking away needs no special case,
    /// because `take_one` re-checks range and elevation every tick.
    fn advance_harvests(&mut self) -> Vec<Outgoing> {
        let now = now_ms();
        let due: Vec<(String, String)> = self
            .harvest
            .iter()
            .filter(|(_, h)| h.next_at <= now)
            .map(|(pid, h)| (pid.clone(), h.node_id.clone()))
            .collect();
        if due.is_empty() {
            return Vec::new();
        }
        let balance = self.balance.clone();
        let mut out = Vec::new();
        for (pid, node_id) in due {
            // A Keeper's two gathering perks, rolled off the node and the tick so the
            // outcome is reproducible rather than wall-clock: GREEN THUMB pays a second
            // unit into the pack, THE WHOLE VEIN takes that unit without charging the
            // node for it. Both are why the Open Flower is the class you bring to gather.
            let perks = self.perks_for(&pid);
            let material = hash_str(&node_id) ^ hash_str(&pid) ^ now;
            let free = roll_unit(material) < perks.keeper_free_unit_chance as f64;
            let extra = roll_unit(material ^ 0xA5A5_A5A5) < perks.keeper_extra_unit_chance as f64;
            let in_dungeon = self.dungeon_of(&pid).is_some();
            let taken = if in_dungeon {
                self.take_dungeon_node(&pid, &node_id)
            } else {
                self.arena.take_one(&pid, &node_id)
            };
            let Some(kind) = taken else {
                out.extend(self.end_harvest(&pid, "moved"));
                continue;
            };
            if free {
                if in_dungeon {
                    self.refund_dungeon_node(&pid, &node_id);
                } else {
                    self.arena.refund_one(&node_id);
                }
            }
            let Some(res) = balance.resource.get(&kind) else {
                out.extend(self.end_harvest(&pid, "cancelled"));
                continue;
            };
            let item = ItemStack {
                item_id: Uuid::now_v7().to_string(),
                item_kind: res.material.clone(),
                quantity: if extra { 2 } else { 1 },
                insurance: None,
            };
            if let Some(r) = self.run.run_mut(&pid) {
                r.backpack.push(item.clone());
            }
            let _ = self.db_writes.send(DbWrite::SkillXp(
                pid.clone(),
                res.skill.clone(),
                res.xp,
            ));
            out.push(out_msg(
                &pid,
                &wr::BackpackUpdate {
                    changes: vec![wr::BackpackChange {
                        item,
                        delta: "added".to_string(),
                        cause: format!("harvest:{kind}"),
                    }],
                    chits_delta: 0,
                    gear_added: Vec::new(),
                },
            ));
            let dry = if in_dungeon {
                self.dungeon_node(&pid, &node_id).is_none()
            } else {
                self.arena
                    .resources
                    .iter()
                    .find(|n| n.entity_id == node_id)
                    .map(|n| n.depleted())
                    .unwrap_or(true)
            };
            if dry {
                // Taking the whole vein rather than skimming it is what the Open Flower
                // recruits on (CL-1's milestone shape: the world reports the fact, the
                // Router decides what it earns).
                self.pending_effects.push(WorldEffect::Milestone {
                    player_id: pid.clone(),
                    milestone: meld_proto::unlocks::Milestone::NodeExhausted,
                });
                out.extend(self.end_harvest(&pid, "exhausted"));
            } else if let Some(h) = self.harvest.get_mut(&pid) {
                h.next_at = now + h.tick_ms;
            }
        }
        out
    }

    /// Open the treasure chest the avatar is standing next to: roll its loot
    /// (a richer chit payout than a kill, a biome material, and deep-enough red
    /// gear) into the backpack. The chest shows opened on the next snapshot.
    fn handle_open_chest(
        &mut self,
        player_id: &str,
        raw: RawEnvelope,
    ) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        // A chest pays out like several kills' worth of chits (economy.md S2).
        const CHEST_RICHNESS: i32 = 4;
        let req: wr::OpenChest = match serde_json::from_value(raw.payload) {
            Ok(v) => v,
            Err(_) => {
                return (vec![error(player_id, ErrorCode::ValidationError, "bad open_chest", Some(raw.seq))], Vec::new())
            }
        };
        let balance = self.balance.clone();
        if self.battle_of_player(player_id).is_some() {
            return (vec![error(player_id, ErrorCode::InvalidState, "Resolve the battle first.", Some(raw.seq))], Vec::new());
        }
        // DG-3b(3/n) C: a dungeon chest (`dchest-<id>`) loots via the DungeonInstance
        // (unlocked once its `when`, e.g. `boss_dead`, is satisfied) — not the arena.
        if self.dungeon_of(player_id).is_some() {
            return self.open_dungeon_chest(player_id, &req.entity_id, raw.seq);
        }
        let Some((distance, promised)) = self.arena.open_chest(&balance, player_id, &req.entity_id)
        else {
            return (vec![error(player_id, ErrorCode::OutOfRange, "No chest in reach.", Some(raw.seq))], Vec::new());
        };
        // Deterministic per (chest, player); the chest can only be opened once.
        let seed = self.arena.seed ^ hash_str(&req.entity_id) ^ hash_str(player_id);
        // The lid already said what is in here — see `Chest::insurance`.
        let mut loot = meld_world::roll_chest_loot(&balance, distance, CHEST_RICHNESS, seed, promised);
        // The guided dive's first chest (`chest-0`) always holds a weapon the party can wear.
        if self.tutorial && req.entity_id == "chest-0" {
            let classes: Vec<&str> = self
                .party_classes
                .get(player_id)
                .map(|comp| comp.iter().map(|c| meld_run::class_key(*c)).collect())
                .unwrap_or_default();
            loot.gear = meld_world::starter_gear(&balance, distance, &classes, seed).or(loot.gear);
        }
        let loot_item = ItemStack {
            item_id: Uuid::now_v7().to_string(),
            item_kind: loot.material.to_string(),
            quantity: loot.material_qty,
            insurance: None,
        };
        let gear: Vec<LootGear> = loot
            .gear
            .iter()
            .map(|g| LootGear {
                gear_id: Uuid::now_v7().to_string(),
                name: g.name.clone(),
                rarity: g.rarity.clone(),
                slot: g.slot.clone(),
                class_key: g.class_key.clone(),
                // The tier is decided by the ROLL, not the drop site.
                insurance: g.insurance,
                tier: g.tier,
                atk_bonus: g.atk_bonus,
                def_bonus: g.def_bonus,
                spd_bonus: g.spd_bonus,
                base_max_durability: g.max_durability,
                max_durability: g.max_durability,
                equipped_hero_slot: None,
                damage_modifiers: g.damage_modifiers.clone(),
                family: g.family.clone(),
                armor_weight: g.armor_weight.clone(),
                affixes: g.affixes.clone(),
                unique_key: g.unique_key.clone(),
                set_key: g.set_key.clone(),
            })
            .collect();
        let mut chest_items = vec![loot_item];
        if !loot.potion.is_empty() {
            chest_items.push(ItemStack {
                item_id: Uuid::now_v7().to_string(),
                item_kind: loot.potion.to_string(),
                quantity: 1,
                insurance: None,
            });
        }
        let mut run_gear_snapshot = None;
        if let Some(r) = self.run.run_mut(player_id) {
            // A full pack drops the loot on the floor of the world, so to speak: the
            // player is told, and the choice of what to carry stays theirs.
            for item in &chest_items {
                if !r.try_carry(item.clone(), &balance) {
                    tracing::debug!("pack full for {player_id}; {} not carried", item.item_kind);
                }
            }
            r.chits += loot.chits;
            r.looted_gear.extend(gear.iter().cloned());
            if !gear.is_empty() {
                run_gear_snapshot = Some(r.looted_gear.clone());
            }
        }
        let mut out = vec![out_msg(
            player_id,
            &wr::BackpackUpdate {
                changes: chest_items
                    .into_iter()
                    .map(|item| wr::BackpackChange {
                        item,
                        delta: "added".to_string(),
                        cause: "chest".to_string(),
                    })
                    .collect(),
                chits_delta: loot.chits,
                gear_added: gear,
            },
        )];
        if let Some(gear) = run_gear_snapshot {
            out.push(out_msg(player_id, &wr::RunGear { gear }));
        }
        (out, Vec::new())
    }

    /// DG-3b(3/n) C: loot a dungeon chest (`dchest-<id>`). Requires the player in the
    /// dungeon, standing by the chest, and its `when` satisfied (e.g. the boss dead).
    /// Rolled loot rides the dungeon's stamped distance (design §6); authored contents
    /// DG-4: attempt to disarm the dungeon trap the avatar is standing on.
    ///
    /// ⚠️ **`attempt_disarm` shipped with DG-4a and had NO CALL SITE until this one.** So
    /// every `disarmable = true` across every authored dungeon was inert — a trap was a
    /// pure hazard you routed around, always — and the Shifter's trap-SENSE
    /// (`shifter_trap_radius`, built and tuned) revealed rigged cells the party could do
    /// nothing about. Its own balance comment framed it as serving "the Shifter's whole
    /// disarm advantage", an advantage that had never existed in play.
    ///
    /// **Whose hands?** The party's nimblest LIVING hero, with the Shifter bonus if a
    /// living Runner is along — class *presence* gating a capability is the same rule
    /// `perks_for` already uses, and Dex comes from `party_views` so it is the identical
    /// derivation the party panel shows rather than a second copy of it. A fallen hero
    /// picks no locks.
    ///
    /// **Failure springs it** (design §5), through the same `apply_trap_hit` a stepped-on
    /// trap uses — so the durability tax and the wipe path are shared and cannot drift.
    fn disarm_dungeon_trap(&mut self, pid: &str, entity_id: &str, seq: u32) -> Vec<Outgoing> {
        let trap_id = entity_id.strip_prefix("dtrap-").unwrap_or(entity_id).to_string();
        let tick = self.tick_count;
        let radius = self.balance.world.interaction_radius_tiles;
        let (divisor, bonus) = (
            self.balance.worldgen.dungeon_disarm_dex_divisor,
            self.balance.worldgen.dungeon_disarm_shifter_bonus,
        );
        let Some((key, _)) = self.dungeon_of(pid) else {
            return vec![error(pid, ErrorCode::InvalidState, "Not in a dungeon.", Some(seq))];
        };
        if self.battle_of_player(pid).is_some() {
            return vec![error(pid, ErrorCode::InvalidState, "Resolve the battle first.", Some(seq))];
        }
        // The nimblest hero still standing, and whether one of those is a Runner.
        let hp = self.hero_hp.get(pid).cloned().unwrap_or_default();
        let alive = |slot: usize| hp.get(slot).is_none_or(|h| *h > 0);
        let views = self.party_views(pid);
        let dex = views
            .iter()
            .enumerate()
            .filter(|(slot, _)| alive(*slot))
            .map(|(_, v)| v.dex)
            .max()
            .unwrap_or(0);
        // The ENUM, not the `class_key` string: a key rename would silently turn the
        // Shifter's whole advantage back off, which is the failure mode this entire
        // handler exists to undo.
        let is_shifter = self.party_classes.get(pid).is_some_and(|cs| {
            cs.iter().enumerate().any(|(slot, c)| alive(slot) && *c == CharacterClass::Shifter)
        });
        let outcome = {
            let Some(d) = self.dungeons.get_mut(&key) else {
                return vec![error(pid, ErrorCode::InvalidState, "Not in a dungeon.", Some(seq))];
            };
            let Some(occ) = d.occupant(pid) else {
                return vec![error(pid, ErrorCode::InvalidState, "Not in a dungeon.", Some(seq))];
            };
            let Some(p) = d.def().placements.iter().find(|p| p.id == trap_id).cloned() else {
                return vec![error(pid, ErrorCode::NotFound, "No such trap.", Some(seq))];
            };
            let cell = meld_dungeon_run::cell_center(p.x, p.y);
            if occ.floor != p.floor || occ.pos.distance_to(&cell) > radius {
                return vec![error(pid, ErrorCode::OutOfRange, "No trap in reach.", Some(seq))];
            }
            // ⚠️ THE TICK IS IN THE SEED, AND IT HAS TO BE. Seeding off only
            // `(dungeon, trap, player)` reads like the right call — "the same party gets
            // the same answer, so a trap is not a slot machine you re-pull" — and is
            // actually a guaranteed-loss button: a failed roll SPRINGS the trap and leaves
            // it armed, so pressing again reproduces the identical failure, forever, and
            // `apply_trap_hit` can end the run. The tick makes each attempt a real
            // re-roll, and the HP a failure costs is what stops it being spam. Still no
            // wall-clock: `tick_count` is the world's own monotone clock, the same one
            // `WG-11`'s Shift schedule replays from.
            let s = d.key ^ hash_str(&trap_id) ^ hash_str(pid) ^ tick;
            d.attempt_disarm(p.floor, cell, dex, is_shifter, divisor, bonus, s)
        };
        use meld_dungeon_run::DisarmOutcome;
        match outcome {
            // The snapshot only ever reveals an ARMED trap, so the marker clearing on the
            // next tick IS the feedback — no new message needed to say it worked.
            DisarmOutcome::Disarmed => Vec::new(),
            DisarmOutcome::Sprung(hit) => self.apply_trap_hit(pid, &hit),
            DisarmOutcome::NotDisarmable => {
                vec![error(pid, ErrorCode::InvalidState, "This one cannot be disarmed — go around it.", Some(seq))]
            }
            DisarmOutcome::AlreadyDisarmed => {
                vec![error(pid, ErrorCode::InvalidState, "Already disarmed.", Some(seq))]
            }
            DisarmOutcome::NotATrap => {
                vec![error(pid, ErrorCode::NotFound, "No trap in reach.", Some(seq))]
            }
        }
    }

    /// are granted verbatim. Reuses the run-backpack banking of `handle_open_chest`.
    fn open_dungeon_chest(&mut self, pid: &str, entity_id: &str, seq: u32) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        let chest_id = entity_id.strip_prefix("dchest-").unwrap_or(entity_id).to_string();
        let balance = self.balance.clone();
        let radius = self.balance.world.interaction_radius_tiles;
        let Some((key, _floor)) = self.dungeon_of(pid) else {
            return (vec![error(pid, ErrorCode::InvalidState, "Not in a dungeon.", Some(seq))], Vec::new());
        };
        let reward = {
            let Some(d) = self.dungeons.get(&key) else {
                return (vec![error(pid, ErrorCode::InvalidState, "Not in a dungeon.", Some(seq))], Vec::new());
            };
            let placement = d.def().placements.iter().find(|p| p.id == chest_id);
            let near = match (placement, d.occupant(pid)) {
                (Some(p), Some(o)) => {
                    o.floor == p.floor
                        && o.pos.distance_to(&meld_dungeon_run::cell_center(p.x, p.y)) <= radius
                }
                _ => false,
            };
            if !near {
                return (vec![error(pid, ErrorCode::OutOfRange, "No chest in reach.", Some(seq))], Vec::new());
            }
            if !d.chest_openable(&chest_id) {
                return (vec![error(pid, ErrorCode::InvalidState, "The vault is sealed — defeat the boss first.", Some(seq))], Vec::new());
            }
            dungeon_chest_reward(d, &balance, &chest_id, pid)
        };
        let Some(reward) = reward else {
            return (vec![error(pid, ErrorCode::NotFound, "No such dungeon chest.", Some(seq))], Vec::new());
        };
        if let Some(d) = self.dungeons.get_mut(&key) {
            d.open_chest(&chest_id);
        }
        // Build the backpack additions: the rolled material/chits/gear + authored items.
        let mut changes: Vec<wr::BackpackChange> = Vec::new();
        let mut gear_added: Vec<LootGear> = Vec::new();
        let mut chits_delta = 0i64;
        if let Some(l) = &reward.rolled {
            chits_delta += l.chits;
            let item = ItemStack {
                item_id: Uuid::now_v7().to_string(),
                item_kind: l.material.to_string(),
                quantity: l.material_qty,
                insurance: None,
            };
            changes.push(wr::BackpackChange { item, delta: "added".to_string(), cause: "chest".to_string() });
            if !l.potion.is_empty() {
                let potion = ItemStack {
                    item_id: Uuid::now_v7().to_string(),
                    item_kind: l.potion.to_string(),
                    quantity: 1,
                    insurance: None,
                };
                changes.push(wr::BackpackChange { item: potion, delta: "added".to_string(), cause: "chest".to_string() });
            }
            if let Some(g) = &l.gear {
                gear_added.push(LootGear {
                    gear_id: Uuid::now_v7().to_string(),
                    name: g.name.clone(),
                    rarity: g.rarity.clone(),
                    slot: g.slot.clone(),
                    class_key: g.class_key.clone(),
                    // The tier is decided by the ROLL, not the drop site.
                insurance: g.insurance,
                    tier: g.tier,
                    atk_bonus: g.atk_bonus,
                    def_bonus: g.def_bonus,
                    spd_bonus: g.spd_bonus,
                    base_max_durability: g.max_durability,
                    max_durability: g.max_durability,
                    equipped_hero_slot: None,
                    damage_modifiers: g.damage_modifiers.clone(),
                    family: g.family.clone(),
                    armor_weight: g.armor_weight.clone(),
                    affixes: g.affixes.clone(),
                    unique_key: g.unique_key.clone(),
                    set_key: g.set_key.clone(),
                });
            }
        }
        // Authored contents: granted as backpack items (authored gear-as-real-gear is
        // a DG-5 refinement — it rides as a named item for now).
        for it in &reward.authored {
            let kind = it.gear.clone().or_else(|| it.item.clone()).unwrap_or_default();
            let item = ItemStack {
                item_id: Uuid::now_v7().to_string(),
                item_kind: kind,
                quantity: it.quantity.max(1) as i32,
                insurance: None,
            };
            changes.push(wr::BackpackChange { item, delta: "added".to_string(), cause: "chest".to_string() });
        }
        let mut run_gear_snapshot = None;
        if let Some(r) = self.run.run_mut(pid) {
            for c in &changes {
                r.backpack.push(c.item.clone());
            }
            r.chits += chits_delta;
            r.looted_gear.extend(gear_added.iter().cloned());
            if !gear_added.is_empty() {
                run_gear_snapshot = Some(r.looted_gear.clone());
            }
        }
        let mut out = vec![out_msg(pid, &wr::BackpackUpdate { changes, chits_delta, gear_added })];
        if let Some(gear) = run_gear_snapshot {
            out.push(out_msg(pid, &wr::RunGear { gear }));
        }
        (out, Vec::new())
    }

}

impl GameState {
    /// Complete any extraction channels whose timer elapsed: bank the backpack
    /// into the Vault (Postgres) and finalize the run as `extracted`.
    async fn complete_extractions(&mut self) -> Vec<Outgoing> {
        let now = now_ms();
        // **THE WORLD TAKES THE HAUL OFF THE RUN; THE ROUTER BANKS IT** (`SC-3` b1-B).
        // Harvesting is pure state mutation the world can do on its own task, and
        // banking awaits Postgres, which the Router owns. Splitting them here is what
        // lets extraction survive the world moving off this task — the same split
        // `WorldEffect::SmithJob` already makes.
        let banks: Vec<Banked> = {
            let mut banks = Vec::new();
            for inst in self.worlds.values_mut() {
                banks.extend(inst.harvest_extractions(now));
            }
            if banks.is_empty() {
                return Vec::new();
            }
            banks
        };

        let db = self.db.clone();
        let alchemy_per = self.balance.meld.alchemy_xp_per_extracted_stack;
        let mut out = Vec::new();
        // Players who extracted this pass — released from the instance after
        // banking so they can dive again from the hub (see `release_from_run`).
        let banked_pids: Vec<String> = banks.iter().map(|b| b.player_id.clone()).collect();
        for b in banks {
            // CL-1: you came back, and you brought the proof. That is what the
            // Hunters' hall recruits on ("hunts are only rewarded with evidence of
            // kills"), so a completed extraction is the Hunter's trigger.
            self.grant_milestone(&b.player_id, meld_proto::unlocks::Milestone::Extracted);
            // AD-4: and it is what a "come home from depth" hunt is waiting for.
            self.credit_hunts(&b.player_id, &HuntFact::Extracted(b.deepest));
            for fact in &b.delve_facts {
                self.credit_hunts(&b.player_id, fact);
            }
            // Reaching the city burns ephemeral gear even when you WALKED in. It is
            // the strongest gear in the game precisely because it can never be banked
            // — surviving extraction would make it merely the best loot.
            let _ = self.db_writes.send(DbWrite::BurnEphemeral(b.player_id.clone()));
            let items_kv: Vec<(String, i32)> = b
                .items
                .iter()
                .map(|i| (i.item_kind.clone(), i.quantity))
                .collect();
            if let Ok(uid) = Uuid::parse_str(&b.player_id) {
                // Bank materials + chits atomically (economy.md S1 mint-on-extract).
                if let Err(e) = db.bank_extraction(uid, &items_kv, b.chits).await {
                    tracing::error!("bank_extraction failed for {}: {e}", b.player_id);
                }
                // Convert looted gear to owned Vault gear, keeping whichever
                // insurance it was rolled with.
                let looted: Vec<meld_db::LootedGear> = b
                    .gear
                    .iter()
                    .filter_map(|g| {
                        Some(meld_db::LootedGear {
                            insurance: g.insurance,
                            gear_id: Uuid::parse_str(&g.gear_id).ok()?,
                            name: g.name.clone(),
                            slot: g.slot.clone(),
                            class_key: g.class_key.clone(),
                            tier: g.tier,
                            atk_bonus: g.atk_bonus,
                            def_bonus: g.def_bonus,
                            spd_bonus: g.spd_bonus,
                            base_max_durability: g.base_max_durability,
                            max_durability: g.max_durability,
                            damage_modifiers: modifiers_json(&g.damage_modifiers),
                            family: g.family.clone(),
                            armor_weight: g.armor_weight.clone(),
                            affixes: meld_proto::affixes::to_json(&g.affixes),
                            unique_key: g.unique_key.clone(),
                            set_key: g.set_key.clone(),
                        })
                    })
                    .collect();
                if let Err(e) = db.insert_looted_gear(uid, &looted).await {
                    tracing::error!("insert_looted_gear failed for {}: {e}", b.player_id);
                }
                // Extraction success credits Alchemy XP (GDD §4.1) — for the plants and
                // monster parts you brought back, NOT for the kit you dived in with.
                // Counting every stack pays out for walking in and straight back out
                // with the starting salves and elixirs still in the bag.
                let axp = items_kv
                    .iter()
                    .filter(|(kind, _)| {
                        !meld_proto::consumables::is_consumable(kind) && kind != "town_portal"
                    })
                    .count() as i64
                    * alchemy_per;
                if axp > 0 {
                    if let Err(e) = db.add_skill_xp(uid, "alchemy", axp).await {
                        tracing::error!("alchemy xp failed for {}: {e}", b.player_id);
                    }
                }
            }
            for pid in &b.members {
                let own = pid == &b.player_id;
                out.push(out_msg(
                    pid,
                    &wr::MemberResult {
                        run_id: b.run_id.clone(),
                        player_id: b.player_id.clone(),
                        result: RunResult::Extracted,
                        max_distance_reached: 0,
                        banked: own.then(|| b.items.clone()),
                        lost: None,
                        chits: if own { b.chits } else { 0 },
                        gear_banked: if own { b.gear.clone() } else { vec![] },
                        durability_loss_applied: self
                            .worlds
                            .get(&b.world_key)
                            .is_some_and(|w| w.durability_charged.contains(&b.player_id)),
                    },
                ));
            }
            if !b.items.is_empty() || b.chits != 0 {
                out.push(out_msg(
                    &b.player_id,
                    &wr::BackpackUpdate {
                        changes: b
                            .items
                            .iter()
                            .map(|i| wr::BackpackChange {
                                item: i.clone(),
                                delta: "removed".to_string(),
                                cause: "banked".to_string(),
                            })
                            .collect(),
                        chits_delta: -b.chits,
                        gear_added: Vec::new(),
                    },
                ));
            }
        }
        for pid in &banked_pids {
            self.release_from_run(pid);
        }
        out
    }
}

impl WorldActor {
    // --- tick ---------------------------------------------------------------
    //
    // The authoritative per-tick advance and its battle subtree live on the world
    // actor (SC-3): `self` IS the world here. World-scoped logic can't touch the
    // Router's sessions or tear the world down, so it emits [`WorldEffect`]s that
    // `GameState::apply_world_effects` applies after the borrow ends.

    fn delve_only(&self) -> bool {
        is_delve_key(&self.key)
    }

    fn tick(&mut self) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        self.prof.tick_start();
        let mut mark = std::time::Instant::now();
        let dt = (self.balance.battle.tick_ms.max(1) as f64) / 1000.0;
        self.tick_count += 1;
        // DG-10: dungeon clocks advance on the WORLD tick, not wall-clock, so a timed door
        // is as replayable as everything else down there. Cheap — it is a no-op for a
        // dungeon with no timers (the Sunken Vault's sluice is the one that has one).
        let now = self.tick_count;
        for d in self.dungeons.values_mut() {
            d.tick_timers(now);
        }
        let mut out = Vec::new();
        let mut effects: Vec<WorldEffect> = std::mem::take(&mut self.pending_effects);
        out.extend(self.tick_floor_goals(now, &mut effects));
        self.reveal_delves();
        out.extend(self.step_delve_packs(now, dt));

        // **THE CLOCK, RARELY** (`FS-5`). Time of day and the weather phase are pure
        // functions of `(seed, tick)` on both sides, so the only thing that has to cross
        // the wire is the tick — and only often enough to stop a client's own estimate
        // drifting. Everything else about the sky was decided when `run.started` carried
        // the constants.
        //
        // It goes to everyone in the world including players in a battle: they will be
        // back on the overworld shortly, and a correction that skipped them would land as
        // a visible jump in the sky at the exact moment the arena clears.
        let sync = self.balance.weather.sky_sync_ticks.max(1) as u64;
        if self.tick_count.is_multiple_of(sync) {
            let msg = serialize_payload(&ww::SkyTick { tick: self.tick_count });
            for r in &self.run.runs {
                out.push(Outgoing {
                    player_id: r.player_id.clone(),
                    msg_type: ww::SkyTick::TYPE,
                    payload: msg.clone(),
                });
            }
        }

        // 1) The overworld always advances — even while some party is in a battle.
        // Roaming creatures move and skirmish with rival factions; creatures pulled
        // into a battle are `in_battle` and hold still. Doing this every tick (not
        // only in the no-battle branch) is what keeps players who *aren't* fighting
        // live: without it, one player's fight froze the whole instance and starved
        // everyone else of snapshots until their sockets dropped (the co-op crash).
        // Phoenix Guard "Bulwark": per-player creature-aggro multipliers (≤1 shrinks how
        // close a creature will chase/skirmish-pull that party). Built before the
        // mut borrow below (perks_for needs a shared borrow of the instance).
        let aggro_mult: HashMap<String, f64> = {
            let ids: Vec<String> = self.run.runs.iter().map(|r| r.player_id.clone()).collect();
            ids.into_iter()
                .map(|pid| {
                    // The STRONGER of the two deterrents, not the last one written: a
                    // party can field a Phoenix Guard and an Iron Hull monk at once, and
                    // both orders shrink the same radius by their own doctrine.
                    let perks = self.perks_for(&pid);
                    let m = (perks.phoenix_guard_aggro_mult as f64)
                        .min(perks.iron_hull_aggro_mult as f64);
                    (pid, m)
                })
                .collect()
        };
        let mut created_sections: Vec<usize> = Vec::new();
        // DG-40: the world above a delve holds nothing and nobody is in it.
        let outdoors = !self.delve_only();
        if outdoors {
            let balance = self.balance.clone();
            // `MELD_BARREN=1` — DEV/QA: a world with nothing living in it.
            //
            // Art and shader work does not want creatures. A boar standing in front of the
            // water is the frame you were trying to take, and every capture then has to be
            // retried until the wildlife wanders off — which is how a water diagnosis gets
            // taken against whatever happened to be on screen. It is also the CHEAP way to
            // hold a world open: `step_creatures` is the expensive half of the tick (the
            // damage pass was 1,708 ms a tick at d1269 before `AX-6`), so a barren world
            // streams the deep frontier for a survey shot at a fraction of the cost.
            //
            // Stripped every tick rather than at generation because the world STREAMS: a
            // one-time clear empties the sections that exist when the flag is read and
            // quietly repopulates as the frontier grows, which is the worst of both — a
            // harness that looks barren near the hub and is not further out. Clearing an
            // already-empty `Vec` is free, so the steady-state cost is one branch.
            self.prof.lap(&mut mark, "pre");
            if barren_world() {
                self.arena.monsters.clear();
            } else {
                self.arena.step_creatures_with_aggro(dt, &aggro_mult);
            }
            self.prof.lap(&mut mark, "creatures");
            // Stream in new sections as the frontier player advances (endless world).
            // Difficulty is radial (distance = hypot from the hub), so in the radial
            // world the frontier is the player's RADIUS; in corridor mode it's x.
            let radial = balance.worldgen.radial_arc_degrees > 0.0;
            let reach = self
                .arena
                .avatars
                .iter()
                .map(|a| if radial { a.position.x.hypot(a.position.y) } else { a.position.x })
                .fold(f64::NEG_INFINITY, f64::max);
            if reach.is_finite() {
                // ── `WG-11` stage 9: **GROW THE FRONTIER OFF THE TICK.**
                //
                // Measured in release, the worst section costs **971 ms** and this arm runs in
                // the same `select!` as every other event, so generating here stalls battles,
                // movement and messaging alike.
                //
                // First: has a job finished? Adopt it. `adopt_grown` refuses when the world
                // moved underneath it (a Shift landed), and then we simply ask again.
                // A oneshot rather than awaiting the handle: `tick` is synchronous and inside
                // the runtime, where blocking on a JoinHandle is not allowed. `try_recv` is a
                // poll — if the thread is still working, this costs nothing.
                if let Some(rx) = self.pending_frontier.as_mut() {
                    match rx.try_recv() {
                        Ok(grown) => {
                            self.pending_frontier = None;
                            let before = self.arena.areas.len();
                            if self.arena.adopt_grown(grown) {
                                created_sections = (before..self.arena.areas.len()).collect();
                            }
                        }
                        Err(tokio::sync::oneshot::error::TryRecvError::Closed) => {
                            self.pending_frontier = None;
                        }
                        Err(tokio::sync::oneshot::error::TryRecvError::Empty) => {}
                    }
                }
                let lookahead = balance.worldgen.stream_lookahead;
                // ⚠️ **THE SYNCHRONOUS PATH SURVIVES, AND THAT IS THE POINT.** This is a
                // PREFETCH inside `stream_lookahead`'s slack, not a replacement: if a player
                // has actually reached the frontier, the world is generated here and now. A
                // player must never walk off the edge because a thread was slow — the stall is
                // a performance bug, and an unreachable world is a broken one.
                // ⚠️ **A WALKING PLAYER CANNOT REACH THIS ARM ANY MORE.** `Arena::apply_move_with`
                // holds a radial walk `frontier_hold_margin` inside the streamed radius, so the
                // only way `reach` passes `cursor` is a placement — a deep start, a rescue, a
                // dungeon exit. Those still generate here, ONE section a tick rather than four,
                // so the stall they cost is one section long and everything else keeps ticking
                // between them.
                if self.arena.cursor() < reach {
                    self.pending_frontier = None;
                    let t = std::time::Instant::now();
                    let made = self.arena.ensure_frontier_budgeted(&balance, reach, 1);
                    tracing::warn!(
                        sections = made.len(),
                        ms = t.elapsed().as_millis(),
                        "frontier generated on the tick: a placement outran the prefetch"
                    );
                    created_sections.extend(made);
                } else if self.pending_frontier.is_none()
                    && self.arena.cursor() < reach + 2.0 * lookahead
                {
                    // Room to work ahead: hand a CLONE to a blocking thread. TWO lookaheads,
                    // not one: the job is kicked while the player still has a whole lookahead
                    // of streamed ground to cross, so one slow section (measured up to 5.5 s
                    // at cap 72 against a 10 s walk across the lookahead) no longer reaches the
                    // hold above. Generation is faster than walking per unit (0.092 s against
                    // 0.167 s), so a deeper horizon buys burst tolerance at no sustained cost.
                    let mut clone = self.arena.clone();
                    let b = balance.clone();
                    let want = reach + 2.0 * lookahead;
                    let (tx, rx) = tokio::sync::oneshot::channel();
                    tokio::task::spawn_blocking(move || {
                        clone.ensure_frontier(&b, want);
                        let _ = tx.send(clone);
                    });
                    self.pending_frontier = Some(rx);
                }
            }
        }
        self.prof.lap(&mut mark, "frontier");
        // AD-4: stand up any bounty mark the world has now grown out far enough to hold.
        // Cheap: only contracts not yet placed are considered, and each is tried once.
        if outdoors && !self.bounties.is_empty() {
            let balance = self.balance.clone();
            let pending: Vec<(String, String, meld_proto::bounties::BountySpec)> = self
                .bounties
                .iter()
                .flat_map(|(pid, specs)| {
                    specs
                        .iter()
                        .filter(|(id, spec)| {
                            // A descent contract waits for a descent; standing it up in
                            // the open too would be the same mark twice.
                            spec.venue == meld_proto::bounties::Venue::Overworld
                                && !self.marks_placed.contains(id)
                        })
                        .map(move |(id, spec)| (pid.clone(), id.clone(), spec.clone()))
                })
                .collect();
            for (pid, id, spec) in pending {
                let seed = hash_str(&id);
                if self.arena.place_bounty_mark(&balance, &pid, &id, &spec, seed) {
                    self.marks_placed.insert(id);
                }
            }
        }
        // Stream the freshly-generated sections' terrain (+ trail segment) so the
        // client extends its relief and path — the endless-world payoff.
        if !created_sections.is_empty() {
            let (rh, cl) = (self.arena.radial_half(), self.arena.corridor_lateral());
            for &i in &created_sections {
                let Some(area) = self.arena.areas.get(i) else { continue };
                let seg = if i + 1 < self.arena.path.len() {
                    vec![self.arena.path[i], self.arena.path[i + 1]]
                } else {
                    Vec::new()
                };
                // Everything this streamed section adds — its mountains and every piece of
                // its shoreline — selected by the one band filter.
                let geom = SectionGeometry::for_band(&self.arena, area.start_x, area.end_x);
                let msg = terrain_section_msg(area, seg, rh, cl, geom);
                for r in &self.run.runs {
                    out.push(out_msg(&r.player_id, &msg));
                }
            }
        }
        // DG-3b: place a chanced hand-designed dungeon entrance for every section not
        // yet scanned — the initial chain (first tick) AND each streamed section —
        // drawn from the section's biome pool, on its clear-path segment. Suppressed
        // in the tutorial; area 0 (spawn) is skipped. Streams to clients as
        // `entrance:<dungeon>`; `run.enter_dungeon` descends.
        if !self.tutorial {
            let chance = self.balance.worldgen.dungeon_spawn_chance;
            while self.entrances_scanned < self.arena.areas.len() {
                let i = self.entrances_scanned;
                self.entrances_scanned += 1;
                if i == 0 {
                    continue;
                }
                let (biome, portal, lo, hi) = {
                    let Some(area) = self.arena.areas.get(i) else { continue };
                    (area.biome, area.portal, area.start_x, area.end_x)
                };
                let seed = meld_world::section_seed(self.arena.seed, i);
                // ⚠️ **THE PATH IS INDEXED BY VERTEX, NOT BY SECTION — AND THAT SILENTLY
                // DELETED EVERY HAND-CRAFTED DUNGEON IN THE GAME.** This read
                // `path.get(i)` with `i` a SECTION index, but `push_bent_segment`
                // densifies the bent trail to roughly one vertex per world unit — 171-226
                // vertices PER SECTION, measured. So `path[22]` is not "where section 22
                // is", it is the 22nd vertex: 33 units from the hub, while section 22's
                // band sits 2,099 units out.
                //
                // The doorstep guard below (`dungeon_min_distance`, 250) then rejected it
                // for being too close — so the bug was MASKED by a check doing its job on
                // coordinates that were wrong, and the symptom was silence. Measured
                // across two seeds: **0 of 22 sections could ever place an entrance.** The
                // only dungeon anyone ever met was the tutorial's deliberate exception,
                // which reads as rarity rather than as a total outage.
                //
                // Select by DISTANCE instead: a vertex whose own radius falls inside this
                // section's band. Seeded off a derived stream so which vertex is picked
                // does not correlate with `place_entrance`'s own dungeon roll.
                let Some((p0, p1)) = entrance_anchor(&self.arena, lo, hi, portal, seed) else {
                    continue;
                };
                // Never on the doorstep: a dungeon takes no Town Portal, so one you
                // can see from the city gate is a committed space a new player has no
                // way to read as one.
                let too_close =
                    p0.distance_floor() < self.balance.worldgen.dungeon_min_distance as i64;
                if let Some(pl) = (!too_close)
                    .then(|| meld_dungeon_run::place_entrance(seed, biome, chance, p0, p1))
                    .flatten()
                {
                    self.entrances.push(DungeonEntrance {
                        entity_id: format!("dungeon-entrance-{i}"),
                        dungeon: pl.dungeon,
                        position: pl.position,
                    });
                }
            }
        } else if !self.tutorial_entrance_placed {
            // DG-3-tutorial: the guided [T]-dive walkthrough's "how to enter a
            // dungeon" step needs one to find. A deliberate, scoped exception to
            // `dungeon_min_distance` (the doorstep-dungeon protection above) —
            // this ONE hand-placed entrance is meant to be found early and on
            // foot, by design; it never affects normal-run placement.
            // `guardia_forest` is hand-picked rather than drawn from
            // `place_entrance`'s random biome pool: it's the one authored forest
            // dungeon that needs just a single body on its gate
            // (`bodies_required() == 1`), so a solo tutorial player is never
            // handed a co-op-only door at the one entrance the tutorial just
            // told them to walk through.
            if let Some(area0) = self.arena.areas.first() {
                self.tutorial_entrance_placed = true;
                self.entrances.push(DungeonEntrance {
                    entity_id: "dungeon-entrance-tutorial".to_string(),
                    dungeon: "guardia_forest",
                    // Just a few tiles past area 0's own portal — right after
                    // the tutorial's guaranteed fight, not a long walk further
                    // out, so "close to the start" the way the harvest node
                    // and chest already are. Off the clear path, mirroring the
                    // ±3.0 lateral convention those two already use.
                    position: Position::new(area0.portal.x + 3.0, 4.0),
                });
            }
        }
        self.prof.lap(&mut mark, "marks+terrain+entrances");
        // Resonant "Overworld Regen": top up carried hero HP while walking (feeds
        // the next fight's starting HP). Server-authoritative; emits no messages.
        self.apply_overworld_regen(dt);

        // Ground loot dropped by creature-vs-creature kills, auto-collected by any
        // roaming player who walks over it.
        if outdoors {
            out.extend(self.collect_ground_loot());
        }
        self.prof.lap(&mut mark, "regen+loot");

        // 1b) Creatures moved this tick (step_creatures), so a creature may have
        // closed onto a stationary player. Start any contact battles now — otherwise
        // an aggressive creature could reach you and just sit there until you moved.
        if outdoors {
            out.extend(self.resolve_touches());
        }
        self.prof.lap(&mut mark, "touches");

        // 2) Advance every active battle independently, for the parties fighting it.
        // Concurrent battles: separate groups fight different encounters at once, so
        // we tick each slot and emit its events scoped to its own members. A slot
        // that ends is removed inside `emit_battle_events`.
        let battle_ids: Vec<String> = self.battles.iter().map(|b| b.battle_id.clone()).collect();
        for id in battle_ids {
            let events = match self.battle_by_id_mut(&id) {
                Some(slot) => slot.battle.tick(),
                None => continue,
            };
            let (evout, eveffects) = self.emit_battle_events(&id, events);
            out.extend(evout);
            effects.extend(eveffects);
            out.extend(self.trial_arrivals(&id));
            // Gauge keepalive (event-driven + periodic per battle.md) — only if the
            // battle is still running (didn't end on this tick).
            if let Some(slot) = self.battle_by_id(&id) {
                out.extend(self.gauge_update_msgs(slot));
            }
        }

        self.prof.lap(&mut mark, "battles");
        // 2b) Every WATCHED feed (`SOC-3`): drop the ones no longer watchable, and drive
        // the creature clashes, which have no engine behind them. A watched player battle
        // needs nothing here — the watcher rides its audience funnel above.
        out.extend(self.sweep_watchers());
        self.prof.lap(&mut mark, "watchers");

        // 3) Snapshot the overworld to everyone NOT currently in a battle. This
        // runs every tick regardless of whether any battle is active, so roaming
        // teammates keep receiving world state while others fight.
        out.extend(self.snapshot_msgs());
        self.prof.lap(&mut mark, "snapshot");

        // 4) The Shifting Lands, and the slow recovery between their Shifts. Both run
        // last so they see this tick's deaths and harvests, and both are driven off
        // `tick_count` rather than a clock (CANON §W2).
        if outdoors {
            self.arena.advance_builds(self.tick_count);
        }
        // The general safety net (BD-2): anyone standing inside something impassable is
        // walked to open ground. The Shift has its own rescue because it knows which
        // region moved; this is the same mechanism with no event behind it, for every
        // other way a player can end up inside geometry. On a cadence — being stuck for a
        // tenth of a second is nothing, being stuck forever means closing the game.
        if outdoors && self.tick_count.is_multiple_of(self.balance.building.stuck_check_ticks.max(1)) {
            for (pid, to) in self.arena.rescue_trapped() {
                let seq = self.arena.avatar(&pid).map(|a| a.last_input_seq).unwrap_or(0);
                out.push(out_msg(
                    &pid,
                    &wm::PositionCorrection { position: to, last_input_seq: seq },
                ));
            }
        }
        self.prof.lap(&mut mark, "builds+rescue");
        if outdoors {
            out.extend(self.advance_shift());
        }
        self.prof.lap(&mut mark, "shift");
        if outdoors {
            let balance = self.balance.clone();
            self.arena.regrow(&balance, self.tick_count);
        }
        self.prof.lap(&mut mark, "regrow");

        // 5) Reclaim slain creatures so `arena.monsters` stays bounded over a long
        // dive instead of accumulating a corpse per kill forever. Safe here: this is
        // after all battle-end processing (which refers to creatures by stable id,
        // not index) and after the snapshot (which already omits defeated creatures).
        if outdoors {
            self.arena.prune_defeated();
        }
        self.prof.lap(&mut mark, "prune");
        (out, effects)
    }

    /// Drive the Shifting Lands one tick (CANON D20/§W2): put the tell up when a
    /// generation's warning window opens, land it when its tick arrives, retire the
    /// generation either way.
    ///
    /// The schedule is read from `(seed, generation)` every tick rather than cached, so
    /// a world reloaded from Postgres resumes mid-warning exactly where it left off —
    /// which is the whole point of the scheduler being pure (§W5: two integers replay
    /// the history).
    /// **A DORMANT WORLD CATCHES UP IN CLOSED FORM** (`SC-3`), never by replaying ticks.
    ///
    /// A world outlives its divers and keeps changing (CANON §W1), so one that slept — in
    /// memory, or across a restart — has to wake up at *now* rather than at the tick it
    /// slept at. Stepping cannot do that, and the arithmetic is not close: the tick is
    /// 100 ms and the measured creature step at d1300 (11,836 creatures) is 15.8 ms, so a
    /// dormant hour is ~9.5 min of CPU, a day ~3.8 h and a week ~26 h — on the single task
    /// that owns every world. An hour of dormancy is already an unacceptable login cost,
    /// so catch-up-by-stepping is dead at any dormancy worth having.
    ///
    /// **Almost nothing needs stepping, which is what makes it tractable:**
    ///
    /// - **Shifts** are already closed-form and already EXACT — `shift::roll` is pure in
    ///   `(seed, generation)` — so this enumerates the generations landing in the window
    ///   rather than the ticks between them. This is the one subsystem that genuinely
    ///   iterates, and it MUST: `shift_region` picks the least-recently-disturbed span
    ///   half the time, so which sections a Shift reached depends on the order they
    ///   landed in. That is history, not arithmetic, and it cannot be collapsed.
    /// - **Regrowth** is `Arena::regrow(target)` — one call, exact, because it partitions
    ///   on `now - felled_tick >= regrow_ticks` rather than counting down.
    /// - **Creature mending** is rate × elapsed and SATURATES
    ///   (`creature_regen_fraction_per_sec` is a full heal in 100 s), so past ~2 minutes
    ///   the answer is not an approximation of what stepping would have produced — it is
    ///   the same fixed point.
    /// - **Structures** fall out of the Shift enumeration for free: an anchor pays
    ///   `shift_hold_damage_fraction` for every Shift it turns aside, so an untended one
    ///   dies on schedule without anything here knowing what an anchor is.
    ///
    /// ⚠️ **The Force blast has no one to hit, and that is load-bearing.** A live Shift
    /// damages the heroes standing in it; a dormant world has no divers by definition —
    /// it is why it is dormant — so that whole half is a no-op here rather than something
    /// this function has to reimplement. If a world ever sleeps with players in it, this
    /// assumption is the first thing that breaks.
    ///
    /// ⚠️ **And CANON §W2 survives it.** Wall-clock enters at exactly ONE place — turning
    /// elapsed real time into `target`, at the world boundary, the same discipline that
    /// confines `MELD_*` reads there. Everything in here is a pure function of
    /// `(seed, tick)`, so the same wake-time reproduces the same world and §W5 persistence
    /// stays two integers and a small delta.
    ///
    /// Returns how many Shifts were actually applied.
    fn advance_to(&mut self, target: u64) -> usize {
        if target <= self.tick_count {
            return 0;
        }
        let balance = self.balance.clone();
        let seed = self.arena.seed;
        let elapsed_ticks = target - self.tick_count;

        // 1) Enumerate the Shifts that landed while nobody was here. The generation
        //    counter advances over ALL of them — the schedule is a pure function of the
        //    seed (§W5) and must not be desynchronised by how much work we chose to do —
        //    and only the last `max_catchup_shifts` are applied. An older Shift's
        //    re-scatter is largely overwritten by the newer ones on top of it anyway.
        let mut due: Vec<meld_world::shift::ShiftRoll> = Vec::new();
        loop {
            let roll = meld_world::shift::roll(&balance, seed, self.shift_generation);
            if roll.land_tick > target {
                break;
            }
            self.shift_generation += 1;
            due.push(roll);
            // The schedule is derived, so a cadence that failed to advance would spin
            // here forever on the one task that owns every world.
            if due.len() > 1_000_000 {
                tracing::error!(key = %self.key, "world.catchup: shift schedule did not advance");
                break;
            }
        }
        let skipped = due.len().saturating_sub(balance.world_persist.max_catchup_shifts);
        let mut landed = 0;
        for roll in due.into_iter().skip(skipped) {
            let Some((first, last)) = self.arena.shift_region(&balance, &roll) else { continue };
            // An anchor turns a Shift aside and pays for it (CANON §W3). A held Shift
            // never reaches the log, exactly as in the live path: nothing about the world
            // changed except the anchor's HP, which rides the delta already.
            if self.arena.hold_shift(&balance, first, last).is_some() {
                continue;
            }
            self.shift_log.push((roll.generation, first, last));
            self.arena.apply_shift(&balance, &roll, first, last);
            landed += 1;
        }

        // 2) The clock itself. Set before the rate-based passes so they measure against
        //    the world's real age, and set unconditionally even when the Shift replay was
        //    capped — the clock is what the sky and every future gate read (`FS-5`), and a
        //    world that woke with a stale clock would be showing the wrong hour to
        //    everyone standing in it.
        self.tick_count = target;
        // The tell belongs to a warning nobody was here to receive.
        self.shift_warned = false;

        // 3) The saturating half, in one pass each.
        self.arena.regrow(&balance, target);
        let dt = (elapsed_ticks as f64) * (balance.battle.tick_ms.max(1) as f64) / 1000.0;
        self.arena.mend_creatures(dt);

        tracing::info!(
            key = %self.key,
            to = target,
            elapsed_ticks,
            shifts_applied = landed,
            shifts_skipped = skipped,
            "world.catchup: a dormant world woke up at now"
        );
        landed
    }

    fn advance_shift(&mut self) -> Vec<Outgoing> {
        let balance = self.balance.clone();
        let seed = self.arena.seed;
        let roll = meld_world::shift::roll(&balance, seed, self.shift_generation);
        let mut out = Vec::new();

        if self.tick_count >= roll.warn_tick && !self.shift_warned {
            self.shift_warned = true;
            if let Some((first, last)) = self.arena.shift_region(&balance, &roll) {
                // The tell describes the REGION, which is a patch of cells — so it carries
                // the bearing wedge as well as the radii, and "am I caught" is asked with
                // the region's own membership rather than a radius beside it.
                let patch = self.arena.shift_patch(&roll, first, last);
                let grid = self.arena.regions();
                let becoming = self.arena.incoming_biome_for(&balance, &roll, first);
                let lands_in_ms =
                    roll.land_tick.saturating_sub(self.tick_count) * balance.battle.tick_ms;
                for r in &self.run.runs {
                    let caught = self
                        .arena
                        .avatar(&r.player_id)
                        .map(|a| patch.holds(&grid, &a.position))
                        .unwrap_or(false);
                    out.push(out_msg(
                        &r.player_id,
                        &ww::ShiftWarning {
                            generation: roll.generation,
                            inner_radius: patch.inner,
                            outer_radius: patch.outer,
                            biome: becoming.to_string(),
                            lands_in_ms,
                            caught,
                            arc_center: patch.arc_center,
                            arc_half: patch.arc_half,
                        },
                    ));
                }
            }
        }

        if self.tick_count < roll.land_tick {
            return out;
        }
        self.shift_generation += 1;
        self.shift_warned = false;
        let Some((first, last)) = self.arena.shift_region(&balance, &roll) else {
            return out;
        };
        // CANON §W3: an anchor does not alter the natural schedule — that stays a pure
        // function of the seed (§W5) — it alters the OUTCOME, and the suppression is the
        // event. So the roll happens either way and the anchors are consulted here, which
        // is also why a held Shift never reaches `shift_log`: nothing about the world
        // changed except the anchors' HP, and that rides the delta already.
        if let Some(held) = self.arena.hold_shift(&balance, first, last) {
            // The engine stays pure (no wire types), so this one conversion has to exist —
            // but it is written to FAIL rather than drift. Destructuring the engine's record
            // means a field added to it stops compiling here; reading `a.field` into a struct
            // literal would have silently left the new field off the wire, which is exactly
            // how `max_hp` came to be sent and never read. If you must hand-write a bridge,
            // hand-write one the compiler checks.
            let anchors: Vec<ww::HeldAnchor> = held
                .anchors
                .iter()
                .map(|a| {
                    let meld_world::HeldAnchor { entity_id, damage, hp, max_hp, destroyed } = a;
                    ww::HeldAnchor {
                        entity_id: entity_id.clone(),
                        damage: *damage,
                        hp: *hp,
                        max_hp: *max_hp,
                        destroyed: *destroyed,
                    }
                })
                .collect();
            let msg = ww::ShiftHeld {
                generation: roll.generation,
                inner_radius: held.inner_radius,
                outer_radius: held.outer_radius,
                anchors,
            };
            for r in &self.run.runs {
                out.push(out_msg(&r.player_id, &msg));
            }
            return out;
        }
        let from = self.arena.areas.get(first).map(|a| a.biome).unwrap_or("").to_string();
        self.shift_log.push((roll.generation, first, last));
        let outcome = self.arena.apply_shift(&balance, &roll, first, last);

        // The Force blast, then the retile. Order matters for the client: the damage
        // numbers belong to the ground the player was standing on, not the ground that
        // replaced it.
        let caught: Vec<(String, f64)> = outcome.caught.clone();
        let mut dead: Vec<String> = Vec::new();
        let mut fell: Vec<(String, i32)> = Vec::new();
        let mut hits: HashMap<String, Vec<i32>> = HashMap::new();
        for (pid, fraction) in caught {
            let Some(classes) = self.party_classes.get(&pid).cloned() else { continue };
            let levels: Vec<i32> = self
                .run
                .runs
                .iter()
                .find(|r| r.player_id == pid)
                .map(|r| r.hero_levels.clone())
                .unwrap_or_default();
            let Some(hp) = self.hero_hp.get_mut(&pid) else { continue };
            let mut taken = vec![0; hp.len()];
            for (slot, cur) in hp.iter_mut().enumerate() {
                if *cur <= 0 {
                    continue;
                }
                let class = classes.get(slot).copied().unwrap_or(CharacterClass::Explorer);
                let level = levels.get(slot).copied().unwrap_or(1).max(1);
                let max = meld_run::max_hp_at_level(class, level, &balance);
                let dmg = ((max as f64) * fraction).round().max(1.0) as i32;
                taken[slot] = dmg.min(*cur);
                *cur = (*cur - dmg).max(0);
                if *cur == 0 {
                    // The weather is the other thing that kills a hero with no battle
                    // to end it (GR-2).
                    fell.push((pid.clone(), slot as i32));
                }
            }
            if hp.iter().all(|h| *h <= 0) {
                dead.push(pid.clone());
            }
            hits.insert(pid, taken);
        }
        self.charge_non_battle_falls(&fell);

        let members: Vec<String> = self.run.runs.iter().map(|r| r.player_id.clone()).collect();
        for pid in &members {
            out.push(out_msg(
                pid,
                &ww::Shifted {
                    generation: roll.generation,
                    inner_radius: outcome.inner_radius,
                    outer_radius: outcome.outer_radius,
                    arc_center: outcome.arc_center,
                    arc_half: outcome.arc_half,
                    // ⚠️ **WITHOUT THIS THE GROUND NEVER CHANGES.** A cell's biome is
                    // derived from the seed on both sides of the wire, so the only thing
                    // that can move the floor is the delta.
                    repaints: outcome.repaints.clone(),
                    biome: outcome.biome.clone(),
                    from_biome: from.clone(),
                    wiped: outcome.wiped.clone(),
                    damage: hits.get(pid).cloned().unwrap_or_default(),
                },
            ));
        }
        // Re-send the retiled sections' GEOMETRY (peaks, and everything the client replaces
        // a section from). ⚠️ This is NOT what repaints the biome — the comment here used to
        // claim it was, on the grounds that the client keys its ground off per-section radius
        // rings. `WG-7` made a cell's biome analytic instead, so the retile moves mountains
        // and the floor's THEME comes from `Shifted::repaints` above.
        let (rh, cl) = (self.arena.radial_half(), self.arena.corridor_lateral());
        for &i in &outcome.sections {
            let Some(area) = self.arena.areas.get(i) else { continue };
            // ⚠️ EVERYTHING this ring holds rides with the retile, not just its new
            // mountains. The client REPLACES a section's geometry from this message, so an
            // empty field DELETES what is still standing there — and a Shift re-cuts
            // topography, never the coastline or the water table (a continent does not
            // wander, and keeping the shore out of the churn is what keeps §W5's replay two
            // integers). The peaks are the one part the Shift actually re-rolls, so they come
            // from the outcome; the rest is re-read from the arena unchanged.
            let mut geom = SectionGeometry::for_band(&self.arena, area.start_x, area.end_x);
            if let Some((_, p)) = outcome.peaks.iter().find(|(n, _)| *n == i) {
                geom.peaks = p.clone();
            }
            let msg = terrain_section_msg(area, Vec::new(), rh, cl, geom);
            for pid in &members {
                out.push(out_msg(pid, &msg));
            }
        }
        // Anyone the new land was strewn on top of has already been walked to the
        // region's entry; correct their client so it snaps there instead of sliding
        // across the map chasing an authoritative position it never agreed to.
        for (pid, to) in &outcome.moved {
            let seq = self.arena.avatar(pid).map(|a| a.last_input_seq).unwrap_or(0);
            out.push(out_msg(
                pid,
                &wm::PositionCorrection { position: *to, last_input_seq: seq },
            ));
        }
        for pid in dead {
            out.extend(self.world_death(&pid));
        }
        out
    }

    /// Auto-collect ground loot (creature-skirmish drops) for every active player
    /// standing on it, banking each into the run backpack and reporting the change.
    fn collect_ground_loot(&mut self) -> Vec<Outgoing> {
        let mut out = Vec::new();
        let inst = &mut *self;
        let players: Vec<String> = inst.run.runs.iter().map(|r| r.player_id.clone()).collect();
        for pid in players {
            // The avatar at the dungeon door is not where the player is.
            if inst.dungeon_of(&pid).is_some() {
                continue;
            }
            // Recall Blade, pointed at the ground: a Rift Knight's loot comes to hand
            // through a micro-portal instead of being walked over.
            let reach = inst.perks_for(&pid).rift_knight_recall_radius as f64;
            let drops = inst.arena.collect_loot_within(&pid, reach);
            if drops.is_empty() {
                continue;
            }
            let mut changes = Vec::new();
            for d in drops {
                let item = ItemStack {
                    item_id: Uuid::now_v7().to_string(),
                    item_kind: d.kind.clone(),
                    quantity: 1,
                    insurance: None,
                };
                if let Some(r) = inst.run.run_mut(&pid) {
                    r.backpack.push(item.clone());
                }
                changes.push(wr::BackpackChange {
                    item,
                    delta: "added".to_string(),
                    cause: format!("pickup:{}", d.kind),
                });
            }
            out.push(out_msg(
                &pid,
                &wr::BackpackUpdate { changes, chits_delta: 0, gear_added: Vec::new() },
            ));
        }
        out
    }

    fn gauge_update_msgs(&self, slot: &BattleSlot) -> Vec<Outgoing> {
        // Borrow each fighter's cached wire-status list rather than cloning it, so
        // this per-tick, per-battle broadcast allocates nothing for statuses. These
        // borrowing structs serialize byte-identically to `wb::GaugeEntry` /
        // `wb::GaugeUpdate` (same field names + snake_case), so the wire is unchanged.
        #[derive(serde::Serialize)]
        struct GaugeEntryRef<'a> {
            combatant_id: &'a str,
            gauge: f64,
            hp: i32,
            statuses: &'a [String],
        }
        #[derive(serde::Serialize)]
        struct GaugeUpdateRef<'a> {
            battle_id: &'a str,
            server_tick: i64,
            combatants: Vec<GaugeEntryRef<'a>>,
        }
        let combatants: Vec<GaugeEntryRef> = slot
            .battle
            .gauge_views()
            .map(|(combatant_id, gauge, hp, statuses)| GaugeEntryRef {
                combatant_id,
                gauge,
                hp,
                statuses,
            })
            .collect();
        let msg = GaugeUpdateRef {
            battle_id: &slot.battle_id,
            server_tick: slot.battle.tick_count() as i64,
            combatants,
        };
        // The audience funnel, not a second copy of the party filter: this used to
        // re-derive "who is in this battle" inline, which is exactly how a watcher ends
        // up receiving every message EXCEPT the one that moves the gauges — a feed that
        // reads as the fight having frozen.
        let who = self.audience_of(slot);
        broadcast_ser(who.iter().map(String::as_str), wb::GaugeUpdate::TYPE, &msg)
    }

    /// Translate one battle's engine events into wire messages, handling its
    /// terminal outcome. `battle_id` scopes every message + member lookup to that
    /// battle (concurrent battles each get their own event stream).
    fn emit_battle_events(
        &mut self,
        battle_id: &str,
        events: Vec<BattleEvent>,
    ) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        let mut out = Vec::new();
        let mut effects: Vec<WorldEffect> = Vec::new();
        for ev in events {
            match ev {
                BattleEvent::TurnReady { combatant_id } => {
                    let is_player = self
                        .battle_by_id(battle_id)
                        .map(|s| s.combatant_player.contains_key(&combatant_id))
                        .unwrap_or(false);
                    let timeout_at = if is_player {
                        Some(now_ms() + self.balance.battle.turn_timeout_ms)
                    } else {
                        None
                    };
                    let members = self.audience_of_battle(battle_id);
                    out.extend(broadcast(
                        members.iter().map(String::as_str),
                        &wb::TurnReady {
                            battle_id: battle_id.to_string(),
                            combatant_id: combatant_id.clone(),
                            timeout_at,
                        },
                    ));
                }
                BattleEvent::TelegraphStarted {
                    combatant_id,
                    callout_text,
                    executes_at_tick,
                } => {
                    let members = self.audience_of_battle(battle_id);
                    out.extend(broadcast(
                        members.iter().map(String::as_str),
                        &wb::TelegraphStarted {
                            battle_id: battle_id.to_string(),
                            combatant_id,
                            callout_text,
                            executes_at_tick: executes_at_tick as i64,
                        },
                    ));
                }
                BattleEvent::Stolen {
                    victim_player_id,
                    kind,
                } => {
                    self.apply_steal(&victim_player_id, kind);
                }
                // CR-11: a pack leader spent its turn calling, and the engine — which has
                // no idea what is standing in the overworld — reported the fact. Deciding
                // who is close enough to answer is this side's job, exactly as it is for a
                // Shifter's theft above.
                BattleEvent::Howled { combatant_id } => {
                    out.extend(self.answer_the_call(battle_id, &combatant_id));
                }
                // A Shifter picked a creature's pocket. The engine reported the theft;
                // deciding what a creature was carrying is this side's job (economy
                // and loot live here, and the engine stays pure).
                BattleEvent::Pilfered {
                    thief_player_id,
                    victim_combatant_id,
                } => {
                    out.extend(self.apply_pilfer(&thief_player_id, &victim_combatant_id));
                }
                BattleEvent::Resolved(res) => {
                    // An Insight Mote's XP is banked HERE, not in the engine: the
                    // battle has no notion of persistent progression, so it reports an
                    // `insight` status and this side pays it. Without this the mote
                    // was drunk, consumed, and did nothing at all.
                    out.extend(self.bank_insight(battle_id, &res));
                    // A successful flee is the other way past a creature, so the board
                    // counts it rather than hiding it — running is a tactic, not a failure.
                    if res.flee_success == Some(true) {
                        // Fighters, not the audience: watching someone else run away is
                        // not a flee of your own, and the board records what YOU did.
                        let who: Vec<String> = self.fighters_of_battle(battle_id);
                        for r in self.run.runs.iter_mut() {
                            if who.contains(&r.player_id) {
                                r.flees += 1;
                            }
                        }
                    }
                    let members = self.audience_of_battle(battle_id);
                    let msg = resolved_msg(battle_id, &res);
                    out.extend(broadcast(members.iter().map(String::as_str), &msg));
                }
                BattleEvent::Ended { outcome } => {
                    // DG-3b(3/n): capture dungeon context + members BEFORE the slot is
                    // torn down, so we can fix up dungeon state after (guarded — a
                    // `None` dungeon tag leaves overworld battles byte-identical).
                    let dctx = self.battle_by_id(battle_id).and_then(|s| s.dungeon.clone());
                    let members = if dctx.is_some() {
                        self.fighters_of_battle(battle_id)
                    } else {
                        Vec::new()
                    };
                    let (bout, beff) = self.handle_battle_end(battle_id, outcome);
                    out.extend(bout);
                    effects.extend(beff);
                    if let Some(d) = dctx {
                        if outcome == BattleOutcome::Victory {
                            // AD-4: and if the door was keeping someone's MARK, the
                            // contract is finished — for its owner, whoever else swung.
                            if !d.bounty.is_empty() {
                                if let Some(owner) = self
                                    .bounties
                                    .iter()
                                    .find(|(_, specs)| specs.iter().any(|(id, _)| *id == d.bounty))
                                    .map(|(pid, _)| pid.clone())
                                {
                                    effects.push(WorldEffect::BountyFelled {
                                        player_id: owner,
                                        bounty_id: d.bounty.clone(),
                                        mark: d.mark_boss.clone(),
                                    });
                                }
                            }
                        }
                        out.extend(self.finish_dungeon_battle(&members, outcome, d));
                    }
                }
            }
        }
        (out, effects)
    }

    /// Apply a monster's connected `steal` effect to the victim's run (spec §2):
    /// chits lose `steal_chits_fraction`; a consumable/material steal takes one
    /// unit of the first matching backpack stack. Silently a no-op when the
    /// pockets are empty — the shout still happened.
    /// Pay out an Insight Mote: the engine reports an `insight` status on the hero
    /// that drank it, and the XP is banked here, where persistent progression lives.
    ///
    /// The mote is the one consumable whose whole effect is progression, so without
    /// this it was drunk, consumed, and did nothing — `insight_mote_xp` was dead
    /// config and the status was a label with no payout behind it.
    fn bank_insight(&mut self, battle_id: &str, res: &meld_battle::Resolution) -> Vec<Outgoing> {
        let xp = self.balance.consumable.insight_mote_xp;
        if xp <= 0 {
            return Vec::new();
        }
        let drinkers: Vec<String> = res
            .effects
            .iter()
            .filter(|e| e.status.as_deref() == Some("insight"))
            .map(|e| e.target_id.clone())
            .collect();
        if drinkers.is_empty() {
            return Vec::new();
        }
        // Resolve who drank before touching the runs — the battle slot and the runs
        // live on the same actor, so the lookup has to finish first.
        let Some(slot) = self.battle_by_id(battle_id) else {
            return Vec::new();
        };
        let mut owed: Vec<(String, usize, usize)> = Vec::new();
        for cid in drinkers {
            let Some(pid) = slot.combatant_player.get(&cid) else {
                continue;
            };
            let Some(cids) = slot.player_combatants.get(pid) else {
                continue;
            };
            if let Some(hero_slot) = cids.iter().position(|c| *c == cid) {
                owed.push((pid.clone(), hero_slot, cids.len().max(1)));
            }
        }
        let balance = self.balance.clone();
        let mut level_ups: Vec<Advanced> = Vec::new();
        let mut cured: Vec<(String, usize)> = Vec::new();
        for (pid, hero_slot, size) in owed {
            if let Some(r) = self.run.runs.iter_mut().find(|r| r.player_id == pid) {
                let old = r.run_level;
                let hero_before = r.hero_level(hero_slot);
                // A mote is drunk by ONE hero and is not an encounter, so it pays out
                // WHOLE: one share, whatever the party size.
                if r.award_hero_xp(hero_slot, 1, size, xp, &balance) > 0 {
                    level_ups.push(Advanced {
                        player: pid.clone(),
                        run_from: old,
                        run_to: r.run_level,
                        slot: hero_slot,
                        hero_from: hero_before,
                        hero_to: r.hero_level(hero_slot),
                    });
                    cured.push((pid.clone(), hero_slot));
                }
            }
        }
        // Collected rather than cleared in the loop above: that loop holds `self.run`.
        for (pid, hero_slot) in cured {
            self.cure_on_level_up(&pid, hero_slot);
        }
        let mut out = Vec::new();
        for a in level_ups {
            let (pid, old, new) = (a.player, a.run_from, a.run_to);
            let heroes = self.hero_level_ups(&pid, &[(a.slot, a.hero_from, a.hero_to)]);
            out.push(out_msg(
                &pid,
                &wr::LevelUp { new_run_level: new, levels_gained: new - old, heroes },
            ));
            let party = self.party_views(&pid);
            let (synergies, combos) = self.party_depth(&pid);
            let abilities = self.party_ability_views(&pid);
            out.push(out_msg(&pid, &wr::Party { heroes: party, synergies, combos, abilities }));
        }
        out
    }

    /// The Shifter's side of a theft: chits scaled off where the creature was met,
    /// and a chance at whatever it was carrying. The engine reports that a pocket was
    /// picked; what was in it is decided here, next to the rest of the economy.
    /// `CR-11`: creatures answer a pack leader's CALL, walking into a fight already in
    /// progress.
    ///
    /// The enemy-side mirror of [`Self::join_battle`], and it goes through the same door:
    /// `Battle::join`, which never rescales what is already in the fight. Everything a
    /// creature carries into battle is built by the one shared `meld_run::enemy_fighters`,
    /// so a called creature is not a second, thinner kind of enemy — it arrives with its
    /// wound, its rank, its pack role, its kit and its resistances like anything else.
    ///
    /// Nothing here is sized to the party, because nothing anywhere is: a creature arrives
    /// with the health the world holds for it, the same as the one that called it.
    fn answer_the_call(&mut self, battle_id: &str, caller_combatant: &str) -> Vec<Outgoing> {
        // Which overworld creature is that combatant? A dungeon boss has no
        // `monster_combatants` at all (it is assembled for the fight rather than standing
        // in the arena), so there is nothing out there to call and nothing to do.
        let Some((caller_entity, group_base)) =
            self.battle_by_id(battle_id).and_then(|s| {
                let eid = s
                    .monster_combatants
                    .iter()
                    .find(|(_, cid)| cid.as_str() == caller_combatant)
                    .map(|(eid, _)| eid.clone())?;
                Some((eid, s.battle.next_group_id()))
            })
        else {
            return Vec::new();
        };
        let answering = self.arena.answer_the_call(&self.balance, &caller_entity);
        if answering.is_empty() {
            return Vec::new();
        }
        // Mint a combatant id per arriving creature, then build them all through the shared
        // assembly. Held as owned spawns first because `enemy_fighters` borrows the arena
        // and the joins below mutate it.
        let arrivals: Vec<(meld_world::MonsterSpawn, String)> = answering
            .iter()
            .filter_map(|eid| {
                self.arena
                    .monster_by_id(eid)
                    .map(|m| (m.clone(), Uuid::now_v7().to_string()))
            })
            .collect();
        if arrivals.is_empty() {
            return Vec::new();
        }
        let members: Vec<meld_run::EnemyMember> =
            arrivals.iter().map(|(m, cid)| (m, cid.clone())).collect();
        let fighters = meld_run::enemy_fighters(&members, &self.balance, group_base);

        let Some(slot) = self.battle_by_id_mut(battle_id) else {
            return Vec::new();
        };
        let joined = slot.battle.join(fighters);
        for (m, cid) in &arrivals {
            slot.monster_ids.push(m.entity_id.clone());
            // The wound write-back needs the bridge for these too, or a creature that
            // ANSWERED and then survived a flee walks away healed (`CR-2`).
            slot.monster_combatants.insert(m.entity_id.clone(), cid.clone());
        }
        // Out of the roam and into the fight, the same lock the touched group takes.
        for (m, _) in &arrivals {
            if let Some(w) = self.arena.monster_by_id_mut(&m.entity_id) {
                w.in_battle = true;
            }
        }
        tracing::info!(
            battle_id = %battle_id,
            called_by = %caller_entity,
            answered = arrivals.len(),
            "pack reinforcements answered a call"
        );
        let members = self.audience_of_battle(battle_id);
        broadcast(
            members.iter().map(String::as_str),
            &wb::Reinforcements {
                battle_id: battle_id.to_string(),
                called_by: caller_combatant.to_string(),
                joining_enemies: joined,
            },
        )
    }

    /// For a player who was not there to hear it.
    fn trial_so_far(&self, battle_id: &str, player_id: &str) -> Option<Outgoing> {
        match self.battle_by_id(battle_id)?.battle.trial_opening()? {
            BattleEvent::TelegraphStarted { combatant_id, callout_text, executes_at_tick } => Some(out_msg(
                player_id,
                &wb::TelegraphStarted {
                    battle_id: battle_id.to_string(),
                    combatant_id,
                    callout_text,
                    executes_at_tick: executes_at_tick as i64,
                },
            )),
            BattleEvent::Resolved(res) => Some(out_msg(player_id, &resolved_msg(battle_id, &res))),
            _ => None,
        }
    }

    fn trial_arrivals(&mut self, battle_id: &str) -> Vec<Outgoing> {
        let Some((called_by, joining_enemies)) =
            self.battle_by_id_mut(battle_id).and_then(|s| s.battle.take_trial_arrivals())
        else {
            return Vec::new();
        };
        let members = self.audience_of_battle(battle_id);
        let battle_id = battle_id.to_string();
        broadcast(
            members.iter().map(String::as_str),
            &wb::Reinforcements { battle_id, called_by, joining_enemies },
        )
    }

    fn apply_pilfer(&mut self, thief: &str, victim_combatant: &str) -> Vec<Outgoing> {
        let b = &self.balance;
        // Size the haul off the creature's own tier — a deep theft is worth the trip.
        let dist = self
            .arena
            .monsters
            .iter()
            .find(|m| m.entity_id == victim_combatant)
            .map(|m| m.position.distance_floor())
            .unwrap_or(0);
        let tier = meld_world::Scaling::new(b).tier(dist);
        let chits = b.battle.shifter_steal_chits_per_tier * (tier + 1);
        let roll = roll_unit(self.arena.seed ^ hash_str(thief) ^ hash_str(victim_combatant));
        let take_material = roll < b.battle.shifter_steal_material_chance;
        let material = take_material
            .then(|| meld_world::combat_material_for_biome(dist))
            .map(|m| m.to_string());
        let Some(r) = self.run.run_mut(thief) else {
            return Vec::new();
        };
        r.chits += chits;
        let mut added = Vec::new();
        if let Some(kind) = material {
            let item = ItemStack {
                item_id: Uuid::now_v7().to_string(),
                item_kind: kind,
                quantity: 1,
                insurance: None,
            };
            if r.try_carry(item.clone(), b) {
                added.push(wr::BackpackChange {
                    item,
                    delta: "added".to_string(),
                    cause: "pilfered".to_string(),
                });
            }
        }
        vec![out_msg(
            thief,
            &wr::BackpackUpdate {
                changes: added,
                chits_delta: chits,
                gear_added: Vec::new(),
            },
        )]
    }

    fn apply_steal(&mut self, victim: &str, kind: meld_proto::abilities::StealTargetKind) {
        use meld_proto::abilities::StealTargetKind as K;
        let frac = self.balance.battle.steal_chits_fraction;
        let Some(r) = self.run.run_mut(victim) else {
            return;
        };
        match kind {
            K::Chits => {
                let taken = (((r.chits as f64) * frac).ceil() as i64).clamp(0, r.chits);
                r.chits -= taken;
            }
            K::Consumable | K::Material => {
                // The registry decides what a consumable is, so a new potion is
                // never silently treated as a crafting material.
                let is_consumable = |k: &str| {
                    k == "town_portal" || meld_proto::consumables::is_consumable(k)
                };
                let want_consumable = matches!(kind, K::Consumable);
                // Lift a potion off a HERO before going through the bag: a pouch is what
                // is on their person, and after the bag/pouch split it is where the
                // party's potions actually live — a bag-only steal would mostly miss.
                if want_consumable {
                    for pouch in r.pouches.iter_mut() {
                        if let Some(stack) = pouch
                            .iter_mut()
                            .find(|s| s.quantity > 0 && is_consumable(&s.item_kind))
                        {
                            stack.quantity -= 1;
                            pouch.retain(|s| s.quantity > 0);
                            return;
                        }
                    }
                }
                if let Some(stack) = r
                    .backpack
                    .iter_mut()
                    .find(|s| s.quantity > 0 && is_consumable(&s.item_kind) == want_consumable)
                {
                    stack.quantity -= 1;
                }
                r.backpack.retain(|s| s.quantity > 0);
            }
        }
    }

    /// The players (across every merged party) currently in a given battle.
    /// [`Self::audience_of`] by battle id — the fan-out list for every battle message.
    fn audience_of_battle(&self, battle_id: &str) -> Vec<String> {
        match self.battle_by_id(battle_id) {
            Some(slot) => self.audience_of(slot),
            None => Vec::new(),
        }
    }

    /// [`Self::fighters_of`] by battle id — for the things only a fighter earns.
    fn fighters_of_battle(&self, battle_id: &str) -> Vec<String> {
        match self.battle_by_id(battle_id) {
            Some(slot) => self.fighters_of(slot),
            None => Vec::new(),
        }
    }

    fn handle_battle_end(
        &mut self,
        battle_id: &str,
        outcome: BattleOutcome,
    ) -> (Vec<Outgoing>, Vec<WorldEffect>) {
        let mut out = Vec::new();
        let mut effects: Vec<WorldEffect> = Vec::new();
        let mut leveled: Vec<String> = Vec::new();
        // (player_id, old_run_level, new_run_level) for anyone who leveled up this
        // victory — drives the classic per-hero stat-gain screen.
        let mut level_ups: Vec<(String, i32, i32)> = Vec::new();
        // (player, hero slot, from, to) per hero that actually ROSE. The stat-gain cards
        // are built from this, so a hero that fell — which earns nothing — gets none.
        let mut hero_rises: Vec<(String, usize, i32, i32)> = Vec::new();
        let balance = self.balance.clone();
        // `self` IS the world now; reborrow it for the world-state block below so
        // the Router-scoped tail (effects, level-up party refresh) can use `self`
        // once this borrow ends (as `collect_ground_loot` does).
        let inst = &mut *self;
        let Some(bidx) = inst.battles.iter().position(|b| b.battle_id == battle_id) else {
            return (out, effects);
        };
        let monster_ids = inst.battles[bidx].monster_ids.clone();
        let battle_pos = inst.battles[bidx].pos;
        let delve_pay = inst.battles[bidx].dungeon.as_ref().and_then(|d| d.pay);
        // Combined XP for the whole encounter (touched creature + its group): each
        // creature's own fixed `xp_reward`, summed, and nothing else. It is not scaled by
        // the party facing it, because neither is the creature — a fixed pool divided among
        // the heroes still standing is what makes XP per hero per unit of real time the same
        // at every party size, with only the fight LENGTH moving.
        let xp_reward: i64 = monster_ids
            .iter()
            .filter_map(|id| inst.arena.monster_by_id(id))
            .map(|m| m.xp_reward)
            .sum::<i64>()
            + delve_pay.map_or(0, |p| p.xp);
        // The toughest thing in the encounter is what a hero learns from, and what
        // `xp_after_level_gap` weighs its own level against.
        let encounter_level: i32 = monster_ids
            .iter()
            .filter_map(|id| inst.arena.monster_by_id(id))
            .map(|m| m.level)
            .max()
            .unwrap_or_else(|| delve_pay.map_or(1, |p| p.level));
        tracing::info!(battle_id = %battle_id, ?outcome, "battle ended");
        // The outcome applies to every party merged into THIS battle (raid).
        let bp = inst.battles[bidx].parties.clone();
        let members: Vec<String> = inst
            .run
            .runs
            .iter()
            .filter(|r| bp.contains(&r.party_id))
            .map(|r| r.player_id.clone())
            .collect();

        // Persist each participant's per-hero HP so wounds carry to the next
        // encounter (no free heal between fights). Read from the battle before its
        // slot is dropped below. (Disjoint field borrows: `battles` vs `hero_hp`.)
        //
        // `falls` is collected here and queued after the loop: the DB write needs
        // `self.db_writes` while `inst` still holds the instance borrow.
        let mut falls: Vec<(String, i32, u32)> = Vec::new();
        for pid in &members {
            if let (Some(cids), Some(hps)) =
                (inst.battles[bidx].player_combatants.get(pid), inst.hero_hp.get_mut(pid))
            {
                for (slot, cid) in cids.iter().enumerate() {
                    if let (Some(hp), Some(slot_hp)) =
                        (inst.battles[bidx].battle.combatant_hp(cid), hps.get_mut(slot))
                    {
                        *slot_hp = hp;
                    }
                }
                // ⚠️ **AN AFFLICTION ENDS WITH THE FIGHT IT WAS TAKEN IN (owner's call).**
                // Wounds still carry — that is the line above — but poison, web, chill and
                // the rest are wiped when the bell goes.
                //
                // This REVERSES the older rule, deliberately and on the owner's instruction
                // after play. That rule ("no free cleanse between fights any more than a free
                // heal") is a good argument on paper, and in the hand it played as: take
                // venom in a fight you won, carry it out with no antidote in the bag, and
                // watch the hero die on the walk home with nothing to do about it. A
                // condition you cannot answer is not a decision, it is a delayed loss — and
                // the cures that were supposed to answer it (`CN`: Poultice, Sanctuary,
                // Panacea) are not reliably in reach at the depth this bites.
                //
                // The run-side store stays, because it is what a CURE writes through and what
                // a dungeon trap's lingering venom would use; it is simply no longer fed from
                // the end of a battle. Clearing rather than leaving it stale matters: the
                // entry outlives the fight, so a hero who walked out of a poisoned fight last
                // time would otherwise be re-poisoned at the start of the next one.
                inst.hero_afflictions.remove(pid);
                // Every hero that FELL in this fight owes the durability tax on its own
                // kit (GR-2). Counted by the engine per fall rather than read off the
                // end state, so a hero raised and killed again pays twice and a hero
                // who was already down pays nothing. Charged whatever the outcome:
                // falling is what costs you, not losing.
                falls.extend(cids.iter().enumerate().filter_map(|(slot, cid)| {
                    let n = inst.battles[bidx].battle.combatant_falls(cid);
                    (n > 0).then(|| (pid.clone(), slot as i32, n))
                }));
            }
        }

        // The same falls, shaped for the player rather than for the DB: what this fight
        // cost each of THEIR heroes, ready to ride out on `battle.ended`. Built here so
        // every outcome arm reports it — a hero that fell in a fight you won, fled from
        // or lost went down all the same.
        let per_fall = inst.balance.loot.durability_loss_per_fall;
        let mut worn: HashMap<String, Vec<wb::GearWorn>> = HashMap::new();
        for (pid, slot, n) in &falls {
            let hero_name = inst
                .hero_names
                .get(pid)
                .and_then(|names| names.get(*slot as usize))
                .cloned()
                .unwrap_or_else(|| generated_hero_name(pid, *slot as usize));
            // The other half of what a fall costs: the EPHEMERAL kit that hero was wearing
            // burns with it. Insured gear pays durability and can be repaired; ephemeral
            // gear is gone, which is exactly what its extra affixes are priced against.
            // Taken from the RUN, because gear found this dive does not reach the `gear`
            // table until extraction — the piece it matters most for lives only here.
            let ephemeral_burned = inst
                .run
                .runs
                .iter_mut()
                .find(|r| &r.player_id == pid)
                .map(|r| r.burn_equipped_ephemeral(*slot))
                .unwrap_or_default();
            worn.entry(pid.clone()).or_default().push(wb::GearWorn {
                hero_slot: *slot,
                hero_name,
                falls: *n,
                durability_lost: per_fall.saturating_mul(*n as i32),
                ephemeral_burned,
            });
        }

        let mut dead: Vec<String> = Vec::new();
        // Filled by the victory arm; drained after `inst`'s borrow ends, because ending the
        // run needs `&mut self` and the arm still holds the instance.
        let mut end_fight_winners: Vec<String> = Vec::new();

        match outcome {
            BattleOutcome::Victory => {
                // Was this THE END FIGHT? Asked before the corpses are cleared, because
                // the encounter class lives on the creature and is gone a line later.
                let was_end_fight = monster_ids.iter().any(|id| {
                    inst.arena
                        .monster_by_id(id)
                        .is_some_and(|m| m.encounter_class == "world_end")
                });
                // The whole encounter is cleared from the overworld (prune_defeated
                // then reclaims these corpses at the end of the tick).
                for id in &monster_ids {
                    if let Some(m) = inst.arena.monster_by_id_mut(id) {
                        m.defeated = true;
                        m.in_battle = false;
                    }
                }

                // Award XP to every participant; note who leveled so we can refresh
                // their party panel (stats change on level-up).
                // Snapshot what the per-hero award needs before the runs are borrowed
                // mutably: who is still standing, and which class each slot is.
                let hero_hp_snapshot = inst.hero_hp.clone();
                let party_classes_snapshot = inst.party_classes.clone();
                // XP goes to each hero that is still STANDING, at its own ladder: a
                // hero that fell earns nothing from the fight it did not finish, and
                // the hero doing the killing is the one that gets stronger.
                let mut class_bests: Vec<(String, String, i32)> = Vec::new();
                // Who advanced, so their conditions can be lifted once the run borrow ends.
                let mut cured: Vec<(String, usize)> = Vec::new();
                let run_level_before: Vec<(String, i32)> = inst
                    .run
                    .runs
                    .iter()
                    .filter(|r| bp.contains(&r.party_id))
                    .map(|r| (r.player_id.clone(), r.run_level))
                    .collect();
                // HOW it was won, per party — asked here because `hero_hp` has just been
                // overwritten with the END state and the creatures are marked defeated a
                // few lines up, so both facts are gone a moment later.
                let bonus_mult: HashMap<String, (f64, Vec<wb::XpBonus>)> = inst.battles[bidx]
                    .opened
                    .iter()
                    .map(|(pid, o)| {
                        // ⚠️ **FLAWLESS IS COUNTED, NOT INFERRED FROM THE END STATE.** It
                        // used to compare the party's HP at the bell against its HP at the
                        // end, which is a NET figure: every point healed back hid a point
                        // taken, so a potion, a mender's row, a Regen boon or the
                        // Resonant's innate `mender_regen` turned a fight that drew blood
                        // into an untouched one — and a party that ended a fight above the
                        // wounds it walked in with collected the bonus on the way out. The
                        // engine now counts the loss where it happens
                        // (`combatant_damage_taken`), the same way `falls` is counted for
                        // the durability tax and for the same reason.
                        //
                        // NO COMBATANTS, NO BONUS. A party we cannot see the hits for is
                        // not a party we watched take none, so this fails closed.
                        let hurt: Option<i32> = inst.battles[bidx]
                            .player_combatants
                            .get(pid)
                            .map(|cids| {
                                cids.iter()
                                    .map(|c| {
                                        inst.battles[bidx].battle.combatant_damage_taken(c)
                                    })
                                    .sum()
                            });
                        let mut mult = 1.0;
                        let mut lines = Vec::new();
                        if o.hp > 0 && hurt == Some(0) {
                            mult += balance.runs.xp_bonus_flawless;
                            lines.push(wb::XpBonus {
                                label: "FLAWLESS".to_string(),
                                pct: (balance.runs.xp_bonus_flawless * 100.0).round() as i32,
                            });
                        }
                        if o.foes > o.heroes && o.heroes > 0 {
                            mult += balance.runs.xp_bonus_outnumbered;
                            lines.push(wb::XpBonus {
                                label: "OUTNUMBERED".to_string(),
                                pct: (balance.runs.xp_bonus_outnumbered * 100.0).round() as i32,
                            });
                        }
                        (pid.clone(), (mult, lines))
                    })
                    .collect();
                // What each party actually banked, and the shape of it, for the tally.
                // The message used to report the encounter's RAW pool — before the split
                // across standing heroes and before the level gap — so the number on the
                // screen was one nobody received.
                let mut banked: HashMap<String, (i64, i64, i64, Vec<wb::XpBonus>)> =
                    HashMap::new();
                for r in inst.run.runs.iter_mut().filter(|r| bp.contains(&r.party_id)) {
                    let hps = hero_hp_snapshot.get(&r.player_id).cloned().unwrap_or_default();
                    let comp = party_classes_snapshot
                        .get(&r.player_id)
                        .cloned()
                        .unwrap_or_default();
                    let size = comp.len().max(hps.len());
                    // The encounter is a POOL divided among whoever is still STANDING
                    // when it ends. Three heroes down means the survivor banks the whole
                    // thing — a fight that nearly killed you should be worth what it
                    // cost. Dividing by the full party instead simply evaporated the
                    // fallen heroes' shares.
                    let standing = hps.iter().filter(|hp| **hp > 0).count().max(1);
                    for (slot, hp) in hps.iter().enumerate() {
                        if *hp <= 0 {
                            continue;
                        }
                        // Each hero weighs the encounter against ITS OWN level, so the
                        // one that has fallen behind still learns from ground the rest
                        // of the party has outgrown.
                        let gapped = meld_run::xp_after_level_gap(
                            xp_reward,
                            encounter_level,
                            r.hero_level(slot),
                            &balance,
                        );
                        let fallback = (1.0, Vec::new());
                        let (mult, lines) = bonus_mult.get(&r.player_id).unwrap_or(&fallback);
                        let paid = ((gapped as f64) * mult).round() as i64;
                        {
                            let share = (standing as i64).max(1);
                            let e = banked
                                .entry(r.player_id.clone())
                                .or_insert_with(|| (0, 0, 0, lines.clone()));
                            e.0 += xp_reward / share;
                            e.1 += gapped / share;
                            e.2 += paid / share;
                        }
                        let hero_before = r.hero_level(slot);
                        if r.award_hero_xp(slot, standing, size, paid, &balance) > 0 {
                            // THIS hero's own rise, for its own card. A fallen hero never
                            // reaches here (the `hp <= 0` skip above), which is what stops
                            // the game congratulating a corpse.
                            hero_rises.push((
                                r.player_id.clone(),
                                slot,
                                hero_before,
                                r.hero_level(slot),
                            ));
                            cured.push((r.player_id.clone(), slot));
                            if let Some(class) = comp.get(slot) {
                                class_bests.push((
                                    r.player_id.clone(),
                                    meld_run::class_key(*class).to_string(),
                                    r.hero_level(slot),
                                ));
                            }
                        }
                    }
                }
                for (pid, class, level) in class_bests {
                    let _ = inst.db_writes.send(DbWrite::ClassBest(pid, class, level));
                }
                // Going up a level CURES: the afflictions harvested off this battle a moment
                // ago are lifted from whichever heroes advanced on it, so a poison caught in
                // the fight you levelled on does not follow you down the road.
                for (pid, slot) in cured {
                    inst.cure_on_level_up(&pid, slot);
                }
                // CL-1 milestones from a won fight. Read off the creatures BEFORE
                // they leave the arena: what was in the encounter is what earns the
                // class, and a moment later there is nothing left to ask.
                let dungeon_boss = inst.battles[bidx].dungeon.as_ref().and_then(|d| d.boss);
                let mut felled_champion = dungeon_boss.is_some();
                let mut felled_rite = dungeon_boss == Some(DungeonBossKind::Risen);
                // AD-4 reads the same carcasses: what a hunt counts is the creature's
                // OWN kind and class, taken before the encounter leaves the arena.
                let mut felled: Vec<(String, String)> = Vec::new();
                for id in &monster_ids {
                    match inst.arena.monster_by_id(id).map(|m| m.encounter_class.as_str()) {
                        Some("elite") | Some("gatekeeper") => felled_champion = true,
                        Some("undead_rite") => felled_rite = true,
                        _ => {}
                    }
                    if let Some(m) = inst.arena.monster_by_id(id) {
                        felled.push((m.monster_kind.clone(), m.encounter_class.clone()));
                        // AD-4: a felled MARK finishes its contract, and it finishes it
                        // for its owner only — whoever else was swinging, the contract has
                        // one name on it.
                        if !m.bounty.is_empty() && !m.owner.is_empty() {
                            effects.push(WorldEffect::BountyFelled {
                                player_id: m.owner.clone(),
                                bounty_id: m.bounty.clone(),
                                mark: m.boss_kind.clone(),
                            });
                        }
                    }
                }
                if let Some(d) = inst.battles[bidx].dungeon.as_ref() {
                    felled.extend(d.felled.iter().cloned());
                }
                for r in inst.run.runs.iter().filter(|r| bp.contains(&r.party_id)) {
                    if dungeon_boss.is_some() {
                        effects.push(WorldEffect::Hunt {
                            player_id: r.player_id.clone(),
                            fact: HuntFact::DungeonCleared,
                        });
                    }
                    for (creature, class) in &felled {
                        effects.push(WorldEffect::Hunt {
                            player_id: r.player_id.clone(),
                            fact: HuntFact::Felled {
                                creature: creature.clone(),
                                class: class.clone(),
                            },
                        });
                    }
                    if felled_champion {
                        effects.push(WorldEffect::Milestone {
                            player_id: r.player_id.clone(),
                            milestone: meld_proto::unlocks::Milestone::EliteFelled,
                        });
                    }
                    if felled_rite {
                        effects.push(WorldEffect::Milestone {
                            player_id: r.player_id.clone(),
                            milestone: meld_proto::unlocks::Milestone::SurvivedUndeadRite,
                        });
                    }
                    // The party-slot bars: report the DEEPEST bar this party clears
                    // (most heroes simultaneously at a level), so one milestone can
                    // satisfy every rule it qualifies for.
                    for (heroes, level) in party_slot_bars(r) {
                        effects.push(WorldEffect::Milestone {
                            player_id: r.player_id.clone(),
                            milestone: meld_proto::unlocks::Milestone::HeroesReached {
                                heroes,
                                level,
                            },
                        });
                    }
                }
                // The headline level is `max(hero_levels)`, maintained by `award_hero_xp`
                // above — so a level-up is "did that push the best hero up", not a second
                // award. There used to be a `r.award_xp(xp_reward)` here as well: the run
                // kept its OWN xp pool and its own ladder, fed the FULL encounter XP while
                // each hero got the split share. So the banner announced level 3 off the run
                // pool while the party screen still read level 2 off the hero, and every
                // victory paid twice.
                for (pid, before) in run_level_before.iter() {
                    let Some(r) =
                        inst.run.runs.iter().find(|r| &r.player_id == pid && bp.contains(&r.party_id))
                    else {
                        continue;
                    };
                    if r.run_level <= *before {
                        continue;
                    }
                    let now = r.run_level;
                    leveled.push(pid.clone());
                    level_ups.push((pid.clone(), *before, now));
                    // A level-up tops up the LIVING and raises nobody: the dead
                    // come back on a Waking Salt, not on someone else's good
                    // fortune. (`hero_hp` at 0 is a fallen hero.)
                    if let (Some(classes), Some(hps)) =
                        (inst.party_classes.get(pid).cloned(), inst.hero_hp.get_mut(pid))
                    {
                        for (slot, (class, hp)) in classes.iter().zip(hps.iter_mut()).enumerate() {
                            if *hp > 0 {
                                // Each hero to ITS own level, not the party's best.
                                let lvl = inst
                                    .run
                                    .runs
                                    .iter()
                                    .find(|r| &r.player_id == pid)
                                    .map(|r| r.hero_level(slot))
                                    .unwrap_or(now);
                                *hp = meld_run::max_hp_at_level(*class, lvl, &balance);
                            }
                        }
                    }
                }
                for pid in &members {
                    if let Some(a) = inst.arena.avatar_mut(pid) {
                        a.state = "active".to_string();
                    }
                }
                // A nearby second monster shouldn't be able to pull the party straight
                // into another fight while the victory/loot summary is still on screen.
                let reentry_until = now_ms() + balance.world.battle_reentry_grace_ms;
                for pid in &members {
                    inst.battle_immune_until.insert(pid.clone(), reentry_until);
                }
                // Build per-member ended (own loot) + backpack update.
                let runs_snapshot: Vec<(String, i32, i64)> = inst
                    .run
                    .runs
                    .iter()
                    .filter(|r| bp.contains(&r.party_id))
                    .map(|r| (r.player_id.clone(), r.run_level, r.xp))
                    .collect();
                // Loot each participant: the biome's combat material (banked to
                // craft), depth-scaled chits, and — deep enough — red-chest gear
                // (economy.md S1; meld_world::roll_creature_loot). Seeded per kill
                // like the Town Portal roll (instance ⊕ player ⊕ clock).
                let loot_distance = delve_pay.map_or_else(|| battle_pos.distance_floor(), |p| p.distance);
                let monster_count = delve_pay.map_or(monster_ids.len() as i32, |p| p.count);
                // FS-4: the reward spike — the fattest encounter class among the felled
                // creatures drives the loot multiplier (gatekeeper > elite > standard).
                let loot_mult = monster_ids
                    .iter()
                    .filter_map(|id| inst.arena.monster_by_id(id))
                    .map(|m| match m.encounter_class.as_str() {
                        // The apex has to be the best SOURCE in the game, not just a
                        // guaranteed floor: `rolled_gear` (what the three insured pieces
                        // come from) deliberately cannot produce a unique or a set piece,
                        // so without a spike here the end fight was a worse source than a
                        // Gatekeeper standing in a pass at d300.
                        "world_end" => balance.encounters.end_fight_loot_mult,
                        "gatekeeper" => balance.encounters.gatekeeper_loot_mult,
                        "undead_rite" => balance.encounters.undead_rite_loot_mult,
                        "elite" => balance.encounters.elite_loot_mult,
                        _ => 1.0,
                    })
                    .fold(delve_pay.map_or(1.0, |p| p.loot_mult), f64::max);
                for (pid, run_level, _xp) in &runs_snapshot {
                    let loot = meld_world::roll_creature_loot(
                        &balance,
                        loot_distance,
                        monster_count,
                        loot_mult,
                        inst.arena.seed ^ hash_str(pid) ^ now_ms(),
                    );
                    let loot_item = ItemStack {
                        item_id: Uuid::now_v7().to_string(),
                        item_kind: loot.material.to_string(),
                        quantity: loot.material_qty,
                        insurance: None,
                    };
                    let potion_item = (!loot.potion.is_empty()).then(|| ItemStack {
                        item_id: Uuid::now_v7().to_string(),
                        item_kind: loot.potion.to_string(),
                        quantity: 1,
                        insurance: None,
                    });
                    // Any gear drop becomes a wire LootGear with a fresh server id
                    // (base == max durability at creation).
                    let gear_drops: Vec<LootGear> = loot
                        .gear
                        .iter()
                        .map(|g| LootGear {
                            gear_id: Uuid::now_v7().to_string(),
                            name: g.name.clone(),
                            rarity: g.rarity.clone(),
                            slot: g.slot.clone(),
                            class_key: g.class_key.clone(),
                            // The tier is decided by the ROLL, not the drop site.
                insurance: g.insurance,
                            tier: g.tier,
                            atk_bonus: g.atk_bonus,
                            def_bonus: g.def_bonus,
                            spd_bonus: g.spd_bonus,
                            base_max_durability: g.max_durability,
                            max_durability: g.max_durability,
                            equipped_hero_slot: None,
                            damage_modifiers: g.damage_modifiers.clone(),
                            family: g.family.clone(),
                            armor_weight: g.armor_weight.clone(),
                            affixes: g.affixes.clone(),
                            unique_key: g.unique_key.clone(),
                            set_key: g.set_key.clone(),
                        })
                        .collect();
                    // Record loot in the run so extraction can bank it.
                    let mut run_gear_snapshot = None;
                    if let Some(r) = inst.run.runs.iter_mut().find(|r| &r.player_id == pid) {
                        r.backpack.push(loot_item.clone());
                        if let Some(p) = &potion_item {
                            r.backpack.push(p.clone());
                        }
                        r.chits += loot.chits;
                        r.looted_gear.extend(gear_drops.iter().cloned());
                        if !gear_drops.is_empty() {
                            run_gear_snapshot = Some(r.looted_gear.clone());
                        }
                    }
                    // WHAT THIS PARTY BANKED, and the shape of it. The encounter's raw
                    // pool is not the award: it is split across the heroes still standing
                    // and then weighed against each one's own level, so reporting
                    // `xp_reward` here put a number on the screen nobody received.
                    let (base, gapped, final_xp, flat) =
                        banked.get(pid).cloned().unwrap_or((xp_reward, xp_reward, xp_reward, Vec::new()));
                    let mut bonuses = Vec::new();
                    if base > 0 {
                        let pct = (((gapped as f64 / base as f64) - 1.0) * 100.0).round() as i32;
                        if pct != 0 {
                            bonuses.push(wb::XpBonus {
                                label: if pct > 0 { "OUTMATCHED".into() } else { "OUTGROWN".into() },
                                pct,
                            });
                        }
                    }
                    bonuses.extend(flat);
                    let ended = wb::Ended {
                        battle_id: battle_id.to_string(),
                        outcome: BattleOutcome::Victory,
                        xp_awards: vec![wb::XpAward {
                            player_id: pid.clone(),
                            xp: final_xp,
                            run_level_after: *run_level,
                            base_xp: base,
                            bonuses,
                        }],
                        loot: [Some(loot_item.clone()), potion_item.clone()]
                            .into_iter()
                            .flatten()
                            .collect(),
                        chits_found: loot.chits,
                        gear_drops: gear_drops.clone(),
                        class_emblem_drops: vec![],
                        gatekeeper_cleared: false,
                        gear_worn: worn.get(pid).cloned().unwrap_or_default(),
                    };
                    out.push(out_msg(pid, &ended));
                    out.push(out_msg(
                        pid,
                        &wr::BackpackUpdate {
                            changes: [Some((loot_item, "battle_loot")), potion_item.map(|p| (p, "potion_drop"))]
                                .into_iter()
                                .flatten()
                                .map(|(item, cause)| wr::BackpackChange {
                                    item,
                                    delta: "added".to_string(),
                                    cause: cause.to_string(),
                                })
                                .collect(),
                            chits_delta: loot.chits,
                            gear_added: gear_drops,
                        },
                    ));
                    if let Some(gear) = run_gear_snapshot {
                        out.push(out_msg(pid, &wr::RunGear { gear }));
                    }
                    // A felled creature may drop a Town Portal, topping up the
                    // player's ability to extract (start with one, find more).
                    let roll = roll_unit(inst.arena.seed ^ hash_str(pid) ^ now_ms());
                    // A delve refuses a Town Portal, so nothing in one drops it.
                    let in_delve = inst
                        .dungeon_of(pid)
                        .and_then(|(key, _)| inst.dungeons.get(&key))
                        .is_some_and(|d| d.def().delve);
                    if !in_delve && roll < balance.runs.town_portal_drop_chance {
                        let tp = ItemStack {
                            item_id: Uuid::now_v7().to_string(),
                            item_kind: TOWN_PORTAL.to_string(),
                            quantity: 1,
                            insurance: None,
                        };
                        if let Some(r) = inst.run.runs.iter_mut().find(|r| &r.player_id == pid) {
                            r.backpack.push(tp.clone());
                        }
                        out.push(out_msg(
                            pid,
                            &wr::BackpackUpdate {
                                changes: vec![wr::BackpackChange {
                                    item: tp,
                                    delta: "added".to_string(),
                                    cause: "town_portal_drop".to_string(),
                                }],
                                chits_delta: 0,
                                gear_added: Vec::new(),
                            },
                        ));
                    }
                    // The world also sprinkles the two progression consumables: an
                    // Insight Mote (XP you choose who to spend on) and a Waking Salt
                    // (the only way a fallen hero stands back up, now that a level-up
                    // raises nobody). Separate rolls off separate seeds so one lucky
                    // number cannot hand out both.
                    for (kind, chance, salt) in [
                        ("insight_mote", balance.consumable.world_xp_item_chance, 0xA11u64),
                        ("waking_salt", balance.consumable.world_revive_item_chance, 0xB22u64),
                    ] {
                        let roll = roll_unit(inst.arena.seed ^ hash_str(pid) ^ now_ms() ^ salt);
                        if roll >= chance {
                            continue;
                        }
                        let item = ItemStack {
                            item_id: Uuid::now_v7().to_string(),
                            item_kind: kind.to_string(),
                            quantity: 1,
                            insurance: None,
                        };
                        if let Some(r) = inst.run.runs.iter_mut().find(|r| &r.player_id == pid) {
                            r.backpack.push(item.clone());
                        }
                        out.push(out_msg(
                            pid,
                            &wr::BackpackUpdate {
                                changes: vec![wr::BackpackChange {
                                    item,
                                    delta: "added".to_string(),
                                    cause: format!("{kind}_drop"),
                                }],
                                chits_delta: 0,
                                gear_added: Vec::new(),
                            },
                        ));
                    }
                }
                // THE END FIGHT ends the dive — and it does so LAST, after the XP, the
                // class records, the hunt credit and the ordinary drops have all landed.
                // Returning early here skipped every one of them, so felling the top of
                // the game paid less than felling a boar.
                //
                // Ending the run is the point: this is a roguelite, so the reward is
                // banked and the party comes home rather than carrying on deeper.
                if was_end_fight {
                    end_fight_winners = inst
                        .run
                        .runs
                        .iter()
                        .filter(|r| bp.contains(&r.party_id))
                        .map(|r| r.player_id.clone())
                        .collect();
                }
            }
            BattleOutcome::Defeat => {
                // CL-1: how MANY heroes were lost decides what the wipe teaches — the
                // Resonant on any wipe (a lone hero's death is the fight that explains
                // why you want a healer), the Psyker only on a real party's. Counted
                // off `party_classes`, the composition that actually went in, and
                // floored at one: a wipe means at least one hero fell, so a missing
                // composition must not silently swallow the grant.
                for pid in &members {
                    let heroes = inst
                        .party_classes
                        .get(pid)
                        .map(|c| c.len() as i32)
                        .unwrap_or(1)
                        .max(1);
                    effects.push(WorldEffect::Milestone {
                        player_id: pid.clone(),
                        milestone: meld_proto::unlocks::Milestone::PartyWiped { heroes },
                    });
                }
                for pid in &members {
                    out.push(out_msg(
                        pid,
                        &wb::Ended {
                            battle_id: battle_id.to_string(),
                            outcome: BattleOutcome::Defeat,
                            xp_awards: vec![],
                            loot: vec![],
                            chits_found: 0,
                            gear_drops: vec![],
                            class_emblem_drops: vec![],
                            gatekeeper_cleared: false,
                            gear_worn: worn.get(pid).cloned().unwrap_or_default(),
                        },
                    ));
                }
                // Each participating player's run → died. The Backpack is deleted
                // with the run: its items, red-chest gear, and chits are all lost
                // (economy.md S1 — un-extracted chits never entered circulation).
                // Report the forfeited haul so the client can show what was lost.
                // (Durability sink runs off-loop via `run_db_writer` in Postgres.)
                let lost_hauls: Vec<(String, String, Vec<ItemStack>, i64)> = inst
                    .run
                    .runs
                    .iter()
                    .filter(|r| bp.contains(&r.party_id))
                    .map(|r| {
                        let mut lost = r.backpack.clone();
                        lost.extend(r.pouches.iter().flatten().cloned());
                        (r.player_id.clone(), r.run_id.clone(), lost, r.chits)
                    })
                    .collect();
                for r in inst.run.runs.iter_mut().filter(|r| bp.contains(&r.party_id)) {
                    r.result = Some(RunResult::Died);
                    r.backpack.clear();
                    for pouch in r.pouches.iter_mut() {
                        pouch.clear();
                    }
                    r.looted_gear.clear();
                    r.chits = 0;
                }
                for (pid, run_id, lost, lost_chits) in &lost_hauls {
                    out.push(out_msg(
                        pid,
                        &wr::MemberResult {
                            run_id: run_id.clone(),
                            player_id: pid.clone(),
                            result: RunResult::Died,
                            max_distance_reached: 0,
                            banked: None,
                            lost: Some(lost.clone()),
                            chits: *lost_chits,
                            gear_banked: vec![],
                            durability_loss_applied: inst.durability_charged.contains(pid),
                        },
                    ));
                }
                dead = members.clone();
            }
            BattleOutcome::Fled => {
                // Fleeing saves your heroes but not your whole haul (combat-atb.md).
                // Unlike Defeat the run CONTINUES — you're back in the overworld — but
                // you bolt and spill some of what you were carrying: forfeit a fraction
                // of your un-banked chits, and roll each non-permanent item (backpack
                // material + red-chest looted gear) to drop. Insured (blue) equipped
                // gear is owned, not in the backpack, so it's never at risk. This is the
                // cost that makes fleeing a real decision rather than a free escape.
                let frac = balance.battle.flee_chit_loss_fraction.clamp(0.0, 1.0);
                let drop_chance = balance.battle.flee_item_drop_chance.clamp(0.0, 1.0);
                let seed = inst.arena.seed ^ now_ms();
                // Everyone who was in the fight is roaming again (they didn't die) —
                // and BOLTS clear of the creature. Setting the state back to `active`
                // without moving them left them standing on top of it, so the next
                // tick's `resolve_touches` pulled them straight back into the fight
                // they had just paid to escape. Fleeing was a death sentence.
                let flee_dist = balance.world.touch_radius_tiles * 4.0;
                for pid in &members {
                    if let Some(a) = inst.arena.avatar_mut(pid) {
                        a.state = "active".to_string();
                        let (dx, dy) = (a.position.x - battle_pos.x, a.position.y - battle_pos.y);
                        let len = (dx * dx + dy * dy).sqrt();
                        // Standing exactly on it means no direction to flee in; fall
                        // back to west, which is the way home.
                        let (ux, uy) = if len > 1e-6 { (dx / len, dy / len) } else { (-1.0, 0.0) };
                        a.position.x = battle_pos.x + ux * flee_dist;
                        a.position.y = battle_pos.y + uy * flee_dist;
                    }
                }
                // The teleport alone wasn't enough — an aggressive creature's chase
                // speed can close a 4-tile gap in under a second, so the fight restarted
                // before the player had reacted. A real grace window on top of the
                // teleport gives fleeing an actual chance to work.
                let reentry_until = now_ms() + balance.world.battle_reentry_grace_ms;
                for pid in &members {
                    inst.battle_immune_until.insert(pid.clone(), reentry_until);
                }
                let mut losses: Vec<FleeLoss> = Vec::new();
                for r in inst.run.runs.iter_mut().filter(|r| bp.contains(&r.party_id)) {
                    let base = seed ^ hash_str(&r.player_id);
                    let lost_chits = ((r.chits.max(0) as f64) * frac).floor() as i64;
                    r.chits -= lost_chits;
                    // Roll each stack independently (keyed by its stable id, so the
                    // outcome is deterministic and reproducible) — across the Party
                    // Inventory AND every pouch. A pouch that were exempt would make
                    // "stuff the potions onto the heroes" a way to flee for free, and a
                    // pouch is carried on the run like anything else.
                    let spill = |items: &mut Vec<ItemStack>| {
                        let mut out: Vec<ItemStack> = Vec::new();
                        items.retain(|it| {
                            if roll_unit(base ^ hash_str(&it.item_id)) < drop_chance {
                                out.push(it.clone());
                                false
                            } else {
                                true
                            }
                        });
                        out
                    };
                    let dropped_bag = spill(&mut r.backpack);
                    let mut dropped = dropped_bag.clone();
                    let mut pouches_changed = false;
                    for pouch in r.pouches.iter_mut() {
                        let lost = spill(pouch);
                        pouches_changed |= !lost.is_empty();
                        dropped.extend(lost);
                    }
                    // And each piece of not-yet-banked red-chest gear.
                    let before_gear = r.looted_gear.len();
                    r.looted_gear
                        .retain(|g| roll_unit(base ^ hash_str(&g.gear_id)) >= drop_chance);
                    let gear_changed = r.looted_gear.len() != before_gear;
                    losses.push(FleeLoss {
                        pid: r.player_id.clone(),
                        dropped,
                        dropped_bag,
                        pouches_changed,
                        lost_chits,
                        gear: r.looted_gear.clone(),
                        gear_changed,
                    });
                }
                for FleeLoss {
                    pid,
                    dropped,
                    dropped_bag,
                    pouches_changed,
                    lost_chits,
                    gear,
                    gear_changed,
                } in losses
                {
                    // `battle.ended`/Fled takes the client out of the battle screen and
                    // back to the overworld (see the client's `BattleEnded` handler).
                    // For the Fled outcome these fields report what was DROPPED (not
                    // gained), so the client can show a "fled — dropped N" line.
                    out.push(out_msg(
                        &pid,
                        &wb::Ended {
                            battle_id: battle_id.to_string(),
                            outcome: BattleOutcome::Fled,
                            xp_awards: vec![],
                            loot: dropped.clone(),
                            chits_found: lost_chits,
                            gear_drops: vec![],
                            class_emblem_drops: vec![],
                            gatekeeper_cleared: false,
                            gear_worn: worn.get(&pid).cloned().unwrap_or_default(),
                        },
                    ));
                    // Authoritatively mutate the client's mirrored backpack: the same
                    // message shape every other backpack change uses (the client just
                    // applies the removals + negative chit delta).
                    if !dropped_bag.is_empty() || lost_chits > 0 {
                        let changes = dropped_bag
                            .iter()
                            .map(|it| wr::BackpackChange {
                                item: it.clone(),
                                delta: "removed".to_string(),
                                cause: "fled".to_string(),
                            })
                            .collect();
                        out.push(out_msg(
                            &pid,
                            &wr::BackpackUpdate {
                                changes,
                                chits_delta: -lost_chits,
                                gear_added: vec![],
                            },
                        ));
                    }
                    if pouches_changed {
                        out.extend(inst.pouches_msg(&pid));
                    }
                    // Correct the run-loot (equip tab) with a fresh full snapshot when
                    // any red-chest gear was dropped.
                    if gear_changed {
                        out.push(out_msg(&pid, &wr::RunGear { gear }));
                    }
                }
            }
        }
        // Battle over: any surviving grouped creatures (e.g. after a flee) resume
        // roaming, then drop the battle slot entirely (its combatant bookkeeping
        // goes with it). Other concurrent battles are untouched.
        //
        // CR-2: they resume roaming WOUNDED. Every point the party landed used to be
        // forgotten the moment the slot dropped, so fleeing a fight you had nearly won
        // reset the creature to full and the whole encounter had to be paid for again —
        // and a party could never soften something up and come back.
        //
        // Written back as a FRACTION rather than as the raw battle number. The two are the
        // same number today — nothing rescales a creature for the party facing it any more —
        // but the fraction is what the rule actually IS, and it is what kept this honest
        // while `encounter_party_scale` was multiplying the pool: writing 3000-of-13200 onto
        // a 3000 HP creature left it untouched, and writing the remainder killed it.
        let wounds: Vec<(String, f64)> = {
            let slot = inst.battles.get(bidx);
            monster_ids
                .iter()
                .filter_map(|id| {
                    let slot = slot?;
                    let cid = slot.monster_combatants.get(id)?;
                    let (hp, max) = slot.battle.combatant_health(cid)?;
                    (max > 0).then(|| (id.clone(), (hp.max(0) as f64) / (max as f64)))
                })
                .collect()
        };
        for (id, left) in wounds {
            if let Some(m) = inst.arena.monster_by_id_mut(&id) {
                if !m.defeated {
                    // At least 1: a creature the engine says is alive must not be written
                    // back dead by rounding, or it would be a corpse nothing killed.
                    m.hp = (((m.max_hp as f64) * left).round() as i32).clamp(1, m.max_hp);
                }
            }
        }
        for id in &monster_ids {
            if let Some(m) = inst.arena.monster_by_id_mut(id) {
                if !m.defeated {
                    m.in_battle = false;
                }
            }
        }
        inst.battles.retain(|b| b.battle_id != battle_id);
        for pid in dead {
            let _ = self.db_writes.send(DbWrite::Death(pid.clone()));
            // Drop the dead player's avatar + run from the world NOW — inline, this
            // tick, before the later overworld snapshot — so they don't linger a frame
            // (matching the pre-SC-3 behaviour where release ran inline here). The rest
            // of the teardown (clearing the session's routing entry, per-player
            // bookkeeping, and dropping the world if it's now empty) can't be done from
            // world logic, so it rides the effect below; its `remove_from_instance`
            // re-runs these two retains idempotently.
            self.arena.avatars.retain(|a| a.player_id != pid);
            self.run.runs.retain(|r| r.player_id != pid);
            effects.push(WorldEffect::ReleaseFromRun(pid));
        }
        // Charge the durability tax for every hero that fell in this fight (GR-2). Queued
        // here rather than inside the loop that counted them, because the instance borrow
        // is still live up there. It is deliberately charged on a VICTORY too: a hero that
        // went down and was carried through the rest of the fight still went down, and a
        // tax only the losing run pays is a tax a careful player never meets.
        for (pid, slot, n) in falls {
            let _ = self.db_writes.send(DbWrite::HeroFalls(pid.clone(), slot, n));
            self.durability_charged.insert(pid);
        }
        // Announce level-ups (classic stat-gain screen) then refresh the party
        // panel for anyone who leveled up (stats changed).
        for (pid, old_level, new_level) in &level_ups {
            let rose: Vec<(usize, i32, i32)> = hero_rises
                .iter()
                .filter(|(who, _, _, _)| who == pid)
                .map(|(_, slot, from, to)| (*slot, *from, *to))
                .collect();
            let heroes = self.hero_level_ups(pid, &rose);
            out.push(out_msg(
                pid,
                &wr::LevelUp {
                    new_run_level: *new_level,
                    levels_gained: new_level - old_level,
                    heroes,
                },
            ));
        }
        // Refresh the roster for EVERYONE who fought, not just whoever levelled. The
        // roster is what carries `xp`/`xp_to_next`, so sending it only on a level-up
        // left the party screen reading 0 XP for every fight in between — the progress
        // was real and completely invisible, which reads as "my heroes get no XP".
        for pid in &members {
            let heroes = self.party_views(pid);
            let (synergies, combos) = self.party_depth(pid);
            let abilities = self.party_ability_views(pid);
            out.push(out_msg(pid, &wr::Party { heroes, synergies, combos, abilities }));
        }
        // Perk tiers scale with run level, so they only change on a level-up.
        for pid in &leveled {
            out.push(out_msg(pid, &self.perks_for(pid)));
        }
        // THE END FIGHT ends the dive, and does it LAST — every reward above has landed by
        // now. This is the roguelite bargain: the top of the game pays out and sends you
        // home rather than letting you carry on deeper.
        for pid in &end_fight_winners {
            out.extend(self.finish_end_fight(pid));
        }
        (out, effects)
    }
}

/// The name a hero slot falls back to when nothing has been stored for it — the same
/// generated name registration would have seeded, so a slot never surfaces as
/// "Hero 3" just because its row is missing.
fn generated_hero_name(player_id: &str, slot: usize) -> String {
    meld_proto::names::hero_name(meld_proto::names::seed_of(player_id), slot).to_string()
}

fn error(
    player_id: &str,
    code: ErrorCode,
    message: impl Into<String>,
    client_seq: Option<u32>,
) -> Outgoing {
    out_msg(
        player_id,
        &ws::Error {
            code,
            message: message.into(),
            client_seq,
        },
    )
}

fn reject_to_error(reject: &Reject) -> (ErrorCode, &'static str) {
    match reject {
        Reject::NotFound => (ErrorCode::NotFound, "Target not found."),
        Reject::DuplicateAction => (ErrorCode::DuplicateAction, "Duplicate action_id."),
        Reject::InvalidState(m) => (ErrorCode::InvalidState, m),
        Reject::ValidationError(m) => (ErrorCode::ValidationError, m),
    }
}

#[cfg(test)]
mod interest_grid_tests {
    use super::*;

    fn ent(id: &str, x: f64, y: f64, state: Option<&str>) -> wm::SnapshotEntity {
        wm::SnapshotEntity {
            entity_id: id.to_string(),
            position: Position { x, y },
            avatar_state: state.map(str::to_string),
            ..Default::default()
        }
    }

    /// The original full linear scan the grid replaces — the equivalence oracle.
    fn naive_visible(
        entities: &[wm::SnapshotEntity],
        px: f64,
        py: f64,
        radius2: f64,
        mob_radius2: f64,
        own_id: &str,
    ) -> Vec<usize> {
        let mut v: Vec<usize> = entities
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                e.entity_id == own_id
                    || e.entity_id == "portal"
                    || {
                        let (dx, dy) = (e.position.x - px, e.position.y - py);
                        let d2 = dx * dx + dy * dy;
                        let is_mob = e
                            .avatar_state
                            .as_deref()
                            .is_some_and(|s| s.starts_with("mob:"));
                        d2 <= if is_mob { mob_radius2 } else { radius2 }
                    }
            })
            .map(|(i, _)| i)
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    // The grid-indexed cull must return exactly what the old whole-list scan did,
    // for arbitrary worlds and (base, mob-reveal) radii — that equivalence is the
    // whole safety guarantee of SC-1.
    #[test]
    fn grid_cull_matches_naive_over_random_worlds() {
        let cell = 64.0;
        let radius = 128.0;
        let radius2 = radius * radius;
        // Deterministic xorshift — reproducible, and the engine bans nondeterminism.
        let mut s: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s
        };
        let coord = |r: u64| ((r % 16000) as f64) / 10.0 - 800.0; // [-800, 800)

        for trial in 0..300 {
            let mut entities = vec![ent("me", coord(next()), coord(next()), Some("idle"))];
            let (ax, ay) = (entities[0].position.x, entities[0].position.y);
            let mut placed_portal = false;
            let n = 4 + (next() % 70) as usize;
            for k in 0..n {
                let (x, y) = (coord(next()), coord(next()));
                let (id, state) = match next() % 4 {
                    0 => (format!("mob{k}"), Some("mob:wolf:hostile".to_string())),
                    1 => (format!("res{k}"), Some("resource:herb".to_string())),
                    2 if !placed_portal => {
                        placed_portal = true;
                        ("portal".to_string(), Some("portal".to_string()))
                    }
                    _ => (format!("obs{k}"), Some("obstacle:tree:1.00".to_string())),
                };
                entities.push(wm::SnapshotEntity {
                    entity_id: id,
                    position: Position { x, y },
                    avatar_state: state,
                    ..Default::default()
                });
            }
            // Psyker reveal radius is always ≥ base (as the server enforces).
            let mob_radius = radius + (next() % 500) as f64;
            let mob_radius2 = mob_radius * mob_radius;

            let grid = build_interest_grid(&entities, cell);
            let portal_idx = entities.iter().position(|e| e.entity_id == "portal");

            let got = interest_visible_indices(
                &entities, &grid, cell, ax, ay, radius2, mob_radius, mob_radius2, Some(0),
                portal_idx,
            );
            let want = naive_visible(&entities, ax, ay, radius2, mob_radius2, "me");
            assert_eq!(got, want, "trial {trial}: grid cull diverged from the naive scan");
        }
    }

    #[test]
    fn own_avatar_and_portal_included_even_when_out_of_range() {
        let cell = 64.0;
        let radius2 = 100.0; // radius 10
        let (mob_radius, mob_radius2) = (10.0, 100.0);
        let entities = vec![
            ent("me", 0.0, 0.0, Some("idle")),
            ent("portal", 5000.0, -5000.0, Some("portal")),
            ent("far_mob", 9000.0, 0.0, Some("mob:x:y")),
            ent("near_res", 3.0, 4.0, Some("resource:herb")), // d = 5 ≤ 10
        ];
        let grid = build_interest_grid(&entities, cell);
        let portal_idx = entities.iter().position(|e| e.entity_id == "portal");
        let got = interest_visible_indices(
            &entities, &grid, cell, 0.0, 0.0, radius2, mob_radius, mob_radius2, Some(0), portal_idx,
        );
        assert!(got.contains(&0), "own avatar always included");
        assert!(got.contains(&1), "portal always included even when far");
        assert!(!got.contains(&2), "far mob excluded");
        assert!(got.contains(&3), "near resource included");
    }
}

#[cfg(test)]
mod unlock_gate_tests {
    use super::*;

    fn owned(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|k| k.to_string()).collect()
    }

    /// A run whose heroes sit at the given levels — the only thing the slot bars
    /// read.
    pub(super) fn run_at(levels: &[i32]) -> meld_run::PlayerRun {
        meld_run::PlayerRun {
            run_id: "r".into(),
            player_id: "p".into(),
            username: "u".into(),
            character_class: CharacterClass::Explorer,
            run_level: *levels.iter().max().unwrap_or(&1),
            // The dive's own floor, which is the LOWEST of these — a fixture standing in
            // for a party partway through a run, not one that started at its best hero.
            start_level: *levels.iter().min().unwrap_or(&1),
            xp: 0,
            backpack: vec![],
            pouches: vec![],
            chits: 0,
            looted_gear: vec![],
            max_distance_reached: 0,
                fights: 0,
                flees: 0,
            result: None,
            party_id: 0,
            hero_levels: levels.to_vec(),
            hero_xp: vec![0; levels.len()],
        }
    }

    #[test]
    fn a_party_is_only_as_big_as_the_slots_the_account_earned() {
        // The bug this pins: `clamp_party_to_unlocks` correctly cut a one-slot
        // account's party down to a single Explorer, and `form_run` then padded it
        // straight back up to `party_size_per_player` — so a new player was handed
        // FOUR copies of the only class they owned. The cap is a ceiling, not a
        // grant. This is the arithmetic `form_run` now does per player.
        let sized = |owned_keys: &[&str], cap: usize| -> usize {
            let o = owned(owned_keys);
            (meld_proto::unlocks::party_slots(&o) as usize).clamp(1, cap)
        };
        assert_eq!(sized(&["class_explorer"], 4), 1, "a fresh account fields ONE hero");
        assert_eq!(sized(&["class_explorer", "party_slot_2"], 4), 2);
        assert_eq!(sized(&["class_explorer", "party_slot_2", "party_slot_3"], 4), 3);
        assert_eq!(
            sized(&["class_explorer", "party_slot_2", "party_slot_3", "party_slot_4"], 4),
            4
        );
        // The balance cap still wins when it is the smaller of the two, so lowering
        // `party_size_per_player` for a test or a mode is still honoured.
        assert_eq!(
            sized(&["class_explorer", "party_slot_2", "party_slot_3", "party_slot_4"], 2),
            2
        );
    }

    #[test]
    fn a_party_is_clamped_to_what_the_account_owns() {
        use CharacterClass::*;
        let wanted = vec![Explorer, Psyker, Resonant, Shifter];

        // A brand-new account fields exactly one Explorer, whatever the client asked
        // for. Clamped rather than rejected: a stale saved party still gets a dive.
        let fresh = owned(&["class_explorer"]);
        assert_eq!(clamp_party_to_unlocks(wanted.clone(), &fresh), vec![Explorer]);

        // A second slot seats a second hero — but an unowned class in it becomes an
        // Explorer, not an error.
        let two = owned(&["class_explorer", "party_slot_2"]);
        assert_eq!(clamp_party_to_unlocks(wanted.clone(), &two), vec![Explorer, Explorer]);

        // Earn the Resonant and it can take the seat; the Psyker still can't.
        let two_res = owned(&["class_explorer", "party_slot_2", "class_resonant"]);
        assert_eq!(
            clamp_party_to_unlocks(vec![Resonant, Psyker], &two_res),
            vec![Resonant, Explorer]
        );

        // Everything owned: the party comes through untouched.
        let all: Vec<String> =
            meld_proto::unlocks::UNLOCKS.iter().map(|u| u.key.to_string()).collect();
        assert_eq!(clamp_party_to_unlocks(wanted.clone(), &all), wanted);
    }

    #[test]
    fn the_party_slot_bars_count_heroes_standing_together() {
        // Nobody at a bar yet: no milestone to report, rather than a zero-count one
        // that would grant slot 2 to a level-1 party.
        assert!(party_slot_bars(&run_at(&[1, 1, 1, 1])).is_empty());

        // ⚠️ **THE BAR LEVELS COME FROM THE REGISTRY, NOT FROM THIS TEST.** They were
        // written in as 10 / 20 / 30 and `CR-16` lowered them to 10 / 14 / 18 / 20, so the
        // test failed for asserting the ladder it was built against rather than the one
        // that ships. A hand-written copy of a table the code reads is the same mistake as
        // a hand-written list of ability keys.
        let mut levels: Vec<i32> = meld_proto::unlocks::UNLOCKS
            .iter()
            .filter_map(|u| match u.trigger {
                meld_proto::unlocks::Trigger::HeroesAtLevel { level, .. } => Some(level),
                _ => None,
            })
            .collect();
        levels.sort_unstable();
        levels.dedup();
        let (lowest, deepest) = (levels[0], *levels.last().unwrap());

        // ONE hero at the lowest bar clears that bar with a count of one, and nothing
        // deeper is reported at all.
        let run = run_at(&[lowest, lowest - 1, 1, 1]);
        let bars = party_slot_bars(&run);
        assert!(bars.contains(&(1, lowest)), "{bars:?}");
        assert!(
            !bars.iter().any(|(_, l)| *l > lowest),
            "a bar deeper than {lowest} was reported for one hero at it: {bars:?}"
        );

        // A hero at the DEEPEST bar clears every shallower one too, at the same count —
        // the bars are layered, so one milestone satisfies all of them at once.
        let run = run_at(&[deepest, deepest + 1, deepest, 1]);
        let bars = party_slot_bars(&run);
        for l in &levels {
            assert!(
                bars.contains(&(3, *l)),
                "three heroes at {deepest} did not clear the {l} bar: {bars:?}"
            );
        }
    }

    #[test]
    fn the_bars_a_party_clears_grant_exactly_the_slots_they_should() {
        // The registry and the reporting have to agree end-to-end: feed each bar
        // through `granted_by` the way the loop does and check the slot it opens.
        let mut have = owned(&["class_explorer"]);

        let run = run_at(&[10, 1, 1, 1]);
        let mut granted: Vec<&str> = Vec::new();
        for (heroes, level) in party_slot_bars(&run) {
            let m = meld_proto::unlocks::Milestone::HeroesReached { heroes, level };
            granted.extend(meld_proto::unlocks::granted_by(m, &have).iter().map(|u| u.key));
        }
        assert_eq!(granted, vec!["party_slot_2"]);
        have.push("party_slot_2".to_string());

        // One hero at 40 is still only ONE hero: no third slot.
        let run = run_at(&[40, 3, 1, 1]);
        for (heroes, level) in party_slot_bars(&run) {
            let m = meld_proto::unlocks::Milestone::HeroesReached { heroes, level };
            assert!(
                meld_proto::unlocks::granted_by(m, &have).is_empty(),
                "a single hero at 40 opened a slot it should not"
            );
        }
    }
}

/// The two PROFESSION classes had no overworld perk at all — every other class earns one
/// for walking around, and the pair whose whole identity is what they do between fights
/// earned nothing. These cover MS-1's second ladder.
#[cfg(test)]
mod quarry_tests {
    use super::*;

    fn board(entries: &[(&str, i32, bool)]) -> HashMap<String, (i32, bool)> {
        entries.iter().map(|(k, p, c)| (k.to_string(), (*p, *c))).collect()
    }

    /// A fresh account is working every hunt, so every quarry on the board is tracked.
    #[test]
    fn an_untouched_board_tracks_every_quarry_it_names() {
        let targets = quarry_targets(&board(&[]));
        assert!(targets.contains(&QuarryTarget::Kind("forest_bloom_stalker".into())));
        assert!(targets.contains(&QuarryTarget::Class("gatekeeper".into())));
        assert!(targets.contains(&QuarryTarget::Class("elite".into())));
        // A depth or an extraction has no quarry to mark — there is nothing to point at.
        assert_eq!(
            targets.len(),
            meld_proto::hunts::HUNTS
                .iter()
                .filter(|h| matches!(
                    h.goal,
                    meld_proto::hunts::HuntGoal::Fell { .. }
                        | meld_proto::hunts::HuntGoal::FellClass { .. }
                ))
                .count()
        );
    }

    /// Finished or paid, it stops being marked: the thing left to do is walk home, and a
    /// world that keeps shouting QUARRY at a hunt you closed is noise.
    #[test]
    fn a_finished_or_claimed_hunt_stops_being_tracked() {
        let done = quarry_targets(&board(&[("unseat_the_keeper", 1, false)]));
        assert!(!done.contains(&QuarryTarget::Class("gatekeeper".into())));
        let paid = quarry_targets(&board(&[("cull_the_bloom", 8, true)]));
        assert!(!paid.contains(&QuarryTarget::Kind("forest_bloom_stalker".into())));
        // Partial progress is still a hunt you are working.
        let partial = quarry_targets(&board(&[("cull_the_bloom", 7, false)]));
        assert!(partial.contains(&QuarryTarget::Kind("forest_bloom_stalker".into())));
    }

    #[test]
    fn a_target_matches_its_own_kind_or_class_and_nothing_else() {
        let kind = QuarryTarget::Kind("dune_wyrm".into());
        assert!(kind.matches("dune_wyrm", "standard"));
        assert!(!kind.matches("bog_serpent", "standard"));
        let class = QuarryTarget::Class("gatekeeper".into());
        assert!(class.matches("anything", "gatekeeper"));
        assert!(!class.matches("anything", "elite"));
    }
}

#[cfg(test)]
mod crafter_perk_tests {
    use super::*;
    use meld_proto::enums::CharacterClass::{Keeper, Smithwright};

    fn perks(classes: &[CharacterClass], lvl: i32) -> wr::Perks {
        let b = meld_balance::Balance::load_default().unwrap();
        compute_perks(&b.perks, classes, lvl)
    }

    /// Neutral means neutral: a party without the class gets the identity values, not
    /// zeroes. A `0.0` multiplier would silently make every bench instant and every
    /// alembic field vanish.
    #[test]
    fn a_party_without_a_crafter_is_left_exactly_as_it_was() {
        let p = perks(&[CharacterClass::Explorer], 50);
        assert_eq!(p.smithwright_ore_radius, 0.0);
        assert_eq!(p.smithwright_setup_mult, 1.0, "no smith must not speed benches up");
        assert_eq!(p.smithwright_stock_discount, 0);
        assert!(!p.smithwright_pack_full);
        assert_eq!(p.smithwright_bench_uses, 0);
        assert_eq!(p.keeper_reagent_radius, 0.0);
        assert_eq!(p.keeper_extra_unit_chance, 0.0);
        assert_eq!(p.keeper_field_radius_mult, 1.0, "no Keeper must not shrink the field");
        assert_eq!(p.keeper_field_regen_mult, 1.0);
        assert_eq!(p.keeper_free_unit_chance, 0.0);
    }

    /// Each rung arrives at its own level and not before — the same shape every other
    /// class's perks have.
    #[test]
    fn the_smithwrights_ladder_arrives_a_rung_at_a_time() {
        let b = meld_balance::Balance::load_default().unwrap();
        let at = |lvl| compute_perks(&b.perks, &[Smithwright], lvl);
        let p = &b.perks;

        assert!(at(p.smithwright_ore_sense_at).smithwright_ore_radius > 0.0, "no ore sense");
        // Deeper reads further.
        assert!(
            at(p.smithwright_ore_sense_at + 10).smithwright_ore_radius
                > at(p.smithwright_ore_sense_at).smithwright_ore_radius
        );

        assert_eq!(at(p.smithwright_setup_at - 1).smithwright_setup_mult, 1.0);
        assert!(at(p.smithwright_setup_at).smithwright_setup_mult < 1.0, "benches not quicker");
        assert!(at(p.smithwright_setup_at).smithwright_stock_discount > 0);

        assert!(!at(p.smithwright_pack_full_at - 1).smithwright_pack_full);
        assert!(at(p.smithwright_pack_full_at).smithwright_pack_full);

        assert_eq!(at(p.smithwright_bench_uses_at - 1).smithwright_bench_uses, 0);
        assert!(at(p.smithwright_bench_uses_at).smithwright_bench_uses > 0);
    }

    #[test]
    fn the_keepers_ladder_arrives_a_rung_at_a_time() {
        let b = meld_balance::Balance::load_default().unwrap();
        let at = |lvl| compute_perks(&b.perks, &[Keeper], lvl);
        let p = &b.perks;

        assert!(at(p.keeper_reagent_sense_at).keeper_reagent_radius > 0.0, "no reagent sense");
        assert!(
            at(p.keeper_reagent_sense_at + 10).keeper_reagent_radius
                > at(p.keeper_reagent_sense_at).keeper_reagent_radius
        );

        assert_eq!(at(p.keeper_green_thumb_at - 1).keeper_extra_unit_chance, 0.0);
        assert!(at(p.keeper_green_thumb_at).keeper_extra_unit_chance > 0.0);

        assert_eq!(at(p.keeper_rooted_at - 1).keeper_field_radius_mult, 1.0);
        assert!(at(p.keeper_rooted_at).keeper_field_radius_mult > 1.0, "field did not root");
        assert!(at(p.keeper_rooted_at).keeper_field_regen_mult > 1.0);

        assert_eq!(at(p.keeper_whole_vein_at - 1).keeper_free_unit_chance, 0.0);
        assert!(at(p.keeper_whole_vein_at).keeper_free_unit_chance > 0.0);
    }

    /// A crafter sees the half of the world its OWN trade is built on, and not the other
    /// half — the Foundry reads rock, the Open Flower reads growing things.
    #[test]
    fn each_crafter_reads_its_own_materials() {
        let smith = perks(&[Smithwright], 50);
        assert!(smith.smithwright_ore_radius > 0.0 && smith.keeper_reagent_radius == 0.0);
        let keeper = perks(&[Keeper], 50);
        assert!(keeper.keeper_reagent_radius > 0.0 && keeper.smithwright_ore_radius == 0.0);
        // Both in the party and both halves are lit.
        let both = perks(&[Smithwright, Keeper], 50);
        assert!(both.smithwright_ore_radius > 0.0 && both.keeper_reagent_radius > 0.0);
    }

    /// Whether the perk the registry calls `key` is lit in `p`. A registry row with no arm
    /// here fails, so the table and what the server computes cannot drift apart (`CL-4`).
    fn perk_lit(p: &wr::Perks, key: &str) -> bool {
        match key {
            "explorer_lantern" => p.explorer_glow > 0.0,
            "explorer_map" => p.explorer_map > 0,
            "hunter_prey_sense" => p.hunter_intel > 0,
            "hunter_threat" => p.hunter_threat > 0,
            "shifter_trap_sense" => p.shifter_trap_radius > 0.0,
            "shifter_way_sense" => p.shifter_way_radius > 0.0,
            "shifter_item_sense" => p.shifter_item_sense,
            "shifter_door_sense" => p.shifter_dungeon_radius > 0.0,
            "psyker_pin" => p.psyker_hold_targets > 0,
            "psyker_mind_link" => p.psyker_mind_link,
            "resonant_regen" => p.resonant_regen > 0.0,
            "smithwright_ore_sense" => p.smithwright_ore_radius > 0.0,
            "smithwright_bench" => p.smithwright_setup_mult < 1.0 && p.smithwright_pack_full,
            "keeper_reagent_sense" => p.keeper_reagent_radius > 0.0,
            "keeper_yield" => p.keeper_extra_unit_chance > 0.0 && p.keeper_free_unit_chance > 0.0,
            "keeper_rooted" => p.keeper_field_regen_mult > 1.0,
            "phoenix_guard_bulwark" => p.phoenix_guard_aggro_mult < 1.0,
            "iron_hull_wake" => p.iron_hull_aggro_mult < 1.0,
            "iron_hull_listen" => p.iron_hull_listen_radius > 0.0 && p.iron_hull_hear_radius > 0.0,
            "rift_knight_recall" => p.rift_knight_recall_radius > 0.0,
            "rift_knight_unambushed" => p.rift_knight_unambushed,
            other => panic!("{other} is in the perk registry and nothing computes it"),
        }
    }

    /// Every perk the registry names is earned by its own class and by nobody without it
    /// (`CL-4`), which is what makes the class blurbs, built from that table, true.
    #[test]
    fn every_registered_perk_is_earned_by_its_class() {
        let b = meld_balance::Balance::load_default().unwrap();
        let nobody = compute_perks(&b.perks, &[], 255);
        for def in meld_proto::perks::PERKS {
            let class = meld_proto::equipment::class_from_key(def.class).expect("a real class");
            assert!(perk_lit(&compute_perks(&b.perks, &[class], 255), def.key), "{} is never earned", def.key);
            assert!(!perk_lit(&nobody, def.key), "{} is earned with nobody in the party", def.key);
        }
    }

    /// EVERY class earns something for walking around. Read off the class list rather
    /// than a hand-written one, because the two that were missing were missing for a
    /// whole release and nothing said so.
    #[test]
    fn no_class_walks_the_overworld_with_nothing() {
        let b = meld_balance::Balance::load_default().unwrap();
        let neutral = format!("{:?}", compute_perks(&b.perks, &[], 50));
        for key in meld_proto::skills::all_classes() {
            let Some(class) = meld_proto::equipment::class_from_key(&key) else { continue };
            let p = format!("{:?}", compute_perks(&b.perks, &[class], 50));
            assert!(p != neutral, "{key} earns no overworld perk at all");
        }
    }

    /// The Psyker's overworld perk is a VERB, which is what was left once seeing went to
    /// the Hunter and the map stayed the Explorer's. The pin grows in both directions a
    /// player can feel — longer, and eventually more than one — while the cooldown
    /// shortens to a floor rather than to nothing, because a pin with no gap between uses
    /// walks past every encounter in the game.
    #[test]
    fn the_psyker_reaches_out_and_holds_things() {
        let b = meld_balance::Balance::load_default().unwrap();
        let at = |lv| compute_perks(&b.perks, &[CharacterClass::Psyker], lv);

        let early = at(b.perks.psyker_hold_at);
        assert_eq!(early.psyker_hold_targets, 1, "the pin starts on one creature");
        assert!(early.psyker_hold_seconds > 0.0 && early.psyker_hold_radius > 0.0);
        assert!(!early.psyker_mind_link, "Mind Link is earned later than the pin");

        let deep = at(255);
        assert!(deep.psyker_hold_seconds > early.psyker_hold_seconds, "the pin never lengthens");
        assert!(deep.psyker_hold_targets > early.psyker_hold_targets, "it never widens");
        assert!(deep.psyker_hold_cooldown < early.psyker_hold_cooldown, "it never quickens");
        assert!(deep.psyker_mind_link, "Mind Link never arrives");

        // The floor and the caps hold — otherwise the deep game is a Psyker pinning the
        // whole world permanently.
        assert!(deep.psyker_hold_cooldown >= b.perks.psyker_hold_cooldown_floor);
        assert!(deep.psyker_hold_seconds <= b.perks.psyker_hold_seconds_cap);
        assert!(deep.psyker_hold_targets as i32 <= b.perks.psyker_hold_targets_cap);
        // The load-bearing one, at EVERY level rather than only at the caps: to sustain N
        // pins you must lay one every `seconds / N`, so the cooldown has to stay above
        // that line or a Psyker walks through content with the world held still. The
        // first tuning of these numbers passed at level 1 and failed at 255.
        for lv in 1..=255 {
            let p = at(lv);
            if p.psyker_hold_targets == 0 {
                continue;
            }
            let needed = p.psyker_hold_seconds / p.psyker_hold_targets as f32;
            assert!(
                p.psyker_hold_cooldown > needed,
                "level {lv}: a pin every {needed}s sustains all {} targets on a {}s cooldown",
                p.psyker_hold_targets,
                p.psyker_hold_cooldown
            );
        }

        // And nobody else reaches out at all.
        for other in [CharacterClass::Hunter, CharacterClass::Explorer, CharacterClass::Resonant] {
            let p = compute_perks(&b.perks, &[other], 255);
            assert_eq!(p.psyker_hold_targets, 0, "{other:?} can pin creatures");
            assert!(!p.psyker_mind_link, "{other:?} has Mind Link");
        }
    }

    /// Threat sense is the Hunter's: the long-range half of the same eye that reads a
    /// mob's level, HP and gauge. A party without a Hunter reads nothing.
    #[test]
    fn threat_sense_belongs_to_the_hunter() {
        let b = meld_balance::Balance::load_default().unwrap();
        let hunter = compute_perks(&b.perks, &[CharacterClass::Hunter], 50);
        assert!(hunter.hunter_threat >= 1, "a Hunter marks elites and gatekeepers");
        assert!(hunter.hunter_reveal_radius > 0.0, "and sees them from further off");
        for other in [CharacterClass::Psyker, CharacterClass::Resonant, CharacterClass::Explorer] {
            let p = compute_perks(&b.perks, &[other], 50);
            assert_eq!(p.hunter_threat, 0, "{other:?} should not read threat");
            assert_eq!(p.hunter_reveal_radius, 0.0, "{other:?} should not widen the cull");
        }
        // The Iron Hull widens the same cull by its OWN field, and never by the Hunter's.
        // Hull-Listening is a different sense with a different reach — an ear against the
        // deck, not a hunter's eye — and it reads nothing ABOUT what it feels: no level, no
        // HP, no gauge. Sharing the Hunter's field would have handed the monk the intel too.
        let monk = compute_perks(&b.perks, &[CharacterClass::IronHull], 50);
        assert_eq!(monk.hunter_reveal_radius, 0.0, "the monk borrowed the Hunter's eye");
        assert_eq!(monk.hunter_threat, 0, "listening is not reading");
        assert!(monk.iron_hull_listen_radius > 0.0, "the monk feels nothing through the deck");
    }

    /// A Resonant's walking regen tends only Resonants. Poured over the party it mended
    /// every wound between fights, so the best healer in the game never had to heal.
    #[test]
    fn walking_regen_tends_only_the_healer() {
        let caps = [40, 40, 40];
        let healers = [2usize];
        let mut hps = [5, 6, 30];
        pour_regen(&mut hps, &caps, Some(&healers), 4);
        assert_eq!(hps, [5, 6, 34], "the wounded front line is not the healer's business");
    }

    /// The alembic's field is a PLACE, so it reaches whoever stands in it — most wounded
    /// first, and never a hero already down (standing back up takes a real fight).
    #[test]
    fn a_field_reaches_the_whole_party_but_never_the_fallen() {
        let caps = [40, 40, 40];
        let mut hps = [0, 10, 39];
        pour_regen(&mut hps, &caps, None, 3);
        assert_eq!(hps, [0, 13, 39], "the fallen stay down; the living mend worst-first");
    }

    /// A cap is a cap: a budget bigger than the party's total deficit stops, it does not
    /// spill past max HP or spin.
    #[test]
    fn regen_stops_at_full() {
        let caps = [10, 10];
        let mut hps = [9, 8];
        pour_regen(&mut hps, &caps, None, 99);
        assert_eq!(hps, [10, 10]);
    }
}

#[cfg(test)]
mod spending_tests {
    use super::*;

    fn stacks(kinds: &[(&str, i32)]) -> meld_run::PlayerRun {
        let mut r = super::unlock_gate_tests::run_at(&[1]);
        for (kind, qty) in kinds {
            r.backpack.push(ItemStack {
                item_id: Uuid::now_v7().to_string(),
                item_kind: (*kind).to_string(),
                quantity: *qty,
                insurance: None,
            });
        }
        r
    }

    /// The bug this exists for. A harvest channel banks one unit per tick as its OWN
    /// stack, so ore you just dug up is six stacks of one — never one stack of six. Both
    /// build paths looked for a single stack holding the whole cost, so a structure
    /// costing 6 and a field forge costing 3 were unbuildable from freshly-gathered ore,
    /// and the refusal said "takes 6 ore" to a player carrying exactly six.
    #[test]
    fn ore_gathered_one_unit_at_a_time_still_pays_for_things() {
        let mut run = stacks(&[("heartoak_bark", 1); 6]);
        assert_eq!(
            spend_material(&mut run, meld_proto::materials::MaterialClass::Ore, 6).as_deref(),
            Some("heartoak_bark"),
            "six stacks of one could not pay a cost of six"
        );
        assert!(run.backpack.is_empty(), "spent stacks were left behind at zero");
    }

    #[test]
    fn a_run_that_cannot_cover_the_cost_is_refused_and_charged_nothing() {
        let mut run = stacks(&[("heartoak_bark", 1); 5]);
        assert_eq!(spend_material(&mut run, meld_proto::materials::MaterialClass::Ore, 6), None);
        assert_eq!(
            run.backpack.iter().map(|i| i.quantity).sum::<i32>(),
            5,
            "a refused spend still took the ore"
        );
    }

    /// One KIND, not a mix: a structure records what it was built from so packing it down
    /// hands back the same stock, and a refund cannot be split across materials.
    #[test]
    fn a_spend_never_mixes_two_materials_to_reach_the_cost() {
        let mut run = stacks(&[("heartoak_bark", 3), ("peat_iron", 3)]);
        assert_eq!(spend_material(&mut run, meld_proto::materials::MaterialClass::Ore, 6), None);
        assert_eq!(run.backpack.len(), 2, "it mixed two ores and spent both");
    }

    /// A builder who hauled good ore out should not have it spent last.
    #[test]
    fn the_deepest_ore_that_can_cover_it_is_the_one_spent() {
        let deep = meld_proto::materials::material("peat_iron").map(|m| m.tier).unwrap_or(0);
        let shallow = meld_proto::materials::material("heartoak_bark").map(|m| m.tier).unwrap_or(0);
        assert!(deep > shallow, "the fixture no longer has two different tiers");
        let mut run = stacks(&[("heartoak_bark", 6), ("peat_iron", 6)]);
        assert_eq!(
            spend_material(&mut run, meld_proto::materials::MaterialClass::Ore, 6).as_deref(),
            Some("peat_iron")
        );
    }
}

#[cfg(test)]
mod dev_gear_tests {
    use super::*;

    /// `MELD_GEAR_TIER` HAS TO DRESS THE PARTY IN AFFIXES, not in an impression of them.
    ///
    /// It used to synthesise the atk/def a six-piece epic set would total plus one computed
    /// `ward` line, and that was all — so the flag this repo tunes gear with could not
    /// express a brand, a resist, a synergy or a class keyword. Every AD-1 mechanic bar two
    /// stat numbers was invisible to the instrument, which is the same shape as the time the
    /// flag was outright inert (`flush_gear_loads` overwrote it a tick later) and every
    /// number taken through it was of an undressed party. A measurement is only worth the
    /// instrument, so the instrument gets a test.
    ///
    /// Tier 8 because that is the first tier whose pool holds EVERY affix class — below it
    /// there are no wards, no keywords and no synergies to find, so a low-tier assertion
    /// would pass on a set that proves nothing.
    #[test]
    fn the_dev_gear_flag_dresses_a_party_in_real_affixes() {
        let b = Balance::load_default().unwrap();
        let classes = vec![
            CharacterClass::Hunter,
            CharacterClass::Resonant,
            CharacterClass::Shifter,
            CharacterClass::PhoenixGuard,
        ];
        let bare = vec![meld_db::GearBonus::default(); classes.len()];

        let dressed = dress_for_dev(&b, &classes, bare.clone(), Some(8));

        // The stat half still lands, as it always did.
        for (i, g) in dressed.iter().enumerate() {
            assert!(g.atk > 0 && g.def > 0, "hero {i} was not dressed at all");
            assert!(!g.armor_weights.is_empty(), "hero {i} wears no armour weight");
        }
        // The half that used to be missing: across the party, a dressed set has to produce
        // affix-derived properties. Asserted across the PARTY rather than per hero, because
        // which affixes a piece rolls is a roll — what must not happen is a whole dressed
        // party carrying none of them.
        let any = |f: fn(&meld_db::GearBonus) -> bool| dressed.iter().any(f);
        assert!(
            any(|g| g.brand.is_some())
                || any(|g| !g.element_power.is_empty())
                || any(|g| !g.modifiers.is_empty()),
            "a tier-8 dressed party rolled no elemental affix of any kind"
        );
        assert!(
            any(|g| g.barrier > 0 || g.regen > 0 || g.evasion > 0),
            "a tier-8 dressed party rolled no ward affix - the pool opens at tier 4"
        );
        assert!(
            any(|g| !g.synergies.is_empty()),
            "a tier-8 dressed party rolled no synergy - the pool opens at tier 8"
        );
        // And a CLASS KEYWORD, the affix class that only exists because a class exists.
        assert!(
            any(|g| g.adrenaline > 0
                || g.mender_regen_pct > 0
                || g.dodge_pct > 0
                || g.undead_bane_pct > 0),
            "a tier-8 dressed party of four keyword-owning classes rolled no keyword"
        );
        // A weapon was rolled, so the hand answers for reach and damage type.
        assert!(any(|g| g.main_hand.is_some()), "nobody was dressed with a weapon");
    }

    /// Unset, the flag changes nothing — a measurement of the undressed case has to actually
    /// be undressed.
    #[test]
    fn without_the_flag_nobody_is_dressed() {
        let b = Balance::load_default().unwrap();
        let bare = vec![meld_db::GearBonus::default(); 2];
        let out =
            dress_for_dev(&b, &[CharacterClass::Hunter, CharacterClass::Keeper], bare, None);
        assert!(out.iter().all(|g| g.atk == 0 && g.def == 0 && g.main_hand.is_none()));
    }
}

#[cfg(test)]
mod run_loot_affix_tests {
    use super::*;

    fn piece(slot: &str, affixes: Vec<meld_proto::affixes::Affix>) -> LootGear {
        LootGear {
            gear_id: "g1".into(),
            name: "Found This Dive".into(),
            rarity: "legendary".into(),
            slot: slot.into(),
            class_key: "hunter".into(),
            insurance: meld_proto::Insurance::Ephemeral,
            tier: 20,
            atk_bonus: 40,
            def_bonus: 0,
            spd_bonus: 0,
            base_max_durability: 70,
            max_durability: 70,
            equipped_hero_slot: Some(0),
            damage_modifiers: Vec::new(),
            family: "bow".into(),
            armor_weight: String::new(),
            affixes,
            unique_key: String::new(),
            set_key: String::new(),
        }
    }

    fn aff(key: &str, m: i32, element: Option<&str>) -> meld_proto::affixes::Affix {
        meld_proto::affixes::Affix {
            key: key.into(),
            magnitude: m,
            element: element.map(|e| e.to_string()),
            ally_class: None,
        }
    }

    /// A PIECE YOU FOUND THIS DIVE FIGHTS WITH ITS AFFIXES. This loop copied atk/def/spd and
    /// nothing else, so every affix on run loot was inert until it was banked — no brand, no
    /// ward, no synergy, no keyword, for the whole dive you were carrying it. Worst for the
    /// EPHEMERAL tier, which only ever exists inside a run and burns on the way home: its
    /// entire affix payload, the widest in the game, could never once apply.
    #[test]
    fn a_piece_found_this_dive_brings_its_affixes_into_the_fight() {
        let looted = vec![piece(
            "main_hand",
            vec![
                aff("barrier", 12, None),
                aff("brand", 1, Some("FIRE")),
                aff("adrenaline_primed", 30, None),
                aff("ward", 9, None),
            ],
        )];
        let b = effective_gear_bonus(
            GearBonus::default(),
            &looted,
            0,
            None,
            meld_proto::CharacterClass::Hunter,
        );
        assert_eq!(b.atk, 40, "the stat still lands");
        assert_eq!(b.barrier, 12, "a ward affix on run loot never reached the fight");
        assert_eq!(b.ward, 9);
        assert_eq!(b.brand.as_deref(), Some("FIRE"), "the brand never reached the fight");
        assert_eq!(b.adrenaline, 30, "the keyword never reached the fight");
        // And the weapon's FAMILY answers too, or a bow found this dive does not reach.
        assert_eq!(b.main_hand.as_deref(), Some("bow"));
    }

    /// Another hero's piece is still another hero's, and a keyword still only counts for the
    /// class whose mechanic it twists — the same two filters the Vault path applies.
    #[test]
    fn run_loot_respects_the_hero_slot_and_the_class_lock() {
        let looted = vec![piece("main_hand", vec![aff("adrenaline_primed", 30, None)])];
        // Hero 1 is not wearing it.
        let other = effective_gear_bonus(
            GearBonus::default(),
            &looted,
            1,
            None,
            meld_proto::CharacterClass::Hunter,
        );
        assert_eq!(other.adrenaline, 0);
        assert_eq!(other.atk, 0, "a piece equipped to hero 0 armed hero 1");
        // A Hunter keyword is inert on a Resonant even when worn.
        let wrong_class = effective_gear_bonus(
            GearBonus::default(),
            &looted,
            0,
            None,
            meld_proto::CharacterClass::Resonant,
        );
        assert_eq!(wrong_class.adrenaline, 0, "a Hunter's keyword paid out for a Resonant");
        assert_eq!(wrong_class.atk, 40, "the plain stat still applies to whoever wears it");
    }
}

#[cfg(test)]
mod level_up_cure_tests {

    /// Going up a level lifts what is gripping THAT hero, and nothing else's.
    #[test]
    fn advancing_lifts_the_conditions_off_the_hero_that_advanced() {
        let (mut w, _rx) = super::shifting_lands_tests::world(50, 10);
        w.hero_afflictions.insert(
            "p1".into(),
            vec![
                vec!["poison".to_string(), "web".to_string()],
                vec!["blinded".to_string()],
            ],
        );
        w.cure_on_level_up("p1", 0);
        let carried = &w.hero_afflictions["p1"];
        assert!(carried[0].is_empty(), "the hero that levelled is still poisoned");
        assert_eq!(
            carried[1],
            vec!["blinded".to_string()],
            "a hero who did not level should keep what it caught"
        );
    }

    /// Death is the exception: levelling cures conditions, it does not raise anybody.
    /// HP lives in `hero_hp` and this must not go near it.
    #[test]
    fn a_cure_does_not_raise_the_fallen() {
        let (mut w, _rx) = super::shifting_lands_tests::world(50, 10);
        w.hero_hp.insert("p1".into(), vec![0, 12]);
        w.hero_afflictions.insert("p1".into(), vec![vec!["dread".to_string()], vec![]]);
        w.cure_on_level_up("p1", 0);
        assert_eq!(w.hero_hp["p1"][0], 0, "levelling must not stand a fallen hero back up");
    }

    /// **Coming home is a cure.** A run ending drops every per-run map keyed to that
    /// player, afflictions included — and the affliction map is the one that was missed,
    /// which since `SL-1` (the world outliving its divers) meant a party that died poisoned
    /// started its NEXT run poisoned, permanently, since afflictions never expire.
    #[test]
    fn ending_a_run_lifts_what_had_hold_of_you() {
        let (mut w, _rx) = super::shifting_lands_tests::world(50, 10);
        w.hero_afflictions.insert("p1".into(), vec![vec!["poison".to_string()], vec!["web".to_string()]]);
        w.hero_hp.insert("p1".into(), vec![0, 0]);
        w.hero_afflictions.insert("p2".into(), vec![vec!["dread".to_string()]]);

        w.forget_player("p1");

        assert!(
            !w.hero_afflictions.contains_key("p1"),
            "the run ended and the poison came home with them"
        );
        assert!(!w.hero_hp.contains_key("p1"), "hero HP is run state too");
        // And it is that player's run only — somebody else's dive is still theirs.
        assert_eq!(w.hero_afflictions["p2"][0], vec!["dread".to_string()]);
    }

    /// Nothing recorded for that player, or a slot past the end of the party: a cure is a
    /// no-op rather than a panic, because the XP paths call it before they know either.
    #[test]
    fn curing_an_unknown_hero_is_harmless() {
        let (mut w, _rx) = super::shifting_lands_tests::world(50, 10);
        w.cure_on_level_up("nobody", 0);
        w.hero_afflictions.insert("p1".into(), vec![vec!["poison".to_string()]]);
        w.cure_on_level_up("p1", 7);
        assert_eq!(w.hero_afflictions["p1"][0], vec!["poison".to_string()]);
    }
}

#[cfg(test)]
mod shifting_lands_tests {
    use super::*;


    /// A world with a Shift due almost immediately, so the driver can be watched
    /// end-to-end in a test instead of in five wall-clock minutes.
    pub(super) fn world(
        cadence: u64,
        warning: u64,
    ) -> (WorldActor, mpsc::UnboundedReceiver<DbWrite>) {
        let mut b = Balance::load_default().unwrap();
        b.shift.cadence_ticks = cadence;
        b.shift.cadence_jitter = 0.0;
        b.shift.warning_ticks = warning;
        let balance = Arc::new(b);
        let (tx, rx) = mpsc::unbounded_channel();
        let mut arena = Arena::generate(&balance, 909, false);
        for _ in 0..30 {
            arena.ensure_frontier(&balance, 900.0);
        }
        let w = WorldActor {
            key: world_key_of(909),
            balance: balance.clone(),
            db_writes: tx,
            arena,
            pending_frontier: None,
                prof: crate::prof::Prof::from_env(),
                delta_players: HashSet::new(),
                snap_baseline: HashMap::new(),
                obstacle_grid: StaticGrid::default(),
            run: InstanceRun::new("w".into(), 0, &balance, 0),
            battles: Vec::new(),
            hero_hp: HashMap::new(),
            hero_afflictions: HashMap::new(),
            durability_charged: HashSet::new(),
            venom_steps: HashMap::new(),
            party_classes: HashMap::new(),
            gear_bonuses: HashMap::new(),
            hero_names: HashMap::new(),
            hero_rows: HashMap::new(),
            extraction: HashMap::new(),
            harvest: HashMap::new(),
            building: HashMap::new(),
            regen_accum: HashMap::new(),
            hold_last_ms: HashMap::new(),
            watching: HashMap::new(),
            entrances: Vec::new(),
            tutorial: false,
            tutorial_entrance_placed: false,
            location: HashMap::new(),
            dungeons: HashMap::new(),
            next_dungeon_key: 0,
            entrances_scanned: 0,
            dungeon_scene_sent: HashMap::new(),
                floor_goal_sent: HashMap::new(),
            pending_effects: Vec::new(),
            delve_homecomings: HashMap::new(),
            edges: HashMap::new(),
            skill_levels: HashMap::new(),
            battle_immune_until: HashMap::new(),
            quarry: HashMap::new(),
            bounties: HashMap::new(),
            marks_placed: std::collections::HashSet::new(),
            tick_count: 0,
            shift_generation: 0,
            shift_warned: false,
            shift_log: Vec::new(),
            last_save_tick: 0,
            empty_since: None,
        };
        (w, rx)
    }

    /// The whole loop through the server driver: the tell goes up once, the land swaps
    /// on schedule, and the retiled sections are re-sent — which is what repaints the
    /// ground, since the client keys its biome rings off `world.terrain_section`.
    #[test]
    fn the_tell_goes_up_once_then_the_land_swaps() {
        let (mut w, _rx) = world(20, 5);
        w.run.add_party(vec![("p1".into(), "p1".into(), CharacterClass::Explorer, "r1".into())]);
        let mut warnings = 0;
        let mut shifts = 0;
        let mut retiles = 0;
        for _ in 0..25 {
            for m in w.advance_shift() {
                match m.msg_type {
                    ww::ShiftWarning::TYPE => warnings += 1,
                    ww::Shifted::TYPE => shifts += 1,
                    ww::TerrainSection::TYPE => retiles += 1,
                    _ => {}
                }
            }
            w.tick_count += 1;
        }
        assert_eq!(warnings, 1, "the tell fired {warnings} times, not once");
        assert_eq!(shifts, 1, "the land swapped {shifts} times");
        assert!(retiles >= 1, "nothing was re-sent, so nothing repaints");
        assert_eq!(w.shift_generation, 1, "the generation was not retired");
    }


    /// §W5's claim, checked: seed + a small delta reconstructs the world exactly. If this
    /// ever fails, hibernation is silently handing players a different place than the one
    /// they left — which is worse than not persisting at all.
    #[test]
    fn a_hibernated_world_comes_back_the_same_place() {
        let (mut w, _rx) = world(20, 5);
        w.run.add_party(vec![("p1".into(), "p1".into(), CharacterClass::Explorer, "r1".into())]);
        // Live a while: several Shifts land, a node is dug out, a chest is opened, and a
        // creature is felled and pruned into the ground it used to hold.
        for _ in 0..200 {
            w.advance_shift();
            w.tick_count += 1;
        }
        w.arena.resources[0].remaining = 0;
        w.arena.chests[0].opened = true;
        w.arena.monsters[0].defeated = true;
        let felled = w.arena.monsters[0].entity_id.clone();
        w.arena.prune_defeated();
        w.arena.regrow(&w.balance.clone(), w.tick_count);
        assert!(!w.shift_log.is_empty(), "nothing shifted, so nothing is being tested");

        let save = w.world_save();
        let back = restore_world(&w.balance, &save, &mut |_| {});

        assert_eq!(back.areas.len(), w.arena.areas.len(), "the frontier did not come back");
        assert_eq!(
            back.areas.iter().map(|a| a.biome).collect::<Vec<_>>(),
            w.arena.areas.iter().map(|a| a.biome).collect::<Vec<_>>(),
            "the shifted biomes were not replayed"
        );
        assert_eq!(
            back.obstacles.len(),
            w.arena.obstacles.len(),
            "the re-scattered props were not reproduced"
        );
        assert_eq!(
            back.obstacles.iter().map(|o| o.position).collect::<Vec<_>>(),
            w.arena.obstacles.iter().map(|o| o.position).collect::<Vec<_>>(),
            "the props came back somewhere else"
        );
        assert!(back.resources[0].depleted(), "the dug-out node came back full");
        assert!(back.chests[0].opened, "the opened chest came back sealed");
        assert!(
            back.monsters.iter().all(|m| m.entity_id != felled),
            "a creature the world remembers as dead was standing there again"
        );
        assert_eq!(back.fallen.len(), w.arena.fallen.len());
    }

    /// An anchor IS the ground a player holds, so a world that forgot one on restart
    /// would hand their region back to the Shift for free. The most load-bearing entry in
    /// the whole delta.
    #[test]
    fn a_hibernated_world_still_holds_the_ground_you_anchored() {
        let (mut w, _rx) = world(20, 5);
        w.run.add_party(vec![("p1".into(), "p1".into(), CharacterClass::Explorer, "r1".into())]);
        w.arena.add_avatar("p1".into(), 5.0);
        let balance = w.balance.clone();
        let lat = w.arena.corridor_lateral();
        let half = w.arena.radial_half();
        let mut placed = None;
        for k in 0..400 {
            let frac = -0.9 + 1.8 * (k as f64 / 400.0);
            let (r, y) = (300.0_f64, lat * frac);
            let theta = (y / lat.max(1.0)).clamp(-1.0, 1.0) * half;
            let p = if half > 0.0 {
                Position::new(r * theta.cos(), r * theta.sin())
            } else {
                Position::new(r, y)
            };
            w.arena.avatar_mut("p1").unwrap().position = p;
            if let Ok(s) = w.arena.place_structure(&balance, "p1", "anchor", "dune_iron", 7) {
                placed = Some(s.entity_id.clone());
                break;
            }
        }
        let id = placed.expect("somewhere legal at d300");
        w.arena.advance_builds(7 + w.arena.structures[0].build_ticks);
        w.arena.structures[0].hp -= 40;
        let (hp, max_hp) = (w.arena.structures[0].hp, w.arena.structures[0].max_hp);

        let back = restore_world(&w.balance, &w.world_save(), &mut |_| {});
        let s = back
            .structures
            .iter()
            .find(|s| s.entity_id == id)
            .expect("the anchor did not survive the restart");
        assert_eq!((s.hp, s.max_hp), (hp, max_hp), "it came back at a different HP");
        assert_eq!(s.owner_player_id, "p1");
        assert!(s.pins(), "it came back as something that no longer holds ground");
    }

    /// The delta is a *delta*: a world with hours on it must not cost megabytes to write.
    #[test]
    fn a_saved_world_stores_the_delta_and_not_the_map() {
        let (mut w, _rx) = world(20, 5);
        for _ in 0..400 {
            w.advance_shift();
            w.tick_count += 1;
        }
        let save = w.world_save();
        assert!(
            save.delta.len() < 64 * 1024,
            "the delta is {} bytes for {} sections and {} props — it is storing the map",
            save.delta.len(),
            w.arena.areas.len(),
            w.arena.obstacles.len()
        );
        assert!(w.arena.obstacles.len() > 200, "not enough world to make the claim");
    }

    /// Standing in it costs you; the schedule is otherwise identical, so the only
    /// variable is where the party was.
    #[test]
    fn the_force_blast_only_reaches_what_is_standing_in_it() {
        let (mut w, _rx) = world(20, 5);
        w.run.add_party(vec![("p1".into(), "p1".into(), CharacterClass::Explorer, "r1".into())]);
        w.party_classes.insert("p1".into(), vec![CharacterClass::Explorer; 4]);
        w.hero_hp.insert("p1".into(), vec![9999; 4]);
        w.arena.add_avatar("p1".into(), 5.0);

        let roll = meld_world::shift::roll(&w.balance, w.arena.seed, 0);
        let (first, last) = w.arena.shift_region(&w.balance, &roll).expect("a region");
        let (inner, outer) = w.arena.shift_band(first, last);
        let safe = w.hero_hp["p1"].clone();
        for _ in 0..25 {
            w.advance_shift();
            w.tick_count += 1;
        }
        assert_eq!(w.hero_hp["p1"], safe, "the hub took Force damage from a distant Shift");

        let (mut w, _rx) = world(20, 5);
        w.run.add_party(vec![("p1".into(), "p1".into(), CharacterClass::Explorer, "r1".into())]);
        w.party_classes.insert("p1".into(), vec![CharacterClass::Explorer; 4]);
        w.hero_hp.insert("p1".into(), vec![9999; 4]);
        w.arena.add_avatar("p1".into(), 5.0);
        let mid = (inner + outer) * 0.5;
        w.arena.avatar_mut("p1").unwrap().position = Position::new(mid, 0.0);
        for _ in 0..25 {
            w.advance_shift();
            w.tick_count += 1;
        }
        assert!(
            w.hero_hp["p1"].iter().all(|h| *h < 9999),
            "the party stood in the Shift and took nothing"
        );
    }
}

#[cfg(test)]
mod dungeon_entrance_tests {
    use super::*;

    /// **NO HAND-CRAFTED DUNGEON COULD EVER SPAWN, IN ANY WORLD.** `DG-3` entrances were
    /// anchored with `path.get(i)` where `i` is a SECTION index, but the bent trail is
    /// densified to ~171-226 vertices PER SECTION — so section 22's entrance was placed 33
    /// units from the hub instead of 2,099, and `dungeon_min_distance` (250) then rejected
    /// it as too close to town. A wrong index masked by a guard doing its job.
    ///
    /// This asserts the property that was violated: an anchor must sit inside the section's
    /// own radial band. It fails on the old code for every section past the first few.
    #[test]
    fn an_entrance_anchors_inside_its_own_section() {
        let b = Balance::load_default().unwrap();
        let mut arena = meld_world::Arena::generate(&b, 424242, false);
        let mut reach = 0.0f64;
        while reach < 1200.0 {
            reach += 60.0;
            arena.ensure_frontier(&b, reach);
        }
        let min_d = b.worldgen.dungeon_min_distance;
        let mut deep_enough = 0usize;
        for i in 1..arena.areas.len() {
            let (lo, hi, portal) =
                (arena.areas[i].start_x, arena.areas[i].end_x, arena.areas[i].portal);
            let seed = meld_world::section_seed(arena.seed, i);
            let Some((p0, _)) = entrance_anchor(&arena, lo, hi, portal, seed) else { continue };
            let d = (p0.x * p0.x + p0.y * p0.y).sqrt();
            assert!(
                d >= lo - 1.0 && d <= hi + 1.0,
                "section {i} spans {lo:.0}..{hi:.0} but its entrance anchored {d:.0}u out — \
                 that is the vertex-vs-section index bug"
            );
            if d >= min_d {
                deep_enough += 1;
            }
        }
        // …and the point of the fix: entrances now clear the doorstep guard, where before
        // **0 of 22** sections could. Without this the property above passes on a world
        // that still places nothing.
        assert!(
            deep_enough >= 5,
            "only {deep_enough} sections anchor past dungeon_min_distance ({min_d}) — \
             hand-crafted dungeons are still effectively absent"
        );
    }

    /// AND ONE REACHES THE PLAYER — the entrance is IN THE SNAPSHOT, tagged for the client.
    ///
    /// Placement is only half of "does a dungeon spawn". The other half is the wire: a
    /// `DungeonEntrance` the world rolled has to survive the interest cull and arrive as
    /// `entrance:<dungeon>:<bodies>`, or it is a door only the server knows about. This
    /// repo has shipped exactly that failure more than once — `pack:` drove combat for a
    /// long time without reaching the client, `boss_kind` never left the server, and a
    /// whole inland-water feature generated correctly behind a WGSL function nothing
    /// called.
    ///
    /// Driven through the real `stream_dungeon_entrances` + `snapshot_msgs` rather than a
    /// hand-built entity, and with the REAL `dungeon_spawn_chance` — a forced 1.0 would
    /// prove the plumbing while saying nothing about whether a world produces one. Seed 99
    /// is pinned because it is measured to place entrances by d1400. WHERE they land is not
    /// pinned: the world is shaped with `sin` and `cos`, which answer slightly differently on
    /// each platform, so a depth that is next to a door on Windows is nowhere near one on
    /// Linux. The player is stood beside whichever door the world placed.
    #[test]
    fn a_rolled_entrance_reaches_the_players_snapshot() {
        let (mut w, rx) = super::shifting_lands_tests::world(1_000_000, 1);
        std::mem::forget(rx);
        let b = w.balance.clone();
        // Seed 99, streamed past the barrow's ring.
        w.arena = meld_world::Arena::generate(&b, 99, false);
        for _ in 0..4096 {
            if w.arena.ensure_frontier(&b, 1400.0).is_empty() {
                break;
            }
        }
        w.run.add_party(vec![("p1".into(), "p1".into(), CharacterClass::Explorer, "r1".into())]);
        w.arena.add_avatar("p1".into(), 5.0);
        // The real streaming pass — entrances are placed inside the world tick.
        let _ = w.tick();
        assert!(
            !w.entrances.is_empty(),
            "seed 99 streamed to d1339 placed no dungeon entrance at all — the roll or the \
             biome pool is broken upstream of the wire"
        );
        let door = w.entrances[0].position;
        w.arena.avatar_mut("p1").expect("avatar").position = door;
        let tags: Vec<String> = w
            .snapshot_msgs()
            .iter()
            .filter(|o| o.player_id == "p1")
            .filter_map(|o| serde_json::from_str::<serde_json::Value>(o.payload.get()).ok())
            .flat_map(|v| {
                v.get("entities")
                    .and_then(|e| e.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|e| {
                                e.get("avatar_state")?.as_str().map(str::to_string)
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            })
            .collect();
        let entrance = tags.iter().find(|t| t.starts_with("entrance:"));
        assert!(
            entrance.is_some(),
            "the world placed {} entrance(s) and NONE reached the player's snapshot — a door \
             only the server knows about. Saw {} tags.",
            w.entrances.len(),
            tags.len()
        );
        let tag = entrance.unwrap();
        // `entrance:<dungeon>:<bodies>` — the client splits on this to name the dungeon and
        // warn how many heroes its doors want before a party commits to a space with no
        // Town Portal.
        let parts: Vec<&str> = tag.split(':').collect();
        assert_eq!(parts.len(), 3, "malformed entrance tag {tag:?}");
        assert!(
            meld_dungeon_content::by_name(parts[1]).is_some(),
            "{tag:?} names {:?}, which is not an authored dungeon",
            parts[1]
        );
        assert!(
            parts[2].parse::<usize>().is_ok_and(|n| (1..=4).contains(&n)),
            "{tag:?} advertises a body count nobody can muster"
        );
    }

    /// A STREAMED WORLD ACTUALLY CONTAINS DUNGEONS, AND THEY STAND ON DRY LAND.
    ///
    /// The guard above proves an entrance ANCHORS in its own section's band, which is what
    /// `#338` broke — but an anchor is not a dungeon. Everything after it can still yield
    /// nothing: the `dungeon_spawn_chance` roll, and `for_biome` returning an empty pool.
    /// That second one is not hypothetical — `DG-10` found `ashfall`, `tundra` and
    /// `amber_wood` shipping with no authored dungeon at all, so every section of three
    /// biomes rolled and silently hosted none while the whole suite stayed green.
    ///
    /// Measured across five seeds out to d1600: 72 of 97 sections clear the doorstep guard
    /// and **8** host an entrance, against 8.6 expected at a 12% roll. The floor here is
    /// deliberately far below that — this asks whether the feature EXISTS in a real world,
    /// not what its rate is, because the rate is a `[TUNABLE]` and a test that pins it
    /// fails on a balance change rather than on a bug.
    ///
    /// ⚠️ It also checks each one is somewhere a player can stand. `entrance_anchor`
    /// prefers the WEB, whose two endpoints are `nudge_to_walkable` — but `place_entrance`
    /// interpolates to a point BETWEEN them, and nothing validates that. A web edge runs
    /// 43-81 world units, so its midpoint can fall in water the endpoints missed.
    #[test]
    fn a_streamed_world_holds_dungeons_a_player_can_reach() {
        let b = Balance::load_default().unwrap();
        let chance = b.worldgen.dungeon_spawn_chance;
        let (min_d, pr) = (b.worldgen.dungeon_min_distance, b.worldgen.player_radius);
        let mut eligible = 0usize;
        let mut placed: Vec<(&str, String, Position)> = Vec::new();
        for seed in [1u64, 99, 424242] {
            let mut arena = meld_world::Arena::generate(&b, seed, false);
            let mut reach = 0.0f64;
            while reach < 1600.0 {
                reach += 60.0;
                arena.ensure_frontier(&b, reach);
            }
            for i in 1..arena.areas.len() {
                let a = &arena.areas[i];
                let (lo, hi, portal, biome) = (a.start_x, a.end_x, a.portal, a.biome);
                let seed_i = meld_world::section_seed(arena.seed, i);
                let Some((p0, p1)) = entrance_anchor(&arena, lo, hi, portal, seed_i) else {
                    continue;
                };
                if p0.distance_floor() < min_d as i64 {
                    continue;
                }
                eligible += 1;
                let Some(pl) = meld_dungeon_run::place_entrance(seed_i, biome, chance, p0, p1)
                else {
                    continue;
                };
                placed.push((pl.dungeon, biome.to_string(), pl.position));
                // Checked HERE, against the world it was placed in. Hoisting this below
                // the loop and regenerating one arena to check all of them would compare
                // seed 99's entrance against seed 1's shoreline and props — a different
                // world, so the check would be answering about terrain that is not there.
                let (x, y) = (pl.position.x as f32, pl.position.y as f32);
                assert!(
                    arena.shore().is_land(x, y),
                    "{} ({biome}, seed {seed}) is in the water at ({:.0},{:.0}) — \
                     `place_entrance` interpolates BETWEEN two nudged web endpoints and \
                     nothing checks the point it lands on",
                    pl.dungeon,
                    pl.position.x,
                    pl.position.y
                );
                let buried = arena.obstacles.iter().any(|o| {
                    let (dx, dy) = (o.position.x - pl.position.x, o.position.y - pl.position.y);
                    (dx * dx + dy * dy).sqrt() < o.radius + pr
                });
                assert!(
                    !buried,
                    "{} ({biome}, seed {seed}) is inside a prop at ({:.0},{:.0})",
                    pl.dungeon,
                    pl.position.x,
                    pl.position.y
                );
            }
        }
        assert!(
            eligible >= 20,
            "only {eligible} sections cleared the doorstep guard — the anchor is broken              upstream of the roll"
        );
        assert!(
            !placed.is_empty(),
            "{eligible} eligible sections and NOT ONE dungeon entrance across three worlds —              either the roll never fires or every biome's pool is empty (`for_biome`)"
        );
    }
}

#[cfg(test)]
mod watching_tests {
    use super::*;

    fn env(msg_type: &str) -> RawEnvelope {
        RawEnvelope {
            msg_type: msg_type.to_string(),
            seq: 1,
            ts: 0,
            payload: serde_json::json!({}),
        }
    }

    /// Did `player_id` get told `msg_type`, and what did it say?
    pub(super) fn sent(out: &[Outgoing], pid: &str, msg_type: &str) -> Option<serde_json::Value> {
        out.iter()
            .find(|o| o.player_id == pid && o.msg_type == msg_type)
            .map(|o| serde_json::from_str(o.payload.get()).expect("payload is json"))
    }

    /// A world with a fight already going: p1's party is locked in with the nearest
    /// creature, p2 is standing right beside them doing nothing at all.
    /// A deep world with one player standing in it, streamed out far enough that the
    /// arena holds thousands of things. Used by the two snapshot-cost guards below.
    /// `cargo test --release -p meld-server -- --ignored --nocapture tick_budget_at_depth`
    ///
    /// Not an assertion: the standing benchmark. A d1269 world with one roaming player, ticked
    /// two hundred times with the phase profiler on, and the snapshot's wire size beside it.
    /// Every performance change to the loop gets its before/after from here.
    #[test]
    #[ignore]
    fn tick_budget_at_depth() {
        let (mut w, _party) = a_deep_world_with_one_player();
        w.prof = crate::prof::Prof::new(true);
        // As the real client plays: delta snapshots. `MELD_BENCH_FULL=1` measures the full
        // ones the harnesses still receive.
        if std::env::var("MELD_BENCH_FULL").is_err() {
            w.set_delta_snapshots("p1", true);
        }
        let b = w.balance.clone();
        let at = w.arena.route_point_at(1269.0);
        // Stream past the lookahead so the frontier arm is quiet and the steady state is
        // what gets measured.
        for _ in 0..64 {
            if w.arena.ensure_frontier(&b, 1269.0 + b.worldgen.stream_lookahead + 50.0).is_empty() {
                break;
            }
        }
        if let Some(a) = w.arena.avatar_mut("p1") {
            a.position = at;
        }
        eprintln!(
            "world: {} creatures, {} obstacles, {} sections",
            w.arena.monsters.len(),
            w.arena.obstacles.len(),
            w.arena.areas.len()
        );
        let mut bytes = 0usize;
        let mut msgs = 0usize;
        let ticks = 200;
        let t0 = std::time::Instant::now();
        for i in 0..ticks {
            // A walking player, so the interest window moves and static entities enter and
            // leave it the way they do in play.
            if let Some(a) = w.arena.avatar_mut("p1") {
                a.position = Position::new(at.x + (i as f64) * 0.15, at.y);
            }
            let (out, _) = w.tick();
            for o in &out {
                if o.msg_type == "world.snapshot" {
                    bytes += o.payload.get().len();
                    msgs += 1;
                }
            }
        }
        let total = t0.elapsed().as_secs_f64() * 1000.0;
        eprintln!("{}", w.prof.take_report());
        let inner: Vec<String> = meld_world::profile::take()
            .into_iter()
            .map(|(n, v)| {
                if n.ends_with("_ns") {
                    format!("{n} {:.2}ms/tick", v as f64 / 1e6 / ticks as f64)
                } else {
                    format!("{n} {:.0}/tick", v as f64 / ticks as f64)
                }
            })
            .collect();
        eprintln!("step_creatures: {}", inner.join(" | "));
        eprintln!(
            "tick mean {:.2} ms | snapshot {} msgs, {:.1} KB each, {:.0} KB/s at 10 Hz",
            total / ticks as f64,
            msgs,
            bytes as f64 / msgs.max(1) as f64 / 1024.0,
            bytes as f64 / msgs.max(1) as f64 / 1024.0 * 10.0
        );
    }

    fn a_deep_world_with_one_player() -> (WorldActor, u32) {
        let (mut w, rx) = super::shifting_lands_tests::world(1_000_000, 1);
        std::mem::forget(rx);
        let b = w.balance.clone();
        for _ in 0..4096 {
            if w.arena.ensure_frontier(&b, 1269.0).is_empty() {
                break;
            }
        }
        let party = w
            .run
            .add_party(vec![("p1".into(), "p1".into(), CharacterClass::Explorer, "r1".into())]);
        w.arena.add_avatar("p1".into(), 5.0);
        (w, party)
    }

    /// **A SNAPSHOT IS BUILT FOR THE PLAYERS WHO CAN RECEIVE ONE, AND FOR NOBODY ELSE.**
    ///
    /// `snapshot_msgs` used to materialise a `SnapshotEntity` — with its `format!` tag —
    /// for every creature, obstacle, node, chest and structure in the arena, then cull
    /// per player. The world streams outward without bound, so at d1269 that was ~42,000
    /// entities built ten times a second, **and it cost the same while the only player
    /// was in a battle and received none of it**.
    ///
    /// This pins the structural half: the audience is the thing that bounds the work, a
    /// player in a fight is not in it, and its reach really is a bound rather than a
    /// formality. The cost half is the ratio test below.
    #[test]
    fn a_snapshot_is_built_only_for_players_who_can_receive_one() {
        let (mut w, party) = a_deep_world_with_one_player();
        let audience = w.snapshot_audience();
        assert_eq!(audience.viewers.len(), 1, "a roaming player is not an audience");
        assert!(!audience.unbounded, "the cull stood down for a player that has an avatar");

        // Its reach is a real bound: something on the far frontier is not built for it.
        let far = w
            .arena
            .monsters
            .iter()
            .max_by(|a, b| {
                let d = |m: &meld_world::MonsterSpawn| m.position.x.hypot(m.position.y);
                d(a).total_cmp(&d(b))
            })
            .map(|m| m.position)
            .expect("the deep world holds no creatures");
        assert!(!audience.sees(&far), "the cull reaches the frontier, so it bounds nothing");
        assert!(
            audience.sees(&w.arena.avatar("p1").expect("no avatar").position),
            "a viewer cannot see the ground it is standing on"
        );

        // And in a fight the audience is EMPTY: that player is on the battle screen being
        // driven by battle messages, so there is nobody to build a world for.
        let at = w
            .arena
            .monsters
            .iter()
            .find(|m| !m.defeated)
            .map(|m| m.position)
            .expect("nothing to fight");
        if let Some(a) = w.arena.avatar_mut("p1") {
            a.position = at;
        }
        w.start_battle("p1", party, 0);
        assert_eq!(w.battles.len(), 1, "the fixture did not start a fight");
        assert!(
            w.snapshot_audience().viewers.is_empty(),
            "a player in a battle is still being counted as a snapshot recipient"
        );
        assert!(w.snapshot_msgs().is_empty(), "a fighting player was sent an overworld snapshot");
    }

    /// Entity ids in the snapshot `pid` received this tick.
    ///
    /// Extracted rather than inlined at each call site, and written as a LOOP rather than
    /// an iterator chain: three copies of a ten-combinator `filter_map`/`flat_map` over
    /// `serde_json::Value` is the classic rustc inference blowup, and this crate is one
    /// 13k-line module that re-typechecks whole. Clippy on it went from minutes to
    /// three quarters of an hour when these went in as chains.
    fn snapshot_ids(out: &[Outgoing], pid: &str) -> Vec<String> {
        let mut ids = Vec::new();
        for o in out {
            if o.player_id != pid || o.msg_type != wm::Snapshot::TYPE {
                continue;
            }
            let Ok(v) = serde_json::from_str::<serde_json::Value>(o.payload.get()) else {
                continue;
            };
            let Some(list) = v["entities"].as_array() else { continue };
            for e in list {
                if let Some(id) = e["entity_id"].as_str() {
                    ids.push(id.to_string());
                }
            }
        }
        ids
    }

    /// **THE PRE-CULL MUST NEVER DROP WHAT A PERK EARNED.**
    ///
    /// `SC-5` builds the snapshot for the audience rather than for the world, so an entity
    /// outside every viewer's reach is never materialised at all. That is only safe while
    /// "reach" is the WIDEST way a viewer has of seeing something — and the per-player
    /// filters downstream are a pile of separate radii: the base interest cull, the
    /// Psyker/Iron Hull mob reveal, a hunt's quarry sense, and a crafter's node sense.
    ///
    /// A pre-cull that used only the base radius would compile, pass every existing test,
    /// and silently delete the one thing a Smithwright levelled its whole trade for. This
    /// puts an ore vein in the band between the two radii and insists it arrives.
    ///
    /// The SC-1 equivalence oracle cannot catch this: it compares the grid cull against a
    /// naive scan over an entity list that has ALREADY been built, which is exactly the
    /// step this change moved.
    #[test]
    fn a_perk_still_reaches_past_the_cull_that_was_added_under_it() {
        let (mut w, _) = a_deep_world_with_one_player();
        // A Smithwright deep enough that its Prospector's Eye out-reaches the base
        // interest radius — otherwise the band this test needs does not exist.
        w.party_classes.insert("p1".to_string(), vec![CharacterClass::Smithwright]);
        for r in w.run.runs.iter_mut() {
            r.run_level = 100;
        }
        let cell = w.balance.world.chunk_size.max(1) as f64;
        let radius = w.balance.world.interest_radius_chunks.max(0) as f64 * cell;
        let ore_reach = w.perks_for("p1").smithwright_ore_radius as f64;
        assert!(
            ore_reach > radius,
            "the fixture's Smithwright senses ore at {ore_reach} against a base cull of \
             {radius}, so there is no band to test in"
        );

        // An ore kind, taken from the registry rather than named — a hand-written key is a
        // key that gets renamed out from under the test.
        let ore_kind = w
            .balance
            .resource
            .iter()
            .find(|(_, r)| {
                meld_proto::materials::material(&r.material)
                    .is_some_and(|m| m.class == meld_proto::materials::MaterialClass::Ore)
            })
            .map(|(k, _)| k.clone())
            .expect("no ore resource in balance");

        let me = w.arena.avatar("p1").expect("no avatar").position;
        let put = |w: &mut WorldActor, id: &str, out: f64| {
            w.arena.resources.push(meld_world::ResourceNode {
                entity_id: id.to_string(),
                kind: ore_kind.clone(),
                position: Position::new(me.x + out, me.y),
                elevation: 0,
                remaining: 5,
                spent_tick: 0,
            });
        };
        // One in the band the perk opens, one past everything.
        put(&mut w, "vein-sensed", (radius + ore_reach) / 2.0);
        put(&mut w, "vein-far", ore_reach * 3.0);

        let out = w.snapshot_msgs();
        let seen = snapshot_ids(&out, "p1");
        assert!(
            seen.iter().any(|id| id == "vein-sensed"),
            "a vein inside the Smithwright's own sense radius was culled before it was \
             ever built — the pre-cull is narrower than the filters it is supposed to be a \
             superset of"
        );
        // …and the cull still culls, or this test would pass on a world that builds
        // everything and proves nothing.
        assert!(
            !seen.iter().any(|id| id == "vein-far"),
            "a vein three times past every radius was sent anyway"
        );
    }

    /// **THE ELEMENT REALLY REACHES THE CLIENT.** `battle.action_resolved` carries the
    /// `BattleActionKind` and never the ability, and a creature's kit lives in
    /// `meld-world`, which the client does not have — so without `damage_type` on the wire
    /// a fireball and a sword are indistinguishable and `battle_fx` has nothing to draw.
    ///
    /// This repo's recurring failure is a feature that is *generated* correctly and never
    /// consumed: a whole inland-water system rendered nothing, `pack:` drove combat for
    /// releases without reaching the client, and `bridges` was plumbed proto-to-view-struct
    /// with no consumer at all. Every one of those had a green suite. So this asserts the
    /// PAYLOAD a session actually receives, not the engine's own struct.
    #[test]
    fn the_blow_tells_the_client_what_it_was_made_of() {
        let mut w = a_fight_and_a_bystander();
        let hero = w.battles[0]
            .player_combatants
            .get("p1")
            .and_then(|h| h.first())
            .cloned()
            .expect("the fixture fielded nobody");
        let foe = w.battles[0]
            .monster_combatants
            .values()
            .next()
            .cloned()
            .expect("the fixture has nothing to hit");

        // Swing until one lands. The gauge has to fill first, so most submits are refused
        // — and a refusal is free, which is the whole point of `Battle::precheck`.
        //
        // The BATTLE is ticked, never the world: `a_fight_and_a_bystander` streams a world
        // out to d900, and six hundred full world ticks is minutes of wall clock for a
        // question that has nothing to do with the overworld.
        let bid = w.battles[0].battle_id.clone();
        let mut stamped = None;
        // ⚠️ A NAMED HELPER, NOT A CLOSURE PASSED TO `Option::filter`.
        //
        // The first cut of this test wrote `sent(..).filter(&landed)` over a closure
        // holding a nested `is_some_and(|e| e.iter().any(..))` chain on
        // `serde_json::Value`. That single expression took clippy on this crate from
        // **3 seconds to over 70 minutes**, and on a CI runner the job was killed 90
        // seconds into `meld-server` — twice, identically, with no diagnostic. A plain
        // `fn` with written-out types costs nothing and reads better.
        fn landed(v: &serde_json::Value) -> bool {
            let Some(effects) = v["effects"].as_array() else { return false };
            for e in effects {
                if e["amount"].as_i64().unwrap_or(0) > 0 {
                    return true;
                }
            }
            false
        }
        for n in 0..600 {
            let evs = match w.battle_by_id_mut(&bid) {
                Some(slot) => {
                    let mut evs = slot.battle.tick();
                    if let Ok(more) = slot.battle.submit(
                        &hero,
                        format!("a{n}"),
                        BattleActionKind::Attack,
                        Some(vec![foe.clone()]),
                        None,
                        None,
                    ) {
                        evs.extend(more);
                    }
                    evs
                }
                None => break,
            };
            let (out, _) = w.emit_battle_events(&bid, evs);
            if let Some(v) = sent(&out, "p1", wb::ActionResolved::TYPE) {
                if landed(&v) {
                    stamped = Some(v);
                    break;
                }
            }
        }
        let v = stamped.expect("nothing landed a damaging blow in 60s of fighting");
        assert!(
            !v["damage_type"].is_null(),
            "a blow that did damage reached the client with no element on it, so the arena \
             has nothing to draw: {v}"
        );
        // And it must be a type the client's own table knows, or it draws nothing anyway.
        let ty: meld_proto::enums::DamageType =
            serde_json::from_value(v["damage_type"].clone()).expect("damage_type is not a type");
        assert_ne!(
            ty,
            meld_proto::enums::DamageType::None,
            "a hero's basic attack rode the wire as TRUE damage — `UNARMED_ATTACK_TYPE` is \
             Blunt precisely so this cannot happen"
        );
    }

    /// **A CONTRACT WITH YOUR NAME ON IT IS TRACKED WHEREVER IT STANDS.**
    ///
    /// An FS-4 bounty mark is force-included in its owner's snapshot with NO distance test
    /// — that is what makes a contract findable rather than something you stumble on — and
    /// a mark is sighted at the depth the hunter's rank earned, which is usually well past
    /// the interest radius.
    ///
    /// `SC-5`'s pre-cull is positional, so it deletes exactly that. This is the case the
    /// audience cannot express as a radius, and the only entity in the world that needs an
    /// unconditional exemption from it.
    #[test]
    fn a_bounty_mark_survives_the_cull_however_far_out_it_stands() {
        let (mut w, _) = a_deep_world_with_one_player();
        let cell = w.balance.world.chunk_size.max(1) as f64;
        let radius = w.balance.world.interest_radius_chunks.max(0) as f64 * cell;
        let me = w.arena.avatar("p1").expect("no avatar").position;

        // Stand a mark for p1 far outside every radius anyone has, and an ownerless
        // creature beside it as the control.
        let out = radius * 8.0;
        for (id, owner) in [("mark-mine", "p1"), ("wild-thing", "")] {
            let mut m = w.arena.monsters[0].clone();
            m.entity_id = id.to_string();
            m.owner = owner.to_string();
            m.bounty = if owner.is_empty() { String::new() } else { "c1".to_string() };
            m.position = Position::new(me.x + out, me.y);
            m.defeated = false;
            m.in_battle = false;
            w.arena.monsters.push(m);
        }

        let seen = snapshot_ids(&w.snapshot_msgs(), "p1");
        assert!(
            seen.iter().any(|id| id == "mark-mine"),
            "a player's own bounty mark was culled for standing too far away — the one \
             creature a contract exists to point at"
        );
        // The control: an ordinary creature at the same spot is still culled, or the
        // exemption has quietly become "build the whole world".
        assert!(
            !seen.iter().any(|id| id == "wild-thing"),
            "an ownerless creature {out} units out was sent anyway"
        );
    }

    /// …and the cost follows the audience. A RATIO rather than a duration, for the same
    /// reason `the_creature_step_stays_linear_in_the_creature_count` is one: a duration
    /// bound on a box shared with twenty agents is either flaky or too loose to catch
    /// anything.
    ///
    /// Measured in release at d1269 (4,940 creatures, 37,076 obstacles): the roaming
    /// snapshot fell 8.9 ms -> 1.26 ms and the in-fight one 8.5 ms -> **0.035 ms**, a
    /// 240x gap. The bound below is 5x, so it fails only if the whole-world build is
    /// genuinely back rather than because the machine was busy.
    #[test]
    fn a_fight_does_not_pay_to_build_a_world_nobody_is_looking_at() {
        let (mut w, party) = a_deep_world_with_one_player();
        assert!(
            w.arena.monsters.len() > 1000,
            "the fixture's world is too small to measure ({} creatures)",
            w.arena.monsters.len()
        );
        let best_of = |w: &mut WorldActor, n: usize| {
            let mut best = f64::MAX;
            for _ in 0..n {
                let t = std::time::Instant::now();
                let _ = w.snapshot_msgs();
                best = best.min(t.elapsed().as_secs_f64());
            }
            best
        };
        let _ = best_of(&mut w, 5); // warm, so neither side pays a first-touch cost
        let roaming = best_of(&mut w, 20).max(1e-9);

        let at = w
            .arena
            .monsters
            .iter()
            .find(|m| !m.defeated)
            .map(|m| m.position)
            .expect("nothing to fight");
        if let Some(a) = w.arena.avatar_mut("p1") {
            a.position = at;
        }
        w.start_battle("p1", party, 0);
        let fighting = best_of(&mut w, 20);

        assert!(
            fighting * 5.0 < roaming,
            "the snapshot costs {:.3}ms with the only player in a fight against {:.3}ms \
             roaming — the whole world is being materialised for an audience of nobody",
            fighting * 1000.0,
            roaming * 1000.0,
        );
    }

    fn a_fight_and_a_bystander() -> WorldActor {
        let (mut w, rx) = super::shifting_lands_tests::world(1_000_000, 1);
        // The DB sink must outlive the world or every enqueue is a send error.
        std::mem::forget(rx);
        let p1 = w
            .run
            .add_party(vec![("p1".into(), "p1".into(), CharacterClass::Explorer, "r1".into())]);
        w.run
            .add_party(vec![("p2".into(), "p2".into(), CharacterClass::Explorer, "r2".into())]);
        w.arena.add_avatar("p1".into(), 5.0);
        w.arena.add_avatar("p2".into(), 5.0);
        let at = w.arena.monsters[0].position;
        for pid in ["p1", "p2"] {
            if let Some(a) = w.arena.avatar_mut(pid) {
                a.position = at;
            }
        }
        w.start_battle("p1", p1, 0);
        assert_eq!(w.battles.len(), 1, "the fixture did not start a fight");
        w
    }

    /// The feature, in one test: a bystander gets the whole fight and none of the
    /// commitment. `spectating` is on the wire and `your_combatant_ids` is empty, which
    /// together are what the client reads as "look, do not touch".
    #[test]
    fn a_bystander_can_watch_the_fight_without_being_in_it() {
        let mut w = a_fight_and_a_bystander();
        let (out, _) = w.handle_watch_battle("p2", env(wr::WatchBattle::TYPE));
        let started = sent(&out, "p2", wb::Started::TYPE).expect("no battle.started for the watcher");
        assert_eq!(started["spectating"], serde_json::json!(true));
        assert_eq!(
            started["your_combatant_ids"].as_array().map(Vec::len),
            Some(0),
            "a watcher was handed combatants to command"
        );
        assert!(
            started["enemies"].as_array().is_some_and(|e| !e.is_empty()),
            "the watcher was sent an empty fight"
        );
        // p1's party is still the only party IN it: watching must not merge you.
        assert_eq!(w.battles[0].parties.len(), 1, "watching joined the fight");
    }

    /// The whole point of the audience funnel. Every battle broadcast asks ONE question
    /// ("who is watching this fight"), so a watcher receives each new event type the day
    /// it is added — rather than the day somebody remembers to add them to its call site.
    #[test]
    fn every_battle_broadcast_reaches_the_watcher_including_the_gauges() {
        let mut w = a_fight_and_a_bystander();
        w.handle_watch_battle("p2", env(wr::WatchBattle::TYPE));
        let audience = w.audience_of(&w.battles[0]);
        assert!(audience.contains(&"p1".to_string()), "the fighter fell off its own fight");
        assert!(audience.contains(&"p2".to_string()), "the watcher is not on the funnel");
        // The gauges used to re-derive the party filter inline, which is exactly how a
        // watcher ends up receiving everything EXCEPT the thing that moves — a feed that
        // reads as the fight having frozen.
        let gauges = w.gauge_update_msgs(&w.battles[0]);
        assert!(
            gauges.iter().any(|o| o.player_id == "p2"),
            "the watcher was left out of the gauge stream"
        );
    }

    /// A watcher earns nothing and answers for nothing, so they are not a FIGHTER — the
    /// two lists are deliberately different, and the things a fight pays out read the
    /// narrower one.
    #[test]
    fn a_watcher_is_audience_and_never_a_fighter() {
        let mut w = a_fight_and_a_bystander();
        w.handle_watch_battle("p2", env(wr::WatchBattle::TYPE));
        assert_eq!(w.fighters_of(&w.battles[0]), vec!["p1".to_string()]);
    }

    /// A watcher owns no combatant, so every action they could send lands on the same
    /// refusal an impostor's would. No separate spectator guard to keep in sync.
    #[test]
    fn a_watcher_cannot_act_in_the_fight_they_are_watching() {
        let mut w = a_fight_and_a_bystander();
        w.handle_watch_battle("p2", env(wr::WatchBattle::TYPE));
        let bid = w.battles[0].battle_id.clone();
        let mut raw = env(wb::SubmitAction::TYPE);
        raw.payload = serde_json::json!({ "battle_id": bid, "action": "attack" });
        let (out, _) = w.handle_submit("p2", raw);
        assert!(
            sent(&out, "p2", ws::Error::TYPE).is_some(),
            "a watcher was allowed to act in somebody else's fight"
        );
    }

    /// **A REFUSED ACTION HANDS THE TURN BACK.** This is the "Second Wind locks the hero
    /// out" bug at the wire level, and the client half is what makes it a lock-out: the
    /// client drops a hero from its `ready` set the instant it fires an order, and
    /// `battle.turn_ready` is only emitted on the not-ready -> ready TRANSITION, which has
    /// already happened. So a refusal left the hero sitting on a full gauge that the client
    /// believed was spent — uncommandable, with no menu, until the 15 s auto-defend threw
    /// its turn away. Pressing an ability one Adrenaline short read, correctly, as that
    /// ability locking the hero out of the fight.
    ///
    /// Asserted on the REFUSAL rather than on any one cause: every check that can reject —
    /// the ones here today and the ones added later — goes back through this one point.
    #[test]
    fn a_refused_action_gives_the_hero_its_turn_back() {
        let mut w = a_fight_and_a_bystander();
        let bid = w.battles[0].battle_id.clone();
        let cid = w.battles[0]
            .player_combatants
            .get("p1")
            .and_then(|c| c.first())
            .cloned()
            .expect("the fixture's fighter owns no combatant");
        // Tick the hero up to a full gauge so it is genuinely owed a turn.
        for _ in 0..500 {
            w.battles[0].battle.tick();
            if w.battles[0].battle.awaiting_turn(&cid) {
                break;
            }
        }
        assert!(w.battles[0].battle.awaiting_turn(&cid), "the fixture never offered a turn");

        // An Attack with no target: refused, and a stand-in for every other refusal.
        let mut raw = env(wb::SubmitAction::TYPE);
        raw.payload = serde_json::json!({
            "battle_id": bid,
            "action_id": "a1",
            "actor_combatant_id": cid,
            "action": "attack",
        });
        let (out, _) = w.handle_submit("p1", raw);
        assert!(sent(&out, "p1", ws::Error::TYPE).is_some(), "the bad action was accepted");
        assert!(
            sent(&out, "p1", wb::TurnReady::TYPE).is_some(),
            "a refusal left the hero uncommandable - no turn_ready, so the client never \
             restores it to `ready` and the hero is locked out until the auto-act"
        );
        assert!(w.battles[0].battle.awaiting_turn(&cid), "the refusal ate the turn server-side");
    }

    /// You cannot watch and swing. Otherwise a player already fighting could open a
    /// second battle screen over the top of their own.
    #[test]
    fn you_cannot_watch_while_you_are_fighting() {
        let mut w = a_fight_and_a_bystander();
        let (out, _) = w.handle_watch_battle("p1", env(wr::WatchBattle::TYPE));
        assert!(sent(&out, "p1", ws::Error::TYPE).is_some(), "a fighter opened a spectator feed");
        assert!(w.watching.is_empty());
    }

    /// Stepping in ends looking on. Without this the watcher would hold a feed on the
    /// fight they are now standing in, and the sweep would close it a tick later —
    /// yanking them out of their own battle screen.
    #[test]
    fn joining_the_fight_you_were_watching_ends_the_watch() {
        let mut w = a_fight_and_a_bystander();
        w.handle_watch_battle("p2", env(wr::WatchBattle::TYPE));
        assert!(w.watching.contains_key("p2"));
        let (out, _) = w.handle_join_battle("p2", env(wr::JoinBattle::TYPE));
        assert!(!w.watching.contains_key("p2"), "the feed survived joining");
        assert!(sent(&out, "p2", wb::WatchEnded::TYPE).is_some(), "nothing closed the feed");
        assert!(!w.battles[0].spectators.contains("p2"), "a fighter is still on the watch list");
    }

    /// Walk out of range and the feed closes on its own — the same tick sweep that keeps
    /// it honest when the fight ends.
    #[test]
    fn walking_out_of_range_closes_the_feed() {
        let mut w = a_fight_and_a_bystander();
        w.handle_watch_battle("p2", env(wr::WatchBattle::TYPE));
        let far = w.balance.ai.watch_radius * 4.0;
        if let Some(a) = w.arena.avatar_mut("p2") {
            a.position = Position::new(a.position.x + far, a.position.y);
        }
        let out = w.sweep_watchers();
        let closed = sent(&out, "p2", wb::WatchEnded::TYPE).expect("the feed stayed open");
        assert_eq!(closed["reason"], serde_json::json!("out_of_range"));
        assert!(w.watching.is_empty());
    }

    /// `battle.ended` never reaches a watcher — it carries somebody else's XP and haul —
    /// so this is the ONLY thing that takes their screen down when the fight resolves.
    #[test]
    fn the_feed_closes_when_the_fight_it_was_watching_does() {
        let mut w = a_fight_and_a_bystander();
        w.handle_watch_battle("p2", env(wr::WatchBattle::TYPE));
        w.battles.clear(); // the fight resolved; its slot is gone
        let out = w.sweep_watchers();
        let closed = sent(&out, "p2", wb::WatchEnded::TYPE).expect("the feed outlived the fight");
        assert_eq!(closed["reason"], serde_json::json!("finished"));
    }

    /// Asking twice for the same feed is a no-op, not a re-send: the client fires this off
    /// a key, and a fresh `battle.started` per press would rebuild its battle screen.
    #[test]
    fn re_asking_for_the_feed_you_already_have_says_nothing() {
        let mut w = a_fight_and_a_bystander();
        w.handle_watch_battle("p2", env(wr::WatchBattle::TYPE));
        let (again, _) = w.handle_watch_battle("p2", env(wr::WatchBattle::TYPE));
        assert!(again.is_empty(), "the same feed was re-sent and would reset the screen");
    }

    /// Stopping is idempotent, because the client toggles it off one key.
    #[test]
    fn stopping_something_you_were_not_watching_is_not_an_error() {
        let mut w = a_fight_and_a_bystander();
        let (out, _) = w.handle_stop_watching("p2", env(wr::StopWatching::TYPE));
        assert!(out.is_empty());
    }

    /// CR-2: two mobs tearing at each other is a fight too, and it arrives as the same
    /// feed — one client path for both sources. Its `battle_id` is namespaced so an action
    /// aimed at it can never resolve against a real battle.
    ///
    /// Step the world until it starts a clash of its own, and report where.
    ///
    /// STILL NOT STAGED — hand-placing two hostile creatures would prove nothing about
    /// whether a player ever meets one, which is the whole point of these tests. But the
    /// wait got longer, and the reason is worth writing down: before `CR-11`, **57% of
    /// packs were spawned internally hostile** (a mixed pack's littles carried their own
    /// species' faction), so the first "turf war" a stepped world produced was almost always
    /// a pack murdering itself three units from where it spawned — instantly, which is why
    /// one 0.2 s step used to be enough. A pack runs with its leader now, so a clash has to
    /// be a genuine cross-faction meeting: two creatures from different packs wandering into
    /// each other, which placement's group-radius spacing rule keeps apart at spawn on
    /// purpose. Measured after the fix, the first real clash lands at ~2.6 s.
    fn step_until_a_clash(w: &mut WorldActor) -> Position {
        for _ in 0..600 {
            w.arena.step_creatures(0.1);
            if let Some(c) = w.arena.clashes.first() {
                return c.position;
            }
        }
        panic!(
            "the world started no clashes of its own in 60 s of stepping — hostile factions \
             are seeded into every biome roster precisely so this happens everywhere, so this \
             is a content regression rather than a slow seed"
        );
    }

    /// The clash is not staged: the world is stepped and one of the brawls it starts on
    /// its own is walked over to. Hostile factions are seeded into every biome roster
    /// precisely so this happens everywhere, and a test that hand-placed two creatures
    /// would prove nothing about whether the player ever meets one.
    #[test]
    fn a_creature_clash_is_watched_through_the_same_feed() {
        let mut w = a_fight_and_a_bystander();
        let at = step_until_a_clash(&mut w);
        let members = w.arena.clashes[0].members.clone();
        if let Some(a) = w.arena.avatar_mut("p2") {
            a.position = at;
        }

        let (out, _) = w.handle_watch_battle("p2", env(wr::WatchBattle::TYPE));
        let started = sent(&out, "p2", wb::Started::TYPE).expect("no feed for the clash");
        assert_eq!(started["spectating"], serde_json::json!(true));
        assert!(
            started["battle_id"].as_str().is_some_and(|id| id.starts_with("clash:")),
            "a clash borrowed a real battle id"
        );
        assert_eq!(
            started["enemies"].as_array().map(Vec::len),
            Some(members.len()),
            "the feed does not hold every body in the brawl"
        );
        // And an action aimed at it is refused, because there is no battle behind it.
        let mut raw = env(wb::SubmitAction::TYPE);
        raw.payload = serde_json::json!({
            "battle_id": started["battle_id"].as_str().unwrap_or_default(),
            "action": "attack",
        });
        let (refused, _) = w.handle_submit("p2", raw);
        assert!(sent(&refused, "p2", ws::Error::TYPE).is_some(), "a clash accepted a player action");
    }

    /// A clash that stops being a clash closes its feed. Not a nicety: the creatures are
    /// gone from the arena the moment they are pruned, so a feed left open would stream
    /// an empty roster forever.
    #[test]
    fn a_clash_that_ends_closes_its_feed() {
        let mut w = a_fight_and_a_bystander();
        w.watching.insert(
            "p2".to_string(),
            WatchFeed::Clash { anchor: "nothing-is-fighting".to_string(), roster: Vec::new() },
        );
        let out = w.sweep_watchers();
        let closed = sent(&out, "p2", wb::WatchEnded::TYPE).expect("the feed outlived the clash");
        assert_eq!(closed["reason"], serde_json::json!("finished"));
    }

    /// The wire path end to end: a clashing creature rides the snapshot with its marker,
    /// so the client can draw the ⚔ and the HP bar without asking anything else.
    ///
    /// Worth pinning at this level because the tag is the ONLY thing the client has to go
    /// on — the clash itself lives entirely server-side, and a marker that never left the
    /// server would make the whole of `CR-2`'s visibility invisible while every
    /// world-level test still passed.
    #[test]
    fn a_clashing_creature_says_so_in_the_snapshot() {
        let mut w = a_fight_and_a_bystander();
        let at = step_until_a_clash(&mut w);
        if let Some(a) = w.arena.avatar_mut("p2") {
            a.position = at;
        }
        let out = w.snapshot_msgs();
        let snap = sent(&out, "p2", wm::Snapshot::TYPE).expect("no snapshot for the bystander");
        let tagged: Vec<String> = snap["entities"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| e["avatar_state"].as_str())
            .filter(|s| s.starts_with("mob:") && s.ends_with(":clash"))
            .map(String::from)
            .collect();
        assert!(
            !tagged.is_empty(),
            "the brawl the player is standing in the middle of is unmarked: {:?}",
            snap["entities"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| e["avatar_state"].as_str())
                .filter(|s| s.starts_with("mob:"))
                .collect::<Vec<_>>()
        );
        // The faction still reads cleanly with a marker appended — reading it with a
        // `split_once` is what swallowed `hostile:quarry` whole once already.
        for tag in &tagged {
            let mut parts = tag.split(':');
            assert_eq!(parts.next(), Some("mob"));
            assert!(parts.next().is_some_and(|k| !k.is_empty()), "{tag}");
            assert!(parts.next().is_some_and(|f| !f.is_empty()), "{tag}");
        }
    }

    /// FS-4: a named boss SAYS WHICH BOSS IT IS in the snapshot.
    ///
    /// A boss overlays a host creature — `monster_kind` stays the wildlife it rode in on —
    /// so until this token existed the identity reached the client only at battle assembly.
    /// An end-fight peer, a Gatekeeper standing in the pass and a bounty mark all rode the
    /// wire as `mob:bog_stinger:beast` and drew as ordinary fauna: the thing the whole walk
    /// out is pointed at was invisible as anything special until you touched it. Exactly
    /// the failure the `pack:` token had, and worth pinning at THIS level because the tag is
    /// the only thing the client has to go on — the boss identity is otherwise entirely
    /// server-side, and every world-level test would keep passing with it stripped.
    ///
    /// One tag covers all three creation sites (the end fight, both Gatekeeper placements,
    /// bounty marks) because they all set the same field on the same struct.
    #[test]
    fn a_boss_says_which_boss_it_is_in_the_snapshot() {
        let (mut w, rx) = super::shifting_lands_tests::world(1_000_000, 1);
        std::mem::forget(rx);
        w.run
            .add_party(vec![("p1".into(), "p1".into(), CharacterClass::Explorer, "r1".into())]);
        w.arena.add_avatar("p1".into(), 5.0);
        let (id, kind, faction, boss, at) = w
            .arena
            .monsters
            .iter()
            .find(|m| !m.boss_kind.is_empty())
            .map(|m| {
                (
                    m.entity_id.clone(),
                    m.monster_kind.clone(),
                    m.faction.clone(),
                    m.boss_kind.clone(),
                    m.position,
                )
            })
            .expect("a world streamed past several biome seams placed no boss at all");
        // Stand on it, so the interest cull cannot be what decides the assertion.
        if let Some(a) = w.arena.avatar_mut("p1") {
            a.position = at;
        }
        let out = w.snapshot_msgs();
        let snap = sent(&out, "p1", wm::Snapshot::TYPE).expect("no snapshot for the diver");
        let entities: Vec<&serde_json::Value> =
            snap["entities"].as_array().into_iter().flatten().collect();
        let tag = entities
            .iter()
            .find(|e| e["entity_id"] == serde_json::json!(id))
            .and_then(|e| e["avatar_state"].as_str())
            .expect("the boss the player is standing on is not in their own snapshot");
        assert_eq!(
            tag,
            format!("mob:{kind}:{faction}:boss:{boss}"),
            "the boss rode the wire as its host creature"
        );
        // The key has to be one the CLIENT can resolve, or the tag names something that
        // has neither a sprite set nor a title on the far side.
        assert!(
            meld_proto::bosses::display_name(&boss).is_some(),
            "{boss} is not in the shared boss registry"
        );
        // …and ordinary fauna still names no boss: the token is an identity, not a field
        // every creature carries an empty copy of.
        let plain: Vec<&str> = entities
            .iter()
            .filter_map(|e| e["avatar_state"].as_str())
            .filter(|s| s.starts_with("mob:") && !s.contains(":boss:"))
            .collect();
        assert!(!plain.is_empty(), "every creature in the snapshot claimed to be a boss");
    }

    /// CR-2: a creature that survives a fight resumes roaming WOUNDED.
    ///
    /// The bug this pins: every point the party landed was forgotten the moment the battle
    /// slot dropped, so fleeing a fight you had nearly won reset the creature to full and
    /// the whole encounter had to be paid for again — and softening something up to come
    /// back for it later was impossible.
    ///
    /// The wound rides back as a FRACTION rather than as the raw battle number — the rule
    /// the write-back actually holds, and the one thing that kept it honest back when
    /// `encounter_party_scale` multiplied the pool by the size of the party facing it.
    #[test]
    fn a_creature_that_survives_a_fight_stays_wounded() {
        let mut w = a_fight_and_a_bystander();
        let bid = w.battles[0].battle_id.clone();
        let (creature, cid) = w.battles[0]
            .monster_combatants
            .iter()
            .map(|(e, c)| (e.clone(), c.clone()))
            .next()
            .expect("the fight knows no creature to carry a wound back to");
        let full = w.arena.monster_by_id(&creature).map(|m| m.max_hp).expect("no such creature");
        assert_eq!(
            w.arena.monster_by_id(&creature).map(|m| m.hp),
            Some(full),
            "the fixture's creature was already hurt"
        );

        // Actually fight it. The engine's own timeout auto-DEFENDS rather than attacking,
        // so a party that never submits never lands anything — swing for real instead.
        let heroes: Vec<String> =
            w.battles[0].player_combatants.get("p1").cloned().unwrap_or_default();
        let mut left = 1.0;
        let mut swing = 0u64;
        for _ in 0..600 {
            if w.battles.is_empty() {
                break;
            }
            let _ = w.battles[0].battle.tick();
            for h in &heroes {
                swing += 1;
                let _ = w.battles[0].battle.submit(
                    h,
                    format!("a{swing}"),
                    BattleActionKind::Attack,
                    Some(vec![cid.clone()]),
                    None,
                    None,
                );
            }
            if let Some((hp, max)) = w.battles[0].battle.combatant_health(&cid) {
                left = (hp.max(0) as f64) / (max as f64);
                if left < 0.9 {
                    break;
                }
            }
        }
        assert!(left < 0.9, "the party never landed a blow in 60s of fight");

        // Flee: the party bolts, the creature lives — and keeps the damage.
        w.handle_battle_end(&bid, BattleOutcome::Fled);
        let m = w.arena.monster_by_id(&creature).expect("the creature vanished");
        assert!(!m.in_battle, "a fled-from creature never resumed roaming");
        assert!(m.hp < full, "the wound was forgotten: {} of {full}", m.hp);
        assert!(m.hp >= 1, "a creature the engine says is alive was written back dead");
        assert_eq!(m.max_hp, full, "the wound shrank the creature instead of hurting it");
        // The fraction, not the raw number.
        let carried = (m.hp as f64) / (full as f64);
        assert!(
            (carried - left).abs() < 0.02,
            "the fight left it at {left:.3} but the world says {carried:.3}"
        );
    }

    /// You can SEE further than you can reach, and watching commits nothing — so the
    /// radius that offers a look must be the wider of the two. Reversed, the only fight
    /// you could watch would be one you were already close enough to walk into.
    #[test]
    fn you_can_watch_from_further_than_you_can_join() {
        let b = Balance::load_default().unwrap();
        assert!(
            b.ai.watch_radius > b.ai.join_radius,
            "watch_radius {} is not wider than join_radius {}",
            b.ai.watch_radius,
            b.ai.join_radius
        );
    }
}

/// GR-2: the durability tax follows the hero who FELL. These hold the two halves the
/// old wipe-scoped sink could not express — one hero going down while the party lives,
/// and a wipe being nothing more than every hero going down at once.
#[cfg(test)]
mod hero_fall_tax_tests {
    use super::*;
    use meld_dungeon_run::TrapHit;

    fn a_party_in_the_field(hp: Vec<i32>) -> (WorldActor, mpsc::UnboundedReceiver<DbWrite>) {
        let (mut w, rx) = super::shifting_lands_tests::world(1_000_000, 1);
        w.run
            .add_party(vec![("p1".into(), "p1".into(), CharacterClass::Explorer, "r1".into())]);
        w.arena.add_avatar("p1".into(), 5.0);
        w.hero_hp.insert("p1".into(), hp);
        (w, rx)
    }

    fn drained(rx: &mut mpsc::UnboundedReceiver<DbWrite>) -> Vec<DbWrite> {
        let mut out = Vec::new();
        while let Ok(w) = rx.try_recv() {
            out.push(w);
        }
        out
    }

    fn falls_of(writes: &[DbWrite]) -> Vec<(String, i32, u32)> {
        writes
            .iter()
            .filter_map(|w| match w {
                DbWrite::HeroFalls(pid, slot, n) => Some((pid.clone(), *slot, *n)),
                _ => None,
            })
            .collect()
    }

    fn a_death_was_recorded(writes: &[DbWrite]) -> bool {
        writes.iter().any(|w| matches!(w, DbWrite::Death(_)))
    }

    /// The whole change, in one test: a trap kills ONE hero, the party walks on, and
    /// that hero's gear is billed while nobody else's is. Under the old rule this run
    /// paid nothing at all — the sink fired only when the run itself ended.
    #[test]
    fn one_hero_falling_bills_that_hero_and_the_run_continues() {
        let (mut w, mut rx) = a_party_in_the_field(vec![1, 9_999, 9_999, 9_999]);
        let out = w.apply_trap_hit("p1", &TrapHit { kind: "dart".into(), severity: 0 });
        let writes = drained(&mut rx);
        assert_eq!(
            falls_of(&writes),
            vec![("p1".to_string(), 0, 1)],
            "only the hero the trap put down owes anything"
        );
        assert!(!a_death_was_recorded(&writes), "the party survived; the run has not ended");
        assert!(out.is_empty(), "a survivable trap should not end the run");
    }

    /// A wipe is not its own rule any more — it is four falls, so it arrives as four
    /// charges. If this ever regresses to a single whole-party write, the tax stops
    /// being able to say WHICH hero fell.
    #[test]
    fn a_wipe_is_every_hero_falling_and_nothing_more() {
        let (mut w, mut rx) = a_party_in_the_field(vec![1, 1, 1, 1]);
        let _ = w.apply_trap_hit("p1", &TrapHit { kind: "pit".into(), severity: 0 });
        let writes = drained(&mut rx);
        let mut slots: Vec<i32> = falls_of(&writes).into_iter().map(|(_, s, _)| s).collect();
        slots.sort();
        assert_eq!(slots, vec![0, 1, 2, 3], "each hero pays for its own fall, once");
        assert!(
            a_death_was_recorded(&writes),
            "a wipe still ends the run — that is what takes the standard gear"
        );
    }

    /// The headline claim, end to end: a hero falls in a fight the party goes on to
    /// WIN, and the tax still lands. This is what the old rule could not do — the sink
    /// fired on the run's terminal transition, so a party that lost a hero and then
    /// won, extracted, and went home paid nothing for it, and durability was a death
    /// penalty rather than the repair sink GDD §7 specifies.
    #[test]
    fn a_hero_that_fell_pays_even_when_the_party_wins() {
        let (mut w, mut rx) = super::shifting_lands_tests::world(1_000_000, 1);
        let party = w
            .run
            .add_party(vec![("p1".into(), "p1".into(), CharacterClass::Explorer, "r1".into())]);
        w.arena.add_avatar("p1".into(), 5.0);
        let at = w.arena.monsters[0].position;
        if let Some(a) = w.arena.avatar_mut("p1") {
            a.position = at;
        }
        // The hero walks in on its last hit point, so the creature's first blow puts it
        // down. Carried HP is how a wound crosses between fights, so this is a state a
        // real party reaches by taking a bad encounter and pressing on.
        w.hero_hp.insert("p1".into(), vec![1]);
        w.start_battle("p1", party, 0);
        assert_eq!(w.battles.len(), 1, "the fixture did not start a fight");
        let bid = w.battles[0].battle_id.clone();
        let hero = w.battles[0]
            .player_combatants
            .get("p1")
            .and_then(|c| c.first().cloned())
            .expect("the hero has no combatant");
        let _ = drained(&mut rx);

        // Let the creature act. The hero never swings — the engine's timeout
        // auto-DEFENDS, and defending does not save a hero on 1 HP.
        for _ in 0..900 {
            if w.battles.is_empty() || w.battles[0].battle.combatant_falls(&hero) > 0 {
                break;
            }
            let _ = w.battles[0].battle.tick();
        }
        assert_eq!(
            w.battles[0].battle.combatant_falls(&hero),
            1,
            "the creature never put the hero down, so there is nothing to charge"
        );

        // The party finishes the fight anyway. Victory, not defeat — the point.
        let (out, _) = w.handle_battle_end(&bid, BattleOutcome::Victory);
        let writes = drained(&mut rx);

        // And the player is TOLD, on the same card that reports the XP and the loot. A
        // charge nobody is shown is a charge that reads as a bug the next time they open
        // the Vault.
        let ended = super::watching_tests::sent(&out, "p1", wb::Ended::TYPE)
            .expect("no battle.ended for the fighter");
        let charged = ended["gear_worn"].as_array().expect("gear_worn missing from the wire");
        assert_eq!(charged.len(), 1, "the fallen hero was left off the report: {ended}");
        assert_eq!(charged[0]["falls"], serde_json::json!(1));
        assert_eq!(
            charged[0]["durability_lost"],
            serde_json::json!(w.balance.loot.durability_loss_per_fall),
            "the card quoted a different number than the tax charges"
        );
        assert_eq!(
            falls_of(&writes),
            vec![("p1".to_string(), 0, 1)],
            "a hero fell and the win wrote it off"
        );
        assert!(
            !a_death_was_recorded(&writes),
            "nobody's run ended — a fallen hero is not a wipe"
        );
    }

    /// The other direction, and the one a per-fall tax could get wrong: heroes who
    /// were merely HURT owe nothing.
    #[test]
    fn a_hero_that_survives_the_blow_pays_nothing() {
        let (mut w, mut rx) = a_party_in_the_field(vec![9_999, 9_999, 9_999, 9_999]);
        let _ = w.apply_trap_hit("p1", &TrapHit { kind: "dart".into(), severity: 0 });
        let writes = drained(&mut rx);
        let charged = falls_of(&writes);
        assert!(charged.is_empty(), "nobody went down, yet gear was billed: {charged:?}");
    }
}

/// **SC-3 — the Router shards, and a world is a place you can name.**
///
/// These are the CI-gating half: `qa/two_worlds.rs` drives the same claims through real
/// bot clients over the real wire, but `qa/` is deliberately out of CI, so the routing
/// invariants are held here where `make check` runs them.
#[cfg(test)]
mod sharding_tests {
    use super::*;

    fn balance() -> Arc<Balance> {
        Arc::new(Balance::load_default().unwrap())
    }

    /// A Router with `n` connected sessions named `p0..pn`, and the receivers kept alive
    /// (dropping them makes `dispatch` treat every client as gone).
    async fn router(n: usize) -> (GameState, Vec<mpsc::Receiver<String>>, Vec<String>) {
        let (tx, _rx) = mpsc::unbounded_channel();
        // `Db` is only touched by the async flush paths; nothing here reaches Postgres.
        let db = Db::connect("memory://sharding", 4).await.unwrap();
        let mut g =
            GameState::new(balance(), db, tx, meld_api::WorldBoard::new(), meld_api::GearDirty::new());
        let (mut rxs, mut ids) = (Vec::new(), Vec::new());
        for i in 0..n {
            let pid = format!("p{i}");
            let (out, rx) = mpsc::channel(256);
            g.sessions.insert(
                pid.clone(),
                Session {
                    username: pid.clone(),
                    out,
                    session_id: pid.clone(),
                    seq_out: 2,
                    last_client_seq: 0,
                    world: None,
                    gear_bonuses: Vec::new(),
                    forging_level: None,
                    character_class: CharacterClass::Explorer,
                    party_comp: None,
                    hero_names: None,
                    hero_rows: None,
                    has_dived: true,
                    tutorial_town_seen: true,
                    tutorial_run_seen: true,
                    deepest_ever: 0,
                    unlocks: None,
                    pending_materials: Vec::new(),
                    hunts: None,
                    snap_delta: false,
                },
            );
            g.order.push(pid.clone());
            rxs.push(rx);
            ids.push(pid);
        }
        (g, rxs, ids)
    }

    /// The headline claim. Two divers naming two seeds get two worlds, each is routed to
    /// its own, and neither world's roster holds the other's player — which is what makes
    /// the isolation structural rather than a filter somebody has to remember to apply.
    #[tokio::test]
    async fn two_seeds_are_two_worlds() {
        let (mut g, _rx, ids) = router(2).await;
        g.dive_as(vec![ids[0].clone()], &ids[0], false, Some(111));
        g.dive_as(vec![ids[1].clone()], &ids[1], false, Some(222));

        assert_eq!(g.worlds.len(), 2, "two seeds should have built two worlds");
        assert_eq!(g.sessions[&ids[0]].world.as_deref(), Some("111"));
        assert_eq!(g.sessions[&ids[1]].world.as_deref(), Some("222"));
        for (key, seed, mine, theirs) in
            [("111", 111u64, &ids[0], &ids[1]), ("222", 222, &ids[1], &ids[0])]
        {
            let w = &g.worlds[key];
            assert_eq!(w.arena.seed, seed, "world {key} should be generated from its own seed");
            assert!(w.run.runs.iter().any(|r| &r.player_id == mine));
            assert!(
                !w.run.runs.iter().any(|r| &r.player_id == theirs),
                "world {key} holds a diver who asked for the other seed"
            );
        }
    }

    /// The other half, and the one that stops `seed` from being decorative: a field that
    /// was parsed and ignored — every dive getting its own private world — would satisfy
    /// the isolation test above perfectly.
    #[tokio::test]
    async fn one_seed_is_one_world() {
        let (mut g, _rx, ids) = router(2).await;
        g.dive_as(vec![ids[0].clone()], &ids[0], false, Some(777));
        g.dive_as(vec![ids[1].clone()], &ids[1], false, Some(777));

        assert_eq!(g.worlds.len(), 1, "one seed should be one place");
        let w = &g.worlds["777"];
        assert!(w.run.runs.iter().any(|r| r.player_id == ids[0]));
        assert!(w.run.runs.iter().any(|r| r.player_id == ids[1]));
    }

    /// DG-12: a co-op lobby created for dungeon mode takes its whole group down ONE delve
    /// together, and nobody else who happens to be in that world goes with them.
    #[tokio::test]
    async fn a_dungeon_mode_lobby_goes_down_one_delve_together() {
        let (mut g, _rx, ids) = router(3).await;
        let raw = |t: &str, seq: u32, payload: serde_json::Value| RawEnvelope {
            msg_type: t.into(),
            seq,
            ts: 0,
            payload,
        };
        g.dive_as(vec![ids[2].clone()], &ids[2], false, None);
        let _ = g.handle_lobby_create(&ids[0], raw(wl::Create::TYPE, 1, serde_json::json!({ "dungeon_mode": true })));
        let code = g.player_lobby[&ids[0]].clone();
        let _ = g.handle_lobby_join(&ids[1], raw(wl::Join::TYPE, 1, serde_json::json!({ "code": code })));
        for p in &ids[..2] {
            let _ = g.handle_lobby_ready(p, raw(wl::Ready::TYPE, 2, serde_json::json!({ "ready": true })));
        }
        let _ = g.handle_lobby_start(&ids[0], 3);
        let key = g.sessions[&ids[0]].world.clone().expect("in a world");
        let theirs = g.sessions[&ids[2]].world.clone().expect("the stranger is in a world");
        assert_ne!(theirs, key, "a delve is its party's own world (DG-40)");
        let w = &g.worlds[&key];
        let a = w.dungeon_of(&ids[0]).expect("the host is inside");
        assert_eq!(w.dungeon_of(&ids[1]).map(|d| d.0), Some(a.0), "the joiner is in the same copy");
        assert!(g.worlds[&theirs].dungeon_of(&ids[2]).is_none(), "the stranger at the hub stayed on the overworld");
    }

    /// DG-12: a dungeon-mode dive starts the party inside a delve, with no env var.
    #[tokio::test]
    async fn a_dungeon_mode_dive_starts_inside_a_delve() {
        let (mut g, _rx, ids) = router(1).await;
        g.form_run(Dive { dungeon_mode: true, ..Dive::arriving(vec![ids[0].clone()], &ids[0]) });
        let key = g.sessions[&ids[0]].world.clone().expect("in a world");
        let w = &g.worlds[&key];
        let (dkey, floor) = w.dungeon_of(&ids[0]).expect("inside a dungeon");
        assert_eq!(floor, 0);
        assert!(w.dungeons[&dkey].def().delve, "the dungeon is a delve");
    }

    /// DG-40: there is no overworld above a dungeon-mode delve. Nothing is generated,
    /// stepped, Shifted, listed or saved for it, nobody is matched into it, and it goes
    /// with its last diver. Held as structure, so it cannot come to depend on how large
    /// an overworld is.
    #[tokio::test]
    async fn a_delve_has_no_overworld_above_it() {
        let (mut g, _rx, ids) = router(2).await;
        g.form_run(Dive { dungeon_mode: true, ..Dive::arriving(vec![ids[0].clone()], &ids[0]) });
        let key = g.sessions[&ids[0]].world.clone().expect("in a world");
        {
            let w = g.worlds.get_mut(&key).unwrap();
            assert!(w.delve_only() && w.dungeon_of(&ids[0]).is_some());
            w.tick_count = 1_000_000;
            for _ in 0..50 {
                let _ = w.tick();
            }
            assert!(w.arena.areas.is_empty(), "a section was generated");
            assert!(w.arena.monsters.is_empty() && w.arena.obstacles.is_empty());
            assert!(w.pending_frontier.is_none(), "a frontier job was started");
            assert_eq!(w.shift_generation, 0, "a Shift ran over nothing");
            assert_eq!(w.arena.avatar(&ids[0]).map(|a| a.state.as_str()), Some("in_dungeon"));
        }
        g.publish_worlds();
        assert!(g.board.live().is_empty(), "a delve was listed as a world to join");

        g.dive_as(vec![ids[1].clone()], &ids[1], false, None);
        let open = g.sessions[&ids[1]].world.clone().expect("in a world");
        assert_ne!(open, key, "an overworld diver was matched into a delve");
        assert!(!g.worlds[&open].arena.areas.is_empty(), "world mode still has its world");

        g.release_from_run(&ids[0]);
        assert!(!g.worlds.contains_key(&key), "an empty delve world outlived its party");
    }

    /// DG-40: a delve is private even when two parties name one seed. With a cap of one diver
    /// the second would have been put in line for the first one's world, and let out of the
    /// line into an overworld.
    #[tokio::test]
    async fn two_parties_on_one_named_seed_get_two_delves() {
        let (mut g, _rx, ids) = router(2).await;
        let mut b = Balance::load_default().unwrap();
        b.world.max_divers_per_world = 1;
        g.balance = Arc::new(b);
        for who in &ids {
            g.form_run(Dive {
                dungeon_mode: true,
                seed: Some(777),
                ..Dive::arriving(vec![who.clone()], who)
            });
        }
        assert!(g.queues.is_empty(), "somebody was put in line for a delve");
        let keys: Vec<String> =
            ids.iter().map(|p| g.sessions[p].world.clone().expect("in a world")).collect();
        assert_ne!(keys[0], keys[1]);
        for (who, key) in ids.iter().zip(&keys) {
            let w = &g.worlds[key];
            assert_eq!(w.arena.seed, 777, "the named seed is still the one drawn from");
            assert_eq!(w.run.runs.len(), 1);
            assert!(w.dungeon_of(who).is_some(), "inside a delve");
        }

        g.release_from_run(&ids[0]);
        assert!(!g.worlds.contains_key(&keys[0]));
        assert_eq!(g.sessions[&ids[1]].world.as_ref(), Some(&keys[1]), "the other party plays on");
        assert!(g.worlds[&keys[1]].dungeon_of(&ids[1]).is_some());
    }

    /// DG-40: a delve floor is sent as what changed. A party standing still costs a few
    /// bytes a tick, not the floor again.
    #[tokio::test]
    async fn a_still_party_is_not_sent_the_floor_again() {
        let (mut g, _rx, ids) = router(1).await;
        g.form_run(Dive { dungeon_mode: true, ..Dive::arriving(vec![ids[0].clone()], &ids[0]) });
        let key = g.sessions[&ids[0]].world.clone().expect("in a world");
        let w = g.worlds.get_mut(&key).unwrap();
        w.set_delta_snapshots(&ids[0], true);
        w.battle_immune_until.insert(ids[0].clone(), u64::MAX);
        let mut snapshot = || -> wm::Snapshot {
            let (out, _) = w.tick();
            let o = out.iter().find(|o| o.msg_type == "world.snapshot").expect("a snapshot");
            serde_json::from_str(o.payload.get()).expect("json")
        };
        let first = snapshot();
        assert!(!first.delta && first.entities.len() > 10, "the first is the whole view");
        let next = snapshot();
        assert!(next.delta);
        assert!(
            next.entities.len() * 4 < first.entities.len(),
            "{} of {} rows resent",
            next.entities.len(),
            first.entities.len()
        );
    }

    /// `cargo test --release -p meld-server -- --ignored --nocapture tick_budget_in_a_delve`
    ///
    /// Not an assertion: `tick_budget_at_depth`'s delve half. A dungeon-mode dive by the
    /// real door, timed, then 200 ticks of a party walking its first floor.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn tick_budget_in_a_delve() {
        let (mut g, _rx, ids) = router(1).await;
        let t0 = std::time::Instant::now();
        g.form_run(Dive {
            dungeon_mode: true,
            delve: Some("underfold".to_string()),
            ..Dive::arriving(vec![ids[0].clone()], &ids[0])
        });
        let entry = t0.elapsed().as_secs_f64() * 1000.0;
        let key = g.sessions[&ids[0]].world.clone().expect("in a world");
        let w = g.worlds.get_mut(&key).unwrap();
        assert!(w.dungeon_of(&ids[0]).is_some(), "inside");
        w.prof = crate::prof::Prof::new(true);
        w.set_delta_snapshots(&ids[0], true);
        w.battle_immune_until.insert(ids[0].clone(), u64::MAX);
        // Stand clear of the door and the stairs, or a walking party leaves the delve and
        // the rest of the run measures something else.
        let (dkey, floor) = w.dungeon_of(&ids[0]).unwrap();
        let d = w.dungeons.get_mut(&dkey).unwrap();
        let grid = &d.def().grids[floor];
        let ways: Vec<Position> = d
            .def()
            .placements
            .iter()
            .filter(|p| p.floor == floor)
            .map(|p| meld_dungeon_run::cell_center(p.x, p.y))
            .collect();
        let at = (0..grid.width)
            .flat_map(|x| (0..grid.height).map(move |y| meld_dungeon_run::cell_center(x, y)))
            .find(|p| {
                (-2..=2).all(|dx| d.walkable(floor, Position::new(p.x + dx as f64, p.y)))
                    && ways.iter().all(|w| w.distance_to(p) > 4.0)
            })
            .expect("open floor");
        d.take_stair(&ids[0], floor, at);
        eprintln!(
            "dive-to-delve {entry:.0} ms | arena: {} sections, {} creatures, {} obstacles",
            w.arena.areas.len(),
            w.arena.monsters.len(),
            w.arena.obstacles.len()
        );
        let ticks = 600;
        let (mut bytes, mut msgs, mut worst) = (0usize, 0usize, 0.0f64);
        let mut samples = Vec::with_capacity(ticks);
        for i in 0..ticks {
            let (x, y) = (if (i / 3) % 2 == 0 { 1.0 } else { -1.0 }, 0.0);
            let _ = w.dungeon_move(
                &ids[0],
                &wm::MoveIntent { move_dir: wm::MoveDir { x, y }, input_seq: i as u32, client_pos: Position::new(0.0, 0.0) },
            );
            let t = std::time::Instant::now();
            let (out, _) = w.tick();
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            worst = worst.max(ms);
            samples.push(ms);
            for o in &out {
                if o.msg_type == "world.snapshot" {
                    bytes += o.payload.get().len();
                    msgs += 1;
                }
            }
        }
        assert!(w.dungeon_of(&ids[0]).is_some(), "the party left the delve");
        samples.sort_by(f64::total_cmp);
        eprintln!("{}", w.prof.take_report());
        eprintln!(
            "tick mean {:.3} p50 {:.3} p95 {:.3} max {worst:.3} ms | snapshot {msgs} msgs, {:.2} KB each",
            samples.iter().sum::<f64>() / ticks as f64,
            samples[ticks / 2],
            samples[ticks * 95 / 100],
            bytes as f64 / msgs.max(1) as f64 / 1024.0
        );
    }

    /// **A dormant world wakes at NOW, in closed form** (`SC-3`). The whole claim: it
    /// keeps changing while nobody is in it, and catching up must not cost a tick per
    /// tick — a dormant week is 6,048,000 of them, ~26 h of CPU on the one task.
    #[tokio::test]
    async fn a_dormant_world_wakes_up_at_now() {
        let (mut g, _rx, ids) = router(1).await;
        g.dive_as(vec![ids[0].clone()], &ids[0], false, Some(4242));
        let key = g.sessions[&ids[0]].world.clone().unwrap();
        assert_eq!(g.worlds[&key].tick_count, 0);

        // A day of dormancy at the shipped tick.
        let a_day = 24 * 60 * 60 * 1000 / g.balance.battle.tick_ms.max(1);
        let started = std::time::Instant::now();
        g.worlds.get_mut(&key).unwrap().advance_to(a_day);
        let took = started.elapsed();

        assert_eq!(g.worlds[&key].tick_count, a_day, "the clock has to reach now");
        assert!(
            g.worlds[&key].shift_generation > 0,
            "a day of weather should have moved the Shift schedule on"
        );
        // The point of closed form. Replaying a day would be hours; this is the guard
        // that it is not being replayed at all. Generous, because the box is shared —
        // it is a ratio-of-absurdity check, not a benchmark.
        assert!(took.as_secs() < 20, "catching up a day took {took:?} — is it stepping?");
    }

    /// The schedule stays a pure function of the seed even when the REPLAY is capped:
    /// the generation counter advances over every Shift that landed, so a world that
    /// slept a long time comes back on the same calendar as one that never slept.
    #[tokio::test]
    async fn capping_the_replay_does_not_desynchronise_the_schedule() {
        let mut b = Balance::load_default().unwrap();
        b.world_persist.max_catchup_shifts = 2;
        let (mut g, _rx, ids) = router(1).await;
        g.balance = Arc::new(b);
        g.dive_as(vec![ids[0].clone()], &ids[0], false, Some(77));
        let key = g.sessions[&ids[0]].world.clone().unwrap();

        let target = 500_000;
        let applied = g.worlds[&key].balance.clone();
        let _ = applied;
        let landed = g.worlds.get_mut(&key).unwrap().advance_to(target);
        let w = &g.worlds[&key];

        // Every generation whose Shift landed by `target` is retired…
        let next = meld_world::shift::roll(&w.balance, w.arena.seed, w.shift_generation);
        assert!(
            next.land_tick > target,
            "the generation counter must be past every Shift that landed"
        );
        let prev = meld_world::shift::roll(&w.balance, w.arena.seed, w.shift_generation - 1);
        assert!(prev.land_tick <= target, "…and no further than that");
        // …while only the capped number were actually applied.
        assert!(landed <= 2, "the replay cap should have bounded the work, got {landed}");
        assert!(w.shift_generation > 2, "this window should hold more Shifts than the cap");
    }

    /// Regrowth and mending are the SATURATING half: past their horizon the answer is a
    /// fixed point rather than an approximation, which is what makes capping honest.
    /// A creature felled long ago is standing again; nothing is left owed.
    #[tokio::test]
    async fn the_saturating_half_settles_rather_than_approximating() {
        let (mut g, _rx, ids) = router(1).await;
        g.dive_as(vec![ids[0].clone()], &ids[0], false, Some(31337));
        let key = g.sessions[&ids[0]].world.clone().unwrap();

        // Wound everything, then sleep past every horizon.
        let wounded = {
            let w = g.worlds.get_mut(&key).unwrap();
            let mut n = 0;
            for m in w.arena.monsters.iter_mut().filter(|m| !m.defeated) {
                m.hp = 1;
                n += 1;
            }
            n
        };
        assert!(wounded > 0, "the world should have some wildlife to wound");
        g.worlds.get_mut(&key).unwrap().advance_to(10_000_000);

        let w = &g.worlds[&key];
        // ⚠️ Asserted against each creature's CURRENT `max_hp`, never one captured before
        // the sleep: a Shift re-rolls the creatures in the region it lands on, so a
        // creature can come out the far side of a long dormancy at a different size. The
        // property is "nothing is left owed healing", not "this number did not move".
        let hurt: Vec<&str> = w
            .arena
            .monsters
            .iter()
            .filter(|m| !m.defeated && m.hp < m.max_hp)
            .map(|m| m.entity_id.as_str())
            .collect();
        assert!(hurt.is_empty(), "creatures still wounded after saturation: {hurt:?}");
        assert!(w.arena.fallen.is_empty(), "everything felled should have regrown by now");
    }

    /// **A full world QUEUES, it does not refuse** (CANON §W1). A world holds unique
    /// player-built structures, so it can never be auto-forked into a second copy under
    /// the same name — waiting is the only honest answer, and this is the one place in
    /// the game where it is the answer at all.
    #[tokio::test]
    async fn a_full_world_queues_rather_than_refusing() {
        let mut b = Balance::load_default().unwrap();
        b.world.max_divers_per_world = 2;
        let (mut g, _rx, ids) = router(3).await;
        g.balance = Arc::new(b);

        for pid in ids.iter().take(2) {
            g.dive_as(vec![pid.clone()], pid, false, Some(9));
        }
        let out = g.dive_as(vec![ids[2].clone()], &ids[2], false, Some(9));

        assert_eq!(g.worlds["9"].run.runs.len(), 2, "the cap still holds");
        assert_eq!(
            g.worlds.len(),
            1,
            "a world at cap is never auto-forked into a second copy under the same name: \
             it holds unique player-built structures (CANON §W1), which is the whole \
             reason waiting is the answer rather than making another one"
        );
        assert!(g.sessions[&ids[2]].world.is_none(), "a queued diver is not in a world yet");
        assert!(
            !out.iter().any(|o| o.msg_type == ws::Error::TYPE),
            "waiting is not an error"
        );
        assert!(
            out.iter().any(|o| o.msg_type == wr::Queued::TYPE && o.player_id == ids[2]),
            "they should have been told where they stand"
        );
        assert_eq!(g.queues["9"].len(), 1);
    }

    /// …and the line DRAINS: the seat a leaver frees goes to whoever was waiting.
    /// Without this the queue is just a nicer-sounding refusal.
    #[tokio::test]
    async fn a_freed_seat_admits_the_head_of_the_line() {
        let mut b = Balance::load_default().unwrap();
        b.world.max_divers_per_world = 1;
        let (mut g, _rx, ids) = router(2).await;
        g.balance = Arc::new(b);

        g.dive_as(vec![ids[0].clone()], &ids[0], false, Some(12));
        g.dive_as(vec![ids[1].clone()], &ids[1], false, Some(12));
        assert_eq!(g.queues["12"].len(), 1, "the second diver is waiting");

        g.release_from_run(&ids[0]);
        assert_eq!(g.sessions[&ids[1]].world.as_deref(), Some("12"), "the waiter went in");
        assert!(!g.queues.contains_key("12"), "and the line is empty");
        assert_eq!(g.worlds["12"].run.runs.len(), 1);
    }

    /// **A queue that can be jumped is not a queue.** A fresh arrival must count the
    /// people already waiting against the cap, or it walks straight past the line into
    /// the seat they were waiting for.
    #[tokio::test]
    async fn a_latecomer_cannot_jump_the_line() {
        let mut b = Balance::load_default().unwrap();
        b.world.max_divers_per_world = 1;
        let (mut g, _rx, ids) = router(3).await;
        g.balance = Arc::new(b);

        g.dive_as(vec![ids[0].clone()], &ids[0], false, Some(5));
        g.dive_as(vec![ids[1].clone()], &ids[1], false, Some(5)); // queues
        g.dive_as(vec![ids[2].clone()], &ids[2], false, Some(5)); // queues behind
        assert_eq!(g.queues["5"].len(), 2);

        g.release_from_run(&ids[0]);
        assert_eq!(
            g.sessions[&ids[1]].world.as_deref(),
            Some("5"),
            "the FIRST waiter takes the seat"
        );
        assert!(g.sessions[&ids[2]].world.is_none(), "the second one is still waiting");
        assert_eq!(g.queues["5"].len(), 1);
    }

    /// Running out of line is the normal way a drain ends, so it must not trip the guard
    /// that exists to catch a group being put back.
    #[tokio::test]
    async fn draining_to_the_end_of_the_line_is_not_a_runaway() {
        let mut b = Balance::load_default().unwrap();
        b.world.max_divers_per_world = 1;
        let (mut g, _rx, ids) = router(3).await;
        g.balance = Arc::new(b.clone());

        let (_, runaway) = g.drain_queue("5");
        assert!(!runaway, "a seat opening with nobody waiting is not a runaway");

        for pid in &ids {
            g.dive_as(vec![pid.clone()], pid, false, Some(5));
        }
        assert_eq!(g.queues["5"].len(), 2);

        b.world.max_divers_per_world = 3;
        g.balance = Arc::new(b);
        let (_, runaway) = g.drain_queue("5");
        assert!(!runaway, "admitting everyone in line is not a runaway");
        assert!(ids.iter().all(|p| g.sessions[p].world.as_deref() == Some("5")));
        assert!(!g.queues.contains_key("5"));
    }

    /// The head of the line either goes in or nobody does. Skipping a big party to admit
    /// a solo behind them is the unfairness that gets noticed, and on a world with steady
    /// solo churn it starves the big group forever.
    #[tokio::test]
    async fn a_big_group_is_not_skipped_for_a_small_one() {
        let mut b = Balance::load_default().unwrap();
        b.world.max_divers_per_world = 3;
        let (mut g, _rx, ids) = router(5).await;
        g.balance = Arc::new(b);

        // Three seated, then a pair waiting, then a solo behind them.
        for pid in ids.iter().take(3) {
            g.dive_as(vec![pid.clone()], pid, false, Some(3));
        }
        g.dive_as(vec![ids[3].clone(), ids[4].clone()], &ids[3], false, Some(3));
        assert_eq!(g.queues["3"][0].party.len(), 2);

        // One seat opens — not enough for the pair at the head of the line.
        g.release_from_run(&ids[0]);
        assert!(g.sessions[&ids[3]].world.is_none(), "the pair does not fit yet");
        assert_eq!(g.queues["3"].len(), 1, "and nobody behind them was let past");

        // A second opens, and now they go in together.
        g.release_from_run(&ids[1]);
        assert_eq!(g.sessions[&ids[3]].world.as_deref(), Some("3"));
        assert_eq!(g.sessions[&ids[4]].world.as_deref(), Some("3"));
    }

    /// ⚠️ **Only a NAMED world queues.** An unnamed dive is a matchmaking request —
    /// "put me somewhere" — and `choose_world` overflows it into a world with room.
    /// Putting somebody who asked for anywhere into a line for one particular place
    /// would be answering a question they did not ask.
    #[tokio::test]
    async fn an_unnamed_diver_is_never_queued() {
        let mut b = Balance::load_default().unwrap();
        b.world.max_divers_per_world = 1;
        let (mut g, _rx, ids) = router(2).await;
        g.balance = Arc::new(b);

        for pid in &ids {
            g.dive_as(vec![pid.clone()], pid, false, None);
        }
        assert!(g.queues.is_empty(), "nobody who asked for 'anywhere' should be waiting");
        assert_eq!(g.worlds.len(), 2, "they overflowed into a second world instead");
        assert!(ids.iter().all(|p| g.sessions[p].world.is_some()));
    }

    /// Giving up, and disconnecting, both take you out of the line — and everyone behind
    /// you is told they moved up, because a position nobody restates goes stale on screen.
    #[tokio::test]
    async fn leaving_the_queue_moves_everyone_behind_you_up() {
        let mut b = Balance::load_default().unwrap();
        b.world.max_divers_per_world = 1;
        let (mut g, _rx, ids) = router(3).await;
        g.balance = Arc::new(b);

        g.dive_as(vec![ids[0].clone()], &ids[0], false, Some(8));
        g.dive_as(vec![ids[1].clone()], &ids[1], false, Some(8));
        g.dive_as(vec![ids[2].clone()], &ids[2], false, Some(8));
        assert_eq!(g.queues["8"].len(), 2);

        let out = g.dequeue(&[ids[1].clone()], Some("left"));
        assert_eq!(g.queues["8"].len(), 1, "the middle of the line left");
        assert!(
            out.iter().any(|o| o.msg_type == wr::QueueLeft::TYPE && o.player_id == ids[1]),
            "the leaver is told they are out"
        );
        let moved: Vec<&Outgoing> = out
            .iter()
            .filter(|o| o.msg_type == wr::Queued::TYPE && o.player_id == ids[2])
            .collect();
        assert!(!moved.is_empty(), "the one behind them must be told they moved up");
    }

    /// A client that re-sends `run.enter_maze` while queued must not take a second place
    /// in line — and must not lose the one it has.
    #[tokio::test]
    async fn asking_twice_does_not_take_two_places() {
        let mut b = Balance::load_default().unwrap();
        b.world.max_divers_per_world = 1;
        let (mut g, _rx, ids) = router(2).await;
        g.balance = Arc::new(b);

        g.dive_as(vec![ids[0].clone()], &ids[0], false, Some(6));
        for _ in 0..3 {
            g.dive_as(vec![ids[1].clone()], &ids[1], false, Some(6));
        }
        assert_eq!(g.queues["6"].len(), 1, "three asks, one place");
    }

    /// **SC-9 — the browser sees what the loop sees.** The world list is the one thing in
    /// the game rendered from a COPY of authoritative state, so the copy has to be right:
    /// occupancy is the only reason to open a browser at all, and a list of seeds with no
    /// numbers beside them is the list of numbers this item exists to replace.
    #[tokio::test]
    async fn the_world_board_publishes_what_the_loop_holds() {
        let (mut g, _rx, ids) = router(3).await;
        g.dive_as(vec![ids[0].clone(), ids[1].clone()], &ids[0], false, Some(21));
        g.dive_as(vec![ids[2].clone()], &ids[2], false, Some(22));
        g.publish_worlds();

        let rows = g.board.live();
        assert_eq!(rows.len(), 2, "both live worlds should be listed");
        let busy = rows.iter().find(|r| r.seed == 21).expect("world 21");
        let quiet = rows.iter().find(|r| r.seed == 22).expect("world 22");
        assert_eq!(busy.players, 2, "occupancy is the point of the list");
        assert_eq!(quiet.players, 1);
        assert!(busy.live && quiet.live);
        assert_eq!(busy.queued, 0);
    }

    /// **A VAULT EQUIP REACHES A DIVE ALREADY UNDER WAY.** The loop refreshes a player's
    /// `gear_bonuses` from `pending_gear_load`, and that queue was pushed to in exactly two
    /// places — a player connecting and a run forming. Every Vault write lives on the HTTP
    /// side, which had no way to reach this task at all, so equipping a piece while standing
    /// in the maze wrote Postgres, re-rendered the row as worn, and changed nothing about
    /// the hero holding it until the next dive. Reported from play as gear not being
    /// equippable in the field.
    ///
    /// The note is drained immediately before the flush that consumes it, so this asserts
    /// the JOIN between the two rather than either half: a mark left by HTTP has to become
    /// a queued reload without anybody sending the loop a message.
    #[tokio::test]
    async fn a_vault_equip_reaches_a_dive_already_under_way() {
        let (mut g, _rx, ids) = router(1).await;
        g.dive_as(vec![ids[0].clone()], &ids[0], false, Some(41));
        g.pending_gear_load.clear();

        // What the HTTP handler does, and the whole of what it does: leave a name.
        let uid = Uuid::now_v7();
        g.gear_dirty.mark(&uid);
        g.pending_gear_load.extend(g.gear_dirty.drain());

        assert!(
            g.pending_gear_load.contains(&uid.to_string()),
            "a Vault equip left no reload for the dive already running"
        );
        // …and it is taken exactly once, or a single equip reloads that player forever.
        let again = g.gear_dirty.drain();
        assert!(again.is_empty(), "the note outlived the tick that collected it");
    }

    /// A queued group is visible on the board, because "this world is full and N are
    /// waiting" is exactly the fact that should send you to a different seed.
    #[tokio::test]
    async fn the_board_shows_who_is_waiting() {
        let mut b = Balance::load_default().unwrap();
        b.world.max_divers_per_world = 1;
        let (mut g, _rx, ids) = router(2).await;
        g.balance = Arc::new(b);
        g.dive_as(vec![ids[0].clone()], &ids[0], false, Some(30));
        g.dive_as(vec![ids[1].clone()], &ids[1], false, Some(30));
        g.publish_worlds();

        let rows = g.board.live();
        let w = rows.iter().find(|r| r.seed == 30).expect("world 30");
        assert_eq!(w.players, 1);
        assert_eq!(w.queued, 1, "a full world has to say how long the line is");
    }

    /// ⚠️ **A tutorial corridor is never listed.** It is onboarding rather than a place,
    /// and a browser offering to put you into somebody else's walkthrough is offering the
    /// wrong thing entirely.
    #[tokio::test]
    async fn a_tutorial_corridor_is_not_a_destination() {
        let (mut g, _rx, ids) = router(2).await;
        g.dive_as(vec![ids[0].clone()], &ids[0], true, Some(40));
        g.dive_as(vec![ids[1].clone()], &ids[1], false, Some(41));
        g.publish_worlds();

        let rows = g.board.live();
        assert_eq!(rows.len(), 1, "only the real world is a destination");
        assert_eq!(rows[0].seed, 41);
    }

    /// **THE ROUTER'S ROSTER IS A MIRROR, AND MIRRORS DRIFT** (`SC-3` b1-B).
    ///
    /// The cap, the queue and the browser all read `seated` rather than a world's own
    /// `run.runs` — that is what lets a world move onto its own task without admission
    /// becoming a round-trip. The price is that the two can disagree, and a roster that
    /// over-counts holds seats nobody occupies: the world slowly fills with ghosts and
    /// starts queueing people against divers who left.
    ///
    /// Every removal today goes through `remove_from_instance` or announces itself as
    /// `ReleaseFromRun`. This walks a mixed sequence — dives, releases, a whole world
    /// emptying — and holds the two answers together at each step, so a future path that
    /// drops a player from `run.runs` without doing either fails here.
    #[tokio::test]
    async fn the_routers_roster_matches_the_worlds_own() {
        let (mut g, _rx, ids) = router(4).await;
        let agree = |g: &GameState, when: &str| {
            for (key, w) in g.worlds.iter() {
                let mine = g.seated_count(key);
                let theirs = w.run.runs.len();
                assert_eq!(
                    mine, theirs,
                    "{when}: the Router thinks {mine} are in world {key}, the world holds {theirs}"
                );
            }
            // …and the reverse: a roster entry for a world that no longer exists is a
            // seat held against a place nobody can reach.
            for key in g.seated.keys() {
                assert!(g.worlds.contains_key(key), "{when}: roster for a dead world {key}");
            }
        };

        g.dive_as(vec![ids[0].clone(), ids[1].clone()], &ids[0], false, Some(51));
        agree(&g, "after a pair dives");
        g.dive_as(vec![ids[2].clone()], &ids[2], false, Some(52));
        agree(&g, "after a solo dives elsewhere");

        g.release_from_run(&ids[0]);
        agree(&g, "after one of the pair leaves");
        g.release_from_run(&ids[1]);
        agree(&g, "after the world empties");

        // A world that empties is not torn down (§W1), so its roster entry must still
        // exist and must read zero — not be missing, and not still hold the leavers.
        assert!(g.worlds.contains_key("51"), "an emptied world outlives its divers");
        assert_eq!(g.seated_count("51"), 0, "…and nobody is still seated in it");

        // Re-entering the same world reuses the entry rather than stacking a second one.
        g.dive_as(vec![ids[3].clone()], &ids[3], false, Some(51));
        agree(&g, "after somebody dives back into the emptied world");
        assert_eq!(g.seated_count("51"), 1);
    }

    /// A tutorial world is onboarding rather than a place — it is never persisted and
    /// dies with its divers — but it is still a world people can SHARE, so it is its own
    /// NAMESPACE over the same seeds rather than a private key. Sharing one namespace
    /// would let a guided corridor and a persistent world collide on a seed, and whichever
    /// was built first would silently swallow the other's divers.
    #[tokio::test]
    async fn a_tutorial_world_is_its_own_namespace() {
        let (mut g, _rx, ids) = router(2).await;
        g.dive_as(vec![ids[0].clone()], &ids[0], true, Some(5));
        g.dive_as(vec![ids[1].clone()], &ids[1], false, Some(5));

        assert_eq!(g.worlds.len(), 2, "seed 5 guided and seed 5 for real are two worlds");
        let guided = g.sessions[&ids[0]].world.clone().unwrap();
        let real = g.sessions[&ids[1]].world.clone().unwrap();
        assert!(is_tutorial_key(&guided) && g.worlds[&guided].tutorial);
        assert!(!is_tutorial_key(&real) && !g.worlds[&real].tutorial);
        assert_eq!(g.worlds[&guided].arena.seed, g.worlds[&real].arena.seed, "same seed");
    }

    /// The walkthrough's equip step needs something to equip, so the guided dive's first
    /// chest always pays a weapon one of the party can wear.
    #[tokio::test]
    async fn the_guided_dive_chest_holds_a_weapon_the_party_can_wear() {
        let (mut g, _rx, ids) = router(1).await;
        let pid = ids[0].clone();
        g.dive_as(vec![pid.clone()], &pid, true, None);
        let key = g.sessions[&pid].world.clone().unwrap();
        let w = g.worlds.get_mut(&key).unwrap();
        let at = w
            .arena
            .chests
            .iter()
            .find(|c| c.entity_id == "chest-0")
            .expect("the guided dive has a starter chest")
            .position;
        w.arena.avatar_mut(&pid).unwrap().position = at;

        let open = RawEnvelope {
            msg_type: "world.open_chest".to_string(),
            seq: 1,
            ts: 0,
            payload: serde_json::json!({ "entity_id": "chest-0" }),
        };
        w.handle_open_chest(&pid, open);

        let party: Vec<&str> =
            w.party_classes[&pid].iter().map(|c| meld_run::class_key(*c)).collect();
        let loot = &w.run.run_mut(&pid).unwrap().looted_gear;
        assert!(
            loot.iter().any(|l| l.slot == "main_hand" && party.contains(&l.class_key.as_str())),
            "no wearable weapon for {party:?} in {loot:?}"
        );
    }

    /// **An unnamed dive is a matchmaking request, not a request for solitude.** Every
    /// `qa/` bot that meets another one dives without naming a world, and so does every
    /// player who has not been told seeds exist — so "put me somewhere" has to keep
    /// meaning what it meant when there was one world. Rolling a private world per
    /// unnamed diver would compile, pass every isolation test, and quietly stop the game
    /// being multiplayer.
    #[tokio::test]
    async fn unnamed_divers_are_put_together() {
        let (mut g, _rx, ids) = router(3).await;
        for pid in &ids {
            g.dive_as(vec![pid.clone()], pid, false, None);
        }
        assert_eq!(g.worlds.len(), 1, "three unnamed divers should have met");
        assert_eq!(g.worlds.values().next().unwrap().run.runs.len(), 3);
    }

    /// …and matchmaking respects the cap: an unnamed diver arriving at a full world gets
    /// a NEW one rather than being refused. Refusing is only right for a NAMED world —
    /// they asked for that place specifically. Somebody who asked for "anywhere" should
    /// be given anywhere.
    #[tokio::test]
    async fn an_unnamed_diver_overflows_into_a_new_world() {
        let mut b = Balance::load_default().unwrap();
        b.world.max_divers_per_world = 2;
        let (mut g, _rx, ids) = router(3).await;
        g.balance = Arc::new(b);
        for pid in &ids {
            g.dive_as(vec![pid.clone()], pid, false, None);
        }
        assert_eq!(g.worlds.len(), 2, "the third diver should have opened a second world");
        let mut sizes: Vec<usize> = g.worlds.values().map(|w| w.run.runs.len()).collect();
        sizes.sort_unstable();
        assert_eq!(sizes, vec![1, 2], "packed, not spread");
        assert!(ids.iter().all(|p| g.sessions[p].world.is_some()), "nobody was refused");
    }

    /// Leaving a world clears the routing entry, and the world OUTLIVES the diver (§W1) —
    /// it stays in the map ticking rather than being torn down the moment it empties.
    /// A tutorial corridor is the exception and goes with its diver.
    #[tokio::test]
    async fn a_world_outlives_its_diver_but_a_tutorial_does_not() {
        let (mut g, _rx, ids) = router(2).await;
        g.dive_as(vec![ids[0].clone()], &ids[0], false, Some(31));
        g.dive_as(vec![ids[1].clone()], &ids[1], true, None);
        let tutorial_key = g.sessions[&ids[1]].world.clone().unwrap();

        g.release_from_run(&ids[0]);
        assert!(g.sessions[&ids[0]].world.is_none(), "the routing entry must be cleared");
        assert!(g.worlds.contains_key("31"), "a world is a place — it outlives its divers");
        assert_eq!(
            g.worlds["31"].empty_since,
            Some(g.worlds["31"].tick_count),
            "an emptied world starts its dormancy clock"
        );

        g.release_from_run(&ids[1]);
        assert!(
            !g.worlds.contains_key(&tutorial_key),
            "a tutorial corridor dies with its diver — persisting it hands the next player \
             a world someone has already walked"
        );
    }

    /// `chat.say`'s party channel is "the people you are actually among". It compared
    /// `in_instance == in_instance` — *are we both in some run* — which was the honest
    /// scope while there was one world and leaks the moment there are two.
    #[tokio::test]
    async fn party_chat_does_not_cross_worlds() {
        let (mut g, _rx, ids) = router(3).await;
        g.dive_as(vec![ids[0].clone()], &ids[0], false, Some(41));
        g.dive_as(vec![ids[1].clone()], &ids[1], false, Some(42));
        // ids[2] never dives: they are in town.

        let say = |channel: &str, seq: u32| RawEnvelope {
            msg_type: "chat.say".to_string(),
            seq,
            ts: 0,
            payload: serde_json::json!({ "text": "hello", "channel": channel }),
        };
        let heard: Vec<String> =
            g.handle_say(&ids[0], say("party", 10)).into_iter().map(|o| o.player_id).collect();
        assert!(heard.contains(&ids[0]), "you hear yourself");
        assert!(!heard.contains(&ids[1]), "a diver in another world overheard the party channel");
        assert!(!heard.contains(&ids[2]), "someone in town overheard a party in the field");

        // …and the world channel is still everyone: it is the general channel, not
        // "this world", and narrowing it here would be a different feature.
        let heard: Vec<String> =
            g.handle_say(&ids[0], say("world", 11)).into_iter().map(|o| o.player_id).collect();
        assert_eq!(heard.len(), 3, "the world channel is server-global");
    }
}

#[cfg(test)]
mod equip_loot_best_tests {
    use super::*;

    /// One piece of this run's loot, with only the fields the picker reads spelled out.
    fn loot(
        id: &str,
        slot: &str,
        atk: i32,
        def: i32,
        family: &str,
        class_key: &str,
    ) -> LootGear {
        LootGear {
            gear_id: id.to_string(),
            name: id.to_string(),
            rarity: "common".to_string(),
            slot: slot.to_string(),
            class_key: class_key.to_string(),
            insurance: meld_proto::enums::Insurance::Ephemeral,
            tier: 0,
            atk_bonus: atk,
            def_bonus: def,
            spd_bonus: 0,
            base_max_durability: 10,
            max_durability: 10,
            equipped_hero_slot: None,
            damage_modifiers: Vec::new(),
            family: family.to_string(),
            armor_weight: String::new(),
            affixes: Vec::new(),
            unique_key: String::new(),
            set_key: String::new(),
        }
    }

    fn picked<'a>(picks: &[(usize, &'static str)], looted: &'a [LootGear]) -> Vec<&'a str> {
        picks.iter().map(|(i, _)| looted[*i].gear_id.as_str()).collect()
    }

    /// ⚠️ **"EQUIP BEST" HAS TO SEE THIS RUN'S LOOT, OR IN A DIVE IT SEES NOTHING THAT
    /// MATTERS.** The button only ever asked the Vault, whose loadout takes effect from the
    /// NEXT dive — so mid-run it ignored every piece the dive had turned up. Reported from
    /// play as the button not working in a dive.
    #[test]
    fn the_best_piece_in_each_slot_is_the_one_that_goes_on() {
        let looted = vec![
            loot("plain", "main_hand", 3, 0, "sword", ""),
            loot("sharp", "main_hand", 9, 0, "sword", ""),
            loot("hat", "head", 0, 4, "", ""),
        ];
        let picks = WorldActor::best_loot_picks(&looted, &[], 0, CharacterClass::Explorer, [1.0, 1.0, 1.0]).0;
        let names = picked(&picks, &looted);
        assert!(names.contains(&"sharp"), "the better weapon is the one worn: {names:?}");
        assert!(!names.contains(&"plain"), "the worse weapon in the same slot stays off");
        assert!(names.contains(&"hat"), "every slot is dressed, not just the weapon");
    }

    /// A teammate's gear is never stripped — the same narrowness the Vault's picker keeps,
    /// so one press is predictable and easy to undo.
    #[test]
    fn a_teammates_piece_is_never_taken_off_them() {
        let mut looted = vec![
            loot("theirs", "main_hand", 9, 0, "sword", ""),
            loot("mine", "main_hand", 3, 0, "sword", ""),
        ];
        looted[0].equipped_hero_slot = Some(1);
        let picks = WorldActor::best_loot_picks(&looted, &[], 0, CharacterClass::Explorer, [1.0, 1.0, 1.0]).0;
        assert_eq!(
            picked(&picks, &looted),
            vec!["mine"],
            "slot 0 dresses from what is spare, never off slot 1's back"
        );
    }

    /// A Vault piece with these rolled stats, carrying them as its own share.
    fn vaulted(slot: &str, atk: i32, def: i32, spd: i32) -> meld_proto::equipment::WornPiece {
        meld_proto::equipment::WornPiece {
            slot: slot.into(),
            tier: 0,
            atk,
            def,
            spd,
            bonus: GearBonus { atk, def, spd, ..Default::default() },
        }
    }

    fn vault_of(pieces: Vec<meld_proto::equipment::WornPiece>) -> GearBonus {
        let mut b = GearBonus::default();
        for p in &pieces {
            b.absorb(&p.bonus);
        }
        b.pieces = pieces;
        b
    }

    /// One found helm replaces the Vault helm, not the whole suit of armour.
    #[test]
    fn found_armour_replaces_only_the_piece_in_its_own_slot() {
        let vault = vault_of(vec![
            vaulted("main_hand", 4, 0, 0),
            vaulted("head", 0, 2, 0),
            vaulted("chest", 0, 5, 0),
            vaulted("legs", 0, 3, 0),
        ]);
        let mut found = vec![loot("helm", "head", 0, 6, "", ""), loot("greave", "legs", 0, 1, "", "")];
        for g in &mut found {
            g.equipped_hero_slot = Some(0);
        }
        let b = effective_gear_bonus(vault, &found, 0, None, CharacterClass::Explorer);
        assert_eq!(b.def, 6 + 5 + 1, "found helm and legs, plus the Vault chest");
        assert_eq!(b.atk, 4, "the weapon was never touched");
    }

    #[test]
    fn a_found_ring_keeps_the_better_vault_accessory_beside_it() {
        let vault = vault_of(vec![vaulted("accessory", 0, 0, 5), vaulted("accessory", 0, 0, 1)]);
        let mut ring = loot("ring", "accessory", 0, 0, "", "");
        ring.spd_bonus = 3;
        ring.equipped_hero_slot = Some(0);
        let b = effective_gear_bonus(vault, &[ring], 0, None, CharacterClass::Explorer);
        assert_eq!(b.spd, 5 + 3, "two accessory slots: the weaker Vault one makes room");
    }

    #[test]
    fn equip_best_leaves_a_better_vault_piece_alone() {
        let vault = [vaulted("main_hand", 5, 0, 0)];
        let mut looted = vec![loot("weak", "main_hand", 3, 0, "sword", "")];
        looted[0].equipped_hero_slot = Some(0);
        let (picks, vault_wins) = WorldActor::best_loot_picks(
            &looted,
            &vault,
            0,
            CharacterClass::Explorer,
            [1.0, 1.0, 1.0],
        );
        assert!(picks.is_empty(), "a worse weapon is not the best one");
        assert_eq!(vault_wins, vec!["main_hand"], "and the one already on comes off");

        let better = vec![loot("strong", "main_hand", 9, 0, "sword", "")];
        let (picks, _) = WorldActor::best_loot_picks(
            &better,
            &vault,
            0,
            CharacterClass::Explorer,
            [1.0, 1.0, 1.0],
        );
        assert_eq!(picked(&picks, &better), vec!["strong"]);
    }

    /// Broken gear cannot be worn (CANON D6), and a piece this hero's class cannot wear is
    /// not a candidate at all (GR-5) — the picker must never propose what the equip refuses.
    #[test]
    fn broken_and_class_locked_pieces_are_not_candidates() {
        let mut looted = vec![
            loot("snapped", "main_hand", 9, 0, "sword", ""),
            loot("someone_elses", "main_hand", 8, 0, "sword", "hunter"),
            loot("usable", "main_hand", 2, 0, "sword", ""),
        ];
        looted[0].max_durability = 0;
        let picks = WorldActor::best_loot_picks(&looted, &[], 0, CharacterClass::Explorer, [1.0, 1.0, 1.0]).0;
        assert_eq!(
            picked(&picks, &looted),
            vec!["usable"],
            "the broken one and another class's one are not worn just because they score high"
        );
    }
}

/// DG-11: the delve, played through the real game loop.
#[cfg(test)]
mod delve_tests {
    use super::*;

    /// A party of one standing inside The Underfold.
    fn descend() -> (WorldActor, u64) {
        descend_into("underfold")
    }

    fn descend_into(delve: &str) -> (WorldActor, u64) {
        let (mut w, rx) = super::shifting_lands_tests::world(1_000_000, 1);
        std::mem::forget(rx);
        w.run.add_party(vec![("p1".into(), "p1".into(), CharacterClass::Explorer, "r1".into())]);
        w.arena.add_avatar("p1".into(), 5.0);
        w.party_classes.insert("p1".into(), vec![CharacterClass::Explorer; 4]);
        w.hero_hp.insert("p1".into(), vec![9999; 4]);
        // By the same door `MELD_DELVE` uses.
        w.start_in_delve(&["p1".to_string()], delve);
        assert!(w.entrances.iter().all(|e| e.dungeon != "underfold"), "a door left behind");
        let (key, _) = w.dungeon_of("p1").expect("inside");
        (w, key)
    }

    fn descend_as(classes: &[CharacterClass], level: i32) -> (WorldActor, u64) {
        let (mut w, key) = descend();
        w.party_classes.insert("p1".into(), classes.to_vec());
        w.run.run_mut("p1").expect("run").run_level = level;
        (w, key)
    }

    fn somewhere(w: &WorldActor, key: u64, floor: usize, want: impl Fn(&DungeonInstance, Position) -> bool) -> Option<Position> {
        let d = &w.dungeons[&key];
        let grid = &d.def().grids[floor];
        (0..grid.width)
            .flat_map(|x| (0..grid.height).map(move |y| meld_dungeon_run::cell_center(x, y)))
            .find(|p| d.walkable(floor, *p) && want(d, *p))
    }

    fn a_pack_in_sight(w: &WorldActor, key: u64) -> (String, Position, Position) {
        let def = w.dungeons[&key].def();
        let id = def
            .placements
            .iter()
            .find(|p| p.floor == 0 && matches!(def.objects.get(&p.id), Some(ObjectKind::Spawn { .. })))
            .map(|p| p.id.clone())
            .expect("a pack");
        let body = w.dungeons[&key].pack(&id).expect("a body").pos;
        let cell = (body.x as usize, body.y as usize);
        let stand = somewhere(w, key, 0, |d, p| {
            (3.0..4.5).contains(&p.distance_to(&body)) && d.sight(0, p, 6.0).contains(&cell)
        })
        .expect("somewhere in sight of the pack");
        (id, body, stand)
    }

    fn snapshot_of(w: &WorldActor, key: u64) -> String {
        w.dungeon_snapshot("p1", key, 0, 0).payload.get().to_string()
    }

    #[test]
    fn a_hunter_reads_the_size_and_kinds_of_a_pack() {
        for (classes, reads) in [(vec![CharacterClass::Hunter], true), (vec![CharacterClass::Explorer], false)] {
            let (mut w, key) = descend_as(&classes, 1);
            let (id, _, stand) = a_pack_in_sight(&w, key);
            w.dungeons.get_mut(&key).unwrap().set_pos("p1", 0, stand);
            let seen = snapshot_of(&w, key);
            assert!(seen.contains(&format!("dspawn-{id}-")), "the pack is not in sight");
            assert_eq!(seen.contains(":group:"), reads, "{classes:?}");
            assert_eq!(seen.contains(":kinds:"), reads, "{classes:?}");
        }
    }

    fn first_trial(w: &mut WorldActor) -> (Option<&'static str>, String) {
        let id = w.battles[0].battle_id.clone();
        let mut sent = String::new();
        for _ in 0..600 {
            let Some(slot) = w.battle_by_id_mut(&id) else { break };
            let events = slot.battle.tick();
            for o in w.emit_battle_events(&id, events).0.into_iter().chain(w.trial_arrivals(&id)) {
                sent += &format!("{} {}\n", o.msg_type, o.payload.get());
            }
            if let Some(t) = w.battle_by_id(&id).and_then(|s| s.battle.open_trial()) {
                return (Some(t.boss), sent);
            }
        }
        (None, sent)
    }

    /// Party deep enough to live to the trial.
    fn boss_fight(w: &mut WorldActor, key: u64, id: &str, kind: &str, floor: usize) {
        let run = w.run.run_mut("p1").expect("run");
        run.run_level = 100;
        run.hero_levels = vec![100; 4];
        run.hero_xp = vec![0; 4];
        w.hero_names.insert("p1".into(), ["Ada", "Bo", "Cy", "Di"].map(String::from).to_vec());
        w.start_dungeon_battle(
            "p1",
            key,
            DungeonFight {
                cleared_id: id,
                boss_kind: Some(kind),
                count: 1,
                biome: "mire",
                eff_dist: 250,
                floor,
                opening: meld_battle::Opening::Rolled,
            },
        );
    }

    #[test]
    fn a_delve_boss_opens_its_trial_and_names_the_hero() {
        for (kind, says) in [("briarlord", "The briarlord points at "), ("sepulcher", "A grave opens")] {
            let (mut w, key) = descend();
            boss_fight(&mut w, key, "B1", kind, 3);
            let (opened, sent) = first_trial(&mut w);
            assert_eq!(opened, Some(kind));
            assert!(sent.contains(says), "{sent}");
            let named = ["Ada", "Bo", "Cy", "Di"].iter().any(|n| sent.contains(&format!("{says}{n}")));
            assert_eq!(named, kind == "briarlord", "{sent}");
            assert_eq!(sent.contains("battle.reinforcements"), kind == "sepulcher", "{sent}");
        }
    }

    #[test]
    fn a_latecomer_and_a_watcher_are_told_the_open_trial() {
        for (kind, says, how) in [
            ("briarlord", "The briarlord points at ", wb::TelegraphStarted::TYPE),
            ("sepulcher", "A grave opens", wb::ActionResolved::TYPE),
        ] {
            let (mut w, key) = descend();
            let party = w.run.add_party(vec![("p2".into(), "p2".into(), CharacterClass::Explorer, "r2".into())]);
            w.party_classes.insert("p2".into(), vec![CharacterClass::Explorer]);
            w.hero_hp.insert("p2".into(), vec![9999]);
            w.hero_names.insert("p2".into(), vec!["Zed".into()]);
            boss_fight(&mut w, key, "B1", kind, 3);
            assert_eq!(first_trial(&mut w).0, Some(kind));
            let id = w.battles[0].battle_id.clone();
            let mut seen = vec![w.open_watch("p3", WatchFeed::Battle(id.clone()))];
            seen.push(w.join_battle("p2", party, &id));
            for (who, out) in ["p3", "p2"].iter().zip(seen) {
                let mine: Vec<(&str, String)> = out
                    .iter()
                    .filter(|o| o.player_id == *who)
                    .map(|o| (o.msg_type, o.payload.get().to_string()))
                    .collect();
                assert_eq!(mine[0].0, wb::Started::TYPE, "{who}");
                assert!(mine[0].1.contains("\"trial:"), "{who} {}", mine[0].1);
                assert!(mine[0].1.contains("trial_secs:"), "{who} {}", mine[0].1);
                assert!(mine[0].1.contains("\"trial_mark\""), "{who} {}", mine[0].1);
                assert_eq!(mine[0].1.contains("-body-0"), kind == "sepulcher", "{who}");
                let told = mine.iter().filter(|(t, p)| *t == how && p.contains(says)).count();
                assert_eq!(told, 1, "{who} {mine:?}");
            }
        }
    }

    #[test]
    fn a_delve_fight_is_joined_from_beside_it() {
        let (mut w, key) = descend();
        for p in ["p2", "p3"] {
            w.run.add_party(vec![(p.into(), p.into(), CharacterClass::Explorer, p.into())]);
            w.arena.add_avatar(p.into(), 5.0);
            w.party_classes.insert(p.into(), vec![CharacterClass::Explorer]);
            w.hero_hp.insert(p.into(), vec![9999]);
        }
        let at = w.dungeons[&key].occupant("p1").expect("inside").pos;
        w.dungeons.get_mut(&key).unwrap().enter("p2");
        w.location.insert("p2".into(), Location::InDungeon { key, floor: 0 });
        boss_fight(&mut w, key, "B1", "briarlord", 0);
        let fighting = |w: &WorldActor, p: &str| w.battle_of_player(p).is_some();
        let ask = |w: &mut WorldActor, p: &str| {
            let raw = RawEnvelope { msg_type: wr::JoinBattle::TYPE.into(), seq: 1, ts: 0, payload: serde_json::json!({}) };
            w.handle_join_battle(p, raw);
        };
        ask(&mut w, "p3");
        assert!(!fighting(&w, "p3"), "joined a delve fight from the hub");
        w.dungeons.get_mut(&key).unwrap().set_pos("p2", 1, at);
        ask(&mut w, "p2");
        assert!(!fighting(&w, "p2"), "joined from another floor");
        w.dungeons.get_mut(&key).unwrap().set_pos("p2", 0, at);
        w.arena.avatar_mut("p2").unwrap().position = Position::new(500.0, 0.0);
        let seen = w.dungeon_snapshot("p2", key, 0, 0).payload.get().to_string();
        assert!(seen.contains("\"in_battle\""), "nothing says p1 is fighting");
        ask(&mut w, "p2");
        assert!(fighting(&w, "p2"), "refused from beside it");
    }

    /// p1 fights alone; p2 and p3 are in the delve as their own parties.
    fn a_boss_and_two_onlookers(kind: &str) -> (WorldActor, String, [u32; 2]) {
        let (mut w, key) = descend();
        let parties = ["p2", "p3"].map(|p| {
            w.party_classes.insert(p.into(), vec![CharacterClass::Explorer]);
            w.hero_hp.insert(p.into(), vec![9999]);
            w.run.add_party(vec![(p.into(), p.into(), CharacterClass::Explorer, p.into())])
        });
        boss_fight(&mut w, key, "B1", kind, 3);
        let id = w.battles[0].battle_id.clone();
        (w, id, parties)
    }

    fn the_boss(w: &WorldActor) -> meld_proto::common::Combatant {
        w.battles[0].battle.wire_combatants().1[0].clone()
    }

    #[test]
    fn a_delve_boss_grows_once_for_each_player_who_joins_and_pays_no_more() {
        let (mut w, id, [p2, p3]) = a_boss_and_two_onlookers("briarlord");
        let alone = the_boss(&w);
        let share = (f64::from(alone.max_hp) * w.balance.worldgen.delve_coop_boss_hp_per_player).round() as i32;
        assert!(share > 0);
        let pays = |w: &WorldActor| {
            let pay = w.battles[0].dungeon.as_ref().unwrap().pay.unwrap();
            (pay.xp, pay.count, pay.loot_mult)
        };
        let before = pays(&w);

        let told = w.join_battle("p2", p2, &id);
        let now = the_boss(&w);
        assert_eq!((now.max_hp, now.hp), (alone.max_hp + share, alone.hp + share));
        let to = |who: &str, kind: &str| {
            let m = told.iter().find(|o| o.player_id == who && o.msg_type == kind).expect("told");
            serde_json::from_str::<serde_json::Value>(m.payload.get()).unwrap()
        };
        assert_eq!(to("p1", wb::PartyJoined::TYPE)["grown_enemies"][0]["max_hp"], now.max_hp);
        assert_eq!(to("p2", wb::Started::TYPE)["enemies"][0]["max_hp"], now.max_hp);

        w.join_battle("p2", p2, &id);
        assert_eq!(the_boss(&w).max_hp, now.max_hp, "the same player counted twice");
        w.join_battle("p3", p3, &id);
        assert_eq!(the_boss(&w).max_hp, alone.max_hp + 2 * share, "a share of the grown pool");
        assert_eq!(pays(&w), before);
    }

    #[test]
    fn a_pack_joined_late_grows_nothing() {
        let (mut w, key) = descend();
        w.party_classes.insert("p2".into(), vec![CharacterClass::Explorer]);
        w.hero_hp.insert("p2".into(), vec![9999]);
        let party = w.run.add_party(vec![("p2".into(), "p2".into(), CharacterClass::Explorer, "r2".into())]);
        let (x, y) = pack_on(&w, key, 0);
        walk_up_to(&mut w, key, 0, x, y);
        let id = w.battles[0].battle_id.clone();
        let foes = |w: &WorldActor| -> Vec<i32> {
            w.battles[0].battle.wire_combatants().1.iter().map(|c| c.max_hp).collect()
        };
        let before = foes(&w);
        w.join_battle("p2", party, &id);
        assert_eq!(foes(&w), before);
    }

    #[test]
    fn a_mark_whose_player_drops_is_let_go_unpaid() {
        let (mut w, _, _) = a_boss_and_two_onlookers("briarlord");
        assert_eq!(first_trial(&mut w).0, Some("briarlord"));
        w.forget_player("p1");
        let slot = &mut w.battles[0];
        let mut said = String::new();
        for _ in 0..3 {
            said += &format!("{:?}", slot.battle.tick());
        }
        assert!(slot.battle.open_trial().is_none());
        assert!(said.contains("trial_over") && !said.contains("trial_missed"), "{said}");
    }

    /// The grace can run out on a hero standing still.
    #[test]
    fn a_boss_is_met_standing_still_once_the_grace_runs_out() {
        let (mut w, key) = descend();
        let def = w.dungeons[&key].def();
        let boss = def
            .placements
            .iter()
            .find(|p| matches!(def.objects.get(&p.id), Some(ObjectKind::Boss { .. })))
            .expect("a boss")
            .clone();
        let beside = meld_dungeon_run::cell_center(boss.x - 2, boss.y);
        w.dungeons.get_mut(&key).unwrap().set_pos("p1", boss.floor, beside);
        w.location.insert("p1".into(), Location::InDungeon { key, floor: boss.floor });
        w.battle_immune_until.insert("p1".into(), now_ms() + 60_000);
        w.step_delve_packs(1, 0.1);
        assert!(w.battles.is_empty(), "met inside the grace");
        w.battle_immune_until.insert("p1".into(), now_ms() - 1);
        let out = w.step_delve_packs(2, 0.1);
        assert!(out.iter().any(|o| o.msg_type == wb::Started::TYPE));
        assert_eq!(w.battles[0].dungeon.as_ref().unwrap().cleared_id, boss.id);
        w.step_delve_packs(3, 0.1);
        assert_eq!(w.battles.len(), 1);
    }

    #[test]
    fn a_beaten_boss_is_not_left_standing_on_its_floor() {
        let (mut w, key) = descend();
        let def = w.dungeons[&key].def();
        let is_boss = |id: &str| matches!(def.objects.get(id), Some(ObjectKind::Boss { .. }));
        let boss = def.placements.iter().find(|p| is_boss(&p.id)).expect("a boss").clone();
        let beside = meld_dungeon_run::cell_center(boss.x - 2, boss.y);
        w.dungeons.get_mut(&key).unwrap().set_pos("p1", boss.floor, beside);
        w.location.insert("p1".into(), Location::InDungeon { key, floor: boss.floor });
        w.reveal_delves();
        let shown = |w: &WorldActor| {
            let sent = w.dungeon_snapshot("p1", key, boss.floor, 0);
            sent.payload.get().contains(&format!("dboss-{}", boss.id))
        };
        assert!(shown(&w));
        w.dungeons.get_mut(&key).unwrap().activate(&boss.id);
        assert!(!shown(&w));
    }

    #[test]
    fn a_boss_already_being_fought_starts_no_second_fight() {
        let (mut w, key) = descend();
        w.run.add_party(vec![("p2".into(), "p2".into(), CharacterClass::Explorer, "r2".into())]);
        w.arena.add_avatar("p2".into(), 5.0);
        w.party_classes.insert("p2".into(), vec![CharacterClass::Explorer]);
        w.hero_hp.insert("p2".into(), vec![9999]);
        w.dungeons.get_mut(&key).unwrap().enter("p2");
        let def = w.dungeons[&key].def();
        let boss = def
            .placements
            .iter()
            .find(|p| matches!(def.objects.get(&p.id), Some(ObjectKind::Boss { .. })))
            .expect("a boss")
            .clone();
        let beside = meld_dungeon_run::cell_center(boss.x - 3, boss.y);
        for (n, p) in ["p1", "p2"].into_iter().enumerate() {
            w.dungeons.get_mut(&key).unwrap().set_pos(p, boss.floor, beside);
            w.location.insert(p.into(), Location::InDungeon { key, floor: boss.floor });
            for input_seq in 1..=10 {
                w.dungeon_move(p, &wm::MoveIntent {
                    input_seq,
                    move_dir: wm::MoveDir { x: 1.0, y: 0.0 },
                    client_pos: Position::new(0.0, 0.0),
                });
            }
            assert_eq!(w.battles.len(), 1, "after player {}", n + 1);
        }
    }

    #[test]
    fn a_latecomer_is_called_by_name() {
        let (mut w, key) = descend();
        let party = w.run.add_party(vec![("p2".into(), "p2".into(), CharacterClass::Explorer, "r2".into())]);
        w.party_classes.insert("p2".into(), vec![CharacterClass::Explorer]);
        w.hero_hp.insert("p2".into(), vec![9999]);
        w.hero_names.insert("p2".into(), vec!["Zed".into()]);
        w.party_classes.insert("p1".into(), vec![CharacterClass::Explorer]);
        w.hero_hp.insert("p1".into(), vec![0]);
        boss_fight(&mut w, key, "B1", "briarlord", 3);
        let id = w.battles[0].battle_id.clone();
        w.join_battle("p2", party, &id);
        let (opened, sent) = first_trial(&mut w);
        assert_eq!(opened, Some("briarlord"), "{sent}");
        assert!(sent.contains("The briarlord points at Zed"), "{sent}");
    }

    #[test]
    fn loot_at_a_dungeons_door_waits_for_whoever_went_in() {
        let (mut w, _) = descend();
        let at = w.arena.avatar("p1").expect("parked at the door").position;
        w.arena.ground_loot.push(meld_world::GroundLoot { entity_id: "l1".into(), kind: "ember_ore".into(), position: at });
        assert!(w.collect_ground_loot().is_empty(), "picked up from inside");
        assert_eq!(w.arena.ground_loot.len(), 1);
        w.location.clear();
        assert_eq!(w.collect_ground_loot().len(), 1);
        assert!(w.arena.ground_loot.is_empty());
    }

    #[test]
    fn a_party_dropped_beside_a_boss_is_shown_the_floor_before_the_fight() {
        let (mut w, key) = descend();
        let floor = floor_of_boss(w.dungeons[&key].def(), "sepulcher")
            .or_else(|| {
                let def = w.dungeons[&key].def();
                def.placements.iter().find(|p| matches!(def.objects.get(&p.id), Some(ObjectKind::Boss { .. }))).map(|p| p.floor)
            })
            .expect("a boss");
        w.drop_to_floor(&["p1".to_string()], &format!("{floor}:boss"));
        w.step_delve_packs(1, 0.1);
        assert!(w.battles.is_empty(), "met on the first tick");
        assert!(w.dungeon_scene_delta("p1").is_some());
        w.battle_immune_until.clear();
        w.step_delve_packs(1, 0.1);
        assert_eq!(w.battles.len(), 1);
    }

    #[test]
    fn a_wasting_delve_boss_opens_no_trial() {
        let (mut w, _) = descend();
        w.dungeons.clear();
        w.location.clear();
        w.start_in_delve(&["p1".to_string()], "sunken_garden");
        let (key, _) = w.dungeon_of("p1").expect("inside");
        let (id, floor) = {
            let def = w.dungeons[&key].def();
            let wasting = |id: &str| matches!(def.objects.get(id), Some(ObjectKind::Boss { wasting: true, .. }));
            let p = def.placements.iter().find(|p| wasting(&p.id)).expect("a wasting boss");
            (p.id.clone(), p.floor)
        };
        // Any kind with a trial, so only `wasting` can stop it.
        boss_fight(&mut w, key, &id, "briarlord", floor);
        assert_eq!(first_trial(&mut w).0, None);
    }

    #[test]
    fn a_gatekeeper_in_the_wild_opens_no_trial() {
        let (mut w, rx) = super::shifting_lands_tests::world(1_000_000, 1);
        std::mem::forget(rx);
        let party = w.run.add_party(vec![("p1".into(), "p1".into(), CharacterClass::Explorer, "r1".into())]);
        w.arena.add_avatar("p1".into(), 5.0);
        w.party_classes.insert("p1".into(), vec![CharacterClass::Explorer; 4]);
        w.hero_hp.insert("p1".into(), vec![9999; 4]);
        let b = Balance::load_default().unwrap();
        let gate = meld_world::MonsterSpawn::dungeon_boss(&b, "gate".into(), "mire", "rustfang", 250, 1);
        assert_eq!(gate.encounter_class, "gatekeeper");
        let at = gate.position;
        w.arena.monsters.insert(0, gate);
        w.arena.avatar_mut("p1").expect("in the world").position = at;
        w.start_battle("p1", party, 0);
        assert_eq!(w.battles.len(), 1);
        assert_eq!(first_trial(&mut w).0, None);
    }

    #[test]
    fn a_body_a_trial_called_pays_nothing() {
        let (mut w, key) = descend();
        boss_fight(&mut w, key, "B1", "sepulcher", 3);
        let owed = |w: &WorldActor| {
            let d = w.battles[0].dungeon.as_ref().expect("a dungeon fight");
            let pay = d.pay.as_ref().expect("delve pay");
            (pay.xp, pay.count, d.felled.clone(), w.battles[0].monster_ids.clone())
        };
        let before = owed(&w);
        assert!(first_trial(&mut w).1.contains("battle.reinforcements"));
        assert_eq!(w.battles[0].battle.wire_combatants().1.len(), 2, "no body came");
        assert_eq!(owed(&w), before);
        let id = w.battles[0].battle_id.clone();
        let (_, effects) = w.handle_battle_end(&id, BattleOutcome::Victory);
        let felled = |e: &&WorldEffect| matches!(e, WorldEffect::Hunt { fact: HuntFact::Felled { .. }, .. });
        assert_eq!(effects.iter().filter(felled).count(), 1, "the body counted as a kill");
    }

    /// CL-4: what a boss is weak to comes off the same profile its fighter is built with.
    #[test]
    fn a_boss_weakness_is_its_own_profile() {
        let weak = weak_marker("pyrewarden");
        assert!(weak.starts_with(":weak:water"), "{weak}");
        assert!(!weak.contains("fire"), "a fire boss is weak to fire? {weak}");
        for (boss, _) in meld_proto::bosses::BOSSES {
            assert!(!weak_marker(boss).is_empty(), "{boss} fears nothing");
        }
    }

    #[test]
    fn a_shifter_feels_the_stairs_before_finding_them() {
        for (classes, feels) in [(vec![CharacterClass::Shifter], true), (vec![CharacterClass::Explorer], false)] {
            let (mut w, key) = descend_as(&classes, 1);
            let radius = f64::from(compute_perks(&w.balance.perks, &[CharacterClass::Shifter], 1).shifter_way_radius);
            let def = w.dungeons[&key].def();
            let ways: Vec<(usize, usize, usize)> = def
                .placements
                .iter()
                .filter(|p| matches!(def.objects.get(&p.id), Some(ObjectKind::Stair)))
                .map(|p| (p.floor, p.x, p.y))
                .collect();
            let (floor, stair, stand) = ways
                .iter()
                .find_map(|&(f, x, y)| {
                    let at = meld_dungeon_run::cell_center(x, y);
                    somewhere(&w, key, f, |d, p| {
                        (2.0..radius - 0.5).contains(&p.distance_to(&at)) && !d.sight(f, p, 30.0).contains(&(x, y))
                    })
                    .map(|p| (f, (x, y), p))
                })
                .expect("a stair out of sight but within reach of the sense");
            w.dungeons.get_mut(&key).unwrap().set_pos("p1", floor, stand);
            w.location.insert("p1".into(), Location::InDungeon { key, floor });
            w.reveal_delves();
            assert_eq!(w.dungeons[&key].explored(floor, stair.0, stair.1), feels, "{classes:?}");
        }
    }

    #[test]
    fn an_iron_hull_hears_a_pack_behind_a_wall() {
        for (classes, hears) in [(vec![CharacterClass::IronHull], true), (vec![CharacterClass::Explorer], false)] {
            let (mut w, key) = descend_as(&classes, 10);
            let reach = f64::from(compute_perks(&w.balance.perks, &[CharacterClass::IronHull], 10).iron_hull_hear_radius);
            let def = w.dungeons[&key].def();
            let packs: Vec<(String, usize)> = def
                .placements
                .iter()
                .filter(|p| matches!(def.objects.get(&p.id), Some(ObjectKind::Spawn { .. })))
                .map(|p| (p.id.clone(), p.floor))
                .collect();
            let (id, floor, stand) = packs
                .iter()
                .find_map(|(id, f)| {
                    let body = w.dungeons[&key].pack(id)?.pos;
                    let cell = (body.x as usize, body.y as usize);
                    somewhere(&w, key, *f, |d, p| {
                        (1.5..reach - 0.5).contains(&p.distance_to(&body)) && !d.sight(*f, p, 30.0).contains(&cell)
                    })
                    .map(|p| (id.clone(), *f, p))
                })
                .expect("somewhere near a pack with a wall between");
            w.dungeons.get_mut(&key).unwrap().set_pos("p1", floor, stand);
            w.location.insert("p1".into(), Location::InDungeon { key, floor });
            let seen = w.dungeon_snapshot("p1", key, floor, 0).payload.get().to_string();
            assert_eq!(seen.contains(&format!("dspawn-{id}-")), hears, "{classes:?}");
        }
    }

    #[test]
    fn a_shifter_knows_what_a_chest_holds() {
        for (classes, knows) in [(vec![CharacterClass::Shifter], true), (vec![CharacterClass::Explorer], false)] {
            let (mut w, key) = descend_as(&classes, 5);
            let d = &w.dungeons[&key];
            let chest = d
                .def()
                .placements
                .iter()
                .find(|p| p.floor == 0 && matches!(d.def().objects.get(&p.id), Some(ObjectKind::Chest { .. })) && d.is_present(&p.id))
                .map(|p| (p.x, p.y))
                .expect("a chest on floor one");
            let stand = somewhere(&w, key, 0, |d, p| p.distance_to(&meld_dungeon_run::cell_center(chest.0, chest.1)) < 4.0 && d.sight(0, p, 6.0).contains(&chest))
                .expect("in sight of the chest");
            w.dungeons.get_mut(&key).unwrap().set_pos("p1", 0, stand);
            let seen = snapshot_of(&w, key);
            assert!(seen.contains("chest:1:0"), "the chest is not in sight");
            assert_eq!(seen.contains(":gear:"), knows, "{classes:?}");
        }
    }

    /// The `chest:…` tag the snapshot draws chest `id` with.
    fn chest_tag(v: &serde_json::Value, id: &str) -> Option<String> {
        match v {
            serde_json::Value::Object(o) if o.values().any(|x| x.as_str() == Some(id)) => {
                o.values().find_map(|x| x.as_str().filter(|s| s.starts_with("chest:")).map(String::from))
            }
            serde_json::Value::Object(o) => o.values().find_map(|x| chest_tag(x, id)),
            serde_json::Value::Array(a) => a.iter().find_map(|x| chest_tag(x, id)),
            _ => None,
        }
    }

    #[test]
    fn a_shifters_read_is_the_opening_at_every_rarity() {
        // Which chests turn up differs from descent to descent, so each copy picks its own
        // and then the loot seed is moved until it holds the rarity wanted.
        let with_a_chest = || {
            let (w, key) = descend_as(&[CharacterClass::Shifter], 5);
            let d = &w.dungeons[&key];
            let chest = d
                .def()
                .placements
                .iter()
                .find(|p| p.floor == 0 && matches!(d.def().objects.get(&p.id), Some(ObjectKind::Chest { .. })) && d.chest_openable(&p.id))
                .map(|p| (p.id.clone(), (p.x, p.y)))
                .expect("an unlocked chest on floor one");
            (w, key, chest)
        };
        let seed_for = |w: &mut WorldActor, key: u64, id: &str| {
            let mut seeds = std::collections::BTreeMap::new();
            for seed in 0..4000 {
                w.dungeons.get_mut(&key).unwrap().descent_seed = seed;
                let reward = dungeon_chest_reward(&w.dungeons[&key], &w.balance, id, "p1").expect("a chest");
                let rarity = reward.rolled.and_then(|l| l.gear).map_or_else(|| "none".to_string(), |g| g.rarity);
                seeds.entry(rarity).or_insert(seed);
            }
            seeds
        };
        let (mut w, key, (id, _)) = with_a_chest();
        let rarities: Vec<String> = seed_for(&mut w, key, &id).into_keys().collect();
        assert!(rarities.iter().any(|r| r == "none") && rarities.len() > 2, "rarities seen: {rarities:?}");
        for rarity in rarities {
            let (mut w, key, (id, cell)) = with_a_chest();
            let seed = seed_for(&mut w, key, &id)[&rarity];
            w.dungeons.get_mut(&key).unwrap().descent_seed = seed;
            let stand = somewhere(&w, key, 0, |d, p| {
                p.distance_to(&meld_dungeon_run::cell_center(cell.0, cell.1)) <= w.balance.world.interaction_radius_tiles
                    && d.sight(0, p, 6.0).contains(&cell)
            })
            .expect("in reach of the chest");
            w.dungeons.get_mut(&key).unwrap().set_pos("p1", 0, stand);
            let seen: serde_json::Value = serde_json::from_str(&snapshot_of(&w, key)).unwrap();
            let entity = format!("dchest-{id}");
            assert_eq!(chest_tag(&seen, &entity), Some(format!("chest:1:0:gear:{rarity}")));
            let (out, _) = w.open_dungeon_chest("p1", &entity, 1);
            let opened: serde_json::Value = serde_json::from_str(out[0].payload.get()).unwrap();
            let got = opened.pointer("/gear_added/0/rarity").or_else(|| opened.pointer("/payload/gear_added/0/rarity"));
            assert!(opened.to_string().contains("\"chest\""), "not opened: {opened}");
            assert_eq!(got.and_then(|g| g.as_str()).unwrap_or("none"), rarity, "{opened}");
        }
    }

    #[test]
    fn a_psyker_pins_a_pack_and_the_fight_is_a_surprise() {
        let (mut w, key) = descend_as(&[CharacterClass::Psyker], 1);
        let (id, body, stand) = a_pack_in_sight(&w, key);
        w.dungeons.get_mut(&key).unwrap().set_pos("p1", 0, stand);
        let pin = RawEnvelope {
            msg_type: "run.psyker_hold".into(),
            seq: 1,
            ts: 0,
            payload: serde_json::json!({ "entity_id": format!("dspawn-{id}-0") }),
        };
        let _ = w.handle_psyker_hold("p1", pin);
        let now = w.tick_count;
        assert!(w.dungeons[&key].pinned(&id, now), "the pack was not pinned");
        assert!(snapshot_of(&w, key).contains(":held"), "a pinned pack does not read as pinned");
        let beside = somewhere(&w, key, 0, |d, p| p.distance_to(&body) < 1.0 && d.in_sight(0, p, body))
            .unwrap_or(body);
        w.dungeons.get_mut(&key).unwrap().set_pos("p1", 0, beside);
        let started = w.step_delve_packs(now, 0.1);
        assert!(started.iter().any(|m| m.payload.get().contains(r#""opening":"surprise""#)), "not a surprise");
    }

    #[test]
    fn a_rift_knight_is_never_ambushed() {
        let (mut w, key) = descend_as(&[CharacterClass::RiftKnight], 10);
        let (_, body, _) = a_pack_in_sight(&w, key);
        let stand = [(-3.0, 0.0), (3.0, 0.0), (0.0, -3.0), (0.0, 3.0)]
            .into_iter()
            .map(|(dx, dy)| Position::new(body.x + dx, body.y + dy))
            .find(|p| w.dungeons[&key].walkable(0, *p) && w.dungeons[&key].in_sight(0, *p, body))
            .expect("open floor near the pack");
        w.dungeons.get_mut(&key).unwrap().set_pos("p1", 0, stand);
        w.dungeons.get_mut(&key).unwrap().set_facing("p1", (stand.x - body.x, stand.y - body.y));
        let started = (1..100).map(|now| w.step_delve_packs(now, 0.1)).find(|out| !out.is_empty());
        let started = started.expect("the pack never reached the party");
        let text: String = started.iter().map(|m| m.payload.get()).collect();
        assert!(text.contains(r#""opening":"rolled""#), "ambushed anyway");
    }

    /// CL-4 (Don's call): a bench can be raised on a delve floor. It stands where the
    /// party is, is drawn on that floor only, and goes when the delve does.
    #[test]
    fn a_bench_goes_up_on_a_delve_floor_and_stays_there() {
        let (mut w, key) = descend_as(&[CharacterClass::Smithwright], 5);
        let forging = w.balance.forge.station_min_forging_level;
        w.skill_levels.insert("p1".into(), HashMap::from([("forging".to_string(), forging)]));
        w.run.run_mut("p1").expect("run").backpack.push(ItemStack {
            item_id: "ore".into(),
            item_kind: "dune_iron".into(),
            quantity: 20,
            insurance: None,
        });
        let here = w.dungeons[&key].occupant("p1").unwrap().pos;
        let build = RawEnvelope {
            msg_type: "run.build_station".into(),
            seq: 1,
            ts: 0,
            payload: serde_json::json!({ "kind": "smith" }),
        };
        let (out, _) = w.handle_build_station("p1", build);
        assert!(out.iter().all(|m| !m.payload.get().contains("\"code\"")), "refused: {:?}", out.iter().map(|m| m.payload.get()).collect::<Vec<_>>());
        assert_eq!(w.arena.avatar("p1").unwrap().state, "in_dungeon", "the parked avatar was moved");
        w.building.get_mut("p1").expect("going up").completes_at = 0;
        let _ = w.advance_building();
        let bench = w.arena.stations.first().expect("a bench").clone();
        assert_eq!(bench.delve, Some((key, 0)));
        assert_eq!(bench.position, here, "the bench is not where the party stands");
        assert!(snapshot_of(&w, key).contains("station:smith:"), "not drawn on its floor");
        assert!(w.bench_at("p1", &bench.entity_id, w.balance.forge.station_radius).is_some(), "cannot be worked at");
        assert!(w.arena.station_at("p1", &bench.entity_id, 1.0e9).is_none(), "it stands in the open world too");
        let _ = w.exit_dungeon("p1", key);
        assert!(w.arena.stations.is_empty(), "the bench outlived its delve");
    }

    /// Beating everything on a floor once takes a party of four about ten levels further:
    /// level 10 by the stair on floor one, level 100 at the bottom (DG-11).
    #[test]
    fn clearing_each_floor_once_keeps_the_party_level_with_it() {
        let (mut w, key) = descend();
        let balance = w.balance.clone();
        for seed in [7, 4242] {
            let inst = w.dungeons.remove(&key).unwrap();
            w.dungeons.insert(key, inst.roll(seed, balance.world_scaling.mlevel_divisor));
            let d = &w.dungeons[&key];
            let def = d.def();
            let mut run = w.run.run_mut("p1").expect("run").clone();
            let firsts = (0..def.grids.len()).filter(|f| !def.grids[*f].shop && !def.grids[*f].continues);
            for (depth, first) in firsts.enumerate() {
                for floor in def.floor_span(first) {
                    let grid = &def.grids[floor];
                    let biome = def.floor_biome(floor);
                    let pct = i64::from(grid.xp_percent.unwrap_or(100));
                    for p in def.placements.iter().filter(|p| p.floor == floor) {
                        let foes: Vec<meld_world::MonsterSpawn> = match def.objects.get(&p.id) {
                            Some(ObjectKind::Spawn { count }) => (0..*count as usize)
                                .map(|i| {
                                    let level = d.creature_level(floor, &p.id, i).expect("level");
                                    meld_world::MonsterSpawn::dungeon_creature(
                                        &balance,
                                        "m".into(),
                                        biome,
                                        d.distance_for_level(level),
                                        d.roster_index(&p.id, i),
                                        seed,
                                    )
                                })
                                .collect(),
                            Some(ObjectKind::Boss { sprite, .. }) => {
                                let top = grid.levels.expect("levels")[1];
                                let at = d.distance_for_level(top);
                                vec![meld_world::MonsterSpawn::dungeon_boss(
                                    &balance, "b".into(), biome, sprite, at, seed,
                                )]
                            }
                            _ => continue,
                        };
                        let pool = foes.iter().map(|m| m.xp_reward).sum::<i64>() * pct / 100;
                        let level = foes.iter().map(|m| m.level).max().expect("a foe");
                        for slot in 0..4 {
                            let paid = meld_run::xp_after_level_gap(
                                pool,
                                level,
                                run.hero_level(slot),
                                &balance,
                            );
                            run.award_hero_xp(slot, 4, 4, paid, &balance);
                        }
                    }
                }
                let target = (depth as i32 + 1) * 10;
                let reached = run.hero_level(0);
                assert!(
                    (target - 1..=target + 4).contains(&reached),
                    "depth {} leaves the party at {reached}, wanted about {target} (seed {seed})",
                    depth + 1
                );
            }
        }
    }

    /// A beaten pack gets up again once its time is out, but never beside the party, and
    /// a boss stays down.
    #[test]
    fn beaten_packs_get_up_again_and_bosses_do_not() {
        let (mut w, key) = descend();
        let (x, y) = pack_on(&w, key, 0);
        let def = w.dungeons[&key].def();
        let pack = def
            .placements
            .iter()
            .find(|p| p.floor == 0 && (p.x, p.y) == (x, y))
            .map(|p| p.id.clone())
            .expect("the pack");
        let boss = def
            .placements
            .iter()
            .find(|p| matches!(def.objects.get(&p.id), Some(ObjectKind::Boss { .. })))
            .map(|p| p.id.clone())
            .expect("a boss");
        let after = w.balance.worldgen.delve_respawn_secs * 1000;
        let d = w.dungeons.get_mut(&key).unwrap();
        for id in [&pack, &boss] {
            d.activate(id);
            d.fell(id, 1_000);
        }
        d.set_pos("p1", 0, Position::new(x as f64 + 2.5, y as f64 + 0.5));
        w.respawn_delve_packs(1_000 + after);
        assert!(w.dungeons[&key].is_active(&pack), "got up on top of the party");
        w.dungeons.get_mut(&key).unwrap().set_pos("p1", 0, Position::new(0.5, 0.5));
        w.respawn_delve_packs(after);
        assert!(w.dungeons[&key].is_active(&pack), "got up early");
        w.respawn_delve_packs(1_000 + after);
        // The run's draw makes some first floors a clear (DG-36), where nothing gets up.
        let clear = w.dungeons[&key].def().floor_goals(0).clear;
        assert_eq!(w.dungeons[&key].is_active(&pack), clear, "got up on a clear floor, or never got up");
        assert!(w.dungeons[&key].is_active(&boss), "a boss got up");
        // And it can be beaten again.
        w.dungeons.get_mut(&key).unwrap().activate(&pack);
        assert!(w.dungeons[&key].is_active(&pack));
    }

    /// Stand just short of the cell next to `(x, y)` on `floor` and take one step.
    fn walk_up_to(w: &mut WorldActor, key: u64, floor: usize, x: usize, y: usize) {
        let from = Position::new(x as f64 - 1.05, y as f64 + 0.5);
        w.dungeons.get_mut(&key).unwrap().set_pos("p1", floor, from);
        w.location.insert("p1".into(), Location::InDungeon { key, floor });
        let intent: wm::MoveIntent = serde_json::from_value(serde_json::json!({
            "move_dir": { "x": 1.0, "y": 0.0 },
            "input_seq": 1,
            "client_pos": { "x": 0.0, "y": 0.0 }
        }))
        .expect("move intent");
        let _ = w.dungeon_move("p1", &intent);
        // A delve pack's touch is checked on the tick, since the pack moves too (DG-19).
        let _ = w.step_delve_packs(1, 0.1);
    }

    /// The first level of the `depth`-th floor that is not a shop.
    fn depth_floor(w: &WorldActor, key: u64, depth: usize) -> usize {
        let def = w.dungeons[&key].def();
        (0..def.grids.len()).filter(|f| !def.grids[*f].shop && !def.grids[*f].continues).nth(depth).expect("that deep")
    }

    /// The first pack on `floor`, by position.
    fn pack_on(w: &WorldActor, key: u64, floor: usize) -> (usize, usize) {
        let def = w.dungeons[&key].def();
        def.placements
            .iter()
            .find(|p| p.floor == floor && matches!(def.objects.get(&p.id), Some(ObjectKind::Spawn { .. })))
            .map(|p| (p.x, p.y))
            .expect("a pack")
    }

    /// A party of `n` players, each with four heroes, inside The Underfold.
    fn descend_together(n: usize) -> (WorldActor, u64) {
        descend_together_into(n, "underfold")
    }

    fn descend_together_into(n: usize, delve: &str) -> (WorldActor, u64) {
        let (mut w, rx) = super::shifting_lands_tests::world(1_000_000, 1);
        std::mem::forget(rx);
        let ids: Vec<String> = (1..=n).map(|i| format!("p{i}")).collect();
        w.run.add_party(
            ids.iter()
                .enumerate()
                .map(|(i, id)| (id.clone(), id.clone(), CharacterClass::Explorer, format!("r{}", i + 1)))
                .collect(),
        );
        for id in &ids {
            w.arena.add_avatar(id.clone(), 5.0);
            w.party_classes.insert(id.clone(), vec![CharacterClass::Explorer; 4]);
            w.hero_hp.insert(id.clone(), vec![9999; 4]);
        }
        w.start_in_delve(&ids, delve);
        let (key, _) = w.dungeon_of("p1").expect("inside");
        (w, key)
    }

    /// The floor is only sent from the party outwards, and only what is near.
    #[test]
    fn a_player_is_sent_the_floor_near_the_party() {
        let (w, key) = descend();
        let view = w.balance.worldgen.delve_view_tiles;
        let seen = w.dungeon_snapshot("p1", key, 0, 0);
        let snapshot: serde_json::Value = serde_json::from_str(seen.payload.get()).expect("json");
        let entities = snapshot["entities"].as_array().expect("entities");
        let me = entities
            .iter()
            .find(|e| e["entity_id"] == "p1")
            .map(|e| (e["position"]["x"].as_f64().unwrap(), e["position"]["y"].as_f64().unwrap()))
            .expect("the party is in it");
        assert!(entities.len() > 20, "the walls round the party are sent");
        assert!(entities.len() < 400, "{} entities: the whole floor", entities.len());
        for e in entities {
            let (x, y) = (e["position"]["x"].as_f64().unwrap(), e["position"]["y"].as_f64().unwrap());
            assert!((x - me.0).abs() <= view && (y - me.1).abs() <= view, "{e} is out of view");
        }
    }

    /// On a delve floor a player is sent the layout the group has explored, what stands
    /// on the floor only where one of it can see now, and the fog to draw over the rest
    /// (DG-20).
    #[test]
    fn a_delve_is_sent_what_the_party_has_seen_and_nothing_out_of_sight() {
        let (mut w, key) = descend();
        let start = w.dungeons[&key].occupants().find(|(p, _)| *p == "p1").unwrap().1.pos;
        w.reveal_delves();
        let looked = |w: &WorldActor| {
            let seen = w.dungeon_snapshot("p1", key, 0, 0);
            let snap: wm::Snapshot = serde_json::from_str(seen.payload.get()).expect("snapshot");
            snap
        };
        let snap = looked(&w);
        let fog = snap.fog.clone().expect("a delve snapshot carries its fog");
        assert!(fog.cells.contains('2') && fog.cells.contains('0'), "fog {:?}", fog.cells.chars().take(80).collect::<String>());
        let mut things = 0;
        for e in &snap.entities {
            let (x, y) = (e.position.x.floor() as u32, e.position.y.floor() as u32);
            let id = e.entity_id.as_str();
            if ["dspawn-", "dchest-", "dnode-", "dboss-", "dtrap-"].iter().any(|p| id.starts_with(p)) {
                things += 1;
                assert_eq!(fog.at(x, y), 2, "{id} sent from out of sight");
            } else if id.starts_with("dwall-") || id.starts_with("ddoor-") || id.starts_with("dstair-") {
                assert!(fog.at(x, y) >= 1, "{id} sent from a cell nobody has seen");
            }
        }
        let grid = &w.dungeons[&key].def().grids[0];
        let far = (0..grid.width)
            .flat_map(|x| (0..grid.height).map(move |y| Position::new(x as f64 + 0.5, y as f64 + 0.5)))
            .filter(|p| w.dungeons[&key].walkable(0, *p) && p.distance_to(&start) > 25.0)
            .step_by(37)
            .take(6)
            .collect::<Vec<_>>();
        assert!(!far.is_empty());
        for at in far {
            w.dungeons.get_mut(&key).unwrap().set_pos("p1", 0, at);
            w.reveal_delves();
            let snap = looked(&w);
            let fog = snap.fog.expect("fog");
            for e in &snap.entities {
                let id = e.entity_id.as_str();
                if ["dspawn-", "dchest-", "dnode-", "dboss-", "dtrap-"].iter().any(|p| id.starts_with(p)) {
                    things += 1;
                    let (x, y) = (e.position.x.floor() as u32, e.position.y.floor() as u32);
                    assert_eq!(fog.at(x, y), 2, "{id} sent from out of sight");
                }
            }
        }
        assert!(things > 0, "nothing was ever in sight to check");
        let (sx, sy) = (start.x as usize, start.y as usize);
        assert!(w.dungeons[&key].explored(0, sx, sy), "the start was forgotten");
    }

    /// Each player past the first grows every group, and gives a boss more health; what a
    /// hero is paid stays what it was.
    #[test]
    fn more_players_mean_a_harder_fight_but_not_a_richer_one() {
        let mut results = Vec::new();
        for players in [1usize, 2, 4] {
            let (mut w, key) = descend_together(players);
            let (x, y) = pack_on(&w, key, 0);
            walk_up_to(&mut w, key, 0, x, y);
            let battle = w.battles.first().expect("a fight");
            let foes = battle.battle.wire_combatants().1.len();
            let pay = battle.dungeon.as_ref().and_then(|d| d.pay).expect("delve pay");
            results.push((players, foes, pay.count));
        }
        let (_, solo, base) = results[0];
        assert_eq!(results[1].1, (solo + 1).min(8), "two players add one monster");
        assert_eq!(results[2].1, (solo + 3).min(8), "four players add three");
        assert!(results.iter().all(|(_, _, c)| *c == base), "pay is for the group as drawn");
    }

    /// A pack that sees a player runs them down (DG-19). Reaching them from behind is an
    /// ambush and face to face is an ordinary rolled fight (DG-38): a pack chases whatever
    /// it sees, so a chase alone cannot be what makes one. A player still shaking off the
    /// last fight is left alone.
    #[test]
    fn a_pack_that_runs_you_down_ambushes_you() {
        let (mut w, key, _, stand) = one_pack_beside_the_hero();
        w.dungeons.get_mut(&key).unwrap().set_pos("p1", 0, stand);
        w.battle_immune_until.insert("p1".into(), now_ms() + 60_000);
        for now in 1..40 {
            assert!(w.step_delve_packs(now, 0.1).is_empty(), "a fight with a player who just left one");
        }
        assert!(opening_when_run_down(true).contains(r#""opening":"ambush""#), "not an ambush");
        assert!(opening_when_run_down(false).contains(r#""opening":"rolled""#), "ambushed face to face");
    }

    /// A delve where only one pack is still standing, on its spawn cell, and the open floor
    /// three cells from it for the hero. Another pack could reach the hero first from another
    /// side, and one that has wandered starts its chase from a different place every run.
    fn one_pack_beside_the_hero() -> (WorldActor, u64, String, Position) {
        let (mut w, key) = descend();
        let def = w.dungeons[&key].def();
        let mut packs: Vec<String> = def
            .placements
            .iter()
            .filter(|p| matches!(def.objects.get(&p.id), Some(ObjectKind::Spawn { .. })))
            .map(|p| p.id.clone())
            .collect();
        let (x, y) = pack_on(&w, key, 0);
        let id = def.placements.iter().find(|p| p.floor == 0 && (p.x, p.y) == (x, y)).unwrap().id.clone();
        packs.retain(|other| *other != id);
        for other in &packs {
            w.dungeons.get_mut(&key).unwrap().activate(other);
        }
        let home = w.dungeons[&key].pack(&id).unwrap().home;
        let stand = [(-3.0, 0.0), (3.0, 0.0), (0.0, -3.0), (0.0, 3.0)]
            .into_iter()
            .map(|(dx, dy)| Position::new(home.x + dx, home.y + dy))
            .find(|p| w.dungeons[&key].walkable(0, *p))
            .expect("open floor near the pack");
        (w, key, id, stand)
    }

    fn opening_when_run_down(back_turned: bool) -> String {
        let (mut w, key, id, stand) = one_pack_beside_the_hero();
        w.dungeons.get_mut(&key).unwrap().set_pos("p1", 0, stand);
        let started = (1..100).find_map(|now| {
            let at = w.dungeons[&key].pack(&id).unwrap().pos;
            let me = w.dungeons[&key].occupant("p1").unwrap().pos;
            let away = (me.x - at.x, me.y - at.y);
            let facing = if back_turned { away } else { (-away.0, -away.1) };
            w.dungeons.get_mut(&key).unwrap().set_facing("p1", facing);
            Some(w.step_delve_packs(now, 0.1)).filter(|out| !out.is_empty())
        });
        let started = started.expect("the pack never reached the player");
        started.iter().map(|m| m.payload.get()).collect()
    }

    #[test]
    fn one_monster_stands_for_a_group_of_two_or_three() {
        let (mut w, key) = descend();
        let (x, y) = pack_on(&w, key, 0);
        let (id, count) = {
            let def = w.dungeons[&key].def();
            let at = def.placements.iter().find(|p| p.floor == 0 && (p.x, p.y) == (x, y));
            let id = at.expect("the group").id.clone();
            let Some(ObjectKind::Spawn { count }) = def.objects.get(&id) else {
                panic!("not a group");
            };
            (id, *count as usize)
        };
        assert!((2..=3).contains(&count), "a group of {count}");
        // Only what the party can see is sent (DG-20), so stand it in sight of the group.
        let body = w.dungeons[&key].pack(&id).unwrap().pos;
        let (bx, by) = (body.x as usize, body.y as usize);
        let stand = {
            let d = &w.dungeons[&key];
            let grid = &d.def().grids[0];
            (0..grid.width)
                .flat_map(|x| (0..grid.height).map(move |y| Position::new(x as f64 + 0.5, y as f64 + 0.5)))
                .find(|p| {
                    (3.0..4.5).contains(&p.distance_to(&body))
                        && d.walkable(0, *p)
                        && d.sight(0, *p, 6.0).contains(&(bx, by))
                })
                .expect("somewhere in sight of the group")
        };
        w.dungeons.get_mut(&key).unwrap().set_pos("p1", 0, stand);
        let seen = w.dungeon_snapshot("p1", key, 0, 0);
        let seen = seen.payload.get();
        assert_eq!(seen.matches(&format!("dspawn-{id}-")).count(), 1, "one on the map");
        walk_up_to(&mut w, key, 0, x, y);
        let pay = w.battles.first().and_then(|b| b.dungeon.as_ref()).and_then(|d| d.pay);
        assert_eq!(pay.expect("a delve fight").count as usize, count, "all of them fight");
    }

    #[test]
    fn walking_up_to_a_pack_starts_a_fight_at_the_floors_levels() {
        for depth in [0usize, 4, 9] {
            let (mut w, key) = descend();
            let floor = depth_floor(&w, key, depth);
            let (x, y) = pack_on(&w, key, floor);
            walk_up_to(&mut w, key, floor, x, y);
            let pay = w.battles.first().and_then(|b| b.dungeon.as_ref()).and_then(|d| d.pay);
            let pay = pay.unwrap_or_else(|| panic!("floor {floor}: no delve fight"));
            let (lo, hi) = (depth as i32 * 10 + 1, depth as i32 * 10 + 10);
            assert!((lo..=hi).contains(&pay.level), "floor {floor}: level {}", pay.level);
            assert!(pay.xp > 0, "floor {floor}: a fight worth nothing");
            assert!(pay.distance >= (lo as f64 * 12.5) as i64, "floor {floor}: loot from {}", pay.distance);
        }
    }

    #[test]
    fn winning_a_delve_fight_pays_experience_and_loot() {
        let (mut w, key) = descend();
        let mut always = (*w.balance).clone();
        always.runs.town_portal_drop_chance = 1.0;
        w.balance = Arc::new(always);
        let (x, y) = pack_on(&w, key, 0);
        walk_up_to(&mut w, key, 0, x, y);
        let bid = w.battles.first().expect("a fight").battle_id.clone();
        let (_, _) = w.handle_battle_end(&bid, BattleOutcome::Victory);
        let run = w.run.runs.iter().find(|r| r.player_id == "p1").expect("run");
        assert!(run.hero_xp.iter().any(|x| *x > 0) || run.run_level > 1, "no experience");
        assert!(!run.backpack.is_empty(), "no loot");
        assert!(!run.backpack.iter().any(|i| i.item_kind == TOWN_PORTAL), "a portal a delve refuses");
    }

    /// Win the fight guarding object `id` of The Underfold; what it was a milestone for.
    fn milestones_for_beating(id: &str) -> Vec<meld_proto::unlocks::Milestone> {
        milestones_for_beating_if(id, |_| true).1
    }

    /// As [`milestones_for_beating`], descending again until the boss drawn at `id` (DG-34)
    /// is one `want` accepts; also the boss it was.
    fn milestones_for_beating_if(id: &str, want: impl Fn(&str) -> bool) -> (String, Vec<meld_proto::unlocks::Milestone>) {
        let (mut w, key, boss) = (0..64)
            .map(|_| {
                let (w, key) = descend();
                let boss = match w.dungeons[&key].def().objects.get(id) {
                    Some(ObjectKind::Boss { sprite, .. }) => sprite.clone(),
                    _ => String::new(),
                };
                (w, key, boss)
            })
            .find(|(_, _, boss)| want(boss))
            .unwrap_or_else(|| panic!("{id}: no descent drew the boss wanted"));
        let (floor, x, y) = {
            let p = w.dungeons[&key].def().placements.iter().find(|p| p.id == id).expect("placed");
            (p.floor, p.x, p.y)
        };
        // A boss is fought from two cells off and a pack from one.
        for step in [1, 0] {
            if w.battles.is_empty() {
                walk_up_to(&mut w, key, floor, x - step, y);
            }
        }
        let battle = w.battles.first().unwrap_or_else(|| panic!("{id}: no fight"));
        let bid = battle.battle_id.clone();
        let (_, effects) = w.handle_battle_end(&bid, BattleOutcome::Victory);
        let milestones = effects
            .into_iter()
            .filter_map(|e| match e {
                WorldEffect::Milestone { milestone, .. } => Some(milestone),
                _ => None,
            })
            .collect();
        (boss, milestones)
    }

    /// Win the fight guarding object `id` of The Underfold; the hunt facts it reported.
    fn hunts_for_beating(id: &str) -> Vec<HuntFact> {
        let (w, key) = descend();
        hunts_for_beating_in(w, key, id)
    }

    fn hunts_for_beating_in(mut w: WorldActor, key: u64, id: &str) -> Vec<HuntFact> {
        let (floor, x, y) = {
            let p = w.dungeons[&key].def().placements.iter().find(|p| p.id == id).expect("placed");
            (p.floor, p.x, p.y)
        };
        for step in [1, 0] {
            if w.battles.is_empty() {
                walk_up_to(&mut w, key, floor, x - step, y);
            }
        }
        let bid = w.battles.first().unwrap_or_else(|| panic!("{id}: no fight")).battle_id.clone();
        let (_, effects) = w.handle_battle_end(&bid, BattleOutcome::Victory);
        effects
            .into_iter()
            .filter_map(|e| match e {
                WorldEffect::Hunt { fact, .. } => Some(fact),
                _ => None,
            })
            .collect()
    }

    /// DG-24: a dungeon's monsters count toward the board's hunts by their own kind and
    /// class, as the wild's do. Its boss is a Gatekeeper, and only the boss clears a dungeon.
    #[test]
    fn a_delve_fight_counts_toward_the_boards_hunts() {
        let (w, key) = descend();
        let (x, y) = pack_on(&w, key, 0);
        let pack = w.dungeons[&key].def().placements.iter().find(|p| (p.floor, p.x, p.y) == (0, x, y));
        let pack = hunts_for_beating(&pack.expect("a pack").id);
        let felled: Vec<_> = pack.iter().filter(|f| matches!(f, HuntFact::Felled { .. })).collect();
        assert!(!felled.is_empty(), "a pack counted for nothing: {pack:?}");
        assert!(felled.iter().all(|f| matches!(f, HuntFact::Felled { class, .. } if class == "standard")));
        assert!(!pack.iter().any(|f| matches!(f, HuntFact::DungeonCleared)), "a pack is not a dungeon");
        let boss = hunts_for_beating("B1");
        assert_eq!(boss.iter().filter(|f| matches!(f, HuntFact::DungeonCleared)).count(), 1, "{boss:?}");
        let gatekeepers = boss
            .iter()
            .filter(|f| matches!(f, HuntFact::Felled { class, .. } if class == "gatekeeper"))
            .count();
        assert_eq!(gatekeepers, 1, "a delve boss is a Gatekeeper: {boss:?}");
    }

    /// DG-23: a delve's boss is a champion, and one of undead lineage is a rite. A pack of
    /// ordinary monsters is neither.
    #[test]
    fn a_delve_boss_earns_what_a_champion_and_a_rite_earn() {
        use meld_proto::unlocks::Milestone::{EliteFelled, SurvivedUndeadRite};
        // The boss at each spot is drawn (DG-34), so ask for the lineage each half needs.
        let undead = |b: &str| meld_world::abilities::boss_faction(b) == Some("undead");
        let (living, beat) = milestones_for_beating_if("B1", |b| !undead(b));
        assert!(beat.contains(&EliteFelled), "{living}: {beat:?}");
        assert!(!beat.contains(&SurvivedUndeadRite), "{living} is not the dead");
        let (dead, beat) = milestones_for_beating_if("B2", undead);
        assert!(beat.contains(&EliteFelled) && beat.contains(&SurvivedUndeadRite), "{dead}: {beat:?}");
        let (w, key) = descend();
        let (x, y) = pack_on(&w, key, 0);
        let pack = w.dungeons[&key].def().placements.iter().find(|p| (p.floor, p.x, p.y) == (0, x, y));
        let pack = milestones_for_beating(&pack.expect("a pack").id);
        assert!(!pack.contains(&EliteFelled) && !pack.contains(&SurvivedUndeadRite), "{pack:?}");
    }

    /// DG-34: the boss a party walks into is the one the run drew for that floor (its kit,
    /// title and lineage ride `boss:<key>`), and the last floor's is the one authored there.
    #[test]
    fn the_boss_a_party_meets_is_the_one_the_draw_put_there() {
        let authored_last = match meld_dungeon_content::by_name("underfold").unwrap().objects.get("B5") {
            Some(ObjectKind::Boss { sprite, .. }) => sprite.clone(),
            _ => panic!("the last boss"),
        };
        for id in ["B1", "B2", "B3", "B4", "B5"] {
            let (mut w, key) = descend();
            let (boss, floor, x, y) = {
                let def = w.dungeons[&key].def();
                let p = def.placements.iter().find(|p| p.id == id).expect("placed");
                let Some(ObjectKind::Boss { sprite, .. }) = def.objects.get(id) else { panic!("{id}") };
                (sprite.clone(), p.floor, p.x, p.y)
            };
            if id == "B5" {
                assert_eq!(boss, authored_last, "the last floor keeps its boss");
            }
            for step in [1, 0] {
                if w.battles.is_empty() {
                    walk_up_to(&mut w, key, floor, x - step, y);
                }
            }
            let battle = w.battles.first().unwrap_or_else(|| panic!("{id}: no fight"));
            let foes = battle.battle.wire_combatants().1;
            let want = format!("boss:{boss}");
            assert!(foes.iter().any(|f| f.statuses.contains(&want)), "{id} on floor {floor}: no {want} in {foes:?}");
        }
    }

    /// DG-28: at 25% of a gatekeeper, Choirmother's Hymn mended as fast as a party at the
    /// floor's level could hurt her.
    #[test]
    fn a_delve_boss_is_a_few_creatures_of_its_level() {
        let b = Balance::load_default().unwrap();
        let def = meld_dungeon_content::by_name("underfold").unwrap();
        let creatures = |id: &str| match def.objects.get(id) {
            Some(ObjectKind::Boss { hp_percent, .. }) => {
                b.encounters.gatekeeper_hp_mult * f64::from(hp_percent.unwrap_or(100)) / 100.0
            }
            _ => panic!("{id} is not a boss"),
        };
        for id in ["B1", "B2", "B3", "B4"] {
            let n = creatures(id);
            assert!((2.0..=4.5).contains(&n), "{id} is {n:.1} creatures of its level");
            assert!(creatures("B5") > n, "{id} outweighs the last boss");
        }
    }

    /// DG-28: Choirmother's Choir dreads the whole party and nothing in her kit shakes it, so
    /// the cure has to be something a delver can buy, in town and between floors.
    #[test]
    fn a_delver_can_buy_what_lifts_dread() {
        use meld_proto::consumables::{consumable, ConsumableEffect};
        let lifts = |k: &str| consumable(k).is_some_and(|c| matches!(c.effect, ConsumableEffect::Cleanse));
        let b = Balance::load_default().unwrap();
        let delve = &b.worldgen.delve_shop_stock;
        assert!(delve.iter().any(|k| lifts(k) && b.consumable.price(k).is_some()), "{delve:?}");
        assert!(crate::APOTHECARY_SHELF.iter().any(|k| lifts(k) && b.consumable.price(k).is_some()));
    }

    /// A drink is the only use a delve gives a bought thing; a Town Portal's is extraction.
    #[test]
    fn nothing_a_delve_shop_sells_is_refused_in_a_delve() {
        let b = Balance::load_default().unwrap();
        let delve = meld_dungeon_content::by_name("underfold").unwrap();
        let portals = meld_dungeon_run::DungeonInstance::new(1, delve, 0, 0).town_portal_allowed();
        for k in &b.worldgen.delve_shop_stock {
            let usable = meld_proto::consumables::consumable(k).is_some() || (k == TOWN_PORTAL && portals);
            assert!(usable, "{k} cannot be used inside a delve");
        }
    }

    /// `MELD_DELVE_FLOOR=d<N>` is the Nth floor of the run's own draw, which a grid index
    /// cannot promise once shops and lower levels are drawn in between.
    #[test]
    fn a_depth_names_a_floor_whatever_the_draw_put_between() {
        let (w, key) = descend();
        let grids = &w.dungeons[&key].def().grids;
        let floors: Vec<usize> =
            (1..=10).map(|n| delve_floor_named(grids, &format!("d{n}")).expect("ten floors")).collect();
        assert!(floors.windows(2).all(|p| p[0] < p[1]), "{floors:?}");
        assert!(floors.iter().all(|&f| !grids[f].shop && !grids[f].continues), "{floors:?}");
        assert!(grids.iter().any(|g| g.shop) && grids.iter().any(|g| g.continues), "nothing drawn between");
        assert_eq!(floors[9], grids.len() - 1, "the tenth is the last");
        assert_eq!(delve_floor_named(grids, "d0"), None);
        assert_eq!(delve_floor_named(grids, "d11"), None);
    }

    /// **EVERY CLASS CAN BE EARNED WITHOUT LEAVING DUNGEON MODE** (DG-23). The match has no
    /// wildcard, so a new trigger has to say where a delve raises it before this compiles.
    #[test]
    fn every_class_can_be_unlocked_in_a_delve() {
        use meld_proto::unlocks::{Trigger, UnlockKind, UNLOCKS};
        let defs: Vec<_> = meld_dungeon_content::delves().collect();
        let bosses: Vec<&str> = defs
            .iter()
            .flat_map(|d| d.objects.values())
            .filter_map(|o| match o {
                ObjectKind::Boss { sprite, .. } => Some(sprite.as_str()),
                _ => None,
            })
            .chain(defs.iter().flat_map(|d| d.boss_tiers.iter().flatten().map(String::as_str)))
            .collect();
        let nodes = defs.iter().any(|d| d.objects.values().any(|o| matches!(o, ObjectKind::Node)));
        for u in UNLOCKS.iter().filter(|u| !matches!(u.kind, UnlockKind::Title)) {
            let earned = match u.trigger {
                Trigger::Start | Trigger::DungeonEntered | Trigger::Extracted | Trigger::PartyWipe { .. } => true,
                // Forged at the town anvil, from what delve nodes give.
                Trigger::GearForged | Trigger::NodeExhausted => nodes,
                Trigger::HeroesAtLevel { level, .. } => defs
                    .iter()
                    .flat_map(|d| &d.grids)
                    .any(|g| g.levels.is_some_and(|[_, top]| i64::from(top) >= i64::from(level))),
                Trigger::EliteFelled => !bosses.is_empty(),
                Trigger::SurvivedUndeadRite => {
                    bosses.iter().any(|b| meld_world::abilities::boss_faction(b) == Some("undead"))
                }
                Trigger::PacifistDepth { .. } => false,
            };
            assert!(earned, "{} cannot be earned in dungeon mode", u.key);
        }
    }

    /// Beat whatever bosses hold depth `depth` of this run; the floor's last level.
    fn beat_depth(w: &mut WorldActor, key: u64, depth: usize) -> usize {
        let def = w.dungeons[&key].def();
        let floor = def.last_level(depth_floor(w, key, depth - 1));
        let bosses: Vec<(usize, usize)> = def
            .placements
            .iter()
            .filter(|p| p.floor == floor && matches!(def.objects.get(&p.id), Some(ObjectKind::Boss { .. })))
            .map(|p| (p.x, p.y))
            .collect();
        for (x, y) in bosses {
            // A pack standing by the boss may be met first.
            for _ in 0..8 {
                if w.dungeons[&key].bosses_beaten(floor) {
                    break;
                }
                w.battle_immune_until.clear();
                for step in [1, 0] {
                    if w.battles.is_empty() {
                        walk_up_to(w, key, floor, x - step, y);
                    }
                }
                let bid = w.battles.first().expect("a fight by the boss").battle_id.clone();
                // Through the events, which is where a dungeon fight opens what it guarded.
                let won = BattleEvent::Ended { outcome: BattleOutcome::Victory };
                let _ = w.emit_battle_events(&bid, vec![won]);
            }
        }
        assert!(w.dungeons[&key].bosses_beaten(floor), "depth {depth}'s boss still stands");
        w.pending_effects.clear();
        floor
    }

    /// Put `pid` on `cell` of `floor` at a level no gate refuses, and let them take it.
    fn step_onto(w: &mut WorldActor, pid: &str, key: u64, floor: usize, cell: (usize, usize)) {
        let d = w.dungeons.get_mut(&key).unwrap();
        d.set_party_level(pid, 100);
        d.set_pos(pid, floor, meld_dungeon_run::cell_center(cell.0, cell.1));
        w.location.insert(pid.into(), Location::InDungeon { key, floor });
        let intent: wm::MoveIntent = serde_json::from_value(serde_json::json!({
            "move_dir": { "x": 0.01, "y": 0.0 },
            "input_seq": 1,
            "client_pos": { "x": 0.0, "y": 0.0 }
        }))
        .expect("move intent");
        let _ = w.dungeon_move(pid, &intent);
    }

    fn stair_down(w: &WorldActor, key: u64, floor: usize) -> (usize, usize) {
        let def = w.dungeons[&key].def();
        def.way_on(floor)
            .find(|&(x, y)| !def.exits.iter().any(|e| (e.floor, e.x, e.y) == (floor, x, y)))
            .expect("a stair down")
    }

    fn exit_of(w: &WorldActor, key: u64, floor: usize) -> (usize, usize) {
        let e = w.dungeons[&key].def().exits.iter().find(|e| e.floor == floor).expect("an exit");
        (e.x, e.y)
    }

    fn facts_of(effects: Vec<WorldEffect>) -> Vec<HuntFact> {
        effects
            .into_iter()
            .filter_map(|e| match e {
                WorldEffect::Hunt { fact, .. } => Some(fact),
                _ => None,
            })
            .collect()
    }

    fn credited(goal: &meld_proto::hunts::HuntGoal, facts: &[HuntFact]) -> i32 {
        facts.iter().map(|f| goal.credits(&f.as_event())).sum()
    }

    /// Every posted hunt is finished here by what a delve really reports. A new kind of
    /// goal does not compile until it says how.
    #[test]
    fn every_posted_hunt_can_be_finished_in_a_delve() {
        use meld_proto::hunts::{HuntGoal, HUNTS};
        let open = Balance::load_default().unwrap().release.world_mode_open;
        assert!(!open, "this test is about dungeon mode");
        for def in HUNTS.iter().filter(|h| h.posted(open)) {
            let facts = match def.goal {
                HuntGoal::Fell { creature, .. } => fight_until_felled(creature),
                HuntGoal::FellClass { class, .. } => {
                    assert_eq!(class, "gatekeeper", "a delve promotes no other champion");
                    hunts_for_beating("B1")
                }
                HuntGoal::ClearDungeon { .. } => hunts_for_beating("B1"),
                HuntGoal::ClearFloor { delve, depth } => {
                    let (mut w, key) = descend_into(delve);
                    let floor = beat_depth(&mut w, key, depth as usize);
                    let stair = stair_down(&w, key, floor);
                    step_onto(&mut w, "p1", key, floor, stair);
                    facts_of(std::mem::take(&mut w.pending_effects))
                }
                HuntGoal::EscapeFloor { .. } => {
                    assert!(some_run_draws_an_escape(), "no draw ever holds an escape floor");
                    escape_facts()
                }
                HuntGoal::ExtractCleared { delve, depth } => {
                    let (mut w, key) = descend_into(delve);
                    let floor = beat_depth(&mut w, key, depth as usize);
                    let exit = exit_of(&w, key, floor);
                    step_onto(&mut w, "p1", key, floor, exit);
                    let mut banked = w.harvest_extractions(now_ms());
                    banked.pop().expect("banked").delve_facts
                }
                HuntGoal::Depth { .. } | HuntGoal::ExtractFrom { .. } => {
                    panic!("{}: a delve has no distance", def.key)
                }
            };
            assert!(credited(&def.goal, &facts) > 0, "{} got nothing from {facts:?}", def.key);
        }
    }

    /// Fight packs in the creature's own biomes until one of them is it: the roster a
    /// pack draws from is seeded per run.
    fn fight_until_felled(creature: &str) -> Vec<HuntFact> {
        let homes = meld_world::biomes_of_creature(creature);
        for _ in 0..64 {
            let (w, key) = descend();
            let def = w.dungeons[&key].def();
            let id = def
                .placements
                .iter()
                .filter(|p| homes.contains(&def.floor_biome(p.floor)))
                .find(|p| matches!(def.objects.get(&p.id), Some(ObjectKind::Spawn { .. })))
                .map(|p| p.id.clone())
                .expect("a floor of its biome holds packs");
            let facts = hunts_for_beating_in(w, key, &id);
            if facts.iter().any(|f| matches!(f, HuntFact::Felled { creature: c, .. } if c == creature)) {
                return facts;
            }
        }
        panic!("no delve pack held a {creature}");
    }

    fn some_run_draws_an_escape() -> bool {
        let def = meld_dungeon_content::by_name("underfold").unwrap();
        let rules = meld_dungeon_content::DrawRules {
            tiles_per_sec: 4.0,
            escape_walk_mult: 3.0,
            escape_secs_per_pack: 20.0,
            reach_level_share: 0.5,
            survive_wave_secs: 30,
            survive_wave_packs: 1,
            survive_pack_share: 0.5,
            shop_floors: 2,
        };
        (0..64).any(|seed| {
            meld_dungeon_content::draw(def, seed, &rules).grids.iter().any(|g| g.goals.time_limit.is_some())
        })
    }

    /// Run a clock floor down to its stair; what it reported.
    fn escape_facts() -> Vec<HuntFact> {
        let (mut w, key) = inside_two("time_limit = 100");
        let stair = stair_down(&w, key, 0);
        step_onto(&mut w, "p1", key, 0, stair);
        facts_of(std::mem::take(&mut w.pending_effects))
    }

    /// Put `p1` on the first of two floors of an authored delve with `goals`.
    fn inside_two(goals: &str) -> (WorldActor, u64) {
        let (mut w, key) = descend();
        let src = format!(
            r#"
name = "underfold"
biome = "forest"
delve = true
[legend]
A = "stair S1 down"
J = "stair S1 up"
[[floor]]
levels = [1, 10]
{goals}
grid = """
#######
#>..A.#
#######
"""
[[floor]]
levels = [11, 20]
grid = """
#######
#J...<#
#######
"""
"#
        );
        let def: &'static meld_dungeon_content::DungeonDef =
            Box::leak(Box::new(meld_dungeon_content::parse_and_validate(&src).expect("valid")));
        let mut d = DungeonInstance::new(key, def, 0, 0);
        d.enter("p1");
        w.dungeons.insert(key, d);
        w.location.insert("p1".into(), Location::InDungeon { key, floor: 0 });
        (w, key)
    }

    #[test]
    fn a_floor_is_reported_with_its_depth_once_and_the_door_in_finishes_nothing() {
        let (mut w, key) = inside_two("");
        w.tick_count = 70;
        let stair = stair_down(&w, key, 0);
        step_onto(&mut w, "p1", key, 0, stair);
        let mark = |depth, ticks| DelveMark { delve: "underfold".into(), depth, ticks };
        let facts = facts_of(std::mem::take(&mut w.pending_effects));
        assert_eq!(facts, vec![HuntFact::FloorCleared { mark: mark(1, 70), escape: false }]);
        step_onto(&mut w, "p1", key, 0, stair);
        assert!(w.pending_effects.is_empty(), "a floor is finished once");

        let _ = w.exit_dungeon("p1", key);
        let banked = w.harvest_extractions(now_ms()).pop().expect("banked");
        assert_eq!(banked.delve_facts, vec![HuntFact::DelveExtracted(mark(1, 70))]);

        let (mut w, key) = inside_two("");
        let _ = w.exit_dungeon("p1", key);
        let banked = w.harvest_extractions(now_ms()).pop().expect("banked");
        assert_eq!(banked.delve_facts, vec![HuntFact::DelveExtracted(mark(0, 0))]);
    }

    /// Each co-op player is credited for the floors they walked past and the home they
    /// reached, and not for another's.
    #[test]
    fn delve_goals_are_credited_to_each_player_who_did_them() {
        let (mut w, key) = descend_together(2);
        let floor = beat_depth(&mut w, key, 2);
        let stair = stair_down(&w, key, floor);
        for pid in ["p1", "p2"] {
            step_onto(&mut w, pid, key, floor, stair);
        }
        let who: Vec<String> = std::mem::take(&mut w.pending_effects)
            .into_iter()
            .filter_map(|e| match e {
                WorldEffect::Hunt { player_id, fact: HuntFact::FloorCleared { mark, .. } } => {
                    assert_eq!(mark.depth, 2);
                    Some(player_id)
                }
                _ => None,
            })
            .collect();
        assert_eq!(who, ["p1", "p2"]);

        let _ = w.exit_dungeon("p2", key);
        let banked = w.harvest_extractions(now_ms());
        assert_eq!(banked.len(), 1);
        assert!(matches!(&banked[0].delve_facts[..], [HuntFact::DelveExtracted(m)] if m.depth == 2));
        assert_eq!(w.dungeons[&key].deepest_cleared("p1"), 2, "p1 is still down there");
    }

    /// (player, posting, bottom floor) for each floor put up for `name`'s boards.
    fn board_posts(w: &mut WorldActor, name: &str) -> Vec<(String, meld_db::DelvePosting, bool)> {
        std::mem::take(&mut w.pending_effects)
            .into_iter()
            .filter_map(|e| match e {
                WorldEffect::DelveFloor { player_id, delve, posting, last_floor } => {
                    assert_eq!(delve, name);
                    Some((player_id, posting, last_floor))
                }
                _ => None,
            })
            .collect()
    }

    /// Each of a pair goes up under their own name, at the depth they reached and the
    /// world ticks since the run began, and a wipe afterwards posts nothing further.
    #[test]
    fn a_delve_board_takes_depth_and_time_from_each_players_own_run() {
        // Not a drawn delve: a draw can shut floor 1's stair behind a survive or clear goal.
        let (mut w, key) = descend_together_into(2, "sunken_garden");
        let opened = w.dungeons[&key].opened_at;
        let first = beat_depth(&mut w, key, 1);
        w.tick_count = opened + 300;
        let stair = stair_down(&w, key, first);
        step_onto(&mut w, "p1", key, first, stair);
        w.tick_count = opened + 340;
        step_onto(&mut w, "p2", key, first, stair);
        let posts = board_posts(&mut w, "sunken_garden");
        let seen: Vec<_> = posts
            .iter()
            .map(|(p, m, last)| (p.as_str(), m.depth, m.ticks, m.group_size, *last))
            .collect();
        assert_eq!(seen, [("p1", 1, 300, 2, false), ("p2", 1, 340, 2, false)]);
        assert_eq!(posts[0].1.classes, vec!["explorer"; 4]);

        let second = beat_depth(&mut w, key, 2);
        w.tick_count = opened + 900;
        let stair = stair_down(&w, key, second);
        step_onto(&mut w, "p1", key, second, stair);
        let posts = board_posts(&mut w, "sunken_garden");
        assert_eq!(posts.len(), 1, "only p1 went deeper: {posts:?}");
        assert_eq!((posts[0].0.as_str(), posts[0].1.depth, posts[0].1.ticks), ("p1", 2, 900));

        // A wipe takes nothing back and adds nothing: what was posted was posted at the time.
        let wiped = w.world_death("p1");
        drop(wiped);
        assert!(board_posts(&mut w, "sunken_garden").is_empty());
    }

    #[test]
    fn walking_out_of_the_bottom_floor_is_a_clear_of_the_delve() {
        let (mut w, key) = inside_two("");
        w.tick_count = 70;
        let stair = stair_down(&w, key, 0);
        step_onto(&mut w, "p1", key, 0, stair);
        assert!(!board_posts(&mut w, "underfold")[0].2, "a floor short of the bottom");
        w.tick_count = 500;
        let exit = exit_of(&w, key, 1);
        step_onto(&mut w, "p1", key, 1, exit);
        let posts = board_posts(&mut w, "underfold");
        assert_eq!(posts.len(), 1, "{posts:?}");
        assert_eq!((posts[0].1.depth, posts[0].1.ticks, posts[0].2), (2, 500, true));
    }

    #[test]
    fn a_node_in_the_delve_can_be_gathered() {
        let (mut w, key) = descend();
        let (id, x, y) = {
            let d = &w.dungeons[&key];
            d.def()
                .placements
                .iter()
                .find(|p| {
                    p.floor == 0
                        && matches!(d.def().objects.get(&p.id), Some(ObjectKind::Node))
                        && d.is_present(&p.id)
                })
                .map(|p| (p.id.clone(), p.x, p.y))
                .expect("a node turned up on floor one")
        };
        w.dungeons.get_mut(&key).unwrap().set_pos("p1", 0, meld_dungeon_run::cell_center(x, y));
        let request = RawEnvelope {
            msg_type: "run.harvest".into(),
            seq: 1,
            ts: 0,
            payload: serde_json::json!({ "entity_id": format!("dnode-{id}") }),
        };
        let _ = w.handle_harvest("p1", request);
        w.harvest.get_mut("p1").expect("gathering").next_at = 0;
        let _ = w.advance_harvests();
        let run = w.run.runs.iter().find(|r| r.player_id == "p1").expect("run");
        assert!(!run.backpack.is_empty(), "nothing gathered");
        assert_eq!(w.arena.avatar("p1").expect("avatar").state, "in_dungeon");
    }

    /// DG-12: a delve's way out is the way home — the run is extracted, haul and all.
    #[test]
    fn leaving_a_delve_banks_the_haul() {
        let (mut w, key) = descend();
        w.run.run_mut("p1").expect("run").chits = 7;
        let _ = w.exit_dungeon("p1", key);
        assert_eq!(w.extraction.get("p1").map(|e| e.method.as_str()), Some("delve"));
        let banked = w.harvest_extractions(now_ms());
        assert_eq!(banked.len(), 1);
        assert_eq!((banked[0].player_id.as_str(), banked[0].chits), ("p1", 7));
        assert!(w.run_ended("p1"), "the run is over, and it was not a death");
    }

    /// Put `p1` inside a one-floor delve with `goals`, as its own copy.
    fn inside(goals: &str) -> (WorldActor, u64) {
        let (mut w, key) = descend();
        let src = format!(
            r#"
name = "goaltest"
biome = "forest"
delve = true
[legend]
g = "spawn W1"
[spawn.W1]
count = 1
[[floor]]
levels = [1, 40]
{goals}
grid = """
#######
#>.g.<#
#######
"""
"#
        );
        let def: &'static meld_dungeon_content::DungeonDef =
            Box::leak(Box::new(meld_dungeon_content::parse_and_validate(&src).expect("valid")));
        let mut d = DungeonInstance::new(key, def, 0, 0);
        d.enter("p1");
        w.dungeons.insert(key, d);
        w.location.insert("p1".into(), Location::InDungeon { key, floor: 0 });
        (w, key)
    }

    /// A floor with a stair down to a shop floor and its vendor (DG-33).
    fn above_a_shop() -> (WorldActor, u64) {
        let (mut w, key) = descend();
        let src = r#"
name = "shoptest"
biome = "forest"
delve = true
[legend]
A = "stair S1 down"
J = "stair S1 up"
V = "vendor V1"
[[floor]]
levels = [1, 10]
grid = """
#######
#>..A.#
#######
"""
[[floor]]
shop = true
grid = """
##############
#J.V........<#
##############
"""
"#;
        let def: &'static meld_dungeon_content::DungeonDef =
            Box::leak(Box::new(meld_dungeon_content::parse_and_validate(src).expect("valid")));
        let mut d = DungeonInstance::new(key, def, 0, 0);
        d.enter("p1");
        w.dungeons.insert(key, d);
        w.location.insert("p1".into(), Location::InDungeon { key, floor: 0 });
        (w, key)
    }

    fn step_east(w: &mut WorldActor, key: u64, floor: usize, x: usize, y: usize) -> Vec<Outgoing> {
        w.dungeons.get_mut(&key).unwrap().set_pos("p1", floor, Position::new(x as f64 - 0.02, y as f64 + 0.5));
        w.location.insert("p1".into(), Location::InDungeon { key, floor });
        let intent: wm::MoveIntent = serde_json::from_value(serde_json::json!({
            "move_dir": { "x": 1.0, "y": 0.0 },
            "input_seq": 1,
            "client_pos": { "x": 0.0, "y": 0.0 }
        }))
        .expect("move intent");
        w.dungeon_move("p1", &intent)
    }

    /// DG-36: beating a floor pays each standing hero a share of their next level, once,
    /// and reaching the shop below it rests nobody for free.
    #[test]
    fn beating_a_floor_pays_its_standing_heroes_once() {
        let (mut w, key) = above_a_shop();
        let r = w.run.run_mut("p1").expect("run");
        (r.hero_levels, r.hero_xp) = (vec![5; 4], vec![0; 4]);
        w.hero_hp.insert("p1".into(), vec![0, 1, 1, 1]);
        let out = step_east(&mut w, key, 0, 4, 1);
        assert_eq!(w.dungeon_of("p1"), Some((key, 1)), "down the stair");
        assert!(out.iter().any(|o| o.msg_type == wr::Party::TYPE), "the roster says so");
        assert_eq!(w.hero_hp["p1"], vec![0, 1, 1, 1], "a shop floor no longer rests for free");
        let share = w.balance.worldgen.delve_floor_clear_levels;
        let r = w.run.runs.iter().find(|r| r.player_id == "p1").expect("run");
        assert_eq!((r.hero_levels[0], r.hero_xp[0]), (5, 0), "the fallen earn nothing");
        let paid = |i: usize| xp_total(r.hero_levels[i], r.hero_xp[i], &w.balance) - xp_total(5, 0, &w.balance);
        let want = (meld_run::xp_to_next(5, &w.balance) as f64 * share).round() as i64;
        assert!((1..4).all(|i| paid(i) == want), "each standing hero gets {share} of a level");
        let before = r.hero_xp.clone();
        let _ = step_east(&mut w, key, 0, 4, 1);
        let r = w.run.runs.iter().find(|r| r.player_id == "p1").expect("run");
        assert_eq!(r.hero_xp, before, "a floor pays once");
    }

    fn xp_total(level: i32, xp: i64, b: &meld_balance::Balance) -> i64 {
        meld_run::xp_total_to_level(level, b) + xp
    }

    /// DG-36: an escape floor pays more the more of its clock was left.
    #[test]
    fn a_faster_escape_pays_more() {
        let pay_after = |secs_used: u64| -> i64 {
            let (mut w, key) = descend();
            let src = r#"
name = "escapetest"
biome = "forest"
delve = true
[legend]
A = "stair S1 down"
J = "stair S1 up"
[[floor]]
levels = [1, 10]
time_limit = 100
grid = """
#######
#>..A.#
#######
"""
[[floor]]
levels = [11, 20]
grid = """
#######
#J...<#
#######
"""
"#;
            let def: &'static meld_dungeon_content::DungeonDef =
                Box::leak(Box::new(meld_dungeon_content::parse_and_validate(src).expect("valid")));
            let mut d = DungeonInstance::new(key, def, 0, 0);
            d.enter("p1");
            w.dungeons.insert(key, d);
            w.location.insert("p1".into(), Location::InDungeon { key, floor: 0 });
            let r = w.run.run_mut("p1").expect("run");
            (r.hero_levels, r.hero_xp) = (vec![5; 4], vec![0; 4]);
            w.hero_hp.insert("p1".into(), vec![1; 4]);
            let per_sec = 1000 / w.balance.battle.tick_ms.max(1);
            let _ = w.dungeons.get_mut(&key).unwrap().tick_floor_clocks(0, w.balance.battle.tick_ms);
            w.tick_count = secs_used * per_sec;
            let _ = step_east(&mut w, key, 0, 4, 1);
            let r = w.run.runs.iter().find(|r| r.player_id == "p1").expect("run");
            xp_total(r.hero_levels[0], r.hero_xp[0], &w.balance)
        };
        let (fast, slow, last) = (pay_after(0), pay_after(50), pay_after(100));
        assert!(fast > slow && slow > last, "{fast} > {slow} > {last}");
        let b = meld_balance::Balance::load_default().expect("balance");
        let base = xp_total(5, 0, &b);
        let full = (fast - base) as f64;
        let floor = (last - base) as f64 / full;
        assert!((floor - b.worldgen.delve_floor_clear_escape_floor).abs() < 0.01, "made it on the bell: {floor}");
    }

    /// DG-36: the inn rests the party for chits, priced off the floor above.
    /// DG-35: on a level above a floor's last, the HUD shows the floor's goal and clock,
    /// which level this is, and one floor number for the whole floor.
    #[test]
    fn the_hud_names_a_floors_level_and_shows_its_goal() {
        let (mut w, key) = descend();
        let src = r#"
name = "levelstest"
biome = "forest"
delve = true
[legend]
A = "stair S1 down"
J = "stair S1 up"
B = "stair S2 down"
K = "stair S2 up"
[[floor]]
levels = [1, 10]
grid = """
#######
#>..A.#
#######
"""
[[floor]]
continues = true
levels = [1, 10]
time_limit = 60
grid = """
#######
#J..B.#
#######
"""
[[floor]]
levels = [11, 20]
grid = """
#######
#K...<#
#######
"""
"#;
        let def: &'static meld_dungeon_content::DungeonDef =
            Box::leak(Box::new(meld_dungeon_content::parse_and_validate(src).expect("valid")));
        let mut d = DungeonInstance::new(key, def, 0, 0);
        d.enter("p1");
        w.dungeons.insert(key, d);
        w.location.insert("p1".into(), Location::InDungeon { key, floor: 0 });
        let _ = w.dungeons.get_mut(&key).unwrap().tick_floor_clocks(10, 100);
        let goal = w.floor_goal_of("p1", 10, 100).expect("the floor's goal, a level above it");
        assert_eq!((goal.floor, goal.number, goal.level, goal.levels), (0, 1, 1, 2));
        assert_eq!(goal.time_limit_ms, Some(60_000));
        assert_eq!(goal.remaining_ms, Some(60_000), "the floor's clock has started");
        let _ = step_east(&mut w, key, 0, 4, 1);
        assert_eq!(w.dungeon_of("p1"), Some((key, 1)));
        let goal = w.floor_goal_of("p1", 20, 100).expect("a goal");
        assert_eq!((goal.floor, goal.number, goal.level, goal.levels), (1, 1, 2, 2));
        assert_eq!(goal.remaining_ms, Some(59_000), "the same clock");
        let scene = w.dungeon_scene_delta("p1").expect("a scene");
        let scene: ww::DungeonScene = serde_json::from_str(scene.payload.get()).expect("scene");
        assert_eq!((scene.number, scene.level, scene.levels), (1, 2, 2));
    }

    #[test]
    fn the_inn_rests_the_party_for_chits() {
        let (mut w, key) = above_a_shop();
        w.dungeons.get_mut(&key).unwrap().set_pos("p1", 1, meld_dungeon_run::cell_center(2, 1));
        w.location.insert("p1".into(), Location::InDungeon { key, floor: 1 });
        w.hero_hp.insert("p1".into(), vec![0, 1, 1, 1]);
        w.hero_afflictions.insert("p1".into(), vec![vec!["poison".into()], vec![], vec![], vec![]]);
        let price = (w.balance.worldgen.delve_inn_chits_per_level * 10.0).round() as i64;
        let rest = wr::Shop { entity_id: "dvendor-V1".into(), item_kind: Some(wr::INN_REST.into()), quantity: 1 };
        w.run.run_mut("p1").expect("run").chits = price - 1;
        let broke = w.dungeon_shop("p1", rest.clone(), 1);
        assert!(broke.iter().all(|o| o.msg_type != wr::Party::TYPE), "refused");
        assert_eq!(w.hero_hp["p1"], vec![0, 1, 1, 1], "no rest on credit");
        w.run.run_mut("p1").expect("run").chits = price + 5;
        let out = w.dungeon_shop("p1", rest, 2);
        assert!(out.iter().any(|o| o.msg_type == wr::Party::TYPE), "the roster says so");
        let full: Vec<i32> = w.party_views("p1").iter().map(|h| h.max_hp).collect();
        assert_eq!(w.hero_hp["p1"], full, "everyone full, the fallen raised");
        assert!(!w.hero_afflictions.contains_key("p1"));
        assert_eq!(w.run.run_mut("p1").unwrap().chits, 5);
        assert!(w.run.run_mut("p1").unwrap().backpack.iter().all(|i| i.item_kind != wr::INN_REST));
    }

    /// DG-33: the vendor sells for the chits carried this dive, dearer with depth.
    #[test]
    fn the_vendor_sells_for_chits_carried_this_dive() {
        let (mut w, key) = above_a_shop();
        w.dungeons.get_mut(&key).unwrap().set_pos("p1", 1, meld_dungeon_run::cell_center(2, 1));
        w.location.insert("p1".into(), Location::InDungeon { key, floor: 1 });
        w.run.run_mut("p1").expect("run").chits = 100;
        let ask = |kind: Option<&str>, quantity: i32| wr::Shop {
            entity_id: "dvendor-V1".into(),
            item_kind: kind.map(str::to_string),
            quantity,
        };
        let stock_of = |out: &[Outgoing]| -> wr::ShopStock {
            let o = out.iter().find(|o| o.msg_type == wr::ShopStock::TYPE).expect("the stock");
            serde_json::from_str(o.payload.get()).expect("a shop stock")
        };
        let stock = stock_of(&w.dungeon_shop("p1", ask(None, 1), 1));
        assert_eq!(stock.rows.len(), w.balance.worldgen.delve_shop_stock.len() + 1, "the inn and the stock");
        assert_eq!(stock.rows[0].item_kind, wr::INN_REST);
        let markup = 1.0 + w.balance.worldgen.delve_shop_markup_per_depth;
        let salve = stock.rows.iter().find(|r| r.item_kind == "bloom_salve").expect("salve");
        let town = w.balance.consumable.price("bloom_salve").unwrap();
        assert_eq!(salve.price, (town as f64 * markup).round() as i64);
        assert!(salve.price > town, "a floor down is dearer than town");

        let out = w.dungeon_shop("p1", ask(Some("bloom_salve"), 2), 2);
        let left = 100 - 2 * salve.price;
        assert_eq!(stock_of(&out).chits, left);
        assert_eq!(w.run.run_mut("p1").unwrap().chits, left);
        assert!(w.run.run_mut("p1").unwrap().backpack.iter().any(|i| i.item_kind == "bloom_salve" && i.quantity == 2));

        let broke = w.dungeon_shop("p1", ask(Some("bloom_salve"), 99), 3);
        assert!(broke.iter().all(|o| o.msg_type != wr::ShopStock::TYPE), "refused");
        assert_eq!(w.run.run_mut("p1").unwrap().chits, left, "nothing spent on a refusal");

        w.dungeons.get_mut(&key).unwrap().set_pos("p1", 1, meld_dungeon_run::cell_center(11, 1));
        let far = w.dungeon_shop("p1", ask(None, 1), 4);
        assert!(far.iter().all(|o| o.msg_type != wr::ShopStock::TYPE), "out of reach");
    }

    /// DG-13: a floor clock that reaches zero with the party still on the floor is a TPK,
    /// and every hero's fall is charged.
    #[test]
    fn running_out_of_time_is_a_tpk() {
        let (mut w, _) = inside("time_limit = 1");
        let ticks = 1000 / w.balance.battle.tick_ms.max(1);
        let mut effects = Vec::new();
        let out = w.tick_floor_goals(100, &mut effects);
        assert!(out.iter().any(|o| o.msg_type == ww::FloorGoal::TYPE), "the clock is shown");
        assert!(effects.is_empty() && !w.run_ended("p1"));
        let _ = w.tick_floor_goals(100 + ticks - 1, &mut effects);
        assert!(!w.run_ended("p1"), "one tick is left");
        let _ = w.tick_floor_goals(100 + ticks, &mut effects);
        assert!(w.run_ended("p1"), "time ran out with the party on the floor");
        assert!(w.hero_hp["p1"].iter().all(|h| *h == 0), "every hero fell");
        assert!(effects.iter().any(|e| matches!(e, WorldEffect::ReleaseFromRun(p) if p == "p1")));
    }

    /// DG-32: a survive floor sends its first wave as the party arrives, shows the hold
    /// counting down, and opens the way on when it runs out — without a TPK.
    #[test]
    fn holding_a_survive_floor_opens_its_way_on() {
        let (mut w, key) = inside("survive = 1");
        let ticks = 1000 / w.balance.battle.tick_ms.max(1);
        let mut effects = Vec::new();
        let out = w.tick_floor_goals(100, &mut effects);
        assert!(w.dungeons[&key].pack("W1").is_some_and(|b| b.summoned), "the first wave is sent");
        let shown = out.iter().find(|o| o.msg_type == ww::FloorGoal::TYPE).expect("the hold is shown");
        let shown: ww::FloorGoal = serde_json::from_str(shown.payload.get()).expect("a floor goal");
        assert_eq!(shown.survive_ms, Some(1000));
        assert!(!w.dungeons[&key].way_on_open("p1", 0));
        let _ = w.tick_floor_goals(100 + ticks, &mut effects);
        assert!(w.dungeons[&key].way_on_open("p1", 0), "held");
        assert!(!w.run_ended("p1") && effects.is_empty(), "a hold that runs out is not a TPK");
    }

    /// DG-36: a level goal opens once ONE hero reaches it, and until then names the hero
    /// nearest it.
    #[test]
    fn a_level_goal_opens_on_one_hero() {
        let (mut w, key) = inside("reach_level = 30");
        w.run.run_mut("p1").expect("run").hero_levels = vec![27, 28, 26, 28];
        let mut effects = Vec::new();
        let _ = w.tick_floor_goals(1, &mut effects);
        assert!(!w.dungeons[&key].way_on_open("p1", 0), "nobody is there yet");
        let goal = w.floor_goal_of("p1", 1, 100).expect("a goal");
        assert_eq!(goal.short.len(), 1, "only the hero nearest it");
        assert_eq!(goal.short[0].1, 2);
        w.run.run_mut("p1").expect("run").hero_levels[3] = 30;
        let _ = w.tick_floor_goals(2, &mut effects);
        assert!(w.dungeons[&key].way_on_open("p1", 0), "one hero at the level is enough");
        assert!(w.floor_goal_of("p1", 2, 100).expect("a goal").short.is_empty());
    }

    /// DG-13: the Underfold's boss floors keep their stair down shut until the boss falls.
    #[test]
    fn the_underfold_holds_each_boss_floor_until_its_boss_falls() {
        let (mut w, key) = descend();
        let def = w.dungeons[&key].def();
        let depths: Vec<usize> =
            (0..def.grids.len()).filter(|f| !def.grids[*f].shop && !def.grids[*f].continues).collect();
        let boss_depths: Vec<usize> =
            (0..depths.len()).filter(|d| def.floor_goals(def.last_level(depths[*d])).beat_boss).collect();
        assert_eq!(boss_depths, vec![1, 3, 5, 7, 9]);
        let floor = depths[1];
        let (x, y) = def.way_on(floor).next().expect("the floor has a way on");
        let bosses: Vec<String> = def.bosses_on(floor).cloned().collect();
        let d = w.dungeons.get_mut(&key).unwrap();
        d.set_pos("p1", floor, meld_dungeon_run::cell_center(x, y));
        assert!(d.stair_dest_for("p1").is_none(), "shut while the boss lives");
        for b in &bosses {
            d.activate(b);
        }
        assert!(d.stair_dest_for("p1").is_some(), "open once it is dead");
    }
}

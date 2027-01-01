//! DG-11 / AD-8: whole delve runs, played by a scripted party through the real `WorldActor`
//! on a clock the simulation keeps, so a run costs seconds instead of an hour.
//!
//! The draw, packs, fights, XP, loot, shops, floor clears and the Vault between runs are the
//! game's own code. What is modelled is the player: where they walk, when they stop to fight,
//! what they order and how long they take over it (`Player`).
//!
//! `SIM_PLAN=<plan.json> SIM_OUT=<runs.jsonl> cargo test --release -p meld-server --lib
//! delve_sim::plan -- --ignored --nocapture` plays every cell of a plan and writes one line
//! a run.

use meld_proto::abilities::{Tell, Told};
use super::*;
use meld_dungeon_content::DungeonDef;
use meld_dungeon_run::cell_center;
use meld_proto::{bosses, equipment};
use meld_proto::skills::{self, Target};
use meld_proto::tactics::{self, Act, Body, Choice, Field, Habits, Stance};
use meld_proto::trials::{self, Answer, Watch};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use meld_proto::keepers::Keeper;

const SHOPS_AT: [Keeper; 2] = [Keeper::Innkeeper, Keeper::Apothecary];

/// How far a player goes out of their way for a fight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Route {
    /// Straight for the way down: only what is in the way, or what the floor demands.
    Rush,
    /// Fights until the party is about the level of the floor, then leaves.
    #[default]
    Level,
    /// Fights everything on the floor once.
    Clear,
}

/// When a player takes a way home it did not have to take.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Leave {
    #[default]
    Never,
    /// Past a boss, when the party is in no state to go on.
    WhenHurt,
    /// Past the first boss, whatever state it is in.
    FirstExit,
    /// Past the first boss at this depth or deeper, whatever state it is in.
    From(usize),
}

/// What a player does about a boss's move (`meld_proto::trials`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Moves {
    Answers,
    /// Plays on through the first of each move it meets in a run, and answers the rest.
    #[default]
    Learns,
    /// Plays its kit at the boss as if nothing had been said.
    Ignores,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Gear {
    #[default]
    None,
    /// Six rolled epics a hero, of this tier.
    Tier(i32),
    /// The same, re-dressed on every floor at that floor's own tier.
    Best,
    /// What this many earlier runs left in the Vault, for each number given.
    AfterRuns(Vec<u32>),
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Player {
    route: Route,
    leave: Leave,
    /// Levels under the floor's hardest monster at which a `Level` player moves on.
    margin: i32,
    /// Ticks between one order and the next, for one person commanding every hero.
    pace: u64,
    /// Ticks spent on the tally after a fight, and on arriving at a floor.
    pause: u64,
    /// Minutes on one floor after which a player stops looking for fights it need not have.
    patience: u64,
    /// Whether support rows (a party Barrier, a haste) are used in the big fights.
    buffs: bool,
    moves: Moves,
    /// Whether it plays the turn bar: a creature about to act comes before the weakest foe, and
    /// each wind-up gets the answer it asks for (DG-67, DG-123).
    bar: bool,
    /// Ticks spent reading a boss's line before the next order, when it is going to be answered.
    reads: u64,
    /// Whether it plays by the rule of Ometus's floor, on foot and in its fights (DG-100).
    heeds: bool,
    /// Whether it lets a train go by before it crosses, and runs down a Winder that got away.
    rails: bool,
    /// Whether it has worked out Termina's machines: the Winder first, then the Boiler, and
    /// plain blows beside one that is nearly full.
    machines: bool,
    /// Whether it has worked out Nestiph's floor and what fights there.
    garden: bool,
    /// Whether it keeps off Slake's carpets, takes one chest from his table, and seats his guests.
    manners: bool,
    /// Whether it has worked out his staff: one blow each for the Waiter, a guard in the
    /// Chair, and the Guest sent off first.
    serves: bool,
    /// Orders as `mcp`'s `auto_battle` gives them, to check this against fights it played.
    harness: bool,
    /// The game's own auto-battle in this stance (TX-3), a beat between its orders. It never
    /// answers a boss's move, so `moves` means nothing to it.
    auto: Option<Stance>,
    /// Auto-battle that knows no more than to swing.
    swings: bool,
}

/// The game's auto-battle, left to it.
fn on_auto(stance: Stance) -> Player {
    Player { auto: Some(stance), pace: tactics::BEAT_MS / 100, moves: Moves::Ignores, ..Player::default() }
}

impl Default for Player {
    fn default() -> Self {
        Player { route: Route::Level, leave: Leave::Never, margin: 2, pace: 10, pause: 20, patience: 15, buffs: true, moves: Moves::Learns, bar: true, heeds: true, reads: 10, rails: true, machines: true, garden: true, manners: true, serves: true, harness: false, auto: None, swings: false }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Cell {
    name: String,
    delve: String,
    party: Vec<String>,
    /// The classes standing in the back row.
    back: Vec<String>,
    gear: Gear,
    player: Player,
    /// How the earlier runs of `Gear::AfterRuns` were played.
    earning: Option<Player>,
    runs: usize,
    /// `section.key` → the value to play it at instead.
    set: BTreeMap<String, String>,
    /// Levers in the delve's own file: `xp_percent@3`, `attack@9` (`attack_percent`),
    /// `health@2` (`health_percent`),
    /// `levels_lo@2`, `chests@1`, `spawn@4` (each group's count times this), each by depth,
    /// or `@*` for all. `boss_hp@rustfang`, `boss_attack@` and
    /// `boss_armor@` are by boss.
    content: BTreeMap<String, f64>,
    /// Every boss already dead, to see what the curve is without them.
    no_bosses: bool,
    /// The one boss met, on every boss floor.
    boss: Option<String>,
    /// The share of its HP the party starts with.
    hp: Option<f64>,
    /// Start here (`d4`, `d4:boss`) at `level`, and stop after `fights`.
    drop: Option<String>,
    level: Option<i32>,
    fights: Option<u32>,
    /// Stop on leaving this depth.
    stop_after: Option<usize>,
    /// Ometus has watched nothing but blows on his floor (DG-100).
    foreseen: bool,
    /// Bloom Salves in the bag to begin with.
    salves: i32,
    /// The account opens its slots on this run, so somebody comes for each (DG-107, DG-126).
    joins: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
struct Floor {
    depth: usize,
    goal: &'static str,
    /// Hero levels on arriving, and on leaving.
    arrived: Vec<i32>,
    left: Vec<i32>,
    /// The party's HP on arriving, as a share of its whole.
    hp_in: f64,
    hp_out: f64,
    fights: u32,
    secs: f64,
    fight_secs: f64,
    boss_secs: f64,
    /// Share of the party's HP the boss took, and hero turns spent on it.
    boss_cost: Option<f64>,
    /// How often Tansy had to stand the party up again (DG-180).
    rescues: u32,
    done: bool,
    /// What the player was told of it on beating it.
    sheet: Option<wr::FloorBeaten>,
}

#[derive(Clone, Debug, Default, Serialize)]
struct BossFight {
    boss: String,
    depth: usize,
    level: i32,
    lead: i32,
    hp_in: f64,
    hp_out: f64,
    fallen: usize,
    won: bool,
    secs: f64,
    opened: u32,
    answered: u32,
    missed: u32,
}

#[derive(Clone, Debug, Default, Serialize)]
struct Report {
    cell: String,
    n: usize,
    /// Earlier runs behind this one's Vault.
    after: u32,
    end: &'static str,
    /// What the party was facing when it ended, for a death.
    cause: String,
    depth: usize,
    floors: Vec<Floor>,
    chits: i64,
    /// Attack and defence worn, summed over the party.
    worn: (i32, i32),
    turns: u32,
    refused: u32,
    inn_rests: u32,
    traps_sprung: u32,
    /// What of the floor's own hurt it, and how often.
    hit_by: BTreeMap<String, u32>,
    /// Boss fights begun with a pack that a soft bed raised still up.
    in_bloom: u32,
    /// Bottles drunk in fights.
    drunk: u32,
    /// Share of the party's HP left after each fight, in order, with its seconds and turns.
    fights: Vec<(f64, f64, u32)>,
    /// What led each pack, its bodies, the share of the party's HP it took off them, and turns.
    packs: Vec<(String, usize, f64, u32)>,
    /// Who joined, on what depth, and whether it was in the middle of a fight.
    joined: Vec<(String, usize, bool)>,
    /// Packs that joined a fight already going.
    piled: usize,
    bosses: Vec<BossFight>,
}

const PID: &str = "00000000-0000-7000-8000-000000000001";

fn raw(payload: serde_json::Value) -> RawEnvelope {
    RawEnvelope { msg_type: String::new(), seq: 0, ts: 0, payload }
}

/// `EMBEDDED_DEFAULT` with each `section.key` of `set` replaced.
fn balance_with(set: &BTreeMap<String, String>) -> Balance {
    let mut section = String::new();
    let mut left: Vec<&String> = set.keys().collect();
    let text: Vec<String> = Balance::EMBEDDED_DEFAULT
        .lines()
        .map(|line| {
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.split(']').next()) {
                section = name.to_string();
            }
            let key = line.split('=').next().unwrap_or("").trim();
            let path = format!("{section}.{key}");
            match set.get(&path) {
                Some(v) if line.contains('=') => {
                    left.retain(|k| **k != path);
                    format!("{key} = {v}")
                }
                _ => line.to_string(),
            }
        })
        .collect();
    assert!(left.is_empty(), "balance has no {left:?}");
    Balance::from_toml_str(&text.join("\n")).expect("balance")
}

fn depth_of(def: &DungeonDef, grid: usize) -> usize {
    def.grids[..=grid].iter().filter(|g| !g.shop && !g.continues).count()
}

fn with_content(def: &DungeonDef, levers: &BTreeMap<String, f64>) -> DungeonDef {
    let mut def = def.clone();
    for (lever, by) in levers {
        let (what, at) = lever.split_once('@').expect("lever@depth");
        if what == "boss_hp" {
            def.boss_hp_percent.insert(at.to_string(), *by as u32);
            for o in def.objects.values_mut() {
                if let ObjectKind::Boss { sprite, hp_percent, .. } = o {
                    if sprite == at {
                        *hp_percent = Some(*by as u32);
                    }
                }
            }
            continue;
        }
        if what == "boss_attack" || what == "boss_armor" {
            for o in def.objects.values_mut() {
                if let ObjectKind::Boss { sprite, attack_percent, armor_percent, .. } = o {
                    if sprite == at {
                        *(if what == "boss_attack" { attack_percent } else { armor_percent }) = Some(*by as u32);
                    }
                }
            }
            continue;
        }
        let grids: Vec<usize> = (0..def.grids.len())
            .filter(|&g| !def.grids[g].shop && (at == "*" || depth_of(&def, g).to_string() == at))
            .collect();
        assert!(!grids.is_empty(), "{lever} names no floor");
        for g in grids {
            match what {
                "xp_percent" => def.grids[g].xp_percent = Some(*by as u32),
                "xp_mult" => {
                    let was = f64::from(def.grids[g].xp_percent.unwrap_or(100));
                    def.grids[g].xp_percent = Some((was * by).round() as u32);
                }
                "attack" => def.grids[g].attack_percent = Some(*by as u32),
                "health" => def.grids[g].health_percent = Some(*by as u32),
                "crowd" => def.grids[g].crowd = Some(*by as usize),
                "joiners" => def.grids[g].joiners_percent = Some(*by as u32),
                "levels_lo" => def.grids[g].levels = def.grids[g].levels.map(|[_, hi]| [*by as u32, hi]),
                "levels_hi" => def.grids[g].levels = def.grids[g].levels.map(|[lo, _]| [lo, *by as u32]),
                "levels_add" => {
                    let up = |l: u32| (f64::from(l) + by).max(1.0) as u32;
                    def.grids[g].levels = def.grids[g].levels.map(|[lo, hi]| [up(lo), up(hi)]);
                }
                "chests" => def.grids[g].chests = Some(*by as usize),
                "spawn" => {
                    let ids: Vec<String> =
                        def.placements.iter().filter(|p| p.floor == g).map(|p| p.id.clone()).collect();
                    for id in ids {
                        if let Some(ObjectKind::Spawn { count, .. }) = def.objects.get_mut(&id) {
                            *count = (f64::from(*count) * by).round().max(1.0) as _;
                        }
                    }
                }
                other => panic!("no content lever {other}"),
            }
        }
    }
    def
}

type CellAt = (usize, usize);

/// What a foe is, without the word an elite wears before its name.
fn kind_of(c: &Combatant) -> Option<&str> {
    c.monster_kind.as_deref()?.rsplit(' ').next()
}

struct Sim<'a> {
    /// The unlocks of the account this is, as far as its party goes.
    owned: Vec<String>,
    w: WorldActor,
    cell: &'a Cell,
    player: &'a Player,
    classes: Vec<CharacterClass>,
    now: u64,
    tick_ms: u64,
    report: Report,
    next_order: u64,
    last_order: Vec<u64>,
    turns_taken: Vec<u32>,
    action: u64,
    /// Packs beaten once already, so a respawn is not hunted again.
    beaten: HashSet<String>,
    beating: HashSet<String>,
    shopped: HashSet<String>,
    /// Traps it knows of and walks round: (floor, cell).
    signs: HashSet<(usize, CellAt)>,
    looted: usize,
    floor_since: u64,
    path: Vec<CellAt>,
    stuck: u32,
    last_pos: (f64, f64),
    dressed_at: i32,
    leaving: bool,
    /// The fight in progress: the tick it began, the party's HP then, and whether a boss.
    fighting: Option<(u64, f64, bool, u32)>,
    /// Who leads the pack in the fight, how many came, and the HP it has taken so far.
    facing: (String, usize, i32),
    moves_met: HashSet<(&'static str, Watch)>,
    /// The boss's move now open, and whether this player answers it.
    move_now: Option<((&'static str, Watch), bool)>,
    /// Who each creature's last wind-up was for.
    wound_up_for: HashMap<String, String>,
    goal_now: &'static str,
    /// Which twin of a pair it is on its way to, and how long it has stood on it.
    twin: (usize, u64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Aim {
    Twin,
    Vendor,
    Chest,
    Pack,
    Boss,
    Down,
    Home,
    Look,
    /// A set of points lying the wrong way.
    Points,
    Winder,
    Rabbit,
    /// A dish, or the guest it is for.
    Errand,
    /// Ground no train or plate reaches, to wait on.
    Clear,
    Bed,
    Softbed,
}

impl<'a> Sim<'a> {
    fn new(
        balance: &Arc<Balance>,
        arena: &Arena,
        cell: &'a Cell,
        player: &'a Player,
        (gear, carried): (Vec<GearBonus>, Vec<(String, i32)>),
        seed: u64,
        tx: mpsc::UnboundedSender<DbWrite>,
    ) -> Self {
        let classes: Vec<CharacterClass> =
            cell.party.iter().map(|k| equipment::class_from_key(k).unwrap_or_else(|| panic!("no class {k}"))).collect();
        let mut arena = arena.clone();
        arena.seed = seed;
        let now = 1_700_000_000_000 + seed % 1_000_000_007;
        TEST_CLOCK.set(Some(now));
        TEST_SERIAL.set(Some(seed));
        let mut w = super::shifting_lands_tests::world_on(balance.clone(), arena, tx);
        w.run.add_party(vec![(PID.into(), "sim".into(), classes[0], format!("r{seed}"))]);
        w.arena.add_avatar(PID.into(), balance.world.avatar_speed_tiles_per_sec);
        w.party_classes.insert(PID.into(), classes.clone());
        let owned: Vec<String> = meld_proto::unlocks::JOINERS.iter().take(classes.len() - 1).map(|j| j.slot.to_string()).collect();
        if cell.joins {
            w.seats.insert(PID.into(), joiners::Seats::of(Some(&owned), &[], None));
        }
        let level = cell.level.unwrap_or(1);
        let whole = meld_run::starting_hp(&classes, level, balance);
        let hp = whole.iter().map(|h| (f64::from(*h) * cell.hp.unwrap_or(1.0)).round() as i32).collect();
        w.hero_hp.insert(PID.into(), hp);
        w.hero_rows.insert(PID.into(), cell.party.iter().map(|c| cell.back.contains(c)).collect());
        w.gear_bonuses.insert(PID.into(), gear);
        let r = w.run.run_mut(PID).expect("run");
        r.pouches = vec![Vec::new(); classes.len()];
        r.run_level = level;
        r.start_level = level;
        r.hero_levels = vec![level; classes.len()];
        r.hero_xp = vec![0; classes.len()];
        for (kind, quantity) in carried {
            r.backpack.push(ItemStack {
                item_id: super::new_id(),
                item_kind: kind,
                quantity,
                insurance: None,
            });
        }
        w.start_in_delve(&[PID.to_string()], &cell.delve);
        let (key, _) = w.dungeon_of(PID).expect("inside");
        if !cell.content.is_empty() || cell.boss.is_some() {
            let was = &w.dungeons[&key];
            let own = meld_dungeon_content::by_name(&cell.delve).expect("a delve");
            let floors = depth_of(own, own.grids.len() - 1);
            let deep = |lever: &str| {
                let at = lever.split_once('@').expect("lever@depth").1;
                at.parse::<usize>().map_or(bosses::MAJOR.contains(&at), |d| d > floors)
            };
            let (under, over) = cell.content.iter().map(|(k, v)| (k.clone(), *v)).partition(|(k, _)| deep(k));
            let mut def = with_content(own, &over);
            if !BTreeMap::is_empty(&under) {
                def = with_content(&drawn_floors(balance, &def, was.descent_seed), &under);
                def.drawn = false;
            }
            if let Some(only) = &cell.boss {
                def.boss_tiers.clear();
                for o in def.objects.values_mut() {
                    if let ObjectKind::Boss { sprite, .. } = o {
                        *sprite = only.clone();
                    }
                }
            }
            let mut fresh = instantiate_dungeon(balance, &def, key, was.descent_seed, was.effective_distance(0));
            fresh.enter(PID);
            w.dungeons.insert(key, fresh);
        }
        if cell.foreseen {
            w.dungeons.get_mut(&key).and_then(|d| d.echoes_mut()).expect("his floor").watched([9, 0, 0], false);
        }
        if let Some(at) = &cell.drop {
            w.drop_to_floor(&[PID.to_string()], at);
            if at.ends_with(":boss") {
                let floor = w.dungeon_of(PID).expect("inside").1;
                let d = w.dungeons.get_mut(&key).expect("a delve");
                let packs: Vec<String> = here_packs(d.def(), floor).map(String::from).collect();
                for p in packs {
                    d.activate(&p);
                }
            }
        }
        if cell.no_bosses {
            let d = w.dungeons.get_mut(&key).expect("a delve");
            let bosses: Vec<String> = (0..d.def().grids.len()).flat_map(|f| d.def().bosses_on(f).cloned()).collect();
            for b in bosses {
                d.activate(&b);
            }
        }
        let heroes = classes.len();
        Sim {
            w,
            cell,
            player,
            classes,
            now,
            tick_ms: balance.battle.tick_ms.max(1),
            report: Report { cell: cell.name.clone(), ..Report::default() },
            next_order: 0,
            last_order: vec![0; heroes],
            turns_taken: vec![0; heroes],
            action: 0,
            beaten: HashSet::new(),
            beating: HashSet::new(),
            shopped: HashSet::new(),
            signs: HashSet::new(),
            looted: 0,
            floor_since: 0,
            path: Vec::new(),
            stuck: 0,
            last_pos: (0.0, 0.0),
            dressed_at: 0,
            leaving: false,
            fighting: None,
            facing: Default::default(),
            moves_met: HashSet::new(),
            move_now: None,
            wound_up_for: HashMap::new(),
            goal_now: "",
            twin: (0, 0),
            owned,
        }
    }

    fn run_ref(&self) -> &meld_run::PlayerRun {
        self.w.run.runs.iter().find(|r| r.player_id == PID).expect("run")
    }

    fn dungeon(&self) -> Option<(&DungeonInstance, usize)> {
        let (key, floor) = self.w.dungeon_of(PID)?;
        Some((self.w.dungeons.get(&key)?, floor))
    }

    /// Empty once the run is over: a wipe takes the run with it.
    fn levels(&self) -> Vec<i32> {
        let Some(r) = self.w.run.runs.iter().find(|r| r.player_id == PID) else { return Vec::new() };
        (0..self.classes.len()).map(|i| r.hero_level(i)).collect()
    }

    /// `(hp, whole)` of each hero, as the party screen reads them.
    fn health(&self) -> Vec<(i32, i32)> {
        self.w.party_views(PID).iter().map(|h| (h.hp, h.max_hp)).collect()
    }

    fn hp_share(&self) -> f64 {
        let h = self.health();
        let (hp, whole) = h.iter().fold((0, 0), |(a, b), (x, y)| (a + x, b + y));
        f64::from(hp) / f64::from(whole.max(1))
    }

    fn holds(&self, kind: &str) -> i32 {
        let r = self.run_ref();
        r.backpack.iter().chain(r.pouches.iter().flatten()).filter(|i| i.item_kind == kind).map(|i| i.quantity).sum()
    }

    /// One server tick of everything a delve runs on.
    fn tick(&mut self) {
        self.now += self.tick_ms;
        TEST_CLOCK.set(Some(self.now));
        self.w.tick_count += 1;
        let t = self.w.tick_count;
        for d in self.w.dungeons.values_mut() {
            d.tick_timers(t);
        }
        let mut effects = Vec::new();
        self.w.tick_floor_goals(t, &mut effects);
        let told = self.w.step_echoes(t);
        let sprung = told.iter().filter(|o| o.msg_type == wr::TrapSprung::TYPE);
        for kind in sprung.filter_map(|o| serde_json::from_str::<wr::TrapSprung>(o.payload.get()).ok()).map(|t| t.kind) {
            self.report.traps_sprung += 1;
            *self.report.hit_by.entry(kind).or_default() += 1;
            if self.w.battles.is_empty() && self.w.location.contains_key(PID) {
                self.tend_to(0.7);
            }
        }
        self.w.step_delve_packs(t, self.tick_ms as f64 / 1000.0);
        let run_over = self.w.step_railway(t, self.tick_ms as f64 / 1000.0);
        let had = |s: &Self| s.dungeon().and_then(|(d, _)| d.cradle()).is_some_and(|c| c.has_spores(PID));
        let before = had(self);
        self.w.step_cradle(t);
        self.report.traps_sprung += u32::from(!before && had(self));
        let rolled = self.w.step_banquet(t);
        self.w.step_rabbits(t, self.tick_ms as f64 / 1000.0);
        self.report.traps_sprung += run_over.iter().chain(&rolled).filter(|o| o.msg_type == wr::TrapSprung::TYPE).count() as u32;
        if self.w.battles.is_empty() {
            self.w.reveal_delves();
            self.w.apply_overworld_regen(self.tick_ms as f64 / 1000.0);
            if t.is_multiple_of(10) {
                self.w.respawn_delve_packs(self.now);
            }
        }
        let due: Vec<(String, Vec<BattleEvent>)> =
            self.w.battles.iter_mut().map(|b| (b.battle_id.clone(), b.battle.tick())).collect();
        for (id, events) in due {
            if !events.is_empty() {
                for e in &events {
                    match e {
                        BattleEvent::Resolved(r) => {
                            let helped = r.effects.iter().any(|e| e.status.as_deref() == Some(meld_proto::statuses::RESCUED));
                            if let Some(f) = self.report.floors.last_mut().filter(|_| helped) {
                                f.rescues += 1;
                            }
                            self.count_moves(r.effects.iter().filter_map(|e| e.status.as_deref()));
                        }
                        BattleEvent::TelegraphStarted { combatant_id, target_id, .. } => {
                            match target_id {
                                Some(t) => self.wound_up_for.insert(combatant_id.clone(), t.clone()),
                                None => self.wound_up_for.remove(combatant_id),
                            };
                        }
                        _ => {}
                    }
                }
                self.w.emit_battle_events(&id, events);
            }
        }
        self.w.pending_effects.clear();
        self.welcome();
    }

    /// The levels that open a seat are the account's to notice, so they are noticed here.
    fn welcome(&mut self) {
        use meld_proto::unlocks::{granted_by, Milestone};
        if !self.cell.joins {
            return;
        }
        let best = self.levels().into_iter().max().unwrap_or(0);
        let reached = Milestone::HeroesReached { heroes: 1, level: best };
        while let Some(u) = granted_by(reached, &self.owned).first() {
            self.owned.push(u.key.to_string());
            self.w.fill_seat(PID, u.key);
        }
        self.w.reading_results.remove(PID);
        let came: Vec<WorldEffect> = self.w.seat_company().into_iter().chain(self.w.step_meetings()).collect();
        for e in came {
            if let WorldEffect::HeroJoined { opens, class, .. } = e {
                let depth = self.report.floors.last().map_or(0, |f| f.depth);
                self.report.joined.push((meld_run::class_key(class).to_string(), depth, !self.w.battles.is_empty()));
                self.owned.push(opens.to_string());
                self.classes = self.w.party_classes[PID].clone();
                self.last_order.resize(self.classes.len(), 0);
                self.turns_taken.resize(self.classes.len(), 0);
            }
        }
    }

    fn count_moves<'s>(&mut self, said: impl Iterator<Item = &'s str>) {
        let Some(f) = self.report.bosses.last_mut() else { return };
        for status in said {
            match status {
                "trial_answered" => f.answered += 1,
                "trial_missed" => f.missed += 1,
                _ => {}
            }
        }
    }

    fn watch_moves(&mut self) {
        let open = self.w.battles.first().and_then(|b| b.battle.open_trial()).map(|t| (t.boss, t.watch));
        if open == self.move_now.map(|m| m.0) {
            return;
        }
        self.move_now = open.map(|m| {
            let known = !self.moves_met.insert(m);
            let answers = match self.player.moves {
                Moves::Answers => true,
                Moves::Learns => known,
                Moves::Ignores => false,
            };
            if answers {
                self.next_order = self.next_order.max(self.w.tick_count + self.player.reads);
            }
            if let Some(f) = self.report.bosses.last_mut() {
                f.opened += 1;
            }
            (m, answers)
        });
    }

    fn fight_step(&mut self) {
        if self.fighting.is_none() {
            let boss = self.w.battles[0].dungeon.as_ref().is_some_and(|d| d.boss.is_some());
            self.fighting = Some((self.w.tick_count, self.hp_share(), boss, self.report.turns));
            if boss {
                self.note_boss();
            }
            self.path.clear();
            let foes = self.w.battles[0].battle.wire_combatants().1;
            let elite = |f: &&Combatant| f.statuses.iter().any(|s| s == "enc:elite");
            let led = foes.iter().find(elite).unwrap_or(&foes[0]);
            self.facing = (led.monster_kind.clone().unwrap_or_default(), foes.len(), 0);
        }
        let hp = |s: &Self| s.w.battles.first().map(|b| b.battle.wire_combatants().0.iter().map(|c| c.hp.max(0)).collect::<Vec<_>>());
        let before = hp(self);
        self.tick();
        self.watch_moves();
        self.command();
        if let (Some(was), Some(is)) = (before, hp(self)) {
            self.facing.2 += was.iter().zip(&is).map(|(a, b)| (a - b).max(0)).sum::<i32>();
        }
        if self.w.battles.is_empty() {
            self.after_fight();
        }
    }

    fn note_boss(&mut self) {
        let slot = &self.w.battles[0];
        let cleared = slot.dungeon.as_ref().map(|d| d.cleared[0].clone()).unwrap_or_default();
        let (_, foes) = slot.battle.wire_combatants();
        let boss = match self.dungeon().and_then(|(d, _)| d.def().objects.get(&cleared)) {
            Some(ObjectKind::Boss { sprite, .. }) => sprite.clone(),
            _ => cleared,
        };
        let fight = BossFight {
            boss,
            depth: self.report.floors.last().map_or(0, |f| f.depth),
            level: foes.first().map_or(0, |f| f.level),
            lead: self.levels().into_iter().max().unwrap_or(0),
            hp_in: self.hp_share(),
            ..BossFight::default()
        };
        let bloom = |f: &Combatant| f.statuses.iter().any(|s| s == meld_proto::statuses::IN_BLOOM);
        self.report.in_bloom += u32::from(foes.iter().any(bloom));
        self.report.bosses.push(fight);
    }

    fn after_fight(&mut self) {
        let (since, hp_then, boss, turns_then) = self.fighting.take().expect("a fight");
        let secs = (self.w.tick_count - since) as f64 * self.tick_ms as f64 / 1000.0;
        // The last boss's fall takes the winners straight home.
        let alive = self.w.location.contains_key(PID) || self.w.extraction.contains_key(PID);
        let hp = if alive { self.hp_share() } else { 0.0 };
        self.report.fights.push((hp, secs, self.report.turns - turns_then));
        self.move_now = None;
        if !boss {
            let whole: i32 = self.health().iter().map(|h| h.1).sum();
            let (led, bodies, took) = std::mem::take(&mut self.facing);
            self.report.packs.push((led, bodies, f64::from(took) / f64::from(whole.max(1)), self.report.turns - turns_then));
        }
        if boss {
            let fallen = if alive { self.health().iter().filter(|(hp, _)| *hp <= 0).count() } else { self.classes.len() };
            if let Some(f) = self.report.bosses.last_mut() {
                (f.won, f.hp_out, f.secs, f.fallen) = (alive, hp, secs, fallen);
            }
        }
        if let Some(f) = self.report.floors.last_mut() {
            f.fights += 1;
            f.fight_secs += secs;
            if boss {
                f.boss_secs += secs;
                f.boss_cost = Some(hp_then - hp);
            }
        }
        if !alive {
            self.report.cause = if boss { "boss".into() } else { "pack".into() };
            return;
        }
        self.next_order = 0;
        for _ in 0..self.player.pause {
            self.tick();
            if !self.w.battles.is_empty() {
                return;
            }
        }
        self.tend();
    }

    /// Orders for whichever heroes are waiting, no faster than a person gives them.
    fn command(&mut self) {
        loop {
            self.watch_moves();
            let t = self.w.tick_count;
            if t < self.next_order {
                return;
            }
            let Some(b) = self.w.battles.first() else { return };
            let mine_ids = b.player_combatants.get(PID).cloned().unwrap_or_default();
            let mut waiting: Vec<usize> =
                (0..mine_ids.len()).filter(|i| b.battle.awaiting_turn(&mine_ids[*i])).collect();
            let (allies, foes) = b.battle.wire_combatants();
            let mine: Vec<Combatant> =
                mine_ids.iter().filter_map(|id| allies.iter().find(|c| &c.combatant_id == id).cloned()).collect();
            let wears = |i: usize, token: &str| mine[i].statuses.iter().any(|s| s == token);
            let asks = |i: usize| foes.iter().find_map(|f| trials::answer(&f.statuses, &mine[i].statuses));
            let answers = self.move_now.is_some_and(|m| m.1);
            // A hero already in the guard it is asked for can wait.
            let stands = |i: usize| asks(i) == Some(Answer::Defend) && wears(i, trials::GUARD_TOKEN);
            waiting.sort_by_key(|i| {
                let urgent = !stands(*i) && (wears(*i, trials::MARK_TOKEN) || wears(*i, trials::TIED_TOKEN));
                (answers && stands(*i), answers && !urgent, self.last_order[*i])
            });
            let Some(&slot) = waiting.first() else { return };
            let asked = asks(slot);
            let heard = match (asked, self.player.moves) {
                (None, _) => Heard::Nothing,
                (Some(a), _) if answers => Heard::Asked(a),
                _ => Heard::Ignored,
            };
            let battle_id = b.battle_id.clone();
            let boss = self.fighting.is_some_and(|f| f.2);
            let secs = self.fighting.map_or(0, |f| (t - f.0) * self.tick_ms / 1000);
            let pouch: Vec<String> = self
                .run_ref()
                .pouches
                .get(slot)
                .map(|p| p.iter().filter(|i| i.quantity > 0).map(|i| i.item_kind.clone()).collect())
                .unwrap_or_default();
            let hero = Hero {
                me: &mine[slot],
                class: meld_run::class_key(self.classes[slot]),
                level: self.run_ref().hero_level(slot),
                pouch: &pouch,
                turn: self.turns_taken[slot],
                buffs: self.player.buffs,
                foes: &foes,
                cut_off_from: if self.player.bar { self.w.balance.battle.cut_off_from } else { f64::INFINITY },
                heeds: self.player.heeds,
                machines: self.player.machines,
                garden: self.player.garden,
                serves: self.player.serves,
                braces: self.player.bar
                    && foes.iter().any(|f| {
                        f.hp > 0
                            && wound_up(f) == Some(Tell::Jaws)
                            && self.wound_up_for.get(&f.combatant_id).is_none_or(|t| *t == mine[slot].combatant_id)
                    }),
            };
            let order = if let Some(stance) = self.player.auto {
                let bodies = mine.iter().map(|c| (c, true)).chain(foes.iter().map(|c| (c, false)));
                let field = Field::new(bodies.map(|(c, hero)| Body::of(c.clone(), hero)));
                let habits = if self.player.swings { Habits::default() } else { tactics::habits(hero.class, stance) };
                let held: Vec<(String, i32)> = pouch.iter().map(|k| (k.clone(), 1)).collect();
                let cost = |k: &str| meld_run::ability_effects::adrenaline_cost(k, &self.w.balance).unwrap_or(0);
                as_orders(field.order(&mine_ids[slot], &held, cost, &habits))
            } else if self.player.harness {
                harness_answers(&hero, heard, harness(&hero, &mine, &foes), &mine, &foes)
            } else {
                choose(&hero, &mine, &foes, boss, secs, heard)
            };
            self.report.drunk += u32::from(order.0 == BattleActionKind::Item);
            // One a song has just taken is refused, and the song spends its turn.
            let taken = asks(slot).is_some() && foes.iter().any(|f| trials::open_on(&f.statuses).is_some_and(Watch::takes_a_hero))
                && wears(slot, trials::MARK_TOKEN);
            if !self.submit(&battle_id, &mine_ids[slot], order) && !taken {
                self.report.refused += 1;
                self.submit(&battle_id, &mine_ids[slot], (BattleActionKind::Defend, None, None, None));
            }
            self.report.turns += 1;
            self.turns_taken[slot] += 1;
            self.last_order[slot] = t;
            self.next_order = t + self.player.pace;
        }
    }

    fn submit(&mut self, battle: &str, actor: &str, (action, skill, item, target): Orders) -> bool {
        self.action += 1;
        let payload = serde_json::json!({
            "battle_id": battle,
            "action_id": format!("a{}", self.action),
            "action": action,
            "actor_combatant_id": actor,
            "skill_kind": skill,
            "item_id": item,
            "target_ids": target.map(|t| vec![t]),
        });
        let (said, _) = self.w.handle_submit(PID, raw(payload));
        for m in said.iter().filter(|m| m.payload.get().contains("\"trial_")) {
            let said: serde_json::Value = serde_json::from_str(m.payload.get()).expect("json");
            let effects = said["effects"].as_array().cloned().unwrap_or_default();
            self.count_moves(effects.iter().filter_map(|e| e["status"].as_str()));
        }
        said.iter().all(|m| m.msg_type != ws::Error::TYPE)
    }

    /// Between fights: raise, mend, share out the potions and wear what was found.
    fn tend(&mut self) {
        self.tend_to(0.5);
    }

    fn tend_to(&mut self, line: f64) {
        for slot in 0..self.classes.len() {
            for _ in 0..4 {
                let (hp, whole) = self.health()[slot];
                let kinds: &[&str] = if hp <= 0 {
                    &["waking_salt", "quintessence"]
                } else if f64::from(hp) < line * f64::from(whole) {
                    &["bloom_salve", "mending_draught", "elixir"]
                } else {
                    break;
                };
                let used = kinds.iter().any(|k| {
                    let before = self.holds(k);
                    if before == 0 {
                        return false;
                    }
                    let r = self.w.run.run_mut(PID).expect("run");
                    let balance = self.w.balance.clone();
                    for other in 0..r.pouches.len() {
                        if other != slot && r.pouch_qty(other, k) > 0 {
                            let _ = r.move_item(other, k, 1, false, &balance);
                            break;
                        }
                    }
                    self.w.handle_use_item(PID, raw(serde_json::json!({"item_kind": k, "hero_slot": slot})));
                    self.holds(k) < before
                });
                if !used {
                    break;
                }
            }
        }
        let balance = self.w.balance.clone();
        let heroes = self.classes.len();
        let r = self.w.run.run_mut(PID).expect("run");
        for (kind, each) in [("bloom_salve", 2), ("mending_draught", 1), ("elixir", 1), ("waking_salt", 1), ("clarity_draught", 1)] {
            for slot in (0..heroes).rev() {
                let short = each - r.pouch_qty(slot, kind);
                let spare: i32 = r.backpack.iter().filter(|i| i.item_kind == kind).map(|i| i.quantity).sum();
                if short > 0 && spare > 0 {
                    let _ = r.move_item(slot, kind, short.min(spare), true, &balance);
                }
            }
        }
        let found = r.looted_gear.len();
        if found != self.looted {
            self.looted = found;
            for slot in 0..heroes {
                self.w.handle_equip_loot_best(PID, raw(serde_json::json!({"hero_slot": slot})));
            }
        }
        // `move_item` draws a split stack's id at random, and what a flight spills goes by id.
        let r = self.w.run.run_mut(PID).expect("run");
        for stack in r.backpack.iter_mut().chain(r.pouches.iter_mut().flatten()) {
            stack.item_id = super::new_id();
        }
    }

    fn shop(&mut self, vendor: &str, keeper: Keeper) {
        self.shopped.insert(vendor.to_string());
        let buy = |s: &mut Self, item: &str| {
            let had = s.run_ref().chits;
            let req = wr::Shop { entity_id: format!("dvendor-{vendor}"), item_kind: Some(item.into()), quantity: 1 };
            s.w.dungeon_shop(PID, req, 0);
            s.run_ref().chits < had
        };
        if keeper == Keeper::Innkeeper {
            let fallen: Vec<usize> = (0..self.classes.len()).filter(|i| self.health()[*i].0 <= 0).collect();
            for hero in fallen {
                buy(self, &format!("raise:{hero}"));
            }
        }
        let hurt = self.health().iter().any(|(hp, whole)| f64::from(*hp) < 0.8 * f64::from(*whole));
        if keeper == Keeper::Innkeeper && hurt && buy(self, wr::INN_REST) {
            self.report.inn_rests += 1;
        }
        let potions = if keeper == Keeper::Apothecary { usize::MAX } else { 0 };
        for (item, want) in [("waking_salt", 2), ("bloom_salve", 2 * self.classes.len() as i32), ("clarity_draught", 2)].into_iter().take(potions) {
            while self.holds(item) < want && buy(self, item) {}
        }
        self.tend();
    }

    fn arrive(&mut self, floor: usize) {
        let (depth, shop, continues, goal, tier) = {
            let (d, _) = self.dungeon().expect("inside");
            let def = d.def();
            let last = def.last_level(floor);
            let g = def.floor_goals(last);
            let goal = match () {
                _ if def.grids[floor].shop => "shop",
                _ if g.time_limit.is_some() => "escape",
                _ if g.survive.is_some() => "hold",
                _ if g.reach_level.is_some() => "level",
                _ if g.hunt_elites => "hunt",
                _ if g.beat_boss => "boss",
                _ => "none",
            };
            let tier = (d.effective_distance(floor) / 100).max(1) as i32;
            (depth_of(def, floor), def.grids[floor].shop, def.grids[floor].continues, goal, tier)
        };
        self.path.clear();
        self.goal_now = goal;
        if self.cell.gear == Gear::Best && !shop && tier != self.dressed_at {
            self.dressed_at = tier;
            let bare = vec![GearBonus::default(); self.classes.len()];
            let on = dress_for_dev(&self.w.balance, &self.classes, bare, Some(tier));
            self.w.gear_bonuses.insert(PID.into(), on);
        }
        if shop || continues || self.report.floors.last().is_some_and(|f| f.depth >= depth) {
            return;
        }
        self.floor_since = self.w.tick_count;
        self.report.floors.push(Floor {
            depth,
            goal,
            arrived: self.levels(),
            hp_in: self.hp_share(),
            ..Floor::default()
        });
    }

    fn close_floor(&mut self, done: bool) {
        let secs = (self.w.tick_count - self.floor_since) as f64 * self.tick_ms as f64 / 1000.0;
        let (left, hp) = (self.levels(), if done { self.hp_share() } else { 0.0 });
        if let Some(f) = self.report.floors.last_mut().filter(|f| !f.done) {
            f.secs = secs;
            f.left = left;
            f.hp_out = hp;
            f.done = done;
        }
    }

    /// What this player walks toward now, best first.
    fn wants(&self) -> Vec<(Aim, Vec<CellAt>)> {
        let Some((d, floor)) = self.dungeon() else { return Vec::new() };
        let def = d.def();
        let o = d.occupant(PID).expect("inside");
        let grid = &def.grids[floor];
        let last = def.last_level(floor);
        let goals = def.floor_goals(last);
        let seen = |x: usize, y: usize| d.explored(floor, x, y);
        let here = |want: fn(&ObjectKind) -> bool| {
            def.placements
                .iter()
                .filter(move |p| p.floor == floor && def.objects.get(&p.id).is_some_and(want))
                .filter(|p| seen(p.x, p.y))
        };
        let stairs = |dir: StairDir| -> Vec<CellAt> {
            here(|k| matches!(k, ObjectKind::Stair)).filter(|p| p.dir == Some(dir)).map(|p| (p.x, p.y)).collect()
        };
        let lead = self.levels().into_iter().max().unwrap_or(1);
        let top = grid.levels.map_or(1, |[_, hi]| hi as i32);
        let patient = self.w.tick_count - self.floor_since < self.player.patience * 60_000 / self.tick_ms;
        let escape = goals.time_limit.is_some();
        let hunting = goals.hunt_elites && here_packs(def, floor).any(|id| d.has_elite(id) && !d.is_active(id));
        let owed = goals.reach_level.is_some_and(|l| lead < l as i32) || hunting;
        let packs: Vec<(&str, CellAt)> = here_packs(def, floor)
            .filter(|id| !d.is_active(id))
            .filter_map(|id| d.pack(id).map(|b| (id, (b.pos.x as usize, b.pos.y as usize))))
            .filter(|(_, (x, y))| seen(*x, *y))
            .collect();
        let eager = patient
            && match self.player.route {
                Route::Rush => false,
                Route::Level => lead < top - self.player.margin,
                Route::Clear => packs.iter().any(|(id, _)| !self.beaten.contains(*id)),
            };
        let fight = !grid.shop && !escape && !self.leaving && (owed || eager);
        let bosses: Vec<CellAt> = here(|k| matches!(k, ObjectKind::Boss { .. }))
            .filter(|p| !d.is_active(&p.id))
            .map(|p| (p.x, p.y))
            .collect();
        let mut out = Vec::new();
        let at: Vec<CellAt> = here(|k| matches!(k, ObjectKind::Vendor(k) if SHOPS_AT.contains(k)))
            .filter(|p| !self.shopped.contains(&p.id))
            .map(|p| (p.x, p.y + 1))
            .collect();
        if !self.leaving && !at.is_empty() {
            out.push((Aim::Vendor, at));
        }
        if self.leaving {
            let ways = def.exits.iter().filter(|p| p.floor == floor && seen(p.x, p.y)).map(|p| (p.x, p.y));
            out.push((Aim::Home, ways.collect()));
        }
        let me = o.pos;
        if !escape && !self.leaving {
            let near = here(|k| matches!(k, ObjectKind::Chest { .. }))
                .filter(|p| d.is_present(&p.id) && d.chest_openable(&p.id) && !self.leaves_be(&p.id))
                .filter(|p| self.player.route == Route::Clear || cell_center(p.x, p.y).distance_to(&me) < 14.0)
                // One on a table is opened from in front of it.
                .map(|p| (p.x, p.y + usize::from(d.banquet().is_some_and(|q| q.is_on_the_table(&p.id)))))
                .collect();
            out.push((Aim::Chest, near));
        }
        if fight {
            let only_elites = hunting && !eager;
            out.push((Aim::Pack, packs.iter().filter(|(id, _)| !only_elites || d.has_elite(id)).map(|(_, c)| *c).collect()));
        }
        if !self.leaving {
            out.extend(self.next_twin().map(|c| (Aim::Twin, vec![c])));
        }
        if let Some(r) = d.railway().filter(|r| r.floor == floor) {
            if self.player.rails {
                out.insert(0, (Aim::Winder, r.winder_at().into_iter().filter(|c| seen(c.0, c.1)).collect()));
            }
            if !fight && r.wreck().is_none() {
                out.push((Aim::Points, here(|k| matches!(k, ObjectKind::Points)).filter(|p| !r.is_thrown(&p.id)).map(|p| (p.x, p.y)).collect()));
            }
        }
        if let Some(c) = d.cradle().filter(|c| c.floor == floor && !self.leaving) {
            use meld_dungeon_run::cradle::Bed;
            let knows = self.player.garden;
            if knows {
                let up = packs.iter().filter(|(id, _)| c.has_risen(id)).map(|(_, at)| *at).collect();
                out.insert(0, (Aim::Pack, up));
            }
            if c.softbed_waits() && self.hp_share() < if knows { 0.4 } else { 0.95 } {
                out.insert(0, (Aim::Softbed, here(|k| *k == ObjectKind::Softbed).map(|p| (p.x, p.y)).collect()));
            }
            let all = def.placements.iter().filter(|p| p.floor == floor && def.objects.get(&p.id) == Some(&ObjectKind::Bed));
            if !fight && !(knows && all.clone().any(|p| !seen(p.x, p.y))) {
                let standing = all.filter(|p| seen(p.x, p.y) && c.bed(&p.id) == Some(Bed::Standing));
                out.push((Aim::Bed, standing.map(|p| (p.x, p.y)).collect()));
            }
        }
        if let Some(r) = d.rabbit().filter(|r| r.floor == floor && !self.leaving && !d.is_active(&r.id)) {
            let at = r.pos();
            out.insert(0, (Aim::Rabbit, vec![(at.x as usize, at.y as usize)]));
        }
        if let Some(q) = d.banquet().filter(|q| q.floor == floor && self.player.manners && !fight && !self.leaving) {
            out.push((Aim::Errand, q.errands(PID).into_iter().filter(|c| seen(c.0, c.1)).collect()));
        }
        let look = (Aim::Look, frontier(d, floor));
        let ways_on: Vec<CellAt> = if floor + 1 == def.grids.len() {
            def.exits.iter().filter(|p| p.floor == floor && seen(p.x, p.y)).map(|p| (p.x, p.y)).collect()
        } else {
            stairs(StairDir::Down)
        };
        if d.way_on_open(PID, floor) && !fight && !self.leaving {
            out.push((Aim::Down, ways_on.clone()));
        }
        if !fight {
            out.push((Aim::Boss, bosses.clone()));
        }
        out.push(look);
        out.push((Aim::Boss, bosses));
        if d.way_on_open(PID, floor) && !(owed) {
            out.push((Aim::Down, ways_on));
        }
        if !grid.shop {
            out.push((Aim::Pack, packs.iter().map(|(_, c)| *c).collect()));
        }
        if d.railway().is_some_and(|r| r.floor == floor) {
            let bad = |(x, y): CellAt| {
                let plate = grid.at(x, y).object.as_ref().is_some_and(|id| def.objects.get(id) == Some(&ObjectKind::Live));
                plate || grid.rail.iter().flat_map(|t| &t.line).any(|&(a, b)| a.abs_diff(x).max(b.abs_diff(y)) <= 1)
            };
            if bad((me.x as usize, me.y as usize)) {
                let cells = (0..grid.height).flat_map(|y| (0..grid.width).map(move |x| (x, y)));
                out.push((Aim::Clear, cells.filter(|&c| seen(c.0, c.1) && d.walkable(floor, cell_center(c.0, c.1)) && !bad(c)).collect()));
            }
        }
        out.retain(|(_, at)| !at.is_empty());
        out
    }

    /// The plate to stand on next, if a gate it has seen both plates of is still shut.
    fn next_twin(&self) -> Option<CellAt> {
        let (d, floor) = self.dungeon()?;
        let e = d.echoes().filter(|e| e.floor == floor)?;
        let of = |ring: u8| -> Vec<CellAt> {
            let here = d.def().placements.iter().filter(|p| p.floor == floor && d.explored(floor, p.x, p.y));
            here.filter(|p| d.def().objects.get(&p.id) == Some(&ObjectKind::Twin { ring })).map(|p| (p.x, p.y)).collect()
        };
        let pair = (1..=2).filter(|r| !e.is_open(*r)).map(of).find(|c| c.len() == 2)?;
        Some(pair[self.twin.0 % 2])
    }

    /// Stand on it as long as its ghost will, then go and stand on the other.
    fn waits_on_a_twin(&mut self) -> bool {
        let Some(c) = self.next_twin() else { return false };
        let me = self.dungeon().and_then(|(d, _)| d.occupant(PID)).expect("inside").pos;
        if cell_center(c.0, c.1).distance_to(&me) > 0.4 {
            return false;
        }
        self.twin.1 += 1;
        if self.twin.1 > if self.twin.0 == 0 { self.w.balance.echoes.shade_waits + 5 } else { 150 } {
            self.twin = ((self.twin.0 + 1) % 2, 0);
            self.path.clear();
        }
        true
    }

    /// Squares of Ometus's floor somebody who knows it goes round: under a stone, and by a ghost.
    fn haunted(&self) -> HashSet<CellAt> {
        let Some((d, floor)) = self.dungeon() else { return HashSet::new() };
        let Some(e) = d.echoes().filter(|e| e.floor == floor && self.player.heeds) else { return HashSet::new() };
        let stones = d.def().placements.iter().filter(|p| p.floor == floor && d.def().objects.get(&p.id) == Some(&ObjectKind::Stone));
        let mut out: HashSet<CellAt> = stones.map(|p| (p.x, p.y)).collect();
        for (_, at, _) in e.shades(&super::echo_pace(&self.w.balance)) {
            let (x, y) = (at.x as usize, at.y as usize);
            out.extend((x.saturating_sub(2)..=x + 2).flat_map(|x| (y.saturating_sub(2)..=y + 2).map(move |y| (x, y))));
        }
        out
    }

    /// A chest its manners tell it to leave on the table.
    fn leaves_be(&self, chest: &str) -> bool {
        let q = self.dungeon().and_then(|(d, _)| d.banquet());
        self.player.manners && q.is_some_and(|q| q.taken() > 0 && q.is_on_the_table(chest))
    }

    /// Steps along the shortest explored way to the nearest cell of the best thing wanted.
    fn plan(&mut self) -> Option<Aim> {
        let aim = self.plan_round(&HashSet::new());
        let haunted = self.haunted();
        if !haunted.is_empty() {
            let straight = std::mem::take(&mut self.path);
            if self.plan_round(&haunted) != aim {
                self.path = straight;
            }
        }
        aim
    }

    fn plan_round(&mut self, keep_off: &HashSet<CellAt>) -> Option<Aim> {
        let wants = self.wants();
        let (d, floor) = self.dungeon()?;
        let def = d.def();
        let o = d.occupant(PID)?;
        let start = (o.pos.x as usize, o.pos.y as usize);
        let grid = &def.grids[floor];
        // Cells that do something when stood on, so they are only ever a destination.
        let mut shy: HashSet<CellAt> = def
            .placements
            .iter()
            .filter(|p| p.floor == floor && matches!(def.objects.get(&p.id), Some(ObjectKind::Stair)))
            .chain(def.exits.iter().filter(|p| p.floor == floor))
            .chain(def.entrances.iter().filter(|p| p.floor == floor))
            .map(|p| (p.x, p.y))
            .collect();
        for p in def.placements.iter().filter(|p| p.floor == floor && !d.is_active(&p.id)) {
            if matches!(def.objects.get(&p.id), Some(ObjectKind::Boss { .. })) {
                let r = self.w.balance.worldgen.delve_fight_reach.max(0) as usize;
                for x in p.x.saturating_sub(r)..=p.x + r {
                    for y in p.y.saturating_sub(r)..=p.y + r {
                        shy.insert((x, y));
                    }
                }
            }
        }
        shy.extend(def.placements.iter().filter(|p| p.floor == floor && def.objects.get(&p.id) == Some(&ObjectKind::Points)).map(|p| (p.x, p.y)));
        shy.extend(def.placements.iter().filter(|p| p.floor == floor && def.objects.get(&p.id) == Some(&ObjectKind::Softbed)).map(|p| (p.x, p.y)));
        shy.extend(self.signs.iter().filter(|(f, _)| *f == floor).map(|(_, c)| *c));
        if self.player.manners {
            let red = |p: &&meld_dungeon_content::Placement| p.floor == floor && def.objects.get(&p.id) == Some(&ObjectKind::Runner);
            shy.extend(def.placements.iter().filter(red).map(|p| (p.x, p.y)));
        }
        shy.remove(&start);
        let (width, height) = (grid.width, grid.height);
        let mut from: Vec<u32> = vec![u32::MAX; width * height];
        let at = |c: CellAt| c.1 * width + c.0;
        let mut order: Vec<CellAt> = Vec::new();
        let mut queue = VecDeque::from([start]);
        from[at(start)] = at(start) as u32;
        let wanted: HashSet<CellAt> = wants.iter().flat_map(|(_, c)| c.iter().copied()).collect();
        while let Some(c) = queue.pop_front() {
            order.push(c);
            if c != start && shy.contains(&c) && !is_boss_ground(def, d, floor, c, &wanted) {
                continue;
            }
            for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                let (x, y) = (c.0 as i64 + dx, c.1 as i64 + dy);
                if x < 0 || y < 0 || x as usize >= width || y as usize >= height {
                    continue;
                }
                let n = (x as usize, y as usize);
                let open = d.walkable(floor, cell_center(n.0, n.1)) || under_a_stone(d, floor, n).is_some();
                if from[at(n)] != u32::MAX || keep_off.contains(&n) || !d.explored(floor, n.0, n.1) || !open {
                    continue;
                }
                from[at(n)] = at(c) as u32;
                queue.push_back(n);
            }
        }
        let rank: HashMap<CellAt, usize> = order.iter().enumerate().map(|(i, c)| (*c, i)).collect();
        for (aim, cells) in wants {
            let nearest = cells.iter().filter_map(|c| rank.get(c).map(|r| (*r, *c))).filter(|(r, _)| *r > 0).min();
            let Some((_, goal)) = nearest else { continue };
            let mut path = vec![goal];
            let mut c = goal;
            while c != start {
                let i = from[at(c)] as usize;
                c = (i % width, i / width);
                path.push(c);
            }
            path.pop();
            self.path = path;
            return Some(aim);
        }
        None
    }

    fn act_nearby(&mut self) {
        let Some((d, floor)) = self.dungeon() else { return };
        let me = d.occupant(PID).expect("inside").pos;
        let reach = self.w.balance.world.interaction_radius_tiles;
        let near = |p: &&meld_dungeon_content::Placement| {
            p.floor == floor && cell_center(p.x, p.y).distance_to(&me) < reach
        };
        let kind = |p: &meld_dungeon_content::Placement| d.def().objects.get(&p.id);
        let vendor = d
            .def()
            .placements
            .iter()
            .filter(near)
            .filter(|p| !self.shopped.contains(&p.id))
            .find_map(|p| match kind(p) {
                Some(ObjectKind::Vendor(k)) if SHOPS_AT.contains(k) => Some((p.id.clone(), *k)),
                _ => None,
            });
        let chest = d
            .def()
            .placements
            .iter()
            .filter(near)
            .find(|p| {
                matches!(kind(p), Some(ObjectKind::Chest { .. }))
                    && d.is_present(&p.id)
                    && d.chest_openable(&p.id)
                    && !self.leaves_be(&p.id)
                    && self.goal_now != "escape"
            })
            .map(|p| p.id.clone());
        if let Some((v, keeper)) = vendor {
            self.shop(&v, keeper);
            self.path.clear();
        }
        if let Some(c) = chest {
            self.w.open_dungeon_chest(PID, &format!("dchest-{c}"), 0);
            self.tend();
            self.path.clear();
        }
    }

    /// Look for traps close by. One sign in three is missed until it goes off. Says whether a
    /// new one lies on the way.
    fn sees_a_trap(&mut self, floor: usize, me: Position) -> bool {
        let near = self.w.balance.worldgen.dungeon_trap_notice_tiles;
        let Some((d, _)) = self.dungeon() else { return false };
        let new: Vec<CellAt> = d
            .def()
            .traps_on(floor)
            .filter(|p| d.trap_state(&p.id) == Some(meld_dungeon_run::TrapState::Armed))
            .filter(|p| {
                let noticed = cell_center(p.x, p.y).distance_to(&me) <= near && !hash_str(&p.id).is_multiple_of(3);
                noticed || d.trap_found(&p.id)
            })
            .map(|p| (p.x, p.y))
            .filter(|c| !self.signs.contains(&(floor, *c)))
            .collect();
        let in_the_way = new.iter().any(|c| self.path.contains(c));
        self.signs.extend(new.into_iter().map(|c| (floor, c)));
        in_the_way
    }

    /// One tick on foot.
    fn walk_step(&mut self, seq: &mut u32) {
        self.act_nearby();
        if self.waits_on_a_twin() {
            self.tick();
            return;
        }
        let Some((d, floor)) = self.dungeon() else { return };
        let me = d.occupant(PID).expect("inside").pos;
        if self.path.is_empty() || (self.w.tick_count.is_multiple_of(if d.echoes().is_some_and(|e| e.floor == floor) { 3 } else { 10 }) && !d.def().grids[floor].shop) {
            let aim = self.plan();
            if aim == Some(Aim::Boss) && self.path.len() < 12 {
                self.tend_to(0.8);
            }
            // With the points thrown there is a train to wait for.
            let waits = self.dungeon().and_then(|(d, _)| d.railway()).is_some_and(|r| r.floor == floor && r.wreck().is_none());
            if aim.is_none() && !waits {
                self.stuck += 1;
            }
            if aim.is_none() && waits {
                self.tick();
                return;
            }
        }
        for _ in 0..2 {
            let Some((d, now_on)) = self.dungeon() else { return };
            if now_on != floor || !self.w.battles.is_empty() {
                break;
            }
            let me = d.occupant(PID).expect("inside").pos;
            while let Some(next) = self.path.last() {
                let to = cell_center(next.0, next.1);
                if to.distance_to(&me) > 0.2 {
                    break;
                }
                self.path.pop();
            }
            let Some(next) = self.path.last() else { break };
            if self.player.rails {
                let soon = |c: CellAt| self.dungeon().and_then(|(d, _)| d.railway()).filter(|r| r.floor == floor).and_then(|r| r.due_at(c)).is_some_and(|t| t < 15);
                if soon(*next) && !soon((me.x as usize, me.y as usize)) {
                    break;
                }
            }
            if self.player.garden {
                use meld_dungeon_run::cradle::Cap;
                let cfg = cradle_seasons(&self.w.balance);
                let cap = |c: CellAt| self.dungeon().and_then(|(d, _)| d.cradle()).filter(|g| g.floor == floor).and_then(|g| g.breath_at(c, &cfg));
                if cap(*next).is_some_and(|c| c != Cap::Shut) && cap((me.x as usize, me.y as usize)).is_none() {
                    self.stuck = self.stuck.saturating_sub(1);
                    break;
                }
            }
            let Some((d, _)) = self.dungeon() else { return };
            let next = match watches_the_stones(d, floor, (me.x as usize, me.y as usize), *next, &super::echo_pace(&self.w.balance)) {
                Some(to) => to,
                None => break,
            };
            let to = cell_center(next.0, next.1);
            let (dx, dy) = (to.x - me.x, to.y - me.y);
            let len = dx.hypot(dy).max(1e-9);
            *seq += 1;
            if self.sees_a_trap(floor, me) {
                self.path.clear();
                break;
            }
            self.w.walks_off(PID);
            let out = self.w.dungeon_move(
                PID,
                &wm::MoveIntent {
                    input_seq: *seq,
                    move_dir: wm::MoveDir { x: dx / len, y: dy / len },
                    client_pos: me,
                },
            );
            self.report.traps_sprung += out.iter().filter(|o| o.msg_type == wr::TrapSprung::TYPE).count() as u32;
            if let Some(told) = out.iter().find(|o| o.msg_type == wr::FloorBeaten::TYPE) {
                if let Some(f) = self.report.floors.last_mut() {
                    f.sheet = serde_json::from_str(told.payload.get()).ok();
                }
            }
        }
        self.tick();
        if (me.x - self.last_pos.0).hypot(me.y - self.last_pos.1) < 0.05 {
            self.stuck += 1;
            if self.stuck.is_multiple_of(40) {
                self.step_aside(floor, me);
            }
        } else if self.stuck < 6000 {
            self.stuck = self.stuck.saturating_sub(1);
        }
        self.last_pos = (me.x, me.y);
    }

    /// A few cells off, for a fight that only starts on walking into it.
    fn step_aside(&mut self, floor: usize, me: Position) {
        let Some((d, now_on)) = self.dungeon() else { return };
        if now_on != floor {
            return;
        }
        let start = (me.x as usize, me.y as usize);
        let mut from: HashMap<CellAt, CellAt> = HashMap::from([(start, start)]);
        let mut queue = VecDeque::from([start]);
        let mut to = start;
        while let Some(c) = queue.pop_front() {
            to = c;
            if from.len() > 40 + (self.stuck as usize % 7) * 9 {
                break;
            }
            for (dx, dy) in [(0i64, 1i64), (-1, 0), (0, -1), (1, 0)] {
                let n = ((c.0 as i64 + dx) as usize, (c.1 as i64 + dy) as usize);
                if !from.contains_key(&n)
                    && d.walkable(floor, cell_center(n.0, n.1))
                    && d.def().grids[floor].at(n.0, n.1).object.is_none()
                {
                    from.insert(n, c);
                    queue.push_back(n);
                }
            }
        }
        let mut path = Vec::new();
        while to != start {
            path.push(to);
            to = from[&to];
        }
        self.path = path;
    }

    /// Choices made at a way home, and when a fight has gone badly.
    fn reconsider(&mut self) {
        let Some((d, floor)) = self.dungeon() else { return };
        let def = d.def();
        let hurt = {
            let h = self.health();
            self.hp_share() < 0.5 || h.iter().any(|(hp, _)| *hp <= 0)
        };
        let has_exit = def.exits.iter().any(|e| e.floor == floor) && floor + 1 != def.grids.len();
        let beaten = d.way_on_open(PID, floor);
        let leaving = has_exit
            && beaten
            && match self.player.leave {
                Leave::Never => false,
                Leave::WhenHurt => hurt,
                Leave::FirstExit => true,
                Leave::From(depth) => depth_of(def, floor) >= depth,
            };
        self.leaving = leaving;
    }

    fn play(mut self) -> (Self, &'static str) {
        let mut seq = 0;
        let mut on = usize::MAX;
        let bottom = self.dungeon().map_or(0, |(d, _)| depth_of(d.def(), d.def().bottom().unwrap_or(d.def().finishing_floor())));
        let ten_hours = 10 * 3_600_000 / self.tick_ms;
        let worn = self.w.gear_bonuses.get(PID).cloned().unwrap_or_default();
        self.report.worn = worn.iter().fold((0, 0), |(a, d), g| (a + g.atk, d + g.def));
        self.tend();
        let end = loop {
            if self.w.extraction.contains_key(PID) {
                let last = self.report.floors.last().map_or(0, |f| f.depth);
                self.close_floor(true);
                break if last == bottom { "finished" } else { "left" };
            }
            let Some((_, floor)) = self.dungeon() else {
                if self.report.cause.is_empty() {
                    self.report.cause = if self.goal_now == "escape" { "clock".into() } else { "other".into() };
                }
                self.close_floor(false);
                break "died";
            };
            if floor != on {
                let down = on != usize::MAX && floor > on;
                let was_shop = on == usize::MAX || self.dungeon().is_some_and(|(d, _)| d.def().grids[on].shop);
                let deeper = self.dungeon().is_some_and(|(d, _)| !d.def().grids[floor].continues);
                if down && !was_shop && deeper {
                    self.close_floor(true);
                    if self.report.floors.last().map(|f| f.depth) == self.cell.stop_after {
                        break "stopped";
                    }
                }
                on = floor;
                self.arrive(floor);
                self.stuck = 0;
                for _ in 0..self.player.pause {
                    self.tick();
                    if !self.w.battles.is_empty() {
                        break;
                    }
                }
            }
            if self.w.battles.is_empty() {
                self.reconsider();
                self.walk_step(&mut seq);
            } else {
                self.beating.extend(self.w.battles[0].dungeon.iter().flat_map(|d| d.cleared.iter().cloned()));
                self.fight_step();
                if self.w.battles.is_empty() {
                    self.report.piled += self.beating.len().saturating_sub(1);
                    self.beaten.extend(self.beating.drain());
                    if self.cell.fights.is_some_and(|n| self.report.fights.len() as u32 >= n) {
                        self.close_floor(self.w.location.contains_key(PID));
                        break if self.w.location.contains_key(PID) { "stopped" } else { "died" };
                    }
                }
            }
            if self.stuck > 6000 || self.w.tick_count > ten_hours {
                self.close_floor(false);
                break "stuck";
            }
        };
        self.report.end = end;
        self.report.depth = self.report.floors.iter().filter(|f| f.done).map(|f| f.depth).max().unwrap_or(0);
        self.report.chits = self.w.run.runs.iter().find(|r| r.player_id == PID).map_or(0, |r| r.chits);
        (self, end)
    }
}

fn here_packs(def: &DungeonDef, floor: usize) -> impl Iterator<Item = &str> {
    def.placements
        .iter()
        .filter(move |p| p.floor == floor && matches!(def.objects.get(&p.id), Some(ObjectKind::Spawn { .. })))
        .map(|p| p.id.as_str())
}

fn under_a_stone(d: &DungeonInstance, floor: usize, (x, y): CellAt) -> Option<&meld_dungeon_run::echoes::Echoes> {
    let e = d.echoes().filter(|e| e.floor == floor)?;
    let id = d.def().grids[floor].at(x, y).object.as_ref()?;
    (d.def().objects.get(id) == Some(&ObjectKind::Stone)).then_some(e)
}

/// `next`, if no stone is coming down on it. Out from under one that is, if not.
fn watches_the_stones(d: &DungeonInstance, floor: usize, here: CellAt, next: CellAt, cfg: &meld_dungeon_run::echoes::Pace) -> Option<CellAt> {
    let clear = |c: CellAt| under_a_stone(d, floor, c).is_none_or(|e| e.stone(c, cfg) == meld_dungeon_run::echoes::Stone::Up);
    if next == here || clear(next) {
        return Some(next);
    }
    let round = [(here.0 + 1, here.1), (here.0 - 1, here.1), (here.0, here.1 + 1), (here.0, here.1 - 1)];
    round.into_iter().filter(|_| !clear(here)).find(|c| clear(*c) && d.walkable(floor, cell_center(c.0, c.1)))
}

/// Ground beside a boss is walked on only by somebody going to the boss.
fn is_boss_ground(def: &DungeonDef, d: &DungeonInstance, floor: usize, c: CellAt, wanted: &HashSet<CellAt>) -> bool {
    def.placements.iter().any(|p| {
        p.floor == floor
            && matches!(def.objects.get(&p.id), Some(ObjectKind::Boss { .. }))
            && !d.is_active(&p.id)
            && wanted.contains(&(p.x, p.y))
            && c.0.abs_diff(p.x) <= 3
            && c.1.abs_diff(p.y) <= 3
    })
}

/// Seen floor with something unseen beside it.
fn frontier(d: &DungeonInstance, floor: usize) -> Vec<CellAt> {
    let grid = &d.def().grids[floor];
    let mut out = Vec::new();
    for y in 1..grid.height.saturating_sub(1) {
        for x in 1..grid.width.saturating_sub(1) {
            if d.explored(floor, x, y)
                && d.walkable(floor, cell_center(x, y))
                && [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)].iter().any(|(a, b)| !d.explored(floor, *a, *b))
            {
                out.push((x, y));
            }
        }
    }
    out
}

type Orders = (BattleActionKind, Option<String>, Option<String>, Option<String>);

fn as_orders(c: Choice) -> Orders {
    let skill = |k: String| (BattleActionKind::Skill, Some(k), None, c.target.clone());
    match c.act {
        Act::Attack => (BattleActionKind::Attack, None, None, c.target),
        Act::Guard => (BattleActionKind::Defend, None, None, None),
        Act::Skill(k) => skill(k.into()),
        Act::Focus(verb, k) => skill(format!("{verb}:{k}")),
        Act::Hold => skill("hold".into()),
        Act::Item(k) => (BattleActionKind::Item, None, Some(k.into()), c.target),
    }
}

struct Hero<'a> {
    me: &'a Combatant,
    class: &'a str,
    level: i32,
    pouch: &'a [String],
    turn: u32,
    buffs: bool,
    foes: &'a [Combatant],
    /// How far along a foe has to be to be worth sending back.
    cut_off_from: f64,
    machines: bool,
    garden: bool,
    serves: bool,
    /// Jaws are closing on it.
    braces: bool,
    heeds: bool,
}

impl Hero<'_> {
    /// Lower goes first: what it can stop, then what is about to act.
    fn sooner(&self, foe: &Combatant) -> u8 {
        match kind_of(foe) {
            Some("winder") if self.machines => return 0,
            Some("boiler") if self.machines => return 1,
            Some("Pod") if self.garden && foe.statuses.iter().any(|s| s.starts_with(meld_proto::statuses::POD_TOKEN)) => return 1,
            Some("guest") if self.serves => return 0,
            Some("waiter") if self.serves => return 3,
            Some("Chorister") => return 9,
            _ => {}
        }
        let held = foe.statuses.iter().any(|s| s == "cut_off" || s.starts_with("boss:"));
        match wound_up(foe) {
            _ if self.cut_off_from.is_infinite() => 0,
            Some(Tell::Plates | Tell::Eye) => 0,
            Some(Tell::Swell) => 9,
            None if !held && (self.cut_off_from..1.0).contains(&foe.gauge) => 1,
            _ => 2,
        }
    }

    fn number(&self, token: &str) -> i32 {
        self.me.statuses.iter().find_map(|s| s.strip_prefix(token)?.parse().ok()).unwrap_or(0)
    }

    fn has(&self, token: &str) -> bool {
        self.me.statuses.iter().any(|s| s == token)
    }

    fn mend(&self, on: &Combatant, down: bool) -> Option<Orders> {
        let rows: &[&str] = match self.class {
            "resonant" if down => &["revitalize"],
            "resonant" => &["mend_all", "transfuse"],
            "keeper" if down => &[],
            "keeper" => &["poultice"],
            "explorer" if down => &[],
            "explorer" => &["field_dressing"],
            _ => &[],
        };
        let key = rows.iter().find(|k| skills::is_unlocked(k, self.level))?;
        Some((BattleActionKind::Skill, Some(key.to_string()), None, Some(on.combatant_id.clone())))
    }

    /// Ometus's floor: guard while a late blow is on its way, never strike an Echo twice running,
    /// and keep what can only be done once until nothing can undo it.
    fn not_again(&self, order: Orders, mine: &[Combatant], foes: &[Combatant]) -> Orders {
        use meld_proto::statuses::{AGAIN, LATE_TOKEN, UNDOES, WEARS_TOKEN};
        let up = |f: &&Combatant| f.hp > 0;
        let echo = |f: &Combatant| f.statuses.iter().any(|s| s.starts_with(WEARS_TOKEN));
        let key = order.1.clone().unwrap_or_default();
        let target = skills::target_of(key.rsplit(':').next().unwrap_or(&key));
        let blow = order.0 == BattleActionKind::Attack
            || order.0 == BattleActionKind::Skill && matches!(target, Target::Enemy | Target::AllEnemies);
        if blow && self.me.statuses.iter().any(|s| s.starts_with(LATE_TOKEN)) {
            return (BattleActionKind::Defend, None, None, None);
        }
        if blow && self.has(AGAIN) && foes.iter().filter(up).any(echo) {
            let worst = mine.iter().filter(up).min_by_key(|c| c.hp * 100 / c.max_hp.max(1));
            let mend = worst.filter(|c| c.hp * 10 < c.max_hp * 9).and_then(|c| self.mend(c, false));
            let other = foes.iter().filter(up).filter(|f| !echo(f)).min_by_key(|f| f.hp);
            return mend.unwrap_or_else(|| self.blow(other.map(|f| f.combatant_id.clone())));
        }
        let undone = foes.iter().filter(up).any(|f| f.statuses.iter().any(|s| s == UNDOES));
        if blow && undone && skills::is_once_per_battle(&key) {
            return self.blow(foes.iter().filter(up).min_by_key(|f| f.hp).map(|f| f.combatant_id.clone()));
        }
        order
    }

    /// Strikes nothing that is swollen: somebody else instead, or whoever is hurt is seen to.
    fn hands_off(&self, order: Orders, worst: &Combatant, foes: &[Combatant]) -> Orders {
        let swollen = |f: &Combatant| f.hp > 0 && wound_up(f) == Some(Tell::Swell);
        if self.cut_off_from.is_infinite() || !foes.iter().any(swollen) {
            return order;
        }
        let key = order.1.as_deref().map(|k| k.rsplit(':').next().unwrap_or(k));
        let wide = key.is_some_and(|k| skills::target_of(k) == Target::AllEnemies);
        let at_it = order.3.as_ref().is_some_and(|t| foes.iter().any(|f| f.combatant_id == *t && swollen(f)));
        if !wide && !at_it {
            return order;
        }
        match foes.iter().filter(|f| f.hp > 0 && !swollen(f)).min_by_key(|f| (self.sooner(f), f.hp)) {
            Some(f) => self.kit_of(&f.combatant_id, &[Target::Enemy]),
            None if worst.hp * 10 < worst.max_hp * 9 => self.mend(worst, false).unwrap_or_else(|| self.blow(None)),
            None => self.blow(None),
        }
    }

    fn drink(&self, kinds: &[&str], on: &Combatant) -> Option<Orders> {
        let kind = kinds.iter().find(|k| self.pouch.iter().any(|p| p == *k))?;
        Some((BattleActionKind::Item, None, Some(kind.to_string()), Some(on.combatant_id.clone())))
    }

    fn attack(&self, at: &str) -> Orders {
        (BattleActionKind::Attack, None, None, Some(at.to_string()))
    }

    fn rows(&self, kinds: &[Target]) -> Vec<&'static skills::SkillDef> {
        let mut rows: Vec<_> = skills::skills_for_class_at(self.class, self.level)
            .into_iter()
            .filter(|s| kinds.contains(&s.target))
            .filter(|s| !self.has(&format!("spent:{}", s.key)))
            .collect();
        rows.sort_by_key(|s| -s.unlock);
        rows
    }

    /// The deepest thing it can afford, at `at`.
    fn kit(&self, at: &str) -> Orders {
        self.kit_of(at, &[Target::Enemy, Target::AllEnemies])
    }

    fn kit_of(&self, at: &str, kinds: &[Target]) -> Orders {
        if self.class == "hunter" && self.number("adrenaline:") < self.number("adrenaline_max:") {
            return self.attack(at);
        }
        let rows = self.rows(kinds);
        let aim = Some(at.to_string());
        if self.class == "psyker" {
            let held = |k: &str| self.number(&format!("focus:{k}:"));
            let used = self.me.statuses.iter().filter(|s| s.starts_with("focus:")).count() as i32;
            let op = rows
                .iter()
                .find(|s| held(s.key) == 0 && used < self.number("focus_slots:"))
                .map(|s| format!("cast:{}", s.key))
                .or_else(|| {
                    let kept = rows.iter().filter(|s| held(s.key) > 0);
                    kept.min_by_key(|s| held(s.key)).map(|s| format!("reinforce:{}", s.key))
                });
            return (BattleActionKind::Skill, op, None, aim);
        }
        let best = if self.class == "shifter" { self.theft_or_blade(&rows, at) } else { rows.first().copied() };
        match best {
            Some(s) => (BattleActionKind::Skill, Some(s.key.to_string()), None, aim),
            None => self.attack(at),
        }
    }

    /// A Shifter's thefts take a turn away and hurt little or not at all: one is for a creature
    /// winding up, and the blade is for everything else.
    fn theft_or_blade(&self, rows: &[&'static skills::SkillDef], at: &str) -> Option<&'static skills::SkillDef> {
        let up = || self.foes.iter().filter(|f| f.hp > 0);
        let stops = up().any(|f| f.combatant_id == at && wound_up(f).is_some_and(|t| t != Tell::Swell));
        let wide = rows.iter().find(|s| s.target == Target::AllEnemies && up().count() >= 2);
        let one = rows.iter().filter(|s| s.target == Target::Enemy);
        let blade = |s: &&&skills::SkillDef| ["backstab", "assassinate"].contains(&s.key);
        let single = one.clone().find(|s| blade(s) != stops).or_else(|| one.clone().next());
        wide.or(single).copied()
    }

    /// The Focus a Psyker sends for a plain blow.
    fn sent(&self) -> String {
        let foci = self.me.statuses.iter().filter_map(|s| s.strip_prefix("focus:")?.split_once(':'));
        let held: Vec<&str> = foci.map(|f| f.0).collect();
        let full = held.len() as i32 >= self.number("focus_slots:");
        let grinds = |k: &&&str| **k != "temporal_anchor" && skills::target_of(k) == Target::Enemy;
        match held.iter().find(grinds) {
            Some(k) if full || held.contains(&"gravity_well") => format!("reinforce:{k}"),
            _ => "cast:gravity_well".to_string(),
        }
    }

    /// A Psyker has no plain blow.
    fn blow(&self, at: Option<String>) -> Orders {
        match (at, self.class) {
            (None, _) => (BattleActionKind::Defend, None, None, None),
            (at, "psyker") => (BattleActionKind::Skill, Some(self.sent()), None, at),
            (Some(at), _) => self.attack(&at),
        }
    }

    /// Its kit, where that draws blood.
    fn strike(&self, at: &str) -> Orders {
        match self.class {
            "psyker" if self.number("focus:gravity_well:") == 0 => self.blow(Some(at.to_string())),
            _ => match self.kit(at) {
                (_, Some(k), ..) if ["trailblaze", "misdirection", "steal"].contains(&k.as_str()) => self.attack(at),
                order => order,
            },
        }
    }
}

/// What it is winding up asks for.
fn wound_up(c: &Combatant) -> Option<Tell> {
    Told::read(&c.statuses).map(|t| t.tell)
}

fn wearing(of: &[Combatant], token: &str) -> Option<String> {
    of.iter().find(|c| c.statuses.iter().any(|s| s == token)).map(|c| c.combatant_id.clone())
}

/// `choose_order` and `pick_target` of `mcp/src/main.rs`.
fn harness(h: &Hero, mine: &[Combatant], foes: &[Combatant]) -> Orders {
    const HEALS: &[&str] =
        &["field_dressing", "transfuse", "mend_all", "revitalize", "lifewell", "bloodbond", "martyr", "poultice"];
    let weakest = foes.iter().filter(|c| c.hp > 0).min_by_key(|c| c.hp).map(|c| c.combatant_id.clone());
    if let Some(c) = mine.iter().find(|c| c.hp <= 0) {
        if let Some(o) = h.drink(&["waking_salt", "quintessence"], c).or_else(|| h.mend(c, true)) {
            return o;
        }
    }
    let hurt = mine.iter().any(|c| c.hp > 0 && f64::from(c.hp) < 0.6 * f64::from(c.max_hp));
    if hurt || h.has("dread") {
        let care = h.rows(&[Target::Ally, Target::Party]);
        if let Some(row) = care.into_iter().filter(|s| HEALS.contains(&s.key)).max_by_key(|s| s.unlock) {
            let on = mine.iter().filter(|c| c.hp > 0).min_by_key(|c| c.hp).map(|c| c.combatant_id.clone());
            let aim = on.filter(|_| row.target == Target::Ally);
            let key = if h.class == "psyker" { format!("cast:{}", row.key) } else { row.key.to_string() };
            return (BattleActionKind::Skill, Some(key), None, aim);
        }
        if h.has("dread") {
            return (BattleActionKind::Defend, None, None, None);
        }
    }
    let attack: Orders = (BattleActionKind::Attack, None, None, weakest.clone());
    if h.class == "hunter" && h.number("adrenaline:") < h.number("adrenaline_max:") {
        return attack;
    }
    match h.rows(&[Target::Enemy, Target::AllEnemies]).first() {
        Some(row) if h.class == "psyker" => {
            let op = if h.number(&format!("focus:{}:", row.key)) > 0 { "reinforce" } else { "cast" };
            (BattleActionKind::Skill, Some(format!("{op}:{}", row.key)), None, weakest)
        }
        Some(row) => (BattleActionKind::Skill, Some(row.key.to_string()), None, weakest),
        None => attack,
    }
}

/// `answer_trial` of `mcp/src/main.rs`.
fn harness_answers(h: &Hero, heard: Heard, order: Orders, mine: &[Combatant], foes: &[Combatant]) -> Orders {
    let guard: Orders = (BattleActionKind::Defend, None, None, None);
    let strikes = order.0 == BattleActionKind::Attack
        || order.1.as_deref().is_some_and(|k| {
            matches!(skills::target_of(k.rsplit(':').next().unwrap_or(k)), Target::Enemy | Target::AllEnemies)
        });
    match heard {
        Heard::Asked(Answer::Defend) => guard,
        Heard::Asked(Answer::StrikeTheTaken) => h.blow(wearing(mine, trials::MARK_TOKEN)),
        Heard::Asked(Answer::StrikeTheBare) if strikes => h.blow(wearing(foes, trials::BARE_TOKEN)),
        Heard::Asked(Answer::HoldFire) if strikes => guard,
        Heard::Asked(Answer::Hush) if order.0 != BattleActionKind::Item => guard,
        _ => order,
    }
}

/// What a hero's player makes of the boss's move.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Heard {
    Nothing,
    Ignored,
    Asked(Answer),
}

/// Seconds a fight goes on before a player stops playing for safety: they run from a pack,
/// and put everything into a boss, which cannot be run from.
const LOST_PATIENCE: u64 = 300;

/// What a sensible player orders: cure dread, raise the fallen, mend the worst hurt, and
/// otherwise put the best blow it has on the weakest foe.
fn choose(h: &Hero, mine: &[Combatant], foes: &[Combatant], boss: bool, secs: u64, heard: Heard) -> Orders {
    let fading = |c: &Combatant| c.statuses.iter().any(|s| s.starts_with("fading:"));
    let share = |c: &Combatant| if fading(c) { 0.0 } else { f64::from(c.hp) / f64::from(c.max_hp.max(1)) };
    let guard: Orders = (BattleActionKind::Defend, None, None, None);
    let of_three = |c: &Combatant| h.garden && kind_of(c) == Some("triplet");
    let low = foes.iter().filter(|c| of_three(c)).all(|c| f64::from(c.hp) < 0.35 * f64::from(c.max_hp));
    let levels = |c: &Combatant| of_three(c) && !low;
    let ghost = |c: &Combatant| c.statuses.iter().any(|s| s.starts_with(trials::GHOST_TOKEN));
    let up: Vec<&Combatant> = mine.iter().filter(|c| c.hp > 0).collect();
    let given_up = |c: &Combatant| heard == Heard::Asked(Answer::LeaveThem) && c.statuses.iter().any(|s| s == trials::MARK_TOKEN);
    let (Some(worst), Some(weakest)) = (
        up.iter().min_by(|a, b| (given_up(a), share(a)).partial_cmp(&(given_up(b), share(b))).unwrap()),
        foes.iter().filter(|c| c.hp > 0 && !ghost(c)).min_by_key(|c| (fading(c), h.sooner(c), if levels(c) { -c.hp } else { c.hp })),
    ) else {
        return guard;
    };
    if secs > LOST_PATIENCE && !boss {
        return (BattleActionKind::Flee, None, None, None);
    }
    let all_in = secs > 2 * LOST_PATIENCE;
    let dreads = |c: &Combatant| c.statuses.iter().any(|s| s == "dread");
    if let Some(d) = up.iter().find(|c| dreads(c)) {
        if h.class == "resonant" && skills::is_unlocked("sanctuary", h.level) {
            return (BattleActionKind::Skill, Some("sanctuary".into()), None, None);
        }
        if let Some(o) = h.drink(&["clarity_draught"], d) {
            return o;
        }
    }
    let down = mine.iter().find(|c| c.hp <= 0);
    let body = |c: &&Combatant| c.hp > 0 && c.statuses.iter().any(|s| s == trials::SUMMONED_TOKEN);
    let the_boss = foes.iter().find(|c| c.hp > 0 && !body(c)).unwrap_or(weakest);
    // A body is struck only by somebody who worked out what it is for.
    let weakest = if heard == Heard::Nothing { weakest } else { the_boss };
    let raise = || down.and_then(|c| h.mend(c, true).or_else(|| h.drink(&["waking_salt", "quintessence"], c)));
    let salve = |line: f64| {
        (share(worst) < line).then(|| h.drink(&["bloom_salve", "mending_draught", "elixir"], worst)).flatten()
    };
    let mend = |line: f64| (share(worst) < line).then(|| h.mend(worst, false)).flatten();
    let rescue = fading(worst)
        .then(|| {
            let hush = heard == Heard::Asked(Answer::Hush);
            (!hush).then(|| h.mend(worst, false)).flatten().or_else(|| salve(1.0))
        })
        .flatten();
    let answer = match heard {
        Heard::Nothing | Heard::Ignored | Heard::Asked(Answer::Free | Answer::LeaveThem) => None,
        Heard::Asked(Answer::Defend) => Some(guard.clone()),
        Heard::Asked(Answer::HoldFire) => {
            Some(raise().or_else(|| mend(0.9)).or_else(|| salve(0.5)).unwrap_or(guard.clone()))
        }
        Heard::Asked(Answer::Hush) => {
            let salts = down.and_then(|c| h.drink(&["waking_salt", "quintessence"], c));
            Some(salts.or_else(|| salve(0.35)).unwrap_or(guard.clone()))
        }
        Heard::Asked(Answer::StrikeTheTaken) => Some(h.blow(wearing(mine, trials::MARK_TOKEN))),
        // A heal would spend the guard it struck out of.
        Heard::Asked(Answer::Strike) if h.has(trials::GUARD_TOKEN) => Some(h.strike(&the_boss.combatant_id)),
        Heard::Asked(a) => Some(raise().or_else(|| mend(0.35)).or_else(|| salve(0.25)).unwrap_or_else(|| match a {
            Answer::StrikeTheBare => h.blow(wearing(foes, trials::BARE_TOKEN)),
            Answer::StrikeTheBody => match foes.iter().filter(body).max_by_key(|f| trials::leads(f.monster_kind.as_deref())) {
                Some(b) if h.class == "psyker" => h.blow(Some(b.combatant_id.clone())),
                Some(b) => h.kit_of(&b.combatant_id, &[Target::Enemy]),
                None => h.kit(&the_boss.combatant_id),
            },
            _ => h.strike(&the_boss.combatant_id),
        })),
    };
    let asleep = h.garden.then(|| wearing(mine, meld_proto::statuses::SPORED)).flatten();
    let wake = asleep.filter(|id| *id != h.me.combatant_id).map(|id| h.blow(Some(id)));
    let up_now = |f: &&Combatant| {
        let (n, of) = f.statuses.iter().find_map(|s| s.strip_prefix("courses:")?.split_once(':')).unwrap_or(("0", "1"));
        f.hp > 0 && n == of && f.gauge > 0.5
    };
    let sits_tight = h.serves && (h.has("held") || foes.iter().any(|f| up_now(&f)));
    let waiter = foes.iter().find(|f| f.hp > 0 && kind_of(f) == Some("waiter")).filter(|_| h.serves);
    let order = rescue.or(answer).or(wake).or_else(|| (h.braces || sits_tight).then_some(guard.clone())).or_else(|| down
        .and_then(|c| h.mend(c, true).or_else(|| h.drink(&["waking_salt", "quintessence"], c)))
        .or_else(|| (share(worst) < 0.6 && !all_in).then(|| h.mend(worst, false)).flatten())
        .or_else(|| {
            (share(worst) < 0.35).then(|| h.drink(&["bloom_salve", "mending_draught", "elixir"], worst)).flatten()
        })
        .or_else(|| {
            let big = boss || foes.iter().filter(|f| f.hp > 0).count() >= 3;
            if !(h.buffs && big && h.class != "psyker" && h.turn % 4 == 1) {
                return None;
            }
            let row = *h.rows(&[Target::Party]).first()?;
            Some((BattleActionKind::Skill, Some(row.key.to_string()), None, None))
        }))
        .unwrap_or_else(|| {
            if let Some(w) = waiter {
                return if !h.has("served") {
                    h.blow(Some(w.combatant_id.clone()))
                } else if weakest.combatant_id == w.combatant_id {
                    guard.clone()
                } else {
                    h.kit_of(&weakest.combatant_id, &[Target::Enemy])
                };
            }
            let nearly = |c: &Combatant| {
                let heat = c.statuses.iter().find_map(|s| s.strip_prefix("heat:")?.split_once(':'));
                heat.and_then(|(now, at)| Some(at.parse::<i32>().ok()? - now.parse::<i32>().ok()? <= 2)).unwrap_or(false)
            };
            if h.machines && foes.iter().any(|f| f.hp > 0 && nearly(f)) {
                h.attack(&weakest.combatant_id)
            } else {
                h.kit(&weakest.combatant_id)
            }
        });
    let order = if h.heeds { h.not_again(order, mine, foes) } else { order };
    let order = h.hands_off(order, worst, foes);
    let at_a_foe = match &order {
        (BattleActionKind::Attack, ..) | (BattleActionKind::Skill, None, ..) => true,
        (_, Some(k), ..) => {
            matches!(skills::target_of(k.rsplit(':').next().unwrap_or(k)), Target::Enemy | Target::AllEnemies)
        }
        _ => false,
    };
    if h.has("dread") && at_a_foe {
        // A blow clears dread from whoever takes it, and an ally may be swung at. With
        // nobody left who can act on the enemy it is the only way out of the fight.
        let friend = up.iter().find(|c| c.combatant_id != h.me.combatant_id && share(c) > 0.4);
        return match friend.filter(|_| up.iter().all(|c| dreads(c))) {
            Some(f) => h.attack(&f.combatant_id),
            None => guard,
        };
    }
    order
}

/// The account between runs: its Vault, and what its owner does in town.
struct Account {
    db: Db,
    uid: Uuid,
    keys: Vec<String>,
}

impl Account {
    async fn new(cell: &Cell) -> Self {
        let db = Db::connect("memory://", 4).await.expect("db");
        let uid = db.register("sim", &Uuid::now_v7().to_string()).await.expect("register").player_id;
        for (slot, key) in cell.party.iter().enumerate() {
            db.set_hero_class(uid, slot as i16, key).await.expect("class");
        }
        db.ensure_starter_gear(uid, cell.party.len() as i32).await.expect("starter gear");
        Account { db, uid, keys: cell.party.clone() }
    }

    async fn worn(&self) -> Vec<GearBonus> {
        self.db.equipped_gear_bonuses(self.uid, self.keys.len() as i32, &self.keys).await.expect("worn")
    }

    /// Wear the best of it, mend what is wearing out, and buy plain pieces for the gaps:
    /// a weapon first, then armour. What is left goes on potions for the next run.
    async fn outfit(&self, balance: &Balance) -> Vec<(String, i32)> {
        self.db.ensure_starter_gear(self.uid, self.keys.len() as i32).await.expect("starter gear");
        let dress = || async {
            for slot in 0..self.keys.len() as i32 {
                meld_api::dress_best(&self.db, balance, self.uid, slot, None).await.unwrap_or_else(|_| panic!("dress {slot}"));
            }
        };
        dress().await;
        for g in self.db.get_gear(self.uid).await.expect("gear") {
            if g.equipped_hero_slot.is_some() && g.max_durability * 2 < g.base_max_durability {
                let points = g.base_max_durability - g.max_durability;
                self.db.repair_gear(self.uid, g.gear_id, points, balance.forge.hand_repair_chits_per_point).await.expect("repair");
            }
        }
        for slot in ["main_hand", "chest", "head", "legs", "accessory", "off_hand"] {
            for (hero, key) in self.keys.iter().enumerate() {
                let class = equipment::class_from_key(key).expect("a class");
                if slot == "off_hand" && !equipment::has_off_hand(class) {
                    continue;
                }
                let piece = meld_world::shop_gear(balance, slot, key);
                let sum = |a: i32, d: i32, s: i32| a + d + s;
                let gear = self.db.get_gear(self.uid).await.expect("gear");
                let has = gear
                    .iter()
                    .filter(|g| g.equipped_hero_slot == Some(hero as i32) && g.slot == slot)
                    .map(|g| sum(g.atk_bonus, g.def_bonus, g.spd_bonus))
                    .max()
                    .unwrap_or(0);
                let price = balance.requisition.price(slot).expect("a price");
                if has < sum(piece.atk_bonus, piece.def_bonus, piece.spd_bonus) {
                    self.db
                        .forge_gear(self.uid, &[], price, &meld_api::crafted_row(&piece))
                        .await
                        .expect("requisition");
                }
            }
        }
        dress().await;
        let want = [("waking_salt", 1), ("bloom_salve", self.keys.len() as i32)];
        let mut carried = Vec::new();
        let (_, stored) = self.db.get_vault(self.uid).await.expect("vault");
        for (kind, qty) in stored.into_iter().filter(|(k, q)| *q > 0 && meld_proto::consumables::is_consumable(k)) {
            self.db.withdraw_material(self.uid, &kind, qty).await.expect("withdraw");
            carried.push((kind, qty));
        }
        for (kind, n) in want {
            let have: i32 = carried.iter().filter(|(k, _)| k == kind).map(|(_, q)| *q).sum();
            let price = balance.consumable.price(kind).expect("a price");
            for _ in have..n {
                if self.db.buy_from_vendor(self.uid, kind, 1, price).await.expect("apothecary") {
                    self.db.withdraw_material(self.uid, kind, 1).await.expect("withdraw");
                    carried.push((kind.to_string(), 1));
                }
            }
        }
        carried
    }
}

/// Play one sample of `cell`: every run it asks for, reported in order.
async fn sample(cell: &Cell, balance: &Arc<Balance>, arena: &Arena, n: usize) -> Vec<Report> {
    let mut s = hash_str(&cell.name) ^ (n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut seed = || splitmix_next(&mut s);
    let one = |gear: Vec<GearBonus>, carried, player, seed| {
        let (tx, rx) = mpsc::unbounded_channel();
        let (sim, _) = Sim::new(balance, arena, cell, player, (gear, carried), seed, tx).play();
        (sim, rx)
    };
    let tag = |mut r: Report, after| {
        r.n = n;
        r.after = after;
        r
    };
    let bare = vec![GearBonus::default(); cell.party.len()];
    match &cell.gear {
        Gear::AfterRuns(marks) => {
            let account = Account::new(cell).await;
            let earning = cell.earning.as_ref().unwrap_or(&cell.player);
            let mut out = Vec::new();
            for done in 0..=marks.iter().copied().max().unwrap_or(0) {
                let carried = account.outfit(balance).await;
                let worn = account.worn().await;
                if marks.contains(&done) {
                    out.push(tag(one(worn.clone(), carried.clone(), &cell.player, seed()).0.report, done));
                }
                let (mut sim, rx) = one(worn, carried, earning, seed());
                for mut b in sim.w.harvest_extractions(sim.now) {
                    b.player_id = account.uid.to_string();
                    bank_haul(&account.db, &b, 0).await;
                    let _ = sim.w.db_writes.send(DbWrite::BurnEphemeral(PID.into()));
                }
                drop(sim);
                run_db_writer(account.db.clone(), balance.clone(), meld_api::Dirty::new(), meld_api::Dirty::new(), readdress(rx, account.uid)).await;
            }
            out
        }
        gear => {
            let worn = match gear {
                Gear::Tier(t) => {
                    let classes: Vec<_> = cell.party.iter().filter_map(|k| equipment::class_from_key(k)).collect();
                    dress_for_dev(balance, &classes, bare, Some(*t))
                }
                _ if cell.drop.is_none() && *gear == Gear::None => Account::new(cell).await.worn().await,
                _ => bare,
            };
            let carried = (cell.salves > 0).then(|| ("bloom_salve".to_string(), cell.salves));
            vec![tag(one(worn, carried.into_iter().collect(), &cell.player, seed()).0.report, 0)]
        }
    }
}

/// The Vault's share of what a run wrote, addressed to the account it belongs to.
fn readdress(mut rx: mpsc::UnboundedReceiver<DbWrite>, uid: Uuid) -> mpsc::UnboundedReceiver<DbWrite> {
    let (tx, out) = mpsc::unbounded_channel();
    let me = uid.to_string();
    while let Ok(job) = rx.try_recv() {
        let job = match job {
            DbWrite::Death(_) => DbWrite::Death(me.clone()),
            DbWrite::HeroFalls(_, slot, falls) => DbWrite::HeroFalls(me.clone(), slot, falls),
            DbWrite::BurnEphemeral(_) => DbWrite::BurnEphemeral(me.clone()),
            _ => continue,
        };
        let _ = tx.send(job);
    }
    out
}

fn splitmix_next(s: &mut u64) -> u64 {
    *s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *s;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A whole small world for a delve to hang off, with nothing in it.
fn quiet_arena(balance: &Balance) -> Arena {
    let mut small = balance.clone();
    small.worldgen.area_count = 1;
    let mut arena = Arena::generate(&small, 909, false);
    arena.monsters.clear();
    arena
}

#[test]
#[ignore = "a measurement: needs SIM_PLAN"]
fn plan() {
    let path = std::env::var("SIM_PLAN").expect("SIM_PLAN names a plan");
    let cells: Vec<Cell> = serde_json::from_str(&std::fs::read_to_string(path).expect("plan")).expect("a plan");
    let threads = std::env::var("SIM_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    let out = Mutex::new(std::fs::File::create(std::env::var("SIM_OUT").expect("SIM_OUT")).expect("out"));
    let arena = quiet_arena(&balance_with(&BTreeMap::new()));
    let arenas: Vec<Arena> = (0..threads).map(|_| arena.clone()).collect();
    let work: Vec<(usize, usize)> =
        cells.iter().enumerate().flat_map(|(c, cell)| (0..cell.runs).map(move |n| (n, c))).collect();
    let balances: Vec<Arc<Balance>> = cells.iter().map(|c| Arc::new(balance_with(&c.set))).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for arena in arenas {
            let (work, cells, balances, next, out) = (&work, &cells, &balances, &next, &out);
            scope.spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("runtime");
                while let Some(&(n, c)) = work.get(next.fetch_add(1, Ordering::Relaxed)) {
                    for r in rt.block_on(sample(&cells[c], &balances[c], &arena, n)) {
                        use std::io::Write;
                        writeln!(out.lock().unwrap(), "{}", serde_json::to_string(&r).unwrap()).unwrap();
                    }
                }
            });
        }
    });
}

fn played(cell: &Cell) -> Vec<Report> {
    let balance = Arc::new(balance_with(&cell.set));
    let arena = quiet_arena(&balance);
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("runtime");
    (0..cell.runs).flat_map(|n| rt.block_on(sample(cell, &balance, &arena, n))).collect()
}

fn party_at(drop: &str, level: i32) -> Cell {
    Cell {
        name: "shape".into(),
        delve: "underfold".into(),
        party: ["explorer", "hunter", "resonant", "phoenix_guard"].map(String::from).to_vec(),
        drop: Some(drop.into()),
        level: Some(level),
        ..Cell::default()
    }
}

/// The share of 8 packs a party beats on `drop`'s floor before it falls.
fn packs_beaten(drop: &str, level: i32, gear: Gear) -> f64 {
    packs_beaten_by(Player::default(), drop, level, gear, 24)
}

fn packs_beaten_by(player: Player, drop: &str, level: i32, gear: Gear, runs: usize) -> f64 {
    const FIGHTS: u32 = 8;
    let cell = Cell { gear, player, runs, fights: Some(FIGHTS), ..party_at(drop, level) };
    let beaten: usize = played(&cell).iter().map(|r| r.fights.len() - usize::from(r.end == "died")).sum();
    beaten as f64 / (cell.runs as u32 * FIGHTS) as f64
}

/// The share of its HP a party has left after `boss`, over several fights; none if it fell.
fn left_by(boss: &str, depth: usize, moves: Moves) -> f64 {
    let fights = met(boss, depth, moves, 6);
    fights.iter().map(|f| f.hp_out).sum::<f64>() / fights.len() as f64
}

fn met(boss: &str, depth: usize, moves: Moves, runs: usize) -> Vec<BossFight> {
    let cell = Cell {
        party: ["explorer", "hunter", "resonant", "shifter"].map(String::from).to_vec(),
        player: Player { moves, ..Player::default() },
        runs,
        boss: Some(boss.into()),
        fights: Some(1),
        ..party_at(&format!("d{depth}:boss"), depth as i32 * 10 - 5)
    };
    let fights: Vec<BossFight> = played(&cell).into_iter().flat_map(|r| r.bosses).collect();
    assert_eq!(fights.len(), cell.runs, "{boss} was not met");
    fights
}

/// A lone hero, or a full party in epics, at one of the Sunken Garden's bosses.
fn garden_boss(depth: usize, level: i32, moves: Moves, party: &[&str], gear: Gear) -> Vec<Report> {
    let reports = played(&Cell {
        name: "garden".into(),
        delve: "sunken_garden".into(),
        party: party.iter().map(|c| c.to_string()).collect(),
        player: Player { moves, ..Player::default() },
        gear,
        runs: 10,
        drop: Some(format!("d{depth}:boss")),
        level: Some(level),
        fights: Some(1),
        salves: 3,
        ..Cell::default()
    });
    assert!(reports.iter().all(|r| r.bosses.len() == 1), "the boss was not met");
    reports
}

/// Nobody wins the garden's last fight, and nobody is kept in it for long.
#[test]
fn the_garden_s_last_fight_ends_every_party_soon_enough() {
    let four = ["explorer", "hunter", "resonant", "phoenix_guard"];
    for (party, level, gear) in [(&four[..1], 30, Gear::None), (&four[..], 30, Gear::None), (&four[..], 30, Gear::Tier(6))] {
        for r in garden_boss(6, level, Moves::Learns, party, gear) {
            let f = &r.bosses[0];
            assert!(!f.won && r.end == "died");
            assert!((20.0..120.0).contains(&f.secs), "{} heroes stood {:.0}s", party.len(), f.secs);
        }
    }
}

/// DG-126: whoever gets to the bottom of the garden from a new account has met everybody.
#[test]
fn a_new_player_who_reaches_the_last_fight_has_four_heroes() {
    let cell = Cell {
        name: "new".into(),
        delve: "sunken_garden".into(),
        party: vec!["explorer".into()],
        runs: 16,
        salves: 5,
        joins: true,
        ..Cell::default()
    };
    let runs = played(&cell);
    let there: Vec<&Report> = runs.iter().filter(|r| r.bosses.iter().any(|b| b.depth == 6)).collect();
    let ends: Vec<(&str, usize)> = runs.iter().map(|r| (r.end, r.bosses.len())).collect();
    assert_eq!(there.len(), runs.len(), "nobody dies on the way (DG-180): {ends:?}");
    for r in there {
        let came: Vec<(&str, usize, bool)> = r.joined.iter().map(|(c, d, f)| (c.as_str(), *d, *f)).collect();
        assert_eq!(came, [("resonant", 3, true), ("hunter", 4, true), ("shifter", 5, false)]);
    }
}

/// DG-189: a new player is alone until floor 3's boss, and being surrounded there is a lesson.
#[test]
fn a_lone_new_player_stands_up_to_the_first_two_floors() {
    let to_floor_three = |player: Player| {
        played(&Cell {
            name: "alone".into(),
            delve: "sunken_garden".into(),
            party: vec!["explorer".into()],
            player,
            runs: 32,
            salves: 5,
            joins: true,
            stop_after: Some(3),
            ..Cell::default()
        })
    };
    let runs = to_floor_three(Player::default());
    let knocked_down = |r: &&Report| r.floors.iter().any(|f| f.depth <= 2 && f.rescues > 0);
    let down = runs.iter().filter(knocked_down).count();
    assert!(down <= 1, "{down} of {} were knocked down before floor 3", runs.len());
    let runs = to_floor_three(on_auto(Stance::Steady));
    let most = runs.iter().flat_map(|r| &r.floors).map(|f| f.rescues).max().unwrap_or(0);
    assert!(most <= 4, "auto-battle was stood up {most} times on one floor");
}

/// AD-8: what a boss's move asks has to be worth doing.
#[test]
fn leaving_a_boss_s_move_unanswered_costs_more_than_answering_it() {
    let def = meld_dungeon_content::by_name("underfold").expect("a delve");
    let tiers = def.boss_tiers.iter().enumerate();
    let drawn = tiers.flat_map(|(t, bosses)| bosses.iter().map(move |b| (b.as_str(), (t + 1) * 2)));
    for (boss, depth) in drawn.chain([("ashenleviathan", 10)]).filter(|(b, _)| *b != "miredrowned") {
        let (heeded, unheeded) = (left_by(boss, depth, Moves::Answers), left_by(boss, depth, Moves::Ignores));
        assert!(heeded > unheeded, "{boss}: {heeded:.2} of the party's HP left, against {unheeded:.2} unanswered");
    }
}

/// DG-94: the flood asks a turn of every hero, so it pays in fights won.
#[test]
fn guarding_against_the_flood_pays() {
    let won = |moves| met("miredrowned", 8, moves, 32).iter().filter(|f| f.won).count();
    let (guarded, ignored) = std::thread::scope(|s| {
        let guarded = s.spawn(|| won(Moves::Answers));
        let ignored = won(Moves::Ignores);
        (guarded.join().expect("a sample"), ignored)
    });
    assert!(guarded > ignored, "{guarded} of 32 won by guarding, {ignored} by ignoring it");
}

/// DG-67: the turn bar is worth reading.
#[test]
fn playing_the_turn_bar_beats_ignoring_it() {
    let beaten = |bar| {
        ["d3", "d6", "d9"].into_iter().zip([20, 48, 78]).fold(0.0, |sum, (drop, level)| {
            let player = Player { bar, ..Player::default() };
            sum + packs_beaten_by(player, drop, level, Gear::None, 12)
        })
    };
    let (played, ignored) = (beaten(true), beaten(false));
    assert!(played > ignored, "{played:.2} of three floors' packs, against {ignored:.2} ignoring it");
}

/// TX-3, TX-5: each way of playing on auto is best at what it is for, all of them beat swinging,
/// and somebody paying attention beats them all.
#[test]
fn every_stance_is_good_at_its_own_thing_and_none_beats_paying_attention() {
    let ways = [on_auto(Stance::AllOut), on_auto(Stance::Steady), on_auto(Stance::Careful), on_auto(Stance::Save)];
    let swings = Player { swings: true, ..on_auto(Stance::Steady) };
    let parties = [["explorer", "hunter", "resonant", "phoenix_guard"], ["smithwright", "keeper", "iron_hull", "rift_knight"]];
    let play = |player: Player| {
        let mut all = Vec::new();
        for (party, (drop, level)) in parties.iter().zip([("d3", 20), ("d6", 48)]) {
            let party = party.map(String::from).to_vec();
            all.extend(played(&Cell { party, player: player.clone(), runs: 30, fights: Some(8), salves: 6, ..party_at(drop, level) }));
        }
        let fights: Vec<_> = all.iter().flat_map(|r| r.fights.iter()).collect();
        let each = |f: fn(&(f64, f64, u32)) -> f64| fights.iter().map(|x| f(x)).sum::<f64>() / fights.len() as f64;
        let beaten = fights.len() - all.iter().filter(|r| r.end == "died").count();
        let drunk = f64::from(all.iter().map(|r| r.drunk).sum::<u32>()) / fights.len() as f64;
        assert_eq!(all.iter().map(|r| r.refused).sum::<u32>(), 0);
        // Of the fights it came through: whether it fell in the last is chance, and hid the rest.
        let through: Vec<f64> = fights.iter().map(|f| f.0).filter(|&hp| hp > 0.0).collect();
        let healthy = through.iter().sum::<f64>() / through.len() as f64;
        (beaten, healthy, each(|f| f.1), drunk)
    };
    let (ways, swings, person) = std::thread::scope(|s| {
        let ways = ways.map(|p| s.spawn(|| play(p)));
        let swings = s.spawn(|| play(swings));
        let person = play(Player::default());
        (ways.map(|w| w.join().expect("a sample")), swings.join().expect("a sample"), person)
    });
    println!("{ways:.2?}\nswings {swings:.2?}\nperson {person:.2?}");
    let [all_out, steady, careful, save] = ways;
    assert!(ways.iter().all(|w| w.0 > swings.0 && w.0 * 20 <= person.0 * 21));
    assert!(careful.1 > all_out.1, "Careful keeps the party healthier");
    assert!(all_out.2 < careful.2, "All out is over sooner");
    assert!(save.3 < steady.3 && save.3 < careful.3, "Save strength keeps the bottles");
}

/// DG-93: creature health outgrows an ungeared party between these two floors.
#[test]
fn a_fight_on_the_second_floor_does_not_drag() {
    let typical = |drop: &str, level: i32| {
        let cell = Cell { runs: 8, fights: Some(6), ..party_at(drop, level) };
        let mut secs: Vec<f64> = played(&cell).iter().flat_map(|r| r.fights.iter().map(|f| f.1)).collect();
        secs.sort_by(f64::total_cmp);
        secs[secs.len() / 2]
    };
    let (first, second) = (typical("d1", 5), typical("d2", 12));
    println!("{first:.0}s then {second:.0}s");
    assert!(second < 2.4 * first, "{first:.0}s a fight on the first floor, {second:.0}s on the second");
}

/// AD-8 / DG-11: a player's first, ungeared runs are the hardest. Deeper is harder for a
/// party wearing nothing, give or take a few points, and gear is what answers it. Order only:
/// the rates are tuned.
#[test]
fn deeper_is_harder_ungeared_and_gear_answers_it() {
    let (shallow, deep) = (packs_beaten("d3", 20, Gear::None), packs_beaten("d9", 78, Gear::None));
    let dressed = packs_beaten("d9", 78, Gear::Tier(6));
    assert!(shallow + 0.05 > deep, "ungeared, the ninth floor ({deep:.2}) is no harder than the third ({shallow:.2})");
    assert!(dressed > deep, "on the ninth floor gear ({dressed:.2}) is worth nothing over none ({deep:.2})");
}

/// DG-200: a party of the floor's own level runs the rabbit down four times and lives to meet what
/// it was, and that is a fight it can lose.
#[test]
fn a_party_runs_the_rabbit_down_and_meets_what_it_was() {
    let reports = played(&Cell {
        name: "warren".into(),
        delve: "rabbit_run".into(),
        party: ["explorer", "hunter", "resonant", "phoenix_guard"].map(String::from).to_vec(),
        drop: Some("d1".into()),
        level: Some(26),
        runs: 6,
        fights: Some(5),
        ..Cell::default()
    });
    for r in &reports {
        println!("{} after {} fights, {:?}, traps {}, {:?}, {:?}", r.end, r.fights.len(), r.cause, r.traps_sprung, r.fights, r.bosses);
    }
    let met = reports.iter().filter(|r| r.bosses.iter().any(|b| b.boss == "hindmost")).count();
    assert!(met >= 4, "{met} of {} met it", reports.len());
}

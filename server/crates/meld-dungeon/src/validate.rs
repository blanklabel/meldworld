//! Semantic + solvability checks over a parsed [`DungeonDef`].
//!
//! The headline check is **solvability**: a bounded fixpoint search proving that
//! *some* order of operations a party can perform opens every barrier on a route
//! from the entrance to an exit, across the whole floor stack. Because a dungeon
//! is a committed space (no Town Portal — design §4), an unsolvable dungeon would
//! be a trap with no way out, so this is a hard gate. See `docs/proposals/dungeons.md`.

use std::collections::{BTreeMap, HashSet, VecDeque};

use crate::error::DungeonError;
use crate::model::*;

/// Run every check; empty `Vec` means the dungeon is well-formed and solvable.
pub fn validate(d: &DungeonDef) -> Vec<DungeonError> {
    let mut errs = Vec::new();
    structural(d, &mut errs);
    placements(d, &mut errs);
    references(d, &mut errs);
    sequences(d, &mut errs);
    negations(d, &mut errs);
    timers(d, &mut errs);
    stairs(d, &mut errs);
    teleporters(d, &mut errs);
    goals(d, &mut errs);
    boss_tiers(d, &mut errs);
    crate::arena::check(d, &mut errs);
    shops(d, &mut errs);
    floor_levels(d, &mut errs);
    traps(d, &mut errs);
    skins(d, &mut errs);
    echoes(d, &mut errs);
    rails(d, &mut errs);
    growths(d, &mut errs);
    banquets(d, &mut errs);
    chases(d, &mut errs);
    // Only attempt the solvability search once the graph is well-formed; a
    // dangling reference or unpaired stair would make it meaningless.
    if errs.is_empty() {
        if let Err(e) = solvable(d) {
            errs.push(e);
        } else if let Err(e) = no_closing_can_strand(d) {
            errs.push(e);
        }
    }
    errs
}

/// DG-34: a boss ladder only means something on a drawn delve, every tier has to hold a
/// boss, and a boss stands in one tier only, or the ladder says two things about it.
fn boss_tiers(d: &DungeonDef, errs: &mut Vec<DungeonError>) {
    for (boss, pct) in &d.boss_hp_percent {
        if *pct == 0 || !d.boss_tiers.iter().flatten().any(|b| b == boss) {
            errs.push(DungeonError::BadTable {
                id: "boss_hp_percent".into(),
                reason: format!("{boss} = {pct}: it wants a size above 0 for a boss of `boss_tiers`"),
            });
        }
    }
    if d.boss_tiers.is_empty() {
        return;
    }
    let bad = |reason: String| DungeonError::BadTable { id: "boss_tiers".into(), reason };
    if !d.drawn {
        errs.push(bad("only a drawn delve draws its bosses".into()));
    }
    let mut seen = HashSet::new();
    for (tier, bosses) in d.boss_tiers.iter().enumerate() {
        if bosses.is_empty() {
            errs.push(bad(format!("tier {tier} holds no boss")));
        }
        for b in bosses {
            if !seen.insert(b.as_str()) {
                errs.push(bad(format!("{b:?} stands in more than one tier")));
            }
        }
    }
}

fn structural(d: &DungeonDef, errs: &mut Vec<DungeonError>) {
    // DG-11: a floor's level range has to be a range, and a delve has to state one on
    // every floor, because that range is the whole of its difficulty.
    for (floor, g) in d.grids.iter().enumerate() {
        match g.levels {
            Some([lo, hi]) if lo == 0 || hi < lo => {
                errs.push(DungeonError::BadLevels { floor, reason: format!("[{lo}, {hi}] is not a range") })
            }
            None if d.delve && !g.shop => errs.push(DungeonError::BadLevels {
                floor,
                reason: "every floor of a delve needs `levels`".into(),
            }),
            _ => {}
        }
    }
    match d.entrances.len() {
        1 => {
            if d.entrances[0].floor != 0 {
                errs.push(DungeonError::EntranceFloor { floor: d.entrances[0].floor });
            }
        }
        n => errs.push(DungeonError::EntranceCount { found: n }),
    }
    if d.exits.is_empty() {
        errs.push(DungeonError::ExitCount { found: 0 });
    }
}

/// The highest level a hero can reach (CANON's level cap).
const MAX_LEVEL: u32 = 255;

/// The pseudo-barrier the solvability search uses for a floor's gated way on.
fn goal_gate(floor: usize) -> Id {
    format!("goal:{floor}")
}

/// A shop floor is a safe stop (DG-33): a vendor, nothing to fight and nothing to do but
/// buy and go on. A vendor stands nowhere else.
fn shops(d: &DungeonDef, errs: &mut Vec<DungeonError>) {
    for p in &d.placements {
        let kind = d.objects.get(&p.id);
        let shop = d.grids.get(p.floor).is_some_and(|g| g.shop);
        let bad = |reason: &str| DungeonError::BadShop { floor: p.floor, reason: reason.into() };
        match kind {
            Some(ObjectKind::Vendor(_)) if !shop => errs.push(bad("a vendor stands only on a shop floor")),
            Some(ObjectKind::Spawn { .. } | ObjectKind::Boss { .. }) if shop => {
                errs.push(bad("a shop floor is safe, so nothing fights on it"))
            }
            _ => {}
        }
    }
    for (floor, g) in d.grids.iter().enumerate().filter(|(_, g)| g.shop) {
        let bad = |reason: &str| DungeonError::BadShop { floor, reason: reason.into() };
        if g.goals.any() {
            errs.push(bad("a shop floor has no goal"));
        }
        let vendors =
            d.placements.iter().any(|p| p.floor == floor && matches!(d.objects.get(&p.id), Some(ObjectKind::Vendor(_))));
        if !vendors {
            errs.push(bad("a shop floor needs a vendor"));
        }
    }
}

/// DG-35: a floor of several levels is judged at its last, so the levels above it carry
/// no goal and no boss, and a shop is a stop of its own rather than a level of a floor.
fn floor_levels(d: &DungeonDef, errs: &mut Vec<DungeonError>) {
    for (floor, g) in d.grids.iter().enumerate() {
        let bad = |reason: &str| DungeonError::BadLevel { floor, reason: reason.into() };
        let below = d.grids.get(floor + 1).is_some_and(|n| n.continues);
        if g.continues && (floor == 0 || g.shop || d.grids[floor - 1].shop) {
            errs.push(bad("only a floor's lower levels continue it, and a shop is never one"));
        }
        if below && (g.goals.any() || d.bosses_on(floor).next().is_some()) {
            errs.push(bad("a floor's goal and boss stand on its last level"));
        }
    }
}

/// A floor's goals must be ones a party can meet (DG-13, CANON D26). Only what can be
/// shown impossible is refused; whether a party levels fast enough is for play to say.
fn goals(d: &DungeonDef, errs: &mut Vec<DungeonError>) {
    for (floor, g) in d.grids.iter().enumerate() {
        let goals = g.goals;
        let bad = |reason: &str| DungeonError::BadGoal { floor, reason: reason.into() };
        if !goals.any() {
            continue;
        }
        if g.aside_of.is_none() && d.way_on(floor).next().is_none() {
            errs.push(bad("the floor has no stair down or exit for a goal to open"));
        }
        if goals.beat_boss && d.bosses_on(floor).next().is_none() {
            errs.push(bad("beat_boss, but no boss is placed on the floor"));
        }
        if goals.beat_boss && d.last_stand(floor) {
            errs.push(bad("beat_boss, but its boss cannot be beaten"));
        }
        if goals.time_limit == Some(0) {
            errs.push(bad("time_limit must be at least one second"));
        }
        if goals.survive == Some(0) {
            errs.push(bad("survive must be at least one second"));
        }
        let packs = || {
            d.placements
                .iter()
                .any(|p| p.floor == floor && matches!(d.objects.get(&p.id), Some(ObjectKind::Spawn { .. })))
        };
        if goals.survive.is_some() && !packs() {
            errs.push(bad("survive, but the floor has no packs to send"));
        }
        if goals.survive.is_some() && goals.time_limit.is_some() {
            errs.push(bad("survive and time_limit would share one clock"));
        }
        if goals.hunt_elites && !packs() {
            errs.push(bad("hunt_elites, but the floor has no packs for an elite to lead"));
        }
        if goals.hunt_elites && goals.survive.is_some() {
            errs.push(bad("hunt_elites and survive: a hold stands beaten packs back up"));
        }
        match goals.reach_level {
            Some(l) if l == 0 || l > MAX_LEVEL => {
                errs.push(bad(&format!("reach_level {l} is outside 1..={MAX_LEVEL}")))
            }
            Some(l) if l > 1 => {
                let fights = d.placements.iter().any(|p| {
                    p.floor <= floor
                        && matches!(d.objects.get(&p.id), Some(ObjectKind::Spawn { .. } | ObjectKind::Boss { .. }))
                });
                if !fights {
                    errs.push(bad(&format!("reach_level {l}, but there is nothing to fight on or above the floor")));
                }
            }
            _ => {}
        }
    }
}

/// A floor's time limit must leave time to walk to its way on, through its bosses when
/// it must beat them: refused when even the shortest walk at `tiles_per_sec` overruns
/// it. The walk is a lower bound (every barrier open, any step diagonal), so a limit
/// this lets through may still be hard, never impossible on distance alone.
pub fn check_time_limits(d: &DungeonDef, tiles_per_sec: f64) -> Vec<DungeonError> {
    let mut errs = Vec::new();
    for (floor, g) in d.grids.iter().enumerate() {
        let Some(limit) = g.goals.time_limit else { continue };
        if let Some(cells) = fastest_walk(d, floor) {
            let secs = cells as f64 / tiles_per_sec.max(f64::EPSILON);
            if secs > limit as f64 {
                errs.push(DungeonError::BadGoal {
                    floor,
                    reason: format!(
                        "time_limit {limit}s is shorter than the fastest walk to the way on (about {}s)",
                        secs.ceil()
                    ),
                });
            }
        }
    }
    errs
}

/// The fewest cells a party walks from arriving on `floor` to its way on, past every boss
/// its goals ask for. `None` when the way on cannot be reached.
pub fn fastest_walk(d: &DungeonDef, floor: usize) -> Option<usize> {
    let g = d.grids.get(floor)?;
    let arrivals: Vec<(usize, usize)> = if floor == 0 {
        d.entrances.iter().filter(|e| e.floor == 0).map(|e| (e.x, e.y)).collect()
    } else {
        d.placements
            .iter()
            .filter(|p| {
                p.floor == floor
                    && p.dir == Some(StairDir::Up)
                    && matches!(d.objects.get(&p.id), Some(ObjectKind::Stair))
            })
            .map(|p| (p.x, p.y))
            .collect()
    };
    let way_on: Vec<(usize, usize)> = d.way_on(floor).collect();
    let bosses: Vec<(usize, usize)> = if g.goals.beat_boss {
        d.bosses_on(floor)
            .filter_map(|id| d.placements_of(id).next())
            .map(|p| (p.x, p.y))
            .collect()
    } else {
        Vec::new()
    };
    let to_way_on = |from: (usize, usize)| -> Option<usize> {
        let dist = walk_distances(g, from);
        way_on.iter().filter_map(|c| dist.get(c).copied()).min()
    };
    arrivals
        .iter()
        .filter_map(|&a| {
            if bosses.is_empty() {
                return to_way_on(a);
            }
            let from_a = walk_distances(g, a);
            bosses.iter().map(|&b| Some(from_a.get(&b)? + to_way_on(b)?)).collect::<Option<Vec<_>>>()?.into_iter().max()
        })
        .min()
}

/// Steps from `from` to every floor cell of `g`, moving to any of the eight neighbours.
fn walk_distances(g: &Grid, from: (usize, usize)) -> std::collections::HashMap<(usize, usize), usize> {
    let mut dist = std::collections::HashMap::new();
    let mut q = VecDeque::new();
    dist.insert(from, 0);
    q.push_back(from);
    while let Some((x, y)) = q.pop_front() {
        let here = dist[&(x, y)];
        for (dx, dy) in [(-1i64, -1i64), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
            let (nx, ny) = (x as i64 + dx, y as i64 + dy);
            if nx < 0 || ny < 0 || nx as usize >= g.width || ny as usize >= g.height {
                continue;
            }
            let n = (nx as usize, ny as usize);
            if g.at(n.0, n.1).tile == Tile::Floor && !dist.contains_key(&n) {
                dist.insert(n, here + 1);
                q.push_back(n);
            }
        }
    }
    dist
}

/// Cells round a way in or out that a delve keeps free of traps.
const TRAP_CLEAR_OF_DOOR: usize = 5;
/// The same round a boss, wide enough for the largest arena.
const TRAP_CLEAR_OF_BOSS: usize = 13;

/// Delves only: an ordinary dungeon may still build a corridor out of a trap.
fn traps(d: &DungeonDef, errs: &mut Vec<DungeonError>) {
    if !d.delve {
        return;
    }
    let apart = |a: &Placement, b: &Placement| a.x.abs_diff(b.x).max(a.y.abs_diff(b.y));
    for (floor, g) in d.grids.iter().enumerate() {
        let mut bad = |reason: String| errs.push(DungeonError::BadTrap { floor, reason });
        let mut traps: Vec<&Placement> = d.traps_on(floor).collect();
        if let Some(n) = g.traps.filter(|n| *n > traps.len()) {
            bad(format!("asks for {n} and has {} places for one", traps.len()));
        }
        traps.extend(d.drips_on(floor));
        let kind_of = |p: &Placement| d.objects.get(&p.id);
        let doors: Vec<&Placement> = d.entrances.iter().chain(&d.exits).filter(|p| p.floor == floor).collect();
        let objects: Vec<&Placement> = d.placements.iter().filter(|p| p.floor == floor).collect();
        for t in &traps {
            let crowds = |p: &&Placement| match kind_of(p) {
                Some(ObjectKind::Boss { .. }) => apart(t, p) <= TRAP_CLEAR_OF_BOSS,
                Some(ObjectKind::Stair) => apart(t, p) <= TRAP_CLEAR_OF_DOOR,
                _ => false,
            };
            if let Some(p) = objects.iter().find(|p| crowds(p)) {
                bad(format!("the one at ({}, {}) is too near {:?}", t.x, t.y, p.id));
            }
            if doors.iter().any(|p| apart(t, p) <= TRAP_CLEAR_OF_DOOR) {
                bad(format!("the one at ({}, {}) is at a way in or out", t.x, t.y));
            }
        }
        let ends: Vec<(usize, usize)> = doors
            .iter()
            .chain(objects.iter().filter(|p| !matches!(kind_of(p), Some(ObjectKind::Trap { .. } | ObjectKind::Drip))))
            .map(|p| (p.x, p.y))
            .collect();
        let Some(&from) = ends.first().filter(|_| !traps.is_empty()) else { continue };
        let rigged: HashSet<(usize, usize)> = traps
            .iter()
            .flat_map(|t| (t.y.saturating_sub(1)..=t.y + 1).flat_map(move |y| (t.x.saturating_sub(1)..=t.x + 1).map(move |x| (x, y))))
            .collect();
        let (open, clear) = (reach(g, from, &HashSet::new()), reach(g, from, &rigged));
        if let Some((x, y)) = ends.into_iter().find(|c| open.contains(c) && !clear.contains(c)) {
            bad(format!("they stand on the only way to ({x}, {y})"));
        }
    }
}

/// A skin is only a way through if something keeps walking through it: a boss for the slimes
/// to go home to, or both of a floor's lumps, and what they lead to.
fn skins(d: &DungeonDef, errs: &mut Vec<DungeonError>) {
    for floor in 0..d.grids.len() {
        let on = |want: fn(&ObjectKind) -> bool| d.placements.iter().filter(|p| p.floor == floor && d.objects.get(&p.id).is_some_and(want)).count();
        let mut bad = |reason: &str| errs.push(DungeonError::BadTable { id: format!("skin on floor {floor}"), reason: reason.into() });
        if on(|k| matches!(k, ObjectKind::Skin { plum: false })) > 0 && d.bosses_on(floor).next().is_none() {
            bad("nothing on the floor is worth going home to");
        }
        let lumps = (on(|k| matches!(k, ObjectKind::Lump { red: true })), on(|k| matches!(k, ObjectKind::Lump { red: false })));
        let plum = on(|k| matches!(k, ObjectKind::Skin { plum: true })) > 0;
        if lumps != if plum { (1, 1) } else { (0, 0) } {
            bad("a plum skin and one lump of each color come together");
        }
        if plum && on(|k| matches!(k, ObjectKind::Chest { .. })) == 0 {
            bad("a plum skin with no chest behind it");
        }
    }
}

/// Whatever opens a seal is on this side of it, and nobody is shut in past a broken bridge.
fn echoes(d: &DungeonDef, errs: &mut Vec<DungeonError>) {
    for (floor, g) in d.grids.iter().enumerate() {
        let all = |want: &dyn Fn(&ObjectKind) -> bool| -> Vec<(usize, usize)> {
            d.placements.iter().filter(|p| p.floor == floor && d.objects.get(&p.id).is_some_and(want)).map(|p| (p.x, p.y)).collect()
        };
        let ring_of = |k: &ObjectKind| match k {
            ObjectKind::Twin { ring } | ObjectKind::Seal { ring } => Some(*ring),
            _ => None,
        };
        let mut rings: Vec<u8> = d.placements.iter().filter(|p| p.floor == floor).filter_map(|p| ring_of(d.objects.get(&p.id)?)).collect();
        rings.sort_unstable();
        rings.dedup();
        let (span, bells) = (all(&|k| *k == ObjectKind::Span), all(&|k| *k == ObjectKind::Bell));
        if rings.is_empty() && span.is_empty() && bells.is_empty() {
            continue;
        }
        let mut bad = |reason: String| errs.push(DungeonError::BadTable { id: format!("echoes on floor {floor}"), reason });
        let ways_in = d.placements.iter().filter(|p| p.floor == floor && p.dir == Some(StairDir::Up)).map(|p| (p.x, p.y));
        let Some(from) = d.entrances.iter().filter(|p| p.floor == floor).map(|p| (p.x, p.y)).chain(ways_in).next() else {
            bad("no way in to walk from".into());
            continue;
        };
        for &ring in &rings {
            let mut shut: HashSet<(usize, usize)> = all(&|k| matches!(k, ObjectKind::Seal { ring: r } if *r >= ring)).into_iter().collect();
            if !shut.iter().any(|&(x, y)| g.at(x, y).object.as_ref().and_then(|id| d.objects.get(id)) == Some(&ObjectKind::Seal { ring })) {
                bad(format!("the twins of ring {ring} open nothing"));
            }
            shut.extend(&span);
            let near = reach(g, from, &shut);
            let twins = all(&|k| *k == ObjectKind::Twin { ring });
            if twins.len() != 2 || twins.iter().any(|t| !near.contains(t)) {
                bad(format!("ring {ring} needs two twins that can be walked to before it opens"));
            }
        }
        let near = reach(g, from, &span.iter().copied().collect());
        let (here, there): (Vec<(usize, usize)>, Vec<_>) = bells.into_iter().partition(|b| near.contains(b));
        if !(span.is_empty() && here.is_empty() && there.is_empty()) && (here.is_empty() || there.is_empty()) {
            bad("a broken bridge needs a bell on each side of it".into());
        }
        let far = there.first().map(|b| reach(g, *b, &span.iter().copied().collect())).unwrap_or_default();
        for p in d.placements.iter().filter(|p| p.floor == floor && far.contains(&(p.x, p.y))) {
            if !matches!(d.objects.get(&p.id), Some(ObjectKind::Bell | ObjectKind::Chest { .. })) {
                bad(format!("{:?} is past the bridge, where only a chest may be", p.id));
            }
        }
    }
}

/// Cells round a way in or a boss that a train keeps off.
const RAIL_CLEAR: usize = 3;

/// A railway runs over open floor from one tunnel to another, every set of points on it can be
/// worked, and it leads to its buffer.
fn rails(d: &DungeonDef, errs: &mut Vec<DungeonError>) {
    for (floor, g) in d.grids.iter().enumerate() {
        let here: Vec<(&Placement, &ObjectKind)> = d.placements.iter().filter(|p| p.floor == floor).filter_map(|p| Some((p, d.objects.get(&p.id)?))).collect();
        let mut bad = |reason: String| errs.push(DungeonError::BadTable { id: format!("rail on floor {floor}"), reason });
        let all = |want: ObjectKind| here.iter().filter(move |(_, k)| **k == want).map(|(p, _)| *p);
        if g.rail.is_empty() {
            if let Some(p) = [ObjectKind::Points, ObjectKind::Buffer, ObjectKind::Lamp].into_iter().find_map(|k| all(k).next()) {
                bad(format!("{:?} has no railway", p.id));
            }
        } else {
            let mut worked: Vec<&Id> = g.rail.iter().filter_map(|t| t.points.as_ref()).map(|(id, ..)| id).collect();
            worked.sort();
            let mut levers: Vec<&Id> = all(ObjectKind::Points).map(|p| &p.id).collect();
            levers.sort();
            if worked != levers {
                bad(format!("its points are {worked:?} and the levers for them {levers:?}"));
            }
            for t in &g.rail {
                let end = t.line[t.line.len() - 1];
                if let Some((_, a, b)) = &t.points {
                    if [a, b].into_iter().any(|n| g.rail[*n].line[0] != end) {
                        bad(format!("what the points at {end:?} lead to does not start there"));
                    }
                }
                if let Some(c) = t.line.iter().find(|&&(x, y)| x >= g.width || y >= g.height || g.at(x, y).tile != Tile::Floor) {
                    bad(format!("it runs off the floor at {c:?}"));
                }
            }
            let track: HashSet<(usize, usize)> = g.rail.iter().flat_map(|t| t.line.iter().copied()).collect();
            let near = |p: &Placement, by: usize| track.iter().any(|&(x, y)| p.x.abs_diff(x).max(p.y.abs_diff(y)) <= by);
            for (p, k) in &here {
                match k {
                    ObjectKind::Buffer | ObjectKind::Gate { .. } => {}
                    ObjectKind::Boss { .. } | ObjectKind::Stair if near(p, RAIL_CLEAR) => bad(format!("a train passes too near {:?}", p.id)),
                    _ if near(p, 0) => bad(format!("{:?} is on the track", p.id)),
                    _ => {}
                }
            }
            if d.entrances.iter().chain(&d.exits).any(|p| p.floor == floor && near(p, RAIL_CLEAR)) {
                bad("a train passes too near a way in or out".into());
            }
            if all(ObjectKind::Buffer).count() > 1 || all(ObjectKind::Buffer).any(|p| d.worked_by(&p.id).is_empty()) {
                bad("a buffer has to be somewhere the points can send a train".into());
            }
        }
        let (boxes, signals) = (all(ObjectKind::SignalBox).count(), all(ObjectKind::Signal).count());
        if boxes > 1 || (boxes == 1) != (signals >= 2) {
            bad("a signal box and two or more signals come together".into());
        }
    }
}

/// Cells round a way in or a boss that no cap breathes on.
const CAPS_CLEAR: usize = 3;

/// A root has a heart and beds to feed it, and a dark growth has a light to carry to it and
/// something behind it. That the way on needs neither a softbed nor the dark is `solvable`'s.
fn growths(d: &DungeonDef, errs: &mut Vec<DungeonError>) {
    for (floor, g) in d.grids.iter().enumerate() {
        let on = |want: ObjectKind| d.placements.iter().filter(move |p| p.floor == floor && d.objects.get(&p.id) == Some(&want));
        let mut bad = |reason: String| errs.push(DungeonError::BadTable { id: format!("growth on floor {floor}"), reason });
        let (hearts, beds) = (on(ObjectKind::Heart).count(), on(ObjectKind::Bed).count());
        if hearts > 1 || (hearts == 1) != (beds >= 2) {
            bad("a heart and two or more beds come together".into());
        }
        let near = |p: &Placement| on(ObjectKind::Cap).any(|c| c.x.abs_diff(p.x).max(c.y.abs_diff(p.y)) <= CAPS_CLEAR);
        let arrivals = d.entrances.iter().chain(&d.exits).filter(|p| p.floor == floor);
        let kept = d.placements.iter().filter(|p| p.floor == floor && matches!(d.objects.get(&p.id), Some(ObjectKind::Boss { .. } | ObjectKind::Stair)));
        if let Some(p) = arrivals.chain(kept).find(|p| near(p)) {
            bad(format!("a cap breathes too near {:?}", p.id));
        }
        let (dark, glows) = (on(ObjectKind::Dark).count(), on(ObjectKind::Glow).count());
        if (dark > 0) != (glows > 0) {
            bad("a dark growth and a glowing cap come together".into());
        }
        let Some(glow) = on(ObjectKind::Glow).next() else { continue };
        let shut: HashSet<(usize, usize)> = on(ObjectKind::Dark).map(|p| (p.x, p.y)).collect();
        let lit = reach(g, (glow.x, glow.y), &shut);
        let behind = |p: &&Placement| !lit.contains(&(p.x, p.y));
        let chest = |p: &&Placement| matches!(d.objects.get(&p.id), Some(ObjectKind::Chest { .. }));
        if !d.placements.iter().filter(|p| p.floor == floor).filter(chest).any(|p| behind(&p)) {
            bad("a dark growth with no chest behind it".into());
        }
    }
}

/// The fewest cells walked from cutting a first bed on `floor` to cutting the last of them.
pub fn bed_round(d: &DungeonDef, floor: usize) -> Option<usize> {
    let g = d.grids.get(floor)?;
    let at = |want: ObjectKind| d.placements.iter().filter(move |p| p.floor == floor && d.objects.get(&p.id) == Some(&want)).map(|p| (p.x, p.y));
    let beds: Vec<(usize, usize)> = at(ObjectKind::Bed).collect();
    let shut = walls_of(d, floor);
    let far: Vec<_> = beds.iter().map(|b| steps_round(g, *b, &shut)).collect();
    fn walk(at: usize, left: &[usize], leg: &dyn Fn(usize, usize) -> Option<usize>) -> Option<usize> {
        if left.is_empty() {
            return Some(0);
        }
        left.iter()
            .filter_map(|&n| {
                let rest: Vec<usize> = left.iter().copied().filter(|m| *m != n).collect();
                Some(leg(at, n)? + walk(n, &rest, leg)?)
            })
            .min()
    }
    let leg = |a: usize, b: usize| far[a].get(&beds[b]).copied();
    (0..beds.len()).filter_map(|i| walk(i, &(0..beds.len()).filter(|n| *n != i).collect::<Vec<_>>(), &leg)).min()
}

/// The cells walked from the nearest glowing cap on `floor` to its dark growth.
pub fn glow_walk(d: &DungeonDef, floor: usize) -> Option<usize> {
    let g = d.grids.get(floor)?;
    let at = |want: ObjectKind| d.placements.iter().filter(move |p| p.floor == floor && d.objects.get(&p.id) == Some(&want)).map(|p| (p.x, p.y));
    let shut = walls_of(d, floor);
    let edge = |far: &std::collections::HashMap<(usize, usize), usize>| {
        at(ObjectKind::Dark).flat_map(|(x, y)| [(x + 1, y), (x.wrapping_sub(1), y), (x, y + 1), (x, y.wrapping_sub(1))]).filter_map(|c| far.get(&c).copied()).min()
    };
    at(ObjectKind::Glow).filter_map(|c| edge(&steps_round(g, c, &shut))).min()
}

/// What nobody walks over on the way: shut barriers, the dark, and softbeds.
fn walls_of(d: &DungeonDef, floor: usize) -> HashSet<(usize, usize)> {
    let wall = |k: &ObjectKind| k.is_barrier() || matches!(k, ObjectKind::Dark | ObjectKind::Softbed);
    d.placements.iter().filter(|p| p.floor == floor && d.objects.get(&p.id).is_some_and(wall)).map(|p| (p.x, p.y)).collect()
}

/// Steps from `from` to every floor cell, square by square, without entering `blocked`.
fn steps_round(g: &Grid, from: (usize, usize), blocked: &HashSet<(usize, usize)>) -> std::collections::HashMap<(usize, usize), usize> {
    let mut far = std::collections::HashMap::from([(from, 0)]);
    let mut queue = VecDeque::from([from]);
    while let Some((x, y)) = queue.pop_front() {
        let n = far[&(x, y)] + 1;
        for c in [(x + 1, y), (x.wrapping_sub(1), y), (x, y + 1), (x, y.wrapping_sub(1))] {
            if c.0 < g.width && c.1 < g.height && g.at(c.0, c.1).tile == Tile::Floor && !blocked.contains(&c) && !far.contains_key(&c) {
                far.insert(c, n);
                queue.push_back(c);
            }
        }
    }
    far
}

/// Slake's floor (DG-97): a table with a pack under it for every chest but the first, and
/// somewhere to leave something; as many dishes as seats; and floor to walk on beside every
/// carpet, clear of the boss and the ways in.
fn banquets(d: &DungeonDef, errs: &mut Vec<DungeonError>) {
    for (floor, g) in d.grids.iter().enumerate() {
        let here: Vec<(&Placement, &ObjectKind)> = d.placements.iter().filter(|p| p.floor == floor).filter_map(|p| Some((p, d.objects.get(&p.id)?))).collect();
        let all = |want: ObjectKind| here.iter().filter(move |(_, k)| **k == want).map(|(p, _)| *p);
        let mut bad = |reason: String| errs.push(DungeonError::BadTable { id: format!("banquet on floor {floor}"), reason });
        let tables = all(ObjectKind::Table).count();
        if tables != all(ObjectKind::Platter).count() || tables > 1 {
            bad("one table and one platter come together".into());
        }
        if let Some(t) = d.laid_table(floor) {
            if t.chests.len() < 2 || t.under.len() + 1 != t.chests.len() {
                bad(format!("the table has {} chests on it and {} packs under it", t.chests.len(), t.under.len()));
            }
            if g.chests.is_some() {
                bad("a floor with a table cannot leave chests out".into());
            }
            let off = |c: &(usize, usize)| c.0 >= g.width || c.1 >= g.height || g.at(c.0, c.1).tile != Tile::Floor;
            let other = here.iter().any(|(p, _)| t.cells.contains(&(p.x, p.y)) && !t.chests.contains(&p.id));
            if t.cells.iter().any(off) || other || here.iter().any(|(p, _)| t.chests.contains(&p.id) && !t.cells.contains(&(p.x, p.y))) {
                bad("the table needs a clear row of floor, with its chests along it".into());
            }
        }
        let (seatings, seats, dishes) = (all(ObjectKind::Seating).count(), all(ObjectKind::Seat).count(), all(ObjectKind::Dish).count());
        if seats != dishes || seatings > 1 || (seatings == 1) != (seats >= 2) {
            bad(format!("a seating of {seats} seats for {dishes} dishes"));
        }
        let away = |p: &Placement| {
            let apart = |o: &Placement| p.x.abs_diff(o.x).max(p.y.abs_diff(o.y));
            let near_door = d.entrances.iter().chain(&d.exits).any(|o| o.floor == floor && apart(o) <= TRAP_CLEAR_OF_DOOR);
            !near_door
                && !here.iter().any(|(o, k)| match k {
                    ObjectKind::Boss { .. } => apart(o) <= TRAP_CLEAR_OF_BOSS,
                    ObjectKind::Stair => apart(o) <= TRAP_CLEAR_OF_DOOR,
                    _ => false,
                })
        };
        if let Some(p) = all(ObjectKind::Runner).chain(all(ObjectKind::Censer)).find(|p| !away(p)) {
            bad(format!("{:?} is too near a boss or a way in or out", p.id));
        }
        let carpet: HashSet<(usize, usize)> = all(ObjectKind::Runner).map(|p| (p.x, p.y)).collect();
        let ends: Vec<(usize, usize)> =
            d.entrances.iter().chain(&d.exits).filter(|p| p.floor == floor).chain(here.iter().map(|(p, _)| *p)).map(|p| (p.x, p.y)).filter(|c| !carpet.contains(c)).collect();
        let Some(&from) = ends.first().filter(|_| !carpet.is_empty()) else { continue };
        let (open, clear) = (reach(g, from, &HashSet::new()), reach(g, from, &carpet));
        if let Some((x, y)) = ends.into_iter().find(|c| open.contains(c) && !clear.contains(c)) {
            bad(format!("a carpet is the only way to ({x}, {y})"));
        }
    }
}

/// A rabbit has holes to stop at and a boss to end at, each further on than the last (DG-200).
fn chases(d: &DungeonDef, errs: &mut Vec<DungeonError>) {
    for floor in 0..d.grids.len() {
        let on = |want: fn(&ObjectKind) -> bool| -> Vec<usize> {
            d.placements.iter().filter(|p| p.floor == floor && d.objects.get(&p.id).is_some_and(want)).map(|p| p.x).collect()
        };
        let rabbits = on(|k| matches!(k, ObjectKind::Spawn { cast: Some(c), .. } if c == "rabbit"));
        let mut line = on(|k| *k == ObjectKind::Burrow);
        if rabbits.is_empty() && line.is_empty() {
            continue;
        }
        line.sort_unstable();
        let bosses = on(|k| matches!(k, ObjectKind::Boss { .. }));
        line.splice(0..0, rabbits.iter().copied());
        line.extend(&bosses);
        if (rabbits.len(), bosses.len()) != (1, 1) || line.len() < 3 || line.windows(2).any(|w| w[0] >= w[1]) {
            errs.push(DungeonError::BadTable {
                id: format!("chase on floor {floor}"),
                reason: "one rabbit, then its holes, then one boss, from left to right".into(),
            });
        }
    }
}

/// Every floor cell walked to from `from` without entering `blocked`, never cutting a corner.
fn reach(g: &Grid, from: (usize, usize), blocked: &HashSet<(usize, usize)>) -> HashSet<(usize, usize)> {
    let mut seen = HashSet::from([from]);
    let mut q = VecDeque::from([from]);
    while let Some((x, y)) = q.pop_front() {
        for n in [(x + 1, y), (x.wrapping_sub(1), y), (x, y + 1), (x, y.wrapping_sub(1))] {
            if n.0 < g.width && n.1 < g.height && g.at(n.0, n.1).tile == Tile::Floor && !blocked.contains(&n) && seen.insert(n) {
                q.push_back(n);
            }
        }
    }
    seen
}

/// Each object placed exactly once (a stair: exactly one Down + one Up), and
/// every declared object actually placed somewhere.
fn placements(d: &DungeonDef, errs: &mut Vec<DungeonError>) {
    for (id, kind) in &d.objects {
        // A TIMER is not a thing in a room — it is a clock. It has no glyph and no cell,
        // so it is the one declared object that is not required to be placed.
        if matches!(kind, ObjectKind::Timer { .. }) {
            continue;
        }
        let count = d.placements_of(id).count();
        let is_stair =
            matches!(kind, ObjectKind::Stair | ObjectKind::Teleporter { .. } | ObjectKind::Crack);
        if count == 0 {
            errs.push(DungeonError::Unplaced { id: id.clone() });
        } else if is_stair {
            // stair pairing (count + adjacency) is checked in `stairs`
        } else if count != 1 {
            errs.push(DungeonError::DuplicatePlacement { id: id.clone(), count });
        }
    }
}

/// Every id named by a condition exists and is a sensible type for the predicate.
fn references(d: &DungeonDef, errs: &mut Vec<DungeonError>) {
    // A pedestal's `wants` is a reference too, and the only one that is not in a
    // condition — an unresolvable one would otherwise surface as "the barrier behind this
    // pedestal can never open", which is true and unhelpful.
    for (id, kind) in &d.objects {
        if let ObjectKind::Pedestal { wants } = kind {
            match d.objects.get(wants) {
                Some(ObjectKind::Key) => {}
                Some(_) => errs.push(DungeonError::TypeMismatch {
                    id: id.clone(),
                    referenced: wants.clone(),
                    reason: "a pedestal's `wants` must name a key".into(),
                }),
                None => errs.push(DungeonError::UnknownRef {
                    id: id.clone(),
                    referenced: wants.clone(),
                }),
            }
        }
    }
    for (id, kind) in &d.objects {
        let Some(cond) = kind.condition() else { continue };
        let mut refs = Vec::new();
        cond.referenced(&mut refs);
        for (target, want) in refs {
            let Some(target_kind) = d.objects.get(&target) else {
                errs.push(DungeonError::UnknownRef { id: id.clone(), referenced: target });
                continue;
            };
            let ok = match want {
                // A PEDESTAL is an emitter like any other once it has been fed, so it can
                // be a bare atom. Excluding it made the whole object inert: nothing could
                // name it, so setting the idol down opened nothing.
                RefKind::Activatable => matches!(
                    target_kind,
                    ObjectKind::Lever
                        | ObjectKind::Plate { .. }
                        | ObjectKind::Pedestal { .. }
                        // A timer is named as a bare atom too — `timers()` above is what
                        // restricts WHO may name one.
                        | ObjectKind::Timer { .. }
                        | ObjectKind::Buffer
                        | ObjectKind::SignalBox
                        | ObjectKind::Heart
                        | ObjectKind::Table
                        | ObjectKind::Seating
                ),
                RefKind::Key => matches!(target_kind, ObjectKind::Key),
                RefKind::Boss => matches!(target_kind, ObjectKind::Boss { .. }),
                RefKind::Clearable => {
                    matches!(target_kind, ObjectKind::Boss { .. } | ObjectKind::Spawn { .. })
                }
                RefKind::Any => true,
            };
            if !ok {
                errs.push(DungeonError::TypeMismatch {
                    id: id.clone(),
                    referenced: target,
                    reason: match want {
                        RefKind::Activatable => {
                            "a bare atom / seq element must name a lever, plate, pedestal or timer".into()
                        }
                        RefKind::Key => "has_key(…) must name a key".into(),
                        RefKind::Boss => "boss_dead(…) must name a boss".into(),
                        RefKind::Clearable => {
                            "room_clear(…) must name a spawn or a boss — something a \
                             party can actually fight"
                                .into()
                        }
                        RefKind::Any => unreachable!(),
                    },
                });
            }
        }
    }
}

/// A timer's `started_by` must be something that can actually fire, only a MOVER may name
/// a timer, and no `seq[…]` may contain one.
///
/// A timer is the one emitter that goes INACTIVE again, so a latching door told to open
/// "while the clock runs" opens once and never shuts — the same silent lie `not` tells. And
/// the activation log is a record of PRESSES; a timer is not something anybody pressed.
fn timers(d: &DungeonDef, errs: &mut Vec<DungeonError>) {
    fn seq_ids(c: &Condition, out: &mut Vec<Id>) {
        match c {
            Condition::Seq(ids) => out.extend(ids.iter().cloned()),
            Condition::Not(x) => seq_ids(x, out),
            Condition::All(cs) | Condition::Any(cs) | Condition::Count(_, cs) => {
                cs.iter().for_each(|c| seq_ids(c, out))
            }
            _ => {}
        }
    }
    let is_timer = |id: &Id| matches!(d.objects.get(id), Some(ObjectKind::Timer { .. }));
    for (id, kind) in &d.objects {
        if let ObjectKind::Timer { started_by, .. } = kind {
            match d.objects.get(started_by) {
                Some(k) if k.activates_on_reach() => {}
                Some(_) => errs.push(DungeonError::TypeMismatch {
                    id: id.clone(),
                    referenced: started_by.clone(),
                    reason: "a timer's `started_by` must name something that fires — a lever,                              plate, pedestal, key, spawn or boss"
                        .into(),
                }),
                None => errs.push(DungeonError::UnknownRef {
                    id: id.clone(),
                    referenced: started_by.clone(),
                }),
            }
        }
        let Some(c) = kind.condition() else { continue };
        let mut named = Vec::new();
        c.referenced(&mut named);
        if !kind.can_close() {
            if let Some((t, _)) = named.iter().find(|(n, _)| is_timer(n)) {
                errs.push(DungeonError::BadCondition {
                    id: id.clone(),
                    reason: format!(
                        "only a [mover.<id>] may name the timer {t:?}; a door, gate or chest                          LATCHES open and would never shut when the clock ran out"
                    ),
                });
            }
        }
        let mut in_seq = Vec::new();
        seq_ids(c, &mut in_seq);
        if let Some(t) = in_seq.iter().find(|n| is_timer(n)) {
            errs.push(DungeonError::BadCondition {
                id: id.clone(),
                reason: format!("seq[…] records PRESSES; the timer {t:?} is not one"),
            });
        }
    }
}

/// `not` may only appear on a MOVER, because only a mover can act on it.
///
/// A `Door`/`Gate` LATCHES — `open` never shrinks, in the runtime or in this search — so
/// `door.when = "not L1"` reads as "shut once the lever is pulled" and does the opposite:
/// it opens at the start and stays open forever. Nothing said so, and no content had
/// tried it, which is the only reason the lie went unnoticed. Say it at build time.
fn negations(d: &DungeonDef, errs: &mut Vec<DungeonError>) {
    fn has_not(c: &Condition) -> bool {
        match c {
            Condition::Not(_) => true,
            Condition::All(cs) | Condition::Any(cs) | Condition::Count(_, cs) => {
                cs.iter().any(has_not)
            }
            _ => false,
        }
    }
    for (id, kind) in &d.objects {
        if kind.can_close() {
            continue;
        }
        if let Some(c) = kind.condition() {
            if has_not(c) {
                errs.push(DungeonError::BadCondition {
                    id: id.clone(),
                    reason: "`not` only means something on a [mover.<id>], which re-closes; a                              door, gate or chest LATCHES open and would never shut again"
                        .into(),
                });
            }
        }
    }
}

/// A `seq[…]` must never ask for the same press TWICE IN A ROW.
///
/// This is the one hole in "ordering can never make a dungeon unsolvable". The runtime
/// dedupes consecutive presses of one emitter — it has to, or standing on a plate would
/// flood the activation log — so `seq[P1,P1]` needs some OTHER emitter pressed in between
/// to separate them. Where none is reachable the lock can never open, and the solvability
/// search cannot see it: that search evaluates `seq` order-agnostically (correctly — see
/// `Condition::eval_ordered`), so it would call the dungeon solvable.
///
/// Refusing the shape is far better than teaching the search about it. A dungeon takes no
/// Town Portal, so a barrier that can never open is a party sealed in.
fn sequences(d: &DungeonDef, errs: &mut Vec<DungeonError>) {
    fn walk(id: &Id, c: &Condition, errs: &mut Vec<DungeonError>) {
        match c {
            Condition::Seq(ids) => {
                for w in ids.windows(2) {
                    if w[0] == w[1] {
                        errs.push(DungeonError::BadCondition {
                            id: id.clone(),
                            reason: format!(
                                "seq[...] names {:?} twice in a row; consecutive presses of one                                  emitter count once, so that step can never be satisfied",
                                w[0]
                            ),
                        });
                    }
                }
            }
            Condition::Not(inner) => walk(id, inner, errs),
            Condition::All(cs) | Condition::Any(cs) | Condition::Count(_, cs) => {
                cs.iter().for_each(|c| walk(id, c, errs))
            }
            _ => {}
        }
    }
    for (id, kind) in &d.objects {
        if let Some(c) = kind.condition() {
            walk(id, c, errs);
        }
    }
}

/// Each teleporter: exactly one `from` pad and one `to` pad. Unlike a stair there is NO
/// floor constraint — a pad may land you on the same floor, which is the whole point.
fn teleporters(d: &DungeonDef, errs: &mut Vec<DungeonError>) {
    for (id, kind) in &d.objects {
        if !matches!(kind, ObjectKind::Teleporter { .. }) {
            continue;
        }
        let ps: Vec<&Placement> = d.placements_of(id).collect();
        let from = ps.iter().filter(|p| p.dir == Some(StairDir::Down)).count();
        let to = ps.iter().filter(|p| p.dir == Some(StairDir::Up)).count();
        if from != 1 || to != 1 {
            errs.push(DungeonError::BadStair {
                id: id.clone(),
                reason: format!(
                    "a teleporter needs exactly one 'from' pad and one 'to' pad (got {from} from, {to} to)"
                ),
            });
        }
    }
}

/// Each stair id: exactly one `Down` on floor n and one `Up` on floor n+1.
fn stairs(d: &DungeonDef, errs: &mut Vec<DungeonError>) {
    for (id, kind) in &d.objects {
        if !matches!(kind, ObjectKind::Stair) {
            continue;
        }
        let ps: Vec<&Placement> = d.placements_of(id).collect();
        let downs: Vec<&&Placement> = ps.iter().filter(|p| p.dir == Some(StairDir::Down)).collect();
        let ups: Vec<&&Placement> = ps.iter().filter(|p| p.dir == Some(StairDir::Up)).collect();
        if downs.len() != 1 || ups.len() != 1 {
            errs.push(DungeonError::BadStair {
                id: id.clone(),
                reason: format!("needs exactly one 'down' and one 'up' endpoint (got {} down, {} up)", downs.len(), ups.len()),
            });
            continue;
        }
        let (down, up) = (downs[0], ups[0]);
        if up.floor != down.floor + 1 {
            errs.push(DungeonError::BadStair {
                id: id.clone(),
                reason: format!("'down' is on floor {} so 'up' must be on floor {}, but it's on floor {}", down.floor, down.floor + 1, up.floor),
            });
        }
    }
}

// ---------------------------------------------------------------------------
// Solvability — bounded fixpoint reachability across the floor stack
// ---------------------------------------------------------------------------

type Node = (usize, usize, usize); // (floor, x, y)

/// Prove an exit is reachable. Grows two monotone sets to a fixpoint: `active`
/// (emitters reached, hence operable) and `open` (barriers whose condition now
/// holds). Each round re-floods reachability under the currently-open barriers,
/// harvesting any newly-reached emitters; opening barriers can reveal more
/// emitters, which can open more barriers, until nothing changes.
fn solvable(d: &DungeonDef) -> Result<(), DungeonError> {
    let start = (d.entrances[0].floor, d.entrances[0].x, d.entrances[0].y);
    let links = stair_links(d);
    let exit_set: HashSet<Node> = d.exits.iter().map(|e| (e.floor, e.x, e.y)).collect();

    let mut active: HashSet<Id> = HashSet::new();
    let mut open: HashSet<Id> = HashSet::new();

    loop {
        let (reached, reached_emitters) = flood(d, start, &links, &open);
        if reached.iter().any(|n| exit_set.contains(n)) {
            return Ok(());
        }
        let mut changed = false;
        for id in reached_emitters {
            // A PEDESTAL is the one emitter reaching is not enough for: you have to be
            // carrying what it wants. Reached-but-unfed simply does not activate yet —
            // the fixpoint runs again once the key is in the active set, so the order
            // "find the idol, then bring it here" falls out rather than being sequenced
            // by hand.
            if let Some(ObjectKind::Pedestal { wants }) = d.objects.get(&id) {
                if !active.contains(wants) {
                    continue;
                }
            }
            if active.insert(id) {
                changed = true;
            }
        }
        for (id, kind) in &d.objects {
            let goes = matches!(kind, ObjectKind::Buffer | ObjectKind::SignalBox | ObjectKind::Heart | ObjectKind::Seating) && !active.contains(id);
            if goes && d.worked_by(id).iter().all(|w| active.contains(w)) {
                active.insert(id.clone());
                changed = true;
            }
            if kind.is_barrier() && !open.contains(id) {
                if let Some(c) = kind.condition() {
                    if c.eval(&active) {
                        open.insert(id.clone());
                        changed = true;
                    }
                }
            }
        }
        // A floor's goals open its way on once its bosses are dead. A level is assumed
        // reachable; `goals` refuses a floor with nothing to fight for it.
        for (floor, g) in d.grids.iter().enumerate() {
            let gate = goal_gate(floor);
            if g.goals.gates()
                && !open.contains(&gate)
                && (!g.goals.beat_boss || d.bosses_on(floor).all(|b| active.contains(b)))
            {
                open.insert(gate);
                changed = true;
            }
        }
        if !changed {
            return Err(DungeonError::Unsolvable { reason: blocked_reason(d, &open) });
        }
    }
}

/// A CLOSING BARRIER MUST NEVER BE ABLE TO SEAL A PARTY IN.
///
/// A [`ObjectKind::Mover`] can shut again, and a dungeon takes no Town Portal, so a wall
/// dropping behind you is the one thing in this model that could end a run with no way out
/// but dying. Proving "no *reachable sequence* of closings strands anyone" would mean
/// searching orderings; this proves something strictly stronger and costs one flood:
///
/// **from every cell a party can reach, an exit is still reachable with EVERY mover
/// shut.** If that holds, no combination of closings can matter — the worst case is
/// already survivable. It rejects some safe designs (a mover that shuts behind you onto a
/// route only another mover opens), and that is the right trade: the failure it prevents
/// is a run that cannot end.
///
/// Cheap because "can reach an exit" is one REVERSE flood from the exits, not one flood
/// per cell — passability here is symmetric, so a route out is a route in. The one
/// asymmetry is a ONE-WAY teleport pad, and the reverse flood walks those backwards
/// deliberately: a pad that carried you in is a pad you cannot come back through, so its
/// landing side must be able to reach an exit on its own.
fn no_closing_can_strand(d: &DungeonDef) -> Result<(), DungeonError> {
    if !d.objects.values().any(|k| k.can_close()) {
        return Ok(());
    }
    let links = stair_links(d);
    // Everywhere a party can get, with movers allowed to open (the generous set).
    let all_open: HashSet<Id> = d
        .objects
        .iter()
        .filter(|(_, k)| k.is_barrier())
        .map(|(id, _)| id.clone())
        .chain((0..d.grids.len()).map(goal_gate))
        .collect();
    let start = (d.entrances[0].floor, d.entrances[0].x, d.entrances[0].y);
    let (reachable, _) = flood(d, start, &links, &all_open);

    // Everywhere that can still get OUT with every mover shut. Reverse links, so a
    // one-way pad is walked the way a stranded party would have to walk it.
    let shut: HashSet<Id> = all_open
        .iter()
        .filter(|id| !d.objects.get(*id).is_some_and(|k| k.can_close()))
        .cloned()
        .collect();
    let mut back: BTreeMap<Node, Node> = BTreeMap::new();
    for (from, to) in &links {
        back.insert(*to, *from);
    }
    let mut safe: HashSet<Node> = HashSet::new();
    for e in &d.exits {
        let (r, _) = flood(d, (e.floor, e.x, e.y), &back, &shut);
        safe.extend(r);
    }
    // A party STANDING on a mover when it shuts is not sealed in — they step off it. So a
    // mover's own cell counts as safe if any neighbour is, which is the one place this
    // otherwise-strict check would have cried wolf (and did, on its first fixture).
    let mover_cells: Vec<Node> = d
        .placements
        .iter()
        .filter(|p| d.objects.get(&p.id).is_some_and(|k| k.can_close()))
        .map(|p| (p.floor, p.x, p.y))
        .collect();
    for n @ (f, x, y) in mover_cells {
        let g = &d.grids[f];
        let neigh = [
            (x > 0).then(|| (f, x - 1, y)),
            (x + 1 < g.width).then(|| (f, x + 1, y)),
            (y > 0).then(|| (f, x, y - 1)),
            (y + 1 < g.height).then(|| (f, x, y + 1)),
        ];
        if neigh.into_iter().flatten().any(|m| safe.contains(&m)) {
            safe.insert(n);
        }
    }
    if let Some(stranded) = reachable.iter().find(|n| !safe.contains(n)) {
        let (f, x, y) = *stranded;
        return Err(DungeonError::Unsolvable {
            reason: format!(
                "a mover shutting could strand a party: floor {f} cell ({x},{y}) is reachable,                  but with every mover closed no exit can be reached from it"
            ),
        });
    }
    Ok(())
}

/// Flood-fill walkable cells from `start` under the open-barrier set, returning
/// the reached cells and the ids of any emitters (lever/plate/key/pedestal/boss)
/// standing on a reached cell.
fn flood(d: &DungeonDef, start: Node, links: &BTreeMap<Node, Node>, open: &HashSet<Id>) -> (HashSet<Node>, HashSet<Id>) {
    let mut seen: HashSet<Node> = HashSet::new();
    let mut emitters: HashSet<Id> = HashSet::new();
    let mut q: VecDeque<Node> = VecDeque::new();
    if walkable(d, start, open) {
        seen.insert(start);
        q.push_back(start);
    }
    while let Some(n @ (f, x, y)) = q.pop_front() {
        if let Some(id) = &d.grids[f].at(x, y).object {
            if d.objects.get(id).is_some_and(|k| k.activates_on_reach()) {
                emitters.insert(id.clone());
            }
        }
        let mut neigh: Vec<Node> = Vec::new();
        let g = &d.grids[f];
        if x > 0 {
            neigh.push((f, x - 1, y));
        }
        if x + 1 < g.width {
            neigh.push((f, x + 1, y));
        }
        if y > 0 {
            neigh.push((f, x, y - 1));
        }
        if y + 1 < g.height {
            neigh.push((f, x, y + 1));
        }
        if let Some(&linked) = links.get(&n) {
            neigh.push(linked);
        }
        for m in neigh {
            if !seen.contains(&m) && walkable(d, m, open) {
                seen.insert(m);
                q.push_back(m);
            }
        }
    }
    (seen, emitters)
}

/// A cell is walkable if it is `Floor` and not blocked by a closed barrier.
fn walkable(d: &DungeonDef, (f, x, y): Node, open: &HashSet<Id>) -> bool {
    let cell = d.grids[f].at(x, y);
    if cell.tile != Tile::Floor {
        return false;
    }
    if d.grids[f].goals.gates() && d.is_way_on(f, x, y) && !open.contains(&goal_gate(f)) {
        return false;
    }
    match &cell.object {
        None => true,
        Some(id) => match d.objects.get(id) {
            Some(k) if k.is_barrier() => open.contains(id),
            // A BLOCK is a wall to the search. Proving what a push can reach is Sokoban;
            // guessing generously would certify a route nobody can walk. So the gate
            // proves the dungeon solvable with nothing moved, and a block can only add
            // options on top of that. See `ObjectKind::Block`.
            Some(ObjectKind::Block | ObjectKind::Lump { .. } | ObjectKind::Skin { plum: true } | ObjectKind::Dark | ObjectKind::Softbed | ObjectKind::Span) => false,
            _ => true, // levers/plates/keys/traps/bosses/chests/stairs are walkable
        },
    }
}

/// Map each linked endpoint cell to where standing on it takes you.
///
/// DIRECTED, because a one-way teleporter is directed: the search must not walk back
/// through a pad a player cannot walk back through, or it would prove an exit reachable
/// by a route nobody can take — in a space with no Town Portal.
fn stair_links(d: &DungeonDef) -> BTreeMap<Node, Node> {
    let mut by_id: BTreeMap<&str, Vec<&Placement>> = BTreeMap::new();
    for p in &d.placements {
        if p.dir.is_some() {
            by_id.entry(p.id.as_str()).or_default().push(p);
        }
    }
    let mut links = BTreeMap::new();
    for (id, ps) in &by_id {
        if ps.len() != 2 {
            continue;
        }
        let one_way = d.no_way_back(id) || matches!(d.objects.get(*id), Some(ObjectKind::Teleporter { one_way: true, .. }));
        // `Down` is a stair's lower end and a teleporter's ENTRY pad.
        let (from, to) = if ps[0].dir == Some(StairDir::Down) { (ps[0], ps[1]) } else { (ps[1], ps[0]) };
        let a = (from.floor, from.x, from.y);
        let b = (to.floor, to.x, to.y);
        links.insert(a, b);
        if !one_way {
            links.insert(b, a);
        }
    }
    links
}

/// A human-readable hint at which barriers stayed shut when the search stalled.
fn blocked_reason(d: &DungeonDef, open: &HashSet<Id>) -> String {
    let gates: Vec<Id> = (0..d.grids.len())
        .filter(|f| d.grids[*f].goals.gates() && !open.contains(&goal_gate(*f)))
        .map(goal_gate)
        .collect();
    let shut: Vec<&str> = d
        .objects
        .iter()
        .filter(|(id, k)| k.is_barrier() && !open.contains(*id))
        .map(|(id, _)| id.as_str())
        .chain(gates.iter().map(String::as_str))
        .collect();
    if shut.is_empty() {
        "the exit is walled off from the entrance".into()
    } else {
        format!("these barriers can never open: {}", shut.join(", "))
    }
}

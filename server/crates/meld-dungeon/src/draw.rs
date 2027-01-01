//! A drawn delve (CANON D27): each run reshuffles which authored floor stands at each
//! depth and what goal it carries, from the run seed alone.

use crate::model::{DungeonDef, FloorGoals, ObjectKind, Placement, StairDir, Tile};
use crate::validate::fastest_walk;
use std::collections::HashSet;

/// The derived numbers behind a drawn goal. Coefficients, so they come from balance.
#[derive(Debug, Clone, Copy)]
pub struct DrawRules {
    pub tiles_per_sec: f64,
    /// The escape clock allows this many times the fastest walk to the way on...
    pub escape_walk_mult: f64,
    /// ...plus this many seconds for each pack on the floor.
    pub escape_secs_per_pack: f64,
    /// A level gate asks for this share of the way from the floor's lowest monster level
    /// to its highest.
    pub reach_level_share: f64,
    /// A survive floor sends a wave every `survive_wave_secs`, of `survive_wave_packs`
    /// packs, and lasts as many waves as it takes to send `survive_pack_share` of the
    /// floor's packs.
    pub survive_wave_secs: u32,
    pub survive_wave_packs: u32,
    pub survive_pack_share: f64,
    /// How many shop floors stand between a run's floors, one in each equal stretch of it.
    pub shop_floors: u32,
}

fn splitmix64(s: &mut u64) -> u64 {
    *s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *s;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn shuffle<T>(v: &mut [T], rng: &mut u64) {
    for i in (1..v.len()).rev() {
        let j = (splitmix64(rng) % (i as u64 + 1)) as usize;
        v.swap(i, j);
    }
}

/// `def` with its floors and goals drawn from `seed`. The first floor (the entrance) and
/// the last stay where they are; between them, boss floors trade places with boss floors
/// and the rest with the rest, so a boss still stands every other depth. Monster levels
/// belong to the depth, and so do how hard its packs hit and the XP it pays: a floor with
/// fewer monsters pays more for each. How many traps stand belongs to the depth too (DG-47),
/// shared over the floor's levels by where there is room. Everything else comes with the floor. A boss floor keeps
/// `beat_boss`; every other floor draws an escape clock, a level gate, a hold, an elite hunt, or
/// no goal at all (DG-36), and stands its boss's arena round it (FS-4). A shop
/// floor is no depth: `rules.shop_floors` copies of it stand in gaps between floors, spread
/// out because they hold the ways home, and one authored last stays under everything. A
/// floor of several levels (DG-35) moves as one and is judged at its last level.
pub fn draw(def: &DungeonDef, seed: u64, rules: &DrawRules) -> DungeonDef {
    let floors: Vec<usize> = (0..def.grids.len()).filter(|f| !def.grids[*f].shop && !def.grids[*f].continues).collect();
    let foot = def.grids.len().checked_sub(1).filter(|f| def.grids[*f].shop);
    let shop = (0..def.grids.len()).find(|f| def.grids[*f].shop && Some(*f) != foot);
    let n = floors.len();
    let mut rng = seed ^ 0xD27D_27D2_7D27_D27D;
    let mut order = floors.clone();
    if n > 2 {
        for boss in [true, false] {
            let slots = slots(def, &floors, boss);
            let mut drawn: Vec<usize> = slots.iter().map(|&d| floors[d]).collect();
            shuffle(&mut drawn, &mut rng);
            for (slot, from) in slots.into_iter().zip(drawn) {
                order[slot] = from;
            }
        }
    }
    let mut gaps: Vec<usize> = (0..n.saturating_sub(1)).collect();
    shuffle(&mut gaps, &mut rng);
    let stretch = |gap: usize| gap * rules.shop_floors as usize / gaps.len();
    let mut stretches = HashSet::new();
    let shops: HashSet<usize> = gaps.iter().copied().filter(|g| stretches.insert(stretch(*g))).collect();

    let mut seq: Vec<(usize, Option<usize>)> = Vec::new();
    for (depth, &from) in order.iter().enumerate() {
        seq.extend(def.floor_span(from).map(|level| (level, Some(depth))));
        if let Some(shop) = shop.filter(|_| shops.contains(&depth)) {
            seq.push((shop, None));
        }
    }
    seq.extend(foot.map(|foot| (foot, None)));

    let mut out = def.clone();
    out.grids = seq
        .iter()
        .map(|&(from, depth)| {
            let mut g = def.grids[from].clone();
            if let Some(depth) = depth {
                let at = floors[depth];
                g.levels = def.grids[at].levels;
                g.attack_percent = def.grids[at].attack_percent;
                g.health_percent = def.grids[at].health_percent;
                g.joiners_percent = def.grids[at].joiners_percent;
                g.crowd = def.grids[at].crowd;
                g.traps = share_of_traps(def, at, from);
                g.xp_percent = def.grids[at].xp_percent.map(|pct| {
                    let (want, have) = (floor_bodies(def, at), floor_bodies(def, from));
                    if have == 0 {
                        pct
                    } else {
                        (pct as u64 * want as u64).div_ceil(have as u64) as u32
                    }
                });
            }
            g
        })
        .collect();
    let is_stair = |p: &Placement| matches!(def.objects.get(&p.id), Some(ObjectKind::Stair));
    let copied = |list: &[Placement]| -> Vec<Placement> {
        seq.iter()
            .enumerate()
            .flat_map(|(at, &(from, _))| {
                list.iter()
                    .filter(move |p| p.floor == from && !is_stair(p))
                    .map(move |p| Placement { floor: at, ..p.clone() })
            })
            .collect()
    };
    out.placements = copied(&def.placements);
    for p in out.placements.iter_mut().filter(|p| seq[p.floor].1.is_none()) {
        let id = format!("{}@{}", p.id, p.floor);
        if let Some(kind) = def.objects.get(&p.id) {
            out.objects.insert(id.clone(), kind.clone());
        }
        let g = &mut out.grids[p.floor];
        let w = g.width;
        g.cells[p.y * w + p.x].object = Some(id.clone());
        p.id = id;
    }
    for p in def.placements.iter().filter(|p| def.grids[p.floor].shop && !is_stair(p)) {
        out.objects.remove(&p.id);
    }
    out.entrances = copied(&def.entrances);
    out.exits = copied(&def.exits);

    out.objects.retain(|_, k| !matches!(k, ObjectKind::Stair));
    let stair_of = |from: usize, dir: StairDir| {
        def.placements.iter().find(|p| p.floor == from && p.dir == Some(dir) && is_stair(p))
    };
    for at in 0..seq.len().saturating_sub(1) {
        let id = format!("stair-{at}");
        out.objects.insert(id.clone(), ObjectKind::Stair);
        for (floor, dir) in [(at, StairDir::Down), (at + 1, StairDir::Up)] {
            let Some(p) = stair_of(seq[floor].0, dir) else { continue };
            let g = &mut out.grids[floor];
            let w = g.width;
            g.cells[p.y * w + p.x].object = Some(id.clone());
            out.placements.push(Placement { id: id.clone(), floor, x: p.x, y: p.y, dir: Some(dir) });
        }
    }

    for (at, &(_, depth)) in seq.iter().enumerate() {
        if depth.is_none() || out.bosses_on(at).next().is_some() {
            continue;
        }
        if out.grids.get(at + 1).is_some_and(|g| g.continues) {
            out.grids[at].goals = FloorGoals::default();
            continue;
        }
        let roll = splitmix64(&mut rng) % 5;
        let level = out.grids[at].levels.map(|[lo, hi]| {
            lo + ((hi.saturating_sub(lo)) as f64 * rules.reach_level_share).round() as u32
        });
        let packs = spawns(&out, at);
        out.grids[at].goals = match (roll, level) {
            (1, Some(level)) => FloorGoals { reach_level: Some(level), ..Default::default() },
            (2, _) if packs > 0 => FloorGoals { survive: Some(hold_secs(packs, rules)), ..Default::default() },
            (3, _) if packs > 0 => FloorGoals { hunt_elites: true, ..Default::default() },
            (4, _) => FloorGoals::default(),
            _ => FloorGoals { time_limit: escape_limit(&out, at, rules), ..Default::default() },
        };
    }
    draw_bosses(&mut out, seed);
    for kind in out.objects.values_mut() {
        if let ObjectKind::Boss { sprite, hp_percent, .. } = kind {
            *hp_percent = out.boss_hp_percent.get(sprite).copied().or(*hp_percent);
        }
    }
    crate::arena::raise_all(&mut out);
    out
}

/// `upper` with `lower`'s floors hung under it (CANON D28): a stair beside the way home off
/// `upper`'s last grid comes out where `lower` is entered. A party that gets that far goes home
/// or goes on down, in one run.
pub fn join(mut upper: DungeonDef, lower: &DungeonDef) -> DungeonDef {
    let last = upper.grids.len() - 1;
    let below = |id: &str| format!("below-{id}");
    let sunk = |p: &Placement| Placement { id: below(&p.id), floor: p.floor + last + 1, ..p.clone() };
    let (Some(top), Some(door)) = (stair_spot(&upper, last), lower.entrances.first()) else { return upper };

    upper.beyond = Some(last + 1);
    upper.grids.extend(lower.grids.iter().enumerate().map(|(at, g)| {
        let mut g = g.clone();
        g.biome = Some(lower.floor_biome(at).to_string());
        g.cells.iter_mut().filter_map(|c| c.object.as_mut()).for_each(|id| *id = below(id));
        g.rail.iter_mut().filter_map(|t| t.points.as_mut()).for_each(|(id, ..)| *id = below(id));
        g
    }));
    upper.objects.extend(lower.objects.iter().map(|(id, k)| (below(id), k.renamed(&below))));
    upper.placements.extend(lower.placements.iter().map(sunk));
    upper.exits.extend(lower.exits.iter().map(|p| Placement { floor: p.floor + last + 1, ..p.clone() }));

    let id = "stair-below".to_string();
    upper.objects.insert(id.clone(), ObjectKind::Stair);
    for (floor, (x, y), dir) in [(last, top, StairDir::Down), (last + 1, (door.x, door.y), StairDir::Up)] {
        let g = &mut upper.grids[floor];
        let w = g.width;
        g.cells[y * w + x].object = Some(id.clone());
        upper.placements.push(Placement { id: id.clone(), floor, x, y, dir: Some(dir) });
    }
    upper
}

/// `upper` with `guest`'s one floor in place of one of its own: one level, with no boss and
/// nothing hung beside it (DG-200). The depth keeps its levels and how hard it hits, and pays
/// `guest`'s share of what it did; the guest brings everything that stands on it, and its ways in and out are the floor's stairs.
pub fn detour(mut upper: DungeonDef, guest: &DungeonDef, seed: u64) -> DungeonDef {
    let mut rng = seed ^ 0x0DD_4A2E_5EED_0DD4;
    let (Some(door), Some(out)) = (guest.entrances.first(), guest.exits.first()) else { return upper };
    let stairs = |f: usize| -> Vec<Placement> {
        upper.placements.iter().filter(|p| p.floor == f && matches!(upper.objects.get(&p.id), Some(ObjectKind::Stair))).cloned().collect()
    };
    let host = |f: usize| upper.grids.iter().any(|g| g.aside_of == Some(f));
    let end = upper.beyond.unwrap_or(upper.grids.len());
    let mut fits: Vec<usize> = (0..end)
        .filter(|&f| !upper.grids[f].shop && upper.grids[f].aside_of.is_none() && upper.floor_span(f) == (f..=f) && !host(f))
        .filter(|&f| upper.bosses_on(f).next().is_none() && !upper.entrances.iter().chain(&upper.exits).any(|p| p.floor == f))
        .filter(|&f| matches!(stairs(f)[..], [_, _]))
        .collect();
    shuffle(&mut fits, &mut rng);
    let Some(&at) = fits.first() else { return upper };
    let ends = stairs(at);

    let name = |id: &str| format!("detour-{id}");
    let mut g = guest.grids[0].clone();
    g.biome = Some(guest.floor_biome(0).to_string());
    g.cells.iter_mut().filter_map(|c| c.object.as_mut()).for_each(|id| *id = name(id));
    let was = &upper.grids[at];
    let pays = guest.grids[0].xp_percent.unwrap_or(100) * was.xp_percent.unwrap_or(100) / 100;
    (g.levels, g.xp_percent, g.attack_percent, g.health_percent) = (was.levels, Some(pays), was.attack_percent, was.health_percent);
    (g.joiners_percent, g.crowd) = (was.joiners_percent, was.crowd);
    let gone: HashSet<String> =
        upper.placements.iter().filter(|p| p.floor == at && !ends.contains(p)).map(|p| p.id.clone()).collect();
    upper.objects.retain(|id, _| !gone.contains(id));
    upper.placements.retain(|p| p.floor != at);
    upper.objects.extend(guest.objects.iter().map(|(id, k)| (name(id), k.renamed(&name))));
    upper.placements.extend(guest.placements.iter().map(|p| Placement { id: name(&p.id), floor: at, ..p.clone() }));
    for s in ends {
        let to = if s.dir == Some(StairDir::Up) { door } else { out };
        let w = g.width;
        g.cells[to.y * w + to.x].object = Some(s.id.clone());
        upper.placements.push(Placement { x: to.x, y: to.y, ..s });
    }
    upper.grids[at] = g;
    upper
}

pub const STRAY: &str = "stray";
pub const CRACK: &str = "crack";

/// Which floors of a run may have a floor beside them, by depth.
const DEEP_ENOUGH: std::ops::RangeInclusive<usize> = 7..=9;

/// `upper` with `lower`'s one floor hung beside one of its deep ones (DG-87), and the slime
/// that knows the way. Not beside a floor with a clock: following it takes time. `lower`'s own
/// way home is left off: the way out is back up the crack (DG-138).
pub fn join_aside(mut upper: DungeonDef, lower: &DungeonDef, seed: u64) -> DungeonDef {
    let mut rng = seed ^ 0xA11F_A74E_12A1_1FA7;
    let Some(door) = lower.entrances.first() else { return upper };
    let end = upper.beyond.unwrap_or(upper.grids.len());
    let mut hosts: Vec<usize> = (0..end)
        .filter(|&f| !upper.grids[f].shop && DEEP_ENOUGH.contains(&upper.depth_of(f)))
        .filter(|&f| {
            let goals = upper.floor_goals(upper.last_level(f));
            goals.time_limit.is_none() && goals.survive.is_none()
        })
        .collect();
    shuffle(&mut hosts, &mut rng);
    let Some((host, (home, crack))) = hosts.into_iter().find_map(|f| Some((f, way_home(&upper, f, &mut rng)?))) else {
        return upper;
    };

    let at = upper.grids.len();
    let beside = |id: &str| format!("aside-{id}");
    let mut g = lower.grids[0].clone();
    g.biome = Some(lower.floor_biome(0).to_string());
    g.aside_of = Some(host);
    g.cells.iter_mut().filter_map(|c| c.object.as_mut()).for_each(|id| *id = beside(id));
    upper.grids.push(g);
    upper.objects.extend(lower.objects.iter().map(|(id, k)| (beside(id), k.clone())));
    upper.placements.extend(lower.placements.iter().map(|p| Placement { id: beside(&p.id), floor: at, ..p.clone() }));

    upper.objects.insert(STRAY.to_string(), ObjectKind::Stray);
    upper.objects.insert(CRACK.to_string(), ObjectKind::Crack);
    for (id, floor, (x, y), dir) in [
        (STRAY, host, home, None),
        (CRACK, host, crack, Some(StairDir::Down)),
        (CRACK, at, (door.x, door.y), Some(StairDir::Up)),
    ] {
        let g = &mut upper.grids[floor];
        let w = g.width;
        g.cells[y * w + x].object = Some(id.to_string());
        upper.placements.push(Placement { id: id.to_string(), floor, x, y, dir });
    }
    upper
}

type Cell2 = (usize, usize);

/// Where on `floor` the slime is met and where it goes: near the way through, and then well
/// away from it to the foot of a wall.
fn way_home(d: &DungeonDef, floor: usize, rng: &mut u64) -> Option<(Cell2, Cell2)> {
    const OFF_THE_WAY: usize = 6;
    const SEEN_FROM_THE_WAY: usize = 3;
    const WALK: std::ops::RangeInclusive<usize> = 24..=44;
    let g = &d.grids[floor];
    let up = d.placements.iter().find(|p| p.floor == floor && p.dir == Some(StairDir::Up))?;
    let on = d.way_on(floor).next()?;
    let from_up = steps(d, floor, (up.x, up.y));
    let from_on = steps(d, floor, on);
    let through = *from_up.get(&on)?;
    // How many steps longer the way through is by this cell, halved: how far off it lies.
    let off = |c: &Cell2| Some((from_up.get(c)? + from_on.get(c)? - through) / 2);
    let bare = |(x, y): Cell2| {
        let around = |r: usize| {
            (y.saturating_sub(r)..=(y + r).min(g.height - 1))
                .flat_map(move |y| (x.saturating_sub(r)..=(x + r).min(g.width - 1)).map(move |x| (x, y)))
        };
        around(2).all(|(x, y)| g.at(x, y).object.is_none()) && {
            let way: Vec<_> = d.exits.iter().filter(|e| e.floor == floor).map(|e| (e.x, e.y)).collect();
            around(3).all(|c| !way.contains(&c))
        }
    };
    let mut cells: Vec<Cell2> = from_up.keys().copied().filter(|c| bare(*c)).collect();
    cells.sort_unstable();
    let under_a_wall = |&(x, y): &Cell2| {
        y > 0
            && (x.saturating_sub(1)..=(x + 1).min(g.width - 1)).all(|x| g.at(x, y - 1).tile == Tile::Wall)
            && [x.wrapping_sub(1), x + 1].iter().all(|&x| x < g.width && g.at(x, y).tile == Tile::Floor)
    };
    let mut cracks: Vec<Cell2> =
        cells.iter().copied().filter(under_a_wall).filter(|c| off(c).is_some_and(|n| n >= OFF_THE_WAY)).collect();
    shuffle(&mut cracks, rng);
    cracks.into_iter().find_map(|crack| {
        let road = steps(d, floor, crack);
        let homes: Vec<Cell2> = cells
            .iter()
            .copied()
            .filter(|c| road.get(c).is_some_and(|n| WALK.contains(n)))
            .filter(|c| off(c).is_some_and(|n| n <= SEEN_FROM_THE_WAY))
            .collect();
        let pick = splitmix64(rng) as usize;
        (!homes.is_empty()).then(|| (homes[pick % homes.len()], crack))
    })
}

/// Steps from `from` to every cell of `floor` that can be walked to, doors shut.
pub fn steps(d: &DungeonDef, floor: usize, from: Cell2) -> std::collections::HashMap<Cell2, usize> {
    let g = &d.grids[floor];
    let open = |(x, y): Cell2| {
        x < g.width && y < g.height && {
            let c = g.at(x, y);
            let shut = |id| matches!(d.objects.get(id), Some(k) if k.is_barrier() || *k == ObjectKind::Block);
            c.tile == Tile::Floor && !c.object.as_ref().is_some_and(shut)
        }
    };
    let mut out = std::collections::HashMap::from([(from, 0)]);
    let mut queue = std::collections::VecDeque::from([from]);
    while let Some((x, y)) = queue.pop_front() {
        let n = out[&(x, y)] + 1;
        for next in [(x + 1, y), (x.wrapping_sub(1), y), (x, y + 1), (x, y.wrapping_sub(1))] {
            if open(next) && !out.contains_key(&next) {
                out.insert(next, n);
                queue.push_back(next);
            }
        }
    }
    out
}

/// Room for a stair near `floor`'s exit: clear on every side, and far enough off to be told
/// from it.
fn stair_spot(d: &DungeonDef, floor: usize) -> Option<(usize, usize)> {
    const REACH: usize = 3;
    let exit = d.exits.iter().find(|p| p.floor == floor)?;
    let g = &d.grids[floor];
    let apart = |x: usize, y: usize| x.abs_diff(exit.x).max(y.abs_diff(exit.y));
    let clear = |x: usize, y: usize| {
        (y - 1..=y + 1).all(|y| {
            (x - 1..=x + 1).all(|x| {
                let c = g.at(x, y);
                c.tile == Tile::Floor && c.object.is_none() && (x, y) != (exit.x, exit.y)
            })
        })
    };
    (1..g.height - 1)
        .flat_map(|y| (1..g.width - 1).map(move |x| (x, y)))
        .filter(|&(x, y)| apart(x, y) <= REACH && clear(x, y))
        .max_by_key(|&(x, y)| apart(x, y))
}

/// CANON D27 (DG-34). A tier may stand one boss floor deeper than its rank and no further,
/// so the deep floors never draw the easiest. Its own stream of the seed, so adding it
/// moved no floor order or goal.
fn draw_bosses(d: &mut DungeonDef, seed: u64) {
    let Some(top) = d.boss_tiers.len().checked_sub(1) else { return };
    let boss_floors: Vec<usize> = (0..d.grids.len()).filter(|&f| d.bosses_on(f).next().is_some()).collect();
    let Some((&last, middle)) = boss_floors.split_last() else { return };
    let sprite_of = |d: &DungeonDef, id: &str| match d.objects.get(id) {
        Some(ObjectKind::Boss { sprite, .. }) => Some(sprite.clone()),
        _ => None,
    };
    let mut used: Vec<String> = d.bosses_on(last).filter_map(|id| sprite_of(d, id)).collect();
    let mut rng = seed ^ 0xD34B_055D_34B0_55D3;
    for (rank, &floor) in middle.iter().enumerate() {
        let deepest = rank.min(top);
        let open = |from: usize| -> Vec<String> {
            d.boss_tiers[from..=deepest].iter().flatten().filter(|b| !used.contains(b)).cloned().collect()
        };
        let mut pool = open(deepest.saturating_sub(1));
        if pool.is_empty() {
            pool = open(0);
        }
        if pool.is_empty() {
            continue;
        }
        let pick = pool[(splitmix64(&mut rng) % pool.len() as u64) as usize].clone();
        let ids: Vec<String> = d.bosses_on(floor).cloned().collect();
        for id in ids {
            if let Some(ObjectKind::Boss { sprite, .. }) = d.objects.get_mut(&id) {
                *sprite = pick.clone();
            }
        }
        used.push(pick);
    }
}

/// Level `level`'s share of the traps the floor at `at` carries.
fn share_of_traps(def: &DungeonDef, at: usize, level: usize) -> Option<usize> {
    let quotas: Vec<usize> = def.floor_span(at).filter_map(|f| def.grids[f].traps).collect();
    if quotas.is_empty() {
        return None;
    }
    let total: usize = quotas.iter().sum();
    let spots = |f: usize| def.traps_on(f).count();
    let room: usize = def.floor_span(level).map(spots).sum();
    let before: usize = (*def.floor_span(level).start()..level).map(spots).sum();
    let upto = |n: usize| (total * n).checked_div(room).unwrap_or(0);
    Some(upto(before + spots(level)) - upto(before))
}

/// How many monsters fight across every level of the floor `grid` belongs to.
fn floor_bodies(d: &DungeonDef, grid: usize) -> u32 {
    d.floor_span(grid).map(|level| bodies(d, level)).sum()
}

/// How many monsters fight on `floor`, which is what its XP is paid against.
fn bodies(d: &DungeonDef, floor: usize) -> u32 {
    d.placements
        .iter()
        .filter(|p| p.floor == floor)
        .filter_map(|p| match d.objects.get(&p.id) {
            Some(ObjectKind::Spawn { count, .. }) => Some(*count),
            _ => None,
        })
        .sum()
}

/// How many packs are placed on `floor`.
fn spawns(d: &DungeonDef, floor: usize) -> usize {
    d.placements
        .iter()
        .filter(|p| p.floor == floor && matches!(d.objects.get(&p.id), Some(ObjectKind::Spawn { .. })))
        .count()
}

/// The escape clock for the floor `floor` is the last level of: it runs from the floor's
/// first level, so it allows for the walk and the packs of every level.
fn escape_limit(d: &DungeonDef, floor: usize, rules: &DrawRules) -> Option<u32> {
    let (mut cells, mut packs) = (0, 0);
    for level in d.floor_span(floor) {
        cells += fastest_walk(d, level)?;
        packs += spawns(d, level);
    }
    let walk = cells as f64 / rules.tiles_per_sec.max(f64::EPSILON);
    Some((walk * rules.escape_walk_mult + packs as f64 * rules.escape_secs_per_pack).ceil() as u32)
}

/// A hold long enough for its waves to send `survive_pack_share` of `packs`.
fn hold_secs(packs: usize, rules: &DrawRules) -> u32 {
    let sent = (packs as f64 * rules.survive_pack_share).ceil().max(1.0);
    let waves = (sent / f64::from(rules.survive_wave_packs.max(1))).ceil() as u32;
    waves.max(1) * rules.survive_wave_secs.max(1)
}

fn is_boss(def: &DungeonDef, floor: usize) -> bool {
    def.floor_span(floor).any(|g| def.bosses_on(g).next().is_some())
}

/// The depths (from 0) a draw may trade floors between: the boss floors among
/// themselves, or the rest, never the first or the last.
fn slots(def: &DungeonDef, floors: &[usize], boss: bool) -> Vec<usize> {
    (1..floors.len().saturating_sub(1)).filter(|&d| is_boss(def, floors[d]) == boss).collect()
}

/// Every depth, counting from 1, that the authored floor holding grid `grid` can stand
/// at in a run. A shop is no depth.
pub fn possible_depths(def: &DungeonDef, grid: usize) -> Vec<usize> {
    if def.grids.get(grid).is_none_or(|g| g.shop) {
        return Vec::new();
    }
    let floors: Vec<usize> = (0..def.grids.len()).filter(|f| !def.grids[*f].shop && !def.grids[*f].continues).collect();
    let first = *def.floor_span(grid).start();
    let Some(at) = floors.iter().position(|&f| f == first) else { return Vec::new() };
    if !def.drawn || floors.len() <= 2 || at == 0 || at == floors.len() - 1 {
        return vec![at + 1];
    }
    slots(def, &floors, is_boss(def, first)).into_iter().map(|d| d + 1).collect()
}

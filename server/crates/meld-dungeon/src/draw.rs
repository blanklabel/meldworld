//! A drawn delve (CANON D27): each run reshuffles which authored floor stands at each
//! depth and what goal it carries, from the run seed alone.

use crate::model::{DungeonDef, FloorGoals, ObjectKind, StairDir};
use crate::validate::fastest_walk;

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
/// belong to the depth, and so does the XP the depth pays: a floor with fewer monsters
/// pays more for each. Everything else comes with the floor. A boss floor keeps
/// `beat_boss`; every other floor draws an escape clock, a level gate or a hold.
pub fn draw(def: &DungeonDef, seed: u64, rules: &DrawRules) -> DungeonDef {
    let n = def.grids.len();
    let mut rng = seed ^ 0xD27D_27D2_7D27_D27D;
    let is_boss = |f: usize| def.bosses_on(f).next().is_some();
    let mut order: Vec<usize> = (0..n).collect();
    if n > 2 {
        for boss in [true, false] {
            let slots: Vec<usize> = (1..n - 1).filter(|&f| is_boss(f) == boss).collect();
            let mut drawn = slots.clone();
            shuffle(&mut drawn, &mut rng);
            for (slot, from) in slots.into_iter().zip(drawn) {
                order[slot] = from;
            }
        }
    }
    let mut depth_of = vec![0; n];
    for (depth, &from) in order.iter().enumerate() {
        depth_of[from] = depth;
    }

    let mut out = def.clone();
    out.grids = order
        .iter()
        .enumerate()
        .map(|(depth, &from)| {
            let mut g = def.grids[from].clone();
            g.levels = def.grids[depth].levels;
            g.xp_percent = def.grids[depth].xp_percent.map(|pct| {
                let (want, have) = (bodies(def, depth), bodies(def, from));
                if have == 0 {
                    pct
                } else {
                    (pct as u64 * want as u64).div_ceil(have as u64) as u32
                }
            });
            g
        })
        .collect();
    for p in out.placements.iter_mut().chain(out.entrances.iter_mut()).chain(out.exits.iter_mut()) {
        p.floor = depth_of[p.floor];
    }

    let stair_down_from = |f: usize| {
        def.placements
            .iter()
            .find(|p| p.floor == f && p.dir == Some(StairDir::Down))
            .map(|p| p.id.clone())
    };
    let links: Vec<Option<String>> = (0..n.saturating_sub(1)).map(stair_down_from).collect();
    for p in out.placements.iter_mut() {
        if !matches!(def.objects.get(&p.id), Some(ObjectKind::Stair)) {
            continue;
        }
        let link = match p.dir {
            Some(StairDir::Down) => links.get(p.floor),
            Some(StairDir::Up) => p.floor.checked_sub(1).and_then(|d| links.get(d)),
            None => None,
        };
        if let Some(Some(id)) = link {
            p.id = id.clone();
        }
    }

    for depth in 0..n {
        if out.bosses_on(depth).next().is_some() {
            continue;
        }
        let roll = splitmix64(&mut rng) % 3;
        let level = out.grids[depth].levels.map(|[lo, hi]| {
            lo + ((hi.saturating_sub(lo)) as f64 * rules.reach_level_share).round() as u32
        });
        let packs = spawns(&out, depth);
        out.grids[depth].goals = match (roll, level) {
            (1, Some(level)) => FloorGoals { reach_level: Some(level), ..Default::default() },
            (2, _) if packs > 0 => FloorGoals { survive: Some(hold_secs(packs, rules)), ..Default::default() },
            _ => FloorGoals { time_limit: escape_limit(&out, depth, rules), ..Default::default() },
        };
    }
    draw_bosses(&mut out, seed);
    out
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

/// How many monsters fight on `floor`, which is what its XP is paid against.
fn bodies(d: &DungeonDef, floor: usize) -> u32 {
    d.placements
        .iter()
        .filter(|p| p.floor == floor)
        .filter_map(|p| match d.objects.get(&p.id) {
            Some(ObjectKind::Spawn { count }) => Some(*count),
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

fn escape_limit(d: &DungeonDef, floor: usize, rules: &DrawRules) -> Option<u32> {
    let walk = fastest_walk(d, floor)? as f64 / rules.tiles_per_sec.max(f64::EPSILON);
    Some((walk * rules.escape_walk_mult + spawns(d, floor) as f64 * rules.escape_secs_per_pack).ceil() as u32)
}

/// A hold long enough for its waves to send `survive_pack_share` of `packs`.
fn hold_secs(packs: usize, rules: &DrawRules) -> u32 {
    let sent = (packs as f64 * rules.survive_pack_share).ceil().max(1.0);
    let waves = (sent / f64::from(rules.survive_wave_packs.max(1))).ceil() as u32;
    waves.max(1) * rules.survive_wave_secs.max(1)
}

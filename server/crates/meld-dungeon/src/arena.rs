//! Boss arenas (FS-4). The draw moves bosses between floors, so a room belongs to the boss.

use std::collections::{HashSet, VecDeque};

use crate::error::DungeonError;
use crate::model::{DungeonDef, Grid, ObjectKind, Tile};

/// Offsets from the boss.
pub type Arena = Vec<[i32; 2]>;

fn bad(boss: &str, reason: String) -> DungeonError {
    DungeonError::BadTable { id: format!("arena.{boss}"), reason }
}

/// Read `[arena.<boss>]`'s picture: `@` is the boss, `#` a wall, `.` whatever is there.
pub(crate) fn parse(boss: &str, picture: &str) -> Result<Arena, DungeonError> {
    let (mut walls, mut at) = (Vec::new(), None);
    for (y, line) in picture.trim_matches('\n').lines().enumerate() {
        for (x, glyph) in line.chars().enumerate() {
            let here = [x as i32, y as i32];
            match glyph {
                '#' => walls.push(here),
                '@' if at.is_none() => at = Some(here),
                '@' => return Err(bad(boss, "more than one `@`".into())),
                '.' => {}
                other => return Err(bad(boss, format!("{other:?} is not `#`, `.` or `@`"))),
            }
        }
    }
    let [bx, by] = at.ok_or_else(|| bad(boss, "no `@` for the boss".into()))?;
    Ok(walls.into_iter().map(|[x, y]| [x - bx, y - by]).collect())
}

/// `(floor, x, y, boss)`.
pub fn stands(d: &DungeonDef) -> Vec<(usize, usize, usize, String)> {
    let mut on: Vec<_> = d
        .placements
        .iter()
        .filter_map(|p| match d.objects.get(&p.id) {
            Some(ObjectKind::Boss { sprite, .. }) => Some((p.floor, p.x, p.y, sprite.clone())),
            _ => None,
        })
        .collect();
    on.sort();
    let Some(last) = on.last().map(|b| b.0) else { return on };
    let drawn: Vec<&String> = d.boss_tiers.iter().flatten().collect();
    on.into_iter()
        .flat_map(|(f, x, y, own)| {
            let who = if f == last || drawn.is_empty() {
                vec![own]
            } else {
                drawn.iter().map(|b| b.to_string()).collect()
            };
            who.into_iter().map(move |b| (f, x, y, b))
        })
        .collect()
}

/// Only bare floor becomes wall.
pub fn raise(g: &mut Grid, (bx, by): (usize, usize), arena: &Arena) {
    for (x, y) in cells(g, (bx, by), arena) {
        let cell = &mut g.cells[y * g.width + x];
        if cell.tile == Tile::Floor && cell.object.is_none() {
            cell.tile = Tile::Wall;
        }
    }
}

fn cells(g: &Grid, (bx, by): (usize, usize), arena: &Arena) -> Vec<(usize, usize)> {
    arena
        .iter()
        .map(|[dx, dy]| (bx as i32 + dx, by as i32 + dy))
        .filter(|&(x, y)| x >= 0 && y >= 0 && (x as usize) < g.width && (y as usize) < g.height)
        .map(|(x, y)| (x as usize, y as usize))
        .collect()
}

pub(crate) fn raise_all(d: &mut DungeonDef) {
    let arenas = std::mem::take(&mut d.arenas);
    for p in &d.placements {
        if let Some(ObjectKind::Boss { sprite, .. }) = d.objects.get(&p.id) {
            if let Some(arena) = arenas.get(sprite) {
                raise(&mut d.grids[p.floor], (p.x, p.y), arena);
            }
        }
    }
}

/// Must fit every floor its boss may be drawn onto, and shut nobody out.
pub(crate) fn check(d: &DungeonDef, errs: &mut Vec<DungeonError>) {
    if d.arenas.is_empty() {
        return;
    }
    if !d.drawn {
        errs.push(bad("*", "only a drawn delve moves its bosses; draw the room on the floor".into()));
        return;
    }
    let stands = stands(d);
    for (boss, arena) in &d.arenas {
        let mut placed = false;
        for (floor, x, y, _) in stands.iter().filter(|s| s.3 == *boss) {
            placed = true;
            let before = &d.grids[*floor];
            if let Some((ox, oy)) = cells(before, (*x, *y), arena).into_iter().find(|&(x, y)| before.at(x, y).object.is_some()) {
                errs.push(bad(boss, format!("floor {floor} has something standing at ({ox}, {oy})")));
                continue;
            }
            let mut after = before.clone();
            raise(&mut after, (*x, *y), arena);
            let reached = flood(&after, (*x, *y));
            let lost = flood(before, (*x, *y))
                .into_iter()
                .find(|c| after.at(c.0, c.1).tile != Tile::Wall && !reached.contains(c));
            if let Some((lx, ly)) = lost {
                errs.push(bad(boss, format!("on floor {floor} it shuts off ({lx}, {ly})")));
            }
        }
        if !placed {
            errs.push(bad(boss, "that boss never stands in this delve".into()));
        }
    }
}

fn flood(g: &Grid, from: (usize, usize)) -> HashSet<(usize, usize)> {
    let mut seen = HashSet::from([from]);
    let mut queue = VecDeque::from([from]);
    while let Some((x, y)) = queue.pop_front() {
        for (nx, ny) in [(x + 1, y), (x.wrapping_sub(1), y), (x, y + 1), (x, y.wrapping_sub(1))] {
            if nx < g.width && ny < g.height && g.at(nx, ny).tile == Tile::Floor && seen.insert((nx, ny)) {
                queue.push_back((nx, ny));
            }
        }
    }
    seen
}

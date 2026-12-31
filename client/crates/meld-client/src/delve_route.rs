//! `MELD_TAKE_STAIRS` (DEV/QA): autoplay walks a delve to the way down instead of due east.
//!
//! It knows only what the party has seen (DG-20), so it walks to the nearest edge of the
//! dark until the stair turns up, keeping off the packs where there is a way round them.
//! `MELD_FOLLOW` goes after the slime that is going home instead (DG-87), then down the crack
//! it opens, then up to whoever is there.

use std::collections::{HashMap, HashSet, VecDeque};

use bevy::prelude::*;
use meld_client::net::EntityKind;
use meld_proto::bosses::HIDDEN;

use crate::{Overworld, Session};

type Cell = (i32, i32);

/// Cells kept clear of a pack, so walking past one is not walking into it.
const PACK_BERTH: i32 = 4;

#[derive(Default)]
pub(crate) struct Route {
    floor: Option<u32>,
    walls: HashSet<Cell>,
    seen: HashSet<Cell>,
    read: u64,
    heading: Option<Vec2>,
    /// The floor the slime was met on: its crack leads down, and the one below leads back.
    met_on: Option<u32>,
    /// Sets of points lying the wrong way when they were last in view.
    levers: HashSet<Cell>,
    /// Edges of the dark the party has stood on, which have nothing more to show it.
    stood: HashSet<Cell>,
    /// Where it was last seen, until the party has looked there.
    last_seen: Option<Cell>,
    /// Where it was at each of its last looks, to see that it is getting nowhere.
    lately: VecDeque<Cell>,
    /// Looks it goes on hunting for, and where it wanders to while it sees nothing to fight.
    hunt: u32,
    beat: Option<Cell>,
    /// The cell it was last walking to, and those it could not get into: a shut stair is one.
    next: Option<Cell>,
    bumped: HashSet<Cell>,
}

/// Looks (10 a second) without leaving a few cells before it goes looking for a fight: a pack is
/// in the way, or the way down wants a level it has not got.
const GETTING_NOWHERE: usize = 80;
const HUNTS_FOR: u32 = 600;

fn near(a: Cell, b: Cell, by: i32) -> bool {
    (a.0 - b.0).abs() <= by && (a.1 - b.1).abs() <= by
}

fn beside((x, y): Cell) -> [Cell; 4] {
    [(x + 1, y), (x, y + 1), (x - 1, y), (x, y - 1)]
}

fn path(from: Cell, open: impl Fn(Cell) -> bool, wanted: impl Fn(Cell) -> bool) -> Option<Vec<Cell>> {
    let mut came: HashMap<Cell, Cell> = HashMap::from([(from, from)]);
    let mut queue = VecDeque::from([from]);
    while let Some(at) = queue.pop_front() {
        if at != from && wanted(at) {
            let mut steps = vec![at];
            while let Some(&back) = came.get(&steps[steps.len() - 1]).filter(|&&c| c != from) {
                steps.push(back);
            }
            steps.reverse();
            return Some(steps);
        }
        for next in beside(at) {
            if !came.contains_key(&next) && open(next) {
                came.insert(next, at);
                queue.push_back(next);
            }
        }
    }
    None
}

impl Route {
    pub(crate) fn heading(&mut self, world: &Overworld, session: &Session, floor: u32) -> Option<Vec2> {
        if self.read != world.seq {
            self.read = world.seq;
            self.heading = self.plan(world, session, floor);
        }
        self.heading
    }

    fn plan(&mut self, world: &Overworld, session: &Session, floor: u32) -> Option<Vec2> {
        let me = world.entities.get(&session.player_id)?;
        let fog = world.fog.as_ref().filter(|f| f.floor == floor)?;
        let at = (me.x.floor() as i32, me.y.floor() as i32);
        if self.floor != Some(floor) {
            *self = Route { floor: Some(floor), read: self.read, met_on: self.met_on, ..default() };
        }
        self.seen.extend(
            (fog.y0..fog.y0 + fog.h)
                .flat_map(|y| (fog.x0..fog.x0 + fog.w).map(move |x| (x, y)))
                .filter(|&(x, y)| fog.at(x, y) >= 1)
                .map(|(x, y)| (x as i32, y as i32)),
        );
        self.stood.insert(at);
        self.lately.push_back(at);
        if self.lately.len() > GETTING_NOWHERE {
            self.lately.pop_front();
        }
        let stuck = self.lately.len() == GETTING_NOWHERE && self.lately.iter().all(|&c| near(c, at, 6));
        // A drawn stair is named for the floor it leads down from. An authored one (S6) is only
        // sent if it goes down.
        let way_down = format!("dstair-{floor}-stair-{floor}");
        let authored = format!("dstair-{floor}-S");
        let (mut stairs, mut packs) = (HashSet::new(), Vec::new());
        let follow = crate::flags::follow_flag();
        let mut stray = None;
        let (mut rails, mut shut, mut red) = (HashSet::new(), HashSet::new(), HashSet::new());
        for (id, e) in &world.entities {
            let cell = (e.x.floor() as i32, e.y.floor() as i32);
            match e.kind {
                EntityKind::Obstacle if id.starts_with("ddoor-") => {
                    shut.insert(cell);
                }
                EntityKind::Device if id.starts_with("drw-") && e.name.as_deref() == Some("points") => {
                    self.walls.insert(cell);
                    if e.radius < 0.5 {
                        self.levers.insert(cell);
                    } else {
                        self.levers.remove(&cell);
                    }
                }
                EntityKind::Device if id.starts_with("drail-") && e.radius > 0.5 => {
                    rails.insert(cell);
                }
                EntityKind::Device if id.starts_with("dtable-") => {
                    self.walls.insert(cell);
                }
                EntityKind::Device if e.name.as_deref().is_some_and(|n| n.starts_with("runner_")) => {
                    red.insert(cell);
                }
                // A way out ends the run, so it is walked round like a wall.
                EntityKind::Obstacle | EntityKind::Portal | EntityKind::Vendor => {
                    self.walls.insert(cell);
                }
                EntityKind::Stair if (*id == way_down || id.starts_with(&authored)) && !follow => {
                    stairs.insert(cell);
                }
                EntityKind::Stair => {
                    self.walls.insert(cell);
                }
                EntityKind::Monster if follow && e.name.as_deref() == Some("slimeling") => stray = Some(cell),
                EntityKind::Monster if follow && e.boss.as_deref() == Some(HIDDEN) => {
                    stairs.insert(cell);
                }
                EntityKind::Crack if follow && self.met_on == Some(floor) => {
                    stairs.insert(cell);
                }
                // On the Rabbit Run the way down is to catch it (DG-200).
                EntityKind::Monster if e.name.as_deref().is_some_and(|n| n.ends_with("_rabbit")) => {
                    stairs.insert(cell);
                }
                EntityKind::Monster => packs.push(cell),
                _ => {}
            }
        }
        if let Some(cell) = stray {
            self.met_on = Some(floor);
            // It goes nowhere while somebody is in its way.
            if near(cell, at, 2) {
                let open = |c: Cell| self.seen.contains(&c) && !self.walls.contains(&c) && c != cell;
                let next = path(at, open, |c| !near(c, cell, 3))?[0];
                return Vec2::new(next.0 as f32 + 0.5 - me.x, next.1 as f32 + 0.5 - me.y).try_normalize();
            }
            self.last_seen = Some(cell);
        }
        self.last_seen = self.last_seen.filter(|&c| !near(c, at, 1));
        if let Some(cell) = self.last_seen {
            stairs = HashSet::from([cell]);
        }
        let bumped = self.bumped.clone();
        let floor_at = |c: Cell| self.seen.contains(&c) && !self.walls.contains(&c) && !shut.contains(&c) && !bumped.contains(&c);
        let lever = |c: Cell| self.levers.contains(&c);
        let clear = |c: Cell| floor_at(c) && !red.contains(&c) && !packs.iter().any(|&p| near(c, p, PACK_BERTH));
        let dark = |c: Cell| !self.stood.contains(&c) && beside(c).iter().any(|n| !self.seen.contains(n));
        let stair = |c: Cell| stairs.contains(&c);
        let to_lever = |c: Cell| lever(c) || floor_at(c);
        let foe = |c: Cell| packs.contains(&c);
        self.hunt = if stuck { HUNTS_FOR } else { self.hunt.saturating_sub(1) };
        if self.beat.is_some_and(|c| near(c, at, 2)) {
            (self.hunt, self.beat) = (0, None);
            self.lately.clear();
            self.bumped.clear();
        } else if stuck {
            if self.lately.iter().all(|&c| near(c, at, 1)) {
                self.bumped.extend(self.next);
            }
            let trodden = self.stood.iter().copied().filter(|&c| floor_at(c) && !near(c, at, 4));
            self.beat = trodden.min_by_key(|c| (c.0 as u64 * 7919 + c.1 as u64 * 104_729 + world.seq * 31) % 997);
            self.lately.clear();
        }
        let hunted = (self.hunt > 0).then(|| {
            path(at, |c| floor_at(c) || foe(c), foe).or_else(|| path(at, floor_at, |c| Some(c) == self.beat))
        });
        let steps = hunted
            .flatten()
            .or_else(|| path(at, clear, stair))
            .or_else(|| path(at, floor_at, stair))
            .or_else(|| path(at, to_lever, lever))
            .or_else(|| path(at, clear, dark))
            .or_else(|| path(at, floor_at, dark))?;
        if rails.contains(&steps[0]) && !rails.contains(&at) {
            return None;
        }
        self.next = Some(steps[0]);
        let next = Vec2::new(steps[0].0 as f32 + 0.5, steps[0].1 as f32 + 0.5);
        (next - Vec2::new(me.x, me.y)).try_normalize()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thing(kind: EntityKind, x: i32, y: i32) -> crate::OwEntity {
        crate::overworld::tests::ent(kind, x as f32 + 0.5, y as f32 + 0.5)
    }

    /// A walled 9x5 room: in by a stair on the left, down by one on the right, with a wall
    /// across the middle that is open only along the bottom.
    fn room(at: Cell, sees_all: bool) -> (Overworld, Session) {
        let mut world = Overworld { seq: 1, ..Default::default() };
        for x in 0..9 {
            for y in 0..5 {
                let edge = x == 0 || y == 0 || x == 8 || y == 4;
                if edge || (x == 4 && y != 3) {
                    world.entities.insert(format!("dwall-1-{x}-{y}"), thing(EntityKind::Obstacle, x, y));
                }
            }
        }
        world.entities.insert("dstair-1-stair-0".into(), thing(EntityKind::Stair, 1, 1));
        if sees_all {
            world.entities.insert("dstair-1-stair-1".into(), thing(EntityKind::Stair, 7, 1));
        }
        world.entities.insert("me".into(), thing(EntityKind::Player, at.0, at.1));
        world.fog = Some(meld_proto::realtime::movement::DelveFog {
            floor: 1,
            x0: 0,
            y0: 0,
            w: 9,
            h: 5,
            cells: (0..45).map(|i| if sees_all || i % 9 < 6 { '2' } else { '0' }).collect(),
        });
        (world, Session { player_id: "me".into(), ..Default::default() })
    }

    fn walk(sees_all: bool) -> Cell {
        let mut route = Route::default();
        let mut at = (1, 1);
        for step in 0..30 {
            let (mut world, session) = room(at, sees_all);
            world.seq = step + 1;
            let Some(way) = route.heading(&world, &session, 1) else { break };
            at = (at.0 + way.x.round() as i32, at.1 + way.y.round() as i32);
            if at == (7, 1) {
                break;
            }
        }
        at
    }

    #[test]
    fn it_walks_round_the_wall_to_the_stair_down() {
        assert_eq!(walk(true), (7, 1));
    }

    #[test]
    fn it_goes_looking_for_a_fight_when_the_stair_will_not_let_it_in() {
        let mut route = Route::default();
        let mut at = (1, 1);
        let mut left = false;
        for step in 0..400 {
            let (mut world, session) = room(at, true);
            world.seq = step + 1;
            let Some(way) = route.heading(&world, &session, 1) else { continue };
            let to = (at.0 + way.x.round() as i32, at.1 + way.y.round() as i32);
            if to != (7, 1) {
                at = to;
            }
            left |= step > 100 && at.0 < 5;
        }
        assert!(left, "it stood at the shut stair");
    }

    #[test]
    fn it_walks_to_the_dark_until_the_stair_is_seen() {
        let end = walk(false);
        assert!(end.0 >= 5, "stopped at {end:?}, short of what it has not seen");
    }
}

//! The Rabbit Run (DG-200): what runs down it, and how often it has got away.

use std::collections::{HashMap, HashSet};

use meld_dungeon_content::{DungeonDef, Id, ObjectKind, Tile};
use meld_proto::common::Position;

use crate::gathering::{apart, cell, centre, next, steps, Cell, Near};

/// The cast of the spawn that is chased.
pub const CAST: &str = "rabbit";

/// `[rabbit_run]`, in cells and seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Chase {
    pub sees: f64,
    pub caught: f64,
    pub head_start: f64,
    /// For each time it has got away, from none.
    pub speeds: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mishap {
    /// `running` if it was caught before it got to its hole.
    Caught { player: String, running: bool },
    /// The last time.
    TurnedRound(String),
}

#[derive(Debug, Clone)]
pub struct Rabbit {
    pub floor: usize,
    pub id: Id,
    pub boss: Id,
    /// Where each lap ends, the boss's own spot last.
    stops: Vec<Cell>,
    /// Steps left to each of `stops`, round every trap.
    roads: Vec<HashMap<Cell, usize>>,
    escapes: usize,
    pos: (f64, f64),
    facing: (f64, f64),
    running: bool,
}

impl Rabbit {
    /// The floor of `def` with a rabbit on it, if one has.
    pub fn of(def: &DungeonDef) -> Option<Rabbit> {
        let is_it = |k: &ObjectKind| matches!(k, ObjectKind::Spawn { cast: Some(c), .. } if c == CAST);
        let p = def.placements.iter().find(|p| def.objects.get(&p.id).is_some_and(is_it))?;
        let grid = &def.grids[p.floor];
        let on = |want: &dyn Fn(&ObjectKind) -> bool| -> Vec<(Id, Cell)> {
            let here = def.placements.iter().filter(|o| o.floor == p.floor);
            here.filter(|o| def.objects.get(&o.id).is_some_and(want)).map(|o| (o.id.clone(), (o.x, o.y))).collect()
        };
        let (boss, seat) = on(&|k| matches!(k, ObjectKind::Boss { .. })).pop()?;
        let mut stops: Vec<Cell> = on(&|k| *k == ObjectKind::Burrow).into_iter().map(|(_, c)| c).collect();
        stops.sort_unstable();
        stops.push(seat);
        let near = |(x, y): Cell| (x.saturating_sub(1)..=x + 1).flat_map(move |x| (y.saturating_sub(1)..=y + 1).map(move |y| (x, y)));
        let rigged: HashSet<Cell> = on(&|k| matches!(k, ObjectKind::Trap { .. })).into_iter().flat_map(|(_, c)| near(c)).collect();
        let open = |(x, y): Cell| x < grid.width && y < grid.height && grid.at(x, y).tile == Tile::Floor;
        let roads = stops.iter().map(|&stop| steps(stop, |c| open(c) && !rigged.contains(&c))).collect();
        Some(Rabbit {
            floor: p.floor,
            id: p.id.clone(),
            boss,
            stops,
            roads,
            escapes: 0,
            pos: centre((p.x, p.y)),
            facing: (0.0, 1.0),
            running: false,
        })
    }

    pub fn pos(&self) -> Position {
        Position::new(self.pos.0, self.pos.1)
    }

    pub fn facing(&self) -> (f64, f64) {
        self.facing
    }

    pub fn escapes(&self) -> usize {
        self.escapes
    }

    /// Which of its looks it wears. Sitting at the end of its run it is the plain one again.
    pub fn looks_like(&self) -> usize {
        match self.escapes {
            n if n + 1 < self.stops.len() => n,
            _ if self.cornered() => 0,
            n => n.saturating_sub(1),
        }
    }

    /// Whether it has got away as often as it is going to.
    pub fn is_the_last_time(&self) -> bool {
        self.escapes + 1 >= self.stops.len()
    }

    fn cornered(&self) -> bool {
        cell(self.pos) == self.stops[self.escapes]
    }

    pub fn step(&mut self, dt: f64, cfg: &Chase, people: &[Near<'_>], sees: impl Fn((f64, f64), (f64, f64)) -> bool) -> Option<Mishap> {
        let at = |p: &Near<'_>| (p.pos.x, p.pos.y);
        let nearest = people
            .iter()
            .filter(|p| p.free && sees(self.pos, at(p)))
            .map(|p| (p, apart(self.pos, at(p))))
            .min_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.player.cmp(b.0.player)));
        let was_running = std::mem::replace(&mut self.running, false);
        let (who, off) = nearest?;
        if off <= cfg.caught {
            let player = who.player.to_string();
            return Some(if self.is_the_last_time() { Mishap::TurnedRound(player) } else { Mishap::Caught { player, running: was_running } });
        }
        if self.cornered() {
            // The last time, it sits with its back to them.
            let away = if self.is_the_last_time() { 1.0 } else { -1.0 };
            self.facing = ((self.pos.0 - who.pos.x) * away / off, (self.pos.1 - who.pos.y) * away / off);
            return None;
        }
        if off > cfg.sees {
            self.facing = ((who.pos.x - self.pos.0) / off, (who.pos.y - self.pos.1) / off);
            return None;
        }
        self.running = true;
        let speed = cfg.speeds.get(self.escapes).or(cfg.speeds.last()).copied().unwrap_or(0.0);
        self.run(speed * dt);
        None
    }

    fn run(&mut self, mut far: f64) {
        while far > 1e-6 {
            let road = &self.roads[self.escapes];
            let here = cell(self.pos);
            let to = if self.cornered() { here } else { next(road, here).unwrap_or(here) };
            let c = centre(to);
            let gap = apart(self.pos, c);
            if gap <= 1e-6 {
                break;
            }
            self.facing = ((c.0 - self.pos.0) / gap, (c.1 - self.pos.1) / gap);
            let go = far.min(gap);
            self.pos = (self.pos.0 + self.facing.0 * go, self.pos.1 + self.facing.1 * go);
            far -= go;
        }
    }

    /// It has got out of a fight at `from`, and is on its way again.
    pub fn got_away(&mut self, from: Position, cfg: &Chase) {
        if self.is_the_last_time() {
            return;
        }
        self.escapes += 1;
        let from = (from.x, from.y);
        if self.roads[self.escapes].contains_key(&cell(from)) {
            self.pos = from;
        }
        self.run(cfg.head_start);
        self.running = false;
    }

    /// For `MELD_DELVE_FLOOR` and tests: as if it had got away `n` times, and was at the hole
    /// it got away from last.
    pub fn after(&mut self, n: usize) {
        self.escapes = n.min(self.stops.len() - 1);
        if let Some(&c) = self.escapes.checked_sub(1).and_then(|k| self.stops.get(k)) {
            self.pos = centre(c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chase() -> Chase {
        Chase { sees: 7.0, caught: 1.1, head_start: 9.0, speeds: vec![4.8, 5.0, 5.2, 5.4, 5.6] }
    }

    fn rabbit() -> Rabbit {
        Rabbit::of(meld_dungeon_content::by_name("rabbit_run").unwrap()).unwrap()
    }

    fn near(x: f64, y: f64) -> [Near<'static>; 1] {
        [Near { player: "p", pos: Position::new(x, y), free: true }]
    }

    const SEEN: fn((f64, f64), (f64, f64)) -> bool = |_, _| true;

    /// Run after it at `speed` until it is caught.
    fn hunt(r: &mut Rabbit, mut at: (f64, f64), speed: f64) -> (Mishap, (f64, f64)) {
        for _ in 0..3000 {
            if let Some(m) = r.step(0.1, &chase(), &near(at.0, at.1), SEEN) {
                return (m, at);
            }
            let gap = apart(at, r.pos).max(1e-9);
            let go = (speed * 0.1).min(gap);
            at = (at.0 + (r.pos.0 - at.0) / gap * go, at.1 + (r.pos.1 - at.1) / gap * go);
        }
        panic!("never caught, at {:?} after {} escapes", r.pos, r.escapes);
    }

    #[test]
    fn it_gets_away_four_times_and_turns_round_the_fifth() {
        let mut r = rabbit();
        let mut at = (4.5, r.pos.1);
        for n in 0..4 {
            assert_eq!(r.escapes(), n);
            let (m, from) = hunt(&mut r, at, 6.0);
            assert!(matches!(m, Mishap::Caught { .. }), "catch {n}: {m:?}");
            r.got_away(Position::new(from.0, from.1), &chase());
            assert!(r.pos.0 > from.0 + 4.0, "it is ahead again");
            at = from;
        }
        assert_eq!(hunt(&mut r, at, 6.0).0, Mishap::TurnedRound("p".into()));
    }

    #[test]
    fn somebody_slower_than_it_still_catches_it_at_its_hole() {
        let mut r = rabbit();
        let from = (4.5, r.pos.1);
        let (m, at) = hunt(&mut r, from, 3.0);
        assert_eq!(m, Mishap::Caught { player: "p".into(), running: false });
        assert!(apart(at, centre(r.stops[0])) < 2.0);
    }

    #[test]
    fn it_never_steps_on_or_beside_a_trap() {
        let def = meld_dungeon_content::by_name("rabbit_run").unwrap();
        let traps: Vec<Cell> = def.traps_on(0).map(|p| (p.x, p.y)).collect();
        assert!(traps.len() >= 20);
        let mut r = rabbit();
        while !r.is_the_last_time() {
            while !r.cornered() {
                r.run(0.2);
                let (x, y) = cell(r.pos);
                assert!(!traps.iter().any(|t| t.0.abs_diff(x) <= 1 && t.1.abs_diff(y) <= 1), "{:?}", (x, y));
            }
            let from = r.pos();
            r.got_away(from, &chase());
        }
    }

    #[test]
    fn it_waits_for_whoever_is_far_behind_or_out_of_sight() {
        let mut r = rabbit();
        let was = r.pos;
        assert_eq!(r.step(0.1, &chase(), &near(was.0 - 12.0, was.1), SEEN), None);
        assert_eq!(r.step(0.1, &chase(), &near(was.0 - 3.0, was.1), |_, _| false), None);
        assert_eq!(r.pos, was);
        assert!(r.facing.0 < 0.0, "looking back");
        r.step(0.1, &chase(), &near(was.0 - 3.0, was.1), SEEN);
        assert!(r.pos.0 > was.0);
    }
}

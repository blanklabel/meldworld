//! What Termina's floor runs on (DG-95): a train on a timetable, the points that send it, plates
//! that fill and let go, the signal box, and a Winder on its way to ground.

use std::collections::{HashMap, HashSet};

use meld_dungeon_content::{DungeonDef, Id, ObjectKind, Tile};
use meld_proto::common::Position;

use crate::gathering::{apart, cell, centre, next, steps, Cell, Near};
use crate::mix;

/// How the floor goes, in cells, seconds and ticks (`[railway]`).
#[derive(Debug, Clone, Copy)]
pub struct Timetable {
    pub every_ticks: u64,
    pub warn_ticks: u64,
    pub speed: f64,
    pub cars: usize,
    pub reach: f64,
    pub live_rest_ticks: u64,
    pub live_charge_ticks: u64,
    pub live_fire_ticks: u64,
    pub signal_show_ticks: u64,
    pub signal_gap_ticks: u64,
    pub signal_rest_ticks: u64,
    pub signal_wrong_ticks: u64,
    pub winder_runs: f64,
    pub winder_caught: f64,
}

/// From the middle of one car to the middle of the next.
const COUPLED: f64 = 1.25;
/// The first train is this share of the timetable away when somebody arrives.
const FIRST: u64 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mishap {
    /// The train went over a player, who is to be put down at the cell it names.
    Struck(String, Cell),
    Shocked(String),
    /// The same for a pack.
    RanOver(Id, Cell),
    PackShocked(Id),
    /// The train went through the buffer.
    Through(Id),
    /// Every signal, in the order it showed.
    Solved(Id),
    WinderCaught(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Live {
    Quiet,
    Filling,
    LettingGo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Dark,
    Lit,
    Wrong,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Car {
    pub pos: (f64, f64),
    pub facing: (f64, f64),
}

#[derive(Debug)]
struct Run {
    /// The tracks it has been sent down so far.
    sent: Vec<usize>,
    /// How far its nose is along them, in cells.
    along: f64,
    over: HashSet<String>,
}

#[derive(Debug)]
struct SignalBox {
    id: Id,
    pads: Vec<(Id, Cell)>,
    /// Which pad comes when.
    order: Vec<usize>,
    pressed: usize,
    wrong_until: u64,
    since: u64,
    solved: bool,
}

#[derive(Debug)]
struct Winder {
    pos: (f64, f64),
    facing: (f64, f64),
    hidden: bool,
}

#[derive(Debug)]
pub struct Railway {
    pub floor: usize,
    tracks: Vec<Vec<Cell>>,
    /// Track → its points, and where they lead as they lie and thrown.
    leads: HashMap<usize, (Id, usize, usize)>,
    thrown: HashSet<Id>,
    points: Vec<(Id, Cell)>,
    lamps: Vec<(Id, Cell)>,
    plates: Vec<(Id, Cell)>,
    buffer: Option<(Id, usize, Cell)>,
    wreck: Option<Car>,
    run: Option<Run>,
    next_at: Option<u64>,
    /// Ticks until the train is over each cell of track, where one is on its way.
    due: HashMap<Cell, u64>,
    signals: Option<SignalBox>,
    /// Who stood where when it was last looked at, so a step onto something counts once.
    stood: HashMap<String, Cell>,
    now: u64,
    ground: HashSet<Cell>,
    den: Option<Cell>,
    home: HashMap<Cell, usize>,
    winder: Option<Winder>,
}

fn at_line(line: &[Cell], along: f64) -> Option<Car> {
    let i = along.floor();
    if i < 0.0 {
        return None;
    }
    let a = *line.get(i as usize)?;
    let b = line.get(i as usize + 1).copied();
    let from = if i as usize > 0 { line[i as usize - 1] } else { a };
    let (dx, dy) = b.map_or((a.0 as f64 - from.0 as f64, a.1 as f64 - from.1 as f64), |b| (b.0 as f64 - a.0 as f64, b.1 as f64 - a.1 as f64));
    let (x, y) = centre(a);
    let k = along - i;
    b.is_some().then_some(Car { pos: (x + dx * k, y + dy * k), facing: (dx, dy) }).or((k < 1e-9).then_some(Car { pos: (x, y), facing: (dx, dy) }))
}

impl Railway {
    /// The floor of `def` with a railway, if one has.
    pub fn of(def: &DungeonDef) -> Option<Self> {
        let floor = def.grids.iter().position(|g| !g.rail.is_empty())?;
        let grid = &def.grids[floor];
        let on = |want: ObjectKind| -> Vec<(Id, Cell)> {
            let here = def.placements.iter().filter(|p| p.floor == floor && def.objects.get(&p.id) == Some(&want));
            here.map(|p| (p.id.clone(), (p.x, p.y))).collect()
        };
        let tracks: Vec<Vec<Cell>> = grid.rail.iter().map(|t| t.line.clone()).collect();
        let rails: HashSet<Cell> = tracks.iter().flatten().copied().collect();
        let shut = |x: usize, y: usize| grid.at(x, y).object.as_ref().and_then(|id| def.objects.get(id)).is_some_and(|k| k.is_barrier());
        let open: HashSet<Cell> =
            (0..grid.height).flat_map(|y| (0..grid.width).map(move |x| (x, y))).filter(|&(x, y)| grid.at(x, y).tile == Tile::Floor && !shut(x, y)).collect();
        let den = on(ObjectKind::Den).pop().map(|(_, c)| c);
        let buffer = on(ObjectKind::Buffer).pop().and_then(|(id, c)| Some((id, tracks.iter().position(|t| t.contains(&c))?, c)));
        let signals = on(ObjectKind::SignalBox).pop().map(|(id, _)| {
            let pads = on(ObjectKind::Signal);
            SignalBox { id, order: (0..pads.len()).collect(), pads, pressed: 0, wrong_until: 0, since: 0, solved: false }
        });
        Some(Railway {
            floor,
            leads: grid.rail.iter().enumerate().filter_map(|(i, t)| Some((i, t.points.clone()?))).collect(),
            tracks,
            thrown: HashSet::new(),
            points: on(ObjectKind::Points),
            lamps: on(ObjectKind::Lamp),
            plates: on(ObjectKind::Live),
            buffer,
            wreck: None,
            run: None,
            next_at: None,
            due: HashMap::new(),
            signals,
            stood: HashMap::new(),
            now: 0,
            home: den.map(|d| steps(d, |c| open.contains(&c))).unwrap_or_default(),
            ground: open.difference(&rails).copied().collect(),
            den,
            winder: None,
        })
    }

    /// Deal the signal box an order from this copy's own dice.
    pub fn roll(&mut self, seed: u64) {
        if let Some(b) = &mut self.signals {
            for i in (1..b.order.len()).rev() {
                b.order.swap(i, (mix(seed, &b.id, i as u64) % (i as u64 + 1)) as usize);
            }
        }
    }

    /// The way from the tunnel as the points lie now, from what a train has already been sent down.
    fn way(&self, sent: &[usize]) -> Vec<usize> {
        let mut way = if sent.is_empty() { vec![0] } else { sent.to_vec() };
        while let Some((id, straight, thrown)) = self.leads.get(&way[way.len() - 1]) {
            let mut to = if self.thrown.contains(id) { *thrown } else { *straight };
            // Nothing is sent after the one that went through.
            if self.wreck.is_some() && self.buffer.as_ref().is_some_and(|(_, t, _)| *t == to) {
                to = if to == *thrown { *straight } else { *thrown };
            }
            way.push(to);
        }
        way
    }

    fn line(&self, way: &[usize]) -> Vec<Cell> {
        let mut line: Vec<Cell> = Vec::new();
        for &t in way {
            line.extend(self.tracks[t].iter().skip(usize::from(!line.is_empty())));
        }
        line
    }

    /// Ticks until a train is over `c`, if one is on its way there.
    pub fn due_at(&self, c: Cell) -> Option<u64> {
        self.due.get(&c).copied()
    }

    /// Where a loose Winder is, running or hidden.
    pub fn winder_at(&self) -> Option<Cell> {
        self.winder.as_ref().map(|w| cell(w.pos))
    }

    pub fn is_thrown(&self, id: &str) -> bool {
        self.thrown.contains(id)
    }

    /// Every cell of track, the sides it joins, and whether a train will be over it soon.
    pub fn track(&self, warn: u64) -> Vec<(Cell, &'static str, bool)> {
        let mut out: HashMap<Cell, &'static str> = HashMap::new();
        let mut lay = |line: &[Cell]| {
            for i in 0..line.len() {
                let side = |o: Option<&Cell>| o.map(|o| (o.0 as i64 - line[i].0 as i64, o.1 as i64 - line[i].1 as i64));
                let (a, b) = (side(i.checked_sub(1).map(|k| &line[k])), side(line.get(i + 1)));
                let (a, b) = (a.or(b.map(|(x, y)| (-x, -y))), b.or(a.map(|(x, y)| (-x, -y))));
                let (Some(a), Some(b)) = (a, b) else { continue };
                let has = |s: (i64, i64)| a == s || b == s;
                let shape = match (has((0, -1)), has((0, 1)), has((1, 0)), has((-1, 0))) {
                    (true, true, ..) => "ns",
                    (true, _, true, _) => "ne",
                    (true, _, _, true) => "nw",
                    (_, true, true, _) => "se",
                    (_, true, _, true) => "sw",
                    _ => "ew",
                };
                out.insert(line[i], shape);
            }
        };
        for t in &self.tracks {
            lay(t);
        }
        // Last, so the points show the way they are set.
        for i in 0..self.tracks.len() {
            let Some((id, straight, thrown)) = self.leads.get(&i) else { continue };
            let to = &self.tracks[if self.thrown.contains(id) { *thrown } else { *straight }];
            let from = &self.tracks[i];
            lay(&[from[from.len() - 2], from[from.len() - 1], to[1]]);
            let end = self.tracks[i][self.tracks[i].len() - 2];
            lay(&[from[from.len().saturating_sub(3)], end, from[from.len() - 1]]);
            lay(&[from[from.len() - 1], to[1], *to.get(2).unwrap_or(&to[1])]);
        }
        let mut out: Vec<_> = out.into_iter().map(|(c, s)| (c, s, self.soon(c, warn))).collect();
        out.sort_unstable();
        out
    }

    fn soon(&self, c: Cell, warn: u64) -> bool {
        self.due.get(&c).is_some_and(|t| *t <= warn)
    }

    /// The tunnels: the end of a track, and the side the wall is on.
    pub fn tunnels(&self) -> Vec<(Cell, &'static str)> {
        let out = |end: Cell, before: Cell| match (end.0 as i64 - before.0 as i64, end.1 as i64 - before.1 as i64) {
            (1, _) => "e",
            (-1, _) => "w",
            (_, 1) => "s",
            _ => "n",
        };
        let first = &self.tracks[0];
        let ends = (0..self.tracks.len()).filter(|t| !self.leads.contains_key(t) && self.buffer.as_ref().is_none_or(|(_, b, _)| b != t));
        std::iter::once((first[0], out(first[0], first[1])))
            .chain(ends.map(|t| &self.tracks[t]).map(|l| (l[l.len() - 1], out(l[l.len() - 1], l[l.len() - 2]))))
            .collect()
    }

    /// Lit while a train will soon be over the track nearest it.
    pub fn lamp_lit(&self, id: &str, warn: u64) -> bool {
        let Some((_, at)) = self.lamps.iter().find(|(l, _)| l == id) else { return false };
        let near = |c: &Cell| c.0.abs_diff(at.0).max(c.1.abs_diff(at.1)) <= 2;
        self.due.iter().any(|(c, t)| near(c) && *t <= warn)
    }

    pub fn cars(&self, n: usize) -> Vec<Car> {
        let Some(run) = &self.run else { return Vec::new() };
        let line = self.line(&self.way(&run.sent));
        (0..n).filter_map(|k| at_line(&line, run.along - k as f64 * COUPLED)).collect()
    }

    pub fn wreck(&self) -> Option<Car> {
        self.wreck
    }

    pub fn live(&self, id: &str, cfg: &Timetable) -> Option<Live> {
        let (_, at) = self.plates.iter().find(|(p, _)| p == id)?;
        Some(self.live_at(*at, cfg))
    }

    /// Every other one is half a round behind, so there is always a next step to wait for.
    fn since_quiet(&self, (x, y): Cell, cfg: &Timetable) -> u64 {
        let round = (cfg.live_rest_ticks + cfg.live_charge_ticks + cfg.live_fire_ticks).max(1);
        (self.now + ((x / 2 + y / 2) as u64 % 2) * round / 2) % round
    }

    fn live_at(&self, c: Cell, cfg: &Timetable) -> Live {
        let t = self.since_quiet(c, cfg);
        if t < cfg.live_rest_ticks {
            Live::Quiet
        } else if t < cfg.live_rest_ticks + cfg.live_charge_ticks {
            Live::Filling
        } else {
            Live::LettingGo
        }
    }

    /// Which signal it is, from one, and how it stands.
    pub fn signal(&self, id: &str, cfg: &Timetable) -> Option<(usize, Signal)> {
        let b = self.signals.as_ref()?;
        let i = b.pads.iter().position(|(p, _)| p == id)?;
        let place = b.order.iter().position(|o| *o == i)?;
        let shown = || {
            let step = (cfg.signal_show_ticks + cfg.signal_gap_ticks).max(1);
            let t = self.now.saturating_sub(b.since) % (step * b.pads.len() as u64 + cfg.signal_rest_ticks).max(1);
            t / step == place as u64 && t % step < cfg.signal_show_ticks
        };
        let state = if self.now < b.wrong_until {
            Signal::Wrong
        } else if b.solved || place < b.pressed || (b.pressed == 0 && shown()) {
            Signal::Lit
        } else {
            Signal::Dark
        };
        Some((i + 1, state))
    }

    pub fn winder(&self) -> Option<((f64, f64), (f64, f64))> {
        self.winder.as_ref().filter(|w| !w.hidden).map(|w| (w.pos, w.facing))
    }

    pub fn den_is_full(&self) -> bool {
        self.winder.as_ref().is_some_and(|w| w.hidden)
    }

    /// Whether one is about, for her to call on.
    pub fn winder_at_large(&self) -> bool {
        self.winder.is_some()
    }

    pub fn loose(&mut self, from: Position) {
        if self.den.is_some() && self.home.contains_key(&cell((from.x, from.y))) {
            self.winder = Some(Winder { pos: (from.x, from.y), facing: (0.0, 1.0), hidden: false });
        }
    }

    /// The nearest open ground off the track.
    fn aside(&self, from: (f64, f64)) -> Option<Cell> {
        self.ground.iter().copied().min_by(|a, b| apart(centre(*a), from).total_cmp(&apart(centre(*b), from)).then(a.cmp(b)))
    }

    /// One tick, with `people` and `packs` on the floor, and what came of it.
    pub fn step(&mut self, now: u64, dt: f64, cfg: &Timetable, people: &[Near<'_>], packs: &[(Id, Position)]) -> Vec<Mishap> {
        self.now = now;
        if people.is_empty() {
            // Nobody has seen it go, so the next to arrive gets the whole of a warning.
            (self.run, self.next_at) = (None, None);
            self.due.clear();
            self.stood.clear();
            return Vec::new();
        }
        let next_at = *self.next_at.get_or_insert(now + cfg.every_ticks / FIRST);
        let mut out = self.trodden(now, cfg, people);
        if self.run.is_none() && now >= next_at {
            self.run = Some(Run { sent: vec![0], along: 0.0, over: HashSet::new() });
            self.next_at = Some(next_at + cfg.every_ticks.max(1));
        }
        self.look_ahead(now, dt, cfg);
        if self.run.is_some() {
            out.extend(self.roll_on(dt, cfg, people, packs));
        }
        out.extend(self.discharge(cfg, people, packs));
        out.extend(self.go_to_ground(dt, cfg, people));
        out
    }

    /// Everything somebody has just stepped onto.
    fn trodden(&mut self, now: u64, cfg: &Timetable, people: &[Near<'_>]) -> Vec<Mishap> {
        let mut out = Vec::new();
        for p in people {
            let at = cell((p.pos.x, p.pos.y));
            if self.stood.insert(p.player.to_string(), at) == Some(at) {
                continue;
            }
            if let Some((id, _)) = self.points.iter().find(|(_, c)| *c == at) {
                if !self.thrown.remove(id) {
                    self.thrown.insert(id.clone());
                }
            }
            let Some(b) = self.signals.as_mut().filter(|b| !b.solved && now >= b.wrong_until) else { continue };
            let Some(i) = b.pads.iter().position(|(_, c)| *c == at) else { continue };
            if b.order[b.pressed] == i {
                b.pressed += 1;
                if b.pressed == b.order.len() {
                    b.solved = true;
                    out.push(Mishap::Solved(b.id.clone()));
                }
            } else if !b.order[..b.pressed].contains(&i) {
                b.pressed = 0;
                b.wrong_until = now + cfg.signal_wrong_ticks;
                b.since = b.wrong_until;
            }
        }
        self.stood.retain(|who, _| people.iter().any(|p| p.player == who));
        out
    }

    fn look_ahead(&mut self, now: u64, dt: f64, cfg: &Timetable) {
        self.due.clear();
        let (sent, along, wait) = match (&self.run, self.next_at) {
            (Some(run), _) => (run.sent.clone(), run.along, 0),
            (None, Some(at)) => (Vec::new(), 0.0, at.saturating_sub(now)),
            _ => return,
        };
        let a_tick = (cfg.speed * dt).max(1e-6);
        let long = cfg.cars.saturating_sub(1) as f64 * COUPLED + 1.0;
        for (i, c) in self.line(&self.way(&sent)).into_iter().enumerate() {
            let far = i as f64 - along;
            if far >= -long {
                let t = wait + (far.max(0.0) / a_tick) as u64;
                self.due.entry(c).and_modify(|o| *o = t.min(*o)).or_insert(t);
            }
        }
    }

    fn roll_on(&mut self, dt: f64, cfg: &Timetable, people: &[Near<'_>], packs: &[(Id, Position)]) -> Vec<Mishap> {
        let mut out = Vec::new();
        let Some(mut run) = self.run.take() else { return out };
        run.along += cfg.speed * dt;
        // The points send it where they lie as its nose reaches them, and not after.
        while self.leads.contains_key(&run.sent[run.sent.len() - 1]) && run.along >= self.line(&run.sent).len() as f64 - 1.0 {
            let to = self.way(&run.sent)[run.sent.len()];
            run.sent.push(to);
        }
        let line = self.line(&self.way(&run.sent));
        let cars: Vec<Car> = (0..cfg.cars).filter_map(|k| at_line(&line, run.along - k as f64 * COUPLED)).collect();
        let under = |p: &Position| cars.iter().any(|c| apart(c.pos, (p.x, p.y)) <= cfg.reach);
        for p in people.iter().filter(|p| p.free && under(&p.pos)) {
            if run.over.insert(p.player.to_string()) {
                out.extend(self.aside((p.pos.x, p.pos.y)).map(|c| Mishap::Struck(p.player.to_string(), c)));
            }
        }
        for (id, at) in packs.iter().filter(|(_, at)| under(at)) {
            if run.over.insert(format!("pack {id}")) {
                out.extend(self.aside((at.x, at.y)).map(|c| Mishap::RanOver(id.clone(), c)));
            }
        }
        let sent_to = run.sent[run.sent.len() - 1];
        let stops = self.buffer.as_ref().filter(|(_, t, _)| *t == sent_to && self.wreck.is_none());
        if let Some((id, _, c)) = stops {
            let there = line.iter().position(|l| l == c).unwrap_or(0) as f64;
            if run.along >= there && run.over.insert("the buffer".into()) {
                out.push(Mishap::Through(id.clone()));
            }
            if run.along >= line.len() as f64 - 1.0 {
                self.wreck = at_line(&line, line.len() as f64 - 1.0);
                return out;
            }
        }
        if run.along - (cfg.cars.saturating_sub(1)) as f64 * COUPLED < line.len() as f64 {
            self.run = Some(run);
        }
        out
    }

    fn discharge(&mut self, cfg: &Timetable, people: &[Near<'_>], packs: &[(Id, Position)]) -> Vec<Mishap> {
        let hit = |p: &Position| {
            let at = cell((p.x, p.y));
            self.plates.iter().any(|(_, c)| *c == at) && self.since_quiet(at, cfg) == cfg.live_rest_ticks + cfg.live_charge_ticks
        };
        let people = people.iter().filter(|p| p.free && hit(&p.pos)).map(|p| Mishap::Shocked(p.player.to_string()));
        people.chain(packs.iter().filter(|(_, at)| hit(at)).map(|(id, _)| Mishap::PackShocked(id.clone()))).collect()
    }

    fn go_to_ground(&mut self, dt: f64, cfg: &Timetable, people: &[Near<'_>]) -> Option<Mishap> {
        let w = self.winder.as_mut()?;
        if let Some(p) = people.iter().find(|p| p.free && apart(w.pos, (p.pos.x, p.pos.y)) <= cfg.winder_caught) {
            self.winder = None;
            return Some(Mishap::WinderCaught(p.player.to_string()));
        }
        let mut left = cfg.winder_runs * dt;
        while left > 1e-6 && !w.hidden {
            let here = cell(w.pos);
            let Some(to) = next(&self.home, here).filter(|to| *to != here) else {
                w.hidden = true;
                break;
            };
            let off = apart(w.pos, centre(to)).max(1e-9);
            let k = (left / off).min(1.0);
            w.facing = ((centre(to).0 - w.pos.0) / off, (centre(to).1 - w.pos.1) / off);
            w.pos = (w.pos.0 + w.facing.0 * off * k, w.pos.1 + w.facing.1 * off * k);
            left -= off;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DungeonInstance;

    const CFG: Timetable = Timetable {
        every_ticks: 260,
        warn_ticks: 35,
        speed: 11.0,
        cars: 5,
        reach: 0.85,
        live_rest_ticks: 22,
        live_charge_ticks: 14,
        live_fire_ticks: 3,
        signal_show_ticks: 7,
        signal_gap_ticks: 4,
        signal_rest_ticks: 25,
        signal_wrong_ticks: 15,
        winder_runs: 5.2,
        winder_caught: 1.0,
    };

    fn def() -> &'static DungeonDef {
        meld_dungeon_content::by_name("still_point").unwrap()
    }

    fn start() -> Railway {
        let mut r = Railway::of(def()).expect("trains run on it");
        r.roll(7);
        r
    }

    fn stand(c: Cell) -> Position {
        Position { x: centre(c).0, y: centre(c).1 }
    }

    fn step(r: &mut Railway, now: u64, at: Position) -> Vec<Mishap> {
        r.step(now, 0.1, &CFG, &[Near { player: "p", pos: at, free: true }], &[])
    }

    /// The far corner of the middle street, where nothing happens to anybody.
    const SAFE: Cell = (12, 17);

    fn throw(r: &mut Railway, now: u64, id: &str) {
        let c = r.points.iter().find(|(p, _)| p == id).unwrap().1;
        step(r, now, stand(c));
        step(r, now, stand(SAFE));
    }

    /// Runs whole trains until `until`, and what they did.
    fn trains(r: &mut Railway, from: u64, to: u64) -> Vec<Mishap> {
        (from..to).flat_map(|now| step(r, now, stand(SAFE))).collect()
    }

    #[test]
    fn only_a_train_sent_the_right_way_goes_through_the_gate_and_nothing_follows_it() {
        for (levers, opens) in [(vec![], false), (vec!["P1"], false), (vec!["P2"], false), (vec!["P1", "P2"], true), (vec!["P1", "P2", "P2"], false)] {
            let mut r = start();
            for l in &levers {
                throw(&mut r, 0, l);
            }
            let did = trains(&mut r, 1, 700);
            assert_eq!(did.contains(&Mishap::Through("BUF".into())), opens, "{levers:?}");
            assert_eq!(did.len(), usize::from(opens), "{levers:?} {did:?}");
            assert_eq!(r.wreck().is_some(), opens);
            if opens {
                assert!((700..1_400).any(|now| !step(&mut r, now, stand(SAFE)).is_empty() || !r.cars(5).is_empty()), "trains still run");
                assert!(r.cars(1).iter().all(|c| c.pos.0 < 62.0));
            }
        }
    }

    #[test]
    fn whoever_stands_on_the_line_is_warned_and_then_struck_once_a_train_and_put_down_off_it() {
        let mut r = start();
        let on = (7, 17);
        let warned = (0..200).find(|now| {
            step(&mut r, *now, stand(SAFE));
            r.track(CFG.warn_ticks).iter().any(|(c, _, soon)| *c == on && *soon)
        });
        let mut r = start();
        let mut hits = Vec::new();
        for now in 0..340 {
            hits.extend(step(&mut r, now, stand(on)).into_iter().map(|m| (now, m)));
        }
        let [(at, Mishap::Struck(who, to))] = &hits[..] else { panic!("{hits:?}") };
        assert_eq!(who, "p");
        assert!(at - warned.unwrap() >= CFG.warn_ticks - 3, "warned at {warned:?}, struck at {at}");
        assert!(r.track(0).iter().all(|(c, ..)| c != to));
    }

    #[test]
    fn a_pack_led_onto_the_line_is_run_over_and_one_beside_it_is_not() {
        let mut r = start();
        let packs = [("on".to_string(), stand((7, 17))), ("off".to_string(), stand((5, 17)))];
        let me = [Near { player: "p", pos: stand(SAFE), free: true }];
        let did: Vec<_> = (0..200).flat_map(|now| r.step(now, 0.1, &CFG, &me, &packs)).collect();
        assert!(matches!(&did[..], [Mishap::RanOver(id, _)] if id == "on"), "{did:?}");
    }

    #[test]
    fn nobody_can_be_run_over_where_the_line_is_not() {
        let r = start();
        let track: HashSet<Cell> = r.track(0).into_iter().map(|(c, ..)| c).collect();
        for c in &track {
            assert!(def().grids[0].at(c.0, c.1).tile == Tile::Floor);
        }
        let mouths = r.tunnels();
        assert_eq!(mouths.len(), 3, "{mouths:?}");
        assert!(mouths.iter().all(|(c, side)| track.contains(c) && ["n", "s"].contains(side)));
    }

    #[test]
    fn a_plate_lets_go_once_a_round_and_the_one_beside_it_at_another_time() {
        let mut r = start();
        let (a, b) = (r.plates[0].1, (r.plates[0].1 .0 + 2, r.plates[0].1 .1));
        let round = CFG.live_rest_ticks + CFG.live_charge_ticks + CFG.live_fire_ticks;
        let shocks = |r: &mut Railway, c: Cell| (0..round * 3).filter(|now| step(r, *now, stand(c)).contains(&Mishap::Shocked("p".into()))).collect::<Vec<_>>();
        let (at_a, at_b) = (shocks(&mut r, a), shocks(&mut start(), b));
        assert_eq!((at_a.len(), at_b.len()), (3, 3));
        assert!(at_a.iter().all(|t| !at_b.contains(t)));
    }

    #[test]
    fn the_signal_box_opens_to_the_order_it_shows_and_starts_again_on_a_wrong_one() {
        let mut r = start();
        let pads = r.signals.as_ref().unwrap().pads.clone();
        let mut shown = Vec::new();
        for now in 0..70 {
            step(&mut r, now, stand(SAFE));
            let lit: Vec<_> = pads.iter().filter(|(id, _)| r.signal(id, &CFG).unwrap().1 == Signal::Lit).cloned().collect();
            assert!(lit.len() <= 1);
            if let Some(p) = lit.first().filter(|p| shown.last() != Some(*p)) {
                shown.push(p.clone());
            }
        }
        shown.truncate(4);
        assert_eq!(shown.iter().map(|(id, _)| id).collect::<HashSet<_>>().len(), 4, "{shown:?}");
        let press = |r: &mut Railway, now: u64, i: usize| {
            step(r, now, stand(SAFE));
            step(r, now, stand(shown[i].1))
        };
        assert!(press(&mut r, 100, 0).is_empty());
        assert!(press(&mut r, 101, 2).is_empty());
        assert_eq!(r.signal(&pads[0].0, &CFG).unwrap().1, Signal::Wrong);
        for i in 0..3 {
            assert!(press(&mut r, 130 + i as u64, i).is_empty());
        }
        assert_eq!(press(&mut r, 140, 3), [Mishap::Solved("BOX".into())]);
        let other: HashSet<Vec<usize>> = (0..12).map(|s| { let mut r = Railway::of(def()).unwrap(); r.roll(s); r.signals.unwrap().order }).collect();
        assert!(other.len() > 4, "the same order every run");
    }

    #[test]
    fn a_loose_winder_goes_to_ground_and_is_done_with_when_it_is_caught() {
        let mut r = start();
        assert!(!r.winder_at_large());
        r.loose(stand((20, 27)));
        for now in 0..400 {
            assert!(step(&mut r, now, stand(SAFE)).is_empty());
        }
        assert!(r.den_is_full() && r.winder_at_large() && r.winder().is_none());
        let den = stand(r.den.unwrap());
        assert_eq!(step(&mut r, 401, den), [Mishap::WinderCaught("p".into())]);
        assert!(!r.winder_at_large());
    }

    #[test]
    fn the_gate_is_shut_until_a_train_goes_through_it_and_the_same_under_the_tenth_floor() {
        let hung = meld_dungeon_content::join(meld_dungeon_content::by_name("underfold").unwrap().clone(), def());
        for def in [def(), &hung] {
            let mut d = DungeonInstance::new(1, def, 100, 10).roll(7, 12.5);
            let floor = d.railway.as_ref().expect("trains run on it").floor;
            d.enter("p");
            let free = HashSet::from(["p".to_string()]);
            assert!(!d.walkable(floor, stand((62, 17))));
            for c in d.railway.as_ref().unwrap().points.clone() {
                d.set_pos("p", floor, stand(c.1));
                d.step_railway(0, 0.1, &CFG, &free, &HashSet::new());
            }
            d.set_pos("p", floor, stand(SAFE));
            for now in 1..300 {
                d.step_railway(now, 0.1, &CFG, &free, &HashSet::new());
            }
            assert!((15..20).all(|y| d.walkable(floor, stand((62, y)))), "all of it");
        }
    }
}

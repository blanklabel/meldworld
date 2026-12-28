//! What lives on the All-Father's floor (DG-89): the slimes that are only going home, the skin
//! that parts for them, the two that make one, and what lets go of the ceiling.

use std::collections::{HashMap, HashSet, VecDeque};

use meld_dungeon_content::{DungeonDef, Id, ObjectKind, StairDir, Tile, CRACK};
use meld_proto::common::Position;
use meld_proto::DamageType;

pub type Cell = (usize, usize);

/// How many colors the ones going home come in. What two lumps make is [`PLUM`].
pub const HUES: u8 = 5;
pub const PLUM: u8 = 4;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Walker {
    pub id: u32,
    pub pos: (f64, f64),
    pub facing: (f64, f64),
    pub hue: u8,
}

/// One way home, and everything walking it.
#[derive(Debug, Clone, Default)]
pub struct Road {
    skin: HashSet<Cell>,
    /// Steps left to walk from every cell, straight through the skin.
    left: HashMap<Cell, usize>,
    /// What lies past the skin.
    inside: HashSet<Cell>,
    walkers: Vec<Walker>,
    set_out: u32,
}

pub(crate) fn centre((x, y): Cell) -> (f64, f64) {
    (x as f64 + 0.5, y as f64 + 0.5)
}

pub(crate) fn cell((x, y): (f64, f64)) -> Cell {
    (x.max(0.0) as usize, y.max(0.0) as usize)
}

pub(crate) fn apart(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

pub(crate) fn steps(from: Cell, open: impl Fn(Cell) -> bool) -> HashMap<Cell, usize> {
    let mut out = HashMap::from([(from, 0)]);
    let mut queue = VecDeque::from([from]);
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

impl Road {
    /// The road to `home` over `open` ground, `skin` being open ground across it.
    pub fn new(home: Cell, skin: impl IntoIterator<Item = Cell>, open: impl Fn(Cell) -> bool) -> Self {
        let skin: HashSet<Cell> = skin.into_iter().collect();
        let inside = steps(home, |c| open(c) && !skin.contains(&c)).into_keys().collect();
        Road { left: steps(home, open), skin, inside, ..Default::default() }
    }

    pub fn walkers(&self) -> &[Walker] {
        &self.walkers
    }

    /// Start one off from `from`. False where no road leads home.
    pub fn set_out(&mut self, from: (f64, f64), hue: u8) -> bool {
        if !self.left.contains_key(&cell(from)) {
            return false;
        }
        self.set_out += 1;
        self.walkers.push(Walker { id: self.set_out, pos: from, facing: (0.0, 1.0), hue });
        true
    }

    /// Walk everyone `far` toward home, and say who got there.
    pub fn step(&mut self, far: f64) -> Vec<Walker> {
        let left = &self.left;
        for w in &mut self.walkers {
            let mut far = far;
            while far > 1e-9 {
                let Some(next) = next(left, cell(w.pos)) else { break };
                let to = centre(next);
                let gap = apart(w.pos, to);
                if gap <= 1e-9 {
                    break;
                }
                w.facing = ((to.0 - w.pos.0) / gap, (to.1 - w.pos.1) / gap);
                let go = far.min(gap);
                w.pos = (w.pos.0 + w.facing.0 * go, w.pos.1 + w.facing.1 * go);
                far -= go;
            }
        }
        let (home, on): (Vec<_>, Vec<_>) = self.walkers.drain(..).partition(|w| left.get(&cell(w.pos)) == Some(&0));
        self.walkers = on;
        home
    }

    /// The squares of skin that stand open: near one of its own, and near anybody who is past it
    /// or in it. It keeps people out and never in.
    pub fn parted(&self, reach: f64, people: &[(f64, f64)]) -> HashSet<Cell> {
        let own = |p: &&(f64, f64)| self.skin.contains(&cell(**p)) || self.inside.contains(&cell(**p));
        let openers: Vec<(f64, f64)> = self.walkers.iter().map(|w| w.pos).chain(people.iter().filter(own).copied()).collect();
        self.skin.iter().copied().filter(|&s| openers.iter().any(|&p| apart(centre(s), p) <= reach)).collect()
    }

    /// A line of them already on its way from `from`, `gap` apart.
    pub fn fill(&mut self, from: (f64, f64), gap: f64) {
        let long = self.left.get(&cell(from)).copied().unwrap_or(0) as f64;
        for hue in 0..(long / gap.max(1.0)) as u32 {
            self.set_out(from, (hue % u32::from(HUES)) as u8);
            self.step(gap);
        }
    }

    pub fn clear(&mut self) {
        self.walkers.clear();
    }
}

/// The neighbour nearest home, round corners rather than through them.
pub(crate) fn next(left: &HashMap<Cell, usize>, (x, y): Cell) -> Option<Cell> {
    let here = *left.get(&(x, y))?;
    let has = |c: &Cell| left.contains_key(c);
    let mut best = (here, (x, y));
    for dx in [0i64, -1, 1] {
        for dy in [0i64, -1, 1] {
            let c = ((x as i64 + dx) as usize, (y as i64 + dy) as usize);
            if dx != 0 && dy != 0 && !(has(&(c.0, y)) && has(&(x, c.1))) {
                continue;
            }
            if let Some(&n) = left.get(&c).filter(|&&n| n < best.0) {
                best = (n, c);
            }
        }
    }
    Some(best.1)
}

/// How the floor goes, in cells, seconds and ticks (`[gathering]`).
#[derive(Debug, Clone, Copy)]
pub struct Living {
    pub home_speed: f64,
    pub home_every_ticks: u64,
    pub skin_reach: f64,
    pub drip_sees: f64,
    pub drip_fuse_ticks: u64,
    pub drip_lands: f64,
    pub lump_patience_ticks: u64,
    pub lump_creep_ticks: u64,
    pub full_sees: f64,
    pub full_speed: f64,
    pub full_caught: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mishap {
    Dropped(Id),
    Caught(Id),
}

#[derive(Debug)]
struct Full {
    chest: Id,
    pos: (f64, f64),
    facing: (f64, f64),
    away: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drip {
    Waiting,
    /// It let go on this tick.
    Falling(u64),
    Down,
}

/// Somebody the ones with a use for it may land on.
pub struct Near<'a> {
    pub player: &'a str,
    pub pos: Position,
    /// Not in a fight, nor just out of one.
    pub free: bool,
}

#[derive(Debug)]
pub struct Gathering {
    pub floor: usize,
    from: Cell,
    home: Road,
    begun: bool,
    next_out: u64,
    sent: u32,
    plum: Option<Road>,
    beds: Vec<(Id, Cell)>,
    shoved_at: u64,
    drips: Vec<(Id, Cell, Drip)>,
    full: Option<Full>,
    /// What got away hurt, and what hurt it. He hears of the last one only.
    told: Option<(Id, DamageType)>,
    open: HashSet<Cell>,
}

impl Gathering {
    /// The floor of `def` that is alive, if one is.
    pub fn of(def: &DungeonDef) -> Option<Self> {
        let floor = def.placements.iter().find(|p| matches!(def.objects.get(&p.id), Some(ObjectKind::Skin { plum: false })))?.floor;
        let on = |want: &dyn Fn(&ObjectKind) -> bool| -> Vec<(Id, Cell)> {
            let here = def.placements.iter().filter(|p| p.floor == floor && def.objects.get(&p.id).is_some_and(want));
            here.map(|p| (p.id.clone(), (p.x, p.y))).collect()
        };
        let cells = |v: Vec<(Id, Cell)>| v.into_iter().map(|(_, c)| c).collect::<Vec<Cell>>();
        let grid = &def.grids[floor];
        let ground = |(x, y): Cell| x < grid.width && y < grid.height && grid.at(x, y).tile == Tile::Floor;
        let (skin, plum) = (cells(on(&|k| *k == ObjectKind::Skin { plum: false })), cells(on(&|k| *k == ObjectKind::Skin { plum: true })));
        let him = def.bosses_on(floor).next().and_then(|id| def.placements_of(id).next())?;
        let way_in = def.placements.iter().find(|p| p.floor == floor && p.id == CRACK && p.dir == Some(StairDir::Up));
        let from = way_in.or_else(|| def.entrances.iter().find(|p| p.floor == floor))?;
        let home = Road::new((him.x, him.y), skin, |c| ground(c) && !plum.contains(&c));
        let den = plum.first().and_then(|&p| {
            let far = steps(p, ground);
            cells(on(&|k| matches!(k, ObjectKind::Chest { runs: false, .. }))).into_iter().min_by_key(|c| far.get(c).copied().unwrap_or(usize::MAX))
        });
        Some(Gathering {
            floor,
            from: (from.x, from.y),
            home,
            begun: false,
            next_out: 0,
            sent: 0,
            plum: den.map(|c| Road::new(c, plum.iter().copied(), ground)),
            beds: on(&|k| matches!(k, ObjectKind::Lump { .. })),
            shoved_at: 0,
            drips: on(&|k| *k == ObjectKind::Drip).into_iter().map(|(id, c)| (id, c, Drip::Waiting)).collect(),
            full: on(&|k| matches!(k, ObjectKind::Chest { runs: true, .. })).pop().map(|(chest, c)| Full {
                chest,
                pos: centre(c),
                facing: (0.0, 1.0),
                away: false,
            }),
            told: None,
            open: HashSet::new(),
        })
    }

    /// Everything of his walking somewhere.
    pub fn walkers(&self) -> impl Iterator<Item = (&'static str, &Walker)> {
        let plum = self.plum.iter().flat_map(|r| r.walkers()).map(|w| ("plum", w));
        self.home.walkers().iter().map(|w| ("home", w)).chain(plum)
    }

    pub fn parted(&self, c: Cell) -> bool {
        self.open.contains(&c)
    }

    pub fn drip(&self, id: &str) -> Option<Drip> {
        self.drips.iter().find(|(d, ..)| d == id).map(|(.., s)| *s)
    }

    /// One tick, with `people` on the floor, and what came of it for any of them.
    /// `his_end` is whether he is dead: nothing goes home then, and his skin hangs open.
    pub fn step(&mut self, now: u64, dt: f64, cfg: &Living, people: &[Near<'_>], his_end: bool, lumps: &mut HashMap<Id, (usize, usize, usize)>) -> Vec<(String, Mishap)> {
        if people.is_empty() {
            return Vec::new();
        }
        let far = cfg.home_speed * dt;
        if his_end {
            self.home.clear();
        } else {
            if !self.begun {
                self.home.fill(centre(self.from), far * cfg.home_every_ticks as f64);
            }
            if now >= self.next_out {
                self.home.set_out(centre(self.from), (self.sent % u32::from(HUES)) as u8);
                self.sent += 1;
                self.next_out = now + cfg.home_every_ticks;
            }
            self.home.step(far);
        }
        self.begun = true;
        // What the two made is home, so the two are back in their beds for whoever is next.
        if self.plum.as_mut().is_some_and(|r| !r.step(far).is_empty()) {
            lumps.extend(self.beds.iter().map(|(id, c)| (id.clone(), (self.floor, c.0, c.1))));
        }
        let at: Vec<(f64, f64)> = people.iter().map(|p| (p.pos.x, p.pos.y)).collect();
        self.creep(now, cfg, &at, lumps);
        let caught = self.run_for_it(dt, cfg, people);
        let mut openers = at.clone();
        openers.extend(self.full.iter().filter(|f| f.away).map(|f| f.pos));
        self.open = self.home.parted(cfg.skin_reach, &openers);
        if his_end {
            self.open.extend(self.home.skin.iter());
        }
        self.open.extend(self.plum.iter().flat_map(|r| r.parted(cfg.skin_reach, &at)));
        let mut out = self.let_go(now, cfg, people);
        out.extend(caught);
        out
    }

    /// The one with the chest in it, while it is still about: where it is and which way it looks.
    pub fn full(&self) -> Option<((f64, f64), (f64, f64))> {
        self.full.as_ref().map(|f| (f.pos, f.facing))
    }

    pub fn full_chest(&self) -> Option<&Id> {
        self.full.as_ref().map(|f| &f.chest)
    }

    pub fn tell(&mut self, who: Id, ty: DamageType) {
        self.told = Some((who, ty));
    }

    /// What he starts his fight knowing, unless the one that told him has been `dealt_with`.
    pub fn told(&self, dealt_with: impl Fn(&str) -> bool) -> Option<DamageType> {
        self.told.as_ref().filter(|(who, _)| !dealt_with(who)).map(|(_, ty)| *ty)
    }

    fn run_for_it(&mut self, dt: f64, cfg: &Living, people: &[Near<'_>]) -> Option<(String, Mishap)> {
        let f = self.full.as_mut()?;
        let by = people.iter().filter(|p| p.free).min_by(|a, b| apart(f.pos, (a.pos.x, a.pos.y)).total_cmp(&apart(f.pos, (b.pos.x, b.pos.y))));
        let near = by.map(|p| (p, apart(f.pos, (p.pos.x, p.pos.y))));
        if let Some((p, _)) = near.filter(|(_, off)| *off <= cfg.full_caught) {
            let chest = f.chest.clone();
            self.full = None;
            return Some((p.player.to_string(), Mishap::Caught(chest)));
        }
        f.away |= near.is_some_and(|(_, off)| off <= cfg.full_sees);
        if f.away {
            let mut left = cfg.full_speed * dt;
            while left > 1e-6 {
                let here = cell(f.pos);
                let Some(to) = next(&self.home.left, here).filter(|to| *to != here) else {
                    self.full = None;
                    break;
                };
                let (c, off) = (centre(to), apart(f.pos, centre(to)));
                let k = (left / off.max(1e-9)).min(1.0);
                f.facing = ((c.0 - f.pos.0) / off.max(1e-9), (c.1 - f.pos.1) / off.max(1e-9));
                f.pos = (f.pos.0 + (c.0 - f.pos.0) * k, f.pos.1 + (c.1 - f.pos.1) * k);
                left -= off;
            }
        }
        None
    }

    fn let_go(&mut self, now: u64, cfg: &Living, people: &[Near<'_>]) -> Vec<(String, Mishap)> {
        let mut hit = Vec::new();
        for (id, c, state) in &mut self.drips {
            let off = |p: &Near<'_>| apart(centre(*c), (p.pos.x, p.pos.y));
            let free = || people.iter().filter(|p| p.free);
            match *state {
                Drip::Waiting if free().any(|p| off(p) <= cfg.drip_sees) => *state = Drip::Falling(now),
                Drip::Falling(since) if now.saturating_sub(since) >= cfg.drip_fuse_ticks => {
                    *state = Drip::Down;
                    let under = free().filter(|p| off(p) <= cfg.drip_lands).min_by(|a, b| off(a).total_cmp(&off(b)));
                    hit.extend(under.map(|p| (p.player.to_string(), Mishap::Dropped(id.clone()))));
                }
                _ => {}
            }
        }
        hit
    }

    /// One was shoved onto the other at `at`: they are one now, and it goes home.
    pub fn join(&mut self, at: Cell, lumps: &mut HashMap<Id, (usize, usize, usize)>) {
        for (id, _) in &self.beds {
            lumps.remove(id);
        }
        if let Some(r) = &mut self.plum {
            r.set_out(centre(at), PLUM);
        }
    }

    pub fn is_lump(&self, id: &str) -> bool {
        self.beds.iter().any(|(b, _)| b == id)
    }

    pub fn shoved(&mut self, now: u64) {
        self.shoved_at = now;
    }

    /// Left alone long enough, each goes back to bed, so one shoved into a corner is never lost.
    fn creep(&mut self, now: u64, cfg: &Living, people: &[(f64, f64)], lumps: &mut HashMap<Id, (usize, usize, usize)>) {
        let still = now.saturating_sub(self.shoved_at);
        if still < cfg.lump_patience_ticks || !still.is_multiple_of(cfg.lump_creep_ticks.max(1)) {
            return;
        }
        let Some(plum) = &self.plum else { return };
        for (id, bed) in &self.beds {
            let Some(&(_, x, y)) = lumps.get(id) else { continue };
            let taken = |c: Cell| lumps.iter().any(|(o, at)| o != id && *at == (self.floor, c.0, c.1)) || people.iter().any(|&p| cell(p) == c);
            let road = steps(*bed, |c| plum.left.contains_key(&c) && !plum.skin.contains(&c) && !taken(c));
            if let Some(to) = next(&road, (x, y)) {
                lumps.insert(id.clone(), (self.floor, to.0, to.1));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CFG: Living = Living {
        home_speed: 2.0,
        home_every_ticks: 100,
        skin_reach: 1.7,
        drip_sees: 2.4,
        drip_fuse_ticks: 8,
        drip_lands: 1.4,
        lump_patience_ticks: 50,
        lump_creep_ticks: 5,
        full_sees: 6.0,
        full_speed: 5.4,
        full_caught: 1.1,
    };

    type Lumps = HashMap<Id, (usize, usize, usize)>;

    fn def() -> &'static DungeonDef {
        meld_dungeon_content::by_name("gathering").unwrap()
    }

    fn at(want: impl Fn(&ObjectKind) -> bool) -> Vec<Cell> {
        def().placements.iter().filter(|p| want(&def().objects[&p.id])).map(|p| (p.x, p.y)).collect()
    }

    fn skin(plum: bool) -> Vec<Cell> {
        at(|k| *k == ObjectKind::Skin { plum })
    }

    fn stand(c: Cell) -> Position {
        Position { x: centre(c).0, y: centre(c).1 }
    }

    fn start() -> (Gathering, Lumps, Cell) {
        let g = Gathering::of(def()).expect("it is alive");
        let lumps = g.beds.iter().map(|(id, c)| (id.clone(), (0, c.0, c.1))).collect();
        let from = g.from;
        (g, lumps, from)
    }

    fn step(g: &mut Gathering, lumps: &mut Lumps, now: u64, at: Position) -> Vec<(String, Mishap)> {
        g.step(now, 0.1, &CFG, &[Near { player: "p", pos: at, free: true }], false, lumps)
    }

    #[test]
    fn a_line_is_already_walking_and_none_of_it_leaves_the_floor() {
        let (mut g, mut lumps, from) = start();
        step(&mut g, &mut lumps, 0, stand(from));
        assert!(g.home.walkers().len() >= 6, "{}", g.home.walkers().len());
        for now in 1..1_500 {
            step(&mut g, &mut lumps, now, stand(from));
            for w in g.home.walkers() {
                let (x, y) = cell(w.pos);
                assert!(def().grids[0].at(x, y).tile == Tile::Floor, "{w:?}");
            }
            assert!(g.home.walkers().len() < 14, "they pile up");
        }
    }

    #[test]
    fn whoever_waits_at_the_skin_is_let_in_behind_one_and_never_held_inside() {
        let (mut g, mut lumps, _) = start();
        let squares = skin(false);
        let left = |c: Cell| g.home.left[&c];
        let outside = *g.home.left.keys().filter(|c| !g.home.inside.contains(c) && !squares.contains(c)).min_by_key(|c| left(**c)).unwrap();
        let inside = *g.home.inside.iter().max_by_key(|c| left(**c)).unwrap();
        let (mut shut, mut waited, mut most) = (0, 0, 0);
        for now in 0..1_000 {
            step(&mut g, &mut lumps, now, stand(outside));
            let open = squares.iter().any(|&c| apart(centre(c), centre(outside)) < 1.5 && g.parted(c));
            (shut, waited) = (shut + u32::from(!open), if open { 0 } else { waited + 1 });
            most = most.max(waited);
        }
        assert!(shut > 500, "it hangs open");
        assert!(most <= CFG.home_every_ticks, "waited {most} ticks");
        for now in 1_000..1_200 {
            step(&mut g, &mut lumps, now, stand(inside));
            assert!(squares.iter().any(|&c| g.parted(c)), "held inside");
        }
    }

    #[test]
    fn his_skin_hangs_open_once_he_is_dead_and_the_other_does_not() {
        let (mut g, mut lumps, from) = start();
        g.step(5, 0.1, &CFG, &[Near { player: "p", pos: stand(from), free: true }], true, &mut lumps);
        assert!(skin(false).into_iter().all(|c| g.parted(c)));
        assert!(!skin(true).into_iter().any(|c| g.parted(c)));
        assert_eq!(g.walkers().count(), 0);
    }

    #[test]
    fn a_drip_lands_on_who_stays_under_it_and_misses_who_does_not() {
        for stays in [true, false] {
            let (mut g, mut lumps, _) = start();
            let c = at(|k| *k == ObjectKind::Drip)[0];
            let id = g.drips[0].0.clone();
            let near = Position { x: centre(c).0 - 2.0, y: centre(c).1 };
            assert!(step(&mut g, &mut lumps, 0, near).is_empty());
            assert_eq!(g.drip(&id), Some(Drip::Falling(0)));
            let then = if stays { stand(c) } else { near };
            let hits: Vec<_> = (1..20).flat_map(|now| step(&mut g, &mut lumps, now, then)).collect();
            assert_eq!(hits, if stays { vec![("p".to_string(), Mishap::Dropped(id.clone()))] } else { vec![] });
            assert_eq!(g.drip(&id), Some(Drip::Down));
        }
    }

    #[test]
    fn what_the_two_make_opens_the_plum_skin_and_they_are_back_for_the_next_party() {
        let (mut g, mut lumps, from) = start();
        let beds = lumps.clone();
        g.join(g.beds[1].1, &mut lumps);
        assert!(lumps.is_empty());
        let mut opened = false;
        for now in 0..1_000 {
            step(&mut g, &mut lumps, now, stand(from));
            opened |= skin(true).into_iter().any(|c| g.parted(c));
            if lumps == beds {
                assert!(opened, "it went through without parting it");
                return;
            }
        }
        panic!("it never got home");
    }

    /// Somebody running it down along its own road, `late` ticks after it sets off.
    fn chase(late: u64) -> bool {
        let (mut g, mut lumps, _) = start();
        let mut at = Position { x: g.full().unwrap().0 .0 - 5.0, y: g.full().unwrap().0 .1 };
        for now in 0..2_000 {
            if step(&mut g, &mut lumps, now, at).iter().any(|(_, m)| matches!(m, Mishap::Caught(_))) {
                return true;
            }
            let Some((it, _)) = g.full() else { return false };
            if now < late {
                continue;
            }
            // Along the road once on it, so corners are not cut.
            let off = apart((at.x, at.y), it);
            let to = if off < 6.5 || !g.home.left.contains_key(&cell((at.x, at.y))) { it } else { centre(next(&g.home.left, cell((at.x, at.y))).unwrap()) };
            let away = apart((at.x, at.y), to).max(0.01);
            let k = (0.6 / away).min(1.0);
            at = Position { x: at.x + (to.0 - at.x) * k, y: at.y + (to.1 - at.y) * k };
        }
        false
    }

    #[test]
    fn the_full_one_is_caught_by_whoever_goes_at_once_and_gets_home_from_whoever_dawdles() {
        assert!(chase(0));
        assert!(!chase(60));
    }

    #[test]
    fn he_is_told_by_the_last_that_got_away_and_not_by_one_finished_later() {
        let (mut g, ..) = start();
        assert_eq!(g.told(|_| false), None);
        g.tell("a".into(), DamageType::Fire);
        g.tell("b".into(), DamageType::Slash);
        assert_eq!(g.told(|_| false), Some(DamageType::Slash));
        assert_eq!(g.told(|who| who == "b"), None);
    }

    #[test]
    fn a_lump_shoved_into_a_corner_goes_back_to_bed() {
        let (mut g, mut lumps, from) = start();
        let beds = lumps.clone();
        let (id, bed) = g.beds[0].clone();
        let mut corner = bed;
        while g.plum.as_ref().unwrap().left.contains_key(&(corner.0, corner.1 - 1)) {
            corner.1 -= 1;
        }
        assert_ne!(corner, bed);
        lumps.insert(id, (0, corner.0, corner.1));
        g.shoved(0);
        for now in 1..CFG.lump_patience_ticks {
            step(&mut g, &mut lumps, now, stand(from));
        }
        assert_ne!(lumps, beds, "not while it may still be shoved");
        for now in CFG.lump_patience_ticks..200 {
            step(&mut g, &mut lumps, now, stand(from));
        }
        assert_eq!(lumps, beds);
    }
}

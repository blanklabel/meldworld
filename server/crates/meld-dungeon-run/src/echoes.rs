//! Ometus's floor (DG-100), where everything that is done happens again: a ghost of each party
//! walks behind it, the stones fall and go back up, and what was opened once has to be held twice.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use meld_dungeon_content::{DungeonDef, Id, ObjectKind, StairDir, Tile};
use meld_proto::common::Position;

use crate::gathering::{Cell, Near};

/// How the floor goes, in cells and ticks (`[echoes]`).
#[derive(Debug, Clone, Copy)]
pub struct Pace {
    pub shade_ticks: u64,
    /// As walked, not as the crow flies: it comes no nearer than this to somebody standing still.
    pub shade_gap: f64,
    pub shade_waits: u64,
    pub shade_meets: f64,
    pub shade_again_ticks: u64,
    pub twin_reach: f64,
    pub stone_hang_ticks: u64,
    pub stone_shiver_ticks: u64,
    pub stone_lie_ticks: u64,
    pub stone_lands: f64,
    pub bell_reach: f64,
    pub span_ticks: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Mishap {
    /// A party walked into a ghost.
    Met(String),
    PackMet(Id),
    /// Under a stone as it fell, and where that throws them.
    Struck(String, Cell),
    PackStruck(Id, Cell),
    /// On the bridge as it broke, and where they climb out.
    Fell(String, Cell),
    Opened(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stone {
    Up = 0,
    Shivering = 1,
    Down = 2,
}

#[derive(Debug, Clone, Copy)]
struct Step {
    pos: (f64, f64),
    /// Cells walked to get here.
    walked: f64,
    stay: u64,
}

/// One party's ghost.
#[derive(Debug, Clone, Default)]
struct Shade {
    trail: VecDeque<Step>,
    /// Ticks it has been on the floor, and ticks stood at the front of `trail`.
    age: u64,
    stood: u64,
    facing: (f64, f64),
}

impl Shade {
    fn follow(&mut self, at: (f64, f64), cfg: &Pace) {
        self.age += 1;
        match self.trail.back_mut() {
            Some(s) if apart(s.pos, at) < 0.02 => s.stay = (s.stay + 1).min(cfg.shade_waits.max(1)),
            last => {
                let walked = last.map_or(0.0, |s| s.walked + apart(s.pos, at));
                self.trail.push_back(Step { pos: at, walked, stay: 1 });
            }
        }
        if self.age < cfg.shade_ticks {
            return;
        }
        self.stood += 1;
        let end = self.trail.back().map_or(0.0, |s| s.walked);
        let Some(&here) = self.trail.front() else { return };
        if let Some(&next) = self.trail.get(1).filter(|n| self.stood >= here.stay && end - n.walked >= cfg.shade_gap) {
            let far = apart(here.pos, next.pos);
            if far > 1e-6 {
                self.facing = ((next.pos.0 - here.pos.0) / far, (next.pos.1 - here.pos.1) / far);
            }
            self.trail.pop_front();
            self.stood = 0;
        }
    }

    fn at(&self, cfg: &Pace) -> Option<(f64, f64)> {
        let here = self.trail.front().filter(|_| self.age >= cfg.shade_ticks)?;
        self.trail.back().filter(|s| s.walked - here.walked >= cfg.shade_gap * 0.9).map(|_| here.pos)
    }
}

#[derive(Debug)]
pub struct Echoes {
    pub floor: usize,
    twins: Vec<(Id, Cell, u8)>,
    seals: HashMap<Cell, u8>,
    open: HashSet<u8>,
    held: HashSet<Id>,
    stones: Vec<(Id, Cell)>,
    down: HashSet<Cell>,
    bells: Vec<(Id, Cell)>,
    span: HashSet<Cell>,
    whole_until: u64,
    ground: HashSet<Cell>,
    shades: BTreeMap<String, Shade>,
    /// Packs a ghost has just gone through, and when it may again.
    chilled: HashMap<Id, u64>,
    now: u64,
    /// Blows, guards and the rest, over every fight on the floor since the last clean one.
    seen: [u32; 3],
}

fn centre((x, y): Cell) -> (f64, f64) {
    (x as f64 + 0.5, y as f64 + 0.5)
}

fn cell((x, y): (f64, f64)) -> Cell {
    (x.max(0.0) as usize, y.max(0.0) as usize)
}

fn apart(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn point(p: Position) -> (f64, f64) {
    (p.x, p.y)
}

impl Echoes {
    pub fn of(def: &DungeonDef) -> Option<Self> {
        let floor = def.placements.iter().find(|p| matches!(def.objects.get(&p.id), Some(ObjectKind::Twin { .. })))?.floor;
        let on = |want: &dyn Fn(&ObjectKind) -> bool| -> Vec<(Id, Cell)> {
            let here = def.placements.iter().filter(|p| p.floor == floor && def.objects.get(&p.id).is_some_and(want));
            here.map(|p| (p.id.clone(), (p.x, p.y))).collect()
        };
        let ring = |id: &Id| match def.objects.get(id) {
            Some(ObjectKind::Twin { ring } | ObjectKind::Seal { ring }) => *ring,
            _ => 0,
        };
        let grid = &def.grids[floor];
        let cells = (0..grid.height).flat_map(|y| (0..grid.width).map(move |x| (x, y)));
        Some(Echoes {
            floor,
            twins: on(&|k| matches!(k, ObjectKind::Twin { .. })).into_iter().map(|(id, c)| (id.clone(), c, ring(&id))).collect(),
            seals: on(&|k| matches!(k, ObjectKind::Seal { .. })).into_iter().map(|(id, c)| (c, ring(&id))).collect(),
            open: HashSet::new(),
            held: HashSet::new(),
            stones: on(&|k| *k == ObjectKind::Stone),
            down: HashSet::new(),
            bells: on(&|k| *k == ObjectKind::Bell),
            span: on(&|k| *k == ObjectKind::Span).into_iter().map(|(_, c)| c).collect(),
            whole_until: 0,
            ground: cells.filter(|&(x, y)| grid.at(x, y).tile == Tile::Floor).collect(),
            shades: BTreeMap::new(),
            chilled: HashMap::new(),
            now: 0,
            seen: [0; 3],
        })
    }

    /// Whether `c` cannot be stood on: a seal still up, a stone lying there, or bridge that is
    /// not there.
    pub fn shut(&self, c: Cell) -> bool {
        self.sealed(c) || self.down.contains(&c) || (self.span.contains(&c) && !self.whole())
    }

    /// The only one of them that hides what is behind it.
    pub fn sealed(&self, c: Cell) -> bool {
        self.seals.get(&c).is_some_and(|r| !self.open.contains(r))
    }

    pub fn whole(&self) -> bool {
        self.now < self.whole_until
    }

    /// From 1, just rung, to 0, about to break.
    pub fn span_left(&self, cfg: &Pace) -> f64 {
        self.whole_until.saturating_sub(self.now) as f64 / cfg.span_ticks.max(1) as f64
    }

    /// Whether the twin `id` is stood on, or has done its work.
    pub fn twin(&self, id: &str) -> Option<(bool, bool)> {
        self.twins.iter().find(|(t, ..)| t == id).map(|(t, _, r)| (self.held.contains(t), self.open.contains(r)))
    }

    /// Everybody's ghost: whose, where, and which way it faces.
    pub fn shades(&self, cfg: &Pace) -> Vec<(&str, Position, (f64, f64))> {
        let seen = |(p, s): (&'_ String, &Shade)| s.at(cfg).map(|(x, y)| (p.clone(), Position { x, y }, s.facing));
        self.shades.iter().filter_map(|(p, s)| seen((p, s)).map(|(_, at, f)| (p.as_str(), at, f))).collect()
    }

    /// Neighbouring stones go one after another, so a field of them always has a way through it.
    pub fn stone(&self, c: Cell, cfg: &Pace) -> Stone {
        let round = (cfg.stone_hang_ticks + cfg.stone_shiver_ticks + cfg.stone_lie_ticks).max(1);
        let turn = (c.0 * 5 + c.1 * 3) as u64 % STONE_TURNS;
        let t = (self.now + turn * round / STONE_TURNS) % round;
        if t < cfg.stone_hang_ticks {
            Stone::Up
        } else if t < cfg.stone_hang_ticks + cfg.stone_shiver_ticks {
            Stone::Shivering
        } else {
            Stone::Down
        }
    }

    pub fn is_open(&self, ring: u8) -> bool {
        self.open.contains(&ring)
    }

    /// What a fight here showed him. One won with few enough turns repeated shows him nothing,
    /// and he forgets the rest.
    pub fn watched(&mut self, kinds: [u32; 3], clean: bool) {
        if clean {
            self.seen = [0; 3];
        } else {
            self.seen.iter_mut().zip(kinds).for_each(|(s, k)| *s += k);
        }
    }

    /// What he has seen most of, as an index into what [`Self::watched`] takes.
    pub fn knows(&self) -> Option<usize> {
        let most = (0..3).max_by_key(|&k| (self.seen[k], std::cmp::Reverse(k)))?;
        (self.seen[most] > 0).then_some(most)
    }

    pub fn step(&mut self, now: u64, cfg: &Pace, people: &[Near<'_>], packs: &[(Id, Position)]) -> Vec<Mishap> {
        self.now = now;
        self.shades.retain(|who, _| people.iter().any(|p| p.player == who));
        for p in people {
            self.shades.entry(p.player.to_string()).or_default().follow(point(p.pos), cfg);
        }
        let mut out = self.press(cfg, people);
        out.extend(self.ring(now, cfg, people));
        out.extend(self.fall(cfg, people, packs));
        out.extend(self.meet(now, cfg, people, packs));
        out
    }

    /// Everybody and everybody's ghost.
    fn about(&self, cfg: &Pace, people: &[Near<'_>]) -> Vec<(f64, f64)> {
        people.iter().map(|p| point(p.pos)).chain(self.shades.values().filter_map(|s| s.at(cfg))).collect()
    }

    fn press(&mut self, cfg: &Pace, people: &[Near<'_>]) -> Vec<Mishap> {
        let about = self.about(cfg, people);
        let on = |c: Cell| about.iter().any(|&p| apart(p, centre(c)) <= cfg.twin_reach);
        self.held = self.twins.iter().filter(|(_, c, _)| on(*c)).map(|(id, ..)| id.clone()).collect();
        let mut rings: Vec<u8> = self.twins.iter().map(|(.., r)| *r).filter(|r| !self.open.contains(r)).collect();
        rings.sort_unstable();
        rings.dedup();
        rings.retain(|r| self.twins.iter().filter(|(.., of)| of == r).all(|(id, ..)| self.held.contains(id)));
        self.open.extend(&rings);
        rings.into_iter().map(Mishap::Opened).collect()
    }

    fn ring(&mut self, now: u64, cfg: &Pace, people: &[Near<'_>]) -> Vec<Mishap> {
        let about = self.about(cfg, people);
        let was = self.whole_until;
        if self.bells.iter().any(|(_, c)| about.iter().any(|&p| apart(p, centre(*c)) <= cfg.bell_reach)) {
            self.whole_until = now + cfg.span_ticks;
        }
        if was != now || self.whole_until > now {
            return Vec::new();
        }
        let on = people.iter().filter(|p| self.span.contains(&cell(point(p.pos))));
        on.filter_map(|p| Some(Mishap::Fell(p.player.to_string(), self.nearest_bell(point(p.pos))?))).collect()
    }

    fn nearest_bell(&self, at: (f64, f64)) -> Option<Cell> {
        self.bells.iter().map(|(_, c)| *c).min_by(|a, b| apart(at, centre(*a)).total_cmp(&apart(at, centre(*b))))
    }

    fn fall(&mut self, cfg: &Pace, people: &[Near<'_>], packs: &[(Id, Position)]) -> Vec<Mishap> {
        let down: HashSet<Cell> = self.stones.iter().map(|(_, c)| *c).filter(|c| self.stone(*c, cfg) == Stone::Down).collect();
        let landed: Vec<Cell> = down.difference(&self.down).copied().collect();
        self.down = down;
        let under = |p: Position| landed.iter().any(|c| cell(point(p)) == *c || apart(point(p), centre(*c)) <= cfg.stone_lands);
        let mut out = Vec::new();
        for p in people.iter().filter(|p| under(p.pos)) {
            // Somebody in a fight is not there to be hit, and is not left inside a stone either.
            if p.free || self.shut(cell(point(p.pos))) {
                out.extend(self.beside(point(p.pos)).map(|c| Mishap::Struck(p.player.to_string(), c)));
            }
        }
        for (id, at) in packs.iter().filter(|(_, at)| under(*at)) {
            out.extend(self.beside(point(*at)).map(|c| Mishap::PackStruck(id.clone(), c)));
        }
        out
    }

    /// The nearest square to `at` that can be stood on, out from under every stone if there is one.
    fn beside(&self, at: (f64, f64)) -> Option<Cell> {
        let (x, y) = cell(at);
        let round = (y.saturating_sub(6)..=y + 6).flat_map(|cy| (x.saturating_sub(6)..=x + 6).map(move |cx| (cx, cy)));
        let free = round.filter(|c| self.ground.contains(c) && !self.shut(*c) && !self.span.contains(c));
        let hung = |c: &Cell| self.stones.iter().any(|(_, s)| s == c);
        free.min_by(|a, b| hung(a).cmp(&hung(b)).then(apart(at, centre(*a)).total_cmp(&apart(at, centre(*b)))).then(a.cmp(b)))
    }

    fn meet(&mut self, now: u64, cfg: &Pace, people: &[Near<'_>], packs: &[(Id, Position)]) -> Vec<Mishap> {
        let ghosts: Vec<(String, (f64, f64))> = self.shades.iter().filter_map(|(w, s)| Some((w.clone(), s.at(cfg)?))).collect();
        let mut out = Vec::new();
        for p in people.iter().filter(|p| p.free) {
            if let Some((whose, _)) = ghosts.iter().find(|(_, g)| apart(*g, point(p.pos)) <= cfg.shade_meets) {
                self.shades.remove(whose);
                out.push(Mishap::Met(p.player.to_string()));
            }
        }
        self.chilled.retain(|_, until| *until > now);
        for (id, at) in packs {
            let through = ghosts.iter().any(|(w, g)| self.shades.contains_key(w) && apart(*g, point(*at)) <= cfg.shade_meets);
            if through && !self.chilled.contains_key(id) {
                self.chilled.insert(id.clone(), now + cfg.shade_again_ticks);
                out.push(Mishap::PackMet(id.clone()));
            }
        }
        out
    }

    /// Where whoever comes down the stair stands.
    pub fn way_in(def: &DungeonDef, floor: usize) -> Option<Cell> {
        def.placements.iter().find(|p| p.floor == floor && p.dir == Some(StairDir::Up)).map(|p| (p.x, p.y))
    }
}

const STONE_TURNS: u64 = 4;

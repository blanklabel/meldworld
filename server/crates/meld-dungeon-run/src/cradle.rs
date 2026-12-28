//! What grows on Nestiph's floor (DG-96): caps that breathe, beds that heal at a price, the root
//! across the way to her and the three beds that feed it, and a dark that draws back from light.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use meld_dungeon_content::{DungeonDef, Id, ObjectKind, Tile};
use meld_proto::common::Position;

use crate::gathering::{apart, cell, centre, steps, Cell, Near};

/// How the floor goes, in cells and ticks (`[cradle]`).
#[derive(Debug, Clone, Copy)]
pub struct Seasons {
    pub cap_rest_ticks: u64,
    pub cap_swell_ticks: u64,
    pub cap_open_ticks: u64,
    pub cap_reach: f64,
    pub bed_ticks: u64,
    pub glow_ticks: u64,
    pub glow_reach: f64,
}

impl Seasons {
    /// How long a cut bed stays cut with `people` on the floor: longer for fewer than it has beds.
    pub fn bed_stays_cut(&self, beds: usize, people: usize) -> u64 {
        (self.bed_ticks as f64 * beds as f64 / people.clamp(1, beds.max(1)) as f64).round() as u64
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mishap {
    Breathed(String),
    PackBreathed(Id),
    /// A player lay down, and this pack gets up for it.
    LaidDown(String, Id),
    /// Every bed of this heart was cut at once.
    Withered(Id),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cap {
    Shut,
    Swelling,
    Open,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bed {
    Standing,
    Cut,
    GrowingBack,
    Dead,
}

#[derive(Debug)]
struct Root {
    heart: Id,
    beds: Vec<(Id, Cell)>,
    /// Ticks each has left to lie cut, and out of how many.
    cut: Vec<(u64, u64)>,
    /// The way from each bed to the heart.
    strands: Vec<Vec<Cell>>,
    dead: bool,
}

#[derive(Debug)]
struct Dark {
    squares: HashSet<Cell>,
    behind: HashSet<Cell>,
    glow: (Id, Cell),
    /// Who has the light, and the ticks left in it.
    carried: Option<(String, u64)>,
    open: HashSet<Cell>,
}

#[derive(Debug)]
pub struct Cradle {
    pub floor: usize,
    /// Which patch of caps each belongs to. A patch opens together.
    caps: Vec<(Id, Cell, usize)>,
    patches: usize,
    softbeds: Vec<(Id, Cell)>,
    root: Option<Root>,
    dark: Option<Dark>,
    breathed: HashSet<String>,
    packs_breathed: HashSet<Id>,
    /// The last pack beaten here, that nobody has raised yet.
    last: Option<Id>,
    risen: HashSet<Id>,
    stood: HashMap<String, Cell>,
    now: u64,
}

/// Caps this near one another are one patch.
const PATCH: usize = 5;

fn patches(caps: &[(Id, Cell)]) -> Vec<usize> {
    let mut of = vec![usize::MAX; caps.len()];
    let mut n = 0;
    for i in 0..caps.len() {
        if of[i] != usize::MAX {
            continue;
        }
        let mut queue = VecDeque::from([i]);
        of[i] = n;
        while let Some(a) = queue.pop_front() {
            for b in 0..caps.len() {
                let (p, q) = (caps[a].1, caps[b].1);
                if of[b] == usize::MAX && p.0.abs_diff(q.0).max(p.1.abs_diff(q.1)) <= PATCH {
                    of[b] = n;
                    queue.push_back(b);
                }
            }
        }
        n += 1;
    }
    of
}

/// The way down `left` from `from`, turning as little as it can.
fn way(left: &HashMap<Cell, usize>, from: Cell) -> Vec<Cell> {
    let mut line = vec![from];
    let mut heading = (0i64, 0i64);
    while let Some(&n) = left.get(&line[line.len() - 1]).filter(|n| **n > 0) {
        let (x, y) = line[line.len() - 1];
        let next = [heading, (1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().find_map(|(dx, dy)| {
            let c = ((x as i64 + dx) as usize, (y as i64 + dy) as usize);
            (left.get(&c) == Some(&(n - 1))).then_some((c, (dx, dy)))
        });
        let Some((c, went)) = next else { break };
        heading = went;
        line.push(c);
    }
    line
}

/// The two sides of its cell a line goes through at `i`.
fn sides(line: &[Cell], i: usize) -> &'static str {
    let to = |o: Option<&Cell>| o.map(|o| (o.0 as i64 - line[i].0 as i64, o.1 as i64 - line[i].1 as i64));
    let (a, b) = (to(i.checked_sub(1).map(|k| &line[k])), to(line.get(i + 1)));
    let (a, b) = (a.or(b.map(|(x, y)| (-x, -y))), b.or(a.map(|(x, y)| (-x, -y))));
    let has = |s: (i64, i64)| a == Some(s) || b == Some(s);
    match (has((0, -1)), has((0, 1)), has((1, 0)), has((-1, 0))) {
        (true, true, ..) => "ns",
        (true, _, true, _) => "ne",
        (true, _, _, true) => "nw",
        (_, true, true, _) => "se",
        (_, true, _, true) => "sw",
        _ => "ew",
    }
}

impl Cradle {
    /// The floor of `def` that is hers, if one is.
    pub fn of(def: &DungeonDef) -> Option<Self> {
        let floor = def.placements.iter().find(|p| def.objects.get(&p.id).is_some_and(|k| k.is_growth()))?.floor;
        let grid = &def.grids[floor];
        let on = |want: ObjectKind| -> Vec<(Id, Cell)> {
            let here = def.placements.iter().filter(|p| p.floor == floor && def.objects.get(&p.id) == Some(&want));
            here.map(|p| (p.id.clone(), (p.x, p.y))).collect()
        };
        let ground = |(x, y): Cell| {
            let shut = |id: &Id| def.objects.get(id).is_some_and(|k| k.is_barrier() || *k == ObjectKind::Dark);
            x < grid.width && y < grid.height && grid.at(x, y).tile == Tile::Floor && !grid.at(x, y).object.as_ref().is_some_and(shut)
        };
        let caps = on(ObjectKind::Cap);
        let of = patches(&caps);
        let root = on(ObjectKind::Heart).pop().map(|(heart, at)| {
            let beds = on(ObjectKind::Bed);
            let left = steps(at, ground);
            Root { heart, cut: vec![(0, 1); beds.len()], strands: beds.iter().map(|(_, c)| way(&left, *c)).collect(), beds, dead: false }
        });
        let dark = on(ObjectKind::Glow).pop().map(|glow| {
            let squares: HashSet<Cell> = on(ObjectKind::Dark).into_iter().map(|(_, c)| c).collect();
            let lit = steps(glow.1, ground);
            let beside = |&(x, y): &Cell| [(x + 1, y), (x.wrapping_sub(1), y), (x, y + 1), (x, y.wrapping_sub(1))];
            let behind = squares.iter().flat_map(beside).filter(|c| ground(*c) && !lit.contains_key(c)).flat_map(|c| steps(c, ground).into_keys()).collect();
            Dark { squares, behind, glow, carried: None, open: HashSet::new() }
        });
        Some(Cradle {
            floor,
            patches: of.iter().max().map_or(0, |n| n + 1),
            caps: caps.into_iter().zip(of).map(|((id, c), n)| (id, c, n)).collect(),
            softbeds: on(ObjectKind::Softbed),
            root,
            dark,
            breathed: HashSet::new(),
            packs_breathed: HashSet::new(),
            last: None,
            risen: HashSet::new(),
            stood: HashMap::new(),
            now: 0,
        })
    }

    fn cap_at(&self, patch: usize, cfg: &Seasons) -> Cap {
        let round = (cfg.cap_rest_ticks + cfg.cap_swell_ticks + cfg.cap_open_ticks).max(1);
        let t = (self.now + round * patch as u64 / self.patches.max(1) as u64) % round;
        if t < cfg.cap_rest_ticks {
            Cap::Shut
        } else if t < cfg.cap_rest_ticks + cfg.cap_swell_ticks {
            Cap::Swelling
        } else {
            Cap::Open
        }
    }

    pub fn cap(&self, id: &str, cfg: &Seasons) -> Option<Cap> {
        self.caps.iter().find(|(c, ..)| c == id).map(|(.., patch)| self.cap_at(*patch, cfg))
    }

    /// Whether somebody at `c` is where a cap breathes, and what that cap is doing.
    pub fn breath_at(&self, c: Cell, cfg: &Seasons) -> Option<Cap> {
        let near = self.caps.iter().find(|(_, at, _)| apart(centre(*at), centre(c)) <= cfg.cap_reach);
        near.map(|(.., patch)| self.cap_at(*patch, cfg))
    }

    pub fn bed(&self, id: &str) -> Option<Bed> {
        let r = self.root.as_ref()?;
        let (left, of) = r.cut[r.beds.iter().position(|(b, _)| b == id)?];
        Some(if r.dead {
            Bed::Dead
        } else if left == 0 {
            Bed::Standing
        } else if left * 3 <= of {
            Bed::GrowingBack
        } else {
            Bed::Cut
        })
    }

    pub fn root_is_dead(&self) -> bool {
        self.root.as_ref().is_some_and(|r| r.dead)
    }

    /// Every cell a strand of the root runs over, the sides it joins, and whether it is alive.
    pub fn strands(&self) -> Vec<(Cell, &'static str, bool)> {
        let Some(r) = &self.root else { return Vec::new() };
        let mut out: BTreeMap<Cell, (&'static str, bool)> = BTreeMap::new();
        for (n, line) in r.strands.iter().enumerate() {
            let alive = !r.dead && r.cut[n].0 == 0;
            for i in 1..line.len().saturating_sub(1) {
                let e = out.entry(line[i]).or_insert((sides(line, i), false));
                if alive && !e.1 {
                    *e = (sides(line, i), true);
                }
            }
        }
        out.into_iter().map(|(c, (s, alive))| (c, s, alive)).collect()
    }

    /// Whether lying down on one would raise anything.
    pub fn softbed_waits(&self) -> bool {
        self.last.is_some()
    }

    pub fn glow_is_home(&self) -> bool {
        self.dark.as_ref().is_some_and(|d| d.carried.is_none())
    }

    /// Who carries the light, and how much of it is left, from 1 to 0.
    pub fn carrier(&self, cfg: &Seasons) -> Option<(&str, f64)> {
        let (who, left) = self.dark.as_ref()?.carried.as_ref()?;
        Some((who, *left as f64 / cfg.glow_ticks.max(1) as f64))
    }

    pub fn parted(&self, c: Cell) -> bool {
        self.dark.as_ref().is_some_and(|d| d.open.contains(&c))
    }

    pub fn has_spores(&self, player: &str) -> bool {
        self.breathed.contains(player)
    }

    pub fn pack_has_spores(&self, pack: &str) -> bool {
        self.packs_breathed.contains(pack)
    }

    /// The same, and it is over: a fight has begun.
    pub fn shed_spores(&mut self, player: &str) -> bool {
        self.breathed.remove(player)
    }

    pub fn pack_sheds_spores(&mut self, pack: &str) -> bool {
        self.packs_breathed.remove(pack)
    }

    pub fn has_risen(&self, pack: &str) -> bool {
        self.risen.contains(pack)
    }

    /// Whether anything raised here is still up, by who is `beaten`.
    pub fn growing_for_her(&self, beaten: impl Fn(&str) -> bool) -> bool {
        self.risen.iter().any(|p| !beaten(p))
    }

    /// Pack `id` was beaten here. One that had risen stays dead.
    pub(crate) fn beaten(&mut self, id: &str) {
        self.packs_breathed.remove(id);
        if !self.risen.contains(id) {
            self.last = Some(id.to_string());
        }
    }

    pub(crate) fn raised(&mut self, id: &str) {
        self.risen.insert(id.to_string());
    }

    /// Pack `id` got up by itself.
    pub(crate) fn stood_up(&mut self, id: &str) {
        self.risen.remove(id);
        if self.last.as_deref() == Some(id) {
            self.last = None;
        }
    }

    /// One tick, with `people` and `packs` on the floor, and what came of it.
    pub fn step(&mut self, now: u64, cfg: &Seasons, people: &[Near<'_>], packs: &[(Id, Position)]) -> Vec<Mishap> {
        self.now = now;
        if people.is_empty() {
            self.stood.clear();
            if let Some(d) = &mut self.dark {
                d.carried = None;
                d.open.clear();
            }
            return Vec::new();
        }
        let mut out = Vec::new();
        self.grow_back(people);
        for p in people.iter().filter(|p| p.free) {
            let at = cell((p.pos.x, p.pos.y));
            if self.stood.insert(p.player.to_string(), at) != Some(at) {
                out.extend(self.stepped_on(p.player, at, cfg, people.len()));
            }
        }
        self.stood.retain(|who, _| people.iter().any(|p| p.player == who));
        self.breathe(cfg, people, packs, &mut out);
        self.shine(cfg, people);
        out
    }

    /// Nothing grows while anybody is held up in a fight.
    fn grow_back(&mut self, people: &[Near<'_>]) {
        let Some(r) = self.root.as_mut().filter(|r| !r.dead && people.iter().all(|p| p.free)) else { return };
        for (left, _) in &mut r.cut {
            *left = left.saturating_sub(1);
        }
    }

    fn stepped_on(&mut self, who: &str, at: Cell, cfg: &Seasons, people: usize) -> Option<Mishap> {
        if let Some(r) = self.root.as_mut().filter(|r| !r.dead) {
            if let Some(i) = r.beds.iter().position(|(_, c)| *c == at) {
                let long = cfg.bed_stays_cut(r.beds.len(), people);
                r.cut[i] = (long, long);
                if r.cut.iter().all(|(left, _)| *left > 0) {
                    r.dead = true;
                    return Some(Mishap::Withered(r.heart.clone()));
                }
            }
        }
        if let Some(d) = self.dark.as_mut().filter(|d| d.glow.1 == at && d.carried.is_none()) {
            d.carried = Some((who.to_string(), cfg.glow_ticks));
        }
        if self.softbeds.iter().any(|(_, c)| *c == at) {
            let pack = self.last.take()?;
            return Some(Mishap::LaidDown(who.to_string(), pack));
        }
        None
    }

    fn breathe(&mut self, cfg: &Seasons, people: &[Near<'_>], packs: &[(Id, Position)], out: &mut Vec<Mishap>) {
        let open: Vec<(f64, f64)> =
            self.caps.iter().filter(|(.., patch)| self.cap_at(*patch, cfg) == Cap::Open).map(|(_, c, _)| centre(*c)).collect();
        let under = |p: &Position| open.iter().any(|c| apart(*c, (p.x, p.y)) <= cfg.cap_reach);
        for p in people.iter().filter(|p| p.free && under(&p.pos)) {
            if self.breathed.insert(p.player.to_string()) {
                out.push(Mishap::Breathed(p.player.to_string()));
            }
        }
        for (id, _) in packs.iter().filter(|(_, at)| under(at)) {
            if self.packs_breathed.insert(id.clone()) {
                out.push(Mishap::PackBreathed(id.clone()));
            }
        }
    }

    fn shine(&mut self, cfg: &Seasons, people: &[Near<'_>]) {
        let Some(d) = &mut self.dark else { return };
        let bearer = d.carried.as_ref().and_then(|(who, _)| people.iter().find(|p| p.player == who));
        let light = bearer.map(|p| (p.pos.x, p.pos.y));
        match (&mut d.carried, bearer) {
            (Some((_, left)), Some(p)) if p.free => *left = left.saturating_sub(1),
            (Some(_), Some(_)) => {}
            (carried, _) => *carried = None,
        }
        if d.carried.as_ref().is_some_and(|(_, left)| *left == 0) {
            d.carried = None;
        }
        // It keeps people out and never in.
        let own = |p: &(f64, f64)| d.squares.contains(&cell(*p)) || d.behind.contains(&cell(*p));
        let openers: Vec<(f64, f64)> = people.iter().map(|p| (p.pos.x, p.pos.y)).filter(own).chain(light).collect();
        d.open = d.squares.iter().copied().filter(|s| openers.iter().any(|p| apart(centre(*s), *p) <= cfg.glow_reach)).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DungeonInstance;

    const CFG: Seasons = Seasons {
        cap_rest_ticks: 45,
        cap_swell_ticks: 18,
        cap_open_ticks: 14,
        cap_reach: 1.6,
        bed_ticks: 100,
        glow_ticks: 260,
        glow_reach: 3.2,
    };

    fn def() -> &'static DungeonDef {
        meld_dungeon_content::by_name("still_point").unwrap()
    }

    fn start() -> Cradle {
        Cradle::of(def()).expect("something grows there")
    }

    fn stand(c: Cell) -> Position {
        Position { x: centre(c).0, y: centre(c).1 }
    }

    fn step(c: &mut Cradle, now: u64, at: Cell) -> Vec<Mishap> {
        c.step(now, &CFG, &[Near { player: "p", pos: stand(at), free: true }], &[])
    }

    fn beds(c: &Cradle) -> Vec<(Id, Cell)> {
        c.root.as_ref().unwrap().beds.clone()
    }

    /// The stair down to it, where nothing grows.
    const SAFE: Cell = (5, 21);

    #[test]
    fn it_is_the_second_floor_and_has_all_of_it() {
        let c = start();
        assert_eq!(c.floor, 1);
        assert!(c.patches >= 3 && c.softbeds.len() == 2 && beds(&c).len() == 3 && c.dark.is_some());
        assert!(!c.dark.as_ref().unwrap().behind.is_empty());
        assert!(Cradle::of(meld_dungeon_content::by_name("sunken_vault").unwrap()).is_none());
    }

    #[test]
    fn a_cap_swells_before_it_opens_and_only_breathes_on_who_is_beside_it() {
        let mut c = start();
        let (id, at, _) = c.caps[0].clone();
        let mut was = Cap::Shut;
        let mut opened = 0;
        for now in 0..400 {
            let got = step(&mut c, now, at);
            let is = c.cap(&id, &CFG).unwrap();
            assert!(!(was == Cap::Shut && is == Cap::Open && now > 0), "no warning");
            assert_eq!(!got.is_empty(), is == Cap::Open && opened == 0, "{now} {got:?}");
            opened += got.len();
            was = is;
        }
        assert_eq!(opened, 1, "one breath is enough");
        assert!(c.shed_spores("p") && !c.has_spores("p"));
        assert!((400..800).all(|now| step(&mut c, now, SAFE).is_empty()));
    }

    #[test]
    fn the_caps_never_all_breathe_at_once() {
        let mut c = start();
        for now in 0..200 {
            step(&mut c, now, SAFE);
            let open = (0..c.patches).filter(|p| c.cap_at(*p, &CFG) == Cap::Open).count();
            assert!(open < c.patches, "at {now}");
        }
    }

    #[test]
    fn a_pack_among_the_caps_breathes_it_in_as_well() {
        let mut c = start();
        let at = c.caps[0].1;
        let packs = [("S".to_string(), stand(at))];
        let got: Vec<Mishap> = (0..200)
            .flat_map(|now| c.step(now, &CFG, &[Near { player: "p", pos: stand(SAFE), free: true }], &packs))
            .collect();
        assert_eq!(got, [Mishap::PackBreathed("S".into())]);
        c.beaten("S");
        assert!(!c.pack_has_spores("S"));
    }

    #[test]
    fn the_root_dies_only_when_every_bed_lies_cut_at_once() {
        let mut c = start();
        let all = beds(&c);
        let grow = CFG.bed_stays_cut(3, 1);
        assert_eq!((grow, CFG.bed_stays_cut(3, 3), CFG.bed_stays_cut(3, 8)), (300, 100, 100));
        let mut now = 0;
        for (_, at) in &all[..2] {
            assert!(step(&mut c, now, *at).is_empty());
            now += 1;
        }
        assert_eq!(c.bed(&all[0].0), Some(Bed::Cut));
        for _ in 0..grow {
            now += 1;
            step(&mut c, now, SAFE);
        }
        assert_eq!(c.bed(&all[0].0), Some(Bed::Standing), "it grew back");
        assert!(step(&mut c, now + 1, all[2].1).is_empty() && !c.root_is_dead());
        step(&mut c, now + 2, all[0].1);
        assert_eq!(step(&mut c, now + 3, all[1].1).len(), 1);
        assert!(c.root_is_dead() && c.strands().iter().all(|(.., alive)| !alive));
        assert_eq!(c.bed(&all[0].0), Some(Bed::Dead));
    }

    #[test]
    fn a_strand_runs_from_every_bed_and_dies_back_with_it() {
        let mut c = start();
        let whole = c.strands().iter().filter(|s| s.2).count();
        assert!(whole > 40 && c.strands().len() == whole);
        let at = beds(&c)[0].1;
        step(&mut c, 0, at);
        let left = c.strands().iter().filter(|s| s.2).count();
        assert!(left < whole && left > 0);
    }

    #[test]
    fn nothing_grows_back_during_a_fight() {
        let mut c = start();
        let (id, at) = beds(&c)[0].clone();
        step(&mut c, 0, at);
        for now in 1..5000 {
            c.step(now, &CFG, &[Near { player: "p", pos: stand(at), free: false }], &[]);
        }
        assert_eq!(c.bed(&id), Some(Bed::Cut));
    }

    #[test]
    fn a_soft_bed_raises_the_last_pack_once_and_never_the_same_one_twice() {
        let mut c = start();
        let at = c.softbeds[0].1;
        assert!(step(&mut c, 0, at).is_empty(), "nothing to raise");
        c.beaten("A");
        c.beaten("B");
        step(&mut c, 1, SAFE);
        assert_eq!(step(&mut c, 2, at), [Mishap::LaidDown("p".into(), "B".into())]);
        c.stood_up("B");
        c.raised("B");
        assert!(c.has_risen("B") && c.growing_for_her(|_| false) && !c.growing_for_her(|p| p == "B"));
        c.beaten("B");
        step(&mut c, 3, SAFE);
        assert!(step(&mut c, 4, at).is_empty(), "it has been up once already");
    }

    #[test]
    fn the_dark_parts_for_the_light_and_shuts_when_it_is_spent() {
        let mut c = start();
        let (glow, squares) = (c.dark.as_ref().unwrap().glow.1, c.dark.as_ref().unwrap().squares.clone());
        let near = *squares.iter().max_by_key(|s| s.0).unwrap();
        let before = (near.0 + 1, near.1);
        step(&mut c, 0, before);
        assert!(squares.iter().all(|s| !c.parted(*s)), "it parted for nobody");
        step(&mut c, 1, glow);
        assert!(!c.glow_is_home() && c.carrier(&CFG).is_some_and(|(who, _)| who == "p"));
        step(&mut c, 2, before);
        assert!(c.parted(near));
        for now in 3..3 + CFG.glow_ticks {
            step(&mut c, now, before);
        }
        assert!(c.glow_is_home() && !c.parted(near));
        step(&mut c, 900, near);
        assert!(c.parted(near), "nobody is walled in");
    }

    #[test]
    fn a_withered_root_opens_the_way_and_a_raised_pack_is_up_again() {
        let mut d = DungeonInstance::new(1, def(), 100, 20);
        d.enter("p");
        let all = beds(d.cradle().unwrap());
        let free = HashSet::from(["p".to_string()]);
        let mut now = 0;
        let mut go = |d: &mut DungeonInstance, at: Cell| {
            now += 1;
            d.set_pos("p", 1, stand(at));
            d.step_cradle(now, &CFG, &free, &HashSet::new())
        };
        let gates: Vec<Cell> = def().placements.iter().filter(|p| p.floor == 1 && matches!(def().objects.get(&p.id), Some(ObjectKind::Gate { .. }))).map(|p| (p.x, p.y)).collect();
        assert!(!gates.is_empty() && gates.iter().all(|g| !d.walkable(1, stand(*g))));
        for (_, at) in &all {
            go(&mut d, *at);
        }
        assert!(gates.iter().all(|g| d.walkable(1, stand(*g))));

        let pack = def().placements.iter().find(|p| p.floor == 1 && matches!(def().objects.get(&p.id), Some(ObjectKind::Spawn { .. }))).unwrap().id.clone();
        d.activate(&pack);
        d.fell(&pack, 0);
        assert!(d.is_active(&pack));
        let bed = d.cradle().unwrap().softbeds[0].1;
        go(&mut d, bed);
        assert!(!d.is_active(&pack) && d.cradle().unwrap().has_risen(&pack));
        assert_eq!(d.returns(&pack), 0, "no stronger for it");
    }

    #[test]
    fn one_person_can_cut_all_three_beds_and_carry_the_light_with_time_to_spare() {
        let per_tick = 0.6;
        let round = meld_dungeon_content::bed_round(def(), 1).unwrap() as f64 / per_tick;
        let time = CFG.bed_stays_cut(3, 1) as f64;
        assert!(round * 1.4 < time && time < round * 3.0, "{round} ticks of walking in {time}");
        let walk = meld_dungeon_content::glow_walk(def(), 1).unwrap() as f64 / per_tick;
        assert!(walk * 1.3 < CFG.glow_ticks as f64 && (CFG.glow_ticks as f64) < walk * 3.0, "{walk} ticks of walking in {}", CFG.glow_ticks);
    }
}

//! What is on offer on Slake's floor (DG-97): a carpet that is a tongue, perfume that turns
//! whoever walks through it, a table with something under it, and three guests waiting to be fed.

use std::collections::{HashMap, HashSet};

use meld_dungeon_content::{DungeonDef, Id, LaidTable, ObjectKind, StairDir, Tile};
use meld_proto::common::Position;

use crate::gathering::{apart, cell, centre, steps, Cell, Near};
use crate::mix;

/// How the floor goes, in cells and ticks (`[banquet]`).
#[derive(Debug, Clone, Copy)]
pub struct Service {
    pub runner_tastes_ticks: u64,
    pub runner_ripple_ticks: u64,
    pub runner_roll_ticks: u64,
    pub runner_rest_ticks: u64,
    pub haze_reach: f64,
    pub haze_drift: f64,
    pub haze_round_ticks: u64,
    pub haze_pull: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mishap {
    /// A carpet rolled a player up, who is to be put down at the cell it names.
    Rolled(String, Cell),
    /// The same for a pack.
    PackRolled(Id, Cell),
    /// A guest was brought somebody else's dish.
    Refused(String),
    /// Every guest has their own.
    Seated(Id),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tongue {
    Still,
    Rippling,
    Rolling,
}

#[derive(Debug)]
struct Carpet {
    cells: HashSet<Cell>,
    door: Cell,
    /// How many ticks in a row somebody has been on it.
    tasted: u64,
    since: Option<u64>,
}

/// A cloud of perfume.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Haze {
    pub at: (f64, f64),
    /// The nearest thing on offer in sight of it, if there is one.
    pub toward: Option<(f64, f64)>,
}

#[derive(Debug)]
struct Dish {
    id: Id,
    home: Cell,
    with: Option<String>,
    served: bool,
}

#[derive(Debug)]
struct Seat {
    id: Id,
    at: Cell,
    /// Which dish they are painted with.
    wants: usize,
}

#[derive(Debug)]
pub struct Banquet {
    pub floor: usize,
    carpets: Vec<Carpet>,
    censers: Vec<Cell>,
    hazes: Vec<Haze>,
    reach: f64,
    pull: f64,
    table: Option<LaidTable>,
    platter: Option<Cell>,
    taken: usize,
    left: usize,
    dishes: Vec<Dish>,
    seats: Vec<Seat>,
    seating: Option<Id>,
    seated: bool,
    /// Who stood where when it was last looked at, so a step onto something counts once.
    stood: HashMap<String, Cell>,
    now: u64,
}

impl Banquet {
    /// The floor of `def` with something laid out on it, if one has.
    pub fn of(def: &DungeonDef) -> Option<Self> {
        let floor = def.placements.iter().find(|p| def.objects.get(&p.id).is_some_and(|k| k.is_banquet()))?.floor;
        let grid = &def.grids[floor];
        let on = |want: ObjectKind| -> Vec<(Id, Cell)> {
            let here = def.placements.iter().filter(|p| p.floor == floor && def.objects.get(&p.id) == Some(&want));
            let mut all: Vec<_> = here.map(|p| (p.id.clone(), (p.x, p.y))).collect();
            all.sort_by_key(|(_, c)| *c);
            all
        };
        let arrival = def.placements.iter().filter(|p| p.dir == Some(StairDir::Up)).chain(&def.entrances).find(|p| p.floor == floor)?;
        let open = |(x, y): Cell| x < grid.width && y < grid.height && grid.at(x, y).tile == Tile::Floor;
        let from_the_door = steps((arrival.x, arrival.y), open);
        let mut red: HashSet<Cell> = on(ObjectKind::Runner).into_iter().map(|(_, c)| c).collect();
        let mut carpets = Vec::new();
        while let Some(&first) = red.iter().min() {
            let cells: HashSet<Cell> = steps(first, |c| red.contains(&c)).into_keys().collect();
            red.retain(|c| !cells.contains(c));
            let beside = |&(x, y): &Cell| [(x + 1, y), (x.wrapping_sub(1), y), (x, y + 1), (x, y.wrapping_sub(1))];
            let door = cells.iter().flat_map(beside).filter(|c| !cells.contains(c)).filter_map(|c| Some((from_the_door.get(&c)?, c))).min().map(|(_, c)| c);
            carpets.extend(door.map(|door| Carpet { cells, door, tasted: 0, since: None }));
        }
        let censers: Vec<Cell> = on(ObjectKind::Censer).into_iter().map(|(_, c)| c).collect();
        Some(Banquet {
            floor,
            carpets,
            hazes: censers.iter().map(|c| Haze { at: centre(*c), toward: None }).collect(),
            censers,
            reach: 0.0,
            pull: 0.0,
            table: def.laid_table(floor),
            platter: on(ObjectKind::Platter).pop().map(|(_, c)| c),
            taken: 0,
            left: 0,
            dishes: on(ObjectKind::Dish).into_iter().map(|(id, home)| Dish { id, home, with: None, served: false }).collect(),
            seats: on(ObjectKind::Seat).into_iter().enumerate().map(|(wants, (id, at))| Seat { id, at, wants }).collect(),
            seating: on(ObjectKind::Seating).pop().map(|(id, _)| id),
            seated: false,
            stood: HashMap::new(),
            now: 0,
        })
    }

    /// Sit the guests down by this copy's own dice.
    pub fn roll(&mut self, seed: u64) {
        for i in (1..self.seats.len()).rev() {
            let k = (mix(seed, &self.seats[i].id, i as u64) % (i as u64 + 1)) as usize;
            let (a, b) = (self.seats[i].wants, self.seats[k].wants);
            (self.seats[i].wants, self.seats[k].wants) = (b, a);
        }
    }

    pub fn is_carpet(&self, c: Cell) -> bool {
        self.carpets.iter().any(|k| k.cells.contains(&c))
    }

    /// Every square of carpet, and what it is doing.
    pub fn carpet(&self, cfg: &Service) -> Vec<(Cell, Tongue)> {
        let mut out: Vec<_> = self.carpets.iter().flat_map(|k| k.cells.iter().map(|c| (*c, k.doing(self.now, cfg)))).collect();
        out.sort_unstable_by_key(|(c, _)| *c);
        out
    }

    /// Which edge of its carpet `c` is: its far end, and its top, middle or foot as it is drawn.
    pub fn edge(&self, c: Cell) -> Option<(bool, char)> {
        let k = self.carpets.iter().find(|k| k.cells.contains(&c))?;
        let on = |x: usize, y: usize| k.cells.contains(&(x, y));
        let side = if !on(c.0, c.1.wrapping_sub(1)) { 'n' } else if !on(c.0, c.1 + 1) { 's' } else { 'm' };
        let out = if k.door.0 <= c.0 { c.0 + 1 } else { c.0.wrapping_sub(1) };
        Some((!on(out, c.1), side))
    }

    pub fn doing(&self, c: Cell, cfg: &Service) -> Option<Tongue> {
        self.carpets.iter().find(|k| k.cells.contains(&c)).map(|k| k.doing(self.now, cfg))
    }

    pub fn hazes(&self) -> &[Haze] {
        &self.hazes
    }

    /// The way the perfume leads from `at`, and how hard.
    pub fn led(&self, at: Position) -> Option<((f64, f64), f64)> {
        let at = (at.x, at.y);
        let in_it = self.hazes.iter().filter(|h| apart(h.at, at) <= self.reach);
        let near = in_it.min_by(|a, b| apart(a.at, at).total_cmp(&apart(b.at, at)))?;
        near.toward.map(|t| ((t.0 - at.0, t.1 - at.1), self.pull))
    }

    /// A chest on the table was opened: what that opens, or what it brings out.
    pub fn took(&mut self, chest: &str) -> Option<Taken> {
        let table = self.table.as_ref().filter(|t| t.chests.iter().any(|c| c == chest))?;
        self.taken += 1;
        match self.taken {
            1 => Some(Taken::Welcome(table.id.clone())),
            n => table.under.get(n - 2).cloned().map(Taken::Woke),
        }
    }

    /// Whether the table itself stands on `c`, which nobody walks through.
    pub fn is_table(&self, c: Cell) -> bool {
        self.table.as_ref().is_some_and(|t| t.cells.contains(&c))
    }

    pub fn is_on_the_table(&self, chest: &str) -> bool {
        self.table.as_ref().is_some_and(|t| t.chests.iter().any(|c| c == chest))
    }

    pub fn is_under_the_table(&self, pack: &str) -> bool {
        self.table.as_ref().is_some_and(|t| t.under.iter().any(|c| c == pack))
    }

    pub fn taken(&self) -> usize {
        self.taken
    }

    /// Whether more has been taken from the table than was left on the platter to make up for it.
    pub fn greedy(&self) -> bool {
        self.taken > 1 + self.left
    }

    pub fn platter(&self) -> Option<Cell> {
        self.platter
    }

    pub fn left(&self) -> usize {
        self.left
    }

    /// Somebody has left something. `false` when nothing was owed.
    pub fn leave(&mut self) -> bool {
        let owed = self.greedy();
        self.left += usize::from(owed);
        owed
    }

    /// Which dish `id` is, counted from 0, and whether it is there to be picked up.
    pub fn dish(&self, id: &str) -> Option<(usize, bool)> {
        self.dishes.iter().position(|d| d.id == id).map(|i| (i, self.dishes[i].with.is_none() && !self.dishes[i].served))
    }

    /// Which dish the guest at `id` is painted with, and whether they have it.
    pub fn seat(&self, id: &str) -> Option<(usize, bool)> {
        let s = self.seats.iter().find(|s| s.id == id)?;
        Some((s.wants, self.dishes[s.wants].served))
    }

    /// Who has a dish in hand, and which.
    pub fn carried(&self) -> impl Iterator<Item = (&str, usize)> {
        self.dishes.iter().enumerate().filter_map(|(i, d)| Some((d.with.as_deref()?, i)))
    }

    pub fn table(&self) -> Option<&LaidTable> {
        self.table.as_ref()
    }

    pub fn carried_by(&self, player: &str) -> Option<usize> {
        self.dishes.iter().position(|d| d.with.as_deref() == Some(player))
    }

    pub fn is_seated(&self) -> bool {
        self.seated
    }

    /// Where to go next with the seating, for whoever knows how it works: the seat a dish in
    /// hand is for, or any dish still to be taken.
    pub fn errands(&self, player: &str) -> Vec<Cell> {
        match self.carried_by(player) {
            Some(d) => self.seats.iter().filter(|s| s.wants == d).map(|s| s.at).collect(),
            None => self.dishes.iter().filter(|d| d.with.is_none() && !d.served).map(|d| d.home).collect(),
        }
    }

    /// One tick, with `people` and `packs` on the floor, and what came of it. `offers` is what
    /// else there is to want, and `sees` whether one place can be seen from another.
    pub fn step(&mut self, now: u64, cfg: &Service, people: &[Near<'_>], packs: &[(Id, Position)], offers: &[(f64, f64)], sees: &dyn Fn((f64, f64), (f64, f64)) -> bool) -> Vec<Mishap> {
        self.now = now;
        (self.reach, self.pull) = (cfg.haze_reach, cfg.haze_pull);
        let mut out = self.trodden(people);
        for k in &mut self.carpets {
            out.extend(k.step(now, cfg, people, packs));
        }
        self.drift(now, cfg, offers, sees);
        out
    }

    fn drift(&mut self, now: u64, cfg: &Service, offers: &[(f64, f64)], sees: &dyn Fn((f64, f64), (f64, f64)) -> bool) {
        for (i, (h, home)) in self.hazes.iter_mut().zip(&self.censers).enumerate() {
            let round = now as f64 / cfg.haze_round_ticks.max(1) as f64 + i as f64 * 0.37;
            let (sin, cos) = (round * std::f64::consts::TAU).sin_cos();
            let c = centre(*home);
            h.at = (c.0 + cos * cfg.haze_drift, c.1 + sin * cfg.haze_drift);
            let red = self.carpets.iter().flat_map(|k| k.cells.iter().map(|c| centre(*c)));
            let mut wants: Vec<(f64, f64)> = red.chain(offers.iter().copied()).collect();
            wants.sort_by(|a, b| apart(*a, h.at).total_cmp(&apart(*b, h.at)).then(a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal)));
            h.toward = wants.into_iter().find(|w| sees(h.at, *w));
        }
    }

    /// Dishes taken up and set down.
    fn trodden(&mut self, people: &[Near<'_>]) -> Vec<Mishap> {
        for d in &mut self.dishes {
            if d.with.as_ref().is_some_and(|p| !people.iter().any(|n| n.player == p)) {
                d.with = None;
            }
        }
        self.stood.retain(|who, _| people.iter().any(|p| p.player == who));
        let mut out = Vec::new();
        for p in people {
            let at = cell((p.pos.x, p.pos.y));
            if self.stood.insert(p.player.to_string(), at) == Some(at) || self.seated {
                continue;
            }
            let holds = self.carried_by(p.player);
            if let Some(i) = self.dishes.iter().position(|d| d.home == at && d.with.is_none() && !d.served) {
                if let Some(h) = holds {
                    self.dishes[h].with = None;
                }
                self.dishes[i].with = Some(p.player.to_string());
                continue;
            }
            let (Some(h), Some(s)) = (holds, self.seats.iter().find(|s| s.at == at)) else { continue };
            if self.dishes[s.wants].served {
                continue;
            }
            self.dishes[h].with = None;
            if s.wants != h {
                out.push(Mishap::Refused(p.player.to_string()));
                continue;
            }
            self.dishes[h].served = true;
            if self.dishes.iter().all(|d| d.served) {
                self.seated = true;
                out.extend(self.seating.clone().map(Mishap::Seated));
            }
        }
        out
    }
}

/// What taking a chest from the table does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Taken {
    /// The first is free.
    Welcome(Id),
    /// This pack comes out from under the cloth.
    Woke(Id),
}

impl Carpet {
    fn doing(&self, now: u64, cfg: &Service) -> Tongue {
        match self.since.map(|s| now.saturating_sub(s)) {
            Some(t) if t < cfg.runner_ripple_ticks => Tongue::Rippling,
            Some(t) if t < cfg.runner_ripple_ticks + cfg.runner_roll_ticks => Tongue::Rolling,
            _ => Tongue::Still,
        }
    }

    fn step(&mut self, now: u64, cfg: &Service, people: &[Near<'_>], packs: &[(Id, Position)]) -> Vec<Mishap> {
        let on = |p: &Position| self.cells.contains(&cell((p.x, p.y)));
        let tread = people.iter().any(|p| p.free && on(&p.pos));
        let whole = cfg.runner_ripple_ticks + cfg.runner_roll_ticks + cfg.runner_rest_ticks;
        if self.since.is_some_and(|s| now.saturating_sub(s) >= whole) {
            (self.since, self.tasted) = (None, 0);
        }
        if self.since.is_none() {
            self.tasted = if tread { self.tasted + 1 } else { 0 };
            if self.tasted > cfg.runner_tastes_ticks {
                self.since = Some(now);
            }
            return Vec::new();
        }
        if self.doing(now, cfg) != Tongue::Rolling {
            return Vec::new();
        }
        let people = people.iter().filter(|p| p.free && on(&p.pos)).map(|p| Mishap::Rolled(p.player.to_string(), self.door));
        people.chain(packs.iter().filter(|(_, at)| on(at)).map(|(id, _)| Mishap::PackRolled(id.clone(), self.door))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DungeonInstance;

    const CFG: Service = Service {
        runner_tastes_ticks: 12,
        runner_ripple_ticks: 12,
        runner_roll_ticks: 5,
        runner_rest_ticks: 30,
        haze_reach: 3.2,
        haze_drift: 3.0,
        haze_round_ticks: 240,
        haze_pull: 0.75,
    };

    fn def() -> &'static DungeonDef {
        meld_dungeon_content::by_name("still_point").unwrap()
    }

    fn start(seed: u64) -> Banquet {
        let mut b = Banquet::of(def()).expect("something is laid out");
        b.roll(seed);
        b
    }

    fn stand((x, y): Cell) -> Position {
        Position { x: centre((x, y)).0, y: centre((x, y)).1 }
    }

    fn step(b: &mut Banquet, now: u64, at: Cell) -> Vec<Mishap> {
        b.step(now, &CFG, &[Near { player: "p", pos: stand(at), free: true }], &[], &[], &|_, _| true)
    }

    const RED: Cell = (25, 18);
    const BESIDE: Cell = (25, 16);

    #[test]
    fn a_carpet_ripples_and_then_rolls_whoever_stayed_on_it_to_the_end_they_came_in_by() {
        let mut b = start(1);
        let (mut rippled, mut rolled) = (None, None);
        for now in 0..60 {
            let did = step(&mut b, now, RED);
            if b.doing(RED, &CFG) == Some(Tongue::Rippling) {
                rippled.get_or_insert(now);
            }
            if let Some(Mishap::Rolled(who, to)) = did.first() {
                assert_eq!((who.as_str(), to.0), ("p", 14), "{to:?}");
                rolled.get_or_insert(now);
            }
        }
        assert_eq!(rolled.unwrap() - rippled.unwrap(), CFG.runner_ripple_ticks);
    }

    #[test]
    fn whoever_steps_off_when_it_ripples_is_left_alone_and_then_has_time_to_cross() {
        let mut b = start(1);
        let mut now = 0;
        while b.doing(RED, &CFG) != Some(Tongue::Rippling) {
            assert!(step(&mut b, now, RED).is_empty());
            now += 1;
        }
        while b.doing(RED, &CFG) != Some(Tongue::Still) {
            assert_eq!(step(&mut b, now, BESIDE), []);
            now += 1;
        }
        for _ in 0..CFG.runner_rest_ticks {
            assert!(step(&mut b, now, RED).is_empty());
            now += 1;
        }
    }

    #[test]
    fn a_pack_led_onto_it_is_rolled_up_too() {
        let mut b = start(1);
        let packs = [("on".to_string(), stand((28, 19))), ("off".to_string(), stand((28, 16)))];
        let me = [Near { player: "p", pos: stand(RED), free: true }];
        let did: Vec<_> = (0..CFG.runner_tastes_ticks + CFG.runner_ripple_ticks + 2).flat_map(|now| b.step(now, &CFG, &me, &packs, &[], &|_, _| true)).collect();
        assert!(did.iter().any(|m| matches!(m, Mishap::PackRolled(id, _) if id == "on")), "{did:?}");
        assert!(!did.iter().any(|m| matches!(m, Mishap::PackRolled(id, _) if id == "off")));
    }

    #[test]
    fn perfume_leads_to_the_nearest_thing_in_sight_of_it_and_only_inside_it() {
        let mut b = start(1);
        let far = (b.hazes()[0].at.0 + 1.0, b.hazes()[0].at.1 + 5.0);
        b.step(0, &CFG, &[], &[], &[far], &|_, to| to == far);
        let h = b.hazes()[0];
        assert_eq!(h.toward, Some(far));
        let inside = Position { x: h.at.0 + 1.0, y: h.at.1 };
        let ((dx, dy), pull) = b.led(inside).unwrap();
        assert!((inside.x + dx, inside.y + dy) == far && pull == CFG.haze_pull);
        assert!(b.led(Position { x: h.at.0 + CFG.haze_reach + 0.1, y: h.at.1 }).is_none());
        b.step(1, &CFG, &[], &[], &[far], &|_, _| false);
        assert!(b.hazes()[0].toward.is_none() && b.led(inside).is_none());
    }

    #[test]
    fn a_hero_going_straight_against_it_gets_through() {
        let mut d = DungeonInstance::new(1, def(), 100, 10).roll(7, 12.5);
        d.enter("p");
        let floor = d.banquet().unwrap().floor;
        let mut b = d.banquet.take().unwrap();
        b.step(0, &CFG, &[], &[], &[(43.5, 15.5)], &|_, to| to == (43.5, 15.5));
        let h = b.hazes()[0].at;
        d.banquet = Some(b);
        let from = Position { x: h.0 + 1.0, y: 24.5 };
        d.set_pos("p", floor, from);
        for _ in 0..40 {
            d.try_move("p", -1.0, 0.0, 0.6);
        }
        assert!(d.occupant("p").unwrap().pos.x < h.0 - CFG.haze_reach, "{:?}", d.occupant("p"));
    }

    #[test]
    fn three_guests_get_the_dishes_they_are_painted_with_one_at_a_time() {
        for seed in 0..6 {
            let mut b = start(seed);
            let mut now = 0;
            let mut did = Vec::new();
            for _ in 0..6 {
                let at = b.errands("p")[0];
                did.extend(step(&mut b, now, at));
                now += 1;
            }
            assert_eq!(did, [Mishap::Seated("PLAN".into())], "seed {seed}");
            assert!(b.is_seated());
        }
        let orders: HashSet<Vec<usize>> = (0..20).map(|s| start(s).seats.iter().map(|s| s.wants).collect()).collect();
        assert!(orders.len() > 3, "the same guests every run");
    }

    #[test]
    fn the_wrong_dish_is_sent_back_and_so_is_one_whose_bearer_has_gone() {
        let mut b = start(1);
        let dish = b.dishes[0].home;
        let wrong = b.seats.iter().find(|s| s.wants != 0).unwrap().at;
        step(&mut b, 0, dish);
        assert_eq!(b.carried_by("p"), Some(0));
        assert_eq!(step(&mut b, 1, wrong), [Mishap::Refused("p".into())]);
        assert_eq!(b.carried_by("p"), None);
        step(&mut b, 2, dish);
        assert_eq!(b.carried_by("p"), Some(0));
        b.step(3, &CFG, &[], &[], &[], &|_, _| true);
        assert_eq!(b.dish(&b.dishes[0].id), Some((0, true)));
    }

    #[test]
    fn the_first_chest_opens_the_way_and_each_after_it_wakes_a_pack_here_and_under_the_tenth_floor() {
        let hung = meld_dungeon_content::join(meld_dungeon_content::by_name("underfold").unwrap().clone(), def());
        for def in [def(), &hung] {
            let mut d = DungeonInstance::new(1, def, 100, 10).roll(7, 12.5);
            let floor = d.banquet().unwrap().floor;
            let t = def.laid_table(floor).unwrap();
            let gate = stand((49, 19));
            let up = |d: &DungeonInstance| t.under.iter().filter(|p| !d.is_active(p)).count();
            assert!(!d.walkable(floor, gate) && up(&d) == 0);
            assert!(d.open_chest(&t.chests[1]));
            assert!(d.walkable(floor, gate) && up(&d) == 0 && !d.banquet().unwrap().greedy());
            for (k, chest) in [&t.chests[2], &t.chests[0]].into_iter().enumerate() {
                assert!(d.open_chest(chest));
                assert_eq!(up(&d), k + 1);
            }
            for left in [true, false] {
                assert!(d.banquet_mut().unwrap().leave());
                assert_eq!(d.banquet().unwrap().greedy(), left);
            }
            assert!(!d.banquet_mut().unwrap().leave(), "nothing more is owed");
        }
    }

    #[test]
    fn what_came_out_from_under_the_cloth_does_not_get_up_again() {
        let mut d = DungeonInstance::new(1, def(), 100, 10).roll(7, 12.5);
        let t = def().laid_table(d.banquet().unwrap().floor).unwrap();
        d.open_chest(&t.chests[0]);
        d.open_chest(&t.chests[1]);
        d.activate(&t.under[0]);
        d.fell(&t.under[0], 0);
        assert_eq!(d.respawn(u64::MAX, 0, 0.0), 0);
    }
}

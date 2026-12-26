//! Playing beside somebody (`AX-8`): the orders an agent leaves standing, and the pilot
//! that carries them out while it thinks. A turn times out in 15 seconds and the floor never
//! waits, so an agent that had to be asked for every step would mostly stand still.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;

use serde_json::{json, Value};

use crate::session::{Ent, Link, State, Steer};
use crate::Policy;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Duty {
    /// Nothing moves unless a tool moves it.
    #[default]
    Off,
    Hold,
    /// Stay with a player and join their fights. `None` is whoever leads the group.
    Follow(Option<String>),
    Explore,
}

#[derive(Debug, Clone, Default)]
pub struct Orders {
    pub duty: Duty,
    /// Play the heroes' turns on this policy. `None` leaves every turn to the agent.
    pub fight: Option<Policy>,
}

impl Orders {
    pub fn describe(&self) -> String {
        let duty = match &self.duty {
            Duty::Off => "stand by".to_string(),
            Duty::Hold => "hold here".to_string(),
            Duty::Follow(None) => "follow the group".to_string(),
            Duty::Follow(Some(who)) => format!("follow {who}"),
            Duty::Explore => "explore the floor".to_string(),
        };
        format!("{duty}; {}", if self.fight.is_some() { "fight on your own" } else { "wait for orders in a fight" })
    }
}

#[derive(Debug, Clone)]
pub struct Member {
    pub id: String,
    pub name: String,
    pub ready: bool,
    pub watching: bool,
    /// `town`, `run` or `offline`.
    pub place: String,
}

#[derive(Debug, Clone, Default)]
pub struct Lobby {
    pub code: String,
    pub host: String,
    pub members: Vec<Member>,
}

impl Lobby {
    pub fn read(p: &Value) -> Lobby {
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        Lobby {
            code: text(&p["code"]),
            host: text(&p["host_player_id"]),
            members: p["members"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|m| Member {
                    id: text(&m["player_id"]),
                    name: text(&m["username"]),
                    ready: m["ready"].as_bool().unwrap_or(false),
                    watching: m["watching"].as_bool().unwrap_or(false),
                    place: text(&m["place"]),
                })
                .collect(),
        }
    }

    pub fn describe(&self) -> String {
        let who: Vec<String> = self
            .members
            .iter()
            .map(|m| {
                let doing = match m.place.as_str() {
                    "offline" => "offline",
                    "run" => "on a run",
                    _ if m.watching => "watching",
                    _ if m.ready => "ready",
                    _ => "not ready",
                };
                format!("{} ({doing})", m.name)
            })
            .collect();
        format!("lobby {}: {}", self.code, who.join(", "))
    }

    /// Who to stay with: the host if they play, else the first other player.
    fn leader(&self, me: &str) -> Option<&Member> {
        let mut others = self.members.iter().filter(|m| m.id != me && !m.watching);
        others.clone().find(|m| m.id == self.host).or_else(|| others.next())
    }

    /// The group asks everybody to ready up afresh for each run, and an agent that is home
    /// always is.
    pub fn waits_for(&self, me: &str) -> bool {
        self.members.iter().any(|m| m.id == me && !m.ready && !m.watching && m.place == "town")
    }

    pub fn first_duty(&self, me: &str) -> Duty {
        if self.leader(me).is_some() { Duty::Follow(None) } else { Duty::Explore }
    }
}

type Cell = (i64, i64);

#[derive(Debug, Clone, PartialEq)]
enum Step {
    Stop,
    Walk(f64, f64),
    Say(&'static str, Value),
}

const BESIDE: f64 = 2.0;
/// How much further back each agent after the first stops, so they never share a spot.
const FILE: f64 = 1.3;
/// Inside the server's `[ai] join_radius`.
const JOIN_REACH: f64 = 7.0;
const CHEST_REACH: f64 = 1.2;

fn cell(x: f64, y: f64) -> Cell {
    (x.floor() as i64, y.floor() as i64)
}

fn steps_to(from: Cell, open: impl Fn(Cell) -> bool, wanted: impl Fn(Cell) -> bool) -> Option<Vec<Cell>> {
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
        let (x, y) = at;
        for next in [(x + 1, y), (x, y + 1), (x - 1, y), (x, y - 1)] {
            if !came.contains_key(&next) && (open(next) || wanted(next)) {
                came.insert(next, at);
                queue.push_back(next);
            }
        }
    }
    None
}

struct Floor {
    n: i64,
    seen: HashSet<Cell>,
    shut: HashSet<Cell>,
    traps: HashSet<Cell>,
}

impl Floor {
    fn of(st: &State) -> Option<Floor> {
        let n = st.floor?;
        let on = |set: &HashSet<(i64, i64, i64)>| -> HashSet<Cell> {
            set.iter().filter(|c| c.0 == n).map(|c| (c.1, c.2)).collect()
        };
        let mut shut = on(&st.walls);
        let mut traps = HashSet::new();
        for e in &st.entities {
            // A way out ends the run and the stair up goes back, so both are walked round.
            if e.state.starts_with("obstacle:") || e.state == "portal" || is_way_back(st, e) {
                shut.insert(cell(e.x, e.y));
            } else if e.state.starts_with("trap:") {
                traps.insert(cell(e.x, e.y));
            }
        }
        Some(Floor { n, seen: on(&st.explored), shut, traps })
    }

    /// The next spot on the way to the nearest wanted cell, round any known trap if it can be.
    fn toward(&self, from: (f64, f64), wanted: impl Fn(Cell) -> bool + Copy) -> Option<(f64, f64)> {
        let at = cell(from.0, from.1);
        let open = |c: Cell| self.seen.contains(&c) && !self.shut.contains(&c);
        let steps = steps_to(at, |c| open(c) && !self.traps.contains(&c), wanted).or_else(|| steps_to(at, open, wanted))?;
        Some((steps[0].0 as f64 + 0.5, steps[0].1 as f64 + 0.5))
    }

    fn toward_dark(&self, from: (f64, f64)) -> Option<(f64, f64)> {
        let edge = |(x, y): Cell| {
            let c = (x, y);
            self.seen.contains(&c)
                && !self.shut.contains(&c)
                && [(x + 1, y), (x, y + 1), (x - 1, y), (x, y - 1)].iter().any(|n| !self.seen.contains(n))
        };
        self.toward(from, edge)
    }
}

/// A stair keeps its name on both floors it joins (`dstair-<floor>-<name>`), so one already
/// seen a floor up leads back there.
fn is_way_back(st: &State, e: &Ent) -> bool {
    let mut parts = e.id.splitn(3, '-').skip(1);
    let (Some(floor), Some(name)) = (parts.next().and_then(|n| n.parse::<i64>().ok()), parts.next()) else {
        return false;
    };
    e.state == "stair" && st.stairs.contains(&format!("dstair-{}-{name}", floor - 1))
}

fn walk(to: Option<(f64, f64)>) -> Step {
    to.map_or(Step::Stop, |(x, y)| Step::Walk(x, y))
}

fn follow(st: &State, who: Option<&str>) -> Step {
    let leader = match who {
        Some(name) => st.lobby.members.iter().find(|m| m.name.eq_ignore_ascii_case(name) || m.id == name),
        None => st.lobby.leader(&st.player_id),
    };
    let Some(leader) = leader else { return Step::Stop };
    let floor = Floor::of(st);
    if let Some(e) = st.ent(&leader.id) {
        let away = e.dist_to(st.pos);
        if e.state == "in_battle" && away <= JOIN_REACH {
            return Step::Say("run.join_battle", json!({}));
        }
        let ahead = st.lobby.members.iter().filter(|m| m.id != leader.id && !m.watching).take_while(|m| m.id != st.player_id).count();
        if away <= BESIDE + ahead as f64 * FILE {
            return Step::Stop;
        }
        let goal = cell(e.x, e.y);
        let round = floor.and_then(|f| f.toward(st.pos, |c| c == goal));
        return walk(round.or(Some((e.x, e.y))));
    }
    // Gone from a floor means gone down the stair they were last seen beside.
    let (Some(f), Some(&(n, x, y))) = (floor, st.last_seen.get(&leader.id)) else { return Step::Stop };
    if n != f.n {
        return Step::Stop;
    }
    let stair = st.entities.iter().filter(|e| e.state == "stair").min_by(|a, b| a.dist_to((x, y)).total_cmp(&b.dist_to((x, y))));
    let goal = stair.map_or(cell(x, y), |e| cell(e.x, e.y));
    walk(f.toward(st.pos, |c| c == goal))
}

fn explore(st: &State) -> Step {
    let Some(f) = Floor::of(st) else { return Step::Stop };
    let cells = |want: &dyn Fn(&Ent) -> bool| -> HashSet<Cell> {
        st.entities.iter().filter(|e| want(e)).map(|e| cell(e.x, e.y)).collect()
    };
    let shut_chest = |e: &Ent| e.state.starts_with("chest:") && e.state.split(':').nth(2) == Some("0");
    if let Some(chest) = st.entities.iter().find(|e| shut_chest(e) && e.dist_to(st.pos) <= CHEST_REACH) {
        if !st.tried_chests.contains(&chest.id) {
            return Step::Say("run.open_chest", json!({ "entity_id": chest.id }));
        }
    }
    let chests = cells(&|e| shut_chest(e) && !st.tried_chests.contains(&e.id));
    if let Some(at) = f.toward(st.pos, |c| chests.contains(&c)) {
        return Step::Walk(at.0, at.1);
    }
    let stairs = cells(&|e| e.state == "stair" && !is_way_back(st, e));
    let foes = cells(&|e| e.is_mob());
    let open = st.floor_goal["way_on_open"].as_bool().unwrap_or(true);
    let next = if open {
        f.toward(st.pos, |c| stairs.contains(&c)).or_else(|| f.toward_dark(st.pos)).or_else(|| f.toward(st.pos, |c| foes.contains(&c)))
    } else {
        f.toward(st.pos, |c| foes.contains(&c)).or_else(|| f.toward_dark(st.pos))
    };
    walk(next)
}

fn next_step(st: &State) -> Step {
    match &st.orders.duty {
        Duty::Off | Duty::Hold => Step::Stop,
        Duty::Follow(who) => follow(st, who.as_deref()),
        Duty::Explore => explore(st),
    }
}

/// The step being taken off a door, and the floor and cell it leaves.
type SteppingOff = ((i64, Cell), (f64, f64));

/// The next step, never turning round halfway off a door. A party arrives standing on one
/// and it opens behind them, and what we know of our own position runs behind the server's:
/// a change of mind on the doorstep walks back through.
fn sure_step(st: &State, off: &mut Option<SteppingOff>) -> Step {
    let step = next_step(st);
    let at = cell(st.pos.0, st.pos.1);
    let door = Floor::of(st).filter(|f| f.shut.contains(&at)).map(|f| (f.n, at));
    let (Some(door), Step::Walk(x, y)) = (door, &step) else {
        *off = None;
        return step;
    };
    match *off {
        Some((from, (x, y))) if from == door => Step::Walk(x, y),
        _ => {
            *off = Some((door, (*x, *y)));
            step
        }
    }
}

#[cfg(test)]
pub fn plan(st: &State) -> String {
    let near: Vec<String> = st
        .entities
        .iter()
        .filter(|e| e.dist_to(st.pos) < 2.5 && !e.state.starts_with("obstacle:dungeon_wall"))
        .map(|e| format!("{} {} ({:.1}, {:.1})", e.id, e.state, e.x, e.y))
        .collect();
    let known: Vec<String> = st
        .entities
        .iter()
        .filter(|e| !e.state.starts_with("obstacle:dungeon_wall"))
        .map(|e| format!("{} {} ({:.0}, {:.0})", e.id, e.state, e.x.floor(), e.y.floor()))
        .collect();
    let mut map = String::new();
    if let Some(f) = Floor::of(st) {
        let me = cell(st.pos.0, st.pos.1);
        let (w, h) = f.seen.iter().fold((0, 0), |m, c| (m.0.max(c.0), m.1.max(c.1)));
        for y in 0..=h {
            for x in 0..=w {
                let c = (x, y);
                map.push(match () {
                    _ if c == me => '@',
                    _ if f.shut.contains(&c) => '#',
                    _ if f.traps.contains(&c) => '^',
                    _ if f.seen.contains(&c) => '.',
                    _ => ' ',
                });
            }
            map.push('\n');
        }
    }
    format!("wants {:?}; near {near:?}\nsees {known:?}\ngoal {}\n{map}", next_step(st), st.floor_goal)
}

pub async fn pilot(link: Link) {
    let mut asked = tokio::time::Instant::now();
    let mut off = None;
    loop {
        tokio::time::sleep(Duration::from_millis(120)).await;
        if link.is_driven() {
            continue;
        }
        let (fight, step) = {
            let st = link.state.lock().await;
            if !st.run_active || st.orders.duty == Duty::Off && st.orders.fight.is_none() {
                continue;
            }
            if st.in_battle() {
                (st.orders.fight, None)
            } else {
                (None, Some(sure_step(&st, &mut off)))
            }
        };
        match step {
            None => {
                if let Some(policy) = fight {
                    let soon = tokio::time::Instant::now() + Duration::from_millis(500);
                    crate::play_out_battle(&link, policy, soon, true).await;
                }
            }
            Some(Step::Stop) => link.steer(Steer::Stop),
            Some(Step::Walk(x, y)) => link.steer(Steer::At(x, y)),
            Some(Step::Say(what, payload)) => {
                link.steer(Steer::Stop);
                if asked.elapsed() >= Duration::from_millis(700) {
                    asked = tokio::time::Instant::now();
                    if let Some(id) = payload["entity_id"].as_str() {
                        link.state.lock().await.tried_chests.insert(id.to_string());
                    }
                    link.send(json!({ "type": what, "payload": payload }));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ent(id: &str, state: &str, x: i64, y: i64) -> Ent {
        Ent {
            id: id.to_string(),
            state: state.to_string(),
            x: x as f64 + 0.5,
            y: y as f64 + 0.5,
            level: 0,
            encounter_class: "standard".to_string(),
            elevation: 0,
            hp: 0,
            max_hp: 0,
            player: None,
        }
    }

    /// A 9x5 room, all of it seen, with a wall down the middle open only along the bottom.
    fn room(duty: Duty) -> State {
        let mut st = State { player_id: "me".to_string(), pos: (1.5, 1.5), floor: Some(2), ..Default::default() };
        for (x, y) in (0..9).flat_map(|x| (0..5).map(move |y| (x, y))) {
            st.explored.insert((2, x, y));
            if x == 0 || y == 0 || x == 8 || y == 4 || (x == 4 && y != 3) {
                st.walls.insert((2, x, y));
            }
        }
        let member = |id: &str| Member { id: id.to_string(), name: id.to_uppercase(), ready: true, watching: false, place: "town".to_string() };
        st.lobby = Lobby { code: "AB12".to_string(), host: "you".to_string(), members: vec![member("you"), member("me")] };
        st.orders.duty = duty;
        st
    }

    fn carry_out(st: &mut State) -> Step {
        for _ in 0..40 {
            match next_step(st) {
                Step::Walk(x, y) if (x, y) != st.pos => {
                    assert!(!st.walls.contains(&(2, x as i64, y as i64)), "walked into a wall at {x},{y}");
                    st.pos = (x, y);
                }
                other => return other,
            }
        }
        panic!("never got there, stuck at {:?}", st.pos);
    }

    #[test]
    fn it_goes_round_the_wall_to_whoever_it_follows() {
        let mut st = room(Duty::Follow(None));
        st.entities.push(ent("you", "active", 7, 1));
        assert_eq!(carry_out(&mut st), Step::Stop);
        assert!(st.ent("you").unwrap().dist_to(st.pos) <= BESIDE, "stopped at {:?}", st.pos);
    }

    #[test]
    fn two_followers_do_not_stop_on_one_spot() {
        let mut stops = Vec::new();
        for me in ["me", "too"] {
            let mut st = room(Duty::Follow(None));
            st.lobby.members.push(Member { id: "too".to_string(), name: "TOO".to_string(), ready: true, watching: false, place: "town".to_string() });
            st.player_id = me.to_string();
            st.entities.push(ent("you", "active", 7, 1));
            assert_eq!(carry_out(&mut st), Step::Stop);
            stops.push(st.pos);
        }
        assert_ne!(stops[0], stops[1]);
    }

    #[test]
    fn it_joins_the_fight_its_leader_is_in() {
        let mut st = room(Duty::Follow(Some("YOU".to_string())));
        st.entities.push(ent("you", "in_battle", 3, 1));
        assert_eq!(next_step(&st), Step::Say("run.join_battle", json!({})));
    }

    #[test]
    fn it_takes_the_stair_its_leader_took() {
        let mut st = room(Duty::Follow(None));
        st.last_seen.insert("you".to_string(), (2, 6.5, 1.5));
        st.entities.push(ent("dstair-2-S1", "stair", 7, 1));
        let _ = carry_out_to(&mut st, (7.5, 1.5));
    }

    fn carry_out_to(st: &mut State, goal: (f64, f64)) -> usize {
        for n in 0..40 {
            if st.pos == goal {
                return n;
            }
            let Step::Walk(x, y) = next_step(st) else { panic!("gave up at {:?}", st.pos) };
            st.pos = (x, y);
        }
        panic!("never reached {goal:?}, stuck at {:?}", st.pos);
    }

    #[test]
    fn exploring_clears_the_floor_before_it_leaves() {
        let mut st = room(Duty::Explore);
        st.entities.push(ent("dstair-2-S1", "stair", 2, 1));
        st.entities.push(ent("wolf", "mob:wolf:hostile", 7, 1));
        st.floor_goal = json!({ "way_on_open": false });
        carry_out_to(&mut st, (7.5, 1.5));
        st.floor_goal = json!({ "way_on_open": true });
        carry_out_to(&mut st, (2.5, 1.5));
    }

    #[test]
    fn exploring_never_goes_back_up_the_stair_it_came_down() {
        let mut st = room(Duty::Explore);
        st.stairs.insert("dstair-1-stair-1".to_string());
        st.entities.push(ent("dstair-2-stair-1", "stair", 2, 1));
        st.entities.push(ent("dstair-2-stair-2", "stair", 7, 1));
        carry_out_to(&mut st, (7.5, 1.5));
    }

    #[test]
    fn exploring_never_takes_the_way_out_and_looks_into_the_dark() {
        let mut st = room(Duty::Explore);
        st.entities.push(ent("dexit-2-0", "portal", 2, 1));
        for x in 6..9 {
            for y in 0..5 {
                st.explored.remove(&(2, x, y));
                st.walls.remove(&(2, x, y));
            }
        }
        carry_out_to(&mut st, (5.5, 3.5));
    }

    #[test]
    fn it_does_not_turn_back_through_the_door_it_arrived_on() {
        let mut st = room(Duty::Explore);
        st.pos = (2.5, 2.5);
        st.entities.push(ent("dexit-2-0", "portal", 2, 2));
        st.entities.push(ent("wolf", "mob:wolf:hostile", 1, 2));
        st.floor_goal = json!({ "way_on_open": false });
        let mut off = None;
        let first = sure_step(&st, &mut off);
        assert_eq!(first, Step::Walk(1.5, 2.5));
        st.entities[1] = ent("wolf", "mob:wolf:hostile", 3, 2);
        assert_ne!(next_step(&st), first, "the plan has to change for this to prove anything");
        assert_eq!(sure_step(&st, &mut off), first);
        st.pos = (1.5, 2.5);
        let Step::Walk(x, y) = sure_step(&st, &mut off) else { panic!("stood still") };
        assert_ne!((x, y), (2.5, 2.5), "went back through the door");
    }

    #[test]
    fn it_opens_a_chest_once() {
        let mut st = room(Duty::Explore);
        st.entities.push(ent("dchest-a", "chest:1:0", 2, 1));
        assert_eq!(next_step(&st), Step::Say("run.open_chest", json!({ "entity_id": "dchest-a" })));
        st.tried_chests.insert("dchest-a".to_string());
        assert!(!matches!(next_step(&st), Step::Say(..)));
    }

    #[test]
    fn alone_it_explores_and_in_company_it_follows() {
        let mut lobby = room(Duty::Off).lobby;
        assert_eq!(lobby.first_duty("me"), Duty::Follow(None));
        lobby.members[0].watching = true;
        assert_eq!(lobby.first_duty("me"), Duty::Explore);

        assert!(!lobby.waits_for("me"));
        lobby.members[1].ready = false;
        assert!(lobby.waits_for("me"));
        lobby.members[1].place = "run".to_string();
        assert!(!lobby.waits_for("me"), "it readied up in the middle of a run");
    }
}

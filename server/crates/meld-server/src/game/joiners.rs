//! DG-107: when a party slot opens in the middle of a dive, somebody can walk up and take it
//! there and then. Who, and for which slot, is `meld_proto::unlocks::JOINERS`. A floor can also
//! stage it (DG-126, `meld_dungeon_content::Meeting`): then it is the meeting that opens the slot.

use std::collections::VecDeque;

use meld_dungeon_content::Meeting;
use meld_proto::unlocks::{self, UnlockDef, JOINERS};

use super::*;

/// How many cells off they start, and how fast they come against a player's own walk.
const FROM_CELLS: usize = 8;
const PACE: f64 = 0.5;
const SAYS_MS: u64 = 2_600;
/// The id a floor's lone fighter is sent under. They are nobody's avatar.
pub(super) const BRAWLER: &str = "meet-brawler";

/// Who a floor's meeting is with, unless the party already has one, and what they say. Whoever
/// comes instead says the same, so the line can be about the scene and never about the class.
fn scene(meeting: Meeting) -> (CharacterClass, &'static str) {
    match meeting {
        Meeting::Fight => (CharacterClass::Resonant, "Hold on, I'm coming! Nobody wins this one alone."),
        Meeting::Trap => (CharacterClass::Shifter, "Stop! One more step and that goes off. There. It's safe now."),
        Meeting::Elite => (CharacterClass::Hunter, "About time! It just won't go down. Hit it with me!"),
    }
}

/// The places in a party that nobody has filled yet, and what the account calls whoever does.
#[derive(Default)]
pub(super) struct Seats {
    open: Vec<&'static str>,
    names: Vec<String>,
    rows: Vec<bool>,
}

impl Seats {
    /// None are known to be open until the account's unlocks are.
    pub(super) fn of(owned: Option<&[String]>, names: &[String], rows: Option<&[bool]>) -> Self {
        let shut = |j: &unlocks::Joiner| owned.is_some_and(|o| !o.iter().any(|k| k == j.slot));
        Seats {
            open: JOINERS.iter().filter(|j| shut(j)).map(|j| j.slot).collect(),
            names: names.to_vec(),
            rows: rows.unwrap_or_default().to_vec(),
        }
    }
}

/// Somebody on their way to a party that is still busy with the fight that earned them.
pub(super) struct Company {
    class: CharacterClass,
    says: &'static str,
    opens: &'static str,
    name: String,
    back_row: bool,
}

/// Who is fighting a floor's elite by themselves, and where they stand.
pub(super) struct Brawl {
    pub(super) pack: String,
    pub(super) at: Position,
    pub(super) class: CharacterClass,
    pub(super) name: String,
}

impl GameState {
    /// Somebody comes for each slot in `newly` that this run has a place for. The cards that say
    /// so are held back until they are here.
    pub(super) fn bring_company(&mut self, player_id: &str, newly: &mut Vec<&'static UnlockDef>) {
        let Some(w) = self.world_of_mut(player_id) else { return };
        let mut held = Vec::new();
        newly.retain(|u| {
            let coming = w.fill_seat(player_id, u.key);
            if coming {
                held.push(*u);
            }
            !coming
        });
        if held.is_empty() {
            return;
        }
        newly.retain(|u| {
            let theirs = JOINERS.iter().any(|j| u.kind == unlocks::UnlockKind::Class(j.class));
            if theirs {
                held.push(*u);
            }
            !theirs
        });
        if let Some(s) = self.sessions.get_mut(player_id) {
            s.held_cards.extend(held);
        }
    }

    /// The account has the seat somebody took, and their class: nobody joins as a class it
    /// cannot field.
    pub(super) fn keep_their_seat(&mut self, player_id: &str, opens: &str, class: CharacterClass) {
        let Some(s) = self.sessions.get_mut(player_id) else { return };
        let Some(owned) = s.unlocks.as_mut() else { return };
        let new: Vec<&'static UnlockDef> = [unlocks::unlock(opens), unlocks::unlock_for_class(class)]
            .into_iter()
            .flatten()
            .filter(|u| !owned.iter().any(|k| k == u.key))
            .collect();
        if new.is_empty() {
            return;
        }
        let keys: Vec<String> = new.iter().map(|u| u.key.to_string()).collect();
        owned.extend(keys.iter().cloned());
        owned.sort();
        s.held_cards.extend(new);
        let _ = self.db_writes.send(DbWrite::Unlocks(player_id.to_string(), keys));
    }

    /// Show the cards held back for somebody who has now joined, or who had nobody left to
    /// join because the run ended first.
    pub(super) fn show_held_cards(&mut self, player_id: &str, joined: Option<(&str, CharacterClass)>) {
        let Some(s) = self.sessions.get_mut(player_id) else { return };
        let held = std::mem::take(&mut s.held_cards);
        if held.is_empty() {
            return;
        }
        let owned = s.unlocks.clone().unwrap_or_default();
        let mut msg = unlock_inventory(&owned, &held, true, s.deepest_ever);
        if let Some((name, class)) = joined {
            let class = unlocks::unlock_for_class(class).map_or("hero", |u| u.name);
            for u in msg.unlocks.iter_mut().filter(|u| u.slot.is_some()) {
                u.banner = format!("{name} the {class} has joined you, on this dive and the next.");
            }
        }
        self.dispatch(vec![out_msg(player_id, &msg)]);
    }

    /// The account's side of somebody joining: they are in the party it takes down next.
    pub(super) fn keep_company(&mut self, player_id: &str, slot: usize, name: &str, back_row: bool) {
        let Some(party) = self.world_of(player_id).and_then(|w| w.party_classes.get(player_id).cloned()) else { return };
        self.pending_gear_load.push(player_id.to_string());
        if self.sessions.get(player_id).is_some_and(|s| s.replaying.is_some()) {
            return;
        }
        if let Some(s) = self.sessions.get_mut(player_id) {
            let names = s.hero_names.get_or_insert_with(Vec::new);
            while names.len() <= slot {
                names.push(generated_hero_name(player_id, names.len()));
            }
            names[slot] = name.to_string();
            let rows = s.hero_rows.get_or_insert_with(Vec::new);
            if rows.len() <= slot {
                rows.resize(slot + 1, false);
            }
            rows[slot] = back_row;
            s.party_comp = Some(party.clone());
        }
        if let Some(lobby) = self.player_lobby.get(player_id).and_then(|c| self.lobbies.get_mut(c)) {
            if let Some(m) = lobby.members.iter_mut().find(|m| m.player_id == player_id) {
                m.party = party;
            }
        }
    }

    /// The party that waited in town while the garden was played again is the account's once more.
    pub(super) fn end_the_replay(&mut self, player_id: &str) {
        let Some(s) = self.sessions.get_mut(player_id) else { return };
        let Some(party) = s.replaying.take() else { return };
        s.character_class = party.first().copied().unwrap_or(s.character_class);
        s.party_comp = Some(party);
    }
}

impl WorldActor {
    /// Save a change to the account's heroes or what they wear. Nothing is saved for a party
    /// playing the first delve again: those are not the account's heroes (DG-181).
    pub(super) fn write_for(&self, pid: &str, write: DbWrite) {
        if !self.replays.contains(pid) {
            let _ = self.db_writes.send(write);
        }
    }

    fn party_and_company(&self, pid: &str) -> Vec<CharacterClass> {
        let mut party = self.party_classes.get(pid).cloned().unwrap_or_default();
        party.extend(self.company.get(pid).into_iter().flatten().map(|c| c.class));
        party
    }

    /// The next to join `pid`: a `first`, or somebody the party is without, for the lowest seat
    /// that is still empty.
    fn next_to_join(&mut self, pid: &str, first: CharacterClass, says: Option<&'static str>) -> Option<Company> {
        if self.run.run_mut(pid).is_none_or(|r| r.result.is_some()) {
            return None;
        }
        let party = self.party_and_company(pid);
        let n = party.len();
        if n == 0 || n >= self.balance.battle.party_size_per_player.max(1) {
            return None;
        }
        let seats = self.seats.get_mut(pid)?;
        let makes = |slot: &str| JOINERS.iter().position(|j| j.slot == slot).map_or(0, |i| i + 2);
        seats.open.retain(|slot| makes(slot) > n);
        let opens = (!seats.open.is_empty()).then(|| seats.open.remove(0))?;
        let joiner = unlocks::who_comes(first, &party);
        Some(Company {
            class: joiner.class,
            says: says.unwrap_or(joiner.says),
            opens,
            name: seats.names.get(n).cloned().unwrap_or_else(|| generated_hero_name(pid, n)),
            back_row: seats.rows.get(n).copied().unwrap_or(false),
        })
    }

    /// Whether anybody comes for `slot`, which has just opened. A meeting further down brings
    /// them if there is one for it, and otherwise they set off now.
    pub(super) fn fill_seat(&mut self, pid: &str, slot: &str) -> bool {
        let Some(nth) = self.seats.get(pid).and_then(|s| s.open.iter().position(|k| *k == slot)) else { return false };
        let Some(joiner) = JOINERS.iter().find(|j| j.slot == slot) else { return false };
        if self.meetings_ahead(pid) > nth {
            return true;
        }
        let Some(who) = self.next_to_join(pid, joiner.class, None) else { return false };
        self.company.entry(pid.to_string()).or_default().push(who);
        true
    }

    fn meeting_on(&self, pid: &str, key: u64, floor: usize) -> Option<Meeting> {
        let meet = self.dungeons.get(&key)?.def().grids.get(floor)?.meet?;
        (!self.met.contains(&(pid.to_string(), key, floor))).then_some(meet)
    }

    fn meetings_ahead(&self, pid: &str) -> usize {
        let Some((key, floor)) = self.dungeon_of(pid) else { return 0 };
        let floors = self.dungeons.get(&key).map_or(0, |d| d.def().grids.len());
        (floor..floors).filter(|f| self.meeting_on(pid, key, *f).is_some()).count()
    }

    /// Whether `pid` has a place for somebody who has not come yet.
    fn short_handed(&self, pid: &str) -> bool {
        self.seats.get(pid).is_some_and(|s| !s.open.is_empty())
            && self.party_and_company(pid).len() < self.balance.battle.party_size_per_player.max(1)
    }

    /// What `pid` sees of the floor's elite while somebody is fighting it alone.
    pub(super) fn fighting_the_elite(&self, pid: &str, key: u64, floor: usize) -> Option<Brawl> {
        if self.meeting_on(pid, key, floor)? != Meeting::Elite || !self.short_handed(pid) {
            return None;
        }
        let d = self.dungeons.get(&key)?;
        let pack = d.elite_pack(floor)?;
        let pos = d.pack(pack)?.pos;
        // On the side the view is from first, where none of the pack is in front of them.
        let round = (0..8).map(|i| (0.6 + f64::from(i) * 0.25) * std::f64::consts::PI);
        let at = round.map(|a| Position::new(pos.x + a.cos() * 1.7, pos.y + a.sin() * 1.7)).find(|p| d.walkable(floor, *p))?;
        let party = self.party_and_company(pid);
        let class = unlocks::who_comes(scene(Meeting::Elite).0, &party).class;
        let name = self.seats.get(pid).and_then(|s| s.names.get(party.len()).cloned());
        let name = name.unwrap_or_else(|| generated_hero_name(pid, party.len()));
        Some(Brawl { pack: pack.clone(), at, class, name })
    }

    /// Play each floor's meeting for whoever is on it. One that never came about is made up for
    /// once the way on opens, so nobody goes down without them.
    pub(super) fn step_meetings(&mut self) -> Vec<WorldEffect> {
        let mut due: Vec<(String, u64, usize, Meeting)> = self
            .seats
            .keys()
            .filter(|pid| self.short_handed(pid))
            .filter_map(|pid| {
                let (key, floor) = self.dungeon_of(pid)?;
                Some((pid.clone(), key, floor, self.meeting_on(pid, key, floor)?))
            })
            .collect();
        due.sort_by(|a, b| a.0.cmp(&b.0));
        let mut effects = Vec::new();
        for (pid, key, floor, meeting) in due {
            let (first, says) = scene(meeting);
            let now = self.tick_count;
            let w = &self.balance.worldgen;
            let (reach, left) = (w.delve_meet_trap_tiles, w.delve_meet_elite_left);
            let Some(d) = self.dungeons.get_mut(&key) else { continue };
            if let Some(elite) = (meeting == Meeting::Elite).then(|| d.elite_pack(floor).cloned()).flatten() {
                d.pin_pack(&elite, now + 5);
                if d.pack_left(&elite) >= 1.0 {
                    d.hurt_pack(&elite, |_| left, None);
                }
            }
            if self.battle_of_player(&pid).is_some() {
                if self.needs_help(&pid, meeting) {
                    self.met.insert((pid.clone(), key, floor));
                    effects.extend(self.run_in(&pid, first, says));
                }
                continue;
            }
            if self.reading_results.contains(&pid) || self.is_reading(&pid) {
                continue;
            }
            let Some(d) = self.dungeons.get_mut(&key) else { continue };
            let Some(at) = d.occupant(&pid).map(|o| o.pos) else { continue };
            let trap = (meeting == Meeting::Trap).then(|| d.trap_ahead(floor, at, reach)).flatten();
            let over = d.def().floor_goals(floor).gates() && d.way_on_open(&pid, floor);
            if let Some(trap) = &trap {
                d.make_safe(trap);
            } else if !over {
                continue;
            }
            self.met.insert((pid.clone(), key, floor));
            if let Some(who) = self.next_to_join(&pid, first, trap.map(|_| says)) {
                self.company.entry(pid).or_default().push(who);
            }
        }
        effects
    }

    /// Whether the fight `pid` is in is the one this meeting waits for, and has got that far.
    fn needs_help(&self, pid: &str, meeting: Meeting) -> bool {
        let Some(slot) = self.battles.iter().find(|b| b.player_combatants.contains_key(pid)) else { return false };
        let Some(db) = &slot.dungeon else { return false };
        match meeting {
            Meeting::Trap => false,
            Meeting::Elite => self.dungeons.get(&db.key).is_some_and(|d| db.cleared.iter().any(|id| d.has_elite(id))),
            Meeting::Fight => {
                let below = |c: &meld_proto::common::Combatant, share: f64| f64::from(c.hp) < f64::from(c.max_hp) * share;
                let (heroes, foes) = slot.battle.wire_combatants();
                let w = &self.balance.worldgen;
                db.boss.is_some()
                    && (heroes.iter().any(|c| below(c, w.delve_meet_fight_hurt)) || foes.iter().all(|c| below(c, w.delve_meet_fight_worn)))
            }
        }
    }

    /// Somebody joins `pid` in the middle of the fight they are in.
    fn run_in(&mut self, pid: &str, first: CharacterClass, says: &'static str) -> Option<WorldEffect> {
        let battle_id = self.battle_of_player(pid)?.battle_id.clone();
        let who = self.next_to_join(pid, first, Some(says))?;
        let slot = self.take_seat(pid, &who)?;
        let classes = self.party_classes.get(pid)?.clone();
        let rows: Vec<Option<bool>> = self.hero_rows.get(pid)?.iter().map(|r| Some(*r)).collect();
        let looted = self.run.runs.iter().find(|r| r.player_id == pid).map(|r| r.looted_gear.clone()).unwrap_or_default();
        let cid = new_id();
        // Built as the whole party, because a hero's level is read off its place in it.
        let party: Vec<meld_run::PartyMember> = classes
            .iter()
            .enumerate()
            .map(|(i, class)| {
                let vault = self.gear_bonuses.get(pid).and_then(|v| v.get(i)).cloned().unwrap_or_default();
                let edge = self.edges.get(pid).and_then(|v| v.get(i));
                let bonus = effective_gear_bonus(vault, &looted, i as i32, edge, *class);
                (pid.to_string(), cid.clone(), *class, bonus)
            })
            .collect();
        let fighter = meld_run::party_fighters(&party, &self.run, &self.balance, &rows).into_iter().nth(slot)?;
        let full = fighter.hp;
        if let Some(hp) = self.hero_hp.get_mut(pid).and_then(|h| h.get_mut(slot)) {
            *hp = full;
        }
        let instance = self.run.instance_id.clone();
        let b = self.battle_by_id_mut(&battle_id)?;
        b.battle.join(vec![fighter]);
        b.battle.name_hero(&cid, &who.name);
        b.combatant_player.insert(cid.clone(), pid.to_string());
        b.player_combatants.entry(pid.to_string()).or_default().push(cid.clone());
        if let Some(o) = b.opened.get_mut(pid) {
            (o.hp, o.heroes) = (o.hp + full, o.heroes + 1);
        }
        let (mut allies, _) = b.battle.wire_combatants();
        dress_heroes(&b.player_combatants.clone(), &self.hero_names, &self.looks, &mut allies);
        allies.retain(|c| c.combatant_id == cid);
        let joined = wb::PartyJoined {
            battle_id: battle_id.clone(),
            joining_instance_id: instance,
            joining_allies: allies,
            grown_enemies: Vec::new(),
        };
        let audience = self.battle_by_id(&battle_id).map(|s| self.audience_of(s)).unwrap_or_default();
        let tell = broadcast(audience.iter().map(String::as_str), &joined);
        Some(self.has_joined(pid, slot, who, Vec::new(), tell))
    }

    /// Seat whoever is on their way to a party that has finished its fight and read about it.
    pub(super) fn seat_company(&mut self) -> Vec<WorldEffect> {
        let ready: Vec<String> = self
            .company
            .keys()
            .filter(|pid| self.battle_of_player(pid).is_none() && !self.reading_results.contains(*pid))
            .cloned()
            .collect();
        let mut effects = Vec::new();
        for pid in ready {
            for c in self.company.remove(&pid).unwrap_or_default() {
                effects.extend(self.walk_up(&pid, c));
            }
        }
        effects
    }

    /// Everything kept for each hero of a party, for one more of them. The place they took.
    fn take_seat(&mut self, pid: &str, who: &Company) -> Option<usize> {
        let class = who.class;
        let slot = self.party_classes.get(pid)?.len();
        let run = self.run.runs.iter_mut().find(|r| r.player_id == pid && r.result.is_none())?;
        let hps = self.hero_hp.get(pid).cloned().unwrap_or_default();
        let standing = (0..slot).filter(|s| hps.get(*s).is_none_or(|hp| *hp > 0));
        let level = standing.map(|s| run.hero_level(s)).max().unwrap_or(run.start_level);
        run.seat_hero(slot, level);

        let full = meld_run::max_hp_at_level(class, level, &self.balance);
        // Each of these is filled in as it is first needed, so any of them can be short.
        fn seat_in<T: Clone>(all: &mut HashMap<String, Vec<T>>, pid: &str, slot: usize, blank: T, theirs: T) {
            let v = all.entry(pid.to_string()).or_default();
            v.resize(slot, blank);
            v.push(theirs);
        }
        self.party_classes.entry(pid.to_string()).or_default().push(class);
        seat_in(&mut self.hero_hp, pid, slot, full, full);
        seat_in(&mut self.hero_rows, pid, slot, false, who.back_row);
        seat_in(&mut self.hero_names, pid, slot, String::new(), who.name.clone());
        seat_in(&mut self.hero_afflictions, pid, slot, Vec::new(), Vec::new());
        // What the Vault has set aside for this seat is already in here.
        let gear = self.gear_bonuses.entry(pid.to_string()).or_default();
        if gear.len() <= slot {
            gear.resize(slot + 1, GearBonus::default());
        }
        self.write_for(pid, DbWrite::HeroClass(pid.to_string(), slot as i16, meld_run::class_key(class).to_string()));
        Some(slot)
    }

    fn walk_up(&mut self, pid: &str, who: Company) -> Option<WorldEffect> {
        let slot = self.take_seat(pid, &who)?;
        let path = self.way_up_to(pid);
        let until = now_ms() + self.walk_ms(&path) + SAYS_MS + self.balance.world.battle_reentry_grace_ms;
        // Nothing starts a fight while they come, or on top of the card that follows.
        let held = self.battle_immune_until.entry(pid.to_string()).or_insert(until);
        *held = until.max(*held);
        Some(self.has_joined(pid, slot, who, path, Vec::new()))
    }

    fn walk_ms(&self, path: &[Position]) -> u64 {
        let far: f64 = path.windows(2).map(|w| w[0].distance_to(&w[1])).sum();
        let speed = (self.balance.world.avatar_speed_tiles_per_sec * PACE).max(0.1);
        (far / speed * 1000.0).round() as u64
    }

    fn has_joined(&self, pid: &str, slot: usize, who: Company, path: Vec<Position>, mut tell: Vec<Outgoing>) -> WorldEffect {
        let joins = wr::HeroJoins {
            slot: slot as i32,
            class_key: meld_run::class_key(who.class).to_string(),
            name: who.name.clone(),
            says: who.says.to_string(),
            walk_ms: self.walk_ms(&path),
            path,
            says_ms: SAYS_MS,
        };
        tell.extend([out_msg(pid, &joins), self.tell_party(pid), out_msg(pid, &self.perks_for(pid))]);
        WorldEffect::HeroJoined {
            player_id: pid.to_string(),
            slot,
            class: who.class,
            name: who.name,
            back_row: who.back_row,
            opens: who.opens,
            tell,
        }
    }

    /// The way somebody comes up to `pid`, ending beside them: over ground they could walk.
    fn way_up_to(&self, pid: &str) -> Vec<Position> {
        if let Some((key, floor)) = self.dungeon_of(pid) {
            let Some(d) = self.dungeons.get(&key) else { return Vec::new() };
            let Some(at) = d.occupant(pid).map(|o| o.pos) else { return Vec::new() };
            let packs: Vec<Position> = d.packs().filter(|(_, p)| p.floor == floor).map(|(_, p)| p.pos).collect();
            return way_up_a_passage(at, |p| d.walkable(floor, p), &packs);
        }
        let Some(at) = self.arena.avatar(pid).map(|a| a.position) else { return Vec::new() };
        let ring = |r: f64| (0..16).map(move |i| (f64::from(i) * std::f64::consts::TAU / 16.0, r));
        let off = |(turn, r): (f64, f64)| Position::new(at.x + turn.cos() * r, at.y + turn.sin() * r);
        (2..=FROM_CELLS)
            .rev()
            .flat_map(|r| ring(r as f64))
            .find(|from| self.arena.walks_straight(off(*from), at))
            .map(|from| vec![off(from), off((from.0, 1.0))])
            .unwrap_or_else(|| vec![at])
    }
}

/// The longest way in to `at` that is at most [`FROM_CELLS`] long, from the end of it furthest
/// from any of `packs`.
fn way_up_a_passage(at: Position, open: impl Fn(Position) -> bool, packs: &[Position]) -> Vec<Position> {
    let cell = (at.x.floor() as i64, at.y.floor() as i64);
    let centre = |(x, y): (i64, i64)| Position::new(x as f64 + 0.5, y as f64 + 0.5);
    let mut came: HashMap<(i64, i64), ((i64, i64), usize)> = HashMap::from([(cell, (cell, 0))]);
    let mut queue = VecDeque::from([cell]);
    while let Some(c) = queue.pop_front() {
        let steps = came[&c].1;
        if steps == FROM_CELLS {
            continue;
        }
        for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let n = (c.0 + dx, c.1 + dy);
            if n.0 >= 0 && n.1 >= 0 && !came.contains_key(&n) && open(centre(n)) {
                came.insert(n, (c, steps + 1));
                queue.push_back(n);
            }
        }
    }
    let lonely = |c: &(i64, i64)| packs.iter().map(|p| p.distance_to(&centre(*c))).fold(f64::MAX, f64::min);
    let start = came
        .iter()
        .map(|(c, (_, steps))| (*steps, lonely(c), *c))
        .max_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)))
        .map_or(cell, |(_, _, c)| c);
    let mut way = Vec::new();
    let mut c = start;
    while c != cell {
        way.push(centre(c));
        c = came[&c].0;
    }
    if way.is_empty() {
        way.push(at);
    }
    way
}

#[cfg(test)]
mod tests {
    use super::super::sharding_tests::router;
    use super::*;
    use meld_proto::unlocks::Milestone;

    const TWENTY: Milestone = Milestone::HeroesReached { heroes: 1, level: 20 };

    fn sent(rx: &mut mpsc::Receiver<String>) -> Vec<(String, serde_json::Value)> {
        std::iter::from_fn(|| rx.try_recv().ok())
            .map(|t| serde_json::from_str::<serde_json::Value>(&t).unwrap())
            .map(|v| (v["type"].as_str().unwrap().to_string(), v["payload"].clone()))
            .collect()
    }

    /// Two heroes out in a world, one of them at level 20 and the other a level behind.
    async fn out_with_two() -> (GameState, Vec<mpsc::Receiver<String>>) {
        let (mut g, mut rx, _) = router(1).await;
        let s = g.sessions.get_mut("p0").unwrap();
        s.unlocks = Some(["class_explorer", "class_hunter", "party_slot_2"].map(String::from).to_vec());
        s.party_comp = Some(vec![CharacterClass::Explorer, CharacterClass::Hunter]);
        g.dive_as(vec!["p0".into()], "p0", false, Some(7));
        let r = g.world_of_mut("p0").unwrap().run.run_mut("p0").unwrap();
        (r.hero_levels, r.hero_xp) = (vec![20, 19], vec![5, 3]);
        sent(&mut rx[0]);
        (g, rx)
    }

    fn arrive(g: &mut GameState) {
        let effects = g.world_of_mut("p0").unwrap().seat_company();
        g.apply_world_effects(effects);
    }

    #[tokio::test]
    async fn a_shifter_joins_the_dive_that_reached_level_twenty_and_every_dive_after() {
        let (mut g, mut rx) = out_with_two().await;
        g.world_of_mut("p0").unwrap().reading_results.insert("p0".into());
        g.grant_milestone("p0", TWENTY);
        let owned = g.sessions["p0"].unlocks.clone().unwrap();
        for key in ["party_slot_3", "class_shifter"] {
            assert!(owned.iter().any(|k| k == key), "{key}: {owned:?}");
        }
        arrive(&mut g);
        assert_eq!(g.world_of("p0").unwrap().party_classes["p0"].len(), 2, "not over the results");
        let cards = |all: &[(String, serde_json::Value)]| {
            all.iter().filter(|(t, p)| t == wr::Unlocked::TYPE && p["banner"] == true).count()
        };
        assert_eq!(cards(&sent(&mut rx[0])), 0, "the cards wait for whoever is coming");

        g.world_of_mut("p0").unwrap().reading_results.clear();
        arrive(&mut g);
        let w = g.world_of("p0").unwrap();
        let classes = [CharacterClass::Explorer, CharacterClass::Hunter, CharacterClass::Shifter];
        assert_eq!(w.party_classes["p0"], classes);
        assert_eq!(w.hero_hp["p0"].len(), 3);
        assert_eq!(w.hero_hp["p0"][2], meld_run::max_hp_at_level(CharacterClass::Shifter, 20, &w.balance));
        for (what, n) in [("rows", w.hero_rows["p0"].len()), ("names", w.hero_names["p0"].len())] {
            assert_eq!(n, 3, "{what}");
        }
        assert!(!w.hero_names["p0"][2].is_empty() && w.gear_bonuses["p0"].len() >= 3);
        let r = w.run.runs.iter().find(|r| r.player_id == "p0").unwrap();
        assert_eq!((r.hero_levels.as_slice(), r.hero_xp.as_slice(), r.pouches.len()), (&[20, 19, 20][..], &[5, 3, 0][..], 3));
        assert!(w.battle_immune_until["p0"] > now_ms() + SAYS_MS, "left alone while they come");
        assert_eq!(g.sessions["p0"].party_comp.as_deref(), Some(&classes[..]));
        assert_eq!(g.sessions["p0"].hero_names.as_ref().map(Vec::len), Some(3));

        let told = sent(&mut rx[0]);
        let nth = |t: &str| told.iter().position(|(k, _)| k == t).unwrap_or_else(|| panic!("no {t}"));
        let (came, party, card) = (nth(wr::HeroJoins::TYPE), nth(wr::Party::TYPE), nth(wr::Unlocked::TYPE));
        assert!(came < party && party < card);
        assert_eq!((&told[came].1["slot"], &told[came].1["class_key"]), (&2.into(), &"shifter".into()));
        assert_eq!(told[party].1["heroes"].as_array().unwrap().len(), 3);
        assert_eq!(told[card].1["unlocks"].as_array().unwrap().len(), 2, "the slot and the class, once");

        g.grant_milestone("p0", TWENTY);
        arrive(&mut g);
        assert_eq!(g.world_of("p0").unwrap().party_classes["p0"].len(), 3, "never twice");
    }

    #[tokio::test]
    async fn the_garden_played_again_is_the_garden_as_it_was_and_the_party_in_town_is_left_alone() {
        use meld_proto::{delves, enums::CharacterClass::*};
        let (mut g, mut rx, _) = router(1).await;
        let (tx, mut writes) = mpsc::unbounded_channel();
        g.db_writes = tx;
        let party = vec![Psyker, Keeper, Hunter, Explorer];
        let mut owned: Vec<String> = delves::FIRST_DELVE_EARNS.iter().map(|k| k.to_string()).collect();
        owned.extend(unlocks::UNLOCKS.iter().map(|u| u.key.to_string()));
        owned.dedup();
        g.sessions.get_mut("p0").unwrap().unlocks = Some(owned);
        g.sessions.get_mut("p0").unwrap().hero_names = Some(["Ada", "Bo", "Cy", "Di"].map(String::from).to_vec());
        let ask = |replay: bool| RawEnvelope {
            msg_type: wr::EnterMaze::TYPE.into(),
            seq: 1,
            ts: 0,
            payload: serde_json::json!({
                "party": party, "dungeon_mode": true, "delve": delves::FIRST, "replay": replay,
            }),
        };
        let _ = g.handle_enter_maze("p0", ask(true));
        let w = g.world_of_mut("p0").expect("down there");
        assert_eq!(w.party_classes["p0"], [Explorer], "a new player's Explorer, alone");
        assert_ne!(w.hero_names["p0"], ["Ada"], "who is a Psyker, and in town");
        assert_eq!(w.gear_bonuses["p0"], meld_db::starting_bonuses(&["explorer".to_string()]));
        assert!(w.short_handed("p0"));
        let r = w.run.runs.iter().find(|r| r.player_id == "p0").unwrap();
        assert!(r.backpack.iter().any(|i| i.item_kind == "bloom_salve"), "with a new player's salves");
        let who = w.next_to_join("p0", Resonant, None).expect("somebody to meet");
        w.company.entry("p0".into()).or_default().push(who);
        arrive(&mut g);
        assert_eq!(g.world_of("p0").unwrap().party_classes["p0"], [Explorer, Resonant]);
        let s = &g.sessions["p0"];
        assert_eq!(s.hero_names.as_ref().unwrap(), &["Ada", "Bo", "Cy", "Di"]);
        sent(&mut rx[0]);

        g.release_from_run("p0");
        let s = &g.sessions["p0"];
        assert_eq!((s.party_comp.as_ref(), s.replaying.is_none(), s.character_class), (Some(&party), true, Psyker));
        let touched = std::iter::from_fn(|| writes.try_recv().ok()).any(|m| matches!(m, DbWrite::HeroClass(..)));
        assert!(!touched, "the account's heroes changed class");

        let _ = g.handle_enter_maze("p0", ask(false));
        assert_eq!(g.world_of("p0").unwrap().party_classes["p0"], party, "only when asked");
    }

    #[tokio::test]
    async fn they_come_at_the_level_of_the_best_hero_still_standing() {
        let (mut g, _rx) = out_with_two().await;
        g.world_of_mut("p0").unwrap().hero_hp.insert("p0".into(), vec![0, 40]);
        g.grant_milestone("p0", TWENTY);
        arrive(&mut g);
        let w = g.world_of("p0").unwrap();
        assert_eq!(w.run.runs[0].hero_levels, [20, 19, 19]);
        assert_eq!(w.hero_hp["p0"][..2], [0, 40], "nobody else is changed");
    }

    #[tokio::test]
    async fn nobody_joins_a_full_party_and_the_last_place_brings_a_healer() {
        let (mut g, mut rx) = out_with_two().await;
        g.world_of_mut("p0").unwrap().party_classes.insert("p0".into(), vec![CharacterClass::Explorer; 4]);
        g.grant_milestone("p0", TWENTY);
        arrive(&mut g);
        assert_eq!(g.world_of("p0").unwrap().party_classes["p0"].len(), 4);
        let told = sent(&mut rx[0]);
        assert!(told.iter().any(|(t, p)| t == wr::Unlocked::TYPE && p["banner"] == true), "told at once");

        g.world_of_mut("p0").unwrap().party_classes.insert("p0".into(), vec![CharacterClass::Explorer; 3]);
        g.grant_milestone("p0", Milestone::HeroesReached { heroes: 1, level: 30 });
        arrive(&mut g);
        assert_eq!(g.world_of("p0").unwrap().party_classes["p0"][3..], [CharacterClass::Resonant]);
        let owned = g.sessions["p0"].unlocks.as_ref().unwrap();
        assert_eq!(unlocks::party_slots(owned), 4);
        assert!(owned.iter().any(|k| k == "class_resonant"), "and they can be picked again: {owned:?}");
    }

    /// A new account's one hero in the Sunken Garden, on grid `floor` and at `level`.
    async fn alone_in_the_garden(floor: usize, level: i32) -> (GameState, Vec<mpsc::Receiver<String>>, u64) {
        let (mut g, mut rx, _) = router(1).await;
        let s = g.sessions.get_mut("p0").unwrap();
        s.unlocks = Some(vec!["class_explorer".into()]);
        s.party_comp = Some(vec![CharacterClass::Explorer]);
        g.dive_as(vec!["p0".into()], "p0", false, Some(7));
        let w = g.world_of_mut("p0").unwrap();
        w.start_in_delve(&["p0".to_string()], "sunken_garden");
        let (key, _) = w.dungeon_of("p0").unwrap();
        w.run.run_mut("p0").unwrap().hero_levels = vec![level];
        let hp = meld_run::max_hp_at_level(CharacterClass::Explorer, level, &w.balance);
        w.hero_hp.insert("p0".into(), vec![hp]);
        let at = w.dungeons[&key].def().placements.iter().find(|p| p.floor == floor && p.dir.is_some()).cloned().unwrap();
        stand(w, key, floor, meld_dungeon_run::cell_center(at.x, at.y));
        sent(&mut rx[0]);
        (g, rx, key)
    }

    fn stand(w: &mut WorldActor, key: u64, floor: usize, at: Position) {
        w.dungeons.get_mut(&key).unwrap().set_pos("p0", floor, at);
        w.location.insert("p0".into(), Location::InDungeon { key, floor });
    }

    fn meet(g: &mut GameState) -> usize {
        let w = g.world_of_mut("p0").unwrap();
        let mut effects = w.step_meetings();
        effects.extend(w.seat_company());
        let n = effects.len();
        g.apply_world_effects(effects);
        n
    }

    fn fight(g: &mut GameState, key: u64, floor: usize, id: &str, boss: bool) {
        let w = g.world_of_mut("p0").unwrap();
        let d = &w.dungeons[&key];
        let (biome, eff_dist) = (d.def().floor_biome(floor).to_string(), d.effective_distance(floor));
        let at = d.def().placements_of(id).next().map(|p| meld_dungeon_run::cell_center(p.x, p.y)).unwrap();
        if boss {
            assert!(w.meet_boss("p0", key, floor, at).is_some());
            return;
        }
        let Some(meld_dungeon_content::ObjectKind::Spawn { count, .. }) = d.def().objects.get(id) else { panic!("{id}") };
        let count = *count;
        let opening = meld_battle::Opening::Rolled;
        let f = DungeonFight { cleared_id: id, boss_kind: None, count, biome: &biome, eff_dist, floor, opening };
        w.start_dungeon_battle("p0", key, f);
    }

    #[tokio::test]
    async fn a_resonant_runs_into_the_boss_fight_once_it_goes_badly() {
        let (mut g, mut rx, key) = alone_in_the_garden(2, 10).await;
        g.grant_milestone("p0", Milestone::HeroesReached { heroes: 1, level: 10 });
        assert_eq!(meet(&mut g), 0, "the seat is open and waits for the fight");
        assert!(!sent(&mut rx[0]).iter().any(|(t, p)| t == wr::Unlocked::TYPE && p["banner"] == true), "and so does its card");
        let boss = g.world_of("p0").unwrap().dungeons[&key].def().bosses_on(2).next().unwrap().clone();
        fight(&mut g, key, 2, &boss, true);
        assert_eq!(meet(&mut g), 0, "nobody is hurt yet");
        let w = g.world_of_mut("p0").unwrap();
        let mut b = (*w.balance).clone();
        b.worldgen.delve_meet_fight_hurt = 1.1;
        w.balance = Arc::new(b);
        sent(&mut rx[0]);
        assert_eq!(meet(&mut g), 1);

        let w = g.world_of("p0").unwrap();
        assert_eq!(w.party_classes["p0"], [CharacterClass::Explorer, CharacterClass::Resonant]);
        let slot = &w.battles[0];
        let cids = slot.player_combatants["p0"].clone();
        assert_eq!(cids.len(), 2);
        assert_eq!(slot.combatant_player[&cids[1]], "p0", "their orders are this player's to give");
        let heroes = slot.battle.wire_combatants().0;
        let them = heroes.iter().find(|c| c.combatant_id == cids[1]).expect("in the fight");
        assert_eq!((them.level, them.hp), (10, them.max_hp));
        assert_eq!(w.hero_hp["p0"].len(), 2);
        let told = sent(&mut rx[0]);
        let nth = |t: &str| told.iter().position(|(k, _)| k == t).unwrap_or_else(|| panic!("no {t}"));
        assert!(nth(wb::PartyJoined::TYPE) < nth(wr::HeroJoins::TYPE), "in the fight before they speak in it");
        assert_eq!(told[nth(wb::PartyJoined::TYPE)].1["joining_allies"].as_array().unwrap().len(), 1);
        assert!(told[nth(wr::HeroJoins::TYPE)].1["path"].as_array().unwrap().is_empty());
        let owned = g.sessions["p0"].unlocks.clone().unwrap();
        assert!(["party_slot_2", "class_resonant"].iter().all(|k| owned.iter().any(|o| o == k)), "{owned:?}");
        assert_eq!(g.sessions["p0"].party_comp.as_ref().map(Vec::len), Some(2), "and on the next dive");
        assert_eq!(meet(&mut g), 0, "once");

        let id = g.world_of("p0").unwrap().battles[0].battle_id.clone();
        g.world_of_mut("p0").unwrap().handle_battle_end(&id, BattleOutcome::Victory);
        assert!(g.world_of("p0").unwrap().hero_hp["p0"].iter().all(|hp| *hp > 0));
    }

    #[tokio::test]
    async fn a_shifter_stops_the_party_short_of_a_trap_and_makes_it_safe() {
        let (mut g, mut rx, key) = alone_in_the_garden(5, 20).await;
        g.sessions.get_mut("p0").unwrap().unlocks.as_mut().unwrap().push("party_slot_2".into());
        let w = g.world_of_mut("p0").unwrap();
        w.seats.get_mut("p0").unwrap().open.retain(|s| *s != "party_slot_2");
        w.party_classes.insert("p0".into(), vec![CharacterClass::Explorer, CharacterClass::Resonant]);
        assert_eq!(meet(&mut g), 0, "no trap near the stair");
        let w = g.world_of_mut("p0").unwrap();
        let d = &w.dungeons[&key];
        let armed = |p: &&meld_dungeon_content::Placement| p.floor == 5 && d.trap_state(&p.id) == Some(meld_dungeon_run::TrapState::Armed);
        let trap = d.def().placements.iter().find(armed).expect("a trap").clone();
        stand(w, key, 5, Position::new(trap.x as f64 + 2.5, trap.y as f64 + 0.5));
        assert_eq!(meet(&mut g), 1);
        let w = g.world_of("p0").unwrap();
        assert_eq!(w.party_classes["p0"][2..], [CharacterClass::Shifter]);
        assert_eq!(w.dungeons[&key].trap_state(&trap.id), Some(meld_dungeon_run::TrapState::Disarmed));
        let told = sent(&mut rx[0]);
        let came = &told.iter().find(|(t, _)| t == wr::HeroJoins::TYPE).unwrap().1;
        assert!(came["says"].as_str().unwrap().starts_with("Stop!") && !came["path"].as_array().unwrap().is_empty());
        let owned = g.sessions["p0"].unlocks.clone().unwrap();
        assert!(["party_slot_3", "class_shifter"].iter().all(|k| owned.iter().any(|o| o == k)), "{owned:?}");
    }

    #[tokio::test]
    async fn a_hunter_is_already_fighting_the_elite_and_joins_whoever_helps() {
        let (mut g, _rx, key) = alone_in_the_garden(4, 10).await;
        assert_eq!(meet(&mut g), 0);
        let w = g.world_of_mut("p0").unwrap();
        let elite = w.dungeons[&key].elite_pack(4).expect("an elite").clone();
        let (left, at) = (w.balance.worldgen.delve_meet_elite_left, w.dungeons[&key].pack(&elite).unwrap().pos);
        assert_eq!(w.dungeons[&key].pack_left(&elite), left, "worn down");
        assert!(w.dungeons[&key].pinned(&elite, w.tick_count + 1), "and kept busy where it is");
        let beside = w.fighting_the_elite("p0", key, 4).expect("somebody").at;
        assert!(beside.distance_to(&at) < 2.0);
        stand(w, key, 4, beside);
        let seen = |w: &WorldActor| w.dungeon_view("p0", key, 4, 0).entities.into_iter().find(|e| e.entity_id == BRAWLER);
        assert_eq!(seen(w).and_then(|e| e.player_class).as_deref(), Some("hunter"));
        let held = w.dungeon_view("p0", key, 4, 0).entities.iter().any(|e| e.avatar_state.as_deref().is_some_and(|s| s.contains(":held")));
        assert!(!held, "nobody's telekinesis is holding it");

        fight(&mut g, key, 4, &elite, false);
        assert_eq!(meet(&mut g), 1);
        let w = g.world_of("p0").unwrap();
        assert_eq!(w.party_classes["p0"][1..], [CharacterClass::Hunter]);
        assert_eq!(w.battles[0].player_combatants["p0"].len(), 2);
        assert!(seen(w).is_none(), "they are in the party now");
    }

    #[tokio::test]
    async fn a_meeting_that_never_came_about_is_made_up_for_at_the_gate() {
        let (mut g, _rx, key) = alone_in_the_garden(5, 20).await;
        assert_eq!(meet(&mut g), 0);
        g.world_of_mut("p0").unwrap().dungeons.get_mut(&key).unwrap().set_party_level("p0", 30);
        assert_eq!(meet(&mut g), 1);
        assert_eq!(g.world_of("p0").unwrap().party_classes["p0"].len(), 2);
        assert_eq!(meet(&mut g), 0);
    }

    #[tokio::test]
    async fn an_account_with_every_place_open_meets_nobody() {
        let (mut g, _rx, key) = alone_in_the_garden(4, 10).await;
        let w = g.world_of_mut("p0").unwrap();
        let owned: Vec<String> = JOINERS.iter().map(|j| j.slot.to_string()).collect();
        w.seats.insert("p0".into(), Seats::of(Some(&owned), &[], None));
        w.dungeons.get_mut(&key).unwrap().set_party_level("p0", 20);
        assert!(w.fighting_the_elite("p0", key, 4).is_none(), "a hero alone by choice stays alone");
        assert_eq!(meet(&mut g), 0);
    }

    #[tokio::test]
    async fn a_run_that_ends_first_still_says_what_was_earned() {
        let (mut g, mut rx) = out_with_two().await;
        g.world_of_mut("p0").unwrap().reading_results.insert("p0".into());
        g.grant_milestone("p0", TWENTY);
        sent(&mut rx[0]);
        g.release_from_run("p0");
        let told = sent(&mut rx[0]);
        let card = told.iter().find(|(t, p)| t == wr::Unlocked::TYPE && p["banner"] == true).expect("the card");
        assert_eq!(card.1["unlocks"].as_array().unwrap().len(), 2);
        assert!(g.sessions["p0"].held_cards.is_empty());
    }

    #[test]
    fn the_way_up_a_passage_is_walkable_and_away_from_the_packs() {
        let open = |p: Position| (0.0..20.0).contains(&p.x) && (3.0..4.0).contains(&p.y);
        let at = Position::new(10.5, 3.5);
        let way = way_up_a_passage(at, open, &[Position::new(4.5, 3.5)]);
        assert_eq!(way.len(), FROM_CELLS);
        assert_eq!((way[0].x, way[FROM_CELLS - 1].x), (18.5, 11.5));
        assert!(way.iter().all(|p| open(*p)) && way.windows(2).all(|w| w[0].distance_to(&w[1]) < 1.01));
        assert_eq!(way_up_a_passage(at, |_| false, &[]).len(), 1, "nowhere to come from");
    }
}

//! DG-107: when a party slot opens in the middle of a dive, somebody can walk up and take it
//! there and then. Who, and for which slot, is `meld_proto::unlocks::JOINERS`.

use std::collections::VecDeque;

use meld_proto::unlocks::{self, Joiner, UnlockDef};

use super::*;

/// How many cells off they start, and how fast they come against a player's own walk.
const FROM_CELLS: usize = 8;
const PACE: f64 = 0.5;
const SAYS_MS: u64 = 2_600;

/// Somebody on their way to a party that is still busy with the fight that earned them.
pub(super) struct Company {
    pub(super) joiner: &'static Joiner,
    pub(super) name: String,
    pub(super) back_row: bool,
}

impl GameState {
    /// What just opened a slot in this run brings somebody, if there is a seat for them. The
    /// cards that say so are held back until they are here.
    pub(super) fn bring_company(&mut self, player_id: &str, newly: &mut Vec<&'static UnlockDef>, owned: &[String]) {
        let cap = self.balance.battle.party_size_per_player.max(1);
        let slots = (unlocks::party_slots(owned) as usize).min(cap);
        let (names, rows) = self
            .sessions
            .get(player_id)
            .map(|s| (s.hero_names.clone().unwrap_or_default(), s.hero_rows.clone().unwrap_or_default()))
            .unwrap_or_default();
        let coming: Vec<&'static Joiner> = newly.iter().filter_map(|u| unlocks::who_joins(u.key)).collect();
        let Some(w) = self.world_of_mut(player_id) else { return };
        if w.run.run_mut(player_id).is_none_or(|r| r.result.is_some()) {
            return;
        }
        let mut held = Vec::new();
        for joiner in coming {
            let waiting = w.company.entry(player_id.to_string()).or_default();
            let slot = w.party_classes.get(player_id).map_or(0, Vec::len) + waiting.len();
            if slot == 0 || slot >= slots {
                continue;
            }
            waiting.push(Company {
                joiner,
                name: names.get(slot).cloned().unwrap_or_else(|| generated_hero_name(player_id, slot)),
                back_row: rows.get(slot).copied().unwrap_or(false),
            });
            newly.retain(|u| {
                let theirs = u.key == joiner.slot || u.kind == unlocks::UnlockKind::Class(joiner.class);
                if theirs {
                    held.push(*u);
                }
                !theirs
            });
        }
        if let Some(s) = self.sessions.get_mut(player_id) {
            s.held_cards.extend(held);
        }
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
        self.pending_gear_load.push(player_id.to_string());
    }
}

impl WorldActor {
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
                effects.extend(self.seat(&pid, c));
            }
        }
        effects
    }

    fn seat(&mut self, pid: &str, who: Company) -> Option<WorldEffect> {
        let class = who.joiner.class;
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
        let _ = self.db_writes.send(DbWrite::HeroClass(pid.to_string(), slot as i16, meld_run::class_key(class).to_string()));

        let path = self.way_up_to(pid);
        let far: f64 = path.windows(2).map(|w| w[0].distance_to(&w[1])).sum();
        let speed = (self.balance.world.avatar_speed_tiles_per_sec * PACE).max(0.1);
        let walk_ms = (far / speed * 1000.0).round() as u64;
        // Nothing starts a fight while they come, or on top of the card that follows.
        let until = now_ms() + walk_ms + SAYS_MS + self.balance.world.battle_reentry_grace_ms;
        let held = self.battle_immune_until.entry(pid.to_string()).or_insert(until);
        *held = until.max(*held);

        let joins = wr::HeroJoins {
            slot: slot as i32,
            class_key: meld_run::class_key(class).to_string(),
            name: who.name.clone(),
            says: who.joiner.says.to_string(),
            path,
            walk_ms,
            says_ms: SAYS_MS,
        };
        let tell = vec![out_msg(pid, &joins), self.tell_party(pid), out_msg(pid, &self.perks_for(pid))];
        Some(WorldEffect::HeroJoined { player_id: pid.to_string(), slot, class, name: who.name, back_row: who.back_row, tell })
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
    async fn nobody_joins_a_full_party_or_for_a_slot_that_brings_nobody() {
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
        assert_eq!(g.world_of("p0").unwrap().party_classes["p0"].len(), 3);
        assert_eq!(unlocks::party_slots(g.sessions["p0"].unlocks.as_ref().unwrap()), 4);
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

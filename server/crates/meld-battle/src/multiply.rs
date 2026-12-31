//! Creatures that become more creatures (DG-169): a slime comes apart when it is hurt enough, a
//! fungus spends turns growing another of itself, and a wolf spends them howling for another. All
//! of them wind up to it, so there is time to do something about it.

use meld_proto::abilities::Grows;
use meld_proto::enums::{CombatantKind, PackRole};
use meld_proto::statuses::{Family, CALLED_TOKEN, HALVED_TOKEN, OFF_TOKEN};
use meld_proto::Id;

use crate::tells::Windup;
use crate::{Battle, Event, Fighter, WireCombatant};

/// How long the wind-up is: `least`, or until `notice` after the next hero's turn comes up if that
/// is longer, so somebody alone has time for a blow too. Never more than `most`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Takes {
    pub least: u64,
    pub notice: u64,
    pub most: u64,
}

/// A slime's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Splits {
    /// The share of its HP it comes apart at.
    pub at: f64,
    pub left: u8,
    pub atk: f64,
    pub crowd: usize,
    pub takes: Takes,
    /// Its max HP before it ever came apart.
    pub whole: i32,
    pub done: u8,
}

/// A fungus's, or a wolf's. HP and attack are shares of its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Buds {
    pub every: u32,
    pub wait: u32,
    pub left: u8,
    pub hp: f64,
    pub atk: f64,
    pub crowd: usize,
    pub takes: Takes,
    pub by: Grows,
}

fn share(n: i32, of: f64) -> i32 {
    ((f64::from(n) * of).round() as i32).max(1)
}

impl Battle {
    /// Nothing here becomes more while this many creatures stand, whatever its own limit.
    pub fn crowd_at_most(&mut self, most: usize) {
        self.crowd = Some(most);
    }

    /// Whether there is room for one more, counting those already on their way.
    fn has_room(&self, crowd: usize) -> bool {
        let most = self.crowd.map_or(crowd, |c| c.min(crowd));
        let foes = self.fighters.iter().filter(|f| f.kind != CombatantKind::Player && f.alive);
        foes.map(|f| 1 + usize::from(f.channel.is_some_and(|w| w.grows.is_some()))).sum::<usize>() < most
    }

    /// Another of `i`, just come out of it.
    fn another(&mut self, i: usize) -> Fighter {
        self.sown += 1;
        let of = &self.fighters[i];
        let mut f = of.clone();
        f.combatant_id = format!("{}-off-{}", of.combatant_id, self.sown);
        f.channel = None;
        f.defending = false;
        if f.pack_role == PackRole::Leader {
            f.pack_role = PackRole::Minion;
        }
        f.statuses.retain(|s| !s.starts_with(OFF_TOKEN));
        f.statuses.push(format!("{OFF_TOKEN}{}", of.combatant_id));
        f
    }

    fn start_growing(&mut self, i: usize, by: Grows, takes: Takes) -> Event {
        let now = self.tick_count;
        let able = |k: &usize| {
            let f = &self.fighters[*k];
            f.kind == CombatantKind::Player && f.alive && f.fade.is_none()
        };
        let able = (0..self.fighters.len()).filter(able);
        let next = able.map(|k| self.ticks_to_turn(k)).min().unwrap_or(0);
        let ticks = (next + takes.notice).min(takes.most).max(takes.least);
        self.fighters[i].channel = Some(Windup::growing(by, now, now + ticks));
        Event::TelegraphStarted {
            combatant_id: self.fighters[i].combatant_id.clone(),
            callout_text: String::new(),
            executes_at_tick: now + ticks,
            target_id: None,
        }
    }

    /// Slimes hurt enough begin to come apart, and whatever has finished winding up becomes two.
    pub(super) fn multiply(&mut self, events: &mut Vec<Event>) {
        for i in 0..self.fighters.len() {
            if self.ended {
                return;
            }
            let f = &self.fighters[i];
            match f.channel {
                Some(w) if w.grows.is_some() && (!f.alive || f.fade.is_some()) => self.fighters[i].channel = None,
                Some(w) if w.grows.is_some() && self.tick_count >= w.lands_at => {
                    let (splits, buds) = (f.splits, f.buds);
                    self.fighters[i].channel = None;
                    if let Some(s) = splits.filter(|s| self.has_room(s.crowd)) {
                        self.split(i, s);
                    } else if let Some(b) = buds.filter(|b| self.has_room(b.crowd)) {
                        self.sprout(i, b);
                    }
                }
                Some(_) => {}
                None => {
                    let Some(s) = f.splits.filter(|s| s.left > 0 && f.alive && f.fade.is_none() && f.hp > 1) else { continue };
                    let hurt = f64::from(f.hp) <= f64::from(f.max_hp) * s.at;
                    if hurt && !f.staggered && self.has_room(s.crowd) {
                        let told = self.start_growing(i, Grows::Split, s.takes);
                        events.push(told);
                    }
                }
            }
        }
    }

    /// Two, each with what the one had left when it came apart, so a blow landed while it strained
    /// is taken off both. Both come out clean of whatever had been put on it.
    fn split(&mut self, i: usize, s: Splits) {
        self.cure(i, Family::All);
        let f = &mut self.fighters[i];
        f.max_hp = f.hp;
        f.atk = share(f.atk, s.atk);
        f.base_atk = share(f.base_atk, s.atk);
        f.splits = Some(Splits { left: s.left - 1, done: s.done + 1, ..s });
        f.statuses.retain(|t| !t.starts_with(HALVED_TOKEN));
        f.statuses.push(format!("{HALVED_TOKEN}{}", s.done + 1));
        let half = self.another(i);
        let mut both = vec![self.fighters[i].to_wire()];
        both.extend(self.join(vec![half]));
        self.multiplied.push((self.fighters[i].combatant_id.clone(), both));
    }

    /// Whether a fungus or a wolf spends this turn on another of itself.
    pub(super) fn bud(&mut self, i: usize, events: &mut Vec<Event>) -> bool {
        let Some(mut b) = self.fighters[i].buds.filter(|b| b.left > 0 && self.fighters[i].fade.is_none()) else { return false };
        if b.wait == 0 && !self.has_room(b.crowd) {
            return false;
        }
        let grows = b.wait == 0;
        b.wait = if grows { b.every.saturating_sub(1) } else { b.wait - 1 };
        self.fighters[i].buds = Some(b);
        if grows {
            self.reset_gauge(i);
            let told = self.start_growing(i, b.by, b.takes);
            events.push(told);
        }
        grows
    }

    fn sprout(&mut self, i: usize, b: Buds) {
        self.fighters[i].buds = Some(Buds { left: b.left - 1, ..b });
        let mut young = self.another(i);
        young.buds = None;
        if b.by == Grows::Howl {
            young.statuses.retain(|s| !s.starts_with(OFF_TOKEN));
            young.statuses.push(format!("{CALLED_TOKEN}{}", self.fighters[i].combatant_id));
        }
        young.pack_role = PackRole::Minion;
        young.max_hp = share(young.max_hp, b.hp);
        young.hp = young.max_hp;
        young.atk = share(young.atk, b.atk);
        young.base_atk = young.atk;
        young.timed_statuses.clear();
        let grown = self.join(vec![young]);
        self.multiplied.push((self.fighters[i].combatant_id.clone(), grown));
    }

    /// Drains what came out of whom for `battle.reinforcements`. A slime's own new size leads its half.
    pub fn take_multiplied(&mut self) -> Vec<(Id, Vec<WireCombatant>)> {
        std::mem::take(&mut self.multiplied)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{balance, monster, player};
    use meld_proto::enums::EncounterClass;

    fn fight(foe: Fighter) -> Battle {
        let mut b = Battle::new("b".into(), EncounterClass::Standard, vec![player("h", 1)], vec![foe], &balance(), 7);
        b.skip_opening();
        b
    }

    const QUICK: Takes = Takes { least: 5, notice: 0, most: 5 };

    fn slime() -> Fighter {
        let mut f = monster("s", 1000, 1);
        f.splits = Some(Splits { at: 0.5, left: 2, atk: 0.5, crowd: 8, takes: QUICK, whole: 1000, done: 0 });
        f
    }

    fn standing(b: &Battle) -> Vec<i32> {
        b.fighters.iter().filter(|f| f.kind != CombatantKind::Player && f.alive).map(|f| f.hp).collect()
    }

    fn all_at(b: &mut Battle, hp: i32) {
        b.fighters.iter_mut().filter(|f| f.kind != CombatantKind::Player).for_each(|f| f.hp = hp);
    }

    fn winding(b: &Battle) -> usize {
        b.fighters.iter().filter(|f| f.channel.is_some_and(|w| w.grows.is_some())).count()
    }

    /// Long enough to begin one wind-up and see it through.
    fn wait(b: &mut Battle) -> Vec<Event> {
        (0..=QUICK.least).flat_map(|_| b.tick()).collect()
    }

    #[test]
    fn a_slime_at_half_its_health_becomes_two_and_each_half_does_it_once_more() {
        let mut b = fight(slime());
        let i = b.idx("s").unwrap();
        all_at(&mut b, 501);
        wait(&mut b);
        assert_eq!(standing(&b), [501], "over half is still one slime");
        all_at(&mut b, 480);
        let hit = b.fighters[i].atk;
        b.tick();
        assert_eq!((standing(&b), winding(&b)), (vec![480], 1), "it strains first");
        wait(&mut b);
        assert_eq!(standing(&b), [480, 480]);
        assert_eq!((b.fighters[i].max_hp, b.fighters[i].atk), (480, share(hit, 0.5)));
        let (of, both) = b.take_multiplied().remove(0);
        assert_eq!((of.as_str(), both.len(), both[0].max_hp), ("s", 2, 480));
        assert!(both[1].statuses.iter().any(|t| t == "off:s"));
        assert!(both.iter().all(|c| !c.statuses.iter().any(|t| t.starts_with("winding"))));
        all_at(&mut b, 200);
        wait(&mut b);
        assert_eq!(standing(&b), [200; 4]);
        all_at(&mut b, 50);
        wait(&mut b);
        assert_eq!(standing(&b), [50; 4], "and that is as far as it goes");
        assert_eq!(b.combatant_health("s"), Some((50, 1000)), "a wound carried out is against the whole slime");
    }

    /// Owner's rule: what is taken off it while it comes apart is taken off both halves.
    #[test]
    fn a_blow_while_it_strains_leaves_two_smaller_halves_and_a_fatal_one_leaves_none() {
        let mut b = fight(slime());
        let i = b.idx("s").unwrap();
        all_at(&mut b, 480);
        b.tick();
        b.fighters[i].hp = 300;
        wait(&mut b);
        assert_eq!(standing(&b), [300, 300]);

        let mut b = fight(slime());
        all_at(&mut b, 480);
        b.tick();
        b.active_actor = b.idx("h");
        b.apply_damage(i, 480);
        wait(&mut b);
        assert!(standing(&b).len() < 2 && b.take_multiplied().is_empty());
    }

    #[test]
    fn a_knock_makes_a_slime_wait_for_a_turn_and_does_not_stop_it_for_good() {
        let mut b = fight(slime());
        let i = b.idx("s").unwrap();
        all_at(&mut b, 480);
        b.tick();
        assert!(b.deny_gauge(i, None));
        wait(&mut b);
        assert_eq!((standing(&b), winding(&b)), (vec![480], 0), "it has not acted yet");
        b.fighters[i].speed_stat = 100;
        for _ in 0..400 {
            b.tick();
            b.deny_gauge(i, None);
        }
        assert!(standing(&b).len() > 1, "knocked over and over, it still comes apart");
    }

    /// Somebody alone would never have a turn in time otherwise.
    #[test]
    fn it_lasts_until_the_next_hero_has_had_a_moment_to_strike() {
        let lasts = |gauge: f64| {
            let mut s = slime();
            s.splits.as_mut().unwrap().takes = Takes { least: 30, notice: 15, most: 70 };
            let mut b = fight(s);
            let h = b.idx("h").unwrap();
            b.fighters[h].gauge = gauge;
            let turn = b.ticks_to_turn(h);
            let told = b.start_growing(b.idx("s").unwrap(), Grows::Split, Takes { least: 30, notice: 15, most: 70 });
            let Event::TelegraphStarted { executes_at_tick, callout_text, .. } = told else { panic!("{told:?}") };
            assert!(callout_text.is_empty(), "it can be seen");
            (executes_at_tick - b.tick_count, turn)
        };
        assert_eq!(lasts(1.0).0, 30);
        let (ticks, turn) = lasts(0.3);
        assert_eq!(ticks, (turn + 15).clamp(30, 70));
        assert_eq!(lasts(0.0).0.max(30), lasts(0.0).0);
    }

    #[test]
    fn a_slime_that_splits_leaves_its_debuffs_behind_and_keeps_what_helps_it() {
        let mut b = fight(slime());
        let i = b.idx("s").unwrap();
        b.fighters[i].hp = 480;
        for s in meld_proto::statuses::AFFLICTIONS.iter().chain(&["hasted"]) {
            b.fighters[i].timed_statuses.push((s.to_string(), 100));
        }
        let s = b.fighters[i].splits.unwrap();
        b.split(i, s);
        assert_eq!(standing(&b), [480, 480]);
        for f in b.fighters.iter().filter(|f| f.kind != CombatantKind::Player) {
            let left: Vec<&str> = f.timed_statuses.iter().map(|(n, _)| n.as_str()).collect();
            assert_eq!(left, ["hasted"], "{}", f.combatant_id);
        }
    }

    #[test]
    fn a_fight_can_have_less_room_than_its_creatures_would_take() {
        let mut b = fight(slime());
        b.crowd_at_most(3);
        all_at(&mut b, 480);
        wait(&mut b);
        all_at(&mut b, 200);
        b.tick();
        assert_eq!(winding(&b), 1, "one more is all there is room for, and it is on its way");
        wait(&mut b);
        assert_eq!(standing(&b), [200; 3]);
    }

    #[test]
    fn a_slime_killed_outright_leaves_no_halves_and_a_crowd_has_no_room() {
        let mut b = fight(slime());
        let i = b.idx("s").unwrap();
        b.fall(i);
        wait(&mut b);
        assert!(standing(&b).is_empty());
        let mut one = slime();
        one.splits.as_mut().unwrap().crowd = 1;
        let mut b = fight(one);
        all_at(&mut b, 300);
        wait(&mut b);
        assert_eq!((standing(&b), winding(&b)), (vec![300], 0));
    }

    fn fungus() -> Fighter {
        let mut f = monster("m", 100, 1);
        f.buds = Some(Buds { every: 3, wait: 1, left: 2, hp: 0.5, atk: 0.5, crowd: 8, takes: QUICK, by: Grows::Spores });
        f
    }

    #[test]
    fn a_fungus_grows_another_on_its_second_turn_and_the_young_grow_nothing() {
        let mut b = fight(fungus());
        let i = b.idx("m").unwrap();
        let mut turn = || {
            let mut events = Vec::new();
            let began = b.bud(i, &mut events);
            assert_eq!(began, !events.is_empty(), "a wind-up nobody is told of");
            b.tick_count += QUICK.least;
            b.multiply(&mut events);
            began
        };
        let grew: Vec<bool> = (0..9).map(|_| turn()).collect();
        assert_eq!(grew, [false, true, false, false, true, false, false, false, false]);
        assert_eq!(standing(&b), [100, 50, 50]);
        assert!(b.fighters.iter().filter(|f| f.combatant_id != "m").all(|f| f.buds.is_none() && f.channel.is_none()));
        assert_eq!(b.take_multiplied().len(), 2);
    }

    #[test]
    fn a_wolf_howls_one_in_from_outside_and_it_does_not_come_out_of_the_wolf() {
        let mut f = fungus();
        f.buds.as_mut().unwrap().by = Grows::Howl;
        let mut b = fight(f);
        let i = b.idx("m").unwrap();
        let mut events = Vec::new();
        assert!(!b.bud(i, &mut events) && b.bud(i, &mut events));
        let howls = b.fighters[i].to_wire().statuses;
        assert_eq!(Grows::read(&howls), Some(Grows::Howl));
        b.tick_count += QUICK.least;
        b.multiply(&mut events);
        let (_, came) = b.take_multiplied().remove(0);
        assert!(came[0].statuses.iter().any(|s| s == "called:m"));
        assert!(!came[0].statuses.iter().any(|s| s.starts_with(OFF_TOKEN)));
    }

    #[test]
    fn a_fungus_knocked_as_it_swells_grows_nothing_and_has_to_wait_again() {
        let mut b = fight(fungus());
        let i = b.idx("m").unwrap();
        let mut events = Vec::new();
        assert!(!b.bud(i, &mut events) && b.bud(i, &mut events));
        assert!(b.deny_gauge(i, None));
        b.tick_count += QUICK.least;
        b.multiply(&mut events);
        assert_eq!(standing(&b), [100]);
        let again: Vec<bool> = (0..3).map(|_| b.bud(i, &mut events)).collect();
        assert_eq!(again, [false, false, true]);
    }
}

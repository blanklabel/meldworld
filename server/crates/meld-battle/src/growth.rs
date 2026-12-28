//! What fights on Nestiph's floor (DG-96): Triplets that grow back unless all of them are down
//! at once, spores that take a fighter's turns until somebody strikes them, and a Sower's pods.

use meld_proto::enums::{CombatantKind, EffectKind, PackRole};
use meld_proto::statuses::{IN_BLOOM, POD_TOKEN, REGROW_TOKEN, SPORED};
use meld_proto::Id;

use crate::{Battle, Event, Fighter, Resolution, ResolvedEffect, WireCombatant};

/// A Triplet's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Regrows {
    pub ticks: u64,
    /// The share of its HP it gets back up with.
    pub to: f64,
    /// When it gets up, and how long that was from its fall.
    pub up_at: Option<(u64, u64)>,
}

/// A Sower's. HP and attack are shares of its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sows {
    pub every: u32,
    pub wait: u32,
    /// Pods and what came out of them, standing at once.
    pub most: usize,
    pub hatch_ticks: u64,
    pub pod_hp: f64,
    pub grub_hp: f64,
    pub grub_atk: f64,
}

/// A pod's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hatches {
    pub at: u64,
    pub of: u64,
    pub sower: usize,
}

/// The heroes a clock on this floor is set for. Fewer than this get longer.
const SET_FOR: usize = 3;

impl Battle {
    /// `ticks`, longer for a party with fewer than three heroes able to act.
    fn unhurried(&self, ticks: u64) -> u64 {
        (ticks as f64 * SET_FOR as f64 / self.able().len().clamp(1, SET_FOR) as f64).round() as u64
    }

    fn stands(&self, i: usize) -> bool {
        self.fighters[i].alive && self.fighters[i].fade.is_none()
    }

    /// Triplets get up and pods hatch.
    pub(super) fn grow_back(&mut self, events: &mut Vec<Event>) {
        for i in 0..self.fighters.len() {
            if self.ended {
                return;
            }
            self.regrow(i, events);
            self.hatch(i, events);
        }
        self.show_growths();
    }

    fn regrow(&mut self, i: usize, events: &mut Vec<Event>) {
        let Some(r) = self.fighters[i].regrows else { return };
        let of = &self.fighters[i];
        let growth: Vec<usize> = (0..self.fighters.len())
            .filter(|&k| {
                let f = &self.fighters[k];
                f.regrows.is_some() && f.front == of.front && f.faction == of.faction
            })
            .collect();
        if !growth.iter().any(|&k| self.stands(k)) {
            growth.into_iter().for_each(|k| self.fighters[k].regrows = None);
            return;
        }
        let f = &self.fighters[i];
        if f.alive || f.hp > 0 {
            return;
        }
        match r.up_at {
            None => {
                let long = self.unhurried(r.ticks);
                self.fighters[i].regrows = Some(Regrows { up_at: Some((self.tick_count + long, long)), ..r });
            }
            Some((at, _)) if self.tick_count >= at => {
                self.fighters[i].regrows = Some(Regrows { up_at: None, ..r });
                let effects = self.raise_fallen(i, r.to);
                events.push(Event::Resolved(self.upkeep_only(i, effects)));
            }
            Some(_) => {}
        }
    }

    fn hatch(&mut self, i: usize, events: &mut Vec<Event>) {
        let Some(h) = self.fighters[i].hatches.filter(|h| self.tick_count >= h.at && self.stands(i)) else { return };
        let Some(s) = self.fighters[h.sower].sows else { return };
        let mut grub = self.brood(h.sower, "rot_grub", s.grub_hp);
        let of = &self.fighters[h.sower];
        grub.atk = ((f64::from(of.atk) * s.grub_atk).round() as i32).max(1);
        grub.base_atk = grub.atk;
        grub.speed_stat = of.speed_stat;
        grub.brood_of = Some(h.sower);
        self.fighters[i].hatches = None;
        let effects = self.fall(i);
        events.push(Event::Resolved(self.upkeep_only(i, effects)));
        let new = self.join(vec![grub]);
        self.grown.extend(new);
    }

    /// Something of `sower`'s, worth nothing to beat.
    fn brood(&mut self, sower: usize, kind: &str, share: f64) -> Fighter {
        self.sown += 1;
        let of = &self.fighters[sower];
        let hp = ((f64::from(of.max_hp) * share).round() as i32).max(1);
        let id = format!("{}-sown-{}", of.combatant_id, self.sown);
        let mut f = Fighter::new(id, CombatantKind::Monster, None, Some(kind.to_string()), of.level, hp, 0, of.def, 0);
        f.faction = of.faction.clone();
        f.front = of.front;
        f.ward = of.ward;
        f.basic_attack_type = of.basic_attack_type;
        f.group_id = Some(self.next_group_id());
        f.pack_role = PackRole::Minion;
        f.statuses.push(meld_proto::trials::SUMMONED_TOKEN.to_string());
        f
    }

    /// Spends the Sower's turn planting, when it is time to.
    pub(super) fn sow(&mut self, i: usize) -> Option<Resolution> {
        let mut s = self.fighters[i].sows.filter(|_| self.fighters[i].fade.is_none())?;
        if s.wait > 0 {
            s.wait -= 1;
            self.fighters[i].sows = Some(s);
            return None;
        }
        let up = (0..self.fighters.len()).filter(|&k| self.fighters[k].brood_of == Some(i) && self.fighters[k].alive).count();
        if up >= s.most {
            return None;
        }
        s.wait = s.every;
        self.fighters[i].sows = Some(s);
        let long = self.unhurried(s.hatch_ticks);
        let mut pod = self.brood(i, "Pod", s.pod_hp);
        pod.hatches = Some(Hatches { at: self.tick_count + long, of: long, sower: i });
        pod.brood_of = Some(i);
        pod.statuses.push(format!("{POD_TOKEN}0"));
        let new = self.join(vec![pod]);
        self.grown.extend(new);
        self.reset_gauge(i);
        Some(Resolution { auto: true, ..self.resolution(i, meld_proto::enums::BattleActionKind::Skill, None, Vec::new()) })
    }

    /// Drains pods and what came out of them for `battle.reinforcements`.
    pub fn take_grown(&mut self) -> Vec<WireCombatant> {
        std::mem::take(&mut self.grown)
    }

    /// Fill `i` with spores: its next turns are lost until somebody strikes it.
    fn breathe_on(&mut self, i: usize) -> Vec<ResolvedEffect> {
        if !self.stands(i) || self.fighters[i].spored > 0 || self.spores_turns == 0 {
            return Vec::new();
        }
        self.fighters[i].spored = self.spores_turns;
        self.show_growths();
        vec![self.mark(i, SPORED)]
    }

    /// One able hero of `player`'s begins this fight with spores in it.
    pub fn breathed_in(&mut self, player: &str) {
        let theirs: Vec<usize> =
            self.able().into_iter().filter(|&i| self.fighters[i].player_id.as_deref() == Some(player)).collect();
        if let Some(i) = self.one_of(&theirs) {
            self.breathe_on(i);
        }
    }

    /// Every creature here begins with spores in it.
    pub fn pack_breathed_in(&mut self) {
        for i in 0..self.fighters.len() {
            if self.fighters[i].kind != CombatantKind::Player {
                self.breathe_on(i);
            }
        }
    }

    /// The Taken's wind-up, landing on `aim`. A guard keeps them out.
    pub(super) fn spread_spores(&mut self, i: usize, aim: Option<usize>, res: &mut Resolution) {
        if !self.fighters[i].spreads || !self.fighters[i].alive {
            return;
        }
        if let Some(t) = aim.filter(|&t| self.there_at(t, self.tick_count) && !self.guarded(t)) {
            res.effects.extend(self.breathe_on(t));
        }
    }

    /// Whether `i`'s turn is lost to spores. A hero nobody could wake coughs them up instead.
    pub(super) fn sways(&mut self, i: usize) -> bool {
        if self.fighters[i].spored == 0 {
            return false;
        }
        let hero = self.fighters[i].kind == CombatantKind::Player;
        if hero && !self.others_can_answer(i) {
            self.fighters[i].spored = 0;
            self.show_growths();
            return false;
        }
        true
    }

    pub(super) fn sway(&mut self, i: usize) -> Resolution {
        self.fighters[i].spored = self.fighters[i].spored.saturating_sub(1);
        self.show_growths();
        self.skipped_turn(i, "swaying")
    }

    /// The friend this plain blow would wake.
    pub(super) fn spores_wake(&self, i: usize, order: &crate::trial::Order) -> Option<usize> {
        let t = self.idx(order.aim(self.fighters[i].focus_max > 0)?)?;
        let friend = t != i && self.fighters[t].kind == self.fighters[i].kind;
        (friend && self.fighters[t].spored > 0).then_some(t)
    }

    /// Fixed, so it can never fell a friend.
    pub(super) fn strike_awake(&mut self, i: usize) -> Vec<ResolvedEffect> {
        let raw = self.scaled_to(i, self.spores_wake);
        self.woken(i);
        let f = &mut self.fighters[i];
        let lost = raw.min(f.hp - 1).max(0);
        f.hp -= lost;
        f.damage_taken += lost;
        vec![ResolvedEffect {
            target_id: f.combatant_id.clone(),
            kind: EffectKind::Damage,
            amount: Some(lost),
            status: None,
            hp_after: f.hp,
            modifier_flag: None,
        }]
    }

    pub(super) fn woken(&mut self, i: usize) {
        if self.fighters[i].spored > 0 {
            self.fighters[i].spored = 0;
            self.show_growths();
        }
    }

    /// Something raised on the floor is still up: Nestiph's pods grow back in `mult` of the time.
    pub fn feed_her(&mut self, mult: f64) {
        self.pods_mult = mult;
        for f in self.fighters.iter_mut().filter(|f| f.boss_kind == "nestiph") {
            if !f.statuses.iter().any(|s| s == IN_BLOOM) {
                f.statuses.push(IN_BLOOM.to_string());
            }
        }
    }

    fn show_growths(&mut self) {
        let now = self.tick_count;
        let share = |at: u64, of: u64| 10 - (at.saturating_sub(now) * 10 / of.max(1)).min(10);
        for f in &mut self.fighters {
            let mut want: Vec<String> = Vec::new();
            if f.spored > 0 {
                want.push(SPORED.to_string());
            }
            if let Some((to, (at, of))) = f.regrows.and_then(|r| Some((r.to, r.up_at?))) {
                want.push(format!("{REGROW_TOKEN}{}", (share(at, of) as f64 * to).round()));
            }
            if let Some(h) = f.hatches {
                want.push(format!("{POD_TOKEN}{}", share(h.at, h.of)));
            }
            let ours = |s: &&String| *s == SPORED || s.starts_with(REGROW_TOKEN) || s.starts_with(POD_TOKEN);
            if !f.statuses.iter().filter(ours).eq(want.iter()) {
                f.statuses.retain(|s| !ours(&s));
                f.statuses.extend(want);
            }
        }
    }
}

/// Who called for `grown`: the first of them's Sower.
pub fn sower_of(grown: &[WireCombatant]) -> Option<Id> {
    grown.first().and_then(|c| c.combatant_id.rsplit_once("-sown-")).map(|(s, _)| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{balance, monster, player};
    use meld_proto::enums::{BattleActionKind, EncounterClass};

    fn fight(heroes: usize, foes: Vec<Fighter>) -> Battle {
        let party = (0..heroes).map(|n| player(&format!("h{n}"), 1)).collect();
        let mut b = Battle::new("b".into(), EncounterClass::Standard, party, foes, &balance(), 7);
        b.skip_opening();
        b
    }

    fn triplet(id: &str) -> Fighter {
        let mut f = monster(id, 1000, 1);
        f.regrows = Some(Regrows { ticks: 20, to: 0.4, up_at: None });
        f
    }

    fn wears(b: &Battle, i: usize, token: &str) -> bool {
        b.fighters[i].to_wire().statuses.iter().any(|s| s.starts_with(token))
    }

    fn ticks(b: &mut Battle, n: u64) -> Vec<Event> {
        (0..n).flat_map(|_| b.tick()).collect()
    }

    fn order(b: &mut Battle, hero: &str, action: BattleActionKind, at: &str, id: &str) -> Result<Vec<Event>, crate::Reject> {
        let i = b.idx(hero).unwrap();
        (b.fighters[i].awaiting, b.fighters[i].gauge) = (true, 1.0);
        b.submit(hero, id.into(), action, Some(vec![at.into()]), None, None)
    }

    #[test]
    fn a_triplet_gets_up_while_another_stands() {
        let mut b = fight(3, vec![triplet("a"), triplet("b"), triplet("c")]);
        let a = b.idx("a").unwrap();
        b.fall(a);
        ticks(&mut b, 10);
        assert!(!b.fighters[a].alive && wears(&b, a, REGROW_TOKEN));
        ticks(&mut b, 12);
        assert_eq!((b.fighters[a].alive, b.fighters[a].hp), (true, 400));
        assert!(!wears(&b, a, REGROW_TOKEN));
        b.fall(a);
        ticks(&mut b, 22);
        assert!(b.fighters[a].alive, "and again");
    }

    #[test]
    fn triplets_all_down_together_stay_down() {
        let mut b = fight(3, vec![triplet("a"), triplet("b"), triplet("c"), monster("other", 900, 1)]);
        for id in ["a", "b", "c"] {
            let i = b.idx(id).unwrap();
            b.fall(i);
            ticks(&mut b, 5);
        }
        ticks(&mut b, 100);
        assert!(["a", "b", "c"].iter().all(|id| !b.fighters[b.idx(id).unwrap()].alive));
    }

    #[test]
    fn a_dying_triplet_does_not_hold_the_others_up() {
        let mut b = fight(3, vec![triplet("a"), triplet("b"), monster("other", 900, 1)]);
        let (a, c) = (b.idx("a").unwrap(), b.idx("b").unwrap());
        b.fall(a);
        b.start_fading(c, 0);
        ticks(&mut b, 200);
        assert!(!b.fighters[a].alive && !b.fighters[c].alive);
    }

    #[test]
    fn a_short_party_has_longer_to_drop_them() {
        let up_after = |heroes| {
            let mut b = fight(heroes, vec![triplet("a"), triplet("b")]);
            let a = b.idx("a").unwrap();
            b.fall(a);
            (0..500).find(|_| {
                b.tick();
                b.fighters[a].alive
            })
        };
        let (one, three) = (up_after(1).unwrap(), up_after(3).unwrap());
        assert!(one >= three * 3 - 3, "{one} against {three}");
    }

    #[test]
    fn a_friends_blow_wakes_a_hero_and_costs_little() {
        let mut b = fight(2, vec![monster("m", 900, 1)]);
        b.breathe_on(0);
        assert!(wears(&b, 0, SPORED));
        assert!(order(&mut b, "h0", BattleActionKind::Attack, "m", "1").is_err());
        let before = b.fighters[0].hp;
        order(&mut b, "h1", BattleActionKind::Attack, "h0", "2").unwrap();
        assert!(!wears(&b, 0, SPORED) && b.fighters[0].hp < before && b.fighters[0].hp > before / 2);
        assert!(order(&mut b, "h0", BattleActionKind::Attack, "m", "3").is_ok());
    }

    #[test]
    fn spores_cost_turns_and_then_let_go() {
        let mut b = fight(2, vec![monster("m", 90_000, 1)]);
        b.fighters[0].speed_stat = 200;
        b.breathe_on(0);
        let mut lost = 0;
        for _ in 0..4000 {
            let swayed = |e: &Event| matches!(e, Event::Resolved(r) if r.actor_id == "h0" && r.effects.iter().any(|x| x.status.as_deref() == Some("swaying")));
            lost += b.tick().iter().filter(|e| swayed(e)).count();
        }
        assert_eq!(lost, balance().cradle.spores_turns as usize);
        assert!(!wears(&b, 0, SPORED));
    }

    #[test]
    fn a_hero_nobody_can_wake_keeps_its_turns() {
        let mut b = fight(1, vec![monster("m", 900, 1)]);
        b.breathe_on(0);
        assert!(order(&mut b, "h0", BattleActionKind::Attack, "m", "1").is_ok());
        let mut b = fight(2, vec![monster("m", 900, 1)]);
        b.breathe_on(0);
        b.breathe_on(1);
        assert!(order(&mut b, "h0", BattleActionKind::Attack, "m", "1").is_ok(), "two of them, and nobody to wake either");
    }

    #[test]
    fn a_creature_full_of_spores_sways_until_it_is_struck() {
        let mut b = fight(1, vec![monster("m", 90_000, 100)]);
        b.pack_breathed_in();
        let m = b.idx("m").unwrap();
        let hp = b.fighters[0].hp;
        ticks(&mut b, 60);
        assert_eq!(b.fighters[0].hp, hp);
        order(&mut b, "h0", BattleActionKind::Attack, "m", "1").unwrap();
        assert!(!wears(&b, m, SPORED));
    }

    #[test]
    fn the_takens_wind_up_leaves_spores_in_who_it_lands_on() {
        let mut b = fight(2, vec![monster("m", 900, 1)]);
        let m = b.idx("m").unwrap();
        b.fighters[m].spreads = true;
        let mut res = b.upkeep_only(m, Vec::new());
        b.spread_spores(m, Some(1), &mut res);
        assert!(wears(&b, 1, SPORED) && !wears(&b, 0, SPORED));
    }

    fn sower() -> Battle {
        let mut s = monster("s", 1000, 60);
        s.sows = Some(Sows { every: 0, wait: 0, most: 2, hatch_ticks: 20, pod_hp: 0.1, grub_hp: 0.3, grub_atk: 0.5 });
        fight(3, vec![s])
    }

    #[test]
    fn a_pod_left_alone_hatches_and_a_cut_one_does_not() {
        let mut b = sower();
        let s = b.idx("s").unwrap();
        assert!(b.sow(s).is_some());
        let pod = b.take_grown().remove(0);
        assert_eq!((pod.hp, sower_of(std::slice::from_ref(&pod)).as_deref()), (100, Some("s")));
        let p = b.idx(&pod.combatant_id).unwrap();
        assert!(wears(&b, p, POD_TOKEN));
        b.fighters[s].speed_stat = 0;
        ticks(&mut b, 22);
        assert!(!b.fighters[p].alive);
        let grub = b.take_grown().remove(0);
        assert_eq!((grub.monster_kind.as_deref(), grub.hp), (Some("rot_grub"), 300));

        assert!(b.sow(s).is_some());
        let cut = b.take_grown().remove(0).combatant_id;
        let c = b.idx(&cut).unwrap();
        b.fall(c);
        ticks(&mut b, 60);
        assert!(b.take_grown().is_empty());
    }

    #[test]
    fn a_sower_stops_at_what_it_can_tend() {
        let mut b = sower();
        let s = b.idx("s").unwrap();
        assert!(b.sow(s).is_some() && b.sow(s).is_some());
        assert!(b.sow(s).is_none());
        let p = b.idx("s-sown-1").unwrap();
        b.fall(p);
        assert!(b.sow(s).is_some());
    }
}

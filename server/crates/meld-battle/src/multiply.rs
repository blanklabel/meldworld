//! Creatures that become more creatures (DG-169): a slime comes apart when it is hurt enough, and
//! a fungus spends turns growing another of itself.

use meld_proto::enums::{BattleActionKind, CombatantKind, PackRole};
use meld_proto::statuses::{Family, HALVED_TOKEN, OFF_TOKEN};
use meld_proto::Id;

use crate::{Battle, Fighter, Resolution, WireCombatant};

/// A slime's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Splits {
    /// The share of its HP it comes apart at.
    pub at: f64,
    pub left: u8,
    pub atk: f64,
    pub crowd: usize,
    /// Its max HP before it ever came apart.
    pub whole: i32,
    pub done: u8,
}

/// A fungus's. HP and attack are shares of its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Buds {
    pub every: u32,
    pub wait: u32,
    pub left: u8,
    pub hp: f64,
    pub atk: f64,
    pub crowd: usize,
}

fn share(n: i32, of: f64) -> i32 {
    ((f64::from(n) * of).round() as i32).max(1)
}

impl Battle {
    /// Nothing here becomes more while this many creatures stand, whatever its own limit.
    pub fn crowd_at_most(&mut self, most: usize) {
        self.crowd = Some(most);
    }

    fn crowded(&self, crowd: usize) -> bool {
        let most = self.crowd.map_or(crowd, |c| c.min(crowd));
        self.fighters.iter().filter(|f| f.kind != CombatantKind::Player && f.alive).count() >= most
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

    /// Every slime hurt enough becomes two, each with what the one had left. Both come out clean
    /// of whatever had been put on it.
    pub(super) fn come_apart(&mut self) {
        for i in 0..self.fighters.len() {
            let f = &self.fighters[i];
            let Some(s) = f.splits.filter(|s| s.left > 0 && f.alive && f.fade.is_none() && f.hp > 1) else { continue };
            if self.ended || f64::from(f.hp) > f64::from(f.max_hp) * s.at || self.crowded(s.crowd) {
                continue;
            }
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
    }

    /// Spends a fungus's turn growing another, when it is time to.
    pub(super) fn bud(&mut self, i: usize) -> Option<Resolution> {
        let mut b = self.fighters[i].buds.filter(|b| b.left > 0 && self.fighters[i].fade.is_none())?;
        if b.wait > 0 {
            b.wait -= 1;
            self.fighters[i].buds = Some(b);
            return None;
        }
        if self.crowded(b.crowd) {
            return None;
        }
        (b.wait, b.left) = (b.every.saturating_sub(1), b.left - 1);
        self.fighters[i].buds = Some(b);
        let mut young = self.another(i);
        young.buds = None;
        young.pack_role = PackRole::Minion;
        young.max_hp = share(young.max_hp, b.hp);
        young.hp = young.max_hp;
        young.atk = share(young.atk, b.atk);
        young.base_atk = young.atk;
        young.timed_statuses.clear();
        let grown = self.join(vec![young]);
        self.multiplied.push((self.fighters[i].combatant_id.clone(), grown));
        self.reset_gauge(i);
        let res = self.resolution(i, BattleActionKind::Skill, None, Vec::new());
        Some(Resolution { auto: true, callout_text: Some("Replicate!".into()), ..res })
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

    fn slime() -> Fighter {
        let mut f = monster("s", 1000, 1);
        f.splits = Some(Splits { at: 0.5, left: 2, atk: 0.5, crowd: 8, whole: 1000, done: 0 });
        f
    }

    fn standing(b: &Battle) -> Vec<i32> {
        b.fighters.iter().filter(|f| f.kind != CombatantKind::Player && f.alive).map(|f| f.hp).collect()
    }

    #[test]
    fn a_slime_at_half_its_health_becomes_two_and_each_half_does_it_once_more() {
        let mut b = fight(slime());
        let i = b.idx("s").unwrap();
        b.fighters[i].hp = 501;
        b.tick();
        assert_eq!(standing(&b), [501], "over half is still one slime");
        b.fighters[i].hp = 480;
        let hit = b.fighters[i].atk;
        b.tick();
        assert_eq!(standing(&b), [480, 480]);
        assert_eq!((b.fighters[i].max_hp, b.fighters[i].atk), (480, share(hit, 0.5)));
        let (of, both) = b.take_multiplied().remove(0);
        assert_eq!((of.as_str(), both.len(), both[0].max_hp), ("s", 2, 480));
        assert!(both[1].statuses.iter().any(|t| t == "off:s"));
        for f in b.fighters.iter_mut().filter(|f| f.kind != CombatantKind::Player) {
            f.hp = 200;
        }
        b.tick();
        assert_eq!(standing(&b), [200; 4]);
        for f in b.fighters.iter_mut().filter(|f| f.kind != CombatantKind::Player) {
            f.hp = 50;
        }
        b.tick();
        assert_eq!(standing(&b), [50; 4], "and that is as far as it goes");
        assert_eq!(b.combatant_health("s"), Some((50, 1000)), "a wound carried out is against the whole slime");
    }

    #[test]
    fn a_slime_that_splits_leaves_its_debuffs_behind_and_keeps_what_helps_it() {
        let mut b = fight(slime());
        let i = b.idx("s").unwrap();
        b.fighters[i].hp = 480;
        for s in meld_proto::statuses::AFFLICTIONS.iter().chain(&["hasted"]) {
            b.fighters[i].timed_statuses.push((s.to_string(), 100));
        }
        b.come_apart();
        assert_eq!(standing(&b), [480, 480]);
        for f in b.fighters.iter().filter(|f| f.kind != CombatantKind::Player) {
            let left: Vec<&str> = f.timed_statuses.iter().map(|(n, _)| n.as_str()).collect();
            assert_eq!(left, ["hasted"], "{}", f.combatant_id);
        }
    }

    #[test]
    fn a_fight_can_have_less_room_than_its_creatures_would_take() {
        let mut b = fight(slime());
        b.crowd_at_most(2);
        let i = b.idx("s").unwrap();
        b.fighters[i].hp = 480;
        b.tick();
        for f in b.fighters.iter_mut().filter(|f| f.kind != CombatantKind::Player) {
            f.hp = 200;
        }
        b.tick();
        assert_eq!(standing(&b), [200, 200]);
    }

    #[test]
    fn a_slime_killed_outright_leaves_no_halves_and_a_crowd_has_no_room() {
        let mut b = fight(slime());
        let i = b.idx("s").unwrap();
        b.fall(i);
        b.tick();
        assert!(standing(&b).is_empty());
        let mut one = slime();
        one.splits.as_mut().unwrap().crowd = 1;
        let mut b = fight(one);
        let i = b.idx("s").unwrap();
        b.fighters[i].hp = 300;
        b.tick();
        assert_eq!(standing(&b), [300]);
    }

    #[test]
    fn a_fungus_grows_another_on_its_second_turn_and_the_young_grow_nothing() {
        let mut f = monster("m", 100, 1);
        f.buds = Some(Buds { every: 3, wait: 1, left: 2, hp: 0.5, atk: 0.5, crowd: 8 });
        let mut b = fight(f);
        let i = b.idx("m").unwrap();
        let grew: Vec<bool> = (0..9).map(|_| b.bud(i).is_some()).collect();
        assert_eq!(grew, [false, true, false, false, true, false, false, false, false]);
        assert_eq!(standing(&b), [100, 50, 50]);
        assert!(b.fighters.iter().filter(|f| f.combatant_id != "m").all(|f| f.buds.is_none()));
        assert_eq!(b.take_multiplied().len(), 2);
    }
}

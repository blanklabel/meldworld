//! The elites whose type does something in the fight and not only to their numbers (DG-206,
//! `docs/behaviors/dungeons.md`): one mends, one burns whoever strikes it by hand, one poisons.

use meld_proto::enums::{BattleActionKind, CombatantKind, DamageType, EffectKind, ModifierFlag};

use crate::{Battle, Resolution};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kindled {
    /// Heals `share` of its health every `[battle] regen_every_ms`, until a critical hit or its
    /// weakness shuts the wound open for `shut` ticks.
    Mends { share: f64, shut: u64, again: u64 },
    /// Costs whoever strikes it by hand `share` of their own health.
    Burns { share: f64 },
    /// Poisons whoever it hits, unless they were guarding.
    Poisons,
}

impl Battle {
    /// A mending one starts again once its wound has closed.
    pub(super) fn mend_again(&mut self, i: usize) {
        let now = self.tick_count;
        let Some(Kindled::Mends { share, again, .. }) = self.fighters[i].kindled else { return };
        let f = &self.fighters[i];
        let drip = if f.alive && f.fade.is_none() && now >= again { self.scaled_to(i, share) } else { 0 };
        let f = &mut self.fighters[i];
        f.innate_regen = drip;
        f.regen = if drip == 0 { 0 } else { f.regen.max(drip) };
    }

    pub(super) fn answer_kindled(&mut self, res: &mut Resolution) {
        let Some(by) = self.idx(&res.actor_id) else { return };
        let mut hit: Vec<(usize, bool)> = Vec::new();
        for e in res.effects.iter().filter(|e| matches!(e.kind, EffectKind::Damage) && e.amount.unwrap_or(0) > 0) {
            let Some(t) = self.idx(&e.target_id).filter(|&t| t != by) else { continue };
            let sore = e.status.as_deref() == Some("crit") || e.modifier_flag == Some(ModifierFlag::Weak);
            match hit.iter_mut().find(|h| h.0 == t) {
                Some(h) => h.1 |= sore,
                None => hit.push((t, sore)),
            }
        }
        let by_hand = matches!(res.action, BattleActionKind::Attack | BattleActionKind::Skill)
            && res.damage_type.is_some_and(DamageType::is_physical)
            && !self.fighters[by].reach;
        for (t, sore) in hit {
            match self.fighters[t].kindled {
                Some(Kindled::Mends { share, shut, .. }) if sore => {
                    self.fighters[t].kindled = Some(Kindled::Mends { share, shut, again: self.tick_count + shut });
                    self.mend_again(t);
                }
                Some(Kindled::Burns { share }) if by_hand && self.fighters[by].alive => {
                    let raw = self.scaled_to(by, share);
                    let mut fx = self.apply_typed_damage(by, raw, DamageType::Fire);
                    // The blow keeps its own look: this fire is not what it was made of.
                    self.last_damage_type = None;
                    fx.iter_mut().filter(|e| matches!(e.kind, EffectKind::Damage)).for_each(|e| e.status = Some("burn".into()));
                    res.effects.extend(fx);
                }
                _ => {}
            }
            let f = &self.fighters[t];
            let open = f.kind == CombatantKind::Player && f.alive && !f.defending && !f.braced;
            if self.fighters[by].kindled == Some(Kindled::Poisons) && open && !f.timed_statuses.iter().any(|(n, _)| n == "poison") {
                // It holds until it is cured, as every poison does, so the length says nothing.
                let fx = self.apply_timed(t, "poison", 1);
                res.effects.push(fx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Fighter;
    use meld_balance::Balance;
    use meld_proto::enums::EncounterClass;

    fn hero(id: &str) -> Fighter {
        let mut f = Fighter::new(id.into(), CombatantKind::Player, Some("p".into()), Some("explorer".into()), 20, 1_000, 40, 0, 1);
        f.class_key = "explorer".into();
        f
    }

    fn fight(kindled: Kindled) -> Battle {
        let mut b = Balance::load_default().unwrap();
        b.battle.open_grace_ms = 0;
        let mut e = Fighter::new("e".into(), CombatantKind::Monster, None, Some("x".into()), 20, 10_000, 50, 0, 1);
        e.faction = "beast".into();
        e.kindled = Some(kindled);
        let mut battle = Battle::new("b".into(), EncounterClass::Standard, vec![hero("h"), hero("i")], vec![e], &b, 7);
        battle.crit_chance_cap = 0.0;
        battle
    }

    fn at(b: &Battle, id: &str) -> usize {
        b.fighters.iter().position(|f| f.combatant_id == id).unwrap()
    }

    fn strike(b: &mut Battle, by: &str, to: &str) {
        let by = at(b, by);
        let res = b.resolve_attack(by, to, None).unwrap();
        b.stamped(res);
    }

    const MENDS: Kindled = Kindled::Mends { share: 0.01, shut: 50, again: 0 };

    #[test]
    fn one_that_mends_goes_on_until_its_weakness_is_found_and_then_starts_again() {
        let mut b = fight(MENDS);
        let e = at(&b, "e");
        let healed = |b: &mut Battle, ticks: u64| {
            b.fighters[e].hp = 5_000;
            for _ in 0..ticks {
                b.fighters.iter_mut().for_each(|f| f.gauge = 0.0);
                b.tick();
            }
            b.fighters[e].hp - 5_000
        };
        let long = 3 * b.regen_every;
        assert_eq!(healed(&mut b, long), 300);
        strike(&mut b, "h", "e");
        assert!(b.fighters[e].regen > 0, "an ordinary blow stopped it");
        let slash = b.fighters[at(&b, "h")].basic_attack_type;
        b.fighters[e].damage_modifiers.insert(slash, 1.5);
        strike(&mut b, "h", "e");
        assert_eq!(b.fighters[e].regen, 0);
        assert_eq!(healed(&mut b, 49), 0);
        assert!(healed(&mut b, long) > 0, "it never started again");
    }

    #[test]
    fn one_that_mends_does_not_mend_itself_back_from_a_fatal_blow() {
        let mut b = fight(MENDS);
        let e = at(&b, "e");
        b.apply_typed_damage(e, 10_001, DamageType::Slash);
        for _ in 0..200 {
            b.fighters.iter_mut().for_each(|f| f.gauge = 0.0);
            b.tick();
            assert!(b.fighters[e].fade.is_some() || !b.fighters[e].alive);
        }
        assert!(!b.fighters[e].alive);
    }

    #[test]
    fn a_burning_one_burns_a_hand_and_not_a_bow_or_a_spell() {
        let hurt = |reach: bool, ty: DamageType| {
            let mut b = fight(Kindled::Burns { share: 0.05 });
            let h = at(&b, "h");
            b.fighters[h].reach = reach;
            b.fighters[h].basic_attack_type = ty;
            strike(&mut b, "h", "e");
            assert_eq!(b.last_damage_type, None);
            1_000 - b.fighters[h].hp
        };
        assert_eq!(hurt(false, DamageType::Slash), 50);
        assert_eq!(hurt(true, DamageType::Pierce), 0);
        assert_eq!(hurt(false, DamageType::Fire), 0);
    }

    #[test]
    fn a_poisonous_one_poisons_whoever_it_hits_unless_they_guard() {
        for guards in [false, true] {
            let mut b = fight(Kindled::Poisons);
            let h = at(&b, "h");
            b.fighters[h].defending = guards;
            strike(&mut b, "e", "h");
            assert!(b.fighters[h].hp < 1_000);
            let sick = |b: &Battle, i: usize| b.fighters[i].timed_statuses.iter().any(|(n, _)| n == "poison");
            assert_eq!(sick(&b, h), !guards);
            assert!(!sick(&b, at(&b, "i")));
        }
    }
}

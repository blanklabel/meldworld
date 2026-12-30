//! DG-180: somebody watches over the party in the garden (Tansy), and a fight it would lose goes
//! on instead. Never against a boss nobody can beat: that one is meant to be lost.
//! See docs/behaviors/dungeons.md.

use meld_proto::enums::{BattleOutcome, CombatantKind};
use meld_proto::statuses::{Family, RESCUED};

use crate::{Battle, Event};

#[derive(Debug, Clone, Copy)]
pub(super) struct Guardian {
    raises_to: f64,
    foes_lose: f64,
}

impl Battle {
    /// Stand the party up at `raises_to` of its health whenever all of it is down, and take
    /// `foes_lose` of theirs from the creatures each time, so no fight can go round for ever.
    pub fn watch_over(&mut self, raises_to: f64, foes_lose: f64) {
        self.guardian = Some(Guardian { raises_to, foes_lose });
    }

    /// The party has lost, unless somebody is watching over it.
    pub(super) fn lose(&mut self, events: &mut Vec<Event>) {
        let kept = self.guardian.filter(|_| !self.fighters.iter().any(|f| f.alive && f.unbeatable));
        let Some(guardian) = kept else {
            self.ended = true;
            events.push(Event::Ended { outcome: BattleOutcome::Defeat });
            return;
        };
        let mut effects = Vec::new();
        for i in 0..self.fighters.len() {
            if self.fighters[i].kind == CombatantKind::Player {
                if effects.is_empty() {
                    effects.push(self.mark(i, RESCUED));
                }
                effects.extend(self.raise_fallen(i, guardian.raises_to));
                effects.extend(self.cure(i, Family::All));
                self.fighters[i].falls = 0;
            } else if self.fighters[i].alive {
                self.interrupt(i);
                let f = &mut self.fighters[i];
                f.gauge = 0.0;
                if f.fade.is_none() {
                    let cost = (f64::from(f.max_hp) * guardian.foes_lose).round() as i32;
                    f.spend(cost.min(f.hp - 1).max(0));
                }
                effects.push(self.mark(i, crate::INTERRUPTED_STATUS));
            }
        }
        let hero = self.fighters.iter().position(|f| f.kind == CombatantKind::Player);
        if let Some(hero) = hero {
            let told = self.upkeep_only(hero, effects);
            events.push(Event::Resolved(told));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use meld_proto::enums::EncounterClass;
    use crate::tests::{balance, monster, player};

    fn fight(unbeatable: bool) -> Battle {
        let b = balance();
        let mut foe = monster("m1", 10_000, 900);
        foe.unbeatable = unbeatable;
        let mut fight = Battle::new("b".into(), EncounterClass::Standard, vec![player("p1", 100), player("p2", 100)], vec![foe], &b, 7);
        fight.watch_over(0.5, 0.25);
        fight
    }

    fn all_down(fight: &mut Battle) -> Vec<Event> {
        fight.fell_where_they_stand(&["p1".into(), "p2".into()]);
        let mut events = Vec::new();
        fight.check_terminal(&mut events);
        events
    }

    #[test]
    fn a_party_that_is_watched_over_gets_up_again_and_it_costs_nothing() {
        let mut fight = fight(false);
        for time in 1..=6 {
            let events = all_down(&mut fight);
            let [Event::Resolved(res)] = events.as_slice() else { panic!("{events:?}") };
            assert!(res.effects.iter().any(|e| e.status.as_deref() == Some(RESCUED)));
            for f in &fight.fighters[..2] {
                assert!(f.alive && f.hp == f.max_hp / 2, "{} of {}", f.hp, f.max_hp);
                assert_eq!(f.falls, 0, "nothing worn is charged for");
            }
            let foe = &fight.fighters[2];
            assert!(foe.alive && foe.gauge == 0.0 && foe.channel.is_none());
            assert_eq!(foe.hp, (10_000 - 2_500 * time).max(1), "it never does the party's work for it");
        }
        assert!(!fight.ended);
    }

    #[test]
    fn a_party_held_still_to_the_last_hero_is_let_go() {
        let mut fight = fight(false);
        for id in ["p1", "p2"] {
            fight.afflict(id, "paralyzed");
        }
        let mut events = Vec::new();
        fight.check_terminal(&mut events);
        assert!(!fight.ended && !fight.wholly_paralysed());
    }

    #[test]
    fn nobody_is_saved_from_the_boss_nobody_can_beat_or_with_nobody_watching() {
        let mut last = fight(true);
        assert!(matches!(all_down(&mut last).as_slice(), [Event::Ended { outcome: BattleOutcome::Defeat }]));
        let mut alone = fight(false);
        alone.guardian = None;
        assert!(matches!(all_down(&mut alone).as_slice(), [Event::Ended { outcome: BattleOutcome::Defeat }]));
    }
}

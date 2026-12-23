//! A room that strikes everyone in the fight on its own clock (DG-55, `docs/behaviors/combat-atb.md`).

use meld_proto::enums::CombatantKind;
use meld_proto::rooms::RoomDef;

use super::{Battle, Event, ResolvedEffect};

#[derive(Debug, Clone)]
pub(super) struct Room {
    def: &'static RoomDef,
    share: f64,
    every: u64,
    next: u64,
}

impl Battle {
    /// Set before the first tick. The first pulse lands one full beat after the opening grace.
    pub fn hold_in(&mut self, def: &'static RoomDef, tune: &meld_balance::Rooms) {
        let every = ((f64::from(tune.pulse_every_ms) / self.tick_ms).round() as u64).max(1);
        self.room = Some(Room { def, share: tune.pulse_share, every, next: self.open_grace_ticks + every });
    }

    pub fn room(&self) -> Option<&'static RoomDef> {
        self.room.as_ref().map(|r| r.def)
    }

    pub(super) fn room_pulse(&mut self) -> Option<Event> {
        let room = self.room.as_mut()?;
        if self.tick_count < room.next {
            return None;
        }
        room.next = self.tick_count + room.every;
        let (def, share) = (room.def, room.share);
        let heroes = self.fighters.iter().filter(|f| f.kind == CombatantKind::Player);
        let (sum, n) = heroes.fold((0i64, 0i64), |(s, n), f| (s + i64::from(f.max_hp), n + 1));
        // Measured against a hero: a share of a boss's own health would let the room win the fight.
        let hero = sum as f64 / n.max(1) as f64;
        let mut effects: Vec<ResolvedEffect> = Vec::new();
        for i in 0..self.fighters.len() {
            let f = &self.fighters[i];
            // A body already falling has a countdown of its own, and a phased one is not here.
            if !f.alive || f.fade.is_some() || f.phased_until > self.tick_count {
                continue;
            }
            let raw = (f64::from(f.max_hp).min(hero) * share).round().max(1.0) as i32;
            effects.extend(self.apply_typed_damage(i, raw, def.element));
        }
        // Or the next blow would be drawn as this one's element.
        self.last_damage_type = None;
        Some(Event::RoomPulse { room: def.key, effects })
    }
}

#[cfg(test)]
mod tests {
    use meld_balance::Balance;
    use meld_proto::enums::{BattleOutcome, DamageType, EffectKind, EncounterClass, ModifierFlag};
    use meld_proto::rooms::{room, ACID_MIST};

    use super::*;
    use crate::tests::{balance, monster, player};

    fn misty(b: &Balance, hero_hp: i32, mob_hp: i32, absorbs: Option<f64>) -> Battle {
        let mut p = player("p1", 1);
        (p.hp, p.max_hp) = (hero_hp, hero_hp);
        let mut m = monster("m1", mob_hp, 1);
        if let Some(by) = absorbs {
            m.damage_modifiers.insert(DamageType::Poison, by);
        }
        let mut bt = Battle::new("b".into(), EncounterClass::Standard, vec![p], vec![m], b, 7);
        bt.hold_in(room(ACID_MIST).unwrap(), &b.rooms);
        // Nobody acts, so every point lost is the room's.
        for f in &mut bt.fighters {
            f.speed_stat = 0;
            f.gauge = 0.0;
        }
        bt
    }

    fn pulses(bt: &mut Battle, ticks: u64) -> Vec<(u64, Vec<ResolvedEffect>)> {
        let mut out = Vec::new();
        for _ in 0..ticks {
            for e in bt.tick() {
                if let Event::RoomPulse { effects, .. } = e {
                    out.push((bt.tick_count(), effects));
                }
            }
        }
        out
    }

    #[test]
    fn the_room_strikes_on_a_steady_beat_after_the_opening() {
        let b = balance();
        let mut bt = misty(&b, 1000, 1000, None);
        let every = u64::from(b.rooms.pulse_every_ms) / b.battle.tick_ms;
        let first = bt.open_grace_ticks + every;
        let at: Vec<u64> = pulses(&mut bt, first + every * 3).iter().map(|p| p.0).collect();
        assert_eq!(at, vec![first, first + every, first + every * 2, first + every * 3]);
    }

    #[test]
    fn everyone_is_hurt_and_a_slime_is_healed() {
        let b = balance();
        let share = (1000.0 * b.rooms.pulse_share).round() as i32;
        let mut bt = misty(&b, 1000, 1000, Some(-1.0));
        bt.fighters[1].hp = 500;
        let ticks = bt.open_grace_ticks + 40;
        let all = pulses(&mut bt, ticks);
        assert_eq!(all.len(), 1);
        assert_eq!(bt.fighters[0].hp, 1000 - share, "a hero is hurt");
        assert_eq!(bt.fighters[1].hp, 500 + share, "a slime drinks it in");
        let slime = all[0].1.iter().find(|e| e.target_id == bt.fighters[1].combatant_id).unwrap();
        assert_eq!((slime.kind, slime.modifier_flag), (EffectKind::Heal, Some(ModifierFlag::Absorb)));

        let mut plain = misty(&b, 1000, 1000, None);
        pulses(&mut plain, ticks);
        assert_eq!(plain.fighters[1].hp, 1000 - share, "any other creature is hurt as well");
    }

    #[test]
    fn a_boss_is_dealt_what_a_hero_is() {
        let b = balance();
        let mut bt = misty(&b, 1000, 100_000, None);
        let ticks = bt.open_grace_ticks + 40;
        pulses(&mut bt, ticks);
        assert_eq!(100_000 - bt.fighters[1].hp, 1000 - bt.fighters[0].hp);
    }

    #[test]
    fn the_room_can_end_a_fight() {
        let b = balance();
        let mut bt = misty(&b, 1000, 1000, None);
        bt.fighters[1].hp = 1;
        let mut won = false;
        // A fatal wound takes a moment to finish anybody (DG-46).
        for _ in 0..bt.open_grace_ticks + 400 {
            won |= bt.tick().iter().any(|e| matches!(e, Event::Ended { outcome: BattleOutcome::Victory }));
        }
        assert!(won, "the last creature fell to the room and nobody was told");
    }

    #[test]
    fn a_falling_hero_is_left_to_its_countdown() {
        let b = balance();
        let mut bt = misty(&b, 1000, 1000, None);
        let ticks = bt.open_grace_ticks + 2;
        pulses(&mut bt, ticks);
        let fx = bt.start_fading(0, 0);
        assert_eq!(fx.target_id, bt.fighters[0].combatant_id);
        bt.tick_count = bt.room.as_ref().unwrap().next;
        let Some(Event::RoomPulse { effects, .. }) = bt.room_pulse() else { panic!("no pulse") };
        assert!(effects.iter().all(|e| e.target_id != bt.fighters[0].combatant_id));
    }

    #[test]
    fn an_ordinary_room_does_nothing() {
        let b = balance();
        let mut bt = misty(&b, 1000, 1000, None);
        bt.room = None;
        assert!(pulses(&mut bt, 200).is_empty());
        assert_eq!(bt.fighters[0].hp, 1000);
    }
}

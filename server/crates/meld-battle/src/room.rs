//! A trapped room that strikes the fight on its own clock (DG-55, DG-59,
//! `docs/behaviors/combat-atb.md`).

use meld_proto::enums::{CombatantKind, DamageType};
use meld_proto::rooms::{Act, RoomDef};

use super::{Battle, Event, ResolvedEffect};

#[derive(Debug, Clone)]
pub(super) struct Room {
    def: &'static RoomDef,
    tune: meld_balance::Rooms,
    every: u64,
    next: u64,
}

impl Battle {
    /// Set before the first tick. The clock starts when the opening grace ends.
    pub fn hold_in(&mut self, def: &'static RoomDef, tune: &meld_balance::Rooms) {
        let ms = match def.act {
            Act::Drip => tune.acid_every_ms,
            Act::Dart => tune.dart_every_ms,
            Act::Blast => tune.blast_every_ms,
            Act::Crush => tune.crush_after_ms,
        };
        let every = ((f64::from(ms) / self.tick_ms).round() as u64).max(1);
        self.room = Some(Room { def, tune: tune.clone(), every, next: self.open_grace_ticks + every });
    }

    pub fn room(&self) -> Option<&'static RoomDef> {
        self.room.as_ref().map(|r| r.def)
    }

    /// Milliseconds until the room next strikes.
    pub fn room_ms(&self) -> Option<u32> {
        let left = self.room.as_ref()?.next.saturating_sub(self.tick_count);
        Some((left as f64 * self.tick_ms) as u32)
    }

    pub(super) fn room_pulse(&mut self) -> Option<Event> {
        let room = self.room.as_mut().filter(|r| self.tick_count >= r.next)?;
        room.next = self.tick_count + room.every;
        let (def, tune) = (room.def, room.tune.clone());
        // A body already falling has a countdown of its own, and a phased one is not here.
        let struck: Vec<usize> = (0..self.fighters.len())
            .filter(|&i| {
                let f = &self.fighters[i];
                f.alive && f.fade.is_none() && f.phased_until <= self.tick_count
            })
            .collect();
        let mut effects: Vec<ResolvedEffect> = Vec::new();
        match def.act {
            Act::Drip => {
                for i in struck {
                    effects.extend(self.apply_typed_damage(i, tune.acid_hp, def.element));
                }
            }
            Act::Dart if !struck.is_empty() => {
                let at = (self.next_rand_unit() * struck.len() as f64) as usize;
                let i = struck[at.min(struck.len() - 1)];
                effects.extend(self.apply_typed_damage(i, tune.dart_hp, def.element));
                let shrugs = self.fighters[i].damage_modifiers.get(&DamageType::Poison).is_some_and(|m| *m <= 0.0);
                if self.fighters[i].alive && !shrugs {
                    let id = self.fighters[i].combatant_id.clone();
                    self.afflict(&id, "poison");
                    effects.push(self.mark(i, "poison"));
                }
            }
            Act::Dart => {}
            Act::Blast => {
                let heroes = self.fighters.iter().filter(|f| f.kind == CombatantKind::Player);
                let (sum, n) = heroes.fold((0i64, 0i64), |(s, n), f| (s + i64::from(f.max_hp), n + 1));
                // Measured against a hero: a share of something huge would let the room win.
                let hero = sum as f64 / n.max(1) as f64;
                for i in struck {
                    let whole = f64::from(self.fighters[i].max_hp).min(hero);
                    let raw = (whole * tune.blast_share).round().max(1.0) as i32;
                    effects.extend(self.apply_typed_damage(i, raw, def.element));
                }
            }
            Act::Crush => {
                for i in 0..self.fighters.len() {
                    if self.fighters[i].kind == CombatantKind::Player {
                        effects.extend(self.fall(i));
                    }
                }
            }
        }
        // Or the next blow would be drawn as this one's element.
        self.last_damage_type = None;
        Some(Event::RoomPulse { room: def.key, effects, next_ms: self.room_ms().unwrap_or(0) })
    }
}

#[cfg(test)]
mod tests {
    use meld_balance::Balance;
    use meld_proto::enums::{BattleOutcome, EffectKind, EncounterClass, ModifierFlag};
    use meld_proto::rooms::{room, ACID_MIST, CRUSHING_WALLS, FURNACE, POISON_DARTS};

    use super::*;
    use crate::tests::{balance, monster, player};

    /// Nobody acts, so everything that happens is the room's.
    fn held(key: &str, b: &Balance, mob_hp: i32) -> Battle {
        let mut p = player("p1", 1);
        (p.hp, p.max_hp) = (1000, 1000);
        let m = monster("m1", mob_hp, 1);
        let mut bt = Battle::new("b".into(), EncounterClass::Standard, vec![p], vec![m], b, 7);
        bt.hold_in(room(key).unwrap(), &b.rooms);
        for f in &mut bt.fighters {
            f.speed_stat = 0;
            f.gauge = 0.0;
        }
        bt
    }

    fn drinks(bt: &mut Battle, element: DamageType) {
        bt.fighters[1].damage_modifiers.insert(element, -1.0);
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

    fn beat(bt: &Battle) -> u64 {
        bt.room.as_ref().unwrap().every
    }

    #[test]
    fn every_room_strikes_on_its_own_steady_beat_after_the_opening() {
        let b = balance();
        for (key, ms) in [
            (ACID_MIST, b.rooms.acid_every_ms),
            (POISON_DARTS, b.rooms.dart_every_ms),
            (FURNACE, b.rooms.blast_every_ms),
        ] {
            let mut bt = held(key, &b, 1_000_000);
            bt.fighters[0].hp = 1_000_000;
            bt.fighters[0].max_hp = 1_000_000;
            let every = u64::from(ms) / b.battle.tick_ms;
            let first = bt.open_grace_ticks + every;
            assert_eq!(bt.room_ms(), Some((first * b.battle.tick_ms) as u32));
            let at: Vec<u64> = pulses(&mut bt, first + every * 2).iter().map(|p| p.0).collect();
            assert_eq!(at, vec![first, first + every, first + every * 2], "{key}");
            assert_eq!(bt.room_ms(), Some(ms), "{key}");
        }
    }

    #[test]
    fn acid_takes_the_same_from_everyone_and_a_slime_drinks_it() {
        let b = balance();
        let mut bt = held(ACID_MIST, &b, 1000);
        drinks(&mut bt, DamageType::Poison);
        bt.fighters[1].hp = 500;
        let ticks = bt.open_grace_ticks + beat(&bt);
        let all = pulses(&mut bt, ticks);
        assert_eq!((bt.fighters[0].hp, bt.fighters[1].hp), (1000 - b.rooms.acid_hp, 500 + b.rooms.acid_hp));
        let slime = all[0].1.iter().find(|e| e.target_id == bt.fighters[1].combatant_id).unwrap();
        assert_eq!((slime.kind, slime.modifier_flag), (EffectKind::Heal, Some(ModifierFlag::Absorb)));

        let mut huge = held(ACID_MIST, &b, 100_000);
        pulses(&mut huge, ticks);
        assert_eq!(huge.fighters[1].hp, 100_000 - b.rooms.acid_hp);
    }

    #[test]
    fn a_dart_strikes_one_body_and_poisons_it_unless_it_drinks_poison() {
        let b = balance();
        let mut bt = held(POISON_DARTS, &b, 1000);
        let poisoned = |bt: &Battle, i: usize| bt.fighters[i].timed_statuses.iter().any(|(n, _)| n == "poison");
        let (mut hero, mut foe) = (0, 0);
        let ticks = bt.open_grace_ticks + beat(&bt) * 30;
        for (_, effects) in pulses(&mut bt, ticks) {
            let hit: Vec<_> = effects.iter().filter(|e| e.kind == EffectKind::Damage).collect();
            assert_eq!(hit.len(), 1);
            if hit[0].target_id == bt.fighters[0].combatant_id { hero += 1 } else { foe += 1 }
        }
        assert!(hero > 3 && foe > 3, "{hero} at the hero, {foe} at the creature");
        assert!(poisoned(&bt, 0) && poisoned(&bt, 1));

        let mut bt = held(POISON_DARTS, &b, 1000);
        drinks(&mut bt, DamageType::Poison);
        pulses(&mut bt, ticks);
        assert!(!poisoned(&bt, 1));
    }

    #[test]
    fn the_furnace_takes_a_share_and_no_more_from_a_giant_than_from_a_hero() {
        let b = balance();
        let mut bt = held(FURNACE, &b, 100_000);
        let ticks = bt.open_grace_ticks + beat(&bt);
        pulses(&mut bt, ticks);
        let share = (1000.0 * b.rooms.blast_share).round() as i32;
        assert_eq!((bt.fighters[0].hp, bt.fighters[1].hp), (1000 - share, 100_000 - share));
    }

    #[test]
    fn the_walls_kill_every_hero_when_the_clock_runs_out_and_not_before() {
        let b = balance();
        let mut bt = held(CRUSHING_WALLS, &b, 1000);
        bt.fighters[0].barrier = 5000;
        let ticks = bt.open_grace_ticks + beat(&bt);
        assert!(pulses(&mut bt, ticks - 1).is_empty());
        assert!(!bt.is_over() && bt.fighters[0].hp == 1000);
        let last = bt.tick();
        assert!(last.iter().any(|e| matches!(e, Event::Ended { outcome: BattleOutcome::Defeat })));
        assert_eq!((bt.fighters[0].hp, bt.fighters[1].hp), (0, 1000));
    }

    #[test]
    fn a_room_can_end_a_fight() {
        let b = balance();
        let mut bt = held(ACID_MIST, &b, 1000);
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
        let mut bt = held(ACID_MIST, &b, 1000);
        bt.start_fading(0, 0);
        bt.tick_count = bt.room.as_ref().unwrap().next;
        let Some(Event::RoomPulse { effects, .. }) = bt.room_pulse() else { panic!("no pulse") };
        assert!(effects.iter().all(|e| e.target_id != bt.fighters[0].combatant_id));
    }

    #[test]
    fn an_ordinary_room_does_nothing() {
        let b = balance();
        let mut bt = held(ACID_MIST, &b, 1000);
        bt.room = None;
        assert!(pulses(&mut bt, 200).is_empty());
        assert_eq!((bt.fighters[0].hp, bt.room_ms()), (1000, None));
    }
}

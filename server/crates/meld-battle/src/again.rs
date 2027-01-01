//! Creatures that will not have the same thing done twice (DG-100), and what each hero did last.

use std::collections::HashMap;

use meld_proto::statuses::{AGAIN, FORESEEN, LATE_TOKEN, UNDOES};

use super::trial::{Kind, Order};
use super::*;

/// Shares of the max HP of the hero its blow was swung at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Late {
    pub hit: f64,
    pub guarded: f64,
    /// Turns of its own between the swing and the blow.
    pub turns: f64,
}

/// A blow already swung. It lands whatever becomes of whoever swung it.
#[derive(Debug, Clone, Copy)]
struct Swung {
    by: usize,
    at: usize,
    began: u64,
    lands: u64,
    late: Late,
}

#[derive(Debug, Default)]
pub(super) struct Again {
    last: HashMap<usize, Kind>,
    kinds: [u32; 3],
    repeats: u32,
    swung: Vec<Swung>,
    foreseen: Option<Kind>,
    /// What he has seen most, all fight long, and how much less it is worth on him.
    known: Option<(Kind, f64)>,
}

/// What the heroes of a fight did with their turns.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Habits {
    /// Blows, guards and the rest.
    pub kinds: [u32; 3],
    /// Turns that were what that hero's turn before them was.
    pub repeats: u32,
}

impl Habits {
    pub fn repeated(&self) -> f64 {
        f64::from(self.repeats) / f64::from(self.kinds.iter().sum::<u32>().max(1))
    }
}

const KINDS: [Kind; 3] = [Kind::Blow, Kind::Guard, Kind::Neither];

/// How finely a late blow's approach is told.
const LATE_STEPS: u64 = 12;

impl Battle {
    pub fn habits(&self) -> Habits {
        Habits { kinds: self.again.kinds, repeats: self.again.repeats }
    }

    /// Every Echo is one of the heroes, and no two the same one while there are enough.
    pub(super) fn wear_heroes(&mut self) {
        let heroes: Vec<String> = self.fighters.iter().filter(|f| !f.class_key.is_empty()).map(|f| f.class_key.clone()).collect();
        let echoes = self.fighters.iter_mut().filter(|f| f.repays.is_some());
        echoes.zip(heroes.iter().cycle()).for_each(|(f, class)| f.wears = class.clone());
    }

    /// The boss has already seen the heroes do `kind` (an index into [`Habits::kinds`]), so his
    /// first `Echo` counts it as what each of them did last, and it is worth `less` on him
    /// for as long as the fight goes on.
    pub fn foresee(&mut self, kind: usize, less: f64) {
        self.again.foreseen = KINDS.get(kind).copied();
        self.again.known = self.again.foreseen.map(|k| (k, less));
        self.show_again();
    }

    /// What is left of a blow landing on `i` in a fight with somebody who knew it was coming.
    pub(super) fn known_mult(&self, i: usize) -> f64 {
        let f = &self.fighters[i];
        match self.again.known {
            Some((Kind::Blow, less)) if !f.boss_kind.is_empty() => 1.0 - less,
            Some((Kind::Guard, less)) if f.kind == CombatantKind::Player && (f.defending || f.braced) => 1.0 + less,
            _ => 1.0,
        }
    }

    /// Spent by the one trial it is for.
    pub(super) fn take_foreseen(&mut self, able: &[usize]) -> HashMap<usize, Kind> {
        let kind = self.again.foreseen.take();
        kind.into_iter().flat_map(|k| able.iter().map(move |i| (*i, k))).collect()
    }

    /// Hero `i` has spent a turn. `order` is `None` where the turn was not its own to spend.
    pub(super) fn note_again(&mut self, i: usize, order: Option<&Order<'_>>, res: &mut Resolution) {
        let psyker = self.fighters[i].focus_max > 0;
        let Some(kind) = order.map(|o| o.kind(psyker)) else { return };
        let repeats = self.again.last.insert(i, kind) == Some(kind);
        self.again.kinds[KINDS.iter().position(|k| *k == kind).unwrap_or(2)] += 1;
        self.again.repeats += u32::from(repeats);
        if repeats && kind == Kind::Blow {
            let struck = |f: &Fighter| {
                res.effects.iter().any(|e| e.kind == EffectKind::Damage && e.target_id == f.combatant_id && e.status.as_deref() != Some("dodge"))
            };
            let back = (0..self.fighters.len()).find_map(|t| {
                let f = &self.fighters[t];
                f.repays.filter(|_| f.alive && f.fade.is_none() && struck(f)).map(|share| (t, share))
            });
            if let Some((t, share)) = back {
                res.effects.push(self.mark(t, "repaid"));
                res.effects.extend(self.trial_hit(i, share));
            }
        }
        self.show_again();
    }

    /// Swing now, for a blow that lands later.
    pub(super) fn swing_late(&mut self, i: usize, late: Late) -> Option<Resolution> {
        let (target, _) = self.choose_target(i);
        self.fighters[i].defending = false;
        self.reset_gauge(i);
        let at = target?;
        let lands = self.tick_count + self.charge_ticks(i, late.turns).max(self.windup_ticks_min);
        self.again.swung.push(Swung { by: i, at, began: self.tick_count, lands, late });
        self.show_again();
        let mut res = self.resolution(i, BattleActionKind::Attack, None, Vec::new());
        res.auto = true;
        res.effects.push(self.mark(at, "swung_at"));
        Some(res)
    }

    /// Lands whatever is due.
    pub(super) fn land_late(&mut self, events: &mut Vec<Event>) {
        if self.again.swung.is_empty() {
            return;
        }
        let now = self.tick_count;
        let (due, still): (Vec<_>, Vec<_>) = std::mem::take(&mut self.again.swung).into_iter().partition(|s| s.lands <= now);
        self.again.swung = still;
        for s in due {
            if self.ended || !self.there_at(s.at, now) {
                continue;
            }
            let guarded = self.fighters[s.at].defending || self.fighters[s.at].braced;
            let mut effects = self.trial_hit(s.at, if guarded { s.late.guarded } else { s.late.hit });
            if guarded {
                effects.push(self.mark(s.at, "guarded"));
                if self.fighters[s.by].alive && self.fighters[s.by].gauge_guard_turns == 0 {
                    let guard = self.gauge_guard_turns;
                    let f = &mut self.fighters[s.by];
                    f.gauge = 0.0;
                    f.staggered = true;
                    f.gauge_guard_turns = guard;
                    f.statuses.push(GAUGE_GUARD_STATUS.to_string());
                    effects.push(self.mark(s.by, "staggered"));
                }
            }
            let mut res = self.resolution(s.by, BattleActionKind::Attack, None, effects);
            res.auto = true;
            res.damage_type = Some(self.fighters[s.by].basic_attack_type);
            events.push(Event::Resolved(res));
            self.check_terminal(events);
        }
        self.show_again();
    }

    /// The first time one that can is badly hurt, or would have fallen, it is as it was at the
    /// start of the fight.
    pub(super) fn undo(&mut self, i: usize) -> Vec<ResolvedEffect> {
        let f = &mut self.fighters[i];
        let hurt = f64::from(f.hp) < f64::from(f.max_hp) * f.undoes.unwrap_or(0.0) || f.fade.is_some();
        if f.undoes.is_none() || !hurt || !f.alive {
            return Vec::new();
        }
        f.undoes = None;
        let back = f.max_hp - f.hp.max(0);
        f.hp = f.max_hp;
        f.fade = None;
        f.channel = None;
        f.gauge = 0.0;
        f.timed_statuses.clear();
        let mut out = vec![ResolvedEffect { kind: EffectKind::Heal, amount: Some(back), status: None, ..self.mark(i, "undone") }];
        out.push(self.mark(i, "undone"));
        self.show_again();
        out
    }

    pub(super) fn undo_all(&mut self) -> Vec<ResolvedEffect> {
        (0..self.fighters.len()).flat_map(|i| self.undo(i)).collect()
    }

    /// Puts it on the wire: who has just struck, where that matters, and how near each late
    /// blow is.
    pub(super) fn show_again(&mut self) {
        let minds = self.fighters.iter().any(|f| f.alive && f.repays.is_some());
        let now = self.tick_count;
        for i in 0..self.fighters.len() {
            let hero = self.fighters[i].kind == CombatantKind::Player;
            let mut want: Vec<String> = Vec::new();
            let struck = minds && self.again.last.get(&i) == Some(&Kind::Blow);
            if hero && self.fighters[i].alive && (struck || self.echo_minds(i)) {
                want.push(AGAIN.to_string());
            }
            let late = self.again.swung.iter().filter(|s| s.at == i).min_by_key(|s| s.lands).map(|s| (s.began, s.lands));
            if let Some((began, lands)) = late.or_else(|| self.hour_over(i)) {
                let of = (lands - began).max(1);
                let left = (lands.saturating_sub(now) * LATE_STEPS).div_ceil(of);
                want.push(format!("{LATE_TOKEN}{left}/{LATE_STEPS}"));
            }
            if self.fighters[i].undoes.is_some() {
                want.push(UNDOES.to_string());
            }
            if self.again.known.is_some() && !self.fighters[i].boss_kind.is_empty() {
                want.push(FORESEEN.to_string());
            }
            let f = &mut self.fighters[i];
            let ours = |s: &str| [AGAIN, UNDOES, FORESEEN].contains(&s) || s.starts_with(LATE_TOKEN);
            if !f.statuses.iter().filter(|s| ours(s)).eq(want.iter()) {
                f.statuses.retain(|s| !ours(s));
                f.statuses.extend(want);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hero(id: &str) -> Fighter {
        let mut f = Fighter::new(id.into(), CombatantKind::Player, Some("p".into()), Some("explorer".into()), 20, 1_000, 40, 0, 100);
        f.class_key = "explorer".into();
        f
    }

    fn foe(id: &str, hp: i32, speed: i32) -> Fighter {
        let mut f = Fighter::new(id.into(), CombatantKind::Monster, None, Some("x".into()), 20, hp, 10, 0, speed);
        f.faction = "still".into();
        f
    }

    fn fight(foes: Vec<Fighter>) -> Battle {
        let mut b = Balance::load_default().unwrap();
        b.battle.open_grace_ms = 0;
        Battle::new("b".into(), EncounterClass::Standard, vec![hero("h")], foes, &b, 7)
    }

    fn at(b: &Battle, id: &str) -> usize {
        b.fighters.iter().position(|f| f.combatant_id == id).unwrap()
    }

    fn act(b: &mut Battle, n: u32, action: BattleActionKind) -> Vec<Event> {
        let h = at(b, "h");
        b.fighters[h].gauge = 1.0;
        b.fighters[h].awaiting = true;
        let to = (action == BattleActionKind::Attack).then(|| vec!["e".to_string()]);
        b.submit("h", format!("a{n}"), action, to, None, None).unwrap()
    }

    fn has(b: &Battle, id: &str, status: &str) -> bool {
        b.fighters[at(b, id)].statuses.iter().any(|s| s == status)
    }

    #[test]
    fn an_echo_pays_back_the_second_blow_running_and_not_one_after_a_guard() {
        let mut e = foe("e", 100_000, 1);
        e.repays = Some(0.2);
        let mut b = fight(vec![e]);
        let hp = |b: &Battle| b.fighters[at(b, "h")].hp;
        act(&mut b, 0, BattleActionKind::Attack);
        assert_eq!(hp(&b), 1_000);
        assert!(has(&b, "h", AGAIN), "nothing shows it is waiting for the same again");
        act(&mut b, 1, BattleActionKind::Defend);
        assert!(!has(&b, "h", AGAIN));
        act(&mut b, 2, BattleActionKind::Attack);
        assert_eq!(hp(&b), 1_000);
        act(&mut b, 3, BattleActionKind::Attack);
        assert!(hp(&b) < 1_000);
        assert_eq!(b.habits(), Habits { kinds: [3, 1, 0], repeats: 1 });
    }

    #[test]
    fn a_late_blow_lands_a_while_after_the_swing_whatever_becomes_of_who_swung_it() {
        let late = Late { hit: 0.3, guarded: 0.0, turns: 1.0 };
        for (guards, dies) in [(false, false), (true, false), (false, true)] {
            let mut e = foe("e", 100_000, 60);
            e.late = Some(late);
            let mut b = fight(vec![e, foe("other", 100_000, 1)]);
            let (h, i) = (at(&b, "h"), at(&b, "e"));
            assert!(b.swing_late(i, late).is_some());
            assert_eq!(b.fighters[h].hp, 1_000, "it hurt on the swing");
            assert!(b.fighters[h].statuses.iter().any(|s| s.starts_with(LATE_TOKEN)));
            if dies {
                b.fall(i);
            }
            let lands = b.again.swung[0].lands;
            while b.tick_count < lands {
                assert_eq!(b.fighters[h].hp, 1_000);
                b.fighters[h].gauge = 0.0;
                b.fighters[h].defending = guards;
                b.fighters.iter_mut().filter(|f| f.kind != CombatantKind::Player).for_each(|f| f.gauge = 0.0);
                b.tick();
            }
            assert_eq!(b.fighters[h].hp < 900, !guards, "guards {guards} dies {dies}");
            assert_eq!(b.fighters[i].staggered, guards);
            assert!(!b.fighters[h].statuses.iter().any(|s| s.starts_with(LATE_TOKEN)));
        }
    }

    #[test]
    fn one_that_undoes_goes_back_once_even_from_a_blow_that_would_have_killed_it() {
        for blow in [60, 5_000] {
            let mut e = foe("e", 100, 1);
            e.undoes = Some(0.5);
            let mut b = fight(vec![e]);
            let i = at(&b, "e");
            assert!(has(&b, "e", UNDOES));
            let mut back = b.apply_typed_damage(i, blow, DamageType::Slash);
            back.extend(b.undo_all());
            assert!(back.iter().any(|e| e.status.as_deref() == Some("undone")), "{blow}: {back:?}");
            assert_eq!((b.fighters[i].alive, b.fighters[i].hp), (true, 100));
            assert!(!has(&b, "e", UNDOES));
            b.apply_typed_damage(i, 60, DamageType::Slash);
            assert!(b.undo_all().is_empty());
            assert_eq!(b.fighters[i].hp, 40);
        }
    }

    #[test]
    fn what_he_has_seen_is_worth_less_on_him_all_fight() {
        let hit = |seen: Option<usize>| {
            let mut e = foe("e", 100_000, 1);
            e.boss_kind = "ometus".into();
            let mut b = fight(vec![e]);
            seen.into_iter().for_each(|k| b.foresee(k, 0.25));
            let i = at(&b, "e");
            assert_eq!(has(&b, "e", FORESEEN), seen.is_some());
            b.again.foreseen = None;
            b.apply_typed_damage(i, 1_000, DamageType::Slash);
            100_000 - b.fighters[i].hp
        };
        assert_eq!((hit(None), hit(Some(0)), hit(Some(1))), (1_000, 750, 1_000));
    }

    #[test]
    fn it_takes_more_than_a_scratch_to_undo() {
        let mut e = foe("e", 100, 1);
        e.undoes = Some(0.5);
        let mut b = fight(vec![e]);
        let i = at(&b, "e");
        b.apply_typed_damage(i, 20, DamageType::Slash);
        assert!(b.undo_all().is_empty() && has(&b, "e", UNDOES));
    }
}

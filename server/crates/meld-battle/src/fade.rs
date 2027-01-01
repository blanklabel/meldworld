//! DG-46, DG-60: a blow that would kill starts a fall below zero instead. The life the fighter
//! had left runs out on the battle tick and the fall ends at minus its max HP, both at once, and
//! that is the death. Only healing that digs it back above zero stops it. See docs/behaviors/combat-atb.md.

use meld_proto::enums::{CombatantKind, EffectKind};
use meld_proto::statuses::{FADING, SAVED};

use crate::{Battle, Event, Fighter, INTERRUPTED_STATUS, Resolution, ResolvedEffect, prepend_effects};

/// One clock. `Fighter::hp` is written from it, so it is the life left and never 0 before the
/// death.
#[derive(Debug, Clone)]
pub(super) struct Fade {
    /// The HP it had when the blow landed, and how far below zero that blow left it to go.
    life: f64,
    room: f64,
    below: f64,
    per_ms: f64,
}

impl Fighter {
    /// Milliseconds left to live, and how far below zero.
    pub(super) fn fading(&self) -> Option<(i64, i32)> {
        let f = self.fade.as_ref()?;
        let left = (f64::from(self.max_hp) - f.below).max(0.0) / f.per_ms;
        Some((left.ceil() as i64, f.below.floor() as i32))
    }

    /// A creature going down hurts nobody: it can still mend, shield or curse. A boss goes on
    /// as it was, since its last stand is part of the fight.
    pub(super) fn past_striking(&self) -> bool {
        self.fade.is_some() && self.kind != CombatantKind::Player && self.boss_kind.is_empty()
    }

    /// How far below zero it can still go.
    fn room(&self) -> f64 {
        self.fade.as_ref().map_or(0.0, |f| f64::from(self.max_hp) - f.below)
    }

    /// Go `hp` further below zero, which costs the same share of the life left.
    fn sink(&mut self, hp: f64) {
        let max = f64::from(self.max_hp);
        let Some(fade) = self.fade.as_mut() else { return };
        fade.below += hp;
        let left = fade.life * (max - fade.below) / fade.room;
        self.hp = self.hp.min((left - 1e-6).ceil() as i32).max(1);
    }

    /// Come `hp` back up without reaching zero, which gives back the same share of the life.
    fn rise(&mut self, hp: f64) {
        let max = f64::from(self.max_hp);
        let Some(fade) = self.fade.as_mut() else { return };
        fade.below = (fade.below - hp).max(0.0);
        let left = fade.life * ((max - fade.below) / fade.room).min(1.0);
        self.hp = ((left - 1e-6).ceil() as i32).max(1);
    }

    /// Lose `hp` that is known not to begin a fade. Someone fading loses it from the life left
    /// and from the fall at once, so the nearer end is the one that counts.
    pub(super) fn spend(&mut self, hp: i32) {
        match self.fade {
            Some(_) => self.sink(f64::from(hp) * (self.room() / f64::from(self.hp.max(1))).max(1.0)),
            None => self.hp = (self.hp - hp).max(self.holds_at.min(self.hp)).max(0),
        }
    }

    /// Whether there is nothing left to lose.
    pub(super) fn spent(&self) -> bool {
        self.fade.as_ref().map_or(self.hp <= 0, |f| f.below >= f64::from(self.max_hp) - 1e-6)
    }

    /// A mender's own price. It never kills outright: what was paid, and the HP left.
    pub(super) fn pay(&mut self, cost: i32) -> (i32, i32) {
        let most = if self.fade.is_some() { self.hp.min(self.room() as i32) } else { self.hp };
        let paid = cost.min(most - 1).max(0);
        self.spend(paid);
        (paid, self.hp)
    }
}

impl Battle {
    /// `overkill` is how far below zero the blow went.
    pub(super) fn start_fading(&mut self, i: usize, overkill: i32) -> Vec<ResolvedEffect> {
        let f = &mut self.fighters[i];
        let (max, below) = (f64::from(f.max_hp.max(1)), f64::from(overkill));
        if below >= max {
            return self.fall(i);
        }
        let share = (below / max / self.fade_overkill_full.max(f64::EPSILON)).clamp(0.0, 1.0);
        let ms = self.fade_ms_max + (self.fade_ms_min - self.fade_ms_max) * share;
        let room = max - below;
        f.fade = Some(Fade { life: f64::from(f.hp), room, below, per_ms: room / ms.max(self.tick_ms) });
        let mut out = vec![self.mark(i, FADING)];
        let f = &mut self.fighters[i];
        let blow = f.channel.is_some_and(|w| f.signals.is_some() || w.grows.is_some() || f.abilities[w.ability].hurts());
        if f.past_striking() && blow {
            f.channel = None;
            f.gauge = 0.0;
            out.push(self.mark(i, INTERRUPTED_STATUS));
        }
        out
    }

    /// The turn of a creature going down: whatever it knows that hurts nobody, or nothing.
    pub(super) fn fading_turn(&mut self, i: usize, events: &mut Vec<Event>) {
        let upkeep = self.start_of_turn(i);
        let mut done = None;
        if self.fighters[i].alive {
            let f = &self.fighters[i];
            let (condition, now) = (f.condition(), self.tick_count);
            let ready = |idx: &usize| f.ability_ready_at.get(idx).is_none_or(|at| *at <= now);
            let kind: Vec<(usize, f64)> = f
                .abilities
                .iter()
                .enumerate()
                .filter(|(idx, a)| !a.hurts() && a.min_level <= f.level && self.in_form(i, a) && ready(idx))
                .filter(|(_, a)| a.when.is_none_or(|w| condition >= Some(w)))
                .map(|(idx, a)| (idx, f64::from(a.weight.max(1))))
                .collect();
            let mut roll = self.next_rand_unit() * kind.iter().map(|(_, w)| w).sum::<f64>();
            let pick = kind.iter().find(|(_, w)| {
                roll -= w;
                roll < 0.0
            });
            match pick {
                Some((idx, _)) => {
                    self.active_actor = Some(i);
                    done = self.begin_ability(i, *idx, events);
                    self.active_actor = None;
                }
                None => self.reset_gauge(i),
            }
        }
        match done {
            Some(mut res) => {
                prepend_effects(&mut res, upkeep);
                events.push(Event::Resolved(self.stamped(res)));
            }
            None if !upkeep.is_empty() => events.push(Event::Resolved(self.upkeep_only(i, upkeep))),
            None => {}
        }
    }

    pub(super) fn fade_tick(&mut self, i: usize) -> Option<Resolution> {
        let step = self.tick_ms;
        let f = &mut self.fighters[i];
        let per_ms = f.fade.as_ref()?.per_ms;
        f.sink(per_ms * step);
        if !f.spent() {
            return None;
        }
        let effects = self.fall(i);
        Some(Resolution { damage_type: None, ..self.upkeep_only(i, effects) })
    }

    /// Give HP back. Someone fading has to be dug out of the fall first: what is left over is
    /// the HP they come back with, and a heal too small for that only buys them time.
    pub(super) fn mend(&mut self, i: usize, raw: i32) -> Vec<ResolvedEffect> {
        let raw = raw.max(1);
        let f = &mut self.fighters[i];
        let up = f.fading().map(|(_, below)| raw - below);
        let gain = match up {
            Some(up) if up > 0 => {
                f.hp = up.min(f.max_hp);
                f.fade = None;
                raw
            }
            Some(_) => {
                f.rise(f64::from(raw));
                raw
            }
            None => {
                let before = f.hp;
                f.hp = (before + raw).min(f.max_hp);
                f.hp - before
            }
        };
        let saved = up.is_some_and(|up| up > 0);
        let mut out = vec![ResolvedEffect {
            modifier_flag: None,
            target_id: f.combatant_id.clone(),
            kind: EffectKind::Heal,
            amount: Some(gain),
            status: None,
            hp_after: f.hp,
        }];
        if saved {
            out.push(self.mark(i, SAVED));
        }
        out
    }

    /// Regen, on its own clock. It saves someone fading only if one drip is more than how far
    /// below zero they are: otherwise it neither slows the fall nor holds anybody in it.
    pub(super) fn regen_tick(&mut self, i: usize) -> Option<Resolution> {
        let (now, fades_every) = (self.tick_count, self.regen_fades_every);
        let due = now % self.regen_every == 0;
        let f = &mut self.fighters[i];
        if !f.alive || f.regen <= 0 && f.mending.1 <= 0 {
            return None;
        }
        let sip = f.mending_drip();
        let drip = f.regen + sip;
        if due && f.mending.1 > 0 {
            f.mending = (f.mending.0 - sip, f.mending.1 - 1);
        }
        if f.regen <= f.innate_regen {
            f.regen_fades_at = 0;
        } else if f.regen_fades_at == 0 {
            f.regen_fades_at = now + fades_every;
        } else if now >= f.regen_fades_at {
            f.regen_fades_at = now + fades_every;
            let shed = (f64::from(f.regen) * self.regen_decay_fraction).round().max(1.0) as i32;
            f.regen = (f.regen - shed).max(f.innate_regen);
        }
        if f.regen <= f.innate_regen && f.mending.1 <= 0 {
            f.regen_stacks = 0;
        }
        let out_of_reach = f.fading().is_some_and(|(_, below)| below >= drip);
        if !due || out_of_reach || f.phased_until > now || f.fade.is_none() && f.hp >= f.max_hp {
            return None;
        }
        let effects = self.mend(i, drip);
        Some(Resolution { damage_type: None, ..self.upkeep_only(i, effects) })
    }
}

#[cfg(test)]
mod tests {
    use meld_balance::Balance;
    use meld_proto::abilities::{
        AbilityEffect, AbilityEffectKind, AbilityTarget, MonsterAbility, ScalingBase,
    };
    use meld_proto::enums::{
        BattleActionKind, BattleOutcome, CombatantKind, DamageType, EncounterClass, TargetProfile,
    };

    use crate::{Battle, Event, Fighter};

    fn balance() -> Balance {
        Balance::load_default().unwrap()
    }

    fn fighter(id: &str, kind: CombatantKind, speed: i32) -> Fighter {
        let owner = (kind == CombatantKind::Player).then(|| "p".to_string());
        let mut f = Fighter::new(id.into(), kind, owner, None, 1, 100, 10, 0, speed);
        if kind != CombatantKind::Player {
            f.faction = "beast".into();
        }
        f.basic_attack_type = DamageType::Slash;
        f
    }

    fn hero(id: &str) -> Fighter {
        fighter(id, CombatantKind::Player, 1)
    }

    fn foe(id: &str) -> Fighter {
        fighter(id, CombatantKind::Monster, 1)
    }

    fn fight(heroes: Vec<Fighter>, foes: Vec<Fighter>) -> Battle {
        let mut battle =
            Battle::new("b".into(), EncounterClass::Standard, heroes, foes, &balance(), 7);
        battle.skip_opening();
        battle
    }

    fn at(battle: &Battle, id: &str) -> usize {
        battle.idx(id).unwrap()
    }

    fn fading(battle: &Battle, id: &str) -> bool {
        battle.fighters[at(battle, id)].fade.is_some()
    }

    fn below(battle: &Battle, id: &str) -> i32 {
        battle.fighters[at(battle, id)].fading().expect("fading").1
    }

    /// Leave `id` with `hp` and strike it `over` below zero.
    fn kill(battle: &mut Battle, id: &str, hp: i32, over: i32) {
        let i = at(battle, id);
        battle.fighters[i].hp = hp;
        battle.apply_damage(i, hp + over);
        assert!(fading(battle, id));
    }

    fn ticks_to_die(battle: &mut Battle, id: &str) -> u64 {
        let from = battle.tick_count();
        for _ in 0..1000 {
            if battle.combatant_hp(id) == Some(0) {
                return battle.tick_count() - from;
            }
            battle.tick();
        }
        panic!("{id} never died");
    }

    fn order(battle: &mut Battle, id: &str, kind: BattleActionKind, at_: &str) -> Vec<Event> {
        let i = at(battle, id);
        battle.fighters[i].gauge = 1.0;
        battle.fighters[i].awaiting = true;
        let act = format!("a{}", battle.seen_actions.len());
        battle.submit(id, act, kind, Some(vec![at_.into()]), None, None).unwrap()
    }

    fn outcome(events: &[Event]) -> Option<BattleOutcome> {
        events.iter().find_map(|e| match e {
            Event::Ended { outcome } => Some(*outcome),
            _ => None,
        })
    }

    fn token(battle: &Battle, id: &str) -> Option<i64> {
        let (mine, foes) = battle.wire_combatants();
        let c = mine.into_iter().chain(foes).find(|c| c.combatant_id == id).unwrap();
        let said = c.statuses.iter().find_map(|s| s.strip_prefix("fading:"))?;
        let (ms, below) = said.split_once(':').unwrap();
        assert!(below.parse::<i32>().is_ok());
        ms.parse().ok()
    }

    #[test]
    fn what_was_left_and_the_fall_run_out_together_at_minus_max_hp() {
        for (id, over) in [("h", 0), ("m", 0), ("h", 25), ("m", 80)] {
            let mut battle = fight(vec![hero("h")], vec![foe("m")]);
            kill(&mut battle, id, 60, over);
            let hp = |b: &Battle| b.combatant_hp(id).unwrap();
            assert_eq!((hp(&battle), below(&battle, id), battle.combatant_falls(id)), (60, over, 0));
            assert!(battle.fighters[at(&battle, id)].alive && !battle.is_over());
            let mut last = (60, over);
            for _ in 0..1000 {
                battle.tick();
                if hp(&battle) == 0 {
                    break;
                }
                let now = (hp(&battle), below(&battle, id));
                assert!(now.0 <= last.0 && now.1 >= last.1, "{last:?} then {now:?}");
                let (life, fall) = (60.0 - f64::from(now.0), f64::from(now.1 - over));
                assert!((life / 60.0 - fall / f64::from(100 - over)).abs() < 0.08, "{now:?} are two clocks");
                last = now;
            }
            assert!(last.0 <= 6 && last.1 >= 90, "it died with {last:?}");
            assert_eq!(battle.combatant_falls(id), 1);
            assert!(battle.is_over());
        }
    }

    #[test]
    fn a_blow_for_twice_its_health_kills_there_and_then() {
        for (over, dead) in [(99, false), (100, true), (5000, true)] {
            let mut battle = fight(vec![hero("h")], vec![foe("m")]);
            battle.apply_damage(0, 100 + over);
            assert_eq!((battle.combatant_falls("h") == 1, fading(&battle, "h")), (dead, !dead), "{over}");
        }
    }

    #[test]
    fn a_harder_blow_leaves_less_time_whatever_hp_was_left() {
        let b = balance();
        let time = |hp, over| {
            let mut battle = fight(vec![hero("h")], vec![foe("m")]);
            kill(&mut battle, "h", hp, over);
            ticks_to_die(&mut battle, "h") * b.battle.tick_ms
        };
        let full = (b.battle.fade_overkill_full * 100.0) as i32;
        let near = |ms: u64, want: f64| (ms as f64 - want).abs() <= b.battle.tick_ms as f64;
        for hp in [1, 40, 100] {
            assert!(near(time(hp, 0), b.battle.fade_ms_max), "{hp}: {}", time(hp, 0));
            assert!(near(time(hp, full), b.battle.fade_ms_min));
            assert!(near(time(hp, 99), b.battle.fade_ms_min));
            assert!(time(hp, 0) > time(hp, full / 2) && time(hp, full / 2) > time(hp, full));
        }
    }

    #[test]
    fn the_wire_says_how_long_is_left() {
        let b = balance();
        let mut battle = fight(vec![hero("h")], vec![foe("m")]);
        assert_eq!(token(&battle, "h"), None);
        kill(&mut battle, "h", 60, 0);
        battle.tick();
        let first = token(&battle, "h").unwrap();
        battle.tick();
        let step = b.battle.tick_ms as i64;
        assert!((first - token(&battle, "h").unwrap() - step).abs() <= 1);
        ticks_to_die(&mut battle, "h");
        assert_eq!(token(&battle, "h"), None);
    }

    #[test]
    fn a_fading_fighter_still_charges_only_slower() {
        let mut battle = fight(vec![hero("h"), hero("g")], vec![foe("m")]);
        kill(&mut battle, "h", 100, 0);
        for f in &mut battle.fighters {
            f.gauge = 0.0;
        }
        battle.tick();
        let gauge = |id| battle.fighters[at(&battle, id)].gauge;
        assert!((gauge("h") / gauge("g") - balance().battle.fade_gauge_mult).abs() < 1e-9);
        assert!(gauge("h") > 0.0);
    }

    #[test]
    fn a_fading_hero_can_still_strike() {
        let mut battle = fight(vec![hero("h")], vec![foe("m")]);
        kill(&mut battle, "h", 50, 0);
        order(&mut battle, "h", BattleActionKind::Attack, "m");
        assert!(battle.combatant_hp("m") < Some(100));
        assert!(fading(&battle, "h"), "acting does not save it");
    }

    #[test]
    fn a_heal_has_to_dig_it_out_before_it_saves() {
        for (heal, back) in [(40, None), (41, Some(1)), (70, Some(30)), (500, Some(100))] {
            let mut battle = fight(vec![hero("h")], vec![foe("m")]);
            kill(&mut battle, "h", 50, 40);
            let effects = battle.apply_heal(0, heal);
            let saved = effects.iter().any(|e| e.status.as_deref() == Some("saved"));
            assert_eq!((saved, !fading(&battle, "h")), (back.is_some(), back.is_some()), "{heal}");
            if let Some(hp) = back {
                assert_eq!(battle.combatant_hp("h"), Some(hp));
                for _ in 0..200 {
                    battle.tick();
                }
                assert_eq!((battle.combatant_falls("h"), battle.combatant_hp("h")), (0, Some(hp)));
            }
        }
    }

    #[test]
    fn a_heal_too_small_to_save_buys_time() {
        let time = |heal: i32| {
            let mut battle = fight(vec![hero("h")], vec![foe("m")]);
            kill(&mut battle, "h", 50, 20);
            for _ in 0..5 {
                battle.tick();
            }
            let hp = battle.combatant_hp("h").unwrap();
            if heal > 0 {
                battle.apply_heal(0, heal);
            }
            assert!(fading(&battle, "h") && (hp..=50).contains(&battle.combatant_hp("h").unwrap()));
            ticks_to_die(&mut battle, "h")
        };
        assert!(time(0) < time(5) && time(5) < time(15));
    }

    #[test]
    fn another_blow_comes_off_the_life_left_and_the_fall_at_once() {
        for (hp, after) in [(80, Some((60, 40))), (40, Some((20, 60))), (100, Some((75, 40))), (20, None)] {
            let mut battle = fight(vec![hero("h")], vec![foe("m")]);
            kill(&mut battle, "h", hp, 20);
            battle.apply_damage(0, 20);
            let now = fading(&battle, "h").then(|| (battle.combatant_hp("h").unwrap(), below(&battle, "h")));
            assert_eq!((now, battle.combatant_falls("h")), (after, u32::from(after.is_none())), "{hp}");
        }
        let time = |again: i32| {
            let mut battle = fight(vec![hero("h")], vec![foe("m")]);
            kill(&mut battle, "h", 80, 20);
            if again > 0 {
                battle.apply_damage(0, again);
            }
            ticks_to_die(&mut battle, "h")
        };
        assert!(time(0) > time(10) && time(10) > time(60));
        assert_eq!(time(80), 0);
    }

    #[test]
    fn a_plate_is_spent_first() {
        let mut battle = fight(vec![hero("h")], vec![foe("m")]);
        battle.fighters[0].hp = 10;
        battle.fighters[0].barrier = 1;
        battle.active_actor = Some(1);
        battle.apply_damage(0, 55);
        assert_eq!((battle.combatant_hp("h"), fading(&battle, "h")), (Some(10), false));
        battle.warded.clear();
        battle.apply_damage(0, 15);
        assert!(fading(&battle, "h"));
    }

    #[test]
    fn a_fight_with_only_fading_creatures_ends_by_itself() {
        let mut battle = fight(vec![hero("h")], vec![foe("m"), foe("n")]);
        kill(&mut battle, "m", 50, 0);
        kill(&mut battle, "n", 50, 20);
        let mut ended = None;
        for _ in 0..1000 {
            ended = ended.or(outcome(&battle.tick()));
        }
        assert_eq!(ended, Some(BattleOutcome::Victory));
    }

    #[test]
    fn only_a_boss_goes_on_striking_as_it_fades() {
        for (boss, end) in [("", BattleOutcome::Victory), ("briarlord", BattleOutcome::Defeat)] {
            let mut m = foe("m");
            (m.atk, m.boss_kind) = (5000, boss.into());
            let mut battle = fight(vec![hero("h")], vec![m]);
            kill(&mut battle, "m", 90, 0);
            let i = at(&battle, "m");
            battle.fighters[i].gauge = 1.0;
            let mut ended = None;
            for _ in 0..1000 {
                ended = ended.or(outcome(&battle.tick()));
            }
            assert_eq!(ended, Some(end), "{boss:?}");
        }
    }

    #[test]
    fn a_creature_going_down_still_charges_and_does_only_what_hurts_nobody() {
        let knows = |kind: AbilityEffectKind, target, status: Option<&str>| MonsterAbility {
            ability_kind: format!("{kind:?}"),
            callout_text: format!("{kind:?}"),
            weight: 10,
            cooldown_ticks: 1,
            telegraph_ticks: 0,
            when: None,
            min_level: 1,
            form: None,
            tell: None,
            effects: vec![AbilityEffect {
                effect_kind: kind,
                scaling_base: Some(ScalingBase::MaxHp),
                coefficient: Some(0.2),
                damage_type: Some(DamageType::Slash),
                target,
                status_name: status.map(str::to_string),
                duration_ticks: status.map(|_| 20),
                steal_target_kind: None,
            }],
        };
        let bite = knows(AbilityEffectKind::Damage, AbilityTarget::SingleEnemy, None);
        let venom = knows(AbilityEffectKind::Status, AbilityTarget::SingleEnemy, Some("poison"));
        let web = knows(AbilityEffectKind::Status, AbilityTarget::SingleEnemy, Some("web"));
        for (book, does) in [(vec![bite.clone(), venom.clone()], false), (vec![bite, venom, web], true)] {
            let mut m = fighter("m", CombatantKind::Monster, 60);
            (m.atk, m.abilities) = (5000, book);
            let mut battle = fight(vec![hero("h")], vec![m, foe("n")]);
            let i = at(&battle, "m");
            battle.fighters[i].gauge = 0.99;
            kill(&mut battle, "m", 100, 0);
            assert!(battle.fighters[i].gauge > 0.98, "it keeps the ground it had");
            let mut said = Vec::new();
            for _ in 0..70 {
                said.extend(battle.tick().into_iter().filter_map(|e| match e {
                    Event::Resolved(r) if r.actor_id == "m" => r.callout_text,
                    _ => None,
                }));
            }
            assert_eq!(battle.combatant_hp("h"), Some(100), "it hurt somebody");
            assert_eq!(said.iter().any(|s| s == "Status"), does, "{said:?}");
        }
    }

    #[test]
    fn a_creature_that_is_healed_out_of_a_fade_fights_again() {
        let mut battle = fight(vec![hero("h")], vec![fighter("m", CombatantKind::Monster, 60)]);
        kill(&mut battle, "m", 90, 0);
        let i = at(&battle, "m");
        for _ in 0..20 {
            battle.tick();
        }
        assert_eq!(battle.combatant_hp("h"), Some(100));
        battle.apply_heal(i, 100);
        for _ in 0..400 {
            battle.tick();
        }
        assert!(battle.combatant_hp("h") < Some(100), "it never swung again");
    }

    #[test]
    fn a_whole_party_fading_has_not_lost_yet() {
        let mut battle = fight(vec![hero("h"), hero("g")], vec![foe("m")]);
        kill(&mut battle, "h", 50, 0);
        kill(&mut battle, "g", 50, 0);
        assert_eq!(outcome(&battle.tick()), None);
        battle.apply_heal(0, 5);
        for _ in 0..200 {
            assert_eq!(outcome(&battle.tick()), None);
        }
        assert_eq!((battle.combatant_falls("h"), battle.combatant_falls("g")), (0, 1));
    }

    #[test]
    fn a_paralysed_party_loses_fading_or_not() {
        let mut battle = fight(vec![hero("h")], vec![foe("m")]);
        kill(&mut battle, "h", 50, 0);
        battle.fighters[0].timed_statuses.push(("paralyzed".into(), u64::MAX));
        let mut ended = Vec::new();
        battle.check_terminal(&mut ended);
        assert_eq!(outcome(&ended), Some(BattleOutcome::Defeat));
    }

    #[test]
    fn poison_can_start_a_fade_and_never_restarts_one() {
        let mut battle = fight(vec![hero("h")], vec![foe("m")]);
        battle.fighters[0].timed_statuses.push(("poison".into(), u64::MAX));
        battle.fighters[0].hp = 1;
        battle.start_of_turn(0);
        assert!(fading(&battle, "h"));

        battle.fighters[0].fade = None;
        kill(&mut battle, "h", 80, 20);
        let before = battle.fighters[0].fading().unwrap();
        battle.start_of_turn(0);
        let after = battle.fighters[0].fading().unwrap();
        assert!(after.0 < before.0 && after.1 > before.1, "{before:?} then {after:?}");
    }

    #[test]
    fn regen_saves_only_somebody_a_single_drip_lifts_over_zero() {
        let after = |regen: i32, over: i32| {
            let mut battle = fight(vec![hero("h")], vec![foe("m")]);
            battle.tick_count = 10 * battle.regen_every - 1;
            (battle.fighters[0].regen, battle.fighters[0].innate_regen) = (regen, regen);
            kill(&mut battle, "h", 80, over);
            battle.tick();
            battle.fighters[0].fading().map(|(ms, _)| ms)
        };
        assert_eq!(after(5, 1), None);
        let alone = after(0, 40);
        assert!(alone.is_some());
        for regen in [1, 5, 40] {
            assert_eq!(after(regen, 40), alone, "regen {regen} slowed the fall");
        }
    }

    #[test]
    fn a_fading_hero_that_flees_got_away() {
        let mut battle = fight(vec![hero("h")], vec![foe("m")]);
        kill(&mut battle, "h", 90, 0);
        for _ in 0..40 {
            order(&mut battle, "h", BattleActionKind::Flee, "m");
            if battle.is_over() {
                break;
            }
        }
        assert!(battle.is_over());
        assert!(battle.combatant_hp("h") > Some(0));
        assert_eq!(battle.combatant_falls("h"), 0);
    }

    #[test]
    fn a_fading_creature_does_not_run() {
        let mut m = foe("m");
        m.flees = true;
        let mut battle = fight(vec![hero("h")], vec![m]);
        kill(&mut battle, "m", 5, 0);
        let i = at(&battle, "m");
        battle.fighters[i].gauge = 1.0;
        battle.tick();
        assert_eq!(battle.combatant_hp("h"), Some(100), "it swung instead");
        ticks_to_die(&mut battle, "m");
        assert_eq!(battle.combatant_falls("m"), 1);
    }

    #[test]
    fn every_kind_of_creature_leaves_a_fading_hero_alone_while_another_stands() {
        use TargetProfile::*;
        for profile in [Weakest, Random, Backline, Role, GangUp] {
            let mut m = foe("m");
            m.target_profile = profile;
            let mut battle = fight(vec![hero("h"), hero("g")], vec![m]);
            let i = at(&battle, "m");
            battle.gang_target = Some("h".into());
            kill(&mut battle, "h", 5, 0);
            battle.fighters[0].back_row = true;
            for _ in 0..30 {
                assert_eq!(battle.choose_target(i).0, Some(1), "{profile:?}");
            }
            kill(&mut battle, "g", 90, 0);
            assert!(battle.choose_target(i).0.is_some(), "{profile:?} had nobody to swing at");
        }
    }

    #[test]
    fn a_blow_whose_target_is_gone_finds_one_that_is_not_fading() {
        let mut battle = fight(vec![hero("h")], vec![foe("m"), foe("n"), foe("o")]);
        kill(&mut battle, "m", 90, 0);
        kill(&mut battle, "o", 1, 99);
        ticks_to_die(&mut battle, "o");
        assert!(fading(&battle, "m"));
        order(&mut battle, "h", BattleActionKind::Attack, "o");
        assert!(battle.combatant_hp("n") < Some(100));
    }

    #[test]
    fn care_with_no_target_goes_to_the_hero_that_is_fading() {
        let mut battle = fight(vec![hero("h"), hero("g")], vec![foe("m")]);
        kill(&mut battle, "g", 90, 0);
        battle.fighters[0].hp = 5;
        assert_eq!(battle.most_wounded_ally(0), 1);
        assert_eq!(battle.focus_ally_target(0, None), Some(1));
    }

    fn slam() -> MonsterAbility {
        MonsterAbility {
            form: None,
            tell: None,
            ability_kind: "slam".into(),
            callout_text: "Slam!".into(),
            weight: 1,
            cooldown_ticks: 0,
            telegraph_ticks: 5,
            when: None,
            min_level: 1,
            effects: vec![AbilityEffect {
                effect_kind: AbilityEffectKind::Damage,
                scaling_base: Some(ScalingBase::Attack),
                coefficient: Some(1.0),
                damage_type: Some(DamageType::Fire),
                target: AbilityTarget::SingleEnemy,
                status_name: None,
                duration_ticks: None,
                steal_target_kind: None,
            }],
        }
    }

    #[test]
    fn a_bosss_cast_lands_if_it_lives_that_long() {
        for (ticks, lands) in [(5, true), (500, false)] {
            let mut battle = fight(vec![hero("h")], vec![foe("m")]);
            let i = at(&battle, "m");
            battle.fighters[i].abilities = vec![slam()];
            battle.fighters[i].boss_kind = "briarlord".into();
            battle.fighters[i].channel = Some(crate::Windup::new(0, 0, battle.tick_count() + ticks, None, None));
            kill(&mut battle, "m", 90, 0);
            let mut cast = false;
            for _ in 0..600 {
                cast |= battle.tick().iter().any(|e| {
                    matches!(e, Event::Resolved(r) if r.actor_id == "m" && r.damage_type == Some(DamageType::Fire))
                });
            }
            assert_eq!(cast, lands, "{ticks}");
        }
    }

    #[test]
    fn a_mender_that_pays_in_hp_pays_even_below_zero() {
        let mut battle = fight(vec![hero("h")], vec![foe("m")]);
        assert_eq!(battle.fighters[0].pay(30), (30, 70));
        assert_eq!(battle.fighters[0].pay(500), (69, 1), "it never kills outright");
        kill(&mut battle, "h", 80, 10);
        battle.fighters[0].pay(15);
        assert!(below(&battle, "h") >= 25);
        battle.fighters[0].pay(500);
        assert!(battle.combatant_hp("h") > Some(0) && !battle.fighters[0].spent());
    }

    #[test]
    fn a_hero_that_died_with_its_menu_open_charges_again_once_raised() {
        let mut battle = fight(vec![hero("h"), hero("g")], vec![foe("m")]);
        battle.fighters[0].gauge = 1.0;
        battle.tick();
        assert!(battle.fighters[0].awaiting);
        kill(&mut battle, "h", 5, 90);
        ticks_to_die(&mut battle, "h");
        battle.raise_fallen(0, 0.5);
        battle.tick();
        assert!(battle.fighters[0].gauge > 0.0 && !fading(&battle, "h"));
    }

    #[test]
    fn a_boss_that_grows_while_fading_is_still_dying() {
        let mut battle = fight(vec![hero("h")], vec![foe("m")]);
        kill(&mut battle, "m", 50, 0);
        battle.grow("m", 1000);
        assert!(battle.combatant_hp("m") <= Some(50));
        ticks_to_die(&mut battle, "m");
    }
}

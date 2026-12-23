//! DG-46: a blow that would kill starts a countdown instead. HP runs out on the battle tick,
//! faster the harder the blow, and only a heal stops it. See docs/behaviors/combat-atb.md.

use meld_proto::statuses::{FADING, SAVED};

use crate::{Battle, Fighter, Resolution, ResolvedEffect};

#[derive(Debug, Clone)]
pub(super) struct Fade {
    pub(super) left: f64,
    per_ms: f64,
    /// HP when the last Regen drip landed, or when the fade began.
    pub(super) mark: i32,
}

impl Fighter {
    pub(super) fn fading_ms(&self) -> Option<i64> {
        self.fade.as_ref().map(|f| (f.left / f.per_ms).ceil() as i64)
    }
}

impl Battle {
    pub(super) fn start_fading(&mut self, i: usize, overkill: i32) -> ResolvedEffect {
        let f = &mut self.fighters[i];
        let over = f64::from(overkill) / f64::from(f.max_hp.max(1));
        let share = (over / self.fade_overkill_full.max(f64::EPSILON)).clamp(0.0, 1.0);
        let ms = self.fade_ms_max + (self.fade_ms_min - self.fade_ms_max) * share;
        let left = f64::from(f.hp);
        f.fade = Some(Fade { left, per_ms: left / ms.max(self.tick_ms), mark: f.hp });
        self.mark(i, FADING)
    }

    pub(super) fn save(&mut self, i: usize) -> Option<ResolvedEffect> {
        self.fighters[i].fade.take()?;
        Some(self.mark(i, SAVED))
    }

    pub(super) fn fade_tick(&mut self, i: usize) -> Option<Resolution> {
        let step = self.tick_ms;
        let f = &mut self.fighters[i];
        let fade = f.fade.as_mut()?;
        // A mender pays for its healing straight out of `hp`.
        fade.left = fade.left.min(f64::from(f.hp)) - fade.per_ms * step;
        if fade.left > 1e-6 {
            f.hp = (fade.left - 1e-6).ceil() as i32;
            return None;
        }
        let effects = self.fall(i);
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

    /// Leave `id` with `hp` and kill it by exactly `over` more than that.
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
        c.statuses.iter().find_map(|s| s.strip_prefix("fading:")?.parse().ok())
    }

    #[test]
    fn a_fatal_blow_leaves_the_fighter_up_with_the_hp_it_had() {
        for id in ["h", "m"] {
            let mut battle = fight(vec![hero("h")], vec![foe("m")]);
            kill(&mut battle, id, 60, 0);
            assert_eq!((battle.combatant_hp(id), battle.combatant_falls(id)), (Some(60), 0));
            assert!(battle.fighters[at(&battle, id)].alive && !battle.is_over());
            let mut last = 60;
            for _ in 0..1000 {
                battle.tick();
                let hp = battle.combatant_hp(id).unwrap();
                assert!(hp <= last && last - hp <= 2, "it drains rather than drops");
                last = hp;
                if hp == 0 {
                    break;
                }
            }
            assert_eq!((last, battle.combatant_falls(id)), (0, 1));
            assert!(battle.is_over());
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
            assert_eq!(time(hp, full), time(hp, full * 20));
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
    fn any_heal_saves_it_with_what_is_left() {
        let mut battle = fight(vec![hero("h")], vec![foe("m")]);
        kill(&mut battle, "h", 50, 0);
        for _ in 0..40 {
            battle.tick();
        }
        let left = battle.combatant_hp("h").unwrap();
        assert!(left > 0 && left < 50);
        let i = at(&battle, "h");
        let effects = battle.apply_heal(i, 1);
        assert!(effects.iter().any(|e| e.status.as_deref() == Some("saved")));
        assert_eq!(battle.combatant_hp("h"), Some(left + 1));
        for _ in 0..200 {
            battle.tick();
            assert!(!fading(&battle, "h"));
        }
        assert_eq!(battle.combatant_falls("h"), 0);
    }

    #[test]
    fn another_blow_only_shortens_it() {
        let time = |again: i32| {
            let mut battle = fight(vec![hero("h")], vec![foe("m")]);
            kill(&mut battle, "h", 80, 0);
            let before = battle.fighters[0].fading_ms().unwrap();
            if again > 0 {
                battle.apply_damage(0, again);
                assert!(battle.fighters[0].fading_ms().unwrap_or(0) < before);
            }
            ticks_to_die(&mut battle, "h")
        };
        assert!(time(0) > time(10) && time(10) > time(60));
        assert_eq!(time(80), 0, "a blow for all that is left kills there and then");
    }

    #[test]
    fn barrier_is_spent_first() {
        let mut battle = fight(vec![hero("h")], vec![foe("m")]);
        battle.fighters[0].hp = 10;
        battle.fighters[0].barrier = 50;
        battle.apply_damage(0, 55);
        assert_eq!((battle.combatant_hp("h"), fading(&battle, "h")), (Some(5), false));
        battle.apply_damage(0, 5);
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
    fn a_party_can_still_lose_to_a_creature_that_is_fading() {
        let mut m = foe("m");
        m.atk = 5000;
        let mut battle = fight(vec![hero("h")], vec![m]);
        kill(&mut battle, "m", 90, 0);
        let i = at(&battle, "m");
        battle.fighters[i].gauge = 1.0;
        let mut ended = None;
        for _ in 0..1000 {
            ended = ended.or(outcome(&battle.tick()));
        }
        assert_eq!(ended, Some(BattleOutcome::Defeat));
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

        let mut battle = fight(vec![hero("h")], vec![foe("m")]);
        battle.fighters[0].timed_statuses.push(("poison".into(), u64::MAX));
        kill(&mut battle, "h", 90, 0);
        let before = battle.fighters[0].fading_ms().unwrap();
        battle.start_of_turn(0);
        assert!(battle.fighters[0].fading_ms().unwrap() < before);
    }

    #[test]
    fn a_strong_regen_saves_and_a_weak_one_only_slows_the_fall() {
        let drip = |regen: i32, every: u64| {
            let mut battle = fight(vec![hero("h")], vec![foe("m")]);
            kill(&mut battle, "h", 80, 0);
            for n in 1..5000_u64 {
                battle.tick();
                if n % every == 0 && battle.combatant_hp("h") > Some(0) {
                    battle.apply_upkeep_heal(0, regen);
                }
                if !fading(&battle, "h") {
                    return (battle.combatant_hp("h").unwrap() > 0, n);
                }
            }
            panic!("regen {regen} held it between life and death for ever");
        };
        let (_, alone) = drip(1, 4000);
        let (saved, slowed) = drip(5, 10);
        assert!(!saved && slowed > alone);
        assert!(drip(20, 10).0);
        for regen in 1..30 {
            drip(regen, 10);
        }
    }

    #[test]
    fn regen_does_not_undo_the_poison_that_killed_on_the_same_turn() {
        let mut battle = fight(vec![hero("h")], vec![foe("m")]);
        battle.fighters[0].timed_statuses.push(("poison".into(), u64::MAX));
        battle.fighters[0].regen = 50;
        battle.fighters[0].hp = 1;
        battle.start_of_turn(0);
        assert!(fading(&battle, "h"));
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
        assert!(battle.combatant_hp("h") < Some(100), "it swung instead");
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
        kill(&mut battle, "o", 1, 100);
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
    fn a_cast_lands_if_the_caster_lives_that_long() {
        for (ticks, lands) in [(5, true), (500, false)] {
            let mut battle = fight(vec![hero("h")], vec![foe("m")]);
            let i = at(&battle, "m");
            battle.fighters[i].abilities = vec![slam()];
            battle.fighters[i].channel = Some((0, battle.tick_count() + ticks));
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
    fn a_mender_that_pays_in_hp_pays_out_of_what_is_left() {
        let mut battle = fight(vec![hero("h")], vec![foe("m")]);
        kill(&mut battle, "h", 80, 0);
        battle.fighters[0].hp = 10;
        battle.tick();
        assert!(battle.combatant_hp("h") <= Some(10));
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

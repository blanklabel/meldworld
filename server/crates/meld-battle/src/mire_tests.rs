use super::stages_tests::*;
use super::trial::tests::*;
use super::*;
use meld_proto::trials::{self, Mode, Watch};

fn it(n: usize) -> Battle {
    quiet(facing("miredrowned", party(n), &b()))
}

fn grabbed(n: usize) -> Battle {
    let mut battle = brought_to(it(n), 0.7, "2");
    opens(&mut battle, Watch::Holds);
    battle
}

fn deep(battle: &Battle) -> u32 {
    battle.trial.as_ref().unwrap().stages.water.deep
}

fn holding(battle: &Battle) -> Vec<(String, String)> {
    let id = |i: usize| battle.fighters[i].combatant_id.clone();
    let open = battle.trial.as_ref().unwrap().open.as_ref();
    open.map_or(Vec::new(), |o| o.grip.of.iter().map(|(it, h)| (id(*it), id(*h))).collect())
}

fn guards(battle: &mut Battle, hero: &str) -> Vec<Event> {
    order(battle, hero, BattleActionKind::Defend, None, None)
}

fn kill(battle: &mut Battle, who: &str) {
    let i = at(battle, who);
    battle.fall(i);
    battle.tick();
}

#[test]
fn each_stage_has_its_own_move_and_it_casts_through_both() {
    let mut battle = it(4);
    for (n, watch) in [("1", Watch::Guards), ("2", Watch::Holds), ("3", Watch::Sinks)] {
        battle.fighters.iter_mut().for_each(|f| f.hp = f.max_hp);
        wait(&mut battle, |b| stage(b).as_deref() == Some(n) && b.open_trial().is_some());
        let t = battle.open_trial().unwrap();
        assert_eq!((t.watch, t.mode), (watch, Mode::Acts));
    }
}

#[test]
fn the_water_rises_by_itself_and_everybody_guarding_sends_it_down() {
    let mut battle = it(4);
    battle.trial.as_mut().unwrap().next_at = u64::MAX;
    let boss = at(&battle, "boss");
    (0..2 * b().boss_stages.water_rise_ticks + 2).for_each(|_| {
        battle.fighters.iter_mut().for_each(|f| f.gauge = 0.0);
        battle.tick();
    });
    assert!(battle.fighters[boss].alive);
    assert_eq!(token(&battle, "boss", trials::WATER_TOKEN).as_deref(), Some("2"));
    for h in ["h0", "h1", "h2"] {
        guards(&mut battle, h);
    }
    battle.tick();
    assert_eq!(deep(&battle), 2, "one of them is not guarding");
    guards(&mut battle, "h3");
    battle.tick();
    assert_eq!(deep(&battle), 1);
    battle.tick();
    assert_eq!(deep(&battle), 1, "it takes its time going down");
}

#[test]
fn deep_water_strengthens_even_a_wind_up() {
    let hit = |water: u32| {
        let mut battle = it(4);
        let (boss, h) = (at(&battle, "boss"), at(&battle, "h0"));
        battle.trial.as_mut().unwrap().stages.water.deep = water;
        battle.fighters[boss].abilities = vec![crate::windup_tests::blow(5)];
        let was = battle.fighters[h].hp;
        battle.resolve_ability(boss, 0, Some(h), &mut Vec::new());
        was - battle.fighters[h].hp
    };
    assert!(hit(4) > hit(0));
}

#[test]
fn each_holds_a_hero_and_somebody_is_always_free() {
    for (n, held) in [(4, 3), (3, 2), (2, 1), (1, 1)] {
        let battle = grabbed(n);
        let holds = holding(&battle);
        assert_eq!(holds.len(), held, "{n} heroes");
        assert_eq!(wearing(&battle, trials::HELD_TOKEN).len(), held);
        let (it, hero) = &holds[0];
        assert_eq!(token(&battle, it, trials::HOLDS_TOKEN).as_ref(), Some(hero));
    }
}

#[test]
fn killing_one_frees_its_hero_and_raises_the_water() {
    let mut battle = grabbed(4);
    let (was, holds) = (deep(&battle), holding(&battle));
    kill(&mut battle, &holds[0].0);
    assert_eq!((holding(&battle).len(), deep(&battle)), (2, was + 1));
    assert!(!wearing(&battle, trials::HELD_TOKEN).contains(&holds[0].1));
}

#[test]
fn killing_all_of_them_answers_nothing_unless_somebody_stood_guard() {
    for guarding in [false, true] {
        let mut battle = grabbed(4);
        let (was, holds) = (deep(&battle), holding(&battle));
        if guarding {
            guards(&mut battle, &holds[0].1);
            battle.tick();
        }
        for (it, _) in &holds {
            let i = at(&battle, it);
            battle.fall(i);
        }
        let events = wait(&mut battle, |b| b.open_trial().is_none());
        assert_eq!((said(&events, "trial_answered"), said(&events, "trial_missed")), (i32::from(guarding) as _, 0));
        assert_eq!(deep(&battle), if guarding { 0 } else { was + 3 });
    }
}

#[test]
fn whoever_guards_is_let_go_and_that_answers_and_drains_the_mire() {
    let mut battle = grabbed(4);
    battle.trial.as_mut().unwrap().stages.water.deep = 3;
    for (_, hero) in holding(&battle) {
        guards(&mut battle, &hero);
    }
    let full: Vec<i32> = battle.fighters.iter().filter(|f| f.kind == CombatantKind::Player).map(|f| f.hp).collect();
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!((said(&events, "trial_answered"), said(&events, trials::UNDERWATER_STATUS)), (1, 0));
    assert!(battle.fighters.iter().filter(|f| f.kind == CombatantKind::Player).map(|f| f.hp).eq(full), "a guard stops the drain");
    assert_eq!(deep(&battle), 0);
    assert!(battle.fighters.iter().filter(|f| f.combatant_id.contains("-body-") && f.kind != CombatantKind::Player).all(|f| !f.alive), "they sink");
}

#[test]
fn a_wave_takes_its_poison_back_with_it_answered_or_not() {
    for answers in [true, false] {
        let mut battle = grabbed(4);
        let sick = at(&battle, "h0");
        let forever = battle.tick_count + 9_999;
        battle.fighters[sick].timed_statuses.extend([("poison".to_string(), forever), ("marked".to_string(), forever)]);
        for (_, hero) in holding(&battle).into_iter().filter(|_| answers) {
            guards(&mut battle, &hero);
        }
        wait(&mut battle, |b| b.open_trial().is_none());
        assert_eq!((battle.has(sick, "poison"), battle.has(sick, "marked")), (false, true), "{answers}");
    }
}

#[test]
fn whoever_does_not_is_drained_and_then_pulled_under() {
    let mut battle = grabbed(4);
    let (_, hero) = holding(&battle).remove(0);
    let (h, tune) = (at(&battle, &hero), b().boss_stages);
    let was = battle.fighters[h].hp;
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!((said(&events, "trial_missed"), said(&events, trials::UNDERWATER_STATUS)), (1, 3));
    let lost = f64::from(was - battle.fighters[h].hp) / f64::from(battle.fighters[h].max_hp);
    assert!(lost > tune.drag_hit + tune.drain_hit, "{lost}");
}

#[test]
fn a_hero_alone_can_answer_it() {
    let mut battle = grabbed(1);
    guards(&mut battle, "h0");
    assert_eq!(said(&wait(&mut battle, |b| b.open_trial().is_none()), "trial_answered"), 1);
}

#[test]
fn they_all_go_down_with_it() {
    let mut battle = grabbed(4);
    let boss = at(&battle, "boss");
    battle.fall(boss);
    assert!(battle.fighters.iter().filter(|f| f.combatant_id.contains("-body-") && f.kind != CombatantKind::Player).all(|f| !f.alive));
}

/// Under, with the water `high` when it closed.
fn under(n: usize, high: u32) -> Battle {
    let mut battle = brought_to(it(n), 0.4, "3");
    battle.trial.as_mut().unwrap().stages.water.deep = high;
    opens(&mut battle, Watch::Sinks);
    battle
}

fn steps(battle: &Battle, hero: &str) -> (u32, u32) {
    let worn = &battle.fighters[at(battle, hero)].statuses;
    trials::depth_on(worn).expect("everybody is somewhere in the water")
}

fn hits(battle: &mut Battle, hero: &str) -> i32 {
    let boss = at(battle, "boss");
    let was = battle.fighters[boss].hp;
    order(battle, hero, BattleActionKind::Attack, None, Some("boss"));
    was - battle.fighters[boss].hp
}

/// Nobody and nothing takes a turn of their own.
fn passes(battle: &mut Battle, ticks: u64) {
    for _ in 0..ticks {
        battle.fighters.iter_mut().for_each(|f| (f.gauge, f.channel) = (0.0, None));
        battle.tick();
    }
}

#[test]
fn the_higher_they_let_the_water_get_the_further_down_it_is() {
    let least = b().boss_stages.deep_least;
    for high in [0, 3] {
        assert_eq!(steps(&under(4, high), "h0"), (0, least + high));
    }
}

#[test]
fn a_guard_sinks_and_anything_else_floats_back_up() {
    let (mut battle, tune) = (under(4, 0), b().boss_stages);
    guards(&mut battle, "h0");
    passes(&mut battle, tune.sink_ticks * 2);
    assert_eq!((steps(&battle, "h0").0, steps(&battle, "h1").0), (2, 0));
    passes(&mut battle, tune.sink_ticks * 9);
    assert_eq!(steps(&battle, "h0"), (2, 2), "it stops at the bottom");
    order(&mut battle, "h0", BattleActionKind::Attack, None, Some("boss"));
    passes(&mut battle, tune.float_ticks + 1);
    assert_eq!(steps(&battle, "h0").0, 0);
}

#[test]
fn a_blow_reaches_it_only_from_the_bottom() {
    let (mut battle, tune) = (under(4, 0), b().boss_stages);
    assert_eq!(hits(&mut battle, "h0"), 0);
    guards(&mut battle, "h0");
    passes(&mut battle, tune.sink_ticks);
    assert_eq!(hits(&mut battle, "h0"), 0, "half way");
    guards(&mut battle, "h0");
    passes(&mut battle, tune.sink_ticks * 2);
    assert!(hits(&mut battle, "h0") > 0);
    let open = battle.trial.as_ref().unwrap().open.as_ref().unwrap();
    assert_eq!(open.done, 1.0, "and only that one counts");
}

#[test]
fn enough_blows_from_the_bottom_bring_everybody_up_and_drain_it() {
    for n in [1, 4] {
        let (mut battle, tune) = (under(n, 1), b().boss_stages);
        let mut events = Vec::new();
        for k in 0..if n == 1 { tune.lone_deep_blows as usize } else { n } {
            let hero = format!("h{}", k % n);
            guards(&mut battle, &hero);
            passes(&mut battle, tune.sink_ticks * 3);
            assert!(battle.open_trial().is_some());
            events.extend(order(&mut battle, &hero, BattleActionKind::Attack, None, Some("boss")));
        }
        events.extend(wait(&mut battle, |b| b.open_trial().is_none()));
        assert_eq!((said(&events, "trial_answered"), deep(&battle)), (1, 0), "{n} heroes");
        assert!(trials::depth_on(&battle.fighters[at(&battle, "h0")].statuses).is_none());
    }
}

#[test]
fn when_the_breath_runs_out_everybody_pays_guard_or_no_guard() {
    let (mut battle, tune) = (under(4, 0), b().boss_stages);
    guards(&mut battle, "h0");
    let was: Vec<i32> = ["h0", "h1"].map(|h| battle.fighters[at(&battle, h)].hp).to_vec();
    passes(&mut battle, tune.air_ticks + 1);
    assert!(battle.open_trial().is_none());
    for (h, was) in ["h0", "h1"].into_iter().zip(was) {
        let f = &battle.fighters[at(&battle, h)];
        assert!(f64::from(was - f.hp) >= tune.drown_hit * f64::from(f.max_hp) - 1.0, "{h}");
    }
}

#[test]
fn every_bar_runs_slow_and_the_water_waits() {
    let filled = |battle: &mut Battle, who: &str| {
        let i = at(battle, who);
        let f = &mut battle.fighters[i];
        (f.gauge, f.braced, f.channel, f.speed_stat) = (0.0, false, None, 50);
        battle.tick();
        battle.fighters[i].gauge
    };
    for who in ["h2", "boss"] {
        let mut battle = under(4, 2);
        let slow = filled(&mut battle, who);
        battle.trial.as_mut().unwrap().open = None;
        let share = slow / filled(&mut battle, who);
        assert!((share - b().boss_stages.under_slow).abs() < 1e-6, "{who}: {share}");
    }
    let mut battle = under(4, 2);
    for h in ["h0", "h1", "h2", "h3"] {
        guards(&mut battle, h);
    }
    passes(&mut battle, b().boss_stages.water_ebb_ticks * 2);
    assert_eq!(deep(&battle), 2, "a guard is for sinking here");
}

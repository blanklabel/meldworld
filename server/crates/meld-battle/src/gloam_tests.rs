use super::stages_tests::*;
use super::trial::tests::*;
use super::*;
use meld_proto::trials::{self, Watch};

const IT: &str = "gloamhound";

fn it(n: usize) -> Battle {
    quiet(facing(IT, party(n), &b()))
}

fn shades(battle: &Battle) -> Vec<String> {
    battle.kept().into_iter().map(|i| battle.fighters[i].combatant_id.clone()).collect()
}

fn dark(battle: &Battle) -> usize {
    trials::built_on(&battle.fighters[at(battle, "boss")].statuses)
}

fn among(n: usize) -> Battle {
    let mut battle = brought_to(it(n), 0.7, "2");
    opens(&mut battle, Watch::Among);
    battle
}

fn hunting(n: usize) -> Battle {
    let mut battle = brought_to(it(n), 0.4, "3");
    opens(&mut battle, Watch::Prey);
    battle
}

/// Its Shades are gone, so it comes once.
fn alone_in_the_dark(n: usize) -> Battle {
    let mut battle = hunting(n);
    let up = battle.kept();
    up.into_iter().for_each(|i| drop(battle.fall(i)));
    battle
}

fn eyes(battle: &Battle) -> String {
    wearing(battle, trials::BARE_TOKEN)[0].clone()
}

#[test]
fn each_stage_has_its_own_move_and_it_fights_on_through_all_of_them() {
    let mut battle = it(4);
    for (n, watch) in [("1", Watch::Body), ("2", Watch::Among), ("3", Watch::Prey)] {
        wait(&mut battle, |b| stage(b).as_deref() == Some(n) && b.open_trial().is_some());
        let t = battle.open_trial().unwrap();
        assert_eq!((t.watch, t.mode), (watch, trials::Mode::Acts));
    }
}

#[test]
fn a_shade_comes_every_few_turns_until_enough_stand_by_it() {
    let mut battle = it(4);
    battle.trial.as_mut().unwrap().next_at = u64::MAX;
    let boss = at(&battle, "boss");
    let tune = b().boss_stages;
    for turn in 1..=20 {
        battle.fighters[boss].gauge = 1.0;
        battle.tick();
        let want = (turn / tune.shade_every_turns as usize).min(tune.shades_most);
        assert_eq!((shades(&battle).len(), dark(&battle)), (want, want), "turn {turn}");
    }
}

#[test]
fn each_shade_is_a_step_of_power_to_what_it_casts_and_to_nothing_else() {
    let mut battle = hunting(4);
    let (boss, n) = (at(&battle, "boss"), battle.built());
    assert!(n > 0);
    battle.active_actor = Some(boss);
    assert_eq!(battle.built_power(boss), 1.0, "a plain blow is as it was");
    battle.casts(true);
    assert_eq!(battle.built_power(boss), 1.0 + n as f64 * b().boss_stages.built_per_step);
}

#[test]
fn its_shades_stay_when_its_move_is_missed_and_fall_when_it_is_answered() {
    let mut battle = it(4);
    battle.tick();
    let first = shades(&battle);
    assert_eq!(first.len(), 2);
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_missed"), 1);
    assert_eq!(shades(&battle), first);
    opens(&mut battle, Watch::Body);
    let now = shades(&battle);
    assert!(first.iter().all(|s| now.contains(s)), "{now:?}");
    for id in &now {
        let i = at(&battle, id);
        battle.fall(i);
    }
    let events = battle.tick();
    assert_eq!((said(&events, "trial_answered"), dark(&battle)), (1, 0));
}

#[test]
fn all_of_them_fall_with_it() {
    let mut battle = hunting(4);
    assert!(!shades(&battle).is_empty());
    let boss = at(&battle, "boss");
    battle.fall(boss);
    assert!(shades(&battle).is_empty());
}

#[test]
fn a_blow_at_the_red_eyes_finds_it_and_moves_it() {
    let mut battle = among(2);
    assert_eq!(shades(&battle).len(), 3);
    let (boss, was) = (at(&battle, "boss"), eyes(&battle));
    let hp = battle.fighters[boss].hp;
    cut(&mut battle, "h0", &was);
    let share = f64::from(battle.fighters[boss].max_hp) * b().boss_stages.eyes_hit;
    assert_eq!(f64::from(hp - battle.fighters[boss].hp), share);
    let now = eyes(&battle);
    assert_ne!(now, was);
    assert_eq!(said(&cut(&mut battle, "h1", &now), "trial_answered"), 1);
}

#[test]
fn a_blow_at_any_other_eyes_or_at_its_empty_place_is_bitten_back() {
    let mut battle = among(2);
    let boss = at(&battle, "boss");
    let real = eyes(&battle);
    let wrong = shades(&battle).into_iter().find(|s| *s != real).unwrap();
    let bite = f64::from(battle.fighters[0].max_hp) * b().boss_stages.eyes_bite;
    for at_what in [wrong.as_str(), "boss"] {
        let (it, me) = (battle.fighters[boss].hp, battle.fighters[0].hp);
        cut(&mut battle, "h0", at_what);
        assert_eq!(battle.fighters[boss].hp, it, "{at_what}");
        assert_eq!(f64::from(me - battle.fighters[0].hp), bite, "{at_what}");
    }
    assert!(battle.open_trial().is_some());
}

#[test]
fn it_does_not_stay_in_one_place_for_long() {
    let mut battle = among(2);
    let was = eyes(&battle);
    let from = battle.tick_count;
    wait(&mut battle, |b| eyes(b) != was);
    assert_eq!(battle.tick_count - from, b().boss_stages.eyes_move_ticks);
}

#[test]
fn it_hangs_from_a_guard_and_everybody_can_reach_it() {
    let mut battle = alone_in_the_dark(4);
    let prey = marked(&battle).unwrap();
    defend(&mut battle, &prey);
    let events = wait(&mut battle, |b| b.hangs());
    assert_eq!(said(&events, trials::CAUGHT_STATUS), 1);
    assert_eq!((marked(&battle), wearing(&battle, trials::HOLD_TOKEN)), (None, vec!["boss".to_string()]));
    let boss = at(&battle, "boss");
    let more = battle.trial_damage_mult(boss);
    assert_eq!(more, b().boss_trials.open_damage_mult);
    let gauge = battle.fighters[boss].gauge;
    battle.tick();
    assert_eq!(battle.fighters[boss].gauge, gauge, "it did something with its teeth full");
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_answered"), 1);
}

#[test]
fn with_no_guard_up_it_eats() {
    let mut battle = alone_in_the_dark(4);
    let prey = at(&battle, &marked(&battle).unwrap());
    let hp = battle.fighters[prey].hp;
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!((said(&events, "trial_missed"), said(&events, trials::CAUGHT_STATUS)), (1, 0));
    let bite = f64::from(battle.fighters[prey].max_hp) * b().boss_stages.bite_hit;
    assert_eq!(f64::from(hp - battle.fighters[prey].hp), bite);
}

#[test]
fn each_shade_still_up_is_another_bite() {
    for put_down in 0..=2 {
        let mut battle = hunting(4);
        let up = battle.kept();
        assert!(up.len() >= 2);
        for i in &up[..put_down] {
            battle.fall(*i);
        }
        let mut seen = Vec::new();
        while battle.open_trial().is_some() {
            if let Some(prey) = marked(&battle).filter(|p| seen.last() != Some(p)) {
                defend(&mut battle, &prey);
                seen.push(prey);
            }
            let boss = at(&battle, "boss");
            battle.fighters.iter_mut().enumerate().filter(|(n, _)| *n != boss).for_each(|(_, f)| f.gauge = 0.0);
            battle.tick();
        }
        assert_eq!(seen.len(), 1 + up.len() - put_down, "{seen:?}");
        assert_eq!(dark(&battle), 0, "caught every time, it lost the dark");
    }
}

#[test]
fn a_hero_alone_can_answer_all_three() {
    let mut battle = it(1);
    battle.tick();
    let long = battle.trial.as_ref().unwrap().open.as_ref().unwrap().ends_at - battle.tick_count;
    assert!(long > b().boss_trials.window_ticks, "two Shades, and nobody to share them with");

    let mut battle = among(1);
    let first = eyes(&battle);
    cut(&mut battle, "h0", &first);
    let next = eyes(&battle);
    assert_eq!(said(&cut(&mut battle, "h0", &next), "trial_answered"), 1);

    let mut battle = hunting(1);
    let mut events = Vec::new();
    while battle.open_trial().is_some() {
        if marked(&battle).is_some() && wearing(&battle, trials::GUARD_TOKEN).is_empty() {
            defend(&mut battle, "h0");
        }
        battle.fighters[0].gauge = 0.0;
        events.extend(battle.tick());
    }
    assert_eq!(said(&events, "trial_answered"), 1);
}

#[test]
fn a_hero_who_cannot_answer_is_not_its_prey() {
    let mut battle = alone_in_the_dark(2);
    let prey = marked(&battle).unwrap();
    let i = at(&battle, &prey);
    battle.fall(i);
    battle.tick();
    let next = marked(&battle);
    assert!(next.is_some() && next != Some(prey), "{next:?}");
}

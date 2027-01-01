use super::stages_tests::*;
use super::trial::tests::*;
use super::*;
use meld_proto::trials::{self, Watch};

fn it(n: usize) -> Battle {
    quiet(facing("rustfang", party(n), &b()))
}

fn wears(battle: &Battle) -> usize {
    trials::built_on(&battle.fighters[at(battle, "boss")].statuses)
}

fn in_pieces(n: usize) -> Battle {
    let mut battle = brought_to(it(n), 0.7, "2");
    opens(&mut battle, Watch::Reach);
    battle
}

fn patched(n: usize, plates: usize) -> Battle {
    let mut battle = brought_to(it(n), 0.4, "3");
    battle.trial.as_mut().unwrap().stages.kept.plates = plates;
    opens(&mut battle, Watch::Patched);
    battle
}

fn until_it_reaches(battle: &mut Battle) {
    wait(battle, |b| b.arm_is_out());
}

fn hp(battle: &Battle, id: &str) -> i32 {
    battle.fighters[at(battle, id)].hp
}

#[test]
fn each_stage_has_its_own_move_and_it_fights_on_through_all_of_them() {
    let mut battle = it(4);
    for (n, watch) in [("1", Watch::Plates), ("2", Watch::Reach), ("3", Watch::Patched)] {
        wait(&mut battle, |b| stage(b).as_deref() == Some(n) && b.open_trial().is_some());
        let t = battle.open_trial().unwrap();
        assert_eq!((t.watch, t.mode), (watch, trials::Mode::Acts));
    }
}

#[test]
fn it_starts_with_all_its_plates_and_they_come_off_with_the_first_stage() {
    let mut battle = it(4);
    battle.tick();
    assert_eq!(wears(&battle), b().boss_stages.plates_most);
    assert_eq!(wears(&brought_to(it(4), 0.7, "2")), 0);
}

#[test]
fn a_blow_while_its_arm_is_out_keeps_the_plate_from_it() {
    let mut battle = in_pieces(4);
    for n in 0..b().boss_stages.reaches {
        until_it_reaches(&mut battle);
        let before = hp(&battle, "h0");
        strike(&mut battle, "h0");
        assert!(hp(&battle, "h0") >= before, "reach {n} hurt whoever stopped it");
        assert!(!battle.arm_is_out(), "it draws back at once");
        battle.tick();
    }
    assert!(battle.open_trial().is_none());
    assert_eq!(wears(&battle), 0);
}

#[test]
fn a_blow_at_any_other_time_gives_it_the_plate_and_costs_the_striker() {
    let mut battle = in_pieces(4);
    let before = hp(&battle, "h1");
    strike(&mut battle, "h1");
    battle.tick();
    assert!(hp(&battle, "h1") < before);
    assert_eq!(wears(&battle), 1);
    let before = hp(&battle, "h2");
    strike(&mut battle, "h2");
    assert_eq!((hp(&battle, "h2"), wears(&battle)), (before, 1), "a blow already on its way was held against them");
}

#[test]
fn left_alone_it_gets_every_plate_and_the_move_is_missed() {
    let mut battle = in_pieces(2);
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!((said(&events, "trial_missed"), said(&events, trials::PICKED_UP_STATUS)), (1, b().boss_stages.reaches));
    assert_eq!(wears(&battle), b().boss_stages.plates_most);
}

#[test]
fn beaten_into_its_last_stage_it_has_whatever_is_still_on_the_floor() {
    let mut battle = in_pieces(4);
    until_it_reaches(&mut battle);
    strike(&mut battle, "h0");
    battle.tick();
    hurt_to(&mut battle, 0.38);
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_over"), 1);
    assert_eq!(wears(&battle), b().boss_stages.reaches - 1);
}

#[test]
fn beaten_through_the_stage_before_it_reached_at_all_it_has_every_plate() {
    let mut battle = brought_to(it(4), 0.7, "2");
    assert_eq!(battle.trial.as_ref().unwrap().stages.moves, 0);
    hurt_to(&mut battle, 0.01);
    wait(&mut battle, |b| stage(b).as_deref() == Some("3"));
    assert_eq!(wears(&battle), b().boss_stages.plates_most);
}

#[test]
fn each_plate_makes_it_slower_and_harder_and_what_it_casts_worse() {
    let mut battle = in_pieces(4);
    let boss = at(&battle, "boss");
    let at = |battle: &mut Battle, n: usize| {
        battle.trial.as_mut().unwrap().stages.kept.plates = n;
        battle.active_actor = Some(boss);
        battle.casts(true);
        let out = (battle.plates_drag(boss), battle.plates_soften(boss), battle.built_power(boss));
        battle.casts(false);
        out
    };
    let mut last = at(&mut battle, 0);
    assert!(last.0 > 1.0 && last.1 > 1.0 && last.2 == 1.0, "bare it is quick and soft: {last:?}");
    for n in 1..=b().boss_stages.plates_most {
        let now = at(&mut battle, n);
        assert!(now.0 < last.0 && now.1 < last.1 && now.2 > last.2, "{n}: {now:?}");
        last = now;
    }
    assert!(last.0 > 0.5 && last.1 > 0.5);
}

#[test]
fn only_the_plates_it_wears_have_to_be_lifted() {
    for plates in 1..=3 {
        let mut battle = patched(4, plates);
        for h in 0..plates {
            assert!(battle.open_trial().is_some(), "{h} of {plates}");
            let id = format!("h{h}");
            defend(&mut battle, &id);
            strike(&mut battle, &id);
        }
        wait(&mut battle, |b| b.open_trial().is_none());
        assert_eq!(wears(&battle), 0, "answered, it still wears some of {plates}");
    }
}

#[test]
fn with_none_there_is_nothing_to_lift() {
    let mut battle = patched(4, 0);
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_answered"), 1);
}

#[test]
fn in_its_last_stage_it_goes_on_picking_them_up() {
    let mut battle = brought_to(it(4), 0.4, "3");
    battle.trial.as_mut().unwrap().next_at = u64::MAX;
    let boss = at(&battle, "boss");
    let tune = b().boss_stages;
    let had = battle.plates_worn();
    for _ in 0..tune.plate_every_turns * 6 {
        battle.fighters[boss].gauge = 1.0;
        battle.tick();
    }
    assert!(battle.plates_worn() > had);
    assert_eq!(wears(&battle), tune.plates_most);
}

#[test]
fn a_hero_alone_can_do_all_of_it() {
    let mut battle = in_pieces(1);
    for _ in 0..b().boss_stages.reaches {
        until_it_reaches(&mut battle);
        strike(&mut battle, "h0");
        wait(&mut battle, |b| !b.arm_is_out());
    }
    assert!(battle.open_trial().is_none() && wears(&battle) == 0);
    let mut battle = patched(1, 3);
    for _ in 0..b().boss_trials.lone_plates {
        defend(&mut battle, "h0");
        strike(&mut battle, "h0");
    }
    wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(wears(&battle), 0);
}

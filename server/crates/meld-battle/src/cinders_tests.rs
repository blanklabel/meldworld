use super::stages_tests::*;
use super::trial::tests::*;
use super::*;
use meld_proto::trials::{self, Watch};

fn he(n: usize) -> Battle {
    quiet(facing("pyrewarden", party(n), &b()))
}

fn cinders(battle: &Battle) -> usize {
    trials::built_on(&battle.fighters[at(battle, "boss")].statuses)
}

fn passed(n: usize) -> Battle {
    let mut battle = brought_to(he(n), 0.7, "2");
    opens(&mut battle, Watch::Passed);
    battle
}

fn both(n: usize) -> Battle {
    let mut battle = brought_to(he(n), 0.4, "3");
    opens(&mut battle, Watch::Both);
    battle
}

fn hp(battle: &Battle, id: &str) -> i32 {
    battle.fighters[at(battle, id)].hp
}

fn another(battle: &Battle) -> String {
    let burning = marked(battle);
    (0..4).map(|n| format!("h{n}")).find(|h| Some(h) != burning.as_ref()).unwrap()
}

#[test]
fn each_stage_has_its_own_move_and_he_fights_on_through_all_of_them() {
    let mut battle = he(4);
    for (n, watch) in [("1", Watch::RefrainStrikes), ("2", Watch::Passed), ("3", Watch::Both)] {
        wait(&mut battle, |b| stage(b).as_deref() == Some(n) && b.open_trial().is_some());
        let t = battle.open_trial().unwrap();
        assert_eq!((t.watch, t.mode), (watch, trials::Mode::Acts));
    }
}

#[test]
fn each_blow_that_feeds_him_throws_off_a_cinder() {
    let mut battle = he(4);
    opens(&mut battle, Watch::RefrainStrikes);
    for (n, h) in ["h0", "h1", "h2"].into_iter().enumerate() {
        strike(&mut battle, h);
        battle.tick();
        assert_eq!(cinders(&battle), n + 1);
    }
    let one = battle.kept()[0];
    battle.fall(one);
    battle.tick();
    assert_eq!(cinders(&battle), 2, "one put down is a step of power less");
}

#[test]
fn a_guard_sends_the_fire_on_and_it_goes_out_when_nobody_was_burned() {
    let mut battle = passed(4);
    let mut events = Vec::new();
    for _ in 0..b().boss_stages.fire_jumps {
        let on = marked(&battle).expect("it is on somebody");
        events.extend(defend(&mut battle, &on));
        assert_ne!(marked(&battle), Some(on));
    }
    events.extend(wait(&mut battle, |b| b.open_trial().is_none()));
    assert_eq!((said(&events, "trial_answered"), cinders(&battle)), (1, 0));
}

#[test]
fn left_on_a_hero_it_burns_them_and_a_cinder_drops() {
    let mut battle = passed(4);
    let on = marked(&battle).unwrap();
    let before = hp(&battle, &on);
    wait(&mut battle, |b| marked(b).as_ref() != Some(&on));
    assert!(hp(&battle, &on) < before);
    battle.tick();
    assert_eq!(cinders(&battle), 1);
}

#[test]
fn a_blow_from_whoever_holds_it_gives_it_back_and_from_anybody_else_does_not() {
    let mut battle = passed(4);
    let friend = another(&battle);
    let before = hp(&battle, &friend);
    strike(&mut battle, &friend);
    battle.tick();
    assert_eq!((hp(&battle, &friend), cinders(&battle)), (before, 0));
    let on = marked(&battle).unwrap();
    let before = hp(&battle, &on);
    strike(&mut battle, &on);
    battle.tick();
    assert!(hp(&battle, &on) < before && cinders(&battle) == 1);
}

#[test]
fn his_core_is_bare_while_his_fire_is_out() {
    let mut battle = passed(4);
    let boss = at(&battle, "boss");
    let out = battle.trial_damage_mult(boss);
    battle.trial.as_mut().unwrap().open = None;
    assert!(out > battle.trial_damage_mult(boss));
}

#[test]
fn only_the_hero_who_burns_as_he_does_can_bring_him_down() {
    let mut battle = both(4);
    let friend = another(&battle);
    let before = hp(&battle, &friend);
    strike(&mut battle, &friend);
    battle.tick();
    assert!(hp(&battle, &friend) < before && cinders(&battle) == 1);
    let on = marked(&battle).unwrap();
    let mut events = Vec::new();
    for _ in 0..b().boss_stages.both_blows {
        assert!(battle.open_trial().is_some());
        events.extend(strike(&mut battle, &on));
        events.extend(battle.tick());
    }
    for _ in 0..b().boss_stages.both_others_ask {
        assert!(battle.open_trial().is_some(), "somebody else's blow asked for more");
        events.extend(strike(&mut battle, &on));
        events.extend(battle.tick());
    }
    assert_eq!(said(&events, "trial_answered"), 1);
}

#[test]
fn a_hero_alone_can_do_all_of_it_and_not_by_striking_all_the_while() {
    let mut battle = passed(1);
    let mut events = Vec::new();
    for _ in 0..b().boss_stages.fire_jumps {
        events.extend(defend(&mut battle, "h0"));
        battle.tick();
    }
    events.extend(wait(&mut battle, |b| b.open_trial().is_none()));
    assert_eq!(said(&events, "trial_answered"), 1);
    let mut battle = both(1);
    for _ in 0..4 {
        strike(&mut battle, "h0");
    }
    assert!(battle.open_trial().is_some());
    let mut events = Vec::new();
    for _ in 0..b().boss_stages.lone_both_blows {
        events.extend(defend(&mut battle, "h0"));
        events.extend(strike(&mut battle, "h0"));
    }
    events.extend(wait(&mut battle, |b| b.open_trial().is_none()));
    assert_eq!(said(&events, "trial_answered"), 1);
}

#[test]
fn with_one_friend_left_he_wants_a_guard_before_each_blow() {
    let mut battle = both(2);
    let on = marked(&battle).unwrap();
    for _ in 0..4 {
        strike(&mut battle, &on);
    }
    assert!(battle.open_trial().is_some());
    let mut events = Vec::new();
    for _ in 0..b().boss_stages.lone_both_blows {
        events.extend(defend(&mut battle, &on));
        events.extend(strike(&mut battle, &on));
    }
    events.extend(battle.tick());
    assert_eq!(said(&events, "trial_answered"), 1);
}

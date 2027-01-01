use super::stages_tests::*;
use super::trial::tests::*;
use super::*;
use meld_proto::statuses::LATE_TOKEN;
use meld_proto::trials::{self, Watch};

fn him(n: usize) -> Battle {
    let mut battle = quiet(facing("ometus", party(n), &b()));
    battle.tick();
    battle
}

fn hp(battle: &Battle, id: &str) -> i32 {
    battle.fighters[at(battle, id)].hp
}

fn in_him(n: usize, share: f64, stage: &str, watch: Watch) -> Battle {
    let mut battle = him(n);
    battle.trial.as_mut().unwrap().open = None;
    let mut battle = brought_to(battle, share, stage);
    opens(&mut battle, watch);
    battle
}

fn guards(battle: &mut Battle, hero: &str) -> Vec<Event> {
    let i = at(battle, hero);
    battle.fighters[i].gauge = 1.0;
    order(battle, hero, BattleActionKind::Defend, None, None)
}

fn late(battle: &Battle, hero: &str) -> bool {
    token(battle, hero, LATE_TOKEN).is_some()
}

fn lit(battle: &Battle) -> bool {
    token(battle, "boss", trials::HOLD_TOKEN).is_some()
}

#[test]
fn each_of_his_moves_has_a_stage() {
    let mut battle = him(4);
    battle.fighters.iter_mut().for_each(|f| (f.hp, f.max_hp) = (f.hp * 50, f.max_hp * 50));
    for (n, watch) in [("1", Watch::Echo), ("2", Watch::Signals), ("3", Watch::Pods), ("4", Watch::Feed), ("5", Watch::Overdue), ("6", Watch::Replays)] {
        let share = 1.0 - (n.parse::<f64>().unwrap() - 1.0) / 6.0 - 0.01;
        battle.trial.as_mut().unwrap().open = None;
        battle = brought_to(battle, share, n);
        opens(&mut battle, watch);
        let usual = match watch {
            Watch::Signals => b().boss_trials.signals_window_ticks,
            Watch::Pods => b().boss_trials.pods_window_ticks,
            Watch::Feed => b().boss_trials.feed_window_ticks,
            _ => continue,
        };
        let o = battle.opened().unwrap();
        assert!(o.ends_at - o.began_at < usual, "{watch:?} is quicker than it was");
    }
}

#[test]
fn a_shade_that_beats_them_stays_and_one_that_is_solved_goes() {
    let mut battle = in_him(2, 0.8, "2", Watch::Signals);
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_missed"), 1);
    assert_eq!(trials::shades_on(&battle.fighters[at(&battle, "boss")].statuses).collect::<Vec<_>>(), ["termina"]);
    assert_eq!(battle.built(), 1);
    opens(&mut battle, Watch::Signals);
    while battle.open_trial().is_some() {
        let marked = battle.fighters.iter().find(|f| f.statuses.iter().any(|s| s == trials::MARK_TOKEN)).map(|f| f.combatant_id.clone());
        guards(&mut battle, &marked.expect("a light"));
        battle.tick();
    }
    assert_eq!(battle.built(), 0);
}

#[test]
fn a_guard_meets_one_of_his_hours_and_is_spent_on_it() {
    let mut battle = in_him(2, 0.3, "5", Watch::Overdue);
    assert!(late(&battle, "h0") && late(&battle, "h1"));
    guards(&mut battle, "h0");
    guards(&mut battle, "h1");
    let was = hp(&battle, "h0");
    wait(&mut battle, |b| hp(b, "h0") < was);
    let met = was - hp(&battle, "h0");
    assert!(late(&battle, "h0"), "the next is already on its way");
    let was = hp(&battle, "h0");
    wait(&mut battle, |b| hp(b, "h0") < was);
    assert!(was - hp(&battle, "h0") > met * 3, "the guard was spent");
}

#[test]
fn every_hour_met_leaves_him_open() {
    for n in [1, 2, 4] {
        let mut battle = in_him(n, 0.3, "5", Watch::Overdue);
        let mut events = Vec::new();
        while battle.open_trial().is_some() {
            for k in 0..n {
                let hero = format!("h{k}");
                if token(&battle, &hero, trials::GUARD_TOKEN).is_none() && late(&battle, &hero) {
                    events.extend(guards(&mut battle, &hero));
                }
            }
            events.extend(battle.tick());
        }
        assert_eq!(said(&events, "trial_answered"), 1, "{n} of them");
        assert!(!late(&battle, "h0"));
    }
}

#[test]
fn an_hour_nobody_is_left_to_meet_is_not_answered() {
    let mut battle = in_him(2, 0.3, "5", Watch::Overdue);
    battle.fighters.iter_mut().filter(|f| f.kind == CombatantKind::Player).for_each(|f| f.alive = false);
    let events = battle.tick();
    assert_eq!(said(&events, "trial_answered"), 0);
}

#[test]
fn what_is_done_while_they_are_lit_comes_back_to_whoever_did_it() {
    let mut battle = in_him(2, 0.15, "6", Watch::Replays);
    assert!(lit(&battle));
    strike(&mut battle, "h0");
    guards(&mut battle, "h1");
    wait(&mut battle, |b| !lit(b));
    assert_eq!(trials::owes_on(&battle.fighters[at(&battle, "h0")].statuses), 1);
    assert_eq!(trials::owes_on(&battle.fighters[at(&battle, "h1")].statuses), 0);
    let (h0, h1) = (hp(&battle, "h0"), hp(&battle, "h1"));
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert!(hp(&battle, "h0") < h0);
    assert_eq!(hp(&battle, "h1"), h1);
    assert_eq!(said(&events, "trial_answered"), 0);
}

#[test]
fn whoever_struck_and_then_guards_leaves_him_open() {
    for n in [1, 2, 4] {
        let mut battle = in_him(n, 0.15, "6", Watch::Replays);
        (0..n).for_each(|k| drop(strike(&mut battle, &format!("h{k}"))));
        wait(&mut battle, |b| !lit(b));
        (0..n).for_each(|k| drop(guards(&mut battle, &format!("h{k}"))));
        let events = wait(&mut battle, |b| b.open_trial().is_none());
        assert_eq!(said(&events, "trial_answered"), 1, "{n} of them");
    }
}

#[test]
fn nothing_done_is_nothing_answered() {
    let mut battle = in_him(2, 0.15, "6", Watch::Replays);
    guards(&mut battle, "h0");
    guards(&mut battle, "h1");
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_answered"), 0);
}

#[test]
fn he_has_not_fallen_the_first_time_and_has_the_second() {
    let mut battle = in_him(2, 0.15, "6", Watch::Replays);
    battle.trial.as_mut().unwrap().open = None;
    let boss = at(&battle, "boss");
    let stood = battle.trial.as_ref().unwrap().stages.hours.stood();
    assert!(stood > 1);
    battle.apply_damage(boss, 1_000_000);
    assert_eq!(hp(&battle, "boss"), 1);
    let events = wait(&mut battle, |b| token(b, "boss", trials::STAGE_TOKEN).as_deref() == Some("7"));
    assert_eq!(said(&events, trials::NOT_FALLEN_STATUS), 1);
    assert_eq!(hp(&battle, "boss"), stood);
    opens(&mut battle, Watch::Echo);
    battle.trial.as_mut().unwrap().open = None;
    opens(&mut battle, Watch::Replays);
    battle.apply_damage(boss, 1_000_000);
    assert!(battle.fighters[boss].fade.is_some() || !battle.fighters[boss].alive);
}

#[test]
fn he_cannot_be_hurried_past_his_last_two_stages() {
    let mut battle = him(4);
    battle.trial.as_mut().unwrap().open = None;
    let mut battle = brought_to(battle, 0.15, "6");
    let boss = at(&battle, "boss");
    for (stage, watch) in [("6", Watch::Replays), ("7", Watch::Echo)] {
        wait(&mut battle, |b| token(b, "boss", trials::STAGE_TOKEN).as_deref() == Some(stage));
        battle.tick();
        battle.apply_damage(boss, 1_000_000);
        assert_eq!(hp(&battle, "boss"), 1, "stage {stage}");
        let _ = wait(&mut battle, |b| {
            assert!(b.fighters[at(b, "boss")].alive, "stage {stage}");
            b.open_trial().is_some()
        });
        assert_eq!(battle.opened().unwrap().row.watch, watch);
        assert_eq!(token(&battle, "boss", trials::STAGE_TOKEN).as_deref(), Some(stage));
        if stage == "6" {
            let _ = wait(&mut battle, |b| b.open_trial().is_none());
        }
    }
    battle.tick();
    battle.apply_damage(boss, 1_000_000);
    assert!(battle.fighters[boss].fade.is_some() || !battle.fighters[boss].alive);
}

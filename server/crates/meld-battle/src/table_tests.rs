use super::stages_tests::*;
use super::trial::tests::*;
use super::*;
use meld_proto::trials::{self, Watch, CUP, KNIFE, PLATE, VELVETMAW};

fn him(n: usize) -> Battle {
    let mut battle = quiet(facing("slake", party(n), &b()));
    battle.tick();
    battle
}

fn hp(battle: &Battle, id: &str) -> i32 {
    battle.fighters[at(battle, id)].hp
}

fn bill(battle: &Battle, id: &str) -> usize {
    trials::bill_on(&battle.fighters[at(battle, id)].statuses)
}

fn in_him(n: usize, share: f64, stage: &str, watch: Watch) -> Battle {
    let mut battle = him(n);
    battle.trial.as_mut().unwrap().open = None;
    let mut battle = brought_to(battle, share, stage);
    opens(&mut battle, watch);
    battle
}

/// The dish in front of `hero`, as what.
fn dish(battle: &mut Battle, hero: &str, what: &str) -> String {
    let of = format!("{}{hero}", trials::FOR_TOKEN);
    let f = battle.fighters.iter().find(|f| f.alive && f.statuses.contains(&of)).expect("a dish");
    let (id, body) = (f.combatant_id.clone(), at(battle, &f.combatant_id.clone()));
    battle.trial.as_mut().unwrap().stages.table.becomes(body, what);
    id
}

fn eats(battle: &mut Battle, hero: &str, what: &str) -> Vec<Event> {
    let it = dish(battle, hero, what);
    order(battle, hero, BattleActionKind::Attack, None, Some(&it))
}

fn shows(battle: &Battle) -> Option<String> {
    token(battle, "boss", trials::SHOWS_TOKEN)
}

/// Until what he is doing counts.
fn counts(battle: &mut Battle) -> String {
    wait(battle, |b| token(b, "boss", trials::HOLD_TOKEN).is_some());
    shows(battle).unwrap()
}

/// The same as he is doing, or not.
fn does(battle: &mut Battle, hero: &str, same: bool) -> Vec<Event> {
    match (counts(battle).as_str(), same) {
        (KNIFE, true) | (PLATE, false) => strike(battle, hero),
        (PLATE, true) | (KNIFE, false) => {
            let i = at(battle, hero);
            battle.fighters[i].gauge = 1.0;
            order(battle, hero, BattleActionKind::Defend, None, None)
        }
        (CUP, true) => order(battle, hero, BattleActionKind::Item, Some("hearth_draught"), Some(hero)),
        _ => strike(battle, hero),
    }
}

#[test]
fn each_of_his_moves_has_a_stage() {
    let mut battle = him(4);
    battle.fighters.iter_mut().for_each(|f| (f.hp, f.max_hp) = (f.hp * 50, f.max_hp * 50));
    for (n, watch) in [("1", Watch::Feed), ("2", Watch::Dishes), ("3", Watch::Marked), ("4", Watch::Mimic), ("5", Watch::Bill)] {
        wait(&mut battle, |b| stage(b).as_deref() == Some(n) && b.open_trial().is_some_and(|t| t.watch == watch));
    }
}

#[test]
fn a_dish_is_as_good_as_it_looks_and_goes_on_the_bill() {
    let mut battle = in_him(4, 0.8, "2", Watch::Dishes);
    let i = at(&battle, "h0");
    battle.fighters[i].hp = 100;
    eats(&mut battle, "h0", trials::ROAST);
    assert_eq!(hp(&battle, "h0"), battle.fighters[i].max_hp);
    let j = at(&battle, "h1");
    battle.fighters[j].adrenaline_max = 100;
    eats(&mut battle, "h1", trials::GOBLET);
    assert_eq!((battle.fighters[j].gauge, battle.fighters[j].adrenaline), (1.0, 100));
    eats(&mut battle, "h2", trials::SWEET);
    assert_eq!((bill(&battle, "h0"), bill(&battle, "h1"), bill(&battle, "h2"), bill(&battle, "h3")), (1, 1, 1, 0));
    assert_eq!(battle.built(), 3, "and each is a step of power for him");
    let dealt = |battle: &mut Battle| {
        let before = hp(battle, "boss");
        strike(battle, "h2");
        before - hp(battle, "boss")
    };
    let (doubled, plain) = (dealt(&mut battle), dealt(&mut battle));
    assert!(doubled as f64 > plain as f64 * 1.7, "{doubled} against {plain}");
}

#[test]
fn a_table_cleared_because_they_all_went_down_is_no_answer() {
    let mut battle = in_him(4, 0.8, "2", Watch::Dishes);
    for k in 0..4 {
        let i = at(&battle, &format!("h{k}"));
        battle.fighters[i].alive = false;
    }
    let events = battle.tick();
    assert_eq!(said(&events, "trial_answered"), 0);
}

#[test]
fn what_is_sent_back_by_everybody_leaves_him_open() {
    for n in [1usize, 4] {
        let mut battle = in_him(n, 0.8, "2", Watch::Dishes);
        let mut events = Vec::new();
        for turn in 0..n.max(2) {
            events.extend(defend(&mut battle, &format!("h{}", turn % n)));
        }
        events.extend(battle.tick());
        assert_eq!(said(&events, "trial_answered"), 1, "{n}");
        assert!((0..n).all(|k| bill(&battle, &format!("h{k}")) == 0));
    }
}

#[test]
fn one_taken_and_he_is_not_left_open_but_nobody_is_hurt_for_it() {
    let mut battle = in_him(4, 0.8, "2", Watch::Dishes);
    eats(&mut battle, "h0", trials::SWEET);
    let before: Vec<i32> = (0..4).map(|k| hp(&battle, &format!("h{k}"))).collect();
    let mut events = Vec::new();
    for h in ["h1", "h2", "h3"] {
        events.extend(defend(&mut battle, h));
    }
    assert_eq!((said(&events, "trial_answered"), said(&events, "trial_missed")), (0, 1));
    assert_eq!(before, (0..4).map(|k| hp(&battle, &format!("h{k}"))).collect::<Vec<_>>());
    assert!(token(&battle, "boss", trials::GRUDGE_TOKEN).is_none());
}

#[test]
fn a_dish_left_to_go_cold_costs_whoever_it_was_for() {
    let mut battle = in_him(4, 0.8, "2", Watch::Dishes);
    defend(&mut battle, "h0");
    let before = (hp(&battle, "h0"), hp(&battle, "h1"));
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_missed"), 1);
    assert!(hp(&battle, "h0") == before.0 && hp(&battle, "h1") < before.1);
    assert_eq!(battle.built(), 3, "he has what nobody else did");
}

#[test]
fn no_blow_at_everybody_takes_a_dish_or_breaks_one() {
    let mut battle = in_him(4, 0.8, "2", Watch::Dishes);
    let up = battle.fighters.iter().filter(|f| f.alive && f.statuses.iter().any(|s| s.starts_with(trials::FOR_TOKEN))).count();
    for h in ["h0", "h1"] {
        order(&mut battle, h, BattleActionKind::Item, Some("caltrops"), None);
    }
    let left = battle.fighters.iter().filter(|f| f.alive && f.statuses.iter().any(|s| s.starts_with(trials::FOR_TOKEN))).count();
    assert_eq!((up, left), (4, 4));
}

#[test]
fn velvetmaw_brings_him_more_until_she_is_put_down() {
    let mut battle = in_him(4, 0.8, "2", Watch::Dishes);
    let her = battle.fighters.iter().position(|f| f.alive && f.monster_kind.as_deref() == Some(VELVETMAW)).unwrap();
    for h in ["h0", "h1", "h2", "h3"] {
        defend(&mut battle, h);
    }
    battle.tick();
    assert_eq!(battle.built(), 0, "sent back, and he starts again");
    let i = at(&battle, "boss");
    let mut events = Vec::new();
    (0..b().boss_stages.serves_every_turns).for_each(|_| battle.is_waited_on(i, &mut events));
    assert_eq!((battle.built(), said(&events, trials::SERVED_STATUS)), (1, 1));
    battle.fall(her);
    (0..20).for_each(|_| battle.is_waited_on(i, &mut events));
    assert_eq!(battle.built(), 1);
}

#[test]
fn the_chair_is_for_whoever_has_had_the_most() {
    let mut battle = him(4);
    battle.trial.as_mut().unwrap().open = None;
    for (h, n) in [("h1", 1), ("h2", 2)] {
        let i = at(&battle, h);
        battle.trial.as_mut().unwrap().stages.table.charge(i, n);
    }
    let mut battle = brought_to(battle, 0.6, "3");
    opens(&mut battle, Watch::Marked);
    assert_eq!(marked(&battle).as_deref(), Some("h2"));
    wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(bill(&battle, "h2"), 3, "and every course of it goes on the bill");
}

#[test]
fn to_do_as_he_does_is_to_strike_a_friend() {
    let mut battle = in_him(2, 0.45, "4", Watch::Mimic);
    let before = hp(&battle, "h1");
    let events = does(&mut battle, "h0", true);
    assert_eq!(said(&events, trials::COPIED_STATUS), 1);
    assert!(hp(&battle, "h1") < before);
    assert_eq!((bill(&battle, "h0"), bill(&battle, "h1")), (1, 0));
}

#[test]
fn anything_else_three_times_over_is_an_answer() {
    for n in [1usize, 4] {
        let mut battle = in_him(n, 0.45, "4", Watch::Mimic);
        let mut events = Vec::new();
        for beat in 0..b().boss_stages.lead_beats {
            let was = counts(&mut battle);
            events.extend(does(&mut battle, &format!("h{}", beat as usize % n), false));
            events.extend(wait(&mut battle, |b| b.open_trial().is_none() || token(b, "boss", trials::HOLD_TOKEN).is_none()));
            assert_ne!(shows(&battle), Some(was), "never the same twice running");
        }
        assert_eq!(said(&events, "trial_answered"), 1, "{n}");
        assert!((0..n).all(|k| bill(&battle, &format!("h{k}")) == 0));
    }
}

#[test]
fn nobody_sits_it_out() {
    let mut battle = in_him(4, 0.45, "4", Watch::Mimic);
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_missed"), 1);
}

#[test]
fn what_he_is_only_starting_to_do_does_not_count() {
    let mut battle = in_him(4, 0.45, "4", Watch::Mimic);
    let events = match shows(&battle).unwrap().as_str() {
        KNIFE => strike(&mut battle, "h0"),
        PLATE => defend(&mut battle, "h0"),
        _ => order(&mut battle, "h0", BattleActionKind::Item, Some("hearth_draught"), Some("h0")),
    };
    assert_eq!(said(&events, trials::COPIED_STATUS), 0);
}

fn billed(n: usize, had: &[(&str, u32)]) -> Battle {
    let mut battle = him(n);
    battle.trial.as_mut().unwrap().open = None;
    for (h, n) in had {
        let i = at(&battle, h);
        let table = &mut battle.trial.as_mut().unwrap().stages.table;
        if *n == 0 { table.declines(i) } else { table.charge(i, *n) }
    }
    let mut battle = brought_to(battle, 0.3, "5");
    opens(&mut battle, Watch::Bill);
    battle
}

#[test]
fn he_strikes_once_for_everything_they_had_and_a_guard_pays_for_it() {
    let mut battle = billed(4, &[("h0", 3), ("h1", 1), ("h2", 0), ("h3", 0)]);
    let before: Vec<i32> = (0..4).map(|k| hp(&battle, &format!("h{k}"))).collect();
    defend(&mut battle, "h0");
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    let lost = |battle: &Battle, k: usize| f64::from(before[k] - hp(battle, &format!("h{k}"))) / 1000.0;
    let tune = b().boss_stages;
    assert!((lost(&battle, 0) - 3.0 * tune.bill_hit_guarded).abs() < 0.01, "{}", lost(&battle, 0));
    assert!((lost(&battle, 1) - tune.bill_hit).abs() < 0.01);
    assert_eq!((lost(&battle, 2), lost(&battle, 3)), (0.0, 0.0), "nothing to say to them");
    assert_eq!(said(&events, "trial_missed"), 1);
    assert_eq!(bill(&battle, "h0"), 0, "and it is settled");
}

#[test]
fn a_bill_nobody_lives_to_pay_is_not_answered() {
    let mut battle = billed(2, &[("h0", 2), ("h1", 0)]);
    let i = at(&battle, "h0");
    battle.fighters[i].alive = false;
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_answered"), 0);
}

#[test]
fn whoever_sent_nothing_back_pays_for_their_seat() {
    let mut battle = billed(4, &[("h0", 0), ("h1", 2)]);
    assert_eq!([0, 1, 2, 3].map(|k| bill(&battle, &format!("h{k}"))), [0, 2, 1, 1]);
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_answered"), 0);
}

#[test]
fn he_has_nothing_to_say_to_a_party_that_took_nothing_but_only_once() {
    let mut battle = billed(4, &[("h0", 0), ("h1", 0), ("h2", 0), ("h3", 0)]);
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_answered"), 1);
    wait(&mut battle, |b| b.open_trial().is_some());
    assert!((0..4).all(|k| bill(&battle, &format!("h{k}")) == 1), "the second time there is something for everybody");
}

#[test]
fn a_greedy_party_sits_down_with_something_on_the_bill() {
    let mut battle = him(4);
    battle.lay_it_on(2.0);
    battle.tick();
    assert!((0..4).all(|k| bill(&battle, &format!("h{k}")) == 1));
}

#[test]
fn nothing_of_his_is_left_standing() {
    let mut battle = in_him(4, 0.8, "2", Watch::Dishes);
    let i = at(&battle, "boss");
    battle.fall(i);
    battle.tick();
    assert!(!battle.any_enemy_alive());
}

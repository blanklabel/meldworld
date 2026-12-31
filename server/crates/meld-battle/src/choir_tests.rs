use crate::trial::Order;
use super::stages_tests::*;
use super::trial::tests::*;
use super::*;
use meld_proto::trials::{self, Watch};

fn she(n: usize) -> Battle {
    let mut battle = quiet(facing("choirmother", party(n), &b()));
    battle.tick();
    battle
}

fn choir(battle: &Battle) -> Vec<String> {
    battle.kept().into_iter().map(|i| battle.fighters[i].combatant_id.clone()).collect()
}

fn voices(battle: &Battle) -> usize {
    trials::built_on(&battle.fighters[at(battle, "boss")].statuses)
}

fn duet(n: usize) -> Battle {
    let mut battle = brought_to(she(n), 0.7, "2");
    opens(&mut battle, Watch::Duet);
    battle
}

fn verse(n: usize) -> Battle {
    let mut battle = brought_to(she(n), 0.4, "3");
    opens(&mut battle, Watch::Verse);
    battle
}

fn to_its_end(battle: &mut Battle) -> Vec<Event> {
    wait(battle, |b| b.open_trial().is_none())
}

#[test]
fn each_stage_has_its_own_move_and_she_fights_on_through_all_of_them() {
    let mut battle = she(4);
    for (n, watch) in [("1", Watch::Wake), ("2", Watch::Duet), ("3", Watch::Verse)] {
        wait(&mut battle, |b| stage(b).as_deref() == Some(n) && b.open_trial().is_some());
        let t = battle.open_trial().unwrap();
        assert_eq!((t.watch, t.mode, t.turns_the_taken()), (watch, trials::Mode::Acts, false));
    }
}

#[test]
fn her_choir_is_with_her_from_the_start_and_grows_with_her_second_stage() {
    let want = b().boss_stages.choristers;
    let battle = she(4);
    assert_eq!((choir(&battle).len(), voices(&battle)), (want[0], want[0]));
    let mut battle = brought_to(battle, 0.7, "2");
    wait(&mut battle, |b| choir(b).len() == want[1]);
}

#[test]
fn nothing_kills_a_chorister_and_a_blow_quiets_it_for_a_while() {
    let mut battle = she(4);
    let it = choir(&battle)[0].clone();
    let hp = battle.fighters[at(&battle, &it)].hp;
    cut(&mut battle, "h0", &it);
    battle.tick();
    assert_eq!((battle.fighters[at(&battle, &it)].hp, voices(&battle)), (hp, 0));
    assert!(!wearing(&battle, trials::BARE_TOKEN).contains(&it));
    for _ in 0..=b().boss_stages.hush_ticks {
        battle.tick();
    }
    assert_eq!(voices(&battle), 1);
}

#[test]
fn a_focus_that_quiets_a_chorister_goes_on_hurting_her() {
    let mut battle = she(4);
    let it = choir(&battle)[0].clone();
    let h = at(&battle, "h0");
    battle.fighters[h].focus_max = 4;
    order(&mut battle, "h0", BattleActionKind::Skill, Some("cast:gravity_well"), Some(&it));
    let on: Vec<_> = battle.fighters[h].foci.iter().map(|f| f.target_id.clone()).collect();
    assert_eq!(on, [Some("boss".to_string())]);
    assert!(battle.singing().is_empty());
}

#[test]
fn each_turn_of_the_hero_she_has_taken_is_a_voice_she_keeps() {
    let mut battle = duet(4);
    let mark = battle.trial.as_ref().unwrap().open.as_ref().unwrap().mark.unwrap();
    let had = battle.voices();
    battle.fighters[mark].gauge = 1.0;
    battle.tick();
    assert_eq!(battle.voices(), had + 1);
    let (friend, taken) = ((mark + 1) % 4, battle.fighters[mark].combatant_id.clone());
    let events = cut(&mut battle, &format!("h{friend}"), &taken);
    let events = [events, wait(&mut battle, |b| b.open_trial().is_none())].concat();
    assert_eq!(said(&events, "trial_answered"), 1);
    assert_eq!(battle.voices(), 0, "answered, she and all of them have lost their place");
}

#[test]
fn the_verse_is_as_bad_as_whoever_is_still_singing() {
    let hurt = |hush: usize| {
        let mut battle = verse(4);
        wait(&mut battle, |b| b.trial.as_ref().unwrap().open.as_ref().unwrap().ends_at <= b.tick_count + 20);
        let all = battle.kept();
        let until = battle.tick_count + 100;
        battle.trial.as_mut().unwrap().stages.choir.quiet(&all[..hush], until);
        let before = battle.fighters[0].hp;
        let events = to_its_end(&mut battle);
        (before - battle.fighters[0].hp, said(&events, "trial_answered"))
    };
    let costs: Vec<_> = (0..=3).map(hurt).collect();
    assert!(costs.windows(2).all(|w| w[0].0 > w[1].0), "{costs:?}");
    assert_eq!(costs[3], (0, 1));
    assert!(costs[..3].iter().all(|c| c.1 == 0));
}

#[test]
fn a_blow_at_everybody_quiets_them_all_and_for_less_long() {
    let mut battle = verse(4);
    let all = Order { action: BattleActionKind::Skill, skill: Some("purging_light"), item: None, target: None };
    battle.quiet_the_choir(0, &all);
    assert!(battle.singing().is_empty());
    for _ in 0..=b().boss_stages.hush_all_ticks {
        battle.tick();
    }
    assert_eq!(battle.singing().len(), 3);
    battle.quiet_the_choir(0, &all);
    assert_eq!(battle.singing().len(), 3, "it works once in a verse");
}

#[test]
fn a_hero_alone_can_do_all_of_it() {
    let mut battle = duet(1);
    let events = [defend(&mut battle, "h0"), to_its_end(&mut battle)].concat();
    assert_eq!(said(&events, "trial_answered"), 1);
    let mut battle = verse(1);
    let end = battle.trial.as_ref().unwrap().open.as_ref().unwrap().ends_at;
    for (n, it) in choir(&battle).into_iter().enumerate() {
        while battle.tick_count + 45 * (3 - n as u64) < end {
            battle.tick();
        }
        cut(&mut battle, "h0", &it);
    }
    let events = to_its_end(&mut battle);
    assert_eq!(said(&events, "trial_answered"), 1, "three turns are enough to quiet three of them");
}

#[test]
fn she_never_runs_and_they_fall_silent_with_her() {
    let mut battle = brought_to(she(4), 0.3, "3");
    let boss = at(&battle, "boss");
    battle.fighters[boss].flees = true;
    battle.fighters[boss].hp = 1;
    battle.resolve_monster_turn(boss);
    assert!(battle.fighters[boss].alive);
    let mut events = Vec::new();
    battle.fall(boss);
    battle.check_terminal(&mut events);
    assert!(events.iter().any(|e| matches!(e, Event::Ended { outcome: BattleOutcome::Victory })));
}

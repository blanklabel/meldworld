use super::stages_tests::*;
use super::trial::tests::*;
use super::*;
use meld_proto::trials::{self, Mode, Watch};

const IT: &str = "sepulcher";

fn it(n: usize) -> Battle {
    quiet(facing(IT, party(n), &b()))
}

fn haunted(n: usize) -> Battle {
    let mut battle = brought_to(it(n), 0.7, "2");
    opens(&mut battle, Watch::Haunted);
    battle
}

fn under(n: usize) -> Battle {
    let mut battle = brought_to(it(n), 0.4, "3");
    opens(&mut battle, Watch::Burrows);
    for s in stones(&battle) {
        let i = at(&battle, &s);
        (battle.fighters[i].hp, battle.fighters[i].max_hp) = (500, 500);
    }
    battle
}

fn aim(battle: &mut Battle, hero: &str, at: &str) -> Vec<Event> {
    order(battle, hero, BattleActionKind::Attack, None, Some(at))
}

fn shatter(battle: &mut Battle, stone: &str) -> Vec<Event> {
    let i = at(battle, stone);
    battle.fighters[i].hp = 1;
    aim(battle, "h0", stone)
}

fn stones(battle: &Battle) -> Vec<String> {
    let g = &battle.trial.as_ref().unwrap().stages.graves;
    g.stones.iter().map(|(s, _)| battle.fighters[*s].combatant_id.clone()).collect()
}

fn ghosts(battle: &Battle) -> Vec<String> {
    let up = battle.fighters.iter().filter(|f| f.alive && f.statuses.iter().any(|s| s.starts_with(trials::GHOST_TOKEN)));
    up.map(|f| f.combatant_id.clone()).collect()
}

fn dead(battle: &Battle) -> Option<String> {
    token(battle, "boss", trials::DEAD_TOKEN)
}

fn stirring(battle: &mut Battle) -> Vec<Event> {
    wait(battle, |b| b.open_trial().is_none() || !wearing(b, trials::BARE_TOKEN).is_empty())
}

#[test]
fn each_stage_has_its_own_move_and_it_casts_through_all_of_them() {
    let mut battle = it(4);
    for (n, watch) in [("1", Watch::Body), ("2", Watch::Haunted), ("3", Watch::Burrows)] {
        wait(&mut battle, |b| stage(b).as_deref() == Some(n) && b.open_trial().is_some());
        let t = battle.open_trial().unwrap();
        assert_eq!((t.watch, t.mode), (watch, Mode::Acts));
    }
}

#[test]
fn a_stone_nobody_breaks_stands_and_makes_what_it_casts_stronger() {
    let mut battle = it(4);
    wait(&mut battle, |b| b.open_trial().is_some());
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_missed"), 1);
    assert_eq!((stones(&battle).len(), dead(&battle).as_deref()), (1, Some("1")));
    let boss = at(&battle, "boss");
    battle.active_actor = Some(boss);
    assert_eq!(battle.dead_power(boss), 1.0, "a plain blow is as it was");
    battle.casts(true);
    assert_eq!(battle.dead_power(boss), 1.0 + b().boss_stages.dead_per_step);
    let stone = stones(&battle)[0].clone();
    shatter(&mut battle, &stone);
    assert_eq!((stones(&battle).len(), dead(&battle)), (0, None));
}

#[test]
fn answering_a_move_topples_every_stone() {
    let mut battle = it(4);
    wait(&mut battle, |b| b.open_trial().is_some());
    wait(&mut battle, |b| b.open_trial().is_none());
    wait(&mut battle, |b| b.open_trial().is_some());
    let up = stones(&battle);
    assert_eq!(up.len(), 2);
    assert_eq!(said(&shatter(&mut battle, &up[1]), "trial_answered"), 1);
    assert!(stones(&battle).is_empty() && dead(&battle).is_none());
    assert!(up.iter().all(|s| !battle.fighters[at(&battle, s)].alive));
}

#[test]
fn nothing_hurts_a_ghost_and_it_goes_when_its_stone_does() {
    let mut battle = haunted(4);
    let (up, held) = (ghosts(&battle), stones(&battle));
    assert_eq!((up.len(), held.len()), (2, 2));
    let hp = battle.fighters[at(&battle, &up[0])].hp;
    aim(&mut battle, "h0", &up[0]);
    assert_eq!(battle.fighters[at(&battle, &up[0])].hp, hp);
    let of = token(&battle, &up[0], trials::GHOST_TOKEN).unwrap();
    assert_eq!(said(&shatter(&mut battle, &of), "trial_answered"), 0);
    assert_eq!(ghosts(&battle), [up[1].clone()]);
    let of = token(&battle, &up[1], trials::GHOST_TOKEN).unwrap();
    assert_eq!(said(&shatter(&mut battle, &of), "trial_answered"), 1);
    assert!(ghosts(&battle).is_empty());
}

#[test]
fn the_ghosts_are_what_the_party_beat_on_this_floor() {
    let mut battle = it(4);
    battle.remember_the_beaten(vec!["rot_grub".into(), "bog_ooze".into()]);
    let mut battle = brought_to(battle, 0.7, "2");
    opens(&mut battle, Watch::Haunted);
    let kinds: Vec<_> = ghosts(&battle).iter().map(|g| battle.fighters[at(&battle, g)].monster_kind.clone().unwrap()).collect();
    assert_eq!(kinds, ["rot_grub", "bog_ooze"]);
}

#[test]
fn ghosts_left_alone_stay_and_there_are_never_more_stones_than_there_is_room_for() {
    let mut battle = haunted(4);
    let most = b().boss_stages.graves_most;
    for _ in 0..4 {
        wait(&mut battle, |b| b.open_trial().is_none());
        assert!(!ghosts(&battle).is_empty());
        battle.fighters.iter_mut().filter(|f| f.kind == CombatantKind::Player).for_each(|f| f.hp = f.max_hp);
        wait(&mut battle, |b| b.open_trial().is_some());
        assert!(stones(&battle).len() <= most);
    }
}

#[test]
fn an_empty_grave_gets_its_ghost_before_another_is_dug() {
    let mut battle = it(4);
    wait(&mut battle, |b| b.open_trial().is_some());
    wait(&mut battle, |b| b.open_trial().is_none());
    let mut battle = brought_to(battle, 0.7, "2");
    let before = stones(&battle).len();
    assert!(before > 0);
    opens(&mut battle, Watch::Haunted);
    assert_eq!((stones(&battle).len(), ghosts(&battle).len()), (before.max(2), 2));
}

#[test]
fn nothing_reaches_it_under_the_ground() {
    let mut battle = under(4);
    let boss = at(&battle, "boss");
    let hp = battle.fighters[boss].hp;
    strike(&mut battle, "h0");
    assert_eq!(battle.fighters[boss].hp, hp);
    assert_eq!(wearing(&battle, trials::UNDER_TOKEN), ["boss"]);
}

#[test]
fn blows_where_the_earth_stirs_drive_it_back_and_anywhere_else_do_not() {
    let mut battle = under(4);
    let mut events = Vec::new();
    for n in 0..b().boss_stages.rises {
        stirring(&mut battle);
        let place = wearing(&battle, trials::BARE_TOKEN)[0].clone();
        let other = stones(&battle).into_iter().find(|s| *s != place).unwrap();
        assert!(marked(&battle).is_some());
        aim(&mut battle, "h2", &other);
        aim(&mut battle, "h3", &other);
        assert_eq!(wearing(&battle, trials::BARE_TOKEN), std::slice::from_ref(&place), "{n}");
        aim(&mut battle, "h0", &place);
        let i = at(&battle, "boss");
        let hp = battle.fighters[i].hp;
        events.extend(aim(&mut battle, "h1", &place));
        assert!(battle.fighters[i].hp < hp);
    }
    events.extend(wait(&mut battle, |b| b.open_trial().is_none()));
    assert_eq!((said(&events, trials::DRIVEN_STATUS), said(&events, "trial_answered")), (3, 1));
}

#[test]
fn it_comes_up_for_somebody_else_each_time_and_a_guard_softens_it() {
    let mut battle = under(4);
    let mut last = None;
    let s = b().boss_stages;
    for (guards, share) in [(false, s.rise_hit), (true, s.rise_hit_guarded), (false, s.rise_hit)] {
        stirring(&mut battle);
        let who = marked(&battle).unwrap();
        assert_ne!(Some(&who), last.as_ref());
        if guards {
            defend(&mut battle, &who);
        }
        let i = at(&battle, &who);
        battle.fighters[i].hp = battle.fighters[i].max_hp;
        let events = wait(&mut battle, |b| b.open_trial().is_none() || marked(b).is_none());
        assert_eq!(said(&events, trials::ROSE_UP_STATUS), 1);
        let f = &battle.fighters[i];
        assert_eq!(f.max_hp - f.hp, (f64::from(f.max_hp) * share) as i32);
        last = Some(who);
    }
    assert!(battle.open_trial().is_none());
}

#[test]
fn with_no_grave_left_it_has_nowhere_to_be() {
    let mut battle = under(4);
    let mut events = Vec::new();
    for stone in stones(&battle) {
        events.extend(shatter(&mut battle, &stone));
    }
    assert_eq!(said(&events, "trial_answered"), 1);
    assert!(wearing(&battle, trials::UNDER_TOKEN).is_empty());
}

#[test]
fn a_hero_alone_can_answer_all_three() {
    let mut battle = it(1);
    wait(&mut battle, |b| b.open_trial().is_some());
    let stone = stones(&battle)[0].clone();
    assert_eq!(said(&shatter(&mut battle, &stone), "trial_answered"), 1);

    let mut battle = haunted(1);
    let events: Vec<Event> = stones(&battle).iter().flat_map(|s| shatter(&mut battle, s)).collect();
    assert_eq!(said(&events, "trial_answered"), 1);

    let mut battle = under(1);
    let mut events = Vec::new();
    for _ in 0..b().boss_stages.rises {
        stirring(&mut battle);
        let place = wearing(&battle, trials::BARE_TOKEN)[0].clone();
        events.extend(aim(&mut battle, "h0", &place));
    }
    events.extend(wait(&mut battle, |b| b.open_trial().is_none()));
    assert_eq!(said(&events, "trial_answered"), 1);
}

#[test]
fn its_stones_and_its_ghosts_fall_with_it() {
    let mut battle = haunted(4);
    wait(&mut battle, |b| b.open_trial().is_none());
    let mut battle = brought_to(battle, 0.4, "3");
    assert!(!ghosts(&battle).is_empty());
    let i = at(&battle, "boss");
    wait(&mut battle, |b| b.trial_cracked().is_none());
    battle.fighters[i].holds_at = 0;
    battle.fighters[i].hp = 1;
    strike(&mut battle, "h0");
    for _ in 0..200 {
        battle.tick();
    }
    assert!(battle.is_over());
    assert!(battle.fighters.iter().all(|f| !f.alive || f.kind == CombatantKind::Player));
}

/// A wind-up lands on nobody's turn, and it was let off (DG-213).
#[test]
fn a_wind_up_hits_harder_for_every_stone_too() {
    let hit = |raise: bool| {
        let mut battle = it(1);
        let (boss, h) = (at(&battle, "boss"), at(&battle, "h0"));
        if raise {
            wait(&mut battle, |b| b.open_trial().is_some());
        }
        battle.fighters[boss].abilities = vec![crate::windup_tests::blow(5)];
        assert!(battle.active_actor.is_none());
        let was = battle.fighters[h].hp;
        battle.resolve_ability(boss, 0, Some(h), &mut Vec::new());
        was - battle.fighters[h].hp
    };
    let (plain, with_a_stone) = (hit(false), hit(true));
    assert!(plain > 0 && with_a_stone > plain, "{plain} and {with_a_stone}");
}

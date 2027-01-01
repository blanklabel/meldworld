use super::stages_tests::*;
use super::trial::tests::*;
use super::*;
use meld_proto::trials::{self, Mode, Watch};

fn he(n: usize) -> Battle {
    quiet(facing("hollowbishop", party(n), &b()))
}

fn preaching(n: usize) -> Battle {
    let mut battle = brought_to(he(n), 0.7, "2");
    opens(&mut battle, Watch::Kneels);
    battle
}

fn collecting(n: usize) -> Battle {
    let mut battle = brought_to(he(n), 0.4, "3");
    opens(&mut battle, Watch::Collects);
    battle
}

fn aim(battle: &mut Battle, hero: &str, at: &str) -> Vec<Event> {
    order(battle, hero, BattleActionKind::Attack, None, Some(at))
}

fn flock(battle: &Battle) -> (Vec<usize>, Vec<usize>) {
    let f = &battle.trial.as_ref().unwrap().stages.flock;
    (f.kneeling.clone(), f.up.clone())
}

fn id(battle: &Battle, i: usize) -> String {
    battle.fighters[i].combatant_id.clone()
}

fn power(battle: &mut Battle) -> f64 {
    let boss = at(battle, "boss");
    battle.active_actor = Some(boss);
    battle.casts(true);
    let power = battle.prayer_power(boss);
    battle.trial.as_mut().unwrap().stages.casting = false;
    battle.active_actor = None;
    power
}

#[test]
fn each_stage_has_its_own_move_and_he_casts_through_all_of_them() {
    let mut battle = he(4);
    for (n, watch) in [("1", Watch::Silence), ("2", Watch::Kneels), ("3", Watch::Collects)] {
        wait(&mut battle, |b| stage(b).as_deref() == Some(n) && b.open_trial().is_some());
        let t = battle.open_trial().unwrap();
        assert_eq!((t.watch, t.mode), (watch, Mode::Acts));
    }
}

#[test]
fn everybody_on_their_knees_makes_what_he_casts_stronger() {
    let mut battle = preaching(4);
    let tune = b().boss_stages;
    assert_eq!(token(&battle, "boss", trials::PRAYER_TOKEN).as_deref(), Some("3"));
    assert_eq!(power(&mut battle), 1.0 + 3.0 * tune.prayer_per_step);
    let boss = at(&battle, "boss");
    battle.active_actor = Some(boss);
    assert_eq!(battle.prayer_power(boss), 1.0, "a plain blow is as it was");
}

#[test]
fn one_that_is_struck_stops_praying_and_fights() {
    let mut battle = preaching(4);
    let first = flock(&battle).0[0];
    assert_eq!((battle.fighters[first].atk, battle.fighters[first].speed_stat), (0, 0));
    let (who, boss) = (id(&battle, first), at(&battle, "boss"));
    battle.fighters[boss].speed_stat = 90;
    aim(&mut battle, "h0", &who);
    battle.fighters[boss].speed_stat = 0;
    let (kneeling, up) = flock(&battle);
    assert_eq!((kneeling.len(), up), (2, vec![first]));
    assert!(battle.fighters[first].alive && battle.fighters[first].atk > 0 && battle.fighters[first].speed_stat > 0);
    let mut events = Vec::new();
    for _ in 0..100 {
        battle.fighters.iter_mut().filter(|f| f.kind == CombatantKind::Player).for_each(|f| f.gauge = 0.0);
        events.extend(battle.tick());
    }
    let swings = events.iter().filter(|e| matches!(e, Event::Resolved(r) if r.actor_id == who)).count();
    assert!(swings > 0, "it never swung");
}

#[test]
fn a_blow_meant_for_somebody_else_wakes_nobody() {
    let mut battle = preaching(4);
    let hp: Vec<i32> = flock(&battle).0.iter().map(|i| battle.fighters[*i].hp).collect();
    aim(&mut battle, "h0", "boss");
    let h = at(&battle, "h1");
    (battle.fighters[h].class_key, battle.fighters[h].level) = ("phoenix_guard".into(), 100);
    order(&mut battle, "h1", BattleActionKind::Skill, Some("hallowed_ground"), None);
    assert_eq!(flock(&battle).0.len(), 3);
    assert!(hp.iter().zip(&flock(&battle).0).all(|(was, i)| battle.fighters[*i].hp > was * 3 / 4));
}

#[test]
fn leaving_them_to_pray_costs_nothing_more_and_waking_them_all_answers() {
    let mut battle = preaching(4);
    let grudge = token(&battle, "boss", trials::GRUDGE_TOKEN);
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_missed"), 1);
    assert_eq!(token(&battle, "boss", trials::GRUDGE_TOKEN), grudge);
    assert_eq!(flock(&battle).0.len(), 3, "they pray on");

    let mut battle = preaching(4);
    let all: Vec<String> = flock(&battle).0.iter().map(|i| id(&battle, *i)).collect();
    let events: Vec<Event> = all.iter().zip(["h0", "h1", "h2"]).flat_map(|(p, h)| aim(&mut battle, h, p)).collect();
    assert_eq!(said(&events, "trial_answered"), 1);
    assert_eq!((flock(&battle).0.len(), flock(&battle).1.len()), (0, 3), "and they are all still there to fight");
}

#[test]
fn he_drinks_whoever_is_still_kneeling_one_after_another() {
    let mut battle = collecting(4);
    let (kneeling, _) = flock(&battle);
    let first = id(&battle, kneeling[0]);
    assert_eq!(wearing(&battle, trials::BARE_TOKEN), std::slice::from_ref(&first));
    let events = wait(&mut battle, |b| flock(b).0.len() == 2);
    assert_eq!(said(&events, trials::DRUNK_STATUS), 1);
    assert!(!battle.fighters[kneeling[0]].alive);
    assert_eq!(token(&battle, "boss", trials::BOWL_TOKEN).as_deref(), Some("1"));
    let tune = b().boss_stages;
    assert_eq!(power(&mut battle), 1.0 + 2.0 * tune.prayer_per_step + tune.drunk_per_step);
    battle.casts(true);
    battle.casts(false);
    assert_eq!(power(&mut battle), 1.0 + 2.0 * tune.prayer_per_step, "one spell uses it up");
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!((said(&events, trials::DRUNK_STATUS), said(&events, "trial_missed")), (2, 1));
}

#[test]
fn he_cannot_drink_anybody_on_their_feet() {
    let mut battle = collecting(4);
    let mut events = Vec::new();
    for h in ["h0", "h1", "h2"] {
        let next = wearing(&battle, trials::BARE_TOKEN)[0].clone();
        events.extend(aim(&mut battle, h, &next));
        events.extend(battle.tick());
    }
    events.extend(battle.tick());
    assert_eq!((said(&events, "trial_answered"), said(&events, trials::DRUNK_STATUS)), (1, 0));
    assert_eq!(flock(&battle).1.len(), 3);
}

#[test]
fn a_hero_who_was_loud_in_his_sermons_is_asked_for_too_and_a_guard_refuses() {
    for refuses in [true, false] {
        let mut battle = brought_to(he(4), 0.4, "3");
        (0..b().boss_stages.loud_from).for_each(|_| battle.heard(at(&battle, "h2")));
        battle.heard(at(&battle, "h1"));
        opens(&mut battle, Watch::Collects);
        wait(&mut battle, |b| !wearing(b, trials::MARK_TOKEN).is_empty());
        assert_eq!(wearing(&battle, trials::MARK_TOKEN), ["h2"]);
        let hp = battle.fighters[at(&battle, "h2")].hp;
        if refuses {
            defend(&mut battle, "h2");
        }
        wait(&mut battle, |b| b.open_trial().is_none());
        assert_eq!(battle.fighters[at(&battle, "h2")].hp == hp, refuses);
    }
}

#[test]
fn an_answered_move_sends_the_kneeling_away_and_all_of_them_fall_with_him() {
    let mut battle = preaching(4);
    let first = id(&battle, flock(&battle).0[0]);
    aim(&mut battle, "h0", &first);
    battle.prayers_end();
    assert_eq!((flock(&battle).0.len(), flock(&battle).1.len()), (0, 1));
    let boss = at(&battle, "boss");
    battle.trial_boss_fell(boss);
    assert!(battle.fighters.iter().all(|f| f.kind == CombatantKind::Player || !f.alive || f.combatant_id == "boss"));
}

#[test]
fn there_are_never_more_than_so_many_of_them() {
    let mut battle = collecting(4);
    for _ in 0..4 {
        if let Some(next) = wearing(&battle, trials::BARE_TOKEN).first().cloned() {
            aim(&mut battle, "h0", &next);
        }
        wait(&mut battle, |b| b.open_trial().is_none());
        wait(&mut battle, |b| b.open_trial().is_some());
        let (kneeling, up) = flock(&battle);
        assert!(kneeling.len() + up.len() <= b().boss_stages.flock_most);
    }
}

#[test]
fn one_hero_alone_can_answer_all_three() {
    let mut battle = he(1);
    opens(&mut battle, Watch::Silence);
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_answered"), 1);
    for mut battle in [preaching(1), collecting(1)] {
        let mut events = Vec::new();
        while let Some(next) = wearing(&battle, trials::BARE_TOKEN).first().cloned() {
            events.extend(aim(&mut battle, "h0", &next));
            events.extend(battle.tick());
        }
        events.extend(battle.tick());
        assert_eq!((said(&events, "trial_answered"), said(&events, trials::DRUNK_STATUS)), (1, 0));
    }
}

#[test]
fn a_spell_of_his_hits_harder_for_everybody_praying() {
    let hit = |mut battle: Battle| {
        let (boss, h) = (at(&battle, "boss"), at(&battle, "h0"));
        battle.fighters[boss].abilities = vec![crate::windup_tests::blow(5)];
        let was = battle.fighters[h].hp;
        battle.resolve_ability(boss, 0, Some(h), &mut Vec::new());
        was - battle.fighters[h].hp
    };
    let plain = hit(brought_to(he(4), 0.7, "2"));
    assert!(hit(preaching(4)) > plain, "{plain}");
}

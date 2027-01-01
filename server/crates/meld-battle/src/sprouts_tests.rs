use super::stages_tests::*;
use super::trial::tests::*;
use super::*;
use meld_proto::trials::{self, Watch, GROWTH, GRUB};

fn her(n: usize) -> Battle {
    let mut battle = quiet(facing("nestiph", party(n), &b()));
    battle.tick();
    battle
}

fn up(battle: &Battle, name: &str) -> Vec<String> {
    let f = battle.fighters.iter().filter(|f| f.alive && f.monster_kind.as_deref() == Some(name));
    f.map(|f| f.combatant_id.clone()).collect()
}

fn hp(battle: &Battle, id: &str) -> i32 {
    battle.fighters[at(battle, id)].hp
}

fn closes(battle: &mut Battle) {
    let open = battle.trial.as_mut().unwrap().open.take();
    let bodies = open.map(|o| o.bodies).unwrap_or_default();
    battle.bodies_fall(&bodies);
}

fn grub(battle: &mut Battle) -> String {
    let i = at(battle, "boss");
    let before = up(battle, GRUB);
    for _ in 0..b().boss_stages.grub_every_turns {
        battle.a_grub_hatches(i);
    }
    up(battle, GRUB).into_iter().find(|g| !before.contains(g)).expect("another Grub")
}

/// A Grub killed and seen to have died.
fn growth(battle: &mut Battle) -> String {
    let g = grub(battle);
    let before = up(battle, GROWTH);
    let i = at(battle, &g);
    battle.fall(i);
    battle.what_died_sprouts();
    up(battle, GROWTH).into_iter().find(|g| !before.contains(g)).expect("it sprouted")
}

fn hits(battle: &mut Battle, hero: &str, body: &str) -> Vec<Event> {
    order(battle, hero, BattleActionKind::Attack, None, Some(body))
}

fn in_her(n: usize, share: f64, stage: &str, watch: Watch) -> Battle {
    let mut battle = her(n);
    closes(&mut battle);
    let mut battle = brought_to(battle, share, stage);
    opens(&mut battle, watch);
    battle
}

fn seeded(n: usize) -> (Battle, String) {
    let battle = in_her(n, 0.35, "4", Watch::Seed);
    let who = marked(&battle).unwrap();
    (battle, who)
}

/// Health given by an ally in their turn.
fn mends(battle: &mut Battle, id: &str, share: f64) -> Vec<ResolvedEffect> {
    let i = at(battle, id);
    battle.active_actor = Some(0);
    let raw = battle.scaled_to(i, share);
    let out = battle.apply_heal(i, raw);
    battle.active_actor = None;
    out
}

fn dying(n: usize, lying: usize) -> Battle {
    let mut battle = her(n);
    closes(&mut battle);
    let mut battle = brought_to(battle, 0.35, "4");
    battle.trial.as_mut().unwrap().next_at = u64::MAX;
    for _ in 0..lying {
        growth(&mut battle);
    }
    let i = at(&battle, "boss");
    battle.tick();
    let all = battle.fighters[i].hp;
    battle.fighters[i].spend(all * 2);
    battle
}

#[test]
fn each_of_her_moves_has_a_stage_and_her_death_is_the_last_of_them() {
    let mut battle = her(4);
    for (n, watch) in [("1", Watch::Pods), ("2", Watch::Wake), ("3", Watch::Body), ("4", Watch::Seed)] {
        wait(&mut battle, |b| stage(b).as_deref() == Some(n) && b.open_trial().is_some_and(|t| t.watch == watch));
    }
    hurt_to(&mut battle, 0.0);
    let i = at(&battle, "boss");
    battle.fighters[i].hp = 1;
    opens(&mut battle, Watch::Undying);
    assert!(battle.fighters[i].alive);
}

#[test]
fn what_dies_by_her_sprouts_and_each_makes_her_cast_harder() {
    let mut battle = her(4);
    closes(&mut battle);
    let i = at(&battle, "boss");
    assert_eq!(battle.built(), 0);
    let first = growth(&mut battle);
    growth(&mut battle);
    assert_eq!(battle.built(), 2);
    battle.casts(true);
    battle.active_actor = Some(i);
    assert!(battle.built_power(i) > 1.0);
    hits(&mut battle, "h0", &first);
    assert_eq!(battle.built(), 1, "one blow is enough");
}

#[test]
fn no_more_grubs_than_two_and_none_while_a_move_is_open() {
    let mut battle = her(4);
    let i = at(&battle, "boss");
    (0..20).for_each(|_| battle.a_grub_hatches(i));
    assert!(up(&battle, GRUB).is_empty());
    closes(&mut battle);
    (0..20).for_each(|_| battle.a_grub_hatches(i));
    assert_eq!(up(&battle, GRUB).len(), b().boss_stages.grubs_most);
}

#[test]
fn a_fallen_hero_sprouts_once_and_raising_them_takes_it_away() {
    let mut battle = her(4);
    closes(&mut battle);
    let i = at(&battle, "h1");
    battle.fall(i);
    battle.what_died_sprouts();
    let grown = up(&battle, GROWTH);
    assert_eq!(grown.len(), 1);
    battle.fighters[i].alive = true;
    battle.fighters[i].hp = 500;
    battle.what_died_sprouts();
    assert!(up(&battle, GROWTH).is_empty());
    battle.fall(i);
    battle.what_died_sprouts();
    let again = up(&battle, GROWTH).pop().unwrap();
    hits(&mut battle, "h0", &again);
    for _ in 0..50 {
        battle.what_died_sprouts();
    }
    assert!(up(&battle, GROWTH).is_empty(), "one cut does not come back");
}

#[test]
fn pods_nobody_had_down_together_are_left_lying_there() {
    let mut battle = her(3);
    wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(up(&battle, GROWTH).len(), 3);
    let mut battle = her(3);
    for n in 0..3 {
        hits(&mut battle, &format!("h{n}"), &format!("boss-body-{n}"));
    }
    assert!(battle.open_trial().is_none());
    assert!(up(&battle, GROWTH).is_empty());
}

#[test]
fn while_the_vatmother_stands_what_was_killed_gets_up_and_not_after() {
    let mut battle = in_her(4, 0.5, "3", Watch::Body);
    let vat = up(&battle, trials::VATMOTHER).pop().unwrap();
    assert!(up(&battle, GROWTH).len() >= 2);
    let before = up(&battle, GRUB).len();
    let mut events = Vec::new();
    for _ in 0..=b().boss_stages.vat_ticks {
        battle.fighters.iter_mut().for_each(|f| f.gauge = 0.0);
        events.extend(battle.tick());
    }
    assert_eq!(said(&events, trials::ROSE_STATUS), 1);
    assert_eq!(up(&battle, GRUB).len(), before + 1);
    let i = at(&battle, &vat);
    battle.fall(i);
    let events = battle.tick();
    assert_eq!(said(&events, "trial_answered"), 1);
    assert!(up(&battle, GROWTH).is_empty(), "and everything goes with her");
}

#[test]
fn guarded_and_left_alone_the_seed_withers_even_for_one_hero() {
    for n in [1, 4] {
        let (mut battle, who) = seeded(n);
        defend(&mut battle, &who);
        let events = wait(&mut battle, |b| b.open_trial().is_none());
        assert_eq!(said(&events, "trial_answered"), 1, "{n}");
        assert!(battle.fighters[at(&battle, &who)].alive);
    }
}

#[test]
fn what_the_seeded_hero_is_given_goes_to_the_seed() {
    let (mut battle, who) = seeded(4);
    let i = at(&battle, &who);
    battle.fighters[i].hp = 400;
    defend(&mut battle, &who);
    let share = b().boss_stages.seed_drinks;
    let out = mends(&mut battle, &who, share * 0.5);
    assert_eq!(out[0].status.as_deref(), Some(trials::DRANK_STATUS));
    assert_eq!(hp(&battle, &who), 400);
    battle.tick();
    assert_eq!(token(&battle, &who, trials::SEED_TOKEN).as_deref(), Some("50"));
    let other = if who == "h0" { "h1" } else { "h0" };
    let o = at(&battle, other);
    battle.fighters[o].hp = 400;
    mends(&mut battle, other, 0.1);
    assert!(hp(&battle, other) > 400, "nobody else's");
    let full = hp(&battle, other);
    mends(&mut battle, &who, share * 0.6);
    let events = battle.tick();
    assert_eq!(said(&events, "trial_missed"), 1);
    assert!(hp(&battle, other) < full, "it opens over everybody");
}

#[test]
fn a_hero_who_never_guards_feeds_it_themselves() {
    let (mut battle, _) = seeded(4);
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_missed"), 1);
}

#[test]
fn she_gets_up_on_what_was_left_lying_and_stays_down_on_a_clean_floor() {
    let mut battle = dying(4, 0);
    opens(&mut battle, Watch::Undying);
    let lying = up(&battle, GROWTH);
    assert_eq!(lying.len(), b().boss_stages.undying_least, "the first time there is always something");
    assert_eq!(wearing(&battle, trials::BARE_TOKEN), [lying[0].clone()]);
    hits(&mut battle, "h0", &lying[1]);
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_missed"), 1);
    let back = f64::from(hp(&battle, "boss")) / f64::from(battle.fighters[at(&battle, "boss")].max_hp);
    let want = b().boss_stages.rise_heal * (lying.len() - 1) as f64;
    assert!((back - want).abs() < 0.01, "{back} against {want}");

    let i = at(&battle, "boss");
    battle.fighters[i].spend(i32::MAX / 2);
    battle.tick();
    battle.fighters[i].spend(i32::MAX / 2);
    for _ in 0..3 {
        battle.tick();
    }
    assert!(battle.open_trial().is_none(), "a clean floor the second time, and nothing to get up on");
}

#[test]
fn every_body_cleared_in_time_ends_the_fight() {
    for n in [1usize, 4] {
        let mut battle = dying(n, 1);
        opens(&mut battle, Watch::Undying);
        let mut events = Vec::new();
        for (k, body) in up(&battle, GROWTH).iter().enumerate() {
            events.extend(hits(&mut battle, &format!("h{}", k % n), body));
        }
        events.extend(battle.tick());
        assert_eq!(said(&events, "trial_answered"), 1, "{n}");
        assert!(!battle.fighters[at(&battle, "boss")].alive);
        assert!(battle.ended);
    }
}

#[test]
fn nothing_hurts_her_while_she_lies_there() {
    let mut battle = dying(4, 3);
    opens(&mut battle, Watch::Undying);
    for h in ["h0", "h1", "h2", "h3"] {
        strike(&mut battle, h);
    }
    let i = at(&battle, "boss");
    assert!(battle.fighters[i].alive && battle.fighters[i].fade.is_none());
    assert_eq!(battle.trial_cracked(), Some(i), "nor does she take a turn");
}

#[test]
fn nothing_of_hers_is_left_standing_when_she_stays_down() {
    let mut battle = her(4);
    closes(&mut battle);
    let grub = grub(&mut battle);
    growth(&mut battle);
    let i = at(&battle, "boss");
    battle.fall(i);
    battle.tick();
    assert!(!battle.fighters[at(&battle, &grub)].alive);
    assert!(!battle.any_enemy_alive());
}

use super::stages_tests::*;
use super::trial::tests::*;
use super::*;
use meld_proto::trials::{self, Watch};

const IT: &str = "weepingcolossus";

fn it(n: usize) -> Battle {
    quiet(facing(IT, party(n), &b()))
}

fn chained(n: usize) -> Battle {
    let mut battle = brought_to(it(n), 0.7, "2");
    opens(&mut battle, Watch::Chained);
    battle
}

fn folded(n: usize) -> (Battle, String) {
    let mut battle = brought_to(it(n), 0.4, "3");
    opens(&mut battle, Watch::Wings);
    let inside = marked(&battle).unwrap();
    (battle, inside)
}

fn others(battle: &Battle, not: &[String]) -> Vec<String> {
    let heroes = battle.fighters.iter().filter(|f| f.kind == CombatantKind::Player);
    heroes.map(|f| f.combatant_id.clone()).filter(|id| !not.contains(id)).collect()
}

fn count(events: &[Event], what: [&str; 3]) -> [usize; 3] {
    what.map(|s| said(events, s))
}

const ENDS: [&str; 3] = ["trial_answered", "trial_missed", "trial_over"];

#[test]
fn each_stage_has_its_own_move_and_it_casts_through_all_of_them() {
    let mut battle = it(4);
    for (n, watch) in [("1", Watch::Timing), ("2", Watch::Chained), ("3", Watch::Wings)] {
        wait(&mut battle, |b| stage(b).as_deref() == Some(n) && b.open_trial().is_some());
        let t = battle.open_trial().unwrap();
        assert_eq!((t.watch, t.mode), (watch, trials::Mode::Acts));
    }
}

#[test]
fn the_chain_comes_apart_when_each_has_pulled_against_a_braced_friend() {
    let mut battle = chained(4);
    let tied = wearing(&battle, trials::TIED_TOKEN);
    let [a, c] = &tied[..] else { panic!("{tied:?}") };
    strike(&mut battle, a);
    strike(&mut battle, c);
    assert!(wearing(&battle, trials::PULLED_TOKEN).is_empty(), "nobody was braced");
    defend(&mut battle, a);
    battle.tick();
    assert_eq!(wearing(&battle, trials::TAUT_TOKEN), [c.as_str()]);
    for free in others(&battle, &tied) {
        strike(&mut battle, &free);
    }
    strike(&mut battle, c);
    strike(&mut battle, c);
    assert!(battle.open_trial().is_some(), "one end is not enough, however often");
    defend(&mut battle, c);
    assert_eq!(said(&strike(&mut battle, a), "trial_answered"), 1);
}

#[test]
fn alone_the_chain_ties_a_hero_to_it_and_a_blow_wants_a_guard_first() {
    let mut battle = chained(1);
    assert_eq!(wearing(&battle, trials::TIED_TOKEN), ["h0", "boss"]);
    let hp = battle.fighters[0].hp;
    strike(&mut battle, "h0");
    let snag = f64::from(battle.fighters[0].max_hp) * b().boss_stages.chain_snag;
    assert_eq!(f64::from(hp - battle.fighters[0].hp), snag);
    let mut said_so = 0;
    for _ in 0..b().boss_stages.lone_pulls {
        assert_eq!(said_so, 0);
        defend(&mut battle, "h0");
        said_so += said(&strike(&mut battle, "h0"), "trial_answered");
    }
    assert_eq!(said_so, 1);
}

#[test]
fn what_one_end_takes_both_take_and_care_and_a_guard_reach_both() {
    let mut battle = chained(3);
    let tied = wearing(&battle, trials::TIED_TOKEN);
    let [x, y] = [at(&battle, &tied[0]), at(&battle, &tied[1])];
    let free = at(&battle, &others(&battle, &tied)[0]);
    let boss = at(&battle, "boss");
    battle.fighters.iter_mut().filter(|f| f.kind == CombatantKind::Player).for_each(|f| f.hp = f.max_hp);
    battle.active_actor = Some(boss);
    let before = [x, y, free].map(|i| battle.fighters[i].hp);
    battle.apply_typed_damage(x, 100, DamageType::None);
    let lost = |b: &Battle| [(x, 0), (y, 1), (free, 2)].map(|(i, n)| before[n] - b.fighters[i].hp);
    let blow = 100.0 * b().boss_trials.acts_softer;
    assert_eq!(lost(&battle), [blow as i32, (blow * b().boss_stages.chain_share) as i32, 0]);
    battle.active_actor = None;
    battle.apply_heal(y, 1000);
    assert_eq!(lost(&battle), [0, 0, 0]);
    assert!(!battle.guarded(x));
    battle.fighters[y].defending = true;
    assert!(battle.guarded(x) && !battle.guarded(free));
}

#[test]
fn a_chain_nobody_breaks_hurts_both_ends_and_one_whose_hero_falls_is_called_off() {
    let mut battle = chained(3);
    let tied = wearing(&battle, trials::TIED_TOKEN);
    let hp: Vec<i32> = battle.fighters.iter().map(|f| f.hp).collect();
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(count(&events, ENDS), [0, 1, 0]);
    for (i, f) in battle.fighters.iter().enumerate().filter(|(_, f)| f.kind == CombatantKind::Player) {
        assert_eq!(f.hp < hp[i], tied.contains(&f.combatant_id));
    }

    let mut battle = chained(3);
    let i = at(&battle, &wearing(&battle, trials::TIED_TOKEN)[0]);
    battle.apply_typed_damage(i, 1_000_000, DamageType::None);
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(count(&events, ENDS), [0, 0, 1]);
}

#[test]
fn nothing_reaches_the_hero_under_its_wings() {
    let (mut battle, inside) = folded(3);
    let (boss, i) = (at(&battle, "boss"), at(&battle, &inside));
    battle.active_actor = Some(boss);
    let hp = battle.fighters[i].hp;
    battle.apply_typed_damage(i, 500, DamageType::None);
    assert_eq!(battle.fighters[i].hp, hp);
    assert!(!battle.ability_targets(boss, AbilityTarget::AllEnemies).contains(&i));
    for _ in 0..50 {
        assert_ne!(battle.choose_target(boss).0, Some(i));
    }
}

#[test]
fn the_hero_inside_breaks_the_chain_and_the_rest_strike_as_it_opens() {
    let (mut battle, inside) = folded(4);
    let rest = others(&battle, std::slice::from_ref(&inside));
    for h in &rest {
        defend(&mut battle, h);
    }
    let mut events = Vec::new();
    for _ in 0..b().boss_stages.heart_blows {
        assert_eq!(said(&events, trials::PARTED_STATUS), 0);
        events.extend(strike(&mut battle, &inside));
    }
    assert_eq!(said(&events, trials::PARTED_STATUS), 1);
    assert!(marked(&battle).is_none() && !battle.enfolded(at(&battle, &inside)));
    assert_eq!(said(&strike(&mut battle, &inside), "trial_answered"), 0);
    strike(&mut battle, &rest[0]);
    assert_eq!(said(&strike(&mut battle, &rest[0]), "trial_answered"), 0, "that guard was spent");
    assert_eq!(said(&strike(&mut battle, &rest[1]), "trial_answered"), 1);
}

#[test]
fn blows_from_outside_pull_the_wings_tighter() {
    let (mut battle, inside) = folded(3);
    for h in others(&battle, std::slice::from_ref(&inside)) {
        strike(&mut battle, &h);
    }
    let asked = b().boss_stages.heart_blows + (2.0 * b().boss_stages.heart_early_asks) as usize;
    for n in 1..=asked {
        let events = strike(&mut battle, &inside);
        assert_eq!(said(&events, trials::PARTED_STATUS), usize::from(n == asked), "{n}");
    }
}

#[test]
fn alone_a_hero_opens_the_wings_and_strikes_once_more() {
    let (mut battle, inside) = folded(1);
    for _ in 0..b().boss_stages.heart_blows {
        strike(&mut battle, &inside);
    }
    assert_eq!(said(&strike(&mut battle, &inside), "trial_answered"), 0);
    defend(&mut battle, &inside);
    assert_eq!(said(&strike(&mut battle, &inside), "trial_answered"), 1);
}

#[test]
fn wings_left_shut_or_left_open_mend_it() {
    for blows in [0, b().boss_stages.heart_blows] {
        let (mut battle, inside) = folded(2);
        for _ in 0..blows {
            strike(&mut battle, &inside);
        }
        let hp = battle.fighters[at(&battle, "boss")].hp;
        let events = wait(&mut battle, |b| b.open_trial().is_none());
        assert_eq!(count(&events, ENDS), [0, 1, 0]);
        assert!(battle.fighters[at(&battle, "boss")].hp > hp);
    }
}

#[test]
fn it_grieves_for_each_hero_badly_hurt_until_they_are_mended_or_it_is_answered() {
    let mut battle = it(3);
    let boss = at(&battle, "boss");
    let grief = |battle: &mut Battle| {
        battle.settle_trial(&mut Vec::new());
        battle.show_trial();
        token(battle, "boss", trials::GRIEF_TOKEN)
    };
    assert_eq!(grief(&mut battle), None);
    battle.fighters[..2].iter_mut().for_each(|f| f.hp = 400);
    assert_eq!(grief(&mut battle).as_deref(), Some("2"));
    assert_eq!(wearing(&battle, trials::WEPT_TOKEN), ["h0", "h1"]);
    battle.active_actor = Some(boss);
    assert_eq!(battle.grief_power(boss), 1.0, "a plain blow is as it was");
    battle.casts(true);
    assert_eq!(battle.grief_power(boss), 1.0 + 2.0 * b().boss_stages.grief_per_step);
    battle.casts(false);
    battle.active_actor = None;
    battle.fighters[0].hp = 900;
    assert_eq!(grief(&mut battle).as_deref(), Some("1"));

    opens(&mut battle, Watch::Timing);
    let o = battle.trial.as_mut().unwrap().open.as_mut().unwrap();
    o.done = 100.0;
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_answered"), 1);
    assert_eq!(grief(&mut battle), None, "answering it shakes the grief out of it");
    battle.fighters[1].hp = 900;
    grief(&mut battle);
    battle.fighters[1].hp = 400;
    assert_eq!(grief(&mut battle).as_deref(), Some("1"), "hurt again, wept for again");
}

#[test]
fn nobody_else_grieves() {
    let mut battle = quiet(facing(meld_proto::bosses::BRIAR_RETURNED, party(2), &b()));
    battle.fighters[0].hp = 10;
    battle.tick();
    assert!(token(&battle, "boss", trials::GRIEF_TOKEN).is_none());
}

/// Hurt in its second stage and under no move: `(the fight, the boss, its health as the stage began)`.
fn in_the_rain(n: usize) -> (Battle, usize, i32) {
    let mut battle = brought_to(it(n), 0.7, "2");
    let boss = at(&battle, "boss");
    let began = battle.fighters[boss].hp;
    let t = battle.trial.as_mut().unwrap();
    (t.stages.turning_until, t.next_at) = (0, u64::MAX);
    battle.fighters[boss].hp = began - began / 20;
    (battle, boss, began)
}

fn rained(battle: &mut Battle, boss: usize) -> i32 {
    let hp = battle.fighters[boss].hp;
    for _ in 0..battle.trial.as_ref().unwrap().stages.tune.rain_every_ticks {
        battle.fighters.iter_mut().for_each(|f| f.gauge = 0.0);
        battle.tick();
    }
    battle.fighters[boss].hp - hp
}

fn rain(battle: &mut Battle) -> Option<String> {
    battle.show_trial();
    token(battle, "boss", trials::RAIN_TOKEN)
}

#[test]
fn the_rain_mends_it_harder_for_each_hero_wept_for_and_never_past_where_the_stage_began() {
    let mut dry = quiet(it(3));
    assert_eq!(rain(&mut dry), None, "only the second stage is wet");

    let (mut battle, boss, began) = in_the_rain(3);
    assert_eq!(rain(&mut battle).as_deref(), Some("1"));
    let one = rained(&mut battle, boss);
    assert!(one > 0);
    battle.fighters[..2].iter_mut().for_each(|f| f.hp = f.max_hp / 3);
    battle.settle_trial(&mut Vec::new());
    assert_eq!(rain(&mut battle).as_deref(), Some("3"));
    let three = rained(&mut battle, boss);
    assert!((three - 3 * one).abs() <= 2, "{one} then {three}");
    battle.fighters[boss].hp = began - 1;
    assert_eq!(rained(&mut battle, boss), 1);
    assert_eq!(rained(&mut battle, boss), 0);
}

#[test]
fn a_chain_that_comes_apart_stops_the_rain_until_it_throws_another() {
    let mut battle = chained(2);
    assert_eq!(rain(&mut battle).as_deref(), Some("1"));
    battle.trial.as_mut().unwrap().open.as_mut().unwrap().done = 100.0;
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_answered"), 1);
    assert_eq!(rain(&mut battle), None);
    let t = battle.trial.as_mut().unwrap();
    (t.cracked_until, t.next_at) = (0, u64::MAX);
    let boss = at(&battle, "boss");
    battle.fighters[boss].hp -= 100;
    assert_eq!(rained(&mut battle, boss), 0);
    battle.trial.as_mut().unwrap().next_at = 0;
    opens(&mut battle, Watch::Chained);
    assert_eq!(rain(&mut battle).as_deref(), Some("1"));
}

#[test]
fn fire_and_holy_light_dry_it_for_a_while_and_steel_does_not() {
    for (ty, stops) in [(DamageType::Slash, false), (DamageType::Fire, true), (DamageType::Celestial, true)] {
        let (mut battle, _, _) = in_the_rain(2);
        battle.fighters[0].basic_attack_type = ty;
        strike(&mut battle, "h0");
        assert_eq!(rain(&mut battle).is_none(), stops, "{ty:?}");
        let long = b().boss_stages.rain_dry_ticks;
        battle.tick_count += long;
        assert!(rain(&mut battle).is_some(), "{ty:?} for good");
    }
}

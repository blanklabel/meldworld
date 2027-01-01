use super::stages_tests::*;
use super::trial::tests::*;
use super::*;
use meld_proto::trials::{self, Mode, Watch, BOILER, LAMP, PARTS, PISTON};

fn her(n: usize) -> Battle {
    let mut battle = quiet(facing("termina", party(n), &b()));
    battle.tick();
    battle
}

fn part(battle: &Battle, name: &str) -> Option<String> {
    battle.fighters.iter().find(|f| f.alive && f.monster_kind.as_deref() == Some(name)).map(|f| f.combatant_id.clone())
}

fn on(battle: &Battle) -> Vec<&'static str> {
    PARTS.into_iter().filter(|p| part(battle, p).is_some()).collect()
}

fn whole(battle: &mut Battle) {
    let i = at(battle, "boss");
    let open = battle.trial.as_mut().unwrap().open.take();
    for _ in 0..3 * b().boss_stages.part_every_turns {
        battle.bolts_another_on(i);
    }
    battle.trial.as_mut().unwrap().open = open;
}

fn cogwright(battle: &Battle) -> String {
    let body = battle.trial.as_ref().unwrap().open.as_ref().unwrap().bodies[0];
    battle.fighters[body].combatant_id.clone()
}

fn breaks(battle: &mut Battle, name: &str) {
    let i = at(battle, &part(battle, name).unwrap());
    battle.fall(i);
}

fn hp(battle: &Battle, id: &str) -> i32 {
    battle.fighters[at(battle, id)].hp
}

fn cold(n: usize, whole_first: bool) -> Battle {
    let mut battle = brought_to(her(n), 0.3, "3");
    if whole_first {
        whole(&mut battle);
    } else {
        on(&battle).into_iter().for_each(|p| breaks(&mut battle, p));
    }
    opens(&mut battle, Watch::ColdStart);
    battle
}

fn lit(battle: &Battle) -> Option<String> {
    wearing(battle, trials::BARE_TOKEN).pop()
}

fn mending(n: usize) -> Battle {
    let mut battle = brought_to(her(n), 0.6, "2");
    opens(&mut battle, Watch::Body);
    battle
}

#[test]
fn each_stage_has_its_own_moves_and_she_fights_on_through_them() {
    let mut battle = her(4);
    for (n, watch) in [("1", Watch::Signals), ("2", Watch::Body), ("3", Watch::ColdStart), ("3", Watch::Express)] {
        wait(&mut battle, |b| stage(b).as_deref() == Some(n) && b.open_trial().is_some_and(|t| t.watch == watch));
        assert_eq!(battle.open_trial().unwrap().mode, Mode::Acts);
    }
}

#[test]
fn she_bolts_on_one_part_after_another_and_each_makes_her_cast_harder() {
    let mut battle = her(4);
    let i = at(&battle, "boss");
    assert_eq!(on(&battle), [LAMP]);
    let (one, before) = (battle.built(), battle.fighters.len());
    whole(&mut battle);
    assert_eq!(on(&battle), PARTS);
    assert_eq!(battle.fighters.len(), before + 2);
    assert_eq!((one, battle.built()), (1, 3));
    battle.casts(true);
    battle.active_actor = Some(i);
    assert!(battle.built_power(i) > 1.0);
    breaks(&mut battle, PISTON);
    whole(&mut battle);
    assert_eq!(on(&battle), PARTS, "what is broken off comes back");
}

#[test]
fn without_her_lamp_there_are_no_signals_and_breaking_it_in_the_middle_pays_nothing() {
    let mut battle = her(4);
    opens(&mut battle, Watch::Signals);
    breaks(&mut battle, LAMP);
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!((said(&events, "trial_answered"), said(&events, "trial_missed")), (0, 0));
    let began = battle.tick_count;
    opens(&mut battle, Watch::Signals);
    assert!(battle.tick_count - began >= b().boss_stages.lamp_rest_ticks);
    assert!(part(&battle, LAMP).is_some());
}

#[test]
fn her_piston_brings_the_next_blow_on() {
    let mut battle = her(4);
    let i = at(&battle, "boss");
    battle.fighters[i].gauge = 0.0;
    battle.the_piston_follows(i);
    assert_eq!(battle.fighters[i].gauge, 0.0);
    whole(&mut battle);
    battle.the_piston_follows(i);
    assert_eq!(battle.fighters[i].gauge, b().boss_stages.piston_charges);
}

#[test]
fn her_fire_is_the_boilers_and_skills_burst_it_over_everybody() {
    let mut battle = her(4);
    let i = at(&battle, "boss");
    assert!(!battle.has_the_part_for(i, "brimstone_vent") && battle.has_the_part_for(i, "piston_fist"));
    whole(&mut battle);
    assert!(battle.has_the_part_for(i, "brimstone_vent"));
    let boiler = part(&battle, BOILER).unwrap();
    battle.fighters[0].class_key = "explorer".into();
    let full = hp(&battle, "h3");
    for n in 1..=b().boss_stages.boiler_skills {
        assert!(part(&battle, BOILER).is_some(), "burst after {n}");
        strike(&mut battle, "h1");
        let events = order(&mut battle, "h0", BattleActionKind::Skill, Some("trailblaze"), Some("boss"));
        let last = n == b().boss_stages.boiler_skills;
        assert_eq!(said(&events, trials::BURST_STATUS), usize::from(last));
        if !last {
            battle.tick();
            assert!(token(&battle, &boiler, trials::HEAT_TOKEN).is_some());
            assert_eq!(hp(&battle, "h3"), full);
        }
    }
    assert!(part(&battle, BOILER).is_none());
    assert!(hp(&battle, "h3") < full);
}

#[test]
fn the_cogwright_puts_her_back_together_and_a_blow_sets_him_back() {
    let mut battle = mending(4);
    let ticks = b().boss_stages.mend_ticks;
    let him = cogwright(&battle);
    on(&battle).into_iter().for_each(|p| breaks(&mut battle, p));
    let start = battle.tick_count;
    for _ in 0..3 {
        while battle.tick_count + 2 < battle.trial.as_ref().unwrap().open.as_ref().unwrap().turns_at {
            battle.fighters.iter_mut().for_each(|f| f.gauge = 0.0);
            battle.tick();
        }
        let i = at(&battle, &him);
        battle.fighters[i].hp = battle.fighters[i].max_hp;
        cut(&mut battle, "h0", &him);
        if battle.open_trial().is_none() {
            return;
        }
    }
    assert!(battle.tick_count - start > 2 * ticks && on(&battle).is_empty(), "he never got to it");
    let events = wait(&mut battle, |b| !on(b).is_empty());
    assert_eq!((said(&events, trials::MENDED_STATUS), on(&battle)), (1, vec![LAMP]));
}

#[test]
fn with_nothing_to_put_back_he_mends_her_and_felling_him_takes_all_of_it_off() {
    let mut battle = mending(4);
    whole(&mut battle);
    let before = hp(&battle, "boss");
    wait(&mut battle, |b| hp(b, "boss") > before);
    let i = at(&battle, &cogwright(&battle));
    battle.fall(i);
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_answered"), 1);
    assert!(on(&battle).is_empty());
}

#[test]
fn the_current_goes_round_her_parts_and_quicker_each_time() {
    let mut battle = cold(4, true);
    let (mut seen, mut lengths, mut since) = (Vec::new(), Vec::new(), 0);
    let events = wait(&mut battle, |b| {
        let now = lit(b);
        match (now, seen.len() > lengths.len()) {
            (Some(p), false) => {
                seen.push(p);
                since = b.tick_count;
            }
            (None, true) => lengths.push(b.tick_count - since),
            _ => {}
        }
        b.open_trial().is_none()
    });
    assert_eq!(seen.len(), b().boss_stages.start_beats);
    assert!(seen.windows(2).all(|w| w[0] != w[1]));
    assert!(lengths.windows(2).all(|w| w[1] <= w[0]) && lengths.last() < lengths.first(), "{lengths:?}");
    assert_eq!((said(&events, "trial_missed"), on(&battle)), (1, PARTS.to_vec()));
}

#[test]
fn a_part_left_alone_does_its_work_and_she_heals_for_every_one_still_on() {
    let mut battle = cold(4, true);
    let (full, was) = (battle.fighters.iter().filter(|f| f.kind == CombatantKind::Player).map(|f| f.hp).sum::<i32>(), hp(&battle, "boss"));
    let sum = |b: &Battle| b.fighters.iter().filter(|f| f.kind == CombatantKind::Player).map(|f| f.hp).sum::<i32>();
    wait(&mut battle, |b| lit(b).is_some());
    assert_eq!(sum(&battle), full);
    wait(&mut battle, |b| lit(b).is_none());
    assert!(sum(&battle) < full);
    wait(&mut battle, |b| b.open_trial().is_none());
    let back = f64::from(hp(&battle, "boss") - was) / f64::from(battle.fighters[at(&battle, "boss")].max_hp);
    assert!((back - 3.0 * b().boss_stages.start_heal).abs() < 0.01, "{back}");
}

#[test]
fn striking_what_the_current_is_in_takes_her_apart_and_striking_anything_else_hurts() {
    let mut battle = cold(4, true);
    let dark = part(&battle, LAMP).unwrap();
    let full = hp(&battle, "h0");
    cut(&mut battle, "h0", &dark);
    assert!(hp(&battle, "h0") < full && part(&battle, LAMP).is_some());
    let (mut blows, mut events) = (0, Vec::new());
    while battle.open_trial().is_some() {
        events.extend(wait(&mut battle, |b| lit(b).is_some()));
        let now = lit(&battle).unwrap();
        events.extend(cut(&mut battle, "h1", &now));
        events.extend(battle.tick());
        blows += 1;
    }
    assert_eq!((blows, said(&events, "trial_answered")), (6, 1), "two for each that was on her");
    assert!(on(&battle).is_empty());
}

#[test]
fn parts_put_on_in_a_hurry_come_off_at_a_touch_and_so_they_do_for_a_hero_alone() {
    for (n, first) in [(4, false), (1, true)] {
        let mut battle = cold(n, first);
        assert_eq!(on(&battle), PARTS);
        for _ in 0..3 {
            wait(&mut battle, |b| lit(b).is_some());
            let now = lit(&battle).unwrap();
            cut(&mut battle, "h0", &now);
            battle.tick();
        }
        assert!(battle.open_trial().is_none(), "{n}");
        assert!(on(&battle).is_empty());
    }
}

#[test]
fn a_blow_at_everybody_is_no_answer_to_a_cold_start() {
    let mut battle = cold(4, true);
    wait(&mut battle, |b| lit(b).is_some());
    for p in PARTS {
        let i = at(&battle, &part(&battle, p).unwrap());
        battle.apply_typed_damage(i, 1_000_000, DamageType::Slash);
    }
    battle.tick();
    assert_eq!(on(&battle), PARTS);
}

#[test]
fn the_last_train_is_lit_twice_and_a_wrong_guard_puts_out_half() {
    let mut battle = brought_to(her(4), 0.3, "3");
    opens(&mut battle, Watch::Express);
    let left = |b: &Battle| token(b, "boss", "trial_count:");
    assert_eq!(left(&battle).as_deref(), Some("8"));
    let right = |battle: &mut Battle| {
        let on = marked(battle).unwrap();
        defend(battle, &on)
    };
    let wrong = |battle: &mut Battle| {
        let on = marked(battle).unwrap();
        let other = (0..4).map(|i| format!("h{i}")).find(|h| *h != on).unwrap();
        defend(battle, &other);
    };
    for _ in 0..3 {
        right(&mut battle);
    }
    wrong(&mut battle);
    assert_eq!(left(&battle).as_deref(), Some("8"));
    for _ in 0..6 {
        right(&mut battle);
    }
    wrong(&mut battle);
    assert_eq!(left(&battle).as_deref(), Some("4"), "the first time round is done with");
    let events: Vec<Event> = (0..4).flat_map(|_| right(&mut battle)).collect();
    assert_eq!(said(&events, "trial_answered"), 1);
}

#[test]
fn a_winder_that_got_away_to_her_has_a_piston_on_her_already() {
    let mut battle = quiet(facing("termina", party(4), &b()));
    battle.wind_tighter(2.0);
    battle.tick();
    assert_eq!(on(&battle), [LAMP, PISTON]);
}

#[test]
fn enough_blows_fell_the_cogwright_however_soft_they_are() {
    for (n, most) in [(4, b().boss_stages.mender_blows), (1, b().boss_stages.lone_mender_blows)] {
        let mut battle = mending(n);
        let him = cogwright(&battle);
        let i = at(&battle, &him);
        (battle.fighters[i].max_hp, battle.fighters[i].hp) = (1_000_000, 1_000_000);
        let mut events = Vec::new();
        for blow in 1..=most {
            assert!(battle.fighters[i].fade.is_none() && battle.fighters[i].alive, "{n}: {blow}");
            events.extend(cut(&mut battle, "h0", &him));
        }
        events.extend(battle.tick());
        assert_eq!(said(&events, "trial_answered"), 1, "{n}");
    }
}

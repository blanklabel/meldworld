use super::*;
use meld_proto::abilities::{AbilityEffect, AbilityEffectKind, AbilityTarget, ScalingBase, Tell, Told};

pub(super) fn blow(ticks: i32) -> MonsterAbility {
    MonsterAbility {
        form: None,
        tell: None,
        ability_kind: "charge".into(),
        callout_text: "Charge!".into(),
        weight: 1,
        cooldown_ticks: 0,
        telegraph_ticks: ticks,
        when: None,
        min_level: 1,
        effects: vec![AbilityEffect {
            effect_kind: AbilityEffectKind::Damage,
            scaling_base: Some(ScalingBase::Attack),
            coefficient: Some(2.0),
            damage_type: Some(DamageType::Blunt),
            target: AbilityTarget::SingleEnemy,
            status_name: None,
            duration_ticks: None,
            steal_target_kind: None,
        }],
    }
}

fn fight(heroes: usize) -> Battle {
    facing(heroes, Tell::Jaws)
}

fn facing(heroes: usize, tell: Tell) -> Battle {
    let mut b = Balance::load_default().unwrap();
    b.battle.crit_chance_base = 0.0;
    b.battle.crit_chance_per_dex = 0.0;
    let party = (0..heroes)
        .map(|i| {
            Fighter::new(
                format!("h{i}"), CombatantKind::Player, Some(format!("p{i}")), None, 1, 400, 20, 0, 60,
            )
        })
        .collect();
    let mut m = Fighter::new("m".into(), CombatantKind::Monster, None, Some("boar".into()), 1, 1000, 20, 0, 60);
    m.abilities = vec![MonsterAbility { tell: Some(tell), ..blow(5) }];
    let mut battle = Battle::new("b".into(), EncounterClass::Standard, party, vec![m], &b, 7);
    battle.skip_opening();
    battle
}

fn wind_up(battle: &mut Battle) -> (u64, Option<Id>) {
    let i = battle.idx("m").unwrap();
    let mut events = Vec::new();
    assert!(battle.begin_ability(i, 0, &mut events).is_none());
    match events.pop() {
        Some(Event::TelegraphStarted { executes_at_tick, target_id, .. }) => (executes_at_tick, target_id),
        other => panic!("{other:?}"),
    }
}

fn creature(battle: &Battle) -> &Fighter {
    &battle.fighters[battle.idx("m").unwrap()]
}

fn hit(battle: &mut Battle, amount: i32, crit: bool) -> Resolution {
    let h = battle.idx("h0").unwrap();
    hit_by(battle, h, amount, crit)
}

fn hit_by(battle: &mut Battle, h: usize, amount: i32, crit: bool) -> Resolution {
    let m = battle.idx("m").unwrap();
    battle.active_actor = Some(h);
    let mut effects = battle.apply_damage(m, amount);
    battle.active_actor = None;
    if let Some(e) = effects.iter_mut().find(|e| crit && e.kind == EffectKind::Damage) {
        e.status = Some("crit".into());
    }
    let res = battle.resolution(h, BattleActionKind::Attack, None, effects);
    battle.stamped(res)
}

fn said(res: &Resolution, status: &str) -> usize {
    res.effects.iter().filter(|e| e.status.as_deref() == Some(status)).count()
}

fn told(battle: &Battle) -> Option<Told> {
    Told::read(&creature(battle).build_wire_statuses())
}

/// Lets it land, or not, and says what it did to each hero.
fn let_it_land(battle: &mut Battle, at: u64) -> Vec<i32> {
    let before: Vec<i32> = heroes(battle).map(|f| f.hp).collect();
    while battle.tick_count() < at {
        assert!(!battle.ended, "the fight ended first");
        battle.tick();
    }
    before.iter().zip(heroes(battle)).map(|(b, f)| b - f.hp).collect()
}

fn heroes(battle: &Battle) -> impl Iterator<Item = &Fighter> {
    battle.fighters.iter().filter(|f| f.kind == CombatantKind::Player)
}

/// What the charge does to a hero who does nothing about it.
fn whole(b: &Battle) -> i32 {
    (40.0 * b.windups.hits) as i32
}

#[test]
fn jaws_wait_for_the_turn_of_the_hero_they_are_for_and_hit_that_hero() {
    let mut battle = fight(3);
    battle.fighters.iter_mut().for_each(|f| f.gauge = 0.4);
    let (at, target) = wind_up(&mut battle);
    let t = battle.idx(&target.expect("it names somebody")).unwrap();
    let mut ready = None;
    while battle.tick_count() < at - 1 {
        for e in battle.tick() {
            if matches!(&e, Event::TurnReady { combatant_id } if battle.idx(combatant_id) == Some(t)) {
                ready = Some(battle.tick_count());
            }
        }
    }
    let ready = ready.expect("it landed before its target could guard");
    assert!(at - ready >= battle.windups.jaws_notice_ticks - 1, "{ready} to {at}");
    let took = let_it_land(&mut battle, at);
    assert_eq!(took.iter().enumerate().filter(|(_, d)| **d > 0).map(|(i, _)| i).collect::<Vec<_>>(), [t]);
}

#[test]
fn a_slow_hero_does_not_hold_the_jaws_open_for_ever() {
    let mut battle = fight(1);
    battle.fighters[0].speed_stat = 1;
    let (at, _) = wind_up(&mut battle);
    assert_eq!(at, battle.tick_count() + battle.windups.jaws_ticks_max);
}

#[test]
fn jaws_pass_over_a_hero_who_cannot_guard_in_time() {
    let mut battle = fight(2);
    let slow = battle.idx("h0").unwrap();
    (battle.fighters[slow].hp, battle.fighters[slow].speed_stat, battle.fighters[slow].gauge) = (1, 1, 0.0);
    let (_, target) = wind_up(&mut battle);
    assert_eq!(target.as_deref(), Some("h1"), "the weakest could not have answered");
}

/// The one thing people expect of a bite: guard against it. Hitting it does nothing.
#[test]
fn only_a_guard_answers_jaws() {
    let mut open = fight(1);
    let (at, _) = wind_up(&mut open);
    assert_eq!(said(&hit(&mut open, 900, true), INTERRUPTED_STATUS), 0, "a blow stopped it");
    assert_eq!(let_it_land(&mut open, at), [whole(&open)]);
    assert!(!creature(&open).staggered);

    let mut shut = fight(1);
    let (at, _) = wind_up(&mut shut);
    shut.resolve_defend(0, None, false);
    let took = let_it_land(&mut shut, at)[0];
    let guard = (1.0 - shut.defend_reduction) * shut.windups.jaws_guarded;
    assert_eq!(took, (f64::from(whole(&shut)) * guard) as i32);
    assert!(creature(&shut).staggered, "biting a guard leaves it open");
}

#[test]
fn plates_count_blows_and_not_what_they_weigh() {
    let mut battle = facing(1, Tell::Plates);
    let (at, _) = wind_up(&mut battle);
    let all = battle.windups.plates;
    assert!(all >= 3, "a lot of hits");
    for left in (1..all).rev() {
        let res = hit(&mut battle, 200, true);
        assert_eq!((said(&res, INTERRUPTED_STATUS), said(&res, BLOCKED)), (0, 1));
        assert_eq!(told(&battle), Some(Told { tell: Tell::Plates, left, of: all }));
    }
    assert_eq!(said(&hit(&mut battle, 1, false), INTERRUPTED_STATUS), 1);
    assert_eq!(creature(&battle).hp, 1000, "every one of them was stopped");
    hit(&mut battle, 10, false);
    assert!(creature(&battle).hp < 1000, "nothing left to hide behind");
    assert_eq!(let_it_land(&mut battle, at), [0]);
}

#[test]
fn a_creature_further_down_has_more_plates() {
    let mut battle = facing(1, Tell::Plates);
    let mut plates = |level| {
        let m = battle.idx("m").unwrap();
        battle.fighters[m].level = level;
        battle.start_wind_up(m, 0);
        battle.fighters[m].channel.unwrap().plates
    };
    let seen: Vec<u8> = [1, 10, 20, 40, 80, 120].map(&mut plates).to_vec();
    assert!(seen.is_sorted() && seen[0] < seen[2] && seen[2] < seen[4], "{seen:?}");
    assert_eq!((seen[0], seen[5]), (battle.windups.plates, battle.windups.plates_most));
}

#[test]
fn poison_is_behind_the_plates_already() {
    let mut battle = facing(1, Tell::Plates);
    wind_up(&mut battle);
    let m = battle.idx("m").unwrap();
    battle.apply_typed_damage(m, 30, DamageType::Poison);
    assert!(creature(&battle).hp < 1000);
    assert_eq!(told(&battle).unwrap().left, battle.windups.plates);
}

#[test]
fn each_of_a_shifter_s_blades_breaks_a_plate() {
    let mut battle = facing(1, Tell::Plates);
    let h = battle.idx("h0").unwrap();
    battle.fighters[h].twin = true;
    wind_up(&mut battle);
    battle.active_actor = Some(h);
    let res = battle.resolve_attack(h, "m", None).unwrap();
    battle.active_actor = None;
    assert_eq!(said(&battle.stamped(res), BLOCKED), 2);
    assert_eq!((told(&battle).unwrap().left, creature(&battle).hp), (battle.windups.plates - 2, 1000));
}

#[test]
fn every_plate_broken_takes_its_share_off_the_blow() {
    let mut battle = facing(1, Tell::Plates);
    let (at, _) = wind_up(&mut battle);
    hit(&mut battle, 1, false);
    let all = f64::from(battle.windups.plates);
    assert_eq!(let_it_land(&mut battle, at), [(f64::from(whole(&battle)) * (all - 1.0) / all) as i32]);
}

#[test]
fn one_turn_is_one_blow_however_often_it_lands() {
    let mut battle = facing(1, Tell::Plates);
    wind_up(&mut battle);
    let m = battle.idx("m").unwrap();
    battle.active_actor = Some(0);
    let mut effects = battle.apply_damage(m, 5);
    effects.extend(battle.apply_damage(m, 5));
    battle.active_actor = None;
    let res = battle.resolution(0, BattleActionKind::Skill, None, effects);
    battle.stamped(res);
    assert_eq!(told(&battle).unwrap().left, battle.windups.plates - 1);
}

#[test]
fn only_a_crit_puts_out_the_eye() {
    let mut battle = facing(1, Tell::Eye);
    let (at, _) = wind_up(&mut battle);
    for _ in 0..8 {
        assert_eq!(said(&hit(&mut battle, 100, false), INTERRUPTED_STATUS), 0);
    }
    assert_eq!(said(&hit(&mut battle, 1, true), INTERRUPTED_STATUS), 1);
    assert_eq!(let_it_land(&mut battle, at), [0]);
}

/// A crit nobody can bring about is a coin toss: waiting has to be worth it.
#[test]
fn the_longer_the_eye_stares_the_likelier_a_crit_on_it() {
    let mut battle = facing(1, Tell::Eye);
    let m = battle.idx("m").unwrap();
    assert_eq!(battle.eye_opens(m), 0.0);
    let (at, _) = wind_up(&mut battle);
    let crits = |b: &mut Battle| (0..400).filter(|_| b.roll_crit(0, m)).count();
    let early = crits(&mut battle);
    battle.tick_count = at - 1;
    let late = crits(&mut battle);
    assert!(early > 0 && early * 3 < late && late > 300, "{early} then {late} of 400");
    assert_eq!((0..400).filter(|_| battle.roll_crit(m, 0)).count(), 0, "only on the eye");
}

#[test]
fn what_is_swollen_goes_flat_if_nobody_touches_it() {
    let mut battle = facing(2, Tell::Swell);
    let (at, target) = wind_up(&mut battle);
    assert_eq!(target, None, "it is for nobody until somebody strikes it");
    assert_eq!(let_it_land(&mut battle, at), [0, 0]);
    assert!(creature(&battle).staggered && creature(&battle).channel.is_none());
}

#[test]
fn what_is_swollen_bursts_on_whoever_strikes_it_first() {
    let mut battle = facing(2, Tell::Swell);
    let (at, _) = wind_up(&mut battle);
    hit(&mut battle, 1, true);
    let burst = creature(&battle).channel.expect("it is going off").lands_at;
    assert!(burst < at);
    match &battle.pending_events[..] {
        [Event::TelegraphStarted { target_id, executes_at_tick, .. }] => {
            assert_eq!((target_id.as_deref(), *executes_at_tick), (Some("h0"), burst));
        }
        other => panic!("{other:?}"),
    }
    let m = battle.idx("m").unwrap();
    battle.strain(1, m, false);
    assert_eq!(let_it_land(&mut battle, burst), [whole(&battle), 0], "the second blow is not blamed");
    assert!(!creature(&battle).staggered);
}

/// Or a Psyker could not help setting it off.
#[test]
fn a_held_focus_does_not_burst_it_and_a_new_order_does() {
    let mut battle = facing(1, Tell::Swell);
    let m = battle.idx("m").unwrap();
    battle.fighters[0].focus_max = 2;
    let (at, _) = wind_up(&mut battle);
    hit(&mut battle, 1, false);
    assert_eq!(creature(&battle).channel.unwrap().lands_at, at);
    battle.aimed_at = vec!["m".into()];
    battle.strain(0, m, false);
    assert!(creature(&battle).channel.unwrap().lands_at < at);
}

#[test]
fn only_a_creatures_next_wind_up_after_a_stopped_one_turns_to_jaws() {
    for tell in Tell::ALL {
        let mut boss = facing(1, tell);
        let m = boss.idx("m").unwrap();
        for (kind, says) in [("rustfang", tell), ("briarlord", Tell::Jaws)] {
            boss.fighters[m].boss_kind = kind.into();
            wind_up(&mut boss);
            assert_eq!(told(&boss).map(|t| t.tell), Some(says), "{kind}'s {tell:?}");
            boss.fighters[m].channel = None;
        }

        let mut next = facing(1, tell);
        next.fighters[m].gauge_guard_turns = 2;
        wind_up(&mut next);
        let wants = if tell == Tell::Swell { Tell::Swell } else { Tell::Jaws };
        assert_eq!(told(&next).map(|t| t.tell), Some(wants), "{tell:?} after a stopped one");
    }
}

#[test]
fn only_a_knock_stops_a_boss() {
    let mut battle = fight(1);
    wind_up(&mut battle);
    let m = battle.idx("m").unwrap();
    battle.fighters[m].boss_kind = "briarlord".into();
    assert_eq!(said(&hit(&mut battle, 900, true), INTERRUPTED_STATUS), 0);
    assert!(battle.deny_gauge(m, Some(0.1)));
    assert_eq!(said(&hit(&mut battle, 1, false), INTERRUPTED_STATUS), 1);
}

#[test]
fn a_knock_stops_every_kind() {
    for tell in Tell::ALL {
        let mut battle = facing(1, tell);
        wind_up(&mut battle);
        let m = battle.idx("m").unwrap();
        assert!(battle.deny_gauge(m, Some(0.1)));
        let res = hit(&mut battle, 1, false);
        assert_eq!(said(&res, INTERRUPTED_STATUS), 1, "{tell:?}");
        assert!(creature(&battle).staggered && creature(&battle).channel.is_none(), "{tell:?}");
        assert!(!creature(&battle).rebuke_pending, "{tell:?}");
        for _ in 0..battle.windup_ticks_min {
            assert!(!battle.tick().iter().any(|e| matches!(e, Event::Resolved(r) if r.actor_id == "m")), "{tell:?}");
        }
    }
}

#[test]
fn the_wind_up_after_a_stopped_one_gets_through() {
    let mut battle = facing(1, Tell::Eye);
    wind_up(&mut battle);
    hit(&mut battle, 1, true);
    wind_up(&mut battle);
    let m = battle.idx("m").unwrap();
    assert!(!battle.deny_gauge(m, None));
    assert_eq!(said(&hit(&mut battle, 400, true), INTERRUPTED_STATUS), 0);
    assert!(creature(&battle).channel.is_some());
}

#[test]
fn a_creature_that_starts_fading_drops_its_wind_up_and_a_boss_does_not() {
    for (boss, stops) in [("", 1), ("briarlord", 0)] {
        let mut battle = fight(1);
        let m = battle.idx("m").unwrap();
        battle.fighters[m].boss_kind = boss.into();
        let (lands, _) = wind_up(&mut battle);
        let res = hit(&mut battle, 1000, false);
        assert!(creature(&battle).fade.is_some() && said(&res, INTERRUPTED_STATUS) == stops, "{boss:?}");
        while battle.tick_count() <= lands && !battle.ended {
            battle.tick();
        }
        assert_eq!(battle.combatant_hp("h0") == Some(400), stops == 1, "{boss:?}");
    }
}

#[test]
fn a_blow_just_before_its_turn_sends_a_creature_back_once() {
    let mut battle = fight(1);
    let m = battle.idx("m").unwrap();
    battle.fighters[m].gauge = battle.cut_off_from - 0.01;
    assert_eq!(said(&hit(&mut battle, 5, false), CUT_OFF_STATUS), 0);
    battle.fighters[m].gauge = 0.95;
    let res = hit(&mut battle, 5, false);
    assert_eq!((said(&res, CUT_OFF_STATUS), said(&res, RECOIL_STATUS)), (1, 1));
    assert!((creature(&battle).gauge - (0.95 - battle.cut_off_gauge_loss)).abs() < 1e-9);
    battle.fighters[m].gauge = 0.95;
    assert_eq!(said(&hit(&mut battle, 5, false), CUT_OFF_STATUS), 0, "twice in one turn");
    battle.reset_gauge(m);
    battle.fighters[m].gauge = 0.95;
    assert_eq!(said(&hit(&mut battle, 5, false), CUT_OFF_STATUS), 1, "never again");
    battle.reset_gauge(m);
    battle.fighters[m].gauge = 0.95;
    battle.fighters[m].boss_kind = "briarlord".into();
    assert_eq!(said(&hit(&mut battle, 5, false), CUT_OFF_STATUS), 0, "a boss gave ground");
}

#[test]
fn a_party_that_only_cuts_in_still_gets_hit() {
    let mut battle = facing(4, Tell::Eye);
    let m = battle.idx("m").unwrap();
    battle.fighters[m].max_hp = 1_000_000;
    battle.fighters[m].hp = 1_000_000;
    let mut acted = 0;
    for _ in 0..3000 {
        for e in battle.tick() {
            acted += u32::from(matches!(e, Event::Resolved(r) if r.actor_id == "m"));
        }
        let c = creature(&battle);
        if c.channel.is_some() || c.gauge >= battle.cut_off_from {
            hit(&mut battle, 1, true);
        }
        for h in battle.fighters.iter_mut().filter(|f| f.kind == CombatantKind::Player) {
            h.hp = 400;
        }
    }
    let unhindered = 3000 / (battle.charge_ticks(m, 1.0) + battle.windups.eye_ticks);
    assert!(u64::from(acted) * 4 >= unhindered, "{acted} of {unhindered}");
}

#[test]
fn guarding_halves_a_creatures_ability() {
    let dealt = |guard: bool| {
        let mut battle = fight(1);
        battle.fighters[0].defending = guard;
        battle.apply_ability_damage(0, 100, DamageType::Fire);
        400 - battle.fighters[0].hp
    };
    assert_eq!(f64::from(dealt(true)), f64::from(dealt(false)) * 0.5);
}

#[test]
fn a_wind_up_whose_target_is_gone_goes_to_another_and_says_so() {
    for how in ["dead", "phased"] {
        let mut battle = fight(3);
        let (at, target) = wind_up(&mut battle);
        let t = battle.idx(&target.unwrap()).unwrap();
        match how {
            "dead" => drop(battle.fall(t)),
            _ => battle.fighters[t].phased_until = at + 1,
        }
        let told: Vec<Id> = battle
            .tick()
            .into_iter()
            .filter_map(|e| match e {
                Event::TelegraphStarted { target_id, executes_at_tick, .. } => {
                    assert_eq!(executes_at_tick, at, "{how}");
                    target_id
                }
                _ => None,
            })
            .collect();
        assert_eq!(told.len(), 1, "{how}");
        assert_ne!(battle.idx(&told[0]), Some(t), "{how}");
        assert!(!battle.tick().iter().any(|e| matches!(e, Event::TelegraphStarted { .. })), "{how}: told twice");
        let full = battle.fighters[t].hp;
        while battle.tick_count() <= at {
            battle.tick();
        }
        assert_eq!(battle.fighters[t].hp, full, "{how}");
        assert!(battle.fighters[battle.idx(&told[0]).unwrap()].hp < 400, "{how}");
    }
}

#[test]
fn a_late_arrival_is_told_of_the_blows_in_the_air() {
    let mut battle = fight(2);
    assert!(battle.wind_ups().is_empty());
    let (at, target) = wind_up(&mut battle);
    match &battle.wind_ups()[..] {
        [Event::TelegraphStarted { executes_at_tick, target_id, .. }] => {
            assert_eq!((*executes_at_tick, target_id), (at, &target));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_guard_ends_with_a_failed_flee_or_a_lost_turn() {
    let mut battle = fight(1);
    battle.fighters[0].defending = true;
    battle.skipped_turn(0, "paralyzed");
    assert!(!battle.fighters[0].defending);
    battle.fighters[0].defending = true;
    battle.resolve_flee(0, None);
    assert!(!battle.fighters[0].defending);
}

#[test]
fn a_bar_is_never_shown_full_before_an_order_will_be_taken() {
    let b = Balance::load_default().unwrap();
    let party = (0..4)
        .map(|i| Fighter::new(format!("h{i}"), CombatantKind::Player, Some("p".into()), None, 1, 400, 20, 0, 90 + i * 10))
        .collect();
    let m = Fighter::new("m".into(), CombatantKind::Monster, None, Some("boar".into()), 1, 1000, 20, 0, 60);
    let mut battle = Battle::new("b".into(), EncounterClass::Standard, party, vec![m], &b, 7);
    battle.open(Opening::Surprise);
    assert!(battle.fighters.iter().any(|f| f.gauge >= 1.0), "a surprise hands somebody a turn");
    let mut taken = 0;
    for tick in 0..200 {
        battle.tick();
        let full: Vec<String> = battle.gauge_views().filter(|v| v.1 >= 1.0 && v.0 != "m").map(|v| v.0.to_string()).collect();
        for who in full {
            let order = battle.submit(&who, format!("{tick}{who}"), BattleActionKind::Attack, Some(vec!["m".into()]), None, None);
            assert!(order.is_ok(), "{who} at {tick}: {order:?}");
            taken += 1;
        }
    }
    assert!(taken > 4);
}

#[test]
fn answering_a_boss_weakens_its_wind_up_and_never_stops_it() {
    for tell in [Tell::Jaws, Tell::Plates, Tell::Eye, Tell::Swell] {
        let mut taken = [0, 0];
        for answer in [false, true] {
            let mut battle = facing(4, tell);
            let m = battle.idx("m").unwrap();
            battle.fighters[m].boss_kind = "nobody".into();
            for _ in 0..3 {
                let (_, target) = wind_up(&mut battle);
                match tell {
                    Tell::Jaws if answer => {
                        let t = battle.idx(target.as_deref().expect("it names somebody")).unwrap();
                        battle.fighters[t].defending = true;
                    }
                    Tell::Plates | Tell::Eye if answer => {
                        for h in 0..4 {
                            battle.plates_hit.clear();
                            hit_by(&mut battle, h, 1, true);
                        }
                    }
                    Tell::Swell if !answer => {
                        hit(&mut battle, 1, false);
                    }
                    _ => {}
                }
                let at = creature(&battle).channel.expect("it is still coming").lands_at;
                let took: i32 = let_it_land(&mut battle, at).iter().sum();
                assert!(took > 0, "{tell:?} answered {answer}: it never landed");
                assert!(!creature(&battle).staggered && creature(&battle).channel.is_none(), "{tell:?}");
                taken[usize::from(answer)] += took;
                battle.fighters.iter_mut().for_each(|f| (f.hp, f.defending, f.braced) = (f.max_hp, false, false));
            }
        }
        assert!(taken[1] < taken[0], "{tell:?}: {} answered, {} not", taken[1], taken[0]);
    }
}

#[test]
fn a_boss_knocked_back_again_and_again_answers_with_each_wind_up_in_turn() {
    for (kind, uses) in [("rustfang", 4), ("briarlord", 1), ("", 1)] {
        let mut battle = facing(4, Tell::Plates);
        let m = battle.idx("m").unwrap();
        battle.fighters[m].boss_kind = kind.into();
        battle.fighters[m].abilities = Tell::ALL
            .into_iter()
            .zip(1..)
            .map(|(tell, weight)| MonsterAbility { tell: Some(tell), weight, ..blow(5) })
            .collect();
        let mut used = std::collections::HashSet::new();
        for _ in 0..8 {
            let i = battle.rebuke(m).expect("it answers");
            used.insert(i);
            battle.start_wind_up(m, i);
            battle.fighters[m].channel = None;
        }
        assert_eq!(used.len(), uses, "{kind:?}");
    }
}

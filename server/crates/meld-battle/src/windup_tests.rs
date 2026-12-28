use super::*;
use meld_proto::abilities::{AbilityEffect, AbilityEffectKind, AbilityTarget, ScalingBase};

fn blow(ticks: i32) -> MonsterAbility {
    MonsterAbility {
        form: None,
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
    m.abilities = vec![blow(5)];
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
    let m = battle.idx("m").unwrap();
    let mut effects = battle.apply_damage(m, amount);
    if crit {
        effects[0].status = Some("crit".into());
    }
    let h = battle.idx("h0").unwrap();
    let res = battle.resolution(h, BattleActionKind::Attack, None, effects);
    battle.stamped(res)
}

fn said(res: &Resolution, status: &str) -> usize {
    res.effects.iter().filter(|e| e.status.as_deref() == Some(status)).count()
}

#[test]
fn a_wind_up_lasts_long_enough_to_answer_and_hits_who_it_said() {
    let mut battle = fight(3);
    let (at, target) = wind_up(&mut battle);
    assert_eq!(at, battle.tick_count() + battle.windup_ticks_min);
    let target = target.expect("it names somebody");
    let mut hurt = Vec::new();
    while battle.tick_count() < at {
        for e in battle.tick() {
            if let Event::Resolved(r) = e {
                if r.actor_id == "m" {
                    hurt.extend(r.effects.iter().filter(|e| e.kind == EffectKind::Damage).map(|e| e.target_id.clone()));
                }
            }
        }
    }
    assert_eq!(hurt, vec![target]);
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
fn a_knock_a_crit_or_enough_damage_stops_a_wind_up() {
    for how in ["knock", "crit", "damage"] {
        let mut battle = fight(1);
        let (at, _) = wind_up(&mut battle);
        let m = battle.idx("m").unwrap();
        let res = match how {
            "knock" => {
                assert!(battle.deny_gauge(m, Some(0.1)));
                hit(&mut battle, 1, false)
            }
            "crit" => hit(&mut battle, 1, true),
            _ => {
                let need = 1000.0 * battle.windup_break_fraction;
                assert_eq!(said(&hit(&mut battle, (need * 0.6) as i32, false), INTERRUPTED_STATUS), 0);
                assert!(creature(&battle).build_wire_statuses().contains(&"winding:60".to_string()));
                hit(&mut battle, (need * 0.6) as i32, false)
            }
        };
        assert_eq!(said(&res, INTERRUPTED_STATUS), 1, "{how}");
        assert!(creature(&battle).staggered && creature(&battle).channel.is_none(), "{how}");
        assert!(!creature(&battle).rebuke_pending, "{how}");
        while battle.tick_count() < at {
            assert!(!battle.tick().iter().any(|e| matches!(e, Event::Resolved(r) if r.actor_id == "m")), "{how}");
        }
    }
}

#[test]
fn the_wind_up_after_a_stopped_one_gets_through() {
    let mut battle = fight(1);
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
        while battle.tick_count() <= lands {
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
    let mut battle = fight(4);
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
    let unhindered = 3000 / (battle.charge_ticks(m, 1.0) + battle.windup_ticks_min);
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

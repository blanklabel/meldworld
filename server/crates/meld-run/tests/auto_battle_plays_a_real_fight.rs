use meld_balance::Balance;
use meld_battle::{Battle, Event, Opening};
use meld_proto::enums::{BattleActionKind, CharacterClass};
use meld_proto::skills::all_classes;
use meld_proto::tactics::{habits, Act, Body, Choice, Field, Habits, Stance};
use meld_run::{ability_effects::adrenaline_cost, build_battle, GearBonus, InstanceRun};

fn field(battle: &Battle) -> Field {
    let (heroes, foes) = battle.wire_combatants();
    Field::new(heroes.into_iter().map(|c| Body::of(c, true)).chain(foes.into_iter().map(|c| Body::of(c, false))))
}

fn send(battle: &mut Battle, id: &str, n: usize, order: &Choice) -> Result<Vec<Event>, meld_battle::Reject> {
    let on = order.target.clone().map(|t| vec![t]);
    let (action, skill, item) = match order.act {
        Act::Attack => (BattleActionKind::Attack, None, None),
        Act::Guard => (BattleActionKind::Defend, None, None),
        Act::Skill(k) => (BattleActionKind::Skill, Some(k.to_string()), None),
        Act::Item(k) => (BattleActionKind::Item, None, Some(k.to_string())),
        Act::Focus(verb, k) => (BattleActionKind::Skill, Some(format!("{verb}:{k}")), None),
        Act::Hold => (BattleActionKind::Skill, Some("hold".to_string()), None),
    };
    battle.submit(id, format!("a{n}"), action, on, skill, item)
}

fn fight(b: &Balance, classes: [CharacterClass; 4], level: i32, depth: f64, seed: u64, rules: impl Fn(&str) -> Habits) -> bool {
    let mut runs = InstanceRun::new("i".into(), 0, b, 0);
    let ids = ["h0", "h1", "h2", "h3"];
    runs.add_party(vec![("p".into(), "u".into(), classes[0], "r".into())]);
    runs.runs[0].hero_levels = vec![level; 4];
    runs.runs[0].hero_xp = vec![0; 4];
    runs.runs[0].run_level = level;
    let party: Vec<_> = ids.iter().zip(classes).map(|(id, c)| ("p".to_string(), id.to_string(), c, GearBonus::default())).collect();
    let mobs: Vec<_> = (0..3)
        .map(|i| meld_world::MonsterSpawn::dungeon_creature(b, format!("m{i}"), "forest", (level as f64 * 12.5 * depth) as i64, i, seed))
        .collect();
    let foes: Vec<_> = mobs.iter().enumerate().map(|(i, m)| (m, format!("e{i}"))).collect();
    let mut battle = build_battle("b".into(), &party, &foes, &runs, b, seed, &[None; 4], &[None; 4], Opening::Rolled);
    let cost = |key: &str| adrenaline_cost(key, b).unwrap_or(0);
    let over = |events: &[Event]| events.iter().any(|e| matches!(e, Event::Ended { .. }));
    for tick in 0..8_000 {
        let mut events = battle.tick();
        for (n, id) in ids.iter().enumerate() {
            let mut casts = 0;
            while !over(&events) && battle.awaiting_turn(id) && casts < 8 {
                let class = meld_run::class_key(classes[n]);
                let order = field(&battle).order(id, &[], cost, &rules(class));
                match send(&mut battle, id, tick * 100 + n * 10 + casts, &order) {
                    Ok(more) => events.extend(more),
                    Err(e) => panic!("{class} at level {level} was refused {order:?}: {e:?}"),
                }
                casts += 1;
            }
            assert!(casts < 8, "{:?} never ends its turn", classes[n]);
        }
        if over(&events) {
            return battle.wire_combatants().0.iter().any(|c| c.hp > 0);
        }
    }
    // Four healers can outlast what they cannot kill.
    false
}

#[test]
fn every_order_auto_battle_gives_is_taken_and_no_class_does_better_by_only_swinging() {
    let b = Balance::load_default().unwrap();
    let mut all = [0; 2];
    for class in all_classes() {
        let party = [meld_proto::equipment::class_from_key(&class).unwrap(); 4];
        let mut won = [0; 2];
        for level in [1, 5, 10, 20, 35, 50, 75, 100, 150, 200, 255] {
            for (depth, seed) in [(1.6, 1), (1.6, 2), (2.2, 3), (2.2, 4)] {
                won[0] += fight(&b, party, level, depth, seed, |c| habits(c, Stance::Steady)) as i32;
                won[1] += fight(&b, party, level, depth, seed, |_| Habits::default()) as i32;
            }
        }
        assert!(won[0] + 3 >= won[1], "{class} on its habits won {} of 44, only swinging {}", won[0], won[1]);
        all = [all[0] + won[0], all[1] + won[1]];
    }
    assert!(all[0] > all[1] + 60, "{all:?}");
}

#[test]
fn no_stance_gives_an_order_that_is_refused() {
    let b = Balance::load_default().unwrap();
    for class in all_classes() {
        let class = meld_proto::equipment::class_from_key(&class).unwrap();
        let party = [class, CharacterClass::Resonant, CharacterClass::Hunter, class];
        for stance in Stance::ALL {
            for level in [5, 35, 100, 255] {
                fight(&b, party, level, 1.6, level as u64, |c| habits(c, stance));
            }
        }
    }
}

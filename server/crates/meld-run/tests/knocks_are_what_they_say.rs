use meld_balance::Balance;
use meld_proto::enums::{BattleActionKind, CharacterClass};
use meld_proto::skills::{skills_for_class, Target};
use meld_run::{ability_effects::knock, build_battle, class_key, GearBonus, InstanceRun};

const CLASSES: [CharacterClass; 10] = [
    CharacterClass::Explorer,
    CharacterClass::Hunter,
    CharacterClass::Psyker,
    CharacterClass::Resonant,
    CharacterClass::Shifter,
    CharacterClass::Smithwright,
    CharacterClass::Keeper,
    CharacterClass::IronHull,
    CharacterClass::RiftKnight,
    CharacterClass::PhoenixGuard,
];

#[test]
fn every_skill_takes_the_turn_it_says_it_does() {
    let mut b = Balance::load_default().unwrap();
    b.battle.crit_chance_base = 0.0;
    b.battle.crit_chance_per_dex = 0.0;
    b.battle.cut_off_from = 2.0;
    b.battle.hunter_power_strike_cost = 0;
    b.battle.hunter_second_wind_cost = 0;
    b.battle.hunter_snare_cost = 0;
    b.battle.hunter_frenzy_cost = 0;
    let mob = meld_world::MonsterSpawn::dungeon_creature(&b, "m".into(), "tundra", 60_000, 2, 1);
    let mut tried = 0;
    for class in CLASSES {
        for def in skills_for_class(class_key(class)) {
            if !matches!(def.target, Target::Enemy | Target::AllEnemies) || def.requires.is_some() {
                continue;
            }
            let mut runs = InstanceRun::new("i".into(), 0, &b, 0);
            runs.add_party(vec![("p".into(), "u".into(), class, "r".into())]);
            runs.runs[0].hero_levels = vec![255];
            runs.runs[0].hero_xp = vec![0];
            runs.runs[0].run_level = 255;
            let party = [("p".to_string(), "h".to_string(), class, GearBonus::default())];
            let mut battle = build_battle(
                "b".into(), &party, &[(&mob, "e".into())], &runs, &b, 1, &[None], &[None],
                meld_battle::Opening::Rolled,
            );
            let gauge = |battle: &meld_battle::Battle| battle.wire_combatants().1[0].gauge;
            let mut before = 0.0;
            let sent = (0..400).any(|n| {
                battle.tick();
                before = gauge(&battle);
                if !(0.2..0.99).contains(&before) {
                    return false;
                }
                let kind = if class == CharacterClass::Psyker { format!("cast:{}", def.key) } else { def.key.into() };
                battle.submit("h", format!("a{n}"), BattleActionKind::Skill, Some(vec!["e".into()]), Some(kind), None).is_ok()
            });
            assert!(sent, "{} was never let off", def.key);
            let left = (before - knock(def.key, &b).unwrap_or(0.0)).max(0.0);
            assert!((gauge(&battle) - left).abs() < 1e-6, "{}: {before} -> {}, said {left}", def.key, gauge(&battle));
            tried += 1;
        }
    }
    assert!(tried > 25, "{tried}");
}

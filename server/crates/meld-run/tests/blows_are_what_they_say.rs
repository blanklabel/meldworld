use meld_balance::Balance;
use meld_proto::enums::{BattleActionKind, CharacterClass};
use meld_proto::skills::{skills_for_class, Purpose};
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

/// What one blow takes off a creature with nothing to stop it.
fn struck(b: &Balance, mob: &meld_world::MonsterSpawn, class: CharacterClass, action: BattleActionKind, kind: Option<&str>) -> i32 {
    let mut runs = InstanceRun::new("i".into(), 0, b, 0);
    runs.add_party(vec![("p".into(), "u".into(), class, "r".into())]);
    runs.runs[0].hero_levels = vec![255];
    runs.runs[0].hero_xp = vec![0];
    runs.runs[0].run_level = 255;
    let party = [("p".to_string(), "h".to_string(), class, GearBonus::default())];
    let mut battle =
        build_battle("b".into(), &party, &[(mob, "e".into())], &runs, b, 1, &[None], &[None], meld_battle::Opening::Rolled);
    let hp = |battle: &meld_battle::Battle| battle.wire_combatants().1[0].hp;
    let mut before = 0;
    let sent = (0..400).any(|n| {
        battle.tick();
        before = hp(&battle);
        battle.submit("h", format!("a{n}"), action, Some(vec!["e".into()]), kind.map(String::from), None).is_ok()
    });
    assert!(sent, "{kind:?} was never let off");
    before - hp(&battle)
}

#[test]
fn every_blow_hits_as_hard_as_the_registry_says() {
    let mut b = Balance::load_default().unwrap();
    b.battle.crit_chance_base = 0.0;
    b.battle.crit_chance_per_dex = 0.0;
    b.battle.hunter_power_strike_cost = 0;
    b.battle.hunter_second_wind_cost = 0;
    b.battle.hunter_snare_cost = 0;
    b.battle.hunter_frenzy_cost = 0;
    let mut mob = meld_world::MonsterSpawn::dungeon_creature(&b, "m".into(), "tundra", 60_000, 2, 1);
    mob.def = 0;
    mob.monster_kind = "nothing_in_particular".into();
    for class in CLASSES {
        let mut first = None;
        for def in skills_for_class(class_key(class)) {
            assert_eq!(knock(def.key, &b).is_some(), def.is_for(Purpose::Knock) && def.requires.is_none(), "{}", def.key);
            if def.blow() == 0 {
                continue;
            }
            let kind = if class == CharacterClass::Psyker { format!("cast:{}", def.key) } else { def.key.into() };
            let hit = struck(&b, &mob, class, BattleActionKind::Skill, Some(&kind));
            let share = (hit * 100) as f64 / *first.get_or_insert(hit) as f64;
            assert!((share - def.blow() as f64).abs() <= 2.0, "{}: said {}, did {share:.0}", def.key, def.blow());
        }
    }
}

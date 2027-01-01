//! UX-50: what an item's line says is what a hero who uses it in a fight gets.

use meld_balance::Balance;
use meld_battle::{Battle, Event};
use meld_proto::consumables::{ConsumableDef, ConsumableEffect as E, CONSUMABLES};
use meld_proto::enums::{BattleActionKind, CharacterClass, EffectKind};
use meld_run::item_effects::{effect_line, hp_share, mending};
use meld_run::{build_battle, GearBonus, InstanceRun};

const WAIT: u64 = 400;

/// A fight where "h" has just used the item and "f" had already fallen, and what it did.
fn used(item: &ConsumableDef, b: &Balance) -> (Battle, Vec<Event>, i32) {
    let class = item.only_class.unwrap_or(CharacterClass::Hunter);
    let mut mob = meld_world::MonsterSpawn::dungeon_creature(b, "m".into(), "tundra", 60_000, 2, 1);
    (mob.speed_stat, mob.hp, mob.max_hp) = (0, 1_000_000, 1_000_000);
    let mut runs = InstanceRun::new("i".into(), 0, b, 0);
    runs.add_party(vec![("p".into(), "u".into(), class, "r".into())]);
    runs.runs[0].hero_levels = vec![30, 30];
    runs.runs[0].hero_xp = vec![0, 0];
    runs.runs[0].run_level = 30;
    let party = ["h", "f"].map(|id| ("p".to_string(), id.to_string(), class, GearBonus::default()));
    let down = item.effect == E::Revive;
    let mut battle = build_battle(
        "b".into(), &party, &[(&mob, "e".into())], &runs, b, 1, &[Some(1), Some(i32::from(!down))], &[None, None],
        meld_battle::Opening::Rolled,
    );
    let target = if down { "f" } else { "h" };
    let before = battle.combatant_hp(target).unwrap();
    for n in 0..WAIT {
        battle.tick();
        let sent = battle.submit("h", format!("a{n}"), BattleActionKind::Item, Some(vec![target.into()]), None, Some(item.key.into()));
        if let Ok(events) = sent {
            return (battle, events, before);
        }
    }
    panic!("{} was never used", item.key);
}

fn token(battle: &Battle, name: &str) -> i32 {
    let (allies, _) = battle.wire_combatants();
    let hero = allies.iter().find(|c| c.combatant_id == "h").unwrap();
    hero.statuses.iter().find_map(|s| s.strip_prefix(name)?.strip_prefix(':')?.parse().ok()).unwrap_or(0)
}

/// The numbers in a line, in order.
fn numbers(line: &str) -> Vec<i32> {
    line.split(|c: char| !c.is_ascii_digit()).filter_map(|w| w.parse().ok()).collect()
}

#[test]
fn every_item_does_what_its_line_says() {
    let mut b = Balance::load_default().unwrap();
    b.battle.crit_chance_base = 0.0;
    b.battle.crit_chance_per_dex = 0.0;
    for item in CONSUMABLES {
        let line = effect_line(item, &b);
        let (mut battle, events, before) = used(item, &b);
        let said = numbers(&line);
        let max = |id: &str| battle.combatant_health(id).unwrap().1;
        match item.effect {
            E::Heal | E::FullHeal | E::Revive => {
                let who = if item.effect == E::Revive { "f" } else { "h" };
                let share = hp_share(item, &b).unwrap();
                let due = (before.max(0) + (f64::from(max(who)) * share).round() as i32).min(max(who));
                assert_eq!(battle.combatant_hp(who).unwrap(), due, "{}: {line}", item.key);
                let whole = line.contains("all of their HP");
                assert!(whole == (share >= 0.995) && (whole || said[0] == (share * 100.0).round() as i32), "{line}");
            }
            E::Barrier => assert_eq!(token(&battle, "barrier"), said[0], "{line}"),
            E::Evasion => assert_eq!(token(&battle, "evasion"), said[0], "{line}"),
            E::Adrenaline => assert_eq!(token(&battle, "adrenaline"), said[0], "{line}"),
            E::Regen => {
                let (share, full) = (mending(item, &b), max("h"));
                let total = (f64::from(full) * share).round() as i32;
                assert!(share >= 0.995 && line.contains("all of their HP") || said[0] == (share * 100.0).round() as i32, "{line}");
                assert_eq!(said.last(), Some(&((b.consumable.mending_ms / 1000) as i32)), "{line}");
                let started = battle.combatant_hp("h").unwrap();
                for _ in 0..3_000 {
                    battle.tick();
                }
                assert_eq!(battle.combatant_hp("h").unwrap(), (started + total).min(full), "{line}");
            }
            E::ThrownAll => {
                let hit = events.iter().any(|e| {
                    matches!(e, Event::Resolved(r) if r.effects.iter().any(|x| x.target_id == "e" && x.kind == EffectKind::Damage))
                });
                assert!(hit && said[0] == (b.consumable.thrown_atk_mult * 100.0).round() as i32, "{line}");
            }
            E::Experience => assert_eq!(i64::from(said[0]), b.consumable.insight_mote_xp, "{line}"),
            E::Cleanse | E::Panacea => assert!(line.starts_with("Cures"), "{line}"),
        }
    }
}

/// An Attack banks Adrenaline and hits somebody too, so a bottle has to bank more.
#[test]
fn a_fury_philtre_is_worth_more_than_an_attack() {
    let b = Balance::load_default().unwrap();
    assert!(b.consumable.adrenaline_amount > b.battle.hunter_adrenaline_per_attack);
}

/// Whether it can raise somebody is the first thing anybody asks of a heal.
#[test]
fn every_heal_and_revive_says_whether_it_raises_the_fallen() {
    let b = Balance::load_default().unwrap();
    for item in CONSUMABLES {
        let line = effect_line(item, &b);
        assert_eq!(line.contains("Revives a fallen hero"), item.effect == E::Revive, "{line}");
        assert_eq!(line.contains("Does not revive"), matches!(item.effect, E::Heal | E::FullHeal), "{line}");
    }
}

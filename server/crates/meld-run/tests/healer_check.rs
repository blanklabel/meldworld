//! **THE SUNKEN GARDEN'S LAST BOSS ASKS FOR A HEALER** (DG-22).
//!
//! Plays that boss with the real engine, many times over, as the delve builds it: a lone
//! Explorer must usually lose to it and an Explorer with a Resonant must usually win, at the
//! level floor 3's gate lets a party through at.
//!
//! The table: `cargo test -p meld-run --test healer_check -- --ignored --nocapture`.

use meld_balance::Balance;
use meld_proto::enums::{BattleActionKind, BattleOutcome, CharacterClass};
use meld_run::{build_battle, GearBonus, InstanceRun, PartyMember};
use CharacterClass::{Explorer, Hunter, Resonant};

const BOSS_LEVEL: i32 = 14;
/// Enough fights that one lucky crit cannot move the answer.
const FIGHTS: u64 = 60;

#[derive(Clone, Copy)]
struct Boss {
    hp_percent: i64,
    wasting: bool,
}

/// The boss the content ships.
fn authored() -> Boss {
    let src = include_str!("../../meld-dungeon-content/content/delve/sunken_garden.dungeon.toml");
    let block = src.split("[boss.B2]").nth(1).expect("the last boss");
    let hp = block
        .lines()
        .find_map(|l| l.strip_prefix("hp_percent = "))
        .and_then(|v| v.trim().parse().ok())
        .expect("sized");
    Boss { hp_percent: hp, wasting: block.contains("wasting = true") }
}

#[derive(Clone, Copy, Debug)]
enum Play {
    /// Closes a wound the moment it lands.
    Attentive,
    /// Heals only once somebody is badly hurt, whatever is wrong with them.
    Careless,
    /// The client's auto-battle (`resonant_autoplay_op`): the Resonant mends, the rest swing.
    Auto,
}

struct Fought {
    won: bool,
    hp_left: f64,
    turns: u32,
}

fn fight(b: &Balance, classes: &[CharacterClass], level: i32, salves: u32, play: Play, boss: Boss, seed: u64) -> Fought {
    let at = (f64::from(BOSS_LEVEL) * b.world_scaling.mlevel_divisor).round() as i64;
    let mut m = meld_world::MonsterSpawn::dungeon_boss(b, "b".into(), "forest", "gloamhound", at, seed);
    m.max_hp = (i64::from(m.max_hp) * boss.hp_percent / 100).max(1) as i32;
    m.hp = m.max_hp;
    m.wasting = boss.wasting;
    let n = classes.len();
    let mut runs = InstanceRun::new("i".into(), 0, b, 0);
    runs.add_party(vec![("p".into(), "u".into(), classes[0], "r".into())]);
    let r = runs.run_mut("p").expect("run");
    r.hero_levels = vec![level; n];
    r.hero_xp = vec![0; n];
    r.run_level = level;
    let party: Vec<PartyMember> = classes
        .iter()
        .enumerate()
        .map(|(i, c)| ("p".into(), format!("h{i}"), *c, GearBonus::default()))
        .collect();
    let mut battle = build_battle(
        "b".into(),
        &party,
        &[(&m, "foe".into())],
        &runs,
        b,
        seed,
        &vec![None; n],
        &vec![None; n],
        meld_battle::Opening::Rolled,
    );
    let mut pouches = vec![salves; n];
    let mut won = None;
    let mut turns = 0;
    'fight: for _ in 0..40_000 {
        let mut events = battle.tick();
        let (mine, _) = battle.wire_combatants();
        for (i, me) in mine.iter().enumerate() {
            if me.hp <= 0 || me.gauge < 1.0 {
                continue;
            }
            let (mine, _) = battle.wire_combatants();
            let wounded = mine
                .iter()
                .filter(|c| c.hp > 0)
                .min_by(|a, c| {
                    let share = |c: &meld_proto::common::Combatant| f64::from(c.hp) / f64::from(c.max_hp);
                    share(a).total_cmp(&share(c))
                })
                .expect("somebody is up");
            let danger = if matches!(play, Play::Auto) { 0.7 } else { 0.6 };
            let hurt = f64::from(wounded.hp) < danger * f64::from(wounded.max_hp);
            let wasting = mine.iter().find(|c| {
                c.hp > 0 && c.combatant_id != me.combatant_id && c.statuses.iter().any(|s| s == "wasting")
            });
            let tend = match classes[i] {
                Resonant => Some("transfuse"),
                Explorer if !matches!(play, Play::Auto) => Some("field_dressing"),
                _ => None,
            };
            let attack = (BattleActionKind::Attack, None, None, "foe".to_string());
            let order = if let (Some(w), true) = (wasting, tend.is_some() && matches!(play, Play::Attentive)) {
                (BattleActionKind::Skill, tend, None, w.combatant_id.clone())
            } else if hurt && pouches[i] > 0 {
                pouches[i] -= 1;
                (BattleActionKind::Item, None, Some("bloom_salve"), wounded.combatant_id.clone())
            } else if hurt && tend.is_some() {
                (BattleActionKind::Skill, tend, None, wounded.combatant_id.clone())
            } else {
                attack
            };
            turns += 1;
            if let Ok(more) = battle.submit(
                &me.combatant_id,
                format!("a{turns}"),
                order.0,
                Some(vec![order.3]),
                order.1.map(str::to_string),
                order.2.map(str::to_string),
            ) {
                events.extend(more);
            }
        }
        for e in events {
            if let meld_battle::Event::Ended { outcome } = e {
                won = Some(outcome == BattleOutcome::Victory);
                break 'fight;
            }
        }
    }
    let (mine, _) = battle.wire_combatants();
    let left: i32 = mine.iter().map(|c| c.hp.max(0)).sum();
    let full: i32 = mine.iter().map(|c| c.max_hp).sum();
    Fought { won: won.unwrap_or(false), hp_left: f64::from(left) / f64::from(full), turns }
}

/// How many of [`FIGHTS`] were won, the mean health left in the wins, the mean hero-turns.
fn played(b: &Balance, classes: &[CharacterClass], level: i32, salves: u32, play: Play, boss: Boss) -> (u64, f64, f64) {
    let all: Vec<Fought> = (0..FIGHTS).map(|s| fight(b, classes, level, salves, play, boss, s * 7919 + 1)).collect();
    let wins: Vec<&Fought> = all.iter().filter(|f| f.won).collect();
    let mean = |v: Vec<f64>| v.iter().sum::<f64>() / v.len().max(1) as f64;
    (
        wins.len() as u64,
        mean(wins.iter().map(|f| f.hp_left).collect()),
        mean(all.iter().map(|f| f64::from(f.turns)).collect()),
    )
}

/// The check itself, and that it is the wound that asks: the same boss without it is one a
/// lone hero usually beats.
#[test]
fn the_last_garden_boss_is_beaten_with_a_healer_and_not_alone() {
    let b = Balance::load_default().unwrap();
    let boss = authored();
    for level in [10, 12] {
        let (alone, ..) = played(&b, &[Explorer], level, 3, Play::Attentive, boss);
        assert!(alone * 5 < FIGHTS, "a lone level-{level} Explorer won {alone} of {FIGHTS}");
        for play in [Play::Attentive, Play::Careless, Play::Auto] {
            let (tended, ..) = played(&b, &[Explorer, Resonant], level, 0, play, boss);
            assert!(
                tended * 10 >= FIGHTS * 8,
                "level {level}, {play:?}: a healer's party won {tended} of {FIGHTS}"
            );
        }
        // About one in six, too near the line for `FIGHTS` to settle.
        let many = FIGHTS * 10;
        let untended = (0..many)
            .filter(|s| fight(&b, &[Explorer, Hunter], level, 0, Play::Attentive, boss, s * 7919 + 1).won)
            .count() as u64;
        assert!(untended * 5 < many, "two heroes and no healer won {untended} of {many}");
    }
    let (unbitten, ..) =
        played(&b, &[Explorer], 12, 3, Play::Attentive, Boss { wasting: false, ..boss });
    assert!(unbitten * 2 > FIGHTS, "without the wound a lone hero won only {unbitten} of {FIGHTS}");
}

#[ignore = "prints the tuning table"]
#[test]
fn table() {
    let mut b = Balance::load_default().unwrap();
    let parties: [(&str, &[CharacterClass]); 4] = [
        ("E", &[Explorer]),
        ("E+R", &[Explorer, Resonant]),
        ("E+H", &[Explorer, Hunter]),
        ("E+E", &[Explorer, Explorer]),
    ];
    for wasting in [None, Some(0.13), Some(0.15), Some(0.18)] {
        b.battle.wasting_dot_fraction = wasting.unwrap_or(0.0);
        for hp_percent in [10, 15, 20] {
            let boss = Boss { hp_percent, wasting: wasting.is_some() };
            for play in [Play::Attentive, Play::Careless, Play::Auto] {
                println!("wasting {wasting:?} hp {hp_percent}% {play:?}");
                for (name, classes) in parties {
                    let cells: Vec<String> = [(10, 0), (12, 0), (12, 3)]
                        .iter()
                        .map(|(level, salves)| {
                            let (wins, left, turns) = played(&b, classes, *level, *salves, play, boss);
                            format!("L{level} {salves}salve {wins:>2}/{FIGHTS} {:>3.0}% {turns:>3.0}t", left * 100.0)
                        })
                        .collect();
                    println!("   {name:<4} {}", cells.join("  |  "));
                }
            }
        }
    }
}

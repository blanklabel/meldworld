//! Plays every delve boss with the real engine, ungeared, at its own level. Tables:
//! `cargo test -p meld-run --test boss_trials -- --ignored --nocapture`.

use meld_balance::Balance;
use meld_battle::{Battle, Event};
use meld_proto::common::Combatant;
use meld_proto::enums::{BattleActionKind, BattleOutcome, CharacterClass, EffectKind};
use meld_proto::equipment;
use meld_proto::skills::{self, Target};
use meld_proto::trials::{self, Answer, Watch};
use meld_run::{build_battle, GearBonus, InstanceRun, PartyMember};
use std::sync::atomic::{AtomicUsize, Ordering};
use CharacterClass::*;

/// Ticks between orders.
const AT_ONCE: u64 = 0;
const BY_HAND: u64 = 20;
const FIGHTS: u64 = 60;
/// Seeds the always-run tests can afford.
const FEW: u64 = 16;
/// Heroes per player.
const PARTY: usize = 4;
/// Ten minutes, in ticks.
const TIME_LIMIT: u64 = 6000;

/// Levels under the boss a party arrives at (DG-28).
const ARRIVES_UNDER: i32 = 9;

const MIXED: &[CharacterClass] = &[Explorer, Hunter, Psyker, Resonant];
const DAMAGE: &[CharacterClass] = &[Hunter, Shifter, RiftKnight, Hunter];
const NO_HEALER: &[CharacterClass] = &[PhoenixGuard, Hunter, Shifter, Smithwright];
const TWO_PSYKERS: &[CharacterClass] = &[Psyker, Psyker, PhoenixGuard, Resonant];
const PARTIES: [(&str, &[CharacterClass]); 4] =
    [("mixed", MIXED), ("damage", DAMAGE), ("no healer", NO_HEALER), ("two Psykers", TWO_PSYKERS)];

/// Levels its tier may stand at.
const BOSSES: &[(&str, i32)] = &[
    ("gloamhound", 20),
    ("gloamhound", 40),
    ("rustfang", 20),
    ("rustfang", 40),
    ("choirmother", 40),
    ("choirmother", 60),
    ("pyrewarden", 40),
    ("pyrewarden", 60),
    ("briarlord_returned", 40),
    ("briarlord_returned", 60),
    ("sepulcher", 60),
    ("sepulcher", 80),
    ("hollowbishop", 60),
    ("hollowbishop", 80),
    ("ironmaw", 80),
    ("weepingcolossus", 80),
    ("miredrowned", 80),
    ("ashenleviathan", 100),
];

/// The major bosses (CANON D28), each at the level it stands at.
const MAJOR: &[(&str, i32)] = &[("termina", 105), ("nestiph", 110), ("slake", 115), ("ometus", 120)];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Play {
    Unarmed,
    Answers,
    /// Plays its kit, ignoring the tell.
    Ignores,
    /// The client's auto-battle, order for order.
    Auto,
    /// Ignores the first two, then answers.
    Learns,
    /// Answers, but a marked hero hits until the last moment.
    Delays,
}

/// Beside the Underfold, for whoever finds him (DG-87).
const HIDDEN: (&str, i32) = ("allfather", 108);

/// Seconds.
const LAST_MOMENT: i32 = 4;

/// Percentage.
fn authored_size(boss: &str) -> i64 {
    if let Ok(size) = std::env::var("SIZE") {
        return size.parse().expect("a percent");
    }
    let (src, entry) = match boss {
        _ if MAJOR.iter().any(|m| m.0 == boss) => (
            include_str!("../../meld-dungeon-content/content/delve/still_point.dungeon.toml"),
            format!("sprite = \"{boss}\"\non_enter_spawn = true\nhp_percent = "),
        ),
        "allfather" => (
            include_str!("../../meld-dungeon-content/content/delve/gathering.dungeon.toml"),
            format!("sprite = \"{boss}\"\non_enter_spawn = true\nhp_percent = "),
        ),
        "briarlord" => (
            include_str!("../../meld-dungeon-content/content/delve/sunken_garden.dungeon.toml"),
            "[boss.B1]\nsprite = \"briarlord\"\non_enter_spawn = true\nhp_percent = ".to_string(),
        ),
        "ashenleviathan" => (
            include_str!("../../meld-dungeon-content/content/delve/underfold.dungeon.toml"),
            "[boss.B5]\nsprite = \"ashenleviathan\"\non_enter_spawn = true\nhp_percent = ".to_string(),
        ),
        _ => (
            include_str!("../../meld-dungeon-content/content/delve/underfold.dungeon.toml"),
            format!("{boss} = "),
        ),
    };
    let sizes = src.split_once("boss_hp_percent = {").filter(|_| boss != "ashenleviathan").map_or(src, |s| s.1.split('}').next().unwrap_or(""));
    match sizes.split_once(&entry) {
        Some((_, v)) => {
            v.split(|c: char| !c.is_ascii_digit()).next().and_then(|v| v.parse().ok()).expect("a number")
        }
        None => panic!("{boss} has no authored size"),
    }
}

/// The draw may move it.
fn biome_at(level: i32) -> &'static str {
    match level {
        ..=10 => "forest",
        11..=20 => "mire",
        21..=40 => "amber_wood",
        41..=60 => "ashfall",
        61..=80 => "nestiphian_cradle",
        _ => "seraphic_oubliette",
    }
}

fn set_up(
    b: &Balance,
    (boss, boss_level): (&str, i32),
    classes: &[CharacterClass],
    level: i32,
    gear: Option<i32>,
    armed: bool,
    seed: u64,
) -> Battle {
    let at = (f64::from(boss_level) * b.world_scaling.mlevel_divisor).round() as i64;
    let mut m =
        meld_world::MonsterSpawn::dungeon_boss(b, "b".into(), biome_at(boss_level), boss, at, seed);
    m.max_hp = (i64::from(m.max_hp) * authored_size(boss) / 100).max(1) as i32;
    // As `start_dungeon_battle` does.
    let extra = classes.len().div_ceil(PARTY) - 1;
    let grown = 1.0 + extra as f64 * b.worldgen.delve_coop_boss_hp_per_player;
    m.max_hp = (f64::from(m.max_hp) * grown) as i32;
    m.hp = m.max_hp;
    m.trial = armed;
    battle_with(b, &m, classes, level, gear, seed)
}

/// What gear is found where a boss of `level` stands. A tier is 100 depth.
fn own_tier(b: &Balance, level: i32) -> i32 {
    (f64::from(level) * b.world_scaling.mlevel_divisor / 100.0) as i32
}

/// As `MELD_GEAR_TIER` dresses a hero.
fn dressed(b: &Balance, class: CharacterClass, tier: i32, seed: u64) -> GearBonus {
    let mut on = GearBonus::default();
    for (i, slot) in equipment::SLOTS.into_iter().enumerate() {
        if slot == "off_hand" && !equipment::has_off_hand(class) {
            continue;
        }
        let key = meld_run::class_key(class);
        let g = meld_world::rolled_gear(b, tier, "epic", 0.0, slot, key, "ashfall", seed + i as u64);
        match slot {
            "main_hand" => {
                on.atk += g.atk_bonus;
                on.main_hand = (!g.family.is_empty()).then_some(g.family);
            }
            "accessory" => on.spd += g.spd_bonus,
            _ => on.def += g.def_bonus,
        }
        if !g.armor_weight.is_empty() {
            on.armor_weights.push(g.armor_weight);
        }
        equipment::fold_affixes(&mut on, &g.affixes, Some(class));
    }
    on
}

fn battle_with(
    b: &Balance,
    m: &meld_world::MonsterSpawn,
    classes: &[CharacterClass],
    level: i32,
    gear: Option<i32>,
    seed: u64,
) -> Battle {
    let n = classes.len();
    let mut runs = InstanceRun::new("i".into(), 0, b, 0);
    for (i, party) in classes.chunks(PARTY).enumerate() {
        let id = format!("p{i}");
        runs.add_party(vec![(id.clone(), format!("u{i}"), party[0], format!("r{i}"))]);
        let r = runs.run_mut(&id).expect("run");
        r.hero_levels = vec![level; n];
        r.hero_xp = vec![0; n];
        r.run_level = level;
    }
    let party: Vec<PartyMember> = classes
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let worn = gear.map(|tier| dressed(b, *c, tier, seed + 100 * i as u64));
            (format!("p{}", i / PARTY), format!("h{i}"), *c, worn.unwrap_or_default())
        })
        .collect();
    build_battle(
        "b".into(),
        &party,
        &[(m, "foe".into())],
        &runs,
        b,
        seed,
        &vec![None; n],
        &vec![None; n],
        meld_battle::Opening::Rolled,
    )
}

type Orders = (BattleActionKind, Option<String>, Option<&'static str>, Option<String>);

struct Hero<'a> {
    me: &'a Combatant,
    class: &'a str,
    level: i32,
}

impl Hero<'_> {
    fn number(&self, token: &str) -> i32 {
        self.me.statuses.iter().find_map(|s| s.strip_prefix(token)?.parse().ok()).unwrap_or(0)
    }

    fn has(&self, token: &str) -> bool {
        self.me.statuses.iter().any(|s| s == token)
    }

    fn mend(&self, on: &Combatant, down: bool) -> Option<Orders> {
        let rows: &[&str] = match self.class {
            "resonant" if down => &["revitalize"],
            "resonant" => &["mend_all", "transfuse"],
            "keeper" => &["poultice"],
            "explorer" => &["field_dressing"],
            _ => &[],
        };
        let key = rows.iter().find(|k| skills::is_unlocked(k, self.level))?;
        Some((BattleActionKind::Skill, Some(key.to_string()), None, Some(on.combatant_id.clone())))
    }

    fn attack(&self, at: &str) -> Orders {
        (BattleActionKind::Attack, None, None, Some(at.to_string()))
    }

    fn kit(&self, at: &str) -> Orders {
        self.kit_of(at, &[Target::Enemy, Target::AllEnemies])
    }

    fn kit_of(&self, at: &str, kinds: &[Target]) -> Orders {
        let banked = self.number("adrenaline:") >= self.number("adrenaline_max:");
        if self.class == "hunter" && !banked {
            return self.attack(at);
        }
        let mut rows: Vec<_> = skills::skills_for_class_at(self.class, self.level)
            .into_iter()
            .filter(|s| kinds.contains(&s.target))
            .filter(|s| !self.has(&format!("spent:{}", s.key)))
            .collect();
        rows.sort_by_key(|s| -s.unlock);
        let aim = Some(at.to_string());
        if self.class == "psyker" {
            let held = |k: &str| self.number(&format!("focus:{k}:"));
            let used = self.me.statuses.iter().filter(|s| s.starts_with("focus:")).count() as i32;
            let op = rows
                .iter()
                .find(|s| held(s.key) == 0 && used < self.number("focus_slots:"))
                .map(|s| format!("cast:{}", s.key))
                .or_else(|| {
                    let kept = rows.iter().filter(|s| held(s.key) > 0);
                    kept.min_by_key(|s| held(s.key)).map(|s| format!("reinforce:{}", s.key))
                });
            return (BattleActionKind::Skill, op, None, aim);
        }
        match rows.first() {
            Some(s) => (BattleActionKind::Skill, Some(s.key.to_string()), None, aim),
            None => self.attack(at),
        }
    }

    /// The Focus a Psyker sends for a plain blow.
    fn sent(&self) -> String {
        let foci = self.me.statuses.iter().filter_map(|s| s.strip_prefix("focus:")?.split_once(':'));
        let held: Vec<&str> = foci.map(|f| f.0).collect();
        let full = held.len() as i32 >= self.number("focus_slots:");
        let grinds = |k: &&&str| **k != "temporal_anchor" && skills::target_of(k) == Target::Enemy;
        match held.iter().find(grinds) {
            Some(k) if full || held.contains(&"gravity_well") => format!("reinforce:{k}"),
            _ => "cast:gravity_well".to_string(),
        }
    }

    /// A Psyker has no plain blow.
    fn blow(&self, at: &str) -> Orders {
        if self.class != "psyker" {
            return self.attack(at);
        }
        (BattleActionKind::Skill, Some(self.sent()), None, Some(at.to_string()))
    }

    /// Its kit, where that draws blood.
    fn strike(&self, at: &str) -> Orders {
        match self.class {
            "psyker" if self.number("focus:gravity_well:") == 0 => self.blow(at),
            _ => match self.kit(at) {
                (_, Some(k), ..) if ["trailblaze", "misdirection", "steal"].contains(&k.as_str()) => self.attack(at),
                order => order,
            },
        }
    }
}

fn choose(h: &Hero, mine: &[Combatant], foes: &[Combatant], draughts: &mut i32, play: Play) -> Orders {
    if play == Play::Auto {
        return auto(h, mine, foes);
    }
    let share = |c: &Combatant| f64::from(c.hp) / f64::from(c.max_hp.max(1));
    let guard: Orders = (BattleActionKind::Defend, None, None, None);
    let up: Vec<&Combatant> = mine.iter().filter(|c| c.hp > 0).collect();
    let asked = trials::answer(&foes[0].statuses, &h.me.statuses);
    let given_up = |c: &Combatant| {
        play != Play::Ignores && asked == Some(Answer::LeaveThem) && c.statuses.iter().any(|s| s == trials::MARK_TOKEN)
    };
    let worst = up.iter().min_by(|a, b| (given_up(a), share(a)).partial_cmp(&(given_up(b), share(b))).unwrap()).expect("somebody is up");
    let dreaded = up.iter().find(|c| c.statuses.iter().any(|s| s == "dread"));
    if dreaded.is_some() && h.class == "resonant" && skills::is_unlocked("sanctuary", h.level) {
        return (BattleActionKind::Skill, Some("sanctuary".into()), None, None);
    }
    if let (Some(d), true) = (dreaded, *draughts > 0) {
        *draughts -= 1;
        return (BattleActionKind::Item, None, Some("clarity_draught"), Some(d.combatant_id.clone()));
    }
    let boss = "foe";
    let wearing = |of: &[Combatant], token: &str| {
        of.iter().find(|c| c.statuses.iter().any(|s| s == token)).map(|c| c.combatant_id.clone())
    };
    let weakest = foes
        .iter()
        // Nothing kills one of those.
        .filter(|c| c.hp > 0 && c.monster_kind.as_deref() != Some("Chorister"))
        .min_by_key(|c| c.hp)
        .map_or(boss, |c| &c.combatant_id);
    let mender = foes.iter().find(|c| c.hp > 0 && trials::leads(c.monster_kind.as_deref()));
    let weakest = mender.map_or(weakest, |c| &c.combatant_id);
    let secs = foes[0].statuses.iter().find_map(|s| s.strip_prefix("trial_secs:")?.parse().ok());
    let early = play == Play::Delays && secs.unwrap_or(0) > LAST_MOMENT;
    let play = if play == Play::Delays { Play::Answers } else { play };
    let answer = asked.filter(|a| !(early && *a == Answer::Defend)).unwrap_or(Answer::Free);
    let hurt_below = |line: f64| (share(worst) < line).then(|| h.mend(worst, false)).flatten();
    let down = mine.iter().find(|c| c.hp <= 0).and_then(|c| h.mend(c, true));
    let order = match (play, answer) {
        (Play::Answers, Answer::Defend | Answer::Hush) => guard.clone(),
        (Play::Answers, Answer::HoldFire) => hurt_below(0.9).unwrap_or(guard.clone()),
        // A heal would spend the guard it struck out of.
        (Play::Answers, Answer::Strike) if h.has(trials::GUARD_TOKEN) => h.strike(boss),
        (Play::Answers, Answer::Strike) => hurt_below(0.35).unwrap_or_else(|| h.strike(boss)),
        (Play::Answers, Answer::StrikeTheBody) => {
            hurt_below(0.35).unwrap_or_else(|| match h.class {
                "psyker" => h.blow(weakest),
                _ => h.kit_of(weakest, &[Target::Enemy]),
            })
        }
        (Play::Answers, Answer::StrikeTheBare) => {
            // A cast in the air holds the verdict back a moment after the last pod falls.
            let bare = wearing(foes, trials::BARE_TOKEN);
            hurt_below(0.35).or(bare.map(|b| h.blow(&b))).unwrap_or(guard.clone())
        }
        (Play::Answers, Answer::StrikeTheTaken) => {
            let taken = wearing(mine, trials::MARK_TOKEN).expect("one is taken");
            h.blow(&taken)
        }
        _ => down.or_else(|| hurt_below(0.6)).unwrap_or_else(|| {
            h.kit(if play == Play::Answers { weakest } else { boss })
        }),
    };
    // Dread refuses aiming at an enemy, a Psyker's hold included.
    let at_a_foe = match &order {
        (BattleActionKind::Attack, ..) | (BattleActionKind::Skill, None, ..) => true,
        (_, Some(k), ..) => {
            let bare = k.rsplit(':').next().unwrap_or(k);
            matches!(skills::target_of(bare), Target::Enemy | Target::AllEnemies)
        }
        _ => false,
    };
    if h.has("dread") && at_a_foe {
        return guard;
    }
    order
}

#[derive(Default)]
struct Fought {
    /// What the boss did with its own turns, beside its moves.
    did: Vec<String>,
    won: Option<bool>,
    ticks: u64,
    /// Fraction.
    hp_left: f64,
    opened: u32,
    answered: u32,
    missed: u32,
    /// Summed.
    window_used: f64,
    refused: u32,
    verdicts: Vec<(Watch, bool)>,
}

fn fight(
    battle: &mut Battle,
    classes: &[CharacterClass],
    level: i32,
    play: Play,
    pace: u64,
) -> Fought {
    let mut draughts = vec![2; classes.len()];
    let mut out = Fought::default();
    let mut turns = 0u32;
    let mut opened_at = 0;
    let mut next_order = vec![0; classes.len().div_ceil(PARTY)];
    let mut last_order = vec![0; classes.len()];
    let mut was_open = None;
    let boss_id = battle.wire_combatants().1[0].combatant_id.clone();
    while out.won.is_none() && battle.tick_count() < TIME_LIMIT {
        let mut events = battle.tick();
        let open = battle.open_trial();
        let asking = open.or(was_open);
        if open.is_some() && was_open.is_none() {
            out.opened += 1;
            opened_at = battle.tick_count();
        }
        let play = match play {
            Play::Learns if out.opened <= 2 => Play::Ignores,
            Play::Learns => Play::Answers,
            other => other,
        };
        let (mine, foes) = battle.wire_combatants();
        // The named hero first, then whoever has waited longest. One already in the guard it is
        // asked for can wait.
        let mut order: Vec<usize> = (0..mine.len()).collect();
        order.sort_by_key(|i| {
            let wears = |token: &str| mine[*i].statuses.iter().any(|s| s == token);
            let asked = trials::answer(&foes[0].statuses, &mine[*i].statuses);
            let stands = matches!(asked, Some(Answer::Defend | Answer::HoldFire)) && wears(trials::GUARD_TOKEN);
            let named = wears(trials::MARK_TOKEN) || wears(trials::TIED_TOKEN);
            (stands, !named, last_order[*i])
        });
        for i in order {
            let me = &mine[i];
            if battle.tick_count() < next_order[i / PARTY] {
                continue;
            }
            let (mine, foes) = battle.wire_combatants();
            if battle.is_over() || mine[i].hp <= 0 || !battle.awaiting_turn(&me.combatant_id) {
                continue;
            }
            let hero = Hero { me: &mine[i], class: meld_run::class_key(classes[i]), level };
            let (action, skill, item, target) = choose(&hero, &mine, &foes, &mut draughts[i], play);
            turns += 1;
            next_order[i / PARTY] = battle.tick_count() + pace;
            last_order[i] = battle.tick_count();
            let sent = battle.submit(
                &me.combatant_id,
                format!("a{turns}"),
                action,
                target.map(|t| vec![t]),
                skill,
                item.map(str::to_string),
            );
            match sent {
                Ok(more) => events.extend(more),
                // Taken between the turn and the order: the song spends the turn itself.
                Err(why) if format!("{why:?}").contains("Lost in the song") => {}
                Err(why) => {
                    assert!(!format!("{why:?}").contains("Unknown"), "{why:?}");
                    out.refused += 1;
                    turns += 1;
                    let guard = battle.submit(
                        &me.combatant_id,
                        format!("a{turns}"),
                        BattleActionKind::Defend,
                        None,
                        None,
                        None,
                    );
                    events.extend(guard.unwrap_or_default());
                }
            }
        }
        was_open = battle.open_trial();
        let mut verdict = |right| out.verdicts.extend(asking.map(|t| (t.watch, right)));
        for e in events {
            match e {
                Event::Resolved(r) => {
                    if r.actor_id == boss_id && r.effects.iter().any(|fx| !fx.status.as_deref().unwrap_or("").starts_with("trial_")) {
                        match (r.action, r.ability.clone()) {
                            (BattleActionKind::Attack, _) => out.did.push("plain".into()),
                            (BattleActionKind::Skill, Some(a)) => out.did.push(a),
                            _ => {}
                        }
                    }
                    for fx in r.effects.iter().filter(|fx| fx.kind == EffectKind::StatusApplied) {
                        match fx.status.as_deref() {
                            Some("trial_answered") => {
                                verdict(true);
                                out.answered += 1;
                                out.window_used += (battle.tick_count() - opened_at) as f64;
                            }
                            Some("trial_missed") => {
                                verdict(false);
                                out.missed += 1;
                            }
                            _ => {}
                        }
                    }
                }
                Event::Ended { outcome } => out.won = Some(outcome == BattleOutcome::Victory),
                _ => {}
            }
        }
    }
    out.ticks = battle.tick_count();
    let (mine, _) = battle.wire_combatants();
    let of = |hp: fn(&Combatant) -> i32| f64::from(mine.iter().map(hp).sum::<i32>());
    out.hp_left = of(|c| c.hp.max(0)) / of(|c| c.max_hp);
    out
}

#[derive(Default)]
struct Cell {
    wins: u64,
    unfinished: u64,
    hp_left: f64,
    refused: u32,
    ticks: f64,
    longest: u64,
    opened: f64,
    answered: f64,
    missed: f64,
    window_used: f64,
}

fn played(
    b: &Balance,
    cell: (&str, i32),
    classes: &[CharacterClass],
    level: i32,
    play: Play,
    pace: u64,
    fights: u64,
) -> Cell {
    played_in(b, cell, classes, level, None, play, pace, fights)
}

#[allow(clippy::too_many_arguments)]
fn played_in(
    b: &Balance,
    cell: (&str, i32),
    classes: &[CharacterClass],
    level: i32,
    gear: Option<i32>,
    play: Play,
    pace: u64,
    fights: u64,
) -> Cell {
    let mut c = Cell::default();
    for s in 0..fights {
        let mut battle =
            set_up(b, cell, classes, level, gear, play != Play::Unarmed, s * 7919 + 1);
        let f = fight(&mut battle, classes, level, play, pace);
        c.wins += u64::from(f.won == Some(true));
        c.unfinished += u64::from(f.won.is_none());
        c.ticks += f.ticks as f64 / fights as f64;
        c.longest = c.longest.max(f.ticks);
        c.hp_left += f.hp_left / fights as f64;
        c.refused += f.refused;
        c.opened += f64::from(f.opened) / fights as f64;
        c.answered += f64::from(f.answered);
        c.missed += f64::from(f.missed);
        c.window_used += f.window_used;
    }
    c.window_used /= c.answered.max(1.0);
    c
}

fn deepest() -> impl Iterator<Item = (&'static str, i32)> {
    BOSSES.iter().enumerate().filter_map(|(i, c)| {
        BOSSES.get(i + 1).is_none_or(|next| next.0 != c.0).then_some(*c)
    })
}

/// Returns (share won, HP left).
fn all_four(b: &Balance, cell: (&str, i32), play: Play) -> f64 {
    PARTIES.iter().fold(0.0, |worth, (name, classes)| {
        let c = played(b, cell, classes, cell.1, play, BY_HAND, FEW);
        assert_eq!(c.refused, 0, "{cell:?} {name}: the policy gave an illegal order");
        worth + c.wins as f64 / FEW as f64 + c.hp_left
    })
}

#[test]
fn answering_a_trial_beats_not_answering_it() {
    let b = Balance::load_default().unwrap();
    for cell in deepest() {
        let answered = all_four(&b, cell, Play::Answers);
        let not = all_four(&b, cell, Play::Ignores);
        assert!(answered > not, "{cell:?}: answering {answered:.2}, not {not:.2}");
    }
}

#[test]
fn a_party_may_learn_late_but_not_never() {
    let b = Balance::load_default().unwrap();
    let mut wins = [0; 3];
    for cell in deepest() {
        for (sum, play) in wins.iter_mut().zip([Play::Answers, Play::Learns, Play::Ignores]) {
            let gear = Some(own_tier(&b, cell.1));
            *sum += PARTIES.map(|(_, p)| played_in(&b, cell, p, cell.1, gear, play, BY_HAND, FEW).wins).iter().sum::<u64>();
        }
    }
    let [answers, learns, never] = wins;
    assert!(learns * 10 >= answers * 7, "learns {learns}, answers {answers}");
    assert!(never * 2 <= answers, "never {never}, answers {answers}");
}

#[test]
fn a_party_that_answers_fares_about_as_well_as_with_no_trial() {
    let b = Balance::load_default().unwrap();
    for cell in deepest() {
        let with = all_four(&b, cell, Play::Answers);
        let without = all_four(&b, cell, Play::Unarmed);
        assert!(with >= 0.9 * without, "{cell:?}: {with:.2} with its trial, {without:.2} without");
    }
}

#[test]
fn a_lone_explorer_beats_the_garden_by_answering() {
    let b = Balance::load_default().unwrap();
    let garden = ("briarlord", 5);
    let wins = |level, play| played(&b, garden, &[Explorer], level, play, BY_HAND, FEW).wins;
    for level in 3..=5 {
        assert!(wins(level, Play::Answers) * 5 >= FEW * 4, "level {level}");
    }
    assert!(wins(3, Play::Answers) >= 2 * wins(3, Play::Ignores));
    assert!(wins(2, Play::Answers) >= wins(2, Play::Ignores));
    // A lesson or two is affordable at the garden's level.
    assert!(wins(5, Play::Learns) * 5 >= FEW * 4);
    assert!(wins(5, Play::Delays) <= wins(5, Play::Answers), "stalling on the mark pays");
}

#[test]
fn a_party_that_ignores_every_trial_still_reaches_an_end() {
    let b = Balance::load_default().unwrap();
    // The longest fight that ends today.
    let slowest = (("choirmother", 40), TWO_PSYKERS);
    let cells = deepest().flat_map(|c| PARTIES.map(|(_, p)| (c, p))).chain([slowest]);
    for (cell, classes) in cells {
        for play in [Play::Ignores, Play::Auto] {
            let c = played(&b, cell, classes, cell.1, play, AT_ONCE, FEW / 2);
            assert_eq!(c.unfinished, 0, "{cell:?} {play:?} ran past {TIME_LIMIT} ticks");
        }
    }
    for cell in deepest().chain([("choirmother", 40)]) {
        for (name, classes) in PARTIES {
            for play in [Play::Answers, Play::Ignores] {
                let c = played(&b, cell, classes, cell.1, play, BY_HAND, FEW / 2);
                assert_eq!(c.unfinished, 0, "{cell:?} {name} {play:?} by hand");
            }
        }
    }
}

#[test]
fn only_a_spawn_that_asks_for_it_is_armed_and_never_a_wasting_one() {
    let b = Balance::load_default().unwrap();
    let at = (20.0 * b.world_scaling.mlevel_divisor) as i64;
    let m = meld_world::MonsterSpawn::dungeon_boss(&b, "b".into(), "mire", "rustfang", at, 1);
    assert!(!m.trial, "a boss is armed by default");
    for (armed, wasting) in [(false, false), (true, false), (true, true)] {
        let mut m = m.clone();
        (m.trial, m.wasting) = (armed, wasting);
        let mut battle = battle_with(&b, &m, MIXED, 20, None, 1);
        let opened = (0..600).any(|_| {
            battle.tick();
            battle.open_trial().is_some()
        });
        assert_eq!(opened, armed && !wasting, "armed {armed}, wasting {wasting}");
    }
}


/// `PACE` = ticks between orders, `ONLY` = one boss, `SIZE` = its HP in percent.
#[ignore = "prints the tuning table"]
#[test]
fn table() {
    const PLAYS: [Play; 5] = [Play::Unarmed, Play::Answers, Play::Learns, Play::Ignores, Play::Auto];
    let b = Balance::load_default().unwrap();
    let pace = std::env::var("PACE").map_or(BY_HAND, |p| p.parse().expect("ticks"));
    let only = std::env::var("ONLY").unwrap_or_default();
    println!("Of {FIGHTS}: {PLAYS:?}");
    println!("wins[unfinished] party HP left, mean ticks, answered/missed, ticks to answer, refusals");
    let line = |cell: (&str, i32), name: &str, classes: &[CharacterClass], level: i32, plays: &[Play]| {
        let cells: Vec<Cell> =
            plays.iter().map(|p| played(&b, cell, classes, level, *p, pace, FIGHTS)).collect();
        let shown: Vec<String> = cells
            .iter()
            .map(|c| {
                format!(
                    "{:>2}{:<4} {:>3.0}% {:>4.0}t {:>3}/{:<3} {:>3.0} {}",
                    c.wins,
                    if c.unfinished > 0 { format!("[{}]", c.unfinished) } else { String::new() },
                    c.hp_left * 100.0,
                    c.ticks,
                    c.answered,
                    c.missed,
                    c.window_used,
                    c.refused,
                )
            })
            .collect();
        let head = format!("{:<15} L{:<3} v L{level:<3} {name:<11}", cell.0, cell.1);
        (format!("{head} {}", shown.join(" | ")), cells)
    };
    if "briarlord".contains(&only) {
        for level in [2, 3, 4, 5] {
            let plays = [Play::Unarmed, Play::Answers, Play::Learns, Play::Ignores, Play::Delays];
            println!("{}", line(("briarlord", 5), "Explorer", &[Explorer], level, &plays).0);
        }
    }
    let cells: Vec<_> = BOSSES.iter().chain(MAJOR).chain([&HIDDEN]).filter(|c| !only.is_empty() && c.0.contains(&only) || BOSSES.contains(c) && only.is_empty()).collect();
    let next = AtomicUsize::new(0);
    // Wins and unfinished by play, nine levels under and at level.
    let totals = std::sync::Mutex::new(vec![[[(0, 0); PLAYS.len()]; 2]; cells.len()]);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let n = next.fetch_add(1, Ordering::Relaxed);
                let Some(cell) = cells.get(n) else { break };
                let mut out = String::new();
                for (at, level) in [cell.1 - ARRIVES_UNDER, cell.1].into_iter().enumerate() {
                    if at == 0 && std::env::var("AT").is_ok() {
                        continue;
                    }
                    for (name, classes) in PARTIES {
                        let (text, got) = line(**cell, name, classes, level, &PLAYS);
                        out += &(text + "\n");
                        let mut totals = totals.lock().expect("no panic");
                        for (sum, c) in totals[n][at].iter_mut().zip(got) {
                            *sum = (sum.0 + c.wins, sum.1 + c.unfinished);
                        }
                    }
                }
                print!("{out}");
            });
        }
    });
    let totals = totals.into_inner().expect("no panic");
    let of = |n: u64, cells: usize| 100 * n / (FIGHTS * PARTIES.len() as u64 * cells.max(1) as u64);
    for (at, when) in ["under", "at level"].into_iter().enumerate() {
        println!("{when}: % won, all four parties, as {PLAYS:?}; then fights unfinished");
        for (cell, t) in cells.iter().zip(&totals) {
            let won: Vec<_> = t[at].iter().map(|c| format!("{:>3}", of(c.0, 1))).collect();
            let open: Vec<_> = t[at].iter().map(|c| format!("{:>3}", c.1)).collect();
            println!("  {:<15} L{:<3} {}   {}", cell.0, cell.1, won.join(" "), open.join(" "));
        }
        let sum = |i: usize, f: fn(&(u64, u64)) -> u64| totals.iter().map(|t| f(&t[at][i])).sum::<u64>();
        let won: Vec<_> = (0..PLAYS.len()).map(|i| format!("{:>3}", of(sum(i, |c| c.0), cells.len()))).collect();
        let open: Vec<_> = (0..PLAYS.len()).map(|i| format!("{:>3}", sum(i, |c| c.1))).collect();
        println!("  {:<20} {}   {}", "all", won.join(" "), open.join(" "));
    }
}

#[ignore = "prints the tuning table"]
#[test]
fn table_in_company_and_in_gear() {
    let b = Balance::load_default().unwrap();
    let show = |cell: (&str, i32), name: &str, classes: &[CharacterClass], gear| {
        for play in [Play::Unarmed, Play::Answers, Play::Learns, Play::Ignores] {
            let c = played_in(&b, cell, classes, cell.1, gear, play, BY_HAND, FIGHTS);
            println!(
                "{:<15} L{:<3} {name:<16} {play:<8?} {:>2}[{}] {:>3.0}% {:>4.0}t {}/{}",
                cell.0, cell.1, c.wins, c.unfinished, c.hp_left * 100.0, c.ticks, c.answered, c.missed,
            );
        }
    };
    for cell in [("rustfang", 40), ("weepingcolossus", 80), ("miredrowned", 80)] {
        for players in [1, 2, 4] {
            show(cell, &format!("{players} players"), &MIXED.repeat(players), None);
        }
        let tier = own_tier(&b, cell.1);
        for (name, classes) in PARTIES {
            show(cell, &format!("{name}, geared"), classes, Some(tier));
        }
    }
}

/// What the client's auto-battle orders (`autoplay_kind`, `default_target` and `answer_fades` in
/// its `battle.rs`): its class's own kit at the first living enemy, and never a guard.
fn auto(h: &Hero, mine: &[Combatant], foes: &[Combatant]) -> Orders {
    let fading = |c: &Combatant| c.statuses.iter().any(|s| s.starts_with("fading:"));
    let share = |c: &Combatant| f64::from(c.hp) / f64::from(c.max_hp.max(1));
    let up = || mine.iter().filter(|c| c.hp > 0);
    let foe = foes.iter().filter(|c| c.hp > 0).min_by_key(|c| fading(c)).expect("a foe");
    let at = Some(foe.combatant_id.clone());
    let skill = |k: &str, on: Option<String>| (BattleActionKind::Skill, Some(k.to_string()), None, on);
    let worst = up()
        .min_by(|a, b| fading(b).cmp(&fading(a)).then(share(a).total_cmp(&share(b))))
        .expect("a hero");
    let on_worst = Some(worst.combatant_id.clone());
    let knows = |k: &str| skills::is_unlocked(k, h.level);
    let banked = h.number("adrenaline:");
    if fading(worst) {
        let mend = match h.class {
            "resonant" => Some("transfuse"),
            "explorer" => Some("field_dressing"),
            "keeper" => Some("poultice"),
            _ => None,
        };
        if let Some(k) = mend.filter(|k| knows(k)) {
            return skill(k, on_worst);
        }
    }
    match h.class {
        "psyker" => {
            let held = |k: &str| h.number(&format!("focus:{k}:"));
            let used = h.me.statuses.iter().filter(|s| s.starts_with("focus:")).count() as i32;
            let rows = skills::skills_for_class_at("psyker", h.level);
            let fresh = rows.iter().find(|s| held(s.key) == 0 && used < h.number("focus_slots:"));
            let op = fresh.map(|s| format!("cast:{}", s.key)).or_else(|| {
                rows.iter().find(|s| held(s.key) == 1).map(|s| format!("reinforce:{}", s.key))
            });
            skill(op.as_deref().unwrap_or("hold"), at)
        }
        "resonant" if up().any(|c| share(c) < 0.7) => skill("transfuse", on_worst),
        "shifter" if h.number("evasion:") == 0 && knows("flicker") => skill("flicker", None),
        "shifter" => skill("backstab", at),
        "explorer" if !foe.statuses.iter().any(|s| s == "marked") => skill("trailblaze", at),
        "hunter" if share(h.me) < 0.4 && banked >= 35 && knows("second_wind") => skill("second_wind", None),
        "hunter" if knows("frenzy") && banked >= 80 => skill("frenzy", at),
        "hunter" if !knows("frenzy") && banked >= 40 => skill("power_strike", at),
        "phoenix_guard" => skills::skills_for_class_at(h.class, h.level)
            .into_iter()
            .filter(|s| s.target == Target::Enemy && !skills::is_once_per_battle(s.key))
            .max_by_key(|s| s.unlock)
            .map_or_else(|| h.attack(&foe.combatant_id), |s| skill(s.key, at)),
        _ => h.attack(&foe.combatant_id),
    }
}

const CLASSES: [CharacterClass; 10] = [
    Explorer, Hunter, Psyker, Resonant, Shifter, PhoenixGuard, Smithwright, Keeper, IronHull, RiftKnight,
];

/// The four parties, four of each class, and each class alone.
fn every_party() -> Vec<(String, Vec<CharacterClass>)> {
    let four = PARTIES.into_iter().map(|(name, p)| (name.to_string(), p.to_vec()));
    let same = CLASSES.into_iter().map(|c| (format!("4 {c:?}"), vec![c; PARTY]));
    let alone = CLASSES.into_iter().map(|c| (format!("1 {c:?}"), vec![c]));
    four.chain(same).chain(alone).collect()
}

/// `(answered, asked)` for each row of the boss.
fn verdicts(
    b: &Balance,
    cell: (&str, i32),
    classes: &[CharacterClass],
    play: Play,
    fights: u64,
) -> Vec<(Watch, u32, u32)> {
    let pace = if play == Play::Auto { AT_ONCE } else { BY_HAND };
    let mut rows: Vec<_> = trials::trials_of(cell.0).map(|t| (t.watch, 0, 0)).collect();
    // A party of its level on auto-battle falls before its move at half health opens.
    let level = cell.1 + match cell.0 {
        "ashenleviathan" | "termina" => 20,
        "nestiph" | "slake" | "ometus" => 50,
        _ => 0,
    };
    for s in 0..fights {
        let mut battle = set_up(b, cell, classes, level, None, true, s * 7919 + 1);
        for (watch, right) in fight(&mut battle, classes, level, play, pace).verdicts {
            let row = rows.iter_mut().find(|r| r.0 == watch).expect("its own trial");
            row.1 += u32::from(right);
            row.2 += 1;
        }
    }
    rows
}

#[test]
fn auto_battle_does_not_answer_a_boss_s_move() {
    let b = Balance::load_default().unwrap();
    let meets = |cell: (&str, i32)| {
        // Most of them fall to these before many moves have closed.
        let soon_over = cell == HIDDEN || ["pyrewarden", "termina", "nestiph", "slake", "ometus"].contains(&cell.0);
        let fights = if soon_over { FIGHTS } else { FEW };
        let mut met = Vec::new();
        for (name, classes) in every_party() {
            for (watch, right, of) in verdicts(&b, cell, &classes, Play::Auto, fights) {
                met.push((watch, of));
                assert!(right * 5 <= of, "{cell:?} {watch:?}: {name} answered {right} of {of}");
            }
        }
        met
    };
    let mut asked: std::collections::HashMap<Watch, u32> = std::collections::HashMap::new();
    std::thread::scope(|s| {
        let cells = BOSSES.iter().chain(MAJOR).copied().chain([HIDDEN, ("briarlord", 5)]);
        let meets = &meets;
        for boss in cells.map(|cell| s.spawn(move || meets(cell))).collect::<Vec<_>>() {
            for (watch, of) in boss.join().expect("a boss") {
                *asked.entry(watch).or_default() += of;
            }
        }
    });
    for t in trials::TRIALS {
        let of = asked.get(&t.watch).copied().unwrap_or(0);
        println!("{} {:?}: asked {of} times", t.boss, t.watch);
        assert!(of >= 50, "{} {:?}: asked only {of} times", t.boss, t.watch);
    }
}

#[ignore = "prints how often each move is answered"]
#[test]
fn table_of_verdicts() {
    let b = Balance::load_default().unwrap();
    let only = std::env::var("ONLY").unwrap_or_default();
    let cells = BOSSES.iter().chain(MAJOR).copied().chain([HIDDEN, ("briarlord", 5)]).filter(|c| format!("{}{}", c.0, c.1).contains(&only));
    let who = std::env::var("WHO").unwrap_or_default();
    for cell in cells {
        for (name, classes) in every_party().into_iter().filter(|p| p.0.contains(&who)) {
            for play in [Play::Auto, Play::Answers] {
                let shown: Vec<String> = verdicts(&b, cell, &classes, play, FIGHTS / 3)
                    .iter()
                    .map(|(w, right, asked)| format!("{:<10} {right:>4}/{asked:<4}", w.token()))
                    .collect();
                println!("{:<15} L{:<3} {name:<15} {play:<8?} {}", cell.0, cell.1, shown.join(" "));
            }
        }
    }
}

/// Every event of the garden's fight, so a change elsewhere can be shown to have left it alone.
#[test]
#[ignore]
fn the_garden_fight_move_for_move() {
    use std::hash::{Hash, Hasher};
    let b = Balance::load_default().unwrap();
    let mut all = std::collections::hash_map::DefaultHasher::new();
    for (classes, level) in [(&[Explorer][..], 1), (&[Explorer][..], 3), (&[Explorer, Resonant][..], 4), (MIXED, 9)] {
        for seed in 0..40 {
            let mut battle = set_up(&b, ("briarlord", 5), classes, level, None, true, seed * 7919 + 1);
            let mut turns = 0;
            while !battle.is_over() && battle.tick_count() < TIME_LIMIT {
                format!("{:?}", battle.tick()).hash(&mut all);
                let (mine, foes) = battle.wire_combatants();
                format!("{foes:?}").hash(&mut all);
                for me in &mine {
                    if battle.is_over() || me.hp <= 0 || !battle.awaiting_turn(&me.combatant_id) {
                        continue;
                    }
                    turns += 1;
                    let guards = turns % 3 == 0;
                    let kind = if guards { BattleActionKind::Defend } else { BattleActionKind::Attack };
                    let at = (!guards).then(|| vec!["foe".to_string()]);
                    format!("{:?}", battle.submit(&me.combatant_id, format!("a{turns}"), kind, at, None, None)).hash(&mut all);
                }
            }
        }
    }
    println!("GARDEN {:016x}", all.finish());
}

/// Owner's rule: a boss attacks and casts as well as doing its special moves.
#[test]
fn a_boss_attacks_and_casts_around_its_moves() {
    let b = Balance::load_default().unwrap();
    for cell in deepest().chain(MAJOR.iter().copied()) {
        for play in [Play::Answers, Play::Ignores] {
            let (mut ticks, mut plain, mut casts) = (0u64, 0u32, 0u32);
            for s in 0..FEW {
                let level = cell.1 - ARRIVES_UNDER;
                let mut battle = set_up(&b, cell, MIXED, level, None, true, s * 7919 + 1);
                let f = fight(&mut battle, MIXED, level, play, BY_HAND);
                let blows = f.did.iter().filter(|d| *d == "plain").count() as u32;
                ticks += f.ticks;
                plain += blows;
                casts += f.did.len() as u32 - blows;
            }
            let a_minute = |n: u32| f64::from(n) * 600.0 / ticks as f64;
            let said = format!("{cell:?} {play:?}: {:.1} plain and {:.1} cast a minute", a_minute(plain), a_minute(casts));
            assert!(a_minute(plain + casts) >= 3.0, "{said}");
            assert!(plain > 0 && a_minute(casts) >= 2.0, "{said}");
        }
    }
}

#[ignore = "prints what each boss does with its turns; TEMPO=quicker,softer,charged, UNDER=levels and GEARED=1 try others"]
#[test]
fn table_of_turns() {
    let mut b = Balance::load_default().unwrap();
    if let Ok(tempo) = std::env::var("TEMPO") {
        let n: Vec<f64> = tempo.split(',').map(|n| n.parse().unwrap()).collect();
        (b.boss_trials.acts_quicker, b.boss_trials.acts_softer, b.boss_trials.opens_charged) = (n[0], n[1], n[2]);
    }
    let under = std::env::var("UNDER").map_or(ARRIVES_UNDER, |u| u.parse().unwrap());
    println!("{:<22} {:<8} {:>4} {:>5} {:>6} {:>6} {:>6} {:>7}  casts", "boss", "play", "won", "secs", "moves", "plain", "casts", "acts/m");
    let geared = std::env::var("GEARED").is_ok();
    for cell in deepest().chain(MAJOR.iter().copied()) {
        for play in [Play::Answers, Play::Learns, Play::Ignores] {
            let (mut won, mut n, mut t, mut moves) = (0u32, 0u32, 0u64, 0u32);
            let mut did = std::collections::BTreeMap::<String, u32>::new();
            for (_, classes) in PARTIES {
                for s in 0..FEW {
                    let level = cell.1 - under;
                    let gear = geared.then(|| own_tier(&b, cell.1));
                    let mut battle = set_up(&b, cell, classes, level, gear, true, s * 7919 + 1);
                    let f = fight(&mut battle, classes, level, play, BY_HAND);
                    won += u32::from(f.won == Some(true));
                    (n, t, moves) = (n + 1, t + f.ticks, moves + f.opened);
                    f.did.into_iter().for_each(|d| *did.entry(d).or_default() += 1);
                }
            }
            let plain = did.remove("plain").unwrap_or(0);
            let casts: u32 = did.values().sum();
            let each = |x: u32| f64::from(x) / f64::from(n);
            println!(
                "{:<22} {:<8} {:>3.0}% {:>5.0} {:>6.1} {:>6.1} {:>6.1} {:>7.1}  {did:?}",
                format!("{} {}", cell.0, cell.1), format!("{play:?}"), 100.0 * each(won), t as f64 / f64::from(n) / 10.0,
                each(moves), each(plain), each(casts), f64::from(plain + casts) * 600.0 / t as f64,
            );
        }
    }
}

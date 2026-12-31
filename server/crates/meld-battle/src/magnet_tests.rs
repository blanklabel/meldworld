use super::stages_tests::*;
use super::trial::tests::*;
use super::*;
use meld_proto::trials::{self, Mode, Watch};

fn it(n: usize) -> Battle {
    let mut battle = quiet(facing("ironmaw", party(n), &b()));
    battle.fighters.iter_mut().filter(|f| f.kind == CombatantKind::Player).for_each(|f| f.class_key = "hunter".into());
    battle
}

fn drawn(n: usize) -> Battle {
    let mut battle = brought_to(it(n), 0.7, "2");
    opens(&mut battle, Watch::Poles);
    battle
}

fn bristling(n: usize) -> Battle {
    let mut battle = brought_to(it(n), 0.4, "3");
    opens(&mut battle, Watch::Spikes);
    battle
}

fn held(battle: &Battle) -> usize {
    battle.trial.as_ref().unwrap().stages.mane.held.len()
}

fn strikes(battle: &mut Battle, hero: &str) -> Vec<Event> {
    order(battle, hero, BattleActionKind::Attack, None, Some("boss"))
}

fn guards(battle: &mut Battle, hero: &str) -> Vec<Event> {
    order(battle, hero, BattleActionKind::Defend, None, None)
}

fn over(battle: &mut Battle) -> Vec<Event> {
    wait(battle, |b| b.open_trial().is_none())
}

#[test]
fn each_stage_has_its_own_move_and_it_casts_through_all_of_them() {
    let mut battle = it(4);
    for (n, watch) in [("1", Watch::Brace), ("2", Watch::Poles), ("3", Watch::Spikes)] {
        wait(&mut battle, |b| stage(b).as_deref() == Some(n) && b.open_trial().is_some());
        let t = battle.open_trial().unwrap();
        assert_eq!((t.watch, t.mode), (watch, Mode::Acts));
    }
}

#[test]
fn it_takes_a_weapon_and_the_hero_fights_with_bare_hands_until_it_falls_out() {
    let mut battle = it(1);
    let h = at(&battle, "h0");
    battle.fighters[h].basic_attack_type = DamageType::Slash;
    battle.fighters[h].reach = true;
    let was = battle.fighters[h].atk;
    opens(&mut battle, Watch::Brace);
    let f = &battle.fighters[h];
    assert!(f.atk < was && f.atk > 0 && !f.reach && f.basic_attack_type == DamageType::Blunt);
    assert_eq!(wearing(&battle, trials::DISARMED_TOKEN), ["h0"]);
    assert_eq!(token(&battle, "boss", trials::BLADES_TOKEN).as_deref(), Some("1"));
    battle.all_falls_out();
    let f = &battle.fighters[h];
    assert!(f.atk == was && f.reach && f.basic_attack_type == DamageType::Slash);
    assert_eq!(held(&battle), 0);
}

#[test]
fn plates_go_first_and_a_caster_has_nothing_to_take() {
    let mut battle = it(1);
    let (h, boss) = (at(&battle, "h0"), at(&battle, "boss"));
    battle.fighters[h].barrier = 3;
    battle.pull_metal(boss);
    assert_eq!((battle.fighters[h].barrier, battle.is_disarmed(h)), (0, false));
    battle.all_falls_out();
    assert_eq!(battle.fighters[h].barrier, 3);

    for class in ["psyker", "resonant", "keeper", "iron_hull"] {
        let mut battle = it(1);
        battle.fighters[h].class_key = class.into();
        assert!(battle.pull_metal(boss).is_empty() && held(&battle) == 0, "{class}");
    }
}

#[test]
fn what_it_holds_strengthens_even_a_wind_up() {
    let hit = |hold: usize| {
        let mut battle = it(4);
        let (boss, h) = (at(&battle, "boss"), at(&battle, "h0"));
        for _ in 0..hold {
            battle.pull_metal(boss);
        }
        assert_eq!(held(&battle), hold);
        battle.fighters[boss].abilities = vec![crate::windup_tests::blow(5)];
        let was = battle.fighters[h].hp;
        battle.resolve_ability(boss, 0, Some(h), &mut Vec::new());
        was - battle.fighters[h].hp
    };
    assert!(hit(3) > hit(0));
}

#[test]
fn good_blows_in_its_jaws_shake_something_loose() {
    let mut battle = it(4);
    opens(&mut battle, Watch::Brace);
    let boss = at(&battle, "boss");
    battle.fighters[boss].hp = battle.fighters[boss].max_hp;
    battle.trial.as_mut().unwrap().open.as_mut().unwrap().need = 1e9;
    let named = wearing(&battle, trials::MARK_TOKEN).remove(0);
    let others: Vec<String> = (0..4).map(|n| format!("h{n}")).filter(|h| *h != named).collect();
    strikes(&mut battle, &others[0]);
    assert_eq!(held(&battle), 1, "a blow at shut jaws shakes nothing");
    guards(&mut battle, &named);
    for h in &others {
        strikes(&mut battle, h);
    }
    assert_eq!(held(&battle), 0);
}

#[test]
fn one_guards_and_one_strikes_whichever_is_which() {
    for swapped in [false, true] {
        let mut battle = drawn(4);
        let north = wearing(&battle, trials::MARK_TOKEN).remove(0);
        let south = wearing(&battle, trials::CALLED_TOKEN).remove(0);
        assert_ne!(north, south);
        let (a, b) = if swapped { (south, north) } else { (north, south) };
        guards(&mut battle, &a);
        strikes(&mut battle, &b);
        let events = over(&mut battle);
        assert_eq!(said(&events, "trial_answered"), 1, "swapped {swapped}");
        assert_eq!(held(&battle), 0, "it holds on to nothing");
    }
}

#[test]
fn two_blows_hurt_them_both_and_two_guards_only_put_it_off() {
    let mut battle = drawn(4);
    let ends: Vec<String> = [trials::MARK_TOKEN, trials::CALLED_TOKEN].iter().flat_map(|t| wearing(&battle, t)).collect();
    let hp: Vec<i32> = ends.iter().map(|h| battle.fighters[at(&battle, h)].hp).collect();
    let had = held(&battle);
    for h in &ends {
        strikes(&mut battle, h);
    }
    let events = over(&mut battle);
    assert_eq!(said(&events, "trial_missed"), 1);
    assert!(ends.iter().zip(&hp).all(|(h, was)| battle.fighters[at(&battle, h)].hp < *was));
    assert_eq!(held(&battle), had + 1, "a miss costs something more");

    let mut battle = drawn(4);
    let ends: Vec<String> = [trials::MARK_TOKEN, trials::CALLED_TOKEN].iter().flat_map(|t| wearing(&battle, t)).collect();
    for h in &ends {
        guards(&mut battle, h);
    }
    let events = over(&mut battle);
    assert_eq!((said(&events, trials::BOUNCED_STATUS), said(&events, "trial_missed")), (1, 1));
}

#[test]
fn alone_the_hero_is_drawn_to_it_and_guards() {
    let mut battle = drawn(1);
    assert!(wearing(&battle, trials::CALLED_TOKEN).is_empty());
    guards(&mut battle, "h0");
    assert_eq!(said(&over(&mut battle), "trial_answered"), 1);
}

#[test]
fn a_caught_needle_brings_back_what_it_took() {
    let mut battle = bristling(4);
    let boss = at(&battle, "boss");
    let (had, was) = (held(&battle), battle.fighters[boss].hp);
    assert!(had > 0);
    for n in 0..4 {
        guards(&mut battle, &format!("h{n}"));
    }
    let events = over(&mut battle);
    assert_eq!(said(&events, "trial_answered"), 1);
    assert!(held(&battle) == 0 && battle.fighters[boss].hp < was);
}

#[test]
fn it_throws_one_for_everything_it_took_and_never_fewer_than_its_own() {
    let least = b().boss_stages.spikes_least;
    let battle = bristling(4);
    let o = battle.trial.as_ref().unwrap().open.as_ref().unwrap();
    assert_eq!(o.throws.of, held(&battle).max(least));
    let mut battle = brought_to(it(4), 0.4, "3");
    let boss = at(&battle, "boss");
    let h = at(&battle, "h0");
    battle.fighters[h].barrier = 2;
    for _ in 0..5 {
        battle.pull_metal(boss);
    }
    opens(&mut battle, Watch::Spikes);
    assert_eq!(battle.trial.as_ref().unwrap().open.as_ref().unwrap().throws.of, 5);
    let hp: i32 = battle.fighters.iter().filter(|f| f.kind == CombatantKind::Player).map(|f| f.hp).sum();
    assert_eq!(said(&over(&mut battle), "trial_missed"), 1);
    assert!(battle.fighters.iter().filter(|f| f.kind == CombatantKind::Player).map(|f| f.hp).sum::<i32>() < hp);
}

#[test]
fn everything_falls_out_as_it_dies() {
    let mut battle = it(4);
    let boss = at(&battle, "boss");
    let was: Vec<i32> = battle.fighters.iter().map(|f| f.atk).collect();
    for _ in 0..4 {
        battle.pull_metal(boss);
    }
    battle.fall(boss);
    assert_eq!(held(&battle), 0);
    assert_eq!(battle.fighters.iter().map(|f| f.atk).collect::<Vec<_>>(), was);
}

use super::trial::tests::*;
use super::*;
use meld_proto::bosses::BRIAR_RETURNED;
use meld_proto::trials::{self, Watch};

pub(super) fn b() -> Balance {
    let mut b = Balance::load_default().unwrap();
    b.boss_trials.first_ticks = 0;
    b.boss_trials.every_ticks = 10;
    b.boss_trials.again_ticks = 10;
    b
}

fn him(n: usize) -> Battle {
    quiet(facing(BRIAR_RETURNED, party(n), &b()))
}

pub(super) fn hurt_to(battle: &mut Battle, share: f64) {
    let i = at(battle, "boss");
    battle.fighters[i].hp = (f64::from(battle.fighters[i].max_hp) * share) as i32;
}

/// Lets time pass with nobody acting but him, until `done`.
pub(super) fn wait(battle: &mut Battle, mut done: impl FnMut(&Battle) -> bool) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..900 {
        if done(battle) {
            return events;
        }
        let i = at(battle, "boss");
        for (n, f) in battle.fighters.iter_mut().enumerate() {
            f.gauge = if n == i { f.gauge } else { 0.0 };
        }
        if battle.open_trial().is_none() && battle.trial_cracked().is_none() {
            battle.fighters[i].gauge = 1.0;
        }
        events.extend(battle.tick());
    }
    panic!("it never came");
}

pub(super) fn stage(battle: &Battle) -> Option<String> {
    token(battle, "boss", trials::STAGE_TOKEN)
}

pub(super) fn wearing(battle: &Battle, what: &str) -> Vec<String> {
    let f = battle.fighters.iter().filter(|f| f.statuses.iter().any(|s| s == what));
    f.map(|f| f.combatant_id.clone()).collect()
}

pub(super) fn opens(battle: &mut Battle, watch: Watch) {
    wait(battle, |b| b.open_trial().is_some_and(|t| t.watch == watch));
}

fn in_stage(n: usize, share: f64, want: &str) -> Battle {
    brought_to(him(n), share, want)
}

pub(super) fn brought_to(mut battle: Battle, share: f64, want: &str) -> Battle {
    hurt_to(&mut battle, share);
    while stage(&battle).as_deref() != Some(want) {
        battle.trial.as_mut().unwrap().stages.moves = b().boss_stages.ends_after_moves;
        battle.tick();
    }
    battle
}

/// UX-49: what a Hunter is shown in the fight is what a blow landing now would do.
#[test]
fn a_bosss_profile_follows_its_stage() {
    let takes = |battle: &Battle, ty: DamageType| {
        let (_, all) = battle.boss_profiles().find(|(id, _)| *id == "boss").expect("the boss");
        all.into_iter().find(|(t, _)| *t == ty).expect("every kind").1
    };
    let (first, iron, bone) = (him(4), in_stage(4, 0.6, "2"), in_stage(4, 0.3, "3"));
    assert!(takes(&iron, DamageType::Lightning) > takes(&first, DamageType::Lightning));
    assert!(takes(&iron, DamageType::Slash) < takes(&first, DamageType::Slash));
    assert_eq!(takes(&bone, DamageType::Lightning), takes(&first, DamageType::Lightning));
    assert_eq!(first.boss_profiles().count(), 1, "nobody but the boss has one");
    let mut down = first;
    let i = at(&down, "boss");
    down.fighters[i].alive = false;
    assert_eq!(down.boss_profiles().count(), 0);
}

#[test]
fn he_changes_as_his_health_falls_and_never_back() {
    let mut battle = him(4);
    battle.tick();
    assert_eq!((stage(&battle).as_deref(), token(&battle, "boss", trials::LOOK_TOKEN)), (Some("1"), None));
    hurt_to(&mut battle, 0.7);
    let events = wait(&mut battle, |b| stage(b).as_deref() == Some("2"));
    assert_eq!(said(&events, trials::TURNED_STATUS), 1);
    assert_eq!(token(&battle, "boss", trials::LOOK_TOKEN).as_deref(), Some("iron"));
    assert_eq!(wearing(&battle, trials::TURNING_TOKEN), ["boss"]);
    hurt_to(&mut battle, 0.2);
    wait(&mut battle, |b| stage(b).as_deref() == Some("3"));
    hurt_to(&mut battle, 1.0);
    for _ in 0..300 {
        battle.tick();
    }
    assert_eq!(token(&battle, "boss", trials::LOOK_TOKEN).as_deref(), Some("bone"));
}

#[test]
fn a_party_too_soft_to_hurt_him_still_sees_every_stage() {
    let mut battle = him(4);
    let events = wait(&mut battle, |b| stage(b).as_deref() == Some("3"));
    assert_eq!(said(&events, "trial_opened"), 4, "two moves a stage");
}

#[test]
fn a_party_that_hits_hard_still_sees_all_of_a_stage() {
    let mut battle = him(4);
    hurt_to(&mut battle, 0.7);
    let events = wait(&mut battle, |b| stage(b).as_deref() == Some("2"));
    assert_eq!((said(&events, "trial_opened"), said(&events, trials::MOVED_STATUS)), (2, 1));
    hurt_to(&mut battle, 0.42);
    let events = wait(&mut battle, |b| stage(b).as_deref() == Some("3"));
    assert_eq!(said(&events, "trial_opened"), 1);
}

#[test]
fn nobody_kills_him_before_his_last_stage() {
    let mut battle = him(4);
    let i = at(&battle, "boss");
    for next in ["2", "3"] {
        wait(&mut battle, |b| b.open_trial().is_some());
        battle.apply_typed_damage(i, 1_000_000, DamageType::None);
        assert!(battle.fighters[i].fade.is_none() && battle.fighters[i].hp > 0);
        let events = wait(&mut battle, |b| stage(b).as_deref() == Some(next));
        assert_eq!((said(&events, "trial_over"), said(&events, "trial_missed")), (1, 0));
    }
    battle.tick();
    battle.apply_typed_damage(i, 1_000_000, DamageType::None);
    assert!(!battle.fighters[i].alive || battle.fighters[i].fade.is_some());
}

#[test]
fn a_hand_whose_hero_falls_is_called_off_and_never_answered() {
    let mut battle = in_stage(3, 0.7, "2");
    opens(&mut battle, Watch::Hands);
    let marked = at(&battle, &marked(&battle).unwrap());
    battle.apply_typed_damage(marked, 1_000_000, DamageType::None);
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(["trial_answered", "trial_missed", "trial_over"].map(|s| said(&events, s)), [0, 0, 1]);
}

#[test]
fn thorns_for_heroes_who_fell_are_nobody_s_answer() {
    let mut battle = in_stage(3, 0.4, "3");
    opens(&mut battle, Watch::Volley);
    for i in 0..2 {
        battle.apply_typed_damage(i, 1_000_000, DamageType::None);
    }
    let last = battle.fighters[2].combatant_id.clone();
    let mut events = Vec::new();
    while battle.open_trial().is_some() {
        if battle.awaiting_turn(&last) {
            events.extend(defend(&mut battle, &last));
        }
        events.extend(battle.tick());
    }
    assert_eq!(["trial_answered", "trial_missed", "trial_over"].map(|s| said(&events, s)), [0, 0, 1]);
}

#[test]
fn a_new_stage_opens_with_his_move() {
    for (n, share, want) in [(2, 0.7, "2"), (3, 0.4, "3")] {
        let mut battle = in_stage(n, share, want);
        let i = at(&battle, "boss");
        battle.fighters[i].speed_stat = 1;
        for _ in 0..b().boss_stages.breath_ticks + 3 {
            battle.tick();
        }
        assert!(battle.open_trial().is_some(), "stage {want}");
    }
}

#[test]
fn he_does_nothing_while_he_changes() {
    let mut battle = in_stage(2, 0.6, "2");
    let i = at(&battle, "boss");
    battle.fighters[i].speed_stat = 500;
    for _ in 0..b().boss_stages.breath_ticks - 1 {
        battle.tick();
        assert_eq!(battle.fighters[i].gauge, 0.0);
    }
}

#[test]
fn he_goes_on_casting_through_his_own_moves() {
    for t in trials::trials_of(BRIAR_RETURNED) {
        assert_eq!(t.mode, trials::Mode::Acts, "{}", t.tell);
    }
}

#[test]
fn the_finger_moves_and_only_whoever_it_stops_on_has_to_guard() {
    let mut battle = him(3);
    opens(&mut battle, Watch::Wavers);
    let first = marked(&battle).unwrap();
    defend(&mut battle, &first);
    assert!(battle.open_trial().is_some(), "the first one was never the one");
    let events = wait(&mut battle, |b| marked(b).as_ref() != Some(&first));
    assert_eq!(said(&events, trials::MOVED_STATUS), 1);
    let second = marked(&battle).unwrap();
    assert_eq!(said(&defend(&mut battle, &second), "trial_answered"), 1);

    let mut battle = him(3);
    opens(&mut battle, Watch::Wavers);
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_missed"), 1);
}

#[test]
fn alone_the_finger_comes_back_and_wants_a_fresh_guard() {
    let mut battle = him(1);
    opens(&mut battle, Watch::Wavers);
    defend(&mut battle, "h0");
    let mut n = 0;
    while !battle.trial.as_ref().unwrap().open.as_ref().unwrap().hands.moved {
        battle.fighters[0].gauge = 0.0;
        battle.tick();
        n += 1;
        assert!(n < 200);
    }
    assert!(battle.open_trial().is_some());
    assert_eq!(said(&defend(&mut battle, "h0"), "trial_answered"), 1);
}

#[test]
fn one_hand_wants_a_guard_and_the_other_a_blow() {
    let mut battle = in_stage(3, 0.6, "2");
    opens(&mut battle, Watch::Hands);
    let (pointed, called) = (marked(&battle).unwrap(), wearing(&battle, trials::CALLED_TOKEN).remove(0));
    assert_ne!(pointed, called);
    strike(&mut battle, &pointed);
    defend(&mut battle, &called);
    assert!(battle.open_trial().is_some(), "each did the other's part");
    defend(&mut battle, &pointed);
    assert_eq!(said(&strike(&mut battle, &called), "trial_answered"), 1);
    assert!(wearing(&battle, trials::ROSE_TOKEN).is_empty());
}

#[test]
fn a_rose_grows_only_at_the_feet_of_whoever_got_it_wrong() {
    let mut battle = in_stage(3, 0.6, "2");
    opens(&mut battle, Watch::Hands);
    let (pointed, called) = (marked(&battle).unwrap(), wearing(&battle, trials::CALLED_TOKEN).remove(0));
    defend(&mut battle, &pointed);
    wait(&mut battle, |b| b.open_trial().is_none());
    battle.tick();
    assert_eq!(wearing(&battle, trials::ROSE_TOKEN), [called]);
}

#[test]
fn alone_both_hands_are_for_the_same_hero_guard_then_blow() {
    let mut battle = in_stage(1, 0.6, "2");
    opens(&mut battle, Watch::Hands);
    strike(&mut battle, "h0");
    defend(&mut battle, "h0");
    assert!(battle.open_trial().is_some(), "a blow before the guard is not the blow he called for");
    assert_eq!(said(&strike(&mut battle, "h0"), "trial_answered"), 1);
}

#[test]
fn a_thorn_met_by_a_guard_goes_back_and_hurries_the_next() {
    let mut battle = in_stage(4, 0.2, "3");
    opens(&mut battle, Watch::Volley);
    for id in ["h0", "h1", "h2", "h3"] {
        defend(&mut battle, id);
    }
    let i = at(&battle, "boss");
    let (hp, began) = (battle.fighters[i].hp, battle.tick_count());
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_answered"), 1);
    let s = b().boss_stages;
    let back = hp - battle.fighters[i].hp;
    let each = f64::from(battle.fighters[i].max_hp) * s.volley_return;
    assert!((f64::from(back) - 4.0 * each).abs() <= 4.0, "{back}");
    assert!(battle.tick_count() - began < 4 * s.volley_first_ticks);
}

#[test]
fn whoever_wears_a_rose_is_pointed_at_twice_and_an_unmet_thorn_lands() {
    let mut battle = in_stage(2, 0.2, "3");
    let h1 = at(&battle, "h1");
    battle.trial.as_mut().unwrap().stages.roses.insert(h1);
    opens(&mut battle, Watch::Volley);
    assert_eq!(battle.trial.as_ref().unwrap().open.as_ref().unwrap().hands.shots.len(), 3);
    let (a, c) = (battle.fighters[0].hp, battle.fighters[h1].hp);
    let events = wait(&mut battle, |b| b.open_trial().is_none());
    assert_eq!(said(&events, "trial_missed"), 1);
    let one = f64::from(battle.fighters[0].max_hp) * b().boss_stages.volley_hit;
    assert_eq!(f64::from(a - battle.fighters[0].hp), one);
    assert_eq!(f64::from(c - battle.fighters[h1].hp), one * 2.0);
}

#[test]
fn he_hits_harder_the_less_of_him_is_left() {
    let mut battle = him(1);
    let i = at(&battle, "boss");
    battle.active_actor = Some(i);
    let mut last = 0.0;
    for share in [1.0, 0.75, 0.5, 0.3, 0.1, 0.0] {
        hurt_to(&mut battle, share);
        let now = battle.dying_power(i);
        assert!(now > last, "{share}: {now}");
        last = now;
    }
    battle.active_actor = Some(0);
    assert_eq!(battle.dying_power(i), 1.0, "his strength is his own");
}

#[test]
fn iron_fears_a_hammer_and_turns_a_blade() {
    let mut battle = him(1);
    let i = at(&battle, "boss");
    let plain = battle.modifier_for(i, DamageType::Slash).0;
    battle = in_stage(1, 0.6, "2");
    assert!(battle.modifier_for(i, DamageType::Slash).0 < plain);
    assert!(battle.modifier_for(i, DamageType::Blunt).0 > plain);
    assert!(battle.in_stage(i, "iron_hand") && !battle.in_stage(i, "finger_bones") && battle.in_stage(i, "old_manners"));
}

/// Owner's rule: he is the garden's, and nothing here is for him.
#[test]
fn the_briar_lord_of_the_garden_has_no_stages() {
    assert_eq!(trials::stages_of("briarlord").count(), 0);
    assert!(trials::trials_of("briarlord").all(|t| t.watch == Watch::Marked && t.opens == trials::Opens::Every));
    let mut battle = quiet(facing("briarlord", party(2), &b()));
    hurt_to(&mut battle, 0.2);
    for _ in 0..400 {
        battle.tick();
        assert_eq!((stage(&battle), token(&battle, "boss", trials::LOOK_TOKEN)), (None, None));
    }
    let i = at(&battle, "boss");
    battle.active_actor = Some(i);
    assert_eq!(battle.dying_power(i), 1.0);
}

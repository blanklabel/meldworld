use super::stages_tests::*;
use super::trial::tests::*;
use super::*;
use meld_proto::trials::{self, Watch, MOUTH};

fn it(n: usize) -> Battle {
    quiet(facing("ashenleviathan", party(n), &b()))
}

fn boss(battle: &Battle) -> &Fighter {
    &battle.fighters[at(battle, "boss")]
}

fn under(n: usize) -> Battle {
    let mut battle = brought_to(it(n), 0.7, "2");
    opens(&mut battle, Watch::Under);
    battle
}

fn drawing(n: usize, cracks: usize) -> Battle {
    let mut battle = brought_to(it(n), 0.4, "3");
    battle.trial.as_mut().unwrap().stages.worm.cracks = cracks;
    opens(&mut battle, Watch::Inhale);
    battle
}

fn holds(battle: &Battle) -> bool {
    boss(battle).statuses.iter().any(|s| s == trials::HOLD_TOKEN)
}

fn cracks(battle: &Battle) -> usize {
    trials::cracks_on(&boss(battle).statuses)
}

fn ends(battle: &mut Battle) -> Vec<Event> {
    wait(battle, |b| b.open_trial().is_none())
}

#[test]
fn each_stage_has_its_own_move_and_it_fights_on_through_all_of_them() {
    let mut battle = it(4);
    for (n, watch) in [("1", Watch::Bare), ("2", Watch::Under), ("3", Watch::Inhale)] {
        wait(&mut battle, |b| stage(b).as_deref() == Some(n) && b.open_trial().is_some());
        let t = battle.open_trial().unwrap();
        assert_eq!((t.watch, t.mode), (watch, trials::Mode::Acts));
    }
}

#[test]
fn it_heats_up_and_an_answer_lets_the_heat_out_for_good() {
    let mut battle = it(4);
    let i = at(&battle, "boss");
    battle.trial.as_mut().unwrap().open = None;
    for _ in 0..40 {
        battle.grows_hotter(i);
    }
    let most = b().boss_stages.heat_most;
    assert_eq!(battle.heat(), most);
    battle.a_ring_cracks();
    assert_eq!(battle.heat(), 0);
    for _ in 0..40 {
        battle.grows_hotter(i);
    }
    assert_eq!(battle.heat(), most - 1, "a broken ring holds none");
}

#[test]
fn the_floor_swells_under_one_and_then_another_and_quicker_each_time() {
    let mut battle = under(4);
    let (mut seen, mut lengths, mut since) = (vec![marked(&battle).unwrap()], Vec::new(), battle.tick_count);
    wait(&mut battle, |b| {
        let on = marked(b).unwrap();
        if seen.last() != Some(&on) {
            seen.push(on);
            lengths.push(b.tick_count - since);
            since = b.tick_count;
        }
        holds(b)
    });
    assert_eq!(seen.len(), b().boss_stages.swells);
    assert!(seen.windows(2).all(|w| w[0] != w[1]) && lengths.windows(2).all(|w| w[1] < w[0]), "{seen:?} {lengths:?}");
}

#[test]
fn it_comes_up_into_a_guard_and_lies_there() {
    let mut battle = under(4);
    wait(&mut battle, holds);
    let on = marked(&battle).unwrap();
    let mut events = defend(&mut battle, &on);
    events.extend(ends(&mut battle));
    assert_eq!((said(&events, "trial_answered"), cracks(&battle)), (1, 1));
    let until = battle.trial.as_ref().unwrap().cracked_until;
    assert!(until + 2 >= battle.tick_count + b().boss_stages.lies_ticks);
}

#[test]
fn it_throws_whoever_is_not_in_a_guard() {
    let mut battle = under(4);
    wait(&mut battle, holds);
    let on = marked(&battle).unwrap();
    let before = battle.fighters[at(&battle, &on)].hp;
    let events = ends(&mut battle);
    assert_eq!((said(&events, "trial_missed"), cracks(&battle)), (1, 0));
    assert!(battle.fighters[at(&battle, &on)].hp < before);
}

#[test]
fn blows_at_its_broken_rings_empty_it() {
    let mut battle = drawing(4, 3);
    let mut events = Vec::new();
    for h in ["h0", "h1", "h2"] {
        events.extend(wait(&mut battle, holds));
        events.extend(strike(&mut battle, h));
        events.extend(battle.tick());
    }
    events.extend(wait(&mut battle, |b| b.open_trial().is_none()));
    assert_eq!(said(&events, "trial_answered"), 1);
}

#[test]
fn a_blow_anywhere_else_drives_the_fire_on() {
    let mut battle = drawing(4, 3);
    let ring = |b: &Battle| trials::ring_on(&boss(b).statuses);
    battle.tick();
    let before = ring(&battle);
    strike(&mut battle, "h0");
    battle.tick();
    assert_eq!(ring(&battle), before + 1);
}

#[test]
fn at_its_mouth_everybody_guards_or_everybody_burns() {
    for (held, said_so) in [(4, "trial_answered"), (3, "trial_missed")] {
        let mut battle = drawing(4, 0);
        wait(&mut battle, |b| trials::ring_on(&boss(b).statuses) >= MOUTH);
        let mut events = Vec::new();
        for h in 0..held {
            events.extend(defend(&mut battle, &format!("h{h}")));
        }
        events.extend(ends(&mut battle));
        assert_eq!(said(&events, said_so), 1, "{held}");
    }
}

#[test]
fn a_hero_alone_can_do_both() {
    let mut battle = under(1);
    wait(&mut battle, holds);
    let mut events = defend(&mut battle, "h0");
    events.extend(ends(&mut battle));
    assert_eq!(said(&events, "trial_answered"), 1);
    let mut battle = drawing(1, 0);
    wait(&mut battle, |b| trials::ring_on(&boss(b).statuses) >= MOUTH);
    let mut events = defend(&mut battle, "h0");
    events.extend(ends(&mut battle));
    assert_eq!(said(&events, "trial_answered"), 1);
}

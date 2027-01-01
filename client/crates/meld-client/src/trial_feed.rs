//! Turns the wire's trial messages and statuses into [`crate::boss_words`] input.

use bevy::prelude::*;
use meld_client::net::{CombatantView, HitEffect};
use meld_proto::trials::{clock_on, shown_on, CUP, KNIFE, PLATE, is_line_of, open_on, ring_on, row_on, Watch, BARE_TOKEN, BURNED_STATUS, CALLED_TOKEN, CAUGHT_STATUS, GUARD_TOKEN, HOLD_TOKEN, HOME_STATUS, MARK_TOKEN, MOUTH, MOVED_STATUS, PARTED_STATUS, PICKED_UP_STATUS, PULLED_TOKEN, SUMMONED_TOKEN, TAUT_TOKEN, TIED_TOKEN, DRIVEN_STATUS, ROSE_UP_STATUS};

use crate::boss_words::{BossWords, Phase, WordsInput};
use crate::{status_num, BattleData, Order, QueuedKind};

/// Offences at which a restraint move performs at full.
const OFFENCES_FULL: f32 = 4.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Said {
    Opened,
    Answered,
    Missed,
    /// Ended with nobody owing anything.
    Over,
    /// One of the bodies is home, or one of its plates.
    Home,
    /// Its finger has moved, or come back.
    Moved,
    /// Its wings have fallen open: the words turn to say so.
    Parted,
    /// Beaten back into the ground, or up under somebody.
    Driven,
    RoseUp,
    /// It hangs from a guard.
    Caught,
}

pub(crate) fn said_by(effects: &[HitEffect]) -> Option<Said> {
    effects.iter().find_map(|e| match e.status.as_deref()? {
        "trial_opened" => Some(Said::Opened),
        "trial_answered" => Some(Said::Answered),
        "trial_missed" => Some(Said::Missed),
        "trial_over" => Some(Said::Over),
        MOVED_STATUS => Some(Said::Moved),
        PARTED_STATUS => Some(Said::Parted),
        DRIVEN_STATUS => Some(Said::Driven),
        ROSE_UP_STATUS => Some(Said::RoseUp),
        CAUGHT_STATUS => Some(Said::Caught),
        _ => None,
    })
}

pub(crate) fn got_home(effects: &[HitEffect]) -> impl Iterator<Item = Said> + '_ {
    effects.iter().filter(|e| matches!(e.status.as_deref(), Some(HOME_STATUS | PICKED_UP_STATUS | BURNED_STATUS))).map(|_| Said::Home)
}

/// Such lines get no speech bubble too.
pub(crate) fn performed(battle: &BattleData, who: &str, text: &str) -> bool {
    battle.view(who).and_then(boss_key).is_some_and(|boss| is_line_of(boss, text))
}

fn boss_key(c: &CombatantView) -> Option<&str> {
    c.statuses.iter().find_map(|s| s.strip_prefix("boss:"))
}

#[derive(Default)]
pub(crate) struct TrialFeed {
    battle_id: String,
    now: Option<WordsInput>,
    /// The boss may still wear the trial after its verdict.
    settled: bool,
}

impl TrialFeed {
    /// True when a new trial opened.
    fn read(&mut self, battle: &BattleData, news: &[Said]) -> bool {
        if self.battle_id != battle.battle_id {
            *self = TrialFeed { battle_id: battle.battle_id.clone(), ..default() };
        }
        for said in news {
            match said {
                Said::Opened => {
                    self.settled = false;
                    if self.now.as_ref().is_some_and(|n| n.phase != Phase::Open) {
                        self.now = None;
                    }
                }
                Said::Answered | Said::Missed => {
                    self.settled = true;
                    if let Some(now) = &mut self.now {
                        now.phase = if *said == Said::Answered { Phase::Answered } else { Phase::Missed };
                    }
                }
                Said::Home => {
                    if let Some(now) = &mut self.now {
                        now.home += 1;
                    }
                }
                Said::Moved => {
                    if let Some(now) = &mut self.now {
                        now.moves += 1;
                    }
                }
                Said::Driven => {
                    if let Some(now) = &mut self.now {
                        now.driven += 1;
                    }
                }
                Said::RoseUp => {
                    if let Some(now) = &mut self.now {
                        now.rose += 1;
                    }
                }
                // The boss wears it (`HOLD_TOKEN`).
                Said::Parted | Said::Caught => {}
                Said::Over => {
                    self.settled = true;
                    self.now = None;
                }
            }
        }
        let open = battle.combatants.iter().filter(|c| !c.is_player && c.hp > 0).find_map(|c| {
            let boss = boss_key(c)?;
            Some((c, boss, row_on(boss, &c.statuses)?))
        });
        let Some((c, boss, row)) = open else {
            self.settled = false;
            self.now.take_if(|n| n.phase == Phase::Open);
            return false;
        };
        if self.settled {
            return false;
        }
        let same = |n: &WordsInput| n.phase == Phase::Open && n.boss_id == c.id && n.row == row;
        let before = self.now.take().filter(same);
        let fresh = before.is_none();
        let mut now = before.unwrap_or_else(|| WordsInput {
            boss: boss.to_string(),
            row,
            boss_id: c.id.clone(),
            left: 1.0,
            ..default()
        });
        let wearing = |token: &'static str| {
            battle.combatants.iter().filter(move |c| c.hp > 0 && c.statuses.iter().any(|s| s == token))
        };
        now.marked = wearing(MARK_TOKEN).find(|c| c.is_player).map(|c| c.id.clone());
        now.called = wearing(CALLED_TOKEN).find(|c| c.is_player).map(|c| c.id.clone());
        now.bare = wearing(BARE_TOKEN).next().map(|c| c.id.clone());
        now.loud = wearing(BARE_TOKEN).map(|c| c.id.clone()).collect();
        now.guarded = wearing(GUARD_TOKEN).map(|c| c.id.clone()).collect();
        now.tied = wearing(TIED_TOKEN)
            .map(|c| {
                let has = |token: &str| c.statuses.iter().any(|s| s == token);
                (c.id.clone(), has(TAUT_TOKEN), has(PULLED_TOKEN))
            })
            .collect();
        now.holding = c.statuses.iter().any(|s| s == HOLD_TOKEN);
        now.shows = shown_on(&c.statuses).and_then(|s| [KNIFE, PLATE, CUP].into_iter().find(|k| *k == s));
        now.drunk = status_num(&c.statuses, meld_proto::trials::BOWL_TOKEN) as u32;
        let climbs = open_on(&c.statuses) == Some(Watch::Inhale);
        let ring = ring_on(&c.statuses);
        if climbs {
            (now.spills, now.holding) = (now.holding, ring >= MOUTH);
        }
        for body in wearing(SUMMONED_TOKEN) {
            if !now.bodies.contains(&body.id) {
                now.bodies.push(body.id.clone());
            }
        }
        let has = |token: &str| c.statuses.iter().any(|s| s.starts_with(token));
        let to_go = if has("trial_left:") { status_num(&c.statuses, "trial_left:") as f32 / 100.0 } else { 1.0 };
        let offences = status_num(&c.statuses, "trial_offences:") as f32;
        let asked = status_num(&c.statuses, "trial_count:") as f32 / to_go.max(0.1);
        now.goal = now.goal.max(asked.round() as u32);
        now.progress = if has("trial_left:") { 1.0 - to_go } else { (offences / OFFENCES_FULL).min(1.0) };
        now.left = clock_on(&c.statuses).unwrap_or(1.0);
        if climbs && ring < MOUTH {
            now.left = 1.0 - ring as f32 / MOUTH as f32;
        }
        self.now = Some(now);
        fresh
    }
}

pub(crate) fn feed_boss_words(
    mut battle: ResMut<BattleData>,
    mut words: ResMut<BossWords>,
    mut feed: Local<TrialFeed>,
) {
    if crate::flags::battle_mockup_flag() {
        return;
    }
    let news = if battle.trial_news.is_empty() { Vec::new() } else { std::mem::take(&mut battle.trial_news) };
    feed.read(&battle, &news);
    if words.input != feed.now {
        words.input = feed.now.clone();
    }
}

/// For `MELD_TRIALS`.
pub(crate) fn rehearsed(battle: &BattleData, hero: &str, right: bool) -> Option<Order> {
    use meld_proto::trials::{answer, Answer};
    let mine = &battle.view(hero)?.statuses;
    let foes = || battle.combatants.iter().filter(|c| !c.is_player && c.hp > 0);
    let (boss, asks) = foes().find_map(|c| Some((c, answer(&c.statuses, mine)?)))?;
    let wearing = |token: &str| foes().find(|c| c.statuses.iter().any(|s| s == token)).map(|c| c.id.clone());
    let at = |id: String| {
        let psyker = mine.iter().any(|s| s == "class:psyker");
        let kind = if psyker { psyker_blow(battle, hero) } else { QueuedKind::Attack };
        Some(Order { kind, target: Some(id) })
    };
    let guard = Some(Order { kind: QueuedKind::Defend, target: None });
    let strike = || at(boss.id.clone());
    match (asks, right) {
        (Answer::StrikeTheBody, true) => wearing(SUMMONED_TOKEN).and_then(at),
        (Answer::StrikeTheBare, true) => wearing(BARE_TOKEN).and_then(at),
        (Answer::StrikeTheTaken, true) => at(crate::battle::taken_ally(battle, hero)?.to_string()),
        (Answer::Strike | Answer::Free | Answer::LeaveThem, true) => strike(),
        (Answer::Defend | Answer::HoldFire | Answer::Hush, true) => guard,
        (_, false) if matches!(asks, Answer::Strike | Answer::StrikeTheBody) => guard,
        (_, false) => strike(),
    }
}

/// A Psyker strikes with a Focus: one it holds already, or its first.
fn psyker_blow(battle: &BattleData, hero: &str) -> QueuedKind {
    use meld_proto::skills::{skills_for_class_at, target_of, Target};
    let level = battle.view(hero).map_or(1, |c| c.level);
    let held = crate::battle::held_foci(battle, hero);
    let strikes = |k: &&str| target_of(k) == Target::Enemy;
    let known = || skills_for_class_at("psyker", level).into_iter().map(|d| d.key).filter(|k| strikes(k));
    match known().find(|k: &&'static str| held.iter().any(|h| h == k)) {
        Some(k) => QueuedKind::Focus("reinforce", k),
        None => QueuedKind::Focus("cast", known().next().unwrap_or("gravity_well")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(id: &str, name: &str, is_player: bool, statuses: &[&str]) -> CombatantView {
        CombatantView {
            id: id.into(),
            name: name.into(),
            hp: 50,
            max_hp: 50,
            gauge: 0.0,
            is_player,
            player_id: is_player.then(|| "me".into()),
            level: 1,
            statuses: statuses.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn fight(boss: &str, wears: &[&str]) -> BattleData {
        let mut on = vec![format!("boss:{boss}")];
        on.extend(wears.iter().map(|s| s.to_string()));
        let mut b = body("b", "bog stinger", false, &[]);
        b.statuses = on;
        BattleData { battle_id: "1".into(), combatants: vec![body("h", "Ada", true, &[]), b], ..default() }
    }

    fn wear(battle: &mut BattleData, wears: &[&str]) {
        let c = &mut battle.combatants[1];
        c.statuses.retain(|s| s.starts_with("boss:"));
        c.statuses.extend(wears.iter().map(|s| s.to_string()));
    }

    fn phase(feed: &TrialFeed) -> Option<Phase> {
        feed.now.as_ref().map(|n| n.phase)
    }

    #[test]
    fn a_verdict_outlives_its_statuses_and_a_second_trial_opens_after_it() {
        let mut feed = TrialFeed::default();
        let on = ["trial:guards", "trial_count:4", "trial_left:100", "trial_clock:18/18"];
        let mut battle = fight("miredrowned", &on);
        assert!(feed.read(&battle, &[Said::Opened]));
        assert!(!feed.read(&battle, &[]), "one trial opened twice");
        wear(&mut battle, &["trial:guards", "trial_count:2", "trial_left:50", "trial_clock:9/18"]);
        feed.read(&battle, &[]);
        let now = feed.now.clone().unwrap();
        assert_eq!((now.goal, now.progress, now.left), (4, 0.5, 0.5));

        assert!(!feed.read(&battle, &[Said::Answered]), "the last of its statuses opened it again");
        assert_eq!(phase(&feed), Some(Phase::Answered));
        wear(&mut battle, &[]);
        feed.read(&battle, &[]);
        assert_eq!(phase(&feed), Some(Phase::Answered));

        wear(&mut battle, &on);
        assert!(feed.read(&battle, &[Said::Opened]));
        assert_eq!(phase(&feed), Some(Phase::Open));
        assert_eq!(feed.now.as_ref().unwrap().progress, 0.0);
        feed.read(&battle, &[Said::Missed]);
        assert_eq!(phase(&feed), Some(Phase::Missed));
    }

    #[test]
    fn a_boss_opening_a_trial_takes_nothing_from_the_player() {
        let mut app = App::new();
        app.insert_resource(fight("pyrewarden", &["trial:no_strikes", "trial_clock:12/12"]))
            .init_resource::<BossWords>()
            .add_systems(Update, feed_boss_words);
        app.world_mut()
            .resource_mut::<BattleData>()
            .queued
            .insert("h".into(), Order { kind: QueuedKind::Attack, target: None });
        app.update();
        assert!(app.world().resource::<BossWords>().input.is_some(), "no trial opened");
        assert_eq!(app.world().resource::<BattleData>().queued.len(), 1, "an order was thrown away");
    }

    /// A mid-fight joiner has only the statuses.
    #[test]
    fn a_latecomer_is_shown_which_trial_and_how_far_along() {
        for (wears, row) in [("trial:bare", 0), ("trial:under", 1)] {
            let mut feed = TrialFeed::default();
            let on = [wears, "trial_count:2", "trial_left:40", "trial_clock:4/18"];
            assert!(feed.read(&fight("ashenleviathan", &on), &[]));
            let now = feed.now.unwrap();
            assert_eq!((now.row, now.goal), (row, 5));
            assert!((now.progress - 0.6).abs() < 1e-6 && (now.left - 4.0 / 18.0).abs() < 1e-6);
        }
    }

    #[test]
    fn a_line_stops_when_its_boss_falls_or_it_is_called_off_or_the_fight_changes() {
        let on = ["trial:wake", "trial_left:100"];
        let open = || {
            let (mut feed, battle) = (TrialFeed::default(), fight("choirmother", &on));
            feed.read(&battle, &[]);
            assert_eq!(phase(&feed), Some(Phase::Open));
            (feed, battle)
        };
        let (mut feed, mut battle) = open();
        battle.combatants[1].hp = 0;
        feed.read(&battle, &[]);
        assert_eq!(phase(&feed), None, "the dead sing");

        let (mut feed, battle) = open();
        feed.read(&battle, &[Said::Over]);
        assert_eq!(phase(&feed), None);

        let (mut feed, mut battle) = open();
        feed.read(&battle, &[Said::Missed]);
        battle.battle_id = "2".into();
        wear(&mut battle, &[]);
        feed.read(&battle, &[]);
        assert_eq!(phase(&feed), None, "the last fight's words in this one");
    }

    #[test]
    fn the_named_hero_and_the_bodies_are_found_by_what_they_wear() {
        let mut battle = fight("sepulcher", &["trial:body", "trial_left:100"]);
        battle.combatants.push(body("h2", "Zed", true, &[MARK_TOKEN]));
        battle.combatants.push(body("s", "Headstone", false, &[SUMMONED_TOKEN]));
        let mut feed = TrialFeed::default();
        feed.read(&battle, &[]);
        battle.combatants[3].hp = 0;
        feed.read(&battle, &[]);
        let now = feed.now.unwrap();
        assert_eq!((now.marked.as_deref(), now.bodies), (Some("h2"), vec!["s".to_string()]));
    }

    #[test]
    fn feeding_what_must_be_left_alone_shows() {
        let mut battle = fight("pyrewarden", &["trial:no_strikes", "trial_clock:12/12"]);
        let mut feed = TrialFeed::default();
        feed.read(&battle, &[]);
        assert_eq!(feed.now.as_ref().unwrap().progress, 0.0);
        wear(&mut battle, &["trial:no_strikes", "trial_offences:2", "trial_clock:8/12"]);
        feed.read(&battle, &[]);
        assert_eq!(feed.now.as_ref().unwrap().progress, 0.5);
    }

    #[test]
    fn what_can_be_undone_is_shown_undone() {
        let mut battle = fight("rustfang", &["trial:plates", "trial_count:2", "trial_left:50"]);
        battle.combatants[0].statuses.push(GUARD_TOKEN.into());
        let mut feed = TrialFeed::default();
        feed.read(&battle, &[]);
        let now = feed.now.clone().unwrap();
        assert_eq!((now.goal, now.progress, now.guarded), (4, 0.5, vec!["h".to_string()]));
        wear(&mut battle, &["trial:plates", "trial_count:3", "trial_left:75"]);
        battle.combatants[0].statuses.clear();
        feed.read(&battle, &[]);
        let now = feed.now.clone().unwrap();
        assert_eq!((now.goal, now.progress, now.guarded.len()), (4, 0.25, 0), "a plate fell and still hangs");
    }

    #[test]
    fn the_breath_turns_without_a_new_line() {
        let mut battle = fight("ashenleviathan", &["trial:inhale", "trial_left:100", "trial_ring:4", HOLD_TOKEN, "trial_clock:1/9"]);
        let mut feed = TrialFeed::default();
        assert!(feed.read(&battle, &[Said::Opened]));
        let now = feed.now.clone().unwrap();
        assert_eq!((now.spills, now.holding, now.left), (true, false, 0.6));
        wear(&mut battle, &["trial:inhale", "trial_left:100", "trial_ring:10", "trial_clock:9/9"]);
        assert!(!feed.read(&battle, &[]), "the held breath opened as a new move");
        let now = feed.now.clone().unwrap();
        assert_eq!((now.spills, now.holding, now.left), (false, true, 1.0));
    }

    #[test]
    fn a_chain_is_followed_to_both_ends_and_the_wings_open_without_a_new_move() {
        let mut battle = fight("weepingcolossus", &["trial:chained", "trial_count:2", "trial_left:100"]);
        battle.combatants[0].statuses.extend([TIED_TOKEN.into(), TAUT_TOKEN.into()]);
        battle.combatants.push(body("h2", "Zed", true, &[TIED_TOKEN]));
        let mut feed = TrialFeed::default();
        feed.read(&battle, &[Said::Opened]);
        assert_eq!(feed.now.as_ref().unwrap().tied, [("h".to_string(), true, false), ("h2".to_string(), false, false)]);

        let mut battle = fight("weepingcolossus", &["trial:wings", "trial_count:2", "trial_left:100"]);
        battle.combatants[0].statuses.push(MARK_TOKEN.into());
        let mut feed = TrialFeed::default();
        assert!(feed.read(&battle, &[Said::Opened]));
        battle.combatants[0].statuses.clear();
        wear(&mut battle, &["trial:wings", "trial_count:2", "trial_left:100", HOLD_TOKEN]);
        assert!(!feed.read(&battle, &[]));
        let now = feed.now.unwrap();
        assert_eq!((now.row, now.holding, now.marked), (2, true, None));
    }

    #[test]
    fn a_boss_under_the_ground_is_followed_from_grave_to_grave() {
        let mut battle = fight("sepulcher", &["trial:burrows", "trial_left:100", "trial_clock:2/2"]);
        battle.combatants.push(body("s", "Headstone", false, &[SUMMONED_TOKEN]));
        let mut feed = TrialFeed::default();
        assert!(feed.read(&battle, &[Said::Opened]));
        assert_eq!(feed.now.as_ref().map(|n| (n.row, n.holding)), Some((2, false)));
        wear(&mut battle, &["trial:burrows", "trial_left:100", HOLD_TOKEN, "trial_clock:5/5"]);
        battle.combatants[2].statuses.push(BARE_TOKEN.into());
        battle.combatants[0].statuses.push(MARK_TOKEN.into());
        assert!(!feed.read(&battle, &[]));
        let now = feed.now.clone().unwrap();
        assert_eq!((now.holding, now.bare.as_deref(), now.marked.as_deref()), (true, Some("s"), Some("h")));
        assert!(!feed.read(&battle, &[Said::Driven]) && !feed.read(&battle, &[Said::RoseUp]));
        assert_eq!(feed.now.map(|n| (n.driven, n.rose, n.phase)), Some((1, 1, Phase::Open)));
    }

    #[test]
    fn the_rehearsal_sends_each_blow_where_it_counts() {
        let order = |b: &BattleData, h: &str, right| rehearsed(b, h, right).map(|o| (o.kind, o.target));
        let strike = |id: &str| Some((QueuedKind::Attack, Some(id.to_string())));
        let guard = Some((QueuedKind::Defend, None));

        let mut song = fight("choirmother", &["trial:wake"]);
        song.combatants.push(body("h2", "Zed", true, &[MARK_TOKEN]));
        assert_eq!((order(&song, "h", true), order(&song, "h2", true)), (strike("h2"), guard.clone()));
        assert_eq!(order(&song, "h", false), strike("b"));
        song.combatants[0].statuses.push("class:psyker".into());
        assert_eq!(order(&song, "h", true), Some((QueuedKind::Focus("cast", "gravity_well"), Some("h2".into()))));
        song.combatants[0].statuses.push("focus:gravity_well:1".into());
        assert_eq!(order(&song, "h", true), Some((QueuedKind::Focus("reinforce", "gravity_well"), Some("h2".into()))));

        let mut scales = fight("ashenleviathan", &["trial:bare"]);
        scales.combatants.push(body("s1", "Scale", false, &[SUMMONED_TOKEN]));
        scales.combatants.push(body("s2", "Scale", false, &[SUMMONED_TOKEN, BARE_TOKEN]));
        assert_eq!((order(&scales, "h", true), order(&scales, "h", false)), (strike("s2"), strike("b")));

        let mut plates = fight("rustfang", &["trial:plates"]);
        assert_eq!(order(&plates, "h", true), guard);
        plates.combatants[0].statuses.push(GUARD_TOKEN.into());
        assert_eq!(order(&plates, "h", true), strike("b"));
    }

    /// Or it is drawn twice, once as a bubble.
    #[test]
    fn everything_the_words_say_is_known_to_be_theirs() {
        for status in ["trial_opened", "trial_answered", "trial_missed", "trial_over", MOVED_STATUS, PARTED_STATUS, CAUGHT_STATUS, DRIVEN_STATUS, ROSE_UP_STATUS] {
            let said = [HitEffect {
                target: "b".into(),
                kind: "status".into(),
                amount: None,
                hp_after: 1,
                crit: false,
                modifier: None,
                status: Some(status.into()),
            }];
            assert!(said_by(&said).is_some(), "{status}");
        }
    }

    #[test]
    fn a_boss_s_own_line_is_performed_and_its_casts_still_shout() {
        let battle = fight("hollowbishop", &[]);
        assert!(performed(&battle, "b", "Sermon of silence!"));
        assert!(!performed(&battle, "b", "THE HYMN OF NOTHING!"));
        assert!(!performed(&battle, "h", "Sermon of silence!"));
    }
}

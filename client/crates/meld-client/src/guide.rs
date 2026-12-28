//! Tansy, who talks a new player through the first delve: the face its lessons are said with,
//! and the ones that stop a fight until they are answered (`DG-104`, `DG-111`, `DG-120`, `DG-125`).

use super::*;

use crate::battle::{packs_round, results_showing};
use crate::delve_coach::{coaching, DelveCoach, Lesson, HURT};
use crate::goal_hud::SALVE;
use crate::world_render::WorldAssets;

const NAME: &str = "Tansy";
const PICTURE: &str = "npc_townsfolk_harefolk";
const FACE: f32 = 72.0;
/// How long a card any order answers is up before one does, so a key already on its way down does not
/// put it away unread.
const LOOK_SECS: f32 = 1.0;
/// Under the server's own limit on a held fight, so an answer that never comes frees both.
const GIVE_UP_SECS: f32 = 150.0;
/// A blow nearer than this is too late to do anything about.
const TOO_LATE: f32 = 0.3;

/// Tansy's face and name beside `line`.
pub(crate) fn speak(p: &mut ChildSpawnerCommands, wa: Option<&WorldAssets>, line: impl Into<String>, size: f32) {
    p.spawn(Node { column_gap: Val::Px(14.0), align_items: AlignItems::Center, ..default() }).with_children(|row| {
        row.spawn(glass::niche(FACE + 12.0, false)).with_children(|n| crate::icons::Art::Npc(PICTURE).draw(n, wa, FACE));
        row.spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            flex_shrink: 1.0,
            flex_basis: Val::Px(0.0),
            flex_grow: 1.0,
            ..default()
        })
        .with_children(|words| {
            words.spawn(glass::text(NAME, size, glass::TITLE));
            words.spawn(glass::text(line, size, glass::TEXT));
        });
    });
}

/// What a fight stops for until the player answers it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Stop {
    /// A creature is winding up at one of theirs: any order answers it.
    Windup,
    /// Somebody is badly hurt: only drinking answers it.
    Drink,
    /// The creatures came up behind the party, or the party behind them: any order answers it.
    Ambushed,
    Surprised,
    /// More than one pack stands round the party: any order answers it.
    Surrounded,
    /// The boss nobody beats: any order answers it.
    Unbeatable,
}

#[derive(Default)]
pub(crate) struct FightLesson {
    pub(crate) stop: Option<Stop>,
    age: f32,
    /// There is something to teach as soon as a hero can act, so auto-battle stands back.
    pub(crate) owed: bool,
    answered: Vec<Stop>,
    /// The server has stopped this fight, so what counts down here waits with it.
    pub(crate) held: bool,
}

impl FightLesson {
    pub(crate) fn lets(&self, kind: QueuedKind) -> bool {
        match self.stop {
            None => true,
            Some(Stop::Drink) => mends(kind),
            Some(Stop::Windup | Stop::Ambushed | Stop::Surprised | Stop::Surrounded | Stop::Unbeatable) => self.age >= LOOK_SECS,
        }
    }

    pub(crate) fn ordered(&mut self, kind: QueuedKind) {
        if mends(kind) {
            self.answered.push(Stop::Drink);
        }
        self.answered.extend(self.stop.take().filter(|s| *s != Stop::Drink));
    }

    /// Seconds to count down by.
    pub(crate) fn pass(&self, dt: f32) -> f32 {
        if self.held { 0.0 } else { dt }
    }
}

fn mends(kind: QueuedKind) -> bool {
    use meld_proto::consumables::ConsumableEffect::{FullHeal, Heal};
    matches!(kind, QueuedKind::Item(k) if matches!(item_effect(k), Some(Heal | FullHeal)))
}

/// What `hero`, whose turn it is, should be told about a blow in the air at one of ours.
fn about_the_windup(battle: &BattleData, hero: &str) -> Option<String> {
    battle.windups.iter().filter(|w| w.left > TOO_LATE).find_map(|w| {
        let target = w.target.as_ref().filter(|t| battle.your_ids.contains(t) && battle.alive(t))?;
        let foe = battle.view(&w.who)?;
        let boss = foe.statuses.iter().any(|s| s.starts_with("boss:"));
        let can_stop = !boss && !crate::turn_preview::steady(foe);
        let (them, whose) = (battle.hero_label(target), target == hero);
        let see = format!("Look out! The {} is winding up its big blow at {them}. See the crack run across the floor?", foe.name);
        let brace = "Defend [D] and it lands for half.";
        Some(match (can_stop, whose) {
            (true, true) => format!("{see} Hit it hard enough before that arrives and it loses the blow. If you can't, {brace}"),
            (true, false) => format!("{see} Hit it hard enough before that arrives and it loses the blow."),
            (false, true) => format!("{see} This one can't be stopped. {brace}"),
            (false, false) => return None,
        })
    })
}

fn about_the_salve(battle: &BattleData, hero: &str) -> Option<String> {
    let c = badly_hurt(battle)?;
    let drink = if c.id == hero {
        "Drink a Bloom Salve".to_string()
    } else {
        format!("Have {} give them a Bloom Salve", battle.hero_label(hero))
    };
    Some(format!(
        "{} is badly hurt, and wounds don't close on their own. {drink}: choose Item [I], then Bloom Salve. \
         I'll hold everything still until you do.",
        battle.hero_label(&c.id)
    ))
}

/// The jump one side got on the other as this fight began.
fn the_jump(battle: &BattleData) -> Option<Stop> {
    match battle.opening.as_str() {
        "ambush" => Some(Stop::Ambushed),
        "surprise" => Some(Stop::Surprised),
        _ => None,
    }
}

const AMBUSHED: &str = "That was an ambush. They reached you from behind, so they got to act first. Running from a \
                        creature shows it your back: turn and walk at it before it reaches you, and nobody gets the \
                        jump. Now, choose what to do.";
const SURPRISED: &str = "You took them by surprise, so you get to act first. Creatures only look the way they are \
                         walking: wait for one to turn away, come up behind it, and you can do this again. Now, make \
                         it count.";

/// The most packs one fight can have round a party (`worldgen.delve_pile_in_packs`, and the first).
const SIDES: usize = 4;

fn about_being_surrounded(battle: &BattleData) -> String {
    let packs = match packs_round(battle).len() {
        n if n >= SIDES => "Four packs have you surrounded, one on every side, and that is as bad as it gets.".to_string(),
        n => format!("You're surrounded: {n} packs at once, and it can be as many as four, one on every side."),
    };
    format!(
        "{packs} Your back row has no cover now, and whoever is behind you hits half as hard again. Finish one pack \
         first: when only one is left, you can face it. Next time, fight away from other creatures. Any that \
         are chasing you will join in."
    )
}

fn about_the_unbeatable(foe: &CombatantView) -> String {
    format!(
        "Oh no. That's the {}, and it's a crazy strong boss! Nobody has ever beaten it, and there's no \
         running from it. It will knock you down, and soon. That's all right: this one time, everything \
         you carry goes home with you. So hit it with the best you have!",
        foe.name
    )
}

fn unbeatable(battle: &BattleData) -> Option<&CombatantView> {
    battle.combatants.iter().find(|c| c.statuses.iter().any(|s| s == meld_proto::statuses::UNBEATABLE))
}

fn is_surrounded(battle: &BattleData) -> bool {
    let caught = |c: &CombatantView| c.hp > 0 && c.statuses.iter().any(|s| s == meld_proto::statuses::SURROUNDED);
    battle.your_ids.iter().filter_map(|h| battle.view(h)).any(caught)
}

fn badly_hurt(battle: &BattleData) -> Option<&CombatantView> {
    let share = |c: &CombatantView| c.hp as f32 / c.max_hp.max(1) as f32;
    let ours = battle.your_ids.iter().filter_map(|h| battle.view(h));
    ours.filter(|c| c.hp > 0 && share(c) < HURT).min_by(|a, b| share(a).total_cmp(&share(b)))
}

/// Whether a lesson is waiting for a hero to be able to act, and what to stop for now.
fn due(battle: &BattleData, bag: &RunBackpack, knows: impl Fn(Lesson) -> bool) -> (bool, Option<Stop>) {
    // This fight is meant to be lost, and soon: past the warning, nothing in it is worth stopping for.
    if unbeatable(battle).is_some() {
        let owed = !knows(Lesson::Unbeatable);
        return (owed, (owed && battle.active.is_some()).then_some(Stop::Unbeatable));
    }
    let has_one = |h: &str| {
        let slot = battle.your_ids.iter().position(|id| id == h);
        slot.is_some_and(|s| bag.pouch(s).iter().any(|(kind, n)| kind == SALVE && *n > 0))
    };
    let warn = |h: &str| !knows(Lesson::Windup) && about_the_windup(battle, h).is_some();
    let drink = |h: &str| !knows(Lesson::Heal) && has_one(h) && badly_hurt(battle).is_some();
    let jump = the_jump(battle).filter(|s| !knows(s.lesson()));
    let round = Some(Stop::Surrounded).filter(|s| !knows(s.lesson()) && is_surrounded(battle));
    let any = jump.or(round);
    let owed = battle.your_ids.iter().filter(|h| battle.alive(h)).any(|h| any.is_some() || warn(h) || drink(h));
    let stop = battle.active.as_deref().and_then(|h| match () {
        _ if warn(h) => Some(Stop::Windup),
        _ if drink(h) => Some(Stop::Drink),
        _ => any,
    });
    (owed, stop)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn teach_in_the_fight(
    time: Res<Time>,
    dungeon: Res<world_render::DungeonSceneRes>,
    unlocks: Res<UnlocksRes>,
    tutorial: Res<Tutorial>,
    backpack: Res<RunBackpack>,
    report: Res<LootReport>,
    levelup: Res<LevelUpQueue>,
    mut coach: ResMut<DelveCoach>,
    mut battle: ResMut<BattleData>,
    mut menu: ResMut<BattleMenu>,
    mut run: ResMut<TutorialRun>,
) {
    let taught = coaching(&dungeon, &unlocks) || coach.sees_it_through();
    if !run.lesson.answered.is_empty() {
        for stop in std::mem::take(&mut run.lesson.answered) {
            if taught {
                coach.learn(stop.lesson());
            }
        }
    }
    let quiet = run.battle_intro.is_some()
        || tutorial.show_run_popup
        || battle.spectating
        || crate::flags::autoplay_flag()
        || results_showing(&report, &levelup);
    let (owed, stop) = if taught && !quiet { due(&battle, &backpack, |l| coach.knows(l)) } else { (false, None) };
    if run.lesson.owed != owed {
        run.lesson.owed = owed;
    }
    // Orders auto-battle gave ahead of time would go off before the lesson could be said.
    if owed && !battle.queued.is_empty() {
        battle.queued.clear();
    }
    if run.lesson.stop != stop {
        run.lesson.stop = stop;
        run.lesson.age = 0.0;
        if stop.is_some() {
            crate::battle::reset_menu(&mut menu);
        }
        if stop == Some(Stop::Drink) && crate::battle_radial::radial_root(&battle, &menu) {
            menu.cursor = crate::battle_radial::ITEM;
        }
    } else if let Some(stop) = stop {
        run.lesson.age += time.delta_secs();
        if run.lesson.age >= GIVE_UP_SECS {
            coach.learn(stop.lesson());
        }
    }
}

impl Stop {
    fn lesson(self) -> Lesson {
        match self {
            Stop::Windup => Lesson::Windup,
            Stop::Drink => Lesson::Heal,
            Stop::Ambushed => Lesson::Ambush,
            Stop::Surprised => Lesson::Surprise,
            Stop::Surrounded => Lesson::Surrounded,
            Stop::Unbeatable => Lesson::Unbeatable,
        }
    }
}

/// The next fight starts with nothing left over from this one.
pub(crate) fn put_the_fight_lesson_away(mut run: ResMut<TutorialRun>) {
    let answered = std::mem::take(&mut run.lesson).answered;
    run.lesson.answered = answered;
}

/// The party in the middle and the four sides a pack can stand on, those that are there lit.
fn who_is_where(p: &mut ChildSpawnerCommands, round: &std::collections::HashSet<usize>) {
    const NICHE: f32 = 40.0;
    let row = || Node { column_gap: Val::Px(4.0), justify_content: JustifyContent::Center, ..default() };
    let side = |r: &mut ChildSpawnerCommands, at: usize| {
        let here = round.contains(&at);
        r.spawn(glass::niche(NICHE, here)).with_children(|n| {
            if here {
                crate::icons::spawn_icon(n, None, "ui_skull", NICHE - 14.0);
            }
        });
    };
    p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), margin: UiRect::top(Val::Px(12.0)), ..default() })
        .with_children(|map| {
            map.spawn(row()).with_children(|r| side(r, 2));
            map.spawn(row()).with_children(|r| {
                side(r, 0);
                r.spawn(glass::niche(NICHE, false)).with_children(|n| crate::icons::spawn_icon(n, None, "ui_party", NICHE - 14.0));
                side(r, 1);
            });
            map.spawn(row()).with_children(|r| side(r, 3));
        });
}

#[derive(Component)]
pub(crate) struct FightLessonRoot;

/// Where the fight explainer's card stands, which is never up with this one.
pub(crate) fn fight_lesson_card(
    mut commands: Commands,
    battle: Res<BattleData>,
    run: Res<TutorialRun>,
    wa: Option<Res<WorldAssets>>,
    root_q: Query<Entity, With<FightLessonRoot>>,
    mut shown: Local<Option<String>>,
) {
    let line = battle.active.as_deref().and_then(|hero| match run.lesson.stop? {
        Stop::Windup => about_the_windup(&battle, hero),
        Stop::Drink => about_the_salve(&battle, hero),
        Stop::Ambushed => Some(AMBUSHED.into()),
        Stop::Surprised => Some(SURPRISED.into()),
        Stop::Surrounded => Some(about_being_surrounded(&battle)),
        Stop::Unbeatable => unbeatable(&battle).map(about_the_unbeatable),
    });
    let round = (run.lesson.stop == Some(Stop::Surrounded)).then(|| packs_round(&battle));
    if *shown == line && root_q.is_empty() == line.is_none() {
        return;
    }
    for e in &root_q {
        commands.entity(e).despawn();
    }
    shown.clone_from(&line);
    let Some(line) = line else { return };
    commands
        .spawn((
            FightLessonRoot,
            GlobalZIndex(900),
            Node { position_type: PositionType::Absolute, top: Val::Px(112.0), left: Val::Px(24.0), ..default() },
        ))
        .with_children(|root| {
            root.spawn(glass::panel_capped(Val::Px(460.0), Val::Vw(70.0)))
                .with_children(|p| {
                    speak(p, wa.as_deref(), line, 15.0);
                    if let Some(round) = round {
                        who_is_where(p, &round);
                    }
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::turn_preview::WindupView;

    fn body(id: &str, name: &str, hp: i32, statuses: &[&str]) -> CombatantView {
        CombatantView {
            id: id.into(),
            name: name.into(),
            hp,
            max_hp: 100,
            gauge: 1.0,
            is_player: id.starts_with('h'),
            player_id: None,
            level: 1,
            statuses: statuses.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn fight(hp: i32, foe: &[&str], aimed_at: Option<&str>) -> BattleData {
        let windups = aimed_at.map(|t| WindupView { who: "m1".into(), target: Some(t.into()), left: 2.0, total: 3.0 });
        BattleData {
            your_ids: vec!["h1".into(), "h2".into()],
            combatants: vec![body("h1", "Ada", hp, &[]), body("h2", "Bo", 100, &[]), body("m1", "Thornback Boar", 80, foe)],
            active: Some("h1".into()),
            windups: windups.into_iter().collect(),
            ..default()
        }
    }

    fn salves(slot: usize) -> RunBackpack {
        let mut bag = RunBackpack { pouches: vec![vec![], vec![]], ..default() };
        bag.pouches[slot].push((SALVE.into(), 1));
        bag
    }

    #[test]
    fn only_a_salve_answers_a_hero_who_is_badly_hurt() {
        let (hurt, bag) = (fight(40, &[], None), salves(0));
        assert_eq!(due(&hurt, &bag, |_| false), (true, Some(Stop::Drink)));
        let mut lesson = FightLesson { stop: Some(Stop::Drink), age: 60.0, ..default() };
        for kind in [QueuedKind::Attack, QueuedKind::Defend, QueuedKind::Flee, QueuedKind::Item("fire_pot")] {
            assert!(!lesson.lets(kind), "{kind:?}");
        }
        assert!(lesson.lets(QueuedKind::Item(SALVE)));
        lesson.ordered(QueuedKind::Item(SALVE));
        assert_eq!((lesson.stop, lesson.answered.as_slice()), (None, [Stop::Drink].as_slice()));
        assert_eq!(due(&hurt, &bag, |l| l == Lesson::Heal), (false, None), "and it is asked once");
    }

    /// The one way this could go wrong is a player told to drink who has nothing to drink.
    #[test]
    fn nobody_is_held_for_a_salve_they_cannot_reach() {
        let hurt = fight(40, &[], None);
        assert_eq!(due(&hurt, &RunBackpack::default(), |_| false), (false, None));
        assert_eq!(due(&hurt, &salves(1), |_| false), (true, None), "another hero has it, and it is not their turn");
        assert_eq!(due(&fight(90, &[], None), &salves(0), |_| false), (false, None), "a scratch");
        assert_eq!(due(&fight(0, &[], None), &salves(1), |_| false), (false, None), "the fallen cannot drink");
        let nobody_up = BattleData { active: None, ..fight(40, &[], None) };
        assert_eq!(due(&nobody_up, &salves(0), |_| false), (true, None), "the fight runs until a hero can act");
    }

    #[test]
    fn a_wind_up_is_said_first_and_says_only_what_would_work() {
        let knows_none = |_: Lesson| false;
        let at_me = fight(40, &[], Some("h1"));
        assert_eq!(due(&at_me, &salves(0), knows_none), (true, Some(Stop::Windup)));
        let said = about_the_windup(&at_me, "h1").unwrap();
        assert!(said.contains("Thornback Boar") && said.contains("Ada") && said.contains("Hit it") && said.contains("Defend"), "{said}");
        let said = about_the_windup(&fight(100, &[], Some("h2")), "h1").unwrap();
        assert!(said.contains("Hit it") && !said.contains("Defend"), "bracing guards nobody else: {said}");
        for steady in ["boss:briarlord", "gauge_guard"] {
            let said = about_the_windup(&fight(100, &[steady], Some("h1")), "h1").unwrap();
            assert!(said.contains("can't be stopped") && said.contains("Defend") && !said.contains("Hit it"), "{said}");
            assert_eq!(about_the_windup(&fight(100, &[steady], Some("h2")), "h1"), None, "nothing this hero can do");
        }
        assert_eq!(about_the_windup(&fight(100, &[], Some("somebody_else")), "h1"), None);
    }

    #[test]
    fn whoever_got_the_jump_is_explained_once_and_after_what_cannot_wait() {
        let opened = |how: &str, hp, at| BattleData { opening: how.into(), ..fight(hp, &[], at) };
        for (how, stop, lesson) in [
            ("ambush", Stop::Ambushed, Lesson::Ambush),
            ("surprise", Stop::Surprised, Lesson::Surprise),
        ] {
            assert_eq!(due(&opened(how, 100, None), &salves(0), |_| false), (true, Some(stop)));
            assert_eq!(due(&opened(how, 100, None), &salves(0), |l| l == lesson), (false, None), "said once");
            assert_eq!(due(&opened(how, 100, Some("h1")), &salves(0), |_| false).1, Some(Stop::Windup));
            assert_eq!(due(&opened(how, 40, None), &salves(0), |_| false).1, Some(Stop::Drink));
            let mut said = FightLesson { stop: Some(stop), age: LOOK_SECS, ..default() };
            assert!(said.lets(QueuedKind::Attack));
            said.ordered(QueuedKind::Attack);
            assert_eq!((said.stop, said.answered.as_slice()), (None, [stop].as_slice()));
        }
        assert_eq!(due(&opened("rolled", 100, None), &salves(0), |_| false), (false, None), "nobody got the jump");
    }

    #[test]
    fn a_key_already_going_down_does_not_answer_a_wind_up_unread() {
        let mut lesson = FightLesson { stop: Some(Stop::Windup), ..default() };
        assert!(!lesson.lets(QueuedKind::Attack));
        lesson.age = LOOK_SECS;
        assert!(lesson.lets(QueuedKind::Attack) && lesson.lets(QueuedKind::Defend));
        lesson.ordered(QueuedKind::Defend);
        assert_eq!(lesson.answered, [Stop::Windup]);
    }

    #[test]
    fn being_surrounded_is_explained_once_and_counts_the_packs() {
        let round = |fronts: &[&str]| {
            let mut f = fight(100, &[], None);
            f.combatants.retain(|c| !c.id.starts_with('m'));
            for (i, front) in fronts.iter().enumerate() {
                f.combatants.push(body(&format!("m{i}"), "Thornback Boar", 80, &[front]));
            }
            if fronts.len() > 1 {
                f.combatants[0].statuses.push(meld_proto::statuses::SURROUNDED.into());
            }
            f
        };
        let bag = RunBackpack::default();
        let two = round(&["front:0", "front:1"]);
        assert_eq!(due(&two, &bag, |_| false), (true, Some(Stop::Surrounded)));
        assert_eq!(due(&two, &bag, |l| l == Lesson::Surrounded), (false, None));
        assert_eq!(due(&round(&["front:0"]), &bag, |_| false), (false, None));
        assert!(about_being_surrounded(&two).contains("2 packs") && about_being_surrounded(&two).contains("as many as four"));
        assert!(about_being_surrounded(&round(&["front:0", "front:1", "front:2", "front:3"])).starts_with("Four packs"));
        let jumped = BattleData { opening: "ambush".into(), ..round(&["front:0", "front:1"]) };
        assert_eq!(due(&jumped, &bag, |_| false).1, Some(Stop::Ambushed), "one thing at a time");
    }

    #[test]
    fn the_boss_nobody_beats_is_owned_up_to_before_anything_else() {
        let last = BattleData { opening: "ambush".into(), ..fight(20, &["boss:pyrewarden", meld_proto::statuses::UNBEATABLE], Some("h1")) };
        let bag = salves(0);
        assert_eq!(due(&last, &bag, |_| false), (true, Some(Stop::Unbeatable)));
        assert_eq!(due(&last, &bag, |l| l == Lesson::Unbeatable), (false, None), "and the fight is not stopped again");
        assert_ne!(due(&fight(100, &["boss:pyrewarden"], None), &bag, |_| false).1, Some(Stop::Unbeatable));
        let said = about_the_unbeatable(unbeatable(&last).unwrap());
        assert!(said.contains("crazy strong boss") && said.contains("goes home with you"), "{said}");
    }
}

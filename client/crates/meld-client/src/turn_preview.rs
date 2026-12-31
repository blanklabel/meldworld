//! What the turn bar shows of the next few seconds, without a word: the stretch just before GO
//! where a blow sends a creature back, and the blow being aimed throwing its target there.

use bevy::prelude::*;
use meld_client::net::CombatantView;
use meld_proto::abilities::{Tell, Told};

use crate::turn_order::{icon_x, lane_of, lane_set, Lane, TurnBarView, TurnFace, ICON, ICON_INSET, TRACK_W};
use crate::{BattleData, BattleMenu, MenuLevel, PartyRoster, QueuedKind};

const DANGER: Color = Color::srgb(1.0, 0.42, 0.30);
/// The hot stretch is this many lengths of rail, each hotter than the one before.
const EMBERS: usize = 12;
/// Faces strung out between where the target is and where the blow would throw it.
const GHOSTS: usize = 5;

/// A creature's blow in the air.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct WindupView {
    pub(crate) who: String,
    pub(crate) target: Option<String>,
    pub(crate) left: f32,
    pub(crate) total: f32,
}

/// How much of its wind-up is broken, 0..1, if it is winding up.
pub(crate) fn broken(c: &CombatantView) -> Option<f32> {
    let pct = c.statuses.iter().find_map(|s| s.strip_prefix("winding:"))?;
    Some(pct.parse::<f32>().unwrap_or(0.0) / 100.0)
}

/// It was stopped or knocked too lately to be stopped again.
pub(crate) fn steady(c: &CombatantView) -> bool {
    let lamp = c.statuses.iter().any(|s| s == meld_proto::statuses::LAMP);
    c.statuses.iter().any(|s| s == "gauge_guard") || lamp && broken(c).is_some()
}

/// Whether a plain blow late in its charge can send it back: not a boss, and once a turn.
fn gives_ground(c: &CombatantView) -> bool {
    !c.is_player && !c.statuses.iter().any(|s| s == "cut_off" || s.starts_with("boss:"))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum After {
    Same,
    /// Its gauge once the blow has landed.
    Back(f32),
    Stopped,
}

/// Where one blow leaves its target, leaving out what only a crit would do.
pub(crate) fn after_blow(c: &CombatantView, knock: Option<f32>, (from, loss): (f32, f32)) -> After {
    let knock = knock.filter(|_| !steady(c));
    if broken(c).is_some() {
        let last_plate = Told::read(&c.statuses).is_some_and(|t| t.tell == Tell::Plates && t.left == 1);
        // A boss's blow still lands with every plate off.
        let boss = c.statuses.iter().any(|s| s.starts_with("boss:"));
        return if knock.is_some() || last_plate && !boss { After::Stopped } else { After::Same };
    }
    let start = c.gauge as f32;
    let mut g = (start - knock.unwrap_or(0.0)).max(0.0);
    if from > 0.0 && gives_ground(c) && (from..1.0).contains(&g) {
        g -= loss;
    }
    if start - g > 0.005 {
        After::Back(g)
    } else {
        After::Same
    }
}

fn knock_of(kind: QueuedKind, roster: &PartyRoster) -> Option<f32> {
    match kind {
        QueuedKind::Skill(k) | QueuedKind::Focus("cast" | "reinforce", k) => roster.knock(k),
        _ => None,
    }
}

/// The creature being aimed at and what the blow in hand would do to it.
fn aimed<'a>(battle: &'a BattleData, menu: &BattleMenu, roster: &PartyRoster) -> Option<(&'a CombatantView, After)> {
    if menu.level != MenuLevel::Target {
        return None;
    }
    let (_, kind) = menu.pending.as_ref()?;
    let c = battle.view(&menu.rows.get(menu.cursor)?.1)?;
    (!c.is_player && c.hp > 0).then(|| (c, after_blow(c, knock_of(*kind, roster), roster.cut_off)))
}

/// Whether the order in hand would burst this one.
pub(crate) fn burst_by_aiming(battle: &BattleData, menu: &BattleMenu, who: &str) -> bool {
    let swollen = |c: &CombatantView| Told::read(&c.statuses).is_some_and(|t| t.tell == Tell::Swell);
    menu.level == MenuLevel::Target
        && menu.rows.get(menu.cursor).is_some_and(|row| row.1 == who)
        && battle.view(who).is_some_and(swollen)
}

#[derive(Component)]
pub(crate) struct Ember(Lane, usize);
#[derive(Component)]
pub(crate) struct Ghost(usize);
#[derive(Component)]
pub(crate) struct GhostFace;

fn at(left: f32, top: f32, width: f32, height: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(left),
        top: Val::Px(top),
        width: Val::Px(width),
        height: Val::Px(height),
        ..default()
    }
}

fn hidden(node: Node) -> Node {
    Node { display: Display::None, ..node }
}

/// The middle of a sprite sheet's canvas, filling a slot this big inside its border.
fn zoomed(slot: f32, border: f32) -> Node {
    let inner = slot * crate::turn_order::SPRITE_ZOOM;
    let inset = -(inner - slot) * 0.5 - border;
    at(inset, inset, inner, inner)
}

/// Behind every line and icon.
pub(crate) fn spawn_embers(lane: &mut ChildSpawnerCommands) {
    for rail in [Lane::Foe, Lane::Fast] {
        for i in 0..EMBERS {
            lane.spawn((Ember(rail, i), hidden(at(0.0, 0.0, 0.0, 0.0)), BackgroundColor(Color::NONE)));
        }
    }
}

pub(crate) fn spawn_ghosts(lane: &mut ChildSpawnerCommands) {
    for i in 0..GHOSTS {
        lane.spawn((Ghost(i), hidden(Node { overflow: Overflow::clip(), ..at(0.0, 0.0, ICON, ICON) }))).with_children(|g| {
            let tint = Color::srgb(1.0, 0.92, 0.70).with_alpha(ghost_alpha(i));
            g.spawn((GhostFace, ImageNode { color: tint, ..default() }, zoomed(ICON, 0.0)));
        });
    }
}

/// Faint where it is thrown from, near solid where it ends up.
fn ghost_alpha(i: usize) -> f32 {
    0.22 + 0.63 * (i as f32 / (GHOSTS - 1) as f32).powi(2)
}

pub(crate) fn tick_windups(time: Res<Time>, run: Res<crate::TutorialRun>, mut battle: ResMut<BattleData>) {
    if battle.windups.is_empty() {
        return;
    }
    let dt = if crate::flags::battle_mockup_flag() { 0.0 } else { run.lesson.pass(time.delta_secs()) };
    let alive: Vec<String> = battle.combatants.iter().filter(|c| c.hp > 0).map(|c| c.id.clone()).collect();
    battle.windups.retain_mut(|w| {
        w.left -= dt;
        w.left > -1.0 && alive.contains(&w.who)
    });
}

fn show(node: &mut Mut<Node>, on: bool) {
    let want = if on { Display::Flex } else { Display::None };
    if node.display != want {
        node.display = want;
    }
}

fn px(v: &mut Val, to: f32) {
    if !matches!(v, Val::Px(p) if (*p - to).abs() < 0.05) {
        *v = Val::Px(to);
    }
}

pub(crate) fn drive_preview(
    time: Res<Time>,
    battle: Res<BattleData>,
    menu: Res<BattleMenu>,
    roster: Res<PartyRoster>,
    view: Res<TurnBarView>,
    faces: Query<(&TurnFace, &ImageNode), Without<GhostFace>>,
    mut embers: Query<(&Ember, &mut Node, &mut BackgroundColor), Without<Ghost>>,
    mut ghosts: Query<(&Ghost, &mut Node)>,
    mut ghost_faces: Query<&mut ImageNode, With<GhostFace>>,
) {
    let set = lane_set(&battle);
    let (from, _) = roster.cut_off;
    let left = icon_x(from) + ICON * 0.5;
    let step = (TRACK_W - left) / EMBERS as f32;
    let beat = ((time.elapsed_secs() * 9.0).sin() * 4.0).round() / 4.0;
    for (ember, mut node, mut bg) in &mut embers {
        let here = || battle.combatants.iter().filter(|c| c.hp > 0 && !c.is_player && lane_of(c, false) == ember.0);
        let live = here().any(|c| gives_ground(c) && (from..1.0).contains(&(c.gauge as f32)));
        show(&mut node, from > 0.0 && here().next().is_some());
        let hot = (ember.1 + 1) as f32 / EMBERS as f32;
        let tall = if live { 4.0 + hot * 12.0 } else { 2.0 + hot * 3.0 };
        px(&mut node.left, left + ember.1 as f32 * step);
        px(&mut node.top, set.top(ember.0) + ICON_INSET + (ICON - tall) * 0.5);
        px(&mut node.width, step + 0.5);
        px(&mut node.height, tall);
        let want = DANGER.with_alpha(if live { hot * (0.55 + 0.15 * beat) } else { hot * 0.30 });
        if bg.0 != want {
            bg.0 = want;
        }
    }
    let aim = aimed(&battle, &menu, &roster).and_then(|(c, after)| match after {
        After::Same => None,
        After::Back(g) => Some((c, g)),
        After::Stopped => Some((c, 0.0)),
    });
    let (mut now, mut x, mut y) = (0.0, 0.0, 0.0);
    if let Some((c, g)) = &aim {
        (x, y) = (icon_x(*g), set.top(lane_of(c, false)) + ICON_INSET);
        now = view.drawn.get(&c.id).copied().unwrap_or_else(|| icon_x(c.gauge as f32));
        if let Some((_, face)) = faces.iter().find(|(f, _)| f.id == c.id) {
            for mut mine in &mut ghost_faces {
                if mine.image != face.image {
                    mine.image = face.image.clone();
                }
            }
        }
    }
    for (ghost, mut node) in &mut ghosts {
        show(&mut node, aim.is_some());
        px(&mut node.left, now + (x - now) * (ghost.0 + 1) as f32 / GHOSTS as f32);
        px(&mut node.top, y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CUT: (f32, f32) = (0.75, 0.5);

    fn foe(gauge: f64, statuses: &[&str]) -> CombatantView {
        CombatantView {
            id: "m".into(),
            name: "Boar".into(),
            hp: 10,
            max_hp: 10,
            gauge,
            is_player: false,
            player_id: None,
            level: 1,
            statuses: statuses.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn back(c: &CombatantView, knock: Option<f32>) -> f32 {
        match after_blow(c, knock, CUT) {
            After::Back(g) => g,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_plain_blow_only_moves_a_creature_about_to_act() {
        assert_eq!(after_blow(&foe(0.6, &[]), None, CUT), After::Same);
        assert!((back(&foe(0.9, &[]), None) - 0.4).abs() < 1e-5);
        assert_eq!(after_blow(&foe(0.9, &["cut_off"]), None, CUT), After::Same);
        assert_eq!(after_blow(&foe(0.9, &["boss:briarlord"]), None, CUT), After::Same);
        assert_eq!(after_blow(&foe(1.0, &[]), None, CUT), After::Same, "its turn is already here");
    }

    #[test]
    fn a_knock_adds_to_it_and_bounces_off_a_guard() {
        assert!((back(&foe(0.6, &[]), Some(0.35)) - 0.25).abs() < 1e-5);
        assert!((back(&foe(0.95, &[]), Some(0.1)) - 0.35).abs() < 1e-5);
        assert_eq!(after_blow(&foe(0.6, &["gauge_guard"]), Some(0.35), CUT), After::Same);
    }

    #[test]
    fn a_knock_stops_a_wind_up_unless_the_last_one_was_stopped() {
        assert_eq!(after_blow(&foe(0.0, &["winding:20"]), Some(0.1), CUT), After::Stopped);
        assert_eq!(after_blow(&foe(0.0, &["winding:20"]), None, CUT), After::Same);
        assert_eq!(after_blow(&foe(0.0, &["winding:0", "gauge_guard"]), Some(1.0), CUT), After::Same);
        assert_eq!(after_blow(&foe(0.0, &["winding:75", "tell:plates:1:4"]), None, CUT), After::Stopped);
        assert_eq!(after_blow(&foe(0.0, &["winding:50", "tell:plates:2:4"]), None, CUT), After::Same);
    }
}

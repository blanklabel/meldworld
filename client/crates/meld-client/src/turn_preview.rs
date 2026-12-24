//! What the turn bar says about the next few seconds: who is winding up what and at whom,
//! the stretch just before GO where a blow sends a creature back, and where the blow being
//! aimed would leave its target.

use bevy::prelude::*;
use meld_client::glass;
use meld_client::net::CombatantView;

use crate::turn_order::{icon_x, lane_of, lane_set, Lane, TurnBarView, TurnFace, ICON, ICON_INSET, TRACK_W};
use crate::{BattleData, BattleMenu, MenuLevel, PartyRoster, QueuedKind};

const DANGER: Color = Color::srgb(1.0, 0.42, 0.30);
const STEADY: Color = Color::srgb(0.66, 0.70, 0.78);
const PLATE_W: f32 = 250.0;
const PLATE_H: f32 = 26.0;
const PLATES: usize = 4;

/// A creature's blow in the air.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct WindupView {
    pub(crate) who: String,
    pub(crate) name: String,
    pub(crate) target: Option<String>,
    pub(crate) left: f32,
    pub(crate) total: f32,
}

/// How far its damage has brought it to breaking, 0..1, if it is winding up.
pub(crate) fn broken(c: &CombatantView) -> Option<f32> {
    let pct = c.statuses.iter().find_map(|s| s.strip_prefix("winding:"))?;
    Some(pct.parse::<f32>().unwrap_or(0.0) / 100.0)
}

/// It was stopped or knocked too lately to be stopped again.
fn steady(c: &CombatantView) -> bool {
    c.statuses.iter().any(|s| s == "gauge_guard")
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
        return if knock.is_some() { After::Stopped } else { After::Same };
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

#[derive(Component)]
pub(crate) struct Zone(Lane);
#[derive(Component)]
pub(crate) struct Ghost;
#[derive(Component)]
pub(crate) struct GhostFace;
#[derive(Component)]
pub(crate) struct GhostLine;
#[derive(Component)]
pub(crate) struct GhostWord;
#[derive(Component)]
pub(crate) struct Plate(usize);
#[derive(Component)]
pub(crate) struct PlateWords(usize);
#[derive(Component)]
pub(crate) struct PlateFace(usize);
#[derive(Component)]
pub(crate) struct PlateFuse(usize);
#[derive(Component)]
pub(crate) struct PlateCracks(usize);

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
pub(crate) fn spawn_zone(lane: &mut ChildSpawnerCommands) {
    for rail in [Lane::Foe, Lane::Fast] {
        lane.spawn((
            Zone(rail),
            hidden(Node {
                border: UiRect::left(Val::Px(2.0)),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..at(0.0, 0.0, 0.0, 0.0)
            }),
            BackgroundColor(DANGER.with_alpha(0.10)),
            BorderColor::all(DANGER.with_alpha(0.55)),
        ));
    }
}

/// Over everything on the track, and hanging under the panel.
pub(crate) fn spawn_preview(lane: &mut ChildSpawnerCommands, track_h: f32) {
    lane.spawn((GhostLine, hidden(Node { border_radius: BorderRadius::all(Val::Px(2.0)), ..at(0.0, 0.0, 0.0, 4.0) }), BackgroundColor(glass::TITLE.with_alpha(0.9))));
    lane.spawn((
        Ghost,
        hidden(Node {
            overflow: Overflow::clip(),
            border: UiRect::all(Val::Px(2.0)),
            border_radius: BorderRadius::all(Val::Px(6.0)),
            ..at(0.0, 0.0, ICON, ICON)
        }),
        BorderColor::all(glass::TITLE),
        BackgroundColor(Color::BLACK.with_alpha(0.35)),
    ))
    .with_children(|g| {
        g.spawn((GhostFace, ImageNode { color: Color::WHITE.with_alpha(0.7), ..default() }, zoomed(ICON, 2.0)));
    });
    lane.spawn((
        GhostWord,
        hidden(Node { position_type: PositionType::Absolute, ..default() }),
        Text::new(""),
        TextFont { font_size: FontSize::Px(14.0), ..default() },
        TextColor(glass::TITLE),
        TextShadow { offset: Vec2::splat(1.0), color: Color::BLACK },
    ));
    for i in 0..PLATES {
        lane.spawn((
            Plate(i),
            hidden(Node {
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(5.0)),
                overflow: Overflow::clip(),
                ..at(TRACK_W - PLATE_W, track_h + 12.0 + i as f32 * (PLATE_H + 3.0), PLATE_W, PLATE_H)
            }),
            BackgroundColor(Color::srgba(0.10, 0.03, 0.03, 0.88)),
            BorderColor::all(DANGER),
        ))
        .with_children(|p| {
            p.spawn((PlateCracks(i), at(0.0, 0.0, 0.0, PLATE_H), BackgroundColor(glass::TITLE.with_alpha(0.30))));
            p.spawn((PlateFuse(i), at(0.0, PLATE_H - 5.0, PLATE_W, 3.0), BackgroundColor(DANGER)));
            p.spawn((
                PlateWords(i),
                Node { position_type: PositionType::Absolute, left: Val::Px(8.0), top: Val::Px(2.0), ..default() },
                Text::new(""),
                TextFont { font_size: FontSize::Px(14.0), ..default() },
                TextColor(Color::WHITE),
            ));
            p.spawn(Node { overflow: Overflow::clip(), ..at(PLATE_W - PLATE_H - 2.0, -1.0, PLATE_H, PLATE_H - 4.0) })
                .with_children(|f| {
                    f.spawn((PlateFace(i), ImageNode::default(), zoomed(PLATE_H, 0.0)));
                });
        });
    }
}

pub(crate) fn tick_windups(time: Res<Time>, mut battle: ResMut<BattleData>) {
    if battle.windups.is_empty() {
        return;
    }
    let dt = if crate::flags::battle_mockup_flag() { 0.0 } else { time.delta_secs() };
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

fn say(text: &mut Mut<Text>, words: &str) {
    if text.0 != words {
        text.0 = words.to_string();
    }
}

type Only<T> = (With<T>, Without<GhostFace>);

pub(crate) fn drive_preview(
    battle: Res<BattleData>,
    menu: Res<BattleMenu>,
    roster: Res<PartyRoster>,
    view: Res<TurnBarView>,
    faces: Query<(&TurnFace, &ImageNode), Without<GhostFace>>,
    mut nodes: ParamSet<(
        Query<(&Zone, &mut Node, &mut BackgroundColor), Without<GhostFace>>,
        Query<&mut Node, Only<Ghost>>,
        Query<&mut Node, Only<GhostLine>>,
        Query<(&mut Node, &mut Text), Only<GhostWord>>,
    )>,
    mut ghost_face: Query<&mut ImageNode, With<GhostFace>>,
) {
    let set = lane_set(&battle);
    let (from, _) = roster.cut_off;
    let foes: Vec<&CombatantView> = battle.combatants.iter().filter(|c| !c.is_player && c.hp > 0).collect();
    for (zone, mut node, mut bg) in &mut nodes.p0() {
        let here: Vec<_> = foes.iter().filter(|c| lane_of(c, false) == zone.0).collect();
        let live = here.iter().any(|c| {
            gives_ground(c) && (from..1.0).contains(&(c.gauge as f32))
        });
        show(&mut node, from > 0.0 && (zone.0 == Lane::Foe || !here.is_empty()));
        let left = icon_x(from) + ICON * 0.5;
        px(&mut node.left, left);
        px(&mut node.top, set.top(zone.0));
        px(&mut node.width, TRACK_W - left);
        px(&mut node.height, ICON + ICON_INSET * 2.0);
        let a = if live { 0.30 } else { 0.10 };
        if bg.0.alpha() != a {
            bg.0 = DANGER.with_alpha(a);
        }
    }
    let aim = aimed(&battle, &menu, &roster).and_then(|(c, after)| match after {
        After::Same => None,
        After::Back(g) => Some((c, g, format!("back {:.0}%", (c.gauge as f32 - g) * 100.0))),
        After::Stopped => Some((c, 0.0, "stops it".to_string())),
    });
    let on = aim.is_some();
    let (mut x, mut y, mut now) = (0.0, 0.0, 0.0);
    if let Some((c, g, _)) = &aim {
        (x, y) = (icon_x(*g), set.top(lane_of(c, false)) + ICON_INSET);
        now = view.drawn.get(&c.id).copied().unwrap_or_else(|| icon_x(c.gauge as f32));
        if let (Some((_, img)), Ok(mut mine)) = (faces.iter().find(|(f, _)| f.id == c.id), ghost_face.single_mut()) {
            if mine.image != img.image {
                mine.image = img.image.clone();
            }
        }
    }
    for mut node in &mut nodes.p1() {
        show(&mut node, on);
        px(&mut node.left, x);
        px(&mut node.top, y);
    }
    for mut node in &mut nodes.p2() {
        show(&mut node, on && now > x + ICON);
        px(&mut node.left, x + ICON);
        px(&mut node.width, (now - x - ICON).max(0.0));
        px(&mut node.top, y + ICON * 0.5 - 2.0);
    }
    for (mut node, mut text) in &mut nodes.p3() {
        show(&mut node, on);
        px(&mut node.left, x + ICON + 6.0);
        px(&mut node.top, y - 4.0);
        if let Some((_, _, words)) = &aim {
            say(&mut text, words);
        }
    }
}

pub(crate) fn drive_plates(
    battle: Res<BattleData>,
    mut nodes: ParamSet<(
        Query<(&Plate, &mut Node, &mut BorderColor)>,
        Query<(&PlateFuse, &mut Node, &mut BackgroundColor)>,
        Query<(&PlateCracks, &mut Node)>,
    )>,
    mut words: Query<(&PlateWords, &mut Text)>,
    faces: Query<(&TurnFace, &ImageNode), Without<PlateFace>>,
    mut aimed_at: Query<(&PlateFace, &mut Node, &mut ImageNode), (Without<Plate>, Without<PlateFuse>, Without<PlateCracks>)>,
) {
    let rows = plates(&battle);
    let hue = |i: usize| rows.get(i).map_or(DANGER, |r| if r.steady { STEADY } else { DANGER });
    for (p, mut node, mut edge) in &mut nodes.p0() {
        show(&mut node, p.0 < rows.len());
        if edge.top != hue(p.0) {
            *edge = BorderColor::all(hue(p.0));
        }
    }
    for (p, mut node, mut bg) in &mut nodes.p1() {
        px(&mut node.width, rows.get(p.0).map_or(0.0, |r| r.fuse * PLATE_W));
        if bg.0 != hue(p.0) {
            bg.0 = hue(p.0);
        }
    }
    for (p, mut node) in &mut nodes.p2() {
        px(&mut node.width, rows.get(p.0).map_or(0.0, |r| r.broken * PLATE_W));
    }
    for (p, mut node, mut img) in &mut aimed_at {
        let target = rows.get(p.0).and_then(|r| r.target.as_deref());
        let face = target.and_then(|t| faces.iter().find(|(f, _)| f.id == t));
        show(&mut node, face.is_some());
        if let Some((_, face)) = face.filter(|(_, face)| face.image != img.image) {
            img.image = face.image.clone();
        }
    }
    for (p, mut text) in &mut words {
        if let Some(r) = rows.get(p.0) {
            say(&mut text, &r.words);
        }
    }
}

struct Row {
    words: String,
    target: Option<String>,
    fuse: f32,
    broken: f32,
    steady: bool,
}

fn plates(battle: &BattleData) -> Vec<Row> {
    let mut up: Vec<&WindupView> = battle.windups.iter().collect();
    up.sort_by(|a, b| a.left.total_cmp(&b.left));
    up.truncate(PLATES);
    up.iter()
        .filter_map(|w| {
            let c = battle.view(&w.who)?;
            let name = w.name.trim_end_matches('!').to_uppercase();
            let at = w.target.as_deref().map(|t| format!(" on {}", battle.hero_label(t)));
            Some(Row {
                words: format!("{name}{}", at.unwrap_or_default()),
                target: w.target.clone(),
                fuse: (w.left / w.total.max(0.1)).clamp(0.0, 1.0),
                broken: broken(c).unwrap_or(0.0),
                steady: steady(c),
            })
        })
        .collect()
}

/// How far below the panel the plates hang.
pub(crate) fn plates_height(battle: &BattleData) -> f32 {
    battle.windups.len().min(PLATES) as f32 * (PLATE_H + 3.0)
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
    }

    #[test]
    fn a_plate_names_the_move_and_who_it_is_for() {
        let charge =
            WindupView { who: "m".into(), name: "Thorn Charge!".into(), target: None, left: 1.5, total: 3.0 };
        let battle = BattleData {
            combatants: vec![foe(0.0, &["winding:50"])],
            windups: vec![charge],
            ..default()
        };
        let row = &plates(&battle)[0];
        assert_eq!((row.words.as_str(), row.fuse, row.broken, row.steady), ("THORN CHARGE", 0.5, 0.5, false));
    }
}

//! A floor's goal comes down from the top of the screen in a way of its own, then goes to its
//! place under the map (DG-64).

use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::ui_render::ui_material::{MaterialNode, UiMaterial};

use super::*;
use crate::floor_fall::Unrest;
use crate::goal_hud::GoalClock;
use crate::sfx::{Cue, Sfx};
use meld_proto::realtime::world::FloorGoal;

/// Numbers are the shader's `KIND_*`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Clock = 0,
    Gate = 1,
    Claws = 2,
    Blades = 3,
    Light = 4,
}

use Kind::*;

/// Seconds from the drop: when it leaves for its place under the map, and when it is there.
const LEAVES: f32 = 3.0;
const LANDS: f32 = 4.0;

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
pub(crate) struct GoalEmblem {
    /// See `goal_emblem.wesl`.
    #[uniform(0)]
    pub(crate) params: Vec4,
    #[uniform(0)]
    pub(crate) tint: Vec4,
}

impl UiMaterial for GoalEmblem {
    fn fragment_shader() -> ShaderRef {
        "shaders/goal_emblem.wesl".into()
    }
}

/// How this floor's goal comes down. A floor that asks several things comes down as the one
/// that will kill a party soonest.
pub(crate) fn kind_of(g: &FloorGoal) -> Option<Kind> {
    if g.shop {
        None
    } else if g.time_limit_ms.is_some() {
        Some(Clock)
    } else if g.survive_ms.is_some() {
        Some(Gate)
    } else if g.boss_beaten.is_some() {
        Some(Claws)
    } else if g.elites_left.is_some() {
        Some(Blades)
    } else {
        g.reach_level.map(|_| Light)
    }
}

fn words(kind: Kind, g: &FloorGoal) -> String {
    match kind {
        Clock => "ESCAPE BEFORE IT FALLS".into(),
        Gate => "HOLD OUT".into(),
        Claws => "BEAT THE BOSS".into(),
        Blades => "HUNT THE ELITES".into(),
        Light => format!("REACH LEVEL {}", g.reach_level.unwrap_or_default()),
    }
}

fn rgb(kind: Kind) -> Vec3 {
    match kind {
        Clock => Vec3::new(0.42, 0.90, 1.0),
        Gate => Vec3::new(0.78, 0.80, 0.86),
        Claws => Vec3::new(1.0, 0.20, 0.12),
        Blades => Vec3::new(0.86, 0.88, 0.95),
        Light => Vec3::new(1.0, 0.82, 0.36),
    }
}

/// What it sounds like, and how long after it starts down.
fn sounds(kind: Kind) -> &'static [(Cue, f32)] {
    match kind {
        Clock => &[(Cue::ClockToll, 0.0), (Cue::ClockToll, 1.7)],
        Gate => &[(Cue::JawsStrain, 0.0), (Cue::PlatesLock, 0.38)],
        Claws => &[(Cue::ShadeTear, 0.05), (Cue::JawsSnap, 0.2)],
        Blades => &[(Cue::HitSlash, 0.2), (Cue::PlatesClang, 0.48)],
        Light => &[(Cue::Raised, 0.1)],
    }
}

/// How big it stands under the map.
pub(crate) fn slot(kind: Kind) -> f32 {
    if kind == Clock { 112.0 } else { 54.0 }
}

#[derive(Resource, Default)]
pub(crate) struct Entrance {
    /// The drawn floor it was for, so going down a stair within one does not say it again.
    place: Option<(u32, bool)>,
    pub(crate) kind: Option<Kind>,
    words: String,
    age: f32,
}

impl Entrance {
    /// Whether it has got to its place, and the panel may say the rest.
    pub(crate) fn landed(&self) -> bool {
        self.kind.is_none() || self.age >= LANDS
    }
}

/// Begins one for each floor a party comes to, once nothing covers the screen.
pub(crate) fn announce(
    time: Res<Time>,
    dungeon: Res<world_render::DungeonSceneRes>,
    overlay: Res<Overlay>,
    state: Res<State<Screen>>,
    mut entrance: ResMut<Entrance>,
    mut sfx: ResMut<Sfx>,
) {
    let Some(g) = dungeon.goal.as_ref().filter(|_| dungeon.active) else {
        if entrance.place.is_some() {
            *entrance = default();
        }
        return;
    };
    // A shop has the number of the floor above it.
    let place = (if g.number > 0 { g.number } else { g.floor + 1 }, g.shop);
    if entrance.place != Some(place) {
        let kind = kind_of(g);
        *entrance = Entrance { place: Some(place), kind, words: kind.map_or_else(String::new, |k| words(k, g)), age: 0.0 };
        for (cue, after) in kind.map_or(&[][..], sounds) {
            sfx.play_in(*cue, *after);
        }
        return;
    }
    if let Some(held) = crate::flags::goal_age_flag() {
        entrance.age = held;
    } else if *state.get() == Screen::Battle || overlay.kind.is_none() || entrance.landed() {
        entrance.age += time.delta_secs().min(0.1);
        // A fight met on the way in does not wait for the show.
        if *state.get() == Screen::Battle {
            entrance.age = entrance.age.max(LANDS);
        }
    }
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// 0 above the screen, 1 in place, past 1 where it lands hard and settles back.
fn dropped(t: f32, secs: f32, bounce: f32) -> f32 {
    let u = (t / secs).clamp(0.0, 1.0);
    let after = (t - secs).max(0.0);
    u * u + bounce * (after * 13.0).sin() * (-after * 6.0).exp()
}

/// Where the emblem is at `age`: its middle and size in pixels, and its turn.
fn stands(kind: Kind, age: f32, screen: Vec2, home: Vec2) -> (Vec2, f32, f32) {
    let big = screen.y * if kind == Clock { 0.54 } else { 0.36 };
    let stage = Vec2::new(screen.x * 0.5, screen.y * 0.33);
    let fall = match kind {
        Clock => dropped(age, 0.75, 0.035),
        Gate => dropped(age, 0.40, 0.06),
        Light => smooth(age / 1.1),
        Claws | Blades => 1.0,
    };
    let above = Vec2::new(stage.x, -big * 0.6);
    let there = above.lerp(stage, fall);
    let go = smooth((age - LEAVES) / (LANDS - LEAVES));
    let sag = if kind == Clock { screen.y * 0.22 } else { screen.y * 0.05 };
    let at = there.lerp(home, go) + Vec2::Y * sag * (go * std::f32::consts::PI).sin();
    let size = big + (slot(kind) - big) * go;
    let turn = match kind {
        Clock => {
            let rock = 0.20 * (age * 3.4).cos() * (-(age - 0.75).max(0.0) * 0.9).exp() * smooth(age / 0.5) * (1.0 - go);
            let carried = -0.55 * (go * std::f32::consts::PI).sin();
            let settling = (age - LANDS).max(0.0);
            rock + carried + if age > LANDS { 0.16 * (settling * 5.0).sin() * (-settling * 1.6).exp() } else { 0.0 }
        }
        _ => 0.0,
    };
    (at, size, turn)
}

struct Pose {
    off: Vec2,
    scale: f32,
    turn: f32,
    alpha: f32,
}

/// How letter `i` of `n` stands at `age`, in letter heights off its place in the line.
fn letter(kind: Kind, i: usize, n: usize, age: f32) -> Pose {
    let k = i as f32;
    let side = if n > 1 { k / (n - 1) as f32 * 2.0 - 1.0 } else { 0.0 };
    let odd = if i.is_multiple_of(2) { 1.0 } else { -1.0 };
    let mut p = Pose { off: Vec2::ZERO, scale: 1.0, turn: 0.0, alpha: 1.0 };
    match kind {
        Clock => {
            let t = age - 0.45 - 0.045 * k;
            p.off.y = -9.0 * (1.0 - dropped(t, 0.45, 0.05));
            p.turn = 0.34 * (t * 4.0).sin() * (-t.max(0.0) * 1.1).exp();
        }
        Gate => {
            let t = age - 0.02;
            p.off.y = -9.0 * (1.0 - dropped(t, 0.40, 0.09));
            p.off.x = 0.10 * odd * (t * 55.0).sin() * (-(t - 0.4).max(0.0) * 9.0).exp() * smooth((t - 0.35) * 20.0);
        }
        Claws => {
            let t = smooth((age - 0.18 - 0.012 * k) / 0.14);
            p.off = Vec2::new(-5.0 * (1.0 - t), odd * (3.0 * (1.0 - t) + 0.10));
            p.turn = 0.09 * odd;
            p.alpha = t;
        }
        Blades => {
            let t = age - 0.25 - 0.055 * k;
            p.off.y = -9.0 * (1.0 - dropped(t, 0.16, 0.03));
            p.turn = 0.10 * odd * (-(t - 0.16).max(0.0) * 5.0).exp() * smooth(t / 0.16);
        }
        Light => {
            let t = smooth((age - 0.30 - 0.05 * k) / 0.9);
            p.off.y = -2.6 * (1.0 - t) + 0.05 * (age * 2.0 + k * 0.7).sin();
            p.scale = 0.8 + 0.2 * t;
            p.alpha = t;
        }
    }
    let go = smooth((age - LEAVES + 0.15) / (LANDS - LEAVES - 0.15));
    p.off.x -= side * n as f32 * 0.31 * go;
    p.scale *= 1.0 - 0.8 * go;
    p.alpha *= 1.0 - smooth((go - 0.35) / 0.6);
    p
}

/// For which floor, and whether it is up beside a fight.
#[derive(Component)]
pub(crate) struct GoalPage((u32, bool), bool);

#[derive(Component)]
pub(crate) struct GoalWords;

/// In a fight there is no panel to tell the time.
#[derive(Component)]
pub(crate) struct GoalDigits;

#[derive(Component)]
pub(crate) struct GoalLetter(usize);

#[derive(Component)]
pub(crate) struct EmblemNode;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn act_out(
    mut commands: Commands,
    entrance: Res<Entrance>,
    (clock, unrest): (Res<GoalClock>, Res<Unrest>),
    dungeon: Res<world_render::DungeonSceneRes>,
    perks: Res<PerksRes>,
    (battle, report, levels): (Res<BattleData>, Res<LootReport>, Res<LevelUpQueue>),
    overlay: Res<Overlay>,
    state: Res<State<Screen>>,
    time: Res<Time>,
    windows: Query<&Window>,
    mut emblems: ResMut<Assets<GoalEmblem>>,
    pages: Query<(Entity, &GoalPage)>,
    spoken: Query<Entity, With<GoalWords>>,
    mut digits: Query<(&mut Text, &mut TextColor, &mut Node), (With<GoalDigits>, Without<GoalLetter>, Without<EmblemNode>)>,
    mut letters: Query<(&GoalLetter, &mut UiTransform, &mut TextColor, &mut TextShadow), Without<EmblemNode>>,
    mut emblem: Query<(&MaterialNode<GoalEmblem>, &mut Node, &mut UiTransform), With<EmblemNode>>,
) {
    let fighting = *state.get() == Screen::Battle;
    let goal = dungeon.goal.as_ref().filter(|_| dungeon.active);
    let shown = entrance.kind.zip(entrance.place).zip(goal).filter(|((k, _), _)| {
        overlay.kind.is_none()
            && dungeon.shop.is_none()
            && if fighting { matches!(k, Clock | Gate) && !battle::results_showing(&report, &levels) } else { *state.get() == Screen::Overworld }
    });
    let Some(((kind, place), goal)) = shown else {
        for (e, _) in &pages {
            commands.entity(e).despawn();
        }
        return;
    };
    let screen = windows.iter().next().map_or(Vec2::new(1280.0, 720.0), |w| Vec2::new(w.width(), w.height()));
    let top = if fighting { crate::turn_order::bar_bottom(&battle) + 8.0 } else { crate::goal_hud::floor_goal_top(&perks, &dungeon) };
    let n = entrance.words.chars().count();
    let px = (screen.y * 0.115).min(screen.x * 0.86 / (n as f32 * 0.62));
    if pages.iter().next().is_none_or(|(_, p)| (p.0, p.1) != (place, fighting)) {
        for (e, _) in &pages {
            commands.entity(e).despawn();
        }
        commands
            .spawn((
                GoalPage(place, fighting),
                Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
                GlobalZIndex(3),
                Pickable::IGNORE,
            ))
            .with_children(|page| {
                page.spawn((
                    EmblemNode,
                    MaterialNode(emblems.add(GoalEmblem::default())),
                    Node { position_type: PositionType::Absolute, ..default() },
                    UiTransform::IDENTITY,
                    Pickable::IGNORE,
                ));
                if fighting {
                    page.spawn((
                        GoalDigits,
                        glass::text("", 26.0, glass::TEXT),
                        TextShadow { offset: Vec2::splat(2.0), color: Color::BLACK },
                        Node {
                            position_type: PositionType::Absolute,
                            top: Val::Px(top + slot(kind) + 8.0),
                            right: Val::Px(20.0),
                            width: Val::Px(slot(Clock)),
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                        TextLayout::justify(Justify::Center),
                    ));
                }
                if entrance.landed() {
                    return;
                }
                page.spawn((
                    GoalWords,
                    Node {
                        position_type: PositionType::Absolute,
                        top: Val::Percent(if kind == Clock { 62.0 } else { 53.0 }),
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|line| {
                    for (i, ch) in entrance.words.chars().enumerate() {
                        line.spawn((
                            GoalLetter(i),
                            Text::new(if ch == ' ' { '\u{a0}' } else { ch }.to_string()),
                            TextFont { font_size: FontSize::Px(px), ..default() },
                            TextColor(Color::NONE),
                            TextShadow { offset: Vec2::splat(px * 0.055), color: Color::NONE },
                            UiTransform::IDENTITY,
                            Pickable::IGNORE,
                        ));
                    }
                });
            });
        return;
    }
    if entrance.landed() {
        for e in &spoken {
            commands.entity(e).despawn();
        }
    }
    if let Some((left, late)) = clock.reads(time.elapsed_secs_f64()) {
        let under = Val::Px(top + slot(kind) + 8.0);
        for (mut text, mut color, mut node) in &mut digits {
            if node.top != under {
                node.top = under;
            }
            if text.0 != left {
                text.0.clone_from(&left);
                color.0 = if late { crate::goal_hud::CLOCK_LATE } else { glass::TEXT };
            }
        }
    }
    let c = rgb(kind);
    let face = Vec3::splat(0.35) + 0.65 * c;
    for (at, mut tf, mut color, mut shadow) in &mut letters {
        let p = letter(kind, at.0, n, entrance.age);
        let alpha = p.alpha.clamp(0.0, 1.0);
        tf.translation = Val2::px(p.off.x * px, p.off.y * px);
        tf.scale = Vec2::splat(p.scale.max(0.0));
        tf.rotation = Rot2::radians(p.turn);
        color.0 = Color::srgba(face.x, face.y, face.z, alpha);
        shadow.color = Color::srgba(0.01, 0.01, 0.03, alpha * 0.9);
    }
    let Ok((mat, mut node, mut tf)) = emblem.single_mut() else { return };
    let home = Vec2::new(screen.x - 14.0 - 6.0 - slot(kind) * 0.5, top + 6.0 + slot(kind) * 0.5);
    let (mut at, size, turn) = stands(kind, entrance.age, screen, home);
    let secs = time.elapsed_secs();
    at += Vec2::new((secs * 47.0).sin(), (secs * 61.0).cos()) * 2.5 * unrest.fall;
    let corner = at - Vec2::splat(size * 0.5);
    let place = (Val::Px(corner.x), Val::Px(corner.y), Val::Px(size));
    if (node.left, node.top, node.width) != place {
        (node.left, node.top, node.width) = place;
        node.height = place.2;
    }
    let turn = Rot2::radians(turn);
    if tf.rotation != turn {
        tf.rotation = turn;
    }
    let left = goal.time_limit_ms.filter(|all| *all > 0).map_or(1.0, |all| {
        clock.left_ms(time.elapsed_secs_f64()).map_or(1.0, |ms| ms as f32 / all as f32)
    });
    let age = if matches!(kind, Clock | Light) { entrance.age } else { entrance.age.min(LANDS) };
    let want = GoalEmblem {
        params: Vec4::new(age, kind as u8 as f32, left.clamp(0.0, 1.0), unrest.fall.max(unrest.shake * 0.3)),
        tint: c.extend(1.0),
    };
    if emblems.get(&mat.0).is_some_and(|m| (m.params, m.tint) != (want.params, want.tint)) {
        if let Some(mut m) = emblems.get_mut(&mat.0) {
            *m = want;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Kind; 5] = [Clock, Gate, Claws, Blades, Light];
    const SCREEN: Vec2 = Vec2::new(1440.0, 900.0);

    #[test]
    fn every_goal_has_an_entrance_of_its_own_and_a_shop_has_none() {
        let asks = [
            FloorGoal { time_limit_ms: Some(1), ..default() },
            FloorGoal { survive_ms: Some(1), ..default() },
            FloorGoal { boss_beaten: Some(false), ..default() },
            FloorGoal { elites_left: Some(3), ..default() },
            FloorGoal { reach_level: Some(6), ..default() },
        ];
        assert_eq!(asks.each_ref().map(|g| kind_of(g).unwrap()), ALL);
        let said: HashSet<String> = asks.iter().zip(ALL).map(|(g, k)| words(k, g)).collect();
        assert_eq!(said.len(), ALL.len());
        assert_eq!(kind_of(&FloorGoal { shop: true, ..default() }), None);
    }

    #[test]
    fn it_comes_from_above_stands_big_and_ends_in_its_place() {
        let home = Vec2::new(1360.0, 260.0);
        for kind in ALL {
            let (_, big, _) = stands(kind, 2.0, SCREEN, home);
            let (at, size, turn) = stands(kind, LANDS + 6.0, SCREEN, home);
            assert!(at.distance(home) < 0.5 && turn.abs() < 0.01, "{kind:?} stopped at {at}, turned {turn}");
            assert!((size - slot(kind)).abs() < 0.1 && big > 2.0 * size);
            for i in 0..14 {
                let (first, held, last) = (letter(kind, i, 14, 0.0), letter(kind, i, 14, 2.6), letter(kind, i, 14, LANDS));
                assert!(first.off.y < -2.0 || first.alpha == 0.0, "{kind:?} letter {i} did not drop in");
                assert!(held.off.length() < 0.35 && held.alpha > 0.95 && held.turn.abs() < 0.2, "{kind:?} letter {i} cannot be read");
                assert!(last.alpha < 0.01, "{kind:?} left a letter behind");
            }
        }
        assert!(stands(Clock, 0.0, SCREEN, home).0.y < 0.0);
    }

    #[test]
    fn the_shader_draws_the_kind_it_is_asked_for() {
        let src = include_str!("../assets/shaders/goal_emblem.wesl");
        for (name, kind) in [("CLOCK", Clock), ("GATE", Gate), ("CLAWS", Claws), ("BLADES", Blades), ("LIGHT", Light)] {
            assert!(src.contains(&format!("const KIND_{name}: f32 = {}.0;", kind as u8)), "{name}");
        }
    }
}

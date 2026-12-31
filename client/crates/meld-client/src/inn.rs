//! A night at a delve's inn (DG-161): the screen goes black, a lullaby plays, and everybody who
//! can still sleep does, in a row of beds. Any key wakes the party.

use bevy::prelude::*;

use crate::icons::Art;
use crate::sfx::{Cue, Sfx};
use crate::world_render::{DungeonSceneRes, WorldAssets};
use crate::{glass, PartyRoster};

const DUSK: f32 = 0.6;
const LIGHTS_UP: f32 = 0.4;
const NIGHT: f32 = 4.6;
/// Screen pixels to one of the picture's.
const TEXEL: f32 = 3.0;
const BED: Vec2 = Vec2::new(64.0 * TEXEL, 104.0 * TEXEL);
/// The square a hero's picture fills, in the same pixels.
const FIGURE: f32 = 96.0 * TEXEL;
/// How far down the blanket starts, and how far down the bed a hero's head is.
const FOLD: f32 = 52.0 * TEXEL;
const PILLOW: f32 = 5.0 * TEXEL;
const BREATH_SECS: f32 = 2.2;
/// How much of the dark stays on the beds.
const MOONLIT: f32 = 0.16;
const BLANKETS: [Color; 4] =
    [Color::srgb(0.78, 0.36, 0.34), Color::srgb(0.38, 0.52, 0.82), Color::srgb(0.42, 0.68, 0.44), Color::srgb(0.80, 0.62, 0.32)];

/// Where each class's eyes are in its picture, counted from the corner of the square a figure is
/// cut from: across, down, and how wide the shut lid is. A class whose face is hidden has none.
fn lids(class: &str) -> &'static [(u8, u8, u8)] {
    match class {
        "explorer" => &[(44, 15, 2), (49, 15, 3)],
        "hunter" => &[(53, 18, 2)],
        "iron_hull" => &[(45, 12, 1), (50, 12, 1)],
        "keeper" => &[(46, 20, 2), (52, 20, 2)],
        "psyker" => &[(43, 19, 3), (49, 19, 3)],
        "resonant" => &[(45, 19, 2), (51, 19, 2)],
        "shifter" => &[(47, 19, 2), (53, 19, 3)],
        "smithwright" => &[(44, 17, 2), (50, 17, 2)],
        _ => &[],
    }
}

#[derive(Component)]
pub(crate) struct NightRoot;
#[derive(Component)]
pub(crate) struct Dark;
#[derive(Component)]
pub(crate) struct Room;
#[derive(Component)]
pub(crate) struct Blanket(usize);
/// One of the z's over a bed: whose, and which of the three.
#[derive(Component)]
pub(crate) struct Snore(usize, usize);

/// How black the screen is behind the beds, how dark the beds are, and whether they are there.
fn light(t: f32) -> (f32, f32, bool) {
    let part = |from: f32, secs: f32| ((t - from) / secs).clamp(0.0, 1.0);
    let lights_out = NIGHT - DUSK - LIGHTS_UP;
    let black = part(0.0, DUSK).min(1.0 - part(NIGHT - DUSK, DUSK));
    let beds = part(DUSK, LIGHTS_UP).min(1.0 - part(lights_out, LIGHTS_UP));
    (black, 1.0 - beds * (1.0 - MOONLIT), (DUSK..NIGHT - DUSK).contains(&t))
}

fn waking(keys: &ButtonInput<KeyCode>, mouse: &ButtonInput<MouseButton>) -> bool {
    keys.get_just_pressed().next().is_some() || mouse.get_just_pressed().next().is_some()
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn a_night_at_the_inn(
    mut commands: Commands,
    time: Res<Time>,
    (keys, mouse): (Res<ButtonInput<KeyCode>>, Res<ButtonInput<MouseButton>>),
    (roster, worn): (Res<PartyRoster>, Res<crate::wardrobe::Wardrobe>),
    assets: Res<AssetServer>,
    wa: Option<Res<WorldAssets>>,
    mut scene: ResMut<DungeonSceneRes>,
    mut sfx: ResMut<Sfx>,
    mut night: Local<f32>,
    mut root: Query<(Entity, &mut BackgroundColor), (With<NightRoot>, Without<Dark>)>,
    mut dark: Query<&mut BackgroundColor, (With<Dark>, Without<NightRoot>)>,
    mut room: Query<&mut Visibility, With<Room>>,
    mut blankets: Query<(&Blanket, &mut Node), Without<Snore>>,
    mut snores: Query<(&Snore, &mut Node, &mut TextColor), Without<Blanket>>,
) {
    if scene.shop.as_ref().is_some_and(|s| s.slept) {
        if let Some(shop) = &mut scene.shop {
            shop.slept = false;
        }
        if scene.asleep {
            return;
        }
        scene.asleep = true;
        *night = 0.0;
        sfx.play(Cue::Lullaby);
        sfx.play_in(Cue::Snore, 1.1);
        sfx.play_in(Cue::Snore, 1.1 + BREATH_SECS);
        let heroes = roster.heroes.iter().enumerate().filter(|(_, h)| h.hp > 0);
        let abed: Vec<(String, Art)> = heroes.map(|(slot, h)| (h.class_key.clone(), worn.hero(&h.class_key, slot))).collect();
        make_the_beds(&mut commands, &abed, &assets, wa.as_deref());
        return;
    }
    if !scene.asleep {
        return;
    }
    let was = *night;
    *night += time.delta_secs();
    let lights_out = NIGHT - DUSK - LIGHTS_UP;
    if was > 0.0 && *night < lights_out && waking(&keys, &mouse) {
        *night = lights_out;
    }
    if *night >= NIGHT || !scene.active {
        scene.asleep = false;
        for (e, _) in &root {
            commands.entity(e).despawn();
        }
        return;
    }
    let t = *night;
    let (black, over_beds, there) = light(t);
    for (_, mut c) in &mut root {
        c.0 = Color::BLACK.with_alpha(black);
    }
    for mut c in &mut dark {
        c.0 = Color::BLACK.with_alpha(over_beds);
    }
    for mut v in &mut room {
        *v = if there { Visibility::Inherited } else { Visibility::Hidden };
    }
    for (Blanket(who), mut n) in &mut blankets {
        n.top = Val::Px(if breath(t, *who) > 0.5 { -TEXEL } else { 0.0 });
    }
    for (Snore(who, which), mut n, mut c) in &mut snores {
        let up = ((t / BREATH_SECS + *who as f32 * 0.31 + *which as f32 / 3.0) % 1.0).max(0.0);
        n.top = Val::Px(((24.0 - 54.0 * up) / TEXEL).round() * TEXEL);
        n.left = Val::Px(((BED.x * 0.64 + 40.0 * up) / TEXEL).round() * TEXEL);
        c.0 = glass::TEXT.with_alpha((up * std::f32::consts::PI).sin());
    }
}

/// Where a sleeper is in a breath, 0 out to 1 in. No two are together.
fn breath(t: f32, who: usize) -> f32 {
    0.5 - 0.5 * ((t / BREATH_SECS + who as f32 * 0.31) * std::f32::consts::TAU).cos()
}

fn make_the_beds(commands: &mut Commands, abed: &[(String, Art)], assets: &AssetServer, wa: Option<&WorldAssets>) {
    let whole = || Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() };
    let lying = || Node { position_type: PositionType::Absolute, width: Val::Px(BED.x), height: Val::Px(BED.y), ..default() };
    let row = Node { align_items: AlignItems::Center, justify_content: JustifyContent::Center, column_gap: Val::Px(36.0), ..whole() };
    commands.spawn((NightRoot, GlobalZIndex(1100), whole(), BackgroundColor(Color::BLACK.with_alpha(0.0)))).with_children(|root| {
        root.spawn((Room, row, Visibility::Hidden)).with_children(|room| {
            for (who, (class, figure)) in abed.iter().enumerate() {
                room.spawn(Node { width: Val::Px(BED.x), height: Val::Px(BED.y), flex_shrink: 0.0, ..default() }).with_children(|bed| {
                    bed.spawn((ImageNode::new(assets.load("ui/bed.png")), lying()));
                    let at = Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px((BED.x - FIGURE) * 0.5),
                        top: Val::Px(PILLOW),
                        width: Val::Px(FIGURE),
                        height: Val::Px(FOLD - PILLOW),
                        overflow: Overflow::clip(),
                        ..default()
                    };
                    bed.spawn(at).with_children(|b| {
                        figure.draw(b, wa, FIGURE);
                        for (x, y, wide) in lids(class) {
                            let px = |n: &u8| Val::Px(f32::from(*n) * TEXEL);
                            let lid = Node { position_type: PositionType::Absolute, left: px(x), top: px(y), width: px(wide), height: Val::Px(TEXEL), ..default() };
                            b.spawn((lid, BackgroundColor(Color::srgb(0.27, 0.13, 0.13))));
                        }
                    });
                    let wool = ImageNode { color: BLANKETS[who % BLANKETS.len()], ..ImageNode::new(assets.load("ui/blanket.png")) };
                    bed.spawn((Blanket(who), wool, lying()));
                    bed.spawn((ImageNode::new(assets.load("ui/footboard.png")), lying()));
                    for which in 0..3 {
                        let size = [18.0, 24.0, 30.0][which];
                        bed.spawn((
                            Snore(who, which),
                            glass::text("z", size, glass::TEXT.with_alpha(0.0)),
                            Node { position_type: PositionType::Absolute, ..default() },
                        ));
                    }
                });
            }
        });
        root.spawn((Dark, whole(), BackgroundColor(Color::BLACK)));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const _: () = assert!(NIGHT <= 5.0, "the owner said five seconds or less");

    #[test]
    fn it_goes_black_before_the_beds_are_seen_and_after_they_are_gone() {
        assert_eq!(light(0.0), (0.0, 1.0, false));
        let (black, over_beds, there) = light(NIGHT * 0.5);
        assert!(black == 1.0 && (over_beds - MOONLIT).abs() < 1e-3 && there);
        for i in 0..=100 {
            let (black, _, there) = light(NIGHT * i as f32 / 100.0);
            assert!(!there || black == 1.0, "the counter never shows round the beds: {i}");
        }
        assert!(light(NIGHT).0 < 0.01);
    }
}

//! Builds the pipelines of a delve and its fights at launch, behind the title screen (DG-40).
//!
//! On macOS Bevy builds a pipeline on the render thread, on the frame that first draws
//! something wearing it, and nothing wears a health ring or a hit's sparks before the first
//! fight. The descent screen cannot hide it: a delve is ready within a frame or two.

use std::collections::VecDeque;

use bevy::prelude::*;

use crate::world_render::{ground_focus, WorldAssets};
use crate::{battle_fx, battle_radial, battle_rings, boss_words, hd2d, portal_fx, ring_digits, turn_order};

/// Frames each piece is kept: its shader has to load, and a particle effect builds its
/// passes one after another.
const FRAMES: u32 = 60;
/// How far past the ground it stands, on the camera's own line of sight: drawn, and hidden
/// by the ground in front of it.
const BEYOND: f32 = 14.0;
/// How far over the pieces the lamp hangs, for them to fall inside its shadow map.
const LAMP_LIFT: f32 = 1.0;

#[derive(Component)]
pub(crate) struct Warming {
    left: u32,
    lift: f32,
}

type Piece = Box<dyn FnOnce(&mut EntityCommands, Vec3) + Send + Sync>;

/// Stood up one a frame, so a cold shader cache slows the title screen and does not stop it.
#[derive(Resource, Default)]
pub(crate) struct Waiting(VecDeque<Piece>);

fn worn<M: Material>(mesh: &Handle<Mesh>, mats: &mut Assets<M>, mat: M) -> Piece {
    let (mesh, mat) = (Mesh3d(mesh.clone()), MeshMaterial3d(mats.add(mat)));
    Box::new(move |e, at| {
        e.insert((mesh, mat, speck(at)));
    })
}

fn shown<M: UiMaterial>(mats: &mut Assets<M>, mat: M) -> Piece {
    let mat = MaterialNode(mats.add(mat));
    Box::new(move |e, _| {
        let (width, height) = (Val::Px(1.0), Val::Px(1.0));
        e.insert((mat, Node { position_type: PositionType::Absolute, width, height, ..default() }));
    })
}

fn speck(at: Vec3) -> Transform {
    Transform::from_translation(at).with_scale(Vec3::splat(0.001))
}

/// Every material a delve or its fights draw that the title screen and the town do not.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Wardrobe<'w> {
    standard: ResMut<'w, Assets<StandardMaterial>>,
    bursts: ResMut<'w, Assets<battle_fx::AbilityFx>>,
    washes: ResMut<'w, Assets<battle_fx::ScreenWash>>,
    rings: ResMut<'w, Assets<battle_rings::FeetRing>>,
    hoops: ResMut<'w, Assets<battle_rings::ResourceRing>>,
    wheels: ResMut<'w, Assets<battle_radial::CommandWheel>>,
    threats: ResMut<'w, Assets<crate::threats::ThreatMat>>,
    digits: ResMut<'w, Assets<ring_digits::RingDigitDecal>>,
    flames: ResMut<'w, Assets<turn_order::FireTrail>>,
    states: ResMut<'w, Assets<turn_order::StateFx>>,
    emblems: ResMut<'w, Assets<crate::goal_entrance::GoalEmblem>>,
    words: ResMut<'w, Assets<boss_words::WordsMaterial>>,
    rifts: ResMut<'w, Assets<portal_fx::RiftMat>>,
    auras: ResMut<'w, Assets<crate::elites::Aura>>,
    floors: ResMut<'w, Assets<crate::delve_floor::FloorMat>>,
    flows: ResMut<'w, Assets<crate::delve_floor::FlowMat>>,
    meshes: ResMut<'w, Assets<Mesh>>,
}

pub(crate) fn fill(
    mut waiting: ResMut<Waiting>,
    mut on: Wardrobe,
    wa: Res<WorldAssets>,
    atlas: Res<ring_digits::DigitAtlas>,
    weather: Res<crate::weather_fx::WeatherFx>,
    mut effects: ResMut<Assets<bevy_hanabi::EffectAsset>>,
) {
    let tex = &wa.wall_tex;
    let sheer = |depth_bias: f32| StandardMaterial {
        base_color_texture: Some(tex.clone()),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        depth_bias,
        cull_mode: None,
        ..default()
    };
    let sprite = hd2d::sprite_material(Color::WHITE, tex.clone());
    let chips = &on.meshes.add(crate::deaths::blank_mesh(1));
    let stone = StandardMaterial { base_color_texture: Some(tex.clone()), ..default() };
    let quad = &wa.sprite_quad;
    let card = &on.meshes.add(Rectangle::new(1.0, 1.0));
    let mote = StandardMaterial { unlit: true, ..default() };
    let grime = StandardMaterial {
        base_color_texture: Some(tex.clone()),
        emissive_texture: Some(tex.clone()),
        alpha_mode: AlphaMode::Mask(0.5),
        ..default()
    };
    let grime_flat = StandardMaterial { emissive_texture: None, cull_mode: None, ..grime.clone() };
    let digit = ring_digits::RingDigitDecal { glyph: tex.clone() };
    waiting.0.extend([
        worn(&wa.wall_mesh, &mut on.standard, stone),
        worn(chips, &mut on.standard, sprite.clone()),
        worn(chips, &mut on.standard, crate::deaths::hot_material(tex.clone())),
        worn(quad, &mut on.standard, sprite),
        worn(quad, &mut on.standard, sheer(0.0)),
        worn(quad, &mut on.standard, sheer(-1.0)),
        worn(&wa.shadow_mesh, &mut on.standard, hd2d::contact_shadow_material()),
        worn(&wa.target_gem_mesh, &mut on.standard, StandardMaterial::default()),
        worn(&wa.ring_liquid_mesh, &mut on.rings, default()),
        worn(&wa.ring_resource_mesh, &mut on.hoops, default()),
        worn(&atlas.quad, &mut on.digits, digit),
        worn(&wa.shadow_mesh, &mut on.wheels, default()),
        worn(card, &mut on.rifts, default()),
        worn(card, &mut on.threats, default()),
        worn(quad, &mut on.auras, default()),
        worn(card, &mut on.floors, crate::delve_floor::warm(tex)),
        worn(card, &mut on.flows, crate::delve_floor::flow_mat("")),
        worn(card, &mut on.standard, mote),
        worn(card, &mut on.standard, grime),
        worn(card, &mut on.standard, grime_flat),
        worn(quad, &mut on.bursts, default()),
        worn(quad, &mut on.washes, default()),
        shown(&mut on.flames, default()),
        shown(&mut on.states, default()),
        shown(&mut on.emblems, default()),
        worn(&on.meshes.add(boss_words::blank_mesh()), &mut on.words, boss_words::WordsMaterial::with(tex.clone())),
    ]);
    let all: Vec<_> = effects.ids().collect();
    for effect in all.into_iter().filter_map(|id| effects.get_strong_handle(id)) {
        let images = vec![weather.dot.clone()];
        waiting.0.push_back(Box::new(move |e, at| {
            let worn = bevy_hanabi::EffectMaterial { images };
            e.insert((bevy_hanabi::ParticleEffect::new(effect), worn, speck(at)));
        }));
    }
}

/// Stand the next piece up where it is drawn and not seen, and take down those that have
/// had their time. Leaving the title screen brings up all that are left.
pub(crate) fn run(
    mut commands: Commands,
    mut waiting: ResMut<Waiting>,
    state: Res<State<crate::Screen>>,
    cam: Query<&Transform, (With<Camera3d>, Without<Warming>)>,
    mut pieces: Query<(Entity, &mut Warming, Option<&mut Transform>)>,
    mut lit: Local<bool>,
) {
    let Ok(cam) = cam.single() else { return };
    let at = ground_focus(cam) + cam.forward() * BEYOND;
    if !std::mem::replace(&mut *lit, true) {
        // A lamp's shadows are drawn by pipelines of their own, and the party's is lit at night.
        commands.spawn((
            Warming { left: FRAMES * 2, lift: LAMP_LIFT },
            PointLight { intensity: 1.0, range: 4.0, shadow_maps_enabled: true, ..default() },
            Transform::from_translation(at),
        ));
    }
    let left = waiting.0.len();
    let now = if *state.get() == crate::Screen::Join { left.min(1) } else { left };
    for piece in waiting.0.drain(..now) {
        piece(&mut commands.spawn(Warming { left: FRAMES, lift: 0.0 }), at);
    }
    for (e, mut warming, tf) in &mut pieces {
        if warming.left == 0 {
            commands.entity(e).despawn();
            continue;
        }
        warming.left -= 1;
        if let Some(mut tf) = tf {
            tf.translation = at + Vec3::Y * warming.lift;
        }
    }
}

pub(crate) fn unfinished(waiting: Res<Waiting>, pieces: Query<(), With<Warming>>) -> bool {
    !waiting.0.is_empty() || !pieces.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_stood_up_at_launch_is_seen_or_stays() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .init_state::<crate::Screen>()
            .init_resource::<Waiting>()
            .add_systems(Update, run.run_if(unfinished));
        let cam = Transform::from_xyz(0.0, 9.0, 12.0).looking_at(Vec3::ZERO, Vec3::Y);
        app.world_mut().spawn((Camera3d::default(), cam));
        for _ in 0..3 {
            app.world_mut().resource_mut::<Waiting>().0.push_back(Box::new(|e, at| {
                e.insert(speck(at));
            }));
        }
        let mut pieces = app.world_mut().query_filtered::<&Transform, With<Warming>>();
        app.update();
        app.update();
        assert_eq!(app.world().resource::<Waiting>().0.len(), 1, "one a frame, on the title screen");
        app.update();
        for tf in pieces.iter(app.world()) {
            assert!(tf.translation.y < -1.0, "a piece stands above the ground: {tf:?}");
        }
        for _ in 0..FRAMES * 2 + 2 {
            app.update();
        }
        assert_eq!(pieces.iter(app.world()).count(), 0);
    }
}

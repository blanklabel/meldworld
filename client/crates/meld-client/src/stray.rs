//! The slime that goes home, off the battlefield (DG-87): the crack it slips through, and the one
//! that follows whoever beat what was at the bottom of it.

use std::collections::VecDeque;

use bevy::image::{ImageLoaderSettings, ImageSampler};
use bevy::prelude::*;
use meld_client::hd2d::{self, CharSprite, SPRITE_QUAD_HEIGHT};
use meld_proto::unlocks::COMPANION_SLIMELING;

use crate::world_render::{DungeonSceneRes, WorldAssets};
use crate::{CityPlayer, Session, UnlocksRes, WorldEntity};

const CRACK: Vec2 = Vec2::new(2.6, 2.6);

#[derive(Resource)]
pub(crate) struct CrackKit {
    mesh: Handle<Mesh>,
    mat: Handle<StandardMaterial>,
}

pub(crate) fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let load = |path: &str| {
        assets.load_builder().with_settings(|s: &mut ImageLoaderSettings| s.sampler = ImageSampler::nearest()).load(path.to_string())
    };
    commands.insert_resource(CrackKit {
        mesh: meshes.add(Plane3d::default().mesh().size(CRACK.x, CRACK.y)),
        mat: mats.add(StandardMaterial {
            base_color_texture: Some(load("fx/delve/crack.png")),
            emissive: LinearRgba::rgb(2.2, 2.2, 2.2),
            emissive_texture: Some(load("fx/delve/crack_glow.png")),
            alpha_mode: AlphaMode::Mask(0.5),
            perceptual_roughness: 0.9,
            reflectance: 0.1,
            ..default()
        }),
    });
}

pub(crate) fn spawn_crack(commands: &mut Commands, kit: &CrackKit, id: &str, at: Vec3) {
    commands.spawn((WorldEntity(id.to_string()), Transform::from_translation(at), Visibility::default())).with_children(|p| {
        p.spawn((
            Mesh3d(kit.mesh.clone()),
            MeshMaterial3d(kit.mat.clone()),
            Transform::from_xyz(0.0, 0.04, 0.0),
            bevy::light::NotShadowCaster,
        ));
        p.spawn((
            PointLight { color: Color::srgb(0.95, 0.80, 0.35), intensity: 14_000.0, range: 3.4, shadow_maps_enabled: false, ..default() },
            Transform::from_xyz(0.0, 0.35, 0.0),
        ));
    });
}

const SIZE: f32 = 0.62;
/// How far behind it keeps, and past which it is simply there: a stair, a town, a rescue.
const KEEPS: f32 = 1.5;
const LOST: f32 = 9.0;

#[derive(Component)]
pub(crate) struct Companion;

/// The point of `trail` (newest first) `back` behind its head.
fn behind(trail: &VecDeque<Vec3>, back: f32) -> Option<Vec3> {
    let mut left = back;
    let mut from = *trail.front()?;
    for &to in trail.iter().skip(1) {
        let span = from.distance(to);
        if span >= left && span > 0.0 {
            return Some(from.lerp(to, left / span));
        }
        left -= span;
        from = to;
    }
    Some(from)
}

/// Only its owner sees it, as with a menu's look.
#[allow(clippy::too_many_arguments)]
pub(crate) fn follow_me(
    mut commands: Commands,
    time: Res<Time>,
    unlocks: Res<UnlocksRes>,
    session: Res<Session>,
    dungeon: Res<DungeonSceneRes>,
    wa: Option<Res<WorldAssets>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    leads: Query<(&Transform, Option<&WorldEntity>, Has<CityPlayer>), (With<CharSprite>, Without<Companion>)>,
    mut it: Query<(Entity, &mut Transform), With<Companion>>,
    party: Query<(), With<crate::PartyFollower>>,
    mut trail: Local<VecDeque<Vec3>>,
) {
    let mine = unlocks.owned.iter().any(|u| u == COMPANION_SLIMELING);
    let lead = leads.iter().find(|(_, we, town)| *town || we.is_some_and(|we| we.0 == session.player_id)).map(|l| l.0.translation);
    let (Some(lead), Some(wa), true) = (lead, wa, mine) else {
        for (e, _) in &it {
            commands.entity(e).despawn();
        }
        if !trail.is_empty() {
            trail.clear();
        }
        return;
    };
    if trail.front().is_none_or(|p| p.distance(lead) > LOST) {
        trail.clear();
        trail.push_front(lead);
    } else if trail.front().is_some_and(|p| p.distance(lead) > 0.08) {
        trail.push_front(lead);
        trail.truncate(160);
    }
    // At the tail of the file in a passage, and clear of the party's V in the open.
    let heroes = party.iter().count() as f32;
    let back = KEEPS + heroes * if dungeon.active && dungeon.delve { 0.75 } else { 0.9 };
    let goal = behind(&trail, back).unwrap_or(lead);
    let Ok((_, mut tf)) = it.single_mut() else {
        let Some(frames) = wa.creature_frames("slimeling", crate::world_render::Rank::Alone, None) else { return };
        let mat = mats.add(hd2d::sprite_material(Color::WHITE, frames.idle[0].clone()));
        let h = SPRITE_QUAD_HEIGHT * SIZE;
        commands
            .spawn((Companion, Transform::from_translation(goal), Visibility::default(), CharSprite::new(frames, mat.clone(), goal)))
            .with_children(|p| {
                p.spawn((
                    Mesh3d(wa.sprite_quad.clone()),
                    MeshMaterial3d(mat),
                    Transform::from_xyz(0.0, hd2d::grounded_sprite_y(SIZE), 0.0).with_scale(Vec3::splat(SIZE)),
                    hd2d::Billboard,
                    crate::PlayerGlowSprite,
                ));
                p.spawn((
                    Mesh3d(wa.shadow_mesh.clone()),
                    MeshMaterial3d(wa.shadow_mat.clone()),
                    hd2d::ContactShadow,
                    Transform::from_xyz(0.0, 0.02, 0.0)
                        .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))
                        .with_scale(Vec3::new(h * 0.42, h * 0.23, 1.0)),
                ));
            });
        return;
    };
    let away = tf.translation.distance(goal);
    if away > LOST {
        tf.translation = goal;
    } else if away > 0.02 {
        tf.translation = tf.translation.lerp(goal, 1.0 - (-time.delta_secs() * 5.0).exp());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_walks_where_you_walked_and_not_through_the_corner() {
        let trail: VecDeque<Vec3> = [Vec3::new(4.0, 0.0, 4.0), Vec3::new(4.0, 0.0, 0.0), Vec3::ZERO].into();
        assert_eq!(behind(&trail, 2.0), Some(Vec3::new(4.0, 0.0, 2.0)));
        assert_eq!(behind(&trail, 6.0), Some(Vec3::new(2.0, 0.0, 0.0)));
        assert_eq!(behind(&trail, 60.0), Some(Vec3::ZERO), "you have not walked that far yet");
        assert_eq!(behind(&VecDeque::new(), 1.0), None);
    }

    #[test]
    fn what_it_wears_is_installed() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/assets");
        for path in ["fx/delve/crack.png", "fx/delve/crack_glow.png", "creatures/slimeling/rotations/south.png"] {
            assert!(std::path::Path::new(&format!("{root}/{path}")).exists(), "{path}");
        }
    }
}

//! The Mire Drowned's water over the arena (DG-216): how deep it is, is the power it has built.

use bevy::image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::math::Affine2;
use bevy::prelude::*;
use meld_proto::trials::{floods, WATER_TOKEN};

use crate::diving::submerged;
use crate::BattleData;

/// The arena is well inside this.
const WIDE: f32 = 80.0;
/// World units across the picture, and texels.
const TILE_WIDE: f32 = 4.0;
const TEXELS: f32 = 128.0;
const TILE: &str = "bosses/miredrowned_teeming/water.png";
/// It stands in a film of it from the start.
const FILM: f32 = 0.07;
const STEP: f32 = 0.18;
/// Up past everybody's head, and gone from the picture by then.
const OVERHEAD: f32 = 3.4;
const CLEAR: f32 = 0.62;

#[derive(Component)]
pub(crate) struct Flood {
    deep: f32,
    over: f32,
}

fn deep(battle: &BattleData) -> Option<u32> {
    let it = battle.combatants.iter().find(|c| !c.is_player && c.hp > 0 && c.statuses.iter().any(|s| s.strip_prefix("boss:").is_some_and(floods)))?;
    Some(it.statuses.iter().find_map(|s| s.strip_prefix(WATER_TOKEN)?.parse().ok()).unwrap_or(0))
}

fn height(deep: f32) -> f32 {
    FILM + STEP * deep
}

pub(crate) fn raise_the_water(
    mut commands: Commands,
    time: Res<Time>,
    battle: Res<BattleData>,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut water: Query<(Entity, &mut Flood, &mut Transform, &MeshMaterial3d<StandardMaterial>)>,
    mut drift: Local<i32>,
) {
    let now = deep(&battle);
    let Ok((e, mut flood, mut tf, mat)) = water.single_mut() else {
        if now.is_some() {
            let tile = assets
                .load_builder()
                .with_settings(|s: &mut ImageLoaderSettings| {
                    s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                        address_mode_u: ImageAddressMode::Repeat,
                        address_mode_v: ImageAddressMode::Repeat,
                        ..ImageSamplerDescriptor::nearest()
                    });
                })
                .load(TILE);
            commands.spawn((
                Flood { deep: -0.6, over: 0.0 },
                Mesh3d(meshes.add(Plane3d::default().mesh().size(WIDE, WIDE))),
                MeshMaterial3d(mats.add(StandardMaterial {
                    base_color: Color::srgba(1.0, 1.0, 1.0, CLEAR),
                    base_color_texture: Some(tile.clone()),
                    uv_transform: Affine2::from_scale(Vec2::splat(WIDE / TILE_WIDE)),
                    alpha_mode: AlphaMode::Blend,
                    perceptual_roughness: 0.55,
                    reflectance: 0.25,
                    ..default()
                })),
                Transform::from_xyz(0.0, height(-0.6), 0.0),
                bevy::light::NotShadowCaster,
            ));
        }
        return;
    };
    let to = now.map_or(-1.2, |d| d as f32);
    flood.deep += (to - flood.deep) * (1.0 - (-time.delta_secs() * 1.6).exp());
    if now.is_none() && flood.deep < -0.9 {
        commands.entity(e).despawn();
        return;
    }
    let closes = if submerged(&battle) { 1.0 } else { 0.0 };
    let was = flood.over;
    flood.over = (was + (closes - was) * (1.0 - (-time.delta_secs() * 2.2).exp())).clamp(0.0, 1.0);
    if (flood.over - closes).abs() < 0.004 {
        flood.over = closes;
    }
    if let Some(mut mat) = (flood.over != was).then(|| mats.get_mut(&mat.0)).flatten() {
        mat.base_color = Color::srgba(1.0, 1.0, 1.0, CLEAR * (1.0 - ((flood.over - 0.25) / 0.45).clamp(0.0, 1.0)));
    }
    let y = height(flood.deep) + flood.over * OVERHEAD + 0.012 * (time.elapsed_secs() * 1.3).sin();
    if (tf.translation.y - y).abs() > 1e-3 {
        tf.translation.y = y;
    }
    let step = (time.elapsed_secs() * 7.0) as i32;
    if *drift != step {
        *drift = step;
        if let Some(mut mat) = mats.get_mut(&mat.0) {
            let at = Vec2::new(step as f32, (step as f32 * 0.21).sin().round() * 2.0) / TEXELS;
            mat.uv_transform = Affine2::from_scale_angle_translation(Vec2::splat(WIDE / TILE_WIDE), 0.0, at.fract());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_can_be_seen_and_the_deepest_leaves_heads_above_it() {
        let steps = meld_balance_steps();
        assert!(STEP >= 0.12 && height(steps) < 1.0);
    }

    /// `power_steps` in balance.toml, which the client does not read.
    fn meld_balance_steps() -> f32 {
        let text = include_str!("../../../../balance/balance.toml");
        let line = text.lines().find(|l| l.starts_with("power_steps")).unwrap();
        line.split(['=', '#']).nth(1).unwrap().trim().parse().unwrap()
    }
}

//! Light that is carried: every hero's lamp, which wavers and swings as they walk, and what
//! burns in a creature's own body, so some are seen before a lamp reaches them (DG-61).

use bevy::prelude::*;

use crate::delve_air::roll;
use crate::delve_walls::flicker;
use crate::glow::{Glow, GlowMasks};
use crate::hd2d::CharSprite;
use crate::world_render::DungeonSceneRes;

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<GlowMasks>()
        .init_resource::<meld_client::poses::Poses>()
        .init_resource::<meld_client::dyes::DyeVat>()
        .add_systems(PostUpdate, meld_client::dyes::work_the_vat)
        .init_resource::<meld_client::coats::Coats>()
        .add_systems(Update, burn_carried)
        .add_systems(Update, kindle_creatures.run_if(in_state(crate::Screen::Overworld)));
}

/// A number from 0 to 1 that is always the same for one body, so no two breathe together.
pub(crate) fn phase_of(id: &str) -> f32 {
    roll(id.bytes().fold(2_166_136_261, |h, b| (h ^ u32::from(b)).wrapping_mul(16_777_619)), 1)
}

/// A light somebody carries that casts no shadow. It burns underground only.
#[derive(Component)]
pub(crate) struct CarriedLight {
    power: f32,
    phase: f32,
}

/// A lamp in the hand of a hero who is not the one this player walks as.
pub(crate) fn hand_lamp(phase: f32) -> impl Bundle {
    const POWER: f32 = 34_000.0;
    (
        CarriedLight { power: POWER, phase },
        PointLight { color: Color::srgb(1.0, 0.80, 0.50), intensity: 0.0, range: 9.0, radius: 0.2, shadow_maps_enabled: false, ..default() },
        Transform::from_xyz(0.35, 2.2, 0.35),
    )
}

impl CarriedLight {
    pub(crate) fn new(power: f32, phase: f32) -> Self {
        CarriedLight { power, phase }
    }
}

/// What a burning body throws round itself, `tall` units high.
pub(crate) fn body_light(glow: Option<&Glow>, phase: f32, tall: f32) -> Option<impl Bundle> {
    let (c, power) = glow?.throws?;
    Some((
        CarriedLight { power, phase },
        PointLight { color: Color::linear_rgb(c[0], c[1], c[2]), intensity: 0.0, range: 7.0, radius: 0.2, shadow_maps_enabled: false, ..default() },
        // In front of its own body, or it lights only the floor behind.
        Transform::from_xyz(0.0, tall * 0.55, 0.6),
    ))
}

fn burn_carried(
    time: Res<Time>,
    dungeon: Res<DungeonSceneRes>,
    feel: Res<crate::feel::BattleFeel>,
    mut lights: Query<(&CarriedLight, &mut PointLight)>,
) {
    let dark = if dungeon.active { feel.dungeon_dark } else { 0.0 };
    for (c, mut light) in &mut lights {
        let want = c.power * dark * flicker(time.elapsed_secs(), c.phase);
        if light.intensity != want {
            light.intensity = want;
        }
    }
}

/// How a hanging lamp swings, from how long its bearer has been walking and how hard, 0 to 1.
pub(crate) fn swing(t: f32, stride: f32) -> Vec3 {
    let step = t * 7.0;
    Vec3::new(step.sin() * 0.16, (step * 2.0).cos().abs() * 0.05, (step + 0.9).cos() * 0.08) * stride
}

/// Lights what burns in the creatures on the map. In a fight `animate_battle_actors` owns the
/// same color.
fn kindle_creatures(
    time: Res<Time>,
    sky: Res<crate::Sky>,
    dungeon: Res<DungeonSceneRes>,
    feel: Res<crate::feel::BattleFeel>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    bodies: Query<(&crate::WorldEntity, &CharSprite)>,
) {
    let dark = crate::delve_walls::darkness(sky.day, &dungeon, feel.dungeon_dark);
    for (we, body) in &bodies {
        let Some(glow) = body.frames.glow else { continue };
        let want = glow.ember(dark, time.elapsed_secs(), phase_of(&we.0));
        if mats.get(&body.mat).is_some_and(|m| m.emissive != want) {
            if let Some(mut m) = mats.get_mut(&body.mat) {
                m.emissive = want;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glow::{glow_of, mask, GLOWS};
    use bevy::asset::RenderAssetUsages;

    #[test]
    fn every_glow_is_for_art_the_game_has() {
        for (kind, _) in GLOWS {
            assert!(crate::world_render::CREATURE_CHARS.iter().any(|(k, _)| k == kind), "{kind}");
        }
        assert_eq!(glow_of("verdant_ooze_pack_leader"), glow_of("verdant_ooze"));
        assert_eq!(glow_of("thornback_boar"), None);
    }

    #[test]
    fn something_burns_in_every_kind_that_should_and_never_all_of_it() {
        let art = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/creatures");
        for (key, _) in crate::world_render::CREATURE_CHARS {
            let Some(glow) = glow_of(key) else { continue };
            let png = std::fs::read(art.join(key).join("rotations/south.png")).unwrap();
            let kind = bevy::image::ImageType::Extension("png");
            let image = Image::from_buffer(
                &png,
                kind,
                Default::default(),
                true,
                Default::default(),
                RenderAssetUsages::MAIN_WORLD,
            )
            .unwrap();
            let body = image.data.as_ref().unwrap().as_chunks::<4>().0.iter().filter(|p| p[3] >= 128).count();
            let m = mask(&image, glow).expect("the art is in a format that can be masked");
            let lit = m.data.unwrap().as_chunks::<4>().0.iter().filter(|p| p[..3] != [0, 0, 0]).count();
            println!("{key}: {:.1}%", lit as f32 / body as f32 * 100.0);
            assert!(lit * 2 < body, "{key} is lit nearly all over: {lit} of {body}");
        }
    }

    #[test]
    fn a_lamp_hangs_still_when_its_bearer_stands() {
        assert_eq!(swing(3.0, 0.0), Vec3::ZERO);
        assert!((0..200).all(|i| swing(i as f32 * 0.05, 1.0).length() < 0.25));
    }
}

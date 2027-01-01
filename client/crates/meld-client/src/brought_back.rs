//! Those Ometus has brought back and the party could not send away (EB-5), standing behind him.

use bevy::prelude::*;

use meld_client::hd2d::{sprite_material, Billboard, NoShadowEver, SPRITE_QUAD_HEIGHT};
use meld_proto::trials::shades_on;

use crate::battle::{BattleActor, Dissolving};
use crate::world_render::WorldAssets;
use crate::BattleData;

/// Across from him and behind, and the light each is made of.
const PLACES: [(&str, Vec2, [f32; 3]); 3] = [
    ("termina", Vec2::new(-2.9, -0.7), [1.35, 0.92, 0.66]),
    ("nestiph", Vec2::new(2.9, -0.7), [0.82, 1.25, 0.66]),
    ("slake", Vec2::new(5.6, -1.4), [1.35, 0.72, 0.86]),
];
const SIZE: f32 = 2.1;
/// Seconds to come all the way up.
const RISES: f32 = 1.4;

#[derive(Component)]
pub(crate) struct Shade {
    of: String,
    which: usize,
    age: f32,
}

fn stands(which: usize, age: f32) -> Transform {
    let (boss, at, _) = PLACES[which];
    let u = (age / RISES).min(1.0);
    let up = u * u * (3.0 - 2.0 * u);
    let high = SPRITE_QUAD_HEIGHT * SIZE;
    let sways = 0.07 * (age * 0.9 + which as f32 * 2.1).sin();
    let foot = crate::stature::span_of(boss).centre(high);
    Transform::from_xyz(at.x + sways, foot * up, at.y).with_scale(Vec3::new(SIZE, SIZE * up.max(0.02), SIZE))
}

pub(crate) fn stand_behind_him(
    mut commands: Commands,
    time: Res<Time>,
    battle: Res<BattleData>,
    wa: Option<Res<WorldAssets>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    actors: Query<(Entity, &BattleActor), Without<Dissolving>>,
    mut shades: Query<(Entity, &mut Shade, &mut Transform)>,
) {
    let Some(wa) = wa else { return };
    let has = |id: &str, boss: &str| battle.alive(id) && battle.view(id).is_some_and(|c| shades_on(&c.statuses).any(|s| s == boss));
    for (e, mut s, mut tf) in &mut shades {
        if !has(&s.of, PLACES[s.which].0) {
            commands.entity(e).despawn();
            continue;
        }
        s.age += time.delta_secs();
        *tf = stands(s.which, s.age);
    }
    for (root, a) in &actors {
        for (which, (boss, _, [r, g, b])) in PLACES.into_iter().enumerate() {
            if !has(&a.id, boss) || shades.iter().any(|(_, s, _)| s.of == a.id && s.which == which) {
                continue;
            }
            let art: Handle<Image> = wa.server.load(format!("bosses/{boss}/rotations/south.png"));
            let mat = mats.add(StandardMaterial {
                emissive: LinearRgba::rgb(r * 0.4, g * 0.4, b * 0.4),
                alpha_mode: AlphaMode::Blend,
                ..sprite_material(Color::srgba(r * 0.8, g * 0.8, b * 0.8, 0.5), art)
            });
            commands.entity(root).with_child((
                Shade { of: a.id.clone(), which, age: 0.0 },
                Mesh3d(wa.sprite_quad.clone()),
                MeshMaterial3d(mat),
                stands(which, 0.0),
                Billboard,
                (bevy::light::NotShadowCaster, NoShadowEver),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use meld_proto::trials::{shade_of, trials_of, Watch};

    #[test]
    fn everybody_he_brings_back_has_a_place() {
        let his: Vec<&str> = trials_of("ometus").filter_map(|t| shade_of(t.watch)).collect();
        assert_eq!(his.len(), 3);
        for boss in his {
            assert!(PLACES.iter().any(|(b, ..)| *b == boss), "{boss}");
        }
        assert_eq!(shade_of(Watch::Echo), None);
    }

    #[test]
    fn they_stand_on_the_floor_behind_him_and_apart() {
        for a in 0..3 {
            assert!(stands(a, 9.0).translation.z < -0.5);
            assert!((0..a).all(|b| stands(a, 9.0).translation.distance(stands(b, 9.0).translation) > 1.5));
        }
    }
}

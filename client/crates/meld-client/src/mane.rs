//! What Ironmaw has pulled off the party, stuck in its mane (DG-215): the power it has built.

use bevy::prelude::*;
use std::collections::HashSet;
use std::f32::consts::{FRAC_PI_4, TAU};

use meld_client::hd2d::SPRITE_QUAD_HEIGHT;
use meld_client::net::CombatantView;
use meld_proto::trials::{BLADES_TOKEN, DISARMED_TOKEN, MAIL_TOKEN};

use crate::battle::{BattleActor, SpriteQuad};
use crate::sfx::{Cue, Sfx};
use crate::world_render::WorldAssets;
use crate::BattleData;

/// What of it, the picture, and how many of them can be up there.
const THINGS: [(&str, &str, usize); 2] = [
    (BLADES_TOKEN, "bosses/ironmaw_poles/blade.png", 5),
    (MAIL_TOKEN, "bosses/ironmaw_poles/plate.png", 5),
];
/// Clockwise from the top of the mane, in turns: blades and then plates, each in its own places.
const PLACES: [[f32; 5]; 2] = [[-0.13, 0.17, 0.03, -0.24, 0.25], [0.10, -0.06, -0.185, 0.215, -0.29]];
/// The middle of the mane and how far out things stick, over the canvas.
const MIDDLE: Vec2 = Vec2::new(-0.02, 0.05);
const OUT: f32 = 0.27;
/// The picture over the boss's own, larger than life so it can be counted.
const ON_IT: f32 = 1.7 * 24.0 / 180.0;
/// Seconds to get there, and to fall out again.
const FLIES: f32 = 0.45;
const FALLS: f32 = 0.55;

#[derive(Component)]
pub(crate) struct Stuck {
    kind: usize,
    k: usize,
    from: Vec3,
    age: f32,
    falling: bool,
}

fn many(c: &CombatantView, kind: usize) -> usize {
    let (token, _, most) = THINGS[kind];
    c.statuses.iter().find_map(|s| s.strip_prefix(token)?.parse().ok()).unwrap_or(0).min(most)
}

/// Where a thing sits, over the canvas, and how it is turned: point first into the mane.
fn place(kind: usize, k: usize) -> (Vec2, f32) {
    let a = PLACES[kind][k] * TAU;
    let way = Vec2::new(a.sin(), a.cos());
    let turn = if kind == 0 { (-way).to_angle() - FRAC_PI_4 } else { -a };
    (MIDDLE + way * OUT, turn)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn fill_the_mane(
    mut commands: Commands,
    time: Res<Time>,
    battle: Res<BattleData>,
    wa: Option<Res<WorldAssets>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut sfx: ResMut<Sfx>,
    mut bare: Local<HashSet<String>>,
    bodies: Query<(Entity, &SpriteQuad, &GlobalTransform)>,
    actors: Query<(&BattleActor, &GlobalTransform)>,
    mut stuck: Query<(Entity, &mut Stuck, &mut Transform)>,
) {
    let holds = |c: &CombatantView| (0..THINGS.len()).any(|kind| many(c, kind) > 0);
    let him = battle.combatants.iter().find(|c| !c.is_player && holds(c));
    if him.is_none() && stuck.is_empty() {
        bare.clear();
        return;
    }
    let dt = time.delta_secs().min(0.05);
    let mut there = HashSet::new();
    for (e, mut it, mut tf) in &mut stuck {
        let kept = him.is_some_and(|c| it.k < many(c, it.kind));
        if !kept && !it.falling {
            (it.falling, it.age) = (true, 0.0);
            sfx.play(Cue::PlatesFall);
        }
        it.age += dt;
        let (at, turn) = place(it.kind, it.k);
        let home = (at * SPRITE_QUAD_HEIGHT).extend(0.10);
        if it.falling {
            let u = it.age / FALLS;
            if u >= 1.0 {
                commands.entity(e).despawn();
                continue;
            }
            let side = at.x.signum() * 0.5 * u;
            tf.translation = home + Vec3::new(side, 0.5 * u - 2.2 * u * u, 0.1);
            tf.rotation = Quat::from_rotation_z(turn - side * 9.0);
            continue;
        }
        there.insert((it.kind, it.k));
        let u = (it.age / FLIES).min(1.0);
        let go = u * u * u;
        let shake = if u >= 1.0 { (-(it.age - FLIES) * 9.0).exp() * (it.age * 60.0).sin() * 0.25 } else { 0.0 };
        tf.translation = it.from.lerp(home, go);
        tf.rotation = Quat::from_rotation_z(turn + (1.0 - go) * TAU + shake);
        tf.scale = Vec3::splat(ON_IT * (1.0 + 0.5 * (1.0 - go)));
    }
    let Some((him, wa)) = him.zip(wa) else { return };
    let now: HashSet<String> = battle.combatants.iter().filter(|c| c.statuses.iter().any(|s| s == DISARMED_TOKEN)).map(|c| c.id.clone()).collect();
    let Some((body, _, on)) = bodies.iter().find(|(_, q, _)| q.id == him.id) else { return };
    let into = on.affine().inverse();
    let mut fresh: Vec<Vec3> = now
        .difference(&bare)
        .filter_map(|id| actors.iter().find(|(a, _)| a.id == *id))
        .map(|(_, at)| into.transform_point3(at.translation() + Vec3::Y * 0.8))
        .collect();
    for (kind, (_, art, _)) in THINGS.iter().enumerate() {
        for k in (0..many(him, kind)).filter(|k| !there.contains(&(kind, *k))) {
            let from = if kind == 0 { fresh.pop() } else { None };
            sfx.play(Cue::PlateHit);
            commands.entity(body).with_child((
                Stuck { kind, k, from: from.unwrap_or(Vec3::new(0.0, -0.5, 0.6)), age: 0.0, falling: false },
                Mesh3d(wa.sprite_quad.clone()),
                MeshMaterial3d(mats.add(StandardMaterial {
                    emissive: LinearRgba::rgb(1.25, 1.28, 1.35),
                    ..meld_client::hd2d::sprite_material(Color::WHITE, wa.server.load(*art))
                })),
                Transform::from_scale(Vec3::splat(1e-3)),
                bevy::light::NotShadowCaster,
            ));
        }
    }
    *bare = now;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_it_takes_has_a_place_of_its_own() {
        let all: Vec<Vec2> = (0..2).flat_map(|kind| (0..5).map(move |k| place(kind, k).0)).collect();
        assert!((0..all.len()).all(|a| (0..a).all(|b| all[a].distance(all[b]) > 0.05)), "{all:?}");
        assert!(all.iter().all(|p| p.x.abs() + ON_IT * 0.5 < 0.5 && p.y + ON_IT * 0.5 < 0.5));
    }

    #[test]
    fn a_blade_goes_in_point_first() {
        for k in 0..5 {
            let (at, turn) = place(0, k);
            let points = Vec2::from_angle(turn + FRAC_PI_4);
            assert!(points.dot(MIDDLE - at) > 0.99 * OUT);
        }
    }

    #[test]
    fn everything_in_it_is_drawn() {
        let art = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        assert!(THINGS.iter().all(|t| art.join(t.1).exists()));
    }
}

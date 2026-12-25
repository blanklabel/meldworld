//! A creature's wind-up, drawn on the floor between it and the hero it is for (`threat.wesl`).

use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;

use crate::battle_fx::{BattleFx, BattleFxRoot};
use crate::battle_rings::CombatantRing;
use crate::turn_preview::{broken, steady};
use crate::BattleData;

/// Half the width of the fissure's quad and half the side of the jaws', as `threat.wesl` has them.
const HALF_WIDTH: f32 = 0.9;
const JAW_REACH: f32 = 2.0;
/// Clear of the health rings at both ends.
const RING_EDGE: f32 = 0.95;
const LIFT: f32 = 0.05;
const SHATTER_SECS: f32 = 0.55;
const LANDING_SECS: f32 = 0.28;

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
pub(crate) struct ThreatMat {
    /// `(how far along, how close to breaking, seconds, seed)`.
    #[uniform(100)]
    pub(crate) params: Vec4,
    /// `(kind, length, cannot be stopped, how it is ending)`.
    #[uniform(100)]
    pub(crate) shape: Vec4,
}

impl Material for ThreatMat {
    fn fragment_shader() -> ShaderRef {
        "shaders/threat.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }
    /// It writes its own light, which the OIT path would take for an opaque card.
    fn enable_oit() -> bool {
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ending {
    Not,
    Shattered(f32),
    Landed(f32),
}

impl Ending {
    fn uniform(self) -> f32 {
        match self {
            Ending::Not => 0.0,
            Ending::Shattered(age) => (age / SHATTER_SECS).clamp(0.01, 1.0),
            Ending::Landed(age) => 1.0 + (age / LANDING_SECS).clamp(0.01, 1.0),
        }
    }
    fn older(self, dt: f32) -> Self {
        match self {
            Ending::Not => Ending::Not,
            Ending::Shattered(age) => Ending::Shattered(age + dt),
            Ending::Landed(age) => Ending::Landed(age + dt),
        }
    }
    fn over(self) -> bool {
        matches!(self, Ending::Shattered(a) if a >= SHATTER_SECS) || matches!(self, Ending::Landed(a) if a >= LANDING_SECS)
    }
}

#[derive(Component)]
pub(crate) struct Threat {
    who: String,
    target: String,
    jaws: bool,
    ending: Ending,
}

/// Where the fissure's quad lies: its middle, which way it runs, and how long it is.
fn run_between(from: Vec3, to: Vec3) -> (Vec3, Quat, f32) {
    let flat = Vec3::new(to.x - from.x, 0.0, to.z - from.z);
    let way = flat.normalize_or(Vec3::Z);
    let (a, b) = (from + way * RING_EDGE, to - way * RING_EDGE);
    let turn = Quat::from_rotation_y((-way.z).atan2(way.x)) * Quat::from_rotation_x(-FRAC_PI_2);
    ((a + b) * 0.5, turn, (flat.length() - RING_EDGE * 2.0).max(0.4))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn drive_threats(
    mut commands: Commands,
    time: Res<Time>,
    battle: Res<BattleData>,
    mut fx: ResMut<BattleFx>,
    mut mats: ResMut<Assets<ThreatMat>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut quad: Local<Option<Handle<Mesh>>>,
    rings: Query<(&CombatantRing, &GlobalTransform), Without<Threat>>,
    mut threats: Query<(Entity, &mut Threat, &mut Transform, &MeshMaterial3d<ThreatMat>)>,
) {
    let standing = |id: &str| battle.view(id).is_some_and(|c| c.hp > 0);
    let up = battle.windups.iter().filter_map(|w| Some((w, w.target.as_ref().filter(|t| standing(t))?)));
    for (w, target) in up {
        if threats.iter().any(|(_, t, ..)| t.who == w.who && t.target == *target && t.ending == Ending::Not) {
            continue;
        }
        let quad = quad.get_or_insert_with(|| meshes.add(Rectangle::new(1.0, 1.0)));
        let seed = w.who.bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b.into())) % 97;
        for jaws in [false, true] {
            let mat = mats.add(ThreatMat {
                params: Vec4::new(0.0, 0.0, 0.0, seed as f32 / 97.0),
                shape: Vec4::new(f32::from(jaws), 1.0, 0.0, 0.0),
            });
            commands.spawn((
                BattleFxRoot,
                Threat { who: w.who.clone(), target: target.clone(), jaws, ending: Ending::Not },
                Mesh3d(quad.clone()),
                MeshMaterial3d(mat),
                (bevy::light::NotShadowCaster, crate::hd2d::NoShadowEver),
                Transform::from_scale(Vec3::ZERO),
            ));
        }
    }
    let at = |id: &str| rings.iter().find(|(r, _)| r.id == id).map(|(_, tf)| tf.translation());
    for (e, mut threat, mut tf, mat) in &mut threats {
        let w = battle.windups.iter().find(|w| w.who == threat.who);
        let turned = w.is_some_and(|w| w.target.as_ref() != Some(&threat.target));
        if threat.ending == Ending::Not && (turned || !standing(&threat.target)) {
            commands.entity(e).despawn();
            continue;
        }
        if threat.ending == Ending::Not && w.is_none() {
            let felled = battle.view(&threat.who).is_none_or(|c| c.hp <= 0);
            let stopped = felled || battle.stopped.contains(&threat.who);
            threat.ending = if stopped { Ending::Shattered(0.0) } else { Ending::Landed(0.0) };
            if stopped {
                fx.shake = fx.shake.max(0.45);
            }
        }
        threat.ending = threat.ending.older(time.delta_secs());
        let (Some(from), Some(to)) = (at(&threat.who), at(&threat.target)) else {
            commands.entity(e).despawn();
            continue;
        };
        if threat.ending.over() {
            commands.entity(e).despawn();
            continue;
        }
        let (middle, turn, len) = run_between(from, to);
        *tf = if threat.jaws {
            Transform::from_xyz(to.x, to.y + LIFT, to.z)
                .with_rotation(Quat::from_rotation_x(-FRAC_PI_2))
                .with_scale(Vec3::new(JAW_REACH * 2.0, JAW_REACH * 2.0, 1.0))
        } else {
            Transform::from_translation(middle + Vec3::Y * LIFT)
                .with_rotation(turn)
                .with_scale(Vec3::new(len, HALF_WIDTH * 2.0, 1.0))
        };
        if let Some(mut m) = mats.get_mut(&mat.0) {
            m.params.z = time.elapsed_secs();
            m.shape.y = len;
            m.shape.w = threat.ending.uniform();
            if let Some(w) = w {
                m.params.x = (1.0 - w.left / w.total.max(0.1)).clamp(0.0, 1.0);
            }
            if let Some(c) = battle.view(&threat.who).filter(|_| threat.ending == Ending::Not) {
                m.params.y = broken(c).unwrap_or(0.0);
                m.shape.z = f32::from(steady(c));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_runs_from_the_creature_to_the_hero_and_lies_flat() {
        let (from, to) = (Vec3::new(-2.0, 0.1, -5.0), Vec3::new(3.0, 0.1, 4.0));
        let (middle, turn, len) = run_between(from, to);
        let tip = middle + turn * Vec3::X * len * 0.5;
        assert!((tip.distance(to) - RING_EDGE).abs() < 1e-3, "{tip}");
        assert!((turn * Vec3::Z).distance(Vec3::Y) < 1e-3, "it faces up");
    }

    #[test]
    fn the_shader_has_the_same_sizes() {
        let src = include_str!("../assets/shaders/threat.wesl");
        assert!(src.contains(&format!("HALF_WIDTH: f32 = {HALF_WIDTH:?};")));
        assert!(src.contains(&format!("JAW_REACH: f32 = {JAW_REACH:?};")));
    }

    #[test]
    fn stopped_and_landed_never_read_as_each_other() {
        assert!(Ending::Shattered(9.0).uniform() <= 1.0 && Ending::Landed(0.0).uniform() > 1.0);
    }
}

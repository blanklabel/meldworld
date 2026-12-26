//! How solid things stand on a hillside (DG-85). Set down level at the height of its middle, a
//! boulder shows its flat underside on the way down the hill.

use std::f32::consts::TAU;

use bevy::prelude::*;

use crate::world_render::drawn_height;

/// Stands on the ground, leaning some of the way with it, and let down until no part of its
/// foot is over the air.
#[derive(Component, Clone, Copy)]
pub(crate) struct Settled {
    pub(crate) turn: Quat,
    /// How far out from the middle its foot goes.
    pub(crate) wide: f32,
    /// From 0, upright whatever the ground does, to 1, flat along it.
    pub(crate) lean: f32,
    /// How far it already reaches into the ground.
    pub(crate) deep: f32,
}

impl Settled {
    pub(crate) fn set(&self, tf: &mut Transform) {
        let (y, lean) = self.on(tf.translation.x, tf.translation.z, drawn_height);
        tf.translation.y = y;
        tf.rotation = lean * self.turn;
    }

    fn on(&self, x: f32, z: f32, high: impl Fn(f32, f32) -> f32) -> (f32, Quat) {
        const ROUND: usize = 6;
        let mid = high(x, z);
        let rim: [Vec3; ROUND] = std::array::from_fn(|i| {
            let (s, c) = (i as f32 / ROUND as f32 * TAU).sin_cos();
            let (dx, dz) = (c * self.wide, s * self.wide);
            Vec3::new(dx, high(x + dx, z + dz) - mid, dz)
        });
        let share = self.lean * 2.0 / (ROUND as f32 * self.wide * self.wide);
        let climb = rim.iter().fold(Vec2::ZERO, |sum, p| sum + p.xz() * p.y) * share;
        let gap = rim.iter().map(|p| climb.dot(p.xz()) - p.y).fold(0.0, f32::max);
        let up = Vec3::new(-climb.x, 1.0, -climb.y).normalize();
        (mid - (gap - self.deep).max(0.0), Quat::from_rotation_arc(Vec3::Y, up))
    }
}

/// Where something flat has to be, as a child of what stands at `root`, to lie `clear` above the
/// ground there.
pub(crate) fn flat_under(root: &Transform, clear: f32) -> Transform {
    let (x, z) = (root.translation.x, root.translation.z);
    let back = root.rotation.inverse();
    let size = root.scale.x.max(0.001);
    let up = drawn_height(x, z) - root.translation.y + clear;
    Transform::from_translation(back * Vec3::Y * up / size)
        .with_rotation(back * Settled { turn: Quat::IDENTITY, wide: 0.8, lean: 1.0, deep: 0.0 }.on(x, z, drawn_height).1)
        .with_scale(Vec3::splat(1.0 / size))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HILLS: [fn(f32, f32) -> f32; 4] = [
        |_, _| 3.0,
        |x, _| x * 0.7,
        |x, z| 2.0 - x * 0.4 + z * 0.6,
        |x, z| (x * 0.5).sin() * 1.5 + (z * 0.4).cos(),
    ];

    #[test]
    fn no_edge_of_a_foot_is_over_the_air() {
        for (n, hill) in HILLS.iter().enumerate() {
            for lean in [0.0, 0.5, 1.0] {
                let s = Settled { turn: Quat::IDENTITY, wide: 1.6, lean, deep: 0.0 };
                for (x, z) in [(0.0, 0.0), (4.0, -7.0), (-11.0, 2.5)] {
                    let (y, turn) = s.on(x, z, hill);
                    for i in 0..6 {
                        let out = Quat::from_rotation_y(-(i as f32) / 6.0 * TAU) * Vec3::X * s.wide;
                        let foot = Vec3::new(x, y, z) + turn * out;
                        let over = foot.y - hill(foot.x, foot.z);
                        assert!(over < 0.12, "hill {n}, lean {lean}: {over} over the ground");
                    }
                }
            }
        }
    }

    #[test]
    fn what_leans_all_the_way_on_an_even_slope_is_not_let_down() {
        let s = Settled { turn: Quat::IDENTITY, wide: 1.0, lean: 1.0, deep: 0.0 };
        let (y, turn) = s.on(2.0, 3.0, HILLS[2]);
        assert!((y - HILLS[2](2.0, 3.0)).abs() < 1e-4);
        assert!((turn * Vec3::Y).dot(Vec3::new(0.4, 1.0, -0.6).normalize()) > 0.9999);
    }

    #[test]
    fn level_ground_changes_nothing() {
        let s = Settled { turn: Quat::IDENTITY, wide: 2.0, lean: 0.5, deep: 0.3 };
        assert_eq!(s.on(1.0, 1.0, HILLS[0]), (3.0, Quat::IDENTITY));
    }
}

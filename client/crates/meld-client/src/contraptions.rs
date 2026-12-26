//! Traps and puzzle pieces as solid things (DG-80). Their stone is cut from the sheet of the
//! floor they stand on, and their fittings from `contraptions.png`, which
//! `scripts/make_contraption_tiles.py` draws. A trap belongs to the wall nearest it: that is
//! where its darts, its fire, its acid, its chain or its brambles come from.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;

use crate::delve_build::{cap, ground, small, stuff, Shape, Tile};
use crate::delve_looks::resolve;
use crate::delve_walls::{WallKit, Workshop};
use crate::overworld::hash_pick;
use crate::world_render::{load_tiled, DungeonSceneRes, WorldAssets};

const IRON: Tile = cap(0);
const RUST: Tile = cap(1);
const BRASS: Tile = cap(2);
const WOOD: Tile = cap(3);
const ACID: Tile = cap(4);
const DARK: Tile = cap(5);
const GOLD: Tile = cap(6);
const VINE: Tile = cap(7);
const RUNE: Tile = small(0);
const EMBLEM: Tile = small(1);
const SCUFFS: Tile = small(2);
const LEAVES: Tile = small(3);
const ARROW: Tile = small(4);
const EMBER: Tile = small(5);

/// Traps, which lie on the floor.
pub(crate) const TRAPS: [&str; 6] = ["pit", "dart", "snare", "rune", "acid", "thorns"];
/// Puzzle pieces. Each is drawn at rest and at work.
pub(crate) const PIECES: [&str; 8] = ["lever", "plate", "key", "pedestal", "block", "door", "gate", "mover"];

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

fn round(a: f32, far: f32, y: f32) -> Vec3 {
    v(a.sin() * far, y, a.cos() * far)
}

/// What one is made of: stone from the floor's sheet, and fittings.
#[derive(Default)]
struct Made {
    stone: Shape,
    fit: Shape,
    /// What turns above it, and how high.
    turning: Option<(Shape, f32)>,
}

/// A picture lying flat, `half` across each way.
fn lay(s: &mut Shape, y: f32, half: f32, t: Tile, shade: f32) {
    s.quad([v(-half, y, half), v(half, y, half), v(half, y, -half), v(-half, y, -half)], t, [0.0, 0.0, 1.0, 1.0], [shade; 4]);
}

/// A disc of a material, at one height.
fn pool(s: &mut Shape, y: f32, r: f32, t: Tile, shade: f32) {
    s.at(Transform::from_xyz(0.0, y, 0.0), |s| s.lathe(&[(0.0, r, shade), (0.004, r, shade)], 12, t, 0.0, 0));
}

fn turned(y: f32, a: f32) -> Transform {
    Transform::from_xyz(0.0, y, 0.0).with_rotation(Quat::from_rotation_y(a))
}

fn key(s: &mut Shape) {
    let bow: Vec<Vec3> = (0..=8).map(|i| i as f32 / 8.0 * TAU).map(|a| v(a.sin() * 0.12, 0.42 + a.cos() * 0.12, 0.0)).collect();
    s.tube(&bow, 0.035, 0.035, 5, GOLD);
    s.tube(&[v(0.0, 0.31, 0.0), v(0.0, -0.05, 0.0)], 0.035, 0.035, 5, GOLD);
    for (y, long) in [(-0.02, 0.15), (0.08, 0.11)] {
        s.cuboid(v(long * 0.5, y, 0.0), v(long, 0.055, 0.05), GOLD, [0.9, 1.1]);
    }
}

/// Along the floor to the wall, `half` wide.
fn channel(s: &mut Shape, from: f32, to: f32, half: f32, t: Tile, shade: f32) {
    let mut z = from;
    while z < to {
        let end = (z + 1.0).min(to);
        s.quad([v(-half, 0.014, -z), v(half, 0.014, -z), v(half, 0.014, -end), v(-half, 0.014, -end)], t, [0.0, 0.0, half * 2.0, end - z], [shade; 4]);
        z = end;
    }
}

/// `wall` is how far off the face of the nearest wall is, toward -Z. A wall may be cut down to
/// [`crate::delve_walls::LOW`], so nothing on one stands higher than that.
fn make(kind: &str, on: bool, seed: u32, wall: Option<f32>) -> Made {
    let stone = stuff(0);
    let r = |i: u32| crate::delve_air::roll(seed, i);
    let mut m = Made::default();
    let (st, fit) = (&mut m.stone, &mut m.fit);
    match kind {
        // A hole with spikes in it. The floor cannot be cut, so it has a rim of its own broken
        // slabs and a black middle.
        "pit" => {
            pool(fit, 0.012, 0.37, DARK, 0.6);
            for i in 0..9 {
                let a = (i as f32 + 0.5 * r(i)) / 9.0 * TAU;
                let size = 0.17 + 0.07 * r(20 + i);
                let lean = Quat::from_rotation_y(a) * Quat::from_rotation_x(-0.22 - 0.2 * r(30 + i));
                st.at(Transform::from_translation(round(a, 0.40, 0.0)).with_rotation(lean), |s| {
                    s.cuboid(Vec3::ZERO, v(size * 1.3, 0.07 + 0.06 * r(40 + i), size), ground(i as usize % 4), [0.5, 0.95]);
                });
            }
            for i in 0..6 {
                let foot = round(i as f32 * 2.4 + r(50 + i), 0.08 + 0.035 * i as f32, 0.0);
                fit.shard(foot, foot + v(0.0, 0.15 + 0.07 * r(60 + i), 0.0), 0.034, 5, IRON);
            }
            for i in 0..2 {
                let a = r(70) * TAU + i as f32 * 1.9;
                fit.at(Transform::from_translation(round(a, 0.25, 0.10)).with_rotation(Quat::from_rotation_y(a) * Quat::from_rotation_x(0.35)), |s| {
                    s.cuboid(Vec3::ZERO, v(0.10, 0.03, 0.42), WOOD, [0.7, 0.9]);
                });
            }
        }
        // A plate in the floor, and what it lets fly: slots in the wall, or two stone mouths
        // where there is no wall.
        "dart" => {
            st.cuboid(Vec3::ZERO, v(0.50, 0.05, 0.50), ground(0), [0.6, 0.9]);
            fit.at(Transform::from_xyz(0.0, 0.05, 0.0), |s| s.cuboid(Vec3::ZERO, v(0.34, 0.03, 0.34), BRASS, [0.7, 1.0]));
            let slot = |s: &mut Shape, x: f32, y: f32| {
                s.quad([v(x - 0.08, y - 0.08, 0.104), v(x + 0.08, y - 0.08, 0.104), v(x + 0.08, y + 0.08, 0.104), v(x - 0.08, y + 0.08, 0.104)], DARK, [0.0, 0.0, 0.3, 0.3], [0.8; 4]);
                s.tube(&[v(x, y, 0.06), v(x, y, 0.20)], 0.016, 0.016, 4, WOOD);
                s.shard(v(x, y, 0.18), v(x, y, 0.33), 0.036, 4, IRON);
            };
            if let Some(d) = wall {
                channel(fit, 0.25, d, 0.035, BRASS, 0.8);
                let at = Transform::from_xyz(0.0, 0.0, -d);
                st.at(at, |s| {
                    s.cuboid(Vec3::ZERO, v(0.96, 0.44, 0.20), stone, [0.5, 0.95]);
                    s.cuboid(v(0.0, 0.44, 0.0), v(1.04, 0.08, 0.26), stone, [0.9, 1.05]);
                });
                fit.at(at, |s| {
                    for x in [-0.30, 0.0, 0.30] {
                        slot(s, x, 0.25);
                    }
                });
            } else {
                for side in [-1.0, 1.0] {
                    let turn = if side > 0.0 { -FRAC_PI_2 } else { FRAC_PI_2 };
                    let at = Transform::from_xyz(side * 0.40, 0.0, side * 0.30).with_rotation(Quat::from_rotation_y(turn));
                    st.at(at, |s| {
                        s.cuboid(Vec3::ZERO, v(0.26, 0.30, 0.20), stone, [0.5, 0.9]);
                        s.cuboid(v(0.0, 0.30, 0.0), v(0.32, 0.07, 0.26), stone, [0.85, 1.0]);
                    });
                    fit.at(at, |s| slot(s, 0.0, 0.18));
                }
            }
        }
        // Iron jaws on a chain.
        "snare" => {
            let jaw = 0.32;
            pool(fit, 0.03, 0.13, RUST, 1.0);
            for side in [-1.0f32, 1.0] {
                let arc: Vec<Vec3> = (0..=8)
                    .map(|i| (i as f32 / 8.0 - 0.5) * 3.0)
                    .map(|a| v(a.sin() * jaw, 0.05 + 0.10 * a.cos().max(0.0), side * (0.04 + a.cos().max(0.0) * jaw)))
                    .collect();
                fit.tube(&arc, 0.032, 0.032, 5, IRON);
                for p in &arc[1..8] {
                    let inward = v(-p.x * 0.14, 0.13, -p.z * 0.16);
                    fit.shard(*p, *p + inward, 0.026, 4, RUST);
                }
            }
            fit.cuboid(Vec3::ZERO, v(0.80, 0.045, 0.07), IRON, [0.6, 0.9]);
            if let Some(d) = wall {
                let links = (d * 5.0).ceil() as usize;
                let chain: Vec<Vec3> = (0..=links)
                    .map(|i| i as f32 / links as f32)
                    .map(|t| v(0.07 * (t * 11.0).sin() * (1.0 - t), 0.03 + 0.27 * t.powi(6), -0.30 - (d - 0.36) * t))
                    .collect();
                fit.tube(&chain, 0.024, 0.024, 4, RUST);
                fit.cuboid(v(0.0, 0.16, -d + 0.03), v(0.26, 0.28, 0.06), IRON, [0.7, 1.0]);
                fit.at(Transform::from_xyz(0.0, 0.30, -d + 0.08), |s| s.wheel(0.08, 0.05, 6, RUST));
            } else {
                let chain: Vec<Vec3> = (0..=5).map(|i| i as f32 / 5.0).map(|t| v(0.38 + 0.06 * (t * 9.0).sin(), 0.03, -0.05 - 0.36 * t)).collect();
                fit.tube(&chain, 0.022, 0.022, 4, RUST);
                fit.tube(&[v(0.38, -0.05, -0.42), v(0.36, 0.17, -0.42)], 0.035, 0.045, 5, WOOD);
            }
        }
        // A burning sign on a slab, between four small stones.
        "rune" => {
            st.lathe(&[(0.0, 0.47, 0.5), (0.05, 0.45, 0.9), (0.055, 0.45, 0.9)], 12, stone, 0.0, 0);
            lay(fit, 0.064, 0.38, RUNE, 1.0);
            for i in 0..4 {
                let foot = round((i as f32 + 0.5) * FRAC_PI_2, 0.50, 0.0);
                st.at(Transform::from_translation(foot).with_rotation(Quat::from_rotation_y(i as f32)), |s| {
                    s.lathe(&[(0.0, 0.07, 0.5), (0.20, 0.05, 0.9), (0.27, 0.0, 1.1)], 4, stone, 0.0, 0);
                });
            }
            // A mouth in the wall with the fire behind it.
            if let Some(d) = wall {
                channel(fit, 0.44, d, 0.05, EMBER, 1.0);
                st.at(Transform::from_xyz(0.0, 0.0, -d), |s| {
                    for side in [-1.0f32, 1.0] {
                        s.cuboid(v(side * 0.36, 0.0, 0.0), v(0.18, 0.40, 0.24), stone, [0.5, 0.95]);
                        s.shard(v(side * 0.12, 0.41, 0.10), v(side * 0.12, 0.22, 0.13), 0.05, 4, stone);
                    }
                    s.cuboid(v(0.0, 0.40, 0.0), v(0.98, 0.12, 0.28), stone, [0.9, 1.05]);
                });
                fit.quad([v(-0.27, 0.0, 0.03 - d), v(0.27, 0.0, 0.03 - d), v(0.27, 0.40, 0.03 - d), v(-0.27, 0.40, 0.03 - d)], EMBER, [0.0, 0.0, 0.54, 0.40], [1.0; 4]);
            }
        }
        // A low basin of something that eats boots.
        "acid" => {
            st.lathe(&[(0.0, 0.47, 0.5), (0.11, 0.45, 0.9), (0.12, 0.36, 1.0), (0.04, 0.34, 0.5)], 11, stone, 0.10, seed);
            pool(fit, 0.075, 0.375, ACID, 1.0);
            for i in 0..5 {
                let at = round(i as f32 * 2.4 + r(i), 0.09 + 0.04 * i as f32, 0.065);
                let size = 0.035 + 0.03 * r(10 + i);
                fit.bulb(at, size, size * 1.5, ACID);
            }
            for i in 0..3 {
                let a = i as f32 * 2.1 + r(20 + i);
                fit.at(Transform::from_translation(round(a, 0.44, 0.0)), |s| pool(s, 0.012 + 0.002 * i as f32, 0.09, ACID, 0.75));
            }
            // The pipe it leaks from.
            if let Some(d) = wall {
                let out = (d - 0.34).clamp(0.12, 0.34);
                fit.tube(&[v(0.0, 0.40, -d - 0.05), v(0.0, 0.40, -d + out * 0.7), v(0.0, 0.28, -d + out)], 0.085, 0.095, 7, RUST);
                fit.at(Transform::from_xyz(0.0, 0.40, -d + 0.03).with_rotation(Quat::from_rotation_x(FRAC_PI_2)), |s| s.lathe(&[(-0.03, 0.15, 0.8), (0.03, 0.15, 1.0), (0.031, 0.09, 0.8)], 8, IRON, 0.0, 0));
                fit.shard(v(0.0, 0.26, -d + out), v(0.0, 0.02, -d + out + 0.02), 0.045, 5, ACID);
                if d > 0.95 {
                    channel(fit, 0.44, d - out + 0.06, 0.09, ACID, 0.85);
                }
            }
        }
        // Brambles, arching out of the floor.
        "thorns" => {
            lay(fit, 0.02, 0.48, LEAVES, 0.9);
            for i in 0..6 {
                let a = i as f32 * 1.05 + r(i) * 0.7;
                let (from, to) = (round(a, 0.42, -0.03), round(a + 2.3 + r(10 + i), 0.40, -0.03));
                let high = 0.20 + 0.17 * r(20 + i);
                let arc: Vec<Vec3> = (0..=6).map(|k| k as f32 / 6.0).map(|t| from.lerp(to, t) + Vec3::Y * (high * (t * std::f32::consts::PI).sin())).collect();
                fit.tube(&arc, 0.034, 0.022, 5, VINE);
                for (k, p) in arc.iter().enumerate().skip(1).take(5) {
                    let out = round(a + k as f32 * 2.2, 0.09, 0.07);
                    fit.shard(*p, *p + out, 0.022, 4, RUST);
                }
            }
            // They have come out of the wall, and up it.
            if let Some(d) = wall {
                for i in 0..3 {
                    let x = (i as f32 - 1.0) * 0.30;
                    let steps = (d * 4.0).ceil() as usize + 1;
                    let mut way: Vec<Vec3> = (0..=steps)
                        .map(|k| k as f32 / steps as f32)
                        .map(|t| v(x * t + 0.09 * (t * 9.0 + x * 9.0).sin(), 0.05 + 0.10 * (t * 7.0 + x * 5.0).sin().abs(), -0.2 - (d - 0.26) * t))
                        .collect();
                    way.push(v(x * 1.2, 0.26, -d + 0.04));
                    way.push(v(x * 1.5, 0.48, -d + 0.03));
                    fit.tube(&way, 0.030, 0.018, 5, VINE);
                    for (k, p) in way.iter().enumerate().skip(1) {
                        fit.shard(*p, *p + round(k as f32 * 2.2 + x, 0.07, 0.07), 0.020, 4, RUST);
                    }
                }
            }
        }
        "lever" => {
            st.cuboid(Vec3::ZERO, v(0.60, 0.10, 0.44), stone, [0.5, 0.85]);
            st.cuboid(v(0.0, 0.10, 0.0), v(0.46, 0.18, 0.32), stone, [0.75, 1.0]);
            fit.quad([v(-0.18, 0.284, 0.05), v(0.18, 0.284, 0.05), v(0.18, 0.284, -0.05), v(-0.18, 0.284, -0.05)], DARK, [0.0, 0.0, 0.9, 0.3], [0.8; 4]);
            let lean = if on { 0.75 } else { -0.75f32 };
            let tip = v(lean.sin() * 0.56, 0.24 + lean.cos() * 0.56, 0.0);
            fit.tube(&[v(0.0, 0.24, 0.0), tip], 0.036, 0.030, 6, IRON);
            fit.bulb(tip - Vec3::Y * 0.07, 0.085, 0.16, if on { GOLD } else { RUST });
            for side in [-1.0f32, 1.0] {
                fit.cuboid(v(side * 0.21, 0.28, 0.0), v(0.05, 0.045, 0.22), BRASS, [0.8, 1.0]);
            }
            let lamp = if on { ACID } else { DARK };
            fit.quad([v(-0.07, 0.14, 0.164), v(0.07, 0.14, 0.164), v(0.07, 0.24, 0.164), v(-0.07, 0.24, 0.164)], lamp, [0.1, 0.1, 0.4, 0.4], [1.0; 4]);
        }
        "plate" => {
            for (x, z, a) in [(0.0, 0.43, 0.0), (0.43, 0.0, FRAC_PI_2), (0.0, -0.43, 0.0), (-0.43, 0.0, FRAC_PI_2)] {
                st.at(Transform::from_xyz(x, 0.0, z).with_rotation(Quat::from_rotation_y(a)), |s| s.cuboid(Vec3::ZERO, v(0.98, 0.07, 0.12), stone, [0.5, 0.85]));
            }
            let high = if on { 0.03 } else { 0.13 };
            st.cuboid(Vec3::ZERO, v(0.70, high, 0.70), stone, [0.4, 1.0]);
            lay(fit, high + 0.012, 0.30, EMBLEM, if on { 1.0 } else { 0.35 });
            for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                fit.bulb(v(x * 0.29, high, z * 0.29), 0.035, 0.03, if on { GOLD } else { IRON });
            }
        }
        "key" => {
            st.lathe(&[(0.0, 0.26, 0.5), (0.08, 0.26, 0.85), (0.10, 0.17, 0.8), (0.34, 0.15, 0.9), (0.36, 0.22, 1.0), (0.42, 0.22, 1.0)], 8, stone, 0.0, 0);
            let mut turning = Shape::default();
            key(&mut turning);
            m.turning = Some((turning, 0.62));
        }
        "pedestal" => {
            st.lathe(&[(0.0, 0.40, 0.5), (0.12, 0.40, 0.85), (0.14, 0.24, 0.8), (0.52, 0.20, 0.9), (0.56, 0.32, 1.0), (0.64, 0.34, 1.0)], 8, stone, 0.0, 0);
            fit.lathe_at(v(0.0, 0.64, 0.0), &[(0.0, 0.27, 0.8), (0.03, 0.27, 1.0), (0.031, 0.18, 0.6)], 8, BRASS, 0.0, 0);
            if on {
                let mut turning = Shape::default();
                key(&mut turning);
                m.turning = Some((turning, 0.86));
            } else {
                pool(fit, 0.674, 0.16, DARK, 1.0);
            }
        }
        "block" => {
            st.cuboid(Vec3::ZERO, v(0.94, 0.86, 0.94), stone, [0.45, 1.0]);
            for y in [0.04, 0.72] {
                fit.cuboid(v(0.0, y, 0.0), v(0.98, 0.10, 0.98), IRON, [0.7, 0.95]);
            }
            for side in 0..4 {
                fit.at(turned(0.0, side as f32 * FRAC_PI_2), |s| {
                    s.quad([v(-0.24, 0.19, 0.478), v(0.24, 0.19, 0.478), v(0.24, 0.67, 0.478), v(-0.24, 0.67, 0.478)], ARROW, [0.0, 0.0, 1.0, 1.0], [0.7; 4]);
                });
            }
            st.at(Transform::from_xyz(0.0, 0.825, 0.0), |s| s.cuboid(Vec3::ZERO, v(0.80, 0.05, 0.80), stone, [0.9, 1.0]));
        }
        // The three ways a passage is shut. They stand across x, and `face` turns them.
        "door" | "gate" | "mover" => {
            for side in [-1.0f32, 1.0] {
                st.cuboid(v(side * 0.46, 0.0, 0.0), v(0.16, 1.62, 0.34), stone, [0.45, 1.0]);
            }
            st.cuboid(v(0.0, 1.62, 0.0), v(1.10, 0.24, 0.38), stone, [0.9, 1.05]);
            match kind {
                "door" => {
                    // Open, it stands back against its post.
                    let hinge = Transform::from_xyz(-0.38, 0.0, 0.0).with_rotation(Quat::from_rotation_y(if on { -FRAC_PI_2 * 1.05 } else { 0.0 }));
                    fit.at(hinge, |s| {
                        s.cuboid(v(0.38, 0.0, 0.0), v(0.76, 1.60, 0.09), WOOD, [0.6, 1.0]);
                        for y in [0.24, 1.16] {
                            s.cuboid(v(0.38, y, 0.0), v(0.77, 0.12, 0.12), IRON, [0.8, 1.0]);
                        }
                        for z in [-1.0f32, 1.0] {
                            s.bulb(v(0.64, 0.72, z * 0.08), 0.05, 0.10, BRASS);
                        }
                    });
                }
                "gate" => {
                    let lift = if on { 1.18 } else { 0.0 };
                    let tall = 1.60 - lift;
                    for i in 0..5 {
                        let x = (i as f32 - 2.0) * 0.16;
                        fit.cuboid(v(x, lift + 0.06, 0.0), v(0.055, tall - 0.06, 0.055), IRON, [0.7, 1.0]);
                        fit.shard(v(x, lift + 0.08, 0.0), v(x, lift, 0.0), 0.034, 4, IRON);
                    }
                    for y in [0.30, 0.80, 1.30] {
                        if y > lift {
                            fit.cuboid(v(0.0, y, 0.0), v(0.76, 0.06, 0.075), RUST, [0.8, 1.0]);
                        }
                    }
                }
                _ => {
                    let high = if on { 0.08 } else { 1.60 };
                    st.cuboid(Vec3::ZERO, v(0.76, high, 0.24), stone, [0.55, 0.9]);
                    if !on {
                        for z in [-1.0f32, 1.0] {
                            fit.at(Transform::from_xyz(0.0, 0.85, z * 0.12).with_rotation(Quat::from_rotation_y(if z < 0.0 { std::f32::consts::PI } else { 0.0 })), |s| s.wheel(0.30, 0.05, 9, BRASS));
                        }
                    }
                }
            }
        }
        _ => lay(fit, 0.02, 0.42, SCUFFS, 1.0),
    }
    m
}

/// A trap or a puzzle piece, to be given its shape by [`build`].
#[derive(Component, Clone, PartialEq, Debug)]
pub(crate) struct Contraption {
    pub(crate) kind: String,
    /// At work: a lever thrown, a plate pressed, a way open.
    pub(crate) on: bool,
    /// A trap only guessed at: disturbed ground, and no more.
    pub(crate) faint: bool,
    pub(crate) seed: u32,
}

impl Contraption {
    pub(crate) fn new(kind: &str, id: &str, on: bool, faint: bool) -> Self {
        Self { kind: kind.to_string(), on, faint, seed: hash_pick(id, 4) as u32 }
    }
}

/// How far off a wall can be and still be the one a trap comes out of, in cells.
const REACH: i32 = 6;

/// Which way the nearest wall is from the middle of a cell, and how far off its face.
fn nearest_wall(at: Vec3, solid: impl Fn(IVec2) -> bool) -> Option<(IVec2, f32)> {
    let cell = IVec2::new(at.x.floor() as i32, at.z.floor() as i32);
    // The far side first, where a wall is seen from in front.
    let ways = [IVec2::NEG_Y, IVec2::NEG_X, IVec2::X, IVec2::Y];
    (1..=REACH).find_map(|k| ways.into_iter().find(|d| solid(cell + *d * k)).map(|d| (d, k as f32 - 0.5)))
}

/// What a [`Contraption`] was last built as, and on which look.
#[derive(Component)]
pub(crate) struct Built(Contraption, &'static str);

#[derive(Component)]
pub(crate) struct Turning(f32);

struct Ready {
    stone: Option<Handle<Mesh>>,
    fit: Option<Handle<Mesh>>,
    turning: Option<(Handle<Mesh>, f32)>,
}

#[derive(Resource, Default)]
pub(crate) struct ContraptionKit {
    /// By kind, whether it is at work, its number, and how many half cells off its wall is.
    ready: HashMap<(String, bool, u32, u32), Ready>,
    fittings: Handle<StandardMaterial>,
}

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<ContraptionKit>()
        .add_systems(Update, (refresh, build, turn).chain().run_if(in_state(crate::Screen::Overworld)));
    if std::env::var_os("MELD_PIECES").is_some() {
        app.add_systems(Update, show_all.run_if(in_state(crate::Screen::Overworld)));
    }
}

/// `MELD_PIECES=1`: every trap, and every puzzle piece at rest and at work, laid out round the
/// player once they are standing on a floor.
fn show_all(mut commands: Commands, scene: Res<DungeonSceneRes>, session: Res<crate::Session>, who: Query<(&crate::WorldEntity, &Transform)>, mut done: Local<bool>) {
    let Some((_, me)) = who.iter().find(|(we, _)| we.0 == session.player_id).filter(|_| scene.active && !*done) else { return };
    *done = true;
    let mut put = |kind: &str, on: bool, x: f32, z: f32| {
        let at = Vec3::new(me.translation.x.floor() + 0.5 + x, 0.0, me.translation.z.floor() + 0.5 + z);
        commands.spawn((Contraption::new(kind, kind, on, false), Transform::from_translation(at), Visibility::default()));
    };
    for (i, kind) in TRAPS.into_iter().chain([""]).enumerate() {
        put(kind, false, i as f32 * 1.6 - 4.8, 1.5);
    }
    for (i, kind) in PIECES.into_iter().enumerate() {
        put(kind, false, i as f32 * 1.4 - 4.9, -1.2);
        put(kind, true, i as f32 * 1.4 - 4.9, -3.2);
    }
}

/// Keep each as the server last said it was.
fn refresh(world: Res<crate::Overworld>, mut all: Query<(&crate::WorldEntity, &mut Contraption)>) {
    for (we, mut c) in &mut all {
        let Some(e) = world.entities.get(&we.0) else { continue };
        if (c.on, c.faint) != (e.opened, e.sensed.faint_trap) {
            (c.on, c.faint) = (e.opened, e.sensed.faint_trap);
        }
    }
}

/// How strongly what is lit shines.
const LIT: f32 = 2.2;

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn build(
    mut commands: Commands,
    scene: Res<DungeonSceneRes>,
    wa: Option<Res<WorldAssets>>,
    assets: Res<AssetServer>,
    mut kit: ResMut<ContraptionKit>,
    mut walls: ResMut<WallKit>,
    mut shop: Workshop,
    mut all: Query<(Entity, &Contraption, &mut Transform, Option<&Built>)>,
    solid: Res<crate::Overworld>,
) {
    let Some(wa) = wa else { return };
    if all.is_empty() {
        return;
    }
    // On a delve floor the walls see to it, and must be the ones to notice a change.
    if !scene.delve && resolve(scene.built_as()) != walls.stone().map(|s| s.0) {
        walls.build(scene.built_as(), &wa, &mut shop);
    }
    let Some((look, stone)) = walls.stone() else { return };
    if kit.ready.is_empty() {
        let picture = |n: &str| load_tiled(&assets, n);
        kit.fittings = shop.mats.add(StandardMaterial {
            base_color_texture: Some(picture("fx/contraptions.png")),
            emissive: LinearRgba::rgb(LIT, LIT, LIT),
            emissive_texture: Some(picture("fx/contraptions_glow.png")),
            alpha_mode: AlphaMode::Mask(0.5),
            perceptual_roughness: 0.8,
            reflectance: 0.3,
            ..default()
        });
    }
    let fittings = kit.fittings.clone();
    for (e, c, mut tf, was) in &mut all {
        if was.is_some_and(|b| b.0 == *c && b.1 == look) {
            continue;
        }
        let kind = if c.faint { "" } else { c.kind.as_str() };
        let wall = nearest_wall(tf.translation, |cell| stands(&solid, cell)).filter(|_| TRAPS.contains(&kind) && kind != "pit");
        let far = wall.map(|w| w.1);
        let ready = kit.ready.entry((kind.to_string(), c.on, c.seed, far.map_or(0, |d| (d * 2.0) as u32))).or_insert_with(|| {
            let m = make(kind, c.on, c.seed, far);
            let mut mesh = |s: &Shape| (!s.is_empty()).then(|| shop.meshes.add(s.mesh()));
            Ready { stone: mesh(&m.stone), fit: mesh(&m.fit), turning: m.turning.as_ref().and_then(|(s, y)| Some((mesh(s)?, *y))) }
        });
        tf.rotation = match c.kind.as_str() {
            "door" | "gate" | "mover" => across(&solid, tf.translation),
            "lever" | "block" | "plate" | "key" | "pedestal" => Quat::IDENTITY,
            _ => Quat::from_rotation_y(wall.map_or(c.seed as f32 * FRAC_PI_2, |(d, _)| (-d.x as f32).atan2(-d.y as f32))),
        };
        commands.entity(e).despawn_related::<Children>().insert(Built(c.clone(), look)).with_children(|p| {
            if let Some(mesh) = &ready.stone {
                p.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(stone.clone())));
            }
            if let Some(mesh) = &ready.fit {
                p.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(fittings.clone())));
            }
            if let Some((mesh, y)) = &ready.turning {
                p.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(fittings.clone()), Transform::from_xyz(0.0, *y, 0.0), Turning(*y)));
            }
        });
    }
}

/// Whether a wall stands on `cell`.
fn stands(world: &crate::Overworld, cell: IVec2) -> bool {
    let mid = cell.as_vec2() + Vec2::splat(0.5);
    world.entities.iter().any(|(id, e)| id.starts_with("dwall-") && (e.x - mid.x).abs() < 0.3 && (e.y - mid.y).abs() < 0.3)
}

/// Which way something shutting a passage stands: across whichever way has walls beside it.
fn across(world: &crate::Overworld, at: Vec3) -> Quat {
    let cell = IVec2::new(at.x.floor() as i32, at.z.floor() as i32);
    let walls = |way: IVec2| stands(world, cell + way) as u8 + stands(world, cell - way) as u8;
    Quat::from_rotation_y(if walls(IVec2::Y) > walls(IVec2::X) { FRAC_PI_2 } else { 0.0 })
}

fn turn(time: Res<Time>, mut q: Query<(&Turning, &mut Transform)>) {
    let t = time.elapsed_secs();
    for (what, mut tf) in &mut q {
        tf.rotation = Quat::from_rotation_y(t * 1.4);
        tf.translation.y = what.0 + 0.05 * (t * 2.1).sin();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(m: &Made) -> (Vec3, Vec3, usize) {
        let shapes = [Some(&m.stone), Some(&m.fit), m.turning.as_ref().map(|t| &t.0)];
        let (mut lo, mut hi, mut n) = (Vec3::MAX, Vec3::MIN, 0);
        for s in shapes.into_iter().flatten().filter(|s| !s.is_empty()) {
            let mesh = s.mesh();
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!() };
            for p in p {
                (lo, hi) = (lo.min(Vec3::from(*p)), hi.max(Vec3::from(*p)));
            }
            n += p.len() / 2;
        }
        (lo, hi, n)
    }

    #[test]
    fn traps_lie_low_and_everything_keeps_to_its_own_square() {
        for (kind, trap) in TRAPS.map(|k| (k, true)).into_iter().chain(PIECES.map(|k| (k, false))) {
            for on in [false, true] {
                for seed in 0..4 {
                    let (lo, hi, faces) = size(&make(kind, on, seed, None));
                    assert!(faces > 20 && faces < 2_000, "{kind} has {faces} triangles");
                    assert!(lo.x > -0.75 && lo.z > -0.85 && hi.x < 0.75 && hi.z < 0.85, "{kind} spreads from {lo} to {hi}");
                    assert!(!trap || hi.y < 0.5, "{kind} is a trap {} high", hi.y);
                }
            }
        }
    }

    #[test]
    fn every_trap_in_every_dungeon_has_a_shape_of_its_own() {
        let rest = size(&make("", false, 0, None)).2;
        for kind in TRAPS {
            assert!(size(&make(kind, false, 0, None)).2 > rest, "{kind} is drawn as disturbed ground");
        }
        for room in meld_proto::rooms::ROOMS {
            assert!(TRAPS.contains(&room.trap), "{} is rigged by {}, which has no shape", room.key, room.trap);
        }
    }

    #[test]
    fn a_puzzle_piece_at_work_does_not_look_as_it_did_at_rest() {
        for kind in PIECES.iter().filter(|k| !["key", "block"].contains(k)) {
            let (a, b) = (size(&make(kind, false, 0, None)), size(&make(kind, true, 0, None)));
            assert!(a.0 != b.0 || a.1 != b.1 || a.2 != b.2, "{kind}");
        }
    }

    #[test]
    fn a_trap_reaches_the_wall_it_comes_out_of_and_no_higher_than_a_low_one() {
        for kind in TRAPS.into_iter().filter(|k| *k != "pit") {
            for cells in 1..=REACH {
                let d = cells as f32 - 0.5;
                let (lo, hi, faces) = size(&make(kind, false, 1, Some(d)));
                assert!(lo.z < -d + 0.1 && lo.z > -d - 0.35, "{kind} {cells} off stops at {}", -lo.z);
                assert!(hi.y < crate::delve_walls::LOW + 0.03, "{kind} is {} high", hi.y);
                assert!(faces < 3_000, "{kind} has {faces} triangles");
            }
        }
    }

    #[test]
    fn the_wall_a_trap_belongs_to_is_the_nearest_and_the_far_one_when_two_are() {
        let at = Vec3::new(4.5, 0.0, 4.5);
        let walls = |cells: &'static [(i32, i32)]| nearest_wall(at, move |c| cells.contains(&(c.x, c.y)));
        assert_eq!(walls(&[(4, 1), (6, 4)]), Some((IVec2::X, 1.5)));
        assert_eq!(walls(&[(4, 6), (4, 2)]), Some((IVec2::NEG_Y, 1.5)));
        assert_eq!(walls(&[(5, 5), (4, 11)]), None);
    }
}

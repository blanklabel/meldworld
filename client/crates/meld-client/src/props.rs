//! What stands about to be used, as solid things (DG-83): what can be gathered, chests, what a
//! fallen creature leaves, a crafter's bench, and what players build. All of it is cut from
//! `fx/props.png`, which `scripts/make_prop_tiles.py` draws.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;
use meld_proto::enums::Insurance;

use crate::delve_air::roll;
use crate::delve_build::{tile, Shape, Tile};
use crate::overworld::hash_pick;
use crate::settle::Settled;
use crate::world_render::load_tiled;

const fn t(i: usize) -> Tile {
    tile(i, 0, 1)
}
const fn picture(i: usize) -> Tile {
    tile(i, 5, 1)
}

const BASALT: Tile = t(0);
const GRANITE: Tile = t(1);
const SANDSTONE: Tile = t(2);
const SHALE: Tile = t(3);
const RIME: Tile = t(4);
const BARK: Tile = t(5);
const RINGS: Tile = t(6);
const BOGWOOD: Tile = t(7);
const HEARTWOOD: Tile = t(8);
const REDSTONE: Tile = t(9);
const CINDER: Tile = t(10);
const PEATIRON: Tile = t(11);
const SALT: Tile = t(12);
const BLUE: Tile = t(13);
const COOLANT: Tile = t(14);
const RESIN: Tile = t(15);
const RUST: Tile = t(16);
const VERDIGRIS: Tile = t(17);
const BRASS: Tile = t(18);
const SOIL: Tile = t(19);
const GILT: Tile = t(20);
const THORN: Tile = t(21);
const BONE: Tile = t(22);
const EMBER: Tile = t(23);
const PLANKS: Tile = t(24);
const IRON: Tile = t(25);
const AZURE: Tile = t(26);
const SCARLET: Tile = t(27);
const GOLD: Tile = t(28);
const COINS: Tile = t(29);
const GLASS: Tile = t(30);
const BELLOWS: Tile = t(31);
const POST: Tile = t(32);
const RUNES: Tile = t(33);
const RUBY: Tile = t(34);
const DARK: Tile = t(35);
const PULP: Tile = t(36);
const ASH: Tile = t(37);
const STONE: Tile = t(38);
const SHOOT: Tile = t(39);
const BLOOM: Tile = picture(0);
const HERB: Tile = picture(1);
const FROND: Tile = picture(2);
const ROSE: Tile = picture(3);
const LEAVES: Tile = picture(4);
const PETALS: Tile = picture(5);
const LOCK: Tile = picture(6);
const CURL: Tile = picture(7);
const CHIPS: Tile = picture(8);
const TWIGS: Tile = picture(9);
const GRIT: Tile = picture(10);
const REEDS: Tile = picture(11);
const SPLINTERS: Tile = picture(12);

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

fn round(a: f32, far: f32, y: f32) -> Vec3 {
    v(a.sin() * far, y, a.cos() * far)
}

fn put(at: Vec3, turn: Quat) -> Transform {
    Transform::from_translation(at).with_rotation(turn)
}

fn yaw(a: f32) -> Quat {
    Quat::from_rotation_y(a)
}

/// A picture lying on the ground.
fn lay(s: &mut Shape, at: Vec3, half: f32, t: Tile) {
    s.quad([at + v(-half, 0.0, half), at + v(half, 0.0, half), at + v(half, 0.0, -half), at + v(-half, 0.0, -half)], t, [0.0, 0.0, 1.0, 1.0], [0.9; 4]);
}

/// A picture facing `out`, about its middle.
fn face(s: &mut Shape, at: Vec3, out: Vec3, half: f32, t: Tile) {
    s.at(put(at, Quat::from_rotation_arc(Vec3::Z, out.normalize())), |s| {
        s.quad([v(-half, -half, 0.0), v(half, -half, 0.0), v(half, half, 0.0), v(-half, half, 0.0)], t, [0.0, 0.0, 1.0, 1.0], [0.9, 0.9, 1.1, 1.1]);
    });
}

/// A growing thing: its picture standing on `foot`, twice, crossed.
fn sprig(s: &mut Shape, foot: Vec3, size: f32, t: Tile, turn: f32) {
    for a in [turn, turn + FRAC_PI_2] {
        s.at(put(foot, yaw(a)), |s| {
            let h = size * 0.5;
            s.quad([v(-h, 0.0, 0.0), v(h, 0.0, 0.0), v(h, size, 0.0), v(-h, size, 0.0)], t, [0.0, 0.0, 1.0, 1.0], [0.7, 0.7, 1.1, 1.1]);
        });
    }
}

/// The round end of a log, the whole of its picture across it.
fn sawn(s: &mut Shape, at: Vec3, out: Vec3, r: f32) {
    let (side, up) = (out.any_orthonormal_pair().0, out.any_orthonormal_pair().1);
    for k in 0..4 {
        let p = |i: usize| {
            let a = i as f32 / 8.0 * TAU;
            at + (side * a.cos() + up * a.sin()) * r
        };
        let uv = |i: usize| {
            let a = i as f32 / 8.0 * TAU;
            [0.5 + a.cos() * 0.48, 0.5 - a.sin() * 0.48]
        };
        let i = k * 2;
        s.cut([at, p(i), p(i + 1), p(i + 2)], RINGS, [[0.5, 0.5], uv(i), uv(i + 1), uv(i + 2)], [1.0; 4]);
    }
}

fn log(s: &mut Shape, from: Vec3, to: Vec3, r: f32, t: Tile) {
    s.tube(&[from, from.lerp(to, 0.5), to], r, r * 0.94, 8, t);
    let out = (to - from).normalize();
    sawn(s, from - out * 0.006, -out, r);
    sawn(s, to + out * 0.006, out, r * 0.94);
}

/// A heap of loose stuff, round and low.
fn mound(s: &mut Shape, r: f32, high: f32, t: Tile, seed: u32) {
    s.lathe(&[(0.0, r, 0.6), (high * 0.5, r * 0.78, 0.8), (high * 0.88, r * 0.42, 0.95), (high, 0.05, 1.05)], 9, t, 0.16, seed);
}

/// Crystals leaning out from a middle, the tallest in it.
fn crystals(s: &mut Shape, foot: Vec3, high: f32, thick: f32, n: u32, t: Tile, seed: u32) {
    s.shard(foot, foot + v(0.05, high, 0.0), thick, 6, t);
    for i in 0..n {
        let a = (i as f32 + 0.6 * roll(seed, i)) / n as f32 * TAU;
        let k = 0.42 + 0.32 * roll(seed, 20 + i);
        s.shard(foot + round(a, thick * 0.8, 0.0), foot + round(a, high * 0.44 * (1.3 - k * 0.6), high * k), thick * (0.55 + 0.3 * roll(seed, 40 + i)), 5, t);
    }
}

fn gem(s: &mut Shape, at: Vec3, r: f32, t: Tile) {
    s.lathe_at(at, &[(0.0, 0.01, 0.6), (r * 0.9, r, 0.9), (r * 1.3, r * 0.6, 1.25)], 6, t, 0.0, 0);
}

fn anvil(s: &mut Shape) {
    s.lathe(&[(0.0, 0.24, 0.6), (0.34, 0.21, 1.0)], 8, BARK, 0.06, 3);
    s.cuboid(v(0.0, 0.34, 0.0), v(0.26, 0.07, 0.20), IRON, [0.7, 0.8]);
    s.cuboid(v(0.0, 0.41, 0.0), v(0.14, 0.09, 0.12), IRON, [0.6, 0.8]);
    s.cuboid(v(0.0, 0.50, 0.0), v(0.44, 0.11, 0.20), IRON, [0.9, 1.25]);
    s.shard(v(0.20, 0.56, 0.0), v(0.46, 0.58, 0.0), 0.055, 5, IRON);
}

/// Something that can be gathered.
fn node(kind: &str, seed: u32) -> Option<Shape> {
    let r = |i: u32| roll(seed, i);
    let turn = r(90) * TAU;
    let mut made = Shape::default();
    let s = &mut made;
    match kind {
        "basalt_slab" => {
            let mut y = 0.0;
            for i in 0..5 {
                let high = 0.13 + 0.06 * r(i);
                s.at(put(v(0.06 * (r(10 + i) - 0.5), y, 0.06 * (r(20 + i) - 0.5)), yaw(turn + 0.22 * (r(30 + i) - 0.5))), |s| {
                    s.lathe(&[(0.0, 0.56 - 0.03 * i as f32, 0.55), (high * 0.86, 0.56 - 0.03 * i as f32, 0.95), (high, 0.52 - 0.03 * i as f32, 1.35)], 6, BASALT, 0.05, seed + i);
                });
                y += high;
            }
            s.at(put(round(turn + 0.9, 0.62, 0.02), yaw(turn) * Quat::from_rotation_x(0.9)), |s| s.lathe(&[(0.0, 0.32, 0.7), (0.10, 0.30, 1.2)], 6, BASALT, 0.05, seed));
            lay(s, v(0.0, 0.015, 0.0), 0.8, GRIT);
        }
        "river_granite" => {
            for (i, (a, far, size, y)) in [(0.0, 0.0, 0.40, 0.0), (0.6, 0.46, 0.28, 0.0), (2.4, 0.44, 0.31, 0.0), (4.3, 0.48, 0.25, 0.0), (5.4, 0.42, 0.20, 0.0), (1.4, 0.10, 0.27, 0.42), (3.6, 0.60, 0.14, 0.0)].into_iter().enumerate() {
                let i = i as u32;
                s.lathe_at(round(a + turn, far, y), &[(0.0, size * 0.75, 0.5), (size * 0.45, size, 0.85), (size * 0.95, size * 0.78, 1.1), (size * 1.15, size * 0.3, 1.25)], 8, GRANITE, 0.10, seed + i);
            }
        }
        "sun_sandstone" => {
            s.at(put(Vec3::ZERO, yaw(turn)), |s| {
                s.lathe(&[(0.0, 0.58, 0.6), (0.30, 0.52, 0.85), (0.34, 0.58, 0.9), (0.62, 0.50, 1.0), (0.66, 0.55, 1.05), (0.92, 0.46, 1.2)], 7, SANDSTONE, 0.12, seed);
            });
            s.rock(round(turn + 1.1, 0.62, 0.0), 0.24, 0.26, SANDSTONE, seed + 1);
            s.rock(round(turn + 2.0, 0.60, 0.0), 0.15, 0.15, SANDSTONE, seed + 2);
        }
        "peat_shale" => {
            let mut y = 0.0;
            for i in 0..9 {
                let high = 0.07 + 0.05 * r(i);
                let far = 0.60 - 0.035 * i as f32 + 0.05 * (r(10 + i) - 0.5);
                s.at(put(v(0.05 * (r(20 + i) - 0.5), y, 0.05 * (r(40 + i) - 0.5)), yaw(turn + i as f32 * 0.4)), |s| s.lathe(&[(0.0, far, 0.5), (high, far * 0.97, 1.05)], 7, SHALE, 0.13, seed + i));
                y += high;
            }
            for i in 0..3 {
                let a = turn + i as f32 * 1.7;
                s.at(put(round(a, 0.56, 0.02), yaw(a) * Quat::from_rotation_x(-0.75)), |s| s.cuboid(Vec3::ZERO, v(0.34, 0.42, 0.06), SHALE, [0.6, 1.1]));
            }
        }
        "rime_stone" => {
            for i in 0..5 {
                let a = turn + i as f32 / 5.0 * TAU;
                let size = 0.24 + 0.12 * r(i);
                s.rock(round(a, 0.38, 0.0), size, size * 1.35, RIME, seed + i);
            }
            s.rock(Vec3::ZERO, 0.36, 0.66, RIME, seed + 9);
            s.shard(round(turn, 0.16, 0.2), round(turn, 0.36, 1.02), 0.17, 5, RIME);
            lay(s, v(0.0, 0.015, 0.0), 0.75, SPLINTERS);
        }
        "heartoak_log" => {
            s.at(put(Vec3::ZERO, yaw(0.5 + 0.4 * (r(0) - 0.5))), |s| {
                for (row, n) in [3, 2, 1].into_iter().enumerate() {
                    for i in 0..n {
                        let x = (i as f32 - (n as f32 - 1.0) * 0.5) * 0.36;
                        let y = 0.18 + row as f32 * 0.31;
                        let off = 0.10 * (r((row * 4 + i) as u32) - 0.5);
                        log(s, v(x, y, -0.62 + off), v(x, y, 0.62 + off), 0.18, BARK);
                    }
                }
                for x in [-0.62, 0.62] {
                    s.cuboid(v(x, 0.0, 0.0), v(0.08, 0.46, 0.08), POST, [0.6, 1.1]);
                }
            });
            lay(s, v(0.1, 0.015, 0.68), 0.42, CHIPS);
        }
        "bog_root_timber" => {
            s.at(put(Vec3::ZERO, yaw(turn)), |s| {
                log(s, v(-0.6, 0.18, 0.18), v(0.6, 0.20, 0.10), 0.19, BOGWOOD);
                log(s, v(-0.5, 0.17, -0.26), v(0.62, 0.15, -0.20), 0.16, BOGWOOD);
                log(s, v(-0.42, 0.50, -0.10), v(0.55, 0.42, 0.06), 0.17, BOGWOOD);
                s.at(put(v(0.42, 0.05, 0.42), Quat::from_rotation_z(0.5) * Quat::from_rotation_x(-0.3)), |s| s.cuboid(Vec3::ZERO, v(0.20, 0.85, 0.09), PULP, [0.7, 1.1]));
                for i in 0..4 {
                    let a = 1.2 + i as f32 * 1.25;
                    s.tube(&[round(a, 0.35, 0.24), round(a + 0.2, 0.60, 0.26), round(a + 0.1, 0.80, 0.0)], 0.05, 0.02, 5, BOGWOOD);
                }
            });
            lay(s, v(0.0, 0.015, 0.0), 0.8, GRIT);
        }
        "heartoak_bark" => {
            s.at(put(Vec3::ZERO, yaw(turn * 0.2)), |s| {
                s.lathe(&[(0.0, 0.42, 0.55), (0.14, 0.33, 0.75), (0.72, 0.30, 1.05)], 9, HEARTWOOD, 0.05, seed);
                sawn(s, v(0.0, 0.725, 0.0), Vec3::Y, 0.31);
                for i in 0..5 {
                    let a = i as f32 / 5.0 * TAU + 0.4;
                    s.tube(&[round(a, 0.26, 0.16), round(a, 0.46, 0.08), round(a + 0.2, 0.64, 0.0)], 0.09, 0.03, 5, HEARTWOOD);
                }
                for (a, high, lean) in [(0.35, 0.62, 0.30), (-0.55, 0.50, 0.42), (1.3, 0.44, 0.5)] {
                    s.at(put(round(a, 0.31, 0.08), yaw(a) * Quat::from_rotation_x(lean)), |s| s.cuboid(Vec3::ZERO, v(0.17, high, 0.035), PULP, [0.7, 1.15]));
                }
            });
            lay(s, v(0.0, 0.015, 0.1), 0.62, CHIPS);
        }
        "dune_iron" => {
            for i in 0..4 {
                s.rock(round(turn + i as f32 * 1.6, 0.36, 0.0), 0.24 + 0.08 * r(i), 0.34 + 0.12 * r(10 + i), REDSTONE, seed + i);
            }
            s.lathe(&[(0.0, 0.38, 0.55), (0.42, 0.32, 0.9), (0.86, 0.13, 1.15), (0.96, 0.03, 1.25)], 6, REDSTONE, 0.18, seed);
            s.shard(round(turn + 0.8, 0.2, 0.1), round(turn + 0.8, 0.40, 0.72), 0.14, 5, REDSTONE);
        }
        "cinder_ore" => {
            s.lathe(&[(0.0, 0.48, 0.6), (0.35, 0.46, 0.85), (0.70, 0.32, 1.05), (0.86, 0.10, 1.2)], 7, CINDER, 0.12, seed);
            s.rock(round(turn, 0.52, 0.0), 0.22, 0.26, CINDER, seed + 1);
            s.rock(round(turn + 2.6, 0.50, 0.0), 0.17, 0.20, CINDER, seed + 2);
        }
        "peat_iron" => {
            mound(s, 0.72, 0.20, SOIL, seed);
            s.lathe_at(v(0.0, 0.10, 0.0), &[(0.0, 0.40, 0.6), (0.30, 0.42, 0.95), (0.55, 0.28, 1.2), (0.66, 0.08, 1.4)], 7, PEATIRON, 0.16, seed);
            for i in 0..3 {
                s.rock(round(turn + i as f32 * 2.0, 0.50, 0.05), 0.16 + 0.05 * r(i), 0.24, PEATIRON, seed + i);
            }
        }
        "rime_ore" => {
            s.lathe(&[(0.0, 0.52, 0.6), (0.16, 0.40, 1.0)], 7, RIME, 0.14, seed);
            crystals(s, v(0.0, 0.08, 0.0), 1.10, 0.18, 7, BLUE, seed);
        }
        "sun_salts" => {
            mound(s, 0.55, 0.14, SALT, seed);
            crystals(s, v(0.0, 0.05, 0.0), 1.02, 0.19, 6, SALT, seed);
        }
        "coolant_bloom" => {
            s.at(put(Vec3::ZERO, yaw(0.3 * (r(1) - 0.5))), |s| {
                let flange = |s: &mut Shape, at: Vec3, along: Vec3| s.tube(&[at - along * 0.05, at + along * 0.05], 0.26, 0.26, 8, VERDIGRIS);
                s.tube(&[v(-0.72, 0.24, 0.0), v(0.72, 0.24, 0.0)], 0.20, 0.20, 8, BRASS);
                s.tube(&[v(-0.18, 0.24, 0.0), v(-0.18, 0.92, 0.0)], 0.18, 0.18, 8, BRASS);
                flange(s, v(-0.66, 0.24, 0.0), Vec3::X);
                flange(s, v(0.66, 0.24, 0.0), Vec3::X);
                flange(s, v(-0.18, 0.88, 0.0), Vec3::Y);
                s.at(put(v(0.20, 0.34, 0.10), Quat::from_rotation_z(-0.45) * Quat::from_rotation_x(0.35)), |s| crystals(s, Vec3::ZERO, 0.85, 0.14, 7, COOLANT, seed));
            });
            lay(s, v(0.2, 0.015, 0.4), 0.45, SPLINTERS);
        }
        "brass_scrap" => {
            mound(s, 0.62, 0.22, RUST, seed);
            for i in 0..9 {
                let a = turn + i as f32 * 2.4;
                let tip = yaw(a) * Quat::from_rotation_x(0.25 + 0.7 * r(i)) * Quat::from_rotation_z(0.5 * (r(10 + i) - 0.5));
                let size = 0.32 + 0.16 * r(20 + i);
                s.at(put(round(a, 0.05 + 0.045 * i as f32, 0.46 - 0.04 * i as f32), tip), |s| s.cuboid(Vec3::ZERO, v(size, 0.035, size * 0.8), [RUST, VERDIGRIS, BRASS][i as usize % 3], [0.7, 1.05]));
            }
            s.at(put(v(0.30, 0.34, 0.34), yaw(0.4) * Quat::from_rotation_x(-0.5)), |s| s.wheel(0.26, 0.07, 9, BRASS));
        }
        "bone_iron" => {
            s.lathe(&[(0.0, 0.50, 0.55), (0.35, 0.56, 0.85), (0.72, 0.42, 1.1), (0.92, 0.14, 1.25)], 8, BONE, 0.12, seed);
            for i in 0..5 {
                let (a, y) = (turn + i as f32 * 1.3, 0.24 + 0.52 * r(i));
                let at = round(a, 0.50 - 0.22 * (y - 0.3).max(0.0), y);
                s.tube(&[at, at + round(a, 0.10, 0.10)], 0.03, 0.025, 5, PULP);
                s.lathe_at(at + round(a, 0.10, 0.09), &[(0.0, 0.10, 0.7), (0.05, 0.08, 1.0), (0.08, 0.02, 1.1)], 7, RESIN, 0.0, 0);
            }
        }
        "ember_ash" => {
            mound(s, 0.66, 0.46, ASH, seed);
            s.at(put(v(0.0, 0.16, 0.24), Quat::from_rotation_x(0.4)), |s| mound(s, 0.27, 0.24, EMBER, seed + 1));
            for i in 0..5 {
                let a = turn + i as f32 * 1.25;
                s.tube(&[round(a, 0.50, 0.02), round(a, 0.14, 0.52), round(a + 0.6, 0.12, 0.70)], 0.045, 0.015, 5, THORN);
            }
            for i in 0..2 {
                sprig(s, round(turn + 0.6 + i as f32 * 2.9, 0.46, 0.06), 0.40, TWIGS, r(i) * 3.0);
            }
        }
        "gilt_sand" => {
            mound(s, 0.76, 0.32, GILT, seed);
            for i in 0..5 {
                let a = turn + i as f32 * 1.26;
                s.tube(&[v(0.0, 0.70, 0.0), round(a, 0.26, 0.52), round(a, 0.52, 0.10)], 0.07, 0.03, 5, THORN);
                s.tube(&[v(0.0, 0.62, 0.0), round(a + 0.6, 0.14, 0.90), round(a + 0.8, 0.38, 1.04 + 0.1 * r(i)), round(a + 0.5, 0.42, 1.18)], 0.06, 0.012, 5, THORN);
            }
        }
        "bloom_herb" => {
            mound(s, 0.46, 0.14, SOIL, seed);
            for i in 0..4 {
                sprig(s, round(turn + i as f32 * 1.57, 0.20, 0.08), 0.52, HERB, r(i) * 3.0);
            }
            for i in 0..6 {
                let a = turn + i as f32 * 1.05;
                let top = round(a, if i == 0 { 0.04 } else { 0.32 }, 0.46 + 0.30 * r(10 + i) + if i == 0 { 0.24 } else { 0.0 });
                s.tube(&[round(a, 0.08, 0.1), top * v(0.6, 0.6, 0.6), top], 0.018, 0.014, 4, SHOOT);
                face(s, top + v(0.0, 0.02, 0.02), round(a, 0.45, 0.6) + v(0.0, 0.0, 0.55), 0.21, BLOOM);
            }
        }
        "frost_lichen" => {
            s.rock(Vec3::ZERO, 0.50, 0.24, RIME, seed);
            s.rock(round(turn + 2.0, 0.44, 0.0), 0.24, 0.17, RIME, seed + 1);
            s.rock(round(turn + 4.3, 0.46, 0.0), 0.19, 0.13, RIME, seed + 2);
            for i in 0..5 {
                sprig(s, round(turn + i as f32 * 1.26, if i == 0 { 0.0 } else { 0.24 }, 0.22), if i == 0 { 0.80 } else { 0.48 + 0.12 * r(i) }, FROND, r(10 + i) * 3.0);
            }
        }
        "pale_shoot" => {
            mound(s, 0.72, 0.28, SOIL, seed);
            for i in 0..6 {
                let (a, high) = (turn + i as f32 * 1.05, 0.42 + 0.45 * r(i));
                let top = round(a, 0.20 + 0.10 * r(10 + i), 0.18 + high);
                s.tube(&[round(a, 0.07, 0.18), round(a, 0.08, 0.18 + high * 0.6), top], 0.05, 0.028, 6, SHOOT);
                sprig(s, top - v(0.0, 0.10, 0.0), 0.34, CURL, a);
            }
            lay(s, v(0.0, 0.015, 0.0), 0.85, GRIT);
        }
        "rose_attar" => {
            lay(s, v(0.0, 0.02, 0.0), 0.78, PETALS);
            for i in 0..6 {
                let a = turn + i as f32 * 1.05;
                s.tube(&[round(a, 0.06, 0.0), round(a, 0.12, 0.36), round(a, 0.34, 0.74)], 0.032, 0.02, 5, THORN);
                sprig(s, round(a, 0.28, 0.42), 0.56, LEAVES, a);
            }
            sprig(s, v(0.0, 0.56, 0.0), 0.66, LEAVES, 0.4);
            for i in 0..11 {
                let (a, lift) = (turn + i as f32 * 2.4, 0.95 * (i as f32 + 0.5) / 11.0);
                let out = round(a, (1.0 - lift * lift).sqrt(), lift);
                let at = v(0.0, 0.66, 0.0) + out * v(0.46, 0.44, 0.46);
                face(s, at, out, 0.15, ROSE);
                face(s, at + out * 0.035, out, 0.09, ROSE);
            }
        }
        "bog_myrrh" => {
            s.at(put(Vec3::ZERO, yaw(0.6 * (r(0) - 0.5))), |s| {
                s.at(Transform::from_xyz(0.0, 0.012, 0.0), |s| s.lathe(&[(0.0, 0.62, 0.8), (0.02, 0.60, 0.95)], 11, RESIN, 0.10, seed));
                s.lathe(&[(0.0, 0.40, 0.5), (0.18, 0.26, 0.75), (0.62, 0.20, 0.95), (0.78, 0.22, 1.0)], 8, BOGWOOD, 0.10, seed);
                for (a, long, high) in [(1.35, 0.46, 1.30), (-1.3, 0.42, 1.18), (0.2, 0.12, 1.46)] {
                    s.tube(&[v(0.0, 0.66, 0.0), round(a, long * 0.55, 0.92), round(a, long, high)], 0.13, 0.045, 6, BOGWOOD);
                    s.tube(&[round(a, long, high + 0.03), round(a, long * 0.55, 0.99), v(0.0, 0.80, 0.0)], 0.03, 0.06, 5, RESIN);
                    s.shard(round(a, long * 0.95, high - 0.02), round(a, long * 0.95, high - 0.34), 0.035, 5, RESIN);
                }
                for a in [0.0, 0.9, -0.8] {
                    s.tube(&[round(a, 0.20, 0.72), round(a, 0.25, 0.30), round(a, 0.44, 0.02)], 0.035, 0.07, 5, RESIN);
                }
                for i in 0..5 {
                    let a = i as f32 * 1.26 + 0.5;
                    s.tube(&[round(a, 0.28, 0.14), round(a, 0.48, 0.07), round(a + 0.2, 0.68, 0.0)], 0.09, 0.03, 5, BOGWOOD);
                }
                sprig(s, v(-0.55, 0.0, 0.2), 0.42, REEDS, 0.3);
            });
        }
        _ => return None,
    }
    Some(made)
}

/// `tier` is what is in it ([`Insurance::chest_tier`]): the lid says whether a chest holds a piece
/// that outlives a defeat, or one that burns on the way home.
fn chest(tier: i32, open: bool) -> Shape {
    let (best, kept) = (tier >= Insurance::Ephemeral.chest_tier(), tier >= Insurance::Insured.chest_tier());
    let big = if best { 1.36 } else { 1.0 };
    let (skin, band) = if best { (SCARLET, GOLD) } else if kept { (AZURE, GOLD) } else { (PLANKS, IRON) };
    let (wide, deep, high) = (0.98, 0.62, 0.44);
    let mut made = Shape::default();
    made.at(Transform::from_scale(Vec3::splat(big)), |s| {
        for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            s.cuboid(v(x * (wide * 0.5 - 0.05), 0.0, z * (deep * 0.5 - 0.05)), v(0.13, 0.06, 0.13), band, [0.5, 0.7]);
        }
        let (y, thick) = (0.05, 0.06);
        for z in [-1.0, 1.0] {
            s.cuboid(v(0.0, y, z * (deep - thick) * 0.5), v(wide, high, thick), skin, [0.65, 1.0]);
        }
        for x in [-1.0, 1.0] {
            s.cuboid(v(x * (wide - thick) * 0.5, y, 0.0), v(thick, high, deep - thick * 2.0), skin, [0.65, 1.0]);
        }
        s.cuboid(v(0.0, y, 0.0), v(wide - 0.1, 0.05, deep - 0.1), DARK, [1.0, 1.4]);
        for x in [-0.36, 0.36] {
            s.cuboid(v(x, y - 0.01, 0.0), v(0.10, high + 0.015, deep + 0.05), band, [0.7, 1.1]);
        }
        s.cuboid(v(0.0, y + high - 0.07, 0.0), v(wide + 0.04, 0.07, deep + 0.04), band, [0.8, 1.15]);
        s.cuboid(v(0.0, y + high - 0.005, 0.0), v(wide - 0.14, 0.01, deep - 0.14), DARK, [1.0, 1.0]);
        let hinge = put(v(0.0, y + high, -deep * 0.5), Quat::from_rotation_x(if open { -1.9 } else { 0.0 }));
        s.at(hinge, |s| {
            let arc = |i: usize, r: f32| {
                let a = i as f32 / 6.0 * std::f32::consts::PI;
                v(0.0, a.sin() * r * 0.82, deep * 0.5 + a.cos() * r)
            };
            let mut vault = |r: f32, x0: f32, x1: f32, t: Tile| {
                for i in 0..6 {
                    let (a, b) = (arc(i, r), arc(i + 1, r));
                    let k = |i: usize| 0.8 + 0.42 * (i as f32 / 6.0 * std::f32::consts::PI).sin();
                    let (u0, u1) = (0.0, (x1 - x0).min(1.0));
                    s.quad([a + Vec3::X * x0, a + Vec3::X * x1, b + Vec3::X * x1, b + Vec3::X * x0], t, [u0, i as f32 / 6.0, u1, (i + 1) as f32 / 6.0], [k(i), k(i), k(i + 1), k(i + 1)]);
                }
                for (x, flip) in [(x0, false), (x1, true)] {
                    for i in 0..6 {
                        let (a, b, c) = (arc(i, r) + Vec3::X * x, arc(i + 1, r) + Vec3::X * x, v(x, 0.0, deep * 0.5));
                        s.quad(if flip { [a, c, c, b] } else { [c, a, b, c] }, t, [0.2, 0.2, 0.7, 0.7], [0.85; 4]);
                    }
                }
            };
            vault(deep * 0.5, -wide * 0.5, wide * 0.5, skin);
            for x in [-0.36, 0.36] {
                vault(deep * 0.5 + 0.025, x - 0.05, x + 0.05, band);
            }
            s.quad([v(-wide * 0.46, 0.004, deep * 0.95), v(-wide * 0.46, 0.004, 0.03), v(wide * 0.46, 0.004, 0.03), v(wide * 0.46, 0.004, deep * 0.95)], DARK, [0.0, 0.0, 1.0, 1.0], [1.3; 4]);
            s.cuboid(v(0.0, -0.10, deep + 0.015), v(0.22, 0.22, 0.05), band, [0.9, 1.2]);
            if !open {
                face(s, v(0.0, 0.01, deep + 0.046), Vec3::Z, 0.09, LOCK);
            }
        });
        if best {
            for x in [-1.0, 1.0] {
                gem(s, v(x * 0.19, y + 0.14, deep * 0.5 + 0.02), 0.05, RUBY);
            }
        }
    });
    made
}

/// What something that fell has left.
fn loot(seed: u32) -> Shape {
    let mut s = Shape::default();
    mound(&mut s, 0.44, 0.26, COINS, seed);
    for i in 0..6 {
        let a = i as f32 * 1.05 + roll(seed, i);
        s.lathe_at(round(a, 0.46 + 0.08 * roll(seed, 10 + i), 0.0), &[(0.0, 0.055, 0.8), (0.022, 0.055, 1.15)], 7, GOLD, 0.0, 0);
    }
    gem(&mut s, v(0.02, 0.22, 0.08), 0.085, RUBY);
    gem(&mut s, v(-0.20, 0.13, 0.16), 0.06, BLUE);
    s.lathe_at(v(0.20, 0.12, 0.10), &[(0.0, 0.06, 0.7), (0.02, 0.02, 0.8), (0.10, 0.02, 0.9), (0.14, 0.07, 1.0), (0.24, 0.085, 1.25)], 8, GOLD, 0.0, 0);
    s
}

/// A crafter's bench: a smith's forge or a Keeper's still.
fn bench(kind: &str) -> Shape {
    let mut made = Shape::default();
    let s = &mut made;
    if kind == "alembic" {
        s.cuboid(v(0.0, 0.0, -0.1), v(1.30, 0.10, 0.74), STONE, [0.6, 0.9]);
        for x in [-0.55, 0.55] {
            s.cuboid(v(x, 0.10, -0.1), v(0.12, 0.44, 0.60), PLANKS, [0.6, 0.9]);
        }
        s.cuboid(v(0.0, 0.54, -0.1), v(1.36, 0.08, 0.76), PLANKS, [0.8, 1.05]);
        s.lathe_at(v(-0.32, 0.62, -0.1), &[(0.0, 0.17, 0.6), (0.10, 0.17, 0.8)], 8, IRON, 0.0, 0);
        s.lathe_at(v(-0.32, 0.70, -0.1), &[(0.0, 0.12, 1.0), (0.05, 0.14, 1.0)], 8, EMBER, 0.0, 0);
        s.lathe_at(v(-0.32, 0.76, -0.1), &[(0.0, 0.14, 0.6), (0.10, 0.25, 0.8), (0.24, 0.25, 1.0), (0.38, 0.10, 1.15), (0.52, 0.08, 1.2)], 9, BRASS, 0.0, 0);
        s.tube(&[v(-0.32, 1.26, -0.1), v(-0.22, 1.40, -0.1), v(0.02, 1.36, -0.1), v(0.26, 1.12, -0.1), v(0.32, 0.98, -0.1)], 0.055, 0.035, 6, BRASS);
        s.lathe_at(v(0.34, 0.62, -0.1), &[(0.0, 0.12, 0.7), (0.08, 0.19, 0.9), (0.20, 0.17, 1.1), (0.30, 0.06, 1.2), (0.40, 0.07, 1.3)], 9, GLASS, 0.0, 0);
        for (x, r, t) in [(0.02, 0.055, RUBY), (0.12, 0.045, RESIN), (0.58, 0.05, BLUE)] {
            s.lathe_at(v(x, 0.62, 0.16), &[(0.0, r, 0.8), (0.10, r, 1.0), (0.13, r * 0.45, 1.1), (0.18, r * 0.5, 1.2)], 7, t, 0.0, 0);
        }
        sprig(s, v(-0.60, 0.62, 0.12), 0.30, HERB, 0.5);
        sprig(s, v(0.50, 0.10, 0.34), 0.34, LEAVES, 0.2);
        s.lathe_at(v(0.78, 0.0, 0.22), &[(0.0, 0.15, 0.6), (0.18, 0.19, 0.9), (0.32, 0.15, 1.1)], 9, POST, 0.0, 0);
        return made;
    }
    s.cuboid(v(-0.28, 0.0, -0.18), v(0.96, 0.56, 0.78), STONE, [0.55, 0.95]);
    s.cuboid(v(-0.28, 0.56, -0.18), v(1.04, 0.08, 0.86), BASALT, [0.8, 1.2]);
    s.at(Transform::from_xyz(-0.28, 0.63, -0.14), |s| mound(s, 0.36, 0.16, EMBER, 4));
    s.quad([v(-0.54, 0.10, 0.216), v(-0.02, 0.10, 0.216), v(-0.02, 0.42, 0.216), v(-0.54, 0.42, 0.216)], EMBER, [0.1, 0.1, 0.62, 0.42], [1.0; 4]);
    for x in [-0.70, 0.14] {
        s.cuboid(v(x, 0.64, -0.50), v(0.12, 0.62, 0.14), STONE, [0.7, 1.0]);
    }
    s.at(put(v(-0.28, 1.22, -0.34), yaw(std::f32::consts::FRAC_PI_4)), |s| s.lathe(&[(0.0, 0.68, 0.6), (0.10, 0.68, 0.8), (0.46, 0.24, 1.0), (1.0, 0.20, 1.1), (1.02, 0.25, 1.2), (1.12, 0.25, 1.2)], 4, RUST, 0.0, 0));
    s.at(put(v(-0.92, 0.34, -0.16), Quat::from_rotation_z(-0.12)), |s| {
        s.cuboid(v(0.0, 0.0, 0.0), v(0.36, 0.05, 0.36), PLANKS, [0.7, 0.9]);
        s.cuboid(v(0.0, 0.05, 0.0), v(0.30, 0.20, 0.30), BELLOWS, [0.6, 1.0]);
        s.cuboid(v(0.0, 0.25, 0.0), v(0.36, 0.05, 0.36), PLANKS, [0.9, 1.1]);
    });
    s.at(Transform::from_xyz(0.62, 0.0, 0.26), anvil);
    s.at(put(v(0.56, 0.61, 0.24), yaw(0.5)), |s| {
        s.tube(&[v(-0.05, 0.03, 0.0), v(0.30, 0.05, 0.06)], 0.022, 0.022, 5, PULP);
        s.cuboid(v(-0.08, 0.0, 0.0), v(0.10, 0.09, 0.17), IRON, [0.9, 1.3]);
    });
    s.lathe_at(v(0.62, 0.0, -0.44), &[(0.0, 0.18, 0.6), (0.20, 0.22, 0.85), (0.38, 0.19, 1.05)], 9, POST, 0.0, 0);
    s.lathe_at(v(0.62, 0.34, -0.44), &[(0.0, 0.17, 0.9), (0.01, 0.17, 1.0)], 9, BLUE, 0.0, 0);
    made
}

/// What a player has put up, `up` of the way to its full height.
fn building(made: &mut Shape, function: &str, up: f32) {
    made.at(Transform::from_scale(v(1.0, up, 1.0)), |s| if function == "anchor" { anchor(s) } else { palisade(s) });
}

/// A standing stone. It has to look as if it means to stay.
fn anchor(s: &mut Shape) {
    s.lathe(&[(0.0, 0.92, 0.5), (0.18, 0.90, 0.85), (0.20, 0.72, 0.95), (0.40, 0.68, 1.1)], 8, STONE, 0.03, 5);
    s.at(Transform::from_xyz(0.0, 0.40, 0.0), |s| {
        s.lathe(&[(0.0, 0.46, 0.65), (1.0, 0.42, 0.95), (2.0, 0.34, 1.1), (2.36, 0.10, 1.25)], 4, RUNES, 0.02, 9);
        s.lathe(&[(0.10, 0.52, 0.8), (0.24, 0.52, 1.1)], 4, GOLD, 0.0, 0);
        s.lathe(&[(1.62, 0.43, 0.8), (1.74, 0.42, 1.1)], 4, GOLD, 0.0, 0);
    });
    for i in 0..4 {
        let foot = round(i as f32 * FRAC_PI_2 + std::f32::consts::FRAC_PI_4, 0.80, 0.18);
        s.shard(foot, foot * v(1.05, 1.0, 1.05) + v(0.0, 0.52, 0.0), 0.10, 5, GLASS);
    }
}

/// A run of sharpened trunks, long enough to show which way it faces.
fn palisade(s: &mut Shape) {
    for i in 0..15 {
        let (x, r) = (i as f32 * 0.42 - 2.94, 0.19 + 0.03 * roll(7, i));
        let (high, z) = (1.72 + 0.26 * roll(8, i), 0.06 * (roll(9, i) - 0.5));
        s.lathe_at(v(x, 0.0, z), &[(0.0, r, 0.5), (0.9, r, 0.85), (high, r * 0.92, 1.05), (high + 0.34, 0.02, 1.3)], 7, POST, 0.05, i);
    }
    for (y, z) in [(0.52, 0.24), (1.30, 0.24), (0.90, -0.24)] {
        s.tube(&[v(-3.1, y, z), v(0.0, y + 0.03, z), v(3.1, y, z)], 0.075, 0.075, 6, BARK);
    }
    for x in [-2.1, 0.0, 2.1] {
        s.tube(&[v(x, 1.05, -0.22), v(x, 0.0, -0.92)], 0.08, 0.08, 6, BARK);
        for y in [0.52, 1.30] {
            s.cuboid(v(x, y - 0.10, 0.27), v(0.13, 0.20, 0.13), IRON, [0.8, 1.1]);
        }
    }
    for i in 0..5 {
        s.rock(v(i as f32 * 1.3 - 2.6, 0.0, 0.30), 0.20, 0.18, STONE, i);
    }
}

/// One of these, to be given its shape by [`raise`].
#[derive(Component, Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Prop {
    Node(String, u32),
    Chest(i32, bool),
    Loot(u32),
    Bench(String),
    /// What it is, and whether it is still going up.
    Building(String, bool),
}

impl Prop {
    pub(crate) fn node(kind: &str, id: &str) -> Self {
        Self::Node(kind.to_string(), hash_pick(id, 5) as u32)
    }

    pub(crate) fn loot(id: &str) -> Self {
        Self::Loot(hash_pick(id, 3) as u32)
    }

    fn make(&self) -> Shape {
        match self {
            Self::Node(kind, seed) => node(kind, *seed).unwrap_or_else(|| loot(*seed)),
            Self::Chest(tier, open) => chest(*tier, *open),
            Self::Loot(seed) => loot(*seed),
            Self::Bench(kind) => bench(kind),
            Self::Building(function, rising) => {
                let mut s = Shape::default();
                building(&mut s, function, if *rising { 0.45 } else { 1.0 });
                s
            }
        }
    }

    fn settled(&self) -> Settled {
        let (wide, lean) = match self {
            Self::Node(..) => (0.45, 0.7),
            Self::Chest(..) | Self::Loot(_) => (0.45, 1.0),
            Self::Bench(_) => (0.9, 0.5),
            Self::Building(..) => (1.0, 0.0),
        };
        Settled { turn: Quat::IDENTITY, wide, lean, deep: 0.0 }
    }

    /// What light it throws: where from, its color, and how strong.
    fn light(&self) -> Option<(Vec3, Color, f32)> {
        let warm = Color::srgb(1.0, 0.62, 0.28);
        match self {
            Self::Bench(kind) if kind == "alembic" => Some((v(0.2, 1.0, 0.5), Color::srgb(0.5, 1.0, 0.9), 26_000.0)),
            Self::Bench(_) => Some((v(-0.28, 1.0, 0.5), warm, 60_000.0)),
            Self::Building(f, false) if f == "anchor" => Some((v(0.0, 1.8, 0.9), Color::srgb(0.4, 0.95, 0.95), 60_000.0)),
            _ => None,
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct Stock {
    made: HashMap<Prop, Handle<Mesh>>,
    skin: Option<Handle<StandardMaterial>>,
}

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Stock>().add_systems(Update, (finish, raise).chain().after(crate::overworld::sync_overworld_sprites).run_if(in_state(crate::Screen::Overworld)));
    if std::env::var_os("MELD_PROPS").is_some() {
        app.add_systems(Update, show_all.run_if(in_state(crate::Screen::Overworld)));
    }
}

/// A building stands up once the server says it is done.
fn finish(world: Res<crate::Overworld>, mut all: Query<(&crate::WorldEntity, &mut Prop)>) {
    for (we, mut prop) in &mut all {
        if !matches!(&*prop, Prop::Building(_, true)) || world.entities.get(&we.0).is_none_or(|e| e.opened) {
            continue;
        }
        if let Prop::Building(_, rising) = &mut *prop {
            *rising = false;
        }
    }
}

/// A peak for the horizon, about two across and one high.
pub(crate) fn mountain(seed: u32) -> Mesh {
    let mut s = Shape::default();
    s.lathe(&[(0.0, 1.0, 0.7), (0.35, 0.74, 0.8), (0.72, 0.36, 0.95), (1.0, 0.05, 1.1)], 9, STONE, 0.30, seed * 17 + 5);
    s.at(Transform::from_xyz(0.7, 0.0, 0.2), |s| s.lathe(&[(0.0, 0.7, 0.7), (0.3, 0.45, 0.85), (0.62, 0.05, 1.0)], 8, STONE, 0.28, seed * 31 + 2));
    s.mesh()
}

/// How far across and how high [`volcano`] is, before it is scaled up for the horizon.
const VOLCANO: (f32, f32) = (4.0, 7.0);

/// A volcano for the horizon, its crater open and lava running down it. Its foot goes well below
/// zero, so that ground lower than the player's never shows under it.
pub(crate) fn volcano(seed: u32) -> Mesh {
    let mut s = Shape::default();
    let side = |y: f32| 0.95 + (VOLCANO.0 - 0.95) * (1.0 - y / VOLCANO.1).powf(1.6);
    let mut rings: Vec<(f32, f32, f32)> = vec![(-1.8, 5.4, 0.7), (-0.9, 4.7, 0.75)];
    rings.extend((0..=10).map(|i| i as f32 * 0.7).map(|y| (y, side(y), 0.8 + 0.05 * y)));
    rings.push((VOLCANO.1 - 0.35, 0.66, 0.5));
    s.lathe(&rings, 14, ASH, 0.09, seed * 13 + 1);
    s.lathe(&[(VOLCANO.1 - 0.6, 0.8, 1.0), (VOLCANO.1 - 0.22, 0.72, 1.2)], 10, EMBER, 0.04, seed);
    for i in 0..5 {
        let (turn, down) = ((i as f32 + 0.7 * roll(seed, i)) * TAU / 5.0, 2.0 + 4.0 * roll(seed, 10 + i));
        let path: Vec<Vec3> = (0..=6)
            .map(|k| {
                let y = VOLCANO.1 - down * k as f32 / 6.0;
                round(turn + 0.22 * (roll(seed + i, 20 + k) - 0.5), side(y) - 0.04, y)
            })
            .collect();
        s.tube(&path, 0.27, 0.03, 5, EMBER);
    }
    s.mesh()
}

pub(crate) fn far_rock(assets: &AssetServer) -> StandardMaterial {
    StandardMaterial {
        base_color_texture: Some(load_tiled(assets, "fx/props.png")),
        emissive: LinearRgba::rgb(LIT, LIT, LIT),
        emissive_texture: Some(load_tiled(assets, "fx/props_glow.png")),
        double_sided: true,
        cull_mode: None,
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        ..default()
    }
}

/// How strongly what is lit shines.
const LIT: f32 = 1.8;

fn raise(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut stock: ResMut<Stock>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut new: Query<(Entity, &Prop, &mut Transform), Changed<Prop>>,
) {
    for (e, prop, mut at) in &mut new {
        let skin = stock
            .skin
            .get_or_insert_with(|| {
                mats.add(StandardMaterial {
                    base_color_texture: Some(load_tiled(&assets, "fx/props.png")),
                    emissive: LinearRgba::rgb(LIT, LIT, LIT),
                    emissive_texture: Some(load_tiled(&assets, "fx/props_glow.png")),
                    alpha_mode: AlphaMode::Mask(0.5),
                    perceptual_roughness: 0.85,
                    reflectance: 0.25,
                    double_sided: true,
                    cull_mode: None,
                    ..default()
                })
            })
            .clone();
        let mesh = stock.made.entry(prop.clone()).or_insert_with(|| meshes.add(prop.make().mesh())).clone();
        let settled = prop.settled();
        settled.set(&mut at);
        // It may be picked up in the frame it is drawn.
        let mut it = commands.entity(e);
        it.try_insert((settled, Mesh3d(mesh), MeshMaterial3d(skin)));
        if let Some((at, color, intensity)) = prop.light() {
            it.queue_silenced(move |mut it: EntityWorldMut| {
                it.with_child((PointLight { color, intensity, range: 9.0, shadow_maps_enabled: false, ..default() }, Transform::from_translation(at)));
            });
        }
    }
}

/// Everything there is, in the order [`show_all`] lays it out.
fn all() -> Vec<Prop> {
    use meld_proto::materials::MaterialClass::{Ore, Reagent, Stone, Wood};
    let gathered = meld_proto::materials::MATERIALS.iter().filter(|m| matches!(m.class, Reagent | Ore | Wood | Stone));
    let chests = [(0, false), (1, false), (3, false), (0, true), (1, true), (3, true)].map(|(t, open)| Prop::Chest(t, open));
    let benches = ["forge", "alembic"].map(|k| Prop::Bench(k.to_string()));
    let built = meld_proto::structures::STRUCTURES.iter().map(|s| Prop::Building(s.key.to_string(), false));
    gathered.map(|m| Prop::Node(m.key.to_string(), 1)).chain(chests).chain([Prop::Loot(0)]).chain(benches).chain(built).collect()
}

/// `MELD_PROPS=1`: one of everything, laid out in rows in front of the player.
fn show_all(mut commands: Commands, session: Res<crate::Session>, terrain: Res<crate::Terrain>, who: Query<(&crate::WorldEntity, &Transform)>, mut done: Local<bool>) {
    let Some((_, me)) = who.iter().find(|(we, _)| we.0 == session.player_id).filter(|_| !*done && !terrain.sections.is_empty()) else { return };
    *done = true;
    for (i, prop) in all().into_iter().enumerate() {
        let (x, z) = ((i % 8) as f32 * 2.1 - 7.35, 3.0 - (i / 8) as f32 * 2.3);
        let (x, z) = if matches!(prop, Prop::Building(..)) { (x * 1.6, z - 1.5) } else { (x, z) };
        let (x, z) = (me.translation.x + x, me.translation.z + z);
        commands.spawn((prop, Transform::from_xyz(x, crate::world_render::terrain_height(x, z), z), Visibility::default()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_that_can_be_gathered_has_a_shape_of_its_own() {
        for p in all() {
            if let Prop::Node(kind, _) = &p {
                assert!(node(kind, 0).is_some(), "nothing draws {kind}");
            }
        }
    }

    #[test]
    fn a_prop_stands_on_the_ground_keeps_to_its_place_and_is_cheap() {
        for p in all() {
            for seed in 0..5 {
                let p = if let Prop::Node(kind, _) = &p { Prop::Node(kind.clone(), seed) } else { p.clone() };
                let made = p.make();
                let at = |i: usize| made.corners().iter().map(move |c| c[i]);
                let (low, high) = (at(1).fold(f32::MAX, f32::min), at(1).fold(0.0, f32::max));
                let wide = at(0).chain(at(2)).fold(0.0f32, |m, x| m.max(x.abs()));
                assert!((-0.45..0.03).contains(&low), "{p:?} starts at {low}");
                let (tallest, widest) = match &p {
                    Prop::Building(..) => (2.9, 3.2),
                    Prop::Bench(_) => (2.5, 1.25),
                    _ => (1.6, 1.15),
                };
                assert!((0.3..tallest).contains(&high), "{p:?} is {high} high");
                assert!(wide < widest, "{p:?} reaches {wide}");
                assert!(made.corners().len() / 2 < 4000, "{p:?} is {} triangles", made.corners().len() / 2);
            }
        }
    }

    #[test]
    fn no_two_buildings_look_alike() {
        let built: Vec<_> = all().into_iter().filter(|p| matches!(p, Prop::Building(..))).map(|p| p.make().corners().to_vec()).collect();
        for (i, a) in built.iter().enumerate() {
            assert!(!built[..i].contains(a), "building {i} looks like one before it");
        }
    }

    #[test]
    fn a_chest_says_what_is_in_it_and_whether_it_has_been_opened() {
        let look = |p: Prop| p.make().corners().to_vec();
        assert_ne!(look(Prop::Chest(0, false)), look(Prop::Chest(0, true)));
        assert_ne!(look(Prop::Chest(1, false)), look(Prop::Chest(3, false)));
    }

    #[test]
    fn the_tiles_are_the_ones_the_script_draws() {
        let script = include_str!("../../../scripts/make_prop_tiles.py");
        let (materials, pictures) = script.split_once("MATERIALS = [").unwrap().1.split_once("PICTURES = [").unwrap();
        let named = |part: &str| part.split("(\"").skip(1).map(|s| s.split('"').next().unwrap().to_string()).collect::<Vec<_>>();
        let here = include_str!("props.rs");
        for (list, call) in [(named(materials), "t"), (named(pictures), "picture")] {
            for (i, name) in list.iter().enumerate() {
                assert!(here.contains(&format!("const {name}: Tile = {call}({i});")), "{name} is not tile {i} here");
            }
        }
    }
}

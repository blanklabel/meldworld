//! What stands and grows in the open world (DG-78): rocks, spires, roots and wrecks in place of
//! an obstacle, and the grass, flowers and rubble at your feet. Everything is cut from the sheet
//! `make_wild_tiles.py` draws for its biome, a tile to a world unit. Trees are [`crate::trees`]'s.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::delve_air::roll;
use crate::delve_build::{tile, Shape, Tile};
use crate::settle::Settled;
use crate::world_render::{biome_at_world, drawn_height, nothing_grows_here, region_epoch, terrain_epoch, Outdoors};

/// Rock, bark or iron, two units high.
const fn face(i: usize) -> Tile {
    tile(i, 0, 2)
}
const fn stuff(i: usize) -> Tile {
    tile(i, 2, 1)
}
const fn tall(i: usize) -> Tile {
    tile(i, 4, 2)
}
const fn small(i: usize) -> Tile {
    tile(i, 6, 1)
}

/// The biomes with a sheet of their own. The others wear the first.
pub(crate) const BIOMES: [&str; 10] = [
    "forest", "desert", "ashfall", "tundra", "mire", "amber_wood", "seized_engine", "nestiphian_cradle", "hearth_plains",
    "seraphic_oubliette",
];

/// How big each is built, and how many there are of each size. An obstacle takes the nearest
/// size and stretches the little that is left, so its pixels stay the size of a sprite's.
const SIZES: [f32; 4] = [1.2, 1.65, 2.1, 2.55];
const EACH: u32 = 2;

const fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

fn round(a: f32, far: f32, y: f32) -> Vec3 {
    v(a.cos() * far, y, a.sin() * far)
}

/// A mass of rock: rings of `(height, radius)` as shares of `high` and `r`, thrown about in
/// lumps that run all the way up it. What is nearly flat wears `top`.
struct Crag<'a> {
    r: f32,
    high: f32,
    rings: &'a [(f32, f32)],
    side: Tile,
    top: Tile,
    lump: f32,
    seed: u32,
}

impl Crag<'_> {
    fn add(&self, s: &mut Shape, foot: Vec3) {
        let sides = ((TAU * self.r / 0.75).round() as u32).clamp(6, 22);
        let sway = |a: f32, y: f32| {
            (1..5).map(|n| {
                let k = roll(self.seed, n) * TAU + y * (roll(self.seed, n + 10) - 0.5) * 2.4;
                (a * (n + 1) as f32 + k).sin() * (0.35 + roll(self.seed, n + 20)) / n as f32
            }).sum::<f32>() * self.lump
        };
        let at = |i: usize, k: u32| {
            let (y, far) = self.rings[i];
            let a = (k % sides) as f32 / sides as f32 * TAU;
            let chip = (roll(self.seed ^ (i as u32 * 977 + 31), k % sides) - 0.5) * 0.7 * self.lump;
            let lift = if i == 0 { 0.0 } else { (roll(self.seed ^ (i as u32 * 571 + 7), k % sides) - 0.5) * self.lump * self.high * 0.22 };
            foot + round(a, self.r * far * (1.0 + sway(a, y) + chip), self.high * y + lift)
        };
        let shade = |p: Vec3| 0.66 + 0.40 * ((p.y - foot.y) / self.high.max(0.8)).clamp(0.0, 1.0);
        let mut down = 0.0;
        for i in (1..self.rings.len()).rev() {
            let long = at(i, 0).distance(at(i - 1, 0)).clamp(0.05, self.side.high * 0.5);
            if down + long > self.side.high {
                // Only the first length has the grass or the snow of the top on it.
                down = self.side.high * 0.5;
            }
            let mut across = 0.0;
            for k in 0..sides {
                let p = [at(i - 1, k + 1), at(i - 1, k), at(i, k), at(i, k + 1)];
                let n = (p[1] - p[0]).cross(p[3] - p[0]).normalize_or(Vec3::Y);
                let wide = p[0].distance(p[1]).max(p[2].distance(p[3])).min(1.0);
                if across + wide > 1.0 {
                    across = 0.0;
                }
                let lit = p.map(shade);
                if n.y > 0.62 {
                    let (u, w) = (roll(self.seed, k + 60) * (1.0 - wide), roll(self.seed, k + 90) * (1.0 - long.min(1.0)));
                    s.quad(p, self.top, [u, w, u + wide, w + long.min(1.0)], lit.map(|l| l * 1.06));
                } else {
                    s.quad(p, self.side, [across, down, across + wide, down + long], lit);
                }
                across += wide;
            }
            down += long;
        }
        let last = self.rings.len() - 1;
        let mid = foot + v(0.0, self.high * self.rings[last].0 + self.lump * self.high * 0.10, 0.0);
        for k in 0..sides {
            let (a, b) = (at(last, k), at(last, k + 1));
            let uv = |p: Vec3| (0.5 + (p - foot).x * 0.45).clamp(0.0, 1.0);
            let far = a.distance(mid).min(1.0);
            s.quad([b, a, mid, mid], self.top, [uv(b), 1.0 - far, uv(a), 1.0], [shade(b), shade(a), 1.08, 1.08]);
        }
    }
}

const SLAB: &[(f32, f32)] = &[(-0.35, 1.0), (0.0, 1.0), (0.80, 0.94), (1.0, 0.74)];
const MOUND: &[(f32, f32)] = &[(-0.25, 1.12), (0.0, 1.04), (0.45, 0.80), (0.80, 0.50), (0.97, 0.22)];
const HOODOO: &[(f32, f32)] = &[(-0.1, 1.0), (0.10, 0.86), (0.24, 0.62), (0.38, 0.50), (0.44, 0.66), (0.56, 0.58), (0.66, 0.40), (0.74, 0.62), (0.90, 0.66), (1.0, 0.44)];

/// A boulder: a lump with flats struck off it. What lies nearly level wears `top`.
struct Rock {
    r: f32,
    high: f32,
    side: Tile,
    top: Tile,
    seed: u32,
}

impl Rock {
    fn add(&self, s: &mut Shape, foot: Vec3) {
        let sides = ((TAU * self.r / 0.55).round() as u32).clamp(8, 26);
        let rows = ((self.high * 1.9 / 0.55).round() as u32).clamp(4, 9);
        let struck: Vec<(Vec3, f32)> = (0..11).map(|i| {
            let a = i as f32 * 2.4 + roll(self.seed, i) * 1.1;
            let up = [0.9, 0.15, 0.45, -0.05, 0.3, 0.65, 0.05, 0.5, 0.2, 3.4, 0.35][i as usize] + 0.25 * roll(self.seed, i + 20);
            (round(a, 1.0, up).normalize(), if i == 9 { 0.70 } else { 0.68 + 0.24 * roll(self.seed, i + 40) })
        }).collect();
        let at = |row: u32, k: u32| {
            let up = (row as f32 / rows as f32 * 1.22 - 0.22) * PI * 0.5;
            let d = round((k % sides) as f32 / sides as f32 * TAU, up.cos(), up.sin());
            let far = struck.iter().fold(1.0f32, |far, (n, off)| {
                let toward = n.dot(d);
                if toward > 0.05 { far.min(off / toward) } else { far }
            });
            let chip = 1.0 + 0.05 * (roll(self.seed ^ (row * 313 + 5), k % sides) - 0.5);
            // It leans on one side, or it would be a dome.
            let p = d * far * chip * v(self.r * 1.12, self.high * 1.12, self.r * 1.12);
            foot + p + v(p.y * 0.16, 0.0, p.y * 0.08)
        };
        let shade = |p: Vec3| 0.58 + 0.48 * ((p.y - foot.y) / self.high.max(0.7)).clamp(0.0, 1.0);
        let mut down = 0.0;
        for row in (0..rows).rev() {
            let long = at(row, 0).distance(at(row + 1, 0)).clamp(0.08, 1.0);
            if down + long > self.side.high {
                // Only the first length has the grass or the snow of the top on it.
                down = self.side.high * 0.5;
            }
            for k in 0..sides {
                let p = [at(row, k + 1), at(row, k), at(row + 1, k), at(row + 1, k + 1)];
                let n = (p[1] - p[0]).cross(p[3] - p[0]) + (p[3] - p[2]).cross(p[1] - p[2]);
                let lit = p.map(shade);
                let wide = TAU * self.r / sides as f32;
                let u = (k as f32 * wide).rem_euclid(1.0).min(1.0 - wide.min(1.0));
                let (u, w) = (u, u + wide.min(1.0));
                if n.normalize_or(Vec3::Y).y > 0.70 {
                    s.quad(p, self.top, [u, 0.0, w, long], lit.map(|l| l * 1.05));
                } else {
                    s.quad(p, self.side, [u, down, w, down + long], lit);
                }
            }
            down += long;
        }
    }
}

/// A flat round of something, such as a pool.
fn disc(s: &mut Shape, mid: Vec3, r: f32, t: Tile, shade: f32) {
    let steps = (r / 0.9).ceil() as u32;
    for i in 0..steps {
        let (a, b) = (r * i as f32 / steps as f32, r * (i + 1) as f32 / steps as f32);
        let sides = ((TAU * b / 0.9).ceil() as u32).max(6);
        for k in 0..sides {
            let on = |k: u32, far: f32| mid + round(k as f32 / sides as f32 * TAU, far, 0.0);
            let (wide, long) = ((TAU * b / sides as f32).min(1.0), (b - a).min(1.0));
            s.quad([on(k + 1, b), on(k, b), on(k, a), on(k + 1, a)], t, [0.0, 0.0, wide, long], [shade; 4]);
        }
    }
}

/// A picture crossed with itself, turned by `turn`.
fn sprig(s: &mut Shape, foot: Vec3, size: f32, t: Tile, turn: f32) {
    s.lit_from_above(|s| {
        for a in [turn, turn + PI * 0.5] {
            s.card(foot, round(a, size, 0.0), Vec3::Y * size * t.high, t, [0.62, 1.10]);
        }
    });
}

/// Plants round the foot of something.
fn skirt(s: &mut Shape, r: f32, n: u32, of: &[Tile], seed: u32) {
    for i in 0..n {
        let a = (i as f32 + roll(seed, i + 300)) / n as f32 * TAU;
        let t = of[(roll(seed, i + 320) * of.len() as f32) as usize % of.len()];
        sprig(s, round(a, r * (1.0 + 0.16 * roll(seed, i + 340)), -0.04), 0.75 + 0.3 * roll(seed, i + 360), t, a);
    }
}

fn mushroom(s: &mut Shape, foot: Vec3, high: f32, r: f32, [stem, cap, under]: [Tile; 3], seed: u32) {
    let lean = round(roll(seed, 1) * TAU, high * 0.14, 0.0);
    s.tube(&[foot - Vec3::Y * 0.2, foot + lean * 0.3 + Vec3::Y * high * 0.5, foot + lean + Vec3::Y * high], r * 0.30, r * 0.20, 8, stem);
    s.at(Transform::from_translation(foot + lean + Vec3::Y * high * 0.92), |s| {
        s.lathe(&[(0.06, r * 0.18, 0.5), (0.0, r * 0.98, 0.85)], 12, under, 0.0, 0);
        s.lathe(&[(0.0, r, 0.72), (r * 0.26, r * 0.90, 0.95), (r * 0.48, r * 0.60, 1.08), (r * 0.60, r * 0.22, 1.15), (r * 0.62, 0.0, 1.2)], 12, cap, 0.05, seed);
    });
}

/// Spikes standing out of one place, the tallest in the middle.
fn cluster(s: &mut Shape, r: f32, high: f32, n: u32, thick: f32, of: &[Tile], seed: u32) {
    for i in 0..n {
        let a = i as f32 * 2.4 + roll(seed, i) * 0.7;
        let far = (i as f32 / n as f32).sqrt();
        let long = high * (1.0 - 0.62 * far) * (0.8 + 0.35 * roll(seed, i + 20));
        let foot = round(a, r * 0.72 * far, -0.25);
        let lean = round(a, 0.12 + 0.55 * far, 0.0);
        let t = of[(roll(seed, i + 40) * of.len() as f32) as usize % of.len()];
        s.shard(foot, foot + (Vec3::Y + lean).normalize() * long, thick * (0.7 + 0.6 * roll(seed, i + 60)) * (1.1 - 0.5 * far), 6, t);
    }
}

/// Roots that rise from a ring of the ground, wind round each other and end in the air.
fn roots(s: &mut Shape, r: f32, high: f32, n: u32, thick: f32, t: Tile, seed: u32) {
    let crook = round(roll(seed, 90) * TAU, r * 0.35, 0.0);
    for i in 0..n {
        let a = (i as f32 + roll(seed, i) * 0.8) / n as f32 * TAU;
        let up = high * (0.55 + 0.6 * roll(seed, i + 10));
        let wind = 1.2 + 1.6 * roll(seed, i + 20);
        let path: Vec<Vec3> = (0..=9).map(|k| {
            let u = k as f32 / 9.0;
            let far = r * (1.0 - u).powf(1.7) * (0.8 + 0.2 * roll(seed, i + 30)) + thick * 1.1 * (1.0 - 0.4 * u);
            let knee = 0.28 * high * (u * PI * 1.6).sin().max(0.0) * (1.0 - u);
            round(a + wind * u, far, up * u.powf(1.25) + knee - 0.22 * (1.0 - u).powi(3)) + crook * u * u
        }).collect();
        s.tube(&path, thick, thick * 0.30, 7, t);
    }
}

type Build = fn(&mut Shape, f32, u32);

/// What stands in `biome` where the world has an obstacle of `kind`, about `r` wide.
fn build(biome: &str, kind: &str) -> Option<Build> {
    Some(match (biome, kind) {
        ("forest", "boulder") => |s, r, seed| {
            let over = seed.is_multiple_of(2);
            Rock { r: r * 0.95, high: r * 1.05, side: face(if over { 1 } else { 0 }), top: stuff(0), seed }.add(s, Vec3::ZERO);
            let by = round(roll(seed, 80) * TAU, r * 0.95, 0.0);
            Rock { r: r * 0.40, high: r * 0.45, side: face(3), top: stuff(0), seed: seed + 1 }.add(s, by);
            skirt(s, r * 0.98, 5, &[small(0), small(2), small(1), small(4)], seed);
        },
        ("desert", "dune") => |s, r, seed| {
            Crag { r: r * 1.08, high: r * 0.46, rings: MOUND, side: stuff(1), top: stuff(1), lump: 0.10, seed }.add(s, Vec3::ZERO);
            if seed.is_multiple_of(2) {
                // The ribs of something it has nearly covered.
                for i in 0..4 {
                    let x = (i as f32 - 1.5) * r * 0.32;
                    for side in [-1.0, 1.0] {
                        let path: Vec<Vec3> = (0..=6).map(|k| {
                            let u = k as f32 / 6.0;
                            v(x + 0.1 * u, r * (0.16 + 0.85 * (u * 1.7).sin()), side * r * (0.46 * (1.0 - u * u) + 0.04))
                        }).collect();
                        s.tube(&path, 0.11, 0.05, 6, stuff(2));
                    }
                }
            } else {
                skirt(s, r * 0.7, 4, &[small(0), small(1), small(2)], seed);
            }
        },
        ("desert", "rock_spire") => |s, r, seed| {
            Crag { r: r * 0.86, high: 1.7 + r * 1.15, rings: HOODOO, side: face(seed as usize % 2), top: stuff(0), lump: 0.10, seed }.add(s, Vec3::ZERO);
            for i in 0..2 {
                let a = roll(seed, i + 80) * TAU;
                Crag { r: r * 0.36, high: r * (0.5 + 0.5 * roll(seed, i + 84)), rings: SLAB, side: face(2), top: stuff(0), lump: 0.14, seed: seed + i }.add(s, round(a, r * 0.85, 0.0));
            }
        },
        ("ashfall", "cliff") => |s, r, seed| {
            // Columns, broken off at whatever height.
            let step = 0.62;
            for i in 0..37 {
                let (round_no, n) = match i {
                    0 => (0, 1),
                    1..=6 => (1, 6),
                    7..=18 => (2, 12),
                    _ => (3, 18),
                };
                let far = step * round_no as f32;
                let a = (i as f32 + 0.5 * (round_no % 2) as f32) * TAU / n as f32;
                if far + 0.35 > r {
                    break;
                }
                let high = (1.3 + r) * (1.1 - 0.42 * far / r) * (0.72 + 0.5 * roll(seed, i));
                let foot = round(a, far, -0.3);
                s.at(Transform::from_translation(foot), |s| s.lathe(&[(0.0, step * 0.60, 0.45), (high * 0.5, step * 0.60, 0.8), (high, step * 0.58, 1.05)], 6, face(2), 0.02, seed + i));
                s.at(Transform::from_translation(foot + Vec3::Y * (high + 0.01)), |s| s.lathe(&[(0.0, step * 0.57, 1.1)], 6, stuff(0), 0.0, 0));
            }
        },
        ("ashfall", "lava") => |s, r, seed| {
            disc(s, v(0.0, 0.16, 0.0), r * 0.86, stuff(1), 1.0);
            let n = (r * 5.0) as u32;
            for i in 0..n {
                let a = (i as f32 + 0.4 * roll(seed, i)) / n as f32 * TAU;
                let wide = TAU * r * 0.86 / n as f32 * (0.62 + 0.2 * roll(seed, i + 40));
                Rock { r: wide, high: 0.30 + 0.45 * roll(seed, i + 60), side: face(if i % 3 == 0 { 1 } else { 0 }), top: stuff(2), seed: seed + i }.add(s, round(a, r * 0.90, 0.0));
            }
        },
        ("ashfall", "cinder_rock") => |s, r, seed| {
            Rock { r: r * 0.92, high: r * 1.12, side: face(if seed.is_multiple_of(2) { 1 } else { 0 }), top: stuff(2), seed }.add(s, Vec3::ZERO);
            for i in 0..3 {
                let a = roll(seed, i + 80) * TAU;
                Rock { r: r * 0.30, high: r * 0.34, side: face(0), top: stuff(0), seed: seed + i + 3 }.add(s, round(a, r * 0.98, 0.0));
            }
        },
        ("tundra", "boulder") => |s, r, seed| {
            Rock { r: r * 0.95, high: r * 1.02, side: face(1), top: stuff(0), seed }.add(s, Vec3::ZERO);
            Crag { r: r * 0.8, high: r * 0.30, rings: MOUND, side: stuff(0), top: stuff(0), lump: 0.12, seed: seed + 1 }.add(s, round(roll(seed, 80) * TAU, r * 0.62, 0.0));
        },
        ("tundra", "ice_spire") => |s, r, seed| {
            cluster(s, r, 2.2 + r * 1.15, 9, r * 0.27, &[face(2), face(2), stuff(2)], seed);
            Crag { r: r * 0.92, high: r * 0.30, rings: MOUND, side: stuff(0), top: stuff(0), lump: 0.14, seed }.add(s, Vec3::ZERO);
        },
        ("tundra", "snow_drift") => |s, r, seed| {
            Crag { r: r * 1.05, high: r * 0.62, rings: MOUND, side: stuff(1), top: stuff(0), lump: 0.13, seed }.add(s, Vec3::ZERO);
            Crag { r: r * 0.55, high: r * 0.42, rings: MOUND, side: stuff(1), top: stuff(0), lump: 0.13, seed: seed + 1 }.add(s, round(roll(seed, 80) * TAU, r * 0.62, 0.0));
            if seed.is_multiple_of(2) {
                sprig(s, round(roll(seed, 81) * TAU, r * 0.3, r * 0.45), 1.0, tall(2), 0.4);
            }
        },
        ("mire", "mire_root") => |s, r, seed| {
            roots(s, r, 1.3 + r * 0.8, 7, 0.10 + r * 0.05, face(2 + seed as usize % 3), seed);
            skirt(s, r * 0.55, 3, &[small(1), small(4), small(2)], seed);
        },
        ("mire", "fungal_wall") => |s, r, seed| {
            let lit = [stuff(2), stuff(5), stuff(4)];
            let red = [stuff(2), stuff(3), stuff(2)];
            let kind = if seed.is_multiple_of(2) { lit } else { red };
            mushroom(s, v(0.0, 0.0, 0.0), 1.0 + r * 0.75, r * 0.78, kind, seed);
            for i in 0..4 {
                let a = (i as f32 + 0.5 * roll(seed, i + 5)) * TAU / 4.0;
                mushroom(s, round(a, r * 0.70, 0.0), (0.35 + 0.5 * roll(seed, i + 9)) * r, r * (0.24 + 0.16 * roll(seed, i + 14)), kind, seed + i);
            }
            skirt(s, r * 0.9, 4, &[small(0), small(2), small(9)], seed);
        },
        ("amber_wood", "boulder") => |s, r, seed| {
            Rock { r: r * 0.95, high: r * 1.0, side: face(1), top: stuff(0), seed }.add(s, Vec3::ZERO);
            Crag { r: r * 0.7, high: r * 0.26, rings: MOUND, side: stuff(0), top: stuff(1), lump: 0.14, seed: seed + 1 }.add(s, round(roll(seed, 80) * TAU, r * 0.7, 0.0));
            if seed.is_multiple_of(2) {
                let at = round(roll(seed, 82) * TAU, r * 0.9, 0.0);
                s.at(Transform::from_translation(at), |s| cluster(s, 0.4, 1.1, 5, 0.16, &[face(4)], seed));
            }
            skirt(s, r, 4, &[small(1), small(2), small(4)], seed);
        },
        ("seized_engine", "boulder") => |s, r, seed| {
            Crag { r: r * 1.0, high: r * 0.8, rings: MOUND, side: stuff(1), top: stuff(1), lump: 0.16, seed }.add(s, Vec3::ZERO);
            for i in 0..3 {
                let a = i as f32 * 2.1 + roll(seed, i) * 1.2;
                let big = r * (0.42 + 0.22 * roll(seed, i + 5));
                let turn = Quat::from_euler(EulerRot::YXZ, -a + PI * 0.5, -0.35 - 0.5 * roll(seed, i + 8), 0.0);
                s.at(Transform::from_translation(round(a, r * 0.52, r * 0.42)).with_rotation(turn), |s| s.wheel(big, 0.16, 9 + 2 * i, stuff([0, 4, 3][i as usize])));
            }
        },
        ("seized_engine", "rock_spire") => |s, r, seed| {
            // Chimneys, one of them broken.
            for i in 0..3 {
                let a = i as f32 * TAU / 3.0 + roll(seed, i);
                let (wide, high) = (r * (0.42 - 0.06 * i as f32), (1.5 + r * 1.1) * [1.0, 0.72, 0.45][i as usize]);
                let t = face([3, 5, 2][(i as usize + seed as usize) % 3]);
                s.at(Transform::from_translation(round(a, r * 0.46, -0.3)), |s| {
                    let rim = [(high * 0.94, wide, 0.95), (high * 0.94, wide * 1.18, 1.0), (high + 0.2, wide * 1.18, 1.1), (high + 0.2, wide * 0.9, 0.9), (high - 0.2, wide * 0.8, 0.15)];
                    s.lathe(&[(0.0, wide, 0.5), (high * 0.3, wide, 0.75), (high * 0.62, wide, 0.9), rim[0], rim[1], rim[2], rim[3], rim[4]], 12, t, 0.0, 0);
                    s.lathe(&[(high * 0.4, wide * 1.12, 0.85), (high * 0.4 + 0.16, wide * 1.12, 1.0)], 12, stuff(3), 0.0, 0);
                });
            }
            Crag { r: r * 0.95, high: 0.5, rings: MOUND, side: stuff(1), top: stuff(1), lump: 0.14, seed }.add(s, Vec3::ZERO);
        },
        ("seized_engine", "cliff") => |s, r, seed| {
            // A boiler on its side, burst.
            let (wide, long) = (r * 0.62, r * 1.8);
            let turn = Quat::from_euler(EulerRot::YXZ, roll(seed, 3) * TAU, 0.0, PI * 0.5 - 0.12);
            s.at(Transform::from_rotation(turn).with_translation(turn * v(0.0, -long * 0.5, 0.0) + Vec3::Y * wide * 0.8), |s| {
                s.lathe(&[(-0.25 * wide, wide * 0.5, 0.7), (0.0, wide, 0.85), (long * 0.33, wide, 0.95), (long * 0.66, wide, 0.95), (long, wide, 1.0), (long, wide * 0.84, 0.8), (long * 0.7, wide * 0.7, 0.12)], 14, face(seed as usize % 2), 0.0, 0);
                for y in [0.05, 0.5, 0.92] {
                    s.lathe(&[(long * y, wide * 1.01, 0.8), (long * y, wide * 1.08, 0.95), (long * y + 0.14, wide * 1.08, 1.0), (long * y + 0.14, wide * 1.01, 0.8)], 14, stuff(3), 0.0, 0);
                }
            });
            Crag { r: r * 0.7, high: 0.45, rings: MOUND, side: stuff(1), top: stuff(1), lump: 0.16, seed }.add(s, round(roll(seed, 3) * -TAU, r * 0.5, 0.0));
        },
        ("nestiphian_cradle", "fungal_wall") => |s, r, seed| {
            // A kiln of bone, and what is ripening in it.
            let high = 1.6 + r * 1.1;
            Crag { r: r * 0.78, high, rings: &[(-0.1, 1.05), (0.12, 1.0), (0.34, 0.92), (0.56, 0.74), (0.76, 0.52), (0.92, 0.40), (1.0, 0.44)], side: face(1), top: stuff(4), lump: 0.09, seed }.add(s, Vec3::ZERO);
            for i in 0..5 {
                let a = (i as f32 + roll(seed, i) * 0.6) * TAU / 5.0;
                let big = 0.24 + 0.24 * roll(seed, i + 9);
                s.bulb(round(a, r * 0.82, -0.05), big, big * 2.3, stuff(2));
            }
        },
        ("nestiphian_cradle", "mire_root") => |s, r, seed| {
            // Ribs, in two rows.
            let turn = Quat::from_rotation_y(roll(seed, 2) * TAU);
            s.at(Transform::from_rotation(turn), |s| {
                for i in 0..4 {
                    let x = (i as f32 - 1.5) * r * 0.46;
                    let up = (1.1 + r * 0.8) * (1.0 - 0.10 * (i as f32 - 1.0).abs());
                    for side in [-1.0, 1.0] {
                        let path: Vec<Vec3> = (0..=8).map(|k| {
                            let u = k as f32 / 8.0;
                            v(x + 0.18 * u, up * (u * 1.75).sin() - 0.2 * (1.0 - u), side * r * (0.86 * (u * 1.9 + 0.55).cos().max(0.05) + 0.14 * (1.0 - u)))
                        }).collect();
                        s.tube(&path, 0.17, 0.05, 7, face(4));
                    }
                }
                s.tube(&[v(-r * 0.95, 0.05, 0.0), v(0.0, 0.18, 0.05), v(r * 0.95, 0.02, 0.0)], 0.19, 0.12, 7, face(3));
            });
            s.bulb(round(roll(seed, 5) * TAU, r * 0.3, 0.0), 0.34, 0.8, stuff(2));
        },
        ("hearth_plains", "boulder") => |s, r, seed| {
            // Red stone in the grip of thorns.
            let high = r * 1.05;
            Rock { r: r * 0.86, high, side: face(if seed.is_multiple_of(2) { 2 } else { 1 }), top: stuff(0), seed }.add(s, Vec3::ZERO);
            for i in 0..3 {
                let a = i as f32 * TAU / 3.0 + roll(seed, i);
                let path: Vec<Vec3> = (0..=10).map(|k| {
                    let u = k as f32 / 10.0;
                    round(a + u * 2.6, r * 1.02 * (1.0 - 0.42 * u * u), high * 0.95 * u.powf(0.8) - 0.1 + 0.12 * (u * 9.0).sin())
                }).collect();
                for w in path.windows(2).skip(1) {
                    let out = (w[0] * v(1.0, 0.0, 1.0)).normalize_or(Vec3::X);
                    s.shard(w[0], w[0] + (out + Vec3::Y * 0.4) * 0.26, 0.055, 4, face(3));
                }
                s.tube(&path, 0.12, 0.05, 6, face(3));
            }
            skirt(s, r, 6, &[small(0), small(3), small(2), small(4)], seed);
        },
        ("seraphic_oubliette", "cliff") => |s, r, seed| {
            // Fallen columns, and one that has not.
            let wide = 0.34 + r * 0.10;
            let high = 1.7 + r * 0.9;
            s.cuboid(v(0.0, -0.3, 0.0), v(wide * 3.0, 0.55, wide * 3.0), face(5), [0.6, 0.95]);
            s.at(Transform::from_xyz(0.0, 0.25, 0.0), |s| {
                s.lathe(&[(0.0, wide * 1.3, 0.7), (0.18, wide * 1.25, 0.95), (0.22, wide, 0.8), (high * 0.5, wide * 0.96, 0.95), (high, wide * 0.9, 1.05)], 12, face(2), 0.03, seed);
                s.lathe(&[(high * 0.62, wide * 1.06, 0.9), (high * 0.62 + 0.16, wide * 1.06, 1.1)], 12, stuff(1), 0.0, 0);
            });
            for i in 0..2 {
                let a = roll(seed, i + 3) * PI + i as f32 * PI;
                let lie = Quat::from_euler(EulerRot::YXZ, -a, 0.0, PI * 0.5 - 0.06);
                s.at(Transform::from_translation(round(a + 0.9, r * 0.86, wide * 0.62)).with_rotation(lie), |s| {
                    s.lathe(&[(-r * 0.36, wide * 0.92, 0.8), (0.0, wide * 0.92, 0.95), (r * 0.36, wide * 0.9, 1.0)], 12, face(2), 0.06, seed + i);
                });
            }
        },
        ("seraphic_oubliette", "rock_spire") => |s, r, seed| {
            // A warden: a slab with an eye on every side.
            let (wide, high) = (r * 0.98, 2.0);
            let lean = Quat::from_euler(EulerRot::YXZ, 0.0, (roll(seed, 1) - 0.5) * 0.18, (roll(seed, 2) - 0.5) * 0.18);
            s.at(Transform::from_rotation(lean), |s| {
                s.cuboid(v(0.0, -0.4, 0.0), v(wide * 1.25, 0.65, wide * 1.25), face(0), [0.55, 0.9]);
                for side in 0..4 {
                    s.at(Transform::from_rotation(Quat::from_rotation_y(side as f32 * PI * 0.5)), |s| {
                        let (a, b) = (wide * 0.5, wide * 0.36);
                        s.quad([v(-a, 0.25, a), v(a, 0.25, a), v(b, 0.25 + high, b), v(-b, 0.25 + high, b)], face(1), [0.0, 0.0, 1.0, 2.0], [0.75, 0.75, 1.05, 1.05]);
                        s.quad([v(-b, 0.25 + high, b), v(b, 0.25 + high, b), v(0.0, 0.7 + high, 0.0), v(0.0, 0.7 + high, 0.0)], stuff(1), [0.1, 0.1, 0.9, 0.9], [1.0; 4]);
                    });
                }
            });
            // A ring of the thing that held it.
            let turn = Quat::from_euler(EulerRot::YXZ, roll(seed, 4) * TAU, 0.9, 0.0);
            let ring: Vec<Vec3> = (0..=22).map(|i| turn * round(i as f32 / 22.0 * TAU, r * 0.98, 0.0) + Vec3::Y * 0.35).collect();
            s.tube(&ring, 0.10, 0.10, 6, stuff(1));
        },
        ("seraphic_oubliette", "boulder") => |s, r, seed| {
            Rock { r: r * 0.95, high: r * 0.95, side: face(0), top: stuff(0), seed }.add(s, Vec3::ZERO);
        },
        _ => return None,
    })
}

/// Where an obstacle belongs that its own biome has nothing for: a border can put one there.
fn home(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "boulder" => "forest",
        "dune" | "rock_spire" => "desert",
        "cliff" | "lava" | "cinder_rock" => "ashfall",
        "ice_spire" | "snow_drift" => "tundra",
        "mire_root" | "fungal_wall" => "mire",
        _ => return None,
    })
}

const KINDS: [&str; 10] = [
    "boulder", "dune", "rock_spire", "cliff", "lava", "cinder_rock", "ice_spire", "snow_drift", "mire_root", "fungal_wall",
];

// --- what is at your feet -----------------------------------------------------------------

/// How a biome's floor is dressed: how often a square has anything on it, and what, each with
/// how likely it is. `Knot` is a clump of a few plants, `Lone` one by itself.
enum Bit {
    Knot(u32, &'static [Tile]),
    Lone(Tile),
    Stones(Tile, Tile),
}
use Bit::{Knot, Lone, Stones};

fn floor(biome: &str) -> (f32, &'static [(u32, Bit)]) {
    match biome {
        "desert" => const { (0.34, &[(5, Knot(3, &[small(0), small(1), small(0)])), (3, Stones(face(3), stuff(0))), (2, Lone(small(2))), (2, Lone(small(3))), (1, Lone(small(6))), (1, Lone(tall(1))), (1, Lone(small(7))), (1, Lone(tall(2)))]) },
        "ashfall" => const { (0.38, &[(4, Stones(face(0), stuff(0))), (2, Lone(small(0))), (2, Lone(small(1))), (4, Knot(3, &[small(4), small(4), small(3)])), (1, Lone(tall(0))), (1, Lone(tall(1))), (1, Lone(small(5))), (1, Lone(small(6)))]) },
        "tundra" => const { (0.36, &[(5, Knot(3, &[small(1), small(5)])), (3, Lone(small(0))), (3, Stones(face(1), stuff(0))), (1, Lone(small(2))), (1, Lone(small(4))), (2, Knot(2, &[tall(0), small(1)])), (1, Lone(small(8)))]) },
        "mire" => const { (0.66, &[(9, Knot(4, &[small(0), small(1), small(0)])), (4, Knot(3, &[tall(1), tall(0), small(0)])), (2, Knot(3, &[small(4), small(1)])), (2, Lone(small(2))), (1, Lone(small(6))), (1, Lone(tall(3))), (1, Lone(small(8)))]) },
        "amber_wood" => const { (0.62, &[(6, Lone(small(0))), (6, Knot(4, &[small(1), small(6)])), (3, Knot(2, &[small(2), small(1)])), (2, Lone(small(3))), (2, Lone(small(4))), (1, Lone(small(5))), (2, Lone(tall(1))), (1, Lone(tall(2))), (2, Knot(3, &[tall(0), small(1)]))]) },
        "seized_engine" => const { (0.34, &[(3, Lone(small(0))), (2, Lone(small(1))), (3, Lone(small(2))), (2, Lone(small(3))), (2, Lone(small(4))), (1, Lone(tall(0))), (1, Lone(tall(1))), (2, Stones(face(1), stuff(3)))]) },
        "nestiphian_cradle" => const { (0.36, &[(2, Lone(small(0))), (3, Stones(face(0), stuff(0))), (1, Lone(small(2))), (4, Knot(3, &[small(3), small(5)])), (2, Lone(small(4))), (1, Lone(tall(0))), (1, Lone(tall(2)))]) },
        "hearth_plains" => const { (0.86, &[(10, Knot(5, &[small(0), small(1), small(0)])), (6, Knot(4, &[tall(0), small(0), small(1)])), (4, Knot(4, &[small(2), tall(1)])), (2, Lone(small(3))), (2, Knot(3, &[small(4), small(1)])), (2, Lone(small(6))), (1, Lone(tall(2)))]) },
        "seraphic_oubliette" => const { (0.26, &[(3, Lone(small(1))), (2, Lone(small(0))), (2, Lone(small(2))), (1, Lone(small(3))), (2, Lone(small(4))), (2, Lone(small(5))), (2, Stones(face(0), stuff(0))), (1, Lone(tall(0)))]) },
        _ => const { (0.72, &[(10, Knot(5, &[small(0), small(3), small(0)])), (5, Knot(4, &[small(1), small(0)])), (2, Knot(3, &[tall(0), small(1), tall(3)])), (3, Knot(3, &[small(2), small(0)])), (2, Knot(3, &[small(4), small(0)])), (2, Knot(3, &[small(5), small(0)])), (2, Knot(3, &[small(6), small(3)])), (1, Knot(3, &[small(10), small(0)])), (1, Lone(small(7))), (1, Lone(tall(2))), (1, Stones(face(0), stuff(0))), (1, Lone(tall(1)))]) },
    }
}

/// What bends in the wind, and how much of the ground has any.
fn bends(biome: &str) -> (f32, &'static [Tile]) {
    match biome {
        "desert" => const { (0.10, &[tall(0), tall(3)]) },
        "tundra" => const { (0.16, &[tall(0), tall(3)]) },
        "mire" => const { (0.45, &[tall(0), tall(1), tall(2)]) },
        "amber_wood" => const { (0.35, &[tall(0), small(1), tall(3)]) },
        "hearth_plains" => const { (0.60, &[tall(0), tall(1), tall(2)]) },
        "seraphic_oubliette" => const { (0.08, &[tall(1)]) },
        "forest" | "field" => const { (0.45, &[tall(0), small(0), tall(3)]) },
        _ => (0.0, &[]),
    }
}

fn dress(bit: &Bit, seed: u32) -> Shape {
    let mut s = Shape::default();
    match *bit {
        Knot(n, of) => {
            for i in 0..n {
                let a = i as f32 * 2.4 + roll(seed, i);
                let t = of[(roll(seed, i + 10) * of.len() as f32) as usize % of.len()];
                sprig(&mut s, round(a, 0.72 * (i as f32 / n as f32).sqrt(), -0.04), 0.85 + 0.25 * roll(seed, i + 20), t, roll(seed, i + 30) * PI);
            }
        }
        Lone(t) => sprig(&mut s, v(0.0, -0.04, 0.0), 1.0, t, roll(seed, 1) * PI),
        Stones(side, top) => {
            for i in 0..3 {
                let r = 0.34 - 0.09 * i as f32 + 0.1 * roll(seed, i);
                Rock { r, high: r * 0.9, side, top, seed: seed + i }.add(&mut s, round(i as f32 * 2.3, 0.42 * i as f32, 0.0));
            }
        }
    }
    s
}

// --- standing it up -----------------------------------------------------------------------

struct Land {
    look: Handle<StandardMaterial>,
    stands: HashMap<&'static str, Vec<Handle<Mesh>>>,
    /// Each as many times as it is likely.
    floor: Vec<Handle<Mesh>>,
    often: f32,
    bends: Vec<Handle<Mesh>>,
}

#[derive(Resource)]
pub(crate) struct Wild {
    lands: Vec<Land>,
}

fn which(biome: &str) -> usize {
    BIOMES.iter().position(|b| *b == biome).unwrap_or(0)
}

pub(crate) fn setup(mut commands: Commands, assets: Res<AssetServer>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let lands = BIOMES.iter().enumerate().map(|(b, biome)| {
        let picture = |end: &str| crate::world_render::load_tiled(&assets, &format!("fx/wild/{biome}{end}.png"));
        let look = mats.add(StandardMaterial {
            base_color_texture: Some(picture("")),
            emissive: LinearRgba::rgb(1.6, 1.6, 1.6),
            emissive_texture: Some(picture("_glow")),
            alpha_mode: AlphaMode::Mask(0.5),
            perceptual_roughness: 0.95,
            reflectance: 0.15,
            ..default()
        });
        let stands = KINDS.iter().filter_map(|kind| {
            let draw = build(biome, kind)?;
            Some((*kind, every(biome, draw).map(|s| meshes.add(s.mesh())).collect()))
        }).collect();
        let (often, bits) = floor(biome);
        let floor = bits.iter().enumerate().flat_map(|(i, (likely, bit))| {
            let two: Vec<_> = (0..2).map(|n| meshes.add(dress(bit, (b * 1000 + i * 10 + n) as u32).mesh())).collect();
            (0..*likely as usize * 2).map(move |n| two[n % 2].clone())
        }).collect();
        let bends = bends(biome).1.iter().map(|t| {
            let mut s = Shape::default();
            s.lit_from_above(|s| s.card(v(0.0, -0.04, 0.0), Vec3::X, Vec3::Y * t.high, *t, [0.62, 1.10]));
            meshes.add(s.mesh())
        }).collect();
        Land { look, stands, floor, often, bends }
    }).collect();
    commands.insert_resource(Wild { lands });
}

impl Wild {
    /// A blade of what bends in `biome`, if this square, by its two rolls in `0..1`, has one.
    pub(crate) fn blade(&self, biome: &str, chance: f32, which_one: f32) -> Option<(&Handle<Mesh>, &Handle<StandardMaterial>)> {
        let land = &self.lands[which(biome)];
        let any = !land.bends.is_empty() && chance < bends(biome).0;
        any.then(|| (&land.bends[(which_one * land.bends.len() as f32) as usize % land.bends.len()], &land.look))
    }
}

/// Every size and shape of one thing, in the order [`raise`] looks them up.
fn every(biome: &str, draw: Build) -> impl Iterator<Item = Shape> {
    let first = which(biome) as u32 * 640;
    SIZES.iter().enumerate().flat_map(move |(i, r)| {
        (0..EACH).map(move |n| {
            let mut s = Shape::default();
            draw(&mut s, *r, first + i as u32 * 41 + n);
            s
        })
    })
}

/// An obstacle that is one of these, before it has a shape.
#[derive(Component)]
pub(crate) struct Stands {
    pub(crate) kind: String,
    pub(crate) r: f32,
}

pub(crate) fn stands(kind: &str) -> bool {
    home(kind).is_some()
}

/// How far it goes over with the hill it is on. What lies on the ground goes all the way.
fn leans(kind: &str) -> f32 {
    match kind {
        "dune" | "snow_drift" | "lava" => 1.0,
        "boulder" | "cinder_rock" | "mire_root" => 0.6,
        _ => 0.2,
    }
}

pub(crate) fn raise(mut commands: Commands, wild: Res<Wild>, mut new: Query<(Entity, &crate::WorldEntity, &Stands, &mut Transform), Added<Stands>>) {
    for (e, id, s, mut tf) in &mut new {
        let here = biome_at_world(tf.translation.x, tf.translation.z);
        let Some((land, all)) = [Some(here), home(&s.kind)].into_iter().flatten().find_map(|b| {
            let land = &wild.lands[which(b)];
            land.stands.get(s.kind.as_str()).map(|all| (land, all))
        }) else {
            continue;
        };
        let off = |size: usize| (SIZES[size] - s.r).abs();
        let size = (0..SIZES.len()).min_by(|a, b| off(*a).total_cmp(&off(*b))).unwrap_or(0);
        let pick = |n| crate::overworld::hash_pick(&id.0, n);
        let turn = Quat::from_rotation_y(pick(628) as f32 * 0.01);
        let settled = Settled { turn, wide: s.r * 1.1, lean: leans(&s.kind), deep: s.r * 0.12 };
        settled.set(&mut tf);
        tf.scale = Vec3::splat(s.r / SIZES[size]);
        commands.entity(e).try_insert((settled, Mesh3d(all[size * EACH as usize + pick(EACH as usize)].clone()), MeshMaterial3d(land.look.clone())));
    }
}

/// One square of ground cover. The pool is a window that goes round and round with the camera:
/// each piece of it always holds the squares that are the same number of steps apart.
#[derive(Component)]
#[require(Outdoors)]
pub(crate) struct Cover {
    at: IVec2,
    holds: Option<(IVec2, u64)>,
}

impl Cover {
    #[cfg(test)]
    pub(crate) fn for_test() -> Self {
        Self { at: IVec2::ZERO, holds: None }
    }
}

const SQUARE: f32 = 1.7;
const ACROSS: i32 = 39;
/// How far from the middle of the view anything grows.
#[cfg(test)]
pub(crate) const REACH: f32 = SQUARE * (ACROSS / 2) as f32;
/// Steeper than this and only rock shows.
const STEEP: f32 = 0.75;

pub(crate) fn sow(mut commands: Commands, wild: Res<Wild>) {
    let land = &wild.lands[0];
    for i in 0..ACROSS * ACROSS {
        commands.spawn((
            Cover { at: IVec2::new(i % ACROSS, i / ACROSS), holds: None },
            Mesh3d(land.floor[0].clone()),
            MeshMaterial3d(land.look.clone()),
            NotShadowCaster,
            Transform::default(),
            Visibility::Hidden,
        ));
    }
}

pub(crate) fn cover_the_ground(
    cam: Query<&Transform, With<Camera3d>>,
    wild: Res<Wild>,
    state: Res<State<crate::Screen>>,
    frame: Res<crate::WorldFrame>,
    mut pool: Query<(&mut Cover, &mut Mesh3d, &mut MeshMaterial3d<StandardMaterial>, &mut Transform, &mut Visibility), Without<Camera3d>>,
    mut last: Local<Option<(IVec2, u64)>>,
) {
    let Ok(cam) = cam.single() else { return };
    let focus = crate::world_render::ground_focus(cam);
    let mid = (focus.xz() / SQUARE).floor().as_ivec2();
    let bare = *state.get() == crate::Screen::City;
    let fight = *state.get() == crate::Screen::Battle;
    let epoch = (terrain_epoch() << 20) ^ (region_epoch() << 2) ^ ((fight as u64) << 1) ^ bare as u64;
    // Leaving a delve sows it afresh.
    let fresh = pool.iter().next().is_some_and(|c| c.0.holds.is_none());
    if *last == Some((mid, epoch)) && !fresh {
        return;
    }
    *last = Some((mid, epoch));
    let from = mid - IVec2::splat(ACROSS / 2);
    for (mut c, mut mesh, mut look, mut tf, mut vis) in &mut pool {
        let cell = from + (c.at - from).rem_euclid(IVec2::splat(ACROSS));
        if c.holds == Some((cell, epoch)) {
            continue;
        }
        c.holds = Some((cell, epoch));
        let h = crate::world_render::detail_hash(cell);
        let part = |shift: u32| ((h >> shift) & 0xfff) as f32 / 4095.0;
        let (x, z) = ((cell.x as f32 + part(0)) * SQUARE, (cell.y as f32 + part(12)) * SQUARE);
        let land = &wild.lands[which(biome_at_world(x, z))];
        let y = drawn_height(x, z);
        let fall = v(drawn_height(x + 0.5, z) - y, 0.0, drawn_height(x, z + 0.5) - y).length() * 2.0;
        // Thick in some places and thin in others.
        let patch = 0.65 + 0.7 * (0.5 + 0.5 * (x * 0.13 + (z * 0.09).sin() * 2.0).sin() * (z * 0.11 + (x * 0.07).cos() * 2.0).cos());
        let trodden = fight && x.abs() < 11.0 && z > -9.0;
        let want = if bare || trodden || part(24) > land.often * patch || fall > STEEP || nothing_grows_here(&frame, state.get(), x, z) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if want == Visibility::Inherited {
            mesh.0 = land.floor[(part(36) * 4095.0) as usize % land.floor.len()].clone();
            look.0 = land.look.clone();
            *tf = Transform::from_xyz(x, y, z)
                .with_rotation(Quat::from_rotation_y(part(48) * TAU))
                .with_scale(Vec3::splat(0.9 + 0.3 * part(30)));
        }
        if *vis != want {
            *vis = want;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_biome_with_ground_has_a_sheet_and_a_floor() {
        let script = include_str!("../../../scripts/make_wild_tiles.py");
        for b in BIOMES {
            assert!(script.contains(&format!("\"{b}\": ")), "{b} is not drawn");
            assert!(meld_proto::regions::BIOMES.contains(&b), "{b} is not a biome");
            let (often, bits) = floor(b);
            assert!((0.1..1.0).contains(&often) && bits.len() > 4, "{b}");
        }
        for b in &meld_proto::regions::BIOMES {
            assert!(BIOMES.contains(b) || *b == "field", "{b} has nothing of its own");
        }
    }

    #[test]
    fn everything_stands_about_as_wide_as_it_blocks_and_is_cheap() {
        let mut wrong = Vec::new();
        for (biome, kind) in BIOMES.iter().flat_map(|b| KINDS.map(|k| (*b, k))) {
            let Some(draw) = build(biome, kind) else { continue };
            for (i, s) in every(biome, draw).enumerate() {
                let r = SIZES[i / EACH as usize];
                let p: Vec<Vec3> = s.corners().iter().map(|p| Vec3::from(*p)).collect();
                assert!(p.iter().all(|p| p.is_finite()), "{biome} {kind}");
                let wide = p.iter().filter(|p| p.y < 1.5).map(|p| p.xz().length()).fold(0.0, f32::max) / r;
                let high = p.iter().map(|p| p.y).fold(0.0, f32::max);
                if !(0.75..1.75).contains(&wide) || !(0.3..5.5).contains(&high) || p.len() > 6000 {
                    wrong.push(format!("{biome} {kind} of {r}: {wide:.2} of its width, {high:.1} high, {} corners", p.len()));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn the_ground_is_covered_and_covered_again_after_a_delve() {
        let _scene = crate::world_render::ground_uniform_tests::scene_lock();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<StandardMaterial>()
            .insert_resource(State::new(crate::Screen::Overworld))
            .init_resource::<crate::WorldFrame>()
            .add_systems(Startup, (setup, sow).chain())
            .add_systems(Update, (cover_the_ground, raise));
        app.world_mut().spawn((Camera3d::default(), Transform::from_xyz(0.0, 20.0, 15.0).looking_at(Vec3::ZERO, Vec3::Y)));
        let grown = |app: &mut App| {
            app.world_mut().query_filtered::<&Visibility, With<Cover>>().iter(app.world()).filter(|v| **v != Visibility::Hidden).count()
        };
        app.update();
        let first = grown(&mut app);
        assert!(first > 400, "only {first}");
        app.update();

        let old: Vec<Entity> = app.world_mut().query_filtered::<Entity, With<Cover>>().iter(app.world()).collect();
        for e in old {
            app.world_mut().despawn(e);
        }
        app.world_mut().run_system_cached(sow).unwrap();
        app.update();
        assert_eq!(grown(&mut app), first);

        app.insert_resource(State::new(crate::Screen::Battle));
        app.update();
        let in_the_way = app.world_mut().query::<(&Visibility, &Transform, &Cover)>().iter(app.world())
            .filter(|(v, tf, _)| **v != Visibility::Hidden && tf.translation.x.abs() < 10.0 && tf.translation.z > -8.0)
            .count();
        assert_eq!(in_the_way, 0);
    }

    #[test]
    fn every_rock_the_world_can_put_down_is_solid() {
        for kind in KINDS {
            let home = home(kind).expect("a home");
            assert!(build(home, kind).is_some(), "{kind}");
        }
    }
}

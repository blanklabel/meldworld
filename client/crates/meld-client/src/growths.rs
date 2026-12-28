//! What grows on Nestiph's floor (DG-96): new life coming up out of rot. Cut from rows 0 and 1 of
//! the sheet `make_contraption_tiles.py` draws.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::prelude::*;

use super::{lay, pool, puffs_up, round, v, way, Life, Made};
use crate::delve_air::roll;
use crate::delve_build::{tile, Shape, Tile};

const CAP: Tile = tile(0, 0, 1);
const GILLS: Tile = tile(1, 0, 1);
const STALK: Tile = tile(2, 0, 1);
const RIPE: Tile = tile(3, 0, 1);
const ROT: Tile = tile(4, 0, 1);
const SPROUT: Tile = tile(5, 0, 1);
const ROOT: Tile = tile(6, 0, 1);
const SAPPY: Tile = tile(7, 0, 1);
const PETAL: Tile = tile(0, 1, 1);
const SPORES: Tile = tile(1, 1, 1);
const SAP: Tile = tile(2, 1, 1);
const GLOWCAP: Tile = tile(3, 1, 1);
const MURK: Tile = tile(4, 1, 1);
const HUSK: Tile = tile(5, 1, 1);
const BLOSSOM: Tile = tile(6, 1, 1);

pub(super) const GROWTHS: [&str; 13] = [
    "cap", "softbed", "bed", "heart", "root", "dark", "glowcap", "strand_ew", "strand_ns", "strand_ne", "strand_nw", "strand_se", "strand_sw",
];
/// What goes about with somebody.
pub(super) const ABOUT: [&str; 3] = ["about_spores", "about_light", "about_risen"];
/// `[cradle] cap_reach`.
const CAP_REACH: f32 = 1.6;

const SPORE_LIGHT: Color = Color::srgb(0.65, 0.95, 0.25);
const SAP_LIGHT: Color = Color::srgb(1.0, 0.6, 0.15);
const GLOW_LIGHT: Color = Color::srgb(0.3, 0.95, 0.95);

/// Where `MELD_PIECES=grown` puts each, from the player.
pub(super) const SHOWN: [(&str, u8, f32, f32); 25] = [
    ("cap", 0, -5.0, -4.0), ("cap", 1, 0.0, -4.0), ("cap", 2, 5.0, -4.0),
    ("bed", 0, -6.0, -1.5), ("bed", 1, -4.0, -1.5), ("bed", 2, -2.0, -1.5), ("bed", 3, 0.0, -1.5),
    ("heart", 0, 3.0, -1.5), ("heart", 1, 5.0, -1.5), ("root", 0, 7.0, -1.5), ("root", 1, 7.0, 0.5),
    ("softbed", 1, -5.0, 2.8), ("softbed", 0, -3.0, 2.8), ("glowcap", 1, 2.0, 2.8), ("glowcap", 0, 3.5, 2.8),
    ("dark", 0, 5.2, 2.8), ("dark", 1, 7.0, 2.8),
    ("strand_se", 1, -7.0, 0.5), ("strand_ew", 1, -6.0, 0.5), ("strand_ew", 1, -5.0, 0.5), ("strand_sw", 1, -4.0, 0.5),
    ("strand_ew", 0, 3.0, 0.5), ("strand_ew", 0, 4.0, 0.5), ("about_spores", 10, -1.0, 2.8), ("about_risen", 10, 0.6, 3.0),
];

pub(super) fn is(kind: &str) -> bool {
    GROWTHS.contains(&kind) || ABOUT.contains(&kind)
}

/// Whether it goes about with a body, so close to that body's lamp that its shadow would cover the floor.
pub(super) fn carried(kind: &str) -> bool {
    ABOUT.contains(&kind)
}

/// A mushroom: how wide its top is, how high it stands, and how far it is open, 0 to 1.
fn mushroom(s: &mut Shape, foot: Vec3, r: f32, high: f32, open: f32, top: Tile) {
    let stem = high * 0.62;
    let sides = if r < 0.15 { 6 } else { 11 };
    s.at(Transform::from_translation(foot), |s| {
        s.lathe(&[(0.0, r * 0.42, 0.5), (stem * 0.5, r * 0.26, 0.85), (stem + 0.02, r * 0.30, 0.8)], sides.min(7), STALK, 0.0, 0);
        let (lip, up) = (r * (1.0 + 0.35 * open), high - stem);
        let rim = stem - 0.10 * r + open * up * 0.95;
        s.lathe(&[(stem + 0.02, r * 0.28, 0.6), (rim, lip, 0.95)], sides, GILLS, 0.0, 0);
        let crown = [(rim, lip, 0.75), (rim + up * 0.34 * (1.0 - open), lip * 0.90, 0.95), (stem + up * 0.78 * (1.0 - open * 0.6), r * 0.55 * (1.0 - open * 0.4), 1.1), (stem + up * (1.0 - open * 0.55), 0.0, 1.2)];
        if open < 0.5 {
            s.lathe(&crown, sides, top, 0.0, 0);
        } else {
            s.lathe(&[(rim, lip, 1.0), (stem + up * 0.4, r * 0.55, 1.1), (stem + up * 0.24, 0.0, 0.9)], sides, GILLS, 0.0, 0);
        }
    });
}

/// A root laid along `path`, thickest in the middle.
fn root(s: &mut Shape, path: &[Vec3], r: f32, end: f32, t: Tile) {
    s.tube(path, r, end, 6, t);
}

fn bend(from: Vec3, to: Vec3, high: f32, sway: f32) -> Vec<Vec3> {
    let across = (to - from).cross(Vec3::Y).normalize_or_zero();
    (0..=7).map(|i| i as f32 / 7.0).map(|t| from.lerp(to, t) + Vec3::Y * high * (t * PI).sin() + across * sway * (t * TAU).sin()).collect()
}

pub(super) fn grow(kind: &str, state: u8, seed: u32) -> Made {
    let r = |i: u32| roll(seed, i);
    let mut m = Made::default();
    if let Some(sides) = kind.strip_prefix("strand_") {
        strand(&mut m, sides, state > 0);
        return m;
    }
    let fit = &mut m.fit;
    match kind {
        "cap" => {
            // A ring of small ones stands as far out as it breathes, on threads from the middle.
            for i in 0..15 {
                let a = i as f32 / 15.0 * TAU;
                let out = round(a, CAP_REACH, 0.0);
                mushroom(fit, out, 0.10 + 0.03 * r(20 + i), 0.17 + 0.08 * r(30 + i), if state == 2 { 1.0 } else { 0.0 }, if state == 1 { RIPE } else { CAP });
                if i % 2 == 0 {
                    root(fit, &bend(round(a + 0.3, 0.2, 0.0), out, 0.0, 0.10), 0.022, 0.014, if state == 0 { STALK } else { SPORES });
                }
            }
            let mut body = Shape::default();
            for (a, far, wide, high) in [(0.0, 0.0, 0.34, 0.74), (2.2 + r(1), 0.34, 0.23, 0.50), (4.4 + r(2), 0.36, 0.20, 0.40)] {
                let (wide, high, open, top) = match state {
                    0 => (wide, high, 0.0, CAP),
                    1 => (wide * 1.28, high * 1.12, 0.0, RIPE),
                    _ => (wide * 1.12, high * 1.05, 1.0, CAP),
                };
                mushroom(&mut body, round(a, far, 0.0), wide, high, open, top);
            }
            let life = match state {
                0 => Life::Breath { wide: 0.012, high: 0.02, every: 3.4 },
                1 => Life::Breath { wide: 0.07, high: 0.10, every: 0.42 },
                _ => Life::Breath { wide: 0.03, high: 0.05, every: 0.9 },
            };
            m.living.push((body, life));
            if state == 1 {
                m.light = Some((v(0.0, 1.0, 0.3), SPORE_LIGHT, 22_000.0));
            }
            if state == 2 {
                for i in 0..14 {
                    let at = round(i as f32 * 2.4, CAP_REACH * 0.92 * ((i as f32 + 0.5) / 14.0).sqrt(), 0.12 + 0.25 * r(40 + i));
                    puffs_up(&mut m, at, 0.10 + 0.05 * r(60 + i), SPORES, 1.1 + 0.6 * r(80 + i), i as f32 * 0.37);
                }
                m.light = Some((v(0.0, 0.9, 0.0), SPORE_LIGHT, 40_000.0));
            }
        }
        "softbed" => {
            pool(fit, 0.012, 0.74, ROT, 0.9);
            for i in 0..9 {
                let a = i as f32 / 9.0 * TAU + 0.2;
                let foot = round(a, 0.72, -0.02);
                let tip = round(a + 0.15, 0.50 + 0.10 * r(i), 0.34 + 0.12 * r(10 + i));
                let mid = foot.lerp(tip, 0.55) + round(a, 0.14, 0.06);
                root(fit, &[foot, mid, tip], 0.050, 0.022, STALK);
            }
            if state == 0 {
                fit.lathe(&[(0.0, 0.56, 0.5), (0.05, 0.52, 0.7), (0.07, 0.0, 0.8)], 11, HUSK, 0.08, seed);
                for i in 0..5 {
                    let at = round(i as f32 * 1.26 + r(i), 0.34, 0.075);
                    fit.at(Transform::from_translation(at).with_scale(Vec3::splat(0.10)), |s| lay(s, 0.0, 1.0, HUSK, 0.8));
                }
            } else {
                let mut moss = Shape::default();
                moss.lathe(&[(0.0, 0.60, 0.5), (0.13, 0.62, 0.85), (0.24, 0.48, 1.05), (0.20, 0.0, 1.0)], 13, SPROUT, 0.06, seed);
                for i in 0..6 {
                    let at = round(i as f32 * 2.4 + r(20 + i), 0.44 * ((i as f32 + 0.6) / 6.0).sqrt(), 0.27);
                    let size = 0.17 + 0.05 * r(30 + i);
                    moss.at(Transform::from_translation(at).with_rotation(Quat::from_rotation_y(r(40 + i) * TAU)), |s| lay(s, 0.006 * i as f32, size, BLOSSOM, 1.0));
                }
                for i in 0..3 {
                    let at = round(i as f32 * 2.1 + r(50 + i), 0.54, 0.16);
                    moss.bulb(at, 0.07, 0.12, PETAL);
                }
                m.living.push((moss, Life::Breath { wide: 0.02, high: 0.10, every: 4.2 }));
                for i in 0..4 {
                    puffs_up(&mut m, round(i as f32 * 1.7 + r(70 + i), 0.36, 0.30), 0.035, SPORES, 2.6, i as f32 * 0.27);
                }
                m.light = Some((v(0.0, 0.8, 0.3), Color::srgb(0.6, 1.0, 0.45), 14_000.0));
            }
        }
        "bed" => {
            pool(fit, 0.012, 0.52, ROT, 1.0);
            let live = state == 0 || state == 2;
            let bark = if state == 3 { HUSK } else { ROOT };
            for i in 0..6 {
                let a = i as f32 * 1.05 + r(i) * 0.4;
                root(fit, &bend(round(a, 0.12, 0.10), round(a + 0.3, 0.52, -0.02), 0.09, 0.05), 0.075, 0.03, if live { SAPPY } else { bark });
            }
            match state {
                0 => {
                    for i in 0..3 {
                        let a = i as f32 * TAU / 3.0;
                        let twist: Vec<Vec3> = (0..=9).map(|k| k as f32 / 9.0).map(|t| round(a + t * 3.6, 0.17 * (1.0 - t * 0.55), t * 0.98)).collect();
                        root(fit, &twist, 0.095, 0.05, SAPPY);
                    }
                    let mut head = Shape::default();
                    head.at(Transform::from_xyz(0.0, 0.88, 0.0), |s| {
                        s.bulb(Vec3::ZERO, 0.23, 0.42, SAP);
                        for i in 0..5 {
                            let a = i as f32 * TAU / 5.0;
                            root(s, &[round(a, 0.10, -0.02), round(a, 0.25, 0.16), round(a, 0.10, 0.44)], 0.045, 0.012, ROOT);
                        }
                    });
                    m.living.push((head, Life::Breath { wide: 0.05, high: 0.02, every: 1.5 }));
                    m.light = Some((v(0.0, 1.1, 0.4), SAP_LIGHT, 20_000.0));
                }
                2 => {
                    fit.lathe(&[(0.0, 0.24, 0.6), (0.22, 0.20, 0.9), (0.24, 0.0, 1.0)], 8, ROOT, 0.05, seed);
                    let mut shoot = Shape::default();
                    let twist: Vec<Vec3> = (0..=7).map(|k| k as f32 / 7.0).map(|t| round(t * 4.2, 0.10 * (1.0 - t), 0.2 + t * 0.46)).collect();
                    root(&mut shoot, &twist, 0.075, 0.03, SPROUT);
                    shoot.bulb(v(0.0, 0.62, 0.0), 0.10, 0.18, SAP);
                    for side in [-1.0f32, 1.0] {
                        shoot.shard(v(0.0, 0.42, 0.0), v(side * 0.26, 0.60, 0.06), 0.05, 4, SPROUT);
                    }
                    m.living.push((shoot, Life::Breath { wide: 0.05, high: 0.14, every: 0.6 }));
                    m.light = Some((v(0.0, 0.8, 0.4), SPORE_LIGHT, 12_000.0));
                }
                _ => {
                    fit.lathe(&[(0.0, 0.24, 0.6), (0.22, 0.20, 0.9), (0.25, 0.19, 1.0), (0.24, 0.0, 1.0)], 8, bark, 0.05, seed);
                    if state == 1 {
                        fit.at(Transform::from_xyz(0.0, 0.255, 0.0), |s| pool(s, 0.0, 0.15, SAP, 1.0));
                        fit.at(Transform::from_xyz(0.26, 0.0, 0.18), |s| pool(s, 0.016, 0.17, SAP, 0.9));
                    }
                    let lie = Transform::from_xyz(-0.10, 0.07, 0.32).with_rotation(Quat::from_rotation_y(0.5) * Quat::from_rotation_z(-FRAC_PI_2));
                    fit.at(lie, |s| s.tube(&[v(0.0, -0.30, 0.0), v(0.03, 0.0, 0.02), v(0.0, 0.30, 0.0)], 0.07, 0.04, 6, bark));
                }
            }
        }
        "heart" => {
            let dead = state > 0;
            let (bark, high) = if dead { (HUSK, 0.45) } else { (SAPPY, 1.0) };
            for i in 0..7 {
                let a = i as f32 * TAU / 7.0;
                let arc = [round(a, 0.66, -0.02), round(a + 0.3, 0.50, 0.42 * high), round(a + 0.7, 0.24, 0.95 * high), round(a + 1.2, 0.05, 1.25 * high)];
                root(fit, &arc, 0.10, 0.045, bark);
            }
            pool(fit, 0.012, 0.66, ROT, 0.9);
            if !dead {
                let mut beat = Shape::default();
                beat.at(Transform::from_xyz(0.0, 0.28, 0.0), |s| s.bulb(Vec3::ZERO, 0.34, 0.72, SAP));
                m.living.push((beat, Life::Breath { wide: 0.10, high: 0.06, every: 1.1 }));
                m.light = Some((v(0.0, 0.8, 0.6), SAP_LIGHT, 45_000.0));
            }
        }
        "root" => {
            if state > 0 {
                for side in [-1.0f32, 1.0] {
                    for i in 0..3 {
                        let z = (i as f32 - 1.0) * 0.16;
                        root(fit, &[v(side * 0.52, 0.55 - 0.12 * i as f32, z), v(side * 0.40, 0.16, z + 0.06), v(side * 0.30, 0.02, z * 2.4)], 0.07, 0.03, HUSK);
                    }
                }
            } else {
                for i in 0..5 {
                    let x = (i as f32 - 2.0) * 0.22;
                    let sway = if i % 2 == 0 { 0.13 } else { -0.13 };
                    let up: Vec<Vec3> = (0..=6).map(|k| k as f32 / 6.0).map(|t| v(x + sway * (t * 5.0).sin(), t * 1.62, 0.12 * (t * 6.0 + i as f32).cos())).collect();
                    root(fit, &up, 0.105, 0.075, if i % 2 == 0 { SAPPY } else { ROOT });
                }
                for (y, lean) in [(0.32, 0.18), (0.78, -0.20), (1.22, 0.14)] {
                    root(fit, &[v(-0.54, y - lean, 0.05), v(-0.15, y + 0.05, 0.20), v(0.15, y - 0.04, 0.18), v(0.54, y + lean, 0.02)], 0.075, 0.075, ROOT);
                }
                for i in 0..4 {
                    let out = 0.10 + 0.06 * r(i);
                    let at = v(0.8 * r(10 + i) - 0.4, 0.25 + 0.35 * i as f32, 0.17);
                    fit.shard(at, at + v(0.05, 0.10, out), 0.035, 4, STALK);
                }
            }
        }
        "dark" => {
            if state > 0 {
                for i in 0..6 {
                    let at = round(i as f32 * 1.05 + r(i), 0.42, 0.0);
                    fit.bulb(at, 0.06 + 0.03 * r(10 + i), 0.06, MURK);
                }
            } else {
                let mut mass = Shape::default();
                mass.lathe(&[(0.0, 0.70, 0.7), (0.5, 0.66, 0.9), (1.0, 0.56, 1.0), (1.4, 0.34, 1.1), (1.55, 0.0, 1.2)], 9, MURK, 0.10, seed);
                for i in 0..16 {
                    let (a, y) = (i as f32 * 2.4, 0.12 + 1.25 * r(i));
                    let far = 0.66 - 0.16 * y;
                    let tip = round(a + 0.2, far + 0.20, y + 0.16 * (r(20 + i) - 0.3));
                    mass.shard(round(a, far - 0.06, y), tip, 0.075, 4, MURK);
                }
                m.living.push((mass, Life::Breath { wide: 0.035, high: 0.03, every: 2.7 }));
            }
        }
        "glowcap" => {
            pool(fit, 0.012, 0.44, ROT, 1.0);
            for i in 0..7 {
                let a = i as f32 * TAU / 7.0;
                mushroom(fit, round(a, 0.38, 0.0), 0.07, 0.12 + 0.08 * r(i), 0.0, GLOWCAP);
            }
            if state > 0 {
                let mut lamp = Shape::default();
                mushroom(&mut lamp, Vec3::ZERO, 0.32, 0.92, 0.0, GLOWCAP);
                m.living.push((lamp, Life::Breath { wide: 0.03, high: 0.03, every: 2.4 }));
                for i in 0..3 {
                    puffs_up(&mut m, round(i as f32 * 2.1, 0.25, 0.6), 0.03, GLOWCAP, 1.9, i as f32 / 3.0);
                }
                m.light = Some((v(0.0, 1.2, 0.3), GLOW_LIGHT, 60_000.0));
            } else {
                fit.lathe(&[(0.0, 0.10, 0.6), (0.10, 0.08, 0.9), (0.105, 0.0, 1.0)], 7, STALK, 0.0, 0);
            }
        }
        "about_spores" => {
            for i in 0..9 {
                puffs_up(&mut m, round(i as f32 * 2.4, 0.22 + 0.2 * r(i), 0.45 + 0.85 * r(10 + i)), 0.05 + 0.03 * r(20 + i), SPORES, 1.2 + 0.5 * r(30 + i), i as f32 * 0.31);
            }
        }
        "about_light" => {
            let left = f32::from(state.min(10)) / 10.0;
            let mut lamp = Shape::default();
            mushroom(&mut lamp, v(0.0, 1.62, 0.0), 0.10 + 0.13 * left, 0.22 + 0.22 * left, 0.0, GLOWCAP);
            m.living.push((lamp, Life::Breath { wide: 0.05, high: 0.05, every: 0.4 + 1.6 * left }));
            m.light = Some((v(0.0, 1.9, 0.2), GLOW_LIGHT, 15_000.0 + 70_000.0 * left));
        }
        "about_risen" => {
            for i in 0..7 {
                let a = i as f32 * TAU / 7.0;
                let up = [round(a, 0.55, 0.0), round(a + 0.25, 0.44, 0.22 + 0.10 * r(i)), round(a + 0.6, 0.30, 0.10)];
                root(fit, &up, 0.05, 0.02, SAPPY);
                fit.at(Transform::from_translation(round(a + 0.45, 0.62, 0.02)), |s| lay(s, 0.004 * i as f32, 0.17, BLOSSOM, 1.0));
            }
            m.light = Some((v(0.0, 0.5, 0.4), SAP_LIGHT, 12_000.0));
        }
        _ => {}
    }
    m
}

/// A length of root along the ground, from one side of its square to another.
fn strand(m: &mut Made, sides: &str, alive: bool) {
    let t = if alive { SAPPY } else { HUSK };
    let path = way(sides);
    let steps = 8;
    let along = |t: f32| {
        let at = t * (path.len() - 1) as f32;
        let i = (at as usize).min(path.len() - 2);
        let (a, b) = (path[i], path[i + 1]);
        let k = at - i as f32;
        (a.0.lerp(b.0, k), a.1.lerp(b.1, k).normalize_or_zero())
    };
    for (n, (off, thick)) in [(0.0f32, 0.085f32), (0.15, 0.05), (-0.16, 0.055)].into_iter().enumerate() {
        let line: Vec<Vec3> = (0..=steps)
            .map(|i| i as f32 / steps as f32)
            .map(|t| {
                let (at, across) = along(t);
                let sway = off * (t * TAU + n as f32).cos() / (n as f32).cos().max(0.3);
                at + across * sway.clamp(-0.24, 0.24) + Vec3::Y * (0.05 + 0.03 * (t * TAU).cos())
            })
            .collect();
        if alive && n == 0 {
            let mut beat = Shape::default();
            root(&mut beat, &line, thick, thick, t);
            m.living.push((beat, Life::Breath { wide: 0.0, high: 0.35, every: 1.1 }));
        } else {
            root(&mut m.fit, &line, thick, thick, if alive { ROOT } else { t });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::size;
    use super::*;

    const STATES: [(&str, u8); 7] = [("cap", 3), ("softbed", 2), ("bed", 4), ("heart", 2), ("root", 2), ("dark", 2), ("glowcap", 2)];

    #[test]
    fn everything_that_grows_is_drawn_and_every_state_of_it_looks_different() {
        for (kind, states) in STATES {
            let mut seen = Vec::new();
            for state in 0..states {
                let m = grow(kind, state, 3);
                let (lo, hi, faces) = size(&m);
                assert!(faces > 20 && faces < 3_600, "{kind}:{state} has {faces} triangles");
                let wide = if kind == "cap" { CAP_REACH + 0.2 } else { 0.95 };
                assert!(lo.x.min(lo.z) > -wide && hi.x.max(hi.z) < wide, "{kind}:{state} spreads from {lo} to {hi}");
                let look = (faces, (hi.y * 100.0) as i32, m.living.len(), m.light.is_some());
                assert!(!seen.contains(&look), "{kind}:{state} looks like another of its states");
                seen.push(look);
            }
        }
        for sides in ["ew", "ns", "ne", "nw", "se", "sw"] {
            let kind = format!("strand_{sides}");
            assert!(GROWTHS.contains(&kind.as_str()));
            assert_ne!(grow(&kind, 1, 0).living.len(), grow(&kind, 0, 0).living.len());
        }
    }

    #[test]
    fn a_way_the_root_shuts_is_shut_and_a_way_it_opens_can_be_stepped_through() {
        let high = |kind, state| size(&grow(kind, state, 1)).1.y;
        assert!(high("root", 0) > 1.4 && high("root", 1) < 0.7);
        assert!(high("dark", 0) > 1.4 && high("dark", 1) < 0.2);
    }

    #[test]
    fn a_cap_shows_how_far_it_breathes() {
        let all = include_str!("../../../../balance/balance.toml");
        let reach = all.lines().find_map(|l| l.strip_prefix("cap_reach")?.trim().strip_prefix('=')?.split('#').next()?.trim().parse::<f32>().ok());
        assert_eq!(reach, Some(CAP_REACH));
    }

    #[test]
    fn a_carried_light_goes_down_as_it_goes_out() {
        let bright = |tenths| grow("about_light", tenths, 0).light.unwrap().2;
        assert!(bright(10) > 1.8 * bright(4) && bright(4) > bright(1));
    }
}

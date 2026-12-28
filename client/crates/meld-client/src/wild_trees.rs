//! The trees and cacti of the Shifting Lands. They are made of the same tiles as the town's
//! (`trees`), but there can be thousands of them, so a few shapes and four materials do for all.

use std::f32::consts::TAU;

use bevy::prelude::*;

use crate::delve_air::roll;
use crate::overworld::hash_pick;
use crate::settle::Settled;
use crate::trees::{dress, hides, window, Clump, Fine, Shape, Tile, TILE};
use crate::world_render::{gust_response, load_tiled, Sky};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Species {
    Oak,
    Birch,
    Pine,
    Willow,
    Dead,
    RedMaple,
    AmberMaple,
    GoldBirch,
    Cypress,
    Drowned,
    Spruce,
    SnowSpruce,
    SnowDead,
    Saguaro,
    Columns,
    Barrels,
    Blossom,
}

/// What an obstacle of this kind grows as, there. Listed twice is twice as common.
fn species(kind: &str, biome: &str) -> Option<&'static [Species]> {
    use Species::*;
    Some(match kind {
        "tree" if biome == "hearth_plains" => &[Blossom, Blossom, GoldBirch],
        "tree" => &[Oak, Oak, Birch, Pine, Pine, Willow, Dead],
        "amber_tree" => &[RedMaple, AmberMaple, AmberMaple, GoldBirch],
        "mire_tree" => &[Cypress, Cypress, Drowned],
        "snow_tree" => &[SnowSpruce, SnowSpruce, SnowSpruce, Spruce, SnowDead],
        "cactus" => &[Saguaro, Saguaro, Columns, Barrels],
        _ => return None,
    })
}

const ALL: [Species; 17] = [
    Species::Oak, Species::Birch, Species::Pine, Species::Willow, Species::Dead, Species::RedMaple, Species::AmberMaple,
    Species::GoldBirch, Species::Cypress, Species::Drowned, Species::Spruce, Species::SnowSpruce, Species::SnowDead,
    Species::Saguaro, Species::Columns, Species::Barrels, Species::Blossom,
];

impl Species {
    /// The heights it is made at. Anything between is the nearest of them, a little scaled, so
    /// that a pixel is the same size on all of them.
    fn heights(self) -> &'static [f32] {
        match self {
            Species::Saguaro | Species::Columns => &[2.8, 3.7],
            Species::Barrels => &[1.3],
            _ => &[4.6, 6.2, 8.3],
        }
    }

    fn sways(self) -> bool {
        !matches!(self, Species::Saguaro | Species::Columns | Species::Barrels)
    }
}

const WILD_LEAVES: Fine = Fine { core: (6, 4), least: 9.0, more: 7.0, size: 1.0 };
/// For a tree too far off for its leaves to be told apart.
const FAR_LEAVES: Fine = Fine { core: (5, 2), least: 4.0, more: 3.0, size: 1.5 };

struct Grown {
    shape: Shape,
    /// Roughly what it covers, for telling who is behind it.
    clumps: Vec<Clump>,
}

impl Grown {
    fn dress(&mut self, leaves: (Tile, Tile), seed: u32) {
        let fine = if self.shape.plain { FAR_LEAVES } else { WILD_LEAVES };
        dress(std::array::from_mut(&mut self.shape), &self.clumps, leaves, seed, fine);
    }

    /// How many of something to hang on it, and how wide each is.
    fn few(&self, n: u32) -> (u32, f32) {
        if self.shape.plain { (n.div_ceil(2), 1.7) } else { (n, 1.0) }
    }
}

fn round(a: f32, far: f32, y: f32) -> Vec3 {
    Vec3::new(a.sin() * far, y, a.cos() * far)
}

/// A piece of the tile `(from its left, how wide)`, hanging from `top` down along `way`.
fn hang(s: &mut Shape, top: Vec3, way: Vec3, side: Vec3, tile: Tile, (left, wide): (f32, f32), long: f32, n: Vec3, light: [f32; 2]) {
    let (half, end) = (side * wide * TILE * 0.5, top + way * long);
    let v = (long / TILE).min(1.0);
    let [low, high] = light;
    s.quad([end - half, end + half, top + half, top - half], [n; 4], tile, [left, 1.0 - v, left + wide, 1.0], [low, low, high, high]);
}

fn grow(species: Species, h: f32, seed: u32, plain: bool) -> Grown {
    use Species::*;
    let r = |i: u32| roll(seed, i);
    let mut g = Grown { shape: if plain { Shape::plain() } else { Shape::default() }, clumps: Vec::new() };
    match species {
        Oak => broad(&mut g, h, seed, (Tile::Oak, Tile::OakMass, Tile::Bark), 1.0),
        RedMaple => broad(&mut g, h, seed, (Tile::Red, Tile::RedMass, Tile::Bark), 0.95),
        AmberMaple => broad(&mut g, h, seed, (Tile::Amber, Tile::AmberMass, Tile::Bark), 0.95),
        Blossom => broad(&mut g, h, seed, (Tile::Rose, Tile::RoseMass, Tile::Bark), 1.0),
        Birch => slender(&mut g, h, seed, (Tile::Spring, Tile::SpringMass)),
        GoldBirch => slender(&mut g, h, seed, (Tile::Gold, Tile::GoldMass)),
        Pine => needles(&mut g, h, seed, |_| Tile::Needles),
        Spruce => needles(&mut g, h, seed, |i| if i % 3 == 0 { Tile::Needles } else { Tile::Snowy }),
        SnowSpruce => needles(&mut g, h, seed, |_| Tile::Snowy),
        Willow => willow(&mut g, h, seed),
        Dead => bare(&mut g, h, seed, None),
        SnowDead => bare(&mut g, h, seed, Some((Tile::SnowMass, 0.55))),
        Cypress => cypress(&mut g, h, seed, true),
        Drowned => cypress(&mut g, h, seed, false),
        Saguaro => {
            let turn = r(0) * TAU;
            column(&mut g.shape, &[Vec3::ZERO, round(turn, 0.05, h * 0.5), Vec3::Y * h], h * 0.115, seed % 2);
            for i in 0..3 {
                let a = turn + i as f32 * 2.2 + r(3 + i) * 0.6;
                let (low, up) = (h * (0.32 + 0.13 * i as f32), h * (0.20 + 0.16 * r(6 + i)));
                let out = h * 0.27;
                let way = [
                    round(a, 0.0, low),
                    round(a, out * 0.75, low + h * 0.015),
                    round(a, out, low + h * 0.08),
                    round(a, out, low + h * 0.08 + up),
                ];
                column(&mut g.shape, &way, h * 0.075, i % 2);
            }
        }
        Columns => {
            for i in 0..6 {
                let a = i as f32 * 1.26 + r(i) * 0.5;
                let far = if i == 5 { 0.0 } else { 0.62 + 0.25 * r(10 + i) };
                let tall = h * if i == 5 { 1.0 } else { 0.45 + 0.4 * r(20 + i) };
                let foot = round(a, far, 0.0);
                column(&mut g.shape, &[foot, foot * 1.15 + Vec3::Y * tall * 0.5, foot * 1.2 + Vec3::Y * tall], 0.25 + 0.06 * r(30 + i), i % 2);
            }
        }
        Barrels => {
            for i in 0..4 {
                let a = i as f32 * 2.1 + r(i) * 0.5;
                let size = h * if i == 3 { 0.55 } else { 0.34 + 0.12 * r(20 + i) };
                barrel(&mut g.shape, round(a, if i == 3 { 0.0 } else { h * 0.72 }, 0.0), size, i % 2);
            }
        }
    }
    if g.clumps.is_empty() {
        g.clumps.push(Clump { at: Vec3::Y * h * 0.5, r: h * 0.18, tall: 2.0 });
    }
    g
}

fn shade(h: f32) -> impl Fn(f32) -> f32 + Copy {
    move |y| (0.55 + 0.5 * (y / (h * 0.2))).min(1.0) * (1.25 - y / h).clamp(0.45, 1.0)
}

fn roots(s: &mut Shape, turn: f32, thick: f32, n: u32, out: f32, bark: Tile, light: impl Fn(f32) -> f32 + Copy) {
    for i in 0..if s.plain { 0 } else { n } {
        let a = turn + i as f32 / n as f32 * TAU;
        let way = [(round(a, thick * 0.3, thick * 2.6), thick * 0.7), (round(a, thick * out * 0.5, thick * 0.6), thick * 0.5), (round(a + 0.2, thick * out, -0.25), thick * 0.2)];
        s.limb(&way, 4, bark, light);
    }
}

/// An oak or a maple: a wide crown on a stout trunk.
fn broad(g: &mut Grown, h: f32, seed: u32, (leaf, mass, bark): (Tile, Tile, Tile), wide: f32) {
    let r = |i: u32| roll(seed, i);
    let (turn, thick, light) = (r(0) * TAU, h * 0.052, shade(h));
    let lean = round(turn, h * 0.05, 0.0);
    let fork = lean + Vec3::Y * h * 0.42;
    roots(&mut g.shape, turn, thick, 4, 3.4, bark, light);
    let trunk = [(Vec3::Y * -0.8, thick * 1.5), (Vec3::Y * h * 0.06, thick * 1.15), (lean * 1.4 + Vec3::Y * h * 0.22, thick * 0.95), (fork, thick * 0.8)];
    g.shape.limb(&trunk, 6, bark, light);
    for i in 0..5 {
        let a = turn + (i as f32 + 0.4 * (r(40 + i) - 0.5)) / 5.0 * TAU;
        let at = lean + round(a, h * 0.225 * wide * (0.9 + 0.25 * r(50 + i)), h * (0.57 + 0.09 * (r(60 + i) - 0.5)));
        g.clumps.push(Clump { at, r: h * 0.195 * wide * (0.9 + 0.2 * r(70 + i)), tall: 0.8 });
        if i % 2 == 0 {
            g.shape.limb(&[(fork - Vec3::Y * 0.2, thick * 0.6), (at, thick * 0.25)], 4, bark, light);
        }
    }
    g.clumps.push(Clump { at: lean + round(turn, h * 0.03, h * 0.80), r: h * 0.205 * wide, tall: 0.85 });
    g.dress((leaf, mass), seed);
}

/// A birch: small masses of leaves up one pale stem.
fn slender(g: &mut Grown, h: f32, seed: u32, leaves: (Tile, Tile)) {
    let r = |i: u32| roll(seed, i);
    let (turn, thick, light) = (r(0) * TAU, h * 0.026, shade(h));
    let at = |t: f32| round(turn, h * 0.08 * t * t, h * 0.92 * t) + round(turn + 1.6, h * 0.018 * (t * 7.0).sin(), 0.0);
    let way: Vec<_> = (0..=5).map(|i| i as f32 / 5.0).map(|t| (if t == 0.0 { Vec3::Y * -0.8 } else { at(t) }, thick * (1.3 - t))).collect();
    g.shape.limb(&way, 5, Tile::Birch, |y| light(y).max(0.6));
    for i in 0..7 {
        let t = 0.42 + 0.55 * i as f32 / 6.0;
        let far = h * 0.115 * (1.1 - t * 0.75);
        let full = 0.128 * (1.0 - ((t - 0.62) * 1.3).powi(2));
        g.clumps.push(Clump { at: at(t) + round(turn + i as f32 * 2.4, far, 0.0), r: h * full * (0.92 + 0.2 * r(70 + i)), tall: 0.85 });
    }
    g.dress(leaves, seed);
}

/// A pine or a spruce: skirts of boughs, one over the next.
fn needles(g: &mut Grown, h: f32, seed: u32, tile: impl Fn(u32) -> Tile) {
    let r = |i: u32| roll(seed, i);
    let (turn, light) = (r(0) * TAU, shade(h));
    g.shape.limb(&[(Vec3::Y * -0.8, h * 0.045), (Vec3::Y * h * 0.05, h * 0.036), (Vec3::Y * h * 0.4, h * 0.026)], 5, Tile::Bark, light);
    let skirts = (h * 0.78).round().max(4.0) as u32;
    let mut k = 0;
    for i in 0..skirts {
        let t = i as f32 / skirts as f32;
        let out = h * (0.265 * (1.0 - t).powf(0.85) + 0.025) * (0.94 + 0.12 * r(10 + i));
        let low = h * (0.13 + 0.77 * t);
        let top = (low + out * 0.72 + h * 0.05).min(h);
        let glow = 0.62 + 0.42 * t;
        let sides = if g.shape.plain { 4 } else { 6 };
        for s in 0..sides {
            let [a, b] = [s, s + 1].map(|s| turn + i as f32 * 0.5 + s as f32 / sides as f32 * TAU);
            let p = [round(a, out * 0.78, low + out * 0.12), round(b, out * 0.78, low + out * 0.12), round(b, 0.02, top), round(a, 0.02, top)];
            let n = [a, b, b, a].map(|a| round(a, 1.0, 0.7));
            let (u, v) = (window(s as f32 * 0.31, 0.5), (p[0].distance(p[3]) / TILE).min(1.0));
            g.shape.quad(p, n, Tile::NeedleMass, [u, 1.0 - v, u + 0.5, 1.0], [glow * 0.45, glow * 0.45, glow * 0.8, glow * 0.8]);
        }
        let slope = Vec2::new(out, low - top);
        let long = slope.length().min(TILE);
        let slope = slope.normalize();
        let (n, wide) = g.few((out * TAU / (TILE * 0.78)).ceil().max(4.0) as u32);
        for b in 0..n {
            let a = turn + i as f32 * 0.7 + (b as f32 + 0.35 * r(200 + k)) / n as f32 * TAU;
            let way = round(a, slope.x, slope.y);
            let end = round(a, out * (0.95 + 0.12 * r(300 + k)), low);
            let up = round(a, 0.55, 1.0);
            hang(&mut g.shape, end - way * long, way, round(a + TAU / 4.0, wide, 0.0), tile(k), (0.0, 1.0), long, up, [glow, glow * 0.82]);
            k += 1;
        }
        if i % 2 == 0 {
            g.clumps.push(Clump { at: Vec3::Y * (low + out * 0.4), r: out * 0.95, tall: 1.0 });
        }
    }
}

/// A willow: a low round crown with curtains hanging from it.
fn willow(g: &mut Grown, h: f32, seed: u32) {
    let r = |i: u32| roll(seed, i);
    let (turn, thick, light) = (r(0) * TAU, h * 0.06, shade(h));
    let fork = round(turn, h * 0.05, h * 0.45);
    roots(&mut g.shape, turn, thick, 4, 3.4, Tile::Bark, light);
    g.shape.limb(&[(Vec3::Y * -0.8, thick * 1.4), (round(turn + 2.0, h * 0.03, h * 0.2), thick), (fork, thick * 0.85)], 6, Tile::Bark, light);
    for i in 0..4 {
        let a = turn + (i as f32 + 0.4 * r(40 + i)) / 4.0 * TAU;
        let at = fork + round(a, h * 0.20, h * 0.18);
        g.clumps.push(Clump { at, r: h * 0.20, tall: 0.72 });
        g.shape.limb(&[(fork - Vec3::Y * 0.2, thick * 0.6), (at, thick * 0.25)], 4, Tile::Bark, light);
    }
    g.clumps.push(Clump { at: fork + Vec3::Y * h * 0.30, r: h * 0.225, tall: 0.7 });
    g.dress((Tile::WillowLeaf, Tile::SpringMass), seed);
    let mut k = 0;
    for (far, high, glow) in [(0.26, 0.72, 0.95), (0.36, 0.60, 0.85), (0.40, 0.42, 0.7), (0.24, 0.50, 0.5)] {
        let (n, wide) = g.few((far * h * TAU / (TILE * 0.95)).ceil() as u32);
        for i in 0..n {
            let a = turn + far * 9.0 + (i as f32 + 0.4 * r(100 + k)) / n as f32 * TAU;
            let top = round(a, h * far * (0.94 + 0.12 * r(140 + k)), h * (high + 0.05 * (r(180 + k) - 0.5)));
            let way = round(a, 0.12, -1.0).normalize();
            hang(&mut g.shape, top + fork * Vec3::new(1.0, 0.0, 1.0), way, round(a + TAU / 4.0, wide, 0.0), Tile::Willow, (0.0, 1.0), TILE.min(top.y - 0.1), round(a, 1.0, 0.8), [glow * 0.75, glow]);
            k += 1;
        }
    }
}

/// A dead tree, with snow lying on it or not.
fn bare(g: &mut Grown, h: f32, seed: u32, snow: Option<(Tile, f32)>) {
    let r = |i: u32| roll(seed, i);
    let (turn, thick) = (r(0) * TAU, h * 0.05);
    let light = |y: f32| (0.6 + 0.4 * (y / (h * 0.2))).min(1.0);
    let bend = |t: f32| round(turn, h * 0.07 * (t * 5.0).sin(), h * 0.72 * t);
    roots(&mut g.shape, turn, thick, 5, 3.8, Tile::Dead, light);
    g.shape.limb(&[(Vec3::Y * -0.8, thick * 1.5), (bend(0.2), thick), (bend(0.55), thick * 0.75), (bend(1.0), thick * 0.35)], 6, Tile::Dead, light);
    let mut limbs = Vec::new();
    for i in 0..6 {
        let t = 0.42 + 0.095 * i as f32;
        let a = turn + i as f32 * 2.4 + r(10 + i) * 0.5;
        let long = h * (0.36 - 0.035 * i as f32);
        let (from, elbow) = (bend(t), bend(t) + round(a, long * 0.55, long * 0.22));
        let tip = elbow + round(a + 0.5, long * 0.45, long * 0.55);
        g.shape.limb(&[(from, thick * 0.55), (elbow, thick * 0.4), (tip, thick * 0.1)], 4, Tile::Dead, light);
        g.shape.limb(&[(elbow, thick * 0.3), (elbow + round(a - 0.7, long * 0.4, long * 0.2), thick * 0.08)], 3, Tile::Dead, light);
        limbs.push((from, elbow, tip));
    }
    let Some((tile, glow)) = snow else { return };
    for (from, elbow, tip) in limbs {
        let up = Vec3::Y * thick * 0.42;
        g.shape.limb(&[(from + up, thick * 0.2), (elbow + up, thick * 0.42), (elbow.lerp(tip, 0.7) + up * 0.6, thick * 0.12)], 4, tile, |_| 1.0 + glow);
    }
}

/// A swamp cypress: wide at the foot, with flat shelves of leaves and moss hanging under them.
fn cypress(g: &mut Grown, h: f32, seed: u32, leafy: bool) {
    let r = |i: u32| roll(seed, i);
    let (turn, thick, light) = (r(0) * TAU, h * 0.05, shade(h));
    roots(&mut g.shape, turn, thick * 1.25, 7, 4.2, Tile::Bark, light);
    let bend = |t: f32| round(turn, h * 0.06 * (t * 4.0).sin(), h * 0.86 * t);
    g.shape.limb(&[(Vec3::Y * -0.8, thick * 2.6), (bend(0.10), thick * 1.7), (bend(0.28), thick), (bend(0.65), thick * 0.7), (bend(1.0), thick * 0.4)], 7, Tile::Bark, light);
    let (mut k, strands) = (0, g.few(5).0);
    let mut moss = |s: &mut Shape, at: Vec3, spread: f32, n: u32| {
        for i in 0..n {
            let a = turn + i as f32 / n as f32 * TAU + r(400 + k);
            let top = at + round(a, spread, 0.0);
            let side = round(a + TAU / 4.0 + 0.6 * (r(440 + k) - 0.5), 1.0, 0.0);
            hang(s, top, Vec3::NEG_Y, side, Tile::Moss, (0.5 * (k % 2) as f32, 0.5), TILE.min(top.y - 0.2), round(a, 1.0, 0.6), [0.75, 0.95]);
            k += 1;
        }
    };
    for i in 0..5 {
        let t = 0.52 + 0.115 * i as f32;
        let a = turn + i as f32 * 2.4 + r(20 + i) * 0.4;
        let far = if i == 4 { 0.02 } else { 0.30 - 0.05 * i as f32 };
        let at = bend(t) + round(a, h * far, h * 0.07);
        g.shape.limb(&[(bend(t - 0.04), thick * 0.55), (bend(t).lerp(at, 0.55) + Vec3::Y * h * 0.02, thick * 0.4), (at, thick * 0.15)], 4, Tile::Bark, light);
        let wide = h * if i == 4 { 0.20 } else { 0.17 + 0.03 * r(30 + i) };
        if leafy {
            g.clumps.push(Clump { at, r: wide, tall: 0.42 });
            moss(&mut g.shape, at - Vec3::Y * wide * 0.15, wide * 0.72, strands);
        } else {
            for along in [0.45, 0.75, 1.0] {
                moss(&mut g.shape, bend(t).lerp(at, along), 0.08, 2);
            }
        }
    }
    if leafy {
        g.dress((Tile::Olive, Tile::OliveMass), seed);
    }
}

/// A round-topped stem of cactus along these points, with a flower on it.
fn column(s: &mut Shape, way: &[Vec3], thick: f32, flower: u32) {
    let end = way[way.len() - 1];
    let light = |y: f32| (0.7 + 0.35 * y).min(1.0);
    let mut stem: Vec<_> = way.iter().map(|p| (*p, thick)).collect();
    stem[0].0.y -= 0.3;
    stem.extend([(end + Vec3::Y * thick * 0.55, thick * 0.80), (end + Vec3::Y * thick * 0.85, thick * 0.42), (end + Vec3::Y * thick * 0.95, 0.01)]);
    s.limb(&stem, 8, Tile::Cactus, light);
    bloom(s, end + Vec3::Y * thick * 0.75, flower);
}

fn barrel(s: &mut Shape, at: Vec3, size: f32, flower: u32) {
    let ring = |y: f32, r: f32| (at + Vec3::Y * size * y, size * r);
    let way = [ring(-0.4, 0.7), ring(0.2, 0.95), ring(0.7, 1.0), ring(1.15, 0.85), ring(1.42, 0.5), ring(1.48, 0.02)];
    s.limb(&way, 9, Tile::Cactus, |y| (0.65 + 0.5 * y).min(1.0));
    bloom(s, at + Vec3::Y * size * 1.36, flower);
}

/// Two flat flowers across each other.
fn bloom(s: &mut Shape, at: Vec3, which: u32) {
    let half = TILE * 0.25;
    let left = which as f32 * 0.5;
    for side in [Vec3::X, Vec3::Z] {
        let p = [at - side * half, at + side * half, at + side * half + Vec3::Y * half, at - side * half + Vec3::Y * half];
        s.quad(p, [Vec3::Y; 4], Tile::Bloom, [left, 0.5, left + 0.5, 0.75], [1.1; 4]);
    }
}

/// Where something will grow. The world sync leaves these and [`plant`] turns them into trees,
/// because the sync already asks Bevy for as many things as a system may.
#[derive(Component)]
pub(crate) struct Seedling {
    species: Species,
    high: f32,
    turn: f32,
    phase: f32,
}

/// What an obstacle grows into, if it is a kind that grows.
pub(crate) fn seedling(kind: &str, biome: &str, id: &str, radius: f32) -> Option<Seedling> {
    let pool = species(kind, biome)?;
    let species = pool[hash_pick(id, pool.len())];
    let vary = roll(hash_pick(id, 1 << 24) as u32, 7);
    let high = match species {
        Species::Barrels => 1.1 + radius * 0.15,
        Species::Saguaro | Species::Columns => (1.8 + radius * 0.8) * (0.9 + 0.25 * vary),
        _ => ((3.6 + radius * 1.4) * (0.85 + 0.9 * vary)).clamp(4.0, 9.5),
    };
    Some(Seedling { species, high, turn: vary * 40.0 % TAU, phase: vary * 97.0 % TAU })
}

/// A tree of the wood round a dungeon, taller the further out (`t` from 0 to 1) it stands.
pub(crate) fn backdrop(amber: bool, id: &str, t: f32) -> Seedling {
    let (kind, biome) = if amber { ("amber_tree", "amber_wood") } else { ("tree", "forest") };
    let tree = seedling(kind, biome, id, 0.0).expect("a wooded kind");
    Seedling { high: (tree.high * (0.8 + 1.2 * t)).clamp(4.0, 9.5), ..tree }
}

struct Variant {
    high: f32,
    /// Close by, and from further off than leaves can be told apart.
    mesh: [Handle<Mesh>; 2],
    clumps: Vec<Clump>,
}

/// How solid leaves are drawn, from in the open to right in front of the player.
const THIN: [f32; 4] = [1.0, 0.84, 0.68, 0.505];
/// How much of their own colour they keep where no light reaches.
const SHADE: f32 = 0.05;
/// Trees further away than this do not stir, or thin.
const NEAR: f32 = 48.0;
/// From here on they are drawn plainly. Most of a forest is.
const PLAIN_FROM: f32 = 40.0;

#[derive(Resource)]
pub(crate) struct Nursery {
    grown: Vec<Vec<Variant>>,
    looks: [Handle<StandardMaterial>; THIN.len()],
}

impl Nursery {
    /// The variant nearest this height, and how much to scale it.
    fn pick(&self, species: Species, high: f32) -> (usize, f32) {
        let made = &self.grown[species as usize];
        let off = |v: &Variant| (high / v.high).ln().abs();
        let i = (0..made.len()).min_by(|a, b| off(&made[*a]).total_cmp(&off(&made[*b]))).unwrap_or(0);
        (i, high / made[i].high)
    }
}

pub(crate) fn sow(mut commands: Commands, assets: Res<AssetServer>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let picture = load_tiled(&assets, "fx/tree_tiles.png");
    let looks = THIN.map(|thin| {
        mats.add(StandardMaterial {
            base_color: Color::WHITE.with_alpha(thin),
            base_color_texture: Some(picture.clone()),
            emissive: LinearRgba::rgb(SHADE, SHADE, SHADE),
            emissive_texture: Some(picture.clone()),
            alpha_mode: AlphaMode::Mask(0.5),
            cull_mode: None,
            perceptual_roughness: 1.0,
            reflectance: 0.1,
            ..default()
        })
    });
    let grown = ALL
        .iter()
        .map(|&s| {
            let one = |(i, &high): (usize, &f32)| {
                let [near, far] = [false, true].map(|plain| grow(s, high, seed(s, i), plain));
                Variant { high, mesh: [near.shape, far.shape].map(|s| meshes.add(s.mesh())), clumps: near.clumps }
            };
            s.heights().iter().enumerate().map(one).collect()
        })
        .collect();
    commands.insert_resource(Nursery { grown, looks });
}

fn seed(s: Species, size: usize) -> u32 {
    9000 + s as u32 * 101 + size as u32 * 17
}

#[derive(Component)]
pub(crate) struct WildTree {
    species: Species,
    variant: usize,
    turn: Quat,
    phase: f32,
    thin: usize,
    far: bool,
}

pub(crate) fn plant(mut commands: Commands, nursery: Res<Nursery>, mut new: Query<(Entity, &Seedling, &mut Transform, Has<crate::WorldEntity>)>) {
    for (e, s, mut tf, in_the_world) in &mut new {
        let (variant, scale) = nursery.pick(s.species, s.high);
        let turn = Quat::from_rotation_y(s.turn);
        (tf.rotation, tf.scale) = (turn, Vec3::splat(scale));
        let settled = Settled { turn, wide: s.high * 0.07, lean: 0.0, deep: 0.1 };
        if in_the_world {
            settled.set(&mut tf);
            commands.entity(e).try_insert(settled);
        }
        commands.entity(e).try_remove::<Seedling>().try_insert((
            WildTree { species: s.species, variant, turn, phase: s.phase, thin: 0, far: true },
            Mesh3d(nursery.grown[s.species as usize][variant].mesh[1].clone()),
            MeshMaterial3d(nursery.looks[0].clone()),
        ));
    }
}

/// Lean the trees near the player on the wind, and thin the ones in front of them.
pub(crate) fn live(
    time: Res<Time>,
    session: Res<crate::Session>,
    sky: Option<Res<Sky>>,
    nursery: Res<Nursery>,
    cam: Query<&Transform, (With<Camera3d>, Without<WildTree>)>,
    who: Query<(&crate::WorldEntity, &Transform), Without<WildTree>>,
    mut trees: Query<(&mut WildTree, &mut Transform, &mut Mesh3d, &mut MeshMaterial3d<StandardMaterial>)>,
    mut since: Local<f32>,
) {
    let (Ok(cam), Some(me)) = (cam.single(), who.iter().find(|(we, _)| we.0 == session.player_id).map(|w| w.1.translation)) else { return };
    // The leaves go a quarter at a time, this often.
    const STEP: f32 = 0.09;
    *since += time.delta_secs();
    let step = *since >= STEP;
    if step {
        *since = 0.0;
    }
    let (t, wind) = (time.elapsed_secs(), sky.map_or(0.0, |s| s.wind));
    let lean = 0.07 * gust_response(wind);
    let chest = me + Vec3::Y * 1.1;
    for (mut tree, mut tf, mut mesh, mut look) in &mut trees {
        let away = tf.translation.xz().distance_squared(me.xz());
        // Not at one distance, or a tree on the line would change with every step.
        let line = if tree.far { PLAIN_FROM - 4.0 } else { PLAIN_FROM };
        let far = away > line * line;
        if far != tree.far {
            tree.far = far;
            mesh.0 = nursery.grown[tree.species as usize][tree.variant].mesh[far as usize].clone();
        }
        if away > NEAR * NEAR {
            continue;
        }
        if tree.species.sways() {
            let sway = Vec2::new((t * 0.9 * (1.0 + wind) + tree.phase).sin(), (t * 0.7 * (1.0 + wind) + tree.phase * 1.3).cos()) * lean;
            tf.rotation = Quat::from_rotation_z(sway.x) * Quat::from_rotation_x(sway.y) * tree.turn;
        }
        if !step {
            continue;
        }
        // A tree can only be in the way if it stands about as near as it is tall.
        let behind = away < 20.0 * 20.0 && {
            let back = |p: Vec3| tree.turn.inverse() * (p - tf.translation) / tf.scale.x;
            hides(&nursery.grown[tree.species as usize][tree.variant].clumps, Vec3::ZERO, back(chest), back(cam.translation))
        };
        let to = if behind { (tree.thin + 1).min(THIN.len() - 1) } else { tree.thin.saturating_sub(1) };
        if to != tree.thin {
            tree.thin = to;
            look.0 = nursery.looks[to].clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made() -> impl Iterator<Item = (Species, f32, Grown)> {
        ALL.iter().flat_map(|&s| s.heights().iter().enumerate().map(move |(i, &h)| (s, h, grow(s, h, seed(s, i), false))))
    }

    #[test]
    fn every_wooded_kind_grows_and_nothing_else_does() {
        for kind in meld_proto::obstacles::KINDS {
            let wooded = meld_proto::obstacles::WOODED.contains(kind) || *kind == "cactus";
            assert_eq!(seedling(kind, "forest", "o-1", 1.5).is_some(), wooded, "{kind}");
        }
        for (i, s) in ALL.iter().enumerate() {
            assert_eq!(*s as usize, i);
        }
    }

    #[test]
    fn a_wild_tree_is_as_tall_as_it_says_and_light_enough_for_a_forest() {
        for (s, h, g) in made() {
            let top = g.shape.pos.iter().map(|p| p[1]).fold(0.0, f32::max);
            assert!((0.75 * h..1.35 * h).contains(&top), "{s:?} of {h} is {top}");
            assert!(g.shape.pos.iter().chain(&g.shape.nor).flatten().all(|v| v.is_finite()));
            let faces = g.shape.idx.len() / 3;
            assert!(faces < 1_100, "{s:?} of {h} has {faces} triangles");
        }
    }

    /// Most of the trees on the screen are far ones, so theirs is the cost that counts.
    #[test]
    fn a_tree_far_off_is_the_same_tree_for_much_less() {
        let size = |s: &Shape| {
            let (lo, hi) = s.pos.iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min((*p).into()), h.max((*p).into())));
            hi - lo
        };
        for &s in &ALL {
            for (i, &h) in s.heights().iter().enumerate() {
                let [near, far] = [false, true].map(|plain| grow(s, h, seed(s, i), plain).shape);
                let (a, b) = (near.idx.len() / 3, far.idx.len() / 3);
                assert!(b < 130 || b * 10 <= a * 6 && b < 400, "{s:?} of {h}: {a} triangles close by, {b} far off");
                let ratio = size(&far) / size(&near);
                assert!((0.8..1.2).contains(&ratio.y), "{s:?} of {h} is {ratio} the size far off");
                assert!((0.7..1.4).contains(&ratio.x) && (0.7..1.4).contains(&ratio.z), "{s:?} of {h} is {ratio} the size far off");
            }
        }
    }

    /// A pixel is the same size on every tree, give or take a fifth.
    #[test]
    fn nothing_is_stretched_far_from_the_size_it_was_made_at() {
        let nursery = Nursery {
            grown: ALL
                .iter()
                .map(|s| s.heights().iter().map(|&high| Variant { high, mesh: default(), clumps: Vec::new() }).collect())
                .collect(),
            looks: default(),
        };
        for (kind, biome) in [("tree", "forest"), ("tree", "hearth_plains"), ("amber_tree", ""), ("mire_tree", ""), ("snow_tree", ""), ("cactus", "")] {
            for i in 0..400 {
                let s = seedling(kind, biome, &format!("o-{i}"), 1.1 + 1.7 * (i % 20) as f32 / 19.0).unwrap();
                let (_, scale) = nursery.pick(s.species, s.high);
                assert!((0.8..1.25).contains(&scale), "{:?} of {} is scaled {scale}", s.species, s.high);
            }
        }
    }
}

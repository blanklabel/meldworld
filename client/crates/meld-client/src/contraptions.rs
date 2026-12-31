//! Traps and puzzle pieces as solid things (DG-80). Their stone is cut from the sheet of the
//! floor they stand on, and their fittings from `contraptions.png`, which
//! `scripts/make_contraption_tiles.py` draws. A trap belongs to the wall nearest it: that is
//! where its darts, its fire, its acid, its chain or its brambles come from.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::delve_build::{cap, ground, small, stuff, tile, Shape, Tile};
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
const FLESH: Tile = small(6);
const PLUM: Tile = small(7);
const RED_BROTH: Tile = small(8);
const BLUE_BROTH: Tile = small(9);
const PLUM_BROTH: Tile = small(10);
const SPLAT: Tile = small(11);
const SHADE: Tile = small(12);
const GULLET: Tile = small(13);
const HOT: Tile = cap(8);
const RED: Tile = cap(9);
const BLUE: Tile = cap(10);
const AMBER: Tile = cap(11);
const GREEN: Tile = cap(12);
const VIOLET: Tile = cap(13);
const SPARK: Tile = cap(14);
const SOOT: Tile = cap(15);
const RED_DIM: Tile = cap(16);
const BLUE_DIM: Tile = cap(17);
const AMBER_DIM: Tile = cap(18);
const GREEN_DIM: Tile = cap(19);
const VIOLET_DIM: Tile = cap(20);
const STEEL: Tile = cap(21);
const STEAM: Tile = cap(22);
const VELVET: Tile = tile(0, 1, 1);
const LINEN: Tile = tile(1, 1, 1);
const HEAP: Tile = tile(2, 1, 1);
const GLAZE: Tile = tile(3, 1, 1);
const ICING: Tile = tile(4, 1, 1);
const TONGUE: Tile = tile(5, 1, 1);
const SILVER: Tile = tile(6, 1, 1);
const WINE: Tile = tile(7, 1, 1);
const CLOUD: Tile = tile(3, 2, 1);

/// Traps, which lie on the floor.
pub(crate) const TRAPS: [&str; 6] = ["pit", "dart", "snare", "rune", "acid", "thorns"];
/// What there is on the All-Father's floor and nowhere else (DG-89). All of it is alive.
pub(crate) const SOFT: [&str; 9] = ["skin", "skin_plum", "gulp", "spout", "drip", "splat", "pool_red", "pool_blue", "pool_plum"];
/// Puzzle pieces. Each is drawn at rest and at work.
pub(crate) const PIECES: [&str; 9] = ["lever", "plate", "key", "pedestal", "block", "door", "gate", "mover", "burrow"];
/// Termina's railway (DG-95). Each may have more than two states.
pub(crate) const YARD: [&str; 20] = [
    "rail_ew", "rail_ns", "rail_ne", "rail_nw", "rail_se", "rail_sw", "tunnel_n", "tunnel_s", "tunnel_e", "tunnel_w",
    "points", "lamp", "live", "signal_1", "signal_2", "signal_3", "signal_4", "signal_box", "den", "wreck",
];
/// What is on offer on Slake's floor (DG-97). Each may have more than two states.
pub(crate) const FEAST: [&str; 21] = [
    "runner_n", "runner_m", "runner_s", "runner_n_tip", "runner_m_tip", "runner_s_tip", "censer", "table", "table_w", "table_e",
    "platter", "dish_1", "dish_2", "dish_3", "seat_1", "seat_2", "seat_3", "seating", "carried_1", "carried_2", "carried_3",
];
/// How high the table stands, for what is set on it.
pub(crate) const TABLE_HIGH: f32 = 0.62;
pub(crate) const TRAINS: [&str; 2] = ["train_engine", "train_car"];

#[path = "growths.rs"]
mod growths;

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
    living: Vec<(Shape, Life)>,
    /// What can be seen through.
    mist: Vec<(Shape, Life)>,
    light: Option<(Vec3, Color, f32)>,
}

fn counts(kind: &str) -> bool {
    YARD.contains(&kind) || FEAST.contains(&kind) || growths::is(kind)
}

/// How a part of something alive moves.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Life {
    /// In and out by these shares of itself, once in so many seconds.
    Breath { wide: f32, high: f32, every: f32 },
    /// Stands until the way is open, and then lies down.
    Skin,
    /// Falls from this high, over and over.
    Drop { from: f32, every: f32 },
    /// Comes down from this high once, when it is let go of.
    Fall { from: f32 },
    /// The shadow of that, which grows as it nears.
    Shade,
    /// Goes up this high and starts again.
    Climb { high: f32, every: f32, lag: f32 },
    /// Here every other while.
    Flicker { every: f32, odd: bool },
    /// Smoke, rising from a place and trailing behind it.
    Puff { at: [f32; 3], drift: f32, every: f32, lag: f32 },
}

impl Life {
    /// Where a part is `t` seconds in, `down` being how far the skin has lain down.
    fn pose(self, t: f32, down: f32) -> Transform {
        match self {
            Life::Breath { wide, high, every } => {
                let k = (t / every * TAU).sin();
                Transform::from_scale(v(1.0 + wide * k, 1.0 + high * k, 1.0 + wide * k))
            }
            Life::Skin => {
                let k = (t * 1.3).sin();
                let tall = (1.0 + 0.035 * k).lerp(0.07, down);
                Transform::from_scale(v(1.0, tall, 1.0 - 0.04 * k + 0.08 * down))
            }
            Life::Drop { from, every } => {
                let k = (t / every).fract();
                let fall = ((k - 0.5).max(0.0) * 2.0).powi(2) * 1.6;
                let size = (k * 2.0).min(1.0) * f32::from(fall < 1.0);
                Transform::from_xyz(0.0, from * (1.0 - fall.min(1.0)), 0.0).with_scale(v(size, size * (1.0 + fall), size))
            }
            Life::Fall { from } => {
                let size = f32::from(down > 0.0);
                Transform::from_xyz(0.0, from * (1.0 - down * down), 0.0).with_scale(v(size, size * (1.0 + 0.25 * (1.0 - down)), size))
            }
            Life::Shade => {
                let k = 1.0 + 0.2 * (t / 2.6 * TAU).sin() + 2.6 * down;
                Transform::from_scale(v(k, 1.0, k))
            }
            Life::Climb { high, every, lag } => Transform::from_xyz(0.0, (t / every + lag).fract() * high, 0.0),
            Life::Flicker { every, odd } => Transform::from_scale(Vec3::splat(f32::from(((t / every) as u32 % 2 == 1) == odd))),
            Life::Puff { at, drift, every, lag } => {
                let k = (t / every + lag).fract();
                let size = (0.5 + k) * (1.0 - k * k * k);
                Transform::from_translation(Vec3::from(at) + v(-drift * k, 0.7 * k, 0.0)).with_scale(Vec3::splat(size))
            }
        }
    }
}

/// A picture lying flat, `half` across each way.
fn lay(s: &mut Shape, y: f32, half: f32, t: Tile, shade: f32) {
    s.quad([v(-half, y, half), v(half, y, half), v(half, y, -half), v(-half, y, -half)], t, [0.0, 0.0, 1.0, 1.0], [shade; 4]);
}

/// A disc of a material, at one height.
fn pool(s: &mut Shape, y: f32, r: f32, t: Tile, shade: f32) {
    s.at(Transform::from_xyz(0.0, y, 0.0), |s| s.lathe(&[(0.0, r, shade), (0.004, r, shade)], 12, t, 0.0, 0));
}

/// A disc of a liquid, seen from above in one piece.
fn still(s: &mut Shape, y: f32, r: f32, t: Tile) {
    let sides = 14;
    let at = |k: usize| round(k as f32 / sides as f32 * TAU, r, y);
    let uv = |p: Vec3| [0.5 + p.x * 0.5 / r, 0.5 + p.z * 0.5 / r];
    for k in 0..sides {
        let (a, b, c) = (at(k), at(k + 1), v(0.0, y, 0.0));
        s.cut([a, b, c, c], t, [uv(a), uv(b), uv(c), uv(c)], [1.0; 4]);
    }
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

/// One square of a skin stretched across x. Its edges are the same on both sides, so squares
/// standing in a row are one skin.
fn curtain(s: &mut Shape, t: Tile) {
    const ROWS: [(f32, f32, f32); 7] = [(0.0, 0.46, 0.5), (0.12, 0.35, 0.7), (0.35, 0.30, 0.85), (2.0 / 3.0, 0.29, 1.0), (0.85, 0.24, 1.1), (0.96, 0.13, 1.2), (1.0, 0.0, 1.25)];
    let steps = 8;
    let at = |i: usize, row: usize, side: f32| {
        let x = i as f32 / steps as f32 - 0.5;
        let (up, out, _) = ROWS[row];
        let wave = (x * TAU).cos();
        v(x, up * (1.46 + 0.11 * wave), side * out * (1.0 + 0.16 * (x * TAU + up * 3.0).cos()))
    };
    for side in [1.0f32, -1.0] {
        for row in 1..ROWS.len() {
            let base = if row > 3 { 2.0 } else { 1.0 };
            let down = |row: usize| base - ROWS[row].0 * 1.5;
            for i in 0..steps {
                let (a, b) = if side > 0.0 { (i, i + 1) } else { (i + 1, i) };
                let u = |i: usize| i as f32 / steps as f32;
                let (low, high) = (ROWS[row - 1].2, ROWS[row].2);
                s.cut(
                    [at(a, row - 1, side), at(b, row - 1, side), at(b, row, side), at(a, row, side)],
                    t,
                    [[u(a), down(row - 1)], [u(b), down(row - 1)], [u(b), down(row)], [u(a), down(row)]],
                    [low, low, high, high],
                );
            }
        }
    }
}

/// The way a length of track goes across its cell: places along it, and which way is across.
fn way(sides: &str) -> Vec<(Vec3, Vec3)> {
    let side = |c: char| match c {
        'n' => v(0.0, 0.0, -0.5),
        's' => v(0.0, 0.0, 0.5),
        'e' => v(0.5, 0.0, 0.0),
        _ => v(-0.5, 0.0, 0.0),
    };
    let mut ends = sides.chars().map(side);
    let (a, b) = (ends.next().unwrap_or_default(), ends.next().unwrap_or_default());
    if (a + b).length() < 0.1 {
        let across = (b - a).normalize().cross(Vec3::Y);
        return vec![(a, across), (b, across)];
    }
    let corner = a + b;
    let (from, to) = (a - corner, b - corner);
    let turn = from.cross(to).y.signum() * FRAC_PI_2;
    (0..=8).map(|i| Quat::from_rotation_y(turn * i as f32 / 8.0) * from).map(|r| (corner + r, r.normalize())).collect()
}

/// A bar laid along `path`, `off` to one side of it, from `y0` up to `y1`.
fn bar(s: &mut Shape, path: &[(Vec3, Vec3)], off: f32, half: f32, [y0, y1]: [f32; 2], side: Tile, top: Tile) {
    for pair in path.windows(2) {
        let ((a, na), (b, nb)) = (pair[0], pair[1]);
        let ahead = (b - a).normalize_or_zero();
        // The normal of the path may point either way; `right` may not.
        let right = |n: Vec3| if ahead.cross(Vec3::Y).dot(n) < 0.0 { -n } else { n };
        let (ra, rb) = (right(na), right(nb));
        let at = |p: Vec3, n: Vec3, r: Vec3, x: f32, y: f32| p + n * off + r * x + Vec3::Y * y;
        let a_at = |x: f32, y: f32| at(a, na, ra, x, y);
        let b_at = |x: f32, y: f32| at(b, nb, rb, x, y);
        let long = a.distance(b).min(1.0);
        let uv = [0.0, 0.0, long, 0.12];
        s.quad([a_at(-half, y1), a_at(half, y1), b_at(half, y1), b_at(-half, y1)], top, uv, [1.0; 4]);
        s.quad([a_at(half, y0), b_at(half, y0), b_at(half, y1), a_at(half, y1)], side, uv, [0.55, 0.55, 0.85, 0.85]);
        s.quad([b_at(-half, y0), a_at(-half, y0), a_at(-half, y1), b_at(-half, y1)], side, uv, [0.55, 0.55, 0.85, 0.85]);
    }
}

/// How far each rail is from the middle of its track.
const GAUGE: f32 = 0.26;

fn track(s: &mut Shape, sides: &str, hot: bool) {
    let path = way(sides);
    bar(s, &path, 0.0, 0.43, [0.0, 0.008], SOOT, SOOT);
    let long: f32 = path.windows(2).map(|p| p[0].0.distance(p[1].0)).sum();
    for i in 0..3 {
        let mut left = long * (i as f32 + 0.5) / 3.0;
        for p in path.windows(2) {
            let (a, b) = (p[0].0, p[1].0);
            let d = a.distance(b);
            if left <= d {
                let ahead = (b - a) / d;
                let at = Transform::from_translation(a + ahead * left).with_rotation(Quat::from_rotation_y(ahead.x.atan2(ahead.z)));
                s.at(at, |s| s.cuboid(Vec3::ZERO, v(0.78, 0.05, 0.15), WOOD, [0.95, 1.25]));
                break;
            }
            left -= d;
        }
    }
    let (side, top) = if hot { (HOT, HOT) } else { (IRON, STEEL) };
    for off in [-GAUGE, GAUGE] {
        bar(s, &path, off, 0.038, [0.03, 0.105], side, top);
        if hot {
            bar(s, &path, off, 0.085, [0.0, 0.05], HOT, HOT);
        }
    }
}

/// A disc on an axle that runs along z, seen from the side it faces.
fn disc(s: &mut Shape, at: Vec3, r: f32, thick: f32, t: Tile, face: f32) {
    let turn = Quat::from_rotation_x(FRAC_PI_2 * face);
    s.at(Transform::from_translation(at).with_rotation(turn), |s| s.lathe(&[(-thick, r, 0.7), (thick, r, 1.0)], 10, t, 0.0, 0));
}

/// A cylinder lying along x.
fn drum(s: &mut Shape, from: f32, to: f32, y: f32, r: f32, t: Tile) {
    let turn = Transform::from_xyz(from, y, 0.0).with_rotation(Quat::from_rotation_z(-FRAC_PI_2));
    s.at(turn, |s| s.lathe(&[(0.0, r, 0.8), (to - from, r, 1.0)], 12, t, 0.0, 0));
}

fn wheels(s: &mut Shape, xs: &[f32], r: f32) {
    for &x in xs {
        for side in [-1.0f32, 1.0] {
            disc(s, v(x, r, side * 0.40), r, 0.05, IRON, side);
            disc(s, v(x, r, side * 0.455), r * 0.45, 0.012, BRASS, side);
        }
    }
}

fn puffs(m: &mut Made, at: Vec3, drift: f32, r: f32, t: Tile) {
    for i in 0..3 {
        let mut puff = Shape::default();
        puff.bulb(v(0.0, -r, 0.0), r, r * 1.8, t);
        m.living.push((puff, Life::Puff { at: at.to_array(), drift, every: 0.9, lag: i as f32 / 3.0 }));
    }
}

/// One lot of spores, rising from `at` and gone.
fn puffs_up(m: &mut Made, at: Vec3, r: f32, t: Tile, every: f32, lag: f32) {
    let mut puff = Shape::default();
    puff.bulb(v(0.0, -r, 0.0), r, r * 1.8, t);
    m.living.push((puff, Life::Puff { at: at.to_array(), drift: 0.0, every, lag }));
}

/// The engine, nose toward +x. Wrecked, its nose is stove in.
fn engine(m: &mut Made, wrecked: bool) {
    let s = &mut m.fit;
    wheels(s, &[-0.36, 0.0, 0.34], 0.19);
    s.cuboid(v(-0.02, 0.24, 0.0), v(1.20, 0.18, 0.66), IRON, [0.6, 0.9]);
    s.cuboid(v(-0.02, 0.40, 0.0), v(1.24, 0.05, 0.86), BRASS, [0.7, 1.0]);
    s.cuboid(v(-0.40, 0.44, 0.0), v(0.46, 0.84, 0.82), IRON, [0.6, 1.0]);
    s.cuboid(v(-0.40, 1.28, 0.0), v(0.58, 0.09, 0.94), BRASS, [0.8, 1.0]);
    for side in [-1.0f32, 1.0] {
        let z = side * 0.416;
        let (a, b) = (-0.40 - side * 0.14, -0.40 + side * 0.14);
        s.quad([v(a, 0.84, z), v(b, 0.84, z), v(b, 1.14, z), v(a, 1.14, z)], RED, [0.0, 0.0, 0.3, 0.3], [1.0; 4]);
        s.cuboid(v(-0.40, 0.84, z), v(0.035, 0.30, 0.02), IRON, [0.8, 1.0]);
        s.cuboid(v(-0.40, 0.81, z), v(0.34, 0.035, 0.03), BRASS, [0.8, 1.0]);
        s.cuboid(v(-0.40, 1.14, z), v(0.34, 0.035, 0.03), BRASS, [0.8, 1.0]);
        let z = side * 0.34;
        let (a, b) = (0.12 - side * 0.22, 0.12 + side * 0.22);
        s.quad([v(a, 0.45, z), v(b, 0.45, z), v(b, 0.58, z), v(a, 0.58, z)], RED, [0.0, 0.0, 0.5, 0.15], [1.0; 4]);
        for k in 0..4 {
            s.cuboid(v(-0.04 + 0.11 * k as f32, 0.45, side * 0.35), v(0.03, 0.14, 0.02), IRON, [0.8, 1.0]);
        }
    }
    let nose = if wrecked { 0.36 } else { 0.50 };
    drum(s, -0.18, nose, 0.82, 0.33, IRON);
    for x in [-0.10, 0.12, 0.34] {
        drum(s, x, x + 0.06, 0.82, 0.35, BRASS);
    }
    s.lathe_at(v(0.02, 1.10, 0.0), &[(0.0, 0.13, 0.8), (0.11, 0.12, 1.0), (0.17, 0.0, 1.15)], 9, BRASS, 0.0, 0);
    let lean = Quat::from_rotation_z(if wrecked { -0.55 } else { 0.0 });
    s.at(Transform::from_xyz(0.28, 1.08, 0.0).with_rotation(lean), |s| {
        s.lathe(&[(0.0, 0.11, 0.7), (0.34, 0.09, 0.9), (0.42, 0.17, 1.0), (0.52, 0.16, 1.05)], 9, IRON, 0.0, 0);
        pool(s, 0.53, 0.12, SOOT, 0.5);
    });
    if wrecked {
        for i in 0..11 {
            let a = i as f32 / 11.0 * TAU;
            let rim = v(nose, 0.82 + a.sin() * 0.27, a.cos() * 0.27);
            let out = v(0.10 + 0.20 * crate::delve_air::roll(5, i), a.sin() * 0.16, a.cos() * 0.20);
            s.shard(rim, rim + out, 0.08, 4, if i % 3 == 0 { BRASS } else { RUST });
        }
        disc_x(s, v(nose + 0.01, 0.82, 0.0), 0.26, SOOT);
        for (i, (x, z, a)) in [(0.63, 0.30, 0.6f32), (0.68, -0.12, -0.9), (0.56, -0.34, 0.2), (0.66, 0.08, 1.8)].into_iter().enumerate() {
            s.at(Transform::from_xyz(x, 0.02 + 0.01 * i as f32, z).with_rotation(Quat::from_rotation_y(a)), |s| s.cuboid(Vec3::ZERO, v(0.30, 0.05, 0.07), BRASS, [0.7, 1.0]));
        }
        puffs(m, v(0.42, 1.0, 0.0), 0.1, 0.17, STEAM);
        puffs(m, v(0.05, 1.25, 0.2), -0.15, 0.11, STEAM);
        return;
    }
    // A face: a brass ring, one lamp for an eye above, and a red mouth full of bars.
    disc_x(s, v(0.505, 0.82, 0.0), 0.31, BRASS);
    disc_x(s, v(0.520, 0.82, 0.0), 0.25, IRON);
    s.quad([v(0.535, 0.62, 0.17), v(0.535, 0.62, -0.17), v(0.535, 0.80, -0.17), v(0.535, 0.80, 0.17)], RED, [0.0, 0.0, 0.4, 0.2], [1.0; 4]);
    for k in 0..5 {
        s.cuboid(v(0.545, 0.62, -0.14 + 0.07 * k as f32), v(0.02, 0.18, 0.024), STEEL, [0.8, 1.0]);
    }
    for side in [-1.0f32, 1.0] {
        s.cuboid(v(0.54, 0.90, side * 0.12), v(0.04, 0.05, 0.09), SOOT, [1.0; 2]);
    }
    s.cuboid(v(0.50, 1.04, 0.0), v(0.16, 0.24, 0.24), BRASS, [0.8, 1.0]);
    s.quad([v(0.584, 1.07, 0.09), v(0.584, 1.07, -0.09), v(0.584, 1.25, -0.09), v(0.584, 1.25, 0.09)], AMBER, [0.0, 0.0, 0.3, 0.3], [1.0; 4]);
    s.bulb(v(0.50, 1.27, 0.0), 0.07, 0.09, AMBER);
    for k in -3i32..=3 {
        let z = k as f32 * 0.12;
        let tip = v(0.86 - 0.05 * k.abs() as f32, 0.05, z * 1.15);
        s.tube(&[v(0.54, 0.40, z * 0.8), tip], 0.028, 0.028, 4, BRASS);
    }
    let lip = [v(0.71, 0.06, -0.41), v(0.86, 0.06, 0.0), v(0.71, 0.06, 0.41)];
    s.tube(&lip, 0.035, 0.035, 4, BRASS);
    puffs(m, v(0.28, 1.66, 0.0), 0.55, 0.15, STEAM);
    m.light = Some((v(0.95, 0.9, 0.0), Color::srgb(1.0, 0.55, 0.2), 30_000.0));
}

/// A disc facing +x.
fn disc_x(s: &mut Shape, at: Vec3, r: f32, t: Tile) {
    let turn = Quat::from_rotation_z(-FRAC_PI_2);
    s.at(Transform::from_translation(at).with_rotation(turn), |s| pool(s, 0.0, r, t, 1.0));
}

/// A truck of coal and scrap, along x.
fn truck(m: &mut Made) {
    let s = &mut m.fit;
    wheels(s, &[-0.32, 0.32], 0.17);
    s.cuboid(v(0.0, 0.22, 0.0), v(1.10, 0.14, 0.66), IRON, [0.6, 0.9]);
    for side in [-1.0f32, 1.0] {
        s.cuboid(v(0.0, 0.36, side * 0.38), v(1.02, 0.40, 0.07), RUST, [0.65, 1.0]);
        s.cuboid(v(side * 0.50, 0.36, 0.0), v(0.07, 0.40, 0.78), RUST, [0.65, 1.0]);
        s.cuboid(v(0.0, 0.73, side * 0.40), v(1.08, 0.06, 0.08), IRON, [0.8, 1.0]);
        for x in [-0.52f32, 0.0, 0.52] {
            s.cuboid(v(x, 0.34, side * 0.40), v(0.08, 0.46, 0.07), IRON, [0.7, 1.0]);
        }
        s.tube(&[v(side * 0.54, 0.30, 0.0), v(side * 0.68, 0.30, 0.0)], 0.05, 0.05, 5, IRON);
    }
    for i in 0..11u32 {
        let r = |k: u32| crate::delve_air::roll(11 + k, i);
        s.rock(v(-0.38 + 0.076 * i as f32, 0.55 + 0.10 * r(0), 0.46 * r(1) - 0.23), 0.14 + 0.05 * r(2), 0.17, SOOT, i);
    }
    s.at(Transform::from_xyz(-0.16, 0.92, 0.02).with_rotation(Quat::from_rotation_x(-1.1)), |s| s.wheel(0.17, 0.05, 7, BRASS));
    s.tube(&[v(0.05, 0.70, -0.2), v(0.42, 1.02, 0.12)], 0.045, 0.045, 6, RUST);
    s.tube(&[v(0.18, 0.72, 0.22), v(0.36, 0.98, -0.16)], 0.03, 0.03, 5, STEEL);
}

/// Everything of Termina's but the track's own cells is made here too.
fn yard(kind: &str, state: u8, wall: Option<f32>) -> Made {
    let stone = stuff(0);
    let mut m = Made::default();
    if let Some(sides) = kind.strip_prefix("rail_") {
        track(&mut m.fit, sides, state > 0);
        return m;
    }
    let (st, fit) = (&mut m.stone, &mut m.fit);
    match kind {
        // Built with the wall to its north; the others are turned.
        "tunnel_n" | "tunnel_e" | "tunnel_w" => {
            fit.at(Transform::from_xyz(0.0, -0.006, 0.0), |s| track(s, "ns", false));
            for side in [-1.0f32, 1.0] {
                st.cuboid(v(side * 0.64, 0.0, -0.33), v(0.26, 1.64, 0.36), stone, [0.45, 1.0]);
                for y in [0.10, 0.75, 1.40] {
                    fit.cuboid(v(side * 0.64, y, -0.33), v(0.30, 0.09, 0.40), IRON, [0.7, 1.0]);
                }
                let corner = Transform::from_xyz(side * 0.45, 1.50, -0.31).with_rotation(Quat::from_rotation_z(side * 0.78));
                st.at(corner, |s| s.cuboid(v(0.0, -0.09, 0.0), v(0.42, 0.18, 0.30), stone, [0.8, 1.0]));
            }
            st.cuboid(v(0.0, 1.64, -0.33), v(1.58, 0.24, 0.40), stone, [0.85, 1.05]);
            fit.cuboid(v(0.0, 1.62, -0.11), v(1.04, 0.07, 0.04), IRON, [0.8, 1.0]);
            fit.cuboid(v(0.0, 1.66, -0.11), v(0.20, 0.20, 0.05), BRASS, [0.8, 1.0]);
            fit.quad([v(-0.52, 0.0, -0.46), v(0.52, 0.0, -0.46), v(0.52, 1.64, -0.46), v(-0.52, 1.64, -0.46)], DARK, [0.0, 0.0, 1.0, 1.0], [0.0; 4]);
            fit.quad([v(-0.52, 0.11, -0.24), v(0.52, 0.11, -0.24), v(0.52, 0.11, -0.46), v(-0.52, 0.11, -0.46)], DARK, [0.0, 0.0, 1.0, 0.3], [0.0, 0.0, 0.0, 0.0]);
        }
        // To the south it would hide the yard, so only its foot stands.
        "tunnel_s" => {
            fit.at(Transform::from_xyz(0.0, -0.006, 0.0), |s| track(s, "ns", false));
            for side in [-1.0f32, 1.0] {
                st.cuboid(v(side * 0.64, 0.0, 0.33), v(0.26, 0.52, 0.36), stone, [0.45, 1.0]);
                fit.cuboid(v(side * 0.64, 0.52, 0.33), v(0.30, 0.09, 0.40), BRASS, [0.7, 1.0]);
            }
            fit.quad([v(-0.52, 0.11, 0.50), v(0.52, 0.11, 0.50), v(0.52, 0.11, 0.20), v(-0.52, 0.11, 0.20)], DARK, [0.0, 0.0, 1.0, 0.3], [0.0; 4]);
        }
        // A throw lever with a disc as big as a head: amber and leftward, or blue and rightward.
        "points" => {
            let (lean, t) = if state > 0 { (1.0f32, BLUE) } else { (-1.0, AMBER) };
            st.cuboid(v(0.0, 0.0, 0.05), v(0.66, 0.12, 0.40), stone, [0.5, 0.9]);
            for k in 0..5 {
                fit.cuboid(v(-0.26 + 0.13 * k as f32, 0.12, 0.24), v(0.13, 0.025, 0.06), if k % 2 == 0 { AMBER_DIM } else { SOOT }, [1.0; 2]);
            }
            let tip = v(lean * 0.46, 0.62, 0.16);
            fit.tube(&[v(0.0, 0.12, 0.16), tip], 0.05, 0.045, 6, STEEL);
            fit.bulb(tip - Vec3::Y * 0.07, 0.10, 0.17, RUST);
            fit.cuboid(v(0.0, 0.12, -0.08), v(0.10, 0.80, 0.10), IRON, [0.7, 1.0]);
            disc(fit, v(0.0, 1.14, -0.08), 0.37, 0.035, IRON, 1.0);
            disc(fit, v(0.0, 1.14, -0.04), 0.31, 0.012, t, 1.0);
            let z = -0.02;
            let (x0, x1) = if lean > 0.0 { (-0.20, 0.02) } else { (-0.02, 0.20) };
            fit.quad([v(x0, 1.09, z), v(x1, 1.09, z), v(x1, 1.19, z), v(x0, 1.19, z)], SOOT, [0.0, 0.0, 0.2, 0.1], [0.4; 4]);
            let (top, low, point) = (v(0.0, 1.32, z), v(0.0, 0.96, z), v(lean * 0.24, 1.14, z));
            let head = if lean > 0.0 { [low, point, top, top] } else { [point, low, top, top] };
            fit.quad(head, SOOT, [0.0, 0.0, 0.3, 0.3], [0.4; 4]);
        }
        "lamp" => {
            let t = if state > 0 { RED } else { RED_DIM };
            st.lathe(&[(0.0, 0.22, 0.5), (0.12, 0.19, 0.9)], 8, stone, 0.0, 0);
            fit.cuboid(v(0.0, 0.10, 0.0), v(0.11, 0.82, 0.11), IRON, [0.6, 1.0]);
            for y in [0.30, 0.52] {
                fit.cuboid(v(0.0, y, 0.0), v(0.13, 0.11, 0.13), STEAM, [0.8, 1.0]);
            }
            fit.cuboid(v(0.0, 0.90, 0.0), v(0.36, 0.34, 0.26), IRON, [0.7, 1.0]);
            disc(fit, v(0.0, 1.07, 0.14), 0.13, 0.012, t, 1.0);
            fit.cuboid(v(0.0, 1.22, 0.07), v(0.40, 0.04, 0.42), BRASS, [0.8, 1.0]);
            fit.bulb(v(0.0, 1.25, -0.02), 0.11, 0.15, t);
            if state > 0 {
                m.light = Some((v(0.0, 1.3, 0.3), Color::srgb(1.0, 0.1, 0.08), 22_000.0));
            }
        }
        // A plate and the post that feeds it: quiet, filling, letting go.
        "live" => {
            let face = if state == 2 { SPARK } else { BRASS };
            st.cuboid(Vec3::ZERO, v(0.86, 0.03, 0.86), stone, [0.4, 0.8]);
            fit.cuboid(v(0.0, 0.03, 0.0), v(0.70, 0.03, 0.70), face, [0.7, if state == 2 { 1.0 } else { 0.8 }]);
            for x in [-0.27f32, 0.0, 0.27] {
                for z in [-0.27f32, 0.0, 0.27] {
                    fit.bulb(v(x, 0.055, z), 0.035, 0.03, IRON);
                }
            }
            if state == 1 {
                for (x, z, wide, deep) in [(0.0, 0.38, 0.80, 0.045), (0.0, -0.38, 0.80, 0.045), (0.38, 0.0, 0.045, 0.72), (-0.38, 0.0, 0.045, 0.72)] {
                    fit.cuboid(v(x, 0.03, z), v(wide, 0.035, deep), BLUE_DIM, [1.0; 2]);
                }
            }
            {
                let x = -0.45;
                fit.cuboid(v(x, 0.0, 0.0), v(0.14, 0.07, 0.14), IRON, [0.6, 0.9]);
                fit.tube(&[v(x, 0.05, 0.0), v(x, 0.72, 0.0)], 0.045, 0.035, 6, IRON);
                for y in [0.20, 0.38, 0.56] {
                    fit.lathe_at(v(x, y, 0.0), &[(0.0, 0.085, 0.8), (0.045, 0.085, 1.0)], 8, BRASS, 0.0, 0);
                }
                fit.bulb(v(x, 0.68, 0.0), 0.08, 0.14, if state > 0 { SPARK } else { STEEL });
                if state == 1 {
                    for k in 0..2 {
                        let mut bit = Shape::default();
                        for (a, b) in [(v(-0.11, 0.05, 0.05), v(0.11, 0.11, 0.05)), (v(0.0, 0.0, 0.07), v(0.0, 0.17, 0.07))] {
                            bit.shard(v(x, 0.0, 0.0) + a, v(x, 0.0, 0.0) + b, 0.022, 4, BLUE_DIM);
                        }
                        m.living.push((bit, Life::Climb { high: 0.62, every: 0.55, lag: k as f32 / 2.0 }));
                    }
                }
            }
            if state == 2 {
                for (i, (y, z)) in [(0.74, 0.0), (0.46, 0.06), (0.14, 0.26), (0.13, -0.22), (0.62, -0.05), (0.12, 0.02)].into_iter().enumerate() {
                    let mut arc = Shape::default();
                    let jag: Vec<Vec3> = (0..=7)
                        .map(|k| {
                            let off = |a: u32| (crate::delve_air::roll(a + i as u32 * 7, k) - 0.5) * 0.26;
                            let ends = f32::from(k > 0 && k < 7);
                            let far = k as f32 / 7.0;
                            v(-0.45 + 0.88 * far, y + (0.10 - y) * far * far + off(1).abs() * ends, z + off(2) * ends)
                        })
                        .collect();
                    arc.tube(&jag, 0.028, 0.028, 4, SPARK);
                    m.living.push((arc, Life::Flicker { every: 0.07, odd: i % 2 == 0 }));
                }
                m.light = Some((v(0.0, 0.8, 0.0), Color::srgb(0.4, 0.75, 1.0), 45_000.0));
            }
        }
        // A pad and its lamp: each its own color and its own shape.
        "signal_1" | "signal_2" | "signal_3" | "signal_4" => {
            let n = kind.as_bytes()[kind.len() - 1] - b'1';
            let (lit, dim, color) = [
                (BLUE, BLUE_DIM, Color::srgb(0.15, 0.45, 1.0)),
                (AMBER, AMBER_DIM, Color::srgb(1.0, 0.7, 0.05)),
                (GREEN, GREEN_DIM, Color::srgb(0.15, 0.9, 0.3)),
                (VIOLET, VIOLET_DIM, Color::srgb(0.7, 0.25, 1.0)),
            ][n as usize];
            let (t, color) = match state {
                0 => (dim, None),
                1 => (lit, Some(color)),
                _ => (RED, Some(Color::srgb(1.0, 0.1, 0.08))),
            };
            let (sides, turn) = [(12, 0.0), (3, 0.0), (4, 0.0), (4, FRAC_PI_2 * 0.5)][n as usize];
            st.cuboid(v(0.0, 0.0, 0.05), v(0.82, 0.03, 0.82), stone, [0.4, 0.75]);
            fit.at(turned(0.03, turn).with_translation(v(0.0, 0.03, 0.08)), |s| {
                s.lathe(&[(0.0, 0.40, 0.8), (0.015, 0.40, 1.0)], sides, BRASS, 0.0, 0);
                s.lathe(&[(0.016, 0.32, 1.0), (0.022, 0.32, 1.0)], sides, t, 0.0, 0);
            });
            fit.cuboid(v(0.0, 0.0, -0.36), v(0.09, 0.66, 0.09), IRON, [0.6, 1.0]);
            fit.at(turned(0.0, turn).with_translation(v(0.0, 0.66, -0.36)), |s| match n {
                0 => s.bulb(Vec3::ZERO, 0.19, 0.34, t),
                1 => s.lathe(&[(0.0, 0.25, 0.9), (0.40, 0.0, 1.2)], 3, t, 0.0, 0),
                2 => s.cuboid(Vec3::ZERO, v(0.30, 0.30, 0.30), t, [0.85, 1.0]),
                _ => s.lathe(&[(0.0, 0.0, 0.7), (0.20, 0.22, 1.0), (0.42, 0.0, 1.2)], 4, t, 0.0, 0),
            });
            m.light = color.map(|c| (v(0.0, 1.0, -0.1), c, 20_000.0));
        }
        "signal_box" => {
            st.cuboid(Vec3::ZERO, v(0.80, 0.10, 0.50), stone, [0.5, 0.9]);
            fit.cuboid(v(0.0, 0.10, -0.04), v(0.70, 0.52, 0.38), WOOD, [0.6, 1.0]);
            for y in [0.16, 0.52] {
                fit.cuboid(v(0.0, y, -0.04), v(0.73, 0.06, 0.41), IRON, [0.8, 1.0]);
            }
            fit.cuboid(v(0.0, 0.62, -0.04), v(0.78, 0.06, 0.46), BRASS, [0.8, 1.0]);
            for k in 0..4 {
                let x = -0.24 + 0.16 * k as f32;
                let lean = if state > 0 { -0.12 } else { 0.12 };
                let tip = v(x, 0.88, 0.08 + lean);
                fit.tube(&[v(x, 0.66, 0.08), tip], 0.025, 0.022, 5, STEEL);
                fit.bulb(tip - Vec3::Y * 0.03, 0.045, 0.08, RUST);
            }
            fit.cuboid(v(0.0, 0.68, -0.18), v(0.08, 0.40, 0.08), IRON, [0.7, 1.0]);
            fit.bulb(v(0.0, 1.06, -0.18), 0.14, 0.24, if state > 0 { GREEN } else { GREEN_DIM });
            if state > 0 {
                m.light = Some((v(0.0, 1.3, 0.1), Color::srgb(0.15, 0.9, 0.3), 20_000.0));
            }
        }
        // A hole at the foot of a wall, under a grate that something bent.
        "den" => {
            let back = wall.map_or(-0.22, |d| -d + 0.02);
            st.at(Transform::from_xyz(0.0, 0.0, back), |s| {
                s.cuboid(v(0.0, 0.0, 0.0), v(0.86, 0.46, 0.10), stone, [0.5, 0.95]);
                s.cuboid(v(0.0, 0.46, 0.02), v(0.96, 0.09, 0.18), stone, [0.9, 1.05]);
            });
            let z = back + 0.056;
            fit.quad([v(-0.32, 0.0, z), v(0.32, 0.0, z), v(0.32, 0.38, z), v(-0.32, 0.38, z)], DARK, [0.0, 0.0, 0.6, 0.4], [0.0; 4]);
            fit.at(Transform::from_xyz(0.0, 0.0, back + 0.26), |s| pool(s, 0.012, 0.28, DARK, 0.2));
            for i in 0..4 {
                let x = -0.25 + 0.17 * i as f32;
                let bent = [0.0, 0.02, 0.19, -0.03][i];
                fit.tube(&[v(x, 0.40, back + 0.08), v(x + bent * 0.6, 0.27, back + 0.22 + bent.abs()), v(x + bent, 0.02, back + 0.20 + bent.abs() * 1.4)], 0.024, 0.024, 5, RUST);
            }
            if state > 0 {
                for x in [-0.09f32, 0.09] {
                    fit.cuboid(v(x, 0.15, z + 0.02), v(0.08, 0.065, 0.02), AMBER, [1.0; 2]);
                }
            }
        }
        "wreck" => engine(&mut m, true),
        _ => {}
    }
    m
}

fn roast(s: &mut Shape) {
    s.at(Transform::from_scale(v(1.35, 1.0, 1.0)), |s| s.bulb(v(0.0, 0.01, 0.0), 0.17, 0.24, GLAZE));
    for side in [-1.0f32, 1.0] {
        let end = v(0.33, 0.24, side * 0.11);
        s.tube(&[v(0.12, 0.10, side * 0.09), v(0.24, 0.15, side * 0.12), end], 0.075, 0.03, 6, GLAZE);
        s.bulb(end - Vec3::Y * 0.03, 0.045, 0.08, LINEN);
        s.bulb(v(-0.20, 0.0, side * 0.15), 0.07, 0.10, VINE);
    }
}

fn fruit(s: &mut Shape) {
    for (i, (y, r, n)) in [(0.0, 0.16, 6), (0.13, 0.09, 4), (0.26, 0.0, 1)].into_iter().enumerate() {
        for k in 0..n {
            s.bulb(round(k as f32 / n as f32 * TAU + i as f32 * 0.5, r, y), 0.085, 0.17, HEAP);
        }
    }
    s.bulb(v(0.22, 0.0, 0.10), 0.09, 0.16, GREEN_DIM);
    s.shard(v(0.0, 0.40, 0.0), v(0.10, 0.50, 0.04), 0.035, 4, VINE);
}

fn cake(s: &mut Shape) {
    for (y, r, high) in [(0.0, 0.24, 0.14), (0.14, 0.17, 0.12), (0.26, 0.10, 0.11)] {
        s.lathe_at(v(0.0, y, 0.0), &[(0.0, r, 0.8), (high, r, 1.05), (high + 0.012, r * 0.94, 1.1)], 10, ICING, 0.0, 0);
    }
    s.bulb(v(0.0, 0.37, 0.0), 0.05, 0.10, RED);
}

/// One of the three dishes the guests are painted with, on its plate.
fn plated(s: &mut Shape, n: usize) {
    s.lathe(&[(0.0, 0.15, 0.7), (0.02, 0.29, 0.95), (0.045, 0.31, 1.1)], 12, GOLD, 0.0, 0);
    s.at(Transform::from_xyz(0.0, 0.05, 0.0), |s| match n {
        1 => roast(s),
        2 => fruit(s),
        _ => cake(s),
    });
}

fn goblet(s: &mut Shape, at: Vec3) {
    s.lathe_at(at, &[(0.0, 0.055, 0.8), (0.015, 0.02, 0.8), (0.09, 0.02, 0.9), (0.12, 0.055, 1.0), (0.20, 0.065, 1.1)], 7, GOLD, 0.0, 0);
    s.at(Transform::from_translation(at), |s| pool(s, 0.20, 0.054, WINE, 1.0));
}

fn candle(s: &mut Shape, at: Vec3, high: f32, lit: bool) {
    s.lathe_at(at, &[(0.0, 0.032, 0.8), (high, 0.030, 1.05)], 6, LINEN, 0.0, 0);
    if lit {
        s.bulb(at + Vec3::Y * high, 0.034, 0.11, EMBER);
    }
}

/// A square of carpet, `side` being which long edge of it this is. It ripples, and then it is
/// plainly a tongue.
fn carpet(m: &mut Made, side: char, tip: bool, state: u8) {
    let (z0, z1) = (if side == 'n' { -0.42 } else { -0.5 }, if side == 's' { 0.42 } else { 0.5 });
    let end = if tip { 0.34 } else { 0.5 };
    let (high, face) = [(0.0, VELVET), (0.10, VELVET), (0.20, TONGUE)][usize::from(state.min(2))];
    let mut s = Shape::default();
    let y = |x: f32| 0.022 + high * (0.5 - 0.5 * ((x + 0.5) * 2.0 * TAU).cos());
    let steps = if state == 0 { 2 } else { 16 };
    for i in 0..steps {
        let at = |k: usize| -0.5 + (end + 0.5) * k as f32 / steps as f32;
        let (a, b) = (at(i), at(i + 1));
        let shade = if state == 0 { 1.0 } else { 0.72 + 0.5 * ((a + b) * 0.5 * 2.0 * TAU).sin().abs() };
        let mut strip = |z0: f32, z1: f32, up: f32, t: Tile| {
            let p = [v(a, y(a) + up, z1), v(b, y(b) + up, z1), v(b, y(b) + up, z0), v(a, y(a) + up, z0)];
            s.quad(p, t, [a + 0.5, z0 + 0.5, b + 0.5, z1 + 0.5], [shade; 4]);
        };
        strip(z0, z1, 0.0, face);
        if state < 2 && side == 'n' {
            strip(z0, z0 + 0.09, 0.006, GOLD);
        }
        if state < 2 && side == 's' {
            strip(z1 - 0.09, z1, 0.006, GOLD);
        }
    }
    if tip {
        let r = [0.055, 0.09, 0.22][usize::from(state.min(2))];
        s.tube(&[v(end, r, z0 + 0.02), v(end + 0.02, r, 0.0), v(end, r, z1 - 0.02)], r, r, 8, TONGUE);
    }
    match state {
        0 => m.fit = s,
        1 => m.living.push((s, Life::Breath { wide: 0.0, high: 0.75, every: 0.5 })),
        _ => m.living.push((s, Life::Breath { wide: 0.0, high: 0.4, every: 0.22 })),
    }
}

/// A length of the table: far more on it than anybody could eat, and less for every chest
/// `taken` off it.
fn table(m: &mut Made, end: &str, taken: u8, seed: u32) {
    let r = |i: u32| crate::delve_air::roll(seed, i);
    let s = &mut m.fit;
    let (x, wide) = match end {
        "w" => (0.14, 0.72),
        "e" => (-0.14, 0.72),
        _ => (0.0, 1.0),
    };
    s.cuboid(v(x, 0.0, 0.0), v(wide, TABLE_HIGH, 1.28), LINEN, [0.42, 1.0]);
    s.slab(v(x - wide * 0.5, TABLE_HIGH + 0.006, 0.26), Vec3::X, Vec3::NEG_Z, [wide, 0.52], VELVET, [1.0; 2]);
    for k in 0..4 {
        let at = x - wide * 0.5 + wide * (k as f32 + 0.5) / 4.0;
        s.at(Transform::from_xyz(at, TABLE_HIGH - 0.17, 0.645), |s| s.bulb(Vec3::ZERO, 0.03, 0.09, GOLD));
        let (a, b) = (at - wide * 0.125, at + wide * 0.125);
        s.quad([v(a, TABLE_HIGH - 0.07, 0.646), v(at, TABLE_HIGH - 0.14, 0.646), v(b, TABLE_HIGH - 0.07, 0.646), v(at, TABLE_HIGH, 0.646)], VELVET, [0.0, 0.0, 0.25, 0.2], [1.0; 4]);
    }
    let left = 1.0 - 0.24 * f32::from(taken);
    let back = v(x, TABLE_HIGH, -0.40);
    let heap = (0.72 + 0.30 * r(2)) * left;
    s.lathe_at(back, &[(0.0, 0.37, 0.7), (0.40 * heap, 0.35, 0.95), (0.78 * heap, 0.22, 1.05), (heap, 0.11, 1.15)], 9, HEAP, 0.14, seed);
    s.at(Transform::from_translation(back + v(0.0, heap - 0.05, 0.02)).with_scale(Vec3::splat(1.25)).with_rotation(Quat::from_rotation_y(r(1) * 2.0 - 1.0)), |s| match seed % 3 {
        _ if taken > 1 => {}
        0 => roast(s),
        1 => cake(s),
        _ => fruit(s),
    });
    if end.is_empty() {
        for (i, x) in [-0.36f32, 0.36].into_iter().enumerate() {
            s.bulb(v(x, TABLE_HIGH, 0.48), 0.09, 0.13, [GLAZE, HEAP, ICING][(seed as usize + i) % 3]);
        }
        goblet(s, v(0.12 * (r(4) * 2.0 - 1.0), TABLE_HIGH, 0.52));
        // What there was no room for.
        for i in 0..3 {
            s.bulb(v(0.9 * r(10 + i) - 0.45, 0.0, 0.70 + 0.08 * r(20 + i)), 0.055, 0.10, [HEAP, GLAZE, GREEN_DIM][i as usize]);
        }
    } else {
        for dx in [-0.15f32, 0.0, 0.15] {
            candle(s, v(x + dx, TABLE_HIGH, 0.34), 0.40 - dx.abs(), true);
        }
        s.lathe_at(v(x, TABLE_HIGH, 0.34), &[(0.0, 0.22, 0.8), (0.04, 0.21, 1.1)], 9, GOLD, 0.0, 0);
        // A stand of cakes, higher than anybody could reach.
        s.lathe_at(v(x, TABLE_HIGH, -0.02), &[(0.0, 0.12, 0.7), (0.04, 0.03, 0.9), (1.02, 0.025, 1.0)], 7, GOLD, 0.0, 0);
        for (i, (y, r)) in [(0.10, 0.31), (0.42, 0.25), (0.72, 0.19), (0.98, 0.12)].into_iter().enumerate().take(4 - usize::from(taken.min(3))) {
            s.lathe_at(v(x, TABLE_HIGH + y, -0.02), &[(0.0, r * 0.9, 0.7), (0.03, r, 1.1)], 10, GOLD, 0.0, 0);
            let round_it = 6 - i as u32;
            for k in 0..round_it {
                let at = v(x, 0.0, -0.02) + round(k as f32 / round_it as f32 * TAU, r * 0.68, TABLE_HIGH + y + 0.03);
                s.lathe_at(at, &[(0.0, 0.065, 0.8), (0.07, 0.065, 1.0), (0.12, 0.02, 1.15)], 6, if k % 2 == 0 { ICING } else { GLAZE }, 0.0, 0);
            }
        }
        m.light = Some((v(x, 1.5, 0.5), Color::srgb(1.0, 0.72, 0.38), 60_000.0));
    }
    if taken > 1 {
        s.at(Transform::from_xyz(x, TABLE_HIGH + 0.008, 0.44), |s| pool(s, 0.0, 0.17, WINE, 1.0));
        let z = 0.652;
        s.quad([v(x - 0.03, 0.1, z), v(x + 0.06, 0.1, z), v(x + 0.11, TABLE_HIGH, z), v(x - 0.09, TABLE_HIGH, z)], WINE, [0.2, 0.0, 0.5, 0.6], [1.0; 4]);
    }
    // Something is under the cloth, until it has all been brought out.
    if taken < 3 && end.is_empty() && seed.is_multiple_of(2) {
        s.quad([v(-0.17, 0.0, 0.65), v(0.17, 0.0, 0.65), v(0.08, 0.24, 0.65), v(-0.08, 0.24, 0.65)], DARK, [0.0, 0.0, 0.4, 0.3], [0.0; 4]);
        let mut eyes = Shape::default();
        for dx in [-0.045f32, 0.045] {
            eyes.quad([v(dx - 0.022, 0.10, 0.656), v(dx + 0.022, 0.10, 0.656), v(dx + 0.022, 0.14, 0.656), v(dx - 0.022, 0.14, 0.656)], AMBER, [0.0, 0.0, 0.1, 0.1], [1.0; 4]);
        }
        m.living.push((eyes, Life::Flicker { every: 1.7, odd: true }));
    }
}

/// What a dish is brought under.
fn cover(s: &mut Shape) {
    s.lathe(&[(0.0, 0.45, 0.75), (0.16, 0.42, 0.95), (0.30, 0.28, 1.1), (0.38, 0.05, 1.15)], 14, SILVER, 0.0, 0);
    s.lathe(&[(0.0, 0.47, 0.8), (0.04, 0.47, 1.0)], 14, GOLD, 0.0, 0);
    s.bulb(v(0.0, 0.37, 0.0), 0.055, 0.10, GOLD);
}

/// Everything that is on offer.
fn feast(kind: &str, state: u8, seed: u32) -> Made {
    let mut m = Made::default();
    if let Some(edge) = kind.strip_prefix("runner_") {
        carpet(&mut m, edge.chars().next().unwrap_or('m'), edge.ends_with("_tip"), state);
        return m;
    }
    if let Some(end) = kind.strip_prefix("table") {
        table(&mut m, end.trim_start_matches('_'), state, seed);
        return m;
    }
    let n = kind.rsplit_once('_').and_then(|(_, n)| n.parse::<usize>().ok()).unwrap_or(0);
    let (st, fit) = (&mut m.stone, &mut m.fit);
    match kind {
        "censer" => {
            for i in 0..3 {
                let a = i as f32 / 3.0 * TAU;
                fit.tube(&[round(a, 0.34, 0.0), round(a, 0.13, 0.32), round(a, 0.24, 0.62)], 0.035, 0.03, 5, GOLD);
                fit.bulb(round(a, 0.34, 0.0), 0.06, 0.09, GOLD);
            }
            fit.lathe_at(v(0.0, 0.46, 0.0), &[(0.0, 0.10, 0.6), (0.08, 0.27, 0.9), (0.20, 0.33, 1.1)], 12, GOLD, 0.0, 0);
            fit.at(Transform::from_xyz(0.0, 0.665, 0.0), |s| pool(s, 0.0, 0.29, VIOLET, 0.9));
            for i in 0..5 {
                fit.bulb(round(i as f32 * 1.3, 0.16, 0.64), 0.06, 0.09, ICING);
            }
            for i in 0..4 {
                let mut puff = Shape::default();
                puff.at(Transform::from_rotation(Quat::from_rotation_x(0.9)), |s| lay(s, 0.0, 0.34, CLOUD, 1.0));
                m.mist.push((puff, Life::Puff { at: [0.0, 0.85, 0.0], drift: 0.25, every: 2.6, lag: i as f32 / 4.0 }));
            }
            m.light = Some((v(0.0, 1.1, 0.2), Color::srgb(1.0, 0.45, 0.70), 40_000.0));
        }
        // Shut, held open for something to be put on it, and with something on it.
        "platter" => {
            st.cuboid(Vec3::ZERO, v(0.86, 0.10, 0.86), stuff(0), [0.5, 0.95]);
            fit.lathe_at(v(0.0, 0.10, 0.0), &[(0.0, 0.26, 0.6), (0.10, 0.11, 0.8), (0.34, 0.10, 0.9), (0.44, 0.24, 1.0)], 10, GOLD, 0.0, 0);
            fit.lathe_at(v(0.0, 0.54, 0.0), &[(0.0, 0.36, 0.7), (0.03, 0.52, 0.95), (0.07, 0.55, 1.1)], 14, SILVER, 0.0, 0);
            match state {
                0 => fit.at(Transform::from_xyz(0.0, 0.61, 0.0), cover),
                1 => {
                    let mut lid = Shape::default();
                    cover(&mut lid);
                    m.turning = Some((lid, 1.25));
                    fit.at(Transform::from_xyz(0.0, 0.615, 0.0), |s| pool(s, 0.0, 0.40, AMBER, 1.0));
                    m.light = Some((v(0.0, 1.05, 0.2), Color::srgb(1.0, 0.75, 0.30), 90_000.0));
                    return m;
                }
                _ => {
                    for i in 0..26u32 {
                        let a = i as f32 * 2.4;
                        let far = 0.34 * (1.0 - i as f32 / 30.0);
                        let at = round(a, far, 0.60 + 0.011 * i as f32);
                        fit.lathe_at(at, &[(0.0, 0.085, 0.8), (0.03, 0.085, 1.1)], 7, GOLD, 0.0, 0);
                    }
                    fit
                }
            };
        }
        "dish_1" | "dish_2" | "dish_3" => {
            st.cuboid(Vec3::ZERO, v(0.62, 0.10, 0.62), stuff(0), [0.5, 0.95]);
            fit.lathe_at(v(0.0, 0.10, 0.0), &[(0.0, 0.24, 0.6), (0.08, 0.13, 0.8), (0.32, 0.11, 0.9), (0.42, 0.27, 1.0)], 10, GOLD, 0.0, 0);
            fit.lathe_at(v(0.0, 0.52, 0.0), &[(0.0, 0.30, 0.8), (0.05, 0.33, 1.0), (0.09, 0.27, 1.1)], 12, VELVET, 0.0, 0);
            if state > 0 {
                fit.at(Transform::from_xyz(0.0, 0.62, 0.0), |s| plated(s, n));
                m.light = Some((v(0.0, 1.3, 0.4), Color::srgb(1.0, 0.80, 0.45), 26_000.0));
            }
        }
        "carried_1" | "carried_2" | "carried_3" => {
            fit.at(Transform::from_xyz(0.0, CARRIED_HIGH, 0.0), |s| plated(s, n));
        }
        // An empty seat, and who it is for.
        "seat_1" | "seat_2" | "seat_3" => {
            for (x, z) in [(-0.34f32, -0.30f32), (0.34, -0.30), (-0.34, 0.30), (0.34, 0.30)] {
                fit.lathe_at(v(x, 0.0, z), &[(0.0, 0.07, 0.6), (0.06, 0.04, 0.8), (0.28, 0.05, 1.0)], 6, GOLD, 0.0, 0);
            }
            fit.cuboid(v(0.0, 0.26, 0.0), v(0.84, 0.08, 0.74), GOLD, [0.7, 1.0]);
            fit.cuboid(v(0.0, 0.34, 0.04), v(0.72, 0.09, 0.62), VELVET, [0.7, 1.05]);
            fit.cuboid(v(0.0, 0.34, -0.33), v(0.86, 0.62, 0.10), GOLD, [0.7, 1.05]);
            fit.cuboid(v(0.0, 0.42, -0.27), v(0.70, 0.46, 0.05), VELVET, [0.7, 1.0]);
            for side in [-1.0f32, 1.0] {
                fit.cuboid(v(side * 0.39, 0.34, 0.02), v(0.09, 0.24, 0.62), GOLD, [0.7, 1.0]);
                candle(fit, v(side * 0.39, 0.96, -0.33), 0.16, state > 0);
            }
            fit.cuboid(v(0.0, 0.96, -0.36), v(0.70, 0.70, 0.05), GOLD, [0.7, 1.0]);
            fit.quad([v(-0.33, 0.98, -0.33), v(0.33, 0.98, -0.33), v(0.33, 1.64, -0.33), v(-0.33, 1.64, -0.33)], tile(n.saturating_sub(1), 2, 1), [0.0, 0.0, 1.0, 1.0], [1.0; 4]);
            if state > 0 {
                fit.at(Transform::from_xyz(0.0, 0.44, 0.10).with_scale(Vec3::splat(0.85)), |s| plated(s, n));
                m.light = Some((v(0.0, 1.2, 0.5), Color::srgb(1.0, 0.72, 0.38), 40_000.0));
            }
        }
        "seating" => {
            fit.lathe(&[(0.0, 0.30, 0.6), (0.06, 0.28, 0.9), (0.12, 0.06, 0.8), (0.80, 0.05, 1.0)], 10, GOLD, 0.0, 0);
            fit.bulb(v(0.0, 0.36, 0.0), 0.09, 0.16, GOLD);
            for (x, y) in [(-0.34f32, 0.84f32), (0.0, 1.0), (0.34, 0.84)] {
                fit.tube(&[v(0.0, 0.66, 0.0), v(x * 0.8, 0.68, 0.0), v(x, y, 0.0)], 0.032, 0.028, 6, GOLD);
                fit.lathe_at(v(x, y, 0.0), &[(0.0, 0.05, 0.8), (0.04, 0.09, 1.1)], 8, GOLD, 0.0, 0);
                candle(fit, v(x, y + 0.04, 0.0), 0.20, state > 0);
            }
            if state > 0 {
                m.light = Some((v(0.0, 1.5, 0.3), Color::srgb(1.0, 0.75, 0.40), 80_000.0));
            }
        }
        _ => {}
    }
    m
}

/// Over the head of whoever is carrying it.
const CARRIED_HIGH: f32 = 1.3;

/// A cloud of perfume `reach` across from its middle, with what glitters in it going the way
/// it leads, toward +x.
fn haze(reach: f32) -> Made {
    let mut m = Made::default();
    // Laid in sheets, so that it is fog and not balls of it.
    for i in 0..34u32 {
        let r = |k: u32| crate::delve_air::roll(77 + k, i);
        let (a, far) = if i < 15 { (i as f32 / 15.0 * TAU, reach * 0.78) } else { (i as f32 * 2.4, reach * (0.10 + 0.50 * r(1))) };
        let mut sheet = Shape::default();
        let at = Transform::from_translation(round(a, far, 0.07 + 0.70 * r(2))).with_rotation(Quat::from_rotation_y(r(3) * TAU));
        sheet.at(at, |s| lay(s, 0.0, 0.62 + 0.30 * r(4), CLOUD, 1.0));
        m.mist.push((sheet, Life::Breath { wide: 0.08, high: 0.4, every: 3.0 + 2.0 * r(5) }));
    }
    for i in 0..10u32 {
        let mut mote = Shape::default();
        mote.shard(v(-0.06, 0.0, 0.0), v(0.07, 0.0, 0.0), 0.03, 4, AMBER);
        let z = (crate::delve_air::roll(91, i) - 0.5) * reach;
        m.living.push((mote, Life::Puff { at: [-reach * 0.55, 0.25, z], drift: -reach * 1.2, every: 2.4, lag: i as f32 / 10.0 }));
    }
    m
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
        // A rabbit's hole, and what it dug out of it.
        "burrow" => {
            st.lathe(&[(0.0, 0.62, 0.45), (0.10, 0.50, 0.8), (0.17, 0.40, 1.05), (0.12, 0.33, 0.7), (0.02, 0.29, 0.25)], 12, stone, 0.10, seed);
            st.lathe_at(v(-0.40, 0.0, -0.30), &[(0.0, 0.26, 0.6), (0.16, 0.18, 0.95), (0.25, 0.0, 1.1)], 8, stone, 0.18, seed ^ 5);
            lay(fit, 0.03, 0.31, DARK, 0.12);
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
        "skin" | "skin_plum" => {
            let mut s = Shape::default();
            let (t, lumps): (Tile, &[Tile]) = if kind == "skin" { (FLESH, &[RED_BROTH, ACID, BLUE_BROTH, PLUM_BROTH]) } else { (PLUM, &[PLUM_BROTH]) };
            curtain(&mut s, t);
            for i in 0..8 {
                let (size, back) = (0.09 + 0.09 * r(20 + i), if i % 2 == 0 { 1.0 } else { -1.0 });
                s.bulb(v(0.8 * r(10 + i) - 0.4, 0.22 + 0.13 * i as f32, back * 0.29), size, size * 1.8, lumps[(seed + i) as usize % lumps.len()]);
            }
            let (x, lean) = (0.5 * r(40) - 0.25, 0.3 * r(41) - 0.15);
            s.tube(&[v(x, 1.40, 0.0), v(x + lean, 1.72, 0.05)], 0.035, 0.025, 5, t);
            s.bulb(v(x + lean, 1.68, 0.05), 0.08, 0.15, lumps[seed as usize % lumps.len()]);
            m.living.push((s, Life::Skin));
        }
        "gulp" => {
            let mut lips = Shape::default();
            lips.lathe(&[(0.0, 0.70, 0.5), (0.07, 0.66, 0.85), (0.11, 0.55, 1.1), (0.06, 0.45, 0.75), (0.09, 0.38, 1.0), (0.045, 0.30, 0.7)], 14, FLESH, 0.03, seed);
            lay(&mut lips, 0.06, 0.31, GULLET, 1.0);
            m.living.push((lips, Life::Breath { wide: 0.05, high: 0.45, every: 3.2 }));
        }
        "spout" => {
            let mut lips = Shape::default();
            lips.lathe(&[(0.0, 0.68, 0.5), (0.10, 0.54, 0.75), (0.27, 0.38, 0.95), (0.37, 0.30, 1.15), (0.36, 0.22, 0.9), (0.28, 0.17, 0.4)], 12, FLESH, 0.05, seed);
            lips.at(Transform::from_xyz(0.0, 0.10, 0.0), |s| lay(s, 0.20, 0.17, GULLET, 0.8));
            m.living.push((lips, Life::Breath { wide: 0.03, high: 0.08, every: 2.1 }));
            for i in 0..3 {
                let at = Transform::from_translation(round(r(i) * TAU, 0.42, 0.0)).with_scale(Vec3::splat(0.5));
                fit.at(at, |s| lay(s, 0.03 + 0.004 * i as f32, 0.5, SPLAT, 0.9));
            }
        }
        "drip" => {
            lay(fit, 0.02, 0.62, SPLAT, 0.95);
            let mut over = Shape::default();
            lay(&mut over, 0.03, 0.22, SHADE, 1.0);
            m.living.push((over, Life::Shade));
            let mut slime = Shape::default();
            slime.bulb(Vec3::ZERO, 0.52, 0.80, FLESH);
            for i in 0..4 {
                slime.bulb(round(i as f32 * 1.6 + r(4 + i), 0.40, 0.22), 0.13, 0.22, [RED_BROTH, ACID, BLUE_BROTH, PLUM_BROTH][i as usize]);
            }
            m.living.push((slime, Life::Fall { from: 5.0 }));
            for i in 0..2 {
                let mut drop = Shape::default();
                drop.at(Transform::from_translation(round(r(i) * TAU, 0.14, 0.0)), |s| s.bulb(Vec3::ZERO, 0.075, 0.20, FLESH));
                m.living.push((drop, Life::Drop { from: 2.4, every: 1.7 + 0.9 * i as f32 }));
            }
        }
        "splat" => {
            lay(fit, 0.02, 0.62, SPLAT, 0.95);
            let mut wet = Shape::default();
            wet.bulb(round(r(1) * TAU, 0.2, 0.0), 0.12, 0.10, FLESH);
            m.living.push((wet, Life::Breath { wide: 0.1, high: 0.2, every: 1.9 }));
        }
        "pool_red" | "pool_blue" | "pool_plum" => {
            let t = match kind {
                "pool_red" => RED_BROTH,
                "pool_blue" => BLUE_BROTH,
                _ => PLUM_BROTH,
            };
            st.lathe(&[(0.0, 0.72, 0.5), (0.11, 0.69, 0.9), (0.13, 0.60, 1.05), (0.05, 0.56, 0.5)], 13, stone, 0.07, seed);
            still(fit, 0.075, 0.60, t);
            for i in 0..4 {
                let mut bubble = Shape::default();
                let size = 0.04 + 0.04 * r(i);
                bubble.at(Transform::from_translation(round(i as f32 * 1.7 + r(10 + i), 0.14 + 0.09 * i as f32, 0.07)), |s| s.bulb(Vec3::ZERO, size, size * 1.4, t));
                m.living.push((bubble, Life::Breath { wide: 0.0, high: 0.8, every: 1.3 + 0.4 * i as f32 }));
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
    /// As `on`, for pieces that have a third state.
    state: u8,
    /// A trap only guessed at: disturbed ground, and no more.
    pub(crate) faint: bool,
    pub(crate) seed: u32,
}

impl Contraption {
    pub(crate) fn new(kind: &str, id: &str, on: bool, faint: bool) -> Self {
        let still = YARD.contains(&kind) || kind.starts_with("strand") || kind.starts_with("about") || (FEAST.contains(&kind) && !kind.starts_with("table")) || kind == "haze";
        let seed = if still { 0 } else { hash_pick(id, 4) as u32 };
        Self { kind: kind.to_string(), on, state: u8::from(on), faint, seed }
    }

    /// `number` is what came after the kind's name, which only some kinds count in.
    pub(crate) fn with_state(mut self, number: f32) -> Self {
        if counts(&self.kind) {
            self.state = number as u8;
        }
        self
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
    living: Vec<(Handle<Mesh>, Life)>,
    mist: Vec<(Handle<Mesh>, Life)>,
    light: Option<(Vec3, Color, f32)>,
}

#[derive(Resource, Default)]
pub(crate) struct ContraptionKit {
    /// By kind, its state, its number, and how many half cells off its wall is.
    ready: HashMap<(String, u8, u32, u32), Ready>,
    fittings: Handle<StandardMaterial>,
    mist: Handle<StandardMaterial>,
}

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<ContraptionKit>()
        .add_systems(Update, (refresh, build, drive, waft, turn, live).chain().after(crate::overworld::sync_overworld_sprites).run_if(in_state(crate::Screen::Overworld)));
    if std::env::var_os("MELD_PIECES").is_some() {
        app.add_systems(Update, show_all.run_if(in_state(crate::Screen::Overworld)));
        app.add_systems(Update, show_hers.before(crate::overworld::sync_overworld_sprites).run_if(in_state(crate::Screen::Overworld)));
    }
}

/// `MELD_PIECES=1`: every trap, and every puzzle piece at rest and at work, laid out round the
/// player once they are standing on a floor. `MELD_PIECES=his`: only what is on the All-Father's.
/// `MELD_PIECES=hers`: see [`show_hers`]. `MELD_PIECES=grown`: Nestiph's, in every state.
fn show_all(mut commands: Commands, scene: Res<DungeonSceneRes>, session: Res<crate::Session>, who: Query<(&crate::WorldEntity, &Transform)>, mut done: Local<bool>) {
    let Some((_, me)) = who.iter().find(|(we, _)| we.0 == session.player_id).filter(|_| scene.active && !*done) else { return };
    if std::env::var("MELD_PIECES").is_ok_and(|v| v == "hers") {
        return;
    }
    *done = true;
    let mut put = |kind: &str, on: bool, x: f32, z: f32| {
        let at = Vec3::new(me.translation.x.floor() + 0.5 + x, 0.0, me.translation.z.floor() + 0.5 + z);
        commands.spawn((Contraption::new(kind, &format!("{kind}{x}"), on, false), Transform::from_translation(at), Visibility::default()));
    };
    if std::env::var("MELD_PIECES").is_ok_and(|v| v == "grown") {
        for (kind, state, x, z) in growths::SHOWN {
            let at = Vec3::new(me.translation.x.floor() + 0.5 + x, 0.0, me.translation.z.floor() + 0.5 + z);
            commands.spawn((Contraption::new(kind, "", false, false).with_state(state as f32), Transform::from_translation(at), Visibility::default()));
        }
        return;
    }
    if std::env::var("MELD_PIECES").is_ok_and(|v| v == "his") {
        for (i, kind) in ["skin", "skin", "skin", "skin", "skin", "skin_plum", "skin_plum", "skin_plum"].into_iter().enumerate() {
            put(kind, i == 3, i as f32 - 2.0 + if i > 4 { 0.6 } else { 0.0 }, -3.0);
        }
        for (i, kind) in SOFT.into_iter().skip(2).enumerate() {
            put(kind, false, i as f32 * 1.7 - 1.7, 2.6);
        }
        return;
    }
    for (i, kind) in TRAPS.into_iter().chain([""]).enumerate() {
        put(kind, false, i as f32 * 1.6 - 4.8, 1.5);
    }
    for (i, kind) in PIECES.into_iter().enumerate() {
        put(kind, false, i as f32 * 1.4 - 4.9, -1.2);
        put(kind, true, i as f32 * 1.4 - 4.9, -3.2);
    }
}

/// Where a body is `s` cells round the mock's loop of track, and which way it heads in degrees.
fn round_the_loop(s: f32) -> (Vec2, f32) {
    let (half_w, half_h) = (LOOP.x * 0.5, LOOP.y * 0.5);
    let (w, h, bend) = (LOOP.x - 1.0, LOOP.y - 1.0, FRAC_PI_2 * 0.5);
    let mut s = s.rem_euclid(2.0 * (w + h) + 4.0 * bend);
    // Clockwise from the start of the top side: each side, then the bend after it.
    for (i, long) in [w, h, w, h].into_iter().enumerate() {
        let turn = Vec2::from_angle(i as f32 * FRAC_PI_2);
        let (along, out) = if i % 2 == 0 { (long * 0.5, half_h) } else { (long * 0.5, half_w) };
        if s < long {
            return (turn.rotate(Vec2::new(s - along, -out)), i as f32 * 90.0);
        }
        s -= long;
        if s < bend {
            let a = s / bend * FRAC_PI_2;
            let corner = Vec2::new(along, -out + 0.5);
            return (turn.rotate(corner + Vec2::new(a.sin(), -a.cos()) * 0.5), i as f32 * 90.0 + a.to_degrees());
        }
        s -= bend;
    }
    (Vec2::new(-w * 0.5, -half_h), 0.0)
}

/// The mock's loop, from the middle of one side's cells to the middle of the other's.
const LOOP: Vec2 = Vec2::new(10.0, 3.0);

/// `MELD_PIECES=hers`: Termina's yard round the player, a train running its loop and everything
/// that changes changing, as snapshots would have it. No server needed for any of it.
fn show_hers(time: Res<Time>, scene: Res<DungeonSceneRes>, session: Res<crate::Session>, mut world: ResMut<crate::Overworld>, mut home: Local<Option<Vec2>>) {
    if !scene.active || !std::env::var("MELD_PIECES").is_ok_and(|v| v == "hers") {
        return;
    }
    let Some(me) = world.entities.get(&session.player_id).cloned() else { return };
    let home = *home.get_or_insert(Vec2::new(me.x.floor() + 0.5, me.y.floor() + 0.5));
    let t = time.elapsed_secs();
    let mut put = |id: String, kind: crate::net::EntityKind, name: &str, number: f32, at: Vec2| {
        let mut e = me.clone();
        (e.kind, e.name, e.radius, e.opened) = (kind, Some(name.to_string()), number, number == 1.0);
        (e.x, e.y, e.player) = (home.x + at.x, home.y + at.y, None);
        world.entities.insert(id, e);
    };
    use crate::net::EntityKind::{Device, Monster};
    let middle = Vec2::new(0.0, -3.5);
    let mut rails = |id: String, name: &str, at: Vec2, hot: bool| put(id, Device, name, f32::from(hot), middle + at);
    let hot = (t / 3.0) as u32 % 2 == 1;
    for x in -4..=4 {
        rails(format!("hers-n{x}"), "rail_ew", Vec2::new(x as f32, -1.5), hot);
        rails(format!("hers-s{x}"), "rail_ew", Vec2::new(x as f32, 1.5), false);
    }
    for y in [-0.5, 0.5] {
        rails(format!("hers-w{y}"), "rail_ns", Vec2::new(-5.0, y), false);
        rails(format!("hers-e{y}"), "rail_ns", Vec2::new(5.0, y), false);
    }
    for (name, x, y) in [("rail_se", -5.0, -1.5), ("rail_sw", 5.0, -1.5), ("rail_nw", 5.0, 1.5), ("rail_ne", -5.0, 1.5)] {
        rails(format!("hers-{name}"), name, Vec2::new(x, y), hot && y < 0.0);
    }
    // A snapshot every tenth of a second, as the server sends them.
    let run = (t * 10.0).floor() / 10.0 * 4.0;
    for (k, name) in ["train_engine", "train_car", "train_car"].into_iter().enumerate() {
        let (at, deg) = round_the_loop(run - k as f32 * 1.35);
        put(format!("dtrain-{k}"), Device, name, deg.rem_euclid(360.0), middle + at);
    }
    let step = (t / 1.5) as u32 % 3;
    let cycle = |k: u32| ((step + k) % 3) as f32;
    let front = [
        ("live", 0.0, -4.5, 0.9), ("live", 1.0, -3.0, 0.9), ("live", 2.0, -1.5, 0.9), ("live", cycle(0), 1.5, 0.9),
        ("lamp", 0.0, 2.8, 0.6), ("lamp", 1.0, 3.7, 0.6), ("points", 0.0, 4.8, 0.6), ("points", 1.0, 6.0, 0.6),
        ("signal_1", 1.0, -4.8, 2.4), ("signal_2", 1.0, -3.6, 2.4), ("signal_3", 1.0, -2.4, 2.4), ("signal_4", 1.0, -1.2, 2.4),
        ("signal_1", 0.0, -4.8, 3.9), ("signal_2", 0.0, -3.6, 3.9), ("signal_3", 2.0, -2.4, 3.9), ("signal_4", cycle(1), -1.2, 3.9),
        ("signal_box", 0.0, 0.3, 2.6), ("signal_box", 1.0, 1.5, 2.6), ("den", 0.0, 2.8, 2.6), ("den", 1.0, 4.0, 2.6),
        ("wreck", 0.0, 6.8, 2.6),
        ("tunnel_n", 0.0, -6.8, -3.5), ("tunnel_w", 0.0, -6.8, -1.6), ("tunnel_e", 0.0, -6.8, 0.6), ("tunnel_s", 0.0, -6.8, 2.6),
    ];
    for (i, (name, state, x, y)) in front.into_iter().enumerate() {
        put(format!("hers-{i}"), Device, name, state, Vec2::new(x, y));
    }
    for (k, (name, x)) in [("signalman", -2.6), ("winder", 2.2), ("boiler", 3.8)].into_iter().enumerate() {
        put(format!("hers-mob{k}"), Monster, name, 0.0, Vec2::new(x, -3.5));
    }
}

/// Keep each as the server last said it was.
fn refresh(world: Res<crate::Overworld>, mut all: Query<(&crate::WorldEntity, &mut Contraption)>) {
    for (we, mut c) in &mut all {
        let Some(e) = world.entities.get(&we.0) else { continue };
        let state = if counts(&c.kind) { e.radius as u8 } else { u8::from(e.opened) };
        if (c.on, c.state, c.faint) != (e.opened, state, e.sensed.faint_trap) {
            (c.on, c.state, c.faint) = (e.opened, state, e.sensed.faint_trap);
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
        kit.mist = shop.mats.add(StandardMaterial {
            base_color: Color::srgba(1.0, 0.52, 0.72, 0.42),
            base_color_texture: Some(picture("fx/contraptions.png")),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        });
    }
    let (fittings, mist) = (kit.fittings.clone(), kit.mist.clone());
    let skins: Vec<IVec2> = all.iter().filter(|(_, c, ..)| c.kind.starts_with("skin")).map(|(_, _, tf, _)| cell_of(tf.translation)).collect();
    for (e, c, mut tf, was) in &mut all {
        // A skin lies down by itself: see `live`.
        let same = |b: &Contraption| *b == *c || (moves_by_itself(&c.kind) && Contraption { on: c.on, ..b.clone() } == *c);
        if was.is_some_and(|b| same(&b.0) && b.1 == look) {
            continue;
        }
        let kind = if c.faint { "" } else { c.kind.as_str() };
        let leans = (TRAPS.contains(&kind) && kind != "pit") || kind == "den" || kind == "wreck";
        // A den is only ever cut into the wall it touches.
        let wall = leans.then(|| nearest_wall(tf.translation, |cell| stands(&solid, cell))).flatten().filter(|w| kind != "den" || w.1 < 1.0);
        let far = wall.map(|w| w.1);
        let ready = kit.ready.entry((kind.to_string(), c.state, c.seed, far.map_or(0, |d| (d * 2.0) as u32))).or_insert_with(|| {
            let m = if TRAINS.contains(&kind) {
                let mut m = Made::default();
                if kind == "train_engine" {
                    engine(&mut m, false);
                } else {
                    truck(&mut m);
                }
                m
            } else if YARD.contains(&kind) {
                yard(kind, c.state, far)
            } else if growths::is(kind) {
                growths::grow(kind, c.state, c.seed)
            } else if FEAST.contains(&kind) {
                feast(kind, c.state, c.seed)
            } else if kind == "haze" {
                haze(HAZE_REACH)
            } else {
                make(kind, c.on, c.seed, far)
            };
            let mut mesh = |s: &Shape| (!s.is_empty()).then(|| shop.meshes.add(s.mesh()));
            Ready { stone: mesh(&m.stone), fit: mesh(&m.fit), turning: m.turning.as_ref().and_then(|(s, y)| Some((mesh(s)?, *y))), living: m.living.iter().filter_map(|(s, l)| Some((mesh(s)?, *l))).collect(), mist: m.mist.iter().filter_map(|(s, l)| Some((mesh(s)?, *l))).collect(), light: m.light }
        });
        tf.rotation = match c.kind.as_str() {
            "door" | "gate" | "mover" | "skin" | "skin_plum" => across(tf.translation, |cell| if skins.contains(&cell) { 3 } else { stands(&solid, cell) as u8 }),
            "root" => across(tf.translation, |cell| stands(&solid, cell) as u8),
            k if growths::is(k) => Quat::IDENTITY,
            "lever" | "block" | "plate" | "key" | "pedestal" | "burrow" => Quat::IDENTITY,
            k if SOFT.contains(&k) => Quat::IDENTITY,
            // `drive` turns these.
            k if TRAINS.contains(&k) => tf.rotation,
            "tunnel_e" => Quat::from_rotation_y(-FRAC_PI_2),
            "tunnel_w" => Quat::from_rotation_y(FRAC_PI_2),
            "den" => Quat::from_rotation_y(wall.map_or(0.0, |(d, _)| (-d.x as f32).atan2(-d.y as f32))),
            "wreck" => Quat::from_rotation_y(wall.map_or(-0.35, |(d, _)| (-d.y as f32).atan2(d.x as f32))),
            k if counts(k) => Quat::IDENTITY,
            // `waft` turns it.
            "haze" => tf.rotation,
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
            for (mesh, life) in &ready.living {
                let mut part = p.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(fittings.clone()), Alive { life: *life, phase: if *life == Life::Skin { 0.0 } else { (c.seed % 97) as f32 * 0.37 }, down: f32::from(c.on) }));
                if growths::carried(&c.kind) {
                    part.insert(bevy::light::NotShadowCaster);
                }
            }
            for (i, (mesh, life)) in ready.mist.iter().enumerate() {
                p.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mist.clone()), NotShadowCaster, crate::hd2d::NoShadowEver, Alive { life: *life, phase: i as f32 * 0.61, down: 0.0 }));
            }
            if let Some((at, color, intensity)) = ready.light {
                p.spawn((PointLight { color, intensity, range: 3.5, ..default() }, Transform::from_translation(at)));
            }
        });
    }
}

/// Whether a wall stands on `cell`.
fn stands(world: &crate::Overworld, cell: IVec2) -> bool {
    let mid = cell.as_vec2() + Vec2::splat(0.5);
    world.entities.iter().any(|(id, e)| id.starts_with("dwall-") && (e.x - mid.x).abs() < 0.3 && (e.y - mid.y).abs() < 0.3)
}

fn cell_of(at: Vec3) -> IVec2 {
    IVec2::new(at.x.floor() as i32, at.z.floor() as i32)
}

/// Which way something shutting a passage stands: across whichever way has walls beside it, or
/// more of itself, which `beside` counts for more.
fn across(at: Vec3, beside: impl Fn(IVec2) -> u8) -> Quat {
    let cell = cell_of(at);
    let walls = |way: IVec2| beside(cell + way) + beside(cell - way);
    Quat::from_rotation_y(if walls(IVec2::Y) > walls(IVec2::X) { FRAC_PI_2 } else { 0.0 })
}

/// Cells a second: `[railway]` sends a train this fast.
const TRAIN_SPEED: f32 = 11.0;

/// Where a train's body was last heard of, and when.
#[derive(Component)]
struct Rolling {
    heard: Vec2,
    since: f32,
    drawn: Vec2,
}

/// A train is heard from ten times a second, so it is carried on between.
#[allow(clippy::type_complexity)]
fn drive(mut commands: Commands, time: Res<Time>, world: Res<crate::Overworld>, mut all: Query<(Entity, &crate::WorldEntity, &Contraption, &mut Transform, Option<&mut Rolling>)>) {
    let (t, dt) = (time.elapsed_secs(), time.delta_secs());
    for (entity, we, c, mut tf, rolling) in &mut all {
        if !TRAINS.contains(&c.kind.as_str()) {
            continue;
        }
        let Some(e) = world.entities.get(&we.0) else { continue };
        let (heard, turn) = (Vec2::new(e.x, e.y), Quat::from_rotation_y(-e.radius.to_radians()));
        let Some(mut rolling) = rolling else {
            (tf.translation.x, tf.translation.z, tf.rotation) = (e.x, e.y, turn);
            commands.entity(entity).insert(Rolling { heard, since: t, drawn: heard });
            continue;
        };
        if rolling.heard != heard {
            (rolling.heard, rolling.since) = (heard, t);
        }
        let ahead = Vec2::from_angle(e.radius.to_radians());
        let waited = t - rolling.since;
        let aim = heard + ahead * TRAIN_SPEED * if waited < 0.25 { waited.min(0.12) } else { 0.0 };
        // Not from the transform, which the sprite path has just moved.
        let was = rolling.drawn;
        let at = if was.distance(aim) > 2.5 {
            aim
        } else {
            let run = if waited < 0.12 { was + ahead * TRAIN_SPEED * dt } else { was };
            run.lerp(aim, 1.0 - (-14.0 * dt).exp())
        };
        rolling.drawn = at;
        (tf.translation.x, tf.translation.z) = (at.x, at.y);
        tf.rotation = tf.rotation.slerp(turn, 1.0 - (-18.0 * dt).exp());
    }
}

/// `[banquet] haze_reach`.
const HAZE_REACH: f32 = 3.2;

/// Perfume blows toward what is on offer, and a dish goes with whoever has it, as they are drawn
/// and not as they were last heard of.
#[allow(clippy::type_complexity)]
fn waft(time: Res<Time>, world: Res<crate::Overworld>, mut all: Query<(&crate::WorldEntity, &Contraption, &mut Transform)>, who: Query<(&crate::WorldEntity, &Transform), Without<Contraption>>) {
    for (we, c, mut tf) in &mut all {
        if let Some(pid) = we.0.strip_prefix("dcarried-") {
            if let Some((_, at)) = who.iter().find(|(w, _)| w.0 == pid) {
                (tf.translation.x, tf.translation.z) = (at.translation.x, at.translation.z);
            }
        } else if c.kind == "haze" {
            let Some([x, y, ..]) = world.entities.get(&we.0).and_then(|e| e.sensed.leads) else { continue };
            let to = Vec2::new(x as f32 / 100.0 - tf.translation.x, y as f32 / 100.0 - tf.translation.z);
            if to.length() > 0.2 {
                tf.rotation = tf.rotation.slerp(Quat::from_rotation_y((-to.y).atan2(to.x)), 1.0 - (-3.0 * time.delta_secs()).exp());
            }
        }
    }
}

fn turn(time: Res<Time>, mut q: Query<(&Turning, &mut Transform)>) {
    let t = time.elapsed_secs();
    for (what, mut tf) in &mut q {
        tf.rotation = Quat::from_rotation_y(t * 1.4);
        tf.translation.y = what.0 + 0.05 * (t * 2.1).sin();
    }
}

#[derive(Component)]
struct Alive {
    life: Life,
    phase: f32,
    down: f32,
}

/// Kinds that go from one state to the other in view, rather than being built again.
fn moves_by_itself(kind: &str) -> bool {
    kind.starts_with("skin") || kind == "drip"
}

/// How long a skin takes to part, in seconds.
const PARTING: f32 = 0.45;
/// How long the one on the ceiling is coming down: `[gathering] drip_fuse_ticks`.
const FALLING: f32 = 0.8;

fn live(time: Res<Time>, of: Query<&Contraption>, mut parts: Query<(&mut Alive, &ChildOf, &mut Transform)>) {
    let (t, dt) = (time.elapsed_secs(), time.delta_secs());
    for (mut a, parent, mut tf) in &mut parts {
        let open = of.get(parent.parent()).is_ok_and(|c| c.on);
        let parts = a.life == Life::Skin;
        a.down = a.down.move_towards(f32::from(open), dt / if parts { PARTING } else { FALLING });
        *tf = a.life.pose(t + a.phase, if parts { a.down * a.down * (3.0 - 2.0 * a.down) } else { a.down });
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(super) fn size(m: &Made) -> (Vec3, Vec3, usize) {
        let shapes = [Some(&m.stone), Some(&m.fit), m.turning.as_ref().map(|t| &t.0)].into_iter().chain(m.living.iter().chain(&m.mist).map(|l| Some(&l.0)));
        let (mut lo, mut hi, mut n) = (Vec3::MAX, Vec3::MIN, 0);
        for s in shapes.flatten().filter(|s| !s.is_empty()) {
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
    fn everything_of_his_is_alive_and_keeps_to_its_own_square() {
        for kind in SOFT {
            for seed in 0..6 {
                let m = make(kind, false, seed, None);
                assert!(!m.living.is_empty(), "{kind} only lies there");
                let (lo, hi, faces) = size(&m);
                assert!(faces > 40 && faces < 1_200, "{kind} has {faces} triangles");
                assert!(lo.min_element() > -0.85 && hi.x.max(hi.z) < 0.85, "{kind} spreads from {lo} to {hi}");
                assert_eq!(hi.y > 1.0, kind.starts_with("skin"), "{kind} is {} high", hi.y);
            }
        }
    }

    #[test]
    fn the_one_on_the_ceiling_is_out_of_sight_until_it_lets_go_and_down_when_it_lands() {
        let at = |down| Life::Fall { from: 5.0 }.pose(1.0, down);
        assert_eq!(at(0.0).scale.y, 0.0);
        assert!(at(0.1).translation.y > 4.5 && at(1.0).translation.y < 0.01);
        assert!(Life::Shade.pose(1.0, 1.0).scale.x > 2.0 * Life::Shade.pose(1.0, 0.0).scale.x);
        let rate = meld_balance_fuse();
        assert!((FALLING - rate).abs() < 0.01, "it lands {FALLING}s in here and {rate}s in on the server");
    }

    /// `[gathering] drip_fuse_ticks`, in seconds.
    fn meld_balance_fuse() -> f32 {
        let all = include_str!("../../../../balance/balance.toml");
        let of = |key: &str| all.lines().find_map(|l| l.strip_prefix(key)?.trim().strip_prefix('=')?.split('#').next()?.trim().parse::<f32>().ok());
        of("drip_fuse_ticks").unwrap() * of("tick_ms").unwrap() / 1000.0
    }

    #[test]
    fn a_parted_skin_can_be_stepped_over_and_a_shut_one_cannot() {
        let tall = |down| (0..60).map(|i| Life::Skin.pose(i as f32 * 0.2, down).scale.y * 1.68).fold(0.0f32, f32::max);
        assert!(tall(0.0) > 1.4 && tall(1.0) < 0.15, "{} and {}", tall(0.0), tall(1.0));
    }

    #[test]
    fn a_skin_follows_its_own_row_past_a_wall_beside_it() {
        let beside = |c: IVec2| if c.y == 0 && (0..3).contains(&c.x) { 3 } else { u8::from(c.y == -1) };
        for x in 0..3 {
            assert_eq!(across(Vec3::new(x as f32 + 0.5, 0.0, 0.5), beside), Quat::IDENTITY, "square {x}");
        }
    }

    #[test]
    fn a_drop_hangs_falls_and_is_gone_before_the_next() {
        let at = |k: f32| Life::Drop { from: 2.4, every: 2.0 }.pose(k * 2.0, 0.0);
        assert!(at(0.4).translation.y > 2.3 && at(0.4).scale.y > 0.7);
        assert!(at(0.75).translation.y < 2.0);
        assert_eq!(at(0.97).scale.y, 0.0);
    }

    #[test]
    fn every_piece_of_the_yard_is_drawn_and_shows_its_state() {
        let looks = |m: &Made| (size(m), m.living.len());
        for kind in YARD {
            let (lo, hi, faces) = size(&yard(kind, 0, None));
            assert!(faces > 20 && faces < 2_000, "{kind} has {faces} triangles");
            assert!(lo.x > -0.85 && lo.z > -0.85 && hi.x < 0.85 && hi.z < 0.85, "{kind} spreads from {lo} to {hi}");
        }
        for kind in ["points", "den"] {
            let (a, b) = (yard(kind, 0, None), yard(kind, 1, None));
            assert!(a.fit.mesh().attribute(Mesh::ATTRIBUTE_UV_0).map(|x| x.get_bytes().to_vec()) != b.fit.mesh().attribute(Mesh::ATTRIBUTE_UV_0).map(|x| x.get_bytes().to_vec()), "{kind}");
        }
        assert!(looks(&yard("live", 0, None)) != looks(&yard("live", 1, None)));
        assert!(looks(&yard("live", 1, None)) != looks(&yard("live", 2, None)));
    }

    #[test]
    fn everything_on_offer_is_drawn_keeps_to_its_square_and_shows_its_state() {
        for kind in FEAST {
            for (state, seed) in [(0, 0), (1, 1), (2, 2), (3, 3)] {
                let (lo, hi, faces) = size(&feast(kind, state, seed));
                assert!((3..2_000).contains(&faces), "{kind} has {faces} triangles");
                assert!(lo.x > -0.85 && lo.z > -0.85 && hi.x < 0.85 && hi.z < 0.85, "{kind} spreads from {lo} to {hi}");
            }
            if !kind.starts_with("carried") && kind != "censer" {
                assert!(size(&feast(kind, 0, 1)) != size(&feast(kind, 1, 1)), "{kind} does not show its state");
            }
        }
    }

    #[test]
    fn a_cloud_is_drawn_as_far_as_it_reaches() {
        let all = include_str!("../../../../balance/balance.toml");
        let reach: f32 = all.lines().find_map(|l| l.strip_prefix("haze_reach =")?.split('#').next()?.trim().parse().ok()).unwrap();
        assert_eq!(HAZE_REACH, reach);
        let (lo, hi, _) = size(&haze(HAZE_REACH));
        assert!(lo.x < -reach * 0.9 && hi.x > reach * 0.9 && hi.x < reach * 1.15, "from {lo} to {hi}");
    }

    #[test]
    fn every_length_of_track_ends_in_the_middle_of_the_sides_it_is_named_for() {
        for sides in ["ew", "ns", "ne", "nw", "se", "sw"] {
            let path = way(sides);
            for (end, side) in [path[0], path[path.len() - 1]].into_iter().zip(sides.chars()) {
                let want = match side {
                    'n' => v(0.0, 0.0, -0.5),
                    's' => v(0.0, 0.0, 0.5),
                    'e' => v(0.5, 0.0, 0.0),
                    _ => v(-0.5, 0.0, 0.0),
                };
                assert!(end.0.distance(want) < 1e-4, "rail_{sides} ends at {}", end.0);
                let across = if want.x == 0.0 { end.1.x } else { end.1.z };
                assert!(across.abs() > 0.999, "rail_{sides} meets its side askew");
            }
        }
    }

    #[test]
    fn only_some_kinds_count_past_two() {
        let of = |kind: &str| Contraption::new(kind, "a", false, false).with_state(2.0).state;
        assert_eq!((of("live"), of("platter"), of("lever"), of("train_car")), (2, 2, 0, 0));
    }

    #[test]
    fn the_mocks_loop_is_one_unbroken_run() {
        for i in 0..600 {
            let s = i as f32 * 0.05;
            let (a, b) = (round_the_loop(s).0, round_the_loop(s + 0.05).0);
            assert!(a.distance(b) < 0.07 && a.x.abs() <= LOOP.x * 0.5 + 0.01, "jumps from {a} to {b}");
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
        for kind in PIECES.iter().filter(|k| !["key", "block", "burrow"].contains(k)) {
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

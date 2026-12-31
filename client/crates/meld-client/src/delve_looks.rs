//! What each kind of place a delve floor can be is built from (DG-76): the outline of its walls,
//! the pillars, lamps and features set along them, and what lies at their feet. Shapes only.
//! [`crate::delve_walls`] stands them up.
//!
//! A piece is drawn against its wall: x runs along it, y up it, and z out of it, from the foot
//! of the wall's face.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use crate::delve_air::roll;
use crate::delve_build::{cap, face, pillar, small, special, stuff, tall, trim, Bend, Course, Shape, Tile};
use crate::delve_walls::{LOW, TALL};

pub(crate) const VARIANTS: usize = 6;
/// How high the walls of a room a fight happens in stand.
pub(crate) const ROOM: f32 = crate::delve_arena::TALL;

/// Something set against a wall.
#[derive(Default, Clone)]
pub(crate) struct Piece {
    pub(crate) solid: Shape,
    /// What pours down it: u across, v down it in world units.
    pub(crate) flow: Shape,
    /// What turns, about a point of the wall's face, and how fast.
    pub(crate) wheels: Vec<(Shape, Vec3, f32)>,
}

#[derive(Default)]
pub(crate) struct Plan {
    pub(crate) tall: Vec<Shape>,
    pub(crate) low: Vec<Shape>,
    pub(crate) room: Vec<Shape>,
    pub(crate) pillars: Vec<Shape>,
    pub(crate) features: Vec<Piece>,
    pub(crate) lamp: Shape,
    /// The part of a lamp that shines, where it is not a flame.
    pub(crate) bulb: Shape,
    /// What a lamp also holds where no two are of one colour, and the light each throws.
    pub(crate) hues: Vec<(Shape, [f32; 3])>,
    /// Where its flames burn, and how big.
    pub(crate) fires: Vec<(Vec3, f32)>,
    /// What lies on the floor by a wall.
    pub(crate) litter: Vec<Shape>,
}

/// The look a delve floor of `name` is built as: its own name, or the first of a biome's.
pub(crate) fn resolve(name: &str) -> Option<&'static str> {
    meld_proto::looks::look(name).or_else(|| meld_proto::looks::looks_of(name).next()).map(|l| l.key)
}

/// The colours of the All-Father's little ones, in the order `make_delve_tiles.py` draws them.
pub(crate) const HUES: [[f32; 3]; 6] =
    [[0.46, 0.92, 0.38], [0.38, 0.62, 1.0], [0.72, 0.46, 1.0], [1.0, 0.36, 0.40], [1.0, 0.78, 0.24], [0.24, 0.92, 0.84]];

pub(crate) fn gathering(name: &str) -> bool {
    resolve(name) == Some("gathering")
}

/// Whether nothing in it may move: no flicker, and its dust hangs where it is.
pub(crate) fn still(name: &str) -> bool {
    resolve(name) == Some("still_point")
}

const fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

fn go(x: f32, y: f32, z: f32) -> Transform {
    Transform::from_xyz(x, y, z)
}

fn draw(f: impl FnOnce(&mut Shape)) -> Shape {
    let mut s = Shape::default();
    f(&mut s);
    s
}

fn solid(f: impl FnOnce(&mut Shape)) -> Piece {
    Piece { solid: draw(f), ..default() }
}

/// How a look's walls bend from the floor up, as `(height, how far out)`, and how rough they are.
fn outline(look: &str) -> (&'static [(f32, f32)], (f32, f32)) {
    match look {
        "overgrown_ruin" => (&[(0.0, 0.08), (0.30, 0.08), (0.36, 0.0), (1.70, 0.0), (1.76, 0.07), (1.94, 0.07), (2.0, 0.0)], (0.03, 0.20)),
        "drowned_temple" => (&[(0.0, 0.12), (0.16, 0.12), (0.17, 0.06), (0.34, 0.06), (0.36, 0.0), (1.46, 0.0), (1.52, 0.08), (1.80, 0.08), (1.84, 0.13), (2.0, 0.13), (2.0, 0.0)], (0.0, 0.0)),
        "swamp" => (&[(0.0, 0.18), (0.45, 0.08), (1.10, 0.10), (1.65, 0.04), (2.0, 0.0)], (0.16, 0.26)),
        "buried_tomb" => (&[(0.0, 0.15), (1.66, 0.02), (1.82, 0.05), (1.92, 0.13), (2.0, 0.13), (2.0, 0.0)], (0.0, 0.0)),
        "hollow_tree" => (&[(0.0, 0.17), (0.34, 0.05), (1.05, 0.07), (1.60, 0.03), (2.0, 0.0)], (0.13, 0.14)),
        "ice_cave" => (&[(0.0, 0.10), (0.55, 0.02), (1.25, 0.12), (1.72, 0.04), (2.0, 0.0)], (0.17, 0.34)),
        "lava_cave" => (&[(0.0, 0.14), (0.50, 0.04), (1.10, 0.12), (1.60, 0.03), (2.0, 0.0)], (0.18, 0.36)),
        "machine_works" => (&[(0.0, 0.06), (0.30, 0.06), (0.30, 0.0), (1.70, 0.0), (1.70, 0.09), (2.0, 0.09), (2.0, 0.0)], (0.0, 0.0)),
        "bone_hive" => (&[(0.0, 0.16), (0.40, 0.05), (1.00, 0.13), (1.55, 0.04), (2.0, 0.0)], (0.16, 0.24)),
        "still_point" => (&[(0.0, 0.14), (0.08, 0.14), (0.10, 0.05), (0.18, 0.05), (0.20, 0.0), (1.80, 0.0), (1.84, 0.10), (2.0, 0.0)], (0.0, 0.0)),
        "gathering" => (&[(0.0, 0.26), (0.14, 0.24), (0.32, 0.12), (0.58, 0.04), (0.92, 0.01), (1.26, 0.07), (1.56, 0.15), (1.76, 0.13), (1.90, 0.06), (2.0, 0.0)], (0.07, 0.16)),
        "rabbit_run" => (&[(0.0, 0.20), (0.24, 0.07), (0.80, 0.03), (1.34, 0.08), (1.70, 0.16), (1.88, 0.20), (2.0, 0.0)], (0.12, 0.22)),
        "long_burrow" => (&[(0.0, 0.26), (0.30, 0.10), (0.72, 0.02), (1.20, 0.06), (1.62, 0.20), (1.86, 0.27), (2.0, 0.0)], (0.14, 0.24)),
        "inside_it" => (&[(0.0, 0.30), (0.22, 0.18), (0.46, 0.05), (0.90, 0.02), (1.30, 0.12), (1.58, 0.08), (1.84, 0.26), (2.0, 0.0)], (0.10, 0.26)),
        "velvet_hall" => (&[(0.0, 0.10), (0.14, 0.10), (0.16, 0.05), (0.68, 0.05), (0.70, 0.10), (0.78, 0.10), (0.80, 0.0), (1.80, 0.0), (1.84, 0.09), (2.0, 0.12), (2.0, 0.0)], (0.0, 0.0)),
        _ => (&[(0.0, 0.10), (0.12, 0.10), (0.14, 0.06), (0.25, 0.06), (0.27, 0.0), (1.80, 0.0), (1.84, 0.07), (1.94, 0.07), (2.0, 0.12), (2.0, 0.0)], (0.0, 0.0)),
    }
}

/// One cell of wall `high` high: the picture on it is drawn from the floor up, and what stands
/// over the picture is a frieze.
fn wall(look: &str, high: f32, seed: u32) -> Shape {
    let (bends, (rough, ragged)) = outline(look);
    let mut courses = Vec::new();
    for pair in bends.windows(2) {
        let ((y0, o0), (y1, o1)) = (pair[0], pair[1]);
        if y0 >= high {
            break;
        }
        // Cut short, a wall still has to come back to its cell before its lid.
        let (y1, o1) = if y1 > high { (high, o0.lerp(o1, (high - y0) / (y1 - y0))) } else { (y1, o1) };
        let long = (y1 - y0).max((o1 - o0).abs());
        courses.push(Course { from: Bend(y0, o0), to: Bend(y1, o1), tile: face(0), v: (TALL - y0 - long).max(0.0) });
    }
    let last = courses[courses.len() - 1].to;
    if high > TALL {
        let to = Bend(high, 0.04);
        courses.push(Course { from: last, to, tile: trim(0), v: 0.2 });
    }
    let top = courses[courses.len() - 1].to;
    if top.1 > 0.0 {
        courses.push(Course { from: top, to: Bend(top.0, 0.0), tile: cap(0), v: 0.4 });
    }
    let pick = |side: usize| match roll(seed ^ 0x51ED, side as u32) {
        r if r < 0.38 => 0,
        r if r < 0.70 => 1,
        r if r < 0.84 => 2,
        _ => 3,
    };
    let ragged = if high == LOW { ragged * 0.3 } else { ragged };
    draw(|s| {
        s.block(
            &courses,
            |t, side| if t == face(0) { face(pick(side)) } else { t },
            (cap(seed as usize % 2), if high == LOW { 0.80 } else { 0.42 }),
            (rough, ragged),
            seed,
        );
    })
}

/// A round pillar with a foot and a head, standing half out of its wall.
fn column(s: &mut Shape, x: f32, r: f32, high: f32, foot: Tile, head: Tile) {
    s.cuboid(v(x, 0.0, r * 0.7), v(r * 2.9, 0.12, r * 2.7), foot, [0.5, 0.75]);
    s.at(go(x, 0.12, r * 0.6), |s| {
        s.lathe(&[(0.0, r * 1.25, 0.6), (0.08, r * 1.25, 0.75), (0.12, r, 0.7), (high - 0.42, r * 0.92, 1.0)], 10, pillar(0), 0.0, 0);
    });
    s.at(go(x, high - 0.30, r * 0.6), |s| {
        s.lathe(&[(0.0, r * 0.95, 0.9), (0.10, r * 1.35, 1.0), (0.16, r * 1.35, 1.1)], 10, head, 0.0, 0);
    });
    s.cuboid(v(x, high - 0.14, r * 0.7), v(r * 3.0, 0.14, r * 2.8), head, [0.95, 1.05]);
}

/// A run of points between `from` and `to` that sags or wanders by `by`.
fn wander(from: Vec3, to: Vec3, by: f32, steps: u32, seed: u32) -> Vec<Vec3> {
    (0..=steps)
        .map(|i| {
            let k = i as f32 / steps as f32;
            let loose = (k * PI).sin() * by;
            let off = |n| (roll(seed, i * 3 + n) - 0.5) * 2.0 * loose;
            from.lerp(to, k) + v(off(0), off(1) * 0.4, off(2).abs())
        })
        .collect()
}

/// A mushroom, its cap `r` wide.
fn mushroom(s: &mut Shape, foot: Vec3, high: f32, r: f32, stem: Tile, top: Tile) {
    s.at(Transform::from_translation(foot), |s| {
        s.lathe(&[(0.0, r * 0.34, 0.6), (high, r * 0.24, 0.9)], 6, stem, 0.0, 0);
    });
    s.at(Transform::from_translation(foot + Vec3::Y * high * 0.86), |s| {
        s.lathe(&[(0.0, r * 0.3, 0.6), (0.01, r, 0.7), (r * 0.35, r * 0.82, 1.0), (r * 0.66, r * 0.3, 1.15), (r * 0.7, 0.0, 1.2)], 8, top, 0.0, 0);
    });
}

/// A shelf growing out of a wall.
fn shelf(s: &mut Shape, at: Vec3, r: f32, under: Tile, top: Tile) {
    s.at(Transform::from_translation(at), |s| {
        s.lathe(&[(0.0, r * 0.35, 0.55), (r * 0.22, r, 0.8)], 9, under, 0.0, 0);
        s.lathe(&[(r * 0.22, r, 0.9), (r * 0.36, r * 0.86, 1.05), (r * 0.42, r * 0.1, 1.2)], 9, top, 0.0, 0);
    });
}

fn cluster(s: &mut Shape, at: Vec3, n: u32, high: f32, r: f32, t: Tile, seed: u32) {
    for i in 0..n {
        let a = roll(seed, i) * TAU;
        let lean = 0.15 + 0.5 * roll(seed, i + 20);
        let h = high * (0.45 + 0.55 * roll(seed, i + 40));
        let foot = at + v(a.cos(), 0.0, a.sin().abs()) * r * 1.6 * roll(seed, i + 60);
        s.shard(foot, foot + v(a.cos() * lean, 1.0, a.sin().abs() * lean).normalize() * h, r * (0.6 + 0.6 * roll(seed, i + 80)), 5, t);
    }
}

fn pot(s: &mut Shape, foot: Vec3, r: f32, high: f32, t: Tile) {
    s.at(Transform::from_translation(foot), |s| {
        s.lathe(
            &[(0.0, r * 0.55, 0.55), (high * 0.35, r, 0.8), (high * 0.62, r * 0.9, 1.0), (high * 0.80, r * 0.5, 0.95), (high * 0.92, r * 0.52, 1.0), (high, r * 0.72, 1.1), (high * 0.97, r * 0.45, 0.3)],
            9,
            t,
            0.0,
            0,
        );
    });
}

/// Two thin pictures crossed, for leaves.
fn sprig(s: &mut Shape, foot: Vec3, size: f32, t: Tile, turn: f32) {
    for a in [turn, turn + PI * 0.5] {
        s.card(foot, v(a.cos(), 0.0, a.sin()) * size, Vec3::Y * size * t.high, t, [0.65, 1.05]);
    }
}

/// Water, or whatever else runs here, from `top` down to `foot`, thrown out by `out`.
fn pour(x: f32, wide: f32, top: Vec3, foot: Vec3) -> Shape {
    draw(|s| {
        const STEPS: u32 = 7;
        let at = |i: u32| {
            let k = i as f32 / STEPS as f32;
            v(top.x + x, top.y.lerp(foot.y, k), top.z + (foot.z - top.z) * (1.0 - (1.0 - k).powi(2)))
        };
        let half = Vec3::X * wide * 0.5;
        for i in 0..STEPS {
            let (a, b) = (at(i), at(i + 1));
            let (va, vb) = (top.y - a.y, top.y - b.y);
            s.raw([b - half, b + half, a + half, a - half], [[0.0, vb], [1.0, vb], [1.0, va], [0.0, va]], [1.0; 4]);
        }
    })
}

fn hoop(s: &mut Shape, at: Vec3, r: f32, thick: f32, t: Tile, upright: bool) {
    let path: Vec<Vec3> = (0..=16)
        .map(|i| {
            let a = i as f32 / 16.0 * TAU;
            at + if upright { v(a.cos() * r, a.sin() * r, 0.0) } else { v(a.cos() * r, 0.0, a.sin() * r) }
        })
        .collect();
    s.tube(&path, thick, thick, 5, t);
}

/// Stones fallen in a heap.
fn heap(t: Tile, seed: u32) -> Shape {
    draw(|s| {
        for i in 0..4 {
            let r = 0.24 - i as f32 * 0.04;
            let a = roll(seed, i) * TAU;
            let far = if i == 0 { 0.0 } else { 0.20 + 0.1 * roll(seed, i + 9) };
            s.rock(v(a.cos() * far, 0.0, a.sin() * far), r, r * 1.1, t, seed + i);
        }
    })
}

fn bones() -> Shape {
    draw(|s| s.card(v(0.0, 0.0, 0.06), v(0.8, 0.0, 0.0), v(0.0, 0.62, -0.42), small(6), [0.9, 1.0]))
}

/// A hanging picture, a little off its wall.
fn hanging(t: Tile, x: f32, top: f32, wide: f32, high: f32) -> Shape {
    draw(|s| s.card(v(x, top - high, 0.13), Vec3::X * wide, v(0.0, high, 0.0), t, [0.75, 1.0]))
}

fn ruin(p: &mut Plan) {
    let (stone, bark, moss, clay) = (stuff(0), stuff(1), stuff(2), stuff(3));
    p.pillars = vec![
        draw(|s| column(s, 0.0, 0.21, 1.98, stone, stone)),
        // Broken off, with its drum lying by it.
        draw(|s| {
            s.cuboid(v(0.0, 0.0, 0.15), v(0.62, 0.13, 0.56), stone, [0.5, 0.75]);
            s.at(go(0.0, 0.13, 0.13), |s| s.lathe(&[(0.0, 0.26, 0.6), (0.10, 0.21, 0.7), (0.84, 0.20, 1.0)], 10, pillar(0), 0.10, 4));
            s.at(go(0.36, 0.17, 0.34).with_rotation(Quat::from_euler(EulerRot::YXZ, 0.7, 0.0, PI * 0.5)), |s| {
                s.lathe(&[(-0.22, 0.17, 0.7), (0.22, 0.17, 1.0)], 9, pillar(1), 0.05, 9);
            });
            s.rock(v(-0.02, 0.96, 0.12), 0.16, 0.07, moss, 3);
        }),
    ];
    p.features = vec![
        Piece { solid: hanging(tall(0), 0.0, 1.98, 1.0, 1.9), ..default() },
        solid(|s| {
            for i in 0..5 {
                let x = -0.42 + i as f32 * 0.21;
                let reach = 0.16 + 0.24 * roll(i, 5);
                s.tube(&wander(v(x * 0.7, 2.02, 0.02), v(x + (roll(i, 1) - 0.5) * 0.3, 0.0, reach), 0.16, 7, i + 3), 0.075, 0.035, 6, bark);
            }
        }),
        Piece { solid: hanging(tall(1), 0.05, 2.0, 1.0, 1.7), ..default() },
        solid(|s| {
            s.rock(v(-0.14, 0.0, 0.14), 0.34, 0.40, stone, 8);
            s.rock(v(0.26, 0.0, 0.18), 0.22, 0.24, moss, 9);
            sprig(s, v(-0.10, 0.36, 0.18), 0.62, small(0), 0.4);
            sprig(s, v(0.32, 0.18, 0.24), 0.5, small(1), 1.1);
        }),
        solid(|s| {
            // An idol nobody remembers.
            s.cuboid(v(0.0, 0.0, 0.16), v(0.56, 0.30, 0.44), stone, [0.5, 0.9]);
            s.cuboid(v(0.0, 0.30, 0.15), v(0.40, 0.46, 0.30), stone, [0.7, 1.0]);
            s.cuboid(v(0.0, 0.76, 0.17), v(0.46, 0.36, 0.34), stone, [0.85, 1.1]);
            s.cuboid(v(0.0, 0.86, 0.35), v(0.11, 0.18, 0.06), stone, [0.9, 1.1]);
            s.rock(v(0.04, 1.12, 0.16), 0.24, 0.08, moss, 21);
        }),
    ];
    p.lamp = torch(bark, stuff(0));
    p.fires = vec![(v(0.0, 0.50, 0.17), 0.80)];
    p.litter = vec![
        heap(stone, 1),
        draw(|s| sprig(s, Vec3::ZERO, 0.72, small(0), 0.3)),
        draw(|s| {
            pot(s, v(0.0, 0.0, 0.0), 0.17, 0.40, clay);
            sprig(s, v(0.22, 0.0, 0.10), 0.5, small(3), 0.9);
        }),
        draw(|s| {
            for (x, z, h, r) in [(0.0, 0.0, 0.20, 0.12), (0.17, 0.06, 0.13, 0.08), (-0.13, 0.10, 0.10, 0.07)] {
                mushroom(s, v(x, 0.0, z), h, r, stone, clay);
            }
        }),
        bones(),
    ];
}

/// A torch in an iron grip, leaning out of its wall.
fn torch(wood: Tile, iron: Tile) -> Shape {
    draw(|s| {
        s.cuboid(v(0.0, -0.12, 0.03), v(0.16, 0.26, 0.06), iron, [0.3, 0.5]);
        s.tube(&[v(0.0, -0.16, 0.05), v(0.0, 0.12, 0.13), v(0.0, 0.36, 0.17)], 0.035, 0.06, 6, wood);
        s.at(go(0.0, 0.20, 0.15), |s| s.lathe(&[(0.0, 0.055, 0.3), (0.10, 0.10, 0.45), (0.16, 0.10, 0.5)], 7, iron, 0.0, 0));
    })
}

/// A bowl of fire on an arm.
fn bowl(metal: Tile, r: f32) -> Shape {
    draw(|s| {
        s.cuboid(v(0.0, -0.14, 0.03), v(0.20, 0.34, 0.06), metal, [0.6, 0.9]);
        s.tube(&[v(0.0, -0.06, 0.04), v(0.0, -0.10, 0.16), v(0.0, 0.02, 0.24)], 0.035, 0.045, 6, metal);
        s.at(go(0.0, 0.0, 0.26), |s| {
            s.lathe(&[(0.0, r * 0.3, 0.55), (r * 0.35, r * 0.8, 0.8), (r * 0.7, r, 1.05), (r * 0.78, r * 1.08, 1.2), (r * 0.62, r * 0.7, 0.4)], 10, metal, 0.0, 0);
        });
    })
}

fn temple(p: &mut Plan) {
    let (stone, gold, algae, coral) = (stuff(0), stuff(1), stuff(2), stuff(3));
    p.pillars = vec![
        draw(|s| column(s, 0.0, 0.23, 2.0, stone, gold)),
        draw(|s| {
            column(s, 0.0, 0.23, 2.0, stone, stone);
            s.at(go(0.0, 0.70, 0.138), |s| s.lathe(&[(0.0, 0.245, 0.9), (0.08, 0.245, 1.1)], 10, gold, 0.0, 0));
            s.rock(v(0.14, 0.0, 0.36), 0.16, 0.16, algae, 3);
        }),
    ];
    let spout = |s: &mut Shape| {
        s.at(go(0.0, 1.22, 0.02).with_rotation(Quat::from_rotation_x(PI * 0.5)), |s| {
            s.lathe(&[(0.0, 0.37, 0.7), (0.08, 0.37, 0.95), (0.10, 0.31, 1.0)], 14, gold, 0.0, 0);
        });
        // The face itself, off the middle of its tile.
        s.quad([v(-0.36, 0.86, 0.125), v(0.36, 0.86, 0.125), v(0.36, 1.58, 0.125), v(-0.36, 1.58, 0.125)], special(0), [0.14, 0.48, 0.86, 1.20], [1.0; 4]);
        s.cuboid(v(0.0, 1.0, 0.16), v(0.22, 0.05, 0.12), gold, [0.7, 1.0]);
        // The basin under it.
        for (x, z, w, d) in [(0.0, 0.62, 1.0, 0.12), (-0.44, 0.32, 0.12, 0.62), (0.44, 0.32, 0.12, 0.62)] {
            s.cuboid(v(x, 0.0, z), v(w, 0.26, d), stone, [0.55, 1.0]);
        }
    };
    let falls = || {
        let mut f = pour(0.0, 0.26, v(0.0, 1.08, 0.16), v(0.0, 0.20, 0.34));
        f.raw([v(-0.38, 0.20, 0.56), v(0.38, 0.20, 0.56), v(0.38, 0.20, 0.0), v(-0.38, 0.20, 0.0)], [[0.0, 3.2], [1.0, 3.2], [1.0, 2.6], [0.0, 2.6]], [1.0; 4]);
        f
    };
    p.features = vec![
        Piece { solid: draw(spout), flow: falls(), ..default() },
        solid(|s| {
            for i in 0..7 {
                let x = -0.30 + 0.1 * i as f32;
                let high = 0.35 + 0.55 * roll(i, 3);
                let mid = v(x + (roll(i, 4) - 0.5) * 0.25, high * 0.55, 0.16 + 0.14 * roll(i, 6));
                s.tube(&[v(x * 0.5, 0.0, 0.14), mid, mid + v((roll(i, 7) - 0.5) * 0.3, high * 0.45, 0.02)], 0.055, 0.035, 5, coral);
                s.tube(&[mid, mid + v((roll(i, 8) - 0.5) * 0.4, high * 0.3, 0.08)], 0.04, 0.025, 5, coral);
            }
            s.rock(v(0.0, 0.0, 0.12), 0.34, 0.16, stone, 5);
        }),
        Piece { solid: hanging(tall(1), 0.0, 1.98, 1.0, 1.8), ..default() },
        Piece { solid: draw(spout), flow: falls(), ..default() },
        solid(|s| {
            s.cuboid(v(0.0, 0.0, 0.18), v(0.50, 0.44, 0.40), stone, [0.55, 0.95]);
            s.cuboid(v(0.0, 0.44, 0.18), v(0.58, 0.07, 0.46), gold, [0.9, 1.0]);
            pot(s, v(0.0, 0.51, 0.18), 0.20, 0.52, stone);
        }),
    ];
    p.lamp = bowl(gold, 0.20);
    p.fires = vec![(v(0.0, 0.42, 0.26), 0.66)];
    p.litter = vec![
        heap(stone, 11),
        draw(|s| {
            for i in 0..5 {
                let a = i as f32 * 1.3;
                s.tube(&[Vec3::ZERO, v(a.cos() * 0.10, 0.16, a.sin() * 0.10), v(a.cos() * 0.24, 0.30 + 0.1 * roll(i, 2), a.sin() * 0.24)], 0.045, 0.028, 5, coral);
            }
        }),
        draw(|s| pot(s, Vec3::ZERO, 0.19, 0.46, stone)),
        draw(|s| sprig(s, Vec3::ZERO, 0.62, small(4), 0.5)),
        draw(|s| s.card(v(0.0, 0.0, 0.0), Vec3::X * 0.5, v(0.0, 0.44, -0.12), small(3), [0.9, 1.05])),
    ];
}

fn swamp(p: &mut Plan) {
    let (mud, root, moss, spore) = (stuff(0), stuff(1), stuff(2), stuff(3));
    let trunk = |s: &mut Shape, seed: u32| {
        s.at(go(0.0, 0.0, 0.10), |s| {
            s.lathe(&[(0.0, 0.34, 0.5), (0.25, 0.23, 0.7), (1.1, 0.18, 0.95), (1.7, 0.22, 1.0), (2.15, 0.32, 0.9)], 8, pillar(0), 0.14, seed);
        });
        for i in 0..5 {
            let a = PI * (0.08 + 0.21 * i as f32);
            let out = v(a.cos(), 0.0, a.sin());
            let far = 0.42 + 0.16 * roll(seed, i);
            s.tube(&[v(0.0, 0.62, 0.10) + out * 0.10, v(0.0, 0.34, 0.10) + out * far * 0.75, v(0.0, -0.02, 0.10) + out * far], 0.075, 0.035, 6, root);
        }
    };
    p.pillars = vec![draw(|s| trunk(s, 3)), draw(|s| trunk(s, 17))];
    p.features = vec![
        solid(|s| {
            for (x, y, r) in [(-0.26, 0.55, 0.22), (0.18, 0.86, 0.27), (-0.12, 1.20, 0.18), (0.32, 1.42, 0.13)] {
                shelf(s, v(x, y, 0.05), r, mud, spore);
            }
        }),
        Piece { solid: hanging(tall(0), 0.0, 1.95, 1.0, 1.7), ..default() },
        solid(|s| {
            for i in 0..4 {
                let (a, b) = (-0.5 + 0.12 * i as f32, 0.5 - 0.16 * i as f32);
                let top = 0.7 + 0.32 * i as f32;
                s.tube(&[v(a, 0.0, 0.34), v(a * 0.8, top * 0.7, 0.22), v(0.0, top, 0.12), v(b * 0.8, top * 0.75, 0.20), v(b, 0.0, 0.30)], 0.06, 0.05, 6, root);
            }
        }),
        solid(|s| {
            s.rock(v(0.0, 0.0, 0.12), 0.38, 0.22, moss, 6);
            for i in 0..3 {
                s.card(v(-0.22 + 0.22 * i as f32, 0.08, 0.18 + 0.07 * (i % 2) as f32), Vec3::X * 0.62, Vec3::Y * 1.25, tall(2), [0.6, 1.0]);
            }
        }),
        solid(|s| {
            for (x, z, h, r) in [(-0.12, 0.20, 0.62, 0.24), (0.24, 0.26, 0.40, 0.17), (0.02, 0.42, 0.22, 0.11)] {
                mushroom(s, v(x, 0.0, z), h, r, mud, spore);
            }
        }),
    ];
    p.lamp = draw(|s| {
        s.tube(&[v(0.0, -0.22, 0.0), v(0.03, -0.02, 0.14), v(0.0, 0.04, 0.26)], 0.055, 0.035, 6, root);
        for (x, y, z, r) in [(0.0, 0.02, 0.20, 0.17), (-0.18, -0.16, 0.12, 0.12), (0.19, -0.10, 0.12, 0.13)] {
            shelf(s, v(x, y, z), r, mud, spore);
        }
    });
    p.bulb = draw(|s| {
        for (x, y, z, r) in [(0.0, -0.06, 0.22, 0.06), (-0.16, -0.24, 0.14, 0.04), (0.18, -0.19, 0.14, 0.045)] {
            s.bulb(v(x, y, z), r, r * 1.6, spore);
        }
    });
    p.litter = vec![
        draw(|s| {
            s.rock(Vec3::ZERO, 0.30, 0.14, mud, 2);
            sprig(s, v(0.05, 0.08, 0.0), 0.6, small(3), 0.2);
        }),
        draw(|s| {
            for (x, z, h, r) in [(0.0, 0.0, 0.24, 0.12), (0.18, 0.05, 0.15, 0.08), (-0.10, 0.14, 0.11, 0.06)] {
                mushroom(s, v(x, 0.0, z), h, r, mud, spore);
            }
        }),
        draw(|s| {
            for i in 0..4 {
                s.shard(v(-0.18 + 0.13 * i as f32, 0.0, 0.06 * (i % 2) as f32), v(-0.2 + 0.14 * i as f32, 0.22 + 0.16 * roll(i, 4), 0.0), 0.055, 5, root);
            }
        }),
        draw(|s| s.card(Vec3::ZERO, Vec3::X * 0.8, Vec3::Y * 1.0, tall(3), [0.6, 1.0])),
        bones(),
    ];
}

fn tomb(p: &mut Plan) {
    let (stone, gold, sand, black) = (stuff(0), stuff(1), stuff(2), stuff(3));
    p.pillars = vec![draw(|s| {
        let r = 0.23;
        s.at(go(0.0, 0.0, 0.16), |s| {
            s.lathe(&[(0.0, r * 1.45, 0.55), (0.14, r * 1.45, 0.8), (0.16, r * 0.86, 0.6), (0.42, r, 0.8), (1.50, r * 0.82, 1.0)], 11, pillar(0), 0.0, 0);
            s.lathe(&[(1.50, r * 0.86, 0.9), (1.62, r * 1.0, 0.9), (1.84, r * 1.55, 1.05), (1.88, r * 1.4, 1.1)], 11, gold, 0.0, 0);
        });
        s.cuboid(v(0.0, 1.88, 0.16), v(0.46, 0.12, 0.44), stone, [0.9, 1.0]);
    })];
    let jackal = |s: &mut Shape| {
        s.cuboid(v(0.0, 0.0, 0.24), v(0.62, 0.34, 0.60), stone, [0.55, 0.95]);
        s.cuboid(v(0.0, 0.34, 0.24), v(0.68, 0.05, 0.66), gold, [0.9, 1.0]);
        s.cuboid(v(0.0, 0.39, 0.16), v(0.38, 0.40, 0.34), black, [0.8, 1.1]);
        for x in [-0.13, 0.13] {
            s.cuboid(v(x, 0.39, 0.40), v(0.11, 0.09, 0.30), black, [0.9, 1.1]);
            s.cuboid(v(x, 0.39, 0.33), v(0.10, 0.44, 0.10), black, [0.8, 1.1]);
            s.shard(v(x * 0.75, 1.16, 0.18), v(x * 0.95, 1.50, 0.16), 0.06, 4, black);
        }
        s.cuboid(v(0.0, 0.76, 0.19), v(0.30, 0.10, 0.28), gold, [0.9, 1.1]);
        s.cuboid(v(0.0, 0.86, 0.20), v(0.26, 0.32, 0.26), black, [0.9, 1.2]);
        s.cuboid(v(0.0, 0.92, 0.38), v(0.13, 0.13, 0.20), black, [0.9, 1.2]);
    };
    p.features = vec![
        solid(jackal),
        solid(|s| {
            // A door to nowhere, and whoever was left standing in it.
            s.cuboid(v(0.0, 0.0, 0.10), v(1.0, 1.98, 0.20), stone, [0.55, 1.0]);
            s.quad([v(-0.5, 0.0, 0.205), v(0.5, 0.0, 0.205), v(0.5, 1.98, 0.205), v(-0.5, 1.98, 0.205)], special(0), [0.0, 0.0, 1.0, 2.0], [0.75, 0.75, 1.0, 1.0]);
            for x in [-0.46, 0.46] {
                s.cuboid(v(x, 0.0, 0.24), v(0.14, 1.84, 0.14), stone, [0.55, 1.0]);
            }
            s.cuboid(v(0.0, 1.84, 0.24), v(1.10, 0.16, 0.18), gold, [0.9, 1.0]);
        }),
        Piece {
            solid: draw(|s| {
                s.lathe_at(v(0.0, 0.0, 0.26), &[(0.0, 0.52, 0.7), (0.16, 0.32, 0.9), (0.34, 0.06, 1.1)], 9, sand, 0.12, 4);
                s.cuboid(v(0.0, 1.62, 0.06), v(0.42, 0.10, 0.14), stone, [0.5, 0.8]);
            }),
            flow: pour(0.0, 0.17, v(0.0, 1.66, 0.12), v(0.0, 0.28, 0.27)),
            ..default()
        },
        solid(|s| {
            pot(s, v(-0.20, 0.0, 0.22), 0.20, 0.62, stone);
            pot(s, v(0.24, 0.0, 0.20), 0.16, 0.46, gold);
            s.lathe_at(v(0.05, 0.0, 0.42), &[(0.0, 0.26, 0.8), (0.10, 0.10, 1.1)], 8, gold, 0.2, 2);
        }),
        solid(|s| {
            s.cuboid(v(0.0, 0.0, 0.24), v(0.54, 0.20, 0.46), stone, [0.55, 0.9]);
            s.at(go(0.0, 0.20, 0.24).with_rotation(Quat::from_rotation_y(PI * 0.25)), |s| {
                s.lathe(&[(0.0, 0.26, 0.7), (1.22, 0.16, 1.0)], 4, black, 0.0, 0);
                s.lathe(&[(1.22, 0.16, 1.1), (1.44, 0.0, 1.3)], 4, gold, 0.0, 0);
            });
        }),
    ];
    p.lamp = bowl(gold, 0.22);
    p.fires = vec![(v(0.0, 0.46, 0.26), 0.78)];
    p.litter = vec![
        heap(stone, 31),
        draw(|s| s.lathe_at(Vec3::ZERO, &[(0.0, 0.46, 0.8), (0.10, 0.28, 0.95), (0.19, 0.04, 1.1)], 9, sand, 0.15, 7)),
        draw(|s| {
            pot(s, v(-0.08, 0.0, 0.0), 0.16, 0.44, stone);
            pot(s, v(0.22, 0.0, 0.10), 0.12, 0.30, black);
        }),
        draw(|s| s.lathe_at(Vec3::ZERO, &[(0.0, 0.26, 0.8), (0.09, 0.14, 1.0), (0.15, 0.02, 1.2)], 9, gold, 0.25, 5)),
        bones(),
    ];
}

fn tree(p: &mut Plan) {
    let (bark, resin, leaves, wood) = (stuff(0), stuff(1), stuff(2), stuff(3));
    let buttress = |s: &mut Shape, seed: u32| {
        for i in 0..4 {
            let a = -0.36 + 0.24 * i as f32;
            let far = 0.30 + 0.30 * roll(seed, i);
            s.tube(
                &[v(a * 0.4, 2.05, 0.02), v(a * 0.45, 1.35, 0.08), v(a * 0.7, 0.60, 0.12 + far * 0.3), v(a * 1.3, 0.12, far), v(a * 1.6, -0.04, far + 0.16)],
                0.12,
                0.06,
                7,
                if i % 2 == 0 { pillar(0) } else { bark },
            );
        }
    };
    p.pillars = vec![draw(|s| buttress(s, 5)), draw(|s| buttress(s, 23))];
    p.features = vec![
        solid(|s| {
            for (x, y, r) in [(-0.22, 1.05, 0.21), (0.20, 0.62, 0.26), (0.10, 1.38, 0.13), (-0.30, 0.42, 0.12)] {
                s.bulb(v(x, y, 0.06), r, r * 1.9, resin);
            }
            s.tube(&wander(v(-0.45, 1.9, 0.02), v(0.40, 0.2, 0.10), 0.2, 6, 9), 0.05, 0.03, 6, bark);
        }),
        solid(|s| {
            for (x, y, r) in [(0.10, 0.42, 0.34), (-0.20, 0.80, 0.27), (0.22, 1.12, 0.22), (-0.10, 1.46, 0.16)] {
                shelf(s, v(x, y, 0.02), r, wood, leaves);
            }
        }),
        Piece { solid: hanging(tall(0), 0.0, 1.98, 1.0, 1.7), ..default() },
        Piece {
            solid: draw(|s| {
                s.bulb(v(0.0, 1.30, 0.08), 0.20, 0.42, resin);
                s.lathe_at(v(0.0, 0.0, 0.24), &[(0.0, 0.34, 0.9), (0.07, 0.26, 1.1), (0.12, 0.05, 1.2)], 9, resin, 0.12, 3);
            }),
            flow: pour(0.0, 0.13, v(0.0, 1.38, 0.24), v(0.0, 0.06, 0.26)),
            ..default()
        },
        solid(|s| {
            // The end of a fallen log, its rings showing.
            s.at(go(0.0, 0.30, 0.02).with_rotation(Quat::from_rotation_x(PI * 0.5)), |s| s.lathe(&[(0.0, 0.32, 0.8), (0.52, 0.30, 1.0)], 10, bark, 0.06, 2));
            s.quad([v(-0.21, 0.09, 0.546), v(0.21, 0.09, 0.546), v(0.21, 0.51, 0.546), v(-0.21, 0.51, 0.546)], wood, [0.1, 0.1, 0.9, 0.9], [0.9, 0.9, 1.1, 1.1]);
            sprig(s, v(0.38, 0.0, 0.30), 0.6, small(3), 0.6);
        }),
    ];
    p.lamp = draw(|s| {
        s.tube(&[v(0.0, 0.30, 0.0), v(0.02, 0.42, 0.18), v(0.0, 0.34, 0.32)], 0.055, 0.03, 6, bark);
        s.tube(&[v(0.0, 0.34, 0.31), v(0.0, 0.22, 0.31)], 0.016, 0.016, 4, bark);
        s.bulb(v(0.0, -0.22, 0.31), 0.17, 0.46, resin);
    });
    p.bulb = draw(|s| s.bulb(v(0.0, -0.10, 0.34), 0.15, 0.24, resin));
    p.litter = vec![
        draw(|s| s.lathe_at(Vec3::ZERO, &[(0.0, 0.42, 0.7), (0.11, 0.26, 0.95), (0.20, 0.05, 1.1)], 9, leaves, 0.25, 7)),
        draw(|s| {
            for i in 0..3 {
                s.bulb(v(-0.16 + 0.17 * i as f32, 0.0, 0.07 * (i % 2) as f32), 0.09 + 0.03 * roll(i, 2), 0.17, resin);
            }
        }),
        draw(|s| {
            for (x, z, h, r) in [(0.0, 0.0, 0.22, 0.15), (0.20, 0.05, 0.14, 0.10)] {
                mushroom(s, v(x, 0.0, z), h, r, wood, leaves);
            }
        }),
        draw(|s| sprig(s, Vec3::ZERO, 0.6, small(3), 0.5)),
        heap(bark, 41),
    ];
}

fn ice(p: &mut Plan) {
    let (glass, snow, lit, stone) = (stuff(0), stuff(1), stuff(2), stuff(3));
    let icicles = |s: &mut Shape, seed: u32| {
        for i in 0..8 {
            let x = -0.46 + 0.13 * i as f32;
            let long = 0.35 + 0.75 * roll(seed, i);
            let z = 0.08 + 0.12 * roll(seed, i + 20);
            s.shard(v(x, 1.96, z), v(x, 1.96 - long, z), 0.05 + 0.05 * roll(seed, i + 40), 5, glass);
        }
        s.rock(v(0.0, 1.88, 0.05), 0.46, 0.18, snow, seed);
    };
    p.pillars = vec![
        draw(|s| {
            s.lathe_at(v(0.0, 0.0, 0.12), &[(0.0, 0.36, 0.6), (0.35, 0.20, 0.8), (1.0, 0.13, 1.0), (1.6, 0.20, 1.0), (2.1, 0.36, 1.0)], 7, pillar(0), 0.12, 6);
            s.rock(v(0.05, 0.0, 0.26), 0.40, 0.13, snow, 4);
        }),
        draw(|s| {
            for (x, z, h, r) in [(0.0, 0.10, 1.70, 0.20), (0.24, 0.20, 1.05, 0.14), (-0.22, 0.22, 0.75, 0.13), (0.06, 0.36, 0.42, 0.10)] {
                s.shard(v(x, 0.0, z), v(x * 1.4, h, z * 1.2), r, 6, glass);
            }
        }),
    ];
    p.features = vec![
        solid(|s| icicles(s, 3)),
        solid(|s| cluster(s, v(0.0, 0.0, 0.10), 8, 1.15, 0.13, lit, 5)),
        solid(|s| {
            icicles(s, 12);
            s.lathe_at(v(0.0, 0.0, 0.16), &[(0.0, 0.56, 0.85), (0.16, 0.40, 0.95), (0.32, 0.10, 1.05)], 9, snow, 0.12, 4);
        }),
        solid(|s| {
            // A waterfall that never landed.
            for i in 0..6 {
                let x = -0.34 + 0.135 * i as f32;
                let z = 0.10 + 0.08 * roll(i, 2);
                s.lathe_at(v(x, 0.0, z), &[(0.0, 0.15, 0.7), (0.3, 0.08, 0.9), (1.2, 0.07, 1.0), (1.8, 0.12, 1.05), (2.0, 0.12, 1.1)], 6, pillar(1), 0.16, i + 7);
            }
        }),
        solid(|s| {
            s.rock(v(-0.10, 0.0, 0.14), 0.38, 0.55, stone, 8);
            s.rock(v(-0.10, 0.44, 0.14), 0.30, 0.16, snow, 9);
            cluster(s, v(0.30, 0.0, 0.20), 4, 0.55, 0.08, lit, 15);
        }),
    ];
    p.lamp = draw(|s| {
        s.rock(v(0.0, -0.22, 0.04), 0.24, 0.20, glass, 3);
        for (x, y, z, r) in [(0.0, 0.36, 0.22, 0.09), (-0.22, 0.20, 0.20, 0.065), (0.22, 0.16, 0.22, 0.07), (0.09, 0.10, 0.36, 0.05)] {
            s.shard(v(x * 0.2, -0.14, 0.06), v(x, y, z), r, 5, lit);
        }
    });
    p.bulb = draw(|s| s.shard(v(0.0, -0.05, 0.12), v(0.0, 0.26, 0.24), 0.05, 5, lit));
    p.litter = vec![
        draw(|s| s.lathe_at(Vec3::ZERO, &[(0.0, 0.48, 0.9), (0.12, 0.32, 0.98), (0.22, 0.06, 1.05)], 9, snow, 0.16, 3)),
        draw(|s| cluster(s, Vec3::ZERO, 5, 0.42, 0.07, glass, 8)),
        heap(stone, 51),
        draw(|s| cluster(s, Vec3::ZERO, 4, 0.34, 0.06, lit, 28)),
        bones(),
    ];
}

fn lava(p: &mut Plan) {
    let (rock, molten, top, black) = (stuff(0), stuff(1), stuff(2), stuff(3));
    let organ = |s: &mut Shape, seed: u32, high: f32| {
        for i in 0..7 {
            let (col, row) = (i % 4, i / 4);
            let x = -0.33 + 0.22 * col as f32 + 0.11 * row as f32;
            let h = high * (0.45 + 0.55 * roll(seed, i)) * if row == 0 { 1.0 } else { 0.62 };
            s.at(go(x, 0.0, 0.04 + 0.19 * row as f32), |s| {
                s.lathe(&[(0.0, 0.125, 0.45), (h, 0.125, 1.0)], 6, pillar(0), 0.0, 0);
            });
            s.at(go(x, h, 0.04 + 0.19 * row as f32), |s| s.lathe(&[(0.0, 0.125, 1.0), (0.015, 0.11, 1.1)], 6, top, 0.0, 0));
        }
    };
    p.pillars = vec![draw(|s| organ(s, 4, 2.1)), draw(|s| organ(s, 19, 1.6))];
    p.features = vec![
        Piece {
            solid: draw(|s| {
                s.rock(v(-0.26, 1.35, 0.02), 0.22, 0.34, rock, 2);
                s.rock(v(0.26, 1.35, 0.02), 0.22, 0.30, rock, 3);
                for i in 0..7 {
                    let a = PI * i as f32 / 6.0;
                    s.rock(v(a.cos() * 0.46, 0.0, 0.10 + a.sin() * 0.44), 0.15, 0.18, black, 20 + i);
                }
            }),
            flow: {
                let mut f = pour(0.0, 0.34, v(0.0, 1.62, 0.12), v(0.0, 0.10, 0.30));
                f.raw([v(-0.40, 0.09, 0.50), v(0.40, 0.09, 0.50), v(0.40, 0.09, 0.0), v(-0.40, 0.09, 0.0)], [[0.0, 3.2], [1.0, 3.2], [1.0, 2.6], [0.0, 2.6]], [1.0; 4]);
                f
            },
            ..default()
        },
        solid(|s| cluster(s, v(0.0, 0.0, 0.10), 7, 1.05, 0.13, black, 6)),
        solid(|s| {
            s.rock(v(-0.05, 0.0, 0.16), 0.44, 0.62, rock, 12);
            s.rock(v(-0.03, 0.02, 0.24), 0.40, 0.34, molten, 13);
            s.rock(v(0.30, 0.0, 0.30), 0.20, 0.24, rock, 14);
        }),
        solid(|s| organ(s, 33, 1.2)),
        solid(|s| {
            for i in 0..6 {
                let x = -0.42 + 0.16 * i as f32;
                s.shard(v(x, 2.0, 0.10), v(x, 2.0 - 0.3 - 0.6 * roll(i, 8), 0.12), 0.09, 5, black);
            }
        }),
    ];
    p.lamp = draw(|s| {
        s.lathe_at(v(0.0, -0.22, 0.14), &[(0.0, 0.10, 0.5), (0.14, 0.22, 0.8), (0.22, 0.25, 1.0), (0.18, 0.19, 0.6)], 8, rock, 0.10, 3);
        s.lathe_at(v(0.0, -0.06, 0.14), &[(0.0, 0.19, 1.0), (0.03, 0.12, 1.2)], 8, molten, 0.0, 0);
    });
    p.fires = vec![(v(0.0, 0.30, 0.15), 0.74)];
    p.litter = vec![
        heap(rock, 61),
        draw(|s| cluster(s, Vec3::ZERO, 5, 0.44, 0.07, black, 8)),
        draw(|s| {
            s.rock(Vec3::ZERO, 0.25, 0.20, black, 5);
            s.rock(v(0.02, 0.01, 0.05), 0.23, 0.11, molten, 6);
        }),
        heap(black, 65),
        bones(),
    ];
}

fn machine(p: &mut Plan) {
    let (steel, brass, rust, pipe) = (stuff(0), stuff(1), stuff(2), stuff(3));
    p.pillars = vec![draw(|s| {
        s.cuboid(v(0.0, 0.0, 0.05), v(0.44, 2.0, 0.10), pillar(0), [0.5, 1.0]);
        s.cuboid(v(0.0, 0.0, 0.14), v(0.13, 2.0, 0.12), pillar(1), [0.4, 0.9]);
        s.cuboid(v(0.0, 0.0, 0.23), v(0.44, 2.0, 0.07), pillar(0), [0.5, 1.0]);
        s.cuboid(v(0.0, 0.0, 0.16), v(0.60, 0.16, 0.42), steel, [0.5, 0.9]);
        s.cuboid(v(0.0, 1.86, 0.16), v(0.60, 0.14, 0.42), brass, [0.9, 1.0]);
    })];
    let flange = |s: &mut Shape, at: Vec3, along: Quat, r: f32| {
        s.at(Transform::from_translation(at).with_rotation(along), |s| s.lathe(&[(-0.035, r, 0.7), (0.035, r, 1.05)], 8, brass, 0.0, 0));
    };
    let sideways = Quat::from_rotation_z(PI * 0.5);
    let run = |s: &mut Shape, y: f32, z: f32, r: f32, t: Tile| {
        s.tube(&[v(-0.52, y, z), v(0.0, y, z), v(0.52, y, z)], r, r, 8, t);
        flange(s, v(-0.30, y, z), sideways, r * 1.45);
    };
    p.features = vec![
        solid(|s| {
            run(s, 0.52, 0.17, 0.11, brass);
            run(s, 0.86, 0.13, 0.075, rust);
            run(s, 1.42, 0.16, 0.10, pipe);
            s.tube(&[v(0.24, 0.52, 0.17), v(0.24, 1.0, 0.24), v(0.24, 1.42, 0.16)], 0.055, 0.055, 7, brass);
        }),
        Piece {
            solid: draw(|s| {
                s.cuboid(v(0.0, 0.0, 0.05), v(0.94, 1.90, 0.10), steel, [0.35, 0.6]);
                s.tube(&[v(0.42, 0.0, 0.18), v(0.42, 1.0, 0.18), v(0.42, 1.95, 0.18)], 0.06, 0.06, 7, pipe);
            }),
            wheels: vec![
                (draw(|s| s.wheel(0.46, 0.10, 12, brass)), v(-0.10, 1.12, 0.12), 0.5),
                (draw(|s| s.wheel(0.27, 0.10, 7, rust)), v(0.17, 0.48, 0.13), -0.857),
            ],
            ..default()
        },
        solid(|s| {
            s.cuboid(v(0.0, 0.0, 0.20), v(0.92, 1.46, 0.40), steel, [0.4, 0.95]);
            s.quad([v(-0.46, 0.0, 0.405), v(0.46, 0.0, 0.405), v(0.46, 1.46, 0.405), v(-0.46, 1.46, 0.405)], special(0), [0.0, 0.5, 1.0, 1.96], [0.8, 0.8, 1.0, 1.0]);
            s.cuboid(v(0.0, 1.46, 0.20), v(1.0, 0.09, 0.48), brass, [0.9, 1.05]);
            s.lathe_at(v(0.20, 1.50, 0.18), &[(0.0, 0.14, 0.6), (0.56, 0.12, 0.9)], 8, rust, 0.0, 0);
        }),
        solid(|s| {
            run(s, 1.62, 0.15, 0.09, brass);
            for i in 0..4 {
                let x = -0.36 + 0.22 * i as f32;
                let sag = 0.35 + 0.4 * roll(i, 2);
                s.tube(&[v(x, 1.55, 0.16), v(x + 0.10, 1.55 - sag, 0.26), v(x + 0.24, 1.50, 0.16)], 0.03, 0.03, 5, if i % 2 == 0 { rust } else { steel });
            }
        }),
        solid(|s| {
            s.lathe_at(v(-0.10, 0.0, 0.26), &[(0.0, 0.29, 0.5), (0.05, 0.30, 0.7), (0.92, 0.30, 1.0), (1.08, 0.20, 1.1), (1.12, 0.08, 1.15)], 11, brass, 0.0, 0);
            for y in [0.22, 0.72] {
                s.lathe_at(v(-0.10, y, 0.26), &[(0.0, 0.32, 0.6), (0.07, 0.32, 0.8)], 11, steel, 0.0, 0);
            }
            s.tube(&[v(-0.10, 1.08, 0.26), v(-0.10, 1.38, 0.26), v(0.0, 1.52, 0.18), v(0.10, 1.56, -0.02)], 0.07, 0.07, 7, pipe);
            s.tube(&[v(0.30, 0.0, 0.18), v(0.30, 1.0, 0.18), v(0.30, 2.0, 0.18)], 0.075, 0.075, 7, rust);
        }),
    ];
    p.lamp = draw(|s| {
        s.cuboid(v(0.0, -0.16, 0.04), v(0.28, 0.42, 0.08), brass, [0.7, 1.0]);
        s.cuboid(v(0.0, 0.24, 0.18), v(0.26, 0.05, 0.28), steel, [0.8, 1.0]);
        s.cuboid(v(0.0, -0.16, 0.18), v(0.24, 0.05, 0.26), steel, [0.5, 0.7]);
        for (x, z) in [(-0.10, 0.28), (0.10, 0.28), (-0.10, 0.10), (0.10, 0.10)] {
            s.cuboid(v(x, -0.12, z), v(0.025, 0.38, 0.025), steel, [0.4, 0.6]);
        }
    });
    p.bulb = draw(|s| s.lathe_at(v(0.0, -0.11, 0.18), &[(0.0, 0.06, 1.0), (0.05, 0.085, 1.0), (0.28, 0.085, 1.0), (0.34, 0.05, 1.0)], 8, brass, 0.0, 0));
    p.litter = vec![
        draw(|s| {
            s.at(go(0.0, 0.02, 0.10).with_rotation(Quat::from_rotation_x(-1.32)), |s| s.wheel(0.30, 0.07, 9, brass));
        }),
        draw(|s| {
            s.lathe_at(Vec3::ZERO, &[(0.0, 0.19, 0.55), (0.46, 0.19, 0.95), (0.47, 0.15, 1.0)], 10, rust, 0.0, 0);
            s.lathe_at(v(0.0, 0.16, 0.0), &[(0.0, 0.205, 0.7), (0.05, 0.205, 0.9)], 10, steel, 0.0, 0);
        }),
        draw(|s| {
            s.cuboid(v(0.0, 0.0, 0.0), v(0.46, 0.34, 0.36), steel, [0.55, 0.95]);
            s.cuboid(v(0.02, 0.34, 0.0), v(0.34, 0.20, 0.28), brass, [0.8, 1.0]);
        }),
        draw(|s| {
            s.tube(&[v(-0.36, 0.08, 0.02), v(0.10, 0.08, 0.10), v(0.34, 0.08, 0.02)], 0.08, 0.08, 7, pipe);
            s.tube(&[v(-0.20, 0.06, 0.22), v(0.24, 0.06, 0.26)], 0.06, 0.06, 7, rust);
        }),
        bones(),
    ];
}

fn hive(p: &mut Plan) {
    let (bone, slurry, shell, comb) = (stuff(0), stuff(1), stuff(2), stuff(3));
    let rib = |s: &mut Shape, lean: f32| {
        let path: Vec<Vec3> = (0..=9)
            .map(|i| {
                let a = i as f32 / 9.0 * PI * 0.62;
                v(lean * (i as f32 / 9.0), a.sin() * 1.98, 0.06 + 0.46 * a.cos().max(-0.12) * (1.0 - 0.3 * a.sin()))
            })
            .collect();
        s.tube(&path, 0.13, 0.075, 7, pillar(0));
        s.lathe_at(path[0] + v(0.0, 0.0, 0.0), &[(0.0, 0.22, 0.5), (0.16, 0.17, 0.8), (0.22, 0.10, 0.9)], 8, shell, 0.12, 3);
    };
    p.pillars = vec![draw(|s| rib(s, 0.10)), draw(|s| rib(s, -0.12))];
    p.features = vec![
        solid(|s| {
            for (x, y, z, r) in [(-0.24, 0.0, 0.20, 0.21), (0.16, 0.0, 0.26, 0.25), (0.40, 0.0, 0.12, 0.15), (-0.06, 0.30, 0.10, 0.19), (0.24, 0.40, 0.08, 0.17), (-0.02, 0.0, 0.46, 0.13)] {
                s.bulb(v(x, y, z), r, r * 2.1, slurry);
                s.lathe_at(v(x, y - 0.01, z), &[(0.0, r * 0.62, 0.5), (r * 0.5, r * 1.03, 0.8), (r * 0.62, r * 0.95, 0.9)], 7, shell, 0.12, 5);
            }
        }),
        Piece { solid: hanging(tall(0), 0.0, 1.98, 1.0, 1.7), ..default() },
        solid(|s| {
            for i in 0..5 {
                let a = PI * (0.12 + 0.19 * i as f32);
                let tip = v(a.cos() * 0.62, 0.95 + 0.4 * a.sin(), 0.52);
                s.tube(&[v(a.cos() * 0.16, 0.90 + 0.16 * a.sin(), 0.0), v(a.cos() * 0.52, 0.90 + 0.5 * a.sin(), 0.22), tip], 0.07, 0.012, 6, bone);
            }
            s.bulb(v(0.0, 0.72, 0.02), 0.20, 0.42, slurry);
        }),
        Piece {
            solid: draw(|s| {
                s.lathe_at(v(0.0, 1.25, 0.02), &[(0.0, 0.14, 0.6), (0.12, 0.28, 0.8), (0.30, 0.24, 1.0), (0.40, 0.08, 1.1)], 8, comb, 0.14, 6);
                s.lathe_at(v(0.0, 0.0, 0.24), &[(0.0, 0.38, 0.9), (0.06, 0.28, 1.1), (0.10, 0.04, 1.2)], 9, slurry, 0.14, 3);
            }),
            flow: pour(0.0, 0.15, v(0.0, 1.32, 0.22), v(0.0, 0.05, 0.26)),
            ..default()
        },
        solid(|s| {
            // Something large that did not get out.
            s.lathe_at(v(0.0, 0.0, 0.24), &[(0.0, 0.26, 0.6), (0.20, 0.36, 0.8), (0.44, 0.33, 1.0), (0.58, 0.16, 1.1)], 9, bone, 0.08, 4);
            for x in [-0.14, 0.14] {
                s.rock(v(x, 0.24, 0.50), 0.09, 0.13, comb, 5);
                s.shard(v(x * 1.3, 0.10, 0.44), v(x * 0.6, -0.02, 0.72), 0.045, 5, bone);
            }
            s.tube(&[v(-0.24, 0.44, 0.22), v(-0.50, 0.74, 0.26), v(-0.42, 1.08, 0.36)], 0.08, 0.012, 6, bone);
            s.tube(&[v(0.24, 0.44, 0.22), v(0.50, 0.74, 0.26), v(0.42, 1.08, 0.36)], 0.08, 0.012, 6, bone);
        }),
    ];
    p.lamp = draw(|s| {
        s.tube(&[v(0.0, 0.32, 0.0), v(0.0, 0.40, 0.16), v(0.0, 0.26, 0.26)], 0.05, 0.03, 6, shell);
        s.bulb(v(0.0, -0.26, 0.26), 0.18, 0.54, slurry);
        for i in 0..4 {
            let a = i as f32 * PI * 0.5 + 0.6;
            let o = v(a.cos(), 0.0, a.sin());
            s.tube(&[v(0.0, 0.28, 0.26), v(0.0, 0.05, 0.26) + o * 0.20, v(0.0, -0.22, 0.26) + o * 0.13], 0.022, 0.012, 4, shell);
        }
    });
    p.bulb = draw(|s| s.bulb(v(0.0, -0.16, 0.30), 0.15, 0.32, slurry));
    p.litter = vec![
        draw(|s| {
            for i in 0..4 {
                let r = 0.09 + 0.05 * roll(i, 3);
                s.bulb(v(-0.20 + 0.15 * i as f32, 0.0, 0.12 * (i % 2) as f32), r, r * 2.0, slurry);
            }
        }),
        heap(bone, 71),
        draw(|s| {
            for i in 0..5 {
                let x = -0.24 + 0.12 * i as f32;
                s.shard(v(x, 0.0, 0.0), v(x * 1.5, 0.22 + 0.24 * roll(i, 6), 0.05), 0.05, 5, shell);
            }
        }),
        bones(),
        heap(shell, 75),
    ];
}

fn velvet(p: &mut Plan) {
    let (cream, gold, cloth, rose) = (stuff(0), stuff(1), stuff(2), stuff(3));
    p.pillars = vec![draw(|s| column(s, 0.0, 0.20, 2.0, cream, gold))];
    let drape = |s: &mut Shape, from: f32, to: f32| {
        const FOLDS: u32 = 7;
        let at = |i: u32, y: f32| {
            let k = i as f32 / FOLDS as f32;
            let pull = 1.0 - 0.45 * (1.0 - (y - 0.75).abs() / 1.2).max(0.0);
            v(from + (to - from) * k * pull, y, if i.is_multiple_of(2) { 0.07 } else { 0.19 })
        };
        for (y0, y1) in [(0.02, 0.45), (0.45, 0.85), (0.85, 1.40), (1.40, 1.86)] {
            for i in 0..FOLDS {
                let p = [at(i, y0), at(i + 1, y0), at(i + 1, y1), at(i, y1)];
                let p = if to < from { [p[1], p[0], p[3], p[2]] } else { p };
                let k = i as f32 / FOLDS as f32;
                let (a, b) = if i % 2 == 0 { (0.6, 1.05) } else { (1.05, 0.6) };
                s.quad(p, cloth, [k * 0.8, 0.1, k * 0.8 + 0.12, 0.5], [a * 0.8, b * 0.8, b, a]);
            }
        }
    };
    p.features = vec![
        solid(|s| {
            drape(s, -0.5, 0.0);
            drape(s, 0.5, 0.0);
            s.tube(&[v(-0.54, 1.88, 0.14), v(0.0, 1.88, 0.14), v(0.54, 1.88, 0.14)], 0.035, 0.035, 6, gold);
        }),
        solid(|s| {
            // A mirror nobody is in.
            s.cuboid(v(0.0, 0.0, 0.16), v(0.72, 0.62, 0.32), cream, [0.55, 0.95]);
            s.cuboid(v(0.0, 0.62, 0.16), v(0.80, 0.06, 0.38), gold, [0.9, 1.05]);
            hoop(s, v(0.0, 1.22, 0.10), 0.36, 0.05, gold, true);
            s.at(go(0.0, 1.22, 0.05).with_rotation(Quat::from_rotation_x(PI * 0.5)), |s| s.lathe(&[(0.0, 0.35, 1.0), (0.03, 0.34, 1.15)], 14, stuff(0), 0.0, 0));
            pot(s, v(0.26, 0.68, 0.18), 0.09, 0.26, gold);
        }),
        solid(|s| {
            s.cuboid(v(0.0, 0.0, 0.22), v(0.44, 0.14, 0.44), cream, [0.55, 0.9]);
            s.lathe_at(v(0.0, 0.14, 0.22), &[(0.0, 0.15, 0.7), (0.52, 0.12, 1.0), (0.58, 0.19, 1.05)], 10, cream, 0.0, 0);
            pot(s, v(0.0, 0.72, 0.22), 0.20, 0.42, gold);
            for i in 0..3 {
                sprig(s, v(-0.10 + 0.1 * i as f32, 1.08, 0.22), 0.52, small(1), i as f32 * 0.7);
            }
        }),
        solid(|s| {
            // The house keeps its heart where everyone can see it.
            s.bulb(v(-0.10, 1.02, 0.12), 0.17, 0.42, rose);
            s.bulb(v(0.10, 1.02, 0.12), 0.17, 0.42, rose);
            s.shard(v(0.0, 1.26, 0.13), v(0.0, 0.80, 0.13), 0.20, 7, rose);
            hoop(s, v(0.0, 1.16, 0.06), 0.40, 0.04, gold, true);
            for (x, y) in [(-0.40, 1.9), (0.40, 1.9), (-0.36, 0.2), (0.36, 0.2)] {
                s.tube(&wander(v(x * 0.4, 1.12, 0.10), v(x, y, 0.05), 0.08, 5, (x * 10.0) as i32 as u32), 0.035, 0.018, 5, rose);
            }
        }),
        Piece { solid: hanging(tall(1), 0.0, 1.98, 1.0, 1.7), ..default() },
    ];
    p.lamp = draw(|s| {
        s.lathe_at(v(0.0, -0.10, 0.03), &[(0.0, 0.10, 0.7), (0.20, 0.10, 1.0)], 8, gold, 0.0, 0);
        for x in [-0.22, 0.0, 0.22] {
            let up = if x == 0.0 { 0.14 } else { 0.05 };
            s.tube(&[v(0.0, -0.02, 0.06), v(x * 0.7, -0.10, 0.18), v(x, up - 0.04, 0.22)], 0.026, 0.02, 5, gold);
            s.lathe_at(v(x, up - 0.04, 0.22), &[(0.0, 0.03, 0.8), (0.03, 0.065, 1.0)], 7, gold, 0.0, 0);
            s.lathe_at(v(x, up, 0.22), &[(0.0, 0.034, 0.9), (0.17, 0.030, 1.1)], 6, cream, 0.0, 0);
        }
    });
    p.fires = vec![(v(0.0, 0.42, 0.22), 0.34), (v(-0.22, 0.33, 0.22), 0.30), (v(0.22, 0.33, 0.22), 0.30)];
    p.litter = vec![
        draw(|s| {
            // A stool, tipped over long ago.
            s.at(go(0.0, 0.16, 0.0).with_rotation(Quat::from_euler(EulerRot::YXZ, 0.5, 1.45, 0.0)), |s| {
                s.lathe(&[(0.0, 0.20, 0.7), (0.09, 0.21, 1.0)], 9, cloth, 0.0, 0);
                for (x, z) in [(-0.12, -0.12), (0.12, -0.12), (0.0, 0.14)] {
                    s.tube(&[v(x, 0.02, z), v(x * 1.4, -0.34, z * 1.4)], 0.022, 0.018, 5, gold);
                }
            });
        }),
        draw(|s| {
            pot(s, Vec3::ZERO, 0.16, 0.38, cream);
            sprig(s, v(0.0, 0.32, 0.0), 0.44, small(1), 0.4);
        }),
        draw(|s| {
            for (x, z, h) in [(0.0, 0.0, 0.24), (0.11, 0.05, 0.15), (-0.09, 0.08, 0.10)] {
                s.lathe_at(v(x, 0.0, z), &[(0.0, 0.06, 0.8), (0.03, 0.036, 0.9), (h, 0.032, 1.1)], 7, cream, 0.0, 0);
            }
        }),
        draw(|s| sprig(s, Vec3::ZERO, 0.6, small(1), 0.8)),
        bones(),
    ];
}

fn oubliette(p: &mut Plan) {
    let (marble, gold, light, _) = (stuff(0), stuff(1), stuff(2), stuff(3));
    p.pillars = vec![draw(|s| {
        column(s, 0.0, 0.22, 2.0, gold, gold);
    })];
    let watcher = |s: &mut Shape, at: Vec3, r: f32| {
        s.bulb(at - Vec3::Y * r, r, r * 2.0, marble);
        s.quad([at + v(-r, -r, r * 1.02), at + v(r, -r, r * 1.02), at + v(r, r, r * 1.02), at + v(-r, r, r * 1.02)], small(3), [0.0, 0.12, 1.0, 1.0], [1.05; 4]);
    };
    p.features = vec![
        solid(|s| {
            // A cell, and it is not empty.
            s.quad([v(-0.44, 0.24, 0.02), v(0.44, 0.24, 0.02), v(0.44, 1.78, 0.02), v(-0.44, 1.78, 0.02)], special(0), [0.20, 0.42, 0.80, 1.62], [0.9; 4]);
            for i in 0..6 {
                let x = -0.40 + 0.16 * i as f32;
                s.tube(&[v(x, 0.20, 0.15), v(x, 1.0, 0.15), v(x, 1.80, 0.15)], 0.028, 0.028, 5, gold);
            }
            for y in [0.16, 0.98, 1.76] {
                s.cuboid(v(0.0, y, 0.14), v(1.0, 0.09, 0.12), gold, [0.85, 1.05]);
            }
        }),
        solid(|s| {
            s.tube(&[v(0.0, 1.86, 0.0), v(0.0, 1.70, 0.24), v(0.0, 1.42, 0.28)], 0.04, 0.03, 6, gold);
            watcher(s, v(0.0, 1.16, 0.28), 0.27);
            hoop(s, v(0.0, 1.16, 0.28), 0.38, 0.026, light, true);
        }),
        Piece { solid: hanging(tall(0), 0.0, 1.98, 1.0, 1.8), ..default() },
        solid(|s| {
            // An angel with its face to the wall.
            s.cuboid(v(0.0, 0.0, 0.22), v(0.58, 0.24, 0.50), marble, [0.6, 0.95]);
            s.lathe_at(v(0.0, 0.24, 0.20), &[(0.0, 0.24, 0.6), (0.55, 0.13, 0.85), (0.86, 0.17, 1.0), (0.98, 0.07, 1.0)], 9, marble, 0.05, 2);
            s.bulb(v(0.0, 1.20, 0.20), 0.11, 0.25, marble);
            hoop(s, v(0.0, 1.56, 0.20), 0.15, 0.022, light, false);
            for side in [-1.0f32, 1.0] {
                for i in 0..4 {
                    let k = i as f32;
                    s.tube(&[v(side * 0.10, 1.05 - 0.08 * k, 0.32), v(side * (0.34 - 0.03 * k), 1.30 - 0.22 * k, 0.30), v(side * (0.46 - 0.05 * k), 0.96 - 0.24 * k, 0.26)], 0.055, 0.02, 5, marble);
                }
            }
        }),
        solid(|s| {
            for (x, y, r) in [(-0.24, 0.62, 0.17), (0.20, 0.92, 0.22), (-0.10, 1.40, 0.15), (0.32, 0.40, 0.12)] {
                watcher(s, v(x, y, 0.06), r);
            }
        }),
    ];
    p.lamp = draw(|s| {
        s.cuboid(v(0.0, -0.10, 0.03), v(0.16, 0.24, 0.06), gold, [0.8, 1.05]);
        s.tube(&[v(0.0, 0.02, 0.04), v(0.0, 0.10, 0.20), v(0.0, 0.02, 0.28)], 0.03, 0.022, 6, gold);
        hoop(s, v(0.0, 0.06, 0.30), 0.21, 0.032, light, false);
        hoop(s, v(0.0, 0.18, 0.30), 0.12, 0.022, light, false);
    });
    p.bulb = draw(|s| s.bulb(v(0.0, -0.02, 0.30), 0.075, 0.18, light));
    p.litter = vec![
        heap(marble, 81),
        draw(|s| {
            s.at(go(0.0, 0.10, 0.0).with_rotation(Quat::from_rotation_z(0.35)), |s| hoop(s, Vec3::ZERO, 0.24, 0.032, light, false));
        }),
        draw(|s| {
            s.lathe_at(Vec3::ZERO, &[(0.0, 0.26, 0.6), (0.10, 0.26, 0.85), (0.12, 0.19, 0.8), (0.46, 0.18, 1.0)], 10, pillar(0), 0.05, 4);
        }),
        draw(|s| watcher(s, v(0.0, 0.16, 0.0), 0.17)),
        heap(gold, 85),
    ];
}

/// A block of masonry held in the air, turned by yaw, pitch and roll.
fn aloft(s: &mut Shape, at: Vec3, size: Vec3, [yaw, pitch, lean]: [f32; 3], t: Tile) {
    let turn = Quat::from_euler(EulerRot::YXZ, yaw, pitch, lean);
    s.at(Transform::from_translation(at).with_rotation(turn), |s| {
        let h = size * 0.5;
        s.cuboid(v(0.0, -h.y, 0.0), size, t, [0.8, 1.05]);
        s.slab(v(-h.x, -h.y, -h.z), Vec3::X, Vec3::Z, [size.x, size.z], t, [0.6, 0.6]);
    });
}

/// A length of column held in the air, closed at both ends.
fn drum(s: &mut Shape, at: Vec3, r: f32, long: f32, [yaw, pitch, lean]: [f32; 3], t: Tile, band: Tile) {
    let turn = Quat::from_euler(EulerRot::YXZ, yaw, pitch, lean);
    s.at(Transform::from_translation(at).with_rotation(turn), |s| {
        let h = long * 0.5;
        s.lathe(&[(-h, 0.0, 0.6), (-h + 0.01, r, 0.7), (h, r, 1.0)], 9, t, 0.05, 6);
        s.lathe(&[(h - 0.05, r * 1.04, 1.0), (h, r * 1.04, 1.1)], 9, band, 0.0, 0);
    });
}

/// A thin ring of old gold set flat into a wall.
fn inlay(s: &mut Shape, y: f32, r: f32, t: Tile) {
    hoop(s, v(0.0, y, 0.015), r, 0.016, t, true);
}

fn still_point(p: &mut Plan) {
    let (black, gold, star, raw) = (stuff(0), stuff(1), stuff(2), stuff(3));
    let stump = |s: &mut Shape, high: f32| {
        s.cuboid(v(0.0, 0.0, 0.15), v(0.58, 0.12, 0.46), black, [0.7, 0.95]);
        s.at(go(0.0, 0.12, 0.13), |s| s.lathe(&[(0.0, 0.22, 0.7), (high, 0.20, 1.05)], 10, raw, 0.0, 0));
        s.at(go(0.0, 0.12, 0.13), |s| s.lathe(&[(0.0, 0.235, 0.8), (high * 0.7, 0.215, 1.0)], 10, pillar(0), 0.0, 0));
    };
    p.pillars = vec![
        draw(|s| column(s, 0.0, 0.20, 1.98, black, gold)),
        // Broken through, and the rest of it never came down.
        draw(|s| {
            stump(s, 0.55);
            drum(s, v(0.07, 1.18, 0.14), 0.20, 0.48, [0.4, 0.06, -0.20], raw, gold);
            aloft(s, v(-0.06, 1.86, 0.14), v(0.56, 0.16, 0.42), [0.3, -0.10, 0.28], raw);
            aloft(s, v(-0.22, 0.82, 0.18), v(0.11, 0.09, 0.10), [0.8, 0.5, 0.3], raw);
            aloft(s, v(0.24, 1.55, 0.12), v(0.08, 0.11, 0.08), [0.2, 0.9, 0.6], raw);
        }),
    ];
    p.features = vec![
        // A stair that was on its way somewhere.
        solid(|s| {
            for i in 0..5 {
                let k = i as f32;
                let at = v(-0.62 + 0.30 * k, 2.28 + 0.19 * k + 0.03 * (k * 2.0).sin(), -0.45);
                aloft(s, at, v(0.34, 0.13, 0.55), [0.05 * k, 0.04, 0.10 + 0.025 * k], raw);
                aloft(s, at + v(-0.02, 0.085, 0.01), v(0.34, 0.03, 0.55), [0.05 * k, 0.04, 0.10 + 0.025 * k], gold);
            }
            inlay(s, 1.05, 0.40, gold);
            inlay(s, 1.05, 0.30, gold);
        }),
        solid(|s| {
            drum(s, v(-0.10, 2.50, -0.35), 0.24, 0.75, [0.3, 0.15, 0.95], raw, gold);
            aloft(s, v(0.52, 2.98, -0.40), v(0.46, 0.17, 0.46), [0.6, 0.35, 0.55], raw);
            drum(s, v(-0.62, 2.22, -0.30), 0.23, 0.20, [1.0, -0.3, 0.6], raw, gold);
            aloft(s, v(0.20, 2.78, -0.30), v(0.10, 0.08, 0.09), [0.4, 0.4, 0.4], raw);
            inlay(s, 1.05, 0.34, gold);
        }),
        // A great ring, with what it held stopped beside it.
        solid(|s| {
            let turn = Quat::from_euler(EulerRot::YXZ, 0.35, 0.25, 0.0);
            s.at(go(0.0, 2.78, -0.45).with_rotation(turn), |s| {
                hoop(s, Vec3::ZERO, 0.56, 0.024, gold, true);
                hoop(s, Vec3::ZERO, 0.43, 0.014, gold, true);
            });
            aloft(s, v(0.02, 2.76, -0.45), v(0.28, 0.28, 0.20), [0.7, 0.6, 0.5], raw);
            aloft(s, v(0.62, 2.30, -0.30), v(0.16, 0.12, 0.14), [0.2, 0.7, 0.9], raw);
            inlay(s, 1.05, 0.22, gold);
        }),
        // A piece of some other floor, ring and all.
        solid(|s| {
            let turn = Quat::from_euler(EulerRot::YXZ, -0.25, 0.50, -0.30);
            s.at(go(0.05, 2.62, -0.50).with_rotation(turn), |s| {
                aloft(s, Vec3::ZERO, v(1.05, 0.14, 0.80), [0.0; 3], raw);
                hoop(s, v(0.0, 0.085, 0.0), 0.28, 0.018, gold, false);
                aloft(s, v(0.68, -0.02, 0.18), v(0.20, 0.13, 0.30), [0.5, 0.1, 0.2], raw);
            });
            for (x, y, r) in [(-0.60, 2.18, 0.11), (-0.42, 2.02, 0.07), (0.50, 2.16, 0.09), (0.66, 3.00, 0.08)] {
                aloft(s, v(x, y, -0.25), Vec3::splat(r), [x * 3.0, y, x + y], raw);
            }
        }),
        // Courses of a wall, parted and held.
        solid(|s| {
            for (x, y, z, w, turn) in [
                (-0.46, 2.26, -0.40, 0.50, [0.10, 0.0, 0.14]),
                (0.10, 2.38, -0.42, 0.44, [-0.20, 0.10, -0.08]),
                (0.56, 2.20, -0.36, 0.30, [0.45, 0.2, -0.35]),
                (-0.18, 2.72, -0.50, 0.46, [0.30, -0.15, -0.22]),
                (0.38, 2.96, -0.55, 0.28, [-0.50, 0.3, 0.45]),
            ] {
                aloft(s, v(x, y, z), v(w, 0.22, 0.32), turn, raw);
                aloft(s, v(x, y + 0.13, z), v(w * 0.96, 0.025, 0.30), turn, gold);
            }
            inlay(s, 1.05, 0.40, gold);
        }),
    ];
    p.lamp = draw(|s| {
        s.cuboid(v(0.0, -0.08, 0.02), v(0.09, 0.16, 0.04), gold, [0.8, 1.05]);
        s.tube(&[v(0.0, 0.0, 0.03), v(0.0, 0.04, 0.24)], 0.018, 0.012, 5, gold);
        hoop(s, v(0.0, 0.12, 0.26), 0.20, 0.018, gold, true);
        hoop(s, v(0.0, 0.12, 0.26), 0.13, 0.010, gold, true);
    });
    p.bulb = draw(|s| {
        let at = v(0.0, 0.12, 0.26);
        for end in [Vec3::Y, Vec3::NEG_Y, Vec3::X * 0.6, Vec3::NEG_X * 0.6] {
            s.shard(at, at + end * 0.12, 0.028, 4, star);
        }
    });
    p.litter = vec![
        draw(|s| {
            s.rock(v(-0.08, 0.0, 0.0), 0.18, 0.14, black, 91);
            s.rock(v(0.18, 0.0, 0.08), 0.11, 0.10, raw, 92);
        }),
        draw(|s| hoop(s, v(0.0, 0.03, 0.0), 0.24, 0.016, gold, false)),
        draw(|s| s.lathe_at(Vec3::ZERO, &[(0.0, 0.23, 0.6), (0.10, 0.23, 0.85), (0.12, 0.18, 0.8), (0.26, 0.17, 1.0)], 10, black, 0.04, 4)),
        // Still on its way down.
        draw(|s| {
            aloft(s, v(-0.10, 0.34, 0.0), v(0.16, 0.11, 0.13), [0.5, 0.6, 0.4], raw);
            aloft(s, v(0.14, 0.16, 0.06), v(0.09, 0.09, 0.09), [1.1, 0.3, 0.8], black);
            aloft(s, v(0.02, 0.56, -0.04), v(0.06, 0.06, 0.06), [0.2, 0.9, 0.3], raw);
        }),
    ];
}

fn blob(s: &mut Shape, foot: Vec3, r: f32, high: f32, hue: usize) {
    let t = small(8 + hue);
    s.lathe_at(foot, &[(0.0, r * 0.82, 0.55), (high * 0.30, r, 0.8), (high * 0.68, r * 0.80, 1.0), (high * 0.92, r * 0.45, 1.15), (high, 0.0, 1.25)], 9, t, 0.0, 0);
    let g = (r * 0.22).max(0.016);
    let at = foot + v(-r * 0.34, high * 0.68, r * 0.84);
    s.quad([at + v(-g, -g, 0.0), at + v(g, -g, 0.0), at + v(g, g, 0.0), at + v(-g, g, 0.0)], t, [0.08, 0.76, 0.14, 0.82], [1.9; 4]);
}

/// Lying on the floor, or in a basin.
fn puddle(s: &mut Shape, at: Vec3, r: f32, hue: usize, seed: u32) {
    s.lathe_at(at, &[(0.0, r, 0.45), (0.022, r * 0.86, 0.75), (0.03, r * 0.5, 0.9)], 10, small(8 + hue), 0.16, seed);
}

fn worn(s: &mut Shape, foot: Vec3, r: f32, high: f32, t: Tile, seed: u32) {
    s.lathe_at(foot, &[(0.0, r * 0.78, 0.5), (high * 0.22, r, 0.7), (high * 0.62, r * 0.94, 0.95), (high * 0.90, r * 0.62, 1.1), (high, 0.0, 1.2)], 11, t, 0.05, seed);
}

fn gathering_place(p: &mut Plan) {
    let (stone, dark, husk, gloss) = (stuff(0), stuff(1), stuff(2), stuff(3));
    let waisted = |s: &mut Shape, t: Tile, hue: usize, seed: u32| {
        s.lathe_at(v(0.0, 0.0, 0.12), &[(0.0, 0.40, 0.55), (0.14, 0.30, 0.75), (0.55, 0.17, 0.95), (1.05, 0.14, 1.0), (1.55, 0.19, 1.0), (1.92, 0.30, 0.95), (2.1, 0.36, 0.85)], 11, t, 0.05, seed);
        puddle(s, v(0.04, 0.0, 0.46), 0.22, hue, seed);
        blob(s, v(-0.20, 0.12, 0.36), 0.08, 0.10, hue);
    };
    p.pillars = vec![draw(|s| waisted(s, pillar(0), 5, 4)), draw(|s| waisted(s, pillar(1), 2, 19))];
    p.features = vec![
        solid(|s| {
            s.lathe_at(v(0.0, 0.0, 0.28), &[(0.0, 0.30, 0.5), (0.10, 0.24, 0.7), (0.30, 0.36, 0.95), (0.40, 0.40, 1.1), (0.41, 0.31, 0.6)], 12, stone, 0.03, 3);
            puddle(s, v(0.0, 0.38, 0.28), 0.32, 0, 5);
            blob(s, v(0.02, 0.39, 0.28), 0.13, 0.15, 0);
            s.lathe_at(v(0.0, 1.66, 0.06), &[(0.0, 0.05, 0.6), (0.10, 0.20, 0.8), (0.24, 0.17, 1.0), (0.30, 0.0, 1.1)], 9, dark, 0.06, 7);
            s.tube(&[v(0.0, 1.68, 0.20), v(0.0, 1.40, 0.24), v(0.0, 1.14, 0.25)], 0.045, 0.014, 6, small(8));
            blob(s, v(0.0, 1.02, 0.25), 0.055, 0.14, 0);
            blob(s, v(0.0, 0.66, 0.26), 0.028, 0.08, 0);
            puddle(s, v(0.36, 0.0, 0.46), 0.14, 0, 9);
        }),
        solid(|s| {
            for (i, (x, y, r, hue)) in [(-0.34, 1.52, 0.075, 1), (0.22, 1.20, 0.090, 3), (-0.08, 0.76, 0.105, 4), (0.34, 0.42, 0.085, 2)].into_iter().enumerate() {
                let trail = wander(v(x + (roll(i as u32, 3) - 0.5) * 0.3, 2.0, 0.06), v(x, y + r, 0.09), 0.07, 6, i as u32 + 3);
                s.tube(&trail, 0.012, 0.030, 5, small(8 + hue));
                worn(s, v(x, y - 0.05, 0.02), r * 0.9, 0.07, dark, i as u32);
                blob(s, v(x, y, 0.11), r, r * 1.35, hue);
            }
            puddle(s, v(-0.10, 0.0, 0.34), 0.30, 5, 13);
            blob(s, v(-0.14, 0.02, 0.34), 0.17, 0.20, 5);
            blob(s, v(0.20, 0.02, 0.44), 0.07, 0.09, 1);
        }),
        solid(|s| {
            worn(s, v(-0.16, 0.0, 0.20), 0.34, 0.50, stone, 8);
            worn(s, v(0.28, 0.0, 0.26), 0.21, 0.30, gloss, 9);
            worn(s, v(-0.08, 0.44, 0.16), 0.21, 0.30, stone, 10);
            s.lathe_at(v(-0.08, 0.64, 0.16), &[(0.0, 0.215, 0.7), (0.07, 0.15, 1.0), (0.12, 0.0, 1.2)], 11, small(10), 0.08, 4);
            for (x, y, z) in [(-0.22, 0.52, 0.36), (0.06, 0.40, 0.40)] {
                s.tube(&[v(x * 0.6, 0.70, 0.26), v(x, 0.60, z - 0.02), v(x, y, z)], 0.030, 0.012, 5, small(10));
                blob(s, v(x, y - 0.05, z), 0.035, 0.07, 2);
            }
            puddle(s, v(0.18, 0.0, 0.50), 0.18, 2, 15);
        }),
        Piece {
            solid: draw(|s| {
                s.card(v(0.0, 0.28, 0.13), Vec3::X, v(0.0, 1.72, 0.0), tall(0), [0.8, 1.0]);
                worn(s, v(0.0, 1.88, 0.04), 0.44, 0.20, dark, 6);
                for (x, r, hue) in [(-0.34, 0.12, 0), (0.0, 0.17, 4), (0.32, 0.10, 3)] {
                    puddle(s, v(x, 0.0, 0.26), r * 1.6, hue, hue as u32);
                    blob(s, v(x, 0.01, 0.24), r, r * 1.2, hue);
                }
            }),
            ..default()
        },
        Piece {
            solid: draw(|s| {
                worn(s, v(-0.28, 1.14, 0.02), 0.18, 0.30, stone, 2);
                worn(s, v(0.28, 1.14, 0.02), 0.18, 0.26, stone, 3);
                for i in 0..7 {
                    let a = PI * i as f32 / 6.0;
                    worn(s, v(a.cos() * 0.44, 0.0, 0.10 + a.sin() * 0.42), 0.14, 0.17, if i % 2 == 0 { stone } else { dark }, 20 + i);
                }
                puddle(s, v(0.0, 0.05, 0.22), 0.34, 5, 8);
                blob(s, v(-0.10, 0.06, 0.28), 0.09, 0.11, 5);
            }),
            flow: pour(0.0, 0.20, v(0.0, 1.36, 0.10), v(0.0, 0.10, 0.30)),
            ..default()
        },
    ];
    p.lamp = draw(|s| {
        s.lathe_at(v(0.0, -0.24, 0.16), &[(0.0, 0.05, 0.5), (0.10, 0.19, 0.8), (0.19, 0.24, 1.05), (0.16, 0.18, 0.5)], 11, stone, 0.04, 3);
    });
    p.hues = HUES
        .iter()
        .enumerate()
        .map(|(hue, light)| {
            let heap = draw(|s| {
                blob(s, v(0.0, -0.08, 0.17), 0.14, 0.17, hue);
                blob(s, v(-0.14, -0.08, 0.22), 0.07, 0.09, hue);
                blob(s, v(0.13, -0.08, 0.20), 0.08, 0.11, (hue + 1) % 6);
                s.tube(&[v(0.05, -0.06, 0.36), v(0.06, -0.20, 0.40), v(0.05, -0.62, 0.34)], 0.032, 0.012, 5, small(8 + hue));
                blob(s, v(0.05, -0.72, 0.34), 0.038, 0.10, hue);
            });
            (heap, *light)
        })
        .collect();
    p.bulb = draw(|s| s.bulb(v(0.0, 0.14, 0.17), 0.026, 0.07, small(13)));
    p.litter = vec![
        draw(|s| {
            puddle(s, Vec3::ZERO, 0.30, 0, 1);
            blob(s, v(0.06, 0.01, 0.0), 0.11, 0.12, 0);
            blob(s, v(-0.20, 0.0, 0.14), 0.045, 0.05, 0);
        }),
        draw(|s| {
            puddle(s, Vec3::ZERO, 0.26, 2, 2);
            for (x, z, r, hue) in [(-0.10, 0.02, 0.10, 2), (0.12, -0.04, 0.08, 1), (0.04, 0.16, 0.055, 3)] {
                blob(s, v(x, 0.0, z), r, r * 1.2, hue);
            }
        }),
        draw(|s| {
            worn(s, v(-0.08, 0.0, 0.0), 0.19, 0.17, gloss, 91);
            worn(s, v(0.20, 0.0, 0.10), 0.11, 0.11, stone, 92);
            worn(s, v(0.04, 0.0, 0.24), 0.07, 0.07, dark, 93);
        }),
        draw(|s| {
            s.lathe_at(Vec3::ZERO, &[(0.0, 0.25, 0.6), (0.035, 0.23, 0.9), (0.075, 0.15, 1.0), (0.05, 0.07, 0.7), (0.06, 0.0, 0.8)], 10, husk, 0.18, 5);
            s.bulb(v(0.04, 0.045, 0.02), 0.035, 0.05, husk);
        }),
        draw(|s| {
            puddle(s, Vec3::ZERO, 0.28, 4, 3);
            blob(s, v(0.0, 0.01, 0.0), 0.13, 0.15, 4);
            blob(s, v(0.22, 0.0, 0.10), 0.05, 0.06, 4);
        }),
        draw(|s| {
            puddle(s, v(0.0, 0.0, 0.05), 0.24, 1, 4);
            blob(s, v(-0.06, 0.01, 0.05), 0.09, 0.10, 1);
            blob(s, v(0.13, 0.0, 0.0), 0.065, 0.075, 5);
        }),
    ];
}

fn carrot(s: &mut Shape, top: Vec3, long: f32, r: f32, root: Tile, leaf: Tile) {
    s.lathe_at(top - Vec3::Y * long, &[(0.0, 0.008, 0.8), (long * 0.5, r * 0.62, 0.95), (long * 0.88, r, 1.1), (long, r * 0.5, 1.2)], 7, root, 0.05, 3);
    for a in [-0.5f32, 0.0, 0.5] {
        s.tube(&[top - Vec3::Y * 0.01, top + v(a * 0.12, 0.13, 0.02), top + v(a * 0.30, 0.20, 0.03)], 0.014, 0.022, 4, leaf);
    }
}

/// A round way into the wall, too dark to see down, with something in it.
fn hole(s: &mut Shape, at: Vec3, r: f32, [rim, dark, eyes]: [Tile; 3], sees: bool) {
    let ring: Vec<Vec3> = (0..=14).map(|i| TAU * i as f32 / 14.0).map(|a| at + v(a.sin() * r, a.cos() * r * 0.94, 0.05)).collect();
    s.tube(&ring, 0.075, 0.075, 6, rim);
    s.quad([at + v(-r, -r * 0.94, 0.015), at + v(r, -r * 0.94, 0.015), at + v(r, r * 0.94, 0.015), at + v(-r, r * 0.94, 0.015)], dark, [0.1, 0.1, 0.9, 0.9], [0.5; 4]);
    if sees {
        let g = r * 0.62;
        s.quad([at + v(-g, -g * 0.7, 0.03), at + v(g, -g * 0.7, 0.03), at + v(g, g * 0.7, 0.03), at + v(-g, g * 0.7, 0.03)], eyes, [0.0, 0.15, 1.0, 0.85], [1.3; 4]);
    }
}

/// Two long ears out of a wall, one of them bent.
fn ears(s: &mut Shape, root: Vec3, size: f32, skin: Tile, inner: Tile) {
    for (side, bend) in [(-1.0f32, 0.10f32), (1.0, 0.62)] {
        let path = |z: f32| {
            [
                root + v(side * 0.13, 0.0, z) * size,
                root + v(side * 0.17, 0.50, 0.09 + z) * size,
                root + v(side * (0.20 + bend * 0.20), 0.98, 0.12 + z) * size,
                root + v(side * (0.22 + bend * 0.62), 1.42 - bend * 0.55, 0.16 + bend * 0.24 + z) * size,
            ]
        };
        s.tube(&path(0.0), 0.13 * size, 0.045 * size, 8, skin);
        s.tube(&path(0.075), 0.075 * size, 0.015 * size, 6, inner);
    }
}

/// It was never a warren. This is what the rabbit was the front of.
fn inside_it(p: &mut Plan) {
    let (meat, bone, fur, void) = (stuff(0), stuff(1), stuff(2), stuff(3));
    let (iris, wide, slit, deep) = (small(4), small(5), small(6), small(9));
    let tooth = |s: &mut Shape, at: Vec3, turn: Quat, long: f32, r: f32| {
        s.at(Transform::from_translation(at).with_rotation(turn), |s| {
            s.lathe(&[(0.0, r, 0.8), (long * 0.55, r * 0.66, 1.0), (long, 0.0, 1.25)], 6, bone, 0.04, 3);
        });
    };
    let ball = |s: &mut Shape, at: Vec3, r: f32, look: Tile| {
        let round: Vec<(f32, f32, f32)> = (0..=8).map(|i| PI * i as f32 / 8.0).map(|a| (r - r * a.cos(), r * a.sin(), 0.75 + 0.4 * a / PI)).collect();
        s.lathe_at(at - Vec3::Y * r, &round, 12, bone, 0.0, 0);
        let (g, z) = (r * 0.80, r * 1.02);
        s.quad([at + v(-g, -g, z), at + v(g, -g, z), at + v(g, g, z), at + v(-g, g, z)], look, [0.0, 0.0, 1.0, 1.0], [1.3; 4]);
        for (from, bow) in [(1.0f32, 1.18f32), (-1.0, 1.10)] {
            let lid: Vec<Vec3> = (0..=8).map(|i| PI * i as f32 / 8.0).map(|a| at + v(-a.cos() * r * 1.16, from * a.sin() * r * bow, r * 0.55)).collect();
            s.tube(&lid, r * 0.26, r * 0.26, 6, fur);
        }
    };
    let mouth = |s: &mut Shape, at: Vec3, wide: f32, high: f32, n: usize| {
        s.quad([at + v(-wide, -high, 0.02), at + v(wide, -high, 0.02), at + v(wide, high, 0.02), at + v(-wide, high, 0.02)], deep, [0.1, 0.1, 0.9, 0.9], [1.1; 4]);
        let rim: Vec<Vec3> = (0..=16).map(|i| TAU * i as f32 / 16.0).map(|a| at + v(a.sin() * wide, a.cos() * high, 0.08)).collect();
        s.tube(&rim, 0.10, 0.10, 6, meat);
        for i in 0..n {
            let a = TAU * i as f32 / n as f32;
            let from = at + v(a.sin() * wide * 0.92, a.cos() * high * 0.92, 0.12);
            tooth(s, from, Quat::from_rotation_z(PI - a), 0.16 + 0.10 * roll(i as u32, 3), 0.045);
        }
    };
    let rib = |s: &mut Shape, lean: f32| {
        for (x, far) in [(-0.26f32, 0.30f32), (0.0, 0.42), (0.26, 0.32)] {
            s.tube(&[v(x, 0.0, 0.05), v(x + lean, 0.55, far), v(x + lean * 1.5, 1.20, far + 0.08), v(x + lean, 1.76, far * 0.8), v(x, 2.10, 0.04)], 0.085, 0.060, 7, if x == 0.0 { pillar(0) } else { pillar(1) });
        }
    };
    p.pillars = vec![draw(|s| rib(s, 0.05)), draw(|s| rib(s, -0.07))];
    p.features = vec![
        solid(|s| ball(s, v(0.0, 1.02, 0.06), 0.40, iris)),
        solid(|s| mouth(s, v(0.0, 0.94, 0.04), 0.40, 0.56, 14)),
        solid(|s| {
            for (x, y, r, look) in [(-0.26, 1.42, 0.16, wide), (0.20, 1.24, 0.21, slit), (-0.12, 0.90, 0.14, slit), (0.30, 0.72, 0.12, iris), (-0.28, 0.48, 0.19, iris), (0.10, 0.36, 0.11, wide)] {
                ball(s, v(x, y, 0.06), r, look);
            }
        }),
        solid(|s| {
            ears(s, v(0.0, 0.20, 0.12), 1.05, fur, meat);
            ball(s, v(0.0, 0.34, 0.16), 0.15, slit);
        }),
        Piece { solid: hanging(tall(0), 0.0, 1.98, 1.0, 1.6), ..default() },
        solid(|s| {
            let at = v(0.0, 1.0, 0.03);
            s.quad([at + v(-0.44, -0.66, 0.0), at + v(0.44, -0.66, 0.0), at + v(0.44, 0.66, 0.0), at + v(-0.44, 0.66, 0.0)], void, [0.0, 0.0, 1.0, 1.0], [1.3; 4]);
            for side in [-1.0f32, 1.0] {
                s.tube(&[v(side * 0.10, 1.76, 0.08), v(side * 0.46, 1.38, 0.13), v(side * 0.40, 0.90, 0.10), v(side * 0.48, 0.52, 0.13), v(side * 0.08, 0.26, 0.08)], 0.10, 0.07, 6, fur);
            }
        }),
        solid(|s| {
            for (i, (x, y)) in [(-0.22f32, 1.22f32), (0.22, 1.04), (0.0, 0.50)].into_iter().enumerate() {
                mouth(s, v(x, y, 0.04), 0.17, 0.12, 8);
                tooth(s, v(x, y - 0.10, 0.14), Quat::from_rotation_z(PI), 0.20 + 0.05 * i as f32, 0.04);
            }
        }),
    ];
    p.lamp = draw(|s| {
        s.tube(&[v(0.0, 0.52, 0.0), v(0.06, 0.66, 0.16), v(-0.02, 0.50, 0.32), v(0.0, 0.18, 0.32)], 0.070, 0.026, 6, meat);
        s.lathe_at(v(0.0, 0.10, 0.32), &[(0.0, 0.14, 0.8), (0.07, 0.10, 1.0), (0.12, 0.02, 1.1)], 9, fur, 0.05, 2);
    });
    p.bulb = draw(|s| s.lathe_at(v(0.0, -0.18, 0.32), &[(0.0, 0.0, 1.0), (0.05, 0.10, 1.0), (0.15, 0.145, 1.0), (0.25, 0.10, 1.0), (0.30, 0.0, 1.0)], 10, bone, 0.0, 0));
    p.litter = vec![
        draw(|s| {
            for (x, z, a) in [(-0.14f32, 0.02f32, 0.5f32), (0.10, 0.10, -0.6), (0.02, -0.12, 0.1), (0.20, -0.08, -0.2)] {
                tooth(s, v(x, 0.0, z), Quat::from_rotation_z(a), 0.20 + 0.10 * a.abs(), 0.055);
            }
        }),
        draw(|s| ball(s, v(0.0, 0.10, 0.0), 0.12, slit)),
        draw(|s| sprig(s, Vec3::ZERO, 0.6, small(0), 0.5)),
        draw(|s| ears(s, v(0.0, 0.0, 0.0), 0.36, fur, meat)),
        draw(|s| sprig(s, Vec3::ZERO, 0.5, small(3), 0.4)),
        heap(meat, 29),
    ];
}

/// A warren somebody has made nice: roots, a larder, and pictures of the family. Gone `wrong` it is
/// the same rooms, and more of it is looking.
fn warren(p: &mut Plan, wrong: bool) {
    let (earth, bark, orange, plank) = (stuff(0), stuff(1), stuff(2), stuff(3));
    let (leaf, dark, eyes) = (small(8), small(9), small(10));
    let root = |s: &mut Shape, seed: u32| {
        for i in 0..5 {
            let a = -0.30 + 0.15 * i as f32;
            let far = if wrong { 0.34 + 0.22 * roll(seed, i) } else { 0.16 + 0.24 * roll(seed, i) };
            let bow = 0.12 * (roll(seed, i + 9) - 0.5);
            s.tube(
                &[v(a * 1.5, 2.06, 0.04), v(a + bow, 1.50, 0.10), v(a * 0.5 - bow, 0.95, 0.15), v(a + bow, 0.42, 0.12 + far * 0.4), v(a * 1.7, 0.02, far + 0.08)],
                0.085,
                0.045,
                6,
                if i % 2 == 0 { pillar(0) } else { pillar(1) },
            );
        }
    };
    let framed = |s: &mut Shape, x: f32, y: f32, tilt: f32, picture: Tile| {
        s.at(go(x, y, 0.07).with_rotation(Quat::from_rotation_z(tilt)), |s| {
            s.quad([v(-0.17, 0.0, 0.03), v(0.17, 0.0, 0.03), v(0.17, 0.40, 0.03), v(-0.17, 0.40, 0.03)], picture, [0.06, 0.0, 0.94, 1.0], [1.0; 4]);
            for (at, size) in [(v(0.0, -0.045, 0.02), v(0.43, 0.05, 0.06)), (v(0.0, 0.40, 0.02), v(0.43, 0.05, 0.06)), (v(-0.19, 0.0, 0.02), v(0.05, 0.40, 0.06)), (v(0.19, 0.0, 0.02), v(0.05, 0.40, 0.06))] {
                s.cuboid(at, size, plank, [0.8, 1.15]);
            }
        });
    };
    p.pillars = vec![draw(|s| root(s, 7)), draw(|s| root(s, 31))];
    p.features = vec![
        solid(|s| {
            hole(s, v(0.0, 0.62, 0.05), 0.42, [bark, dark, eyes], true);
            s.lathe_at(v(0.0, 0.0, 0.30), &[(0.0, 0.42, 0.7), (0.08, 0.30, 0.95), (0.13, 0.0, 1.05)], 10, earth, 0.16, 4);
        }),
        solid(|s| {
            s.tube(&[v(-0.48, 1.62, 0.16), v(0.0, 1.50, 0.22), v(0.48, 1.62, 0.16)], 0.022, 0.022, 5, bark);
            for (i, x) in [-0.36f32, -0.18, 0.0, 0.18, 0.36].into_iter().enumerate() {
                carrot(s, v(x, 1.44 - 0.08 * (1.0 - (x * 2.2).powi(2)), 0.22), 0.34 + 0.10 * roll(i as u32, 4), 0.062, orange, leaf);
            }
            s.lathe_at(v(0.05, 0.0, 0.26), &[(0.0, 0.20, 0.6), (0.24, 0.25, 0.95), (0.28, 0.25, 1.1), (0.26, 0.20, 0.5)], 10, plank, 0.02, 5);
            for (i, (x, z)) in [(-0.08, 0.22), (0.06, 0.32), (0.16, 0.22), (0.02, 0.20)].into_iter().enumerate() {
                carrot(s, v(x, 0.40 + 0.04 * (i % 2) as f32, z), 0.20, 0.055, orange, leaf);
            }
        }),
        solid(|s| {
            framed(s, -0.24, 1.02, 0.05, small(4));
            framed(s, 0.24, 1.16, -0.07, small(5));
            framed(s, 0.02, 0.50, 0.03, small(6));
        }),
        solid(|s| {
            for (x, y, r, sees) in [(-0.24, 1.36, 0.19, true), (0.26, 1.02, 0.23, wrong), (-0.16, 0.56, 0.26, true), (0.32, 0.36, 0.14, true)] {
                hole(s, v(x, y, 0.05), r, [bark, dark, eyes], sees);
            }
        }),
        Piece { solid: hanging(tall(0), 0.0, 1.98, 1.0, 1.5), ..default() },
        solid(|s| {
            for (y, wide) in [(0.62, 0.84), (1.16, 0.70)] {
                s.cuboid(v(0.0, y, 0.15), v(wide, 0.05, 0.26), plank, [0.6, 1.1]);
                for side in [-1.0f32, 1.0] {
                    s.tube(&[v(side * wide * 0.36, y, 0.05), v(side * wide * 0.36, y - 0.16, 0.05), v(side * wide * 0.36, y, 0.24)], 0.018, 0.018, 4, bark);
                }
            }
            for (i, (x, y)) in [(-0.28, 0.67), (0.02, 0.67), (0.27, 0.67), (-0.16, 1.21), (0.16, 1.21)].into_iter().enumerate() {
                let (r, high) = (0.075 + 0.03 * roll(i as u32, 6), 0.16 + 0.08 * roll(i as u32, 7));
                s.lathe_at(v(x, y, 0.16), &[(0.0, r * 0.8, 0.6), (high * 0.5, r, 0.95), (high * 0.9, r * 0.7, 1.05), (high, r * 0.75, 1.1), (high, 0.0, 1.2)], 9, if i % 2 == 0 { orange } else { earth }, 0.02, i as u32);
            }
        }),
    ];
    p.lamp = draw(|s| {
        s.tube(&[v(0.0, 0.34, 0.0), v(0.02, 0.46, 0.18), v(0.0, 0.38, 0.32)], 0.050, 0.028, 6, bark);
        s.tube(&[v(0.0, 0.38, 0.31), v(0.0, 0.22, 0.31)], 0.012, 0.012, 4, bark);
        for (at, size) in [(v(0.0, 0.18, 0.31), v(0.24, 0.04, 0.24)), (v(0.0, -0.18, 0.31), v(0.24, 0.05, 0.24))] {
            s.cuboid(at, size, plank, [0.8, 1.1]);
        }
        for (x, z) in [(-0.10, 0.21), (0.10, 0.21), (-0.10, 0.41), (0.10, 0.41)] {
            s.tube(&[v(x, -0.14, z), v(x, 0.19, z)], 0.014, 0.014, 4, plank);
        }
    });
    p.fires = vec![(v(0.0, -0.10, 0.31), 0.6)];
    p.litter = vec![
        draw(|s| {
            for (x, z, turn) in [(-0.10f32, 0.0f32, 0.4f32), (0.14, 0.10, -0.9), (0.02, -0.12, 2.2)] {
                s.at(go(x, 0.055, z).with_rotation(Quat::from_rotation_y(turn) * Quat::from_rotation_x(-PI * 0.5)), |s| carrot(s, Vec3::ZERO, 0.24, 0.055, orange, leaf));
            }
        }),
        draw(|s| sprig(s, Vec3::ZERO, 0.6, small(0), 0.5)),
        draw(|s| sprig(s, Vec3::ZERO, 0.55, small(1), 0.4)),
        draw(|s| s.lathe_at(Vec3::ZERO, &[(0.0, 0.40, 0.7), (0.12, 0.24, 0.95), (0.19, 0.0, 1.1)], 9, earth, 0.22, 7)),
        draw(|s| sprig(s, Vec3::ZERO, 0.5, small(3), 0.3)),
        heap(earth, 23),
    ];
    if wrong {
        p.features.push(solid(|s| ears(s, v(0.0, 0.10, 0.10), 1.0, small(4), stuff(2))));
    }
}

pub(crate) fn plan(look: &str) -> Plan {
    let some = |high: f32, n: usize| (0..n).map(|i| wall(look, high, 1000 + i as u32 * 37)).collect();
    let mut p = Plan { tall: some(TALL, VARIANTS), low: some(LOW, VARIANTS), room: some(ROOM, VARIANTS), ..default() };
    match look {
        "overgrown_ruin" => ruin(&mut p),
        "drowned_temple" => temple(&mut p),
        "swamp" => swamp(&mut p),
        "buried_tomb" => tomb(&mut p),
        "hollow_tree" => tree(&mut p),
        "ice_cave" => ice(&mut p),
        "lava_cave" => lava(&mut p),
        "machine_works" => machine(&mut p),
        "bone_hive" => hive(&mut p),
        "velvet_hall" => velvet(&mut p),
        "still_point" => still_point(&mut p),
        "gathering" => gathering_place(&mut p),
        "rabbit_run" => warren(&mut p, false),
        "long_burrow" => warren(&mut p, true),
        "inside_it" => inside_it(&mut p),
        _ => oubliette(&mut p),
    }
    p
}

/// What stands `along` a wall: a pillar either side of every lamp, and one feature between two
/// pillars. Lamps hang where `along` divides by five. `seed` is the whole wall's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stand {
    Pillar(usize),
    Feature(usize),
}

pub(crate) fn stands(along: i32, seed: u32, pillars: usize, features: usize) -> Option<Stand> {
    let bay = along.div_euclid(5);
    let pick = |n: usize, k: u32| (roll(seed, k) * n as f32) as usize % n.max(1);
    match along.rem_euclid(5) {
        1 | 4 if pillars > 0 => Some(Stand::Pillar(pick(pillars, 11 + along as u32))),
        // One of the two cells between, so that neighbors never crowd each other.
        at @ (2 | 3) if features > 0 => {
            let which = 2 + i32::from(roll(seed, 900 + bay as u32) > 0.5);
            (at == which).then(|| Stand::Feature((pick(features, 13) + bay.rem_euclid(features as i32) as usize) % features))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_look_is_built_and_furnished() {
        for l in meld_proto::looks::LOOKS {
            let p = plan(l.key);
            for walls in [&p.tall, &p.low, &p.room] {
                assert!(walls.len() == VARIANTS && walls.iter().all(|s| !s.is_empty()), "{}", l.key);
            }
            assert!(!p.pillars.is_empty() && p.features.len() >= 4 && p.litter.len() >= 4, "{}", l.key);
            assert!(!p.lamp.is_empty(), "{} is dark", l.key);
            assert!(p.fires.is_empty() != p.bulb.is_empty(), "{} has a flame or a bulb, and not both", l.key);
        }
    }

    #[test]
    fn a_biome_and_a_look_both_have_a_name_here() {
        assert_eq!(resolve("ashfall"), Some("lava_cave"));
        assert_eq!(resolve("drowned_temple"), Some("drowned_temple"));
        assert_eq!(resolve("nowhere"), None);
    }

    #[test]
    fn no_two_looks_have_walls_of_one_outline() {
        let all = meld_proto::looks::LOOKS;
        for (i, a) in all.iter().enumerate() {
            for b in &all[..i] {
                assert_ne!(outline(a.key).0, outline(b.key).0, "{} and {}", a.key, b.key);
            }
        }
    }

    #[test]
    fn a_wall_is_furnished_and_not_crowded() {
        let along: Vec<_> = (0..200).map(|i| stands(i, 77, 2, 5)).collect();
        assert!(along.iter().step_by(5).all(|s| s.is_none()), "that is where the lamps are");
        let features = along.iter().filter(|s| matches!(s, Some(Stand::Feature(_)))).count();
        assert_eq!(features, 40, "one to a bay");
    }
}

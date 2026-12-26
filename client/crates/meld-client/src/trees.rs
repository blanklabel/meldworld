//! The trees of Last City: a trunk with limbs under sprays of leaves, made of the tiles that
//! `scripts/make_tree_tiles.py` draws.

use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::delve_air::roll;
use crate::world_render::{city_ground_height, load_tiled};

const ACROSS: usize = 4;
const DOWN: usize = 8;
/// How much of the world one tile covers.
pub(crate) const TILE: f32 = 1.45;

/// In the order `make_tree_tiles.py` draws them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tile {
    Red,
    Gold,
    Green,
    Bark,
    RedMass,
    GoldMass,
    GreenMass,
    Birch,
    RedLitter,
    GoldLitter,
    Falling,
    Oak,
    OakMass,
    Spring,
    SpringMass,
    Amber,
    AmberMass,
    Olive,
    OliveMass,
    Needles,
    NeedleMass,
    Snowy,
    SnowMass,
    Willow,
    Moss,
    Dead,
    Cactus,
    Bloom,
    Rose,
    RoseMass,
    WillowLeaf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// Broad and red.
    Maple,
    /// Tall, narrow and gold, on two pale stems.
    Birch,
    /// Green, and no higher than a knee or two.
    Bush,
}

impl Kind {
    fn tiles(self) -> (Tile, Tile, Tile) {
        match self {
            Kind::Maple => (Tile::Red, Tile::RedMass, Tile::Bark),
            Kind::Birch => (Tile::Gold, Tile::GoldMass, Tile::Birch),
            Kind::Bush => (Tile::Green, Tile::GreenMass, Tile::Bark),
        }
    }

    fn litter(self) -> Option<Tile> {
        match self {
            Kind::Maple => Some(Tile::RedLitter),
            Kind::Birch => Some(Tile::GoldLitter),
            Kind::Bush => None,
        }
    }
}

/// Where each stands, which it is, and how tall.
const GROVE: &[(f32, f32, Kind, f32)] = &[
    (-7.8, 16.4, Kind::Maple, 4.6),
    (-5.8, 16.9, Kind::Bush, 1.0),
    (6.0, 16.9, Kind::Bush, 1.0),
    (7.9, 16.4, Kind::Maple, 4.4),
    (-5.5, -8.7, Kind::Birch, 5.4),
    (-5.9, -7.6, Kind::Bush, 0.8),
    (5.5, -8.7, Kind::Birch, 5.0),
    (5.1, -7.6, Kind::Bush, 0.8),
];

#[derive(Default)]
pub(crate) struct Shape {
    pub(crate) pos: Vec<[f32; 3]>,
    pub(crate) nor: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    col: Vec<[f32; 4]>,
    pub(crate) idx: Vec<u32>,
    pub(crate) plain: bool,
}

impl Shape {
    /// One whose wood is cut with as few faces as it can be.
    pub(crate) fn plain() -> Self {
        Self { plain: true, ..default() }
    }

    /// `p` goes round from the lower left. `part` is `[left, top, right, bottom]` of the tile.
    pub(crate) fn quad(&mut self, p: [Vec3; 4], n: [Vec3; 4], tile: Tile, part: [f32; 4], light: [f32; 4]) {
        let (c, r) = (tile as usize % ACROSS, tile as usize / ACROSS);
        let inside = |v: f32| v.clamp(0.002, 0.998);
        let u = |v: f32| (c as f32 + inside(v)) / ACROSS as f32;
        let v = |v: f32| (r as f32 + inside(v)) / DOWN as f32;
        let [x0, y0, x1, y1] = part;
        let base = self.pos.len() as u32;
        self.pos.extend(p.map(|p| p.to_array()));
        self.nor.extend(n.map(|n| n.normalize_or(Vec3::Y).to_array()));
        self.uv.extend([[u(x0), v(y1)], [u(x1), v(y1)], [u(x1), v(y0)], [u(x0), v(y0)]]);
        self.col.extend(light.map(|s| [s, s, s, 1.0]));
        self.idx.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
    }

    /// Round wood through these points, as thick as each says.
    pub(crate) fn limb(&mut self, way: &[(Vec3, f32)], sides: usize, tile: Tile, light: impl Fn(f32) -> f32) {
        let sides = if self.plain { sides.div_ceil(2).max(3) } else { sides };
        let ring = |i: usize| {
            let (at, r) = way[i];
            let along = (way[(i + 1).min(way.len() - 1)].0 - way[i.saturating_sub(1)].0).normalize_or(Vec3::Y);
            let over = along.any_orthonormal_vector();
            let out = along.cross(over);
            (0..=sides).map(move |k| {
                let a = k as f32 / sides as f32 * TAU;
                let n = over * a.cos() + out * a.sin();
                (at + n * r, n)
            })
        };
        let mut gone = 0.0;
        for i in 0..way.len() - 1 {
            let (a, b): (Vec<_>, Vec<_>) = (ring(i).collect(), ring(i + 1).collect());
            let long = (way[i].0.distance(way[i + 1].0) / TILE).min(1.0);
            let v = window(gone, long);
            gone += long;
            let wide = (way[i].1.max(way[i + 1].1) * TAU / sides as f32 / TILE).min(1.0);
            for k in 0..sides {
                let u = window(k as f32 * wide, wide);
                let p = [a[k], a[k + 1], b[k + 1], b[k]];
                self.quad(p.map(|p| p.0), p.map(|p| p.1), tile, [u, 1.0 - v - long, u + wide, 1.0 - v], p.map(|p| light(p.0.y)));
            }
        }
    }

    /// The dark middle of a clump, which stops the light coming through it.
    fn core(&mut self, c: &Clump, (round, high): (usize, usize), tile: Tile, light: impl Fn(Vec3) -> f32) {
        let at = |i: usize, j: usize| {
            let (a, b) = (i as f32 / round as f32 * TAU, (j as f32 / high as f32 - 0.5) * TAU * 0.5);
            Vec3::new(a.sin() * b.cos(), b.sin(), a.cos() * b.cos())
        };
        let wide = (c.r * TAU / round as f32 / TILE).min(1.0);
        let tall = (c.size().y * 0.5 * TAU / high as f32 / TILE).min(1.0);
        for i in 0..round {
            for j in 0..high {
                let n = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
                let p = n.map(|n| c.at + n * c.size() * 0.80);
                let (u, v) = (window(i as f32 * wide, wide), window(j as f32 * tall, tall));
                self.quad(p, n, tile, [u, 1.0 - v - tall, u + wide, 1.0 - v], p.map(|p| light(p) * 0.8));
            }
        }
    }

    pub(crate) fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nor)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}

/// Where a piece `long` of a tile starts, `gone` along it, so that it stays in the tile.
pub(crate) fn window(gone: f32, long: f32) -> f32 {
    let from = gone.fract();
    if from + long > 1.0 { (1.0 - long).max(0.0) * from } else { from }
}

/// One rounded mass of leaves.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Clump {
    pub(crate) at: Vec3,
    pub(crate) r: f32,
    /// How high it is for its width.
    pub(crate) tall: f32,
}

impl Clump {
    fn size(&self) -> Vec3 {
        Vec3::new(self.r, self.r * self.tall, self.r)
    }

    /// How far out from the middle, 1 being its edge.
    fn depth(&self, p: Vec3) -> f32 {
        ((p - self.at) / self.size()).length()
    }
}

/// The leaves are in two halves, which do not move together.
const HALVES: usize = 2;

struct Grown {
    wood: Shape,
    leaves: [Shape; HALVES],
    clumps: Vec<Clump>,
}

fn grow(kind: Kind, h: f32, seed: u32) -> Grown {
    let v = Vec3::new;
    let r = |i: u32| roll(seed, i);
    let round = |a: f32, far: f32, y: f32| v(a.sin() * far, y, a.cos() * far);
    let turn = r(0) * TAU;
    let (leaf, mass, bark) = kind.tiles();
    let mut wood = Shape::default();
    let mut clumps: Vec<Clump> = Vec::new();
    // Dark at the foot, and again under the leaves.
    let light = |y: f32| (0.55 + 0.5 * (y / (h * 0.2))).min(1.0) * (1.25 - y / h).clamp(0.4, 1.0);
    let roots = |wood: &mut Shape, at: Vec3, thick: f32, n: u32| {
        for i in 0..n {
            let a = turn + (i as f32 + r(20 + i) * 0.6) / n as f32 * TAU;
            let out = 2.6 + 1.6 * r(30 + i);
            let way = [
                (at + v(0.0, thick * 2.4, 0.0), thick * 0.75),
                (at + round(a, thick * 1.2, thick * 0.7), thick * 0.55),
                (at + round(a + 0.2, thick * out, -0.08), thick * 0.22),
            ];
            wood.limb(&way, 5, bark, light);
        }
    };
    match kind {
        Kind::Maple => {
            let thick = h * 0.052;
            roots(&mut wood, Vec3::ZERO, thick, 5);
            let lean = round(turn, h * 0.05, 0.0);
            let fork = lean + v(0.0, h * 0.40, 0.0);
            let trunk = [
                (v(0.0, -0.3, 0.0), thick * 1.5),
                (v(0.0, h * 0.06, 0.0), thick * 1.15),
                (lean * 1.4 + v(0.0, h * 0.20, 0.0), thick * 0.95),
                (fork, thick * 0.9),
            ];
            wood.limb(&trunk, 8, bark, light);
            for (n, y, far, size, twist) in [(5, 0.58, 0.25, 0.185, 0.0), (4, 0.76, 0.145, 0.175, 0.6), (1, 0.89, 0.02, 0.15, 0.0)] {
                for i in 0..n {
                    let k = clumps.len() as u32;
                    let a = turn + twist + (i as f32 + 0.35 * (r(40 + k) - 0.5)) / n as f32 * TAU;
                    let at = lean + round(a, h * far * (0.9 + 0.25 * r(50 + k)), h * (y + 0.05 * (r(60 + k) - 0.5)));
                    clumps.push(Clump { at, r: h * size * (0.9 + 0.2 * r(70 + k)), tall: 0.8 });
                    let mid = fork.lerp(at, 0.55) - v(0.0, h * 0.035, 0.0);
                    wood.limb(&[(fork - v(0.0, 0.1, 0.0), thick * 0.6), (mid, thick * 0.42), (at, thick * 0.2)], 5, bark, light);
                }
            }
        }
        Kind::Birch => {
            let thick = h * 0.024;
            for stem in 0..2 {
                let a = turn + stem as f32 * 2.6;
                let (foot, high) = (round(a, h * 0.035, 0.0), h * if stem == 0 { 0.94 } else { 0.76 });
                roots(&mut wood, foot, thick, 3);
                let at = |t: f32| foot + round(a, h * 0.13 * t * t, high * t) + round(a + 1.6, h * 0.02 * (t * 7.0).sin(), 0.0);
                let way: Vec<_> = (0..=7).map(|i| {
                    let t = i as f32 / 7.0;
                    (if i == 0 { foot - v(0.0, 0.3, 0.0) } else { at(t) }, thick * (1.25 - t))
                }).collect();
                wood.limb(&way, 6, bark, |y| light(y).max(0.6));
                let n = if stem == 0 { 6 } else { 4 };
                for i in 0..n {
                    let k = stem * 10 + i;
                    let t = 0.42 + 0.56 * i as f32 / (n - 1) as f32;
                    let side = round(turn + k as f32 * 2.4, h * 0.10 * (1.1 - t * 0.7), 0.0);
                    let full = 0.115 * (1.0 - ((t - 0.62) * 1.3).powi(2));
                    let c = Clump { at: at(t) + side, r: h * full * (0.92 + 0.2 * r(70 + k)), tall: 0.8 };
                    wood.limb(&[(at(t - 0.12), thick * 0.45), (c.at, thick * 0.2)], 4, bark, light);
                    clumps.push(c);
                }
            }
        }
        Kind::Bush => {
            for i in 0..4 {
                let a = turn + i as f32 / 3.0 * TAU;
                let far = if i == 3 { 0.0 } else { h * 0.42 };
                let size = h * (0.42 + 0.12 * r(70 + i));
                clumps.push(Clump { at: round(a, far, size * if i == 3 { 0.85 } else { 0.6 }), r: size, tall: 0.8 });
            }
        }
    }

    let mut leaves: [Shape; HALVES] = default();
    dress(&mut leaves, &clumps, (leaf, mass), seed, TOWN_LEAVES);
    Grown { wood, leaves, clumps }
}

/// How finely leaves are made.
#[derive(Clone, Copy)]
pub(crate) struct Fine {
    /// Faces round a clump's dark middle, and up it.
    pub(crate) core: (usize, usize),
    /// Sprays on a clump, and how many more for each unit of its radius squared.
    pub(crate) least: f32,
    pub(crate) more: f32,
    /// How big a spray is, for when there are fewer of them.
    pub(crate) size: f32,
}

const TOWN_LEAVES: Fine = Fine { core: (9, 6), least: 16.0, more: 14.0, size: 1.0 };

/// Put leaves on every clump, sharing the clumps out between the shapes.
pub(crate) fn dress<const N: usize>(into: &mut [Shape; N], clumps: &[Clump], (leaf, mass): (Tile, Tile), seed: u32, fine: Fine) {
    let r = |i: u32| roll(seed, i);
    let round = |a: f32, far: f32, y: f32| Vec3::new(a.sin() * far, y, a.cos() * far);
    let middle = clumps.iter().map(|c| c.at).sum::<Vec3>() / clumps.len() as f32;
    let (low, top) = clumps.iter().fold((f32::MAX, 0.0_f32), |(l, t), c| (l.min(c.at.y - c.r), t.max(c.at.y + c.r)));
    let glow = |p: Vec3| 0.42 + 0.72 * ((p.y - low) / (top - low)).clamp(0.0, 1.0);
    for (i, c) in clumps.iter().enumerate() {
        let shape = &mut into[i % N];
        shape.core(c, fine.core, mass, glow);
        let n = (fine.least + fine.more * c.r * c.r).round() as u32;
        for k in 0..n {
            let q = i as u32 * 97 + k * 5 + 200;
            let y = 1.0 - 2.0 * (k as f32 + 0.5) / n as f32;
            let out = round(k as f32 * 2.399_963 + r(q) * 0.5, (1.0 - y * y).sqrt(), y);
            let at = c.at + out * c.size() * 0.80;
            if clumps.iter().enumerate().any(|(j, o)| j != i && o.depth(at) < 0.72) {
                continue;
            }
            // Every other spray stands across the edge, or the outline would be smooth.
            let face = if k % 2 == 0 {
                out + round(r(q + 1) * TAU, 0.45, 0.25)
            } else {
                round(out.x.atan2(out.z) + 1.35 + r(q + 1) * 0.5, 1.0, 0.25)
            }
            .normalize_or(Vec3::Z);
            let up = (Vec3::Y - face * face.y).try_normalize().unwrap_or(Vec3::NEG_Z);
            let tilt = Quat::from_axis_angle(face, (r(q + 2) - 0.5) * 0.7);
            let half = fine.size * TILE * 0.5 * (0.80 + 0.25 * r(q + 3)) * (c.r / 0.75).clamp(0.6, 1.0);
            let (up, right) = (tilt * up * half, tilt * up.cross(face) * half);
            let p = [at - right - up, at + right - up, at + right + up, at - right + up];
            let n = p.map(|p| (p - c.at).normalize_or(out) + (p - middle).normalize_or(out) * 0.8 + Vec3::Y * 0.6);
            let part = if r(q + 4) < 0.5 { [0.0, 0.0, 1.0, 1.0] } else { [1.0, 0.0, 0.0, 1.0] };
            shape.quad(p, n, leaf, part, p.map(glow));
        }
    }
}

/// Fallen leaves round the foot of a tree, over whatever ground is there.
fn fallen(x: f32, z: f32, tile: Tile, wide: f32, seed: u32) -> Shape {
    let mut s = Shape::default();
    for i in 0..9 {
        let a = i as f32 * 2.4 + roll(seed, i) * 0.8;
        let far = wide * (i as f32 / 9.0).sqrt();
        let (cx, cz) = (x + a.sin() * far, z + a.cos() * far);
        let turn = Vec2::from_angle(roll(seed, i + 20) * TAU) * TILE * 0.5;
        let lift = 0.05 + 0.004 * i as f32;
        let p = [turn, turn.perp(), -turn, -turn.perp()].map(|c| {
            let (px, pz) = (cx + c.x, cz - c.y);
            Vec3::new(px, city_ground_height(px, pz) + lift, pz)
        });
        s.quad(p, [Vec3::Y; 4], tile, [0.0, 0.0, 1.0, 1.0], [0.85; 4]);
    }
    s
}

/// A tree's leaves, and how much of them shows.
#[derive(Component)]
pub(crate) struct Canopy {
    clumps: Vec<Clump>,
    phase: f32,
    whole: f32,
    /// Only one half says how solid the material they share is.
    leads: bool,
}

#[derive(Component)]
pub(crate) struct Falling {
    from: Vec3,
    reach: f32,
    seed: u32,
}

/// How much of their own colour leaves keep where no light reaches.
const SHADE: f32 = 0.1;
const DROPS: u32 = 5;
const DROP_LIFE: f32 = 9.0;
/// How solid the leaves are drawn when somebody is behind them.
const THIN: f32 = 0.52;

struct Planted {
    at: Vec3,
    kind: Kind,
    leaves: [Handle<Mesh>; HALVES],
    look: Handle<StandardMaterial>,
    clumps: Vec<Clump>,
}

pub(crate) struct Grove {
    wood: Handle<Mesh>,
    bark: Handle<StandardMaterial>,
    drops: [Handle<Mesh>; 2],
    trees: Vec<Planted>,
}

pub(crate) fn raise(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut grove: Local<Option<Grove>>,
) {
    let grove = grove.get_or_insert_with(|| {
        let picture = load_tiled(&assets, "fx/tree_tiles.png");
        let look = StandardMaterial {
            base_color_texture: Some(picture.clone()),
            emissive: LinearRgba::rgb(SHADE, SHADE, SHADE),
            emissive_texture: Some(picture),
            alpha_mode: AlphaMode::Mask(0.5),
            cull_mode: None,
            perceptual_roughness: 1.0,
            reflectance: 0.1,
            ..default()
        };
        let mut wood = Shape::default();
        let mut trees = Vec::new();
        for (i, &(x, z, kind, h)) in GROVE.iter().enumerate() {
            let seed = 400 + i as u32 * 61;
            let at = Vec3::new(x, city_ground_height(x, z) + 0.03, z);
            let grown = grow(kind, h, seed);
            wood.join(grown.wood, at);
            if let Some(tile) = kind.litter() {
                wood.join(fallen(x, z, tile, h * 0.42, seed), Vec3::ZERO);
            }
            trees.push(Planted {
                at,
                kind,
                leaves: grown.leaves.map(|s| meshes.add(s.mesh())),
                look: mats.add(look.clone()),
                clumps: grown.clumps,
            });
        }
        let drops = [0.0, 0.5].map(|u| {
            let mut s = Shape::default();
            let (r, t) = (Vec3::X * 0.09, Vec3::Y * 0.09);
            let part = [u + 2.0 / 64.0, 2.0 / 64.0, u + 7.0 / 64.0, 7.0 / 64.0];
            s.quad([-r - t, r - t, r + t, t - r], [Vec3::Y; 4], Tile::Falling, part, [1.0; 4]);
            meshes.add(s.mesh())
        });
        Grove { wood: meshes.add(wood.mesh()), bark: mats.add(look), drops, trees }
    });
    commands.spawn((crate::CityScene, Mesh3d(grove.wood.clone()), MeshMaterial3d(grove.bark.clone()), Transform::default()));
    for (i, t) in grove.trees.iter().enumerate() {
        for (half, leaves) in t.leaves.iter().enumerate() {
            commands.spawn((
                crate::CityScene,
                Canopy { clumps: t.clumps.clone(), phase: i as f32 * 1.7 + half as f32 * 0.9, whole: 1.0, leads: half == 0 },
                Mesh3d(leaves.clone()),
                MeshMaterial3d(t.look.clone()),
                Transform::from_translation(t.at),
            ));
        }
        let Some(which) = [Kind::Maple, Kind::Birch].iter().position(|k| *k == t.kind) else { continue };
        let top = t.clumps.iter().map(|c| c.at.y).sum::<f32>() / t.clumps.len() as f32;
        let reach = t.clumps.iter().map(|c| c.at.xz().length()).fold(0.0, f32::max);
        for k in 0..DROPS {
            commands.spawn((
                crate::CityScene,
                Falling { from: t.at + Vec3::Y * top, reach, seed: i as u32 * DROPS + k },
                Mesh3d(grove.drops[which].clone()),
                MeshMaterial3d(grove.bark.clone()),
                Transform::from_scale(Vec3::ZERO),
                bevy::light::NotShadowCaster,
            ));
        }
    }
}

impl Shape {
    fn join(&mut self, other: Shape, at: Vec3) {
        let base = self.pos.len() as u32;
        self.pos.extend(other.pos.iter().map(|p| (Vec3::from(*p) + at).to_array()));
        self.nor.extend(other.nor);
        self.uv.extend(other.uv);
        self.col.extend(other.col);
        self.idx.extend(other.idx.iter().map(|i| base + i));
    }
}

/// Whether leaves at `root` are between somebody's `chest` and the camera at `eye`.
pub(crate) fn hides(clumps: &[Clump], root: Vec3, chest: Vec3, eye: Vec3) -> bool {
    clumps.iter().any(|c| {
        let mid = root + c.at;
        let way = eye - chest;
        let t = ((mid - chest).dot(way) / way.length_squared()).clamp(0.0, 1.0);
        t > 0.0 && (chest + way * t).distance(mid) < c.r + 0.5
    })
}

/// Stir the leaves, let some fall, and thin whatever is in front of the player.
#[allow(clippy::type_complexity)]
pub(crate) fn live(
    time: Res<Time>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    cam: Query<&Transform, (With<Camera3d>, Without<Canopy>, Without<Falling>)>,
    who: Query<&Transform, (With<crate::CityPlayer>, Without<Camera3d>, Without<Canopy>, Without<Falling>)>,
    mut canopies: Query<(&mut Canopy, &mut Transform, &MeshMaterial3d<StandardMaterial>), Without<Falling>>,
    mut drops: Query<(&Falling, &mut Transform)>,
) {
    let t = time.elapsed_secs();
    let sight = cam.single().ok().zip(who.iter().next()).map(|(c, p)| (p.translation + Vec3::Y * 1.1, c.translation));
    for (mut c, mut tf, mat) in &mut canopies {
        let gust = 0.6 + 0.4 * (t * 0.31 + tf.translation.x * 0.15).sin();
        let lean = Vec2::new((t * 0.9 + c.phase).sin(), (t * 0.7 + c.phase * 1.3).cos()) * 0.016 * gust;
        tf.rotation = Quat::from_rotation_z(lean.x) * Quat::from_rotation_x(lean.y);
        if !c.leads {
            continue;
        }
        let behind = sight.is_some_and(|(chest, eye)| hides(&c.clumps, tf.translation, chest, eye));
        let to = if behind { THIN } else { 1.0 };
        if c.whole != to {
            let step = time.delta_secs() * 2.2;
            c.whole += (to - c.whole).clamp(-step, step);
            if let Some(mut m) = mats.get_mut(&mat.0) {
                m.base_color.set_alpha(c.whole);
            }
        }
    }
    for (d, mut tf) in &mut drops {
        let u = t / DROP_LIFE + roll(d.seed, 1);
        let (turn, u) = (u.floor() as u32, u.fract());
        let a = roll(d.seed + turn * 131, 2) * TAU;
        let out = d.reach * (0.4 + 0.8 * roll(d.seed + turn * 131, 3));
        let swing = (u * 17.0 + a).sin() * 0.35;
        tf.translation = d.from + Vec3::new(a.sin() * out + swing + u * 0.8, -d.from.y * u + 0.08, a.cos() * out);
        tf.rotation = Quat::from_euler(EulerRot::YXZ, swing, (u * 23.0 + a).sin() * 0.9, u * 9.0 + a);
        tf.scale = Vec3::splat((u * 12.0).min((1.0 - u) * 12.0).clamp(0.0, 1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TILES: [Tile; 31] = [
        Tile::Red, Tile::Gold, Tile::Green, Tile::Bark, Tile::RedMass, Tile::GoldMass, Tile::GreenMass, Tile::Birch,
        Tile::RedLitter, Tile::GoldLitter, Tile::Falling, Tile::Oak, Tile::OakMass, Tile::Spring, Tile::SpringMass,
        Tile::Amber, Tile::AmberMass, Tile::Olive, Tile::OliveMass, Tile::Needles, Tile::NeedleMass, Tile::Snowy,
        Tile::SnowMass, Tile::Willow, Tile::Moss, Tile::Dead, Tile::Cactus, Tile::Bloom,
        Tile::Rose, Tile::RoseMass, Tile::WillowLeaf,
    ];

    fn grown() -> impl Iterator<Item = (Kind, f32, Grown)> {
        GROVE.iter().enumerate().map(|(i, &(_, _, kind, h))| (kind, h, grow(kind, h, 400 + i as u32 * 61)))
    }

    #[test]
    fn the_tiles_are_the_ones_the_script_draws() {
        let script = include_str!("../../../scripts/make_tree_tiles.py");
        let table = &script[script.find("TILES = [").expect("the table")..];
        let table = &table[..table.find("\n]").expect("its end")];
        let drawn: Vec<String> = table.split("(\"").skip(1).map(|s| s.split('"').next().unwrap().replace('_', "")).collect();
        let ours: Vec<String> = TILES.iter().map(|t| format!("{t:?}").to_lowercase()).collect();
        assert_eq!(drawn, ours);
        for (i, t) in TILES.iter().enumerate() {
            assert_eq!(*t as usize, i);
        }
        assert!(script.contains(&format!("N, ACROSS, DOWN = 64, {ACROSS}, {DOWN}")));
    }

    #[test]
    fn a_tree_is_as_tall_as_it_says_and_cheap_to_draw() {
        let mut faces = 0;
        for (kind, h, g) in grown() {
            let shapes = [&g.wood, &g.leaves[0], &g.leaves[1]];
            let top = shapes.iter().flat_map(|s| &s.pos).map(|p| p[1]).fold(0.0, f32::max);
            assert!((0.8 * h..1.35 * h).contains(&top), "{kind:?} of {h} is {top}");
            faces += shapes.iter().map(|s| s.idx.len() / 3).sum::<usize>();
            assert!(shapes.iter().flat_map(|s| s.pos.iter().chain(&s.nor)).flatten().all(|v| v.is_finite()));
        }
        assert!(faces < 40_000, "{faces} triangles");
    }

    #[test]
    fn nobody_arrives_behind_a_tree() {
        let up = crate::city::TOWN_PITCH.to_radians();
        for d in crate::city::CITY_DISTRICTS {
            let chest = Vec3::new(d.x, 1.1, d.z + d.radius * 0.5);
            for (&(x, z, kind, _), (_, _, g)) in GROVE.iter().zip(grown()) {
                let eye = chest + Vec3::new(0.0, up.sin(), up.cos()) * 31.0;
                assert!(!hides(&g.clumps, Vec3::new(x, 0.0, z), chest, eye), "{} is behind the {kind:?} at {x}", d.label);
            }
        }
    }

    #[test]
    fn leaves_thin_for_whoever_is_behind_them_and_nobody_else() {
        let up = crate::city::TOWN_PITCH.to_radians();
        let to_camera = Vec3::new(0.0, up.sin(), up.cos()) * 31.0;
        for (&(x, z, kind, _), (_, _, g)) in GROVE.iter().zip(grown()) {
            if kind == Kind::Bush {
                continue;
            }
            let root = Vec3::new(x, 0.0, z);
            let mid = g.clumps[0].at;
            let back = Vec3::new(x + mid.x, 1.1, z + mid.z - (mid.y - 1.1) / up.tan());
            assert!(hides(&g.clumps, root, back, back + to_camera));
            let front = Vec3::new(x, 1.1, z + 3.5);
            assert!(!hides(&g.clumps, root, front, front + to_camera));
        }
    }
}

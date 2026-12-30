//! The buildings and streets of Last City: one mesh, made of the tiles that
//! `scripts/make_town_tiles.py` draws at the grain of the sprites.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::delve_air::{self, roll, Mote};
use crate::delve_walls::{flicker, WallKit, FLAME_FPS, FLAME_FRAMES};
use crate::hd2d;
use crate::world_render::{city_ground_height, load_tiled, WorldAssets};

const ACROSS: u32 = 16;
const DOWN: u32 = 5;

/// In the order `make_town_tiles.py` draws them.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tile {
    Stone,
    StoneMoss,
    StoneBig,
    Pale,
    Coping,
    Cobble,
    CobbleMoss,
    Flags,
    Sand,
    Bed,
    Void,
    WallPlain,
    WallWorn,
    WallPost,
    WallBrace,
    WallBraceBack,
    Clad,
    Planks,
    Timber,
    Window,
    WindowDim,
    WindowDark,
    WindowStone,
    WindowShop,
    RoundWindow,
    Slate,
    SlateMoss,
    Clay,
    Verdigris,
    Brick,
    Brass,
    Iron,
    AwningRed,
    AwningTeal,
    Grille,
    Crate,
    Flasks,
    Names,
    Ivy,
    Lantern,
    Straw,
    Target,
    Wound,
    Pool,
    Ember,
    Stair,
    Furnace,
    Laurel,
    Door,
    BannerRed,
    BannerTeal,
    Vault,
    Notices,
    Crystal,
    CrystalDoor,
    Bloom,
}

use Tile::*;

const ALL: usize = Bloom as usize + 1;

impl Tile {
    const fn size(self) -> (u32, u32) {
        match self {
            Furnace | Laurel => (2, 1),
            Door | BannerRed | BannerTeal | CrystalDoor => (1, 2),
            Vault | Notices => (2, 2),
            _ => (1, 1),
        }
    }
}

/// Where each tile is in the picture: the first free spot, in reading order.
fn spots(sizes: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let mut taken = vec![false; (ACROSS * DOWN) as usize];
    let mut out = Vec::new();
    for &(w, h) in sizes {
        let free = |c: u32, r: u32, taken: &[bool]| {
            c + w <= ACROSS && r + h <= DOWN && (0..w * h).all(|i| !taken[((r + i / w) * ACROSS + c + i % w) as usize])
        };
        let (c, r) = (0..ACROSS * DOWN)
            .map(|i| (i % ACROSS, i / ACROSS))
            .find(|&(c, r)| free(c, r, &taken))
            .expect("the picture has room for every tile");
        for i in 0..w * h {
            taken[((r + i / w) * ACROSS + c + i % w) as usize] = true;
        }
        out.push((c, r));
    }
    out
}

/// Ground a body cannot stand on: `[least x, most x, least z, most z]`.
pub(crate) type Block = [f32; 4];

#[derive(Clone, Copy, Debug)]
pub(crate) struct Glow {
    pub(crate) at: Vec3,
    pub(crate) color: Color,
    pub(crate) power: f32,
    pub(crate) range: f32,
}

const AMBER: Color = Color::srgb(1.0, 0.68, 0.34);
const FORGE: Color = Color::srgb(1.0, 0.42, 0.14);
const TEAL: Color = Color::srgb(0.30, 0.90, 0.92);
const SPORE: Color = Color::srgb(0.52, 1.0, 0.36);

/// Everything the town is, before any of it is spawned.
#[derive(Default)]
pub(crate) struct Town {
    pos: Vec<[f32; 3]>,
    nor: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
    spots: Vec<(u32, u32)>,
    here: Transform,
    pub(crate) blocks: Vec<Block>,
    pub(crate) glows: Vec<Glow>,
    pub(crate) fires: Vec<Vec3>,
    pub(crate) smokes: Vec<Vec3>,
}

const RIGHT: Vec3 = Vec3::X;
const UP: Vec3 = Vec3::Y;
/// How far below its own foot a building's walls go on, for ground that falls away.
const SKIRT: f32 = 3.0;

/// How dark a wall is `y` above its foot, `high` in all.
fn shade(y: f32, high: f32) -> f32 {
    let foot = 0.50 + 0.50 * (y / 1.1).clamp(0.0, 1.0);
    let eaves = 1.0 - 0.38 * (1.0 - (high - y) / 0.7).clamp(0.0, 1.0);
    foot * eaves
}

fn flat(_: f32) -> f32 {
    1.0
}

pub(crate) struct House {
    w: f32,
    d: f32,
    /// Rows of upper floor over the stone.
    floors: i32,
    roof: Tile,
    /// The ridge runs along the front, or away from it.
    along: bool,
    rise: f32,
    door: Option<f32>,
    shop: bool,
    chimney: bool,
    seed: u32,
}

/// How big one tile of a house's upper walls is.
const STOREY: f32 = 1.3;
const GROUND: f32 = 2.0;

impl Town {
    fn new() -> Self {
        let sizes: Vec<(u32, u32)> = TILES.iter().map(|t| t.size()).collect();
        Town { spots: spots(&sizes), ..default() }
    }

    fn placed(&mut self, x: f32, z: f32, yaw: f32, build: impl FnOnce(&mut Self)) {
        let was = self.here;
        let y = city_ground_height(x, z).max(0.0);
        self.here = Transform::from_xyz(x, y, z).with_rotation(Quat::from_rotation_y(yaw.to_radians()));
        build(self);
        self.here = was;
    }

    fn world(&self, p: Vec3) -> Vec3 {
        self.here.transform_point(p)
    }

    /// `p` from the lower left round to the upper left, as seen from in front. `part` is the
    /// piece of the tile it shows, in tiles.
    fn quad(&mut self, p: [Vec3; 4], tile: Tile, part: [f32; 4], light: [f32; 4]) {
        let (c, r) = self.spots[tile as usize];
        let n = (p[1] - p[0]).cross(p[3] - p[0]);
        let n = if n.length_squared() > 1e-9 { n } else { (p[2] - p[1]).cross(p[3] - p[1]) };
        let n = self.here.rotation * n.normalize_or_zero();
        let (w, h) = tile.size();
        let inside = |v: f32, most: u32| v.clamp(0.01, most as f32 - 0.01);
        let u = |v: f32| (c as f32 + inside(v, w)) / ACROSS as f32;
        let v = |v: f32| (r as f32 + inside(v, h)) / DOWN as f32;
        let [u0, v0, u1, v1] = part;
        let base = self.pos.len() as u32;
        for at in p {
            self.pos.push(self.world(at).to_array());
        }
        self.nor.extend([n.to_array(); 4]);
        self.uv.extend([[u(u0), v(v1)], [u(u1), v(v1)], [u(u1), v(v0)], [u(u0), v(v0)]]);
        self.col.extend(light.map(|s| [s, s, s, 1.0]));
        self.idx.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
    }

    /// One whole tile, whatever its size, stretched over a rectangle.
    fn picture(&mut self, o: Vec3, right: Vec3, up: Vec3, tile: Tile) {
        let (w, h) = tile.size();
        self.quad([o, o + right, o + right + up, o + up], tile, [0.0, 0.0, w as f32, h as f32], [1.0; 4]);
    }

    /// A flat face laid in tiles `cell` big, from its lower left. `top` says how high it is
    /// at each distance along, for a gable or a hip.
    #[allow(clippy::too_many_arguments)]
    fn face(
        &mut self,
        o: Vec3,
        right: Vec3,
        up: Vec3,
        w: f32,
        cell: f32,
        top: impl Fn(f32) -> f32,
        light: impl Fn(f32) -> f32,
        mut pick: impl FnMut(i32, i32) -> Tile,
    ) {
        let level = (top(0.0) - top(w * 0.37)).abs() < 1e-4 && (top(0.0) - top(w * 0.71)).abs() < 1e-4;
        let step = if level { cell } else { cell * 0.25 };
        let mut x = 0.0;
        while x < w - 1e-4 {
            let x1 = (x + step).min(w);
            let i = ((x + 1e-4) / cell).floor();
            let (a, b) = (top(x), top(x1));
            let mut j = 0.0;
            while j * cell < a.max(b) - 1e-4 {
                let y0 = j * cell;
                let (ya, yb) = (a.clamp(y0, y0 + cell), b.clamp(y0, y0 + cell));
                let tile = pick(i as i32, j as i32);
                let at = |x: f32, y: f32| o + right * x + up * y;
                let p = [at(x, y0), at(x1, y0), at(x1, yb), at(x, ya)];
                let (c, r) = self.spots[tile as usize];
                let base = self.pos.len() as u32;
                let n = self.here.rotation * right.cross(up).normalize();
                for (q, (px, py)) in p.iter().zip([(x, y0), (x1, y0), (x1, yb), (x, ya)]) {
                    self.pos.push(self.world(*q).to_array());
                    self.nor.push(n.to_array());
                    let u = (px / cell - i).clamp(0.01, 0.99);
                    let v = (1.0 - (py / cell - j)).clamp(0.01, 0.99);
                    self.uv.push([(c as f32 + u) / ACROSS as f32, (r as f32 + v) / DOWN as f32]);
                    let s = light(py);
                    self.col.push([s, s, s, 1.0]);
                }
                self.idx.extend([0, 1, 2, 0, 2, 3].map(|k| base + k));
                j += 1.0;
            }
            x = x1;
        }
    }

    /// A box standing between two corners.
    fn slab(&mut self, mut lo: Vec3, hi: Vec3, side: Tile, cap: Tile, light: f32) {
        if lo.y == 0.0 {
            lo.y = self.street_under(lo, hi);
        }
        let s = hi - lo;
        let v = Vec3::new;
        let ao = |y: f32| light * if s.y > 1.0 { shade(y, 99.0) } else { 0.82 };
        let sides = [
            (v(lo.x, lo.y, hi.z), Vec3::X, s.x),
            (v(hi.x, lo.y, hi.z), Vec3::NEG_Z, s.z),
            (v(hi.x, lo.y, lo.z), Vec3::NEG_X, s.x),
            (v(lo.x, lo.y, lo.z), Vec3::Z, s.z),
        ];
        for (o, right, w) in sides {
            self.face(o, right, UP, w, 1.0, |_| s.y, ao, |_, _| side);
        }
        self.face(v(lo.x, hi.y, hi.z), Vec3::X, Vec3::NEG_Z, s.x, 1.0, |_| s.z, |_| light, |_, _| cap);
    }

    /// How far below the town's own height the street is under a box, near the water.
    fn street_under(&self, lo: Vec3, hi: Vec3) -> f32 {
        let at = [(lo.x, lo.z), (hi.x, lo.z), (lo.x, hi.z), (hi.x, hi.z)].map(|(x, z)| {
            let p = self.world(Vec3::new(x, 0.0, z));
            city_ground_height(p.x, p.z) - p.y
        });
        at.into_iter().fold(0.0, f32::min).max(-SKIRT)
    }

    /// A box on the ground, `w` wide and `d` deep round its middle.
    fn post(&mut self, x: f32, z: f32, w: f32, d: f32, y: f32, h: f32, side: Tile, cap: Tile) {
        let (hw, hd) = (w * 0.5, d * 0.5);
        self.slab(Vec3::new(x - hw, y, z - hd), Vec3::new(x + hw, y + h, z + hd), side, cap, 1.0);
    }

    /// A thin bar from one point to another.
    fn bar(&mut self, a: Vec3, b: Vec3, thick: f32, tile: Tile) {
        let along = (b - a).normalize_or(Vec3::X);
        let out = if along.y.abs() > 0.9 { Vec3::Z } else { along.cross(Vec3::Y).normalize() };
        let over = out.cross(along).normalize();
        let (len, t) = (a.distance(b), thick * 0.5);
        for (n, side) in [(out, over), (over, -out), (-out, -over), (-over, out)] {
            let o = a + n * t - side * t;
            let part = [0.0, 0.0, len.min(1.0), thick.min(1.0)];
            self.quad([o, o + along * len, o + along * len + side * thick, o + side * thick], tile, part, [0.9; 4]);
        }
    }

    /// Two slopes and the ends that close them, over walls that stop at `y`.
    fn gable(&mut self, lo: Vec2, hi: Vec2, y: f32, rise: f32, along: bool, roof: Tile, end: Tile, over: f32) {
        let v = Vec3::new;
        let (cx, cz) = ((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5);
        let half = if along { hi.y - lo.y } else { hi.x - lo.x } * 0.5;
        let run = if along { hi.x - lo.x } else { hi.y - lo.y };
        let slope = Vec2::new(half, rise).normalize();
        let down = over * rise / half;
        let long = (half + over).hypot(rise + down);
        let wide = run + over * 2.0;
        let mossy = if roof == Slate { SlateMoss } else { roof };
        let grain = (lo.x * 7.0 + lo.y * 13.0) as i32;
        let pick = move |i: i32, j: i32| if (i * 5 + j * 3 + grain).rem_euclid(7) == 0 { mossy } else { roof };
        let light = move |y: f32| 0.74 + 0.26 * (y / long);
        // The front of the house looks to +z, and `along` turns the roof across it.
        let ends: [(Vec3, Vec3); 2];
        let slopes: [(Vec3, Vec3, Vec3); 2];
        if along {
            let up = |s: f32| v(0.0, slope.y, -s * slope.x);
            slopes = [
                (v(lo.x - over, y - down, hi.y + over), Vec3::X, up(1.0)),
                (v(hi.x + over, y - down, lo.y - over), Vec3::NEG_X, up(-1.0)),
            ];
            ends = [(v(hi.x, y, hi.y), Vec3::NEG_Z), (v(lo.x, y, lo.y), Vec3::Z)];
        } else {
            let up = |s: f32| v(-s * slope.x, slope.y, 0.0);
            slopes = [
                (v(hi.x + over, y - down, hi.y + over), Vec3::NEG_Z, up(1.0)),
                (v(lo.x - over, y - down, lo.y - over), Vec3::Z, up(-1.0)),
            ];
            ends = [(v(lo.x, y, hi.y), Vec3::X), (v(hi.x, y, lo.y), Vec3::NEG_X)];
        }
        let thick = 0.16;
        for (o, right, up) in slopes {
            self.face(o, right, up, wide, 1.0, |_| long, light, pick);
            let lip = [o - UP * thick, o + right * wide - UP * thick, o + right * wide, o];
            self.quad(lip, Timber, [0.0, 0.0, 1.0, 0.45], [0.62; 4]);
        }
        for (o, right) in ends {
            let peak = move |x: f32| rise * (1.0 - (x / half - 1.0).abs());
            self.face(o, right, UP, half * 2.0, 1.0, peak, |y| 0.94 - 0.30 * (y / rise), |i, _| {
                if end == WallPlain && i % 3 == 1 { WallPost } else { end }
            });
            let out = right.cross(UP) * (over + 0.02);
            for s in [-1.0, 1.0] {
                let mid = o + right * half + UP * rise + out;
                let foot = mid + right * (s * (half + over)) - UP * (rise + down);
                let (a, b) = if s < 0.0 { (foot, mid) } else { (mid, foot) };
                self.quad([a - UP * 0.26, b - UP * 0.26, b + UP * 0.04, a + UP * 0.04], Timber, [0.0, 0.0, 1.0, 0.5], [0.95; 4]);
            }
        }
        let cap = 0.16;
        let ridge = y + rise;
        let (a, b) = if along {
            (v(lo.x - over, ridge - 0.06, cz - cap), v(hi.x + over, ridge + 0.10, cz + cap))
        } else {
            (v(cx - cap, ridge - 0.06, lo.y - over), v(cx + cap, ridge + 0.10, hi.y + over))
        };
        self.slab(a, b, Timber, Coping, 0.85);
    }

    /// Four slopes to a point.
    fn spire(&mut self, lo: Vec2, hi: Vec2, y: f32, rise: f32, roof: Tile, over: f32) {
        let v = Vec3::new;
        let (lo, hi) = (lo - Vec2::splat(over), hi + Vec2::splat(over));
        let (w, d) = (hi.x - lo.x, hi.y - lo.y);
        for (o, right, run, deep) in [
            (v(lo.x, y, hi.y), Vec3::X, w, d),
            (v(hi.x, y, hi.y), Vec3::NEG_Z, d, w),
            (v(hi.x, y, lo.y), Vec3::NEG_X, w, d),
            (v(lo.x, y, lo.y), Vec3::Z, d, w),
        ] {
            let back = -right.cross(UP);
            let long = (deep * 0.5).hypot(rise);
            let up = (back * deep * 0.5 + UP * rise) / long;
            self.face(o, right, up, run, 1.0, move |x| long * (1.0 - (2.0 * x / run - 1.0).abs()), move |y| 0.72 + 0.28 * y / long, |_, _| roof);
        }
    }

    /// Its front is at z = 0 and it goes back from there, round x = 0.
    fn house(&mut self, h: &House) {
        let v = Vec3::new;
        let (hw, d) = (h.w * 0.5, h.d);
        let up = h.floors as f32 * STOREY;
        let eaves = GROUND + up;
        let jut = if h.floors > 0 { 0.32 } else { 0.0 };
        let r = |a: i32, b: i32| roll(h.seed, (a * 31 + b * 7 + 1000) as u32);
        for (s, (o, right, w)) in [
            (v(-hw, -SKIRT, 0.0), Vec3::X, h.w),
            (v(hw, -SKIRT, 0.0), Vec3::NEG_Z, d),
            (v(hw, -SKIRT, -d), Vec3::NEG_X, h.w),
            (v(-hw, -SKIRT, -d), Vec3::Z, d),
        ]
        .into_iter()
        .enumerate()
        {
            let s = s as i32;
            let high = GROUND + SKIRT;
            self.face(o, right, UP, w, 1.0, |_| high, |y| shade((y - SKIRT).max(0.0), GROUND), |i, j| match j {
                3 if r(i, s) < 0.45 => StoneMoss,
                4 if s != 0 && r(i, s + 5) < 0.4 => WindowStone,
                4 if s == 0 && !h.shop && r(i, 9) < 0.55 && h.door.is_none_or(|x| (i as f32 + 0.5 - hw - x).abs() > 0.9) => WindowStone,
                _ => Stone,
            });
            if h.floors == 0 {
                continue;
            }
            let out = right.cross(UP) * jut;
            let o = v(o.x, GROUND, o.z) + out - right * jut;
            let w = w + jut * 2.0;
            let n = (w / STOREY).round().max(1.0);
            let cell = w / n;
            let last = n as i32 - 1;
            self.face(o, right, UP, w, cell, |_| up, |y| shade(y + 0.55, up), |i, j| {
                let t = r(i * 3 + s, j * 17 + 40);
                if i == 0 && last > 1 && j % 2 == 0 {
                    WallBrace
                } else if i == last && last > 1 && j % 2 == 0 {
                    WallBraceBack
                } else if t < 0.36 {
                    Window
                } else if t < 0.52 {
                    WindowDim
                } else if t < 0.62 {
                    WindowDark
                } else if t < 0.72 {
                    WallWorn
                } else if t < 0.84 {
                    WallPost
                } else {
                    WallPlain
                }
            });
        }
        if h.floors > 0 {
            let (a, b) = (hw + jut + 0.05, d + jut + 0.05);
            self.slab(v(-a, GROUND - 0.18, -b), v(a, GROUND + 0.05, jut + 0.05), Timber, Timber, 0.75);
        }
        if h.shop {
            let w = h.w - 1.8;
            let x0 = -hw + 0.3;
            self.face(v(x0, 0.72, 0.03), RIGHT, UP, w, 1.0, |_| 1.0, flat, |_, _| WindowShop);
        }
        if let Some(x) = h.door {
            self.picture(v(x - 0.55, 0.0, 0.04), RIGHT * 1.1, UP * 2.0, Door);
            self.slab(v(x - 0.8, -0.2, 0.0), v(x + 0.8, 0.14, 0.55), Coping, Coping, 0.9);
        }
        let (lo, hi) = (Vec2::new(-hw - jut, -d - jut), Vec2::new(hw + jut, jut));
        self.gable(lo, hi, eaves, h.rise, h.along, h.roof, WallPlain, 0.38);
        if h.chimney {
            let x = if r(3, 3) < 0.5 { -hw * 0.55 } else { hw * 0.55 };
            let z = -d * 0.62;
            self.post(x, z, 0.8, 0.8, eaves, h.rise + 0.9, Brick, Void);
            self.post(x, z, 1.0, 1.0, eaves + h.rise + 0.75, 0.22, Coping, Void);
            self.smokes.push(self.world(v(x, eaves + h.rise + 1.0, z)));
        }
        self.block(v(-hw, 0.0, -d), v(hw, 0.0, 0.0));
    }

    /// Keep bodies off what stands between these corners.
    fn block(&mut self, a: Vec3, b: Vec3) {
        let (a, b) = (self.world(a), self.world(b));
        self.blocks.push([a.x.min(b.x), a.x.max(b.x), a.z.min(b.z), a.z.max(b.z)]);
    }

    fn glow(&mut self, at: Vec3, color: Color, power: f32, range: f32) {
        self.glows.push(Glow { at: self.world(at), color, power, range });
    }

    fn lantern(&mut self, at: Vec3, size: f32) {
        let s = size * 0.5;
        self.slab(at - Vec3::new(s, size * 1.2, s), at + Vec3::new(s, 0.0, s), Lantern, Iron, 1.0);
        let c = s * 1.3;
        self.slab(at + Vec3::new(-c, 0.0, -c), at + Vec3::new(c, size * 0.3, c), Iron, Iron, 1.0);
    }

    fn lamp_post(&mut self, lean: f32) {
        self.post(0.0, 0.0, 0.42, 0.42, 0.0, 0.35, Coping, Coping);
        self.post(0.0, 0.0, 0.15, 0.15, 0.35, 2.75, Iron, Iron);
        self.bar(Vec3::new(0.0, 3.0, 0.0), Vec3::new(lean * 0.75, 3.0, 0.0), 0.12, Iron);
        self.bar(Vec3::new(0.0, 2.55, 0.0), Vec3::new(lean * 0.42, 2.98, 0.0), 0.08, Iron);
        self.lantern(Vec3::new(lean * 0.68, 2.86, 0.0), 0.36);
        self.glow(Vec3::new(lean * 0.68, 2.5, 0.0), AMBER, 1.0, 11.0);
        self.block(Vec3::new(-0.2, 0.0, -0.2), Vec3::new(0.2, 0.0, 0.2));
    }

    fn brazier(&mut self, x: f32, z: f32, y: f32) {
        self.post(x, z, 0.30, 0.30, y, 0.55, Iron, Iron);
        self.post(x, z, 0.62, 0.62, y + 0.55, 0.26, Iron, Ember);
        self.fires.push(self.world(Vec3::new(x, y + 0.80, z)));
    }

    /// Lanterns on a slack line.
    fn line(&mut self, a: Vec3, b: Vec3, sag: f32) {
        let n = (a.distance(b) / 1.1).ceil() as i32;
        let at = |i: i32| {
            let t = i as f32 / n as f32;
            a.lerp(b, t) - UP * (sag * 4.0 * t * (1.0 - t))
        };
        for i in 0..n {
            self.bar(at(i), at(i + 1), 0.05, Iron);
            if i > 0 && i % 2 == 0 {
                self.lantern(at(i) - UP * 0.05, 0.22);
            }
        }
    }

    fn crate_at(&mut self, x: f32, z: f32, y: f32, size: f32) {
        self.post(x, z, size, size, y, size, Crate, Planks);
        if y == 0.0 {
            let s = size * 0.5;
            self.block(Vec3::new(x - s, 0.0, z - s), Vec3::new(x + s, 0.0, z + s));
        }
    }

    fn stall(&mut self, awning: Tile, wares: u32) {
        let v = Vec3::new;
        for (x, z, h) in [(-1.6, 0.9, 2.2), (1.6, 0.9, 2.2), (-1.6, -1.0, 2.9), (1.6, -1.0, 2.9)] {
            self.post(x, z, 0.16, 0.16, 0.0, h, Timber, Timber);
        }
        self.slab(v(-1.6, 0.0, 0.05), v(1.6, 0.95, 0.85), Clad, Planks, 1.0);
        let (lo, hi) = (v(-1.95, 2.12, 1.45), v(-1.95, 2.95, -1.15));
        let up = hi - lo;
        let long = up.length();
        self.face(lo, RIGHT, up / long, 3.9, 1.0, |_| long - 0.001, |_| 1.0, |_, _| awning);
        let o = v(1.95, lo.y, lo.z);
        self.face(o, Vec3::NEG_X, up / long, 3.9, 1.0, |_| long, |_| 0.5, |_, _| awning);
        for i in 0..6 {
            let (x, s) = (-1.3 + i as f32 * 0.52, 0.22 + 0.16 * roll(wares, i));
            let tile = [Brass, Clay, Verdigris, Straw, Crate, Flasks][(roll(wares, i + 20) * 6.0) as usize % 6];
            self.post(x, 0.42, s, s, 0.95, s, tile, tile);
        }
        self.crate_at(-1.2, -0.7, 0.0, 0.8);
        self.crate_at(1.1, -0.75, 0.0, 0.7);
        self.lantern(v(0.0, 1.85, 0.75), 0.3);
        self.block(v(-1.7, 0.0, -1.1), v(1.7, 0.0, 0.95));
    }

    /// Eight sides of wall round a middle, `r` out to its outer face.
    fn ring(&mut self, r: f32, thick: f32, h: f32, side: Tile, open: Option<usize>) {
        let v = Vec3::new;
        for i in 0..8 {
            if open == Some(i) {
                continue;
            }
            let turn = |k: f32| Quat::from_rotation_y(k * std::f32::consts::FRAC_PI_4 - std::f32::consts::FRAC_PI_8);
            let (a, b) = (turn(i as f32), turn(i as f32 + 1.0));
            let at = |q: Quat, r: f32, y: f32| q * v(0.0, y, r);
            let inner = r - thick;
            let w = at(a, r, 0.0).distance(at(b, r, 0.0));
            let n = (w.round().max(1.0)) as i32;
            for k in 0..n {
                let (t0, t1) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
                let edge = |t: f32, r: f32, y: f32| at(a, r, y).lerp(at(b, r, y), t);
                let s = [0.6, 0.6, 1.0, 1.0];
                self.quad([edge(t0, r, 0.0), edge(t1, r, 0.0), edge(t1, r, h), edge(t0, r, h)], side, [0.0, 1.0 - h, 1.0, 1.0], s);
                self.quad([edge(t1, inner, 0.0), edge(t0, inner, 0.0), edge(t0, inner, h), edge(t1, inner, h)], side, [0.0, 1.0 - h, 1.0, 1.0], s);
                self.quad([edge(t0, r, h), edge(t1, r, h), edge(t1, inner, h), edge(t0, inner, h)], Coping, [0.0, 0.0, 1.0, thick.min(1.0)], [1.0; 4]);
            }
        }
    }

    fn disc(&mut self, r: f32, y: f32, tile: Tile) {
        let n = r.ceil() as i32;
        for x in -n..n {
            for z in -n..n {
                let far = Vec2::new(x as f32 + 0.5, z as f32 + 0.5).length();
                if far < r + 0.2 {
                    let (x, z) = (x as f32, z as f32);
                    let v = Vec3::new;
                    let p = [v(x, y, z + 1.0), v(x + 1.0, y, z + 1.0), v(x + 1.0, y, z), v(x, y, z)];
                    self.quad(p, tile, [0.0, 0.0, 1.0, 1.0], [1.0; 4]);
                }
            }
        }
    }

    /// Streets, laid over the ground the shader draws, cell by cell so they follow it down.
    fn pave(&mut self) {
        let height = |x: i32, z: i32| city_ground_height(x as f32, z as f32) + 0.03;
        let light = |x: i32, z: i32| {
            let (fx, fz) = (x as f32, z as f32);
            let wave = (fx * 0.41 + (fz * 0.23).sin() * 2.0).sin() * (fz * 0.37 + (fx * 0.19).cos() * 2.0).sin();
            0.80 + 0.13 * wave + 0.10 * (roll((x * 71 + z * 173 + 9000) as u32, 1) - 0.5)
        };
        for x in -(EDGE as i32)..EDGE as i32 {
            for z in NORTH as i32..SOUTH as i32 {
                let mid = Vec2::new(x as f32 + 0.5, z as f32 + 0.5);
                let seed = (x * 3119 + z * 811 + 50_000) as u32;
                let tile = if beds().any(|b| in_block(mid, b, 0.0)) {
                    Bed
                } else if in_block(mid, YARD, 0.0) {
                    Sand
                } else if mid.length() < 5.0 || (mid.x.abs() < 2.0 && mid.y < 16.0) || (mid.y.abs() < 1.0 && mid.x.abs() < 11.0) {
                    Flags
                } else if roll(seed, 0) < 0.14 {
                    CobbleMoss
                } else {
                    Cobble
                };
                let at = |x: i32, z: i32| Vec3::new(x as f32, height(x, z), z as f32);
                let p = [at(x, z + 1), at(x + 1, z + 1), at(x + 1, z), at(x, z)];
                let s = [light(x, z + 1), light(x + 1, z + 1), light(x + 1, z), light(x, z)];
                self.quad(p, tile, [0.0, 0.0, 1.0, 1.0], s);
            }
        }
        for b in beds() {
            self.kerb(b);
        }
    }

    fn kerb(&mut self, [x0, x1, z0, z1]: Block) {
        let (t, h) = (0.2, 0.28);
        let v = Vec3::new;
        for (a, b) in [
            (v(x0 - t, 0.0, z1), v(x1 + t, h, z1 + t)),
            (v(x0 - t, 0.0, z0 - t), v(x1 + t, h, z0)),
            (v(x0 - t, 0.0, z0), v(x0, h, z1)),
            (v(x1, 0.0, z0), v(x1 + t, h, z1)),
        ] {
            self.slab(a, b, Coping, Coping, 0.95);
        }
        self.block(v(x0 - t, 0.0, z0 - t), v(x1 + t, 0.0, z1 + t));
    }

    /// The low wall over the water, with a lantern on every other pier.
    fn quay(&mut self) {
        let v = Vec3::new;
        for s in [-1.0, 1.0] {
            let x = s * (EDGE + 0.25);
            self.slab(v(x - 0.3, -SKIRT, NORTH), v(x + 0.3, 0.8, SOUTH), Stone, Coping, 0.9);
            let mut z = NORTH + 1.0;
            while z < SOUTH {
                self.post(x, z, 0.9, 0.9, -SKIRT, SKIRT + 1.25, Stone, Coping);
                z += 5.0;
            }
        }
        self.slab(v(-EDGE, -SKIRT, SOUTH), v(EDGE, 0.8, SOUTH + 0.6), Stone, Coping, 0.9);
        let mut x = -EDGE;
        while x <= EDGE {
            self.post(x, SOUTH + 0.3, 0.9, 0.9, -SKIRT, SKIRT + 1.25, Stone, Coping);
            x += 5.5;
        }
        self.blocks.push([-99.0, 99.0, SOUTH - 0.2, 99.0]);
        self.blocks.push([-99.0, 0.2 - EDGE, NORTH, 99.0]);
        self.blocks.push([EDGE - 0.2, 99.0, NORTH, 99.0]);
    }

    /// `half` the gate's width, with its bars down or up.
    fn threshold(&mut self, half: f32, shut: bool) {
        let v = Vec3::new;
        let open = 3.0;
        for s in [-1.0_f32, 1.0] {
            let (a, b) = (s * open, s * half);
            let (x0, x1) = (a.min(b), a.max(b));
            self.slab(v(x0, -6.0, -1.6), v(x1, 4.2, 0.0), StoneBig, Coping, 0.95);
            let mut x = x0 + 0.1;
            while x + 0.7 < x1 {
                self.slab(v(x, 4.2, -0.5), v(x + 0.75, 4.95, 0.0), Stone, Coping, 1.0);
                x += 1.35;
            }
            let c = s * (open + 1.5);
            self.slab(v(c - 1.7, -6.0, -2.4), v(c + 1.7, 6.6, 0.5), StoneBig, Coping, 1.0);
            self.spire(Vec2::new(c - 1.7, -2.4), Vec2::new(c + 1.7, 0.5), 6.6, 3.0, Verdigris, 0.3);
            self.picture(v(c - 0.75, 2.0, 0.54), RIGHT * 1.5, UP * 3.0, BannerTeal);
            self.face(v(c - 0.5, 5.1, 0.53), RIGHT, UP, 1.0, 1.0, |_| 1.0, flat, |_, _| WindowStone);
            self.brazier(s * (open - 0.6), 0.9, 0.0);
            self.glow(v(s * (open - 0.6), 1.6, 1.3), AMBER, 0.9, 10.0);
        }
        self.slab(v(-open, 4.0, -1.4), v(open, 5.4, -0.1), StoneBig, Coping, 0.9);
        // Drawn up, they hang below the arch.
        let (foot, long) = if shut { (-0.4, 4.4) } else { (3.0, 1.0) };
        self.face(v(-open, foot, -0.7), RIGHT, UP, open * 2.0, 1.0, |_| long, flat, |_, _| Grille);
        self.face(v(open, foot, -0.72), Vec3::NEG_X, UP, open * 2.0, 1.0, |_| long, flat, |_, _| Grille);
    }

    /// What is seen of the town over its own gate: roofs, and the towers behind them.
    fn skyline(&mut self) {
        let v = Vec3::new;
        for (x, z, w, d, floors, roof, seed) in [
            (-5.4, -9.0, 4.6, 4.0, 2, Slate, 3),
            (5.2, -10.0, 4.8, 4.2, 2, Clay, 8),
            (-7.0, -17.0, 5.2, 4.4, 3, Clay, 14),
            (6.6, -18.0, 5.0, 4.4, 3, SlateMoss, 21),
        ] {
            let was = self.here;
            self.here = was * Transform::from_xyz(x, 0.0, z);
            self.house(&House { w, d, floors, roof, along: seed % 2 == 0, rise: 2.2, door: Some(0.0), shop: false, chimney: true, seed });
            self.here = was;
        }
        for (x, z, half, high, rise) in [(0.0, -23.0, 2.1, 12.5, 5.0), (-4.4, -27.0, 1.5, 9.5, 3.6), (4.8, -28.0, 1.6, 10.6, 3.8)] {
            self.slab(v(x - half, -6.0, z - half), v(x + half, high, z + half), StoneBig, Coping, 1.0);
            self.slab(v(x - half - 0.25, high - 1.2, z - half - 0.25), v(x + half + 0.25, high, z + half + 0.25), Stone, Coping, 0.95);
            self.spire(Vec2::new(x - half, z - half), Vec2::new(x + half, z + half), high, rise, Verdigris, 0.35);
            self.face(v(x - 0.5, high - 3.4, z + half + 0.03), RIGHT, UP, 1.0, 1.0, |_| 1.0, flat, |_, _| WindowStone);
        }
    }

    fn strongroom(&mut self) {
        let v = Vec3::new;
        self.slab(v(-3.5, -SKIRT, -5.5), v(3.5, 4.4, 0.0), StoneBig, Coping, 1.0);
        for x in [-3.3, -2.05, 2.05, 3.3] {
            self.post(x, 0.12, 0.6, 0.5, 0.0, 4.4, Pale, Coping);
        }
        self.slab(v(-3.9, 4.2, -5.9), v(3.9, 4.75, 0.55), Brass, Coping, 1.0);
        self.slab(v(-2.6, 4.75, -4.7), v(2.6, 5.7, -0.6), Stone, Coping, 0.95);
        self.spire(Vec2::new(-2.6, -4.7), Vec2::new(2.6, -0.6), 5.7, 2.2, Verdigris, 0.3);
        self.picture(v(-1.6, 0.35, 0.05), RIGHT * 3.2, UP * 3.2, Vault);
        self.slab(v(-2.3, 0.0, 0.0), v(2.3, 0.22, 1.1), Coping, Coping, 0.95);
        self.glow(v(0.0, 2.2, 2.0), TEAL, 1.15, 11.0);
        self.block(v(-3.6, 0.0, -5.5), v(3.6, 0.0, 0.4));
    }

    /// The Charterhouse: a hall with its guilds' colours either side of the door.
    fn charterhouse(&mut self) {
        let v = Vec3::new;
        self.house(&House {
            w: 5.0,
            d: 5.0,
            floors: 1,
            roof: Slate,
            along: false,
            rise: 2.9,
            door: Some(0.0),
            shop: false,
            chimney: false,
            seed: 4127,
        });
        for (x, banner) in [(-1.7, BannerRed), (1.7, BannerTeal)] {
            self.picture(v(x - 0.5, 0.75, 0.4), RIGHT, UP * 2.0, banner);
            self.bar(v(x - 0.62, 2.78, 0.4), v(x + 0.62, 2.78, 0.4), 0.12, Brass);
        }
        self.picture(v(-0.9, 3.55, 0.45), RIGHT * 1.8, UP * 0.9, Laurel);
        for x in [-0.95, 0.95] {
            self.lantern(v(x, 1.9, 0.4), 0.3);
        }
        self.glow(v(0.0, 2.2, 2.0), AMBER, 1.1, 9.0);
    }

    /// The Crystal Tower: the Archivists' library, a stone foot under a tall shard of lit crystal.
    /// The way in, the light it throws and the ground it takes up. The crystal is [`crystal`]'s.
    fn crystal_tower(&mut self) {
        let v = Vec3::new;
        let foot = tower_doorstep();
        self.picture(v(DOOR_LEFT, foot, 0.05), RIGHT * DOOR_WIDE, UP * 2.8, CrystalDoor);
        self.glow(v(DOOR_LEFT + DOOR_WIDE * 0.5, foot + 2.2, 1.8), TEAL, 1.2, 9.0);
        // The street falls away to the beach here, so the steps come out of it one after another.
        let (x0, x1) = (DOOR_LEFT - 0.15, DOOR_LEFT + DOOR_WIDE + 0.15);
        for (i, deep) in [0.6, 0.9, 1.2].into_iter().enumerate() {
            self.slab(v(x0, -SKIRT, 0.0), v(x1, foot - i as f32 * 0.3, deep), Stone, Coping, 0.95);
        }
        self.block(v(x0, 0.0, 0.0), v(x1, 0.0, 1.2));
        self.glow(v(HEART.x, 9.0, 2.5), TEAL, 2.4, 22.0);
        let half = HEART_R * 0.5;
        self.block(v(HEART.x - half, 0.0, HEART.z * 2.0), v(HEART.x + half, 0.0, 0.1));
        self.block(v(HEART.x - HEART_R, 0.0, HEART.z * 1.5), v(HEART.x + HEART_R, 0.0, HEART.z * 0.5));
        for (foot, r, _, _) in SHARDS {
            self.block(foot - v(r, 0.0, r), foot + v(r, 0.0, r));
        }
    }

    /// One six-sided crystal with a flat side to the front, `tall` to its point.
    fn shard(&mut self, foot: Vec3, r: f32, tall: f32, lean: Vec3, seed: u32) {
        let body = tall - r * 2.2;
        let ring = |y: f32, k: usize| {
            let a = (30.0 + 60.0 * k as f32).to_radians();
            let wide = r * (1.0 + 0.16 * ((y - 3.0) / (tall * 0.5)).clamp(0.0, 1.0));
            foot + Vec3::new(a.sin() * wide, y, a.cos() * wide) + lean * (y.max(0.0) / tall)
        };
        let across = r.ceil().max(1.0);
        let on = |k: usize, s: f32, y: f32| ring(y, k).lerp(ring(y, k + 1), s);
        let rows = (r * 1.3).ceil() as u32;
        for k in 0..6 {
            let side = seed + k as u32 * 97;
            let plane = 0.62 + 0.5 * roll(side, 1);
            let slant = (roll(side, 2) - 0.5).signum() * (0.5 + roll(side, 3)) * r;
            let at = |s: f32, y: f32| (y + slant * (s - 0.5)).clamp(-SKIRT, body);
            let (mut y, mut row) = (-SKIRT - slant.abs() * 0.5, 0);
            while y < body + slant.abs() * 0.5 {
                let up = y + if y < SEEN { 1.0 } else { 6.0 };
                let cut = plane * (0.70 + 0.62 * roll(side + row / rows * 13, 4));
                let light = |y: f32| cut * (0.66 + 0.44 * (y / 14.0).clamp(0.0, 1.0));
                let (lo, hi) = (light(y), light(up));
                for i in 0..across as u32 {
                    let (s, e) = (i as f32 / across, (i + 1) as f32 / across);
                    let turn = roll(side + i * 31, row + 9) < 0.5;
                    let part = if turn { [1.0, 0.0, 0.0, 1.0] } else { [0.0, 0.0, 1.0, 1.0] };
                    let p = [on(k, s, at(s, y)), on(k, e, at(e, y)), on(k, e, at(e, up)), on(k, s, at(s, up))];
                    self.quad(p, Crystal, part, [lo, lo, hi, hi]);
                }
                let out = (on(k, 1.0, y) - on(k, 0.0, y)).cross(UP).normalize_or_zero() * 0.02;
                let glint = |t: &mut Self, p: [Vec3; 4], light: f32| t.quad(p.map(|p| p + out), CrystalDoor, [0.09, 1.2, 0.16, 1.3], [light; 4]);
                if row % rows == 0 && y > 0.5 {
                    let thick = 0.05;
                    let p = [on(k, 0.0, at(0.0, y)), on(k, 1.0, at(1.0, y)), on(k, 1.0, at(1.0, y + thick)), on(k, 0.0, at(0.0, y + thick))];
                    glint(self, p, 1.1);
                }
                let edge = (0.08 / r).max(0.012);
                for (s, e) in [(0.0, edge), (1.0 - edge, 1.0)] {
                    glint(self, [on(k, s, at(s, y)), on(k, e, at(e, y)), on(k, e, at(e, up)), on(k, s, at(s, up))], 1.5);
                }
                y = up;
                row += 1;
            }
            let point = foot + lean + Vec3::new(r * 0.2, tall, 0.0);
            self.quad([ring(body, k), ring(body, k + 1), point, point], Crystal, [0.0, 0.0, 1.0, 1.0], [plane * 1.25; 4]);
        }
    }

    fn wall_of_names(&mut self) {
        let v = Vec3::new;
        self.slab(v(-3.4, 0.0, -1.5), v(3.4, 0.3, 0.9), Coping, Coping, 0.95);
        self.slab(v(-2.6, 0.3, -1.1), v(2.6, 4.1, 0.0), Pale, Coping, 1.0);
        self.face(v(-2.0, 0.8, 0.04), RIGHT, UP, 4.0, 1.0, |_| 2.0, flat, |_, _| Names);
        self.picture(v(-1.1, 2.85, 0.05), RIGHT * 2.2, UP * 1.1, Laurel);
        for s in [-1.0, 1.0] {
            self.post(s * 2.75, -0.5, 0.9, 1.4, 0.3, 4.4, StoneBig, Coping);
            self.spire(Vec2::new(s * 2.75 - 0.45, -1.2), Vec2::new(s * 2.75 + 0.45, 0.2), 4.7, 1.1, Verdigris, 0.12);
            self.brazier(s * 2.75, 0.65, 0.3);
        }
        self.glow(v(0.0, 2.2, 2.2), AMBER, 1.1, 10.0);
        self.block(v(-3.4, 0.0, -1.5), v(3.4, 0.0, 0.9));
    }

    fn notice_board(&mut self) {
        let v = Vec3::new;
        for x in [-2.9, 0.0, 2.9] {
            self.post(x, -0.15, 0.24, 0.24, 0.0, 3.6, Timber, Timber);
        }
        for x in [-2.75, 0.05] {
            self.picture(v(x, 0.65, 0.02), RIGHT * 2.7, UP * 2.5, Notices);
        }
        self.slab(v(-2.9, 0.5, -0.3), v(2.9, 3.2, 0.0), Planks, Planks, 0.9);
        self.gable(Vec2::new(-3.0, -0.8), Vec2::new(3.0, 0.5), 3.4, 0.8, true, Clay, Clad, 0.3);
        for x in [-3.0, 3.0] {
            self.lantern(v(x, 3.1, 0.35), 0.32);
        }
        self.glow(v(0.0, 2.6, 1.8), AMBER, 1.0, 9.0);
        self.block(v(-3.0, 0.0, -0.5), v(3.0, 0.0, 0.2));
    }

    fn drill_yard(&mut self) {
        let v = Vec3::new;
        let [x0, x1, z0, z1] = YARD;
        let rail = |t: &mut Self, a: Vec3, b: Vec3| {
            let n = (a.distance(b) / 2.0).round().max(1.0) as i32;
            for i in 0..=n {
                let p = a.lerp(b, i as f32 / n as f32);
                t.post(p.x, p.z, 0.2, 0.2, 0.0, 1.15, Timber, Timber);
            }
            for y in [0.5, 0.95] {
                t.bar(a + UP * y, b + UP * y, 0.12, Timber);
            }
            t.block(a - v(0.1, 0.0, 0.1), b + v(0.1, 0.0, 0.1));
        };
        rail(self, v(x0, 0.0, z0), v(x1, 0.0, z0));
        rail(self, v(x1, 0.0, z0), v(x1, 0.0, z1));
        rail(self, v(x0, 0.0, z0), v(x0, 0.0, z1 - 2.6));
        for Vec2 { x, y: z } in DUMMIES {
            self.post(x, z, 0.16, 0.16, 0.0, 2.1, Timber, Timber);
            self.bar(v(x - 0.75, 1.45, z), v(x + 0.75, 1.45, z), 0.14, Timber);
            self.post(x, z, 0.6, 0.42, 0.7, 0.95, Straw, Straw);
            self.picture(v(x - 0.38, 0.8, z + 0.22), RIGHT * 0.76, UP * 0.76, Target);
            self.post(x, z, 0.36, 0.36, 1.72, 0.36, Straw, Straw);
            self.block(v(x - 0.4, 0.0, z - 0.3), v(x + 0.4, 0.0, z + 0.3));
        }
        for x in [x0, x1] {
            for z in [z0, (z0 + z1) * 0.5, z1] {
                self.post(x, z, 0.24, 0.24, 0.0, 2.3, Timber, Timber);
                self.lantern(v(x, 2.75, z), 0.36);
            }
        }
        self.glow(v((x0 + x1) * 0.5, 4.0, (z0 + z1) * 0.5), AMBER, 3.6, 20.0);
        let (rx, rz) = (x1 - 0.7, z0 + 3.2);
        for y in [0.55, 1.3] {
            self.bar(v(rx, y, rz - 1.1), v(rx, y, rz + 1.1), 0.12, Timber);
        }
        for i in 0..5 {
            let z = rz - 0.9 + i as f32 * 0.45;
            self.bar(v(rx - 0.35, 0.1, z), v(rx + 0.02, 1.9, z), 0.07, if i % 2 == 0 { Iron } else { Timber });
        }
    }

    fn forge(&mut self) {
        let v = Vec3::new;
        self.slab(v(-4.0, -SKIRT, -4.5), v(4.0, 2.6, 0.0), Stone, Coping, 1.0);
        self.gable(Vec2::new(-4.0, -4.5), Vec2::new(4.0, 0.0), 2.6, 1.7, true, Clay, Clad, 0.4);
        self.picture(v(-3.5, 0.0, 0.05), RIGHT * 4.0, UP * 2.0, Furnace);
        self.face(v(1.2, 0.8, 0.05), RIGHT, UP, 2.4, 1.2, |_| 1.2, flat, |_, _| Flasks);
        self.bar(v(1.1, 0.74, 0.1), v(3.7, 0.74, 0.1), 0.16, Timber);
        self.bar(v(1.1, 2.06, 0.1), v(3.7, 2.06, 0.1), 0.16, Timber);
        for (x, h) in [(-3.0, 3.9), (-1.0, 3.0)] {
            self.post(x, -2.6, 1.3, 1.3, 2.6, h, Brick, Ember);
            self.post(x, -2.6, 1.55, 1.55, 2.6 + h - 0.35, 0.3, Coping, Ember);
            self.smokes.push(self.world(v(x, 2.7 + h, -2.6)));
        }
        self.post(-1.5, 2.1, 0.5, 0.42, 0.0, 0.5, Timber, Timber);
        self.post(-1.5, 2.1, 0.95, 0.4, 0.5, 0.24, Iron, Iron);
        self.post(-3.3, 1.2, 0.8, 0.8, 0.0, 0.8, Clad, Wound);
        self.crate_at(3.3, 1.0, 0.0, 0.8);
        self.glow(v(-1.5, 1.2, 1.5), FORGE, 1.7, 13.0);
        self.glow(v(2.4, 1.4, 1.4), SPORE, 0.7, 7.0);
        self.block(v(-4.0, 0.0, -4.5), v(4.0, 0.0, 0.1));
        self.block(v(-2.0, 0.0, 1.85), v(-1.0, 0.0, 2.35));
        self.block(v(-3.7, 0.0, 0.8), v(-2.9, 0.0, 1.6));
    }

    fn underfold(&mut self) {
        let v = Vec3::new;
        for s in [-1.0_f32, 1.0] {
            let (a, b) = (s * 1.4, s * 3.0);
            self.slab(v(a.min(b), -SKIRT, -3.4), v(a.max(b), 2.0, 0.0), StoneMoss, Coping, 0.85);
            self.post(s * 1.75, 0.25, 0.7, 0.7, 0.0, 2.45, StoneBig, Coping);
            self.brazier(s * 2.5, 0.75, 0.0);
            self.face(v(if s < 0.0 { -3.0 } else { 2.1 }, 1.05, 0.03), RIGHT, UP, 0.9, 1.0, |_| 1.0, flat, |_, _| Ivy);
        }
        self.slab(v(-1.4, 1.8, -3.4), v(1.4, 2.35, 0.0), StoneBig, Coping, 0.9);
        self.slab(v(-3.0, 2.0, -3.4), v(3.0, 2.2, -0.2), StoneMoss, CobbleMoss, 0.8);
        self.face(v(-1.4, 0.0, -1.4), RIGHT, UP, 2.8, 1.4, |_| 1.9, flat, |_, _| Ember);
        self.face(v(-1.4, 0.04, 0.0), RIGHT, Vec3::NEG_Z, 2.8, 1.4, |_| 1.4, |y| 0.85 - 0.5 * y, |_, _| Stair);
        self.face(v(-1.4, 0.04, 1.4), RIGHT, Vec3::NEG_Z, 2.8, 1.4, |_| 1.4, flat, |_, _| Stair);
        self.glow(v(0.0, 0.9, 0.9), FORGE, 0.9, 8.0);
        self.block(v(-3.0, 0.0, -3.4), v(3.0, 0.0, 0.2));
    }

    fn sunken_garden(&mut self) {
        let v = Vec3::new;
        self.disc(3.2, 0.10, Pool);
        self.ring(3.7, 0.5, 0.75, StoneMoss, Some(0));
        self.face(v(-1.3, 0.12, 3.6), RIGHT, Vec3::NEG_Z, 2.6, 1.3, |_| 1.3, flat, |_, _| Stair);
        for (x, z, h) in [(-3.1, -2.6, 1.9), (-1.2, -3.7, 1.2), (1.3, -3.7, 2.2), (3.2, -2.4, 1.5)] {
            self.post(x, z, 0.55, 0.55, 0.0, h, Pale, Coping);
            self.face(v(x - 0.32, h - 0.75, z + 0.3), RIGHT, UP, 0.64, 0.8, |_| 0.8, flat, |_, _| Ivy);
        }
        for s in [-1.0_f32, 1.0] {
            self.post(s * 1.65, 3.4, 0.5, 0.5, 0.0, 1.25, StoneMoss, Coping);
            self.lantern(v(s * 1.65, 1.72, 3.4), 0.34);
        }
        self.glow(v(0.0, 1.3, 0.0), SPORE, 1.2, 10.0);
        self.block(v(-3.4, 0.0, -3.7), v(3.4, 0.0, 3.1));
    }

    /// What the city puts up round the Sunken Garden for whoever has beaten it (DG-121).
    fn garden_in_bloom(&mut self) {
        let v = Vec3::new;
        for s in [-1.0_f32, 1.0] {
            self.post(s * 2.25, -4.5, 0.62, 0.62, 0.0, 3.5, Pale, Coping);
            self.picture(v(s * 2.25 - 0.45, 1.35, -4.14), RIGHT * 0.9, UP * 1.9, BannerRed);
            self.brazier(s * 2.6, 4.0, 0.0);
        }
        self.slab(v(-2.75, 3.5, -4.85), v(2.75, 3.9, -4.15), Pale, Coping, 1.0);
        self.slab(v(-1.45, 3.9, -4.7), v(1.45, 5.35, -4.3), Pale, Coping, 1.0);
        self.picture(v(-1.3, 3.97, -4.27), RIGHT * 2.6, UP * 1.3, Laurel);
        const CLUMPS: i32 = 18;
        for i in 0..CLUMPS {
            let a = (i as f32 + 0.5) / CLUMPS as f32 * std::f32::consts::TAU;
            let (x, z) = (a.sin() * 4.15, a.cos() * 4.15);
            // The stair is on that side.
            if z > 3.2 {
                continue;
            }
            for (at, way) in [(v(x - 0.5, 0.0, z), RIGHT), (v(x + 0.5, 0.0, z), -RIGHT)] {
                self.picture(at, way, UP, Bloom);
            }
        }
        self.glow(v(0.0, 2.4, 1.0), AMBER, 1.6, 12.0);
        self.glow(v(0.0, 4.6, -2.8), AMBER, 0.8, 8.0);
    }

    /// What the city is built round, with a light in it that nobody has seen the bottom of.
    fn wound(&mut self) {
        self.disc(2.0, 0.42, Wound);
        self.ring(WOUND, 0.55, 0.75, StoneBig, None);
        for i in 0..4 {
            let a = (i as f32 + 0.5) * std::f32::consts::FRAC_PI_2;
            let (x, z) = (a.sin() * 2.35, a.cos() * 2.35);
            self.post(x, z, 0.4, 0.4, 0.0, 2.3, Brass, Coping);
            self.bar(Vec3::new(x, 2.28, z), Vec3::new(0.0, 3.2, 0.0), 0.2, Brass);
        }
        self.post(0.0, 0.0, 0.6, 0.6, 3.02, 0.3, Brass, Verdigris);
        self.lantern(Vec3::new(0.0, 2.75, 0.0), 0.42);
        self.glow(Vec3::new(0.0, 1.5, 0.0), TEAL, 1.5, 13.0);
    }

    fn homes(&mut self) {
        let mut seed = 1;
        let mut row = |t: &mut Self, x: f32, z: f32, yaw: f32, h: House| {
            seed += 1;
            t.placed(x, z, yaw, |t| t.house(&House { seed: seed * 977, ..h }));
        };
        let h = |w: f32, floors: i32, roof: Tile, along: bool, door: Option<f32>, chimney: bool| House {
            w,
            d: 5.0,
            floors,
            roof,
            along,
            rise: if along { 2.3 } else { w * 0.52 },
            door,
            shop: false,
            chimney,
            seed: 0,
        };
        row(self, -18.6, -21.4, 0.0, h(5.6, 3, Slate, false, None, true));
        row(self, -13.0, -21.4, 0.0, h(5.6, 3, Clay, true, Some(1.2), false));
        row(self, -7.3, -20.4, 0.0, h(5.0, 2, Slate, false, None, true));
        row(self, 7.3, -20.4, 0.0, h(5.0, 3, Slate, true, None, true));
        row(self, 13.0, -20.0, 0.0, h(5.6, 2, Clay, false, Some(0.8), false));
        row(self, 19.0, -19.6, 0.0, h(5.6, 3, Slate, false, Some(-1.0), true));
        row(self, -16.0, -26.2, 0.0, h(6.0, 5, Slate, false, None, false));
        row(self, 16.2, -26.0, 0.0, h(6.0, 5, Clay, false, None, true));
        for (z, w, floors, roof, along) in [
            (-14.6, 5.2, 3, Clay, true),
            (-8.2, 5.4, 2, Slate, false),
            (-2.4, 5.4, 3, Slate, true),
            (3.4, 5.2, 2, Clay, false),
        ] {
            row(self, -21.4, z, 90.0, h(w, floors, roof, along, None, z < 0.0));
        }
        for (z, w, floors, roof, along) in [
            (-14.4, 5.2, 2, Slate, false),
            (-8.0, 5.4, 3, Clay, true),
            (-2.2, 5.2, 2, Slate, false),
        ] {
            row(self, 21.4, z, -90.0, h(w, floors, roof, along, None, z > -10.0));
        }
    }
}

/// The paved shelf: out to here either way, and from the back row down to the south quay.
const EDGE: f32 = 22.0;
const NORTH: f32 = -22.0;
const SOUTH: f32 = 22.0;
/// Out to the outer face of the ring in the middle.
const WOUND: f32 = 2.9;
/// The gate stands from side to side of the bridge.
const GATE_HALF: f32 = 12.4;
pub(crate) const YARD: Block = [10.6, 19.0, -17.2, -4.2];
/// The straw men in it, in two rows with room to stand off and shoot between them.
pub(crate) const DUMMIES: [Vec2; 6] = [
    Vec2::new(12.3, -15.9),
    Vec2::new(14.9, -16.0),
    Vec2::new(17.4, -15.9),
    Vec2::new(12.3, -10.6),
    Vec2::new(14.9, -10.7),
    Vec2::new(17.4, -10.6),
];

fn beds() -> impl Iterator<Item = Block> {
    [[-9.0, -5.0, 15.0, 18.0], [5.0, 9.0, 15.0, 18.0], [-6.5, -4.5, -10.0, -7.0], [4.5, 6.5, -10.0, -7.0]].into_iter()
}

fn in_block(p: Vec2, [x0, x1, z0, z1]: Block, more: f32) -> bool {
    p.x > x0 - more && p.x < x1 + more && p.y > z0 - more && p.y < z1 + more
}

/// How wide a walking body is, from its middle.
const BODY: f32 = 0.45;

impl Town {
    /// Whether somebody could stand here, as far as the buildings go.
    pub(crate) fn clear(&self, p: Vec2) -> bool {
        p.length() > WOUND + BODY && !self.blocks.iter().any(|b| in_block(p, *b, BODY))
    }

    /// Whether somebody could walk straight from one place to another.
    pub(crate) fn open_way(&self, from: Vec2, to: Vec2) -> bool {
        let steps = (from.distance(to) / 0.2).ceil().max(1.0) as i32;
        (0..=steps).all(|i| self.clear(from.lerp(to, i as f32 / steps as f32)))
    }
}

/// Where the front of the Crystal Tower is.
const TOWER: Vec2 = Vec2::new(21.2, 11.5);
/// Its door, from there.
const DOOR_LEFT: f32 = -0.85;
const DOOR_WIDE: f32 = 1.4;

/// How high the door stands: just over the street at its upper side.
fn tower_doorstep() -> f32 {
    city_ground_height(TOWER.x + DOOR_LEFT - 0.15, TOWER.y) + 0.08
}

/// The middle of the great crystal from there, and how far out its corners are.
const HEART: Vec3 = Vec3::new(0.95, 0.0, -3.3);
const HEART_R: f32 = 3.81;
/// So tall that its point is never in the picture.
const HEART_TALL: f32 = 80.0;
/// Above this nobody sees the crystal close to, so it is cut coarser.
const SEEN: f32 = 26.0;
/// The crystals round its foot: where, how wide, how tall and which way they lean.
const SHARDS: [(Vec3, f32, f32, Vec3); 10] = [
    (Vec3::new(-1.15, 0.0, 0.05), 0.30, 3.5, Vec3::new(-0.35, 0.0, 0.1)),
    (Vec3::new(0.9, 0.0, 0.15), 0.28, 2.8, Vec3::new(0.3, 0.0, 0.2)),
    (Vec3::new(-1.95, 0.0, -1.2), 0.75, 6.2, Vec3::new(-0.9, 0.0, 0.3)),
    (Vec3::new(3.4, 0.0, -0.7), 0.8, 7.6, Vec3::new(0.9, 0.0, 0.5)),
    (Vec3::new(4.8, 0.0, -2.8), 1.2, 14.0, Vec3::new(2.2, 0.0, 0.2)),
    (Vec3::new(4.5, 0.0, -5.2), 0.9, 9.0, Vec3::new(1.6, 0.0, -0.4)),
    (Vec3::new(0.2, 0.0, -7.4), 0.9, 8.0, Vec3::new(-0.8, 0.0, -0.4)),
    (Vec3::new(2.2, 0.0, -8.2), 1.4, 18.0, Vec3::new(0.6, 0.0, -1.2)),
    (Vec3::new(4.4, 0.0, -7.8), 1.0, 9.0, Vec3::new(1.2, 0.0, -0.5)),
    (Vec3::new(1.9, 0.0, -10.2), 0.8, 6.5, Vec3::new(-0.5, 0.0, -0.6)),
];

/// What the Crystal Tower is made of. It is seen through, so it is drawn apart from the town.
fn crystal() -> Town {
    let mut t = Town::new();
    t.placed(TOWER.x, TOWER.y, 0.0, |t| {
        t.shard(HEART, HEART_R, HEART_TALL, Vec3::ZERO, 7001);
        for (i, (foot, r, tall, lean)) in SHARDS.into_iter().enumerate() {
            t.shard(foot, r, tall, lean, 7100 + i as u32 * 211);
        }
    });
    t
}

/// Whether the great crystal is between somebody's `chest` and the camera at `eye`.
fn behind_the_crystal(chest: Vec3, eye: Vec3) -> bool {
    let mid = TOWER + Vec2::new(HEART.x, HEART.z);
    (-4..=4).any(|i| {
        let z = mid.y + i as f32 * 0.25 * HEART.z.abs();
        let t = (z - chest.z) / (eye.z - chest.z);
        (0.0..=1.0).contains(&t) && (chest.x + (eye.x - chest.x) * t - mid.x).abs() < HEART_R + 0.6
    })
}

/// How solid the crystal is drawn, and how solid with somebody behind it.
const CLEAR: f32 = 0.84;
const THIN: f32 = 0.34;

#[derive(Component)]
pub(crate) struct Crystals;

/// Let whoever walks behind the crystal be seen through it.
pub(crate) fn thin_the_crystal(
    time: Res<Time>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    cam: Query<&Transform, With<Camera3d>>,
    who: Query<&Transform, (With<crate::CityPlayer>, Without<Camera3d>)>,
    crystals: Query<&MeshMaterial3d<StandardMaterial>, With<Crystals>>,
) {
    let (Ok(cam), Some(me), Ok(mat)) = (cam.single(), who.iter().next(), crystals.single()) else { return };
    let to = if behind_the_crystal(me.translation + Vec3::Y * 1.1, cam.translation) { THIN } else { CLEAR };
    let Some(now) = mats.get(&mat.0).map(|m| m.base_color.alpha()) else { return };
    if now != to {
        let step = time.delta_secs() * 1.8;
        if let Some(mut m) = mats.get_mut(&mat.0) {
            m.base_color.set_alpha(now + (to - now).clamp(-step, step));
        }
    }
}

const GARDEN: Vec2 = Vec2::new(14.2, 13.0);

fn bloom() -> Town {
    let mut t = Town::new();
    t.placed(GARDEN.x, GARDEN.y, 0.0, Town::garden_in_bloom);
    t
}

pub(crate) fn plan() -> Town {
    let mut t = Town::new();
    t.pave();
    t.quay();
    t.homes();
    t.placed(0.0, 0.0, 0.0, Town::wound);
    t.placed(0.0, crate::city::WORLD_GATE_Z + 0.4, 0.0, |t| t.threshold(GATE_HALF, true));
    t.placed(-15.4, -13.4, 0.0, Town::strongroom);
    t.placed(-7.6, -16.6, 0.0, Town::wall_of_names);
    t.placed(7.6, -16.6, 0.0, Town::notice_board);
    t.drill_yard();
    t.placed(13.0, 1.2, 0.0, |t| t.stall(AwningRed, 11));
    t.placed(17.6, 0.8, 0.0, |t| t.stall(AwningTeal, 23));
    t.placed(18.0, 5.6, -90.0, |t| t.stall(AwningRed, 37));
    t.placed(15.4, 3.2, 0.0, |t| t.glow(Vec3::new(0.0, 2.6, 1.6), AMBER, 1.9, 13.0));
    t.placed(-15.4, 2.0, 0.0, Town::forge);
    t.placed(-18.8, 9.0, 0.0, Town::charterhouse);
    t.placed(TOWER.x, TOWER.y, 0.0, Town::crystal_tower);
    t.placed(-14.2, 14.6, 0.0, Town::underfold);
    t.placed(GARDEN.x, GARDEN.y, 0.0, Town::sunken_garden);
    for (x, z, lean) in [(-5.2, 6.2, 1.0), (5.2, 6.2, -1.0), (-5.2, -5.4, 1.0), (5.2, -5.4, -1.0), (-3.4, -14.0, 1.0), (3.4, -14.0, -1.0), (-3.9, -24.5, 1.0), (3.9, -24.5, -1.0), (9.8, -3.0, 1.0)] {
        t.placed(x, z, 0.0, |t| t.lamp_post(lean));
    }
    let v = Vec3::new;
    for (a, b, sag) in [
        (v(-5.2, 3.1, 6.2), v(-11.6, 2.5, 1.8), 0.5),
        (v(5.2, 3.1, 6.2), v(12.0, 3.4, 1.8), 0.7),
        (v(-5.2, 3.1, -5.4), v(-12.2, 4.5, -12.9), 0.8),
        (v(5.2, 3.1, -5.4), v(20.8, 4.6, -5.4), 1.2),
        (v(-3.4, 3.1, -14.0), v(3.4, 3.1, -14.0), 0.5),
        (v(-4.9, 5.0, -20.0), v(4.9, 5.0, -20.0), 0.9),
    ] {
        t.line(a, b, sag);
    }
    for (x, z, s) in [(-10.6, 1.4, 0.9), (-10.7, 0.4, 0.7), (-10.9, 14.0, 0.8)] {
        t.crate_at(x, z, 0.0, s);
    }
    t
}

#[derive(Component)]
pub(crate) struct TownFire {
    phase: f32,
    frame: usize,
}

#[derive(Component)]
pub(crate) struct TownGlow {
    phase: f32,
    power: f32,
}

#[derive(Component)]
pub(crate) struct Smoke {
    from: Vec3,
    seed: u32,
}

/// What stops a body, kept for whoever walks.
#[derive(Resource, Default)]
pub(crate) struct Streets(pub(crate) Town);

pub(crate) const GLOW: f32 = 420_000.0;
/// How brightly lit glass burns.
const LIT: f32 = 2.6;
const PUFFS: u32 = 6;
const PUFF_LIFE: f32 = 7.0;

#[allow(clippy::too_many_arguments)]
pub(crate) fn raise(
    mut commands: Commands,
    assets: Res<AssetServer>,
    wa: Option<Res<WorldAssets>>,
    weather: Res<crate::weather_fx::WeatherFx>,
    streets: Option<Res<Streets>>,
    mut kit: ResMut<WallKit>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut made: Local<Option<[(Handle<Mesh>, Handle<StandardMaterial>); 2]>>,
) {
    let Some(wa) = wa else { return };
    kit.wear(AIR, &wa, &mut mats);
    let fresh = streets.is_none().then(plan);
    let town = match (&fresh, &streets) {
        (Some(t), _) => t,
        (None, Some(s)) => &s.0,
        (None, None) => return,
    };
    let [(mesh, stone), (crystals, ice)] = made
        .get_or_insert_with(|| {
            [(meshes.add(mesh_of(town)), mats.add(stone(&assets))), (meshes.add(mesh_of(&crystal())), mats.add(ice(&assets)))]
        })
        .clone();
    commands.spawn((crate::CityScene, Mesh3d(mesh), MeshMaterial3d(stone), Transform::default()));
    // Its shadow would put half the square in the dark.
    commands.spawn((
        crate::CityScene,
        Crystals,
        Mesh3d(crystals),
        MeshMaterial3d(ice),
        Transform::default(),
        bevy::light::NotShadowCaster,
    ));
    light(&mut commands, &wa, &kit, town);
    let puff = mats.add(StandardMaterial {
        base_color: Color::srgba(0.42, 0.40, 0.44, 0.20),
        base_color_texture: Some(weather.dot.clone()),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        ..default()
    });
    let card = meshes.add(Rectangle::new(1.0, 1.0));
    for (i, from) in town.smokes.iter().enumerate() {
        for k in 0..PUFFS {
            commands.spawn((
                crate::CityScene,
                Smoke { from: *from, seed: i as u32 * PUFFS + k },
                Mesh3d(card.clone()),
                MeshMaterial3d(puff.clone()),
                Transform::from_scale(Vec3::ZERO),
                bevy::light::NotShadowCaster,
            ));
        }
    }
    delve_air::fill(&mut commands, AIR, &mut meshes, &mut mats);
    if let Some(t) = fresh {
        commands.insert_resource(Streets(t));
    }
}

fn light(commands: &mut Commands, wa: &WorldAssets, kit: &WallKit, town: &Town) {
    for (i, g) in town.glows.iter().enumerate() {
        commands.spawn((
            crate::CityScene,
            TownGlow { phase: roll(i as u32, 4), power: g.power * GLOW },
            PointLight { color: g.color, intensity: g.power * GLOW, range: g.range, shadow_maps_enabled: false, ..default() },
            Transform::from_translation(g.at),
        ));
    }
    for (i, at) in town.fires.iter().enumerate() {
        commands.spawn((
            crate::CityScene,
            TownFire { phase: roll(i as u32, 5), frame: 0 },
            Mesh3d(wa.sprite_quad.clone()),
            MeshMaterial3d(kit.flame(0)),
            Transform::from_translation(*at + Vec3::Y * 0.42).with_scale(Vec3::splat(1.0 / 2.2)),
            hd2d::Billboard,
            hd2d::NoShadowEver,
            bevy::light::NotShadowCaster,
        ));
    }
}

#[derive(Component)]
pub(crate) struct Bloomed;

/// The Sunken Garden once this account has beaten it. What it owns can arrive after the town
/// does, so it is asked for as long as the garden is bare.
pub(crate) fn dress_the_garden(
    mut commands: Commands,
    unlocks: Res<crate::UnlocksRes>,
    assets: Res<AssetServer>,
    wa: Option<Res<WorldAssets>>,
    streets: Option<Res<Streets>>,
    kit: Res<WallKit>,
    up: Query<(), With<Bloomed>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let (Some(wa), Some(_)) = (wa, streets) else { return };
    if !up.is_empty() || !meld_proto::delves::first_delve_done(&unlocks.owned) {
        return;
    }
    let t = bloom();
    light(&mut commands, &wa, &kit, &t);
    commands.spawn((
        crate::CityScene,
        Bloomed,
        Mesh3d(meshes.add(mesh_of(&t))),
        MeshMaterial3d(mats.add(stone(&assets))),
        Transform::default(),
    ));
}

/// The town's one material.
fn stone(assets: &AssetServer) -> StandardMaterial {
    StandardMaterial {
        base_color_texture: Some(load_tiled(assets, "fx/town_tiles.png")),
        emissive: LinearRgba::rgb(LIT, LIT, LIT),
        emissive_texture: Some(load_tiled(assets, "fx/town_glow.png")),
        alpha_mode: AlphaMode::Mask(0.5),
        perceptual_roughness: 1.0,
        reflectance: 0.15,
        ..default()
    }
}

/// What the Crystal Tower is made of: lit from inside, and seen through.
fn ice(assets: &AssetServer) -> StandardMaterial {
    StandardMaterial {
        base_color: Color::srgba(1.0, 1.0, 1.0, CLEAR),
        emissive: LinearRgba::rgb(0.30, 0.30, 0.30),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.18,
        reflectance: 0.7,
        ..stone(assets)
    }
}

/// The gate as the Shifting Lands see it, with its front toward +Z.
pub(crate) struct OuterGate {
    pub(crate) mesh: Handle<Mesh>,
    pub(crate) stone: Handle<StandardMaterial>,
    pub(crate) glows: Vec<Glow>,
}

fn outside() -> Town {
    let mut t = Town::new();
    t.threshold(meld_proto::coast::APPROACH_HALF_WIDTH, false);
    t.skyline();
    t
}

pub(crate) fn outer_gate(assets: &AssetServer, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>) -> OuterGate {
    let t = outside();
    OuterGate { mesh: meshes.add(mesh_of(&t)), stone: mats.add(stone(assets)), glows: t.glows }
}

/// Whose motes and flames the town has.
const AIR: &str = "field";

fn mesh_of(t: &Town) -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, t.pos.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, t.nor.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, t.uv.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, t.col.clone())
        .with_inserted_indices(Indices::U32(t.idx.clone()))
}

#[allow(clippy::type_complexity)]
pub(crate) fn live(
    time: Res<Time>,
    kit: Res<WallKit>,
    streets: Option<Res<Streets>>,
    cam: Query<&Transform, (With<Camera3d>, Without<Mote>, Without<Smoke>)>,
    who: Query<&Transform, (With<crate::CityPlayer>, Without<Mote>, Without<Smoke>, Without<Camera3d>)>,
    mut fires: Query<(&mut TownFire, &mut MeshMaterial3d<StandardMaterial>)>,
    mut glows: Query<(&TownGlow, &mut PointLight)>,
    mut smokes: Query<(&Smoke, &mut Transform), Without<Mote>>,
    mut motes: Query<(&mut Mote, &mut Transform)>,
) {
    let (Some(streets), Ok(cam)) = (streets, cam.single()) else { return };
    let t = time.elapsed_secs();
    for (mut f, mut m) in &mut fires {
        let frame = ((t * FLAME_FPS + f.phase * 40.0) as usize) % FLAME_FRAMES;
        if f.frame != frame {
            f.frame = frame;
            m.0 = kit.flame(frame);
        }
    }
    for (g, mut light) in &mut glows {
        light.intensity = g.power * flicker(t, g.phase);
    }
    for (s, mut tf) in &mut smokes {
        let u = (t / PUFF_LIFE + (s.seed % PUFFS) as f32 / PUFFS as f32 + roll(s.seed, 1) * 0.1).fract();
        let sway = (t * 0.4 + s.seed as f32).sin() * 0.3 * u;
        tf.translation = s.from + Vec3::new(u * 1.5 + sway, u * 4.2, 0.0);
        tf.rotation = cam.rotation;
        tf.scale = Vec3::splat((0.5 + 2.2 * u) * (1.0 - u).sqrt().min(u * 6.0));
    }
    let me = who.iter().next().map_or(Vec3::ZERO, |tf| tf.translation);
    let here = Vec2::new(me.x, me.z).floor().as_ivec2();
    delve_air::blow(
        motes.iter_mut(),
        AIR,
        time.delta_secs(),
        cam.rotation,
        |u, v| Some(here + ((Vec2::new(u, v) - 0.5) * Vec2::new(30.0, 24.0)).as_ivec2()),
        |_| true,
        &streets.0.fires,
    );
}

const TILES: [Tile; ALL] = [
    Stone, StoneMoss, StoneBig, Pale, Coping, Cobble, CobbleMoss, Flags, Sand, Bed, Void, WallPlain, WallWorn, WallPost,
    WallBrace, WallBraceBack, Clad, Planks, Timber, Window, WindowDim, WindowDark, WindowStone, WindowShop, RoundWindow,
    Slate, SlateMoss, Clay, Verdigris, Brick, Brass, Iron, AwningRed, AwningTeal, Grille, Crate, Flasks, Names, Ivy,
    Lantern, Straw, Target, Wound, Pool, Ember, Stair, Furnace, Laurel, Door, BannerRed, BannerTeal, Vault, Notices,
    Crystal, CrystalDoor, Bloom,
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::{CITY_DISTRICTS, CITY_FOLK, STROLL_RADIUS, WORLD_GATE_Z};

    #[test]
    fn the_tiles_are_the_ones_the_script_draws() {
        let script = include_str!("../../../scripts/make_town_tiles.py");
        let table = &script[script.find("TILES = [").expect("the table")..];
        let table = &table[..table.find("\n]").expect("its end")];
        let drawn: Vec<(String, u32, u32)> = table
            .split('(')
            .skip(1)
            .map(|row| {
                let cells: Vec<&str> = row.split(')').next().unwrap().split(", ").collect();
                (cells[0].replace('_', ""), cells[1].parse().unwrap(), cells[2].parse().unwrap())
            })
            .collect();
        let ours: Vec<(String, u32, u32)> =
            TILES.iter().map(|t| (format!("{t:?}").to_lowercase(), t.size().0, t.size().1)).collect();
        assert_eq!(drawn, ours);
        for (i, t) in TILES.iter().enumerate() {
            assert_eq!(*t as usize, i);
        }
        assert!(script.contains(&format!("N, ACROSS, DOWN = 32, {ACROSS}, {DOWN}")));
    }

    /// Where a body can walk to from where it arrives, on a grid of half units.
    fn reach(t: &Town) -> std::collections::HashSet<(i32, i32)> {
        let at = |c: (i32, i32)| Vec2::new(c.0 as f32 * 0.5, c.1 as f32 * 0.5);
        let ok = |c: (i32, i32)| {
            let p = at(c);
            t.clear(p) && meld_proto::coast::city_sea_depth(p.x, p.y) < 0.0 && p.y > WORLD_GATE_Z + 1.0
        };
        let start = (0, 22);
        assert!(ok(start), "the avatar arrives inside something");
        let mut seen = std::collections::HashSet::from([start]);
        let mut next = vec![start];
        while let Some((x, z)) = next.pop() {
            for c in [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)] {
                if ok(c) && seen.insert(c) {
                    next.push(c);
                }
            }
        }
        seen
    }

    #[test]
    fn every_district_can_be_walked_to() {
        let t = plan();
        let seen = reach(&t);
        for d in CITY_DISTRICTS {
            let near = |x: f32, z: f32| {
                let (x, z) = ((x * 2.0).round() as i32, (z * 2.0).round() as i32);
                (-1..=1).any(|a| (-1..=1).any(|b| seen.contains(&(x + a, z + b))))
            };
            assert!(near(d.x, d.z), "{} stands where nobody can", d.label);
            assert!(near(d.x, d.z + d.radius * 0.5), "travelling to {} lands inside something", d.label);
        }
    }

    /// The town is looked at from the south, a little from above.
    #[test]
    fn travelling_never_leaves_you_behind_a_building() {
        let t = plan();
        let up = crate::city::TOWN_PITCH.to_radians();
        let to_camera = Vec3::new(0.0, up.sin(), up.cos());
        for d in CITY_DISTRICTS {
            let z = d.z + d.radius * 0.5;
            let chest = Vec3::new(d.x, city_ground_height(d.x, z).max(0.0) + 1.1, z);
            for t in [&t, &crystal()] {
                for f in t.idx.as_chunks::<3>().0 {
                    let [a, b, c] = f.map(|i| Vec3::from(t.pos[i as usize]));
                    assert!(!crosses(chest, to_camera, a, b, c), "{} is hidden at {a}", d.label);
                }
            }
        }
    }

    fn crosses(from: Vec3, along: Vec3, a: Vec3, b: Vec3, c: Vec3) -> bool {
        let (e, f) = (b - a, c - a);
        let h = along.cross(f);
        let det = e.dot(h);
        if det.abs() < 1e-7 {
            return false;
        }
        let s = from - a;
        let u = s.dot(h) / det;
        let q = s.cross(e);
        let v = along.dot(q) / det;
        u >= 0.0 && v >= 0.0 && u + v <= 1.0 && f.dot(q) / det > 0.05
    }

    #[test]
    fn nobody_in_town_stands_in_a_wall() {
        let t = plan();
        let mut stuck = Vec::new();
        for (key, x, z, _, strolls) in CITY_FOLK {
            let home = Vec2::new(*x, *z);
            if !t.clear(home) {
                stuck.push(format!("{key} at {home}"));
            }
            let ways = (0..24).map(|i| home + Vec2::from_angle(i as f32 * std::f32::consts::TAU / 24.0) * STROLL_RADIUS);
            let open = ways.filter(|to| t.open_way(home, *to)).count();
            if *strolls && open < 8 {
                stuck.push(format!("{key} has {open} ways to go"));
            }
        }
        assert!(stuck.is_empty(), "standing in something: {stuck:#?}");
    }

    #[test]
    fn the_gate_bars_the_whole_bridge() {
        let bridge = meld_proto::coast::CITY_SPAN_HALF_WIDTH * (1.0 - 0.5 * meld_proto::terrain::BRIDGE_PARAPET_SHARE);
        assert!(GATE_HALF > bridge, "a way round the gate at {bridge}");
    }

    /// The camera stands to the south and looks down.
    #[test]
    fn nothing_tall_stands_between_the_camera_and_the_square() {
        let t = plan();
        for p in &t.pos {
            let middle = p[0].abs() < 12.0;
            assert!(!(middle && p[2] > 14.0 && p[1] > 3.4), "{p:?} is in the way");
        }
    }

    /// Whoever comes home walks through it, so nothing may stand in the way.
    #[test]
    fn the_outer_gate_stands_open() {
        let t = outside();
        assert!(!t.pos.iter().any(|p| p[0].abs() < 2.0 && (0.4..2.6).contains(&p[1]) && p[2] > -8.0), "something is in the gateway");
        assert!(t.idx.len() / 3 < 10_000, "{} triangles", t.idx.len() / 3);
    }

    #[test]
    fn the_crystal_dwarfs_the_town_and_hides_nobody_for_long() {
        let top = |t: &Town| t.pos.iter().map(|p| p[1]).fold(0.0, f32::max);
        assert!(top(&crystal()) > 4.0 * top(&plan()), "{} over {}", top(&crystal()), top(&plan()));
        assert!(crystal().idx.len() / 3 < 8_000, "{} triangles", crystal().idx.len() / 3);
        let mid = TOWER + Vec2::new(HEART.x, HEART.z);
        let eye = |x: f32, z: f32| Vec3::new(x, 14.0, z + 28.0);
        assert!(behind_the_crystal(Vec3::new(mid.x, 1.1, mid.y - 8.0), eye(mid.x, mid.y - 8.0)));
        assert!(!behind_the_crystal(Vec3::new(mid.x, 1.1, TOWER.y + 2.0), eye(mid.x, TOWER.y + 2.0)), "in front of it");
        assert!(!behind_the_crystal(Vec3::new(0.0, 1.1, -8.0), eye(0.0, -8.0)), "across town");
    }

    #[test]
    fn a_beaten_garden_changes_how_it_looks_and_nothing_else() {
        let t = bloom();
        assert!(t.blocks.is_empty(), "it bars the way in");
        assert!(plan().glows.len() + t.glows.len() <= 26 && t.idx.len() / 3 < 2_000);
        let d = CITY_DISTRICTS.iter().find(|d| d.label.contains("Garden")).unwrap();
        assert!(Vec2::new(d.x, d.z).distance(GARDEN) < 6.0, "it is dressed somewhere else");
        let up = crate::city::TOWN_PITCH.to_radians();
        let z = d.z + d.radius * 0.5;
        let chest = Vec3::new(d.x, city_ground_height(d.x, z).max(0.0) + 1.1, z);
        let hides = |f: &[u32; 3]| {
            let [a, b, c] = f.map(|i| Vec3::from(t.pos[i as usize]));
            crosses(chest, Vec3::new(0.0, up.sin(), up.cos()), a, b, c)
        };
        assert!(!t.idx.as_chunks::<3>().0.iter().any(hides), "it hides whoever arrives");
    }

    #[test]
    fn it_is_cheap_to_draw() {
        let t = plan();
        assert!(t.idx.len() / 3 < 60_000, "{} triangles", t.idx.len() / 3);
        assert!(t.glows.len() <= 24, "{} lights", t.glows.len());
        assert!(t.pos.iter().flatten().chain(t.nor.iter().flatten()).all(|v| v.is_finite()));
    }

    /// The street slopes to the beach there, and a door set at the town's own height hung in the air.
    #[test]
    fn the_tower_door_meets_the_street() {
        let foot = tower_doorstep();
        let street = city_ground_height(TOWER.x + DOOR_LEFT, TOWER.y);
        assert!((0.0..0.35).contains(&(foot - street)), "the door is at {foot} over a street at {street}");
        let far = city_ground_height(TOWER.x + DOOR_LEFT + DOOR_WIDE + 0.15, TOWER.y);
        assert!(far > -SKIRT, "its step ends in the air over {far}");
    }
}

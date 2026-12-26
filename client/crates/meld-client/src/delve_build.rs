//! Solid shapes cut from one of the tile sheets `make_delve_tiles.py` draws, a tile to a world
//! unit, so what they are made of is always at the grain of the sprites (DG-76).

use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::delve_air::roll;

/// Tiles along each side of a sheet.
const SIDE: f32 = 8.0;
/// Kept off the edge of a tile, so its neighbor on the sheet never shows.
const INSET: f32 = 0.004;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tile {
    col: f32,
    row: f32,
    /// How many tiles high it is.
    pub(crate) high: f32,
}

pub(crate) const fn tile(i: usize, row: usize, high: usize) -> Tile {
    Tile { col: (i % 8) as f32, row: (row + i / 8) as f32, high: high as f32 }
}

pub(crate) const fn face(i: usize) -> Tile {
    tile(i, 0, 2)
}
pub(crate) const fn pillar(i: usize) -> Tile {
    tile(4 + i, 0, 2)
}
pub(crate) const fn special(i: usize) -> Tile {
    tile(6 + i, 0, 2)
}
/// What the floor is laid with.
pub(crate) const fn ground(i: usize) -> Tile {
    tile(i, 2, 1)
}
pub(crate) const fn cap(i: usize) -> Tile {
    tile(i, 3, 1)
}
pub(crate) const fn trim(i: usize) -> Tile {
    tile(2 + i, 3, 1)
}
/// What pieces are made of.
pub(crate) const fn stuff(i: usize) -> Tile {
    tile(4 + i, 3, 1)
}
/// Flat pictures with nothing behind them.
pub(crate) const fn tall(i: usize) -> Tile {
    tile(i, 4, 2)
}
pub(crate) const fn small(i: usize) -> Tile {
    tile(i, 6, 1)
}

/// One bend of a wall's outline: how high, and how far out of its cell.
#[derive(Clone, Copy)]
pub(crate) struct Bend(pub(crate) f32, pub(crate) f32);

/// A stretch of outline cut from one tile, `v` tiles down it at its top.
#[derive(Clone, Copy)]
pub(crate) struct Course {
    pub(crate) from: Bend,
    pub(crate) to: Bend,
    pub(crate) tile: Tile,
    pub(crate) v: f32,
}

#[derive(Default, Clone)]
pub(crate) struct Shape {
    pos: Vec<[f32; 3]>,
    nor: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
    here: Transform,
}

impl Shape {
    pub(crate) fn is_empty(&self) -> bool {
        self.pos.is_empty()
    }

    pub(crate) fn mesh(&self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos.clone())
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nor.clone())
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv.clone())
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col.clone())
            .with_inserted_indices(Indices::U32(self.idx.clone()))
    }

    /// Everything `draw` adds is lit as the ground under it is.
    pub(crate) fn lit_from_above(&mut self, draw: impl FnOnce(&mut Shape)) {
        let was = self.nor.len();
        draw(self);
        self.nor[was..].fill([0.0, 1.0, 0.0]);
    }

    #[cfg(test)]
    pub(crate) fn corners(&self) -> &[[f32; 3]] {
        &self.pos
    }

    /// Everything `draw` adds is moved by `tf`.
    pub(crate) fn at(&mut self, tf: Transform, draw: impl FnOnce(&mut Shape)) -> &mut Self {
        let was = self.here;
        self.here = was * tf;
        draw(self);
        self.here = was;
        self
    }

    /// Bottom left, bottom right, top right, top left, as seen from the front.
    pub(crate) fn raw(&mut self, p: [Vec3; 4], uv: [[f32; 2]; 4], shade: [f32; 4]) {
        let p = p.map(|v| self.here.transform_point(v));
        let n = (p[1] - p[0]).cross(p[3] - p[0]) + (p[3] - p[2]).cross(p[1] - p[2]);
        let base = self.pos.len() as u32;
        self.pos.extend(p.map(|v| v.to_array()));
        self.nor.extend([n.normalize_or(Vec3::Y).to_array(); 4]);
        self.uv.extend(uv);
        self.col.extend(shade.map(|s| [s, s, s, 1.0]));
        self.idx.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
    }

    /// A quad showing `t` from `[u0, v0]`, its top left, to `[u1, v1]`, in tiles.
    pub(crate) fn quad(&mut self, p: [Vec3; 4], t: Tile, [u0, v0, u1, v1]: [f32; 4], shade: [f32; 4]) {
        let at = |u: f32, v: f32| {
            [(t.col + u.clamp(INSET, 1.0 - INSET)) / SIDE, (t.row + v.clamp(INSET, t.high - INSET)) / SIDE]
        };
        self.raw(p, [at(u0, v1), at(u1, v1), at(u1, v0), at(u0, v0)], shade);
    }

    /// A face showing the part of `t` that `uv` picks out, corner by corner.
    pub(crate) fn cut(&mut self, p: [Vec3; 4], t: Tile, uv: [[f32; 2]; 4], shade: [f32; 4]) {
        self.raw(p, uv.map(|[u, v]| [(t.col + u.clamp(INSET, 1.0 - INSET)) / SIDE, (t.row + v.clamp(INSET, t.high - INSET)) / SIDE]), shade);
    }

    /// A flat stretch `wide` by `high` from its bottom left corner, tiled from the bottom up.
    pub(crate) fn slab(&mut self, from: Vec3, right: Vec3, up: Vec3, [wide, high]: [f32; 2], t: Tile, [foot, head]: [f32; 2]) {
        let mut y = 0.0;
        while y < high - 1e-3 {
            let dy = (high - y).min(t.high);
            let mut x = 0.0;
            while x < wide - 1e-3 {
                let dx = (wide - x).min(1.0);
                let p = |a: f32, b: f32| from + right * a + up * b;
                let (s0, s1) = (foot.lerp(head, y / high), foot.lerp(head, (y + dy) / high));
                self.quad(
                    [p(x, y), p(x + dx, y), p(x + dx, y + dy), p(x, y + dy)],
                    t,
                    [0.0, t.high - dy, dx, t.high],
                    [s0, s0, s1, s1],
                );
                x += dx;
            }
            y += dy;
        }
    }

    /// Standing on `foot`, with no underside.
    pub(crate) fn cuboid(&mut self, foot: Vec3, size: Vec3, t: Tile, shade: [f32; 2]) {
        let (x, y, z) = (size.x * 0.5, size.y, size.z * 0.5);
        let v = |a: f32, b: f32, c: f32| foot + Vec3::new(a, b, c);
        self.slab(v(-x, 0.0, z), Vec3::X, Vec3::Y, [size.x, y], t, shade);
        self.slab(v(x, 0.0, -z), Vec3::NEG_X, Vec3::Y, [size.x, y], t, shade);
        self.slab(v(x, 0.0, z), Vec3::NEG_Z, Vec3::Y, [size.z, y], t, shade);
        self.slab(v(-x, 0.0, -z), Vec3::Z, Vec3::Y, [size.z, y], t, shade);
        self.slab(v(-x, y, z), Vec3::X, Vec3::NEG_Z, [size.x, size.z], t, [shade[1] * 1.08; 2]);
    }

    /// Turned about the y axis: `(height, radius, shade)` from the foot up. `rough` throws each
    /// corner in and out by up to that share of its radius.
    pub(crate) fn lathe(&mut self, rings: &[(f32, f32, f32)], sides: u32, t: Tile, rough: f32, seed: u32) {
        let at = |ring: usize, side: u32| {
            let (y, r, _) = rings[ring];
            let k = side % sides;
            let r = r * (1.0 + rough * (roll(seed ^ (ring as u32 * 131 + 7), k) * 2.0 - 1.0));
            let lift = rough * 0.35 * r * (roll(seed ^ (ring as u32 * 57 + 3), k) - 0.5);
            let a = (side as f32 + 0.5) / sides as f32 * TAU;
            Vec3::new(a.sin() * r, y + if ring == 0 { 0.0 } else { lift }, a.cos() * r)
        };
        let widest = rings.iter().fold(0.0f32, |m, r| m.max(r.1));
        let step = (TAU * widest / sides as f32).min(1.0);
        for i in 1..rings.len() {
            let ((y0, _, s0), (y1, _, s1)) = (rings[i - 1], rings[i]);
            let tall = (y1 - y0).abs().max((rings[i].1 - rings[i - 1].1).abs()).min(t.high);
            let v1 = t.high - y0.rem_euclid(t.high);
            let v1 = if v1 - tall < 0.0 { tall } else { v1 };
            for k in 0..sides {
                let u = (k as f32 * step).rem_euclid(1.0);
                let u = if u + step > 1.0 { 1.0 - step } else { u };
                self.quad([at(i - 1, k), at(i - 1, k + 1), at(i, k + 1), at(i, k)], t, [u, v1 - tall, u + step, v1], [s0, s0, s1, s1]);
            }
        }
        let (y, r, s) = rings[rings.len() - 1];
        if r > 0.02 {
            let top = rings.len() - 1;
            for k in 0..sides {
                let (a, b) = (at(top, k), at(top, k + 1));
                let c = Vec3::new(0.0, y, 0.0);
                let uv = |p: Vec3| 0.5 + p.x.clamp(-0.5, 0.5);
                self.quad([a, b, c, c], t, [uv(a), t.high - 0.9, uv(b), t.high - 0.1], [s; 4]);
            }
        }
    }

    pub(crate) fn lathe_at(&mut self, foot: Vec3, rings: &[(f32, f32, f32)], sides: u32, t: Tile, rough: f32, seed: u32) {
        self.at(Transform::from_translation(foot), |s| s.lathe(rings, sides, t, rough, seed));
    }

    /// A lump of something, wider than it is high.
    pub(crate) fn rock(&mut self, foot: Vec3, r: f32, high: f32, t: Tile, seed: u32) {
        let turn = Quat::from_rotation_y(roll(seed, 1) * TAU);
        self.at(Transform::from_translation(foot).with_rotation(turn), |s| {
            s.lathe(&[(0.0, r, 0.5), (high * 0.55, r * 0.92, 0.85), (high, r * 0.45, 1.1)], 6, t, 0.28, seed);
        });
    }

    /// A crystal, spike or icicle from `foot` to `tip`.
    pub(crate) fn shard(&mut self, foot: Vec3, tip: Vec3, r: f32, sides: u32, t: Tile) {
        let long = foot.distance(tip);
        let turn = Quat::from_rotation_arc(Vec3::Y, (tip - foot).normalize_or(Vec3::Y));
        self.at(Transform::from_translation(foot).with_rotation(turn), |s| {
            s.lathe(&[(0.0, r * 0.8, 0.6), (long * 0.6, r, 0.95), (long, 0.0, 1.15)], sides, t, 0.0, 0);
        });
    }

    /// A pipe, root or cable along `path`, `r` thick at its start and `end` at its end.
    pub(crate) fn tube(&mut self, path: &[Vec3], r: f32, end: f32, sides: u32, t: Tile) {
        let n = path.len();
        let ring = |i: usize| {
            let dir = (path[(i + 1).min(n - 1)] - path[i.saturating_sub(1)]).normalize_or(Vec3::Y);
            let side = dir.cross(if dir.y.abs() > 0.9 { Vec3::Z } else { Vec3::Y }).normalize_or(Vec3::X);
            let up = side.cross(dir);
            let r = r.lerp(end, i as f32 / (n - 1) as f32);
            (0..=sides).map(move |k| {
                let a = k as f32 / sides as f32 * TAU;
                (side * a.cos() + up * a.sin(), r)
            })
        };
        let mut v = 0.0;
        for i in 1..n {
            let long = path[i].distance(path[i - 1]).min(1.0);
            if v + long > t.high {
                v = 0.0;
            }
            let (a, b): (Vec<_>, Vec<_>) = (ring(i - 1).collect(), ring(i).collect());
            let step = (TAU * r / sides as f32).min(1.0 / sides as f32);
            for k in 0..sides as usize {
                // Light falls from above, so the under side of a pipe is dark.
                let shade = |d: Vec3| 0.72 + 0.34 * d.y;
                let p = |(d, r): (Vec3, f32), c: Vec3| c + d * r;
                self.quad(
                    [p(a[k + 1], path[i - 1]), p(a[k], path[i - 1]), p(b[k], path[i]), p(b[k + 1], path[i])],
                    t,
                    [k as f32 * step, v, (k + 1) as f32 * step, v + long],
                    [shade(a[k + 1].0), shade(a[k].0), shade(b[k].0), shade(b[k + 1].0)],
                );
            }
            v += long;
        }
        for (i, back) in [(0, false), (n - 1, true)] {
            let c = path[i];
            let rim: Vec<Vec3> = ring(i).map(|(d, r)| c + d * r).collect();
            for k in 0..sides as usize {
                let (a, b) = if back { (rim[k + 1], rim[k]) } else { (rim[k], rim[k + 1]) };
                self.quad([a, b, c, c], t, [0.2, 0.2, 0.6, 0.6], [0.8; 4]);
            }
        }
    }

    /// A round lump, such as an egg, a bulb or a fruit, `r` wide and `high` high.
    pub(crate) fn bulb(&mut self, foot: Vec3, r: f32, high: f32, t: Tile) {
        self.at(Transform::from_translation(foot), |s| {
            s.lathe(
                &[(0.0, r * 0.45, 0.6), (high * 0.25, r * 0.9, 0.8), (high * 0.5, r, 0.95), (high * 0.78, r * 0.72, 1.1), (high, 0.0, 1.2)],
                7,
                t,
                0.0,
                0,
            );
        });
    }

    /// A wheel lying in the plane of its wall: `teeth` round a rim, spokes, and a hub.
    pub(crate) fn wheel(&mut self, r: f32, thick: f32, teeth: u32, t: Tile) {
        let on = |a: f32, r: f32, z: f32| Vec3::new(a.cos() * r, a.sin() * r, z);
        let ring = |s: &mut Shape, inner: f32, outer: f32, from: f32, to: f32| {
            let u = |x: f32| (x * 0.31).rem_euclid(0.8);
            let (a, b) = (from, to);
            let r = [u(a), 0.3, u(a) + 0.2, 0.3 + (outer - inner).min(0.6)];
            s.quad([on(a, inner, thick), on(a, outer, thick), on(b, outer, thick), on(b, inner, thick)], t, r, [0.95, 1.05, 1.05, 0.95]);
            s.quad([on(a, outer, thick), on(a, outer, 0.0), on(b, outer, 0.0), on(b, outer, thick)], t, [0.1, 0.1, 0.1 + thick, 0.4], [0.7; 4]);
            s.quad([on(b, inner, thick), on(b, inner, 0.0), on(a, inner, 0.0), on(a, inner, thick)], t, [0.1, 0.5, 0.1 + thick, 0.8], [0.5; 4]);
        };
        let step = TAU / teeth as f32;
        for k in 0..teeth {
            let a = k as f32 * step;
            ring(self, r * 0.68, r * 0.86, a, a + step);
            let (b, c) = (a + step * 0.22, a + step * 0.70);
            ring(self, r * 0.86, r, b, c);
            for (e, flip) in [(b, true), (c, false)] {
                let p = [on(e, r * 0.86, thick), on(e, r, thick), on(e, r, 0.0), on(e, r * 0.86, 0.0)];
                let p = if flip { [p[1], p[0], p[3], p[2]] } else { p };
                self.quad(p, t, [0.4, 0.1, 0.5, 0.2], [0.75; 4]);
            }
        }
        for k in 0..3 {
            let turn = Quat::from_rotation_z(k as f32 * TAU / 6.0);
            self.at(Transform::from_rotation(turn), |s| {
                s.slab(Vec3::new(-r * 0.72, -r * 0.06, thick * 0.7), Vec3::X, Vec3::Y, [r * 1.44, r * 0.12], t, [0.85, 1.0]);
            });
        }
        self.at(Transform::from_rotation(Quat::from_rotation_x(TAU / 4.0)), |s| {
            s.lathe(&[(0.0, r * 0.22, 0.6), (thick * 1.4, r * 0.20, 1.0), (thick * 1.6, r * 0.10, 1.15)], 8, t, 0.0, 0);
        });
    }

    /// A picture seen from both sides, its foot at `from`.
    pub(crate) fn card(&mut self, from: Vec3, right: Vec3, up: Vec3, t: Tile, [foot, head]: [f32; 2]) {
        let p = [from - right * 0.5, from + right * 0.5, from + right * 0.5 + up, from - right * 0.5 + up];
        let shade = [foot, foot, head, head];
        self.quad(p, t, [0.0, 0.0, 1.0, t.high], shade);
        self.quad([p[1], p[0], p[3], p[2]], t, [1.0, 0.0, 0.0, t.high], shade);
    }

    /// The four sides of a cell drawn out along `courses`, with its corners filled, and a lid
    /// at the last height. `rough` throws the middle of each side about, and never its edges,
    /// so that one always meets the next.
    pub(crate) fn block(&mut self, courses: &[Course], faces: impl Fn(Tile, usize) -> Tile, lid: (Tile, f32), rough: (f32, f32), seed: u32) {
        const FOOT: f32 = 0.42;
        let high = courses[courses.len() - 1].to.0;
        let shade = |y: f32| FOOT + (1.0 - FOOT) * (y / 0.8).min(1.0);
        let cols = if rough.0 > 0.0 { 4 } else { 1 };
        // Shared by the course over it and the course under it.
        let push = |side: usize, y: f32, c: usize| {
            let edge = c == 0 || c == cols;
            let key = seed ^ ((y * 64.0).round() as u32).wrapping_mul(977) ^ (side as u32 * 7717);
            if edge { (0.0, 0.0) } else { ((roll(key, c as u32) * 1.4 - 0.4) * rough.0, (roll(key, 40 + c as u32) - 0.35) * rough.1) }
        };
        for side in 0..4 {
            let turn = Quat::from_rotation_y(side as f32 * TAU / 4.0);
            let on = |b: Bend, c: usize| {
                let (out, lift) = push(side, b.0, c);
                let lift = if b.0 == high { lift } else { 0.0 };
                let x = c as f32 / cols as f32 - 0.5;
                turn * Vec3::new(x, b.0 + lift, 0.5 + b.1 + out)
            };
            for c in courses {
                let t = faces(c.tile, side);
                let long = (c.to.0 - c.from.0).abs().max((c.to.1 - c.from.1).abs());
                let (s0, s1) = (shade(c.from.0), shade(c.to.0));
                for k in 0..cols {
                    let (u0, u1) = (k as f32 / cols as f32, (k + 1) as f32 / cols as f32);
                    self.quad(
                        [on(c.from, k), on(c.from, k + 1), on(c.to, k + 1), on(c.to, k)],
                        t,
                        [u0, c.v, u1, c.v + long],
                        [s0, s0, s1, s1],
                    );
                }
                let next = Quat::from_rotation_y((side + 1) as f32 * TAU / 4.0);
                let corner = |b: Bend| (turn * Vec3::new(0.5, b.0, 0.5 + b.1), next * Vec3::new(-0.5, b.0, 0.5 + b.1));
                let ((a0, b0), (a1, b1)) = (corner(c.from), corner(c.to));
                if c.from.1.max(c.to.1) > 0.0 {
                    let wide = (c.from.1.max(c.to.1) * 1.4).min(1.0);
                    self.quad([a0, b0, b1, a1], t, [0.0, c.v, wide, c.v + long], [s0 * 0.9, s0 * 0.9, s1 * 0.9, s1 * 0.9]);
                }
            }
        }
        // The lid meets the four sides where they were thrown to.
        let n = cols;
        let rim = |x: usize, z: usize| -> Vec3 {
            let flat = Vec3::new(x as f32 / n as f32 - 0.5, high, z as f32 / n as f32 - 0.5);
            let (side, c) = match (x, z) {
                (_, z) if z == n => (0, x),
                (x, _) if x == n => (1, n - z),
                (_, 0) => (2, n - x),
                (0, _) => (3, z),
                _ => return flat + Vec3::Y * (roll(seed ^ 991, (x * 9 + z) as u32) - 0.2) * rough.1,
            };
            let (out, lift) = push(side, high, c);
            let dir = Quat::from_rotation_y(side as f32 * TAU / 4.0) * Vec3::Z;
            flat + dir * out + Vec3::Y * lift
        };
        let (t, s) = lid;
        for (x, z) in (0..n).flat_map(|x| (0..n).map(move |z| (x, z))) {
            let f = |i: usize| i as f32 / n as f32;
            self.quad(
                [rim(x, z + 1), rim(x + 1, z + 1), rim(x + 1, z), rim(x, z)],
                t,
                [f(x), f(z), f(x + 1), f(z + 1)],
                [s; 4],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outward(s: &Shape, middle: Vec3) -> usize {
        s.pos.chunks(4).zip(s.nor.chunks(4)).filter(|(p, n)| {
            let c = p.iter().map(|v| Vec3::from(*v)).sum::<Vec3>() / 4.0;
            Vec3::from(n[0]).dot(c - middle) < -1e-3
        }).count()
    }

    #[test]
    fn solids_face_outward() {
        let mut s = Shape::default();
        s.cuboid(Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0), stuff(0), [1.0, 1.0]);
        assert_eq!(outward(&s, Vec3::Y * 0.5), 0, "a box");
        let mut s = Shape::default();
        s.lathe(&[(0.0, 0.5, 1.0), (1.0, 0.5, 1.0)], 8, stuff(0), 0.0, 0);
        assert_eq!(outward(&s, Vec3::Y * 0.5), 0, "a drum");
        let mut s = Shape::default();
        s.tube(&[Vec3::ZERO, Vec3::X, Vec3::X * 2.0], 0.2, 0.2, 8, stuff(0));
        assert_eq!(outward(&s, Vec3::X), 0, "a pipe");
        let mut s = Shape::default();
        let wall = Course { from: Bend(0.0, 0.1), to: Bend(2.0, 0.1), tile: face(0), v: 0.0 };
        s.block(&[wall], |t, _| t, (cap(0), 1.0), (0.1, 0.1), 5);
        assert_eq!(outward(&s, Vec3::Y), 0, "a wall");
    }

    #[test]
    fn nothing_is_cut_from_two_tiles_at_once() {
        let mut s = Shape::default();
        s.cuboid(Vec3::ZERO, Vec3::new(2.3, 1.7, 0.4), stuff(1), [0.5, 1.0]);
        s.lathe(&[(0.0, 0.5, 1.0), (1.4, 0.3, 1.0), (1.9, 0.0, 1.0)], 6, pillar(0), 0.2, 3);
        s.tube(&[Vec3::ZERO, Vec3::Y, Vec3::new(1.0, 1.4, 0.0)], 0.1, 0.05, 6, stuff(2));
        s.wheel(0.5, 0.1, 8, stuff(0));
        s.card(Vec3::ZERO, Vec3::X, Vec3::Y * 2.0, tall(1), [1.0, 1.0]);
        for q in s.uv.chunks(4) {
            let c = (q[0][0] + q[1][0] + q[2][0] + q[3][0]) / 4.0;
            let col = (c * SIDE).floor();
            for uv in q {
                assert!(uv[0] * SIDE >= col && uv[0] * SIDE <= col + 1.0, "{q:?}");
                assert!((0.0..=1.0).contains(&uv[1]), "{q:?}");
            }
        }
    }
}

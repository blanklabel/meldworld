//! The stone a dead hero leaves (DG-63): an arched slab on a plinth, carved in the same grain
//! as the sprites round it.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::delve_air::roll;

const HALF: f32 = 0.62;
const SHOULDER: f32 = 1.12;
const THICK: f32 = 0.34;
const PLINTH: Vec3 = Vec3::new(1.66, 0.26, 0.74);
pub(crate) const TALL: f32 = PLINTH.y + SHOULDER + HALF;
/// How many stones there are to tell apart.
pub(crate) const KINDS: u32 = 4;

/// The carved face is the left of the picture and bare stone is the right.
const FACE: (u32, u32) = (30, 42);
const BARE: u32 = 12;

struct Build {
    pos: Vec<[f32; 3]>,
    nor: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    idx: Vec<u32>,
}

impl Build {
    /// A flat, outward-wound polygon as a fan.
    fn fan(&mut self, p: &[Vec3], uv: impl Fn(Vec3) -> [f32; 2]) {
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize();
        let base = self.pos.len() as u32;
        for &v in p {
            self.pos.push(v.to_array());
            self.nor.push(n.to_array());
            self.uv.push(uv(v));
        }
        self.idx.extend((1..p.len() as u32 - 1).flat_map(|i| [base, base + i, base + i + 1]));
    }
}

fn on_face(v: Vec3) -> [f32; 2] {
    let u = (v.x + HALF) / (2.0 * HALF) * FACE.0 as f32 / (FACE.0 + BARE) as f32;
    [u, 1.0 - (v.y - PLINTH.y) / (SHOULDER + HALF)]
}

fn bare(along: f32, up: f32) -> [f32; 2] {
    let wide = (FACE.0 + BARE) as f32;
    [(FACE.0 as f32 + 0.5 + along.rem_euclid(1.0) * (BARE - 1) as f32) / wide, up.rem_euclid(1.0)]
}

/// Round the slab from its bottom right, up, over and down.
fn outline() -> Vec<Vec2> {
    let foot = PLINTH.y;
    let arch = (0..=12).map(|i| Vec2::from_angle(i as f32 / 12.0 * std::f32::consts::PI) * HALF + Vec2::new(0.0, foot + SHOULDER));
    std::iter::once(Vec2::new(HALF, foot)).chain(arch).chain([Vec2::new(-HALF, foot)]).collect()
}

pub(crate) fn mesh() -> Mesh {
    let mut b = Build { pos: vec![], nor: vec![], uv: vec![], idx: vec![] };
    let (round, z) = (outline(), THICK * 0.5);
    b.fan(&round.iter().map(|p| p.extend(z)).collect::<Vec<_>>(), on_face);
    b.fan(&round.iter().rev().map(|p| p.extend(-z)).collect::<Vec<_>>(), |v| bare(v.x, v.y));
    for w in round.windows(2) {
        b.fan(&[w[0].extend(z), w[0].extend(-z), w[1].extend(-z), w[1].extend(z)], |v| bare(v.z + 0.5, v.y));
    }
    let h = PLINTH * 0.5;
    let c = Vec3::Y * h.y;
    for (out, right) in [(Vec3::Z, Vec3::X), (Vec3::X, Vec3::NEG_Z), (Vec3::NEG_X, Vec3::Z), (Vec3::NEG_Z, Vec3::NEG_X), (Vec3::Y, Vec3::X)] {
        let up = out.cross(right);
        let (o, r, u) = (c + out * h, right * h, up * h);
        b.fan(&[o - r - u, o + r - u, o + r + u, o - r + u], |v| bare((v.x + v.z) * 0.6, (v.y + v.z) * 0.6));
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, b.pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, b.nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, b.uv)
        .with_inserted_indices(Indices::U32(b.idx))
}

/// Whether the carving cuts the face at `(x, y)`, counted from the top left.
fn carved(x: i32, y: i32, kind: u32) -> bool {
    let mid = FACE.0 as i32 / 2;
    let cross = ((mid - 2..mid + 2).contains(&x) && (7..21).contains(&y)) || ((mid - 6..mid + 6).contains(&x) && (10..14).contains(&y));
    let line = |at: i32, half: i32| y == at && (x - mid).abs() < half && roll(kind * 97 + at as u32, x as u32) > 0.18;
    cross || line(26, 9) || line(29, 7) || line(32, 8)
}

fn cracked(x: i32, y: i32, kind: u32) -> bool {
    let start = if kind.is_multiple_of(2) { 3 } else { FACE.0 as i32 - 4 };
    let lean = if kind.is_multiple_of(2) { 1 } else { -1 };
    let from = 17 + (kind as i32 * 5) % 9;
    let down = y - from;
    (0..11).contains(&down) && x == start + lean * (down / 2) + i32::from(roll(kind, down as u32) > 0.6)
}

pub(crate) fn picture(kind: u32) -> Image {
    let (w, h) = (FACE.0 + BARE, FACE.1);
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for (y, x) in (0..h).flat_map(|y| (0..w).map(move |x| (y, x))) {
        let (i, j) = (x as i32, y as i32);
        let grain = (roll(kind * 31 + y / 2, x / 2) - 0.5) * 0.10 + (roll(kind * 57 + y, x) - 0.5) * 0.07;
        let mut c = Vec3::new(0.60, 0.61, 0.66) * (1.0 + grain);
        if x < FACE.0 {
            let mid = Vec2::new(FACE.0 as f32 * 0.5, FACE.0 as f32 * 0.5);
            let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let edge = if at.y < mid.y { mid.x - at.distance(mid) } else { (at.x).min(FACE.0 as f32 - at.x) };
            if (2.0..3.2).contains(&edge) {
                c *= 0.72;
            } else if edge < 2.0 {
                c *= 1.12;
            }
            if carved(i, j, kind) {
                c *= 0.40;
            } else if carved(i, j - 1, kind) {
                c *= 1.22;
            }
            if cracked(i, j, kind) {
                c *= 0.45;
            }
        }
        let moss = (y as f32 / h as f32 - 0.72) * 1.9 + (roll(kind * 13 + y / 2, x / 2 + 40) - 0.5) * 0.7;
        if moss > 0.28 {
            c = c.lerp(Vec3::new(0.27, 0.36, 0.20), 0.65);
        }
        px.extend((c.clamp(Vec3::ZERO, Vec3::ONE) * 255.0).to_array().map(|v| v as u8));
        px.push(255);
    }
    let size = Extent3d { width: w, height: h, depth_or_array_layers: 1 };
    let mut image = Image::new(size, TextureDimension::D2, px, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
    image.sampler = ImageSampler::nearest();
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_faces_out_all_round_and_stands_as_tall_as_it_says() {
        let m = mesh();
        let read = |a| m.attribute(a).and_then(|v| v.as_float3()).unwrap().to_vec();
        let (pos, nor) = (read(Mesh::ATTRIBUTE_POSITION), read(Mesh::ATTRIBUTE_NORMAL));
        let top = pos.iter().map(|p| p[1]).fold(0.0, f32::max);
        assert!((top - TALL).abs() < 1e-3, "{top}");
        for (p, n) in pos.iter().zip(&nor) {
            let (p, n) = (Vec3::from(*p), Vec3::from(*n));
            let middle = if p.y > PLINTH.y + 0.01 { Vec3::new(0.0, PLINTH.y + SHOULDER * 0.5, 0.0) } else { Vec3::Y * PLINTH.y * 0.5 };
            assert!((p - middle).dot(n) > -1e-3, "{p} faces in: {n}");
        }
    }
}

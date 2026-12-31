//! A creature drawn in other colors than its own (DG-202). Only its main color changes, onto a
//! short run of colors by how light each pixel is, so its shading stays, and so do its eyes, its
//! tusks and whatever else about it is some other color.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{TextureDimension, TextureFormat};

use crate::glow::Glow;

/// Five colors from its shadows to its lights, and how much of the main color they replace.
#[derive(Debug, PartialEq)]
pub struct Coat {
    pub ramp: [[u8; 3]; 5],
    pub cover: f32,
}

/// What color most of a creature is, in degrees round the wheel, or none if it is mostly grey.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Main(Option<f32>);

/// Hue in degrees, saturation and value.
fn hsv(rgb: [u8; 3]) -> (f32, f32, f32) {
    let [r, g, b] = rgb.map(|c| f32::from(c) / 255.0);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let span = most - least;
    if span <= 0.0 {
        return (0.0, 0.0, most);
    }
    let sixth = if most == r {
        ((g - b) / span).rem_euclid(6.0)
    } else if most == g {
        (b - r) / span + 2.0
    } else {
        (r - g) / span + 4.0
    };
    (sixth * 60.0, span / most, most)
}

fn ease(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Main {
    /// What burns in it is left out, however much of it there is.
    pub fn of(art: &Image, glow: Option<&Glow>) -> Option<Main> {
        const BINS: usize = 36;
        if art.texture_descriptor.format != TextureFormat::Rgba8UnormSrgb {
            return None;
        }
        let (mut hues, mut grey) = ([0.0_f32; BINS], 0.0);
        for p in art.data.as_ref()?.as_chunks::<4>().0 {
            let rgb = [p[0], p[1], p[2]];
            let (h, s, v) = hsv(rgb);
            if p[3] < 128 || v < 0.16 || glow.is_some_and(|g| g.burns(rgb)) {
                continue;
            }
            if s < 0.16 {
                grey += v * v * 0.5;
            } else {
                hues[(h / 10.0) as usize % BINS] += v * v * (0.4 + s);
            }
        }
        let round = |i: usize| [hues[(i + BINS - 1) % BINS], hues[i], hues[(i + 1) % BINS]];
        let near = |i: usize| round(i)[1] + 0.6 * (round(i)[0] + round(i)[2]);
        let top = (0..BINS).max_by(|a, b| near(*a).total_cmp(&near(*b)))?;
        let [before, at, after] = round(top);
        let whole = before + at + after;
        if whole <= 0.0 || grey > near(top) {
            return Some(Main(None));
        }
        Some(Main(Some(((top as f32 + 0.5 + (after - before) / whole) * 10.0).rem_euclid(360.0))))
    }

    /// How much of the main color `rgb` is, from 0 to 1. Outlines are none of it.
    fn share(self, rgb: [u8; 3]) -> f32 {
        let (h, s, v) = hsv(rgb);
        let lit = ease(0.10, 0.22, v);
        match self.0 {
            None => (1.0 - ease(0.16, 0.34, s)) * lit,
            Some(hue) => {
                let off = ((h - hue + 180.0).rem_euclid(360.0) - 180.0).abs();
                (1.0 - ease(18.0, 34.0, off)) * ease(0.12, 0.26, s) * lit
            }
        }
    }
}

impl Coat {
    fn over(&self, rgb: [u8; 3], share: f32) -> [u8; 3] {
        let [r, g, b] = rgb.map(f32::from);
        let light = ((0.30 * r + 0.59 * g + 0.11 * b) / 255.0).powf(0.75);
        let at = (light * 1.12).min(1.0) * 4.0;
        let step = (at as usize).min(3);
        let (from, to, k) = (self.ramp[step], self.ramp[step + 1], at - step as f32);
        std::array::from_fn(|i| {
            let new = f32::from(from[i]) + (f32::from(to[i]) - f32::from(from[i])) * k;
            (f32::from(rgb[i]) * (1.0 - share) + new * share).round() as u8
        })
    }

    /// `art` with its main color changed for this one. What burns in it keeps its own.
    pub fn dye(&self, art: &Image, main: Main, glow: Option<&Glow>) -> Option<Image> {
        if art.texture_descriptor.format != TextureFormat::Rgba8UnormSrgb {
            return None;
        }
        let mut data = art.data.clone()?;
        for p in data.as_chunks_mut::<4>().0 {
            let was = [p[0], p[1], p[2]];
            let share = main.share(was) * self.cover;
            if p[3] >= 128 && share > 0.0 && !glow.is_some_and(|g| g.burns(was)) {
                p[..3].copy_from_slice(&self.over(was, share));
            }
        }
        let size = art.texture_descriptor.size;
        let mut out = Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
        out.sampler = art.sampler.clone();
        Some(out)
    }
}

/// More frames than this and all of them are made again as they are needed. One elite has about 60.
const KEPT: usize = 400;

/// Each frame of art in each coat it has been seen in, and the main color of each set of art.
#[derive(Resource, Default)]
pub struct Coats {
    dyed: HashMap<(AssetId<Image>, usize), Handle<Image>>,
    mains: HashMap<AssetId<Image>, Main>,
}

impl Coats {
    /// `front` is the picture the main color is found in, so every frame of a set changes alike.
    /// The frame itself until both have loaded.
    pub fn of(&mut self, frame: &Handle<Image>, front: &Handle<Image>, coat: &'static Coat, glow: Option<&Glow>, images: &mut Assets<Image>) -> Handle<Image> {
        let key = (frame.id(), std::ptr::from_ref(coat) as usize);
        if let Some(done) = self.dyed.get(&key) {
            return done.clone();
        }
        let main = self.mains.get(&front.id()).copied().or_else(|| Main::of(images.get(front)?, glow));
        let Some(main) = main else { return frame.clone() };
        self.mains.insert(front.id(), main);
        let Some(dyed) = images.get(frame).and_then(|art| coat.dye(art, main, glow)) else { return frame.clone() };
        if self.dyed.len() >= KEPT {
            self.dyed.clear();
        }
        let dyed = images.add(dyed);
        self.dyed.insert(key, dyed.clone());
        dyed
    }
}

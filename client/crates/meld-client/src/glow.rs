//! What burns in a creature's own body (DG-61): which pixels of its art, and how hot.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// Which of a creature's own pixels burn, and how.
#[derive(Debug, PartialEq)]
pub struct Glow {
    /// Degrees round the color wheel, wrapping if the first is the greater.
    hue: (f32, f32),
    least_sat: f32,
    least_val: f32,
    /// Over 1 it blooms.
    heat: f32,
    /// What it throws on the floor round it, if it is bright enough to.
    pub throws: Option<([f32; 3], f32)>,
}

const FIRE: [f32; 3] = [1.0, 0.42, 0.12];
const ARC: [f32; 3] = [0.45, 0.80, 1.0];

/// The first row that is the start of the art's name, so a kind's leader and its variants share its row. A kind
/// that is not here has nothing in it that burns, and stays dark until a lamp finds it.
pub const GLOWS: &[(&str, Glow)] = &[
    ("cinder_imp_pack_leader", Glow { hue: (166.0, 262.0), least_sat: 0.60, least_val: 0.80, heat: 2.6, throws: Some((ARC, 60_000.0)) }),
    ("cinder_imp", Glow { hue: (5.0, 58.0), least_sat: 0.72, least_val: 0.80, heat: 2.6, throws: Some((FIRE, 60_000.0)) }),
    ("ember_wisp", Glow { hue: (5.0, 58.0), least_sat: 0.70, least_val: 0.82, heat: 3.0, throws: Some((FIRE, 80_000.0)) }),
    ("magma_golem", Glow { hue: (5.0, 50.0), least_sat: 0.60, least_val: 0.66, heat: 2.6, throws: Some((FIRE, 50_000.0)) }),
    ("tinder_wolf", Glow { hue: (8.0, 60.0), least_sat: 0.55, least_val: 0.60, heat: 3.0, throws: None }),
    ("arc_phantom_violet", Glow { hue: (230.0, 290.0), least_sat: 0.20, least_val: 0.72, heat: 2.4, throws: Some(([0.70, 0.45, 1.0], 60_000.0)) }),
    ("arc_phantom", Glow { hue: (170.0, 225.0), least_sat: 0.20, least_val: 0.72, heat: 2.4, throws: Some((ARC, 60_000.0)) }),
    ("cog_sentry", Glow { hue: (25.0, 60.0), least_sat: 0.50, least_val: 0.60, heat: 2.2, throws: None }),
    ("rail_hound", Glow { hue: (345.0, 5.0), least_sat: 0.80, least_val: 0.60, heat: 3.0, throws: None }),
    ("verdant_ooze", Glow { hue: (95.0, 175.0), least_sat: 0.24, least_val: 0.62, heat: 1.1, throws: Some(([0.35, 1.0, 0.45], 34_000.0)) }),
    ("bog_ooze", Glow { hue: (35.0, 62.0), least_sat: 0.48, least_val: 0.66, heat: 0.9, throws: Some(([0.80, 0.85, 0.25], 26_000.0)) }),
    ("sporeling", Glow { hue: (70.0, 140.0), least_sat: 0.40, least_val: 0.48, heat: 2.2, throws: Some(([0.55, 1.0, 0.35], 22_000.0)) }),
    ("forest_bloom_stalker", Glow { hue: (255.0, 315.0), least_sat: 0.35, least_val: 0.55, heat: 2.4, throws: Some(([0.70, 0.35, 1.0], 26_000.0)) }),
    ("bog_serpent", Glow { hue: (45.0, 80.0), least_sat: 0.58, least_val: 0.62, heat: 1.8, throws: None }),
    ("frog_tribesman", Glow { hue: (30.0, 58.0), least_sat: 0.55, least_val: 0.66, heat: 2.6, throws: None }),
    ("ice_revenant", Glow { hue: (175.0, 222.0), least_sat: 0.14, least_val: 0.82, heat: 1.2, throws: Some((ARC, 26_000.0)) }),
    ("glacier_maw", Glow { hue: (180.0, 222.0), least_sat: 0.28, least_val: 0.84, heat: 1.1, throws: None }),
    ("frost_lurker", Glow { hue: (190.0, 222.0), least_sat: 0.45, least_val: 0.80, heat: 1.3, throws: None }),
    ("amber_stag", Glow { hue: (18.0, 50.0), least_sat: 0.70, least_val: 0.84, heat: 2.0, throws: None }),
    ("sand_shade", Glow { hue: (20.0, 50.0), least_sat: 0.38, least_val: 0.90, heat: 1.2, throws: None }),
    ("bloat_carrier", Glow { hue: (38.0, 62.0), least_sat: 0.45, least_val: 0.72, heat: 2.0, throws: None }),
    ("signalman", Glow { hue: (340.0, 12.0), least_sat: 0.62, least_val: 0.80, heat: 2.6, throws: Some(([1.0, 0.16, 0.12], 45_000.0)) }),
    ("odd_rabbit", Glow { hue: (340.0, 5.0), least_sat: 0.84, least_val: 0.85, heat: 3.0, throws: None }),
    ("tall_rabbit", Glow { hue: (44.0, 52.0), least_sat: 0.50, least_val: 0.95, heat: 2.6, throws: None }),
    ("not_a_rabbit", Glow { hue: (44.0, 52.0), least_sat: 0.50, least_val: 0.95, heat: 2.6, throws: None }),
    ("winder", Glow { hue: (170.0, 200.0), least_sat: 0.55, least_val: 0.80, heat: 2.2, throws: None }),
    ("boiler", Glow { hue: (18.0, 52.0), least_sat: 0.76, least_val: 0.90, heat: 2.4, throws: Some((FIRE, 50_000.0)) }),
    ("triplet", Glow { hue: (72.0, 100.0), least_sat: 0.60, least_val: 0.85, heat: 2.2, throws: None }),
    ("taken", Glow { hue: (72.0, 100.0), least_sat: 0.60, least_val: 0.85, heat: 2.6, throws: Some(([0.55, 1.0, 0.35], 24_000.0)) }),
    ("sower", Glow { hue: (32.0, 100.0), least_sat: 0.60, least_val: 0.85, heat: 2.2, throws: Some(([0.55, 1.0, 0.35], 20_000.0)) }),
    ("chair", Glow { hue: (38.0, 50.0), least_sat: 0.68, least_val: 0.98, heat: 2.2, throws: None }),
    ("gilded_hound", Glow { hue: (340.0, 12.0), least_sat: 0.62, least_val: 0.80, heat: 2.4, throws: None }),
];

pub fn glow_of(art: &str) -> Option<&'static Glow> {
    GLOWS.iter().find(|(kind, _)| art.strip_prefix(kind).is_some_and(|r| r.is_empty() || r.starts_with('_'))).map(|g| &g.1)
}

impl Glow {
    pub(crate) fn burns(&self, rgb: [u8; 3]) -> bool {
        let [r, g, b] = rgb.map(|c| f32::from(c) / 255.0);
        let (most, least) = (r.max(g).max(b), r.min(g).min(b));
        let span = most - least;
        if most < self.least_val || span <= 0.0 || span / most < self.least_sat {
            return false;
        }
        let sixth = if most == r {
            ((g - b) / span).rem_euclid(6.0)
        } else if most == g {
            (b - r) / span + 2.0
        } else {
            (r - g) / span + 4.0
        };
        let (h, (lo, hi)) = (sixth * 60.0, self.hue);
        if lo <= hi { (lo..=hi).contains(&h) } else { h >= lo || h <= hi }
    }

    /// The emissive color of a body in this much dark. It breathes in steps, since each new
    /// one is a write to its material.
    pub fn ember(&self, night: f32, t: f32, phase: f32) -> LinearRgba {
        let breath = 1.0 + 0.16 * (t * 2.1 + phase * std::f32::consts::TAU).sin();
        let g = (night * self.heat * breath * 12.0).round() / 12.0;
        LinearRgba::rgb(g, g, g)
    }
}

/// A frame of art with everything that does not burn painted black, by the frame.
#[derive(Resource, Default)]
pub struct GlowMasks {
    masks: HashMap<AssetId<Image>, (Handle<Image>, u32)>,
    black: Option<Handle<Image>>,
    now: u32,
}

impl GlowMasks {
    pub fn next_frame(&mut self) {
        self.now = self.now.wrapping_add(1);
    }

    /// Black until the mask is ready: a body with no emissive picture at all would
    /// be lit flat across its whole quad.
    pub fn of(&mut self, frame: &Handle<Image>, glow: &Glow, images: &mut Assets<Image>) -> Handle<Image> {
        match self.masks.get(&frame.id()) {
            Some((m, since)) if self.now.wrapping_sub(*since) >= crate::poses::SETTLES => return m.clone(),
            Some(_) => {}
            None => {
                if let Some(mask) = images.get(frame).and_then(|i| mask(i, glow)) {
                    self.masks.insert(frame.id(), (images.add(mask), self.now));
                }
            }
        }
        self.black
            .get_or_insert_with(|| {
                let size = Extent3d { width: 1, height: 1, depth_or_array_layers: 1 };
                let format = TextureFormat::Rgba8UnormSrgb;
                images.add(Image::new_fill(size, TextureDimension::D2, &[0, 0, 0, 255], format, RenderAssetUsages::RENDER_WORLD))
            })
            .clone()
    }
}

pub fn mask(art: &Image, glow: &Glow) -> Option<Image> {
    if art.texture_descriptor.format != TextureFormat::Rgba8UnormSrgb {
        return None;
    }
    let mut data = art.data.clone()?;
    for p in data.as_chunks_mut::<4>().0 {
        if p[3] < 128 || !glow.burns([p[0], p[1], p[2]]) {
            p[..3].fill(0);
        }
    }
    let size = art.texture_descriptor.size;
    let mut out = Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    out.sampler = art.sampler.clone();
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hue_range_can_wrap_past_red() {
        let red = Glow { hue: (345.0, 5.0), least_sat: 0.5, least_val: 0.5, heat: 1.0, throws: None };
        assert!(red.burns([255, 0, 10]));
        assert!(red.burns([255, 10, 0]));
        assert!(!red.burns([255, 160, 0]));
        assert!(!red.burns([120, 120, 120]), "gray has no hue");
    }
}

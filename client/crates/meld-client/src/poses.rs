//! How a body that is not walking or striking stands (DG-88): breathing, knocked back on its
//! heels, or bent over and dying. There is one picture of each body standing, so these are made
//! from it a row of pixels at a time: taking a row out lowers everything above it by one pixel,
//! which is how a sprite is made to breathe by hand.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stance {
    #[default]
    Stand,
    Flinch,
    /// Below zero health and running out.
    Slump,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pose {
    Tall,
    Sinking,
    Low,
    Flinch,
    Slump,
    SlumpLow,
}

impl Pose {
    /// Where rows come out, as a share of the way down the body, and how many pixels its head
    /// goes to the side.
    fn shape(self) -> (&'static [f32], f32) {
        match self {
            Pose::Tall => (&[], 0.0),
            Pose::Sinking => (&[0.52], 0.0),
            Pose::Low => (&[0.40, 0.56], 0.0),
            Pose::Flinch => (&[0.38, 0.46, 0.54, 0.68, 0.76, 0.84], -4.0),
            Pose::Slump => (&[0.30, 0.36, 0.42, 0.48, 0.54, 0.60, 0.66, 0.72, 0.78, 0.84, 0.88], 10.0),
            Pose::SlumpLow => (&[0.30, 0.36, 0.40, 0.44, 0.48, 0.54, 0.60, 0.66, 0.72, 0.78, 0.84, 0.88], 10.0),
        }
    }

    /// The pose of a body standing for `t` seconds.
    pub fn at(stance: Stance, t: f32) -> Pose {
        let within = |long: f32| (t / long).rem_euclid(1.0);
        match stance {
            Stance::Flinch => Pose::Flinch,
            Stance::Slump if within(1.4) < 0.5 => Pose::Slump,
            Stance::Slump => Pose::SlumpLow,
            Stance::Stand => match within(2.6) {
                b if b < 0.38 => Pose::Tall,
                b if b < 0.48 => Pose::Sinking,
                b if b < 0.88 => Pose::Low,
                _ => Pose::Sinking,
            },
        }
    }
}

/// More than any one place shows, and few enough to forget and make again.
const MOST: usize = 512;

/// Frames before a picture made here can be drawn. A body given it sooner is not drawn at all.
pub(crate) const SETTLES: u32 = 3;

/// Every pose made so far, by the picture it was made from, and the frame it was made on.
#[derive(Resource, Default)]
pub struct Poses {
    made: HashMap<(AssetId<Image>, Pose), (Handle<Image>, u32)>,
    now: u32,
}

impl Poses {
    pub fn next_frame(&mut self) {
        self.now = self.now.wrapping_add(1);
    }

    /// The picture itself until the pose is ready.
    pub fn of(&mut self, standing: &Handle<Image>, pose: Pose, images: &mut Assets<Image>) -> Handle<Image> {
        if pose == Pose::Tall {
            return standing.clone();
        }
        let key = (standing.id(), pose);
        if let Some((made, since)) = self.made.get(&key) {
            return if self.now.wrapping_sub(*since) < SETTLES { standing.clone() } else { made.clone() };
        }
        let Some(made) = images.get(standing).and_then(|i| bend(i, pose)) else { return standing.clone() };
        if self.made.len() >= MOST {
            self.made.clear();
        }
        self.made.insert(key, (images.add(made), self.now));
        standing.clone()
    }
}

fn bend(art: &Image, pose: Pose) -> Option<Image> {
    if art.texture_descriptor.format != TextureFormat::Rgba8UnormSrgb {
        return None;
    }
    let from = art.data.as_ref()?;
    let size = art.texture_descriptor.size;
    let (w, h) = (size.width as usize, size.height as usize);
    let filled = |y: &usize| from[y * w * 4..(y + 1) * w * 4].as_chunks::<4>().0.iter().any(|p| p[3] >= 128);
    let (top, foot) = ((0..h).find(filled)?, (0..h).rev().find(filled)?);
    let tall = (foot - top) as f32;
    let (cuts, lean) = pose.shape();
    let out_rows: Vec<usize> = cuts.iter().map(|c| top + (c * tall) as usize).collect();
    let mut to = vec![0u8; from.len()];
    let mut y = h;
    for row in (0..h).rev().filter(|r| !out_rows.contains(r)) {
        y -= 1;
        let up = (1.0 - (row as f32 - top as f32) / (tall * 0.7)).clamp(0.0, 1.0);
        let aside = (lean * up).round() as isize;
        for x in 0..w {
            let Some(at) = x.checked_add_signed(aside).filter(|at| *at < w) else { continue };
            to[(y * w + at) * 4..][..4].copy_from_slice(&from[(row * w + x) * 4..][..4]);
        }
    }
    let mut out = Image::new(
        Extent3d { width: size.width, height: size.height, depth_or_array_layers: 1 },
        TextureDimension::D2,
        to,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    out.sampler = art.sampler.clone();
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn art(path: &str) -> Image {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join(path);
        let kind = bevy::image::ImageType::Extension("png");
        Image::from_buffer(&std::fs::read(path).unwrap(), kind, default(), true, default(), default()).unwrap()
    }

    fn rows(i: &Image) -> (usize, usize) {
        let w = i.width() as usize * 4;
        let filled: Vec<usize> = i
            .data
            .as_ref()
            .unwrap()
            .chunks(w)
            .enumerate()
            .filter(|(_, r)| r.as_chunks::<4>().0.iter().any(|p| p[3] >= 128))
            .map(|(y, _)| y)
            .collect();
        (filled[0], filled[filled.len() - 1])
    }

    #[test]
    fn a_pose_lowers_the_head_and_leaves_the_feet_where_they_are() {
        for set in ["characters/explorer", "characters/iron_hull", "creatures/bog_serpent", "bosses/allfather"] {
            let standing = art(&format!("{set}/rotations/south.png"));
            let (top, foot) = rows(&standing);
            for (pose, down) in [(Pose::Sinking, 1), (Pose::Low, 2), (Pose::Flinch, 6), (Pose::Slump, 11), (Pose::SlumpLow, 12)] {
                assert_eq!(rows(&bend(&standing, pose).unwrap()), (top + down, foot), "{set} {pose:?}");
            }
        }
    }

    #[test]
    fn a_standing_body_breathes_and_a_dying_one_stays_bent() {
        let over = |s: Stance| (0..60).map(|i| Pose::at(s, i as f32 * 0.1)).collect::<std::collections::HashSet<_>>();
        assert_eq!(over(Stance::Stand), [Pose::Tall, Pose::Sinking, Pose::Low].into());
        assert_eq!(over(Stance::Slump), [Pose::Slump, Pose::SlumpLow].into());
        assert_eq!(over(Stance::Flinch), [Pose::Flinch].into());
    }

    #[test]
    fn a_pose_is_made_once_and_worn_when_it_can_be_drawn() {
        let mut images = Assets::<Image>::default();
        let mut poses = Poses::default();
        let standing = images.add(art("characters/explorer/rotations/south.png"));
        for _ in 0..SETTLES {
            assert_eq!(poses.of(&standing, Pose::Low, &mut images), standing);
            poses.next_frame();
        }
        let low = poses.of(&standing, Pose::Low, &mut images);
        assert_ne!(low, standing);
        assert_eq!(images.len(), 2);
        assert_eq!(poses.of(&standing, Pose::Low, &mut images), low);
        assert_eq!(poses.of(&standing, Pose::Tall, &mut images), standing);
        let not_loaded = images.reserve_handle();
        assert_eq!(poses.of(&not_loaded, Pose::Low, &mut images), not_loaded);
    }
}

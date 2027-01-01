//! The Ashen Leviathan's body (DG-198). `client/scripts/make_worm.py` draws it cold, with a map of
//! its rings for each picture, and they are lit and broken here as the fight goes.

use bevy::asset::RenderAssetUsages;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use meld_client::net::CombatantView;
use meld_proto::trials::{built_on, cracks_on, open_on, ring_on, Watch, CRACKED_RINGS, HOLD_TOKEN};

type Clips = Vec<(&'static str, Vec<Handle<Image>>)>;

/// What `make_worm.py` marks its pixels with, in green.
const SEAM: u8 = 250;
const SPLIT: u8 = 200;
const PATCH: u8 = 160;
const THROAT: u8 = 90;

const FIRE: [[f32; 3]; 7] =
    [[54.0, 12.0, 12.0], [112.0, 24.0, 14.0], [182.0, 50.0, 16.0], [236.0, 104.0, 26.0], [255.0, 172.0, 56.0], [255.0, 228.0, 132.0], [255.0, 252.0, 220.0]];
/// Rings to a step of heat.
const RINGS_A_STEP: usize = 2;
/// Pictures lit in one frame, since a change of heat asks for all of them at once.
const AT_ONCE: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Heat {
    built: usize,
    cracks: usize,
    climb: Option<usize>,
    spills: bool,
}

impl Heat {
    fn of(c: &CombatantView) -> Heat {
        let draws = open_on(&c.statuses) == Some(Watch::Inhale);
        Heat {
            built: built_on(&c.statuses),
            cracks: cracks_on(&c.statuses),
            climb: draws.then(|| ring_on(&c.statuses)),
            spills: draws && c.statuses.iter().any(|s| s == HOLD_TOKEN),
        }
    }

    /// 0..1 for a ring, counted from the tail.
    fn on(&self, ring: usize) -> f32 {
        match self.climb {
            Some(at) => (1.2 - ring.abs_diff(at) as f32 * 0.33).clamp(0.05, 1.0),
            None if ring <= self.built * RINGS_A_STEP => 0.95,
            None => 0.05,
        }
    }

    fn broken(&self, ring: usize) -> bool {
        CRACKED_RINGS[..self.cracks.min(CRACKED_RINGS.len())].contains(&ring)
    }
}

fn fire(t: f32) -> [f32; 3] {
    FIRE[((t.clamp(0.0, 0.999)) * FIRE.len() as f32) as usize]
}

fn lit(px: [u8; 4], map: [u8; 4], heat: &Heat) -> [u8; 4] {
    let (ring, what, own) = (usize::from(map[0]), map[1], f32::from(map[2]) / 255.0);
    if ring == 0 || px[3] == 0 {
        return px;
    }
    let (on, broken) = (heat.on(ring), heat.broken(ring));
    let rgb = match what {
        PATCH | SPLIT if broken => {
            let pours = heat.spills && heat.climb == Some(ring);
            fire(0.34 + own + if pours { 0.45 } else if heat.climb.is_some() { 0.35 * on } else { 0.0 })
        }
        SEAM | SPLIT => fire(on * 0.72 + own),
        THROAT => fire(own * (0.55 + 0.5 * on)),
        _ => [f32::from(px[0]) + 40.0 * on, f32::from(px[1]) + 4.0 * on, f32::from(px[2]) - 4.0 * on],
    };
    let [r, g, b] = rgb.map(|v| v.clamp(0.0, 255.0) as u8);
    [r, g, b, px[3]]
}

fn painted(art: &Image, map: &Image, heat: &Heat) -> Option<Image> {
    let (mut data, map) = (art.data.clone()?, map.data.as_ref()?);
    if data.len() != map.len() {
        return None;
    }
    for (p, m) in data.as_chunks_mut::<4>().0.iter_mut().zip(map.as_chunks::<4>().0) {
        *p = lit(*p, *m, heat);
    }
    let what = &art.texture_descriptor;
    let mut out = Image::new(what.size, what.dimension, data, what.format, RenderAssetUsages::default());
    out.sampler = art.sampler.clone();
    Some(out)
}

fn map_of(picture: &str) -> Option<String> {
    let cut = picture.find("/rotations/").or_else(|| picture.find("/animations/"))?;
    Some(format!("{}/maps{}", &picture[..cut], &picture[cut..]))
}

#[derive(Resource, Default)]
pub(crate) struct Rings {
    heat: Heat,
    maps: HashMap<AssetId<Image>, Handle<Image>>,
    done: HashMap<AssetId<Image>, Handle<Image>>,
    /// What each clip showed last, worn until all of it is lit again.
    worn: HashMap<(&'static str, AssetId<Image>), Vec<Handle<Image>>>,
}

impl Rings {
    fn of(&mut self, server: &AssetServer, images: &mut Assets<Image>, frame: &Handle<Image>, left: &mut usize) -> Option<Handle<Image>> {
        if let Some(done) = self.done.get(&frame.id()) {
            return Some(done.clone());
        }
        let map = self.maps.entry(frame.id()).or_insert_with(|| {
            let at = frame.path().and_then(|p| map_of(&p.to_string()));
            at.map(|p| server.load(p)).unwrap_or_default()
        });
        if *left == 0 {
            return None;
        }
        let new = painted(images.get(frame)?, images.get(&*map)?, &self.heat)?;
        *left -= 1;
        let new = images.add(new);
        self.done.insert(frame.id(), new.clone());
        Some(new)
    }

    fn clip(&mut self, server: &AssetServer, images: &mut Assets<Image>, name: &'static str, cold: &[Handle<Image>], left: &mut usize) -> Vec<Handle<Image>> {
        let Some(first) = cold.first() else { return Vec::new() };
        let key = (name, first.id());
        let new: Vec<_> = cold.iter().map_while(|f| self.of(server, images, f, left)).collect();
        if new.len() == cold.len() {
            self.worn.insert(key, new.clone());
            return new;
        }
        self.worn.get(&key).cloned().unwrap_or_else(|| cold.to_vec())
    }
}

/// Down in the floor, all there is to see is the hole; to strike it comes up out of it.
const POPS_UP: [usize; 8] = [4, 5, 6, 6, 6, 5, 4, 3];
const HOLE: usize = 3;

/// Its pictures as it is now, for a boss whose rings heat.
pub(crate) fn heated(
    rings: &mut Rings,
    server: &AssetServer,
    images: &mut Assets<Image>,
    c: &CombatantView,
    sinks: Option<&[Handle<Image>]>,
    still: &mut Handle<Image>,
    clips: &mut Clips,
) {
    let heat = Heat::of(c);
    if rings.heat != heat {
        rings.heat = heat;
        rings.done.clear();
    }
    if let Some(sinks) = sinks.filter(|_| open_on(&c.statuses) == Some(Watch::Under)) {
        *still = sinks[HOLE].clone();
        clips.iter_mut().for_each(|clip| clip.1 = POPS_UP.iter().map(|f| sinks[*f].clone()).collect());
    }
    let mut left = AT_ONCE;
    *still = rings.clip(server, images, "still", std::slice::from_ref(still), &mut left).remove(0);
    for (name, clip) in clips {
        *clip = rings.clip(server, images, name, clip, &mut left);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(path: &str) -> Vec<[u8; 4]> {
        let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/bosses").join(path);
        let kind = bevy::image::ImageType::Extension("png");
        let art = Image::from_buffer(&std::fs::read(at).unwrap(), kind, default(), true, default(), default()).unwrap();
        art.data.unwrap().as_chunks::<4>().0.to_vec()
    }

    fn bright(heat: Heat, look: &str) -> usize {
        let (art, map) = (png(&format!("{look}/rotations/south.png")), png(&map_of(&format!("{look}/rotations/south.png")).unwrap()));
        art.iter().zip(&map).filter(|(p, m)| m[0] > 0 && m[1] != THROAT && lit(**p, **m, &heat)[1] > 160).count()
    }

    #[test]
    fn each_step_of_heat_and_each_broken_ring_shows_on_it() {
        let look = "ashenleviathan";
        let hot: Vec<_> = (0..=5).map(|built| bright(Heat { built, ..default() }, look)).collect();
        assert!(hot.windows(2).all(|w| w[1] > w[0] + 60), "{hot:?}");
        let open: Vec<_> = (0..=4).map(|cracks| bright(Heat { cracks, ..default() }, look)).collect();
        assert!(open.windows(2).all(|w| w[1] > w[0] + 60), "{open:?}");
    }

    #[test]
    fn a_ring_the_fire_is_pouring_from_is_the_brightest_thing_on_it() {
        let at = |spills| Heat { cracks: 1, climb: Some(CRACKED_RINGS[0]), spills, ..default() };
        let look = "ashenleviathan_drawing";
        let (art, map) = (png(&format!("{look}/rotations/south.png")), png(&format!("{look}/maps/rotations/south.png")));
        let light = |heat: Heat| art.iter().zip(&map).map(|(p, m)| u64::from(lit(*p, *m, &heat)[1])).sum::<u64>();
        assert!(light(at(true)) > light(at(false)));
    }

    #[test]
    fn every_picture_it_wears_has_its_map() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/bosses");
        for look in ["ashenleviathan", "ashenleviathan_risen", "ashenleviathan_drawing"] {
            for clip in ["attack", "cinder_charge"] {
                for f in 0..8 {
                    let map = map_of(&format!("{look}/animations/{clip}/south/frame_{f:03}.png")).unwrap();
                    assert!(root.join(&map).is_file(), "{map}");
                }
            }
        }
    }
}

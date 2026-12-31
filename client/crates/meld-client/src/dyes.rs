//! A hero's own colors (UX-47): the clothes and the skin of a class's art, repainted a frame at
//! a time as each is first shown. Which pixels are cloth, trim and skin is told by their color,
//! class by class ([`WEAVES`]), and then by what is around them, so an eye the color of a coat
//! stays an eye ([`Weave::sort`]). Each keeps its place from dark to light, so the shading stays.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use bevy::asset::{AssetHandleProvider, RenderAssetUsages};
use bevy::prelude::*;
use bevy::render::render_resource::{TextureDimension, TextureFormat};
use meld_proto::styles::HeroLook;

/// Dark, middle and light.
type Ramp = [u32; 3];

/// What each style colors a hero: the cloth, and the trim on it.
const DYES: &[(&str, Ramp, Ramp)] = &[
    ("drowned_temple", [0x0c2f38, 0x1f7f78, 0x8fe0c0], [0x5a3a18, 0xb07a34, 0xf0cc78]),
    ("overgrown_ruin", [0x1f3018, 0x57862c, 0xb8d468], [0x4a3a28, 0x94744a, 0xdcc490]),
    ("buried_tomb", [0x141f58, 0x2c50b4, 0x82b0f0], [0x6a4210, 0xd09a34, 0xffe490]),
    ("ice_cave", [0x2c4a78, 0x7cb4dc, 0xeafaff], [0x3a4a78, 0x8098d0, 0xdce8ff]),
    ("lava_cave", [0x150e12, 0x40303a, 0x806468], [0x8a1c08, 0xf0601a, 0xffd060]),
    ("swamp", [0x2a2614, 0x6a6230, 0xb4aa62], [0x46520c, 0xa2bc22, 0xecf87c]),
    ("hollow_tree", [0x4a1c0c, 0xb0561c, 0xf4a848], [0x3a200e, 0x7a4a26, 0xc89058]),
    ("bone_hive", [0x2c1238, 0x6a3a80, 0xb888c8], [0x7a3c08, 0xd88c18, 0xffd860]),
    ("panopticon", [0x4c463c, 0xa89c84, 0xf6f0dc], [0x70500c, 0xd8a428, 0xfff0a0]),
    ("machine_works", [0x1c2428, 0x4c5c64, 0xa0b4bc], [0x0c4a54, 0x28a8b4, 0xa8f4f4]),
    ("velvet_hall", [0x3c0618, 0xa01c44, 0xf07890], [0x806858, 0xd4bca8, 0xfff4ea]),
    ("termina", [0x0e1226, 0x2c3c68, 0x7c98c4], [0x6a3c10, 0xcc8c30, 0xffe08c]),
    ("nestiph", [0x6c5468, 0xc49cb0, 0xfce4ec], [0x2c4c14, 0x74a428, 0xd0f478]),
    ("slake", [0x30060c, 0x7c1420, 0xcc4848], [0x7a5008, 0xe0a820, 0xfff4a0]),
    ("ometus", [0x2c2c30, 0x787878, 0xdcdcd4], [0x101014, 0x34343c, 0x787884]),
    ("allfather", [0x0c4020, 0x2a8c48, 0x8cd870], [0x8a5c08, 0xecb020, 0xfff8a0]),
];

const TONES: &[(&str, Ramp)] = &[
    ("fair", [0x8c4a48, 0xe0a088, 0xffe0cc]),
    ("tan", [0x6e3424, 0xc08452, 0xf0c48c]),
    ("olive", [0x5c3c24, 0xa87c4c, 0xdcb880]),
    ("brown", [0x4a2218, 0x935834, 0xcc9060]),
    ("deep", [0x341610, 0x6c3c24, 0xa4683e]),
    ("ebony", [0x20100e, 0x482a20, 0x7c5038]),
    ("dark_red", [0x300a10, 0x7c1e22, 0xc04c40]),
    ("deep_blue", [0x0c1638, 0x243c80, 0x5078bc]),
    ("deep_purple", [0x1e0e38, 0x4c2a78, 0x8658b0]),
    ("dark_green", [0x0c2416, 0x28563a, 0x5c9058]),
];

/// Colors, as degrees round the wheel (wrapping if the first is the greater), saturation and
/// value, each from and to.
type Patch = [f32; 6];

struct Stuff {
    is: &'static [Patch],
    /// How light its darkest and its lightest pixels are.
    from: f32,
    to: f32,
}

struct Weave {
    class: &'static str,
    skin: Stuff,
    cloth: Stuff,
    trim: Stuff,
    /// This many rows from the top of the cloth, what looks like this is really hair or a mask.
    crown: (usize, Kind),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Skin,
    Cloth,
    Trim,
    /// Trim in the crown: left alone, unless it turns out to be a lit cheek.
    Gilt,
}

const fn stuff(is: &'static [Patch], from: f32, to: f32) -> Stuff {
    Stuff { is, from, to }
}

const WEAVES: &[Weave] = &[
    Weave {
        class: "explorer",
        skin: stuff(&[[8.0, 27.0, 0.38, 0.58, 0.66, 1.0], [2.0, 10.0, 0.54, 0.61, 0.5, 0.66]], 0.30, 0.81),
        cloth: stuff(&[[140.0, 215.0, 0.2, 1.0, 0.1, 0.9]], 0.11, 0.44),
        trim: stuff(&[[44.0, 80.0, 0.4, 1.0, 0.1, 1.0]], 0.22, 0.53),
        crown: (0, Kind::Cloth),
    },
    // Bare to the waist, so it is the hair and the loincloth that take the color.
    Weave {
        class: "hunter",
        skin: stuff(
            &[
                [15.0, 27.0, 0.40, 0.585, 0.70, 1.0],
                [4.0, 14.0, 0.55, 0.625, 0.54, 0.70],
                [350.0, 8.0, 0.53, 0.64, 0.42, 0.57],
                [38.0, 40.0, 0.45, 0.66, 0.92, 1.0],
            ],
            0.26,
            0.79,
        ),
        cloth: stuff(&[[150.0, 205.0, 0.36, 1.0, 0.1, 0.95], [262.0, 335.0, 0.36, 1.0, 0.12, 0.95]], 0.19, 0.55),
        trim: stuff(&[[340.0, 15.0, 0.2, 0.46, 0.12, 0.32], [18.0, 26.0, 0.5, 0.56, 0.34, 0.42]], 0.10, 0.50),
        crown: (11, Kind::Skin),
    },
    Weave {
        class: "iron_hull",
        skin: stuff(
            &[[15.0, 31.0, 0.36, 0.60, 0.55, 1.0], [8.0, 14.0, 0.58, 0.67, 0.45, 0.68], [4.0, 8.0, 0.62, 0.65, 0.37, 0.41]],
            0.23,
            0.78,
        ),
        cloth: stuff(&[[20.0, 62.0, 0.06, 0.32, 0.18, 1.0]], 0.27, 0.82),
        trim: stuff(&[[340.0, 14.0, 0.70, 1.0, 0.15, 1.0]], 0.06, 0.28),
        crown: (12, Kind::Cloth),
    },
    Weave {
        class: "keeper",
        skin: stuff(&[[17.0, 26.0, 0.44, 0.57, 0.74, 1.0], [14.0, 18.0, 0.60, 0.63, 0.58, 0.70]], 0.40, 0.76),
        cloth: stuff(&[[56.0, 130.0, 0.25, 1.0, 0.1, 0.9]], 0.14, 0.49),
        trim: stuff(&[[36.0, 56.0, 0.0, 0.36, 0.45, 1.0]], 0.61, 0.83),
        crown: (0, Kind::Cloth),
    },
    // Lacquered plate, and the tabard for its trim.
    Weave {
        class: "phoenix_guard",
        skin: stuff(&[[14.0, 26.0, 0.42, 0.49, 0.45, 0.90], [7.0, 12.0, 0.42, 0.44, 0.39, 0.48]], 0.30, 0.64),
        cloth: stuff(&[[185.0, 245.0, 0.1, 1.0, 0.12, 1.0]], 0.09, 0.76),
        trim: stuff(&[[320.0, 12.0, 0.2, 0.6, 0.12, 0.7]], 0.16, 0.34),
        crown: (0, Kind::Cloth),
    },
    Weave {
        class: "psyker",
        skin: stuff(&[[10.0, 28.0, 0.40, 0.44, 0.8, 1.0], [356.0, 360.0, 0.37, 0.39, 0.67, 0.70]], 0.45, 0.80),
        cloth: stuff(&[[228.0, 300.0, 0.3, 1.0, 0.1, 0.75]], 0.09, 0.48),
        trim: stuff(&[[18.0, 48.0, 0.4, 1.0, 0.3, 1.0]], 0.51, 0.82),
        crown: (27, Kind::Trim),
    },
    Weave {
        class: "resonant",
        skin: stuff(&[[8.0, 27.0, 0.35, 0.47, 0.72, 1.0], [4.0, 8.0, 0.44, 0.48, 0.6, 0.68]], 0.45, 0.76),
        cloth: stuff(&[[60.0, 170.0, 0.0, 0.36, 0.2, 1.0], [170.0, 225.0, 0.0, 0.36, 0.2, 0.92]], 0.35, 0.89),
        trim: stuff(&[[28.0, 52.0, 0.45, 1.0, 0.25, 1.0]], 0.27, 0.78),
        crown: (0, Kind::Cloth),
    },
    // The plate is left alone, so the crest shows on it in any color.
    Weave {
        class: "rift_knight",
        skin: stuff(&[[13.0, 24.0, 0.47, 0.58, 0.76, 1.0], [0.0, 13.0, 0.56, 0.605, 0.42, 0.72]], 0.25, 0.73),
        cloth: stuff(
            &[[28.0, 60.0, 0.2, 0.55, 0.12, 0.85], [335.0, 30.0, 0.2, 0.305, 0.22, 0.5], [246.0, 300.0, 0.40, 1.0, 0.5, 1.0]],
            0.19,
            0.62,
        ),
        trim: stuff(&[[246.0, 300.0, 0.40, 1.0, 0.12, 0.5]], 0.10, 0.34),
        crown: (0, Kind::Cloth),
    },
    Weave {
        class: "shifter",
        skin: stuff(&[[10.0, 24.0, 0.42, 0.56, 0.60, 1.0]], 0.42, 0.76),
        cloth: stuff(&[[165.0, 225.0, 0.3, 1.0, 0.1, 0.70]], 0.13, 0.50),
        trim: stuff(&[[0.0, 30.0, 0.3, 1.0, 0.12, 0.5]], 0.17, 0.32),
        crown: (26, Kind::Trim),
    },
    // The apron is the very brown of the beard, so it is the steel that is painted.
    Weave {
        class: "smithwright",
        skin: stuff(&[[15.0, 30.0, 0.46, 0.64, 0.74, 1.0], [13.0, 16.0, 0.63, 0.65, 0.64, 0.73]], 0.42, 0.79),
        cloth: stuff(&[[185.0, 245.0, 0.06, 1.0, 0.12, 1.0]], 0.12, 0.89),
        trim: stuff(&[[80.0, 180.0, 0.1, 1.0, 0.1, 0.6]], 0.10, 0.50),
        crown: (0, Kind::Cloth),
    },
];

impl Stuff {
    fn holds(&self, [h, s, v]: [f32; 3]) -> bool {
        self.is.iter().any(|&[from, to, s0, s1, v0, v1]| {
            let round = if from <= to { (from..=to).contains(&h) } else { h >= from || h <= to };
            round && (s0..=s1).contains(&s) && (v0..=v1).contains(&v)
        })
    }

    fn paint(&self, ramp: &Ramp, rgb: [u8; 3]) -> [u8; 3] {
        let [r, g, b] = rgb.map(f32::from);
        let light = (0.299 * r + 0.587 * g + 0.114 * b) / 255.0;
        let t = ((light - self.from) / (self.to - self.from)).clamp(0.0, 1.0) * 2.0;
        let i = usize::from(t >= 1.0);
        let (dark, bright) = (ramp[i].to_be_bytes(), ramp[i + 1].to_be_bytes());
        std::array::from_fn(|c| (f32::from(dark[c + 1]) + (f32::from(bright[c + 1]) - f32::from(dark[c + 1])) * (t - i as f32)).round() as u8)
    }
}

/// The most of one color that can be a detail on a face, and the most that is only a speck.
const DETAIL: usize = 9;
const SPECK: usize = 7;

impl Weave {
    fn stuff(&self, kind: Kind) -> &Stuff {
        match kind {
            Kind::Skin => &self.skin,
            Kind::Cloth => &self.cloth,
            Kind::Trim | Kind::Gilt => &self.trim,
        }
    }

    /// What each pixel of a frame is, and `None` for what no dye touches.
    fn sort(&self, pixels: &[[u8; 4]], wide: usize) -> Vec<Option<Kind>> {
        let mut told: HashMap<[u8; 3], ([f32; 3], Option<Kind>)> = HashMap::new();
        let mut colors = vec![None; pixels.len()];
        let mut kinds = vec![None; pixels.len()];
        for (i, p) in pixels.iter().enumerate().filter(|(_, p)| p[3] > 0) {
            let rgb = [p[0], p[1], p[2]];
            let (color, kind) = *told.entry(rgb).or_insert_with(|| {
                let c = hsv(rgb);
                (c, [Kind::Skin, Kind::Cloth, Kind::Trim].into_iter().find(|k| self.stuff(*k).holds(c)))
            });
            (colors[i], kinds[i]) = (Some(color), kind);
        }
        let (rows, hair) = self.crown;
        let top = kinds.iter().zip(pixels).position(|(k, p)| *k == Some(Kind::Cloth) && p[3] >= 128);
        let crown = top.map_or(0, |i| (i / wide + rows) * wide).min(kinds.len());
        for k in kinds[..crown].iter_mut().filter(|k| **k == Some(hair)) {
            *k = (hair == Kind::Trim).then_some(Kind::Gilt);
        }

        let around = |i: usize| {
            let (x, y) = ((i % wide) as i32, (i / wide) as i32);
            (-1..=1).flat_map(move |dy| (-1..=1).map(move |dx| (dx, dy))).filter(|d| *d != (0, 0)).filter_map(move |(dx, dy)| {
                let (x, y) = (x + dx, y + dy);
                (x >= 0 && y >= 0 && (x as usize) < wide && (y as usize) < pixels.len() / wide).then(|| y as usize * wide + x as usize)
            })
        };
        let skin_by = |kinds: &[Option<Kind>], i: usize| around(i).filter(|j| kinds[*j] == Some(Kind::Skin)).count();

        // A shade of skin the class's list leaves out, with skin all round it.
        for _ in 0..3 {
            let was = kinds.clone();
            for (i, [h, s, v]) in colors.iter().enumerate().filter_map(|(i, c)| Some((i, (*c)?))) {
                let flesh = (h <= 35.0 || h >= 325.0) && (0.3..=0.72).contains(&s) && v >= 0.4;
                let cheek = was[i] == Some(Kind::Gilt) && v >= 0.8;
                if (flesh || cheek) && was[i] != Some(Kind::Skin) && skin_by(&was, i) >= if cheek { 3 } else { 5 } {
                    kinds[i] = Some(Kind::Skin);
                }
            }
        }

        // Eyes, lips, buckles and stray pixels are none of the coat's.
        let was = kinds.clone();
        let mut seen = vec![false; was.len()];
        for i in 0..was.len() {
            let dyed = matches!(was[i], Some(Kind::Cloth | Kind::Trim));
            if dyed && !seen[i] {
                seen[i] = true;
                let mut patch = vec![i];
                let mut at = 0;
                while at < patch.len() {
                    for j in around(patch[at]) {
                        if was[j] == was[i] && !seen[j] {
                            seen[j] = true;
                            patch.push(j);
                        }
                    }
                    at += 1;
                }
                let on_a_face = || patch.iter().flat_map(|q| around(*q)).filter(|j| was[*j] == Some(Kind::Skin)).nth(1).is_some();
                if patch.len() <= SPECK || patch.len() <= DETAIL && on_a_face() {
                    patch.iter().for_each(|q| kinds[*q] = None);
                }
            }
            if dyed && skin_by(&was, i) >= 4 {
                kinds[i] = None;
            }
        }
        kinds
    }
}

/// A class in colors that are not the ones it was drawn in: where each is in its list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Dyed {
    weave: usize,
    dye: Option<usize>,
    tone: Option<usize>,
}

impl Dyed {
    /// `None` for a hero who is to look as they were drawn.
    pub fn of(class: &str, look: &HeroLook) -> Option<Dyed> {
        let weave = WEAVES.iter().position(|w| w.class == class)?;
        let dye = DYES.iter().position(|d| d.0 == look.colors);
        let tone = TONES.iter().position(|t| t.0 == look.skin);
        (dye.is_some() || tone.is_some()).then_some(Dyed { weave, dye, tone })
    }

    fn paint(self, art: &Image) -> Option<Image> {
        if art.texture_descriptor.format != TextureFormat::Rgba8UnormSrgb {
            return None;
        }
        let weave = &WEAVES[self.weave];
        let mut data = art.data.clone()?;
        let pixels = data.as_chunks_mut::<4>().0;
        let kinds = weave.sort(pixels, art.width() as usize);
        for (p, kind) in pixels.iter_mut().zip(kinds) {
            let ramp = match kind {
                Some(Kind::Skin) => self.tone.map(|t| &TONES[t].1),
                Some(Kind::Cloth) => self.dye.map(|d| &DYES[d].1),
                Some(Kind::Trim) => self.dye.map(|d| &DYES[d].2),
                Some(Kind::Gilt) | None => None,
            };
            if let (Some(ramp), Some(kind)) = (ramp, kind) {
                let is = weave.stuff(kind).paint(ramp, [p[0], p[1], p[2]]);
                p[..3].copy_from_slice(&is);
            }
        }
        let size = art.texture_descriptor.size;
        // Kept readable: a hero's soul is made from whatever frame they fell in (`graves`).
        let mut out = Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
        out.sampler = art.sampler.clone();
        Some(out)
    }
}

/// Hue in degrees, saturation and value.
pub(crate) fn hsv(rgb: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|c| f32::from(c) / 255.0);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let span = most - least;
    if span <= 0.0 {
        return [0.0, 0.0, most];
    }
    let sixth = if most == r {
        ((g - b) / span).rem_euclid(6.0)
    } else if most == g {
        (b - r) / span + 2.0
    } else {
        (r - g) / span + 4.0
    };
    [sixth * 60.0, span / most, most]
}

/// More than any one place shows, at 135 KB each.
const MOST: usize = 512;

/// Every frame dyed so far. Asking for one gives its handle at once, and [`work_the_vat`] paints
/// it before the frame is drawn, so a menu can ask as easily as a body can.
#[derive(Resource, Clone)]
pub struct DyeVat {
    handles: AssetHandleProvider,
    dyed: Arc<Mutex<Shelf>>,
}

#[derive(Default)]
struct Shelf {
    made: HashMap<(AssetId<Image>, Dyed), Handle<Image>>,
    waiting: Vec<(Handle<Image>, Dyed, Handle<Image>)>,
}

impl FromWorld for DyeVat {
    fn from_world(world: &mut World) -> Self {
        DyeVat { handles: world.resource::<Assets<Image>>().get_handle_provider(), dyed: Arc::default() }
    }
}

impl DyeVat {
    pub fn of(&self, art: &Handle<Image>, dyed: Option<Dyed>) -> Handle<Image> {
        let Some(dyed) = dyed else { return art.clone() };
        let mut shelf = self.dyed.lock().expect("dye vat");
        if let Some(made) = shelf.made.get(&(art.id(), dyed)) {
            return made.clone();
        }
        if shelf.made.len() >= MOST {
            shelf.made.clear();
        }
        let handle = self.handles.reserve_handle().typed::<Image>();
        shelf.made.insert((art.id(), dyed), handle.clone());
        shelf.waiting.push((art.clone(), dyed, handle.clone()));
        handle
    }
}

/// Paint whatever has been asked for and has loaded.
pub fn work_the_vat(vat: Res<DyeVat>, mut images: ResMut<Assets<Image>>) {
    let mut shelf = vat.dyed.lock().expect("dye vat");
    shelf.waiting.retain(|(art, dyed, handle)| {
        let Some(art) = images.get(art) else { return true };
        let painted = dyed.paint(art).unwrap_or_else(|| art.clone());
        images.insert(handle.id(), painted).is_err()
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use meld_proto::styles::{AS_DRAWN, FIRST, SKINS, STYLES};

    fn art(class: &str, file: &str) -> Image {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/characters").join(class).join(file);
        let kind = bevy::image::ImageType::Extension("png");
        Image::from_buffer(&std::fs::read(path).unwrap(), kind, default(), true, default(), default()).unwrap()
    }

    fn look(colors: &str, skin: &str) -> HeroLook {
        HeroLook { colors: colors.into(), skin: skin.into() }
    }

    fn changed(a: &Image, b: &Image) -> f32 {
        let (a, b) = (a.data.as_ref().unwrap().as_chunks::<4>().0, b.data.as_ref().unwrap().as_chunks::<4>().0);
        assert!(a.iter().zip(b).all(|(a, b)| a[3] == b[3]), "it changed shape");
        let solid = a.iter().filter(|p| p[3] >= 128 && p[..3].iter().any(|c| *c > 30)).count();
        a.iter().zip(b).filter(|(a, b)| a != b).count() as f32 / solid as f32
    }

    #[test]
    fn every_style_and_every_skin_has_its_colors() {
        let styles: Vec<&str> = STYLES.iter().map(|s| s.key).filter(|k| *k != FIRST).collect();
        assert_eq!(DYES.iter().map(|d| d.0).collect::<Vec<_>>(), styles);
        let skins: Vec<&str> = SKINS.iter().map(|s| s.0).filter(|k| *k != AS_DRAWN).collect();
        assert_eq!(TONES.iter().map(|t| t.0).collect::<Vec<_>>(), skins);
    }

    /// Seen from the front, where you choose it, and from behind, where you fight.
    #[test]
    fn every_class_takes_every_dye_and_keeps_its_own_face() {
        for class in std::fs::read_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/characters")).unwrap() {
            let class = class.unwrap().file_name().into_string().unwrap();
            for side in ["south", "north"] {
                let art = art(&class, &format!("rotations/{side}.png"));
                for (key, ..) in DYES {
                    let share = changed(&art, &Dyed::of(&class, &look(key, AS_DRAWN)).unwrap().paint(&art).unwrap());
                    assert!((0.10..0.96).contains(&share), "{class} {side} in {key}: {share}");
                }
            }
        }
    }

    #[test]
    fn a_skin_changes_skin_and_leaves_the_clothes() {
        for weave in WEAVES {
            let art = art(weave.class, "rotations/south.png");
            for (key, _) in TONES {
                let share = changed(&art, &Dyed::of(weave.class, &look(FIRST, key)).unwrap().paint(&art).unwrap());
                // A visor shows very little of a face; a Hunter has no shirt.
                assert!((0.005..0.45).contains(&share), "{} in {key}: {share}", weave.class);
            }
        }
    }

    /// Eyes the color of a coat, hair the color of a belt, a mask the color of a hem.
    #[test]
    fn no_dye_reaches_a_face() {
        for (class, side) in WEAVES.iter().flat_map(|w| ["south", "south-east", "south-west"].map(|s| (w.class, s))) {
            let art = art(class, &format!("rotations/{side}.png"));
            let weave = WEAVES.iter().find(|w| w.class == class).unwrap();
            let pixels = art.data.as_ref().unwrap().as_chunks::<4>().0;
            let wide = art.width() as usize;
            let kinds = weave.sort(pixels, wide);
            let head = pixels.iter().position(|p| p[3] >= 128).unwrap() / wide;
            let mut on_the_face = Vec::new();
            for (i, _) in kinds.iter().enumerate().filter(|(_, k)| matches!(k, Some(Kind::Cloth | Kind::Trim))) {
                let (x, y) = (i % wide, i / wide);
                let skin = |x: usize, y: usize| kinds[y * wide + x] == Some(Kind::Skin);
                let inside = y < head + 22 && (1..3).any(|d| skin(x - d, y)) && (1..3).any(|d| skin(x + d, y)) && (1..3).any(|d| skin(x, y + d));
                if inside {
                    on_the_face.push((x, y));
                }
            }
            // The point of a hood may come down between the brows.
            assert!(on_the_face.len() < 2, "{class} {side} at {on_the_face:?}");
        }
    }

    #[test]
    fn a_hero_left_as_drawn_costs_nothing() {
        assert_eq!(Dyed::of("hunter", &HeroLook::default()), None);
        assert_eq!(Dyed::of("nobody", &look("swamp", "tan")), None);
        assert_eq!(Dyed::of("hunter", &look("gone", "gone")), None);
    }

    #[test]
    fn a_frame_is_dyed_once_and_only_when_its_art_has_loaded() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>().init_resource::<DyeVat>().add_systems(Update, work_the_vat);
        let source = app.world().resource::<Assets<Image>>().reserve_handle();
        let dyed = Dyed::of("shifter", &look("lava_cave", "deep"));
        let ask = |app: &App| app.world().resource::<DyeVat>().of(&source, dyed);
        let made = ask(&app);
        app.update();
        assert!(app.world().resource::<Assets<Image>>().get(&made).is_none());
        app.world_mut().resource_mut::<Assets<Image>>().insert(source.id(), art("shifter", "rotations/south.png")).unwrap();
        app.update();
        assert!(app.world().resource::<Assets<Image>>().get(&made).is_some());
        assert_eq!(ask(&app), made);
        assert_eq!(app.world().resource::<DyeVat>().of(&source, None), source);
    }
}

//! Guild flags drawn from their six letters (SOC-2, `meld_proto::flags`), in the menus' grain.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use meld_proto::flags::{Flag, Part, COLORS, EMBLEMS};

const WIDE: usize = 17;
const HIGH: usize = 21;
/// How far in from the left and the top the emblem's own square starts, and its side.
const EMBLEM_AT: usize = 3;
const EMBLEM: usize = 11;

type Rgb = (u8, u8, u8);

const INK: Rgb = (20, 13, 18);

#[derive(Component, Clone, Copy)]
struct Flown(Flag);

/// A flag at `grain` screen pixels to one of its own.
pub(crate) fn flag(f: Flag, grain: f32) -> impl Bundle {
    (
        Flown(f),
        ImageNode { color: Color::NONE, image_mode: NodeImageMode::Stretch, ..default() },
        Node { width: Val::Px(WIDE as f32 * grain), height: Val::Px(HIGH as f32 * grain), flex_shrink: 0.0, ..default() },
    )
}

/// A flag as big as whole pixels let it be in a square `side` across.
pub(crate) fn flag_within(f: Flag, side: f32) -> impl Bundle {
    flag(f, (side / WIDE.max(HIGH) as f32).floor().max(1.0))
}

/// In `PostUpdate`, so a flag has its picture in the frame its panel is built.
fn hoist(
    mut drawn: Local<HashMap<Flag, Handle<Image>>>,
    mut images: ResMut<Assets<Image>>,
    mut new: Query<(&Flown, &mut ImageNode), Added<Flown>>,
) {
    for (f, mut node) in &mut new {
        node.image = drawn.entry(f.0).or_insert_with(|| images.add(picture(f.0))).clone();
        node.color = Color::WHITE;
    }
}

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(PostUpdate, hoist.before(bevy::ui::UiSystems::Prepare));
}

fn picture(f: Flag) -> Image {
    let data = draw(f).into_iter().flatten().flat_map(|c| c.map_or([0; 4], |(r, g, b)| [r, g, b, 255])).collect();
    let size = Extent3d { width: WIDE as u32, height: HIGH as u32, depth_or_array_layers: 1 };
    let mut image = Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    image.sampler = ImageSampler::nearest();
    image
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let one = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
    (one(a.0, b.0), one(a.1, b.1), one(a.2, b.2))
}

fn darker(c: Rgb, t: f32) -> Rgb {
    mix(c, (24, 12, 34), t)
}

fn lighter(c: Rgb, t: f32) -> Rgb {
    mix(c, (255, 240, 205), t)
}

/// How far down the cloth hangs at column `x`.
fn hem(shape: usize, x: usize) -> usize {
    let off = x.abs_diff(WIDE / 2);
    match shape {
        1 => HIGH - 5 + off / 2,
        2 => HIGH - off * 3 / 4,
        3 => HIGH - usize::from(x.is_multiple_of(4)) * 2,
        _ => HIGH - 1,
    }
}

/// Whether the second cloth shows at a point.
fn second(pattern: usize, x: i32, y: i32) -> bool {
    let (w, h) = (WIDE as i32, HIGH as i32 - 3);
    let mid = (x - w / 2).abs();
    let down = y * w / h;
    match pattern {
        1 => x > w / 2,
        2 => y > h / 2,
        3 => (x > w / 2) != (y > h / 2),
        4 => x > down,
        5 => (y - mid - 3).rem_euclid(h) < 5,
        6 => mid <= 1 || (y - 8).abs() <= 1,
        7 => (x - down).abs() <= 1 || (w - 1 - x - down).abs() <= 1,
        8 => (x - 1) / 3 % 2 == 1,
        9 => mid <= 3,
        10 => ((x - 1) / 3 + (y - 1) / 3) % 2 == 1,
        11 => x <= 2 || x >= w - 3 || y <= 2 || y >= h - 1,
        _ => false,
    }
}

fn draw(f: Flag) -> Vec<Vec<Option<Rgb>>> {
    let (shape, pattern) = (f.part(Part::Shape), f.part(Part::Pattern));
    let [cloth, two, ink] = [Part::Cloth, Part::Second, Part::Ink].map(|p| COLORS[f.part(p)]);
    let around = |x: i32, y: i32| [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)];
    let on = |x: i32, y: i32| (0..WIDE as i32).contains(&x) && y >= 0 && (y as usize) < hem(shape, x as usize);
    let edge = |x: i32, y: i32| around(x, y).iter().any(|(x, y)| !on(*x, *y));
    let art = EMBLEM_ART[f.part(Part::Emblem)];
    let mark = |x: i32, y: i32| {
        let at = |v: i32| usize::try_from(v - EMBLEM_AT as i32).ok();
        match art.get(at(y)?)?.as_bytes().get(at(x)?)? {
            b'+' => Some(lighter(ink, 0.42)),
            b'#' => Some(ink),
            b'-' => Some(darker(ink, 0.38)),
            _ => None,
        }
    };
    let dot = |x: i32, y: i32| {
        if !on(x, y) {
            return None;
        }
        if edge(x, y) {
            return Some(INK);
        }
        let base = if second(pattern, x, y) { two } else { cloth };
        if let Some(c) = mark(x, y) {
            return Some(c);
        }
        if around(x, y).iter().any(|(x, y)| mark(*x, *y).is_some()) {
            return Some(darker(base, 0.72));
        }
        Some(match x {
            3 | 4 | 10 | 11 => lighter(base, 0.14),
            7 | 8 | 14 | 15 => darker(base, 0.16),
            _ => base,
        })
    };
    (0..HIGH as i32).map(|y| (0..WIDE as i32).map(|x| dot(x, y)).collect()).collect()
}

/// `+` lit, `#` plain, `-` shaded, in the order of `meld_proto::flags::EMBLEMS`.
#[rustfmt::skip]
const EMBLEM_ART: [[&str; EMBLEM]; EMBLEMS.len()] = [
    [""; EMBLEM],
    [
        ".....+.....",
        "....+#-....",
        "....+#-....",
        "....+#-....",
        "....+#-....",
        "....+#-....",
        "....+#-....",
        "..+#####-..",
        ".....#.....",
        ".....#.....",
        "....+#-....",
    ],
    [
        "...++#.....",
        "..+###.#...",
        ".+######...",
        ".+######-..",
        ".+####-#...",
        "..##--.#...",
        "...-...#...",
        ".......#...",
        ".......#...",
        ".......#...",
        ".......-...",
    ],
    [
        "..++++++#..",
        ".+#######-.",
        ".+#######-.",
        ".########-.",
        "..---#---..",
        ".....#.....",
        ".....#.....",
        ".....#.....",
        ".....#.....",
        ".....#.....",
        ".....-.....",
    ],
    [
        "...+##.....",
        "...-.+#....",
        "...-..+#...",
        "...-...#...",
        ".+.-...+#..",
        "+########--",
        ".+.-...##..",
        "...-...#...",
        "...-..##...",
        "...-.##....",
        "...##-.....",
    ],
    [
        ".+++++++#..",
        ".+#######-.",
        ".+##+-###-.",
        ".+##+-###-.",
        ".+#+++--#-.",
        ".+##+-###-.",
        ".+##+-###-.",
        "..+#+-##-..",
        "..+#####-..",
        "...+###-...",
        ".....#.....",
    ],
    [
        "...........",
        "+....+....+",
        "#...+#-...#",
        "#+..+#-..+#",
        "+#+.###.+#-",
        "+##+###+##-",
        "+#########-",
        "+#########-",
        "...........",
        "+#########-",
        "-----------",
    ],
    [
        "....+##....",
        "...+...-...",
        "...+...-...",
        "..+#####-..",
        "...+...-...",
        "..+..+..-..",
        "..+.+#+.-..",
        "..+.+#+.-..",
        "..+..#..-..",
        "..+#####-..",
        ".+#######-.",
    ],
    [
        "....+##....",
        "....+.-....",
        "....+##....",
        ".....#.....",
        "..+#####-..",
        ".....#.....",
        ".....#.....",
        "+....#....+",
        "##...#...#-",
        ".+#..#..#-.",
        "...+###-...",
    ],
    [
        "....+##....",
        "...+###-...",
        ".++.###.##.",
        "+####-####-",
        "+###---###-",
        ".+#-----#-.",
        "+###---###-",
        "+####-####-",
        ".##.###.--.",
        "...+###-...",
        "....##-....",
    ],
    [
        "....+##....",
        "..+++###...",
        ".++#####-..",
        ".+######--.",
        "+#######--.",
        "+######---.",
        ".#####---..",
        "...-#--....",
        "....#-.....",
        "....#-.....",
        "...##--....",
    ],
    [
        ".....+.....",
        ".+...#...+.",
        "..#.....#..",
        "....++#....",
        "...+###-...",
        "+#.+###-.#-",
        "...+###-...",
        "....#--....",
        "..#.....-..",
        ".#...#...-.",
        ".....-.....",
    ],
    [
        "....+++#...",
        "..+##......",
        ".+##.......",
        ".+#........",
        "+##........",
        "+##........",
        "+##........",
        ".###......-",
        ".+###...#-.",
        "..+#####-..",
        "....##-....",
    ],
    [
        ".....+.....",
        ".....#.....",
        "....+#-....",
        "....+#-....",
        "+++++###---",
        ".+#######-.",
        "..+#####-..",
        "...+###-...",
        "..+##.#--..",
        "..+#...--..",
        ".+.......-.",
    ],
    [
        "...........",
        "...++++#...",
        ".++.....##.",
        "+...+##...-",
        "+..+##--..-",
        "#..+#+--..-",
        "+..+##--..-",
        "+...#--...-",
        ".##.....--.",
        "...##---...",
        "...........",
    ],
    [
        "...+++#....",
        "..+#..#-...",
        "..+....-...",
        "..+#..#-...",
        "...+##-....",
        "....+#.....",
        "....+#.....",
        "....+#.....",
        "....+##-...",
        "....+#.....",
        "....+##-...",
    ],
    [
        ".+#.+#-.#-.",
        ".+#.+#-.#-.",
        ".+#######-.",
        "..+#####-..",
        "..+##-##-..",
        "..+#---#-..",
        "..+#####-..",
        "..+#####-..",
        "..+##-##-..",
        "..+#---#-..",
        ".+##---##-.",
    ],
    [
        "...........",
        "+#.......#-",
        "+##.....##-",
        "+###.+.###-",
        ".+###+###-.",
        "..+#####-..",
        "...+###-...",
        "....+#-....",
        "...+###-...",
        "..+#.#.#-..",
        "...........",
    ],
    [
        "...........",
        "....+++....",
        "..+++##...+",
        ".++#####.+#",
        "+#-######+#",
        "+#########-",
        "+########--",
        ".#######.#-",
        "..-###-...-",
        "....--.....",
        "...........",
    ],
    [
        ".....+.....",
        "....+#.....",
        "....+##....",
        "..+.+##-...",
        "..+++###-..",
        ".+#######..",
        ".+###+###-.",
        ".+##+++##-.",
        ".+##+++##-.",
        "..##+++#-..",
        "...##+#-...",
    ],
];

#[cfg(test)]
mod tests {
    use super::*;
    use meld_proto::flags::{COLOR_NAMES, PATTERNS, SHAPES};

    #[test]
    fn every_choice_looks_different() {
        let base = Flag::of(1).with(Part::Shape, 0).with(Part::Pattern, 1).with(Part::Emblem, 1);
        for part in Part::ALL {
            let mut seen = Vec::new();
            for i in 0..part.choices().len() {
                let px = draw(base.with(part, i));
                assert!(!seen.contains(&px), "{:?} {}", part, part.choices()[i]);
                seen.push(px);
            }
        }
    }

    #[test]
    fn an_emblem_fits_its_square_and_every_shape() {
        for (name, art) in EMBLEMS.iter().zip(EMBLEM_ART) {
            assert!(art.iter().all(|r| (r.is_empty() || r.len() == EMBLEM) && r.bytes().all(|b| b".+#-".contains(&b))), "{name}");
        }
        for (s, name) in SHAPES.iter().enumerate() {
            for x in EMBLEM_AT..EMBLEM_AT + EMBLEM {
                assert!(hem(s, x) > EMBLEM_AT + EMBLEM, "{name} cuts an emblem at {x}");
            }
        }
    }

    /// `MELD_FLAG_SHEET=<file>.ppm` writes every choice, and some whole flags, as one picture.
    #[test]
    fn a_sheet_of_flags() {
        let Ok(path) = std::env::var("MELD_FLAG_SHEET") else { return };
        let base = Flag::of(4).with(Part::Shape, 0).with(Part::Pattern, 0).with(Part::Cloth, 7).with(Part::Second, 2);
        let mut all: Vec<Flag> = (0..PATTERNS.len()).map(|i| base.with(Part::Pattern, i).with(Part::Emblem, 0)).collect();
        all.extend((0..EMBLEMS.len()).map(|i| base.with(Part::Ink, 10).with(Part::Emblem, i)));
        all.extend((0..SHAPES.len()).map(|i| base.with(Part::Shape, i).with(Part::Emblem, 7).with(Part::Ink, 2)));
        all.extend((0..COLOR_NAMES.len()).map(|i| base.with(Part::Cloth, i).with(Part::Emblem, 0)));
        all.extend((0..24u128).map(|i| Flag::of(i * 991 + 5)));
        let (across, k) = (12, 5);
        let (w, h) = (across * (WIDE + 3) * k, all.len().div_ceil(across) * (HIGH + 3) * k);
        let mut out = format!("P6 {w} {h} 255\n").into_bytes();
        let drawn: Vec<_> = all.into_iter().map(draw).collect();
        for y in 0..h {
            for x in 0..w {
                let (x, y) = (x / k, y / k);
                let f = drawn.get(y / (HIGH + 3) * across + x / (WIDE + 3));
                let c = f.and_then(|f| f.get(y % (HIGH + 3))?.get(x % (WIDE + 3)).copied()?).unwrap_or((96, 88, 92));
                out.extend([c.0, c.1, c.2]);
            }
        }
        std::fs::write(path, out).unwrap();
    }
}

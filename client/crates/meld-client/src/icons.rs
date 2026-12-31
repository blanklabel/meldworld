//! One picture per thing, and one rule for choosing it.
//!
//! **If it stands in the world, show that sprite**: the ore in the menu and the ore in the wall
//! are the same picture. **Otherwise it has a cell on the item sheet**
//! (`client/scripts/make_menu_art.py`), in the same grain. A kind with neither fails a test.

use bevy::prelude::*;

use meld_client::glass;
use meld_proto::styles::HeroLook;
use crate::world_render::{WorldAssets, PROP_KEYS};
use meld_client::net::GearLine;

/// Whose picture each cell of the sheet is, in order. Written by the script that draws it.
const SHEET: &str = include_str!("../assets/ui/items.txt");
const SHEET_ACROSS: usize = 12;
pub(crate) const CELL: f32 = 24.0;

fn cell(kind: &str) -> Option<Rect> {
    let kind = match kind {
        meld_proto::realtime::run::INN_REST => "inn_rest",
        k if meld_proto::keepers::whose_eye(k).is_some() => "elite_eye",
        k => k,
    };
    let i = SHEET.lines().position(|k| k == kind)?;
    let at = Vec2::new((i % SHEET_ACROSS) as f32, (i / SHEET_ACROSS) as f32) * CELL;
    Some(Rect::from_corners(at, at + CELL))
}

/// The picture for a kind of damage.
pub(crate) fn harm(kind: meld_proto::DamageType) -> String {
    format!("harm_{}", kind.to_wire().to_lowercase())
}

/// The prop-sprite key for `kind`, if it stands in the world.
pub(crate) fn sprite_key(kind: &str) -> Option<String> {
    let key = format!("resource_{kind}");
    PROP_KEYS.contains(&key.as_str()).then_some(key)
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Art {
    Item(String),
    Class(String),
    /// One of the player's own heroes: their class, in what they wear.
    Hero(String, HeroLook),
    Creature(String),
    Boss(String),
    Npc(&'static str),
    Flag(meld_proto::flags::Flag),
}

/// Every character stands inside this square of a 184-pixel canvas.
const FIGURE: Rect = Rect { min: Vec2::splat(44.0), max: Vec2::splat(140.0) };

impl Art {
    pub(crate) fn draw(&self, row: &mut ChildSpawnerCommands, wa: Option<&WorldAssets>, side: f32) {
        let south = |f: crate::hd2d::CharacterFrames| f.idle[0].clone();
        let figure = wa.and_then(|w| match self {
            Art::Item(_) | Art::Flag(_) => None,
            Art::Class(k) => Some(w.class_portrait(k)),
            Art::Hero(k, look) => Some(w.hero_portrait(k, look)),
            Art::Creature(k) => w.creature_frames(k, crate::world_render::Rank::Leader, None).map(south),
            Art::Boss(k) => w.boss_frames(k).map(south),
            Art::Npc(k) => w.npc_frames(k).map(south),
        });
        match (self, figure) {
            (Art::Item(kind), _) => spawn_icon(row, wa, kind, side),
            (Art::Flag(f), _) => {
                row.spawn(crate::guild_flags::flag_within(*f, side));
            }
            (_, Some(image)) => {
                row.spawn(figure_node(image, side));
            }
            _ => spawn_icon(row, wa, "ui_skull", side),
        }
    }
}

pub(crate) fn figure_node(image: Handle<Image>, side: f32) -> impl Bundle {
    (
        ImageNode { image, rect: Some(FIGURE), image_mode: NodeImageMode::Stretch, ..default() },
        Node { width: Val::Px(side), height: Val::Px(side), flex_shrink: 0.0, ..default() },
    )
}

/// What picture a piece of gear wears: its weapon family, else what it is worn on.
pub(crate) fn gear_kind(slot: &str, family: &str, weight: &str) -> String {
    if cell(family).is_some() {
        family.to_string()
    } else if slot == "chest" && weight == "robe" {
        "robe".to_string()
    } else {
        slot.to_string()
    }
}

/// What `class` puts in `slot`, for a piece that doesn't say what it is.
pub(crate) fn held_kind<'a>(slot: &'a str, class: &str) -> &'a str {
    match (slot, class) {
        ("main_hand", "explorer") => "sword",
        ("main_hand", "hunter") => "bow",
        ("main_hand", "psyker") => "globe",
        ("main_hand", "resonant" | "keeper") => "staff",
        ("main_hand", "shifter") => "dagger",
        ("main_hand", "rift_knight") => "spear",
        ("main_hand", "iron_hull" | "phoenix_guard") => "gauntlet",
        ("main_hand", "smithwright") => "hammer",
        ("off_hand", "shifter") => "parry_blade",
        ("chest", "psyker" | "resonant" | "keeper" | "iron_hull") => "robe",
        _ => slot,
    }
}

/// A piece's name and picture on a hero of `class`. The starting kit is the same "Novice
/// Blade" for everybody, so it is called and drawn as what that class really holds.
pub(crate) fn piece(g: &GearLine, class: Option<&str>) -> (String, String) {
    let class = class.unwrap_or(&g.class_key);
    let name = meld_proto::equipment::name_the_weapon(&g.name, class, &g.family);
    let kind = gear_kind(&g.slot, &g.family, &g.armor_weight);
    if kind == "gauntlet" && class == "smithwright" {
        return (name, "hammer".to_string());
    }
    let grade = ["Novice", "Chipped"].into_iter().find(|w| g.name.starts_with(w));
    let weapon = meld_proto::equipment::class_from_key(class).and_then(meld_proto::equipment::starter_weapon);
    let held = match (g.slot.as_str(), weapon) {
        ("main_hand", Some(w)) if class != "smithwright" => w.wire(),
        _ => held_kind(&g.slot, class),
    };
    match grade {
        Some(grade) if g.family.is_empty() && held != g.slot => {
            let noun = if held == "sword" { "Blade".to_string() } else { display_name(held) };
            (format!("{grade} {noun}"), held.to_string())
        }
        _ => (name, kind),
    }
}

/// A kind's own name, from whichever registry owns it. `bog_myrrh` is a key, not a word.
pub(crate) fn display_name(kind: &str) -> String {
    if kind == "chits" {
        return "chits".to_string();
    }
    if kind == "town_portal" {
        return "Town Portal".to_string();
    }
    if kind == meld_proto::realtime::run::INN_REST {
        return "Rest at the inn".to_string();
    }
    if let Some(m) = meld_proto::materials::material(kind) {
        return m.name.to_string();
    }
    if let Some(c) = meld_proto::consumables::consumable(kind) {
        return c.name.to_string();
    }
    let words = |k: &str| k.split('_').map(crate::world_render::title_case).collect::<Vec<_>>().join(" ");
    match meld_proto::keepers::whose_eye(kind) {
        Some(whose) => format!("Eye of the {}", words(whose)),
        None => words(kind),
    }
}

pub(crate) fn spawn_icon(
    row: &mut ChildSpawnerCommands,
    wa: Option<&WorldAssets>,
    kind: &str,
    px: f32,
) {
    if let Some(tex) = sprite_key(kind).and_then(|k| wa.and_then(|w| w.prop_sprites.get(&k))) {
        row.spawn((
            ImageNode::new(tex.clone()).with_mode(NodeImageMode::Stretch),
            Node { width: Val::Px(px), height: Val::Px(px), flex_shrink: 0.0, ..default() },
        ));
        return;
    }
    let at = cell(kind).or_else(|| cell("ui_bag")).unwrap_or_default();
    row.spawn(glass::item_picture(at, px));
}

/// A picture off the sheet, darkened or coloured.
pub(crate) fn tinted(kind: &str, px: f32, color: Color) -> impl Bundle {
    glass::item_tinted(cell(kind).unwrap_or_default(), px, color)
}

/// A condition's picture is a small plate in the middle of its cell, this many pixels across.
pub(crate) const BADGE: f32 = 16.0;

pub(crate) fn badge(kind: &str, px: f32) -> impl Bundle {
    let edge = Vec2::splat((CELL - BADGE) * 0.5);
    let at = cell(kind).unwrap_or_default();
    glass::item_picture(Rect::from_corners(at.min + edge, at.max - edge), px)
}

/// Every pixel `kind`'s picture fills, measured from the middle of its cell.
#[cfg(test)]
pub(crate) fn filled(kind: &str) -> Vec<Vec2> {
    pixels(kind).into_iter().map(|(p, _)| p).collect()
}

/// The same, each with its color.
#[cfg(test)]
pub(crate) fn pixels(kind: &str) -> Vec<(Vec2, [u8; 4])> {
    let sheet = Image::from_buffer(
        include_bytes!("../assets/ui/items.png"),
        bevy::image::ImageType::Extension("png"),
        default(),
        true,
        default(),
        default(),
    )
    .unwrap();
    let at = cell(kind).unwrap_or_else(|| panic!("{kind} is not on the sheet")).min;
    let side = CELL as usize;
    (0..side * side)
        .map(|i| Vec2::new((i % side) as f32, (i / side) as f32))
        .map(|p| (p, sheet.get_color_at((at.x + p.x) as u32, (at.y + p.y) as u32).unwrap()))
        .filter(|(_, c)| c.alpha() > 0.0)
        .map(|(p, c)| (p + 0.5 - CELL * 0.5, c.to_srgba().to_u8_array()))
        .collect()
}

/// The outline of what could go here.
pub(crate) fn spawn_ghost(row: &mut ChildSpawnerCommands, kind: &str, px: f32) {
    row.spawn(glass::item_shadow(cell(kind).unwrap_or_default(), px));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reported from play: the Resonant looked like they were holding a sword.
    #[test]
    fn every_class_starts_with_a_weapon_it_can_hold() {
        use meld_proto::equipment as eq;
        let start = GearLine { name: "Novice Blade".into(), slot: "main_hand".into(), ..default() };
        assert_eq!(piece(&start, Some("resonant")), ("Novice Staff".into(), "staff".into()));
        assert_eq!(piece(&start, None).0, "Novice Blade", "on nobody, it stays what it is");
        for class in &meld_proto::skills::all_classes() {
            let c = eq::class_from_key(class).unwrap();
            let (name, kind) = piece(&start, Some(class));
            let family = if kind == "hammer" { "gauntlet" } else { &kind };
            let family = eq::ItemFamily::from_wire(family).unwrap_or_else(|| panic!("{class} holds a {kind}"));
            assert!(eq::allows_family(c, family), "{class} cannot hold {name}");
            assert!(cell(&kind).is_some(), "{kind} has no picture");
        }
        let found = GearLine { name: "Ashen Culling Blade".into(), family: "bow".into(), ..start };
        assert_eq!(piece(&found, Some("hunter")), ("Ashen Culling Bow".into(), "bow".into()), "one stored before it had its own name");
    }

    /// ⚠️ THE FONT FAMILY WE ASK FOR MUST BE THE ONE THE FACE ANNOUNCES.
    ///
    /// Bevy 0.19 resolves `FontSource::Family` through fontique, which registers a face
    /// under its TYPOGRAPHIC family (name id 16) when it has one. Ask for any other
    /// string — including the face's own id-1 family, which differs here — and it matches
    /// nothing, so every text node falls back to Bevy's default `FiraMono-subset.ttf`.
    /// The words still render, because that subset has Latin; every icon becomes a tofu
    /// box, because it has no private-use codepoints at all.
    ///
    /// It shipped exactly that way and read as "the icons are broken". The two green
    /// facts either side of it are why it survived: the codepoints are right (the test
    /// above proves it) and the system that assigns the font runs every frame. Neither
    /// asks which family actually resolved.
    #[test]
    fn the_ui_font_family_is_the_one_the_face_announces() {
        let face = ttf_parser::Face::parse(crate::netglue::UI_FONT_BYTES, 0)
            .expect("the bundled UI font parses");
        let name_of = |id: u16| {
            face.names()
                .into_iter()
                .find(|n| n.name_id == id && n.is_unicode())
                .and_then(|n| n.to_string())
        };
        // id 16 when present, else id 1 — the order fontique itself prefers.
        let announced = name_of(16).or_else(|| name_of(1)).expect("the face names itself");
        assert_eq!(
            announced,
            crate::netglue::UI_FONT_FAMILY,
            "UI_FONT_FAMILY must be the face's typographic family; asking for anything \
             else resolves to nothing and every icon renders as tofu"
        );
    }

    #[test]
    fn every_kind_of_thing_has_a_picture_of_its_own() {
        use meld_proto::{consumables::CONSUMABLES, equipment::SLOTS, materials::MATERIALS};
        let families = ["sword", "shield", "spear", "staff", "globe", "gauntlet", "dagger", "parry_blade", "bow", "whip", "sling", "thrown_spear"];
        for f in families {
            assert!(meld_proto::equipment::ItemFamily::from_wire(f).is_some(), "{f} is no family");
        }
        let kinds = MATERIALS
            .iter()
            .map(|m| m.key)
            .chain(CONSUMABLES.iter().map(|c| c.key))
            .chain(SLOTS.iter().copied())
            .chain(families)
            .chain(["chits", "town_portal", meld_proto::realtime::run::INN_REST, "eye_of_thornback_boar", "red_draw"]);
        for kind in kinds {
            assert!(sprite_key(kind).is_some() || cell(kind).is_some(), "{kind} has no picture");
        }
    }

    #[test]
    fn every_kind_of_damage_has_a_picture_of_its_own() {
        let mut seen: Vec<_> = ["ui_weak", "ui_strong", "mark_heals", "mark_nothing"].map(pixels).into();
        for kind in meld_proto::DamageType::all().iter().filter(|k| **k != meld_proto::DamageType::None) {
            let drawn = pixels(&harm(*kind));
            assert!(!seen.contains(&drawn), "{kind:?} looks like another one");
            seen.push(drawn);
        }
    }

    #[test]
    fn the_sheet_is_as_big_as_its_list_says() {
        let png = include_bytes!("../assets/ui/items.png");
        let side = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as f32;
        let n = SHEET.lines().count();
        assert_eq!(side(16), SHEET_ACROSS as f32 * CELL);
        assert_eq!(side(20), n.div_ceil(SHEET_ACROSS) as f32 * CELL);
    }

    /// The icon narrows the guess; the words are the answer. A stack always says both.
    #[test]
    fn a_stack_always_keeps_its_name_and_its_count() {
        for kind in ["bog_myrrh", "peat_ingot", "bloom_salve", "chits", "main_hand"] {
            let name = display_name(kind);
            assert!(!name.is_empty(), "{kind} has no name to show");
            assert!(!name.contains('_'), "{kind} shows a wire key, not a word: {name}");
        }
    }
}

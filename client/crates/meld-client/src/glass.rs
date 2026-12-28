//! One menu look, imported everywhere: **timber, brass and parchment**.
//!
//! Every surface is a nine-slice picture drawn by `client/scripts/make_menu_art.py` in the
//! town's grain, two screen pixels to one of the picture's. Changing the look is one edit here
//! instead of a sweep across every screen. (The module is still called `glass`, which is what
//! the menus were made of before DG-71.)
//!
//! - A **modal** menu is a [`panel`] or a [`columns`] window on a [`scrim`]. A **HUD** panel
//!   ([`hud`]) has no scrim: it lives beside play.
//! - Boxes inside a window are recessed ([`column`], [`inset`]), so depth reads as depth.
//! - Anything pressable is a [`chip`] and says so under the cursor.
//! - Things are pictures first ([`crate::icons`]), names second, sentences last.

use bevy::picking::hover::Hovered;
use bevy::ui::Pressed;
use bevy::asset::{uuid::Uuid, AssetId, RenderAssetUsages};
use bevy::prelude::*;
use bevy::text::FontSource;
use bevy::ui::VisualBox;
use meld_proto::styles::STYLES;

/// One `u64` for a panel's inputs, so an immediate-mode UI system can ask "did anything I
/// draw change" before it tears its node tree down. Rebuilding UI every frame re-runs layout
/// and re-shapes every glyph; most of these panels change ten times a second at most.
pub fn redraw_key<T: std::hash::Hash>(t: &T) -> u64 {
    use std::hash::Hasher;
    let mut h = std::hash::DefaultHasher::new();
    t.hash(&mut h);
    h.finish()
}

/// The dark inside of a window, for a surface that is a flat fill.
pub const GLASS: Color = Color::srgba(0.13, 0.09, 0.115, 0.96);
/// One step deeper, for a box nested inside a window.
pub const GLASS_DEEP: Color = Color::srgba(0.075, 0.05, 0.07, 0.96);
/// A HUD panel, which shares the screen with play.
pub const GLASS_THIN: Color = Color::srgba(0.13, 0.09, 0.115, 0.66);
/// The dim behind a modal menu.
pub const SCRIM: Color = Color::srgba(0.03, 0.015, 0.03, 0.58);

/// Brass, for the edge of what matters.
pub const EDGE: Color = Color::srgb(0.87, 0.69, 0.38);
/// Timber, for the edge of everything else.
pub const EDGE_SOFT: Color = Color::srgba(0.50, 0.36, 0.25, 0.9);

/// Headings and anything the player is meant to read first.
pub const TITLE: Color = Color::srgb(0.99, 0.85, 0.52);
/// Body text.
pub const TEXT: Color = Color::srgb(0.96, 0.91, 0.82);
/// Secondary text: hints, footers, what-this-costs.
pub const DIM: Color = Color::srgb(0.73, 0.63, 0.55);
/// A gain, a heal, an unlock earned.
pub const GOOD: Color = Color::srgb(0.62, 0.88, 0.46);
/// A cost, a risk, a locked row.
pub const WARN: Color = Color::srgb(0.98, 0.60, 0.36);

/// The same four on [`Skin::Paper`] and [`Skin::Tag`], which are light.
pub const INK: Color = Color::srgb(0.20, 0.12, 0.10);
pub const INK_DIM: Color = Color::srgb(0.45, 0.31, 0.22);
pub const INK_GOOD: Color = Color::srgb(0.17, 0.40, 0.13);
pub const INK_WARN: Color = Color::srgb(0.68, 0.16, 0.11);

/// The active/selected wash, and the bright edge that goes with it.
pub const ACTIVE: Color = Color::srgba(0.80, 0.54, 0.24, 0.55);
pub const ACTIVE_EDGE: Color = Color::srgba(1.0, 0.86, 0.5, 0.9);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Skin {
    /// The window: timber with brass corners round dark boards.
    Frame,
    /// A recess in a window, where a list or a detail goes.
    Plate,
    Button,
    ButtonOn,
    /// A niche a thing stands in.
    Slot,
    SlotOn,
    /// A pinned notice.
    Paper,
    Tag,
    /// A plate that stands on its own over play.
    Sign,
}

impl Skin {
    const ALL: [Skin; 9] = [
        Skin::Frame,
        Skin::Plate,
        Skin::Button,
        Skin::ButtonOn,
        Skin::Slot,
        Skin::SlotOn,
        Skin::Paper,
        Skin::Tag,
        Skin::Sign,
    ];

    /// How many of the picture's pixels at each side are edge.
    fn edge(self) -> f32 {
        match self {
            Skin::Frame => 14.0,
            Skin::Paper => 8.0,
            Skin::Sign => 5.0,
            Skin::Slot | Skin::SlotOn => 4.0,
            Skin::Button | Skin::ButtonOn => 3.0,
            Skin::Plate | Skin::Tag => 2.0,
        }
    }

    fn id(self) -> Uuid {
        Uuid::from_u128(FIRST_PICTURE + self as u128)
    }

    /// This picture as the background of whatever node it is spawned with.
    pub fn node(self) -> ImageNode {
        self.tinted(Color::WHITE)
    }

    pub fn tinted(self, color: Color) -> ImageNode {
        self.drawn(self.id(), color)
    }

    /// The same surface as `style` has it, whatever is worn. Style by its place in `STYLES`.
    pub fn of_style(self, style: usize) -> ImageNode {
        self.drawn(styled(style, self as u128), Color::WHITE)
    }

    fn drawn(self, picture: Uuid, color: Color) -> ImageNode {
        let tile = SliceScaleMode::Tile { stretch_value: GRAIN };
        ImageNode {
            image: Handle::Uuid(picture, std::marker::PhantomData),
            color,
            image_mode: NodeImageMode::Sliced(TextureSlicer {
                border: BorderRect::all(self.edge()),
                center_scale_mode: tile,
                sides_scale_mode: tile,
                max_corner_scale: GRAIN,
            }),
            visual_box: VisualBox::BorderBox,
            ..default()
        }
    }
}

const FIRST_PICTURE: u128 = 0x6d65_6c64_7569_4000_8000_0000_0000_0100;

/// Picture `n` of a style: its skins in `Skin`'s order, then its sample.
fn styled(style: usize, n: u128) -> Uuid {
    Uuid::from_u128(FIRST_PICTURE + 0x1000 * (style as u128 + 1) + n)
}

macro_rules! pictures {
    ($style:literal) => {
        ($style, pictures!(concat!($style, "/"), $style))
    };
    ($at:expr, $sample:literal) => {
        pictures!($at, $sample; "frame", "plate", "button", "button_on", "slot", "slot_on", "paper", "tag", "sign")
    };
    ($at:expr, $sample:literal; $($name:literal),*) => {
        [$(include_bytes!(concat!("../assets/ui/", $at, $name, ".png")),)* include_bytes!(concat!("../assets/ui/", $sample, "/sample.png"))]
    };
}

/// Every style's pictures, in `meld_proto::styles::STYLES`' order.
const STYLE_ART: [(&str, [&[u8]; 10]); STYLES.len()] = [
    ("timber", pictures!("", "timber")),
    pictures!("drowned_temple"),
    pictures!("overgrown_ruin"),
    pictures!("buried_tomb"),
    pictures!("ice_cave"),
    pictures!("lava_cave"),
    pictures!("swamp"),
    pictures!("hollow_tree"),
    pictures!("bone_hive"),
    pictures!("panopticon"),
    pictures!("machine_works"),
    pictures!("velvet_hall"),
    pictures!("termina"),
    pictures!("nestiph"),
    pictures!("slake"),
    pictures!("ometus"),
    pictures!("allfather"),
];

/// A small picture of a style's battle ring, or of its order wheel.
pub fn style_sample(style: usize, ring: bool, side: f32) -> impl Bundle {
    let image = Handle::Uuid(styled(style, Skin::ALL.len() as u128), std::marker::PhantomData);
    let x = if ring { 40.0 } else { 0.0 };
    (
        ImageNode { image, rect: Some(Rect::new(x, 0.0, x + 40.0, 40.0)), image_mode: NodeImageMode::Stretch, ..default() },
        Node { width: Val::Px(side), height: Val::Px(side), flex_shrink: 0.0, ..default() },
    )
}

pub fn has_style(style: &str) -> bool {
    STYLE_ART.iter().any(|(key, _)| *key == style)
}

/// Draw every surface there is in `style`, those already on screen included.
pub fn dress(images: &mut Assets<Image>, style: &str) {
    let Some((_, art)) = STYLE_ART.iter().find(|(key, _)| *key == style) else { return };
    for (s, bytes) in Skin::ALL.into_iter().zip(art) {
        let _ = images.insert(AssetId::Uuid { uuid: s.id() }, picture(bytes));
    }
}

fn picture(bytes: &[u8]) -> Image {
    Image::from_buffer(
        bytes,
        bevy::image::ImageType::Extension("png"),
        default(),
        true,
        bevy::image::ImageSampler::nearest(),
        RenderAssetUsages::RENDER_WORLD,
    )
    .expect("the menu art is baked in")
}

/// Screen pixels to one of a picture's.
const GRAIN: f32 = 2.0;

const ITEM_SHEET: Handle<Image> = bevy::asset::uuid_handle!("6d656c64-7569-4000-8000-000000000200");
const PIXEL_FONT: Handle<Font> = bevy::asset::uuid_handle!("6d656c64-7569-4000-8000-000000000201");
pub const PIXEL_FONT_BYTES: &[u8] = include_bytes!("../assets/fonts/MeldPixel.ttf");

/// One cell of the item sheet, `side` screen pixels across.
pub fn item_picture(cell: Rect, side: f32) -> impl Bundle {
    item_tinted(cell, side, Color::WHITE)
}

/// The same thing as a dark shape, for a place it could stand and does not.
pub fn item_shadow(cell: Rect, side: f32) -> impl Bundle {
    item_tinted(cell, side, Color::srgba(0.42, 0.30, 0.27, 0.45))
}

pub fn item_tinted(cell: Rect, side: f32, color: Color) -> impl Bundle {
    (
        ImageNode { image: ITEM_SHEET, rect: Some(cell), color, image_mode: NodeImageMode::Stretch, ..default() },
        Node { width: Val::Px(side), height: Val::Px(side), flex_shrink: 0.0, ..default() },
    )
}

pub fn load_skins(mut images: ResMut<Assets<Image>>, mut fonts: ResMut<Assets<Font>>) {
    dress(&mut images, meld_proto::styles::FIRST);
    for (i, (_, art)) in STYLE_ART.iter().enumerate() {
        for (n, bytes) in art.iter().enumerate() {
            let _ = images.insert(AssetId::Uuid { uuid: styled(i, n as u128) }, picture(bytes));
        }
    }
    let _ = images.insert(&ITEM_SHEET, picture(include_bytes!("../assets/ui/items.png")));
    let _ = fonts.insert(&PIXEL_FONT, Font::from_bytes(PIXEL_FONT_BYTES.to_vec()));
}

/// Whether the pixel font can draw all of `s`. It has no icons, and those stay in the face
/// that does.
pub fn pixel_covers(s: &str) -> bool {
    s.chars().all(|c| matches!(c, ' '..='~' | '\n' | '\u{2014}' | '\u{2013}' | '\u{b7}' | '\u{2022}' | '\u{2026}' | '\u{2019}' | '\u{d7}' | '\u{2192}'))
}

/// The pixel font is ten pixels to the em, so only these sizes are crisp.
pub fn pixel_size(asked: f32) -> f32 {
    match asked {
        s if s < 18.0 => 15.0,
        s if s < 25.0 => 20.0,
        s if s < 40.0 => 30.0,
        _ => 50.0,
    }
}

/// Set every line of the interface in the pixel font. One system rather than a font at each of
/// a few hundred spawns, and it runs before layout because some cards are rebuilt every frame.
pub fn set_in_pixels(mut lines: Query<(&Text, &mut TextFont), Or<(Changed<Text>, Added<TextFont>)>>) {
    for (text, mut font) in &mut lines {
        let ours = font.font == PIXEL_FONT.into();
        if !ours && font.font != FontSource::default() {
            continue;
        }
        let covered = pixel_covers(&text.0);
        if covered != ours {
            font.font = if covered { PIXEL_FONT.into() } else { default() };
        }
        if let (true, FontSize::Px(px)) = (covered, font.font_size) {
            if px != pixel_size(px) {
                font.font_size = FontSize::Px(pixel_size(px));
            }
        }
    }
}

#[derive(Component)]
pub struct Scrim;

/// A full-screen dimmed container that centres its child. Spawn a [`panel`] into
/// it for a modal menu.
pub fn scrim() -> impl Bundle {
    (
        Scrim,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(SCRIM),
    )
}

/// What a frame's timber takes up, and the air inside it.
const FRAME_PAD: f32 = 30.0;

fn framed(width: Val, max_width: Val, direction: FlexDirection) -> (Node, ImageNode) {
    (
        Node {
            width,
            max_width,
            // In viewport height: a percentage resolves against an auto-height parent and
            // clips the last row off.
            max_height: Val::Vh(92.0),
            overflow: Overflow::scroll_y(),
            flex_direction: direction,
            row_gap: Val::Px(8.0),
            column_gap: Val::Px(16.0),
            padding: UiRect::all(Val::Px(FRAME_PAD)),
            ..default()
        },
        Skin::Frame.node(),
    )
}

pub fn panel(width: Val) -> impl Bundle {
    framed(width, Val::Auto, FlexDirection::Column)
}

/// `panel` for a narrow (mobile) viewport too: `width` is a `Percent` that shrinks with the
/// window and `max_width` stops it stretching on a desktop.
pub fn panel_capped(width: Val, max_width: Val) -> impl Bundle {
    framed(width, max_width, FlexDirection::Column)
}

/// The same window laid out as a **row**, for a banner with an image beside its text.
pub fn panel_row(width: Val) -> impl Bundle {
    let (mut node, skin) = framed(width, Val::Auto, FlexDirection::Row);
    node.align_items = AlignItems::Center;
    (node, skin)
}

/// A HUD panel: same family, no scrim, because it belongs beside play.
pub fn hud(width: Val) -> impl Bundle {
    (
        Node {
            width,
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(3.0),
            padding: UiRect::axes(Val::Px(20.0), Val::Px(14.0)),
            ..default()
        },
        Skin::Sign.node(),
    )
}

/// A pinned notice or a slip of description. Text on it is [`INK`].
pub fn paper(width: Val) -> impl Bundle {
    (
        Node {
            width,
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(6.0),
            padding: UiRect::axes(Val::Px(16.0), Val::Px(14.0)),
            flex_shrink: 0.0,
            ..default()
        },
        Skin::Paper.node(),
    )
}

/// A price tag, or any two-word fact about the thing it hangs on. Text on it is [`INK`].
pub fn tag() -> impl Bundle {
    (
        Node {
            align_items: AlignItems::Center,
            column_gap: Val::Px(4.0),
            padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
            flex_shrink: 0.0,
            ..default()
        },
        Skin::Tag.node(),
    )
}

pub fn niche(side: f32, lit: bool) -> impl Bundle {
    (
        Node {
            width: Val::Px(side),
            height: Val::Px(side),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            flex_shrink: 0.0,
            ..default()
        },
        if lit { Skin::SlotOn } else { Skin::Slot }.node(),
    )
}

/// **THE BLINKING CARET FOR A FOCUSED TEXT FIELD.** One place, because a caret that is
/// present in one field and absent in the next is how a player learns that only some boxes
/// can be typed into — which is the opposite of what a text field is for.
///
/// A blink rather than a static underscore: this UI has no focus ring and no system caret,
/// so a still `_` is just another glyph in the string. Movement is the whole signal.
pub fn caret(elapsed: f32, focused: bool) -> &'static str {
    if focused && (elapsed * CARET_HZ).fract() < 0.5 {
        "|"
    } else {
        ""
    }
}

/// Blinks per second. Slow enough not to nag, fast enough to read as a cursor.
const CARET_HZ: f32 = 1.6;

fn pressable(node: Node, skin: Skin, warn: bool) -> (Node, ImageNode, ChipBase) {
    (node, skin.node(), ChipBase { rest: Color::WHITE, warn })
}

/// A box nested inside a panel: a hero cell, a stat block. `focused` lights its edge.
pub fn inset(focused: bool) -> impl Bundle {
    let node = Node {
        width: Val::Percent(100.0),
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(3.0),
        padding: UiRect::all(Val::Px(12.0)),
        flex_shrink: 0.0,
        ..default()
    };
    pressable(node, if focused { Skin::SlotOn } else { Skin::Slot }, false)
}

/// A button: a tab, a menu row, a toggle. `on` is the selected state.
pub fn chip(on: bool) -> impl Bundle {
    chip_sized(on, Val::Auto)
}

/// A chip with a floor on its width, for a label that must not wrap.
pub fn chip_sized(on: bool, min_width: Val) -> impl Bundle {
    button(on, min_width, false)
}

/// A chip whose action cannot be undone (unequip, discard, demolish). It lights RED under the
/// cursor, so the surface says it takes something away.
pub fn chip_warn(on: bool) -> impl Bundle {
    chip_sized_warn(on, Val::Auto)
}

/// [`chip_warn`] with a floor on its width. See [`chip_sized`].
pub fn chip_sized_warn(on: bool, min_width: Val) -> impl Bundle {
    button(on, min_width, true)
}

fn button(on: bool, min_width: Val, warn: bool) -> impl Bundle {
    let node = Node {
        min_width,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        column_gap: Val::Px(6.0),
        padding: UiRect::axes(Val::Px(14.0), Val::Px(7.0)),
        flex_shrink: 0.0,
        ..default()
    };
    pressable(node, if on { Skin::ButtonOn } else { Skin::Button }, warn)
}

/// A chip that is a LIST ROW rather than a tab: full width and left-aligned, so a column of
/// them has an edge to run your eye down.
pub fn row_chip(on: bool) -> impl Bundle {
    let node = Node {
        width: Val::Percent(100.0),
        justify_content: JustifyContent::FlexStart,
        align_items: AlignItems::Center,
        column_gap: Val::Px(10.0),
        padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)),
        flex_shrink: 0.0,
        ..default()
    };
    pressable(node, if on { Skin::ButtonOn } else { Skin::Button }, false)
}

pub fn tile(on: bool, width: f32) -> impl Bundle {
    pressable(tile_node(width), if on { Skin::SlotOn } else { Skin::Slot }, false)
}

/// A tile for a thing that cannot be picked: it does not light under the cursor.
pub fn tile_shut(width: f32) -> impl Bundle {
    (tile_node(width), Skin::Plate.node())
}

fn tile_node(width: f32) -> Node {
    Node {
        width: Val::Px(width),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        row_gap: Val::Px(5.0),
        padding: UiRect::axes(Val::Px(8.0), Val::Px(10.0)),
        flex_shrink: 0.0,
        ..default()
    }
}

pub fn notice(on: bool, width: f32) -> impl Bundle {
    let node = Node {
        width: Val::Px(width),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        row_gap: Val::Px(4.0),
        padding: UiRect::axes(Val::Px(12.0), Val::Px(12.0)),
        margin: UiRect::top(Val::Px(if on { 0.0 } else { 6.0 })),
        flex_shrink: 0.0,
        ..default()
    };
    let rest = if on { Color::WHITE } else { Color::srgb(0.80, 0.75, 0.72) };
    (node, Skin::Paper.tinted(rest), ChipBase { rest, warn: false })
}

/// One line of a list that has no room to spare: a name at the left and a word at the right.
pub fn slim_row(on: bool) -> impl Bundle {
    let rest = if on { CHIP_ON } else { Color::NONE };
    (
        Node {
            width: Val::Percent(100.0),
            align_items: AlignItems::Center,
            column_gap: Val::Px(8.0),
            padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(rest),
        ChipBase { rest, warn: false },
    )
}

/// Fills for a pressable surface that is a flat colour rather than a picture.
pub const CHIP_ON: Color = ACTIVE;
pub const CHIP_HOVER: Color = Color::srgba(0.42, 0.28, 0.20, 0.85);
/// Hover fill for a row whose action is destructive (unequip, discard).
pub const CHIP_HOVER_WARN: Color = Color::srgba(0.52, 0.17, 0.14, 0.85);
/// Fill while the button is actually held down, so a click has a tell of its own.
pub const CHIP_PRESS: Color = Color::srgba(0.62, 0.42, 0.26, 0.95);

/// What an interactive chip repaints back TO once the cursor leaves it, carried by the chip
/// itself.
///
/// **A CONTROL WITH NO HOVER STATE READS AS SCENERY**, so a chip cannot be spawned without
/// this and a new panel gets hover the day it is written.
#[derive(Component, Clone, Copy)]
pub struct ChipBase {
    /// The fill it was spawned with, or the tint of its picture if it has one.
    pub rest: Color,
    /// Destructive: lights red.
    pub warn: bool,
}

/// Light every hovered chip, everywhere, from one system.
///
/// ⚠️ It reads the live `Hovered`/`Pressed` state every frame instead of reacting to a
/// change: a release REMOVES `Pressed`, which no change filter sees, so a filtered version
/// leaves a clicked chip stuck in its pressed fill. The fill is written only when it
/// actually moved — a `DerefMut` on `BackgroundColor` flags the
/// component changed whether or not the value did, and a flagged node is re-extracted.
/// **THE WHEEL SCROLLS WHATEVER IS UNDER THE CURSOR.**
///
/// `Overflow::scroll_y()` only CLIPS — Bevy moves a node's children by its `ScrollPosition`
/// and nothing anywhere writes one, so every long list in this game was cut off at the
/// panel's edge with no way to reach the rest. Reported from play as not being able to
/// scroll any menu in town, and it is not a town bug: the columns, the counters and the
/// menu's own panes all use the same [`column`], so all of them were clipped.
///
/// ⚠️ **ONE ungated system for every scrollable node in the game**, exactly as
/// [`repaint_hovered_chips`] is one for every chip. Wired per screen it would be wired for
/// the screens somebody remembered, and this is the second time that argument has been made
/// in this file; a node that can scroll gets scrolling the day it is spawned.
///
/// The hit test is done here rather than through picking, which only hit-tests `Button`s
/// (`UiPickingSettings` in `main`) — a scrollable column is not a button, and making it one would give every list
/// in the game a hover highlight and swallow clicks meant for the rows inside it.
/// **Innermost wins**: columns nest, and scrolling the outer one when the cursor is over an
/// inner list moves the thing the player is not looking at.
pub fn scroll_hovered(
    mut wheel: bevy::ecs::message::MessageReader<bevy::input::mouse::MouseWheel>,
    windows: Query<&Window>,
    mut nodes: Query<(&ComputedNode, &UiGlobalTransform, &mut ScrollPosition)>,
) {
    let dy: f32 = wheel
        .read()
        .map(|w| match w.unit {
            bevy::input::mouse::MouseScrollUnit::Line => w.y * LINE_SCROLL,
            bevy::input::mouse::MouseScrollUnit::Pixel => w.y / windows.single().map_or(1.0, Window::scale_factor),
        })
        .sum();
    if dy == 0.0 {
        return;
    }
    let Ok(window) = windows.single() else { return };
    // Laid-out nodes are in physical pixels; a scroll position is in logical ones.
    let Some(cursor) = window.physical_cursor_position() else { return };

    // Smallest node containing the cursor that has somewhere to scroll. Size rather than
    // hierarchy depth, because depth does not tell you which box is drawn inside which — a
    // detail column and the panel holding it are siblings of different parents.
    let mut winner: Option<(f32, Mut<ScrollPosition>, f32)> = None;
    for (computed, transform, scroll) in &mut nodes {
        let size = computed.size();
        let overflow = computed.content_size().y - size.y;
        if overflow <= 0.5 {
            continue; // nothing hidden: scrolling it is a no-op the player feels as a dead wheel
        }
        let centre = transform.translation;
        let half = size * 0.5;
        if (cursor.x - centre.x).abs() > half.x || (cursor.y - centre.y).abs() > half.y {
            continue;
        }
        let area = size.x * size.y;
        if winner.as_ref().is_none_or(|(a, _, _)| area < *a) {
            winner = Some((area, scroll, overflow * computed.inverse_scale_factor()));
        }
    }
    if let Some((_, mut scroll, overflow)) = winner {
        // A wheel notch UP moves the content down, which is a SMALLER scroll position; the
        // clamp is what stops the list being dragged off its own ends into empty glass.
        let want = (scroll.0.y - dy).clamp(0.0, overflow);
        if (want - scroll.0.y).abs() > f32::EPSILON {
            scroll.0.y = want;
        }
    }
}

/// How far one notch of a line-unit wheel scrolls, in logical pixels. About three rows of
/// an 18px chip, which is what a notch moves in every other list a player has used.
const LINE_SCROLL: f32 = 56.0;

pub fn repaint_hovered_chips(
    mut chips: Query<(&Hovered, Has<Pressed>, &ChipBase, Option<&mut ImageNode>, Option<&mut BackgroundColor>)>,
) {
    for (hovered, pressed, base, picture, fill) in &mut chips {
        if let Some(mut picture) = picture {
            let want = tint(base, hovered.get(), pressed);
            if picture.color != want {
                picture.color = want;
            }
        } else if let Some(mut bg) = fill {
            let want = match (pressed, hovered.get()) {
                (true, _) => CHIP_PRESS,
                (_, true) if base.warn => CHIP_HOVER_WARN,
                (_, true) => CHIP_HOVER,
                _ => base.rest,
            };
            if bg.0 != want {
                *bg = BackgroundColor(want);
            }
        }
    }
}

/// How a picture is lit: over 1.0 is brighter than it was drawn.
fn tint(base: &ChipBase, hovered: bool, pressed: bool) -> Color {
    let by = match (pressed, hovered) {
        (true, _) => [0.74, 0.70, 0.68],
        (_, true) if base.warn => [1.65, 0.80, 0.74],
        (_, true) => [1.34, 1.26, 1.14],
        _ => return base.rest,
    };
    let c = base.rest.to_srgba();
    Color::srgba(c.red * by[0], c.green * by[1], c.blue * by[2], c.alpha)
}

/// A horizontal rule between sections of a panel.
pub fn divider() -> impl Bundle {
    (
        Node {
            width: Val::Percent(100.0),
            height: Val::Px(2.0),
            margin: UiRect::vertical(Val::Px(4.0)),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(EDGE_SOFT),
    )
}

/// A text line, so font size and colour come from the same place as the panel.
pub fn text(content: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(content.into()),
        TextFont { font_size: size.into(), ..default() },
        TextColor(color),
    )
}

// ---------------------------------------------------------------- columns --
//
// THE THREE-COLUMN CONVENTION. Every cascade screen (the menu, equipment, the town
// counters) is one framed window holding nav | main | detail, at fixed FRACTIONS of it: 1/6,
// 1/2, 1/3, which sum to exactly 1.
//
// Fractions, not content-sizing, because content-sized columns move. The menu's row had no
// width at all and was centred by the scrim, so every time a third column appeared the whole
// thing shifted sideways under the cursor — clicking a nav item moved the nav item you just
// clicked. A column that is 1/6 of the window is 1/6 of the window whether or not its
// neighbours have anything in them.
//
// The detail column's SLOT is always spawned, empty if there is nothing to say, for the same
// reason: a panel that appears must not push its siblings.

/// Nav: the section list. Small, and never the place content grows.
pub const COL_NAV: f32 = 100.0 / 6.0;
/// Main: the column the screen is actually about. Always the biggest, and it absorbs any
/// slack left by the other two's minimum widths.
pub const COL_MAIN: f32 = 50.0;
/// Detail: the fine print for whatever is focused in `main`.
pub const COL_DETAIL: f32 = 100.0 / 3.0;
/// Main and detail as one, for a page with nothing to open beside it.
pub const COL_WIDE: f32 = COL_MAIN + COL_DETAIL;

// The three columns must tile the window exactly. Checked at COMPILE time: a split that
// does not add up leaves a gap the row re-centres into, which is the drift this whole
// convention exists to stop — so it should fail to build, not fail a test.
const _: () = assert!(COL_NAV + COL_MAIN + COL_DETAIL == 100.0);
const _: () = assert!(COL_MAIN > COL_DETAIL);
const _: () = assert!(COL_DETAIL > COL_NAV);

/// Floors, so a narrow window degrades instead of crushing. At 800px wide the detail column
/// is only ~18 monospace characters, which wraps the longest ability description to nine
/// lines — legible, but the floors keep the nav readable and let `main` give up width first.
const COL_NAV_MIN: f32 = 172.0;
const COL_DETAIL_MIN: f32 = 240.0;

/// How wide the window of three columns may get. Wider than this and it is mostly empty.
const WINDOW_MAX: f32 = 1240.0;

/// The framed window the three columns live in. Its width comes from the screen and never from
/// its contents, so nothing inside it can shift sideways.
pub fn columns() -> impl Bundle {
    window(Val::Auto)
}

/// `columns`, with a HEIGHT that does not depend on what is in the columns either.
///
/// Reach for this on any screen whose detail column changes with the cursor: a window as tall
/// as its tallest column re-measures on every hover and slides the row under the cursor.
pub fn columns_fixed(height: Val) -> impl Bundle {
    window(height)
}

fn window(height: Val) -> impl Bundle {
    (
        Node {
            // Viewport width, not percent: as a flex item a percentage still got shrunk to fit
            // its own content.
            width: Val::Vw(94.0),
            max_width: Val::Px(WINDOW_MAX),
            height,
            min_height: Val::Px(380.0),
            max_height: Val::Vh(94.0),
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Stretch,
            justify_content: JustifyContent::Center,
            column_gap: Val::Px(12.0),
            padding: UiRect::all(Val::Px(24.0)),
            ..default()
        },
        Skin::Frame.node(),
    )
}

/// One column of the convention: a recess in the window, or for the nav the bare boards.
/// `frac` is one of the `COL_*` constants.
pub fn column(frac: f32) -> impl Bundle {
    // Nothing shrinks. A column that can shrink does, the moment its neighbour has more
    // content than it — which is the drift this convention exists to stop. Main is the only
    // one that GROWS, so it absorbs whatever the floors leave over.
    let (min, grow) = if frac == COL_MAIN || frac == COL_WIDE {
        (Val::Px(0.0), 1.0)
    } else if frac == COL_NAV {
        (Val::Px(COL_NAV_MIN), 0.0)
    } else {
        (Val::Px(COL_DETAIL_MIN), 0.0)
    };
    let shrink = 0.0;
    (
        Node {
            width: Val::Percent(frac),
            min_width: min,
            flex_grow: grow,
            flex_shrink: shrink,
            min_height: Val::Px(0.0),
            overflow: Overflow::scroll_y(),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(8.0),
            padding: UiRect::all(Val::Px(if frac == COL_NAV { 4.0 } else { 16.0 })),
            ..default()
        },
        if frac == COL_NAV { Skin::Plate.tinted(Color::NONE) } else { Skin::Plate.node() },
    )
}

/// A column slot that holds nothing, the same width as `column`. Keeps the geometry when a
/// detail panel has nothing to show, so its neighbours never move.
pub fn column_empty(frac: f32) -> impl Bundle {
    Node {
        width: Val::Percent(frac),
        min_width: if frac == COL_DETAIL { Val::Px(COL_DETAIL_MIN) } else { Val::Px(0.0) },
        flex_shrink: 0.0,
        ..default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(c: Color) -> f32 {
        let l = c.to_linear();
        (0.2126 * l.red + 0.7152 * l.green + 0.0722 * l.blue + 0.05) / 0.05
    }

    #[test]
    fn everything_written_can_be_read_on_what_it_is_written_on() {
        let paper = light(Color::srgb_u8(224, 203, 160));
        for ink in [INK, INK_DIM, INK_GOOD, INK_WARN] {
            assert!(paper / light(ink) > 4.0, "{ink:?} is too faint on paper");
        }
        for word in [TITLE, TEXT, DIM, GOOD, WARN] {
            assert!(light(word) / light(GLASS) > 4.0, "{word:?} is too faint in a window");
        }
        assert!(light(GLASS_DEEP) < light(GLASS), "a nested box is lighter than its window");
    }

    #[test]
    fn a_chip_says_something_different_when_hovered_and_when_held() {
        for warn in [false, true] {
            let base = ChipBase { rest: Color::srgb(0.8, 0.75, 0.72), warn };
            let states = [tint(&base, false, false), tint(&base, true, false), tint(&base, true, true)];
            assert_eq!(states[0], base.rest);
            assert!(states[1] != states[0] && states[2] != states[0] && states[1] != states[2]);
        }
        assert!(CHIP_HOVER != CHIP_PRESS && CHIP_HOVER != CHIP_HOVER_WARN);
    }

    /// Spawned rather than read, because what is guarded is a bundle that loses its hover.
    #[test]
    fn every_chip_repaints_back_to_the_tint_it_was_spawned_with() {
        let mut world = World::new();
        for on in [true, false] {
            let cases: Vec<(&str, Entity)> = vec![
                ("chip", world.spawn(chip(on)).id()),
                ("chip_warn", world.spawn(chip_warn(on)).id()),
                ("chip_sized_warn", world.spawn(chip_sized_warn(on, Val::Px(34.0))).id()),
                ("row_chip", world.spawn(row_chip(on)).id()),
                ("inset", world.spawn(inset(on)).id()),
                ("tile", world.spawn(tile(on, 90.0)).id()),
                ("notice", world.spawn(notice(on, 90.0)).id()),
            ];
            for (name, e) in cases {
                let base = *world.get::<ChipBase>(e).unwrap_or_else(|| panic!("{name} never lights"));
                assert_eq!(base.rest, world.get::<ImageNode>(e).unwrap().color, "{name}({on})");
                assert_eq!(base.warn, name.ends_with("warn"), "{name}({on})");
            }
        }
    }

    #[test]
    fn the_pixel_font_draws_every_letter_it_is_asked_to() {
        let face = ttf_parser::Face::parse(PIXEL_FONT_BYTES, 0).expect("it parses");
        for c in (0u32..0x2fff).filter_map(char::from_u32).filter(|c| *c != '\n' && pixel_covers(&c.to_string())) {
            let glyph = face.glyph_index(c).unwrap_or_else(|| panic!("no glyph for {c:?}"));
            assert!(face.glyph_hor_advance(glyph).unwrap() > 0, "{c:?} has no width");
        }
        for asked in 8..60 {
            let size = pixel_size(asked as f32);
            assert_eq!(size, pixel_size(size), "a snapped size must stay put");
        }
    }

    #[test]
    fn a_line_with_an_icon_in_it_keeps_the_face_that_has_the_icon() {
        let mut app = App::new();
        app.add_systems(Update, set_in_pixels);
        let words = app.world_mut().spawn(text("Bloom Salve", 14.0, TEXT)).id();
        let icon = app.world_mut().spawn(text("\u{f0093}", 14.0, TEXT)).id();
        app.update();
        let font = |app: &App, e| app.world().get::<TextFont>(e).unwrap().clone();
        assert!(font(&app, words).font == PIXEL_FONT.into());
        assert!(font(&app, icon).font == FontSource::default());
        app.world_mut().get_mut::<Text>(words).unwrap().0 = "\u{f0093}".into();
        app.update();
        assert!(font(&app, words).font == FontSource::default());
    }

    /// And the floors have to fit inside the fractions they belong to at the smallest window
    /// we care about, or a column stops being the size it claims.
    #[test]
    fn the_column_floors_leave_main_something_to_work_with() {
        // 1280 logical px is the reference window.
        let w = 1280.0;
        let nav = (w * COL_NAV / 100.0).max(COL_NAV_MIN);
        let detail = (w * COL_DETAIL / 100.0).max(COL_DETAIL_MIN);
        let main = w - nav - detail;
        assert!(main > detail, "main should still be the widest at 1280: {main} vs {detail}");
        assert!(nav >= COL_NAV_MIN && detail >= COL_DETAIL_MIN);

        // And at a cramped 800 the floors bite without eating main entirely.
        let w = 800.0;
        let nav = (w * COL_NAV / 100.0).max(COL_NAV_MIN);
        let detail = (w * COL_DETAIL / 100.0).max(COL_DETAIL_MIN);
        assert!(w - nav - detail > 200.0, "main must survive a narrow window");
    }
}

#[cfg(test)]
mod caret_tests {
    use super::*;

    /// A caret has to BLINK — an unfocused field never shows one, and a focused one shows
    /// it for about half of every cycle. A still glyph is another character in the string,
    /// which in a UI with no focus ring is exactly the thing that made the name field read
    /// as a label.
    #[test]
    fn a_caret_is_only_ever_on_the_focused_field_and_it_moves() {
        let period = 1.0 / CARET_HZ;
        for step in 0..24 {
            let t = period * (step as f32) / 12.0;
            assert_eq!(caret(t, false), "", "an unfocused field drew a cursor at t={t}");
        }
        let on = (0..24).filter(|s| !caret(period * (*s as f32) / 24.0, true).is_empty()).count();
        assert!(
            (10..=14).contains(&on),
            "the caret was visible for {on}/24 of a cycle — that is a flicker or a stall"
        );
    }
}

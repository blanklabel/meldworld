//! One menu look, imported everywhere: **frosted glass**.
//!
//! This module is the single definition of the menu surface — fill, edge, radius,
//! scrim, and the selected/hover states — so changing the look is one edit instead
//! of a sweep across every screen, and no two menus can disagree.
//!
//! The rules, in one place:
//!
//! - A menu is **translucent** — you can always see the world it is suspended over.
//!   That is what makes it read as glass rather than as a new screen.
//! - A **modal** menu sits on a [`scrim`], so it is legible over anything behind it
//!   and obviously dismissable. A **HUD** panel ([`hud`]) has no scrim: it lives
//!   alongside play rather than interrupting it.
//! - Nested boxes go one step *deeper*, never lighter, so depth reads as depth.
//! - Interactive rows use [`chip`], and its states come from here too.
//!
//! Usage is `commands.spawn(glass::panel(Val::Px(480.0)))` and
//! `commands.spawn(glass::scrim()).with_children(|c| { c.spawn(glass::panel(..)); })`.

use bevy::picking::hover::Hovered;
use bevy::ui::Pressed;
use bevy::prelude::*;

/// One `u64` for a panel's inputs, so an immediate-mode UI system can ask "did anything I
/// draw change" before it tears its node tree down. Rebuilding UI every frame re-runs layout
/// and re-shapes every glyph; most of these panels change ten times a second at most.
pub fn redraw_key<T: std::hash::Hash>(t: &T) -> u64 {
    use std::hash::Hasher;
    let mut h = std::hash::DefaultHasher::new();
    t.hash(&mut h);
    h.finish()
}

/// The glass itself: a cold, dark blue at 88% — opaque enough to read small text
/// over a bright biome, translucent enough to see the world through.
pub const GLASS: Color = Color::srgba(0.055, 0.075, 0.17, 0.88);
/// One step deeper, for a box nested inside a panel (a hero cell, a shop row).
pub const GLASS_DEEP: Color = Color::srgba(0.03, 0.045, 0.11, 0.9);
/// A HUD panel: thinner glass, because it shares the screen with play rather than
/// interrupting it. This is the battle HUD's fill — Bevy UI has no true backdrop
/// blur, so a low alpha over a busy 3D scene is what carries the frosted effect.
pub const GLASS_THIN: Color = Color::srgba(0.06, 0.09, 0.17, 0.5);
/// The dim behind a modal menu.
pub const SCRIM: Color = Color::srgba(0.0, 0.0, 0.0, 0.5);

/// The gold edge every menu shares.
pub const EDGE: Color = Color::srgb(0.98, 0.86, 0.42);
/// A quieter edge for nested boxes and unfocused rows: a hairline of light, which
/// is what makes a translucent panel read as a pane of glass rather than a hole.
pub const EDGE_SOFT: Color = Color::srgba(0.78, 0.86, 1.0, 0.32);

/// Headings and anything the player is meant to read first.
pub const TITLE: Color = Color::srgb(0.98, 0.86, 0.42);
/// Body text.
pub const TEXT: Color = Color::srgb(0.9, 0.95, 1.0);
/// Secondary text: hints, footers, what-this-costs.
pub const DIM: Color = Color::srgb(0.72, 0.78, 0.9);
/// A gain, a heal, an unlock earned.
pub const GOOD: Color = Color::srgb(0.55, 0.98, 0.62);
/// A cost, a risk, a locked row.
pub const WARN: Color = Color::srgb(0.95, 0.72, 0.42);

/// The active/selected wash, and the bright edge that goes with it.
pub const ACTIVE: Color = Color::srgba(0.85, 0.68, 0.28, 0.5);
pub const ACTIVE_EDGE: Color = Color::srgba(1.0, 0.9, 0.5, 0.8);

/// Corner rounding and edge weight, shared so panels look like siblings.
const RADIUS: f32 = 8.0;
const BORDER: f32 = 2.0;

/// A full-screen dimmed container that centres its child. Spawn a [`panel`] into
/// it for a modal menu.
pub fn scrim() -> impl Bundle {
    (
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

/// The standard menu panel: frosted, gold-edged, rounded, laid out as a column.
/// `width` is the only thing a caller normally varies.
pub fn panel(width: Val) -> impl Bundle {
    (
        Node {
            border_radius: BorderRadius::all(Val::Px(RADIUS)),
            width,
            // Never taller than the window. Measured in VIEWPORT height, not percent:
            // a percentage resolves against the parent, and the parent here is an
            // auto-height row whose own height is this panel — which resolves to
            // something arbitrary and clips the last row off.
            max_height: Val::Vh(92.0),
            overflow: Overflow::scroll_y(),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(8.0),
            padding: UiRect::all(Val::Px(22.0)),
            border: UiRect::all(Val::Px(BORDER)),
            ..default()
        },
        BackgroundColor(GLASS),
        BorderColor::all(EDGE),
    )
}

/// `panel`, but width-capped for content that must also survive a narrow (mobile)
/// viewport: `width` is a `Percent` that shrinks with the window, `max_width` stops
/// it from stretching absurdly wide on desktop. Every existing `panel` caller uses a
/// bare fixed `Val::Px` with no viewport clamp — fine on desktop, a real overflow
/// risk on a ~375px phone canvas — so new content that must be mobile-safe should
/// reach for this instead.
pub fn panel_capped(width: Val, max_width: Val) -> impl Bundle {
    (
        Node {
            border_radius: BorderRadius::all(Val::Px(RADIUS)),
            width,
            max_width,
            max_height: Val::Vh(92.0),
            overflow: Overflow::scroll_y(),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(8.0),
            padding: UiRect::all(Val::Px(22.0)),
            border: UiRect::all(Val::Px(BORDER)),
            ..default()
        },
        BackgroundColor(GLASS),
        BorderColor::all(EDGE),
    )
}

/// The same panel laid out as a **row**, for a banner with an image beside its
/// text. Same fill, edge and radius — only the axis differs.
pub fn panel_row(width: Val) -> impl Bundle {
    (
        Node {
            border_radius: BorderRadius::all(Val::Px(RADIUS)),
            width,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(16.0),
            padding: UiRect::all(Val::Px(24.0)),
            border: UiRect::all(Val::Px(BORDER)),
            ..default()
        },
        BackgroundColor(GLASS),
        BorderColor::all(EDGE),
    )
}

/// A HUD panel: same family, no scrim, thinner glass and a quiet edge — it belongs
/// beside play, not on top of it.
pub fn hud(width: Val) -> impl Bundle {
    (
        Node {
            border_radius: BorderRadius::all(Val::Px(6.0)),
            width,
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(3.0),
            padding: UiRect::axes(Val::Px(16.0), Val::Px(8.0)),
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(GLASS_THIN),
        BorderColor::all(EDGE_SOFT),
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

/// A box nested inside a panel — a hero cell, a shop row, a stat block. `focused`
/// brightens its edge; it is a parameter rather than a component the caller adds on
/// top, because a second `BorderColor` in the same bundle is a runtime panic.
pub fn inset(focused: bool) -> impl Bundle {
    (
        Node {
            border_radius: BorderRadius::all(Val::Px(5.0)),
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(3.0),
            padding: UiRect::all(Val::Px(9.0)),
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(GLASS_DEEP),
        BorderColor::all(if focused { EDGE } else { EDGE_SOFT }),
        ChipBase { rest: GLASS_DEEP, warn: false },
    )
}

/// A selectable pill: a tab, a menu row, a toggle. `on` is the selected state.
pub fn chip(on: bool) -> impl Bundle {
    chip_sized(on, Val::Auto)
}

/// A chip with a floor on its width, for a label that must not wrap onto two lines
/// (`Row: Front` in a hero cell, where a second line costs real vertical space).
pub fn chip_sized(on: bool, min_width: Val) -> impl Bundle {
    (
        Node {
            border_radius: BorderRadius::all(Val::Px(5.0)),
            min_width,
            justify_content: JustifyContent::Center,
            padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)),
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(if on { CHIP_ON } else { CHIP_OFF }),
        BorderColor::all(if on { EDGE } else { EDGE_SOFT }),
        ChipBase { rest: if on { CHIP_ON } else { CHIP_OFF }, warn: false },
    )
}

/// A chip whose action cannot be undone — unequip, discard, demolish. The same pill, but
/// it lights RED under the cursor, so "this one takes something away" is said by the
/// surface and not only by the word printed on it.
///
/// Built from the parts rather than wrapping [`chip`] and adding a second [`ChipBase`]:
/// two of one component in a single bundle is the runtime panic [`inset`]'s own comment
/// already records for `BorderColor`.
pub fn chip_warn(on: bool) -> impl Bundle {
    chip_sized_warn(on, Val::Auto)
}

/// [`chip_warn`] with a floor on its width. See [`chip_sized`].
pub fn chip_sized_warn(on: bool, min_width: Val) -> impl Bundle {
    (
        Node {
            border_radius: BorderRadius::all(Val::Px(5.0)),
            min_width,
            justify_content: JustifyContent::Center,
            padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)),
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(if on { CHIP_ON } else { CHIP_OFF }),
        BorderColor::all(if on { EDGE } else { EDGE_SOFT }),
        ChipBase { rest: if on { CHIP_ON } else { CHIP_OFF }, warn: true },
    )
}

/// A chip that is a LIST ROW rather than a tab: full width and left-aligned, because a
/// column of centred labels has no edge to run your eye down and prices land wherever the
/// name length puts them.
pub fn row_chip(on: bool) -> impl Bundle {
    (
        Node {
            border_radius: BorderRadius::all(Val::Px(5.0)),
            width: Val::Percent(100.0),
            justify_content: JustifyContent::FlexStart,
            align_items: AlignItems::Center,
            column_gap: Val::Px(8.0),
            padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)),
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(if on { CHIP_ON } else { CHIP_OFF }),
        BorderColor::all(if on { EDGE } else { EDGE_SOFT }),
        ChipBase { rest: if on { CHIP_ON } else { CHIP_OFF }, warn: false },
    )
}

/// One line of a list that has no room to spare: a name at the left and a word at the right.
pub fn slim_row(on: bool) -> impl Bundle {
    let rest = if on { CHIP_ON } else { Color::NONE };
    (
        Node {
            border_radius: BorderRadius::all(Val::Px(4.0)),
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
            ..default()
        },
        BackgroundColor(rest),
        ChipBase { rest, warn: false },
    )
}

/// Chip fills. Public because interaction systems repaint them in place (mutating
/// `BackgroundColor` on hover) rather than respawning the chip.
///
/// Selection is a translucent **gold wash** rather than a blue one, so a selected
/// tab, a selected menu row and the active hero all say "selected" the same way.
pub const CHIP_ON: Color = ACTIVE;
pub const CHIP_OFF: Color = GLASS_THIN;
/// Hover fill for any interactive row, so hover means one thing everywhere.
pub const CHIP_HOVER: Color = Color::srgba(0.2, 0.26, 0.46, 0.8);
/// Hover fill for a row whose action is destructive (unequip, discard).
pub const CHIP_HOVER_WARN: Color = Color::srgba(0.4, 0.2, 0.22, 0.75);
/// Fill while the button is actually held down. Between the rest fill and the hover fill
/// there was nothing at all, so a click had no tell of its own: the row lit on approach
/// and then looked identical whether you had pressed it or merely arrived.
pub const CHIP_PRESS: Color = Color::srgba(0.34, 0.42, 0.68, 0.92);

/// What an interactive chip repaints back TO once the cursor leaves it — carried by the
/// chip itself, and the whole reason hover works everywhere.
///
/// **A CONTROL WITH NO HOVER STATE READS AS SCENERY.** Every town counter — the Forge, the
/// Apothecary, the Broker, the Bounty Board, the Vanguard Wall — spawned its rows as real
/// `Button`s that really did fire, and repainted NOTHING under the cursor. So the one
/// signal a mouse user has that a thing is pressable was absent from every menu in the
/// city, and the counters read exactly as dead as the status line they replaced. Reported
/// from play as *"I can't use the forge or anything"* — while the clicks were landing.
///
/// Five screens had solved it privately, each with its own hover arm
/// repainting to its own idea of the rest colour — which is why a worn gear chip hovered
/// gold and came back transparent. It is the chip's own property now, so a chip cannot be
/// spawned without it and a new panel gets hover the day it is written rather than the day
/// somebody remembers. Same argument as `audience_of` and `blocking_field`: one funnel, not
/// a list every new caller has to be added to.
#[derive(Component, Clone, Copy)]
pub struct ChipBase {
    /// The fill it was spawned with, restored when it is neither hovered nor pressed.
    pub rest: Color,
    /// Destructive: lights [`CHIP_HOVER_WARN`] rather than [`CHIP_HOVER`].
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
            bevy::input::mouse::MouseScrollUnit::Pixel => w.y,
        })
        .sum();
    if dy == 0.0 {
        return;
    }
    let Ok(window) = windows.single() else { return };
    let Some(cursor) = window.cursor_position() else { return };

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
            winner = Some((area, scroll, overflow));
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
    mut chips: Query<(&Hovered, Has<Pressed>, &ChipBase, &mut BackgroundColor)>,
) {
    for (hovered, pressed, base, mut bg) in &mut chips {
        let want = if pressed {
            CHIP_PRESS
        } else if hovered.get() {
            if base.warn {
                CHIP_HOVER_WARN
            } else {
                CHIP_HOVER
            }
        } else {
            base.rest
        };
        if bg.0 != want {
            *bg = BackgroundColor(want);
        }
    }
}

/// A horizontal rule between sections of a panel.
pub fn divider() -> impl Bundle {
    (
        Node {
            width: Val::Percent(100.0),
            height: Val::Px(1.0),
            margin: UiRect::vertical(Val::Px(4.0)),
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
// counters) is nav | main | detail, at fixed FRACTIONS of the window: 1/6, 1/2, 1/3, which
// sum to exactly 1.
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

/// The full-width row the three columns live in. Full width is the point: the row cannot
/// resize with its contents, so nothing inside it can shift sideways.
pub fn columns() -> impl Bundle {
    Node {
        // VIEWPORT width, not percent: as a flex item of the scrim a percentage width still
        // got shrunk to fit its own content, so the columns came out at about half the share
        // they claim. `Vw` is measured against the window and cannot be negotiated away.
        width: Val::Vw(100.0),
        flex_shrink: 0.0,
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::FlexStart,
        justify_content: JustifyContent::Center,
        column_gap: Val::Px(14.0),
        padding: UiRect::axes(Val::Px(18.0), Val::Px(0.0)),
        ..default()
    }
}

/// `columns`, with a HEIGHT that does not depend on what is in the columns.
///
/// ⚠️ **THE CONVENTION FIXES THE HORIZONTAL AXIS AND LEFT THE VERTICAL ONE FREE, WHICH IS
/// THE SAME BUG.** A cascade screen centres its columns row vertically, and the row is as
/// tall as its tallest column — so a detail column that describes whatever is HOVERED
/// re-measures the row on every hover, and every column, including the one the cursor is
/// over, slides up or down. Reported from play on the Drill Yard as *"everyone is kinda
/// bouncing around as you highlight them"*.
///
/// Opt-in rather than the default: a counter with three rows in it would become a
/// window-height pane of empty glass. Reach for this on any screen whose detail column
/// changes with the cursor. Pair it with [`column`], which fills the height it is given and
/// scrolls its own overflow — so nothing outside a column can move when its contents change.
pub fn columns_fixed(height: Val) -> impl Bundle {
    Node {
        width: Val::Vw(100.0),
        height,
        flex_shrink: 0.0,
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Stretch,
        justify_content: JustifyContent::Center,
        column_gap: Val::Px(14.0),
        padding: UiRect::axes(Val::Px(18.0), Val::Px(0.0)),
        ..default()
    }
}

/// One column of the convention, as a frosted panel. `frac` is one of the `COL_*` constants.
pub fn column(frac: f32) -> impl Bundle {
    // Nothing shrinks. A column that can shrink does, the moment its neighbour has more
    // content than it — which is the drift this convention exists to stop. Main is the only
    // one that GROWS, so it absorbs whatever the floors leave over.
    let (min, grow) = if frac == COL_MAIN {
        (Val::Px(0.0), 1.0)
    } else if frac == COL_NAV {
        (Val::Px(COL_NAV_MIN), 0.0)
    } else {
        (Val::Px(COL_DETAIL_MIN), 0.0)
    };
    let shrink = 0.0;
    (
        Node {
            border_radius: BorderRadius::all(Val::Px(RADIUS)),
            width: Val::Percent(frac),
            min_width: min,
            flex_grow: grow,
            flex_shrink: shrink,
            // Fills a row that HAS a height (`columns_fixed`); against the auto-height row
            // `columns` gives it, a percentage resolves to auto and this is a no-op.
            height: Val::Percent(100.0),
            max_height: Val::Vh(92.0),
            overflow: Overflow::scroll_y(),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(8.0),
            padding: UiRect::all(Val::Px(18.0)),
            border: UiRect::all(Val::Px(BORDER)),
            ..default()
        },
        BackgroundColor(GLASS),
        BorderColor::all(EDGE),
    )
}

/// A column slot that holds nothing — same width as `column`, no frosting. Keeps the
/// geometry when a detail panel has nothing to show, so its neighbours never move.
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

    /// The look has rules, and a rule nobody checks is a rule that drifts. These
    /// are the ones that make the family read as a family.
    #[test]
    fn every_menu_surface_is_glass_not_a_wall() {
        for (name, c) in [("GLASS", GLASS), ("GLASS_DEEP", GLASS_DEEP), ("GLASS_THIN", GLASS_THIN)] {
            let a = c.alpha();
            assert!(a < 1.0, "{name} is opaque — you cannot see the world through it");
            assert!(a >= 0.5, "{name} is too thin to read small text over a bright biome");
        }
        // Nested goes DEEPER, never lighter: depth has to read as depth.
        assert!(
            GLASS_DEEP.to_linear().red < GLASS.to_linear().red,
            "an inset box is lighter than the panel holding it"
        );
        // A HUD panel is thinner than a modal one, because it shares the screen.
        assert!(GLASS_THIN.alpha() < GLASS.alpha());
        // The scrim dims without blacking out.
        assert!(SCRIM.alpha() > 0.2 && SCRIM.alpha() < 0.7);
    }

    #[test]
    fn selected_reads_stronger_than_unselected() {
        // Selection is a gold wash, so it must be warmer than the cold glass it sits
        // on — alpha alone would not distinguish it.
        let (on, off) = (CHIP_ON.to_linear(), CHIP_OFF.to_linear());
        assert!(on.red > off.red && on.blue < on.red, "the selected chip is not a gold wash");
        assert!(CHIP_HOVER.alpha() > CHIP_OFF.alpha());
        assert_eq!(CHIP_ON, ACTIVE, "two definitions of 'selected'");
    }

    /// **EVERY INTERACTIVE SURFACE CARRIES ITS OWN REST COLOUR**, and it is the one it was
    /// spawned with.
    ///
    /// This is what makes hover a property of the widget instead of a list of screens that
    /// remembered to implement it — the list the whole of Last City was missing from. It
    /// spawns each helper into a real `World` rather than asserting on the source, because
    /// the failure being guarded is a *bundle* that drifts from its own `BackgroundColor`:
    /// a chip whose `ChipBase` says one thing and whose fill says another comes back to the
    /// WRONG colour the first time a cursor crosses it, which is precisely the bug the
    /// Equip tab's worn rows had.
    #[test]
    fn every_chip_repaints_back_to_the_fill_it_was_spawned_with() {
        let mut world = World::new();
        for on in [true, false] {
            let cases: Vec<(&str, Entity)> = vec![
                ("chip", world.spawn(chip(on)).id()),
                ("chip_sized", world.spawn(chip_sized(on, Val::Px(80.0))).id()),
                ("chip_warn", world.spawn(chip_warn(on)).id()),
                ("chip_sized_warn", world.spawn(chip_sized_warn(on, Val::Px(34.0))).id()),
                ("row_chip", world.spawn(row_chip(on)).id()),
                ("inset", world.spawn(inset(on)).id()),
            ];
            for (name, e) in cases {
                let base = *world
                    .get::<ChipBase>(e)
                    .unwrap_or_else(|| panic!("{name}({on}) has no ChipBase, so it can never \
                                               light under the cursor"));
                let fill = world.get::<BackgroundColor>(e).unwrap().0;
                assert_eq!(
                    base.rest, fill,
                    "{name}({on}) would repaint back to a colour it was never drawn in"
                );
                assert_eq!(
                    base.warn,
                    name.ends_with("warn"),
                    "{name}({on}) disagrees with itself about being destructive"
                );
            }
        }
    }

    /// Hover, press and rest have to be three READABLE states: two that land on the same
    /// colour is a control that says nothing when you press it, which is where this whole
    /// complaint started.
    #[test]
    fn a_chip_says_something_different_when_hovered_and_when_held() {
        for rest in [CHIP_ON, CHIP_OFF, GLASS_DEEP] {
            assert_ne!(rest, CHIP_HOVER);
            assert_ne!(rest, CHIP_PRESS);
        }
        assert_ne!(CHIP_HOVER, CHIP_PRESS);
        assert_ne!(CHIP_HOVER, CHIP_HOVER_WARN);
        // Pressing is the loudest of the three — it is the only one that means "this is
        // happening" rather than "this could happen".
        assert!(CHIP_PRESS.alpha() > CHIP_HOVER.alpha());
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

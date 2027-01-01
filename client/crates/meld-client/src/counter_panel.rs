//! What a counter looks like: the keeper on the left, the goods on the shelf, and the one in
//! your hand on the right. Every shop, forge and board is a [`CounterView`] drawn here.

use bevy::prelude::*;
use bevy::ui_widgets::Button;

use crate::city::{
    CounterCloseButton, CounterCommitButton, CounterList, CounterNavButton, CounterPick,
    CounterQtyButton, CounterRow, CounterRowButton, CounterView, CurrentRow, Shape,
};
use crate::glass;
use crate::icons::{spawn_icon, Art};
use crate::world_render::WorldAssets;

const TILE: f32 = 128.0;
const NOTICE: f32 = 172.0;

/// The centring layer a counter's window sits in, clear of the line at the foot of the screen.
pub(crate) fn stage() -> impl Bundle {
    (
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            padding: UiRect::bottom(Val::Px(56.0)),
            ..default()
        },
        BackgroundColor(glass::SCRIM),
    )
}

/// The name of a window, on a plaque over its top edge.
pub(crate) fn plaque(window: &mut ChildSpawnerCommands, name: &str) {
    window
        .spawn(Node {
            position_type: PositionType::Absolute,
            top: Val::Px(-24.0),
            left: Val::Px(0.0),
            width: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|p| {
            p.spawn(glass::hud(Val::Auto)).with_children(|sign| {
                sign.spawn(glass::text(name, 20.0, glass::TITLE));
            });
        });
}

/// Which row the detail side is about: the one picked, else the one the keys are on.
pub(crate) fn focus(view: &CounterView, pick: &CounterPick) -> Option<usize> {
    if pick.emptied() {
        return None;
    }
    pick.row.filter(|i| *i < view.rows.len()).or_else(|| view.rows.iter().position(|r| r.current))
}

pub(crate) fn draw(
    stage: &mut ChildSpawnerCommands,
    view: &CounterView,
    pick: &CounterPick,
    scrolled: ScrollPosition,
    roster: &crate::PartyRoster,
    wa: Option<&WorldAssets>,
) {
    let on = focus(view, pick);
    stage.spawn(glass::columns_fixed(Val::Vh(76.0))).with_children(|window| {
        plaque(window, &view.title);
        window.spawn(glass::column(glass::COL_NAV)).with_children(|side| keeper_side(side, view, wa));
        window.spawn((glass::column(glass::COL_MAIN), CounterList, scrolled)).with_children(|shelf| {
            if view.rows.is_empty() {
                slip(shelf, &view.detail);
            }
            for run in runs(&view.rows) {
                if let Some((name, face)) = &view.rows[run.start].section {
                    heading(shelf, name, face.as_ref(), wa);
                }
                shelf.spawn(shelf_node(view.rows[run.start].shape)).with_children(|line| {
                    for i in run {
                        goods(line, i, &view.rows[i], on == Some(i), wa);
                    }
                });
            }
        });
        window.spawn(glass::column(glass::COL_DETAIL)).with_children(|hand| {
            match on {
                Some(i) => in_hand(hand, &view.rows[i], pick.qty.max(1), roster, wa),
                None if view.rows.is_empty() => {}
                None => slip(hand, &view.detail),
            }
        });
    });
}

/// The part of a column that gives way when there is more of it than room.
fn scrolling() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(8.0),
        flex_grow: 1.0,
        flex_basis: Val::Px(0.0),
        min_height: Val::Px(0.0),
        overflow: Overflow::scroll_y(),
        ..default()
    }
}

fn keeper_side(side: &mut ChildSpawnerCommands, view: &CounterView, wa: Option<&WorldAssets>) {
    // The tabs scroll and Leave does not, so no list can push it off a small window.
    side.spawn(scrolling())
    .with_children(|side| {
        let face = match view.nav.len() {
            0..=6 => Some(120.0),
            7..=9 => Some(72.0),
            _ => None,
        };
        if let Some(face) = face {
            side.spawn((
                Node { width: Val::Percent(100.0), justify_content: JustifyContent::Center, margin: UiRect::top(Val::Px(18.0)), flex_shrink: 0.0, ..default() },
            ))
            .with_children(|p| {
                p.spawn(glass::niche(face + 16.0, false)).with_children(|n| Art::Npc(view.keeper).draw(n, wa, face));
            });
        }
        if let Some(chits) = view.purse {
            side.spawn(Node { justify_content: JustifyContent::Center, flex_shrink: 0.0, ..default() }).with_children(|p| {
                p.spawn(glass::tag()).with_children(|t| {
                    spawn_icon(t, wa, "chits", 24.0);
                    t.spawn(glass::text(chits.to_string(), 18.0, glass::INK));
                });
            });
        }
        slip(side, &view.says);
        for (i, t) in view.nav.iter().enumerate() {
            if t.action.is_none() {
                side.spawn((glass::text(t.label.clone(), 14.0, glass::DIM), TextLayout::justify(Justify::Center)));
                continue;
            }
            side.spawn((Button, CounterNavButton(i), glass::row_chip(t.on))).with_children(|b| {
                b.spawn(glass::text(t.label.clone(), 18.0, if t.on { glass::TITLE } else { glass::TEXT }));
            });
        }
    });
    side.spawn((Button, CounterCloseButton, glass::row_chip(false))).with_children(|b| {
        b.spawn(glass::text("Leave", 18.0, glass::TEXT));
        b.spawn(glass::text("Esc", 14.0, glass::DIM));
    });
}

/// The stretches of rows drawn alike, broken where a section starts.
fn runs(rows: &[CounterRow]) -> Vec<std::ops::Range<usize>> {
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        match out.last_mut() {
            Some(run) if r.section.is_none() && rows[run.start].shape == r.shape => run.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

fn shelf_node(shape: Shape) -> Node {
    let row = Node {
        width: Val::Percent(100.0),
        column_gap: Val::Px(10.0),
        row_gap: Val::Px(10.0),
        flex_shrink: 0.0,
        ..default()
    };
    match shape {
        Shape::Row => Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(6.0), ..row },
        _ => Node { flex_wrap: FlexWrap::Wrap, ..row },
    }
}

pub(crate) fn heading(shelf: &mut ChildSpawnerCommands, name: &str, face: Option<&Art>, wa: Option<&WorldAssets>) {
    shelf
        .spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(8.0), margin: UiRect::top(Val::Px(6.0)), flex_shrink: 0.0, ..default() })
        .with_children(|h| {
            if let Some(face) = face {
                face.draw(h, wa, 36.0);
            }
            h.spawn(glass::text(name, 18.0, glass::TITLE));
        });
}

/// What a row is of, with a small picture of the hero whose it is in the corner.
fn picture(b: &mut ChildSpawnerCommands, r: &CounterRow, side: f32, wa: Option<&WorldAssets>) {
    let Some(art) = &r.art else { return };
    let Some(whose) = &r.whose else { return art.draw(b, wa, side) };
    b.spawn(Node { width: Val::Px(side), height: Val::Px(side), flex_shrink: 0.0, ..default() }).with_children(|p| {
        art.draw(p, wa, side);
        let at = Node { position_type: PositionType::Absolute, right: Val::Px(-side * 0.22), bottom: Val::Px(-side * 0.12), ..default() };
        p.spawn(at).with_children(|c| Art::Class(whose.clone()).draw(c, wa, (side * 0.75).max(32.0)));
    });
}

fn goods(line: &mut ChildSpawnerCommands, i: usize, r: &CounterRow, on: bool, wa: Option<&WorldAssets>) {
    let mut thing = match r.shape {
        Shape::Row => line.spawn(glass::row_chip(on)),
        Shape::Tile => line.spawn(glass::tile(on, TILE)),
        Shape::Notice => line.spawn(glass::notice(on, NOTICE)),
    };
    thing.insert((Button, CounterRowButton(i)));
    if on {
        thing.insert(CurrentRow);
    }
    let ink = match (r.enabled, on) {
        (_, true) => glass::TITLE,
        (true, _) => glass::TEXT,
        (false, _) => glass::DIM,
    };
    thing.with_children(|b| match r.shape {
        Shape::Row => {
            picture(b, r, 34.0, wa);
            for face in &r.faces {
                face.draw(b, wa, 36.0);
            }
            b.spawn(glass::text(r.name.clone(), 18.0, ink));
            b.spawn(Node { flex_grow: 1.0, ..default() });
            if let Some((left, of)) = r.wear {
                bar(b, left, of);
            }
            if !r.tag.is_empty() {
                let ink = match r.wear {
                    _ if on => glass::TITLE,
                    Some((left, of)) if left < of => glass::WARN,
                    _ => glass::TEXT,
                };
                b.spawn(glass::text(r.tag.clone(), 18.0, ink));
            }
        }
        Shape::Tile => {
            corner(b, &r.key, true);
            let word = match r.have {
                Some(n) if n > 0 => format!("have {n}"),
                _ if r.count > 1 => format!("\u{d7}{}", r.count),
                _ => String::new(),
            };
            corner(b, &word, false);
            // Under the two corners, where words may be.
            b.spawn(Node { margin: UiRect::top(Val::Px(8.0)), ..default() }).with_children(|b| picture(b, r, 48.0, wa));
            b.spawn((
                glass::text(r.name.clone(), 14.0, r.ink.unwrap_or(ink)),
                TextLayout::justify(Justify::Center),
                // As wide as the tile, so the height it is given is the height it wraps to and a
                // long name never runs under the price.
                Node { width: Val::Percent(100.0), min_height: Val::Px(36.0), flex_shrink: 0.0, ..default() },
            ));
            b.spawn(glass::tag()).with_children(|t| match (r.unit_price, r.lock) {
                (_, Some(level)) => {
                    spawn_icon(t, wa, "ui_lock", 18.0);
                    t.spawn(glass::text(level.to_string(), 14.0, glass::INK_WARN));
                }
                (0, _) => {
                    let (have, need) = r.needs.iter().fold((true, 0), |(ok, n), (_, h, w)| (ok && h >= w, n + w));
                    let word = if need == 0 || !r.tag.is_empty() { r.tag.clone() } else if have { "ready".into() } else { "short".into() };
                    t.spawn(glass::text(word, 14.0, if have { glass::INK_GOOD } else { glass::INK_WARN }));
                }
                (price, _) => {
                    spawn_icon(t, wa, "chits", 18.0);
                    t.spawn(glass::text(price.to_string(), 14.0, if r.enabled { glass::INK } else { glass::INK_WARN }));
                }
            });
        }
        Shape::Notice => {
            if let Some(art) = &r.art {
                art.draw(b, wa, if matches!(art, Art::Item(_)) { 72.0 } else { 96.0 });
            }
            b.spawn((
                glass::text(r.name.clone(), 14.0, glass::INK),
                TextLayout::justify(Justify::Center),
                Node { min_height: Val::Px(36.0), ..default() },
            ));
            let ink = match (r.enabled, r.verb.is_empty()) {
                (false, _) => glass::INK_DIM,
                (true, true) => glass::INK,
                (true, false) => glass::INK_GOOD,
            };
            b.spawn(glass::text(r.tag.clone(), 18.0, ink));
            b.spawn(Node { flex_grow: 1.0, ..default() });
            pays(b, &r.pays, glass::INK, wa);
        }
    });
}

fn corner(b: &mut ChildSpawnerCommands, word: &str, left: bool) {
    if word.is_empty() {
        return;
    }
    let mut at = Node { position_type: PositionType::Absolute, top: Val::Px(6.0), ..default() };
    if left {
        at.left = Val::Px(10.0);
    } else {
        at.right = Val::Px(10.0);
    }
    b.spawn((glass::text(word, 14.0, if left { glass::DIM } else { glass::TITLE }), at));
}

pub(crate) fn bar(b: &mut ChildSpawnerCommands, left: i32, of: i32) {
    let share = (left.max(0) as f32 / of.max(1) as f32).min(1.0);
    let fill = if share > 0.6 { glass::GOOD } else if share > 0.25 { glass::TITLE } else { glass::WARN };
    b.spawn((
        Node { width: Val::Px(110.0), height: Val::Px(12.0), padding: UiRect::all(Val::Px(2.0)), flex_shrink: 0.0, ..default() },
        BackgroundColor(glass::GLASS_DEEP),
    ))
    .with_children(|t| {
        t.spawn((Node { width: Val::Percent(share * 100.0), height: Val::Percent(100.0), ..default() }, BackgroundColor(fill)));
    });
}

pub(crate) fn pays(b: &mut ChildSpawnerCommands, what: &[(String, i64)], ink: Color, wa: Option<&WorldAssets>) {
    if what.is_empty() {
        return;
    }
    b.spawn(Node { align_items: AlignItems::Center, justify_content: JustifyContent::Center, column_gap: Val::Px(5.0), ..default() }).with_children(|p| {
        for (kind, n) in what {
            spawn_icon(p, wa, kind, 24.0);
            if *n > 1 {
                p.spawn(glass::text(n.to_string(), 14.0, ink));
            }
        }
    });
}

pub(crate) fn slip(hand: &mut ChildSpawnerCommands, lines: &[String]) {
    if lines.iter().all(String::is_empty) {
        return;
    }
    hand.spawn(glass::paper(Val::Percent(100.0))).with_children(|p| {
        for line in lines.iter().filter(|l| !l.is_empty()) {
            p.spawn(glass::text(line.clone(), 14.0, glass::INK));
        }
    });
}

/// What an item really does, and what that comes to for each hero.
pub(crate) fn does(col: &mut ChildSpawnerCommands, kind: &str, roster: &crate::PartyRoster) {
    for (i, line) in roster.supply_lines(kind).into_iter().enumerate() {
        let (size, ink) = if i == 0 { (16.0, glass::GOOD) } else { (14.0, glass::TEXT) };
        col.spawn((glass::text(line, size, ink), TextLayout::justify(Justify::Center)));
    }
}

/// The thing being looked at, and the one button that acts on it.
fn in_hand(hand: &mut ChildSpawnerCommands, r: &CounterRow, qty: i32, roster: &crate::PartyRoster, wa: Option<&WorldAssets>) {
    let centre = || Node {
        width: Val::Percent(100.0),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        column_gap: Val::Px(10.0),
        flex_shrink: 0.0,
        ..default()
    };
    // This part scrolls, so nothing written about a thing can end up under the button.
    hand.spawn(scrolling()).with_children(|hand| {
        if let Some(art) = &r.art {
            hand.spawn(centre()).with_children(|p| {
                p.spawn(glass::niche(128.0, true)).with_children(|n| {
                    picture(n, r, if matches!(art, Art::Item(_)) { 96.0 } else { 112.0 }, wa);
                });
            });
        } else if !r.faces.is_empty() {
            hand.spawn(centre()).with_children(|p| {
                for face in &r.faces {
                    face.draw(p, wa, 72.0);
                }
            });
        }
        hand.spawn((glass::text(r.name.clone(), 20.0, glass::TITLE), TextLayout::justify(Justify::Center)));
        if !r.sub.is_empty() {
            hand.spawn((glass::text(r.sub.clone(), 14.0, glass::GOOD), TextLayout::justify(Justify::Center)));
        }
        if let Some(kind) = r.supply {
            does(hand, kind, roster);
        }
        slip(hand, &r.describe);
        for (kind, have, need) in &r.needs {
            hand.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(10.0), flex_shrink: 0.0, ..default() }).with_children(|n| {
                n.spawn(glass::niche(40.0, false)).with_children(|s| spawn_icon(s, wa, kind, 28.0));
                n.spawn(glass::text(crate::icons::display_name(kind), 14.0, glass::TEXT));
                n.spawn(Node { flex_grow: 1.0, ..default() });
                n.spawn(glass::text(format!("{have}/{need}"), 18.0, if have >= need { glass::GOOD } else { glass::WARN }));
            });
        }
        pays(hand, &r.pays, glass::TITLE, wa);
    });
    if !r.blocked.is_empty() {
        let whole = r.wear.is_some_and(|(left, of)| left >= of);
        let ink = if whole { glass::GOOD } else { glass::WARN };
        hand.spawn((glass::text(r.blocked.clone(), 14.0, ink), TextLayout::justify(Justify::Center)));
    }
    if !r.enabled || r.verb.is_empty() {
        return;
    }
    if r.countable {
        hand.spawn(centre()).with_children(|q| {
            for (by, word) in [(-1, "-"), (1, "+")] {
                q.spawn((Button, CounterQtyButton(by), glass::chip_sized(false, Val::Px(44.0)))).with_child(glass::text(word, 20.0, glass::TEXT));
                if by < 0 {
                    q.spawn((
                        glass::text(qty.to_string(), 20.0, glass::TITLE),
                        TextLayout::justify(Justify::Center),
                        Node { min_width: Val::Px(44.0), ..default() },
                    ));
                }
            }
        });
    }
    hand.spawn((Button, CounterCommitButton, glass::row_chip(true))).with_children(|b| {
        b.spawn(Node { flex_grow: 1.0, ..default() });
        b.spawn(glass::text(r.verb.clone(), 20.0, glass::TITLE));
        if r.unit_price > 0 {
            spawn_icon(b, wa, "chits", 24.0);
            b.spawn(glass::text((r.unit_price * i64::from(qty)).to_string(), 20.0, glass::TITLE));
        }
        b.spawn(Node { flex_grow: 1.0, ..default() });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shelf_breaks_where_the_shape_or_the_section_does() {
        let row = |shape, section: bool| CounterRow {
            shape,
            section: section.then(|| ("x".to_string(), None)),
            ..CounterRow::new("", "")
        };
        let rows = [row(Shape::Tile, true), row(Shape::Tile, false), row(Shape::Tile, true), row(Shape::Row, false)];
        assert_eq!(runs(&rows), vec![0..2, 2..3, 3..4]);
        assert!(runs(&[]).is_empty());
    }
}

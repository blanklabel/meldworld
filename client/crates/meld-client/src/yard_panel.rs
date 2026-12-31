//! The Drill Yard: the four you are taking down, everyone you could take instead, and what
//! the one under the cursor is like. Press a hero, then press who they should be.

use super::*;

use bevy::ui_widgets::Button;

use crate::city::{
    LoadoutDeleteButton, LoadoutLoadButton, LoadoutNameLabel, LoadoutNameText, LoadoutRenameButton,
    LoadoutSaveButton, PartyClassButton, PartyDoneButton, PartySlotButton, PartySlotHeroName,
    YardGearButton, YardRenameButton,
};
use crate::counter_panel::{heading, plaque, stage};
use crate::icons::{spawn_icon, Art};
use crate::screens::class_info;

#[derive(Component)]
pub(crate) struct PartyPanelRoot;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) enum YardSide {
    Saved,
    Party,
    Class,
}

const HERO_W: f32 = 132.0;
const CLASS_W: f32 = 104.0;

/// Open and close the window. Its three sides fill themselves, so one changing under the
/// cursor never rebuilds the other two.
pub(crate) fn party_panel(
    mut commands: Commands,
    mut city: ResMut<CityUi>,
    existing: Query<Entity, With<PartyPanelRoot>>,
    mut was_open: Local<bool>,
) {
    if city.party_open == *was_open {
        return;
    }
    *was_open = city.party_open;
    // The panel owns the name field, so no way in or out can leave a rename armed.
    city.loadout_rename = None;
    city.loadout_name.clear();
    for e in &existing {
        commands.entity(e).despawn();
    }
    if !city.party_open {
        return;
    }
    commands.spawn((PartyPanelRoot, stage())).with_children(|p| {
        p.spawn(glass::columns_fixed(Val::Vh(80.0))).with_children(|window| {
            plaque(window, "The Drill Yard");
            window.spawn((YardSide::Saved, glass::column(glass::COL_NAV)));
            window.spawn((YardSide::Party, glass::column(glass::COL_MAIN)));
            window.spawn((YardSide::Class, glass::column(glass::COL_DETAIL)));
            // On the frame, so no window is small enough to scroll the way out off the page.
            window
                .spawn(Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Px(-22.0),
                    width: Val::Percent(100.0),
                    left: Val::Px(0.0),
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|foot| {
                    foot.spawn((Button, PartyDoneButton, glass::chip_sized(true, Val::Px(180.0))))
                        .with_child(glass::text("Done", 20.0, glass::TITLE));
                });
        });
    });
}

pub(crate) fn fill_party_panel(
    mut commands: Commands,
    city: Res<CityUi>,
    unlocks: Res<UnlocksRes>,
    session: Res<Session>,
    rename: Res<HeroRename>,
    hero_names: Res<AccountHeroNames>,
    worn: Res<crate::wardrobe::Wardrobe>,
    loadouts: Res<LoadoutData>,
    wa: Option<Res<WorldAssets>>,
    sides: Query<(Entity, &YardSide)>,
    mut drawn: Local<std::collections::HashMap<Entity, u64>>,
) {
    if sides.is_empty() {
        drawn.clear();
        return;
    }
    let art = wa.is_some();
    let focus = if city.yard_focus.is_empty() {
        session.party.first().map_or("explorer", |s| s.as_str())
    } else {
        city.yard_focus.as_str()
    };
    for (e, side) in &sides {
        let key = match side {
            YardSide::Saved => glass::redraw_key(&(
                art,
                loadouts.list.iter().map(|l| (&l.name, &l.classes)).collect::<Vec<_>>(),
            )),
            YardSide::Party => glass::redraw_key(&(
                art,
                (&unlocks.owned, unlocks.party_slots, &session.party, session.party_cursor),
                (rename.slot, &hero_names.names, &worn.0.heroes),
            )),
            YardSide::Class => glass::redraw_key(&(art, focus)),
        };
        if drawn.insert(e, key) == Some(key) {
            continue;
        }
        commands.entity(e).despawn_children().with_children(|col| match side {
            YardSide::Saved => saved_side(col, &loadouts, wa.as_deref()),
            YardSide::Party => party_side(col, &unlocks, &session, &hero_names, &worn, wa.as_deref()),
            YardSide::Class => class_side(col, class_info(focus), wa.as_deref()),
        });
    }
}

fn saved_side(nav: &mut ChildSpawnerCommands, loadouts: &LoadoutData, wa: Option<&WorldAssets>) {
    heading(nav, "Saved", None, wa);
    for l in &loadouts.list {
        nav.spawn((Button, LoadoutLoadButton(l.name.clone()), glass::inset(false))).with_children(|b| {
            b.spawn(glass::text(l.name.clone(), 14.0, glass::TEXT));
            b.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|row| {
                for class in &l.classes {
                    Art::Class(class.clone()).draw(row, wa, 34.0);
                }
            });
        });
        nav.spawn(Node { column_gap: Val::Px(4.0), justify_content: JustifyContent::FlexEnd, flex_shrink: 0.0, ..default() })
            .with_children(|row| {
                row.spawn((Button, LoadoutRenameButton(l.name.clone()), glass::chip(false)))
                    .with_child(glass::text("rename", 14.0, glass::DIM));
                row.spawn((Button, LoadoutDeleteButton(l.name.clone()), glass::chip_warn(false)))
                    .with_child(glass::text("x", 14.0, glass::WARN));
            });
    }
    nav.spawn(Node { flex_grow: 1.0, ..default() });
    nav.spawn((LoadoutNameLabel, glass::text("", 14.0, glass::DIM)));
    // Its height is fixed: an empty field's text has none for half of every blink, and the
    // box would shut and open in time with the caret.
    nav.spawn((
        Node {
            width: Val::Percent(100.0),
            height: Val::Px(36.0),
            align_items: AlignItems::Center,
            padding: UiRect::horizontal(Val::Px(12.0)),
            flex_shrink: 0.0,
            ..default()
        },
        glass::Skin::Slot.node(),
    ))
    .with_children(|f| {
        f.spawn((LoadoutNameText, glass::text("", 14.0, glass::TEXT)));
    });
    nav.spawn((Button, LoadoutSaveButton, glass::row_chip(false)))
        .with_child(glass::text("Save party", 14.0, glass::TEXT));
}

fn party_side(
    main: &mut ChildSpawnerCommands,
    unlocks: &UnlocksRes,
    session: &Session,
    hero_names: &AccountHeroNames,
    worn: &crate::wardrobe::Wardrobe,
    wa: Option<&WorldAssets>,
) {
    let slots = (unlocks.party_slots.max(1) as usize).min(4);
    let shelf = || Node {
        width: Val::Percent(100.0),
        flex_wrap: FlexWrap::Wrap,
        justify_content: JustifyContent::Center,
        column_gap: Val::Px(8.0),
        row_gap: Val::Px(8.0),
        flex_shrink: 0.0,
        ..default()
    };
    // Four across at any window size, so the party never breaks onto a second line.
    let cell = || Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(5.0), flex_grow: 1.0, flex_basis: Val::Px(0.0), max_width: Val::Px(HERO_W), ..default() };
    main.spawn(Node { flex_wrap: FlexWrap::NoWrap, ..shelf() }).with_children(|row| {
        for i in 0..4 {
            if i >= slots {
                row.spawn((
                    Node { align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..cell() },
                    glass::Skin::Slot.tinted(Color::srgb(0.6, 0.58, 0.58)),
                ))
                .with_children(|c| spawn_icon(c, wa, "ui_lock", 48.0));
                continue;
            }
            let class = session.party.get(i).map_or("explorer", |s| s.as_str());
            let name = hero_names.names.get(i).cloned().filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Hero {}", i + 1));
            let on = i == session.party_cursor;
            row.spawn(cell()).with_children(|cell| {
                let mut hero = cell.spawn((Button, PartySlotButton(i), glass::tile(on, HERO_W)));
                hero.entry::<Node>().and_modify(|mut n| n.width = Val::Percent(100.0));
                hero.with_children(|c| {
                    worn.hero(class, i).draw(c, wa, 96.0);
                    c.spawn((PartySlotHeroName(i), glass::text(name, 18.0, if on { glass::TITLE } else { glass::TEXT })));
                    c.spawn(glass::text(class_info(class).name, 14.0, glass::DIM));
                });
                cell.spawn((Button, YardGearButton(i), glass::chip_sized(false, Val::Percent(100.0)))).with_children(|c| {
                    spawn_icon(c, wa, "shield", 24.0);
                    c.spawn(glass::text("Gear", 18.0, glass::TEXT));
                });
                cell.spawn((Button, YardRenameButton(i), glass::chip_sized(false, Val::Percent(100.0))))
                    .with_child(glass::text("rename", 14.0, glass::DIM));
            });
        }
    });
    main.spawn(glass::divider());
    main.spawn(shelf()).with_children(|row| {
        for key in fieldable_classes(unlocks) {
            let worn = session.party.get(session.party_cursor).is_some_and(|c| c == key);
            row.spawn((Button, PartyClassButton(key), glass::tile(worn, CLASS_W))).with_children(|c| {
                Art::Class(key.to_string()).draw(c, wa, 72.0);
                c.spawn((
                    glass::text(class_info(key).name, 14.0, if worn { glass::TITLE } else { glass::TEXT }),
                    TextLayout::justify(Justify::Center),
                ));
            });
        }
    });
}

fn class_side(d: &mut ChildSpawnerCommands, class: &'static crate::ClassInfo, wa: Option<&WorldAssets>) {
    d.spawn(Node { width: Val::Percent(100.0), justify_content: JustifyContent::Center, flex_shrink: 0.0, ..default() }).with_children(|p| {
        p.spawn(glass::niche(168.0, true)).with_children(|n| Art::Class(class.key.to_string()).draw(n, wa, 144.0));
    });
    d.spawn((glass::text(class.name, 25.0, glass::TITLE), TextLayout::justify(Justify::Center)));
    crate::counter_panel::slip(d, &[class.role.to_string()]);
    for (name, full, color) in [
        ("HP", class.hp, Color::srgb(0.55, 0.78, 0.36)),
        ("ATK", class.atk, Color::srgb(0.90, 0.42, 0.30)),
        ("SPD", class.spd, Color::srgb(0.46, 0.76, 0.86)),
        ("MAG", class.mag, Color::srgb(0.68, 0.50, 0.92)),
        ("DEF", class.def, Color::srgb(0.62, 0.66, 0.80)),
    ] {
        d.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(6.0), flex_shrink: 0.0, ..default() }).with_children(|r| {
            r.spawn((Node { width: Val::Px(44.0), ..default() }, glass::text(name, 14.0, glass::DIM)));
            for seg in 0..5u8 {
                r.spawn((
                    Node { height: Val::Px(12.0), flex_grow: 1.0, border: UiRect::all(Val::Px(2.0)), ..default() },
                    BorderColor::all(glass::GLASS_DEEP),
                    BackgroundColor(if seg < full { color } else { glass::GLASS_DEEP }),
                ));
            }
        });
    }
    d.spawn(glass::divider());
    crate::menu::passives(d, class.key);
    crate::counter_panel::heading(d, "Skills", None, wa);
    for def in meld_proto::skills::skills_for_class(class.key) {
        d.spawn(Node { justify_content: JustifyContent::SpaceBetween, flex_shrink: 0.0, ..default() }).with_children(|r| {
            r.spawn(glass::text(def.name, 14.0, glass::TEXT));
            r.spawn(glass::text(def.unlock.to_string(), 14.0, glass::DIM));
        });
    }
}

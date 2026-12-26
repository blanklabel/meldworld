//! How the player's own interface looks, and the menu's **Look** page where it is chosen
//! (UX-33). The server keeps it; this draws it.

use bevy::prelude::*;
use bevy::ui::Pressed;
use bevy::ui_widgets::Button;
use meld_client::glass::{self, Skin};
use meld_client::net::ClientCmd;
use meld_proto::styles::{owns, style, Part, StyleDef, Wearing, FIRST, STYLES};

use crate::menu::{MainMenu, MenuSection};
use crate::{NetRes, UnlocksRes};

#[derive(Resource, Clone)]
pub(crate) struct Wardrobe(pub(crate) Wearing);

impl Default for Wardrobe {
    fn default() -> Self {
        let on = crate::flags::style_flag().filter(|s| style(s).is_some()).unwrap_or(FIRST.into());
        Wardrobe(Wearing { menu: on.clone(), wheel: on.clone(), rings: on.clone(), icons: on })
    }
}

impl Wardrobe {
    /// What `part` wears, by its place in `STYLES`: the number the shaders know it by.
    pub(crate) fn nth(&self, part: Part) -> usize {
        STYLES.iter().position(|s| s.key == self.0.on(part)).unwrap_or(0)
    }
}

/// One tile of the page: this style on that part.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub(crate) struct Wear(Part, &'static StyleDef);

impl Wear {
    /// Put it on here at once and tell the server, whose answer is final.
    pub(crate) fn make(self, worn: &mut ResMut<Wardrobe>, owned: &[String], net: &NetRes) {
        let mut next = worn.0.clone();
        if next.wear(self.0, self.1.key, owned) && next != worn.0 {
            worn.0 = next;
            net.0.send(ClientCmd::Wear { part: self.0, style: self.1.key });
        }
    }
}

pub(crate) const ROWS: usize = Part::ALL.len();

/// The arrows on this page: along the looks that are owned. `None` leaves the key to the menu.
pub(crate) fn look_keys(keys: &ButtonInput<KeyCode>, menu: &MainMenu, worn: &Wardrobe, owned: &[String]) -> Option<Wear> {
    if menu.section != Some(MenuSection::Look) || menu.in_nav {
        return None;
    }
    let pressed = |any: &[KeyCode]| i32::from(any.iter().any(|k| keys.just_pressed(*k)));
    let by = pressed(&[KeyCode::ArrowRight, KeyCode::Enter, KeyCode::Space]) - pressed(&[KeyCode::ArrowLeft]);
    let part = *Part::ALL.get(menu.cursor)?;
    if by == 0 {
        return None;
    }
    let mine: Vec<&'static StyleDef> = STYLES.iter().filter(|s| owns(owned, s)).collect();
    let at = mine.iter().position(|s| s.key == worn.0.on(part)).unwrap_or(0) as i32;
    Some(Wear(part, mine[(at + by).rem_euclid(mine.len() as i32) as usize]))
}

pub(crate) fn look_column(col: &mut ChildSpawnerCommands, worn: &Wardrobe, owned: &[String], cursor: Option<usize>) {
    for (row, part) in Part::ALL.into_iter().enumerate() {
        let on = cursor == Some(row);
        col.spawn(glass::inset(on)).with_children(|cell| {
            cell.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(12.0), ..default() }).with_children(|line| {
                line.spawn((
                    Node { width: Val::Px(130.0), flex_shrink: 0.0, ..default() },
                    glass::text(part.label(), 18.0, if on { glass::TITLE } else { glass::TEXT }),
                ));
                for (i, s) in STYLES.iter().enumerate() {
                    let mine = owns(owned, s);
                    let wearing = worn.0.on(part) == s.key;
                    line.spawn((Button, Wear(part, s), glass::chip_sized(wearing, Val::Px(300.0)))).with_children(|tile| {
                        tile.spawn(Node { width: Val::Px(104.0), height: Val::Px(64.0), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() })
                            .with_children(|p| sample(p, part, i));
                        tile.spawn(Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, flex_basis: Val::Px(0.0), row_gap: Val::Px(2.0), ..default() }).with_children(|t| {
                            let ink = if !mine { glass::DIM } else if wearing { glass::TITLE } else { glass::TEXT };
                            t.spawn(glass::text(s.name, 16.0, ink));
                            if wearing {
                                t.spawn(glass::text("On", 14.0, glass::TEXT));
                            } else if !mine {
                                t.spawn(glass::text("Not yet yours", 14.0, glass::DIM));
                            }
                        });
                        if !mine {
                            crate::icons::spawn_icon(tile, None, "ui_lock", 24.0);
                        }
                    });
                }
            });
        });
    }
    for s in STYLES.iter().filter(|s| !owns(owned, s)) {
        if let Some(u) = s.unlock.and_then(meld_proto::unlocks::unlock) {
            col.spawn(glass::text(format!("{}: {}", s.name, u.trigger_text), 16.0, glass::TEXT));
        }
    }
    col.spawn(glass::text("left / right to change it, [Backspace] back. Kept with your account.", 14.0, glass::DIM));
}

/// `part` as `style` draws it.
fn sample(at: &mut ChildSpawnerCommands, part: Part, style: usize) {
    match part {
        Part::Menu => {
            let node = |w: f32, h: f32| Node {
                width: Val::Px(w),
                height: Val::Px(h),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            };
            at.spawn((node(100.0, 64.0), Skin::Frame.of_style(style))).with_child((node(36.0, 16.0), Skin::ButtonOn.of_style(style)));
        }
        Part::Wheel => drop(at.spawn(glass::style_sample(style, false, 64.0))),
        Part::Rings => drop(at.spawn(glass::style_sample(style, true, 64.0))),
        Part::Icons => {
            at.spawn(Node { flex_wrap: FlexWrap::Wrap, justify_content: JustifyContent::Center, width: Val::Px(100.0), ..default() }).with_children(|p| {
                for slot in crate::battle_radial::SLOTS {
                    crate::icons::spawn_icon(p, None, &crate::battle_radial::order_icon(STYLES[style].key, slot.icon), 32.0);
                }
            });
        }
    }
}

fn look_click(pressed: Query<&Wear, Added<Pressed>>, mut worn: ResMut<Wardrobe>, unlocks: Res<UnlocksRes>, net: NonSend<NetRes>) {
    for w in &pressed {
        w.make(&mut worn, &unlocks.owned, &net);
    }
}

fn dress_the_menus(worn: Res<Wardrobe>, mut images: ResMut<Assets<Image>>, mut on: Local<Option<String>>) {
    let want = worn.0.on(Part::Menu);
    if worn.is_changed() && on.as_deref().unwrap_or(FIRST) != want {
        glass::dress(&mut images, want);
        *on = Some(want.to_string());
    }
}

pub(crate) struct WardrobePlugin;

impl Plugin for WardrobePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Wardrobe>().add_systems(Update, (look_click, dress_the_menus).chain());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: KeyCode, cursor: usize, worn: &Wardrobe, owned: &[String]) -> Option<Wear> {
        let mut keys = ButtonInput::default();
        keys.press(key);
        look_keys(&keys, &MainMenu { section: Some(MenuSection::Look), in_nav: false, cursor, ..default() }, worn, owned)
    }

    #[test]
    fn the_arrows_only_ever_land_on_a_look_that_is_owned() {
        let mut worn = Wardrobe(Wearing::default());
        let all: Vec<String> = STYLES.iter().filter_map(|s| s.unlock).map(String::from).collect();
        for (i, part) in Part::ALL.into_iter().enumerate() {
            assert_eq!(press(KeyCode::ArrowRight, i, &worn, &[]), Some(Wear(part, &STYLES[0])));
            assert_eq!(press(KeyCode::ArrowRight, i, &worn, &all), Some(Wear(part, &STYLES[1])));
            assert_eq!(press(KeyCode::ArrowDown, i, &worn, &all), None, "up and down are the menu's");
        }
        worn.0.wear(Part::Menu, STYLES[1].key, &all);
        assert_eq!(press(KeyCode::ArrowRight, 0, &worn, &all), Some(Wear(Part::Menu, &STYLES[0])));
    }

    #[test]
    fn every_style_has_its_pictures() {
        for s in STYLES {
            assert!(glass::has_style(s.key), "{} has no frames", s.key);
            for slot in crate::battle_radial::SLOTS {
                assert!(!crate::icons::filled(&crate::battle_radial::order_icon(s.key, slot.icon)).is_empty());
            }
        }
    }

    /// The shaders know a style by its number.
    #[test]
    fn the_shaders_draw_the_drowned_temple_second() {
        assert_eq!(STYLES[1].key, "drowned_temple");
        for src in [
            include_str!("../assets/shaders/command_wheel.wesl"),
            include_str!("../assets/shaders/feet_ring.wesl"),
            include_str!("../assets/shaders/resource_ring.wesl"),
        ] {
            assert!(src.contains("let drowned = "));
        }
    }
}

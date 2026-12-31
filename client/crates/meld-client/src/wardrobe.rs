//! How the player's own interface and heroes look, and the menu's **Look** page where it is
//! chosen (UX-33, UX-47). The server keeps it; this draws it.

use bevy::prelude::*;
use bevy::ui::Pressed;
use bevy::ui_widgets::Button;
use meld_client::glass::{self, Skin};
use meld_client::net::{ClientCmd, HeroLine};
use meld_proto::styles::{owns, shown, style, HeroLook, Part, StyleDef, Wearing, FIRST, HEROES, SKINS, STYLES};
use meld_proto::unlocks::{unlock, Trigger};

use crate::icons::Art;
use crate::menu::{MainMenu, MenuSection};
use crate::world_render::WorldAssets;
use crate::{NetRes, UnlocksRes};

#[derive(Resource, Clone)]
pub(crate) struct Wardrobe(pub(crate) Wearing);

impl Default for Wardrobe {
    fn default() -> Self {
        let on = crate::flags::style_flag().filter(|s| style(s).is_some()).unwrap_or(FIRST.into());
        let hero = HeroLook { colors: on.clone(), ..default() };
        let heroes = std::array::from_fn(|_| hero.clone());
        Wardrobe(Wearing { menu: on.clone(), wheel: on.clone(), rings: on.clone(), icons: on, heroes })
    }
}

impl Wardrobe {
    /// What `part` wears, by its place in `STYLES`: the number the shaders know it by.
    pub(crate) fn nth(&self, part: Part) -> usize {
        STYLES.iter().position(|s| s.key == self.0.on(part)).unwrap_or(0)
    }

    /// What the hero in this party slot wears.
    pub(crate) fn look(&self, slot: usize) -> HeroLook {
        self.0.heroes.get(slot).cloned().unwrap_or_default()
    }

    /// The picture of the player's own hero in this party slot.
    pub(crate) fn hero(&self, class: &str, slot: usize) -> Art {
        Art::Hero(class.to_string(), self.look(slot))
    }
}

/// One tile of the page: this style, or this skin, on that part.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub(crate) struct Wear(Part, &'static str);

impl Wear {
    /// Put it on here at once and tell the server, whose answer is final.
    pub(crate) fn make(self, worn: &mut ResMut<Wardrobe>, owned: &[String], net: &NetRes) {
        let mut next = worn.0.clone();
        if next.wear(self.0, self.1, owned) && next != worn.0 {
            worn.0 = next;
            net.0.send(ClientCmd::Wear { part: self.0, style: self.1 });
        }
    }
}

/// The parts of the interface. The party's heroes come under them on the page.
const INTERFACE: [Part; 4] = [Part::Menu, Part::Wheel, Part::Rings, Part::Icons];

pub(crate) fn rows(heroes: usize) -> usize {
    INTERFACE.len() + heroes.min(HEROES)
}

/// What a line of the page's list chooses the looks of, and a hero's skin with it.
fn chosen_on(row: usize) -> (Part, Option<Part>) {
    match row.checked_sub(INTERFACE.len()) {
        None => (INTERFACE[row], None),
        Some(slot) => (Part::Hero(slot as u8), Some(Part::Skin(slot as u8))),
    }
}

/// The keys on this page: along the looks that are owned, and along the skins. `None` leaves the
/// key to the menu.
pub(crate) fn look_keys(keys: &ButtonInput<KeyCode>, menu: &MainMenu, worn: &Wardrobe, owned: &[String], heroes: usize) -> Option<Wear> {
    if menu.section != Some(MenuSection::Look) || menu.in_nav || menu.cursor >= rows(heroes) {
        return None;
    }
    let pressed = |any: &[KeyCode]| i32::from(any.iter().any(|k| keys.just_pressed(*k)));
    let (part, skin) = chosen_on(menu.cursor);
    let along = |part: Part, keys: Vec<&'static str>, by: i32| {
        let at = keys.iter().position(|k| *k == worn.0.on(part)).unwrap_or(0) as i32;
        Wear(part, keys[(at + by).rem_euclid(keys.len() as i32) as usize])
    };
    if let Some(skin) = skin.filter(|_| keys.just_pressed(KeyCode::KeyS)) {
        return Some(along(skin, SKINS.iter().map(|(k, _)| *k).collect(), 1));
    }
    let by = pressed(&[KeyCode::ArrowRight, KeyCode::Enter, KeyCode::Space]) - pressed(&[KeyCode::ArrowLeft]);
    (by != 0).then(|| along(part, STYLES.iter().filter(|s| owns(owned, s)).map(|s| s.key).collect(), by))
}

/// The page: the interface and the party down the left, and every look there is for the one in
/// hand.
pub(crate) fn look_column(
    col: &mut ChildSpawnerCommands,
    worn: &Wardrobe,
    owned: &[String],
    heroes: &[HeroLine],
    at: usize,
    in_hand: bool,
    wa: Option<&WorldAssets>,
) {
    let at = at.min(rows(heroes.len()) - 1);
    col.spawn(Node { column_gap: Val::Px(14.0), align_items: AlignItems::FlexStart, ..default() }).with_children(|page| {
        page.spawn(Node { width: Val::Px(214.0), flex_direction: FlexDirection::Column, row_gap: Val::Px(6.0), flex_shrink: 0.0, ..default() })
            .with_children(|list| {
                for row in 0..rows(heroes.len()) {
                    let (open, hero) = (row == at, row.checked_sub(INTERFACE.len()));
                    list.spawn((Button, PartRow(row), glass::row_chip(open))).with_children(|r| {
                        let name = match hero {
                            Some(slot) => {
                                picture(r, 48.0, |r| worn.hero(&heroes[slot].class_key, slot).draw(r, wa, 48.0));
                                heroes[slot].name.clone()
                            }
                            None => {
                                let (part, _) = chosen_on(row);
                                picture(r, 66.0, |r| sample(r, part, worn.nth(part)));
                                part.label().to_string()
                            }
                        };
                        r.spawn(Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() })
                            .with_child(glass::text(name, 16.0, if open && in_hand { glass::TITLE } else { glass::TEXT }));
                    });
                }
            });
        let choices = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), ..default() };
        page.spawn(choices).with_children(|right| {
            let (part, skin) = chosen_on(at);
            let hero = at.checked_sub(INTERFACE.len()).map(|slot| (heroes[slot].class_key.clone(), worn.look(slot)));
            if let (Some(skin), Some((class, look))) = (skin, &hero) {
                let name = SKINS.iter().find(|(k, _)| *k == look.skin).map_or("", |(_, name)| name);
                right.spawn(glass::text(format!("{}: {name}", skin.label()), 16.0, glass::TITLE));
                right.spawn(Node { column_gap: Val::Px(6.0), ..shelf() }).with_children(|strip| {
                    for (key, _) in SKINS {
                        let node = Node { width: Val::Px(SKIN_W), padding: UiRect::all(Val::Px(4.0)), flex_shrink: 0.0, ..default() };
                        strip.spawn((Button, Wear(skin, key), glass::tile(look.skin == *key, SKIN_W))).insert(node).with_children(|t| {
                            Art::Hero(class.clone(), HeroLook { skin: key.to_string(), ..look.clone() }).draw(t, wa, 48.0);
                        });
                    }
                });
                right.spawn(glass::text(part.label(), 16.0, glass::TITLE));
            }
            right.spawn(shelf()).with_children(|grid| {
                for (i, s) in STYLES.iter().enumerate().filter(|(_, s)| shown(owned, s)) {
                    let wearing = worn.0.on(part) == s.key;
                    let words = |t: &mut ChildSpawnerCommands, ink: Color, under: &str| {
                        picture(t, 66.0, |t| match &hero {
                            Some((class, look)) => Art::Hero(class.clone(), HeroLook { colors: s.key.to_string(), ..look.clone() }).draw(t, wa, 64.0),
                            None => sample(t, part, i),
                        });
                        let name = if hero.is_some() && s.key == FIRST { "As drawn" } else { s.name };
                        t.spawn(glass::text(name, 16.0, ink));
                        t.spawn(glass::text(under, 14.0, if wearing { glass::TEXT } else { glass::DIM }));
                    };
                    if owns(owned, s) {
                        grid.spawn((Button, Wear(part, s.key), glass::tile(wearing, TILE_W)))
                            .with_children(|t| words(t, if wearing { glass::TITLE } else { glass::TEXT }, if wearing { "On" } else { "" }));
                    } else {
                        grid.spawn(glass::tile_shut(TILE_W)).with_children(|t| {
                            words(t, glass::DIM, how(s));
                            t.spawn(Node { position_type: PositionType::Absolute, right: Val::Px(6.0), top: Val::Px(6.0), ..default() })
                                .with_children(|l| crate::icons::spawn_icon(l, None, "ui_lock", 24.0));
                        });
                    }
                }
            });
            let skins = if skin.is_some() { "[S] skin   " } else { "" };
            right.spawn(glass::text(format!("up / down  what to change   left / right  its look   {skins}[Backspace] back"), 14.0, glass::DIM));
        });
    });
}

fn shelf() -> Node {
    Node {
        width: Val::Percent(100.0),
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(8.0),
        row_gap: Val::Px(8.0),
        align_items: AlignItems::Stretch,
        ..default()
    }
}

const SKIN_W: f32 = 57.0;
const TILE_W: f32 = 134.0;

/// Which part of the page's list this is.
#[derive(Component)]
pub(crate) struct PartRow(usize);

/// How a look is earned, in the few words a tile has room for.
fn how(s: &StyleDef) -> &'static str {
    match s.unlock.and_then(unlock).map(|u| u.trigger) {
        Some(Trigger::BossBeatenIn { .. }) => "Beat a boss there",
        Some(Trigger::FloorBeatenIn { .. }) => "Beat that floor",
        Some(Trigger::BossBeaten { .. }) => "Beat that boss",
        _ => "",
    }
}

fn picture(at: &mut ChildSpawnerCommands, height: f32, draw: impl FnOnce(&mut ChildSpawnerCommands)) {
    at.spawn(Node {
        width: Val::Px(104.0),
        height: Val::Px(height),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        flex_shrink: 0.0,
        ..default()
    })
    .with_children(draw);
}

/// `part` of the interface as `style` draws it.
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
        Part::Hero(_) | Part::Skin(_) => {}
    }
}

fn part_click(pressed: Query<&PartRow, Added<Pressed>>, mut menu: ResMut<MainMenu>) {
    for row in &pressed {
        menu.in_nav = false;
        menu.cursor = row.0;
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
        app.init_resource::<Wardrobe>().add_systems(Update, (part_click, look_click, dress_the_menus).chain());
    }
}

#[cfg(test)]
mod tests {
    use meld_proto::styles::AS_DRAWN;

    use super::*;

    fn press(key: KeyCode, cursor: usize, worn: &Wardrobe, owned: &[String]) -> Option<Wear> {
        let mut keys = ButtonInput::default();
        keys.press(key);
        look_keys(&keys, &MainMenu { section: Some(MenuSection::Look), in_nav: false, cursor, ..default() }, worn, owned, 2)
    }

    #[test]
    fn the_arrows_only_ever_land_on_a_look_that_is_owned() {
        let mut worn = Wardrobe(Wearing::default());
        let all: Vec<String> = STYLES.iter().filter_map(|s| s.unlock).map(String::from).collect();
        for row in 0..rows(2) {
            let (part, _) = chosen_on(row);
            assert_eq!(press(KeyCode::ArrowRight, row, &worn, &[]), Some(Wear(part, FIRST)));
            assert_eq!(press(KeyCode::ArrowRight, row, &worn, &all), Some(Wear(part, STYLES[1].key)));
            assert_eq!(press(KeyCode::ArrowDown, row, &worn, &all), None, "up and down are the menu's");
        }
        worn.0.wear(Part::Menu, STYLES[1].key, &all);
        assert_eq!(press(KeyCode::ArrowLeft, 0, &worn, &all), Some(Wear(Part::Menu, FIRST)));
        assert_eq!(press(KeyCode::ArrowRight, 0, &worn, &all[..1]), Some(Wear(Part::Menu, FIRST)), "round past the last");
    }

    #[test]
    fn a_hero_has_every_skin_from_the_start_and_nothing_else_has_one() {
        let mut worn = Wardrobe(Wearing::default());
        for (key, _) in SKINS.iter().skip(1).chain([&(AS_DRAWN, "")]) {
            assert_eq!(press(KeyCode::KeyS, 5, &worn, &[]), Some(Wear(Part::Skin(1), key)));
            assert!(worn.0.wear(Part::Skin(1), key, &[]));
        }
        assert_eq!(press(KeyCode::KeyS, 0, &worn, &[]), None);
        assert_eq!(press(KeyCode::KeyS, 6, &worn, &[]), None, "there is no third hero");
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

    #[test]
    fn a_look_not_yet_earned_says_how_on_its_tile() {
        for s in STYLES {
            assert_eq!(how(s).is_empty(), s.unlock.is_none(), "{}", s.key);
        }
    }

    /// The shaders know a style by its number, and draw one they have no name for as the last.
    #[test]
    fn the_shaders_number_the_styles_as_they_are_listed() {
        let src = include_str!("../assets/shaders/ring_styles.wesl");
        let named: Vec<(String, usize)> = src
            .lines()
            .filter_map(|l| l.strip_prefix("const ")?.split_once(": i32 = "))
            .map(|(name, n)| (name.to_lowercase(), n.trim_end_matches(';').parse().unwrap()))
            .collect();
        let listed: Vec<(String, usize)> = STYLES.iter().enumerate().skip(1).map(|(i, s)| (s.key.to_string(), i)).collect();
        assert_eq!(named, listed);
    }
}

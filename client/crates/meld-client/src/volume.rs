//! How loud the player wants it: music, effects and the interface apart, and one mute.
//! The menu's **Sound** column, and the file it is remembered in on this computer.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy::ui::Pressed;
use bevy::ui_widgets::Button;
use meld_client::glass;
use serde::{Deserialize, Serialize};

use crate::menu::{MainMenu, MenuSection};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Knob {
    Music,
    Effects,
    Interface,
}

impl Knob {
    pub(crate) const ALL: [Knob; 3] = [Knob::Music, Knob::Effects, Knob::Interface];

    fn label(self) -> &'static str {
        match self {
            Knob::Music => "Music",
            Knob::Effects => "Effects",
            Knob::Interface => "Interface",
        }
    }

    fn about(self) -> &'static str {
        match self {
            Knob::Music => "The town, the delve and the fight themes.",
            Knob::Effects => "Blows, spells, doors, chests and footsteps.",
            Knob::Interface => "Menus and counters: the clicks, the coins.",
        }
    }
}

/// Steps on each slider. The top one is as loud as the game was mixed.
pub(crate) const STEPS: u8 = 10;

#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Volumes {
    music: u8,
    effects: u8,
    interface: u8,
    muted: bool,
}

impl Default for Volumes {
    fn default() -> Self {
        Volumes { music: STEPS, effects: STEPS, interface: STEPS, muted: false }
    }
}

impl Volumes {
    pub(crate) fn step(&self, knob: Knob) -> u8 {
        match knob {
            Knob::Music => self.music,
            Knob::Effects => self.effects,
            Knob::Interface => self.interface,
        }
        .min(STEPS)
    }

    fn set(&mut self, knob: Knob, step: u8) {
        *match knob {
            Knob::Music => &mut self.music,
            Knob::Effects => &mut self.effects,
            Knob::Interface => &mut self.interface,
        } = step.min(STEPS);
    }

    /// The multiplier for one bus. Curved, because an ear hears halves as steps.
    pub(crate) fn gain(&self, knob: Knob) -> f32 {
        if self.muted || crate::flags::muted_flag() {
            return 0.0;
        }
        (f32::from(self.step(knob)) / f32::from(STEPS)).powf(1.7)
    }

    fn apply(&mut self, turn: Turn) {
        match turn {
            Turn::By(knob, by) => self.set(knob, self.step(knob).saturating_add_signed(by)),
            Turn::To(knob, step) => self.set(knob, step),
            Turn::Mute => self.muted = !self.muted,
        }
    }

    /// Anything missing, damaged or written by another version falls back to what it can read.
    pub(crate) fn read(path: &Path) -> Volumes {
        std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub(crate) fn write(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)
    }

    pub(crate) fn remembered() -> Volumes {
        path().map(|p| Volumes::read(&p)).unwrap_or_default()
    }
}

fn path() -> Option<PathBuf> {
    settings_file("sound.json")
}

/// Where this computer or phone keeps a setting. `MELD_SETTINGS_DIR` moves it. A capture run has no file,
/// so it neither draws with a player's settings nor changes them.
pub(crate) fn settings_file(name: &str) -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(dir) = var("MELD_SETTINGS_DIR") {
        return Some(dir.join(name));
    }
    if crate::flags::muted_flag() {
        return None;
    }
    #[cfg(target_os = "android")]
    if let Some(dir) = bevy::android::ANDROID_APP.get()?.internal_data_path() {
        return Some(dir.join(name));
    }
    let dir = if cfg!(target_os = "windows") {
        var("APPDATA")?
    } else if cfg!(any(target_os = "macos", target_os = "ios")) {
        var("HOME")?.join("Library/Application Support")
    } else {
        var("XDG_CONFIG_HOME").or_else(|| Some(var("HOME")?.join(".config")))?
    };
    Some(dir.join("meldworld").join(name))
}

pub(crate) fn remember(volumes: Res<Volumes>) {
    if !volumes.is_changed() || volumes.is_added() {
        return;
    }
    if let Some(p) = path() {
        if let Err(e) = volumes.write(&p) {
            warn!("could not save the sound settings to {}: {e}", p.display());
        }
    }
}

#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub(crate) enum Turn {
    By(Knob, i8),
    To(Knob, u8),
    Mute,
}

/// Three sliders and the mute, in cursor order.
pub(crate) const ROWS: usize = Knob::ALL.len() + 1;

pub(crate) fn sound_column(col: &mut ChildSpawnerCommands, volumes: &Volumes, cursor: Option<usize>) {
    for (i, knob) in Knob::ALL.into_iter().enumerate() {
        let step = volumes.step(knob);
        let on = cursor == Some(i);
        col.spawn(glass::inset(on)).with_children(|cell| {
            cell.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|row| {
                row.spawn((
                    Node { width: Val::Px(110.0), flex_shrink: 0.0, ..default() },
                    glass::text(knob.label(), 20.0, if on { glass::TITLE } else { glass::TEXT }),
                ));
                nudge(row, "-", Turn::By(knob, -1));
                for n in 1..=STEPS {
                    row.spawn((
                        Button,
                        Turn::To(knob, n),
                        Node { width: Val::Px(20.0), height: Val::Px(26.0), align_items: AlignItems::Center, ..default() },
                        glass::ChipBase { rest: Color::NONE, warn: false },
                        BackgroundColor(Color::NONE),
                    ))
                    .with_children(|b| {
                        let full = n <= step;
                        let fill = match (full, volumes.muted) {
                            (true, false) => glass::EDGE,
                            (true, true) => glass::DIM.with_alpha(0.55),
                            (false, _) => glass::EDGE_SOFT.with_alpha(0.07),
                        };
                        b.spawn((
                            Node { width: Val::Px(14.0), height: Val::Px(6.0 + 1.4 * f32::from(n)), margin: UiRect::horizontal(Val::Px(3.0)), border_radius: BorderRadius::all(Val::Px(2.0)), ..default() },
                            BackgroundColor(fill),
                            Pickable::IGNORE,
                        ));
                    });
                }
                nudge(row, "+", Turn::By(knob, 1));
                row.spawn(glass::text(if step == 0 { "off".to_string() } else { step.to_string() }, 18.0, glass::DIM));
            });
            cell.spawn(glass::text(knob.about(), 14.0, glass::DIM));
        });
    }
    let on = cursor == Some(Knob::ALL.len());
    col.spawn((Button, Turn::Mute, glass::row_chip(on))).with_children(|b| {
        let (say, tint) = if volumes.muted { ("Muted - press to hear it again", glass::WARN) } else { ("Mute everything", glass::TEXT) };
        b.spawn(glass::text(say, 18.0, tint));
    });
    col.spawn(glass::text("left / right to turn it, [Backspace] back. Remembered on this computer.", 14.0, glass::DIM));
}

fn nudge(row: &mut ChildSpawnerCommands, sign: &str, turn: Turn) {
    row.spawn((Button, turn, glass::chip_sized(false, Val::Px(34.0)))).with_children(|b| {
        b.spawn(glass::text(sign, 18.0, glass::TEXT));
    });
}

/// The arrows while the cursor is on this column. True when the key was spent here, so the
/// menu does not also read a left arrow as "back".
pub(crate) fn sound_keys(keys: &ButtonInput<KeyCode>, menu: &MainMenu, volumes: &mut ResMut<Volumes>) -> bool {
    if menu.section != Some(MenuSection::Sound) || menu.in_nav {
        return false;
    }
    let by = i8::from(keys.just_pressed(KeyCode::ArrowRight)) - i8::from(keys.just_pressed(KeyCode::ArrowLeft));
    let enter = keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space);
    let turn = match Knob::ALL.get(menu.cursor) {
        Some(knob) if by != 0 => Turn::By(*knob, by),
        None if by != 0 || enter => Turn::Mute,
        _ => return enter,
    };
    volumes.apply(turn);
    true
}

pub(crate) fn sound_click(pressed: Query<&Turn, Added<Pressed>>, mut volumes: ResMut<Volumes>) {
    for turn in &pressed {
        volumes.apply(*turn);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_player_chose_survives_a_restart() {
        let dir = std::env::temp_dir().join(format!("meld-volumes-{}", std::process::id()));
        let file = dir.join("nested/sound.json");
        let mut v = Volumes::default();
        assert_eq!(Volumes::read(&file), v, "no file yet is the default");
        v.apply(Turn::To(Knob::Music, 3));
        v.apply(Turn::By(Knob::Effects, -1));
        v.apply(Turn::Mute);
        v.write(&file).expect("saved");
        assert_eq!(Volumes::read(&file), v);

        std::fs::write(&file, r#"{"music": 200, "tomorrow": 1}"#).unwrap();
        let odd = Volumes::read(&file);
        assert_eq!((odd.step(Knob::Music), odd.step(Knob::Effects)), (STEPS, STEPS));
        std::fs::write(&file, "not json").unwrap();
        assert_eq!(Volumes::read(&file), Volumes::default());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_slider_stops_at_its_ends_and_mute_silences_every_one() {
        let mut v = Volumes::default();
        for knob in Knob::ALL {
            v.apply(Turn::By(knob, 1));
            assert_eq!(v.step(knob), STEPS);
            let mut last = v.gain(knob);
            for _ in 0..STEPS {
                v.apply(Turn::By(knob, -1));
                assert!(v.gain(knob) < last, "{knob:?} did not get quieter");
                last = v.gain(knob);
            }
            v.apply(Turn::By(knob, -1));
            assert_eq!((v.step(knob), v.gain(knob)), (0, 0.0));
            v.apply(Turn::To(knob, STEPS));
        }
        v.apply(Turn::Mute);
        assert!(Knob::ALL.iter().all(|k| v.gain(*k) == 0.0));
        v.apply(Turn::Mute);
        assert!(Knob::ALL.iter().all(|k| v.gain(*k) == 1.0), "unmuting lost the sliders");
    }

    #[test]
    fn the_arrows_turn_the_row_under_the_cursor_and_leave_the_other_columns_alone() {
        let mut app = App::new();
        app.insert_resource(Volumes::default()).init_resource::<ButtonInput<KeyCode>>();
        app.insert_resource(MainMenu { section: Some(MenuSection::Sound), in_nav: false, cursor: 1, ..default() });
        app.add_systems(Update, |keys: Res<ButtonInput<KeyCode>>, menu: Res<MainMenu>, mut v: ResMut<Volumes>| {
            sound_keys(&keys, &menu, &mut v);
        });
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::ArrowLeft);
        app.update();
        let v = *app.world().resource::<Volumes>();
        assert_eq!((v.step(Knob::Music), v.step(Knob::Effects)), (STEPS, STEPS - 1));

        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        app.world_mut().resource_mut::<MainMenu>().cursor = Knob::ALL.len();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Enter);
        app.update();
        assert_eq!(app.world().resource::<Volumes>().gain(Knob::Music), 0.0, "Enter on the last row mutes");

        app.world_mut().resource_mut::<MainMenu>().section = Some(MenuSection::Party);
        app.update();
        assert_eq!(app.world().resource::<Volumes>().gain(Knob::Music), 0.0, "another column's Enter reached the mute");
    }
}

//! Typing on a phone. Its keyboard comes up for a box marked [`TypingBox`], the screen moves up so
//! the box is not under it, and what it writes arrives as the keys every screen already reads.

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::InputSystems;
use bevy::prelude::*;
use bevy::ui::{ComputedNode, Pressed, UiGlobalTransform, UiSystems};
use bevy::ui_widgets::Button;
use bevy::window::PrimaryWindow;

pub(crate) const PHONE: bool = cfg!(any(target_os = "android", target_os = "ios"));

/// How far down the screen the bottom of a box may be while the keyboard is up. The rest is the
/// keyboard, and room for a line under the box.
const IN_SIGHT: f32 = 0.24;

/// A box that takes typing once it is tapped.
#[derive(Component, Default)]
#[require(Button)]
pub(crate) struct TypingBox;

/// A box that is being typed in for as long as it is there.
#[derive(Component)]
#[require(TypingBox)]
pub(crate) struct TypingNow;

#[derive(Resource, Default)]
pub(crate) struct PhoneKeys {
    pub(crate) up: bool,
    tapped: bool,
    /// Frames left for a touch to turn out to have been on a box, before it puts the keyboard away.
    elsewhere: u8,
    /// How far the screen has moved, in its own units.
    raised: Option<f32>,
}

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<PhoneKeys>();
    if PHONE {
        app.add_systems(PreUpdate, as_keys.before(InputSystems))
            .add_systems(OnExit(crate::Screen::Join), put_away)
            .add_systems(OnExit(crate::Screen::Lobby), put_away)
            .add_systems(PostUpdate, (watch_the_boxes, keep_in_sight).chain().before(UiSystems::Prepare));
    }
}

fn put_away(mut phone: ResMut<PhoneKeys>) {
    phone.tapped = false;
}

/// A phone says what was written and not which key: Return is a line break, and on an iPhone no
/// letter has a key at all.
fn as_keys(mut pressed: MessageMutator<KeyboardInput>) {
    for ev in pressed.read() {
        let Key::Character(c) = &ev.logical_key else { continue };
        match c.as_str() {
            "\n" | "\r" => (ev.logical_key, ev.key_code) = (Key::Enter, KeyCode::Enter),
            " " => (ev.logical_key, ev.key_code) = (Key::Space, KeyCode::Space),
            c => {
                if let (KeyCode::Unidentified(_), Some(code)) = (ev.key_code, c.chars().next().and_then(key_for)) {
                    ev.key_code = code;
                }
            }
        }
    }
}

fn key_for(c: char) -> Option<KeyCode> {
    use KeyCode::*;
    const LETTERS: [KeyCode; 26] = [
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO, KeyP, KeyQ, KeyR,
        KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
    ];
    const DIGITS: [KeyCode; 10] = [Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9];
    let c = c.to_ascii_lowercase();
    match c {
        'a'..='z' => Some(LETTERS[c as usize - 'a' as usize]),
        '0'..='9' => Some(DIGITS[c as usize - '0' as usize]),
        _ => None,
    }
}

fn watch_the_boxes(
    mut phone: ResMut<PhoneKeys>,
    pressed: Query<Has<TypingBox>, Added<Pressed>>,
    now: Query<(), With<TypingNow>>,
    boxes: Query<(), With<TypingBox>>,
    touches: Res<Touches>,
    keys: Res<ButtonInput<KeyCode>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let on_a_box = pressed.iter().any(|on| on);
    if on_a_box {
        (phone.tapped, phone.elsewhere) = (true, 0);
    } else if keys.just_pressed(KeyCode::Enter) || boxes.is_empty() {
        phone.tapped = false;
    } else if touches.any_just_pressed() {
        phone.elsewhere = 3;
    } else if phone.elsewhere > 0 {
        phone.elsewhere -= 1;
        if phone.elsewhere == 0 {
            phone.tapped = false;
        }
    }
    let up = phone.tapped || !now.is_empty();
    if phone.up != up {
        phone.up = up;
    }
    let Ok(mut window) = windows.single_mut() else { return };
    // Android's Back puts the keyboard away and tells nobody, so a box tapped again asks again.
    let ask = up && !(cfg!(target_os = "android") && on_a_box && window.ime_enabled);
    if window.ime_enabled != ask {
        window.ime_enabled = ask;
    }
}

/// How far to move a screen `height` tall so that a box whose bottom is at `bottom` can be seen.
fn lift(bottom: f32, height: f32) -> f32 {
    (bottom - height * IN_SIGHT).max(0.0)
}

fn keep_in_sight(
    mut phone: ResMut<PhoneKeys>,
    boxes: Query<(Entity, &ComputedNode, &UiGlobalTransform, Has<TypingNow>), With<TypingBox>>,
    tapped: Query<(), Added<Pressed>>,
    parents: Query<&ChildOf>,
    mut moved: Query<&mut UiTransform>,
    windows: Query<&Window, With<PrimaryWindow>>,
) {
    let Ok(window) = windows.single() else { return };
    let was = phone.raised.unwrap_or(0.0);
    if phone.up {
        let typed_in = boxes
            .iter()
            .filter(|(_, node, ..)| node.size().y > 0.0)
            .find(|(e, _, _, now)| tapped.contains(*e) || (*now && phone.raised.is_none()));
        if let Some((_, node, at, _)) = typed_in {
            let bottom = (at.translation.y + node.size().y / 2.0) * node.inverse_scale_factor();
            phone.raised = Some(lift(bottom + was, window.height()));
        }
    } else if phone.raised.is_some() {
        phone.raised = None;
    }
    let to = Val::Px(-phone.raised.unwrap_or(0.0));
    for (e, ..) in &boxes {
        let root = parents.root_ancestor(e);
        if let Ok(mut t) = moved.get_mut(root) {
            if t.translation.y != to {
                t.translation.y = to;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::keyboard::NativeKeyCode;
    use bevy::input::{ButtonState, InputPlugin};

    #[test]
    fn what_an_iphone_writes_arrives_as_keys() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin)).add_systems(PreUpdate, as_keys.before(InputSystems));
        let window = app.world_mut().spawn_empty().id();
        for c in ["Q", "7", " ", "\n", "!"] {
            for state in [ButtonState::Pressed, ButtonState::Released] {
                app.world_mut().write_message(KeyboardInput {
                    key_code: KeyCode::Unidentified(NativeKeyCode::Unidentified),
                    logical_key: Key::Character(c.into()),
                    state,
                    text: None,
                    repeat: false,
                    window,
                });
            }
        }
        app.update();
        let keys = app.world().resource::<ButtonInput<KeyCode>>();
        for k in [KeyCode::KeyQ, KeyCode::Digit7, KeyCode::Space, KeyCode::Enter] {
            assert!(keys.just_pressed(k), "{k:?}");
        }
        let written: Vec<Key> = app
            .world()
            .resource::<Messages<KeyboardInput>>()
            .iter_current_update_messages()
            .filter(|ev| ev.state.is_pressed())
            .map(|ev| ev.logical_key.clone())
            .collect();
        assert_eq!(written, [Key::Character("Q".into()), Key::Character("7".into()), Key::Space, Key::Enter, Key::Character("!".into())]);
    }

    #[test]
    fn a_box_under_the_keyboard_is_brought_up_and_one_above_it_is_left() {
        assert_eq!(lift(100.0, 640.0), 0.0);
        let low = lift(600.0, 640.0);
        assert!((600.0 - low) <= 640.0 * IN_SIGHT + 0.01);
    }
}

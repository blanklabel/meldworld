//! Room for the menus on a phone. They are laid out for a desktop window, and a phone held
//! sideways is about 390 units tall: the first dive's card ran off the bottom with its only
//! button. A short screen is given smaller units, so there are always [`ROOM`] of them.

use bevy::prelude::*;
use bevy::window::{PrimaryWindow, WindowScaleFactorChanged};

const ROOM: f32 = 640.0;

pub(crate) fn plugin(app: &mut App) {
    if cfg!(any(target_os = "android", target_os = "ios")) {
        app.add_systems(First, make_room);
    }
}

/// The scale that leaves [`ROOM`] units down the screen, or none if there are that many already.
fn roomier(pixels_down: u32, scale: f32) -> Option<f32> {
    let fits = pixels_down as f32 / ROOM;
    (pixels_down > 0 && fits < scale).then_some(fits)
}

fn make_room(
    mut windows: Query<(Entity, &mut Window), With<PrimaryWindow>>,
    mut told: MessageWriter<WindowScaleFactorChanged>,
) {
    let Ok((entity, mut window)) = windows.single_mut() else { return };
    let size = &window.resolution;
    let wanted = roomier(size.physical_height(), size.base_scale_factor());
    if size.scale_factor_override() == wanted {
        return;
    }
    window.resolution.set_scale_factor_override(wanted);
    told.write(WindowScaleFactorChanged { window: entity, scale_factor: window.scale_factor() as f64 });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_screen_gets_the_room_and_a_tall_one_is_left_alone() {
        let phone = roomier(1179, 3.0).expect("an iPhone 15 on its side is 393 units tall");
        assert!((1179.0 / phone - ROOM).abs() < 0.01);
        assert_eq!(roomier(1668, 2.0), None, "a tablet has 834");
        assert_eq!(roomier(0, 3.0), None, "a window that has no size yet");
    }

    #[test]
    fn the_window_is_changed_once_and_said_to_have_been() {
        let mut app = App::new();
        app.add_message::<WindowScaleFactorChanged>().add_systems(First, make_room);
        let mut window = Window { resolution: (2556, 1179).into(), ..default() };
        window.resolution.set_scale_factor(3.0);
        let id = app.world_mut().spawn((window, PrimaryWindow)).id();
        app.update();
        app.update();
        assert!((app.world().get::<Window>(id).unwrap().height() - ROOM).abs() < 0.01);
        assert_eq!(app.world().resource::<Messages<WindowScaleFactorChanged>>().iter_current_update_messages().count(), 0);
    }
}

//! How sharply the world is drawn (DG-85). A frame costs what its pixels cost, and a Retina
//! screen has several to every pixel of the art. On a screen taller than [`LINES`] the world is
//! drawn at that many and enlarged; menus and text are always drawn at the screen's own.

use bevy::camera::visibility::RenderLayers;
use bevy::camera::{ClearColorConfig, ImageRenderTarget, RenderTarget};
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::ui::picking_backend::UiPickingCamera;
use bevy::ui::IsDefaultUiCamera;
use bevy::window::PrimaryWindow;

const LINES: f32 = 1440.0;
/// Seen by the camera that puts the picture on the screen, and by no other.
const LAYER: usize = 29;

/// The picture of the world, as it is put on the screen.
#[derive(Component)]
struct Picture;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(PreUpdate, fit.before(crate::offscreen::retarget));
}

/// `MELD_LINES=<n>`: draw the world at no more than this many lines, or at the screen's own for 0.
fn most_lines() -> f32 {
    let asked = std::env::var("MELD_LINES").ok().and_then(|v| v.parse().ok());
    asked.map_or(LINES, |n: f32| if n > 0.0 { n } else { f32::INFINITY })
}

/// How many pixels across and down the world is drawn, and how much smaller than the screen.
fn size(screen: UVec2, lines: f32) -> (UVec2, f32) {
    let share = (lines / screen.y as f32).min(1.0);
    ((screen.as_vec2() * share).round().as_uvec2().max(UVec2::ONE), share)
}

fn fit(
    mut commands: Commands,
    window: Query<&Window, With<PrimaryWindow>>,
    canvas: Option<Res<crate::offscreen::Canvas>>,
    mut world: Query<&mut RenderTarget, With<Camera3d>>,
    mut shown: Query<&mut Sprite, With<Picture>>,
    mut images: ResMut<Assets<Image>>,
    mut lines: Local<Option<f32>>,
    mut was: Local<Option<(UVec2, f32)>>,
) {
    let (Ok(window), Ok(mut target)) = (window.single(), world.single_mut()) else { return };
    let canvas = canvas.and_then(|c| c.size(&images));
    let (screen, scale) = canvas.unwrap_or((window.physical_size(), window.scale_factor()));
    if screen.min_element() == 0 || *was == Some((screen, scale)) {
        return;
    }
    *was = Some((screen, scale));
    let (drawn, share) = size(screen, *lines.get_or_insert_with(most_lines));
    let picture = shown.single_mut();
    if picture.is_err() && share >= 1.0 {
        return;
    }
    // A new one for every size: one resized in place goes on being shown as it last was.
    let mut image = Image::new_target_texture(drawn.x, drawn.y, TextureFormat::Rgba8UnormSrgb, None);
    image.sampler = ImageSampler::linear();
    let image = images.add(image);
    *target = RenderTarget::Image(ImageRenderTarget { handle: image.clone(), scale_factor: scale * share });
    let show = Sprite { image, custom_size: Some(screen.as_vec2() / scale), ..default() };
    if let Ok(mut picture) = picture {
        *picture = show;
        return;
    }
    commands.spawn((Picture, show, RenderLayers::layer(LAYER)));
    commands.spawn((
        Camera2d,
        Camera { order: 1, clear_color: ClearColorConfig::Custom(Color::BLACK), ..default() },
        Msaa::Off,
        RenderLayers::layer(LAYER),
        UiPickingCamera,
        IsDefaultUiCamera,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_tall_screen_is_drawn_smaller_and_it_keeps_its_shape() {
        for screen in [UVec2::new(1280, 800), UVec2::new(1920, 1080), UVec2::new(2560, 1440)] {
            assert_eq!(size(screen, LINES), (screen, 1.0));
        }
        let (drawn, share) = size(UVec2::new(3456, 2234), LINES);
        assert_eq!(drawn, UVec2::new(2228, 1440));
        assert!((share - 1440.0 / 2234.0).abs() < 1e-6);
        assert_eq!(size(UVec2::new(3456, 2234), f32::INFINITY).1, 1.0);
    }

    #[test]
    fn the_world_moves_onto_a_picture_only_where_it_has_to_and_follows_the_window() {
        for (screen, scale, moved) in [(UVec2::new(1920, 1080), 1.0, false), (UVec2::new(3456, 2234), 2.0, true)] {
            let mut app = App::new();
            app.add_plugins(AssetPlugin::default()).init_asset::<Image>().add_systems(Update, fit);
            let mut window = Window { resolution: (screen.x, screen.y).into(), ..default() };
            window.resolution.set_scale_factor(scale);
            window.resolution.set_physical_resolution(screen.x, screen.y);
            app.world_mut().spawn((window, PrimaryWindow));
            let cam = app.world_mut().spawn(Camera3d::default()).id();
            app.update();
            app.update();
            let RenderTarget::Image(to) = app.world().get::<RenderTarget>(cam).unwrap().clone() else {
                assert!(!moved, "{screen} stayed on the window");
                continue;
            };
            assert!(moved, "{screen} moved off the window");
            let first = to.handle.id();
            app.update();
            let RenderTarget::Image(still) = app.world().get::<RenderTarget>(cam).unwrap() else { panic!() };
            assert_eq!(still.handle.id(), first, "a new picture was made for the same window");
            let image = app.world().resource::<Assets<Image>>().get(&to.handle).unwrap();
            let across = image.size().as_vec2() / to.scale_factor;
            assert!((across - screen.as_vec2() / scale).abs().max_element() < 1.0, "{across}");
            let mut windows = app.world_mut().query::<&mut Window>();
            windows.single_mut(app.world_mut()).unwrap().resolution.set_physical_resolution(1600, 1000);
            app.update();
            let RenderTarget::Image(to) = app.world().get::<RenderTarget>(cam).unwrap().clone() else { panic!() };
            assert_eq!(app.world().resource::<Assets<Image>>().get(&to.handle).unwrap().size(), UVec2::new(1600, 1000));
            assert_eq!(to.scale_factor, scale);
            assert_ne!(to.handle.id(), first, "the old picture is still the one on show");
            assert_eq!(app.world_mut().query::<&Sprite>().single(app.world()).unwrap().image, to.handle);
            assert_eq!(app.world_mut().query::<&Picture>().iter(app.world()).count(), 1);
        }
    }
}

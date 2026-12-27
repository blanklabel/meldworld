//! `MELD_OFFSCREEN=1`: draw into an image, window under every other. A covered macOS window
//! captures black, and a hidden one waits a second per frame for its surface.

use bevy::camera::{ImageRenderTarget, RenderTarget};
use bevy::prelude::*;
use bevy::render::render_resource::{TextureFormat, TextureUsages};
use bevy::render::view::window::screenshot::Screenshot;
use bevy::ui::IsDefaultUiCamera;
use bevy::window::PrimaryWindow;
use bevy::winit::{UpdateMode, WinitSettings};

use crate::flags;

#[derive(Resource, Clone)]
pub(crate) struct Canvas(ImageRenderTarget);

impl Canvas {
    /// Its pixels, and how many go to one of the window's own units. It keeps the size it began
    /// with, whatever the window does.
    pub(crate) fn size(&self, images: &Assets<Image>) -> Option<(UVec2, f32)> {
        Some((images.get(&self.0.handle)?.size(), self.0.scale_factor))
    }
}

pub(crate) struct Offscreen;

impl Plugin for Offscreen {
    fn build(&self, app: &mut App) {
        if flags::offscreen_flag() {
            // An unfocused game is throttled, and nobody focuses this one.
            app.insert_resource(WinitSettings {
                focused_mode: UpdateMode::Continuous,
                unfocused_mode: UpdateMode::Continuous,
            })
            .add_systems(PreUpdate, retarget);
        }
    }
}

pub(crate) fn retarget(
    mut commands: Commands,
    canvas: Option<Res<Canvas>>,
    mut images: ResMut<Assets<Image>>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut cameras: Query<(Entity, &mut RenderTarget), Added<Camera>>,
) {
    let Ok(window) = window.single() else { return };
    let canvas = canvas.map(|c| c.clone()).unwrap_or_else(|| {
        let (w, h) = (window.physical_width(), window.physical_height());
        let mut image = Image::new_target_texture(w, h, TextureFormat::Rgba8UnormSrgb, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let canvas = Canvas(ImageRenderTarget { handle: images.add(image), scale_factor: window.scale_factor() });
        commands.insert_resource(canvas.clone());
        canvas
    });
    for (camera, mut target) in &mut cameras {
        if matches!(*target, RenderTarget::Window(_)) {
            *target = RenderTarget::Image(canvas.0.clone());
            commands.entity(camera).insert(IsDefaultUiCamera);
        }
    }
}

/// The whole target: a capture is matched to its camera by scale factor as well as image.
pub(crate) fn shot(canvas: Option<&Canvas>) -> Screenshot {
    canvas.map_or_else(Screenshot::primary_window, |c| Screenshot(RenderTarget::Image(c.0.clone())))
}

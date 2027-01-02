//! The graphics of a phone with a PowerVR chip (Pixel 10 and later). Its driver quits the whole app
//! while it compiles Bevy's occlusion culling shaders, which Bevy compiles whether or not they are
//! used. Bevy leaves them out for the Pixel 10 alone, by the full name of its chip.

use bevy::prelude::*;
use bevy::render::batching::gpu_preprocessing::{GpuPreprocessingMode, GpuPreprocessingSupport};
use bevy::render::renderer::RenderAdapterInfo;
use bevy::render::{init_gpu_resource, RenderApp, RenderStartup};

/// Imagination Technologies, who make PowerVR, as Vulkan numbers them.
const POWERVR: u32 = 0x1010;

pub(crate) fn plugin(app: &mut App) {
    if !cfg!(target_os = "android") {
        return;
    }
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(RenderStartup, no_culling_shaders.after(init_gpu_resource::<GpuPreprocessingSupport>));
    }
}

fn no_culling_shaders(chip: Res<RenderAdapterInfo>, mut support: ResMut<GpuPreprocessingSupport>) {
    support.max_supported_mode = support.min(most_for(chip.vendor));
}

fn most_for(vendor: u32) -> GpuPreprocessingMode {
    if vendor == POWERVR {
        GpuPreprocessingMode::PreprocessingOnly
    } else {
        GpuPreprocessingMode::Culling
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use GpuPreprocessingMode::{Culling, None, PreprocessingOnly};

    #[test]
    fn powervr_loses_culling_and_no_chip_gains_anything() {
        let left = |vendor, had| GpuPreprocessingSupport { max_supported_mode: had }.min(most_for(vendor));
        let qualcomm = 0x5143;
        assert!(left(POWERVR, Culling) == PreprocessingOnly);
        assert!(left(POWERVR, None) == None);
        for had in [Culling, PreprocessingOnly, None] {
            assert!(left(qualcomm, had) == had);
        }
    }
}

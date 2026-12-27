//! A phone's graphics driver may allow only 16 textures in a shader, and Bevy uses 6 of them
//! before the ground adds any. So a new ground tile is a new layer here, not a new binding.

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
};

use super::*;

/// The first ten are in the order the shader numbers its biomes, and so are the ten cliffs
/// after them.
const PICTURES: [&str; 23] = [
    "ground/atlas/forest.png",
    "ground/atlas/desert.png",
    "ground/atlas/ashfall.png",
    "ground/atlas/tundra.png",
    "ground/atlas/mire.png",
    "ground/atlas/amber_wood.png",
    "ground/atlas/seized_engine.png",
    "ground/atlas/nestiphian_cradle.png",
    "ground/atlas/hearth_plains.png",
    "ground/atlas/seraphic_oubliette.png",
    "ground/cliff_forest.png",
    "ground/cliff_desert.png",
    "ground/cliff_ashfall.png",
    "ground/cliff_tundra.png",
    "ground/cliff_mire.png",
    "ground/cliff_amber_wood.png",
    "ground/cliff_seized_engine.png",
    "ground/cliff_nestiphian_cradle.png",
    "ground/cliff_hearth_plains.png",
    "ground/cliff_seraphic_oubliette.png",
    "ground/atlas/dungeon.png",
    "ground/atlas/bridge.png",
    "ground/cliff_bridge.png",
];

#[derive(Resource)]
pub(crate) struct GroundStack {
    layers: Vec<Handle<Image>>,
    out: Handle<Image>,
}

impl GroundStack {
    pub(crate) fn load(assets: &AssetServer, images: &Assets<Image>) -> Self {
        Self {
            layers: PICTURES.iter().map(|p| world_render::load_tiled(assets, p)).collect(),
            out: images.reserve_handle(),
        }
    }

    pub(crate) fn pictures(&self) -> Handle<Image> {
        self.out.clone()
    }
}

/// Builds the array once all its layers are in, and again when one is edited on disk.
pub(crate) fn stack_ground_tiles(
    mut events: MessageReader<AssetEvent<Image>>,
    stack: Option<Res<GroundStack>>,
    mut images: ResMut<Assets<Image>>,
    mut ground_mats: ResMut<Assets<GroundMat>>,
) {
    let Some(stack) = stack else { return };
    let mut changed = false;
    for event in events.read() {
        if let AssetEvent::Added { id } | AssetEvent::Modified { id } = event {
            changed |= stack.layers.iter().any(|h| h.id() == *id);
        }
    }
    if !changed {
        return;
    }
    let Some(layers) = stack.layers.iter().map(|h| images.get(h)).collect::<Option<Vec<_>>>()
    else {
        return;
    };
    let array = match stacked(&layers) {
        Ok(array) => array,
        Err(why) => {
            error!("the ground cannot be drawn: {why}");
            return;
        }
    };
    if images.insert(stack.out.id(), array).is_ok() {
        // Walking them marks them changed, so they pick the new picture up.
        ground_mats.iter_mut().for_each(|_| ());
    }
}

/// One array out of square images, which must all be the same size.
fn stacked(layers: &[&Image]) -> Result<Image, String> {
    let side = layers.first().map_or(0, |i| i.width());
    let mut data = Vec::with_capacity((side * side * 4) as usize * layers.len());
    for (n, image) in layers.iter().enumerate() {
        let (w, h) = (image.width(), image.height());
        let format = image.texture_descriptor.format;
        if (w, h) != (side, side) || side == 0 {
            return Err(format!("layer {n} is {w}x{h}, not {side}x{side}"));
        }
        if format != TextureFormat::Rgba8UnormSrgb {
            return Err(format!("layer {n} is {format:?}"));
        }
        let Some(pixels) = image.data.as_ref() else {
            return Err(format!("layer {n} has no pixels"));
        };
        data.extend_from_slice(pixels);
    }
    let mut array = Image::new(
        Extent3d { width: side, height: side, depth_or_array_layers: layers.len() as u32 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    array.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::nearest()
    });
    array.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    });
    Ok(array)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHADER: &str = include_str!("../assets/shaders/ground_biome.wesl");

    fn solid(side: u32, first: u8) -> Image {
        let data = (0..side * side).flat_map(|i| [first + i as u8, 0, 0, 255]).collect();
        Image::new(
            Extent3d { width: side, height: side, depth_or_array_layers: 1 },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        )
    }

    #[test]
    fn layers_keep_their_order() {
        let array = stacked(&[&solid(2, 0), &solid(2, 100)]).unwrap();
        assert_eq!(array.texture_descriptor.size.depth_or_array_layers, 2);
        let reds: Vec<u8> = array.data.unwrap().chunks(4).map(|p| p[0]).collect();
        assert_eq!(reds, [0, 1, 2, 3, 100, 101, 102, 103]);
    }

    #[test]
    fn a_picture_of_another_size_is_refused() {
        assert!(stacked(&[&solid(4, 0), &solid(2, 0)]).is_err());
    }

    #[test]
    fn the_shader_reads_the_layers_this_list_puts_there() {
        let layer = |name: &str| -> usize {
            let rest = SHADER.split(&format!("const {name}: i32 = ")).nth(1);
            let rest = rest.unwrap_or_else(|| panic!("no {name}"));
            rest.split(';').next().unwrap().parse().unwrap()
        };
        for (name, file) in [
            ("DESERT", "ground/atlas/desert.png"),
            ("DUNGEON_FLOOR", "ground/atlas/dungeon.png"),
            ("BRIDGE_DECK", "ground/atlas/bridge.png"),
            ("BRIDGE_PARAPET", "ground/cliff_bridge.png"),
        ] {
            assert_eq!(PICTURES[layer(name)], file, "{name}");
        }
        for biome in 0..=layer("LAST_BIOME") {
            let name = PICTURES[biome].trim_start_matches("ground/atlas/");
            assert_eq!(PICTURES[layer("CLIFFS") + biome], format!("ground/cliff_{name}"));
        }
    }

    #[test]
    fn every_ground_picture_is_on_disk_and_fits() {
        for p in PICTURES {
            let png = std::fs::read(format!("{}/assets/{p}", env!("CARGO_MANIFEST_DIR"))).unwrap();
            assert_eq!(png[24..26], [8, 6], "{p} is not 8-bit RGBA");
            let side = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
            assert_eq!((side(16), side(20)), (264, 264), "{p}");
        }
    }
}

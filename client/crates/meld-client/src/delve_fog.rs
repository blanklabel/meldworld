//! Fog of war over a delve floor (DG-20): black where the group has never looked, dimmed
//! where it has looked and cannot see now, clear where it can.
//!
//! The server decides all of it and never sends what stands out of sight, so this is only
//! the drawing. It is one image, a pixel to a cell with a black pixel all round, on a plane
//! laid just over the floor that runs far past the map on every side, so nothing shows beyond
//! a floor's outer walls. Walls stand through it and dim themselves ([`crate::delve_walls`]).

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// How dark a remembered cell is drawn, out of 255.
const REMEMBERED: u8 = 150;
/// Over the floor and the shadows lying on it.
const HEIGHT: f32 = 0.05;
/// How far past the map the plane runs: as far as the floor under it does.
const BEYOND: f32 = 260.0;

#[derive(Resource, Default)]
pub(crate) struct FogOfWar {
    /// Cells the group has explored, by floor, a byte to a cell.
    explored: HashMap<u32, Vec<u8>>,
    /// What the last snapshot said of each cell of the drawn floor.
    now: Vec<u8>,
    /// Which floor the image is drawn for, and its size.
    drawn: Option<(u32, u32, u32)>,
    image: Handle<Image>,
}

impl FogOfWar {
    /// What the group knows of a cell of the drawn floor: 0 never seen, 1 explored, 2 in
    /// sight.
    pub(crate) fn sight(&self, x: u32, y: u32) -> u8 {
        let Some((floor, w, h)) = self.drawn else { return 0 };
        if x >= w || y >= h {
            return 0;
        }
        let i = (y * w + x) as usize;
        let explored = self.explored.get(&floor).and_then(|e| e.get(i)).copied().unwrap_or(0);
        self.now.get(i).copied().unwrap_or(0).max(explored)
    }
}

#[derive(Component)]
pub(crate) struct FogPlane;

/// Where a cell's alpha is kept in the image, inside its black border.
fn alpha_at(x: u32, y: u32, w: u32) -> usize {
    (((y + 1) * (w + 2) + x + 1) * 4 + 3) as usize
}

/// The alpha of one cell: clear in sight, dimmed if explored, black otherwise.
fn alpha(now: u8, explored: bool) -> u8 {
    match now {
        2 => 0,
        _ if explored || now == 1 => REMEMBERED,
        _ => 255,
    }
}

/// Floors are numbered alike in every delve, so nothing seen of one may outlive it.
pub(crate) fn forget(mut fog: ResMut<FogOfWar>) {
    fog.explored.clear();
    fog.now.clear();
    fog.drawn = None;
}

pub(crate) fn draw(
    mut commands: Commands,
    scene: Res<crate::world_render::DungeonSceneRes>,
    world: Res<crate::Overworld>,
    mut fog: ResMut<FogOfWar>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    plane: Query<Entity, With<FogPlane>>,
) {
    let delving = scene.active && scene.delve;
    let want = delving.then_some((scene.floor, scene.width.max(1), scene.height.max(1)));
    // Swept on the way out to a fight, so it is laid again on the way back.
    if want != fog.drawn || (delving && plane.is_empty()) {
        for e in &plane {
            commands.entity(e).despawn();
        }
        fog.drawn = want;
        fog.now.clear();
        if !delving {
            fog.explored.clear();
            return;
        }
        let (_, w, h) = want.unwrap();
        let mut image = Image::new_fill(
            Extent3d { width: w + 2, height: h + 2, depth_or_array_layers: 1 },
            TextureDimension::D2,
            &[0, 0, 0, 255],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        image.sampler = ImageSampler::linear();
        fog.image = images.add(image);
        let mat = mats.add(StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: Some(fog.image.clone()),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            cull_mode: None,
            ..default()
        });
        commands.spawn((
            FogPlane,
            Mesh3d(meshes.add(floor_quad(w as f32, h as f32))),
            MeshMaterial3d(mat),
            Transform::from_xyz(0.0, HEIGHT, 0.0),
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ));
        repaint_all(&mut fog, &mut images);
    }
    if !world.is_changed() {
        return;
    }
    let Some(new) = world.fog.clone() else { return };
    let Some((floor, w, h)) = fog.drawn else { return };
    if new.floor != floor {
        return;
    }
    let explored = fog.explored.entry(floor).or_insert_with(|| vec![0; (w * h) as usize]);
    for y in new.y0..(new.y0 + new.h).min(h) {
        for x in new.x0..(new.x0 + new.w).min(w) {
            if new.at(x, y) >= 1 {
                explored[(y * w + x) as usize] = 1;
            }
        }
    }
    let explored = explored.clone();
    fog.now = (0..w * h).map(|i| new.at(i % w, i / w)).collect();
    let Some(mut image) = images.get_mut(&fog.image) else { return };
    let Some(data) = image.data.as_mut() else { return };
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            data[alpha_at(x, y, w)] = alpha(new.at(x, y), explored[i] == 1);
        }
    }
}

/// Paint the whole image from the explored set alone: nothing in sight yet.
fn repaint_all(fog: &mut FogOfWar, images: &mut Assets<Image>) {
    let Some((floor, w, h)) = fog.drawn else { return };
    let explored = fog.explored.get(&floor).cloned().unwrap_or_else(|| vec![0; (w * h) as usize]);
    let Some(mut image) = images.get_mut(&fog.image) else { return };
    let Some(data) = image.data.as_mut() else { return };
    for (i, e) in explored.iter().enumerate() {
        let i = i as u32;
        data[alpha_at(i % w, i / w, w)] = alpha(0, *e == 1);
    }
}

/// A flat quad over `[0, w] × [0, h]` and [`BEYOND`] it, image row 1 along world `y = 0`.
/// Past the map the image's black border is stretched out to the edge.
fn floor_quad(w: f32, h: f32) -> Mesh {
    let (x0, z0, x1, z1) = (-BEYOND, -BEYOND, w + BEYOND, h + BEYOND);
    let uv = |x: f32, z: f32| [(x + 1.0) / (w + 2.0), (z + 1.0) / (h + 2.0)];
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![[x0, 0.0, z0], [x1, 0.0, z0], [x1, 0.0, z1], [x0, 0.0, z1]],
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 4])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![uv(x0, z0), uv(x1, z0), uv(x1, z1), uv(x0, z1)])
        .with_inserted_indices(Indices::U32(vec![0, 2, 1, 0, 3, 2]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sight_clears_memory_dims_and_the_rest_is_black() {
        assert_eq!(alpha(2, true), 0);
        assert_eq!(alpha(2, false), 0);
        assert_eq!(alpha(1, false), REMEMBERED);
        assert_eq!(alpha(0, true), REMEMBERED, "explored earlier, out of the window now");
        assert_eq!(alpha(0, false), 255);
    }
}

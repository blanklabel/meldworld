//! The floor of a delve (DG-76): the tiles of its look, and the water, lava, ice or mud that
//! lies over them. Looks only: nothing here is ground a party cannot walk on, so what would
//! burn keeps to the foot of the walls.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::light::NotShadowCaster;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat};
use bevy::shader::ShaderRef;

use crate::delve_arena::{Arena, BACK, FRONT};
use crate::delve_looks::resolve;
use crate::delve_walls::{DelveWall, WallKit};
use crate::world_render::DungeonSceneRes;
use crate::Screen;

/// Over the ground, under the dirt and the fog of war.
const LIFT: f32 = 0.006;
/// Pixels of the wall map to a cell, and how far from a wall it reaches.
const FINE: i32 = 8;
const REACH: f32 = 2.0;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub(crate) struct DelveFloor {
    #[uniform(100)]
    area: Vec4,
    #[uniform(100)]
    often: [Vec4; 2],
    #[uniform(100)]
    edge: Vec4,
    #[uniform(100)]
    deep: Vec4,
    #[uniform(100)]
    thin: Vec4,
    #[uniform(100)]
    glow: Vec4,
    #[uniform(100)]
    lie: Vec4,
    #[uniform(100)]
    nature: Vec4,
    #[uniform(100)]
    way: Vec4,
    #[uniform(100)]
    home: Vec4,
    #[texture(101)]
    #[sampler(103)]
    pub(crate) tiles: Handle<Image>,
    #[texture(102)]
    pub(crate) lit: Handle<Image>,
    #[texture(104)]
    #[sampler(105)]
    pub(crate) walls: Handle<Image>,
}

impl MaterialExtension for DelveFloor {
    fn fragment_shader() -> ShaderRef {
        "shaders/delve_floor.wesl".into()
    }
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub(crate) struct DelveFlow {
    #[uniform(100)]
    dark: Vec4,
    #[uniform(100)]
    pale: Vec4,
    #[uniform(100)]
    glow: Vec4,
}

impl MaterialExtension for DelveFlow {
    fn fragment_shader() -> ShaderRef {
        "shaders/delve_flow.wesl".into()
    }
}

pub(crate) type FloorMat = ExtendedMaterial<StandardMaterial, DelveFloor>;
pub(crate) type FlowMat = ExtendedMaterial<StandardMaterial, DelveFlow>;

/// What lies on the floor of a look, and how its tiles are laid.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ground {
    often: [f32; 8],
    /// The two tiles laid along its walls, and how often.
    edge: (f32, f32, f32),
    deep: [f32; 4],
    thin: [f32; 4],
    glow: [f32; 4],
    lie: [f32; 4],
    nature: [f32; 4],
}

/// More than any noise reaches, so that no pool lies out on the floor.
const DRY: f32 = 9.0;

fn ground(look: &str) -> Ground {
    let g = |often, edge, deep, thin, glow, lie, nature| Ground { often, edge, deep, thin, glow, lie, nature };
    let none = [0.0; 4];
    match look {
        // Rain that came in through the roof.
        "overgrown_ruin" => g([0.24, 0.22, 0.20, 0.12, 0.10, 0.06, 0.03, 0.03], (5.0, 7.0, 0.85), [0.05, 0.12, 0.11, 0.72], [0.16, 0.30, 0.24, 0.22], none, [0.70, 0.0, 3.6, 0.7], [0.22, 0.5, 0.25, 0.0]),
        "drowned_temple" => g([0.40, 0.05, 0.20, 0.13, 0.09, 0.07, 0.03, 0.03], (6.0, 7.0, 0.95), [0.02, 0.20, 0.30, 0.62], [0.16, 0.62, 0.66, 0.16], [0.02, 0.22, 0.26, 0.10], [0.42, 0.30, 5.5, 1.0], [0.16, 1.0, 1.0, 0.0]),
        "swamp" => g([0.18, 0.12, 0.16, 0.16, 0.12, 0.12, 0.08, 0.06], (5.0, 3.0, 0.8), [0.030, 0.034, 0.016, 0.92], [0.11, 0.10, 0.045, 0.45], [0.0; 4], [0.52, 0.16, 4.6, 0.45], [0.26, 0.45, 0.06, -0.35]),
        "buried_tomb" => g([0.34, 0.24, 0.16, 0.05, 0.09, 0.07, 0.03, 0.02], (6.0, 7.0, 0.9), [0.62, 0.45, 0.24, 1.0], [0.70, 0.52, 0.29, 0.85], none, [0.72, 0.42, 4.0, 0.0], [0.98, 0.0, 0.0, 0.0]),
        "hollow_tree" => g([0.20, 0.14, 0.08, 0.16, 0.14, 0.14, 0.06, 0.08], (0.0, 4.0, 0.3), [0.20, 0.055, 0.008, 0.90], [0.80, 0.34, 0.05, 0.62], [0.85, 0.30, 0.03, 0.10], [0.76, 0.16, 3.0, 0.2], [0.14, 0.35, 0.55, 0.0]),
        "ice_cave" => g([0.08, 0.26, 0.24, 0.08, 0.14, 0.12, 0.05, 0.03], (1.0, 5.0, 0.6), [0.07, 0.20, 0.36, 0.90], [0.42, 0.68, 0.84, 0.62], [0.05, 0.16, 0.26, 0.06], [0.50, 0.0, 6.0, 0.0], [0.34, 0.0, 0.35, 0.0]),
        // Never out where the party walks.
        "lava_cave" => g([0.24, 0.20, 0.20, 0.17, 0.15, 0.02, 0.01, 0.01], (5.0, 7.0, 0.75), [0.90, 0.16, 0.01, 1.0], [0.24, 0.05, 0.03, 0.90], [1.0, 0.30, 0.03, 2.4], [DRY, 0.32, 1.0, 0.8], [0.70, 0.0, 0.0, 1.0]),
        "machine_works" => g([0.28, 0.22, 0.12, 0.08, 0.18, 0.08, 0.02, 0.02], (7.0, 3.0, 0.8), [0.015, 0.015, 0.025, 0.96], [0.09, 0.07, 0.12, 0.70], none, [0.71, 0.0, 2.6, 0.25], [0.16, 0.30, 0.30, 0.0]),
        "bone_hive" => g([0.12, 0.22, 0.24, 0.20, 0.08, 0.06, 0.05, 0.03], (5.0, 7.0, 0.8), [0.26, 0.075, 0.012, 0.92], [0.84, 0.36, 0.07, 0.66], [0.95, 0.34, 0.04, 0.16], [0.70, 0.20, 2.8, 0.4], [0.15, 0.5, 0.55, 0.0]),
        "velvet_hall" => g([0.36, 0.34, 0.18, 0.05, 0.03, 0.02, 0.01, 0.01], (0.0, 1.0, 0.5), [0.16, 0.005, 0.015, 0.95], [0.40, 0.02, 0.05, 0.72], none, [0.77, 0.0, 2.4, 0.3], [0.20, 0.25, 0.20, 0.0]),
        // Polished dry: the gold set in it is the shader's.
        "still_point" => g([0.34, 0.14, 0.14, 0.14, 0.12, 0.03, 0.06, 0.03], (0.0, 4.0, 0.4), [0.010, 0.014, 0.040, 0.5], [0.020, 0.030, 0.070, 0.3], none, [DRY, 0.0, 1.0, 0.0], [0.30, 0.0, 0.0, 0.0]),
        "gathering" => g([0.38, 0.28, 0.05, 0.12, 0.05, 0.02, 0.06, 0.04], (3.0, 1.0, 0.45), [0.022, 0.10, 0.09, 0.6], [0.09, 0.24, 0.20, 0.2], none, [DRY, 0.0, 1.0, 0.6], [0.25, 0.0, 0.0, 0.0]),
        // Grass worn to earth.
        "rabbit_run" => g([0.26, 0.20, 0.16, 0.12, 0.10, 0.08, 0.05, 0.03], (5.0, 6.0, 0.7), [0.05, 0.035, 0.020, 0.60], [0.12, 0.085, 0.045, 0.3], none, [DRY, 0.0, 1.0, 0.4], [0.55, 0.0, 0.0, 0.0]),
        "long_burrow" => g([0.24, 0.12, 0.20, 0.08, 0.14, 0.06, 0.08, 0.08], (5.0, 6.0, 0.8), [0.05, 0.012, 0.020, 0.94], [0.16, 0.04, 0.055, 0.70], none, [0.78, 0.0, 2.6, 0.5], [0.30, 0.2, 0.2, 0.0]),
        // What lies in it is not water, and there are stars a long way down.
        "inside_it" => g([0.24, 0.20, 0.12, 0.10, 0.14, 0.08, 0.05, 0.07], (4.0, 2.0, 0.8), [0.012, 0.004, 0.030, 0.98], [0.20, 0.03, 0.10, 0.80], [0.42, 0.10, 0.60, 0.22], [0.66, 0.20, 3.4, 0.5], [0.16, 0.5, 0.6, 0.0]),
        _ => g([0.34, 0.05, 0.16, 0.05, 0.28, 0.03, 0.06, 0.03], (3.0, 1.0, 0.55), [0.40, 0.42, 0.46, 0.96], [0.72, 0.74, 0.78, 0.80], [0.30, 0.30, 0.26, 0.05], [0.72, 0.0, 2.8, 0.35], [0.20, 0.8, 0.35, 0.0]),
    }
}

/// How much a look's dry floor mirrors, 0 for stone nobody has polished.
fn polished(look: &str) -> f32 {
    match look {
        "still_point" => 0.55,
        "velvet_hall" => 0.28,
        "inside_it" => 0.30,
        "gathering" => 0.25,
        "panopticon" => 0.16,
        _ => 0.0,
    }
}

/// `(dark, pale, how fast, what it shines with)`: what pours in a look.
fn pours(look: &str) -> DelveFlow {
    let (dark, pale, fast, glow) = match look {
        "lava_cave" => ([0.80, 0.14, 0.01], [1.0, 0.62, 0.10], 0.45, [1.0, 0.34, 0.04, 3.2]),
        "buried_tomb" => ([0.52, 0.36, 0.17], [0.86, 0.68, 0.40], 2.1, [0.0; 4]),
        "hollow_tree" => ([0.62, 0.24, 0.02], [1.0, 0.66, 0.18], 0.16, [1.0, 0.44, 0.05, 1.1]),
        "bone_hive" => ([0.66, 0.24, 0.03], [1.0, 0.60, 0.20], 0.30, [1.0, 0.42, 0.06, 1.2]),
        _ => ([0.08, 0.40, 0.50], [0.80, 0.97, 0.98], 1.9, [0.10, 0.42, 0.48, 0.45]),
    };
    let v = |c: [f32; 3], w: f32| Vec4::new(c[0], c[1], c[2], w);
    DelveFlow { dark: v(dark, 1.0), pale: v(pale, fast), glow: Vec4::from(glow) }
}

pub(crate) fn flow_mat(look: &str) -> FlowMat {
    FlowMat { base: StandardMaterial { reflectance: 0.3, ..default() }, extension: pours(look) }
}

/// One to draw before there is a floor to lay.
pub(crate) fn warm(picture: &Handle<Image>) -> FloorMat {
    let (tiles, lit, walls) = (picture.clone(), picture.clone(), picture.clone());
    FloorMat { base: default(), extension: DelveFloor { area: Vec4::ONE, lie: Vec4::ONE, tiles, lit, walls, ..default() } }
}

/// How raggedly one tile of a floor runs into the next: earth and rock do, laid stone does not.
fn ragged(look: &str) -> f32 {
    match look {
        "swamp" | "hollow_tree" | "ice_cave" | "lava_cave" | "bone_hive" | "gathering" | "rabbit_run" | "long_burrow" | "inside_it" => 0.7,
        _ => 0.0,
    }
}

/// How brightly rings of gold are set into a floor.
fn rings(look: &str) -> f32 {
    if look == "still_point" { 1.0 } else { 0.0 }
}

/// Where every trail of a floor runs to, and whether it has any: the middle of a floor, or
/// behind the line of what is fought there.
fn homeward(look: &str, area: Vec4, fighting: bool) -> Vec4 {
    let to = if fighting { Vec2::new(0.0, -5.5) } else { Vec2::new(area.x + area.z * 0.5, area.y + area.w * 0.5) };
    Vec4::new(to.x, to.y, if look == "gathering" { 1.0 } else { 0.0 }, 0.0)
}

/// How far every point of a floor is from its nearest known wall.
struct WallMap {
    from: IVec2,
    size: IVec2,
    px: Vec<u8>,
}

impl WallMap {
    fn new(from: IVec2, size: IVec2) -> Self {
        let size = size.max(IVec2::ONE);
        WallMap { from, size, px: vec![255; (size.x * size.y * FINE * FINE) as usize] }
    }

    /// Whether it changed anything.
    fn add(&mut self, cell: IVec2) -> bool {
        let at = (cell - self.from) * FINE;
        let (wide, deep) = (self.size.x * FINE, self.size.y * FINE);
        let r = (REACH * FINE as f32) as i32;
        let mut changed = false;
        for y in (at.y - r).max(0)..(at.y + FINE + r).min(deep) {
            for x in (at.x - r).max(0)..(at.x + FINE + r).min(wide) {
                let off = |v: i32, a: i32| (a as f32 - v as f32 - 0.5).max(v as f32 + 0.5 - (a + FINE) as f32).max(0.0);
                let d = Vec2::new(off(x, at.x), off(y, at.y)).length() / (FINE as f32 * REACH);
                let to = (d.min(1.0) * 255.0) as u8;
                let px = &mut self.px[(y * wide + x) as usize];
                if to < *px {
                    *px = to;
                    changed = true;
                }
            }
        }
        changed
    }

    fn image(&self) -> Image {
        let size = Extent3d { width: (self.size.x * FINE) as u32, height: (self.size.y * FINE) as u32, depth_or_array_layers: 1 };
        let mut image = Image::new(size, TextureDimension::D2, self.px.clone(), TextureFormat::R8Unorm, RenderAssetUsages::default());
        image.sampler = ImageSampler::linear();
        image
    }
}

/// The one sheet of floor there is, on the map or in a fight.
#[derive(Component)]
pub(crate) struct Ground3d;

#[derive(Default)]
pub(crate) struct Laid {
    of: Option<(String, u32, IVec2, IVec2)>,
    map: Option<WallMap>,
    image: Handle<Image>,
    walls: std::collections::HashSet<IVec2>,
    next_look: f32,
}

pub(crate) fn plugin(app: &mut App) {
    app.add_plugins((MaterialPlugin::<FloorMat>::default(), MaterialPlugin::<FlowMat>::default()))
        .add_systems(Update, lay.after(crate::delve_walls::raise_walls).after(crate::delve_arena::raise));
}

/// Lays the floor of the delve or of the room a fight in it happens in, and takes it up again.
#[allow(clippy::too_many_arguments)]
fn lay(
    mut commands: Commands,
    scene: Res<DungeonSceneRes>,
    screen: Res<State<Screen>>,
    kit: Res<WallKit>,
    time: Res<Time>,
    mut laid: Local<Laid>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<FloorMat>>,
    walls: Query<&DelveWall>,
    rooms: Query<&Arena>,
    down: Query<Entity, With<Ground3d>>,
) {
    let look = resolve(scene.built_as());
    let want = look.filter(|_| scene.active && scene.delve).and_then(|look| {
        let (from, size, seed) = match screen.get() {
            Screen::Overworld => (IVec2::ZERO, IVec2::new(scene.width as i32, scene.height as i32), scene.floor),
            Screen::Battle => {
                let room = rooms.iter().next()?;
                (IVec2::new(-room.half, BACK) - 1, IVec2::new(room.half * 2, FRONT - BACK) + 2, room.fight % 997)
            }
            _ => return None,
        };
        Some((look.to_string(), seed, from, size))
    });
    if want != laid.of || (want.is_some() && down.is_empty()) {
        for e in &down {
            commands.entity(e).despawn();
        }
        *laid = Laid { of: want.clone(), ..default() };
        let Some((look, seed, from, size)) = want else { return };
        let Some((tiles, lit)) = kit.sheet(&look) else {
            laid.of = None;
            return;
        };
        let map = WallMap::new(from, size);
        laid.image = images.add(map.image());
        laid.map = Some(map);
        let g = ground(&look);
        let area = Vec4::new(from.x as f32, from.y as f32, size.x as f32, size.y as f32);
        let mat = mats.add(FloorMat {
            base: StandardMaterial { reflectance: 0.35, ..default() },
            extension: DelveFloor {
                area,
                often: [Vec4::from_slice(&g.often[..4]), Vec4::from_slice(&g.often[4..])],
                edge: Vec4::new(g.edge.0, g.edge.1, g.edge.2, (seed % 997) as f32 * 0.37),
                deep: Vec4::from(g.deep),
                thin: Vec4::from(g.thin),
                glow: Vec4::from(g.glow),
                lie: Vec4::from(g.lie),
                nature: Vec4::from(g.nature),
                way: Vec4::new(ragged(&look), rings(&look), polished(&look), 0.0),
                home: homeward(&look, area, *screen.get() == Screen::Battle),
                tiles,
                lit,
                walls: laid.image.clone(),
            },
        });
        commands.spawn((
            Ground3d,
            Mesh3d(meshes.add(Plane3d::default().mesh().size(area.z, area.w))),
            MeshMaterial3d(mat),
            Transform::from_xyz(area.x + area.z * 0.5, LIFT, area.y + area.w * 0.5),
            NotShadowCaster,
        ));
    }
    let now = time.elapsed_secs();
    let laid = &mut *laid;
    let Some(map) = laid.map.as_mut().filter(|_| now >= laid.next_look) else { return };
    laid.next_look = now + 0.15;
    let mut fresh = false;
    if let Some(room) = rooms.iter().next() {
        for x in -room.half - 1..=room.half {
            for z in [BACK - 1, FRONT] {
                fresh |= laid.walls.insert(IVec2::new(x, z)) && map.add(IVec2::new(x, z));
            }
        }
        for z in BACK..FRONT {
            for x in [-room.half - 1, room.half] {
                fresh |= laid.walls.insert(IVec2::new(x, z)) && map.add(IVec2::new(x, z));
            }
        }
    }
    for w in &walls {
        fresh |= laid.walls.insert(w.cell) && map.add(w.cell);
    }
    if fresh {
        if let Some(mut image) = images.get_mut(&laid.image) {
            image.data = Some(map.px.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_look_has_a_floor_of_its_own_and_lays_all_of_it() {
        let mut seen: Vec<(&str, Ground)> = Vec::new();
        for l in meld_proto::looks::LOOKS {
            let g = ground(l.key);
            let sum: f32 = g.often.iter().sum();
            assert!((0.99..=1.01).contains(&sum), "{} lays {sum} of its floor", l.key);
            for (other, o) in &seen {
                assert!(o.deep != g.deep && o.often != g.often, "{} is floored like {other}", l.key);
            }
            seen.push((l.key, g));
        }
    }

    #[test]
    fn nothing_that_burns_lies_where_the_party_walks() {
        let g = ground("lava_cave");
        assert!(g.lie[0] >= DRY, "a pool of it out on the floor");
        // At its widest, by `depth_at` in the shader, against a body of 0.4 in a cell's middle.
        assert!(g.lie[1] * 1.65 < 0.55, "{}", g.lie[1] * 1.65);
    }

    #[test]
    fn the_wall_map_grows_from_the_foot_of_a_wall() {
        let mut m = WallMap::new(IVec2::ZERO, IVec2::splat(8));
        assert!(m.add(IVec2::new(3, 3)) && !m.add(IVec2::new(3, 3)));
        let at = |x: f32, y: f32| m.px[((y * 8.0) as i32 * 64 + (x * 8.0) as i32) as usize] as f32 / 255.0 * REACH;
        assert_eq!(at(3.5, 3.5), 0.0);
        assert!((at(4.5, 3.5) - 0.5).abs() < 0.1, "{}", at(4.5, 3.5));
        assert_eq!(at(7.5, 3.5), REACH);
    }

    #[test]
    fn the_shader_reaches_as_far_as_the_map() {
        let src = include_str!("../assets/shaders/delve_floor.wesl");
        assert!(src.contains(&format!("const REACH: f32 = {REACH:.1};")));
    }

    #[test]
    fn the_system_can_run() {
        let mut world = World::new();
        IntoSystem::into_system(lay).initialize(&mut world);
    }
}

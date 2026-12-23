//! Drawing only: the server owns which cells are wall and which are in sight.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::delve_fog::FogOfWar;
use crate::floor_fall::{crumbled, lean};
use crate::hd2d;
use crate::world_render::{DungeonSceneRes, WorldAssets};

/// The light and stone of one dungeon theme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ThemeLook {
    pub(crate) fog: Color,
    pub(crate) ambient: Color,
    pub(crate) ambient_lux: f32,
    pub(crate) sun: Color,
    pub(crate) sun_lux: f32,
    pub(crate) wall: Color,
    pub(crate) flame: Color,
}

const fn rgb(c: [f32; 3]) -> Color {
    Color::srgb(c[0], c[1], c[2])
}

/// `None` for a name that is not a biome.
fn authored(theme: &str) -> Option<ThemeLook> {
    let (fog, ambient, ambient_lux, sun, sun_lux, wall, flame) = match theme {
        "field" | "forest" => ([0.05, 0.11, 0.07], [0.34, 0.50, 0.36], 165.0, [0.72, 0.86, 0.66], 3400.0, [0.56, 0.68, 0.50], [1.0, 0.66, 0.30]),
        "desert" => ([0.12, 0.09, 0.06], [0.56, 0.44, 0.30], 180.0, [0.95, 0.82, 0.58], 3600.0, [0.86, 0.75, 0.54], [1.0, 0.74, 0.34]),
        "ashfall" => ([0.10, 0.06, 0.06], [0.50, 0.30, 0.26], 150.0, [0.90, 0.50, 0.40], 3000.0, [0.52, 0.44, 0.46], [1.0, 0.38, 0.16]),
        "tundra" => ([0.07, 0.09, 0.12], [0.42, 0.50, 0.62], 175.0, [0.72, 0.82, 0.98], 3400.0, [0.82, 0.88, 0.96], [0.50, 0.78, 1.0]),
        "mire" => ([0.05, 0.09, 0.07], [0.32, 0.44, 0.36], 150.0, [0.66, 0.82, 0.62], 3000.0, [0.56, 0.66, 0.56], [0.58, 1.0, 0.46]),
        "amber_wood" => ([0.12, 0.08, 0.03], [0.56, 0.42, 0.22], 170.0, [1.0, 0.78, 0.42], 3400.0, [0.80, 0.60, 0.36], [1.0, 0.70, 0.22]),
        "seized_engine" => ([0.06, 0.06, 0.05], [0.44, 0.40, 0.32], 150.0, [0.94, 0.78, 0.54], 3000.0, [0.68, 0.54, 0.36], [0.40, 0.92, 1.0]),
        "nestiphian_cradle" => ([0.09, 0.04, 0.10], [0.48, 0.30, 0.52], 155.0, [0.88, 0.62, 0.90], 3000.0, [0.64, 0.44, 0.66], [0.94, 0.40, 1.0]),
        "hearth_plains" => ([0.12, 0.05, 0.04], [0.54, 0.34, 0.28], 160.0, [0.98, 0.66, 0.50], 3200.0, [0.74, 0.46, 0.38], [1.0, 0.50, 0.24]),
        "seraphic_oubliette" => ([0.09, 0.09, 0.07], [0.54, 0.52, 0.42], 190.0, [1.0, 0.96, 0.78], 3800.0, [0.94, 0.90, 0.74], [1.0, 0.94, 0.66]),
        _ => return None,
    };
    Some(ThemeLook {
        fog: rgb(fog),
        ambient: rgb(ambient),
        ambient_lux,
        sun: rgb(sun),
        sun_lux,
        wall: rgb(wall),
        flame: rgb(flame),
    })
}

pub(crate) fn look_of(theme: &str) -> ThemeLook {
    authored(theme).unwrap_or(ThemeLook {
        fog: Color::srgb(0.06, 0.06, 0.08),
        ambient: Color::srgb(0.42, 0.44, 0.52),
        ambient_lux: 160.0,
        sun: Color::srgb(0.80, 0.82, 0.90),
        sun_lux: 3300.0,
        wall: Color::srgb(0.74, 0.74, 0.80),
        flame: Color::srgb(1.0, 0.70, 0.36),
    })
}

/// How much of its theme's light a delve keeps: its torches and lamps make up the rest.
pub(crate) const DELVE_AMBIENT: f32 = 0.30;
pub(crate) const DELVE_SUN: f32 = 0.15;

const DOOR: Color = Color::srgb(0.60, 0.42, 0.26);
pub(crate) const TALL: f32 = 2.0;
const LOW: f32 = 0.55;
const RISE_RATE: f32 = 7.0;
/// The share of its colour a wall keeps when it is remembered but not in sight, to match
/// the floor under the fog of war.
const REMEMBERED: f32 = 0.41;

#[derive(Component)]
pub(crate) struct DelveWall {
    pub(crate) cell: IVec2,
    pub(crate) door: bool,
    pub(crate) height: f32,
    want: f32,
    worn: Option<(bool, bool)>,
    torch: Option<Entity>,
    /// How far it has come down with its floor, 0 to 1.
    given: f32,
}

/// A wall or a shut door of a delve floor. It is given its shape by [`raise_walls`].
pub(crate) fn wall(x: f32, y: f32, door: bool) -> impl Bundle {
    (
        DelveWall {
            cell: IVec2::new(x.floor() as i32, y.floor() as i32),
            door,
            height: LOW,
            want: LOW,
            worn: None,
            torch: None,
            given: 0.0,
        },
        Transform::from_xyz(x, 0.0, y),
        Visibility::default(),
    )
}

/// The meshes and materials every wall and torch of the current theme shares.
#[derive(Resource, Default)]
pub(crate) struct WallKit {
    theme: Option<String>,
    tall: Handle<Mesh>,
    low: Handle<Mesh>,
    /// By `[door][in sight]`.
    stone: [[Handle<StandardMaterial>; 2]; 2],
    bracket: Handle<Mesh>,
    iron: Handle<StandardMaterial>,
    flame: [Handle<StandardMaterial>; FLAME_FRAMES],
    flame_color: Color,
}

/// A block standing on the ground, one cell wide, with its courses square whatever its
/// height. The foot of each face and the cap are darker, so it reads as cut out of rock.
fn block(height: f32, foot: f32, cap: f32) -> Mesh {
    let (mut pos, mut nor, mut uv, mut col, mut idx) = (vec![], vec![], vec![], vec![], vec![]);
    let mut quad = |p: [[f32; 3]; 4], n: [f32; 3], v: f32, shade: [f32; 4]| {
        let base = pos.len() as u32;
        pos.extend(p);
        nor.extend([n; 4]);
        uv.extend([[0.0, v], [1.0, v], [1.0, 0.0], [0.0, 0.0]]);
        col.extend(shade.map(|s| [s, s, s, 1.0]));
        idx.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
    };
    let h = height;
    let sides = [
        ([[-0.5, 0.0, 0.5], [0.5, 0.0, 0.5], [0.5, h, 0.5], [-0.5, h, 0.5]], [0.0, 0.0, 1.0]),
        ([[0.5, 0.0, -0.5], [-0.5, 0.0, -0.5], [-0.5, h, -0.5], [0.5, h, -0.5]], [0.0, 0.0, -1.0]),
        ([[0.5, 0.0, 0.5], [0.5, 0.0, -0.5], [0.5, h, -0.5], [0.5, h, 0.5]], [1.0, 0.0, 0.0]),
        ([[-0.5, 0.0, -0.5], [-0.5, 0.0, 0.5], [-0.5, h, 0.5], [-0.5, h, -0.5]], [-1.0, 0.0, 0.0]),
    ];
    for (p, n) in sides {
        quad(p, n, h, [foot, foot, 1.0, 1.0]);
    }
    quad([[-0.5, h, 0.5], [0.5, h, 0.5], [0.5, h, -0.5], [-0.5, h, -0.5]], [0.0, 1.0, 0.0], 1.0, [cap; 4]);
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

impl WallKit {
    /// Whether it had to change into `theme`.
    pub(crate) fn wear(&mut self, theme: &str, wa: &WorldAssets, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>) -> bool {
        let change = self.theme.as_deref() != Some(theme);
        if change {
            self.dress(theme, wa, meshes, mats);
        }
        change
    }

    pub(crate) fn face(&self) -> Handle<StandardMaterial> {
        self.stone[0][1].clone()
    }

    pub(crate) fn flame(&self, frame: usize) -> Handle<StandardMaterial> {
        self.flame[frame].clone()
    }

    pub(crate) fn flame_color(&self) -> Color {
        self.flame_color
    }

    fn dress(&mut self, theme: &str, wa: &WorldAssets, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>) {
        let look = look_of(theme);
        if self.theme.is_none() {
            self.tall = meshes.add(block(TALL, 0.45, 0.30));
            self.low = meshes.add(block(LOW, 0.70, 0.75));
            self.bracket = meshes.add(Cuboid::new(0.14, 0.34, 0.14));
            self.iron = mats.add(StandardMaterial {
                base_color: Color::srgb(0.16, 0.14, 0.14),
                perceptual_roughness: 0.9,
                ..default()
            });
        }
        let mut stone = |tint: Color, share: f32| {
            let c = tint.to_linear() * share;
            mats.add(StandardMaterial {
                base_color: Color::LinearRgba(c.with_alpha(1.0)),
                base_color_texture: Some(wa.wall_tex.clone()),
                perceptual_roughness: 1.0,
                ..default()
            })
        };
        self.stone = [look.wall, DOOR].map(|t| [stone(t, REMEMBERED), stone(t, 1.0)]);
        self.flame_color = look.flame;
        self.flame = std::array::from_fn(|i| {
            let hot = look.flame.to_linear() * 9.0;
            mats.add(StandardMaterial {
                base_color: Color::LinearRgba(hot.with_alpha(1.0)),
                base_color_texture: Some(wa.torch_flame[i].clone()),
                alpha_mode: AlphaMode::Mask(0.5),
                unlit: true,
                cull_mode: None,
                ..default()
            })
        });
        self.theme = Some(theme.to_string());
    }
}

/// Whether a wall `height` tall on `cell` would stand between `eye` and floor the group
/// has explored.
fn hides_floor(eye: Vec3, cell: IVec2, height: f32, open: impl Fn(IVec2) -> bool) -> bool {
    if eye.y <= height + 0.1 {
        return true;
    }
    let from = Vec2::new(eye.x, eye.z);
    let to = cell.as_vec2() + Vec2::splat(0.5) - from;
    let far = to.length();
    if far < 0.01 {
        return true;
    }
    let dir = to / far;
    let side = dir.perp() * 0.4;
    let lands = (far + 0.5) * eye.y / (eye.y - height);
    let mut at = far + 0.6;
    while at <= lands + 0.25 {
        for off in [Vec2::ZERO, side, -side] {
            let c = (from + dir * at + off).floor().as_ivec2();
            if c != cell && open(c) {
                return true;
            }
        }
        at += 0.5;
    }
    false
}

/// Which way a torch on this wall faces, if it carries one: evenly spaced along each side
/// of a room, and the same every visit.
pub(crate) fn torch_side(cell: IVec2, open: impl Fn(IVec2) -> bool) -> Option<IVec2> {
    const EVERY: i32 = 5;
    [(IVec2::Y, cell.x), (IVec2::X, cell.y + 2), (IVec2::NEG_X, cell.y + 2), (IVec2::NEG_Y, cell.x + 2)]
        .into_iter()
        .find(|(n, along)| along.rem_euclid(EVERY) == 0 && open(cell + *n))
        .map(|(n, _)| n)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn raise_walls(
    mut commands: Commands,
    scene: Res<DungeonSceneRes>,
    fog: Res<FogOfWar>,
    wa: Option<Res<WorldAssets>>,
    time: Res<Time>,
    mut unrest: ResMut<crate::floor_fall::Unrest>,
    mut kit: ResMut<WallKit>,
    mut next_look: Local<f32>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    cam: Query<&Transform, (With<Camera3d>, Without<DelveWall>)>,
    mut walls: Query<(Entity, &mut DelveWall, &mut Transform)>,
) {
    if !(scene.active && scene.delve) {
        return;
    }
    let (Some(wa), Ok(cam)) = (wa, cam.single()) else { return };
    let retheme = kit.theme.as_deref() != Some(scene.theme.as_str())
        && kit.wear(&scene.theme, &wa, &mut meshes, &mut mats);
    let now = time.elapsed_secs();
    if now >= *next_look || walls.iter().any(|(_, w, _)| w.worn.is_none()) {
        *next_look = now + 0.1;
        let (w, h) = (scene.width as i32, scene.height as i32);
        let inside = |c: IVec2| c.x >= 0 && c.y >= 0 && c.x < w && c.y < h;
        let mut solid = vec![false; (w * h).max(0) as usize];
        for (_, wall, _) in &walls {
            if inside(wall.cell) {
                solid[(wall.cell.y * w + wall.cell.x) as usize] = true;
            }
        }
        let open = |c: IVec2| {
            inside(c) && !solid[(c.y * w + c.x) as usize] && fog.sight(c.x as u32, c.y as u32) > 0
        };
        for (e, mut wall, _) in &mut walls {
            let want = if hides_floor(cam.translation, wall.cell, TALL, open) { LOW } else { TALL };
            if wall.want != want {
                wall.want = want;
            }
            if wall.torch.is_none() && !wall.door {
                if let Some(side) = torch_side(wall.cell, open) {
                    wall.torch = Some(spawn_torch(&mut commands, &kit, &wa, e, wall.cell, side));
                }
            }
        }
    }
    let ease = 1.0 - (-time.delta_secs() * RISE_RATE).exp();
    for (e, mut wall, mut tf) in &mut walls {
        let seen = fog.sight(wall.cell.x.max(0) as u32, wall.cell.y.max(0) as u32) == 2;
        if wall.height != wall.want {
            let left = wall.want - wall.height;
            wall.height = if left.abs() < 0.02 { wall.want } else { wall.height + left * ease };
        }
        let low = wall.height == LOW;
        // A wall that holds a torch or a door stands to the end.
        let given = if wall.door || wall.torch.is_some() { 0.0 } else { crumbled(wall.cell, unrest.fall) };
        if wall.given != given {
            if wall.given == 0.0 && seen {
                unrest.landed.push(tf.translation.with_y(0.2));
            }
            wall.given = given;
            tf.rotation = lean(wall.cell, given);
        }
        let scale = if low { 1.0 } else { wall.height / TALL } * (1.0 - 0.62 * given);
        if tf.scale.y != scale {
            tf.scale.y = scale;
        }
        if retheme || wall.worn != Some((low, seen)) {
            wall.worn = Some((low, seen));
            commands.entity(e).insert((
                Mesh3d(if low { kit.low.clone() } else { kit.tall.clone() }),
                MeshMaterial3d(kit.stone[usize::from(wall.door)][usize::from(seen)].clone()),
            ));
        }
    }
}

pub(crate) const FLAME_FRAMES: usize = 4;
pub(crate) const FLAME_FPS: f32 = 9.0;
/// How many torches throw light at once: the nearest to the party that it can see. None
/// casts a shadow, which is what makes a point light dear.
pub(crate) const TORCH_LIGHTS: usize = 6;
pub(crate) const TORCH_POWER: f32 = 420_000.0;
pub(crate) const TORCH_RANGE: f32 = 11.0;
/// How far up a tall wall a torch hangs.
const HANGS_AT: f32 = 1.15;

#[derive(Component)]
pub(crate) struct Torch {
    wall: Entity,
    cell: IVec2,
    phase: f32,
    frame: usize,
}

#[derive(Component)]
pub(crate) struct Flame;

#[derive(Component)]
pub(crate) struct TorchLight {
    torch: Option<Entity>,
    level: f32,
}

impl TorchLight {
    /// The torch it is lighting, once it is well lit.
    pub(crate) fn burning(&self) -> Option<Entity> {
        self.torch.filter(|_| self.level > 0.5)
    }
}

fn spawn_torch(commands: &mut Commands, kit: &WallKit, wa: &WorldAssets, wall: Entity, cell: IVec2, side: IVec2) -> Entity {
    let at = cell.as_vec2() + Vec2::splat(0.5) + side.as_vec2() * 0.57;
    let phase = ((cell.x * 37 + cell.y * 101).rem_euclid(97)) as f32 / 97.0;
    commands
        .spawn((
            Torch { wall, cell, phase, frame: 0 },
            Transform::from_xyz(at.x, LOW, at.y),
            Visibility::default(),
        ))
        .with_children(|p| bracket_and_flame(p, kit, wa))
        .id()
}

pub(crate) fn bracket_and_flame(p: &mut ChildSpawnerCommands, kit: &WallKit, wa: &WorldAssets) {
    p.spawn((Mesh3d(kit.bracket.clone()), MeshMaterial3d(kit.iron.clone())));
    p.spawn((
        Flame,
        Mesh3d(wa.sprite_quad.clone()),
        MeshMaterial3d(kit.flame[0].clone()),
        Transform::from_xyz(0.0, 0.45, 0.0).with_scale(Vec3::splat(0.75 / 2.2)),
        hd2d::Billboard,
        hd2d::NoShadowEver,
        bevy::light::NotShadowCaster,
    ));
}

/// A flame's brightness, wandering a little either side of 1 and never far from it.
pub(crate) fn flicker(t: f32, phase: f32) -> f32 {
    let p = phase * TAU;
    1.0 + 0.09 * (t * 7.3 + p).sin() + 0.06 * (t * 12.7 + p * 2.0).sin() + 0.03 * (t * 23.1 + p * 3.0).sin()
}

#[allow(clippy::type_complexity)]
pub(crate) fn burn_torches(
    mut commands: Commands,
    scene: Res<DungeonSceneRes>,
    session: Res<crate::Session>,
    fog: Res<FogOfWar>,
    time: Res<Time>,
    kit: Res<WallKit>,
    walls: Query<&DelveWall>,
    party: Query<(&crate::WorldEntity, &Transform), (Without<Torch>, Without<TorchLight>)>,
    mut torches: Query<(Entity, &mut Torch, &mut Transform, &Children), Without<TorchLight>>,
    mut flames: Query<&mut MeshMaterial3d<StandardMaterial>, With<Flame>>,
    mut lights: Query<(Entity, &mut TorchLight, &mut PointLight, &mut Transform), Without<Torch>>,
) {
    if !(scene.active && scene.delve) {
        for e in torches.iter().map(|t| t.0).chain(lights.iter().map(|l| l.0)) {
            commands.entity(e).despawn();
        }
        return;
    }
    let t = time.elapsed_secs();
    let me = party.iter().find(|(we, _)| we.0 == session.player_id).map(|(_, tf)| tf.translation);
    let mut near: Vec<(f32, Entity, Vec3, f32)> = Vec::new();
    for (e, mut torch, mut tf, children) in &mut torches {
        let Ok(wall) = walls.get(torch.wall) else {
            commands.entity(e).despawn();
            continue;
        };
        let y = (wall.height - 0.1).min(HANGS_AT);
        if tf.translation.y != y {
            tf.translation.y = y;
        }
        let frame = ((t * FLAME_FPS + torch.phase * 40.0) as usize) % FLAME_FRAMES;
        if torch.frame != frame || kit.is_changed() {
            torch.frame = frame;
            for &c in children {
                if let Ok(mut m) = flames.get_mut(c) {
                    m.0 = kit.flame[frame].clone();
                }
            }
        }
        let seen = fog.sight(torch.cell.x.max(0) as u32, torch.cell.y.max(0) as u32) == 2;
        if let (true, Some(me)) = (seen, me) {
            near.push((me.distance_squared(tf.translation), e, tf.translation, torch.phase));
        }
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(TORCH_LIGHTS);
    for _ in lights.iter().count()..TORCH_LIGHTS {
        commands.spawn((
            TorchLight { torch: None, level: 0.0 },
            PointLight { intensity: 0.0, range: TORCH_RANGE, shadow_maps_enabled: false, ..default() },
            Transform::default(),
        ));
    }
    let mut unlit: Vec<_> =
        near.iter().filter(|n| !lights.iter().any(|(_, l, ..)| l.torch == Some(n.1))).copied().collect();
    let step = time.delta_secs() * 3.0;
    for (_, mut l, mut light, mut tf) in &mut lights {
        let mut kept = near.iter().find(|n| l.torch == Some(n.1)).copied();
        if kept.is_none() && l.level <= 0.0 {
            kept = unlit.pop();
            l.torch = kept.map(|n| n.1);
        }
        l.level = (l.level + if kept.is_some() { step } else { -step }).clamp(0.0, 1.0);
        if let Some((_, _, at, phase)) = kept {
            // Off the wall a little, or it lights nothing but the stone it hangs on.
            let toward = me.map_or(Vec3::ZERO, |m| ((m - at) * Vec3::new(1.0, 0.0, 1.0)).normalize_or_zero());
            tf.translation = at + Vec3::Y * 0.55 + toward * 0.35;
            light.color = kit.flame_color;
            light.intensity = TORCH_POWER * l.level * flicker(t, phase);
        } else {
            light.intensity = light.intensity.min(TORCH_POWER) * l.level;
        }
    }
}

/// How dark it is where the party stands, 0 to 1. Lamps are lit by this. The hour of the
/// day above does not reach a dungeon.
pub(crate) fn darkness(day: f32, scene: &DungeonSceneRes, dungeon_dark: f32) -> f32 {
    let night = (1.0 - day).clamp(0.0, 1.0);
    if scene.active { night.max(dungeon_dark) } else { night }
}

/// The one angle light falls at underground, whatever the hour above.
pub(crate) fn sun_angle() -> Transform {
    Transform::from_rotation(Quat::from_euler(EulerRot::YXZ, 0.45 * FRAC_PI_2, -0.62 * FRAC_PI_2, 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_biome_has_a_look_of_its_own() {
        let mut seen: Vec<(&str, ThemeLook)> = Vec::new();
        for b in meld_proto::regions::BIOMES {
            let look = authored(b).unwrap_or_else(|| panic!("{b} would be drawn in the default grey"));
            for (other, l) in &seen {
                let meadow_and_wood = ["field", "forest"].contains(&b) && ["field", "forest"].contains(other);
                assert!(meadow_and_wood || (l.wall != look.wall && l.fog != look.fog), "{b} looks like {other}");
            }
            seen.push((b, look));
        }
    }

    const EYE: Vec3 = Vec3::new(10.5, 7.5, 20.5);

    #[test]
    fn a_wall_with_nothing_behind_it_stands_tall() {
        let open = |c: IVec2| (5..16).contains(&c.x) && (11..18).contains(&c.y);
        for x in 5..16 {
            assert!(!hides_floor(EYE, IVec2::new(x, 10), TALL, open), "the far wall at {x}");
            assert!(hides_floor(EYE, IVec2::new(x, 18), TALL, open), "the near wall at {x} hides the room");
        }
    }

    #[test]
    fn a_wall_between_two_rooms_drops_once_the_far_one_is_explored() {
        let near = |c: IVec2| (5..16).contains(&c.x) && (11..18).contains(&c.y);
        let both = |c: IVec2| near(c) || ((5..16).contains(&c.x) && (3..10).contains(&c.y));
        assert!(!hides_floor(EYE, IVec2::new(10, 10), TALL, near));
        assert!(hides_floor(EYE, IVec2::new(10, 10), TALL, both));
    }

    #[test]
    fn a_wall_never_stands_over_a_low_camera() {
        assert!(hides_floor(Vec3::new(10.5, 1.5, 20.5), IVec2::new(10, 10), TALL, |_| false));
    }

    #[test]
    fn torches_are_spaced_and_face_the_floor() {
        let open = |c: IVec2| c.y == 1;
        let lit: Vec<i32> = (0..28).filter(|&x| torch_side(IVec2::new(x, 0), open).is_some()).collect();
        assert_eq!(lit, [0, 5, 10, 15, 20, 25]);
        assert_eq!(torch_side(IVec2::new(5, 0), open), Some(IVec2::Y));
        assert_eq!(torch_side(IVec2::new(5, 5), open), None, "a wall with no floor beside it");
    }

    #[test]
    fn the_systems_can_run() {
        let mut world = World::new();
        IntoSystem::into_system(raise_walls).initialize(&mut world);
        IntoSystem::into_system(burn_torches).initialize(&mut world);
    }

    #[test]
    fn a_flame_wavers_and_never_goes_out() {
        for i in 0..2000 {
            let f = flicker(i as f32 * 0.016, 0.3);
            assert!((0.8..=1.2).contains(&f), "{f}");
        }
    }

    #[test]
    fn lamps_burn_underground_at_noon() {
        let mut scene = DungeonSceneRes::default();
        assert_eq!(darkness(1.0, &scene, 0.7), 0.0);
        assert_eq!(darkness(0.0, &scene, 0.7), 1.0);
        scene.active = true;
        assert_eq!(darkness(1.0, &scene, 0.7), 0.7);
        assert_eq!(darkness(0.0, &scene, 0.7), 1.0);
    }
}

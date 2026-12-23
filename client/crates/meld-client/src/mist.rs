//! Ground that strikes everyone who fights on it (DG-55): how it lies on a delve floor before
//! the fight, how it fills the room during one, and what the player is told of it.

use std::collections::HashSet;
use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use meld_client::net::EntityKind;

use crate::delve_air::roll;
use crate::delve_arena::{Arena, BACK, FRONT};
use crate::delve_fog::FogOfWar;
use crate::delve_walls::DelveWall;
use crate::world_render::DungeonSceneRes;
use crate::{glass, BattleData, Overworld};

/// The side of one square of the sheet, in tiles.
const PIXEL: f32 = 0.2;
/// Over the grime, under the health rings and the command wheel.
const LIFT: f32 = 0.017;
const SHADES: usize = 6;
const THICKEST: f32 = 0.24;
const PUFFS: u32 = 46;
const PUFF_LIFE: f32 = 5.0;
/// How long a strike shows.
const FLARE: f32 = 0.7;
const REACH: i32 = 11;

#[derive(Component)]
pub(crate) struct Mist;

#[derive(Component)]
pub(crate) struct Puff {
    seed: u32,
    age: f32,
    life: f32,
    from: Vec3,
}

#[derive(Resource, Default)]
pub(crate) struct MistKit {
    quad: Handle<Mesh>,
    sheet: Handle<StandardMaterial>,
    /// Thinnest first.
    puffs: Vec<Handle<StandardMaterial>>,
}

fn color_of(room: &str) -> Vec3 {
    match room {
        meld_proto::rooms::ACID_MIST => Vec3::new(0.34, 0.74, 0.06),
        _ => Vec3::splat(0.5),
    }
}

fn noise(x: f32, y: f32) -> f32 {
    let (cx, cy) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (fx, fy) = (ease(x - cx), ease(y - cy));
    let at = |i: f32, j: f32| roll((cx + i) as i32 as u32, ((cy + j) as i32 as u32).wrapping_mul(193));
    let (a, b) = (at(0.0, 0.0).lerp(at(1.0, 0.0), fx), at(0.0, 1.0).lerp(at(1.0, 1.0), fx));
    a.lerp(b, fy)
}

/// How thick the mist is at a point, as one of [`SHADES`] steps, where `depth` is 0 at the edge
/// of the patch and 1 well inside it.
fn shade(at: Vec2, depth: f32) -> usize {
    let n = noise(at.x * 0.35, at.y * 0.35) * 0.8 + noise(at.x * 1.1 + 40.0, at.y * 1.1) * 0.2;
    ((depth * 1.15 + (n - 0.5) * 0.9).clamp(0.0, 1.0) * SHADES as f32).round() as usize
}

/// One flat mesh, so two patches that overlap are never painted twice.
fn sheet(cells: impl Iterator<Item = IVec2>, depth: impl Fn(Vec2) -> f32) -> Mesh {
    let (mut pos, mut col, mut idx) = (Vec::new(), Vec::new(), Vec::new());
    let per = (1.0 / PIXEL) as i32;
    for cell in cells {
        for (i, j) in (0..per).flat_map(|j| (0..per).map(move |i| (i, j))) {
            let at = cell.as_vec2() + Vec2::new(i as f32, j as f32) * PIXEL;
            let step = shade(at, depth(at + PIXEL * 0.5));
            if step == 0 {
                continue;
            }
            let k = pos.len() as u32;
            for (dx, dz) in [(0.0, 0.0), (0.0, PIXEL), (PIXEL, PIXEL), (PIXEL, 0.0)] {
                pos.push([at.x + dx, LIFT, at.y + dz]);
                // Darker than the air over it, or the ground reads as grass.
                col.push([0.42, 0.42, 0.42, step as f32 / SHADES as f32]);
            }
            idx.extend([k, k + 1, k + 2, k, k + 2, k + 3]);
        }
    }
    let n = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

fn puff_picture() -> Image {
    const N: u32 = 20;
    let mut px = Vec::with_capacity((N * N * 4) as usize);
    for (y, x) in (0..N).flat_map(|y| (0..N).map(move |x| (y, x))) {
        let p = (Vec2::new(x as f32, y as f32) + 0.5) / N as f32 * 2.0 - 1.0;
        let edge = 1.0 - p.length() + (noise(x as f32 * 0.3, y as f32 * 0.3) - 0.5) * 0.7;
        let a = ((edge * 1.6).clamp(0.0, 1.0) * 4.0).round() / 4.0;
        px.extend([255, 255, 255, (a * 255.0) as u8]);
    }
    let size = Extent3d { width: N, height: N, depth_or_array_layers: 1 };
    let mut image = Image::new(size, TextureDimension::D2, px, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
    image.sampler = ImageSampler::nearest();
    image
}

impl MistKit {
    fn wear(&mut self, room: &str, images: &mut Assets<Image>, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>) {
        let c = color_of(room);
        let picture = images.add(puff_picture());
        let see_through = |a: f32| StandardMaterial {
            base_color: LinearRgba::new(c.x, c.y, c.z, a).into(),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            ..default()
        };
        self.quad = meshes.add(Rectangle::new(1.0, 1.0));
        self.sheet = mats.add(see_through(THICKEST));
        self.puffs = (1..=SHADES)
            .map(|i| {
                let faint = see_through(0.30 * i as f32 / SHADES as f32);
                mats.add(StandardMaterial { base_color_texture: Some(picture.clone()), ..faint })
            })
            .collect();
    }

    fn lay(&self, commands: &mut Commands, flat: Handle<Mesh>) {
        commands.spawn((Mist, Mesh3d(flat), MeshMaterial3d(self.sheet.clone()), Transform::default(), NotShadowCaster, NotShadowReceiver));
        for seed in 0..PUFFS {
            commands.spawn((
                Mist,
                Puff { seed: seed * 101 + 1, age: 0.0, life: 0.0, from: Vec3::ZERO },
                Mesh3d(self.quad.clone()),
                MeshMaterial3d(self.puffs[0].clone()),
                Transform::from_scale(Vec3::ZERO),
                NotShadowCaster,
                NotShadowReceiver,
            ));
        }
    }

    /// `flare` runs from 1 on a strike to 0.
    fn stir<'a>(
        &self,
        puffs: impl Iterator<Item = (Mut<'a, Puff>, Mut<'a, Transform>, Mut<'a, MeshMaterial3d<StandardMaterial>>)>,
        dt: f32,
        facing: Quat,
        flare: f32,
        spot: impl Fn(f32, f32) -> Option<IVec2>,
    ) {
        for (mut p, mut tf, mut mat) in puffs {
            p.age += dt;
            if p.age >= p.life {
                let first = p.life == 0.0;
                p.seed = p.seed.wrapping_add(7919);
                let r = |n| roll(p.seed, n);
                let at = spot(r(1), r(2)).map(|c| Vec3::new(c.x as f32 + r(3), 0.30 + r(4) * 0.45, c.y as f32 + r(5)));
                let life = if at.is_some() { PUFF_LIFE * (0.7 + 0.6 * r(6)) } else { 0.2 };
                let age = if first { life * r(7) } else { 0.0 };
                (p.from, p.life, p.age) = (at.unwrap_or(Vec3::NEG_Y * 50.0), life, age);
            }
            let whole = (p.age / p.life * TAU * 0.5).sin();
            let wander = roll(p.seed, 8) * TAU;
            tf.translation = p.from + Vec3::new((p.age * 0.35 + wander).sin() * 0.5, p.age * 0.07, 0.0);
            tf.rotation = facing;
            tf.scale = Vec3::splat((1.3 + roll(p.seed, 9) * 1.4) * (0.6 + 0.4 * whole) * (1.0 + 0.35 * flare));
            let step = ((whole + 0.5 * flare).min(1.0) * SHADES as f32).ceil().max(1.0) as usize - 1;
            if mat.0 != self.puffs[step] {
                mat.0 = self.puffs[step].clone();
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Lying {
    cells: HashSet<IVec2>,
    next_look: f32,
}

/// The mist on a delve floor, over what of it the party has seen.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn lie(
    mut commands: Commands,
    scene: Res<DungeonSceneRes>,
    session: Res<crate::Session>,
    world: Res<Overworld>,
    fog: Res<FogOfWar>,
    time: Res<Time>,
    mut kit: ResMut<MistKit>,
    mut lying: Local<Lying>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    cam: Query<&Transform, (With<Camera3d>, Without<Puff>)>,
    walls: Query<&DelveWall>,
    standing: Query<Entity, With<Mist>>,
    mut puffs: Query<(&mut Puff, &mut Transform, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let now = time.elapsed_secs();
    if now >= lying.next_look || standing.is_empty() != lying.cells.is_empty() {
        lying.next_look = now + 0.3;
        let banks: Vec<(Vec2, f32, &str)> = world
            .entities
            .values()
            .filter(|e| scene.active && scene.delve && e.kind == EntityKind::Mist)
            .map(|e| (Vec2::new(e.x, e.y), e.radius, e.name.as_deref().unwrap_or("")))
            .collect();
        let solid: HashSet<IVec2> = walls.iter().filter(|w| !w.door).map(|w| w.cell).collect();
        let mut cells = HashSet::new();
        for (mid, r, _) in &banks {
            let (lo, hi) = ((*mid - *r).floor().as_ivec2(), (*mid + *r).ceil().as_ivec2());
            for c in (lo.y..hi.y).flat_map(|y| (lo.x..hi.x).map(move |x| IVec2::new(x, y))) {
                let seen = c.x >= 0 && c.y >= 0 && fog.sight(c.x as u32, c.y as u32) > 0;
                if seen && !solid.contains(&c) {
                    cells.insert(c);
                }
            }
        }
        if cells != lying.cells || standing.is_empty() != cells.is_empty() {
            for e in &standing {
                commands.entity(e).despawn();
            }
            if let Some((.., room)) = banks.first().filter(|_| !cells.is_empty()) {
                kit.wear(room, &mut images, &mut meshes, &mut mats);
                let depth = |at: Vec2| banks.iter().map(|(m, r, _)| (r - at.distance(*m)) / 2.5).fold(0.0, f32::max);
                let flat = meshes.add(sheet(cells.iter().copied(), depth));
                kit.lay(&mut commands, flat);
            }
            lying.cells = cells;
            return;
        }
    }
    let (Ok(cam), Some(me)) = (cam.single(), world.entities.get(&session.player_id)) else { return };
    if lying.cells.is_empty() {
        return;
    }
    let here = Vec2::new(me.x, me.y).floor().as_ivec2();
    kit.stir(puffs.iter_mut(), time.delta_secs(), cam.rotation, 0.0, |u, v| {
        let c = here + (Vec2::new(u, v) * (2 * REACH + 1) as f32).as_ivec2() - IVec2::splat(REACH);
        (lying.cells.contains(&c) && fog.sight(c.x as u32, c.y as u32) == 2).then_some(c)
    });
}

#[derive(Default)]
pub(crate) struct Beat {
    seen: u32,
    since: f32,
}

/// The mist round a fight, which flares each time it strikes.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn fill_arena(
    mut commands: Commands,
    battle: Res<BattleData>,
    time: Res<Time>,
    mut kit: ResMut<MistKit>,
    mut beat: Local<Beat>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    arena: Query<Ref<Arena>>,
    cam: Query<&Transform, (With<Camera3d>, Without<Puff>)>,
    bodies: Query<&Transform, (With<crate::battle::BattleActor>, Without<Puff>, Without<Camera3d>)>,
    standing: Query<Entity, With<Mist>>,
    mut puffs: Query<(&mut Puff, &mut Transform, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let (Some(room), Ok(arena), Ok(cam)) = (battle.room, arena.single(), cam.single()) else {
        for e in &standing {
            commands.entity(e).despawn();
        }
        return;
    };
    let half = arena.half;
    if arena.is_added() || standing.is_empty() {
        for e in &standing {
            commands.entity(e).despawn();
        }
        kit.wear(room.key, &mut images, &mut meshes, &mut mats);
        let cells = (BACK..FRONT).flat_map(|z| (-half..half).map(move |x| IVec2::new(x, z)));
        let shift = Vec2::splat((arena.fight % 512) as f32);
        let flat = meshes.add(sheet(cells, |at| 0.42 + (noise(at.x * 0.2 + shift.x, at.y * 0.2) - 0.5) * 0.5));
        kit.lay(&mut commands, flat);
        *beat = Beat { seen: battle.room_beats, since: FLARE };
        return;
    }
    let was = beat.since;
    beat.since += time.delta_secs();
    let staged = crate::flags::room_flag().is_some() && beat.since > 3.0;
    if battle.room_beats != beat.seen || staged {
        beat.seen = battle.room_beats;
        beat.since = 0.0;
    }
    let flare = (1.0 - beat.since / FLARE).max(0.0);
    if was < FLARE || flare > 0.0 {
        if let Some(mut m) = mats.get_mut(&kit.sheet) {
            m.base_color.set_alpha(THICKEST * (1.0 + 1.2 * flare));
        }
    }
    let deep = FRONT - BACK;
    kit.stir(puffs.iter_mut(), time.delta_secs(), cam.rotation, flare, |u, v| {
        let cell = IVec2::new((u * (2 * half) as f32) as i32 - half, (v * deep as f32) as i32 + BACK);
        let mid = cell.as_vec2() + 0.5;
        (!bodies.iter().any(|b| hides(mid, Vec2::new(b.translation.x, b.translation.z)))).then_some(cell)
    });
}

/// Whether a puff over `at` would come between the camera and somebody standing at `body`.
fn hides(at: Vec2, body: Vec2) -> bool {
    let d = at - body;
    d.x.abs() < 2.0 && (-0.8..3.2).contains(&d.y)
}

#[derive(Component)]
pub(crate) struct Warning;

/// Says what the room does, for as long as the fight lasts.
pub(crate) fn warn(mut commands: Commands, battle: Res<BattleData>, up: Query<Entity, With<Warning>>, mut said: Local<Option<&'static str>>) {
    let key = battle.room.map(|r| r.key);
    if *said == key && up.is_empty() == key.is_none() {
        return;
    }
    *said = key;
    for e in &up {
        commands.entity(e).despawn();
    }
    let Some(room) = battle.room else { return };
    let c = color_of(room.key);
    let color = Color::linear_rgb(c.x, c.y, c.z).mix(&Color::WHITE, 0.25);
    commands
        .spawn((
            Warning,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(12.0),
                top: Val::Px(12.0),
                max_width: Val::Percent(27.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(3.0),
                padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            BackgroundColor(glass::GLASS_THIN),
            BorderColor::all(color),
        ))
        .with_children(|p| {
            p.spawn(glass::text(room.name.to_uppercase(), 18.0, color));
            p.spawn(glass::text(room.warning.to_string(), 14.0, glass::DIM));
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_room_has_a_color_of_its_own() {
        let known: Vec<Vec3> = meld_proto::rooms::ROOMS.iter().map(|r| color_of(r.key)).collect();
        for (i, c) in known.iter().enumerate() {
            assert_ne!(*c, color_of("no such room"), "{}", meld_proto::rooms::ROOMS[i].key);
            assert!(!known[..i].contains(c));
        }
    }

    #[test]
    fn mist_thins_to_nothing_at_its_edge_and_is_thick_within() {
        let mean = |depth: f32| {
            let all = (0..400).map(|i| shade(Vec2::new((i % 20) as f32 * 0.7, (i / 20) as f32 * 0.7), depth) as f32);
            all.sum::<f32>() / 400.0
        };
        assert!(mean(0.0) < 0.6, "{}", mean(0.0));
        assert!(mean(1.0) > SHADES as f32 * 0.75, "{}", mean(1.0));
        assert!((1.0..SHADES as f32 * 0.75).contains(&mean(0.42)));
    }

    #[test]
    fn a_puff_keeps_out_from_in_front_of_a_body() {
        let body = Vec2::new(1.0, -4.5);
        assert!(hides(body, body) && hides(body + Vec2::new(0.5, 2.0), body));
        assert!(!hides(body - Vec2::new(0.0, 1.5), body), "behind a body it hides nobody");
        assert!(!hides(body + Vec2::new(2.5, 1.0), body));
    }

    #[test]
    fn the_sheet_never_leaves_its_cells() {
        let cells = [IVec2::new(-3, 2), IVec2::new(5, 5)];
        let mesh = sheet(cells.into_iter(), |_| 1.0);
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!("no positions")
        };
        assert!(!pos.is_empty());
        for quad in pos.chunks(4) {
            let mid = quad.iter().fold(Vec2::ZERO, |s, p| s + Vec2::new(p[0], p[2])) / 4.0;
            assert!(cells.contains(&mid.floor().as_ivec2()), "{mid}");
        }
    }
}

//! Rooms a trap has rigged (DG-55, DG-59): how the ground of one shows on a delve floor before
//! the fight, what it does to the room during one, and what the player is told of it.

use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use meld_client::net::EntityKind;
use meld_proto::rooms::{Act, RoomDef};

use crate::delve_air::roll;
use crate::delve_arena::{Arena, BACK, FRONT, TALL};
use crate::delve_fog::FogOfWar;
use crate::delve_walls::{DelveWall, WallKit};
use crate::world_render::DungeonSceneRes;
use crate::{glass, BattleData, Overworld};

/// The side of one square of the sheet, in tiles.
const PIXEL: f32 = 0.2;
/// Over the grime, under the health rings and the command wheel.
const LIFT: f32 = 0.017;
const SHADES: usize = 6;
const THICKEST: f32 = 0.24;
const PUFFS: u32 = 46;
/// How many cells an arena's puffs keep from its walls, so that none is cut off flat by one.
const PUFF_ROOM: i32 = 2;
const PUFF_LIFE: f32 = 5.0;
/// How long a strike shows.
const FLARE: f32 = 0.7;
const REACH: i32 = 11;

/// How long a dart is in the air, and how long the walls take to meet once time is up.
const DART_FLIGHT: f32 = 0.16;
const SLAM: f32 = 0.22;
/// The clock turns urgent.
const LAST_SECONDS: f32 = 10.0;

/// Everything this module draws.
#[derive(Component)]
pub(crate) struct Rigged;

#[derive(Component)]
pub(crate) struct Puff {
    seed: u32,
    age: f32,
    life: f32,
    from: Vec3,
    room: &'static str,
}

struct Look {
    sheet: Handle<StandardMaterial>,
    /// Thinnest first.
    puffs: Vec<Handle<StandardMaterial>>,
}

#[derive(Resource, Default)]
pub(crate) struct Kit {
    quad: Handle<Mesh>,
    looks: HashMap<&'static str, Look>,
}

fn color_of(room: &str) -> Vec3 {
    match room {
        meld_proto::rooms::ACID_MIST => Vec3::new(0.34, 0.74, 0.06),
        meld_proto::rooms::POISON_DARTS => Vec3::new(0.50, 0.20, 0.80),
        meld_proto::rooms::FURNACE => Vec3::new(1.0, 0.30, 0.04),
        meld_proto::rooms::CRUSHING_WALLS => Vec3::new(0.62, 0.06, 0.05),
        _ => Vec3::splat(0.5),
    }
}

/// Whether anything hangs in its air.
fn smokes(act: Act) -> bool {
    matches!(act, Act::Drip | Act::Blast)
}

/// How far the clock has run: 0 as it starts, 1 as the room strikes.
fn heat(battle: &BattleData) -> f32 {
    match battle.room {
        Some(r) if r.act.counts_down() => (1.0 - battle.room_left / battle.room_every.max(0.1)).clamp(0.0, 1.0),
        _ => 0.0,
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

impl Kit {
    fn wear(&mut self, room: &'static str, images: &mut Assets<Image>, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>) {
        if self.looks.is_empty() {
            self.quad = meshes.add(Rectangle::new(1.0, 1.0));
        }
        self.looks.entry(room).or_insert_with(|| {
            let c = color_of(room);
            let picture = images.add(puff_picture());
            let see_through = |a: f32| StandardMaterial {
                base_color: LinearRgba::new(c.x, c.y, c.z, a).into(),
                unlit: true,
                alpha_mode: AlphaMode::Blend,
                cull_mode: None,
                ..default()
            };
            let puff = |i| {
                let faint = see_through(0.30 * i as f32 / SHADES as f32);
                mats.add(StandardMaterial { base_color_texture: Some(picture.clone()), ..faint })
            };
            let puffs = (1..=SHADES).map(puff).collect();
            Look { sheet: mats.add(see_through(THICKEST)), puffs }
        });
        // A fight leaves the one it used as bright as it burned at the end.
        if let Some(mut m) = mats.get_mut(&self.looks[room].sheet) {
            m.base_color.set_alpha(THICKEST);
        }
    }

    fn lay(&self, commands: &mut Commands, room: &'static str, flat: Handle<Mesh>) {
        let sheet = self.looks[room].sheet.clone();
        commands.spawn((Rigged, Mesh3d(flat), MeshMaterial3d(sheet), Transform::default(), NotShadowCaster, NotShadowReceiver));
    }

    fn fill(&self, commands: &mut Commands, room: &'static str) {
        for seed in 0..PUFFS {
            commands.spawn((
                Rigged,
                Puff { seed: seed * 101 + 1, age: 0.0, life: 0.0, from: Vec3::ZERO, room },
                Mesh3d(self.quad.clone()),
                MeshMaterial3d(self.looks[room].puffs[0].clone()),
                Transform::from_scale(Vec3::ZERO),
                NotShadowCaster,
                NotShadowReceiver,
            ));
        }
    }

    /// `flare` runs from 1 on a strike to 0. `spot` says where a puff may rise and in which room.
    fn stir<'a>(
        &self,
        puffs: impl Iterator<Item = (Mut<'a, Puff>, Mut<'a, Transform>, Mut<'a, MeshMaterial3d<StandardMaterial>>)>,
        dt: f32,
        facing: Quat,
        flare: f32,
        spot: impl Fn(f32, f32) -> Option<(IVec2, &'static str)>,
    ) {
        for (mut p, mut tf, mut mat) in puffs {
            p.age += dt;
            if p.age >= p.life {
                let first = p.life == 0.0;
                p.seed = p.seed.wrapping_add(7919);
                let r = |n| roll(p.seed, n);
                let found = spot(r(1), r(2));
                let at = found.map(|(c, _)| Vec3::new(c.x as f32 + r(3), 0.30 + r(4) * 0.45, c.y as f32 + r(5)));
                let life = if at.is_some() { PUFF_LIFE * (0.7 + 0.6 * r(6)) } else { 0.2 };
                let age = if first { life * r(7) } else { 0.0 };
                (p.from, p.life, p.age) = (at.unwrap_or(Vec3::NEG_Y * 50.0), life, age);
                if let Some((_, room)) = found {
                    p.room = room;
                }
            }
            let whole = (p.age / p.life * TAU * 0.5).sin();
            let wander = roll(p.seed, 8) * TAU;
            tf.translation = p.from + Vec3::new((p.age * 0.35 + wander).sin() * 0.5, p.age * 0.07, 0.0);
            tf.rotation = facing;
            tf.scale = Vec3::splat((1.3 + roll(p.seed, 9) * 1.4) * (0.6 + 0.4 * whole) * (1.0 + 0.35 * flare));
            let step = ((whole + 0.5 * flare).min(1.0) * SHADES as f32).ceil().max(1.0) as usize - 1;
            let want = &self.looks[p.room].puffs[step];
            if mat.0 != *want {
                mat.0 = want.clone();
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Lying {
    cells: HashMap<IVec2, &'static str>,
    /// The ones no wall touches, where a puff has room.
    clear: HashSet<IVec2>,
    next_look: f32,
}

/// The ground of every rigged room on a delve floor, over what of it the party has seen.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn lie(
    mut commands: Commands,
    scene: Res<DungeonSceneRes>,
    session: Res<crate::Session>,
    world: Res<Overworld>,
    fog: Res<FogOfWar>,
    time: Res<Time>,
    mut kit: ResMut<Kit>,
    mut lying: Local<Lying>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    cam: Query<&Transform, (With<Camera3d>, Without<Puff>)>,
    walls: Query<&DelveWall>,
    standing: Query<Entity, With<Rigged>>,
    mut puffs: Query<(&mut Puff, &mut Transform, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let now = time.elapsed_secs();
    if now >= lying.next_look || standing.is_empty() != lying.cells.is_empty() {
        lying.next_look = now + 0.3;
        let grounds: Vec<(Vec2, f32, &'static str)> = world
            .entities
            .values()
            .filter(|e| scene.active && scene.delve && e.kind == EntityKind::Rigged)
            .filter_map(|e| Some((Vec2::new(e.x, e.y), e.radius, meld_proto::rooms::room(e.name.as_deref()?)?.key)))
            .collect();
        let solid: HashSet<IVec2> = walls.iter().map(|w| w.cell).collect();
        let cells = whose_ground(&grounds, |c| {
            c.x >= 0 && c.y >= 0 && fog.sight(c.x as u32, c.y as u32) > 0 && !solid.contains(&c)
        });
        if cells != lying.cells || standing.is_empty() != cells.is_empty() {
            for e in &standing {
                commands.entity(e).despawn();
            }
            let rooms: HashSet<&'static str> = cells.values().copied().collect();
            for &room in &rooms {
                kit.wear(room, &mut images, &mut meshes, &mut mats);
                let depth = |at: Vec2| {
                    let own = grounds.iter().filter(|g| g.2 == room);
                    own.map(|(m, r, _)| (r - at.distance(*m)) / 2.5).fold(0.0, f32::max)
                };
                let own = cells.iter().filter(|(_, r)| **r == room).map(|(c, _)| *c);
                kit.lay(&mut commands, room, meshes.add(sheet(own, depth)));
            }
            let hazy = |r: &&&'static str| meld_proto::rooms::room(r).is_some_and(|d| smokes(d.act));
            if let Some(room) = rooms.iter().find(hazy) {
                kit.fill(&mut commands, room);
            }
            let walled = |c: &IVec2| (-1..=1).any(|y| (-1..=1).any(|x| solid.contains(&(*c + IVec2::new(x, y)))));
            lying.clear = cells.keys().filter(|c| !walled(c)).copied().collect();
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
        let room = *lying.cells.get(&lying.clear.get(&c).copied()?)?;
        let hazy = meld_proto::rooms::room(room).is_some_and(|d| smokes(d.act));
        (hazy && fog.sight(c.x as u32, c.y as u32) == 2).then_some((c, room))
    });
}

/// Which room each cell belongs to: the nearest, as the server has it.
fn whose_ground(grounds: &[(Vec2, f32, &'static str)], open: impl Fn(IVec2) -> bool) -> HashMap<IVec2, &'static str> {
    let mut near: HashMap<IVec2, (f32, &'static str)> = HashMap::new();
    for (mid, r, room) in grounds {
        let (lo, hi) = ((*mid - *r).floor().as_ivec2(), (*mid + *r).ceil().as_ivec2());
        for c in (lo.y..hi.y).flat_map(|y| (lo.x..hi.x).map(move |x| IVec2::new(x, y))) {
            let far = mid.distance(c.as_vec2() + 0.5);
            if open(c) && near.get(&c).is_none_or(|(d, _)| far < *d) {
                near.insert(c, (far, room));
            }
        }
    }
    near.into_iter().map(|(c, (_, room))| (c, room)).collect()
}

#[derive(Default)]
pub(crate) struct Beat {
    seen: u32,
    since: f32,
}

/// A room's haze and its color on the floor. It flares each time it strikes, and a room with a
/// clock burns brighter as that runs down.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn fill_arena(
    mut commands: Commands,
    mut battle: ResMut<BattleData>,
    time: Res<Time>,
    mut kit: ResMut<Kit>,
    mut beat: Local<Beat>,
    mut fx: ResMut<crate::battle_fx::BattleFx>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    arena: Query<Ref<Arena>>,
    cam: Query<&Transform, (With<Camera3d>, Without<Puff>)>,
    bodies: Query<&Transform, (With<crate::battle::BattleActor>, Without<Puff>, Without<Camera3d>)>,
    standing: Query<Entity, With<Rigged>>,
    mut puffs: Query<(&mut Puff, &mut Transform, &mut MeshMaterial3d<StandardMaterial>)>,
    run: Res<crate::TutorialRun>,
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
        kit.lay(&mut commands, room.key, flat);
        if smokes(room.act) {
            kit.fill(&mut commands, room.key);
        }
        *beat = Beat { seen: battle.room_beats, since: FLARE };
        return;
    }
    let dt = time.delta_secs();
    let was = beat.since;
    beat.since += dt;
    // A clock is redrawn every frame; the rest of the screen is not to be told of it.
    let quiet = battle.bypass_change_detection();
    quiet.room_left = (quiet.room_left - run.lesson.pass(dt)).max(0.0);
    if quiet.room_beats != beat.seen {
        beat.seen = quiet.room_beats;
        beat.since = 0.0;
        match room.act {
            Act::Blast => fx.shake = fx.shake.max(0.5),
            Act::Crush => fx.shake = fx.shake.max(0.9),
            Act::Drip | Act::Dart => {}
        }
    }
    let loud = match room.act {
        Act::Drip => 0.35,
        Act::Dart => 0.0,
        Act::Blast | Act::Crush => 1.0,
    };
    let flare = (1.0 - beat.since / FLARE).max(0.0) * loud;
    let heat = heat(quiet);
    if was < FLARE || flare > 0.0 || heat > 0.0 {
        let glow = THICKEST * (0.6 + 0.9 * heat * heat + 2.0 * flare);
        let glow = if room.act.counts_down() { glow } else { THICKEST * (1.0 + 1.2 * flare) };
        // Stepped, so that the material is not rebuilt for a change nobody could see.
        let glow = (glow * 60.0).round() / 60.0;
        let sheet = &kit.looks[room.key].sheet;
        if mats.get(sheet).is_some_and(|m| m.base_color.alpha() != glow) {
            if let Some(mut m) = mats.get_mut(sheet) {
                m.base_color.set_alpha(glow);
            }
        }
    }
    let (wide, deep) = (2 * (half - PUFF_ROOM), FRONT - BACK - PUFF_ROOM);
    kit.stir(puffs.iter_mut(), dt, cam.rotation, flare.max(heat * 0.5), |u, v| {
        let cell = IVec2::new((u * wide as f32) as i32 - wide / 2, (v * deep as f32) as i32 + BACK + PUFF_ROOM);
        let mid = cell.as_vec2() + 0.5;
        (!bodies.iter().any(|b| hides(mid, Vec2::new(b.translation.x, b.translation.z)))).then_some((cell, room.key))
    });
}

/// Whether a puff over `at` would come between the camera and somebody standing at `body`.
fn hides(at: Vec2, body: Vec2) -> bool {
    let d = at - body;
    d.x.abs() < 2.0 && (-0.8..3.2).contains(&d.y)
}

/// One of the two walls that close in: -1 the left, 1 the right.
#[derive(Component)]
pub(crate) struct Press(f32);

#[derive(Component)]
pub(crate) struct Dart {
    from: Vec3,
    to: Vec3,
    age: f32,
}

/// Where the inner face of a closing wall stands. It never reaches the outermost body until
/// time is up, and then the two meet.
fn press_at(half: f32, outermost: f32, heat: f32, since_up: Option<f32>) -> f32 {
    let near = (outermost + 1.5).min(half);
    match since_up {
        Some(t) => near * (1.0 - (t / SLAM).clamp(0.0, 1.0)) + 0.3,
        None => half + (near - half) * heat,
    }
}

/// The face of a closing wall, the top of it, and the end the camera sees, all of it outward
/// (+x) of its own origin.
fn press() -> Mesh {
    const DEEP: f32 = 40.0;
    let (b, f) = (BACK as f32, FRONT as f32);
    let v = Vec3::new;
    let quads = [
        ([v(0.0, 0.0, b), v(0.0, 0.0, f), v(0.0, TALL, f), v(0.0, TALL, b)], [0.5, 0.5, 1.0, 1.0]),
        ([v(0.0, TALL, f), v(DEEP, TALL, f), v(DEEP, TALL, b), v(0.0, TALL, b)], [0.35, 0.0, 0.0, 0.35]),
        ([v(0.0, 0.0, f), v(DEEP, 0.0, f), v(DEEP, TALL, f), v(0.0, TALL, f)], [0.3, 0.0, 0.0, 0.3]),
    ];
    let (mut pos, mut nor, mut uv, mut col, mut idx) = (vec![], vec![], vec![], vec![], vec![]);
    for (p, shade) in quads {
        let base = pos.len() as u32;
        let (wide, high) = (p[0].distance(p[1]), p[0].distance(p[3]));
        pos.extend(p.map(|v| v.to_array()));
        nor.extend([(p[1] - p[0]).cross(p[3] - p[0]).normalize().to_array(); 4]);
        uv.extend([[0.0, high], [wide, high], [wide, 0.0], [0.0, 0.0]]);
        col.extend(shade.map(|s| [s, s, s, 1.0]));
        idx.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

/// The moving parts: walls that close, and darts.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn close_in(
    mut commands: Commands,
    battle: Res<BattleData>,
    time: Res<Time>,
    stone: Res<WallKit>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut up: Local<Option<f32>>,
    mut seen: Local<u32>,
    arena: Query<&Arena>,
    bodies: Query<(&crate::battle::BattleActor, &Transform), (Without<Press>, Without<Dart>)>,
    mut walls: Query<(&Press, &mut Transform), Without<Dart>>,
    mut darts: Query<(Entity, &mut Dart, &mut Transform), Without<Press>>,
) {
    let (Some(room), Ok(arena)) = (battle.room, arena.single()) else {
        (*up, *seen) = (None, 0);
        return;
    };
    let struck = battle.room_beats != *seen;
    *seen = battle.room_beats;
    let dt = time.delta_secs();
    if room.act == Act::Crush {
        if walls.is_empty() {
            *up = None;
            let mesh = meshes.add(press());
            for side in [-1.0f32, 1.0] {
                let turn = if side < 0.0 { Quat::from_rotation_y(std::f32::consts::PI) } else { Quat::IDENTITY };
                // Turned round, the left one runs from the other end of the room.
                let z = if side < 0.0 { (BACK + FRONT) as f32 } else { 0.0 };
                commands.spawn((
                    Rigged,
                    Press(side),
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(stone.face()),
                    Transform::from_xyz(side * arena.half as f32, 0.0, z).with_rotation(turn),
                    NotShadowCaster,
                ))
                .with_children(|p| {
                    for z in BACK..FRONT {
                        let at = Transform::from_xyz(0.48, 0.0, z as f32 + 0.5);
                        p.spawn((stone.room_wall((z - BACK) as u32 * 5 + 1), at, NotShadowCaster));
                    }
                });
            }
            return;
        }
        if struck {
            *up = Some(0.0);
        }
        *up = up.map(|t| t + dt);
        let outermost = bodies.iter().map(|(_, t)| t.translation.x.abs()).fold(0.0, f32::max);
        let x = press_at(arena.half as f32, outermost, heat(&battle), *up);
        for (side, mut tf) in &mut walls {
            // Stone grinds along in steps, it does not glide.
            let to = side.0 * if up.is_some() { x } else { (x * 16.0).round() / 16.0 };
            if tf.translation.x != to {
                tf.translation.x = to;
            }
        }
    }
    if room.act == Act::Dart && struck {
        for id in &battle.room_struck {
            let Some((_, body)) = bodies.iter().find(|(a, _)| a.id == *id) else { continue };
            let to = body.translation.with_y(1.1);
            let side = if to.x < 0.0 { -1.0 } else { 1.0 };
            let from = Vec3::new(side * arena.half as f32, 1.3, to.z);
            commands.spawn((
                Rigged,
                Dart { from, to, age: 0.0 },
                Mesh3d(meshes.add(Cuboid::new(0.8, 0.07, 0.07))),
                MeshMaterial3d(mats.add(StandardMaterial {
                    base_color: Color::srgb(0.86, 0.72, 1.0),
                    unlit: true,
                    ..default()
                })),
                Transform::from_translation(from),
                NotShadowCaster,
            ));
        }
    }
    for (e, mut dart, mut tf) in &mut darts {
        dart.age += dt;
        // It stays in what it hit for a moment.
        tf.translation = dart.from.lerp(dart.to, (dart.age / DART_FLIGHT).min(1.0));
        if dart.age > DART_FLIGHT + 0.5 {
            commands.entity(e).despawn();
        }
    }
}

#[derive(Component)]
pub(crate) struct Warning;

/// The time left, on the panel of a room that has a clock.
#[derive(Component)]
pub(crate) struct Clock;

fn clock_text(left: f32) -> String {
    let s = left.max(0.0).ceil() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Says what the room does, for as long as the fight lasts, and how long is left.
pub(crate) fn warn(
    mut commands: Commands,
    battle: Res<BattleData>,
    up: Query<Entity, With<Warning>>,
    mut clock: Query<(&mut Text, &mut TextColor), With<Clock>>,
    mut posted: Query<&mut Node, With<Warning>>,
    mut said: Local<Option<&'static str>>,
) {
    let top = Val::Px(crate::turn_order::bar_bottom(&battle) + 8.0);
    for mut node in &mut posted {
        if node.top != top {
            node.top = top;
        }
    }
    let key = battle.room.map(|r| r.key);
    if *said != key || up.is_empty() != key.is_none() {
        *said = key;
        for e in &up {
            commands.entity(e).despawn();
        }
        if let Some(room) = battle.room {
            post(&mut commands, room, top);
        }
        return;
    }
    for (mut text, mut color) in &mut clock {
        let now = clock_text(battle.room_left);
        if text.0 != now {
            text.0 = now;
            let late = battle.room_left <= LAST_SECONDS;
            color.0 = if late { Color::srgb(1.0, 0.25, 0.2) } else { Color::srgb(1.0, 0.95, 0.85) };
        }
    }
}

fn post(commands: &mut Commands, room: &RoomDef, top: Val) {
    let c = color_of(room.key);
    let color = Color::linear_rgb(c.x, c.y, c.z).mix(&Color::WHITE, 0.25);
    commands
        .spawn((
            Warning,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(12.0),
                top,
                width: Val::Percent(27.0),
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
            if room.act.counts_down() {
                p.spawn((Clock, glass::text("", 40.0, Color::WHITE)));
            }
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
    fn it_thins_to_nothing_at_its_edge_and_is_thick_within() {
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
    fn the_walls_close_all_the_way_through_the_clock_and_touch_nobody_until_it_is_up() {
        let (half, out) = (10.0, 5.0);
        let at = |heat| press_at(half, out, heat, None);
        assert_eq!(at(0.0), half);
        assert!((1..=20).all(|i| at(i as f32 / 20.0) < at((i - 1) as f32 / 20.0)));
        assert!(at(1.0) > out + 1.0);
        assert!(press_at(half, out, 1.0, Some(SLAM)) < 0.5);
        assert_eq!(press_at(half, 9.5, 1.0, None), half, "nowhere to go, so it does not move outward");
    }

    #[test]
    fn ground_two_rooms_share_goes_to_the_nearer_one() {
        let grounds = [(Vec2::new(5.0, 5.0), 4.0, "near"), (Vec2::new(10.0, 5.0), 4.0, "far")];
        let cells = whose_ground(&grounds, |c| c != IVec2::new(4, 4));
        assert_eq!(cells.get(&IVec2::new(6, 5)), Some(&"near"));
        assert_eq!(cells.get(&IVec2::new(8, 5)), Some(&"far"));
        assert_eq!(cells.get(&IVec2::new(4, 4)), None, "it lay on a wall");
    }

    #[test]
    fn a_clock_reads_in_minutes_and_never_says_zero_early() {
        assert_eq!([120.0, 60.0, 9.2, 0.1, 0.0].map(clock_text), ["2:00", "1:00", "0:10", "0:01", "0:00"]);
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

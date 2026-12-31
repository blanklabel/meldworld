//! Drawing only: the server owns which cells are wall and which are in sight.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::delve_air::roll;
use crate::delve_build::Shape;
use crate::delve_floor::{flow_mat, FlowMat};
use crate::delve_fog::FogOfWar;
use crate::delve_looks::{gathering, plan, resolve, stands, still, Piece, Stand, VARIANTS};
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

/// By the look a floor is built as, or a biome, which is the first of its looks.
fn authored(name: &str) -> Option<ThemeLook> {
    let (fog, ambient, ambient_lux, sun, sun_lux, wall, flame) = match resolve(name)? {
        "overgrown_ruin" => ([0.04, 0.09, 0.06], [0.44, 0.56, 0.44], 190.0, [0.84, 0.94, 0.66], 4200.0, [0.56, 0.68, 0.50], [1.0, 0.66, 0.30]),
        "drowned_temple" => ([0.02, 0.09, 0.13], [0.36, 0.58, 0.68], 200.0, [0.62, 0.92, 1.0], 4200.0, [0.42, 0.64, 0.66], [0.40, 0.95, 1.0]),
        "swamp" => ([0.05, 0.08, 0.03], [0.54, 0.54, 0.42], 190.0, [1.0, 0.92, 0.66], 3800.0, [0.40, 0.36, 0.24], [0.78, 1.0, 0.42]),
        "buried_tomb" => ([0.12, 0.08, 0.04], [0.60, 0.48, 0.34], 190.0, [1.0, 0.86, 0.58], 4200.0, [0.86, 0.70, 0.46], [1.0, 0.74, 0.34]),
        "hollow_tree" => ([0.11, 0.06, 0.02], [0.58, 0.44, 0.28], 180.0, [1.0, 0.78, 0.42], 3800.0, [0.56, 0.40, 0.26], [1.0, 0.64, 0.20]),
        "ice_cave" => ([0.09, 0.14, 0.20], [0.52, 0.62, 0.78], 210.0, [0.78, 0.88, 1.0], 4400.0, [0.62, 0.78, 0.92], [0.55, 0.84, 1.0]),
        "lava_cave" => ([0.11, 0.03, 0.02], [0.54, 0.36, 0.32], 170.0, [1.0, 0.54, 0.36], 3200.0, [0.34, 0.30, 0.32], [1.0, 0.40, 0.14]),
        "machine_works" => ([0.05, 0.06, 0.07], [0.46, 0.50, 0.54], 180.0, [0.90, 0.92, 0.94], 3600.0, [0.46, 0.48, 0.52], [0.64, 0.92, 1.0]),
        "bone_hive" => ([0.08, 0.03, 0.10], [0.52, 0.38, 0.56], 180.0, [0.90, 0.70, 0.92], 3400.0, [0.56, 0.44, 0.54], [1.0, 0.56, 0.20]),
        "velvet_hall" => ([0.10, 0.02, 0.04], [0.60, 0.42, 0.42], 185.0, [1.0, 0.80, 0.72], 3600.0, [0.62, 0.26, 0.28], [1.0, 0.72, 0.46]),
        "still_point" => ([0.012, 0.016, 0.045], [0.42, 0.50, 0.78], 300.0, [0.68, 0.80, 1.0], 3600.0, [0.22, 0.24, 0.38], [0.74, 0.83, 1.0]),
        "gathering" => ([0.050, 0.040, 0.085], [0.58, 0.56, 0.68], 235.0, [0.86, 0.88, 0.96], 4000.0, [0.46, 0.40, 0.52], [0.78, 0.98, 0.90]),
        "rabbit_run" => ([0.075, 0.050, 0.032], [0.62, 0.52, 0.40], 215.0, [1.0, 0.92, 0.72], 4300.0, [0.62, 0.46, 0.34], [1.0, 0.76, 0.38]),
        "long_burrow" => ([0.060, 0.030, 0.055], [0.50, 0.42, 0.56], 175.0, [0.86, 0.78, 0.92], 3300.0, [0.44, 0.36, 0.44], [1.0, 0.34, 0.26]),
        "inside_it" => ([0.030, 0.006, 0.040], [0.56, 0.36, 0.50], 190.0, [0.96, 0.62, 0.84], 3100.0, [0.66, 0.56, 0.60], [1.0, 0.84, 0.44]),
        "panopticon" => ([0.10, 0.10, 0.09], [0.58, 0.58, 0.54], 200.0, [1.0, 0.97, 0.84], 4400.0, [0.88, 0.87, 0.82], [1.0, 0.94, 0.70]),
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

pub(crate) const TALL: f32 = 2.0;
pub(crate) const LOW: f32 = 0.55;
const RISE_RATE: f32 = 7.0;
/// The share of its colour a wall keeps when it is remembered but not in sight, to match
/// the floor under the fog of war.
const REMEMBERED: f32 = 0.41;

#[derive(Component)]
pub(crate) struct DelveWall {
    pub(crate) cell: IVec2,
    pub(crate) height: f32,
    want: f32,
    worn: Option<(bool, bool)>,
    torch: Option<Entity>,
    /// Which of its sides have been furnished, or never will be.
    done: [bool; 4],
    /// How far it has come down with its floor, 0 to 1.
    given: f32,
}

/// A wall of a delve floor. It is given its shape by [`raise_walls`].
pub(crate) fn wall(x: f32, y: f32) -> impl Bundle {
    (
        DelveWall {
            cell: IVec2::new(x.floor() as i32, y.floor() as i32),
            height: LOW,
            want: LOW,
            worn: None,
            torch: None,
            done: [false; 4],
            given: 0.0,
        },
        Transform::from_xyz(x, 0.0, y),
        Visibility::default(),
    )
}

/// Something to stand against a wall, ready to be spawned.
struct Ready {
    solid: Handle<Mesh>,
    flow: Option<Handle<Mesh>>,
    wheels: Vec<(Handle<Mesh>, Vec3, f32)>,
}

/// The meshes and materials every wall and torch of the current look shares.
#[derive(Resource, Default)]
pub(crate) struct WallKit {
    theme: Option<String>,
    /// The look its shapes are of.
    built: Option<&'static str>,
    tall: Vec<Handle<Mesh>>,
    low: Vec<Handle<Mesh>>,
    room: Vec<Handle<Mesh>>,
    /// By `[in sight]`: everything cut from the look's sheet.
    sheet: [Handle<StandardMaterial>; 2],
    pictures: Option<(Handle<Image>, Handle<Image>)>,
    face: Handle<StandardMaterial>,
    pillars: Vec<Ready>,
    features: Vec<Ready>,
    litter: Vec<Handle<Mesh>>,
    lamp: Handle<Mesh>,
    bulb: Option<Handle<Mesh>>,
    hot: Handle<StandardMaterial>,
    fires: Vec<(Vec3, f32)>,
    hues: Vec<(Handle<Mesh>, Color)>,
    flow: Handle<FlowMat>,
    flame: [Handle<StandardMaterial>; FLAME_FRAMES],
    flame_color: Color,
}

/// Everything a look is made with.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Workshop<'w> {
    assets: Res<'w, AssetServer>,
    pub(crate) meshes: ResMut<'w, Assets<Mesh>>,
    pub(crate) mats: ResMut<'w, Assets<StandardMaterial>>,
    flows: ResMut<'w, Assets<FlowMat>>,
}

/// How brightly the lit parts of a sheet shine.
const LIT: f32 = 1.9;
/// How much of a lamp's own color is in the light it throws. All of it, and every tile it falls
/// on is that one color.
const TINT: f32 = 0.5;

impl WallKit {
    /// Whether it had to change into `theme`.
    pub(crate) fn wear(&mut self, theme: &str, wa: &WorldAssets, mats: &mut Assets<StandardMaterial>) -> bool {
        let change = self.theme.as_deref() != Some(theme);
        if change {
            self.dress(theme, wa, mats);
        }
        change
    }

    /// Plain stone of this look's color, for what has no picture of its own.
    pub(crate) fn face(&self) -> Handle<StandardMaterial> {
        self.face.clone()
    }

    pub(crate) fn flame(&self, frame: usize) -> Handle<StandardMaterial> {
        self.flame[frame].clone()
    }

    /// The light the lamp of `phase` throws.
    pub(crate) fn lamplight(&self, phase: f32) -> Color {
        let own = self.hued(phase).map_or(self.flame_color, |h| h.1);
        Color::LinearRgba(LinearRgba::WHITE.mix(&own.to_linear(), TINT))
    }

    fn hued(&self, phase: f32) -> Option<&(Handle<Mesh>, Color)> {
        self.hues.get((phase * 97.0).round() as usize % self.hues.len().max(1))
    }

    /// How bright a lamp is at `t`: steady where nothing moves.
    pub(crate) fn flicker(&self, t: f32, phase: f32) -> f32 {
        match self.built {
            Some(l) if still(l) => 1.0,
            Some(l) if gathering(l) => 1.0 + 0.09 * (t * 0.9 + phase * TAU).sin(),
            _ => flicker(t, phase),
        }
    }

    /// Whether its lamps burn, and so throw embers.
    pub(crate) fn burns(&self) -> bool {
        !self.fires.is_empty()
    }

    /// The pictures of `look`, once this is made of them.
    pub(crate) fn sheet(&self, look: &str) -> Option<(Handle<Image>, Handle<Image>)> {
        self.pictures.clone().filter(|_| self.built == Some(look))
    }

    fn dress(&mut self, theme: &str, wa: &WorldAssets, mats: &mut Assets<StandardMaterial>) {
        let look = look_of(theme);
        self.face = mats.add(StandardMaterial {
            base_color: look.wall,
            base_color_texture: Some(wa.wall_tex.clone()),
            perceptual_roughness: 1.0,
            ..default()
        });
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

    /// Whether it had to change into what `name` is built as.
    pub(crate) fn build(&mut self, name: &str, wa: &WorldAssets, shop: &mut Workshop) -> bool {
        self.wear(name, wa, &mut shop.mats);
        let look = resolve(name).unwrap_or(meld_proto::looks::LOOKS[0].key);
        if self.built == Some(look) {
            return false;
        }
        self.built = Some(look);
        let plan = plan(look);
        let all = |shapes: &[Shape], meshes: &mut Assets<Mesh>| shapes.iter().map(|s| meshes.add(s.mesh())).collect::<Vec<_>>();
        let meshes = &mut *shop.meshes;
        self.tall = all(&plan.tall, meshes);
        self.low = all(&plan.low, meshes);
        self.room = all(&plan.room, meshes);
        self.litter = all(&plan.litter, meshes);
        let mut ready = |p: &Piece| Ready {
            solid: meshes.add(p.solid.mesh()),
            flow: (!p.flow.is_empty()).then(|| meshes.add(p.flow.mesh())),
            wheels: p.wheels.iter().map(|(s, at, turn)| (meshes.add(s.mesh()), *at, *turn)).collect(),
        };
        self.features = plan.features.iter().map(&mut ready).collect();
        self.pillars = plan.pillars.iter().map(|s| ready(&Piece { solid: s.clone(), ..default() })).collect();
        self.lamp = meshes.add(plan.lamp.mesh());
        self.bulb = (!plan.bulb.is_empty()).then(|| meshes.add(plan.bulb.mesh()));
        self.fires = plan.fires;
        self.hues = plan.hues.iter().map(|(s, c)| (meshes.add(s.mesh()), rgb(*c))).collect();
        let picture = |name: String| crate::world_render::load_tiled(&shop.assets, &name);
        let (tiles, lit) = (picture(format!("fx/delve/{look}.png")), picture(format!("fx/delve/{look}_glow.png")));
        self.sheet = [(REMEMBERED, 0.35), (1.0, LIT)].map(|(share, shine)| {
            shop.mats.add(StandardMaterial {
                base_color: Color::linear_rgb(share, share, share),
                base_color_texture: Some(tiles.clone()),
                emissive: LinearRgba::rgb(shine, shine, shine),
                emissive_texture: Some(lit.clone()),
                alpha_mode: AlphaMode::Mask(0.5),
                perceptual_roughness: 0.9,
                reflectance: 0.2,
                ..default()
            })
        });
        self.pictures = Some((tiles, lit));
        let hot = self.flame_color.to_linear() * 5.0;
        self.hot = shop.mats.add(StandardMaterial { base_color: Color::LinearRgba(hot.with_alpha(1.0)), unlit: true, ..default() });
        self.flow = shop.flows.add(flow_mat(look));
        true
    }

    /// The look it is built as, and what the solid things of that look are cut from.
    pub(crate) fn stone(&self) -> Option<(&'static str, Handle<StandardMaterial>)> {
        Some((self.built?, self.sheet[1].clone()))
    }

    /// A cell of the wall of a room a fight happens in.
    pub(crate) fn room_wall(&self, seed: u32) -> (Mesh3d, MeshMaterial3d<StandardMaterial>) {
        (Mesh3d(self.room[seed as usize % VARIANTS].clone()), MeshMaterial3d(self.sheet[1].clone()))
    }

    /// The same, low enough to see over.
    pub(crate) fn low_wall(&self, seed: u32) -> (Mesh3d, MeshMaterial3d<StandardMaterial>) {
        (Mesh3d(self.low[seed as usize % VARIANTS].clone()), MeshMaterial3d(self.sheet[1].clone()))
    }

    /// Something for the foot of a wall that stands `wall` of the cell round `mid`.
    pub(crate) fn drop(&self, seed: u32, wall: IVec2, mid: Vec3) -> (Mesh3d, MeshMaterial3d<StandardMaterial>, Transform) {
        let n = Vec3::new(wall.x as f32, 0.0, wall.y as f32);
        let along = Vec3::Y.cross(n) * (roll(seed, 21) - 0.5) * 0.4;
        let turn = Quat::from_rotation_y((-n.x).atan2(-n.z) + (roll(seed, 22) - 0.5) * 1.2);
        let tf = Transform::from_translation(mid + n * 0.24 + along).with_rotation(turn).with_scale(Vec3::splat(0.85 + 0.35 * roll(seed, 23)));
        let which = (roll(seed, 24) * self.litter.len() as f32) as usize % self.litter.len().max(1);
        (Mesh3d(self.litter[which].clone()), MeshMaterial3d(self.sheet[1].clone()), tf)
    }

    pub(crate) fn stands(&self, along: i32, seed: u32) -> Option<Stand> {
        stands(along, seed, self.pillars.len(), self.features.len())
    }

    /// Stands `what` against the side of a wall that looks toward `out`, from its middle.
    pub(crate) fn furnish(&self, p: &mut ChildSpawnerCommands, what: Stand, out: IVec2, wall: Option<Entity>) {
        let ready = match what {
            Stand::Pillar(i) => &self.pillars[i],
            Stand::Feature(i) => &self.features[i],
        };
        let n = Vec3::new(out.x as f32, 0.0, out.y as f32);
        p.spawn((
            Stood { wall, seen: true },
            Mesh3d(ready.solid.clone()),
            MeshMaterial3d(self.sheet[1].clone()),
            Transform::from_translation(n * 0.5).with_rotation(facing(out)),
            Visibility::default(),
        ))
        .with_children(|p| {
            if let Some(flow) = &ready.flow {
                p.spawn((Pouring, Mesh3d(flow.clone()), MeshMaterial3d(self.flow.clone()), Visibility::default(), NotShadowCaster));
            }
            for (wheel, at, rate) in &ready.wheels {
                p.spawn((Turning(*rate), Mesh3d(wheel.clone()), MeshMaterial3d(self.sheet[1].clone()), Transform::from_translation(*at)));
            }
        });
    }
}

/// Turned to look toward `out`.
fn facing(out: IVec2) -> Quat {
    Quat::from_rotation_y((out.x as f32).atan2(out.y as f32))
}

/// Something standing against a wall. On the map it comes down with it.
#[derive(Component)]
pub(crate) struct Stood {
    wall: Option<Entity>,
    seen: bool,
}

/// What runs down one: it is not remembered, only seen.
#[derive(Component)]
pub(crate) struct Pouring;

/// A wheel, and how fast it goes round.
#[derive(Component)]
pub(crate) struct Turning(f32);

pub(crate) fn turn_wheels(time: Res<Time>, mut wheels: Query<(&Turning, &mut Transform, &ViewVisibility)>) {
    for (w, mut tf, seen) in &mut wheels {
        if seen.get() {
            // In small steps, as an old machine goes.
            let at = (time.elapsed_secs_wrapped() * w.0 * 12.0).floor() / 12.0;
            let turn = Quat::from_rotation_z(at);
            if tf.rotation != turn {
                tf.rotation = turn;
            }
        }
    }
}

/// Keeps what stands against the walls of a delve up only while they are.
pub(crate) fn mind_pieces(
    kit: Res<WallKit>,
    fog: Res<FogOfWar>,
    walls: Query<&DelveWall>,
    mut pieces: Query<(&mut Stood, &mut Visibility, &mut MeshMaterial3d<StandardMaterial>, Option<&Children>), Without<Pouring>>,
    mut pours: Query<&mut Visibility, With<Pouring>>,
) {
    for (mut piece, mut vis, mut mat, children) in &mut pieces {
        let Some(wall) = piece.wall.and_then(|w| walls.get(w).ok()) else { continue };
        let up = wall.height > LOW + 0.45 && wall.given < 0.3;
        let want = if up { Visibility::Inherited } else { Visibility::Hidden };
        if *vis != want {
            *vis = want;
        }
        let seen = fog.sight(wall.cell.x.max(0) as u32, wall.cell.y.max(0) as u32) == 2;
        if piece.seen != seen {
            piece.seen = seen;
            mat.0 = kit.sheet[usize::from(seen)].clone();
            for &c in children.into_iter().flatten() {
                if let Ok(mut v) = pours.get_mut(c) {
                    *v = if seen { Visibility::Inherited } else { Visibility::Hidden };
                }
            }
        }
    }
}

/// The four ways a wall can face, and how far along such a wall a cell is, so that what hangs
/// on it comes at even spaces.
fn sides(cell: IVec2) -> [(IVec2, i32); 4] {
    [(IVec2::Y, cell.x), (IVec2::X, cell.y + 2), (IVec2::NEG_X, cell.y + 2), (IVec2::NEG_Y, cell.x + 2)]
}

/// Every wall of a floor in one line has the same number, and another line another.
fn line_seed(cell: IVec2, out: IVec2, floor: u32) -> u32 {
    let line = if out.x == 0 { cell.y } else { cell.x };
    crate::delve_grime::key(IVec2::new(line, out.x * 2 + out.y), floor, 90)
}

/// What stands on the side of a wall that looks toward `out`. `Err` until enough is known.
fn standing(kit: &WallKit, cell: IVec2, (out, along): (IVec2, i32), floor: u32, known: impl Fn(IVec2) -> bool, solid: impl Fn(IVec2) -> bool) -> Result<Option<Stand>, ()> {
    let (front, side) = (cell + out, out.perp());
    if !known(front) {
        return Err(());
    }
    // The camera never sees the side that looks away from it.
    if solid(front) || out == IVec2::NEG_Y {
        return Ok(None);
    }
    let Some(what) = kit.stands(along, line_seed(cell, out, floor)) else { return Ok(None) };
    if ![front + side, front - side, front + out].iter().all(|c| known(*c)) {
        return Err(());
    }
    let flat = solid(cell + side) && solid(cell - side) && !solid(front + side) && !solid(front - side);
    Ok((flat && !solid(front + out)).then_some(what))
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
    sides(cell)
        .into_iter()
        .find(|(n, along)| along.rem_euclid(EVERY) == 0 && open(cell + *n))
        .map(|(n, _)| n)
}

/// How tall a wall that is alive stands at `t`. It goes along the floor from one end to the other,
/// in steps too small to see, so that few walls move in any one frame.
fn breath(t: f32, cell: IVec2) -> f32 {
    let deep = (t * 1.1 - cell.x as f32 * 0.22).sin();
    1.0 + (deep * 14.0).round() / 14.0 * 0.05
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
    mut shop: Workshop,
    cam: Query<&Transform, (With<Camera3d>, Without<DelveWall>)>,
    mut walls: Query<(Entity, &mut DelveWall, &mut Transform)>,
    pieces: Query<Entity, With<Stood>>,
    world: Option<Res<crate::Overworld>>,
) {
    if !(scene.active && scene.delve) {
        return;
    }
    let (Some(wa), Ok(cam)) = (wa, cam.single()) else { return };
    let retheme = resolve(scene.built_as()) != kit.built && kit.build(scene.built_as(), &wa, &mut shop);
    if retheme {
        for e in &pieces {
            commands.entity(e).despawn();
        }
        for (_, mut wall, _) in &mut walls {
            wall.done = [false; 4];
        }
    }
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
        let known = |c: IVec2| inside(c) && fog.sight(c.x as u32, c.y as u32) > 0;
        let solid = |c: IVec2| inside(c) && solid[(c.y * w + c.x) as usize];
        let open = |c: IVec2| known(c) && !solid(c);
        let things = world.iter().flat_map(|w| w.entities.values());
        let taken: std::collections::HashSet<IVec2> =
            things.filter(|t| matches!(t.kind, crate::net::EntityKind::Device | crate::net::EntityKind::Chest)).map(|t| IVec2::new(t.x.floor() as i32, t.y.floor() as i32)).collect();
        for (e, mut wall, _) in &mut walls {
            let want = if hides_floor(cam.translation, wall.cell, TALL, open) { LOW } else { TALL };
            if wall.want != want {
                wall.want = want;
            }
            if wall.torch.is_none() {
                if let Some(side) = torch_side(wall.cell, open) {
                    wall.torch = Some(spawn_torch(&mut commands, &kit, &wa, e, wall.cell, side));
                }
            }
            for (i, side) in sides(wall.cell).into_iter().enumerate() {
                if wall.done[i] {
                    continue;
                }
                if let Ok(what) = standing(&kit, wall.cell, side, scene.floor, known, solid) {
                    wall.done[i] = true;
                    if let Some(what) = what.filter(|_| !taken.contains(&(wall.cell + side.0))) {
                        commands.entity(e).with_children(|p| kit.furnish(p, what, side.0, Some(e)));
                    }
                }
            }
        }
    }
    let ease = 1.0 - (-time.delta_secs() * RISE_RATE).exp();
    let breathes = kit.built == Some("inside_it");
    for (e, mut wall, mut tf) in &mut walls {
        let seen = fog.sight(wall.cell.x.max(0) as u32, wall.cell.y.max(0) as u32) == 2;
        if wall.height != wall.want {
            let left = wall.want - wall.height;
            wall.height = if left.abs() < 0.02 { wall.want } else { wall.height + left * ease };
        }
        let low = wall.height == LOW;
        // A wall that holds a torch stands to the end.
        let given = if wall.torch.is_some() { 0.0 } else { crumbled(wall.cell, unrest.fall) };
        if wall.given != given {
            if wall.given == 0.0 && seen {
                unrest.landed.push(tf.translation.with_y(0.2));
            }
            wall.given = given;
            tf.rotation = lean(wall.cell, given);
        }
        let breath = if breathes { breath(now, wall.cell) } else { 1.0 };
        let scale = if low { 1.0 } else { wall.height / TALL } * (1.0 - 0.62 * given) * breath;
        if tf.scale.y != scale {
            tf.scale.y = scale;
        }
        if retheme || wall.worn != Some((low, seen)) {
            wall.worn = Some((low, seen));
            let which = crate::delve_grime::key(wall.cell, scene.floor, 7) as usize / 7 % VARIANTS;
            let mesh = if low { &kit.low[which] } else { &kit.tall[which] };
            commands.entity(e).insert((Mesh3d(mesh.clone()), MeshMaterial3d(kit.sheet[usize::from(seen)].clone())));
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
    let at = cell.as_vec2() + Vec2::splat(0.5) + side.as_vec2() * 0.52;
    let phase = ((cell.x * 37 + cell.y * 101).rem_euclid(97)) as f32 / 97.0;
    commands
        .spawn((
            Torch { wall, cell, phase, frame: 0 },
            Transform::from_xyz(at.x, LOW, at.y),
            Visibility::default(),
        ))
        .with_children(|p| lamp_and_flames(p, kit, wa, side, phase))
        .id()
}

/// A lamp of the look on a wall that looks toward `out`. What it hangs from is not turned
/// itself, so that its flames can turn to the camera.
pub(crate) fn lamp_and_flames(p: &mut ChildSpawnerCommands, kit: &WallKit, wa: &WorldAssets, out: IVec2, phase: f32) {
    let turn = facing(out);
    if let Some((mesh, _)) = kit.hued(phase) {
        p.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(kit.sheet[1].clone()), Transform::from_rotation(turn), NotShadowCaster));
    }
    p.spawn((Mesh3d(kit.lamp.clone()), MeshMaterial3d(kit.sheet[1].clone()), Transform::from_rotation(turn), NotShadowCaster));
    if let Some(bulb) = &kit.bulb {
        p.spawn((Mesh3d(bulb.clone()), MeshMaterial3d(kit.hot.clone()), Transform::from_rotation(turn), NotShadowCaster));
    }
    for (at, size) in &kit.fires {
        p.spawn((
            Flame,
            Mesh3d(wa.sprite_quad.clone()),
            MeshMaterial3d(kit.flame[0].clone()),
            Transform::from_translation(turn * *at).with_scale(Vec3::splat(size / 2.2)),
            hd2d::Billboard,
            hd2d::NoShadowEver,
            NotShadowCaster,
        ));
    }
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
            tf.translation = at + Vec3::Y * 0.45 + toward * 0.6;
            light.color = kit.lamplight(phase);
            light.intensity = TORCH_POWER * l.level * kit.flicker(t, phase);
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
    fn every_look_has_a_light_of_its_own() {
        let mut seen: Vec<(&str, ThemeLook)> = Vec::new();
        for l in meld_proto::looks::LOOKS {
            let look = authored(l.key).unwrap_or_else(|| panic!("{} would be drawn in the default grey", l.key));
            for (other, o) in &seen {
                assert!(o.wall != look.wall && o.fog != look.fog && o.flame != look.flame, "{} looks like {other}", l.key);
            }
            seen.push((l.key, look));
        }
        assert!(meld_proto::regions::BIOMES.iter().all(|b| authored(b).is_some()));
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
        IntoSystem::into_system(mind_pieces).initialize(&mut world);
        IntoSystem::into_system(turn_wheels).initialize(&mut world);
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

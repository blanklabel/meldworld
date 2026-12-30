//! Light seen in the air itself: the rays round a torch, and shafts falling through cracks
//! overhead (DG-61). Each is one see-through quad under one shared material, so what moves is
//! its size and never its color.

use std::f32::consts::FRAC_PI_2;

use bevy::asset::RenderAssetUsages;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::delve_air::roll;
use crate::delve_fog::FogOfWar;
use crate::delve_grime::key;
use crate::delve_walls::{flicker, look_of, sun_angle, DelveWall};
use crate::hd2d;
use crate::world_render::DungeonSceneRes;
use crate::Screen;

const RAYS_WIDE: f32 = 2.8;
const SHAFT_LONG: f32 = 6.0;
/// How many shafts there are at once, the nearest to the party that it can see.
const SHAFTS: usize = 6;
/// Share of floor cells with a crack over them.
const CRACKED: f32 = 0.022;
const REACH: i32 = 11;
/// Over the fog of war, or it is painted out.
const POOL_LIFT: f32 = 0.07;
/// Rays stand in the plane of a torch, half of them behind its wall.
const PAST_THE_WALL: f32 = 300_000.0;

#[derive(Resource, Default)]
pub(crate) struct BeamKit {
    theme: Option<String>,
    quad: Handle<Mesh>,
    rays: Handle<StandardMaterial>,
    shaft: Handle<StandardMaterial>,
    pool: Handle<StandardMaterial>,
}

/// Light, and not a body: a floor does not mirror it as one.
#[derive(Component)]
pub(crate) struct Unmirrored;

#[derive(Component)]
pub(crate) struct Rays {
    phase: f32,
}

#[derive(Component, Default)]
pub(crate) struct Shaft {
    /// On the map, the cell it falls on.
    cell: Option<IVec2>,
    foot: Vec3,
    level: f32,
    wide: f32,
}

#[derive(Component)]
pub(crate) struct Pool;

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<BeamKit>()
        .add_systems(Update, (dress, hang_rays, waver).chain().before(hd2d::BillboardSet))
        .add_systems(Update, fall.after(dress).run_if(in_state(Screen::Overworld)))
        .add_systems(Update, fall_in_the_room.after(dress).run_if(in_state(Screen::Battle)))
        .add_systems(OnExit(Screen::Overworld), sweep)
        .add_systems(OnExit(Screen::Battle), sweep);
}

fn sweep(mut commands: Commands, falling: Query<Entity, Or<(With<Shaft>, With<Pool>)>>) {
    for e in &falling {
        commands.entity(e).despawn();
    }
}

pub(crate) fn picture(images: &mut Assets<Image>, w: u32, h: u32, alpha: impl Fn(f32, f32) -> f32) -> Handle<Image> {
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let a = alpha((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32).clamp(0.0, 1.0);
            data.extend([255, 255, 255, (a * 255.0).round() as u8]);
        }
    }
    let size = Extent3d { width: w, height: h, depth_or_array_layers: 1 };
    let mut image = Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    image.sampler = bevy::image::ImageSampler::linear();
    images.add(image)
}

fn ray(u: f32, v: f32) -> f32 {
    let p = Vec2::new(u, v) * 2.0 - 1.0;
    let r = p.length().min(1.0);
    let a = p.y.atan2(p.x);
    let spokes = 0.5 + 0.5 * ((a * 7.0).sin() * 0.6 + (a * 11.0 + 1.7).sin() * 0.4);
    let fall = (1.0 - r) * (1.0 - r);
    fall * (0.55 + 0.45 * spokes * r.min(0.5) * 2.0)
}

/// `v` is 0 at the top.
fn shaft(u: f32, v: f32) -> f32 {
    let side = (u * std::f32::consts::PI).sin();
    let streak = 0.72 + 0.28 * (u * 23.0).sin() * (u * 9.0 + 0.6).cos();
    let ends = (v / 0.45).min(1.0) * ((1.0 - v) / 0.10).min(1.0);
    side * side * streak * ends
}

impl BeamKit {
    fn wear(&mut self, theme: &str, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>, images: &mut Assets<Image>) {
        if self.theme.as_deref() == Some(theme) {
            return;
        }
        self.theme = Some(theme.to_string());
        self.quad = meshes.add(Rectangle::new(1.0, 1.0));
        let look = look_of(theme);
        let mut mat = |color: Color, alpha: f32, picture: Handle<Image>, depth_bias: f32| {
            mats.add(StandardMaterial {
                base_color: color.with_alpha(alpha),
                base_color_texture: Some(picture),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                fog_enabled: false,
                cull_mode: None,
                depth_bias,
                ..default()
            })
        };
        let glare = if crate::delve_looks::gathering(theme) { 0.06 } else { 0.24 };
        self.rays = mat(look.flame, glare, picture(images, 96, 96, ray), PAST_THE_WALL);
        // Starlight, barely there: over the black a shaft at full strength is a searchlight.
        let thin = if crate::delve_looks::still(theme) || crate::delve_looks::gathering(theme) { 0.35 } else { 1.0 };
        self.shaft = mat(look.sun, 0.14 * thin, picture(images, 48, 64, shaft), 0.0);
        self.pool = mat(look.sun, 0.15 * thin, picture(images, 32, 32, |u, v| {
            let r = (Vec2::new(u, v) * 2.0 - 1.0).length().min(1.0);
            (1.0 - r * r) * (1.0 - r * r)
        }), 0.0);
    }
}

/// Dressed before any torch is hung or any shaft falls.
fn dress(
    scene: Res<DungeonSceneRes>,
    mut kit: ResMut<BeamKit>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    if scene.active && scene.delve && kit.theme.as_deref() != Some(scene.built_as()) {
        kit.wear(scene.built_as(), &mut meshes, &mut mats, &mut images);
    }
}

/// Hangs rays on every flame that has none yet.
fn hang_rays(
    mut commands: Commands,
    kit: Res<BeamKit>,
    torches: Query<(Entity, &GlobalTransform, &Children), Or<(With<crate::delve_walls::Torch>, With<crate::delve_arena::ArenaTorch>)>>,
    hung: Query<(), With<Rays>>,
) {
    if kit.theme.is_none() {
        return;
    }
    for (e, at, children) in &torches {
        if children.iter().any(|c| hung.contains(c)) {
            continue;
        }
        let at = at.translation();
        commands.entity(e).with_child((
            Rays { phase: roll(at.x.to_bits() ^ at.z.to_bits().rotate_left(7), 3) },
            Mesh3d(kit.quad.clone()),
            MeshMaterial3d(kit.rays.clone()),
            Transform::from_xyz(0.0, 0.5, 0.0).with_scale(Vec3::splat(RAYS_WIDE)),
            hd2d::Billboard,
            hd2d::NoShadowEver,
            NotShadowCaster,
            NotShadowReceiver,
        ));
    }
}

/// Rays breathe with the flame they stand round, and are swapped when the theme is.
fn waver(
    time: Res<Time>,
    kit: Res<BeamKit>,
    feel: Res<crate::feel::BattleFeel>,
    mut rays: Query<(&Rays, &mut Transform, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    let t = time.elapsed_secs();
    for (r, mut tf, mut mat) in &mut rays {
        let steady = kit.theme.as_deref().is_some_and(crate::delve_looks::still);
        let (f, wide) = (if steady { 1.0 } else { flicker(t, r.phase) }, RAYS_WIDE * feel.light_beams);
        tf.scale = Vec3::new(wide * (0.4 + 0.6 * f), wide * (0.2 + 0.8 * f), 1.0);
        if mat.0 != kit.rays {
            mat.0 = kit.rays.clone();
        }
    }
}

fn cracked(cell: IVec2, floor: u32) -> bool {
    roll(key(cell, floor, 77), 0) < CRACKED
}

/// Turned about its own length until it is as wide as it can be to a camera at `eye`.
fn leaning(foot: Vec3, eye: Vec3, wide: f32) -> Transform {
    let up = sun_angle().rotation * Vec3::Z;
    let mid = foot + up * SHAFT_LONG * 0.5;
    let across = up.cross(eye - mid).normalize_or(Vec3::X);
    Transform {
        translation: mid,
        rotation: Quat::from_mat3(&Mat3::from_cols(across, up, across.cross(up))),
        scale: Vec3::new(wide, SHAFT_LONG, 1.0),
    }
}

fn spawn_shaft(commands: &mut Commands, kit: &BeamKit, shaft: Shaft) {
    let quiet = || (NotShadowCaster, NotShadowReceiver);
    let pool = lying(shaft.foot, shaft.wide * shaft.level);
    commands.spawn((shaft, Mesh3d(kit.quad.clone()), MeshMaterial3d(kit.shaft.clone()), Transform::from_scale(Vec3::ZERO), Visibility::default(), quiet()));
    commands.spawn((Pool, Mesh3d(kit.quad.clone()), MeshMaterial3d(kit.pool.clone()), pool, Visibility::default(), quiet()));
}

fn lying(foot: Vec3, wide: f32) -> Transform {
    Transform::from_translation(foot + Vec3::Y * POOL_LIFT)
        .with_rotation(Quat::from_rotation_y(0.45 * FRAC_PI_2) * Quat::from_rotation_x(-FRAC_PI_2))
        .with_scale(Vec3::new(wide * 1.5, wide * 2.1, 1.0))
}

/// Shafts on the map, each over a cracked cell in sight.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn fall(
    mut commands: Commands,
    scene: Res<DungeonSceneRes>,
    session: Res<crate::Session>,
    fog: Res<FogOfWar>,
    time: Res<Time>,
    kit: Res<BeamKit>,
    feel: Res<crate::feel::BattleFeel>,
    mut next_look: Local<f32>,
    mut wanted: Local<Vec<IVec2>>,
    cam: Query<&Transform, (With<Camera3d>, Without<Shaft>, Without<Pool>)>,
    party: Query<(&crate::WorldEntity, &Transform), (Without<Shaft>, Without<Pool>)>,
    walls: Query<&DelveWall>,
    mut shafts: Query<(Entity, &mut Shaft, &mut Transform, &mut MeshMaterial3d<StandardMaterial>), Without<Pool>>,
    mut pools: Query<(Entity, &mut Transform, &mut MeshMaterial3d<StandardMaterial>), (With<Pool>, Without<Shaft>)>,
) {
    if !(scene.active && scene.delve) {
        for e in shafts.iter().map(|s| s.0).chain(pools.iter().map(|p| p.0)) {
            commands.entity(e).despawn();
        }
        return;
    }
    let (Ok(cam), Some(me)) =
        (cam.single(), party.iter().find(|(we, _)| we.0 == session.player_id).map(|(_, tf)| tf.translation))
    else {
        return;
    };
    if shafts.is_empty() {
        for _ in 0..SHAFTS {
            spawn_shaft(&mut commands, &kit, Shaft::default());
        }
        return;
    }
    let now = time.elapsed_secs();
    if now >= *next_look || now + 1.0 < *next_look {
        *next_look = now + 0.4;
        let here = Vec2::new(me.x, me.z).floor().as_ivec2();
        let stone: std::collections::HashSet<IVec2> = walls.iter().map(|w| w.cell).collect();
        *wanted = (-REACH..=REACH)
            .flat_map(|y| (-REACH..=REACH).map(move |x| here + IVec2::new(x, y)))
            .filter(|c| c.min_element() >= 0 && cracked(*c, scene.floor) && !stone.contains(c))
            .filter(|c| fog.sight(c.x as u32, c.y as u32) == 2)
            .collect();
        wanted.sort_by_key(|c| (*c - here).length_squared());
        wanted.truncate(SHAFTS);
    }
    let mut free: Vec<IVec2> = wanted.iter().filter(|c| !shafts.iter().any(|s| s.1.cell == Some(**c))).copied().collect();
    let step = time.delta_secs() * 1.6;
    for ((_, mut s, mut tf, mut mat), (_, mut pool, mut pool_mat)) in shafts.iter_mut().zip(&mut pools) {
        if s.cell.is_none() || s.level <= 0.0 && !s.cell.is_some_and(|c| wanted.contains(&c)) {
            s.cell = free.pop();
            if let Some(c) = s.cell {
                s.wide = 0.8 + 0.6 * roll(key(c, scene.floor, 78), 0);
                s.foot = Vec3::new(c.x as f32 + 0.5, 0.0, c.y as f32 + 0.5);
            }
        }
        let Some(cell) = s.cell else {
            if tf.scale != Vec3::ZERO {
                (tf.scale, pool.scale) = (Vec3::ZERO, Vec3::ZERO);
            }
            continue;
        };
        s.level = (s.level + if wanted.contains(&cell) { step } else { -step }).clamp(0.0, 1.0);
        let wide = s.wide * s.level * feel.light_beams;
        *tf = leaning(s.foot, cam.translation, wide);
        *pool = lying(s.foot, wide);
        if mat.0 != kit.shaft {
            (mat.0, pool_mat.0) = (kit.shaft.clone(), kit.pool.clone());
        }
    }
}

/// Where shafts fall in the room a fight happens in: behind the enemy line and by the walls,
/// where nothing has to be read through them.
const IN_THE_ROOM: [Vec3; 3] = [Vec3::new(-6.2, 0.0, -6.4), Vec3::new(3.4, 0.0, -7.6), Vec3::new(8.0, 0.0, -3.0)];

fn fall_in_the_room(
    mut commands: Commands,
    kit: Res<BeamKit>,
    feel: Res<crate::feel::BattleFeel>,
    rooms: Query<&crate::delve_arena::Arena>,
    cam: Query<&Transform, (With<Camera3d>, Without<Shaft>)>,
    mut shafts: Query<(Entity, &mut Shaft, &mut Transform)>,
    pools: Query<Entity, With<Pool>>,
) {
    if rooms.is_empty() || kit.theme.is_none() {
        for e in shafts.iter().map(|s| s.0).chain(&pools) {
            commands.entity(e).despawn();
        }
        return;
    }
    let Ok(cam) = cam.single() else { return };
    if shafts.is_empty() {
        for (i, foot) in IN_THE_ROOM.into_iter().enumerate() {
            let wide = (0.9 + 0.25 * i as f32) * feel.light_beams;
            spawn_shaft(&mut commands, &kit, Shaft { cell: None, foot, level: 1.0, wide });
        }
        return;
    }
    for (_, s, mut tf) in &mut shafts {
        let want = leaning(s.foot, cam.translation, s.wide);
        if *tf != want {
            *tf = want;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    #[test]
    fn a_beam_has_no_hard_edge() {
        for i in 0..=20 {
            let k = i as f32 / 20.0;
            for (name, edge) in [("side", shaft(0.0, k)), ("other side", shaft(1.0, k)), ("top", shaft(k, 0.0)), ("foot", shaft(k, 1.0))] {
                assert!(edge.abs() < 0.01, "a shaft's {name} is cut off at {edge}");
            }
            let a = k * TAU;
            let rim = ray(0.5 + 0.5 * a.cos(), 0.5 + 0.5 * a.sin());
            assert!(rim.abs() < 0.01, "a torch's rays are cut off at {rim}");
        }
        assert!(shaft(0.5, 0.6) > 0.5 && ray(0.5, 0.5) > 0.5);
    }

    #[test]
    fn a_shaft_stands_on_its_cell_and_leans_the_way_the_light_falls() {
        let foot = Vec3::new(12.5, 0.0, 7.5);
        let tf = leaning(foot, foot + Vec3::new(0.0, 9.0, 14.0), 1.4);
        let low = tf.transform_point(Vec3::NEG_Y * 0.5);
        assert!(low.distance(foot) < 1e-3, "its foot is at {low}");
        let fell = (low - tf.transform_point(Vec3::Y * 0.5)).normalize();
        assert!(fell.dot(sun_angle().forward().as_vec3()) > 0.999);
    }

    #[test]
    fn cracks_are_few_and_always_the_same() {
        let cells = || (0..60).flat_map(|y| (0..60).map(move |x| IVec2::new(x, y)));
        let n = cells().filter(|c| cracked(*c, 3)).count();
        assert!((40..130).contains(&n), "{n} of 3600");
        assert!(cells().filter(|c| cracked(*c, 3)).eq(cells().filter(|c| cracked(*c, 3))));
    }
}

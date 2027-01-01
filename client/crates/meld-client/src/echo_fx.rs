//! Ometus's floor, drawn (DG-100): the ghost behind each party, the stones that fall and rise, the
//! twin plates and the seals they open, the bell and its bridge; and, in a fight, what its
//! creatures are waiting for.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use bevy::prelude::*;
use meld_proto::statuses::{AGAIN, LATE_TOKEN, WEARS_TOKEN};
use meld_proto::trials::owes_on;

use crate::battle::BattleActor;
use crate::delve_build::{cap, small, stuff, Shape, Tile};
use crate::delve_walls::{WallKit, Workshop};
use crate::hd2d;
use crate::overworld::hash_pick;
use crate::world_render::{load_tiled, Rank, WorldAssets};
use crate::{BattleData, OwEntity, Overworld, Screen, WorldEntity};

const BRASS: Tile = cap(2);
const DARK: Tile = cap(5);
const GOLD: Tile = cap(6);
const EMBER: Tile = small(5);
const SHADE: Tile = small(12);

const PIECES: [&str; 5] = ["twin", "seal", "stone", "bell", "span"];
/// What a ghost's name begins with, before its class.
pub(crate) const GHOST: &str = "shade_";
/// How high a stone hangs.
const HANGS: f32 = 2.5;
const SEAL_HIGH: f32 = 1.5;

/// One of [`PIECES`], in whichever of its states the server last said.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub(crate) struct Piece {
    kind: usize,
    state: u8,
    seed: u32,
}

/// Whether something of the floor's is in the way of whoever walks there.
pub(crate) fn shuts(id: &str, e: &OwEntity) -> bool {
    match e.name.as_deref() {
        Some("seal") => id.starts_with("dseal-") && e.radius < 0.5,
        Some("stone") => id.starts_with("dstone-") && e.radius > 1.5,
        Some("span") => id.starts_with("dspan-") && e.radius < 0.5,
        _ => false,
    }
}

/// Spawns `id` if it is one of the floor's own things, and says whether it was.
pub(crate) fn spawn(commands: &mut Commands, mats: &mut Assets<StandardMaterial>, wa: &WorldAssets, id: &str, e: &OwEntity, at: Vec3) -> bool {
    let Some(name) = e.name.as_deref() else { return false };
    if let Some(kind) = PIECES.iter().position(|k| *k == name) {
        let piece = Piece { kind, state: e.radius as u8, seed: hash_pick(id, 97) as u32 };
        commands.spawn((WorldEntity(id.to_string()), piece, Transform::from_translation(at), Visibility::default()));
        return true;
    }
    let Some(frames) = name.strip_prefix(GHOST).and_then(|class| gray(wa, class)) else { return false };
    let mat = mats.add(StandardMaterial {
        emissive: LinearRgba::rgb(0.16, 0.20, 0.34),
        alpha_mode: AlphaMode::Blend,
        ..hd2d::sprite_material(Color::srgba(0.80, 0.92, 1.35, 0.62), frames.idle[0].clone())
    });
    commands
        .spawn((WorldEntity(id.to_string()), Transform::from_translation(at), Visibility::default(), hd2d::CharSprite::new(frames, mat.clone(), at)))
        .with_children(|p| {
            let up = crate::stature::ArtSpan::default().centre(hd2d::SPRITE_QUAD_HEIGHT);
            p.spawn((Mesh3d(wa.sprite_quad.clone()), MeshMaterial3d(mat), Transform::from_xyz(0.0, up, 0.0), hd2d::Billboard));
        });
    true
}

/// The gray copy of a hero of `class`.
fn gray(wa: &WorldAssets, class: &str) -> Option<hd2d::CharacterFrames> {
    wa.creature_frames(&format!("grey_echo_{class}"), Rank::Alone, None)
}

/// What a creature in a fight is drawn as: an Echo is whichever hero it has copied.
pub(crate) fn kind_of(statuses: &[String], kind: String) -> String {
    match statuses.iter().find_map(|s| s.strip_prefix(WEARS_TOKEN)) {
        Some(class) => format!("{kind}_{class}"),
        None => kind,
    }
}

/// A part that moves: which of its piece's, and how far it has got toward where it is going.
#[derive(Component)]
struct Part {
    which: u8,
    k: f32,
}

#[derive(Default)]
struct Made {
    stone: Shape,
    fit: Shape,
    /// Of the floor's stone, or of the fittings.
    parts: Vec<(Shape, bool)>,
}

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

fn flat(s: &mut Shape, y: f32, half: f32, t: Tile, shade: f32) {
    s.quad([v(-half, y, half), v(half, y, half), v(half, y, -half), v(-half, y, -half)], t, [0.0, 0.0, 1.0, 1.0], [shade; 4]);
}

fn hoop(s: &mut Shape, y: f32, r: f32, thick: f32, t: Tile) {
    let round: Vec<Vec3> = (0..=16).map(|i| i as f32 / 16.0 * TAU).map(|a| v(a.sin() * r, y, a.cos() * r)).collect();
    s.tube(&round, thick, thick, 4, t);
}

/// The shares of a square its bridge breaks into.
const SHARDS: [(f32, f32, f32, f32); 5] = [(-0.24, -0.26, 0.50, 0.46), (0.26, -0.22, 0.46, 0.54), (-0.28, 0.22, 0.42, 0.52), (0.10, 0.28, 0.34, 0.42), (0.38, 0.28, 0.22, 0.42)];

fn make(kind: usize, seed: u32) -> Made {
    let (black, gold, raw) = (stuff(0), stuff(1), stuff(3));
    let r = |i: u32| crate::delve_air::roll(seed, i);
    let mut m = Made::default();
    let shape = |draw: &dyn Fn(&mut Shape)| {
        let mut s = Shape::default();
        draw(&mut s);
        s
    };
    match PIECES[kind] {
        "twin" => {
            m.stone.lathe(&[(0.0, 0.62, 0.5), (0.05, 0.60, 0.9), (0.06, 0.50, 0.7)], 12, black, 0.0, 0);
            hoop(&mut m.fit, 0.055, 0.56, 0.025, GOLD);
            m.parts.push((shape(&|s| {
                s.lathe(&[(0.0, 0.47, 0.6), (0.13, 0.45, 1.0), (0.14, 0.0, 1.15)], 12, raw, 0.0, 0);
                s.lathe(&[(0.10, 0.462, 1.0), (0.142, 0.462, 1.1), (0.143, 0.38, 1.1)], 12, gold, 0.0, 0);
            }), true));
            m.parts.push((shape(&|s| {
                hoop(s, 0.10, 0.56, 0.05, EMBER);
                hoop(s, 0.10, 0.26, 0.03, EMBER);
            }), false));
        }
        "seal" => {
            flat(&mut m.stone, 0.012, 0.5, black, 0.55);
            m.parts.push((shape(&|s| {
                let high = SEAL_HIGH * (0.86 + 0.14 * r(1));
                s.at(Transform::from_rotation(Quat::from_rotation_y(0.4 * r(2))), |s| {
                    s.lathe(&[(0.0, 0.54, 0.45), (high * 0.94, 0.50, 0.95), (high, 0.42, 1.15), (high, 0.0, 1.25)], 6, raw, 0.02, seed);
                    s.lathe(&[(high * 0.80, 0.525, 0.9), (high * 0.86, 0.522, 1.2)], 6, gold, 0.0, 0);
                });
            }), true));
        }
        "stone" => {
            m.parts.push((shape(&|s| flat(s, 0.022, 0.46, SHADE, 1.0)), false));
            m.parts.push((shape(&|s| {
                s.rock(v(0.0, 0.0, 0.0), 0.50, 0.86, raw, seed);
                s.lathe(&[(0.34, 0.515, 0.9), (0.42, 0.515, 1.2)], 9, gold, 0.03, seed);
            }), true));
        }
        "bell" => {
            m.stone.cuboid(Vec3::ZERO, v(0.96, 0.10, 0.60), black, [0.6, 0.95]);
            for x in [-0.40, 0.40] {
                m.stone.cuboid(v(x, 0.10, 0.0), v(0.13, 1.30, 0.15), raw, [0.6, 1.0]);
            }
            m.stone.cuboid(v(0.0, 1.40, 0.0), v(1.04, 0.13, 0.20), black, [0.9, 1.1]);
            m.parts.push((shape(&|s| {
                s.tube(&[v(0.0, 0.0, 0.0), v(0.0, -0.16, 0.0)], 0.03, 0.03, 5, BRASS);
                s.lathe(&[(-0.66, 0.27, 0.7), (-0.62, 0.26, 0.9), (-0.48, 0.19, 1.0), (-0.26, 0.15, 1.1), (-0.17, 0.08, 1.2), (-0.14, 0.0, 1.2)], 11, GOLD, 0.0, 0);
                s.bulb(v(0.0, -0.76, 0.0), 0.07, 0.13, BRASS);
            }), false));
        }
        _ => {
            flat(&mut m.fit, 0.012, 0.5, DARK, 0.35);
            for (i, (_, _, wide, long)) in SHARDS.into_iter().enumerate() {
                m.parts.push((shape(&|s| {
                    s.cuboid(v(0.0, -0.05, 0.0), v(wide, 0.10, long), if i % 2 == 0 { raw } else { black }, [0.6, 1.0]);
                    if i == 0 {
                        s.cuboid(v(0.0, 0.05, 0.0), v(wide, 0.012, 0.05), gold, [1.0, 1.2]);
                    }
                }), true));
            }
        }
    }
    m
}

/// Where a part wants to be, and how long it takes to get there.
fn goes(kind: usize, state: u8, which: u8) -> (f32, f32) {
    match (PIECES[kind], state) {
        ("twin", 0) => (0.0, 0.3),
        ("twin", _) => (1.0, 0.15),
        ("seal", 0) => (0.0, 0.2),
        ("seal", _) => (1.0, 1.4),
        ("stone", 2) => (1.0, 0.16),
        ("stone", 1) if which == 0 => (0.5, 1.2),
        ("stone", _) => (0.0, 1.3),
        ("bell", s) | ("span", s) => (f32::from(s > 0), 0.45),
        _ => (0.0, 0.3),
    }
}

fn pose(p: &Piece, which: u8, k: f32, t: f32) -> Transform {
    let r = |i: u32| crate::delve_air::roll(p.seed, i);
    let ease = k * k * (3.0 - 2.0 * k);
    match PIECES[p.kind] {
        "twin" if which == 0 => Transform::from_xyz(0.0, 0.05 - 0.10 * ease, 0.0),
        "twin" => Transform::from_scale(Vec3::splat(k.max(0.001))),
        "seal" => {
            let shake = if k > 0.0 && k < 1.0 { 0.02 * (t * 60.0 + p.seed as f32).sin() } else { 0.0 };
            Transform::from_xyz(shake, -(SEAL_HIGH + 0.02) * ease, 0.0)
        }
        "stone" if which == 0 => Transform::from_scale(v(0.45 + 0.75 * k, 1.0, 0.45 + 0.75 * k)),
        "stone" => {
            let shiver = if p.state == 1 { 0.045 } else { 0.0 };
            let (x, z) = ((t * 53.0 + p.seed as f32).sin() * shiver, (t * 47.0).cos() * shiver);
            let drift = 0.05 * (t * 0.8 + r(5) * TAU).sin() * (1.0 - k);
            Transform::from_xyz(x, HANGS * (1.0 - k * k) + drift, z).with_rotation(Quat::from_rotation_y(r(6) * TAU))
        }
        "bell" => Transform::from_xyz(0.0, 1.40, 0.0).with_rotation(Quat::from_rotation_z(0.55 * k * (t * 6.0).sin())),
        _ => {
            let i = u32::from(which);
            let (x, z, ..) = SHARDS[which as usize];
            let loose = 1.0 - ease;
            let bob = 0.05 * (t * 0.7 + r(i) * TAU).sin() * loose;
            let shake = if p.state == 2 { 0.03 * (t * 55.0 + i as f32).sin() } else { 0.0 };
            let turn = Quat::from_euler(EulerRot::YXZ, (r(10 + i) - 0.5) * 2.2 * loose, (r(20 + i) - 0.5) * 1.5 * loose, (r(30 + i) - 0.5) * 1.5 * loose);
            let from = v(x * (1.0 + 0.5 * loose), 0.05 + loose * (0.12 + 0.75 * r(40 + i)) + bob + shake, z * (1.0 + 0.5 * loose));
            Transform { translation: from, rotation: turn, scale: Vec3::splat(1.0 - 0.45 * loose) }
        }
    }
}

struct Ready {
    stone: Option<Handle<Mesh>>,
    fit: Option<Handle<Mesh>>,
    parts: Vec<(Handle<Mesh>, bool)>,
}

#[derive(Resource, Default)]
struct EchoKit {
    ready: HashMap<(usize, u32), Ready>,
    fittings: Handle<StandardMaterial>,
}

#[derive(Component)]
struct Dressed;

/// How many shapes a kind has, so a field of stones is a few meshes and not a hundred.
const SHAPES: u32 = 7;

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<EchoKit>()
        .add_systems(Update, (hear, dress, stir).chain().after(crate::overworld::sync_overworld_sprites).run_if(in_state(Screen::Overworld)))
        .add_systems(Update, (after_images, dials).after(crate::battle::animate_battle_actors).run_if(in_state(Screen::Battle)));
}

fn hear(world: Res<Overworld>, mut all: Query<(&WorldEntity, &mut Piece)>) {
    for (we, mut p) in &mut all {
        let Some(e) = world.entities.get(&we.0).filter(|e| e.radius as u8 != p.state) else { continue };
        p.state = e.radius as u8;
    }
}

fn dress(
    mut commands: Commands,
    assets: Res<AssetServer>,
    walls: Res<WallKit>,
    mut kit: ResMut<EchoKit>,
    mut shop: Workshop,
    all: Query<(Entity, &Piece), Without<Dressed>>,
) {
    if all.is_empty() {
        return;
    }
    let Some((_, stone)) = walls.stone() else { return };
    if kit.ready.is_empty() {
        const LIT: f32 = 2.2;
        kit.fittings = shop.mats.add(StandardMaterial {
            base_color_texture: Some(load_tiled(&assets, "fx/contraptions.png")),
            emissive: LinearRgba::rgb(LIT, LIT, LIT),
            emissive_texture: Some(load_tiled(&assets, "fx/contraptions_glow.png")),
            alpha_mode: AlphaMode::Mask(0.5),
            perceptual_roughness: 0.8,
            reflectance: 0.3,
            ..default()
        });
    }
    let fittings = kit.fittings.clone();
    for (e, p) in &all {
        let of = p.seed % SHAPES;
        let ready = kit.ready.entry((p.kind, of)).or_insert_with(|| {
            let m = make(p.kind, of);
            let mut mesh = |s: &Shape| (!s.is_empty()).then(|| shop.meshes.add(s.mesh()));
            Ready { stone: mesh(&m.stone), fit: mesh(&m.fit), parts: m.parts.iter().filter_map(|(s, cut)| Some((mesh(s)?, *cut))).collect() }
        });
        commands.entity(e).insert(Dressed).with_children(|c| {
            for (mesh, mat) in [(&ready.stone, &stone), (&ready.fit, &fittings)] {
                if let Some(mesh) = mesh {
                    c.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone())));
                }
            }
            for (which, (mesh, cut)) in ready.parts.iter().enumerate() {
                let (which, mat) = (which as u8, if *cut { &stone } else { &fittings });
                let k = goes(p.kind, p.state, which).0;
                c.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), pose(p, which, k, 0.0), Part { which, k }));
            }
        });
    }
}

fn stir(time: Res<Time>, of: Query<&Piece>, mut parts: Query<(&mut Part, &ChildOf, &mut Transform)>) {
    let (t, dt) = (time.elapsed_secs(), time.delta_secs());
    for (mut part, parent, mut tf) in &mut parts {
        let Ok(p) = of.get(parent.parent()) else { continue };
        let (to, secs) = goes(p.kind, p.state, part.which);
        if part.k == to && !part.is_added() && matches!(PIECES[p.kind], "twin" | "seal") {
            continue;
        }
        part.k = part.k.move_towards(to, dt / secs);
        *tf = pose(p, part.which, part.k, t);
    }
}

/// What a hero did last, standing beside them, where doing it again will cost them.
#[derive(Component)]
struct AfterImage(String);

fn after_images(
    mut commands: Commands,
    battle: Res<BattleData>,
    wa: Option<Res<WorldAssets>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    actors: Query<(Entity, &BattleActor)>,
    shown: Query<(Entity, &AfterImage)>,
    mut sway: Query<&mut Transform, With<AfterImage>>,
    time: Res<Time>,
) {
    let Some(wa) = wa else { return };
    let waits = |id: &str| battle.alive(id) && battle.view(id).is_some_and(|c| c.statuses.iter().any(|s| s == AGAIN) || owes_on(&c.statuses) > 0);
    for (e, a) in &shown {
        if !waits(&a.0) {
            commands.entity(e).despawn();
        }
    }
    let t = time.elapsed_secs();
    for mut tf in &mut sway {
        tf.translation.x = 0.46 + 0.05 * (t * 1.9).sin();
    }
    for (root, a) in &actors {
        if !waits(&a.id) || shown.iter().any(|(_, s)| s.0 == a.id) {
            continue;
        }
        let Some(frames) = gray(&wa, if a.class.is_empty() { "explorer" } else { &a.class }) else { continue };
        let mat = mats.add(StandardMaterial {
            emissive: LinearRgba::rgb(0.14, 0.18, 0.32),
            alpha_mode: AlphaMode::Blend,
            ..hd2d::sprite_material(Color::srgba(0.85, 0.95, 1.4, 0.5), frames.idle[4].clone())
        });
        let up = crate::stature::ArtSpan::default().centre(hd2d::SPRITE_QUAD_HEIGHT);
        commands.entity(root).with_child((
            AfterImage(a.id.clone()),
            Mesh3d(wa.sprite_quad.clone()),
            MeshMaterial3d(mat),
            Transform::from_xyz(0.46, up, -0.12),
            hd2d::Billboard,
        ));
    }
}

/// The hours left before a blow already swung lands, round the head of who it is for.
#[derive(Component)]
struct Dial(String);
#[derive(Component)]
struct Hour(u32);

const HOURS: u32 = 12;

/// `late:<left>/<of>`.
fn hours_left(statuses: &[String]) -> Option<u32> {
    let (left, of) = statuses.iter().find_map(|s| s.strip_prefix(LATE_TOKEN))?.split_once('/')?;
    let (left, of): (u32, u32) = (left.parse().ok()?, of.parse().ok()?);
    Some((left * HOURS).div_ceil(of.max(1)))
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn dials(
    mut commands: Commands,
    battle: Res<BattleData>,
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut made: Local<Option<(Handle<Mesh>, Handle<StandardMaterial>)>>,
    actors: Query<(Entity, &BattleActor)>,
    shown: Query<(Entity, &Dial)>,
    mut hours: Query<(&Hour, &ChildOf, &mut Transform)>,
) {
    let left = |id: &str| battle.view(id).filter(|_| battle.alive(id)).and_then(|c| hours_left(&c.statuses));
    for (e, d) in &shown {
        if left(&d.0).is_none() {
            commands.entity(e).despawn();
        }
    }
    let beat = 1.0 + 0.25 * (time.elapsed_secs() * 9.0).sin();
    for (h, parent, mut tf) in &mut hours {
        let Some(n) = shown.get(parent.parent()).ok().and_then(|(_, d)| left(&d.0)) else { continue };
        let size = match h.0 {
            i if i + 1 < n => 1.0,
            i if i + 1 == n => 1.35 * beat,
            _ => 0.0,
        };
        let scale = Vec3::splat(size);
        if tf.scale != scale {
            tf.scale = scale;
        }
    }
    for (root, a) in &actors {
        if left(&a.id).is_none() || shown.iter().any(|(_, d)| d.0 == a.id) {
            continue;
        }
        let (mesh, mat) = made
            .get_or_insert_with(|| {
                let lit = StandardMaterial { base_color: Color::srgb(1.0, 0.80, 0.34), emissive: LinearRgba::rgb(3.4, 2.1, 0.5), unlit: false, ..default() };
                (meshes.add(Cuboid::new(0.075, 0.17, 0.05)), mats.add(lit))
            })
            .clone();
        commands.entity(root).with_children(|p| {
            p.spawn((Dial(a.id.clone()), Transform::from_xyz(0.0, 1.55, -0.25), Visibility::default())).with_children(|p| {
                for i in 0..HOURS {
                    let turn = -(i as f32) / HOURS as f32 * TAU;
                    let at = v(turn.sin() * -0.78, turn.cos() * 0.78, 0.0);
                    let tf = Transform::from_translation(at).with_rotation(Quat::from_rotation_z(turn + PI)).with_scale(Vec3::ZERO);
                    p.spawn((Hour(i), Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), tf, bevy::light::NotShadowCaster));
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(kind: &str) -> usize {
        PIECES.iter().position(|k| *k == kind).unwrap()
    }

    fn posed(kind: &str, state: u8, which: u8) -> Transform {
        let p = Piece { kind: at(kind), state, seed: 3 };
        pose(&p, which, goes(p.kind, state, which).0, 0.0)
    }

    #[test]
    fn a_stone_hangs_over_a_hero_and_lies_where_it_fell() {
        assert!(posed("stone", 0, 1).translation.y > 2.0);
        assert!(posed("stone", 2, 1).translation.y < 0.1);
        let shadow = |state| posed("stone", state, 0).scale.x;
        assert!(shadow(0) < shadow(1) && shadow(1) < shadow(2), "nothing shows where it will fall");
    }

    #[test]
    fn a_seal_goes_into_the_floor_and_a_bridge_comes_together() {
        assert!(posed("seal", 0, 0).translation.y.abs() < 0.01 && posed("seal", 1, 0).translation.y < -SEAL_HIGH);
        for i in 0..SHARDS.len() as u8 {
            assert!(posed("span", 1, i).translation.y < 0.08);
            assert!(posed("span", 0, i).translation.y > 0.1);
        }
    }

    #[test]
    fn every_piece_has_a_shape_and_something_that_moves() {
        for (kind, name) in PIECES.iter().enumerate() {
            assert!((0..SHAPES).all(|seed| make(kind, seed).parts.iter().all(|(s, _)| !s.is_empty())));
            assert!(!make(kind, 0).parts.is_empty(), "{name}");
        }
    }

    #[test]
    fn the_hours_run_out_as_the_blow_nears() {
        let of = |s: &str| hours_left(&[s.to_string()]);
        assert_eq!((of("late:12/12"), of("late:1/12"), of("late:0/12"), of("lately")), (Some(12), Some(1), Some(0), None));
    }

    #[test]
    fn there_is_a_gray_copy_of_every_class() {
        for class in meld_proto::skills::all_classes() {
            let key = format!("grey_echo_{class}");
            assert!(crate::world_render::CREATURE_CHARS.iter().any(|(k, _)| *k == key), "no {key}: run make_echoes.py");
        }
    }
}

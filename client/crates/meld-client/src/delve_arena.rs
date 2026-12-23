//! The room a fight in a delve happens in. The battle has its own ground round the origin, so
//! this is no room of the floor plan: it is built from the same stone, fire and dirt.

use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::delve_air::{self, roll, Mote};
use crate::delve_grime::{key, on_floor, on_wall, GrimeKit, Stuff};
use crate::delve_walls::{flicker, Flame, WallKit, FLAME_FPS, FLAME_FRAMES, TORCH_LIGHTS, TORCH_POWER, TORCH_RANGE};
use crate::world_render::{DungeonSceneRes, WorldAssets};
use crate::BattleData;

pub(crate) const TALL: f32 = 2.6;
/// The wall behind the camera, low enough to see over when it pulls back.
const LOW: f32 = 0.55;
pub(crate) const BACK: i32 = -9;
pub(crate) const FRONT: i32 = 8;
pub(crate) const HALF: i32 = 10;
/// Past anything the camera sees with every party joined and the zoom right out.
const ROCK: f32 = 260.0;
const HANGS_AT: f32 = 1.25;
/// Under the command wheel and the rings.
const GRIME_LIFT: f32 = 0.012;

#[derive(Component)]
pub(crate) struct Arena {
    theme: String,
    pub(crate) fight: u32,
    pub(crate) half: i32,
}

#[derive(Component)]
pub(crate) struct ArenaTorch {
    phase: f32,
    frame: usize,
}

/// How far from the middle the side walls stand, for the longest rank on the field.
fn half_width(longest: usize) -> i32 {
    // The widest spacing a rank uses, half a gap of inset, and room for the body itself.
    HALF.max(((longest.max(1) - 1) as f32 * 1.5 + 1.5 + 1.6).ceil() as i32)
}

/// Where the torches hang and which way they face, those that throw light first.
fn torches(half: i32) -> Vec<(Vec3, IVec2)> {
    let (back, side) = (BACK as f32 + 0.07, half as f32 - 0.07);
    let mut at = Vec::new();
    for x in [0.66, 0.22] {
        for s in [-1.0, 1.0] {
            at.push((Vec3::new((s * x * half as f32).floor() + 0.5, HANGS_AT, back), IVec2::Y));
        }
    }
    for z in [-0.5, -5.5, 4.5] {
        for s in [-1, 1] {
            at.push((Vec3::new(s as f32 * side, HANGS_AT, z), IVec2::new(-s, 0)));
        }
    }
    at
}

/// The walls' inner faces, the tops of them, and unlit rock from there on out.
fn room(half: i32) -> Mesh {
    let (mut pos, mut nor, mut uv, mut col, mut idx) = (vec![], vec![], vec![], vec![], vec![]);
    let mut quad = |p: [Vec3; 4], shade: [f32; 4]| {
        let base = pos.len() as u32;
        let (wide, high) = (p[0].distance(p[1]), p[0].distance(p[3]));
        pos.extend(p.map(|v| v.to_array()));
        nor.extend([(p[1] - p[0]).cross(p[3] - p[0]).normalize().to_array(); 4]);
        uv.extend([[0.0, high], [wide, high], [wide, 0.0], [0.0, 0.0]]);
        col.extend(shade.map(|s| [s, s, s, 1.0]));
        idx.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
    };
    let (h, b, f) = (half as f32, BACK as f32, FRONT as f32);
    let v = Vec3::new;
    let face = [0.45, 0.45, 1.0, 1.0];
    quad([v(-h, 0.0, b), v(h, 0.0, b), v(h, TALL, b), v(-h, TALL, b)], face);
    quad([v(-h, 0.0, f), v(-h, 0.0, b), v(-h, TALL, b), v(-h, TALL, f)], face);
    quad([v(h, 0.0, b), v(h, 0.0, f), v(h, TALL, f), v(h, TALL, b)], face);
    quad([v(h, 0.0, f), v(-h, 0.0, f), v(-h, LOW, f), v(h, LOW, f)], face);
    let mut top = |x0: f32, x1: f32, z0: f32, z1: f32, y: f32, shade: f32| {
        quad([v(x0, y, z1), v(x1, y, z1), v(x1, y, z0), v(x0, y, z0)], [shade; 4]);
    };
    let (o, r) = (h + 1.0, ROCK);
    for (x0, x1, z0, z1, y, shade) in [
        (-o, o, b - 1.0, b, TALL, 0.30),
        (-o, -h, b, f + 1.0, TALL, 0.30),
        (h, o, b, f + 1.0, TALL, 0.30),
        (-h, h, f, f + 1.0, LOW, 0.75),
        (-r, r, -r, b - 1.0, TALL, 0.0),
        (-r, -o, b - 1.0, f + 1.0, TALL, 0.0),
        (o, r, b - 1.0, f + 1.0, TALL, 0.0),
        (-r, r, f + 1.0, r, LOW, 0.0),
    ] {
        top(x0, x1, z0, z1, y, shade);
    }
    // The ends of the side walls, where the low rock in front of them begins.
    let e = f + 1.0;
    for (x0, x1, shade) in [(-r, -o, 0.0), (-o, -h, 0.45), (h, o, 0.45), (o, r, 0.0)] {
        quad([v(x0, LOW, e), v(x1, LOW, e), v(x1, TALL, e), v(x0, TALL, e)], [shade; 4]);
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

fn number(fight: &str) -> u32 {
    fight.bytes().fold(2_166_136_261, |h, b| (h ^ u32::from(b)).wrapping_mul(16_777_619))
}

/// Every floor cell that has a wall beside it, with which way that wall is.
fn along_the_walls(half: i32) -> impl Iterator<Item = (IVec2, IVec2)> {
    let back = (-half..half).map(|x| (IVec2::new(x, BACK), IVec2::NEG_Y));
    let sides = (BACK..FRONT)
        .flat_map(move |z| [(IVec2::new(-half, z), IVec2::NEG_X), (IVec2::new(half - 1, z), IVec2::X)]);
    back.chain(sides)
}

/// Bones lie by the walls: under a body's rings they would only be clutter.
fn out_of_the_way(cell: IVec2, half: i32) -> bool {
    cell.x < -half + 2 || cell.x >= half - 2 || cell.y < BACK + 1
}

fn litter(p: &mut ChildSpawnerCommands, kit: &GrimeKit, half: i32, fight: u32) {
    let mid = |c: IVec2, y: f32| Vec3::new(c.x as f32 + 0.5, y, c.y as f32 + 0.5);
    for cell in (BACK..FRONT).flat_map(|z| (-half..half).map(move |x| IVec2::new(x, z))) {
        if let Some(stuff) = on_floor(cell, fight).filter(|s| *s != Stuff::Bones || out_of_the_way(cell, half)) {
            p.spawn(kit.lay(stuff, key(cell, fight, 2), mid(cell, GRIME_LIFT)));
        }
    }
    let fires = torches(half);
    for (cell, wall) in along_the_walls(half) {
        let seed = key(cell, fight, 50 + (wall.x + 1) as u32 * 3 + (wall.y + 1) as u32);
        // What hangs on a wall is placed from the middle of the wall's own cell.
        let stone = Transform::from_translation(mid(cell + wall, 0.0));
        let corner = (cell.y == BACK && (cell.x == -half || cell.x == half - 1))
            .then(|| if wall.y != 0 { IVec2::new(cell.x.signum() | 1, 0) } else { IVec2::NEG_Y });
        if let Some(along) = corner {
            let which = key(IVec2::new(cell.x.signum(), 0), fight, 3);
            if roll(which, 0) < 0.8 {
                p.spawn((stone, Visibility::default())).with_child(kit.web(seed, -wall, along, TALL));
            }
            continue;
        }
        let c = mid(cell, 0.0);
        let burning = fires.iter().any(|(at, out)| *out == -wall && Vec2::new(at.x - c.x, at.z - c.z).length() < 0.9);
        if burning {
            continue;
        }
        if let Some(stuff) = on_wall(cell, wall, fight) {
            p.spawn((stone, Visibility::default())).with_child(kit.cling(stuff, seed, -wall, TALL));
        }
        if roll(seed, 6) < 0.10 {
            p.spawn(kit.heap(wall, c));
        }
    }
}

/// Builds the room, and builds it again if the fight, its theme or its size changes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn raise(
    mut commands: Commands,
    scene: Res<DungeonSceneRes>,
    battle: Res<BattleData>,
    wa: Option<Res<WorldAssets>>,
    mut walls: ResMut<WallKit>,
    mut grime: ResMut<GrimeKit>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    standing: Query<(Entity, &Arena)>,
    motes: Query<Entity, With<Mote>>,
) {
    let wanted = wa.filter(|_| scene.active && scene.delve);
    let now = standing.iter().next();
    let fight = number(&battle.battle_id);
    let ranks = |back: bool| {
        battle.combatants.iter().filter(|c| !c.is_player && back == c.statuses.iter().any(|s| s == "row:back")).count()
    };
    let half = half_width(ranks(false).max(ranks(true)));
    // It never shrinks as the dead leave it.
    let fits = |a: &Arena| a.theme == scene.theme && a.fight == fight && a.half >= half;
    if now.map(|(_, a)| fits(a)) == wanted.as_ref().map(|_| true) {
        return;
    }
    let retheme = now.is_none_or(|(_, a)| a.theme != scene.theme);
    for (e, _) in &standing {
        commands.entity(e).despawn();
    }
    if retheme || wanted.is_none() {
        for e in &motes {
            commands.entity(e).despawn();
        }
    }
    let Some(wa) = wanted else { return };
    walls.wear(&scene.theme, &wa, &mut meshes, &mut mats);
    grime.wear(&scene.theme, &wa, &mut meshes, &mut mats);
    if retheme {
        delve_air::fill(&mut commands, &scene.theme, &mut meshes, &mut mats);
    }
    commands
        .spawn((
            Arena { theme: scene.theme.clone(), fight, half },
            Mesh3d(meshes.add(room(half))),
            MeshMaterial3d(walls.face()),
            Transform::default(),
            Visibility::default(),
            NotShadowCaster,
        ))
        .with_children(|p| {
            for (i, (at, out)) in torches(half).into_iter().enumerate() {
                let phase = roll(fight, i as u32);
                let mut torch = p.spawn((
                    ArenaTorch { phase, frame: 0 },
                    Transform::from_translation(at),
                    Visibility::default(),
                ));
                torch.with_children(|p| crate::delve_walls::bracket_and_flame(p, &walls, &wa));
                if i < TORCH_LIGHTS {
                    torch.with_child((
                        PointLight {
                            color: walls.flame_color(),
                            intensity: TORCH_POWER,
                            range: TORCH_RANGE,
                            shadow_maps_enabled: false,
                            ..default()
                        },
                        // Off the wall a little, or it lights nothing but the stone it hangs on.
                        Transform::from_xyz(out.x as f32 * 0.5, 0.55, out.y as f32 * 0.5),
                    ));
                }
            }
            litter(p, &grime, half, fight);
        });
}

#[allow(clippy::type_complexity)]
pub(crate) fn live(
    time: Res<Time>,
    kit: Res<WallKit>,
    arena: Query<&Arena>,
    cam: Query<&Transform, (With<Camera3d>, Without<Mote>)>,
    mut torches: Query<(&mut ArenaTorch, &Transform, &Children), Without<Mote>>,
    mut flames: Query<&mut MeshMaterial3d<StandardMaterial>, With<Flame>>,
    mut lights: Query<&mut PointLight>,
    mut motes: Query<(&mut Mote, &mut Transform)>,
) {
    let (Ok(arena), Ok(cam)) = (arena.single(), cam.single()) else { return };
    let t = time.elapsed_secs();
    let mut fires = Vec::new();
    for (mut torch, tf, children) in &mut torches {
        let frame = ((t * FLAME_FPS + torch.phase * 40.0) as usize) % FLAME_FRAMES;
        let turn = torch.frame != frame;
        if turn {
            torch.frame = frame;
        }
        for &c in children {
            if let Ok(mut light) = lights.get_mut(c) {
                light.intensity = TORCH_POWER * flicker(t, torch.phase);
                fires.push(tf.translation);
            } else if let (true, Ok(mut m)) = (turn, flames.get_mut(c)) {
                m.0 = kit.flame(frame);
            }
        }
    }
    let half = arena.half;
    let deep = FRONT - BACK;
    let inside = |at: Vec2| at.x.abs() < half as f32 && at.y > BACK as f32 && at.y < FRONT as f32;
    delve_air::blow(
        motes.iter_mut(),
        &arena.theme,
        time.delta_secs(),
        cam.rotation,
        |u, v| Some(IVec2::new((u * (2 * half) as f32) as i32 - half, (v * deep as f32) as i32 + BACK)),
        inside,
        &fires,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_room_holds_the_longest_rank_there_is() {
        for n in 0..16 {
            let half = half_width(n) as f32;
            let last = (n.max(1) as f32 - 1.0) * 0.5 * 3.0 + 1.5;
            assert!(half >= last + 1.25, "{n} abreast reach {last}, and the wall is at {half}");
            assert!(half_width(n + 1) >= half_width(n));
        }
    }

    #[test]
    fn every_face_looks_at_the_camera_side_it_should() {
        let mesh = room(HALF);
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!("no positions")
        };
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(nor)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL) else {
            panic!("no normals")
        };
        let middle = Vec3::new(0.0, 1.0, 0.0);
        for (p, n) in pos.chunks(4).zip(nor.chunks(4)) {
            let c = p.iter().map(|v| Vec3::from(*v)).sum::<Vec3>() / 4.0;
            let n = Vec3::from(n[0]);
            let end = c.z == FRONT as f32 + 1.0;
            assert!(if n.y != 0.0 { n.y > 0.99 } else if end { n.z > 0.99 } else { n.dot(middle - c) > 0.0 }, "{c} faces {n}");
        }
    }

    #[test]
    fn torches_hang_on_a_wall_and_face_the_fight() {
        for half in [HALF, 14, 20] {
            let all = torches(half);
            assert!(all.len() >= TORCH_LIGHTS);
            for (at, out) in all {
                let on = if out.y != 0 { (at.z - BACK as f32).abs() } else { (at.x.abs() - half as f32).abs() };
                assert!(on < 0.1 && at.y < TALL, "{at}");
                assert!(out.y > 0 || out.x as f32 * at.x < 0.0, "{at} faces {out}");
            }
        }
    }

    #[test]
    fn bones_stay_out_from_under_the_party_and_the_creatures() {
        for x in -7..7 {
            for z in [-6, -5, -4, 2, 3] {
                assert!(!out_of_the_way(IVec2::new(x, z), HALF));
            }
        }
        assert!(out_of_the_way(IVec2::new(0, BACK), HALF));
    }
}

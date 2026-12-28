//! The room a fight in a delve happens in. The battle has its own ground round the origin, so
//! this is no room of the floor plan: it is built from the same stone, fire and dirt.

use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::delve_air::{self, roll, Mote};
use crate::delve_grime::{key, on_floor, on_wall, GrimeKit, Stuff, DROPPED};
use crate::delve_looks::Stand;
use crate::delve_walls::{Flame, WallKit, Workshop, FLAME_FPS, FLAME_FRAMES, TORCH_LIGHTS, TORCH_POWER, TORCH_RANGE};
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
    let (back, side) = (BACK as f32 + 0.02, half as f32 - 0.02);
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

/// Unlit rock from the walls on out.
fn rock(half: i32) -> Mesh {
    let (mut pos, mut nor, mut idx) = (vec![], vec![], vec![]);
    let mut quad = |p: [Vec3; 4]| {
        let base = pos.len() as u32;
        pos.extend(p.map(|v| v.to_array()));
        nor.extend([(p[1] - p[0]).cross(p[3] - p[0]).normalize().to_array(); 4]);
        idx.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
    };
    let (b, e, o, r) = (BACK as f32 - 1.0, FRONT as f32 + 1.0, half as f32 + 1.0, ROCK);
    let v = Vec3::new;
    for (x0, x1, z0, z1, y) in [(-r, r, -r, b, TALL), (-r, -o, b, e, TALL), (o, r, b, e, TALL), (-r, r, e, r, LOW)] {
        quad([v(x0, y, z1), v(x1, y, z1), v(x1, y, z0), v(x0, y, z0)]);
    }
    // Where the low rock in front begins.
    for (x0, x1) in [(-r, -o), (o, r)] {
        quad([v(x0, LOW, e), v(x1, LOW, e), v(x1, TALL, e), v(x0, TALL, e)]);
    }
    let n = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0, 0.0, 0.0, 1.0]; n])
        .with_inserted_indices(Indices::U32(idx))
}

/// The cells its walls are made of, and whether each is one the camera looks over.
fn wall_cells(half: i32) -> impl Iterator<Item = (IVec2, bool)> {
    let ends = (-half - 1..=half).flat_map(|x| [(IVec2::new(x, BACK - 1), false), (IVec2::new(x, FRONT), true)]);
    let sides = (BACK..FRONT).flat_map(move |z| [(IVec2::new(-half - 1, z), false), (IVec2::new(half, z), false)]);
    ends.chain(sides)
}

/// What stands along its walls: pillars either side of each lamp, and features between them.
fn along_them(kit: &WallKit, half: i32, fight: u32) -> Vec<(IVec2, IVec2, Stand)> {
    let fires = torches(half);
    let mut last: Option<IVec2> = None;
    let mut out = Vec::new();
    for (cell, wall) in along_the_walls(half) {
        let corner = cell.y == BACK && (cell.x == -half || cell.x == half - 1);
        let by = |v: Vec3| if wall.x == 0 { (v.x.floor() as i32 - cell.x).abs() } else { (v.z.floor() as i32 - cell.y).abs() };
        let far = fires.iter().filter(|(_, o)| *o == -wall).map(|(at, _)| by(*at)).min().unwrap_or(9);
        if corner || far == 0 || cell.y >= FRONT - 2 {
            continue;
        }
        let seed = key(cell, fight, 91);
        let near = last.is_some_and(|l| (l - cell).abs().max_element() <= 1);
        // The places in a wall's rhythm that are a pillar and a feature.
        let what = if far == 1 { kit.stands(5 * (seed % 9) as i32 + 1, seed) } else if near { None } else {
            let bay = 5 * (cell.x + cell.y * 3).rem_euclid(40);
            kit.stands(bay + 2, fight).or_else(|| kit.stands(bay + 3, fight))
        };
        if let Some(what) = what {
            if far != 1 {
                last = Some(cell);
            }
            out.push((cell + wall, -wall, what));
        }
    }
    out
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

fn litter(p: &mut ChildSpawnerCommands, kit: &GrimeKit, stones: &WallKit, half: i32, fight: u32) {
    let mid = |c: IVec2, y: f32| Vec3::new(c.x as f32 + 0.5, y, c.y as f32 + 0.5);
    for cell in (BACK..FRONT).flat_map(|z| (-half..half).map(move |x| IVec2::new(x, z))) {
        if let Some(stuff) = on_floor(cell, fight).filter(|s| kit.gathers(*s) && (*s != Stuff::Bones || out_of_the_way(cell, half))) {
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
            if kit.gathers(Stuff::Web) && roll(which, 0) < 0.8 {
                p.spawn((stone, Visibility::default())).with_child(kit.web(seed, -wall, along, TALL));
            }
            continue;
        }
        let c = mid(cell, 0.0);
        let burning = fires.iter().any(|(at, out)| *out == -wall && Vec2::new(at.x - c.x, at.z - c.z).length() < 0.9);
        if burning {
            continue;
        }
        if let Some(stuff) = on_wall(cell, wall, fight).filter(|s| kit.gathers(*s)) {
            p.spawn((stone, Visibility::default())).with_child(kit.cling(stuff, seed, -wall, TALL));
        }
        if roll(seed, 6) < DROPPED {
            p.spawn(stones.drop(seed, wall, c));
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
    mut shop: Workshop,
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
    let fits = |a: &Arena| a.theme == scene.built_as() && a.fight == fight && a.half >= half;
    if now.map(|(_, a)| fits(a)) == wanted.as_ref().map(|_| true) {
        return;
    }
    let retheme = now.is_none_or(|(_, a)| a.theme != scene.built_as());
    for (e, _) in &standing {
        commands.entity(e).despawn();
    }
    if retheme || wanted.is_none() {
        for e in &motes {
            commands.entity(e).despawn();
        }
    }
    let Some(wa) = wanted else { return };
    walls.build(scene.built_as(), &wa, &mut shop);
    grime.wear(scene.built_as(), &wa, &mut shop.meshes, &mut shop.mats);
    if retheme {
        delve_air::fill(&mut commands, scene.built_as(), &mut shop.meshes, &mut shop.mats);
    }
    commands
        .spawn((
            Arena { theme: scene.built_as().to_string(), fight, half },
            Mesh3d(shop.meshes.add(rock(half))),
            MeshMaterial3d(walls.face()),
            Transform::default(),
            Visibility::default(),
            NotShadowCaster,
        ))
        .with_children(|p| {
            for (cell, low) in wall_cells(half) {
                let seed = key(cell, fight, 7) / 7;
                let at = Transform::from_xyz(cell.x as f32 + 0.5, 0.0, cell.y as f32 + 0.5);
                p.spawn((if low { walls.low_wall(seed) } else { walls.room_wall(seed) }, at));
            }
            for (cell, out, what) in along_them(&walls, half, fight) {
                let at = Transform::from_xyz(cell.x as f32 + 0.5, 0.0, cell.y as f32 + 0.5);
                p.spawn((at, Visibility::default())).with_children(|p| walls.furnish(p, what, out, None));
            }
            for (i, (at, out)) in torches(half).into_iter().enumerate() {
                let phase = roll(fight, i as u32);
                let mut torch = p.spawn((
                    ArenaTorch { phase, frame: 0 },
                    Transform::from_translation(at),
                    Visibility::default(),
                ));
                torch.with_children(|p| crate::delve_walls::lamp_and_flames(p, &walls, &wa, out, phase));
                if i < TORCH_LIGHTS {
                    torch.with_child((
                        PointLight {
                            color: walls.lamplight(phase),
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
            litter(p, &grime, &walls, half, fight);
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
                light.intensity = TORCH_POWER * kit.flicker(t, torch.phase);
                fires.extend(kit.burns().then_some(tf.translation));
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
    fn its_walls_close_round_the_floor() {
        let cells: std::collections::HashSet<IVec2> = wall_cells(HALF).map(|c| c.0).collect();
        for (cell, wall) in along_the_walls(HALF) {
            assert!(!cells.contains(&cell) && cells.contains(&(cell + wall)), "{cell}");
        }
        assert_eq!(cells.len() as i32, 2 * (2 * HALF + 2) + 2 * (FRONT - BACK), "none twice");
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

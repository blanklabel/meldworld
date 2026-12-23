//! Decoration only. Where each piece goes comes from its cell, so a room looks the same every
//! time the party walks back in.

use std::collections::{HashMap, HashSet};

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

use crate::delve_air::roll;
use crate::delve_fog::FogOfWar;
use crate::delve_walls::{look_of, torch_side, DelveWall, TALL};
use crate::world_render::{DungeonSceneRes, WorldAssets};

pub(crate) const VARIANTS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stuff {
    Web,
    Crack,
    Stain,
    Bones,
    /// Climbing from the foot of a wall: moss, frost, sand, soot.
    Creep,
    /// Something running through the stone.
    Vein,
    Chain,
}

/// In the order of [`Stuff`], as `make_delve_grime.py` names them.
pub(crate) const PICTURES: [&str; 7] = ["web", "crack", "stain", "bones", "creep", "vein", "chain"];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Dirt {
    growth: Stuff,
    color: [f32; 3],
    /// How brightly the growth shines of itself.
    glow: f32,
    stain: [f32; 3],
}

/// `None` for a name that is not a biome.
fn authored(theme: &str) -> Option<Dirt> {
    use Stuff::{Creep, Vein};
    let (growth, color, glow, stain) = match theme {
        "field" | "forest" => (Creep, [0.34, 0.60, 0.20], 0.0, [0.16, 0.22, 0.10]),
        "desert" => (Creep, [0.90, 0.72, 0.42], 0.0, [0.30, 0.21, 0.11]),
        "ashfall" => (Vein, [1.0, 0.30, 0.06], 4.0, [0.10, 0.08, 0.08]),
        "tundra" => (Creep, [0.88, 0.96, 1.0], 0.0, [0.30, 0.42, 0.54]),
        "mire" => (Creep, [0.38, 0.52, 0.16], 0.0, [0.12, 0.18, 0.08]),
        "amber_wood" => (Vein, [1.0, 0.60, 0.12], 1.6, [0.40, 0.22, 0.06]),
        "seized_engine" => (Vein, [0.24, 0.80, 1.0], 3.0, [0.08, 0.08, 0.09]),
        "nestiphian_cradle" => (Vein, [0.95, 0.24, 0.72], 1.8, [0.36, 0.10, 0.30]),
        "hearth_plains" => (Creep, [0.12, 0.09, 0.09], 0.0, [0.26, 0.10, 0.07]),
        "seraphic_oubliette" => (Vein, [1.0, 0.86, 0.42], 2.2, [0.24, 0.20, 0.12]),
        _ => return None,
    };
    Some(Dirt { growth, color, glow, stain })
}

pub(crate) fn key(cell: IVec2, floor: u32, pick: u32) -> u32 {
    (cell.x as u32).wrapping_mul(73_856_093)
        ^ (cell.y as u32).wrapping_mul(19_349_663)
        ^ floor.wrapping_mul(83_492_791)
        ^ pick.wrapping_mul(2_654_435_761)
}

fn variant(seed: u32) -> usize {
    (roll(seed, 9) * VARIANTS as f32) as usize % VARIANTS
}

/// What lies on a floor cell.
pub(crate) fn on_floor(cell: IVec2, floor: u32) -> Option<Stuff> {
    match roll(key(cell, floor, 1), 0) {
        r if r < 0.02 => Some(Stuff::Bones),
        r if r < 0.105 => Some(Stuff::Crack),
        r if r < 0.155 => Some(Stuff::Stain),
        _ => None,
    }
}

/// Which way along the wall behind `cell` its webbed corner lies, if it has one. The two
/// walls of a corner are asked the same question, so a web always spans both.
fn webbed(cell: IVec2, wall: IVec2, floor: u32, solid: impl Fn(IVec2) -> bool) -> Option<IVec2> {
    [wall.perp(), -wall.perp()].into_iter().find(|&along| {
        let corner = wall + along;
        let pick = 10 + (corner.x + 1) as u32 * 3 + (corner.y + 1) as u32;
        solid(cell + along) && solid(cell + wall - along) && roll(key(cell, floor, pick), 0) < 0.6
    })
}

/// What is on the wall that stands `wall` of a floor cell.
pub(crate) fn on_wall(cell: IVec2, wall: IVec2, floor: u32) -> Option<Stuff> {
    let pick = 30 + (wall.x + 1) as u32 * 3 + (wall.y + 1) as u32;
    match roll(key(cell, floor, pick), 0) {
        r if r < 0.30 => Some(Stuff::Creep),
        r if r < 0.36 => Some(Stuff::Chain),
        _ => None,
    }
}

/// Seen only while its cell is in sight and the wall it hangs on is up.
#[derive(Component)]
pub(crate) struct Hung {
    cell: IVec2,
    wall: Option<Entity>,
}

#[derive(Component)]
pub(crate) struct FloorGrime;

#[derive(Default)]
pub(crate) struct Swept {
    at: Option<(String, u32)>,
    done: HashSet<IVec2>,
    next_look: f32,
}

/// The meshes and materials of the current theme's dirt.
#[derive(Resource, Default)]
pub(crate) struct GrimeKit {
    theme: Option<String>,
    growth: Option<Stuff>,
    quad: Handle<Mesh>,
    flat: Handle<Mesh>,
    rubble: Handle<Mesh>,
    stone: Handle<StandardMaterial>,
    mats: Vec<[Handle<StandardMaterial>; VARIANTS]>,
}

fn rubble() -> Mesh {
    let stones = [
        (0.30, Vec3::new(0.0, 0.10, 0.0), 0.5),
        (0.22, Vec3::new(0.27, 0.07, 0.10), 1.3),
        (0.18, Vec3::new(-0.24, 0.06, 0.14), 0.2),
        (0.13, Vec3::new(0.08, 0.04, 0.29), 0.9),
        (0.10, Vec3::new(-0.10, 0.03, 0.34), 2.1),
    ];
    let mut heap: Option<Mesh> = None;
    for (size, at, turn) in stones {
        let one = Mesh::from(Cuboid::new(size, size * 0.75, size * 0.85))
            .rotated_by(Quat::from_euler(EulerRot::YXZ, turn, turn * 0.35, 0.22))
            .translated_by(at);
        match &mut heap {
            Some(h) => h.merge(&one).expect("two cuboids have the same attributes"),
            None => heap = Some(one),
        }
    }
    heap.expect("there is at least one stone")
}

type Look = (Mesh3d, MeshMaterial3d<StandardMaterial>, Transform, NotShadowCaster);

impl GrimeKit {
    pub(crate) fn stones(&self) -> (Handle<Mesh>, Handle<StandardMaterial>) {
        (self.rubble.clone(), self.stone.clone())
    }

    fn picture(&self, stuff: Stuff, seed: u32) -> MeshMaterial3d<StandardMaterial> {
        MeshMaterial3d(self.mats[stuff as usize][variant(seed)].clone())
    }

    /// Lying flat at `at`.
    pub(crate) fn lay(&self, stuff: Stuff, seed: u32, at: Vec3) -> Look {
        let size = if stuff == Stuff::Bones { 1.0 } else { 1.2 + roll(seed, 3) * 0.6 };
        let turn = (roll(seed, 4) - 0.5) * if stuff == Stuff::Bones { 0.8 } else { 6.0 };
        let tf = Transform::from_translation(at)
            .with_rotation(Quat::from_rotation_y(turn))
            .with_scale(Vec3::new(size, 1.0, size));
        (Mesh3d(self.flat.clone()), self.picture(stuff, seed), tf, NotShadowCaster)
    }

    /// Hanging in the corner that lies `along` a wall `tall` high, from the middle of its cell.
    pub(crate) fn web(&self, seed: u32, out: IVec2, along: IVec2, tall: f32) -> Look {
        let t = Vec3::new(along.x as f32, 0.0, along.y as f32);
        let right = Vec3::Y.cross(Vec3::new(out.x as f32, 0.0, out.y as f32));
        let place = hang(out, t * (0.5 - WEB * 0.5), tall - WEB * 0.5, WEB, t.dot(right) > 0.0);
        (Mesh3d(self.quad.clone()), self.picture(Stuff::Web, seed), place, NotShadowCaster)
    }

    /// On a wall `tall` high, from the middle of its cell.
    pub(crate) fn cling(&self, stuff: Stuff, seed: u32, out: IVec2, tall: f32) -> Look {
        let stuff = if stuff == Stuff::Creep { self.growth.unwrap_or(stuff) } else { stuff };
        let (up, size) = match stuff {
            Stuff::Vein => (0.75, 1.5),
            Stuff::Chain => (tall - 0.6, 1.0),
            _ => (0.5, 1.0),
        };
        let place = hang(out, Vec3::ZERO, up, size, roll(seed, 5) > 0.5);
        (Mesh3d(self.quad.clone()), self.picture(stuff, seed), place, NotShadowCaster)
    }

    /// Fallen from the wall that stands `wall` of the cell round `mid`.
    pub(crate) fn heap(&self, wall: IVec2, mid: Vec3) -> (Mesh3d, MeshMaterial3d<StandardMaterial>, Transform) {
        let n = Vec3::new(wall.x as f32, 0.0, wall.y as f32);
        let tf = Transform::from_translation(mid + n * 0.28).with_rotation(Quat::from_rotation_y((-n.x).atan2(-n.z)));
        (Mesh3d(self.rubble.clone()), MeshMaterial3d(self.stone.clone()), tf)
    }

    pub(crate) fn wear(&mut self, theme: &str, wa: &WorldAssets, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>) {
        if self.theme.as_deref() == Some(theme) {
            return;
        }
        self.theme = Some(theme.to_string());
        self.growth = authored(theme).map(|d| d.growth);
        if self.mats.is_empty() {
            self.quad = meshes.add(Rectangle::new(1.0, 1.0));
            self.flat = meshes.add(Plane3d::default().mesh().size(1.0, 1.0));
            self.rubble = meshes.add(rubble());
        }
        let wall = look_of(theme).wall;
        let stone = wall.to_linear().to_vec3();
        self.stone = mats.add(StandardMaterial {
            base_color: Color::linear_rgb(stone.x * 0.55, stone.y * 0.55, stone.z * 0.55),
            base_color_texture: Some(wa.wall_tex.clone()),
            perceptual_roughness: 1.0,
            ..default()
        });
        let dirt = authored(theme);
        self.mats = (0..PICTURES.len())
            .map(|i| {
                let growing = i == Stuff::Creep as usize || i == Stuff::Vein as usize;
                let (color, glow) = match dirt {
                    Some(d) if growing => (Vec3::from(d.color), d.glow),
                    Some(d) if i == Stuff::Stain as usize => (Vec3::from(d.stain), 0.0),
                    _ if i == Stuff::Web as usize => (Vec3::splat(0.86), 0.0),
                    _ if i == Stuff::Bones as usize => (Vec3::new(0.86, 0.80, 0.66), 0.0),
                    _ if i == Stuff::Chain as usize => (Vec3::new(0.34, 0.30, 0.29), 0.0),
                    _ => (stone * 0.6, 0.0),
                };
                std::array::from_fn(|v| {
                    let picture = wa.grime[i][v].clone();
                    let lit = color * glow;
                    mats.add(StandardMaterial {
                        base_color: Color::linear_rgb(color.x, color.y, color.z),
                        base_color_texture: Some(picture.clone()),
                        emissive: LinearRgba::rgb(lit.x, lit.y, lit.z),
                        emissive_texture: Some(picture),
                        alpha_mode: AlphaMode::Mask(0.5),
                        perceptual_roughness: 1.0,
                        cull_mode: None,
                        ..default()
                    })
                })
            })
            .collect();
    }
}

/// A picture on the face of a wall that looks toward `out`, `along` it from the middle of its
/// cell. It is drawn mirrored if `flip`.
fn hang(out: IVec2, along: Vec3, up: f32, size: f32, flip: bool) -> Transform {
    let n = Vec3::new(out.x as f32, 0.0, out.y as f32);
    Transform {
        translation: n * 0.51 + along + Vec3::Y * up,
        rotation: Quat::from_rotation_y(n.x.atan2(n.z)),
        scale: Vec3::new(if flip { -size } else { size }, size, 1.0),
    }
}

const WEB: f32 = 1.3;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn litter(
    mut commands: Commands,
    scene: Res<DungeonSceneRes>,
    fog: Res<FogOfWar>,
    wa: Option<Res<WorldAssets>>,
    time: Res<Time>,
    mut swept: Local<Swept>,
    mut kit: ResMut<GrimeKit>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    walls: Query<(Entity, &DelveWall)>,
    floors: Query<Entity, With<FloorGrime>>,
    mut hung: Query<(&Hung, &mut Visibility)>,
) {
    let Some(wa) = wa.filter(|_| scene.active && scene.delve) else {
        for e in &floors {
            commands.entity(e).despawn();
        }
        swept.at = None;
        swept.done.clear();
        return;
    };
    let here = (scene.theme.clone(), scene.floor);
    if swept.at.as_ref() != Some(&here) {
        for e in &floors {
            commands.entity(e).despawn();
        }
        kit.wear(&scene.theme, &wa, &mut meshes, &mut mats);
        swept.at = Some(here);
        swept.done.clear();
        return;
    }
    for (h, mut vis) in &mut hung {
        let seen = fog.sight(h.cell.x as u32, h.cell.y as u32) == 2;
        let up = h.wall.is_none_or(|w| walls.get(w).is_ok_and(|(_, w)| w.height > TALL * 0.9));
        let want = if seen && up { Visibility::Inherited } else { Visibility::Hidden };
        if *vis != want {
            *vis = want;
        }
    }
    let now = time.elapsed_secs();
    if now < swept.next_look {
        return;
    }
    swept.next_look = now + 0.25;
    // Everything here is swept away for a fight, so an empty floor means start again.
    if floors.is_empty() && hung.is_empty() {
        swept.done.clear();
    }
    let blocks: HashMap<IVec2, (Entity, bool)> = walls.iter().map(|(e, w)| (w.cell, (e, w.door))).collect();
    let solid = |c: IVec2| blocks.contains_key(&c);
    let known = |c: IVec2| c.x >= 0 && c.y >= 0 && fog.sight(c.x as u32, c.y as u32) > 0;
    let open = |c: IVec2| known(c) && !solid(c);
    for cell in (0..scene.height as i32).flat_map(|y| (0..scene.width as i32).map(move |x| IVec2::new(x, y))) {
        let around = [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y];
        // Until its walls are known too, wait.
        if !open(cell) || swept.done.contains(&cell) || !around.iter().all(|d| known(cell + *d)) {
            continue;
        }
        swept.done.insert(cell);
        let seed = key(cell, scene.floor, 2);
        let mid = Vec3::new(cell.x as f32 + 0.5, 0.0, cell.y as f32 + 0.5);
        if let Some(stuff) = on_floor(cell, scene.floor) {
            commands.spawn((FloorGrime, kit.lay(stuff, seed, mid + Vec3::Y * 0.03)));
        }
        for wall in around {
            let Some(&(entity, false)) = blocks.get(&(cell + wall)) else { continue };
            let seed = key(cell, scene.floor, 50 + (wall.x + 1) as u32 * 3 + (wall.y + 1) as u32);
            let out = -wall;
            let hang_on = || Hung { cell, wall: Some(entity) };
            if let Some(along) = webbed(cell, wall, scene.floor, solid) {
                commands.entity(entity).with_child((hang_on(), kit.web(seed, out, along, TALL), Visibility::Hidden));
            } else if torch_side(cell + wall, open) != Some(out) {
                if let Some(stuff) = on_wall(cell, wall, scene.floor) {
                    commands.entity(entity).with_child((hang_on(), kit.cling(stuff, seed, out, TALL), Visibility::Hidden));
                }
                if roll(seed, 6) < 0.07 {
                    commands.spawn((FloorGrime, Hung { cell, wall: None }, kit.heap(wall, mid), Visibility::Hidden));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_biome_gathers_its_own_dirt() {
        let mut seen: Vec<(&str, Dirt)> = Vec::new();
        for b in meld_proto::regions::BIOMES {
            let dirt = authored(b).unwrap_or_else(|| panic!("{b} is swept clean"));
            for (other, d) in &seen {
                let twins = [b, *other].iter().all(|n| ["field", "forest"].contains(n));
                assert!(twins || *d != dirt, "{b} and {other} share their dirt");
            }
            seen.push((b, dirt));
        }
    }

    #[test]
    fn every_picture_is_on_disk() {
        for name in PICTURES {
            for v in 0..VARIANTS {
                let at = format!("{}/assets/fx/grime/{name}_{v}.png", env!("CARGO_MANIFEST_DIR"));
                assert!(std::path::Path::new(&at).exists(), "{at} is missing");
            }
        }
        assert_eq!(PICTURES[Stuff::Chain as usize], "chain");
        assert_eq!(PICTURES[Stuff::Web as usize], "web");
    }

    #[test]
    fn a_web_spans_both_walls_of_its_corner() {
        let solid = |c: IVec2| c.x <= 0 || c.y <= 0 || c.x >= 9 || c.y >= 7;
        let mut webs = 0;
        for floor in 0..40 {
            for (cell, a, b) in [
                (IVec2::new(1, 1), IVec2::NEG_X, IVec2::NEG_Y),
                (IVec2::new(8, 1), IVec2::X, IVec2::NEG_Y),
                (IVec2::new(1, 6), IVec2::NEG_X, IVec2::Y),
                (IVec2::new(8, 6), IVec2::X, IVec2::Y),
            ] {
                assert_eq!(webbed(cell, a, floor, solid), webbed(cell, b, floor, solid).map(|_| b));
                webs += usize::from(webbed(cell, a, floor, solid).is_some());
            }
            assert_eq!(webbed(IVec2::new(4, 1), IVec2::NEG_Y, floor, solid), None, "no corner, no web");
        }
        assert!((60..130).contains(&webs), "{webs} of 160 corners");
    }

    #[test]
    fn a_floor_is_dirty_but_still_a_floor() {
        for floor in 0..5 {
            let n = (0..60)
                .flat_map(|x| (0..60).map(move |y| IVec2::new(x, y)))
                .filter(|c| on_floor(*c, floor).is_some())
                .count();
            assert!((350..800).contains(&n), "{n} of 3600 cells on floor {floor}");
        }
    }
}

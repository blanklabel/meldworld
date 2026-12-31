//! Motes are small solid squares moved on the CPU, because the fog of war decides where one
//! may be: a cloud of GPU particles would drift out over the black.

use std::collections::HashSet;
use std::f32::consts::TAU;

use bevy::prelude::*;

use crate::delve_fog::FogOfWar;
use crate::delve_walls::{look_of, DelveWall, Torch, TorchLight};
use crate::world_render::DungeonSceneRes;

/// What one kind of mote looks like and how it moves.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Air {
    color: [f32; 3],
    /// Over 1 it glows.
    heat: f32,
    size: f32,
    /// Units a second, up if positive.
    rise: f32,
    sway: f32,
    life: f32,
    count: usize,
}

/// By the look a floor is built as, or a biome, which is the first of its looks.
fn authored(name: &str) -> Option<Air> {
    let (color, heat, size, rise, sway, life, count) = match crate::delve_looks::resolve(name)? {
        // Fireflies.
        "overgrown_ruin" => ([0.80, 1.0, 0.34], 3.0, 0.060, 0.06, 0.55, 5.0, 26),
        // Drops from the vault.
        "drowned_temple" => ([0.56, 0.94, 1.0], 1.6, 0.050, -1.05, 0.04, 2.4, 46),
        "swamp" => ([0.62, 1.0, 0.30], 2.2, 0.060, 0.16, 0.60, 6.0, 48),
        "buried_tomb" => ([0.95, 0.76, 0.44], 0.8, 0.045, -0.12, 1.10, 4.0, 60),
        "hollow_tree" => ([1.0, 0.50, 0.12], 1.1, 0.085, -0.42, 0.75, 6.0, 34),
        "ice_cave" => ([0.86, 0.95, 1.0], 1.4, 0.055, -0.38, 0.45, 6.0, 60),
        "lava_cave" => ([1.0, 0.34, 0.08], 4.0, 0.055, 0.62, 0.40, 4.0, 60),
        "machine_works" => ([1.0, 0.80, 0.40], 5.0, 0.040, -1.30, 0.10, 1.6, 30),
        "bone_hive" => ([1.0, 0.52, 0.18], 1.9, 0.065, 0.14, 0.60, 6.0, 44),
        "velvet_hall" => ([0.90, 0.10, 0.16], 1.2, 0.075, -0.34, 0.60, 6.0, 30),
        // Dust that was falling and stopped.
        "still_point" => ([0.74, 0.83, 1.0], 1.0, 0.030, 0.0, 0.0, 600.0, 44),
        "gathering" => ([0.60, 0.90, 0.90], 1.3, 0.046, -0.70, 0.03, 3.4, 26),
        // Dandelion seed.
        "rabbit_run" => ([1.0, 0.96, 0.84], 1.3, 0.055, 0.05, 0.80, 7.0, 40),
        // Shed hair.
        "long_burrow" => ([0.78, 0.70, 0.74], 1.0, 0.050, -0.16, 0.45, 7.0, 34),
        // Stars, going up.
        "inside_it" => ([1.0, 0.72, 1.0], 2.4, 0.036, 0.34, 0.30, 6.0, 60),
        "panopticon" => ([1.0, 0.92, 0.60], 2.4, 0.055, 0.10, 0.25, 7.0, 50),
        _ => return None,
    };
    Some(Air { color, heat, size, rise, sway, life, count })
}

const DUST: Air = Air { color: [0.62, 0.58, 0.52], heat: 0.5, size: 0.036, rise: 0.05, sway: 0.35, life: 7.0, count: 70 };
const EMBERS: usize = 26;
const EMBER_LIFE: f32 = 1.5;
/// How far from the party motes are kept.
const REACH: i32 = 11;
/// How long one takes to come and to go.
const FADE: f32 = 0.7;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Dust,
    Theme,
    Ember,
}

#[derive(Component)]
pub(crate) struct Mote {
    kind: Kind,
    seed: u32,
    age: f32,
    /// Zero until it has somewhere to be.
    life: f32,
    from: Vec3,
}

/// A number from 0 to 1, always the same for the same two.
pub(crate) fn roll(seed: u32, n: u32) -> f32 {
    let mut h = seed.wrapping_mul(0x9E37_79B9) ^ n.wrapping_mul(0x85EB_CA6B);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) >> 8) as f32 / (1u32 << 24) as f32
}

fn drift(air: &Air, m: &Mote) -> Vec3 {
    let p = roll(m.seed, 7) * TAU;
    let swing = |f: f32, q: f32| (m.age * f + p + q).sin() - (p + q).sin();
    m.from + Vec3::new(swing(0.9, 0.0) * air.sway, air.rise * m.age, swing(0.7, 1.9) * air.sway)
}

fn fade(age: f32, life: f32) -> f32 {
    (age.min(life - age) / FADE.min(life * 0.4)).clamp(0.0, 1.0)
}

#[derive(Default)]
pub(crate) struct Laid {
    theme: Option<String>,
    walls: HashSet<IVec2>,
    next_look: f32,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn drift_motes(
    mut commands: Commands,
    scene: Res<DungeonSceneRes>,
    session: Res<crate::Session>,
    fog: Res<FogOfWar>,
    time: Res<Time>,
    mut laid: Local<Laid>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    cam: Query<&Transform, (With<Camera3d>, Without<Mote>)>,
    party: Query<(&crate::WorldEntity, &Transform), Without<Mote>>,
    walls: Query<&DelveWall>,
    lights: Query<&TorchLight>,
    torches: Query<&Transform, (With<Torch>, Without<Mote>)>,
    kit: Res<crate::delve_walls::WallKit>,
    mut motes: Query<(Entity, &mut Mote, &mut Transform)>,
) {
    let delving = scene.active && scene.delve;
    if !delving || (laid.theme.as_deref() != Some(scene.built_as()) && !motes.is_empty()) {
        for (e, ..) in &motes {
            commands.entity(e).despawn();
        }
        laid.theme = None;
        return;
    }
    if motes.is_empty() {
        fill(&mut commands, scene.built_as(), &mut meshes, &mut mats);
        laid.theme = Some(scene.built_as().to_string());
        return;
    }
    let Ok(cam) = cam.single() else { return };
    let Some(me) = party.iter().find(|(we, _)| we.0 == session.player_id).map(|(_, tf)| tf.translation) else {
        return;
    };
    let now = time.elapsed_secs();
    if now >= laid.next_look {
        laid.next_look = now + 0.5;
        laid.walls = walls.iter().map(|w| w.cell).collect();
    }
    let clear = |c: IVec2| {
        c.x >= 0 && c.y >= 0 && fog.sight(c.x as u32, c.y as u32) == 2 && !laid.walls.contains(&c)
    };
    let lit: Vec<Vec3> =
        lights.iter().filter(|_| kit.burns()).filter_map(|l| l.burning()).filter_map(|e| torches.get(e).ok()).map(|t| t.translation).collect();
    let here = Vec2::new(me.x, me.z).floor().as_ivec2();
    let spot = |u: f32, v: f32| {
        let cell = here + (Vec2::new(u, v) * (2 * REACH + 1) as f32).as_ivec2() - IVec2::splat(REACH);
        clear(cell).then_some(cell)
    };
    blow(
        motes.iter_mut().map(|(_, m, tf)| (m, tf)),
        scene.built_as(),
        time.delta_secs(),
        cam.rotation,
        spot,
        |at| clear(at.floor().as_ivec2()),
        &lit,
    );
}

/// Everything that will ever be in this theme's air, none of it anywhere yet.
pub(crate) fn fill(commands: &mut Commands, theme: &str, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>) {
    let own = authored(theme);
    let quad = meshes.add(Rectangle::new(1.0, 1.0));
    let flame = look_of(theme).flame.to_linear().to_vec3();
    let mut seed = 0;
    for (kind, n, c) in [
        (Kind::Dust, DUST.count, Vec3::from(DUST.color).lerp(flame, 0.4) * DUST.heat),
        (Kind::Theme, own.map_or(0, |a| a.count), own.map_or(Vec3::ZERO, |a| Vec3::from(a.color) * a.heat)),
        (Kind::Ember, EMBERS, flame * 5.0),
    ] {
        let mut mat = |c: Vec3| mats.add(StandardMaterial { base_color: Color::linear_rgb(c.x, c.y, c.z), unlit: true, ..default() });
        let each: Vec<_> = if kind == Kind::Theme && crate::delve_looks::gathering(theme) {
            let heat = own.map_or(1.0, |a| a.heat);
            crate::delve_looks::HUES.iter().map(|h| mat(Vec3::from(*h) * heat)).collect()
        } else {
            vec![mat(c)]
        };
        for i in 0..n {
            seed += 1;
            commands.spawn((
                Mote { kind, seed, age: 0.0, life: 0.0, from: Vec3::ZERO },
                Mesh3d(quad.clone()),
                MeshMaterial3d(each[i % each.len()].clone()),
                Transform::from_scale(Vec3::ZERO),
                bevy::light::NotShadowCaster,
                bevy::light::NotShadowReceiver,
            ));
        }
    }
}

/// Moves every mote. `spot` turns two rolls into a floor cell one may start over, `clear` says
/// where one may be, and embers rise from `fires`.
pub(crate) fn blow<'a>(
    motes: impl Iterator<Item = (Mut<'a, Mote>, Mut<'a, Transform>)>,
    theme: &str,
    dt: f32,
    facing: Quat,
    spot: impl Fn(f32, f32) -> Option<IVec2>,
    clear: impl Fn(Vec2) -> bool,
    fires: &[Vec3],
) {
    let own = authored(theme).unwrap_or(DUST);
    let ember = Air { rise: 0.95, sway: 0.16, size: 0.055, life: EMBER_LIFE, ..DUST };
    let held = crate::delve_looks::still(theme);
    let dust = if held { Air { rise: 0.0, sway: 0.0, life: own.life, ..DUST } } else { DUST };
    for (mut m, mut tf) in motes {
        let air = match m.kind {
            Kind::Dust => dust,
            Kind::Theme => own,
            Kind::Ember => ember,
        };
        m.age += dt;
        if m.age >= m.life {
            let first = m.life == 0.0;
            m.seed = m.seed.wrapping_add(7919);
            let seed = m.seed;
            let r = |n| roll(seed, n);
            let from = if m.kind == Kind::Ember {
                (!fires.is_empty()).then(|| fires[(r(1) * fires.len() as f32) as usize % fires.len()] + Vec3::new(r(2) - 0.5, 2.0, r(3) - 0.5) * 0.24)
            } else {
                let y = if air.rise < -0.2 { 1.6 + r(4) * 1.4 } else { 0.15 + r(4) * 1.9 };
                spot(r(1), r(2)).map(|cell| Vec3::new(cell.x as f32 + r(5), y, cell.y as f32 + r(6)))
            };
            m.from = from.unwrap_or(Vec3::NEG_Y * 50.0);
            m.life = if from.is_some() { air.life * (0.6 + 0.7 * r(8)) } else { 0.2 };
            // The first of them start part way through, or they all come at once.
            m.age = if first { m.life * r(9) } else { 0.0 };
        }
        let at = drift(&air, &m);
        let gone = m.kind != Kind::Ember && !clear(Vec2::new(at.x, at.z));
        if gone && m.life - m.age > 0.3 {
            m.life = m.age + 0.3;
        }
        let size = if at.y < 0.02 { 0.0 } else { air.size * fade(m.age, m.life) };
        *tf = Transform { translation: at, rotation: facing, scale: Vec3::splat(size) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_look_has_an_air_of_its_own() {
        let mut seen: Vec<(&str, Air)> = Vec::new();
        for b in meld_proto::looks::LOOKS.iter().map(|l| l.key) {
            let air = authored(b).unwrap_or_else(|| panic!("{b} has nothing in its air"));
            assert!(air.count <= 60 && air.size < 0.1, "{b} is meant to be a haze, not a storm");
            for (other, x) in &seen {
                assert!(*x != air, "{b} and {other} share their air");
            }
            seen.push((b, air));
        }
    }

    #[test]
    fn a_mote_comes_and_goes_without_popping() {
        for life in [0.3, 1.0, 5.0] {
            assert_eq!(fade(0.0, life), 0.0);
            assert!(fade(life, life) < 0.001);
            assert_eq!(fade(life * 0.5, life), 1.0);
        }
    }

    #[test]
    fn a_mote_sets_off_from_where_it_was_put() {
        let from = Vec3::new(3.0, 1.0, 4.0);
        for seed in 0..50 {
            let m = Mote { kind: Kind::Dust, seed, age: 0.0, life: 5.0, from };
            assert!(drift(&DUST, &m).distance(from) < 1e-4);
            assert!((0.0..1.0).contains(&roll(seed, 3)));
        }
    }
}

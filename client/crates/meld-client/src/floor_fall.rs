//! What an escape floor does as its clock runs out (DG-64): it shakes, and then it falls.
//! Looks only. The server kills whoever is still on it, and sends its weaker packs running.

use crate::delve_air::roll;
use crate::delve_fog::FogOfWar;
use crate::delve_grime::GrimeKit;
use crate::delve_walls::DelveWall;
use crate::goal_hud::GoalClock;
use crate::sfx::{Cue, Sfx};
use crate::world_render::DungeonSceneRes;
use crate::*;

/// How far through each part it is, 0 to 1.
#[derive(Resource, Default)]
pub(crate) struct Unrest {
    pub(crate) shake: f32,
    pub(crate) fall: f32,
    /// The jolt each part opens with, dying away.
    hit: f32,
    /// Where masonry has just come down, for dust to rise from.
    pub(crate) landed: Vec<Vec3>,
}

/// How far through the shaking and the falling a clock with `left` on it is.
fn stage(left: u64, shaking: u64, falling: u64) -> (f32, f32) {
    let into = |of: u64| if of == 0 { 0.0 } else { 1.0 - left.min(of) as f32 / of as f32 };
    (into(shaking), into(falling))
}

impl Unrest {
    /// How far the picture is thrown off at `secs`, in world units.
    pub(crate) fn jolt(&self, secs: f32) -> Vec3 {
        if self.shake <= 0.0 {
            return Vec3::ZERO;
        }
        let swell = 0.3 + 0.7 * (0.5 + 0.5 * (secs * 0.8).sin()).powi(2);
        let by = (0.02 + 0.06 * self.shake) * swell + 0.12 * self.fall + 0.22 * self.hit;
        Vec3::new((secs * 41.0).sin() + 0.5 * (secs * 67.0).sin(), (secs * 53.0).cos(), 0.0) * by
    }
}

pub(crate) fn feel(time: Res<Time>, scene: Res<DungeonSceneRes>, clock: Res<GoalClock>, mut unrest: ResMut<Unrest>) {
    let parts = scene.goal.as_ref().filter(|_| scene.active).and_then(|g| g.shaking_ms.zip(g.falling_ms));
    let (shake, fall) = parts
        .zip(clock.left_ms(time.elapsed_secs_f64()))
        .map_or((0.0, 0.0), |((shaking, falling), left)| stage(left, shaking, falling));
    if (unrest.shake, unrest.fall, unrest.hit) == (0.0, 0.0, 0.0) && shake == 0.0 {
        return;
    }
    let opens = (unrest.shake == 0.0 && shake > 0.0) || (unrest.fall == 0.0 && fall > 0.0);
    let hit = if opens { 1.0 } else { (unrest.hit - time.delta_secs() * 0.8).max(0.0) };
    (unrest.shake, unrest.fall, unrest.hit) = (shake, fall, hit);
}

/// How far the wall at `cell` has come down, 0 to 1. A third of them never do.
pub(crate) fn crumbled(cell: IVec2, fall: f32) -> f32 {
    let seed = (cell.x as u32).wrapping_mul(7919) ^ (cell.y as u32).wrapping_mul(104_729);
    if fall <= 0.0 || roll(seed, 1) > 0.67 {
        return 0.0;
    }
    let u = ((fall - 0.05 - 0.85 * roll(seed, 2)) / 0.05).clamp(0.0, 1.0);
    u * u
}

/// The way a wall leans once it has given.
pub(crate) fn lean(cell: IVec2, crumbled: f32) -> Quat {
    let turn = |n| (roll((cell.x * 31 + cell.y * 17) as u32, n) - 0.5) * 0.55 * crumbled;
    Quat::from_euler(EulerRot::XYZ, turn(3), 0.0, turn(4))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Stone,
    Slab,
    /// Dust sifting down out of the ceiling.
    Trickle,
    /// Dust thrown up where something landed.
    Puff,
}

use Kind::*;

const POOL: [(Kind, u32); 4] = [(Stone, 44), (Slab, 30), (Trickle, 26), (Puff, 44)];
/// Out of the top of the picture.
const CEILING: f32 = 7.0;
const GRAVITY: f32 = 19.0;
const REACH: i32 = 9;
/// Seconds what has fallen lies there.
const LIES: f32 = 9.0;
/// How thick dust can be, as so many shared materials.
const SHADES: usize = 5;

#[derive(Component)]
pub(crate) struct Masonry {
    kind: Kind,
    seed: u32,
    /// Seconds of its own time until it falls: that time runs with how bad it is.
    wait: f32,
    age: f32,
    at: Vec3,
    down: bool,
}

/// How often one of these comes, against once in its own time.
fn rate(kind: Kind, u: &Unrest) -> f32 {
    match kind {
        Stone => 0.25 * u.shake + 3.0 * u.fall,
        Slab => 0.3 * u.fall + 3.6 * u.fall * u.fall,
        Trickle => 0.15 + 0.6 * u.shake + 1.5 * u.fall,
        Puff => 0.0,
    }
}

#[derive(Default)]
pub(crate) struct Kit {
    slab: Handle<Mesh>,
    card: Handle<Mesh>,
    dust: Vec<Handle<StandardMaterial>>,
    walls: HashSet<IVec2>,
    next_look: f32,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn bring_down(
    mut commands: Commands,
    scene: Res<DungeonSceneRes>,
    session: Res<Session>,
    fog: Res<FogOfWar>,
    grime: Res<GrimeKit>,
    weather: Res<weather_fx::WeatherFx>,
    time: Res<Time>,
    mut unrest: ResMut<Unrest>,
    mut sfx: ResMut<Sfx>,
    mut kit: Local<Kit>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    cam: Query<&Transform, (With<Camera3d>, Without<Masonry>)>,
    party: Query<(&WorldEntity, &Transform), Without<Masonry>>,
    walls: Query<&DelveWall>,
    mut pieces: Query<(Entity, &mut Masonry, &mut Transform, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    if !(scene.active && scene.delve && unrest.shake > 0.0) {
        unrest.landed.clear();
        for (e, ..) in &pieces {
            commands.entity(e).despawn();
        }
        return;
    }
    let (heap, stone) = grime.stones();
    if pieces.is_empty() {
        if kit.dust.is_empty() {
            kit.slab = meshes.add(Cuboid::new(1.5, 0.45, 1.1));
            kit.card = meshes.add(Rectangle::new(1.0, 1.0));
            kit.dust = (1..=SHADES)
                .map(|i| {
                    mats.add(StandardMaterial {
                        base_color: Color::srgba(0.50, 0.40, 0.29, 0.34 * i as f32 / SHADES as f32),
                        base_color_texture: Some(weather.dot.clone()),
                        unlit: true,
                        alpha_mode: AlphaMode::Blend,
                        cull_mode: None,
                        ..default()
                    })
                })
                .collect();
        }
        let mut seed = 0;
        for (kind, n) in POOL {
            for _ in 0..n {
                seed += 1;
                let (mesh, mat) = match kind {
                    Stone => (heap.clone(), stone.clone()),
                    Slab => (kit.slab.clone(), stone.clone()),
                    Trickle | Puff => (kit.card.clone(), kit.dust[0].clone()),
                };
                commands.spawn((
                    Masonry { kind, seed, wait: 0.2 + 3.0 * roll(seed, 1), age: 0.0, at: Vec3::ZERO, down: false },
                    Mesh3d(mesh),
                    MeshMaterial3d(mat),
                    Transform::from_scale(Vec3::ZERO),
                    bevy::light::NotShadowCaster,
                ));
            }
        }
        return;
    }
    let Ok(cam) = cam.single() else { return };
    let Some(me) = party.iter().find(|(we, _)| we.0 == session.player_id).map(|(_, tf)| tf.translation) else {
        return;
    };
    let (now, dt) = (time.elapsed_secs(), time.delta_secs());
    if now >= kit.next_look {
        kit.next_look = now + 0.5;
        kit.walls = walls.iter().map(|w| w.cell).collect();
    }
    // Over open floor the party can see, but not on its heads or in the camera's face.
    let spot = |seed: u32| {
        let off = Vec2::new(roll(seed, 5) - 0.5, roll(seed, 6) - 0.5) * (2 * REACH) as f32;
        let at = Vec2::new(me.x, me.z) + off;
        let c = at.floor().as_ivec2();
        let clear = c.x >= 0 && c.y >= 0 && fog.sight(c.x as u32, c.y as u32) == 2 && !kit.walls.contains(&c);
        let near = off.length() < 1.6 || at.distance(Vec2::new(cam.translation.x, cam.translation.z)) < 7.0;
        (clear && !near).then_some(Vec3::new(at.x, me.y, at.y))
    };
    let mut landed = std::mem::take(&mut unrest.landed);
    for (e, mut m, mut tf, mut mat) in &mut pieces {
        if m.wait > 0.0 || m.kind == Puff && m.age == 0.0 {
            if m.kind == Puff {
                let Some(at) = landed.pop() else { continue };
                m.at = at;
            } else {
                m.wait -= dt * rate(m.kind, &unrest);
                if m.wait > 0.0 {
                    continue;
                }
                m.seed = m.seed.wrapping_add(977);
                let Some(at) = spot(m.seed) else {
                    m.wait = 0.05;
                    continue;
                };
                m.at = at;
            }
            m.wait = 0.0;
            (m.age, m.down) = (0.0, false);
            if m.kind == Slab {
                commands.entity(e).insert(Mesh3d(kit.slab.clone()));
            }
        }
        m.age += dt;
        let (r, q) = (roll(m.seed, 7), roll(m.seed, 8));
        let over = match m.kind {
            Stone | Slab => {
                let y = CEILING - 0.5 * GRAVITY * m.age * m.age;
                let size = if m.kind == Slab { 0.8 + 0.7 * r } else { 0.35 + 0.65 * r };
                if y > 0.0 {
                    tf.translation = m.at + Vec3::Y * y;
                    tf.rotation = Quat::from_euler(EulerRot::XYZ, m.age * 3.0 * (r - 0.5), r * 6.0, m.age * 4.0 * (q - 0.5));
                    tf.scale = Vec3::splat(size);
                    false
                } else {
                    if !m.down {
                        m.down = true;
                        landed.push(m.at);
                        tf.translation = m.at;
                        tf.rotation = Quat::from_rotation_y(r * 6.0);
                        if m.kind == Slab {
                            commands.entity(e).insert(Mesh3d(heap.clone()));
                            tf.scale = Vec3::splat(size * 1.5);
                            sfx.play_at(Cue::StoneCrack, 0.35 + 0.3 * q);
                        }
                    }
                    let left = LIES - m.age;
                    if left < 1.0 {
                        tf.scale *= 1.0 - (dt * 4.0).min(1.0);
                    }
                    left <= 0.0
                }
            }
            Trickle | Puff => {
                let rising = m.kind == Puff;
                let life = if rising { 1.5 + r } else { 2.4 + r };
                let u = (m.age / life).clamp(0.0, 1.0);
                let thick = if rising { 1.0 - u } else { (u * (1.0 - u)) * 3.2 };
                let shade = &kit.dust[((thick * SHADES as f32) as usize).min(SHADES - 1)];
                if mat.0 != *shade {
                    mat.0 = shade.clone();
                }
                let y = if rising { 0.3 + 0.9 * u } else { CEILING * 0.8 * (1.0 - u) };
                tf.translation = m.at + Vec3::new((r - 0.5) * u, y, (q - 0.5) * u);
                tf.rotation = cam.rotation;
                tf.scale = if rising { Vec3::splat(0.8 + 3.2 * u.sqrt()) } else { Vec3::new(1.3, 2.6 + r, 1.0) };
                u >= 1.0
            }
        };
        if over {
            m.age = 0.0;
            m.wait = if m.kind == Puff { 0.0 } else { 0.3 + 2.5 * r };
            tf.scale = Vec3::ZERO;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_calm_then_shakes_then_falls() {
        let at = |secs: u64| stage(secs * 1000, 90_000, 30_000);
        assert_eq!(at(240), (0.0, 0.0));
        assert_eq!(at(90), (0.0, 0.0));
        let (shaking, falling) = (at(45), at(3));
        assert!(shaking.0 > 0.4 && shaking.1 == 0.0);
        assert!(falling.0 > 0.9 && falling.1 > 0.85);
        assert_eq!(stage(5, 0, 0), (0.0, 0.0), "a floor with no clock");
        let thrown = |(shake, fall)| {
            let u = Unrest { shake, fall, ..default() };
            (0..400).map(|i| u.jolt(i as f32 * 0.013).length()).fold(0.0, f32::max)
        };
        assert_eq!(thrown(at(240)), 0.0);
        assert!(thrown(shaking) > 0.04 && thrown(falling) > 2.0 * thrown(shaking));
        assert!(thrown((1.0, 1.0)) < 0.5, "it can still be played");
    }

    #[test]
    fn walls_come_down_a_few_at_a_time_and_some_hold() {
        let down = |fall: f32| {
            let all = (0..900).map(|i| IVec2::new(i % 30, i / 30));
            all.filter(|c| crumbled(*c, fall) > 0.5).count()
        };
        assert_eq!(down(0.0), 0);
        let (some, most) = (down(0.5), down(1.0));
        assert!(some > 150 && some < most && (450..750).contains(&most), "{some} then {most}");
    }
}

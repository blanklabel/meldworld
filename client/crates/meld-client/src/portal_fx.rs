//! The colour of a way says where it goes, so no two may look alike.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;

use crate::{hd2d, EntityKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    /// Out: back to the surface, or home.
    Out,
    /// Between the floors of a dungeon.
    Floor,
    /// A pad that throws you across the same dungeon.
    Pad,
    /// Down into a dungeon.
    Delve,
}

impl Way {
    pub(crate) const ALL: [Way; 4] = [Way::Out, Way::Floor, Way::Pad, Way::Delve];

    pub(crate) fn of(kind: EntityKind, id: &str) -> Option<Way> {
        match kind {
            EntityKind::Portal => Some(Way::Out),
            EntityKind::Stair if id.starts_with("dpad-") => Some(Way::Pad),
            EntityKind::Stair => Some(Way::Floor),
            EntityKind::Entrance => Some(Way::Delve),
            _ => None,
        }
    }

    /// The bright edge, and the colour far inside.
    fn colors(self) -> ([f32; 3], [f32; 3]) {
        match self {
            Way::Out => ([1.0, 0.72, 0.28], [0.60, 0.22, 0.03]),
            Way::Floor => ([0.26, 0.70, 1.0], [0.02, 0.14, 0.62]),
            Way::Pad => ([0.22, 1.0, 0.62], [0.01, 0.38, 0.24]),
            Way::Delve => ([0.74, 0.30, 1.0], [0.26, 0.03, 0.52]),
        }
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
pub(crate) struct RiftMat {
    #[uniform(100)]
    a: Vec4,
    #[uniform(100)]
    rim: Vec4,
    #[uniform(100)]
    deep: Vec4,
}

impl Material for RiftMat {
    fn fragment_shader() -> ShaderRef {
        "shaders/rift.wesl".into()
    }
    /// The stock prepass knows nothing of the pixels this discards.
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

const DOOR: Vec2 = Vec2::new(2.9, 3.5);
const POOL: f32 = 3.0;
const TEXELS_PER_UNIT: f32 = 22.0;
/// Behind whoever stands on its cell, or the two fight for the same depth.
const BEHIND: f32 = 0.42;
const OPENS_IN: f32 = 0.6;
const SPARKS: usize = 14;
const SPARK_LIFE: f32 = 2.2;
const LIGHT: f32 = 170_000.0;
/// Further from the camera than this it holds still.
const ALIVE: f32 = 70.0;

#[derive(Resource)]
pub(crate) struct RiftKit {
    door: Handle<Mesh>,
    pool: Handle<Mesh>,
    spark: Handle<Mesh>,
    /// By [`Way::ALL`]: door, pool, spark.
    mats: Vec<(Handle<RiftMat>, Handle<RiftMat>, Handle<StandardMaterial>)>,
}

pub(crate) fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut rifts: ResMut<Assets<RiftMat>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let mats = Way::ALL
        .map(|way| {
            let (rim, deep) = way.colors();
            let (rim, deep) = (Vec3::from(rim).extend(1.0), Vec3::from(deep).extend(1.0));
            let mut rift = |a: Vec4| rifts.add(RiftMat { a, rim, deep });
            (
                rift(Vec4::new(0.0, DOOR.x / DOOR.y, 0.0, DOOR.y * TEXELS_PER_UNIT)),
                rift(Vec4::new(0.0, 1.0, 1.0, POOL * TEXELS_PER_UNIT)),
                mats.add(StandardMaterial {
                    base_color: Color::LinearRgba(LinearRgba::from_vec4(rim * 4.0).with_alpha(1.0)),
                    unlit: true,
                    ..default()
                }),
            )
        })
        .into();
    commands.insert_resource(RiftKit {
        door: meshes.add(Rectangle::from_size(DOOR)),
        pool: meshes.add(Plane3d::default().mesh().size(POOL, POOL)),
        spark: meshes.add(Rectangle::new(1.0, 1.0)),
        mats,
    });
}

#[derive(Component)]
pub(crate) struct Rift {
    way: Way,
    age: f32,
}

#[derive(Component)]
pub(crate) enum Part {
    Door,
    Pool,
    Spark(usize),
    Light,
}

pub(crate) fn spawn(commands: &mut Commands, kit: &RiftKit, id: &str, at: Vec3, way: Way) {
    let (door, pool, spark) = &kit.mats[way as usize];
    let quiet = || (bevy::light::NotShadowCaster, bevy::light::NotShadowReceiver);
    let (rim, _) = way.colors();
    commands
        .spawn((
            crate::WorldEntity(id.to_string()),
            Rift { way, age: 0.0 },
            Transform::from_translation(at),
            Visibility::default(),
        ))
        .with_children(|p| {
            p.spawn((Part::Pool, Mesh3d(kit.pool.clone()), MeshMaterial3d(pool.clone()), Transform::from_xyz(0.0, 0.07, 0.0), quiet()));
            if way != Way::Pad {
                p.spawn((
                    Part::Door,
                    Mesh3d(kit.door.clone()),
                    MeshMaterial3d(door.clone()),
                    Transform::from_scale(Vec3::ZERO),
                    hd2d::Billboard,
                    hd2d::NoShadowEver,
                    quiet(),
                ));
            }
            for i in 0..SPARKS {
                p.spawn((
                    Part::Spark(i),
                    Mesh3d(kit.spark.clone()),
                    MeshMaterial3d(spark.clone()),
                    Transform::from_scale(Vec3::ZERO),
                    quiet(),
                ));
            }
            p.spawn((
                Part::Light,
                PointLight {
                    color: Color::linear_rgb(rim[0], rim[1], rim[2]),
                    intensity: LIGHT,
                    range: 8.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_xyz(0.0, 1.2, 0.0),
            ));
        });
}

/// The same door as a picture in a menu, `height` pixels tall.
pub(crate) fn badge(p: &mut ChildSpawnerCommands, way: Way, height: f32) {
    let color = |c: [f32; 3], a: f32| Color::linear_rgba(c[0], c[1], c[2], a);
    let (rim, deep) = way.colors();
    p.spawn((
        Node {
            width: Val::Px(height * 0.62),
            height: Val::Px(height),
            margin: UiRect::all(Val::Px(height * 0.15)),
            border: UiRect::all(Val::Px(3.0)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BorderColor::all(color(rim, 1.0)),
        BackgroundColor(color(deep, 1.0)),
        BoxShadow::new(color(rim, 0.7), Val::ZERO, Val::ZERO, Val::Px(3.0), Val::Px(12.0)),
    ));
}

/// Where a spark is, in the door's own plane (x along it, y up, z toward the viewer), and how
/// big.
fn spark(way: Way, i: usize, t: f32) -> (Vec3, f32) {
    let k = i as f32 / SPARKS as f32;
    let u = (t / SPARK_LIFE + k * 5.37).fract();
    let ang = k * TAU * 3.0 + u * 3.4;
    let size = 0.085 * (PI * u).sin();
    if way == Way::Pad {
        let r = 1.15 - 0.4 * u;
        return (Vec3::new(ang.cos() * r, 0.1 + u * 1.7, ang.sin() * r), size);
    }
    let r = 1.0 - 0.85 * u * u;
    (Vec3::new(ang.cos() * r * 1.25, DOOR.y * 0.5 + ang.sin() * r * 1.55, 0.2), size)
}

pub(crate) fn drive(
    time: Res<Time>,
    kit: Option<Res<RiftKit>>,
    mut mats: ResMut<Assets<RiftMat>>,
    cam: Query<&Transform, (With<Camera3d>, Without<Rift>, Without<Part>)>,
    mut rifts: Query<(&mut Rift, &Transform, &Children)>,
    mut parts: Query<(&Part, &mut Transform), Without<Rift>>,
) {
    let (Some(kit), Ok(cam)) = (kit, cam.single()) else { return };
    let t = time.elapsed_secs();
    let mut live = [false; Way::ALL.len()];
    for (mut rift, tf, children) in &mut rifts {
        if cam.translation.distance_squared(tf.translation) > ALIVE * ALIVE {
            continue;
        }
        live[rift.way as usize] = true;
        rift.age += time.delta_secs();
        let open = 1.0 - (1.0 - (rift.age / OPENS_IN).min(1.0)).powi(3);
        let back = ((tf.translation - cam.translation) * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::NEG_Z);
        let right = back.cross(Vec3::Y);
        for &c in children {
            let Ok((part, mut p)) = parts.get_mut(c) else { continue };
            match part {
                Part::Pool => p.scale = Vec3::new(open, 1.0, open),
                Part::Door => {
                    p.translation = back * BEHIND + Vec3::Y * DOOR.y * 0.5;
                    p.scale = Vec3::new(open * open, open, 1.0);
                }
                // Behind the door, or it bleaches the face of whoever stands on the cell.
                Part::Light => p.translation = back * BEHIND * 2.5 + Vec3::Y * 1.2,
                Part::Spark(i) => {
                    let (at, size) = spark(rift.way, *i, t);
                    p.translation = right * at.x + Vec3::Y * at.y - back * at.z;
                    p.rotation = cam.rotation;
                    p.scale = Vec3::splat(size * open);
                }
            }
        }
    }
    for (i, (door, pool, _)) in kit.mats.iter().enumerate() {
        if live[i] {
            for m in [door, pool] {
                if let Some(mut m) = mats.get_mut(m) {
                    m.a.x = t;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_has_its_own_colour_and_place_in_the_kit() {
        for (i, a) in Way::ALL.iter().enumerate() {
            assert_eq!(*a as usize, i);
            for b in &Way::ALL[i + 1..] {
                let (x, y) = (Vec3::from(a.colors().0), Vec3::from(b.colors().0));
                assert!(x.distance(y) > 0.4, "{a:?} and {b:?} look alike");
            }
        }
    }

    #[test]
    fn a_pad_is_not_mistaken_for_a_stair() {
        assert_eq!(Way::of(EntityKind::Stair, "dpad-3-TP1-4-5"), Some(Way::Pad));
        assert_eq!(Way::of(EntityKind::Stair, "dstair-3-S1"), Some(Way::Floor));
        assert_eq!(Way::of(EntityKind::Portal, "dexit-0-1"), Some(Way::Out));
        assert_eq!(Way::of(EntityKind::Entrance, "dungeon-1"), Some(Way::Delve));
        assert_eq!(Way::of(EntityKind::Chest, "c1"), None);
    }

    #[test]
    fn sparks_are_drawn_in_and_stay_near_the_door() {
        let mid = Vec3::Y * DOOR.y * 0.5;
        for i in 0..SPARKS {
            for step in 0..200 {
                let (at, size) = spark(Way::Out, i, step as f32 * 0.031);
                assert!((at - mid).length() < 1.7 && (0.0..0.09).contains(&size));
                assert!(spark(Way::Pad, i, step as f32 * 0.031).0.y < 2.0);
            }
        }
    }

    #[test]
    fn the_door_can_be_driven() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<RiftMat>()
            .init_asset::<StandardMaterial>()
            .add_systems(Startup, setup)
            .add_systems(Update, drive);
        app.world_mut().spawn((Camera3d::default(), Transform::from_xyz(0.0, 12.0, 12.0)));
        app.update();
        app.world_mut().resource_scope(|w, kit: Mut<RiftKit>| {
            spawn(&mut w.commands(), &kit, "dexit-0-0", Vec3::ZERO, Way::Out);
        });
        for _ in 0..3 {
            app.update();
        }
        let mut doors = app.world_mut().query::<(&Part, &Transform)>();
        let door = doors.iter(app.world()).find(|(p, _)| matches!(p, Part::Door)).unwrap();
        assert!(door.1.translation.z < 0.0, "it stands behind whoever is on its cell");
    }
}

//! The far and near edges of the picture go soft underground, as a model photographed close up
//! does (DG-61). The engine's own depth of field blurs by distance, which blurs the sprites, so
//! this goes by height in the picture and leaves every body in the soft part sharp. The same pass
//! draws the mood of the place ([`crate::mood`]).

use bevy::core_pipeline::core_3d::{main_opaque_pass_3d, main_transparent_pass_3d};
use bevy::core_pipeline::fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin};
use bevy::core_pipeline::Core3dSystems;
use bevy::ecs::schedule::ScheduleConfigs;
use bevy::ecs::system::BoxedSystem;
use bevy::prelude::*;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_resource::ShaderType;
use bevy::render::RenderApp;
use bevy::shader::ShaderRef;

use crate::boss_scene::BossPass;
use crate::world_render::DungeonSceneRes;
use crate::{hd2d, mood, Screen};

const BODIES: usize = 24;
const STANDS: usize = 20;
const LAMPS: usize = 8;
/// Share of the picture's height the blur reaches at its very edges.
const RADIUS: f32 = 0.0062;

/// Where the picture is sharp, from the top down, and how far it takes to go fully soft.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Band {
    top: f32,
    top_fade: f32,
    bottom: f32,
    bottom_fade: f32,
}

const MAP: Band = Band { top: 0.34, top_fade: 0.32, bottom: 0.76, bottom_fade: 0.22 };
/// The far rank stands high in the picture and the party low, so less of it may go.
const FIGHT: Band = Band { top: 0.27, top_fade: 0.24, bottom: 0.88, bottom_fade: 0.14 };

impl Band {
    fn soft(&self, y: f32) -> bool {
        y < self.top || y > self.bottom
    }
}

/// Layout is `soft_focus.wesl`'s `Focus`, which names each number.
#[derive(Component, ExtractComponent, ShaderType, Clone, Copy, Default, PartialEq, Debug)]
#[extract_app(RenderApp)]
pub(crate) struct SoftFocus {
    frame: Vec4,
    band: Vec4,
    dark: Vec4,
    light: Vec4,
    one: Vec4,
    glass: Vec4,
    bodies: [Vec4; BODIES],
    stands: [Vec4; STANDS],
    lamps: [Vec4; LAMPS],
    hues: [Vec4; LAMPS],
}

impl FullscreenMaterial for SoftFocus {
    fn fragment_shader() -> ShaderRef {
        "shaders/soft_focus.wesl".into()
    }
    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system.in_set(Core3dSystems::MainPass).after(main_opaque_pass_3d).before(BossPass).before(main_transparent_pass_3d)
    }
}

pub(crate) fn plugin(app: &mut App) {
    app.add_plugins(FullscreenMaterialPlugin::<SoftFocus>::default())
        .add_systems(Update, warm.run_if(in_state(Screen::Join)))
        .add_systems(OnExit(Screen::Join), clear)
        .init_resource::<mood::Now>()
        .add_systems(Update, (mood::turn_the_warren, mood::feel_the_place).chain().run_if(not(in_state(Screen::Join))))
        .add_systems(PostUpdate, drive.after(TransformSystems::Propagate).run_if(not(in_state(Screen::Join))));
}

/// Built behind the title screen, so the first floor does not wait for it.
fn warm(mut commands: Commands, cam: Query<Entity, (With<Camera3d>, Without<SoftFocus>)>) {
    if let Ok(cam) = cam.single() {
        commands.entity(cam).insert(SoftFocus::default());
    }
}

fn clear(mut commands: Commands, cam: Query<Entity, With<SoftFocus>>) {
    for cam in &cam {
        commands.entity(cam).remove::<SoftFocus>();
    }
}

#[allow(clippy::type_complexity)]
fn drive(
    mut commands: Commands,
    time: Res<Time>,
    screen: Res<State<Screen>>,
    scene: Res<DungeonSceneRes>,
    feel: Res<crate::feel::BattleFeel>,
    mood: Res<mood::Now>,
    finisher: Res<crate::finisher::Finisher>,
    mut cam: Query<(Entity, &Camera, &GlobalTransform, Option<&mut SoftFocus>), With<Camera3d>>,
    lamps: Query<(&PointLight, &GlobalTransform, &InheritedVisibility)>,
    sprites: Query<(&GlobalTransform, &InheritedVisibility), (With<hd2d::Billboard>, Without<crate::light_beams::Rays>, Without<crate::light_beams::Unmirrored>, Without<crate::delve_walls::Flame>)>,
) {
    let Ok((entity, camera, eye, worn)) = cam.single_mut() else { return };
    let band = match screen.get() {
        Screen::Overworld => MAP,
        Screen::Battle => FIGHT,
        _ => Band { top: 0.0, top_fade: 1.0, bottom: 1.0, bottom_fade: 1.0 },
    };
    let soft = if scene.active && scene.delve { feel.soft_focus.clamp(0.0, 3.0) } else { 0.0 };
    let mirrors = if scene.active && scene.delve { feel.mirror.clamp(0.0, 1.0) } else { 0.0 };
    let one = finisher.focus();
    let size = camera.logical_viewport_size().filter(|_| {
        (soft > 0.0 || mirrors > 0.0 || mood.amount > 0.0 || one.is_some()) && matches!(screen.get(), Screen::Overworld | Screen::Battle)
    });
    let Some(size) = size else {
        if worn.is_some() {
            commands.entity(entity).remove::<SoftFocus>();
        }
        return;
    };
    let mut focus = SoftFocus {
        band: Vec4::new(band.top, band.top_fade, band.bottom, band.bottom_fade),
        dark: mood.mood.dark.extend(mood.mood.color),
        light: mood.mood.light.extend(mood.amount),
        ..default()
    };
    let on_screen = |p: Vec3| camera.world_to_viewport(eye, p).ok().map(|p| p / size);
    if let Some((at, half, much)) = one {
        if let (Some(mid), Some(top)) = (on_screen(at), on_screen(at + eye.up() * half)) {
            focus.one = Vec4::new(mid.x, mid.y, (mid.y - top.y).abs().max(0.02), much);
        }
    }
    let mut n = 0;
    let mut stands: Vec<Vec4> = Vec::new();
    for (at, seen) in &sprites {
        if !seen.get() {
            continue;
        }
        if mirrors > 0.0 {
            stands.extend(standing(at, on_screen));
        }
        if n == BODIES {
            continue;
        }
        // The quad's middle and its top edge, of which the art fills the middle half.
        let look = |y: f32| on_screen(at.transform_point(Vec3::Y * y));
        let (Some(mid), Some(top)) = (look(0.0), look(hd2d::SPRITE_QUAD_HEIGHT * 0.5)) else { continue };
        let tall = (mid.y - top.y).abs() * 0.62;
        let inside = (-0.1..=1.1).contains(&mid.x) && (-0.1..=1.1).contains(&mid.y);
        if inside && (band.soft(mid.y - tall) || band.soft(mid.y + tall)) {
            focus.bodies[n] = Vec4::new(mid.x, mid.y, tall, 0.0);
            n += 1;
        }
    }
    // The nearest first: it is the one seen where two overlap.
    stands.sort_by(|a, b| b.y.total_cmp(&a.y));
    stands.truncate(STANDS);
    focus.stands[..stands.len()].copy_from_slice(&stands);
    let mut shining: Vec<(Vec4, Vec4)> = Vec::new();
    if mirrors > 0.0 {
        shining.extend(lamps.iter().filter(|(_, _, seen)| seen.get()).filter_map(|(l, at, _)| glint(l, at.translation(), on_screen)));
        shining.sort_by(|a, b| b.1.w.total_cmp(&a.1.w));
        shining.truncate(LAMPS);
    }
    for (i, (at, hue)) in shining.iter().enumerate() {
        (focus.lamps[i], focus.hues[i]) = (*at, *hue);
    }
    if !(stands.is_empty() && shining.is_empty()) {
        // The ripple keeps time by the hour at most, or its steps grow coarse.
        focus.glass = Vec4::new(stands.len() as f32, shining.len() as f32, mirrors * 0.62, time.elapsed_secs() % 3600.0);
    }
    focus.frame = Vec4::new(size.x / size.y, RADIUS * soft, n as f32, 0.0);
    match worn {
        Some(mut worn) => {
            worn.set_if_neq(focus);
        }
        None => {
            commands.entity(entity).insert(focus);
        }
    }
}

/// Where an upright sprite meets the floor in the picture, and how far up and down from there it
/// and its copy reach. `None` for what is not on the floor or not in the picture.
fn standing(at: &GlobalTransform, on_screen: impl Fn(Vec3) -> Option<Vec2>) -> Option<Vec4> {
    let head = at.transform_point(Vec3::Y * hd2d::SPRITE_QUAD_HEIGHT * 0.5);
    if head.y <= 0.2 {
        return None;
    }
    let foot = on_screen(Vec3::new(head.x, 0.0, head.z))?;
    let up = foot.y - on_screen(head)?.y;
    let down = on_screen(Vec3::new(head.x, -head.y, head.z))?.y - foot.y;
    let seen = (-0.1..=1.1).contains(&foot.x) && (-0.1..=1.0).contains(&foot.y);
    (seen && up > 0.004 && down > 0.004).then_some(Vec4::new(foot.x, foot.y, up, down))
}

/// A lamp as the floor shows it: where, how big, and its color with its strength beside it.
fn glint(lamp: &PointLight, at: Vec3, on_screen: impl Fn(Vec3) -> Option<Vec2>) -> Option<(Vec4, Vec4)> {
    let strong = (lamp.intensity / FULL).sqrt().min(1.0);
    if strong < 0.05 || at.y < 0.3 {
        return None;
    }
    let below = on_screen(Vec3::new(at.x, -at.y, at.z))?;
    let size = (below.y - on_screen(Vec3::new(at.x, -at.y - 0.55, at.z))?.y).abs().max(0.01);
    let c = lamp.color.to_linear();
    let hue = Vec3::new(c.red, c.green, c.blue) * strong * 0.55;
    let seen = (-0.1..=1.1).contains(&below.x) && (-0.1..=1.1).contains(&below.y);
    seen.then_some((Vec4::new(below.x, below.y, size, 0.0), hue.extend(strong)))
}

/// Lumens at which a lamp is mirrored as brightly as any.
const FULL: f32 = 400_000.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_of_the_picture_is_always_sharp() {
        for b in [MAP, FIGHT] {
            assert!((0..=10).all(|i| !b.soft(0.36 + 0.036 * i as f32)), "{b:?}");
            assert!(b.soft(0.05) && b.soft(0.98));
        }
        const { assert!(FIGHT.top < MAP.top && FIGHT.bottom > MAP.bottom) };
    }

    #[test]
    fn the_shader_has_room_for_every_body() {
        let wesl = include_str!("../assets/shaders/soft_focus.wesl");
        for most in [BODIES, STANDS, LAMPS] {
            assert!(wesl.contains(&format!("array<vec4<f32>, {most}>")), "{most}");
        }
    }

    /// A camera that looks down at the floor, seen as `(across, down)`, both 0 to 1.
    fn seen(p: Vec3) -> Option<Vec2> {
        let eye = Transform::from_xyz(0.0, 8.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y);
        let v = eye.compute_affine().inverse().transform_point3(p);
        (v.z < 0.0).then(|| Vec2::new(0.5 - v.x / v.z, 0.5 + v.y / v.z))
    }

    #[test]
    fn a_body_is_mirrored_under_its_own_feet() {
        let quad = |y: f32| GlobalTransform::from(Transform::from_xyz(1.0, y, 0.0));
        let s = standing(&quad(hd2d::SPRITE_QUAD_HEIGHT * 0.5), seen).unwrap();
        assert_eq!(Vec2::new(s.x, s.y), seen(Vec3::new(1.0, 0.0, 0.0)).unwrap());
        assert!(s.z > 0.0 && s.w > 0.0);
        assert!(standing(&quad(-9.0), seen).is_none(), "it is under the floor");
    }

    #[test]
    fn a_lamp_is_mirrored_below_itself_and_a_dark_one_is_not() {
        let lamp = PointLight { intensity: FULL, color: Color::srgb(1.0, 0.5, 0.1), ..default() };
        let at = Vec3::new(0.0, 2.0, -2.0);
        let (spot, hue) = glint(&lamp, at, seen).unwrap();
        assert!(spot.y > seen(at).unwrap().y);
        assert!(hue.x > hue.y && hue.y > hue.z);
        assert!(glint(&PointLight { intensity: 0.0, ..lamp }, at, seen).is_none());
    }

    /// The floor says how much it mirrors in the same alpha a ring says KEEP in.
    #[test]
    fn a_floor_is_never_taken_for_a_ring() {
        let of = |name: &str, text: &str| -> f32 {
            let line = text.lines().find(|l| l.starts_with(&format!("const {name}:"))).unwrap();
            line.split('=').nth(1).unwrap().trim().trim_end_matches(';').parse().unwrap()
        };
        let floor = include_str!("../assets/shaders/delve_floor.wesl");
        let pass = include_str!("../assets/shaders/soft_focus.wesl");
        for name in ["DRY", "MIRROR"] {
            assert_eq!(of(name, floor), of(name, pass), "{name}");
        }
        assert!(of("DRY", floor) + of("MIRROR", floor) < of("KEPT", pass));
        assert!(of("DRY", floor) > 1.0);
    }
}

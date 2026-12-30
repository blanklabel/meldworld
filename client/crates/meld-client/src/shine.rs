//! Epic and Legendary gear catches the light (UX-46): a glint that crosses its picture on every
//! card, and a column of light where a Legendary came from. Gear is never left lying on the
//! ground, so that is the chest it was in, or where the last of the creatures fell.

use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::ui_render::ui_material::{MaterialNode, UiMaterial};

use crate::battle::{BattleActor, Dissolving};
use crate::overlays::Rarity;
use crate::{LootReport, Screen};

/// `foil.wesl` names each number.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
pub(crate) struct Foil {
    #[uniform(0)]
    hue: Vec4,
    #[uniform(0)]
    way: Vec4,
}

impl UiMaterial for Foil {
    fn fragment_shader() -> ShaderRef {
        "shaders/foil.wesl".into()
    }
}

/// Violet and gold, which are what the words are written in. Red and blue say what happens to a
/// piece when its wearer dies, and must not be hinted at.
fn foil(rarity: Rarity) -> Option<Foil> {
    let of = |hue: [f32; 3], strong: f32, every: f32, bands: f32, twinkles: f32| Foil {
        hue: Vec4::new(hue[0], hue[1], hue[2], strong),
        way: Vec4::new(every, bands, twinkles, 0.0),
    };
    match rarity {
        Rarity::Epic => Some(of([0.80, 0.58, 1.0], 0.42, 4.6, 1.0, 0.0)),
        Rarity::Legendary => Some(of([1.0, 0.84, 0.42], 0.62, 3.2, 2.0, 1.0)),
        Rarity::Rare | Rarity::Common => None,
    }
}

/// Over a picture that has yet to be given its foil.
#[derive(Component)]
struct Shine(Rarity);

/// Lays a glint over what `within` holds. The parent has to hug the picture.
pub(crate) fn glint(within: &mut ChildSpawnerCommands, name: &str) {
    let rarity = Rarity::of(name);
    if foil(rarity).is_none() {
        return;
    }
    let all = Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), left: Val::Px(0.0), top: Val::Px(0.0), ..default() };
    within.spawn((Shine(rarity), all, bevy::ui::FocusPolicy::Pass, Pickable::IGNORE));
}

#[derive(Resource, Default)]
struct Foils([Option<Handle<Foil>>; 2]);

fn polish(mut commands: Commands, mut foils: ResMut<Foils>, mut mats: ResMut<Assets<Foil>>, new: Query<(Entity, &Shine), Added<Shine>>) {
    for (e, shine) in &new {
        let slot = &mut foils.0[usize::from(shine.0 == Rarity::Legendary)];
        if let Some(f) = foil(shine.0) {
            let mat = slot.get_or_insert_with(|| mats.add(f)).clone();
            commands.entity(e).insert(MaterialNode(mat));
        }
    }
}

/// Seconds a column takes to rise, and how long it is there in all.
const RISES: f32 = 0.35;
const STANDS: f32 = 4.5;
const TALL: f32 = 8.0;
const WIDE: f32 = 2.6;
const GOLD: LinearRgba = LinearRgba::rgb(3.4, 2.2, 0.72);
const LUMENS: f32 = 500_000.0;

#[derive(Component)]
struct Column {
    age: f32,
    foot: Vec3,
    mat: Handle<StandardMaterial>,
}

/// `(how much of its height it has, how bright it is)`, both 0 to 1.
fn grown(age: f32) -> (f32, f32) {
    let up = (age / RISES).clamp(0.0, 1.0);
    let fades = 1.0 - ((age - STANDS * 0.55) / (STANDS * 0.45)).clamp(0.0, 1.0);
    (1.0 - (1.0 - up) * (1.0 - up), up * fades * fades)
}

/// `v` is 0 at the top.
fn light(u: f32, v: f32) -> f32 {
    let x = (u * 2.0 - 1.0).abs();
    let halo = (1.0 - x * x).powi(3) * 0.38;
    let core = (-(x * 5.5).powi(2)).exp() * 0.62;
    let top = (v / 0.7).min(1.0);
    (halo + core) * top * top * ((1.0 - v) / 0.08).min(1.0)
}

fn legendaries(report: &LootReport) -> usize {
    report.gear.iter().filter(|(name, _)| report.active && Rarity::of(name) == Rarity::Legendary).count()
}

#[allow(clippy::too_many_arguments)]
fn raise_columns(
    mut commands: Commands,
    report: Res<LootReport>,
    screen: Res<State<Screen>>,
    fx: Res<crate::world_fx::WorldFx>,
    fell: Query<&Transform, (With<BattleActor>, With<Dissolving>)>,
    mut had: Local<usize>,
    mut picture: Local<Option<(Handle<Mesh>, Handle<Image>)>>,
    (mut meshes, mut images, mut mats): (ResMut<Assets<Mesh>>, ResMut<Assets<Image>>, ResMut<Assets<StandardMaterial>>),
) {
    let now = legendaries(&report);
    let more = now > *had;
    *had = now;
    let foot = match screen.get() {
        Screen::Battle => {
            let down: Vec<Vec3> = fell.iter().map(|t| t.translation).collect();
            Some(if down.is_empty() { Vec3::new(0.0, 0.0, -3.5) } else { down.iter().sum::<Vec3>() / down.len() as f32 })
        }
        Screen::Overworld => fx.chest,
        _ => None,
    };
    let Some(foot) = foot.filter(|_| more) else { return };
    let (quad, art) = picture
        .get_or_insert_with(|| (meshes.add(Rectangle::new(1.0, 1.0)), crate::light_beams::picture(&mut images, 48, 96, light)))
        .clone();
    let mat = mats.add(StandardMaterial {
        base_color: Color::NONE,
        base_color_texture: Some(art),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        fog_enabled: false,
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        Column { age: 0.0, foot, mat: mat.clone() },
        crate::hd2d::Billboard,
        crate::light_beams::Unmirrored,
        Mesh3d(quad),
        MeshMaterial3d(mat),
        bevy::light::NotShadowCaster,
        Transform::from_translation(foot).with_scale(Vec3::ZERO),
        PointLight { color: GOLD.into(), intensity: 0.0, range: 14.0, ..default() },
    ));
}

fn stand_columns(mut commands: Commands, time: Res<Time>, mut columns: Query<(Entity, &mut Column, &mut Transform, &mut PointLight)>, mut mats: ResMut<Assets<StandardMaterial>>) {
    for (e, mut c, mut t, mut lamp) in &mut columns {
        c.age += time.delta_secs();
        if c.age >= STANDS {
            commands.entity(e).despawn();
            continue;
        }
        let (up, bright) = grown(c.age);
        t.translation = c.foot + Vec3::Y * TALL * up * 0.5;
        t.scale = Vec3::new(WIDE * (0.7 + 0.3 * bright), TALL * up, 1.0);
        lamp.intensity = LUMENS * bright;
        if let Some(mut m) = mats.get_mut(&c.mat) {
            m.base_color = GOLD.with_alpha(0.75 * bright).into();
        }
    }
}

fn put_out(mut commands: Commands, columns: Query<Entity, With<Column>>) {
    for e in &columns {
        commands.entity(e).despawn();
    }
}

pub(crate) fn plugin(app: &mut App) {
    app.add_plugins(bevy::ui_render::UiMaterialPlugin::<Foil>::default())
        .init_resource::<Foils>()
        .add_systems(PostUpdate, polish.before(bevy::ui::UiSystems::Prepare))
        .add_systems(Update, (raise_columns, stand_columns).chain().before(crate::hd2d::BillboardSet))
        .add_systems(OnExit(Screen::Battle), put_out)
        .add_systems(OnExit(Screen::Overworld), put_out);
}

#[cfg(test)]
mod tests {
    use super::*;
    use meld_proto::enums::Insurance;

    #[test]
    fn only_the_two_best_shine_and_the_best_shines_most() {
        assert!(foil(Rarity::Common).is_none() && foil(Rarity::Rare).is_none());
        let (epic, best) = (foil(Rarity::Epic).unwrap(), foil(Rarity::Legendary).unwrap());
        assert!(best.hue.w > epic.hue.w && best.way.x < epic.way.x && best.way.z > epic.way.z);
    }

    #[test]
    fn a_unique_shines_like_the_best_though_its_name_does_not_say_so() {
        for u in meld_proto::uniques::UNIQUES {
            assert!(Rarity::of(u.name) == Rarity::Legendary, "{}", u.name);
        }
        assert!(Rarity::of("Chipped Blade") == Rarity::Common);
    }

    /// Red gear burns and blue gear is kept.
    #[test]
    fn a_shine_is_never_the_color_of_what_happens_at_death() {
        for rarity in [Rarity::Epic, Rarity::Legendary] {
            let hue = foil(rarity).unwrap().hue.truncate().normalize();
            for kept in [Insurance::Ephemeral, Insurance::Insured] {
                let c = crate::overlays::insurance_color(kept).to_srgba();
                let other = Vec3::new(c.red, c.green, c.blue).normalize();
                assert!(hue.dot(other) < 0.985, "{rarity:?} looks like {kept:?}: {}", hue.dot(other));
            }
        }
    }

    #[test]
    fn a_column_rises_stands_and_is_gone() {
        assert_eq!(grown(0.0), (0.0, 0.0));
        assert_eq!(grown(1.0), (1.0, 1.0));
        assert_eq!(grown(STANDS).1, 0.0);
        assert!(light(0.0, 0.5) < 0.05 && light(0.5, 0.5) > 0.4 && light(0.5, 0.0) < 0.05);
    }

    #[test]
    fn only_a_legendary_in_the_haul_sends_one_up() {
        let mut r = LootReport { active: true, gear: vec![("Epic Bow".into(), Insurance::Standard)], ..default() };
        assert_eq!(legendaries(&r), 0);
        r.gear.push(("Legendary Bow of Fury".into(), Insurance::Standard));
        assert_eq!(legendaries(&r), 1);
        r.active = false;
        assert_eq!(legendaries(&r), 0);
    }
}

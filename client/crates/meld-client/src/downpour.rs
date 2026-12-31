//! The rain that mends the Weeping Colossus (DG-207): water at first, and his golden tears in it
//! for each hero he weeps for.

use bevy::prelude::*;
use bevy_hanabi::{EffectAsset, EffectMaterial, EffectSpawner, ParticleEffect};
use meld_client::net::CombatantView;
use meld_proto::trials::RAIN_TOKEN;

use crate::sfx::{Cue, Sfx};
use crate::weather_fx::{falling, Falling};
use crate::{BattleData, Screen};

/// Falls while the rain is at least this hard.
#[derive(Component, Clone, Copy)]
pub(crate) struct Sheet(usize);

const TOP: f32 = 11.0;
const WATER: Vec3 = Vec3::new(0.62, 0.78, 1.0);
const GOLD: Vec3 = Vec3::new(1.0, 0.80, 0.36);

/// A drop breaking on the floor.
fn splashes(effects: &mut Assets<EffectAsset>, colour: Vec3, rate: f32) -> Handle<EffectAsset> {
    use bevy_hanabi::*;
    let w = ExprWriter::new();
    let at = SetPositionCircleModifier {
        center: w.lit(Vec3::Y * 0.04).expr(),
        axis: w.lit(Vec3::Y).expr(),
        radius: w.lit(15.0).expr(),
        dimension: ShapeDimension::Volume,
    };
    let spray = (w.rand(ValueType::Vector(VectorType::VEC3F)) - w.lit(Vec3::new(0.5, 0.0, 0.5))) * w.lit(Vec3::new(1.8, 1.5, 1.8));
    let vel = SetAttributeModifier::new(Attribute::VELOCITY, (spray + w.lit(Vec3::Y * 0.9)).expr());
    let life = SetAttributeModifier::new(Attribute::LIFETIME, w.lit(0.18).uniform(w.lit(0.30)).expr());
    let age = SetAttributeModifier::new(Attribute::AGE, w.lit(0.0).expr());
    let tint = SetAttributeModifier::new(Attribute::COLOR, w.lit(colour).vec4_xyz_w(w.lit(0.85)).pack4x8unorm().expr());
    let pull = AccelModifier::new(w.lit(Vec3::Y * -12.0).expr());
    let mut module = w.finish();
    module.add_texture_slot("dot", SlotDimension::D2);
    effects.add(
        EffectAsset::new(((rate * 0.5) as u32).max(256), SpawnerSettings::rate(rate.into()), module)
            .with_name("splash")
            .with_alpha_mode(bevy_hanabi::AlphaMode::Blend)
            .init(at)
            .init(vel)
            .init(life)
            .init(age)
            .init(tint)
            .update(pull)
            .render(ParticleTextureModifier { texture_slot: 0, sample_mapping: ImageSampleMapping::ModulateOpacityFromR })
            .render(SizeOverLifetimeModifier { gradient: Gradient::constant(Vec3::splat(0.075)), screen_space_size: false }),
    )
}

pub(crate) fn hang_the_clouds(mut commands: Commands, mut effects: ResMut<Assets<EffectAsset>>, mut images: ResMut<Assets<Image>>) {
    let dot = crate::world_fx::soft_dot(&mut images);
    let sheet = |effects: &mut Assets<EffectAsset>, name, colour, alpha, long, rate, radius| {
        falling(effects, Falling { name, radius, top: TOP, fall: (24.0, 4.0), drift: 0.8, size: Vec2::new(0.045, long), colour, alpha, rate })
    };
    let sheets = [
        (1, sheet(&mut effects, "downpour", WATER, 0.50, 0.75, 900.0, 17.0)),
        (1, splashes(&mut effects, WATER, 420.0)),
        (2, sheet(&mut effects, "tears", GOLD, 0.80, 0.55, 320.0, 15.0)),
        (2, splashes(&mut effects, GOLD, 200.0)),
        (3, sheet(&mut effects, "tears, harder", GOLD, 0.85, 0.75, 480.0, 14.0)),
        (3, sheet(&mut effects, "downpour, harder", WATER, 0.55, 1.0, 900.0, 16.0)),
        (4, sheet(&mut effects, "tears, hardest", GOLD, 0.90, 0.95, 700.0, 13.0)),
    ];
    for (hard, effect) in sheets {
        commands.spawn((Sheet(hard), ParticleEffect::new(effect), EffectMaterial { images: vec![dot.clone()] }, Transform::default()));
    }
}

/// How hard it is raining on anybody, or 0.
pub(crate) fn rain_on(combatants: &[CombatantView]) -> usize {
    let wet = combatants.iter().filter(|c| c.hp > 0).flat_map(|c| &c.statuses);
    wet.filter_map(|s| s.strip_prefix(RAIN_TOKEN)?.parse().ok()).max().unwrap_or(0)
}

/// Where the camera's middle meets the floor.
fn aimed_at(cam: &Transform) -> Vec3 {
    let (from, along) = (cam.translation, cam.forward());
    let far = if along.y < -0.05 { from.y / -along.y } else { 0.0 };
    (from + along * far).with_y(0.0)
}

pub(crate) fn let_it_rain(
    battle: Res<BattleData>,
    screen: Res<State<Screen>>,
    mut sfx: ResMut<Sfx>,
    mut was: Local<usize>,
    cam: Query<&Transform, (With<Camera3d>, Without<Sheet>)>,
    mut sheets: Query<(&Sheet, &mut Transform, &mut EffectSpawner), Without<Camera3d>>,
) {
    let fighting = *screen.get() == Screen::Battle;
    let hard = if fighting { rain_on(&battle.combatants) } else { 0 };
    if hard > 0 {
        sfx.play_at(Cue::Rain, 0.55 + 0.15 * hard.min(4) as f32);
    } else if *was > 0 && fighting {
        sfx.play(Cue::WaterDrop);
    }
    *was = hard;
    let over = cam.iter().next().map(aimed_at);
    for (sheet, mut tf, mut spawner) in &mut sheets {
        let on = hard >= sheet.0;
        if spawner.active != on {
            spawner.active = on;
        }
        if let Some(over) = over.filter(|o| on && tf.translation != *o) {
            tf.translation = over;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(hp: i32, worn: &[&str]) -> CombatantView {
        CombatantView {
            id: "b".into(),
            name: String::new(),
            hp,
            max_hp: 10,
            gauge: 0.0,
            is_player: false,
            player_id: None,
            level: 1,
            statuses: worn.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn it_rains_as_hard_as_the_server_says_and_never_on_the_dead() {
        let three = format!("{RAIN_TOKEN}3");
        assert_eq!(rain_on(&[body(5, &["boss:x"]), body(5, &["boss:y", &three])]), 3);
        assert_eq!(rain_on(&[body(0, &[&three])]), 0);
        assert_eq!(rain_on(&[]), 0);
    }

    #[test]
    fn the_rain_stands_over_what_the_camera_looks_at() {
        let cam = Transform::from_xyz(0.0, 10.0, 12.0).looking_at(Vec3::new(1.0, 0.0, 0.0), Vec3::Y);
        assert!(aimed_at(&cam).distance(Vec3::new(1.0, 0.0, 0.0)) < 1e-3);
    }
}

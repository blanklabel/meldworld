//! What an elite looks like (DG-202). Its twist picks the colors it is drawn in, so how it fights
//! is seen, and the element its kind fights with goes round it and lights the floor. One with no
//! element has something of its twist's round it instead.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use meld_client::coats::Coat;
use meld_client::hd2d::CharacterFrames;
use meld_proto::elites::{element_of, Element};

use crate::battle::BattleActor;
use crate::living_light::CarriedLight;
use crate::stature;
use crate::world_render::WorldAssets;
use crate::BattleData;

pub(crate) fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Aura>::default()).add_systems(Update, (surround, show_mending));
}

/// On the picture of an elite, on the floor and in a fight.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Elite {
    twist: Option<&'static str>,
    element: Option<Element>,
}

/// On what goes round one that mends.
#[derive(Component)]
struct Mending;

/// What goes round it. The numbers are the shader's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Round {
    Fire = 0,
    Poison = 1,
    Frost = 2,
    Storm = 3,
    Wind = 4,
    Rage = 5,
    Glint = 6,
    Dust = 7,
    Wisp = 8,
    Gold = 9,
    Mend = 10,
}

const ROUNDS: [Round; 11] = [
    Round::Fire,
    Round::Poison,
    Round::Frost,
    Round::Storm,
    Round::Wind,
    Round::Rage,
    Round::Glint,
    Round::Dust,
    Round::Wisp,
    Round::Gold,
    Round::Mend,
];

const SWIFT: Coat = Coat { ramp: [[8, 26, 44], [14, 72, 96], [26, 140, 150], [104, 212, 194], [228, 255, 240]], cover: 0.74 };
const BRUTAL: Coat = Coat { ramp: [[34, 6, 12], [100, 16, 20], [182, 36, 28], [238, 96, 48], [255, 208, 148]], cover: 0.76 };
const ARMORED: Coat = Coat { ramp: [[16, 20, 32], [48, 58, 82], [100, 116, 146], [168, 186, 208], [242, 249, 255]], cover: 0.84 };
const GIANT: Coat = Coat { ramp: [[16, 22, 14], [46, 62, 30], [88, 108, 48], [146, 158, 82], [224, 226, 158]], cover: 0.80 };
const VICIOUS: Coat = Coat { ramp: [[8, 4, 18], [26, 10, 44], [58, 16, 76], [122, 26, 100], [250, 104, 158]], cover: 0.88 };
const REGENERATING: Coat = Coat { ramp: [[4, 32, 24], [10, 92, 48], [38, 172, 62], [138, 234, 86], [240, 255, 186]], cover: 0.76 };
const BURNING: Coat = Coat { ramp: [[8, 7, 12], [26, 22, 30], [48, 36, 42], [168, 58, 14], [255, 204, 80]], cover: 0.92 };
const POISONOUS: Coat = Coat { ramp: [[24, 10, 42], [66, 32, 92], [112, 82, 118], [166, 200, 52], [234, 255, 118]], cover: 0.86 };
const PLAIN: Coat = Coat { ramp: [[42, 14, 8], [124, 54, 12], [204, 112, 18], [248, 182, 50], [255, 242, 168]], cover: 0.66 };

/// How much bigger than the next of its kind a Giant is, over what every elite gets.
const GIANT_SIZE: f32 = 1.25;

impl Elite {
    pub(crate) fn among(kind: &str, standing: Option<&str>, twist: Option<&'static str>) -> Option<Self> {
        (standing == Some("elite")).then(|| Elite { twist, element: element_of(kind) })
    }

    pub(crate) fn coat(self) -> &'static Coat {
        match self.twist {
            Some("Swift") => &SWIFT,
            Some("Brutal") => &BRUTAL,
            Some("Armored") => &ARMORED,
            Some("Giant") => &GIANT,
            Some("Vicious") => &VICIOUS,
            Some("Regenerating") => &REGENERATING,
            Some("Burning") => &BURNING,
            Some("Poisonous") => &POISONOUS,
            _ => &PLAIN,
        }
    }

    /// Puts its colors on, and says what size it stands.
    pub(crate) fn dress(self, kind: &str, frames: &mut CharacterFrames) -> f32 {
        frames.coat = Some(self.coat());
        self.size(kind)
    }

    fn size(self, kind: &str) -> f32 {
        let own = if self.twist == Some("Giant") { GIANT_SIZE } else { 1.0 };
        stature::clamped(stature::size_of(kind) * crate::overworld::pack_scale_for(Some("elite")) * own)
    }

    fn round(self) -> Round {
        match (self.element, self.twist) {
            (_, Some("Regenerating")) => Round::Mend,
            (_, Some("Burning")) => Round::Fire,
            (_, Some("Poisonous")) => Round::Poison,
            (Some(Element::Fire), _) => Round::Fire,
            (Some(Element::Poison), _) => Round::Poison,
            (Some(Element::Frost), _) => Round::Frost,
            (Some(Element::Storm), _) => Round::Storm,
            (None, Some("Swift")) => Round::Wind,
            (None, Some("Brutal")) => Round::Rage,
            (None, Some("Armored")) => Round::Glint,
            (None, Some("Giant")) => Round::Dust,
            (None, Some("Vicious")) => Round::Wisp,
            (None, _) => Round::Gold,
        }
    }

    pub(crate) fn light(self) -> Color {
        let [r, g, b] = self.round().colors().0;
        Color::linear_rgb(r, g, b)
    }
}

impl Round {
    /// What it is made of and what it throws, and its brightest.
    fn colors(self) -> ([f32; 3], [f32; 3]) {
        match self {
            Round::Fire => ([1.0, 0.36, 0.08], [1.0, 0.86, 0.42]),
            Round::Poison => ([0.36, 0.95, 0.16], [0.86, 1.0, 0.46]),
            Round::Frost => ([0.36, 0.70, 1.0], [0.90, 0.98, 1.0]),
            Round::Storm => ([0.42, 0.52, 1.0], [0.92, 0.95, 1.0]),
            Round::Wind => ([0.24, 0.92, 0.82], [0.86, 1.0, 0.96]),
            Round::Rage => ([1.0, 0.14, 0.08], [1.0, 0.58, 0.30]),
            Round::Glint => ([0.62, 0.74, 0.92], [1.0, 1.0, 1.0]),
            Round::Dust => ([0.84, 0.60, 0.32], [1.0, 0.88, 0.62]),
            Round::Wisp => ([0.80, 0.14, 0.62], [1.0, 0.60, 0.84]),
            Round::Mend => ([0.16, 1.0, 0.44], [0.84, 1.0, 0.80]),
            Round::Gold => ([1.0, 0.66, 0.18], [1.0, 0.94, 0.60]),
        }
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
pub(crate) struct Aura {
    /// `(what it is, 1 in front of the body and 0 behind it, 0, 0)`.
    #[uniform(100)]
    what: Vec4,
    #[uniform(100)]
    body: Vec4,
    #[uniform(100)]
    bright: Vec4,
}

impl Material for Aura {
    fn fragment_shader() -> ShaderRef {
        "shaders/elite_aura.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
    /// See `battle_fx::AbilityFx::enable_oit`.
    fn enable_oit() -> bool {
        false
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(
        _pipeline: &bevy::pbr::MaterialPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

const POWER: f32 = 220_000.0;

/// Puts what goes round an elite on its picture, so it moves, is hidden and dies with it.
fn surround(
    mut commands: Commands,
    wa: Option<Res<WorldAssets>>,
    mut auras: ResMut<Assets<Aura>>,
    mut made: Local<Vec<[Handle<Aura>; 2]>>,
    new: Query<(Entity, &Elite, &Transform), Added<Elite>>,
) {
    let Some(wa) = wa else { return };
    if made.is_empty() {
        *made = ROUNDS
            .map(|r| {
                let (body, bright) = r.colors();
                let of = |c: [f32; 3]| Vec3::from(c).extend(1.0);
                [0.0, 1.0].map(|front| auras.add(Aura { what: Vec4::new(r as u8 as f32, front, 0.0, 0.0), body: of(body), bright: of(bright) }))
            })
            .into();
    }
    for (body, elite, tf) in &new {
        let near = 0.12 / tf.scale.z.max(0.01);
        let mut round = commands.spawn((Transform::default(), Visibility::default(), ChildOf(body)));
        if elite.round() == Round::Mend {
            round.insert(Mending);
        }
        round.with_children(|p| {
            for (mat, z) in made[elite.round() as usize].iter().zip([-near, near]) {
                p.spawn((Mesh3d(wa.sprite_quad.clone()), MeshMaterial3d(mat.clone()), Transform::from_xyz(0.0, 0.0, z), NotShadowCaster));
            }
            p.spawn((
                CarriedLight::new(POWER, body.index_u32() as f32 * 0.37),
                PointLight { color: elite.light(), intensity: 0.0, range: 9.0, radius: 0.2, shadow_maps_enabled: false, ..default() },
                // Low and well in front, so it lights the floor and not the middle of the body.
                Transform::from_xyz(0.0, -0.3, near * 10.0),
            ));
        });
    }
}

/// A hit that stops one mending puts out what goes round it, until it mends again.
fn show_mending(battle: Res<BattleData>, actors: Query<&BattleActor>, parents: Query<&ChildOf>, mut round: Query<(Entity, &mut Visibility), With<Mending>>) {
    for (it, mut seen) in &mut round {
        let Some(actor) = parents.iter_ancestors(it).find_map(|e| actors.get(e).ok()) else { continue };
        let Some(c) = battle.combatants.iter().find(|c| c.id == actor.id) else { continue };
        seen.set_if_neq(if mends(&c.statuses) { Visibility::Inherited } else { Visibility::Hidden });
    }
}

fn mends(statuses: &[String]) -> bool {
    statuses.iter().any(|s| s.starts_with("regen:"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use meld_client::coats::Main;
    use meld_proto::elites::{OF_NUMBERS, TWISTS};

    fn every_twist() -> impl Iterator<Item = Option<&'static str>> {
        TWISTS.iter().copied().map(Some).chain([None])
    }

    #[test]
    fn every_twist_has_colors_and_an_effect_of_its_own() {
        assert!(TWISTS.iter().all(|&t| *Elite { twist: Some(t), element: None }.coat() != PLAIN));
        let looks: Vec<_> = every_twist().map(|twist| Elite { twist, element: None }).collect();
        for (i, a) in looks.iter().enumerate() {
            for b in &looks[..i] {
                assert_ne!(a.coat(), b.coat(), "{a:?} and {b:?}");
                assert_ne!(a.round(), b.round(), "{a:?} and {b:?}");
            }
        }
    }

    #[test]
    fn an_element_shows_whatever_the_twist() {
        for element in Element::ALL {
            let of_numbers = || OF_NUMBERS.iter().copied().map(Some).chain([None]);
            let mut seen = of_numbers().map(|twist| Elite { twist, element: Some(element) }.round());
            let first = seen.next().unwrap();
            assert!(seen.all(|r| r == first), "{element:?}");
            assert!(of_numbers().all(|twist| Elite { twist, element: None }.round() != first), "{element:?}");
        }
    }

    #[test]
    fn what_it_does_in_the_fight_shows_over_what_its_kind_fights_with() {
        for (twist, round) in [("Regenerating", Round::Mend), ("Burning", Round::Fire), ("Poisonous", Round::Poison)] {
            for element in Element::ALL.map(Some).into_iter().chain([None]) {
                assert_eq!(Elite { twist: Some(twist), element }.round(), round, "{twist} {element:?}");
            }
        }
    }

    #[test]
    fn every_elite_stands_well_over_its_own_kind() {
        for (kind, _) in stature::SIZES.iter().filter(|(k, _)| !crate::world_render::boss_keys().any(|b| b == *k)) {
            let plain = stature::size_among(kind, None);
            for twist in every_twist() {
                let size = Elite { twist, element: None }.size(kind);
                assert!(size >= plain * 1.25, "{twist:?} {kind}: {size} beside {plain}");
            }
        }
    }

    fn art(key: &str) -> Image {
        let png = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/creatures").join(key).join("rotations/south.png");
        let kind = bevy::image::ImageType::Extension("png");
        Image::from_buffer(&std::fs::read(png).unwrap(), kind, default(), true, default(), default()).unwrap()
    }

    fn pixels(art: &Image) -> Vec<[u8; 4]> {
        art.data.as_ref().unwrap().as_chunks::<4>().0.to_vec()
    }

    #[test]
    fn a_coat_is_seen_on_every_creature_and_never_changes_its_shape() {
        for (key, _) in crate::world_render::CREATURE_CHARS {
            let (was, glow) = (art(key), meld_client::glow::glow_of(key));
            let main = Main::of(&was, glow).expect("the art can be recolored");
            let old = pixels(&was);
            let body = old.iter().filter(|p| p[3] >= 128).count();
            let seen = every_twist().filter(|&twist| {
                let new = pixels(&Elite { twist, element: None }.coat().dye(&was, main, glow).unwrap());
                assert!(old.iter().zip(&new).all(|(a, b)| a[3] == b[3]), "{key}");
                let far = |(a, b): &(&[u8; 4], &[u8; 4])| a[3] >= 128 && (0..3).map(|i| u32::from(a[i].abs_diff(b[i]))).sum::<u32>() > 30;
                old.iter().zip(&new).filter(far).count() * 100 >= body * 4
            });
            // A grey one is hardly another color in steel.
            assert!(seen.count() >= 4, "{key} looks the same in most colors");
        }
    }

    #[test]
    fn what_is_another_color_than_the_body_keeps_it() {
        for (key, kept) in [("thornback_boar", [124, 62, 83]), ("sporeling_pack_leader", [124, 180, 103])] {
            let was = art(key);
            let main = Main::of(&was, None).unwrap();
            let old = pixels(&was);
            assert!(old.iter().any(|p| p[..3] == kept), "{key} has none of it");
            for twist in every_twist() {
                let new = pixels(&Elite { twist, element: None }.coat().dye(&was, main, None).unwrap());
                assert!(old.iter().zip(&new).filter(|(a, _)| a[..3] == kept).all(|(a, b)| a == b), "{key} in {twist:?}");
            }
        }
    }

    #[test]
    fn the_effect_numbers_match_the_shader() {
        let src = include_str!("../assets/shaders/elite_aura.wesl");
        for (i, round) in ROUNDS.iter().enumerate() {
            assert_eq!(*round as usize, i);
            let name = format!("{round:?}").to_uppercase();
            assert!(src.contains(&format!("const {name}: f32 = {i}.0;")), "{name}");
        }
    }
}

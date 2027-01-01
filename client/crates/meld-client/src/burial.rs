//! The Sepulcher's dead (DG-213): the ghosts tied to its headstones, a light round it for every
//! stone standing, and it going under the ground and coming up.

use bevy::prelude::*;
use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;

use meld_client::hd2d::{Billboard, SPRITE_QUAD_HEIGHT};
use meld_client::net::CombatantView;
use meld_proto::trials::{self, DEAD_TOKEN, GHOST_TOKEN, UNDER_TOKEN};

use crate::arena_turn::Walking;
use crate::battle::{BattleActor, Dissolving, SpriteQuad};
use crate::battle_fx::BattleFx;
use crate::boss_words::{BossWords, Phase, WordsInput};
use crate::stature::Reach;
use crate::world_render::WorldAssets;
use crate::BattleData;

/// What goes round a boss for each step of its power, and the light in it.
const LIGHTS: [(&str, &str, [f32; 3]); 3] = [
    (DEAD_TOKEN, LIGHT, [1.4, 1.9, 1.5]),
    (trials::PRAYER_TOKEN, "bosses/hollowbishop_vigil/candle.png", [1.9, 1.5, 0.9]),
    (trials::BOWL_TOKEN, "bosses/hollowbishop_bowl/drop.png", [1.9, 0.5, 0.6]),
];
const LIGHT: &str = "bosses/sepulcher_wisp/light.png";
pub(crate) const PALE: Color = Color::srgba(0.42, 1.0, 0.70, 0.62);
/// Seconds it is up for, when it is driven out of a grave or gets somebody.
const UP: f32 = 1.3;

/// The headstone this one is the ghost of.
pub(crate) fn stone_of(c: &CombatantView) -> Option<&str> {
    c.statuses.iter().find_map(|s| s.strip_prefix(GHOST_TOKEN))
}

/// Whoever a body is tied to: the headstone it is the ghost of, or the hero it is draining.
fn tied_to(c: &CombatantView) -> Option<&str> {
    stone_of(c).or_else(|| c.statuses.iter().find_map(|s| s.strip_prefix(trials::HOLDS_TOKEN)))
}

/// A headstone stands behind its own ghost and takes no place in the line.
pub(crate) fn behind_their_ghosts<'a>(foes: &mut Vec<&'a CombatantView>) -> HashMap<String, &'a CombatantView> {
    let ghosts: Vec<(String, String)> = foes.iter().filter_map(|c| Some((stone_of(c)?.to_string(), c.id.clone()))).collect();
    let mut behind = HashMap::new();
    foes.retain(|c| match ghosts.iter().find(|(stone, _)| *stone == c.id) {
        Some((_, ghost)) => behind.insert(ghost.clone(), *c).is_some(),
        None => true,
    });
    behind
}

pub(crate) const BEHIND: Vec3 = Vec3::new(0.75, 0.0, -1.05);

pub(crate) fn ghost_light(clock: f32, phase: f32) -> LinearRgba {
    let g = 0.55 + 0.20 * (((clock * 0.6 + phase) * TAU).sin() * 6.0).round() / 6.0;
    LinearRgba::rgb(g * 0.30, g, g * 0.62)
}

/// On a Penitent over its candle.
pub(crate) fn candle_light(clock: f32, phase: f32) -> LinearRgba {
    let g = 0.80 + 0.16 * (((clock * 1.3 + phase) * TAU).sin() * 6.0).round() / 6.0;
    LinearRgba::rgb(g, g * 0.72, g * 0.42)
}

fn lit(wa: &WorldAssets, (_, art, [r, g, b]): (&str, &'static str, [f32; 3])) -> StandardMaterial {
    StandardMaterial { emissive: LinearRgba::rgb(r, g, b), ..meld_client::hd2d::sprite_material(Color::WHITE, wa.server.load(art)) }
}

/// One of the lights going round it: which of them, and which of [`LIGHTS`].
#[derive(Component)]
pub(crate) struct GraveLight(usize, usize);

/// The picture over the boss's own canvas, and over a world unit.
const ON_IT: f32 = 24.0 / 248.0;
const ALONE: f32 = 24.0 / 32.0 / SPRITE_QUAD_HEIGHT;

/// Which of [`LIGHTS`] each place in the ring holds.
fn ring(c: &CombatantView) -> Vec<usize> {
    let many = |token: &str| c.statuses.iter().find_map(|s| s.strip_prefix(token)?.parse().ok()).unwrap_or(0);
    LIGHTS.iter().enumerate().flat_map(|(kind, l)| vec![kind; many(l.0)]).collect()
}

/// Where light `k` of `n` is, over its canvas. Half the way round is behind it.
fn light_at(k: usize, n: usize, clock: f32) -> Vec3 {
    let a = clock * 1.1 + k as f32 / n.max(1) as f32 * TAU;
    Vec3::new(0.19 * a.cos(), 0.02 + 0.06 * (a * 2.0 + k as f32).sin() + 0.03 * a.sin(), 0.13 * a.sin())
}

pub(crate) fn light_the_graves(
    mut commands: Commands,
    time: Res<Time>,
    battle: Res<BattleData>,
    wa: Option<Res<WorldAssets>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    bodies: Query<(Entity, &SpriteQuad)>,
    mut lights: Query<(Entity, &GraveLight, &mut Transform)>,
) {
    let him = battle.combatants.iter().find(|c| !c.is_player && c.hp > 0 && !ring(c).is_empty());
    let Some((him, wa)) = him.zip(wa) else {
        lights.iter().for_each(|(e, ..)| commands.entity(e).despawn());
        return;
    };
    let kinds = ring(him);
    let n = kinds.len();
    let mut there = HashSet::new();
    for (e, light, mut tf) in &mut lights {
        if kinds.get(light.0) != Some(&light.1) {
            commands.entity(e).despawn();
            continue;
        }
        there.insert(light.0);
        let at = light_at(light.0, n, time.elapsed_secs());
        tf.translation = (at.truncate() * SPRITE_QUAD_HEIGHT).extend(at.z);
        let size = tf.scale.x + (ON_IT * 1.15 - tf.scale.x) * (1.0 - (-time.delta_secs() * 4.0).exp());
        tf.scale = Vec3::splat(size);
    }
    let Some((body, _)) = bodies.iter().find(|(_, q)| q.id == him.id) else { return };
    for k in (0..n).filter(|k| !there.contains(k)) {
        commands.entity(body).with_child((
            GraveLight(k, kinds[k]),
            Mesh3d(wa.sprite_quad.clone()),
            MeshMaterial3d(mats.add(lit(&wa, LIGHTS[kinds[k]]))),
            Transform::from_xyz(0.0, 0.0, 0.12).with_scale(Vec3::splat(1e-3)),
            bevy::light::NotShadowCaster,
        ));
    }
}

/// One of the lights running from a headstone to its ghost, or from a hero to what is draining them.
#[derive(Component)]
pub(crate) struct Strand {
    ghost: String,
    k: usize,
}

const STRAND: usize = 6;

pub(crate) fn tie_the_ghosts(
    mut commands: Commands,
    time: Res<Time>,
    battle: Res<BattleData>,
    wa: Option<Res<WorldAssets>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    actors: Query<(Entity, &BattleActor, &Transform), Without<Strand>>,
    mut strands: Query<(Entity, &Strand, &mut Transform), Without<BattleActor>>,
) {
    let Some(wa) = wa else { return };
    let at: HashMap<&str, Vec3> = actors.iter().map(|(_, a, tf)| (a.id.as_str(), tf.translation)).collect();
    let tied = |ghost: &str| {
        let c = battle.view(ghost).filter(|c| c.hp > 0)?;
        let stone = battle.view(tied_to(c)?).filter(|s| s.hp > 0)?;
        Some(*at.get(stone.id.as_str())? - *at.get(ghost)?)
    };
    let mut drawn = HashSet::new();
    for (e, strand, mut tf) in &mut strands {
        let Some(off) = tied(&strand.ghost) else {
            commands.entity(e).despawn();
            continue;
        };
        drawn.insert(strand.ghost.clone());
        let u = (time.elapsed_secs() * 0.45 + strand.k as f32 / STRAND as f32).fract();
        let from = off + Vec3::Y * 0.75;
        tf.translation = from.lerp(Vec3::new(0.0, 0.85, 0.15), u) + Vec3::Y * 0.35 * (u * std::f32::consts::PI).sin();
        tf.scale = Vec3::splat(ALONE * 0.62 * (u * std::f32::consts::PI).sin().max(0.02));
    }
    for (e, actor, _) in actors.iter().filter(|(_, a, _)| !drawn.contains(&a.id) && tied(&a.id).is_some()) {
        for k in 0..STRAND {
            commands.entity(e).with_child((
                Strand { ghost: actor.id.clone(), k },
                Mesh3d(wa.sprite_quad.clone()),
                MeshMaterial3d(mats.add(lit(&wa, LIGHTS[0]))),
                Transform::from_scale(Vec3::splat(1e-3)),
                Billboard,
                bevy::light::NotShadowCaster,
            ));
        }
    }
}

pub(crate) fn is_under(c: &CombatantView) -> bool {
    c.statuses.iter().any(|s| s == UNDER_TOKEN)
}

#[derive(Default)]
pub(crate) struct Digging {
    body: Option<Entity>,
    home: Vec3,
    /// 0 standing, 1 under the ground.
    deep: f32,
    /// Where it is up out of the ground, and for how long it has been.
    up: Option<(Vec3, f32)>,
    /// The grave that is stirring, and the hero it is under.
    grave: Option<Vec3>,
    hero: Option<Vec3>,
    seen: (u32, u32),
}

/// 0..1, how much of it shows.
fn shows(age: f32) -> f32 {
    let u = (age / UP).clamp(0.0, 1.0);
    if u < 0.18 { u / 0.18 } else { 1.0 - ((u - 0.45) / 0.55).max(0.0).powi(2) }
}

/// Stones tremble over the grave it is in.
fn tremble(clock: f32, left: f32) -> f32 {
    (clock * 53.0).sin() * (0.03 + 0.05 * (1.0 - left))
}

#[allow(clippy::type_complexity)]
pub(crate) fn go_to_ground(
    time: Res<Time>,
    battle: Res<BattleData>,
    words: Res<BossWords>,
    mut fx: ResMut<BattleFx>,
    mut dig: Local<Digging>,
    mut actors: Query<(Entity, &BattleActor, &Reach, &mut Transform, Has<Walking>), Without<Dissolving>>,
) {
    let him = battle.combatants.iter().find(|c| !c.is_player && c.hp > 0 && c.statuses.iter().any(|s| s == "boss:sepulcher"));
    let Some(him) = him else {
        *dig = Digging::default();
        return;
    };
    let under = is_under(him);
    if !under && dig.deep == 0.0 {
        dig.seen = (0, 0);
        return;
    }
    let input: Option<&WordsInput> = words.input.as_ref().filter(|i| i.boss_id == him.id);
    let (dt, clock) = (time.delta_secs().min(0.05), time.elapsed_secs());
    let place = |id: Option<&String>| id.and_then(|id| actors.iter().find(|a| a.1.id == *id)).map(|a| a.3.translation);
    let (grave, hero) = (place(input.and_then(|i| i.bare.as_ref())), place(input.and_then(|i| i.marked.as_ref())));
    dig.grave = grave.or(dig.grave);
    dig.hero = hero.or(dig.hero);
    if let Some(now) = input {
        if now.driven > dig.seen.0 {
            dig.up = dig.grave.map(|g| (g + Vec3::new(-0.9, 0.0, 0.5), 0.0));
            fx.shake = fx.shake.max(0.45);
        }
        if now.rose > dig.seen.1 {
            dig.up = dig.hero.map(|h| (h + Vec3::new(0.0, 0.0, -0.9), 0.0));
            fx.shake = fx.shake.max(0.8);
        }
        dig.seen = (now.driven, now.rose);
    }
    dig.deep = if under { (dig.deep + dt / 0.9).min(1.0) } else { (dig.deep - dt / 0.35).max(0.0) };
    dig.up = dig.up.map(|(at, age)| (at, age + dt)).filter(|(_, age)| *age < UP && dig.deep >= 1.0);
    let open = input.filter(|i| i.phase == Phase::Open);
    let stirring = open.and_then(|i| i.bare.clone()).filter(|_| under);
    let left = open.map_or(1.0, |i| i.left);
    for (e, actor, reach, mut tf, walking) in &mut actors {
        if stirring.as_ref() == Some(&actor.id) {
            tf.rotation = Quat::from_rotation_z(tremble(clock, left));
        } else if actor.id == him.id {
            if dig.body != Some(e) || walking {
                (dig.body, dig.home) = (Some(e), tf.translation);
            }
            let tall = reach.0 * 1.25;
            let (at, shown) = match dig.up {
                Some((at, age)) => (at, shows(age) * 0.8),
                None => (dig.home, 1.0 - dig.deep * dig.deep),
            };
            tf.translation = Vec3::new(at.x, -tall * (1.0 - shown), at.z);
        } else if tf.rotation != Quat::IDENTITY && actor.class.is_empty() {
            tf.rotation = Quat::IDENTITY;
        }
    }
}

/// What the mockup's third move is doing at `at`: the grave stirring, how often it has been
/// driven back, how often it got somebody, and the share of the clock left.
pub(crate) fn dig_script(at: f32, answered: bool) -> (Option<usize>, u32, u32, f32) {
    let spells = [(1.8, 4.6), (5.8, 8.2), (9.3, 11.4)];
    let done = spells.iter().filter(|s| at >= s.1).count() as u32;
    let now = spells.iter().position(|s| (s.0..s.1).contains(&at));
    let left = now.map_or(1.0, |k| ((spells[k].1 - at) / (spells[k].1 - spells[k].0) * 4.0).ceil() / 4.0);
    let (driven, rose) = if answered { (done, 0) } else { (done.min(1), done.saturating_sub(1)) };
    (now, driven, rose, left)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn foe(id: &str, statuses: &[&str]) -> CombatantView {
        CombatantView {
            id: id.into(),
            name: id.into(),
            hp: 5,
            max_hp: 5,
            gauge: 0.0,
            is_player: false,
            player_id: None,
            level: 1,
            statuses: statuses.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn a_haunted_stone_gives_up_its_place_and_a_quiet_one_keeps_it() {
        let all = [foe("b", &[]), foe("s0", &[]), foe("s1", &[]), foe("g", &["trial_ghost:s0"])];
        let mut line: Vec<&CombatantView> = all.iter().collect();
        let behind = behind_their_ghosts(&mut line);
        assert_eq!(line.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["b", "s1", "g"]);
        assert_eq!(behind["g"].id, "s0");
    }

    #[test]
    fn a_light_for_every_stone_each_in_its_own_place() {
        for n in 1..=4 {
            let at: Vec<_> = (0..n).map(|k| light_at(k, n, 2.7)).collect();
            assert!((0..n).all(|a| (0..a).all(|b| at[a].distance(at[b]) > 0.05)), "{n}: two in one place");
        }
        assert_eq!(ring(&foe("b", &["trial_dead:3"])), [0, 0, 0]);
        assert_eq!(ring(&foe("b", &["trial_bowl:1", "trial_prayer:2"])), [1, 1, 2]);
    }

    #[test]
    fn it_comes_up_fast_and_goes_down_again() {
        assert_eq!((shows(0.0), shows(UP)), (0.0, 0.0));
        assert!(shows(0.3) > 0.99);
    }

    #[test]
    fn every_light_is_drawn() {
        let art = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        assert!(LIGHTS.iter().all(|l| art.join(l.1).exists()));
    }
}

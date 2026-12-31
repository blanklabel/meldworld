//! The wind-ups that end in one more creature (DG-204): a slime pulling itself in two, a fungus
//! throwing its spores into the air, and a wolf howling for another.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use bevy::prelude::*;
use meld_proto::abilities::Grows;
use meld_proto::statuses::{CALLED_TOKEN, OFF_TOKEN};

use crate::battle::{BattleActor, SpriteQuad};
use crate::battle_fx::BattleFxRoot;
use crate::sfx::{Cue, Sfx};
use crate::BattleData;

/// Dots to one wind-up, and to one puff or one ring of them.
const DOTS: usize = 48;
const TOGETHER: usize = 12;
const TEXEL: f32 = 1.0 / 32.0;
const PUFF_EVERY: f32 = 0.42;
const RING_EVERY: f32 = 0.55;
const LANDS_SECS: f32 = 0.75;
const FALLS_SECS: f32 = 0.5;

/// How far either half has pulled away from the middle when a slime comes apart, in shares of its
/// height, and how far apart the two are put down.
const PULLED: f32 = 0.32;
pub(crate) const APART: f32 = 0.6;

fn cue(by: Grows) -> Cue {
    match by {
        Grows::Split => Cue::SlimeForm,
        Grows::Spores => Cue::SporeBloom,
        Grows::Howl => Cue::Howl,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Over {
    /// Another came of it, and where that one stands from here.
    Landed(Vec3),
    Stopped,
}

struct Run {
    by: Grows,
    clock: f32,
    along: f32,
    over: Option<(Over, f32)>,
    /// Where it stands, how tall it is, and which way it is turned to be seen.
    at: Vec3,
    tall: f32,
    turned: Quat,
}

#[derive(Resource, Default)]
pub(crate) struct Growing(HashMap<String, Run>);

#[derive(Component)]
pub(crate) struct Dot {
    who: String,
    i: usize,
}

/// One of the two a slime is pulling itself into.
#[derive(Component)]
pub(crate) struct Twin {
    who: String,
    side: f32,
}

/// A dot, from the feet of whoever makes it: aside, up and towards the viewer.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Speck {
    at: Vec3,
    texels: f32,
}

fn roll(n: usize, which: usize) -> f32 {
    let mut x = (n as u32).wrapping_mul(0x9E37_79B9) ^ (which as u32).wrapping_mul(0x85EB_CA6B);
    x = (x ^ (x >> 15)).wrapping_mul(0x2C1B_3C6D);
    ((x ^ (x >> 13)) & 0xFFFF) as f32 / 65535.0
}

/// Which of a string of beats `slot` is showing, and how old it is.
fn beat(clock: f32, every: f32, slot: usize) -> Option<(usize, f32)> {
    let slots = DOTS / TOGETHER;
    let last = (clock / every) as usize;
    let n = last.checked_sub((last + slots - slot) % slots)?;
    Some((n, clock - n as f32 * every))
}

/// Thrown up hard, then left hanging and sinking.
fn thrown(n: usize, k: usize, age: f32, tall: f32) -> Speck {
    let (side, up) = (roll(n * TOGETHER + k, 1) * 2.0 - 1.0, roll(n * TOGETHER + k, 2));
    let slows = 1.0 - (-2.6 * age).exp();
    let at = Vec3::new(
        side * (0.15 + 1.25 * slows) * tall * 0.6 + 0.08 * (age * 5.0 + side * 9.0).sin(),
        tall * 0.92 + slows * (0.55 + 0.45 * up) * (1.3 + 0.8 * tall) - 0.55 * age * age,
        0.12 + 0.3 * (roll(n * TOGETHER + k, 3) - 0.5),
    );
    Speck { at, texels: (5.0 - 2.4 * age).ceil().clamp(1.0, 5.0) }
}

fn speck(by: Grows, i: usize, clock: f32, along: f32, tall: f32) -> Option<Speck> {
    let (slot, k) = (i / TOGETHER, i % TOGETHER);
    match by {
        Grows::Split => None,
        Grows::Spores => {
            let (n, age) = beat(clock, PUFF_EVERY, slot)?;
            let many = 5.0 + 8.0 * along;
            (age < 1.6 && (k as f32) < many).then(|| thrown(n, k, age, tall))
        }
        Grows::Howl => {
            let (_, age) = beat(clock, RING_EVERY, slot)?;
            let out = age / 1.15;
            let turn = PI * (0.16 + 0.68 * k as f32 / (TOGETHER - 1) as f32);
            let r = 0.35 + 1.9 * (1.0 - (1.0 - out).powi(2));
            let at = Vec3::new(turn.cos() * r, tall * 0.85 + turn.sin() * r, 0.15);
            (out < 1.0).then_some(Speck { at, texels: (5.0 * (1.0 - out)).ceil().clamp(1.0, 4.0) })
        }
    }
}

/// The last of them, `age` seconds after it ended.
fn last_speck(by: Grows, i: usize, over: Over, age: f32, tall: f32) -> Option<Speck> {
    match over {
        Over::Stopped => {
            let fell = age / FALLS_SECS;
            let from = speck(by, i, 1.6, 0.5, tall)?;
            let at = Vec3::new(from.at.x, from.at.y - 4.0 * age * age, from.at.z);
            (fell < 1.0 && at.y > 0.0).then_some(Speck { at, texels: (from.texels * (1.0 - fell)).ceil().max(1.0) })
        }
        Over::Landed(to) if by == Grows::Spores => {
            let late = 0.25 * roll(i, 4);
            let u = ((age / LANDS_SECS - late) / (1.0 - late)).clamp(0.0, 1.0);
            let from = Vec3::new((roll(i, 5) - 0.5) * tall, tall * (1.0 + 0.7 * roll(i, 6)), 0.12);
            let down = to + Vec3::new((roll(i, 7) - 0.5) * 0.7, tall * 0.6 * roll(i, 8), 0.2);
            let at = from.lerp(down, u * u) + Vec3::Y * 0.6 * (PI * u).sin();
            (u < 1.0).then_some(Speck { at, texels: 3.0 })
        }
        Over::Landed(_) => None,
    }
}

/// How far each half of a slime has pulled from the middle, and what is left of its width and height.
fn pulled(clock: f32, along: f32) -> (f32, Vec2) {
    let tug = (TAU * (1.1 * clock + 0.35 * clock * clock)).sin();
    let gone = along.powf(1.4) * PULLED;
    let size = 1.0 + (0.5_f32.cbrt() - 1.0) * along;
    (gone + 0.05 * (0.4 + along) * tug.max(0.0), Vec2::new(size * (1.0 + 0.07 * tug), size * (1.0 - 0.06 * tug)))
}

fn paint(by: Grows, i: usize) -> Color {
    match (by, i % 3) {
        (Grows::Howl, 0) => Color::srgb(1.0, 1.0, 1.0),
        (Grows::Howl, _) => Color::srgb(0.66, 0.84, 1.0),
        (_, 0) => Color::srgb(1.0, 0.97, 0.72),
        (_, 1) => Color::srgb(0.90, 0.80, 0.38),
        _ => Color::srgb(0.66, 0.84, 0.36),
    }
}

/// Follows the wind-ups themselves, so one that is knocked away or that lands is never left going.
pub(crate) fn watch_growing(
    time: Res<Time>,
    battle: Res<BattleData>,
    mut sfx: ResMut<Sfx>,
    mut growing: ResMut<Growing>,
    roots: Query<(&BattleActor, &Transform, &Children)>,
    quads: Query<&Transform, (With<SpriteQuad>, Without<BattleActor>)>,
) {
    if growing.0.is_empty() && battle.windups.is_empty() {
        return;
    }
    let stands = |id: &str| roots.iter().find(|(a, ..)| a.id == id).map(|(_, tf, _)| tf.translation);
    let held = crate::flags::battle_mockup_flag();
    for w in &battle.windups {
        let Some(by) = battle.view(&w.who).filter(|c| c.hp > 0).and_then(|c| Grows::read(&c.statuses)) else { continue };
        let Some((_, root, kids)) = roots.iter().find(|(a, ..)| a.id == w.who) else { continue };
        let Some(quad) = kids.iter().find_map(|k| quads.get(k).ok()) else { continue };
        let along = (1.0 - w.left / w.total.max(0.01)).clamp(0.0, 1.0);
        if growing.0.get(&w.who).is_none_or(|r| r.over.is_some()) {
            sfx.play(cue(by));
        }
        let clock = match growing.0.get(&w.who) {
            _ if held => w.total - w.left,
            Some(r) if r.over.is_none() => r.clock + time.delta_secs(),
            _ => 0.0,
        };
        let tall = crate::hd2d::SPRITE_QUAD_HEIGHT * quad.scale.y * root.scale.y * 0.5;
        growing.0.insert(w.who.clone(), Run { by, clock, along, over: None, at: root.translation, tall, turned: quad.rotation });
    }
    let mut landed = false;
    growing.0.retain(|who, run| {
        match &mut run.over {
            Some((_, age)) => *age += time.delta_secs(),
            None if battle.windups.iter().any(|w| w.who == *who) => {}
            None => {
                let from = |s: &String| s.strip_prefix(OFF_TOKEN).or(s.strip_prefix(CALLED_TOKEN)) == Some(who.as_str());
                let young = battle.combatants.iter().rev().find(|c| c.hp > 0 && c.statuses.iter().any(from));
                let stopped = battle.stopped.contains(who) || !battle.alive(who);
                let to = young.filter(|_| !stopped).map(|c| stands(&c.id).map_or(Vec3::X, |at| at - run.at));
                landed |= to.is_some() && run.by == Grows::Split;
                run.over = Some((to.map_or(Over::Stopped, |to| Over::Landed(run.turned.inverse() * to)), 0.0));
            }
        }
        run.over.is_none_or(|(_, age)| age < LANDS_SECS)
    });
    if landed {
        sfx.play(Cue::SlimePop);
    }
}

#[allow(clippy::type_complexity)]
pub(crate) fn draw_growing(
    mut commands: Commands,
    growing: Res<Growing>,
    (mut meshes, mut mats): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
    mut shared: Local<Option<(Handle<Mesh>, HashMap<(u8, usize), Handle<StandardMaterial>>)>>,
    roots: Query<(Entity, &BattleActor, &Children)>,
    mut quads: Query<
        (&Transform, &Mesh3d, &MeshMaterial3d<StandardMaterial>, &mut Visibility),
        (With<SpriteQuad>, Without<Twin>, Without<Dot>),
    >,
    mut dots: Query<(Entity, &Dot, &mut Transform), Without<Twin>>,
    mut twins: Query<(Entity, &Twin, &mut Transform), Without<Dot>>,
) {
    for (e, dot, mut tf) in &mut dots {
        let Some(run) = growing.0.get(&dot.who) else {
            commands.entity(e).despawn();
            continue;
        };
        let speck = match run.over {
            None => speck(run.by, dot.i, run.clock, run.along, run.tall),
            Some((over, age)) => last_speck(run.by, dot.i, over, age, run.tall),
        };
        let now = speck.map_or(Transform::from_scale(Vec3::ZERO), |s| Transform {
            translation: run.at + run.turned * s.at,
            rotation: run.turned,
            scale: Vec3::new(s.texels * TEXEL, s.texels * TEXEL, 1.0),
        });
        tf.set_if_neq(now);
    }
    for (who, run) in growing.0.iter().filter(|(who, r)| r.by != Grows::Split && !dots.iter().any(|(_, d, _)| d.who == **who)) {
        let (quad, paints) = shared.get_or_insert_with(|| (meshes.add(Rectangle::new(1.0, 1.0)), HashMap::new()));
        for i in 0..DOTS {
            let mat = paints.entry((run.by as u8, i % 3)).or_insert_with(|| {
                mats.add(StandardMaterial { base_color: paint(run.by, i), unlit: true, fog_enabled: false, cull_mode: None, ..default() })
            });
            commands.spawn((
                BattleFxRoot,
                Dot { who: who.clone(), i },
                Mesh3d(quad.clone()),
                MeshMaterial3d(mat.clone()),
                (bevy::light::NotShadowCaster, crate::hd2d::NoShadowEver),
                Transform::from_scale(Vec3::ZERO),
            ));
        }
    }
    let straining = |who: &str| growing.0.get(who).filter(|r| r.by == Grows::Split && r.over.is_none());
    for (root, actor, kids) in &roots {
        let Some(quad) = kids.iter().find(|k| quads.contains(*k)) else { continue };
        let Ok((body, mesh, mat, mut seen)) = quads.get_mut(quad) else { continue };
        let mut mine = twins.iter_mut().filter(|(_, t, _)| t.who == actor.id).peekable();
        let Some(run) = straining(&actor.id) else {
            if mine.peek().is_some() {
                mine.for_each(|(e, ..)| commands.entity(e).despawn());
                seen.set_if_neq(Visibility::Inherited);
            }
            continue;
        };
        if mine.peek().is_none() {
            commands.entity(root).with_children(|p| {
                for side in [-1.0, 1.0] {
                    p.spawn((Twin { who: actor.id.clone(), side }, mesh.clone(), mat.clone(), *body));
                }
            });
            continue;
        }
        seen.set_if_neq(Visibility::Hidden);
        let (gone, size) = pulled(run.clock, run.along);
        for (_, twin, mut tf) in mine {
            let aside = Vec3::new(twin.side * gone * run.tall, 0.0, twin.side * 0.02);
            tf.set_if_neq(Transform {
                translation: (body.translation + body.rotation * aside) * Vec3::new(1.0, size.y, 1.0),
                rotation: body.rotation,
                scale: body.scale * Vec3::new(size.x, size.y, 1.0),
            });
        }
    }
}

pub(crate) fn forget_growing(mut growing: ResMut<Growing>) {
    growing.0.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(by: Grows, clock: f32, along: f32) -> Vec<Speck> {
        (0..DOTS).filter_map(|i| speck(by, i, clock, along, 1.5)).collect()
    }

    #[test]
    fn spores_go_up_from_the_cap_and_more_of_them_each_time() {
        assert!(shown(Grows::Spores, 0.05, 0.0).iter().all(|s| s.at.y > 1.2));
        let (few, many) = (shown(Grows::Spores, 1.0, 0.1).len(), shown(Grows::Spores, 1.0, 1.0).len());
        assert!(few >= 10 && many > few, "{few} then {many}");
        let highest = |t| shown(Grows::Spores, t, 0.5).iter().map(|s| s.at.y).fold(0.0, f32::max);
        assert!(highest(0.4) > highest(0.02) + 0.5, "they never left the cap");
    }

    #[test]
    fn a_howl_goes_out_from_the_head_in_rings() {
        for t in [0.1, 0.9, 2.3] {
            let rings = shown(Grows::Howl, t, 0.5);
            assert!(!rings.is_empty() && rings.len().is_multiple_of(TOGETHER), "{} at {t}", rings.len());
            assert!(rings.iter().all(|s| s.at.y > 1.2), "a howl goes up");
        }
    }

    #[test]
    fn nothing_jumps_while_it_is_being_thrown() {
        for by in [Grows::Spores, Grows::Howl] {
            for i in 0..DOTS {
                for t in 0..600 {
                    let at = |t: i32| speck(by, i, t as f32 / 200.0, 1.0, 1.5);
                    let (Some(a), Some(b)) = (at(t), at(t + 1)) else { continue };
                    let begun_again = a.texels < b.texels;
                    assert!(begun_again || a.at.distance(b.at) < 0.12, "{by:?} {i} at {t}");
                }
            }
        }
    }

    /// The halves are drawn where the strain left them, and at the size it left them.
    #[test]
    fn a_slime_pulls_further_apart_until_it_is_two_of_half() {
        let widest = |along: f32| (0..60).map(|k| pulled(k as f32 / 20.0, along).0).fold(0.0, f32::max);
        assert!(widest(0.05) < 0.06 && widest(0.5) > widest(0.05) && widest(1.0) > widest(0.5));
        let (_, size) = pulled(0.0, 1.0);
        assert!((size.x - 0.5_f32.cbrt()).abs() < 0.01 && (size.y - 0.5_f32.cbrt()).abs() < 0.01);
        assert!(pulled(0.0, 0.0).0 < 0.03, "it is one slime when it begins");
    }

    #[test]
    fn what_is_stopped_is_gone_soon_and_spores_that_land_go_to_the_new_one() {
        for by in [Grows::Spores, Grows::Howl] {
            assert!((0..DOTS).all(|i| last_speck(by, i, Over::Stopped, FALLS_SECS, 1.5).is_none()));
        }
        let to = Vec3::new(2.5, 0.0, 0.0);
        let near = (0..DOTS).filter_map(|i| last_speck(Grows::Spores, i, Over::Landed(to), LANDS_SECS * 0.93, 1.5));
        let near: Vec<Speck> = near.collect();
        assert!(near.len() > 10 && near.iter().all(|s| s.at.distance(to) < 1.8), "{near:?}");
    }
}

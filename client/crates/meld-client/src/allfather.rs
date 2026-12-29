//! The All-Father in a fight (DG-87): the shape he has piled himself into, and the little ones
//! on their way home to him.

use std::collections::HashMap;
use std::f32::consts::PI;

use bevy::prelude::*;
use meld_client::hd2d::{CharSprite, SPRITE_QUAD_HEIGHT};
use meld_client::net::CombatantView;
use meld_proto::abilities::Form;
use meld_proto::bosses::HIDDEN;
use meld_proto::trials::{road_on, SUMMONED_TOKEN};

use crate::battle::{BattleActor, Dissolving, SpriteQuad};
use crate::sfx::{Cue, Sfx};
use crate::world_render::WorldAssets;
use crate::{BattleData, HitFx};

/// The name his little ones fight under.
pub(crate) const SLIMELING: &str = "Slimeling";
const COLOURS: [&str; 5] = ["slimeling_green", "slimeling_violet", "slimeling_red", "slimeling_blue", "slimeling_teal"];
/// `client/scripts/pour_allfather.py`.
const FRAMES: usize = 8;
const IDLE_FPS: f32 = 7.0;
/// He crowds the party: this much nearer than another boss stands.
pub(crate) const NEARER: f32 = 2.4;
/// His head above his feet, whichever shape he is in, of an ordinary boss's height.
pub(crate) const HEAD: f32 = 1.0;
/// How far out and up his badges go: wide of every shape, and over the line he speaks.
pub(crate) const SHOULDER: (f32, f32) = (2.2, 2.7);
/// His art is bright already, and a boss is lit.
pub(crate) const TINT: Color = Color::srgb(0.66, 0.65, 0.69);
/// Seconds from one shape to the heap, or from the heap to the next.
const POUR: f32 = 0.55;
/// The last of its road, where it sinks into him.
const SINK: f32 = 0.22;
/// Seconds one takes to roll off him.
const ROLL: f32 = 0.9;
/// Where his art stands on its canvas, from the middle.
const FOOT: f32 = 147.0 / 170.0 - 0.5;

pub(crate) fn is_little(c: &CombatantView) -> bool {
    !c.is_player && c.name == SLIMELING
}

fn ordinal(id: &str) -> usize {
    id.rsplit('-').next().and_then(|n| n.parse().ok()).unwrap_or(0)
}

pub(crate) fn colour_of(id: &str) -> &'static str {
    COLOURS[ordinal(id) % COLOURS.len()]
}

pub(crate) fn is_him(c: &CombatantView) -> bool {
    c.statuses.iter().any(|s| s.strip_prefix("boss:") == Some(HIDDEN))
}

fn folder(form: Form) -> Option<&'static str> {
    match form {
        Form::Heap => None,
        Form::Giant => Some("allfather_giant"),
        Form::Beast => Some("allfather_beast"),
        Form::Heads => Some("allfather_heads"),
    }
}

/// For the turn bar.
pub(crate) fn icon(wa: &WorldAssets, c: &CombatantView) -> Option<Handle<Image>> {
    let at = folder(Form::worn(&c.statuses)?).filter(|_| is_him(c))?;
    Some(wa.server.load(format!("bosses/{at}/rotations/south.png")))
}

/// How big he stands, of an ordinary boss.
fn stature(form: Form) -> f32 {
    match form {
        Form::Heap => 1.5,
        Form::Giant => 1.2,
        Form::Beast => 1.32,
        Form::Heads => 1.15,
    }
}

struct Art {
    still: Handle<Image>,
    idle: Vec<Handle<Image>>,
    attack: Vec<Handle<Image>>,
    /// Heap to this.
    change: Vec<Handle<Image>>,
}

impl Art {
    fn load(server: &AssetServer, form: Form) -> Art {
        let at = folder(form).unwrap_or(HIDDEN);
        let clip = |name: &str| (0..FRAMES).map(|f| server.load(format!("bosses/{at}/animations/{name}/south/frame_{f:03}.png"))).collect();
        let still = server.load(format!("bosses/{at}/rotations/south.png"));
        if form == Form::Heap {
            return Art { still, idle: clip("idle"), attack: vec![], change: vec![] };
        }
        Art { still, idle: clip("idle"), attack: clip("attack"), change: clip("change") }
    }
}

/// Outlives his billboard, which is spawned again whenever the roster changes.
#[derive(Resource, Default)]
pub(crate) struct Shape {
    art: HashMap<Form, Art>,
    battle: String,
    shown: Option<Form>,
    from: Option<Form>,
    /// Seconds into the change.
    pour: f32,
    hp: f32,
    clip: Option<Form>,
    clip_on: Option<Entity>,
    /// Seconds each little one has been out, and how much of its road is left, eased.
    out: HashMap<String, (f32, f32)>,
}

/// The frame of a change `t` seconds in, and how much bigger or smaller he stands. `None` when it is over.
fn pouring(from: Form, to: Form, t: f32) -> Option<(Form, usize, f32)> {
    let first = if from == Form::Heap { 0.0 } else { POUR };
    let last = if to == Form::Heap { 0.0 } else { POUR };
    let at = |u: f32| ((u * FRAMES as f32) as usize).min(FRAMES - 1);
    if t < first {
        let u = t / first;
        Some((from, FRAMES - 1 - at(u), stature(from) + (stature(Form::Heap) - stature(from)) * u))
    } else if t < first + last {
        let u = (t - first) / last;
        Some((to, at(u), stature(Form::Heap) + (stature(to) - stature(Form::Heap)) * u))
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn wear_his_shape(
    time: Res<Time>,
    battle: Res<BattleData>,
    hitfx: Res<HitFx>,
    wa: Option<Res<WorldAssets>>,
    mut sfx: ResMut<Sfx>,
    mut shape: ResMut<Shape>,
    mut actors: Query<(Entity, &BattleActor, &mut CharSprite), Without<Dissolving>>,
    mut quads: Query<(Entity, &SpriteQuad, &mut Transform), Without<BattleActor>>,
    mut natural: Local<HashMap<Entity, f32>>,
) {
    let Some((him, wa)) = battle.combatants.iter().find(|c| is_him(c)).zip(wa) else {
        if shape.shown.is_some() || !natural.is_empty() {
            *shape = Shape::default();
            natural.clear();
        }
        return;
    };
    let s = &mut *shape;
    if s.art.is_empty() {
        s.art = [Form::Heap, Form::Giant, Form::Beast, Form::Heads].map(|f| (f, Art::load(&wa.server, f))).into();
    }
    let want = Form::worn(&him.statuses).unwrap_or(Form::Heap);
    let share = him.hp as f32 / him.max_hp.max(1) as f32;
    if s.battle != battle.battle_id {
        (s.battle, s.shown, s.from, s.hp) = (battle.battle_id.clone(), Some(want), None, share);
        s.out.clear();
    }
    let dt = time.delta_secs();
    let shown = s.shown.unwrap_or(want);
    if want != shown && s.from.is_none() {
        (s.from, s.shown, s.pour) = (Some(shown), Some(want), 0.0);
        sfx.play(Cue::SlimeForm);
    }
    let shown = s.shown.unwrap_or(want);
    let step = s.from.and_then(|from| {
        let now = pouring(from, shown, s.pour);
        s.pour += dt;
        now
    });
    if step.is_none() {
        s.from = None;
    }
    s.hp += (share - s.hp) * (1.0 - (-dt * 3.0).exp());

    let t = time.elapsed_secs();
    let image = match step {
        Some((form, frame, _)) => s.art[&form].change.get(frame),
        None => {
            let idle = &s.art[&shown].idle;
            idle.get((t * IDLE_FPS) as usize % idle.len().max(1)).or(Some(&s.art[&shown].still))
        }
    };
    let image = image.filter(|i| wa.server.is_loaded(*i));
    for (e, actor, mut sprite) in &mut actors {
        if actor.id != him.id {
            continue;
        }
        if s.clip != Some(shown) || s.clip_on != Some(e) {
            (s.clip, s.clip_on) = (Some(shown), Some(e));
            let attack = s.art[&shown].attack.clone();
            sprite.frames.clips = if attack.is_empty() { default() } else { [("attack".to_string(), std::array::from_fn(|_| attack.clone()))].into() };
        }
        if step.is_some() && sprite.action.is_some() {
            sprite.action = None;
        }
        let Some(image) = image else { continue };
        if sprite.frames.clips.get("idle").is_none_or(|c| c[0].first() != Some(image)) {
            sprite.frames.clips.insert("idle".to_string(), std::array::from_fn(|_| vec![image.clone()]));
        }
    }

    let struck = hitfx.items.iter().filter(|h| h.target == him.id && h.age >= 0.0 && h.text.starts_with('-')).map(|h| h.age).fold(9.0, f32::min);
    let jolt = if step.is_some() { 0.05 * (s.pour * 21.0).sin() } else { 0.0 };
    let wobble = 0.016 * (t * 2.3).sin() + 0.075 * (-struck * 4.5).exp() * (struck * 23.0).sin() + jolt;
    let tall = step.map_or(stature(shown), |s| s.2) * (0.82 + 0.18 * s.hp);
    for (e, quad, mut tf) in &mut quads {
        if quad.id != him.id {
            continue;
        }
        let base = *natural.entry(e).or_insert(tf.scale.x);
        let size = Vec3::new(base * tall * (1.0 + wobble), base * tall * (1.0 - wobble), base * tall);
        tf.scale = size;
        tf.translation.y = SPRITE_QUAD_HEIGHT * size.y * FOOT;
    }
}

/// Where its road starts: in front of the party, or anywhere round him when he calls them all.
fn start_of(n: usize, count: usize, him: Vec3) -> Vec3 {
    if count <= 3 {
        return Vec3::new((n as f32 - 1.0) * 2.7, 0.0, him.z + 2.7);
    }
    let round = (n as f32 + 0.5) / count as f32 * 1.15 * PI - 0.075 * PI;
    him + Vec3::new(round.cos() * 6.4, 0.0, round.sin() * 3.3 - 0.2)
}

/// `left` of its road still to go, 1 to 0.
fn on_the_road(start: Vec3, him: Vec3, n: usize, left: f32) -> Vec3 {
    let feet = him + (start - him).normalize_or(Vec3::Z) * 1.6;
    let side = (start - him).normalize_or(Vec3::Z).cross(Vec3::Y);
    let sway = side * ((left * 9.0 + n as f32 * 2.0).sin() * 0.28 * (left * 4.0).min(1.0) * (4.0 * (1.0 - left)).min(1.0));
    feet.lerp(start, left) + sway
}

pub(crate) fn walk_them_home(
    time: Res<Time>,
    battle: Res<BattleData>,
    mut shape: ResMut<Shape>,
    mut actors: Query<(&BattleActor, &mut Transform), Without<Dissolving>>,
) {
    if !battle.combatants.iter().any(|c| is_little(c) && c.hp > 0) {
        if !shape.out.is_empty() {
            shape.out.clear();
        }
        return;
    }
    let Some(him) = battle.combatants.iter().find(|c| is_him(c)) else { return };
    let Some(at) = actors.iter().find(|(a, _)| a.id == him.id).map(|(_, tf)| tf.translation) else { return };
    let count = battle.combatants.iter().filter(|c| is_little(c)).map(|c| ordinal(&c.id) + 1).max().unwrap_or(1);
    let dt = time.delta_secs();
    for (actor, mut tf) in &mut actors {
        let Some(c) = battle.view(&actor.id).filter(|c| is_little(c) && c.statuses.iter().any(|s| s == SUMMONED_TOKEN)) else { continue };
        let road = road_on(&c.statuses).unwrap_or(1.0);
        let (age, left) = shape.out.entry(c.id.clone()).or_insert((0.0, 1.0));
        *age += dt;
        // The wire says whole seconds: walk on between them and never back.
        *left = left.min(*left + (road - *left) * (1.0 - (-dt * 1.6).exp()));
        let n = ordinal(&c.id);
        let start = start_of(n, count, at);
        let along = on_the_road(start, at, n, *left);
        let u = (*age / ROLL).clamp(0.0, 1.0);
        let now = if u < 1.0 { at.lerp(along, u) + Vec3::Y * (u * PI).sin() * 1.7 } else { along };
        let size = Vec3::splat(0.1 + 0.9 * (*left / SINK).clamp(0.0, 1.0));
        if tf.translation != now || tf.scale != size {
            (tf.translation, tf.scale) = (now, size);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn he_pours_through_the_heap_and_arrives_whole() {
        for from in [Form::Heap, Form::Giant, Form::Beast, Form::Heads] {
            for to in Form::SHAPES {
                if from == to {
                    continue;
                }
                let mut last = None;
                let mut t = 0.0;
                while let Some(now) = pouring(from, to, t) {
                    last = Some(now);
                    t += 1.0 / 60.0;
                }
                assert_eq!(last.map(|l| (l.0, l.1)), Some((to, FRAMES - 1)), "{from:?} to {to:?}");
                assert!(t <= 2.0 * POUR + 0.05);
            }
        }
    }

    #[test]
    fn they_end_at_his_feet_and_never_set_out_from_there() {
        let him = Vec3::new(0.0, 0.0, -4.5 + NEARER);
        for count in [3, 6] {
            for n in 0..count {
                let start = start_of(n, count, him);
                assert!(on_the_road(start, him, n, 0.0).distance(him) < 1.7);
                assert!(start.distance(him) > 2.6, "{n} of {count}");
                assert!(start.x.abs() < 7.0 && start.z < 2.4, "{n} of {count} starts at {start}");
            }
        }
    }

    #[test]
    fn every_shape_has_its_pictures() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/bosses");
        for form in Form::SHAPES {
            let at = folder(form).expect("a shape is not the heap");
            for clip in ["idle", "attack", "change"] {
                for f in 0..FRAMES {
                    let path = format!("{root}/{at}/animations/{clip}/south/frame_{f:03}.png");
                    assert!(std::path::Path::new(&path).exists(), "{path}");
                }
            }
        }
    }
}

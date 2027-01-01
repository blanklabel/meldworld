//! A boss whose fight has stages, changing its look (DG-197, DG-207). The art is
//! `client/scripts/make_*_looks.py`'s.

use bevy::prelude::*;
use std::collections::{HashMap, HashSet};

use meld_client::hd2d::{CharSprite, CharacterFrames, SPRITE_QUAD_HEIGHT};
use meld_client::net::CombatantView;
use meld_proto::bosses::remembered_as;
use meld_proto::trials::{built_on, builds, look_on, stages_of, Built, DISARMED_TOKEN, HELD_TOKEN, GRIEF_TOKEN, ROSE_TOKEN, SHOWING_TOKEN, STAGE_TOKEN, WEPT_TOKEN};

use crate::battle::{BattleActor, Dissolving, SpriteQuad};
use crate::battle_fx::BattleFx;
use crate::sfx::{Cue, Sfx};
use crate::world_render::{boss_clips, WorldAssets};
use crate::BattleData;

const FRAMES: usize = 8;
const PLATES: usize = 3;
/// Seconds a change takes, inside the breath the server gives it.
const CHANGE: f32 = 2.4;
const ROSE: &str = "bosses/briarlord_iron/rose.png";
const TEAR: &str = "bosses/weepingcolossus_rain/tear.png";
const HAND: &str = "bosses/miredrowned_teeming/hand.png";
const NO_WEAPON: &str = "bosses/ironmaw_poles/gone.png";
/// Its 24 pixels at the sprites' own 32 to a world unit.
const GROWN: f32 = 24.0 / 32.0 / SPRITE_QUAD_HEIGHT;

type Clips = Vec<(&'static str, Vec<Handle<Image>>)>;

struct Art {
    still: Handle<Image>,
    /// For a boss that has a loop drawn for standing about.
    idle: Vec<Handle<Image>>,
    clips: Clips,
    change: Vec<Handle<Image>>,
    /// The look before, with this one coming through: how it stands, and then its attack.
    showing: Vec<Handle<Image>>,
    /// For a boss that comes apart, the same with one, two and three plates on.
    plated: Vec<Worn>,
    plated_showing: Vec<Vec<Handle<Image>>>,
}

fn folder(boss: &str, look: &str) -> String {
    format!("bosses/{}_{look}", remembered_as(boss))
}

/// What it plays in a fight.
fn moves_of(boss: &str) -> impl Iterator<Item = &'static str> {
    boss_clips(boss).iter().map(|c| c.0).filter(|c| !["walk", "idle"].contains(c))
}

fn stands_about(boss: &str) -> bool {
    boss_clips(boss).iter().any(|c| c.0 == "idle")
}

/// As it starts to change, and as the last of it goes.
fn sounds(look: Option<&str>) -> [Cue; 2] {
    match look {
        Some("bone") => [Cue::StoneCrack, Cue::StoneShatter],
        Some("rain") => [Cue::Bubbles, Cue::Wave],
        Some("wisp") => [Cue::CryptGrind, Cue::GraveMoan],
        Some("clay") => [Cue::StoneSettle, Cue::StoneCrack],
        Some("smoke") => [Cue::ShadeTear, Cue::Howl],
        Some("ember") => [Cue::FireOut, Cue::Howl],
        Some("vigil") => [Cue::Hush, Cue::HushLift],
        Some("bowl") => [Cue::Goblet, Cue::Gulp],
        Some("teeming") => [Cue::Bubbles, Cue::Wave],
        Some("under") => [Cue::Wave, Cue::Bubbles],
        Some("poles") => [Cue::PlatesLock, Cue::PlatesClang],
        Some("mane") => [Cue::FireFlare, Cue::JawsStrain],
        Some("bare") => [Cue::PlatesLock, Cue::PlatesFall],
        Some("welded") => [Cue::FireWhoosh, Cue::PlatesClang],
        Some("unlit") => [Cue::FireWhoosh, Cue::FireOut],
        Some("cloaked") => [Cue::FireBurst, Cue::FireWhoosh],
        Some("candlelit") => [Cue::FireFlare, Cue::Coins],
        Some("flushed") => [Cue::Gulp, Cue::Bubbles],
        Some("porcelain") => [Cue::PlatesLock, Cue::PlateHit],
        Some("starving") => [Cue::StoneShatter, Cue::Howl],
        Some("signalled") => [Cue::SignalBell, Cue::FireBurst],
        Some("overgrown") => [Cue::PodSplit, Cue::SporeBloom],
        Some("feasting") => [Cue::Goblet, Cue::Gulp],
        Some("sanded") => [Cue::StoneCrack, Cue::Tick],
        Some("noon") => [Cue::SignalBell, Cue::MomentPass],
        Some("undone") => [Cue::Rewind, Cue::Howl],
        Some("budding" | "swarming") => [Cue::PodSplit, Cue::SporeBloom],
        Some("blooming") => [Cue::SporeBloom, Cue::PodSplit],
        Some("stoked") => [Cue::CogWind, Cue::FireBurst],
        Some("cold") => [Cue::FireOut, Cue::CogSnap],
        Some("risen") => [Cue::StoneCrack, Cue::StoneShatter],
        Some("drawing") => [Cue::BreathIn, Cue::FireBurst],
        Some("gilt") => [Cue::StoneCrack, Cue::SongSwell],
        Some("white") => [Cue::StoneShatter, Cue::SongSwell],
        Some("bright") => [Cue::StoneCrack, Cue::CrackWide],
        _ => [Cue::PlatesLock, Cue::PlatesClang],
    }
}

impl Art {
    fn load(server: &AssetServer, boss: &str, look: &str) -> Art {
        let at = folder(boss, look);
        let clip = |name: &str, n: usize| (0..n).map(|f| server.load(format!("{at}/animations/{name}/south/frame_{f:03}.png"))).collect();
        let worn = |n: usize, name: &str, frames: usize| {
            (0..frames).map(|f| server.load(format!("{at}/worn{n}/animations/{name}/south/frame_{f:03}.png"))).collect::<Vec<_>>()
        };
        let plated = |n: usize| {
            (server.load(format!("{at}/worn{n}/rotations/south.png")), moves_of(boss).map(|name| (name, worn(n, name, FRAMES))).collect())
        };
        let plates = if builds(boss) == Some(Built::Plates) { PLATES } else { 0 };
        let last = stages_of(boss).last().and_then(|s| s.look) == Some(look);
        Art {
            still: server.load(format!("{at}/rotations/south.png")),
            idle: if stands_about(boss) { clip("idle", FRAMES) } else { vec![] },
            clips: moves_of(boss).map(|name| (name, clip(name, FRAMES))).collect(),
            change: clip("change", FRAMES),
            showing: clip("showing", FRAMES + 1),
            plated: (1..=plates).map(plated).collect(),
            plated_showing: (1..=plates).filter(|_| last).map(|n| worn(n, "showing", FRAMES + 1)).collect(),
        }
    }
}

type Worn = (Handle<Image>, Clips);

/// Outlives the body on screen, which is spawned again whenever the roster changes.
#[derive(Resource, Default)]
pub(crate) struct Changing {
    battle: String,
    boss: String,
    art: HashMap<&'static str, Art>,
    look: Option<String>,
    /// Seconds into the change, while there is one.
    t: Option<f32>,
    struck: bool,
}

pub(crate) fn boss_of(c: &CombatantView) -> Option<&str> {
    c.statuses.iter().find_map(|s| s.strip_prefix("boss:"))
}

fn changes(c: &CombatantView) -> bool {
    c.statuses.iter().any(|s| s.starts_with(STAGE_TOKEN))
}

pub(crate) fn icon(wa: &WorldAssets, c: &CombatantView) -> Option<Handle<Image>> {
    let look = look_on(&c.statuses)?;
    Some(wa.server.load(format!("{}/rotations/south.png", folder(boss_of(c)?, look))))
}

fn coming(boss: &str, look: Option<&str>) -> Option<&'static str> {
    stages_of(boss).skip_while(|s| s.look != look).nth(1)?.look
}

fn worn(art: &HashMap<&'static str, Art>, own: &CharacterFrames, boss: &str, look: Option<&str>, showing: bool, plates: usize) -> Worn {
    let (mut still, mut clips) = match look.and_then(|l| art.get(l)) {
        Some(a) => plates.checked_sub(1).and_then(|n| a.plated.get(n)).cloned().unwrap_or_else(|| (a.still.clone(), a.clips.clone())),
        None => {
            let own_clip = |name| Some((name, own.clips.get(name)?[0].clone()));
            (own.idle[0].clone(), moves_of(boss).filter_map(own_clip).collect())
        }
    };
    let next = coming(boss, look).filter(|_| showing).and_then(|n| art.get(n));
    let on_him = |a: &'_ Art| plates.checked_sub(1).and_then(|n| a.plated_showing.get(n)).unwrap_or(&a.showing).clone();
    if let Some((first, rest)) = next.map(on_him).as_deref().and_then(<[_]>::split_first) {
        still = first.clone();
        clips.iter_mut().filter(|c| c.0 == "attack").for_each(|c| c.1 = rest.to_vec());
    }
    (still, clips)
}

/// Its loop outranks its still, so a change that left the loop alone would not be seen.
fn standing(art: &HashMap<&'static str, Art>, own: &CharacterFrames, look: Option<&str>, held: Option<&Handle<Image>>) -> Vec<Handle<Image>> {
    match (held, look) {
        (Some(one), _) => vec![one.clone()],
        (None, Some(l)) => art.get(l).map(|a| a.idle.clone()).unwrap_or_default(),
        (None, None) => own.clips.get("idle").map(|c| c[0].clone()).unwrap_or_default(),
    }
}

pub(crate) fn wear_the_look(
    time: Res<Time>,
    battle: Res<BattleData>,
    wa: Option<Res<WorldAssets>>,
    mut sfx: ResMut<Sfx>,
    mut fx: ResMut<BattleFx>,
    mut now: ResMut<Changing>,
    mut rings: ResMut<crate::worm::Rings>,
    mut images: ResMut<Assets<Image>>,
    mut actors: Query<(&BattleActor, &mut CharSprite), Without<Dissolving>>,
    mut quads: Query<(&SpriteQuad, &mut Transform), Without<BattleActor>>,
) {
    let Some((him, wa)) = battle.combatants.iter().find(|c| changes(c)).zip(wa) else {
        if !now.boss.is_empty() {
            *now = Changing::default();
        }
        return;
    };
    let Some(boss) = boss_of(him) else { return };
    let want = look_on(&him.statuses);
    let s = &mut *now;
    if s.battle != battle.battle_id || s.boss != boss {
        *s = Changing { battle: battle.battle_id.clone(), boss: boss.into(), look: want.map(str::to_string), ..default() };
        s.art = stages_of(boss).filter_map(|g| g.look).map(|l| (l, Art::load(&wa.server, boss, l))).collect();
    }
    if s.look.as_deref() != want {
        s.look = want.map(str::to_string);
        (s.t, s.struck) = (Some(0.0), false);
        sfx.play(sounds(want)[0]);
        fx.shake = fx.shake.max(0.35);
    }
    let mut frame = None;
    if let Some(t) = s.t {
        frame = want.and_then(|l| s.art.get(l)).map(|a| a.change[((t / CHANGE * FRAMES as f32) as usize).min(FRAMES - 1)].clone());
        s.t = Some(t + time.delta_secs()).filter(|t| *t < CHANGE);
        if !s.struck && t > CHANGE * 0.8 {
            s.struck = true;
            sfx.play(sounds(want)[1]);
            fx.shake = fx.shake.max(0.6);
        }
    }
    let showing = him.statuses.iter().any(|x| x == SHOWING_TOKEN);
    let Some(own) = wa.boss_frames(boss) else { return };
    let (mut still, mut clips) = worn(&s.art, &own, boss, want, showing, built_on(&him.statuses));
    if let Some((shadow, strikes)) = crate::gloam::hidden(&wa.server, him) {
        still = shadow;
        clips.iter_mut().for_each(|c| c.1 = strikes.clone());
    }
    if builds(boss) == Some(Built::Heat) && frame.is_none() {
        let sinks = s.art.get("risen").map(|a| a.change.as_slice());
        crate::worm::heated(&mut rings, &wa.server, &mut images, him, sinks, &mut still, &mut clips);
    }
    let turning = frame.is_some();
    if stands_about(boss) {
        clips.push(("idle", standing(&s.art, &own, want, frame.as_ref().or(showing.then_some(&still)))));
    }
    let still = frame.unwrap_or(still);
    for (actor, mut sprite) in &mut actors {
        if actor.id != him.id {
            continue;
        }
        if turning && sprite.action.is_some() {
            sprite.action = None;
        }
        let ready = |i: &Handle<Image>| wa.server.is_loaded(i) || i.path().is_none() && images.contains(i);
        if sprite.frames.idle[0] != still && ready(&still) {
            sprite.frames.idle = std::array::from_fn(|_| still.clone());
        }
        for (name, clip) in &clips {
            let has = sprite.frames.clips.get(*name).and_then(|c| c[0].first());
            if has != clip.first() && !clip.is_empty() && clip.iter().all(ready) {
                sprite.frames.clips.insert((*name).into(), std::array::from_fn(|_| clip.clone()));
            }
        }
    }
    if let Some(t) = s.t {
        for (quad, mut tf) in &mut quads {
            if quad.id == him.id {
                tf.translation.x += 0.05 * (t * 47.0).sin() * (1.0 - t / CHANGE);
            }
        }
    }
}

/// What a boss leaves on a hero, drawn beside them: a rose, a tear for one it grieves for, the shape
/// of the weapon it took, or the hand that has their leg.
#[derive(Component)]
pub(crate) struct Left {
    on: String,
    token: &'static str,
    foot: f32,
}

/// With where it stands: a rose at their feet, and a tear by their head, clear of the command wheel.
const LEAVES: &[(&str, &str, Cue, Vec2)] =
    &[
        (ROSE_TOKEN, ROSE, Cue::PlateHit, Vec2::new(-0.72, 0.0)),
        (WEPT_TOKEN, TEAR, Cue::WaterDrop, Vec2::new(0.62, 0.95)),
        (DISARMED_TOKEN, NO_WEAPON, Cue::JawsStrain, Vec2::new(0.52, 1.30)),
        (HELD_TOKEN, HAND, Cue::Bubbles, Vec2::new(0.12, -0.04)),
    ];

/// Lit from inside, or it is brown in the dark.
fn golden(wa: &WorldAssets, picture: &'static str) -> StandardMaterial {
    StandardMaterial { emissive: LinearRgba::rgb(1.6, 1.5, 1.3), ..meld_client::hd2d::sprite_material(Color::WHITE, wa.server.load(picture)) }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn grow_what_it_left(
    mut commands: Commands,
    time: Res<Time>,
    battle: Res<BattleData>,
    wa: Option<Res<WorldAssets>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut sfx: ResMut<Sfx>,
    actors: Query<(Entity, &BattleActor)>,
    mut left: Query<(Entity, &Left, &mut Transform)>,
) {
    let Some(wa) = wa else { return };
    let wears = |id: &str, token: &str| battle.view(id).is_some_and(|c| c.hp > 0 && c.statuses.iter().any(|s| s == token));
    let mut grown = HashSet::new();
    for (e, it, mut tf) in &mut left {
        if !wears(&it.on, it.token) {
            commands.entity(e).despawn();
            continue;
        }
        grown.insert((it.on.clone(), it.token));
        let size = tf.scale.x + (GROWN - tf.scale.x) * (1.0 - (-time.delta_secs() * 5.0).exp());
        if (size - tf.scale.x).abs() > 1e-4 {
            tf.scale = Vec3::splat(size);
            tf.translation.y = it.foot + size * SPRITE_QUAD_HEIGHT * 0.5;
        }
    }
    for &(token, picture, cue, at) in LEAVES {
        for (e, actor) in actors.iter().filter(|(_, a)| wears(&a.id, token) && !grown.contains(&(a.id.clone(), token))) {
            sfx.play(cue);
            let mat = mats.add(match picture {
                TEAR | NO_WEAPON | HAND => golden(&wa, picture),
                _ => meld_client::hd2d::sprite_material(Color::WHITE, wa.server.load(picture)),
            });
            commands.entity(e).with_children(|p| {
                p.spawn((
                    Left { on: actor.id.clone(), token, foot: at.y },
                    Mesh3d(wa.sprite_quad.clone()),
                    MeshMaterial3d(mat),
                    Transform::from_xyz(at.x, at.y, 0.1).with_scale(Vec3::splat(0.05)),
                    meld_client::hd2d::Billboard,
                ));
            });
        }
    }
}

/// One of the tears running down a grieving boss: as many as it has heroes to weep for.
#[derive(Component)]
pub(crate) struct Tear(usize);

/// Its eyes, and how far down a tear runs, over the whole canvas its art stands on.
const EYES: [Vec2; 2] = [Vec2::new(-0.026, 0.150), Vec2::new(0.028, 0.150)];
const RUNS: f32 = 0.36;
/// The tear's picture over its own.
const ON_IT: f32 = 24.0 / 248.0;

fn griefs(c: &CombatantView) -> usize {
    c.statuses.iter().find_map(|s| s.strip_prefix(GRIEF_TOKEN)?.parse().ok()).unwrap_or(0)
}

/// Where tear `k` of `n` is, and how large. It wells up, and then it runs.
fn tear_at(k: usize, n: usize, clock: f32) -> (Vec2, f32) {
    let u = (clock / 1.9 + k as f32 / n.max(1) as f32).fract();
    let size = (u / 0.25).min(1.0) * ((1.0 - u) / 0.12).min(1.0);
    let ran = ((u - 0.25) / 0.75).max(0.0);
    (EYES[k % 2] - Vec2::Y * RUNS * ran * ran, size)
}

pub(crate) fn shed_tears(
    mut commands: Commands,
    time: Res<Time>,
    battle: Res<BattleData>,
    wa: Option<Res<WorldAssets>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    bodies: Query<(Entity, &SpriteQuad)>,
    mut tears: Query<(Entity, &Tear, &mut Transform)>,
) {
    let him = battle.combatants.iter().find(|c| !c.is_player && c.hp > 0 && griefs(c) > 0);
    let Some((him, wa)) = him.zip(wa) else {
        tears.iter().for_each(|(e, ..)| commands.entity(e).despawn());
        return;
    };
    let n = griefs(him);
    let mut shed = HashSet::new();
    for (e, tear, mut tf) in &mut tears {
        if tear.0 >= n {
            commands.entity(e).despawn();
            continue;
        }
        shed.insert(tear.0);
        let (at, size) = tear_at(tear.0, n, time.elapsed_secs());
        tf.translation = (at * SPRITE_QUAD_HEIGHT).extend(tf.translation.z);
        tf.scale = Vec3::splat((ON_IT * size).max(1e-3));
    }
    let Some((body, _)) = bodies.iter().find(|(_, q)| q.id == him.id) else { return };
    for k in (0..n).filter(|k| !shed.contains(k)) {
        let mat = mats.add(golden(&wa, TEAR));
        commands.entity(body).with_child((
            Tear(k),
            Mesh3d(wa.sprite_quad.clone()),
            MeshMaterial3d(mat),
            Transform::from_xyz(0.0, 0.0, 0.12).with_scale(Vec3::splat(1e-3)),
            bevy::light::NotShadowCaster,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use meld_proto::bosses::BRIAR_RETURNED;

    #[test]
    fn every_look_has_its_art() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let staged = |boss: &&str| stages_of(boss).next().is_some();
        for (boss, look) in meld_proto::bosses::keys().filter(staged).flat_map(|b| stages_of(b).filter_map(move |s| Some((b, s.look?)))) {
            let at = root.join(folder(boss, look));
            assert!(at.join("rotations/south.png").exists(), "{look}");
            for (clip, n) in moves_of(boss).map(|c| (c, FRAMES)).chain([("change", FRAMES), ("showing", FRAMES + 1)]).chain(stands_about(boss).then_some(("idle", FRAMES))) {
                let drawn = std::fs::read_dir(at.join(format!("animations/{clip}/south"))).unwrap().count();
                assert_eq!(drawn, n, "{look} {clip}");
            }
        }
        assert!(LEAVES.iter().all(|l| root.join(l.1).exists()));
        for n in 1..=PLATES {
            let drawn = std::fs::read_dir(root.join(format!("bosses/rustfang_welded/worn{n}/animations/showing/south"))).unwrap().count();
            assert_eq!(drawn, FRAMES + 1, "{n} plates");
        }
    }

    #[test]
    fn a_boss_that_stands_about_does_it_in_the_look_it_has() {
        let one = |n: u128| Handle::<Image>::Uuid(bevy::asset::uuid::Uuid::from_u128(n), std::marker::PhantomData);
        let art = Art { still: one(1), idle: vec![one(2), one(3)], clips: vec![], change: vec![], showing: vec![], plated: vec![], plated_showing: vec![] };
        let art = HashMap::from([("cold", art)]);
        let own = CharacterFrames {
            idle: std::array::from_fn(|_| one(4)),
            walk: std::array::from_fn(|_| vec![]),
            clips: HashMap::from([("idle".to_string(), std::array::from_fn(|_| vec![one(5)]))]),
            glow: None,
            dyed: None,
            coat: None,
        };
        assert_eq!(standing(&art, &own, None, None), [one(5)]);
        assert_eq!(standing(&art, &own, Some("cold"), None), [one(2), one(3)]);
        assert_eq!(standing(&art, &own, Some("cold"), Some(&one(9))), [one(9)], "partway through a change");
        assert!(stands_about("termina") && !stands_about("pyrewarden"));
    }

    #[test]
    fn a_tear_for_each_of_them_at_its_own_place() {
        for n in 1..=4 {
            let at: Vec<_> = (0..n).map(|k| tear_at(k, n, 3.3)).collect();
            assert!((1..n).all(|k| at[k] != at[0]), "{n}: two in one place");
        }
        for clock in 0..200 {
            let (at, size) = tear_at(1, 3, clock as f32 * 0.05);
            assert!((0.0..=1.0).contains(&size) && at.y <= EYES[0].y && at.y >= EYES[0].y - RUNS);
        }
    }

    #[test]
    fn the_next_look_is_the_one_that_comes_through() {
        assert_eq!(coming(BRIAR_RETURNED, None), Some("iron"));
        assert_eq!(coming(BRIAR_RETURNED, Some("iron")), Some("bone"));
        assert_eq!(coming(BRIAR_RETURNED, Some("bone")), None);
        assert_eq!(coming("briarlord", None), None, "the garden's has no other look");
    }
}

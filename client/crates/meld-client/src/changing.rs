//! A boss whose fight has stages, changing its look (DG-197). The art is
//! `client/scripts/make_briarlord_looks.py`'s.

use bevy::prelude::*;
use std::collections::{HashMap, HashSet};

use meld_client::hd2d::{CharSprite, CharacterFrames, SPRITE_QUAD_HEIGHT};
use meld_client::net::CombatantView;
use meld_proto::bosses::remembered_as;
use meld_proto::trials::{look_on, stages_of, ROSE_TOKEN, SHOWING_TOKEN, STAGE_TOKEN};

use crate::battle::{BattleActor, Dissolving, SpriteQuad};
use crate::battle_fx::BattleFx;
use crate::sfx::{Cue, Sfx};
use crate::world_render::WorldAssets;
use crate::BattleData;

const FRAMES: usize = 8;
/// Seconds a change takes, inside the breath the server gives it.
const CHANGE: f32 = 2.4;
const ROSE: &str = "bosses/briarlord_iron/rose.png";
/// Its 24 pixels at the sprites' own 32 to a world unit.
const GROWN: f32 = 24.0 / 32.0 / SPRITE_QUAD_HEIGHT;

struct Art {
    still: Handle<Image>,
    attack: Vec<Handle<Image>>,
    change: Vec<Handle<Image>>,
    /// The look before, with this one coming through: how it stands, and then its attack.
    showing: Vec<Handle<Image>>,
}

fn folder(boss: &str, look: &str) -> String {
    format!("bosses/{}_{look}", remembered_as(boss))
}

impl Art {
    fn load(server: &AssetServer, boss: &str, look: &str) -> Art {
        let at = folder(boss, look);
        let clip = |name: &str, n: usize| (0..n).map(|f| server.load(format!("{at}/animations/{name}/south/frame_{f:03}.png"))).collect();
        Art {
            still: server.load(format!("{at}/rotations/south.png")),
            attack: clip("attack", FRAMES),
            change: clip("change", FRAMES),
            showing: clip("showing", FRAMES + 1),
        }
    }
}

type Worn = (Handle<Image>, Vec<Handle<Image>>);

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

fn worn(art: &HashMap<&'static str, Art>, own: &CharacterFrames, boss: &str, look: Option<&str>, showing: bool) -> Worn {
    let next = coming(boss, look).filter(|_| showing).and_then(|n| art.get(n));
    if let Some((first, rest)) = next.and_then(|a| a.showing.split_first()) {
        return (first.clone(), rest.to_vec());
    }
    match look.and_then(|l| art.get(l)) {
        Some(a) => (a.still.clone(), a.attack.clone()),
        None => (own.idle[0].clone(), own.clips.get("attack").map(|c| c[0].clone()).unwrap_or_default()),
    }
}

pub(crate) fn wear_the_look(
    time: Res<Time>,
    battle: Res<BattleData>,
    wa: Option<Res<WorldAssets>>,
    mut sfx: ResMut<Sfx>,
    mut fx: ResMut<BattleFx>,
    mut now: ResMut<Changing>,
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
        sfx.play(if want == Some("bone") { Cue::StoneCrack } else { Cue::PlatesLock });
        fx.shake = fx.shake.max(0.35);
    }
    let mut frame = None;
    if let Some(t) = s.t {
        frame = want.and_then(|l| s.art.get(l)).map(|a| a.change[((t / CHANGE * FRAMES as f32) as usize).min(FRAMES - 1)].clone());
        s.t = Some(t + time.delta_secs()).filter(|t| *t < CHANGE);
        if !s.struck && t > CHANGE * 0.8 {
            s.struck = true;
            sfx.play(if want == Some("bone") { Cue::StoneShatter } else { Cue::PlatesClang });
            fx.shake = fx.shake.max(0.6);
        }
    }
    let showing = him.statuses.iter().any(|x| x == SHOWING_TOKEN);
    let Some(own) = wa.boss_frames(boss) else { return };
    let (still, attack) = worn(&s.art, &own, boss, want, showing);
    let turning = frame.is_some();
    let still = frame.unwrap_or(still);
    for (actor, mut sprite) in &mut actors {
        if actor.id != him.id {
            continue;
        }
        if turning && sprite.action.is_some() {
            sprite.action = None;
        }
        let ready = |i: &Handle<Image>| wa.server.is_loaded(i);
        if sprite.frames.idle[0] != still && ready(&still) {
            sprite.frames.idle = std::array::from_fn(|_| still.clone());
        }
        let has = sprite.frames.clips.get("attack").and_then(|c| c[0].first());
        if has != attack.first() && attack.iter().all(ready) {
            sprite.frames.clips.insert("attack".into(), std::array::from_fn(|_| attack.clone()));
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

#[derive(Component)]
pub(crate) struct Rose(String);

#[allow(clippy::too_many_arguments)]
pub(crate) fn grow_roses(
    mut commands: Commands,
    time: Res<Time>,
    battle: Res<BattleData>,
    wa: Option<Res<WorldAssets>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut sfx: ResMut<Sfx>,
    actors: Query<(Entity, &BattleActor)>,
    mut roses: Query<(Entity, &Rose, &mut Transform)>,
) {
    let Some(wa) = wa else { return };
    let wears = |id: &str| battle.view(id).is_some_and(|c| c.hp > 0 && c.statuses.iter().any(|s| s == ROSE_TOKEN));
    let mut grown = HashSet::new();
    for (e, rose, mut tf) in &mut roses {
        if !wears(&rose.0) {
            commands.entity(e).despawn();
            continue;
        }
        grown.insert(rose.0.clone());
        let size = tf.scale.x + (GROWN - tf.scale.x) * (1.0 - (-time.delta_secs() * 5.0).exp());
        if (size - tf.scale.x).abs() > 1e-4 {
            tf.scale = Vec3::splat(size);
            tf.translation.y = size * SPRITE_QUAD_HEIGHT * 0.5;
        }
    }
    for (e, actor) in actors.iter().filter(|(_, a)| wears(&a.id) && !grown.contains(&a.id)) {
        sfx.play(Cue::PlateHit);
        let mat = mats.add(meld_client::hd2d::sprite_material(Color::WHITE, wa.server.load(ROSE)));
        commands.entity(e).with_children(|p| {
            p.spawn((
                Rose(actor.id.clone()),
                Mesh3d(wa.sprite_quad.clone()),
                MeshMaterial3d(mat),
                Transform::from_xyz(-0.72, 0.0, 0.1).with_scale(Vec3::splat(0.05)),
                meld_client::hd2d::Billboard,
            ));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use meld_proto::bosses::BRIAR_RETURNED;

    #[test]
    fn every_look_has_its_art() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        for look in stages_of(BRIAR_RETURNED).filter_map(|s| s.look) {
            let at = root.join(folder(BRIAR_RETURNED, look));
            assert!(at.join("rotations/south.png").exists(), "{look}");
            for (clip, n) in [("attack", FRAMES), ("change", FRAMES), ("showing", FRAMES + 1)] {
                let drawn = std::fs::read_dir(at.join(format!("animations/{clip}/south"))).unwrap().count();
                assert_eq!(drawn, n, "{look} {clip}");
            }
        }
        assert!(root.join(ROSE).exists());
    }

    #[test]
    fn the_next_look_is_the_one_that_comes_through() {
        assert_eq!(coming(BRIAR_RETURNED, None), Some("iron"));
        assert_eq!(coming(BRIAR_RETURNED, Some("iron")), Some("bone"));
        assert_eq!(coming(BRIAR_RETURNED, Some("bone")), None);
        assert_eq!(coming("briarlord", None), None, "the garden's has no other look");
    }
}

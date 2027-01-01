//! Slake's table (EB-4): a dish in front of whoever it was laid for, and by each hero what they have
//! had of him. The art is `client/scripts/make_slake_looks.py`'s.

use bevy::prelude::*;
use std::collections::HashMap;

use meld_client::hd2d::{Billboard, CharacterFrames, SPRITE_QUAD_HEIGHT};
use meld_client::net::CombatantView;
use meld_proto::trials::{bill_on, DISHES, FOR_TOKEN};

use crate::battle::{BattleActor, Dissolving};
use crate::world_render::WorldAssets;
use crate::BattleData;

pub(crate) const SIZE: f32 = 1.3;
/// World units from the hero toward whoever had it laid.
const AHEAD: f32 = 2.0;
/// To one side, or the hero stands in front of it.
const ASIDE: f32 = 0.75;
const APART: f32 = 0.95;
const UP: f32 = 0.45;
const BILL: f32 = 24.0 / 32.0 / SPRITE_QUAD_HEIGHT * 0.95;

pub(crate) fn is_dish(c: &CombatantView) -> bool {
    !c.is_player && DISHES.contains(&c.name.as_str())
}

pub(crate) fn frames(assets: &AssetServer, name: &str) -> CharacterFrames {
    let still: Handle<Image> = assets.load(format!("bosses/slake/{}.png", name.to_lowercase()));
    CharacterFrames {
        idle: std::array::from_fn(|_| still.clone()),
        walk: std::array::from_fn(|_| Vec::new()),
        clips: HashMap::new(),
        glow: None,
        dyed: None,
        coat: None,
    }
}

fn whose(c: &CombatantView) -> Option<&str> {
    c.statuses.iter().find_map(|s| s.strip_prefix(FOR_TOKEN)).filter(|_| is_dish(c))
}

/// Dish `k` of the `n` in front of one hero.
fn place(hero: Vec3, him: Vec3, k: usize, n: usize) -> Vec3 {
    let way = (him - hero).with_y(0.0).try_normalize().unwrap_or(Vec3::NEG_Z);
    let side = Vec3::new(-way.z, 0.0, way.x);
    hero + way * AHEAD + side * (ASIDE + APART * (k as f32 - (n as f32 - 1.0) * 0.5))
}

pub(crate) fn set_the_table(
    time: Res<Time>,
    battle: Res<BattleData>,
    mut ages: Local<HashMap<String, f32>>,
    mut actors: Query<(&BattleActor, &mut Transform), Without<Dissolving>>,
) {
    let laid: Vec<(&str, &str)> = battle.combatants.iter().filter(|c| c.hp > 0).filter_map(|c| Some((c.id.as_str(), whose(c)?))).collect();
    ages.retain(|id, _| laid.iter().any(|(d, _)| d == id));
    if laid.is_empty() {
        return;
    }
    let at: HashMap<String, Vec3> = actors.iter().map(|(a, tf)| (a.id.clone(), tf.translation)).collect();
    let him = battle.combatants.iter().find(|c| c.statuses.iter().any(|s| s.starts_with("boss:"))).and_then(|c| at.get(&c.id));
    let Some(him) = him else { return };
    for (actor, mut tf) in &mut actors {
        let Some((_, hero)) = laid.iter().find(|(d, _)| *d == actor.id) else { continue };
        let Some(stands) = at.get(*hero) else { continue };
        let theirs: Vec<&str> = laid.iter().filter(|(_, h)| h == hero).map(|(d, _)| *d).collect();
        let k = theirs.iter().position(|d| *d == actor.id).unwrap_or(0);
        let age = ages.entry(actor.id.clone()).or_default();
        *age += time.delta_secs();
        let u = (*age / UP).min(1.0) - 1.0;
        let size = Vec3::splat((1.0 + 2.7 * u * u * u + 1.7 * u * u).max(0.05));
        let to = place(*stands, *him, k, theirs.len());
        if tf.translation != to || tf.scale != size {
            (tf.translation, tf.scale) = (to, size);
        }
    }
}

/// What a hero has had, beside their head until he has been paid for it.
#[derive(Component)]
pub(crate) struct Had(String, u32);

pub(crate) fn hand_round_the_bill(
    mut commands: Commands,
    battle: Res<BattleData>,
    wa: Option<Res<WorldAssets>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    actors: Query<(Entity, &BattleActor), Without<Dissolving>>,
    bills: Query<(Entity, &Had)>,
) {
    let Some(wa) = wa else { return };
    let owes = |id: &str| battle.view(id).filter(|c| c.is_player && c.hp > 0).map_or(0, |c| bill_on(&c.statuses).min(3) as u32);
    for (e, _) in bills.iter().filter(|(_, b)| owes(&b.0) != b.1) {
        commands.entity(e).despawn();
    }
    for (e, actor) in &actors {
        let n = owes(&actor.id);
        if n == 0 || bills.iter().any(|(_, b)| b.0 == actor.id && b.1 == n) {
            continue;
        }
        let art: Handle<Image> = wa.server.load(format!("bosses/slake/bill_{n}.png"));
        commands.entity(e).with_child((
            Had(actor.id.clone(), n),
            Mesh3d(wa.sprite_quad.clone()),
            MeshMaterial3d(mats.add(StandardMaterial { emissive: LinearRgba::rgb(0.5, 0.47, 0.4), ..meld_client::hd2d::sprite_material(Color::WHITE, art) })),
            Transform::from_xyz(0.62, 1.75, 0.12).with_scale(Vec3::splat(BILL)),
            Billboard,
            bevy::light::NotShadowCaster,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dish_stands_between_him_and_whoever_it_is_for() {
        let (hero, him) = (Vec3::new(2.7, 0.0, 3.0), Vec3::new(0.0, 0.0, -4.0));
        let one = place(hero, him, 0, 1);
        assert!(one.distance(him) < hero.distance(him) && one.distance(hero) < 2.3);
        let (a, b) = (place(hero, him, 0, 2), place(hero, him, 1, 2));
        assert!(a.distance(b) > 0.9 && ((a + b) * 0.5).distance(one) < 1e-3);
    }

    #[test]
    fn every_dish_and_every_bill_is_drawn() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/bosses/slake");
        for name in DISHES.map(str::to_lowercase).into_iter().chain((1..=3).map(|n| format!("bill_{n}"))) {
            assert!(dir.join(format!("{name}.png")).is_file(), "{name}");
        }
    }
}

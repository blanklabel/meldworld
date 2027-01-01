//! Under the Mire Drowned's water (DG-218) everybody floats over the ring they stood in, and sinks back to it in a guard.

use std::collections::HashMap;

use bevy::prelude::*;
use meld_client::hd2d::SPRITE_QUAD_HEIGHT;
use meld_proto::trials::{depth_on, open_on, Watch};

use crate::battle::SpriteQuad;
use crate::BattleData;

/// World units over the floor, for a hero who has not sunk at all.
pub(crate) const AFLOAT: f32 = 0.62 * SPRITE_QUAD_HEIGHT;
const BOB: f32 = 0.07;

/// How high one body is, and the height it was given before the water had it.
#[derive(Default)]
pub(crate) struct Float {
    up: f32,
    base: f32,
    wrote: f32,
}

pub(crate) fn submerged(battle: &BattleData) -> bool {
    battle.combatants.iter().any(|c| !c.is_player && c.hp > 0 && open_on(&c.statuses) == Some(Watch::Sinks))
}

fn height_of(sunk: u32, bottom: u32) -> f32 {
    AFLOAT * (1.0 - sunk as f32 / bottom.max(1) as f32)
}

pub(crate) fn float_and_sink(
    time: Res<Time>,
    battle: Res<BattleData>,
    mut aloft: Local<HashMap<Entity, Float>>,
    mut bodies: Query<(Entity, &SpriteQuad, &mut Transform)>,
) {
    let under = submerged(&battle);
    if !under && aloft.is_empty() {
        return;
    }
    let (dt, t) = (time.delta_secs().min(0.05), time.elapsed_secs());
    aloft.retain(|e, _| bodies.contains(*e));
    for (e, quad, mut tf) in &mut bodies {
        let Some(hero) = battle.view(&quad.id).filter(|c| c.is_player) else { continue };
        let depth = depth_on(&hero.statuses).filter(|_| under && hero.hp > 0);
        if depth.is_none() && !aloft.contains_key(&e) {
            continue;
        }
        let it = aloft.entry(e).or_insert(Float { up: 0.0, base: tf.translation.y, wrote: f32::NAN });
        // Whatever places bodies may have put it back since.
        if tf.translation.y != it.wrote {
            it.base = tf.translation.y;
        }
        let to = depth.map_or(0.0, |(n, of)| height_of(n, of));
        it.up += (to - it.up) * (1.0 - (-dt * 2.6).exp());
        let phase = crate::living_light::phase_of(&quad.id);
        let y = it.base + it.up + BOB * (it.up / AFLOAT) * (t * 1.6 + phase).sin();
        if to == 0.0 && it.up < 0.01 && depth.is_none() {
            tf.translation.y = it.base;
            aloft.remove(&e);
            continue;
        }
        tf.translation.y = y;
        it.wrote = y;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use meld_client::net::CombatantView;

    fn body(id: &str, is_player: bool, statuses: &[&str]) -> CombatantView {
        CombatantView {
            id: id.into(),
            name: id.into(),
            hp: 50,
            max_hp: 50,
            gauge: 0.0,
            is_player,
            player_id: None,
            level: 1,
            statuses: statuses.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn a_hero_floats_sinks_to_the_floor_and_is_put_back_where_they_stood() {
        let mut app = App::new();
        let combatants = vec![body("it", false, &["trial:sinks"]), body("a", true, &["trial_depth:0/2"]), body("b", true, &["trial_depth:2/2"])];
        let battle = BattleData { combatants, ..default() };
        app.init_resource::<Time>().insert_resource(battle).add_systems(Update, float_and_sink);
        let stands = |id: &str| (SpriteQuad::of(id), Transform::from_xyz(0.0, 1.1, 0.0));
        let (a, b) = (app.world_mut().spawn(stands("a")).id(), app.world_mut().spawn(stands("b")).id());
        let run = |app: &mut App| {
            for _ in 0..300 {
                app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_millis(33));
                app.update();
            }
        };
        let y = |app: &App, e: Entity| app.world().get::<Transform>(e).unwrap().translation.y;
        run(&mut app);
        assert!((y(&app, a) - 1.1 - AFLOAT).abs() < 2.0 * BOB);
        assert!((y(&app, b) - 1.1).abs() < 0.02);
        app.world_mut().resource_mut::<BattleData>().combatants[0].statuses.clear();
        app.world_mut().resource_mut::<BattleData>().combatants[1].statuses.clear();
        run(&mut app);
        assert_eq!(y(&app, a), 1.1);
    }

    #[test]
    fn every_step_down_can_be_seen() {
        for bottom in 2..=6 {
            assert!(height_of(0, bottom) - height_of(1, bottom) > 2.0 * BOB);
            assert_eq!(height_of(bottom, bottom), 0.0);
        }
    }
}

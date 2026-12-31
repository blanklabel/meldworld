//! The Pyrewarden's Cinders (DG-212). The art is `client/scripts/make_pyrewarden_looks.py`'s.

use bevy::prelude::*;
use std::collections::HashMap;

use meld_client::hd2d::{CharSprite, CharacterFrames};

use crate::battle::{BattleActor, Dissolving};
use crate::boss_words::CINDER;
use crate::BattleData;

const FLAMES: usize = 4;
/// Pictures a second.
const PACE: f32 = 7.0;

pub(crate) const SIZE: f32 = 0.85;

fn picture(assets: &AssetServer, n: usize) -> Handle<Image> {
    assets.load(format!("bosses/pyrewarden/cinder_{n}.png"))
}

pub(crate) fn frames(assets: &AssetServer) -> CharacterFrames {
    let still = picture(assets, 0);
    CharacterFrames {
        idle: std::array::from_fn(|_| still.clone()),
        walk: std::array::from_fn(|_| Vec::new()),
        clips: HashMap::new(),
        glow: None,
        dyed: None,
        coat: None,
    }
}

fn flame(t: f32, nth: usize) -> usize {
    ((t * PACE) as usize + nth * 3) % FLAMES
}

pub(crate) fn burn(
    time: Res<Time>,
    battle: Res<BattleData>,
    assets: Res<AssetServer>,
    mut actors: Query<(&BattleActor, &mut CharSprite), Without<Dissolving>>,
) {
    let lit: Vec<_> = battle.combatants.iter().filter(|c| c.name == CINDER).collect();
    if lit.is_empty() {
        return;
    }
    for (actor, mut sprite) in &mut actors {
        let Some(nth) = lit.iter().position(|c| c.id == actor.id) else { continue };
        let now = picture(&assets, flame(time.elapsed_secs(), nth));
        if sprite.frames.idle[0] != now && assets.is_loaded(&now) {
            sprite.frames.idle = std::array::from_fn(|_| now.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_beside_each_other_do_not_burn_alike() {
        assert!((0..FLAMES).all(|n| (0..40).any(|k| flame(k as f32 * 0.05, 0) == n)));
        assert_ne!(flame(0.0, 0), flame(0.0, 1));
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/bosses/pyrewarden");
        assert!((0..FLAMES).all(|n| dir.join(format!("cinder_{n}.png")).is_file()));
    }
}

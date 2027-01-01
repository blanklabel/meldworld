//! What sprouts from the dead by Nestiph (EB-3): shut as it comes up, then out, and wide as it opens.
//! The art is `client/scripts/make_nestiph_looks.py`'s.

use bevy::prelude::*;
use std::collections::HashMap;

use meld_client::hd2d::{CharSprite, CharacterFrames};
use meld_proto::trials::{open_on, Watch, BARE_TOKEN, GROWTH};

use crate::battle::{BattleActor, Dissolving};
use crate::BattleData;

const KINDS: usize = 3;
const SHUT_FOR: f32 = 0.9;

fn picture(assets: &AssetServer, kind: usize, state: &str) -> Handle<Image> {
    assets.load(format!("bosses/nestiph/growth_{kind}_{state}.png"))
}

fn kind_of(id: &str) -> usize {
    id.bytes().map(usize::from).sum::<usize>() % KINDS
}

pub(crate) fn frames(assets: &AssetServer, id: &str) -> CharacterFrames {
    let still = picture(assets, kind_of(id), "shut");
    CharacterFrames {
        idle: std::array::from_fn(|_| still.clone()),
        walk: std::array::from_fn(|_| Vec::new()),
        clips: HashMap::new(),
        glow: None,
        dyed: None,
        coat: None,
    }
}

fn state(age: f32, next: bool, t: f32) -> &'static str {
    match (next, age < SHUT_FOR) {
        (true, _) if (t * 5.0) as i32 % 2 == 0 => "open",
        (false, true) => "shut",
        _ => "up",
    }
}

pub(crate) fn run(
    time: Res<Time>,
    battle: Res<BattleData>,
    assets: Res<AssetServer>,
    mut ages: Local<HashMap<String, f32>>,
    mut actors: Query<(&BattleActor, &mut CharSprite), Without<Dissolving>>,
) {
    ages.retain(|id, _| battle.combatants.iter().any(|c| c.id == *id));
    let opening = battle.combatants.iter().any(|c| open_on(&c.statuses) == Some(Watch::Undying));
    for c in battle.combatants.iter().filter(|c| c.name == GROWTH && c.hp > 0) {
        let age = ages.entry(c.id.clone()).or_default();
        *age += time.delta_secs();
        let next = opening && c.statuses.iter().any(|s| s == BARE_TOKEN);
        let now = picture(&assets, kind_of(&c.id), state(*age, next, time.elapsed_secs()));
        for (_, mut sprite) in actors.iter_mut().filter(|(a, _)| a.id == c.id) {
            if sprite.frames.idle[0] != now && assets.is_loaded(&now) {
                sprite.frames.idle = std::array::from_fn(|_| now.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_growth_comes_up_shut_and_the_next_to_open_flickers() {
        assert_eq!(state(0.1, false, 0.0), "shut");
        assert_eq!(state(2.0, false, 0.0), "up");
        assert_ne!(state(2.0, true, 0.0), state(2.0, true, 0.25));
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/bosses/nestiph");
        for kind in 0..KINDS {
            for s in ["shut", "up", "open"] {
                assert!(dir.join(format!("growth_{kind}_{s}.png")).is_file(), "{kind} {s}");
            }
        }
    }
}

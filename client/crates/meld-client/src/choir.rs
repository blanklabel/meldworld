//! The Choirmother's Choristers (DG-211): which of them are singing. The art is
//! `client/scripts/make_choirmother_looks.py`'s.

use bevy::prelude::*;
use std::collections::HashMap;

use meld_client::hd2d::{CharSprite, CharacterFrames};
use meld_proto::trials::{open_on, Watch, BARE_TOKEN};

use crate::battle::{BattleActor, Dissolving};
use crate::boss_words::CHORISTER;
use crate::BattleData;

/// Seconds between one line and the next.
const LINE: f32 = 1.6;

pub(crate) const SIZE: f32 = 1.0;

fn picture(assets: &AssetServer, name: &str) -> Handle<Image> {
    assets.load(format!("bosses/choirmother/chorister/{name}.png"))
}

pub(crate) fn frames(assets: &AssetServer) -> CharacterFrames {
    let still = picture(assets, "singing");
    CharacterFrames {
        idle: std::array::from_fn(|_| still.clone()),
        walk: std::array::from_fn(|_| Vec::new()),
        clips: HashMap::new(),
        glow: None,
        dyed: None,
        coat: None,
    }
}

/// `nth` keeps them out of step with each other, until they all breathe in for the verse.
fn stands(sings: bool, verse: bool, nth: usize, t: f32) -> &'static str {
    let breathes = (t / LINE + nth as f32 * 0.37).fract() < 0.22;
    match (sings, verse) {
        (false, _) => "hushed",
        (true, true) => "breath",
        (true, false) if breathes => "breath",
        _ => "singing",
    }
}

pub(crate) fn conduct(
    time: Res<Time>,
    battle: Res<BattleData>,
    assets: Res<AssetServer>,
    mut actors: Query<(&BattleActor, &mut CharSprite), Without<Dissolving>>,
) {
    let choir: Vec<_> = battle.combatants.iter().filter(|c| c.name == CHORISTER).collect();
    if choir.is_empty() {
        return;
    }
    let verse = battle.combatants.iter().any(|c| !c.is_player && open_on(&c.statuses) == Some(Watch::Verse));
    for (actor, mut sprite) in &mut actors {
        let Some(nth) = choir.iter().position(|c| c.id == actor.id) else { continue };
        let sings = choir[nth].statuses.iter().any(|s| s == BARE_TOKEN);
        let now = picture(&assets, stands(sings, verse, nth, time.elapsed_secs()));
        if sprite.frames.idle[0] != now && assets.is_loaded(&now) {
            sprite.frames.idle = std::array::from_fn(|_| now.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_sing_out_of_step_and_breathe_in_together() {
        let at = |t: f32, verse| (0..3).map(|n| stands(true, verse, n, t)).collect::<Vec<_>>();
        let looks = (0..40).map(|k| at(k as f32 * 0.1, false));
        assert!(looks.clone().any(|l| l.contains(&"breath") && l.contains(&"singing")));
        assert!(looks.clone().all(|l| l.contains(&"singing")));
        assert_eq!(at(0.3, true), ["breath"; 3]);
        assert_eq!(stands(false, true, 0, 0.0), "hushed");
    }

    #[test]
    fn every_way_one_stands_is_drawn() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/bosses/choirmother/chorister");
        for name in ["singing", "breath", "hushed"] {
            assert!(dir.join(format!("{name}.png")).is_file(), "{name}");
        }
    }
}

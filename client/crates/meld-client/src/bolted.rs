//! What is bolted to Termina (EB-2): a Lamp, a Piston and a Boiler, each on, dark, or with the current
//! in it. The art is `client/scripts/make_termina_looks.py`'s.

use bevy::prelude::*;
use std::collections::HashMap;

use meld_client::hd2d::{CharSprite, CharacterFrames};
use meld_client::net::CombatantView;
use meld_proto::trials::{open_on, Watch, BARE_TOKEN, BOILER, HEAT_TOKEN, PARTS};

use crate::battle::{BattleActor, Dissolving};
use crate::BattleData;

pub(crate) const SIZE: f32 = 1.05;

fn picture(assets: &AssetServer, name: &str, state: &str) -> Handle<Image> {
    assets.load(format!("bosses/termina/{}_{state}.png", name.to_lowercase()))
}

pub(crate) fn frames(assets: &AssetServer, name: &str) -> CharacterFrames {
    let still = picture(assets, name, "on");
    CharacterFrames {
        idle: std::array::from_fn(|_| still.clone()),
        walk: std::array::from_fn(|_| Vec::new()),
        clips: HashMap::new(),
        glow: None,
        dyed: None,
        coat: None,
    }
}

fn state(c: &CombatantView, off: bool, t: f32) -> String {
    let heat = c.statuses.iter().find_map(|s| s.strip_prefix(HEAT_TOKEN)?.parse::<u32>().ok());
    if off {
        return if c.statuses.iter().any(|s| s == BARE_TOKEN) { "lit" } else { "dark" }.into();
    }
    match heat.filter(|_| c.name == BOILER) {
        Some(3) if (t * 6.0) as i32 % 3 == 0 => "hot_2".into(),
        Some(n @ 1..=3) => format!("hot_{n}"),
        _ => "on".into(),
    }
}

pub(crate) fn run(
    time: Res<Time>,
    battle: Res<BattleData>,
    assets: Res<AssetServer>,
    mut actors: Query<(&BattleActor, &mut CharSprite), Without<Dissolving>>,
) {
    let on: Vec<_> = battle.combatants.iter().filter(|c| PARTS.contains(&c.name.as_str())).collect();
    if on.is_empty() {
        return;
    }
    let off = battle.combatants.iter().any(|c| open_on(&c.statuses) == Some(Watch::ColdStart));
    for (actor, mut sprite) in &mut actors {
        let Some(c) = on.iter().find(|c| c.id == actor.id) else { continue };
        let now = picture(&assets, &c.name, &state(c, off, time.elapsed_secs()));
        if sprite.frames.idle[0] != now && assets.is_loaded(&now) {
            sprite.frames.idle = std::array::from_fn(|_| now.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &str, statuses: &[&str]) -> CombatantView {
        CombatantView {
            id: "b".into(),
            name: name.into(),
            hp: 1,
            max_hp: 1,
            gauge: 0.0,
            is_player: false,
            player_id: None,
            level: 1,
            statuses: statuses.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn a_part_shows_what_it_is_doing_and_all_of_it_is_drawn() {
        let hot = format!("{HEAT_TOKEN}2");
        assert_eq!(state(&part("Lamp", &[]), false, 0.0), "on");
        assert_eq!(state(&part("Lamp", &[BARE_TOKEN]), true, 0.0), "lit");
        assert_eq!(state(&part("Boiler", &[&hot]), true, 0.0), "dark");
        assert_eq!(state(&part("Boiler", &[&hot]), false, 0.0), "hot_2");
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/bosses/termina");
        for name in PARTS {
            let states = ["on", "lit", "dark"].into_iter().chain(if name == BOILER { vec!["hot_1", "hot_2", "hot_3"] } else { vec![] });
            for s in states {
                assert!(dir.join(format!("{}_{s}.png", name.to_lowercase())).is_file(), "{name} {s}");
            }
        }
    }
}

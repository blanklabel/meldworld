//! The Gloamhound met again (DG-209): what it calls up, which of them it is, and the dark they
//! bring. The art is `client/scripts/make_gloamhound_looks.py`'s.

use bevy::prelude::*;
use std::collections::HashMap;

use meld_client::hd2d::{CharSprite, CharacterFrames};
use meld_client::net::CombatantView;
use meld_proto::trials::{built_on, open_on, Watch, BARE_TOKEN, STAGE_TOKEN};

use crate::battle::{BattleActor, Dissolving};
use crate::boss_words::{BossWords, SHADE};
use crate::BattleData;

const HOUND: &str = "gloamhound";
/// As many as it ever has standing by it.
const DARKEST: f32 = 3.0;
/// The size every one of them is while it hides among them, over an ordinary creature's.
const ALIKE: f32 = 1.15;

type Pictures = (Handle<Image>, Vec<Handle<Image>>);

fn shadow(assets: &AssetServer) -> Pictures {
    let at = |name: String| assets.load(format!("bosses/{HOUND}_smoke/shade/{name}.png"));
    (at("south".into()), (0..8).map(|f| at(format!("attack_{f}"))).collect())
}

fn itself(assets: &AssetServer, shut: bool) -> Pictures {
    let at = format!("bosses/{HOUND}_smoke");
    let still = if shut { format!("{at}/shade/blink.png") } else { format!("{at}/rotations/south.png") };
    (assets.load(still), (0..8).map(|f| assets.load(format!("{at}/animations/attack/south/frame_{f:03}.png"))).collect())
}

pub(crate) fn shade_frames(assets: &AssetServer) -> CharacterFrames {
    let (still, attack) = shadow(assets);
    CharacterFrames {
        idle: std::array::from_fn(|_| still.clone()),
        walk: std::array::from_fn(|_| Vec::new()),
        clips: HashMap::from([("attack".into(), std::array::from_fn(|_| attack.clone()))]),
        glow: None,
        dyed: None,
        coat: None,
    }
}

fn hides(battle: &BattleData) -> bool {
    battle.combatants.iter().any(|c| !c.is_player && open_on(&c.statuses) == Some(Watch::Among))
}

/// How it stands while it hides: as one more of its Shades.
pub(crate) fn hidden(assets: &AssetServer, c: &CombatantView) -> Option<Pictures> {
    (open_on(&c.statuses) == Some(Watch::Among)).then(|| shadow(assets))
}

/// Over the size it was spawned at.
pub(crate) fn size(battle: &BattleData, c: &CombatantView) -> Option<f32> {
    let hiding = || hides(battle);
    if c.name == SHADE {
        return Some(if hiding() { ALIKE / SHADE_SIZE } else { 1.0 });
    }
    let staged = c.statuses.iter().any(|s| s.starts_with(STAGE_TOKEN)) && c.statuses.iter().any(|s| s.strip_prefix("boss:") == Some(HOUND));
    staged.then(|| if hiding() { ALIKE / (1.5 * crate::stature::size_of(HOUND)) } else { 1.0 })
}

pub(crate) const SHADE_SIZE: f32 = 0.95;

/// Only the real one's eyes are red, and they blink.
pub(crate) fn tend_shades(
    battle: Res<BattleData>,
    assets: Res<AssetServer>,
    words: Res<BossWords>,
    mut actors: Query<(&BattleActor, &mut CharSprite), Without<Dissolving>>,
) {
    if !battle.combatants.iter().any(|c| c.name == SHADE) {
        return;
    }
    let shut = words.moment().is_some_and(|m| crate::boss_words::lid(m.age) < 0.5);
    for (actor, mut sprite) in &mut actors {
        let Some(c) = battle.view(&actor.id).filter(|c| c.name == SHADE) else { continue };
        let real = c.statuses.iter().any(|s| s == BARE_TOKEN);
        let (still, attack) = if real { itself(&assets, shut) } else { shadow(&assets) };
        let ready = |i: &Handle<Image>| assets.is_loaded(i);
        if sprite.frames.idle[0] != still && ready(&still) {
            sprite.frames.idle = std::array::from_fn(|_| still.clone());
        }
        let has = sprite.frames.clips.get("attack").and_then(|c| c[0].first());
        if has != attack.first() && attack.iter().all(ready) {
            sprite.frames.clips.insert("attack".into(), std::array::from_fn(|_| attack.clone()));
        }
    }
}

/// How dark its Shades have made the room, 0 to 1, eased.
#[derive(Resource, Default)]
pub(crate) struct Gloom(pub(crate) f32);

pub(crate) fn gather_the_dark(time: Res<Time>, battle: Res<BattleData>, mut gloom: ResMut<Gloom>) {
    let it = battle.combatants.iter().find(|c| c.hp > 0 && c.statuses.iter().any(|s| s.strip_prefix("boss:") == Some(HOUND)));
    let want = it.map_or(0.0, |c| (built_on(&c.statuses) as f32 / DARKEST).min(1.0));
    let rate = if want < gloom.0 { 3.5 } else { 1.2 };
    let now = gloom.0 + (want - gloom.0) * (1.0 - (-time.delta_secs() * rate).exp());
    let now = if (now - want).abs() < 0.004 { want } else { now };
    if now != gloom.0 {
        gloom.0 = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(id: &str, name: &str, wears: &[&str]) -> CombatantView {
        CombatantView {
            id: id.into(),
            name: name.into(),
            hp: 50,
            max_hp: 50,
            gauge: 0.0,
            is_player: false,
            player_id: None,
            level: 1,
            statuses: wears.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn fight(wears: &[&str]) -> BattleData {
        let mut on = vec!["boss:gloamhound"];
        on.extend(wears);
        BattleData { combatants: vec![body("b", "bog stinger", &on), body("s", SHADE, &[])], ..default() }
    }

    #[test]
    fn every_picture_of_them_is_drawn() {
        let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/bosses/gloamhound_smoke/shade");
        for name in ["south".to_string(), "blink".into()].into_iter().chain((0..8).map(|f| format!("attack_{f}"))) {
            assert!(at.join(format!("{name}.png")).exists(), "{name}");
        }
    }

    #[test]
    fn hiding_it_is_the_size_of_its_shades_and_the_garden_s_never_changes() {
        let b = fight(&["trial_stage:2", "trial:among"]);
        let drawn = |b: &BattleData| {
            let (it, shade) = (size(b, &b.combatants[0]).unwrap(), size(b, &b.combatants[1]).unwrap());
            (it * 1.5 * crate::stature::size_of(HOUND), shade * SHADE_SIZE)
        };
        let (it, shade) = drawn(&b);
        assert!((it - shade).abs() < 1e-4, "{it} {shade}");
        let (it, shade) = drawn(&fight(&["trial_stage:2"]));
        assert!(it > shade);
        assert_eq!(size(&b, &fight(&[]).combatants[0]), None);
    }
}

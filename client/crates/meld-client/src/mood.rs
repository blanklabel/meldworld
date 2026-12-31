//! What each kind of place does to the colors of the whole picture (DG-187): one tint for its
//! shadows and one for its lights. The light and the stone of a look are colored already, so a
//! mood leans the shadows away from them and never repeats them. [`crate::soft_focus`] draws it.

use bevy::prelude::*;
use meld_proto::delves::BELOW_FROM;
use meld_proto::looks::{turned, TURNS};

use crate::delve_looks::resolve;
use crate::world_render::DungeonSceneRes;
use crate::{BattleData, Screen};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Mood {
    /// What the darks and the brights are multiplied by.
    pub(crate) dark: Vec3,
    pub(crate) light: Vec3,
    /// How much of its color everything keeps, 1 for all of it.
    pub(crate) color: f32,
}

const fn mood(dark: [f32; 3], light: [f32; 3], color: f32) -> Mood {
    Mood { dark: Vec3::from_array(dark), light: Vec3::from_array(light), color }
}

impl Mood {
    fn toward(self, other: Mood, by: f32) -> Mood {
        Mood {
            dark: self.dark.lerp(other.dark, by),
            light: self.light.lerp(other.light, by),
            color: self.color + (other.color - self.color) * by,
        }
    }

    /// With `gone` of its color lost, 0 to 1. The tint goes too, or gray would come out blue.
    fn drained(self, gone: f32) -> Mood {
        Mood {
            dark: self.dark.lerp(Vec3::ONE, 0.8 * gone),
            light: self.light.lerp(Vec3::ONE, 0.8 * gone),
            color: self.color + (DRAINED - self.color) * gone,
        }
    }
}

const NONE: Mood = mood([1.0; 3], [1.0; 3], 1.0);

/// The least color Ometus's floor drains to, how long it takes, and how quickly it comes back.
const DRAINED: f32 = 0.28;
const DRAINS_IN: f32 = 180.0;
const RETURNS_IN: f32 = 3.0;
/// A fight with him starts at least this far gone, 0 to 1.
const HIS_FIGHT: f32 = 0.55;

fn of_look(look: &str) -> Option<Mood> {
    Some(match look {
        "overgrown_ruin" => mood([0.61, 1.06, 1.51], [1.08, 1.00, 0.79], 1.11),
        "drowned_temple" => mood([0.43, 1.06, 2.00], [1.06, 1.00, 0.85], 1.08),
        "swamp" => mood([0.83, 1.11, 0.40], [1.11, 1.00, 0.68], 0.86),
        "buried_tomb" => mood([1.06, 0.92, 1.58], [1.16, 0.98, 0.72], 0.92),
        "hollow_tree" => mood([1.43, 0.89, 0.80], [1.16, 0.99, 0.66], 1.14),
        "ice_cave" => mood([0.64, 1.01, 1.98], [0.95, 1.01, 1.09], 0.80),
        "lava_cave" => mood([1.44, 0.83, 1.35], [1.23, 0.96, 0.69], 1.11),
        "machine_works" => mood([0.57, 1.08, 1.50], [1.16, 0.98, 0.74], 0.78),
        "bone_hive" => mood([0.79, 0.97, 1.91], [1.16, 0.98, 0.74], 1.00),
        "velvet_hall" => mood([1.30, 0.86, 1.49], [1.12, 0.99, 0.80], 1.00),
        "panopticon" => mood([0.94, 0.98, 1.35], [1.09, 0.99, 0.80], 0.58),
        "still_point" => mood([0.78, 0.97, 1.91], [1.00, 1.00, 1.06], 0.89),
        "gathering" => mood([0.81, 1.00, 1.59], [1.01, 1.00, 0.96], 1.25),
        "rabbit_run" => mood([0.86, 1.02, 1.24], [1.14, 1.01, 0.78], 1.16),
        "long_burrow" => mood([1.30, 0.86, 1.40], [1.04, 1.00, 0.86], 0.72),
        "inside_it" => mood([1.25, 0.80, 1.90], [1.12, 0.94, 1.04], 0.96),
        _ => return None,
    })
}

/// The Rabbit Run's: between two of the places it turns into, it is already part of the next.
fn of_turn(escapes: u32) -> Option<Mood> {
    let (now, next) = (of_look(turned(escapes))?, of_look(turned(escapes + 1))?);
    Some(if turned(escapes) == turned(escapes.saturating_sub(1)) && escapes > 0 { now.toward(next, 0.5) } else { now })
}

/// The Rabbit Run is let turn only while nobody is looking at a fight in it.
pub(crate) fn turn_the_warren(screen: Res<State<Screen>>, mut scene: ResMut<DungeonSceneRes>) {
    let escapes = scene.goal.as_ref().and_then(|g| g.chase).unwrap_or(0);
    if scene.turned != escapes && *screen.get() == Screen::Overworld {
        scene.turned = escapes;
    }
}

fn of_boss(boss: &str) -> Option<Mood> {
    Some(match boss {
        "termina" => mood([1.13, 0.99, 0.75], [1.22, 0.98, 0.68], 0.58),
        "nestiph" => mood([0.40, 1.25, 0.40], [1.08, 1.01, 0.68], 0.89),
        "slake" => mood([1.13, 0.84, 1.90], [1.06, 1.01, 0.80], 0.92),
        "ometus" => mood([0.70, 0.98, 2.00], [1.00, 1.00, 1.06], 1.00),
        "hindmost" => mood([1.02, 0.80, 1.70], [1.08, 0.94, 0.98], 0.80),
        _ => return None,
    })
}

/// Whose floor under the Underfold this is. Its own floors borrow the looks of others.
fn keeper(look: &str, number: u32) -> Option<&'static str> {
    if number < BELOW_FROM {
        return None;
    }
    match look {
        "machine_works" => Some("termina"),
        "bone_hive" => Some("nestiph"),
        "velvet_hall" => Some("slake"),
        "still_point" => Some("ometus"),
        _ => None,
    }
}

fn major(boss: &str) -> Option<&'static str> {
    meld_proto::bosses::MAJOR.into_iter().find(|b| *b == boss)
}

/// How far the color of Ometus's floor has gone, 0 to 1, and the floor it was counted on.
#[derive(Default)]
pub(crate) struct Drain {
    floor: Option<u32>,
    gone: f32,
}

impl Drain {
    fn step(&mut self, floor: u32, dt: f32, fighting_him: bool, beaten: bool) {
        if self.floor != Some(floor) {
            *self = Drain { floor: Some(floor), gone: 0.0 };
        }
        let by = if beaten { -dt / RETURNS_IN } else { dt / DRAINS_IN };
        self.gone = (self.gone + by).clamp(0.0, 1.0);
        if fighting_him && !beaten {
            self.gone = self.gone.max(HIS_FIGHT);
        }
    }
}

/// The mood of where the party is, eased from the last. Nothing outside a delve has one.
#[derive(Resource)]
pub(crate) struct Now {
    pub(crate) mood: Mood,
    pub(crate) amount: f32,
}

impl Default for Now {
    fn default() -> Self {
        Self { mood: NONE, amount: 0.0 }
    }
}

pub(crate) fn feel_the_place(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    scene: Res<DungeonSceneRes>,
    battle: Res<BattleData>,
    feel: Res<crate::feel::BattleFeel>,
    mut drain: Local<Drain>,
    mut now: ResMut<Now>,
) {
    let fighting = matches!(screen.get(), Screen::Battle);
    let here = scene.active && scene.delve && (fighting || matches!(screen.get(), Screen::Overworld));
    let amount = if here { feel.mood.clamp(0.0, 1.0) } else { 0.0 };
    let mut mood = NONE;
    if here {
        let look = resolve(scene.built_as()).unwrap_or_default();
        let named = |c: &crate::CombatantView| c.statuses.iter().find_map(|s| major(s.strip_prefix("boss:")?));
        let foe = battle.combatants.iter().filter(|c| fighting && !c.is_player).find_map(named);
        let shop = scene.goal.as_ref().is_some_and(|g| g.shop);
        let whose = foe.or_else(|| keeper(look, scene.place.0)).filter(|_| !shop);
        let turning = || (scene.look == TURNS[0]).then(|| of_turn(scene.turned)).flatten();
        mood = whose.and_then(of_boss).or_else(turning).or_else(|| of_look(look)).unwrap_or(NONE);
        if whose == Some("ometus") {
            let beaten = scene.goal.as_ref().is_some_and(|g| g.boss_beaten == Some(true));
            drain.step(scene.floor, time.delta_secs().min(0.1), foe.is_some(), beaten);
            // In steps, so the camera is not told of it every frame.
            mood = mood.drained((drain.gone * 200.0).round() / 200.0);
        }
    }
    if now.mood != mood || now.amount != amount {
        *now = Now { mood, amount };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use meld_proto::{bosses::MAJOR, looks::LOOKS};

    fn luma(c: Vec3) -> f32 {
        c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
    }

    fn all() -> Vec<(&'static str, Mood)> {
        let looks = LOOKS.iter().map(|l| (l.key, of_look(l.key).unwrap_or_else(|| panic!("{} has no mood", l.key))));
        let bosses = MAJOR.iter().map(|b| (*b, of_boss(b).unwrap_or_else(|| panic!("{b} has no mood"))));
        let turns = [("a turned warren", 1), ("a turned burrow", 3)].map(|(name, n)| (name, of_turn(n).unwrap()));
        looks.chain(bosses).chain(turns).collect()
    }

    #[test]
    fn every_place_has_a_mood_like_no_other() {
        let all = all();
        for (i, (a, x)) in all.iter().enumerate() {
            for (b, y) in &all[i + 1..] {
                assert!(x.dark.distance(y.dark) + x.light.distance(y.light) + (x.color - y.color).abs() > 0.1, "{a} and {b} feel the same");
            }
        }
    }

    /// Red, blue and green mean something, and so do the colors of the conditions.
    #[test]
    fn no_mood_hides_what_a_color_means_or_how_dark_it_is() {
        for (name, m) in all() {
            for tint in [m.dark, m.light] {
                assert!((0.85..=1.15).contains(&luma(tint)), "{name} changes how bright it is: {}", luma(tint));
            }
            let seen = |c: Vec3| (Vec3::splat(luma(c)) * (1.0 - m.color) + c * m.color) * m.light;
            for color in [Vec3::new(0.8, 0.2, 0.15), Vec3::new(0.2, 0.4, 0.9), Vec3::new(0.25, 0.8, 0.3)] {
                assert_eq!(seen(color).max_position(), color.max_position(), "{name} turns {color} into {}", seen(color));
            }
            let poison = seen(Vec3::new(0.6, 0.25, 0.8));
            assert!(poison.y < poison.x && poison.y < poison.z, "{name} turns poison into {poison}");
        }
    }

    #[test]
    fn a_floor_is_its_keepers_only_under_the_underfold() {
        assert_eq!(keeper("bone_hive", 7), None);
        assert_eq!(keeper("bone_hive", BELOW_FROM + 1), Some("nestiph"));
        for boss in MAJOR {
            assert!(LOOKS.iter().any(|l| keeper(l.key, BELOW_FROM) == Some(boss)), "{boss} keeps no floor");
        }
    }

    #[test]
    fn ometus_drains_the_color_and_beating_him_gives_it_back() {
        let mut d = Drain::default();
        d.step(3, 10.0, false, false);
        assert!(d.gone > 0.0 && d.gone < 0.1);
        d.step(3, 0.1, true, false);
        assert!(d.gone >= HIS_FIGHT);
        d.step(3, DRAINS_IN, true, false);
        assert_eq!(d.gone, 1.0);
        let gray = of_boss("ometus").unwrap().drained(d.gone);
        assert!(gray.color <= DRAINED + 0.001 && gray.dark.max_element() - gray.dark.min_element() < 0.3, "{gray:?}");
        d.step(3, RETURNS_IN, false, true);
        assert_eq!(d.gone, 0.0);
        d.step(3, DRAINS_IN, false, false);
        d.step(4, 0.0, false, false);
        assert_eq!(d.gone, 0.0, "another floor starts with all its color");
    }

    #[test]
    fn the_shader_leaves_the_rings_alone() {
        let wesl = include_str!("../assets/shaders/soft_focus.wesl");
        let body = wesl.split("fn fragment(").nth(1).unwrap();
        let kept = body.find("here.a > KEPT").expect("a ring is handed back untouched");
        assert!(kept < body.find("felt(").unwrap(), "a ring is tinted");
    }
}

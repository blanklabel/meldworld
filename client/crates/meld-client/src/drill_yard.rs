//! The heroes an account has unlocked, walking the Drill Yard and practising (DG-149).

use bevy::prelude::*;
use meld_client::hd2d::{self, CharSprite};
use meld_proto::enums::DamageType;

use crate::battle_fx::{element_of, AbilityFx, Element};
use crate::town::{Town, DUMMIES, YARD};
use crate::world_render::{city_ground_height, WorldAssets};
use crate::{Session, UnlocksRes};

#[derive(Clone, Copy, PartialEq, Debug)]
enum On {
    Dummy,
    EveryDummy,
    Own,
    /// Whoever else is in the yard and nearest.
    Friend,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Light {
    Blow(DamageType),
    Mend,
}

/// One thing a hero practises. `clip` is its own animation of it.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Move {
    clip: &'static str,
    on: On,
    light: Light,
    /// Vanish, and strike from beside the dummy.
    blink: bool,
}

struct Practice {
    class: &'static str,
    /// How far from a dummy it stands.
    reach: f32,
    moves: &'static [Move],
}

const fn blow(clip: &'static str, with: DamageType) -> Move {
    Move { clip, on: On::Dummy, light: Light::Blow(with), blink: false }
}

const fn cast(clip: &'static str, on: On, light: Light) -> Move {
    Move { clip, on, light, blink: false }
}

const fn from_nowhere(clip: &'static str, with: DamageType) -> Move {
    Move { clip, on: On::Dummy, light: Light::Blow(with), blink: true }
}

const CLOSE: f32 = 1.1;
const FAR: f32 = 3.0;

use DamageType::{Blunt, Celestial, Earth, Ethereal, Fire, Ice, Lightning, Mind, Pierce, Poison, Shadow, Slash, Wind};

const PRACTICE: [Practice; 10] = [
    Practice { class: "explorer", reach: CLOSE, moves: &[blow("attack", Slash), cast("stable_ground", On::Own, Light::Blow(Celestial))] },
    Practice {
        class: "hunter",
        reach: FAR,
        moves: &[blow("attack", Pierce), blow("snare", Earth), blow("power_strike", Pierce), blow("frenzy", Pierce), cast("second_wind", On::Own, Light::Mend)],
    },
    Practice {
        class: "psyker",
        reach: FAR,
        moves: &[blow("mind_spike", Mind), blow("gravity_well", Shadow), blow("temporal_anchor", Ice), cast("kinetic_aegis", On::Own, Light::Blow(Ethereal))],
    },
    Practice {
        class: "resonant",
        reach: 2.2,
        moves: &[cast("transfuse", On::Friend, Light::Mend), cast("ward", On::Friend, Light::Blow(Celestial)), cast("regen_boon", On::Friend, Light::Mend), blow("attack", Ethereal)],
    },
    Practice { class: "shifter", reach: CLOSE, moves: &[blow("attack", Slash), from_nowhere("backstab", Slash), blow("ransack", Slash), from_nowhere("attack", Shadow)] },
    Practice { class: "smithwright", reach: CLOSE, moves: &[blow("attack", Blunt), blow("attack", Fire), cast("bulwark", On::Own, Light::Blow(Earth))] },
    Practice { class: "keeper", reach: 2.2, moves: &[blow("attack", Poison), cast("bloomfield", On::Own, Light::Mend), cast("bloomfield", On::Friend, Light::Mend)] },
    Practice {
        class: "phoenix_guard",
        reach: CLOSE,
        moves: &[blow("silvered_strike", Celestial), blow("holy_censure", Fire), cast("purging_light", On::EveryDummy, Light::Blow(Celestial)), cast("rite_of_rest", On::Own, Light::Mend)],
    },
    Practice { class: "iron_hull", reach: CLOSE, moves: &[blow("attack", Blunt), blow("attack", Ethereal), cast("structural_rooting", On::Own, Light::Blow(Earth))] },
    Practice { class: "rift_knight", reach: 2.6, moves: &[from_nowhere("attack", Pierce), from_nowhere("attack", Lightning), cast("blast_gate", On::Own, Light::Blow(Lightning))] },
];

fn practice(class: &str) -> &'static Practice {
    PRACTICE.iter().find(|p| p.class == class).unwrap_or(&PRACTICE[0])
}

const WALK: f32 = 1.7;
/// Seconds into a move that it lands, and that it is over.
const LANDS: f32 = 0.45;
const OVER: f32 = 1.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Doing {
    Rest(f32),
    Walk(Vec2),
    Go { dummy: usize, to: Vec2 },
    /// `age` counts from the start of the move, and is under zero while it waits for it.
    Drill { dummy: usize, from: Vec2, left: u32, age: f32 },
}

/// What everybody can see of a move.
#[derive(Clone, PartialEq, Debug)]
enum Cue {
    Play(&'static str),
    Light(Vec2, Light),
    Puff(Vec2),
}

#[derive(Component, Clone, Debug)]
pub(crate) struct Trainee {
    class: &'static str,
    at: Vec2,
    face: Option<Vec2>,
    doing: Doing,
    next: usize,
    seed: u32,
}

impl Trainee {
    fn new(class: &'static str, at: Vec2) -> Self {
        let seed = class.bytes().fold(0x9e37_79b9, |a: u32, b| a.rotate_left(5) ^ u32::from(b).wrapping_mul(0x85eb_ca6b));
        Self { class, at, face: None, doing: Doing::Rest(0.0), next: 0, seed }
    }

    fn roll(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / 16_777_216.0
    }

    fn dummy(&self) -> Option<usize> {
        match self.doing {
            Doing::Go { dummy, .. } | Doing::Drill { dummy, .. } => Some(dummy),
            _ => None,
        }
    }

    /// Where it is going, or stands.
    fn bound_for(&self) -> Vec2 {
        match self.doing {
            Doing::Walk(to) | Doing::Go { to, .. } => to,
            _ => self.at,
        }
    }

    fn step(&mut self, dt: f32, town: &Town, others: &[Trainee]) -> Vec<Cue> {
        let mut cues = Vec::new();
        match self.doing {
            Doing::Rest(left) if left > 0.0 => self.doing = Doing::Rest(left - dt),
            Doing::Rest(_) => self.choose(town, others),
            Doing::Walk(to) => {
                if self.walk(to, dt) {
                    self.doing = Doing::Rest(0.4 + self.roll() * 2.0);
                }
            }
            Doing::Go { dummy, to } => {
                if self.walk(to, dt) {
                    let left = 4 + (self.roll() * 4.0) as u32;
                    self.face = Some(Vec2::NEG_Y);
                    self.doing = Doing::Drill { dummy, from: to, left, age: -0.4 };
                }
            }
            Doing::Drill { dummy, from, left, age } => {
                let moves = practice(self.class).moves;
                let m = moves[self.next % moves.len()];
                let now = age + dt;
                let crossed = |t: f32| age < t && now >= t;
                let post = DUMMIES[dummy];
                if crossed(0.0) {
                    if m.blink {
                        cues.push(Cue::Puff(from));
                        self.at = beside(post);
                        self.face = Some((post - self.at).normalize());
                    }
                    cues.push(Cue::Play(m.clip));
                }
                if crossed(LANDS) {
                    match m.on {
                        On::Dummy => cues.push(Cue::Light(post, m.light)),
                        On::EveryDummy => cues.extend(DUMMIES.map(|d| Cue::Light(d, m.light))),
                        On::Own => cues.push(Cue::Light(self.at, m.light)),
                        On::Friend => {
                            let near = others.iter().min_by(|a, b| a.at.distance(self.at).total_cmp(&b.at.distance(self.at)));
                            cues.push(Cue::Light(near.map_or(self.at, |o| o.at), m.light));
                        }
                    }
                }
                if now < OVER {
                    self.doing = Doing::Drill { dummy, from, left, age: now };
                    return cues;
                }
                if m.blink {
                    cues.push(Cue::Puff(self.at));
                    self.at = from;
                    self.face = Some(Vec2::NEG_Y);
                }
                self.next += 1;
                self.doing = if left > 1 {
                    Doing::Drill { dummy, from, left: left - 1, age: -0.5 - self.roll() }
                } else {
                    self.face = None;
                    Doing::Rest(0.3)
                };
            }
        }
        cues
    }

    /// Whether it has got there.
    fn walk(&mut self, to: Vec2, dt: f32) -> bool {
        self.at = self.at.move_towards(to, WALK * dt);
        self.at == to
    }

    fn choose(&mut self, town: &Town, others: &[Trainee]) {
        if self.roll() < 0.7 {
            let first = (self.roll() * DUMMIES.len() as f32) as usize;
            for i in 0..DUMMIES.len() {
                let dummy = (first + i) % DUMMIES.len();
                let to = DUMMIES[dummy] + Vec2::Y * practice(self.class).reach;
                if others.iter().all(|o| o.dummy() != Some(dummy)) && town.open_way(self.at, to) {
                    self.doing = Doing::Go { dummy, to };
                    return;
                }
            }
        }
        let [x0, x1, z0, z1] = YARD;
        let to = Vec2::new(x0 + (x1 - x0) * self.roll(), z0 + (z1 - z0) * self.roll());
        let room = others.iter().all(|o| o.bound_for().distance(to) > 1.0);
        if room && town.open_way(self.at, to) {
            self.doing = Doing::Walk(to);
        }
    }
}

/// Where somebody who was not there a moment ago strikes a dummy from.
fn beside(dummy: Vec2) -> Vec2 {
    let mid = (YARD[0] + YARD[1]) * 0.5;
    dummy + Vec2::X * if dummy.x <= mid { CLOSE } else { -CLOSE }
}

/// Everybody unlocked but the one the player is walking about as.
fn who_trains(owned: &[String], lead: &str) -> Vec<&'static str> {
    meld_proto::unlocks::classes_owned(owned).into_iter().filter(|c| *c != lead).collect()
}

/// Where each of them is when the player comes to town.
fn starts(class: &str) -> Vec2 {
    let i = PRACTICE.iter().position(|p| p.class == class).unwrap_or(0);
    Vec2::new(12.2 + (i % 5) as f32 * 1.3, if i < 5 { -8.6 } else { -6.4 })
}

#[derive(Component)]
pub(crate) struct Burst {
    age: f32,
    long: f32,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn train(
    mut commands: Commands,
    time: Res<Time>,
    wa: Option<Res<WorldAssets>>,
    look: Res<hd2d::Look>,
    feel: Res<crate::feel::BattleFeel>,
    session: Res<Session>,
    unlocks: Res<UnlocksRes>,
    streets: Option<Res<crate::town::Streets>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut lights: ResMut<Assets<AbilityFx>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut quad: Local<Option<Handle<Mesh>>>,
    mut all: Query<(Entity, &mut Trainee, &mut Transform, &mut CharSprite)>,
) {
    let (Some(wa), Some(streets)) = (wa, streets) else { return };
    if !unlocks.loaded {
        return;
    }
    let lead = session.party.first().map_or("explorer", String::as_str);
    let due = who_trains(&unlocks.owned, lead);
    for class in &due {
        if !all.iter().any(|(_, t, ..)| t.class == *class) {
            let at = starts(class);
            let ground = Vec3::new(at.x, city_ground_height(at.x, at.y), at.y);
            let body = crate::city::stand_somebody(&mut commands, &wa, &look, &mut mats, wa.class_frames(class), ground, Vec2::Y, None);
            commands.entity(body).insert(Trainee::new(class, at));
        }
    }
    let everybody: Vec<Trainee> = all.iter().map(|(_, t, ..)| t.clone()).collect();
    let dt = time.delta_secs().min(0.1);
    for (e, mut t, mut tf, mut sprite) in &mut all {
        if !due.contains(&t.class) {
            commands.entity(e).despawn();
            continue;
        }
        let others: Vec<Trainee> = everybody.iter().filter(|o| o.class != t.class).cloned().collect();
        let was = t.at;
        let cues = t.step(dt, &streets.0, &others);
        if t.at != was {
            tf.translation = Vec3::new(t.at.x, city_ground_height(t.at.x, t.at.y), t.at.y);
            if t.at.distance(was) > 0.5 {
                sprite.last = tf.translation;
            }
        }
        sprite.locked = t.face;
        for cue in cues {
            let (at, Element { kind, rgb }, loud, size) = match cue {
                Cue::Play(clip) => {
                    sprite.action = Some((clip.to_string(), 0.0));
                    continue;
                }
                Cue::Light(at, Light::Blow(with)) => (at, element_of(with), 0.7, 0.9),
                Cue::Light(at, Light::Mend) => (at, crate::battle_fx::MEND, 0.55, 0.9),
                Cue::Puff(at) => (at, element_of(Wind), 0.6, 0.8),
            };
            let quad = quad.get_or_insert_with(|| meshes.add(Rectangle::new(1.0, 1.0))).clone();
            let mat = lights.add(AbilityFx { params: Vec4::new(kind, 0.0, t.roll(), loud), tint: rgb.extend(1.0) });
            commands.spawn((
                crate::CityScene,
                Burst { age: 0.0, long: feel.fx_ttl },
                Mesh3d(quad),
                MeshMaterial3d(mat),
                (bevy::light::NotShadowCaster, hd2d::NoShadowEver),
                Transform::from_xyz(at.x, city_ground_height(at.x, at.y) + feel.fx_height, at.y).with_scale(Vec3::splat(feel.fx_size * size)),
                hd2d::Billboard,
            ));
        }
    }
}

pub(crate) fn fade_bursts(
    mut commands: Commands,
    time: Res<Time>,
    mut lights: ResMut<Assets<AbilityFx>>,
    mut all: Query<(Entity, &mut Burst, &MeshMaterial3d<AbilityFx>)>,
) {
    for (e, mut b, mat) in &mut all {
        b.age += time.delta_secs();
        let t = b.age / b.long.max(1e-3);
        if t >= 1.0 {
            commands.entity(e).despawn();
        } else if let Some(mut m) = lights.get_mut(&mat.0) {
            m.params.y = t;
            m.tint.w = (1.0 - t).powf(0.6);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    #[test]
    fn every_class_practises_in_its_own_way() {
        for c in crate::screens::CLASS_INFO {
            let p = PRACTICE.iter().find(|p| p.class == c.key).unwrap_or_else(|| panic!("{} never practises", c.key));
            assert!(p.moves.iter().any(|m| m.clip != "walk" && matches!(m.on, On::Dummy)), "{} never hits a dummy", c.key);
            for m in p.moves {
                let has = crate::world_render::class_clips(c.key).iter().any(|(name, ..)| *name == m.clip);
                assert!(has, "{} has no {}", c.key, m.clip);
            }
            for q in &PRACTICE {
                assert!(q.class == p.class || q.moves != p.moves, "{} practises just as {}", q.class, p.class);
            }
        }
    }

    #[test]
    fn only_who_is_unlocked_trains_and_never_a_second_you() {
        let owned: Vec<String> = ["class_explorer", "class_hunter", "class_resonant", "party_slot_2"].map(String::from).to_vec();
        assert_eq!(who_trains(&owned, "explorer"), ["hunter", "resonant"]);
        assert_eq!(who_trains(&owned, "hunter"), ["explorer", "resonant"]);
        assert!(who_trains(&[], "explorer").is_empty());
    }

    /// Ten minutes of a full yard.
    #[test]
    fn they_all_get_a_turn_and_nobody_walks_through_anything() {
        let town = crate::town::plan();
        let mut all: Vec<Trainee> = PRACTICE.iter().map(|p| Trainee::new(p.class, starts(p.class))).collect();
        let mut done: HashMap<&str, HashSet<&str>> = HashMap::new();
        let mut walked: HashMap<&str, f32> = HashMap::new();
        for t in &all {
            assert!(town.clear(t.at), "{} starts in something at {}", t.class, t.at);
        }
        for d in DUMMIES {
            assert!(town.clear(beside(d)), "nobody can stand beside the dummy at {d}");
        }
        for _ in 0..600 * 20 {
            for i in 0..all.len() {
                let others: Vec<Trainee> = all.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, t)| t.clone()).collect();
                let t = &mut all[i];
                let was = t.at;
                for cue in t.step(0.05, &town, &others) {
                    if let Cue::Play(clip) = cue {
                        done.entry(t.class).or_default().insert(clip);
                    }
                }
                let grazing = [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y].iter().any(|d| town.clear(t.at + d * 0.08));
                assert!(grazing, "{} walked into something at {}", t.class, t.at);
                if t.at.distance(was) < 0.5 {
                    *walked.entry(t.class).or_default() += t.at.distance(was);
                }
                let mine = t.dummy();
                assert!(mine.is_none() || others.iter().all(|o| o.dummy() != mine), "two at one dummy");
            }
        }
        for p in &PRACTICE {
            for m in p.moves {
                assert!(done[p.class].contains(m.clip), "{} never did {}", p.class, m.clip);
            }
            assert!(walked[p.class] > 60.0, "{} walked {}", p.class, walked[p.class]);
        }
    }
}

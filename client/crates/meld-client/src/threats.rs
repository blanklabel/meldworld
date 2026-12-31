//! A creature's wind-up, drawn on the floor (`threat.wesl`): a mark that shows what answers it,
//! and a crack running to whoever it is for.

use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use meld_client::net::CombatantView;
use meld_proto::abilities::{Tell, Told};

use crate::battle_fx::{BattleFx, BattleFxRoot};
use crate::battle_rings::CombatantRing;
use crate::turn_preview::{broken, burst_by_aiming};
use crate::{BattleData, BattleMenu};

/// Half the width of the crack's quad and half the side of a mark's, as `threat.wesl` has them.
const HALF_WIDTH: f32 = 0.9;
const REACH: f32 = 2.2;
/// Clear of the health rings at both ends.
const RING_EDGE: f32 = 0.95;
/// Clear of the eye as well.
const EYE_EDGE: f32 = 2.15;
const LIFT: f32 = 0.05;
const SHATTER_SECS: f32 = 0.55;
const LANDING_SECS: f32 = 0.28;
/// How long a target takes to close on whoever it is for.
const TARGET_SECS: f32 = 0.45;
/// How far a mark comes out while Tansy holds the fight to explain it, and how fast. One that has
/// only just begun has nothing to see.
const EXPLAINED: f32 = 0.5;
const EXPLAINED_SECS: f32 = 0.5;
/// Plates come off this many to the second.
const PLATES_OFF: f32 = 5.0;

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
pub(crate) struct ThreatMat {
    /// `(how far along, how much is broken, seconds, seed)`.
    #[uniform(100)]
    pub(crate) params: Vec4,
    /// `(0 the crack or 1 the mark, length, tell, how it is ending)`.
    #[uniform(100)]
    pub(crate) shape: Vec4,
    /// `(plates left, plates it had, the hero guards, it is aimed at)`.
    #[uniform(100)]
    pub(crate) more: Vec4,
}

impl Material for ThreatMat {
    fn fragment_shader() -> ShaderRef {
        "shaders/threat.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }
    /// It writes its own light, which the OIT path would take for an opaque card.
    fn enable_oit() -> bool {
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ending {
    Not,
    Shattered(f32),
    Landed(f32),
}

impl Ending {
    fn uniform(self) -> f32 {
        match self {
            Ending::Not => 0.0,
            Ending::Shattered(age) => (age / SHATTER_SECS).clamp(0.01, 1.0),
            Ending::Landed(age) => 1.0 + (age / LANDING_SECS).clamp(0.01, 1.0),
        }
    }
    fn older(self, dt: f32) -> Self {
        match self {
            Ending::Not => Ending::Not,
            Ending::Shattered(age) => Ending::Shattered(age + dt),
            Ending::Landed(age) => Ending::Landed(age + dt),
        }
    }
    fn over(self) -> bool {
        matches!(self, Ending::Shattered(a) if a >= SHATTER_SECS) || matches!(self, Ending::Landed(a) if a >= LANDING_SECS)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Piece {
    Crack,
    Mark,
}

#[derive(Component)]
pub(crate) struct Threat {
    who: String,
    /// Who it is for. A mark round the creature itself has nobody.
    target: Option<String>,
    tell: Tell,
    piece: Piece,
    ending: Ending,
    out: f32,
}

/// How far out to draw a mark that is `out` already, of a wind-up `along` its way. It never goes back.
fn come_out(out: f32, along: f32, explained: bool, dt: f32) -> f32 {
    let shown = if explained { (out + dt * EXPLAINED / EXPLAINED_SECS).min(EXPLAINED) } else { 0.0 };
    out.max(along).max(shown)
}

fn number(tell: Tell) -> f32 {
    match tell {
        Tell::Jaws => 0.0,
        Tell::Plates => 1.0,
        Tell::Eye => 2.0,
        Tell::Swell => 3.0,
    }
}

/// What `ThreatMat::shape.z` is for a target: past every `Tell`.
const TARGET: f32 = 4.0;

/// ...and for the plates a hero carries (DG-172).
const WORN: f32 = 5.0;
const RISE_SECS: f32 = 0.22;

/// A hero's plates: `left` runs down to how many stand, of the `had` it has shown.
#[derive(Component, Debug, PartialEq)]
pub(crate) struct Worn {
    who: String,
    left: f32,
    had: f32,
    risen: f32,
    room: f32,
}

impl Worn {
    /// `false` once there is nothing left to draw.
    fn step(&mut self, stand: f32, wheel: bool, dt: f32) -> bool {
        if stand > self.left {
            self.risen = 0.0;
            self.left = stand;
            self.had = self.had.max(stand);
        }
        self.left = (self.left - PLATES_OFF * dt).max(stand);
        if self.left == stand && stand > 0.0 {
            self.had = stand;
        }
        self.risen = (self.risen + dt / RISE_SECS).min(1.0);
        let to = f32::from(wheel);
        self.room += (to - self.room) * (12.0 * dt).min(1.0);
        self.left > 0.0
    }
}

pub(crate) fn drive_worn_plates(
    mut commands: Commands,
    time: Res<Time>,
    battle: Res<BattleData>,
    mut mats: ResMut<Assets<ThreatMat>>,
    mut meshes: ResMut<Assets<Mesh>>,
    rings: Query<(&CombatantRing, &GlobalTransform), Without<Worn>>,
    mut worn: Query<(Entity, &mut Worn, &mut Transform, &MeshMaterial3d<ThreatMat>)>,
) {
    let stand = |id: &str| {
        let c = battle.view(id).filter(|c| c.is_player && c.hp > 0)?;
        Some(crate::status_num(&c.statuses, "barrier:") as f32)
    };
    for (e, mut w, mut tf, mat) in &mut worn {
        let at = rings.iter().find(|(r, _)| r.id == w.who).map(|(_, tf)| tf.translation());
        let wheel = battle.active.as_deref() == Some(w.who.as_str());
        let (Some(at), Some(n)) = (at, stand(&w.who)) else {
            commands.entity(e).despawn();
            continue;
        };
        if !w.step(n, wheel, time.delta_secs()) {
            commands.entity(e).despawn();
            continue;
        }
        *tf = Transform::from_xyz(at.x, at.y + LIFT, at.z)
            .with_rotation(Quat::from_rotation_x(-FRAC_PI_2))
            .with_scale(Vec3::new(REACH * 2.0, REACH * 2.0, 1.0));
        if let Some(mut m) = mats.get_mut(&mat.0) {
            m.params.x = w.risen;
            m.params.z = time.elapsed_secs();
            m.more = Vec4::new(w.left, w.had, w.room, 0.0);
        }
    }
    for c in battle.combatants.iter().filter(|c| stand(&c.id).is_some_and(|n| n > 0.0)) {
        if worn.iter().any(|(_, w, ..)| w.who == c.id) {
            continue;
        }
        commands.spawn((
            BattleFxRoot,
            Worn { who: c.id.clone(), left: 0.0, had: 0.0, risen: 0.0, room: 0.0 },
            Mesh3d(meshes.add(Rectangle::new(1.0, 1.0))),
            MeshMaterial3d(mats.add(ThreatMat { shape: Vec4::new(1.0, 1.0, WORN, 0.0), ..default() })),
            (bevy::light::NotShadowCaster, crate::hd2d::NoShadowEver),
            Transform::from_scale(Vec3::ZERO),
        ));
    }
}

/// The target on the ground under whoever a pack has marked.
#[derive(Component)]
pub(crate) struct Target {
    who: String,
    since: f32,
}

pub(crate) fn mark_the_hunted(
    mut commands: Commands,
    time: Res<Time>,
    battle: Res<BattleData>,
    mut mats: ResMut<Assets<ThreatMat>>,
    mut meshes: ResMut<Assets<Mesh>>,
    rings: Query<(&CombatantRing, &GlobalTransform), Without<Target>>,
    mut targets: Query<(Entity, &mut Target, &mut Transform, &MeshMaterial3d<ThreatMat>)>,
) {
    let hunted = battle
        .combatants
        .iter()
        .find(|c| c.hp > 0 && c.statuses.iter().any(|s| s == meld_proto::statuses::HUNTED))
        .map(|c| c.id.as_str());
    for (e, mut target, mut tf, mat) in &mut targets {
        let at = rings.iter().find(|(r, _)| r.id == target.who).map(|(_, tf)| tf.translation());
        let (Some(at), true) = (at, hunted == Some(target.who.as_str())) else {
            commands.entity(e).despawn();
            continue;
        };
        target.since += time.delta_secs();
        *tf = Transform::from_xyz(at.x, at.y + LIFT, at.z)
            .with_rotation(Quat::from_rotation_x(-FRAC_PI_2))
            .with_scale(Vec3::new(REACH * 2.0, REACH * 2.0, 1.0));
        if let Some(mut m) = mats.get_mut(&mat.0) {
            m.params.x = (target.since / TARGET_SECS).min(1.0);
            m.params.z = time.elapsed_secs();
        }
    }
    if let Some(who) = hunted.filter(|w| !targets.iter().any(|(_, t, ..)| t.who == *w)) {
        commands.spawn((
            BattleFxRoot,
            Target { who: who.to_string(), since: 0.0 },
            Mesh3d(meshes.add(Rectangle::new(1.0, 1.0))),
            MeshMaterial3d(mats.add(ThreatMat { shape: Vec4::new(1.0, 1.0, TARGET, 0.0), ..default() })),
            (bevy::light::NotShadowCaster, crate::hd2d::NoShadowEver),
            Transform::from_scale(Vec3::ZERO),
        ));
    }
}

fn guards(c: &CombatantView) -> bool {
    c.statuses.iter().any(|s| s == "braced")
}

/// What is drawn for one wind-up: jaws round everybody it is for, the other marks round the
/// creature, and a crack if it is for one hero.
fn pieces(battle: &BattleData, who: &str, target: Option<&str>) -> Vec<(Tell, Piece, Option<String>)> {
    let Some(told) = battle.view(who).and_then(|c| Told::read(&c.statuses)) else { return Vec::new() };
    let up = |id: &&str| battle.view(id).is_some_and(|c| c.hp > 0);
    let target = target.filter(up).map(str::to_string);
    let mut out = Vec::new();
    if target.is_some() {
        out.push((told.tell, Piece::Crack, target.clone()));
    }
    match (told.tell, target) {
        (Tell::Jaws, Some(t)) => out.push((Tell::Jaws, Piece::Mark, Some(t))),
        (Tell::Jaws, None) => {
            let heroes = battle.combatants.iter().filter(|c| c.is_player && c.hp > 0);
            out.extend(heroes.map(|c| (Tell::Jaws, Piece::Mark, Some(c.id.clone()))));
        }
        (tell, _) => out.push((tell, Piece::Mark, None)),
    }
    out
}

/// Where the crack's quad lies: its middle, which way it runs, and how long it is.
fn run_between(from: Vec3, to: Vec3, clear: f32) -> (Vec3, Quat, f32) {
    let flat = Vec3::new(to.x - from.x, 0.0, to.z - from.z);
    let way = flat.normalize_or(Vec3::Z);
    let (a, b) = (from + way * clear, to - way * RING_EDGE);
    let turn = Quat::from_rotation_y((-way.z).atan2(way.x)) * Quat::from_rotation_x(-FRAC_PI_2);
    ((a + b) * 0.5, turn, (flat.length() - clear - RING_EDGE).max(0.4))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn drive_threats(
    mut commands: Commands,
    time: Res<Time>,
    battle: Res<BattleData>,
    menu: Res<BattleMenu>,
    run: Res<crate::TutorialRun>,
    mut fx: ResMut<BattleFx>,
    mut mats: ResMut<Assets<ThreatMat>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut quad: Local<Option<Handle<Mesh>>>,
    rings: Query<(&CombatantRing, &GlobalTransform), Without<Threat>>,
    mut threats: Query<(Entity, &mut Threat, &mut Transform, &MeshMaterial3d<ThreatMat>)>,
) {
    let standing = |id: &str| battle.view(id).is_some_and(|c| c.hp > 0);
    for w in &battle.windups {
        for (tell, piece, target) in pieces(&battle, &w.who, w.target.as_deref()) {
            let same = |t: &Threat| t.who == w.who && t.target == target && t.piece == piece && t.tell == tell;
            if threats.iter().any(|(_, t, ..)| same(t) && t.ending == Ending::Not) {
                continue;
            }
            let quad = quad.get_or_insert_with(|| meshes.add(Rectangle::new(1.0, 1.0)));
            let seed = w.who.bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b.into())) % 97;
            let plates = battle.view(&w.who).and_then(|c| Told::read(&c.statuses)).map_or(0.0, |t| t.of.into());
            let mat = mats.add(ThreatMat {
                params: Vec4::new(0.0, 0.0, 0.0, seed as f32 / 97.0),
                shape: Vec4::new(f32::from(piece == Piece::Mark), 1.0, number(tell), 0.0),
                more: Vec4::new(plates, plates, 0.0, 0.0),
            });
            commands.spawn((
                BattleFxRoot,
                Threat { who: w.who.clone(), target, tell, piece, ending: Ending::Not, out: 0.0 },
                Mesh3d(quad.clone()),
                MeshMaterial3d(mat),
                (bevy::light::NotShadowCaster, crate::hd2d::NoShadowEver),
                Transform::from_scale(Vec3::ZERO),
            ));
        }
    }
    let at = |id: &str| rings.iter().find(|(r, _)| r.id == id).map(|(_, tf)| tf.translation());
    for (e, mut threat, mut tf, mat) in &mut threats {
        let w = battle.windups.iter().find(|w| w.who == threat.who);
        let hero = threat.target.clone();
        // Jaws for everybody stay put while the wind-up names nobody.
        let turned = hero.is_some() && w.is_some_and(|w| w.target.is_some() && w.target != hero);
        if threat.ending == Ending::Not && (turned || hero.as_deref().is_some_and(|h| !standing(h))) {
            commands.entity(e).despawn();
            continue;
        }
        let guarded = threat.tell == Tell::Jaws && hero.as_deref().and_then(|h| battle.view(h)).is_some_and(guards);
        if threat.ending == Ending::Not && w.is_none() {
            let felled = !standing(&threat.who);
            let stopped = felled || battle.stopped.contains(&threat.who);
            let bitten = guarded && threat.piece == Piece::Mark;
            threat.ending = if stopped || bitten { Ending::Shattered(0.0) } else { Ending::Landed(0.0) };
            if felled || (stopped && threat.tell != Tell::Swell) {
                fx.shake = fx.shake.max(0.45);
            }
        }
        let met = |c: &CombatantView| c.statuses.iter().any(|s| s == meld_proto::abilities::TELL_MET_TOKEN);
        if threat.ending == Ending::Not && battle.view(&threat.who).is_some_and(met) {
            threat.ending = Ending::Shattered(0.0);
        }
        threat.ending = threat.ending.older(time.delta_secs());
        let (Some(from), Some(to)) = (at(&threat.who), at(hero.as_deref().unwrap_or(&threat.who))) else {
            commands.entity(e).despawn();
            continue;
        };
        if threat.ending.over() {
            commands.entity(e).despawn();
            continue;
        }
        let (middle, turn, len) = run_between(from, to, if threat.tell == Tell::Eye { EYE_EDGE } else { RING_EDGE });
        *tf = if threat.piece == Piece::Mark {
            Transform::from_xyz(to.x, to.y + LIFT, to.z)
                .with_rotation(Quat::from_rotation_x(-FRAC_PI_2))
                .with_scale(Vec3::new(REACH * 2.0, REACH * 2.0, 1.0))
        } else {
            Transform::from_translation(middle + Vec3::Y * LIFT)
                .with_rotation(turn)
                .with_scale(Vec3::new(len, HALF_WIDTH * 2.0, 1.0))
        };
        if let Some(mut m) = mats.get_mut(&mat.0) {
            m.params.z = time.elapsed_secs();
            m.shape.y = len;
            m.shape.w = threat.ending.uniform();
            if let Some(w) = w {
                let along = (1.0 - w.left / w.total.max(0.1)).clamp(0.0, 1.0);
                threat.out = come_out(threat.out, along, run.lesson.stop.is_some(), time.delta_secs());
                m.params.x = threat.out;
            }
            if let Some(c) = battle.view(&threat.who).filter(|_| threat.ending == Ending::Not) {
                m.params.y = broken(c).unwrap_or(0.0);
                if let Some(told) = Told::read(&c.statuses) {
                    m.more.x = (m.more.x - PLATES_OFF * time.delta_secs()).max(told.left.into());
                }
                m.more.z = f32::from(guarded);
                m.more.w = f32::from(burst_by_aiming(&battle, &menu, &threat.who));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_runs_from_the_creature_to_the_hero_and_lies_flat() {
        let (from, to) = (Vec3::new(-2.0, 0.1, -5.0), Vec3::new(3.0, 0.1, 4.0));
        let (middle, turn, len) = run_between(from, to, RING_EDGE);
        let tip = middle + turn * Vec3::X * len * 0.5;
        assert!((tip.distance(to) - RING_EDGE).abs() < 1e-3, "{tip}");
        assert!((turn * Vec3::Z).distance(Vec3::Y) < 1e-3, "it faces up");
    }

    #[test]
    fn the_shader_has_the_same_sizes() {
        let src = include_str!("../assets/shaders/threat.wesl");
        assert!(src.contains(&format!("HALF_WIDTH: f32 = {HALF_WIDTH:?};")));
        for (name, tell) in ["JAWS", "PLATES", "EYE", "SWELL"].into_iter().zip(Tell::ALL) {
            assert!(src.contains(&format!("const {name}: f32 = {:?};", number(tell))), "{name}");
        }
        assert!(src.contains(&format!("REACH: f32 = {REACH:?};")));
        assert!(src.contains(&format!("const TARGET: f32 = {TARGET:?};")));
        assert!(src.contains(&format!("const WORN: f32 = {WORN:?};")));
    }

    #[test]
    fn a_mark_can_be_seen_while_it_is_explained() {
        let held = (0..60).fold(0.0, |out, _| come_out(out, 0.0, true, 1.0 / 60.0));
        assert_eq!(held, EXPLAINED);
        assert_eq!(come_out(held, 0.02, false, 0.1), held, "it does not shut again");
        assert_eq!(come_out(held, 0.8, false, 0.1), 0.8);
        assert_eq!(come_out(0.0, 0.1, false, 0.1), 0.1, "one nobody explains keeps its own time");
    }

    #[test]
    fn a_plate_that_breaks_flies_off_and_the_last_one_leaves_nothing() {
        let mut w = Worn { who: "h1".into(), left: 0.0, had: 0.0, risen: 0.0, room: 0.0 };
        assert!(w.step(2.0, false, 0.01) && (w.left, w.had) == (2.0, 2.0));
        assert!(w.step(1.0, false, 0.05) && w.left < 2.0 && w.left > 1.0 && w.had == 2.0, "{w:?}");
        assert!(w.step(1.0, false, 1.0) && (w.left, w.had) == (1.0, 1.0));
        assert!(!w.step(0.0, false, 1.0));
    }

    fn fight(tell: &str) -> BattleData {
        let body = |id: &str, hp, statuses: &[&str]| CombatantView {
            id: id.into(),
            name: id.into(),
            hp,
            max_hp: 10,
            gauge: 0.0,
            is_player: id.starts_with('h'),
            player_id: None,
            level: 1,
            statuses: statuses.iter().map(|s| s.to_string()).collect(),
        };
        BattleData {
            combatants: vec![body("h1", 10, &[]), body("h2", 0, &[]), body("h3", 10, &[]), body("m", 10, &[tell])],
            ..default()
        }
    }

    #[test]
    fn jaws_are_round_whoever_has_to_guard_and_every_other_mark_is_round_the_creature() {
        let one = pieces(&fight("tell:jaws"), "m", Some("h1"));
        assert_eq!(one, [(Tell::Jaws, Piece::Crack, Some("h1".into())), (Tell::Jaws, Piece::Mark, Some("h1".into()))]);
        let all = pieces(&fight("tell:jaws"), "m", None);
        assert_eq!(all.iter().map(|(_, _, t)| t.as_deref()).collect::<Vec<_>>(), [Some("h1"), Some("h3")], "the standing");
        for (token, tell) in [("tell:plates:3:4", Tell::Plates), ("tell:eye", Tell::Eye), ("tell:swell", Tell::Swell)] {
            assert_eq!(pieces(&fight(token), "m", None), [(tell, Piece::Mark, None)]);
            assert_eq!(pieces(&fight(token), "m", Some("h1")).len(), 2, "and a crack to the hero it is for");
        }
        assert!(pieces(&fight("winding:0"), "m", None).is_empty(), "nothing answers it");
    }

    #[test]
    fn the_target_is_under_whoever_is_hunted_and_follows_the_mark() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<ThreatMat>()
            .insert_resource(fight("tell:eye"))
            .add_systems(Update, mark_the_hunted);
        for (i, id) in ["h1", "h3"].into_iter().enumerate() {
            app.world_mut().spawn((CombatantRing { id: id.into(), ..default() }, GlobalTransform::from_xyz(i as f32 * 3.0, 0.0, 0.0)));
        }
        let mut hunt = |who: Option<usize>| {
            for (i, c) in app.world_mut().resource_mut::<BattleData>().combatants.iter_mut().enumerate() {
                c.statuses.retain(|s| s != meld_proto::statuses::HUNTED);
                if Some(i) == who {
                    c.statuses.push(meld_proto::statuses::HUNTED.into());
                }
            }
            app.update();
            app.update();
            let mut q = app.world_mut().query::<(&Target, &Transform)>();
            q.iter(app.world()).map(|(t, tf)| (t.who.clone(), tf.translation.x)).collect::<Vec<_>>()
        };
        assert_eq!(hunt(Some(0)), [("h1".to_string(), 0.0)]);
        assert_eq!(hunt(Some(2)), [("h3".to_string(), 3.0)]);
        assert!(hunt(Some(1)).is_empty(), "they are down");
        assert!(hunt(None).is_empty());
    }

    #[test]
    fn stopped_and_landed_never_read_as_each_other() {
        assert!(Ending::Shattered(9.0).uniform() <= 1.0 && Ending::Landed(0.0).uniform() > 1.0);
    }
}

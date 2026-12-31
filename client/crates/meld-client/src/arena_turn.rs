//! The view turning to whatever pack is left. The room stays where it is: the camera swings
//! a quarter of a circle round the party, and everybody walks to their new places.

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;

use crate::battle::{BattleActor, BattleCam};
use crate::feel::BattleFeel;
use crate::hd2d::CharSprite;
use crate::BattleData;

/// Which way the camera looks into the room, and how far it has got with turning there.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Turn {
    quarters: i32,
    from: f32,
    t: f32,
}

impl Default for Turn {
    fn default() -> Self {
        Self { quarters: 0, from: 0.0, t: 1.0 }
    }
}

fn smooth(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

impl Turn {
    /// The packs on every side but this one are gone: 0 is the party's left, 1 its right, 3 behind it.
    pub(crate) fn face_side(&mut self, side: usize) {
        let by = match side {
            0 => 1,
            1 => -1,
            3 => 2,
            _ => return,
        };
        *self = Self { quarters: self.quarters + by, from: self.yaw(), t: 0.0 };
    }

    pub(crate) fn tick(&mut self, dt: f32, ttl: f32) {
        if self.t < 1.0 {
            self.t = (self.t + dt / ttl.max(0.01)).min(1.0);
        }
    }

    pub(crate) fn yaw(&self) -> f32 {
        self.from + (self.quarters as f32 * FRAC_PI_2 - self.from) * smooth(self.t)
    }

    /// Where a place in the ordinary layout, with the enemy to the north, is in the room.
    pub(crate) fn place(&self, at: Vec3) -> Vec3 {
        Quat::from_rotation_y(self.quarters as f32 * FRAC_PI_2) * at
    }

    pub(crate) fn unplace(&self, at: Vec3) -> Vec3 {
        Quat::from_rotation_y(-self.quarters as f32 * FRAC_PI_2) * at
    }

    pub(crate) fn seat(&self, (at, facing): (Vec3, Vec2)) -> (Vec3, Vec2) {
        let way = self.place(Vec3::new(facing.x, 0.0, facing.y));
        (self.place(at), Vec2::new(way.x, way.z))
    }

    /// The camera's place in the ordinary layout, swung round to where it is looking from.
    pub(crate) fn swing(&self, view: Transform) -> Transform {
        let mut view = view;
        view.rotate_around(Vec3::ZERO, Quat::from_rotation_y(self.yaw()));
        view
    }
}

/// Where everybody stood when the arena was last laid out again.
#[derive(Resource, Default)]
pub(crate) struct Stood(pub(crate) HashMap<String, Vec3>);

/// On its way from where it stood to its new place.
#[derive(Component)]
pub(crate) struct Walking {
    from: Vec3,
    to: Vec3,
    t: f32,
    /// Which way they face once they are there.
    faces: Option<Vec2>,
}

/// Nobody is put down anywhere: whoever was already here sets off from where they stood.
pub(crate) fn walk_to_places(
    mut commands: Commands,
    time: Res<Time>,
    feel: Res<BattleFeel>,
    mut stood: ResMut<Stood>,
    mut fresh: Query<(Entity, &BattleActor, &mut Transform, Option<&mut CharSprite>), (Added<BattleActor>, Without<Walking>)>,
    mut walkers: Query<(Entity, &mut Transform, &mut Walking, Option<&mut CharSprite>)>,
) {
    for (e, body, mut tf, mut sprite) in &mut fresh {
        if let Some(from) = stood.0.remove(&body.id).filter(|f| f.distance(tf.translation) > 0.02) {
            let faces = sprite.as_ref().and_then(|s| s.locked);
            // A hero backs into place with an eye on the pack; a creature looks where it is going.
            if let Some(s) = sprite.as_mut().filter(|_| body.class.is_empty() && faces.is_some()) {
                s.locked = (tf.translation - from).xz().try_normalize();
            }
            commands.entity(e).insert(Walking { from, to: tf.translation, t: 0.0, faces });
            tf.translation = from;
        }
    }
    let dt = time.delta_secs().min(0.05);
    for (e, mut tf, mut walk, sprite) in &mut walkers {
        walk.t = (walk.t + dt / feel.turn_ttl.max(0.01)).min(1.0);
        tf.translation = walk.from.lerp(walk.to, smooth(walk.t));
        if walk.t >= 1.0 {
            if let Some(mut s) = sprite {
                s.locked = walk.faces;
            }
            commands.entity(e).remove::<Walking>();
        }
    }
}

pub(crate) fn turn_the_view(time: Res<Time>, feel: Res<BattleFeel>, mut cam: ResMut<BattleCam>) {
    cam.turn.tick(time.delta_secs().min(0.05), feel.turn_ttl);
}

pub(crate) fn forget(mut stood: ResMut<Stood>) {
    stood.0.clear();
}

/// `MELD_BATTLE=surrounded MELD_TURN=1`: every five seconds the pack the party faces falls,
/// or the fallen come back in behind it.
pub(crate) fn mock_turn(time: Res<Time>, mut battle: ResMut<BattleData>, mut beat: Local<u32>) {
    if !crate::flags::battle_mockup_flag() || std::env::var("MELD_TURN").is_err() {
        return;
    }
    let now = (time.elapsed_secs() / 5.0) as u32;
    if now == *beat {
        return;
    }
    *beat = now;
    let front = |c: &meld_client::net::CombatantView| crate::battle::front_of(c);
    let foes = || battle.combatants.iter().filter(|c| !c.is_player);
    let up: std::collections::BTreeSet<usize> = foes().filter(|c| c.hp > 0).map(front).collect();
    let next = foes().map(front).max().unwrap_or(0) + 1;
    for c in battle.combatants.iter_mut().filter(|c| !c.is_player) {
        if up.len() > 1 && c.hp > 0 && Some(&front(c)) == up.first() {
            c.hp = 0;
        } else if up.len() == 1 && c.hp == 0 {
            c.hp = c.max_hp;
            c.statuses.retain(|s| !s.starts_with("front:"));
            c.statuses.push(format!("front:{next}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    #[test]
    fn the_pack_that_is_left_ends_up_straight_ahead() {
        for (side, stands) in [(0, Vec3::NEG_X), (1, Vec3::X), (2, Vec3::NEG_Z), (3, Vec3::Z)] {
            for before in [0, 1, -1] {
                let mut turn = Turn { quarters: before, from: before as f32 * FRAC_PI_2, t: 1.0 };
                let pack = turn.place(stands * 7.0);
                turn.face_side(side);
                assert!(pack.normalize().distance(turn.place(Vec3::NEG_Z)) < 1e-4, "side {side} from {before}");
                assert!(turn.unplace(pack).distance(Vec3::NEG_Z * 7.0) < 1e-3);
                for _ in 0..120 {
                    turn.tick(DT, 1.2);
                }
                let cam = turn.swing(crate::battle::battle_view(1.0, 0.4));
                assert!(cam.forward().with_y(0.0).normalize().distance(pack.normalize()) < 1e-3);
            }
        }
    }

    #[test]
    fn the_camera_never_jumps_even_when_turned_again_half_way() {
        let mut turn = Turn::default();
        turn.face_side(0);
        let mut was = turn.yaw();
        for i in 0..200 {
            if i == 30 {
                turn.face_side(1);
            }
            turn.tick(DT, 1.2);
            assert!((turn.yaw() - was).abs() < 0.06, "frame {i}: {was} to {}", turn.yaw());
            was = turn.yaw();
        }
        assert!(was.abs() < 1e-4, "round and back again");
    }

    #[test]
    fn whoever_was_here_walks_and_whoever_is_new_is_simply_there() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(DT)))
            .init_resource::<BattleFeel>()
            .insert_resource(Stood([("a".to_string(), Vec3::new(-7.0, 0.0, 1.0))].into()))
            .add_systems(Update, walk_to_places);
        let body = |id: &str| BattleActor { id: id.into(), class: String::new(), dying: false };
        let home = Vec3::new(1.0, 0.0, -4.5);
        let a = app.world_mut().spawn((body("a"), Transform::from_translation(home))).id();
        let b = app.world_mut().spawn((body("b"), Transform::from_translation(home))).id();
        let at = |app: &App, e| app.world().get::<Transform>(e).unwrap().translation;
        let mut was = Vec3::new(-7.0, 0.0, 1.0);
        for i in 0..120 {
            app.update();
            let now = at(&app, a);
            assert!(now.distance(was) < 0.5, "frame {i}: {was} to {now}");
            assert_eq!(at(&app, b), home);
            was = now;
        }
        assert_eq!(was, home);
        assert!(app.world().get::<Walking>(a).is_none());
    }

    /// A creature sent to a new place looks where it is walking, and then the way that place faces.
    #[test]
    fn a_creature_faces_the_party_again_once_it_has_walked_to_its_place() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(DT)))
            .init_resource::<BattleFeel>()
            .insert_resource(Stood([("a".to_string(), Vec3::new(7.0, 0.0, -4.5))].into()))
            .add_systems(Update, walk_to_places);
        let still: [Handle<Image>; 8] = Default::default();
        let frames = crate::hd2d::CharacterFrames { idle: still, walk: Default::default(), clips: Default::default(), glow: None, dyed: None, coat: None };
        let home = Vec3::new(1.0, 0.0, -4.5);
        let mut sprite = CharSprite::new(frames, Handle::default(), home);
        sprite.locked = Some(Vec2::Y);
        let body = BattleActor { id: "a".into(), class: String::new(), dying: false };
        let a = app.world_mut().spawn((body, Transform::from_translation(home), sprite)).id();
        let looks = |app: &App| app.world().get::<CharSprite>(a).unwrap().locked;
        app.update();
        assert_eq!(looks(&app), Some(Vec2::NEG_X));
        for _ in 0..120 {
            app.update();
        }
        assert_eq!(looks(&app), Some(Vec2::Y));
    }
}

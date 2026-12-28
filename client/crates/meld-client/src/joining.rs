//! Somebody walking up to join the party in the middle of a dive (DG-107). The server has seated
//! them already; until they have come up and said so they walk their own way here.

use bevy::prelude::*;

use crate::world_render::DungeonSceneRes;
use crate::{glass, PartyFollower, Session, WorldEntity};

/// How fast they fall in behind the leader, against how far behind they are.
const HURRY: f32 = 6.0;
const IN_LINE: f32 = 0.12;
/// Past this the leader took a stair or a gate, and they are simply there.
const LOST: f32 = 14.0;
/// Longer than anybody takes to fall in.
const LATEST: f32 = 4.0;
const HEAD: f32 = 2.35;

#[derive(Debug, Clone)]
pub(crate) struct Newcomer {
    pub(crate) slot: usize,
    pub(crate) name: String,
    pub(crate) says: String,
    /// Where they walk, on the ground.
    pub(crate) path: Vec<Vec2>,
    pub(crate) walk: f32,
    pub(crate) says_for: f32,
    pub(crate) t: f32,
    pub(crate) in_line: bool,
}

impl Newcomer {
    fn walked_to(&self) -> Option<Vec2> {
        let (first, last) = (*self.path.first()?, *self.path.last()?);
        if self.t >= self.walk {
            return Some(last);
        }
        let long: f32 = self.path.windows(2).map(|w| w[0].distance(w[1])).sum();
        let mut left = long * self.t / self.walk;
        for w in self.path.windows(2) {
            let span = w[0].distance(w[1]);
            if span >= left {
                return Some(w[0].lerp(w[1], if span > 0.0 { left / span } else { 1.0 }));
            }
            left -= span;
        }
        Some(if long > 0.0 { last } else { first })
    }

    pub(crate) fn walking(&self) -> bool {
        self.t < self.walk
    }

    fn done(&self) -> bool {
        let said = self.t >= self.walk + self.says_for;
        said && (self.in_line || self.t >= self.walk + self.says_for + LATEST)
    }
}

#[derive(Resource, Default)]
pub(crate) struct Joining(pub(crate) Option<Newcomer>);

impl Joining {
    pub(crate) fn is(&self, slot: usize) -> bool {
        self.0.as_ref().is_some_and(|n| n.slot == slot)
    }

    /// Where the hero in `slot` starts, if they are still on their way.
    pub(crate) fn from(&self, slot: usize, height: f32) -> Option<Vec3> {
        let at = self.0.as_ref().filter(|n| n.slot == slot)?.walked_to()?;
        Some(Vec3::new(at.x, height, at.y))
    }

    /// Where the hero in `slot` is now, who was at `at` and belongs at `place`.
    pub(crate) fn step(&mut self, slot: usize, at: Vec3, place: Vec3, dt: f32) -> Option<Vec3> {
        let n = self.0.as_mut().filter(|n| n.slot == slot)?;
        if n.walking() {
            let to = n.walked_to()?;
            return Some(Vec3::new(to.x, place.y, to.y));
        }
        let gap = (place - at).with_y(0.0);
        let step = HURRY * dt * (1.0 + gap.length() * 0.5);
        n.in_line = gap.length() <= step.max(IN_LINE);
        Some(if n.in_line { place } else { (at + gap.normalize() * step).with_y(place.y) })
    }
}

#[derive(Component)]
pub(crate) struct NewcomerSays;

pub(crate) fn come_along(
    time: Res<Time>,
    dungeon: Res<DungeonSceneRes>,
    session: Res<Session>,
    lead: Query<(&WorldEntity, &Transform)>,
    mut joining: ResMut<Joining>,
    mut on: Local<Option<(bool, u32)>>,
) {
    if joining.0.is_none() {
        *on = None;
        return;
    }
    let Some(at) = lead.iter().find(|(w, _)| w.0 == session.player_id).map(|(_, t)| t.translation) else { return };
    let here = (dungeon.active, dungeon.floor);
    let moved = on.get_or_insert(here) != &here;
    let Some(n) = joining.0.as_mut() else { return };
    n.t += time.delta_secs().min(0.05);
    let far = n.walked_to().is_none_or(|p| p.distance(Vec2::new(at.x, at.z)) > LOST);
    if moved || far || n.done() {
        joining.0 = None;
    }
}

pub(crate) fn forget(mut joining: ResMut<Joining>) {
    joining.0 = None;
}

/// What they say when they get here, over their head.
pub(crate) fn speak(
    mut commands: Commands,
    joining: Res<Joining>,
    cam: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    bodies: Query<(&PartyFollower, &GlobalTransform)>,
    mut said: Query<(Entity, &mut Node, &ComputedNode), With<NewcomerSays>>,
) {
    let who = joining.0.as_ref().filter(|n| !n.walking() && n.t < n.walk + n.says_for);
    let at = who.and_then(|n| {
        let (_, body) = bodies.iter().find(|(f, _)| f.slot == n.slot)?;
        let (cam, cam_tf) = cam.iter().next()?;
        cam.world_to_viewport(cam_tf, body.translation() + Vec3::Y * HEAD).ok()
    });
    let (Some(n), Some(at)) = (who, at) else {
        for (e, ..) in &said {
            commands.entity(e).despawn();
        }
        return;
    };
    if let Ok((_, mut node, drawn)) = said.single_mut() {
        let size = drawn.size() * drawn.inverse_scale_factor();
        let (left, top) = (Val::Px((at.x - size.x * 0.5).round()), Val::Px((at.y - size.y).round()));
        if size.x > 0.0 && (node.left != left || node.top != top) {
            (node.left, node.top) = (left, top);
        }
        return;
    }
    commands
        .spawn((
            NewcomerSays,
            Node { position_type: PositionType::Absolute, left: Val::Px(-2000.0), top: Val::Px(0.0), max_width: Val::Px(340.0), ..default() },
            GlobalZIndex(20),
        ))
        .with_children(|p| {
            p.spawn(glass::hud(Val::Auto)).with_children(|p| {
                p.spawn(glass::text(n.name.clone(), 14.0, glass::TITLE));
                p.spawn(glass::text(n.says.clone(), 18.0, glass::TEXT));
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn newcomer() -> Newcomer {
        Newcomer {
            slot: 2,
            name: "Sable".into(),
            says: "Better if I go with you.".into(),
            path: vec![Vec2::new(8.0, 0.0), Vec2::new(4.0, 0.0), Vec2::new(4.0, 3.0)],
            walk: 3.0,
            says_for: 2.0,
            t: 0.0,
            in_line: false,
        }
    }

    #[test]
    fn they_walk_the_whole_way_fall_in_and_are_never_seen_to_jump() {
        let mut joining = Joining(Some(newcomer()));
        let mut at = joining.from(2, 0.0).unwrap();
        assert_eq!(at, Vec3::new(8.0, 0.0, 0.0));
        for i in 0..600 {
            let Some(n) = joining.0.as_mut() else { break };
            n.t += DT;
            if n.done() {
                assert!(n.in_line);
                joining.0 = None;
                break;
            }
            // The leader has walked on in the meantime.
            let place = Vec3::new(1.0 - i as f32 * DT, 0.0, 3.0);
            let next = joining.step(2, at, place, DT).unwrap();
            assert!(next.distance(at) < 0.5, "frame {i}: {at} to {next}");
            at = next;
        }
        assert!(joining.0.is_none(), "they fell in");
        assert!(at.distance(Vec3::new(1.0 - 5.0, 0.0, 3.0)) < 0.3, "{at}");
    }

    #[test]
    fn only_the_newcomer_is_steered_and_a_way_of_one_step_is_no_trouble() {
        let mut joining = Joining(Some(Newcomer { path: vec![Vec2::ONE], walk: 0.0, ..newcomer() }));
        assert!(joining.step(1, Vec3::ZERO, Vec3::X, DT).is_none());
        assert_eq!(joining.from(2, 0.5), Some(Vec3::new(1.0, 0.5, 1.0)));
        assert!(joining.step(2, Vec3::ZERO, Vec3::X, DT).is_some());
    }
}

//! The blow that ends a fight with a boss (DG-185): everything stops, runs on slowly, and the view
//! leans in with the color gone from all but the boss, whose own death then plays ([`crate::deaths`]).
//! Looks only. The fight is over by then, and the server's clock never changes.

use bevy::prelude::*;
use bevy::time::{Real, Virtual};

use crate::battle::{BattleActor, Dissolving};
use crate::deaths::Deaths;
use crate::feel::BattleFeel;
use crate::stature::Reach;
use crate::{BattleData, Screen};

/// Seconds, as the player counts them: stopped, slow, and coming back up to speed.
const STILL: f32 = 0.14;
const SLOW: f32 = 1.15;
const WAKES: f32 = 0.65;
/// What share of its pace the picture keeps, stopped and slow.
const STOPPED: f32 = 0.02;
const SLOWED: f32 = 0.24;
/// The view leans in over the first, holds until the second, and is back after the third.
const LEANS: f32 = 0.32;
const HOLDS: f32 = 2.1;
const BACK: f32 = 1.1;

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn pace(age: f32) -> f32 {
    if age < STILL {
        STOPPED
    } else {
        SLOWED + (1.0 - SLOWED) * smooth((age - STILL - SLOW) / WAKES)
    }
}

fn lean(age: f32) -> f32 {
    smooth(age / LEANS) * (1.0 - smooth((age - HOLDS) / BACK))
}

#[derive(Resource, Default)]
pub(crate) struct Finisher {
    foe: Option<String>,
    age: f32,
    /// The middle of the boss, and half its height.
    body: Option<(Vec3, f32)>,
    strength: f32,
}

impl Finisher {
    /// Where to look, half the height of what is there, and how much of all this to draw, 0 to 1.
    pub(crate) fn focus(&self) -> Option<(Vec3, f32, f32)> {
        let much = self.foe.as_ref().map_or(0.0, |_| lean(self.age) * self.strength);
        self.body.filter(|_| much > 0.0).map(|(at, half)| (at, half, much))
    }

    /// The battle camera, closer to the boss and turned a little toward it.
    pub(crate) fn lean_in(&self, view: &mut Transform) {
        let Some((at, _, much)) = self.focus() else { return };
        view.translation = view.translation.lerp(at, 0.36 * much);
        view.rotation = view.rotation.slerp(view.looking_at(at, Vec3::Y).rotation, 0.55 * much);
    }
}

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Finisher>()
        .add_systems(
            Update,
            drive
                .after(crate::deaths::mark_dying)
                .after(crate::battle::sync_battle_actors)
                .before(crate::battle::battle_camera)
                .run_if(in_state(Screen::Battle)),
        )
        .add_systems(OnExit(Screen::Battle), forget);
}

fn drive(
    real: Res<Time<Real>>,
    mut picture: ResMut<Time<Virtual>>,
    mut battle: ResMut<BattleData>,
    feel: Res<BattleFeel>,
    deaths: Res<Deaths>,
    mut now: ResMut<Finisher>,
    bodies: Query<(&BattleActor, &GlobalTransform, &Reach), With<Dissolving>>,
) {
    let foe = deaths.last_blow(&battle).filter(|_| feel.finisher > 0.0);
    if foe.is_none() && now.foe.is_none() {
        return;
    }
    let started = now.foe.is_none();
    if started {
        *now = Finisher { foe, strength: feel.finisher.min(1.0), ..default() };
    } else if foe.is_none() {
        *now = Finisher::default();
        picture.set_relative_speed(1.0);
        return;
    } else {
        now.age = deaths.held().unwrap_or(now.age + real.delta_secs());
        now.foe = foe;
    }
    if battle.active.is_some() || !battle.ready.is_empty() {
        battle.active = None;
        battle.ready.clear();
    }
    let id = now.foe.clone().unwrap_or_default();
    if let Some((_, at, reach)) = bodies.iter().find(|(a, ..)| a.id == id) {
        let half = reach.0 * 0.5;
        now.body = Some((at.translation() + Vec3::Y * half, half));
    }
    let want = pace(now.age);
    if picture.relative_speed() != want {
        picture.set_relative_speed(want);
    }
}

fn forget(mut now: ResMut<Finisher>, mut picture: ResMut<Time<Virtual>>) {
    *now = Finisher::default();
    picture.set_relative_speed(1.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stops_then_wakes_and_never_runs_faster_than_life() {
        assert_eq!(pace(0.0), STOPPED);
        assert_eq!(pace(STILL + SLOW * 0.5), SLOWED);
        assert_eq!(pace(STILL + SLOW + WAKES), 1.0);
        let all: Vec<f32> = (0..400).map(|i| pace(i as f32 * 0.01)).collect();
        assert!(all.windows(2).all(|w| w[0] <= w[1]) && all.iter().all(|p| *p > 0.0 && *p <= 1.0));
    }

    /// The time it takes from the player: how much later the death ends than it would have.
    #[test]
    fn it_costs_the_player_under_two_seconds() {
        let lost: f32 = (0..400).map(|i| (1.0 - pace(i as f32 * 0.01)) * 0.01).sum();
        assert!((0.8..2.0).contains(&lost), "{lost}");
        assert_eq!(lean(HOLDS + BACK), 0.0);
        assert_eq!(lean((LEANS + HOLDS) * 0.5), 1.0);
    }

    #[test]
    fn the_view_comes_closer_and_goes_back_to_where_it_was() {
        let at = Vec3::new(1.0, 1.5, -4.0);
        let from = Transform::from_xyz(0.0, 9.0, 11.0).looking_at(Vec3::ZERO, Vec3::Y);
        let view = |age: f32| {
            let mut t = from;
            Finisher { foe: Some("x".into()), age, body: Some((at, 1.5)), strength: 1.0 }.lean_in(&mut t);
            t
        };
        assert!(view(1.0).translation.distance(at) < from.translation.distance(at) * 0.7);
        assert!(view(1.0).translation.y > at.y, "it went under the floor");
        assert_eq!(view(HOLDS + BACK), from);
    }
}

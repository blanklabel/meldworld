//! How much of its picture a boss fills, and the room a fight's camera leaves for it (DG-92).
use bevy::prelude::*;

use crate::battle::battle_view;
use crate::hd2d::{SPRITE_BOTTOM_PAD, SPRITE_QUAD_HEIGHT};

/// Shares of the picture left empty: below the feet, above the head, and above the highest point
/// any of its clips reaches.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) struct ArtSpan {
    pub(crate) foot: f32,
    pub(crate) head: f32,
    pub(crate) reach: f32,
}

impl Default for ArtSpan {
    fn default() -> Self {
        ArtSpan { foot: SPRITE_BOTTOM_PAD, head: SPRITE_BOTTOM_PAD, reach: SPRITE_BOTTOM_PAD }
    }
}

const SPANS: &[(&str, f32, f32, f32)] = &[
    ("ashenleviathan", 0.194, 0.206, 0.161),
    ("cogwright", 0.027, 0.027, 0.027),
    ("gloamhound", 0.244, 0.156, 0.111),
    ("hollowbishop", 0.258, 0.250, 0.208),
    ("ironmaw", 0.261, 0.144, 0.141),
    ("nestiph", 0.039, 0.039, 0.0),
    ("ometus", 0.020, 0.020, 0.0),
    ("pyrewarden", 0.254, 0.258, 0.167),
    ("rustfang", 0.133, 0.222, 0.120),
    ("sepulcher", 0.278, 0.194, 0.133),
    ("slake", 0.035, 0.035, 0.0),
    ("termina", 0.023, 0.023, 0.020),
    ("vatmother", 0.027, 0.027, 0.027),
    ("velvetmaw", 0.027, 0.020, 0.020),
];

pub(crate) fn span_of(boss: &str) -> ArtSpan {
    SPANS
        .iter()
        .find(|(k, ..)| *k == boss)
        .map_or_else(ArtSpan::default, |&(_, foot, head, reach)| ArtSpan { foot, head, reach })
}

impl ArtSpan {
    /// The middle of a quad `height` tall whose art stands on the ground.
    pub(crate) fn centre(self, height: f32) -> f32 {
        height * (0.5 - self.foot)
    }

    pub(crate) fn head_y(self, height: f32) -> f32 {
        height * (1.0 - self.foot - self.head)
    }

    fn reach_y(self, height: f32) -> f32 {
        height * (1.0 - self.foot - self.reach)
    }

    /// Head and feet on the unscaled quad.
    pub(crate) fn ends(self) -> (f32, f32) {
        (SPRITE_QUAD_HEIGHT * (0.5 - self.head), SPRITE_QUAD_HEIGHT * (self.foot - 0.5))
    }
}

/// The highest a body reaches above its feet. On the root, which stays put when the body lunges.
#[derive(Component, Clone, Copy)]
pub(crate) struct Reach(pub(crate) f32);

impl Reach {
    /// A little over, since a body swells while it winds up.
    pub(crate) fn of(span: ArtSpan, height: f32) -> Self {
        Reach(span.reach_y(height) * 1.1)
    }
}

const FURTHEST: f32 = 1.6;

/// How far down the picture `at` is seen, 0 at the top and 1 at the bottom.
fn down(view: &Transform, at: Vec3, fov: f32) -> f32 {
    let p = view.rotation.inverse() * (at - view.translation);
    0.5 + 0.5 * p.y / (p.z * (fov * 0.5).tan())
}

/// The nearest camera distance and aim that keep every one of `tops` below `bar`, a share of the
/// picture. The party's `feet` stay at the height they were at, so the command wheel keeps its room.
pub(crate) fn make_room(at: Vec2, feet: f32, tops: &[Vec3], bar: f32, fov: f32) -> Vec2 {
    let feet = Vec3::new(0.0, 0.0, feet);
    let keep = down(&battle_view(at.x, at.y), feet, fov);
    let mut now = at;
    while now.x < at.x * FURTHEST {
        let view = battle_view(now.x, now.y);
        if tops.iter().all(|t| down(&view, *t, fov) >= bar) {
            break;
        }
        now.x += 0.02;
        let (mut far, mut near) = (at.y - 12.0, at.y);
        for _ in 0..18 {
            let mid = (far + near) * 0.5;
            if down(&battle_view(now.x, mid), feet, fov) > keep { far = mid } else { near = mid }
        }
        now.y = near;
    }
    now
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world_render::{boss_clips, boss_keys};

    /// Empty rows above and below the art, as shares of the picture.
    fn empty(path: &std::path::Path) -> (f32, f32) {
        let kind = bevy::image::ImageType::Extension("png");
        let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let image = Image::from_buffer(&bytes, kind, default(), true, default(), default()).unwrap();
        let (w, h) = (image.width() as usize, image.height() as usize);
        let px = image.data.as_ref().unwrap();
        let drawn = |y: &usize| (0..w).any(|x| px[(y * w + x) * 4 + 3] > 127);
        let (top, foot) = ((0..h).find(drawn).unwrap(), (0..h).rev().find(drawn).unwrap());
        (top as f32 / h as f32, (h - 1 - foot) as f32 / h as f32)
    }

    /// Termina stood in the ground to the knees: every picture was taken to be a quarter empty
    /// below the feet, and the Still Point's fill theirs.
    #[test]
    fn every_boss_stands_on_its_own_feet() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/bosses");
        // The All-Father is placed by his own fight.
        for key in boss_keys().filter(|k| !k.starts_with("allfather")) {
            let (span, dir) = (span_of(key), dir.join(key));
            let (head, foot) = empty(&dir.join("rotations/south.png"));
            let reach = boss_clips(key)
                .iter()
                .flat_map(|(clip, n, _)| (0..*n).map(move |f| format!("animations/{clip}/south/frame_{f:03}.png")))
                .map(|f| empty(&dir.join(f)).0)
                .fold(head, f32::min);
            let real = ArtSpan { foot, head, reach };
            let off = [(span.foot, foot), (span.head, head), (span.reach, reach)];
            assert!(off.iter().all(|(a, b)| (a - b).abs() < 0.025), "{key} is {real:?}, not {span:?}");
        }
    }

    #[test]
    fn no_boss_is_hidden_by_the_turn_bar() {
        let fov = crate::hd2d::Look::default().fov.to_radians();
        let at = Vec2::new(1.0, 0.4);
        let feet = Vec3::new(0.0, 0.0, 3.7);
        // Three rails, in a short window and a tall one.
        for bar in [139.0 / 720.0, 139.0 / 1440.0] {
            for key in boss_keys() {
                let top = Vec3::new(0.0, Reach::of(span_of(key), 3.75).0, -4.5);
                let now = make_room(at, feet.z, &[top], bar, fov);
                let view = battle_view(now.x, now.y);
                assert!(down(&view, top, fov) >= bar, "{key} is behind the bar at {now}");
                assert!(now.x <= 1.4, "{key} is seen from too far off: {now}");
                let moved = down(&view, feet, fov) - down(&battle_view(at.x, at.y), feet, fov);
                assert!(moved.abs() < 0.005, "the party moved by {moved}");
            }
            let boar = Vec3::new(0.0, Reach::of(ArtSpan::default(), 2.5).0, -4.5);
            assert_eq!(make_room(at, feet.z, &[boar], bar, fov), at, "an ordinary fight is framed as it was");
        }
    }
}

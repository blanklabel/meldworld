//! The Pyrewarden's later lines (DG-212): one that jumps from hero to hero as fire does, and one
//! burning from both ends.

use super::*;

const FIRE: Vec3 = Vec3::new(3.0, 1.05, 0.22);
const BLUE: Vec3 = Vec3::new(0.35, 1.7, 2.8);

/// A fire standing on somebody: a glow, and sparks off the top of it.
fn on_somebody(c: &Scene, page: &mut Page, spot: Spot, rgb: Vec3, hot: f32, seen: f32, stream: u32) {
    let tall = spot.tall;
    let beat = 0.85 + 0.15 * (c.t * 11.0).sin();
    page.prop(Part::Glow, spot.at, Vec2::new(3.0, 3.8) * tall * mix(0.7, 1.15, hot), 0.0, [0.0; 3], rgb, seen * mix(0.35, 0.75, hot) * beat);
    page.prop(Part::Glow, spot.at + Vec2::Y * tall * 0.95, Vec2::new(4.4, 1.5) * tall, 0.0, [0.0; 3], rgb, seen * 0.6);
    c.bits(page, 10 + (14.0 * hot) as usize, stream, |k, u| {
        let at = spot.at + Vec2::new(swing(k, stream + 2) * tall * 0.75 * (1.0 - 0.5 * u) + (u * 8.0 + k as f32).sin() * tall * 0.10, tall * (0.75 - u * 2.3));
        (at, tall * mix(0.34, 0.08, u), rgb.lerp(rgb * 0.5, u), (1.0 - u) * c.act * mix(0.6, 1.0, hot), true)
    });
}

pub(super) fn passed(c: &Scene, page: &mut Page) {
    let (show, stage, cap, s) = (c.show, c.stage, c.cap, c.s);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.0), show.end(Phase::Missed, 0.0, 0.9));
    let fade = smooth((good.max(bad) - 0.62) / 0.38);
    let seen = c.alpha * c.act * (1.0 - fade);
    let near = 1.0 - show.left;
    let over = show.over.is_some();
    let hero = stage.marked.or(stage.was).unwrap_or(Spot { at: stage.size * Vec2::new(0.62, 0.68), tall: 60.0 * s });
    let boss = stage.boss.unwrap_or(Spot { at: stage.size * Vec2::new(0.5, 0.28), tall: 90.0 * s });
    let from = stage.was.unwrap_or(boss);
    let leap = if over { 1.0 } else { smooth(show.swung.min(show.age - show.row.hold) / 0.45) };
    let calm = 1.0 - 0.55 * show.braced;
    if leap < 1.0 {
        for k in 0..7usize {
            let u = (leap - k as f32 * 0.05).clamp(0.0, 1.0);
            let at = from.at.lerp(hero.at, u) - Vec2::Y * (u * PI).sin() * 150.0 * s;
            page.prop(Part::Glow, at, Vec2::splat((120.0 - 13.0 * k as f32) * s), 0.0, [0.0; 3], FIRE, seen * (0.9 - 0.11 * k as f32));
        }
    } else if !over {
        on_somebody(c, page, hero, FIRE, near * calm, seen, 391);
    }
    page.prop(Part::Glow, boss.at - Vec2::Y * boss.tall * 0.05, Vec2::splat(boss.tall * (1.5 + 0.25 * (c.t * 4.0).sin())), 0.0, [0.0; 3], Vec3::new(2.4, 1.5, 0.6), seen * if over { 0.0 } else { 0.55 });
    let burn = if over { smooth(bad) * (1.0 - bad) } else { mix(0.30, 0.95, near) * calm };
    let pose = |i: usize| {
        let flat = c.plain(i);
        let lean = ((hero.at.x - flat.at.x) / stage.size.x).clamp(-0.5, 0.5);
        let shiver = Vec2::new((c.t * 23.0 + i as f32 * 2.1).sin(), (c.t * 19.0 + i as f32).cos()) * cap * 0.05 * burn;
        let ash = (good - 0.3 * rand(i, 401)).max(0.0);
        Pose {
            at: flat.at + shiver + Vec2::Y * ash * ash * 1.6 * cap,
            lean: c.act * lean * 0.5,
            cap: flat.cap * (1.0 + 0.10 * show.kick + 0.6 * smooth(bad)),
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.9);
    }
    for i in 0..c.n() {
        page.flame(c.cell(i), &pose(i), (c.act * burn).max(smooth(bad)).min(1.2), rand(i, 402) * 9.0);
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i), [c.act * (0.35 + 0.65 * burn), smooth(good * 2.0), rand(i, 403) * 9.0]);
    }
    ring(page, hero.at, 420.0 * s, bad, FIRE);
    ring(page, boss.at, 900.0 * s, good, Vec3::new(1.6, 1.2, 0.8));
}

/// `Both`: his blue fire comes in from his end and the hero's from theirs, a blow at a time.
pub(super) fn both(c: &Scene, page: &mut Page) {
    let (show, stage, cap, s) = (c.show, c.stage, c.cap, c.s);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.0), show.end(Phase::Missed, 0.0, 0.9));
    let fade = smooth((good.max(bad) - 0.62) / 0.38);
    let seen = c.alpha * c.act * (1.0 - fade);
    let hero = stage.marked.unwrap_or(Spot { at: stage.size * Vec2::new(0.62, 0.68), tall: 60.0 * s });
    let boss = stage.boss.unwrap_or(Spot { at: stage.size * Vec2::new(0.5, 0.28), tall: 90.0 * s });
    let from_right = hero.at.x >= c.at.x;
    let theirs = if show.lost().is_some() { 0.0 } else { mix(0.30, 1.0, show.progress.max(good)) };
    let mine = |i: usize| {
        let u = if from_right { 1.0 - c.along(i) } else { c.along(i) };
        smooth((theirs - u) / 0.10 + 0.5)
    };
    let front = c.at.x + (if from_right { 0.5 - theirs } else { theirs - 0.5 }) * 2.0 * c.half();
    if show.over.is_none() {
        on_somebody(c, page, hero, FIRE, 0.45 + 0.4 * show.kick, seen, 411);
        page.stroke(hero.at - Vec2::Y * hero.tall, Vec2::new(c.at.x + if from_right { c.half() } else { -c.half() }, c.at.y + 0.6 * cap), 7.0 * s, true, false, FIRE, seen * 0.5);
        page.stroke(boss.at, Vec2::new(c.at.x + if from_right { -c.half() } else { c.half() }, c.at.y - 0.6 * cap), 7.0 * s, true, false, BLUE, seen * 0.5);
    }
    let pose = |i: usize| {
        let flat = c.plain(i);
        let shiver = Vec2::new((c.t * 23.0 + i as f32 * 2.1).sin(), (c.t * 19.0 + i as f32).cos()) * cap * 0.05;
        let push = (1.0 - ((flat.at.x - front) / (0.35 * c.half())).abs()).max(0.0);
        Pose {
            at: flat.at + shiver * c.act - Vec2::Y * push * (0.10 + 0.35 * show.kick) * cap * c.act + Vec2::new((c.along(i) - 0.5) * 5.0, swing(i, 421)) * smooth(bad) * cap,
            cap: flat.cap * (1.0 + 0.45 * smooth(bad) + 0.12 * (good * PI).sin()),
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.9);
    }
    // Flame letters are always orange, so his half burns only in its face and its light.
    for i in 0..c.n() {
        page.flame(c.cell(i), &pose(i), 0.75 * mine(i) * c.act, rand(i, 422) * 9.0);
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i), [c.act * mine(i), c.act * (1.0 - mine(i)), rand(i, 423) * 9.0]);
    }
    let clash = seen * (0.5 + 0.5 * show.kick);
    page.prop(Part::Glow, Vec2::new(front, c.at.y), Vec2::new(1.6, 4.2) * cap, 0.0, [0.0; 3], Vec3::new(2.6, 2.2, 2.4), clash * 0.8);
    c.bits(page, 12, 424, |k, u| {
        let at = Vec2::new(front, c.at.y) + thrown(u, Vec2::new(swing(k, 425) * 3.0, -2.0 - rand(k, 426)), 2.5) * cap;
        (at, 0.16 * cap * (1.0 - u), if k.is_multiple_of(2) { FIRE } else { BLUE }, (1.0 - u) * c.act * (1.0 - fade), true)
    });
    ring(page, boss.at, 1100.0 * s, bad, BLUE);
    ring(page, boss.at, 900.0 * s, good, FIRE);
}

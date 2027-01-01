//! The Mire Drowned's later lines: one with the Drowned pulling at it from below (DG-216), and one at the bottom (DG-218).

use super::*;

const SKIN: Vec3 = Vec3::new(0.50, 0.74, 0.70);
const DRIPS: Vec3 = Vec3::new(0.75, 1.35, 1.25);

/// An arm out of the water with its fingers over a letter.
fn arm(page: &mut Page, from: Vec2, to: Vec2, bow: f32, cap: f32, alpha: f32) {
    let elbow = (from + to) * 0.5 + Vec2::new(bow, 0.0);
    let way = (to - elbow).normalize_or(-Vec2::Y);
    let limb = [(from, elbow, 0.30), (elbow, to, 0.22)];
    for (a, b, thick) in limb {
        page.stroke(a, b, (thick + 0.13) * cap, false, true, DARK, alpha * 0.9);
    }
    for (a, b, thick) in limb {
        page.stroke(a, b, thick * cap, false, true, SKIN * 0.72, alpha);
    }
    for f in 0..4usize {
        let way = Vec2::from_angle((f as f32 - 1.5) * 0.42).rotate(way);
        let (knuckle, tip) = (to + way * 0.26 * cap, to + way * 0.48 * cap + Vec2::Y * 0.07 * cap);
        page.stroke(to, knuckle, 0.17 * cap, false, true, DARK, alpha * 0.9);
        page.stroke(knuckle, tip, 0.14 * cap, false, true, DARK, alpha * 0.9);
        page.stroke(to, knuckle, 0.10 * cap, false, true, SKIN, alpha);
        page.stroke(knuckle, tip, 0.07 * cap, false, true, SKIN * 1.25, alpha);
    }
}

/// Each of them has a length of the line, and lets go of it as it lets go of its hero.
pub(super) fn drowned(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.1), show.end(Phase::Missed, 0.0, 1.2));
    let fade = smooth((good.max(bad) - 0.7) / 0.3);
    let near = 1.0 - show.left;
    let since = (c.t - show.row.hold).max(0.0);
    let n = show.chunks();
    let loose = |k: usize| c.off(k).map_or(0.0, |s| (s / 0.45).min(1.0)).max((good * 2.5).min(1.0));
    let held = |k: usize| smooth((since - 0.22 * k as f32) / 0.45) * (1.0 - smooth(loose(k) * 2.0));
    let under = |k: usize| held(k) * smooth(bad * 2.4 - 0.25 * k as f32);
    let heave = |k: usize| 0.5 + 0.5 * (c.t * mix(2.2, 5.0, near) + k as f32 * 2.1).sin();
    let sunk = |k: usize| held(k) * mix(0.34, 0.86, near) + 0.12 * held(k) * heave(k) + 2.4 * under(k);
    let level = c.at.y + 0.98 * cap;
    let pose = |i: usize| {
        let (flat, k) = (c.plain(i), c.chunk(i));
        let up = back(loose(k)).max(0.0) * (loose(k) * PI).sin();
        let bob = 0.05 * (c.t * 1.7 + i as f32 * 0.9).sin() * c.act;
        Pose {
            at: flat.at + Vec2::new(0.0, sunk(k) - 0.45 * up + bob) * cap,
            turn: 0.12 * held(k) * swing(i, 641) * (0.6 + 0.4 * heave(k)),
            lean: 0.10 * held(k) * swing(i, 642),
            tall: flat.tall * (1.0 + 0.10 * held(k)),
            alpha: flat.alpha * (1.0 - fade) * (1.0 - smooth((under(k) - 0.6) / 0.4)),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.9);
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i), [(c.act * held(c.chunk(i)) * mix(0.55, 1.0, near)).max(under(c.chunk(i))), smooth(good * 2.0), rand(i, 643)]);
    }
    let wet = c.alpha * smooth(since / 0.5) * (1.0 - fade) * (1.0 - smooth(good * 1.6 - 0.6));
    for k in 0..n {
        let mine: Vec<Vec2> = (0..c.n()).filter(|i| c.chunk(*i) == k).map(|i| pose(i).at).collect();
        let (Some(first), Some(last)) = (mine.first(), mine.last()) else { continue };
        let gone = smooth(loose(k));
        for (h, u) in [0.22, 0.74].into_iter().enumerate() {
            let grips = first.lerp(*last, u) + Vec2::Y * 0.05 * cap;
            let side = if h == 0 { -1.0 } else { 1.0 };
            let from = Vec2::new(grips.x + side * 0.55 * cap, level + 1.25 * cap);
            let reach = back((since - 0.22 * k as f32 - 0.12 * h as f32) / 0.4).clamp(0.0, 1.1) * (1.0 - gone);
            arm(page, from, from.lerp(grips, reach), side * 0.55 * cap * reach, cap, wet * smooth(reach * 5.0) * (1.0 - smooth(under(k) * 1.8)));
        }
    }
    let foot = level + 1.75 * cap;
    let size = Vec2::new(2.0 * c.half() + 3.4 * cap, foot - level);
    page.prop(Part::Pool, Vec2::new(c.at.x, (foot + level) * 0.5), size, 0.0, [0.4 * smooth(bad * 3.0) + 0.4 * show.kick, 0.0, 0.0], Vec3::ONE, wet);
    c.bits(page, 20, 644, |j, u| {
        let k = j % n.max(1);
        let x = c.at.x + swing(j, 645) * c.half();
        let at = Vec2::new(x + (u * 8.0 + j as f32).sin() * 0.08 * cap, mix(foot - 0.5 * cap, level, u));
        (at, cap * mix(0.08, 0.18, rand(j, 646)), DRIPS, wet * mix(0.3, 1.0, held(k)) * (u * PI).sin(), true)
    });
    for k in 0..n {
        if let Some(s) = c.off(k).filter(|s| *s < 0.7 && good <= 0.0) {
            for j in 0..7usize {
                let x = c.at.x + ((k as f32 + 0.5) / n as f32 * 2.0 - 1.0) * c.half() + swing(k * 9 + j, 647) * cap;
                let at = Vec2::new(x, level) + thrown(s * 1.4, Vec2::new(swing(k * 9 + j, 648) * 1.6, -3.4), 7.0) * cap;
                page.prop(Part::Tear, at, Vec2::new(0.15, 0.28) * cap, 0.0, [0.0; 3], Vec3::ONE, wet * (1.0 - s / 0.7));
            }
        }
    }
}

/// The line hangs in the water on what breath it has, and a blow from the bottom lights a length of it.
pub(super) fn sunk(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.0), show.end(Phase::Missed, 0.0, 1.4));
    let fade = smooth((good.max(bad) - 0.65) / 0.35);
    let near = 1.0 - show.left;
    let since = (c.t - show.row.hold).max(0.0);
    let lit = |k: usize| c.off(k).map_or(0.0, |s| 0.55 + 0.45 * (1.0 - (s / 0.8).min(1.0))).max(smooth(good * 3.0));
    let pose = |i: usize| {
        let flat = c.plain(i);
        let phase = rand(i, 661) * 2.0 * PI;
        let drift = Vec2::new((c.t * 0.9 + phase).sin() * 0.09, (c.t * 1.15 + i as f32 * 0.55).sin() * 0.17);
        let rises = -3.4 * good * good * (1.0 + 0.5 * rand(i, 662));
        let sinks = 2.6 * smooth(bad * 1.25 - 0.25 * rand(i, 663)) + 0.20 * near;
        Pose {
            at: flat.at + (drift * c.act + Vec2::new(swing(i, 664) * 0.7 * bad, rises + sinks)) * cap,
            turn: (c.t * 0.8 + phase).sin() * 0.08 * c.act + swing(i, 665) * 0.9 * bad,
            tall: flat.tall * (1.0 + 0.5 * good),
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.9);
    }
    let wet = c.alpha * smooth(since / 0.7) * (1.0 - fade);
    for i in (0..c.n()).filter(|i| i % 2 == 0) {
        let root = pose(i).at + Vec2::Y * 0.42 * cap;
        let long = mix(0.5, 1.25, rand(i, 666)) * cap;
        let mut from = root;
        for j in 1..=4 {
            let u = j as f32 / 4.0;
            let to = root + Vec2::new((c.t * 1.1 + u * 2.6 + i as f32 * 0.4).sin() * 0.20 * u * cap, u * long);
            page.stroke(from, to, mix(0.10, 0.04, u) * cap, false, true, Vec3::new(0.06, 0.20, 0.13), wet * 0.85);
            from = to;
        }
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i), [(near * 0.9 + bad).min(1.0), lit(c.chunk(i)), rand(i, 667)]);
    }
    let count = mix(34.0, 5.0, near).round() as usize;
    let burst = smooth(good * 4.0);
    c.bits(page, count, 668, |j, u| {
        let at = c.at + Vec2::new(swing(j, 669) * (c.half() + cap) + (u * 9.0 + j as f32).sin() * 0.12 * cap, mix(1.9, -1.7, u) * cap);
        (at, cap * mix(0.09, 0.22, rand(j, 670)), Vec3::new(0.70, 1.30, 1.35), wet * mix(0.65, 1.0, burst) * (u * PI).sin(), true)
    });
    for j in 0..16usize {
        let u = (good * 1.3 - rand(j, 671) * 0.3).clamp(0.0, 1.0);
        let at = c.at + Vec2::new(swing(j, 672) * c.half(), mix(1.6, -4.0, u) * cap);
        page.prop(Part::Bubble, at, Vec2::splat(cap * mix(0.25, 0.6, rand(j, 673))), 0.0, [0.0; 3], Vec3::ONE, (u * PI).sin());
    }
}

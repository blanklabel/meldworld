//! The Hollow Bishop's later lines (DG-214): one that goes down on its knees by candlelight, and one
//! that runs down into his bowl.

use super::*;

const FLAME: Vec3 = Vec3::new(2.4, 1.5, 0.5);
const WAX: Vec3 = Vec3::new(0.92, 0.84, 0.64);
const WINE: Vec3 = Vec3::new(1.5, 0.10, 0.16);

fn candle(c: &Scene, page: &mut Page, foot: Vec2, tall: f32, lit: f32, k: usize, alpha: f32) {
    let wick = foot - Vec2::Y * tall;
    let wave = Vec2::new((c.t * 7.0 + k as f32 * 2.1).sin(), 0.0) * 0.05 * tall;
    page.stroke(foot, wick, 0.34 * tall, false, false, DARK, alpha * 0.9);
    page.stroke(foot, wick, 0.24 * tall, false, false, WAX, alpha);
    let flicker = 0.85 + 0.15 * (c.t * 11.0 + k as f32 * 3.7).sin();
    let up = wick - Vec2::Y * 0.42 * tall + wave;
    page.prop(Part::Glow, up, Vec2::splat(4.2 * tall), 0.0, [0.0; 3], FLAME * 0.5, alpha * lit * flicker * 0.55);
    page.prop(Part::Glow, up, Vec2::new(0.50, 1.15) * tall, 0.0, [0.0; 3], FLAME, alpha * lit);
    page.prop(Part::Glow, up + Vec2::Y * 0.1 * tall, Vec2::new(0.26, 0.62) * tall, 0.0, [0.0; 3], Vec3::new(3.0, 2.8, 1.9), alpha * lit * flicker);
    for j in 0..3usize {
        let u = (c.t * 0.5 + j as f32 / 3.0 + k as f32 * 0.2).fract();
        let at = wick + Vec2::new((u * 6.0 + j as f32).sin() * 0.2, -u * 2.2) * tall;
        page.prop(Part::Spark, at, Vec2::splat(tall * mix(0.3, 0.7, u)), 0.0, [0.0; 3], Vec3::splat(0.35), alpha * (1.0 - lit) * (u * PI).sin() * 0.4);
    }
}

/// A candle for each of them, and the letters under it get up as they do.
pub(super) fn kneel(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.1), show.end(Phase::Missed, 0.0, 1.0));
    let fade = smooth((good.max(bad) - 0.6) / 0.4);
    let near = 1.0 - show.left;
    let since = (c.t - show.row.hold).max(0.0);
    let down = |i: usize| smooth((since - 0.35 * c.along(i)) / 0.7);
    let rises = |i: usize| c.off(c.chunk(i)).map_or(0.0, |s| back(s / 0.45).max(0.0)).max(back(good * 3.0 - 0.5 * rand(i, 501)).max(0.0) * f32::from(u8::from(good > 0.0)));
    let prays = |i: usize| (down(i) * (1.0 - rises(i))).clamp(-0.15, 1.0);
    let murmur = (c.t * 1.7).sin() * 0.5 + 0.5;
    let pose = |i: usize| {
        let (flat, p) = (c.plain(i), prays(i));
        let stands = 1.0 - 0.42 * p - 0.05 * p * murmur - 0.25 * smooth(bad * 2.0) * p;
        let foot = 0.5 * cap * TALL;
        Pose {
            at: flat.at + Vec2::Y * foot * (1.0 - stands),
            tall: flat.tall * stands,
            wide: 1.0 + 0.10 * p,
            lean: 0.42 * p + 0.05 * p * murmur,
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.9);
    }
    for i in 0..c.n() {
        let p = prays(i).max(0.0);
        page.face(c.cell(i), &pose(i), [(p * mix(0.35, 0.8, near)).max(smooth(bad * 2.0) * p), (1.0 - p) * c.act, rand(i, 502)]);
    }
    let n = show.chunks();
    let wide = c.half() + 0.9 * cap;
    for k in 0..n {
        let u = (k as f32 + 0.5) / n as f32 * 2.0 - 1.0;
        let gone = c.off(k).map_or(0.0, |s| smooth(s / 0.25)).max(smooth(good * 5.0));
        let foot = c.at + Vec2::new(u * wide, 0.98 * cap);
        let seen = c.alpha * smooth((since - 0.15 * k as f32) / 0.5) * (1.0 - fade);
        candle(c, page, foot, 0.46 * cap, 1.0 - gone, k, seen);
        let to = c.stage.boss.map_or(foot - Vec2::Y * 4.0 * cap, |b| b.at);
        for j in 0..4usize {
            let speed = mix(0.22, 0.42, near) + 0.9 * smooth(bad);
            let u = (c.t * speed + j as f32 / 4.0 + k as f32 * 0.13).fract();
            let bend = Vec2::new((u * PI).sin() * swing(k * 7 + j, 503) * 1.1 * cap, 0.0);
            let at = (foot - Vec2::Y * 0.7 * cap).lerp(to, u * u) + bend;
            page.prop(Part::Glow, at, Vec2::splat(cap * mix(0.30, 0.14, u)), 0.0, [0.0; 3], FLAME, seen * (1.0 - gone) * (u * PI).sin() * mix(0.5, 1.0, near));
        }
    }
}

/// The line hangs over his bowl, and what he has drunk is in it.
pub(super) fn bowl(c: &Scene, page: &mut Page) {
    let (show, stage, cap) = (c.show, c.stage, c.cap);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.2), show.end(Phase::Missed, 0.0, 1.0));
    let fade = smooth((good.max(bad) - 0.65) / 0.35);
    let near = 1.0 - show.left;
    let since = (c.t - show.row.hold).max(0.0);
    let seen = c.alpha * smooth(since / 0.5) * (1.0 - fade);
    let full = (show.input.drunk as f32 / 3.0).min(1.0);
    let level = mix(0.10, 0.92, full) + 0.08 * show.kick;
    let size = Vec2::new(4.4, 1.9) * cap;
    let at = c.at + Vec2::new(0.0, 1.55 * cap + 0.9 * cap * smooth(good * 1.6));
    let lip = at - Vec2::Y * size.y * 0.30;
    let tips = good * 1.5 * smooth(good * 2.0);
    let pose = |i: usize| {
        let flat = c.plain(i);
        let off = (flat.at.x - c.at.x) / c.half().max(1.0);
        let close = 1.0 - off.abs();
        let pulled = c.act * mix(0.10, 0.42, near) * close * (1.0 + 0.25 * (c.t * 3.0 + i as f32).sin());
        let goes = smooth(bad * 2.4 - 0.9 * off.abs());
        let toss = (good - 0.2 * rand(i, 511)).max(0.0);
        let flung = thrown(toss * 1.2, Vec2::new(off * 2.6, -2.2), 4.0) * cap;
        Pose {
            at: (flat.at + Vec2::Y * pulled * 0.5 * cap).lerp(lip, goes) + flung,
            tall: flat.tall * (1.0 + pulled) * (1.0 - 0.7 * goes),
            wide: (1.0 - 0.25 * pulled) * (1.0 - 0.7 * goes),
            lean: -off * pulled * 0.7,
            turn: toss * swing(i, 512) * 2.0,
            alpha: flat.alpha * (1.0 - fade) * (1.0 - smooth((goes - 0.8) / 0.2)),
            ..flat
        }
    };
    page.prop(Part::Glow, at, size * Vec2::new(1.5, 2.0), 0.0, [0.0; 3], WINE, seen * mix(0.10, 0.45, full.max(near * 0.6)));
    page.prop(Part::Bowl, at, size, tips * 0.5, [level, show.kick.max(near * 0.4), 0.0], WINE, seen);
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.9);
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i), [c.act * mix(0.25, 0.7, near), smooth(good * 2.0), rand(i, 513)]);
    }
    c.bits(page, 14, 515, |k, u| {
        let x = swing(k, 517) * 0.42 * size.x;
        let top = c.at.y + 0.45 * cap;
        let at = Vec2::new(c.at.x + x * (1.0 - 0.5 * u), mix(top, lip.y, u * u));
        (at, cap * 0.15, WINE, c.act * seen * (1.0 - good) * smooth(u * 6.0), false)
    });

    let Some(whom) = stage.marked.or(stage.bare) else { return };
    if good.max(bad) > 0.0 {
        return;
    }
    let foot = whom.at + Vec2::Y * whom.tall;
    let (h, on) = (whom.tall, seen);
    let from = lip + Vec2::X * (whom.at.x - lip.x).signum() * 0.44 * size.x;
    let bend = (from + whom.at) * 0.5 - Vec2::Y * 0.9 * cap;
    let curve = |u: f32| from.lerp(bend, u).lerp(bend.lerp(whom.at, u), u);
    const STEPS: usize = 12;
    for k in 0..STEPS {
        let (a, b) = (k as f32 / STEPS as f32, (k + 1) as f32 / STEPS as f32);
        page.stroke(curve(a), curve(b), mix(0.05, 0.12, near) * cap, true, true, WINE * 0.8, on * mix(0.45, 0.9, near));
    }
    for k in 0..7usize {
        let u = (c.t * mix(0.35, 0.9, near) + k as f32 / 7.0).fract();
        page.prop(Part::Glow, curve(1.0 - u), Vec2::splat(0.30 * cap), 0.0, [0.0; 3], WINE * 1.4, on * (u * PI).sin());
    }
    let beat = 0.5 + 0.5 * (c.t * mix(4.0, 11.0, near)).sin();
    page.prop(Part::Ring, foot, Vec2::new(4.2, 1.75) * h, 0.0, [0.14, 0.0, 0.0], WINE * 1.3, on * (0.4 + 0.5 * beat));
}

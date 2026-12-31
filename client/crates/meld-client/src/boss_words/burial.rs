//! The Sepulcher's later lines (DG-213): one that lies down flat and sits up again, and one
//! standing in earth with something going about underneath it.

use super::*;

const GREEN: Vec3 = Vec3::new(0.30, 1.7, 1.0);
const EARTH: Vec3 = Vec3::new(0.34, 0.23, 0.15);

/// Every letter lies back and sits up, and lies down again as its stone breaks.
pub(super) fn haunt(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.1), show.end(Phase::Missed, 0.0, 0.9));
    let fade = smooth((good.max(bad) - 0.6) / 0.4);
    let near = 1.0 - show.left;
    let since = c.t - show.row.hold;
    let up = |i: usize| {
        let drop = smooth(since / 0.35);
        let sat = back((since - 0.75 - c.along(i) * 0.9 - 0.15 * rand(i, 401)) / 0.45);
        1.0 - drop * (1.0 - sat.max(0.0))
    };
    let laid = |i: usize| c.off(c.chunk(i)).map_or(0.0, |s| smooth(s / 0.35)).max(smooth(good * 3.0 - 0.6 * rand(i, 402)));
    let pose = |i: usize| {
        let flat = c.plain(i);
        let stands = mix(up(i), 0.0, laid(i)).max(0.10) * (1.0 + 0.25 * smooth(bad * 3.0));
        let sways = c.act * (1.0 - laid(i)) * mix(0.05, 0.16, near);
        let foot = 0.5 * cap * TALL;
        let sunk = 0.7 * cap * smooth((good - 0.45) / 0.5);
        Pose {
            at: flat.at + Vec2::Y * (foot * (1.0 - stands) + sunk) - Vec2::Y * smooth(bad) * (0.6 + 1.2 * rand(i, 403)) * cap,
            tall: flat.tall * stands,
            wide: 1.0 + 0.12 * (1.0 - stands).max(0.0),
            lean: (c.t * 1.9 + i as f32 * 0.7).sin() * sways * 2.0,
            alpha: flat.alpha * (1.0 - fade) * mix(1.0, 0.75, laid(i)),
            ..flat
        }
    };
    let risen = |i: usize| c.act * smooth(up(i)) * (1.0 - laid(i)) * f32::from(u8::from(since > 0.8));
    for i in 0..c.n() {
        let (flat, on) = (c.plain(i), risen(i));
        let breath = 0.75 + 0.25 * (c.t * 2.3 + i as f32).sin();
        page.prop(Part::Glow, flat.at - Vec2::Y * 0.1 * cap, Vec2::new(1.5, 2.3) * cap, 0.0, [0.0; 3], GREEN, flat.alpha * on * breath * mix(0.16, 0.38, near.max(smooth(bad))) * (1.0 - fade));
    }
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.9);
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i), [(risen(i) * mix(0.45, 1.0, near)).max(smooth(bad * 2.0)), laid(i), rand(i, 404)]);
    }
    c.bits(page, 18, 405, |k, u| {
        let i = k * c.n() / 18;
        let at = c.plain(i).at + Vec2::new((u * 7.0 + k as f32).sin() * 0.2, -0.4 - u * 1.5) * cap;
        (at, cap * 0.13 * (1.0 - 0.5 * u), GREEN * 1.2, risen(i) * (u * PI).sin() * (1.0 - fade), true)
    });
    let settles = (since * 1.2).clamp(0.0, 1.0) * (1.0 - smooth((since - 1.6) / 0.6));
    c.bits(page, 12, 408, |k, u| {
        let at = c.at + Vec2::new(swing(k, 409) * c.half(), (0.75 - 0.4 * (u * PI).sin()) * cap);
        (at, cap * 0.14 * (1.0 - 0.5 * u), Vec3::new(0.42, 0.40, 0.40), settles.max(smooth(good * 4.0)) * (1.0 - u) * (1.0 - fade), false)
    });
    if bad > 0.0 {
        for k in 0..12 {
            let u = (bad * 1.3 - rand(k, 411) * 0.3).clamp(0.0, 1.0);
            let at = c.at + Vec2::new(swing(k, 412) * c.half() + (u * 6.0 + k as f32).sin() * 0.5 * cap, -u * 3.4 * cap);
            page.prop(Part::Glow, at, Vec2::new(0.9, 1.9) * cap, 0.0, [0.0; 3], GREEN, (u * PI).sin() * 0.8);
        }
    }
}

/// Earth thrown up round `at`.
fn clods(c: &Scene, page: &mut Page, at: Vec2, wide: f32, high: f32, stream: u32, much: f32) {
    c.bits(page, 16, stream, |k, u| {
        let x = swing(k, stream + 2) * wide * (0.4 + 0.8 * u);
        let y = -(u * PI).sin() * high * (0.35 + 0.65 * rand(k, stream + 3));
        let dark = 0.7 + 0.6 * rand(k, stream + 4);
        (at + Vec2::new(x, y), high * mix(0.22, 0.10, u), EARTH * dark, much * smooth((1.0 - u) * 4.0), false)
    });
}

/// Something runs along under the words, and off to the grave it means to come up out of.
pub(super) fn burrow(c: &Scene, page: &mut Page) {
    let (show, stage, cap) = (c.show, c.stage, c.cap);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.2), show.end(Phase::Missed, 0.0, 0.8));
    let fade = smooth((good.max(bad) - 0.65) / 0.35);
    let near = (1.0 - show.left) * show.held;
    let since = (c.t - show.row.hold).max(0.0);
    let half = c.half() + 0.9 * cap;
    let soil = c.at.y + 0.42 * cap;
    let there = stage.bare.or(stage.was);
    let side = there.map_or(1.0, |s| if s.at.x < c.at.x { -1.0 } else { 1.0 });
    let run = (since * 0.42 * PI).sin();
    let hump = mix(run, side * 0.97, show.held);
    let seen = c.alpha * smooth(since / 0.4) * (1.0 - fade);
    let quake = Vec2::new((c.t * 53.0).sin(), (c.t * 41.0).cos()) * 0.05 * cap * show.kick.max(near * 0.6);
    let pose = |i: usize| {
        let flat = c.plain(i);
        let off = (flat.at.x - c.at.x) / half - hump;
        let over = (-(off * half / (1.3 * cap)).powi(2)).exp() * c.act;
        let stuck = 0.30 * c.act * (0.7 + 0.6 * rand(i, 421));
        let gulp = smooth(bad * 2.2 - c.along(i) * 0.9) * 1.7;
        let toss = (good - 0.25 * rand(i, 422)).max(0.0);
        let flung = thrown(toss * 1.3, Vec2::new(swing(i, 423) * 2.0, -4.2), 6.0) * cap;
        Pose {
            at: flat.at + Vec2::Y * (stuck * (1.0 - smooth(good * 6.0)) - 0.42 * over + gulp) * cap + flung + quake,
            lean: -off.signum() * over * 0.25,
            turn: toss * swing(i, 424) * 3.0,
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    let loose = good > 0.0;
    let band = |p: &Pose| {
        let middle = p.at.y + (0.5 - glyphs::BASELINE) * p.cap * p.tall;
        let line = 0.5 + (soil + 0.10 * cap - middle) / (glyphs::CELL.1 * p.cap * p.tall);
        if loose || c.act <= 0.0 { 1.0 } else { line.clamp(0.0, 1.0) }
    };
    for i in 0..c.n() {
        let p = pose(i);
        let dim = Pose { alpha: p.alpha * 0.85, ..p };
        page.letter(Part::Halo, c.cell(i), &dim, [0.0; 3], DARK, (0.0, band(&p)));
    }
    for i in 0..c.n() {
        let p = pose(i);
        page.letter(Part::Face, c.cell(i), &p, [near, smooth(bad), rand(i, 425)], Vec3::ONE, (0.0, band(&p)));
    }
    let deep = 1.15 * cap;
    page.prop(Part::Soil, Vec2::new(c.at.x, soil + deep * 0.12) + quake * 0.5, Vec2::new(2.0 * half + 0.8 * cap, deep), 0.0, [hump * 0.47 + 0.5, 1.0 - smooth(good * 4.0), 0.0], EARTH, seen);
    clods(c, page, Vec2::new(c.at.x + hump * half, soil), 0.8 * cap, 0.7 * cap, 431, seen * (0.55 + 0.45 * near));
    if loose || bad > 0.0 {
        clods(c, page, Vec2::new(c.at.x, soil), half, 1.6 * cap, 441, c.alpha * smooth(good.max(bad) * 6.0) * (1.0 - fade));
    }

    let Some(grave) = there else { return };
    let (h, on) = (grave.tall, show.held * seen);
    let foot = grave.at + Vec2::Y * h * 0.95;
    let from = Vec2::new(c.at.x + side * half, soil);
    let long = (foot - from).length();
    let count = ((long / (0.7 * h)) as usize).clamp(3, 14);
    for k in 1..count {
        let u = k as f32 / count as f32;
        let out = smooth((show.held * 1.4 - u) * 3.0);
        let at = from.lerp(foot, u) + Vec2::new(swing(k, 451), swing(k, 452)) * 0.12 * h;
        page.prop(Part::Soil, at, Vec2::new(1.5, 0.75) * h, 0.0, [0.5, 1.0, rand(k, 453)], EARTH * 0.9, on * out);
    }
    page.prop(Part::Soil, foot + quake, Vec2::new(4.2, 1.25) * h, 0.0, [0.5, 1.0, 0.4], EARTH, on);
    clods(c, page, foot, 1.5 * h, mix(1.0, 2.2, near) * h, 461, on);
    if let Some(hero) = stage.marked {
        let (h, foot) = (hero.tall, hero.at + Vec2::Y * hero.tall);
        let beat = 0.5 + 0.5 * (c.t * mix(4.0, 11.0, near)).sin();
        for k in 0..9usize {
            let way = Vec2::from_angle(k as f32 / 9.0 * 2.0 * PI + 0.4 * swing(k, 471)) * Vec2::new(1.0, 0.42);
            let reach = mix(0.6, 2.0, near) * h * (0.7 + 0.5 * rand(k, 472));
            let bend = foot + way * reach * 0.5 + way.perp() * 0.18 * h * swing(k, 473);
            page.stroke(foot + way * 0.2 * h, bend, 0.13 * h, false, true, DARK, on * 0.95);
            page.stroke(bend, foot + way * reach, 0.08 * h, false, true, DARK, on * 0.95);
        }
        page.prop(Part::Ring, foot, Vec2::new(4.2, 1.75) * h, 0.0, [0.14, 0.0, 0.0], Vec3::new(1.9, 0.95, 0.35), on * (0.35 + 0.5 * beat));
        clods(c, page, foot, 1.2 * h, mix(0.3, 1.2, near) * h, 481, on);
    }
}

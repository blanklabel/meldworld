//! The All-Father's lines (DG-87): the letters are his little ones, and they are going home.

use super::*;

const LEAVES: [Vec3; 5] = [
    Vec3::new(0.42, 1.30, 0.30),
    Vec3::new(1.05, 0.36, 1.45),
    Vec3::new(1.55, 0.24, 0.30),
    Vec3::new(0.26, 0.52, 1.70),
    Vec3::new(0.18, 1.20, 1.05),
];

fn mouth(c: &Scene) -> Vec2 {
    c.stage.boss.map_or(c.stage.size * Vec2::new(0.45, 0.28), |b| b.at).max(Vec2::new(0.0, c.stage.top * 0.9))
}

/// One of them, `squash` 1 at rest: see-through, bright at the edge, a light in the middle.
fn jelly(page: &mut Page, at: Vec2, size: Vec2, squash: f32, rgb: Vec3, alpha: f32) {
    let size = Vec2::new(size.x / squash.max(0.3).sqrt(), size.y * squash);
    let foot = at + Vec2::Y * size.y * 0.5 * (1.0 - squash);
    page.prop(Part::Glow, foot, size * 1.7, 0.0, [0.0; 3], rgb * 0.8, alpha * 0.35);
    page.prop(Part::Glow, foot, size, 0.0, [0.92, 0.0, 0.0], rgb * 0.34, alpha * 0.86);
    page.prop(Part::Ring, foot, size, 0.0, [0.12, 0.0, 0.0], rgb * 1.15, alpha * 0.9);
    page.prop(Part::Glow, foot + Vec2::Y * size.y * 0.06, size * 0.42, 0.0, [0.0; 3], rgb * 1.7 + Vec3::splat(0.35), alpha * 0.8);
    page.prop(Part::Glow, foot - size * Vec2::new(0.25, 0.27), size * Vec2::new(0.24, 0.13), -0.5, [0.8, 0.0, 0.0], Vec3::splat(1.5), alpha * 0.85);
}

/// One comes apart: what it was made of, thrown out and falling.
fn burst(page: &mut Page, at: Vec2, unit: f32, t: f32, seed: usize, rgb: Vec3, alpha: f32) {
    if t > 0.9 {
        return;
    }
    page.prop(Part::Ring, at, Vec2::splat(unit * (1.0 + 4.5 * smooth(t / 0.35))), 0.0, [0.10, 0.0, 0.0], rgb * 1.5, alpha * (1.0 - smooth(t / 0.4)));
    for k in 0..11 {
        let d = Vec2::from_angle((k as f32 + rand(seed + k, 301)) / 11.0 * 2.0 * PI);
        let v = Vec2::new(d.x * 5.2, d.y * 3.4 - 2.2) * (0.6 + 0.7 * rand(seed + k, 302));
        let big = unit * (0.24 + 0.30 * rand(seed + k, 303)) * (1.0 - 0.5 * t);
        page.prop(Part::Spark, at + thrown(t, v, 7.0) * unit, Vec2::splat(big), 0.0, [0.0; 3], rgb, alpha * (1.0 - smooth((t - 0.45) / 0.45)));
    }
}

enum Fate {
    Out,
    /// Cut down this many seconds ago.
    Cut(f32),
    /// Home this many seconds ago.
    Home(f32),
}

fn fate(c: &Scene, j: usize) -> Fate {
    match c.off(j) {
        Some(t) if c.piece(j).home => Fate::Home(t),
        Some(t) => Fate::Cut(t),
        // Whatever was still out when it was lost got there too.
        None => c.show.lost().map_or(Fate::Out, Fate::Home),
    }
}

/// Seconds to be swallowed.
const SWALLOW: f32 = 0.55;

/// What both lines share: a place for each letter while its slime is out, and the two ends it can come to.
fn perform(c: &Scene, page: &mut Page, place: impl Fn(usize) -> (Vec2, f32), middle: impl Fn(usize) -> Vec2, size: impl Fn(usize) -> Vec2, squash: impl Fn(usize) -> f32) {
    let (show, cap) = (c.show, c.cap);
    let good = show.end(Phase::Answered, 0.7, 0.5);
    let bad = show.end(Phase::Missed, 0.0, 1.0);
    let fade = smooth(good).max(smooth((bad - 0.7) / 0.3));
    let to = mouth(c);
    let count = show.chunks();
    for j in 0..count {
        let rgb = LEAVES[j % LEAVES.len()];
        let seen = c.alpha * c.act * (1.0 - fade);
        match fate(c, j) {
            Fate::Out => jelly(page, middle(j), size(j), squash(j), rgb, seen),
            Fate::Cut(t) => burst(page, middle(j), size(j).y, t, j * 13, rgb, c.alpha * c.act),
            Fate::Home(t) => {
                let u = smooth(t / SWALLOW);
                let at = middle(j).lerp(to, u) - Vec2::Y * (u * PI).sin() * 1.4 * cap;
                jelly(page, at, size(j).lerp(Vec2::new(1.25, 1.0) * size(j).y * 0.45, u), 1.0 + 0.35 * (u * PI).sin(), rgb, seen * (1.0 - smooth((u - 0.85) / 0.15)));
                let lit = smooth((t - SWALLOW * 0.8) / 0.15) * (1.0 - smooth((t - SWALLOW) / 0.7));
                page.prop(Part::Glow, to, Vec2::splat(300.0 * c.s), 0.0, [0.0; 3], rgb * 1.2, c.alpha * lit * 0.8);
                ring(page, to, 420.0 * c.s, ((t - SWALLOW * 0.8) / 0.8).clamp(0.0, 1.0), rgb * 1.4);
            }
        }
    }
    let pose = |i: usize| {
        let flat = c.plain(i);
        let j = c.chunk(i);
        let (at, turn) = place(i);
        let at = flat.at.lerp(at, c.act);
        let q = 1.0 + (squash(j) - 1.0) * c.act;
        let (at, big, turn, alpha) = match fate(c, j) {
            Fate::Out => (at, 1.0, turn * c.act, 1.0),
            Fate::Cut(t) => {
                let v = Vec2::new(swing(i, 304) * 2.4, -1.5 - 1.6 * rand(i, 305));
                (at + thrown(t, v, 7.0) * cap, 1.0, turn + t * swing(i, 306) * 4.0, 1.0 - smooth((t - 0.25) / 0.45))
            }
            Fate::Home(t) => {
                let u = smooth((t - 0.10 * rand(i, 307)) / SWALLOW);
                (at.lerp(to, u) - Vec2::Y * (u * PI).sin() * 1.4 * cap, 1.0 - 0.75 * u, turn + u * swing(i, 308) * 1.4, 1.0 - smooth((u - 0.8) / 0.2))
            }
        };
        Pose { at, cap: flat.cap * big, wide: 1.0 / q.max(0.4).sqrt(), tall: TALL * q, turn, alpha: flat.alpha * alpha * (1.0 - fade), ..flat }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.9);
    }
    for i in 0..c.n() {
        let hot = if matches!(fate(c, c.chunk(i)), Fate::Home(_)) { 1.0 } else { 0.0 };
        page.face(c.cell(i), &pose(i), [hot, 0.0, (c.chunk(i) % LEAVES.len()) as f32 / LEAVES.len() as f32]);
    }
}

/// The line comes apart into slimes and each hops along toward him.
pub(super) fn crawl(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let near = 1.0 - show.left;
    let beat = |j: usize| (c.t * mix(1.1, 1.9, near) + j as f32 * 0.37).fract();
    let up = |j: usize| (beat(j) / 0.55).min(1.0);
    let hop = |j: usize| (up(j) * PI).sin() * 0.55 * cap;
    let squash = |j: usize| {
        let land = ((beat(j) - 0.55) / 0.45).max(0.0);
        1.0 + 0.16 * (up(j) * PI).sin() - 0.26 * (land * PI).sin() * (1.0 - 0.6 * land)
    };
    let to = mouth(c);
    let span = |j: usize| {
        (0..c.n()).filter(|&i| c.chunk(i) == j).map(|i| show.line.glyphs[i].1).fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)))
    };
    let mid = |j: usize| (span(j).0 + span(j).1) * 0.5;
    let size = |j: usize| Vec2::new(span(j).1 - span(j).0 + 2.0, 2.5) * cap;
    let shift = |j: usize| Vec2::new((to.x - c.at.x) * 0.22, -0.9 * cap) * near - Vec2::Y * hop(j);
    let middle = |j: usize| c.at + Vec2::new(mid(j) * cap, 0.12 * cap) + shift(j) * c.act;
    perform(c, page, |i| (c.plain(i).at + shift(c.chunk(i)), 0.0), middle, size, squash);
}

/// It bends round him and closes.
pub(super) fn gather(c: &Scene, page: &mut Page) {
    let (show, stage, cap) = (c.show, c.stage, c.cap);
    let near = smooth(1.0 - show.left);
    let to = mouth(c);
    let reach = Vec2::new(mix(0.33, 0.14, near) * stage.size.x, mix(0.34, 0.15, near) * stage.size.y);
    // Under him, left to right, and never up behind the bar.
    let on = |u: f32| {
        let a = mix(PI * 1.02, -PI * 0.02, u);
        let pull = 1.0 + 0.03 * (c.t * 5.0 + u * 9.0).sin();
        let at = to + Vec2::new(a.cos() * reach.x, a.sin() * reach.y) * pull;
        (at.max(Vec2::new(0.0, stage.top + 0.9 * cap)), (a - PI * 0.5) * -0.55)
    };
    let squash = |j: usize| 1.0 + 0.10 * (c.t * mix(3.0, 8.0, near) + j as f32 * 1.7).sin();
    let count = show.chunks().max(1);
    perform(c, page, |i| on(c.along(i)), |j| on((j as f32 + 0.5) / count as f32).0 + Vec2::Y * 0.2 * cap, |_| Vec2::new(3.4, 2.7) * cap, squash);
}

//! What Ometus struck a while ago, and what he does back (EB-5).

use super::*;

const SAND: Vec3 = Vec3::new(2.0, 1.35, 0.5);
const GOLD: Vec3 = Vec3::new(2.3, 1.6, 0.6);
const BLUE: Vec3 = Vec3::new(0.55, 0.85, 1.9);
const HOURS: usize = 12;

fn ends(c: &Scene, good: f32, bad: f32) -> (f32, f32, f32) {
    let (good, bad) = (c.show.end(Phase::Answered, 0.0, good), c.show.end(Phase::Missed, 0.0, bad));
    (good, bad, smooth((good.max(bad) - 0.6) / 0.4))
}

/// Every letter is an hourglass, and the sand in all of them is running out.
pub(super) fn late(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad, fade) = ends(c, 1.2, 1.1);
    let seen = c.alpha * c.act * (1.0 - fade);
    let open = f32::from(u8::from(show.over.is_none()));
    let gone = (1.0 - show.left).max(show.progress) * (1.0 - smooth(good * 1.6));
    let floor = c.at.y + 2.1 * cap;
    for i in 0..c.n() {
        let at = c.plain(i).at;
        let runs = smooth((gone * 1.25 - rand(i, 471) * 0.25) / 0.2) * (1.0 - smooth((gone - 0.94) / 0.06));
        let (top, foot) = (Vec2::new(at.x, at.y + 0.5 * cap), Vec2::new(at.x, floor));
        page.stroke(top, foot, 0.055 * cap, true, false, SAND, seen * open * runs * 0.55);
        for j in 0..3usize {
            let u = (c.t * (1.1 + 0.5 * rand(i * 3 + j, 472)) + rand(i * 3 + j, 473)).fract();
            let to = top.lerp(foot, u * u) + Vec2::X * swing(i * 3 + j, 474) * 0.10 * cap;
            page.prop(Part::Glow, to, Vec2::splat(0.16 * cap), 0.0, [0.6, 0.0, 0.0], SAND, seen * open * runs * 0.9);
        }
        page.prop(Part::Glow, foot, Vec2::new(0.9, 0.36) * cap * (0.4 + gone), 0.0, [0.4, 0.0, 0.0], SAND, seen * open * gone * 0.8);
    }
    let pose = |i: usize, back: f32| {
        let flat = c.plain(i);
        let turned = show.kick * (0.5 + 0.5 * rand(i, 475)) * (if i.is_multiple_of(2) { 1.0 } else { -1.0 });
        let falls = smooth((bad * 1.7 - 0.6 * rand(i, 476)) / 0.9);
        let rises = smooth((good - 0.35) / 0.65);
        Pose {
            at: flat.at + Vec2::new(back * 0.16 + swing(i, 477) * falls * 0.5, back * 0.10 + falls * 2.0 - rises * 1.3) * cap,
            turn: turned * 0.42 + falls * swing(i, 478) * 1.2,
            tall: flat.tall * (1.0 - 0.75 * falls),
            alpha: flat.alpha * (1.0 - fade) * (1.0 - 0.6 * falls),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i, 0.0), 0.85);
    }
    // The blow that made it, still hanging in the air behind the line.
    for i in 0..c.n() {
        let p = pose(i, 1.0);
        page.letter(Part::Plain, c.cell(i), &Pose { alpha: p.alpha * c.act * open * 0.38, ..p }, [0.0; 3], Vec3::new(0.85, 0.62, 0.26), (0.0, 1.0));
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i, 0.0), [(c.act * gone).clamp(0.0, 1.0), smooth(bad * 4.0), rand(i, 479)]);
    }
    for k in 0..3usize {
        let u = show.kick;
        let y = mix(-0.75, 0.75, k as f32 * 0.5);
        let (a, b) = (Vec2::new(-1.15 * c.half(), (y + 0.55) * cap), Vec2::new(1.15 * c.half(), (y - 0.55) * cap));
        page.stroke(c.at + a, c.at + a.lerp(b, 1.0 - u * u), 0.10 * cap * u, true, true, Vec3::new(2.4, 2.1, 1.5), seen * u);
    }
    ring(page, c.at, 11.0 * cap, good, GOLD);
    ring(page, c.at, 9.0 * cap, bad, SAND);
}

/// The hours round him come on one by one, and go off again the other way as he does it back.
pub(super) fn round(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad, fade) = ends(c, 1.2, 1.2);
    let seen = c.alpha * c.act * (1.0 - fade);
    let open = f32::from(u8::from(show.over.is_none()));
    let lit = show.held;
    let (hub, wide) = c.stage.boss.map_or((c.at, 5.0 * cap), |b| (b.at, 2.7 * b.tall));
    let whole = HOURS as f32;
    let on = if lit > 0.5 { (1.0 - show.left) * whole } else { (1.0 - show.progress) * whole };
    let spin = smooth(good) * 2.5;
    let burst = 1.0 + 1.6 * smooth(bad);
    for k in 0..HOURS {
        let way = Vec2::from_angle(k as f32 / whole * 2.0 * PI - FRAC_PI_2 + spin);
        let near = smooth(on - k as f32).max(smooth(bad * 4.0));
        let at = |r: f32| hub + way * wide * r * burst;
        let hue = BLUE.lerp(GOLD, lit);
        page.stroke(at(0.94), at(1.18), if k.is_multiple_of(3) { 0.30 } else { 0.18 } * cap, false, true, Vec3::new(0.10, 0.12, 0.20), seen * 0.9);
        page.stroke(at(0.96), at(1.16), if k.is_multiple_of(3) { 0.22 } else { 0.12 } * cap, true, true, hue, seen * near);
        page.prop(Part::Glow, at(1.06), Vec2::splat(1.3 * cap), 0.0, [0.2, 0.0, 0.0], hue, seen * near * 0.55);
    }
    let hand = Vec2::from_angle(on / whole * 2.0 * PI - FRAC_PI_2 + spin);
    page.stroke(hub + hand * wide * 0.55, hub + hand * wide * 0.90, 0.16 * cap, false, true, Vec3::new(1.5, 1.6, 2.0), seen * open);
    if let Some(h) = c.stage.marked.filter(|_| open > 0.0 && lit < 0.5) {
        let near = 1.0 - show.left;
        for k in 0..3usize {
            let u = (near + k as f32 / 3.0).fract();
            page.prop(Part::Ring, h.at, Vec2::splat(h.tall * mix(5.0, 1.6, u)), 0.0, [0.06, 0.0, 0.0], BLUE, seen * u * near.max(0.25));
        }
        page.prop(Part::Glow, h.at, Vec2::splat(h.tall * 3.0), 0.0, [0.0; 3], BLUE, seen * near * 0.5);
    }
    let pass = |i: usize, t: f32| {
        let x = if lit > 0.5 { c.along(i) } else { 1.0 - c.along(i) };
        let u = (t * 0.55 - x * 0.8).rem_euclid(1.0);
        (1.0 - (u - 0.12).abs() / 0.12).max(0.0)
    };
    let pose = |i: usize, behind: f32| {
        let flat = c.plain(i);
        let hop = smooth(pass(i, c.t - behind)) * c.act * open;
        let out = (flat.at - c.at) * (0.55 * smooth(bad));
        let rolls = good * good * (c.along(i) - 0.5) * 5.0;
        Pose {
            at: flat.at + out + Vec2::new(0.0, -0.36 * hop - behind * 0.9 * c.act - 1.8 * smooth(good) * (rolls * 0.6).cos()) * cap,
            turn: hop * 0.16 * (if lit > 0.5 { 1.0 } else { -1.0 }) + rolls,
            cap: flat.cap * (1.0 + 0.10 * hop + 0.5 * smooth(bad)),
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i, 0.0), 0.85);
    }
    for k in (1..=3usize).rev() {
        for i in 0..c.n() {
            let p = pose(i, k as f32 * 0.34);
            let tone = BLUE.lerp(GOLD, lit) * 0.5;
            page.letter(Part::Plain, c.cell(i), &Pose { alpha: p.alpha * c.act * open * (1.0 - lit) * 0.5 / k as f32, ..p }, [0.0; 3], tone, (0.0, 1.0));
        }
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i, 0.0), [lit * open, smooth(bad * 4.0), pass(i, c.t) * open]);
    }
    ring(page, hub, 6.0 * wide, good, GOLD);
    ring(page, hub, 7.0 * wide, bad, BLUE);
}

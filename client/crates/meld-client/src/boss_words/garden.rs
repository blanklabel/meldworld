//! What Nestiph raises, plants, and gets up on (EB-3).

use super::*;

const LEAF: Vec3 = Vec3::new(0.36, 0.60, 0.22);
const SAP: Vec3 = Vec3::new(0.9, 2.0, 0.5);
const PINK: Vec3 = Vec3::new(2.2, 0.75, 1.35);
const GOLD: Vec3 = Vec3::new(2.4, 1.7, 0.6);

fn flower(page: &mut Page, at: Vec2, r: f32, turn: f32, rgb: Vec3, alpha: f32) {
    for k in 0..6 {
        let way = Vec2::from_angle(turn + k as f32 / 6.0 * 2.0 * PI);
        page.prop(Part::Glow, at + way * r * 0.62, Vec2::new(r * 1.5, r * 0.95), way.to_angle(), [0.35, 0.0, 0.0], rgb, alpha);
    }
    page.prop(Part::Glow, at, Vec2::splat(r * 0.9), 0.0, [0.0; 3], GOLD, alpha);
}

fn stem(page: &mut Page, a: Vec2, b: Vec2, bow: f32, thick: f32, alpha: f32) {
    const BENDS: usize = 8;
    let side = (b - a).perp().normalize_or(Vec2::X);
    let at = |k: usize| {
        let u = k as f32 / BENDS as f32;
        a.lerp(b, u) + side * bow * (u * PI).sin()
    };
    for k in 0..BENDS {
        page.stroke(at(k), at(k + 1), thick * mix(1.3, 0.6, k as f32 / BENDS as f32), false, true, LEAF, alpha);
    }
}

fn ends(c: &Scene, good: f32, bad: f32) -> (f32, f32, f32) {
    let (good, bad) = (c.show.end(Phase::Answered, 0.0, good), c.show.end(Phase::Missed, 0.0, bad));
    (good, bad, smooth((good.max(bad) - 0.6) / 0.4))
}

fn foot(c: &Scene) -> Spot {
    c.stage.boss.unwrap_or(Spot { at: c.stage.size * Vec2::new(0.5, 0.28), tall: 90.0 * c.s })
}

/// Letters drop, and the Vatmother's threads have them up again. The worse she is hurt, the fewer.
pub(super) fn vat(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad, fade) = ends(c, 1.1, 1.0);
    let seen = c.alpha * c.act * (1.0 - fade);
    let her = c.stage.bodies.first().copied().flatten().filter(|_| show.over.is_none());
    let open = f32::from(u8::from(show.over.is_none()));
    let beat = |i: usize| (c.t * mix(0.30, 0.48, 1.0 - show.left) + rand(i, 401)).fract();
    let lost = |i: usize| rand(i, 402) < show.progress * 0.9;
    let down = |i: usize| {
        let u = beat(i);
        let falls = smooth((u - 0.45) / 0.10) * (1.0 - back((u - 0.78) / 0.14).clamp(0.0, 1.2));
        c.act * open * if lost(i) { 1.0 } else { falls.max(0.0) }
    };
    let pose = |i: usize| {
        let flat = c.plain(i);
        let d = down(i).max(smooth(good * 3.0 - rand(i, 403)));
        let fed = smooth((bad - 0.3 * c.along(i)) / 0.6);
        let side = if rand(i, 404) < 0.5 { -1.0 } else { 1.0 };
        Pose {
            at: (flat.at + Vec2::new(side * 0.16, 0.34) * d * cap + Vec2::Y * good * good * 1.6 * cap).lerp(foot(c).at, fed),
            turn: side * d * 1.25,
            cap: flat.cap * (1.0 - 0.08 * d) * (1.0 - 0.6 * fed),
            alpha: flat.alpha * (1.0 - fade) * (1.0 - smooth((fed - 0.85) / 0.15)),
            ..flat
        }
    };
    if let Some(b) = her {
        page.prop(Part::Glow, b.at, Vec2::splat(3.0 * b.tall), 0.0, [0.0; 3], SAP, seen * (0.20 + 0.10 * (c.t * 3.0).sin()));
        for i in (0..c.n()).filter(|i| !lost(*i)) {
            let pulls = smooth((beat(i) - 0.66) / 0.10) * (1.0 - smooth((beat(i) - 0.94) / 0.05));
            if pulls > 0.0 {
                let from = b.at - Vec2::Y * b.tall * 0.35;
                stem(page, from, pose(i).at, swing(i, 405) * 1.5 * cap, 0.09 * cap, seen * pulls);
            }
        }
    }
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.85);
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i), [down(i).clamp(0.0, 1.0).max(smooth(good * 3.0)), smooth(bad * 4.0), rand(i, 406)]);
    }
    ring(page, foot(c).at, 900.0 * c.s, bad, SAP);
}

/// Roots from the words into the hero they name. What it has been fed is how far it is out.
pub(super) fn seed(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad, fade) = ends(c, 1.2, 1.0);
    let h = c.stage.marked.unwrap_or(Spot { at: c.stage.size * Vec2::new(0.62, 0.70), tall: c.stage.size.y * 0.07 });
    let chest = h.at - Vec2::Y * h.tall * 0.10;
    let seen = c.alpha * c.act * (1.0 - fade);
    let fed = show.progress.clamp(0.0, 1.0).max(smooth(bad * 5.0)) * (1.0 - smooth(good * 1.5));
    let bite = (1.0 - show.left).powi(3);
    let dry = smooth(good * 1.6);
    for k in 0..7usize {
        let x = mix(-0.8, 0.8, (k as f32 + 0.5) / 7.0) * c.half();
        let from = Vec2::new(c.at.x + x, c.at.y + 0.55 * cap);
        let reach = smooth(c.act * 1.4 - 0.05 * k as f32) * (1.0 - dry);
        let to = from.lerp(chest + Vec2::new(swing(k, 411), swing(k, 412)) * h.tall * 0.3, reach);
        stem(page, from, to, swing(k, 413) * 1.6 * cap, (0.07 + 0.07 * fed) * cap, seen * (0.55 + 0.4 * bite) * (1.0 - dry));
    }
    let beat = 1.0 + 0.10 * (c.t * mix(3.0, 8.0, fed)).sin() + 0.25 * bite;
    let wide = h.tall * mix(0.14, 0.62, fed) * beat * (1.0 + 7.0 * smooth(bad));
    page.prop(Part::Glow, chest, Vec2::splat(h.tall * mix(1.1, 2.9, fed)), 0.0, [0.0; 3], PINK, seen * mix(0.35, 0.8, fed) * (1.0 - dry));
    flower(page, chest, wide, c.t * 0.3, PINK, seen * (1.0 - dry) * (1.0 - smooth(bad)) * 0.9);
    let pose = |i: usize| {
        let flat = c.plain(i);
        let pull = (c.t * 2.0 + i as f32 * 0.7).sin() * 0.03 + 0.16 * bite * f32::from(u8::from(show.over.is_none()));
        let burst = Vec2::new((c.along(i) - 0.5) * 7.0, -1.6 * rand(i, 414)) * smooth(bad) * cap;
        Pose {
            at: flat.at + Vec2::Y * (pull * c.act + 0.5 * good * good) * cap + burst,
            turn: bad * swing(i, 415) * 1.4,
            tall: flat.tall * (1.0 + 0.14 * bite * c.act),
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.85);
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i), [(c.act * smooth(fed * 1.5 - 0.5 * rand(i, 416))).max(smooth(bad * 4.0)), dry, rand(i, 417)]);
    }
    ring(page, chest, 1250.0 * c.s, bad, PINK);
    ring(page, chest, 260.0 * c.s, good, LEAF * 1.4);
}

/// Nothing at all, and then a flower out of one letter after another, as what is lying there comes out.
pub(super) fn undying(c: &Scene, page: &mut Page) {
    let (show, stage, cap, s) = (c.show, c.stage, c.cap, c.s);
    let (good, bad, fade) = ends(c, 1.5, 1.1);
    let her = foot(c);
    let seen = c.alpha * c.act * (1.0 - fade);
    let near = 1.0 - show.left;
    let kept = 1.0 - show.progress.clamp(0.0, 1.0);
    let wilt = smooth(good * 1.8);
    if let Some(b) = stage.bare.filter(|_| show.over.is_none()) {
        page.prop(Part::Glow, b.at, Vec2::splat(b.tall * mix(2.2, 4.6, near)), 0.0, [0.0; 3], GOLD, seen * mix(0.25, 0.9, near));
        page.prop(Part::Ring, b.at, Vec2::splat(b.tall * mix(5.0, 1.5, near)), 0.0, [0.06, 0.0, 0.0], PINK, seen * mix(0.35, 1.0, near));
        for k in 0..8usize {
            let u = (c.t * 0.9 + rand(k, 421)).fract();
            let to = her.at + Vec2::new(swing(k, 422) * 0.3, 0.1) * her.tall;
            page.prop(Part::Spark, b.at.lerp(to, u) + Vec2::Y * -(u * PI).sin() * 40.0 * s, Vec2::splat(9.0 * s), 0.0, [1.0, 0.0, 0.0], GOLD, seen * near * (u * PI).sin());
        }
    }
    page.prop(Part::Glow, her.at, Vec2::splat(her.tall * mix(1.2, 4.2, smooth(bad))), 0.0, [0.0; 3], PINK, seen * (0.15 + 0.85 * smooth(bad)) * (1.0 - wilt));
    let out = |i: usize| {
        let when = smooth((near * 1.5 - rand(i, 423)) / 0.4) * f32::from(u8::from(rand(i, 424) < 0.25 + 0.75 * kept));
        c.act * when.max(smooth(bad * 3.0)) * (1.0 - wilt)
    };
    let pose = |i: usize| {
        let flat = c.plain(i);
        let lift = -0.10 * out(i) - 2.4 * smooth(bad) * (0.6 + 0.4 * rand(i, 425));
        Pose {
            at: flat.at + Vec2::Y * lift * cap,
            turn: swing(i, 426) * (0.10 * out(i) + 0.5 * smooth(bad)),
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.8);
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i), [out(i), wilt, rand(i, 427)]);
    }
    for i in (0..c.n()).filter(|i| out(*i) > 0.02) {
        let p = pose(i);
        let top = p.at + Vec2::new(swing(i, 428) * 0.25, -0.62 - 0.35 * out(i)) * cap;
        stem(page, p.at - Vec2::Y * 0.45 * cap, top, swing(i, 429) * 0.12 * cap, 0.05 * cap, seen * out(i));
        flower(page, top, 0.20 * cap * out(i), i as f32, PINK, seen * out(i) * 0.9);
    }
    ring(page, her.at, 1250.0 * s, bad, PINK);
}

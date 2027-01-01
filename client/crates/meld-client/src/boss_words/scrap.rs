//! Rustfang's second line (DG-210): its plates lie on the floor between it and the party, and it
//! puts out an arm for one of them.

use super::*;

const LYING: usize = 3;
const HOT: Vec3 = Vec3::new(2.6, 1.0, 0.24);

/// Where a plate lies, from the middle of the line, in shares of its half width.
fn lies(k: usize) -> (f32, f32) {
    [(-0.62, 0.16), (0.58, -0.10), (0.02, 0.44)][k % LYING]
}

/// Up out of the shoulder and down on the plate, with an elbow in it.
fn arm(from: Vec2, to: Vec2, out: f32) -> [Vec2; 3] {
    let end = from.lerp(to, out);
    let elbow = from.lerp(end, 0.5) + (end - from).perp().normalize_or(Vec2::X) * (1.0 - 0.75 * out) * (end - from).length().max(30.0) * 0.35;
    [from, elbow - Vec2::Y * 18.0 * out, end]
}

pub(super) fn reach(c: &Scene, page: &mut Page) {
    let (show, stage, cap, s) = (c.show, c.stage, c.cap, c.s);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.0), show.end(Phase::Missed, 0.0, 0.9));
    let fade = smooth((good.max(bad) - 0.6) / 0.4);
    let seen = c.alpha * c.act * (1.0 - fade);
    let boss = stage.boss.unwrap_or(Spot { at: stage.size * Vec2::new(0.5, 0.30), tall: 90.0 * s });
    let out = show.held * if show.over.is_none() { 1.0 } else { 1.0 - fade };
    let stretch = smooth(out * mix(0.55, 1.0, 1.0 - show.left));
    let done = show.bared();
    let going = !show.input.holding && done > 0;
    let at_now = if going { done - 1 } else { done.min(LYING - 1) };

    let pose = |i: usize| {
        let flat = c.plain(i);
        let hang = c.act * (swing(i, 351) * 0.16 + 0.05 * (c.t * 2.1 + i as f32 * 1.3).sin());
        let hop = show.kick * (0.30 + 0.35 * rand(i, 352)) * cap;
        let fall = (good - 0.25 * rand(i, 353)).max(0.0);
        Pose {
            at: flat.at + Vec2::Y * (c.act * swing(i, 354) * 0.10 * cap - hop + fall * fall * 3.0 * cap) + Vec2::new((c.t * 43.0 + i as f32).sin(), 0.0) * 0.05 * cap * out,
            turn: hang + show.kick * swing(i, 355) * 0.35 + fall * swing(i, 356) * 1.6,
            cap: flat.cap * (1.0 + 0.35 * smooth(bad)),
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.85);
    }
    for i in 0..c.n() {
        let near = 1.0 - ((c.along(i) - 0.5) * 2.0 - lies(at_now).0).abs().min(1.0);
        page.face(c.cell(i), &pose(i), [c.act * (0.35 + 0.65 * out * near).max(smooth(bad)), smooth(good * 2.0), rand(i, 357)]);
    }

    let size = Vec2::new(2.3, 1.45) * cap;
    let floor = c.at + Vec2::Y * 2.0 * cap;
    for k in 0..LYING {
        let (x, y) = lies(k);
        let home = floor + Vec2::new(x * c.half(), y * cap);
        if let Some((piece, t)) = show.pieces.get(k).and_then(|p| Some((p, show.age - p.at.filter(|_| p.off)?))) {
            let u = (t / 0.6).min(1.0);
            let at = if piece.home { home.lerp(boss.at, smooth(u)) } else { home + thrown(u, Vec2::new(5.0 * x.signum(), -3.4), 6.5) * cap };
            let (turn, hot) = if piece.home { (u * 0.4, HOT * 0.25) } else { (u * 7.0, Vec3::ZERO) };
            page.prop(Part::Plate, at, size * (1.0 - 0.3 * u), turn, [size.x / cap, size.y / cap, rand(k, 359)], hot, seen * (1.0 - smooth((u - 0.7) / 0.3)));
            if !piece.home {
                ring(page, home, 380.0 * s, u, Vec3::new(1.6, 1.5, 1.3));
            }
            continue;
        }
        let taking = k == at_now && !going && out > 0.0;
        let shake = Vec2::new((c.t * 51.0).sin(), (c.t * 43.0).cos()) * 0.06 * cap * if taking { out } else { 0.0 };
        let lift = if taking { smooth((1.0 - show.left - 0.55) / 0.45) * 0.35 * cap } else { 0.0 };
        let drop = 1.0 - back((c.t - show.row.hold - 0.12 * k as f32) / 0.35);
        let place = home + shake - Vec2::Y * (lift + drop * 3.0 * cap);
        page.prop(Part::Glow, home + Vec2::Y * 0.5 * cap, Vec2::new(4.2, 1.8) * cap, 0.0, [0.0, 0.7, 0.0], Vec3::splat(0.01), seen * 0.55);
        let lit = if taking { HOT * (0.12 + 0.16 * (c.t * 9.0).sin().abs()) } else { Vec3::ZERO };
        page.prop(Part::Plate, place, size, swing(k, 358) * 0.34 + lift / cap * 0.4, [size.x / cap, size.y / cap, rand(k, 359)], lit, seen);
        if taking {
            ring(page, place, 230.0 * s, (c.t * 1.1).fract(), HOT * 0.7);
        }
    }
    if stretch > 0.01 {
        let (x, y) = lies(at_now);
        let to = floor + Vec2::new(x * c.half(), y * cap - 0.35 * cap);
        let from = boss.at + Vec2::new(x.signum() * boss.tall * 0.55, -boss.tall * 0.05);
        let [a, b, e] = arm(from, to, stretch);
        for (p, q, wide) in [(a, b, 32.0), (b, e, 25.0)] {
            page.stroke(p, q, wide * s, false, true, Vec3::new(0.20, 0.16, 0.15), seen);
            page.stroke(p, q, wide * 0.22 * s, true, false, HOT, seen * 0.8);
        }
        page.prop(Part::Glow, b, Vec2::splat(78.0 * s), 0.0, [0.0; 3], HOT, seen * 0.5);
        for k in 0..4usize {
            let way = (e - b).normalize_or(Vec2::Y).rotate(Vec2::from_angle((k as f32 - 1.5) * mix(0.62, 0.30, out)));
            page.prop(Part::Thorn, e + way * 25.0 * s, Vec2::new(60.0, 20.0) * s, way.to_angle(), [0.0, 1.0, 0.0], Vec3::new(1.3, 1.2, 1.1), seen);
        }
    }
    let hot = show.kick.max(smooth(bad) * (1.0 - bad));
    if hot > 0.0 {
        c.bits(page, 12, 360, |k, u| {
            let at = floor + Vec2::new(swing(k, 361) * c.half(), 0.0) + thrown(u, Vec2::new(swing(k, 362) * 3.0, -2.2), 3.4) * cap;
            (at, 0.17 * cap * (1.0 - u), Vec3::new(3.0, 1.7, 0.5), hot * (1.0 - u), true)
        });
    }
    ring(page, boss.at, 900.0 * s, bad, HOT);
    ring(page, c.at, 700.0 * s, good, Vec3::new(1.4, 1.3, 1.1));
}

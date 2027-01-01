//! What Slake serves, what he does to be copied, and what he wants for it (EB-4).

use super::*;
use meld_proto::trials::{CUP, KNIFE, PLATE};

const GOLD: Vec3 = Vec3::new(2.3, 1.6, 0.6);
const RED: Vec3 = Vec3::new(2.3, 0.28, 0.22);
const WARM: Vec3 = Vec3::new(2.2, 1.35, 0.55);
const COLD: Vec3 = Vec3::new(0.45, 0.7, 1.1);
const PAPER: Vec3 = Vec3::new(0.93, 0.85, 0.66);

fn ends(c: &Scene, good: f32, bad: f32) -> (f32, f32, f32) {
    let (good, bad) = (c.show.end(Phase::Answered, 0.0, good), c.show.end(Phase::Missed, 0.0, bad));
    (good, bad, smooth((good.max(bad) - 0.6) / 0.4))
}

fn him(c: &Scene) -> Spot {
    c.stage.boss.unwrap_or(Spot { at: c.stage.size * Vec2::new(0.5, 0.28), tall: 90.0 * c.s })
}

/// Warm off the plate, and the steam of every dish goes up into the letters until it is cold.
pub(super) fn dishes(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad, fade) = ends(c, 1.1, 1.0);
    let seen = c.alpha * c.act * (1.0 - fade);
    let near = 1.0 - show.left;
    let open = f32::from(u8::from(show.over.is_none()));
    let hue = WARM.lerp(COLD, smooth((near - 0.35) / 0.6));
    for (k, dish) in c.stage.bodies.iter().enumerate().filter_map(|(k, b)| Some((k, (*b)?))) {
        let breath = 0.85 + 0.15 * (c.t * 2.4 + k as f32 * 1.7).sin();
        page.prop(Part::Glow, dish.at, Vec2::new(3.6, 2.8) * dish.tall * breath, 0.0, [0.0; 3], hue, seen * open * 0.5);
        for j in 0..6usize {
            let u = (c.t * mix(0.42, 0.16, near) + rand(k * 7 + j, 431)).fract();
            let to = Vec2::new(c.at.x + swing(k * 7 + j, 432) * c.half() * 0.9, c.at.y + 0.5 * cap);
            let sway = Vec2::X * (u * 9.0 + j as f32).sin() * 12.0 * c.s;
            page.prop(Part::Glow, dish.at.lerp(to, u * u) + sway, Vec2::splat(mix(16.0, 54.0, u) * c.s), 0.0, [0.0; 3], hue, seen * open * (u * PI).sin() * mix(0.34, 0.12, near));
        }
    }
    let to = him(c).at - Vec2::Y * him(c).tall * 0.35;
    let pose = |i: usize| {
        let flat = c.plain(i);
        let eaten = smooth((bad * 1.5 - 0.5 * c.along(i)) / 0.8);
        let rises = (c.t * 1.7 + i as f32 * 0.55).sin() * 0.07 * (1.0 - near) * c.act * open;
        let slides = Vec2::new(smooth(good) * (4.0 + 5.0 * c.along(i)), 1.1 * good * good);
        Pose {
            at: flat.at.lerp(to, eaten) + (slides + Vec2::Y * rises - Vec2::Y * 1.5 * (eaten * PI).sin()) * cap,
            turn: good * swing(i, 433) * 1.8 + eaten * swing(i, 434) * 1.5,
            cap: flat.cap * (1.0 - 0.8 * eaten),
            alpha: flat.alpha * (1.0 - fade) * (1.0 - smooth((eaten - 0.8) / 0.2)),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.85);
    }
    for i in 0..c.n() {
        let cold = c.act * smooth((near * 1.3 - rand(i, 435) * 0.3 - 0.2) / 0.7);
        page.face(c.cell(i), &pose(i), [cold.max(smooth(good * 3.0)), smooth(bad * 5.0), rand(i, 436)]);
    }
    ring(page, to, 1250.0 * c.s, bad, RED);
    ring(page, c.at, 9.0 * cap, good, GOLD);
}

/// How each of the three sits on the line: its letters, and a little picture of it.
fn posed(what: Option<&str>, x: f32) -> (Vec2, f32, f32) {
    match what {
        Some(KNIFE) => (Vec2::new(0.0, -0.10 - 0.42 * x), -0.16, mix(0.78, 1.30, x * 0.5 + 0.5)),
        Some(PLATE) => (Vec2::new(-0.10 * x, 0.62 * x * x - 0.30), 0.55 * x, 1.06),
        Some(CUP) => (Vec2::new(-0.10 * x, -0.62 * x * x + 0.24), -0.55 * x, 1.0),
        _ => (Vec2::ZERO, 0.0, 1.0),
    }
}

fn picture(page: &mut Page, what: &str, at: Vec2, r: f32, lit: f32, alpha: f32) {
    let rgb = Vec3::new(0.80, 0.86, 0.98).lerp(GOLD, lit);
    let mut line = |a: (f32, f32), b: (f32, f32), thick: f32| page.stroke(at + Vec2::new(a.0, a.1) * r, at + Vec2::new(b.0, b.1) * r, thick * r, false, true, rgb, alpha);
    match what {
        KNIFE => {
            line((-0.75, 0.75), (-0.30, 0.30), 0.30);
            line((-0.52, 0.08), (-0.08, 0.52), 0.16);
            line((-0.22, 0.22), (0.55, -0.55), 0.34);
            line((0.45, -0.45), (0.88, -0.88), 0.18);
        }
        PLATE => {
            for k in 0..14 {
                let p = |k: usize, r: f32| (Vec2::from_angle(k as f32 / 14.0 * 2.0 * PI) * r).into();
                line(p(k, 0.86), p(k + 1, 0.86), 0.20);
                line(p(k, 0.46), p(k + 1, 0.46), 0.08);
            }
        }
        _ => {
            line((-0.58, -0.80), (-0.42, -0.10), 0.16);
            line((0.58, -0.80), (0.42, -0.10), 0.16);
            line((-0.42, -0.10), (0.0, 0.14), 0.18);
            line((0.42, -0.10), (0.0, 0.14), 0.18);
            line((-0.46, -0.40), (0.46, -0.40), 0.34);
            line((0.0, 0.14), (0.0, 0.74), 0.16);
            line((-0.42, 0.80), (0.42, 0.80), 0.18);
        }
    }
}

/// The line takes the shape of what he is doing, and the same line under it does it after him.
pub(super) fn mimic(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad, fade) = ends(c, 1.1, 1.1);
    let seen = c.alpha * c.act * (1.0 - fade);
    let open = f32::from(u8::from(show.over.is_none()));
    let now = show.input.shows;
    let taken = |after: f32| back((show.swung - after) / 0.34) * c.act * open;
    let lit = show.held * open;
    let glass = c.at.y + 0.86 * cap;
    let boss = him(c);
    if let Some(what) = now.filter(|_| open > 0.0) {
        let r = boss.tall * mix(0.55, 0.80, taken(0.0)) * (1.0 + 0.05 * lit * (c.t * 9.0).sin());
        let at = Vec2::new(boss.at.x - boss.tall * 2.7, (boss.at.y - boss.tall * 0.1).max(c.stage.top + r));
        page.prop(Part::Glow, at, Vec2::splat(r * 4.2), 0.0, [0.25, 0.0, 0.0], DARK, seen * 0.92);
        picture(page, what, at, r, lit, seen);
        let left = Vec2::splat(r * mix(2.3, 4.0, show.left));
        page.prop(Part::Ring, at, left, 0.0, [0.05, 0.0, 0.0], Vec3::new(0.7, 0.75, 0.9).lerp(GOLD, lit), seen * 0.8);
    }
    page.stroke(Vec2::new(c.at.x - c.half() * 1.15, glass), Vec2::new(c.at.x + c.half() * 1.15, glass), 0.05 * cap, true, true, Vec3::new(1.2, 1.3, 1.6), seen * 0.7);
    let pose = |i: usize, after: f32| {
        let flat = c.plain(i);
        let x = c.along(i) * 2.0 - 1.0;
        let ((to, turn, tall), (from, was, short)) = (posed(now, x), posed(show.did, x));
        let u = taken(after);
        let broke = thrown(good, Vec2::new(swing(i, 441) * 4.0, -2.2 - 2.0 * rand(i, 442)), 9.0);
        Pose {
            at: flat.at + (from.lerp(to, u) * c.act * open + broke) * cap,
            turn: mix(was, turn, u) * c.act * open + good * swing(i, 443) * 3.0,
            tall: flat.tall * mix(1.0, mix(short, tall, u), c.act * open) * (1.0 + 0.35 * smooth(bad)),
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..c.n() {
        let p = pose(i, 0.22);
        let far = p.at.y - glass;
        let under = Pose { at: Vec2::new(p.at.x, glass - far * mix(0.78, 0.1, smooth(bad))), tall: -0.78 * p.tall, turn: -p.turn, alpha: p.alpha * c.act * mix(0.42, 1.0, smooth(bad)), ..p };
        page.face(c.cell(i), &under, [0.0, smooth(bad * 2.0), rand(i, 445)]);
    }
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i, 0.0), 0.85);
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i, 0.0), [lit, smooth(bad * 2.0), rand(i, 444)]);
    }
    ring(page, c.at, 11.0 * cap, good, Vec3::new(1.2, 1.4, 1.8));
    ring(page, boss.at, 1250.0 * c.s, bad, RED);
}

/// A bill let down from the words, a line struck out for each thing paid, and its end at whoever is next.
pub(super) fn bill(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad, fade) = ends(c, 1.2, 1.0);
    let seen = c.alpha * c.act * (1.0 - fade);
    let open = f32::from(u8::from(show.over.is_none()));
    let near = (1.0 - show.left) * open;
    let (half, top) = (c.half() + 0.9 * cap, c.at.y - 0.95 * cap);
    let burnt = smooth(good * 1.3);
    let sway = |v: f32| (c.t * 1.3 + v * 3.0).sin() * 0.06 * cap * v;
    let sheet = |v0: f32, v1: f32, wide: f32, rgb: Vec3, alpha: f32, page: &mut Page| {
        let at = |x: f32, v: f32| Vec2::new(c.at.x + x * wide + sway(v), top + v * cap);
        page.push(Quad {
            p: [at(-1.0, v0), at(1.0, v0), at(1.0, v1), at(-1.0, v1)],
            uv: WHOLE,
            at: Rect::new(0.0, 0.5, 1.0, 0.5),
            tag: [Part::Strip as u8 as f32, 0.0, 0.0, 0.0],
            color: [rgb.x, rgb.y, rgb.z, alpha],
        });
    };
    let items = (show.input.goal as usize).clamp(1, 8);
    let long = 1.95 + (0.30 * items as f32 + 0.25) * smooth(c.act * 1.2) * (1.0 - burnt);
    sheet(-0.06, long + 0.06, half + 0.07 * cap, Vec3::new(0.20, 0.10, 0.05), seen * 0.9, page);
    sheet(0.0, long, half, PAPER.lerp(Vec3::new(0.9, 0.35, 0.25), smooth(bad)), seen * 0.97, page);
    for edge in [-0.04, long] {
        sheet(edge, edge + 0.16, half + 0.14 * cap, PAPER * 0.62, seen, page);
    }
    let paid = (show.input.progress * items as f32).round() as usize;
    let ink = Vec3::new(0.16, 0.07, 0.05);
    for k in 0..items {
        let v = 2.10 + 0.30 * k as f32;
        if v > long - 0.1 {
            continue;
        }
        let y = top + v * cap;
        let x = |u: f32| c.at.x + (u * 2.0 - 1.0) * half * 0.84 + sway(v);
        let word = 0.25 + 0.35 * rand(k, 451);
        page.stroke(Vec2::new(x(0.0), y), Vec2::new(x(word), y), 0.09 * cap, false, true, ink, seen * 0.85);
        page.stroke(Vec2::new(x(0.84), y), Vec2::new(x(1.0), y), 0.09 * cap, false, true, ink, seen * 0.85);
        for d in 0..6 {
            let u = mix(word + 0.05, 0.80, d as f32 / 5.0);
            page.prop(Part::Glow, Vec2::new(x(u), y), Vec2::splat(0.07 * cap), 0.0, [0.9, 0.0, 0.0], ink, seen * 0.6);
        }
        let through = if k < paid { 1.0 } else if k == paid { near * near } else { 0.0 };
        if through > 0.01 {
            page.stroke(Vec2::new(x(-0.02), y), Vec2::new(x(mix(-0.02, 1.02, through)), y - 0.03 * cap), 0.10 * cap, false, true, RED * 0.5, seen);
        }
    }
    if let Some(h) = c.stage.marked.filter(|_| open > 0.0) {
        let from = Vec2::new(c.at.x, top + long * cap);
        let reach = smooth(c.act * 1.5 - 0.5);
        let to = from.lerp(h.at - Vec2::Y * h.tall * 0.9, reach);
        for k in 0..10usize {
            let at = |k: usize| {
                let u = k as f32 / 10.0;
                from.lerp(to, u) + Vec2::X * (u * PI).sin() * (c.t * 1.6 + u * 5.0).sin() * 20.0 * c.s
            };
            page.stroke(at(k), at(k + 1), 0.34 * cap, false, false, PAPER * mix(0.95, 0.72, f32::from(u8::from(k % 2 == 0))), seen * 0.92);
            page.stroke(at(k), at(k + 1), 0.05 * cap, false, false, RED * 0.45, seen * 0.9);
        }
        let stamp = h.tall * mix(6.2, 2.1, near * near);
        page.prop(Part::Ring, h.at, Vec2::splat(stamp), 0.0, [mix(0.05, 0.16, near), 0.0, 0.0], RED, seen * mix(0.35, 1.0, near));
        page.prop(Part::Glow, h.at, Vec2::splat(h.tall * 3.2), 0.0, [0.0; 3], RED, seen * near * 0.5);
    }
    let pose = |i: usize| {
        let flat = c.plain(i);
        let slam = show.kick * 0.10 * swing(i, 452);
        let ash = smooth((good * 1.6 - c.along(i) * 0.6) / 0.7);
        Pose {
            at: flat.at + Vec2::new(slam + swing(i, 453) * ash, -2.4 * ash * ash) * cap,
            turn: slam + ash * swing(i, 454) * 1.6,
            cap: flat.cap * (1.0 + 0.9 * smooth(bad)) * (1.0 - 0.5 * ash),
            alpha: flat.alpha * (1.0 - fade) * (1.0 - ash),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.85 * (1.0 - c.act));
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i), [c.act * (1.0 - smooth(bad * 4.0)), smooth(bad * 4.0), rand(i, 455)]);
    }
    c.bits(page, 22, 456, |k, u| {
        let at = Vec2::new(c.at.x + swing(k, 458) * half, mix(top + long * cap, top, u));
        (at, 0.16 * cap * (1.0 - u), Vec3::new(2.4, 0.9, 0.25), burnt * (1.0 - fade) * (1.0 - u), true)
    });
    ring(page, c.stage.marked.map_or(him(c).at, |h| h.at), 1250.0 * c.s, bad, RED);
}

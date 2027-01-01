//! The Ashen Leviathan's second line (DG-198): something under it, going from hero to hero.

use super::*;
use std::f32::consts::TAU;

const LAVA: Vec3 = Vec3::new(3.0, 0.95, 0.18);
const EMBER: Vec3 = Vec3::new(1.9, 0.62, 0.10);
const SLAB: Vec3 = Vec3::new(0.24, 0.17, 0.13);

pub(super) fn under(c: &Scene, page: &mut Page) {
    let (show, stage, cap, s) = (c.show, c.stage, c.cap, c.s);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.0), show.end(Phase::Missed, 0.0, 0.9));
    let ended = good.max(bad);
    let fade = smooth((ended - 0.62) / 0.38);
    let seen = c.alpha * c.act * (1.0 - fade);
    let near = 1.0 - show.left;
    let hero = stage.marked.or(stage.was).unwrap_or(Spot { at: stage.size * Vec2::new(0.62, 0.68), tall: 60.0 * s });
    let from = stage.was.or(stage.boss).unwrap_or(hero);
    let goes = if show.over.is_some() { 1.0 } else { smooth(show.swung.min(show.age - show.row.hold) / 0.40) };
    let held = show.held;
    let feet = |spot: Spot| spot.at + Vec2::Y * spot.tall * 0.95;
    let at = feet(from).lerp(feet(hero), goes);
    let tall = mix(from.tall, hero.tall, goes);
    let beat = 0.85 + 0.15 * (c.t * mix(8.0, 26.0, held)).sin();
    let hot = mix(0.45, 1.0, held * near) * beat;
    page.prop(Part::Glow, at, Vec2::new(mix(4.2, 6.4, held), mix(1.6, 2.6, held)) * tall, 0.0, [0.0; 3], LAVA, seen * hot * 0.7);
    let open = c.act * mix(0.45, 1.0, held * smooth(near * 1.4)) * mix(0.35, 1.0, goes);
    for k in 0..7 {
        let way = Vec2::from_angle((k as f32 + 0.7 * rand(k, 514)) / 7.0 * TAU);
        let long = (1.5 + 0.9 * rand(k, 515)) * tall * open;
        let joint = |n: usize| {
            let bend = if n == 0 { 0.0 } else { swing(k * 5 + n, 516) * 0.24 };
            at + (way * mix(0.28, 1.0, n as f32 / 4.0) * long + way.perp() * bend * tall) * Vec2::new(1.0, 0.42)
        };
        for n in 0..4 {
            let thick = mix(0.10, 0.02, n as f32 / 4.0) * mix(0.6, 1.0, open) * tall;
            page.stroke(joint(n), joint(n + 1), thick * 2.6, false, true, SLAB, seen);
            page.stroke(joint(n), joint(n + 1), thick, false, true, EMBER, seen);
        }
    }
    let up = mix(0.9, 2.2, held);
    c.bits(page, 10 + (14.0 * held) as usize, 511, |k, u| {
        let round = Vec2::from_angle(rand(k, 517) * TAU) * Vec2::new(1.3, 0.5);
        let out = Vec2::new(round.x * 0.9, -up * (0.7 + 0.6 * rand(k, 513)));
        let p = at + (round + thrown(u, out, 2.4 * up)) * tall;
        let stone = k % 3 != 0;
        (p, tall * mix(0.55, 0.30, u), if stone { SLAB } else { LAVA }, (1.0 - u * u) * c.act * (1.0 - fade), !stone)
    });
    let wide = 2.4 * cap;
    let bump = |i: usize| {
        let d = (c.plain(i).at.x - at.x) / wide;
        (-d * d).exp()
    };
    let pose = |i: usize| {
        let (flat, b) = (c.plain(i), bump(i));
        let lift = b * c.act * mix(0.55, 0.95, held) * (1.0 - ended);
        let shake = Vec2::new((c.t * 43.0 + i as f32 * 2.3).sin(), (c.t * 37.0 + i as f32 * 1.7).cos()) * cap * 0.07 * held * near * mix(0.3, 1.0, b) * (1.0 - ended);
        let slope = ((flat.at.x - at.x) / wide).clamp(-1.5, 1.5) * b * 0.35 * c.act * (1.0 - ended);
        let burst = thrown(bad, Vec2::new(swing(i, 521) * 3.0 + (flat.at.x - at.x) / wide, -5.5 * b - 1.2), 8.0) * cap * smooth(bad * 6.0);
        let drop = Vec2::Y * (good * PI).sin() * 0.25 * cap * b;
        Pose {
            at: flat.at - Vec2::Y * lift * cap + shake + burst + drop,
            turn: slope + swing(i, 522) * 2.4 * bad,
            cap: flat.cap * (1.0 + 0.16 * lift),
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.9);
    }
    for i in 0..c.n() {
        let heat = c.act * (bump(i) * mix(0.75, 1.0, held) + 0.12).max(bad) * (1.0 - good);
        page.face(c.cell(i), &pose(i), [heat, 0.0, rand(i, 523) * 9.0]);
    }
    if bad > 0.0 {
        let tower = 1.0 - (1.0 - bad) * (1.0 - bad);
        page.prop(Part::Glow, at - Vec2::Y * tall * 3.0 * tower, Vec2::new(2.6, 7.5 * tower) * tall, 0.0, [0.0; 3], LAVA, (1.0 - bad) * 1.0);
        ring(page, at, 1000.0 * s, bad, LAVA);
    }
    ring(page, at, 700.0 * s, good, Vec3::new(1.4, 1.5, 1.7));
}

/// Fire pouring from its side where a ring is broken, while a blow would let more of it out.
pub(super) fn pours(c: &Scene, page: &mut Page, seen: f32) {
    let Some(boss) = c.stage.boss.filter(|_| c.show.input.spills && c.show.over.is_none()) else { return };
    let from = boss.at + Vec2::new(0.55, -0.15) * boss.tall;
    let beat = 0.8 + 0.2 * (c.t * 17.0).sin();
    page.prop(Part::Glow, from, Vec2::splat(1.9 * boss.tall), 0.0, [0.0; 3], LAVA, seen * 0.8 * beat);
    c.bits(page, 34, 531, |k, u| {
        let out = Vec2::new(1.6 + 1.2 * rand(k, 532), swing(k, 533) * 0.7 - 0.5);
        (from + thrown(u, out, 1.8) * boss.tall, boss.tall * mix(0.30, 0.10, u), LAVA, (1.0 - u) * seen, true)
    });
}

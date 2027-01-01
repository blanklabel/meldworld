//! Ironmaw's later lines (DG-215): one whose letters are compass needles, pulled in half towards two
//! heroes, and one that bristles.

use super::*;

const NORTH: Vec3 = Vec3::new(0.35, 0.85, 2.1);
const SOUTH: Vec3 = Vec3::new(2.2, 0.42, 0.30);
const HOT: Vec3 = Vec3::new(2.4, 1.05, 0.25);

fn chest(s: Spot) -> Vec2 {
    s.at - Vec2::Y * s.tall * 0.15
}

/// The line is drawn into two halves, and each half's pole stands on a hero.
pub(super) fn poles(c: &Scene, page: &mut Page) {
    beckon(c, page);
    let (show, stage, cap) = (c.show, c.stage, c.cap);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.3), show.end(Phase::Missed, 0.0, 0.8));
    let fade = smooth((good.max(bad) - 0.6) / 0.4);
    let near = 1.0 - show.left;
    let since = (c.t - show.row.hold).max(0.0);
    let grown = smooth(since / 0.7);
    let seen = c.alpha * (1.0 - fade);
    let meet = smooth(bad * 5.0);

    let first = stage.marked.unwrap_or(Spot { at: stage.size * Vec2::new(0.38, 0.70), tall: stage.size.y * 0.07 });
    // Alone, the hero is drawn to the boss.
    let second = stage.called.or(stage.boss);
    let blue_left = second.is_none_or(|s| first.at.x <= s.at.x);
    let (left, right) = if blue_left { (Some(first), second) } else { (second, Some(first)) };
    let hue = |l: bool| if l == blue_left { NORTH } else { SOUTH };
    let gap = mix(1.5, 0.12, near * near) * cap * grown * (1.0 - meet);

    let pose = |i: usize| {
        let flat = c.plain(i);
        let side = if c.along(i) < 0.5 { -1.0 } else { 1.0 };
        let settles = smooth((since - 0.25 - 0.4 * rand(i, 601)) / 1.1);
        let spin = c.act * (1.0 - settles) * (since * 9.0 + rand(i, 602) * 2.0 * PI).sin() * 1.5;
        let hum = c.act * settles * (c.t * 31.0 + i as f32).sin() * mix(0.02, 0.09, near);
        let drop = (good - 0.35 * rand(i, 603)).max(0.0);
        let lost = smooth(good * 3.0) * swing(i, 604) * 2.4;
        Pose {
            at: flat.at + Vec2::X * side * gap + thrown(drop, Vec2::new(swing(i, 605), -0.5), 6.0) * cap,
            turn: spin + hum + lost,
            wide: 1.0 - 0.16 * settles * c.act,
            tall: flat.tall * (1.0 + 0.10 * settles * c.act),
            alpha: flat.alpha * (1.0 - fade) * (1.0 - smooth((drop - 0.5) * 2.0)),
            ..flat
        }
    };

    let middle = c.at;
    for (l, spot) in [(true, left), (false, right)] {
        let Some(spot) = spot else { continue };
        let side = if l { -1.0 } else { 1.0 };
        let from = middle + Vec2::X * side * (c.half() + gap + 0.5 * cap);
        let to = chest(spot);
        for line in 0..3usize {
            let bow = (line as f32 - 1.0) * 1.1 * cap + side * 0.4 * cap;
            let bend = (from + to) * 0.5 + (to - from).normalize_or(Vec2::Y).perp() * bow;
            let curve = |u: f32| from.lerp(bend, u).lerp(bend.lerp(to, u), u);
            const STEPS: usize = 10;
            for k in 0..STEPS {
                let (a, b) = (k as f32 / STEPS as f32, (k + 1) as f32 / STEPS as f32);
                if b > grown + 0.01 {
                    break;
                }
                let runs = (1.0 - (((a - c.t * mix(0.7, 1.8, near)).rem_euclid(1.0)) - 0.5).abs() * 2.0).max(0.0);
                page.stroke(curve(a), curve(b), mix(0.05, 0.10, near) * cap, true, true, hue(l), seen * c.act * (0.25 + 0.6 * runs) * (1.0 - smooth(good * 3.0)));
            }
        }
        let on = seen * c.act * smooth((grown - 0.7) / 0.3) * (1.0 - smooth(good * 2.0));
        let beat = 0.5 + 0.5 * (c.t * mix(4.0, 12.0, near)).sin();
        page.prop(Part::Glow, to, Vec2::splat(2.8 * spot.tall), 0.0, [0.0; 3], hue(l), on * (0.30 + 0.25 * beat));
        page.prop(Part::Ring, spot.at + Vec2::Y * spot.tall * 0.95, Vec2::new(3.8, 1.6) * spot.tall, 0.0, [0.14, 0.0, 0.0], hue(l), on * (0.55 + 0.4 * beat));
        ring(page, to, 5.5 * spot.tall, show.end(Phase::Missed, 0.05, 0.5), hue(l));
    }
    if let Some((l, r)) = left.zip(right).filter(|_| stage.called.is_some()) {
        let (a, b) = (l.at + Vec2::Y * l.tall * 0.95, r.at + Vec2::Y * r.tall * 0.95);
        let along = |u: f32| a.lerp(b, u) + Vec2::Y * (u * PI).sin() * 0.5 * l.tall;
        for k in 0..12usize {
            let u = (k as f32 + 0.5) / 12.0;
            let lit = (u - 0.5).abs() * 2.0 > 1.0 - near;
            let rgb = hue(u < 0.5);
            page.prop(Part::Glow, along(u), Vec2::splat(if lit { 0.62 } else { 0.30 } * cap), 0.0, [0.0; 3], rgb, seen * c.act * grown * if lit { 1.0 } else { 0.5 } * (1.0 - smooth(good * 3.0)));
        }
    }
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.95);
    }
    for i in 0..c.n() {
        // The shader reads the second as which pole it is.
        let north = (c.along(i) < 0.5) == blue_left;
        page.face(c.cell(i), &pose(i), [c.act * mix(0.45, 1.0, near.max(show.kick)), f32::from(u8::from(north)), rand(i, 606)]);
    }
    c.bits(page, 22, 607, |k, u| {
        let l = k.is_multiple_of(2);
        let x = c.half() * rand(k, 608) + gap;
        let at = c.at + Vec2::new(if l { -x } else { x }, swing(k, 609) * 1.3 * cap * (1.0 - u));
        (at, cap * 0.12, hue(l), c.act * seen * (u * PI).sin() * mix(0.35, 0.9, near), true)
    });
    ring(page, middle, 9.0 * cap, show.end(Phase::Missed, 0.0, 0.5), Vec3::new(2.4, 2.2, 2.6));
}

const NEEDLES: usize = 11;

/// The line stands its needles up behind it, and throws them.
pub(super) fn spikes(c: &Scene, page: &mut Page) {
    let (show, stage, cap) = (c.show, c.stage, c.cap);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.2), show.end(Phase::Missed, 0.0, 1.0));
    let fade = smooth((good.max(bad) - 0.6) / 0.4);
    let near = 1.0 - show.left;
    let since = (c.t - show.row.hold).max(0.0);
    let seen = c.alpha * c.act * (1.0 - fade);
    let hero = stage.marked.unwrap_or(Spot { at: stage.size * Vec2::new(0.62, 0.70), tall: stage.size.y * 0.07 });
    let over = good.max(bad) > 0.0;

    let thrown_off = (show.progress * NEEDLES as f32).round() as usize;
    let turn_of = |k: usize| {
        let out = (k as f32 - (NEEDLES as f32 - 1.0) * 0.5).abs() as usize;
        NEEDLES - 1 - (2 * out).min(NEEDLES - 1) + usize::from(k > NEEDLES / 2)
    };
    let root = |k: usize| c.at + Vec2::new((k as f32 / (NEEDLES as f32 - 1.0) * 2.0 - 1.0) * c.half() * 0.94, -0.35 * cap);
    let needle = |page: &mut Page, tail: Vec2, way: Vec2, long: f32, heat: f32, alpha: f32| {
        let (tip, thick) = (tail + way * long, 0.20 * cap);
        page.stroke(tail, tip, thick * 1.9, false, true, DARK, alpha * 0.9);
        page.stroke(tail, tail + way * long * 0.66, thick, false, true, Vec3::new(0.42, 0.44, 0.52).lerp(HOT * 0.55, heat), alpha);
        page.stroke(tail + way * long * 0.5, tip, thick * 0.66, false, true, Vec3::new(0.80, 0.84, 0.92).lerp(HOT, heat), alpha);
        page.prop(Part::Glow, tip, Vec2::splat(0.9 * cap), 0.0, [0.0; 3], HOT, alpha * heat * 0.6);
    };
    let mut next = None;
    for k in 0..NEEDLES {
        let order = turn_of(k);
        let gone = order < thrown_off || over;
        let up = back((since - 0.10 * rand(k, 621) - 0.03 * order as f32) / 0.4).max(0.0);
        let fan = root(k).x - c.at.x;
        let stands = Vec2::new(fan / c.half().max(1.0) * 0.75, -1.0).normalize();
        let ready = order == thrown_off && !over;
        let aim = (chest(hero) - root(k)).normalize_or(Vec2::Y);
        let shiver = (c.t * 43.0 + k as f32).sin() * if ready { mix(0.03, 0.10, near) } else { 0.02 };
        let way = Vec2::from_angle(shiver).rotate(stands);
        let long = mix(1.5, 2.1, rand(k, 622)) * cap * up * if ready { 1.25 } else { 1.0 };
        if gone {
            let drop = good.max(0.0) - 0.15 * rand(k, 623);
            if good > 0.0 && order >= thrown_off && drop > 0.0 {
                let at = root(k) + thrown(drop, Vec2::new(swing(k, 624) * 1.4, -1.0), 7.0) * cap;
                needle(page, at, Vec2::from_angle(drop * swing(k, 625) * 5.0).rotate(stands), long, 0.1, seen);
            } else if bad > 0.0 {
                needle(page, root(k), stands, long * (1.0 + 0.6 * smooth(bad * 3.0)), 1.0, seen);
            }
            continue;
        }
        if ready {
            next = Some((root(k) + way * long, aim));
        }
        needle(page, root(k), way, long, if ready { mix(0.7, 1.0, near) } else { 0.30 }, seen);
    }
    if show.blow > 0.0 && !over {
        let u = 1.0 - show.blow;
        let was = stage.was.map_or(chest(hero), chest);
        let from = c.at - Vec2::Y * 1.4 * cap;
        let way = (was - from).normalize_or(Vec2::Y);
        needle(page, from.lerp(was, u * u) - way * cap, way, 1.8 * cap, 1.0, seen * smooth(show.blow * 6.0));
        ring(page, was, 5.0 * hero.tall, (u - 0.75) * 4.0, HOT);
    }
    if let Some((tip, _)) = next {
        let to = chest(hero);
        let bend = Vec2::new((tip.x + to.x) * 0.5, tip.y.min(to.y) - 1.2 * cap);
        let curve = |u: f32| tip.lerp(bend, u).lerp(bend.lerp(to, u), u);
        for k in 0..14usize {
            let u = (k as f32 + (c.t * mix(1.0, 2.4, near)).fract()) / 14.0;
            page.prop(Part::Glow, curve(u), Vec2::splat(mix(0.18, 0.34, near) * cap), 0.0, [0.0; 3], HOT, seen * mix(0.45, 1.0, near) * (u * PI).sin().sqrt());
        }
        let beat = 0.5 + 0.5 * (c.t * mix(4.0, 12.0, near)).sin();
        page.prop(Part::Ring, hero.at + Vec2::Y * hero.tall * 0.95, Vec2::new(4.0, 1.7) * hero.tall, 0.0, [0.14, 0.0, 0.0], HOT, seen * (0.5 + 0.5 * beat));
    }
    let pose = |i: usize| {
        let flat = c.plain(i);
        let recoil = show.blow * (1.0 - (c.along(i) - 0.5).abs());
        let drop = (good - 0.25 * rand(i, 626)).max(0.0);
        Pose {
            at: flat.at + Vec2::Y * (0.12 * recoil + 0.05 * c.act) * cap + thrown(drop, Vec2::new(swing(i, 627), -0.9), 6.5) * cap,
            tall: flat.tall * (1.0 + 0.10 * c.act * smooth(since / 0.4) + 0.35 * smooth(bad * 3.0)),
            wide: 1.0 - 0.08 * c.act,
            turn: drop * swing(i, 628) * 2.0,
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.95);
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i), [(c.act * mix(0.35, 0.9, near)).max(smooth(bad * 3.0)), smooth(good * 3.0), rand(i, 629)]);
    }
    c.bits(page, 16, 630, |k, u| {
        let at = c.at + Vec2::new(swing(k, 631) * c.half(), (-0.3 - 2.6 * u) * cap);
        (at, cap * 0.11, HOT, seen * (1.0 - smooth(good * 3.0)) * (u * PI).sin(), true)
    });
}

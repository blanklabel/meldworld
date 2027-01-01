//! The major bosses' lines, performed (CANON D28).

use super::*;

const GOLD: Vec3 = Vec3::new(1.7, 1.15, 0.42);

/// Nothing the page draws lasts past `fade`.
fn ends(c: &Scene, good: (f32, f32), bad: (f32, f32)) -> (f32, f32, f32) {
    let (good, bad) = (c.show.end(Phase::Answered, good.0, good.1), c.show.end(Phase::Missed, bad.0, bad.1));
    (good, bad, smooth((good.max(bad) - 0.6) / 0.4))
}

fn open(c: &Scene) -> f32 {
    f32::from(u8::from(c.show.over.is_none()))
}

/// The hero it is for, or roughly where one would stand.
fn hero(c: &Scene) -> Spot {
    c.stage.marked.unwrap_or(Spot { at: c.stage.size * Vec2::new(0.62, 0.70), tall: c.stage.size.y * 0.07 })
}

fn mouth(c: &Scene) -> Vec2 {
    let at = c.stage.boss.map_or(c.stage.size * Vec2::new(0.35, 0.25), |b| b.at - Vec2::Y * b.tall * 0.25);
    at.max(Vec2::new(0.0, c.stage.top * 0.86))
}

/// Light from `a` to `b`, `from` wide where it starts and `to` where it lands.
fn beam(page: &mut Page, a: Vec2, b: Vec2, from: f32, to: f32, rgb: Vec3, alpha: f32) {
    let side = (b - a).normalize_or(Vec2::Y).perp() * 0.5;
    if alpha > 0.003 {
        page.push(Quad {
            p: [a - side * from, b - side * to, b + side * to, a + side * from],
            uv: WHOLE,
            at: WHOLE,
            tag: [Part::Strip as u8 as f32, 1.0, 0.0, 1.0],
            color: [rgb.x, rgb.y, rgb.z, alpha],
        });
    }
}

/// The line stands on a track. A lamp a hero, lit one at a time onto whoever it is for, and
/// something coming.
pub(super) fn signal(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad, _) = ends(c, (0.0, 1.0), (0.0, 0.55));
    let fade = smooth((good - 0.75) / 0.25).max(smooth((bad - 0.6) / 0.4));
    let seen = c.alpha * c.act * (1.0 - fade);
    let near = 1.0 - show.left;
    let (half, rail) = (c.half() + 1.8 * cap, c.at.y + 1.05 * cap);
    let left = c.at.x - half;
    for k in 0..17 {
        let x = left + k as f32 / 16.0 * 2.0 * half;
        page.stroke(Vec2::new(x, rail - 0.02 * cap), Vec2::new(x - 0.16 * cap, rail + 0.52 * cap), 0.17 * cap, false, true, Vec3::new(0.24, 0.17, 0.12), seen);
    }
    for (y, thick) in [(0.08, 0.07), (0.38, 0.10)] {
        page.stroke(Vec2::new(left, rail + y * cap), Vec2::new(left + 2.0 * half, rail + y * cap), thick * cap, false, false, Vec3::new(0.62, 0.62, 0.70), seen);
    }

    let lamps = show.chunks();
    let twice = show.row.trial().watch == Watch::Express;
    let across = if twice { lamps.div_ceil(2) } else { lamps };
    let passed = (show.input.progress * lamps as f32).round() as usize;
    for j in 0..lamps {
        let up = if twice && j >= across { 0.0 } else if twice { 1.15 } else { 0.0 };
        let at = Vec2::new(c.at.x + (((j % across) as f32 + 0.5) / across as f32 - 0.5) * 1.8 * c.half(), c.at.y - (1.65 + up) * cap);
        page.stroke(at, Vec2::new(at.x, c.at.y - 0.95 * cap), 0.09 * cap, false, false, Vec3::new(0.16, 0.15, 0.17), seen);
        page.prop(Part::Spark, at, Vec2::splat(0.95 * cap), 0.0, [0.0; 3], Vec3::new(0.02, 0.02, 0.03), seen * 1.0);
        let now = j == passed && show.over.is_none();
        let (rgb, big, lit) = if j < passed || good > 0.0 {
            (Vec3::new(0.25, 1.9, 0.55), 1.2, 0.8)
        } else if now {
            (Vec3::new(2.8, 1.15, 0.20), 2.2, 0.75 + 0.25 * (c.t * 7.0).sin())
        } else {
            (Vec3::new(1.5, 0.10, 0.05), 0.9, 0.55 + 0.45 * smooth(bad * 4.0))
        };
        page.prop(Part::Glow, at, Vec2::splat(big * cap), 0.0, [0.0; 3], rgb, seen * lit);
        page.prop(Part::Spark, at, Vec2::splat(0.5 * cap), 0.0, [1.0, 0.0, 0.0], rgb, seen * lit);
        if now {
            if let Some(h) = c.stage.marked {
                let foot = h.at + Vec2::Y * h.tall * 0.95;
                beam(page, at, foot, 0.3 * cap, 2.6 * h.tall, Vec3::new(1.5, 0.70, 0.16), seen * 0.42 * lit);
                page.prop(Part::Glow, foot, Vec2::new(5.0, 2.2) * h.tall, 0.0, [0.0; 3], Vec3::new(2.4, 1.05, 0.22), seen * 0.65 * lit);
            }
        }
    }

    let train = left + 2.0 * half * (0.62 * near * near + 1.3 * smooth(bad));
    let lamp = Vec2::new(train, rail - 0.55 * cap);
    let glare = seen * open(c) * (0.25 + 0.75 * near) + smooth(bad * 6.0) * (1.0 - bad) * c.alpha;
    page.prop(Part::Glow, lamp, Vec2::splat(mix(1.6, 6.5, near) * cap * (1.0 + 2.2 * bad)), 0.0, [0.0; 3], Vec3::new(2.6, 2.1, 1.3), glare * 0.9);
    beam(page, lamp, Vec2::new(train + 5.0 * cap, rail), 0.3 * cap, 1.8 * cap, Vec3::new(1.5, 1.2, 0.7), glare * 0.5 * (1.0 - bad));

    let din = c.act * near * near * open(c) * 0.09 * cap;
    let run = good * 1.25;
    let pose = |i: usize| {
        let flat = c.plain(i);
        let rattle = Vec2::new((c.t * 51.0 + i as f32 * 2.1).sin() * 0.5, (c.t * 43.0 + i as f32 * 1.3).cos()) * din;
        let gone = smooth((run - c.along(i) * 0.7 - 0.25) / 0.35);
        let blown = Vec2::new(2.2, -0.7 - rand(i, 201)) * gone * cap;
        let hit = smooth((bad * 1.7 - c.along(i) * 0.6) / 0.35);
        let thrown = Vec2::new(5.0 + 3.0 * rand(i, 202), swing(i, 203) * 3.4 - 0.8) * hit * cap;
        Pose {
            at: flat.at + rattle + blown + thrown,
            turn: gone * swing(i, 204) * 0.7 + hit * swing(i, 205) * 2.4,
            alpha: flat.alpha * (1.0 - fade) * (1.0 - 0.9 * gone),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.85);
    }
    for i in 0..c.n() {
        let lit = (1.0 - ((pose(i).at.x - train).abs() / (4.2 * cap)).min(1.0)) * c.act * open(c) * (0.3 + 0.7 * near);
        page.face(c.cell(i), &pose(i), [lit.max(smooth(bad * 5.0)), 0.0, rand(i, 206)]);
    }
    if good > 0.0 && good < 1.0 {
        for k in 0..8usize {
            let long = 3.0 * cap;
            let x = left - 2.0 * cap + (run * 1.5) * (2.0 * half + 9.0 * cap) - k as f32 * (long + 0.25 * cap);
            if x < left - long || x > left + 2.0 * half + 1.5 * cap {
                continue;
            }
            let at = Vec2::new(x, rail - 0.85 * cap + (c.t * 60.0 + k as f32).sin() * 0.03 * cap);
            page.prop(Part::Plate, at, Vec2::new(long, 1.9 * cap), 0.0, [long / cap, 1.9, rand(k, 207)], Vec3::splat(-0.05), c.alpha * (1.0 - fade));
            for w in [-0.3f32, 0.0, 0.3] {
                page.prop(Part::Glow, at + Vec2::new(w * long, -0.25 * cap), Vec2::splat(1.1 * cap), 0.0, [0.0; 3], Vec3::new(2.6, 1.4, 0.4), c.alpha * (1.0 - fade) * 0.9);
            }
        }
    }
    ring(page, c.at, 1100.0 * c.s, bad, Vec3::new(2.6, 1.9, 1.0));
}

fn wheel(page: &mut Page, at: Vec2, r: f32, turn: f32, rgb: Vec3, alpha: f32) {
    if alpha <= 0.003 {
        return;
    }
    page.prop(Part::Ring, at, Vec2::splat(2.0 * r), 0.0, [0.30, 0.0, 0.0], rgb * 0.8, alpha);
    let teeth = ((r * 0.24).round() as usize).clamp(8, 12);
    for k in 0..teeth {
        let d = Vec2::from_angle(turn + k as f32 / teeth as f32 * 2.0 * PI);
        page.stroke(at + d * r * 0.92, at + d * r * 1.18, r * 0.24, false, true, rgb, alpha);
    }
    for k in 0..3 {
        let d = Vec2::from_angle(turn + k as f32 / 3.0 * PI);
        page.stroke(at - d * r * 0.86, at + d * r * 0.86, r * 0.11, false, true, rgb * 0.8, alpha);
    }
}

/// Wheels in mesh under the line, wound a tooth at a time for as long as the Cogwright is up.
pub(super) fn cog(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad, fade) = ends(c, (0.0, 1.1), (0.0, 0.9));
    let near = 1.0 - show.left;
    let seen = c.alpha * c.act * (1.0 - fade);
    let pace = mix(1.6, 3.0, near) * (1.0 - 0.6 * show.progress);
    let beat = c.t * pace;
    let teeth = beat.floor() + back(beat.fract() * 3.2);
    let turned = teeth * 0.26 + smooth(good) * -7.0 + bad * bad * 16.0;
    let snap = (1.0 - (beat.fract() * 5.0).min(1.0)) * c.act * open(c);
    let brass = Vec3::new(0.86, 0.56, 0.22).lerp(Vec3::new(2.4, 1.5, 0.5), smooth(bad * 2.0)).lerp(Vec3::new(0.34, 0.27, 0.20), 0.7 * show.progress * open(c));
    const SIZES: [f32; 4] = [1.15, 0.80, 1.0, 0.70];
    let rounds = (2.0 * c.half() / (2.12 * SIZES.iter().sum::<f32>() * cap)).round().clamp(1.0, 3.0);
    let scale = 2.0 * c.half() / (2.12 * SIZES.iter().sum::<f32>() * rounds);
    let mut x = c.at.x - c.half();
    let mut k = 0usize;
    while k < 4 * rounds as usize {
        let r = SIZES[k % 4] * scale;
        let way = if k.is_multiple_of(2) { 1.0 } else { -1.0 };
        let fall = thrown(good * 0.9, Vec2::new(swing(k, 211) * 3.0, -1.5 - 2.0 * rand(k, 212)), 8.0) * cap;
        let at = Vec2::new(x + r, c.at.y + if k.is_multiple_of(2) { 0.75 } else { 1.05 } * cap) + fall;
        wheel(page, at, r, way * turned * cap / r + k as f32 * 0.3, brass, seen * 0.95);
        x += 2.12 * r;
        k += 1;
    }
    if let Some(b) = c.stage.bodies.first().copied().flatten().filter(|_| show.over.is_none()) {
        let from = b.at - Vec2::Y * b.tall * 0.2;
        let to = Vec2::new(from.x.clamp(c.at.x - c.half(), c.at.x + c.half()), c.at.y + 0.2 * cap);
        for k in 0..9 {
            let u = (k as f32 + (teeth * 0.5).fract()) / 9.0;
            page.prop(Part::Ring, from.lerp(to, u), Vec2::new(0.42, 0.30) * cap, (to - from).to_angle(), [0.4, 0.0, 0.0], brass * 1.4, seen * 0.9);
        }
        page.prop(Part::Glow, b.at, Vec2::splat(3.4 * b.tall), 0.0, [0.0; 3], GOLD, seen * (0.18 + 0.30 * snap));
    }
    let to = mouth(c);
    let pose = |i: usize| {
        let flat = c.plain(i);
        let way = if i.is_multiple_of(2) { 1.0 } else { -1.0 };
        let hop = Vec2::Y * -way * 0.10 * cap * snap * (1.0 - show.progress);
        let sag = show.progress * open(c) * way * 0.16;
        let fall = thrown(good, Vec2::new(swing(i, 213) * 1.8, -1.2 * rand(i, 214)), 7.5) * cap;
        let drawn = smooth((bad - 0.35 * c.along(i)) / 0.55);
        Pose {
            at: (flat.at + hop + fall).lerp(to, drawn),
            cap: flat.cap * (1.0 - 0.6 * drawn),
            turn: way * 0.09 * snap + sag + good * swing(i, 215) * 3.0,
            alpha: flat.alpha * (1.0 - fade) * (1.0 - smooth((drawn - 0.85) / 0.15)),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.9);
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i), [(0.35 * snap).max(smooth(bad * 3.0)), (0.7 * show.progress * open(c)).max(smooth(good * 3.0)), rand(i, 216)]);
    }
    if bad > 0.0 {
        page.prop(Part::Glow, to, Vec2::splat(330.0 * c.s * smooth(bad)), 0.0, [0.0; 3], GOLD, c.alpha * (1.0 - fade) * 0.8);
    }
}

/// Each third of the line swells into a pod. Cut, it withers where it stands, and comes back.
pub(super) fn pod(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad, _) = ends(c, (0.35, 1.0), (0.0, 0.8));
    let fade = smooth((good - 0.55) / 0.45).max(smooth((bad - 0.55) / 0.45));
    let count = show.chunks();
    let near = 1.0 - show.left;
    let dead = |j: usize| match (c.off(j), c.dropped(j)) {
        (Some(t), _) => smooth(t / 0.45),
        (None, Some(t)) if show.lost().is_none() => 1.0 - back(t / 0.5),
        _ => 0.0,
    };
    let span = |j: usize| {
        let on: Vec<usize> = (0..c.n()).filter(|&i| c.chunk(i) == j).collect();
        let x = |i: usize| c.at.x + show.line.glyphs[i].1 * cap;
        on.first().zip(on.last()).map(|(a, b)| (x(*a), x(*b)))
    };
    let swell = |j: usize| {
        let pulse = 0.5 + 0.5 * (c.t * mix(2.0, 4.5, near) + j as f32 * 2.1).sin();
        c.act * (1.0 - dead(j)) * (mix(0.45, 0.85, near) + 0.16 * pulse) * (1.0 + 1.6 * smooth(bad * 4.0))
    };
    for j in 0..count {
        let Some((x0, x1)) = span(j) else { continue };
        let (at, wide) = (Vec2::new((x0 + x1) * 0.5, c.at.y), x1 - x0 + 1.8 * cap);
        let live = c.alpha * c.act * (1.0 - fade) * (1.0 - dead(j).clamp(0.0, 1.0));
        page.prop(Part::Glow, at, Vec2::new(wide * 1.35, 5.2 * cap), 0.0, [0.55, 0.0, 0.0], Vec3::new(0.14, 0.34, 0.09), live);
        page.prop(Part::Glow, at + Vec2::Y * 0.3 * cap, Vec2::new(wide * 0.9, 2.9 * cap * (0.7 + swell(j) * 0.4)), 0.0, [0.0; 3], Vec3::new(0.75, 1.7, 0.42), live * (0.35 + 0.4 * swell(j)));
        for k in 0..6 {
            let (a, b) = (k as f32 / 6.0, (k + 1) as f32 / 6.0);
            let spot = |u: f32| Vec2::new(mix(x0 - 0.5 * cap, x1 + 0.5 * cap, u), c.at.y + (1.15 + 0.32 * swell(j)) * cap * (u * PI).sin().max(0.0).sqrt());
            page.stroke(spot(a), spot(b), 0.13 * cap, false, true, Vec3::new(0.36, 0.60, 0.22), live * 0.9);
        }
    }
    let pose = |i: usize| {
        let flat = c.plain(i);
        let j = c.chunk(i);
        let Some((x0, x1)) = span(j) else { return flat };
        let u = if x1 > x0 { (flat.at.x - x0) / (x1 - x0) } else { 0.5 };
        let hump = (0.15 + 0.85 * (u.clamp(0.0, 1.0) * PI).sin()) * swell(j);
        let gone = dead(j).clamp(0.0, 1.0);
        let droop = Vec2::new((0.5 - u) * 0.5, 0.42 + 0.2 * rand(i, 221)) * gone * cap;
        let drift = Vec2::new(swing(i, 222) * 0.8, 1.9) * good * cap;
        let burst = Vec2::new((u - 0.5) * 6.0 + swing(i, 223) * 2.0, -2.0 * rand(i, 224) + swing(i, 225) * 2.4) * smooth(bad) * cap;
        Pose {
            at: flat.at + Vec2::Y * -0.10 * hump * cap + droop + drift + burst,
            cap: flat.cap * (1.0 + 0.20 * hump - 0.24 * gone),
            tall: TALL * (1.0 + 0.42 * hump),
            turn: gone * swing(i, 226) * 0.45 + bad * swing(i, 227) * 2.0,
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.85);
    }
    for i in 0..c.n() {
        let j = c.chunk(i);
        page.face(c.cell(i), &pose(i), [dead(j).clamp(0.0, 1.0), swell(j).min(1.0), rand(i, 228)]);
    }
    if show.over.is_none() || bad > 0.0 {
        c.bits(page, 26, 229, |k, u| {
            let j = k % count;
            let (x0, x1) = span(j).unwrap_or((c.at.x, c.at.x));
            let from = Vec2::new(mix(x0, x1, rand(k, 231)), c.at.y - 0.6 * cap);
            let up = Vec2::new(swing(k, 232) * 1.2, -2.2 - 2.0 * bad) * u * cap * (1.0 + 2.0 * bad);
            (from + up, 0.20 * cap, Vec3::new(1.2, 2.1, 0.6), c.act * (1.0 - fade) * (u * PI).sin() * (1.0 - dead(j).clamp(0.0, 1.0)), true)
        });
    }
    ring(page, c.at, 1100.0 * c.s, bad, Vec3::new(0.9, 2.0, 0.5));
}

/// The letters come loose and settle on the hero, where they take.
pub(super) fn spore(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad, fade) = ends(c, (0.0, 1.1), (0.25, 0.95));
    let h = hero(c);
    let (head, near) = (h.at - Vec2::Y * h.tall * 0.5, 1.0 - show.left);
    let shaken = (show.progress * 0.8 + show.kick * 0.25).min(0.95);
    let settled = |i: usize| c.act * smooth((near * 1.5 - 0.12 - 0.75 * rand(i, 241)) / 0.45) * (1.0 - shaken);
    let seen = c.alpha * c.act * (1.0 - fade);
    page.prop(Part::Glow, h.at, Vec2::splat(mix(3.0, 5.0, near) * h.tall), 0.0, [0.0; 3], Vec3::new(1.5, 0.42, 0.95), seen * (0.30 + 0.45 * near) * (1.0 - 0.6 * shaken));
    let bloom = (near * (1.0 - shaken)).max(smooth(bad * 4.0)) * (1.0 - good);
    for k in 0..12 {
        let around = Vec2::from_angle(k as f32 / 12.0 * 2.0 * PI + c.t * 0.12);
        let long = h.tall * mix(0.35, 1.05, bloom) * (1.0 + 0.9 * smooth(bad * 3.0));
        let at = head + around * Vec2::new(1.0, 0.62) * (0.35 * h.tall + long * 0.5);
        page.prop(Part::Glow, at, Vec2::new(long * 1.5, h.tall * 0.62), around.to_angle(), [0.35, 0.0, 0.0], Vec3::new(1.7, 0.55, 1.15), seen * smooth(bloom * 3.0) * 0.8);
    }
    let boss = mouth(c);
    let pose = |i: usize| {
        let flat = c.plain(i);
        let u = settled(i).max(smooth(bad * 5.0));
        let around = Vec2::from_angle(rand(i, 242) * 2.0 * PI + c.t * 0.25 * swing(i, 243));
        let on = head + around * Vec2::new(1.5, 1.05) * h.tall * (0.55 + 0.6 * rand(i, 244));
        let float = Vec2::new((c.t * 1.1 + i as f32).sin() * 0.7, (c.t * 0.8 + i as f32 * 1.7).cos() * 0.28) * (u * PI).sin() * cap;
        let loose = Vec2::new(0.0, (c.t * 1.6 + i as f32 * 0.9).sin() * 0.06) * cap * c.act;
        let blown = around * Vec2::new(5.5, 4.0) * smooth(good) * cap + Vec2::Y * good * good * 3.0 * cap;
        let fed = smooth((bad - 0.30 - 0.3 * rand(i, 245)) / 0.4);
        Pose {
            at: (flat.at.lerp(on, u) + float + loose + blown).lerp(boss, fed),
            cap: mix(flat.cap, (0.62 * h.tall).min(flat.cap), u) * (1.0 - 0.5 * fed),
            turn: u * swing(i, 246) * 0.6 + good * swing(i, 247) * 3.0,
            alpha: flat.alpha * (1.0 - fade) * (1.0 - smooth((fed - 0.8) / 0.2)),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.8);
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i), [settled(i).max(smooth(bad * 5.0)), smooth(good * 3.0), rand(i, 248)]);
    }
    if show.over.is_none() {
        c.bits(page, 34, 249, |k, u| {
            let from = Vec2::new(c.at.x + swing(k, 251) * c.half(), c.at.y + 0.5 * cap);
            let to = head + Vec2::new(swing(k, 252), swing(k, 253) * 0.6) * h.tall;
            let sway = Vec2::new((u * 7.0 + k as f32).sin() * 0.6 * cap, 0.0);
            (from.lerp(to, u) + sway, 0.18 * cap, Vec3::new(1.9, 0.95, 1.5), c.act * (u * PI).sin() * 0.9, true)
        });
    }
    if bad > 0.0 {
        beam(page, head, boss, 1.6 * h.tall, 0.8 * h.tall, Vec3::new(1.8, 0.5, 1.2), c.alpha * (bad * PI).sin() * 0.7);
    }
}

/// The words run, and what is behind them gains on the last of them. A guard lets it by overhead.
pub(super) fn chase(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad, fade) = ends(c, (0.0, 1.0), (0.0, 0.8));
    let near = 1.0 - show.left;
    let seen = c.alpha * c.act * (1.0 - fade);
    let half = c.half();
    let pace = mix(7.0, 12.0, near);
    let bound = |i: usize| {
        let a = (c.t - show.row.hold) * pace - i as f32 * 0.55;
        (a.sin().max(0.0), a.cos())
    };
    let ground = c.at.y + 0.78 * cap;
    let behind = c.at.x - half - mix(4.6, 0.9, near) * cap - 0.7 * cap * show.kick;
    let jaw = behind + 3.6 * half * smooth(good) + 2.5 * half * smooth(bad);
    let over = -2.6 * cap * (smooth(good) * PI).sin();
    let gape = (0.9 + 0.35 * (c.t * pace * 0.5).sin()) * (1.0 - 0.8 * smooth((bad - 0.45) * 5.0));
    let throat = Vec2::new(jaw - 1.5 * cap, c.at.y + over);
    page.prop(Part::Glow, throat, Vec2::new(7.0, 5.0) * cap, 0.0, [0.0; 3], Vec3::new(0.55, 0.05, 0.12), seen * (0.45 + 0.4 * near));
    page.prop(Part::Dark, throat - Vec2::X * 1.2 * cap, Vec2::new(5.2, 2.2 + gape) * cap, 0.0, [1.0, 0.0, 0.0], Vec3::ONE, seen);
    for k in 0..7usize {
        for up in [-1.0f32, 1.0] {
            let u = k as f32 / 6.0;
            let at = throat + Vec2::new(mix(-0.9, 1.5, u), up * mix(0.35, 0.95, u) * (0.5 + gape * 0.5)) * cap;
            let long = mix(0.55, 0.95, u) * cap;
            page.prop(Part::Tooth, at, Vec2::new(0.42 * cap, long), if up < 0.0 { 0.0 } else { PI } - up * 0.25, [0.0, near, 0.0], Vec3::ONE, seen);
        }
    }
    for (k, side) in [(0usize, -0.25f32), (1, 0.25)] {
        let root = throat + Vec2::new(-0.6 + side, -1.1 * (0.5 + gape * 0.5)) * cap;
        let tip = root + Vec2::new(-1.7 - 0.3 * bound(k).1, -1.5 + 0.4 * bound(k + 3).0) * cap;
        page.stroke(root, tip, 0.42 * cap, false, true, Vec3::new(0.10, 0.06, 0.15), seen);
        page.stroke(root.lerp(tip, 0.2), root.lerp(tip, 0.85), 0.18 * cap, false, true, Vec3::new(0.70, 0.20, 0.26), seen);
    }
    let pose = |i: usize| {
        let flat = c.plain(i);
        let (up, lean) = bound(i);
        let run = c.act * (1.0 - smooth(good));
        let eaten = smooth((bad - 0.10 - 0.55 * c.along(i)) / 0.20);
        let duck = (smooth(good * 2.0) * PI).sin() * 0.45;
        Pose {
            at: flat.at + Vec2::new(0.10 * lean * run, -0.42 * up * run + duck) * cap + Vec2::new(-0.8, 0.0) * eaten * cap,
            turn: (-0.16 * lean) * run,
            lean: -0.22 * run,
            tall: flat.tall * (1.0 - 0.45 * duck),
            cap: flat.cap * (1.0 - 0.6 * eaten),
            alpha: flat.alpha * (1.0 - fade) * (1.0 - eaten),
            ..flat
        }
    };
    if show.over.is_none() {
        c.bits(page, 26, 291, |k, u| {
            let x = c.at.x + swing(k, 293) * half - u * 1.4 * cap;
            (Vec2::new(x, ground - u * 0.35 * cap), 0.20 * cap * (1.0 - 0.4 * u), Vec3::new(0.80, 0.66, 0.46), c.act * (1.0 - u) * 0.7, false)
        });
    }
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.85);
    }
    for i in 0..c.n() {
        let hunted = c.act * smooth((near * 1.25 - c.along(i)) / 0.25);
        page.face(c.cell(i), &pose(i), [hunted.max(smooth(bad * 5.0)), smooth(good * 3.0), rand(i, 295)]);
    }
    ring(page, hero(c).at, 5.0 * cap, bad, Vec3::new(1.6, 0.25, 0.35));
}

/// A laid table. Each blow is a course, and it goes in his mouth; then he has had enough.
pub(super) fn feast(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad, _) = ends(c, (0.3, 1.0), (0.0, 0.75));
    let fade = smooth((good - 0.4) / 0.6).max(smooth((bad - 0.6) / 0.4));
    let seen = c.alpha * c.act * (1.0 - fade);
    let to = mouth(c);
    let near = 1.0 - show.left;
    let (half, top) = (c.half() + 1.3 * cap, c.at.y + 0.72 * cap);
    let laid = smooth((c.t - show.row.hold) / 0.6);
    let (l, r) = (c.at.x - half * laid, c.at.x + half * laid);
    let flip = smooth(bad * 2.0);
    let tilt = |at: Vec2| at + Vec2::new((at.x - c.at.x) * 0.3, -1.6 * cap * ((at.x - l) / (r - l).max(1.0))) * flip;
    let cloth = |a: f32, b: f32, rgb: Vec3, page: &mut Page| {
        let (ya, yb) = (top + a * cap, top + b * cap);
        page.push(Quad {
            p: [tilt(Vec2::new(l, ya)), tilt(Vec2::new(r, ya)), tilt(Vec2::new(r + 0.35 * cap * b, yb)), tilt(Vec2::new(l - 0.35 * cap * b, yb))],
            uv: WHOLE,
            at: Rect::new(0.0, 0.5, 1.0, 0.5),
            tag: [Part::Strip as u8 as f32, 0.0, 0.0, 0.0],
            color: [rgb.x, rgb.y, rgb.z, seen * 0.94],
        });
    };
    cloth(-0.12, 0.42, Vec3::new(0.46, 0.05, 0.09), page);
    cloth(0.42, 1.35, Vec3::new(0.25, 0.018, 0.045), page);
    cloth(0.38, 0.48, GOLD * 0.55, page);
    cloth(1.30, 1.40, GOLD * 0.45, page);
    let count = show.chunks();
    let middle = |j: usize| {
        let on: Vec<f32> = (0..c.n()).filter(|&i| c.chunk(i) == j).map(|i| show.line.glyphs[i].1).collect();
        c.at.x + (on.iter().sum::<f32>() / on.len().max(1) as f32) * cap
    };
    let rattle = |j: usize| Vec2::Y * (c.t * 37.0 + j as f32 * 2.0).sin() * 0.04 * cap * (show.kick + show.held * near);
    for j in 0..count {
        let toss = thrown(bad, Vec2::new(swing(j, 261) * 6.0, -4.0 - rand(j, 262)), 8.0) * cap;
        let at = tilt(Vec2::new(middle(j), top + 0.12 * cap)) + toss + rattle(j);
        let size = Vec2::new(1.75 * c.half() / count as f32, 0.62 * cap) * (0.6 + 0.4 * laid);
        page.prop(Part::Glow, at, size * 1.1, bad * swing(j, 263) * 3.0, [0.9, 0.0, 0.0], Vec3::new(0.95, 0.92, 0.86), seen);
        page.prop(Part::Ring, at, size, bad * swing(j, 263) * 3.0, [0.16, 0.0, 0.0], GOLD * 1.1, seen);
    }
    for side in [-1.0f32, 1.0] {
        let burnt = mix(1.0, 0.25, near);
        let foot = tilt(Vec2::new(c.at.x + side * (half - 0.5 * cap) * laid, top));
        let wick = foot - Vec2::Y * (0.35 + 1.25 * burnt) * cap;
        page.stroke(foot, wick, 0.26 * cap, false, true, Vec3::new(0.90, 0.80, 0.62), seen);
        let lick = 0.85 + 0.15 * (c.t * 13.0 + side * 2.0).sin() + 0.10 * (c.t * 29.0).sin();
        let lit = seen * lick * (1.0 - smooth(good * 3.0)) * (1.0 - flip);
        page.prop(Part::Glow, wick - Vec2::Y * 0.25 * cap, Vec2::splat(3.6 * cap), 0.0, [0.0; 3], Vec3::new(2.2, 1.05, 0.30), lit * 0.55);
        page.prop(Part::Spark, wick - Vec2::Y * 0.28 * cap, Vec2::new(0.34, 0.75) * cap, 0.0, [1.0, 0.0, 0.0], Vec3::new(3.2, 1.9, 0.6), lit);
    }

    let full = show.held.max(0.35 * show.progress) * (1.0 - smooth(good * 2.0));
    let strain = 1.0 + 0.10 * (c.t * mix(4.0, 11.0, near)).sin() * show.held;
    page.prop(Part::Glow, to, Vec2::splat(mix(70.0, 230.0, full) * strain * c.s), 0.0, [0.0; 3], Vec3::new(2.0, 0.42, 0.30), c.alpha * c.act * (1.0 - fade) * (0.25 + 0.6 * full));
    let eaten = |i: usize| c.off(c.chunk(i)).filter(|_| bad == 0.0).map_or(0.0, |t| smooth((t - 0.12 * c.along(i)) / 0.42));
    let pose = |i: usize| {
        let flat = c.plain(i);
        let u = eaten(i);
        let lure = smooth(near) * 0.10 * (c.t * 3.0 + i as f32).sin() * open(c);
        let arc = Vec2::Y * -1.6 * cap * (u * PI).sin();
        let spat = (Vec2::new((c.along(i) - 0.5) * 1.5, 0.75 + 0.4 * rand(i, 264)) * c.stage.size.y * 0.6) * smooth(bad);
        let from = if bad > 0.0 { to + spat } else { flat.at.lerp(to, u) + arc + Vec2::Y * lure * cap };
        Pose {
            at: from + rattle(c.chunk(i)),
            cap: flat.cap * if bad > 0.0 { mix(0.4, 1.8, bad) } else { 1.0 - 0.75 * u },
            turn: u * swing(i, 265) * 1.6 + bad * swing(i, 266) * 1.6,
            alpha: flat.alpha * (1.0 - fade) * (1.0 - smooth((u - 0.85) / 0.15)),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.8);
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i), [smooth(bad * 5.0), 0.0, rand(i, 267)]);
    }
    ring(page, to, 420.0 * c.s, show.end(Phase::Answered, 0.0, 0.8), GOLD);
    ring(page, to, 1300.0 * c.s, bad, Vec3::new(2.4, 0.35, 0.22));
}

/// The line is the back of a chair, and it closes round whoever it was drawn out for.
pub(super) fn seat(c: &Scene, page: &mut Page) {
    let (show, stage) = (c.show, c.stage);
    let (good, _, fade) = ends(c, (0.0, 0.9), (0.35, 0.9));
    let shut = smooth(show.end(Phase::Missed, 0.0, 0.14));
    let h = hero(c);
    let near = 1.0 - show.left;
    let sat = back((c.t - show.row.hold) / 0.6);
    let hold = (near * (1.0 - 0.35 * show.braced)).max(shut);
    // Clear of the arena's floor at its widest, whatever the camera makes of the hero.
    let wide = h.tall.clamp(0.055 * stage.size.y, 0.10 * stage.size.y) * mix(3.0, 1.75, hold) * (1.0 + 2.6 * smooth(good));
    let middle = h.at + Vec2::Y * h.tall * 0.05 + Vec2::Y * -0.012 * stage.size.y;
    let span = mix(2.5, 5.7, hold);
    let place = |u: f32| {
        let a = -FRAC_PI_2 + (u - 0.5) * span;
        (middle + Vec2::from_angle(a) * wide * Vec2::new(1.0, 0.94), a + FRAC_PI_2)
    };
    let seen = c.alpha * c.act * (1.0 - fade);
    page.prop(Part::Glow, middle, Vec2::splat(3.4 * wide), 0.0, [0.45, 0.0, 0.0], Vec3::new(0.42, 0.015, 0.05), seen * (0.55 + 0.35 * near));
    let velvet = Vec3::new(0.62, 0.045, 0.10).lerp(Vec3::new(1.5, 0.10, 0.10), shut);
    for k in 0..26 {
        let (a, b) = (place(k as f32 / 26.0 * 1.04 - 0.02).0, place((k + 1) as f32 / 26.0 * 1.04 - 0.02).0);
        let part = (a - middle).normalize_or_zero() * smooth(good) * (0.4 + rand(k, 271)) * wide * 0.5;
        page.stroke(a + part, b + part, 0.50 * wide, false, false, velvet, seen * 0.92);
        let out = (a - middle).normalize_or(Vec2::Y) * 0.27 * wide;
        page.stroke(a + out + part, b + out + part, 0.055 * wide, false, true, GOLD * 0.8, seen);
        page.stroke(a - out + part, b - out + part, 0.055 * wide, false, true, GOLD * 0.8, seen);
    }
    for u in [-0.02f32, 1.02] {
        let (at, _) = place(u);
        page.prop(Part::Spark, at, Vec2::splat(0.55 * wide), 0.0, [0.0; 3], GOLD * 0.9, seen);
        page.prop(Part::Glow, at, Vec2::splat(0.8 * wide), 0.0, [0.0; 3], GOLD, seen * 0.5);
    }
    let foot = h.at + Vec2::Y * h.tall;
    let beat = 0.5 + 0.5 * (c.t * mix(3.0, 9.0, near)).sin();
    page.prop(Part::Glow, foot, Vec2::new(5.0, 2.2) * h.tall, 0.0, [0.0; 3], Vec3::new(1.9, 0.18, 0.16), seen * (0.3 + 0.35 * beat) * (1.0 - good));
    let fit = (wide * span * 0.92 / show.line.width).min(0.36 * wide);
    let pose = |i: usize| {
        let flat = c.plain(i);
        let u = 0.5 + show.line.glyphs[i].1 * fit / (wide * span);
        let (at, turn) = place(u);
        let away = (at - middle).normalize_or(Vec2::NEG_Y) * smooth(good) * (1.0 + 2.0 * rand(i, 272)) * wide;
        Pose {
            at: flat.at.lerp(at + away, sat),
            cap: mix(flat.cap, fit, sat),
            turn: turn * sat + good * swing(i, 273) * 1.8,
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.7);
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i), [shut, 0.0, rand(i, 274)]);
    }
    ring(page, middle, 6.0 * wide, show.end(Phase::Missed, 0.08, 0.5), Vec3::new(2.4, 0.30, 0.24));
    ring(page, middle, 5.0 * wide, show.end(Phase::Answered, 0.0, 0.6), GOLD);
}

/// Seconds before the moment starts over.
const LOOP: f32 = 2.6;

/// The same moment over and over: the line slips forward and is taken back, and each time one
/// more of it is left behind. Every hero who repeats themself leaves another.
pub(super) fn echo(c: &Scene, page: &mut Page) {
    let (show, cap) = (c.show, c.cap);
    let (good, bad, _) = ends(c, (0.0, 1.2), (0.0, 0.7));
    let fade = smooth((good - 0.55) / 0.45).max(smooth((bad - 0.6) / 0.4));
    let near = 1.0 - show.left;
    let still = smooth(good * 3.0);
    let slip = |t: f32| {
        let u = ((t - show.row.hold).max(0.0) / LOOP).fract();
        if u < 0.86 { smooth(u / 0.86) } else { 1.0 - smooth((u - 0.86) / 0.14) }
    };
    let seen = c.alpha * c.act * (1.0 - fade);
    let (hub, wide) = c.stage.boss.map_or((c.at, 5.0 * cap), |b| (b.at, 2.1 * b.tall));
    let hour = ((c.t / LOOP).floor() + back((c.t / LOOP).fract() * 6.0)) * PI / 6.0;
    for (k, r) in [1.0f32, 1.32].into_iter().enumerate() {
        for j in 0..18usize {
            if rand(j, 281 + k as u32) < 0.24 {
                continue;
            }
            let way = if k == 0 { 1.0 } else { -1.0 };
            let at = |j: f32| hub + Vec2::from_angle(way * hour * 0.5 + j / 18.0 * 2.0 * PI) * wide * r * Vec2::new(1.0, 0.94) * (1.0 + 0.9 * smooth(bad));
            page.stroke(at(j as f32), at(j as f32 + 0.86), 5.0 * c.s, false, false, GOLD * mix(0.75, 1.2, near), seen * 0.85);
        }
    }
    let hand = Vec2::from_angle(hour - FRAC_PI_2);
    page.stroke(hub + hand * wide * 0.72, hub + hand * wide * 1.26, 7.0 * c.s, false, true, Vec3::new(1.4, 1.5, 1.9), seen);

    let left_behind = 2 + (show.progress * 4.0).round() as usize;
    let copy = |i: usize, k: usize| {
        let flat = c.plain(i);
        let t = c.t - k as f32 * 0.30;
        let gone = 1.0 - still;
        let on = (slip(t) - 0.5) * 1.3 * c.act * gone;
        let rise = -(k as f32) * mix(0.42, 0.60, near) * c.act * gone;
        let slam = 1.0 + smooth(bad) * (0.5 + 0.35 * k as f32);
        Pose {
            at: c.at + (flat.at - c.at) * slam + Vec2::new(on, rise * (1.0 - smooth(bad * 6.0))) * cap + Vec2::Y * -0.9 * cap * smooth((good - 0.4) / 0.6),
            cap: flat.cap * slam,
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &copy(i, 0), 0.85);
    }
    for k in (1..=left_behind.min(5)).rev() {
        let tone = if k.is_multiple_of(2) { Vec3::new(0.42, 0.55, 0.95) } else { Vec3::new(0.85, 0.62, 0.26) };
        for i in 0..c.n() {
            let p = copy(i, k);
            page.letter(Part::Plain, c.cell(i), &Pose { alpha: p.alpha * c.act * (1.0 - still) * 0.62 / k as f32, ..p }, [0.0; 3], tone, (0.0, 1.0));
        }
    }
    for i in 0..c.n() {
        let back = 1.0 - smooth((((c.t - show.row.hold).max(0.0) / LOOP).fract() - 0.86).abs() / 0.10);
        page.face(c.cell(i), &copy(i, 0), [(back * c.act * open(c)).max(smooth(bad * 5.0)), still, rand(i, 283)]);
    }
    ring(page, hub, 5.5 * wide, good, Vec3::new(0.9, 1.1, 1.7));
    ring(page, hub, 7.0 * wide, bad, GOLD * 1.4);
}

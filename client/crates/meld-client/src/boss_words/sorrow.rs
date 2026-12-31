//! The Weeping Colossus's later lines (DG-207): strung on the chain it ties two heroes with, and
//! under the wings it folds round one.

use super::*;

const GOLD: Vec3 = Vec3::new(2.2, 1.55, 0.55);
const IRON: Vec3 = Vec3::new(0.52, 0.64, 0.80);
const STONE: Vec3 = Vec3::new(0.86, 0.72, 0.58);

/// The chain runs from one hero, through the words, to the other.
pub(super) fn chain(c: &Scene, page: &mut Page) {
    let (show, stage, cap) = (c.show, c.stage, c.cap);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.5), show.end(Phase::Missed, 0.0, 0.7));
    let fade = smooth((good.max(bad) - 0.65) / 0.35);
    let grown = smooth((c.t - show.row.hold) / 0.8);
    let seen = c.alpha * (1.0 - fade);
    let near = 1.0 - show.left;
    let chest = |s: Spot| s.at - Vec2::Y * s.tall * 0.15;
    let stood = |x: f32| Spot { at: stage.size * Vec2::new(x, 0.70), tall: stage.size.y * 0.07 };
    let mut ends = [0usize, 1].map(|k| {
        let spot = stage.tied.get(k).copied().unwrap_or(stood([0.38, 0.62][k]));
        (spot, show.ties[k].0, show.ties[k].1)
    });
    if ends[0].0.at.x > ends[1].0.at.x {
        ends.swap(0, 1);
    }
    let yank = (smooth(bad * 4.0) * PI).sin();
    let pitch = 0.66 * cap;
    let link = |page: &mut Page, at: Vec2, turn: f32, k: usize, heat: f32, order: f32| {
        // Link by link: the ones furthest along let go last.
        let drop = ((good - order * 0.45) / 0.5).max(0.0);
        let fell = thrown(drop, Vec2::new(swing(k, 311) * 2.0, -1.2), 9.0) * cap;
        let flat = k.is_multiple_of(2);
        let size = Vec2::new(0.98, if flat { 0.62 } else { 0.24 }) * cap;
        let rgb = IRON.lerp(Vec3::new(1.9, 0.5, 0.35), smooth(bad) * 0.7);
        page.prop(Part::Link, at + fell, size, turn + drop * swing(k, 312) * 5.0, [f32::from(u8::from(flat)), heat, rand(k, 313)], rgb, seen * (1.0 - smooth((drop - 0.6) / 0.4)));
    };
    let wave = |x: f32| ((x * 0.013 / c.s) + c.t * 1.7).sin() * 0.07 * cap * (1.0 - near) + yank * swing((x * 0.1) as usize, 314) * 0.12 * cap;
    let half = c.half() + 0.4 * cap;
    let along = ((2.0 * half / pitch) as usize).min(64);
    for k in 0..=along {
        let u = k as f32 / along as f32;
        if (u - 0.5).abs() * 2.0 > grown {
            continue;
        }
        let x = c.at.x + (u - 0.5) * 2.0 * half;
        let heat = if u < 0.5 { ends[0].2 } else { ends[1].2 };
        link(page, Vec2::new(x, c.at.y + wave(x)), 0.0, k, heat * 0.8, (u - 0.5).abs());
    }
    for (side, (spot, taut, pulled)) in ends.into_iter().enumerate() {
        let from = c.at + Vec2::new(if side == 0 { -half } else { half }, 0.0);
        let to = chest(spot);
        let out = smooth((grown - 0.4) / 0.6);
        let long = (to - from).length();
        let count = ((long / pitch) as usize).clamp(2, 48);
        // Hangs until somebody braces the other end of it.
        let sag = 0.24 * long * (1.0 - taut) * (1.0 - yank);
        let place = |u: f32| from.lerp(to, u) + Vec2::Y * (u * PI).sin() * sag;
        for k in 1..count {
            let u = k as f32 / count as f32;
            if u > out {
                break;
            }
            let turn = (place(u + 0.02) - place(u - 0.02)).to_angle();
            let ran = (1.0 - ((u - (c.t * 0.9).fract()).abs() * 5.0)).max(0.0);
            link(page, place(u), turn, k + side * 100, (taut * (0.35 + 0.65 * ran)).max(pulled), 0.5 + u * 0.5);
        }
        let on = seen * smooth((out - 0.85) / 0.15);
        let beat = 0.5 + 0.5 * (c.t * mix(3.0, 8.0, near)).sin();
        let rgb = Vec3::new(0.35, 0.75, 1.6).lerp(GOLD, taut.max(pulled));
        page.prop(Part::Glow, to, Vec2::splat(2.6 * spot.tall), 0.0, [0.0; 3], rgb, on * (0.25 + 0.3 * beat) * (1.0 - smooth(good)));
        page.prop(Part::Ring, spot.at + Vec2::Y * spot.tall * 0.95, Vec2::new(3.6, 1.5) * spot.tall, 0.0, [0.14, 0.0, 0.0], rgb, on * (0.5 + 0.4 * beat) * (1.0 - smooth(good)));
        ring(page, to, 5.0 * spot.tall, show.end(Phase::Missed, 0.04, 0.5), Vec3::new(2.4, 0.4, 0.3));
    }
    let pose = |i: usize| {
        let flat = c.plain(i);
        let drop = ((good - (c.along(i) - 0.5).abs() * 0.45) / 0.5).max(0.0);
        let fell = thrown(drop, Vec2::new(swing(i, 315) * 1.5, -1.0), 6.0) * cap;
        Pose {
            at: flat.at + Vec2::Y * wave(flat.at.x) * grown + fell,
            turn: drop * swing(i, 316) * 2.2 + 0.05 * swing(i, 317) * grown,
            wide: 1.0 - 0.14 * yank,
            alpha: flat.alpha * (1.0 - fade) * (1.0 - smooth((drop - 0.6) / 0.4)),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.95);
    }
    for i in 0..c.n() {
        let hot = if c.along(i) < 0.5 { ends[0].2 } else { ends[1].2 };
        page.face(c.cell(i), &pose(i), [hot.max(show.kick * 0.5), smooth(bad), rand(i, 318)]);
    }
}

/// Its wings shut round a hero, with whatever that hero is doing to the chain showing through.
pub(super) fn wings(c: &Scene, page: &mut Page) {
    let (show, stage, cap) = (c.show, c.stage, c.cap);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.1), show.end(Phase::Missed, 0.0, 0.9));
    let fade = smooth((good.max(bad) - 0.6) / 0.4);
    let inside = stage.marked.or(stage.was).unwrap_or(Spot { at: stage.size * Vec2::new(0.62, 0.70), tall: stage.size.y * 0.07 });
    let h = inside.tall.clamp(0.045 * stage.size.y, 0.10 * stage.size.y);
    let seen = c.alpha * c.act * (1.0 - fade);
    let shut = back((c.t - show.row.hold) / 0.55).max(0.0);
    let open = (show.held * (0.85 + 0.15 * (c.t * 2.0).sin())).max(smooth(good * 3.0) * 1.5) * (1.0 - smooth(bad * 4.0));
    let light = (0.12 + 0.75 * show.progress + 0.4 * show.kick).max(show.held).max(smooth(good * 4.0)) * (1.0 - smooth(bad));
    let middle = inside.at - Vec2::Y * 0.25 * h;
    page.prop(Part::Glow, middle, Vec2::new(4.6, 5.2) * h * (1.0 + 0.7 * open), 0.0, [0.0; 3], GOLD * 0.8, seen * light * 0.75);
    if light > 0.4 {
        for k in 0..9usize {
            let way = Vec2::from_angle(k as f32 / 9.0 * 2.0 * PI + c.t * 0.15);
            let long = (2.4 + 1.2 * rand(k, 321) + 0.4 * (c.t * 3.0 + k as f32).sin()) * h * (0.6 + open);
            page.prop(Part::Glow, middle + way * long * 0.45, Vec2::new(long * 1.7, 0.75 * h), way.to_angle(), [0.0; 3], GOLD, seen * (light - 0.4) * 0.9);
        }
    }
    let quake = Vec2::new((c.t * 51.0).sin(), (c.t * 43.0).cos()) * 0.06 * h * (show.kick + smooth((0.35 - show.left) / 0.35) * 0.5);
    // Long feathers first, and the short ones along the top of the wing over them.
    for (row, count, long) in [(0usize, 8usize, 2.9f32), (1, 7, 1.75), (2, 7, 0.95)] {
        for k in 0..count {
            for side in [-1.0f32, 1.0] {
                let u = k as f32 / (count - 1) as f32;
                let seed = k + row * 20 + usize::from(side > 0.0) * 50;
                // Folded, the wing arches over the hero's head and down beside them, a slit left between.
                let root = Vec2::new(side * mix(0.24, 1.50, u.powf(0.85)), -1.75 - 0.75 * (u * 0.85 * PI + 0.2).sin());
                let hang = mix(0.10, -0.24, u) + mix(0.10, 0.75, u) * open;
                // Open, they stand out from the hero's shoulders.
                let root = root.lerp(Vec2::new(side * mix(0.45, 1.25, u), mix(-0.75, -1.45, u)), open.min(1.0));
                let lift = Vec2::from_angle(-side * (1.25 * open + 0.9 * (1.0 - shut)));
                let way = Vec2::Y.rotate(Vec2::from_angle(-side * hang)).rotate(lift);
                let size = Vec2::new(long * mix(0.80, 1.0, (u * PI * 0.75).sin()), mix(0.66, 0.86, u)) * h * mix(1.0, 0.88, open.min(1.0));
                let fly = thrown(good * 1.1, Vec2::new(side * (1.5 + 2.5 * rand(seed, 322)), -2.0 - 2.0 * rand(seed, 323)), 4.0) * h * f32::from(u8::from(good > 0.0));
                let turn = way.to_angle() + good * swing(seed, 324) * 3.0;
                let at = middle + quake + root * h + way * size.x * 0.5 + fly;
                let tone = STONE * [0.62, 0.82, 1.05][row] * if k.is_multiple_of(2) { 1.08 } else { 0.90 };
                page.prop(Part::Feather, at, size, turn, [side, light, rand(seed, 326)], tone, seen * smooth((shut - 0.1) / 0.4));
            }
        }
    }
    let foot = inside.at + Vec2::Y * inside.tall;
    let beat = 0.5 + 0.5 * (c.t * mix(3.0, 8.0, 1.0 - show.left)).sin();
    page.prop(Part::Ring, foot, Vec2::new(4.4, 1.8) * h, 0.0, [0.14, 0.0, 0.0], GOLD, seen * (0.35 + 0.4 * beat) * (1.0 - smooth(good)));

    let squeeze = 0.16 * smooth((c.t - show.row.hold) / 0.8) * (1.0 - show.held) + 0.25 * smooth(bad * 3.0);
    let pose = |i: usize| {
        let flat = c.plain(i);
        let from = c.along(i) - 0.5;
        let burst = Vec2::new(from * 5.0, -0.6 - rand(i, 327)) * smooth(good * 1.6) * cap;
        Pose {
            at: Vec2::new(c.at.x + (flat.at.x - c.at.x) * (1.0 - squeeze), flat.at.y + from * from * 1.4 * cap * squeeze * 4.0) + burst + quake * 0.4,
            wide: 1.0 - squeeze * 0.6,
            turn: from * 0.5 * squeeze + good * swing(i, 328),
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.9);
    }
    for i in 0..c.n() {
        // Out from the middle, as far as the hero inside has got.
        let lit = smooth((light * 1.3 - (c.along(i) - 0.5).abs() * 2.0) / 0.3) * f32::from(u8::from(c.act > 0.0));
        page.face(c.cell(i), &pose(i), [lit * c.act, smooth(bad), rand(i, 329)]);
    }
    ring(page, middle, 9.0 * h, good, GOLD);
    ring(page, middle, 6.0 * h, show.end(Phase::Answered, 0.12, 0.6), GOLD);
    ring(page, middle, 5.0 * h, show.end(Phase::Missed, 0.05, 0.5), Vec3::new(0.6, 1.2, 1.9));
}

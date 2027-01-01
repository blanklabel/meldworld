//! Termina switched off, and starting again (EB-2).

use super::*;

const ARC: Vec3 = Vec3::new(0.75, 1.9, 2.5);
const WARM: Vec3 = Vec3::new(2.6, 1.5, 0.5);

/// Current from `a` to `b`, never the same way twice.
fn arc(page: &mut Page, a: Vec2, b: Vec2, wild: f32, beat: usize, (thick, rgb, alpha): (f32, Vec3, f32)) {
    const BENDS: usize = 11;
    let side = (b - a).perp().normalize_or(Vec2::Y);
    let at = |k: usize| {
        let u = k as f32 / BENDS as f32;
        a.lerp(b, u) + side * swing(k + beat * 17, 391) * wild * (u * PI).sin()
    };
    for k in 0..BENDS {
        page.stroke(at(k), at(k + 1), thick * 3.2, true, true, rgb, alpha * 0.35);
        page.stroke(at(k), at(k + 1), thick, true, true, rgb.lerp(Vec3::splat(2.6), 0.6), alpha);
    }
}

/// `ColdStart`: nothing lit but the part the current is in, and one letter with it.
pub(super) fn cold(c: &Scene, page: &mut Page) {
    let (show, stage, cap, s) = (c.show, c.stage, c.cap, c.s);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.2), show.end(Phase::Missed, 0.0, 1.1));
    let fade = smooth((good.max(bad) - 0.65) / 0.35);
    let seen = c.alpha * c.act * (1.0 - fade);
    let boss = stage.boss.unwrap_or(Spot { at: stage.size * Vec2::new(0.5, 0.28), tall: 90.0 * s });
    let belly = boss.at + Vec2::Y * boss.tall * 0.05;
    let beat = (c.t * 18.0) as usize;
    let near = 1.0 - show.left;
    let lit = stage.bare.filter(|_| show.over.is_none());
    if let Some(part) = lit {
        arc(page, belly, part.at, 46.0 * s, beat, (2.4 * s, ARC, seen * 0.9));
        let hum = 0.75 + 0.25 * (c.t * 31.0).sin();
        page.prop(Part::Glow, part.at, Vec2::splat(part.tall * mix(4.6, 3.2, near)), 0.0, [0.0; 3], ARC, seen * hum * 0.75);
        page.prop(Part::Ring, part.at, Vec2::splat(part.tall * mix(5.4, 1.7, near)), 0.0, [0.06, 0.0, 0.0], ARC.lerp(WARM, near), seen * mix(0.5, 1.0, near));
        for k in 0..6usize {
            let u = (c.t * 2.2 + rand(k, 392)).fract();
            let way = Vec2::from_angle(rand(k + beat / 8, 393) * 2.0 * PI);
            page.prop(Part::Spark, part.at + way * part.tall * (0.5 + 1.3 * u), Vec2::splat(7.0 * s), 0.0, [1.0, 0.0, 0.0], ARC, seen * (1.0 - u));
        }
    }
    let turning = show.progress.min(1.0);
    page.prop(Part::Glow, belly, Vec2::splat(boss.tall * mix(1.5, 4.6, smooth(bad))), 0.0, [0.0; 3], WARM, seen * (0.30 * (1.0 - turning) * (0.6 + 0.4 * (c.t * 2.4).sin()) + 0.9 * smooth(bad)));
    for (k, body) in stage.bodies.iter().flatten().enumerate().filter(|_| bad > 0.0) {
        arc(page, belly, body.at, 60.0 * s, beat + k, (3.4 * s, WARM, c.alpha * (1.0 - bad)));
    }
    let at = (c.t * mix(2.2, 5.5, near)) as usize % c.n().max(1);
    let pose = |i: usize| {
        let flat = c.plain(i);
        let drop = thrown((good - 0.35 * rand(i, 394)).max(0.0), Vec2::new(swing(i, 395) * 0.8, 0.0), 7.5) * cap;
        let jolt = if lit.is_some() && i == at { Vec2::new(swing(beat, 396), swing(beat, 397)) * 0.06 * cap } else { Vec2::ZERO };
        let kick = smooth(bad * 2.5) * (1.0 - bad) * (c.t * 60.0 + i as f32 * 2.0).sin() * 0.12 * cap;
        Pose {
            at: flat.at + drop + jolt + Vec2::Y * kick,
            turn: good * swing(i, 398) * 1.6,
            cap: flat.cap * (1.0 + 0.28 * smooth(bad)),
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.9);
    }
    for i in 0..c.n() {
        let on = if lit.is_some() && i == at { 1.0 } else { 0.0 };
        page.face(c.cell(i), &pose(i), [(c.act * on).max(smooth(bad * 3.0)), c.act * (1.0 - smooth(bad * 3.0)) * mix(0.55, 1.0, turning.max(good)), rand(i, 399)]);
    }
    ring(page, belly, 1250.0 * s, bad, WARM);
    ring(page, belly, 420.0 * s, good, ARC * 0.4);
}

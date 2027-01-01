//! The Choirmother's later lines (DG-211): one sung by a hero for her, and one breath with every
//! voice in it.

use super::*;

const GILT: Vec3 = Vec3::new(1.9, 1.35, 0.52);
const ROSE: Vec3 = Vec3::new(1.5, 0.62, 1.15);
const WHITE: Vec3 = Vec3::new(1.35, 1.35, 1.9);

fn mouth(s: Spot) -> Vec2 {
    s.at - Vec2::Y * s.tall * 0.42
}

/// `Duet`: a stave from the hero's mouth to hers, and their notes going up it.
pub(super) fn duet(c: &Scene, page: &mut Page) {
    let (show, stage, cap, s) = (c.show, c.stage, c.cap, c.s);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.0), show.end(Phase::Missed, 0.0, 1.0));
    let fade = smooth((good.max(bad) - 0.65) / 0.35);
    let seen = c.alpha * c.act * (1.0 - fade);
    let hero = stage.marked.unwrap_or(Spot { at: stage.size * Vec2::new(0.62, 0.68), tall: 60.0 * s });
    let boss = stage.boss.unwrap_or(Spot { at: stage.size * Vec2::new(0.5, 0.28), tall: 90.0 * s });
    let (from, to) = (mouth(hero), mouth(boss));
    // Round the side of the line with more room, so the words are never under it.
    let side = if hero.at.x < c.at.x { -1.0 } else { 1.0 };
    let bow = Vec2::new(c.at.x + side * (c.half() + 2.3 * cap), c.at.y);
    let along = |u: f32| from * (1.0 - u) * (1.0 - u) + bow * 2.0 * u * (1.0 - u) + to * u * u;
    let across = |u: f32| (along((u + 0.02).min(1.0)) - along((u - 0.02).max(0.0))).perp().normalize_or(Vec2::X);
    let grown = smooth((c.t - show.row.hold) / 0.8);
    let snap = smooth(good * 2.0);
    for line in 0..5 {
        let off = (line as f32 - 2.0) * 0.20 * cap;
        for seg in 0..16 {
            let (a, b) = (seg as f32 / 16.0, (seg + 1) as f32 / 16.0);
            if a > grown {
                break;
            }
            let at = |u: f32| {
                let open = (u * PI).sin();
                let wave = (u * 9.0 - c.t * 3.0 + line as f32 * 0.4).sin() * 0.07 * cap;
                along(u) + across(u) * ((off * mix(0.35, 1.0, open)) + wave) + Vec2::new(swing(line + seg * 5, 371), 1.0 + rand(line + seg * 5, 372)) * snap * snap * 2.4 * cap * open
            };
            page.stroke(at(a), at(b), 2.6 * s, false, false, ROSE.lerp(GILT, a), seen * (1.0 - snap * 0.8) * 0.75);
        }
    }
    for k in 0..9usize {
        let u = (c.t * 0.32 + k as f32 / 9.0).fract();
        if u > grown || good > 0.0 {
            continue;
        }
        let at = along(u) + across(u) * swing(k, 373) * 0.35 * cap;
        page.prop(Part::Note, at, Vec2::splat(mix(0.62, 0.95, u) * cap), swing(k, 374) * 0.3, [0.0; 3], ROSE.lerp(GILT, u) * 1.25, seen * (u * PI).sin().powf(0.5));
    }
    page.prop(Part::Glow, from, Vec2::splat(hero.tall * 2.2), 0.0, [0.0; 3], ROSE, seen * (0.35 + 0.25 * (c.t * 6.0).sin().abs()) * (1.0 - snap));
    page.prop(Part::Glow, to, Vec2::splat(boss.tall * 1.6), 0.0, [0.0; 3], GILT, seen * (0.30 + 0.45 * smooth(bad)));
    let pose = |i: usize| {
        let flat = c.plain(i);
        let own = if i.is_multiple_of(2) { 1.0 } else { -1.0 };
        let sway = (c.t * 2.6 + i as f32 * 0.35).sin();
        Pose {
            at: flat.at + Vec2::Y * c.act * own * sway * 0.16 * cap + Vec2::Y * thrown(good, Vec2::new(0.0, -0.6), 3.0).y * cap * rand(i, 375),
            turn: c.act * sway * 0.10 * side + good * swing(i, 376) * 1.4,
            cap: flat.cap * (1.0 + 0.30 * smooth(bad)),
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.85);
    }
    for i in 0..c.n() {
        let lit = if i.is_multiple_of(2) { 0.55 + 0.45 * (c.t * 5.2 + i as f32 * 0.35).sin() } else { 0.0 };
        page.face(c.cell(i), &pose(i), [(c.act * lit).max(smooth(bad * 2.0)), smooth(good * 3.0), rand(i, 377)]);
    }
    ring(page, to, 900.0 * s, bad, GILT);
    ring(page, from, 460.0 * s, show.end(Phase::Answered, 0.0, 0.5), WHITE);
}

/// `Verse`: all the air in the room goes into her, with a thread from everybody still singing.
pub(super) fn verse(c: &Scene, page: &mut Page) {
    let (show, stage, cap, s) = (c.show, c.stage, c.cap, c.s);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.0), show.end(Phase::Missed, 0.0, 1.1));
    let fade = smooth((good.max(bad) - 0.65) / 0.35);
    let seen = c.alpha * c.act * (1.0 - fade);
    let boss = stage.boss.unwrap_or(Spot { at: stage.size * Vec2::new(0.5, 0.28), tall: 90.0 * s });
    let throat = mouth(boss);
    let (near, over) = (1.0 - show.left, show.over.is_some());
    let loud = if over { 0.0 } else { 1.0 - show.progress };
    if !over {
        for k in 0..4usize {
            let u = 1.0 - (c.t * mix(0.35, 0.75, near) + k as f32 / 4.0).fract();
            page.prop(Part::Ring, throat, Vec2::splat(mix(90.0, 1150.0, u) * s), 0.0, [0.05, 0.0, 0.0], WHITE.lerp(GILT, u), seen * (1.0 - u) * u * 2.2 * mix(0.35, 1.0, loud));
        }
    }
    for (k, spot) in stage.loud.iter().enumerate() {
        let from = mouth(*spot);
        page.prop(Part::Glow, from, Vec2::splat(spot.tall * 2.0), 0.0, [0.0; 3], GILT, seen * (0.40 + 0.25 * (c.t * 5.0 + k as f32).sin()));
        for note in 0..4usize {
            let u = (c.t * mix(0.5, 1.1, near) + note as f32 / 4.0 + k as f32 * 0.13).fract();
            let lift = (u * PI).sin() * 60.0 * s;
            page.prop(Part::Note, from.lerp(throat, u) - Vec2::Y * lift, Vec2::splat(mix(0.75, 0.40, u) * cap), swing(note, 381) * 0.3, [0.0; 3], GILT * 1.2, seen * (u * PI).sin());
        }
        page.stroke(from, throat, 3.0 * s, true, false, GILT, seen * 0.45);
    }
    page.prop(Part::Glow, throat, Vec2::splat(mix(120.0, 420.0, near) * s * mix(0.4, 1.0, loud)), 0.0, [0.0; 3], WHITE, seen * mix(0.25, 0.8, near) * if over { 1.0 - fade } else { 1.0 });
    let swell = near * loud;
    let pose = |i: usize| {
        let flat = c.plain(i);
        let x = c.along(i) - 0.5;
        let toward = (throat - flat.at) * 0.10 * swell;
        let blast = smooth(bad) * Vec2::new(x * 7.0, 1.2 + 1.4 * rand(i, 382)) * cap;
        let hang = (c.t * 1.6 + i as f32 * 0.5).sin() * 0.05 * cap * c.act;
        Pose {
            at: flat.at + toward + blast + Vec2::Y * (hang + smooth(good) * 0.5 * cap),
            cap: flat.cap * (1.0 + 0.34 * swell * (1.0 - x * x * 2.0) + 0.9 * smooth(bad) - 0.35 * smooth(good)),
            wide: 1.0 - 0.10 * swell,
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.85);
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i), [(c.act * (0.15 + 0.85 * swell)).max(smooth(bad * 3.0)), smooth(good * 2.0), rand(i, 383)]);
    }
    for at in [0.0, 0.12, 0.24] {
        ring(page, throat, (1500.0 - 900.0 * at) * s, show.end(Phase::Missed, at, 0.8), WHITE);
    }
    ring(page, c.at, 520.0 * s, good, ROSE * 0.7);
}

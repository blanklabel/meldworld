//! The Gloamhound's later lines (DG-209): one with eyes opening between its letters, and one whose
//! letters go out until only a name is left.

use super::*;

const RED: Vec3 = Vec3::new(2.6, 0.34, 0.16);
const VIOLET: Vec3 = Vec3::new(1.05, 0.72, 2.3);
const GOLD: Vec3 = Vec3::new(2.4, 1.55, 0.50);

/// How far open an eye that blinks is, `t` seconds on.
pub(crate) fn lid(t: f32) -> f32 {
    let u = (t / 1.9).fract() * 1.9;
    let shut = |from: f32| smooth(1.0 - (u - from).abs() / 0.11);
    1.0 - shut(1.25).max(shut(1.55))
}

/// Where a hound's eyes are, over the whole of it.
fn eyes_of(s: Spot) -> Vec2 {
    s.at - Vec2::Y * s.tall * 0.44
}

fn pair(page: &mut Page, at: Vec2, size: f32, open: f32, rgb: Vec3, alpha: f32) {
    for side in [-1.0f32, 1.0] {
        let eye = at + Vec2::X * side * size * 0.62;
        page.prop(Part::Glow, eye, Vec2::splat(size * 1.9), 0.0, [0.0; 3], rgb, alpha * open * 0.45);
        page.prop(Part::Eye, eye, Vec2::new(size, size * 0.62), 0.0, [open, side, 0.0], rgb, alpha);
    }
}

/// `Among`: a pair of eyes in the line for each hound on the field, and only one of them red.
pub(super) fn eyes(c: &Scene, page: &mut Page) {
    let (show, stage, cap) = (c.show, c.stage, c.cap);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.0), show.end(Phase::Missed, 0.0, 0.8));
    let fade = smooth((good.max(bad) - 0.62) / 0.38);
    let real = show.input.bare.as_ref().and_then(|b| show.input.bodies.iter().position(|x| x == b));
    let sunk = |i: usize| smooth((c.t - show.row.hold - 0.5 * rand(i, 331)) / 0.5) * (1.0 - smooth(good * 3.0));
    let pose = |i: usize| {
        let flat = c.plain(i);
        let drop = (bad - 0.35 * rand(i, 332)).max(0.0);
        Pose {
            at: flat.at + Vec2::Y * ((c.t * 1.1 + i as f32 * 0.7).sin() * 0.035 * c.act + drop * drop * 1.6) * cap,
            cap: flat.cap * (1.0 + 0.08 * (good * PI).sin()),
            alpha: flat.alpha * (1.0 - fade),
            ..flat
        }
    };
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.85);
    }
    for i in 0..c.n() {
        page.face(c.cell(i), &pose(i), [sunk(i) * 0.92, smooth(bad), rand(i, 333)]);
    }
    let shut = (1.0 - smooth(bad * 5.0)) * smooth((c.t - show.row.hold - 0.5) / 0.35);
    let pairs = show.input.bodies.len().clamp(3, 6) + 1;
    for k in 0..pairs {
        let red = real == Some(k);
        let u = (k as f32 + 0.5) / pairs as f32 - 0.5;
        let at = c.at + Vec2::new(u * 2.0 * c.half() * 0.94, (-0.62 + 0.10 * (c.t * 0.9 + k as f32 * 2.1).sin()) * cap);
        let open = if red { lid(show.age).max(show.kick) } else { 0.82 * (1.0 - smooth(good * 5.0)) };
        let size = 0.62 * cap * if red { 1.12 + 0.9 * show.kick + 1.3 * smooth(good * 2.0) } else { 1.0 };
        pair(page, at, size, open * shut, if red { RED } else { VIOLET }, c.alpha * (1.0 - fade));
    }
    let places = stage.bodies.iter().copied().chain([stage.boss]);
    for (k, spot) in places.enumerate() {
        let Some(spot) = spot else { continue };
        let red = real == Some(k);
        let open = if red { lid(show.age) } else { 0.8 };
        let wide = spot.tall * if red { 1.5 + show.kick } else { 0.95 };
        page.prop(Part::Glow, eyes_of(spot), Vec2::new(wide, wide * 0.6), 0.0, [0.0; 3], if red { RED } else { VIOLET }, c.alpha * open * shut * (1.0 - fade) * if red { 0.75 } else { 0.40 });
    }
    ring(page, c.at, 700.0 * c.s, good, RED * 0.6);
    ring(page, c.at, 520.0 * c.s, show.end(Phase::Missed, 0.05, 0.6), VIOLET * 0.7);
}

/// `Prey`: the line goes dark a letter at a time, up to the name, and what is hunting comes closer.
pub(super) fn prey(c: &Scene, page: &mut Page) {
    let (show, stage, cap) = (c.show, c.stage, c.cap);
    let (good, bad) = (show.end(Phase::Answered, 0.0, 1.1), show.end(Phase::Missed, 0.0, 0.9));
    let fade = smooth((good.max(bad) - 0.62) / 0.38);
    let over = show.over.is_some();
    let near = if over { 0.0 } else { (1.0 - show.left) * (1.0 - show.held) };
    let name = c.n().saturating_sub(show.you.chars().filter(|x| *x != ' ').count());
    let named = |i: usize| i >= name;
    let out = |i: usize| {
        let order = i as f32 / name.max(1) as f32 * 0.72;
        let gone = if named(i) { 0.0 } else { smooth((near * 1.05 - order) / 0.12) };
        (gone * c.act * (1.0 - show.held) * (1.0 - smooth(good * 4.0))).max(smooth(bad * 3.0))
    };
    let shiver = |i: usize| Vec2::new((c.t * 41.0 + i as f32).sin(), (c.t * 37.0 + i as f32 * 2.0).cos()) * 0.035 * cap * smooth((near - 0.6) / 0.4);
    let pose = |i: usize| {
        let flat = c.plain(i);
        Pose {
            at: flat.at + if named(i) { shiver(i) } else { Vec2::ZERO },
            cap: flat.cap * if named(i) { 1.0 + 0.10 * near } else { 1.0 },
            alpha: flat.alpha * (1.0 - fade) * (1.0 - 0.45 * out(i)),
            ..flat
        }
    };
    let hero = stage.marked.or(stage.was).unwrap_or(Spot { at: stage.size * Vec2::new(0.62, 0.70), tall: stage.size.y * 0.07 });
    let h = hero.tall.clamp(0.045 * stage.size.y, 0.10 * stage.size.y);
    let seen = c.alpha * c.act * (1.0 - fade);
    let lit = seen * (1.0 - smooth(bad * 3.0));
    page.prop(Part::Glow, hero.at - Vec2::Y * 0.55 * h, Vec2::new(4.6, 5.4) * h * mix(1.0, 0.72, near), 0.0, [0.0; 3], GOLD, lit * mix(0.34, 0.24, near));
    for k in 0..7usize {
        let way = Vec2::from_angle(-FRAC_PI_2 + (k as f32 / 6.0 - 0.5) * 2.1 + 0.05 * (c.t * 0.6 + k as f32).sin());
        let long = (3.0 + 1.1 * rand(k, 341)) * h * mix(1.0, 0.7, near);
        page.prop(Part::Glow, hero.at - Vec2::Y * 0.5 * h + way * long * 0.5, Vec2::new(long * 1.4, 0.55 * h), way.to_angle(), [0.0; 3], GOLD, lit * 0.16);
    }
    let foot = hero.at + Vec2::Y * h * 0.95;
    page.prop(Part::Ring, foot, Vec2::new(3.8, 1.5) * h, 0.0, [0.14, 0.0, 0.0], GOLD, lit * (0.45 + 0.35 * (c.t * mix(3.0, 9.0, near)).sin().abs()));

    let den = stage.boss.map_or(Vec2::new(stage.size.x * 0.45, stage.size.y * 0.28), eyes_of);
    let throat = hero.at - Vec2::Y * h * 0.35;
    let away = (den - throat).normalize_or(Vec2::NEG_Y);
    let mouth = throat + away * h * mix(1.7, 0.75, show.held);
    let came = if over { 1.0 } else { near.powf(1.6).max(show.held) };
    let back_off = smooth(good * 1.6).max(smooth(bad * 1.2));
    let bob = Vec2::new((c.t * 2.3).sin() * 0.25, (c.t * 6.0).sin().abs() * -0.16) * h * (1.0 - show.held);
    let hung = Vec2::new((c.t * 34.0).sin(), (c.t * 29.0).cos()) * 0.07 * h * show.held;
    let at = den.lerp(mouth, came * (1.0 - back_off)) + bob + hung;
    let size = h * mix(0.42, 0.95, came * (1.0 - back_off));
    pair(page, at, size, mix(1.0, 1.25, show.held), GOLD.lerp(RED, 0.35 + 0.5 * near), seen);
    if show.held > 0.02 {
        for k in 0..6usize {
            let side = if k.is_multiple_of(2) { 1.0 } else { -1.0 };
            let x = (k as f32 - 2.5) * 0.30 * h;
            let tip = throat + away * h * 0.35 + away.perp() * x + hung;
            page.prop(Part::Thorn, tip, Vec2::new(0.62, 0.24) * h, (-away * side).to_angle(), [0.0, 1.0, 0.0], Vec3::new(1.7, 1.6, 1.35), seen * show.held);
        }
        page.prop(Part::Glow, throat, Vec2::splat(3.0 * h), 0.0, [0.0; 3], Vec3::new(0.5, 1.0, 2.0), seen * show.held * 0.35);
    }
    for i in 0..c.n() {
        page.halo(c.cell(i), &pose(i), 0.85);
    }
    for i in 0..c.n() {
        let gold = if named(i) { c.act * (0.65 + 0.35 * near) } else { 0.0 };
        page.face(c.cell(i), &pose(i), [gold.max(smooth(good * 4.0)), out(i), rand(i, 342)]);
    }
    let bitten = stage.was.unwrap_or(hero);
    if !show.input.holding && !over {
        ring(page, bitten.at, 6.5 * h, 1.0 - show.kick, RED);
    }
    ring(page, throat, 7.0 * h, show.end(Phase::Missed, 0.0, 0.55), RED);
    ring(page, c.at, 760.0 * c.s, good, GOLD);
}

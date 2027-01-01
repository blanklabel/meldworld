//! It runs between the solid pass and the see-through one, so words, gems, orders and HP digits
//! stay sharp. Rings are solid, so they opt out by alpha.

use bevy::core_pipeline::core_3d::{main_opaque_pass_3d, main_transparent_pass_3d};
use bevy::core_pipeline::fullscreen_material::FullscreenMaterial;
use bevy::core_pipeline::Core3dSystems;
use bevy::ecs::schedule::ScheduleConfigs;
use bevy::ecs::system::BoxedSystem;
use bevy::prelude::*;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_resource::ShaderType;
use bevy::render::RenderApp;
use bevy::shader::ShaderRef;

use crate::boss_words::{BossWords, Kind, Moment, Phase};

/// Layout is `boss_scene.wesl`'s `Scene`, which names each number.
#[derive(Component, ExtractComponent, ShaderType, Clone, Copy, Default, PartialEq, Debug)]
#[extract_app(RenderApp)]
pub(crate) struct BossScene {
    what: Vec4,
    grade: Vec4,
    lens: Vec4,
    spot: Vec4,
    play: Vec4,
    flare: Vec4,
    more: Vec4,
}

/// So that a hero's ability is always drawn over the move and never under it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct BossPass;

impl FullscreenMaterial for BossScene {
    fn fragment_shader() -> ShaderRef {
        "shaders/boss_scene.wesl".into()
    }
    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system.in_set(Core3dSystems::MainPass).in_set(BossPass).after(main_opaque_pass_3d).before(main_transparent_pass_3d)
    }
}

/// Seconds for an answer to give the picture back, and for a miss to swell and let go.
const ANSWERED: f32 = 0.95;
const MISSED: f32 = 2.2;
/// No body may be lost: the least light the middle of the picture ever keeps.
const LEAST_LIGHT: f32 = 0.40;
/// Share of the picture's height. Past this a body cannot be told from its neighbour.
const MOST_BLUR: f32 = 0.026;

struct Look {
    tint: Vec3,
    saturation: f32,
    blur: f32,
    pull: f32,
    dark: f32,
    light: f32,
    spot: Vec2,
    radius: f32,
    spared: f32,
    /// Waterline or how far the teeth reach.
    level: f32,
    flare: Vec3,
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Up in a tenth of a second and slowly down.
fn swell(m: &Moment) -> f32 {
    match m.over {
        Some(o) if m.phase == Phase::Missed => smooth(o / 0.12) * (1.0 - smooth((o - 0.35) / 1.4)),
        _ => 0.0,
    }
}

fn of(m: &Moment) -> Look {
    let uv = |at: Vec2| (at / m.size).clamp(Vec2::ZERO, Vec2::ONE);
    let boss = uv(m.boss.unwrap_or(m.size * Vec2::new(0.45, 0.28)));
    let hero = uv(m.marked.unwrap_or(m.size * Vec2::new(0.6, 0.68)));
    let middle = Vec2::new(0.5, 0.52);
    // Nothing on the wire says when the shades will win.
    let near = if m.kind == Kind::Shade { smooth(m.age / 14.0) } else { 1.0 - m.left };
    let (won, lost) = (m.progress, swell(m));
    let plain = Look {
        tint: Vec3::ONE,
        saturation: 1.0,
        blur: 0.0,
        pull: 0.0,
        dark: 0.0,
        light: 1.0,
        spot: middle,
        radius: 0.45,
        spared: 0.0,
        level: 0.0,
        flare: Vec3::ZERO,
    };
    match m.kind {
        // He is the thing to look at, so nothing goes out of focus.
        Kind::Thorn if m.again > 0 => Look {
            tint: [Vec3::new(0.90, 0.98, 0.80), Vec3::new(0.80, 0.94, 1.10), Vec3::new(1.12, 0.90, 0.84)][m.again.min(3) - 1],
            saturation: [0.75, 0.55, 0.60][m.again.min(3) - 1],
            blur: 0.004 * lost,
            dark: 0.94,
            light: mix(0.92, 0.80, near),
            spot: boss.lerp(hero, 0.5),
            radius: mix(0.52, 0.40, near),
            spared: 1.0,
            flare: Vec3::new(0.42, 0.03, 0.01) * lost,
            ..plain
        },
        Kind::Thorn => Look {
            tint: Vec3::new(0.84, 0.98, 0.72),
            saturation: 0.42,
            blur: mix(0.009, 0.020, near) + 0.004 * lost,
            dark: 0.94,
            light: mix(0.78, 0.58, near),
            spot: hero,
            radius: mix(0.40, 0.24, near),
            spared: 1.0,
            flare: Vec3::new(0.42, 0.03, 0.01) * lost,
            ..plain
        },
        Kind::Song => Look {
            tint: Vec3::new(1.10, 0.94, 1.06),
            saturation: 0.85,
            blur: mix(0.003, 0.007, near) * (1.0 - 0.7 * won),
            dark: 0.75 * (1.0 - 0.6 * won),
            radius: 0.42,
            flare: Vec3::new(0.40, 0.28, 0.10) * lost,
            ..plain
        },
        Kind::Duet => Look {
            tint: Vec3::new(1.12, 0.96, 0.92),
            saturation: 0.80,
            blur: mix(0.003, 0.006, near) * (1.0 - 0.7 * won),
            dark: 0.82 * (1.0 - 0.6 * won),
            spot: hero,
            radius: 0.36,
            flare: Vec3::new(0.40, 0.28, 0.10) * lost,
            ..plain
        },
        Kind::Verse => Look {
            tint: Vec3::new(0.94, 0.96, 1.12),
            saturation: mix(0.60, 0.30, near),
            blur: mix(0.002, 0.009, near) * (1.0 - won),
            dark: mix(0.60, 0.92, near) * (1.0 - 0.6 * won),
            radius: mix(0.50, 0.34, near),
            flare: Vec3::new(0.46, 0.44, 0.52) * lost,
            ..plain
        },
        Kind::Passed => Look {
            tint: Vec3::new(1.12, 0.86, 0.70),
            saturation: 0.85,
            dark: mix(0.62, 0.86, near) * (1.0 - 0.6 * won),
            spot: hero,
            radius: mix(0.42, 0.26, near),
            flare: Vec3::new(0.60, 0.24, 0.06) * lost,
            ..plain
        },
        Kind::Under => Look {
            tint: Vec3::new(1.14, 0.84, 0.66),
            saturation: 0.80,
            dark: mix(0.66, 0.50, m.held * near) * (1.0 - 0.5 * won),
            spot: hero,
            radius: mix(0.40, 0.24, m.held),
            flare: Vec3::new(0.70, 0.26, 0.05) * lost,
            ..plain
        },
        Kind::Both => Look {
            tint: Vec3::new(1.02, 0.90, 1.06),
            saturation: 0.95,
            dark: mix(0.55, 0.78, near) * (1.0 - 0.6 * won),
            radius: 0.46,
            flare: Vec3::new(0.20, 0.40, 0.62) * lost,
            ..plain
        },
        Kind::Fire => Look {
            tint: Vec3::new(1.22, 0.78, 0.50),
            saturation: 0.95,
            dark: mix(0.70, 0.95, won),
            radius: 0.46,
            flare: Vec3::new(0.46, 0.14, 0.02) * lost,
            ..plain
        },
        Kind::Hush => Look {
            saturation: 0.0,
            blur: 0.0015 + 0.004 * lost,
            dark: mix(0.55, 0.85, near),
            light: mix(0.92, 0.78, near),
            radius: 0.42,
            flare: Vec3::splat(0.22) * lost,
            ..plain
        },
        Kind::Grave => Look {
            tint: Vec3::new(0.62, 0.78, 1.04),
            saturation: 0.35,
            dark: 0.80,
            light: mix(0.80, 0.62, near),
            radius: 0.46,
            flare: Vec3::new(0.03, 0.26, 0.18) * lost,
            ..plain
        },
        Kind::Water => {
            let risen = near * (1.0 - 0.72 * won) - 0.04 * m.kick;
            Look {
                tint: Vec3::new(0.90, 0.98, 1.04),
                saturation: 0.80,
                blur: 0.0035,
                dark: 0.55,
                radius: 0.50,
                level: mix(mix(0.99, 0.40, risen), -0.15, lost),
                flare: Vec3::new(0.02, 0.10, 0.12) * lost,
                ..plain
            }
        }
        Kind::Shade => Look {
            tint: Vec3::new(0.78, 0.74, 1.10),
            saturation: 0.45,
            dark: 0.94,
            light: mix(mix(0.72, 0.50, near), 0.85, won),
            spot: Vec2::new(0.5, 0.60),
            radius: mix(mix(0.40, 0.30, near), 0.48, won) - 0.10 * lost,
            spared: 0.35,
            flare: Vec3::new(0.10, 0.03, 0.20) * lost,
            ..plain
        },
        Kind::Eyes => Look {
            tint: Vec3::new(0.76, 0.70, 1.08),
            saturation: 0.34,
            dark: 0.96,
            light: mix(0.70, 0.54, near),
            spot: boss.lerp(middle, 0.45),
            radius: mix(0.44, 0.36, near) + 0.10 * won,
            spared: 0.3,
            flare: Vec3::new(0.10, 0.04, 0.22) * lost,
            ..plain
        },
        Kind::Prey => Look {
            tint: Vec3::new(1.06, 0.90, 0.74),
            saturation: mix(0.26, 0.70, m.held),
            dark: mix(0.93, 0.60, m.held),
            light: mix(mix(0.66, 0.50, near), 0.84, m.held),
            spot: hero,
            radius: mix(0.17, 0.12, near) + 0.22 * m.held,
            spared: 1.0,
            flare: Vec3::new(0.34, 0.05, 0.02) * lost,
            ..plain
        },
        Kind::Reach => Look {
            tint: Vec3::new(1.06, 0.86, 0.70),
            saturation: mix(0.35, 0.62, m.held),
            dark: mix(0.84, 0.70, m.held),
            light: 0.86,
            spot: Vec2::new(0.5, 0.5),
            radius: mix(0.48, 0.40, m.held),
            flare: Vec3::new(0.40, 0.10, 0.03) * lost,
            ..plain
        },
        Kind::Plate => Look {
            tint: Vec3::new(1.04, 0.88, 0.72),
            saturation: mix(0.25, 0.65, won),
            dark: 0.72,
            light: 0.86,
            radius: 0.44,
            flare: Vec3::new(0.42, 0.10, 0.03) * lost,
            ..plain
        },
        Kind::Jaw => Look {
            tint: Vec3::new(1.10, 0.76, 0.72),
            saturation: 0.62,
            dark: 0.80,
            light: 0.86,
            spot: Vec2::new(0.5, 0.5),
            radius: 0.44,
            level: mix(0.10, 0.23, (near * (1.0 - m.braced * (0.45 + 0.4 * won))).clamp(0.0, 1.0)) - 0.025 * m.kick + 0.18 * lost,
            flare: Vec3::new(0.28, 0.015, 0.008) * lost,
            ..plain
        },
        Kind::Fold => Look {
            tint: Vec3::new(0.80, 0.92, 1.08),
            saturation: 0.42,
            blur: 0.002 + 0.006 * lost,
            dark: 0.90,
            light: mix(0.74, 0.66, near),
            spot: boss.lerp(middle, 0.45),
            radius: 0.44,
            flare: Vec3::new(0.05, 0.10, 0.16) * lost,
            ..plain
        },
        Kind::Chain => Look {
            tint: Vec3::new(0.74, 0.88, 1.16),
            saturation: 0.42,
            blur: 0.004 * lost,
            dark: 0.92,
            light: mix(0.76, 0.66, near),
            spot: boss.lerp(middle, 0.7),
            radius: 0.50,
            flare: Vec3::new(0.03, 0.05, 0.10) * lost,
            ..plain
        },
        Kind::Wings => Look {
            tint: Vec3::new(1.12, 0.96, 0.78),
            saturation: 0.60,
            blur: 0.004 * lost,
            dark: 0.94 * (1.0 - 0.5 * m.held.max(won)),
            light: mix(0.80, 0.66, near) + 0.16 * m.held,
            spot: hero,
            radius: mix(0.44, 0.34, near) + 0.16 * m.held,
            spared: 1.0,
            flare: Vec3::new(0.20, 0.12, 0.03) * won,
            ..plain
        },
        Kind::Haunt => Look {
            tint: Vec3::new(0.66, 1.02, 0.86),
            saturation: 0.40,
            blur: 0.003 * lost,
            dark: 0.88,
            light: mix(0.80, 0.66, near),
            spot: boss.lerp(middle, 0.55),
            radius: 0.46,
            flare: Vec3::new(0.02, 0.24, 0.13) * lost,
            ..plain
        },
        Kind::Kneel => Look {
            tint: Vec3::new(1.14, 0.94, 0.66),
            saturation: 0.62,
            dark: 0.90,
            light: mix(0.82, 0.68, near),
            spot: boss.lerp(middle, 0.35),
            radius: mix(0.46, 0.38, near),
            spared: 0.8,
            flare: Vec3::new(0.24, 0.15, 0.03) * lost,
            ..plain
        },
        Kind::Bowl => Look {
            tint: Vec3::new(1.12, 0.76, 0.74),
            saturation: 0.58,
            dark: 0.90,
            light: mix(0.80, 0.66, near),
            spot: boss.lerp(middle, 0.5),
            radius: mix(0.48, 0.40, near),
            spared: 0.8,
            flare: Vec3::new(0.24, 0.02, 0.03) * lost,
            ..plain
        },
        Kind::Pole => Look {
            tint: Vec3::new(0.90, 0.92, 1.12),
            saturation: 0.66,
            blur: 0.004 * lost,
            dark: 0.88,
            light: mix(0.82, 0.70, near),
            spot: hero.lerp(middle, 0.4),
            radius: mix(0.52, 0.44, near),
            spared: 0.9,
            flare: Vec3::new(0.20, 0.12, 0.26) * lost,
            ..plain
        },
        Kind::Drowned => Look {
            tint: Vec3::new(0.76, 0.98, 1.00),
            saturation: mix(0.66, 0.50, near),
            blur: 0.0025,
            dark: 0.86,
            light: mix(0.80, 0.66, near),
            spot: hero.lerp(middle, 0.5),
            radius: mix(0.52, 0.46, near),
            spared: 0.85,
            level: mix(0.99, 0.10, lost),
            flare: Vec3::new(0.02, 0.12, 0.13) * lost,
            ..plain
        },
        Kind::Sunk => Look {
            tint: Vec3::new(0.50, 0.86, 1.06),
            saturation: mix(0.74, 0.42, near),
            blur: mix(0.0015, 0.0040, near),
            dark: mix(0.70, 0.96, near),
            light: mix(0.90, 0.68, near),
            radius: mix(0.56, 0.42, near),
            spared: 0.9,
            flare: Vec3::new(0.01, 0.07, 0.11) * lost,
            ..plain
        },
        Kind::Spike => Look {
            tint: Vec3::new(1.14, 0.84, 0.70),
            saturation: 0.58,
            dark: 0.90,
            light: mix(0.80, 0.68, near),
            spot: boss.lerp(hero, 0.5),
            radius: mix(0.50, 0.42, near),
            spared: 0.85,
            flare: Vec3::new(0.26, 0.10, 0.02) * lost,
            ..plain
        },
        Kind::Burrow => Look {
            tint: Vec3::new(1.06, 0.92, 0.72),
            saturation: 0.50,
            dark: 0.92,
            light: mix(0.80, 0.68, near * m.held),
            spot: middle.lerp(hero, 0.6 * m.held),
            radius: mix(0.48, 0.38, near * m.held),
            spared: 0.6,
            flare: Vec3::new(0.18, 0.09, 0.02) * lost,
            ..plain
        },
        Kind::Scale => Look {
            tint: Vec3::new(1.08, 0.88, 0.70),
            saturation: 0.55,
            dark: 0.78,
            light: 0.86,
            radius: 0.46,
            flare: Vec3::new(0.34, 0.14, 0.03) * lost,
            ..plain
        },
        // Held, everything it was dragging in stands sharp and still in the heat of it.
        Kind::Breath => Look {
            tint: Vec3::new(1.06, 0.90, 0.78).lerp(Vec3::new(1.24, 0.74, 0.50), m.held),
            saturation: mix(mix(0.60, 0.22, near), 0.95, m.held),
            blur: mix(0.004, 0.010, near) * (1.0 - 0.45 * won) * (1.0 - m.held),
            pull: mix(0.05, 0.16, near) * (1.0 - 0.45 * won) * (1.0 - m.held),
            dark: 0.86,
            light: mix(0.86, 0.72, near),
            spot: boss,
            radius: 0.44,
            // Which of its rings the fire is at has to be plain to see.
            spared: 1.0,
            flare: Vec3::new(0.40, 0.14, 0.03) * lost,
            ..plain
        },
        Kind::Signal => Look {
            tint: Vec3::new(0.96, 0.90, 0.86),
            saturation: 0.45,
            dark: 0.88,
            light: mix(0.80, 0.66, near),
            spot: hero.lerp(middle, 0.35),
            radius: mix(0.44, 0.36, near),
            spared: 0.6,
            flare: Vec3::new(0.26, 0.21, 0.13) * lost,
            ..plain
        },
        Kind::Cold => Look {
            tint: Vec3::new(0.80, 0.94, 1.16),
            saturation: mix(0.35, 1.0, lost),
            dark: 0.80,
            light: 0.84,
            spot: boss.lerp(middle, 0.3),
            radius: 0.50,
            spared: 0.7,
            flare: Vec3::new(0.42, 0.26, 0.10) * lost,
            ..plain
        },
        Kind::Dishes => Look {
            tint: Vec3::new(1.16, 0.90, 0.70).lerp(Vec3::new(0.84, 0.92, 1.08), smooth((near - 0.35) / 0.6)),
            saturation: mix(0.95, 0.55, near),
            dark: 0.84,
            light: mix(0.92, 0.78, near),
            spot: Vec2::new(0.5, 0.60),
            radius: 0.48,
            flare: Vec3::new(0.28, 0.05, 0.03) * lost,
            ..plain
        },
        Kind::Mimic => Look {
            tint: Vec3::new(0.88, 0.94, 1.12).lerp(Vec3::new(1.14, 0.98, 0.78), m.held),
            saturation: mix(0.40, 0.80, m.held),
            dark: 0.84,
            light: 0.88,
            spot: boss.lerp(middle, 0.45),
            radius: 0.50,
            flare: Vec3::new(0.28, 0.05, 0.05) * lost,
            ..plain
        },
        Kind::Bill => Look {
            tint: Vec3::new(1.10, 0.94, 0.80),
            saturation: 0.45,
            dark: 0.90,
            light: mix(0.84, 0.66, near),
            spot: hero,
            radius: mix(0.44, 0.28, near),
            spared: 0.9,
            flare: Vec3::new(0.32, 0.03, 0.03) * lost,
            ..plain
        },
        Kind::Late => Look {
            tint: Vec3::new(1.18, 0.98, 0.66),
            saturation: mix(0.60, 0.20, near),
            dark: mix(0.78, 0.90, near),
            light: mix(0.92, 0.74, near),
            spot: Vec2::new(0.5, 0.62),
            radius: mix(0.56, 0.40, near),
            flare: Vec3::new(0.30, 0.20, 0.06) * lost,
            ..plain
        },
        Kind::Round => Look {
            tint: Vec3::new(0.78, 0.88, 1.24).lerp(Vec3::new(1.22, 1.06, 0.72), m.held),
            saturation: mix(0.25, 0.85, m.held),
            dark: mix(0.90, 0.72, m.held),
            light: mix(0.74, 1.02, m.held),
            spot: hero.lerp(boss, m.held),
            radius: mix(0.34, 0.52, m.held),
            spared: 0.85,
            flare: Vec3::new(0.08, 0.14, 0.34) * lost,
            ..plain
        },
        Kind::Vat => Look {
            tint: Vec3::new(1.06, 1.04, 0.72),
            saturation: mix(0.55, 0.35, near),
            dark: 0.80,
            light: 0.84,
            radius: 0.46,
            flare: Vec3::new(0.12, 0.22, 0.04) * lost,
            ..plain
        },
        Kind::Seed => Look {
            tint: Vec3::new(1.06, 0.92, 0.98),
            saturation: mix(0.55, 0.85, lost),
            dark: 0.74,
            light: 0.84,
            spot: hero,
            radius: 0.40,
            spared: 0.8,
            flare: Vec3::new(0.30, 0.08, 0.18) * lost,
            ..plain
        },
        Kind::Undying => Look {
            tint: Vec3::new(0.96, 0.94, 1.06),
            saturation: mix(0.25, 1.0, near.max(lost)),
            dark: mix(0.66, 0.80, near),
            light: 0.86,
            spot: boss.lerp(middle, 0.5),
            radius: 0.55,
            spared: 0.8,
            flare: Vec3::new(0.30, 0.10, 0.20) * lost,
            ..plain
        },
        Kind::Cog => Look {
            tint: Vec3::new(1.14, 0.94, 0.66),
            saturation: mix(0.60, 0.40, won),
            dark: 0.84,
            light: 0.84,
            radius: 0.45,
            level: mix(0.05, 0.12, near) * (1.0 - 0.6 * won) + 0.05 * lost,
            flare: Vec3::new(0.25, 0.15, 0.04) * lost,
            ..plain
        },
        Kind::Pod => Look {
            tint: Vec3::new(0.84, 1.08, 0.72),
            saturation: 0.62,
            blur: 0.002,
            dark: 0.82,
            light: mix(0.84, 0.72, near),
            radius: mix(0.48, 0.38, near) + 0.08 * won,
            flare: Vec3::new(0.08, 0.23, 0.04) * lost,
            ..plain
        },
        Kind::Spore => Look {
            tint: Vec3::new(1.08, 0.88, 1.02),
            saturation: mix(0.50, 0.30, near),
            blur: mix(0.003, 0.010, near) * (1.0 - 0.6 * won),
            dark: 0.70,
            light: 0.86,
            spot: hero,
            radius: mix(0.46, 0.30, near),
            spared: 0.8,
            flare: Vec3::new(0.24, 0.06, 0.17) * lost,
            ..plain
        },
        Kind::Feast => Look {
            tint: Vec3::new(1.16, 0.86, 0.68).lerp(Vec3::new(1.20, 0.72, 0.66), m.held),
            saturation: 0.85,
            blur: 0.003 * m.held,
            dark: 0.86,
            light: mix(0.88, 0.70, near),
            spot: middle.lerp(boss, 0.25 + 0.35 * m.held),
            radius: mix(0.46, 0.38, near),
            flare: Vec3::new(0.28, 0.05, 0.03) * lost,
            ..plain
        },
        Kind::Seat => Look {
            tint: Vec3::new(1.10, 0.78, 0.78),
            saturation: 0.50,
            blur: mix(0.004, 0.012, near),
            dark: 0.95,
            light: mix(0.74, 0.54, near),
            spot: hero,
            radius: mix(0.36, 0.22, near),
            spared: 1.0,
            flare: Vec3::new(0.28, 0.02, 0.03) * lost,
            ..plain
        },
        Kind::Echo => Look {
            tint: Vec3::new(0.86, 0.92, 1.12),
            saturation: mix(0.34, 0.12, near),
            blur: 0.0015 + 0.003 * won,
            dark: 0.90,
            light: mix(0.78, 0.64, near),
            spot: boss.lerp(middle, 0.6),
            radius: 0.44,
            flare: Vec3::new(0.19, 0.16, 0.22) * lost,
            ..plain
        },
        Kind::Chase => Look {
            tint: Vec3::new(1.06, 0.88, 0.92),
            saturation: mix(0.80, 0.40, near),
            pull: mix(0.0, 0.03, near),
            blur: mix(0.001, 0.005, near),
            dark: mix(0.74, 0.96, near),
            light: mix(0.84, 0.62, near),
            spot: middle.lerp(hero, near),
            radius: mix(0.50, 0.26, near),
            spared: 0.6,
            flare: Vec3::new(0.32, 0.03, 0.08) * lost,
            ..plain
        },
        Kind::Crawl => Look {
            tint: Vec3::new(0.88, 1.04, 0.92),
            saturation: 0.72,
            dark: 0.80,
            light: mix(0.86, 0.74, near),
            spot: middle.lerp(boss, 0.4),
            radius: mix(0.48, 0.40, near),
            flare: Vec3::new(0.06, 0.20, 0.10) * lost,
            ..plain
        },
        Kind::Gather => Look {
            tint: Vec3::new(1.02, 0.84, 1.12),
            saturation: mix(0.70, 0.50, near),
            pull: mix(0.01, 0.05, near),
            blur: mix(0.0, 0.006, near),
            dark: 0.90,
            light: mix(0.82, 0.66, near),
            spot: boss.lerp(middle, 0.25),
            radius: mix(0.50, 0.32, near),
            spared: 0.4,
            flare: Vec3::new(0.16, 0.08, 0.24) * lost,
            ..plain
        },
    }
}

/// `None` once the battle is its own again. `strength` is `BattleFeel::boss_scene`.
pub(crate) fn look(m: &Moment, strength: f32) -> Option<BossScene> {
    let cut = m.cut.map_or(1.0, |c| 1.0 - smooth(c / 0.35));
    let (leaving, back) = match (m.over, m.phase) {
        (Some(o), Phase::Answered) if o < ANSWERED => (1.0, 2.4 * smooth(o / ANSWERED).max(0.001)),
        (Some(_), Phase::Answered) => return None,
        (Some(o), Phase::Missed) => (1.0 - smooth((o - 0.8) / (MISSED - 0.8)), 0.0),
        _ => (1.0, 0.0),
    };
    let amount = m.act * cut * leaving * strength.clamp(0.0, 1.0);
    if amount <= 0.002 || m.size.min_element() < 1.0 {
        return None;
    }
    let l = of(m);
    let boss = m.boss.unwrap_or(m.size * Vec2::new(0.45, 0.28)) / m.size;
    Some(BossScene {
        what: Vec4::new(m.kind as u8 as f32, m.age, amount, m.size.x / m.size.y),
        grade: l.tint.extend(l.saturation),
        lens: Vec4::new(l.blur.min(MOST_BLUR), l.pull, l.dark, l.light.max(LEAST_LIGHT)),
        spot: Vec4::new(l.spot.x, l.spot.y, l.radius, l.spared),
        play: Vec4::new(1.0 - m.left, m.progress, m.kick, swell(m)),
        flare: l.flare.extend(back),
        more: Vec4::new(boss.x, boss.y, l.level, 0.0),
    })
}

impl BossScene {
    fn darker(self, gloom: f32) -> BossScene {
        let mut out = self;
        out.lens.w = (self.lens.w * (1.0 - 0.14 * gloom)).max(LEAST_LIGHT);
        out
    }

    /// Between its moves, as dark as its Shades have made it.
    fn gloom(gloom: f32, clock: f32, size: Vec2, strength: f32) -> Option<BossScene> {
        let amount = gloom * strength.clamp(0.0, 1.0);
        (amount > 0.002 && size.min_element() >= 1.0).then(|| BossScene {
            what: Vec4::new(Kind::Shade as u8 as f32, clock, amount, size.x / size.y),
            grade: Vec4::new(0.80, 0.77, 1.08, 0.55),
            lens: Vec4::new(0.0, 0.0, 0.92, 0.74),
            spot: Vec4::new(0.5, 0.56, 0.44, 0.0),
            more: Vec4::new(0.45, 0.28, 0.0, 0.0),
            ..default()
        })
    }
}

/// The camera wears it only while a move runs or a boss has darkened the room, so any other frame costs nothing.
pub(crate) fn drive_boss_scene(
    mut commands: Commands,
    words: Res<BossWords>,
    feel: Res<crate::feel::BattleFeel>,
    (time, gloom): (Res<Time>, Res<crate::gloam::Gloom>),
    mut cam: Query<(Entity, &Camera, Option<&mut BossScene>), With<Camera3d>>,
) {
    let Ok((cam, lens, worn)) = cam.single_mut() else { return };
    let size = lens.logical_viewport_size().unwrap_or_default();
    let now = match words.moment().and_then(|m| look(&m, feel.boss_scene)) {
        Some(now) => Some(now.darker(gloom.0)),
        None => BossScene::gloom(gloom.0, time.elapsed_secs(), size, feel.boss_scene),
    };
    match (now, worn) {
        (Some(now), Some(mut worn)) => {
            worn.set_if_neq(now);
        }
        (Some(now), None) => {
            commands.entity(cam).insert(now);
        }
        (None, Some(_)) => {
            commands.entity(cam).remove::<BossScene>();
        }
        (None, None) => {}
    }
}

/// Behind the title screen, so its pipeline is built before the first boss (see [`crate::warm`]).
/// Worn at nothing it hands the picture straight back.
pub(crate) fn warm_boss_scene(mut commands: Commands, cam: Query<Entity, (With<Camera3d>, Without<BossScene>)>) {
    if let Ok(cam) = cam.single() {
        commands.entity(cam).insert(BossScene::default());
    }
}

pub(crate) fn clear_boss_scene(mut commands: Commands, cam: Query<Entity, With<BossScene>>) {
    for cam in &cam {
        commands.entity(cam).remove::<BossScene>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boss_words::ROWS;

    const FRAME: f32 = 1.0 / 60.0;
    const WINDOW: f32 = 12.0;

    fn moment(kind: Kind) -> Moment {
        Moment {
            kind,
            age: 8.0,
            act: 1.0,
            left: 0.4,
            progress: 0.3,
            kick: 0.0,
            braced: 0.0,
            held: 0.0,
            phase: Phase::Open,
            over: None,
            cut: None,
            size: Vec2::new(1600.0, 900.0),
            boss: Some(Vec2::new(700.0, 240.0)),
            marked: Some(Vec2::new(1000.0, 640.0)),
            again: 0,
        }
    }

    /// A move run to its end with a blow landing twice a second.
    fn played(kind: Kind, end: Phase) -> Vec<Option<BossScene>> {
        let frames = ((WINDOW + 4.0) / FRAME) as usize;
        (0..frames)
            .map(|f| {
                let t = f as f32 * FRAME;
                let over = (t > WINDOW).then_some(t - WINDOW);
                look(
                    &Moment {
                        age: t,
                        act: smooth((t - 1.0) / 0.7),
                        left: (1.0 - t / WINDOW).max(0.0),
                        progress: (t / WINDOW).min(0.9),
                        kick: 1.0 - (t * 2.0).fract(),
                        phase: if over.is_some() { end } else { Phase::Open },
                        over,
                        ..moment(kind)
                    },
                    1.0,
                )
            })
            .collect()
    }

    #[test]
    fn every_move_changes_the_battle_in_its_own_way() {
        let looks: Vec<(Kind, BossScene)> = ROWS.iter().map(|r| (r.kind, look(&moment(r.kind), 1.0).expect("a look"))).collect();
        for (i, (kind, a)) in looks.iter().enumerate() {
            let changed = a.grade.w < 0.96 || a.lens.x > 0.002 || a.lens.w < 0.9 || a.lens.z > 0.5;
            assert!(changed, "{kind:?} leaves the battle as it was: {a:?}");
            for (other, b) in &looks[i + 1..] {
                assert!(kind == other || a.grade != b.grade || a.lens != b.lens, "{kind:?} and {other:?} look the same");
            }
        }
    }

    #[test]
    fn the_sermon_drains_every_colour_and_the_breath_leaves_the_body_sharp() {
        assert_eq!(look(&moment(Kind::Hush), 1.0).unwrap().grade.w, 0.0);
        let last = |kind| look(&Moment { left: 0.0, progress: 0.0, ..moment(kind) }, 1.0).unwrap();
        assert!(last(Kind::Breath).lens.x > 0.0 && last(Kind::Breath).spot.w == 1.0);
        assert!(ROWS.iter().all(|r| last(r.kind).lens.x <= MOST_BLUR));
    }

    #[test]
    fn the_battle_is_its_own_again_soon_after_either_ending() {
        for row in ROWS {
            for (end, within) in [(Phase::Answered, ANSWERED), (Phase::Missed, MISSED)] {
                let run = played(row.kind, end);
                assert!(run[0].is_none(), "{:?} starts before its line performs", row.kind);
                assert!(run.iter().any(Option::is_some));
                let last = run.iter().rposition(Option::is_some).unwrap() as f32 * FRAME;
                assert!(last <= WINDOW + within + 0.05, "{:?} {end:?} is still on at {last}", row.kind);
            }
            let gone = Moment { cut: Some(0.4), ..moment(row.kind) };
            assert!(look(&gone, 1.0).is_none(), "{:?} outlives a boss that fell", row.kind);
        }
    }

    /// Three flashes in a second is the line photosensitivity guidance draws.
    #[test]
    fn no_look_flashes() {
        for row in ROWS {
            for end in [Phase::Answered, Phase::Missed] {
                let light: Vec<f32> = played(row.kind, end)
                    .iter()
                    .map(|s| s.map_or(1.0, |s| {
                        let there = mix(1.0, s.lens.w, s.what.z);
                        there + s.flare.truncate().max_element() * s.what.z
                    }))
                    .collect();
                let (mut turns, mut held, mut rising) = (vec![], light[0], None);
                for (f, &l) in light.iter().enumerate() {
                    if (l - held).abs() >= 0.1 {
                        let up = l > held;
                        if rising != Some(up) {
                            turns.push(f as f32 * FRAME);
                            rising = Some(up);
                        }
                        held = l;
                    } else if rising.is_some_and(|up| up == (l > held)) {
                        held = l;
                    }
                }
                for w in turns.windows(6) {
                    assert!(w[5] - w[0] > 1.0, "{:?} {end:?} flashes at {w:?}", row.kind);
                }
            }
        }
    }

    #[test]
    fn no_body_is_lost_in_the_dark_or_the_blur() {
        for row in ROWS {
            for scene in played(row.kind, Phase::Missed).into_iter().flatten() {
                assert!(scene.lens.w >= LEAST_LIGHT && scene.lens.x <= MOST_BLUR, "{:?}: {scene:?}", row.kind);
                assert!(scene.spot.z > 0.08, "{:?} closes on nothing: {scene:?}", row.kind);
            }
        }
    }

    #[test]
    fn the_dial_turns_it_off() {
        assert!(look(&moment(Kind::Hush), 0.0).is_none());
        assert_eq!(look(&moment(Kind::Hush), 0.5).unwrap().what.z, 0.5);
    }

    #[test]
    fn the_shader_agrees_on_every_kind_and_on_what_it_must_leave_alone() {
        let src = include_str!("../assets/shaders/boss_scene.wesl");
        for row in ROWS {
            let line = format!("const KIND_{}: i32 = {};", format!("{:?}", row.kind).to_uppercase(), row.kind as u8);
            assert!(src.contains(&line), "the shader has no `{line}`");
        }
        for ring in [include_str!("../assets/shaders/feet_ring.wesl"), include_str!("../assets/shaders/resource_ring.wesl")] {
            assert!(ring.contains("const KEEP: f32 = 2.0;"));
            let body = ring.split("@fragment").nth(1).unwrap();
            let returns: Vec<&str> = body.lines().filter(|l| l.trim_start().starts_with("return vec4")).collect();
            assert!(!returns.is_empty() && returns.iter().all(|l| l.contains("KEEP")), "a ring pixel loses its colour: {returns:?}");
        }
    }
}

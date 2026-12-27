//! Frame-time percentiles by scene, on only under `MELD_FPS`.
//!
//! `LogDiagnosticsPlugin` prints an average, and an average hides the thing a player
//! feels: one long frame on a stair or a fight's end. This keeps every frame, tagged by
//! what is on screen, and reports each scene's p50/p95/worst with the frames
//! just after arriving in it reported apart.

use std::time::Instant;

use bevy::prelude::*;

/// How long after a scene change a frame still counts as the transition into it.
const TRANSITION_SECS: f32 = 1.5;
const REPORT_SECS: f32 = 5.0;

#[derive(Default)]
pub(crate) struct FrameLog {
    tag: String,
    since: f32,
    reported: f32,
    last: Option<Instant>,
    transition: Vec<f32>,
    steady: Vec<f32>,
    game: Vec<f32>,
}

/// When this frame's own work began. The rest of a frame is waiting for the last one to be drawn.
#[derive(Resource)]
pub(crate) struct Began(Instant);

pub(crate) fn begin(mut commands: Commands) {
    commands.insert_resource(Began(Instant::now()));
}

fn pct(sorted: &[f32], p: usize) -> f32 {
    sorted[(sorted.len() * p / 100).min(sorted.len() - 1)]
}

fn report(tag: &str, label: &str, frames: &mut Vec<f32>, entities: usize, visible: usize) {
    if frames.is_empty() {
        return;
    }
    frames.sort_by(f32::total_cmp);
    eprintln!(
        "FRAMES {tag:<22} {label:<10} n {:5} p50 {:6.2} p95 {:6.2} worst {:7.2} ms | entities {entities} drawn meshes {visible}",
        frames.len(),
        pct(frames, 50),
        pct(frames, 95),
        frames[frames.len() - 1],
    );
    frames.clear();
}

pub(crate) fn log_frames(
    state: Res<State<crate::Screen>>,
    scene: Res<crate::world_render::DungeonSceneRes>,
    meshes: Query<&ViewVisibility, With<Mesh3d>>,
    entities: Query<Entity>,
    began: Option<Res<Began>>,
    mut log: Local<FrameLog>,
) {
    let now = Instant::now();
    let Some(prev) = log.last.replace(now) else { return };
    let ms = (now - prev).as_secs_f32() * 1000.0;
    let tag = if scene.active {
        format!("{:?}-floor{}", state.get(), scene.floor)
    } else {
        format!("{:?}", state.get())
    };
    let count = || (entities.iter().count(), meshes.iter().filter(|v| v.get()).count());
    if tag != log.tag {
        let (e, v) = count();
        eprintln!("FRAMES {} -> {tag}", log.tag);
        let old = std::mem::replace(&mut log.tag, tag);
        report(&old, "transition", &mut log.transition, e, v);
        report(&old, "steady", &mut log.steady, e, v);
        log.since = 0.0;
        log.reported = 0.0;
    }
    log.since += ms / 1000.0;
    if log.since <= TRANSITION_SECS {
        log.transition.push(ms);
        return;
    }
    log.steady.push(ms);
    log.game.extend(began.map(|b| (now - b.0).as_secs_f32() * 1000.0));
    if log.since - log.reported >= REPORT_SECS {
        log.reported = log.since;
        let (e, v) = count();
        let tag = log.tag.clone();
        report(&tag, "transition", &mut log.transition, e, v);
        report(&tag, "steady", &mut log.steady, e, v);
        report(&tag, "game only", &mut log.game, e, v);
    }
}

/// Name every pipeline as it is built. On macOS Bevy builds them on the render thread, so
/// each one is a frame that waits for it, the first time anything wearing it is drawn.
pub(crate) struct PipelineLog;

impl Plugin for PipelineLog {
    fn build(&self, _: &mut App) {}

    fn finish(&self, app: &mut App) {
        if let Some(render) = app.get_sub_app_mut(bevy::render::RenderApp) {
            render.add_systems(
                bevy::render::Render,
                log_pipelines.in_set(bevy::render::RenderSystems::Cleanup),
            );
        }
    }
}

fn log_pipelines(cache: Res<bevy::render::render_resource::PipelineCache>, mut known: Local<usize>) {
    use bevy::render::render_resource::PipelineDescriptor as D;
    let mut new: std::collections::BTreeMap<String, usize> = Default::default();
    let mut total = 0;
    for p in cache.pipelines() {
        total += 1;
        if total > *known {
            let label = match &p.descriptor {
                D::RenderPipelineDescriptor(d) => d.label.clone(),
                D::ComputePipelineDescriptor(d) => d.label.clone(),
                D::MeshPipelineDescriptor(d) => d.label.clone(),
            };
            *new.entry(label.map_or("unnamed".into(), |l| l.to_string())).or_default() += 1;
        }
    }
    if total > *known {
        eprintln!("PIPELINES +{} {new:?}", total - *known);
        *known = total;
    }
}

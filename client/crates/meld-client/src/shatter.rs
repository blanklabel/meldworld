//! The map breaks like glass and falls away from the arena when a fight starts (DG-186). The last
//! frame of the map is kept on the GPU and drawn in pieces over the fight, under the menus. The
//! cracks are red for an ambush and green for a surprise, as the opening card is.

use bevy::core_pipeline::{Core3d, Core3dSystems};
use bevy::prelude::*;
use bevy::render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::render::render_resource::binding_types::{sampler, texture_2d, uniform_buffer};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery};
use bevy::render::view::{ExtractedView, ViewTarget};
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};

use crate::feel::BattleFeel;
use crate::{BattleData, Screen};

/// Seconds the cracks take to spread before anything falls, and until the last piece is gone.
const HOLDS: f32 = 0.14;
const LASTS: f32 = 0.8;
const COLS: u32 = 8;
const ROWS: u32 = 5;
/// The longest step one frame may take it on by. The first of a fight is slow, and would skip it.
const STEP: f32 = 1.0 / 30.0;

fn crack(opening: &str) -> Vec3 {
    match opening {
        "ambush" => Vec3::new(1.9, 0.16, 0.10),
        "surprise" => Vec3::new(0.25, 1.5, 0.35),
        _ => Vec3::new(0.95, 1.05, 1.25),
    }
}

/// Layout is `shatter.wesl`'s `Glass`, which names each number.
#[derive(ShaderType, Clone, Copy, Default, PartialEq, Debug)]
struct Glass {
    clock: Vec4,
    crack: Vec4,
}

/// On the camera while the glass is up. `keep` on the one frame the picture is taken.
#[derive(Component, ExtractComponent, Clone, Copy, Default, PartialEq, Debug)]
#[extract_app(RenderApp)]
struct Shatter {
    keep: bool,
    serial: u32,
    glass: Glass,
}

#[derive(Resource, Default)]
struct Falling {
    /// Seconds since it broke.
    age: Option<f32>,
    crack: Vec3,
    serial: u32,
}

impl Falling {
    fn strike(&mut self, opening: &str) {
        *self = Falling { age: Some(0.0), crack: crack(opening), serial: self.serial.wrapping_add(1) };
    }

    fn step(&mut self, dt: f32) {
        self.age = self.age.map(|a| a + dt.min(STEP)).filter(|a| *a < LASTS);
    }
}

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Falling>()
        .add_plugins(ExtractComponentPlugin::<Shatter>::default())
        .add_systems(PostUpdate, drive.run_if(not(in_state(Screen::Join))));
    let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
    render
        .add_systems(RenderStartup, set_up)
        .add_systems(Render, ready.in_set(RenderSystems::Prepare))
        .add_systems(Core3d, break_the_glass.in_set(Core3dSystems::EarlyPostProcess));
}

fn drive(
    mut commands: Commands,
    time: Res<Time>,
    screen: Res<State<Screen>>,
    next: Res<NextState<Screen>>,
    battle: Res<BattleData>,
    feel: Res<BattleFeel>,
    mut falling: ResMut<Falling>,
    mut mocked: Local<f32>,
    mut cam: Query<(Entity, &Camera, Option<&mut Shatter>), With<Camera3d>>,
) {
    let starts = *screen.get() == Screen::Overworld && matches!(*next, NextState::Pending(Screen::Battle));
    let preview = crate::flags::shatter_flag();
    let again = preview.is_some() && time.elapsed_secs() > *mocked;
    let mut keep = false;
    if feel.shatter > 0.0 && (starts || again) {
        *mocked = time.elapsed_secs() + 2.4;
        falling.strike(preview.as_ref().map_or(&battle.opening, |(opening, _)| opening));
        keep = true;
    } else if falling.age.is_some() {
        falling.step(time.delta_secs());
        if let Some((_, Some(at))) = preview {
            falling.age = Some(at);
        }
    }
    let Ok((entity, camera, worn)) = cam.single_mut() else { return };
    let (Some(age), Some(size)) = (falling.age, camera.logical_viewport_size()) else {
        if worn.is_some() {
            commands.entity(entity).remove::<Shatter>();
        }
        return;
    };
    let glass = Glass {
        clock: Vec4::new(age, HOLDS, LASTS, size.x / size.y.max(1.0)),
        crack: falling.crack.extend((falling.serial % 97) as f32),
    };
    let now = Shatter { keep, serial: falling.serial, glass };
    match worn {
        Some(mut worn) => {
            worn.set_if_neq(now);
        }
        None => {
            commands.entity(entity).insert(now);
        }
    }
}

#[derive(Resource)]
struct Bench {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    shader: Handle<Shader>,
    look: UniformBuffer<Glass>,
    pipeline: Option<(TextureFormat, CachedRenderPipelineId)>,
    /// The last frame of the map, and which break it was taken for.
    kept: Option<(u32, TextureView)>,
}

fn set_up(mut commands: Commands, device: Res<RenderDevice>, assets: Res<AssetServer>) {
    let entries = BindGroupLayoutEntries::sequential(
        ShaderStages::VERTEX_FRAGMENT,
        (
            texture_2d(TextureSampleType::Float { filterable: true }),
            sampler(SamplerBindingType::Filtering),
            uniform_buffer::<Glass>(false),
        ),
    );
    commands.insert_resource(Bench {
        layout: BindGroupLayoutDescriptor::new("shatter", &entries),
        sampler: device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..default()
        }),
        shader: assets.load("shaders/shatter.wesl"),
        look: UniformBuffer::default(),
        pipeline: None,
        kept: None,
    });
}

/// Asked for from the first frame, so that it is built long before the first fight.
fn ready(
    mut bench: ResMut<Bench>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    views: Query<(&ExtractedView, &ViewTarget, Option<&Shatter>), With<bevy::camera::Camera3d>>,
) {
    let Some((view, _, shatter)) = views.iter().next() else { return };
    let format = view.target_format;
    if bench.pipeline.is_none_or(|(f, _)| f != format) {
        let id = cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("shatter".into()),
            layout: vec![bench.layout.clone()],
            vertex: VertexState { shader: bench.shader.clone(), entry_point: Some("vertex".into()), ..default() },
            fragment: Some(FragmentState {
                shader: bench.shader.clone(),
                entry_point: Some("fragment".into()),
                targets: vec![Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL })],
                ..default()
            }),
            ..default()
        });
        bench.pipeline = Some((format, id));
    }
    match shatter {
        Some(s) => {
            bench.look.set(s.glass);
            bench.look.write_buffer(&device, &queue);
        }
        None => bench.kept = None,
    }
}

fn break_the_glass(
    view: ViewQuery<(&ViewTarget, &Shatter)>,
    mut bench: ResMut<Bench>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    mut ctx: RenderContext,
) {
    let (target, shatter) = view.into_inner();
    if shatter.keep {
        let from = target.main_texture();
        let kept = device.create_texture(&TextureDescriptor {
            label: Some("shatter"),
            size: from.size(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: from.format(),
            usage: TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        ctx.command_encoder().copy_texture_to_texture(from.as_image_copy(), kept.as_image_copy(), from.size());
        bench.kept = Some((shatter.serial, kept.create_view(&TextureViewDescriptor::default())));
        return;
    }
    let (Some((serial, kept)), Some((_, id)), Some(look)) = (&bench.kept, bench.pipeline, bench.look.binding()) else { return };
    let Some(pipeline) = cache.get_render_pipeline(id).filter(|_| *serial == shatter.serial) else { return };
    let group = device.create_bind_group(
        "shatter",
        &cache.get_bind_group_layout(&bench.layout),
        &BindGroupEntries::sequential((kept, &bench.sampler, look)),
    );
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("shatter"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: target.main_texture_view(),
            depth_slice: None,
            resolve_target: None,
            ops: Operations { load: LoadOp::Load, store: StoreOp::Store },
        })],
        ..default()
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &group, &[]);
    pass.draw(0..3, 0..COLS * ROWS * 2);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_over_well_before_the_first_blow() {
        let mut f = Falling::default();
        f.strike("ambush");
        // A frame that took a second does not skip it.
        f.step(1.0);
        assert!(f.age.is_some_and(|a| a <= STEP));
        for _ in 0..(LASTS / STEP) as usize + 1 {
            f.step(STEP);
        }
        assert_eq!(f.age, None);
        let grace = opening_beat();
        assert!(LASTS * 2.0 < grace, "{LASTS} of {grace}");
    }

    /// `[battle] open_grace_ms`, in seconds.
    fn opening_beat() -> f32 {
        let toml = include_str!("../../../../balance/balance.toml");
        let line = toml.lines().find(|l| l.starts_with("open_grace_ms")).unwrap();
        let value: String = line.split('=').nth(1).unwrap().chars().filter(char::is_ascii_digit).collect();
        value.parse::<f32>().unwrap() / 1000.0
    }

    #[test]
    fn the_cracks_say_how_it_opened() {
        assert_eq!(crack("ambush").max_position(), 0);
        assert_eq!(crack("surprise").max_position(), 1);
        let plain = crack("rolled");
        assert!(plain.max_element() - plain.min_element() < 0.4);
    }

    #[test]
    fn the_shader_cuts_as_many_pieces_as_are_drawn() {
        let wesl = include_str!("../assets/shaders/shatter.wesl");
        assert!(wesl.contains(&format!("COLS: u32 = {COLS}u")) && wesl.contains(&format!("ROWS: u32 = {ROWS}u")));
    }
}

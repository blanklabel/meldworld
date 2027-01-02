//! meld-client - the Bevy client for MELDWORLD's core gameplay loop
//! (BUILD-PLAN T4 overworld + T5 UI; CANON D16 all-Bevy). Server-authoritative:
//! the client sends intents and renders whatever the server reports (CANON §S).
//!
//! Loop: Join → City (The Last City hub) → Overworld (walk into the monster) →
//! Battle (ATB) → Ended → back to City. The city is the persistent home the
//! extract-or-die loop returns to (see docs/proposals/last-city.md).
//!
//! Config: `MELD_SERVER` (default `http://127.0.0.1:8080`) and `MELD_NAME`
//! (default a random guest name), with `MELD_PASSWORD` to come back to the same account.

// Two clippy lints fire on essentially every Bevy system in this crate and neither is
// telling us anything: a system's parameters ARE its dependency list (`too_many_arguments`
// counts them), and a `Query` with filters is a type by construction (`type_complexity`).
// Allowed crate-wide and named here rather than sprinkled over ~30 individual items, so
// the rest of clippy's output stays worth reading.
#![allow(clippy::too_many_arguments)]
#![allow(clippy::type_complexity)]

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;

use bevy::image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
// `Affine2` (was: ground uv_transform) is now referenced fully-qualified in apply_sky.

use meld_client::glass;
use meld_client::glow;
use bevy::ui_widgets::Button;
use meld_client::hd2d::{self};
use meld_client::net;
use net::{ClientCmd, CombatantView, EntityKind, GearLine, Net, SkillLine};

// Feature modules. This root file owns the App wiring, the shared domain model
// (screen state, session, world/battle/overlay data — kept here so every module
// can reach it), and a handful of cross-cutting helpers; each module below owns
// one slice of behavior. They re-export into the crate root so a system in one
// module can call a sibling's via `use super::*`.
mod ambient; // client-side decorative life: world-snapped grass scatter + biome motes
mod builder;
mod diving; // DG-218: everybody afloat under it
mod flood; // DG-216: the Mire Drowned's water over the arena
mod mane; // DG-215: what Ironmaw has pulled off the party, stuck in its mane
mod burial; // DG-213: the Sepulcher's ghosts and graves, and the lights round a boss for its power
mod battle; // ATB command panel, party HUD, 3D arena + camera, per-class kits
mod bolted;
mod sprouting;
mod dining;
mod brought_back;
mod boss_glyphs; // generated: the boss words' letter widths
mod ability_scene;
mod boss_moves;
mod boss_reads;
mod boss_scene;
mod stray; // DG-87: the crack a slime goes through, and the one that follows you home
mod allfather; // DG-87: the shapes he piles himself into, and the slimes on their way home
mod stature;
mod arena_turn; // the view turning to whatever pack is left
mod status_row; // the icons of what each fighter is under, landing, sliding and leaving
mod boss_words; // FS-4: a boss's special move, as a line that performs itself
mod battle_fx; // elemental impact bursts, the screen wash, and buff/rage sprite reactions
mod battle_radial; // the five root verbs, arced around the hero being asked
mod battle_rings; // each combatant's health, painted on the ground at its feet
mod conditions; // DC-2: the slider of delve conditions, at The Underfold's mouth and in the lobby
mod garden_first; // DG-115: "finish the garden first", at The Underfold's mouth; DG-181: play it again
mod what_went_wrong; // DG-182: why the party went down, for Tansy to say
mod city; // The Last City hub: districts, plaza, HUD
mod feel; // battle-feel timings/magnitudes, in one runtime-tunable place
mod flags; // launch-time `MELD_*` / `?query` toggles
mod deaths; // how a creature comes apart, and every boss in its own way
mod graves; // DG-63: a dead hero's headstone and the soul that leaves it
mod headstone;
mod ground_tiles; // the ground's tiles, stacked into one texture array
mod footwork; // where each ability takes the body using it
mod floor_fall; // an escape floor shaking, then falling, as its clock runs out
mod goal_entrance; // each floor goal comes down in its own way, then goes under the map
mod gear_card; // UX-44: what a piece of gear does, in plain words
mod goal_hud; // the dive screen's next goal, and the party's levels
mod delve_coach; // the first delve's coaching, and the question at its stairs
mod delve_route; // MELD_TAKE_STAIRS: autoplay's way to the next floor down
mod counter_panel;
mod library; // DG-105: the Crystal Tower, where each thing is looked up
mod yard_panel;
mod drill_yard;
mod delve_shop; // DG-33: a delve shop floor's vendor
mod delve_air; // DG-53: dust, embers and each theme's motes
mod delve_grime; // DG-53: webs, growth, cracks and bones
mod delve_arena; // DG-54: the room a fight in a delve happens in
mod light_beams; // DG-61: rays round torches, and shafts through cracks overhead
mod living_light; // DG-61: lamps that waver, and creatures that light themselves
mod server; // which server the game plays on
mod phone_gpu; // a PowerVR phone is spared the shaders its driver crashes on
mod phone_keys; // a phone's keyboard: up for a tapped box, and read as the keys it stands for
mod phone_screen; // a phone's short screen gets smaller units, so the menus fit
mod portal_fx; // DG-53: exits, stairs, pads and dungeon doors, drawn as light
mod delve_build; // DG-76: solid shapes cut from a tile sheet
mod delve_looks; // DG-76: what each kind of delve floor is built from
mod delve_floor; // DG-76: a delve's floor, and the water or lava on it
mod delve_walls; // DG-51: a delve's walls, wall torches and the look of each theme
mod icons; // one icon per item kind: its own sprite if we drew it, else a type glyph
mod inn;
mod joining; // somebody walking up to take a party slot
mod menu; // the three-column cascading main menu (nav -> section -> pane)
mod delve_fog; // fog of war over a delve floor: black, remembered, in sight
mod floor_map; // the corner map inside a delve: the floor plan, as it is walked
mod minimap; // the corner map's GROUND: a bevy_ecs_tilemap grid rendered to a texture
mod mocks; // offline screenshot/demo seeds
mod music; // one looping background track per screen (assets/music/*.ogg)
mod ending; // CANON D28: what beating the last boss comes home to
mod sound; // what makes a sound and which one: the server's news, the menus, the walk
mod volume; // music / effects / interface volumes, the menu's Sound column
mod netglue; // server messages → state, demo driver, despawn + font install
mod overlays; // inventory/equip/status, gear tooltip, loot report, level-up
mod perf; // frame-time percentiles by scene, under MELD_FPS
mod overworld; // movement/camera, sprite reconciler, terrain, followers, minimap
mod ring_digits; // the HP number, printed onto the feet ring itself as forward decals
mod hands; // `MELD_SHOT_CHANNEL`: press, type and look from a file, for testing menus
mod offscreen; // `MELD_OFFSCREEN`: capture without a visible window
mod mood; // DG-187: each kind of place tints the shadows and the lights of the picture
mod finisher; // DG-185: the blow that ends a boss fight
mod shatter; // DG-186: the map breaks like glass into a fight
mod shine; // UX-46: Epic and Legendary gear catches the light
mod soft_focus; // DG-61: the far and near edges of the picture go soft underground
mod sfx; // one-shot sound cues, all synthesized (assets/sfx/*.ogg)
mod changing; // a boss whose fight has stages, changing its look
mod gloam; // DG-209: the Gloamhound's Shades, and the dark they bring
mod choir; // DG-211: the Choirmother's Choristers
mod cinders; // DG-212: the Pyrewarden's Cinders
mod worm; // DG-198: the Ashen Leviathan's rings
mod chat; // the chat box
mod growing; // DG-204: a slime pulling in two, a fungus throwing spores, a wolf howling
mod guide; // DG-104: who teaches the first delve, and the two lessons a fight stops for
mod group; // the co-op group between dives: its card in town, invitations
mod guild_house;
mod guild_stores;
mod guild_bounties;
mod guild_flags;
mod spectate;
mod screens; // Join, co-op Lobby, Ended summary
mod threats; // a creature's wind-up, drawn on the floor to the hero it is for
mod town; // the buildings and streets of Last City, one mesh out of one picture
mod trapped_room;
mod smithy; // DG-147: making and mending a piece by hand, as a game
mod settle; // how solid things stand on a hillside
mod trees; // the trees of Last City, in the same grain as its buildings
mod contraptions;
mod echo_fx;
mod elites; // what an elite wears: the colors of its type, and its element round it (DG-202)
mod props;
mod quips;
mod wild_trees; // and those of the Shifting Lands, light enough for a forest
mod trial_feed; // the server's news of a boss's trial, turned into what boss_words performs
mod turn_order; // the charging line across the top of a fight: who goes next, both sides
mod turn_preview; // what the blow being aimed, and the ones being wound up, will do to it
mod tutorial; // onboarding: the town welcome tour + the first-dive briefing
mod tutorial_predive; // the [T] guided dive's own pre-dive welcome + 4-class picker
mod tactics_panel; // who gives each hero its orders, in a fight and on the menu's Tactics page
mod wardrobe; // how the player's own interface looks, and the menu's Look page
mod warm; // a delve's pipelines, built at launch instead of on first sight
mod wild; // the rocks, roots, grass and flowers of the open world
mod world_render; // asset load + scene setup, biome ground, sky/weather/water
mod downpour;
mod weather_fx; // rain, snow, ashfall and fireflies as GPU particles sized to the view
mod world_view; // how many pixels the world is drawn with on a very sharp screen
mod world_fx; // the world's own big moments as particles: the Shift's debris
pub(crate) use battle::*;
pub(crate) use city::*;
pub(crate) use feel::*;
pub(crate) use flags::*;
pub(crate) use mocks::*;
pub(crate) use netglue::*;
pub(crate) use menu::*;
pub(crate) use overlays::*;
pub(crate) use overworld::*;
pub(crate) use screens::*;
pub(crate) use world_render::*;

/// MoveIntents are emitted at this fixed rate (Hz). The server advances the
/// avatar by `avatar_speed / overworld_sim_hz` tiles per intent, so pacing
/// intents at `overworld_sim_hz` yields the configured tiles/sec at ANY render
/// frame rate. Sending one intent per frame instead would make walk speed scale
/// with FPS (crawl in a throttled tab, rocket at 120fps). Keep in sync with
/// `[world] overworld_sim_hz` in balance.toml.
const MOVE_INTENT_HZ: f32 = 20.0;


/// Raise the process's open-file limit as high as the OS allows. Bevy's asset
/// server opens many files at once loading the ~84 MB of art; a process launched
/// with a low soft `RLIMIT_NOFILE` (256 on a GUI/launchd-started macOS app) runs
/// out of descriptors and loads fail with "Too many open files (os error 24)" —
/// which silently drops sprites (missing creatures, bare ground). Harmless no-op when the limit is already
/// high.
fn raise_open_file_limit() {
    let _ = rlimit::increase_nofile_limit(u64::MAX);
}

/// `MELD_WIN=<w>x<h>` — the fill-rate A/B's window size, if asked for. `None` means
/// fullscreen at the monitor's own resolution (the normal way to play).
fn win_size() -> Option<(u32, u32)> {
    let v = std::env::var("MELD_WIN").ok()?;
    let (w, h) = v.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

/// `MELD_WINDOW_AT=<x>,<y>` creates the window with its corner there, in desktop pixels, and
/// leaves the keyboard where it was: a test run opens on the screen its watcher asked for,
/// not on the main one first. Windowed runs only.
fn window_at() -> Option<IVec2> {
    let v = std::env::var("MELD_WINDOW_AT").ok()?;
    let (x, y) = v.split_once(',')?;
    Some(IVec2::new(x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// The window mode at launch: borderless-fullscreen, which is big and readable.
///
/// `MELD_WINDOWED=1` forces a normal resizable window instead — handy for testing beside
/// other windows, and for captures.
///
/// ⚠️ It was added believing the `Can't select current monitor on window creation` warning
/// caused a window that never rendered. **It does not.** That warning fires on every launch
/// on Windows and is harmless: borderless-fullscreen renders fine with it on Vulkan. The
/// black screen it was blamed for was the DX12 backend compiling shaders with FXC — see the
/// Windows note in AGENTS.md's "How to run".
fn default_window_mode() -> bevy::window::WindowMode {
    if std::env::var("MELD_WINDOWED").is_ok_and(|v| v != "0") {
        bevy::window::WindowMode::Windowed
    } else {
        bevy::window::WindowMode::BorderlessFullscreen(bevy::window::MonitorSelection::Current)
    }
}

/// **RESIZING THE WINDOW MUST NOT KILL THE GAME.** Reported from play as the whole app
/// exiting mid-session; the log is a DX12 swapchain failure, not anything the game drew:
///
/// ```text
/// wgpu_hal::dx12: ResizeBuffers failed: The application made a call that is invalid.
/// wgpu_core::device::resource: surface configuration failed: window is in use
/// bevy_render::error_handler: Quitting the application due to Validation RenderError
/// ```
///
/// Bevy's DEFAULT `RenderErrorHandler` quits on ANY `RenderError`, and its own source calls
/// that "overzealous… requires more extensive use of the non-fatal error handling pattern in
/// upstream wgpu". A surface reconfiguration that loses a race with the window manager is
/// exactly the transient case that policy is too blunt for: the next frame reconfigures the
/// surface and carries on.
///
/// ⚠️ **NARROW ON PURPOSE, AND BUDGETED.** Bevy warns that ignoring an error whose cause is
/// unaddressed re-hits it every frame and can strobe the screen — a real hazard, not a
/// style note. So this ignores ONLY surface/swapchain validation errors, only
/// `SURFACE_ERROR_BUDGET` of them in a row, and then stops rendering rather than flashing.
/// Every other error — device lost, out of memory, a validation error we actually caused —
/// keeps Bevy's behaviour exactly, including the `AppExit::error()`.
///
/// It matches on the DESCRIPTION because `ErrorType::Validation` alone is far too broad: it
/// is the same type the earlier Vulkan out-of-VRAM cascade arrived as, and that one SHOULD
/// bring the app down rather than spin.
const SURFACE_ERROR_BUDGET: u32 = 60;
static SURFACE_ERRORS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn render_error_policy(
    error: &bevy::render::error_handler::RenderError,
    main_world: &mut bevy::ecs::world::World,
    _render_world: &mut bevy::ecs::world::World,
) -> bevy::render::error_handler::RenderErrorPolicy {
    use bevy::render::error_handler::{ErrorType, RenderErrorPolicy};
    use std::sync::atomic::Ordering;

    let what = error.description.to_ascii_lowercase();
    let is_surface = matches!(error.ty, ErrorType::Validation)
        && (what.contains("surface")
            || what.contains("swapchain")
            || what.contains("resizebuffers")
            || what.contains("window is in use"));
    if is_surface {
        let seen = SURFACE_ERRORS.fetch_add(1, Ordering::Relaxed);
        if seen < SURFACE_ERROR_BUDGET {
            return RenderErrorPolicy::Ignore;
        }
        // The resize never settled. Hold the app open — the player can still quit, and the
        // session's run is still on the server — but stop drawing rather than strobe.
        bevy::log::error!(
            "surface has failed {SURFACE_ERROR_BUDGET} frames running; stopping rendering"
        );
        return RenderErrorPolicy::StopRendering;
    }
    SURFACE_ERRORS.store(0, Ordering::Relaxed);
    bevy::log::error!("Quitting the application due to {:?} RenderError", error.ty);
    main_world.write_message(bevy::app::AppExit::error());
    RenderErrorPolicy::StopRendering
}

/// Frame-time logging, on only when `MELD_FPS` is set — see the call site.
fn fps_on() -> bool {
    std::env::var("MELD_FPS").is_ok_and(|v| v != "0")
}

/// **THE CLUSTER INDEX LIST IS SIZED UP FRONT, BECAUSE GROWING IT CORRUPTS THE LIGHTING.**
/// GPU clustering bins every point light into the view's froxels and writes one `u32` per
/// (cluster, light) pair into a single index list. Bevy sizes that list at
/// `GPU_CLUSTERING_INITIAL_INDEX_LIST_CAPACITY` (65,536) and only learns it was too small by
/// reading the GPU's own count back a frame later — so an overflowing scene renders with
/// *truncated* light lists until the resize lands, which is the "scene lighting may have been
/// corrupted for a few frames" its warning names. Last City is the scene over the line: the
/// plaza carries a `NightLamp` per townsperson plus the magitech pylons — ~30 point lights of
/// real range in one square, and every pair overlapping in a froxel costs an entry each.
///
/// ⚠️ **PAID EVERY FRAME, PER VIEW, NOT ONCE.** `prepare_clusters_for_gpu_clustering` zeroes
/// and re-uploads the WHOLE list each frame, so this is 4 bytes × capacity × views of upload a
/// frame — over-provisioning "to be safe" buys bandwidth nobody asked for. Size it to the
/// worst scene we actually ship and re-measure rather than rounding up.
///
/// `MELD_CLUSTER_INDICES=<n>` is how you re-measure: set it LOW (16) and boot the scene, and
/// the resize warning reports `next_power_of_two` of the real demand — the GPU counts what it
/// needed regardless of what the buffer could hold, so one warning from a tiny start gives the
/// answer outright instead of a ladder of doublings.
const CLUSTER_INDEX_LIST_CAPACITY: usize = 131_072;

fn cluster_index_list_capacity() -> usize {
    std::env::var("MELD_CLUSTER_INDICES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(CLUSTER_INDEX_LIST_CAPACITY)
}

/// Applies [`CLUSTER_INDEX_LIST_CAPACITY`] to the resource `PbrPlugin` builds.
///
/// It has to be `finish` rather than `build` or a `Startup` system: the resource does not
/// exist until `PbrPlugin::finish` creates it (it needs the `RenderAdapter` to know whether
/// this device can cluster on the GPU at all), and plugin `finish` runs in registration order,
/// so ours lands after `DefaultPlugins`' and before the first frame extracts it. No render
/// app — the headless test harness — means no resource, and this is a no-op.
struct ClusterCapacity;

impl Plugin for ClusterCapacity {
    fn build(&self, _app: &mut App) {}

    fn finish(&self, app: &mut App) {
        let Some(mut settings) =
            app.world_mut().get_resource_mut::<bevy::light::cluster::GlobalClusterSettings>()
        else {
            return;
        };
        // `None` is CPU clustering, which sizes its own lists per view and has no knob here.
        if let Some(gpu) = settings.gpu_clustering.as_mut() {
            gpu.initial_index_list_capacity = cluster_index_list_capacity();
        }
    }
}

/// An Android app is started with no environment, so the `MELD_*` settings come from a file
/// `adb push` can write: `meld.env` in the app's external files folder, `KEY=value` a line.
#[cfg(target_os = "android")]
fn read_android_env() {
    let Some(dir) = bevy::android::ANDROID_APP.get().and_then(|a| a.external_data_path()) else {
        return;
    };
    for line in std::fs::read_to_string(dir.join("meld.env")).unwrap_or_default().lines() {
        if let Some((key, value)) = line.trim().split_once('=') {
            std::env::set_var(key, value);
        }
    }
}

/// Everything drawn as particles. The iOS simulator's graphics have no indirect drawing, which
/// they need, and the game would quit; every iPhone that runs iOS 17 has it.
fn particles(app: &mut App) {
    if cfg!(all(target_os = "ios", target_env = "sim")) {
        app.init_asset::<bevy_hanabi::EffectAsset>();
    } else {
        app.add_plugins(bevy_hanabi::HanabiPlugin);
    }
}

#[bevy_main]
fn main() {
    #[cfg(target_os = "android")]
    read_android_env();
    // Before anything can print: an agent reads this process's stdout as its tools.
    #[cfg(feature = "own-server")]
    if std::env::args().any(|a| a == spectate::AGENT_ARG) {
        return meld_client::embedded::serve_agent();
    }
    raise_open_file_limit();
    // Self-contained build: boot the server in-process (in-memory DB, embedded balance).
    #[cfg(feature = "own-server")]
    let boot: Option<fn() -> String> = Some(meld_client::embedded::boot);
    #[cfg(not(feature = "own-server"))]
    let boot: Option<fn() -> String> = None;
    let server = server::Server::at_launch(boot);

    let mut app = App::new();
    // On iOS each frame is asked for by the one before it, and one lost request stopped the game
    // for good. This also wakes it on a timer.
    if cfg!(target_os = "ios") {
        app.insert_resource(bevy::winit::WinitSettings::mobile());
    }
    // ⚠️ **INSERTED ABOVE THE `#[cfg]`, NOT BELOW IT.** An attribute binds to the NEXT item, so
    // a block dropped between `#[cfg(feature = "embedded-assets")]` and the statement it guards
    // steals the gate and leaves the asset plugin unconditional — which only fails when the
    // feature is OFF, i.e. in `make check` and not in the build you just ran.
    if fps_on() {
        // ⚠️ **`MELD_FPS=1` PRINTS FRAME TIME.** Reported from play as "the overworld chugs",
        // and this crate had no way to see a frame at all: every performance number in the repo
        // is SERVER-side (the tick, section generation), which says nothing about what the
        // renderer is doing. Behind a flag because `LogDiagnosticsPlugin` prints every second.
        app.add_plugins(bevy::diagnostic::FrameTimeDiagnosticsPlugin::default())
            // Entity count too: unlike a timing, it does not care what else is running on the
            // box — and "how many things are we drawing" is the first question about a frame.
            .add_plugins(bevy::diagnostic::EntityCountDiagnosticsPlugin::default())
            .add_plugins(bevy::diagnostic::LogDiagnosticsPlugin::default())
            .add_plugins(perf::PipelineLog);
    }

    // Serve every game asset from inside the binary (no `assets/` folder beside it,
    // and no file-descriptor storm from loading thousands of loose files). Gated on
    // `embedded-assets` — on for `make play`/`play-solo`/`dist`, OFF for `make
    // play-dev` (which hot-reloads loose files). Must precede DefaultPlugins.
    #[cfg(feature = "embedded-assets")]
    app.add_plugins(bevy_embedded_assets::EmbeddedAssetPlugin {
        mode: bevy_embedded_assets::PluginMode::ReplaceDefault,
    });
    app
        .add_plugins(
            DefaultPlugins
                .set(ImagePlugin::default_nearest()) // crisp pixel sprites
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "MELDWORLD".to_string(),
                        focused: !flags::offscreen_flag() && window_at().is_none(),
                        position: window_at().map_or(WindowPosition::Automatic, WindowPosition::At),
                        window_level: if flags::offscreen_flag() {
                            bevy::window::WindowLevel::AlwaysOnBottom
                        } else {
                            bevy::window::WindowLevel::Normal
                        },
                        // Open BIG: borderless-fullscreen so the world + sprites are
                        // readable; the resolution is the windowed fallback.
                        // ⚠️ `MELD_WIN=640x400` shrinks the window — a fill-rate A/B. If a
                        // frame is GPU-bound in the ground shader (which loops 16 ridges, 16
                        // basins and 32 river nodes PER FRAGMENT), quartering the pixels
                        // roughly halves the frame time; if it is CPU-bound, nothing moves.
                        // ⚠️ **AND IT HAS TO LEAVE FULLSCREEN TO DO THAT, WHICH IT DID NOT.**
                        // `mode` was `default_window_mode()` unconditionally, so the window
                        // always took the monitor's own video mode and `resolution` stayed
                        // what the comment calls it — the *windowed fallback*, never applied.
                        // The pixel count was therefore identical with and without the flag,
                        // and the A/B this comment promises answered "CPU-bound" whatever the
                        // frame was really doing. Same shape as the inert `MELD_GEAR_TIER`:
                        // an instrument that returns a confident number about nothing.
                        resolution: win_size().unwrap_or((1280, 800)).into(),
                        mode: if win_size().is_some() {
                            bevy::window::WindowMode::Windowed
                        } else {
                            default_window_mode()
                        },
                        // ⚠️ **`MELD_VSYNC=0` UNCAPS THE FRAME, AND WITHOUT IT NO RENDER
                        // MEASUREMENT HERE MEANS ANYTHING.** Bevy's default is `AutoVsync`,
                        // so `frame_time` reports the DISPLAY's 16.7 ms interval whenever the
                        // GPU finishes inside it — the renderer's actual cost is hidden under
                        // the wait, and every A/B comes back "no change" however much work is
                        // removed. Measured: 30x fewer pixels (`MELD_WIN`) and 15.5x fewer
                        // ground vertices (`MELD_GROUND_SUB`) BOTH read as no change, which
                        // is the clamp talking, not the frame. Uncap before concluding
                        // anything about where a frame goes; leave it capped to play.
                        present_mode: if std::env::var("MELD_VSYNC").is_ok_and(|v| v == "0") {
                            bevy::window::PresentMode::AutoNoVsync
                        } else {
                            bevy::window::PresentMode::AutoVsync
                        },
                        ..default()
                    }),
                    ..default()
                }),
        )
        // Size the GPU clustering index list before the first frame — see `ClusterCapacity`.
        .add_plugins(ClusterCapacity)
        .add_plugins((offscreen::Offscreen, world_view::plugin, phone_screen::plugin, phone_keys::plugin, phone_gpu::plugin))
        .add_plugins((hands::Hands, contraptions::plugin, echo_fx::plugin, props::plugin))
        // ⚠️ ONLY BUTTONS TAKE THE POINTER. UI picking otherwise treats every node as a solid
        // wall, so a transparent full-screen root — an overlay, the storm flash — swallows
        // every click meant for a button on another layer. With markers on, only what is
        // `Pickable` (every `Button`, below) is hit-tested, and nothing else gets in the way.
        .insert_resource(bevy::ui::picking_backend::UiPickingSettings { require_markers: true })
        .register_required_components::<Button, bevy::picking::Pickable>()
        .register_required_components::<Button, bevy::picking::hover::Hovered>()
        .register_required_components::<Button, Node>()
        .init_state::<Screen>()
        // The biome-blending ground material (see `GroundBiome`).
        // ⚠️ **`MELD_FPS=1` PRINTS FRAME TIME.** Reported from play as "the overworld chugs",
        // and this crate had no way to see a frame at all: every performance number in the repo
        // is SERVER-side (the tick, section generation), which says nothing about what the
        // renderer is doing. Behind a flag because `LogDiagnosticsPlugin` prints every second
        // and nobody wants that in a normal session.
        .add_plugins(MaterialPlugin::<GroundMat>::default())
        // Standing water that is a mesh: the maze's pools and Last City's sea. The open
        // ocean is painted by the ground shader instead — out there the depth is analytic.
        .add_plugins(MaterialPlugin::<world_render::WaterMat>::default())
        // The sky: a camera-anchored gradient dome with a sun in it, replacing a single
        // flat `ClearColor` that nothing could meaningfully reflect.
        .add_plugins(MaterialPlugin::<world_render::SkyDome>::default())
        // The battle's elemental VFX: one impact material for every element, and the
        // full-frame wash behind a party-wide blow (`battle_fx`).
        // The turn bar's fast rail paints its flame with a UI material — the bar is UI, and
        // a plain `Node` cannot ramp a gradient or add light (see `turn_order::FireTrail`).
        .add_plugins(bevy::ui_render::UiMaterialPlugin::<turn_order::FireTrail>::default())
        .add_plugins(bevy::ui_render::UiMaterialPlugin::<turn_order::StateFx>::default())
        .add_plugins(bevy::ui_render::UiMaterialPlugin::<goal_entrance::GoalEmblem>::default())
        .add_plugins(MaterialPlugin::<battle_rings::FeetRing>::default())
        .add_plugins(MaterialPlugin::<battle_rings::ResourceRing>::default())
        .add_plugins(MaterialPlugin::<threats::ThreatMat>::default())
        .add_plugins(MaterialPlugin::<ring_digits::RingDigitDecal>::default())
        .add_plugins(MaterialPlugin::<battle_radial::CommandWheel>::default())
        .add_plugins(particles)
        .add_plugins(MaterialPlugin::<battle_fx::AbilityFx>::default())
        .add_plugins(MaterialPlugin::<battle_fx::ScreenWash>::default())
        .add_plugins(MaterialPlugin::<portal_fx::RiftMat>::default())
        .add_plugins(MaterialPlugin::<boss_words::WordsMaterial>::default())
        .add_plugins(bevy::core_pipeline::fullscreen_material::FullscreenMaterialPlugin::<boss_scene::BossScene>::default())
        .add_plugins(bevy::core_pipeline::fullscreen_material::FullscreenMaterialPlugin::<ability_scene::AbilityScene>::default())
        .add_plugins((soft_focus::plugin, shine::plugin, shatter::plugin, finisher::plugin, living_light::plugin, elites::plugin, light_beams::plugin, delve_floor::plugin))
        // The corner map's ground. A map is a GRID, and it was being drawn as one
        // absolutely-positioned UI node per cell, respawned every frame.
        .add_plugins(bevy_ecs_tilemap::TilemapPlugin)
        // Daytime sky blue behind the diorama (the fog fades the ground into it).
        .insert_resource(ClearColor(Color::srgb(0.53, 0.72, 0.93)))
        // The two carried lanterns are the only shadow-casting point lights left, and each
        // is six cube faces over the whole scene every frame. A lamp with a 14-unit range
        // cannot use a 1024² face (Bevy's default); 512 keeps its silhouettes crisp at a
        // quarter of the shadow-pass fill.
        .insert_resource(bevy::light::PointLightShadowMap { size: 512 })
        .init_resource::<battle_fx::BattleFx>()
        .init_resource::<boss_words::BossWords>()
        .init_resource::<allfather::Shape>()
        .init_resource::<changing::Changing>()
        .init_resource::<worm::Rings>()
        .init_resource::<gloam::Gloom>()
        .init_resource::<ability_scene::Looks>()
        .init_resource::<world_fx::WorldFx>()
        .init_resource::<weather_fx::Lightning>()
        .init_resource::<battle_fx::StateFx>()
        .init_resource::<builder::BuildMode>()
        .init_resource::<hd2d::Look>()
        .init_resource::<hd2d::LookWatch>()
        .init_resource::<overworld::CamLift>()
        .init_resource::<minimap::MapView>()
        .insert_non_send(NetRes(net::start(server.base().unwrap_or_default())))
        .insert_resource(server)
        // Demo and autoplay are mutually exclusive; demo skips networking.
        // `?city` connects via the autoplay path but parks in the hub (see CityIdle).
        .insert_resource(Autoplay((autoplay_flag() || city_idle_flag()) && !demo_flag()))
        .init_resource::<turn_order::TurnBarView>()
        .insert_resource(CityIdle(city_idle_flag()))
        .insert_resource(Demo {
            on: demo_flag(),
            t: 0.0,
            started: false,
        })
        .init_resource::<Session>()
        .init_resource::<screens::Descent>()
        .insert_resource(Sky::opening(&crate::feel::WorldFeel::from_flags()))
        .init_resource::<Ashfall>()
        .init_resource::<DungeonSceneRes>()
        .init_resource::<floor_map::FloorMap>()
        .init_resource::<graves::Graves>()
        .init_resource::<deaths::Deaths>()
        .init_resource::<graves::Shades>()
        .init_resource::<delve_fog::FogOfWar>()
        .init_resource::<delve_walls::WallKit>()
        .init_resource::<delve_grime::GrimeKit>()
        .init_resource::<trapped_room::Kit>()
        .init_resource::<MoveClock>()
        .init_resource::<Predict>()
        .init_resource::<LoginFocus>()
        .init_resource::<LoginBg>()
        .init_resource::<BattleMenu>()
        .init_resource::<BattleCam>()
        .init_resource::<joining::Joining>()
        .add_systems(OnExit(Screen::Overworld), (joining::forget, despawn::<joining::NewcomerSays>))
        .init_resource::<arena_turn::Stood>()
        .init_resource::<growing::Growing>()
        .init_resource::<PartyView>()
        .init_resource::<quips::Quips>()
        .insert_resource(BattleFeel::from_flags())
        .insert_resource(crate::feel::WorldFeel::from_flags())
        .init_resource::<HitFx>()
        .init_resource::<AtbFlash>()
        .init_resource::<Overlay>()
        .init_resource::<OwInterp>()
        // One material per sprite rather than one per prop, so a forest BATCHES.
        .init_resource::<overworld::SpritePads>()
        .init_resource::<OverlayTab>()
        .init_resource::<MainMenu>()
        .init_resource::<EquipSelection>()
        .init_resource::<EquipPicker>()
        .init_resource::<InventoryData>()
        .init_resource::<RunGearData>()
        .init_resource::<goal_hud::XpGains>()
        .init_resource::<goal_hud::GoalClock>()
        .init_resource::<goal_entrance::Entrance>()
        .init_resource::<floor_fall::Unrest>()
        .init_resource::<ProgressData>()
        .init_resource::<AccountHeroNames>()
        .init_resource::<VanguardBoardData>()
        .init_resource::<WorldListData>()
        .init_resource::<HuntBoardData>()
        .init_resource::<library::BestiaryData>()
        .init_resource::<BountyData>()
        .init_resource::<ShopData>()
        .init_resource::<Notice>()
        .init_resource::<spectate::Watching>()
        .add_systems(Update, (spectate::look_away, spectate::render_watching))
        .init_resource::<CraftData>()
        .init_resource::<ShopSelling>()
        .init_resource::<CounterPick>()
        .init_resource::<delve_shop::CounterState>()
        .init_resource::<overworld::HurtWash>()
        .init_resource::<ExploredMap>()
        .init_resource::<StationUi>()
        .init_resource::<smithy::Work>()
        .init_resource::<Overworld>()
        .init_resource::<RunBackpack>()
        .init_resource::<RunStats>()
        .init_resource::<ShiftTell>()
        .init_resource::<WorldPath>()
        .init_resource::<WorldWeb>()
        .init_resource::<Terrain>()
        .init_resource::<PartyRoster>()
        .init_resource::<PerksRes>()
        .init_resource::<LevelUpQueue>()
        .init_resource::<status_row::StatusRows>()
        .init_resource::<UnlocksRes>()
        .init_resource::<Tutorial>()
        .init_resource::<TutorialRun>()
        .init_resource::<delve_coach::DelveCoach>()
        .init_resource::<tutorial_predive::TutorialPreDive>()
        .init_resource::<LoadoutData>()
        .init_resource::<WorldFrame>()
        .init_resource::<HeroRename>()
        .init_resource::<HarvestPops>()
        .init_resource::<Steer>()
        .init_resource::<TapTarget>()
        .init_resource::<Joystick>()
        .init_resource::<BattleData>()
        .init_resource::<BattleTarget>()
        .init_resource::<EndInfo>()
        .init_resource::<ending::EndingClock>()
        .init_resource::<CityUi>()
        .init_resource::<LobbyData>()
        .init_resource::<conditions::Slider>()
        // A window resize must not exit the game — see `render_error_policy`.
        .insert_resource(bevy::render::error_handler::RenderErrorHandler(render_error_policy))
        .init_resource::<LootReport>()
        .init_resource::<battle::BattleOpening>()
        .init_resource::<garden_first::PlayItAgain>()
        .add_systems(
            Startup,
            ((setup, glass::load_skins), load_ui_font, apply_class_flag, mock_battle_setup, (mock_overlay_setup, mocks::mock_screen_setup).chain(), (world_render::raise_outdoors, wild_trees::sow), (wild::setup, (wild::sow, ambient::setup_ambient)).chain(), music::setup_music, (minimap::setup, minimap::lay_tiles).chain(), battle_fx::init_hit_sparks, world_fx::init_shift_dust, (weather_fx::init_weather_fx, downpour::hang_the_clouds), world_fx::init_payout_fx, world_fx::init_extract_fx, world_fx::init_levelup_fx, battle_fx::init_state_fx, ring_digits::load_digit_atlas, (portal_fx::setup, stray::setup)),
        )
        .init_resource::<warm::Waiting>()
        .add_systems(PostStartup, warm::fill)
        .add_systems(
            PostUpdate,
            warm::run
                .run_if(warm::unfinished)
                .before(bevy::transform::TransformSystems::Propagate),
        )
        // run in every state: net pump, demo autopilot, the HD-2D file channel
        // (hot-reload look params + honour screenshot requests), cloud drift, and
        // the day/night + weather sky.
        .add_systems(
            Update,
            (
                pump_net,
                demo_driver,
                hd2d_remote,
                hd2d::billboard_shadow_policy,
                world_render::anchor_sky_dome,
                ground_tiles::stack_ground_tiles,
                (
                    drift_clouds,
                    wild::cover_the_ground,
                    wild::raise,
                    drive_ashfall,
                    anchor_backdrop,
                    anchor_sky_fx,
                    drive_rain,
                )
                    .run_if(world_render::above_ground),
                follow_world_ground,
                update_ground_biome_rings,
                advance_sky,
                apply_sky,
                animate_water.run_if(any_with_component::<MeshMaterial3d<world_render::WaterMat>>),
                // Background music: swap the looping track when the screen changes.
                music::update_music,
                // Player characters carry their own light at night (overworld +
                // battle) so the game stays readable in the dark.
                illuminate_players.after(sync_battle_actors),
                minimap::gate_minimap_camera,
            ),
        )
        // Join
        .add_systems(OnEnter(Screen::Join), (join_ui, fetch_join_board))
        .add_systems(OnExit(Screen::Join), (despawn::<JoinRoot>, login_bg_unload))
        .add_systems(
            Update,
            (
                join_field_click,
                join_input,
                join_server,
                join_login_refresh,
                join_board_refresh,
                login_bg_play,
                login_bg_fit,
            )
                .run_if(in_state(Screen::Join)),
        )
        // City — The Last City (persistent hub): a walkable HD-2D plaza, reusing the overworld camera/avatar/animation machinery.
        // Each state ENTRY purges the actor kinds that don't belong to it, so a sprite
        // can never stick across a transition: `WorldEntity` lives only in Overworld,
        // `BattleActor` only in Battle, `CityScene` only in City. (OnExit handlers do
        // this too, but a deferred spawn on the transition frame can slip past them —
        // enforcing it on entry as well makes a stuck/double sprite impossible.)
        .add_systems(
            OnEnter(Screen::City),
            (
                garden_first::the_replay_is_over,
                city::city_frame_camera,
                city_hud,
                city_scene,
                town::raise,
                trees::raise,
                despawn::<BattleActor>,
                despawn::<WorldEntity>,
                despawn::<PartyFollower>,
            ),
        )
        .add_systems(
            OnExit(Screen::City),
            (
                despawn::<CityRoot>,
                despawn::<CityScene>,
                despawn::<tutorial_predive::TutorialPreDiveRoot>,
                despawn::<delve_air::Mote>,
                tutorial::put_the_town_tour_away,
                (smithy::put_it_down, despawn::<smithy::SmithyRoot>),
            ),
        )
        .add_systems(
            Update,
            (
                city_move,
                city_interact,
                city_camera,
                city::seed_party_from_account,
                city::prompt_party_if_unset,
                (yard_panel::party_panel, yard_panel::fill_party_panel).chain(),
                (
                    city::party_panel_buttons,
                    city::loadout_buttons,
                    // Before the hero's name field, whose Enter would otherwise be read here
                    // too, as this one's.
                    city::loadout_name_input.before(city::yard_rename_input),
                    city::loadout_name_caret,
                ),
                city::yard_rename_input,
                (
                    city::render_travel_column,
                    city::travel_click,
                    city::travel_keys,
                    city::render_counter_panel,
                    city::keep_row_in_view,
                    city::counter_click,
                    city::counter_keys,
                    city::render_district_nameplates,
                ),
                city_input,
                (smithy::work_the_piece, smithy::draw_the_work, smithy::move_the_marks).chain(),
                (city_action_buttons, city::open_town_gear, city::show_corner_menu, menu::keep_town_party.after(city::seed_party_from_account)),
                render_city,
                (town::live, town::dress_the_garden, town::thin_the_crystal, trees::live),
                hd2d::animate_chars,
                hd2d::place_billboards,
                hd2d::billboard.in_set(hd2d::BillboardSet),
            )
                .run_if(in_state(Screen::City)),
        )
        .add_systems(Update, (city::stroll_city_folk, city::dress_the_avatar, (drill_yard::train, drill_yard::fade_bursts), ((garden_first::card, garden_first::play_it_again).chain(), conditions::card).before(city_input)).run_if(in_state(Screen::City)))
        .add_systems(
            Update,
            (group::render_group_card, group::answer_an_invitation).run_if(in_state(Screen::City)),
        )
        .add_systems(
            Update,
            (group::bring_who_was_mustered, group::group_card_click)
                .run_if(|at: Res<State<Screen>>| matches!(at.get(), Screen::City | Screen::Lobby)),
        )
        .add_systems(
            Update,
            city::send_a_new_account_down_the_first_delve.run_if(in_state(Screen::City)),
        )
        // Onboarding: the town welcome tour. A separate call rather than folded into
        // the City tuple above, which is already at Bevy's practical flat-tuple ceiling.
        .add_systems(
            Update,
            (
                tutorial::render_town_tour.after(city::send_a_new_account_down_the_first_delve),
                tutorial::tour_buttons,
                tutorial::tour_keyboard,
                tutorial::tour_checkbox_click,
            )
                .run_if(in_state(Screen::City)),
        )
        // Onboarding: the [T]-dive's own pre-dive welcome + 4-class picker.
        .add_systems(
            Update,
            (tutorial_predive::render_tutorial_predive, tutorial_predive::tutorial_predive_buttons)
                .run_if(in_state(Screen::City)),
        )
        // Lobby (co-op)
        .add_systems(OnEnter(Screen::Descending), (screens::descending_ui, delve_fog::forget, floor_map::forget))
        .add_systems(OnExit(Screen::Descending), despawn::<screens::DescendRoot>)
        .add_systems(
            Update,
            screens::render_descending.run_if(in_state(Screen::Descending)),
        )
        .add_systems(OnEnter(Screen::Lobby), lobby_ui)
        .add_systems(OnExit(Screen::Lobby), (despawn::<LobbyRoot>, login_bg_unload))
        .add_systems(
            Update,
            (lobby_input, lobby_buttons, conditions::lobby_slider, render_lobby, login_bg_play, login_bg_fit).run_if(in_state(Screen::Lobby)),
        )
        // Overworld
        //
        // Start every overworld visit from a clean slate: purge `BattleActor`,
        // `CityScene`, AND `WorldEntity` on entry, then let `sync_overworld_sprites`
        // rebuild the avatars from the live snapshot on the same frame. This is the
        // definitive fix for the "double sprite" — a second avatar for the local hero
        // that stops receiving position/facing updates and stands frozen facing south
        // (a fresh `CharSprite`'s default). It appeared after a battle/zone change when
        // a stale avatar (or a `sync_battle_actors` spawn racing past `OnExit(Battle)`)
        // survived the transition and overlapped the live one. Rebuilding on entry
        // guarantees exactly one avatar per entity regardless of any transition race.
        .add_systems(
            OnEnter(Screen::Overworld),
            (
                overworld_ui,
                overworld::spawn_blind_mask,
                overworld::spawn_hurt_flash,
                despawn::<BattleActor>,
                despawn::<CityScene>,
                despawn::<WorldEntity>,
                despawn::<PartyFollower>,
                // Re-entering the overworld (e.g. after a dungeon boss battle) wipes
                // decor via OnExit; if we're still inside a dungeon the server won't
                // resend the (unchanged) scene, so force the enclosure to rebuild.
                |mut s: ResMut<world_render::DungeonSceneRes>| s.dirty = true,
            ),
        )
        .add_systems(
            OnExit(Screen::Overworld),
            (
                (despawn::<OverworldRoot>, smithy::put_it_down, despawn::<smithy::SmithyRoot>),
                (despawn::<goal_hud::GoalLineRoot>, despawn::<goal_hud::FloorGoalRoot>, despawn::<goal_hud::PartyStripRoot>),
                despawn::<delve_shop::DelveShopRoot>,
                despawn::<inn::NightRoot>,
                despawn::<OverlayRoot>,
                despawn::<WorldEntity>,
                despawn::<PartyFollower>,
                despawn::<PathTrail>,
                despawn::<WorldWall>,
                despawn::<world_render::DungeonDecor>,
                (
                    despawn::<delve_fog::FogPlane>,
                    despawn::<delve_walls::Torch>,
                    despawn::<delve_walls::TorchLight>,
                    despawn::<delve_air::Mote>,
                    despawn::<delve_grime::FloorGrime>,
                    despawn::<delve_floor::Ground3d>,
                    despawn::<trapped_room::Rigged>,
                    despawn::<floor_fall::Masonry>,
                ),
                despawn::<ChestEntity>,
                despawn::<LootReportRoot>,
                despawn::<overworld::HurtFlash>,
                // The guided-dive walkthrough's own UI is only ever managed by
                // systems gated to Overworld — despawn explicitly on the way out
                // (to Battle, or back to the City/Ended screens) rather than
                // leaving an orphaned card no longer-running system will clear.
                despawn::<tutorial::TutorialCaptionRoot>,
                despawn::<tutorial::TutorialExplainRoot>,
                despawn::<tutorial::ChestExplainRoot>,
                despawn::<tutorial::EquippedCardRoot>,
                despawn::<tutorial::ExitTutorialRoot>,
                (
                    despawn::<delve_coach::CoachRoot>,
                    despawn::<delve_coach::StairAskRoot>,
                    despawn::<goal_hud::SalveRoot>,
                    menu::close_menu,
                ),
            ),
        )
        .add_systems(
            Update,
            (
                overlay_input.before(menu::MenuKeys),
                overworld_input,
                (overworld_click_menu, psyker_hold_click),
                overworld_camera_control,
                gather_steer,
                emit_move,
                face_where_you_steer,
                joystick_visual,
                touch_action_buttons,
                (action_hud_tap, action_hud_boon_tap, action_hud_watch_tap),
                // Paired: the reconciler spawns billboards on a fallback height and the
                // second system re-grounds each on its own art once loaded.
                (sync_overworld_sprites, overworld::ground_billboards_on_their_art, wild_trees::plant.after(sync_overworld_sprites), wild_trees::live),
                // Dotted trail overlays retired — the terrain itself will convey routes
                // once the continuous heightmap lands (natural valleys/ridges, DQ3-style).
                // (draw_path_trail, draw_web_trail)
                world_render::manage_dungeon_scene,
                hd2d::animate_chars,
                hd2d_follow,
                hd2d::place_billboards,
                hd2d::billboard.in_set(hd2d::BillboardSet),
                // The grass leans on top of the yaw `hd2d::billboard` writes.
                ambient::update_ambient_scatter.after(hd2d::BillboardSet),
                (update_overworld_hud, update_run_stats, update_action_hud),
                render_overlay,
            )
                .run_if(in_state(Screen::Overworld)),
        )
        // In a fight too: the clock runs on, and the floor goes on falling.
        .add_systems(
            Update,
            (goal_hud::wind_goal_clock, floor_fall::feel, goal_entrance::announce, goal_entrance::act_out)
                .chain()
                .before(hd2d_follow)
                .before(battle::battle_camera),
        )
        // What to aim for next, and each hero's level. Its own call: the set above is
        // at Bevy's tuple limit.
        .add_systems(
            Update,
            (
                goal_hud::render_goal_line,
                goal_hud::render_floor_goal.after(goal_entrance::act_out),
                goal_hud::render_party_strip,
                goal_hud::drink_a_salve,
                delve_shop::open_for_capture,
                delve_shop::delve_shop_input,
                delve_shop::render_delve_shop.after(delve_shop::delve_shop_input),
                inn::a_night_at_the_inn.after(delve_shop::delve_shop_input),
            )
                .run_if(in_state(Screen::Overworld)),
        )
        // Onboarding: the first-dive briefing.
        .add_systems(Update, tutorial::first_run_popup)
        // Onboarding: the [T]-dive step-by-step walkthrough. The caption card is
        // Overworld-only — once a fight actually starts, the highlighted Attack
        // tile in the command menu is the coaching, and the caption would only
        // be noise sitting over the battle UI.
        .add_systems(
            Update,
            tutorial::render_tutorial_caption.run_if(in_state(Screen::Overworld)),
        )
        // The first delve: its lessons, its first fight's explainer, and its stairs.
        .add_systems(
            Update,
            (delve_coach::close_the_lesson, delve_coach::coach_the_delve, delve_coach::say_the_lesson, delve_coach::stair_ask_card).chain().run_if(in_state(Screen::Overworld)),
        )
        .add_systems(OnEnter(Screen::Battle), delve_coach::explain_the_first_fight)
        .add_systems(OnExit(Screen::Battle), (delve_coach::put_the_explainer_away, guide::put_the_fight_lesson_away))
        .add_systems(
            Update,
            (guide::teach_in_the_fight.after(validate_active).before(menu_keyboard), guide::fight_lesson_card)
                .chain()
                .run_if(in_state(Screen::Battle)),
        )
        .add_systems(Update, (delve_coach::hold_the_fight_while_reading, delve_coach::save_the_lessons))
        .add_systems(Update, delve_coach::what_next_card.run_if(in_state(Screen::Ended)))
        // Not gated by screen: a fight starting is one of the ways the Equip step ends.
        .add_systems(Update, tutorial::finish_equip_step)
        .add_systems(Update, tutorial::follow_tutorial_fight)
        // After every Update system's commands have landed, so it marks the buttons the
        // menu has just rebuilt rather than the ones it is about to replace.
        // Both edges are needed: layering is not part of Bevy's Prepare..Layout chain, so
        // ordering against Prepare alone can still leave a new arrow drawn under the menu.
        .add_systems(
            PostUpdate,
            tutorial::guide_equip
                .before(bevy::ui::UiSystems::Prepare)
                .before(bevy::ui::UiSystems::Stack),
        )
        // After every system that shows scenery has had its say (DG-11).
        .add_systems(
            PostUpdate,
            world_render::delve_hides_the_outdoors
                .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
        )
        .add_systems(Update, world_render::delve_floor_and_shadows)
        .add_systems(
            Update,
            (
                world_render::clear_outdoors.run_if(not(world_render::above_ground)),
                (world_render::raise_outdoors, wild::sow, ambient::setup_ambient, minimap::lay_tiles)
                    .run_if(world_render::outdoors_missing)
                    .before(wild::cover_the_ground),
            ),
        )
        .add_systems(
            PostUpdate,
            (size_delve_figures, graves::haunt_the_line.run_if(in_state(Screen::Overworld)))
                .before(bevy::transform::TransformSystems::Propagate)
                .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
        )
        .add_systems(
            PostUpdate,
            graves::tend_graves
                .before(bevy::transform::TransformSystems::Propagate)
                .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
                .run_if(in_state(Screen::Battle)),
        )
        // The Shift's debris. Ungated by screen on purpose: a landing can arrive while the
        // party is in a fight or a dungeon, and an emitter that was never spawned because
        // the queue was drained on the wrong screen is a Shift that happened to nobody.
        .add_systems(
            Update,
            (
                world_fx::spawn_shift_dust,
                world_fx::spawn_payout_motes,
                world_fx::drive_extract_plume,
                world_fx::spawn_levelup_burst,
                world_fx::advance_shift_dust,
                (mocks::mock_shift, mocks::mock_ghosts),
                (weather_fx::drive_weather_fx, downpour::let_it_rain),
                weather_fx::drive_firefly_lamps,
                weather_fx::drive_lightning,
            ),
        )
        .add_systems(Update, learn_party_classes)
        .add_systems(
            Update,
            (
                tutorial::dungeon_explain_card,
                tutorial::chest_explain_card,
                tutorial::equipped_card,
                tutorial::render_exit_tutorial_button,
                tutorial::exit_tutorial_click,
            )
                .run_if(in_state(Screen::Overworld)),
        )
        .add_systems(
            Update,
            (
                (gear_click.after(menu::MenuKeys), gear_row_click, city::keep_row_in_view),
                formation_click,
                main_menu_input.in_set(menu::MenuKeys),
                withdraw_click,
                render_loot_report,
                mocks::mock_tally_setup,
                menu::render_main_menu,
                main_menu_click,
                use_item_click,
                // The Map column's two explicit choices, grouped so this tuple stays
                // inside Bevy's per-call system-tuple arity limit.
                (
                    return_to_town_click,
                    build_station_click,
                    menu::build_structure_click,
                    // BD-9 builder mode: the armed tool's own input and its ghost. Beside
                    // the row that arms it, so "click the row, then aim" is one place.
                    builder::builder_input,
                    builder::draw_ghosts,
                    menu::equip_best_click,
                ),
                build_world_walls,
                sync_chests,
                // Grouped: Bevy's system tuples cap at 20 elements.
                (glow_practice_nodes, update_reach_halo),
                // Overworld class perks ("party sense").
                update_explorer_lamp,
                (update_mob_nameplates, read_a_plate).chain(),
                (
                    minimap::track_map_view,
                    minimap::repaint.run_if(world_render::above_ground),
                    update_minimap,
                    update_minimap_distance,
                    floor_map::update,
                    (
                        delve_fog::draw,
                        delve_walls::raise_walls,
                        delve_walls::mind_pieces,
                        delve_walls::burn_torches,
                        delve_air::drift_motes,
                        delve_grime::litter,
                        trapped_room::lie,
                    )
                        .chain(),
                    portal_fx::drive,
                ),
                (remember_explored, station_input, (smithy::work_the_piece, smithy::draw_the_work, smithy::move_the_marks).chain()),
                overworld::update_blind_mask,
                overworld::update_hurt_flash,
            )
                .run_if(in_state(Screen::Overworld)),
        )
        // Equip tab picker screen — a third group (rather than growing the
        // tuple above further) to stay within Bevy's per-call system-tuple
        // arity limit.
        .add_systems(
            Update,
            (
                category_button_click,
                picker_unequip_click,
                picker_back_click,
            )
                .run_if(in_state(Screen::Overworld)),
        )
        // Optional "show the whole party" entourage that trails the lead avatar.
        .add_systems(
            Update,
            (
                toggle_party_view,
                joining::come_along.before(sync_party_followers),
                sync_party_followers,
                joining::speak.after(sync_party_followers),
                cull_stray_avatars,
            )
                .run_if(in_state(Screen::Overworld)),
        )
        // The storage chest (Vault-Deep) reuses the same tabbed inventory
        // overlay as the Overworld — City and Overworld are mutually exclusive
        // states, so registering these systems again here is safe (never both
        // active at once).
        //
        // `render_main_menu` and its input HAVE to be here too. `render_overlay`'s Inventory
        // arm is empty — the three-column cascade moved into `menu.rs` — so with only
        // `render_overlay` registered, pressing [V] at the Vault-Deep set `overlay.kind` and
        // drew absolutely nothing. The vault looked like it would not open.
        .add_systems(
            Update,
            (
                overlay_input.before(menu::MenuKeys),
                render_overlay,
                menu::render_main_menu,
                main_menu_input.in_set(menu::MenuKeys),
                main_menu_click,
                menu::equip_best_click,
                (gear_click.after(menu::MenuKeys), gear_row_click),
                formation_click,
                withdraw_click,
                category_button_click,
                picker_unequip_click,
                picker_back_click,
            )
                .run_if(in_state(Screen::City)),
        )
        // Battle
        .add_systems(
            OnEnter(Screen::Battle),
            (
                clear_overworld_sprites,
                hide_field_decor,
                despawn::<PartyFollower>,
                enter_battle,
                swallow_the_key_you_walked_in_on,
            ),
        )
        .add_systems(
            OnExit(Screen::Battle),
            (
                (
                    despawn::<BattleScene>,
                    despawn::<flood::Flood>,
                    despawn::<delve_arena::Arena>,
                    despawn::<delve_floor::Ground3d>,
                    despawn::<delve_air::Mote>,
                    despawn::<floor_fall::Masonry>,
                    despawn::<trapped_room::Rigged>,
                    despawn::<trapped_room::Warning>,
                    despawn::<graves::Grave>,
                    (despawn::<deaths::DeathPart>, deaths::forget_deaths, growing::forget_growing),
                ),
                despawn::<CommandWindow>,
                despawn::<battle_radial::RadialMenu>,
                despawn::<battle_radial::CommandWheelDisc>,
                despawn::<tactics_panel::TacticsPanelRoot>,
                despawn::<HitFxRoot>,
                (despawn::<boss_reads::BossRead>, despawn::<overworld::PlateSign>),
                despawn::<BattleActor>,
                (despawn::<StatusIconLayer>, despawn::<status_row::BadgeSign>, status_row::forget_status_rows, arena_turn::forget),
                (despawn::<BattleIntroRoot>, despawn::<guide::FightLessonRoot>),
                // The elemental VFX (`battle_fx`): the bursts and the camera-locked wash
                // quad go with the marker; `reset_battle_fx` clears the QUEUE, which the
                // marker cannot reach — a cast queued on the frame the fight ended would
                // otherwise be the first thing the next fight drew.
                despawn::<battle_fx::BattleFxRoot>,
                battle_fx::reset_battle_fx,
                // The opening card, for the same reason `reset_battle_fx` exists: the
                // marker goes with the despawn, but a `kind` still set would re-announce
                // this fight's ambush over the NEXT fight's bell — `battle.started`
                // raises it before `OnEnter(Screen::Battle)` runs.
                despawn::<battle::OpeningCardRoot>,
                battle::reset_battle_opening,
                // The charging line, and the eased gauges behind it — the same argument as
                // `reset_battle_opening`: the marker goes with the despawn, but positions
                // left in the resource would open the next fight sliding home from this
                // one's.
                despawn::<turn_order::TurnOrderBar>,
                turn_order::reset_turn_bar,
            ),
        )
        .add_systems(
            Update,
            (
                validate_active,
                auto_fire_queued,
                (menu_keyboard, tactics_panel::fight_keys).chain(),
                menu_click,
                party_select_click,
                rebuild_command_menu,
                style_command_menu,
                render_ring_labels,
                advance_hit_fx,
                advance_atb_flash,
                render_hit_fx,
                // HD-2D arena: 3D combatant sprites + battle camera, framed by the UI.
                // Nested so the battle system tuple stays under Bevy's 20-arg cap.
                (
                    // A felled body LEAVES rather than popping: marked before the roster
                    // is recomputed (or the rebuild tears it down on the frame it fell),
                    // then taken apart (`deaths`). Grouped as one element to
                    // stay under Bevy's 20-arg tuple cap, like the nesting above.
                    (
                        (deaths::mock_deaths, deaths::mark_dying).chain().after(pump_net).before(sync_battle_actors),
                        deaths::come_apart
                            .after(sync_battle_actors)
                            .before(battle_camera)
                            .before(hd2d::BillboardSet),
                        battle_fx::spawn_hit_sparks,
                    ),
                    (
                        arena_turn::mock_turn.before(sync_battle_actors),
                        sync_battle_actors,
                        arena_turn::walk_to_places.after(sync_battle_actors).before(hd2d::BillboardSet),
                        arena_turn::turn_the_view.after(sync_battle_actors).before(battle_camera),
                    ),
                    battle_click_target,
                    highlight_target,
                    highlight_active_turn,
                    drive_battle_action_clips,
                    // After the roster, or bodies stand unlit and misfacing for a frame on roster changes.
                    drive_battle_facing.after(sync_battle_actors),
                    (hd2d::place_billboards, animate_battle_actors).chain().after(sync_battle_actors),
                    battle_zoom_input,
                    battle_camera,
                    hd2d::animate_chars.after(sync_battle_actors),
                    hd2d::billboard.in_set(hd2d::BillboardSet).after(sync_battle_actors),
                    (status_row::mock_ails, status_row::move_status_rows, status_row::draw_status_rows, status_row::read_a_badge)
                        .chain()
                        .after(battle_camera)
                        .after(sync_battle_actors)
                        .before(render_hit_fx),
                    (boss_reads::show_boss_reads, read_a_plate).chain().after(battle_camera).after(sync_battle_actors),
                    update_condition_rims,
                    // The fight's own results screen — drawn here, over the battle
                    // it belongs to, and it is what returns you to the overworld.
                    (equip_now, render_loot_report).chain().run_if(deaths::all_at_rest),
                    // …and how it OPENED, at the other end of the same fight.
                    render_opening_card,
                    render_watch_banner,
                    watch_keyboard,
                    mocks::mock_tally_setup,
                ),
            )
                .run_if(in_state(Screen::Battle)),
        )
        .add_systems(
            Update,
            (delve_arena::raise, delve_arena::live, trapped_room::fill_arena, trapped_room::close_in, trapped_room::warn)
                .chain()
                .before(hd2d::BillboardSet)
                .after(battle_camera)
                .run_if(in_state(Screen::Battle)),
        )
        .add_systems(Update, delve_walls::turn_wheels)
        .add_systems(
            Update,
            floor_fall::bring_down
                .after(hd2d_follow)
                .after(battle_camera)
                .after(delve_arena::raise)
                .after(delve_grime::litter)
                .run_if(|s: Res<State<Screen>>| matches!(s.get(), Screen::Overworld | Screen::Battle)),
        )
        // The battle's elemental VFX (`battle_fx`). Its own call rather than folded into
        // the tuple above, which is already nested once to stay under Bevy's arity cap —
        // adding four more systems in there overflows the inner tuple and the error it
        // produces names `IntoObserverSystem`, which says nothing about arity at all.
        .add_systems(
            Update,
            (
                battle_fx::spawn_ability_fx,
                battle_fx::spawn_state_fx,
                battle_fx::advance_death_bursts,
                battle_fx::advance_ability_fx,
                battle_fx::advance_screen_wash,
                battle_fx::react_to_conditions,
                mocks::mock_battle_fx,
                mocks::mock_states,
                mocks::mock_battle_opening,
                mocks::mock_turn_recoil,
                mocks::mock_room,
                (mocks::mock_ring_liquid, mocks::mock_split),
                mocks::mock_resource,
                mocks::mock_fading.before(battle_rings::drive_rings),
            )
                .run_if(in_state(Screen::Battle)),
        )
        // After the camera: the words are placed against on-screen bodies.
        .add_systems(
            Update,
            (
                mocks::mock_boss_words,
                trial_feed::feed_boss_words,
                boss_words::tend_bodies,
                allfather::wear_his_shape,
                allfather::walk_them_home,
                (changing::wear_the_look, changing::grow_what_it_left, changing::shed_tears, gloam::tend_shades, gloam::gather_the_dark, choir::conduct, cinders::burn, bolted::run, sprouting::run, dining::set_the_table, dining::hand_round_the_bill, brought_back::stand_behind_him),
                (burial::light_the_graves, burial::tie_the_ghosts, burial::go_to_ground, mane::fill_the_mane, (flood::raise_the_water, diving::float_and_sink)),
                boss_words::drive_boss_words,
                boss_scene::drive_boss_scene,
                mocks::mock_ability,
                ability_scene::drive_ability_scene,
                ability_scene::drive_ability_name,
            )
                .chain()
                .after(battle_camera)
                .after(animate_battle_actors)
                .after(hd2d::BillboardSet)
                .run_if(in_state(Screen::Battle)),
        )
        .add_systems(
            OnExit(Screen::Battle),
            (despawn::<boss_words::WordsPage>, boss_words::reset_boss_words, boss_scene::clear_boss_scene),
        )
        .add_systems(
            OnExit(Screen::Battle),
            (despawn::<ability_scene::NamePage>, ability_scene::clear_ability_scene),
        )
        .add_systems(Update, stray::follow_me)
        .add_systems(
            Update,
            (boss_scene::warm_boss_scene, ability_scene::warm_ability_scene).run_if(in_state(Screen::Join)),
        )
        .add_systems(OnExit(Screen::Join), (boss_scene::clear_boss_scene, ability_scene::clear_ability_scene))
        // The orders arced around the acting hero (`battle_radial`). Its own call for the same
        // reason `battle_fx` and `turn_order` have one: the Battle tuple above is already
        // nested once to stay under Bevy's arity cap, and overflowing it produces a wall of
        // type error that says nothing at all about arity.
        .add_systems(
            Update,
            (
                battle_radial::rebuild_radial_menu,
                battle_radial::drive_command_wheel,
                battle_radial::follow_radial_menu,
                tactics_panel::draw_in_the_fight,
                battle_radial::style_radial,
                // The `MELD_AIM` fixture: its own entry for the same arity reason, and here
                // rather than at startup because the menu it opens is reset on the way in.
                mock_aim,
            )
                .run_if(in_state(Screen::Battle)),
        )
        // The charging line across the top of the fight (`turn_order`). Its own call for
        // the same reason `battle_fx` has one: the Battle tuple above is already nested
        // once to stay under Bevy's arity cap, and overflowing it produces an error that
        // names `IntoObserverSystem` and says nothing at all about arity.
        .add_systems(
            Update,
            (
                turn_order::rebuild_turn_bar,
                turn_order::animate_turn_bar,
                turn_order::tint_fading_faces,
                battle_rings::drive_rings,
                battle_rings::drive_resource_rings,
                // The HP number, printed onto the tube as forward decals — see
                // `ring_digits`. World-space, so unlike the screen-space text it replaces it
                // does not have to be rebuilt every time the camera moves.
                ring_digits::place_ring_digits,
                // ⚠️ ONE system, registered once per hoop lying at a body's feet. See
                // `battle_rings::AtTheFeetOf`: a ring that is not driven is a ring that stays
                // behind when the hero lunges, and that has already shipped once.
                battle_rings::ring_follows_body::<battle_rings::CombatantRing>,
                battle_rings::ring_follows_body::<battle_rings::ResourceRingOf>,
            )
                // The rings face the camera, and a fight entered from the map moves it.
                .after(battle_camera)
                .run_if(in_state(Screen::Battle)),
        )
        .add_systems(
            Update,
            (
                turn_preview::tick_windups.before(turn_order::animate_turn_bar),
                turn_preview::drive_preview.after(turn_order::animate_turn_bar),
                (threats::drive_threats, threats::mark_the_hunted, threats::drive_worn_plates),
                (growing::watch_growing, growing::draw_growing).chain().after(animate_battle_actors).after(hd2d::BillboardSet),
            )
                .run_if(in_state(Screen::Battle)),
        )
        // Onboarding: the guided [T]-dive's first-fight command-menu walkthrough.
        // A separate call rather than folded into the Battle tuple above, which is
        // already nested once to stay under Bevy's arity cap.
        .add_systems(
            Update,
            (battle_intro_card, battle_intro_buttons, battle_intro_keyboard.after(menu_keyboard))
                .run_if(in_state(Screen::Battle)),
        )
        // Ended — the extract/death summary. Clean any lingering world/battle actors
        // off it on entry, and (crucially) despawn the summary UI on EXIT: without
        // this the `EndedRoot` text was never removed, so it stayed on screen after
        // returning to The Last City and a second extraction stacked a duplicate on top.
        .add_systems(
            OnEnter(Screen::Ended),
            (
                (ended_ui, ending::ending_ui),
                delve_coach::forget_the_stair,
                despawn::<BattleActor>,
                despawn::<WorldEntity>,
                despawn::<CityScene>,
                despawn::<PartyFollower>,
            ),
        )
        .add_systems(OnExit(Screen::Ended), (despawn::<EndedRoot>, login_bg_unload, delve_coach::put_the_summary_away))
        // After the cards have asked for the way out, and before it is taken.
        .add_systems(PostUpdate, ending::after_the_cards)
        .add_systems(
            Update,
            ending::run_the_clock.run_if(in_state(Screen::Ended).and_then(ending::is_the_ending)),
        )
        // Before the banner reads the same key: dismissing it must not leave the summary too.
        .add_systems(
            Update,
            (ended_input.before(unlock_banner), ended_buttons, login_bg_play, login_bg_fit)
                .run_if(in_state(Screen::Ended)),
        )
        // EVERY chip lights under the cursor, on every screen, from one system. Not gated
        // on a state: a chip is a chip wherever it is spawned, and the reason the town
        // counters read as dead was precisely that hover had been solved per-screen and
        // the city was never one of the screens. See `glass::ChipBase`.
        .add_systems(Update, glass::repaint_hovered_chips)
        .add_systems(PostUpdate, glass::set_in_pixels.before(bevy::ui::UiSystems::Content))
        // …and every long list scrolls, from one system, for exactly the same reason. A node
        // that can scroll gets scrolling the day it is spawned rather than the day somebody
        // wires it per screen — which is how every list in town came to be clipped at the
        // panel edge with no way to reach the rest. See `glass::scroll_hovered`.
        .add_systems(Update, glass::scroll_hovered)
        .add_plugins(sound::SoundPlugin)
        .add_plugins((chat::plugin, guild_house::plugin, guild_flags::plugin))
        .add_plugins(wardrobe::WardrobePlugin)
        .add_plugins(tactics_panel::TacticsPlugin)
        .add_plugins(announce_plugin)
        .add_systems(First, perf::begin.run_if(fps_on))
        .add_systems(Last, perf::log_frames.run_if(fps_on))
        .run();
}

// ------------------------------------------------------------- announces ---

/// The level-up stat screen and the CL-1 unlock banner, and the states they may
/// be seen on.
///
/// Registered only under `Screen::Overworld`, the node they spawn outlives the
/// state change (nothing despawns it on exit) while the system that reads
/// [Space] stops running. So the banner you earn by DYING — the Resonant, the
/// first unlock most accounts ever see — rode Ended into The Last City and sat
/// over the plaza forever, deaf to every key. A screen that must be dismissed
/// runs wherever it can be seen, and is torn down on entering a state that does
/// not draw it. `current` survives that teardown, so a banner interrupted by a
/// fight is re-shown afterwards rather than swallowed.
///
/// ⚠️ **THE TWO NO LONGER SHARE A GUEST LIST, AND THE DIFFERENCE IS WHOSE NEWS IT IS.**
/// A level-up is the last beat of the FIGHT that earned it, so it plays on the battle
/// screen — beside the tally, before the walk out ([`LevelUpQueue::gate_return`]). A
/// class unlock is ACCOUNT news that merely happened to land during a fight, and a modal
/// "you may now field a Resonant" over a corpse-strewn arena is an interruption rather
/// than a reward; it waits for the overworld, where a `current` survives the battle's
/// teardown and is re-shown.
fn announce_plugin(app: &mut App) {
    app.add_systems(
        Update,
        unlock_banner.run_if(
            in_state(Screen::Overworld)
                .or_else(in_state(Screen::City))
                // What the ending earned is told in town, not over it.
                .or_else(in_state(Screen::Ended).and_then(not(ending::is_the_ending))),
        ),
    )
    .add_systems(
        Update,
        level_up_screen.run_if(
            in_state(Screen::Overworld)
                .or_else(in_state(Screen::City))
                .or_else(in_state(Screen::Ended))
                .or_else(in_state(Screen::Battle)),
        ),
    )
    // Only the BANNER is torn down on the way into a fight now — the level-up screen
    // is drawn there, so despawning it here would delete the card on the frame the
    // fight it belongs to hands it over.
    .add_systems(OnEnter(Screen::Battle), despawn::<UnlockBannerRoot>)
    .add_systems(
        OnEnter(Screen::Join),
        (despawn::<LevelUpRoot>, despawn::<UnlockBannerRoot>),
    );
}

// ---------------------------------------------------------------- states ---

#[derive(States, Debug, Clone, PartialEq, Eq, Hash, Default)]
enum Screen {
    #[default]
    Join,
    /// The Last City — the persistent hub city. Post-auth home and the return target
    /// after every run: spend chits, read the Vault, and step through The
    /// gate to dive again. Closes the extract-or-die loop (see docs/proposals/last-city.md).
    City,
    /// Co-op lobby: create/join by code, ready up, host starts the shared dive.
    Lobby,
    /// **The world is being made.** Between pressing the dive and `run.started` landing, the
    /// server generates an entire world — the maze, its ranges, its rivers, the guaranteed
    /// route — and the player used to sit in the city looking at a one-line status string
    /// ("stepping through the gate…") with no sign that anything was happening. A wait
    /// nobody explains reads as a hang, and this one is the game doing its most expensive
    /// work.
    Descending,
    Overworld,
    Battle,
    Ended,
}

/// Co-op lobby state, mirrored from the server's `lobby.state`.
#[derive(Resource, Default)]
struct LobbyData {
    in_lobby: bool,
    code: String,
    host: String,
    members: Vec<net::GroupMember>,
    /// Asked by this group and not answered yet, by name.
    invited: Vec<String>,
    /// Groups asking for this player, oldest first.
    invitations: Vec<net::Invitation>,
    /// The name being typed on the invite line, and whether the keyboard is on it.
    invite_input: String,
    naming: bool,
    /// News about the group that was nobody's refusal, and when it came.
    news: Option<(String, f64)>,
    /// The code being typed on the join line (before joining).
    code_input: String,
    /// **SC-3 — the world being named on the create line**, digits only (a world's
    /// identity is its seed). Empty rolls a fresh one, which is what creating a lobby
    /// always did. [Tab] moves between this and the join code, because they are opposite
    /// actions: a CODE joins somebody else's group, a SEED names the place your own group
    /// is going.
    seed_input: String,
    /// Which of the two fields [Tab] is currently editing.
    editing_seed: bool,
    /// The world the lobby is actually forming up to enter, as the SERVER reports it on
    /// `lobby.state`. Kept apart from `seed_input` on purpose: a joiner never typed a
    /// seed and still has to be shown which world they are agreeing to go to, and showing
    /// the host their own input back would be the client displaying what it asked for
    /// rather than what is true.
    seed: Option<u64>,
    my_ready: bool,
    /// Whether the group is going down a delve (DG-12), as the server reports it.
    dungeon_mode: bool,
    delve: Option<String>,
    /// How many delve conditions its next run has on, and the most it could have.
    conditions: u8,
    conditions_open: u8,
    /// Why the last press did nothing, in the server's words.
    refused: String,
}

// ------------------------------------------------------------- resources ---

/// Non-send: the socket handle isn't `Send`, so Bevy runs the systems that touch it
/// on the main thread.
struct NetRes(Net);

#[derive(Resource)]
struct Session {
    player_id: String,
    /// Account credentials typed on the Join screen (real, persistent accounts —
    /// register-on-first-use then login). Empty until the player types them.
    username: String,
    password: String,
    connecting: bool,
    entered: bool,
    /// The delve being entered, or none for the world.
    delve: Option<&'static str>,
    /// How many delve conditions this player last chose, and how many the run they are on has.
    conditions: u8,
    conditions_on: u8,
    channeling: bool,
    /// Whether the running channel is an EXTRACTION rather than a harvest. The method only
    /// ever survived as a status string ("extracting..." / "gathering..."), and deciding
    /// what to draw by parsing prose back out of a label is a rule that breaks the day
    /// somebody rewords it.
    extracting: bool,
    /// Whether a Shifter of ours is standing: traps are offered to nobody else.
    can_disarm: bool,
    /// Milliseconds one fill of the channel bar takes (from `run.channel_started`).
    /// 0 = nothing to draw.
    channel_fill_ms: u64,
    status: String,
    /// The party — one class key per hero slot (wire form: "explorer" / "psyker" /
    /// "resonant"). Sent on enter_maze. Chosen in TOWN, not at login.
    party: Vec<String>,
    /// PG-2: the departure hub to dive from — a `meld_proto::hubs` key, or `None` for the
    /// deepest one this account has reached. The server clamps it against the account's own
    /// record either way, so this is a preference and never an authority.
    hub: Option<String>,
    /// True once this party came from somewhere real — the account's persisted
    /// composition or the player's own pick — rather than the newcomer default. Town
    /// prompts only when it is false, so a returning player is never re-asked.
    party_chosen: bool,
    /// `?party=` / `MELD_PARTY` pinned the composition, so nothing may overwrite it —
    /// the screenshot and autoplay harnesses depend on getting exactly what they asked
    /// for.
    party_from_flags: bool,
    /// Which party slot the builder cursor is on.
    party_cursor: usize,
    /// True if the player chose Co-op at Join (go to the lobby after connecting
    /// instead of diving solo).
    coop: bool,
}

impl Default for Session {
    fn default() -> Self {
        Session {
            hub: None,
            player_id: String::new(),
            username: String::new(),
            password: String::new(),
            connecting: false,
            entered: false,
            delve: None,
            conditions: 0,
            conditions_on: 0,
            channeling: false,
            channel_fill_ms: 0,
            extracting: false,
            can_disarm: false,
            status: String::new(),
            // A diverse default so newcomers see a spread of classes at once.
            party: vec![
                "explorer".into(),
                "psyker".into(),
                "resonant".into(),
                "explorer".into(),
            ],
            party_cursor: 0,
            party_chosen: false,
            party_from_flags: false,
            coop: false,
        }
    }
}

/// One overworld entity as the client knows it (from the latest snapshot).
#[derive(Clone)]
struct OwEntity {
    x: f32,
    y: f32,
    kind: EntityKind,
    /// Creature content id (monsters) or terrain kind (obstacles) — drives label/render.
    name: Option<String>,
    /// Creature faction (monsters only) — drives the colour.
    faction: Option<String>,
    /// World-unit radius for obstacles; 0 otherwise.
    radius: f32,
    /// True for a player currently in a fight (drives the ⚔ marker + Join prompt).
    battling: bool,
    /// True for a creature trading blows with another right now (`CR-2`). Drives the
    /// same ⚔ marker a fighting player wears — a fight is a fight — plus an HP bar
    /// that is NOT perk-gated: you can watch a brawl in front of you without a Hunter.
    clashing: bool,
    /// Elevation level (terraced verticality); render height rises by `level*STEP_HEIGHT`.
    level: u8,
    /// For chests: whether it's been opened.
    opened: bool,
    /// For chests: the treasure tier, which decides how good the loot is and therefore
    /// what the chest should look like. It rode the wire from the day chests existed and
    /// was thrown away here, so every chest drew as the common brown box.
    chest_tier: i32,
    /// Overworld mob intel (monsters only; `None` otherwise). Rendered as a
    /// nameplate only when the viewer's Explorer/Psyker perk unlocks each field.
    mob_level: Option<i32>,
    hp: Option<i32>,
    max_hp: Option<i32>,
    encounter_class: Option<String>,
    aggression: Option<String>,
    /// The quarry of a hunt this player is working (AD-4) — server-decided, per-viewer.
    quarry: bool,
    /// Pinned by a Psyker right now (CL-2): it cannot move, and engaging it opens the
    /// fight with the whole party's gauges full.
    held: bool,
    /// FS-4: the named boss this creature IS (`ironmaw`, `choirmother`, …), or `None` for
    /// ordinary fauna. A boss overlays a host creature, so `name` is the wildlife it rode
    /// in on — this is what it fights as, renders as, and is titled as.
    boss: Option<String>,
    /// Dungeon entrances: heroes the doors inside want on plates at once (1 = solo).
    bodies_required: u8,
    /// `FS-4`: how many PARTIES this fight is sized for, when more than one. 0 on anything
    /// ordinary, so the plate is only ever drawn where it is a warning.
    expects_parties: u8,
    /// What sort of elite it is, where elites have one (DG-202).
    twist: Option<&'static str>,
    sensed: net::Sensed,
    player: Option<net::Traveller>,
}

impl OwEntity {
    fn player(x: f32, y: f32) -> Self {
        Self { x, y, kind: EntityKind::Player, name: None, faction: None, radius: 0.0, battling: false, clashing: false, level: 0, opened: false, chest_tier: 0, mob_level: None, hp: None, max_hp: None, encounter_class: None, aggression: None, quarry: false, held: false, boss: None, bodies_required: 1, expects_parties: 0, twist: None, sensed: Default::default(), player: None }
    }
    fn monster(x: f32, y: f32, name: &str, faction: &str) -> Self {
        Self {
            x,
            y,
            expects_parties: 0,
            twist: None,
            kind: EntityKind::Monster,
            name: Some(name.to_string()),
            faction: Some(faction.to_string()),
            radius: 0.0,
            battling: false,
            clashing: false,
            level: 0,
            opened: false,
            chest_tier: 0,
            mob_level: None,
            hp: None,
            max_hp: None,
            encounter_class: None,
            aggression: None,
            quarry: false,
            held: false,
            boss: None,
            bodies_required: 1,
            sensed: Default::default(),
            player: None,
        }
    }
    fn portal(x: f32, y: f32) -> Self {
        Self { x, y, kind: EntityKind::Portal, name: None, faction: None, radius: 0.0, battling: false, clashing: false, level: 0, opened: false, chest_tier: 0, mob_level: None, hp: None, max_hp: None, encounter_class: None, aggression: None, quarry: false, held: false, boss: None, bodies_required: 1, expects_parties: 0, twist: None, sensed: Default::default(), player: None }
    }
}

#[derive(Resource, Default)]
struct Overworld {
    /// entity id -> its render state
    entities: HashMap<String, OwEntity>,
    /// An authoritative teleport the local avatar must SNAP to rather than chase. The
    /// local player is deliberately exempt from interpolation (the camera rides its
    /// transform), so without this a Shift that walks you back to the region entry
    /// renders as a one-second slide through everything in between.
    snap: Option<(f32, f32)>,
    /// Bumped on every snapshot so the render-side interpolation buffer
    /// ([`OwInterp`]) can tell when a fresh snapshot arrived.
    seq: u64,
    /// The last move intent of OURS the server had applied when it took this snapshot.
    /// Everything sent after it is still in flight, and is what the local avatar replays
    /// on top of the authoritative position — see `Predict`.
    last_input_seq: u32,
    /// A delve floor's fog of war as of the last snapshot (DG-20).
    fog: Option<meld_proto::realtime::movement::DelveFog>,
}

/// One captured position sample, stamped with the client-clock time (seconds) it
/// was received.
#[derive(Clone, Copy, Default)]
struct InterpSample {
    x: f32,
    y: f32,
    t: f32,
}

/// Per-entity overworld interpolation buffer: the two most recent snapshot samples
/// per entity. Remote sprites render by lerping between them (a little behind the
/// latest), instead of exponentially chasing the newest position — which lagged
/// and rubber-banded when snapshots arrived slightly irregularly. Purely
/// client-side: derived from the positions the server already sends, so no wire or
/// server change. The local player is exempt (kept responsive; see
/// `sync_overworld_sprites`).
#[derive(Resource, Default)]
struct OwInterp {
    seen_seq: u64,
    /// entity id -> (previous sample, current sample)
    states: HashMap<String, (InterpSample, InterpSample)>,
    /// **THE LOCAL PLAYER'S WALK SPEED, SMOOTHED** — units per second, an EMA over the
    /// displacement between the last two snapshots.
    ///
    /// Differentiating two samples for the velocity to extrapolate along is what makes
    /// the local avatar rubber-band while everything else moves cleanly: the divisor is
    /// the wall-clock gap between two RECEIPTS, so ordinary network jitter (two frames
    /// arriving 40 ms apart, then 160) swings the derived speed by a factor of four, and
    /// the target it throws forward swings with it. Smoothing the MAGNITUDE and taking
    /// the DIRECTION from the live steering vector removes both error terms: the
    /// direction is exact and the magnitude no longer reads the jitter.
    ///
    /// It also falls to ~0 within a couple of ticks when the walk is blocked, which is
    /// what stops the avatar extrapolating into a tree and being snapped back out of it.
    speed: f32,
}

/// Render remote entities this many seconds behind the latest snapshot, so we
/// always interpolate between two *received* samples rather than extrapolating
/// past the newest one. One 100 ms server tick plus a little slack.
const OW_INTERP_DELAY: f32 = 0.11;

/// The current run's backpack (Town Portals + gathered materials), mirrored from
/// the server for the overworld HUD.
#[derive(Resource, Default)]
struct RunBackpack {
    items: Vec<(String, i32)>,
    /// Chits found this run (banked on extraction, lost on death).
    chits: i64,
    /// Looted red-chest gear this run as (name, atk_bonus).
    gear: Vec<(String, i32)>,
    /// Each hero's pouch by slot — what that hero can reach in a fight. Separate from
    /// `items`, which is the Party Inventory and out of reach mid-battle.
    pouches: Vec<Vec<(String, i32)>>,
    /// Slots one pouch holds, so a row can read `3/10`.
    pouch_capacity: i32,
}

impl RunBackpack {
    fn count(&self, kind: &str) -> i32 {
        self.items.iter().find(|(k, _)| k == kind).map_or(0, |(_, q)| *q)
    }

    /// What hero `slot` is carrying, in registry order.
    fn pouch(&self, slot: usize) -> &[(String, i32)] {
        self.pouches.get(slot).map(|p| p.as_slice()).unwrap_or(&[])
    }
}

/// Live exploration readouts (distance / biome / tier) that used to sit in the
/// always-on overworld HUD but now live only in the menu (Status tab). Kept as a
/// coarse resource — `update_run_stats` writes a field ONLY when its displayed
/// value actually changes — so the immediate-mode overlay doesn't rebuild every
/// frame (it must not: gear rows are real buttons that persist for click detection).
#[derive(Resource, Default)]
struct RunStats {
    distance: i64,
    tier: i64,
    biome: String,
}

/// The Shift's tell (CANON D20/§W2), as the client needs it: which radius ring is
/// doomed, when it goes, and what it is about to become.
///
/// One resource drives all three surfaces — the burning annulus on the ground shader,
/// the HUD countdown, and the flash when it lands — so they cannot disagree about which
/// ring is in danger. Radii are in world units from the hub, which is the frame the
/// ground is already painted in.
#[derive(Resource, Default)]
struct ShiftTell {
    inner: f32,
    outer: f32,
    /// The doomed BEARING wedge, in radians: centre and half-width. A region is a patch of
    /// cells rather than a whole annulus, so lighting the ring alone would tell everyone at
    /// that depth to run from weather that is not coming for them. `arc_half <= 0` is the
    /// "no wedge given" state, and the ground treats it as the whole ring — which is what an
    /// older server sends.
    arc_center: f32,
    arc_half: f32,
    /// Client clock (seconds) the region swaps. Past it, the ring is history.
    lands_at: f64,
    /// What it becomes, for the countdown line.
    biome: String,
    /// Whether the local party is standing in it — the HUD shouts rather than mentions.
    caught: bool,
    /// Client clock until which the landing flash is still burning down.
    flash_until: f64,
    armed: bool,
}

impl ShiftTell {
    /// How hard the ground burns right now: a throb that quickens as the deadline
    /// closes, then a flash on the swap that decays to nothing. 0 = resting.
    fn intensity(&self, now: f64) -> f32 {
        if now < self.flash_until {
            let left = ((self.flash_until - now) / SHIFT_FLASH_SECS).clamp(0.0, 1.0);
            return left as f32;
        }
        if !self.armed || now >= self.lands_at {
            return 0.0;
        }
        let left = (self.lands_at - now).max(0.0);
        // Urgency rides how little time is left, not how long the window was: a 10 s tell
        // and a 30 s one should both be frantic in their last second.
        let urgency = (1.0 - (left / 10.0).clamp(0.0, 1.0)) as f32;
        let throb = ((now * (3.0 + 9.0 * urgency as f64)).sin() as f32) * 0.5 + 0.5;
        0.18 + 0.62 * urgency * (0.45 + 0.55 * throb)
    }
}

/// How long the landing flash burns down over.
const SHIFT_FLASH_SECS: f64 = 1.1;

/// The guaranteed clear path (world-unit waypoints), drawn as a faint trail so the
/// feasible route through the terrain is legible. `drawn` gates one-time spawning.
#[derive(Resource, Default)]
struct WorldPath {
    points: Vec<(f32, f32)>,
    drawn: bool,
}

/// The web of extra trails (disjoint edges), drawn as fainter dot-trails than the
/// backbone so the overworld reads as an interconnected maze of routes. `drawn` gates
/// one-time spawning (rebuilt after a battle, like [`WorldPath`]).
#[derive(Resource, Default)]
struct WorldWeb {
    edges: Vec<((f32, f32), (f32, f32))>,
    drawn: bool,
}

/// One elevation level of a terrace lifts the ground (and anything standing on it)
/// by this many world units.
const STEP_HEIGHT: f32 = 2.0;

// (CLIFF_EDGE_SCALE/CLIFF_YAW_OFFSET removed — terrace edges are now HD-2D cliff
// sprite billboards; see overworld::spawn_terrace_cliffs.)
// (SLOPE_SCALE/SLOPE_YAW removed — slope connectors are now HD-2D billboards; see
// overworld::spawn_connector.)

/// Streamed terraced terrain: the elevation grid + connectors for every section the
/// server has sent. `build_terrain_sections` turns each into a stepped ground+cliff
/// mesh (rebuilding on return from battle, like the path trail).
#[derive(Resource, Default)]
struct Terrain {
    sections: HashMap<u32, meld_client::net::TerrainSectionView>,
}


/// Walkable bounds + biome seams for the instance. The client streams framing
/// walls (edge treeline/ridge/water + west end-cap + gated biome seams) from this
/// plus the per-section terrain, extending them as the endless world grows.
#[derive(Resource, Default)]
struct WorldFrame {
    have: bool,
    x_min: f32,
    x_max: f32,
    lateral: f32,
    /// Crossing west of this world-x returns to Last City — the client marks it with
    /// a castle wall + gate so the boundary is visible before you cross it.
    west_return_border: f32,
    /// WG-4 radial fan arc (degrees; 0 = flat corridor). Content fans across this arc,
    /// leaving the western `360 - arc` wedge for Last City; the wall/gate is drawn as
    /// an arc clipped to that wedge (see the castle block in `build_terrain_sections`).
    radial_arc_degrees: f32,
    seams: Vec<meld_client::net::SeamLine>,
}

/// Marker for spawned framing-wall geometry (despawned on run change / screen exit).
#[derive(Component)]
struct WorldWall;

/// A spawned chest visual, tracked by id + opened state so it can be re-rendered
/// when it opens.
#[derive(Component)]
struct ChestEntity {
    id: String,
    opened: bool,
}

/// The caller's hero roster (name/class/level/stats), shown on the inventory party
/// screen — this is where stats live, not the battle HUD.
#[derive(Resource, Default)]
struct PartyRoster {
    heroes: Vec<meld_client::net::HeroLine>,
    /// AD-2: the class-pair synergies this comp has ACTIVE and the sequenced combos
    /// it can run, as described by the server. Shown on the party screen — a build
    /// system the player cannot see is a build system they will never plan around.
    synergies: Vec<meld_client::net::DepthLine>,
    combos: Vec<meld_client::net::DepthLine>,
    /// CL-1: the roster this account is working TOWARD — `(name, how to earn it)`
    /// per still-locked unlock, and how many party slots are open. Lives on the
    /// roster rather than its own overlay param because the party screen is the
    /// only place that shows it, and `render_overlay` is at Bevy's param ceiling.
    locked: Vec<(String, String)>,
    party_slots: i32,
    /// Ability key → the one-line magnitudes the server resolved from balance. The
    /// registry's prose says what KIND of thing an ability is; a `[TUNABLE]` lives on
    /// the server, so without this a row could name Adrenaline and never its cost.
    ability_effects: HashMap<String, String>,
    /// Ability key → Adrenaline cost, Hunter skills only. What the battle menu gates
    /// a row's `enabled` on — see `skill_entries`.
    ability_costs: HashMap<String, i32>,
    /// Ability key to the share of a turn it takes, for the ones that do.
    ability_knocks: HashMap<String, f32>,
    /// What every item does, from the server: how much of it is in `balance.toml`.
    supplies: Vec<meld_proto::realtime::supplies::Supply>,
    /// How far along a creature has to be for any blow to send it back, and by how much.
    cut_off: (f32, f32),
}

impl PartyRoster {
    /// The magnitudes for `key`, or empty until the server has sent a roster.
    fn effect(&self, key: &str) -> &str {
        self.ability_effects.get(key).map(String::as_str).unwrap_or("")
    }

    fn knock(&self, key: &str) -> Option<f32> {
        self.ability_knocks.get(key).copied()
    }

    fn supply(&self, kind: &str) -> Option<&meld_proto::realtime::supplies::Supply> {
        self.supplies.iter().find(|s| s.key == kind)
    }

    /// The HP `hero` would stand to get from `kind`, before what they are missing caps it.
    fn supply_hp(&self, kind: &str, hero: &meld_client::net::HeroLine) -> Option<i32> {
        let share = self.supply(kind)?.hp_share?;
        (hero.max_hp > 0).then(|| ((f64::from(hero.max_hp) * share).round() as i32).clamp(1, hero.max_hp))
    }

    /// What the item `kind` really does, in one line; nothing for anything else.
    fn supply_effect(&self, kind: &str) -> &str {
        self.supply(kind).map_or("", |s| &s.effect)
    }

    /// `key`'s Adrenaline cost, if it has one (Hunter skills only).
    fn adrenaline_cost(&self, key: &str) -> Option<i32> {
        self.ability_costs.get(key).copied()
    }
}

/// The caller's earned overworld class perks ("party sense"), from `run.perks`.
/// Gates the Explorer avatar glow + monster intel, the Shifter minimap, the Psyker
/// threat markers, and the battle ATB reveal. Default = no perks.
#[derive(Resource, Default)]
struct PerksRes(meld_client::net::PerksLine);

/// In-progress hero rename on the party screen: the slot being edited + its buffer.
#[derive(Resource, Default)]
struct HeroRename {
    slot: Option<usize>,
    buffer: String,
}

/// Queue of pending "LEVEL UP!" stat screens (one per leveled hero), played
/// one-at-a-time old-school style. `elapsed` drives the line-by-line reveal +
/// auto-advance; `run_level` is the party's new run level for the banner.
#[derive(Resource, Default)]
struct LevelUpQueue {
    pending: std::collections::VecDeque<meld_client::net::HeroLevelUpLine>,
    current: Option<meld_client::net::HeroLevelUpLine>,
    run_level: i32,
    elapsed: f32,
    /// When set (offline demo/screenshot), the current hero is held on screen
    /// until [Space] instead of auto-advancing. Off in normal play.
    hold: bool,
    /// **THE LEVEL-UP IS THE LAST BEAT OF THE FIGHT, SO IT HOLDS THE DOOR.** The loot
    /// report gates the walk back to the overworld ([`LootReport::gate_return`]) and
    /// hands that gate to this queue rather than spending it — so a victory plays
    /// `tally → LEVEL UP! → the world`, all three on the screen the fight happened on.
    /// Without the hand-off the report's dismissal dropped the party onto the overworld
    /// and the stat screens played over a world already being walked around in, which
    /// is exactly the split this pair of cards should not have.
    gate_return: bool,
}

/// Marker for the immediate-mode level-up screen root.
#[derive(Component)]
struct LevelUpRoot;

/// The level-up card's button.
#[derive(Component)]
struct LevelUpOn;

/// CL-1: what the account owns, plus a queue of unlocks still to announce.
/// `owned` is the server's full set on every message, so the client never has to
/// accumulate deltas to know what it can field.
#[derive(Resource, Default)]
struct UnlocksRes {
    owned: Vec<String>,
    /// The garden is being played again (DG-181), and the party waiting in town meanwhile.
    replaying: Option<Vec<String>>,
    party_slots: i32,
    /// Whether `owned`/`party_slots` are the SERVER's answer yet, rather than the empty
    /// default. It arrives over the websocket while the hero roster arrives over HTTP, so
    /// which lands first is a race — and anything that reads the unlock set before it has
    /// landed reads "this account owns nothing and has one party slot", which is
    /// indistinguishable from a brand-new player.
    loaded: bool,
    /// PG-2: the account's all-time deepest distance — the Vanguard Wall's own number.
    /// It no longer gates a departure point: the authored deep hubs are retired and a
    /// `BD-5` forward town is its own proof you stood there (`meld_proto::hubs`).
    deepest_ever: i32,
    pending: std::collections::VecDeque<meld_client::net::UnlockLine>,
    current: Option<meld_client::net::UnlockLine>,
    elapsed: f32,
    /// Offline demo/screenshot: hold the banner until [Space] instead of letting it
    /// time out, the same way the level-up screen does.
    hold: bool,
}

/// Ask for the season's board as the login screen opens — it is public, so this
/// works before anyone has authenticated.
fn fetch_join_board(net: NonSend<NetRes>) {
    net.0.fetch_delve_boards();
}

/// Marker for the immediate-mode unlock-banner root.
#[derive(Component)]
struct UnlockBannerRoot;

/// The unlock banner's button.
#[derive(Component)]
struct UnlockOn;

/// The two "announce this to the player" queues, bundled: `pump_net` is already at
/// Bevy's system-param ceiling, and these two always travel together anyway.
#[derive(bevy::ecs::system::SystemParam)]
struct Announce<'w> {
    levelup: ResMut<'w, LevelUpQueue>,
    unlocks: ResMut<'w, UnlocksRes>,
    tutorial: ResMut<'w, Tutorial>,
    tutorial_run: ResMut<'w, TutorialRun>,
    coach: ResMut<'w, delve_coach::DelveCoach>,
    wardrobe: ResMut<'w, wardrobe::Wardrobe>,
    auto: ResMut<'w, tactics_panel::AutoBattle>,
    watching: ResMut<'w, spectate::Watching>,
    joining: ResMut<'w, joining::Joining>,
}

/// Per-account onboarding popups: the town welcome tour and the first-dive
/// briefing. Both gate on `loaded` — until the post-connect server sync
/// (`onboarding.status`) lands, neither popup may render, or a RETURNING
/// player would flash the first-timer UI during the race window before their
/// real flags arrive.
#[derive(Resource, Default)]
struct Tutorial {
    /// True once `onboarding.status` has been received at least once this session.
    loaded: bool,
    town_seen: bool,
    run_seen: bool,
    /// Town tour step index while it's actively showing (0..=3); `None` = not
    /// currently running (either finished/skipped, or not yet started/loaded).
    town_step: Option<u8>,
    /// The "don't show this tutorial again" checkbox state, live while step 0
    /// is showing.
    skip_checked: bool,
    /// One-shot arm flag for the first-dive briefing: set by the `RunStarted`
    /// handler the moment a fresh run is confirmed, cleared once the briefing
    /// has been shown/dismissed so re-entering Overworld later doesn't re-trigger it.
    show_run_popup: bool,
}

/// The `[T]` guided practice dive's step-by-step walkthrough. Unlike `Tutorial`
/// above, this is never persisted — a `[T]` dive is a deliberately repeatable
/// practice action, so the walkthrough re-arms fresh every time one begins and
/// lives purely in client memory.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TutorialStep {
    /// Covers both harvesting the starter node and opening the starter chest —
    /// see `TutorialRun::harvested`/`chest_opened` for which of the two is owed.
    Harvest,
    /// Put the chest's weapon on, pointed through the menu one button at a time. Ends
    /// when a piece of run loot is worn, on Skip, or when a fight starts anyway.
    Equip,
    /// It is on: the "Equipped!" card is up.
    Equipped,
    Fight,
    Dungeon,
    /// The "What is a Dungeon?" card is up — expanded to also BE the
    /// walkthrough's completion moment (Keep going / Go back to town), so
    /// there is no separate "Done" step stacked after it.
    Explain,
    /// "Keep going" was chosen: the player still has to get home and bank the haul.
    Extract,
}

/// The first tutorial battle's paced, one-at-a-time explainer of the battle screen — a
/// sub-state of `TutorialStep::Fight`. The four verb steps brighten their own chip on the arc
/// around the acting hero (`battle_radial`), in place, rather than pointing at one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum BattleIntroStep {
    TurnBar,
    Rings,
    Attack,
    Defend,
    Item,
    Skill,
    Flee,
    Aim,
    Auto,
}

#[derive(Resource, Default)]
struct TutorialRun {
    /// `None` = no guided walkthrough active (a normal dive, or not yet armed).
    ///
    /// Armed from `run.started.tutorial` — the WORLD's own answer — and never from the
    /// `[T]` keypress. A `pending_arm` intent flag used to live here and was cleared only
    /// when a dive actually started, so a refused `[T]` dive stayed armed and put a
    /// walkthrough over the player's next randomized run.
    step: Option<TutorialStep>,
    harvested: bool,
    chest_opened: bool,
    /// `Some` while the first fight's paced command-menu explainer is showing
    /// (and swallowing normal battle input); `None` once it's finished, skipped,
    /// or this isn't the tutorial's first fight.
    battle_intro: Option<BattleIntroStep>,
    lesson: guide::FightLesson,
    /// True while the "What's in a Chest?" explainer is actually showing.
    chest_explain: bool,
    /// True once that explainer has been shown at all — never re-armed, so a
    /// LATER chest (e.g. the dungeon's own loot chest) doesn't show it again.
    chest_explained: bool,
    /// This dive is a guided one. Unlike `step` it stays set after the walkthrough is
    /// finished or exited, so the run-summary screen can still explain what was banked.
    guided: bool,
    /// A fight has been seen through on this dive, so there is none left to ask for.
    fought: bool,
}

impl TutorialRun {
    /// Arm the Fight step and its battle-intro walkthrough together. A creature can get
    /// there before the walkthrough does, and then the next step is the one after it.
    fn arm_fight(&mut self) {
        if self.fought {
            self.step = Some(TutorialStep::Dungeon);
        } else {
            self.step = Some(TutorialStep::Fight);
            self.battle_intro = Some(BattleIntroStep::TurnBar);
        }
    }
}

/// Marker for spawned path-trail dots (despawned when the path changes).
#[derive(Component)]
struct PathTrail;

#[derive(Resource, Default)]
struct BattleData {
    battle_id: String,
    /// Who got the jump: "ambush", "surprise", or "rolled" for neither.
    opening: String,
    /// Combatant ids this player controls, in party order (Hero 1..N).
    your_ids: Vec<String>,
    /// The heroes of the player whose run is being watched: they stand and read as ours do,
    /// and nobody here commands them (`AX-8`).
    watched_ids: Vec<String>,
    monster_combatant: Option<String>,
    combatants: Vec<CombatantView>,
    /// What a Hunter reads off each boss here, by combatant (UX-49).
    profiles: HashMap<String, meld_client::net::Sensed>,
    /// Heroes whose ATB gauge is full and who therefore own a turn right now.
    ///
    /// ⚠️ **A MIRROR OF THE SERVER'S GAUGE, not a latch.** It is seeded by `battle.turn_ready`
    /// and then re-derived from every `battle.gauge_update` (which carries every combatant's
    /// authoritative gauge each tick), because a turn can end without the client firing
    /// anything — the 15 s auto-defend, a paralysis, a frenzy. Latched, those left a hero
    /// permanently "ready" in the client's eyes, and since the command panel is now gated on
    /// exactly this set, that would leave the menu up forever offering orders the server
    /// would refuse.
    ready: HashSet<String>,
    /// Heroes whose order has been sent and whose gauge has not reset yet — one or two
    /// frames of round trip. Without it the hero reads as ready again the instant its order
    /// leaves (the gauge is still full), so the command panel flickers back up over a hero
    /// that is already swinging.
    acting: HashSet<String>,
    /// What each hero was last sent to do. Means something only while it is in `acting`.
    sent: HashMap<String, Order>,
    /// Per-hero queued order (action + chosen target); auto-fires the instant that
    /// hero is ready.
    queued: HashMap<String, Order>,
    /// The heroes whose queued order came from auto-battle and not from the player.
    by_auto: HashSet<String>,
    /// Who gives each hero its orders right now, by place in the party.
    tactics: meld_proto::tactics::PartyTactics,
    /// The party slot auto-battle ordered last, and when it may order again.
    auto_last: Option<usize>,
    auto_from: std::time::Duration,
    /// The hero the command window is giving orders to.
    active: Option<String>,
    /// The skill kind each hero most recently fired. `battle.action_resolved` only
    /// carries the coarse Attack/Skill kind, so this lets the sprite layer pick the
    /// exact special-ability clip (backstab vs frenzy, …) to play.
    last_skill: HashMap<String, String>,
    trial_news: Vec<trial_feed::Said>,
    windups: Vec<turn_preview::WindupView>,
    /// Creatures whose last wind-up was stopped, until they next do something.
    stopped: HashSet<String>,
    /// The last creature our side hit with something it resists, and with what. Kept because
    /// `steadied` is often over before a hero's turn comes round.
    shrugged_off: Option<(String, Option<meld_proto::enums::DamageType>)>,
    /// Tansy has stood the party up again, for this, and nobody has answered yet.
    rescued: Option<what_went_wrong::Wrongs>,
    wrongs: what_went_wrong::Wrongs,
    /// The room it is fought in, if that room strikes everyone (DG-55), and how often it has.
    room: Option<&'static meld_proto::rooms::RoomDef>,
    room_beats: u32,
    /// Seconds until it strikes, counted down here between the server's own words on it.
    room_left: f32,
    room_every: f32,
    /// Who it struck last.
    room_struck: Vec<String>,
    /// This fight is being WATCHED, not fought (`SOC-3`). No command menu, no target
    /// picker, no loot report: every one of those is an answer to "what do I do", and a
    /// watcher's answer is "nothing, that is the point".
    spectating: bool,
}

/// A queued order: what the hero will do and (for aimed actions) which combatant it
/// hits. `target` is `None` for self-cast actions (Defend, Second Wind, Hold).
#[derive(Clone)]
struct Order {
    kind: QueuedKind,
    target: Option<String>,
}

/// Which side an order picks a target from. `None` from [`order_side`] means the
/// action is self-cast and needs no target picker.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Side {
    Enemy,
    Ally,
}

fn item_effect(key: &str) -> Option<meld_proto::consumables::ConsumableEffect> {
    meld_proto::consumables::consumable(key).map(|c| c.effect)
}

/// The side an order targets, or `None` if it is self-cast. Attacks and offensive
/// manifestations hit an enemy; heals/wards/items land on an ally (any living player
/// combatant, including co-op heroes who joined the battle).
fn order_side(kind: QueuedKind) -> Option<Side> {
    match kind {
        QueuedKind::Attack => Some(Side::Enemy),
        // Ask the REGISTRY who an ability is aimed at. This used to be a list of keys
        // here, and it had gone stale without anyone noticing: it still named the Iron
        // Hull's `root` and `toll_of_the_deep`, so the Phoenix Guard's self-cast Rite of
        // Rest and its all-enemy Purging Light both fell through the default arm and
        // asked the player to aim a stance at one creature. Every party-wide row added
        // since had the same problem.
        QueuedKind::Skill(k) => match meld_proto::skills::target_of(k) {
            meld_proto::skills::Target::Enemy => Some(Side::Enemy),
            meld_proto::skills::Target::Ally => Some(Side::Ally),
            _ => None,
        },
        QueuedKind::Item(k) if item_effect(k) == Some(meld_proto::consumables::ConsumableEffect::ThrownAll) => None,
        QueuedKind::Item(_) => Some(Side::Ally),
        QueuedKind::Defend => None,
        // Psyker Foci: Kinetic Aegis wards the caster (self); the rest are aimed at an
        // enemy. Revoke/Hold need no target.
        QueuedKind::Focus("cast", f) | QueuedKind::Focus("reinforce", f) => {
            match meld_proto::skills::target_of(f) {
                meld_proto::skills::Target::Enemy => Some(Side::Enemy),
                meld_proto::skills::Target::Ally => Some(Side::Ally),
                _ => None,
            }
        }
        QueuedKind::Focus(_, _) => None,
        QueuedKind::Hold => None,
        // Flee bails the whole party — no target to pick.
        QueuedKind::Flee => None,
    }
}

impl BattleData {
    /// The living heroes auto-battle is giving orders to this turn, in party order.
    fn on_auto(&self) -> impl Iterator<Item = &String> {
        self.your_ids.iter().filter(|h| self.by_auto.contains(*h) && self.alive(h))
    }

    fn take_back_auto_orders(&mut self) {
        for h in std::mem::take(&mut self.by_auto) {
            if self.tactic(&h).is_some() {
                self.by_auto.insert(h);
            } else {
                self.queued.remove(&h);
            }
        }
    }

    fn tactic(&self, hero: &str) -> meld_proto::tactics::Tactic {
        self.your_ids.iter().position(|h| h == hero).and_then(|slot| self.tactics.of(slot))
    }

    fn turn_is(&mut self, hero: String) {
        self.acting.remove(&hero);
        self.ready.insert(hero);
    }

    /// The first named boss this fight brought, standing or down.
    fn boss(&self) -> Option<&str> {
        let foes = self.combatants.iter().filter(|c| !c.is_player);
        foes.flat_map(|c| &c.statuses).find_map(|s| s.strip_prefix("boss:"))
    }

    /// Whether this was the rabbit, which is never killed (DG-200).
    fn it_got_away(&self) -> bool {
        self.combatants.iter().any(|c| !c.is_player && c.name.ends_with(" rabbit"))
    }

    fn ours(&self, id: &String) -> bool {
        self.your_ids.contains(id) || self.watched_ids.contains(id)
    }

    /// The hero's (persistent) name, falling back to its party-order label.
    fn hero_label(&self, id: &str) -> String {
        if let Some(c) = self.view(id) {
            if !c.name.is_empty() && c.name != "Hero" {
                return c.name.clone();
            }
        }
        match self.your_ids.iter().position(|h| h == id) {
            Some(i) => format!("Hero {}", i + 1),
            None => id.to_string(),
        }
    }
    fn view(&self, id: &str) -> Option<&CombatantView> {
        self.combatants.iter().find(|c| c.id == id)
    }
    fn alive(&self, id: &str) -> bool {
        self.view(id).map(|c| c.hp > 0).unwrap_or(false)
    }
    /// Class of the hero the command window is currently giving orders to.
    fn active_class(&self) -> String {
        self.active
            .as_ref()
            .and_then(|a| self.view(a))
            .map(hero_class)
            .unwrap_or_else(|| "explorer".to_string())
    }
    /// Party slot of the active hero. `your_ids` is in party order and the server builds
    /// its combatant list the same way, so this index is the hero's pouch index too.
    fn active_slot(&self) -> usize {
        self.active
            .as_ref()
            .and_then(|a| self.your_ids.iter().position(|id| id == a))
            .unwrap_or(0)
    }
    /// Level of the active hero (for level-gated menus), default 1.
    fn active_level(&self) -> i32 {
        self.active
            .as_ref()
            .and_then(|a| self.view(a))
            .map(|c| c.level)
            .unwrap_or(1)
    }
}

/// A queued battle order for one hero. Attack/Skill hit the monster; Defend/Item
/// are self-cast. `Focus`/`Hold` are Psyker channels (verb, manifestation kind).
/// The `&'static str`s are the skill_kind / item_id / manifestation kind.
#[derive(Clone, Copy, PartialEq, Debug)]
enum QueuedKind {
    Attack,
    Defend,
    Skill(&'static str),
    Item(&'static str),
    /// Psyker: (verb, manifestation kind) — verb is "cast"/"reinforce"/"revoke".
    Focus(&'static str, &'static str),
    /// Psyker: let the active Foci tick, no new op.
    Hold,
    /// Flee the battle on this hero's turn — ends the whole encounter (a toll is
    /// charged server-side). Self-cast; needs no target.
    Flee,
}


/// The Psyker's manifestations, read from the shared registry rather than listed
/// here: a hand-kept copy silently stops offering whatever the server learned to
/// resolve, which is exactly what happened when the ladder grew past four.
fn manifests() -> Vec<&'static meld_proto::skills::SkillDef> {
    meld_proto::skills::skills_for_class("psyker")
}

/// Parse a Psyker's Focus state out of its wire statuses:
/// `(focus_slots, [(kind, stacks), …])`.
fn parse_foci(statuses: &[String]) -> (usize, Vec<(String, u8)>) {
    let mut max = 0usize;
    let mut foci = Vec::new();
    for s in statuses {
        if let Some(n) = s.strip_prefix("focus_slots:") {
            max = n.parse().unwrap_or(0);
        } else if let Some(rest) = s.strip_prefix("focus:") {
            let mut it = rest.rsplitn(2, ':');
            let stacks = it.next().and_then(|x| x.parse().ok()).unwrap_or(1);
            if let Some(kind) = it.next() {
                foci.push((kind.to_string(), stacks));
            }
        }
    }
    (max, foci)
}

/// A hero's class key parsed from its wire statuses (`class:<key>`), default explorer.
fn hero_class(view: &CombatantView) -> String {
    view.statuses
        .iter()
        .find_map(|s| s.strip_prefix("class:"))
        .unwrap_or("explorer")
        .to_string()
}

/// A numeric status value (`prefix<n>`) parsed from a combatant's statuses.
pub(crate) fn status_num(statuses: &[String], prefix: &str) -> i32 {
    statuses
        .iter()
        .find_map(|s| s.strip_prefix(prefix).and_then(|n| n.parse().ok()))
        .unwrap_or(0)
}

/// How long this body has left, once a blow has taken it below zero.
pub(crate) fn fading_ms(statuses: &[String]) -> Option<i32> {
    below_zero(statuses).map(|(ms, _)| ms)
}

/// Milliseconds left to live, and how many HP below zero.
pub(crate) fn below_zero(statuses: &[String]) -> Option<(i32, i32)> {
    let said = statuses.iter().find_map(|s| s.strip_prefix("fading:"))?;
    let (ms, below) = said.split_once(':').unwrap_or((said, "0"));
    let ms: i32 = ms.parse().ok()?;
    (ms > 0).then(|| (ms, below.parse().unwrap_or(0)))
}

/// Which overworld overlay screen is open (none/inventory/level-up).
#[derive(Clone, Copy, PartialEq)]
enum OverlayKind {
    Inventory,
    LevelUp,
    /// The work on an anvil ([`smithy`]).
    Smithy,
}
#[derive(Resource, Default)]
struct Overlay {
    kind: Option<OverlayKind>,
}

/// Which of the `OverlayKind::Inventory` panel's vertical tabs is showing.
#[derive(Resource, Clone, Copy, PartialEq, Default)]
enum OverlayTab {
    #[default]
    Items,
    Equip,
    Status,
}

/// Which hero the Equip tab is showing/acting on (party slot index).
#[derive(Resource, Default)]
struct EquipSelection {
    hero_slot: usize,
}

/// Where a piece of gear in the Equip tab comes from — the caller's permanent
/// Vault (equip persists to the account, HTTP, next-dive-only) or this run's
/// not-yet-banked loot (equip is run-scoped, WS, effective immediately). Each
/// routes an equip click/keypress to a different backend call.
#[derive(Clone, Copy, PartialEq)]
enum GearSource {
    Vault,
    RunLoot,
}

/// The Equip tab's optional second screen. `None` shows the per-hero summary
/// (current item per category); `Some(category)` shows every candidate for
/// that category — the picker is what a category row opens when activated.
#[derive(Resource, Default)]
struct EquipPicker {
    category: Option<&'static str>,
}

impl EquipPicker {
    /// Open a slot's shelf with what is worn in hand: the cursor walks the shelf while it is open.
    fn open(&mut self, category: &'static str, menu: &mut MainMenu) {
        self.category = Some(category);
        menu.cursor = 0;
    }

    /// Back to the hero, with the cursor on the slot that was open.
    fn close(&mut self, menu: &mut MainMenu) {
        if let Some(cat) = self.category.take() {
            menu.cursor = GEAR_CATEGORIES.iter().position(|c| *c == cat).unwrap_or(0);
        }
    }
}

/// This run's not-yet-banked loot gear (mirrors `run.gear` snapshots from the
/// server) — separate from `InventoryData.gear`, which is the permanent
/// Vault. Both feed the Equip tab; see `GearSource`.
#[derive(Resource, Default)]
struct RunGearData {
    gear: Vec<GearLine>,
}

/// Why this hero may not wear this item, in the words the player sees. `None`
/// when the item is legal (or the rules cannot apply — unknown class). The same
/// `meld_proto::equipment` table the server enforces, so the UI can never claim
/// something the server would allow, or vice versa (GR-5).
pub(crate) fn gear_block_reason(item: &GearLine, hero_class: Option<&str>) -> Option<String> {
    use meld_proto::equipment::{self as eq, Legality};
    // **A BROKEN PIECE CANNOT BE WORN, AND THE ROW HAS TO SAY SO BEFORE IT IS PRESSED.** The
    // server has always refused one (`set_equipped` re-checks brokenness, and `equip-best`
    // filters on `max_durability > 0`), so a bright, gold, pressable row for a piece at zero
    // durability is the anvil's `[F] forge from nothing refined` one counter over: the only
    // way to learn it cannot work is to press it and watch nothing happen.
    //
    // ⚠️ It is answered BEFORE the class check, and before the `?` that gives up on an
    // unknown class. Brokenness is a fact about the PIECE rather than about this hero, so it
    // is true on every row the piece appears in — and it is the one refusal here the player
    // can actually act on, because repair is a thing they can go and buy.
    if item.max_durability <= 0 {
        return Some("broken - repair it".into());
    }
    if item.away {
        return Some("in the Vault - ask the clerk".into());
    }
    let class = eq::class_from_key(hero_class?)?;
    let verdict = eq::check_equip(
        class,
        &item.class_key,
        &item.slot,
        eq::ItemFamily::from_wire(&item.family),
        eq::ArmorWeight::from_wire(&item.armor_weight),
    );
    match verdict {
        Legality::Ok => None,
        Legality::ClassFamily => Some("cannot wield".into()),
        Legality::ClassWeight => Some("too heavy".into()),
        Legality::ClassExclusive => Some("another class".into()),
        Legality::SlotMismatch => Some("wrong slot".into()),
    }
}

/// The off-hand item this hero would have to take off to hold `item` — `Some`
/// only when `item` is two-handed and something is in the way. Equipping then
/// clears it for the player instead of handing them a 409 (GR-5).
pub(crate) fn off_hand_in_the_way(
    gear: &[GearLine],
    item: &GearLine,
    hero_slot: usize,
) -> Option<String> {
    let two_handed = meld_proto::equipment::ItemFamily::from_wire(&item.family)
        .map(|f| f.reserves_off_hand())
        .unwrap_or(false);
    if !two_handed {
        return None;
    }
    gear.iter()
        .find(|g| g.slot == "off_hand" && g.equipped_hero_slot == Some(hero_slot))
        .map(|g| g.gear_id.clone())
}

/// Gear from one source, filtered to one category and `selected` — unequipped
/// or already worn by `selected`. A hero's row never shows gear another hero
/// currently has on, so there's nothing to accidentally snipe. Also hides gear
/// restricted to a different class whenever `hero_class` is known (mid-run,
/// via the roster) — unrestricted gear and, when the class isn't known (e.g.
/// browsing from the City with no active run), everything still shows. Shared
/// by `equip_tab_rows` and the Equip tab's render body so the two can't drift.
fn category_gear<'a>(
    gear: &'a [GearLine],
    category: &str,
    selected: usize,
    hero_class: Option<&str>,
) -> Vec<&'a GearLine> {
    let mut items: Vec<&GearLine> = gear
        .iter()
        .filter(|g| {
            g.slot == category
                && (g.equipped_hero_slot.is_none() || g.equipped_hero_slot == Some(selected))
                && (g.class_key.is_empty() || hero_class.is_none_or(|c| c == g.class_key))
        })
        .collect();
    items.sort_by(|a, b| a.name.cmp(&b.name));
    items
}

/// The six item categories of the 7-slot loadout (Epic GR spec §5), in
/// display order. Two accessory *equip* slots share the one accessory
/// category (the server enforces the ×2 capacity).
pub(crate) const GEAR_CATEGORIES: [&str; 6] =
    ["main_hand", "off_hand", "head", "chest", "legs", "accessory"];

/// Clear `selected`'s equipped item(s) in `category` — both the Vault's (if
/// any) and this run's loot equip (if any), so the slot is genuinely empty
/// afterward and every candidate becomes available to hand to another hero.
fn unequip_category(net: &Net, inv: &InventoryData, run_gear: &RunGearData, category: &str, selected: usize) {
    if let Some(g) = inv.gear.iter().find(|g| g.slot == category && g.equipped_hero_slot == Some(selected)) {
        net.equip_gear(g.gear_id.clone(), None);
    }
    if let Some(g) = run_gear.gear.iter().find(|g| g.slot == category && g.equipped_hero_slot == Some(selected)) {
        net.send(ClientCmd::EquipLoot { gear_id: g.gear_id.clone(), hero_slot: None });
    }
}

/// Vault + gear for the inventory overlay (fetched over HTTP on open).
#[derive(Resource, Default)]
struct InventoryData {
    loaded: bool,
    chits: i64,
    materials: Vec<(String, i32)>,
    gear: Vec<GearLine>,
    /// Materials withdrawn from the Vault (storage chest), staged to seed the
    /// next dive's Backpack.
    pending: Vec<(String, i32)>,
    /// Each hero's class, so a piece can be named for whoever wears it.
    classes: Vec<String>,
}

impl InventoryData {
    /// The class of the hero who has `g`, if anybody does.
    fn wearer(&self, g: &GearLine) -> Option<&str> {
        self.classes.get(g.equipped_hero_slot?).map(String::as_str).filter(|c| !c.is_empty())
    }
}

fn learn_party_classes(
    roster: Res<PartyRoster>,
    names: Res<AccountHeroNames>,
    mut inv: ResMut<InventoryData>,
) {
    if !roster.is_changed() && !names.is_changed() {
        return;
    }
    let classes: Vec<String> =
        crate::menu::party_lines(&roster, &names).into_iter().map(|h| h.class_key).collect();
    if inv.classes != classes {
        inv.classes = classes;
    }
}

/// Meld skills + class unlocks for the level-up overlay.
#[derive(Resource, Default)]
struct ProgressData {
    loaded: bool,
    skills: Vec<SkillLine>,
    classes: Vec<String>,
}

/// Persistent per-account hero names (`GET /v1/heroes`) — the Equip/Status tabs'
/// hero-name fallback when there's no active run's `PartyRoster` to source
/// names from (e.g. opening the storage chest from the City).
#[derive(Resource, Default)]
struct AccountHeroNames {
    loaded: bool,
    names: Vec<String>,
    /// Each slot's persisted class key (GR-7) — what the server will actually
    /// enforce an equip against; empty for a slot that has never dived.
    classes: Vec<String>,
}

/// Floating hit-feedback numbers (damage/heal) with a short lifetime, plus the
/// attacker-lunge timers ([`Self::acts`]) that drive the "step in to strike" motion.
#[derive(Resource, Default)]
struct HitFx {
    items: Vec<Hit>,
    /// Attacker id → seconds since it landed a damaging action (dropped past
    /// [`BattleFeel::lunge_ttl`]); [`animate_battle_actors`] lunges that sprite.
    acts: HashMap<String, f32>,
    /// Attacker id → who it actually hit, so the lunge goes AT THE DEFENDER.
    ///
    /// The lunge used to ride `SpriteQuad::forward`, which is fixed at spawn — the
    /// direction that hero's whole row faces. So an attacker stepped generically
    /// "toward the enemies" whoever it was swinging at, and in a five-body pack that
    /// reads as a twitch rather than as an attack on somebody.
    ///
    /// Kept beside `acts` and cleared with it, since it is only meaningful for the
    /// length of one lunge.
    act_target: HashMap<String, Vec<String>>,
    /// Whoever is striking with both hands, and so steps in twice.
    twice: std::collections::HashSet<String>,
    /// Whoever an ability is taking somewhere, and how.
    moving: HashMap<String, footwork::Move>,
    /// Actor id → the animation clip to play once for a just-resolved action (its
    /// `attack` or a specific special). Consumed by `drive_battle_action_clips`,
    /// which hands it to the actor's `hd2d::CharSprite`.
    act_clip: HashMap<String, String>,
    /// Monster ability shout bubbles (spec §6): a telegraph flashes for its
    /// channel window; an instant ability's callout pops briefly.
    callouts: Vec<Callout>,
}
impl HitFx {
    /// Seconds since `id` was last hurt.
    fn last_hurt(&self, id: &str) -> f32 {
        let hurt = self.items.iter().filter(|h| h.target == id && h.age >= 0.0 && h.text.starts_with('-'));
        hurt.map(|h| h.age).fold(f32::INFINITY, f32::min)
    }

    /// How long until the blow on its way to `id` lands, if one is and none just has.
    fn on_its_way(&self, id: &str) -> Option<f32> {
        let on = || self.items.iter().filter(|h| h.target == id);
        if on().any(|h| (0.0..0.4).contains(&h.age)) {
            return None;
        }
        on().filter(|h| h.age < 0.0).map(|h| -h.age).min_by(f32::total_cmp)
    }

    /// Everyone mid-telegraph right now, with how long they have been winding up.
    ///
    /// A telegraph is a `flashing` callout — the same record that draws the shout bubble —
    /// rather than a second piece of state beside it. One source, so a creature cannot be
    /// shouting and not charging, or charging with nothing on screen to say why.
    fn charging(&self) -> impl Iterator<Item = (&str, f32)> {
        self.callouts
            .iter()
            .filter(|c| c.flashing)
            .map(|c| (c.combatant_id.as_str(), c.age))
    }
}

#[cfg(test)]
mod telegraph_tests {
    use super::*;

    /// A telegraph is a `flashing` callout and nothing else — one source, so a creature
    /// cannot be shouting without winding up, or winding up with nothing on screen saying
    /// why. An INSTANT ability's shout is not a telegraph and must not charge.
    #[test]
    fn only_a_telegraph_winds_up() {
        let mut fx = HitFx::default();
        let say = |fx: &mut HitFx, id: &str, flashing: bool, age: f32| {
            fx.callouts.push(Callout {
                combatant_id: id.into(),
                text: "x".into(),
                age,
                ttl: 3.0,
                flashing,
            });
        };
        say(&mut fx, "boss", true, 0.5);
        say(&mut fx, "runt", false, 0.5);
        let charging: Vec<&str> = fx.charging().map(|(id, _)| id).collect();
        assert_eq!(charging, vec!["boss"], "an instant shout was drawn as a wind-up");
        assert_eq!(fx.charging().next().map(|(_, age)| age), Some(0.5));
    }
}

struct Hit {
    target: String,
    text: String,
    color: Color,
    /// Below zero, it has yet to land.
    age: f32,
    /// Font-size multiplier — WEAK! hits pop bigger (screen-shaking flourish).
    scale: f32,
    /// How many live numbers already shared this target when it landed. An all-enemy
    /// ability resolves its whole sweep in one message, so without this every number
    /// would draw at the identical anchor and overstrike into noise.
    stack: u8,
}
impl HitFx {
    /// Say why an order was turned down, over the hero it was given to. The map's notice
    /// line is not drawn in a fight, so a refusal there looked like a dead key.
    fn refused(&mut self, battle: &BattleData, why: String) {
        let Some(hero) = battle.acting.iter().min().or(battle.your_ids.first()) else { return };
        self.callouts.retain(|c| c.combatant_id != *hero);
        self.callouts.push(Callout { combatant_id: hero.clone(), text: why, age: 0.0, ttl: 2.2, flashing: false });
    }
}

/// A monster's ability shout bubble (see `HitFx::callouts`).
struct Callout {
    /// Who shouted. One bubble per speaker, and the row it draws on comes from its
    /// place in the list.
    combatant_id: String,
    text: String,
    age: f32,
    ttl: f32,
    /// Telegraphs flash (channeling); instant callouts just fade.
    flashing: bool,
}
/// Tracks the "your turn!" pop: when a hero newly enters `BattleData::ready`, its
/// id gets a fading flash (see [`advance_atb_flash`]) that [`party_cell`] renders as
/// a quick brighten of the ATB bar + cell border.
#[derive(Resource, Default)]
struct AtbFlash {
    /// Heroes that were ready last frame, to detect the rising edge.
    prev: HashSet<String>,
    /// Active flashes: hero id → seconds elapsed (dropped past [`BattleFeel::atb_flash_ttl`]).
    age: HashMap<String, f32>,
}

/// UI state for the City (The Last City) hub screen.
#[derive(Resource, Default)]
struct CityUi {
    /// A transient district notice (e.g. a not-yet-built district's status).
    notice: String,
    /// Index into [`CITY_DISTRICTS`] the avatar is currently standing in (for the
    /// contextual interact prompt), or `None` when out in the open plaza.
    near: Option<usize>,
    /// True while the Apothecary's shelf is open (EC-2).
    shop_open: bool,
    /// True while the Forge & Alembic's recipe book is open (MS-1).
    craft_open: bool,
    /// True while the Vanguard Wall is lit — the board replaces the notice line
    /// until the player walks away or presses [E] again.
    board_open: bool,
    /// True while the Bounty Board's hunts are open (AD-4).
    hunts_open: bool,
    /// True while The Charterhouse is open (SOC-2).
    guild_open: bool,
    /// The card that is up at a delve's mouth.
    garden_card: Option<garden_first::Card>,
    /// True while the card with the delve conditions is up (`conditions`).
    conditions: bool,
    /// True while The Crystal Tower is open (DG-105), and which of its pages.
    library_open: bool,
    library_page: usize,
    /// Which side of the Bounty Board is facing you: the posted hunts, or the Den's own
    /// contracts. One district, two boards — the same flip the counter uses for buy/sell.
    bounty_tab: bool,
    /// The name being typed for the next loadout save. On `CityUi` rather than the
    /// panel so it survives the panel being rebuilt when the saved list changes.
    loadout_name: String,
    /// The saved party this field is RENAMING, if any — otherwise the field names the
    /// next save. One field, two jobs, and which one it is doing has to be state rather
    /// than a guess: "rename" used to mean "apply whatever happens to be typed here to
    /// this row", so clicking it on an empty field did nothing a player could see, and
    /// clicking it after typing renamed a party without ever saying which.
    loadout_rename: Option<String>,
    /// True while the Drill Yard's party picker is open (PT: choose the team you
    /// take down). Opens by itself the first time an account reaches town without a
    /// party of its own, so nobody dives with the newcomer default by accident.
    party_open: bool,
    /// Which class the Drill Yard's detail panel is describing — the last one
    /// hovered or clicked. Separate from the party itself, so you can read a class
    /// before deciding to field it.
    yard_focus: String,
}

impl CityUi {
    /// Shut every counter. ONE place, because "close whatever is open" was written out
    /// longhand at each exit and the claims board was missing from one of them — which
    /// left it with no way out at all once travel stopped you having to walk away.
    /// A new panel adds its flag here and every exit learns about it at once.
    pub(crate) fn close_counters(&mut self) {
        self.shop_open = false;
        self.craft_open = false;
        self.board_open = false;
        self.hunts_open = false;
        self.guild_open = false;
        self.garden_card = None;
        self.conditions = false;
        self.library_open = false;
        self.bounty_tab = false;
        self.notice.clear();
    }

    /// Whether any counter currently owns the screen.
    pub(crate) fn any_counter_open(&self) -> bool {
        self.shop_open
            || self.craft_open
            || self.board_open
            || self.hunts_open
            || self.guild_open
            || self.library_open
            || self.garden_card.is_some()
            || self.conditions
    }
}

/// Which way the counter is facing.
/// UI state, so it lives apart from [`ShopData`], which holds only the server's answer.
#[derive(Resource, Default)]
pub(crate) struct ShopSelling(pub ShopSide);

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) enum ShopSide {
    #[default]
    Buy,
    SellMaterials,
    SellGear,
}

/// The recipe book and the Forge's own selection, for the Forge & Alembic (MS-1).
#[derive(Resource, Default)]
pub(crate) struct CraftData {
    pub recipes: Vec<meld_client::net::RecipeLine>,
    pub loaded: bool,
    /// Which recipe row the cursor sits on.
    pub cursor: usize,
    /// Which equipment slot the Forge half would make.
    pub slot: usize,
    /// Who a new piece is for, out of `classes`.
    pub wearer: usize,
    pub classes: Vec<&'static str>,
    /// What the anvil asks, from the server.
    pub prices: meld_proto::realtime::run::WorkPrices,
    /// Mending is left to the smith, at the smith's price.
    pub hired: bool,
    /// Whether the next forge quenches the piece in a trophy.
    pub catalyze: bool,
    /// Which Vault piece is on the bench for the smith's two services (reroll, repair).
    pub bench: usize,
    /// The last thing the workshop said — a made item, or why it refused.
    pub last: String,
    /// Which side of the counter is turned to you.
    ///
    /// Repair had no screen of its own: the smith's bench held ONE piece at a time, cycled
    /// with left/right, and `[P]` mended whatever happened to be sitting on it. So the
    /// question a player actually arrives with — *which of my things are worn down, and
    /// which should I spend on* — could only be answered by pressing a key through the
    /// whole Vault one piece at a time, and the key was printed on the side you were
    /// already on. It is a side of the counter now, listing every piece that can take a
    /// repair with its durability, which is the same shape the Broker's Buy/Sell pair has.
    pub side: ForgeSide,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) enum ForgeSide {
    #[default]
    Recipes,
    Gear,
    Repair,
    BreakDown,
}

/// The slots the Forge half cycles through, in loadout order.
pub(crate) const FORGE_SLOTS: [&str; 6] =
    ["main_hand", "off_hand", "head", "chest", "legs", "accessory"];

/// A short-lived line of feedback for something the player just tried and the server
/// refused. With walk-into interactions a refusal could be silent — you simply kept
/// walking — but **[E] is a button**, and a button that does nothing reads as broken.
/// The server already writes good refusals ("The vault is sealed — defeat the boss
/// first."); this is where they get seen.
#[derive(Resource, Default)]
pub(crate) struct Notice {
    pub(crate) text: String,
    /// Client-clock seconds after which it fades.
    pub(crate) until: f64,
}

impl Notice {
    pub(crate) fn say(&mut self, text: impl Into<String>, now: f64) {
        self.text = text.into();
        self.until = now + NOTICE_SECS;
    }
    pub(crate) fn live(&self, now: f64) -> Option<&str> {
        (now < self.until && !self.text.is_empty()).then_some(self.text.as_str())
    }
}

/// How long a refusal stays on screen.
pub(crate) const NOTICE_SECS: f64 = 3.5;

/// The Apothecary's shelf as last read from `GET /v1/vendors/apothecary` (EC-2).
#[derive(Resource, Default)]
pub(crate) struct ShopData {
    pub vendor: String,
    pub items: Vec<meld_client::net::ShopLine>,
    /// The Requisition's plain-gear stock, shown in the same panel: one shop button,
    /// both halves of "spend chits to make the next dive easier" (EC-2).
    pub gear: Vec<meld_client::net::GearShopLine>,
    /// What the Broker pays per material — the SELL side of the same counter (MS-1).
    pub quotes: Vec<meld_client::net::BrokerQuote>,
    pub loaded: bool,
}

/// The live Vanguard Board as last read from `GET /v1/leaderboards/vanguard`
/// (P1-1) — what the Vanguard Wall in Last City displays.
/// PT-2: the account's saved party loadouts, as last read from the server.
#[derive(Resource, Default)]
pub(crate) struct LoadoutData {
    pub list: Vec<meld_client::net::LoadoutLine>,
    pub loaded: bool,
}

/// The Den's bounty board as last read from `GET /v1/bounties` (AD-4) — what the menu's
/// Quests column shows.
#[derive(Resource, Default)]
pub(crate) struct BountyData {
    pub rank: i32,
    pub rank_title: String,
    pub rank_xp_to_next: i64,
    pub notice: String,
    pub active: Vec<meld_client::net::BountyLine>,
    pub history: Vec<meld_client::net::BountyLine>,
    pub loaded: bool,
}

#[derive(Resource, Default)]
pub(crate) struct HuntBoardData {
    pub hunts: Vec<meld_client::net::HuntLine>,
    pub loaded: bool,
    /// Which row the detail column is describing.
    pub cursor: usize,
}

/// SC-9 — the worlds you can dive into, as last read from `GET /v1/worlds`.
///
/// The whole point of the browser is that you no longer need somebody to read a seed out
/// to you: the list IS the discovery. `asked` keeps the lobby screen from re-fetching
/// every frame — a browser that refires on each redraw is a request storm.
#[derive(Resource, Default)]
pub(crate) struct WorldListData {
    pub(crate) worlds: Vec<crate::net::WorldLine>,
    pub(crate) asked: bool,
}

#[derive(Resource, Default)]
pub(crate) struct VanguardBoardData {
    pub season: i32,
    pub entries: Vec<meld_client::net::VanguardLine>,
    /// The caller's own rank this season, when they are on the page.
    pub you: Option<i32>,
    pub loaded: bool,
    /// The delve boards, once read. They also say which boards the Wall shows.
    pub delves: Option<meld_proto::http::DelveBoardsResponse>,
    /// Which delve board is up: `delve * 2`, plus one for fastest clear.
    pub tab: usize,
    /// The season's guilds are up instead.
    pub guilds: bool,
}

#[derive(Resource, Default)]
struct EndInfo {
    outcome: String,
    banked: usize,
    /// Chits banked (extracted) or forfeited (died) with this run.
    chits: i64,
    /// Count of gear pieces banked to the Vault on extraction.
    gear: usize,
    /// What was banked (gear name or item kind, count), listed after a guided dive.
    haul: Vec<(String, i32)>,
    /// The run that ended was a guided dive.
    guided: bool,
    /// Over, with the last fight's cards still up ([`ending::after_the_cards`]).
    waiting: bool,
    /// What the last fight cost in gear durability, `(hero name, points, ephemeral pieces
    /// burned)` per hero that fell (GR-2). Shown on the DEATH screen above all: a wipe is
    /// where the bill is largest, so it is where the player most needs to see it.
    worn: Vec<(String, i32, Vec<String>)>,
}

/// A loot report banner shown for a few seconds after a battle victory or a
/// treasure chest opening (XP/chits/items/gear gained). `xp` is `None` for a
/// chest (no XP line shown) and `Some` for a battle.
#[derive(Resource, Default)]
struct LootReport {
    active: bool,
    title: String,
    xp: Option<i64>,
    /// The award's breakdown: what the encounter pays flat, then each named multiplier
    /// as a signed percentage. Empty for a payout that is not a fight (a chest).
    xp_base: i64,
    xp_bonuses: Vec<(String, i32)>,
    chits: i64,
    items: Vec<(String, i32)>,
    /// `(name, insurance)` per piece. The WORD travels with the name because this card is
    /// where a player decides what to risk next, and an Ephemeral piece that reads as an
    /// ordinary drop is an item they will lose without ever having been told it was
    /// temporary (`GR-6`).
    gear: Vec<(String, meld_proto::enums::Insurance)>,
    /// The COST half of the card: `(hero name, durability points, ephemeral pieces burned)`
    /// per hero that fell. A report that lists only what you gained is a report that hides
    /// the price — and the ephemeral half of that price can be a whole build.
    worn: Vec<(String, i32, Vec<String>)>,
    elapsed: f32,
    /// This report is the end of a FIGHT, so it is shown on the battle screen and
    /// the walk back to the overworld waits for it to be dismissed. The tally for a
    /// fight belongs on the screen the fight happened on, not on top of a world you
    /// are already walking around in.
    gate_return: bool,
    /// The fight had a named boss in it, which earns the bigger victory theme (`music.rs`).
    boss: bool,
    floor: Option<FloorCard>,
}

/// How a delve floor went, on the card that pays for it.
#[derive(Clone, PartialEq, Eq, Hash)]
struct FloorCard {
    grade: String,
    quip: &'static str,
    /// What was counted, and what it came to.
    lines: Vec<(&'static str, String)>,
}

impl FloorCard {
    fn of(s: &meld_proto::realtime::run::FloorBeaten, quip: &'static str) -> Self {
        let mut lines = vec![
            ("Packs beaten", format!("{} of {}", s.beaten, s.packs)),
            ("Damage dealt", s.dealt.to_string()),
            ("Damage taken", s.taken.to_string()),
            ("Time", format!("{}:{:02}", s.secs / 60, s.secs % 60)),
            ("Falls", s.falls.to_string()),
            ("Traps set off", s.traps_sprung.to_string()),
            ("Traps disarmed", s.traps_disarmed.to_string()),
        ];
        if let Some(pay) = s.bounty {
            lines.push(("Bounty", if pay > 0 { format!("{pay} chits") } else { "not done".into() }));
        }
        FloorCard { grade: s.grade.clone(), quip, lines }
    }
}

impl LootReport {
    /// Raise the card, setting EVERY field from scratch.
    ///
    /// The resource outlives the report it last showed, so an arm that sets only the
    /// fields it cares about inherits the rest: a chest opened after a costly fight
    /// showed that fight's durability line over its treasure. A constructor cannot
    /// forget a field the way three call sites can.
    pub(crate) fn raise(
        &mut self,
        title: &str,
        xp: Option<i64>,
        chits: i64,
        items: Vec<(String, i32)>,
        gear: Vec<(String, meld_proto::enums::Insurance)>,
    ) {
        *self = LootReport {
            active: true,
            title: title.to_string(),
            xp,
            xp_base: 0,
            xp_bonuses: Vec::new(),
            chits,
            items,
            gear,
            worn: Vec::new(),
            elapsed: 0.0,
            gate_return: false,
            boss: false,
            floor: None,
        };
    }
}

/// Paces MoveIntents at a fixed cadence (see [`MOVE_INTENT_HZ`]) so walk speed
/// is independent of render frame rate. `acc` banks elapsed time between sends.
#[derive(Resource, Default)]
struct MoveClock {
    acc: f32,
}

/// **The move intents we have sent that the server has not yet confirmed.**
///
/// ⚠️ **THE LOCAL AVATAR USED TO RENDER AT THE SERVER'S POSITION**, chased exponentially,
/// so pressing a key cost a whole round trip before anything moved: ~25 ms of send
/// quantisation at [`MOVE_INTENT_HZ`], ~50 ms of mean tick, ~62 ms of the chase's own
/// settle. Reported from play as the overworld "waiting to send the move and hear back
/// that it was OK", which is exactly what it was doing.
///
/// The protocol had three quarters of the answer already — `MoveIntent` carries
/// `input_seq`, the avatar stores `last_input_seq` — and the missing quarter was the
/// snapshot never saying which input it reflected. With that on the wire, the client
/// keeps what it has sent, drops what the server confirms, and REPLAYS the rest on top
/// of the authoritative position. The avatar then moves on the frame the key goes down.
///
/// ⚠️ **`seq` MIRRORS THE NET WORKER'S OWN COUNTER RATHER THAN BEING TOLD IT.** The worker
/// stamps `input_seq` at send time and `emit_move` is the only sender in the game (the
/// `smoke` binary has its own transport), so counting sends here matches exactly. If that
/// ever gains a second sender, this silently drifts — and the drift renders as an avatar
/// running permanently ahead of itself.
#[derive(Resource, Default)]
struct Predict {
    seq: u32,
    pending: std::collections::VecDeque<(u32, Vec2)>,
    /// The ack from the last snapshot, so a stalled one can be recognised.
    last_ack: u32,
    /// Consecutive snapshots that did not move `last_ack` while inputs were outstanding.
    stale: u8,
    /// How far ONE acknowledged intent moved the avatar, in world units.
    ///
    /// ⚠️ **DERIVED FROM THE ACKS, NEVER FROM A CLOCK.** The replay's lead shrinks by
    /// `n x step` when a snapshot acknowledges `n` intents, while the authoritative
    /// position advances by `n x true_step`; those cancel only if the estimate is exact.
    /// The first cut scaled by `OwInterp::speed`, which is distance over a RECEIPT
    /// INTERVAL — so network jitter entered the estimate, and an overestimate of a few
    /// percent left a small BACKWARD step at every snapshot. That is invisible as motion
    /// and highly visible as facing: `animate_chars` takes the 8-way facing from
    /// frame-to-frame movement over a 2e-3 threshold, so the avatar turns round and
    /// "points the way you came from".
    ///
    /// Position-delta over intents-acknowledged has no clock in it at all, and is exactly
    /// the quantity the replay needs.
    step: f32,
    /// The authoritative position at the previous ack, to difference against.
    last_pos: Option<Vec2>,
}

/// Snapshots the ack may fail to advance before the history is abandoned as desynced.
/// ~1 s at the 10 Hz snapshot rate. This is the ONLY thing that clears the queue early:
/// releasing the key must not, because a sent intent is still going to be applied and
/// dropping it snaps the avatar backwards (see `emit_move`).
const PREDICT_STALE_SNAPSHOTS: u8 = 10;

/// Most intents that may be replayed at once. A stalled connection must not fling the
/// avatar across the map: past this the honest thing is to stop predicting and let the
/// server be right. 8 x (1/20 s) x 6 u/s = 2.4 units, about a third of a stride.
const PREDICT_MAX_REPLAY: usize = 8;

/// When true, the client self-drives the loop against the real server.
#[derive(Resource)]
struct Autoplay(bool);

/// When true (`?city` / `MELD_CITY`), the client connects but parks in The Last City
/// (the hub) instead of auto-diving — for screenshotting / iterating on the city.
#[derive(Resource)]
struct CityIdle(bool);

/// Offline render demo: scripts canned data through the real rendering systems
/// (no server). Used to show the Overworld/Battle screens where a live WS isn't
/// available.
#[derive(Resource)]
struct Demo {
    on: bool,
    t: f32,
    started: bool,
}

// -------------------------------------------------------- battle command ---

/// Which page of the battle command window is showing. FF/Lufia-style: the root
/// commands, a Skill / Item sub-list, the Psyker Manifestation list, and the dynamic
/// Target / Revoke pickers (whose rows come from live battle state, not [`menu_entries`]).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum MenuLevel {
    #[default]
    Root,
    Skills,
    Items,
    /// Psyker: the Manifestation list (shaped like the Skill list). Selecting one
    /// casts it, or reinforces it if already active.
    Manifest,
    /// Psyker: pick which active Manifestation to end.
    Revoke,
    /// Pick which combatant the pending action hits (enemy or ally).
    Target,
}

/// What selecting a menu row does.
#[derive(Clone, Copy)]
enum EntryAction {
    Attack,
    Defend,
    OpenSkills,
    OpenItems,
    Skill(&'static str), // skill_kind
    Item(&'static str),  // item_id
    /// Psyker: open the Manifestation list.
    OpenManifest,
    /// Psyker: open the Revoke picker (active Foci).
    OpenRevoke,
    /// Psyker: cast or reinforce this manifestation kind (verb inferred from whether
    /// it is already active).
    Manifest(&'static str),
    /// Psyker: hold — let the active Foci tick.
    Hold,
    /// Flee the encounter (self-cast on the active hero).
    Flee,
    Back,
}

impl EntryAction {
    /// The registry ability this row commands, if it commands one. A Psyker's
    /// Manifest rows are abilities too — they are the whole class.
    fn skill_key(&self) -> Option<&'static str> {
        match self {
            EntryAction::Skill(k) | EntryAction::Manifest(k) => Some(k),
            _ => None,
        }
    }
}

/// One selectable row in the command window.
struct MenuEntry {
    /// Owned, because an item row carries its count ("Bloom Salve x2").
    label: String,
    action: EntryAction,
    /// What this row DOES, shown under the menu while it is selected. Comes from
    /// the shared registry, so the tooltip cannot drift from what the server
    /// resolves. Empty for rows that need no explanation (Back, Flee).
    tooltip: String,
    /// False when picking this row would only get the hero refused (out of
    /// Adrenaline, or a once-per-battle call already spent) — greyed out and
    /// inert rather than submitted and stalled for the rest of the fight, since
    /// the server's refusal never resolves the hero's turn (see `select_entry`).
    enabled: bool,
    /// Hunter skills only: what this row costs in banked Adrenaline, shown as a
    /// right-aligned "N AP" badge so the cost to build toward reads at a glance.
    adrenaline_cost: Option<i32>,
}

/// The class's kit as menu rows, keeping only what the hero has leveled into. Read
/// straight from the shared registry: the name, the order, the unlock level and the
/// tooltip are all one definition (`meld_proto::skills`). `adrenaline` is the active
/// hero's current banked amount, checked against `roster`'s per-skill Hunter costs.
fn skill_entries(
    class: &str,
    hero_level: i32,
    spent: &[String],
    roster: &PartyRoster,
    adrenaline: i32,
) -> Vec<MenuEntry> {
    meld_proto::skills::skills_for_class_at(class, hero_level)
        .into_iter()
        .map(|d| {
            // A once-per-battle call that has been made says so on the row. The server
            // refuses it either way; this is so the player is not left guessing why.
            let gone = meld_proto::skills::is_once_per_battle(d.key)
                && spent.iter().any(|s| s == d.key);
            let cost = roster.adrenaline_cost(d.key);
            let affordable = cost.map(|c| c <= adrenaline).unwrap_or(true);
            MenuEntry {
                label: if gone {
                    format!("{} (spent)", d.name)
                } else {
                    d.name.to_string()
                },
                action: EntryAction::Skill(d.key),
                tooltip: d.description.to_string(),
                enabled: !gone && affordable,
                adrenaline_cost: cost,
            }
        })
        .collect()
}

/// The rows shown at a given menu level. For a Psyker the root is `Focus / Revoke /
/// Hold` and the Manifest page lists the manifestations unlocked at `hero_level`. The
/// dynamic pages (Target, Revoke) draw their rows from live battle state instead
/// ([`BattleMenu::rows`]), so they return empty here.
/// Build the command menu for one page. `held` is the run backpack as
/// `(item_kind, quantity)` — the Items page is built from what the party ACTUALLY
/// carries, so it can never offer a potion the server will refuse.
fn menu_entries(
    level: MenuLevel,
    class: &str,
    hero_level: i32,
    held: &[(String, i32)],
    // The acting hero's `spent:<skill>` tokens, so a once-per-battle call that is gone
    // says so on its row instead of only being refused when pressed.
    spent: &[String],
    // The Foci that hero is currently holding, which is what makes an ASPECT castable.
    foci: &[String],
    // Hunter Adrenaline costs + the active hero's current banked amount, so a skill
    // it can't afford greys out instead of stalling the hero's turn (`skill_entries`).
    roster: &PartyRoster,
    adrenaline: i32,
) -> Vec<MenuEntry> {
    let e = |label: &str, action| MenuEntry {
        label: label.to_string(),
        action,
        tooltip: String::new(),
        enabled: true,
        adrenaline_cost: None,
    };
    // ⚠️ DEFEND BUYS TEMPO TOO, and nothing said so. The row halves the next blow
    // AND braces the hero — its gauge fills faster until its own next turn — which
    // is what makes guarding a play rather than the thing you press when you have
    // given up. No magnitudes: both live in `[battle]` and this workspace has no
    // balance loader (a registry ability rides its numbers over on `run.party`;
    // Defend is a menu row, not a registry ability).
    let guard = MenuEntry {
        tooltip: "Guard: halve the next blow, and charge faster until your next turn.".to_string(),
        ..e("Defend", EntryAction::Defend)
    };
    match level {
        MenuLevel::Root if class == "psyker" => vec![
            e("Focus", EntryAction::OpenManifest),
            guard,
            e("Revoke", EntryAction::OpenRevoke),
            e("Hold", EntryAction::Hold),
            e("Flee", EntryAction::Flee),
        ],
        // ⚠️ **THE INDEX IS THE CONTRACT.** `battle_radial::SLOTS` places a chip per index and
        // `menu_click` fires whatever index the chip carries, so reordering this list points
        // every chip at a different verb — silently. 0 Attack, 1 Defend, 2 Item, 3 Skill,
        // 4 Flee, and a test in `battle_radial` holds the arc to covering exactly these.
        MenuLevel::Root => vec![
            e("Attack", EntryAction::Attack),
            guard,
            e("Item", EntryAction::OpenItems),
            e("Skill", EntryAction::OpenSkills),
            e("Flee", EntryAction::Flee),
        ],
        // Skills unlock as the hero levels; a locked one is simply hidden (the
        // server would reject it anyway). The rows — names, order, unlock levels and
        // tooltips — all come from `meld_proto::skills`, so a class's kit is defined
        // in exactly one place instead of once per surface.
        MenuLevel::Skills => {
            let mut v = skill_entries(class, hero_level, spent, roster, adrenaline);
            v.push(e("Back", EntryAction::Back));
            v
        }
        // GR-4: only the potions the party is carrying, with counts. The old page
        // offered a fixed "Salve"/"Elixir" pair — and "salve" is not even a real item
        // kind, so that row could only ever come back "Out of salve".
        MenuLevel::Items => {
            let mut v: Vec<MenuEntry> = meld_proto::consumables::CONSUMABLES
                .iter()
                .filter_map(|def| {
                    let qty = held
                        .iter()
                        .find(|(kind, _)| kind == def.key)
                        .map(|(_, q)| *q)
                        .unwrap_or(0);
                    (qty > 0).then(|| MenuEntry {
                        label: format!("{} x{qty}", def.name),
                        action: EntryAction::Item(def.key),
                        tooltip: def.description.to_string(),
                        enabled: def
                            .only_class
                            .is_none_or(|only| meld_proto::equipment::class_from_key(class) == Some(only)),
                        adrenaline_cost: None,
                    })
                })
                .collect();
            if v.is_empty() {
                v.push(e("(no potions)", EntryAction::Back));
            }
            v.push(e("Back", EntryAction::Back));
            v
        }
        MenuLevel::Manifest => {
            // Manifestations carry their tooltip like every other ability now. An ASPECT
            // is listed under the Focus it deepens and ONLY while that Focus is held — the
            // engine refuses it otherwise, and a row that costs a turn to be told no is
            // the thing this menu exists to prevent. It also teaches the chain: hold
            // Gravity Well and Gravity appears beneath it.
            fn row(d: &'static meld_proto::skills::SkillDef, depth: usize) -> MenuEntry {
                MenuEntry {
                    label: format!("{}{}", "  ".repeat(depth), d.name),
                    action: EntryAction::Manifest(d.key),
                    tooltip: d.description.to_string(),
                    enabled: true,
                    adrenaline_cost: None,
                }
            }
            fn push_aspects(
                v: &mut Vec<MenuEntry>,
                parent: &str,
                depth: usize,
                hero_level: i32,
                foci: &[String],
            ) {
                if !foci.iter().any(|k| k == parent) {
                    return;
                }
                for a in meld_proto::skills::aspects_of(parent) {
                    if hero_level < a.unlock {
                        continue;
                    }
                    v.push(row(a, depth));
                    push_aspects(v, a.key, depth + 1, hero_level, foci);
                }
            }
            let mut v: Vec<MenuEntry> = Vec::new();
            for d in meld_proto::skills::skills_for_class_at("psyker", hero_level) {
                v.push(row(d, 0));
                push_aspects(&mut v, d.key, 1, hero_level, foci);
            }
            v.push(e("Back", EntryAction::Back));
            v
        }
        // Rows come from `BattleMenu::rows`; rendered/selected specially.
        MenuLevel::Target | MenuLevel::Revoke => Vec::new(),
    }
}

/// Battle command-window state: which page, and the highlighted row. `dirty`
/// asks [`rebuild_command_menu`] to respawn the rows (only on a page change, so
/// button entities persist within a page and clicks/taps register).
#[derive(Resource, Default)]
struct BattleMenu {
    level: MenuLevel,
    cursor: usize,
    dirty: bool,
    /// The action waiting for a target: `(actor id, order kind)`. Set when a command
    /// that needs a target is chosen; consumed when a Target row is picked.
    pending: Option<(String, QueuedKind)>,
    /// Dynamic rows for the Target/Revoke pages: `(display label, value)`. The value
    /// is a combatant id (Target) or a manifestation kind (Revoke).
    rows: Vec<(String, String)>,
    /// Signature of the last-rendered command panel (shown?, active hero, page).
    /// `rebuild_command_menu` respawns only when this changes, so a button's
    /// `Pressed`/`Hovered` survives across frames within one stable state.
    sig: String,
}

// ------------------------------------------------------------- marker(s) ---

#[derive(Component)]
struct JoinRoot;
#[derive(Component)]
struct OverworldRoot;
/// Immediate-mode enemy panel + battle banner (top of the screen).
#[derive(Component)]
struct BattleScene;
/// Persistent command window (bottom-right); rebuilt only on page change.
#[derive(Component)]
struct CommandWindow;
/// One clickable row in the command window, tagged with its index.
#[derive(Component)]
struct MenuRow {
    index: usize,
}
/// The tappable auto-battle toggle in the command window (keyboard: T).
#[derive(Component)]
struct AutoBattleButton;

/// A clickable party HUD cell: tapping it makes that hero the one the command panel
/// is giving orders to (if it's alive and hasn't locked an action yet). The
/// touch-friendly way to pick WHICH ready hero to command.
#[derive(Component)]
struct PartyCellButton {
    id: String,
}
/// Immediate-mode overlay holding floating hit numbers.
#[derive(Component)]
struct HitFxRoot;
/// Immediate-mode root for an overworld overlay (inventory / level-up).
#[derive(Component)]
struct OverlayRoot;
/// "Put on", for the piece in hand: over HTTP for a Vault item, over WS for run loot
/// ([`GearSource`]).
#[derive(Component)]
struct GearButton {
    gear_id: String,
    source: GearSource,
    target_hero_slot: usize,
    /// The off-hand item that has to come off first for this (two-handed) item.
    free_first: Option<String>,
    /// Found pieces that would keep a stored one set aside, so they come off with the press.
    put_down: Vec<String>,
    /// Already on this hero in the Vault, so there is nothing to ask the Vault for.
    banked_on: bool,
}
/// A category row on the Equip tab's main screen ("Weapon", "Armor",
/// "Accessory"). Clicking opens the picker screen for that category.
#[derive(Component)]
struct CategoryButton {
    category: &'static str,
    member: usize,
}
/// The picker screen's explicit "remove" row: clicking clears whatever the
/// hero currently has equipped in `category` (both Vault and run-loot) and
/// closes back to the main screen.
#[derive(Component)]
struct PickerUnequipButton {
    category: &'static str,
    member: usize,
}
/// The picker screen's "back" control: clicking closes it without changing
/// anything, returning to the main Equip screen (mirrors pressing Escape).
#[derive(Component)]
struct PickerBackButton;
/// A per-hero front/back-row toggle on the party screen. Clicking flips the row and
/// sends [`ClientCmd::SetFormation`]; `back_row` is the hero's current rank.
#[derive(Component)]
struct FormationButton {
    slot: i32,
    back_row: bool,
}
/// A "Withdraw" button on a material row in the Items tab: takes 1 unit out of
/// the Vault into the pending-backpack queue for the next dive.
#[derive(Component)]
struct WithdrawButton {
    item_kind: String,
}
#[derive(Component)]
struct EndedRoot;
/// Root of the City (The Last City) HUD (2D overlay).
#[derive(Component)]
struct CityRoot;
/// Any 3D entity of the walkable city scene (ground, buildings, props, avatar).
#[derive(Component)]
struct CityScene;
/// The walkable player avatar in the city (moved locally, no server).
#[derive(Component)]
pub(crate) struct CityPlayer;
/// The City's status/prompt line (dive prompts + district notices).
#[derive(Component)]
struct CityStatusText;
#[derive(Component)]
struct StatusText;

/// A sprite representing an overworld entity, tagged by its server id.
#[derive(Component)]
struct WorldEntity(String);

/// Toggle for showing the whole party (the lead + its heroes) trailing you in the
/// overworld, instead of just the lead avatar. Flipped from the party/inventory
/// screen or with `P` (see [`toggle_party_view`] / [`sync_party_followers`]).
#[derive(Resource)]
struct PartyView {
    show: bool,
}

impl Default for PartyView {
    fn default() -> Self {
        // ON by default. You command a party, and a lone avatar walking a maze that four
        // heroes are fighting in is the wrong read of what the game is; [P] is there to
        // turn the entourage OFF when it is in the way, not to opt into it.
        PartyView { show: true }
    }
}

/// One of the lead's heroes, drawn trailing them in the overworld when [`PartyView`]
/// is on. Purely cosmetic (client-side): the server still tracks one avatar per
/// player. `slot` is its party index (1..) and its trailing position in formation.
#[derive(Component)]
struct PartyFollower {
    slot: usize,
}

/// The overworld HUD line that reports distance + current biome.
#[derive(Component)]
struct HudText;

/// Root of the co-op lobby screen.
#[derive(Component)]
struct LobbyRoot;
/// The lobby screen's dynamic body (member list / join prompt).
#[derive(Component)]
struct LobbyBody;

// ---------------------------------------------------------------- setup ----

/// The single lit ground plane (recoloured to the current biome as you travel).
#[derive(Component)]
struct WorldGround;

/// The HD-2D file channel, run in every screen: hot-reload the look params from
/// `/tmp/meld-look.json` when they change, and honour a screenshot request. Lets
/// the look be tuned + captured hands-free on a live native window.
fn hd2d_remote(
    mut commands: Commands,
    mut look: ResMut<hd2d::Look>,
    mut watch: ResMut<hd2d::LookWatch>,
    time: Res<Time>,
    canvas: Option<Res<offscreen::Canvas>>,
    mut next_poll: Local<f32>,
) {
    // The file channel is a dev loop, not a frame's work: two `fs::metadata` syscalls a
    // frame were the price of hot-reloading the look. Polled a few times a second instead —
    // a screenshot request or a `LOOK_FILE` edit landing a quarter-second late is nothing.
    let now = time.elapsed_secs();
    if now < *next_poll {
        return;
    }
    *next_poll = now + if canvas.is_some() { 0.02 } else { 0.25 };
    hd2d::reload_look(&mut look, &mut watch);
    hd2d::maybe_screenshot(&mut commands, offscreen::shot(canvas.as_deref()));
}












#[cfg(test)]
mod tests {
    use super::*;

    fn cv(id: &str, is_player: bool, hp: i32, max_hp: i32, statuses: &[&str]) -> CombatantView {
        CombatantView {
            id: id.into(),
            name: id.into(),
            hp,
            max_hp,
            gauge: 0.0,
            is_player,
            player_id: is_player.then(|| id.into()),
            level: 5,
            statuses: statuses.iter().map(|s| s.to_string()).collect(),
        }
    }

    /// A battle with two heroes we control, a co-op ally who joined (not in `your_ids`),
    /// and two enemies of differing health.
    fn battle() -> BattleData {
        BattleData {
            your_ids: vec!["h1".into(), "h2".into()],
            combatants: vec![
                cv("h1", true, 40, 40, &["class:explorer"]),
                cv("h2", true, 12, 40, &["class:resonant"]), // most wounded ally
                cv("ally", true, 30, 40, &["class:explorer"]), // joined co-op hero
                cv("m1", false, 100, 100, &["faction:beast"]),
                cv("m2", false, 40, 100, &["faction:beast"]),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn auto_battle_keeps_its_manners_at_slakes_table() {
        use crate::battle::mind_manners;
        let strike = |t: &str| Order { kind: QueuedKind::Attack, target: Some(t.into()) };
        let mut b = battle();
        b.combatants[3] = cv("m1", false, 100, 100, &["plate:1:2"]);
        b.combatants[0] = cv("h1", true, 40, 40, &["served"]);
        for h in ["h1", "h2"] {
            b.queued.insert(h.into(), strike("m1"));
            b.by_auto.insert(h.into());
        }
        mind_manners(&mut b);
        assert_eq!(b.queued["h1"].target.as_deref(), Some("m2"), "one who has struck him strikes somebody else");
        assert_eq!(b.queued["h2"].target.as_deref(), Some("m1"));
        b.combatants.pop();
        b.queued.insert("h1".into(), strike("m1"));
        mind_manners(&mut b);
        assert!(matches!(b.queued["h1"].kind, QueuedKind::Defend), "or guards, with nobody else there");

        let mut b = battle();
        b.combatants[1] = cv("h2", true, 12, 40, &["held"]);
        b.combatants[4] = cv("m2", false, 40, 100, &["courses:1:3"]);
        for h in ["h1", "h2"] {
            b.queued.insert(h.into(), strike("m1"));
            b.by_auto.insert(h.into());
        }
        mind_manners(&mut b);
        assert_eq!(b.queued["h1"].target.as_deref(), Some("m2"), "a guest is sent off first");
        assert!(matches!(b.queued["h2"].kind, QueuedKind::Defend), "a hero in a chair's grip guards");
    }

    /// **THE PANEL ONLY OPENS WHEN SOMEBODY IS WAITING ON YOU.** It used to fall back to
    /// "any un-ordered live hero", so the command window sat on screen for the whole fight
    /// asking a hero with a quarter-full gauge what it would like to do in six seconds.
    #[test]
    fn nobody_is_commanded_until_a_gauge_fills() {
        let mut b = battle();
        assert_eq!(pick_active(&b), None, "no full gauge, no panel");
        b.ready.insert("h2".into());
        assert_eq!(pick_active(&b).as_deref(), Some("h2"), "the hero whose turn came up");
    }

    #[test]
    fn a_refused_order_hands_the_wheel_back() {
        let mut b = BattleData { your_ids: vec!["h1".into()], ..default() };
        b.acting.insert("h1".into());
        assert!(!battle::commandable(&b, "h1"));
        b.turn_is("h1".into());
        assert!(battle::commandable(&b, "h1"));
    }

    /// A hero that has locked an order has nothing left to decide, and one whose order is
    /// mid-round-trip (`acting`) is already swinging — the panel must not reopen over
    /// either of them.
    #[test]
    fn a_committed_hero_is_not_asked_again() {
        let mut b = battle();
        b.ready.insert("h1".into());
        b.queued.insert("h1".into(), Order { kind: QueuedKind::Attack, target: Some("m1".into()) });
        assert_eq!(pick_active(&b), None, "an ordered hero is not commandable");
        b.queued.remove("h1");
        b.acting.insert("h1".into());
        assert_eq!(
            pick_active(&b),
            None,
            "a hero whose order is in flight must not flicker the panel back up"
        );
    }

    /// TAB (and a tap on a party cell) may only reach a hero the panel would actually
    /// draw — offering one it would then refuse is a dead keypress.
    #[test]
    fn tab_only_reaches_a_hero_that_is_waiting() {
        let mut b = battle();
        b.ready.insert("h1".into());
        b.active = Some("h1".into());
        assert_eq!(next_commandable(&b), None, "h2's gauge is still filling");
        b.ready.insert("h2".into());
        assert_eq!(next_commandable(&b).as_deref(), Some("h2"));
    }

    /// A dead hero owns no turn, however full its gauge was when it fell.
    #[test]
    fn a_fallen_hero_is_never_commanded() {
        let mut b = battle();
        if let Some(c) = b.combatants.iter_mut().find(|c| c.id == "h1") {
            c.hp = 0;
        }
        b.ready.insert("h1".into());
        assert_eq!(pick_active(&b), None);
    }

    /// **RED STRIKES, BLUE IS A SKILL, GREEN MENDS** — and the orb over a body wears the same
    /// colour the wedge that chose the order does, because they are the same constants.
    ///
    /// ⚠️ **AN ORDER'S COLOUR COMES FROM ITS SIDE, NOT ITS NAME.** The obvious reading is "a
    /// skill is blue", and it is wrong for half the roster: the Resonant's whole kit is
    /// skills, aimed at allies, and a blue orb over a hero you are about to heal says the
    /// wrong thing about what is coming. Asking `order_side` also keeps this from becoming
    /// the hand-written list of ability keys this repo has already had to delete twice.
    #[test]
    fn an_order_wears_its_intent_and_takes_it_from_the_side_it_lands_on() {
        use crate::battle::intent_hue;
        use crate::battle_radial::{INTENT_MEND, INTENT_SKILL, INTENT_STRIKE};
        assert_eq!(intent_hue(QueuedKind::Attack), INTENT_STRIKE);
        assert_eq!(intent_hue(QueuedKind::Skill("power_strike")), INTENT_SKILL);
        // The mender's rows: skills every one, and care rather than harm.
        assert_eq!(intent_hue(QueuedKind::Skill("transfuse")), INTENT_MEND);
        assert_eq!(intent_hue(QueuedKind::Skill("regen_boon")), INTENT_MEND);
        // A bottle is always poured into somebody.
        assert_eq!(intent_hue(QueuedKind::Item("salve")), INTENT_MEND);
        // A Psyker's Foci take the same rule: what it lands on decides.
        assert_eq!(intent_hue(QueuedKind::Focus("cast", "gravity_well")), INTENT_SKILL);
        // ⚠️ And the three must be TELLABLE APART. They are hand-picked constants, so
        // nothing but this stops a retune landing two of them on the same colour and making
        // the orb say nothing at all.
        let far = |a: Color, b: Color| {
            let (x, y) = (a.to_linear(), b.to_linear());
            (x.red - y.red).abs() + (x.green - y.green).abs() + (x.blue - y.blue).abs() > 0.5
        };
        assert!(far(INTENT_STRIKE, INTENT_SKILL), "strike and skill read alike");
        assert!(far(INTENT_SKILL, INTENT_MEND), "skill and mend read alike");
        assert!(far(INTENT_STRIKE, INTENT_MEND), "strike and mend read alike");
    }

    #[test]
    fn order_side_routes_targets_by_action() {
        assert_eq!(order_side(QueuedKind::Attack), Some(Side::Enemy));
        assert_eq!(order_side(QueuedKind::Skill("power_strike")), Some(Side::Enemy));
        assert_eq!(order_side(QueuedKind::Skill("transfuse")), Some(Side::Ally));
        assert_eq!(order_side(QueuedKind::Item("salve")), Some(Side::Ally));
        assert_eq!(order_side(QueuedKind::Defend), None);
        assert_eq!(order_side(QueuedKind::Skill("second_wind")), None);
        // These four were all answered "pick an enemy" while the targeting list here
        // still named the Iron Hull's keys: a self-cast stance, an all-enemy sweep, a
        // party Barrier and a party haste.
        assert_eq!(order_side(QueuedKind::Skill("rite_of_rest")), None);
        assert_eq!(order_side(QueuedKind::Skill("purging_light")), None);
        assert_eq!(order_side(QueuedKind::Skill("unbroken_vigil")), None);
        assert_eq!(order_side(QueuedKind::Skill("a_world_known")), None);
        // The deep rungs land on the same rule without anyone adding them here.
        assert_eq!(order_side(QueuedKind::Skill("apex_predator")), None);
        assert_eq!(order_side(QueuedKind::Skill("world_tree")), None);
        assert_eq!(order_side(QueuedKind::Skill("assassinate")), Some(Side::Enemy));
        assert_eq!(order_side(QueuedKind::Skill("tempering_blow")), Some(Side::Ally));
        // Kinetic Aegis wards the caster; other Foci are aimed at an enemy.
        assert_eq!(order_side(QueuedKind::Focus("cast", "kinetic_aegis")), None);
        assert_eq!(order_side(QueuedKind::Focus("cast", "gravity_well")), Some(Side::Enemy));
        assert_eq!(order_side(QueuedKind::Focus("reinforce", "mind_spike")), Some(Side::Enemy));
        assert_eq!(order_side(QueuedKind::Focus("revoke", "gravity_well")), None);
        assert_eq!(order_side(QueuedKind::Hold), None);
    }

    #[test]
    fn valid_targets_split_by_side_and_include_joined_allies() {
        let b = battle();
        let enemies: Vec<String> = valid_targets(&b, Side::Enemy).into_iter().map(|(_, id)| id).collect();
        assert_eq!(enemies, vec!["m1", "m2"], "enemies only");
        let allies: Vec<String> = valid_targets(&b, Side::Ally).into_iter().map(|(_, id)| id).collect();
        // The joined co-op hero "ally" (absent from your_ids) is still targetable.
        assert_eq!(allies, vec!["h1", "h2", "ally"], "all living player combatants");
    }

    #[test]
    fn what_raises_the_fallen_can_be_aimed_at_them() {
        let ids = |b: &BattleData, kind| -> Vec<String> {
            crate::battle::aimable(b, "h1", kind, Side::Ally).into_iter().map(|(_, id)| id).collect()
        };
        let (salt, revitalize, salve) =
            (QueuedKind::Item("waking_salt"), QueuedKind::Skill("revitalize"), QueuedKind::Item("bloom_salve"));
        let mut b = battle();
        assert!(ids(&b, salt).is_empty(), "nobody is down");
        b.combatants[1].hp = 0;
        b.combatants[4].hp = 0;
        assert_eq!(ids(&b, salt), ["h2"], "the fallen hero, and not the beaten creature");
        assert_eq!(ids(&b, revitalize), ["h2", "h1", "ally"]);
        assert_eq!(ids(&b, salve), ["h1", "ally"]);
        assert_eq!(default_target(&b, revitalize).as_deref(), Some("h2"));
        assert_ne!(default_target(&b, salve).as_deref(), Some("h2"));
    }

    #[test]
    fn whoever_joins_a_fight_can_be_aimed_at_by_a_hero_already_aiming() {
        let mut app = App::new();
        let mut b = battle();
        b.active = Some("h1".into());
        app.insert_resource(BattleMenu {
            level: MenuLevel::Target,
            cursor: 1,
            pending: Some(("h1".into(), QueuedKind::Attack)),
            rows: valid_targets(&b, Side::Enemy),
            ..default()
        });
        b.combatants.insert(3, cv("m0", false, 50, 50, &[]));
        app.insert_resource(b);
        app.init_resource::<tactics_panel::AutoBattle>().init_resource::<TutorialRun>();
        app.add_systems(Update, crate::battle::validate_active);
        app.update();
        let menu = app.world().resource::<BattleMenu>();
        assert_eq!(menu.rows.iter().map(|(_, id)| id.as_str()).collect::<Vec<_>>(), ["m0", "m1", "m2"]);
        assert_eq!(menu.cursor, 2, "the cursor stays on the same creature");

        app.world_mut().resource_mut::<BattleData>().combatants[0].hp = 0;
        app.update();
        assert_eq!(app.world().resource::<BattleMenu>().level, MenuLevel::Root, "a fallen hero aims at nothing");
    }

    #[test]
    fn a_revive_is_grey_until_somebody_falls_and_a_trades_weapon_is_grey_to_the_rest() {
        let on = |b: &BattleData, class: &str, item: &str| {
            let held = [(item.to_string(), 1)];
            let rows = menu_entries(MenuLevel::Items, class, 5, &held, &[], &[], &PartyRoster::default(), 0);
            crate::battle::grey_idle(b, rows)[0].enabled
        };
        let mut b = battle();
        assert!(!on(&b, "explorer", "waking_salt") && on(&b, "explorer", "bloom_salve"));
        b.combatants[1].hp = 0;
        assert!(on(&b, "explorer", "waking_salt"));
        assert!(!on(&b, "explorer", "francisca") && on(&b, "smithwright", "francisca"));
        assert_eq!(order_side(QueuedKind::Item("francisca")), None, "it goes at every enemy");
    }

    #[test]
    fn a_broken_body_gives_up_its_place_once_it_is_gone() {
        let mut b = battle();
        b.combatants[0].hp = 0;
        b.combatants[4].hp = 0;
        let placed = |dissolving: &[&str]| {
            let going = dissolving.iter().copied().collect();
            b.combatants.iter().filter(|c| crate::battle::in_the_arena(c, &going)).map(|c| c.id.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(placed(&["m2"]), ["h1", "h2", "ally", "m1", "m2"]);
        assert_eq!(placed(&[]), ["h1", "h2", "ally", "m1"]);
    }

    fn sung_to(b: &mut BattleData, who: usize) {
        b.combatants[3].statuses.extend(["boss:choirmother".into(), "trial:wake".into()]);
        b.combatants[who].statuses.push(meld_proto::trials::MARK_TOKEN.into());
    }

    #[test]
    fn a_blow_can_be_aimed_at_a_taken_ally_and_nothing_else_about_aiming_changes() {
        let ids = |b: &BattleData, h: &str| -> Vec<String> {
            crate::battle::targets_for(b, h, Side::Enemy).into_iter().map(|(_, id)| id).collect()
        };
        let mut b = battle();
        let plain = ids(&b, "h1");
        let aims = |b: &BattleData| [QueuedKind::Attack, QueuedKind::Focus("cast", "gravity_well"), QueuedKind::Skill("transfuse")].map(|k| default_target(b, k));
        let usual = aims(&b);
        b.combatants[1].statuses.push(meld_proto::trials::MARK_TOKEN.into());
        assert_eq!(ids(&b, "h1"), plain, "a mark that is no song opened a friend to blows");
        b.combatants[1].statuses.pop();
        sung_to(&mut b, 1);
        assert_eq!(ids(&b, "h1"), ["m1", "m2", "h2"]);
        assert_eq!(ids(&b, "h2"), plain, "it may not strike itself");
        b.combatants[3].statuses.iter_mut().filter(|s| *s == "trial:wake").for_each(|s| *s = "trial:duet".into());
        assert_eq!(ids(&b, "h1"), ["m1", "m2", "h2"], "nor may one who sings along be left to it");
        assert_eq!(aims(&b), usual, "auto-battle aims somewhere new");

        // With one enemy the blow used to need no aiming.
        b.combatants.remove(4);
        let (mut menu, mut tour) = (BattleMenu::default(), TutorialRun::default());
        b.active = Some("h1".into());
        crate::battle::begin_order(&mut b, &mut menu, "h1", QueuedKind::Attack, &mut tour);
        assert_eq!((menu.level, menu.cursor), (MenuLevel::Target, 0));
        assert_eq!(menu.rows.iter().map(|(_, id)| id.as_str()).collect::<Vec<_>>(), ["m1", "h2"]);
        crate::battle::select_entry(1, &mut menu, &mut b, "explorer", &[], &PartyRoster::default(), &mut tour);
        assert_eq!(told(&b, "h1"), (QueuedKind::Attack, Some("h2".into())));
    }

    #[test]
    fn a_psyker_can_guard() {
        let rows = menu_entries(MenuLevel::Root, "psyker", 1, &[], &[], &[], &PartyRoster::default(), 0);
        assert!(rows.iter().any(|r| matches!(r.action, EntryAction::Defend) && r.enabled));
        assert!(rows.iter().any(|r| matches!(r.action, EntryAction::Hold)));
    }

    #[test]
    fn a_heal_is_aimed_at_the_most_hurt_ally_until_told_otherwise() {
        let (mut b, mut menu, mut tour) = (battle(), BattleMenu::default(), TutorialRun::default());
        for kind in [QueuedKind::Skill("field_dressing"), QueuedKind::Item("bloom_salve")] {
            crate::battle::begin_order(&mut b, &mut menu, "h1", kind, &mut tour);
            assert_eq!(menu.rows[menu.cursor].1, "h2", "{kind:?}");
        }
        crate::battle::begin_order(&mut b, &mut menu, "h1", QueuedKind::Attack, &mut tour);
        assert_eq!(menu.cursor, 0);
    }

    /// TX-1: the order is chosen on the hero's own turn, from what is true by then.
    #[test]
    fn auto_battle_orders_nobody_before_their_turn() {
        let mut b = battle();
        auto(&mut b);
        assert!(b.queued.is_empty(), "nobody's gauge is full");
        b.turn_is("h2".into());
        b.acting.insert("h1".into());
        b.ready.insert("h1".into());
        auto(&mut b);
        assert_eq!(told(&b, "h2").1.as_deref(), Some("h2"), "the most hurt is healed");
        assert!(!b.queued.contains_key("h1"), "an order for h1 is already on its way");
    }

    #[test]
    fn an_explorer_on_auto_marks_a_creature_once() {
        let mut b = battle();
        b.combatants[1].hp = 40;
        b.turn_is("h1".into());
        auto(&mut b);
        let (kind, target) = told(&b, "h1");
        assert_eq!(kind, QueuedKind::Skill("trailblaze"));
        b.queued.clear();
        b.ready.clear();
        b.acting.insert("h1".into());
        auto(&mut b);
        assert!(b.queued.is_empty(), "the next order was chosen before the mark came back");
        b.combatants.iter_mut().find(|c| Some(&c.id) == target.as_ref()).unwrap().statuses.push("marked".into());
        b.turn_is("h1".into());
        auto(&mut b);
        assert_eq!(told(&b, "h1").0, QueuedKind::Attack);
    }

    #[test]
    fn a_frightened_hero_on_auto_guards_unless_it_can_help_a_friend() {
        for class in meld_proto::skills::all_classes() {
            for level in [1, 50, 255] {
                let mut b = battle();
                for c in &mut b.combatants {
                    c.hp = c.max_hp;
                }
                b.combatants[0].statuses = vec![format!("class:{class}"), "adrenaline:100".into(), "focus_slots:4".into(), "dread".into()];
                b.combatants[0].level = level;
                b.turn_is("h1".into());
                auto(&mut b);
                let at_a_foe = match told(&b, "h1").0 {
                    QueuedKind::Attack | QueuedKind::Hold => true,
                    QueuedKind::Skill(k) | QueuedKind::Focus(_, k) => {
                        use meld_proto::skills::{target_of, Target};
                        matches!(target_of(k), Target::Enemy | Target::AllEnemies)
                    }
                    _ => false,
                };
                assert!(!at_a_foe, "{class} at {level} was sent at what frightens it");
            }
        }
        let mut b = battle();
        b.combatants[1].statuses.push("dread".into());
        b.turn_is("h2".into());
        auto(&mut b);
        assert_eq!(told(&b, "h2").0, QueuedKind::Skill("transfuse"));
    }

    #[test]
    fn switching_auto_off_takes_back_its_orders_and_leaves_the_players() {
        let mut b = battle();
        b.queued.insert("h1".into(), Order { kind: QueuedKind::Defend, target: None });
        b.turn_is("h1".into());
        b.turn_is("h2".into());
        auto(&mut b);
        assert_eq!(told(&b, "h1").0, QueuedKind::Defend, "auto wrote over the player's own order");
        assert!(b.queued.contains_key("h2"));
        b.take_back_auto_orders();
        assert_eq!(b.queued.keys().collect::<Vec<_>>(), ["h1"]);
    }

    #[test]
    fn a_fading_ally_comes_first_and_a_fading_creature_last() {
        let mut b = battle();
        b.combatants[2].statuses.push("fading:4000".into());
        b.combatants[3].statuses.push("fading:4000".into());
        assert_eq!(default_target(&b, QueuedKind::Attack).as_deref(), Some("m2"));
        assert_eq!(default_target(&b, QueuedKind::Skill("transfuse")).as_deref(), Some("ally"));
        b.combatants[4].statuses.push("fading:4000".into());
        assert_eq!(default_target(&b, QueuedKind::Attack).as_deref(), Some("m1"));
    }

    fn auto(b: &mut BattleData) {
        crate::battle::give_auto_orders(b, |_| Some(Default::default()), usize::MAX, None, |_| Vec::new(), |_| 0);
    }

    fn told(b: &BattleData, h: &str) -> (QueuedKind, Option<String>) {
        let o = b.queued.get(h).expect("no order");
        (o.kind, o.target.clone())
    }

    #[test]
    fn auto_battle_sends_one_healer_and_counts_orders_already_on_their_way() {
        let mut b = battle();
        b.combatants[0].statuses.push("fading:4000".into());
        b.combatants[1].hp = 40;
        b.turn_is("h2".into());
        auto(&mut b);
        let heal = (QueuedKind::Skill("transfuse"), Some("h1".into()));
        assert_eq!(told(&b, "h2"), heal);

        let sent = b.queued.remove("h2").unwrap();
        b.ready.clear();
        b.acting.insert("h2".into());
        b.sent.insert("h2".into(), sent);
        b.your_ids.push("ally".into());
        b.combatants[2] = cv("ally", true, 40, 40, &["class:resonant"]);
        b.turn_is("ally".into());
        auto(&mut b);
        assert_eq!(told(&b, "ally").0, QueuedKind::Attack, "one healer is enough");
        b.queued.clear();
        b.acting.clear();
        auto(&mut b);
        assert_eq!(told(&b, "ally"), heal, "the heal landed and h1 is dying still");
    }

    /// A fight with both heroes' turns up, and the keys that matter to auto-battle.
    fn fight_with(heroes: [meld_proto::tactics::Tactic; 4]) -> App {
        let mut app = App::new();
        let mut b = battle();
        for h in ["h1", "h2"] {
            b.turn_is(h.into());
        }
        let mut auto = tactics_panel::AutoBattle::default();
        auto.party.heroes = heroes;
        app.insert_resource(b).insert_resource(auto).insert_resource(Autoplay(false));
        app.init_resource::<TutorialRun>().init_resource::<BattleMenu>().init_resource::<ButtonInput<KeyCode>>();
        app.init_resource::<tactics_panel::TacticsPanel>().init_resource::<RunBackpack>().init_resource::<LootReport>();
        app.init_resource::<LevelUpQueue>().init_resource::<PartyRoster>().init_resource::<Time>();
        app.add_systems(Update, (crate::battle::validate_active, crate::battle::menu_keyboard).chain());
        app
    }

    fn press(app: &mut App, key: Option<KeyCode>) {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.reset_all();
        key.into_iter().for_each(|k| keys.press(k));
        app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_secs(1));
        app.update();
    }

    const STEADY: meld_proto::tactics::Tactic = Some(meld_proto::tactics::Stance::Steady);

    #[test]
    fn the_items_page_in_a_fight_says_what_the_item_really_does() {
        let mut app = fight_with([None; 4]);
        app.add_systems(Update, crate::battle::rebuild_command_menu.after(crate::battle::menu_keyboard));
        app.world_mut().resource_mut::<RunBackpack>().pouches = vec![vec![("bloom_salve".into(), 1)]; 2];
        app.world_mut().resource_mut::<PartyRoster>().supplies =
            vec![meld_proto::realtime::supplies::Supply { key: "bloom_salve".into(), effect: "Heals 40% of max HP.".into(), hp_share: Some(0.4) }];
        press(&mut app, None);
        press(&mut app, Some(KeyCode::KeyI));
        let said: Vec<String> = app.world_mut().query::<&Text>().iter(app.world()).map(|t| t.0.clone()).collect();
        assert!(said.iter().any(|t| t.contains("Heals 40% of max HP.")), "{said:?}");
    }

    #[test]
    fn only_a_hero_who_follows_orders_is_asked_for_them() {
        let mut app = fight_with([STEADY, None, None, None]);
        press(&mut app, None);
        let b = app.world().resource::<BattleData>();
        assert_eq!(b.active.as_deref(), Some("h2"));
        assert!(b.queued.contains_key("h1") && !b.queued.contains_key("h2"));

        let mut app = fight_with([STEADY; 4]);
        press(&mut app, None);
        press(&mut app, None);
        let b = app.world().resource::<BattleData>();
        assert_eq!((b.active.as_deref(), b.queued.len()), (None, 2));
    }

    #[test]
    fn a_hero_s_number_takes_them_back_while_the_rest_fight_on() {
        let mut app = fight_with([STEADY; 4]);
        press(&mut app, Some(KeyCode::Digit2));
        press(&mut app, None);
        let b = app.world().resource::<BattleData>();
        assert_eq!(b.active.as_deref(), Some("h2"));
        assert!(b.queued.contains_key("h1") && !b.queued.contains_key("h2"));
        assert_eq!(app.world().resource::<tactics_panel::AutoBattle>().party.heroes, [STEADY, None, STEADY, STEADY]);
        press(&mut app, Some(KeyCode::KeyD));
        assert_eq!(told(app.world().resource::<BattleData>(), "h2").0, QueuedKind::Defend);
    }

    #[test]
    fn an_order_auto_battle_gave_is_dropped_when_its_hero_is_taken_back() {
        let mut app = fight_with([STEADY; 4]);
        press(&mut app, None);
        press(&mut app, None);
        app.world_mut().resource_mut::<tactics_panel::AutoBattle>().party.set(Some(0), None);
        press(&mut app, None);
        let b = app.world().resource::<BattleData>();
        assert!(!b.queued.contains_key("h1") && b.queued.contains_key("h2"));
    }

    #[test]
    fn auto_battle_gives_one_order_a_beat_and_everybody_gets_a_turn() {
        let mut b = battle();
        for h in ["h1", "h2"] {
            b.turn_is(h.into());
        }
        let one = |b: &mut BattleData| {
            crate::battle::give_auto_orders(b, |_| Some(Default::default()), 1, None, |_| Vec::new(), |_| 0);
            let mut given: Vec<_> = b.queued.drain().map(|(h, _)| h).collect();
            assert_eq!(given.len(), 1);
            given.remove(0)
        };
        assert_eq!([one(&mut b), one(&mut b), one(&mut b)], ["h1", "h2", "h1"], "h1 is quick, and h2 still has a turn");
    }

    #[test]
    fn auto_battle_drinks_from_the_heros_own_pouch() {
        let mut b = battle();
        b.combatants[0] = cv("h1", true, 40, 40, &["class:phoenix_guard"]);
        b.turn_is("h1".into());
        let pouch = |slot| if slot == 0 { vec![("bloom_salve".into(), 1)] } else { Vec::new() };
        crate::battle::give_auto_orders(&mut b, |_| Some(Default::default()), usize::MAX, None, pouch, |_| 0);
        assert_eq!(told(&b, "h1"), (QueuedKind::Item("bloom_salve"), Some("h2".into())));
    }

    #[test]
    fn default_target_picks_first_enemy_or_most_wounded_ally() {
        let b = battle();
        assert_eq!(default_target(&b, QueuedKind::Attack).as_deref(), Some("m1"));
        // Transfuse auto-aims at the lowest-HP-fraction ally (h2 at 12/40).
        assert_eq!(default_target(&b, QueuedKind::Skill("transfuse")).as_deref(), Some("h2"));
        assert_eq!(default_target(&b, QueuedKind::Defend), None);
    }

    #[test]
    fn manifest_verb_reinforces_an_active_focus_else_casts() {
        let mut b = battle();
        // Give h1 an active gravity_well focus.
        b.combatants[0].statuses = vec!["class:psyker".into(), "focus:gravity_well:1".into()];
        assert_eq!(manifest_verb(&b, "h1", "gravity_well"), "reinforce");
        assert_eq!(manifest_verb(&b, "h1", "mind_spike"), "cast");
    }
}

#[cfg(test)]
mod potion_menu_tests {
    use super::*;

    fn held(pairs: &[(&str, i32)]) -> Vec<(String, i32)> {
        pairs.iter().map(|(k, q)| ((*k).to_string(), *q)).collect()
    }

    #[test]
    fn a_heal_is_worked_out_for_the_hero_who_would_drink_it() {
        use meld_proto::realtime::supplies::Supply;
        let hero = |max_hp| meld_client::net::HeroLine { max_hp, ..menu::hero_in_town("Ana".into(), "hunter".into(), false) };
        let roster = PartyRoster {
            supplies: vec![
                Supply { key: "bloom_salve".into(), effect: "Heals 40% of max HP.".into(), hp_share: Some(0.4) },
                Supply { key: "ghostdust".into(), effect: "+20% chance to dodge.".into(), hp_share: None },
            ],
            ..Default::default()
        };
        assert_eq!(roster.supply_hp("bloom_salve", &hero(60)), Some(24));
        assert_eq!(roster.supply_hp("bloom_salve", &hero(0)), None, "in town nobody has any health yet");
        assert_eq!(roster.supply_hp("ghostdust", &hero(60)), None);
        assert_eq!((roster.supply_effect("ghostdust"), roster.supply_effect("bog_myrrh")), ("+20% chance to dodge.", ""));
    }

    #[test]
    fn the_items_page_offers_only_potions_the_party_carries() {
        // Nothing held: one dead row plus Back, so the page cannot offer a potion
        // the server would refuse with "Out of …".
        let empty =
            menu_entries(MenuLevel::Items, "explorer", 5, &[], &[], &[], &PartyRoster::default(), 0);
        assert_eq!(empty.len(), 2, "{:?}", empty.iter().map(|e| &e.label).collect::<Vec<_>>());
        assert!(empty[0].label.contains("no potions"));

        // Held potions appear with counts, in registry order.
        let rows = menu_entries(
            MenuLevel::Items,
            "explorer",
            5,
            &held(&[("bloom_salve", 3), ("bulwark_tonic", 1)]),
            &[],
            &[],
            &PartyRoster::default(),
            0,
        );
        let labels: Vec<&str> = rows.iter().map(|e| e.label.as_str()).collect();
        assert_eq!(labels, vec!["Bloom Salve x3", "Bulwark Tonic x1", "Back"]);
        // The row carries the REGISTRY key, so the server recognises what it is sent.
        assert!(matches!(rows[0].action, EntryAction::Item("bloom_salve")));

        // Materials and the Town Portal are not drinkable, so they never appear.
        let rows = menu_entries(
            MenuLevel::Items,
            "explorer",
            5,
            &held(&[("bloom_herb", 9), ("town_portal", 2)]),
            &[],
            &[],
            &PartyRoster::default(),
            0,
        );
        assert!(rows[0].label.contains("no potions"), "{:?}", rows[0].label);

        // A zero stack is not an offer.
        let rows = menu_entries(
            MenuLevel::Items,
            "explorer",
            5,
            &held(&[("elixir", 0)]),
            &[],
            &[],
            &PartyRoster::default(),
            0,
        );
        assert!(rows[0].label.contains("no potions"));
    }

    /// The battle Items page must read the ACTING hero's pouch and nothing else. The
    /// server checks the same pouch, so sourcing this from the Party Inventory would
    /// build a menu out of rows that are guaranteed to be refused — and it would say the
    /// opposite of the rule the two containers exist to express.
    #[test]
    fn a_refused_order_says_why_over_the_hero_it_was_given_to() {
        let mut b = BattleData { your_ids: vec!["h0".into(), "h1".into()], ..default() };
        b.acting.insert("h1".into());
        let mut fx = HitFx::default();
        fx.refused(&b, "no".into());
        fx.refused(&b, "still no".into());
        let said: Vec<_> = fx.callouts.iter().map(|c| (c.combatant_id.as_str(), c.text.as_str())).collect();
        assert_eq!(said, [("h1", "still no")]);
    }

    #[test]
    fn the_battle_items_page_reads_the_acting_heros_pouch_not_the_party_inventory() {
        let bp = RunBackpack {
            items: held(&[("elixir", 9), ("bloom_salve", 9)]),
            pouches: vec![
                held(&[("bloom_salve", 2)]),
                vec![],
                held(&[("ghostdust", 1)]),
            ],
            pouch_capacity: 10,
            ..Default::default()
        };
        assert_eq!(crate::battle::held_potions(&bp, 0), held(&[("bloom_salve", 2)]));
        // An empty pouch offers nothing, however full the shared inventory is — this is
        // the case that makes running dry on the wrong hero a real outcome.
        assert!(crate::battle::held_potions(&bp, 1).is_empty());
        assert_eq!(crate::battle::held_potions(&bp, 2), held(&[("ghostdust", 1)]));
        // A hero slot with no pouch at all must read as empty rather than panic.
        assert!(crate::battle::held_potions(&bp, 7).is_empty());
        // The 9 elixirs in the Party Inventory are reachable from NO pouch.
        for slot in 0..4 {
            assert!(
                !crate::battle::held_potions(&bp, slot).iter().any(|(k, _)| k == "elixir"),
                "slot {slot} could reach the shared inventory"
            );
        }
    }

    /// A once-per-battle call that has been spent says so on its own row. The server
    /// refuses it either way, but a row that looks available and then refuses is the same
    /// "the rule exists and the screen never says so" problem as an invisible status.
    #[test]
    fn a_spent_once_per_battle_row_says_so() {
        let lvl = meld_proto::skills::unlock_level("now");
        let fresh = menu_entries(
            MenuLevel::Skills,
            "explorer",
            lvl,
            &[],
            &[],
            &[],
            &PartyRoster::default(),
            0,
        );
        let now = fresh.iter().find(|e| matches!(e.action, EntryAction::Skill("now")));
        assert!(now.is_some(), "a Globemaster should be offered Now");
        assert_eq!(now.unwrap().label, "Now");
        assert!(now.unwrap().enabled, "an unspent, affordable row must stay enabled");

        let after = menu_entries(
            MenuLevel::Skills,
            "explorer",
            lvl,
            &[],
            &["now".to_string()],
            &[],
            &PartyRoster::default(),
            0,
        );
        let now = after
            .iter()
            .find(|e| matches!(e.action, EntryAction::Skill("now")))
            .expect("the row stays visible");
        assert!(now.label.contains("spent"), "a used call should read as used: {}", now.label);
        assert!(!now.enabled, "a spent once-per-battle row must be inert, not just re-labelled");

        // An ability that is not once-per-battle is untouched by the same token.
        let tb = after
            .iter()
            .find(|e| matches!(e.action, EntryAction::Skill("trailblaze")))
            .expect("Trailblaze is still there");
        assert_eq!(tb.label, "Trailblaze");
    }
}

/// One "+1 Bog Myrrh" that just landed, floating up over the player's head.
///
/// A harvest channel pays out per tick, and the payout was invisible: the bar filled, the
/// stock arrived in a panel you were not looking at, and nothing on screen said a unit had
/// been banked. The whole point of paying per tick is that you can SEE it paying.
pub(crate) struct HarvestPop {
    /// The item kind, kept beside the words so the floater can wear the material's own
    /// sprite: "+1 Bog Myrrh" beside a picture of the bush you just pulled it off is the
    /// same read as the node in the world, and the label alone cannot recover the kind.
    pub kind: String,
    /// Units banked; below zero, the HP a trap of this kind took; zero, and `kind` is the words.
    pub qty: i32,
    pub age: f32,
}

impl HarvestPop {
    /// What the floater says. The icon goes in front of this, never instead of it.
    pub fn label(&self) -> String {
        if self.is_harm() {
            match self.kind.as_str() {
                "shade" => return format!("Your own ghost  {} HP", self.qty),
                "stone" => return format!("Hit by a stone  {} HP", self.qty),
                "span" => return format!("The bridge broke  {} HP", self.qty),
                "train" => return format!("Hit by a train  {} HP", self.qty),
                "live" => return format!("Shock  {} HP", self.qty),
                "carpet" => return format!("Rolled up  {} HP", self.qty),
                "guest" => return format!("Turned away  {} HP", self.qty),
                _ => {}
            }
            let mut kind = self.kind.clone();
            if let Some(first) = kind.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            return format!("{kind} trap  {} HP", self.qty);
        }
        if self.is_words() {
            return self.kind.clone();
        }
        format!("+{} {}", self.qty, crate::icons::display_name(&self.kind))
    }

    pub fn is_harm(&self) -> bool {
        self.qty < 0
    }

    pub fn is_words(&self) -> bool {
        self.qty == 0
    }
}

/// The floaters currently in the air, oldest first.
#[derive(Resource, Default)]
pub(crate) struct HarvestPops {
    pub items: Vec<HarvestPop>,
}

/// How long a `+1 <material>` floater stays up.
pub(crate) const HARVEST_POP_TTL: f32 = 1.4;

impl HarvestPops {
    /// Note a unit banked. Same material twice in a row stacks into one floater rather than
    /// printing a column of identical lines.
    pub fn banked(&mut self, kind: &str, qty: i32) {
        if let Some(last) = self.items.last_mut() {
            // Merging on the KIND rather than by parsing the count back out of the label:
            // the label is for the player, and reading state out of a string you formatted
            // is how a rename quietly breaks the tally.
            if last.age < 0.35 && last.kind == kind {
                last.qty += qty.max(1);
                last.age = 0.0;
                return;
            }
        }
        self.items.push(HarvestPop { kind: kind.to_string(), qty: qty.max(1), age: 0.0 });
    }

    /// Up for longer than a number, because it has to be read.
    pub fn say(&mut self, words: &str) {
        self.items.push(HarvestPop { kind: words.to_string(), qty: 0, age: -HARVEST_POP_TTL });
    }

    /// A trap went off.
    pub fn stung(&mut self, kind: &str, hp: i32) {
        self.items.push(HarvestPop { kind: kind.to_string(), qty: -hp.max(1), age: 0.0 });
    }
}

#[cfg(test)]
mod harvest_pop_tests {
    use super::*;

    /// A harvest channel pays per tick, and the payout used to be invisible: the bar filled,
    /// the stock landed in a panel nobody was looking at, and nothing said what you got.
    #[test]
    fn banked_units_stack_into_one_floater() {
        let mut pops = HarvestPops::default();
        pops.banked("bog_myrrh", 1);
        assert_eq!(pops.items.len(), 1);
        assert_eq!(pops.items[0].label(), "+1 Bog Myrrh", "the key is shown as words");

        // A second unit of the same thing, straight away, becomes "+2" rather than a
        // second identical line — a gather is many ticks and that would be a column.
        pops.banked("bog_myrrh", 1);
        assert_eq!(pops.items.len(), 1);
        assert_eq!(pops.items[0].label(), "+2 Bog Myrrh");

        // A different material is its own floater.
        pops.banked("peat_iron", 1);
        assert_eq!(pops.items.len(), 2);
        assert_eq!(pops.items[1].label(), "+1 Peat Iron");

        pops.stung("pit", 7);
        assert_eq!(pops.items[2].label(), "Pit trap  -7 HP");
        pops.stung("shade", 9);
        assert_eq!(pops.items[3].label(), "Your own ghost  -9 HP");
    }

    /// Once a floater has aged out it is dropped, so the stack over the head cannot grow
    /// without bound over a long dig.
    #[test]
    fn floaters_expire() {
        let mut pops = HarvestPops::default();
        pops.banked("bog_myrrh", 1);
        pops.items[0].age = HARVEST_POP_TTL + 0.01;
        pops.items.retain(|p| p.age < HARVEST_POP_TTL);
        assert!(pops.items.is_empty(), "an old floater should be gone");
    }

    /// A Hunter skill the active hero can't currently afford greys out (`enabled ==
    /// false`) instead of staying clickable and stalling the hero's turn when the
    /// server refuses it without ever resolving that turn.
    #[test]
    fn a_hunter_skill_disables_when_adrenaline_is_short() {
        let mut roster = PartyRoster::default();
        roster.ability_costs.insert("power_strike".into(), 25);
        roster.ability_costs.insert("second_wind".into(), 15);

        // Not enough banked: greyed out.
        let short = skill_entries("hunter", 4, &[], &roster, 10);
        let ps = short.iter().find(|e| e.action.skill_key() == Some("power_strike")).unwrap();
        assert!(!ps.enabled, "10 banked must not afford a 25-cost skill");

        // Exactly enough: affordable.
        let exact = skill_entries("hunter", 4, &[], &roster, 25);
        let ps = exact.iter().find(|e| e.action.skill_key() == Some("power_strike")).unwrap();
        assert!(ps.enabled, "banking exactly the cost must afford it");

        // A skill with no registered cost (or a class with none at all) is never
        // gated by Adrenaline it doesn't spend.
        let no_cost = skill_entries("hunter", 4, &[], &PartyRoster::default(), 0);
        let ps = no_cost.iter().find(|e| e.action.skill_key() == Some("power_strike")).unwrap();
        assert!(ps.enabled, "no cost data yet must not read as unaffordable");
    }

    /// A skill row's tooltip is the registry's prose plus the magnitudes the server
    /// resolved. Only the server has `balance.toml`, so before the roster arrives the
    /// row still reads — it just has no numbers yet.
    #[test]
    fn a_skill_row_carries_its_numbers_once_the_roster_lands() {
        let mut roster = PartyRoster::default();
        let rows = skill_entries("hunter", 4, &[], &roster, 0);
        let ps = rows.iter().find(|e| e.action.skill_key() == Some("power_strike")).unwrap();
        assert!(!ps.tooltip.is_empty(), "the prose is always there");

        assert_eq!(roster.effect("power_strike"), "", "no numbers before the roster");
        roster.ability_effects.insert(
            "power_strike".into(),
            "1.75× damage · 40 of 100 Adrenaline (25 per Attack)".into(),
        );
        assert!(roster.effect("power_strike").contains("Adrenaline"));
        // A Psyker's Manifest rows are abilities too, so they resolve the same way.
        let foci = menu_entries(
            MenuLevel::Manifest,
            "psyker",
            16,
            &[],
            &[],
            &[],
            &PartyRoster::default(),
            0,
        );
        assert!(foci.iter().any(|e| e.action.skill_key() == Some("gravity_well")));
        // Rows that are not abilities have no key to look up, and must not panic.
        assert_eq!(EntryAction::Attack.skill_key(), None);
        assert_eq!(EntryAction::Back.skill_key(), None);
    }

    /// An ASPECT is offered only under a Focus that is actually held. The engine refuses
    /// it otherwise, and a row you can press to be told no is exactly what the registry-
    /// driven menu exists to prevent. Holding the parent is also how the chain teaches
    /// itself — Gravity appears the moment Gravity Well is up.
    #[test]
    fn an_aspect_row_appears_only_under_a_held_focus() {
        let key = |rows: &[MenuEntry], k: &str| rows.iter().any(|e| e.action.skill_key() == Some(k));

        let roster = PartyRoster::default();
        let cold = menu_entries(MenuLevel::Manifest, "psyker", 255, &[], &[], &[], &roster, 0);
        assert!(key(&cold, "gravity_well"), "the manifestation is always offered");
        assert!(!key(&cold, "gravity"), "Gravity offered with nothing to deepen");
        assert!(!key(&cold, "anchor"), "Anchor offered with nothing to deepen");

        let held = |ks: &[&str]| ks.iter().map(|k| k.to_string()).collect::<Vec<_>>();
        let one = menu_entries(
            MenuLevel::Manifest,
            "psyker",
            255,
            &[],
            &[],
            &held(&["gravity_well"]),
            &roster,
            0,
        );
        assert!(key(&one, "gravity"), "Gravity hidden while its parent is held");
        assert!(!key(&one, "anchor"), "Anchor skipped Gravity");

        let two = menu_entries(
            MenuLevel::Manifest,
            "psyker",
            255,
            &[],
            &[],
            &held(&["gravity_well", "gravity"]),
            &roster,
            0,
        );
        assert!(key(&two, "anchor"), "Anchor hidden with the whole chain held");

        // …and a hero too junior for the aspect never sees it, parent or no parent.
        let junior = menu_entries(
            MenuLevel::Manifest,
            "psyker",
            1,
            &[],
            &[],
            &held(&["gravity_well"]),
            &roster,
            0,
        );
        assert!(!key(&junior, "gravity"), "a level-1 Psyker was offered a level-5 aspect");
    }

    fn announce_app(screen: Screen) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .init_state::<Screen>()
            .insert_resource(ButtonInput::<KeyCode>::default())
            .insert_resource(UnlocksRes::default())
            .insert_resource(LevelUpQueue::default())
            .init_resource::<wardrobe::Wardrobe>()
            .init_resource::<EndInfo>()
            .init_resource::<LootReport>()
            .add_plugins(announce_plugin);
        app.world_mut().resource_mut::<NextState<Screen>>().set(screen);
        app.update();
        app.world_mut().resource_mut::<UnlocksRes>().pending.push_back(net::UnlockLine {
            key: "class_resonant".into(),
            name: "Resonant".into(),
            kind: "class".into(),
            class_key: None,
            slot: None,
            trigger_text: "Lose a run to a wipe.".into(),
            banner: "That fight wanted a healer.".into(),
        });
        app
    }

    fn banners(app: &mut App) -> usize {
        app.world_mut().query::<&UnlockBannerRoot>().iter(app.world()).count()
    }

    /// The banner a wipe hands you lands while the client is on its way to The Last
    /// City, so town is where it has to be readable AND dismissable. It used to draw
    /// there and then ignore every key, because only the overworld ran its system.
    #[test]
    fn an_unlock_banner_is_dismissible_in_town() {
        for screen in [Screen::City, Screen::Ended, Screen::Overworld] {
            let mut app = announce_app(screen.clone());
            app.update();
            assert_eq!(banners(&mut app), 1, "no banner on {screen:?}");
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Space);
            app.update();
            assert_eq!(banners(&mut app), 0, "[Space] did not dismiss on {screen:?}");
        }
    }

    /// A phone has no keys, and while the banner is up the buttons under it are off.
    #[test]
    fn an_unlock_banner_goes_when_its_button_is_pressed() {
        let mut app = announce_app(Screen::Ended);
        app.update();
        app.update();
        let button = app.world_mut().query_filtered::<Entity, With<UnlockOn>>().single(app.world()).expect("one button");
        app.world_mut().entity_mut(button).insert(bevy::ui::Pressed);
        app.update();
        assert_eq!(banners(&mut app), 0);
    }

    /// A state that does not DRAW the banner must not inherit its node, or the thing
    /// the player cannot dismiss simply moves to the fight instead of the plaza.
    #[test]
    fn a_banner_does_not_follow_you_into_a_fight() {
        let mut app = announce_app(Screen::Overworld);
        app.update();
        assert_eq!(banners(&mut app), 1);
        app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Battle);
        app.update();
        assert_eq!(banners(&mut app), 0, "the banner rode into the battle");
        // Still owed, though — it is re-shown when the fight is over, not swallowed.
        app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Overworld);
        app.update();
        app.update();
        assert_eq!(banners(&mut app), 1, "the unlock was swallowed by the fight");
    }
}

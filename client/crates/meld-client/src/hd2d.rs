//! Shared HD-2D render pipeline — the look-dev diorama (`bin/hd2d.rs`) and the
//! real game (`main.rs`) build the **same** lit-3D + post stack from these pieces:
//! HDR + Bloom + tilt-shift Depth-of-Field + distance Fog + a shadow-casting sun +
//! tonemapping, plus pixel-sprite **billboards** (nearest-sampled, alpha-masked,
//! camera-facing) with 8-direction facing and frame animation.
//!
//! The pipeline is tuned by eye on a native display and driven hands-free through a
//! file channel (`/tmp/meld-look.json` + a screenshot request file), so the look
//! can be iterated without recompiling. Native only — the post stack needs a real
//! GPU (WebGL2 can't do DoF/shadows).

use std::time::{Duration, SystemTime};

use bevy::post_process::bloom::Bloom;
use bevy::post_process::dof::{DepthOfField, DepthOfFieldMode};
use bevy::core_pipeline::tonemapping::Tonemapping;

/// **THE CAMERA'S EXPOSURE, AS EV100 — the knob that was actually wrong.**
///
/// ⚠️ NOTHING IN THIS CLIENT EVER SET ONE, so the world was photographed at Bevy's default
/// `Exposure::BLENDER` (ev100 **9.7**) while being LIT in real lux — its own sunlit preset
/// is `EV100_SUNLIGHT` (**15.0**). That is a **5.3-stop**, ~39x mismatch between the lights
/// and the lens, and it is the whole of "everything looks damn bright most of the time".
///
/// It also explains a confusing bit of history. #303 raised the sun 9,200 → 21,000 to
/// compensate for self-shadowing that rendered the world 5-7x too dark; #304 then FIXED
/// that bug, retuned bloom for it, and left the sun alone — and 21,000 is within a rounding
/// error of Bevy's `light_consts::lux::FULL_DAYLIGHT` (20,000). So the SUN was never the
/// wrong number, however much a value like 21,000 looks like somebody's fudge. Pulling it
/// down would have desynced it from every other light in the game — the moon, the
/// Explorer's lantern — each then needing its own compensating literal.
///
/// ⚠️ AND THE EXPOSURE CANNOT SIMPLY GO TO 15.0 EITHER, which is the part that has to be
/// measured rather than reasoned about: exposure meters EMISSIVE and unlit surfaces too,
/// and they do not scale with the lights. At 15.0 the sky dome crushes to black and the
/// stars come out **at noon** — a correctly-lit ground under a night sky. The sky, the
/// stars and every sprite glow were authored against 9.7, so this moves as far as the rest
/// of the look tolerates and no further. Measured in the city at a frozen noon: mean
/// luminance 108 → 81 with the p95/p05 contrast ratio going 3.49 → 3.93, i.e. dimmer AND
/// with its shadow separation back.
///
/// Ladder it with `MELD_WORLD_FEEL="day_len=999999,sky_t=0.5,exposure=…"` — the huge
/// `day_len` is not optional, because otherwise the capture's own wall-clock walks the sun
/// between frames and you measure the time of day instead of the lens (which produced a
/// non-monotonic ladder the first time, 11.5 reading darker than 13.0).
pub const DEFAULT_EV100: f32 = 11.0;

/// The shared sprite quad's own height in world units, unscaled.
pub const SPRITE_QUAD_HEIGHT: f32 = 2.2;

/// The hero's own billboard scale, and the calibration point every grounding number was
/// tuned at.
pub const HERO_SPRITE_SCALE: f32 = 1.6;

/// **THE FRACTION OF A SPRITE CANVAS THAT IS EMPTY BELOW THE ART** — measured mean across
/// the shipped set (art fills the middle ~50% of a 184px canvas). A billboard draws the
/// WHOLE canvas onto its quad, so this padding is the gap between the quad's bottom edge
/// and the feet in the picture.
pub const SPRITE_BOTTOM_PAD: f32 = 0.2483;

/// **WHERE A BILLBOARD'S CENTRE GOES, AS A FRACTION OF ITS OWN HEIGHT, SO THE ART STANDS ON
/// THE GROUND.**
///
/// ⚠️ PUTTING THE QUAD'S BOTTOM EDGE ON THE GROUND IS NOT THE SAME AS PUTTING THE ART ON THE
/// GROUND, and that one confusion floated the entire world. `spawn_billboard_entity` placed
/// every quad at `height * 0.5` — bottom edge exactly on y=0 — under a comment that said
/// "lift it so the sprite's feet sit on the ground plane". The intent was right and the
/// arithmetic left out the padding above, so every tree, prop and creature hovered
/// `SPRITE_BOTTOM_PAD` of its own height over the blob shadow drawn at its true base. Tall
/// things floated furthest, which is why it read as *"pigs fly with the trees"*.
///
/// The hero was the one thing grounded, because `Look::sprite_y` was DERIVED with the
/// padding in it — and this constant is that same derivation, extracted so the hero is no
/// longer the only billboard that gets it right. `a_sprite_is_grounded_at_any_scale` holds
/// the two together: if the tuned `sprite_y` and this fraction ever disagree, the hero and
/// the world it stands in are grounded by different rules.
pub const GROUNDED_CENTRE: f32 = 0.5 - SPRITE_BOTTOM_PAD;

/// The centre-y for a billboard of world height `height` — see [`GROUNDED_CENTRE`].
pub fn grounded_centre(height: f32) -> f32 {
    height * GROUNDED_CENTRE
}

/// **THE TOP OF THE ART, not the top of the quad** — where a thing's head actually is.
///
/// ⚠️ The same padding that made every sprite hover over its own shadow ([`GROUNDED_CENTRE`])
/// bites again at the other end, and anything hung ABOVE a sprite hits it: the canvas is
/// ~50% empty, roughly half of that above the art, so `quad_height + a small gap` floats at
/// about TWICE head height. Measured on the battle arena's target gem, the marker for a boss
/// — the tallest thing in the game and so the worst case — sat a clear creature's height
/// above the creature and read as unattached to anything.
///
/// The art is centred in its canvas, so the top pad is the bottom pad and the head is exactly
/// as far above the quad's centre as the feet are below it: `2 × GROUNDED_CENTRE`. Derived
/// from the same constant rather than measured again, so the two ends cannot drift apart.
pub fn sprite_head_y(height: f32) -> f32 {
    height * 2.0 * GROUNDED_CENTRE
}
use bevy::light::NotShadowCaster;
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use bevy::render::view::window::screenshot::{save_to_disk, Screenshot};
use serde::{Deserialize, Serialize};

// ---- file control channel (so the look can be iterated hands-free) ----------
/// Live params: written here, hot-reloaded on mtime change (see [`reload_look`]).
/// Separate from the look-dev's `/tmp/meld-look.json` so the game keeps its own
/// gameplay framing (follow-cam angle, sprite size) independent of look-dev experiments.
pub const LOOK_FILE: &str = "/tmp/meld-game-look.json";

/// The soft dark disc laid under a sprite to ground it. It exists BECAUSE #88 took the real
/// cast shadow away; with [`Look::billboard_shadows`] on, the sprite casts its own silhouette
/// and the disc is a second, rounder, wrong-shaped shadow beside it. Marked rather than
/// deleted so the two halves stay one decision: turn real shadows off and the disc comes
/// back, which is what makes the toggle honest.
#[derive(Component)]
pub struct ContactShadow;

/// A billboard that never casts a shadow whatever [`Look::billboard_shadows`] says — the
/// rain, the snow, the ash, the motes, the clouds. [`billboard_shadow_policy`] used to strip
/// `NotShadowCaster` off every billboard when shadows were on, so ~1,300 particle quads went
/// through every cascade each frame for shadows nobody could see.
#[derive(Component)]
pub struct NoShadowEver;

/// See [`Look::billboard_shadows`] — a named fn so a LOOK_FILE written before the field
/// existed inherits the real default instead of `bool::default()`.
fn billboard_shadows_default() -> bool {
    true
}
/// Touch this file to request a frame capture to [`AUTO_SHOT`]. Distinct from the
/// look-dev's request file so a running look-dev window doesn't answer the game's
/// captures (and vice-versa) when both watch the disk at once.
pub const SHOT_REQ: &str = "/tmp/meld-game-shot-request";

/// **THE FILE CHANNEL IS PER PROCESS WHEN ASKED.** `MELD_SHOT_CHANNEL=<dir>` moves all three
/// files — the look, the request and the capture — into that directory. Up to twenty agents
/// run this game on one box, and every one of them watching `/tmp` means a request touched
/// by one is answered by whichever instance polls first: a capture of somebody else's Join
/// screen, byte-identical run after run, that reads as your own change having broken the
/// renderer. Default unchanged, so `client/scripts/*.sh` and the docs still hold.
fn channel_path(name: &str, default: &'static str) -> String {
    match std::env::var("MELD_SHOT_CHANNEL") {
        Ok(dir) if !dir.is_empty() => format!("{}/{name}", dir.trim_end_matches('/')),
        _ => default.to_string(),
    }
}
pub fn look_file() -> String {
    channel_path("meld-game-look.json", LOOK_FILE)
}
pub fn shot_req() -> String {
    channel_path("meld-game-shot-request", SHOT_REQ)
}
pub fn auto_shot() -> String {
    channel_path("meld-game-latest.png", AUTO_SHOT)
}
/// Where the requested capture lands — a plain PNG on disk.
pub const AUTO_SHOT: &str = "/tmp/meld-game-latest.png";

/// The diorama's night-blue base: clear colour + fill ambient (shared so the
/// look-dev and the game match).
pub const CLEAR: Color = Color::srgb(0.02, 0.03, 0.06);
pub fn ambient_light() -> AmbientLight {
    AmbientLight {
        color: Color::srgb(0.6, 0.7, 0.95),
        brightness: 220.0,
        ..default()
    }
}

/// Every knob the HD-2D look exposes. Tuned live from the keyboard (look-dev) or
/// via [`LOOK_FILE`]; the same file drives both binaries so tuning carries over.
#[derive(Resource, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Look {
    pub cam_pitch: f32, // degrees the camera tilts down toward the scene
    pub cam_yaw: f32,   // degrees around the target
    pub cam_dist: f32,  // distance from the focus point
    pub focus: f32,     // DoF focal distance (what stays sharp)
    pub aperture: f32,  // DoF f-stops — LOWER = more (tilt-shift) blur; 0 = DoF off
    pub bloom: f32,     // bloom intensity
    pub fog_start: f32,
    pub fog_end: f32,
    pub sun_pitch: f32,
    pub sun_yaw: f32,
    pub orbit: bool,
    pub dof_on: bool,
    pub bloom_on: bool,
    pub fog_on: bool,
    /// **SPRITE BILLBOARDS CAST REAL SUN SHADOWS.**
    ///
    /// ⚠️ THIS WAS OFF FOR ~260 MERGES ON A REASON THAT NO LONGER HOLDS. #88 ("Fix
    /// billboards casting a glitchy sweeping shadow") tagged every billboard
    /// `NotShadowCaster`, because a billboard yaws to face the camera every frame and its
    /// cast shadow was seen to swing across the ground as it re-oriented. Each sprite got a
    /// soft contact disc instead.
    ///
    /// Re-measured by rendering it: **the swing does not reproduce.** Sweeping `cam_yaw`
    /// 50 degrees at a frozen sun leaves every tree's shadow pointing the same way in world
    /// space — what changes is only which side of the trees you stand on. Three things had
    /// moved underneath that decision: the sun sits at a steeper pitch, ambient no longer
    /// floods the shadows flat (260 -> 80, see `WorldFeel::ambient`), and until #346 every
    /// sprite HOVERED above its own contact disc, so the disc read as a smudge on the
    /// ground rather than as the character's shadow. `AlphaMode::Mask(0.5)` was already on
    /// `sprite_material`, so the shadow is cut to the sprite's own silhouette rather than
    /// its quad — a tree casts a tree.
    ///
    /// ⚠️ THE COST IS DARKNESS IN DENSE COVER. Measured in forest at a low morning sun,
    /// standing inside a bank of tree shadow: mean luminance 28 and **56% of the frame
    /// below 16/255**, against mean 92 on the lit side. `WorldFeel::ambient` is the knob
    /// that fills shadow interiors, and it is the first thing to raise if deep forest reads
    /// as unplayable rather than atmospheric.
    ///
    /// The serde default is a NAMED FUNCTION, not `#[serde(default)]`: the derive form
    /// resolves to `bool::default()` (false) rather than to `Look::default()`, so every
    /// already-seeded `LOOK_FILE` on disk would have silently kept shadows off — the field
    /// would have looked enabled in the source and been disabled for anyone who had ever
    /// run the game.
    #[serde(default = "billboard_shadows_default")]
    pub billboard_shadows: bool,
    pub sprite_y: f32,     // world-y of a billboard's centre (grounds the padded sprite)
    pub sprite_scale: f32, // uniform scale of the sprite quads
    // A NARROW fov (telephoto) gives the HD-2D miniature compression AND makes DoF
    // shallow; a LARGER dof_sensor lengthens the virtual lens for stronger blur.
    pub fov: f32,
    pub dof_sensor: f32,
    pub anim_fps: f32, // walk-cycle playback speed
}

impl Default for Look {
    fn default() -> Self {
        // A first-guess HD-2D framing: a steep look-down, strong tilt-shift, warm
        // bloom. Tuned further via LOOK_FILE.
        Look {
            // Pitch raised from 21° so you look DOWN into the field a bit more — at the old
            // shallow angle a dense treeline overlapped into a solid "wall" across the
            // horizon (reading as a corridor). 30° sees the ground between/behind the trees
            // (they separate) while the sprites still read near head-on (edge-on only
            // sets in past ~55°). Yaw 0 keeps WASD square to the N/S/E/W sprites.
            cam_pitch: 30.0,
            cam_yaw: 0.0,
            cam_dist: 26.0,
            focus: 26.0, // track cam_dist so the followed hero stays sharp
            // ⚠️ **0 IS OFF, AND IT IS OFF BECAUSE IT HAS ALWAYS EFFECTIVELY BEEN OFF.** This
            // read 2.2 — a tilt-shift that softens the far field for a diorama look while the
            // followed hero stays sharp — and it never ran: DoF needs a depth prepass and this
            // camera had none, for its whole life. The prepass the HP decals need turns it on,
            // and at 2.2 it blurs the pixel art along with the far field. Set any positive
            // f-stop here to try it (higher = deeper focus = subtler); it is a look decision
            // that deserves its own pass, not a side effect of a decal landing.
            aperture: 0.0,
            // ⚠️ 0.15, NOT 0.4 — AND THE REASON IS THE SHADOW FIX. Bevy's `Bloom::NATURAL`
            // ships at 0.15 and 0.5 is its "old school" preset, so 0.4 was near-maximum
            // glow. That was survivable while the world was 5-7x too dark (the ground was
            // shadowing itself with an undisplaced copy — see `NotShadowCaster` on
            // `WorldGround`): almost nothing was bright enough to bloom, so a huge intensity
            // read as a tasteful rim on portals and embers.
            //
            // With the world correctly lit, everything is bright enough, and the same value
            // smears the entire frame into milk — which also made open water read as a
            // glowing HOLE rather than a surface, because bloom eats exactly the shading
            // gradients that tell you something is water.
            //
            // A brightness knob tuned against a lighting bug has to be retuned when the bug
            // is fixed. Emissives still read; they are emissive.
            bloom: 0.15,
            // Fog hugs the walkable corridor so you can't see off into an endless
            // plain, but is loose enough forward that the NEXT biome fades into view
            // ahead of you as you approach a border (the ground cross-fades by world
            // position — see `GroundBiome`). The border thicket still walls the sides;
            // Open the view WAY out so the overworld reads as an open field, not a tunnel
            // (heavy fog was a big part of the "corridor" feel — you could only see a strip
            // ahead). The distant backdrop skyline sits past this and fogs into the sky.
            // Pushed out with the bloom, for the same reason: fog is near-white, and against
            // a properly-lit world it was hazing the mid-field that used to be too dark to
            // notice. The far distance still dissolves into the sky.
            fog_start: 200.0,
            // ⚠️ EVERYTHING PAST `fog_end` IS PURE FOG COLOUR — a near-white wall. At 260 that
            // wall stood just past the shoreline, so the sea dissolved into it a few dozen
            // metres out and the coast read as "the water is gone".
            //
            // It was survivable when `fog_start` was 70 and the whole world was a dim,
            // close-pressed diorama. Once the ground stopped shadowing itself and the haze was
            // pulled back to 145, the band became a hard 115-unit ramp into white.
            //
            // ⚠️ AND EVERY SCREENSHOT I TOOK OF THE SEA OVERRODE IT. The look file in my
            // captures ran `fog_end` at 600-1200, so the water always receded properly for me
            // and hit a wall for anyone playing the defaults. Same failure as pinning
            // `fair_secs` and never seeing the wind: the harness hid the bug it should have
            // exposed. Defaults are what ship — measure those.
            fog_end: 500.0,
            sun_pitch: 55.0,
            sun_yaw: 40.0,
            orbit: false,
            dof_on: true,
            bloom_on: true,
            billboard_shadows: billboard_shadows_default(),
            fog_on: true,
            // DERIVED, not eyeballed. The billboard quad is 2.2 units and draws the WHOLE
            // canvas, of which the art fills the middle ~50% — measured mean bottom
            // padding 24.8% across every class and NPC sheet. So at `sprite_scale` 1.6 the
            // quad's bottom edge sits at `y - 1.76` and the art's FEET at
            // `y - 1.76 + 0.248*3.52`. Grounding the feet on y=0 gives 0.886.
            //
            // ⚠️ It was 0.72, which put the feet 0.166 BELOW the ground — everyone walked
            // shin-deep, the hero included, in town and battle alike. It went unnoticed for
            // as long as it did because the townsfolk were accidentally drawn at scale 1.0,
            // where the same offset floats them ABOVE the ground instead: half the crowd
            // sunk and half hovering reads as neither, until they are all the right size and
            // the whole plaza is standing in mud together.
            // …and now COMPUTED from that derivation rather than restating its result, so
            // the hero is grounded by the very constant the rest of the world uses. The
            // hand-written 0.886 and the derived 0.885984 differed by 1.6e-5 — harmless in
            // itself, and exactly the kind of two-sources drift that had the player standing
            // on the floor while everything around them hovered.
            sprite_y: grounded_centre(SPRITE_QUAD_HEIGHT * HERO_SPRITE_SCALE),
            sprite_scale: HERO_SPRITE_SCALE, // hero reads prominently in the diorama
            fov: 36.0,
            dof_sensor: 0.05,
            anim_fps: 10.0,
        }
    }
}

/// Last-seen mtime of [`LOOK_FILE`], to detect external edits.
#[derive(Resource, Default)]
pub struct LookWatch(pub Option<SystemTime>);

/// Tag: rotate to face the camera (yaw only) each frame — see [`billboard`].
#[derive(Component)]
pub struct Billboard;

/// Tag: a character sprite billboard whose footing + size are driven live from the
/// `Look` (see [`place_billboards`]). Distinct from [`Billboard`] so trees/clouds
/// (which also billboard) keep their own spawn scale + height.
#[derive(Component)]
pub struct HeroBillboard;

// ---- post-stack component builders ------------------------------------------

pub fn bloom_component(look: &Look) -> Bloom {
    let mut b = Bloom::NATURAL;
    b.intensity = look.bloom;
    b
}

pub fn dof_component(look: &Look) -> DepthOfField {
    DepthOfField {
        mode: DepthOfFieldMode::Bokeh,
        focal_distance: look.focus,
        aperture_f_stops: look.aperture,
        sensor_height: look.dof_sensor,
        max_circle_of_confusion_diameter: 64.0,
        max_depth: f32::INFINITY,
    }
}

pub fn fog_component(look: &Look) -> DistanceFog {
    DistanceFog {
        // Daytime haze — the ground fades into the sky-blue at the horizon.
        color: Color::srgb(0.62, 0.76, 0.92),
        falloff: FogFalloff::Linear {
            start: look.fog_start,
            end: look.fog_end,
        },
        ..default()
    }
}

/// Spawn the HD-2D camera (HDR + tonemap + the full post stack) and return it.
pub fn spawn_camera(commands: &mut Commands, look: &Look, initial: Transform) -> Entity {
    #[allow(unused_mut)]
    let mut cam = commands.spawn((
        Camera3d::default(),
        ambient_light(),
        Camera::default(),
        bevy::camera::Hdr,
        Tonemapping::TonyMcMapface,
        // METERED FOR SUNLIGHT, because the world is lit in real lux. Bevy's default is
        // `Exposure::BLENDER` (ev100 9.7) — 5.3 stops hot for an outdoor scene, which is
        // the whole of the "everything is too bright" report. `apply_sky` drives it from
        // `WorldFeel::exposure`; this is the value the first frame is taken at.
        bevy::camera::Exposure { ev100: DEFAULT_EV100 },
        bloom_component(look),
        fog_component(look),
        initial,
    ));
    // Order-Independent Transparency: composite every translucent surface (water
    // pools, cloud shadows, the path trail, rain) by per-pixel coverage instead of
    // the default per-object back-to-front sort. That sort re-decides draw order
    // each frame as the camera moves, which is what made the water "shimmer in and
    // out" — flat blended pools flipping in front of / behind each other and the
    // ground. OIT is order-independent, so it's stable. It forbids MSAA, so we swap
    // to FXAA for edge anti-aliasing on the low-poly geometry. This used to be gated
    // off the wasm build, which lacked the storage-buffer features OIT needs; there is
    // no wasm build any more, so it is unconditional.
    // ⚠️ **DEPTH OF FIELD IS OFF, AND FINDING OUT WHY IS THE STORY OF THIS LINE.** It was
    // spawned unconditionally for a long time and it did NOTHING: Bevy's DoF reads the depth
    // texture, this camera had no prepass (see below), and so the authored tilt-shift never
    // once ran. Adding the prepass for the HP decals switched it on by accident — measured,
    // the whole arena went soft at `aperture` 2.2, pixel-art sprites included, which is the
    // one thing this renderer must not do.
    //
    // That is the fourth inert instrument this repo has found (`MELD_GEAR_TIER`, `MELD_WIN`,
    // the MCP backpack), and the rule they all teach applies here: a feature nobody could see
    // was never tuned, so switching it on is a LOOK CHANGE and belongs in its own pass rather
    // than riding in on an unrelated one. The diorama blur may well be wanted — it is a
    // signature HD-2D effect and `Look::aperture`'s own comment asks for it — so the plumbing
    // stays and `aperture > 0` turns it on.
    if look.aperture > 0.0 {
        cam.insert(dof_component(look));
    }
    cam.insert((
        Msaa::Off,
        bevy::core_pipeline::oit::OrderIndependentTransparencySettings::default(),
        bevy::anti_alias::fxaa::Fxaa::default(),
        bevy::ui::picking_backend::UiPickingCamera,
    ));
    // **THE DEPTH PREPASS, AND WHY IT IS SAFE NOW.** A prepass was added once for
    // `bevy_water` and it BROKE THE MAZE: `GroundBiome` displaces the ground into rolling
    // hills in its vertex stage, `MaterialExtension` takes its prepass vertex stage from a
    // SEPARATE hook (`prepass_vertex_shader`), and that hook was not overridden — so the
    // prepass rasterized the ground FLAT and every part of the real displaced ground below
    // that sheet failed the depth test. The world rendered as a strip of land on the high
    // ridge with clear-colour sky beneath it, and this note recorded the prerequisite:
    // give the ground a prepass vertex entry applying the same `total_height` first.
    //
    // ⚠️ **THAT PREREQUISITE WAS MET LATER, FOR A DIFFERENT REASON, AND NOBODY CAME BACK
    // HERE.** `ground_prepass.wesl` exists — it was written so the terrain would stop
    // shadowing itself with an undisplaced sheet — and it applies exactly the same
    // `total_height` the main pass does, held to it byte-for-byte by
    // `the_two_ground_shaders_share_one_height_field`. The shadow map and the depth prepass
    // take their vertex stage from the SAME hook, so the moment that file landed, the
    // blocker written down here was gone and the note was the only thing still saying
    // otherwise. **A recorded blocker is a fact with a timestamp on it**; this one outlived
    // its cause by a long way and cost the HP decals a release.
    //
    // It buys `ForwardDecal`, which is how a combatant's HP is written ONTO its own glass
    // tube instead of being screen-space text steered to look as though it were. Verified by
    // RENDERING the overworld either side of the change, because that is the only thing that
    // could have shown the failure it used to cause.
    cam.insert(bevy::core_pipeline::prepass::DepthPrepass);
    cam.id()
}

/// Spawn the shadow-casting sun.
pub fn spawn_sun(commands: &mut Commands, look: &Look) {
    commands.spawn((
        DirectionalLight {
            illuminance: 9000.0,
            shadow_maps_enabled: true,
            color: Color::srgb(1.0, 0.96, 0.85),
            ..default()
        },
        sun_cascades(look),
        sun_transform(look),
    ));
}

/// **TWO CASCADES, ENDING WHERE THE FOG BEGINS.** Bevy's default is four cascades out to
/// 150 units, and every cascade is a full shadow pass over the 161k-vertex displaced ground
/// and every billboard in it. The camera looks down at a diorama from ~26 units: the first
/// cascade covers the play space around the party sharply, the second the mid-ground the
/// eye still reads shadows in. Nothing past the fog's onset needs one — it is fog colour.
pub fn sun_cascades(look: &Look) -> bevy::light::CascadeShadowConfig {
    bevy::light::CascadeShadowConfigBuilder {
        num_cascades: 2,
        minimum_distance: 0.1,
        maximum_distance: look.fog_start.clamp(60.0, 160.0),
        first_cascade_far_bound: 34.0,
        overlap_proportion: 0.2,
    }
    .build()
}

/// Camera transform orbiting `target` per the `Look` (auto-orbits when enabled).
pub fn camera_transform(look: &Look, target: Vec3, elapsed: f32) -> Transform {
    let yaw = if look.orbit {
        look.cam_yaw + elapsed * 12.0
    } else {
        look.cam_yaw
    };
    let (yr, pr) = (yaw.to_radians(), look.cam_pitch.to_radians());
    let offset = Vec3::new(yr.sin() * pr.cos(), pr.sin(), yr.cos() * pr.cos()) * look.cam_dist;
    let mut t = Transform::from_translation(target + offset);
    t.look_at(target, Vec3::Y);
    t
}

pub fn sun_transform(look: &Look) -> Transform {
    Transform::from_rotation(Quat::from_euler(
        EulerRot::YXZ,
        look.sun_yaw.to_radians(),
        -look.sun_pitch.to_radians(),
        0.0,
    ))
}

/// Push the `Look`'s post params into the live camera components + projection fov.
pub fn apply_post(
    look: &Look,
    proj: &mut Projection,
    bloom: Option<&mut Bloom>,
    dof: Option<&mut DepthOfField>,
    fog: Option<&mut DistanceFog>,
) {
    if let Projection::Perspective(p) = proj {
        p.fov = look.fov.to_radians();
    }
    if let Some(b) = bloom {
        b.intensity = look.bloom;
    }
    if let Some(d) = dof {
        d.focal_distance = look.focus;
        d.aperture_f_stops = look.aperture;
        d.sensor_height = look.dof_sensor;
    }
    if let Some(f) = fog {
        f.falloff = FogFalloff::Linear {
            start: look.fog_start,
            end: look.fog_end,
        };
    }
}

/// Seed the [`LOOK_FILE`] template if absent, so tuning persists across restarts.
pub fn seed_look_file(look: &Look) {
    // ⚠️ A REBUILD BEATS A STALE TUNING FILE, AND THIS USED TO BE THE OTHER WAY ROUND.
    //
    // The look file persists in /tmp between runs, and it OVERRIDES the compiled defaults.
    // Written once and never refreshed, that means any value ever seeded — possibly weeks
    // ago, from a build long since replaced — silently outranks the code, forever. Change a
    // default in `Look`, rebuild, run, and nothing happens: the old file is still winning.
    //
    // It cost a real debugging session. Bloom and fog defaults were fixed, merged, rebuilt
    // and confirmed present in the binary, and the game still rendered with the old numbers,
    // which reads exactly like a stale build — the one thing it was not. `cargo clean` would
    // never have helped.
    //
    // So the compiled defaults win whenever the BINARY IS NEWER than the file: a rebuild is
    // the developer saying "these are the numbers now". Hand-tuning between runs still
    // persists, which is the whole point of the file — it just stops surviving the rebuild
    // that was meant to replace it.
    let look_path = look_file();
    let stale = match (std::fs::metadata(&look_path), std::env::current_exe()) {
        (Ok(f), Ok(exe)) => match (f.modified(), std::fs::metadata(&exe).and_then(|m| m.modified())) {
            (Ok(file_t), Ok(exe_t)) => exe_t > file_t,
            _ => false,
        },
        // No file yet: seed it.
        (Err(_), _) => true,
        _ => false,
    };
    if stale {
        if let Ok(s) = serde_json::to_string_pretty(look) {
            let _ = std::fs::write(&look_path, s);
        }
    }
}

/// Reload `Look` from [`LOOK_FILE`] when it changes on disk; returns true if it did.
pub fn reload_look(look: &mut Look, watch: &mut LookWatch) -> bool {
    let look_path = look_file();
    if let Ok(meta) = std::fs::metadata(&look_path) {
        let mtime = meta.modified().ok();
        if mtime != watch.0 {
            watch.0 = mtime;
            if let Ok(s) = std::fs::read_to_string(&look_path) {
                match serde_json::from_str::<Look>(&s) {
                    Ok(new) => {
                        *look = new;
                        return true;
                    }
                    Err(e) => warn!("bad {look_path}: {e}"),
                }
            }
        }
    }
    false
}

/// Take `shot` to [`AUTO_SHOT`] if a screenshot was requested via [`SHOT_REQ`].
pub fn maybe_screenshot(commands: &mut Commands, shot: Screenshot) {
    let req = shot_req();
    if std::fs::metadata(&req).is_ok() {
        let _ = std::fs::remove_file(&req);
        commands
            .spawn(shot)
            .observe(save_to_disk(auto_shot()));
    }
}

/// System: ground + scale every [`HeroBillboard`] from the live `Look` (so the hero
/// footing + size stay tunable by eye). World props/monsters use only [`Billboard`]
/// and keep their own spawn-baked scale/height. Sets local translation.y + scale
/// only; [`billboard`] sets rotation, so they don't fight.
/// **THE CENTRE-Y THAT GROUNDS A SPRITE QUAD DRAWN AT `scale`.**
///
/// `Look::sprite_y` is a LENGTH, tuned against `Look::sprite_scale`: half the quad minus the
/// art's own bottom padding, which is what puts the feet on y=0. So a quad at some other
/// scale wants that length scaled *in proportion* — never MULTIPLIED by the new scale, which
/// is the arithmetic that had every creature in the world floating. At the creature scale of
/// 2.0 the bad form lifts the centre to 1.77 where grounding wants 1.11, i.e. a third of the
/// animal's own body clear of the ground. Reported as, exactly, "the piggy is flying through
/// the air".
///
/// The hero never hit it because `place_billboards` assigns `sprite_y` and `sprite_scale`
/// together, so it only ever draws at the calibration point. Anything spawning a billboard at
/// its own scale — creatures, bosses, townsfolk — has to come through here.
pub fn grounded_sprite_y(scale: f32) -> f32 {
    grounded_centre(SPRITE_QUAD_HEIGHT * scale)
}

pub fn place_billboards(look: Res<Look>, mut q: Query<&mut Transform, With<HeroBillboard>>) {
    let scale = Vec3::splat(look.sprite_scale);
    for mut t in &mut q {
        if t.translation.y != look.sprite_y || t.scale != scale {
            t.translation.y = look.sprite_y;
            t.scale = scale;
        }
    }
}

/// Yaw-only rotation turning a billboard quad's FRONT (+Z) face toward the camera,
/// with both points in **world** space. Upright (never pitches); returns identity
/// when the camera is directly overhead (degenerate horizontal direction).
///
/// Facing the FRONT (+Z) — not the away-vector — matters: the away-vector shows the
/// quad's back face, mirroring the sprite so side facings point the wrong way (a
/// right-facing "east" sprite would read as walking left). Facing the front also
/// keeps [`cyl_billboard_mesh`]'s cylindrical lighting normals bowed at the viewer.
///
/// Pure + world-space so it can be exhaustively unit-tested — see the tests below,
/// which pin the facing dead-on at large world coordinates (the regression guard).
pub fn billboard_yaw(sprite_world: Vec3, cam_world: Vec3) -> Quat {
    let mut at = cam_world;
    at.y = sprite_world.y; // upright — yaw only
    let dir = (at - sprite_world).normalize_or_zero();
    if dir.length_squared() > 0.0 {
        Quat::from_rotation_arc(Vec3::Z, dir)
    } else {
        Quat::IDENTITY
    }
}

/// The set [`billboard`] runs in, and **the only thing anything may order against**.
///
/// ⚠️ `billboard` IS REGISTERED ONCE PER SCREEN — City, Overworld and Battle each add it
/// to `Update` behind their own `run_if`. Bevy turns a bare system into a `SystemTypeSet`
/// for ordering, and a type registered more than once in one schedule makes that set
/// AMBIGUOUS: `.after(hd2d::billboard)` then panics at schedule init with "cannot be used
/// for ordering if ambiguous", taking the whole app down before the first frame.
///
/// It shipped that way. `cargo test` never builds the real `App`, so nothing in CI
/// constructs this schedule — the game simply failed to boot while every check stayed
/// green. Order against this SET instead; it names one thing however many times the
/// system is added.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct BillboardSet;

/// System: rotate every [`Billboard`] to face the camera (yaw only, stays upright).
///
/// Both the sprite and the camera are read in **world** space via [`GlobalTransform`].
/// This is load-bearing: billboards are children of a root translated to the entity's
/// world position (so the walk-animation root can move the whole thing as one). Reading
/// the child's *local* `Transform` — its translation is ~origin — would compute facing
/// relative to the world origin, which only looks right *near* it. Far out in the maze
/// that error grows until the sprite turns edge-on and collapses to a "paper" sliver
/// (the overworld roams far from origin as you dive, so this is not hypothetical).
///
/// Invariant: a billboard's ancestors carry only translation/scale, never rotation —
/// so writing the local rotation here sets the intended world rotation. (Every spawn
/// site upholds this: hero/creature roots use `Transform::from_translation`.)
pub fn billboard(
    cam_q: Query<&GlobalTransform, (With<Camera3d>, Without<Billboard>)>,
    mut q: Query<(&mut Transform, &GlobalTransform), With<Billboard>>,
) {
    let Ok(cam) = cam_q.single() else { return };
    let cam_world = cam.translation();
    for (mut t, gt) in &mut q {
        let want = billboard_yaw(gt.translation(), cam_world);
        // Write only when the yaw moved: a `DerefMut` write flags the transform changed
        // whether or not the value did, and every flagged transform is re-propagated and
        // re-extracted for the GPU. With a standing camera that was ~2,000 dirty
        // transforms a frame for nothing.
        if t.rotation != want {
            t.rotation = want;
        }
    }
}

/// Apply [`Look::billboard_shadows`] to every sprite billboard, both ways, every frame —
/// so the toggle is live and a `LOOK_FILE` edit A/Bs it inside a running game rather than
/// across two builds. Defaults ON; see the field for why #88 turned it off and why that
/// reason was re-measured and did not hold.
pub fn billboard_shadow_policy(
    mut commands: Commands,
    look: Res<Look>,
    tagged: Query<Entity, (With<Billboard>, With<NotShadowCaster>, Without<NoShadowEver>)>,
    untagged: Query<Entity, (With<Billboard>, Without<NotShadowCaster>)>,
    mut discs: Query<&mut Visibility, With<ContactShadow>>,
) {
    // The contact disc is the STAND-IN for a cast shadow, so exactly one of the two shows.
    // Driven every frame from the same flag, or the toggle leaves a doubled shadow behind.
    let want = if look.billboard_shadows { Visibility::Hidden } else { Visibility::Inherited };
    for mut v in &mut discs {
        if *v != want {
            *v = want;
        }
    }
    if look.billboard_shadows {
        // Hand the shadow back. Doing it here rather than at spawn keeps the toggle live,
        // so `LOOK_FILE` can A/B it in a running game instead of across two builds.
        for e in &tagged {
            commands.entity(e).try_remove::<NotShadowCaster>();
        }
        return;
    }
    for e in &untagged {
        // `try_insert`, not `insert`: a billboard can be despawned (screen swap,
        // actor cleanup) between this query and command application — a plain
        // `insert` panics on the now-missing entity.
        commands.entity(e).try_insert(NotShadowCaster);
    }
}

// ---- 8-direction pixel-sprite characters ------------------------------------

/// Sprite facings, clockwise from front. Index 0 (`south`) faces +Z — toward a
/// camera parked behind the subject — so a subject walking +Z shows its front.
pub const DIRS: [&str; 8] = [
    "south",
    "south-east",
    "east",
    "north-east",
    "north",
    "north-west",
    "west",
    "south-west",
];

/// Map a heading to the nearest of the 8 [`DIRS`]. Pass `(screen_right, toward_cam)`
/// for camera-relative facing: `+y` = toward the viewer → index 0 (`south`/front),
/// `+x` = screen-right → index 2 (`east`).
pub fn dir_index(h: Vec2) -> usize {
    if h.length_squared() < 1e-9 {
        return 0;
    }
    let mut a = h.x.atan2(h.y).to_degrees(); // +y = toward viewer → 0° = south (front)
    if a < 0.0 {
        a += 360.0;
    }
    ((a / 45.0).round() as usize) % 8
}

/// Loaded frame handles for one character: an idle rotation + a walk clip per dir.
/// Follows a character folder's on-disk layout: `<base>/rotations/<dir>.png` and
/// `<base>/animations/<anim>/<dir>/frame_NNN.png` (the same shape `metadata.json`
/// describes, though its `folder` prefix can go stale after a re-export, so we key
/// off the real directory instead).
#[derive(Clone)]
pub struct CharacterFrames {
    pub idle: [Handle<Image>; 8],
    pub walk: [Vec<Handle<Image>>; 8],
    /// Extra named clips (a class's battle attack + special abilities), each indexed
    /// `[dir]` → frames. Played once in battle via [`CharSprite::action`]; the
    /// overworld only uses `idle`/`walk`, so this may be empty.
    pub clips: std::collections::HashMap<String, [Vec<Handle<Image>>; 8]>,
    /// Which of its pixels burn, for a creature that lights itself.
    pub glow: Option<&'static crate::glow::Glow>,
    /// The colors a hero wears over the ones they were drawn in.
    pub dyed: Option<crate::dyes::Dyed>,
    /// Other colors than it was drawn in.
    pub coat: Option<&'static crate::coats::Coat>,
}

/// Load a character's sprites from its asset folder. `base` is the character dir
/// (e.g. `characters/psyker`), `anim` the walk clip, `frame_count` its
/// length.
pub fn load_character(
    assets: &AssetServer,
    base: &str,
    anim: &str,
    frame_count: usize,
) -> CharacterFrames {
    let idle = std::array::from_fn(|i| assets.load(format!("{base}/rotations/{}.png", DIRS[i])));
    let walk = std::array::from_fn(|i| {
        (0..frame_count)
            .map(|f| {
                assets.load(format!(
                    "{base}/animations/{anim}/{}/frame_{f:03}.png",
                    DIRS[i]
                ))
            })
            .collect()
    });
    CharacterFrames {
        idle,
        walk,
        clips: std::collections::HashMap::new(),
        glow: None,
        dyed: None,
        coat: None,
    }
}

/// Load a character with idle rotations + a set of named animation clips (each
/// `<base>/animations/<name>/<dir>/frame_NNN.png`, `frames` long). The clip named
/// `walk` also fills the locomotion `walk` field; the rest ride [`CharacterFrames::clips`]
/// for battle attack/special playback. This is the PixelLab layout (one folder per
/// class, one subfolder per v3 animation clip). A clip that is not `all_round` is loaded for a
/// hero seen from behind and is empty for every other side.
pub fn load_character_clips(
    assets: &AssetServer,
    base: &str,
    clips: &[(&str, usize, bool)],
) -> CharacterFrames {
    let idle = std::array::from_fn(|i| assets.load(format!("{base}/rotations/{}.png", DIRS[i])));
    let load_clip = |name: &str, frames: usize, all_round: bool| -> [Vec<Handle<Image>>; 8] {
        std::array::from_fn(|i| {
            (0..if all_round || DIRS[i] == "north" { frames } else { 0 })
                .map(|f| {
                    assets.load(format!("{base}/animations/{name}/{}/frame_{f:03}.png", DIRS[i]))
                })
                .collect()
        })
    };
    let mut map = std::collections::HashMap::new();
    let mut walk: [Vec<Handle<Image>>; 8] = std::array::from_fn(|_| Vec::new());
    for (name, frames, all_round) in clips {
        let c = load_clip(name, *frames, *all_round);
        if *name == "walk" {
            walk = c.clone();
        }
        map.insert(name.to_string(), c);
    }
    CharacterFrames {
        idle,
        walk,
        clips: map,
        glow: None,
        dyed: None,
        coat: None,
    }
}

/// Load a CREATURE's sprites, where each clip declares whether it was drawn for all
/// eight facings or for **south only**.
///
/// The asymmetry is about where a clip is SEEN, not about saving money for its own sake.
/// Walking happens on the overworld, where a creature crosses the view in every
/// direction — a body that slides sideways while facing you is exactly what reads as
/// broken — so the walk is drawn eight times. An attack is only ever seen inside a
/// BATTLE, where the arena faces the party, so its other seven directions would be art
/// for a camera angle that never occurs; the south clip is reused for every facing.
///
/// A clip marked non-directional costs one clip's worth of textures rather than eight,
/// because the same handles are shared across all eight slots.
pub fn load_creature_clips(
    assets: &AssetServer,
    base: &str,
    clips: &[(&str, usize, bool)],
) -> CharacterFrames {
    let idle = std::array::from_fn(|i| assets.load(format!("{base}/rotations/{}.png", DIRS[i])));
    let mut map = std::collections::HashMap::new();
    let mut walk: [Vec<Handle<Image>>; 8] = std::array::from_fn(|_| Vec::new());
    for (name, frames, directional) in clips {
        let load_dir = |dir: &str| -> Vec<Handle<Image>> {
            (0..*frames)
                .map(|f| assets.load(format!("{base}/animations/{name}/{dir}/frame_{f:03}.png")))
                .collect()
        };
        let c: [Vec<Handle<Image>>; 8] = if *directional {
            std::array::from_fn(|i| load_dir(DIRS[i]))
        } else {
            let south = load_dir("south");
            std::array::from_fn(|_| south.clone())
        };
        if *name == "walk" {
            walk = c.clone();
        }
        map.insert(name.to_string(), c);
    }
    CharacterFrames {
        idle,
        walk,
        clips: map,
        glow: None,
        dyed: None,
        coat: None,
    }
}

/// A movement-driven character billboard: it walks (cycles the clip) while its
/// entity moves and faces its heading; idles otherwise. Put it on the entity root
/// (which moves); it drives its billboard child's material `mat`.
///
/// `facing` is stored in **world** space, and the rendered sprite is whichever of
/// the 8 rotations best matches that heading *as seen from the current camera* — so
/// orbiting the camera around a standing character reveals its other sides (the 3D
/// illusion) without the character turning.
#[derive(Component)]
pub struct CharSprite {
    pub frames: CharacterFrames,
    pub mat: Handle<StandardMaterial>,
    /// A CONDITION RIM's material, while this body is wearing one.
    ///
    /// ⚠️ **It is written here, in the same breath as the base frame, for the reason the
    /// emissive layer below is.** The rim is a tinted COPY of the sprite drawn a little
    /// larger and a hair behind, so it has to show the same pose — and its texture is a
    /// clone taken when the condition landed, which freezes it on whichever frame the body
    /// happened to be on. The body then walks and turns underneath a silhouette that does
    /// not, so a hero facing away from the camera wears an aura facing the camera.
    ///
    /// Mirroring it from the system that OWNS the rim instead means a system in a different
    /// tuple with no ordering against this one, which is the judder `emissive_texture`
    /// already records. Set together, the pose can never be half-applied.
    pub rim: Option<Handle<StandardMaterial>>,
    pub timer: Timer,
    pub frame: usize,
    pub facing: Vec2, // world-space heading (xz) the character faces
    pub last: Vec3,
    pub still: f32, // seconds since last movement (grace against snapshot gaps)
    /// When set, the character's world facing is pinned to this heading and never
    /// follows its movement — a battle hero keeps facing the monsters even as it
    /// lunges in and recoils back (otherwise the recoil would spin it around). The
    /// walk cycle still plays while it moves; only the direction is locked.
    pub locked: Option<Vec2>,
    /// When set `(clip_name, elapsed_secs)`, play that one-shot clip (a battle attack
    /// or special) instead of walk/idle until it finishes, then clear back to None.
    /// Set by the battle layer when an actor strikes; ignored in the overworld.
    pub action: Option<(String, f32)>,
    /// When true, render the FRONT (camera-facing) frame regardless of world facing —
    /// used in battle so the hero currently awaiting your command turns to look at you,
    /// while everyone else keeps their fighting stance. Doesn't touch `facing`, so the
    /// lunge direction (driven off `SpriteQuad.forward`) is unaffected.
    pub face_cam: bool,
    /// **A FIXED FRAME OF [`DIRS`], IN SCREEN SPACE**, overriding the world-facing
    /// lookup — the same override `face_cam` is, but for any pose rather than dead front.
    ///
    /// A battle hero is locked facing the monsters, and the monsters stand between it and
    /// the far edge of the arena while the camera sits behind it. Resolved through the
    /// world→screen mapping, that is index 4 (`north`) — the character's BACK — so every
    /// hero in your own party renders as an unrecognisable dark silhouette while the same
    /// art reads perfectly on the overworld. A class you cannot tell apart in the one
    /// screen where you command it is the whole cost of it.
    ///
    /// Separate from `facing` on purpose: `SpriteQuad::forward` — which aims the lunge and
    /// the recoil — is built from the world facing, so turning the ART toward the viewer
    /// must not turn the COMBAT direction with it.
    pub view_dir: Option<usize>,
    pub stance: crate::poses::Stance,
    /// Seconds into its breath, which no two bodies begin together.
    pub breath: f32,
}

impl CharSprite {
    pub fn new(frames: CharacterFrames, mat: Handle<StandardMaterial>, start: Vec3) -> Self {
        static MADE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let made = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        CharSprite {
            frames,
            mat,
            rim: None,
            timer: Timer::from_seconds(0.1, TimerMode::Repeating),
            frame: 0,
            facing: Vec2::new(0.0, 1.0), // world south (+Z) — faces a yaw-0 camera
            last: start,
            still: 1.0, // start idle
            locked: None,
            action: None,
            face_cam: false,
            view_dir: None,
            stance: default(),
            breath: (made % 97) as f32 * 1.618,
        }
    }
}

const IDLE_FPS: f32 = 7.0;

/// System: advance each [`CharSprite`] from its root's movement and swap its
/// material's texture to the right frame/facing. Server snapshots arrive at a
/// lower rate than render frames, so a short `still` grace keeps the walk cycle
/// playing across the gaps rather than stuttering to idle every other frame.
pub fn animate_chars(
    time: Res<Time>,
    look: Res<Look>,
    cam_q: Query<&GlobalTransform, With<Camera3d>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut masks: ResMut<crate::glow::GlowMasks>,
    mut coats: ResMut<crate::coats::Coats>,
    mut poses: ResMut<crate::poses::Poses>,
    vat: Res<crate::dyes::DyeVat>,
    mut q: Query<(&Transform, &mut CharSprite)>,
) {
    let dt = time.delta_secs();
    poses.next_frame();
    masks.next_frame();
    let fps = look.anim_fps.max(1.0);
    // Facing is chosen **relative to the camera** so the shown side always matches the
    // current view (orbiting reveals a character's other sides — the HD-2D illusion).
    // Project the camera's forward/right onto the ground plane for the screen basis.
    let (fwd, right) = match cam_q.single() {
        Ok(cam) => {
            let f = Vec3::from(cam.forward());
            let r = Vec3::from(cam.right());
            (
                Vec2::new(f.x, f.z).normalize_or_zero(),
                Vec2::new(r.x, r.z).normalize_or_zero(),
            )
        }
        Err(_) => (Vec2::new(0.0, -1.0), Vec2::new(1.0, 0.0)),
    };
    for (tf, mut cs) in &mut q {
        let pos = tf.translation;
        let d = pos - cs.last;
        cs.last = pos;
        let horiz = Vec2::new(d.x, d.z);
        // Track movement for the walk/idle cycle regardless of facing.
        let moving = horiz.length() > 2e-3;
        if moving {
            cs.still = 0.0;
        } else {
            cs.still += dt;
        }
        // Update the WORLD facing from movement (a small threshold so smoothed
        // near-stop jitter doesn't spin it) — UNLESS the facing is pinned (battle
        // heroes always face the monsters).
        if let Some(l) = cs.locked {
            cs.facing = l;
        } else if moving {
            cs.facing = horiz.normalize();
        }
        // Pick the sprite for the world facing *as seen from the camera* — this is
        // what makes the character look 3D when you orbit: same facing, new side.
        // `face_cam` overrides it to the front frame (DIRS[0]) so a hero awaiting a
        // command looks at the viewer, without disturbing its locked lunge direction.
        let dir = if cs.face_cam {
            0
        } else if let Some(d) = cs.view_dir {
            d % 8
        } else {
            let toward_cam = -cs.facing.dot(fwd); // + = facing the viewer (front)
            let screen_right = cs.facing.dot(right);
            dir_index(Vec2::new(screen_right, toward_cam))
        };

        cs.timer.set_duration(Duration::from_secs_f32(1.0 / fps));
        cs.timer.tick(time.delta());
        if cs.timer.just_finished() {
            cs.frame = cs.frame.wrapping_add(1);
        }
        // A one-shot action clip (battle attack / special) takes over the sprite until
        // it plays out, then clears back to walk/idle. `take()` avoids borrowing `cs`
        // twice (the clip lookup needs `&cs.frames`).
        let mut action_tex = None;
        if let Some((name, t)) = cs.action.take() {
            let t2 = t + dt;
            let mut done = true;
            if let Some(clip) = cs.frames.clips.get(&name) {
                let per = clip[dir].len();
                if per > 0 {
                    let idx = (t2 * fps) as usize;
                    if idx < per {
                        action_tex = Some(clip[dir][idx].clone());
                        done = false;
                    }
                }
            }
            if !done {
                cs.action = Some((name, t2));
            }
        }
        cs.breath += dt;
        let walk = &cs.frames.walk[dir];
        let tex = if let Some(t) = action_tex {
            t
        } else if cs.still < 0.2 && !walk.is_empty() {
            walk[cs.frame % walk.len()].clone()
        } else {
            // The end bosses have one drawn for them, from the front.
            let drawn = cs.frames.clips.get("idle").map(|c| &c[dir]).filter(|c| dir == 0 && !c.is_empty());
            match drawn {
                Some(clip) if cs.stance == crate::poses::Stance::Stand => {
                    clip[(cs.breath * IDLE_FPS) as usize % clip.len()].clone()
                }
                _ => poses.of(&cs.frames.idle[dir], crate::poses::Pose::at(cs.stance, cs.breath), &mut images),
            }
        };
        let tex = vat.of(&tex, cs.frames.dyed);
        // Read before write: `get_mut` alone flags the material modified and the render
        // world rebuilds its bind group — for EVERY character in view, every frame, whether
        // or not the frame moved. Measured while walking: 6 ms a frame of
        // `prepare_erased_assets<StandardMaterial>` on the render thread, which is the
        // frame's critical path.
        let lit = cs.frames.glow.map(|glow| masks.of(&tex, glow, &mut images));
        let tex = match cs.frames.coat {
            Some(coat) => coats.of(&tex, &cs.frames.idle[0], coat, cs.frames.glow, &mut images),
            None => tex,
        };
        let lit = lit.unwrap_or_else(|| tex.clone());
        let moved = mats.get(&cs.mat).is_some_and(|m| {
            m.base_color_texture.as_ref() != Some(&tex) || m.emissive_texture.as_ref() != Some(&lit)
        });
        // A condition rim is a copy of this sprite, so it wears this frame too — and it is
        // checked on its OWN material, because a rim spawned mid-walk starts on a stale
        // pose while the body's material is already correct and `moved` is false.
        let rim_moved = cs.rim.as_ref().is_some_and(|h| {
            mats.get(h).is_some_and(|m| m.base_color_texture.as_ref() != Some(&tex))
        });
        if !moved && !rim_moved {
            continue;
        }
        if rim_moved {
            if let Some(mut m) = cs.rim.as_ref().and_then(|h| mats.get_mut(h)) {
                m.base_color_texture = Some(tex.clone());
            }
        }
        if !moved {
            continue;
        }
        if let Some(mut m) = mats.get_mut(&cs.mat) {
            // The emissive layer is the SAME frame, set in the same breath. Mirroring it
            // from `illuminate_players` instead means a system in a different tuple, with
            // no ordering against this one, sometimes reads the texture before this frame
            // is applied and sometimes after — at night, where emissive dominates, that
            // paints the previous pose over the current one on every other frame and the
            // character judders. Set together, a frame can never be half-applied. Harmless
            // for sprites that never light up, whose `emissive` colour stays black.
            m.base_color_texture = Some(tex);
            m.emissive_texture = Some(lit);
        }
    }
}

/// Build the **lit**, alpha-masked, double-sided material a sprite billboard uses.
/// `tint` multiplies the texture (a cheap palette swap); `tex` is the first frame.
/// Lit (not unlit) so the sun + ambient model the sprite — paired with the
/// cylindrical normals of [`cyl_billboard_mesh`], a flat sprite reads rounded
/// instead of like a paper cut-out (the HD-2D depth trick, no new art needed).
pub fn sprite_material(tint: Color, tex: Handle<Image>) -> StandardMaterial {
    StandardMaterial {
        base_color: tint,
        base_color_texture: Some(tex.clone()),
        // The emissive layer is the SAME texture, always, for every sprite billboard
        // in the game. `emissive` defaults to BLACK so this changes nothing until
        // something lights the sprite up — and when something does, the glow
        // MODULATES the art instead of being added flat across the quad. That trap
        // has now bitten this repo three times (the overworld's whole-sprite reach
        // pulse, the condition rim, and the battle night glow, which painted every
        // creature in the arena a solid white silhouette). One place, so a future
        // caller cannot reintroduce it: a self-lit sprite is textured by construction.
        emissive_texture: Some(tex),
        perceptual_roughness: 0.95,
        metallic: 0.0,
        reflectance: 0.05, // matte — no specular hotspot sliding across the sprite
        double_sided: true,
        cull_mode: None,
        alpha_mode: AlphaMode::Mask(0.5),
        ..default()
    }
}

/// How much of a sprite's shading normal points at the SKY. Dominant on purpose: this is
/// the component a camera orbit cannot touch (billboards yaw only, so local +Y is world
/// +Y), and it is what keeps a tree the same brightness from every side.
pub const SPRITE_SKY_BIAS: f32 = 1.0;
/// How far the impostor fan bows sideways off that sky normal — the surviving half of the
/// left-to-dark-to-right rounding. Kept well under the sky bias so the bow MODULATES the
/// shading instead of deciding it.
pub const SPRITE_BOW: f32 = 0.45;

/// The impostor fan's normal at `ang` across the sprite's width: a lateral bow around
/// world-up. Shared by every billboard mesh so they cannot drift apart — a bust that
/// shaded differently from the full sprite beside it would read as a lighting bug.
pub fn fan_normal(ang: f32) -> [f32; 3] {
    let (s_, c_) = (ang.sin() * SPRITE_BOW, ang.cos() * SPRITE_BOW);
    let inv = 1.0 / (s_ * s_ + SPRITE_SKY_BIAS * SPRITE_SKY_BIAS + c_ * c_).sqrt();
    [s_ * inv, SPRITE_SKY_BIAS * inv, c_ * inv]
}

/// A flat sprite quad whose **normals fan outward** across its width like a
/// vertical half-cylinder (positions stay planar). Under directional light this
/// shades the sprite left-to-dark-to-right, giving a flat billboard volumetric
/// form — the cheap HD-2D "impostor" depth trick. `arc_deg` is the total bow
/// (≈50-70° reads rounded without wrapping too hard).
///
/// ⚠️ THE FAN MUST BOW AROUND WORLD-UP, NOT AROUND THE VIEW. These normals used to be
/// `[sin(ang), 0, cos(ang)]` — purely horizontal, so the fan's MEAN normal pointed
/// straight at the camera. A billboard yaws to face you every frame, so that mean normal
/// yaws too: orbit 180 degrees and `dot(N, sun)` runs from about +0.7 to -0.7, and every
/// tree in the world goes black and comes back as you spin. Don caught it as "the trees
/// suddenly get cast in shadow when you spin the camera, and they turn bright again when
/// you spin it back", which is that dot product described exactly.
///
/// It was latent from the day the impostor trick landed and only became visible when the
/// terrain started casting its own shadows and the sun became the dominant light — before
/// that the scene was ambient-flat and the directional term was too small to notice. A
/// lighting bug can sit in plain sight for as long as nothing is bright enough to show it.
///
/// [`billboard_yaw`] is YAW-ONLY and upright, which is what makes the fix a one-liner:
/// local +Y is world +Y for every billboard in the game, always, so a normal component
/// along +Y is the one direction the camera cannot rotate. The fan now leans on that —
/// `SPRITE_SKY_BIAS` of sky against a `SPRITE_BOW` of lateral — so a sprite is lit chiefly
/// from above like the ground it stands on, and the bow survives as the left-to-right
/// gradient it was always for. The rounding is subtler than it was; a sprite that goes
/// fully dark from one side is not a trade worth making for it.
pub fn cyl_billboard_mesh(w: f32, h: f32, cols: usize, arc_deg: f32) -> Mesh {
    use bevy::mesh::{Indices, PrimitiveTopology};
    use bevy::asset::RenderAssetUsages;

    let cols = cols.max(1);
    let arc = arc_deg.to_radians();
    let mut positions = Vec::with_capacity((cols + 1) * 2);
    let mut normals = Vec::with_capacity((cols + 1) * 2);
    let mut uvs = Vec::with_capacity((cols + 1) * 2);
    let mut indices = Vec::with_capacity(cols * 6);
    for i in 0..=cols {
        let t = i as f32 / cols as f32; // 0..1 across the width
        let x = (t - 0.5) * w;
        let ang = (t - 0.5) * arc; // fan the normal from -arc/2 .. +arc/2
        let n = fan_normal(ang);
        positions.push([x, h * 0.5, 0.0]);
        positions.push([x, -h * 0.5, 0.0]);
        normals.push(n);
        normals.push(n);
        uvs.push([t, 0.0]);
        uvs.push([t, 1.0]);
    }
    for i in 0..cols {
        let (a, b, c, d) = (
            (i * 2) as u32,
            (i * 2 + 1) as u32,
            (i * 2 + 2) as u32,
            (i * 2 + 3) as u32,
        );
        indices.extend_from_slice(&[a, b, c, c, b, d]);
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// Like [`cyl_billboard_mesh`] but showing only the TOP `crop` fraction of the
/// texture — a "bust" (head→torso). The top edge stays at `+h/2` (so a bust's head
/// lines up with a full sprite's head at the same transform); the bottom edge and
/// its UV are pulled up to `crop`. Used to stack a back row tight behind the front
/// without their legs cluttering.
pub fn bust_billboard_mesh(w: f32, h: f32, cols: usize, arc_deg: f32, crop: f32) -> Mesh {
    use bevy::mesh::{Indices, PrimitiveTopology};
    use bevy::asset::RenderAssetUsages;

    let cols = cols.max(1);
    let arc = arc_deg.to_radians();
    let crop = crop.clamp(0.05, 1.0);
    let mut positions = Vec::with_capacity((cols + 1) * 2);
    let mut normals = Vec::with_capacity((cols + 1) * 2);
    let mut uvs = Vec::with_capacity((cols + 1) * 2);
    let mut indices = Vec::with_capacity(cols * 6);
    for i in 0..=cols {
        let t = i as f32 / cols as f32;
        let x = (t - 0.5) * w;
        let ang = (t - 0.5) * arc;
        let n = fan_normal(ang);
        positions.push([x, h * 0.5, 0.0]); // top (head)
        positions.push([x, h * 0.5 - crop * h, 0.0]); // cropped bottom
        normals.push(n);
        normals.push(n);
        uvs.push([t, 0.0]);
        uvs.push([t, crop]);
    }
    for i in 0..cols {
        let (a, b, c, d) = (
            (i * 2) as u32,
            (i * 2 + 1) as u32,
            (i * 2 + 2) as u32,
            (i * 2 + 3) as u32,
        );
        indices.extend_from_slice(&[a, b, c, c, b, d]);
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// A small faceted octahedron — a "diamond" gem used as a floating target marker.
/// Flat-shaded per face (verts duplicated with a face normal) so each facet catches
/// the light + bloom as it spins. `r` is the equator radius, `half_h` the tip reach.
pub fn diamond_mesh(r: f32, half_h: f32) -> Mesh {
    use bevy::mesh::{Indices, PrimitiveTopology};
    use bevy::asset::RenderAssetUsages;

    let top = [0.0, half_h, 0.0];
    let bot = [0.0, -half_h, 0.0];
    let e = [[r, 0.0, 0.0], [0.0, 0.0, r], [-r, 0.0, 0.0], [0.0, 0.0, -r]];
    // Eight triangles, wound so each face normal points outward.
    let faces = [
        [top, e[0], e[1]],
        [top, e[1], e[2]],
        [top, e[2], e[3]],
        [top, e[3], e[0]],
        [bot, e[1], e[0]],
        [bot, e[2], e[1]],
        [bot, e[3], e[2]],
        [bot, e[0], e[3]],
    ];
    let mut positions = Vec::with_capacity(24);
    let mut normals = Vec::with_capacity(24);
    let mut uvs = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(24);
    for (fi, f) in faces.iter().enumerate() {
        let (a, b, c) = (Vec3::from(f[0]), Vec3::from(f[1]), Vec3::from(f[2]));
        let n = (b - a).cross(c - a).normalize_or_zero();
        for v in f {
            positions.push(*v);
            normals.push([n.x, n.y, n.z]);
            uvs.push([0.5, 0.5]);
        }
        let base = (fi * 3) as u32;
        indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// The marker over whoever is being given an order: steps down to a point, in the sprites' own
/// pixels, with their dark outline round it.
pub fn turn_marker_mesh() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};

    const STEPS: [(f32, f32); 5] = [(9.0, 2.0), (7.0, 2.0), (5.0, 2.0), (3.0, 2.0), (1.0, 1.0)];
    const INK: [u8; 3] = [20, 13, 18];
    let tones = |up: f32, side: f32| match (up, side) {
        (u, _) if u > 0.5 => [255, 246, 196],
        (u, _) if u < -0.5 => [124, 78, 40],
        (_, s) if s < -0.5 => [250, 208, 92],
        (_, s) if s > 0.5 => [178, 118, 50],
        _ => [224, 168, 66],
    };
    let (mut at, mut paint, mut order) = (Vec::new(), Vec::new(), Vec::new());
    let mut block = |wide: f32, floor: f32, roof: f32, ink: bool| {
        for n in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z] {
            let u = if n.y == 0.0 { Vec3::Y } else { Vec3::X };
            let v = n.cross(u);
            let first = at.len() as u32;
            for (i, j) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let c = n + u * i + v * j;
                let y = if c.y > 0.0 { roof } else { floor };
                at.push((Vec3::new(c.x * wide * 0.5, y, c.z * wide * 0.5) / TEXELS).to_array());
                let [r, g, b] = if ink { INK } else { tones(n.y, n.x) };
                paint.push(LinearRgba::from(Color::srgb_u8(r, g, b)).to_f32_array());
            }
            // The outline is a bigger block turned inside out, so only its far side is drawn.
            let turn = if ink { [0, 2, 1, 0, 3, 2] } else { [0, 1, 2, 0, 2, 3] };
            order.extend(turn.map(|k| first + k));
        }
    };
    let mut top = 9.0;
    for (wide, tall) in STEPS {
        block(wide, top - tall, top, false);
        block(wide + 2.0, top - tall - 1.0, top + 1.0, true);
        top -= tall;
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; at.len()]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, at);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, paint);
    mesh.insert_indices(Indices::U32(order));
    mesh
}

/// Sprite pixels to a world unit.
const TEXELS: f32 = 32.0;

/// A soft round white sprite (radial alpha falloff, 1 at centre → 0 at the rim) —
/// a cheap cloud/glow puff needing no art. Use on an unlit alpha-blended billboard.
pub fn soft_disc_texture(size: u32) -> Image {
    use bevy::asset::RenderAssetUsages;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let s = size.max(4);
    let c = s as f32 / 2.0;
    let mut data = vec![0u8; (s * s * 4) as usize];
    for y in 0..s {
        for x in 0..s {
            let dx = (x as f32 + 0.5 - c) / c;
            let dy = (y as f32 + 0.5 - c) / c;
            let r = (dx * dx + dy * dy).sqrt();
            let a = (1.0 - r).clamp(0.0, 1.0);
            let a = a * a; // soft feathered edge
            let i = ((y * s + x) * 4) as usize;
            data[i] = 255;
            data[i + 1] = 255;
            data[i + 2] = 255;
            data[i + 3] = (a * 255.0) as u8;
        }
    }
    Image::new(
        Extent3d { width: s, height: s, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

/// Cheap value-noise hash in [0,1).
fn hash2(x: u32, y: u32) -> f32 {
    let mut h = x.wrapping_mul(374761393).wrapping_add(y.wrapping_mul(668265263));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}

fn repeat_sampler(linear: bool) -> bevy::image::ImageSampler {
    use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
    let f = if linear {
        ImageFilterMode::Linear
    } else {
        ImageFilterMode::Nearest
    };
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: f,
        min_filter: f,
        ..default()
    })
}

fn make_tex(s: u32, data: Vec<u8>, linear: bool) -> Image {
    use bevy::asset::RenderAssetUsages;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let mut img = Image::new(
        Extent3d { width: s, height: s, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    img.sampler = repeat_sampler(linear);
    img
}

/// A **grayscale** tiling grass detail (luminance variation + blade streaks) — the
/// ground material's `base_color` (per biome) tints it. Repeat-sampled for tiling.
pub fn grass_texture(size: u32) -> Image {
    let s = size.max(8);
    let mut data = vec![0u8; (s * s * 4) as usize];
    for y in 0..s {
        for x in 0..s {
            // A couple of noise octaves + faint vertical blades.
            let n = hash2(x, y) * 0.45
                + hash2(x / 2, y / 3) * 0.35
                + hash2(x / 5, y / 6) * 0.20;
            let blade = ((x as f32 * 0.9).sin() * 0.5 + 0.5) * 0.12;
            let l = (0.62 + n * 0.42 + blade - 0.06).clamp(0.35, 1.0);
            // Slightly green-biased so shaded ground still reads leafy.
            let v = |m: f32| ((l * m) * 255.0) as u8;
            let i = ((y * s + x) * 4) as usize;
            data[i] = v(0.9);
            data[i + 1] = v(1.0);
            data[i + 2] = v(0.82);
            data[i + 3] = 255;
        }
    }
    make_tex(s, data, true)
}

// (Deprecated) The old procedural `water_ripple_texture` was replaced by bespoke
// pixel-art water tiles (`assets/ground/water_*.png`) worn by the per-kind water
// materials in `world_render` — see `WorldAssets::water_mats` + `animate_water`.

/// A flat **irregular blob** (triangle fan whose radius wobbles with angle) so pools
/// don't read as perfect circles. Lies in the XY plane — rotate it flat like a
/// `Circle`. Spin each instance around Y for variety.
/// The largest radius the lobed [`blob_mesh`] outline reaches, in local units.
///
/// **A water prop must never be DRAWN wider than it BLOCKS.** The blob was spawned with
/// `scale = r * 2.0` against a collision radius of `r`, so water rendered up to
/// `1.035 * 2 = 2.07x` the radius that stops you — leaving a walkable ring inside every
/// visible pool. That was survivable while the spacing grid held pools ~6.8 units apart
/// and small; the moment water was allowed to POOL and merge, the band became a large
/// walkable area inside an apparent lake, and with the basin's surface drawn above the
/// player's feet the result was a character walking around underground. Scale by
/// `r / BLOB_MAX_RADIUS` and the widest lobe lands exactly on the collision edge.
pub const BLOB_MAX_RADIUS: f32 = 1.035;

/// How far a water basin's surface sits below its rim.
///
/// **This is bounded by the ground, not by taste.** A pool is a bowl mesh drawn ON TOP of
/// the flat ground plane — nothing cuts a hole in the ground — so the deeper the bowl, the
/// more of its surface the surrounding ground occludes as the camera flattens out. Past
/// roughly half a unit the water starts disappearing behind its own bank at our survey
/// pitch, which reads as a pool that is there from one angle and gone from another.
///
/// A pool is therefore shallow by construction, which is exactly why the OPEN SEA is shaded
/// in `ground_biome.wesl` from an analytic depth (`sea_depth_at`, tens of world units)
/// rather than from geometry. Giving pools water of that quality means giving them an
/// analytic depth too; the bowl only sets their silhouette.
pub const WATER_BASIN_DEPTH: f32 = 0.45;

/// The same organic outline as [`blob_mesh`], but sunk into a **basin**: a rim at local
/// `z = 0` sloping down to a flat waterline at `-depth`.
///
/// **A water tile drawn as a flat disc looks like it is FLOATING**, because that is exactly
/// what it was — a plane, laid at ground level and then lifted clear of it to dodge
/// z-fighting. It reads worst in the Mire, where impassable water is the entire maze fill,
/// so the biome is hundreds of pools hovering over the mud. Giving the water its own bank
/// fixes it per-prop and needs nothing from the ground: the rim stays proud of the terrain
/// (still no z-fighting) while the surface sits below it, so the eye reads a dip.
///
/// Depth and inset are FRACTIONS of the outline, because the prop is scaled by its own
/// collision radius — so a big pool gets a deep basin and a puddle gets a shallow one,
/// without a second constant to keep in step.
/// [`blob_basin_mesh`], but with its bank **suppressed where a neighbour overlaps** —
/// `neighbours` are `(x, y, r)` discs in this basin's own local frame.
///
/// **This is how many small pools become one body of water.** A mire's entire maze fill is
/// water, so it renders as dozens of identical blobs stamped on the mud — lily pads, not a
/// swamp. Merging them by clustering would mean one mesh per cluster and a cluster has no
/// entity id, which the snapshot reconciler is built around. So instead each pool keeps its
/// own entity and its own mesh, and simply **drops the rim to the waterline wherever a
/// neighbour covers it**: adjacent pools then meet flat, with no bank between them, and the
/// bank only rises along the outer edge of the group. Same triangle count, no topology
/// change, no clustering pass.
///
/// ⚠️ **Visual only — the collision is deliberately left as the many small discs it already
/// is.** Merging them into one big collider would be the expensive mistake: `BlockField`
/// sizes its spatial-hash cell from the LARGEST radius in the world, so a single wide body
/// coarsens the grid for every prop in the game (measured: one r=150 disc, parked where it
/// blocked nothing, cost +63% on the creature tick). Many small edges are already the cheap
/// shape; only the picture needed fixing.
pub fn blob_basin_mesh_merged(
    sides: usize,
    depth: f32,
    inner: f32,
    neighbours: &[(f32, f32, f32)],
) -> Mesh {
    use bevy::mesh::{Indices, PrimitiveTopology};
    use bevy::asset::RenderAssetUsages;
    use std::f32::consts::TAU;
    let n = sides.max(8);
    let inner = inner.clamp(0.05, 0.95);
    let outline = |a: f32| {
        0.78 + 0.16 * (a * 2.0 + 0.7).sin() + 0.10 * (a * 3.0 + 2.1).sin() + 0.05 * (a * 5.0).sin()
    };
    let uv = |x: f32, y: f32| [x * 0.5 + 0.5, y * 0.5 + 0.5];
    let covered = |x: f32, y: f32| {
        neighbours
            .iter()
            .any(|&(nx, ny, nr)| (x - nx).hypot(y - ny) < nr)
    };
    let mut positions = vec![[0.0f32, 0.0, -depth]];
    let mut normals = vec![[0.0f32, 0.0, 1.0]];
    let mut uvs = vec![[0.5f32, 0.5]];
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        let r = outline(a) * inner;
        positions.push([a.cos() * r, a.sin() * r, -depth]);
        normals.push([0.0, 0.0, 1.0]);
        uvs.push(uv(a.cos() * r, a.sin() * r));
    }
    let d_r = 1.0 - inner;
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        let r = outline(a);
        let (x, y) = (a.cos() * r, a.sin() * r);
        // A rim vertex inside a neighbouring pool is not a shore — it is the middle of a
        // bigger body of water, so it sits at the waterline and no bank is drawn there.
        if covered(x, y) {
            positions.push([x, y, -depth]);
            normals.push([0.0, 0.0, 1.0]);
        } else {
            positions.push([x, y, 0.0]);
            let nrm = [-depth * a.cos(), -depth * a.sin(), d_r.max(1e-4)];
            let len = (nrm[0] * nrm[0] + nrm[1] * nrm[1] + nrm[2] * nrm[2]).sqrt().max(1e-6);
            normals.push([nrm[0] / len, nrm[1] / len, nrm[2] / len]);
        }
        uvs.push(uv(x, y));
    }
    let (wl, rim) = (1u32, 1 + n as u32);
    let mut indices = Vec::with_capacity(n * 9);
    for i in 0..n {
        let (i0, i1) = (i as u32, ((i + 1) % n) as u32);
        indices.extend_from_slice(&[0, wl + i0, wl + i1]);
        indices.extend_from_slice(&[wl + i0, rim + i0, rim + i1]);
        indices.extend_from_slice(&[wl + i0, rim + i1, wl + i1]);
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

pub fn blob_basin_mesh(sides: usize, depth: f32, inner: f32) -> Mesh {
    use bevy::mesh::{Indices, PrimitiveTopology};
    use bevy::asset::RenderAssetUsages;
    use std::f32::consts::TAU;
    let n = sides.max(8);
    let inner = inner.clamp(0.05, 0.95);
    // Same lobed outline as `blob_mesh`, so a pool and a basin of the same seed agree.
    let outline = |a: f32| {
        0.78 + 0.16 * (a * 2.0 + 0.7).sin() + 0.10 * (a * 3.0 + 2.1).sin() + 0.05 * (a * 5.0).sin()
    };
    let uv = |x: f32, y: f32| [x * 0.5 + 0.5, y * 0.5 + 0.5];
    // Vertex 0 is the basin floor's centre; then the waterline ring, then the rim ring.
    let mut positions = vec![[0.0f32, 0.0, -depth]];
    let mut normals = vec![[0.0f32, 0.0, 1.0]];
    let mut uvs = vec![[0.5f32, 0.5]];
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        let r = outline(a) * inner;
        positions.push([a.cos() * r, a.sin() * r, -depth]);
        normals.push([0.0, 0.0, 1.0]);
        uvs.push(uv(a.cos() * r, a.sin() * r));
    }
    let d_r = 1.0 - inner;
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        let r = outline(a);
        positions.push([a.cos() * r, a.sin() * r, 0.0]);
        // The bank's normal leans INWARD and up, so the slope catches light differently
        // from the flat surface — which is what actually sells the dip.
        let nrm = [-depth * a.cos(), -depth * a.sin(), d_r.max(1e-4)];
        let len = (nrm[0] * nrm[0] + nrm[1] * nrm[1] + nrm[2] * nrm[2]).sqrt().max(1e-6);
        normals.push([nrm[0] / len, nrm[1] / len, nrm[2] / len]);
        uvs.push(uv(a.cos() * r, a.sin() * r));
    }
    let (wl, rim) = (1u32, 1 + n as u32);
    let mut indices = Vec::with_capacity(n * 9);
    for i in 0..n {
        let (i0, i1) = (i as u32, ((i + 1) % n) as u32);
        // Flat floor.
        indices.extend_from_slice(&[0, wl + i0, wl + i1]);
        // Bank: waterline ring out to the rim.
        indices.extend_from_slice(&[wl + i0, rim + i0, rim + i1]);
        indices.extend_from_slice(&[wl + i0, rim + i1, wl + i1]);
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

pub fn blob_mesh(sides: usize) -> Mesh {
    use bevy::mesh::{Indices, PrimitiveTopology};
    use bevy::asset::RenderAssetUsages;
    use std::f32::consts::TAU;
    let n = sides.max(8);
    let mut positions = vec![[0.0f32, 0.0, 0.0]];
    let mut normals = vec![[0.0f32, 0.0, 1.0]];
    let mut uvs = vec![[0.5f32, 0.5]];
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        // A couple of low-frequency lobes → a natural, lumpy shoreline.
        let r = 0.78 + 0.16 * (a * 2.0 + 0.7).sin() + 0.10 * (a * 3.0 + 2.1).sin()
            + 0.05 * (a * 5.0).sin();
        positions.push([a.cos() * r, a.sin() * r, 0.0]);
        normals.push([0.0, 0.0, 1.0]);
        uvs.push([a.cos() * 0.5 * r + 0.5, a.sin() * 0.5 * r + 0.5]);
    }
    let mut indices = Vec::with_capacity(n * 3);
    for i in 0..n {
        indices.extend_from_slice(&[0, 1 + i as u32, 1 + ((i + 1) % n) as u32]);
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// A **puffy cloud** silhouette (union of several soft lobes) rather than one round
/// disc, so clouds + their shadows read organically. White with alpha in the shape.
pub fn cloud_texture(size: u32) -> Image {
    let s = size.max(16);
    let mut data = vec![0u8; (s * s * 4) as usize];
    // Overlapping soft circles (cx, cy, radius) forming a lumpy cloud.
    let lobes = [
        (0.50, 0.58, 0.30),
        (0.30, 0.62, 0.20),
        (0.70, 0.60, 0.21),
        (0.40, 0.48, 0.22),
        (0.62, 0.46, 0.20),
        (0.50, 0.40, 0.16),
    ];
    for y in 0..s {
        for x in 0..s {
            let u = x as f32 / s as f32;
            let v = y as f32 / s as f32;
            let mut a = 0.0f32;
            for (cx, cy, r) in lobes {
                let d = (((u - cx).powi(2) + (v - cy).powi(2)).sqrt() / r).min(1.0);
                a += 1.0 - d;
            }
            let a = (a * 0.85).clamp(0.0, 1.0);
            let a = a * a; // feathered edge
            let i = ((y * s + x) * 4) as usize;
            data[i] = 255;
            data[i + 1] = 255;
            data[i + 2] = 255;
            data[i + 3] = (a * 255.0) as u8;
        }
    }
    make_tex(s, data, true)
}

/// A soft round contact-shadow material (blended dark disc) to ground billboards,
/// which the sun's real shadows can't touch (they're unlit).
pub fn contact_shadow_material() -> StandardMaterial {
    StandardMaterial {
        base_color: Color::srgba(0.0, 0.0, 0.0, 0.35),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    }
}

// ---- regression guard: billboards must never collapse to a "paper" sliver -------
//
// The overworld roams far from the world origin as you dive. A billboard is a child
// of a root translated to its world position, so its *local* translation is ~origin.
// Facing math that used the local translation only looked right near origin; far out
// the yaw error grew until sprites turned edge-on (the "paper look" regression). These
// tests pin the fix: facing is computed in world space and stays dead-on everywhere,
// both for the pure [`billboard_yaw`] math and for the real [`billboard`] *system*
// driving a far-from-origin child through actual transform propagation.
#[cfg(test)]
mod billboard_tests {
#[test]
fn a_sprite_is_grounded_at_any_scale() {
    let look = Look::default();
    // The hero's own scale is the calibration point, and must come back untouched.
    assert!((grounded_sprite_y(look.sprite_scale) - look.sprite_y).abs() < 1e-6);
    // The property the constant encodes is `centre - half_quad + bottom_pad * quad == 0`,
    // which is LINEAR in scale — so centre/scale is the same number at every size. A runt
    // at 0.45 and a gatekeeper at 2.6 both stand on the floor.
    let unit = look.sprite_y / look.sprite_scale;
    // And the hand-tuned hero constant must agree with the fraction the whole world is
    // grounded by, or the player stands on the floor and the trees do not (or vice versa).
    assert!(
        (grounded_centre(SPRITE_QUAD_HEIGHT * look.sprite_scale) - look.sprite_y).abs() < 1e-3,
        "GROUNDED_CENTRE {GROUNDED_CENTRE} disagrees with the tuned sprite_y {}",
        look.sprite_y
    );
    for scale in [0.45, 1.0, 1.6, 2.0, 2.6] {
        assert!((grounded_sprite_y(scale) / scale - unit).abs() < 1e-6, "scale {scale}");
    }
    // And the bug this replaced is strictly ABOVE the ground at every scale past the
    // calibration point, which is why it read as flying rather than as sinking.
    assert!(grounded_sprite_y(2.0) < look.sprite_y * 2.0);
}

    use super::*;

    /// How squarely a billboard faces the camera: the dot of its rendered front (+Z)
    /// against the flat sprite→camera direction. 1.0 = dead-on; 0.0 = edge-on (the
    /// "paper" sliver). This is the exact quantity that regressed.
    fn facing_dot(front: Vec3, sprite: Vec3, cam: Vec3) -> f32 {
        let mut to_cam = cam - sprite;
        to_cam.y = 0.0;
        Vec3::new(front.x, 0.0, front.z).normalize_or_zero().dot(to_cam.normalize_or_zero())
    }

    #[test]
    fn faces_camera_dead_on_regardless_of_world_position() {
        // Sprites deep in the maze carry huge world coordinates. Every one must stay
        // dead-on (dot ~ 1.0), not just those near origin — that's the whole bug.
        let positions = [
            Vec3::ZERO,
            Vec3::new(600.0, 0.0, 800.0),
            Vec3::new(1500.0, 0.0, 0.0),
            Vec3::new(-1200.0, 0.0, 340.0),
            Vec3::new(0.0, 0.0, -2000.0),
        ];
        let cam_offsets = [
            Vec3::new(0.0, 12.0, 15.0),
            Vec3::new(15.0, 12.0, 0.0),
            Vec3::new(-9.0, 20.0, -9.0),
            Vec3::new(0.0, 30.0, -14.0),
        ];
        for &s in &positions {
            for &o in &cam_offsets {
                let cam = s + o;
                let front = billboard_yaw(s, cam) * Vec3::Z;
                let d = facing_dot(front, s, cam);
                assert!(d > 0.999, "sprite {s:?} + cam offset {o:?}: facing dot {d} (edge-on sliver!)");
            }
        }
    }

    #[test]
    fn overhead_camera_stays_finite() {
        // Camera directly above → no horizontal direction; must not NaN or produce a
        // non-unit quat (which would garble the sprite) — just hold still.
        let r = billboard_yaw(Vec3::new(500.0, 0.0, 500.0), Vec3::new(500.0, 40.0, 500.0));
        assert!(r.is_finite(), "overhead camera produced a non-finite rotation");
        assert!((r.length() - 1.0).abs() < 1e-4, "rotation is not unit-length");
    }

    /// End-to-end guard against the *wiring* mistake (reading local instead of world
    /// space): drive the real `billboard` system over a child billboard whose parent
    /// sits far from origin, through Bevy's own transform propagation, and assert the
    /// child ends up facing the camera. This fails if `billboard` ever regresses to
    /// reading a plain `&Transform` again.
    #[test]
    fn real_system_faces_a_far_from_origin_child() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(bevy::transform::TransformPlugin)
            .add_systems(Update, billboard);

        let hero = Vec3::new(900.0, 0.0, 1200.0);
        let cam_pos = hero + Vec3::new(0.0, 14.0, 16.0); // parked behind + above
        app.world_mut().spawn((
            Camera3d::default(),
            Transform::from_translation(cam_pos),
            GlobalTransform::default(),
        ));

        // Root translated to the hero's world position; billboard is a CHILD (the
        // exact structure that broke). The child's local translation is ~origin.
        let child = app
            .world_mut()
            .spawn((Transform::from_xyz(0.0, 1.0, 0.0), GlobalTransform::default(), Billboard))
            .id();
        let root = app
            .world_mut()
            .spawn((Transform::from_translation(hero), GlobalTransform::default(), Visibility::default()))
            .id();
        app.world_mut().entity_mut(root).add_child(child);

        // First tick populates GlobalTransforms; subsequent ticks let the system act
        // on the propagated world positions and propagate the resulting rotation.
        for _ in 0..3 {
            app.update();
        }

        let gt = *app.world().entity(child).get::<GlobalTransform>().unwrap();
        let front = gt.rotation() * Vec3::Z;
        let child_world = gt.translation();
        let d = facing_dot(front, child_world, cam_pos);
        assert!(
            d > 0.99,
            "far-from-origin child billboard faced {d} (edge-on) — billboard() is reading local space again"
        );
    }
}

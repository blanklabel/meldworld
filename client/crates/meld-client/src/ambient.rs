//! Client-side ambient ground life — purely decorative, no server entities, no
//! collision. A world-snapped scatter of grass/shrub/flower billboards grid-locked to
//! the ground around the player (so they read as fixed to the ground, not sliding
//! with the camera), gated to grassy biomes and thinned + size-varied by a per-cell
//! hash. (Drifting atmosphere motes/fireflies are handled separately by
//! `world_render::drift_motes`.)
//!
//! Grid trick: blade `idx` covers cell `base_cell + offset(idx)`; its world position /
//! variant are keyed on the *cell*, not the entity — so as the player moves, every
//! visible cell stays filled at its fixed spot and nothing visibly slides. A blade
//! only recomputes when the cell it covers changes (cheap most frames).

use bevy::prelude::*;

use crate::hd2d;
use crate::{Session, WorldEntity};

const SPACING: f32 = 3.0;
const GRID: i32 = 15;
const N_BLADES: usize = (GRID * GRID) as usize;

#[derive(Component)]
pub(crate) struct GrassBlade {
    idx: usize,
    last: Option<(i32, i32)>,
    /// This blade's own sway offset, from its cell hash, so neighbours never lean in
    /// lockstep. Stored rather than recomputed because the cell block below only runs when
    /// a blade CHANGES cell, and the lean has to move every frame.
    phase: f32,
}

impl GrassBlade {
    /// A blade with no cell assigned — enough for tests that only care that the pool
    /// can be hidden.
    #[cfg(test)]
    pub(crate) fn for_test() -> Self {
        Self { idx: 0, last: None, phase: 0.0 }
    }
}

/// Grass variant sprites, shared with the scatter update so it can re-point a blade's
/// material at its cell's chosen variant.
#[derive(Resource)]
/// The three shared grass materials — see `setup_ambient` for why they are shared.
pub(crate) struct AmbientGrass(Vec<Handle<StandardMaterial>>);

fn hash(mut x: u64) -> u32 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((x ^ (x >> 31)) & 0xFFFF_FFFF) as u32
}
fn cell_hash(cx: i32, cz: i32, salt: u32) -> u32 {
    hash(((cx as u32 as u64) << 32) ^ (cz as u32 as u64) ^ ((salt as u64) << 20))
}

/// Which biome this ground is, by the SAME decomposition the ground shader paints with.
///
/// A section's `biome` is only its representative theme now — a section spans many cells —
/// so asking the section would scatter grass by one answer onto a floor painted by another,
/// and the disagreement is visible as tufts standing on sand.
fn biome_at(x: f32, z: f32) -> &'static str {
    crate::world_render::biome_at_world(x, z)
}
fn grassy(biome: &str) -> bool {
    matches!(biome, "field" | "forest" | "mire")
}

pub(crate) fn setup_ambient(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    assets: Res<AssetServer>,
) {
    let quad = meshes.add(hd2d::cyl_billboard_mesh(2.2, 2.2, 10, 55.0));
    // ONE material per texture, shared by every blade wearing it, so the grass BATCHES: it
    // used to mint a material per blade — 225 materials over three textures, which is 225
    // draw calls for what is three. A blade changes variant by swapping its material handle
    // (`update_ambient_scatter`), never by writing into a material of its own.
    let grass: Vec<Handle<StandardMaterial>> =
        ["decor_grass_tuft", "decor_grass_shrub", "decor_grass_flower"]
            .iter()
            .map(|k| {
                mats.add(hd2d::sprite_material(Color::WHITE, assets.load(format!("props/{k}.png"))))
            })
            .collect();
    for i in 0..N_BLADES {
        commands.spawn((
            GrassBlade { idx: i, last: None, phase: 0.0 },
            Mesh3d(quad.clone()),
            MeshMaterial3d(grass[i % grass.len()].clone()),
            Transform::default(),
            Visibility::Hidden,
            hd2d::Billboard,
        ));
    }
    commands.insert_resource(AmbientGrass(grass));
}

fn player_pos(
    session: &Session,
    q: &Query<(&WorldEntity, &Transform), Without<GrassBlade>>,
) -> Option<Vec3> {
    q.iter().find(|(we, _)| we.0 == session.player_id).map(|(_, t)| t.translation)
}

pub(crate) fn update_ambient_scatter(
    session: Res<Session>,
    grass: Res<AmbientGrass>,
    time: Res<Time>,
    sky: Option<Res<crate::world_render::Sky>>,
    frame: Res<crate::WorldFrame>,
    state: Res<State<crate::Screen>>,
    dungeon: Res<crate::world_render::DungeonSceneRes>,
    players: Query<(&WorldEntity, &Transform), Without<GrassBlade>>,
    mut blades: Query<(
        &mut GrassBlade,
        &mut Transform,
        &mut Visibility,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
    mut epoch: Local<u64>,
) {
    // A landed Shift repaints cells under a standing player. A blade recomputes only when it
    // moves to a NEW cell, so without this the mire's tufts keep growing on the desert that
    // just replaced them until the player walks far enough to recycle the grid.
    let now_epoch = crate::world_render::region_epoch();
    let stale = *epoch != now_epoch;
    *epoch = now_epoch;
    // No player to centre on, or a delve, where nothing grows.
    let bare = dungeon.active && dungeon.delve;
    let Some(p) = player_pos(&session, &players).filter(|_| !bare) else {
        for (mut blade, _, mut v, _) in &mut blades {
            // Forgotten, so it is placed afresh on the way back out.
            blade.last = None;
            if !matches!(*v, Visibility::Hidden) {
                *v = Visibility::Hidden;
            }
        }
        return;
    };
    let t = time.elapsed_secs();
    let wind = sky.map(|s| s.wind).unwrap_or(0.0);
    let bx = (p.x / SPACING).round() as i32;
    let bz = (p.z / SPACING).round() as i32;
    for (mut blade, mut tf, mut vis, mut mat) in &mut blades {
        // ⚠️ THE LEAN RUNS EVERY FRAME, ABOVE THE CELL GUARD. Everything below only executes
        // when a blade moves to a NEW cell — which is almost never — so a sway computed down
        // there freezes each blade at whatever angle it happened to be assigned. Grass that
        // is bent and motionless is worse than grass standing straight.
        if blade.last.is_some() {
            // Grass moves MORE than the canopy, not less: it is lighter, and it is what the
            // eye reads wind from first. ~8 degrees in a breeze, ~30 in a storm.
            let lean = (t * (1.4 + wind * 1.6) + blade.phase).sin() * (0.06 + wind * 0.50);
            // ⚠️ COMPOSE ONTO THE BILLBOARD'S YAW, NEVER REPLACE IT. A blade carries both
            // `GrassBlade` and `hd2d::Billboard`, so `billboard` and this system both write
            // one `Transform::rotation`. Assigning here dropped the camera-facing yaw
            // outright, and with no ordering between the two the winner changed frame to
            // frame — grass snapping between flat-on and edge-on across the whole ground.
            // Ordered `.after(hd2d::billboard)` at the registration, so the yaw is already
            // there; post-multiplying puts the lean in the blade's OWN frame, which is a
            // bend left and right across the screen rather than a pivot out of view.
            tf.rotation *= Quat::from_rotation_z(lean);
        }
        let dx = (blade.idx as i32 % GRID) - GRID / 2;
        let dz = (blade.idx as i32 / GRID) - GRID / 2;
        let cell = (bx + dx, bz + dz);
        if stale {
            blade.last = None;
        }
        if blade.last == Some(cell) {
            continue; // still covering the same cell — nothing to recompute
        }
        blade.last = Some(cell);
        let h = cell_hash(cell.0, cell.1, 1);
        let wx = cell.0 as f32 * SPACING + ((h & 0xFF) as f32 / 255.0 - 0.5) * SPACING * 0.9;
        let wz = cell.1 as f32 * SPACING + (((h >> 8) & 0xFF) as f32 / 255.0 - 0.5) * SPACING * 0.9;
        // Grass does not grow on the sea — same predicate the ground detail uses, so the
        // two kinds of scatter cannot disagree about where the shoreline is.
        if crate::world_render::nothing_grows_here(&frame, state.get(), wx, wz)
            || (h % 100) < 55
            || !grassy(biome_at(wx, wz))
        {
            *vis = Visibility::Hidden;
            continue;
        }
        let variant = ((h >> 16) % grass.0.len() as u32) as usize;
        let scale = 0.85 + ((h >> 18) & 0x7F) as f32 / 127.0 * 0.8; // 0.85..1.65
        tf.translation = Vec3::new(wx, 0.02 + crate::world_render::terrain_height(wx, wz), wz);
        tf.scale = Vec3::splat(scale * 1.2 / 2.2);
        // Grass leans on the wind, like everything else that grows — the trees have tossed on
        // `sky.wind` since `animate_sway` shipped while the grass beneath them stood perfectly
        // still, and the eye takes wind from the SMALL stuff first: a gale you can only see in
        // the canopy is a gale nobody believes. The lean itself is applied above, every frame;
        // this only records the blade's offset so neighbours never sway in lockstep.
        blade.phase = (h >> 24) as f32 * 0.0246;
        if mat.0 != grass.0[variant] {
            mat.0 = grass.0[variant].clone();
        }
        *vis = Visibility::Visible;
    }
}

// A COMBATANT'S HEALTH, AS A RING AT ITS FEET.
//
// A metal channel holding liquid, drawn in texels (`ring_texel.wesl`): ink on both silhouettes,
// a rim inside each, five rows of liquid between them. Green is what is left and red is what a
// blow just took; past both the channel is empty. The outer rim is the colour of the side the
// body is on, and a Barrier plates the inner one.
//
// One mesh, vessel and contents together: a second torus for the vessel reads as two rings
// stacked on one body. The level is measured from the arc nearest the camera (`view.x`), never
// from the mesh's own seam.

import bevy_pbr::{
    render::forward_io::VertexOutput,
    render::mesh_functions::get_world_from_local,
    render::mesh_view_bindings::view,
};
import super::ring_texel::{texel_of, ramp, hash, INK, TAU};

struct RingParams {
    // x = filled fraction 0..1, y = the fraction the red bed reaches, z = seconds,
    // w = 1 while this body owns the turn, and 2 more while it is below zero: then the fill is
    // how far it has fallen toward the end that kills it.
    params: vec4<f32>,
    // SIDE tint on the liquid's rim. a = how hot it burns for a boss's grudge, 0..1.
    tint: vec4<f32>,
    // x = a heal just landed (1 → 0), y = a hit just landed (1 → 0), z = the Barrier held as a
    // fraction of max HP, w = the level's FLOW (positive draining, negative filling).
    pulse: vec4<f32>,
    // x = the bearing of the camera-facing arc, in turns round `u`. y/z/w = the pool's colour
    // (`battle_rings::pool_rgb`): LIFE, or yellow once Injured, orange in Extremis.
    view: vec4<f32>,
    // The surface: 48 heights round the ring, four to a vec4, simulated in Rust as a damped
    // wave equation (`battle_rings::RingWave`).
    //
    // ⚠️ std140 gives a bare `f32` array a 16-byte stride, so the packing is four-to-a-`vec4`
    // on both sides — and ⚠️ the FIELD ORDER of this struct is the ABI: `AsBindGroup` packs one
    // `#[uniform(100)]` block in declaration order, so a member added in a different place on
    // one side makes the shader read another's bytes, silently and with no error.
    wave: array<vec4<f32>, 12>,
    // x = the player's style, by its place in `meld_proto::styles::STYLES`.
    style: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> ring: RingParams;

// `battle_rings::POOL_LIFE` and `RING_MAJOR`, mirrored; tests hold them together.
const LIFE: vec3<f32> = vec3<f32>(0.16, 0.86, 0.36);
const MAJOR: f32 = 0.78;
const LOSS: vec3<f32> = vec3<f32>(0.90, 0.10, 0.12);
const WARD: vec3<f32> = vec3<f32>(0.30, 0.62, 1.00);
const HOLLOW: vec3<f32> = vec3<f32>(0.10, 0.11, 0.17);
// The Drowned Temple: green bronze, and dark water where the pool has gone.
const BRONZE: vec3<f32> = vec3<f32>(0.130, 0.640, 0.460);
const DEEP: vec3<f32> = vec3<f32>(0.030, 0.120, 0.190);
// `TEXELS_PER_UNIT` round the ring and across it.
const COLS: f32 = 156.0;
const ROWS: f32 = 9.0;

fn wave_at(i: i32) -> f32 {
    let q = ring.wave[i / 4];
    let k = i % 4;
    if (k == 0) { return q.x; }
    if (k == 1) { return q.y; }
    if (k == 2) { return q.z; }
    return q.w;
}

// Alpha `boss_scene.wesl` reads as "leave this pixel alone": health keeps its colour under any look.
const KEEP: f32 = 2.0;

// Fish scales laid over the pool in the tones it already has, so what it says is unchanged, and
// a glint that swims round them.
fn scales(col: f32, row: f32, t: f32) -> f32 {
    let line = floor((row - 1.0) / 2.0);
    let along = col + line * 3.0;
    let k = along - floor(along / 6.0) * 6.0;
    let low = (row - 1.0) - line * 2.0 > 0.5;
    if ((!low && k < 0.5) || (low && (abs(k - 1.0) < 0.5 || k > 4.5))) {
        return -1.15;
    }
    let swim = fract(floor(along / 6.0) * 0.077 - floor(t * 8.0) / 8.0 * 0.16 + line * 0.05);
    return select(0.0, 1.1, swim < 0.06);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let fill = clamp(ring.params.x, 0.0, 1.0);
    let ghost = clamp(max(ring.params.y, ring.params.x), 0.0, 1.0);
    let t = ring.params.z;
    // Not `active`: that is a reserved word, and fails only when the pipeline is built.
    let dying = ring.params.w > 1.5;
    let is_turn = fract(ring.params.w * 0.5) > 0.25;
    let heal = clamp(ring.pulse.x, 0.0, 1.0);
    let hit = clamp(ring.pulse.y, 0.0, 1.0);
    let ward = clamp(ring.pulse.z, 0.0, 1.0);

    let centre = get_world_from_local(in.instance_index)[3].xyz;
    let x = texel_of(in.uv, centre, view.world_position, MAJOR, COLS, ROWS);

    // How far round from the camera-facing arc, as a fraction of the half-ring. Both ends of the
    // pool are the same number, so the half being looked at stays full longest.
    let rel = fract(x.u - ring.view.x + 1.0);
    let d = abs(rel - select(0.0, 1.0, rel > 0.5)) * 2.0;
    let one = 2.0 / COLS;

    // A boss's grudge: flames climbing in from both walls, higher with each unanswered trial.
    let heat = ring.tint.a;
    let wall = min(x.row, ROWS - 1.0 - x.row);
    let lick = hash(vec2<f32>(floor(x.col / 2.0), floor(t * 9.0)))
        + 0.6 * sin(x.u * TAU * 9.0 + t * 4.0);
    let climb = heat * 4.2 + lick * 1.1 - 0.6;
    if (heat > 0.01 && wall < climb) {
        let k = climb - wall;
        if (k < 0.8) { return vec4<f32>(0.75, 0.05, 0.01, KEEP); }
        if (k < 1.9) { return vec4<f32>(1.60, 0.32, 0.03, KEEP); }
        return vec4<f32>(2.40, 1.15, 0.18, KEEP);
    }

    let drowned = ring.style.x > 0.5;
    if (wall < 0.5) {
        return vec4<f32>(INK, KEEP);
    }

    if (wall < 1.5) {
        let outer = x.row < ROWS * 0.5;
        // Every so often a rivet, so the rim is a made thing.
        var rivet = select(0.0, 1.0, x.col - floor(x.col / 13.0) * 13.0 < 1.5);
        if (drowned) {
            // Scalloped instead: a shell's lip, bright on each curve and dark between two.
            let lip = x.col - floor(x.col / 6.0) * 6.0;
            rivet = select(select(0.0, 1.0, lip > 1.5 && lip < 4.5), -2.0, lip < 0.5);
        }
        let tone = floor(1.0 + x.lit * 2.2 + rivet);
        var rim = ramp(ring.tint.rgb * 0.72, tone);
        if (!outer) {
            rim = ramp(select(vec3<f32>(0.42, 0.40, 0.46), BRONZE, drowned), tone - select(1.0, 0.0, drowned));
            if (d < ward) {
                rim = ramp(WARD, tone + 1.0) * 1.25;
            }
        }
        // Whose turn it is: a light running round both rims.
        if (is_turn && fract(x.u - t * 0.18) < 0.075) {
            rim = vec3<f32>(1.5, 1.35, 0.85);
        }
        return vec4<f32>(rim, KEEP);
    }

    // The simulated surface moves tones about. It never moves the level: that is the number.
    let w = x.u * 48.0;
    let w0 = i32(floor(w)) % 48;
    let h = mix(wave_at(w0), wave_at((w0 + 1) % 48), fract(w));
    let crest = clamp(h * 9.0, -1.0, 1.0);
    var tone = 0.90 + x.lit * 3.7 + crest * 1.3;
    if (drowned) {
        tone = max(tone, 1.6) + scales(x.col, x.row, t);
    } else {
        tone = tone + (x.grain - 0.5) * 0.35;
    }

    let life = select(LIFE, ring.view.yzw, dot(ring.view.yzw, vec3<f32>(1.0)) > 0.0);
    if (d > ghost) {
        // The number covers a nearly empty pool, so a creature's condition stains the channel too.
        let stain = select(0.0, 0.30, life.r > life.g * 0.6 && !dying);
        let hollow = select(HOLLOW, DEEP, drowned);
        return vec4<f32>(ramp(hollow + life * stain, min(tone - 0.6, 3.0)), KEEP);
    }

    if (dying) {
        // It fills with death: black, burning red at its leading end, until all of it is red.
        let near = clamp(d / max(fill, 0.02), 0.0, 1.0);
        let burn = pow(mix(near, 1.0, fill * fill * fill * fill), 3.0);
        let k = floor(burn * 4.0 + x.grain * 0.9);
        var ember = vec3<f32>(0.012, 0.0, 0.006);
        if (k > 0.5) { ember = vec3<f32>(0.16, 0.0, 0.015); }
        if (k > 1.5) { ember = vec3<f32>(0.52, 0.01, 0.02); }
        if (k > 2.5) { ember = vec3<f32>(1.10, 0.03, 0.02); }
        if (k > 3.5) { ember = vec3<f32>(1.90, 0.20, 0.06); }
        return vec4<f32>(ember, KEEP);
    }

    if (d > fill) {
        return vec4<f32>(ramp(LOSS, tone + hit * 1.4), KEEP);
    }
    // The end of the pool, one texel wide, so where the level stands is never a guess.
    if (d > fill - one && fill < 0.999) {
        return vec4<f32>(ramp(life, 4.0) * (1.0 + 0.6 * heal), KEEP);
    }
    return vec4<f32>(ramp(life, tone + heal * 1.2), KEEP);
}

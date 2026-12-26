// WHAT THIS BODY HAS BANKED: a Hunter's Adrenaline, a Psyker's Focus.
//
// A thinner hoop inside the health ring, in the same texels (`ring_texel.wesl`). Health is a
// liquid with a level; this is fire or crystal, so two hoops on one body never read as the same
// bar twice. A smooth quantity burns, hotter toward its end and hotter the more there is; one
// counted in whole units is that many cut stones, dark until held.
//
// Only the front half is drawn, and the whole range is laid along it: the body stands on the
// rest, and a level that ends back there cannot be read.

import bevy_pbr::{
    render::forward_io::VertexOutput,
    render::mesh_functions::get_world_from_local,
    render::mesh_view_bindings::view,
};
import super::ring_texel::{texel_of, ramp, hash, INK, TAU};

struct ResourceParams {
    // x = filled fraction 0..1, y = how many WHOLE UNITS the resource is counted in
    // (0 = a smooth quantity), z = seconds, w = the bearing of the camera-facing arc in turns.
    params: vec4<f32>,
    // rgb = this resource's own colour, a = the hoop's opacity.
    tint: vec4<f32>,
    // x = something was just banked (1 → 0), y = something was just spent (1 → 0),
    // z = the player's style, by its place in `meld_proto::styles::STYLES`. w spare.
    //
    // ⚠️ **THE ORDER OF THESE FIELDS IS THE ABI.** `AsBindGroup` packs one `#[uniform(100)]`
    // struct in DECLARATION order, so a member added here in a different place than in the
    // Rust makes the shader read one field's bytes as another's — silently, with no error.
    pulse: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> res: ResourceParams;

// `battle_rings::RES_MAJOR`, mirrored; a test holds them together.
const MAJOR: f32 = 0.49;
const COLS: f32 = 98.0;
const ROWS: f32 = 5.0;
// How much of the half-ring is drawn. The widest robe in the party ends inside it.
const SWEEP: f32 = 0.5;

// Alpha `boss_scene.wesl` reads as "leave this pixel alone": health keeps its colour under any look.
const KEEP: f32 = 2.0;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let fill = clamp(res.params.x, 0.0, 1.0);
    let units = res.params.y;
    let t = res.params.z;
    let gain = clamp(res.pulse.x, 0.0, 1.0);
    let spend = clamp(res.pulse.y, 0.0, 1.0);

    let centre = get_world_from_local(in.instance_index)[3].xyz;
    let x = texel_of(in.uv, centre, view.world_position, MAJOR, COLS, ROWS);
    let rel = fract(x.u - res.params.w + 1.0);
    let d = abs(rel - select(0.0, 1.0, rel > 0.5)) * 2.0;
    if (d > SWEEP) {
        discard;
    }
    // Along the visible arc, 0 at the near point and 1 at either end.
    let span = d / SWEEP;
    let one = 2.0 / (COLS * SWEEP);
    let wall = min(x.row, ROWS - 1.0 - x.row);
    if (wall < 0.5 || span > 1.0 - one) {
        return vec4<f32>(INK, KEEP);
    }

    let drowned = res.pulse.z > 0.5;
    let hue = res.tint.rgb;
    let full = fill > 0.999;
    let held = span < fill;
    let tone = 0.6 + x.lit * 2.4 + (x.grain - 0.5) * 0.4;

    if (units > 0.5) {
        let across = fract(span * units);
        let from_end = min(across, 1.0 - across) / units;
        // Not at the near point, where the two halves of the first stone meet.
        if (from_end < one * 0.75 && span > one * 1.5) {
            return vec4<f32>(INK, KEEP);
        }
        if (!held) {
            return vec4<f32>(ramp(hue * 0.16 + vec3<f32>(0.03), tone - 0.4 + spend), KEEP);
        }
        if (drowned) {
            // Pearls: rounded off at both ends, lit on the shoulder toward the light.
            // The first one crosses the near point, so only its far end is an end.
            let end = select(from_end, 1.0 / units - span, span < 0.5 / units) / one;
            if (end < 1.75 && (x.row < 1.5 || x.row > 2.5)) {
                return vec4<f32>(INK, KEEP);
            }
            let shoulder = select(0.0, 1.6, end > 1.75 && end < 3.6 && x.row < 2.5);
            let roll = select(0.0, 1.2, fract(x.u * 2.0 - t * 0.16) < 0.06);
            let pearl = mix(hue, vec3<f32>(0.80, 0.86, 1.00), 0.35);
            return vec4<f32>(ramp(pearl, tone + 0.4 + shoulder + roll + gain) * 1.15, KEEP);
        }
        // A cut stone: bright face, darker toward its ends, a glint that crosses it.
        let bevel = select(0.0, -1.0, from_end < one * 2.0 && span > one * 2.5);
        let glint = select(0.0, 1.6, fract(x.u * 3.0 - t * 0.22 + x.row * 0.03) < 0.05);
        let shine = select(0.0, 0.7, full);
        return vec4<f32>(ramp(hue, tone + 1.0 + bevel + glint + shine + gain) * 1.15, KEEP);
    }

    if (!held) {
        // What a spend just burned through glows for a moment before it goes cold.
        let ash = ramp(vec3<f32>(0.11, 0.09, 0.12), tone - 0.4);
        return vec4<f32>(mix(ash, vec3<f32>(0.8, 0.12, 0.02), floor(spend * 4.0) / 4.0 * 0.7), KEEP);
    }
    if (drowned) {
        // The same fire as a running sea: crests that roll toward the end of the pool, quicker
        // and brighter the more there is.
        let run = floor(t * (6.0 + 10.0 * fill));
        let away = select(x.col, COLS - x.col, rel > 0.5) - run;
        let k = away - floor(away / 9.0) * 9.0;
        let curl = x.row - 1.0;
        let foam = k + curl * 1.4;
        var c = vec3<f32>(0.40, 0.030, 0.020);
        if (foam > 3.0) { c = vec3<f32>(0.90, 0.110, 0.020); }
        if (foam > 5.6) { c = vec3<f32>(hue.r * 1.35, hue.g * 1.1, hue.b); }
        if (foam > 7.6 && foam < 9.4) { c = vec3<f32>(2.0, 1.35, 0.55); }
        return vec4<f32>(c * (0.75 + 0.45 * fill + gain * 0.4), KEEP);
    }
    // FURY. Tongues that hold still for a few frames at a time, as drawn fire does.
    let beat = floor(t * (5.0 + 7.0 * fill));
    let tongue = hash(vec2<f32>(floor(x.col / 2.0) + x.row * 7.0, beat));
    let heat = 0.3 + 1.6 * fill + span * 0.9 + tongue * 1.3 + x.lit * 0.6 + gain
        + select(0.0, 0.9, x.row > 1.5 && x.row < 2.5);
    if (heat < 1.9) { return vec4<f32>(0.34, 0.015, 0.02, KEEP); }
    if (heat < 2.8) { return vec4<f32>(0.85, 0.07, 0.015, KEEP); }
    if (heat < 3.9) { return vec4<f32>(hue.r * 1.35, hue.g * 1.1, hue.b, KEEP); }
    return vec4<f32>(2.0, 1.35, 0.35, KEEP);
}

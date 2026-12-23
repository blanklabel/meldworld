// The soft edges of the picture (DG-61, `soft_focus.rs`). Runs before the boss and ability
// looks. Rings write KEPT into alpha and are handed back untouched.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

const KEPT: f32 = 1.05;
const TAPS: i32 = 12;
const GOLDEN: f32 = 2.39996;

struct Focus {
    // width over height, blur radius (share of height), how many bodies, 0
    frame: vec4<f32>,
    // sharp from, soft over, sharp to, soft over
    band: vec4<f32>,
    // uv, half height (share of height), 0
    bodies: array<vec4<f32>, 24>,
};

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var edge: sampler;
@group(0) @binding(2) var<uniform> focus: Focus;

// 1 on a body, 0 clear of it.
fn spared(uv: vec2<f32>) -> f32 {
    var most = 0.0;
    for (var i = 0; i < i32(focus.frame.z); i++) {
        let b = focus.bodies[i];
        let d = (uv - b.xy) * vec2<f32>(focus.frame.x * 1.25, 1.0) / max(b.z, 0.001);
        most = max(most, 1.0 - smoothstep(0.85, 1.15, length(d)));
    }
    return most;
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let here = textureSampleLevel(picture, edge, in.uv, 0.0);
    let far = clamp((focus.band.x - in.uv.y) / focus.band.y, 0.0, 1.0);
    let near = clamp((in.uv.y - focus.band.z) / focus.band.w, 0.0, 1.0);
    let soft = max(far, near);
    if (soft <= 0.0 || here.a > KEPT) {
        return here;
    }
    let amount = smoothstep(0.0, 1.0, soft) * (1.0 - spared(in.uv));
    if (amount <= 0.02) {
        return here;
    }
    var sum = here.rgb;
    var weight = 1.0;
    for (var i = 0; i < TAPS; i++) {
        let r = sqrt((f32(i) + 0.5) / f32(TAPS)) * focus.frame.y * amount;
        let a = f32(i) * GOLDEN;
        let tap = textureSampleLevel(picture, edge, in.uv + vec2<f32>(cos(a) / focus.frame.x, sin(a)) * r, 0.0);
        // A ring's light would otherwise smear out over the floor beside it.
        let w = select(1.0, 0.0, tap.a > KEPT);
        sum += tap.rgb * w;
        weight += w;
    }
    return vec4<f32>(sum / weight, here.a);
}

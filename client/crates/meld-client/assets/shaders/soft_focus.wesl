// The soft edges of the picture (DG-61, `soft_focus.rs`) and the mood of the place (DG-187,
// `mood.rs`). Runs before the boss and ability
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
    // what the darks are multiplied by, how much color is kept
    dark: vec4<f32>,
    // what the brights are multiplied by, how much of the mood is drawn
    light: vec4<f32>,
    // the one body left in color: uv, half height (share of height), how gray the rest goes
    one: vec4<f32>,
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

// The light it reaches is `BRIGHT`; past it a color is all `light`. Black stays black.
const BRIGHT: f32 = 0.30;
// Light under this goes a little darker and light over it a little brighter.
const MIDDLE: f32 = 0.10;
const PUNCH: f32 = 0.16;

fn felt(c: vec3<f32>) -> vec3<f32> {
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    let tint = mix(focus.dark.rgb, focus.light.rgb, smoothstep(0.0, BRIGHT, l));
    let mooded = max(mix(vec3<f32>(l), c, focus.dark.w), vec3<f32>(0.0)) * tint
        * pow(clamp(l / MIDDLE, 0.05, 4.0), PUNCH);
    return mix(c, mooded, focus.light.w);
}

// The rest of the picture while a boss falls (`finisher.rs`).
const DIM: f32 = 0.5;

fn alone(c: vec3<f32>, uv: vec2<f32>) -> vec3<f32> {
    let off = (uv - focus.one.xy) * vec2<f32>(focus.frame.x * 1.1, 1.0) / max(focus.one.z, 0.001);
    // The ground in front of it goes gray sooner than the air over it.
    let d = length(off) + max(off.y - 0.75, 0.0) * 1.6;
    let gray = vec3<f32>(dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)) * DIM);
    return mix(c, gray, smoothstep(0.85, 1.3, d) * focus.one.w);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let here = textureSampleLevel(picture, edge, in.uv, 0.0);
    if (here.a > KEPT) {
        return vec4<f32>(alone(here.rgb, in.uv), here.a);
    }
    let far = clamp((focus.band.x - in.uv.y) / focus.band.y, 0.0, 1.0);
    let near = clamp((in.uv.y - focus.band.z) / focus.band.w, 0.0, 1.0);
    let soft = max(far, near);
    if (soft <= 0.0 || focus.frame.y <= 0.0) {
        return vec4<f32>(alone(felt(here.rgb), in.uv), here.a);
    }
    let amount = smoothstep(0.0, 1.0, soft) * (1.0 - spared(in.uv));
    if (amount <= 0.02) {
        return vec4<f32>(alone(felt(here.rgb), in.uv), here.a);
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
    return vec4<f32>(alone(felt(sum / weight), in.uv), here.a);
}

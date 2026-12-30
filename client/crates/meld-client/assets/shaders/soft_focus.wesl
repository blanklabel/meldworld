// The soft edges of the picture (DG-61, `soft_focus.rs`) and the mood of the place (DG-187,
// `mood.rs`), and what a wet or polished floor mirrors (DG-184). Runs before the boss and ability
// looks. Rings write KEPT into alpha and are handed back untouched.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

const KEPT: f32 = 1.05;
// The floor's, from `delve_floor.wesl`.
const DRY: f32 = 1.004;
const MIRROR: f32 = 0.04;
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
    // how many stand on it, how many lamps, how strong it all is, seconds
    glass: vec4<f32>,
    // uv, half height (share of height), 0
    bodies: array<vec4<f32>, 24>,
    // uv of where a body meets the floor, how far up its head is, how far down in the floor
    stands: array<vec4<f32>, 20>,
    // uv of a lamp in the floor, its size (share of height), 0
    lamps: array<vec4<f32>, 8>,
    hues: array<vec4<f32>, 8>,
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

fn alone(c: vec3<f32>, uv: vec2<f32>, floor: f32) -> vec3<f32> {
    let off = (uv - focus.one.xy) * vec2<f32>(focus.frame.x * 1.1, 1.0) / max(focus.one.z, 0.001);
    // The ground in front of it goes gray sooner than the air over it.
    let d = length(off) + max(off.y - 0.75, 0.0) * 1.6;
    let gray = vec3<f32>(dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)) * DIM);
    return mix(c, gray, max(smoothstep(0.85, 1.3, d), floor) * focus.one.w);
}

// What the floor mirrors at `uv`, of which `gloss` can be seen. Bodies stand upright, so one is
// itself turned over about the line where it meets the floor.
fn mirrored(c: vec3<f32>, uv: vec2<f32>, gloss: f32) -> vec3<f32> {
    let t = focus.glass.w;
    // In steps of the art's own size, so the edges break up as pixels.
    let q = floor(uv * vec2<f32>(focus.frame.x, 1.0) * 360.0) / 360.0;
    let sway = vec2<f32>(sin(q.y * 190.0 + t * 2.3 + q.x * 31.0), sin(q.y * 77.0 - t * 1.4 + q.x * 53.0));
    let at = uv + vec2<f32>((sway.x + 0.6 * sway.y) * 0.0017, sway.y * 0.0020);
    var out = c;
    for (var i = 0; i < i32(focus.glass.x); i++) {
        let s = focus.stands[i];
        let down = (at.y - s.y) / s.w;
        if (down <= 0.0 || down >= 1.0 || abs(at.x - s.x) * focus.frame.x > s.z * 0.62) {
            continue;
        }
        let tap = textureSampleLevel(picture, edge, vec2<f32>(at.x, s.y - down * s.z), 0.0);
        // Floor and rings behind a body are not the body.
        if (tap.a > DRY - 0.002) {
            continue;
        }
        out = mix(c, tap.rgb * 0.9, gloss * focus.glass.z * (1.0 - 0.8 * down));
        break;
    }
    for (var i = 0; i < i32(focus.glass.y); i++) {
        let d = (at - focus.lamps[i].xy) * vec2<f32>(focus.frame.x * 2.4, 1.0) / focus.lamps[i].z;
        out += focus.hues[i].rgb * exp(-dot(d, d)) * gloss * focus.glass.z;
    }
    return out;
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    var here = textureSampleLevel(picture, edge, in.uv, 0.0);
    let gloss = (here.a - DRY) / MIRROR;
    let floor_here = f32(here.a > DRY - 0.002 && here.a < KEPT);
    if (gloss > 0.03 && here.a < KEPT && focus.glass.z > 0.0) {
        here = vec4<f32>(mirrored(here.rgb, in.uv, min(gloss, 1.0)), here.a);
    }
    if (here.a > KEPT) {
        return vec4<f32>(alone(here.rgb, in.uv, floor_here), here.a);
    }
    let far = clamp((focus.band.x - in.uv.y) / focus.band.y, 0.0, 1.0);
    let near = clamp((in.uv.y - focus.band.z) / focus.band.w, 0.0, 1.0);
    let soft = max(far, near);
    if (soft <= 0.0 || focus.frame.y <= 0.0) {
        return vec4<f32>(alone(felt(here.rgb), in.uv, floor_here), here.a);
    }
    let amount = smoothstep(0.0, 1.0, soft) * (1.0 - spared(in.uv));
    if (amount <= 0.02) {
        return vec4<f32>(alone(felt(here.rgb), in.uv, floor_here), here.a);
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
    return vec4<f32>(alone(felt(sum / weight), in.uv, floor_here), here.a);
}

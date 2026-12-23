// A tear in the air, or the pool of light it throws on the ground.
//
// ⚠️ EVERY PIXEL IS SOLID OR DISCARDED. The camera runs OIT, and a blended door is painted
// over by the black fog plane behind it.

import bevy_pbr::render::forward_io::VertexOutput;

struct Rift {
    // x = seconds, y = width over height, z = 1 for the pool, w = art pixels up the quad.
    a: vec4<f32>,
    rim: vec4<f32>,
    deep: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> rift: Rift;

fn hash21(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(123.34, 456.21));
    q += dot(q, q + 45.32);
    return fract(q.x * q.y);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn cloud(p: vec2<f32>) -> f32 {
    return noise(p) * 0.6 + noise(p * 2.1 + 7.3) * 0.4;
}

fn bayer2(p: vec2<f32>) -> f32 {
    let a = floor(p);
    return fract(a.x * 0.5 + a.y * a.y * 0.75);
}

fn bayer4(p: vec2<f32>) -> f32 {
    return bayer2(p * 0.5) * 0.25 + bayer2(p);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let t = rift.a.x;
    let aspect = rift.a.y;
    let texel = floor(vec2<f32>(in.uv.x * aspect, in.uv.y) * rift.a.w);
    let p = (texel + 0.5) / rift.a.w - vec2<f32>(aspect, 1.0) * 0.5;
    let dots = bayer4(texel);
    let rim = rift.rim.rgb;
    let deep = rift.deep.rgb;

    if (rift.a.z > 0.5) {
        let r = length(p) * 2.0;
        let ang = atan2(p.y, p.x);
        let dash = sin(ang * 6.0 - t * 0.9);
        if (abs(r - 0.86) < 0.045 && dash > -0.55) {
            return vec4<f32>(rim * 2.4, 1.0);
        }
        if (abs(r - 0.66) < 0.022 && sin(ang * 9.0 + t * 1.4) > 0.1) {
            return vec4<f32>(rim * 1.5, 1.0);
        }
        let arms = 0.5 + 0.5 * sin(ang * 3.0 + 5.0 * r + t * 1.6);
        let glow = (1.0 - r) * (0.35 + 0.75 * arms);
        if (glow <= dots + 0.02) {
            discard;
        }
        return vec4<f32>(mix(deep, rim, 0.45 * arms) * 1.3, 1.0);
    }

    let q = p / vec2<f32>(0.27, 0.40);
    let r = length(q);
    let dir = q / max(r, 0.001);
    let lick = cloud(dir * 2.3 + vec2<f32>(t * 0.35, t * 0.9));
    let e = r - 1.0 + (lick - 0.5) * 0.34;

    if (e > 0.06) {
        // Wisps thrown off the edge, thinning out into dots.
        let wisp = (1.0 - (e - 0.06) / 0.42) * lick * 1.25;
        if (wisp <= dots + 0.12) {
            discard;
        }
        return vec4<f32>(mix(deep, rim, 0.6) * 1.7, 1.0);
    }
    if (e > -0.07) {
        return vec4<f32>(mix(rim, vec3<f32>(1.0), 0.35) * 3.2, 1.0);
    }
    let ang = atan2(q.y, q.x);
    let turn = ang * 3.0 + 6.0 / (r + 0.35) + t * 1.7;
    let arms = 0.5 + 0.5 * sin(turn + cloud(q * 2.2 - t * 0.25) * 3.0);
    let step_ = floor((arms * 0.75 + r * 0.45) * 6.0 + dots * 0.8) / 6.0;
    var col = mix(deep * 0.10, deep * 1.7, step_ * smoothstep(0.05, 0.8, r));
    col += rim * pow(r, 6.0) * (0.5 + arms) * 1.3;
    // Somewhere on the far side there is light.
    col += rim * floor(exp(-r * r * 9.0) * 4.0 + dots) / 4.0 * 1.2;
    return vec4<f32>(col, 1.0);
}

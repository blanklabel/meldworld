// A BLOW ON ITS WAY, DRAWN ON THE FLOOR IT WILL CROSS.
//
// Two quads lie on the ground for every wind-up that has somebody in mind: a fissure running
// from the creature to the hero (kind 0), and the jaws closing round that hero's feet (kind 1).
// Hurting the creature breaks the fissure up; stopping it shatters both. One that cannot be
// stopped is whole, straight and white-violet.
//
// Premultiplied: what is returned in `rgb` is light, and `a` alone is how much floor it hides.

import bevy_pbr::render::forward_io::VertexOutput;

struct Threat {
    // x = how far along it is 0..1, y = how close to breaking 0..1, z = seconds, w = seed.
    params: vec4<f32>,
    // x = kind, y = length in world units, z = 1 if it cannot be stopped,
    // w = how it is ending: 0 not yet, 0..1 shattering, 1..2 landing.
    shape: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> threat: Threat;

const TAU: f32 = 6.2831853;
// Half the width of the fissure's quad, in world units. `threats.rs` holds the same number.
const HALF_WIDTH: f32 = 0.9;
// Half the side of the jaws' quad, in world units.
const JAW_REACH: f32 = 2.0;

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

fn heat(h: f32, sure: f32) -> vec3<f32> {
    let molten = mix(vec3<f32>(0.85, 0.06, 0.02), vec3<f32>(1.0, 0.55, 0.12), smoothstep(0.15, 0.6, h));
    let fated = mix(vec3<f32>(0.40, 0.08, 0.85), vec3<f32>(0.80, 0.55, 1.0), smoothstep(0.15, 0.6, h));
    return mix(mix(molten, fated, sure), vec3<f32>(1.0, 0.95, 0.85), smoothstep(0.65, 1.0, h));
}

fn wander_at(x: f32, seed: f32) -> f32 {
    return (noise(vec2<f32>(x * 1.3 + seed, 2.0)) - 0.5) * 0.75 + (noise(vec2<f32>(x * 5.0 + seed, 9.0)) - 0.5) * 0.26;
}

/// The crack in pieces, thrown off to both sides and going out.
fn splinters(p: vec2<f32>, head: f32, gone: f32, seed: f32, sure: f32) -> vec3<f32> {
    var light = vec3<f32>(0.0);
    let far = 1.0 - (1.0 - gone) * (1.0 - gone);
    for (var i = 0; i < 18; i++) {
        let n = vec2<f32>(f32(i), seed);
        let along = (f32(i) + hash21(n)) / 18.0 * head;
        let side = select(-1.0, 1.0, i % 2 == 0);
        let fling = vec2<f32>((hash21(n + 3.1) - 0.5) * 0.9, side * (0.25 + 0.5 * hash21(n + 5.7)));
        let q = p - vec2<f32>(along, wander_at(along, seed)) - fling * far;
        let spin = hash21(n + 9.2) * TAU + far * 4.0 * side;
        let turned = vec2<f32>(q.x * cos(spin) + q.y * sin(spin), q.y * cos(spin) - q.x * sin(spin));
        let size = (0.10 + 0.11 * hash21(n + 1.3)) * (1.0 - gone * 0.6);
        let inside = 1.0 - (abs(turned.x) / size + abs(turned.y) / (size * 0.34));
        light += heat(1.0 - gone * 0.8, sure) * smoothstep(0.0, 0.25, inside) * (1.0 - gone);
    }
    return light * 1.4;
}

fn fissure(uv: vec2<f32>) -> vec4<f32> {
    let len = threat.shape.y;
    let sure = threat.shape.z;
    let end = threat.shape.w;
    let seed = threat.params.w * 17.0;
    let t = threat.params.z;
    let gone = clamp(end, 0.0, 1.0) * step(end, 1.0);
    let landing = clamp(end - 1.0, 0.0, 1.0);

    let p = vec2<f32>(uv.x * len, (uv.y - 0.5) * 2.0 * HALF_WIDTH);

    // Jagged and wandering, pinned at both ends so it leaves the creature and reaches the hero.
    let pinned = smoothstep(0.0, 0.18, uv.x) * smoothstep(1.0, 0.82, uv.x);
    let wander = wander_at(p.x, seed);
    let off = abs(p.y - wander * pinned * mix(1.0, 0.25, sure));

    let head = threat.params.x * len;
    let lit = smoothstep(head + 0.10, head - 0.25, p.x);
    let width = mix(0.10, 0.16, sure) * (0.7 + 0.6 * noise(vec2<f32>(p.x * 3.0, seed)));

    // What has broken away: more of it the more it has been hurt.
    let chip = noise(vec2<f32>(p.x * 3.1 + seed, p.y * 3.0 + 4.0));
    let whole = smoothstep(0.0, 0.10, chip - threat.params.y * 0.62 * (1.0 - sure) - 0.02);

    let groove = smoothstep(width * 2.1, width * 0.7, off) * whole;
    let flow = noise(vec2<f32>(p.x * 4.0 - t * 5.0, off * 7.0 + seed));
    let core = smoothstep(width, 0.0, off) * lit * whole;
    let glow = exp(-off * 4.2) * lit * mix(0.35, 1.0, whole);
    let tip = exp(-length(vec2<f32>((p.x - head) * 1.5, off * 2.4)) * 3.0) * (1.0 - landing);

    let h = clamp(core * (0.55 + 0.5 * flow) + tip * 0.8 + landing * core, 0.0, 1.0);
    var light = heat(h, sure) * (core * 1.5 + glow * 0.55 + tip * 1.3) * (1.0 + landing * 2.0);
    // Whole for an instant, white all along, then only the pieces.
    let fade = clamp(1.0 - gone * 4.0, 0.0, 1.0) * (1.0 - landing);
    let ends = smoothstep(0.0, 0.03, uv.x) * smoothstep(1.0, 0.97, uv.x);
    var out = vec4<f32>(light, groove * 0.72) * fade * ends;
    if gone > 0.0 {
        out += vec4<f32>(splinters(p, head, gone, seed, sure) + heat(1.0, sure) * core * fade, 0.0);
    }
    return out;
}

fn jaws(uv: vec2<f32>) -> vec4<f32> {
    let sure = threat.shape.z;
    let end = threat.shape.w;
    let gone = clamp(end, 0.0, 1.0) * step(end, 1.0);
    let landing = clamp(end - 1.0, 0.0, 1.0);
    let near = max(threat.params.x, landing);
    let t = threat.params.z;

    let p = (uv - 0.5) * 2.0 * JAW_REACH;
    let r = length(p);
    let turn = atan2(p.y, p.x) / TAU * 13.0;
    let which = floor(turn);
    // 0 down the middle of a tooth, 1 halfway to the next.
    let side = abs(fract(turn) - 0.5) * 2.0;
    let long = 0.55 + 0.25 * hash21(vec2<f32>(which, 5.0));

    // They slide in from the edge of the quad and shut on the outer wall of the health ring.
    let point = mix(1.75, 0.99, near * near * near) + gone * (0.4 + hash21(vec2<f32>(which, 3.0)));
    // Straight sides, so it is a fang: how far inside its own outline this spot is.
    let along = (r - point) / long;
    let deep = along * 0.78 - side;
    let fang = smoothstep(0.0, 0.05, deep) * smoothstep(1.0, 0.55, along);
    let rim = exp(-abs(deep) * 16.0) * smoothstep(1.0, 0.3, along) * step(-0.12, along);

    let beat = 0.6 + 0.4 * sin(t * mix(5.0, 17.0, near));
    let shown = smoothstep(0.0, 0.15, near) * (1.0 - gone) * (1.0 - landing);
    let white = smoothstep(0.35, 0.0, along) * near;
    let light = (heat(0.12 + 0.88 * white, sure) * (fang * (0.35 + 0.75 * white) + rim * 0.8) * (0.5 + beat * 0.6))
        * (1.0 + landing * 3.0);
    let quad = smoothstep(JAW_REACH, JAW_REACH - 0.2, r);
    return vec4<f32>(light, fang * 0.75) * shown * quad;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let out = select(jaws(in.uv), fissure(in.uv), threat.shape.x < 0.5);
    return vec4<f32>(min(out.rgb, vec3<f32>(1.6)), clamp(out.a, 0.0, 0.8));
}

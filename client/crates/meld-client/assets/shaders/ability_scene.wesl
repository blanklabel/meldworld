// What a hero's ability does to the picture (DG-52, `ability_scene.rs`). Placed and guarded like
// `boss_scene.wesl`, and run after it. Rings write KEEP into alpha and are handed back untouched.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

const IMPACT: i32 = 0;
const SLASH: i32 = 1;
const RIPPLE: i32 = 2;
const WELL: i32 = 3;
const TIME: i32 = 4;
const FROST: i32 = 5;
const RIFT: i32 = 6;
const BLOOM: i32 = 7;
const PULSE: i32 = 8;
const WARD: i32 = 9;
const FLAME: i32 = 10;
const ROOTS: i32 = 11;
const GHOST: i32 = 12;
const SHATTER: i32 = 13;
const HUNT: i32 = 14;
const CHART: i32 = 15;
const FORGE: i32 = 16;
const MIND: i32 = 17;
const LIGHT: i32 = 18;
const DARK: i32 = 19;
const SWELL: i32 = 20;

const KEPT: f32 = 1.05;
const CALLS: i32 = 3;
const BODIES: i32 = 5;
const TURN: f32 = 6.28318;

struct Call {
    // kind, seconds, how far through 0..1, amount 0..1
    head: vec4<f32>,
    // colour, how many of whatever this kind draws
    tint: vec4<f32>,
    // uv, radius (share of height), 0 stays by its target .. 1 takes the whole picture
    at: vec4<f32>,
    // caster uv, seed, light it may add
    more: vec4<f32>,
    // uv, radius, 1 when used
    bodies: array<vec4<f32>, 5>,
};

struct Scene {
    // width over height, least light, 0, 0
    frame: vec4<f32>,
    calls: array<Call, 3>,
};

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var edge: sampler;
@group(0) @binding(2) var<uniform> scene: Scene;

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(0.1031, 0.1130)) + vec2<f32>(0.0, 0.37);
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x * 7.13 + r.y * 3.7);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

fn fbm(p: vec2<f32>) -> f32 {
    return noise(p) * 0.6 + noise(p * 2.1 + 3.1) * 0.4;
}

// The engine's sampler is nearest, which crawls under a moving warp. `a` is 0 where a ring was hit.
fn smooth_at(uv: vec2<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(picture));
    // Folded back at the border: clamped, a pull smears the last row across the screen.
    let p = (1.0 - abs(1.0 - fract(uv * 0.5) * 2.0)) * size - 0.5;
    let base = floor(p);
    let f = p - base;
    var sum = vec4<f32>(0.0);
    for (var k = 0; k < 4; k++) {
        let o = vec2<f32>(f32(k & 1), f32(k >> 1u));
        let at = clamp(base + o, vec2<f32>(0.0), size - 1.0);
        let c = textureLoad(picture, vec2<i32>(at), 0);
        let w = mix(1.0 - f.x, f.x, o.x) * mix(1.0 - f.y, f.y, o.y) * f32(c.a < KEPT);
        sum += vec4<f32>(c.rgb, 1.0) * w;
    }
    return vec4<f32>(sum.rgb / max(sum.a, 0.0001), f32(sum.a > 0.01));
}

fn tap(uv: vec2<f32>, own: vec3<f32>) -> vec3<f32> {
    let c = smooth_at(uv);
    return mix(own, min(c.rgb, vec3<f32>(6.0)), c.a);
}

// Picture heights from a point, so a circle is round.
fn from_point(uv: vec2<f32>, at: vec2<f32>) -> vec2<f32> {
    return (uv - at) * vec2<f32>(scene.frame.x, 1.0);
}

fn to_uv(d: vec2<f32>) -> vec2<f32> {
    return d / vec2<f32>(scene.frame.x, 1.0);
}

fn near(c: Call, r: f32) -> f32 {
    return mix(1.0 - smoothstep(c.at.z * 0.9, c.at.z * 2.0, r), 1.0, c.at.w);
}

fn hump(x: f32) -> f32 {
    return sin(clamp(x, 0.0, 1.0) * 3.14159);
}

fn line(d: f32, w: f32) -> f32 {
    return 1.0 - smoothstep(w * 0.4, w, abs(d));
}

fn turned(p: vec2<f32>, a: f32) -> vec2<f32> {
    let s = sin(a);
    let k = cos(a);
    return vec2<f32>(p.x * k - p.y * s, p.x * s + p.y * k);
}

// 1 on the bodies the ability is about, which such a look leaves alone.
fn spared(c: Call, uv: vec2<f32>) -> f32 {
    var most = 0.0;
    for (var k = 0; k < BODIES; k++) {
        let b = c.bodies[k];
        let d = length(from_point(uv, b.xy) * vec2<f32>(1.15, 0.85));
        most = max(most, b.w * (1.0 - smoothstep(b.z * 0.9, b.z * 1.5, d)));
    }
    return most;
}

fn ring_at(c: Call) -> f32 {
    return pow(c.head.z, 0.6) * mix(c.at.z * 2.0, 1.3, c.at.w);
}

fn cut_angle(c: Call, k: i32) -> f32 {
    return -0.62 + f32(k) * 1.05 + (hash(vec2<f32>(c.more.z, f32(k))) - 0.5) * 0.35;
}

struct Cell {
    id: vec2<f32>,
    seam: f32,
};

fn shard(p: vec2<f32>) -> Cell {
    let g = floor(p);
    var best = 9.0;
    var next = 9.0;
    var id = g;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = g + vec2<f32>(f32(x), f32(y));
            let d = length(q + vec2<f32>(hash(q), hash(q + 7.7)) - p);
            if (d < best) {
                next = best;
                best = d;
                id = q;
            } else {
                next = min(next, d);
            }
        }
    }
    var out: Cell;
    out.id = id;
    out.seam = next - best;
    return out;
}

fn claw(c: Call, p: vec2<f32>, k: i32) -> f32 {
    let q = turned(p, 0.95);
    let lane = (f32(k) - (c.tint.w - 1.0) * 0.5) * mix(0.055, 0.17, c.at.w);
    let long = mix(c.at.z * 1.5, 0.75, c.at.w);
    let along = q.x / long;
    let torn = clamp((c.head.z * 4.5 - 0.2 * f32(k)) * 2.0 - 1.0, -1.0, 1.0);
    let open = f32(along < torn) * max(1.0 - along * along, 0.0);
    return (q.y - lane + 0.05 * along * along) / max(0.013 * open * mix(0.8, 1.7, c.at.w), 0.00001);
}

// Tendrils out of the ground: how much of this pixel is root, and its lit side.
fn roots(c: Call, uv: vec2<f32>) -> vec2<f32> {
    let grown = smoothstep(0.0, 0.45, c.head.z) * (1.0 - smoothstep(0.72, 1.0, c.head.z));
    var body = 0.0;
    var rim = 0.0;
    let n = i32(c.tint.w);
    for (var k = 0; k < n; k++) {
        let s = f32(k) + c.more.z;
        let share = (f32(k) + 0.5) / c.tint.w;
        let side = mix(share * 2.0 - 1.0, (hash(vec2<f32>(s, 2.0)) - 0.5) * 2.0, 0.25);
        let foot = mix(from_point(vec2<f32>(c.at.x, c.at.y), c.at.xy) + vec2<f32>(side * c.at.z * 1.2, c.at.z * 0.95), from_point(vec2<f32>(share, 1.04), c.at.xy), c.at.w);
        let tall = mix(c.at.z * 2.3, 0.75 + 0.3 * hash(vec2<f32>(s, 4.0)), c.at.w) * grown;
        let p = from_point(uv, c.at.xy) - foot;
        let up = -p.y / max(tall, 0.001);
        if (up < 0.0 || up > 1.0) {
            continue;
        }
        let lean = -foot.x * 0.55 * up * up + 0.035 * sin(up * 9.0 + s * 2.4) * (0.4 + c.at.w);
        let thick = mix(0.024, 0.033, c.at.w) * (1.0 - up * 0.92);
        let thorn = 0.010 * pow(abs(fract(up * 9.0 + s) - 0.5) * 2.0, 6.0) * (1.0 - up);
        let d = p.x - lean;
        let in_it = 1.0 - smoothstep(thick * 0.8, thick, abs(d) - thorn);
        body = max(body, in_it);
        rim = max(rim, in_it * smoothstep(0.0, 1.0, d / thick));
    }
    return vec2<f32>(body, rim);
}

fn hexes(p: vec2<f32>) -> f32 {
    let s = vec2<f32>(1.0, 1.7320508);
    let a = abs(p - s * floor(p / s) - s * 0.5);
    let q = p + s * 0.5;
    let b = abs(q - s * floor(q / s) - s * 0.5);
    let da = max(a.x, dot(a, vec2<f32>(0.5, 0.8660254)));
    let db = max(b.x, dot(b, vec2<f32>(0.5, 0.8660254)));
    return min(da, db);
}

// Dome over each body it covers: x how deep inside, y its rim.
fn domes(c: Call, uv: vec2<f32>) -> vec2<f32> {
    let grown = 0.55 + 0.45 * smoothstep(0.0, 0.25, c.head.z);
    var inside = 0.0;
    var rim = 0.0;
    for (var k = 0; k < BODIES; k++) {
        let b = c.bodies[k];
        let d = length(from_point(uv, b.xy)) / max(b.z * 1.25 * grown, 0.001);
        inside = max(inside, b.w * (1.0 - smoothstep(0.96, 1.0, d)));
        rim = max(rim, b.w * (1.0 - smoothstep(0.0, 0.10, abs(d - 0.95))));
    }
    return vec2<f32>(inside, rim);
}

fn slit(c: Call, uv: vec2<f32>, k: i32) -> vec2<f32> {
    let p = turned(from_point(uv, c.at.xy), 0.22 + f32(k) * 0.5 * (hash(vec2<f32>(c.more.z, f32(k) + 3.0)) - 0.5));
    let step = (f32(k) - (min(c.tint.w, 5.0) - 1.0) * 0.5) * mix(c.at.z * 0.45, 0.36, c.at.w);
    let long = mix(c.at.z * 1.5, 0.85, c.at.w);
    let v = p.y / long;
    let open = mix(0.024, 0.075, c.at.w) * hump(c.head.z * 1.05) * max(1.0 - v * v, 0.0);
    return vec2<f32>(p.x - step + 0.012 * (noise(vec2<f32>(p.y * 22.0, c.more.z)) - 0.5), open);
}

fn warp(c: Call, uv: vec2<f32>) -> vec2<f32> {
    let kind = i32(c.head.x + 0.5);
    let t = c.head.y;
    let u = c.head.z;
    let p = from_point(uv, c.at.xy);
    let r = length(p);
    let dir = p / max(r, 0.0001);
    let m = near(c, r) * c.head.w;
    switch kind {
        case 0, 16: {
            let w = mix(0.035, 0.09, c.at.w);
            let wave = (r - ring_at(c)) / w;
            let punch = exp(-u * 9.0) * mix(0.10, 0.07, c.at.w);
            return to_uv(-dir * exp(-wave * wave) * mix(0.014, 0.032, c.at.w) * (1.0 - u) - p * punch) * m;
        }
        case 1: {
            var d = vec2<f32>(0.0);
            for (var k = 0; k < i32(c.tint.w); k++) {
                let a = cut_angle(c, k);
                let along = vec2<f32>(cos(a), sin(a));
                let off = dot(p, vec2<f32>(-along.y, along.x));
                let slip = smoothstep(0.08, 0.2, u) * (1.0 - smoothstep(0.55, 1.0, u));
                d += along * sign(off) * slip * mix(0.014, 0.036, c.at.w) / (0.4 + 0.6 * c.tint.w);
            }
            return to_uv(d) * m;
        }
        case 2: {
            let front = 1.0 - smoothstep(ring_at(c) * 1.1, ring_at(c) * 1.1 + 0.08, r);
            return to_uv(dir * sin(r * 46.0 - t * 15.0) * mix(0.0035, 0.0075, c.at.w) * front * (1.0 - u)) * m;
        }
        case 3: {
            let deep = hump(pow(u, 0.7)) * mix(0.020, 0.055, c.at.w);
            let pull = deep / (r + mix(0.10, 0.22, c.at.w)) * exp(-r * 2.6 * c.at.w);
            let swirl = turned(p, pull * 2.4) - p;
            return to_uv(p * pull * 1.7 + swirl) * m;
        }
        case 6: {
            var d = 0.0;
            for (var k = 0; k < min(i32(c.tint.w), 5); k++) {
                let s = slit(c, uv, k);
                d -= sign(s.x) * s.y * exp(-abs(s.x) * mix(18.0, 7.0, c.at.w));
            }
            return to_uv(vec2<f32>(d, 0.0)) * m;
        }
        case 8: {
            let beat = fract(t * 1.6);
            return to_uv(-p * (exp(-beat * 7.0) - 0.25 * exp(-abs(beat - 0.3) * 14.0)) * 0.045) * m;
        }
        case 9: {
            let dome = domes(c, uv);
            return to_uv(-p * 0.05 * dome.x + dir * dome.y * 0.012) * c.head.w;
        }
        case 10: {
            let low = mix(1.0, smoothstep(0.15, 1.0, uv.y), c.at.w);
            let wob = noise(vec2<f32>(uv.x * 26.0, uv.y * 14.0 + t * 7.0)) - 0.5;
            return vec2<f32>(wob * 0.012, (noise(vec2<f32>(uv.x * 18.0 + 9.0, uv.y * 12.0 + t * 6.0)) - 0.5) * 0.008) * low * m;
        }
        case 13: {
            let cell = shard(uv * vec2<f32>(scene.frame.x, 1.0) * mix(16.0, c.tint.w * 0.5, c.at.w) + c.more.z);
            let slip = smoothstep(0.06, 0.16, u) * (1.0 - smoothstep(0.5, 1.0, u));
            let own = vec2<f32>(hash(cell.id + 1.3), hash(cell.id + 5.1)) - 0.5;
            return to_uv(own * slip * mix(0.022, 0.055, c.at.w)) * m;
        }
        case 14: {
            var d = 0.0;
            for (var k = 0; k < i32(c.tint.w); k++) {
                let q = claw(c, p, k);
                d += sign(q) * exp(-abs(q) * 0.35) * 0.007;
            }
            return to_uv(vec2<f32>(d, -d)) * m * (1.0 - smoothstep(0.6, 1.0, u));
        }
        case 17: {
            let twist = hump(u) * mix(0.30, 0.42, c.at.w) * exp(-r * mix(7.0, 2.2, c.at.w));
            return to_uv(turned(p, twist * sin(t * 5.0 + r * 9.0)) - p) * m;
        }
        case 20: {
            let roll = sin(t * 3.0) * 0.018 * c.at.w * hump(u);
            let wave = sin(p.x * mix(16.0, 6.5, c.at.w) - t * 7.0) * mix(0.009, 0.020, c.at.w) * hump(u);
            return to_uv(turned(p, roll) - p + vec2<f32>(0.0, wave)) * m;
        }
        default: { return vec2<f32>(0.0); }
    }
}

// The kinds that need more of the picture than one point of it.
fn spread(c: Call, uv: vec2<f32>, own: vec3<f32>) -> vec3<f32> {
    let kind = i32(c.head.x + 0.5);
    if (kind != GHOST && kind != MIND && kind != BLOOM) {
        return own;
    }
    let u = c.head.z;
    let p = from_point(uv, c.at.xy);
    let m = near(c, length(p)) * c.head.w;
    if (m < 0.004) {
        return own;
    }
    if (kind == GHOST) {
        let far = to_uv(vec2<f32>(mix(0.030, 0.050, c.at.w) * hump(u), 0.006 * sin(c.head.y * 6.0)));
        var sum = vec3<f32>(0.0);
        for (var k = 1; k <= 3; k++) {
            sum += tap(uv + far * f32(k) * 0.6, own) * mix(vec3<f32>(1.0), c.tint.rgb * 1.3, 0.5);
            sum += tap(uv - far * f32(k) * 0.6, own) * mix(vec3<f32>(1.0), c.tint.rgb * 1.3, 0.5);
        }
        return mix(own, sum / 6.0, 0.62 * m);
    }
    if (kind == MIND) {
        let d = to_uv(p / max(length(p), 0.02)) * mix(0.012, 0.020, c.at.w) * hump(u);
        return mix(own, vec3<f32>(tap(uv + d, own).r, own.g, tap(uv - d, own).b), m);
    }
    var glow = vec3<f32>(0.0);
    for (var k = 0; k < 10; k++) {
        let a = f32(k) * 2.39996;
        glow += tap(uv + to_uv(vec2<f32>(cos(a), sin(a)) * sqrt((f32(k) + 0.5) / 10.0) * 0.022), own);
    }
    return mix(own, max(own, glow * 0.1 * (1.0 + 0.35 * c.tint.rgb)), 0.75 * m * hump(u));
}

fn grey(rgb: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722)));
}

fn graded(rgb: vec3<f32>, tint: vec3<f32>, saturation: f32, light: f32, m: f32) -> vec3<f32> {
    let to = mix(grey(rgb), rgb, saturation) * tint * max(light, scene.frame.y);
    return mix(rgb, to, clamp(m, 0.0, 1.0));
}

// Motes that rise and wink out, `n` rows of them to a picture height.
fn motes(uv: vec2<f32>, t: f32, n: f32, speed: f32) -> f32 {
    let p = vec2<f32>(uv.x * scene.frame.x, uv.y + t * speed) * n;
    let g = floor(p);
    let at = vec2<f32>(hash(g), hash(g + 3.3)) * 0.7 + 0.15;
    let size = 0.05 + 0.09 * hash(g + 8.1);
    return (1.0 - smoothstep(size * 0.3, size, length(fract(p) - at))) * f32(hash(g + 5.5) > 0.45);
}

fn paint(c: Call, uv: vec2<f32>, was: vec3<f32>) -> vec3<f32> {
    let kind = i32(c.head.x + 0.5);
    let t = c.head.y;
    let u = c.head.z;
    let n = c.tint.w;
    let tint = c.tint.rgb;
    let hue = tint / max(max(tint.r, tint.g), max(tint.b, 0.001));
    let p = from_point(uv, c.at.xy);
    let r = length(p);
    let turn = atan2(p.y, p.x) / TURN;
    let near_it = near(c, r);
    let m = near_it * c.head.w;
    let lit = c.more.w * m;
    let edges = smoothstep(0.45, 1.05, length((uv - 0.5) * vec2<f32>(1.25, 1.1)) * 1.6) * c.at.w;
    var rgb = was;
    switch kind {
        case 0: {
            let wave = (r - ring_at(c)) / mix(0.012, 0.028, c.at.w);
            rgb = graded(rgb, mix(vec3<f32>(1.0), hue, 0.35), 0.7, 0.82, m * (1.0 - u) * mix(0.5, 1.0, c.at.w));
            let k = turn * (3.0 + n * 2.0) + 0.35 * (noise(vec2<f32>(r * 13.0, c.more.z)) - 0.5);
            let crack = (1.0 - smoothstep(0.0, 0.035 + 0.05 * r, abs(fract(k) - 0.5))) * (1.0 - smoothstep(0.0, ring_at(c) * 0.75 + 0.02, r));
            rgb *= 1.0 - 0.55 * crack * m * (1.0 - u);
            rgb += tint * lit * (exp(-wave * wave) * (1.0 - u) + 1.6 * exp(-r * 13.0) * exp(-u * 8.0));
        }
        case 1: {
            for (var k = 0; k < i32(n); k++) {
                let a = cut_angle(c, k);
                let along = vec2<f32>(cos(a), sin(a));
                let off = dot(p, vec2<f32>(-along.y, along.x));
                let run = dot(p, along) / mix(c.at.z * 2.1, 1.2, c.at.w);
                let drawn = f32(run < u * 9.0 - 1.0 - f32(k) * 0.35) * max(1.0 - run * run, 0.0);
                let left = 1.0 - smoothstep(0.35, 0.95, u);
                rgb = graded(rgb, mix(vec3<f32>(1.0), hue, 0.3), 0.55, 0.78, 0.6 * m * left * smoothstep(0.0, 0.12, off) * c.at.w);
                rgb += tint * lit * 2.6 * line(off, mix(0.0055, 0.008, c.at.w) * drawn + 0.0001) * drawn * left;
            }
        }
        case 2: {
            let front = ring_at(c);
            let rings = pow(0.5 + 0.5 * sin(r * (24.0 + n * 6.0) - t * 15.0), 5.0) * (1.0 - smoothstep(front, front + 0.06, r));
            rgb = graded(rgb, mix(vec3<f32>(1.0), hue, 0.45), 0.6, 0.85, m * hump(u) * 0.8);
            rgb += tint * lit * rings * (1.0 - u) * 0.55;
        }
        case 3: {
            let hole = mix(0.035, 0.10, c.at.w) * hump(pow(u, 0.7));
            rgb = graded(rgb, mix(vec3<f32>(1.0), hue, 0.55), 0.35, 0.55, m * hump(u) * smoothstep(0.0, 0.5, r + 0.25));
            rgb *= 1.0 - c.head.w * (1.0 - smoothstep(hole * 0.75, hole, r));
            let arms = 0.5 + 0.5 * sin(turn * TURN * min(n, 4.0) + log(r + 0.02) * 9.0 + t * 7.0);
            rgb += tint * lit * exp(-abs(r - hole * 1.12) * 55.0) * 1.8 * hump(u);
            rgb += tint * lit * pow(arms, 4.0) * exp(-r * mix(11.0, 4.0, c.at.w)) * 0.8 * hump(u);
        }
        case 4: {
            let keep = spared(c, uv);
            rgb = graded(rgb, mix(vec3<f32>(1.0), hue, 0.18), 0.04, 0.72, m * (1.0 - keep) * (1.0 - smoothstep(0.7, 1.0, u)));
            let dial = mix(c.at.z * 1.25, 0.46, c.at.w);
            let mark = 1.0 - smoothstep(0.0, 0.10, abs(fract(turn * n + 0.5) - 0.5));
            let sweep = fract(turn + 0.25 - pow(u, 0.8));
            let left = 1.0 - smoothstep(0.75, 1.0, u);
            rgb += tint * lit * left * (mark * line(r - dial, dial * 0.07) + 0.7 * line(r - dial * 1.09, 0.0035) + 0.7 * line(r - dial * 0.90, 0.0025));
            rgb += tint * lit * left * 0.45 * pow(sweep, 9.0) * (1.0 - smoothstep(dial * 0.88, dial * 0.90, r));
        }
        case 5: {
            let grown = smoothstep(0.0, 0.5, u) * (1.0 - smoothstep(0.75, 1.0, u));
            let cell = shard(uv * vec2<f32>(scene.frame.x, 1.0) * 24.0);
            let reach = mix(1.0 - r / max(c.at.z * 1.5, 0.01), length((uv - 0.5) * 1.75) - 0.35, c.at.w) + 0.35 * (fbm(uv * 11.0) - 0.5);
            let ice = smoothstep(0.55, 0.75, reach + grown * 0.62) * grown;
            rgb = graded(rgb, vec3<f32>(0.78, 0.94, 1.15), 0.3, 0.92, m * grown * 0.8);
            rgb = mix(rgb, grey(rgb) * 0.5 + tint * (0.10 + 0.16 * hash(cell.id)), ice * 0.72 * c.head.w);
            rgb += tint * lit * ice * (1.0 - smoothstep(0.0, 0.10, cell.seam)) * 0.7;
        }
        case 6: {
            rgb = graded(rgb, mix(vec3<f32>(1.0), hue, 0.4), 0.45, 0.72, m * hump(u) * 0.8);
            for (var k = 0; k < min(i32(n), 5); k++) {
                let s = slit(c, uv, k);
                let inside = 1.0 - smoothstep(s.y * 0.75, s.y + 0.0008, abs(s.x));
                let streak = noise(vec2<f32>(s.x * 90.0, uv.y * 5.0 - t * 14.0));
                let void_rgb = tint * (0.02 + 0.16 * streak * streak * streak) + vec3<f32>(0.004, 0.006, 0.015);
                let on = inside * m * f32(s.y > 0.0006);
                rgb = mix(rgb, void_rgb, on);
                rgb += tint * lit * exp(-abs(abs(s.x) - s.y) * 210.0) * f32(s.y > 0.0006) * 2.6;
            }
        }
        case 7: {
            rgb = graded(rgb, mix(vec3<f32>(1.0), hue, 0.30), 1.08, 1.0, m * hump(u) * 0.8);
            let petals = c.at.z * mix(1.1, 0.95, c.at.w) * smoothstep(0.0, 0.6, u) * (0.62 + 0.38 * abs(cos(turn * TURN * n * 0.5)));
            let flat_r = length(p * vec2<f32>(1.0, 1.9));
            rgb += tint * lit * (0.30 * (1.0 - smoothstep(petals * 0.2, petals, flat_r)) + 0.8 * line(flat_r - petals, 0.006)) * hump(u);
            rgb += tint * lit * 1.1 * motes(uv, t, mix(24.0, 13.0, c.at.w), 0.13) * hump(u);
        }
        case 8: {
            let beat = exp(-fract(t * 1.6) * 4.0);
            let vein = pow(1.0 - abs(noise(uv * vec2<f32>(9.0, 7.0) + c.more.z) * 2.0 - 1.0), 9.0);
            let rim = mix(smoothstep(0.0, c.at.z * 1.3, r), edges, c.at.w);
            rgb = graded(rgb, mix(vec3<f32>(1.0), hue, 0.75), 0.65, 0.50, m * rim * (0.80 + 0.20 * beat) * (1.0 - smoothstep(0.65, 1.0, u)));
            rgb += tint * lit * vein * rim * (0.8 + 0.4 * beat) * hump(u);
        }
        case 9: {
            let dome = domes(c, uv);
            let cells = hexes(uv * vec2<f32>(scene.frame.x, 1.0) * (18.0 + n * 3.0));
            let mesh = smoothstep(0.40, 0.49, cells);
            let sweep = exp(-abs(uv.y - mix(1.05, 0.1, u)) * 9.0);
            let left = c.head.w * (1.0 - smoothstep(0.55, 1.0, u));
            rgb = graded(rgb, mix(vec3<f32>(1.0), hue, 0.35), 0.8, 0.86, m * (1.0 - dome.x) * 0.7 * c.at.w * left);
            rgb += tint * c.more.w * left * (dome.y * 1.1 + dome.x * (0.10 + mesh * (0.35 + 0.7 * sweep)));
        }
        case 10: {
            let base = mix(1.0 - smoothstep(0.0, c.at.z * 1.5, r), smoothstep(0.42, 1.05, uv.y), c.at.w);
            let lick = fbm(vec2<f32>(uv.x * scene.frame.x * (5.0 + n), uv.y * 4.5 + t * 3.2) + c.more.z);
            let burn = smoothstep(0.66, 1.02, lick * 0.75 + base * 0.62) * hump(pow(u, 0.7));
            rgb = graded(rgb, mix(vec3<f32>(1.0), hue, 0.6), 0.85, 0.85, m * hump(u) * 0.8);
            let hot = mix(tint * vec3<f32>(0.42, 0.14, 0.12), tint * vec3<f32>(1.0, 1.15, 1.0), burn * burn);
            rgb = mix(rgb, hot, smoothstep(0.0, 0.35, burn) * 0.62 * m);
            rgb += tint * lit * (burn * burn * 0.5 + motes(uv, t, 17.0, 0.42) * 1.1 * hump(u));
        }
        case 11: {
            let root = roots(c, uv);
            rgb = graded(rgb, mix(vec3<f32>(1.0), hue, 0.40), 0.75, 0.74, m * hump(u) * 0.8);
            rgb = mix(rgb, tint * mix(0.12, 0.045, c.at.w) + tint * mix(0.75, 0.26, c.at.w) * root.y, root.x * 0.94 * c.head.w);
            rgb += tint * lit * motes(uv, t, 15.0, 0.07) * 0.7 * hump(u);
        }
        case 12: {
            rgb = graded(rgb, mix(vec3<f32>(1.0), hue, 0.45), 0.55, 0.88, m * hump(u) * 0.8);
            let mist = fbm(vec2<f32>(uv.x * 4.0 - t * 0.9, uv.y * 7.0) + c.more.z);
            rgb += tint * lit * smoothstep(0.45, 0.9, mist) * 0.22 * hump(u);
        }
        case 13: {
            let cell = shard(uv * vec2<f32>(scene.frame.x, 1.0) * mix(16.0, n * 0.5, c.at.w) + c.more.z);
            let left = smoothstep(0.03, 0.10, u) * (1.0 - smoothstep(0.55, 1.0, u));
            rgb = graded(rgb, mix(vec3<f32>(1.0), hue, 0.5), 0.5, 0.62 + 0.55 * hash(cell.id + 2.2), m * left);
            rgb += tint * lit * (1.0 - smoothstep(0.0, 0.05, cell.seam)) * left * 0.9;
        }
        case 14: {
            let keep = spared(c, uv);
            rgb = graded(rgb, mix(vec3<f32>(1.0), hue, 0.6), 0.14, 0.60, m * (1.0 - keep) * (1.0 - smoothstep(0.65, 1.0, u)));
            let left = 1.0 - smoothstep(0.4, 0.95, u);
            for (var k = 0; k < i32(n); k++) {
                let q = abs(claw(c, p, k));
                rgb *= 1.0 - 0.9 * (1.0 - smoothstep(0.7, 1.0, q)) * left * m;
                rgb += tint * lit * exp(-abs(q - 1.0) * 5.0) * f32(q < 40.0) * left * 0.9;
            }
        }
        case 15: {
            let flat_p = p * vec2<f32>(1.0, 1.8);
            let flat_r = length(flat_p);
            let far = mix(c.at.z * 1.6, 1.5, c.at.w) * smoothstep(0.0, 0.55, u);
            let shown = (1.0 - smoothstep(far * 0.86, far, flat_r)) * (1.0 - smoothstep(0.62, 1.0, u)) * c.head.w;
            let gap = mix(0.045, 0.13, c.at.w);
            let spoke = abs(fract(atan2(flat_p.y, flat_p.x) / TURN * max(n, 4.0) + 0.5) - 0.5) * TURN * flat_r / max(n, 4.0);
            let rings = abs(fract(flat_r / gap + 0.18 * noise(uv * 6.0 + c.more.z)) - 0.5) * gap;
            let ink = max(line(rings, 0.0035), line(spoke, 0.0035) * step(gap * 0.5, flat_r));
            rgb = graded(rgb, mix(vec3<f32>(1.0), hue, 0.42), 0.40, 0.84, shown * mix(near_it, 1.0, c.at.w));
            rgb += tint * c.more.w * shown * (ink * 0.62 + 0.9 * exp(-abs(flat_r - far * 0.9) * 42.0));
        }
        case 16: {
            rgb = graded(rgb, mix(vec3<f32>(1.0), hue, 0.55), 0.8, 0.78, m * hump(u) * 0.85);
            let strike = fract(u * min(n, 3.0));
            for (var k = 0; k < 14; k++) {
                let s = vec2<f32>(f32(k) + 0.5, floor(u * min(n, 3.0)) + c.more.z);
                let a = -3.14159 * (0.08 + 0.84 * hash(s));
                let v = (0.35 + 0.65 * hash(s + 4.0)) * mix(c.at.z * 3.2, 1.15, c.at.w);
                let q = vec2<f32>(cos(a), sin(a)) * v * strike + vec2<f32>(0.0, strike * strike * mix(c.at.z * 2.2, 0.75, c.at.w));
                let go = normalize(vec2<f32>(cos(a), sin(a) + 1.4 * strike));
                let d = p - q;
                let tail = clamp(-dot(d, go), 0.0, 0.05);
                rgb += tint * lit * 1.9 * (1.0 - smoothstep(0.0006, 0.0042, length(d + go * tail))) * (1.0 - tail * 16.0) * (1.0 - strike);
            }
            rgb += tint * lit * exp(-r * mix(16.0, 6.0, c.at.w)) * exp(-strike * 4.0) * 0.8;
        }
        case 17: {
            let bands = 0.5 + 0.5 * sin(turn * TURN * n + log(r + 0.03) * 12.0 - t * 8.0);
            rgb = graded(rgb, mix(vec3<f32>(1.0), hue, 0.55), 0.7, 0.66 + 0.24 * bands, m * hump(u));
            rgb += tint * lit * pow(bands, 6.0) * exp(-r * mix(9.0, 2.4, c.at.w)) * 0.45 * hump(u);
        }
        case 18: {
            let top = from_point(uv, vec2<f32>(c.at.x, -0.35));
            let fan = atan2(top.x, top.y);
            let many = smoothstep(0.42, 0.85, noise(vec2<f32>(fan * (8.0 + n * 2.0) + t * 0.5, c.more.z)));
            let one = 1.0 - smoothstep(c.at.z * 0.25, c.at.z * 0.75, abs(p.x));
            let shaft = mix(one, many, c.at.w);
            let fall = mix(1.0 - smoothstep(c.at.z * 0.7, c.at.z * 1.5, abs(p.x)), 1.0, c.at.w) * smoothstep(-0.15, 0.25, u * 3.0 - uv.y);
            rgb = graded(rgb, mix(vec3<f32>(1.0), hue, 0.35), 0.75, 0.84, m * hump(u) * 0.8);
            rgb += tint * c.more.w * c.head.w * fall * hump(u) * (0.60 * shaft + 0.10) * (1.0 - 0.45 * uv.y);
            rgb += tint * lit * 1.0 * motes(vec2<f32>(uv.x, 1.0 - uv.y), t, 19.0, 0.06) * hump(u);
        }
        case 19: {
            let keep = spared(c, uv);
            let left = smoothstep(0.0, 0.12, u) * (1.0 - smoothstep(0.7, 1.0, u));
            rgb = graded(rgb, mix(vec3<f32>(1.0), hue, 0.5), 0.25, 0.42, m * (1.0 - keep) * left);
            let glint = fract((p.x + p.y * 0.6) * mix(2.0, 0.7, c.at.w) - u * 1.6 + 0.4);
            rgb += tint * c.more.w * c.head.w * keep * left * (exp(-abs(glint - 0.5) * 38.0) * 0.9 + 0.12 * (1.0 - c.at.w));
        }
        case 20: {
            let crest = uv.y + 0.03 * sin(uv.x * 11.0 + t * 4.0) + 0.015 * sin(uv.x * 23.0 - t * 5.0);
            let foam = pow(0.5 + 0.5 * sin(crest * (34.0 + n * 5.0) - t * 6.0), 14.0) * smoothstep(0.35, 0.75, noise(vec2<f32>(uv.x * 13.0, crest * 9.0)));
            rgb = graded(rgb, mix(vec3<f32>(1.0), hue, 0.5), 0.7, 0.84, m * hump(u) * 0.85);
            rgb += tint * lit * foam * hump(u) * 0.8;
        }
        default: {}
    }
    return rgb;
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let raw = textureSampleLevel(picture, edge, in.uv, 0.0);
    if (raw.a >= KEPT) {
        return raw;
    }
    var uv = in.uv;
    for (var k = 0; k < CALLS; k++) {
        if (scene.calls[k].head.w > 0.0) {
            uv += warp(scene.calls[k], in.uv);
        }
    }
    var rgb = raw.rgb;
    if (distance(uv, in.uv) > 0.00001) {
        rgb = tap(uv, rgb);
    }
    for (var k = 0; k < CALLS; k++) {
        if (scene.calls[k].head.w > 0.0) {
            rgb = spread(scene.calls[k], uv, rgb);
            rgb = paint(scene.calls[k], in.uv, rgb);
        }
    }
    return vec4<f32>(rgb, raw.a);
}

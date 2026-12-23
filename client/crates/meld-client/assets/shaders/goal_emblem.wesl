// The thing a floor's goal comes down as, picked by `kind` (`goal_entrance.rs`).

import bevy_ui_render::ui_vertex_output::UiVertexOutput;

struct Emblem {
    // seconds since it began, kind, share of the time left, how far the floor has gone 0..1
    params: vec4<f32>,
    // its colour, and its opacity in `a`
    tint: vec4<f32>,
};

@group(1) @binding(0) var<uniform> em: Emblem;

const KIND_CLOCK: f32 = 0.0;
const KIND_GATE: f32 = 1.0;
const KIND_CLAWS: f32 = 2.0;
const KIND_BLADES: f32 = 3.0;
const KIND_LIGHT: f32 = 4.0;

const TAU: f32 = 6.2831853;

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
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

fn box(p: vec2<f32>, half: vec2<f32>) -> f32 {
    let d = abs(p) - half;
    return length(max(d, vec2<f32>(0.0))) + min(max(d.x, d.y), 0.0);
}

fn seg(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let ab = b - a;
    let h = clamp(dot(p - a, ab) / dot(ab, ab), 0.0, 1.0);
    return length(p - a - ab * h);
}

// Lit where `d` is under `w`, with an edge `px` wide.
fn ink(d: f32, w: f32, px: f32) -> f32 {
    return 1.0 - smoothstep(w - px, w + px, d);
}

fn over(under: vec4<f32>, c: vec3<f32>, a: f32) -> vec4<f32> {
    return vec4<f32>(mix(under.rgb, c, a), max(under.a, a));
}

fn hand(turn: f32) -> vec2<f32> {
    return vec2<f32>(sin(turn), cos(turn));
}

// `p` runs -1..1 with y up in every one of these.
fn clock(p: vec2<f32>, t: f32, left: f32, gone: f32, px: f32) -> vec4<f32> {
    let cold = em.tint.rgb;
    let angry = vec3<f32>(1.0, 0.24, 0.12);
    let c = mix(cold, angry, smoothstep(0.0, 0.7, gone));
    let dark = c * 0.10 + vec3<f32>(0.01, 0.015, 0.03);
    let dial = vec2<f32>(0.0, 0.50);

    let head = min(box(p - vec2<f32>(0.0, 0.46), vec2<f32>(0.33, 0.27)), length((p - vec2<f32>(0.0, 0.70)) * vec2<f32>(1.0, 1.35)) - 0.31);
    let body = box(p - vec2<f32>(0.0, -0.22), vec2<f32>(0.23, 0.44));
    let foot = box(p - vec2<f32>(0.0, -0.78), vec2<f32>(0.32, 0.14));
    let ledge = min(box(p - vec2<f32>(0.0, 0.18), vec2<f32>(0.37, 0.025)), box(p - vec2<f32>(0.0, -0.64), vec2<f32>(0.34, 0.025)));
    let spire = min(length(p - vec2<f32>(0.0, 0.965)) - 0.03, min(length(p - vec2<f32>(-0.31, 0.77)) - 0.028, length(p - vec2<f32>(0.31, 0.77)) - 0.028));
    let shape = min(min(min(head, body), min(foot, ledge)), spire);

    // What a ghost is made of thins toward its foot and wavers.
    let smoke = noise(vec2<f32>(p.x * 5.0, p.y * 4.0 - t * 0.9));
    let hold = clamp(0.62 + 0.5 * (p.y + 0.75) + 0.4 * (smoke - 0.5), 0.25, 1.0);

    var out = vec4<f32>(c, 0.0);
    out = over(out, c, 0.42 * exp(-max(shape, 0.0) * 11.0) * (0.75 + 0.25 * sin(t * 2.3)) * hold);
    out = over(out, dark, ink(shape, 0.0, px) * 0.86 * hold);
    out = over(out, c, ink(abs(shape), 0.013, px) * hold);
    out = over(out, c, ink(abs(ledge), 0.008, px) * hold * 0.8);

    // The glass, and the pendulum behind it.
    let glass = box(p - vec2<f32>(0.0, -0.22), vec2<f32>(0.155, 0.36));
    out = over(out, c * 0.30, ink(glass, 0.0, px) * 0.55 * hold);
    out = over(out, c, ink(abs(glass), 0.007, px) * 0.7 * hold);
    let swing = 0.24 * sin(t * TAU * 0.5);
    let pin = vec2<f32>(0.0, 0.12);
    let bob = pin + vec2<f32>(sin(swing), -cos(swing)) * 0.50;
    let rod = select(9.0, min(seg(p, pin, bob) - 0.010, length(p - bob) - 0.066), glass < 0.0);
    out = over(out, mix(c, vec3<f32>(1.0), 0.45), ink(rod, 0.0, px));

    // The face: what is left of the time burns, what is spent is dark.
    let q = p - dial;
    let r = length(q);
    let turn = fract(atan2(q.x, q.y) / TAU + 1.0);
    out = over(out, dark, ink(r, 0.245, px));
    out = over(out, c, ink(r, 0.205, px) * select(0.04, 0.40, turn < left));
    out = over(out, c, ink(abs(r - 0.245), 0.013, px));
    let mark = abs(fract(turn * 12.0 + 0.5) - 0.5) / 12.0 * TAU * r;
    out = over(out, vec3<f32>(1.0), ink(mark, 0.010, px) * step(0.165, r) * step(r, 0.215) * 0.9);
    let hour = hand(left * TAU);
    let minute = hand(-t * TAU / 12.0);
    out = over(out, vec3<f32>(1.0), ink(seg(q, vec2<f32>(0.0), hour * 0.165), 0.017, px));
    out = over(out, vec3<f32>(1.0), ink(seg(q, vec2<f32>(0.0), minute * 0.20), 0.008, px) * 0.85);
    out = over(out, vec3<f32>(1.0), ink(r, 0.026, px));

    // It breaks up with the floor.
    let crack = abs(noise(p * 4.0 + 7.0) - 0.5) + 0.16 * (1.0 - gone);
    out = over(out, vec3<f32>(1.0, 0.75, 0.5), ink(crack, 0.020, 0.02) * ink(shape, 0.0, px) * smoothstep(0.25, 1.0, gone));
    return out;
}

fn gate(p: vec2<f32>, t: f32, px: f32) -> vec4<f32> {
    let c = em.tint.rgb;
    let iron = c * 0.15;
    var out = vec4<f32>(c, 0.0);
    let arch = min(box(p - vec2<f32>(0.0, -0.20), vec2<f32>(0.66, 0.62)), length(p - vec2<f32>(0.0, 0.42)) - 0.66);
    let drop = clamp((t - 0.05) / 0.35, 0.0, 1.0);
    let y = p.y - (1.0 - drop * drop) * 1.7;
    let inside = ink(arch, -0.04, px);
    out = over(out, vec3<f32>(0.004, 0.004, 0.008), inside * 0.82);
    for (var i = 0; i < 5; i = i + 1) {
        let x = (f32(i) - 2.0) * 0.26;
        let bar = max(abs(p.x - x) - 0.048, -0.62 - y);
        let point = max(abs(p.x - x) - 0.075 * clamp((y + 0.82) / 0.20, 0.0, 1.0), max(y + 0.62, -0.82 - y));
        let shine = 0.55 + 0.9 * clamp(0.5 - (p.x - x) * 12.0, 0.0, 1.0);
        out = over(out, iron * shine, ink(min(bar, point), 0.0, px) * inside);
    }
    for (var j = 0; j < 4; j = j + 1) {
        let at = 0.80 - f32(j) * 0.42;
        out = over(out, iron * (1.5 - 6.0 * abs(y - at)), ink(abs(y - at), 0.045, px) * inside);
    }
    out = over(out, c * 0.55, ink(abs(arch), 0.055, px));
    out = over(out, c * 0.12, ink(abs(arch), 0.018, px));
    let hit = exp(-max(t - 0.40, 0.0) * 5.0) * step(0.40, t);
    out = over(out, vec3<f32>(1.0, 0.95, 0.8), hit * exp(-abs(p.y + 0.80) * 9.0) * exp(-abs(p.x) * 1.6));
    return out;
}

fn claws(p: vec2<f32>, t: f32, px: f32) -> vec4<f32> {
    let c = em.tint.rgb;
    var out = vec4<f32>(c, 0.0);
    for (var i = 0; i < 4; i = i + 1) {
        let k = f32(i);
        let a = vec2<f32>(-0.20 + k * 0.30, 0.92 - abs(k - 1.4) * 0.12);
        let b = vec2<f32>(-0.78 + k * 0.30, -0.86 + abs(k - 1.6) * 0.14);
        let along = clamp(dot(p - a, b - a) / dot(b - a, b - a), 0.0, 1.0);
        let torn = clamp((t - 0.12 - k * 0.05) / 0.16, 0.0, 1.0);
        let bend = sin(along * 3.1) * 0.10;
        let d = length(p - (a + (b - a) * along) - vec2<f32>(bend, 0.0));
        let wide = 0.115 * sin(clamp(along, 0.0, 1.0) * 3.14159) * (0.85 + 0.3 * noise(p * 9.0));
        let there = step(along, torn);
        out = over(out, c, there * exp(-max(d - wide, 0.0) * 16.0) * 0.45);
        out = over(out, vec3<f32>(0.10, 0.0, 0.0), there * ink(d, wide, px * 1.5));
        let heat = 0.6 + 0.4 * noise(vec2<f32>(p.x * 7.0, p.y * 7.0 + t * 2.0));
        out = over(out, mix(c, vec3<f32>(1.0, 0.85, 0.5), 0.35) * heat, there * ink(abs(d - wide * 0.86), 0.022, px));
    }
    return out;
}

fn sword(p: vec2<f32>, px: f32, c: vec3<f32>, under: vec4<f32>) -> vec4<f32> {
    var out = under;
    let taper = 0.075 * clamp((0.96 - p.y) / 0.20, 0.0, 1.0);
    let blade = max(abs(p.x) - taper, max(-0.42 - p.y, p.y - 0.96));
    out = over(out, vec3<f32>(0.02), ink(blade, 0.03, px));
    out = over(out, mix(c, vec3<f32>(1.0), 0.35) * select(0.62, 1.05, p.x > 0.0), ink(blade, 0.0, px));
    let grip = min(box(p - vec2<f32>(0.0, -0.45), vec2<f32>(0.24, 0.045)), box(p - vec2<f32>(0.0, -0.66), vec2<f32>(0.045, 0.18)));
    let pommel = min(grip, length(p - vec2<f32>(0.0, -0.88)) - 0.075);
    out = over(out, vec3<f32>(0.02), ink(pommel, 0.03, px));
    return over(out, c * vec3<f32>(0.95, 0.72, 0.40), ink(pommel, 0.0, px));
}

fn turned(p: vec2<f32>, a: f32) -> vec2<f32> {
    return vec2<f32>(p.x * cos(a) - p.y * sin(a), p.x * sin(a) + p.y * cos(a));
}

fn blades(p: vec2<f32>, t: f32, px: f32) -> vec4<f32> {
    let c = em.tint.rgb;
    let first = 1.0 - clamp(t / 0.28, 0.0, 1.0);
    let second = 1.0 - clamp((t - 0.22) / 0.28, 0.0, 1.0);
    var out = vec4<f32>(c, 0.0);
    out = sword(turned(p - vec2<f32>(first, first) * 2.2, 0.72), px, c, out);
    out = sword(turned(p - vec2<f32>(-second, second) * 2.2, -0.72), px, c, out);
    let spark = exp(-max(t - 0.50, 0.0) * 6.0) * step(0.50, t);
    let rays = abs(p.x * p.y) * 60.0 + length(p) * 3.0;
    return over(out, vec3<f32>(1.0, 0.95, 0.8), spark * exp(-rays));
}

fn light(p: vec2<f32>, t: f32, px: f32) -> vec4<f32> {
    let c = em.tint.rgb;
    var out = vec4<f32>(c, 0.0);
    let down = clamp(t / 0.9, 0.0, 1.0);
    let wide = 0.55 - 0.18 * p.y;
    let edge = clamp(1.0 - abs(p.x) / wide, 0.0, 1.0);
    let dust = 0.75 + 0.25 * noise(vec2<f32>(p.x * 9.0, p.y * 3.0 + t * 0.8));
    out = over(out, c, edge * edge * 0.42 * dust * step(1.0 - 2.0 * down, p.y));
    for (var i = 0; i < 3; i = i + 1) {
        let k = f32(i);
        let rise = fract(t * 0.35 + k / 3.0);
        let at = -0.85 + rise * 1.6;
        let v = abs(p.y - at + abs(p.x) * 0.75);
        let there = sin(rise * 3.14159) * down;
        out = over(out, vec3<f32>(0.10, 0.06, 0.0), ink(v, 0.105, px) * step(abs(p.x), 0.46) * there * 0.6);
        out = over(out, mix(c, vec3<f32>(1.0), 0.4), ink(v, 0.07, px) * step(abs(p.x), 0.42) * there);
    }
    return out;
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    // The art stops short of the quad's edge, so its glow has room to die in.
    let p = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0) * 1.12;
    let px = 2.4 / max(in.size.y, 1.0);
    let t = em.params.x;
    let kind = em.params.y;
    var c: vec4<f32>;
    if (kind < 0.5) {
        c = clock(p, t, em.params.z, em.params.w, px);
    } else if (kind < 1.5) {
        c = gate(p * 1.12, t, px);
    } else if (kind < 2.5) {
        c = claws(p, t, px);
    } else if (kind < 3.5) {
        c = blades(p, t, px);
    } else {
        c = light(p, t, px);
    }
    let rim = 1.0 - smoothstep(1.0, 1.12, max(abs(p.x), abs(p.y)));
    let a = c.a * em.tint.a * rim;
    if (a <= 0.004) {
        discard;
    }
    return vec4<f32>(c.rgb, a);
}

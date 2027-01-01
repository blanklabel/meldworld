// The whole battle answering a boss's special move (DG-50, `boss_scene.rs`).
//
// Runs after everything solid is drawn and before anything see-through, so the ground and the
// bodies turn grey or blur, and the words, target gems, order wheel, blows and HP digits drawn
// after stay sharp. Rings are solid: they write KEEP into alpha and are handed back untouched.

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

const KIND_THORN: i32 = 0;
const KIND_SONG: i32 = 1;
const KIND_FIRE: i32 = 2;
const KIND_HUSH: i32 = 3;
const KIND_GRAVE: i32 = 4;
const KIND_WATER: i32 = 5;
const KIND_SHADE: i32 = 6;
const KIND_PLATE: i32 = 7;
const KIND_JAW: i32 = 8;
const KIND_FOLD: i32 = 9;
const KIND_SCALE: i32 = 10;
const KIND_BREATH: i32 = 11;
const KIND_SIGNAL: i32 = 12;
const KIND_COG: i32 = 13;
const KIND_POD: i32 = 14;
const KIND_SPORE: i32 = 15;
const KIND_FEAST: i32 = 16;
const KIND_SEAT: i32 = 17;
const KIND_ECHO: i32 = 18;
const KIND_CRAWL: i32 = 19;
const KIND_GATHER: i32 = 20;
const KIND_CHASE: i32 = 21;
const KIND_CHAIN: i32 = 22;
const KIND_WINGS: i32 = 23;
const KIND_HAUNT: i32 = 24;
const KIND_BURROW: i32 = 25;
const KIND_EYES: i32 = 30;
const KIND_PREY: i32 = 31;
const KIND_KNEEL: i32 = 26;
const KIND_BOWL: i32 = 27;
const KIND_POLE: i32 = 28;
const KIND_SPIKE: i32 = 29;
const KIND_REACH: i32 = 32;
const KIND_DUET: i32 = 33;
const KIND_VERSE: i32 = 34;
const KIND_PASSED: i32 = 35;
const KIND_BOTH: i32 = 36;
const KIND_UNDER: i32 = 37;
const KIND_DROWNED: i32 = 40;
const KIND_SUNK: i32 = 41;
const KIND_COLD: i32 = 45;
const KIND_VAT: i32 = 46;
const KIND_SEED: i32 = 47;
const KIND_UNDYING: i32 = 48;
const KIND_DISHES: i32 = 49;
const KIND_MIMIC: i32 = 50;
const KIND_BILL: i32 = 51;
const KIND_LATE: i32 = 52;
const KIND_ROUND: i32 = 53;

// Above this an alpha means "leave this pixel alone". Every other surface writes 1.
const KEPT: f32 = 1.05;
const TAPS: i32 = 36;
const SLATS: f32 = 7.0;

struct Scene {
    // kind, seconds, amount 0..1, picture width over height
    what: vec4<f32>,
    // colour multiplier, saturation
    grade: vec4<f32>,
    // blur radius (share of height), zoom blur toward the focus, edge darkness, light
    lens: vec4<f32>,
    // uv, radius (share of height), how far the spot is spared the blur and the dark
    spot: vec4<f32>,
    // clock spent, progress, last blow, going wrong
    play: vec4<f32>,
    // light added when it is missed, radius given back when it is answered
    flare: vec4<f32>,
    // boss uv, waterline or jaw depth, unused
    more: vec4<f32>,
};

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var edge: sampler;
@group(0) @binding(2) var<uniform> scene: Scene;

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(123.34, 456.21));
    q += dot(q, q + 45.32);
    return fract(q.x * q.y);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), u.x);
    let b = mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), u.x);
    return mix(a, b, u.y);
}

fn clouds(p: vec2<f32>) -> f32 {
    return noise(p) * 0.55 + noise(p * 2.1 + 7.7) * 0.30 + noise(p * 4.3 + 3.1) * 0.15;
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

// In picture heights, so a circle is round.
fn from_point(uv: vec2<f32>, at: vec2<f32>) -> vec2<f32> {
    return (uv - at) * vec2<f32>(scene.what.w, 1.0);
}

// The engine's sampler is nearest, which crawls under a moving warp. `a` is 0 where a ring was hit.
fn smooth_at(uv: vec2<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(picture));
    let p = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)) * size - 0.5;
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

// Discs of golden-angle taps, turned per pixel so too few taps read as grain and not as ghosts.
fn soft_at(uv: vec2<f32>, radius: f32, pull: f32, raw: vec3<f32>, grain: f32) -> vec3<f32> {
    let sharp = smooth_at(uv);
    let own = mix(raw, sharp.rgb, sharp.a);
    if (radius < 0.0006 && pull < 0.001) {
        return own;
    }
    let toward = scene.spot.xy - uv;
    var sum = vec4<f32>(min(own, vec3<f32>(6.0)), 1.0);
    for (var k = 0; k < TAPS; k++) {
        let n = (f32(k) + 0.5) / f32(TAPS);
        let turn = f32(k) * 2.39996 + grain * 6.2832;
        let ring = vec2<f32>(cos(turn), sin(turn)) * sqrt(n) * radius / vec2<f32>(scene.what.w, 1.0);
        let at = uv + ring + toward * pull * fract(n + grain);
        let c = textureSampleLevel(picture, edge, at, 0.0);
        sum += vec4<f32>(min(c.rgb, vec3<f32>(6.0)), 1.0) * f32(c.a < KEPT);
    }
    return sum.rgb / sum.a;
}

struct Slat {
    shift: f32,
    seam: f32,
};

fn slat(uv: vec2<f32>, a: f32) -> Slat {
    let x = uv.x * SLATS;
    let i = floor(x);
    let up = select(-1.0, 1.0, i32(i) % 2 == 0);
    let slam = 0.05 * (1.0 - smoothstep(0.35, 1.0, scene.what.z));
    let loose = 0.006 + 0.012 * scene.play.y * hash(vec2<f32>(i, 3.0)) + 0.006 * scene.play.z;
    let near = min(fract(x), 1.0 - fract(x)) / SLATS * scene.what.w;
    var out: Slat;
    out.shift = up * (slam + loose + 0.035 * scene.play.w) * a;
    out.seam = 1.0 - smoothstep(0.0015, 0.0045, near);
    return out;
}

// Rows of overlapping scales: xy is where in its scale a pixel is, zw which scale.
fn scale_cell(uv: vec2<f32>) -> vec4<f32> {
    let p = uv * vec2<f32>(scene.what.w, 1.0) * 9.0;
    var best = vec4<f32>(0.0, 9.0, 0.0, 0.0);
    for (var k = 1; k >= 0; k--) {
        let row = floor(p.y * 2.0) + f32(k);
        let odd = 0.5 * f32(i32(row) % 2);
        let col = floor(p.x + odd);
        let at = vec2<f32>(p.x + odd - col - 0.5, p.y - row * 0.5);
        if (length(vec2<f32>(at.x, at.y + 0.02)) < 0.56) {
            best = vec4<f32>(at, col, row);
        }
    }
    return best;
}

fn heat(uv: vec2<f32>) -> vec2<f32> {
    let p = vec2<f32>(uv.x * scene.what.w * 11.0, uv.y * 8.0 + scene.what.y * 1.9);
    return vec2<f32>(noise(p), noise(p + 31.7)) - 0.5;
}

fn near_sq() -> f32 {
    return scene.play.x * scene.play.x;
}

// Bodies move with this and their rings do not, so it stays small wherever bodies stand.
fn warp(uv: vec2<f32>, kind: i32, a: f32) -> vec2<f32> {
    let t = scene.what.y;
    let d = from_point(uv, scene.spot.xy);
    let toward = scene.spot.xy - uv;
    switch kind {
        case 1: {
            let sway = sin(uv.y * 9.0 + t * 1.3) * 0.0035 + sin(uv.y * 4.0 - t * 0.8) * 0.003;
            return uv + vec2<f32>(sway, cos(uv.x * 7.0 + t) * 0.0025) * a;
        }
        case 2: {
            return uv + heat(uv) * (0.009 + 0.012 * scene.play.y + 0.010 * scene.play.w) * a;
        }
        case 5: {
            let deep = smoothstep(0.0, 0.10, uv.y - scene.more.z);
            let sway = vec2<f32>(sin(uv.y * 30.0 + t * 2.0), cos(uv.x * scene.what.w * 17.0 + t * 1.5));
            return uv + sway * 0.0045 * deep * a;
        }
        case 41: {
            let sway = vec2<f32>(sin(uv.y * 17.0 + t * 1.4), cos(uv.x * scene.what.w * 11.0 + t * 1.1));
            return uv + sway * 0.0028 * a;
        }
        case 7: {
            return uv + vec2<f32>(0.0, slat(uv, a).shift);
        }
        case 9: {
            // The rim folds in; the middle, where the bodies are, barely moves.
            let rim = smoothstep(0.35, 1.15, length(d));
            return uv - toward * (0.05 + 0.40 * rim) * (0.55 + 0.45 * scene.play.x) * rim * a;
        }
        case 10: {
            let c = scale_cell(uv);
            return uv + c.xy * 0.018 * (1.0 - 0.8 * scene.play.y) * a / vec2<f32>(scene.what.w, 1.0);
        }
        case 11: {
            let gulp = 0.5 + 0.5 * sin(t * 3.2);
            let rim = smoothstep(0.25, 1.1, length(d));
            return uv - toward * rim * (0.05 + 0.10 * scene.play.x + 0.03 * gulp) * a;
        }
        case 12: {
            // The ground under everything shakes harder the nearer it is.
            let din = near_sq() * (1.0 + scene.play.w);
            return uv + vec2<f32>(sin(t * 47.0 + uv.y * 3.0), cos(t * 53.0 + uv.x * 3.0)) * 0.0016 * din * a;
        }
        case 14: {
            // Swells and sinks like something breathing under the picture.
            let rim = smoothstep(0.25, 1.0, length(d));
            return uv + toward * rim * (0.030 + 0.030 * sin(t * mix(1.8, 4.0, scene.play.x))) * (1.0 - 0.6 * scene.play.y) * a;
        }
        case 18: {
            let rim = smoothstep(0.30, 1.0, length(d));
            let turn = (floor(t / 2.6) % 2.0 * 2.0 - 1.0) * 0.012 * rim;
            return uv + vec2<f32>(-toward.y, toward.x) * turn * a;
        }
        default: {
            return uv;
        }
    }
}

// How dark the edges are here, 0..1. The shape of it is the move's own.
fn edges(uv: vec2<f32>, kind: i32) -> f32 {
    let t = scene.what.y;
    let d = from_point(uv, scene.spot.xy);
    let r = length(d);
    let turn = atan2(d.y, d.x);
    if (kind == KIND_THORN) {
        let k = turn * 11.0 / 6.2832 + 0.2 * sin(t * 0.7);
        let spike = pow(1.0 - abs(fract(k) - 0.5) * 2.0, 2.2);
        let uneven = 0.6 + 0.4 * hash(vec2<f32>(floor(k), 5.0));
        let hem = scene.spot.z * (2.1 - 1.0 * spike * uneven);
        return smoothstep(hem, hem + 0.16, r) * (0.55 + 0.45 * smoothstep(hem, hem + 0.5, r));
    }
    if (kind == KIND_SHADE || kind == KIND_EYES) {
        let ragged = clouds(vec2<f32>(turn * 2.2, r * 3.0 - t * 0.35)) - 0.5;
        return smoothstep(scene.spot.z, scene.spot.z + 0.42, r + ragged * 0.38);
    }
    if (kind == KIND_PREY) {
        let ragged = clouds(vec2<f32>(turn * 1.9, r * 4.0 - t * 0.6)) - 0.5;
        return smoothstep(scene.spot.z, scene.spot.z + 0.24, r + ragged * 0.14);
    }
    return smoothstep(scene.spot.z, scene.spot.z + 0.75, r);
}

// Teeth from above and below. `more.z` is how far in they reach. x: 0 clear, 1 covered;
// y: how much of that is tooth and not gum; z: shading across the tooth.
fn teeth(uv: vec2<f32>) -> vec3<f32> {
    let top = uv.y < 0.5;
    let x = uv.x * scene.what.w * 4.6 + select(0.5, 0.0, top);
    let own = 0.70 + 0.30 * hash(vec2<f32>(floor(x), f32(top)));
    let corner = 1.0 + 0.55 * pow(abs(uv.x - 0.5) * 2.0, 2.0);
    let gum = scene.more.z * 0.30 * corner;
    let long = scene.more.z * own * corner;
    let deep = select(1.0 - uv.y, uv.y, top);
    let across = (fract(x) - 0.5) * 2.0;
    // Curved sides, so it is a fang and not a zigzag.
    let half = 0.94 * pow(clamp(1.0 - (deep - gum) / max(long - gum, 0.001), 0.0, 1.0), 0.62);
    let fang = (1.0 - smoothstep(half - 0.06, half, abs(across))) * step(deep, long);
    let flesh = 1.0 - smoothstep(gum - 0.004, gum + 0.004, deep + 0.006 * sin(x * 6.2832));
    return vec3<f32>(max(fang, flesh), fang * (1.0 - flesh), across);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let raw = textureLoad(picture, vec2<i32>(in.position.xy), 0);
    if (raw.a > KEPT) {
        return vec4<f32>(raw.rgb, 1.0);
    }
    let kind = i32(scene.what.x + 0.5);
    let t = scene.what.y;
    let near = scene.play.x;
    let progress = scene.play.y;
    let kick = scene.play.z;

    // Answered: the picture is handed back from the boss outward.
    let out = length(from_point(uv, scene.more.xy));
    let back = scene.flare.w;
    let kept = select(1.0, smoothstep(back - 0.16, back, out), back > 0.0);
    let a = clamp(scene.what.z * kept, 0.0, 1.0);
    if (a < 0.002) {
        return vec4<f32>(raw.rgb, 1.0);
    }

    let d = from_point(uv, scene.spot.xy);
    let spared = scene.spot.w * (1.0 - smoothstep(scene.spot.z * 0.75, scene.spot.z * 1.5, length(d)));
    let grain = fract(52.9829 * fract(dot(in.position.xy, vec2<f32>(0.06711, 0.00584))));
    let bent = warp(uv, kind, a);
    // Past the edge there is no picture: fold back in and let it fall dark.
    let at = 1.0 - abs(1.0 - abs(bent));
    let past = length(max(max(-bent, bent - 1.0), vec2<f32>(0.0)));
    var blur = scene.lens.x * (1.0 - spared) * a;
    if (kind == KIND_WATER) {
        blur *= smoothstep(0.0, 0.05, uv.y - scene.more.z);
    }
    var c = soft_at(at, blur, scene.lens.y * (1.0 - spared) * a, raw.rgb, grain);

    if (kind == KIND_SONG) {
        let apart = vec2<f32>(0.004 + 0.012 * near + 0.004 * sin(t * 1.1), 0.003 * sin(t * 0.9)) * (1.0 - 0.8 * progress);
        let l = soft_at(at - apart * a, blur, 0.0, raw.rgb, grain);
        let r = soft_at(at + apart * a, blur, 0.0, raw.rgb, grain);
        let twice = (l * vec3<f32>(1.25, 0.95, 1.05) + r * vec3<f32>(1.0, 1.05, 1.30)) * 0.46;
        c = mix(c, max(twice, c * 0.55), a);
    }

    if (kind == KIND_ECHO) {
        // What was here a moment ago, left standing beside what is.
        let u = fract(t / 2.6);
        let slip = (0.010 + 0.014 * near + 0.010 * progress) * smoothstep(0.0, 0.86, u) * (1.0 - smoothstep(0.86, 1.0, u));
        let before = soft_at(at - vec2<f32>(slip, -slip * 0.35) * a, blur, 0.0, raw.rgb, grain);
        c = mix(c, c * 0.62 + before * vec3<f32>(0.30, 0.36, 0.56), a);
    }

    let was = luma(c);
    var saturation = scene.grade.w;
    if (kind == KIND_HUSH) {
        // A broken silence lets the colour back in for a moment, where it was broken from.
        saturation = max(saturation, kick * 0.6 * (1.0 - smoothstep(0.2, 0.9, length(d))));
        c = c * mix(1.0, 0.72 + 0.55 * smoothstep(0.02, 0.5, was), a);
    }
    c = mix(vec3<f32>(luma(c)), c, mix(1.0, saturation, a));
    c *= mix(vec3<f32>(1.0), scene.grade.rgb * mix(scene.lens.w, 1.0, spared * 0.8), a);

    let dark = edges(uv, kind) * scene.lens.z * a;

    switch kind {
        case 0: {
            c = mix(c, vec3<f32>(0.010, 0.018, 0.006), dark);
        }
        case 1: {
            c = mix(c, c * 0.35 + vec3<f32>(0.075, 0.040, 0.085), dark);
        }
        case 2: {
            let lick = clouds(vec2<f32>(uv.x * scene.what.w * 5.0, uv.y * 4.0 + t * 1.2));
            let fed = max(progress, scene.play.w);
            let rise = dark * 0.60 + smoothstep(0.45, 1.05, uv.y) * 0.35 * a;
            let ember = smoothstep(0.42 - 0.12 * fed, 0.95, rise + (lick - 0.35) * 0.9);
            c = mix(c, c * 0.40, dark * 0.8) + mix(vec3<f32>(0.60, 0.09, 0.010), vec3<f32>(1.10, 0.42, 0.06), ember) * ember * (0.40 + 0.60 * fed) * a;
        }
        case 4: {
            c = mix(c, vec3<f32>(0.010, 0.014, 0.024), dark);
            let top = 1.0 - (0.16 + 0.44 * near * (1.0 - 0.6 * progress) + 0.35 * scene.play.w);
            let mist = clouds(vec2<f32>(uv.x * scene.what.w * 2.6 + t * 0.10, uv.y * 4.5 - t * 0.16));
            let lies = smoothstep(top - 0.10, 1.05, uv.y + (mist - 0.5) * 0.35) * (0.35 + 0.65 * mist);
            c = mix(c, vec3<f32>(0.13, 0.20, 0.21), lies * 0.80 * a);
        }
        case 5: {
            let line = scene.more.z + (sin(uv.x * scene.what.w * 7.0 + t * 1.7) * 0.006 + sin(uv.x * scene.what.w * 15.0 - t * 2.3) * 0.0025);
            let under = smoothstep(-0.0015, 0.0015, uv.y - line);
            let deep = clamp((uv.y - line) * 1.6, 0.0, 1.0);
            let q = vec2<f32>(uv.x * scene.what.w, uv.y) * 8.0;
            let web = abs(noise(q + t * 0.45) - noise(q * 1.1 - t * 0.38 + 9.0));
            let caustic = pow(1.0 - clamp(web * 2.6, 0.0, 1.0), 5.0) * (1.0 - deep * 0.7);
            let wet = c * vec3<f32>(0.34, 0.80, 0.86) + vec3<f32>(0.004, 0.040, 0.050) + vec3<f32>(0.05, 0.15, 0.15) * caustic;
            c = mix(c, mix(wet, vec3<f32>(0.004, 0.030, 0.045), deep * 0.45), under * a);
            let foam = 1.0 - smoothstep(0.0, 0.0045, abs(uv.y - line));
            c += vec3<f32>(0.30, 0.46, 0.46) * foam * a;
            c = mix(c, c * 0.35, dark);
        }
        case 41: {
            // The surface is far overhead, and what comes through it goes out with their breath.
            let x = (uv.x - 0.5) * scene.what.w;
            let fan = x / (0.55 + uv.y * 0.9);
            let shaft = smoothstep(0.52, 0.86, noise(vec2<f32>(fan * 7.0 + t * 0.10, t * 0.16)) * 0.65 + noise(vec2<f32>(fan * 17.0 - t * 0.13, 4.0)) * 0.35);
            c += vec3<f32>(0.05, 0.20, 0.22) * shaft * pow(1.0 - uv.y * 0.85, 2.0) * (1.0 - 0.75 * near) * a;
            let q = vec2<f32>(x, uv.y * 1.9) * 12.0;
            let web = abs(noise(q + t * 0.40) - noise(q * 1.1 - t * 0.34 + 9.0));
            c += vec3<f32>(0.015, 0.060, 0.062) * pow(1.0 - clamp(web * 2.2, 0.0, 1.0), 6.0) * smoothstep(0.25, 0.75, uv.y) * (1.0 - 0.6 * near) * a;
            // Silt, hanging.
            let cell = vec2<f32>(x, uv.y - t * 0.006) * 26.0;
            let at = fract(cell) - vec2<f32>(0.2) - 0.6 * vec2<f32>(hash(floor(cell)), hash(floor(cell) + 31.0));
            c += vec3<f32>(0.10, 0.20, 0.18) * (1.0 - smoothstep(0.02, 0.07, length(at))) * step(0.72, hash(floor(cell) + 7.0)) * a;
            c = mix(c, vec3<f32>(0.002, 0.016, 0.034), dark);
        }
        case 6, 30, 31: {
            c = mix(c, vec3<f32>(0.007, 0.004, 0.014), dark);
        }
        case 7: {
            let s = slat(uv, a);
            c *= 1.0 - s.seam * 0.85 * a;
            let sheen = fract(uv.x * SLATS);
            c *= 1.0 + (sheen - 0.5) * 0.35 * a;
            c = mix(c, c * 0.25, dark);
        }
        case 8: {
            c = mix(c, vec3<f32>(0.035, 0.003, 0.004), dark);
            let bite = teeth(uv);
            let bone = vec3<f32>(0.34, 0.29, 0.20) * (0.30 + 0.70 * smoothstep(-1.0, 0.5, -bite.z));
            let blood = mix(bone, vec3<f32>(0.30, 0.015, 0.010), scene.play.w * 0.75);
            c = mix(c, mix(vec3<f32>(0.022, 0.003, 0.004), blood, bite.y), bite.x * a);
        }
        case 9: {
            // Pleated like its own line, with the light it is keeping in showing at the middle.
            let pleat = smoothstep(0.0, 1.0, fract(uv.x * 9.0));
            let rim = smoothstep(0.30, 1.0, length(d));
            c *= 1.0 - (0.22 + 0.60 * rim) * pleat * a;
            c *= 1.0 - smoothstep(0.0, 0.06, past) * a;
            c = mix(c, vec3<f32>(0.006, 0.009, 0.014), dark);
            let shows = pow(near, 1.7) * exp(-length(d) * 4.2);
            c += vec3<f32>(0.16, 0.42, 0.62) * shows * a;
        }
        case 10: {
            let cell = scale_cell(uv);
            let rim = smoothstep(0.36, 0.55, length(vec2<f32>(cell.x, cell.y + 0.02)));
            let fallen = f32(hash(cell.zw + 1.3) < progress * 0.85);
            let shut = a * (1.0 - fallen) * mix(0.60, 1.0, smoothstep(0.15, 0.7, length(d)));
            c *= 1.0 - (0.88 * rim + 0.38 * smoothstep(-0.2, 0.45, -cell.y)) * shut;
            c += vec3<f32>(0.060, 0.042, 0.026) * smoothstep(0.30, 0.42, cell.y + 0.12) * (1.0 - rim) * shut;
            let hot = clamp(near * near * 0.35 + scene.play.w, 0.0, 1.0);
            c += vec3<f32>(0.70, 0.22, 0.04) * rim * hot * shut;
            c = mix(c, vec3<f32>(0.020, 0.008, 0.004), dark);
        }
        case 11: {
            c = mix(c, vec3<f32>(0.022, 0.012, 0.008), dark);
        }
        case 12: {
            c = mix(c, vec3<f32>(0.010, 0.010, 0.014), dark);
            // The head lamp, low down and off to one side, sweeping in.
            let lamp = from_point(uv, vec2<f32>(mix(-0.25, 0.10, near), 0.62));
            let cone = exp(-abs(lamp.y + lamp.x * 0.05) * mix(16.0, 6.0, near)) * smoothstep(-0.05, 0.4, lamp.x) * exp(-max(lamp.x, 0.0) * 1.1);
            c += vec3<f32>(0.42, 0.33, 0.19) * cone * (0.15 + 0.85 * near) * a;
        }
        case 13: {
            // Two great wheels bite in from the corners, a tooth at a time.
            let beat = t * mix(0.8, 1.5, near) * (1.0 - 0.6 * progress);
            let tick = (floor(beat) + smoothstep(0.0, 0.25, fract(beat))) * 0.13;
            c = mix(c, vec3<f32>(0.022, 0.013, 0.005), dark);
            for (var k = 0; k < 2; k++) {
                let side = f32(k) * 2.0 - 1.0;
                let q = from_point(uv, vec2<f32>(0.5 + side * 0.56, 0.5 - side * 0.52));
                let r = length(q);
                let reach = 0.36 + scene.more.z;
                let cut = fract((atan2(q.y, q.x) + side * tick) / 6.2832 * 22.0);
                let tooth = reach + 0.045 * (smoothstep(0.18, 0.30, cut) - smoothstep(0.70, 0.82, cut));
                let in_wheel = 1.0 - smoothstep(tooth - 0.004, tooth, r);
                let lip = in_wheel * smoothstep(tooth - 0.022, tooth - 0.010, r);
                let spokes = step(0.5, fract((atan2(q.y, q.x) + side * tick) / 6.2832 * 6.0));
                let brass = vec3<f32>(0.15, 0.092, 0.034) * (0.55 + 0.45 * spokes) + vec3<f32>(0.34, 0.21, 0.07) * lip;
                c = mix(c, brass, in_wheel * 0.94 * a);
            }
        }
        case 14: {
            let turn = atan2(d.y, d.x);
            let vine = abs(noise(vec2<f32>(turn * 5.0, length(d) * 5.0 - t * 0.10)) - 0.5);
            c = mix(c, vec3<f32>(0.012, 0.030, 0.008), dark);
            c += vec3<f32>(0.07, 0.20, 0.035) * (1.0 - smoothstep(0.015, 0.06, vine)) * dark * (1.0 - 0.7 * progress) * (0.7 + 0.3 * sin(t * 2.4));
        }
        case 15: {
            c = mix(c, c * 0.5 + vec3<f32>(0.060, 0.034, 0.052), dark);
            // Three sheets of it, falling at different depths.
            for (var k = 0; k < 3; k++) {
                let deep = 9.0 + f32(k) * 7.0;
                let q = vec2<f32>(uv.x * scene.what.w + sin(t * 0.5 + f32(k)) * 0.05, uv.y - t * (0.055 + 0.02 * f32(k))) * deep;
                let id = floor(q);
                let mote = length(fract(q) - 0.5 - (vec2<f32>(hash(id), hash(id + 4.7)) - 0.5) * 0.6);
                let shows = step(0.55, hash(id + 9.1)) * (1.0 - smoothstep(0.05, 0.16, mote));
                c += vec3<f32>(0.24, 0.11, 0.19) * shows * (0.4 + 0.6 * near) * (1.0 - 0.6 * progress) * a;
            }
        }
        case 16: {
            // Drapes down both sides, drawn in as he waits.
            let side = min(uv.x, 1.0 - uv.x) * scene.what.w;
            let hang = 0.17 + 0.10 * near + 0.018 * sin(uv.y * 5.0 + 1.0) + 0.30 * pow(max(0.5 - uv.y, 0.0), 2.0);
            let folds = 0.55 + 0.45 * sin(side * 95.0 + sin(uv.y * 6.0) * 0.8);
            let drape = 1.0 - smoothstep(hang - 0.004, hang + 0.004, side);
            c = mix(c, c * vec3<f32>(0.30, 0.16, 0.14), dark);
            let hem = smoothstep(hang - 0.020, hang - 0.012, side) * drape;
            c = mix(c, vec3<f32>(0.120, 0.010, 0.018) * folds + vec3<f32>(0.26, 0.17, 0.05) * hem, drape * 0.96 * a);
        }
        case 17: {
            c = mix(c, vec3<f32>(0.030, 0.003, 0.007), dark);
        }
        case 18: {
            c = mix(c, vec3<f32>(0.006, 0.007, 0.018), dark);
            // The rings of the place itself, which stay where they are whatever the picture does.
            let r = length(d);
            for (var k = 0; k < 3; k++) {
                let at_r = 0.52 + f32(k) * 0.15;
                let broken = step(0.30, hash(vec2<f32>(floor((atan2(d.y, d.x) + f32(k)) * 3.2), f32(k))));
                let band = 1.0 - smoothstep(0.0022, 0.0052, abs(r - at_r));
                c += vec3<f32>(0.30, 0.21, 0.075) * band * broken * (0.5 + 0.5 * near) * a;
            }
        }
        default: {
            c = mix(c, c * 0.18, dark);
        }
    }

    // Missed: one swell of the move's own colour out of the boss, never a white frame.
    c += scene.flare.rgb * exp(-out * 1.6) * a;
    if (back > 0.0) {
        let lip = 1.0 - smoothstep(0.0, 0.035, abs(out - back + 0.05));
        c += vec3<f32>(0.22, 0.24, 0.22) * lip * scene.what.z;
    }
    return vec4<f32>(max(c, vec3<f32>(0.0)), 1.0);
}

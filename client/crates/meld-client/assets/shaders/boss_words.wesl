// Paints every quad `boss_words.rs` places. KIND (one uniform per mesh) says what a letter is
// made of; PART (per quad) says what the quad is. Both lists are held against Rust by test.
//
// ⚠️ PREMULTIPLIED: `rgb` is added and `a` is how much of the arena behind is taken away.

struct Words {
    // x = kind, y = seconds, z = the waterline in px, w = cap height in px.
    a: vec4<f32>,
    // xy = the view in px, z = how hard it burns, w = time left 1..0.
    b: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> words: Words;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var glyphs: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var glyphs_sampler: sampler;
// The boss's sprite (for its cloak of fire) or the held hero's, on whatever frame it is on.
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var body: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var body_sampler: sampler;

const KIND_THORN:  f32 = 0.0;
const KIND_SONG:   f32 = 1.0;
const KIND_FIRE:   f32 = 2.0;
const KIND_HUSH:   f32 = 3.0;
const KIND_GRAVE:  f32 = 4.0;
const KIND_WATER:  f32 = 5.0;
const KIND_SHADE:  f32 = 6.0;
const KIND_PLATE:  f32 = 7.0;
const KIND_JAW:    f32 = 8.0;
const KIND_FOLD:   f32 = 9.0;
const KIND_SCALE:  f32 = 10.0;
const KIND_BREATH: f32 = 11.0;
const KIND_SIGNAL: f32 = 12.0;
const KIND_COG:    f32 = 13.0;
const KIND_POD:    f32 = 14.0;
const KIND_SPORE:  f32 = 15.0;
const KIND_FEAST:  f32 = 16.0;
const KIND_SEAT:   f32 = 17.0;
const KIND_ECHO:   f32 = 18.0;
const KIND_CRAWL:  f32 = 19.0;
const KIND_GATHER: f32 = 20.0;
const KIND_CHASE:  f32 = 21.0;
const KIND_CHAIN:  f32 = 22.0;
const KIND_WINGS:  f32 = 23.0;
const KIND_HAUNT:  f32 = 24.0;
const KIND_BURROW: f32 = 25.0;
const KIND_EYES:   f32 = 30.0;
const KIND_PREY:   f32 = 31.0;
const KIND_KNEEL:  f32 = 26.0;
const KIND_BOWL:   f32 = 27.0;
const KIND_POLE:   f32 = 28.0;
const KIND_SPIKE:  f32 = 29.0;
const KIND_REACH:  f32 = 32.0;
const KIND_DUET:   f32 = 33.0;
const KIND_VERSE:  f32 = 34.0;
const KIND_PASSED: f32 = 35.0;
const KIND_BOTH:   f32 = 36.0;
const KIND_UNDER:  f32 = 37.0;
const KIND_DROWNED: f32 = 40.0;
const KIND_SUNK: f32 = 41.0;
const KIND_COLD:   f32 = 45.0;
const KIND_VAT:    f32 = 46.0;
const KIND_SEED:   f32 = 47.0;
const KIND_UNDYING: f32 = 48.0;
const KIND_DISHES: f32 = 49.0;
const KIND_MIMIC:  f32 = 50.0;
const KIND_BILL:   f32 = 51.0;
const KIND_LATE:   f32 = 52.0;
const KIND_ROUND:  f32 = 53.0;

const PART_NONE:   f32 = 0.0;
const PART_HALO:   f32 = 1.0;
const PART_FACE:   f32 = 2.0;
const PART_PLAIN:  f32 = 3.0;
const PART_GHOST:  f32 = 4.0;
const PART_FLAME:  f32 = 5.0;
const PART_BODY:   f32 = 6.0;
const PART_STRIP:  f32 = 7.0;
const PART_COVER:  f32 = 8.0;
const PART_DARK:   f32 = 9.0;
const PART_POOL:   f32 = 10.0;
const PART_BUBBLE: f32 = 11.0;
const PART_PLATE:  f32 = 12.0;
const PART_TOOTH:  f32 = 13.0;
const PART_SCALE:  f32 = 14.0;
const PART_SPARK:  f32 = 15.0;
const PART_TEAR:   f32 = 16.0;
const PART_THORN:  f32 = 17.0;
const PART_NOTE:   f32 = 18.0;
const PART_GLOW:   f32 = 19.0;
const PART_RING:   f32 = 20.0;
const PART_HELD:   f32 = 21.0;
const PART_LINK:   f32 = 22.0;
const PART_FEATHER: f32 = 23.0;
const PART_SOIL:   f32 = 24.0;
const PART_EYE:    f32 = 30.0;
const PART_BOWL:   f32 = 25.0;

// Over 1.0, or the tonemapper files the letters down to grey.
const SHOUT: f32 = 1.9;

const COLS: f32 = 12.0;
const ROWS: f32 = 8.0;
// Atlas distance spread either side of an outline, over cap height, both in texels.
const SPREAD: f32 = 28.0 / 60.0;

struct In {
    @location(0) position: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) at: vec2<f32>,
    @location(4) tag: vec4<f32>,
    @location(5) color: vec4<f32>,
};

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) at: vec2<f32>,
    @location(2) tag: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) px: vec2<f32>,
};

@vertex
fn vertex(v: In) -> Out {
    var o: Out;
    let p = v.position.xy / words.b.xy;
    // Quads are placed in pixels, over the arena and under the UI.
    o.clip = vec4<f32>(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.5, 1.0);
    o.uv = v.uv;
    o.at = v.at;
    o.tag = v.tag;
    o.color = v.color;
    o.px = v.position.xy;
    return o;
}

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
    return noise(p) * 0.55 + noise(p * 2.03 + 1.7) * 0.3 + noise(p * 4.1 + 9.2) * 0.15;
}

// Signed distance in cap heights, positive inside. Thickened: the bundled face is a Regular.
fn edge(uv: vec2<f32>) -> f32 {
    return (textureSampleLevel(glyphs, glyphs_sampler, uv, 0.0).r - 0.5) * 2.0 * (SPREAD * 0.5) + 0.03;
}

fn cell_uv(cell: f32, at: vec2<f32>) -> vec2<f32> {
    let c = vec2<f32>(cell % COLS, floor(cell / COLS));
    return (c + clamp(at, vec2<f32>(0.03), vec2<f32>(0.97))) / vec2<f32>(COLS, ROWS);
}

fn over(top: vec4<f32>, under: vec4<f32>) -> vec4<f32> {
    return top + under * (1.0 - top.a);
}

fn solid(rgb: vec3<f32>, a: f32) -> vec4<f32> {
    return vec4<f32>(rgb * a, a);
}

fn flame(heat: f32) -> vec4<f32> {
    let h = clamp(heat, 0.0, 1.0);
    var rgb = mix(vec3<f32>(0.55, 0.06, 0.02), vec3<f32>(2.2, 0.46, 0.05), smoothstep(0.05, 0.5, h));
    rgb = mix(rgb, vec3<f32>(2.9, 1.35, 0.28), smoothstep(0.55, 1.0, h));
    return vec4<f32>(rgb * h, h * 0.55);
}

fn bevel(d: f32, dx: f32, dy: f32, width: f32) -> f32 {
    let n = vec2<f32>(dx, dy) / max(length(vec2<f32>(dx, dy)), 1e-5);
    return dot(n, vec2<f32>(0.5, 0.86)) * (1.0 - smoothstep(0.0, width, d));
}

struct Skin {
    rgb: vec3<f32>,
    rim: vec3<f32>,
};

// Something green in another stuff; white leaves it as it grew.
fn made_of(live: vec3<f32>, stuff: vec3<f32>) -> vec3<f32> {
    let other = smoothstep(0.02, 0.10, distance(stuff, vec3<f32>(1.0)));
    return mix(live, vec3<f32>(dot(live, vec3<f32>(0.3, 0.6, 0.1))) * stuff, other);
}

// `v` and `w` are the letter's own two numbers.
fn skin(kind: f32, in: Out, d: f32, slope: f32) -> Skin {
    var s: Skin;
    s.rim = vec3<f32>(0.02, 0.02, 0.03);
    let v = in.tag.y;
    let w = in.tag.z;
    let t = words.a.y;
    let p = in.px / words.a.w;
    let grain = fbm(p * 5.0 + in.tag.w * 7.0);
    if (kind == KIND_THORN) {
        let live = mix(vec3<f32>(0.98, 1.0, 0.80), vec3<f32>(0.58, 0.80, 0.32), smoothstep(0.40, 0.80, in.at.y + grain * 0.3));
        s.rgb = mix(made_of(live, in.color.rgb), vec3<f32>(0.42, 0.29, 0.17) * (0.7 + grain * 0.6), v) * (1.0 + slope * 0.5);
        s.rgb = mix(s.rgb, vec3<f32>(1.0, 0.24, 0.14), w);
        s.rim = vec3<f32>(0.05, 0.07, 0.02);
    } else if (kind == KIND_SONG) {
        let ink = vec3<f32>(0.90, 0.88, 0.96) * (1.0 + slope * 0.25);
        s.rgb = mix(ink, vec3<f32>(2.0, 1.45, 0.55), v);
        s.rgb = mix(s.rgb, vec3<f32>(0.34, 0.34, 0.42), w);
        s.rim = vec3<f32>(0.10, 0.06, 0.16);
    } else if (kind == KIND_FIRE) {
        let hot = mix(vec3<f32>(1.9, 0.50, 0.08), vec3<f32>(2.6, 1.7, 0.6), smoothstep(0.25, 0.8, in.at.y + grain * 0.35 - 0.1));
        let coal = vec3<f32>(0.10, 0.07, 0.06) + vec3<f32>(1.6, 0.30, 0.04) * smoothstep(0.62, 0.85, grain + 0.12 * sin(t * 3.0 + in.tag.w));
        s.rgb = mix(hot, coal, v);
        s.rim = mix(vec3<f32>(0.35, 0.05, 0.01), vec3<f32>(0.03, 0.02, 0.02), v);
    } else if (kind == KIND_HUSH) {
        s.rgb = mix(vec3<f32>(0.86, 0.84, 0.92), vec3<f32>(2.4, 2.2, 2.9), v) * (1.0 + slope * 0.3);
        s.rim = vec3<f32>(0.06, 0.04, 0.12);
    } else if (kind == KIND_GRAVE) {
        s.rgb = vec3<f32>(0.66, 0.68, 0.74) * (0.62 + grain * 0.62) * (1.0 + slope * 0.7);
        let c = abs(noise(p * 3.1 + in.tag.w * 3.0) - 0.5) + abs(noise(p * 6.3 + 4.0) - 0.5) * 0.25;
        let split = 1.0 - smoothstep(0.02, 0.05, c - v * 0.05);
        s.rgb = mix(s.rgb, vec3<f32>(0.03, 0.05, 0.05), split * step(0.02, v));
        s.rim = vec3<f32>(0.03, 0.04, 0.06);
    } else if (kind == KIND_WATER) {
        s.rgb = vec3<f32>(0.90, 0.95, 0.94) * (1.0 + slope * 0.35);
        s.rim = vec3<f32>(0.02, 0.07, 0.09);
    } else if (kind == KIND_SHADE) {
        let full = vec3<f32>(0.92, 0.88, 1.0) * (1.0 + slope * 0.4);
        let inside = smoothstep(0.03, 0.055, d);
        s.rgb = mix(full, mix(full, vec3<f32>(0.10, 0.06, 0.20), inside), v);
        s.rgb = mix(s.rgb, vec3<f32>(0.05, 0.02, 0.10), w);
        s.rim = vec3<f32>(0.10, 0.03, 0.22);
    } else if (kind == KIND_PLATE) {
        let steel = vec3<f32>(0.90, 0.90, 0.94) * (0.86 + grain * 0.24) * (1.0 + slope * 0.7);
        let bare = vec3<f32>(2.2, 0.85, 0.22) * (0.8 + 0.3 * grain);
        s.rgb = mix(bare, steel, v);
        s.rim = mix(vec3<f32>(0.30, 0.05, 0.01), vec3<f32>(0.05, 0.04, 0.04), v);
        s.rgb = mix(s.rgb, vec3<f32>(0.012, 0.004, 0.004), w);
        s.rim = mix(s.rim, vec3<f32>(2.4, 0.42, 0.06), w);
    } else if (kind == KIND_DUET) {
        let ink = vec3<f32>(1.10, 0.74, 0.92) * (1.0 + slope * 0.25);
        s.rgb = mix(ink, vec3<f32>(2.0, 1.45, 0.55), v);
        s.rgb = mix(s.rgb, vec3<f32>(0.34, 0.34, 0.42), w);
        s.rim = vec3<f32>(0.16, 0.04, 0.12);
    } else if (kind == KIND_VERSE) {
        s.rgb = mix(vec3<f32>(0.62, 0.62, 0.74), vec3<f32>(2.1, 2.0, 2.2), v) * (1.0 + slope * 0.25);
        s.rgb = mix(s.rgb, vec3<f32>(0.30, 0.30, 0.38), w);
        s.rim = mix(vec3<f32>(0.08, 0.07, 0.14), vec3<f32>(0.42, 0.30, 0.10), v);
    } else if (kind == KIND_UNDER) {
        s.rgb = mix(vec3<f32>(0.62, 0.54, 0.50), vec3<f32>(2.5, 0.95, 0.20), v) * (1.0 + slope * 0.35);
        s.rim = mix(vec3<f32>(0.07, 0.05, 0.05), vec3<f32>(0.20, 0.04, 0.01), v);
    } else if (kind == KIND_COLD) {
        let iron = vec3<f32>(0.66, 0.72, 0.82) * (0.80 + grain * 0.30) * (1.0 + slope * 0.6);
        s.rgb = mix(iron, vec3<f32>(0.24, 0.27, 0.33) * (0.8 + grain * 0.4), w);
        s.rgb = mix(s.rgb, vec3<f32>(1.9, 2.7, 3.1), v);
        s.rim = mix(vec3<f32>(0.02, 0.03, 0.05), vec3<f32>(0.05, 0.22, 0.40), v);
    } else if (kind == KIND_DISHES) {
        let crust = mix(vec3<f32>(1.75, 1.32, 0.66), vec3<f32>(0.98, 0.48, 0.14), smoothstep(0.30, 0.90, in.at.y + grain * 0.35));
        let fat = vec3<f32>(0.62, 0.66, 0.70) * (0.72 + grain * 0.5);
        s.rgb = mix(crust, fat, v) * (1.0 + slope * 0.7);
        s.rgb = mix(s.rgb, vec3<f32>(1.9, 0.24, 0.16), w);
        s.rim = mix(vec3<f32>(0.20, 0.07, 0.02), vec3<f32>(0.05, 0.06, 0.09), v);
    } else if (kind == KIND_MIMIC) {
        let glass = mix(vec3<f32>(0.96, 1.04, 1.20), vec3<f32>(0.42, 0.52, 0.72), smoothstep(0.35, 0.60, in.at.y + sin(p.x * 5.0) * 0.06));
        s.rgb = mix(glass, vec3<f32>(2.1, 1.55, 0.62), v) * (1.0 + slope * 0.8);
        s.rgb = mix(s.rgb, vec3<f32>(1.8, 0.30, 0.28), w);
        s.rim = vec3<f32>(0.05, 0.06, 0.13);
    } else if (kind == KIND_BILL) {
        let ink = vec3<f32>(0.12, 0.045, 0.035) * (0.8 + grain * 0.5);
        s.rgb = mix(vec3<f32>(1.15, 1.02, 0.76) * (1.0 + slope * 0.3), ink, v);
        s.rgb = mix(s.rgb, vec3<f32>(2.0, 0.22, 0.18), w);
        s.rim = mix(vec3<f32>(0.14, 0.06, 0.03), vec3<f32>(0.55, 0.42, 0.28), v);
    } else if (kind == KIND_LATE) {
        let level = v * 1.1 - 0.05 + sin(p.x * 9.0) * 0.025;
        let full = smoothstep(level - 0.02, level + 0.02, in.at.y);
        let sand = mix(vec3<f32>(1.80, 1.28, 0.52), vec3<f32>(1.05, 0.62, 0.20), smoothstep(0.1, 1.0, in.at.y)) * (0.75 + grain * 0.6);
        let glass = vec3<f32>(0.34, 0.42, 0.54) * (1.0 + slope * 1.1);
        s.rgb = mix(glass, sand, full) + vec3<f32>(1.1, 0.8, 0.35) * (1.0 - smoothstep(0.0, 0.05, abs(in.at.y - level))) * v;
        s.rgb = mix(s.rgb, vec3<f32>(1.15, 0.72, 0.28) * (0.6 + grain * 0.9), w);
        s.rim = vec3<f32>(0.11, 0.06, 0.03);
    } else if (kind == KIND_ROUND) {
        let face = mix(vec3<f32>(0.62, 0.78, 1.30), vec3<f32>(1.75, 1.30, 0.56), v);
        s.rgb = face * (0.78 + 0.5 * smoothstep(0.75, 0.15, in.at.y)) * (1.0 + slope * 0.8) * (1.0 + in.tag.w * 0.6);
        s.rgb = mix(s.rgb, vec3<f32>(0.60, 0.95, 2.1), w);
        s.rim = mix(vec3<f32>(0.03, 0.05, 0.16), vec3<f32>(0.16, 0.08, 0.02), v);
    } else if (kind == KIND_VAT) {
        let bark = mix(vec3<f32>(1.02, 0.86, 0.52), vec3<f32>(0.56, 0.72, 0.24), smoothstep(0.40, 0.85, in.at.y + grain * 0.3));
        s.rgb = mix(bark, vec3<f32>(0.40, 0.27, 0.20) * (0.7 + grain * 0.6), v) * (1.0 + slope * 0.6);
        s.rgb = mix(s.rgb, vec3<f32>(1.5, 2.2, 0.7), w);
        s.rim = vec3<f32>(0.07, 0.06, 0.02);
    } else if (kind == KIND_SEED || kind == KIND_UNDYING) {
        let stone = vec3<f32>(0.80, 0.84, 0.82) * (0.82 + grain * 0.28);
        let petal = mix(vec3<f32>(1.9, 0.95, 1.35), vec3<f32>(1.25, 0.34, 0.72), smoothstep(0.25, 0.85, in.at.y + grain * 0.25));
        s.rgb = mix(stone, petal, v) * (1.0 + slope * 0.5);
        s.rgb = mix(s.rgb, vec3<f32>(0.52, 0.44, 0.34) * (0.7 + grain * 0.5), w);
        s.rim = mix(vec3<f32>(0.04, 0.06, 0.05), vec3<f32>(0.16, 0.03, 0.09), v);
    } else if (kind == KIND_PASSED) {
        let ember = mix(vec3<f32>(0.62, 0.26, 0.14), vec3<f32>(2.3, 0.95, 0.24), v) * (1.0 + slope * 0.25);
        s.rgb = mix(ember, vec3<f32>(0.30, 0.29, 0.30), w);
        s.rim = vec3<f32>(0.13, 0.03, 0.02);
    } else if (kind == KIND_BOTH) {
        // v is the hero's fire in it, w his own.
        let theirs = mix(vec3<f32>(0.60, 0.30, 0.20), vec3<f32>(2.3, 1.05, 0.26), v);
        s.rgb = mix(theirs, vec3<f32>(0.34, 1.35, 2.20), w) * (1.0 + slope * 0.25);
        s.rim = mix(vec3<f32>(0.14, 0.03, 0.02), vec3<f32>(0.02, 0.05, 0.20), w);
    } else if (kind == KIND_REACH) {
        let rust = mix(vec3<f32>(0.34, 0.22, 0.17), vec3<f32>(0.62, 0.32, 0.16), smoothstep(0.35, 0.75, grain)) * (1.0 + slope * 0.6);
        s.rgb = mix(rust, vec3<f32>(2.5, 0.95, 0.24) * (0.75 + 0.35 * grain), v * smoothstep(0.02, 0.07, d));
        s.rgb = mix(s.rgb, vec3<f32>(0.16, 0.15, 0.15), w);
        s.rim = mix(vec3<f32>(0.05, 0.02, 0.02), vec3<f32>(0.30, 0.06, 0.01), v);
    } else if (kind == KIND_JAW) {
        s.rgb = vec3<f32>(0.96, 0.92, 0.80) * (0.84 + grain * 0.28) * (1.0 + slope * 0.45);
        s.rgb = mix(s.rgb, vec3<f32>(1.3, 0.16, 0.10), v * smoothstep(0.35, 0.8, grain + v * 0.3));
        s.rim = vec3<f32>(0.12, 0.02, 0.03);
    } else if (kind == KIND_FOLD) {
        s.rgb = vec3<f32>(0.62, 0.70, 0.80) * (0.72 + grain * 0.45) * w * (1.0 + slope * 0.5);
        s.rgb = mix(s.rgb, vec3<f32>(1.0, 1.35, 1.6), v * v * 0.6);
        let c = abs(noise(p * 3.6 + in.tag.w * 5.0) - 0.5) + abs(noise(p * 7.0) - 0.5) * 0.3;
        let split = 1.0 - smoothstep(0.0, 0.045, c - v * 0.06);
        s.rgb = mix(s.rgb, vec3<f32>(1.6, 2.6, 3.0), split * smoothstep(0.03, 0.2, v));
        s.rim = vec3<f32>(0.03, 0.05, 0.09);
    } else if (kind == KIND_SCALE) {
        let bright = vec3<f32>(1.0, 0.82, 0.62) * (1.0 + slope * 0.5);
        s.rgb = mix(bright, vec3<f32>(2.5, 0.75, 0.24) * (0.8 + 0.3 * grain), v);
        s.rgb = mix(s.rgb, vec3<f32>(0.012, 0.004, 0.004), w);
        s.rim = mix(vec3<f32>(0.10, 0.02, 0.02), vec3<f32>(0.35, 0.05, 0.01), w);
    } else if (kind == KIND_SIGNAL) {
        s.rgb = vec3<f32>(0.80, 0.82, 0.90) * (0.84 + grain * 0.28) * (1.0 + slope * 0.6);
        s.rgb = mix(s.rgb, vec3<f32>(2.7, 2.1, 1.2), v);
        s.rim = mix(vec3<f32>(0.03, 0.03, 0.05), vec3<f32>(0.40, 0.16, 0.03), v);
    } else if (kind == KIND_COG) {
        let brass = mix(vec3<f32>(1.15, 0.78, 0.32), vec3<f32>(0.62, 0.36, 0.13), smoothstep(0.35, 0.80, in.at.y + grain * 0.25)) * (1.0 + slope * 0.8);
        s.rgb = mix(brass, vec3<f32>(2.7, 1.8, 0.7), v);
        s.rgb = mix(s.rgb, vec3<f32>(0.36, 0.34, 0.30) * (0.7 + grain * 0.5), w);
        s.rim = vec3<f32>(0.09, 0.045, 0.015);
    } else if (kind == KIND_POD) {
        let vein = 1.0 - smoothstep(0.03, 0.09, abs(noise(p * 2.7 + in.tag.w * 4.0) - 0.5));
        let ripe = mix(vec3<f32>(0.62, 1.05, 0.36), vec3<f32>(1.35, 0.62, 0.66), smoothstep(0.35, 0.85, in.at.y + grain * 0.2) * w);
        s.rgb = mix(ripe, vec3<f32>(1.7, 1.9, 0.8), vein * 0.55 * w) * (1.0 + slope * 0.6);
        s.rgb = mix(s.rgb, vec3<f32>(0.34, 0.25, 0.16) * (0.6 + grain * 0.7), v);
        s.rim = mix(vec3<f32>(0.05, 0.10, 0.03), vec3<f32>(0.05, 0.03, 0.02), v);
    } else if (kind == KIND_SPORE) {
        let fur = smoothstep(0.42, 0.62, noise(p * 9.0 + in.tag.w * 9.0));
        s.rgb = mix(vec3<f32>(0.90, 0.88, 0.86), vec3<f32>(1.75, 0.72, 1.20), v) * (0.72 + 0.42 * fur) * (1.0 + slope * 0.3);
        s.rgb = mix(s.rgb, vec3<f32>(0.40, 0.38, 0.36), w);
        s.rim = vec3<f32>(0.14, 0.05, 0.10);
    } else if (kind == KIND_FEAST) {
        s.rgb = mix(vec3<f32>(1.20, 1.02, 0.72), vec3<f32>(1.05, 0.70, 0.30), smoothstep(0.45, 0.9, in.at.y)) * (1.0 + slope * 0.7);
        s.rgb = mix(s.rgb, vec3<f32>(1.9, 0.24, 0.16), v);
        s.rim = vec3<f32>(0.16, 0.03, 0.03);
    } else if (kind == KIND_SEAT) {
        s.rgb = vec3<f32>(1.75, 1.22, 0.46) * (0.84 + grain * 0.26) * (1.0 + slope * 0.8);
        s.rgb = mix(s.rgb, vec3<f32>(2.3, 0.34, 0.22), v);
        s.rim = vec3<f32>(0.14, 0.01, 0.03);
    } else if (kind == KIND_ECHO) {
        s.rgb = mix(vec3<f32>(0.86, 0.94, 1.25), vec3<f32>(1.5, 1.12, 0.5), smoothstep(0.50, 0.95, in.at.y)) * (1.0 + slope * 0.4);
        s.rgb = mix(s.rgb, vec3<f32>(2.3, 2.4, 2.9), v);
        s.rgb = mix(s.rgb, vec3<f32>(1.05, 1.10, 1.25), w);
        s.rim = vec3<f32>(0.03, 0.03, 0.10);
    } else if (kind == KIND_CHASE) {
        let fur = smoothstep(0.40, 0.66, noise(p * 11.0 + in.tag.w * 9.0));
        s.rgb = vec3<f32>(1.12, 1.06, 1.02) * (0.82 + 0.26 * fur) * (1.0 + slope * 0.4);
        s.rgb = mix(s.rgb, vec3<f32>(2.0, 0.42, 0.46) * (0.8 + 0.3 * fur), v);
        s.rgb = mix(s.rgb, vec3<f32>(0.92, 1.05, 0.98), w);
        s.rim = vec3<f32>(0.12, 0.05, 0.08);
    } else if (kind == KIND_CHAIN) {
        s.rgb = mix(vec3<f32>(0.86, 0.96, 1.12), vec3<f32>(0.46, 0.56, 0.74), smoothstep(0.40, 0.85, in.at.y + grain * 0.2)) * (1.0 + slope * 0.8);
        s.rgb = mix(s.rgb, vec3<f32>(2.4, 1.6, 0.6), v);
        s.rgb = mix(s.rgb, vec3<f32>(1.9, 0.40, 0.30), w);
        s.rim = vec3<f32>(0.02, 0.04, 0.09);
    } else if (kind == KIND_WINGS) {
        s.rgb = vec3<f32>(0.92, 0.80, 0.66) * (0.74 + grain * 0.42) * (1.0 + slope * 0.6);
        let crack = abs(noise(p * 3.4 + in.tag.w * 5.0) - 0.5) + abs(noise(p * 7.0) - 0.5) * 0.3;
        s.rgb = mix(s.rgb, vec3<f32>(2.8, 1.9, 0.7), (1.0 - smoothstep(0.0, 0.05, crack - v * 0.05)) * smoothstep(0.02, 0.2, v));
        s.rgb = mix(s.rgb, vec3<f32>(2.2, 1.75, 1.0), v * v * 0.7);
        s.rgb = mix(s.rgb, vec3<f32>(0.40, 0.42, 0.48), w);
        s.rim = vec3<f32>(0.10, 0.05, 0.02);
    } else if (kind == KIND_HAUNT) {
        // Bone that lights up as it sits, and dead grey lying down.
        let bone = vec3<f32>(0.86, 0.90, 0.82) * (0.74 + grain * 0.40);
        let lit = mix(vec3<f32>(0.55, 2.3, 1.35), vec3<f32>(1.7, 2.6, 2.0), smoothstep(0.05, 0.12, d));
        s.rgb = mix(bone, lit, v) * (1.0 + slope * 0.5);
        s.rgb = mix(s.rgb, vec3<f32>(0.40, 0.42, 0.44) * (0.6 + grain * 0.6), w);
        s.rim = mix(vec3<f32>(0.02, 0.09, 0.06), vec3<f32>(0.03, 0.03, 0.04), w);
    } else if (kind == KIND_BURROW) {
        // Bone standing in earth, dirtier the lower down.
        let low = smoothstep(0.35, 0.75, in.at.y + (grain - 0.5) * 0.5);
        s.rgb = mix(vec3<f32>(1.02, 0.96, 0.80), vec3<f32>(0.50, 0.35, 0.22), low) * (0.78 + grain * 0.40) * (1.0 + slope * 0.6);
        s.rgb = mix(s.rgb, vec3<f32>(1.9, 0.95, 0.35), v * 0.6);
        s.rgb = mix(s.rgb, vec3<f32>(0.42, 0.29, 0.18), w);
        s.rim = vec3<f32>(0.07, 0.04, 0.02);
    } else if (kind == KIND_EYES) {
        s.rgb = vec3<f32>(0.92, 0.88, 1.0) * (1.0 + slope * 0.4);
        s.rgb = mix(s.rgb, vec3<f32>(0.055, 0.035, 0.115), v * smoothstep(0.02, 0.05, d));
        s.rgb = mix(s.rgb, vec3<f32>(0.05, 0.02, 0.10), w);
        s.rim = mix(vec3<f32>(0.10, 0.03, 0.22), vec3<f32>(0.34, 0.18, 0.78), v);
    } else if (kind == KIND_PREY) {
        s.rgb = vec3<f32>(0.90, 0.86, 0.80) * (1.0 + slope * 0.4);
        s.rgb = mix(s.rgb, vec3<f32>(2.5, 1.65, 0.62) * (0.9 + 0.2 * grain), v);
        s.rgb = mix(s.rgb, vec3<f32>(0.035, 0.022, 0.06), w);
        s.rim = mix(vec3<f32>(0.10, 0.05, 0.03), vec3<f32>(0.09, 0.06, 0.16), w);
    } else if (kind == KIND_KNEEL) {
        // Candlelight from below, and gilt where it prays hardest.
        let low = smoothstep(0.30, 0.85, in.at.y + (grain - 0.5) * 0.25);
        s.rgb = mix(vec3<f32>(0.80, 0.70, 0.58), vec3<f32>(1.9, 1.25, 0.55), low * (0.5 + 0.5 * v)) * (0.86 + grain * 0.24) * (1.0 + slope * 0.5);
        s.rgb = mix(s.rgb, vec3<f32>(2.5, 1.8, 0.7), v * v * 0.6);
        s.rgb = mix(s.rgb, vec3<f32>(1.10, 1.02, 0.92), w * 0.8);
        s.rim = vec3<f32>(0.10, 0.05, 0.02);
    } else if (kind == KIND_BOWL) {
        // Wine, wet at the shoulder and running off the feet.
        let wet = smoothstep(0.26, 0.38, in.at.y) * (1.0 - smoothstep(0.38, 0.50, in.at.y));
        let runs = smoothstep(0.30, 0.95, in.at.y + 0.30 * noise(vec2<f32>(p.x * 7.0 + in.tag.w * 9.0, words.a.y * 0.9)));
        s.rgb = mix(vec3<f32>(1.35, 0.86, 0.74), vec3<f32>(1.5, 0.10, 0.16), runs * (0.55 + 0.45 * v)) * (1.0 + slope * 0.5) + vec3<f32>(0.7, 0.45, 0.45) * wet;
        s.rgb = mix(s.rgb, vec3<f32>(1.10, 1.0, 0.94), w);
        s.rim = vec3<f32>(0.12, 0.01, 0.03);
    } else if (kind == KIND_POLE) {
        // Painted steel, blue for one pole and red for the other, chipped along the edges.
        let paint = mix(vec3<f32>(1.25, 0.20, 0.16), vec3<f32>(0.20, 0.48, 1.35), w);
        let glow = mix(vec3<f32>(2.7, 1.0, 0.75), vec3<f32>(0.95, 1.7, 2.9), w);
        let chip = smoothstep(0.62, 0.70, grain + (1.0 - smoothstep(0.0, 0.07, d)) * 0.25);
        let steel = vec3<f32>(0.80, 0.84, 0.92) * (0.70 + grain * 0.45);
        s.rgb = mix(paint * (0.86 + grain * 0.25), steel, chip) * (1.0 + slope * 0.7);
        s.rgb = mix(s.rgb, glow, v * smoothstep(0.03, 0.14, d) * 0.75);
        s.rim = mix(vec3<f32>(0.15, 0.02, 0.02), vec3<f32>(0.02, 0.05, 0.17), w);
    } else if (kind == KIND_DROWNED) {
        // Pale and swollen, with weed climbing it from the foot.
        let climbs = smoothstep(0.0, 0.12, in.at.y - mix(1.0, 0.42, v) + (noise(vec2<f32>(p.x * 11.0 + in.tag.w * 7.0, 2.0)) - 0.5) * 0.45);
        let wet = smoothstep(0.30, 0.38, fract(in.at.y * 0.9 - words.a.y * 0.35 + grain * 0.3)) * 0.25;
        s.rgb = mix(vec3<f32>(0.98, 1.06, 0.98), vec3<f32>(0.62, 0.95, 0.92), v) * (0.84 + grain * 0.26) * (1.0 + slope * 0.6) + vec3<f32>(0.2, 0.5, 0.45) * wet * v;
        s.rgb = mix(s.rgb, vec3<f32>(0.14, 0.36, 0.17) * (0.7 + grain * 0.7), climbs * v);
        s.rgb = mix(s.rgb, vec3<f32>(1.5, 1.9, 1.7), w * 0.7);
        s.rim = vec3<f32>(0.01, 0.05, 0.06);
    } else if (kind == KIND_SUNK) {
        // Lit from over them: bright along the top, and going out as their breath does.
        let light = caustic(p * 1.5, words.a.y);
        let high = 1.0 - smoothstep(0.05, 0.95, in.at.y);
        s.rgb = mix(vec3<f32>(0.34, 0.62, 0.70), vec3<f32>(0.86, 1.16, 1.14), high) * (0.90 + grain * 0.16) * (1.0 + slope * 0.5);
        s.rgb = mix(s.rgb, s.rgb * vec3<f32>(0.34, 0.50, 0.62), v) + vec3<f32>(0.12, 0.42, 0.42) * light * (1.0 - v);
        s.rgb = mix(s.rgb, vec3<f32>(0.75, 2.3, 2.2), w);
        s.rim = vec3<f32>(0.00, 0.04, 0.08);
    } else if (kind == KIND_SPIKE) {
        // Iron straight out of the fire: hot at the top, black at the foot.
        let hot = 1.0 - smoothstep(0.18, 0.80, in.at.y + (grain - 0.5) * 0.35);
        let iron = vec3<f32>(0.62, 0.62, 0.70) * (0.62 + grain * 0.50) * (1.0 + slope * 0.7);
        s.rgb = mix(iron, mix(vec3<f32>(1.9, 0.42, 0.10), vec3<f32>(3.0, 2.1, 0.85), hot * hot), hot * v);
        s.rgb = mix(s.rgb, iron * 0.7, w);
        s.rim = mix(vec3<f32>(0.16, 0.05, 0.02), vec3<f32>(0.03, 0.03, 0.05), w);
    } else if (kind == KIND_CRAWL || kind == KIND_GATHER) {
        let wet = smoothstep(0.30, 0.42, in.at.y) * (1.0 - smoothstep(0.42, 0.56, in.at.y));
        s.rgb = vec3<f32>(0.98, 1.02, 0.96) * (0.94 + 0.10 * grain) + vec3<f32>(0.55) * wet;
        s.rgb = mix(s.rgb, vec3<f32>(0.75, 2.1, 0.9), v);
        s.rim = vec3<f32>(0.03, 0.05, 0.06);
    } else {
        s.rgb = mix(vec3<f32>(0.94, 0.86, 0.78) * (1.0 + slope * 0.3), vec3<f32>(3.0, 1.1, 0.28), v);
        s.rgb = mix(s.rgb, vec3<f32>(0.30, 0.28, 0.30), w);
        s.rim = vec3<f32>(0.14, 0.04, 0.02);
    }
    return s;
}

// Bent far enough that the lattice under the noise is lost.
fn caustic(p: vec2<f32>, t: f32) -> f32 {
    let bend = vec2<f32>(noise(p * 1.3 + t * 0.4), noise(p * 1.3 + 17.0 - t * 0.35)) * 1.9;
    let n = noise(p * 1.1 + bend + vec2<f32>(t * 0.2, 0.0));
    return pow(1.0 - abs(n * 2.0 - 1.0), 9.0);
}

fn waterline(x: f32) -> f32 {
    let u = x / words.a.w;
    let t = words.a.y;
    return words.a.z + words.a.w * (0.07 * sin(u * 1.7 + t * 2.3) + 0.045 * sin(u * 4.3 - t * 3.1));
}

@fragment
fn fragment(in: Out) -> @location(0) vec4<f32> {
    let kind = words.a.x;
    let part = in.tag.x;
    let t = words.a.y;
    let cap = words.a.w;
    let alpha = in.color.a;
    let p = in.px / cap;
    let c = in.at - 0.5;

    // Decided before the sample so every branch shares it.
    var uv = in.uv;
    var deep = 0.0;
    if (kind == KIND_WATER) {
        deep = smoothstep(-1.5, 1.5, in.px.y - waterline(in.px.x));
        uv.x += deep * 0.0042 * sin(p.y * 9.0 + t * 3.4 + p.x * 1.3);
        uv.y += deep * 0.0020 * sin(p.x * 7.0 - t * 2.7);
    }
    let d = edge(uv);
    // Taken here, outside every branch: a derivative inside one is undefined.
    let dx = dpdx(d);
    let dy = dpdy(d);
    let aa = max(length(vec2<f32>(dx, dy)), 1e-4) * 0.75;
    let line = fwidth(in.at);

    if (part == PART_HALO) {
        let a = smoothstep(-0.20, -0.01, d);
        return solid(in.color.rgb, a * a * alpha);
    }
    if (part == PART_FACE || part == PART_PLAIN || part == PART_GHOST) {
        let fill = smoothstep(-aa, aa, d);
        let ring = smoothstep(-0.062 - aa, -0.062 + aa, d);
        let slope = bevel(d, dx, dy, 0.09);
        if (part == PART_GHOST) {
            // y = how far the foot is torn, z = seed.
            let rip = 0.70 + 0.16 * abs(fract(in.at.x * 5.0 + in.tag.z * 7.0) - 0.5) * 2.0;
            let whole = 1.0 - smoothstep(-line.y, line.y, in.at.y - mix(1.1, rip, in.tag.y));
            let rgb = vec3<f32>(0.50, 0.24, 1.10) * (1.15 - 0.5 * in.at.y) * (1.0 + slope * 0.5);
            return over(solid(rgb * SHOUT, fill), solid(vec3<f32>(0.03, 0.0, 0.07), ring)) * whole * alpha;
        }
        if (part == PART_PLAIN) {
            return over(solid(in.color.rgb * SHOUT * (1.0 + slope * 0.25), fill), solid(vec3<f32>(0.02, 0.02, 0.03), ring)) * alpha;
        }
        let s = skin(kind, in, d, slope);
        var out = over(solid(s.rgb * SHOUT, fill), solid(s.rim, ring));
        if (kind == KIND_WATER) {
            let light = caustic(p * 1.7, t);
            let wet = out.rgb * vec3<f32>(0.30, 0.72, 0.80) + vec3<f32>(0.15, 0.55, 0.55) * light * out.a;
            out = vec4<f32>(mix(out.rgb, wet, deep), out.a);
        }
        return out * alpha;
    }
    if (part == PART_FLAME) {
        let burn = in.tag.z;
        var heat = 0.0;
        for (var i = 0; i < 7; i = i + 1) {
            let s = f32(i) / 7.0;
            let sway = (noise(vec2<f32>(p.x * 2.2 + in.tag.w, p.y * 2.0 + t * 3.2)) - 0.5) * 0.36 * s;
            let e = edge(cell_uv(in.tag.y, in.at + vec2<f32>(sway, s * (0.16 + 0.44 * burn))));
            heat = max(heat, smoothstep(-0.07, 0.03, e) * (1.0 - s * 0.92));
        }
        let n = fbm(vec2<f32>(p.x * 3.4 + in.tag.w, p.y * 2.1 + t * 3.8));
        heat = clamp((heat * (0.75 + 0.5 * burn) - (1.0 - n) * 0.52) * 1.9, 0.0, 1.0);
        return flame(heat) * alpha;
    }
    if (part == PART_BODY) {
        let burn = words.b.z;
        let art = textureSampleLevel(body, body_sampler, in.at, 0.0);
        let skin_a = step(0.5, art.a);
        // Jittered, or the steps up show as terraces.
        let jitter = fract(sin(dot(floor(in.at * 420.0), vec2<f32>(12.9898, 78.233))) * 43758.5453);
        let sway = noise(vec2<f32>(in.at.x * 13.0, in.at.y * 9.0 + t * 2.8)) - 0.5;
        var heat = 0.0;
        for (var i = 0; i < 12; i = i + 1) {
            let s = (f32(i) + jitter) / 12.0;
            let q = in.at + vec2<f32>(sway * 0.14 * s, s * (0.10 + 0.20 * burn));
            heat = max(heat, textureSampleLevel(body, body_sampler, clamp(q, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).a * (1.0 - s));
        }
        var open = 0.0;
        for (var i = 0; i < 8; i = i + 1) {
            let r = f32(i) * 0.7854;
            open += 1.0 - textureSampleLevel(body, body_sampler, in.at + vec2<f32>(cos(r), sin(r)) * 0.028, 0.0).a;
        }
        let rim = smoothstep(0.04, 0.45, open / 8.0);
        let high = 1.0 - smoothstep(0.24, 0.62, in.at.y);
        let n = fbm(vec2<f32>(in.at.x * 24.0 + sway * 2.0, in.at.y * 9.0 + t * 3.4));
        let f = flame((heat * (0.66 + 0.34 * burn) - (1.0 - n) * 0.86) * 1.9);
        // Light multiplies the art; added flat it reads as a tan cut-out, so keep it thin and at the edges.
        let flicker = 0.80 + 0.40 * noise(vec2<f32>(in.at.x * 6.0, in.at.y * 4.0 + t * 4.0));
        let glow = art.rgb * vec3<f32>(3.0, 1.45, 0.62) * (0.30 + 0.45 * burn) * (0.45 + 0.75 * rim + 0.35 * high) * flicker;
        let lick = fbm(vec2<f32>(in.at.x * 24.0, in.at.y * 11.0 + t * 3.0));
        let tongue = smoothstep(0.66 - 0.20 * rim - 0.06 * burn, 0.86, lick) * (0.25 + 0.75 * rim) * min(burn * 1.4, 1.0);
        let cross = flame(tongue);
        let on = over(vec4<f32>(cross.rgb, cross.a * 0.7), vec4<f32>(glow, 0.0));
        return mix(vec4<f32>(f.rgb, f.a * 0.5), on, skin_a) * alpha;
    }
    if (part == PART_STRIP) {
        // tag: y = 1 for light, z = 1 for a round stem, w = 1 for a beam with no edge.
        let hard = 1.0 - smoothstep(0.5 - line.y * 1.5 - 0.02, 0.5, abs(c.y));
        let soft = 1.0 - smoothstep(0.0, 0.5, abs(c.y));
        let across = mix(hard, soft * soft, in.tag.w);
        var rgb = in.color.rgb;
        if (in.tag.z > 0.5) {
            rgb = rgb * (0.45 + 1.1 * (1.0 - in.at.y)) * (0.75 + 0.5 * noise(p * vec2<f32>(9.0, 9.0)));
            // Dark outline, or bark is lost on grass.
            rgb = mix(rgb * 1.5, vec3<f32>(0.02, 0.02, 0.01), smoothstep(0.22, 0.34, abs(c.y)));
        }
        let fade = select(1.0, smoothstep(0.0, 0.35, in.at.x) * (1.0 - in.at.x * 0.4), in.tag.y > 0.5);
        let a = across * alpha * fade;
        return vec4<f32>(rgb * a, a * (1.0 - in.tag.y));
    }
    if (part == PART_COVER) {
        let folds = sin(p.x * 3.3 + sin(p.x * 1.1) * 1.6 + in.at.y * 0.6);
        let hem = 0.955 + 0.022 * sin(p.x * 3.3 + sin(p.x * 1.1) * 1.6);
        let a = (1.0 - smoothstep(hem - line.y, hem + line.y, in.at.y)) * smoothstep(0.0, 0.42, in.at.y);
        let ends = smoothstep(0.0, 0.03, in.at.x) * smoothstep(1.0, 0.97, in.at.x);
        var rgb = vec3<f32>(0.075, 0.05, 0.13) * (1.0 + folds * 0.45) + vec3<f32>(0.10, 0.06, 0.17) * pow(max(folds, 0.0), 6.0);
        let thread = smoothstep(hem - 0.075, hem - 0.062, in.at.y) * (1.0 - smoothstep(hem - 0.045, hem - 0.032, in.at.y));
        rgb = mix(rgb, vec3<f32>(0.80, 0.62, 0.28) * (0.75 + 0.4 * folds), thread);
        return solid(rgb, a * ends * 0.985 * alpha);
    }
    if (part == PART_DARK) {
        let ragged = 0.05 + 0.10 * noise(vec2<f32>(p.x * 4.0, 1.0));
        let low = 0.05 + 0.10 * noise(vec2<f32>(p.x * 4.0, 7.0));
        let a = smoothstep(0.0, ragged, in.at.y) * smoothstep(0.0, low, 1.0 - in.at.y);
        let ends = smoothstep(0.0, 0.06, in.at.x) * smoothstep(0.0, 0.06, 1.0 - in.at.x);
        let mist = fbm(vec2<f32>(p.x * 0.9 - t * 0.25, p.y * 2.4 + t * 0.4));
        let glow = smoothstep(0.42, 0.9, mist) * (1.0 - abs(c.y) * 1.6) * in.tag.y;
        return solid(vec3<f32>(0.008, 0.012, 0.018) + vec3<f32>(0.10, 0.75, 0.52) * max(glow, 0.0), a * ends * alpha);
    }
    if (part == PART_POOL) {
        let depth = (in.px.y - waterline(in.px.x)) / cap;
        let ends = smoothstep(0.0, 0.13, in.at.x) * smoothstep(0.0, 0.13, 1.0 - in.at.x);
        let floor_ = 1.0 - smoothstep(0.72, 1.0, in.at.y);
        let body_ = smoothstep(0.0, 0.03, depth);
        let light = caustic(p * 1.3, t);
        let lip = (1.0 - smoothstep(0.0, 0.055, abs(depth - 0.02)));
        let murk = mix(0.50, 0.76, smoothstep(0.0, 1.6, depth));
        var out = solid(vec3<f32>(0.03, 0.24, 0.27) + vec3<f32>(0.10, 0.42, 0.40) * light, murk * body_);
        out = over(solid(vec3<f32>(0.75, 1.15, 1.10), lip * 0.9), out);
        let froth = smoothstep(0.55, 0.75, fbm(p * 3.0 + vec2<f32>(-t * 2.0, t))) * (1.0 - smoothstep(0.0, 0.8, depth)) * body_ * in.tag.y;
        out = over(solid(vec3<f32>(0.95, 1.1, 1.1), froth), out);
        return out * ends * floor_ * alpha;
    }
    if (part == PART_BUBBLE) {
        let r = length(c) * 2.0;
        let w = line.x * 3.0;
        let shell = smoothstep(0.62, 0.86, r) * (1.0 - smoothstep(0.94 - w, 0.94 + w * 0.2, r));
        let spot = 1.0 - smoothstep(0.10, 0.20, length(c - vec2<f32>(-0.17, -0.19)));
        let a = max(shell * 0.85, spot);
        return vec4<f32>(vec3<f32>(0.62, 1.05, 1.05) * a + vec3<f32>(0.02, 0.10, 0.11) * (1.0 - step(0.9, r)), a * 0.7) * alpha;
    }
    if (part == PART_PLATE) {
        // tag: yz = size in cap heights, w = seed.
        let size = in.tag.yz;
        let q = c * size;
        let e = 0.5 * size - abs(q);
        let cut = min(min(e.x, e.y), (e.x + e.y) * 0.7071 - 0.10);
        let w = line.y * size.y;
        let grain = fbm(vec2<f32>(q.x * 2.0 + in.tag.w * 9.0, q.y * 14.0));
        var rgb = vec3<f32>(0.27, 0.27, 0.30) * (0.66 + grain * 0.62) * (1.25 - in.at.y * 0.62);
        let rust = smoothstep(0.52, 0.78, fbm(q * 2.3 + in.tag.w * 5.0));
        rgb = mix(rgb, vec3<f32>(0.42, 0.17, 0.07) * (0.6 + grain * 0.6), rust * 0.8);
        let lip = 1.0 - smoothstep(0.0, 0.085, cut);
        let lit = q.y < -0.5 * size.y + 0.10 || q.x < -0.5 * size.x + 0.08;
        rgb += lip * select(vec3<f32>(-0.13), vec3<f32>(0.24, 0.24, 0.26), lit);
        let corner = abs(abs(q) - (0.5 * size - 0.20));
        let rv = length(corner);
        let nail = 1.0 - smoothstep(0.065, 0.085, rv);
        let sgn = sign(q);
        let shine = dot((abs(q) - (0.5 * size - 0.20)) * sgn, vec2<f32>(-0.6, -0.8)) * 9.0;
        rgb = mix(rgb, vec3<f32>(0.44, 0.42, 0.42) * (1.0 + shine), nail);
        rgb = mix(rgb, vec3<f32>(0.03), (1.0 - smoothstep(0.0, 0.03, abs(rv - 0.09))) * 0.7);
        rgb += vec3<f32>(1.9, 0.55, 0.10) * (1.0 - smoothstep(0.0, 0.05, cut)) * words.b.w * 0.8 + in.color.rgb * (0.55 + 0.9 * grain);
        return solid(rgb, smoothstep(0.0, w * 1.5, cut) * alpha);
    }
    if (part == PART_TOOTH) {
        // Root at y = 0, point at y = 1.
        let lean = (in.at.y * in.at.y) * 0.16 * in.tag.y;
        let half = 0.46 * pow(1.0 - in.at.y, 0.72);
        let e = half - abs(c.x + lean);
        let w = line.x * 1.2;
        let shade = 0.62 + 0.55 * smoothstep(-half, half * 0.6, -(c.x + lean));
        var rgb = mix(vec3<f32>(0.70, 0.56, 0.36), vec3<f32>(1.05, 1.0, 0.86), smoothstep(0.05, 0.55, in.at.y)) * shade * 1.5;
        rgb = mix(rgb, vec3<f32>(1.1, 0.10, 0.06), smoothstep(0.55, 1.0, in.at.y) * in.tag.z);
        rgb = mix(vec3<f32>(0.10, 0.03, 0.03), rgb, smoothstep(0.03, 0.075, e));
        return solid(rgb, smoothstep(0.0, w * 1.5, e) * alpha);
    }
    if (part == PART_SCALE) {
        let q = vec2<f32>(c.x * 2.0, in.at.y);
        let r = length(vec2<f32>(q.x, max(q.y - 0.45, 0.0) / 0.53));
        let e = min(1.0 - r, min(q.y, 1.0 - abs(q.x)) + 0.02);
        let w = line.x * 2.0;
        let keel = 1.0 - smoothstep(0.0, 0.5, abs(q.x));
        let grain = fbm(p * 5.0 + in.tag.w * 9.0);
        var rgb = mix(vec3<f32>(0.06, 0.05, 0.07), vec3<f32>(0.25, 0.20, 0.22), keel * (1.0 - in.at.y * 0.7)) * (0.7 + grain * 0.6);
        rgb += vec3<f32>(0.34, 0.24, 0.22) * pow(keel, 8.0) * (1.0 - in.at.y);
        let ember = 1.0 - smoothstep(0.02, 0.17, 1.0 - r);
        rgb += vec3<f32>(1.7, 0.42, 0.07) * ember * (0.25 + 0.75 * words.b.w) * (0.7 + 0.3 * sin(t * 2.0 + in.tag.w * 6.0));
        let lit = in.color.rgb * mix(vec3<f32>(0.42, 0.07, 0.03), vec3<f32>(1.0), smoothstep(0.08, 0.62, e));
        return solid(rgb + lit, smoothstep(0.0, w * 1.5, e) * alpha);
    }
    if (part == PART_SPARK) {
        // tag.y = 1 for light, 0 for dust.
        let r = length(c) * 2.0;
        let a = pow(max(1.0 - r, 0.0), 1.6) * alpha;
        return vec4<f32>(in.color.rgb * a, a * (1.0 - in.tag.y));
    }
    if (part == PART_TEAR) {
        let half = 0.40 * smoothstep(0.0, 0.62, in.at.y) * sqrt(max(1.0 - pow(max(in.at.y - 0.62, 0.0) / 0.38, 2.0), 0.0));
        let e = half - abs(c.x);
        let a = smoothstep(0.0, 0.10, e);
        let glint = 1.0 - smoothstep(0.06, 0.13, length(c - vec2<f32>(-0.12, 0.16)));
        return solid(mix(vec3<f32>(0.30, 0.62, 0.85), vec3<f32>(1.4, 1.7, 1.9), glint) * (0.8 + 0.5 * in.at.y), a * 0.9 * alpha);
    }
    if (part == PART_THORN) {
        // Root at x = 0, point at x = 1, hooked by tag.y.
        let mid = c.y + in.tag.y * (in.at.x * in.at.x) * 0.38;
        let half = 0.44 * pow(1.0 - in.at.x, 1.25);
        let e = half - abs(mid);
        let w = line.y * 1.2;
        let lit = 0.55 + 0.9 * smoothstep(half, -half, mid);
        var rgb = made_of(mix(vec3<f32>(0.20, 0.30, 0.10), vec3<f32>(1.15, 0.98, 0.62), smoothstep(0.10, 0.65, in.at.x)), in.color.rgb) * lit * 1.35;
        rgb = mix(rgb, vec3<f32>(1.5, 0.16, 0.08), smoothstep(0.62, 1.0, in.at.x) * in.tag.z);
        rgb = mix(rgb, vec3<f32>(0.30, 0.21, 0.13) * lit, in.tag.w);
        rgb = mix(vec3<f32>(0.03, 0.04, 0.01), rgb, smoothstep(0.02, 0.075, e));
        return solid(rgb, smoothstep(0.0, w * 1.5, e) * alpha);
    }
    if (part == PART_NOTE) {
        let h = c - vec2<f32>(-0.10, 0.30);
        let head = 1.0 - smoothstep(0.92, 1.08, length(vec2<f32>(h.x * 0.92 + h.y * 0.38, h.y * 0.92 - h.x * 0.38) / vec2<f32>(0.21, 0.14)));
        let stem = step(abs(c.x - 0.085), 0.026) * step(-0.42, c.y) * step(c.y, 0.28);
        let fx = c.x - 0.085;
        let flag = step(0.0, fx) * step(fx, 0.24) * (1.0 - smoothstep(0.045, 0.07, abs(c.y + 0.36 - fx * 1.15)));
        let a = max(head, max(stem, flag)) * alpha;
        return vec4<f32>(in.color.rgb * a, a * 0.8);
    }
    if (part == PART_GLOW) {
        let r = length(c) * 2.0;
        let a = pow(max(1.0 - r, 0.0), 2.2) * alpha;
        return vec4<f32>(in.color.rgb * a, a * in.tag.y);
    }
    if (part == PART_RING) {
        let r = length(c) * 2.0;
        let a = smoothstep(1.0 - in.tag.y, 0.97, r) * (1.0 - smoothstep(0.97, 1.0, r)) * alpha;
        return vec4<f32>(in.color.rgb * a, a * 0.25);
    }
    if (part == PART_LINK) {
        // tag: y = 1 seen flat, 0 on its edge; z = heat.
        let q = abs(c) * vec2<f32>(1.58, 1.0);
        let r = length(vec2<f32>(max(q.x - 0.29, 0.0), q.y));
        let ring = 0.115 - abs(r - 0.37);
        let bar = 0.42 - max(abs(c.y), (abs(c.x) - 0.38) * 3.5);
        let e = mix(bar, ring, in.tag.y);
        let w = line.y * 1.2;
        let round = smoothstep(0.0, mix(0.34, 0.09, in.tag.y), e);
        var rgb = in.color.rgb * (0.30 + 0.75 * round) * (1.25 - 0.7 * in.at.y) + vec3<f32>(0.8, 0.9, 1.0) * pow(round, 6.0) * (1.0 - in.at.y) * 0.5;
        rgb = mix(rgb, vec3<f32>(2.6, 1.7, 0.6) * (0.5 + 0.7 * round), in.tag.z);
        rgb = mix(vec3<f32>(0.015, 0.02, 0.04), rgb, smoothstep(0.0, mix(0.12, 0.035, in.tag.y), e));
        return solid(rgb, smoothstep(-w, w * 0.3, e) * alpha);
    }
    if (part == PART_FEATHER) {
        // Root at x = 0. tag: y = which side is outward, z = the light behind it, w = seed.
        let half = 0.45 * smoothstep(-0.02, 0.16, in.at.x) * sqrt(max(1.0 - pow(max(in.at.x - 0.55, 0.0) / 0.45, 2.0), 0.0));
        let mid = c.y - in.tag.y * 0.10 * in.at.x * in.at.x;
        let e = half - abs(mid);
        let w = line.y * 1.2;
        let barb = step(0.45, fract(in.at.x * 7.0 - abs(mid) * 5.0));
        let rib = 1.0 - smoothstep(0.02, 0.05, abs(mid));
        let grain = fbm(p * 4.0 + in.tag.w * 9.0);
        var rgb = in.color.rgb * (0.40 + 0.20 * barb + 0.30 * grain) * select(0.72, 1.18, mid * in.tag.y < 0.0);
        rgb = mix(rgb, in.color.rgb * 1.05, rib * 0.7);
        let edge_ = 1.0 - smoothstep(0.05, 0.13, e);
        let crack = 1.0 - smoothstep(0.0, 0.035, abs(noise(p * 1.5 + in.tag.w * 7.0) - 0.5));
        rgb = mix(rgb, vec3<f32>(0.035, 0.025, 0.03), edge_);
        rgb += vec3<f32>(2.3, 1.45, 0.45) * (edge_ * 0.30 + crack * 0.7) * in.tag.z;
        return solid(rgb, smoothstep(0.0, w * 1.5, e) * alpha);
    }
    if (part == PART_SOIL) {
        // tag: y = where the hump is along it, z = how high it stands, w = seed.
        let off = (in.at.x - in.tag.y) / max(line.x, 1e-6);
        let tall = 1.0 / max(line.y, 1e-6);
        let bump = exp(-pow(off / (tall * 0.85), 2.0)) * 0.34 * in.tag.z;
        let ends = smoothstep(0.0, 0.10, in.at.x) * smoothstep(0.0, 0.10, 1.0 - in.at.x);
        let rough = (fbm(p * 5.0 + in.tag.w * 9.0) - 0.5) * 0.16;
        let e = in.at.y - (0.46 - bump * ends - rough + 0.30 * (1.0 - ends));
        let clod = noise(p * 8.0 + in.tag.w * 5.0);
        var rgb = in.color.rgb * (0.55 + 0.75 * clod) * mix(1.35, 0.55, smoothstep(0.0, 0.35, e));
        rgb = mix(rgb, vec3<f32>(0.62, 0.60, 0.52), step(0.86, noise(p * 6.0 + 3.0)) * 0.6);
        let turf = (1.0 - smoothstep(0.02, 0.07 + 0.05 * clod, e)) * step(0.35, noise(p * vec2<f32>(9.0, 2.0)));
        rgb = mix(rgb, vec3<f32>(0.26, 0.40, 0.16) * (0.7 + 0.6 * clod), turf * 0.8);
        let under = 1.0 - smoothstep(0.30, 0.52, e);
        return solid(rgb, smoothstep(0.0, line.y * 1.5, e) * under * ends * alpha);
    }
    if (part == PART_EYE) {
        // tag: y = how far open, z = which side of the face.
        let q = vec2<f32>(c.x * 2.0, c.y * 2.0 - c.x * in.tag.z * 0.75);
        let lid = in.tag.y * 0.62 * max(1.0 - q.x * q.x, 0.0);
        let e = lid - abs(q.y);
        let slit = 1.0 - smoothstep(0.05, 0.13, abs(q.x) + abs(q.y) * 0.10);
        let hot = 1.0 - smoothstep(0.0, 0.75, length(q));
        let rgb = mix(in.color.rgb * (0.65 + 0.75 * hot), vec3<f32>(0.01, 0.005, 0.015), slit);
        return solid(rgb, smoothstep(0.0, 0.09, e) * alpha);
    }
    if (part == PART_BOWL) {
        // tag: y = how full, z = how it is stirred.
        let q = in.at * 2.0 - vec2<f32>(1.0);
        let w_ = max(line.x, line.y) * 2.0;
        let mouth = vec2<f32>(q.x / 0.92, (q.y + 0.60) / 0.30);
        let lip = length(mouth);
        // The side is half an ellipse hung from the lip.
        let side = length(vec2<f32>(q.x / 0.92, max(q.y + 0.60, 0.0) / 1.25));
        let foot = step(abs(q.x), 0.34 + 0.10 * smoothstep(0.62, 0.90, q.y)) * step(0.55, q.y) * step(q.y, 0.92);
        let body_ = max(1.0 - smoothstep(1.0 - w_, 1.0 + w_, side) , foot) * step(-0.60, q.y);
        let inside = 1.0 - smoothstep(0.90 - w_, 0.90 + w_, lip);
        let rim = (1.0 - smoothstep(1.0, 1.0 + w_ * 2.0, lip)) * (1.0 - inside);
        let beaten = noise(q * vec2<f32>(9.0, 7.0)) * 0.5 + noise(q * 23.0) * 0.25;
        let shine = exp(-pow((q.x + 0.38) / 0.16, 2.0)) * 0.9 + exp(-pow((q.x - 0.55) / 0.10, 2.0)) * 0.25;
        var metal = vec3<f32>(0.34, 0.25, 0.15) * (0.55 + beaten) + vec3<f32>(1.0, 0.72, 0.36) * shine * (0.5 + 0.5 * beaten);
        metal *= mix(1.0, 0.45, smoothstep(0.2, 1.0, side));
        let wave = 0.03 * sin(q.x * 14.0 + words.a.y * 6.0) * (0.3 + in.tag.z);
        let deep = mix(0.42, -0.02, in.tag.y);
        let pool = 1.0 - smoothstep(0.84 - deep * 0.6 - w_, 0.84 - deep * 0.6 + w_, length(vec2<f32>(q.x / 0.92, (q.y + 0.60 - deep * 0.45 + wave) / 0.30)));
        let sheen = pow(1.0 - abs(noise(q * vec2<f32>(5.0, 16.0) + words.a.y * 0.5) * 2.0 - 1.0), 6.0);
        var rgb = mix(metal, vec3<f32>(0.10, 0.07, 0.06) * (0.6 + beaten), inside);
        rgb = mix(rgb, in.color.rgb * (0.45 + 0.35 * in.tag.y) + vec3<f32>(1.1, 0.5, 0.45) * sheen * 0.5, pool * inside);
        rgb = mix(rgb, vec3<f32>(1.25, 0.90, 0.48) * (0.6 + 0.6 * beaten), rim);
        return solid(rgb, max(body_, max(inside, rim)) * alpha);
    }
    if (part == PART_HELD) {
        let art = textureSampleLevel(body, body_sampler, in.at, 0.0);
        let red = vec3<f32>(1.3, 0.10, 0.06) * (0.25 + dot(art.rgb, vec3<f32>(0.4, 0.5, 0.1)));
        return solid(mix(art.rgb * 2.1, red, in.tag.y), step(0.5, art.a) * alpha);
    }
    return vec4<f32>(0.0);
}

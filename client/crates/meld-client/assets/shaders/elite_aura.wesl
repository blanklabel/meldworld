// What goes round an elite (DG-202): one shader for every element and every twist, on a card
// behind the body and another in front of it. Drawn in blocks of two of the art's own pixels,
// and only ever added to what is there, so it cannot hide the body.

import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::globals,
};

struct Aura {
    // (what it is, 1 in front of the body and 0 behind it, 0, 0)
    what: vec4<f32>,
    body: vec4<f32>,
    bright: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> on: Aura;

const FIRE: f32 = 0.0;
const POISON: f32 = 1.0;
const FROST: f32 = 2.0;
const STORM: f32 = 3.0;
const WIND: f32 = 4.0;
const RAGE: f32 = 5.0;
const GLINT: f32 = 6.0;
const DUST: f32 = 7.0;
const WISP: f32 = 8.0;
const GOLD: f32 = 9.0;
const MEND: f32 = 10.0;

const CELLS: f32 = 92.0;
// The art fills the middle half of its picture, feet a quarter of the way up.
const FEET: f32 = 23.0;
const TALL: f32 = 46.0;

fn roll(a: f32, b: f32) -> f32 {
    return fract(sin(a * 127.1 + b * 311.7) * 43758.547);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(roll(i.x, i.y), roll(i.x + 1.0, i.y), u.x),
        mix(roll(i.x, i.y + 1.0), roll(i.x + 1.0, i.y + 1.0), u.x),
        u.y,
    );
}

fn is(k: f32) -> bool {
    return abs(on.what.x - k) < 0.5;
}

// One of the small things in the air, `n` of them at once: `p` is the block being drawn, from the
// feet up. Answers how bright it is there.
fn mote(p: vec2<f32>, n: f32, t: f32) -> f32 {
    let own = roll(n, on.what.x + on.what.y * 17.0);
    var pace = 0.35 + 0.3 * own;
    if is(WIND) { pace = 1.3 + own; }
    if is(FROST) || is(GOLD) { pace *= 0.6; }
    if is(GLINT) { pace = 0.7 + 0.4 * own; }
    let went = t * pace + own * 7.0;
    let turn = floor(went);
    let k = fract(went);
    let across = roll(n, turn) * 2.0 - 1.0;
    let high = roll(n + 3.0, turn);
    var at = vec2(across * 24.0, high * TALL);
    var size = 1.0;
    var glow = sin(k * 3.1416);
    if is(FIRE) || is(RAGE) {
        at = vec2(across * 20.0 + sin(k * 7.0 + own * 6.0) * 3.0, high * 14.0 + k * 50.0);
        size = select(1.0, 2.0, k < 0.45);
        glow = 1.0 - k;
    } else if is(GOLD) || is(WISP) {
        at = vec2(across * 24.0 + sin(k * 5.0 + own * 6.0) * 4.0, high * 24.0 + k * 30.0);
    } else if is(MEND) {
        // The cross of a healing hand, climbing.
        at = vec2(across * 25.0, high * 16.0 + k * 40.0);
        let d = abs(p - floor(at));
        let arm = select(2.5, 3.5, own > 0.5);
        let cross = max(step(d.x, 0.5) * step(d.y, arm), step(d.y, 0.5) * step(d.x, arm));
        return cross * smoothstep(0.0, 0.15, k) * (1.0 - smoothstep(0.6, 1.0, k));
    } else if is(FROST) {
        at = vec2(across * 27.0 + sin(k * 4.0 + own * 6.0) * 5.0, 58.0 - k * 58.0);
    } else if is(POISON) {
        at = vec2(across * 24.0 + sin(k * 6.0) * 2.0, high * 10.0 + k * 34.0);
        // A bubble, which swells and bursts.
        let r = 1.2 + (1.8 + 1.6 * own) * k;
        let d = length(p - floor(at));
        let skin = step(abs(d - r), 0.6);
        let shine = step(length(p - floor(at) - vec2(-r * 0.4, r * 0.4)), 0.6);
        return max(skin * 0.85, shine) * step(k, 0.9);
    } else if is(WIND) {
        at = vec2(-34.0 + k * 68.0, high * TALL);
        let d = p - floor(at);
        let tail = 7.0 + 9.0 * own;
        return step(abs(d.y), 0.5) * step(d.x, 0.5) * step(-tail, d.x) * (1.0 + d.x / tail) * glow;
    } else if is(DUST) {
        // Grit thrown up by its own weight.
        at = vec2(across * (14.0 + 16.0 * k), 4.0 + 44.0 * k * (1.0 - k) * (0.5 + high));
        size = 1.0 + step(0.5, own);
        glow = 1.0 - k * 0.6;
    }
    let d = abs(p - floor(at));
    if is(GLINT) || is(FROST) {
        // A star, longest when it is brightest.
        let arm = select(1.0, floor(1.0 + 3.6 * glow), is(GLINT));
        let star = max(step(d.x, 0.5) * step(d.y, arm), step(d.y, 0.5) * step(d.x, arm));
        let gone = select(1.0, step(0.35, glow), is(GLINT));
        return star * gone * select(0.4 + 0.6 * glow, 1.0, is(GLINT) && d.x + d.y < 0.5);
    }
    return step(max(d.x, d.y), size - 0.5) * glow;
}

// What hangs round it all the time, behind it.
fn veil(p: vec2<f32>, t: f32) -> f32 {
    let x = p.x / 26.0;
    let y = p.y / TALL;
    let edge = 1.0 - smoothstep(0.35, 1.0, abs(x));
    if is(FIRE) || is(RAGE) {
        let lick = noise(vec2(p.x * 0.17, p.y * 0.075 - t * 2.4)) * 0.75 + noise(vec2(p.x * 0.4, p.y * 0.16 - t * 4.2)) * 0.45;
        let high = select(1.75, 1.1, is(RAGE));
        // Tongues: widest at the feet, and each comes to a point.
        let narrow = 1.0 - smoothstep(0.35, 1.0, abs(x) * (0.85 + 0.35 * y));
        let full = select(0.22, 0.38, is(RAGE));
        return clamp((lick * 1.5 - full - y / high * 0.75) * narrow * 1.9, 0.0, 1.0);
    }
    if is(POISON) || is(DUST) || is(FROST) {
        let roil = noise(vec2(p.x * 0.09 + t * 0.35, p.y * 0.12 - t * 0.3)) * 0.7 + noise(vec2(p.x * 0.22 - t * 0.5, p.y * 0.25)) * 0.4;
        let high = select(select(0.42, 0.3, is(DUST)), 1.3, is(POISON));
        let thick = select(1.05, 1.7, is(POISON));
        return clamp((roil - 0.22 - y / high * 0.5) * edge * thick, 0.0, 1.0);
    }
    if is(WISP) {
        // Threads that climb and sway.
        var a = 0.0;
        for (var i = 0.0; i < 5.0; i += 1.0) {
            let line = (i - 2.0) * 10.0 + sin(p.y * 0.13 - t * 2.2 + i * 2.1) * (2.0 + p.y * 0.1);
            let lit = noise(vec2(i * 9.0, p.y * 0.09 - t * 1.8));
            a = max(a, step(abs(p.x - floor(line)), 0.8) * smoothstep(0.42, 0.75, lit));
        }
        return a * (1.0 - smoothstep(0.8, 1.35, y));
    }
    if is(GOLD) || is(MEND) {
        let far = clamp(1.0 - length(vec2(x * 0.95, (y - 0.5) * 1.1)), 0.0, 1.0);
        return far * far * (0.75 + 0.15 * sin(t * 2.0));
    }
    return 0.0;
}

// Forks of lightning that jump about the body, a new one several times a second.
fn bolt(p: vec2<f32>, t: f32) -> f32 {
    var a = 0.0;
    for (var i = 0.0; i < 3.0; i += 1.0) {
        let beat = floor(t * 7.0 + i * 0.37);
        if roll(beat, i + on.what.y * 5.0) < 0.55 { continue; }
        let low = roll(beat, i + 1.0) * 30.0;
        let long = 14.0 + 20.0 * roll(beat, i + 2.0);
        let side = (roll(beat, i + 4.0) * 2.0 - 1.0) * 22.0;
        let k = (p.y - low) / long;
        if k < 0.0 || k > 1.0 { continue; }
        let jag = noise(vec2(p.y * 0.28, beat * 3.7 + i)) * 2.0 - 1.0;
        let line = side + jag * 9.0;
        let d = abs(p.x - floor(line));
        a = max(a, max(step(d, 0.7), step(d, 1.9) * 0.35));
    }
    return a;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let t = floor(globals.time * 14.0) / 14.0;
    let cell = floor(vec2(in.uv.x, 1.0 - in.uv.y) * CELLS);
    let p = cell - vec2(CELLS * 0.5, FEET);
    if p.y < 0.0 { discard; }
    let front = on.what.y > 0.5;

    var a = 0.0;
    let many = select(20.0, 8.0, front);
    if !is(STORM) {
        for (var n = 0.0; n < many; n += 1.0) {
            a = max(a, mote(p, n, t));
        }
    } else {
        a = bolt(p, t);
    }
    if !front {
        // Round at the feet, as it would be if it stood on the floor all the way about the body.
        let round = p.x / 26.0;
        a = max(a, veil(p, t) * 0.85 * smoothstep(0.0, 1.0, (p.y - 9.0 * round * round) / 4.0));
    }
    // A few flat steps, each run into the next by a pattern of blocks and not by a blur.
    let c = vec2<u32>(cell) % 4u;
    let odd = c.x ^ c.y;
    let nudge = f32(((odd & 1u) << 3u) | ((c.y & 1u) << 2u) | (odd & 2u) | ((c.y & 2u) >> 1u)) / 16.0;
    a = floor(clamp(a, 0.0, 1.0) * 5.0 + nudge) / 5.0;
    if a <= 0.0 { discard; }
    let hot = mix(on.body.rgb, on.bright.rgb, smoothstep(0.45, 1.0, a));
    let loud = select(2.0, 1.4, front);
    return vec4(hot * a * loud, a);
}

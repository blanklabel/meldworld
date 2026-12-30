// A WIND-UP, DRAWN ON THE FLOOR. WHAT IT LOOKS LIKE IS WHAT ANSWERS IT.
//
//   jaws    close round a hero's feet, and stop dead on a hero who is guarding.
//   plates  stand round the creature, and every blow breaks one off.
//   an eye  opens in front of it, gold like a crit, and is easiest to put out when wide open.
//   thorns  swell out of it, and stand up when somebody aims at it.
//   a target lies under the hero a pack has marked, for as long as it is on them.
//   steel   stands in front of a hero, one plate for each blow it will still stop.
//
// A crack in the same color runs to whoever it is for.
//
// Premultiplied: what is returned in `rgb` is light, and `a` alone is how much floor it hides.

import bevy_pbr::render::forward_io::VertexOutput;

struct Threat {
    // x = how far along it is 0..1, y = how much of it is broken 0..1, z = seconds, w = seed.
    params: vec4<f32>,
    // x = 0 for the crack and 1 for the mark, y = length in world units, z = `Tell`,
    // w = how it is ending: 0 not yet, 0..1 stopped, 1..2 landing.
    shape: vec4<f32>,
    // x = plates left, y = plates it had, z = 1 if the hero is guarding, w = 1 if it is aimed at.
    more: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> threat: Threat;

const TAU: f32 = 6.2831853;
// Half the width of the fissure's quad, in world units. `threats.rs` holds the same number.
const HALF_WIDTH: f32 = 0.9;
// Half the side of a mark's quad, in world units.
const REACH: f32 = 2.2;
const JAWS: f32 = 0.0;
const PLATES: f32 = 1.0;
const EYE: f32 = 2.0;
const SWELL: f32 = 3.0;
const TARGET: f32 = 4.0;
const WORN: f32 = 5.0;
const TEXEL: f32 = 32.0;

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

fn is_kind(kind: f32) -> f32 {
    return step(abs(threat.shape.z - kind), 0.5);
}

fn heat(h: f32) -> vec3<f32> {
    let low = vec3<f32>(0.85, 0.06, 0.02) * is_kind(JAWS) + vec3<f32>(0.34, 0.27, 0.22) * is_kind(PLATES)
        + vec3<f32>(0.62, 0.36, 0.02) * is_kind(EYE) + vec3<f32>(0.12, 0.42, 0.04) * is_kind(SWELL);
    let high = vec3<f32>(1.0, 0.55, 0.12) * is_kind(JAWS) + vec3<f32>(0.95, 0.74, 0.52) * is_kind(PLATES)
        + vec3<f32>(1.0, 0.85, 0.30) * is_kind(EYE) + vec3<f32>(0.62, 1.0, 0.18) * is_kind(SWELL);
    return mix(mix(low, high, smoothstep(0.15, 0.6, h)), vec3<f32>(1.0, 0.95, 0.85), smoothstep(0.65, 1.0, h));
}

fn wander_at(x: f32, seed: f32) -> f32 {
    return (noise(vec2<f32>(x * 1.3 + seed, 2.0)) - 0.5) * 0.75 + (noise(vec2<f32>(x * 5.0 + seed, 9.0)) - 0.5) * 0.26;
}

/// The crack in pieces, thrown off to both sides and going out.
fn splinters(p: vec2<f32>, head: f32, gone: f32, seed: f32) -> vec3<f32> {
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
        light += heat(1.0 - gone * 0.8) * smoothstep(0.0, 0.25, inside) * (1.0 - gone);
    }
    return light * 1.4;
}

fn fissure(uv: vec2<f32>) -> vec4<f32> {
    let len = threat.shape.y;
    let end = threat.shape.w;
    let seed = threat.params.w * 17.0;
    let t = threat.params.z;
    let gone = clamp(end, 0.0, 1.0) * step(end, 1.0);
    let landing = clamp(end - 1.0, 0.0, 1.0);

    let p = vec2<f32>(uv.x * len, (uv.y - 0.5) * 2.0 * HALF_WIDTH);

    // Jagged and wandering, pinned at both ends so it leaves the creature and reaches the hero.
    let pinned = smoothstep(0.0, 0.18, uv.x) * smoothstep(1.0, 0.82, uv.x);
    let wander = wander_at(p.x, seed);
    let off = abs(p.y - wander * pinned);

    let head = threat.params.x * len;
    let lit = smoothstep(head + 0.10, head - 0.25, p.x);
    let width = 0.10 * (0.7 + 0.6 * noise(vec2<f32>(p.x * 3.0, seed)));

    // What has broken away, with the plates.
    let chip = noise(vec2<f32>(p.x * 3.1 + seed, p.y * 3.0 + 4.0));
    let whole = smoothstep(0.0, 0.10, chip - threat.params.y * 0.62 - 0.02);

    let groove = smoothstep(width * 2.1, width * 0.7, off) * whole;
    let flow = noise(vec2<f32>(p.x * 4.0 - t * 5.0, off * 7.0 + seed));
    let core = smoothstep(width, 0.0, off) * lit * whole;
    let glow = exp(-off * 4.2) * lit * mix(0.35, 1.0, whole);
    let tip = exp(-length(vec2<f32>((p.x - head) * 1.5, off * 2.4)) * 3.0) * (1.0 - landing);

    let h = clamp(core * (0.55 + 0.5 * flow) + tip * 0.8 + landing * core, 0.0, 1.0);
    var light = heat(h) * (core * 1.5 + glow * 0.55 + tip * 1.3) * (1.0 + landing * 2.0);
    // Whole for an instant, white all along, then only the pieces.
    let fade = clamp(1.0 - gone * 4.0, 0.0, 1.0) * (1.0 - landing);
    let ends = smoothstep(0.0, 0.03, uv.x) * smoothstep(1.0, 0.97, uv.x);
    var out = vec4<f32>(light, groove * 0.72) * fade * ends;
    if gone > 0.0 {
        out += vec4<f32>(splinters(p, head, gone, seed) + heat(1.0) * core * fade, 0.0);
    }
    return out;
}

fn jaws(uv: vec2<f32>) -> vec4<f32> {
    let end = threat.shape.w;
    let gone = clamp(end, 0.0, 1.0) * step(end, 1.0);
    let landing = clamp(end - 1.0, 0.0, 1.0);
    let near = max(threat.params.x, landing);
    let guarded = threat.more.z;
    let t = threat.params.z;

    let p = (uv - 0.5) * 2.0 * REACH;
    let r = length(p);
    let turn = atan2(p.y, p.x) / TAU * 13.0;
    let which = floor(turn);
    // 0 down the middle of a tooth, 1 halfway to the next.
    let side = abs(fract(turn) - 0.5) * 2.0;
    let long = 0.55 + 0.25 * hash21(vec2<f32>(which, 5.0));

    // They slide in from the edge of the quad and shut on the outer wall of the health ring, or
    // on the guard round it.
    let shut = mix(0.99, 1.22, guarded);
    let point = mix(1.75, shut, near * near * near) + gone * (0.4 + hash21(vec2<f32>(which, 3.0)));
    // Straight sides, so it is a fang: how far inside its own outline this spot is.
    let along = (r - point) / long;
    let deep = along * 0.78 - side;
    let fang = smoothstep(0.0, 0.05, deep) * smoothstep(1.0, 0.55, along);
    let rim = exp(-abs(deep) * 16.0) * smoothstep(1.0, 0.3, along) * step(-0.12, along);

    let beat = 0.6 + 0.4 * sin(t * mix(5.0, 17.0, near));
    let shown = smoothstep(0.0, 0.15, near) * (1.0 - gone) * (1.0 - landing);
    let white = smoothstep(0.35, 0.0, along) * near * (1.0 - guarded);
    let light = (heat(0.12 + 0.88 * white) * (fang * (0.35 + 0.75 * white) + rim * 0.8) * (0.5 + beat * 0.6))
        * (1.0 + landing * 3.0) * mix(1.0, 0.45, guarded);

    // The guard they stop on, ringing as they break.
    let wall = smoothstep(0.055, 0.03, abs(r - 1.14)) * guarded * (1.0 - landing);
    let steel = mix(vec3<f32>(0.42, 0.62, 0.86), vec3<f32>(1.0), gone * (1.0 - gone) * 3.0) * wall * (1.0 - gone * gone);
    let quad = smoothstep(REACH, REACH - 0.2, r);
    return vec4<f32>(light, fang * 0.75) * shown * quad + vec4<f32>(steel, wall * 0.7 * (1.0 - gone));
}

fn on_texels(uv: vec2<f32>) -> vec2<f32> {
    return (floor((uv - 0.5) * 2.0 * REACH * TEXEL) + 0.5) / TEXEL;
}

/// Slabs across the front of its feet, the ones that are off flung outwards.
fn plates(uv: vec2<f32>) -> vec4<f32> {
    let end = threat.shape.w;
    let stopped = clamp(end, 0.0, 1.0) * step(end, 1.0);
    let landing = clamp(end - 1.0, 0.0, 1.0);
    let near = threat.params.x;
    let t = threat.params.z;
    let of_them = max(threat.more.y, 1.0);
    let span = 2.0;

    let p = on_texels(uv);
    let r = length(p);
    let turn = (atan2(p.x, p.y) + span) / (2.0 * span) * of_them;
    let which = floor(turn);
    if turn < 0.0 || turn >= of_them {
        return vec4<f32>(0.0);
    }
    let off = max(clamp(of_them - threat.more.x - which, 0.0, 1.0), stopped);
    let edge = min(fract(turn), 1.0 - fract(turn)) * 2.0 * span / of_them * r;
    let chip = 0.05 * noise(p * 9.0 + which);
    let inner = 1.03 + off * 0.75;
    let outer = 1.62 + 0.06 * hash21(vec2<f32>(which, 2.0)) + off * 0.55;
    let deep = min(min(r - inner - chip, outer - chip - r), edge - 0.045 - chip - off * 0.12);
    let slab = step(0.0, deep) * (1.0 - off);

    // Ink, a lit outer edge, a dark inner one, and cracks across it as the blow gets nearer.
    let ink = step(deep, 0.05);
    let lit = step(outer - 0.13, r);
    let shade = step(r, inner + 0.12);
    let vein = step(abs(noise(p * 5.0 + which * 7.0) - 0.5), 0.035);
    let speck = floor(hash21(floor(p * 8.0) + which) * 3.0) * 0.025;
    var stone = vec3<f32>(0.17, 0.14, 0.12) + speck + lit * 0.20 - shade * 0.08;
    let beat = 0.5 + 0.5 * sin(t * mix(4.0, 16.0, near));
    stone = mix(stone, vec3<f32>(1.0, 0.24, 0.03) * (0.8 + 0.5 * beat), vein * smoothstep(0.15, 0.6, near));
    stone = mix(stone, vec3<f32>(0.012, 0.008, 0.012), ink);
    stone = mix(stone, vec3<f32>(1.6), max(landing * (1.0 - landing) * 4.0, step(0.01, off) * step(off, 0.25)));
    let shown = smoothstep(0.0, 0.08, near) * (1.0 - landing);
    return vec4<f32>(stone, 1.0) * slab * shown;
}

/// Riveted steel, always the same size, so they can be counted. A broken one is flung outwards.
fn worn(uv: vec2<f32>) -> vec4<f32> {
    let had = max(threat.more.y, 1.0);
    let room = threat.more.z;
    let each = mix(0.66, 0.42, room);
    let p = on_texels(uv);
    let r = length(p);
    let turn = atan2(p.x, p.y) / each + had * 0.5;
    let which = floor(turn);
    if turn < 0.0 || turn >= had {
        return vec4<f32>(0.0);
    }
    let off = clamp(which + 1.0 - threat.more.x, 0.0, 1.0);
    let rising = 1.0 - threat.params.x;
    let across = (fract(turn) - 0.5) * each * r;
    let half_width = 0.5 * each * r;
    let inner = mix(1.03, 1.70, room) + off * 0.55 + rising * 0.25;
    let outer = inner + 0.40;
    let deep = min(min(r - inner, outer - r), half_width - 0.04 - abs(across));

    let slab = step(0.0, deep) * (1.0 - off);
    let ink = step(deep, 0.045);
    let lit = step(outer - 0.13, r);
    let shade = step(r, inner + 0.13);
    let rivet = step(length(vec2<f32>(abs(across) - half_width + 0.15, r - inner - 0.20)), 0.045);
    let glint = step(abs(fract(across * 1.1 + r * 0.7 - threat.params.z * 0.16) - 0.5), 0.045);
    var steel = vec3<f32>(0.24, 0.31, 0.40) + lit * vec3<f32>(0.22, 0.25, 0.28) - shade * 0.12;
    steel += rivet * vec3<f32>(0.35, 0.36, 0.34) + glint * 0.16;
    steel = mix(steel, vec3<f32>(0.012, 0.012, 0.02), ink);
    steel = mix(steel, vec3<f32>(1.5), max(step(0.01, off) * step(off, 0.25), step(0.4, rising)));
    return vec4<f32>(steel, 1.0) * slab;
}

/// It lies in front of the creature and opens on whoever is looking.
fn eye(uv: vec2<f32>) -> vec4<f32> {
    let end = threat.shape.w;
    let stopped = clamp(end, 0.0, 1.0) * step(end, 1.0);
    let landing = clamp(end - 1.0, 0.0, 1.0);
    let near = threat.params.x;
    let t = threat.params.z;

    let p = on_texels(uv) - vec2<f32>(0.0, 1.55);
    let open = mix(0.12, 1.0, smoothstep(0.0, 0.85, near)) * (1.0 - smoothstep(0.0, 0.5, stopped));
    let lid = 0.56 * open * (1.0 - pow(abs(p.x) / 1.15, 1.7));
    let deep = lid - abs(p.y);
    let inside = step(0.0, deep) * step(abs(p.x), 1.15);

    let look = vec2<f32>(0.10 * floor(sin(t * 1.7 + threat.params.w * 9.0) * 1.6), 0.0);
    let q = p - look;
    let r = length(q);
    let iris = step(r, 0.42);
    let pupil = step(length(q * vec2<f32>(mix(7.0, 1.9, near), 1.0)), 0.30);
    let ray = step(0.5, fract(atan2(q.y, q.x) / TAU * 14.0));
    let beat = 0.5 + 0.5 * sin(t * mix(4.0, 18.0, near));

    var c = vec3<f32>(0.66, 0.52, 0.36) - step(deep, 0.13) * 0.26;
    let gold = mix(vec3<f32>(0.46, 0.16, 0.005), vec3<f32>(1.0, 0.58, 0.04), 0.35 + 0.35 * ray + 0.3 * near);
    c = mix(c, gold * (1.0 + 0.45 * near * beat), iris);
    c = mix(c, vec3<f32>(0.01, 0.004, 0.01), max(pupil, iris * step(0.375, r)));
    c = mix(c, vec3<f32>(1.3), step(length(q - vec2<f32>(-0.13, -0.13)), 0.07));
    c = mix(c, vec3<f32>(0.015, 0.006, 0.01), step(deep, 0.06));

    // Lashes of light, longer the wider it is.
    let fan = step(fract(atan2(p.y * 1.7, p.x) / TAU * 18.0), 0.22);
    let lash = fan * step(deep, -0.04) * step(-0.05 - 0.30 * near, deep) * step(abs(p.x), 1.35);
    let flash = landing * (1.0 - landing) * 4.0 + (1.0 - smoothstep(0.0, 0.3, stopped)) * step(0.001, stopped);
    let shown = smoothstep(0.0, 0.08, near) * (1.0 - landing) * (1.0 - smoothstep(0.4, 0.6, stopped));
    c = mix(c, vec3<f32>(1.6), clamp(flash, 0.0, 1.0));
    return (vec4<f32>(c, 1.0) * inside + vec4<f32>(heat(0.6) * lash * (0.35 + 0.5 * beat), 0.0)) * shown;
}

/// A bladder that fills until it goes flat by itself, bristling at anybody who aims at it.
fn swell(uv: vec2<f32>) -> vec4<f32> {
    let end = threat.shape.w;
    let flat_out = clamp(end, 0.0, 1.0) * step(end, 1.0);
    let burst = clamp(end - 1.0, 0.0, 1.0);
    let near = threat.params.x;
    let t = threat.params.z;
    let aimed = threat.more.w;

    let p = on_texels(uv);
    let r = length(p);
    let a = atan2(p.y, p.x);
    let wobble = 0.035 * sin(a * 5.0 + t * 4.0) + 0.025 * sin(a * 8.0 - t * 3.0);
    let full = mix(1.08, 1.50, near) + wobble * (1.0 - flat_out) - flat_out * 0.55 + burst * 0.7;
    let turn = a / TAU * 16.0;
    let side = abs(fract(turn) - 0.5) * 2.0;
    let long = (mix(0.14, 0.34, near) + 0.26 * aimed + 0.06 * hash21(vec2<f32>(floor(turn), 1.0))) * (1.0 - flat_out);
    let bag = full - r;
    let thorn = step(bag, 0.0) * step(side, 1.0 + bag / max(long, 0.01)) * step(-long, bag);
    let body = step(0.0, bag) * step(0.93, r);

    // Bubbles coming up through it.
    let cell = floor(p * 3.6);
    let n = hash21(cell);
    let rise = fract(n * 7.0 + t * (0.35 + 0.5 * near));
    let d = length(fract(p * 3.6) - 0.5);
    let bubble = step(d, 0.42 * rise) * step(0.42 * rise - 0.13, d) * step(0.45, n) * (1.0 - flat_out);

    let beat = 0.5 + 0.5 * sin(t * mix(4.0, 9.0, max(near, aimed)));
    let edge = step(bag, 0.10);
    var c = mix(vec3<f32>(0.03, 0.10, 0.01), vec3<f32>(0.10, 0.32, 0.02), smoothstep(0.93, full, r));
    c = mix(c, vec3<f32>(0.45, 0.90, 0.10), max(bubble, edge) * 0.8);
    let spike = mix(vec3<f32>(0.42, 0.85, 0.08), vec3<f32>(1.30, 0.04, 0.02), aimed) * (0.75 + 0.35 * beat);
    c = mix(c, vec3<f32>(1.3, 1.5, 0.8), burst);
    let shown = smoothstep(0.0, 0.10, near) * (1.0 - burst) * (1.0 - flat_out * flat_out);
    return (vec4<f32>(c, 0.85) * body + vec4<f32>(spike, 1.0) * thorn) * shown;
}

/// One thin ring that closes on them, and four small points outside the command wheel. Quiet, with
/// the ground showing through: it stays up for the whole fight.
fn target_ring(uv: vec2<f32>) -> vec4<f32> {
    let near = threat.params.x;
    let t = threat.params.z;
    let p = on_texels(uv) / mix(1.35, 1.0, near * near);
    let r = length(p);

    let red = vec3<f32>(0.66, 0.06, 0.05) * (0.92 + 0.08 * sin(t * 1.6));
    let ink = vec3<f32>(0.03, 0.005, 0.008);

    let ring = step(abs(r - 1.42), 0.06);
    let edge = step(abs(r - 1.42), 0.094);

    // Turned a little at a time, so they are always coming round.
    let spin = floor(t * 3.0) / 3.0 * 0.18;
    let q = abs(vec2<f32>(p.x * cos(spin) + p.y * sin(spin), p.y * cos(spin) - p.x * sin(spin)));
    let along = max(q.x, q.y) - 1.52;
    let wide = min(q.x, q.y);
    let deep = min(along * 0.62 - wide, 0.40 - along);
    let point = step(0.0, deep);

    let lit = max(ring, point * step(0.045, deep));
    let a = max(edge, point) * 0.74;
    return vec4<f32>(mix(ink, red, lit) * a, a) * smoothstep(0.0, 0.3, near);
}

fn mark(uv: vec2<f32>) -> vec4<f32> {
    if is_kind(TARGET) > 0.0 {
        return target_ring(uv);
    }
    if is_kind(WORN) > 0.0 {
        return worn(uv);
    }
    if is_kind(PLATES) > 0.0 {
        return plates(uv);
    }
    if is_kind(EYE) > 0.0 {
        return eye(uv);
    }
    if is_kind(SWELL) > 0.0 {
        return swell(uv);
    }
    return jaws(uv);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    if threat.shape.x > 0.5 {
        let out = mark(in.uv);
        return vec4<f32>(min(out.rgb, vec3<f32>(1.6)), clamp(out.a, 0.0, 1.0));
    }
    let out = fissure(in.uv);
    return vec4<f32>(min(out.rgb, vec3<f32>(1.6)), clamp(out.a, 0.0, 0.8));
}

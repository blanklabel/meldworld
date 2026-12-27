// The floor of a delve (DG-76): the tiles of its look, darker by the walls, and whatever lies
// or runs over them. Everything is worked out at the grain of the sprites, 32 to a world unit.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::globals,
};

struct DelveFloor {
    /// `(least x, least z, width, depth)` of the ground the wall map covers.
    area: vec4<f32>,
    /// How often each of the eight tiles is laid.
    often: array<vec4<f32>, 2>,
    /// `(first of the two tiles laid along a wall, second, how often, seed)`.
    edge: vec4<f32>,
    /// What it is where it is deep, and how much of the floor it hides there.
    deep: vec4<f32>,
    /// What it is where it is thin, and how much it hides there.
    thin: vec4<f32>,
    /// What it shines with by itself, and how strongly.
    glow: vec4<f32>,
    /// `(how much floor stays dry, how wide it lies along a wall, size of a pool, speed)`.
    lie: vec4<f32>,
    /// `(how rough, how rippled, how strong its net of light, how crusted)`. Under 0, the last is
    /// how much weed floats on it.
    nature: vec4<f32>,
    /// `(how raggedly one tile runs into the next, how bright its rings of gold are, 0, 0)`.
    way: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> on: DelveFloor;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var tiles: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var lit: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var sharp: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var walls: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var smooth_sampler: sampler;

const GRAIN: f32 = 32.0;
/// How far from a wall the wall map reaches, in cells.
const REACH: f32 = 2.0;

fn hash(p: vec2<f32>, k: f32) -> f32 {
    var q = fract(vec3<f32>(p.x, p.y, p.x + k * 1.37) * vec3<f32>(0.1031, 0.1030, 0.0973));
    q = q + dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn noise(p: vec2<f32>, k: f32) -> f32 {
    let c = floor(p);
    let f = p - c;
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(hash(c, k), hash(c + vec2<f32>(1.0, 0.0), k), u.x);
    let b = mix(hash(c + vec2<f32>(0.0, 1.0), k), hash(c + vec2<f32>(1.0, 1.0), k), u.x);
    return mix(a, b, u.y);
}

fn from_wall(p: vec2<f32>) -> f32 {
    return textureSampleLevel(walls, smooth_sampler, (p - on.area.xy) / on.area.zw, 0.0).r * REACH;
}

/// Which tile lies on `cell`.
fn tile_of(cell: vec2<f32>) -> f32 {
    let seed = on.edge.w;
    if (from_wall(cell + 0.5) < 0.6 && hash(cell, seed + 3.0) < on.edge.z) {
        return select(on.edge.x, on.edge.y, hash(cell, seed + 4.0) > 0.5);
    }
    var left = hash(cell, seed + 5.0);
    for (var i = 0u; i < 8u; i = i + 1u) {
        left = left - on.often[i / 4u][i % 4u];
        if (left < 0.0) {
            return f32(i);
        }
    }
    return 0.0;
}

fn tile_uv(p: vec2<f32>) -> vec2<f32> {
    let f = clamp(fract(p), vec2<f32>(0.004), vec2<f32>(0.996));
    let stray = vec2<f32>(noise(p * 2.6, 50.0) + 0.5 * noise(p * 9.0, 52.0), noise(p * 2.6, 51.0) + 0.5 * noise(p * 9.0, 53.0)) - 0.75;
    let cell = floor(p + stray * on.way.x);
    return (vec2<f32>(tile_of(cell), 2.0) + f) / 8.0;
}

/// How deep it lies at `p`: under 0 is dry.
fn depth_at(p: vec2<f32>, wall: f32) -> f32 {
    let seed = on.edge.w;
    let q = p / on.lie.z;
    let n = noise(q, seed) * 0.68 + noise(q * 2.7 + 9.0, seed + 1.0) * 0.22 + noise(q * 8.0, seed + 2.0) * 0.10;
    let pool = (n - on.lie.x) * 4.0;
    let along = noise(p * 0.9 + 31.0, seed + 6.0);
    let gutter = (on.lie.y * (0.35 + 1.3 * along) - wall) * 3.0;
    return max(pool, select(-1.0, gutter, on.lie.y > 0.0));
}

/// Wide thin rings, a long way apart and here and there broken: `(gold, how lit)`.
fn inlaid(p: vec2<f32>) -> vec2<f32> {
    let home = floor(p / 9.0);
    var best = vec2<f32>(0.0);
    for (var i = 0; i < 9; i = i + 1) {
        let c = home + vec2<f32>(f32(i % 3 - 1), f32(i / 3 - 1));
        let d = p - (c + 0.2 + 0.6 * vec2<f32>(hash(c, on.edge.w + 70.0), hash(c, on.edge.w + 71.0))) * 9.0;
        let r = 2.2 + 3.6 * hash(c, on.edge.w + 72.0);
        let far = length(d);
        let outer = abs(far - r) < 1.0 / GRAIN;
        let inner = abs(far - r + 0.31) < 0.5 / GRAIN && hash(c, on.edge.w + 73.0) < 0.6;
        let angle = atan2(d.y, d.x) / 6.283 + 0.5;
        let worn = fract(angle + hash(c, on.edge.w + 74.0)) < 0.16;
        if ((outer || inner) && !worn) {
            let catches = max(dot(d / max(far, 0.001), vec2<f32>(-0.6, -0.8)), 0.0);
            best = vec2<f32>(1.0, catches * catches * catches);
        }
    }
    return best;
}

/// The net of light moving water throws on what is under it.
fn net(p: vec2<f32>, t: f32) -> f32 {
    var q = p * 2.1;
    var sum = 0.0;
    for (var i = 0; i < 3; i = i + 1) {
        let k = t * (0.35 + 0.12 * f32(i));
        q = q + vec2<f32>(sin(q.y * 1.7 + k), cos(q.x * 1.5 - k)) * 0.55;
        sum = sum + abs(sin(q.x + k) + cos(q.y - k * 0.8));
        q = vec2<f32>(q.y, -q.x) * 1.12;
    }
    return clamp(1.0 - sum * 0.42, 0.0, 1.0);
}

/// Lily pads, and weed so small that it is only a speckle.
fn afloat(p: vec2<f32>, t: f32, depth: f32) -> vec4<f32> {
    let leaf = vec3<f32>(0.10, 0.20, 0.035);
    let q = p * 1.25;
    let c = floor(q);
    let middle = c + 0.5 + (vec2<f32>(hash(c, 60.0), hash(c, 61.0)) - 0.5) * 0.45 + 0.03 * vec2<f32>(sin(t + c.x * 2.0), cos(t * 0.8 + c.y));
    let d = q - middle;
    let r = 0.13 + 0.16 * hash(c, 62.0);
    let far = length(d);
    let turn = hash(c, 63.0) * 6.283;
    let notch = dot(d / max(far, 0.001), vec2<f32>(cos(turn), sin(turn))) > 0.93;
    if (hash(c, 64.0) < 0.42 && far < r && !notch && depth > 0.12) {
        let vein = step(0.5, fract(atan2(d.y, d.x) * 1.6));
        return vec4<f32>(leaf * (0.95 + 0.30 * vein - 0.45 * step(r - 0.035, far)) + 0.05 * hash(c, 65.0), 1.0);
    }
    let mat = noise(p * 0.75 + 3.0, 66.0) * 0.62 + noise(p * 2.8 + t * 0.02, 67.0) * 0.38;
    let thick = clamp((mat + on.nature.w * -0.25 - 0.62) * 5.0, 0.0, 0.92);
    let speck = hash(floor(p * GRAIN), 68.0);
    return vec4<f32>(leaf * (0.75 + 0.85 * hash(floor(p * GRAIN), 69.0)), step(speck, thick));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let p = (floor(in.world_position.xz * GRAIN) + 0.5) / GRAIN;
    let t = globals.time * on.lie.w;
    let wall = from_wall(p);

    let depth = depth_at(p, wall);
    let wet = depth > 0.0;
    // What is under a rippled surface is seen where it is not.
    var under = p;
    if (wet) {
        let sway = vec2<f32>(sin(p.y * 9.0 + t * 2.1), cos(p.x * 8.0 - t * 1.7)) * on.nature.y;
        under = p + round(sway * 1.6) / GRAIN;
    }
    let uv = tile_uv(under);
    var color = textureSampleLevel(tiles, sharp, uv, 0.0).rgb;
    var shine = textureSampleLevel(lit, sharp, uv, 0.0).rgb;

    if (on.way.y > 0.0) {
        let gold = inlaid(p);
        if (gold.x > 0.0) {
            color = vec3<f32>(0.23, 0.13, 0.025) * (0.8 + 0.8 * gold.y + 0.4 * hash(p * GRAIN, 12.0));
            shine = vec3<f32>(0.09, 0.055, 0.012) * on.way.y * gold.y;
        }
    }

    // Steps, not a smear: a floor this grainy has no soft shadows of its own.
    let foot = floor(clamp(wall / 0.55, 0.0, 1.0) * 4.0 + 0.5 * hash(p * GRAIN, 8.0)) / 4.0;
    color = color * mix(0.50, 1.0, clamp(foot, 0.0, 1.0));

    var rough = 0.95;
    var n = vec3<f32>(0.0, 1.0, 0.0);
    if (wet) {
        let deep = clamp(depth * 0.9, 0.0, 1.0);
        let step_deep = floor(deep * 5.0 + hash(p * GRAIN, 9.0) * 0.7) / 5.0;
        let body = mix(on.thin.rgb, on.deep.rgb, clamp(step_deep, 0.0, 1.0));
        let hides = mix(on.thin.a, on.deep.a, clamp(step_deep, 0.0, 1.0));
        color = mix(color * (0.55 + 0.45 * on.thin.rgb), body, hides);
        shine = shine * (1.0 - hides);

        // A crust: dark plates adrift, with what is under them showing between.
        if (on.nature.w > 0.0) {
            let q = p * 1.5 + vec2<f32>(t * 0.10, t * 0.06);
            let plate = noise(q * 2.2, 40.0) * 0.6 + noise(q * 5.0 + t * 0.05, 41.0) * 0.4;
            let open = floor(clamp((plate - 0.30 * on.nature.w) * 3.2, 0.0, 1.0) * 4.0) / 4.0;
            let beat = 0.85 + 0.15 * sin(t * 1.3 + p.x * 0.8 + p.y * 0.6);
            shine = shine + on.glow.rgb * on.glow.a * open * beat * (0.35 + 0.65 * deep);
            color = mix(color * 0.35, color, open);
        } else {
            shine = shine + on.glow.rgb * on.glow.a * (0.4 + 0.6 * deep);
        }

        var weed = vec4<f32>(0.0);
        if (on.nature.w < 0.0) {
            weed = afloat(p, t, depth);
            color = mix(color, weed.rgb, weed.a);
        }

        let light = net(p, t) * (1.0 - weed.a);
        let bright = step(0.55, light) * 0.6 + step(0.80, light) * 0.6;
        color = color + on.thin.rgb * bright * on.nature.z * 0.55;
        shine = shine + on.thin.rgb * bright * on.nature.z * 0.10;

        // Where it laps at the stone.
        let rim = depth + 0.05 * sin(t * 1.6 + p.x * 2.0 + p.y * 1.4);
        if (rim < 0.10) {
            color = mix(color, on.thin.rgb * 1.25 + 0.06, 0.55 * step(0.02, on.nature.y + on.nature.z));
        }

        let w = vec2<f32>(
            cos(p.x * 6.0 + t * 2.0 + sin(p.y * 3.0 + t)) + 0.6 * cos(p.x * 13.0 - t * 2.6 + p.y * 5.0),
            cos(p.y * 7.0 - t * 1.8 + sin(p.x * 2.6 - t)) + 0.6 * cos(p.y * 11.0 + t * 2.2 - p.x * 4.0),
        );
        n = normalize(vec3<f32>(-w.x * 0.10 * on.nature.y, 1.0, -w.y * 0.10 * on.nature.y));
        rough = mix(mix(0.55, on.nature.x, clamp(deep * 3.0, 0.0, 1.0)), 0.95, weed.a);
    }

    pbr_input.N = n;
    pbr_input.world_normal = n;
    pbr_input.material.perceptual_roughness = rough;
    pbr_input.material.base_color = vec4<f32>(color, 1.0);
    pbr_input.material.emissive = vec4<f32>(shine * 1.6, pbr_input.material.emissive.a);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}

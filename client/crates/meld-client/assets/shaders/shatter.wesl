// The last frame of the map, in pieces that crack and fall (DG-186, `shatter.rs`). Each instance
// is one triangle of an uneven grid.

const COLS: u32 = 8u;
const ROWS: u32 = 5u;
// Where the blow lands, and how hard everything falls, in heights of the picture.
const STRUCK: vec2<f32> = vec2<f32>(0.5, 0.46);
const FALLS: f32 = 8.5;

struct Glass {
    // seconds since it broke, when it starts to fall, when it is gone, width over height
    clock: vec4<f32>,
    // color of the cracks, seed
    crack: vec4<f32>,
};

@group(0) @binding(0) var kept: texture_2d<f32>;
@group(0) @binding(1) var smooth_: sampler;
@group(0) @binding(2) var<uniform> glass: Glass;

struct Piece {
    @builtin(position) at: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) corner: vec3<f32>,
    // how lit this side of it is, how far it has come loose
    @location(2) @interpolate(flat) state: vec2<f32>,
};

fn chance(p: vec2<f32>, salt: f32) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7)) + (salt + glass.crack.w) * 74.7) * 43758.5453);
}

fn corner_of(x: u32, y: u32) -> vec2<f32> {
    let p = vec2<f32>(f32(x), f32(y));
    let inner = vec2<f32>(select(0.0, 1.0, x > 0u && x < COLS), select(0.0, 1.0, y > 0u && y < ROWS));
    let off = (vec2<f32>(chance(p, 1.0), chance(p, 2.0)) - 0.5) * 0.78 * inner;
    return (p + off) / vec2<f32>(f32(COLS), f32(ROWS));
}

fn turned(p: vec2<f32>, a: f32) -> vec2<f32> {
    return vec2<f32>(p.x * cos(a) - p.y * sin(a), p.x * sin(a) + p.y * cos(a));
}

@vertex
fn vertex(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Piece {
    let square = i / 2u;
    let x = square % COLS;
    let y = square / COLS;
    let a = corner_of(x, y);
    let b = corner_of(x + 1u, y);
    let c = corner_of(x + 1u, y + 1u);
    let d = corner_of(x, y + 1u);
    let other = (i % 2u) == 1u;
    var three = array<vec2<f32>, 3>(a, b, c);
    if (chance(vec2<f32>(f32(x), f32(y)), 3.0) < 0.5) {
        if (other) { three = array<vec2<f32>, 3>(a, c, d); }
    } else {
        three = array<vec2<f32>, 3>(a, b, d);
        if (other) { three = array<vec2<f32>, 3>(b, c, d); }
    }
    let wide = vec2<f32>(glass.clock.w, 1.0);
    let middle = (three[0] + three[1] + three[2]) / 3.0;
    let me = vec2<f32>(f32(i), 7.0);
    let away = (middle - STRUCK) * wide;
    let loose = max(glass.clock.x - glass.clock.y - length(away) * 0.13 - chance(me, 4.0) * 0.10, 0.0);
    let tumble = loose * (3.0 + 7.0 * chance(me, 5.0));
    // Smaller at the very end, so that nothing is left hanging.
    let size = 1.0 - smoothstep(glass.clock.z - 0.15, glass.clock.z, glass.clock.x);
    var p = (three[v] - middle) * wide * size;
    p = turned(p, (chance(me, 6.0) - 0.5) * 7.0 * loose);
    let tips = (chance(me, 7.0) - 0.5) * 3.1;
    p = turned(p, tips);
    p.x *= cos(tumble);
    p = turned(p, -tips);
    p += away * loose * 0.9 + vec2<f32>(0.0, 0.5 * FALLS * loose * loose);
    let uv = middle + p / wide;

    var out: Piece;
    out.at = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.uv = three[v];
    out.corner = vec3<f32>(select(0.0, 1.0, v == 0u), select(0.0, 1.0, v == 1u), select(0.0, 1.0, v == 2u));
    out.state = vec2<f32>(0.55 + 0.45 * abs(cos(tumble)), smoothstep(0.0, 0.05, loose));
    return out;
}

@fragment
fn fragment(in: Piece) -> @location(0) vec4<f32> {
    let picture = textureSampleLevel(kept, smooth_, in.uv, 0.0).rgb;
    // Pixels in from the nearest edge.
    let px = in.corner / max(fwidth(in.corner), vec3<f32>(0.00001));
    let edge = 1.0 - smoothstep(0.6, 2.2, min(px.x, min(px.y, px.z)));
    let from_blow = length((in.uv - STRUCK) * vec2<f32>(glass.clock.w, 1.0));
    let reached = 1.0 - smoothstep(-0.04, 0.0, from_blow - glass.clock.x / glass.clock.y * 1.15);
    let shown = max(reached, in.state.y);
    // A bruise of the same color next to each crack.
    let near = (1.0 - smoothstep(0.0, 26.0, min(px.x, min(px.y, px.z)))) * 0.05;
    let lit = picture * in.state.x + glass.crack.rgb * near * shown;
    return vec4<f32>(mix(lit, glass.crack.rgb, edge * shown * 0.85), 1.0);
}

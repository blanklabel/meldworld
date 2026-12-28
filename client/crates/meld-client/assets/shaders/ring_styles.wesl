// How each earned style makes the order wheel and the battle rings. A style is known by its place
// in `meld_proto::styles::STYLES`; 0 is the first one, timber and brass, drawn by each shader
// itself. Every pattern here moves tones about and leaves the colour that says something alone.

import super::ring_texel::{hash, TAU};

const DROWNED_TEMPLE: i32 = 1;
const OVERGROWN_RUIN: i32 = 2;
const BURIED_TOMB: i32 = 3;
const ICE_CAVE: i32 = 4;
const LAVA_CAVE: i32 = 5;
const SWAMP: i32 = 6;
const HOLLOW_TREE: i32 = 7;
const BONE_HIVE: i32 = 8;
const PANOPTICON: i32 = 9;
const MACHINE_WORKS: i32 = 10;
const VELVET_HALL: i32 = 11;
const TERMINA: i32 = 12;
const NESTIPH: i32 = 13;
const SLAKE: i32 = 14;
const OMETUS: i32 = 15;
const ALLFATHER: i32 = 16;

struct Made {
    // The wheel's edge: in shadow, in light, and round the wedge that is lit.
    dim: vec3<f32>,
    trim: vec3<f32>,
    lit: vec3<f32>,
    // A ring's inner rim, and its channel where the pool has gone.
    rim: vec3<f32>,
    hollow: vec3<f32>,
};

fn made(style: i32) -> Made {
    if (style == DROWNED_TEMPLE) {
        return Made(vec3<f32>(0.018, 0.140, 0.115), vec3<f32>(0.075, 0.420, 0.300), vec3<f32>(0.560, 1.000, 0.720),
            vec3<f32>(0.130, 0.640, 0.460), vec3<f32>(0.030, 0.120, 0.190));
    }
    if (style == OVERGROWN_RUIN) {
        return Made(vec3<f32>(0.034, 0.090, 0.018), vec3<f32>(0.125, 0.290, 0.042), vec3<f32>(0.780, 1.000, 0.340),
            vec3<f32>(0.270, 0.140, 0.055), vec3<f32>(0.110, 0.090, 0.050));
    }
    if (style == BURIED_TOMB) {
        return Made(vec3<f32>(0.260, 0.120, 0.018), vec3<f32>(0.700, 0.380, 0.060), vec3<f32>(1.250, 0.950, 0.360),
            vec3<f32>(0.660, 0.370, 0.070), vec3<f32>(0.170, 0.110, 0.055));
    }
    if (style == TERMINA) {
        return Made(vec3<f32>(0.200, 0.095, 0.022), vec3<f32>(0.620, 0.340, 0.070), vec3<f32>(1.250, 1.000, 0.480),
            vec3<f32>(0.600, 0.330, 0.075), vec3<f32>(0.055, 0.066, 0.110));
    }
    if (style == NESTIPH) {
        return Made(vec3<f32>(0.120, 0.130, 0.105), vec3<f32>(0.480, 0.420, 0.270), vec3<f32>(1.150, 1.080, 0.780),
            vec3<f32>(0.420, 0.440, 0.380), vec3<f32>(0.075, 0.055, 0.060));
    }
    if (style == SLAKE) {
        return Made(vec3<f32>(0.330, 0.140, 0.014), vec3<f32>(0.920, 0.500, 0.050), vec3<f32>(1.350, 1.050, 0.420),
            vec3<f32>(0.900, 0.500, 0.060), vec3<f32>(0.095, 0.026, 0.075));
    }
    if (style == OMETUS) {
        return Made(vec3<f32>(0.090, 0.082, 0.070), vec3<f32>(0.460, 0.410, 0.310), vec3<f32>(0.900, 1.250, 1.250),
            vec3<f32>(0.540, 0.480, 0.370), vec3<f32>(0.030, 0.028, 0.048));
    }
    if (style == ALLFATHER) {
        return Made(vec3<f32>(0.026, 0.080, 0.110), vec3<f32>(0.150, 0.390, 0.440), vec3<f32>(0.820, 1.300, 1.260),
            vec3<f32>(0.052, 0.130, 0.180), vec3<f32>(0.022, 0.036, 0.056));
    }
    if (style == ICE_CAVE) {
        return Made(vec3<f32>(0.120, 0.230, 0.350), vec3<f32>(0.440, 0.640, 0.780), vec3<f32>(1.050, 1.200, 1.300),
            vec3<f32>(0.560, 0.680, 0.760), vec3<f32>(0.090, 0.150, 0.270));
    }
    if (style == SWAMP) {
        return Made(vec3<f32>(0.085, 0.090, 0.020), vec3<f32>(0.330, 0.340, 0.070), vec3<f32>(1.050, 1.150, 0.340),
            vec3<f32>(0.250, 0.200, 0.090), vec3<f32>(0.085, 0.078, 0.042));
    }
    if (style == HOLLOW_TREE) {
        return Made(vec3<f32>(0.150, 0.050, 0.014), vec3<f32>(0.620, 0.240, 0.026), vec3<f32>(1.500, 0.880, 0.180),
            vec3<f32>(0.280, 0.120, 0.050), vec3<f32>(0.120, 0.058, 0.034));
    }
    if (style == BONE_HIVE) {
        return Made(vec3<f32>(0.150, 0.090, 0.130), vec3<f32>(0.560, 0.430, 0.300), vec3<f32>(1.350, 1.200, 0.880),
            vec3<f32>(0.720, 0.590, 0.420), vec3<f32>(0.105, 0.050, 0.120));
    }
    if (style == PANOPTICON) {
        return Made(vec3<f32>(0.190, 0.130, 0.045), vec3<f32>(0.720, 0.480, 0.130), vec3<f32>(1.500, 1.200, 0.600),
            vec3<f32>(0.640, 0.590, 0.470), vec3<f32>(0.110, 0.100, 0.085));
    }
    if (style == MACHINE_WORKS) {
        return Made(vec3<f32>(0.055, 0.070, 0.080), vec3<f32>(0.270, 0.330, 0.365), vec3<f32>(0.700, 1.250, 1.300),
            vec3<f32>(0.210, 0.245, 0.265), vec3<f32>(0.058, 0.070, 0.080));
    }
    if (style == VELVET_HALL) {
        return Made(vec3<f32>(0.170, 0.075, 0.062), vec3<f32>(0.680, 0.420, 0.270), vec3<f32>(1.450, 1.150, 0.900),
            vec3<f32>(0.700, 0.480, 0.360), vec3<f32>(0.105, 0.060, 0.076));
    }
    return Made(vec3<f32>(0.160, 0.032, 0.012), vec3<f32>(0.820, 0.135, 0.014), vec3<f32>(1.600, 0.720, 0.140),
        vec3<f32>(0.170, 0.125, 0.145), vec3<f32>(0.120, 0.065, 0.065));
}

// ---------------------------------------------------------------- the wheel --

// Broken plates about `size` texels across: a number of its own for the one `p` is on, and how
// far it is from the crack.
fn plates(p: vec2<f32>, size: f32) -> vec2<f32> {
    let q = p / size;
    let home = floor(q);
    var best = 9.0;
    var next = 9.0;
    var id = 0.0;
    for (var i = -1; i <= 1; i = i + 1) {
        for (var j = -1; j <= 1; j = j + 1) {
            let c = home + vec2<f32>(f32(i), f32(j));
            let d = length(c + vec2<f32>(hash(c), hash(c + 17.3)) - q);
            if (d < best) {
                next = best;
                best = d;
                id = hash(c + 5.1);
            } else if (d < next) {
                next = d;
            }
        }
    }
    return vec2<f32>(id, (next - best) * size);
}

const STONE: vec3<f32> = vec3<f32>(0.018, 0.056, 0.080);

// Courses of blocks seven texels high, each laid half a block along from the last, with the light
// that water throws wandering over them.
fn wet_stone(turn: f32, row: f32, inner: f32, t: f32) -> vec3<f32> {
    let course = floor(row / 7.0);
    let down = row - course * 7.0;
    let round = floor(turn * (inner + (course * 7.0 + 3.5) / 74.0)) + course * 8.0;
    let block = floor(round / 16.0);
    let along = round - block * 16.0;
    if (down < 0.5 || along < 0.5) {
        return vec3<f32>(0.004, 0.012, 0.022);
    }
    var tone = 0.74 + 0.34 * floor(hash(vec2<f32>(block, course)) * 3.0) * 0.5;
    if (down < 1.5 || along < 1.5) {
        tone = tone * 1.55;
    }
    tone = tone * (0.90 + 0.16 * floor(hash(vec2<f32>(round, row)) * 2.0));
    let tick = floor(t * 6.0) / 6.0;
    let ripple = sin(round * 0.21 + tick * 0.7 + 1.7 * sin(row * 0.30 + tick * 0.5))
        + sin(round * 0.13 - tick * 0.5 + row * 0.41);
    if (abs(ripple) < 0.16) {
        return STONE * tone + vec3<f32>(0.020, 0.090, 0.090);
    }
    return STONE * tone;
}

// Flagstones with moss over some of them and ivy grown along the cracks.
fn mossy_stone(p: vec2<f32>) -> vec3<f32> {
    let s = plates(p, 8.0);
    let grain = hash(p);
    let moss = sin(p.x * 0.17 + 1.3 * sin(p.y * 0.4)) + sin(p.y * 0.33 - p.x * 0.09);
    if (s.y < 1.0) {
        return select(vec3<f32>(0.006, 0.010, 0.006), vec3<f32>(0.060, 0.150, 0.020), moss > 0.1 && grain > 0.45);
    }
    var c = vec3<f32>(0.036, 0.050, 0.036) * (0.80 + 0.30 * floor(s.x * 3.0));
    if (s.y < 2.0) {
        c = c * 1.45;
    }
    if (moss > 0.75) {
        c = mix(c, vec3<f32>(0.040, 0.100, 0.014), 0.75) * (0.8 + 0.5 * floor(grain * 2.0));
    }
    return c * (0.92 + 0.14 * floor(grain * 2.0));
}

// Sandstone cut with signs, each the same on its left as on its right, and now and then a light
// that finds the gold left in them.
fn carved_stone(p: vec2<f32>, t: f32) -> vec3<f32> {
    let course = floor(p.y / 8.0);
    let down = p.y - course * 8.0;
    let along = p.x + course * 3.0;
    let sign_at = floor(along / 7.0);
    let k = along - sign_at * 7.0;
    if (down < 0.5) {
        return vec3<f32>(0.030, 0.017, 0.009);
    }
    var c = vec3<f32>(0.150, 0.092, 0.044) * (0.88 + 0.16 * floor(hash(p) * 2.0));
    if (down < 1.5) {
        return c * 1.35;
    }
    let cut = k < 4.5 && down > 1.5 && down < 6.5
        && hash(vec2<f32>(sign_at * 3.0 + abs(k - 2.0), down + course * 11.0)) > 0.46;
    if (cut) {
        let sweep = fract(p.x * 0.006 - floor(t * 10.0) * 0.012);
        return select(c * 0.34, vec3<f32>(0.900, 0.560, 0.130), sweep < 0.05);
    }
    return c;
}

// Clear ice over dark water: big facets, white cracks and a glint here and there.
fn clear_ice(p: vec2<f32>, t: f32) -> vec3<f32> {
    let s = plates(p, 11.0);
    if (s.y < 0.8) {
        return vec3<f32>(0.130, 0.250, 0.400);
    }
    let slope = fract((p.x + p.y * 0.6) * 0.11 + s.x);
    var c = vec3<f32>(0.022, 0.058, 0.140) * (0.72 + 0.26 * floor(s.x * 4.0)) * select(1.0, 1.5, slope < 0.22);
    let star = hash(p + 3.0);
    if (star > 0.988 && fract(star * 91.0 + t * 0.35) < 0.18) {
        c = vec3<f32>(0.800, 0.950, 1.100);
    }
    return c;
}

// A crust that has just gone dark, and what still moves in its cracks.
fn cooled_crust(p: vec2<f32>, t: f32) -> vec3<f32> {
    let s = plates(p, 9.0);
    if (s.y < 1.1) {
        let flow = sin(p.x * 0.16 - floor(t * 8.0) * 0.11 + 1.4 * sin(p.y * 0.5));
        if (flow > 0.55) { return vec3<f32>(1.300, 0.420, 0.050); }
        if (flow > -0.35) { return vec3<f32>(0.620, 0.090, 0.012); }
        return vec3<f32>(0.190, 0.022, 0.010);
    }
    let c = vec3<f32>(0.034, 0.023, 0.029) * (0.75 + 0.28 * floor(s.x * 3.0)) * (0.9 + 0.2 * floor(hash(p) * 2.0));
    return select(c, c * 1.7, s.y < 2.2);
}

// Black water with pads lying on it, and lights that come and go over the peat.
fn still_water(p: vec2<f32>, t: f32) -> vec3<f32> {
    let cell = floor(p / 13.0);
    let at = p - cell * 13.0 - 6.0 + vec2<f32>(hash(cell) * 4.0 - 2.0, hash(cell + 7.7) * 4.0 - 2.0);
    let wide = 2.6 + 2.2 * hash(cell + 3.1);
    let far = length(at);
    let notch = at.x > 0.0 && abs(at.y - at.x * (hash(cell + 9.0) - 0.5)) < 0.8;
    if (hash(cell + 1.7) > 0.22 && far < wide && !notch) {
        let c = vec3<f32>(0.150, 0.190, 0.034) * (0.85 + 0.20 * floor(hash(p) * 2.0));
        return select(c, c * 1.8, far > wide - 1.0 && at.x + at.y < 0.0);
    }
    let light = hash(p + 11.0);
    if (light > 0.986 && fract(light * 77.0 + t * 0.22) < 0.35) {
        return vec3<f32>(0.780, 0.900, 0.240);
    }
    let c = vec3<f32>(0.026, 0.024, 0.013) * (0.90 + 0.20 * floor(hash(p) * 2.0));
    let ripple = sin(p.y * 0.9 + 1.6 * sin(p.x * 0.13 + floor(t * 5.0) * 0.10));
    return select(c, c * 1.9 + vec3<f32>(0.004, 0.010, 0.004), ripple > 0.90);
}

// A trunk cut across: its years, the cracks that ran out as it dried, and amber still creeping
// along them.
fn cut_trunk(p: vec2<f32>, t: f32) -> vec3<f32> {
    let crack_at = floor(p.x / 27.0);
    let off = p.x - crack_at * 27.0 - floor(sin(p.y * 0.5 + crack_at) * 1.5) - 6.0;
    let deep = 10.0 + 16.0 * hash(vec2<f32>(crack_at, 2.0));
    if (abs(off) < 0.6 && p.y < deep) {
        let creep = step_of(p.y - floor(t * 2.0) + crack_at * 9.0, 14.0);
        return select(vec3<f32>(0.018, 0.007, 0.004), vec3<f32>(1.150, 0.520, 0.060), creep < 4.0);
    }
    let year = floor(p.y + 1.6 * sin(p.x * 0.07) + 0.8 * sin(p.x * 0.19 + 2.0));
    let k = step_of(year, 4.0);
    let tone = 0.80 + 0.34 * hash(vec2<f32>(floor(year / 4.0), 6.0));
    let c = vec3<f32>(0.125, 0.052, 0.022) * tone * (0.94 + 0.12 * floor(hash(p) * 2.0));
    return select(select(c, c * 1.45, k > 2.5), c * 0.40, k < 0.5);
}

// Cells, some of them full, and the light in those rising and falling together.
fn comb(p: vec2<f32>, t: f32) -> vec3<f32> {
    let size = vec2<f32>(9.0, 7.8);
    var best = 99.0;
    var next = 99.0;
    var id = 0.0;
    let row = floor(p.y / size.y);
    for (var j = -1; j <= 1; j = j + 1) {
        let r = row + f32(j);
        let shift = select(0.0, 0.5, step_of(r, 2.0) > 0.5);
        let col = floor(p.x / size.x - shift);
        for (var i = 0; i <= 1; i = i + 1) {
            let c = vec2<f32>(col + f32(i), r);
            let d = length((c + vec2<f32>(shift, 0.0)) * size - p);
            if (d < best) {
                next = best;
                best = d;
                id = hash(c + 4.4);
            } else if (d < next) {
                next = d;
            }
        }
    }
    let wall = next - best;
    if (wall < 1.3) {
        return vec3<f32>(0.150, 0.080, 0.175);
    }
    if (id > 0.72) {
        let glow = 0.70 + 0.30 * sin(floor(t * 5.0) * 0.32 + id * 40.0);
        return select(vec3<f32>(0.620, 0.230, 0.022), vec3<f32>(1.050, 0.520, 0.080), best < 1.9) * glow;
    }
    return vec3<f32>(0.034, 0.014, 0.044) * select(1.5, 0.75, wall > 3.0);
}

// Dark flags set with gold eyes, each opening in its own time and looking about.
fn watching_stone(p: vec2<f32>, t: f32) -> vec3<f32> {
    let row = floor(p.y / 12.0);
    let along = p.x + row * 11.0;
    let cell = vec2<f32>(floor(along / 22.0), row);
    let at = vec2<f32>(along - cell.x * 22.0 - 11.0, p.y - row * 12.0 - 6.0);
    let who = hash(cell + 2.3);
    let c = vec3<f32>(0.066, 0.061, 0.052) * (0.86 + 0.22 * floor(who * 3.0) * 0.5) * (0.94 + 0.12 * floor(hash(p) * 2.0));
    if (at.x < -10.5 || at.y < -5.5) {
        return c * 0.30;
    }
    if (who < 0.25) {
        return select(c, c * 1.5, at.x < -9.5 || at.y < -4.5);
    }
    let open = clamp(0.7 + 1.3 * sin(floor(t * 8.0) * 0.07 + who * 44.0), 0.0, 1.0);
    let lid = 4.4 * open * (1.0 - at.x * at.x / 62.0);
    let up = abs(at.y);
    if (abs(at.x) > 7.5 || up > lid + 1.0) {
        return c;
    }
    if (up > lid) {
        return vec3<f32>(0.500, 0.310, 0.075);
    }
    let gaze = at.x - floor(sin(t * 0.5 + who * 20.0) * 2.6 + 0.5);
    if (length(vec2<f32>(gaze, at.y)) < 1.6) {
        return vec3<f32>(0.012, 0.009, 0.006);
    }
    return select(vec3<f32>(0.360, 0.330, 0.240), vec3<f32>(0.900, 0.560, 0.120), length(vec2<f32>(gaze, at.y)) < 3.1);
}

// Iron plates and their rivets, with a grating here and there and something lit running below.
fn deck_plate(p: vec2<f32>, t: f32) -> vec3<f32> {
    let row = floor(p.y / 11.0);
    let along = p.x + row * 6.0;
    let plate = floor(along / 15.0);
    let k = along - plate * 15.0;
    let down = p.y - row * 11.0;
    if (k < 0.5 || down < 0.5) {
        return vec3<f32>(0.008, 0.010, 0.012);
    }
    let which = hash(vec2<f32>(plate, row) + 6.1);
    let c = vec3<f32>(0.044, 0.053, 0.060) * (0.82 + 0.18 * floor(which * 3.0)) * (0.94 + 0.12 * floor(hash(p) * 2.0));
    if (which > 0.74) {
        if (step_of(k, 3.0) < 0.5 || step_of(down, 3.0) < 0.5) {
            return c * 1.5;
        }
        let passes = step_of(floor(t * 9.0) + which * 90.0, 46.0) - k;
        return select(vec3<f32>(0.010, 0.030, 0.036), vec3<f32>(0.120, 0.620, 0.700), passes > 0.0 && passes < 6.0);
    }
    if ((abs(k - 2.0) < 0.5 || abs(k - 13.0) < 0.5) && (abs(down - 2.0) < 0.5 || abs(down - 9.0) < 0.5)) {
        return c * 3.4;
    }
    let tread = step_of(k + select(down, -down, step_of(floor(k / 4.0), 2.0) > 0.5), 4.0) < 0.5 && down > 3.5 && down < 7.5;
    return select(c * select(1.0, 1.5, k < 1.5 || down < 1.5), c * 1.8, tread && k > 3.5 && k < 11.5);
}

// A polished floor of two marbles, with the light of a chandelier sliding over it.
fn ballroom(p: vec2<f32>, t: f32) -> vec3<f32> {
    let cell = floor(p / 7.0);
    let at = p - cell * 7.0;
    let pale = step_of(cell.x + cell.y, 2.0) > 0.5;
    var c = select(vec3<f32>(0.046, 0.022, 0.034), vec3<f32>(0.205, 0.140, 0.125), pale);
    c = c * (0.90 + 0.16 * floor(hash(cell) * 3.0) * 0.5);
    let vein = sin(p.x * 0.31 + p.y * 0.62 + 2.0 * sin(p.y * 0.23 + cell.x));
    if (vein > 0.94) {
        c = c * select(1.7, 0.76, pale);
    }
    if (at.x < 0.5 || at.y < 0.5) {
        c = c * 1.45;
    }
    let slide = fract((p.x + p.y * 1.6) * 0.0095 - floor(t * 8.0) * 0.006);
    return select(c, c * 1.55 + vec3<f32>(0.020, 0.013, 0.010), slide < 0.07);
}

// Her line, all the way round, and the last train on it.
fn night_line(p: vec2<f32>, t: f32) -> vec3<f32> {
    let across = p.y - 11.0;
    let far = abs(across);
    let run = step_of(floor(t * 34.0) - p.x, 226.0);
    if (run < 92.0 && far < 5.5) {
        let k = step_of(run, 23.0);
        if (k > 21.5) {
            return vec3<f32>(0.006, 0.006, 0.010);
        }
        if (run < 2.0) {
            return select(vec3<f32>(0.300, 0.150, 0.030), vec3<f32>(1.300, 1.150, 0.760), far < 2.5);
        }
        if (far > 4.5) {
            return vec3<f32>(0.330, 0.170, 0.035);
        }
        let window = far < 2.5 && step_of(k, 5.0) > 1.5 && k > 2.5 && k < 20.0;
        return select(vec3<f32>(0.034, 0.046, 0.074), vec3<f32>(1.050, 0.560, 0.120), window);
    }
    var c = vec3<f32>(0.026, 0.028, 0.042) * (0.72 + 0.66 * hash(p));
    if (far > 4.5 && far < 5.5) {
        c = vec3<f32>(0.200, 0.250, 0.310) * select(1.0, 0.55, across > 0.0);
    } else if (far < 7.5 && step_of(p.x, 7.0) < 3.0) {
        c = vec3<f32>(0.082, 0.044, 0.024) * (0.85 + 0.30 * floor(hash(vec2<f32>(p.x, 3.0)) * 2.0));
    }
    // The head lamp, on the ground before it.
    let ahead = 226.0 - run;
    if (ahead < 34.0 && far < 3.0 + ahead * 0.24) {
        c = c * (1.0 + 3.4 * (1.0 - ahead / 34.0)) + vec3<f32>(0.060, 0.045, 0.020) * (1.0 - ahead / 34.0);
    }
    return c;
}

// Her garden: pale threads through black earth, and caps that open and draw in as she breathes.
fn grave_garden(p: vec2<f32>, t: f32) -> vec3<f32> {
    let row = floor(p.y / 11.0);
    let along = p.x + row * 10.0;
    let cell = vec2<f32>(floor(along / 17.0), row);
    let who = hash(cell + 8.8);
    let at = vec2<f32>(along - cell.x * 17.0 - 7.0 - floor(who * 3.0), p.y - row * 11.0 - 5.0);
    let breath = 0.5 + 0.5 * sin(floor(t * 6.0) * 0.13 + who * 6.3);
    let wide = 2.4 + 2.5 * breath;
    let far = length(at);
    if (far < wide + 1.0) {
        if (far > wide) {
            return vec3<f32>(0.010, 0.010, 0.009);
        }
        // A cap from above: its dark rim, its pale spots, and the light on its shoulder.
        if (far > wide - 1.0) {
            return vec3<f32>(0.270, 0.195, 0.105);
        }
        if (far < 0.8 || (abs(abs(at.x) - 2.0) < 0.5 && abs(at.y) < 0.6 && wide > 3.6)) {
            return vec3<f32>(1.000, 0.940, 0.720);
        }
        return select(vec3<f32>(0.470, 0.370, 0.215), vec3<f32>(0.660, 0.550, 0.340), at.x + at.y < 0.0);
    }
    let drift = vec2<f32>(p.x + floor(t * 3.0), p.y - floor(t * 2.0));
    if (hash(drift + 4.0) > 0.991) {
        return vec3<f32>(0.720, 0.900, 0.420);
    }
    let s = plates(p, 12.0);
    if (s.y < 0.7) {
        return vec3<f32>(0.062, 0.082, 0.060);
    }
    return vec3<f32>(0.024, 0.026, 0.021) * (0.80 + 0.40 * floor(hash(p) * 2.0)) * (0.9 + 0.3 * s.x);
}

// His table: gold cups on a figured cloth, filled to the brim and never still.
fn laid_table(p: vec2<f32>, t: f32) -> vec3<f32> {
    let row = floor(p.y / 11.0);
    let along = p.x + row * 9.0;
    let cell = floor(along / 18.0);
    let at = vec2<f32>(along - cell * 18.0 - 8.0, p.y - row * 11.0 - 5.0);
    let far = length(at);
    if (far < 4.6) {
        if (far > 3.5) {
            return select(vec3<f32>(0.560, 0.270, 0.026), vec3<f32>(1.200, 0.800, 0.190), at.x + at.y < 0.0);
        }
        let ring = step_of(far * 1.4 - floor(t * 5.0) * 0.35 + hash(vec2<f32>(cell, row)) * 9.0, 5.0);
        return select(vec3<f32>(0.120, 0.006, 0.026), vec3<f32>(0.330, 0.030, 0.080), ring < 1.1 || (at.x < -0.5 && at.x > -2.5 && at.y < -0.5 && at.y > -1.6));
    }
    if (far < 5.8 && at.x + at.y > 0.0) {
        return vec3<f32>(0.018, 0.004, 0.012);
    }
    let v = cos(p.x * 0.349) + cos(p.y * 0.571);
    let c = vec3<f32>(0.066, 0.012, 0.040) * (0.90 + 0.20 * floor(hash(p) * 2.0));
    if (abs(v) > 0.40 && abs(v) < 0.80) {
        let sheen = fract((p.x + p.y) * 0.008 - floor(t * 7.0) * 0.008) < 0.10;
        return select(vec3<f32>(0.118, 0.034, 0.048), vec3<f32>(0.340, 0.160, 0.050), sheen);
    }
    return c;
}

// Time as Ometus keeps it: it runs on, and then some of it is taken back.
fn faltering(t: f32) -> f32 {
    let turn = floor(t / 7.0);
    let into = t - turn * 7.0;
    return turn * 1.6 + select(into, 5.4 - 2.4 * (into - 5.4), into > 5.4);
}

// Rings about one centre, broken, each going its own way, with the light of the first hour in the
// breaks.
fn broken_rings(p: vec2<f32>, t: f32) -> vec3<f32> {
    let ring = floor(p.y / 5.0);
    let down = p.y - ring * 5.0;
    let way = select(-1.0, 1.0, step_of(ring, 2.0) > 0.5);
    let along = p.x + floor(faltering(t) * (3.0 + 2.0 * ring)) * way + ring * 37.0;
    let part = floor(along / 26.0);
    let k = along - part * 26.0;
    let gone = 5.0 + floor(hash(vec2<f32>(part, ring + 4.0)) * 9.0);
    if (k < gone) {
        let deep = select(gone - 1.0 - k, k, way > 0.0);
        if (deep < 2.5 && down > 0.5) {
            return vec3<f32>(0.260, 0.780, 0.820) * (1.0 - 0.38 * floor(deep));
        }
        return select(vec3<f32>(0.005, 0.005, 0.010), vec3<f32>(0.620, 0.760, 0.820), hash(p + 6.0) > 0.965);
    }
    if (down < 0.5) {
        return vec3<f32>(0.005, 0.005, 0.010);
    }
    let c = vec3<f32>(0.072, 0.076, 0.104) * (0.80 + 0.40 * hash(vec2<f32>(part, ring))) * (0.92 + 0.16 * floor(hash(vec2<f32>(along, p.y)) * 2.0));
    if (down < 1.5) {
        return c * 1.9;
    }
    // Hours cut into it, and a few of them still gold.
    if (step_of(k, 6.0) < 0.5 && down < 3.5) {
        return select(c * 0.35, vec3<f32>(0.620, 0.370, 0.080), hash(vec2<f32>(part, floor(k / 6.0) + ring)) > 0.66);
    }
    return select(c, c * 0.6, down > 3.5);
}

// The slimes in him. No red among them: on the wheel that means a strike.
fn jelly(n: f32) -> vec3<f32> {
    if (n < 0.28) { return vec3<f32>(0.420, 0.220, 0.034); }
    if (n < 0.54) { return vec3<f32>(0.230, 0.070, 0.330); }
    if (n < 0.76) { return vec3<f32>(0.060, 0.120, 0.330); }
    return vec3<f32>(0.060, 0.210, 0.040);
}

// His body: goo running down it, and the slimes that made it sunk in the goo, each breathing in its
// own time. One small one goes its own way round.
fn the_heap(p: vec2<f32>, t: f32) -> vec3<f32> {
    let gone = step_of(floor(t * 5.0) - p.x, 260.0);
    let hop = floor(1.4 * abs(sin(floor(t * 8.0) * 0.42)));
    let small = vec2<f32>((gone - 4.0) / 4.2, (p.y - 13.0 + hop) / 3.2);
    let near = length(small);
    if (near < 1.0) {
        if (near > 0.78) { return vec3<f32>(0.012, 0.008, 0.010); }
        if (length(small - vec2<f32>(0.25, -0.35)) < 0.26) { return vec3<f32>(1.500, 1.250, 0.620); }
        return select(vec3<f32>(0.560, 0.330, 0.045), vec3<f32>(1.050, 0.720, 0.150), small.y < 0.1);
    }
    let row = floor(p.y / 9.0);
    let along = p.x + step_of(row, 2.0) * 7.0;
    let cell = vec2<f32>(floor(along / 14.0), row);
    let who = hash(cell + 3.7);
    let wide = 3.0 + floor(who * 3.0) + 0.5 * sin(floor(t * 6.0) * 0.22 + who * 6.3);
    let at = vec2<f32>(along - cell.x * 14.0 - 6.0 - floor(hash(cell + 7.1) * 3.0), p.y - row * 9.0 - 4.0);
    let d = length(at) / min(wide, 4.6);
    if (d < 1.0) {
        let skin = jelly(hash(cell + 1.3));
        if (length(at + vec2<f32>(1.4, 1.4)) < 1.0) { return skin * 2.2 + 0.22; }
        return select(skin, skin * 0.42, at.x * 0.5 + at.y > 1.4);
    }
    // Ropes of it, each running at its own pace.
    let rope = floor(p.x / 3.0);
    let run = step_of(p.y - floor(t * (1.0 + 2.0 * hash(vec2<f32>(rope, 2.0)))) + floor(hash(vec2<f32>(rope, 5.0)) * 23.0), 23.0);
    let goo = vec3<f32>(0.022, 0.062, 0.084);
    if (d < 1.28 && at.y > 0.0) { return goo * 0.36; }
    if (run < 6.0 && step_of(p.x, 3.0) < 1.5) { return goo * select(1.7, 2.9, run > 4.5); }
    return goo * (0.80 + 0.36 * floor(hash(p) * 2.0));
}

// The board of a wedge. `turn` times a radius is texels round the wheel, `row` texels out from
// `inner`, its near wall.
fn board(style: i32, turn: f32, row: f32, inner: f32, t: f32) -> vec3<f32> {
    if (style == DROWNED_TEMPLE) {
        return wet_stone(turn, row, inner, t);
    }
    let p = vec2<f32>(floor(turn * (inner + 0.2)), row);
    if (style == OVERGROWN_RUIN) { return mossy_stone(p); }
    if (style == BURIED_TOMB) { return carved_stone(p, t); }
    if (style == ICE_CAVE) { return clear_ice(p, t); }
    if (style == SWAMP) { return still_water(p, t); }
    if (style == HOLLOW_TREE) { return cut_trunk(p, t); }
    if (style == BONE_HIVE) { return comb(p, t); }
    if (style == PANOPTICON) { return watching_stone(p, t); }
    if (style == MACHINE_WORKS) { return deck_plate(p, t); }
    if (style == VELVET_HALL) { return ballroom(p, t); }
    if (style == TERMINA) { return night_line(p, t); }
    if (style == NESTIPH) { return grave_garden(p, t); }
    if (style == SLAKE) { return laid_table(p, t); }
    if (style == OMETUS) { return broken_rings(p, t); }
    if (style == ALLFATHER) { return the_heap(p, t); }
    return cooled_crust(p, t);
}

// ---------------------------------------------------------------- the rings --

// `n` counted off in `size`s.
fn step_of(n: f32, size: f32) -> f32 {
    return n - floor(n / size) * size;
}

// What a style draws over the pool, in tones. `row` is counted from the rim: five of them.
fn over_pool(style: i32, col: f32, row: f32, t: f32) -> f32 {
    if (style == DROWNED_TEMPLE) {
        // Fish scales, and a glint that swims round them.
        let line = floor((row + 1.0) / 2.0);
        let along = col + line * 3.0;
        let k = step_of(along, 6.0);
        let low = row + 1.0 - line * 2.0 > 0.5;
        if ((!low && k < 0.5) || (low && (abs(k - 1.0) < 0.5 || k > 4.5))) {
            return -1.15;
        }
        let swim = fract(floor(along / 6.0) * 0.077 - floor(t * 8.0) / 8.0 * 0.16 + line * 0.05);
        return select(0.0, 1.1, swim < 0.06);
    }
    if (style == OVERGROWN_RUIN) {
        // A laurel: leaves in pairs off one stem, stirring as a wind goes round.
        let from_stem = abs(row - 2.0);
        if (from_stem < 0.5) {
            return -1.7;
        }
        let k = step_of(col + from_stem * 2.0, 6.0);
        let wind = select(0.0, 1.0, fract(col / 156.0 - floor(t * 7.0) * 0.022) < 0.10);
        return select(select(0.1, 1.2, k > 3.5), -1.9, k < 1.5) + wind;
    }
    if (style == BURIED_TOMB) {
        // The sign for water, over and over, with a bar every so often as on a painted collar.
        let bar = step_of(col, 26.0);
        if (bar < 0.5 || bar > 24.5) {
            return -2.0;
        }
        let k = step_of(col, 4.0);
        let line = 1.0 + select(k, 4.0 - k, k > 2.5);
        return select(0.4, -1.9, abs(row - line) < 0.5);
    }
    if (style == ICE_CAVE) {
        // Cut facets, point up and point down by turns.
        let k = step_of(col, 10.0);
        let up = abs(k - 4.5) * 0.9 < row + 0.3;
        let edge = abs(abs(k - 4.5) * 0.9 - row) < 0.55;
        let which = floor(col / 10.0) * 2.0 + select(0.0, 1.0, up);
        let shine = select(0.0, 1.2, fract(hash(vec2<f32>(which, 2.0)) + floor(t * 5.0) * 0.03) < 0.05);
        return select((hash(vec2<f32>(which, 7.0)) - 0.62) * 2.8, 1.5, edge) + shine;
    }
    if (style == SWAMP) {
        // Pads lying on it, and bubbles that come up between them.
        let pad = floor(col / 13.0);
        let k = col - pad * 13.0 - 5.0 - floor(hash(vec2<f32>(pad, 3.0)) * 3.0);
        let far = length(vec2<f32>(k * 0.62, row - 2.0));
        if (far < 2.3) {
            return select(select(1.3, -1.8, far > 1.55), -1.8, k > 0.5 && abs(row - 2.0) < 0.5);
        }
        let up = hash(vec2<f32>(col, floor(t * 0.7 + hash(vec2<f32>(col, 1.0)))));
        return select(-0.3, 1.8, up > 0.93 && abs(row - 4.0 + floor(fract(t * 0.7 + hash(vec2<f32>(col, 1.0))) * 5.0)) < 0.5);
    }
    if (style == HOLLOW_TREE) {
        // Grain running round, parting at a knot.
        let along = step_of(col, 26.0) - 13.0;
        let knot = length(vec2<f32>(along * 0.55, row - 2.0));
        if (knot < 2.2) {
            return select(select(1.2, -1.8, knot > 0.9), -0.4, knot > 1.7);
        }
        let wave = floor(row + 1.1 * sin(col * 0.24) + 6.5);
        let sheen = select(0.0, 1.0, fract(col / 156.0 + floor(t * 6.0) * 0.015) < 0.08);
        return select(0.5, -1.7, step_of(wave, 3.0) < 0.5) + sheen;
    }
    if (style == BONE_HIVE) {
        // Two rows of cells, and a light that is passed from one to the next.
        let low = row > 2.5;
        let k = step_of(col + select(0.0, 5.0, low), 10.0);
        let dip = select(0.0, 1.0, k > 2.5 && k < 7.5);
        if (k < 0.5 || abs(row - 1.0 - select(2.0 - dip, 1.0 + dip, low)) < 0.5) {
            return -2.0;
        }
        let which = floor((col + select(0.0, 5.0, low)) / 10.0);
        let passed = fract(which * 0.0625 - floor(t * 6.0) * 0.03 + select(0.0, 0.5, low));
        return select(0.2, 1.6, passed < 0.13);
    }
    if (style == PANOPTICON) {
        // Eyes all the way round, and a blink that goes from one to the next.
        let k = step_of(col, 14.0) - 6.5;
        let which = floor(col / 14.0);
        let shut = fract(which * 0.0909 - floor(t * 6.0) * 0.022) < 0.12;
        let up = abs(row - 2.0);
        if (shut) {
            return select(0.2, -1.9, up < 0.5 && abs(k) < 5.0);
        }
        let lid = 2.6 * (1.0 - k * k / 34.0);
        if (abs(k) < 1.0 && up < 0.5) {
            return -2.6;
        }
        return select(select(1.7, -1.8, up > lid - 0.8), 0.0, up > lid + 0.4);
    }
    if (style == MACHINE_WORKS) {
        // Plate bolted to plate, with a lamp run round behind them.
        let k = step_of(col, 13.0);
        if (k < 0.5) {
            return -2.2;
        }
        if ((abs(k - 2.0) < 0.5 || abs(k - 11.0) < 0.5) && (abs(row - 1.0) < 0.5 || abs(row - 3.0) < 0.5)) {
            return 2.0;
        }
        let slot = abs(row - 2.0) < 0.5 && k > 4.5 && k < 8.5;
        let lamp = fract(floor(col / 13.0) * 0.0833 - floor(t * 7.0) * 0.024) < 0.15;
        return select(select(0.2, 0.9, k < 1.5), select(-1.7, 2.4, lamp), slot);
    }
    if (style == VELVET_HALL) {
        // Quilting, a button at every crossing.
        let k = abs(step_of(col, 10.0) - 5.0);
        let from_mid = abs(row - 2.0);
        if ((k < 0.5 && from_mid > 1.5) || (k > 4.5 && from_mid < 0.5)) {
            return 2.2;
        }
        let seam = abs(k - (2.0 - from_mid) * 2.5) < 0.8;
        let sheen = select(0.0, 0.8, fract(col / 156.0 - floor(t * 5.0) * 0.014) < 0.09);
        return select(0.4 + sheen, -1.8, seam);
    }
    if (style == TERMINA) {
        // Rails and sleepers, and a train with its windows lit.
        let run = step_of(floor(t * 15.0) - col, 78.0);
        if (run < 33.0) {
            let k = step_of(run, 11.0);
            if (run < 1.0) {
                return 3.2;
            }
            if (k > 9.5) {
                return -2.4;
            }
            return select(-1.7, 2.7, abs(row - 2.0) < 0.5 && step_of(k, 3.0) > 0.5);
        }
        if (row < 0.5 || row > 3.5) {
            return 1.3;
        }
        return select(0.0, -1.5, step_of(col, 4.0) < 1.5);
    }
    if (style == NESTIPH) {
        // A bed of caps, opening one after another as a breath goes round.
        let which = floor(col / 12.0);
        let k = abs(step_of(col, 12.0) - 5.5);
        let open = 0.5 + 0.5 * sin(floor(t * 6.0) * 0.18 - which * 0.966);
        let wide = 1.6 + 3.4 * open;
        if (row < 2.5 && k < wide - (2.0 - row) * 0.9) {
            return select(select(1.7, 0.9, row > 0.5), -1.9, row > 1.5);
        }
        if (k < 1.0 && row > 1.5) {
            return 1.2;
        }
        let spore = hash(vec2<f32>(col + floor(t * 2.0), row + floor(t * 3.0)));
        return select(-0.5, 2.2, spore > 0.965 && open > 0.6);
    }
    if (style == SLAKE) {
        // A collar: cut stones, and a gold chain from each to the next.
        let k = step_of(col, 13.0) - 6.0;
        let from_mid = row - 2.0;
        let stone = abs(k) / 3.6 + abs(from_mid) / 2.7;
        let glint = select(0.0, 1.3, fract(floor(col / 13.0) * 0.0833 - floor(t * 7.0) * 0.022) < 0.09);
        if (stone < 1.0) {
            return select(select(-0.9, 0.7, k + from_mid < 1.0), 2.2, k + from_mid < -1.5) + glint;
        }
        if (stone < 1.45) {
            return -2.0;
        }
        return select(0.2, select(-1.6, 1.8, step_of(k + 6.0, 3.0) < 1.5), abs(from_mid) < 0.5);
    }
    if (style == OMETUS) {
        // Twelve hours, and a hand that goes on and is taken back.
        let hour = floor(col / 13.0);
        let hand = step_of(faltering(t) * 11.0 - col, 156.0);
        if (hand < 2.0) {
            return 3.0;
        }
        let k = step_of(col, 13.0);
        let marks = 1.0 + step_of(hour, 3.0);
        if (k < marks * 2.0 - 0.5 && step_of(k, 2.0) < 0.5) {
            return -2.3;
        }
        let minute = row > 3.5 && step_of(k, 3.0) < 0.5;
        return select(0.1, -1.4, minute) + select(0.0, 1.5 * (1.0 - hand / 18.0), hand < 18.0);
    }
    if (style == ALLFATHER) {
        // Slimes nose to tail, each one swelling as the one behind it shoves.
        let which = floor(col / 12.0);
        let shove = sin(floor(t * 6.0) * 0.30 - which * 0.966);
        let at = vec2<f32>(step_of(col, 12.0) - 5.5, row - 2.0);
        let d = length(at / vec2<f32>(5.4 + 0.6 * shove, 2.7 + 0.5 * shove));
        if (d > 1.0) { return -1.7; }
        if (at.y < -0.5 && at.x < -1.0 && at.x > -3.6) { return 1.8; }
        return select(0.0, -0.8, at.x * 0.3 + at.y > 1.0);
    }
    // Plates of crust riding on it, bright where they part.
    let s = plates(vec2<f32>(col + floor(row * 0.5), row * 1.3), 6.5);
    return select(-1.5 + 0.6 * floor(s.x * 2.0), 1.6 + 0.5 * sin(t * 2.0 + col * 0.2), s.y < 0.9);
}

// How the rims are worked, in tones.
fn lip(style: i32, col: f32) -> f32 {
    if (style == DROWNED_TEMPLE) {
        // A shell's lip: bright on each curve and dark between two.
        let k = step_of(col, 6.0);
        return select(select(0.0, 1.0, k > 1.5 && k < 4.5), -2.0, k < 0.5);
    }
    if (style == OVERGROWN_RUIN) {
        return (hash(vec2<f32>(floor(col / 3.0), 4.0)) - 0.6) * 1.8;
    }
    if (style == BURIED_TOMB) {
        return select(0.4, -1.4, step_of(col, 6.0) < 0.5);
    }
    if (style == ICE_CAVE) {
        let k = step_of(col, 4.0);
        return select(select(0.0, 1.4, k < 1.5), -1.0, k > 2.5);
    }
    if (style == SWAMP) {
        // Rope.
        let k = step_of(col, 5.0);
        return select(select(-0.4, 1.3, k > 0.5 && k < 2.5), -1.8, k < 0.5);
    }
    if (style == HOLLOW_TREE) {
        return (hash(vec2<f32>(floor(col / 2.0), 8.0)) - 0.5) * 2.4;
    }
    if (style == BONE_HIVE) {
        let k = step_of(col, 7.0);
        return select(select(0.0, 1.0, k > 1.5 && k < 4.5), -1.7, k < 0.5);
    }
    if (style == PANOPTICON) {
        // Beading.
        let k = step_of(col, 4.0);
        return select(select(0.2, 1.4, k > 0.5 && k < 1.5), -1.6, k < 0.5);
    }
    if (style == MACHINE_WORKS) {
        // Teeth.
        return select(-1.3, 0.8, step_of(col, 6.0) < 3.5);
    }
    if (style == VELVET_HALL) {
        // Lace, with a hole in every loop.
        let k = step_of(col, 5.0);
        return select(select(0.9, -1.2, abs(k - 2.0) < 0.5), -1.7, k < 0.5);
    }
    if (style == TERMINA) {
        // Riveted.
        return select(-0.5, 1.5, step_of(col, 4.0) < 1.5);
    }
    if (style == NESTIPH) {
        // Gills.
        return select(0.7, -1.5, step_of(col, 3.0) < 0.5) - 0.7 * hash(vec2<f32>(floor(col / 3.0), 5.0));
    }
    if (style == SLAKE) {
        // A bead, and the ring that holds it from the next.
        let k = step_of(col, 6.0);
        return select(select(select(0.5, -1.2, k < 4.5), 1.5, k < 3.5), -1.9, k < 0.5);
    }
    if (style == OMETUS) {
        // A spine.
        let k = step_of(col, 8.0);
        return select(select(-0.6, 1.2, k < 4.5), -2.0, k < 0.5);
    }
    if (style == ALLFATHER) {
        // Wet: a long light, broken where each drip lets go.
        return select(0.9, -1.1, drip(col) < 3.5) + select(0.0, 1.2, step_of(col, 12.0) > 7.5);
    }
    return select(0.0, -1.6, step_of(col, 12.0) < 0.5);
}

// Whether the inner rim reaches a texel further in here, over the pool.
fn overhangs(style: i32, col: f32) -> bool {
    if (style == OVERGROWN_RUIN) { return sprig(col) < 4.5; }
    if (style == BURIED_TOMB) { return step_of(col, 12.0) > 0.5; }
    if (style == ICE_CAVE) { return step_of(col, 5.0) < 1.5 || step_of(col, 13.0) < 3.5; }
    if (style == LAVA_CAVE) { return abs(step_of(col, 12.0) - 6.0) < 2.5; }
    if (style == SWAMP) { return step_of(col, 17.0) < 5.5; }
    if (style == HOLLOW_TREE) { return step_of(col, 13.0) < 6.5; }
    if (style == BONE_HIVE) { return step_of(col, 7.0) > 0.5 && step_of(col, 7.0) < 4.5; }
    if (style == PANOPTICON) { return step_of(col + 2.0, 14.0) < 3.5; }
    if (style == MACHINE_WORKS) { return step_of(col, 18.0) < 9.5; }
    if (style == VELVET_HALL) { return step_of(col, 5.0) > 0.5; }
    if (style == TERMINA) { return step_of(col, 13.0) < 3.5; }
    if (style == NESTIPH) { return tuft(col) < 4.5; }
    if (style == SLAKE) { return step_of(col, 13.0) < 3.5; }
    if (style == OMETUS) { return step_of(col, 4.0) > 0.5; }
    if (style == ALLFATHER) { return drip(col) < 3.5; }
    return false;
}

// Texels along the leaf nearest `col`, or past it.
fn sprig(col: f32) -> f32 {
    return step_of(col + floor(hash(vec2<f32>(floor(col / 13.0), 9.0)) * 4.0), 13.0);
}

// The same for the caps grown along Nestiph's.
fn tuft(col: f32) -> f32 {
    return step_of(col + floor(hash(vec2<f32>(floor(col / 12.0), 6.0)) * 5.0), 12.0);
}

// Where the All-Father's rim runs.
fn drip(col: f32) -> f32 {
    return step_of(col + floor(hash(vec2<f32>(floor(col / 12.0), 9.0)) * 7.0), 12.0);
}

// What is set into the inner rim: a colour, and 1 where there is one.
fn inlay(style: i32, col: f32, t: f32) -> vec4<f32> {
    if (style == OVERGROWN_RUIN) {
        let k = sprig(col);
        if (k < 4.5) {
            return vec4<f32>(select(vec3<f32>(0.110, 0.240, 0.020), vec3<f32>(0.720, 0.900, 0.160), k < 2.5), 1.0);
        }
    }
    if (style == BURIED_TOMB) {
        let k = step_of(col, 12.0);
        if (k > 0.5 && k < 5.5) {
            // Onyx: red would read as health lost, and blue as a Barrier.
            return vec4<f32>(select(vec3<f32>(0.022, 0.016, 0.030), vec3<f32>(0.110, 0.085, 0.140), k < 2.5), 1.0);
        }
    }
    if (style == LAVA_CAVE && abs(step_of(col, 12.0) - 6.0) < 1.5) {
        let heat = 0.75 + 0.35 * sin(floor(t * 6.0) * 0.5 + col * 0.9);
        return vec4<f32>(vec3<f32>(1.350, 0.360, 0.040) * heat, 1.0);
    }
    if (style == SWAMP) {
        // Toadstools, breathing.
        let k = step_of(col, 17.0);
        if (k < 5.5) {
            let breath = 0.80 + 0.25 * sin(floor(t * 5.0) * 0.35 + floor(col / 17.0) * 1.9);
            return vec4<f32>(select(vec3<f32>(0.170, 0.160, 0.030), vec3<f32>(1.000, 1.020, 0.420) * breath, abs(k - 2.5) < 2.0), 1.0);
        }
    }
    if (style == HOLLOW_TREE) {
        // Amber, lit from behind.
        let k = step_of(col, 13.0);
        if (k < 6.5) {
            let c = select(vec3<f32>(0.950, 0.400, 0.030), vec3<f32>(1.350, 0.950, 0.340), k > 0.5 && k < 2.5);
            return vec4<f32>(select(c, vec3<f32>(0.330, 0.110, 0.012), k > 5.5), 1.0);
        }
    }
    if (style == PANOPTICON) {
        // A gold stud between each eye and the next.
        let k = step_of(col + 2.0, 14.0);
        if (k < 3.5) {
            return vec4<f32>(select(vec3<f32>(0.560, 0.320, 0.060), vec3<f32>(1.300, 0.980, 0.420), abs(k - 1.0) < 0.5), 1.0);
        }
    }
    if (style == MACHINE_WORKS) {
        // Mind the step.
        let k = step_of(col, 18.0);
        if (k < 9.5) {
            return vec4<f32>(select(vec3<f32>(0.016, 0.014, 0.014), vec3<f32>(0.900, 0.540, 0.030), step_of(k, 4.0) < 1.5), 1.0);
        }
    }
    if (style == VELVET_HALL) {
        // Pearls.
        let k = step_of(col, 15.0);
        if (abs(k - 7.0) < 1.5) {
            return vec4<f32>(select(vec3<f32>(0.640, 0.480, 0.460), vec3<f32>(1.300, 1.180, 1.100), k < 7.5), 1.0);
        }
    }
    if (style == TERMINA) {
        // Signals, lit one after another down the line.
        let k = step_of(col, 13.0);
        if (k < 3.5) {
            let lit = step_of(floor(t * 3.0) - floor(col / 13.0), 6.0) < 1.5;
            let c = select(vec3<f32>(0.130, 0.070, 0.024), vec3<f32>(1.500, 1.250, 0.700), lit);
            return vec4<f32>(select(vec3<f32>(0.020, 0.018, 0.024), c, k > 0.5 && k < 2.5), 1.0);
        }
    }
    if (style == NESTIPH) {
        let k = tuft(col);
        if (k < 4.5) {
            return vec4<f32>(select(vec3<f32>(0.330, 0.240, 0.130), vec3<f32>(1.050, 0.930, 0.660), abs(k - 1.5) < 1.2), 1.0);
        }
    }
    if (style == SLAKE) {
        // Amethyst: far enough from the red of health lost and the blue of a Barrier.
        let k = step_of(col, 13.0);
        if (k < 3.5) {
            return vec4<f32>(select(vec3<f32>(0.230, 0.030, 0.270), vec3<f32>(0.900, 0.330, 1.000), k > 0.5 && k < 1.5), 1.0);
        }
    }
    if (style == OMETUS) {
        // Teeth, one in every ten of them gold.
        let k = step_of(col, 4.0);
        if (k > 0.5) {
            let c = select(vec3<f32>(0.640, 0.580, 0.440), vec3<f32>(0.980, 0.600, 0.110), step_of(floor(col / 4.0), 10.0) < 0.5);
            return vec4<f32>(select(c, c * 1.5, k < 1.5), 1.0);
        }
    }
    if (style == ALLFATHER) {
        let k = drip(col);
        if (k < 3.5) {
            let n = hash(vec2<f32>(floor(col / 12.0), 2.0));
            let c = select(select(vec3<f32>(0.520, 0.200, 0.720), vec3<f32>(0.900, 0.520, 0.090), n > 0.35), vec3<f32>(0.320, 0.680, 0.700), n > 0.7);
            return vec4<f32>(select(c * 0.6, c * 1.5, k > 0.5 && k < 1.5), 1.0);
        }
    }
    return vec4<f32>(0.0);
}

// ------------------------------------------------------------ what is banked --

// One held unit. x = tones to add, y = 1 where it is cut away, 2 where it is the style's metal.
// `end` is texels to its nearer end, `row` 1..3 across it.
fn unit(style: i32, end: f32, row: f32, col: f32, t: f32) -> vec2<f32> {
    let outside = row < 1.5 || row > 2.5;
    if (style == DROWNED_TEMPLE) {
        // A pearl, lit on the shoulder toward the light.
        return vec2<f32>(0.4 + select(0.0, 1.6, end > 1.75 && end < 3.6 && row < 2.5), select(0.0, 1.0, end < 1.75 && outside));
    }
    if (style == OVERGROWN_RUIN) {
        // A bud, pointed at both ends, with a seam.
        return vec2<f32>(select(1.0, -0.7, !outside && end > 1.75), select(0.0, 1.0, end < 2.75 && outside));
    }
    if (style == BURIED_TOMB) {
        // A bead capped in gold.
        return vec2<f32>(0.8 + select(0.0, 1.0, row < 1.5), select(0.0, 2.0, end < 1.75));
    }
    if (style == ICE_CAVE) {
        // A crystal, split along its slope into light and dark.
        return vec2<f32>(select(0.0, 2.2, step_of(col + row * 2.0, 6.0) < 2.5), select(0.0, 1.0, end < 1.75 && row > 2.5));
    }
    if (style == SWAMP) {
        // A bubble: bright round the edge, with a glint.
        return vec2<f32>(select(-0.7, 1.0, outside || end < 1.75) + select(0.0, 2.4, end > 1.75 && end < 3.0 && row < 2.5), select(0.0, 1.0, end < 1.75 && outside));
    }
    if (style == HOLLOW_TREE) {
        // A drop, with light lying along its upper side.
        return vec2<f32>(select(-0.5, 1.9, row < 1.5 && end > 2.75), select(0.0, 1.0, end < 1.75 && outside));
    }
    if (style == BONE_HIVE) {
        // A grub: ringed, and working its way along.
        let k = step_of(col + floor(t * 3.0), 4.0);
        return vec2<f32>(select(0.9, -1.4, k < 0.5) + select(0.0, 0.9, row < 1.5), select(0.0, 1.0, end < 1.75 && outside));
    }
    if (style == PANOPTICON) {
        // A lens: dark glass with a lit middle.
        return vec2<f32>(select(-0.7, 2.4, !outside && end > 2.75), select(0.0, 1.0, end < 1.75 && outside));
    }
    if (style == MACHINE_WORKS) {
        // A cell with its two caps, humming.
        let hum = 0.5 * sin(floor(t * 8.0) * 0.8);
        return vec2<f32>(select(0.4, -1.1, step_of(col, 3.0) < 0.5) + select(0.0, 1.3 + hum, !outside), select(0.0, 2.0, end < 1.75));
    }
    if (style == VELVET_HALL) {
        // A cut stone: bright on top, deep below.
        return vec2<f32>(select(select(0.4, 2.2, row < 1.5), -1.2, row > 2.5), select(0.0, 1.0, end < 1.75 && outside));
    }
    if (style == TERMINA) {
        // A headlamp in its housing.
        return vec2<f32>(select(-1.2, 2.6, !outside && end > 1.75), select(0.0, 2.0, end < 1.75 && !outside));
    }
    if (style == NESTIPH) {
        // A chrysalis, bound round, with something moving in it.
        let stir = select(0.0, 1.8, step_of(col - floor(t * 4.0), 9.0) < 2.0 && !outside);
        return vec2<f32>(select(0.7, -1.3, step_of(col + row, 3.0) < 0.5) + stir, select(0.0, 1.0, end < 2.75 && outside));
    }
    if (style == SLAKE) {
        // A stone in a gold claw at each end.
        return vec2<f32>(select(select(0.2, 2.3, row < 1.5), 1.1, !outside && step_of(col, 4.0) < 1.5), select(0.0, 2.0, end < 1.75 && outside));
    }
    if (style == OMETUS) {
        // An hourglass, the sand in it bright.
        return vec2<f32>(select(0.4, 2.4, !outside), select(0.0, 1.0, outside && end > 3.75) + select(0.0, 2.0, end < 0.75));
    }
    if (style == ALLFATHER) {
        // One of them, with its heart lit.
        let beat = select(0.0, 0.8, sin(floor(t * 6.0) * 0.5) > 0.0);
        return vec2<f32>(select(select(-0.9, 0.7, row < 1.5), 2.2 + beat, !outside && end > 2.5), select(0.0, 1.0, end < 1.75 && outside));
    }
    // A coal: crusted over, bright down the middle, breathing.
    return vec2<f32>(select(1.6 + 0.7 * sin(t * 2.4 + col * 0.3), -0.7, outside || end < 1.75), 0.0);
}

// A smooth quantity: how hot this texel burns, 0..3. `away` is texels from the near point less
// how far the pattern has run, `row` 0..2 across.
fn burn(style: i32, away: f32, row: f32, t: f32) -> f32 {
    if (style == DROWNED_TEMPLE) {
        // A running sea: crests that roll toward the end of the pool.
        let foam = step_of(away, 9.0) + row * 1.4;
        return select(select(select(0.0, 1.0, foam > 3.0), 2.0, foam > 5.6), 3.0, foam > 7.6 && foam < 9.4);
    }
    if (style == OVERGROWN_RUIN) {
        // Leaves blown along it.
        let k = step_of(away + row * 2.0, 7.0);
        return select(select(1.0, 2.0, k > 1.5), 3.0, k > 4.5) * select(1.0, 0.0, k < 0.5);
    }
    if (style == BURIED_TOMB) {
        // Arrowheads, one after another.
        let k = step_of(away + abs(row - 1.0) * 2.0, 7.0);
        return select(select(select(0.0, 1.0, k > 1.5), 2.0, k > 3.5), 3.0, k > 5.5);
    }
    if (style == ICE_CAVE) {
        // Splinters that catch the light in turn.
        let shard = floor((away + row * 1.5) / 3.0);
        return floor(hash(vec2<f32>(shard, floor(row * 0.6))) * 2.2) + select(0.0, 1.0, step_of(away + row * 1.5, 3.0) < 1.0);
    }
    if (style == SWAMP) {
        // Marsh gas: long low flames that lean the way it runs.
        let v = sin(away * 0.42 + row * 0.9) + sin(away * 0.19 - row * 0.6 + floor(t * 4.0) * 0.25);
        return clamp(floor(1.6 + v * 1.1), 0.0, 3.0);
    }
    if (style == HOLLOW_TREE) {
        // Sap in long drops, each bright at its head.
        let k = step_of(away + abs(row - 1.0) * 3.0, 12.0);
        return select(select(select(0.0, 1.0, k > 1.5), 2.0, k > 5.5), 3.0, k > 9.5);
    }
    if (style == BONE_HIVE) {
        // A swarm, every one of them on its own line.
        let k = step_of(away + floor(hash(vec2<f32>(row, 3.0)) * 9.0), 9.0);
        return select(select(1.0, 0.0, k > 6.5), 3.0, k > 7.5);
    }
    if (style == PANOPTICON) {
        // A searchlight: hard at the front and gone behind.
        let k = step_of(away, 15.0);
        return select(select(select(0.0, 1.0, k > 4.5), 2.0, k > 9.5), 3.0, k > 12.5);
    }
    if (style == MACHINE_WORKS) {
        // Pistons, one after another down the line.
        let k = step_of(away, 8.0);
        return select(0.0, select(1.0, 3.0, row > 0.5 && row < 1.5), k > 2.5) + select(0.0, 1.0, k > 6.5 && abs(row - 1.0) > 0.5);
    }
    if (style == VELVET_HALL) {
        // Candles, each leaning its own way.
        let k = step_of(away + row * sin(floor(t * 6.0) * 0.9 + floor(away / 6.0)), 6.0);
        return select(select(select(0.0, 1.0, k > 0.5), 2.0, k > 2.0), 3.0, k > 3.5 && row > 0.5);
    }
    if (style == TERMINA) {
        // An engine and its carriages, hottest at the front.
        let k = step_of(away, 24.0);
        let car = step_of(k, 6.0);
        return select(select(1.0, 2.0, k > 11.5), 3.0, k > 17.5) * select(1.0, 0.0, car < 0.8) + select(0.0, 1.0, k < 17.5 && car > 2.5 && row > 0.5 && row < 1.5);
    }
    if (style == NESTIPH) {
        // Roots feeling their way along, bright at the tip.
        let k = step_of(away + floor(sin(away * 0.33 + row * 1.7) * 1.4) + row * 5.0, 14.0);
        return select(select(select(0.0, 1.0, k > 2.5), 2.0, k > 7.5), 3.0, k > 12.0);
    }
    if (style == SLAKE) {
        // Wine poured the length of it, with the light lying along the top.
        let v = sin(away * 0.30 + 0.7 * sin(away * 0.13));
        return clamp(floor(1.7 + v * 0.9 + select(0.0, 1.3, row + 0.6 * v < 0.9)), 1.0, 3.0);
    }
    if (style == OMETUS) {
        // Moments: whole pieces of it that jump, and light in the breaks.
        let slip = floor(hash(vec2<f32>(floor(away / 9.0), floor(faltering(t) * 2.0))) * 3.0);
        let k = step_of(away + slip * select(-1.0, 1.0, row > 1.0), 9.0);
        return select(select(1.0, 2.0, k > 4.5 && row < 1.5), select(0.0, 3.0, slip > 0.5), k < 1.0);
    }
    if (style == ALLFATHER) {
        // Blobs pulled along it, hottest at the heart, drawing together and apart.
        let k = step_of(away, 13.0) - 6.0;
        let wide = 4.6 + 1.6 * sin(floor(t * 6.0) * 0.24 + floor(away / 13.0) * 1.9);
        let d = length(vec2<f32>(k / wide, (row - 1.0) / 1.7));
        return select(select(1.0, 2.0, d < 0.85), 3.0, d < 0.36);
    }
    // Slow bubbles.
    let s = plates(vec2<f32>(away * 0.8, row * 1.4 + floor(t * 3.0) * 0.4), 5.0);
    return select(select(2.0, 1.0, s.y < 1.6), 3.0, s.y > 3.4) * select(1.0, 0.0, s.y < 0.6);
}

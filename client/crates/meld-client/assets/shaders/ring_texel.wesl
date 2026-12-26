// The rings at a fighter's feet, cut into the same texels as the sprites, floors and trees:
// 32 to a world unit, a few flat tones from dark to light, lit from the upper left.

const TAU: f32 = 6.2831853;
const TEXELS_PER_UNIT: f32 = 32.0;
const INK: vec3<f32> = vec3<f32>(0.010, 0.007, 0.016);

struct Texel {
    // Texel centre along the tube, in turns, and which one that is.
    u: f32,
    col: f32,
    // Rows across the half of the tube that can be seen, counted from the outer wall.
    row: f32,
    // How much light falls on it, 0..1.
    lit: f32,
    // A fixed random number of its own.
    grain: f32,
};

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.547);
}

// Which texel of a torus this is. Rows are counted across the tube as the camera sees it, so
// the outline is always on the silhouette.
fn texel_of(uv: vec2<f32>, centre: vec3<f32>, eye: vec3<f32>, major: f32, cols: f32, rows: f32) -> Texel {
    var x: Texel;
    x.col = min(floor(fract(uv.x) * cols), cols - 1.0);
    x.u = (x.col + 0.5) / cols;
    let out = vec3<f32>(cos(x.u * TAU), 0.0, sin(x.u * TAU));
    let to_eye = eye - (centre + out * major);
    let facing = atan2(to_eye.y, dot(to_eye, out));
    let across = sin(uv.y * TAU - facing);
    x.row = clamp(floor((across * 0.5 + 0.5) * rows), 0.0, rows - 1.0);
    let phi = facing + asin((x.row + 0.5) / rows * 2.0 - 1.0);
    let n = out * cos(phi) + vec3<f32>(0.0, sin(phi), 0.0);
    x.lit = clamp(dot(n, normalize(vec3<f32>(-0.40, 0.85, -0.25))), 0.0, 1.0);
    x.grain = hash(vec2<f32>(x.col, x.row));
    return x;
}

// Five steps of one colour: shadows lean violet, lights lean yellow.
fn ramp(base: vec3<f32>, step: f32) -> vec3<f32> {
    let k = clamp(floor(step), 0.0, 4.0);
    if (k < 0.5) { return base * 0.16 + vec3<f32>(0.010, 0.004, 0.034); }
    if (k < 1.5) { return base * 0.36 + vec3<f32>(0.006, 0.002, 0.030); }
    if (k < 2.5) { return base * 0.66; }
    if (k < 3.5) { return base + vec3<f32>(0.05, 0.04, 0.0); }
    return mix(base * 1.35, vec3<f32>(1.25, 1.20, 0.60), 0.34);
}

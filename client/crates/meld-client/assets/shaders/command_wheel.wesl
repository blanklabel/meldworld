// THE ORDERS, AS A WHEEL AROUND THE HERO BEING ASKED FOR THEM.
//
// A ring of wedges lying on the ground at the acting hero's feet, one per verb, with the body
// standing in the middle of it. It is the same object its health ring is — paint on the ground
// the fighter occupies — so the question and the thing being asked are one shape rather than a
// panel somewhere else on the screen.
//
// ⚠️ **IT IS WEDGES, NOT CHIPS.** Floating pills on an arc are five separate objects that
// happen to be near a hero; a divided ring is ONE object that belongs to it, which is what
// makes the hero read as being inside its own menu. UI cannot draw a wedge — a `Node` is an
// alpha-blended rounded rectangle — so the wheel is a ground material and the labels are UI
// text projected onto each wedge, exactly as the health ring's digits are.
//
// ⚠️ **AND IT IS A DISC MESH.** The annulus, the wedges and the gaps between them are all cut
// in the fragment stage, so the count can change with the page without rebuilding geometry.

import bevy_pbr::render::{forward_io::VertexOutput, mesh_functions::get_world_from_local};
import super::ring_texel::{hash, INK, TAU, TEXELS_PER_UNIT};

struct WheelParams {
    // x = how many wedges, y = which one the cursor is on (its index, -1 for none),
    // z = seconds, w = the bearing of wedge 0 in turns, so the wheel can be laid out from
    // whichever direction the camera is looking along.
    params: vec4<f32>,
    // rgb = the acting side's colour, a = the wheel's overall opacity.
    tint: vec4<f32>,
    // x = which wedge the pointer is over (-1 for none), y = how far open the wheel is,
    // z = the player's style, by its place in `meld_proto::styles::STYLES`.
    // ⚠️ **HOVER LIVES HERE, NOT ON A UI PLATE.** The wedge IS the button, so the thing that
    // lights under the cursor has to be the wedge — a rectangle lighting up on top of it is
    // the "five plates parked near a hero" reading this whole file exists to retire.
    state: vec4<f32>,

    // One colour per wedge, in wedge order: what each verb IS. ⚠️ Declaration order is the ABI
    // (`AsBindGroup` packs one `#[uniform(100)]` block in order), so this sits exactly where
    // the Rust puts it.
    hues: array<vec4<f32>, 6>,

    // ⚠️ **THE ORDER OF THESE FIELDS IS THE ABI.** `AsBindGroup` packs one `#[uniform(100)]`
    // struct in DECLARATION order, so a field added here in a different place than in the Rust
    // makes the shader read one member's bytes as another's — which shows up as a wedge in
    // completely the wrong colour and nothing else, no error anywhere.
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> wheel: WheelParams;

// `battle_radial::MESH_RADIUS`, mirrored; a test holds them together.
const MESH_RADIUS: f32 = 0.7;
// The menus' timber and brass (`make_menu_art.py`).
const TIMBER: vec3<f32> = vec3<f32>(0.080, 0.040, 0.026);
const TIMBER_DARK: vec3<f32> = vec3<f32>(0.030, 0.015, 0.013);
const BRASS_DIM: vec3<f32> = vec3<f32>(0.300, 0.140, 0.036);
const BRASS: vec3<f32> = vec3<f32>(0.700, 0.400, 0.110);
const BRASS_LIT: vec3<f32> = vec3<f32>(1.050, 0.760, 0.350);
// The Drowned Temple's wet stone and green bronze, from the same script.
const STONE: vec3<f32> = vec3<f32>(0.018, 0.056, 0.080);
const STONE_DARK: vec3<f32> = vec3<f32>(0.004, 0.012, 0.022);
const BRONZE_DIM: vec3<f32> = vec3<f32>(0.018, 0.140, 0.115);
const BRONZE: vec3<f32> = vec3<f32>(0.075, 0.420, 0.300);
const BRONZE_LIT: vec3<f32> = vec3<f32>(0.560, 1.000, 0.720);
// The band the wedges occupy, as a fraction of the mesh radius. Thick, because a wedge has to
// hold an icon over a word — a thin one is a pie chart with writing on it.
// ⚠️ `battle_radial::W_IN`/`W_OUT` mirror these; a test reads them back out of this file.
const W_IN: f32 = 0.56;
const W_OUT: f32 = 0.97;
// Half the gap between two wedges, in turns. It is what makes them read as separate choices
// rather than as one ring with text on it.
const GAP: f32 = 0.006;

// Courses of blocks seven texels high, each laid half a block along from the last, with the light
// that water throws wandering over them. `turn` times a radius is texels round the wheel.
fn wet_stone(turn: f32, row: f32, t: f32) -> vec3<f32> {
    let course = floor(row / 7.0);
    let down = row - course * 7.0;
    let round = floor(turn * (W_IN + (course * 7.0 + 3.5) / 74.0) / 1.0) + course * 8.0;
    let block = floor(round / 16.0);
    let along = round - block * 16.0;
    if (down < 0.5 || along < 0.5) {
        return STONE_DARK;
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

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let count = max(wheel.params.x, 1.0);
    let cursor = wheel.params.y;
    let t = wheel.params.z;
    let bearing = wheel.params.w;

    // Texels a wheel's radius is worth. They are cut in rings and spokes, as the hoops inside it
    // are: a square grid breaks a curved line one texel wide into dashes.
    let grid = length(get_world_from_local(in.instance_index)[0].xyz) * MESH_RADIUS * TEXELS_PER_UNIT;
    let p = (in.uv - vec2<f32>(0.5, 0.5)) * 2.0;
    let r = length(p);
    if (r < W_IN || r > W_OUT) {
        discard;
    }
    // Measured from the arc nearest the camera, wherever the body is standing.
    let a = fract(atan2(p.x, p.y) / TAU + 1.0 - bearing);
    let slot = floor(a * count);
    // Sector 0 is a hole on purpose, on the far arc: nothing stands between the hero and what
    // it is being pointed at.
    if (slot < 0.5) {
        discard;
    }
    let across = fract(a * count);
    let edge = min(across, 1.0 - across);
    if (edge < GAP * count) {
        discard;
    }

    // Texels in from the nearest side of this wedge.
    let side = (edge / count - GAP) * TAU * r * grid;
    let inset = floor(min(min(r - W_IN, W_OUT - r) * grid, side));
    let chosen = abs(slot - cursor) < 0.5;
    let hovered = abs(slot - wheel.state.x) < 0.5;
    let hue = wheel.hues[i32(slot)].rgb;
    let lit = chosen || hovered;
    // The one Enter would press breathes, in three steps rather than a fade.
    let pulse = select(1.0, 0.86 + 0.14 * floor(1.5 + 1.5 * sin(t * 3.4)) * 0.5, chosen);
    // Lit from the upper left, as every other made thing here is.
    let toward = -p.x * 0.7 - p.y * 0.7;

    let drowned = wheel.state.z > 0.5;
    if (inset < 1.0) {
        return vec4<f32>(INK, wheel.tint.a);
    }
    if (inset < 2.0) {
        if (drowned) {
            let shine = select(BRONZE_DIM, BRONZE, toward > 0.0);
            return vec4<f32>(select(shine, BRONZE_LIT, lit), wheel.tint.a);
        }
        let shine = select(BRASS_DIM, BRASS, toward > 0.0);
        return vec4<f32>(select(shine, BRASS_LIT, lit), wheel.tint.a);
    }
    if (inset < 3.0) {
        return vec4<f32>(INK, 0.96 * wheel.tint.a);
    }
    // The board: planks running round the wheel, one tone apart, with a little grain.
    let row = floor((r - W_IN) * grid);
    let plank = floor(row / 7.0);
    let streak = hash(vec2<f32>(floor(a * TAU * W_OUT * grid / 5.0 + row * 1.7), row));
    var board = select(TIMBER, TIMBER_DARK, row - plank * 7.0 < 0.5);
    board = board * (0.80 + 0.20 * floor(streak * 3.0));
    if (drowned) {
        board = wet_stone(a * TAU * grid, row, t);
    }
    if (chosen) {
        board = mix(board, hue * 0.50, 0.80) * pulse;
    } else if (hovered) {
        board = mix(board, hue * 0.42, 0.65);
    }
    return vec4<f32>(board, 0.96 * wheel.tint.a);
}

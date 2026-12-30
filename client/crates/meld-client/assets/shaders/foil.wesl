// The glint on Epic and Legendary gear (UX-46, `shine.rs`), in pixels the size of the menus'.

import bevy_render::globals::Globals;
import bevy_ui_render::ui_vertex_output::UiVertexOutput;

struct Foil {
    // its color, how strong
    hue: vec4<f32>,
    // seconds between two glints, bands to a glint, how much it twinkles, 0
    way: vec4<f32>,
};

@group(0) @binding(1) var<uniform> globals: Globals;
@group(1) @binding(0) var<uniform> foil: Foil;

const PIXEL: f32 = 2.0;

fn chance(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let cells = max(floor(in.size / PIXEL), vec2<f32>(1.0));
    let cell = floor(in.uv * cells);
    let p = (cell + 0.5) / cells;
    // Clear of the frame round it.
    let rim = step(3.0, min(min(cell.x, cells.x - 1.0 - cell.x), min(cell.y, cells.y - 1.0 - cell.y)));

    // It crosses in the first part of each turn and rests for the remainder.
    let turn = fract(globals.time / foil.way.x);
    let at = turn / 0.30 * 2.6 - 0.8;
    let along = p.x + (1.0 - p.y) * 0.55;
    var a = 0.0;
    if (turn < 0.30) {
        a = 1.0 - step(0.13, abs(along - at));
        if (foil.way.y > 1.5) {
            a = max(a, 0.6 * (1.0 - step(0.045, abs(along - at + 0.27))));
        }
    }
    // Each star is one pixel, then a cross, then gone.
    var star = 0.0;
    if (foil.way.z > 0.0) {
        for (var i = 0; i < 3; i++) {
            let beat = globals.time * 0.8 + f32(i) * 0.37;
            let who = vec2<f32>(floor(beat), f32(i) * 7.0);
            let home = floor((0.18 + 0.64 * vec2<f32>(chance(who), chance(who + 3.1))) * cells);
            let d = abs(cell - home);
            let open = 1.0 - abs(fract(beat) * 2.0 - 1.0);
            let reach = floor(open * 3.4);
            if (open > 0.15 && min(d.x, d.y) < 0.5 && max(d.x, d.y) <= reach) {
                star = max(star, 1.0 - 0.28 * max(d.x, d.y));
            }
        }
    }
    let glow = 0.10 * foil.way.z * (0.6 + 0.4 * sin(globals.time * 1.7));
    let much = max(max(a * foil.hue.w, star * foil.way.z), glow) * rim;
    return vec4<f32>(mix(foil.hue.rgb, vec3<f32>(1.0), max(star, a * 0.35)), much);
}

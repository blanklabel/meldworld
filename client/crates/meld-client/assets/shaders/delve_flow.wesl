// What pours down the walls of a delve: water, lava, sand, resin (DG-76). `uv.x` runs across it
// and `uv.y` down it in world units, so a long fall is not a stretched one.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::globals,
};

struct DelveFlow {
    dark: vec4<f32>,
    /// Its brightest threads. `w` is how fast it falls, in world units a second.
    pale: vec4<f32>,
    /// What it shines with by itself, and how strongly.
    glow: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> on: DelveFlow;

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(vec3<f32>(p.xyx) * 0.1031);
    q = q + dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let across = floor(in.uv.x * 9.0);
    let down = floor(in.uv.y * 32.0) / 32.0;
    let own = hash(vec2<f32>(across, 3.0));
    let fall = down * 1.7 - globals.time * on.pale.w * (0.75 + 0.5 * own);
    let long = floor(fall * 3.0 + own * 7.0);
    let part = fract(fall * 3.0 + own * 7.0);
    let thread = hash(vec2<f32>(across, long)) * 0.65 + 0.35 * (1.0 - part);
    // Paler toward the edges, where it breaks up.
    let edge = abs(in.uv.x - 0.5) * 2.0;
    let k = floor(clamp(thread * 0.9 + edge * edge * 0.25, 0.0, 1.0) * 5.0) / 5.0;
    let color = mix(on.dark.rgb, on.pale.rgb, k);

    pbr_input.material.base_color = vec4<f32>(color, 1.0);
    pbr_input.material.perceptual_roughness = 0.35;
    pbr_input.material.emissive = vec4<f32>(on.glow.rgb * on.glow.a * (0.35 + 0.65 * k), pbr_input.material.emissive.a);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}

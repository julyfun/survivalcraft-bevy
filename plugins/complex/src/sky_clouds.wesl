import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::view,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::main_pass_post_lighting_processing,
};
import constants::MATERIAL_BIND_GROUP;
struct Sky { fog_color: vec4<f32>, parameters: vec4<f32>, sun_dir: vec4<f32> }
@group(MATERIAL_BIND_GROUP) @binding(100) var<uniform> sky: Sky;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    let input = pbr_input_from_standard_material(in, front);
    let direction = normalize(in.world_position.xyz - view.world_position.xyz);
    let sun = normalize(sky.sun_dir.xyz);
    let sunset = 1.0 - smoothstep(0.05, 0.5, abs(sun.y));
    let rim = pow(max(dot(direction, sun), 0.0), 8.0) * sunset;
    let color = input.material.base_color;
    let lit = color.rgb + vec3<f32>(0.32, 0.12, 0.035) * rim * color.a;
    var out: FragmentOutput;
    out.color = vec4<f32>(mix(lit, sky.fog_color.rgb, sky.parameters.x), color.a);
    out.color = main_pass_post_lighting_processing(input, out.color);
    return out;
}

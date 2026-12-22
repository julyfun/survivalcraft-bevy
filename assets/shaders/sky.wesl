import bevy_pbr::render::{
    forward_io::{VertexOutput,FragmentOutput},
    mesh_view_bindings::view,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::main_pass_post_lighting_processing,
};
import constants::MATERIAL_BIND_GROUP;
struct Sky {fog_color:vec4<f32>,parameters:vec4<f32>,sun_dir:vec4<f32>}
@group(MATERIAL_BIND_GROUP) @binding(100) var<uniform> sky:Sky;
@fragment
fn fragment(in:VertexOutput,@builtin(front_facing) front:bool)->FragmentOutput {
    let input=pbr_input_from_standard_material(in,front);
    var out:FragmentOutput;
    out.color=input.material.base_color;
    var fog = sky.parameters.x;
    if sky.parameters.y > 0.0 {
        let elevation = normalize(in.world_position.xyz - view.world_position.xyz).y;
        fog = mix(fog, 1.0, sky.parameters.y * (1.0 - smoothstep(0.0, 0.1, elevation)));
    }
    out.color=vec4<f32>(mix(out.color.rgb,sky.fog_color.rgb,fog),out.color.a);
    out.color=main_pass_post_lighting_processing(input,out.color);
    return out;
}

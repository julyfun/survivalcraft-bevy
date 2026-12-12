import bevy_pbr::render::{
    forward_io::{VertexOutput,FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::main_pass_post_lighting_processing,
};
import constants::MATERIAL_BIND_GROUP;
struct Sky {fog_color:vec4<f32>,parameters:vec4<f32>}
@group(MATERIAL_BIND_GROUP) @binding(100) var<uniform> sky:Sky;
@fragment
fn fragment(in:VertexOutput,@builtin(front_facing) front:bool)->FragmentOutput {
    let input=pbr_input_from_standard_material(in,front);
    var out:FragmentOutput;
    out.color=input.material.base_color;
    out.color=vec4<f32>(mix(out.color.rgb,sky.fog_color.rgb,sky.parameters.x),out.color.a);
    out.color=main_pass_post_lighting_processing(input,out.color);
    return out;
}

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};
@if(WORLD_AVATAR) import package::shaders::world_fog;

// Character preview: alpha blend with default depth test/write and alpha threshold 0.
// Keep Bevy PBR lighting while retaining transparent cutouts and depth writes.
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let pbr_input = pbr_input_from_standard_material(in, is_front);
    if pbr_input.material.base_color.a <= 0.0 { discard; }
    var out: FragmentOutput;
    @if(WORLD_AVATAR) {
        // The world avatar is already shaded using the light of its terrain cell.
        out.color=vec4<f32>(pbr_input.material.base_color.rgb,1.0);
        let air=world_fog::parameters(1.0);
        if air.haze.w>0.0 {
            out.color=world_fog::apply(air,out.color,pbr_input.world_position.xyz,1.0);
        }
    }
    @else {
        out.color=main_pass_post_lighting_processing(pbr_input,apply_pbr_lighting(pbr_input));
    }
    return out;
}

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting,main_pass_post_lighting_processing},
    pbr_types::{STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT,STANDARD_MATERIAL_FLAGS_UNLIT_BIT},
};
import package::shaders::world_fog;
import constants::MATERIAL_BIND_GROUP;
@group(MATERIAL_BIND_GROUP) @binding(100) var<uniform> settings:vec4<f32>;
// Original generic particle batch: premultiplied alpha, alpha threshold zero,
// default depth test/write. SubsystemParticles.Draw applies the shared fog.
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    if pbr_input.material.base_color.a <= settings.x { discard; }
    var out: FragmentOutput;
    if (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT)==0u {out.color=apply_pbr_lighting(pbr_input);}
    else {out.color = pbr_input.material.base_color;}
    if world_fog::enabled() && (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT)!=0u {
        pbr_input.material.flags=pbr_input.material.flags & ~STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
        var alpha=1.0;
        @if(VERTEX_COLORS) {alpha=in.color.a;}
        out.color=world_fog::apply(out.color,pbr_input.world_position.xyz,alpha);
    }
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}

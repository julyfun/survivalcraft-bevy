import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard,apply_pbr_lighting,main_pass_post_lighting_processing},
    pbr_types::{STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT,STANDARD_MATERIAL_FLAGS_UNLIT_BIT},
};
import package::shaders::world_fog;
@fragment
fn fragment(in:VertexOutput,@builtin(front_facing) is_front:bool)->FragmentOutput {
    var sample=in;
    @if(VERTEX_UVS_A && VERTEX_UVS_B) {
        if in.uv_b.x >= 0.0 {
            let half_tile=vec2<f32>((0.5-0.001)/16.0);
            sample.uv=clamp(in.uv,in.uv_b-half_tile,in.uv_b+half_tile);
        }
    }
    var input=pbr_input_from_standard_material(sample,is_front);
    input.material.base_color=alpha_discard(input.material.flags,input.material.alpha_cutoff,input.material.base_color);
    var out:FragmentOutput;
    if (input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT)==0u {out.color=apply_pbr_lighting(input);}
    else {out.color=input.material.base_color;}
    if world_fog::enabled() && (input.material.flags & STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT)!=0u {
        input.material.flags=input.material.flags & ~STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
        var alpha=1.0;
        @if(VERTEX_COLORS) {alpha=in.color.a;}
        out.color=world_fog::apply(out.color,input.world_position.xyz,alpha);
    }
    out.color=main_pass_post_lighting_processing(input,out.color);
    return out;
}

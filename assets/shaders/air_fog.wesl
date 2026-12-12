import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::view,
    pbr_bindings::{material,base_color_texture,base_color_sampler},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard,apply_pbr_lighting,main_pass_post_lighting_processing},
    pbr_types::{pbr_input_new,STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT,STANDARD_MATERIAL_FLAGS_UNLIT_BIT},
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
    @if(SCB_UNLIT_TERRAIN)
    var input=pbr_input_new();
    @else
    var input=pbr_input_from_standard_material(sample,is_front);
    @if(SCB_UNLIT_TERRAIN) {
        input.world_position=in.world_position;
        input.frag_coord=in.position;
        input.material.flags=material.flags;
        input.material.alpha_cutoff=material.alpha_cutoff;
        @if(VERTEX_COLORS) {input.material.base_color=in.color;}
        input.material.base_color*=material.base_color;
        input.material.base_color*=textureSampleBias(base_color_texture,base_color_sampler,sample.uv,view.mip_bias);
    }
    input.material.base_color=alpha_discard(input.material.flags,input.material.alpha_cutoff,input.material.base_color);
    var out:FragmentOutput;
    out.color=input.material.base_color;
    @if(!SCB_UNLIT_TERRAIN)
    if (input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT)==0u {out.color=apply_pbr_lighting(input);}
    let air=world_fog::parameters(material.base_color.a);
    if air.haze.w>0.0 && (input.material.flags & STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT)!=0u {
        input.material.flags=input.material.flags & ~STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
        var alpha=1.0;
        @if(VERTEX_COLORS) {alpha=in.color.a;}
        out.color=world_fog::apply(air,out.color,input.world_position.xyz,alpha);
    }
    out.color=main_pass_post_lighting_processing(input,out.color);
    return out;
}

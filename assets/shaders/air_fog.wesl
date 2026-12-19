import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_functions::get_tag,
    mesh_view_bindings::view,
    pbr_bindings::{material,base_color_texture,base_color_sampler},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard,apply_pbr_lighting,main_pass_post_lighting_processing},
    pbr_types::{pbr_input_new,STANDARD_MATERIAL_FLAGS_BASE_COLOR_TEXTURE_BIT,STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT,STANDARD_MATERIAL_FLAGS_UNLIT_BIT},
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
    var unlit=false;
    @if(SCB_UNLIT_TERRAIN) {unlit=true;}
    @else {unlit=(material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT)!=0u;}
    var input=pbr_input_new();
    var out:FragmentOutput;
    var vertex_alpha=1.0;
    @if(VERTEX_COLORS) {vertex_alpha=in.color.a;}
    var air=world_fog::parameters(material.base_color.a);
    @if(SCB_TERRAIN && VERTEX_OUTPUT_INSTANCE_INDEX) {
        let haze_end=bitcast<f32>(get_tag(in.instance_index));
        if haze_end>0.0 && air.haze.y>0.0 {
            let end=min(haze_end,air.haze.x+1.0/air.haze.y);
            air.haze.x=min(air.haze.x,end-1.0);
            air.haze.y=1.0/(end-air.haze.x);
        }
    }
    let model=!unlit && air.layer.w>0.5;
    if unlit || model {
        input.world_position=in.world_position;
        input.frag_coord=in.position;
        input.material.flags=material.flags;
        input.material.alpha_cutoff=material.alpha_cutoff;
        var v_color=vec4<f32>(1.0);
        @if(VERTEX_COLORS) {v_color=in.color;}
        var tex=vec4<f32>(1.0);
        @if(SCB_UNLIT_TERRAIN) {
            tex=textureSampleBias(base_color_texture,base_color_sampler,sample.uv,view.mip_bias);
        } @else {
            @if(VERTEX_UVS_A) {
                if (material.flags & STANDARD_MATERIAL_FLAGS_BASE_COLOR_TEXTURE_BIT)!=0u {
                    tex=textureSampleBias(base_color_texture,base_color_sampler,sample.uv,view.mip_bias);
                }
            }
        }
        let alpha=v_color.a*material.base_color.a*tex.a;
        var srgb=world_fog::multiply_srgb(v_color.rgb,material.base_color.rgb)*world_fog::linear_to_srgb(tex.rgb);
        if model {srgb*=world_fog::model_shade(in.world_normal);}
        out.color=alpha_discard(input.material.flags,input.material.alpha_cutoff,vec4<f32>(srgb,alpha));
        if air.haze.w>0.0 && (input.material.flags & STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT)!=0u {
            input.material.flags=input.material.flags & ~STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
            out.color=world_fog::apply_srgb(air,out.color,input.world_position.xyz,vertex_alpha);
        }
        out.color=vec4<f32>(world_fog::srgb_to_linear(out.color.rgb),out.color.a);
    } else {
        @if(!SCB_UNLIT_TERRAIN) {
            input=pbr_input_from_standard_material(sample,is_front);
            input.material.base_color=alpha_discard(input.material.flags,input.material.alpha_cutoff,input.material.base_color);
            out.color=apply_pbr_lighting(input);
            if air.haze.w>0.0 && (input.material.flags & STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT)!=0u {
                input.material.flags=input.material.flags & ~STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
                out.color=world_fog::apply(air,out.color,input.world_position.xyz,vertex_alpha);
            }
        }
    }
    out.color=main_pass_post_lighting_processing(input,out.color);
    return out;
}

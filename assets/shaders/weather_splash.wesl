import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::view,
    pbr_bindings::{material,base_color_texture,base_color_sampler},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting,main_pass_post_lighting_processing},
    pbr_types::{pbr_input_new,STANDARD_MATERIAL_FLAGS_BASE_COLOR_TEXTURE_BIT,STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT,STANDARD_MATERIAL_FLAGS_UNLIT_BIT},
};
import package::shaders::world_fog;
import constants::MATERIAL_BIND_GROUP;
@group(MATERIAL_BIND_GROUP) @binding(100) var<uniform> settings:vec4<f32>;
// Original generic particle batch: premultiplied alpha, alpha threshold zero,
// default depth test/write. Particle rendering applies the shared fog.
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var out: FragmentOutput;
    var vertex_alpha = 1.0;
    @if(VERTEX_COLORS) { vertex_alpha = in.color.a; }
    if (material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) != 0u {
        var pbr_input = pbr_input_new();
        pbr_input.world_position = in.world_position;
        pbr_input.frag_coord = in.position;
        pbr_input.material.flags = material.flags;
        var v_color = vec4<f32>(1.0);
        @if(VERTEX_COLORS) { v_color = in.color; }
        var tex = vec4<f32>(1.0);
        @if(VERTEX_UVS_A) {
            if (material.flags & STANDARD_MATERIAL_FLAGS_BASE_COLOR_TEXTURE_BIT) != 0u {
                tex = textureSampleBias(base_color_texture, base_color_sampler, in.uv, view.mip_bias);
            }
        }
        let alpha = v_color.a * material.base_color.a * tex.a;
        if alpha <= settings.x { discard; }
        let srgb = world_fog::multiply_srgb(v_color.rgb, material.base_color.rgb) * world_fog::linear_to_srgb(tex.rgb);
        out.color = vec4<f32>(srgb, alpha);
        let air = world_fog::parameters(material.base_color.a);
        if air.haze.w > 0.0 && (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT) != 0u {
            pbr_input.material.flags = pbr_input.material.flags & ~STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
            out.color = world_fog::apply_srgb(air, out.color, pbr_input.world_position.xyz, vertex_alpha);
        }
        out.color = vec4<f32>(world_fog::srgb_to_linear(out.color.rgb), out.color.a);
        out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    } else {
        var pbr_input = pbr_input_from_standard_material(in, is_front);
        if pbr_input.material.base_color.a <= settings.x { discard; }
        out.color = apply_pbr_lighting(pbr_input);
        let air = world_fog::parameters(material.base_color.a);
        if air.haze.w > 0.0 && (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT) != 0u {
            pbr_input.material.flags = pbr_input.material.flags & ~STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
            out.color = world_fog::apply(air, out.color, pbr_input.world_position.xyz, vertex_alpha);
        }
        out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    }
    return out;
}

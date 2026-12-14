import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::view,
    pbr_bindings::{material,base_color_texture,base_color_sampler},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};
@if(WORLD_AVATAR) import package::shaders::world_fog;

// Character preview: alpha blend with default depth test/write and alpha threshold 0.
// Keep Bevy PBR lighting while retaining transparent cutouts and depth writes.
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var out: FragmentOutput;
    @if(WORLD_AVATAR) {
        let tex = textureSampleBias(base_color_texture, base_color_sampler, in.uv, view.mip_bias);
        if tex.a * material.base_color.a <= 0.0 { discard; }
        let n = normalize(in.world_normal);
        let diffuse = 0.5 + max(dot(n, vec3<f32>(0.12, 0.25, 0.34)), 0.0)
                          + max(dot(n, vec3<f32>(-0.12, 0.25, -0.34)), 0.0);
        let srgb = world_fog::multiply_srgb(material.base_color.rgb, tex.rgb) * diffuse;
        out.color = vec4<f32>(srgb, 1.0);
        let air = world_fog::parameters(1.0);
        if air.haze.w > 0.0 {
            out.color = world_fog::apply_srgb(air, out.color, in.world_position.xyz, 1.0);
        }
        out.color = vec4<f32>(world_fog::srgb_to_linear(out.color.rgb), 1.0);
    }
    @else {
        let pbr_input = pbr_input_from_standard_material(in, is_front);
        if pbr_input.material.base_color.a <= 0.0 { discard; }
        out.color = main_pass_post_lighting_processing(pbr_input, apply_pbr_lighting(pbr_input));
    }
    return out;
}

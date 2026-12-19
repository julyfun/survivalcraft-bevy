import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_functions::get_tag,
    mesh_view_bindings::view,
};
import constants::MATERIAL_BIND_GROUP;
import package::shaders::world_fog;

@group(MATERIAL_BIND_GROUP) @binding(0) var atlas: texture_2d<f32>;
@group(MATERIAL_BIND_GROUP) @binding(1) var atlas_sampler: sampler;
@group(MATERIAL_BIND_GROUP) @binding(2) var<uniform> alpha_cutoff: f32;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    var uv = in.uv;
    @if(VERTEX_UVS_B) { uv = world_fog::tile_uv(uv, in.uv_b); }
    var vertex_color = vec4<f32>(1.0);
    @if(VERTEX_COLORS) { vertex_color = in.color; }
    let tex = textureSampleBias(atlas, atlas_sampler, uv, view.mip_bias);
    @if(MAY_DISCARD) {
        if vertex_color.a * tex.a < alpha_cutoff { discard; }
    }

    var air = world_fog::shared_fog;
    @if(VERTEX_OUTPUT_INSTANCE_INDEX) {
        let haze_end = bitcast<f32>(get_tag(in.instance_index));
        if haze_end > 0.0 && air.haze.y > 0.0 {
            let end = min(haze_end, air.haze.x + 1.0 / air.haze.y);
            air.haze.x = min(air.haze.x, end - 1.0);
            air.haze.y = 1.0 / (end - air.haze.x);
        }
    }
    let light = world_fog::linear_to_srgb(vertex_color.rgb);
    var color = vec4<f32>(light * world_fog::linear_to_srgb(tex.rgb), 1.0);
    if air.haze.w > 0.0 {
        color = world_fog::apply_srgb(air, color, in.world_position.xyz, vertex_color.a);
    }
    return vec4<f32>(world_fog::srgb_to_linear(color.rgb), color.a);
}

import bevy_pbr::render::{
    mesh_functions,
    mesh_view_bindings::view,
    view_transformations::position_world_to_clip,
};
import constants::MATERIAL_BIND_GROUP;
import package::shaders::world_fog;

@group(MATERIAL_BIND_GROUP) @binding(0) var atlas: texture_2d<f32>;
@group(MATERIAL_BIND_GROUP) @binding(1) var atlas_sampler: sampler;
@group(MATERIAL_BIND_GROUP) @binding(2) var<uniform> alpha_cutoff: f32;

struct TerrainVertex {
    @builtin(instance_index) instance: u32,
    @location(0) position: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @if(TERRAIN_LIGHT) @location(5) target_color: vec4<f32>,
    @if(TERRAIN_LIGHT) @location(6) previous_color: vec4<f32>,
}

@vertex
fn vertex(v: TerrainVertex) -> world_fog::TerrainSurface {
    let transform = mesh_functions::get_world_from_local(v.instance);
    let world = mesh_functions::mesh_position_local_to_world(transform, vec4<f32>(v.position, 1.0));
    let tag = mesh_functions::get_tag(v.instance);
    var color = vec4<f32>(1.0);
    @if(TERRAIN_LIGHT) {
        let weight = f32(tag & 255u) / 255.0;
        let rgb = mix(v.target_color.rgb, v.previous_color.rgb, weight);
        color = vec4<f32>(world_fog::srgb_to_linear(rgb), v.target_color.a);
    }
    return world_fog::TerrainSurface(position_world_to_clip(world.xyz), world.xyz, v.uv, color, bitcast<f32>(tag & ~255u));
}

@fragment
fn fragment(in: world_fog::TerrainSurface) -> @location(0) vec4<f32> {
    let tex = textureSampleBias(atlas, atlas_sampler, in.uv, view.mip_bias);
    @if(MAY_DISCARD) {
        if in.color.a * tex.a < alpha_cutoff { discard; }
    }

    let air = world_fog::terrain_fog(in);
    let light = world_fog::linear_to_srgb(in.color.rgb);
    var color = vec4<f32>(light * world_fog::linear_to_srgb(tex.rgb), 1.0);
    if air.haze.w > 0.0 {
        color = world_fog::apply_srgb(air, color, in.world, in.color.a);
    }
    return vec4<f32>(world_fog::srgb_to_linear(color.rgb), color.a);
}

import bevy_pbr::render::mesh_view_bindings::view;
import constants::MATERIAL_BIND_GROUP;
import package::shaders::{terrain_sun, village_air, world_fog};

@group(MATERIAL_BIND_GROUP) @binding(0) var atlas: texture_2d<f32>;
@group(MATERIAL_BIND_GROUP) @binding(1) var atlas_sampler: sampler;
@group(MATERIAL_BIND_GROUP) @binding(2) var<uniform> alpha_cutoff: f32;

@fragment
fn fragment(in: world_fog::TerrainSurface) -> @location(0) vec4<f32> {
    let normal = terrain_sun::normal(in.world);
    let tex = textureSampleBias(atlas, atlas_sampler, in.uv, view.mip_bias);
    @if(MAY_DISCARD) {
        if in.color.a * tex.a < alpha_cutoff { discard; }
    }
    let air = world_fog::terrain_fog(in);
    let visibility = terrain_sun::read_sun_shadow(in.world, normal, in.position.xy);
    return village_air::shade(world_fog::multiply_srgb(in.color.rgb, tex.rgb), in.world,
        normal, visibility, air, in.color.a);
}

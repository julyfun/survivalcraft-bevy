import bevy_pbr::render::mesh_view_bindings::{globals, view};
import constants::MATERIAL_BIND_GROUP;
import package::shaders::{world_fog, reflection};

@group(MATERIAL_BIND_GROUP) @binding(0) var atlas: texture_2d<f32>;
@group(MATERIAL_BIND_GROUP) @binding(1) var atlas_sampler: sampler;
@group(MATERIAL_BIND_GROUP) @binding(2) var<uniform> alpha_cutoff: f32;

fn foliage_sway(world: vec3<f32>, weight: f32, time: f32) -> vec3<f32> {
    // Continuous world-space wave field so neighboring leaf corners move together with no seams.
    let gust = 0.70 + 0.30 * sin(time * 0.65 + world.x * 0.11 - world.z * 0.09);
    let phase = world.x * 0.85 + world.z * 0.65 + world.y * 0.45;
    let dx = (sin(time * 1.90 + phase) + 0.35 * sin(time * 3.10 + phase * 1.7)) * 0.062;
    let dz = (cos(time * 1.55 + phase * 0.9) + 0.30 * sin(time * 2.65 - phase * 1.3)) * 0.048;
    let dy = sin(time * 2.20 + phase * 1.2) * 0.016;
    return world + vec3<f32>(dx, dy, dz) * (weight * gust);
}

@vertex
fn vertex(v: world_fog::TerrainVertex) -> world_fog::TerrainSurface {
    var world = world_fog::terrain_world(v);
    @if(TERRAIN_LIGHT) {
        if v.target_color.a >= 0.5 && v.target_color.a < 0.999 {
            let sway = saturate((1.0 - v.target_color.a) * (255.0 / 127.0));
            world = foliage_sway(world, sway, globals.time);
        }
    }
    return world_fog::terrain_surface(v, world);
}

@fragment
fn fragment(in: world_fog::TerrainSurface) -> @location(0) vec4<f32> {
    let tex = textureSampleBias(atlas, atlas_sampler, in.uv, view.mip_bias);
    // Discard underwater terrain and kelp only while rendering the mirrored camera (placed below sea level).
    if reflection::is_mirror_view(view.world_position.y) && in.world.y < reflection::reflection_data.params.x - 0.05 {
        discard;
    }
    @if(MAY_DISCARD) {
        if in.color.a * tex.a < alpha_cutoff { discard; }
    }

    let air = world_fog::terrain_fog(in);
    let lit = world_fog::linear_to_srgb(in.color.rgb) * world_fog::linear_to_srgb(tex.rgb);
    var color = vec4<f32>(lit, 1.0);
    if air.haze.w > 0.0 {
        color = world_fog::apply_srgb(air, color, in.world, in.color.a);
    }
    return vec4<f32>(world_fog::srgb_to_linear(color.rgb), color.a);
}

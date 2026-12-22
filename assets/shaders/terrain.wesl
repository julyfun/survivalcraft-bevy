import bevy_pbr::render::{
    mesh_view_bindings::{lights, view},
    shadows::fetch_directional_shadow,
};
import constants::MATERIAL_BIND_GROUP;
import package::shaders::world_fog;

@group(MATERIAL_BIND_GROUP) @binding(0) var atlas: texture_2d<f32>;
@group(MATERIAL_BIND_GROUP) @binding(1) var atlas_sampler: sampler;
@group(MATERIAL_BIND_GROUP) @binding(2) var<uniform> alpha_cutoff: f32;
struct ReflectionUniform {
    view_proj: mat4x4<f32>,
    params: vec4<f32>,
}
@group(MATERIAL_BIND_GROUP) @binding(105) var<uniform> reflection_data: ReflectionUniform;

@vertex
fn vertex(v: world_fog::TerrainVertex) -> world_fog::TerrainSurface {
    return world_fog::terrain_surface(v, world_fog::terrain_world(v));
}

@fragment
fn fragment(in: world_fog::TerrainSurface) -> @location(0) vec4<f32> {
    // Discard underwater terrain and kelp only while rendering the mirrored camera (placed below sea level).
    if reflection_data.params.y > 0.5 && view.world_position.y < reflection_data.params.x && in.world.y < reflection_data.params.x - 0.05 {
        discard;
    }
    let tex = textureSampleBias(atlas, atlas_sampler, in.uv, view.mip_bias);
    @if(MAY_DISCARD) {
        if in.color.a * tex.a < alpha_cutoff { discard; }
    }

    let air = world_fog::terrain_fog(in);
    let light = world_fog::linear_to_srgb(in.color.rgb);
    var lit = light * world_fog::linear_to_srgb(tex.rgb);
    // Uniform across draw calls; only samples when a shadow-casting directional light is active.
    let face_cross = cross(dpdy(in.world), dpdx(in.world));
    let face_len = length(face_cross);
    if face_len > 1e-6 {
        let face_normal = face_cross / face_len;
        let view_z = dot(view.world_from_view[2].xyz, in.world - view.world_position.xyz);
        for (var i = 0u; i < lights.n_directional_lights; i++) {
            let sun = lights.directional_lights[i];
            if (sun.flags & 1u) != 0u && sun.direction_to_light.y > 0.0 && dot(face_normal, sun.direction_to_light) > 0.0 {
                let shadow = fetch_directional_shadow(i, vec4<f32>(in.world, 1.0), face_normal, view_z, in.position.xy);
                let day = smoothstep(0.0, 0.25, sun.direction_to_light.y);
                let far_bound = sun.cascades[0].far_bound;
                let coverage = 1.0 - smoothstep(far_bound * 0.7, far_bound, -view_z);
                lit *= mix(1.0, mix(0.82, 1.0, shadow), day * coverage);
                break;
            }
        }
    }
    var color = vec4<f32>(lit, 1.0);
    if air.haze.w > 0.0 {
        color = world_fog::apply_srgb(air, color, in.world, in.color.a);
    }
    return vec4<f32>(world_fog::srgb_to_linear(color.rgb), color.a);
}

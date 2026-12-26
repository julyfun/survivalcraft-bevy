import bevy_pbr::render::{
    mesh_view_bindings::{globals, lights, view},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    shadows,
};
import constants::MATERIAL_BIND_GROUP;
import package::shaders::{complex_atmosphere, reflection, world_fog};

@group(MATERIAL_BIND_GROUP) @binding(0) var atlas: texture_2d<f32>;
@group(MATERIAL_BIND_GROUP) @binding(1) var atlas_sampler: sampler;
@group(MATERIAL_BIND_GROUP) @binding(2) var<uniform> alpha_cutoff: f32;

fn read_sun() -> vec4<f32> {
    if lights.n_directional_lights > 0u {
        let sun = lights.directional_lights[0];
        return complex_atmosphere::unpack_sun(sun.direction_to_light, sun.color.r);
    }
    return vec4<f32>(0.0, 1.0, 0.0, 0.0);
}

fn read_sun_shadow(world: vec3<f32>, face_normal: vec3<f32>, frag_xy: vec2<f32>) -> f32 {
    if lights.n_directional_lights > 0u
        && (lights.directional_lights[0].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u
    {
        let view_z = dot(
            vec4<f32>(
                view.view_from_world[0].z,
                view.view_from_world[1].z,
                view.view_from_world[2].z,
                view.view_from_world[3].z,
            ),
            vec4<f32>(world, 1.0),
        );
        let raw = shadows::fetch_directional_shadow(0u, vec4<f32>(world, 1.0), face_normal, view_z, frag_xy);
        let fade = smoothstep(56.0, 72.0, -view_z);
        return mix(raw, 1.0, fade);
    }
    return 1.0;
}

@fragment
fn fragment(in: world_fog::TerrainSurface) -> @location(0) vec4<f32> {
    let face_cross = cross(dpdy(in.world), dpdx(in.world));
    let face_len = length(face_cross);
    let face_normal = select(vec3<f32>(0.0, 1.0, 0.0), face_cross / max(face_len, 1e-6), face_len > 1e-6);
    let tex = textureSampleBias(atlas, atlas_sampler, in.uv, view.mip_bias);

    if reflection::is_mirror_view(view.world_position.y) && in.world.y < reflection::reflection_data.params.x - 0.05 {
        discard;
    }
    @if(MAY_DISCARD) {
        if in.color.a * tex.a < alpha_cutoff { discard; }
    }

    let air = world_fog::terrain_fog(in);
    let base_srgb = world_fog::linear_to_srgb(in.color.rgb) * world_fog::linear_to_srgb(tex.rgb);
    let base_linear = world_fog::srgb_to_linear(base_srgb);

    let sun = read_sun();
    let shadow_vis = read_sun_shadow(in.world, face_normal, in.position.xy);
    let to_eye = view.world_position.xyz - in.world;
    let view_dir = to_eye / max(length(to_eye), 1e-4);
    let lit = complex_atmosphere::shade_terrain_linear(
        base_linear,
        in.color.rgb,
        face_normal,
        in.world,
        view_dir,
        air.color.rgb,
        sun.xyz,
        sun.w,
        air.mirror.z,
        air.mirror.w,
        shadow_vis,
        globals.time,
        in.foliage,
    );

    if air.haze.w <= 0.0 {
        return vec4<f32>(lit, 1.0);
    }
    let extension = max(air.haze.w - 1.0, 0.0);
    let base_fog = world_fog::factor(air, view.world_position.xyz, in.world);
    let final_rgb = complex_atmosphere::apply_aerial_linear(
        lit,
        view.world_position.xyz,
        in.world,
        air.color.rgb,
        base_fog,
        extension,
        air.layer.z,
        sun.xyz,
        sun.w,
        air.mirror.z,
    );
    return vec4<f32>(final_rgb, 1.0);
}

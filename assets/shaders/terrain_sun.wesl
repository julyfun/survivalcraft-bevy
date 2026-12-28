import bevy_pbr::render::{
    mesh_view_bindings::{lights, view},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    shadows,
};

fn normal(world: vec3<f32>) -> vec3<f32> {
    let face_cross = cross(dpdy(world), dpdx(world));
    let face_len = length(face_cross);
    return select(vec3<f32>(0.0, 1.0, 0.0), face_cross / max(face_len, 1e-6), face_len > 1e-6);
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

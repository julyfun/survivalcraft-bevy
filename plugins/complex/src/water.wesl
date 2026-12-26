import bevy_pbr::render::mesh_view_bindings::{globals, lights, view};
import package::shaders::{complex_atmosphere, reflection as planar, world_fog};

fn ripple(p: vec2<f32>, direction: vec2<f32>, frequency: f32, speed: f32) -> vec2<f32> {
    let phase = dot(p, direction) * frequency + globals.time * speed;
    let attenuation = 1.0 - smoothstep(0.35, 1.4, fwidth(phase));
    return direction * cos(phase) * attenuation;
}

fn read_sun() -> vec4<f32> {
    if lights.n_directional_lights > 0u {
        let sun = lights.directional_lights[0];
        return complex_atmosphere::unpack_sun(sun.direction_to_light, sun.color.r);
    }
    return vec4<f32>(0.0, 1.0, 0.0, 0.0);
}

@fragment
fn fragment(surface: world_fog::TerrainSurface) -> @location(0) vec4<f32> {
    let eye = view.world_position.xyz - surface.world;
    let dist = length(eye);
    let view_dir = eye / max(dist, 1e-4);
    let face_cross = cross(dpdy(surface.world), dpdx(surface.world));
    let face_len = length(face_cross);
    let face = select(vec3<f32>(0.0, 1.0, 0.0), face_cross / max(face_len, 1e-6), face_len > 1e-6);
    let horizontal = smoothstep(0.45, 0.9, face.y) * smoothstep(-0.005, 0.015, view_dir.y);
    let horizon_handoff = select(0.0, 1.0 + surface.fade / 255.0, surface.fade < 0.0);
    let wave_fade = max(horizon_handoff, smoothstep(28.0, 130.0, dist));
    let waves = ripple(surface.world.xz, vec2<f32>(0.83, 0.56), 1.7, 1.05) * 0.028
              + ripple(surface.world.xz, vec2<f32>(-0.47, 0.88), 2.9, -1.45) * 0.022
              + ripple(surface.world.xz, vec2<f32>(0.21, -0.98), 4.8, 2.05) * 0.012;
    let air = world_fog::terrain_fog(surface);
    let normal = normalize(face + vec3<f32>(waves.x, 0.0, waves.y) * horizontal * (1.0 - wave_fade));

    let tint_srgb = world_fog::linear_to_srgb(surface.color.rgb);
    let raw_srgb_light = saturate((0.38 * tint_srgb.g + tint_srgb.b) * 2.15);
    let sky_light = saturate(world_fog::srgb_to_linear(vec3<f32>(raw_srgb_light)).x * 1.15);

    var planar_rgb = vec3<f32>(0.0);
    var planar_w = 0.0;
    if planar::reflection_data.params.y > 0.5
        && !planar::is_mirror_view(view.world_position.y)
        && abs(surface.world.y - planar::reflection_data.params.x) < 1.25
    {
        let sample = planar::sample_planar(surface.world, waves * (1.0 - wave_fade) * 0.35, 0.08);
        planar_rgb = sample.rgb;
        planar_w = sample.a * horizontal;
    }

    let sun = read_sun();
    let near_opacity = mix(0.36, 1.0, max(smoothstep(18.0, 58.0, dist), horizon_handoff));
    let shaded = complex_atmosphere::shade_water_surface(
        view.world_position.xyz,
        surface.world,
        normal,
        horizontal,
        near_opacity,
        sky_light,
        surface.color.rgb,
        air.color.rgb,
        sun.xyz,
        sun.w,
        planar_rgb,
        planar_w,
        globals.time,
    );

    if air.haze.w <= 0.0 {
        return shaded;
    }
    let extension = max(air.haze.w - 1.0, 0.0);
    let base_fog = world_fog::factor(air, view.world_position.xyz, surface.world);
    let final_rgb = complex_atmosphere::apply_aerial_linear(
        shaded.rgb,
        view.world_position.xyz,
        surface.world,
        air.color.rgb,
        base_fog,
        extension,
        air.layer.z,
        sun.xyz,
        sun.w,
        air.mirror.z,
    );
    return vec4<f32>(final_rgb, shaded.a);
}

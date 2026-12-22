import bevy_pbr::render::mesh_view_bindings::{view, globals, lights};
import package::shaders::world_fog;

// Analytic derivatives of two travelling height fields, filtered per pixel.
fn ripple(p: vec2<f32>, direction: vec2<f32>, frequency: f32, speed: f32) -> vec2<f32> {
    let phase = dot(p, direction) * frequency + globals.time * speed;
    let attenuation = 1.0 - smoothstep(0.45, 2.0, fwidth(phase));
    return direction * cos(phase) * attenuation;
}

@fragment
fn fragment(surface: world_fog::TerrainSurface) -> @location(0) vec4<f32> {
    let eye = view.world_position.xyz - surface.world;
    let view_dir = normalize(eye);
    let face = normalize(cross(dpdy(surface.world), dpdx(surface.world)));
    let horizontal = smoothstep(0.45, 0.9, face.y) * smoothstep(0.0, 0.15, view_dir.y);
    let horizon = select(0.0, 1.0 + surface.fade / 255.0, surface.fade < 0.0);
    let fade = max(horizon, smoothstep(35.0, 150.0, length(eye)));
    let waves = ripple(surface.world.xz, vec2<f32>(0.8, 0.6), 3.1, 1.1) * 0.045
              + ripple(surface.world.xz, vec2<f32>(-0.5, 0.866), 7.4, -1.8) * 0.025;
    let normal = normalize(face + vec3<f32>(waves.x, 0.0, waves.y) * horizontal * (1.0 - fade));
    let reflection = reflect(-view_dir, normal);
    let fresnel = 0.02 + 0.98 * pow(1.0 - saturate(dot(normal, view_dir)), 5.0);
    let air = world_fog::terrain_fog(surface);
    let tint = surface.color.rgb;
    let light = saturate(max(tint.g, tint.b) * 5.5);
    let sky_height = saturate(reflection.y * 0.5 + 0.5);
    let clear_sky = air.color.rgb * mix(vec3<f32>(1.0), vec3<f32>(0.42, 0.68, 1.0), sky_height);
    var sky = clear_sky * light;
    var sparkle = vec3<f32>(0.0);
    if lights.n_directional_lights > 0u {
        let sun = lights.directional_lights[0];
        let low_sun = 1.0 - smoothstep(0.05, 0.55, sun.direction_to_light.y);
        let day = smoothstep(-0.08, 0.12, sun.direction_to_light.y);
        let sun_color = mix(vec3<f32>(1.0, 0.84, 0.52), vec3<f32>(1.0, 0.42, 0.14), low_sun);
        let horizon_glow = sun_color * (1.0 - sky_height) * low_sun * day * light;
        let alignment = saturate(dot(reflection, sun.direction_to_light));
        let broken = 0.6 + 0.4 * sin(dot(surface.world.xz, vec2<f32>(3.7, 5.1)) + globals.time);
        sparkle = sun_color * pow(alignment, 80.0) * broken * horizontal * (1.0 - fade) * day * light;
        sky = mix(clear_sky, horizon_glow + clear_sky * 0.55, low_sun * day * 0.55) * light;
    }
    let water = mix(tint * vec3<f32>(0.85, 1.22, 1.28), tint, fade);
    let reflection_weight = fresnel * horizontal * (1.0 - fade);
    let alpha = mix(0.32, 1.0, max(fade, reflection_weight));
    let color = (mix(water * alpha, sky, reflection_weight) + sparkle * 0.35) / alpha;
    return world_fog::apply(air, vec4<f32>(color, alpha), surface.world, surface.color.a);
}

import bevy_pbr::render::mesh_view_bindings::{view, globals, lights};
import constants::MATERIAL_BIND_GROUP;
import package::shaders::world_fog;

struct ReflectionUniform {
    view_proj: mat4x4<f32>,
    params: vec4<f32>,
}
@group(MATERIAL_BIND_GROUP) @binding(103) var reflection_tex: texture_2d<f32>;
@group(MATERIAL_BIND_GROUP) @binding(104) var reflection_sampler: sampler;
@group(MATERIAL_BIND_GROUP) @binding(105) var<uniform> reflection_data: ReflectionUniform;

// Analytic derivatives of travelling height fields, filtered per pixel.
fn ripple(p: vec2<f32>, direction: vec2<f32>, frequency: f32, speed: f32) -> vec2<f32> {
    let phase = dot(p, direction) * frequency + globals.time * speed;
    let attenuation = 1.0 - smoothstep(0.35, 1.4, fwidth(phase));
    return direction * cos(phase) * attenuation;
}

@fragment
fn fragment(surface: world_fog::TerrainSurface) -> @location(0) vec4<f32> {
    let eye = view.world_position.xyz - surface.world;
    let distance = length(eye);
    let view_dir = eye / max(distance, 1e-4);
    let face = normalize(cross(dpdy(surface.world), dpdx(surface.world)));
    let horizontal = smoothstep(0.45, 0.9, face.y) * smoothstep(0.0, 0.12, view_dir.y);
    let horizon = select(0.0, 1.0 + surface.fade / 255.0, surface.fade < 0.0);
    let wave_fade = max(horizon, smoothstep(28.0, 130.0, distance));
    let waves = ripple(surface.world.xz, vec2<f32>(0.83, 0.56), 1.7, 1.05) * 0.028
              + ripple(surface.world.xz, vec2<f32>(-0.47, 0.88), 2.9, -1.45) * 0.022
              + ripple(surface.world.xz, vec2<f32>(0.21, -0.98), 4.8, 2.05) * 0.012;
    let normal = normalize(face + vec3<f32>(waves.x, 0.0, waves.y) * horizontal * (1.0 - wave_fade));
    let reflection = reflect(-view_dir, normal);
    let fresnel = 0.02 + 0.98 * pow(1.0 - saturate(dot(normal, view_dir)), 5.0);
    let air = world_fog::terrain_fog(surface);
    let tint = surface.color.rgb;
    let light = saturate(max(tint.g, tint.b) * 5.5);
    let sky_height = saturate(reflection.y * 0.5 + 0.5);
    let clear_sky = air.color.rgb * mix(vec3<f32>(1.0), vec3<f32>(0.42, 0.68, 1.0), sky_height);
    var sky = clear_sky * light;
    var glint = vec3<f32>(0.0);
    if lights.n_directional_lights > 0u {
        let sun_dir = normalize(lights.directional_lights[0].direction_to_light);
        let low_sun = 1.0 - smoothstep(0.05, 0.55, sun_dir.y);
        let day = smoothstep(-0.08, 0.08, sun_dir.y);
        let sun_light = max(light, day * 0.55);
        let sun_color = mix(vec3<f32>(1.0, 0.88, 0.62), vec3<f32>(1.0, 0.48, 0.16), low_sun);
        let alignment = saturate(dot(reflection, sun_dir));
        let broad = pow(alignment, 12.0) * (0.28 + 0.52 * low_sun);
        let crisp = pow(alignment, 96.0) * (1.6 + 1.8 * low_sun);
        let toward_sun = pow(saturate(dot(
            normalize(vec2<f32>(reflection.x, reflection.z) + vec2<f32>(1e-4, 0.0)),
            normalize(vec2<f32>(sun_dir.x, sun_dir.z) + vec2<f32>(1e-4, 0.0))
        )), 2.5);
        let horizon_glow = sun_color * (1.0 - sky_height) * low_sun * (0.25 + 1.25 * toward_sun);
        let vis = horizontal * day * sun_light;
        glint = sun_color * (broad + crisp) * vis;
        sky = mix(clear_sky * light, (clear_sky * 0.45 + horizon_glow) * sun_light, low_sun * day * 0.72);
    }
    let water = mix(tint * vec3<f32>(0.85, 1.22, 1.28), tint, wave_fade);
    var sky_refl = sky;
    if reflection_data.params.y > 0.5 && abs(surface.world.y - reflection_data.params.x) < 1.25 {
        let clip = reflection_data.view_proj * vec4<f32>(surface.world, 1.0);
        if clip.w > 0.001 {
            let ndc = clip.xy / clip.w;
            let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5)
                   + waves * (1.0 - wave_fade) * 0.35;
            let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
            let mask = smoothstep(0.0, 0.08, edge) * horizontal;
            if mask > 0.0 {
                let planar = textureSampleLevel(reflection_tex, reflection_sampler, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
                sky_refl = mix(sky_refl, planar, mask);
            }
        }
    }
    let reflection_weight = select(
        fresnel * horizontal,
        max(0.18, fresnel * 1.15) * horizontal,
        reflection_data.params.y > 0.5 && abs(surface.world.y - reflection_data.params.x) < 1.25,
    );
    let alpha = select(
        mix(0.32, 1.0, max(smoothstep(20.0, 56.0, distance), reflection_weight)),
        1.0,
        surface.fade < 0.0,
    );
    let base = mix(water * alpha, sky_refl, saturate(reflection_weight)) / alpha;
    let fogged = world_fog::apply(air, vec4<f32>(base, alpha), surface.world, surface.color.a);
    let sun_fade = 1.0 - saturate(world_fog::factor(air, view.world_position.xyz, surface.world) * 0.55);
    return vec4<f32>(fogged.rgb + glint * sun_fade, fogged.a);
}

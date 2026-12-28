import bevy_pbr::render::mesh_view_bindings::{lights, view};
import package::shaders::world_fog;

// Work in the atlas's sRGB space. Preserve the game's block light, fog limit
// and weather; only add the warm/cool contrast while the sun is up.
fn shade(base: vec3<f32>, world: vec3<f32>, normal: vec3<f32>, visibility: f32,
         air: world_fog::AirFog, opacity: f32) -> vec4<f32> {
    var rgb = base;
    if lights.n_directional_lights > 0u {
        let sun = lights.directional_lights[0];
        let daylight = smoothstep(0.0, 1650.0, sun.color.r);
        let direct = max(0.0, dot(normal, sun.direction_to_light)) * visibility;
        let light = vec3<f32>(0.69, 0.73, 0.82) + direct * vec3<f32>(0.67, 0.54, 0.36);
        // Terrain vertices already include the game's face shading.
        let green = max(0.0, min(base.g - base.r, base.g - base.b));
        let grass = smoothstep(0.015, 0.12, green);
        let sunlit = base * vec3<f32>(1.13, 1.14, 1.10) + grass * vec3<f32>(0.035, 0.105, 0.0);
        rgb = mix(base, sunlit * light, daylight);
        if air.haze.w > 0.0 {
            let mist = smoothstep(18.0, 135.0, distance(view.world_position.xyz, world));
            let sky = world_fog::linear_to_srgb(air.color.rgb);
            let horizon = mix(sky, vec3<f32>(0.86, 0.91, 0.92), daylight);
            rgb = mix(rgb, horizon, 0.86 * daylight * mist);
        }
    }
    if air.haze.w > 0.0 {
        rgb = world_fog::apply_srgb(air, vec4<f32>(rgb, 1.0), world, opacity).rgb;
    }
    return vec4<f32>(world_fog::srgb_to_linear(rgb), 1.0);
}

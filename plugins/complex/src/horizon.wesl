import bevy_pbr::render::mesh_view_bindings::{view, lights};
import package::shaders::{horizon, world_fog};

@fragment
fn fragment(in: horizon::Surface) -> @location(0) vec4<f32> {
    let base = horizon::shade(in);
    let code = u32(in.color.a);
    let dir = (code & 15u) >> 1u;
    // Horizon face 4 is the upward-facing surface; face 5 is the underside.
    if (code & 1u) != 0u || dir != 4u || lights.n_directional_lights == 0u {
        return base;
    }
    let eye = view.world_position.xyz - in.world_position;
    let view_dir = normalize(eye);
    let sun = normalize(lights.directional_lights[0].direction_to_light);
    let day = smoothstep(-0.08, 0.08, sun.y);
    let low_sun = 1.0 - smoothstep(0.05, 0.55, sun.y);
    let reflected = reflect(-view_dir, vec3<f32>(0.0, 1.0, 0.0));
    let alignment = saturate(dot(reflected, sun));
    let sun_color = mix(vec3<f32>(1.0, 0.88, 0.62), vec3<f32>(1.0, 0.48, 0.16), low_sun);
    let broad = pow(alignment, 12.0) * (0.28 + 0.52 * low_sun);
    let core = pow(alignment, 96.0) * (1.6 + 1.8 * low_sun);
    let facing = smoothstep(0.0, 0.12, view_dir.y);
    let fog = world_fog::factor(world_fog::shared_fog, view.world_position.xyz, in.world_position);
    let strength = day * facing * (1.0 - saturate(fog * 0.55));
    let fresnel = 0.02 + 0.98 * pow(1.0 - saturate(view_dir.y), 5.0);
    let sky_height = saturate(reflected.y * 0.5 + 0.5);
    let clear_sky = world_fog::shared_fog.color.rgb * mix(vec3<f32>(1.0), vec3<f32>(0.42, 0.68, 1.0), sky_height);
    let toward_sun = pow(saturate(dot(
        normalize(vec2<f32>(reflected.x, reflected.z) + vec2<f32>(1e-4, 0.0)),
        normalize(vec2<f32>(sun.x, sun.z) + vec2<f32>(1e-4, 0.0))
    )), 2.5);
    let horizon_glow = sun_color * (1.0 - sky_height) * low_sun * (0.25 + 1.25 * toward_sun);
    let sky = mix(clear_sky, clear_sky * 0.45 + horizon_glow, low_sun * day * 0.72);
    let reflected_sky = mix(base.rgb, sky, fresnel * facing * (1.0 - saturate(fog)));
    return vec4<f32>(reflected_sky + sun_color * (broad + core) * strength, base.a);
}

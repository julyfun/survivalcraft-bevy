import bevy_pbr::render::mesh_view_bindings::{view, lights};
import package::shaders::{horizon, world_fog, reflection};

@fragment
fn fragment(in: horizon::Surface) -> @location(0) vec4<f32> {
    let code = u32(in.color.a);
    let dir = (code & 15u) >> 1u;
    // Shade upward water surfaces and vertical water seam walls identically; skip undersides.
    if (code & 1u) != 0u || dir == 5u {
        return horizon::shade(in, true);
    }
    let base = horizon::shade(in, false);
    let eye = view.world_position.xyz - in.world_position;
    let view_dir = normalize(eye);
    let reflected = reflect(-view_dir, vec3<f32>(0.0, 1.0, 0.0));
    let facing = smoothstep(0.0, 0.12, view_dir.y);
    let fog = world_fog::factor(world_fog::shared_fog, view.world_position.xyz, in.world_position);
    let fresnel = 0.02 + 0.98 * pow(1.0 - saturate(view_dir.y), 5.0);
    let sky_height = saturate(reflected.y * 0.5 + 0.5);
    let clear_sky = world_fog::shared_fog.color.rgb * mix(vec3<f32>(1.0), vec3<f32>(0.42, 0.68, 1.0), sky_height);
    let light = saturate(max(base.g, base.b) * 5.5);
    var sky = clear_sky * light;
    var glint = vec3<f32>(0.0);
    if lights.n_directional_lights > 0u {
        let sun = normalize(lights.directional_lights[0].direction_to_light);
        let day = smoothstep(-0.08, 0.08, sun.y);
        let low_sun = 1.0 - smoothstep(0.05, 0.55, sun.y);
        let sun_light = max(light, day * 0.55);
        let sun_color = mix(vec3<f32>(1.0, 0.88, 0.62), vec3<f32>(1.0, 0.48, 0.16), low_sun);
        let alignment = saturate(dot(reflected, sun));
        let broad = pow(alignment, 12.0) * (0.28 + 0.52 * low_sun);
        let core = pow(alignment, 96.0) * (1.6 + 1.8 * low_sun);
        let toward_sun = pow(saturate(dot(
            normalize(vec2<f32>(reflected.x, reflected.z) + vec2<f32>(1e-4, 0.0)),
            normalize(vec2<f32>(sun.x, sun.z) + vec2<f32>(1e-4, 0.0))
        )), 2.5);
        let horizon_glow = sun_color * (1.0 - sky_height) * low_sun * (0.25 + 1.25 * toward_sun);
        glint = sun_color * (broad + core) * facing * day * sun_light;
        sky = mix(clear_sky * light, (clear_sky * 0.45 + horizon_glow) * sun_light, low_sun * day * 0.72);
    }
    let enabled = reflection::reflection_data.params.y > 0.5 && !reflection::is_mirror_view(view.world_position.y) && abs(in.world_position.y - reflection::reflection_data.params.x) < 1.25;
    if enabled {
        let sample = reflection::sample_planar(in.world_position, vec2<f32>(0.0), 0.08);
        sky = mix(sky, sample.rgb, sample.a * facing);
    }
    let weight = select(fresnel, max(0.18, fresnel * 1.15), enabled) * facing;
    let reflected_sky = mix(base.rgb, sky, saturate(weight));
    let fogged = world_fog::apply(world_fog::shared_fog, vec4<f32>(reflected_sky, 1.0), in.world_position, 1.0);
    return vec4<f32>(fogged.rgb + glint * (1.0 - saturate(fog * 0.55)), fogged.a);
}

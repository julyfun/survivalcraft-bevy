import bevy_pbr::render::mesh_view_bindings::{globals, lights, view};
import package::shaders::{complex_atmosphere, horizon, reflection, world_fog};

fn read_sun() -> vec4<f32> {
    if lights.n_directional_lights > 0u {
        let sun = lights.directional_lights[0];
        return complex_atmosphere::unpack_sun(sun.direction_to_light, sun.color.r);
    }
    return vec4<f32>(0.0, 1.0, 0.0, 0.0);
}

fn dir_normal(dir: u32) -> vec3<f32> {
    return array<vec3<f32>, 6>(
        vec3<f32>(0.0, 0.0, 1.0),
        vec3<f32>(1.0, 0.0, 0.0),
        vec3<f32>(0.0, 0.0, -1.0),
        vec3<f32>(-1.0, 0.0, 0.0),
        vec3<f32>(0.0, 1.0, 0.0),
        vec3<f32>(0.0, -1.0, 0.0),
    )[min(dir, 5u)];
}

@fragment
fn fragment(in: horizon::Surface) -> @location(0) vec4<f32> {
    let code = u32(in.color.a);
    let dir = (code & 15u) >> 1u;
    let is_solid = (code & 1u) != 0u;
    let dist = distance(view.world_position.xyz, in.world_position);
    let air_dist = smoothstep(64.0, 896.0, dist);
    let detail = horizon::clip_and_detail(in, air_dist);

    let air = world_fog::shared_fog;
    let fog_enabled = air.haze.w > 0.0;
    let extension = max(air.haze.w - 1.0, 0.0);
    var base_fog = 0.0;
    if fog_enabled {
        base_fog = world_fog::factor(air, view.world_position.xyz, in.world_position);
    }
    let sun = read_sun();

    // Shade upward water surfaces and vertical water seam walls identically; undersides omit reflection.
    if !is_solid {
        let to_eye = view.world_position.xyz - in.world_position;
        let view_dir = to_eye / max(dist, 1e-4);
        let is_underside = dir == 5u;
        let facing = select(smoothstep(-0.005, 0.015, view_dir.y), 0.0, is_underside);
        let water_n = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.0, -1.0, 0.0), is_underside);
        let sky_light = saturate(world_fog::srgb_to_linear(vec3<f32>(horizon::params.light_blend.x)).x * 1.15);
        let tint_linear = world_fog::srgb_to_linear(in.color.rgb);

        var planar_rgb = vec3<f32>(0.0);
        var planar_w = 0.0;
        let sea_y = reflection::reflection_data.params.x;
        if !is_underside
            && reflection::reflection_data.params.y > 0.5
            && !reflection::is_mirror_view(view.world_position.y)
            && abs(in.world_position.y - sea_y) < 1.25
        {
            let planar_pos = vec3<f32>(in.world_position.x, sea_y, in.world_position.z);
            let sample = reflection::sample_planar(planar_pos, vec2<f32>(0.0), 0.08);
            planar_rgb = sample.rgb;
            planar_w = sample.a * facing;
        }
        let water_lit = complex_atmosphere::shade_water_surface(
            view.world_position.xyz,
            in.world_position,
            water_n,
            facing,
            1.0,
            sky_light,
            tint_linear,
            air.color.rgb,
            sun.xyz,
            sun.w,
            planar_rgb,
            planar_w,
            globals.time,
        );
        if !fog_enabled {
            return vec4<f32>(water_lit.rgb, 1.0);
        }
        let final_water = complex_atmosphere::apply_aerial_linear(
            water_lit.rgb,
            view.world_position.xyz,
            in.world_position,
            air.color.rgb,
            base_fog,
            extension,
            air.layer.z,
            sun.xyz,
            sun.w,
            air.mirror.z,
        );
        return vec4<f32>(final_water, 1.0);
    }

    var brightness = horizon::params.light_blend.x * detail;
    if dir < 4u {
        brightness *= 1.0 + air_dist * select(0.06, 0.16, (dir & 1u) != 0u);
    }
    let base_linear = world_fog::srgb_to_linear(in.color.rgb * brightness);
    let to_eye = view.world_position.xyz - in.world_position;
    let view_dir = to_eye / max(length(to_eye), 1e-4);
    let lit = complex_atmosphere::shade_terrain_linear(
        base_linear,
        world_fog::srgb_to_linear(vec3<f32>(horizon::params.light_blend.x)),
        dir_normal(dir),
        in.world_position,
        view_dir,
        air.color.rgb,
        sun.xyz,
        sun.w,
        air.mirror.z,
        air.mirror.w,
        1.0,
        globals.time,
        0.0,
    );
    if !fog_enabled {
        return vec4<f32>(lit, 1.0);
    }
    let final_rgb = complex_atmosphere::apply_aerial_linear(
        lit,
        view.world_position.xyz,
        in.world_position,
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

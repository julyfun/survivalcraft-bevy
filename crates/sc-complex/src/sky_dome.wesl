import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::view,
};
import constants::MATERIAL_BIND_GROUP;
import package::shaders::complex_atmosphere;

struct Sky { fog_color: vec4<f32>, parameters: vec4<f32>, sun_dir: vec4<f32> }
@group(MATERIAL_BIND_GROUP) @binding(2) var<uniform> sky: Sky;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let direction = normalize(in.world_position.xyz - view.world_position.xyz);
    let sun = normalize(sky.sun_dir.xyz);
    let sun_power = saturate(sky.sun_dir.w);
    let sky_rgb = complex_atmosphere::sky_gradient(
        in.color.rgb,
        sky.fog_color.rgb,
        direction,
        sun,
        sun_power,
    ) + complex_atmosphere::sun_photosphere(direction, sun, sun_power);
    var fog = sky.parameters.x;
    let horizon_col = complex_atmosphere::horizon_scatter_color(
        sky.fog_color.rgb,
        sun,
        direction,
        sun_power,
    );
    var result = mix(sky_rgb, sky.fog_color.rgb, fog);
    if sky.parameters.y > 0.0 {
        let low_band = sky.parameters.y * (1.0 - smoothstep(-0.02, 0.11, direction.y));
        result = mix(result, mix(sky.fog_color.rgb, horizon_col, sky.parameters.y), low_band);
    }
    let day = smoothstep(-0.06, 0.16, sun.y);
    let overcast_col = complex_atmosphere::overcast_sky_color(sky.fog_color.rgb, day);
    result = mix(result, overcast_col, day * (1.0 - sun_power) * 0.72);
    return vec4<f32>(result, in.color.a);
}

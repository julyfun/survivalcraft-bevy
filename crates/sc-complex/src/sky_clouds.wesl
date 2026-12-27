import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{globals, view},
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
    return complex_atmosphere::render_clouds(
        view.world_position.xyz,
        direction,
        sun,
        sun_power,
        sky.fog_color.rgb,
        sky.parameters.x,
        globals.time,
        in.position.xy,
    );
}

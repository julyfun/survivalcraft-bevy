import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::{globals, view},
};
import constants::MATERIAL_BIND_GROUP;
import package::shaders::complex_atmosphere;

struct Sky { fog_color: vec4<f32>, parameters: vec4<f32>, sun_dir: vec4<f32> }
@group(MATERIAL_BIND_GROUP) @binding(2) var<uniform> sky: Sky;

// A derivative quad shares one cloud ray. Each lane integrates a consecutive
// quarter of it, then the two pairs combine in front-to-back order.
fn over_pair(value: vec4<f32>, delta: vec4<f32>, lane: f32) -> vec4<f32> {
    let front = value - delta * lane;
    let back = value + delta * (1.0 - lane);
    return front + (1.0 - front.a) * back;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let lane = vec2<f32>(vec2<u32>(in.position.xy) & vec2<u32>(1u));
    let offset = in.world_position.xyz - view.world_position.xyz;
    let direction = normalize(offset + dpdxFine(offset) * (0.5 - lane.x) + dpdyFine(offset) * (0.5 - lane.y));
    let sun = normalize(sky.sun_dir.xyz);
    let power = saturate(sky.sun_dir.w);
    let part = complex_atmosphere::render_clouds(
        view.world_position.xyz, direction, sun, power, sky.fog_color.rgb,
        globals.time, in.position.xy * 0.5, u32(lane.x + lane.y * 2.0),
    );
    let pair = over_pair(part, dpdxFine(part), lane.x);
    let clouds = over_pair(pair, dpdyFine(pair), lane.y);
    return complex_atmosphere::composite_clouds(
        view.world_position.xyz, direction, sun, power, sky.fog_color.rgb, sky.parameters.x, clouds,
    );
}

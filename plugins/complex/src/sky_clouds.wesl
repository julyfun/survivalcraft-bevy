import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_view_bindings::view,
};
import constants::MATERIAL_BIND_GROUP;
struct Sky { fog_color: vec4<f32>, parameters: vec4<f32>, sun_dir: vec4<f32> }
@group(MATERIAL_BIND_GROUP) @binding(0) var clouds_tex: texture_2d<f32>;
@group(MATERIAL_BIND_GROUP) @binding(1) var clouds_sampler: sampler;
@group(MATERIAL_BIND_GROUP) @binding(2) var<uniform> sky: Sky;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let color = in.color * textureSample(clouds_tex, clouds_sampler, in.uv);
    let direction = normalize(in.world_position.xyz - view.world_position.xyz);
    let sun = normalize(sky.sun_dir.xyz);
    let sunset = 1.0 - smoothstep(0.05, 0.65, abs(sun.y));
    let alignment = max(dot(direction, sun), 0.0);
    let glow = (pow(alignment, 3.0) + 0.35 * pow(alignment, 12.0)) * sunset;
    let lit = color.rgb + vec3<f32>(0.38, 0.14, 0.04) * glow * color.a;
    return vec4<f32>(mix(lit, sky.fog_color.rgb, sky.parameters.x), color.a);
}

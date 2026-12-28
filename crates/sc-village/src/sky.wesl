import bevy_pbr::render::{forward_io::VertexOutput, mesh_view_bindings::view};
import constants::MATERIAL_BIND_GROUP;
import package::shaders::world_fog;

struct Sky { fog_color: vec4<f32>, parameters: vec4<f32>, sun_dir: vec4<f32> }
@group(MATERIAL_BIND_GROUP) @binding(2) var<uniform> sky: Sky;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let ray = normalize(in.world_position.xyz - view.world_position.xyz);
    let daylight = smoothstep(0.0, 0.42, sky.sun_dir.y) * sky.sun_dir.w;
    let glow = pow(max(dot(ray, sky.sun_dir.xyz), 0.0), 16.0);
    let blue = mix(vec3<f32>(0.86, 0.91, 0.92), vec3<f32>(0.26, 0.59, 0.87),
        smoothstep(-0.06, 0.78, ray.y)) + vec3<f32>(0.65, 0.51, 0.32) * glow;
    let color = mix(in.color.rgb, world_fog::srgb_to_linear(blue), daylight);
    let fog = mix(sky.parameters.x, 1.0, (1.0 - daylight) * sky.parameters.y * (1.0 - smoothstep(0.0, 0.1, ray.y)));
    return vec4<f32>(mix(color, sky.fog_color.rgb, fog), in.color.a);
}

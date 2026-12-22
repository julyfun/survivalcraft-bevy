import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::view,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::main_pass_post_lighting_processing,
};
import constants::MATERIAL_BIND_GROUP;
struct Sky { fog_color: vec4<f32>, parameters: vec4<f32>, sun_dir: vec4<f32> }
@group(MATERIAL_BIND_GROUP) @binding(100) var<uniform> sky: Sky;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    let input = pbr_input_from_standard_material(in, front);
    let direction = normalize(in.world_position.xyz - view.world_position.xyz);
    let sun = normalize(sky.sun_dir.xyz);
    let alignment = max(dot(direction, sun), 0.0);
    let sunset = 1.0 - smoothstep(0.05, 0.5, abs(sun.y));
    let horizon = exp(-abs(direction.y) * 5.0);
    let warm = vec3<f32>(0.68, 0.20, 0.055) * sunset * horizon * pow(alignment, 3.0);
    let mie = pow(alignment, 24.0) * 0.16 + pow(alignment, 180.0) * 0.35;
    let halo = vec3<f32>(1.0, 0.55, 0.22) * mie * sky.sun_dir.w * smoothstep(-0.1, 0.08, sun.y);
    var fog = sky.parameters.x;
    if sky.parameters.y > 0.0 {
        fog = mix(fog, 1.0, sky.parameters.y * (1.0 - smoothstep(0.0, 0.1, direction.y)));
    }
    var out: FragmentOutput;
    out.color = vec4<f32>(mix(input.material.base_color.rgb + warm + halo, sky.fog_color.rgb, fog), input.material.base_color.a);
    out.color = main_pass_post_lighting_processing(input, out.color);
    return out;
}

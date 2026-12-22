import constants::MATERIAL_BIND_GROUP;
struct ReflectionData { view_proj: mat4x4<f32>, params: vec4<f32> }
@group(MATERIAL_BIND_GROUP) @binding(103) var reflection_tex: texture_2d<f32>;
@group(MATERIAL_BIND_GROUP) @binding(104) var reflection_sampler: sampler;
@group(MATERIAL_BIND_GROUP) @binding(105) var<storage, read> reflection_data: ReflectionData;

fn is_mirror_view(eye_y: f32) -> bool {
    return reflection_data.params.y > 0.5 && eye_y < reflection_data.params.x;
}
fn sample_planar(world: vec3<f32>, offset: vec2<f32>, edge_width: f32) -> vec4<f32> {
    let clip = reflection_data.view_proj * vec4<f32>(world, 1.0);
    if clip.w <= 0.001 { return vec4<f32>(0.0); }
    let ndc = clip.xy / clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) + offset;
    let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    let weight = smoothstep(0.0, edge_width, edge);
    if weight <= 0.0 { return vec4<f32>(0.0); }
    return vec4<f32>(textureSampleLevel(reflection_tex, reflection_sampler, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb, weight);
}

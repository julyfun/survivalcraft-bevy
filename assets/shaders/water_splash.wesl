import bevy_ui_render::ui_vertex_output::UiVertexOutput;
@group(1) @binding(0) var<uniform> offset: vec4<f32>;
@group(1) @binding(1) var<uniform> tint: vec4<f32>;
@group(1) @binding(2) var splash_texture: texture_2d<f32>;
fn linear(rgb: vec3<f32>) -> vec3<f32> {
    return select(pow((rgb + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4)), rgb / 12.92, rgb <= vec3<f32>(0.04045));
}
@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let uv = fract(in.position.xy / in.size.y + offset.xy);
    let texel = vec2<i32>(uv * vec2<f32>(textureDimensions(splash_texture)));
    let sample = textureLoad(splash_texture, texel, 0);
    // Original Additive = SourceAlpha / One for both RGB and alpha.
    return vec4<f32>(linear(sample.rgb * tint.rgb), sample.a * tint.a);
}

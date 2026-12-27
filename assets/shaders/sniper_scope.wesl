import bevy_ui_render::ui_vertex_output::UiVertexOutput;

@group(1) @binding(0) var<uniform> blur: f32;

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let center = 0.5 * in.size;
    let pixel = in.uv * in.size;
    let diameter = min(in.size.x, in.size.y);
    let radius = 2.0 * distance(pixel, center) / diameter;
    let rim = smoothstep(0.78, 0.96, radius);

    // Snap to a pixel center so a focused line covers one pixel even at even resolutions.
    let offset = pixel - (floor(center) + 0.5);
    // Spread settles quadratically. Its square root gives a linear return to focus.
    let defocus = sqrt(blur);
    let sigma = 0.25 + 0.017 * diameter * defocus;
    let lines = (1.0 - 0.42 * defocus) * exp(-0.5 * offset * offset / (sigma * sigma));
    let transmission = (1.0 - lines.x) * (1.0 - lines.y) * (1.0 - rim);
    return vec4<f32>(0.0, 0.0, 0.0, 1.0 - transmission);
}

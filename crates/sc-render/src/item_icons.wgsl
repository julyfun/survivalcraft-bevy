struct Widget {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) color: vec4f,
}

@vertex
fn vertex(@location(0) position: vec3f, @location(1) uv: vec2f, @location(2) color: vec4f) -> Widget {
    // XY is already in widget clip space. Preserve the original orthographic depth interval.
    return Widget(vec4f(position.xy, (position.z + 0.5) / 50.0, 1.0), uv, color);
}

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var source_sampler: sampler;

@fragment
fn fragment(in: Widget) -> @location(0) vec4f {
    let pixel = textureSample(source, source_sampler, in.uv) * in.color;
    if pixel.a < 0.001 { discard; }
    return vec4f(pixel.rgb, 1.0);
}

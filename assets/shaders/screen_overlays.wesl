import bevy_ui_render::ui_vertex_output::UiVertexOutput;
@group(1) @binding(0) var<uniform> factors: vec4<f32>;
@group(1) @binding(1) var field: texture_2d<f32>;
@group(1) @binding(2) var ice_texture: texture_2d<f32>;
@group(1) @binding(3) var<uniform> red_inner: vec4<f32>;
@group(1) @binding(4) var<uniform> red_outer: vec4<f32>;
@group(1) @binding(5) var<uniform> green_inner: vec4<f32>;
@group(1) @binding(6) var<uniform> green_outer: vec4<f32>;
fn linear(rgb: vec3<f32>) -> vec3<f32> {
    return select(pow((rgb + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4)), rgb / 12.92, rgb <= vec3<f32>(0.04045));
}
@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    var color = vec4<f32>(0.0);
    if factors.x > 0.0 {
        let size = textureDimensions(field);
        let pixel = min(vec2<u32>(in.position.xy), size - vec2<u32>(1u));
        let threshold = textureLoad(field, vec2<i32>(pixel), 0).r;
        if threshold < factors.x {
            // Original UV = (screen_x * aspect, 1 - screen_y), PointWrap.
            // Integer pixel-center ratios avoid a whole column changing texel
            // at exact boundaries due to interpolated-float cancellation.
            let dims = textureDimensions(ice_texture);
            let denominator = 2u * size.y;
            let texel = vec2<i32>(vec2<u32>(
                ((2u * pixel.x + 1u) * dims.x / denominator) % dims.x,
                ((denominator - 2u * pixel.y - 1u) * dims.y / denominator) % dims.y));
            let sample = textureLoad(ice_texture, texel, 0);
            color = vec4<f32>(linear(sample.rgb * factors.w), sample.a);
        }
    }
    // Four original center-fan triangles, interpolating byte-quantized alpha.
    let corner = max(abs(2.0 * in.uv.x - 1.0), abs(2.0 * in.uv.y - 1.0));
    // Original red overlay precedes blackout. Source Color*factor scales RGB and alpha.
    let red = mix(red_inner, red_outer, corner);
    if red.a > 0.0 {
        let rgb = linear(red.rgb / red.a) * red.a;
        color = vec4<f32>(rgb + color.rgb * (1.0-red.a), red.a + color.a*(1.0-red.a));
    }
    let alpha = mix(factors.y, factors.z, corner);
    color = vec4<f32>(color.rgb * (1.0 - alpha), alpha + color.a * (1.0 - alpha));
    // Original greenout follows blackout, using its own byte-quantized fan.
    let green = mix(green_inner, green_outer, corner);
    if green.a > 0.0 {
        let rgb = linear(green.rgb / green.a) * green.a;
        color = vec4<f32>(rgb + color.rgb * (1.0-green.a), green.a + color.a*(1.0-green.a));
    }
    return color;
}

import bevy_ui_render::ui_vertex_output::UiVertexOutput;

@group(1) @binding(0) var<uniform> offset: vec2<f32>;
@group(1) @binding(1) var panorama: texture_2d<f32>;
@group(1) @binding(2) var panorama_sampler: sampler;

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let height = max(in.size.y, 1.0);
    let uv = (in.uv - 0.5) * in.size / height + 0.5;
    let terrain = textureSample(panorama, panorama_sampler, uv * 0.72 + offset);

    let cell = max(in.size.x / 16.0, 12.0);
    let tile = in.uv * in.size / cell;
    let distance = abs(fract(tile - 0.5) - 0.5) * cell;
    let line = 1.0 - smoothstep(0.35, 1.35, min(distance.x, distance.y));
    let shade = mix(0.42, 0.04, smoothstep(0.04, 0.92, in.uv.x)) + 0.14 * in.uv.y;
    let tile_shade = 0.14 * fract(sin(dot(floor(tile), vec2<f32>(13.71, 79.23))) * 19431.61);
    let grid = (line * 0.5 + tile_shade) * mix(1.0, 0.16, smoothstep(0.12, 0.92, in.uv.y));
    return vec4<f32>(terrain.rgb * (1.0 - shade) * (1.0 - grid), 1.0);
}

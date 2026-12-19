import bevy_render::globals::Globals;
import bevy_ui_render::ui_vertex_output::UiVertexOutput;

@group(0) @binding(1) var<uniform> globals: Globals;
@group(1) @binding(0) var panorama: texture_2d<f32>;
@group(1) @binding(1) var panorama_sampler: sampler;

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let height = max(in.size.y, 1.0);
    let uv = (in.uv - 0.5) * in.size / height + 0.5;
    // Whole texture repeats keep the scroll continuous when globals.time wraps.
    let offset = vec2<f32>(79.0, 47.0) * (globals.time / 3600.0);
    let terrain = textureSample(panorama, panorama_sampler, uv * 0.72 + offset);

    let cell = max(in.size.x / 16.0, 12.0);
    let tile = in.uv * in.size / cell;
    let distance = abs(fract(tile - 0.5) - 0.5) * cell;
    let line = clamp(1.35 - min(distance.x, distance.y), 0.0, 1.0);
    let shade = clamp(0.494 - 0.55 * in.uv.x, 0.04, 0.42) + 0.14 * in.uv.y;
    let id = floor(tile);
    let tile_shade = 0.14 * fract(dot(id, vec2<f32>(0.75488, 0.56984)) + 0.37 * id.x * id.y);
    let grid = (line * 0.5 + tile_shade) * clamp(1.282 - 1.35 * in.uv.y, 0.16, 1.0);
    return vec4<f32>(terrain.rgb * (1.0 - shade) * (1.0 - grid), 1.0);
}

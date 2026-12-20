import bevy_pbr::render::forward_io::VertexOutput;
import constants::MATERIAL_BIND_GROUP;
import package::shaders::world_fog;

struct ChunkMask {
    origin: vec2<i32>,
    rows: array<vec4<u32>, 32>,
}
@group(MATERIAL_BIND_GROUP) @binding(0) var<uniform> mask: ChunkMask;
@group(MATERIAL_BIND_GROUP) @binding(1) var<uniform> light: f32;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let chunk = vec2<i32>(floor(in.world_position.xz / 16.0)) - mask.origin;
    if all(chunk >= vec2<i32>(0)) && all(chunk < vec2<i32>(64)) {
        let p = vec2<u32>(chunk);
        let bits = mask.rows[p.y / 2u][2u * (p.y % 2u) + p.x / 32u];
        if (bits & (1u << (p.x % 32u))) != 0u { discard; }
    }
    let color = vec4<f32>(world_fog::linear_to_srgb(in.color.rgb) * light, 1.0);
    let fogged = world_fog::apply_srgb(world_fog::shared_fog, color, in.world_position.xyz, 1.0);
    return vec4<f32>(world_fog::srgb_to_linear(fogged.rgb), 1.0);
}

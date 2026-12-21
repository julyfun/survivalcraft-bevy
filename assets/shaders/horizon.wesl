import bevy_pbr::render::forward_io::VertexOutput;
import constants::MATERIAL_BIND_GROUP;
import package::shaders::world_fog;

struct ChunkMask {
    origin: vec2<i32>,
    rows: array<vec4<u32>, 32>,
}
@group(MATERIAL_BIND_GROUP) @binding(0) var<uniform> mask: ChunkMask;
@group(MATERIAL_BIND_GROUP) @binding(1) var<uniform> light: f32;

fn value_noise(p: vec2<f32>) -> f32 {
    let cell = bitcast<vec2<u32>>(vec2<i32>(floor(p)));
    let x = 0x9e3779b9u;
    let z = 0x85ebca6bu;
    let h = cell.x * x + cell.y * z + vec4<u32>(0u, x, z, x + z);
    let bits = (h ^ (h >> vec4<u32>(16u))) * 0x7feb352du;
    let v = vec4<f32>(bits) * (2.0 / 4294967296.0) - 1.0;
    let t = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), fract(p));
    return mix(mix(v.x, v.y, t.x), mix(v.z, v.w, t.x), t.y);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = (in.world_position.xz + in.world_position.y * vec2<f32>(0.47, -0.71)) / 6.0;
    let footprint = fwidth(p);
    let chunk = vec2<i32>(floor(in.world_position.xz / 16.0)) - mask.origin;
    if all(chunk >= vec2<i32>(0)) && all(chunk < vec2<i32>(64)) {
        let p = vec2<u32>(chunk);
        let bits = mask.rows[p.y / 2u][2u * (p.y % 2u) + p.x / 32u];
        if (bits & (1u << (p.x % 32u))) != 0u { discard; }
    }
    let detail = in.color.a * (1.0 - smoothstep(0.25, 0.8, max(footprint.x, footprint.y)));
    var brightness = light;
    if detail > 0.0 {
        brightness *= 1.0 + 0.06 * detail * value_noise(p);
    }
    let color = vec4<f32>(world_fog::linear_to_srgb(in.color.rgb) * brightness, 1.0);
    let fogged = world_fog::apply_srgb(world_fog::shared_fog, color, in.world_position.xyz, 1.0);
    return vec4<f32>(world_fog::srgb_to_linear(fogged.rgb), 1.0);
}

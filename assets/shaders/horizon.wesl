import bevy_pbr::render::{
    forward_io::Vertex,
    mesh_functions,
    mesh_view_bindings::view,
    view_transformations::position_world_to_clip,
};
import constants::MATERIAL_BIND_GROUP;
import package::shaders::{world_fog, reflection};

struct ChunkMask {
    rows: array<vec4<u32>, 1024>,
}
struct HorizonParams {
    light_blend: vec2<f32>,
    origin: vec2<i32>,
}
@group(MATERIAL_BIND_GROUP) @binding(0) var<uniform> mask: ChunkMask;
@group(MATERIAL_BIND_GROUP) @binding(1) var<uniform> params: HorizonParams;
@if(VERTEX_UVS_A) @group(MATERIAL_BIND_GROUP) @binding(2) var atlas: texture_2d<f32>;
@if(VERTEX_UVS_A) @group(MATERIAL_BIND_GROUP) @binding(3) var atlas_sampler: sampler;

struct Surface {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
    @if(VERTEX_UVS_A) @location(2) @interpolate(flat) tile: vec2<f32>,
}

fn inward(dir: u32) -> vec3<f32> {
    // Sample the solid side of a chunk or section boundary, including thin caps.
    return array<vec3<f32>, 6>(
        vec3(0.0, 0.0, -0.5), vec3(-0.5, 0.0, 0.0), vec3(0.0, 0.0, 0.5),
        vec3(0.5, 0.0, 0.0), vec3(0.0, -0.03125, 0.0), vec3(0.0, 0.03125, 0.0)
    )[dir];
}

fn near_weight(xz: vec2<f32>, y: f32) -> f32 {
    let chunk = vec2<i32>(floor(xz / 16.0)) - params.origin;
    if all(chunk >= vec2<i32>(0)) && all(chunk < vec2<i32>(64)) {
        let p = vec2<u32>(chunk);
        let word = mask.rows[p.y * 16u + p.x / 4u][p.x % 4u];
        let section = y / 16.0;
        if section >= f32((word >> 8u) & 2047u) && section < f32((word >> 19u) & 2047u) {
            return f32(word & 255u);
        }
    }
    return 0.0;
}

@vertex
fn vertex(v: Vertex) -> Surface {
    let transform = mesh_functions::get_world_from_local(v.instance_index);
    let world = mesh_functions::mesh_position_local_to_world(transform, vec4<f32>(v.position, 1.0));
    var out: Surface;
    out.position = position_world_to_clip(world.xyz);
    out.world_position = world.xyz;
    out.color = v.color;
    out.color.a = f32(u32(v.color.a) | (mesh_functions::get_tag(v.instance_index) << 5u));
    @if(VERTEX_UVS_A) { out.tile = v.uv; }
    return out;
}

@if(VERTEX_UVS_A)
fn texture_detail(in: Surface, dir: u32, dx: vec3<f32>, dy: vec3<f32>) -> f32 {
    let scale = 0.25;
    let world = in.world_position * scale;
    let footprint = max(length(dx), length(dy)) * scale;
    let size = f32(textureDimensions(atlas, 0).x) / 16.0;
    let max_lod = f32(textureNumLevels(atlas) - 1u);
    let limit = min(0.5, exp2(max_lod) / size);
    let weight = 1.0 - smoothstep(0.3 * limit, limit, footprint);
    if weight <= 0.0 { return 1.0; }
    let wall = vec2(select(world.x, world.z, (dir & 1u) != 0u), -world.y);
    let plane = select(wall, world.xz, dir >= 4u);
    let lod = log2(max(1.0, footprint * size));
    let index = u32(in.tile.x);
    let slot = vec2<f32>(vec2<u32>(index % 16u, index / 16u));
    let uv = world_fog::tile_uv((slot + fract(plane)) / 16.0, (slot + 0.5) / 16.0);
    let tex = textureSampleLevel(atlas, atlas_sampler, uv, lod);
    let delta = dot(world_fog::linear_to_srgb(tex.rgb), vec3<f32>(1.0 / 3.0)) - in.tile.y;
    return 1.0 + 0.65 * clamp(delta, -0.35, 0.35) * weight * tex.a;
}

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

fn clip_and_detail(in: Surface, air: f32) -> f32 {
    let p = (in.world_position.xz + in.world_position.y * vec2<f32>(0.47, -0.71)) / 6.0;
    let footprint = fwidth(p);
    @if(VERTEX_UVS_A) let dx = dpdx(in.world_position);
    @if(VERTEX_UVS_A) let dy = dpdy(in.world_position);
    let code = u32(in.color.a);
    let dir = (code & 15u) >> 1u;
    if reflection::is_mirror_view(view.world_position.y) &&
        in.world_position.y < reflection::reflection_data.params.x + select(-0.05, 1.25, (code & 1u) == 0u) {
        discard;
    }
    let offset = inward(dir);
    let owner = in.world_position + offset;
    let near = near_weight(owner.xz, owner.y);
    if world_fog::near_pixel(in.position.xy, near) { discard; }
    let role = code >> 5u;
    if role != 0u {
        let split = near + (255.0 - near) * params.light_blend.y;
        if world_fog::near_pixel(in.position.xy, split) != (role == 2u) { discard; }
    }
    if (code & 16u) != 0u {
        let neighbor = near_weight(in.world_position.xz - offset.xz, owner.y);
        if !world_fog::near_pixel(in.position.xy, neighbor) { discard; }
    }
    var detail_gain = 1.0;
    if (code & 1u) != 0u {
        @if(VERTEX_UVS_A) { detail_gain *= texture_detail(in, dir, dx, dy); }
        let width = max(footprint.x, footprint.y);
        let detail = 1.0 - smoothstep(0.25, 0.8, width);
        if detail > 0.0 {
            detail_gain *= 1.0 + 0.06 * detail * value_noise(p);
        }
        let broad = air * (1.0 - smoothstep(0.25, 0.8, width / 6.0));
        if broad > 0.0 {
            detail_gain *= 1.0 + 0.035 * broad * value_noise(p / 6.0);
        }
    }
    return detail_gain;
}

fn shade(in: Surface, fog: bool) -> vec4<f32> {
    let code = u32(in.color.a);
    let dir = (code & 15u) >> 1u;
    let air = smoothstep(64.0, 896.0, distance(view.world_position.xyz, in.world_position));
    var brightness = params.light_blend.x * clip_and_detail(in, air);
    if dir < 4u {
        // Lift the darker wall pair more, keeping tops and undersides unchanged.
        brightness *= 1.0 + air * select(0.07, 0.20, (dir & 1u) != 0u);
    }
    let gray = dot(in.color.rgb, vec3(0.2126, 0.7152, 0.0722));
    let color = vec4<f32>(mix(in.color.rgb, vec3(gray), 0.12 * air) * brightness, 1.0);
    var fogged = color;
    if fog { fogged = world_fog::apply_srgb(world_fog::shared_fog, color, in.world_position, 1.0); }
    return vec4<f32>(world_fog::srgb_to_linear(fogged.rgb), 1.0);
}

@fragment
fn fragment(in: Surface) -> @location(0) vec4<f32> {
    return shade(in, true);
}

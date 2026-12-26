import bevy_pbr::{
    prepass::io::VertexOutput,
    render::{
        mesh_functions,
        view_transformations::position_world_to_clip,
    },
};
import bevy_render::globals::Globals;
import constants::MATERIAL_BIND_GROUP;

// Prepass view layout binds Globals at @group(0) @binding(1) (forward layout uses @binding(11)).
@group(0) @binding(1) var<uniform> prepass_globals: Globals;

@if(MAY_DISCARD) @group(MATERIAL_BIND_GROUP) @binding(0) var atlas: texture_2d<f32>;
@if(MAY_DISCARD) @group(MATERIAL_BIND_GROUP) @binding(1) var atlas_sampler: sampler;
@if(MAY_DISCARD) @group(MATERIAL_BIND_GROUP) @binding(2) var<uniform> alpha_cutoff: f32;

// Keep in sync with world_fog::apply_foliage_sway (world_fog cannot be imported here due to forward bindings).
fn apply_foliage_sway(world: vec3<f32>, target_alpha: f32, time: f32) -> vec3<f32> {
    if target_alpha >= 0.5 && target_alpha < 0.999 {
        let sway = saturate((1.0 - target_alpha) * (255.0 / 127.0));
        let gust = 0.70 + 0.30 * sin(time * 0.65 + world.x * 0.11 - world.z * 0.09);
        let phase = world.x * 0.85 + world.z * 0.65 + world.y * 0.45;
        let dx = (sin(time * 1.90 + phase) + 0.35 * sin(time * 3.10 + phase * 1.7)) * 0.062;
        let dz = (cos(time * 1.55 + phase * 0.9) + 0.30 * sin(time * 2.65 - phase * 1.3)) * 0.048;
        let dy = sin(time * 2.20 + phase * 1.2) * 0.016;
        return world + vec3<f32>(dx, dy, dz) * (sway * gust);
    }
    return world;
}

struct PrepassVertex {
    @builtin(instance_index) instance: u32,
    @location(0) position: vec3<f32>,
    @if(VERTEX_UVS_A) @location(1) uv: vec2<f32>,
    @if(TERRAIN_LIGHT) @location(5) target_color: vec4<f32>,
    @if(TERRAIN_LIGHT) @location(6) previous_color: vec4<f32>,
}

@vertex
fn vertex(v: PrepassVertex) -> VertexOutput {
    var out: VertexOutput;
    let transform = mesh_functions::get_world_from_local(v.instance);
    var world = mesh_functions::mesh_position_local_to_world(transform, vec4<f32>(v.position, 1.0)).xyz;
    @if(TERRAIN_LIGHT) {
        world = apply_foliage_sway(world, v.target_color.a, prepass_globals.time);
    }
    out.world_position = vec4<f32>(world, 1.0);
    out.position = position_world_to_clip(world);
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
        out.unclipped_depth = out.position.z;
        out.position.z = min(out.position.z, 1.0);
    }
    @if(VERTEX_UVS_A) {
        out.uv = v.uv;
    }
    out.instance_index = v.instance;
    return out;
}

@if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
struct DepthOut {
    @builtin(frag_depth) frag_depth: f32,
}

@if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
@fragment
fn fragment(in: VertexOutput) -> DepthOut {
    @if(MAY_DISCARD) {
        @if(VERTEX_UVS_A) {
            if textureSample(atlas, atlas_sampler, in.uv).a < alpha_cutoff {
                discard;
            }
        }
    }
    return DepthOut(in.unclipped_depth);
}
@else
@fragment
fn fragment(in: VertexOutput) {
    @if(MAY_DISCARD) {
        @if(VERTEX_UVS_A) {
            if textureSample(atlas, atlas_sampler, in.uv).a < alpha_cutoff {
                discard;
            }
        }
    }
}

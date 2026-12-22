import bevy_pbr::render::{
    mesh_functions,
    mesh_view_bindings::view,
    view_transformations::position_world_to_clip,
};
import constants::MATERIAL_BIND_GROUP;

@group(MATERIAL_BIND_GROUP) @binding(0) var atlas: texture_2d<f32>;
@group(MATERIAL_BIND_GROUP) @binding(1) var atlas_sampler: sampler;
@group(MATERIAL_BIND_GROUP) @binding(2) var<uniform> alpha_cutoff: f32;

struct ShadowVertex {
    @builtin(instance_index) instance: u32,
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
}

struct ShadowOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vertex(v: ShadowVertex) -> ShadowOutput {
    let transform = mesh_functions::get_world_from_local(v.instance);
    let world = mesh_functions::mesh_position_local_to_world(transform, vec4<f32>(v.position, 1.0)).xyz;
    return ShadowOutput(position_world_to_clip(world), v.uv);
}

@fragment
fn fragment(in: ShadowOutput) {
    @if(MAY_DISCARD) {
        let tex = textureSampleBias(atlas, atlas_sampler, in.uv, view.mip_bias);
        if tex.a < alpha_cutoff {
            discard;
        }
    }
}

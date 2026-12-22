import bevy_pbr::render::mesh_view_bindings::globals;
import package::shaders::world_fog;

@vertex
fn vertex(v: world_fog::TerrainVertex) -> world_fog::TerrainSurface {
    var world = world_fog::terrain_world(v);
    // The displacement is a continuous world-space field shared by adjacent meshes.
    let phase = world.x * 0.19 + world.z * 0.15 + world.y * 0.08;
    let gust = sin(phase + globals.time * 0.8) * 0.03
             + sin(world.z * 0.11 - globals.time * 0.55) * 0.012;
    world.x += gust;
    world.z += gust * 0.45;
    return world_fog::terrain_surface(v, world);
}

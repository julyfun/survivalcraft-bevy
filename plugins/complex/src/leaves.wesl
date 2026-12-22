import bevy_pbr::render::mesh_view_bindings::globals;
import package::shaders::world_fog;

@vertex
fn vertex(v: world_fog::TerrainVertex) -> world_fog::TerrainSurface {
    var world = world_fog::terrain_world(v);
    // The displacement is a continuous world-space field shared by adjacent meshes.
    let phase = world.x * 0.27 + world.z * 0.21 + world.y * 0.14;
    let gust = sin(phase + globals.time * 1.9) * 0.075
             + sin(world.z * 0.19 - globals.time * 1.25) * 0.03;
    world.x += gust;
    world.z += gust * 0.55;
    world.y += sin(phase * 0.7 + globals.time * 1.4) * 0.018;
    return world_fog::terrain_surface(v, world);
}

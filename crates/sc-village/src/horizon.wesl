import package::shaders::{horizon, village_air, world_fog};

@fragment
fn fragment(in: horizon::Surface) -> @location(0) vec4<f32> {
    let dir = (u32(in.color.a) & 15u) >> 1u;
    let normal = -normalize(horizon::inward(dir));
    let base = world_fog::linear_to_srgb(horizon::shade(in, false).rgb);
    return village_air::shade(base, in.world_position, normal, 1.0, world_fog::shared_fog, 1.0);
}

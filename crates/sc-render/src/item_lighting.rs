//! Pickable.Draw samples its raised resting position, before the sine bob.
//! Scene light is replicated; a missing light chunk retains the last sample.
use bevy::{
    math::Vec3,
    mesh::VertexAttributeValues,
    prelude::{Color, Mesh},
};
pub fn sample(world: &sc_world::terrain::Terrain, position: Vec3, previous: u8) -> u8 {
    let p = position.floor().as_ivec3();
    if !(0..255).contains(&p.y)
        || world
            .chunks
            .get(&sc_world::terrain::key(p))
            .is_none_or(|c| c.light.is_none())
    {
        return previous;
    }
    let f = (position.y - p.y as f32 - 0.75).max(0.) / 0.25;
    let low = f32::from(world.display_light_at(p));
    let high = f32::from(world.display_light_at(p + bevy::math::IVec3::Y));
    (low + (high - low) * f) as u8
}
/// A pickable snapshot can arrive before the cell-removal packet. Bootstrap
/// only fresh, unstuck drops from adjacent known transparent light, exactly as
/// the terrain's one-cell display preview; never propagate or write authority.
pub fn fresh(world: &sc_world::terrain::Terrain, position: Vec3, previous: u8, fresh: bool) -> u8 {
    let sampled = sample(world, position, previous);
    let p = position.floor().as_ivec3();
    if !fresh || sc_world::lighting::block(world.value(p)).transparent {
        return sampled;
    }
    [
        bevy::math::IVec3::X,
        bevy::math::IVec3::NEG_X,
        bevy::math::IVec3::Y,
        bevy::math::IVec3::NEG_Y,
        bevy::math::IVec3::Z,
        bevy::math::IVec3::NEG_Z,
    ]
    .into_iter()
    .filter_map(|d| {
        let q = p + d;
        sc_world::lighting::block(world.value(q))
            .transparent
            .then(|| world.display_light_at(q).saturating_sub(1))
    })
    .max()
    .unwrap_or(0)
    .max(sampled)
}
pub fn color(color: [f32; 4], light: u8) -> [f32; 4] {
    use bevy::color::ColorToComponents;
    let c = Color::linear_rgba(color[0], color[1], color[2], color[3]).to_srgba();
    let intensity = crate::render::light_intensity(light);
    let byte = |v: f32| (v * 255. * intensity).floor().clamp(0., 255.) as u8;
    Color::srgba_u8(
        byte(c.red),
        byte(c.green),
        byte(c.blue),
        (c.alpha * 255.).round() as u8,
    )
    .to_linear()
    .to_f32_array()
}
static MASK: sc_core::builtin::Json<std::collections::BTreeMap<u32, Vec<usize>>> =
    sc_core::builtin::Json::new(
        "emissive item mask",
        include_bytes!("../../../data/item-emissive24.json"),
    );

pub fn validate_metadata() -> Result<(), &'static str> {
    MASK.validate()
}

pub fn shade(mesh: &mut Mesh, value: u32, light: u8) {
    let emissive = MASK.get().ok().and_then(|mask| mask.get(&value));
    if let Some(VertexAttributeValues::Float32x4(colors)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    {
        for (i, rgba) in colors.iter_mut().enumerate() {
            if !emissive.is_some_and(|mask| mask.binary_search(&i).is_ok()) {
                *rgba = color(*rgba, light);
            }
        }
    } else {
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_COLOR,
            vec![color([1.; 4], light); mesh.count_vertices()],
        );
    }
}

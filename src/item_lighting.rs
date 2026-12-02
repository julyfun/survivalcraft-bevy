//! Pickable.Draw samples its raised resting position, before the sine bob.
//! Scene light is replicated; a missing light chunk retains the last sample.
use bevy::{math::Vec3, prelude::Color};
pub fn sample(world: &crate::terrain::Terrain, position: Vec3, previous: u8) -> u8 {
    let p = position.floor().as_ivec3();
    if !(0..255).contains(&p.y)
        || world
            .chunks
            .get(&crate::terrain::key(p))
            .is_none_or(|c| c.light.is_none())
    {
        return previous;
    }
    let f = (position.y - p.y as f32 - 0.75).max(0.) / 0.25;
    let low = f32::from(world.light_at(p));
    let high = f32::from(world.light_at(p + bevy::math::IVec3::Y));
    (low + (high - low) * f) as u8
}
pub fn color(color: [f32; 4], light: u8) -> [f32; 4] {
    use bevy::color::ColorToComponents;
    let c = Color::linear_rgba(color[0], color[1], color[2], color[3]).to_srgba();
    let intensity = crate::lighting::intensity(light);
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
pub fn emissive(value: u32, index: usize) -> bool {
    static MASK: std::sync::OnceLock<std::collections::BTreeMap<u32, Vec<usize>>> =
        std::sync::OnceLock::new();
    MASK.get_or_init(|| serde_json::from_str(include_str!("data/item-emissive24.json")).unwrap())
        .get(&value)
        .is_some_and(|mask| mask.binary_search(&index).is_ok())
}

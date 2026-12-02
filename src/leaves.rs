//! Leaf appearance is driven by packed season data, independently of growth AI.
use bevy::{mesh::VertexAttributeValues, prelude::*};
pub fn supported(value: u32) -> bool {
    matches!(value & 1023, 12 | 13 | 14 | 225 | 256 | 263)
}
pub fn deciduous(value: u32) -> bool {
    matches!(value & 1023, 12 | 13 | 256 | 263)
}
pub fn tile(value: u32) -> u32 {
    let id = value & 1023;
    match (id, (value >> 17) & 3) {
        (12 | 13 | 256 | 263, 2) => 106,
        (12 | 263, 3) | (13, _) => 107,
        (12 | 263, _) => 52,
        _ => 132,
    }
}
pub(crate) fn bytes(color: [f32; 4]) -> [u8; 3] {
    let c = Color::linear_rgba(color[0], color[1], color[2], 1.).to_srgba();
    [c.red, c.green, c.blue].map(|c| (255. * c).round().clamp(0., 255.) as u8)
}
fn linear(rgb: [u8; 3]) -> [f32; 4] {
    Color::srgb_u8(rgb[0], rgb[1], rgb[2])
        .to_linear()
        .to_f32_array()
}
fn lerp(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t) as u8)
}
pub fn color(value: u32, climate: [f32; 4], cell: Option<IVec3>) -> [f32; 4] {
    if !deciduous(value) {
        return climate;
    }
    let data = value >> 14;
    let t = (data & 7) as f32 / 7.;
    let base = bytes(climate);
    let rgb = match (data >> 3) & 3 {
        2 => [255; 3],
        3 => lerp([160, 255, 90], base, t),
        1 => {
            let (a, b, lightening) = match value & 1023 {
                12 => ([230, 80, 0], [255, 130, 20], 2.),
                13 => ([220, 170, 30], [255, 230, 70], 1.25),
                256 => ([192, 100, 0], [192, 150, 0], 1.25),
                _ => ([220, 130, 20], [255, 190, 60], 1.5),
            };
            let random = cell.map_or(0.5, |p| {
                crate::noise::hash(
                    p.x.wrapping_add(59i32.wrapping_mul(p.y))
                        .wrapping_add(2497i32.wrapping_mul(p.z)) as u32,
                ) as f32
                    / 4294967295f32
            });
            let target = lerp(a, b, random);
            let t = (t * 1.33).min(1.);
            let hat = 1. - (2. * t - 1.).abs();
            let gain = 1. + (lightening - 1.) * hat;
            lerp(base, target, t).map(|c| (f32::from(c) * gain).clamp(0., 255.) as u8)
        }
        _ => base,
    };
    linear(rgb)
}
pub fn world_color(world: &crate::terrain::Terrain, p: IVec3, value: u32) -> [f32; 4] {
    color(
        value,
        world.tint_at(p, (value & 1023) as u16, true),
        Some(p),
    )
}
/// A white winter cube supplies the source's actual per-face lighting, with no
/// division by a climate channel near zero. All seasonal values share its shape.
pub fn mesh(value: u32, mode: crate::draw_models::Mode, tint: [f32; 4]) -> Mesh {
    let source = crate::draw_models::model(12 | (16 << 14))
        .expect("original winter leaf cube")
        .geometry(mode);
    let mut mesh = source.mesh();
    if let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0) {
        let slot = tile(value);
        for p in uv {
            p[0] += ((slot % 16) as f32 - 10.) / 16.;
            p[1] += ((slot / 16) as f32 - 6.) / 16.;
        }
    }
    let rgb = bytes(tint);
    if let Some(VertexAttributeValues::Float32x4(colors)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    {
        for (i, c) in colors.iter_mut().enumerate() {
            *c = linear(std::array::from_fn(|j| {
                ((u32::from(rgb[j]) * u32::from(source.vertices[i].color[j])) / 255) as u8
            }));
        }
    }
    mesh
}

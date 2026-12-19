//! Terrain lighting for world models and dropped items.
//! Scene light is replicated; a missing light chunk retains the last sample.
use bevy::{
    math::{IVec3, Vec3, VectorSpace},
    mesh::VertexAttributeValues,
    prelude::{Color, LinearRgba, Mesh},
};
use sc_world::terrain::Terrain;

pub(crate) struct ModelLight {
    pub level: f32,
    pub tint: LinearRgba,
    next_sample: f64,
}

impl ModelLight {
    pub fn new(terrain: &Terrain, point: Vec3, now: f64) -> Self {
        let level = model_light(terrain, point).unwrap_or_else(|| {
            let sky = &terrain.environment;
            f32::from(sc_world::lighting::sky(sky.sky, sky.moon))
        });
        Self::at(level, now)
    }

    fn at(level: f32, now: f64) -> Self {
        Self {
            level,
            tint: model_tint(level),
            next_sample: now + 0.1,
        }
    }

    pub fn update(&mut self, terrain: &Terrain, point: Vec3, now: f64) -> bool {
        if now < self.next_sample {
            return false;
        }
        let next = Self::at(model_light(terrain, point).unwrap_or(self.level), now);
        let changed = next.tint != self.tint;
        *self = next;
        changed
    }
}

fn model_light(terrain: &Terrain, point: Vec3) -> Option<f32> {
    let p = point - Vec3::splat(0.5);
    let base = p.floor().as_ivec3();
    let mut corners = [[[0.; 2]; 2]; 2];
    for (x, plane) in corners.iter_mut().enumerate() {
        for (y, row) in plane.iter_mut().enumerate() {
            for (z, level) in row.iter_mut().enumerate() {
                let cell = base + IVec3::new(x as i32, y as i32, z as i32);
                *level = f32::from(terrain.try_light_at(cell)?);
            }
        }
    }
    Some(crate::vertex_light::trilinear(corners, p - p.floor()).clamp(0., 15.))
}

fn model_tint(level: f32) -> LinearRgba {
    let low = crate::render::light_intensity(level.floor() as u8);
    let high = crate::render::light_intensity(level.ceil() as u8);
    let value = low.lerp(high, level.fract());
    Color::srgb(value, value, value).to_linear()
}

/// Sample the raised resting position before the sine bob.
pub fn sample(world: &Terrain, position: Vec3, previous: u8) -> u8 {
    let p = position.floor().as_ivec3();
    if !(0..sc_core::WORLD_HEIGHT - 1).contains(&p.y)
        || world
            .chunks
            .get(&sc_world::terrain::key(p))
            .is_none_or(|c| c.light.is_none())
    {
        return previous;
    }
    let f = (position.y - p.y as f32 - 0.75).max(0.) / 0.25;
    let low = f32::from(world.display_light_at(p));
    let high = f32::from(world.display_light_at(p + IVec3::Y));
    (low + (high - low) * f) as u8
}
/// A pickable snapshot can arrive before the cell-removal packet. Bootstrap
/// only fresh, unstuck drops from adjacent known transparent light, exactly as
/// the terrain's one-cell display preview; never propagate or write authority.
pub fn fresh(world: &Terrain, position: Vec3, previous: u8, fresh: bool) -> u8 {
    let sampled = sample(world, position, previous);
    let p = position.floor().as_ivec3();
    if !fresh || sc_world::lighting::block(world.value(p)).transparent {
        return sampled;
    }
    [
        IVec3::X,
        IVec3::NEG_X,
        IVec3::Y,
        IVec3::NEG_Y,
        IVec3::Z,
        IVec3::NEG_Z,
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

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::IVec2;

    #[test]
    fn model_light_interpolates_cell_centers_and_requires_all_neighbors() {
        let mut terrain = sc_world::terrain::Terrain::new(42, true);
        let mut chunk = sc_world::terrain::Chunk::empty();
        let mut light = sc_world::sections::LightSections::uniform(0);
        light.set_index(0, 12);
        chunk.light = Some(light);
        terrain.chunks.insert(IVec2::ZERO, chunk);
        assert_eq!(model_light(&terrain, Vec3::splat(0.5)), Some(12.));
        assert_eq!(model_light(&terrain, Vec3::ONE), Some(1.5));
        assert_eq!(model_light(&terrain, Vec3::new(0., 1., 1.)), None);
    }
}

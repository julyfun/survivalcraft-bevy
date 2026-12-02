//! Actual original DrawBlock queued vertices, UVs, colors, textures and presentation metadata.
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use std::{
    collections::BTreeMap,
    io::{Cursor, Read},
    sync::OnceLock,
};
#[path = "pumpkin_draw_parity.rs"]
mod pumpkin_parity;
pub use pumpkin_parity::verify as verify_pumpkins;
#[derive(Clone, Copy)]
pub struct Vertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub color: [u8; 4],
}
pub struct Geometry {
    pub texture: String,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}
#[derive(Clone, Copy)]
enum Source {
    Canonical,
    Weapon,
    Editor,
    Pumpkin,
}
pub struct Model {
    pub value: u32,
    source: Source,
    geometry: [usize; 6],
    pub billboard: bool,
    pub icon_view: [f32; 3],
    pub icon_offset: [f32; 3],
    pub icon_scale: f32,
    pub first_person_scale: f32,
    pub first_person_rotation: [f32; 3],
    pub first_person_offset: [f32; 3],
}
#[derive(Clone, Copy)]
pub enum Mode {
    Ui = 0,
    First = 1,
    Third = 2,
    World = 3,
}
pub struct Data {
    pub geometries: Vec<Geometry>,
    pub models: Vec<Model>,
    lookup: BTreeMap<u32, usize>,
}
fn word(c: &mut Cursor<Vec<u8>>) -> u32 {
    let mut b = [0; 4];
    c.read_exact(&mut b).unwrap();
    u32::from_le_bytes(b)
}
fn float(c: &mut Cursor<Vec<u8>>) -> f32 {
    f32::from_bits(word(c))
}
fn vector(c: &mut Cursor<Vec<u8>>) -> [f32; 3] {
    std::array::from_fn(|_| float(c))
}
pub fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| {
        decode(
            include_bytes!("data/draw-models24.bin.gz"),
            Source::Canonical,
        )
    })
}
pub fn weapon_data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| decode(include_bytes!("data/weapon-draw24.bin.gz"), Source::Weapon))
}
fn pumpkin_data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| {
        decode_bytes(
            include_bytes!("data/pumpkin-draw24.bin").to_vec(),
            Source::Pumpkin,
        )
    })
}
pub fn editor_data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| {
        decode(
            include_bytes!("data/weapon-editor-draw24.bin.gz"),
            Source::Editor,
        )
    })
}
pub fn editor_model(value: u32) -> Option<&'static Model> {
    let canonical = model(value)?;
    let d = editor_data();
    d.lookup.get(&canonical.value).map(|&i| &d.models[i])
}
fn decode(compressed: &[u8], source: Source) -> Data {
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(compressed)
        .read_to_end(&mut bytes)
        .unwrap();
    decode_bytes(bytes, source)
}
fn decode_bytes(bytes: Vec<u8>, source: Source) -> Data {
    let mut c = Cursor::new(bytes);
    let mut magic = [0; 8];
    c.read_exact(&mut magic).unwrap();
    assert_eq!(&magic, b"DB24\x02\0\0\0");
    let (ng, nm) = (word(&mut c), word(&mut c));
    let mut geometries = Vec::new();
    for _ in 0..ng {
        let mut length = [0; 2];
        c.read_exact(&mut length).unwrap();
        let mut name = vec![0; u16::from_le_bytes(length) as usize];
        c.read_exact(&mut name).unwrap();
        let (nv, ni) = (word(&mut c), word(&mut c));
        let mut vertices = Vec::new();
        for _ in 0..nv {
            let position = vector(&mut c);
            let uv = [float(&mut c), float(&mut c)];
            let mut color = [0; 4];
            c.read_exact(&mut color).unwrap();
            vertices.push(Vertex {
                position,
                uv,
                color,
            });
        }
        let indices = (0..ni).map(|_| word(&mut c)).collect();
        geometries.push(Geometry {
            texture: String::from_utf8(name).unwrap(),
            vertices,
            indices,
        });
    }
    let mut models = Vec::new();
    let mut lookup = BTreeMap::new();
    for _ in 0..nm {
        let value = word(&mut c);
        let geometry = std::array::from_fn(|_| word(&mut c) as usize);
        let billboard = word(&mut c) != 0;
        let model = Model {
            value,
            source,
            geometry,
            billboard,
            icon_view: vector(&mut c),
            icon_offset: vector(&mut c),
            icon_scale: float(&mut c),
            first_person_scale: float(&mut c),
            first_person_rotation: vector(&mut c),
            first_person_offset: vector(&mut c),
        };
        lookup.insert(value, models.len());
        models.push(model);
    }
    assert_eq!(c.position() as usize, c.get_ref().len());
    Data {
        geometries,
        models,
        lookup,
    }
}
pub fn model(value: u32) -> Option<&'static Model> {
    let d = data();
    let value = value & !0x3c00;
    let mut clean = if crate::item_damage::properties(value).durability >= 0 {
        crate::item_damage::set(value, 0)
    } else {
        value
    };
    // EggBlock.DrawBlock uses only egg type and scale; laid/rot bits change food/spawn
    // behavior but shares exactly the same mesh with its canonical catalog counterpart.
    if clean & 1023 == 118 {
        clean &= !((2 | 65536) << 14);
    }
    let original = d
        .lookup
        .get(&value)
        .or_else(|| d.lookup.get(&clean))
        .map(|&i| &d.models[i]);
    if original.is_some() {
        return original;
    }
    let contents = clean & 1023;
    let data = clean >> 14;
    if matches!(contents, 131 | 244) {
        // DrawBlock reads size only. Even-size states already exist in the
        // canonical table with the dead flag; reuse those unchanged captures.
        let canonical = contents | (((data & 7) | 8) << 14);
        if let Some(&i) = d.lookup.get(&canonical) {
            return Some(&d.models[i]);
        }
        let extra = pumpkin_data();
        return extra
            .lookup
            .get(&(contents | ((data & 7) << 14)))
            .map(|&i| &extra.models[i]);
    }
    // Original bow/crossbow DrawBlock use the draw and arrow bits; Musket
    // DrawBlock selects only the hammer. Other packed data remains gameplay data.
    let key = match contents {
        191 | 200 => contents | ((data & 255) << 14),
        212 => contents | ((data & 4) << 14),
        _ => return None,
    };
    if let Some(&index) = d.lookup.get(&key) {
        return Some(&d.models[index]);
    }
    let weapons = weapon_data();
    weapons
        .lookup
        .get(&key)
        .map(|&index| &weapons.models[index])
}
impl Model {
    fn source(&self) -> &'static Data {
        match self.source {
            Source::Canonical => data(),
            Source::Weapon => weapon_data(),
            Source::Editor => editor_data(),
            Source::Pumpkin => pumpkin_data(),
        }
    }
    pub fn projected(&self) -> &'static Geometry {
        &self.source().geometries[self.geometry[5]]
    }
    pub fn geometry(&self, mode: Mode) -> &'static Geometry {
        &self.source().geometries[self.geometry[mode as usize]]
    }
    pub fn icon_rotation(&self) -> Quat {
        Transform::from_translation(Vec3::from_array(self.icon_view))
            .looking_at(Vec3::ZERO, Vec3::Y)
            .rotation
            .conjugate()
    }
}
impl Geometry {
    pub fn world_mesh(&self, value: u32, tint: [f32; 4]) -> Mesh {
        let mut mesh = self.mesh();
        let id = (value & 1023) as u16;
        let original = crate::terrain::tint_color(id, 8, 15, 64, true);
        if original != [1.; 4]
            && let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
        {
            for (i, c) in colors.iter_mut().enumerate() {
                // Original Grass draws only its top with the climate color; other faces stay white.
                if id != 8 || (12..16).contains(&i) {
                    for channel in 0..3 {
                        c[channel] *= tint[channel] / original[channel].max(0.00001);
                    }
                }
            }
        }
        mesh
    }
    pub fn mesh(&self) -> Mesh {
        self.build(false)
    }
    pub fn projected_mesh(&self) -> Mesh {
        self.build(true)
    }
    fn build(&self, projected: bool) -> Mesh {
        let positions: Vec<_> = self
            .vertices
            .iter()
            .map(|v| {
                if projected {
                    // Original widget clip XY to the 1.8-world-unit icon viewport. Reverse depth only.
                    [
                        v.position[0] * 0.9,
                        v.position[1] * 0.9,
                        (0.5 - v.position[2]) * 20.,
                    ]
                } else {
                    v.position
                }
            })
            .collect();
        let uv: Vec<_> = self.vertices.iter().map(|v| v.uv).collect();
        let colors: Vec<_> = self
            .vertices
            .iter()
            .map(|v| {
                Color::srgba_u8(v.color[0], v.color[1], v.color[2], v.color[3])
                    .to_linear()
                    .to_f32_array()
            })
            .collect();
        // Original primitives use clockwise front faces; Bevy uses counter-clockwise.
        let indices: Vec<_> = self
            .indices
            .chunks_exact(3)
            .flat_map(|t| [t[0], t[2], t[1]])
            .collect();
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices))
        .with_computed_smooth_normals()
    }
}
pub fn mesh(value: u32, mode: Mode) -> Option<Mesh> {
    if crate::leaves::supported(value) {
        let climate = crate::terrain::tint_color((value & 1023) as u16, 8, 15, 64, true);
        return Some(crate::leaves::mesh(
            value,
            mode,
            crate::leaves::color(value, climate, None),
        ));
    }
    model(value).map(|m| m.geometry(mode).mesh())
}

pub fn verify() -> Result<serde_json::Value, String> {
    let d = data();
    let mut max_projection_error = 0f32;
    let mut max_billboard_error = 0f32;
    let mut source_vertices = 0;
    let mut billboard_values = 0;
    for m in &d.models {
        if !m.first_person_scale.is_finite()
            || m.first_person_rotation
                .iter()
                .chain(m.first_person_offset.iter())
                .any(|v| !v.is_finite())
        {
            return Err(format!("Invalid original pose {}", m.value));
        }
        for mode in [Mode::Ui, Mode::First, Mode::Third, Mode::World] {
            let g = m.geometry(mode);
            source_vertices += g.vertices.len();
            if !g.indices.len().is_multiple_of(3)
                || g.indices.iter().any(|&i| i as usize >= g.vertices.len())
                || g.vertices
                    .iter()
                    .any(|v| v.position.iter().chain(v.uv.iter()).any(|f| !f.is_finite()))
            {
                return Err(format!("Invalid original mesh {}", m.value));
            }
        }
        let ui = m.geometry(Mode::Ui);
        let expected = &d.geometries[m.geometry[5]];
        if ui.vertices.len() != expected.vertices.len() {
            return Err(format!("Projected vertex count {}", m.value));
        }
        let r = m.icon_rotation();
        for (a, b) in ui.vertices.iter().zip(&expected.vertices) {
            let p =
                r * (Vec3::from_array(a.position) * m.icon_scale + Vec3::from_array(m.icon_offset));
            max_projection_error = max_projection_error
                .max((p.x / 0.9 - b.position[0]).abs())
                .max((p.y / 0.9 - b.position[1]).abs());
        }
        if m.billboard {
            billboard_values += 1;
            let world = m.geometry(Mode::World);
            let turned = &d.geometries[m.geometry[4]];
            if world.vertices.len() != turned.vertices.len() {
                return Err(format!("Billboard vertex count {}", m.value));
            }
            let right = Vec3::Z;
            let up = Vec3::Y;
            let r = Mat3::from_cols(right, up, right.cross(up));
            for (a, b) in world.vertices.iter().zip(&turned.vertices) {
                max_billboard_error = max_billboard_error.max(
                    (r * Vec3::from_array(a.position) - Vec3::from_array(b.position))
                        .abs()
                        .max_element(),
                );
            }
        }
    }
    if max_billboard_error > 0.00001 {
        return Err(format!(
            "Original projection error {max_projection_error}, billboard error {max_billboard_error}"
        ));
    }
    Ok(
        serde_json::json!({"values":d.models.len(),"unique_geometries":d.geometries.len(),"mode_vertices":source_vertices,"billboard_values":billboard_values,"unit_mesh_icon_reconstruction_max_error":max_projection_error,"uses_actual_original_projected_meshes":true,"max_original_billboard_error":max_billboard_error}),
    )
}
#[cfg(test)]
mod tests {
    #[test]
    fn original_drawblock_modes_and_icon_projection() {
        let report = super::verify().unwrap();
        std::fs::write(
            "validation/draw24-reference-report.json",
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
    }
}

#[cfg(test)]
mod egg_alias_tests {
    #[test]
    fn original_egg_type_mesh_aliases_for_laid_and_rot_states() {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/furnace24/egg-aliases.json"))
                .unwrap();
        for alias in data["aliases"].as_array().unwrap() {
            let value = alias["value"].as_u64().unwrap() as u32;
            let canonical = alias["canonical"].as_u64().unwrap() as u32;
            assert_eq!(
                super::model(value).map(|m| m.value),
                Some(canonical),
                "value {value}"
            );
        }
    }
}

#[cfg(test)]
#[path = "weapon_draw_tests.rs"]
mod weapon_tests;

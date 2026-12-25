//! Standalone item geometry for 2.4 block models.
use sc_core::builtin::Json;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use serde::Deserialize;

#[derive(Deserialize, PartialEq)]
pub struct Vertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub face: usize,
    pub color: [u8; 4],
}
#[derive(Deserialize, PartialEq)]
pub struct Model {
    pub id: u32,
    pub draw_scale: f32,
    pub first_person_scale: f32,
    pub first_person_rotation: [f32; 3],
    pub first_person_offset: [f32; 3],
    pub icon_scale: f32,
    pub icon_view: [f32; 3],
    pub icon_offset: [f32; 3],
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}
#[derive(Deserialize)]
struct Data {
    meshes: Vec<Model>,
}
static MODELS: Json<Data> = Json::new(
    "standalone item meshes",
    include_bytes!("../../../data/bucket-models24.json"),
)
.checked(|data: &Data| {
    if data.meshes.is_empty()
        || data.meshes.iter().any(|mesh| {
            !mesh.indices.len().is_multiple_of(3)
                || mesh
                    .indices
                    .iter()
                    .any(|&i| i as usize >= mesh.vertices.len())
        })
    {
        return Err("Invalid standalone item mesh index table");
    }
    Ok(())
});

pub fn validate_metadata() -> Result<(), &'static str> {
    MODELS.validate()
}

pub fn originals() -> &'static [Model] {
    MODELS.get().map_or(&[], |data| data.meshes.as_slice())
}
pub fn mesh(value: u32) -> Option<Mesh> {
    let model = originals().iter().find(|m| m.id == value & 1023)?;
    let positions: Vec<_> = model
        .vertices
        .iter()
        .map(|v| v.position.map(|p| p * model.draw_scale))
        .collect();
    let uv: Vec<_> = model.vertices.iter().map(|v| v.uv).collect();
    let colors: Vec<[f32; 4]> = model
        .vertices
        .iter()
        .map(|v| {
            Color::srgba_u8(v.color[0], v.color[1], v.color[2], v.color[3])
                .to_linear()
                .to_f32_array()
        })
        .collect();
    const NORMALS: [Vec3; 6] = [
        Vec3::Z,
        Vec3::X,
        Vec3::NEG_Z,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
    ];
    let mut indices = Vec::with_capacity(model.indices.len());
    for tri in model.indices.chunks_exact(3) {
        let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| Vec3::from_array(positions[i as usize]));
        // Original graphics use clockwise winding; Bevy uses counter-clockwise.
        let reverse = (b - a)
            .cross(c - a)
            .dot(NORMALS[model.vertices[tri[0] as usize].face])
            < 0.;
        indices.extend(if reverse {
            [tri[0], tri[2], tri[1]]
        } else {
            [tri[0], tri[1], tri[2]]
        });
    }
    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices))
        .with_computed_smooth_normals(),
    )
}

#[derive(Clone, Debug, PartialEq)]
pub struct IconRegion {
    pub image: Handle<Image>,
    pub rect: Rect,
}

#[derive(Resource)]
pub struct Icons {
    pub blocks: Handle<Image>,
    pub sources: std::collections::BTreeSet<AssetId<Image>>,
    pub tile_size: f32,
    pub generation: u64,
    pub items: std::collections::BTreeMap<u32, IconRegion>,
    pub editors: std::collections::BTreeMap<u32, IconRegion>,
}

impl Icons {
    pub fn new(blocks: Handle<Image>) -> Self {
        let mut sources = std::collections::BTreeSet::new();
        sources.insert(blocks.id());
        Self {
            blocks,
            sources,
            tile_size: 32.,
            generation: 0,
            items: std::collections::BTreeMap::new(),
            editors: std::collections::BTreeMap::new(),
        }
    }
    pub fn editor_image(&self, value: u32) -> Option<&IconRegion> {
        crate::draw_models::editor_model(value).and_then(|m| self.editors.get(&m.value))
    }
    pub fn image(&self, value: u32) -> Option<&IconRegion> {
        crate::draw_models::model(value).and_then(|m| self.items.get(&m.value))
    }
}

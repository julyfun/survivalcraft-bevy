//! Browser scheduling and mesh transport. Both clients build with ChunkMesh::build.
use super::{ATTRIBUTE_PACKED_COLOR, ChunkMesh, IVec2, MeshBatch, Terrain};
use sc_world::terrain::mesh_transfer;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, Mesh, PrimitiveTopology, VertexAttributeValues},
};
use js_sys::{Array, Float32Array, Int32Array, Uint16Array, Uint32Array};
use std::cell::RefCell;
use wasm_bindgen::{JsCast, JsValue, prelude::wasm_bindgen};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = window)]
    fn reserveTerrainMesh() -> u32;
    #[wasm_bindgen(js_namespace = window)]
    fn postTerrainMesh(id: u32, request: Array);
    #[wasm_bindgen(js_namespace = window)]
    fn takeTerrainMesh(id: u32) -> JsValue;
    #[wasm_bindgen(js_namespace = window)]
    fn forgetTerrainMesh(id: u32);
}

pub(super) struct Job(u32);

impl Job {
    pub(super) fn start(world: &Terrain, key: IVec2) -> Option<Self> {
        let id = reserveTerrainMesh();
        if id == 0 {
            return None;
        }
        let request = mesh_transfer::encode(world, key);
        let sections: Vec<_> = world
            .partial
            .get(&key)
            .into_iter()
            .flatten()
            .copied()
            .collect();
        request.push(&Int32Array::from(sections.as_slice()));
        request.push(&JsValue::from_f64(f64::from(super::dark_area_brightness())));
        postTerrainMesh(id, request);
        Some(Self(id))
    }

    pub(super) fn poll(&self) -> Option<Result<MeshBatch, ()>> {
        let data = takeTerrainMesh(self.0);
        if data.is_undefined() {
            return None;
        }
        Some(
            data.dyn_into::<Array>()
                .map(|array| {
                    let sections = array.get(0).unchecked_into::<Int32Array>().to_vec();
                    let parts = array
                        .iter()
                        .skip(1)
                        .map(|v| {
                            let a: Array = v.unchecked_into();
                            let sy = a.pop().as_f64().unwrap() as i32;
                            (sy, decode_chunk(a))
                        })
                        .collect();
                    MeshBatch { sections, parts }
                })
                .map_err(|_| ()),
        )
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        forgetTerrainMesh(self.0);
    }
}

thread_local! {
    static HALO: RefCell<Terrain> = RefCell::new(Terrain::new(0, false));
}

pub fn build(request: Array) -> Array {
    if request.length() > 0 {
        let last = request.get(request.length() - 1);
        if let Some(brightness) = last.as_f64() {
            request.pop();
            super::set_dark_area_brightness(brightness as f32);
        }
    }
    let sections = request.pop().unchecked_into::<Int32Array>();
    let batch = HALO.with_borrow_mut(|world| {
        let key = mesh_transfer::decode(request, world);
        MeshBatch::build(world, key, &sections.to_vec())
    });
    let output = Array::new();
    output.push(&sections);
    for (sy, chunk) in batch.parts {
        let encoded = encode_chunk(chunk);
        encoded.push(&JsValue::from_f64(sy as f64));
        output.push(&encoded);
    }
    output
}
fn encode_chunk(chunk: ChunkMesh) -> Array {
    let result = Array::new();
    let lamps: Vec<_> = chunk
        .lamps
        .iter()
        .flat_map(|(p, light, face)| [p.x, p.y, p.z, i32::from(*light), i32::from(*face)])
        .collect();
    result.push(&Int32Array::from(lamps.as_slice()));
    result.push(&encode_mesh(&chunk.terrain));
    result.push(
        &chunk
            .fire
            .as_ref()
            .map_or(JsValue::NULL, |mesh| encode_mesh(mesh).into()),
    );
    result.push(
        &chunk
            .cutout
            .as_ref()
            .map_or(JsValue::NULL, |mesh| encode_mesh(mesh).into()),
    );
    result
}

fn decode_chunk(result: Array) -> ChunkMesh {
    let lamps = result.get(0).unchecked_into::<Int32Array>().to_vec();
    let fire = result.get(2);
    let cutout = result.get(3);
    ChunkMesh {
        lamps: lamps
            .chunks_exact(5)
            .map(|v| {
                (
                    bevy::math::IVec3::new(v[0], v[1], v[2]),
                    v[3] as u8,
                    v[4] as u8,
                )
            })
            .collect(),
        terrain: decode_mesh(result.get(1).unchecked_into()),
        cutout: (!cutout.is_null() && !cutout.is_undefined())
            .then(|| decode_mesh(cutout.unchecked_into())),
        fire: (!fire.is_null()).then(|| decode_mesh(fire.unchecked_into())),
    }
}

fn encode_mesh(mesh: &Mesh) -> Array {
    let result = Array::new();
    for attribute in [
        Mesh::ATTRIBUTE_POSITION,
        Mesh::ATTRIBUTE_NORMAL,
        Mesh::ATTRIBUTE_UV_0,
        Mesh::ATTRIBUTE_UV_1,
        Mesh::ATTRIBUTE_COLOR,
    ] {
        let values = match mesh.attribute(attribute) {
            Some(VertexAttributeValues::Float32x2(values)) => {
                Float32Array::from(values.as_flattened()).into()
            }
            Some(VertexAttributeValues::Float32x3(values)) => {
                Float32Array::from(values.as_flattened()).into()
            }
            Some(VertexAttributeValues::Float32x4(values)) => {
                Float32Array::from(values.as_flattened()).into()
            }
            _ => JsValue::NULL,
        };
        result.push(&values);
    }
    let packed_colors = match mesh.attribute(ATTRIBUTE_PACKED_COLOR) {
        Some(VertexAttributeValues::Unorm16x4(values)) => {
            Uint16Array::from(values.as_flattened()).into()
        }
        _ => JsValue::NULL,
    };
    result.push(&packed_colors);
    let indices = match mesh.indices() {
        Some(Indices::U16(indices)) => Uint16Array::from(indices.as_slice()).into(),
        Some(Indices::U32(indices)) => Uint32Array::from(indices.as_slice()).into(),
        None => JsValue::NULL,
    };
    result.push(&indices);
    result
}

fn vertices<const N: usize>(values: JsValue) -> Vec<[f32; N]> {
    let values: Float32Array = values.unchecked_into();
    let mut result = vec![[0.; N]; values.length() as usize / N];
    values.copy_to(result.as_flattened_mut());
    result
}

fn decode_mesh(data: Array) -> Mesh {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices::<3>(data.get(0)))
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vertices::<2>(data.get(2)));
    let normals = data.get(1);
    if !normals.is_null() {
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vertices::<3>(normals));
    }
    let tiles = data.get(3);
    if !tiles.is_null() {
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, vertices::<2>(tiles));
    }
    let colors = data.get(4);
    if !colors.is_null() {
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vertices::<4>(colors));
    }
    let packed = data.get(5);
    if !packed.is_null() {
        let words = packed.unchecked_into::<Uint16Array>().to_vec();
        let colors: Vec<[u16; 4]> = words
            .chunks_exact(4)
            .map(|c| [c[0], c[1], c[2], c[3]])
            .collect();
        mesh.insert_attribute(
            ATTRIBUTE_PACKED_COLOR,
            VertexAttributeValues::Unorm16x4(colors),
        );
    }
    let indices = data.get(6);
    if !indices.is_null() {
        if indices.is_instance_of::<Uint16Array>() {
            mesh.insert_indices(Indices::U16(indices.unchecked_into::<Uint16Array>().to_vec()));
        } else {
            mesh.insert_indices(Indices::U32(indices.unchecked_into::<Uint32Array>().to_vec()));
        }
    }
    mesh
}

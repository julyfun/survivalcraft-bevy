//! Typed arrays copied out of Wasm memory for transfer to the mesh worker.
use super::{Chunk, IVec2, Terrain};
use js_sys::{Array, Int32Array, Uint8Array, Uint16Array, Uint32Array};
use std::{cell::RefCell, collections::HashMap, sync::Arc};
use wasm_bindgen::{JsCast, JsValue};

thread_local! {
    // The worker receives jobs in order and retains only the previous job's halo.
    static SENT: RefCell<HashMap<IVec2, Arc<()>>> = RefCell::new(HashMap::new());
}

pub fn encode(world: &Terrain, key: IVec2) -> Array {
    let request = Array::new();
    request.push(&Int32Array::from(
        &[
            key.x,
            key.y,
            world.environment.season_temperature,
            world.environment.season_humidity,
        ][..],
    ));
    request.push(&Uint8Array::from(&world.tiles[..]));
    let previous = SENT.take();
    let mut sent = HashMap::with_capacity(9);
    for k in Terrain::mesh_halo(key) {
        let Some(chunk) = world.chunks.get(&k) else {
            continue;
        };
        let entry = Array::new();
        entry.push(&Int32Array::from(&k.to_array()[..]));
        sent.insert(k, chunk.mesh_version.clone());
        request.push(&entry);
        if previous
            .get(&k)
            .is_some_and(|version| Arc::ptr_eq(version, &chunk.mesh_version))
        {
            continue;
        }
        let flat_cells = chunk.cells.to_flat();
        entry.push(&Uint16Array::from(flat_cells.as_ref()));
        let climate: Vec<_> = chunk.climate.iter().flat_map(|&(t, h)| [t, h]).collect();
        entry.push(&Uint8Array::from(climate.as_slice()));
        entry.push(
            &chunk
                .light
                .as_ref()
                .map_or(JsValue::NULL, |light| {
                    let flat = light.to_flat();
                    Uint8Array::from(flat.as_ref()).into()
                }),
        );
        let variants: Vec<_> = chunk
            .variants
            .iter()
            .flat_map(|(&i, &v)| [i as u32, v])
            .collect();
        entry.push(&Uint32Array::from(variants.as_slice()));
        let preview: Vec<_> = chunk
            .light_preview
            .iter()
            .flat_map(|(&i, &v)| [i as u32, u32::from(v)])
            .collect();
        entry.push(&Uint32Array::from(preview.as_slice()));
    }
    SENT.set(sent);
    request
}

pub fn decode(request: Array, world: &mut Terrain) -> IVec2 {
    let header: Int32Array = request.get(0).unchecked_into();
    let key = IVec2::new(header.get_index(0), header.get_index(1));
    world.replica = true;
    world.environment.season_temperature = header.get_index(2);
    world.environment.season_humidity = header.get_index(3);
    request
        .get(1)
        .unchecked_into::<Uint8Array>()
        .copy_to(&mut world.tiles);
    let mut halo = Vec::with_capacity(9);
    for entry in request.iter().skip(2) {
        let entry: Array = entry.unchecked_into();
        let key: Int32Array = entry.get(0).unchecked_into();
        let key = IVec2::new(key.get_index(0), key.get_index(1));
        halo.push(key);
        if entry.length() == 1 {
            continue;
        }
        let climate = entry.get(2).unchecked_into::<Uint8Array>().to_vec();
        let light = entry.get(3);
        let variants = entry.get(4).unchecked_into::<Uint32Array>().to_vec();
        let preview = entry.get(5).unchecked_into::<Uint32Array>().to_vec();
        let flat_cells = entry.get(1).unchecked_into::<Uint16Array>().to_vec();
        let mut cells = crate::sections::BlockSections::empty();
        for (i, id) in flat_cells.into_iter().enumerate() {
            if id != 0 {
                cells.set_index(i, id);
            }
        }
        cells.compact();
        world.chunks.insert(
            key,
            Chunk {
                cells,
                climate: std::array::from_fn(|i| (climate[2 * i], climate[2 * i + 1])),
                light: (!light.is_null()).then(|| {
                    crate::sections::LightSections::from_flat(
                        &light.unchecked_into::<Uint8Array>().to_vec(),
                    )
                }),
                light_revision: 0,
                variants: Arc::new(
                    variants
                        .chunks_exact(2)
                        .map(|pair| (pair[0] as usize, pair[1]))
                        .collect(),
                ),
                light_preview: preview
                    .chunks_exact(2)
                    .map(|pair| (pair[0] as usize, pair[1] as u8))
                    .collect(),
                mesh_version: Arc::default(),
            },
        );
    }
    world.chunks.retain(|k, _| halo.contains(k));
    key
}

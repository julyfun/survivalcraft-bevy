//! Typed arrays copied out of Wasm memory for transfer to the mesh worker.
use super::{Chunk, IVec2, Terrain};
use js_sys::{Array, Int32Array, Uint8Array, Uint32Array};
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
        let cells: Vec<_> = chunk
            .network_runs()
            .into_iter()
            .flat_map(|(n, v)| [n, v])
            .collect();
        entry.push(&Uint32Array::from(cells.as_slice()));
        let climate: Vec<_> = chunk.climate.iter().flat_map(|&(t, h)| [t, h]).collect();
        entry.push(&Uint8Array::from(climate.as_slice()));
        entry.push(&chunk.light.as_ref().map_or(JsValue::NULL, |light| {
            let runs: Vec<_> = light
                .to_runs()
                .into_iter()
                .flat_map(|(n, v)| [n, u32::from(v)])
                .collect();
            Uint32Array::from(runs.as_slice()).into()
        }));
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
        let cells = entry.get(1).unchecked_into::<Uint32Array>().to_vec();
        let mut chunk = Chunk::from_runs(cells.chunks_exact(2).map(|r| (r[0], r[1])).collect());
        chunk.climate = std::array::from_fn(|i| (climate[2 * i], climate[2 * i + 1]));
        if !light.is_null() {
            let light = light.unchecked_into::<Uint32Array>().to_vec();
            let runs: Vec<_> = light.chunks_exact(2).map(|r| (r[0], r[1] as u8)).collect();
            chunk.light = Some(crate::sections::LightSections::from_runs(&runs));
        }
        world.chunks.insert(key, chunk);
    }
    world.chunks.retain(|k, _| halo.contains(k));
    key
}

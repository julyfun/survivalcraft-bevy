//! Typed arrays copied out of Wasm memory for transfer to the mesh worker.
use super::{IVec2, Terrain};
use js_sys::{Array, Int32Array, Uint8Array};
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
    request.push(&Uint8Array::from(
        &super::encode_collidable(&world.collidable)[..],
    ));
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
        entry.push(&Uint8Array::from(
            crate::terrain_wire::encode_chunk(chunk).as_slice(),
        ));
        entry.push(&chunk.light.as_ref().map_or(JsValue::NULL, |light| {
            Uint8Array::from(crate::terrain_wire::encode_light(light).as_slice()).into()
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
    let mut collidable = [0; 1024];
    request
        .get(2)
        .unchecked_into::<Uint8Array>()
        .copy_to(&mut collidable);
    world.collidable = super::decode_collidable(&collidable);
    let mut halo = Vec::with_capacity(9);
    for entry in request.iter().skip(3) {
        let entry: Array = entry.unchecked_into();
        let key: Int32Array = entry.get(0).unchecked_into();
        let key = IVec2::new(key.get_index(0), key.get_index(1));
        halo.push(key);
        if entry.length() == 1 {
            continue;
        }
        let bytes = entry.get(1).unchecked_into::<Uint8Array>().to_vec();
        let mut chunk = crate::terrain_wire::decode_chunk(&bytes).unwrap();
        let light = entry.get(2);
        if !light.is_null() {
            chunk.light = Some(
                crate::terrain_wire::decode_light(&light.unchecked_into::<Uint8Array>().to_vec())
                    .unwrap(),
            );
        }
        world.chunks.insert(key, chunk);
    }
    world.chunks.retain(|k, _| halo.contains(k));
    key
}

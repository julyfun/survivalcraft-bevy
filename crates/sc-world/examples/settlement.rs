//! Standalone settlement planner. Build its offline atlas with tools/settlement.py.
use bevy::math::{IVec2, ivec2};
use sc_world::{generation::settlement::*, geography::Geography, terrain::Chunk};
use serde_json::json;

#[path = "settlement/scene.rs"]
mod scene;
const GRID: i32 = 4;

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn overview(seed: u32) -> String {
    let geo = Geography::new(seed, Default::default());
    let span = REGION * GRID * 16;
    let mut tiles = Vec::with_capacity((span * span / 16) as usize);
    for z in (ORIGIN..ORIGIN + span).step_by(4) {
        for x in (ORIGIN..ORIGIN + span).step_by(4) {
            let (x, z) = (x as f32, z as f32);
            let y = geo.height(x, z, geo.shore(x, z));
            let water = y < geo.continent().ocean_level() as f32;
            tiles.push(pixel(y, geo.climate(x, z), if water { 18 } else { 0 }));
        }
    }
    let mut sites = Vec::new();
    for z in 0..GRID {
        for x in 0..GRID {
            let s = site(&geo, seed, ivec2(x, z));
            sites.push(json!({"site":s,"ok":s.accepted()}));
        }
    }
    json!({"tiles":tiles,"origin":ORIGIN,"span":span,"grid":GRID,"sites":sites}).to_string()
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn detail(seed: u32, region: u32) -> String {
    let geo = Geography::new(seed, Default::default());
    let s = site(
        &geo,
        seed,
        ivec2(region as i32 % GRID, region as i32 / GRID),
    );
    let center = ivec2(s.x, s.z);
    let tiles = terrain(&geo, seed, center);
    let pieces = layout(seed, center, &tiles);
    json!({"tiles":tiles,"pieces":pieces,"width":WIDTH,"plaza":PLAZA}).to_string()
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn village_mesh(seed: u32, x: i32, z: i32, tiles: &[u32]) -> Vec<f32> {
    let center = ivec2(x, z);
    scene::mesh(seed, center, tiles)
}

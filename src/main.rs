// Dynamic-linking debug/dev builds share allocations across `bevy_dylib.dll` and must keep
// the system allocator; static release desktop builds use mimalloc.
#[cfg(all(
    not(target_arch = "wasm32"),
    not(target_os = "android"),
    not(target_os = "ios"),
    not(debug_assertions),
    not(feature = "dev"),
))]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[cfg(not(all(target_arch = "wasm32", feature = "web-preview")))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    survivalcraft_bevy::run_client()
}

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
fn main() {}

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn start_web_preview(
    blocks: &str,
    database: &str,
    sound_catalog: &str,
    world_names: &str,
    width: u32,
    height: u32,
) -> Result<(), String> {
    survivalcraft_bevy::start_web_preview(
        blocks,
        database,
        sound_catalog,
        world_names,
        [width, height],
    )
}

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn describe_web_world(
    path: &str,
    modified: f64,
    bytes: f64,
    data: &str,
) -> Result<String, String> {
    survivalcraft_bevy::describe_web_world(path, modified, bytes, data)
}

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn web_world_properties(path: &str, data: String) -> Result<String, String> {
    survivalcraft_bevy::web_world_properties(path, data)
}

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn prepare_web_world_edit(draft: &str, edit: &str, before: String) -> Result<String, String> {
    survivalcraft_bevy::prepare_web_world_edit(draft, edit, before)
}

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn start_local(
    blocks: &str,
    database: &str,
    save: Option<String>,
    baseline: Option<String>,
    settings: Option<String>,
    elapsed: f64,
    profile: Option<String>,
) -> Result<bool, String> {
    survivalcraft_bevy::start_local(blocks, database, save, baseline, settings, elapsed, profile)
}

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn local_save(force: bool, closing: bool) -> Result<Option<String>, String> {
    survivalcraft_bevy::local_save(force, closing)
}

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn local_input(packet: &str) -> Result<(), String> {
    survivalcraft_bevy::local_input(packet)
}

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn cycle_local() -> Result<(), String> {
    survivalcraft_bevy::cycle_local()
}

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn local_tick_ms() -> f64 {
    survivalcraft_bevy::local_tick_ms()
}

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn build_terrain_mesh(request: js_sys::Array) -> js_sys::Array {
    survivalcraft_bevy::build_terrain_mesh(request)
}

#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn receive_web_pong(socket: u32, nonce: u32, milliseconds: f64) {
    survivalcraft_bevy::receive_web_pong(socket, nonce, milliseconds);
}

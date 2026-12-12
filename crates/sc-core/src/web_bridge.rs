//! Shared browser host callbacks and save notification state for `web-preview`.
use std::cell::Cell;
use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = window, js_name = playGameEffect)]
    pub fn play_effect(path: &str, volume: f32, speed: f32, world: bool) -> bool;
    #[wasm_bindgen(js_namespace = window, js_name = clearGameEffects)]
    pub fn clear_effects();
    #[wasm_bindgen(js_namespace = window, js_name = muteGameEffects)]
    pub fn mute_effects(muted: bool);
}

thread_local! {
    static SAVE_REQUESTED: Cell<bool> = const { Cell::new(false) };
}

pub fn request_save() {
    SAVE_REQUESTED.set(true);
}

pub fn save_requested() -> bool {
    SAVE_REQUESTED.get()
}

pub fn clear_save_requested() {
    SAVE_REQUESTED.set(false);
}

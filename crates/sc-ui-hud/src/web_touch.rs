use bevy::prelude::Vec2;
use wasm_bindgen::prelude::*;

pub fn position_scale() -> Vec2 {
    let scale = touch_scale();
    Vec2::new(
        scale.get(0).as_f64().unwrap_or(1.) as f32,
        scale.get(1).as_f64().unwrap_or(1.) as f32,
    )
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = window, js_name = gameTouchScale)]
    fn touch_scale() -> js_sys::Array;
}

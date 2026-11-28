//! Original TorchBlock's five model-derived collision boxes. Terrain rays use
//! these even though the torch is not a collidable walking surface.
use std::sync::OnceLock;
pub fn boxes(value: u32) -> Option<&'static [[f32; 6]]> {
    if value & 1023 != 31 {
        return None;
    }
    static BOXES: OnceLock<Vec<Vec<[f32; 6]>>> = OnceLock::new();
    let boxes = BOXES.get_or_init(|| {
        serde_json::from_str(include_str!("data/torch-collision24.json"))
            .expect("original torch collision boxes")
    });
    Some(boxes.get((value >> 14) as usize).map_or(&[], Vec::as_slice))
}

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

/// Original TorchBlock.GetPlacementValue rejects ceilings and clears item data/light.
pub fn placement(value: u32, face: usize) -> Option<u32> {
    (value & 1023 == 31).then_some({
        if face < 5 {
            31 | ((face as u32) << 14)
        } else {
            0
        }
    })
}
/// Original SubsystemTorchBlockBehavior checks the supporting block's collidability.
pub fn support_face(value: u32) -> Option<usize> {
    match value & 1023 {
        31 => {
            let face = (value >> 14) as usize;
            (face < 6).then_some(face)
        }
        132 => Some(4),
        _ => None,
    }
}

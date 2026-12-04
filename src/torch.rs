//! Original TorchBlock's five model-derived collision boxes. Terrain rays use
//! these even though the torch is not a collidable walking surface.
use std::sync::OnceLock;
type Faces = [Vec<[f32; 6]>; 5];

fn data() -> Result<&'static Faces, &'static serde_json::Error> {
    static BOXES: OnceLock<Result<Faces, serde_json::Error>> = OnceLock::new();
    BOXES
        .get_or_init(|| serde_json::from_str(include_str!("data/torch-collision24.json")))
        .as_ref()
}

pub fn validate_metadata() -> Result<(), String> {
    data()
        .map(|_| ())
        .map_err(|error| format!("Cannot load torch collision boxes: {error}"))
}

pub fn boxes(value: u32) -> Option<&'static [[f32; 6]]> {
    if value & 1023 != 31 {
        return None;
    }
    let boxes = data().ok()?;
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

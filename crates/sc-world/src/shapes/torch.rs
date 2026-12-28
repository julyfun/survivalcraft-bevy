//! Torch five model-derived collision boxes. Terrain rays use
//! these even though the torch is not a collidable walking surface.
use sc_core::builtin::Json;

type Faces = [Vec<[f32; 6]>; 5];
static BOXES: Json<Faces> = Json::new(
    "torch collision boxes",
    include_bytes!("../../../../data/torch-collision24.json"),
);

pub fn validate_metadata() -> Result<(), &'static str> {
    BOXES.validate()
}

pub fn boxes(value: u32) -> Option<&'static [[f32; 6]]> {
    if value & 1023 != 31 {
        return None;
    }
    let boxes = BOXES.get().ok()?;
    Some(boxes.get((value >> 14) as usize).map_or(&[], Vec::as_slice))
}

/// Torch placement rejects ceilings and clears item data/light.
pub fn placement(value: u32, face: usize) -> Option<u32> {
    (value & 1023 == 31).then_some({
        if face < 5 {
            31 | ((face as u32) << 14)
        } else {
            0
        }
    })
}
/// Torch support check verifies the supporting block's collidability.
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

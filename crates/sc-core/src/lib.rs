//! Engine-independent primitives shared across game systems and tools.

pub const WORLD_HEIGHT: i32 = 16_384;

pub fn is_valid_y(y: i32) -> bool {
    (0..WORLD_HEIGHT).contains(&y)
}

pub mod builtin;
pub mod noise;
pub mod save;
pub mod test_fixtures;
#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
pub mod web_bridge;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Vertex {
    pub p: [f32; 3],
    #[serde(default)]
    pub uv: [f32; 2],
    pub color: [u8; 4],
}

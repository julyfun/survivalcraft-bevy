//! Workspace crate `sc-core`.
#![allow(dead_code, reason = "Workspace crate exposes shared items to downstream crates")]

pub const WORLD_HEIGHT: i32 = 16_384;

pub fn is_valid_y(y: i32) -> bool {
    (0..WORLD_HEIGHT).contains(&y)
}

pub mod asset_files;
pub mod bird_model;
pub mod builtin;
pub mod fire_sound;
pub mod fish_model;
pub mod level;
pub mod meters;
pub mod noise;
pub mod piston;
pub mod player_profile;
pub mod player_spawn;
pub mod save;
pub mod test_fixtures;
pub mod torch;
#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
pub mod web_bridge;
pub mod world_drop;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Vertex {
    pub p: [f32; 3],
    #[serde(default)]
    pub uv: [f32; 2],
    pub color: [u8; 4],
}

//! Workspace crate `sc-server`.
#![allow(dead_code, reason = "Workspace crate exposes shared items to downstream crates")]

pub mod dedicated;
#[cfg(not(target_arch = "wasm32"))]
pub mod directory_service;
#[cfg(not(target_arch = "wasm32"))]
pub mod lan;
pub mod pyramid;
pub mod server;
pub mod server_connection;
pub use sc_world::server_management;
#[cfg(not(target_arch = "wasm32"))]
pub mod server_setup;
#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
pub mod web_socket;
pub mod wire;
pub mod world_delete;
pub mod world_library;

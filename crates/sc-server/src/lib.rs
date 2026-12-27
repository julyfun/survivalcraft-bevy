//! Workspace crate `sc-server`.
#![allow(dead_code, reason = "Workspace crate exposes shared items to downstream crates")]

pub mod dedicated;
#[cfg(not(target_arch = "wasm32"))]
pub mod directory_service;
#[cfg(not(target_arch = "wasm32"))]
pub mod lan;
pub mod server;
#[cfg(not(target_arch = "wasm32"))]
pub mod server_setup;
pub mod world_delete;
pub mod world_library;

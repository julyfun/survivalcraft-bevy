//! Shared client/server transport, wire framing, connection helpers, and terrain pyramid cache.
#![allow(dead_code, reason = "Workspace crate exposes shared items to downstream crates")]

#[cfg(not(target_arch = "wasm32"))]
pub mod client_tcp;
pub mod pyramid;
pub mod server_connection;
pub mod transport;
#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
pub mod web_socket;
pub mod wire;

//! Workspace crate `sc-ui-menu`.
#![allow(dead_code, reason = "Workspace crate exposes shared items to downstream crates")]

pub mod bestiary_ui;
pub mod client_options;
mod encyclopedia_ui;
pub mod help_ui;
mod option_rows;
pub mod recipaedia_ui;
pub mod server_directory;
#[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
pub mod web_multiplayer;
pub mod world_menu;

//! Workspace crate `sc-client`.
#![allow(dead_code, reason = "Workspace crate exposes shared items to downstream crates")]

#[cfg(not(target_arch = "wasm32"))]
pub mod asset_pack;
pub mod bridge;
pub mod camera_motion;
pub mod capture_output;
pub mod chat;
pub mod client;
pub mod keybindings;
pub mod network_timing;
pub mod options;
pub mod player;
pub mod sensitivity;
pub mod session;
pub mod source_numbers;
pub mod visits;
pub mod walk_bob;

pub use player::Player;
pub use session::{
    CaptureWindow, CourseInteraction, InitialView, IntroCameraMove, MenuNavigation, MenuSwitch,
    Page, Session, Sun, UiCamera,
};

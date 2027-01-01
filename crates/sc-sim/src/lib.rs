//! Workspace crate `sc-sim`.
#![allow(dead_code, reason = "Workspace crate exposes shared items to downstream crates")]

pub mod authority;
pub mod blast;
pub mod campfire_server;
pub mod clothing_server;
pub mod collapse;
pub mod control_server;
pub mod creature_reactions;
pub mod egg_server;
pub mod electric_server;
pub mod extensions;
pub mod fire_server;
pub mod health_server;
pub mod inventory_server;
mod kits;
pub mod lighting_server;
pub mod lightning_server;
pub mod meters_server;
pub mod on_fire_server;
pub mod physiology_server;
pub mod player_spawn;
mod protocol_core;
pub mod roaming_server;
pub mod sickness_server;
pub mod simulation;
pub mod sleep_server;
pub mod vital_stats_server;
pub mod vitals_server;
pub mod world_drop;
pub mod world_extensions;

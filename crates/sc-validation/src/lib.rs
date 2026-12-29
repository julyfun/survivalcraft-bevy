//! Workspace crate `sc-validation`.
#![allow(dead_code, reason = "Workspace crate exposes shared items to downstream crates")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "Validation and parity test crate"
)]

pub mod air_fog_ui;
pub mod animal_eating_capture;
pub mod animal_eating_course;
pub mod bird_capture;
pub mod bird_model_parity;
pub mod block_debris_parity;
pub mod body_parity;
pub mod bucket_parity;
pub mod calendar_ui;
pub mod campfire_parity;
pub mod chest_capture;
pub mod chest_parity;
pub mod client_options_capture;
pub mod clothing_parity;
pub mod combat_parity;
pub mod converter_capture;
pub mod corpse_pose_parity;
pub mod courses;
pub mod crafting_parity;
pub mod creature_behavior_parity;
pub mod creature_chase_parity;
pub mod creature_fear_parity;
pub mod creature_motion_parity;
pub mod creature_path_parity;
pub mod creature_visual_capture;
pub mod death_inventory_course;
pub mod delay_capture;
pub mod eggs_capture;
pub mod eggs_course;
pub mod electric_capture;
pub mod electric_course;
pub mod feedback_audio_capture;
pub mod feedback_motion_capture;
pub mod feeding_capture;
pub mod feeding_course;
pub mod fire_parity;
pub mod fish_capture;
pub mod fish_model_parity;
pub mod fluid_parity;
pub mod footsteps_parity;
pub mod furnace_parity;
pub mod health_parity;
pub mod health_presentation_parity;
pub mod herding_capture;
pub mod herding_course;
pub mod hud_courses;
pub mod hit_values_parity;
pub mod hotbar_capture;
pub mod hud_feedback_capture;
pub mod i18n_capture;
pub mod inventory_capture_ui;
pub mod inventory_parity;
pub mod inventory_presentation_parity;
pub mod item_processing_capture;
pub mod item_processing_course;
pub mod ladder_parity;
pub mod level_movement;
pub mod level_parity;
pub mod liquid_fog_course;
#[cfg(not(target_arch = "wasm32"))]
pub mod loot_parity;
pub mod loose_feedback_capture;
pub mod material_audio_parity;
pub mod metabolism_body;
pub mod metabolism_parity;
pub mod milking_capture;
pub mod milking_course;
pub mod miner_parity;
pub mod modes_capture;
pub mod movement_parity;
pub mod navigation_parity;
pub mod on_fire_parity;
pub mod parity;
pub mod pathfinding_parity;
pub mod performance_capture;
pub mod pickable_parity;
pub mod projectile_parity;
pub mod quadruped_parity;
pub mod random_feed_capture;
pub mod random_feed_course;
pub mod ranged_capture;
pub mod ranged_course;
pub mod repair_capture;
pub mod roaming_course;
pub mod shape_parity;
pub use sc_render::sky_parity;
pub mod sleep_capture;
pub mod sleep_course;
pub mod spread_parity;
pub mod stance_parity;
pub mod stateful_capture;
pub mod stats_inventory_capture;
pub mod stats_inventory_course;
pub mod surface_feedback_capture;
pub mod terrain_edge_capture;
pub mod terrain_feedback_parity;
pub mod thermal_parity;
pub mod vital_stats_capture;
pub mod voltage_capture;
pub mod weapon_editor_capture;
pub mod weather_ui;
pub mod world_drop_capture;
pub mod world_fog_ui;
pub mod world_menu_capture;

fn take_confirmed_save(client: &mut sc_client::client::Client, sequence: u64) -> bool {
    // tracked_result consumes the receipt, which can arrive before its snapshot.
    if client.snapshot_acknowledged < sequence {
        return false;
    }
    let Some(accepted) = client.tracked_result(sequence) else {
        return false;
    };
    assert!(accepted, "Save request {sequence} was rejected");
    true
}

pub(crate) fn mouse_delta_for_look(
    player: &sc_client::player::Player,
    yaw: f32,
    pitch: f32,
    options: &sc_client::options::Options,
) -> bevy::prelude::Vec2 {
    let yaw_delta = (yaw - player.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
        - std::f32::consts::PI;
    bevy::prelude::Vec2::new(-yaw_delta, player.pitch - pitch)
        / sc_client::sensitivity::mouse_look_scale(options.look_sensitivity)
}

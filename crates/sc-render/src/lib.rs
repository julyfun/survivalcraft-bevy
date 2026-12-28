//! Workspace crate `sc-render`.
#![allow(dead_code, reason = "Workspace crate exposes shared items to downstream crates")]

pub mod air_fog;
pub mod air_fog_view;
#[cfg(all(target_os = "android", feature = "android-profile"))]
pub mod android_profile;
pub mod animated_texture;
pub mod blast_view;
pub mod block_debris_view;
pub mod burnt_debris;
pub mod burnt_view;
pub use sc_client::camera_motion;
pub mod camera_effects;
pub mod campfire_particles;
pub mod campfire_view;
pub mod clothing_view;
pub mod creature_visual;
pub mod draw_models;
pub mod dropped;
pub mod explosion_particles;
pub mod fire_atlas;
pub mod fire_geometry;
pub mod first_person;
pub mod food_view;
pub mod gun_smoke;
pub mod fireworks_view;
pub mod gun_smoke_view;
pub mod health_view;
pub mod hit_particles;
pub mod hit_value_view;
pub mod intro;
pub mod item_icons;
pub mod item_lighting;
pub mod item_models;
pub mod kill_particles;
pub mod kill_view;
pub mod lamp_view;
pub mod leaves;
pub mod lightning_draw;
pub mod lightning_view;
pub mod liquid_fog;
pub mod material_audio_view;
pub mod metabolism_view;
pub mod moving_view;
pub mod on_fire_particles;
pub mod on_fire_view;
mod particle_atlas;
pub mod perspective;
pub mod player_names;
pub mod precipitation;
pub mod reflection;
pub mod render;
pub mod screen_overlays;
pub mod shapeshift;
pub mod sign_view;
pub mod sky;
pub mod sky_material;
pub mod sky_parity;
pub mod stars;
pub mod thermometer_view;
pub mod vertex_light;
pub mod volumetric;
pub use sc_client::walk_bob;
pub mod water_view;
pub mod weapon_presentation;
pub mod weapon_view;
pub mod weather_splash;
pub mod weather_splash_view;
pub mod weather_view;
pub mod wildlife;
pub mod wire_geometry;
pub mod world_fire_effects;
pub mod world_fog;
pub mod world_fog_view;
pub mod world_ready;
pub mod world_texture;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Vertex {
    pub p: [f32; 3],
    #[serde(default)]
    pub uv: [f32; 2],
    pub color: [u8; 4],
}

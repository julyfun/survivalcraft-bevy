//! Shared authoritative pose/lifecycle; rig controllers own their animation state.
use bevy::math::{Mat4, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "model", content = "pose", rename_all = "snake_case")]
pub enum Rig {
    Fish(sc_core::fish_model::Pose),
    Bird(sc_core::bird_model::Pose),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub phase: f32,
    pub gait: u8,
    pub bob: f32,
    /// Leg1, Leg2, then Leg3/Leg4 or Hand1/Hand2 on a human model.
    pub legs: [f32; 4],
    /// Yaw, pitch after original look clamp, feeding and butting.
    pub head: [f32; 2],
    pub neck: [f32; 2],
    pub death: f32,
    #[serde(default)]
    pub death_side: f32,
    pub injury: f32,
    pub opacity: f32,
    #[serde(default)]
    pub transforming: bool,
    #[serde(default)]
    pub pitch: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rig: Option<Rig>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    #[serde(skip)]
    pub view: View,
    #[serde(skip)]
    pub fish: Option<sc_core::fish_model::State>,
    #[serde(skip)]
    pub bird: Option<sc_core::bird_model::State>,
    // Existing quadruped/flightless controllers retain their transient fields.
    #[serde(skip)]
    pub footsteps: f32,
    #[serde(skip)]
    pub feed: f32,
    #[serde(skip)]
    pub butt: f32,
    #[serde(skip)]
    pub butt_phase: f32,
    #[serde(skip)]
    pub hit: bool,
    #[serde(skip)]
    pub legs: [f32; 4],
    #[serde(skip)]
    pub head_angle: f32,
    #[serde(skip)]
    pub head_shake: f32,
    pub random: sc_core::noise::Random,
    pub spawn_time: f64,
    #[serde(skip, default = "spawn_duration")]
    pub spawn_duration: f32,
}
fn spawn_duration() -> f32 {
    2.
}

impl View {
    pub fn delta(&self, name: &str, height: f32) -> Mat4 {
        if let Some(rig) = &self.rig {
            return match rig {
                Rig::Fish(pose) => pose.delta(name),
                Rig::Bird(pose) => pose.delta(name),
            };
        }
        match name {
            "Body" if self.death > 0. => crate::corpse_pose::body_delta(
                height,
                self.death,
                if self.death_side > 0. { 1. } else { -1. },
            ),
            "Body" => Mat4::from_translation(Vec3::Y * self.bob),
            "Head" => Mat4::from_rotation_z(-self.head[0]) * Mat4::from_rotation_x(self.head[1]),
            "Neck" => Mat4::from_rotation_z(-self.neck[0]) * Mat4::from_rotation_x(self.neck[1]),
            "Leg1" => Mat4::from_rotation_x(self.legs[0]),
            "Leg2" => Mat4::from_rotation_x(self.legs[1]),
            "Leg3" | "Hand1" => Mat4::from_rotation_x(self.legs[2]),
            "Leg4" | "Hand2" => Mat4::from_rotation_x(self.legs[3]),
            _ => Mat4::IDENTITY,
        }
    }
}

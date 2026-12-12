//! Blast effect snapshot events shared between simulation, protocol, and client views.
use bevy::math::{IVec3, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Effect {
    GunSmoke {
        position: [f32; 3],
        direction: [f32; 3],
        seed: u32,
        serial: u64,
    },
    Explosion {
        center: [i32; 3],
        particles: Vec<([i32; 3], f32)>,
        sound: u8,
        pitch: Option<f32>,
        sound_position: [i32; 3],
    },
    Sound {
        directory: String,
        pitch: f32,
        position: [f32; 3],
        minimum: f32,
    },
    CreatureSound {
        directory: String,
        pitch: f32,
        position: [f32; 3],
        minimum: f32,
    },
    DeathParticles {
        position: [f32; 3],
        size: f32,
        seed: u32,
        serial: u64,
    },
    Debris(crate::block_debris::Emission),
    Splash {
        magma: bool,
        position: [f32; 3],
    },
    BurntDebris {
        cell: [i32; 3],
        batch: u64,
    },
}

impl Effect {
    pub fn position(&self) -> Vec3 {
        match self {
            Self::Explosion { center, .. } => IVec3::from_array(*center).as_vec3(),
            Self::GunSmoke { position, .. } | Self::DeathParticles { position, .. } => {
                Vec3::from_array(*position)
            }
            Self::Debris(e) => Vec3::from_array(e.position),
            Self::BurntDebris { cell, .. } => IVec3::from_array(*cell).as_vec3(),
            Self::Sound { position, .. }
            | Self::CreatureSound { position, .. }
            | Self::Splash { position, .. } => Vec3::from_array(*position),
        }
    }
}

pub fn campfire_sound(p: IVec3, increase: bool) -> Effect {
    Effect::Sound {
        directory: if increase {
            "Audio/BlockPlaced"
        } else {
            "Audio/Sizzles"
        }
        .into(),
        pitch: 0.,
        position: p.as_vec3().to_array(),
        minimum: 3.,
    }
}

//! Blast effect snapshot events shared between simulation, protocol, and client views.
use crate::protocol::codec::{decode_base64, encode_base64, read_zigzag, write_zigzag};
use bevy::math::{IVec3, Vec3};
use serde::{Deserialize, Serialize};

pub const MAX_EXPLOSION_PARTICLES: usize = 384;
const MAX_WIRE_EXPLOSION_PARTICLES: usize = 2048;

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
        #[serde(default, with = "compact_particles")]
        particles: Vec<([i32; 3], f32)>,
        sound: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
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
    Fireworks {
        position: [f32; 3],
        data: u32,
        seed: u32,
        serial: u64,
    },
}

fn offset_i8(anchor: [i32; 3], p: [i32; 3]) -> Option<[i8; 3]> {
    Some([
        i8::try_from(p[0].checked_sub(anchor[0])?).ok()?,
        i8::try_from(p[1].checked_sub(anchor[1])?).ok()?,
        i8::try_from(p[2].checked_sub(anchor[2])?).ok()?,
    ])
}

/// Filter invalid/out-of-range offsets and stride-sample explosion particles down to `limit`.
pub fn sample_explosion_particles(
    anchor: [i32; 3],
    particles: &mut Vec<([i32; 3], f32)>,
    limit: usize,
) {
    if limit == 0 {
        particles.clear();
        return;
    }
    particles.retain(|&(p, s)| s.is_finite() && s > 0. && offset_i8(anchor, p).is_some());
    if particles.len() <= limit {
        return;
    }
    let len = particles.len();
    *particles = (0..limit).map(|i| particles[(i * len) / limit]).collect();
}

mod compact_particles {
    use super::*;
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(
        particles: &[([i32; 3], f32)],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let Some(&(anchor, _)) = particles
            .iter()
            .find(|&&(_, s)| s.is_finite() && s > 0.)
        else {
            return serializer.serialize_str("");
        };
        let mut raw = Vec::with_capacity(12 + particles.len().min(MAX_WIRE_EXPLOSION_PARTICLES) * 4);
        for c in anchor {
            write_zigzag(&mut raw, i64::from(c));
        }
        let mut count = 0usize;
        for &(p, strength) in particles {
            if count >= MAX_WIRE_EXPLOSION_PARTICLES {
                break;
            }
            if !strength.is_finite() || strength <= 0. {
                continue;
            }
            let Some([dx, dy, dz]) = offset_i8(anchor, p) else {
                continue;
            };
            let q = (strength.clamp(0., 1.) * 255.).round().clamp(1., 255.) as u8;
            raw.extend_from_slice(&[dx as u8, dy as u8, dz as u8, q]);
            count += 1;
        }
        serializer.serialize_str(&encode_base64(&raw))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<([i32; 3], f32)>, D::Error> {
        let encoded = String::deserialize(deserializer)?;
        if encoded.is_empty() {
            return Ok(Vec::new());
        }
        let raw = decode_base64(&encoded).map_err(serde::de::Error::custom)?;
        let mut bytes = raw.as_slice();
        let mut anchor = [0i32; 3];
        for slot in &mut anchor {
            let v = read_zigzag(&mut bytes).map_err(serde::de::Error::custom)?;
            *slot = i32::try_from(v).map_err(|_| serde::de::Error::custom("Anchor overflow"))?;
        }
        if !bytes.len().is_multiple_of(4) || bytes.len() / 4 > MAX_WIRE_EXPLOSION_PARTICLES {
            return Err(serde::de::Error::custom("Invalid explosion particle payload"));
        }
        let mut out = Vec::with_capacity(bytes.len() / 4);
        for chunk in bytes.chunks_exact(4) {
            if chunk[3] == 0 {
                return Err(serde::de::Error::custom("Zero explosion particle strength"));
            }
            let p = [
                anchor[0]
                    .checked_add(i32::from(chunk[0] as i8))
                    .ok_or_else(|| serde::de::Error::custom("Particle x overflow"))?,
                anchor[1]
                    .checked_add(i32::from(chunk[1] as i8))
                    .ok_or_else(|| serde::de::Error::custom("Particle y overflow"))?,
                anchor[2]
                    .checked_add(i32::from(chunk[2] as i8))
                    .ok_or_else(|| serde::de::Error::custom("Particle z overflow"))?,
            ];
            out.push((p, f32::from(chunk[3]) / 255.));
        }
        Ok(out)
    }
}

impl Effect {
    pub fn position(&self) -> Vec3 {
        match self {
            Self::Explosion { center, .. } => IVec3::from_array(*center).as_vec3(),
            Self::GunSmoke { position, .. }
            | Self::DeathParticles { position, .. }
            | Self::Fireworks { position, .. } => Vec3::from_array(*position),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explosion_particles_roundtrip_and_skip_out_of_range_without_clamping() {
        let center = [100, 64, -50];
        let mut particles = vec![
            ([100, 64, -50], 1.0),
            ([110, 70, -40], 0.5),
            ([300, 64, -50], 0.9), // dx = 200 > 127: must be skipped, never clamped
        ];
        sample_explosion_particles(center, &mut particles, 10);
        assert_eq!(particles.len(), 2);

        let effect = Effect::Explosion {
            center,
            particles,
            sound: 3,
            pitch: Some(0.1),
            sound_position: center,
        };
        let json = serde_json::to_string(&effect).unwrap();
        let decoded: Effect = serde_json::from_str(&json).unwrap();
        let Effect::Explosion {
            particles: out, ..
        } = decoded
        else {
            panic!("expected Explosion");
        };
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].0, [100, 64, -50]);
        assert!((out[0].1 - 1.0).abs() < 1e-3);
        assert_eq!(out[1].0, [110, 70, -40]);
        assert!((out[1].1 - 0.5).abs() < 0.01);
    }
}

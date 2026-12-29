//! A single physical swing shared by the authority and both camera views.
use bevy::math::{Quat, Vec3};
use serde::{Deserialize, Serialize};

pub fn machete(value: u32) -> bool {
    matches!(value & 1023, 124 | 125 | 221)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    pub duration: f32,
    pub contact: [f32; 2],
    pub reach: f32,
    pub radius: f32,
    yaw: [i16; 3],
    pitch: [i16; 3],
    turn: [i16; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub clip: Clip,
    pub elapsed: f32,
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Pose {
    pub weight: f32,
    pub turn: f32,
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Moves {
    pub machete: [Clip; 4],
    pub fist: Clip,
}

impl Moves {
    pub fn bundled() -> Self {
        Self::parse(include_bytes!("../../../assets/actions/melee.json"))
            .unwrap_or_else(|error| panic!("Invalid bundled melee actions: {error}"))
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let moves: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if !moves.fist.valid(0.4) || !moves.machete.iter().all(|clip| clip.valid(1.2)) {
            return Err("Invalid melee timing, reach or joint angle".into());
        }
        Ok(moves)
    }
}

impl Clip {
    fn valid(self, max_reach: f32) -> bool {
        let [start, end] = self.contact;
        (crate::combat::MIN_ATTACK_INTERVAL..=1.5).contains(&self.duration)
            && start >= 0.06
            && (start + 0.10..=self.duration - 0.07).contains(&end)
            && (0.1..=max_reach).contains(&self.reach)
            && (0.06..=0.2).contains(&self.radius)
            && self.yaw.iter().all(|x| (-110..=110).contains(x))
            && self.pitch.iter().all(|x| (-60..=60).contains(x))
            && self.turn.iter().all(|x| (-65..=65).contains(x))
    }

    pub fn pose(self, t: f32) -> Pose {
        let [start, end] = self.contact;
        let progress = ((t - start) / (end - start)).clamp(0., 1.);
        let weight = (t / start)
            .min((self.duration - t) / (self.duration - end))
            .clamp(0., 1.);
        let sample = |keys: [i16; 3]| {
            let [a, b, c] = keys.map(|x| (x as f32).to_radians());
            let u = 2. * progress;
            if u <= 1. {
                a + (b - a) * u
            } else {
                b + (c - b) * (u - 1.)
            }
        };
        Pose {
            weight: weight * weight * (3. - 2. * weight),
            turn: -sample(self.turn),
            yaw: -sample(self.yaw),
            pitch: sample(self.pitch),
        }
    }
}

pub const PELVIS: Vec3 = Vec3::new(0., 0.714, -0.008);
pub const SHOULDER: Vec3 = Vec3::new(0.181, 1.242, -0.003);
pub const WRIST: f32 = 0.56;

pub fn hip(fold: f32) -> Vec3 {
    PELVIS.lerp(Vec3::new(0., 0.36, 0.206), fold)
}

pub fn shoulder(turn: f32, fold: f32) -> Vec3 {
    let torso = (SHOULDER - PELVIS) * Vec3::new(1., 1. - 0.14 * fold, 1.);
    hip(fold)
        + Quat::from_rotation_y(turn) * Quat::from_rotation_x(-60f32.to_radians() * fold) * torso
}

pub fn arm_scale(fold: f32) -> f32 {
    1. - 0.11 * fold
}

impl View {
    pub fn pose(self, facing: f32) -> Pose {
        let mut pose = self.clip.pose(self.elapsed);
        let delta = self.yaw - facing;
        let correction = delta.sin().atan2(delta.cos());
        pose.yaw += correction;
        pose.turn += correction;
        pose.pitch += self.pitch;
        pose
    }

    pub fn blade(self, feet: Vec3, fold: f32, facing: f32) -> (Vec3, Vec3) {
        let pose = self.pose(0.);
        let pivot = feet + Quat::from_rotation_y(facing) * shoulder(pose.turn - facing, fold);
        let forward =
            Quat::from_rotation_y(pose.yaw) * Quat::from_rotation_x(pose.pitch) * Vec3::NEG_Z;
        let hand = pivot + forward * WRIST * arm_scale(fold);
        (hand, hand + forward * self.clip.reach)
    }
}

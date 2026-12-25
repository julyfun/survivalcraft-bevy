//! Engine-independent data types and traits shared by runtime mod hosts and
//! compile-time plugins. Boundary structs stay additive: unknown fields are
//! ignored and new fields default.
use serde::{Deserialize, Serialize};
use std::ops::Deref;

/// Current host extension API level. Increment when adding host capabilities.
pub const API_LEVEL: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BodyId {
    Player(u64),
    Creature(u64),
}

impl Default for BodyId {
    fn default() -> Self {
        Self::Creature(0)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PerceivedBody {
    pub id: BodyId,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub health: f32,
    pub category: u32,
    pub player: bool,
    pub held_item: u32,
    pub holding_food: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrainInput {
    pub id: u64,
    pub seed: u32,
    pub active: bool,
    pub dt: f32,
    pub game_time: f64,
    pub sky_light: f32,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub forward: [f32; 3],
    pub size: [f32; 3],
    pub health: f32,
    pub health_change: f32,
    pub standing: bool,
    pub climbing: bool,
    pub immersion: f32,
    pub chase_mask: u32,
    pub flee_mask: u32,
    pub path_stuck: bool,
    pub path_idle: bool,
    pub hit_moment: bool,
    pub last_attacker: Option<BodyId>,
    pub nearby: Vec<PerceivedBody>,
}

/// Read-only terrain queries available to a brain during its tick.
pub trait BrainWorld {
    fn block(&self, x: i32, y: i32, z: i32) -> u32;
    fn top_height(&self, x: i32, z: i32) -> i32;
    fn is_log(&self, x: i32, y: i32, z: i32) -> bool;
    fn is_leaf(&self, x: i32, y: i32, z: i32) -> bool;
    fn is_collidable(&self, x: i32, y: i32, z: i32) -> bool;
}

pub struct BrainContext<'a> {
    pub input: &'a BrainInput,
    pub world: &'a dyn BrainWorld,
}

impl Deref for BrainContext<'_> {
    type Target = BrainInput;

    fn deref(&self) -> &Self::Target {
        self.input
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MoveOrder {
    pub point: [f32; 3],
    pub speed: f32,
    pub range: f32,
    pub max_positions: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum MoveIntent {
    #[default]
    Keep,
    Stop,
    MoveTo(MoveOrder),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pilot {
    pub movement: MoveIntent,
    pub look_at: Option<[f32; 3]>,
    pub attack: Option<BodyId>,
    pub jump: f32,
}

impl Pilot {
    /// Sets a move goal. Edge-triggered by the engine while moving; re-calling
    /// when `path_idle` is true starts a new search.
    pub fn move_to(&mut self, point: [f32; 3], speed: f32, range: f32, max_positions: u32) {
        self.movement = MoveIntent::MoveTo(MoveOrder {
            point,
            speed,
            range,
            max_positions,
        });
    }

    pub fn stop(&mut self) {
        self.movement = MoveIntent::Stop;
    }

    pub fn look_at(&mut self, point: [f32; 3]) {
        self.look_at = Some(point);
    }

    pub fn attack(&mut self, target: BodyId) {
        self.attack = Some(target);
    }

    pub fn jump(&mut self, strength: f32) {
        self.jump = self.jump.max(strength);
    }
}

/// Authoritative creature brain component.
pub trait BrainComponent: Send + Sync + 'static {
    /// Called once per creature per frame. Returns next frame's selection importance.
    fn update(&mut self, ctx: &BrainContext<'_>, pilot: &mut Pilot) -> f32;
}

/// Deterministic 32-bit FNV-1a hash used to derive per-mod creature seeds.
pub fn mod_seed_hash(mod_id: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in mod_id.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boundary_types_are_additive_and_seed_hash_is_deterministic() {
        assert_eq!(mod_seed_hash("fox"), mod_seed_hash("fox"));
        assert_ne!(mod_seed_hash("fox"), mod_seed_hash("wolf"));

        let input: BrainInput =
            serde_json::from_str(r#"{"id":7,"active":true,"future_field":123}"#).unwrap();
        assert_eq!(input.id, 7);
        assert!(input.active);
        assert_eq!(input.nearby, Vec::new());

        let pilot: Pilot = serde_json::from_str(
            r#"{"movement":{"MoveTo":{"point":[1,2,3],"speed":0.8,"unknown":true}},"extra":"ok"}"#,
        )
        .unwrap();
        assert_eq!(
            pilot.movement,
            MoveIntent::MoveTo(MoveOrder {
                point: [1., 2., 3.],
                speed: 0.8,
                range: 0.,
                max_positions: 0,
            })
        );
    }
}

use crate::{sickness, sleep, weapon_aim, world_rules::Mode};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lifetime {
    pub first_spawn: Option<f64>,
    pub last_spawn: Option<f64>,
    pub respawns: u64,
    pub highest_level: f32,
    pub easiest_mode: Option<Mode>,
    pub player_kills: u64,
    pub land_kills: u64,
    pub water_kills: u64,
    pub air_kills: u64,
    pub hits_received: u64,
    pub blocks_dug: u64,
    pub blocks_placed: u64,
    pub blocks_interacted: u64,
    pub items_crafted: u64,
    pub distance: f64,
    pub walked: f64,
    #[serde(skip_serializing_if = "zero")]
    pub ridden: f64,
    pub fallen: f64,
    pub climbed: f64,
    pub flown: f64,
    pub swum: f64,
    pub altitude: Option<[f32; 2]>,
    pub deepest_dive: f32,
    pub jumps: u64,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "Serde skip_serializing_if requires a reference to the field"
)]
fn zero(value: &f64) -> bool {
    *value == 0.
}

impl Lifetime {
    pub fn spawn(&mut self, elapsed: f64, respawn: bool) {
        if !respawn {
            self.first_spawn = Some(elapsed);
        }
        self.last_spawn = Some(elapsed);
        self.respawns += u64::from(respawn);
    }

    pub fn valid(&self) -> bool {
        [self.first_spawn, self.last_spawn]
            .into_iter()
            .flatten()
            .chain([
                self.distance,
                self.walked,
                self.ridden,
                self.fallen,
                self.climbed,
                self.flown,
                self.swum,
                f64::from(self.highest_level),
                f64::from(self.deepest_dive),
            ])
            .all(|value| value.is_finite() && value >= 0.)
            && self
                .altitude
                .is_none_or(|[low, high]| low.is_finite() && high.is_finite() && low <= high)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Death {
    pub day: f64,
    pub cause: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub lifetime: Lifetime,
    pub melee_attacks: u64,
    pub melee_hits: u64,
    pub ranged: weapon_aim::Statistics,
    pub sleep: sleep::Statistics,
    pub food: sickness::Statistics,
    pub health_lost: f64,
    pub lightning_strikes: u64,
    pub position: Option<[f32; 3]>,
    pub world: World,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct World {
    pub terrain: u8,
    pub environment: u8,
    pub sea_level: i32,
    pub temperature: f32,
    pub humidity: f32,
    pub biome: f32,
    pub changing_seasons: bool,
    pub year_days: f32,
}

pub const DEATHS_PER_PAGE: usize = 64;

//! Engine-independent data types and traits shared by runtime mod hosts and
//! compile-time plugins.
//!
//! Three compatibility axes are kept separate:
//! - `API_LEVEL` / `API_FLOOR`: host capability range negotiated during `sc_init`.
//! - `ENCODING_BIN_V1`: frozen positional binary layout (`bincode` fixint LE)
//!   used on high-frequency tick paths after `sc_init` negotiation.
//! - Mod SemVer: mod-to-mod dependency compatibility.
//!
//! JSON (`ENCODING_JSON`, used solely for `sc_init`) remains additive:
//! unknown fields are ignored and new fields default.
use serde::{Deserialize, Serialize};
use std::ops::Deref;

/// Minimum host extension API level supported by this runtime.
pub const API_FLOOR: u32 = 1;
/// Current host extension API level. Increment when adding host capabilities.
pub const API_LEVEL: u32 = 2;

/// Frozen positional binary encoding (`bincode` fixint LE) for tick paths.
pub const ENCODING_BIN_V1: &str = "bin-v1";
/// JSON wire encoding (used solely for `sc_init` handshake).
pub const ENCODING_JSON: &str = "json";

/// Maximum serialized ABI payload size accepted by host or guest.
pub const MAX_MESSAGE_BYTES: usize = 1024 * 1024;
/// Maximum UTF-8 byte length accepted by a single `host_op::LOG` call.
pub const MAX_LOG_BYTES: usize = 512;

/// Read-only terrain queries and rate-limited logging exported as `"sc"."sc_host_call"`.
pub mod host_op {
    pub const BLOCK: i32 = 1;
    pub const TOP_HEIGHT: i32 = 2;
    pub const IS_LOG: i32 = 3;
    pub const IS_LEAF: i32 = 4;
    pub const IS_COLLIDABLE: i32 = 5;
    /// `a = level (0=debug, 1=info, 2=warn, 3=error)`, `b = guest ptr`, `c = byte len`.
    pub const LOG: i32 = 6;
}

/// Frozen `bin-v1` codec (`bincode` fixint little-endian with `MAX_MESSAGE_BYTES` limit).
///
/// Unlike JSON, `bin-v1` encodes fields positionally and does not support adding or
/// reordering fields in place; incompatible layout changes must introduce `bin-v2`.
pub mod bin_v1 {
    use super::MAX_MESSAGE_BYTES;
    use bincode::Options;
    use serde::{Serialize, de::DeserializeOwned};

    fn options() -> impl Options {
        bincode::DefaultOptions::new()
            .with_fixint_encoding()
            .with_little_endian()
            .with_limit(MAX_MESSAGE_BYTES as u64)
            .reject_trailing_bytes()
    }

    pub fn encode<T: Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        encode_into(value, &mut bytes)?;
        Ok(bytes)
    }

    pub fn encode_into<T: Serialize + ?Sized>(value: &T, buf: &mut Vec<u8>) -> Result<(), String> {
        buf.clear();
        options()
            .serialize_into(&mut *buf, value)
            .map_err(|e| e.to_string())?;
        check_len(buf)
    }

    fn check_len(bytes: &[u8]) -> Result<(), String> {
        if bytes.len() > MAX_MESSAGE_BYTES {
            return Err(format!(
                "bin-v1 payload exceeds {MAX_MESSAGE_BYTES} bytes ({})",
                bytes.len()
            ));
        }
        Ok(())
    }

    pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
        check_len(bytes)?;
        // Slice decoding enforces trailing-byte rejection and avoids `Read` overhead;
        // explicit length check above + serde's cautious preallocation bound memory.
        options().deserialize(bytes).map_err(|e| e.to_string())
    }
}

/// Packs a `(ptr, len)` guest linear-memory slice into one `i64` ABI return value.
pub const fn pack_slice(ptr: u32, len: u32) -> i64 {
    ((ptr as u64) << 32 | (len as u64)) as i64
}

/// Unpacks an `i64` ABI return value into `(ptr, len)`.
pub const fn unpack_slice(packed: i64) -> (u32, u32) {
    let raw = packed as u64;
    ((raw >> 32) as u32, (raw & 0xffff_ffff) as u32)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct InitRequest {
    pub host_api_level: u32,
    pub mod_id: String,
    pub encodings: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct InitResponse {
    pub min_api: u32,
    pub encoding: String,
    pub brains: Vec<String>,
}

/// Batch brain tick request received by guests.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrainTickRequest {
    pub inputs: Vec<BrainInput>,
    /// Creature IDs permanently removed from the simulation (never decimated live creatures).
    pub removed: Vec<u64>,
}

/// Borrowing host-side view matching [`BrainTickRequest`]'s exact wire layout.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct BrainTickRequestRef<'a> {
    pub inputs: &'a [BrainInput],
    pub removed: &'a [u64],
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrainTickOutput {
    pub id: u64,
    pub importance: f32,
    pub pilot: Pilot,
}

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
    fn encode_into_reuses_and_clears_bounded_buffer() {
        let mut buf = vec![42; 256];
        let ptr = buf.as_ptr();
        for ids in [&[7u64, 9][..], &[]] {
            bin_v1::encode_into(ids, &mut buf).unwrap();
            assert_eq!(buf, bin_v1::encode(ids).unwrap());
            assert_eq!(ptr, buf.as_ptr());
        }
        assert!(bin_v1::encode_into(&vec![0u8; MAX_MESSAGE_BYTES], &mut buf).is_err());
    }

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

    #[test]
    fn bin_v1_round_trip_matches_ref_and_locks_layout() {
        let input = BrainInput {
            id: 42,
            seed: 9,
            active: true,
            dt: 0.05,
            game_time: 12.5,
            sky_light: 1.0,
            position: [1.0, 65.0, 2.0],
            velocity: [0.0, 0.0, -1.0],
            forward: [0.0, 0.0, -1.0],
            size: [0.5, 0.65, 0.5],
            health: 1.0,
            health_change: 0.0,
            standing: true,
            climbing: false,
            immersion: 0.0,
            chase_mask: 48,
            flee_mask: 1,
            path_stuck: false,
            path_idle: true,
            hit_moment: false,
            last_attacker: Some(BodyId::Player(7)),
            nearby: vec![PerceivedBody {
                id: BodyId::Player(7),
                position: [2.0, 65.0, 2.0],
                velocity: [0.0; 3],
                health: 1.0,
                category: 0,
                player: true,
                held_item: 88,
                holding_food: true,
            }],
        };
        let owned = BrainTickRequest {
            inputs: vec![input],
            removed: vec![99, 100],
        };
        let borrowed = BrainTickRequestRef {
            inputs: &owned.inputs,
            removed: &owned.removed,
        };

        let bin_owned = bin_v1::encode(&owned).unwrap();
        let bin_borrowed = bin_v1::encode(&borrowed).unwrap();
        assert_eq!(bin_owned, bin_borrowed);
        let expected_req: [u8; 205] = [
            1, 0, 0, 0, 0, 0, 0, 0, // inputs.len = 1
            42, 0, 0, 0, 0, 0, 0, 0, // id = 42
            9, 0, 0, 0, // seed = 9
            1, // active = true
            205, 204, 76, 61, // dt = 0.05
            0, 0, 0, 0, 0, 0, 41, 64, // game_time = 12.5
            0, 0, 128, 63, // sky_light = 1.0
            0, 0, 128, 63, 0, 0, 130, 66, 0, 0, 0, 64, // position = [1, 65, 2]
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 128, 191, // velocity = [0, 0, -1]
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 128, 191, // forward = [0, 0, -1]
            0, 0, 0, 63, 102, 102, 38, 63, 0, 0, 0, 63, // size = [0.5, 0.65, 0.5]
            0, 0, 128, 63, // health = 1.0
            0, 0, 0, 0, // health_change = 0.0
            1, 0, // standing = true, climbing = false
            0, 0, 0, 0, // immersion = 0.0
            48, 0, 0, 0, // chase_mask = 48
            1, 0, 0, 0, // flee_mask = 1
            0, 1, 0, // path_stuck = false, path_idle = true, hit_moment = false
            1, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, // last_attacker = Some(Player(7))
            1, 0, 0, 0, 0, 0, 0, 0, // nearby.len = 1
            0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, // nearby[0].id = Player(7)
            0, 0, 0, 64, 0, 0, 130, 66, 0, 0, 0, 64, // position = [2, 65, 2]
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // velocity = [0, 0, 0]
            0, 0, 128, 63, // health = 1.0
            0, 0, 0, 0, // category = 0
            1, // player = true
            88, 0, 0, 0, // held_item = 88
            1, // holding_food = true
            2, 0, 0, 0, 0, 0, 0, 0, // removed.len = 2
            99, 0, 0, 0, 0, 0, 0, 0, // removed[0] = 99
            100, 0, 0, 0, 0, 0, 0, 0, // removed[1] = 100
        ];
        assert_eq!(bin_owned.as_slice(), expected_req.as_slice());
        let decoded: BrainTickRequest = bin_v1::decode(&bin_owned).unwrap();
        assert_eq!(decoded, owned);

        // JSON wire equivalence between owned and borrowed request structs.
        let json_owned = serde_json::to_vec(&owned).unwrap();
        let json_borrowed = serde_json::to_vec(&borrowed).unwrap();
        assert_eq!(json_owned, json_borrowed);
        let json_decoded: BrainTickRequest = serde_json::from_slice(&json_borrowed).unwrap();
        assert_eq!(json_decoded, owned);

        let outputs = vec![BrainTickOutput {
            id: 42,
            importance: 90.0,
            pilot: Pilot {
                movement: MoveIntent::MoveTo(MoveOrder {
                    point: [2.0, 65.0, 2.0],
                    speed: 1.25,
                    range: 0.5,
                    max_positions: 200,
                }),
                look_at: Some([2.0, 66.4, 2.0]),
                attack: Some(BodyId::Creature(5)),
                jump: 1.0,
            },
        }];
        let out_bytes = bin_v1::encode(&outputs).unwrap();
        let expected_resp: [u8; 78] = [
            1, 0, 0, 0, 0, 0, 0, 0, // len = 1
            42, 0, 0, 0, 0, 0, 0, 0, // id = 42
            0, 0, 180, 66, // importance = 90.0
            2, 0, 0, 0, // MoveIntent::MoveTo = 2
            0, 0, 0, 64, 0, 0, 130, 66, 0, 0, 0, 64, // point = [2, 65, 2]
            0, 0, 160, 63, // speed = 1.25
            0, 0, 0, 63, // range = 0.5
            200, 0, 0, 0, // max_positions = 200
            1, 0, 0, 0, 64, 205, 204, 132, 66, 0, 0, 0, 64, // look_at = Some([2, 66.4, 2])
            1, 1, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, // attack = Some(Creature(5))
            0, 0, 128, 63, // jump = 1.0
        ];
        assert_eq!(out_bytes.as_slice(), expected_resp.as_slice());
        let out_decoded: Vec<BrainTickOutput> = bin_v1::decode(&out_bytes).unwrap();
        assert_eq!(out_decoded, outputs);
    }

    #[test]
    fn bin_v1_rejects_oversized_length_prefix_and_trailing_bytes() {
        let mut forged = Vec::with_capacity(8);
        forged.extend_from_slice(&(u64::MAX / 2).to_le_bytes());
        assert!(bin_v1::decode::<BrainTickRequest>(&forged).is_err());

        let mut trailing = bin_v1::encode(&BrainTickRequest::default()).unwrap();
        trailing.push(0);
        assert!(bin_v1::decode::<BrainTickRequest>(&trailing).is_err());
    }
}

//! Versioned intent/snapshot protocol. No client message can set position, inventory or a block.
pub(crate) mod codec;
pub mod creature;
pub mod entity;
pub mod lighting;

use crate::craft::Inventory;
use serde::{Deserialize, Serialize};

pub const VERSION: u32 = 99;
pub const HZ: f64 = 30.;
pub const DT: f32 = 1. / HZ as f32;
pub const INPUT_HOLD_TICKS: u64 = 2 * HZ as u64;
pub const VIEW_RADIUS: i32 = 5;
pub const MAX_VIEW_RADIUS: i32 = 29;
pub const DEDICATED_VIEW_RADIUS: i32 = 17;
pub type PlayerId = u64;
/// Villagers share player bodies but use IDs outside the account allocator.
pub const HUMAN_IDS: std::ops::RangeTo<PlayerId> = ..(1 << 48);

/// One observed surface column. An absent entry represents an empty column.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharedMapSurface {
    pub block_value: u32,
    pub height: u16,
    pub climate: u8,
    pub cover: u8,
    pub light: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharedMapChunk {
    pub key: [i32; 2],
    pub columns: Vec<Option<SharedMapSurface>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharedMapPlayer {
    pub id: PlayerId,
    pub x: f32,
    pub z: f32,
    pub skin: String,
}

/// Complete replacement of transient state, keyed by registered option id.
pub type ExtensionSnapshot = std::collections::BTreeMap<String, serde_json::Value>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum ChatScope {
    Global,
    Whisper { to: PlayerId, to_name: String },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub cell: [i32; 3],
    pub value: u32,
    pub revision: u64,
}

/// The authority supplies the eye position. Only touch taps can turn use into melee.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub enum ActionRay {
    #[default]
    View,
    Center([f32; 3]),
    Touch([f32; 3]),
}

impl ActionRay {
    fn is_view(&self) -> bool {
        matches!(self, Self::View)
    }

    pub fn direction(self) -> Option<bevy::math::Vec3> {
        match self {
            Self::View => None,
            Self::Center(d) | Self::Touch(d) => Some(d.into()),
        }
    }

    pub fn center_or(self, forward: bevy::math::Vec3) -> bevy::math::Vec3 {
        match self {
            Self::Center(d) => d.into(),
            _ => forward,
        }
    }

    pub fn is_touch(self) -> bool {
        matches!(self, Self::Touch(_))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    #[serde(default)]
    pub prediction_frame: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Target>,
    #[serde(default, skip_serializing_if = "ActionRay::is_view")]
    pub action_ray: ActionRay,
    pub axes: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub jump: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub toggle_flight: bool,
    /// Enables the touch flight's upward bias. Regular flight follows the view angle exactly.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub view_directed_flight: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub toggle_crouch: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub toggle_mount: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dig: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub use_item: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub aim: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub aim_started: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cancel_aim: bool,
    #[serde(default, skip_serializing_if = "crate::riding::idle")]
    pub zoom_steps: u8,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fire_weapon: bool,
    pub selected: u8,
    pub active: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum DetachTarget {
    Slot { to: u8 },
    WorldDrop { direction: [f32; 3] },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DispenserAction {
    Dispense,
    Shoot,
    ToggleDrops,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Intent {
    ProtocolCore(crate::protocol_core::Action),
    EditSign {
        target: Target,
        expected: Box<crate::sign::SignData>,
        text: Box<crate::sign::SignData>,
    },
    ReadProgram { target: EditTarget },
    EditProgram {
        target: EditTarget,
        expected: Vec<u8>,
        data: Vec<u8>,
    },
    EditDispenser {
        target: BenchTarget,
        action: DispenserAction,
    },
    DetachAttachment {
        slot: u8,
        expected: crate::inventory::Slot,
        target: DetachTarget,
    },
    EditPiston {
        target: EditTarget,
        settings: sc_electric::piston::PistonSettings,
    },
    EditDelay {
        target: EditTarget,
        delay: u8,
    },
    EditVoltage {
        target: EditTarget,
        level: u8,
    },
    CrossbowDraw {
        slot: u8,
        expected: crate::inventory::Slot,
        action: crate::weapon_editor::CrossbowAction,
    },
    Input(Input),
    WorldDrop {
        inventory: WorldDropSource,
        slot: u16,
        expected: crate::inventory::Slot,
        single: bool,
        direction: [f32; 3],
    },
    HotbarSize {
        slots: u8,
    },
    Equip {
        slot: u8,
        item: u32,
    },
    InventoryMove {
        from: u8,
        to: u8,
        source: crate::inventory::Slot,
        target: crate::inventory::Slot,
        single: bool,
        split: bool,
    },
    ClothingMove {
        from: u8,
        to: u8,
        source: crate::inventory::Slot,
        target: crate::inventory::Slot,
        single: bool,
        split: bool,
    },
    ContainerMove {
        bench: Option<BenchTarget>,
        from: u8,
        to: u8,
        source: crate::inventory::Slot,
        target: crate::inventory::Slot,
        single: bool,
        split: bool,
    },
    CloseCrafting,
    CreativeMove {
        from: u16,
        to: u16,
        source: crate::inventory::Slot,
        target: crate::inventory::Slot,
        single: bool,
        split: bool,
    },
    CreativePage {
        category: u16,
        page: u16,
    },
    Drop {
        slot: u8,
        expected: crate::inventory::Slot,
    },
    Save,
    CycleTime,
    TogglePrecipitation,
    ToggleFog,
    SummonLightning,
    ExtensionCommand(String),
    Sleep,
    InspectStats,
    Choke,
    WakeUp,
    Respawn,
    Chat {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<String>,
        text: String,
    },
}
impl Intent {
    pub fn is_creative_command(&self) -> bool {
        matches!(
            self,
            Self::CycleTime
                | Self::TogglePrecipitation
                | Self::ToggleFog
                | Self::SummonLightning
                | Self::ExtensionCommand(_)
        )
    }
}
/// Logical owned slot or observed world cell; no pixel or client-written block data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum EditTarget {
    Item {
        slot: u8,
        expected: crate::inventory::Slot,
    },
    Block(Target),
}
impl EditTarget {
    pub fn value(&self) -> u32 {
        match self {
            Self::Block(target) => target.value,
            Self::Item { expected, .. } => expected.value,
        }
    }
}
/// Logical inventory identity; no UI cell addresses, pixels or client-chosen spawn position.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum WorldDropSource {
    Bag,
    Creative,
    Clothing,
    PersonalCrafting,
    Container(BenchTarget),
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum ClientMessage {
    ShareMapChunks(u32, Vec<SharedMapChunk>),
    InspectServer {
        version: u32,
    },
    FetchMod {
        id: String,
        content_hash: String,
    },
    ManageServer {
        ciphertext: Vec<u8>,
    },
    Ping {
        nonce: u64,
    },
    Hello {
        version: u32,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        capabilities: crate::extensions::Capabilities,
        name: String,
        token: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        update_name: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        female: bool,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        skin: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        join_password: Option<Vec<u8>>,
    },
    Command {
        sequence: u64,
        tick: u64,
        intent: Intent,
    },
    ViewRadius {
        chunks: i32,
    },
    HorizonRequest {
        requests: Vec<(u64, crate::horizon::TileKey, u64)>,
        cancel: Vec<u64>,
    },
    ResyncChunk {
        key: [i32; 2],
    },
    PauseStatistics {
        request: u64,
        offset: usize,
    },
    Goodbye,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aim: Option<crate::weapon_aim::View>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<crate::weapon_aim::ScopeView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ranged: Option<crate::weapon_aim::Statistics>,
    pub id: PlayerId,
    pub name: String,
    #[serde(default)]
    pub female: bool,
    #[serde(default)]
    pub skin: String,
    pub position: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub flying: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub can_mount: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub riding: Option<crate::riding::RidingView>,
    #[serde(default)]
    pub crouch: f32,
    pub health: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub life: Option<crate::health::View>,
    pub food: f32,
    #[serde(default = "initial_level")]
    pub level: f32,
    pub air: f32,
    pub selected: u8,
    pub inventory: Inventory,
    #[serde(default)]
    pub personal_crafting: crate::crafting_table::Table,
    #[serde(default)]
    pub clothes: crate::clothing::View,
    #[serde(default)]
    pub vitals: crate::vitals::View,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metabolism: Option<crate::metabolism::View>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sickness: Option<crate::sickness::View>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sleep: Option<crate::sleep::View>,
    pub mining: Option<([i32; 3], f32)>,
    #[serde(default)]
    pub poking: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slash: Option<crate::slash::View>,
    #[serde(default)]
    pub dig_time: f32,
    pub acknowledged: u64,
    #[serde(default)]
    pub lightning_strikes: u64,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "Serde skip_serializing_if requires a reference to the field"
)]
fn is_zero(value: &f32) -> bool {
    value.to_bits() == 0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerMotion {
    pub id: PlayerId,
    pub position: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flying: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub can_mount: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub riding: Option<crate::riding::RidingView>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub crouch: f32,
    pub health: f32,
    pub food: f32,
    pub air: f32,
    pub selected: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mining: Option<([i32; 3], f32)>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub poking: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slash: Option<crate::slash::View>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub dig_time: f32,
    pub acknowledged: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aim: Option<crate::weapon_aim::View>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<crate::weapon_aim::ScopeView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ranged: Option<crate::weapon_aim::Statistics>,
}

impl From<&PlayerView> for PlayerMotion {
    fn from(v: &PlayerView) -> Self {
        Self {
            id: v.id,
            position: v.position,
            yaw: v.yaw,
            pitch: v.pitch,
            flying: v.flying,
            can_mount: v.can_mount,
            riding: v.riding,
            crouch: v.crouch,
            health: v.health,
            food: v.food,
            air: v.air,
            selected: v.selected,
            mining: v.mining,
            poking: v.poking,
            slash: v.slash,
            dig_time: v.dig_time,
            acknowledged: v.acknowledged,
            aim: v.aim.clone(),
            scope: v.scope,
            ranged: v.ranged.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemotePlayerView {
    #[serde(default, skip_serializing_if = "crate::riding::idle")]
    pub rowing: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub riding: Option<u64>,
    pub id: PlayerId,
    pub name: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub female: bool,
    #[serde(default)]
    pub skin: String,
    pub position: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flying: bool,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub crouch: f32,
    pub health: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub poking: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slash: Option<crate::slash::View>,
    #[serde(default)]
    pub held: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aim: Option<crate::weapon_aim::View>,
    #[serde(default)]
    pub clothes_layers: [Vec<u32>; 4],
}

impl From<&PlayerView> for RemotePlayerView {
    fn from(v: &PlayerView) -> Self {
        let held = v
            .inventory
            .slots
            .get(usize::from(v.selected))
            .filter(|s| s.count > 0)
            .map_or(0, |s| s.value);
        Self {
            id: v.id,
            name: v.name.clone(),
            female: v.female,
            skin: v.skin.clone(),
            position: v.position,
            yaw: v.yaw,
            pitch: v.pitch,
            flying: v.flying,
            crouch: v.crouch,
            health: v.health,
            poking: v.poking,
            slash: v.slash,
            held,
            rowing: v.riding.map_or(0, |r| r.rowing),
            riding: v.riding.and_then(crate::riding::RidingView::seated),
            aim: v.aim.clone(),
            clothes_layers: v.clothes.layers.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MovementFrame {
    pub body: crate::locomotion::Body,
    pub motion: crate::locomotion_state::State,
    pub frame: u64,
    pub input_frame: u64,
    pub speed: f32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_flight: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct BenchTarget {
    pub cell: [i32; 3],
    pub identity: u64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchView {
    pub target: BenchTarget,
    pub table: crate::crafting_table::Table,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FurnaceView {
    pub target: BenchTarget,
    pub furnace: crate::furnace::Furnace,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChestView {
    pub target: BenchTarget,
    pub chest: crate::chest::Chest,
}
pub fn initial_level() -> f32 {
    1.
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreatureView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose: Option<crate::creatures::model::View>,
    pub id: u64,
    pub model: String,
    pub position: [f32; 3],
    pub yaw: f32,
    pub phase: f32,
    pub speed: f32,
    #[serde(default = "initial_level")]
    pub health: f32,
}

#[derive(Debug, Clone)]
pub struct ChunkData {
    pub key: [i32; 2],
    pub revision: u64,
    pub data: Vec<u8>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrailView {
    pub id: u64,
    pub position: [f32; 3],
    pub size: f32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)] // Inline snapshots also serve the bounded in-process transport.
pub enum ServerMessage {
    Program { target: EditTarget, data: Vec<u8> },
    SharedMapChunks(Vec<SharedMapChunk>),
    SharedMapPlayers(Vec<SharedMapPlayer>),
    ServerInfo(crate::server_management::Status),
    ModBundle {
        id: String,
        content_hash: String,
        data: String,
    },
    ManagementResult(Result<crate::server_management::ManagementReply, String>),
    MovingBlocks {
        tick: u64,
        active: Vec<crate::moving_blocks::Set>,
        settled: Vec<crate::moving_blocks::Set>,
    },
    Pong {
        nonce: u64,
    },
    ExtensionSnapshot(ExtensionSnapshot),
    WorldReset {
        tick: u64,
        resets: u32,
    },
    Welcome {
        signs: Vec<([i32; 3], crate::sign::SignData)>,
        compass_target: [f32; 2],
        resets: u32,
        world_id: [u8; 16],
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        creatures: Vec<crate::creatures::CreatureDef>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        view_radius_limit: Option<i32>,
        #[serde(default)]
        view_directed_flight: bool,
        seed_terrain_available: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        terrain: Option<crate::geography::HeightProgram>,
        stats: Option<crate::vital_stats::View>,
        rules: crate::world_rules::Rules,
        lightning: Option<crate::lightning::View>,
        game_time: f64,
        weather: crate::weather::View,
        environment: crate::calendar::View,
        version: u32,
        player: PlayerId,
        token: String,
        seed: u32,
        #[serde(default)]
        seed_text: String,
        flat: bool,
        survival: bool,
        tick: u64,
        elapsed: f64,
        you: PlayerView,
    },
    Snapshot {
        #[serde(default, skip_serializing_if = "crate::protocol_core::View::empty")]
        protocols: crate::protocol_core::View,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        movement: Option<MovementFrame>,
        game_time: f64,
        tick: u64,
        elapsed: f64,
        revision: u64,
        you: PlayerMotion,
        others: Vec<RemotePlayerView>,
    },
    #[serde(rename = "C")]
    Creatures(String),
    #[serde(skip)]
    LocalCreatures(Vec<CreatureView>),
    WorldEntities {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        burning: Vec<crate::on_fire::View>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        thermometers: Vec<crate::meters::View>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        fuses: Vec<[i32; 3]>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        trails: Vec<TrailView>,
    },
    #[serde(rename = "E")]
    EntityDelta(String),
    #[serde(skip)]
    LocalEntities {
        pickables: Vec<crate::pickables::Pickable>,
        projectiles: Vec<crate::projectiles::Projectile>,
    },
    PlayerInventory {
        inventory: Inventory,
        personal_crafting: crate::crafting_table::Table,
        clothes: crate::clothing::View,
    },
    PauseStatistics {
        request: u64,
        offset: usize,
        summary: Option<Box<crate::player_statistics::Summary>>,
        deaths: Vec<crate::player_statistics::Death>,
        more: bool,
    },
    PlayerStatus {
        signs: Vec<([i32; 3], crate::sign::SignData)>,
        compass_target: [f32; 2],
        name: String,
        #[serde(default)]
        female: bool,
        #[serde(default)]
        skin: String,
        #[serde(default = "initial_level")]
        level: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        life: Option<crate::health::View>,
        #[serde(default)]
        vitals: crate::vitals::View,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        metabolism: Option<crate::metabolism::View>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sickness: Option<crate::sickness::View>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sleep: Option<crate::sleep::View>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stats: Option<crate::vital_stats::View>,
        #[serde(default)]
        lightning_strikes: u64,
    },
    WorldState {
        rules: crate::world_rules::Rules,
        weather: crate::weather::View,
        environment: crate::calendar::View,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lightning: Option<crate::lightning::View>,
    },
    ContainerState {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        workbench: Option<BenchView>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        furnace: Option<FurnaceView>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        chest: Option<ChestView>,
    },
    #[serde(skip)]
    Chunk(ChunkData),
    #[serde(skip)]
    Horizon(u64, crate::horizon::Reply),
    #[serde(skip)]
    ChunkDelta {
        key: [i32; 2],
        base_revision: u64,
        revision: u64,
        edits: Vec<(u32, u32)>,
    },
    #[serde(skip)]
    LocalChunk {
        key: [i32; 2],
        revision: u64,
        chunk: crate::terrain::Chunk,
    },
    #[serde(skip)]
    ChunkLight(lighting::Packet),
    LightReuse {
        key: [i32; 2],
        revision: u64,
        terrain_revision: u64,
    },
    #[serde(skip)]
    LocalLight {
        key: [i32; 2],
        revision: u64,
        terrain_revision: u64,
        light: crate::sections::LightSections,
    },
    Result {
        sequence: u64,
        accepted: bool,
        reason: String,
    },
    Saved {
        tick: u64,
    },
    OpenBench([i32; 3]),
    OpenFurnace([i32; 3]),
    OpenChest([i32; 3]),
    Effect(String),
    Notification(String),
    Chat {
        sender: PlayerId,
        sender_name: String,
        skin: String,
        scope: ChatScope,
        text: String,
    },
    PhysiologyNotice(crate::sickness::Notice),
    WeaponNotice(crate::weapon_aim::Notice),
    CreatureNotice(crate::eggs::Notice),
    TimeNotice(crate::calendar::Period),
    WeatherNotice {
        effect: crate::weather::Effect,
        started: bool,
    },
    SleepNotice {
        reason: crate::sleep::Notice,
        blinking: bool,
        notify: bool,
    },
    VitalNotice {
        text: String,
        blinking: bool,
        notify: bool,
    },
    BlastEffect(crate::blast::Effect),
    DebrisBatch(Vec<crate::block_debris::Emission>),
    Lightning(crate::lightning::View),
    MaterialSound(crate::material_audio::Sound),
    HitValue(crate::hit_values::Emission),
    Error(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_input_omits_actions_but_requires_controls() {
        let mut value = serde_json::to_value(Input::default()).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "prediction_frame":0, "axes":[0.,0.,0.], "yaw":0., "pitch":0.,
                "selected":0, "active":false
            })
        );
        let idle: Input = serde_json::from_value(value.clone()).unwrap();
        assert!(!idle.jump && !idle.dig && !idle.aim && idle.target.is_none());
        value["jump"] = true.into();
        assert!(serde_json::from_value::<Input>(value.clone()).unwrap().jump);
        value.as_object_mut().unwrap().remove("axes");
        assert!(serde_json::from_value::<Input>(value).is_err());
    }

    #[test]
    fn piston_edit_accepts_only_configuration_fields() {
        let mut message = serde_json::json!({"EditPiston":{
            "target":{"Block":{"cell":[1,2,3],"value":237,"revision":5}},
            "settings":{"max_extension":8,"pull_count":1,"speed":0}
        }});
        let intent: Intent = serde_json::from_value(message.clone()).unwrap();
        assert_eq!(serde_json::to_value(intent).unwrap(), message);
        message["EditPiston"]["settings"]["face"] = 3.into();
        assert!(serde_json::from_value::<Intent>(message).is_err());
    }

    #[test]
    fn remote_player_view_round_trips_riding_held_item_and_aim() {
        let aim = crate::weapon_aim::View {
            slot: 0,
            direction: [0., 0., -1.],
            offset: [0.1, 0.2, 0.3],
            rotation: [0.4, 0.5, 0.6],
            hand: 1.4,
            hand_offset: [0.02, 0.03, -0.04],
            hand_rotation: [0.1, -0.2, 0.3],
        };
        let remote = RemotePlayerView {
            riding: Some(42),
            rowing: crate::riding::LEFT,
            id: 2,
            name: "Archer".into(),
            female: false,
            skin: String::new(),
            position: [1., 65., 2.],
            yaw: 0.5,
            pitch: 0.2,
            flying: false,
            crouch: 0.,
            health: 1.,
            poking: 0.4,
            slash: None,
            held: 191 | (15 << 14),
            aim: Some(aim),
            clothes_layers: Default::default(),
        };
        let encoded = serde_json::to_string(&remote).unwrap();
        let decoded: RemotePlayerView = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, remote);
    }
}

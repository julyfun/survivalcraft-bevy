//! Headless Bevy ServerApp and transports. No window, renderer, audio or assets plugin.
use sc_sim::authority::Core;
use sc_world::{
    protocol::*,
    terrain::key,
};
#[cfg(not(target_arch = "wasm32"))]
use crate::server_setup::Service;
use crate::wire::{Traffic, Wire};
use bevy::{
    app::ScheduleRunnerPlugin, ecs::schedule::SingleThreadedExecutor, platform::time::Instant,
    prelude::*,
};
use std::{
    collections::{HashMap, VecDeque},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

#[cfg(not(target_arch = "wasm32"))]
mod client_tcp;
mod horizon;

#[derive(Clone, Copy)]
pub struct Echo {
    pub nonce: u64,
    pub arrived: Instant,
    pub elapsed: Option<Duration>,
}

impl Echo {
    fn now(nonce: u64) -> Self {
        Self {
            nonce,
            arrived: Instant::now(),
            elapsed: None,
        }
    }
}

type EchoSlot = Arc<Mutex<Option<Echo>>>;

pub const LOCAL_TERRAIN_INFLIGHT_LIMIT: usize = 32;
const DEFAULT_TCP_EGRESS_BPS: f64 = 1024. * 1024.;
const MIN_TCP_EGRESS_BPS: f64 = 64. * 1024.;
const MAX_TCP_EGRESS_BPS: f64 = 64. * 1024. * 1024.;
const INITIAL_BULK_BPS: f64 = 128. * 1024.;
const MIN_BURST: f64 = 4. * 1024.;
const PROBE: f64 = 1.5;
const FEEDBACK_TICKS: u64 = HZ as u64 / 2;

struct EgressBudget {
    bytes_per_sec: f64,
    ceiling: f64,
    tokens: f64,
    last: Instant,
    limited: bool,
    streamed: bool,
    terrain_cursor: usize,
}

impl EgressBudget {
    fn from_env() -> Self {
        let ceiling = std::env::var("SURVIVALCRAFT_EGRESS_KBPS")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v > 0.)
            .map_or(MAX_TCP_EGRESS_BPS, |kbps| kbps * 1024.);
        Self::new(ceiling)
    }

    fn new(ceiling: f64) -> Self {
        let bytes_per_sec = DEFAULT_TCP_EGRESS_BPS.min(ceiling);
        Self {
            bytes_per_sec,
            ceiling,
            tokens: bytes_per_sec / HZ,
            last: Instant::now(),
            limited: false,
            streamed: false,
            terrain_cursor: 0,
        }
    }

    fn adjust(&mut self, samples: impl Iterator<Item = bool>) {
        let mut active = 0;
        let mut slow = 0;
        for delayed in samples {
            active += 1;
            slow += usize::from(delayed);
        }
        let limited = std::mem::take(&mut self.limited);
        let streamed = std::mem::take(&mut self.streamed);
        if streamed && slow >= 2 && slow * 2 > active {
            self.bytes_per_sec =
                (self.bytes_per_sec * 0.75).max(MIN_TCP_EGRESS_BPS.min(self.ceiling));
        } else if limited && slow * 2 < active {
            self.bytes_per_sec = (self.bytes_per_sec * PROBE).min(self.ceiling);
        }
    }

    fn refill(&mut self, now: Instant) -> f64 {
        let elapsed = now.duration_since(self.last).as_secs_f64();
        let earned = elapsed * self.bytes_per_sec;
        self.last = now;
        self.tokens = (self.tokens + earned).min(self.bytes_per_sec / HZ);
        elapsed
    }

    fn charge(&mut self, bytes: usize) {
        self.tokens -= bytes as f64;
    }

    fn charge_terrain(&mut self, i: usize, sync: &mut StateSync, bytes: usize) {
        sync.bulk.charge(self, bytes);
        self.terrain_cursor = i + 1;
    }

    fn has(&self, min_bytes: usize) -> bool {
        self.tokens >= min_bytes as f64
    }

    fn entity_budget(&self) -> usize {
        // Keep a small stream of gameplay deltas moving while bulk traffic repays debt.
        (self.tokens as usize).clamp(512, sc_world::entity_wire::MAX_PACKET_BYTES)
    }

    fn terrain_order(&self, index: usize, count: usize) -> usize {
        (index + count - self.terrain_cursor % count) % count
    }
}

// Ground and distant tiles share one connection budget. A final frame can
// overdraw both buckets, with its compressed cost carried into the next tick.
struct BulkBudget {
    rate: f64,
    credit: f64,
    limited: bool,
}

impl Default for BulkBudget {
    fn default() -> Self {
        Self {
            rate: INITIAL_BULK_BPS,
            credit: 0.,
            limited: false,
        }
    }
}

impl BulkBudget {
    fn refill(&mut self, elapsed: f64) {
        self.credit = (self.credit + elapsed * self.rate).min((self.rate / HZ).max(MIN_BURST));
    }

    fn adjust(&mut self, feedback: Option<bool>, ceiling: f64) {
        let limited = std::mem::take(&mut self.limited);
        match feedback {
            // Allow recovery from repeated congestion at one minimum burst per second.
            Some(true) => self.rate = (self.rate * 0.5).max(MIN_BURST),
            Some(false) if limited => self.rate = (self.rate * PROBE).min(ceiling),
            _ => {}
        }
    }

    fn admit(&mut self, egress: &mut EgressBudget) -> bool {
        let available = egress.has(1);
        self.limited |= self.credit <= 0.;
        egress.limited |= !available;
        self.credit > 0. && available
    }

    fn charge(&mut self, egress: &mut EgressBudget, bytes: usize) {
        self.credit -= bytes as f64;
        egress.charge(bytes);
        egress.streamed = true;
    }
}

pub fn is_terrain_message(m: &ServerMessage) -> bool {
    matches!(
        m,
        ServerMessage::Horizon(..)
            | ServerMessage::Chunk(_)
            | ServerMessage::ChunkDelta { .. }
            | ServerMessage::LocalChunk { .. }
            | ServerMessage::ChunkLight(_)
            | ServerMessage::LightReuse { .. }
            | ServerMessage::LocalLight { .. }
    )
}

type LocalOverflow = Arc<Mutex<VecDeque<ServerMessage>>>;

pub enum ServerIo {
    Tcp(Wire),
    Local {
        tx: SyncSender<ServerMessage>,
        rx: Mutex<Receiver<ClientMessage>>,
        echo: EchoSlot,
        overflow: LocalOverflow,
        terrain_inflight: Arc<AtomicUsize>,
    },
}
impl ServerIo {
    pub fn compress_output(&mut self) {
        if let Self::Tcp(wire) = self {
            wire.compress_output();
        }
    }
    fn backlogged(&self) -> bool {
        match self {
            Self::Tcp(wire) => wire.backlogged(),
            Self::Local { overflow, .. } => overflow.lock().is_ok_and(|p| !p.is_empty()),
        }
    }
    fn terrain_backlogged(&self) -> bool {
        match self {
            Self::Tcp(wire) => wire.terrain_backlogged(),
            Self::Local {
                terrain_inflight, ..
            } => terrain_inflight.load(Ordering::Acquire) >= LOCAL_TERRAIN_INFLIGHT_LIMIT,
        }
    }
    fn send_counted(&mut self, m: &ServerMessage) -> Result<usize, String> {
        self.send_message(m, true).map(|bytes| bytes.unwrap_or(0))
    }
    fn supports_local_share(&self) -> bool {
        !cfg!(target_arch = "wasm32") && matches!(self, Self::Local { .. })
    }
    pub fn receive(&mut self) -> Result<Vec<ClientMessage>, String> {
        match self {
            Self::Tcp(w) => w.receive().map_err(|e| e.to_string()),
            Self::Local { rx, .. } => {
                let rx = rx
                    .get_mut()
                    .map_err(|_| "Local transport receiver is poisoned".to_owned())?;
                let mut result = Vec::new();
                for _ in 0..256 {
                    match rx.try_recv() {
                        Ok(m) => result.push(m),
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) if !result.is_empty() => break,
                        Err(TryRecvError::Disconnected) => return Err("Disconnected".into()),
                    }
                }
                Ok(result)
            }
        }
    }
    pub fn send(&mut self, m: &ServerMessage) -> Result<(), String> {
        match self {
            Self::Tcp(w) => w.send_server(m).map(|_| ()).map_err(|e| e.to_string()),
            Self::Local { .. } => self.send_counted(m).map(|_| ()),
        }
    }
    /// Send a replaceable message (Snapshot/Pong), skipping it under local backpressure.
    pub fn send_replaceable(&mut self, m: &ServerMessage) -> Result<bool, String> {
        self.send_replaceable_counted(m).map(|sent| sent.is_some())
    }
    fn send_replaceable_counted(&mut self, m: &ServerMessage) -> Result<Option<usize>, String> {
        self.send_message(m, false)
    }
    fn send_message(&mut self, m: &ServerMessage, reliable: bool) -> Result<Option<usize>, String> {
        let (tx, echo, overflow, terrain_inflight) = match self {
            Self::Tcp(w) => return w.send_server(m).map(Some).map_err(|e| e.to_string()),
            Self::Local {
                tx,
                echo,
                overflow,
                terrain_inflight,
                ..
            } => (tx, echo, overflow, terrain_inflight),
        };
        let mut pending = overflow
            .lock()
            .map_err(|_| "Local transport overflow is poisoned".to_owned())?;
        let message = if pending.is_empty() {
            match tx.try_send(m.clone()) {
                Ok(()) => {
                    if is_terrain_message(m) {
                        terrain_inflight.fetch_add(1, Ordering::AcqRel);
                    }
                    Self::record_echo(echo, m);
                    return Ok(Some(0));
                }
                Err(TrySendError::Full(message)) => message,
                Err(TrySendError::Disconnected(_)) => return Err("Disconnected".into()),
            }
        } else if Arc::strong_count(overflow) == 1 {
            return Err("Disconnected".into());
        } else if reliable {
            m.clone()
        } else {
            Self::record_echo(echo, m);
            return Ok(None);
        };
        Self::record_echo(echo, m);
        if !reliable {
            return Ok(None);
        }
        if is_terrain_message(m) {
            terrain_inflight.fetch_add(1, Ordering::AcqRel);
        }
        pending.push_back(message);
        Ok(Some(0))
    }
    fn record_echo(echo: &EchoSlot, m: &ServerMessage) {
        if let ServerMessage::Pong { nonce } = *m
            && let Ok(mut reply) = echo.lock()
        {
            *reply = Some(Echo::now(nonce));
        }
    }
}
const MAX_TCP_DEBRIS_PER_TICK: usize = 64;
const MAX_TCP_EXPLOSION_PARTICLES_PER_TICK: usize = 512;

fn is_cosmetic_event(m: &ServerMessage) -> bool {
    matches!(
        m,
        ServerMessage::BlastEffect(_)
            | ServerMessage::DebrisBatch(_)
            | ServerMessage::MaterialSound(_)
            | ServerMessage::HitValue(_)
            | ServerMessage::Effect(_)
    )
}

/// Coalesce all fragment emissions without weakening either transport's budgets.
fn send_events<'a>(
    io: &mut ServerIo,
    events: impl Iterator<Item = &'a ServerMessage>,
) -> Result<usize, String> {
    let mut fragments = Vec::new();
    let mut bytes = 0usize;
    for message in events {
        if let ServerMessage::BlastEffect(sc_world::blast::Effect::Debris(event)) = message {
            fragments.push(event.clone());
        } else {
            bytes += io.send_counted(message)?;
        }
    }
    for batch in fragments.chunks(512) {
        bytes += io.send_counted(&ServerMessage::DebrisBatch(batch.to_vec()))?;
    }
    Ok(bytes)
}

/// Send TCP cosmetic events under peer backpressure and global egress limits.
fn send_cosmetic_events<'a>(
    io: &mut ServerIo,
    egress: &mut EgressBudget,
    events: impl Iterator<Item = &'a ServerMessage>,
) -> Result<(), String> {
    let mut fragments = Vec::new();
    let mut particle_budget = MAX_TCP_EXPLOSION_PARTICLES_PER_TICK;
    for message in events {
        if io.backlogged() || !egress.has(512) {
            return Ok(());
        }
        match message {
            ServerMessage::BlastEffect(sc_world::blast::Effect::Debris(event)) => {
                if fragments.len() < MAX_TCP_DEBRIS_PER_TICK {
                    fragments.push(event.clone());
                }
            }
            ServerMessage::BlastEffect(sc_world::blast::Effect::Explosion {
                center,
                particles,
                sound,
                pitch,
                sound_position,
            }) => {
                if particle_budget == 0 && pitch.is_none() {
                    continue;
                }
                let bytes = if particles.len() <= particle_budget {
                    particle_budget -= particles.len();
                    io.send_counted(message)?
                } else {
                    let mut trimmed = particles.clone();
                    sc_world::blast::sample_explosion_particles(
                        *center,
                        &mut trimmed,
                        particle_budget,
                    );
                    particle_budget = particle_budget.saturating_sub(trimmed.len());
                    io.send_counted(&ServerMessage::BlastEffect(
                        sc_world::blast::Effect::Explosion {
                            center: *center,
                            particles: trimmed,
                            sound: *sound,
                            pitch: *pitch,
                            sound_position: *sound_position,
                        },
                    ))?
                };
                egress.charge(bytes);
            }
            _ => {
                let bytes = io.send_counted(message)?;
                egress.charge(bytes);
            }
        }
    }
    if !fragments.is_empty() && !io.backlogged() && egress.has(512) {
        let bytes = io.send_counted(&ServerMessage::DebrisBatch(fragments))?;
        egress.charge(bytes);
    }
    Ok(())
}

// The best fresh input in each window filters out isolated scheduling delays.
#[derive(Default)]
struct SnapshotLag {
    baseline: Option<u64>,
    best: u64,
    sampled_at: u64,
    samples: u64,
    pressure: u8,
}

impl SnapshotLag {
    fn observe(&mut self, now: u64, client_tick: u64) {
        let lag = now.saturating_sub(client_tick);
        if self.samples == 0 || now != self.sampled_at {
            self.samples += 1;
            self.sampled_at = now;
        }
        self.best = if self.samples == 1 {
            lag
        } else {
            self.best.min(lag)
        };
    }

    fn finish_window(&mut self) -> Option<bool> {
        if std::mem::take(&mut self.samples) < 3 {
            self.pressure = self.pressure.saturating_sub(1);
            return None;
        }
        let Some(base) = &mut self.baseline else {
            self.baseline = Some(self.best);
            return None;
        };
        let delayed = self.best >= *base + 3;
        // Allow the baseline to follow a lasting route change while bulk traffic is paused.
        *base = self.best.min(*base + u64::from(self.pressure > 0));
        self.pressure = if delayed {
            (self.pressure + 1).min(2)
        } else {
            0
        };
        Some(delayed)
    }
}

#[derive(Default)]
struct StateSync {
    lag: SnapshotLag,
    bulk: BulkBudget,
    streaming: bool,
    inventory: Option<Vec<u8>>,
    status: Option<Vec<u8>>,
    world: Option<Vec<u8>>,
    container: Option<Vec<u8>>,
    entities: Option<Vec<u8>>,
    entity_wire: sc_world::entity_wire::Sender,
    creatures: sc_world::creature_wire::Sender,
    status_tick: u64,
    world_tick: u64,
    extension_revision: u64,
    snapshot_tick: u64,
    urgent_status: bool,
    asleep: bool,
    lightning_shown: bool,
}

impl StateSync {
    fn admit_terrain(&mut self, egress: &mut EgressBudget) -> bool {
        self.streaming = true;
        self.bulk.admit(egress)
    }

    fn snapshot_due(&self, tick: u64, id: PlayerId) -> bool {
        let age = tick.saturating_sub(self.snapshot_tick);
        if self.asleep {
            age >= 15
        } else {
            self.lag.pressure < 2 || tick % 2 == id % 2 || age >= 2
        }
    }

    fn sync_extensions(&mut self, io: &mut ServerIo, core: &Core) -> Result<usize, String> {
        let Some(effects) = core.simulation.effects() else {
            return Ok(0);
        };
        let (revision, state) = effects.state();
        if revision == self.extension_revision {
            return Ok(0);
        }
        let bytes = if self.extension_revision == 0 && state.is_empty() {
            0
        } else {
            io.send_counted(&ServerMessage::ExtensionSnapshot(state.clone()))?
        };
        self.extension_revision = revision;
        Ok(bytes)
    }

    fn seed(&mut self, core: &Core, id: PlayerId, tick: u64) {
        self.inventory = core
            .player_inventory(id)
            .and_then(|m| serde_json::to_vec(&m).ok());
        self.status = core
            .player_status(id)
            .and_then(|m| serde_json::to_vec(&m).ok());
        self.world = serde_json::to_vec(&core.world_state()).ok();
        self.container = None;
        self.entities = None;
        self.entity_wire = Default::default();
        self.creatures = Default::default();
        self.status_tick = tick;
        self.world_tick = tick;
        self.snapshot_tick = tick;
        self.urgent_status = false;
        self.asleep = false;
        self.lightning_shown = core.simulation.storm().shown.is_some();
    }

    fn sync_creatures(
        &mut self,
        io: &mut ServerIo,
        nearby: Vec<(f32, CreatureView)>,
        tick: u64,
        local: bool,
    ) -> Result<usize, String> {
        if local {
            let views = nearby.into_iter().map(|(_, view)| view).collect();
            return io.send_counted(&ServerMessage::LocalCreatures(views));
        }
        self.creatures.send(
            nearby,
            tick,
            |dist_sq, age| {
                age >= if dist_sq <= 28. * 28. {
                    1
                } else if dist_sq <= 64. * 64. {
                    3
                } else {
                    10
                }
            },
            |data| io.send_counted(&ServerMessage::Creatures(data)),
        )
    }

    fn send_encoded(
        io: &mut ServerIo,
        slot: &mut Option<Vec<u8>>,
        encoded: &[u8],
        message: &ServerMessage,
    ) -> Result<usize, String> {
        if slot.as_deref() == Some(encoded) {
            return Ok(0);
        }
        let bytes = io.send_counted(message)?;
        *slot = Some(encoded.to_vec());
        Ok(bytes)
    }

    fn send_if_changed(
        io: &mut ServerIo,
        slot: &mut Option<Vec<u8>>,
        message: &ServerMessage,
    ) -> Result<usize, String> {
        let encoded = serde_json::to_vec(message).map_err(|e| e.to_string())?;
        Self::send_encoded(io, slot, &encoded, message)
    }
}

struct Peer {
    shared_sent: std::collections::HashSet<[i32; 2]>,
    shared_upload: Option<Instant>,
    shared_update: Instant,
    known_moving: Option<u64>,
    io: ServerIo,
    id: Option<PlayerId>,
    known: HashMap<IVec2, u64>,
    band: std::ops::Range<u16>,
    hidden: HashMap<IVec2, Vec<u16>>,
    known_lights: HashMap<IVec2, (u64, u64)>,
    last_center: Option<IVec2>,
    view_radius: i32,
    view_radius_limit: i32,
    horizon: horizon::View,
    view_offsets: Arc<[IVec2]>,
    born: Instant,
    last: Instant,
    ready: bool,
    force_state_sync: bool,
    prefer_light: bool,
    sync: StateSync,
    inbox: Vec<ClientMessage>,
    transport_packets: usize,
    transport_failed: bool,
    #[cfg(not(target_arch = "wasm32"))]
    management_challenge: Option<crate::server_management::Challenge>,
    #[cfg(not(target_arch = "wasm32"))]
    remote_ip: Option<std::net::IpAddr>,
}

fn ordered_command(message: &ClientMessage) -> bool {
    matches!(
        message,
        ClientMessage::Command { .. }
            | ClientMessage::ShareMapChunks(..)
            | ClientMessage::ViewRadius { .. }
            | ClientMessage::HorizonRequest { .. }
            | ClientMessage::ResyncChunk { .. }
            | ClientMessage::PauseStatistics { .. }
    )
}

fn in_entry(offset: IVec2) -> bool {
    offset.abs().max_element() <= 3
}

impl Peer {
    fn new(io: ServerIo) -> Self {
        let view_radius_limit = if matches!(io, ServerIo::Tcp(_)) {
            std::env::var("SURVIVALCRAFT_MAX_VIEW_DISTANCE")
                .ok()
                .and_then(|value| value.parse::<i32>().ok())
                .map_or(DEDICATED_VIEW_RADIUS, |meters| {
                    (meters / 16 + 1).clamp(3, MAX_VIEW_RADIUS)
                })
        } else {
            MAX_VIEW_RADIUS
        };
        let view_radius = VIEW_RADIUS.min(view_radius_limit);
        Self {
            shared_sent: Default::default(),
            shared_upload: None,
            shared_update: Instant::now(),
            known_moving: None,
            io,
            id: None,
            known: HashMap::new(),
            band: 0..16,
            hidden: HashMap::new(),
            known_lights: HashMap::new(),
            last_center: None,
            view_radius,
            view_radius_limit,
            horizon: Default::default(),
            view_offsets: Self::offsets(view_radius).into(),
            born: Instant::now(),
            last: Instant::now(),
            ready: false,
            force_state_sync: true,
            prefer_light: false,
            sync: StateSync::default(),
            inbox: Vec::new(),
            transport_packets: 0,
            transport_failed: false,
            #[cfg(not(target_arch = "wasm32"))]
            management_challenge: None,
            #[cfg(not(target_arch = "wasm32"))]
            remote_ip: None,
        }
    }

    fn offsets(radius: i32) -> Vec<IVec2> {
        let mut offsets: Vec<_> = (-radius..=radius)
            .flat_map(|x| (-radius..=radius).map(move |z| IVec2::new(x, z)))
            .filter(|&offset| {
                sc_world::terrain::in_radial_stream_range(IVec2::ZERO, offset, radius)
            })
            .collect();
        offsets.sort_unstable_by_key(|&p| (!in_entry(p), p.length_squared(), p.x, p.y));
        offsets
    }

    // Keep a four-section margin so crossing a section edge doesn't restart streaming.
    fn update_band(&mut self, center: IVec2, y: f32) {
        let sy = (y as i32).clamp(0, sc_core::WORLD_HEIGHT - 1) as u16 / 16;
        let max = sc_world::sections::MAX_SECTIONS as u16;
        if (self.band.start > 0 && sy < self.band.start + 4)
            || (self.band.end < max && sy + 4 >= self.band.end)
        {
            self.band = sy.saturating_sub(10)..(sy + 11).min(max);
            self.known.clear();
            self.known_lights.clear();
            self.hidden.clear();
        }
        self.hidden.retain(|k, _| {
            if (*k - center).abs().max_element() > 2 {
                return true;
            }
            self.known.remove(k);
            self.known_lights.remove(k);
            false
        });
    }

    fn recheck_neighbors(&mut self, terrain: &sc_world::terrain::Terrain, k: IVec2) {
        for n in [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y].map(|d| k + d) {
            if self.hidden.get(&n).is_some_and(|sections| {
                sections.iter().any(|&sy| !terrain.sealed(n, sy))
            }) {
                self.hidden.remove(&n);
                self.known.remove(&n);
                self.known_lights.remove(&n);
            }
        }
    }

    fn retain_sent(&mut self, center: IVec2) {
        let in_range = |k: &IVec2| {
            sc_world::terrain::in_radial_stream_range(center, *k, self.view_radius)
        };
        self.known.retain(|k, _| in_range(k));
        self.known_lights.retain(|k, _| in_range(k));
        self.hidden.retain(|k, _| in_range(k));
    }

    fn set_view_radius(&mut self, center: IVec2, requested: i32) {
        let radius = requested.clamp(3, self.view_radius_limit);
        if radius != self.view_radius {
            self.view_radius = radius;
            self.view_offsets = Self::offsets(radius).into();
            self.retain_sent(center);
        }
    }
    fn welcome(
        &mut self,
        core: &mut Core,
        resets: u32,
        (name, female, skin): (String, bool, String),
        token: Option<String>,
        update_name: bool,
    ) -> Result<usize, String> {
        let (id, token) =
            core.join_with_profile(name, token.as_deref(), update_name, female, skin)?;
        let owner = core.local_owner;
        if matches!(self.io, ServerIo::Local { .. }) {
            core.local_owner.get_or_insert(id);
        }
        if core.online.is_some() || core.local_owner != owner {
            core.save().inspect_err(|_| {
                core.local_owner = owner;
                core.disconnect(id);
            })?;
            core.simulation.acknowledge_save();
        }
        self.id = Some(id);
        self.born = Instant::now();
        self.last = Instant::now();
        self.io.compress_output();
        self.sync.seed(core, id, core.tick());
        let bytes = self.io.send_counted(&ServerMessage::Welcome {
            resets,
            world_id: core.online.as_ref().map_or(core.world_id, |o| o.id),
            creatures: core.simulation.catalog().creatures.extra().to_vec(),
            view_directed_flight: true,
            terrain: core.simulation.terrain().landform().map(|p| (**p).clone()),
            seed_terrain_available: core.simulation.terrain().source.is_none(),
            view_radius_limit: Some(self.view_radius_limit),
            stats: core.stats_view(id),
            rules: core.rules(),
            lightning: core.simulation.storm().shown.clone(),
            game_time: core.simulation.time().calendar.game_time,
            weather: core.simulation.time().weather_view(),
            environment: core
                .simulation
                .time()
                .calendar
                .view(core.simulation.time().elapsed),
            version: VERSION,
            player: id,
            token,
            seed: core.simulation.seed(),
            seed_text: core.simulation.seed_text(),
            flat: core.simulation.flat(),
            survival: core.simulation.survival(),
            tick: core.tick(),
            elapsed: core.simulation.time().elapsed,
            you: core
                .player(id)
                .ok_or("Connected player is missing")?
                .network_view(core.tick(), true),
        })?;
        Ok(bytes + self.sync.sync_extensions(&mut self.io, core)?)
    }

    fn send_snapshot(
        &mut self,
        snapshot: &ServerMessage,
    ) -> Result<Option<(Vec3, IVec2, usize)>, String> {
        let ServerMessage::Snapshot { you, .. } = snapshot else {
            return Err("Connected player is missing".into());
        };
        let position = Vec3::from_array(you.position);
        let center = key(position.floor().as_ivec3());
        let Some(bytes) = self.io.send_replaceable_counted(snapshot)? else {
            return Ok(None);
        };
        // Receiving this snapshot can evict terrain even if backpressure stops
        // this tick before any terrain packets are sent.
        if self.last_center != Some(center) {
            self.retain_sent(center);
            self.last_center = Some(center);
        }
        Ok(Some((position, center, bytes)))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TerrainPass {
    Edits,
    Entry,
    Far,
}

// Share prepared payloads and the preparation time limit across all views in a tick.
#[derive(Default)]
struct TerrainBatch {
    sky_ready: bool,
    prep_elapsed: Duration,
    observed: Vec<IVec2>,
}

impl TerrainBatch {
    fn chunk(
        &mut self,
        core: &mut Core,
        k: IVec2,
        peer: &mut Peer,
        near: bool,
    ) -> Option<ServerMessage> {
        let missing = !core.simulation.terrain().chunks.contains_key(&k);
        if missing && self.prep_elapsed >= Duration::from_millis(4) {
            return None;
        }
        let started = missing.then(Instant::now);
        core.simulation.terrain_mut().ensure(k);
        let revision = core
            .simulation
            .chunk_revisions()
            .get(&k)
            .copied()
            .unwrap_or(0);
        let chunk = core
            .simulation
            .terrain()
            .subscription(k, peer.band.clone(), near);
        if peer.hidden.get(&k).map_or(&[][..], Vec::as_slice) != chunk.hidden {
            peer.known_lights.remove(&k);
        }
        if chunk.hidden.is_empty() {
            peer.hidden.remove(&k);
        } else {
            peer.hidden.insert(k, chunk.hidden.clone());
        }
        let key = k.to_array();
        let message = if peer.io.supports_local_share() {
            ServerMessage::LocalChunk {
                key,
                revision,
                chunk,
            }
        } else {
            ServerMessage::Chunk(ChunkData {
                key,
                revision,
                data: sc_world::terrain_wire::encode_chunk(&chunk),
            })
        };
        if let Some(started) = started {
            self.prep_elapsed = if cfg!(all(target_arch = "wasm32", feature = "web-preview")) {
                Duration::MAX
            } else {
                self.prep_elapsed + started.elapsed()
            };
        }
        if let Some(error) = &core.simulation.terrain().storage_error {
            core.simulation_error = Some(error.clone());
            return None;
        }
        Some(message)
    }

    fn stream(
        &mut self,
        core: &mut Core,
        peer: &mut Peer,
        i: usize,
        center: IVec2,
        pass: TerrainPass,
        egress: &mut EgressBudget,
    ) -> Result<(), String> {
        if core.simulation_error.is_some() {
            return Ok(());
        }
        let local = peer.io.supports_local_share();
        let tcp = matches!(peer.io, ServerIo::Tcp(_));
        let view_offsets = peer.view_offsets.clone();
        let offsets = &view_offsets;
        let near = offsets.partition_point(|&p| in_entry(p));
        let offsets = match pass {
            TerrainPass::Entry if !tcp => &offsets[..],
            _ if !tcp => return Ok(()),
            TerrainPass::Edits | TerrainPass::Entry => &offsets[..near],
            TerrainPass::Far => &offsets[near..],
        };
        for light in [peer.prefer_light, !peer.prefer_light] {
            if light && (!self.sky_ready || pass == TerrainPass::Edits) {
                continue;
            }
            let mut remaining = if local { 8 } else { 1 };
            for &offset in offsets {
                let k = center + offset;
                let revision = core
                    .simulation
                    .chunk_revisions()
                    .get(&k)
                    .copied()
                    .unwrap_or(0);
                let known = peer.known.get(&k).copied();
                let bytes = if light {
                    if known != Some(revision) {
                        continue;
                    }
                    let Some(c) = core.simulation.lighting().chunks.get(&k.to_array()) else {
                        continue;
                    };
                    let previous = peer.known_lights.get(&k).copied();
                    if previous == Some((c.revision, revision))
                        || !core.lighting_chunk_ready(k.to_array())
                    {
                        continue;
                    }
                    if tcp && !peer.sync.admit_terrain(egress) {
                        return Ok(());
                    }
                    let bytes = if local {
                        peer.io.send_counted(&ServerMessage::LocalLight {
                            key: k.to_array(),
                            revision: c.revision,
                            terrain_revision: revision,
                            light: c.light.slice(
                                peer.band.clone(),
                                peer.hidden.get(&k).map_or(&[], Vec::as_slice),
                            ),
                        })?
                    } else if previous.is_some_and(|(rev, _)| rev == c.revision) {
                        peer.io.send_counted(&ServerMessage::LightReuse {
                            key: k.to_array(),
                            revision: c.revision,
                            terrain_revision: revision,
                        })?
                    } else {
                        let light = c.light.slice(
                            peer.band.clone(),
                            peer.hidden.get(&k).map_or(&[], Vec::as_slice),
                        );
                        peer.io.send_counted(&ServerMessage::ChunkLight(
                            sc_world::lighting_wire::Packet {
                                key: k.to_array(),
                                revision: c.revision,
                                terrain_revision: revision,
                                data: sc_world::terrain_wire::encode_light(&light),
                            },
                        ))?
                    };
                    peer.known_lights.insert(k, (c.revision, revision));
                    bytes
                } else {
                    if known == Some(revision) || (pass == TerrainPass::Edits && known.is_none()) {
                        continue;
                    }
                    let delta = known
                        .filter(|_| !local && !peer.hidden.contains_key(&k))
                        .and_then(|base_revision| {
                            let edits = core.chunk_delta(k, base_revision, revision)?;
                            // An out-of-band edit can revoke a previously complete snapshot.
                            if edits
                                .iter()
                                .any(|&(idx, _)| !peer.band.contains(&((idx >> 12) as u16)))
                            {
                                return None;
                            }
                            Some(ServerMessage::ChunkDelta {
                                key: k.to_array(),
                                base_revision,
                                revision,
                                edits,
                            })
                        });
                    if pass == TerrainPass::Edits && delta.is_none() {
                        continue;
                    }
                    if tcp && !peer.sync.admit_terrain(egress) {
                        return Ok(());
                    }
                    let Some(message) = delta
                        .or_else(|| self.chunk(core, k, peer, offset.abs().max_element() <= 2))
                    else {
                        if core.simulation_error.is_some() {
                            return Ok(());
                        }
                        continue;
                    };
                    let bytes = peer.io.send_counted(&message)?;
                    peer.recheck_neighbors(core.simulation.terrain(), k);
                    self.observed.push(k);
                    peer.known.insert(k, revision);
                    bytes
                };
                if tcp {
                    egress.charge_terrain(i, &mut peer.sync, bytes);
                } else {
                    peer.sync.streaming = true;
                }
                if !local {
                    peer.prefer_light = !light;
                }
                remaining -= 1;
                if peer.io.terrain_backlogged() {
                    return Ok(());
                }
                if remaining == 0 {
                    break;
                }
            }
        }
        Ok(())
    }
}

#[derive(Resource)]
pub struct Runtime {
    world_resets: u32,
    shared_map: HashMap<[i32; 2], SharedMapChunk>,
    pub core: Core,
    listener: Option<TcpListener>,
    peers: Vec<Peer>,
    egress: EgressBudget,
    horizon: horizon::Cache,
    stop: Arc<AtomicBool>,
    ticks_left: Option<u64>,
    pub error: Option<String>,
    _world_lock: Option<WorldLock>,
    #[cfg(not(target_arch = "wasm32"))]
    management_key: Option<Arc<crate::server_management::ServerKey>>,
    #[cfg(not(target_arch = "wasm32"))]
    admin: Option<crate::server_management::AdminPassword>,
    #[cfg(not(target_arch = "wasm32"))]
    join_failures: HashMap<std::net::IpAddr, Instant>,
    #[cfg(not(target_arch = "wasm32"))]
    world_deleted: bool,
    #[cfg(not(target_arch = "wasm32"))]
    lan: Option<crate::lan::Advertiser>,
}
/// A single lease covers loading, administration and the running ServerApp.
/// Passing it into Runtime avoids releasing/reacquiring the lock at handoff.
pub use sc_core::save::WorldLock;
impl Runtime {
    pub fn attach_local(&mut self) -> ClientIo {
        let (server, client) = local_pair();
        self.peers.push(Peer::new(server));
        client
    }
    pub fn new(
        core: Core,
        bind: Option<SocketAddr>,
        stop: Arc<AtomicBool>,
        ticks: Option<u64>,
    ) -> Result<Self, String> {
        let world_lock = WorldLock::acquire(&core.storage.save)?;
        Self::with_lock(core, bind, stop, ticks, world_lock)
    }
    pub fn with_lock(
        mut core: Core,
        bind: Option<SocketAddr>,
        stop: Arc<AtomicBool>,
        ticks: Option<u64>,
        world_lock: WorldLock,
    ) -> Result<Self, String> {
        let parent = core
            .storage
            .save
            .parent()
            .ok_or("Missing save directory")?
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if parent.join(core.storage.save.file_name().ok_or("Missing save name")?) != world_lock.path
        {
            return Err("World lock does not belong to this save".into());
        }
        core.ensure_adventure_snapshot()?;
        let listener = bind
            .map(TcpListener::bind)
            .transpose()
            .map_err(|e| e.to_string())?;
        if let Some(l) = &listener {
            l.set_nonblocking(true).map_err(|e| e.to_string())?;
            eprintln!(
                "Authoritative server listening on {} (protocol {VERSION}, {HZ} Hz)",
                l.local_addr().map_err(|e| e.to_string())?
            );
        }
        Ok(Self::new_runtime(
            core,
            listener,
            stop,
            ticks,
            Some(world_lock),
        ))
    }
    fn new_runtime(
        core: Core,
        listener: Option<TcpListener>,
        stop: Arc<AtomicBool>,
        ticks: Option<u64>,
        world_lock: Option<WorldLock>,
    ) -> Self {
        Self {
            world_resets: 0,
            shared_map: HashMap::new(),
            core,
            listener,
            peers: Vec::new(),
            egress: EgressBudget::from_env(),
            horizon: horizon::Cache::default(),
            stop,
            ticks_left: ticks,
            error: None,
            _world_lock: world_lock,
            #[cfg(not(target_arch = "wasm32"))]
            management_key: None,
            #[cfg(not(target_arch = "wasm32"))]
            admin: None,
            #[cfg(not(target_arch = "wasm32"))]
            join_failures: HashMap::new(),
            #[cfg(not(target_arch = "wasm32"))]
            world_deleted: false,
            #[cfg(not(target_arch = "wasm32"))]
            lan: None,
        }
    }
    #[cfg(target_arch = "wasm32")]
    pub fn browser(
        core: Core,
        profile: Option<(String, bool, String, Option<String>)>,
    ) -> Result<(Self, ClientIo), String> {
        let fallback_resume = core
            .local_owner
            .and_then(|id| core.player(id))
            .map(|a| a.token.clone());
        let mut runtime = Self::new_runtime(core, None, Arc::default(), None, None);
        let mut io = runtime.attach_local();
        let (name, female, skin, resume) = match profile {
            Some((name, female, skin, resume)) => (name, female, skin, resume.or(fallback_resume)),
            None => ("Player".into(), false, String::new(), fallback_resume),
        };
        io.send(&ClientMessage::Hello {
            capabilities: sc_world::extensions::capabilities(),
            version: VERSION,
            name,
            token: resume,
            update_name: false,
            female,
            skin,
            join_password: None,
        })?;
        runtime.poll_io();
        Ok((runtime, io))
    }
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    pub fn browser_save(&mut self, closing: bool) -> Result<String, String> {
        if closing {
            self.poll_io();
        }
        self.core.save()?;
        self.core.browser_snapshot()
    }
    pub fn adopt_listener(&mut self, listener: TcpListener) {
        self.listener = Some(listener);
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn enable_management(
        &mut self,
        key: Arc<crate::server_management::ServerKey>,
        admin: crate::server_management::AdminPassword,
    ) {
        self.enable_server_key(key);
        self.admin = Some(admin);
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn enable_server_key(&mut self, key: Arc<crate::server_management::ServerKey>) {
        self.management_key = Some(key);
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn enable_lan(&mut self) {
        self.lan = self
            .address()
            .and_then(|addr| crate::lan::Advertiser::open(addr.port()));
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn take_deleted_listener(&mut self) -> Option<TcpListener> {
        if self.world_deleted {
            self.listener.take()
        } else {
            None
        }
    }
    pub fn address(&self) -> Option<SocketAddr> {
        self.listener.as_ref().and_then(|l| l.local_addr().ok())
    }
    /// Echo probes as soon as they arrive and leave gameplay commands ordered by the fixed tick.
    pub fn poll_transport(&mut self) {
        for peer in &mut self.peers {
            if peer.id.is_none()
                || peer.transport_failed
                || peer.transport_packets >= 256
                || peer.inbox.last().is_some_and(|m| !ordered_command(m))
            {
                continue;
            }
            let Ok(messages) = peer.io.receive() else {
                peer.transport_failed = true;
                continue;
            };
            peer.transport_packets += messages.len();
            if !messages.is_empty() {
                peer.last = Instant::now();
            }
            for message in messages {
                match message {
                    ClientMessage::Ping { nonce } => {
                        if peer.io.send_replaceable(&ServerMessage::Pong { nonce }).is_err() {
                            peer.transport_failed = true;
                            break;
                        }
                    }
                    command if ordered_command(&command) => peer.inbox.push(command),
                    terminal => {
                        peer.inbox.push(terminal);
                        break;
                    }
                }
            }
        }
    }

    fn local_output_blocked(&self) -> bool {
        // Only the current producer turn may spill. Wait for the local reader
        // before running more commands or ticking the world.
        self.peers.iter().any(|peer| {
            matches!(&peer.io, ServerIo::Local { overflow, .. }
                if Arc::strong_count(overflow) > 1 && overflow.lock().is_ok_and(|p| !p.is_empty()))
        })
    }

    /// Poll ordered transport commands without advancing the simulation clock.
    pub fn poll_io(&mut self) {
        if !self.local_output_blocked() {
            self.poll_commands();
        }
    }

    fn poll_commands(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(lan) = &mut self.lan {
            lan.tick(&self.core);
        }
        if let Some(listener) = &self.listener {
            // Leave room for handshakes, status queries and administration even when full.
            let peer_limit = self.core.simulation.connected().len() + 32;
            for _ in 0..16 {
                match listener.accept() {
                    Ok((s, addr)) if self.peers.len() < peer_limit => {
                        if let Ok(w) = Wire::new(s) {
                            let mut peer = Peer::new(ServerIo::Tcp(w));
                            #[cfg(not(target_arch = "wasm32"))]
                            {
                                peer.remote_ip = Some(addr.ip());
                            }
                            self.peers.push(peer);
                        }
                    }
                    Ok(_) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(e) => {
                        self.error = Some(e.to_string());
                        break;
                    }
                }
            }
        }
        let mut dead = Vec::new();
        let mut goodbyes = Vec::new();
        let mut commands = Vec::new();
        let mut shared_changed = Vec::new();
        for i in 0..self.peers.len() {
            if dead.contains(&i) {
                continue;
            }
            let peer = &mut self.peers[i];
            let mut messages = std::mem::take(&mut peer.inbox);
            let transport_packets = std::mem::take(&mut peer.transport_packets);
            if !peer.transport_failed
                && transport_packets < 256
                && messages.last().is_none_or(ordered_command)
            {
                match peer.io.receive() {
                    Ok(m) => messages.extend(m),
                    Err(_) => peer.transport_failed = true,
                }
            }
            if messages.is_empty() {
                if peer.transport_failed {
                    if matches!(peer.io, ServerIo::Tcp(_)) {
                        eprintln!("TCP peer disconnected: transport receive/echo error");
                    }
                    dead.push(i);
                    continue;
                }
                if matches!(peer.io, ServerIo::Tcp(_))
                    && ((peer.id.is_none() && peer.born.elapsed() > Duration::from_secs(5))
                        || peer.last.elapsed()
                            > Duration::from_secs(if peer.ready { 30 } else { 60 }))
                {
                    eprintln!(
                        "TCP peer disconnected: inactivity timeout ({}s)",
                        peer.last.elapsed().as_secs()
                    );
                    dead.push(i);
                    continue;
                }
            } else {
                peer.last = Instant::now();
            }
            for m in messages {
                let peer = &mut self.peers[i];
                match m {
                    #[cfg(not(target_arch = "wasm32"))]
                    ClientMessage::InspectServer { version } if peer.id.is_none() => {
                        if version != VERSION {
                            let _ = peer.io.send(&ServerMessage::ServerInfo(
                                crate::server_management::Status::new(None, None),
                            ));
                            dead.push(i);
                            break;
                        }
                        peer.management_challenge = self
                            .management_key
                            .as_ref()
                            .and_then(|key| key.challenge().ok());
                        let status = crate::server_management::Status::new(
                            Some(self.core.online_info(self.admin.is_some())),
                            peer.management_challenge.clone(),
                        );
                        if peer.io.send(&ServerMessage::ServerInfo(status)).is_err() {
                            dead.push(i);
                            break;
                        }
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    ClientMessage::FetchMod { id, content_hash } if peer.id.is_none() => {
                        let reply = if let Some(found) = self.core.active_mods.iter().find(|m| {
                            m.manifest.id == id && m.content_hash == content_hash
                        }) {
                            ServerMessage::ModBundle {
                                id,
                                content_hash,
                                data: sc_world::mods::encode_base64(&found.client_bundle),
                            }
                        } else {
                            ServerMessage::Error("Requested mod bundle is unavailable".into())
                        };
                        let failed = matches!(reply, ServerMessage::Error(_));
                        if peer.io.send(&reply).is_err() || failed {
                            dead.push(i);
                            break;
                        }
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    ClientMessage::ManageServer { ciphertext } if peer.id.is_none() => {
                        let challenge = peer.management_challenge.take();
                        let result = self.manage(challenge, &ciphertext);
                        use crate::server_management::ManagementReply;
                        let reset_peers = matches!(
                            result,
                            Ok(ManagementReply::Updated | ManagementReply::Deleted)
                        );
                        let _ = self.peers[i]
                            .io
                            .send(&ServerMessage::ManagementResult(result));
                        dead.push(i);
                        if reset_peers {
                            self.peers.clear();
                            return;
                        }
                        break;
                    }
                    ClientMessage::Hello {
                        version,
                        capabilities,
                        name,
                        token,
                        update_name,
                        female,
                        skin,
                        join_password,
                    } if peer.id.is_none() => {
                        if let Err(reason) = self.core.check_client(version, &capabilities) {
                            let _ = peer.io.send(&ServerMessage::Error(reason.into()));
                            dead.push(i);
                            break;
                        }
                        #[cfg(not(target_arch = "wasm32"))]
                        if matches!(peer.io, ServerIo::Tcp(_)) {
                            let challenge = peer.management_challenge.take();
                            let remote_ip = peer.remote_ip;
                            if let Err(reason) = self.authorize_join(
                                remote_ip,
                                challenge,
                                join_password.as_deref(),
                            ) {
                                let _ = self.peers[i].io.send(&ServerMessage::Error(reason));
                                dead.push(i);
                                break;
                            }
                        }
                        #[cfg(target_arch = "wasm32")]
                        let _ = join_password;
                        if crate::server_connection::valid_name(&name)
                            && matches!(self.peers[i].io, ServerIo::Tcp(_))
                            && let Some(token) = token.as_deref()
                            && let Some(old) = self.stale_peer_for(token, &dead, &goodbyes)
                        {
                            if let Some(id) = self.peers[old].id.take() {
                                self.core.disconnect(id);
                            }
                            dead.push(old);
                        }
                        let peer = &mut self.peers[i];
                        match peer.welcome(&mut self.core, self.world_resets, (name, female, skin), token, update_name) {
                            Ok(bytes) => self.egress.charge(bytes),
                            Err(reason) => {
                                let _ = peer.io.send(&ServerMessage::Error(reason));
                                dead.push(i);
                                break;
                            }
                        }
                    }
                    ClientMessage::Ping { nonce } if peer.id.is_some() => {
                        if peer.io.send_replaceable(&ServerMessage::Pong { nonce }).is_err() {
                            dead.push(i);
                        }
                    }
                    ClientMessage::HorizonRequest { requests, cancel } => {
                        if let Some(center) = peer.last_center
                            && peer.id.is_some()
                        {
                            peer.horizon.request(
                                center,
                                self.horizon.limit,
                                requests,
                                cancel,
                                Instant::now(),
                            );
                        }
                    }
                    ClientMessage::ViewRadius { chunks } => {
                        if let Some(player) = peer.id.and_then(|id| self.core.player(id)) {
                            let position = Vec3::from_array(player.view.position);
                            peer.set_view_radius(key(position.floor().as_ivec3()), chunks);
                        }
                    }
                    ClientMessage::ShareMapChunks(resets, chunks) => {
                        if resets == self.world_resets && peer.id.is_some() && self.core.rules().share_map && chunks.len() <= 8
                            && peer.shared_upload.is_none_or(|t| t.elapsed() >= Duration::from_secs(2))
                            && chunks.iter().all(|c| c.columns.len() == 256 && c.columns.iter().flatten().all(|s| s.cover <= 1 && s.height < sc_core::WORLD_HEIGHT as u16 && s.light.is_none_or(|v| v <= 15)))
                        {
                            peer.shared_upload = Some(Instant::now());
                            for chunk in chunks {
                                if self.shared_map.len() < 4096 || self.shared_map.contains_key(&chunk.key) {
                                    shared_changed.push(chunk.key);
                                    self.shared_map.insert(chunk.key, chunk);
                                }
                            }
                        }
                    }
                    ClientMessage::ResyncChunk { key: chunk_key } => {
                        let k = IVec2::from_array(chunk_key);
                        peer.hidden.remove(&k);
                        peer.known.remove(&k);
                        peer.known_lights.remove(&k);
                    }
                    ClientMessage::PauseStatistics { request, offset } => {
                        if let Some(message) = peer
                            .id
                            .and_then(|id| self.core.pause_statistics(id, request, offset))
                            && peer.io.send(&message).is_err()
                        {
                            dead.push(i);
                        }
                    }
                    ClientMessage::Command {
                        sequence,
                        tick,
                        intent,
                    } => {
                        if let Some(id) = peer.id {
                            if matches!(intent, Intent::Input(_)) {
                                peer.ready = true;
                            }
                            commands.push((id, sequence, tick, intent, i));
                        } else {
                            dead.push(i);
                        }
                    }
                    ClientMessage::Goodbye => {
                        goodbyes.push(i);
                        break;
                    }
                    _ => {
                        dead.push(i);
                        break;
                    }
                }
            }
        }
        if self.core.rules().share_map {
            let players: Vec<_> = self.peers.iter().filter_map(|peer| {
                let id = peer.id?;
                let player = self.core.player(id)?;
                Some(SharedMapPlayer { id, x: player.view.position[0], z: player.view.position[2], skin: player.view.skin.to_string() })
            }).collect();
            for peer in &mut self.peers {
                for key in &shared_changed { peer.shared_sent.remove(key); }
                if peer.id.is_none() || peer.shared_update.elapsed() < Duration::from_secs(2) { continue; }
                peer.shared_update = Instant::now();
                let chunks: Vec<_> = self.shared_map.iter().filter(|(key, _)| !peer.shared_sent.contains(*key)).take(8).map(|(_, chunk)| chunk.clone()).collect();
                if !chunks.is_empty() && peer.io.send(&ServerMessage::SharedMapChunks(chunks.clone())).is_ok() {
                    peer.shared_sent.extend(chunks.iter().map(|chunk| chunk.key));
                }
                let _ = peer.io.send(&ServerMessage::SharedMapPlayers(players.clone()));
            }
        }
        commands.sort_by_key(|(id, seq, _, _, _)| (*id, *seq));
        for (id, sequence, tick, intent, i) in commands {
            if dead.contains(&i) {
                continue;
            }
            let is_input = matches!(intent, Intent::Input(_));
            let result = self.core.command(id, sequence, tick, intent);
            let peer = &mut self.peers[i];
            if is_input && result.is_ok() {
                if matches!(peer.io, ServerIo::Tcp(_))
                    && peer.last_center.is_some()
                    && !peer.sync.asleep
                    && tick <= peer.sync.snapshot_tick
                {
                    peer.sync.lag.observe(self.core.tick(), tick);
                }
            } else if result.as_ref().err().map(String::as_str) != Some("chat:rate_limit_silent") {
                peer.force_state_sync = true;
                let reply = ServerMessage::Result {
                    sequence,
                    accepted: result.is_ok(),
                    reason: result.err().unwrap_or_default(),
                };
                match peer.io.send_counted(&reply) {
                    Ok(bytes) => self.egress.charge(bytes),
                    Err(_) => dead.push(i),
                }
            }
        }
        dead.extend(goodbyes);
        dead.sort_unstable();
        dead.dedup();
        dead.sort_unstable();
        for i in dead.into_iter().rev() {
            if let Some(id) = self.peers[i].id {
                self.core.disconnect(id);
            }
            self.peers.remove(i);
        }
    }

    fn stale_peer_for(&self, token: &str, dead: &[usize], goodbyes: &[usize]) -> Option<usize> {
        self.peers.iter().enumerate().find_map(|(index, peer)| {
            if !matches!(peer.io, ServerIo::Tcp(_))
                || (!dead.contains(&index)
                    && !goodbyes.contains(&index)
                    && peer.last.elapsed() < Duration::from_secs(3))
            {
                return None;
            }
            self.core
                .player(peer.id?)
                .is_some_and(|player| player.token == token)
                .then_some(index)
        })
    }
    pub fn cycle(&mut self) {
        if self.local_output_blocked() {
            return;
        }
        if self.core.tick().is_multiple_of(FEEDBACK_TICKS) {
            let ceiling = self.egress.ceiling;
            self.egress.adjust(self.peers.iter_mut().filter_map(|p| {
                let feedback = p
                    .sync
                    .lag
                    .finish_window()
                    .filter(|&slow| slow || !p.io.terrain_backlogged());
                p.sync.bulk.adjust(feedback, ceiling);
                feedback
            }));
        }
        let elapsed = self.egress.refill(Instant::now());
        self.poll_commands();
        #[cfg(not(target_arch = "wasm32"))]
        if self.world_deleted {
            return;
        }
        if self.core.simulation.restart_requested() {
            match self.core.restart_adventure() {
                Ok(()) => {
                    self.world_resets = self.world_resets.wrapping_add(1);
                    self.horizon.reset_world();
                    self.shared_map.clear();
                    let mut reset_dead = Vec::new();
                    for (i, peer) in self.peers.iter_mut().enumerate() {
                        peer.shared_sent.clear();
                        peer.shared_upload = None;
                        if peer.id.is_none() {
                            continue;
                        }
                        peer.hidden.clear();
                        peer.known.clear();
                        peer.known_lights.clear();
                        peer.last_center = None;
                        peer.horizon = Default::default();
                        peer.known_moving = None;
                        peer.sync = StateSync::default();
                        peer.force_state_sync = true;
                        if peer
                            .io
                            .send(&ServerMessage::WorldReset {
                                resets: self.world_resets,
                                tick: self.core.tick(),
                            })
                            .is_err()
                        {
                            reset_dead.push(i);
                        }
                    }
                    for i in reset_dead.into_iter().rev() {
                        if let Some(id) = self.peers[i].id {
                            self.core.disconnect(id);
                        }
                        self.peers.remove(i);
                    }
                }
                Err(reason) => {
                    for peer in &mut self.peers {
                        if peer.id.is_some() {
                            let _ = peer.io.send(&ServerMessage::Error(reason.clone()));
                        }
                    }
                }
            }
        }
        self.core.simulation.set_terrain_views(
            self.peers
                .iter()
                .filter_map(|peer| peer.id.map(|id| (id, peer.view_radius))),
        );
        self.core.step();
        self.poll_transport();
        if let Some(error) = &self.core.simulation_error {
            self.error = Some(error.clone());
            self.stop.store(true, Ordering::Release);
            for peer in &mut self.peers {
                let _ = peer.io.send(&ServerMessage::Error(error.clone()));
            }
            return;
        }
        let tick = self.core.tick();
        let events = self.core.simulation.drain_outbox();
        let world_state = self.core.world_state();
        if let ServerMessage::WorldState { rules, .. } = &world_state {
            self.configure_horizon(rules.live_terrain);
        }
        let world_state_encoded = serde_json::to_vec(&world_state).ok();
        let lightning_shown = self.core.simulation.storm().shown.is_some();
        let mut dead = Vec::new();
        let count = self.peers.len();
        let mut ready = Vec::with_capacity(count);

        let start = tick as usize % count.max(1);
        for i in (start..count).chain(0..start) {
            let peer = &mut self.peers[i];
            let Some(id) = peer.id else { continue };
            if !peer.ready {
                continue;
            }
            let sent = (|| -> Result<(), String> {
                let peer_events = events.iter().filter(|(target, _)| *target == id);
                if peer_events.clone().any(|(_, m)| {
                    matches!(
                        m,
                        ServerMessage::OpenBench(_)
                            | ServerMessage::OpenFurnace(_)
                            | ServerMessage::OpenChest(_)
                    )
                }) {
                    peer.sync.container = None;
                }
                let critical_bytes = send_events(
                    &mut peer.io,
                    peer_events
                        .filter(|(_, m)| !is_cosmetic_event(m))
                        .map(|(_, m)| m),
                )?;
                self.egress.charge(critical_bytes);
                let Some(player) = self.core.player(id) else {
                    return Err("Connected player is missing".into());
                };
                let position = Vec3::from_array(player.view.position);
                let center = key(position.floor().as_ivec3());
                let urgent_status = player.view.sleep.as_ref().is_some_and(|s| {
                    s.sleeping
                        || s.factor > 0.
                        || s.blackout > 0.
                        || s.floating.is_some()
                        || s.message.is_some()
                }) || player
                    .view
                    .sickness
                    .as_ref()
                    .is_some_and(|s| s.look_order.is_some())
                    || self.core.stats_view(id).is_some();
                if let Some(inv) = self.core.player_inventory(id) {
                    let bytes =
                        StateSync::send_if_changed(&mut peer.io, &mut peer.sync.inventory, &inv)?;
                    self.egress.charge(bytes);
                }
                if let Some(container) = self.core.container_state(id) {
                    let bytes = StateSync::send_if_changed(
                        &mut peer.io,
                        &mut peer.sync.container,
                        &container,
                    )?;
                    self.egress.charge(bytes);
                }
                let asleep = player.view.health > 0.
                    && player
                        .view
                        .sleep
                        .as_ref()
                        .is_some_and(|s| s.sleeping && s.factor >= 1.);
                let hurt = player.life.as_ref().is_some_and(|life| life.change < 0.);
                let local = peer.io.supports_local_share();
                let force_sync = peer.force_state_sync || asleep != peer.sync.asleep || hurt;
                let send_status = force_sync
                    || peer.sync.status.is_none()
                    || tick.saturating_sub(peer.sync.status_tick) >= if asleep { 6 } else { 15 }
                    || (!asleep && (local || urgent_status || peer.sync.urgent_status));
                if send_status && let Some(status) = self.core.player_status(id) {
                    let bytes =
                        StateSync::send_if_changed(&mut peer.io, &mut peer.sync.status, &status)?;
                    self.egress.charge(bytes);
                    peer.sync.status_tick = tick;
                    peer.sync.urgent_status = urgent_status;
                }
                let send_world = force_sync
                    || peer.sync.world.is_none()
                    || tick.saturating_sub(peer.sync.world_tick) >= 15
                    || (!asleep && (local || lightning_shown != peer.sync.lightning_shown));
                if send_world && let Some(encoded) = &world_state_encoded {
                    let bytes = StateSync::send_encoded(
                        &mut peer.io,
                        &mut peer.sync.world,
                        encoded,
                        &world_state,
                    )?;
                    self.egress.charge(bytes);
                    peer.sync.world_tick = tick;
                    peer.sync.lightning_shown = lightning_shown;
                }
                self.egress
                    .charge(peer.sync.sync_extensions(&mut peer.io, &self.core)?);
                if asleep {
                    peer.sync.lag = SnapshotLag::default();
                }
                peer.sync.asleep = asleep;
                peer.force_state_sync = false;
                if peer.io.backlogged() {
                    return Ok(());
                }
                if force_sync
                    || peer.last_center != Some(center)
                    || peer.sync.snapshot_due(tick, id)
                {
                    let Some((_, _, bytes)) = peer.send_snapshot(&self.core.snapshot(id))? else {
                        return Ok(());
                    };
                    self.egress.charge(bytes);
                    peer.sync.snapshot_tick = tick;
                }
                if asleep || peer.io.backlogged() {
                    return Ok(());
                }
                let entities = self.core.world_entities(position);
                let entity_bytes =
                    StateSync::send_if_changed(&mut peer.io, &mut peer.sync.entities, &entities)?;
                self.egress.charge(entity_bytes);
                if local {
                    let bytes = peer.io.send_counted(&self.core.local_entities(position))?;
                    self.egress.charge(bytes);
                } else {
                    let pickables = self.core.nearby_pickables(position);
                    let projectiles = self.core.nearby_projectiles(position);
                    let delta_bytes = peer.sync.entity_wire.send(
                        &pickables,
                        &projectiles,
                        tick,
                        self.egress.entity_budget(),
                        |data| peer.io.send_counted(&ServerMessage::EntityDelta(data)),
                    )?;
                    self.egress.charge(delta_bytes);
                }
                if !peer.io.backlogged() {
                    let creature_bytes = peer.sync.sync_creatures(
                        &mut peer.io,
                        self.core.nearby_creatures(position),
                        tick,
                        local,
                    )?;
                    self.egress.charge(creature_bytes);
                }
                if peer.io.backlogged() {
                    return Ok(());
                }
                if peer.known_moving != Some(self.core.simulation.moving_state().revision) {
                    let near = |set: &sc_world::moving_blocks::Set| {
                        position.distance_squared(Vec3::from_array(set.position)) <= 128. * 128.
                    };
                    let bytes = peer.io.send_counted(&ServerMessage::MovingBlocks {
                        tick,
                        active: self
                            .core
                            .simulation
                            .moving_active()
                            .filter(|s| near(s))
                            .cloned()
                            .collect(),
                        settled: self
                            .core
                            .simulation
                            .moving_retired()
                            .map(|(_, s)| s)
                            .filter(|s| near(s))
                            .cloned()
                            .collect(),
                    })?;
                    self.egress.charge(bytes);
                    peer.known_moving = Some(self.core.simulation.moving_state().revision);
                }
                peer.update_band(center, position.y);
                ready.push((i, id, center));
                Ok(())
            })();
            if let Err(reason) = sent {
                if matches!(peer.io, ServerIo::Tcp(_)) {
                    eprintln!("TCP peer disconnected: {reason}");
                }
                dead.push(i);
            }
        }

        for &(i, _, _) in &ready {
            let sync = &mut self.peers[i].sync;
            sync.streaming = false;
            sync.bulk.refill(elapsed);
        }

        let mut batch = TerrainBatch {
            sky_ready: self.core.lighting_sky_ready(),
            ..Default::default()
        };
        ready.sort_unstable_by_key(|&(i, _, _)| self.egress.terrain_order(i, count));
        for pass in [TerrainPass::Edits, TerrainPass::Entry, TerrainPass::Far] {
            for &(i, _, center) in &ready {
                let peer = &mut self.peers[i];
                if peer.sync.streaming
                    || dead.contains(&i)
                    || (pass != TerrainPass::Edits && peer.sync.lag.pressure > 0)
                    || peer.io.terrain_backlogged()
                {
                    continue;
                }
                if let Err(reason) =
                    batch.stream(&mut self.core, peer, i, center, pass, &mut self.egress)
                {
                    eprintln!("Terrain send failed: {reason}");
                    dead.push(i);
                }
            }
        }
        for &(i, id, _) in &ready {
            let peer = &mut self.peers[i];
            if dead.contains(&i) || peer.sync.lag.pressure > 0 {
                continue;
            }
            let cosmetic = events
                .iter()
                .filter(|(target, m)| *target == id && is_cosmetic_event(m))
                .map(|(_, m)| m);
            let sent = if peer.io.supports_local_share() {
                send_events(&mut peer.io, cosmetic).map(|_| ())
            } else {
                send_cosmetic_events(&mut peer.io, &mut self.egress, cosmetic)
            };
            if let Err(reason) = sent {
                eprintln!("Effect send failed: {reason}");
                dead.push(i);
            }
        }
        self.stream_horizon(&mut ready, &mut dead, batch.observed);
        dead.sort_unstable();
        for i in dead.into_iter().rev() {
            if let Some(id) = self.peers[i].id {
                self.core.disconnect(id);
            }
            self.peers.remove(i);
        }
        if self.core.simulation.save_requested() || self.core.tick().is_multiple_of(450) {
            self.poll_transport();
            match self.core.save() {
                Ok(()) => {
                    self.core.simulation.acknowledge_save();
                    for p in &mut self.peers {
                        if p.id.is_some() {
                            let _ = p.io.send(&ServerMessage::Saved {
                                tick: self.core.tick(),
                            });
                        }
                    }
                }
                Err(e) => {
                    eprintln!("Authoritative save failed: {e}");
                    for p in &mut self.peers {
                        if p.id.is_some() {
                            let _ = p
                                .io
                                .send(&ServerMessage::Error(format!("Server save failed: {e}")));
                        }
                    }
                    self.error = Some(e);
                }
            }
        }
        if let Some(left) = &mut self.ticks_left {
            *left = left.saturating_sub(1);
            if *left == 0 {
                self.stop.store(true, Ordering::Release);
            }
        }
    }

    pub fn finish(&mut self) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        if self.world_deleted {
            return Ok(());
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.horizon.finish(&self.core);
        self.core.save()?;
        self.error.clone().map_or(Ok(()), Err)
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Runtime {
    fn manage(
        &mut self,
        challenge: Option<crate::server_management::Challenge>,
        ciphertext: &[u8],
    ) -> Result<crate::server_management::ManagementReply, String> {
        use crate::server_management::{Action, ManagementReply};
        let key = self
            .management_key
            .as_ref()
            .ok_or("ui-server-management-unavailable")?;
        let action = key.open_request(challenge, ciphertext)?;
        let online = self
            .core
            .online
            .as_ref()
            .ok_or("ui-server-management-unavailable")?;
        match action {
            Action::InspectCharacter { world, token } => {
                online.check(world)?;
                Ok(ManagementReply::Character(self.core.character(&token)))
            }
            Action::DeleteCharacter { world, token } => {
                online.check(world)?;
                self.core.delete_character(&token)?;
                Ok(ManagementReply::CharacterUpdated)
            }
            Action::EditCharacter {
                world,
                token,
                name,
                female,
                skin,
            } => {
                online.check(world)?;
                self.core.edit_character(&token, name, female, skin)?;
                Ok(ManagementReply::CharacterUpdated)
            }
            Action::Authenticate {
                world: Some(world),
                password,
            } => {
                online.check(world)?;
                self.authorize_management(&password)?;
                let info = self.core.online_info(true);
                Ok(ManagementReply::Authenticated(Box::new(
                    crate::server_management::Status::new(Some(info), None),
                )))
            }
            Action::ListCharacters {
                world,
                ref password,
            }
            | Action::DeleteSavedCharacter {
                world,
                ref password,
                ..
            } => {
                online.check(world)?;
                self.authorize_management(password)?;
                if let Action::DeleteSavedCharacter { id, .. } = action {
                    self.core.delete_character_by_id(id)?;
                }
                Ok(ManagementReply::Characters(self.core.characters()))
            }
            Action::Create { .. } | Action::Authenticate { world: None, .. } => {
                Err("ui-server-world-changed".into())
            }
            Action::Edit {
                world,
                mut rules,
                set_year,
                password,
                join_password,
            } => {
                online.check(world)?;
                self.authorize_management(&password)?;
                rules.check_continent(self.core.simulation.terrain().continent())?;
                self.core.save()?;
                let path = self.core.storage.save.clone();
                let lease = self._world_lock.as_ref().ok_or("World lease missing")?;
                let catalog = self.core.simulation.catalog().clone();
                let draft = sc_sim::authority::edit::read(&path, lease, &catalog)?;
                if !set_year {
                    rules.year = draft.rules.year;
                }
                sc_sim::authority::edit::apply(
                    &draft,
                    sc_sim::authority::edit::Edit::World(rules),
                    join_password.as_deref(),
                    lease,
                    &catalog,
                )?;
                let mut config = sc_sim::world_extensions::saved_config(&path)?;
                config.natural_spawning = self.core.simulation.natural_spawning();
                self.core = Core::open(config, catalog)?;
                self.horizon = horizon::Cache::default();
                Ok(ManagementReply::Updated)
            }
            Action::DeleteWorld { world, password } => {
                online.check(world)?;
                self.authorize_management(&password)?;
                self.core.save()?;
                let path = self.core.storage.save.clone();
                let parent = path.parent().ok_or("World directory missing")?;
                let metadata = std::fs::metadata(&path).map_err(|error| error.to_string())?;
                let entry = crate::world_library::Entry::from_save(
                    path.clone(),
                    metadata.modified().map_err(|error| error.to_string())?,
                    metadata.len(),
                    &std::fs::read(&path).map_err(|error| error.to_string())?,
                );
                self.horizon = horizon::Cache::default();
                drop(self._world_lock.take().ok_or("World lease missing")?);
                if let Err(error) = crate::world_delete::delete(parent, &entry) {
                    self._world_lock = WorldLock::acquire(&path).ok();
                    if !path.is_file() || self._world_lock.is_none() {
                        self.core.simulation_error = Some(error.clone());
                    }
                    return Err(error);
                }
                self.world_deleted = true;
                Ok(ManagementReply::Deleted)
            }
        }
    }

    fn authorize_management(&mut self, password: &str) -> Result<(), String> {
        self.admin
            .as_mut()
            .ok_or("ui-server-management-unavailable")?
            .authorize_management(password)
    }

    fn authorize_join(
        &mut self,
        remote_ip: Option<std::net::IpAddr>,
        challenge: Option<crate::server_management::Challenge>,
        ciphertext: Option<&[u8]>,
    ) -> Result<(), String> {
        let policy = self.core.join_policy();
        let decrypted = if matches!(
            policy,
            crate::server_management::JoinPolicy::PasswordRequired { .. }
        ) {
            if let Some(ip) = remote_ip
                && self
                    .join_failures
                    .get(&ip)
                    .is_some_and(|last| last.elapsed() < Duration::from_secs(1))
            {
                return Err("ui-server-management-retry".into());
            }
            match ciphertext {
                Some(bytes) => {
                    let key = self
                        .management_key
                        .as_ref()
                        .ok_or("ui-server-join-password-required")?;
                    Some(
                        key.open_join_password(challenge, bytes)
                            .map_err(|_| "ui-server-join-password-invalid")?,
                    )
                }
                None => None,
            }
        } else {
            None
        };
        if let Err(error) = policy.verify(decrypted.as_deref()) {
            if error == "ui-server-join-password-invalid"
                && let Some(ip) = remote_ip
            {
                self.join_failures
                    .retain(|_, last| last.elapsed() < Duration::from_secs(1));
                if self.join_failures.len() < 256 {
                    self.join_failures.insert(ip, Instant::now());
                }
            }
            return Err(error);
        }
        Ok(())
    }
}

#[derive(Resource)]
enum Driver {
    Runtime(Box<Runtime>),
    #[cfg(not(target_arch = "wasm32"))]
    Setup(Box<Service>),
}

impl Driver {
    fn stopped(&self) -> bool {
        match self {
            Self::Runtime(runtime) => runtime.stop.load(Ordering::Acquire),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Setup(service) => service.stopped(),
        }
    }

    fn cycle(&mut self) -> Result<(), String> {
        match self {
            Self::Runtime(runtime) => {
                runtime.cycle();
                Ok(())
            }
            #[cfg(not(target_arch = "wasm32"))]
            Self::Setup(service) => service.cycle(),
        }
    }

    fn finish(&mut self) -> Result<(), String> {
        match self {
            Self::Runtime(runtime) => runtime.finish(),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Setup(service) => service.finish(),
        }
    }
}

#[derive(Clone, Default, Resource)]
struct Shutdown {
    result: Arc<Mutex<Option<Result<(), String>>>>,
    error: Option<String>,
}

impl Shutdown {
    fn record(&self, result: Result<(), String>) {
        *self
            .result
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(result);
    }

    fn take(&self) -> Result<(), String> {
        self.result
            .lock()
            .map_err(|_| "Server shutdown report mutex was poisoned")?
            .take()
            .unwrap_or_else(|| Err("Server exited before shutdown".into()))
    }
}

fn update(
    mut driver: ResMut<Driver>,
    mut shutdown: ResMut<Shutdown>,
    mut exit: MessageWriter<AppExit>,
) {
    if driver.stopped() {
        exit.write(AppExit::Success);
        return;
    }
    if let Err(error) = driver.cycle() {
        shutdown.error = Some(error);
        exit.write(AppExit::error());
    }
}

fn save_on_exit(mut driver: ResMut<Driver>, mut exits: MessageReader<AppExit>, shutdown: Res<Shutdown>) {
    if exits.read().next().is_some() {
        shutdown.record(
            driver
                .finish()
                .and_then(|()| shutdown.error.clone().map_or(Ok(()), Err)),
        );
    }
}

fn poll_transport(mut driver: ResMut<Driver>) {
    if driver.stopped() {
        return;
    }
    match &mut *driver {
        Driver::Runtime(runtime) => runtime.poll_transport(),
        #[cfg(not(target_arch = "wasm32"))]
        Driver::Setup(service) => service.poll_transport(),
    }
}

pub fn run(runtime: Runtime, dedicated: bool) -> Result<(), String> {
    drive(Driver::Runtime(Box::new(runtime)), dedicated)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn run_setup(service: Service) -> Result<(), String> {
    drive(Driver::Setup(Box::new(service)), true)
}

fn drive(driver: Driver, dedicated: bool) -> Result<(), String> {
    let shutdown = Shutdown::default();
    let mobile_offline = cfg!(target_os = "android")
        && !dedicated
        && matches!(&driver, Driver::Runtime(runtime) if runtime.listener.is_none());
    let poll_interval = if mobile_offline {
        // Four polls per fixed tick are enough for the in-process transport.
        Duration::from_secs_f64(1. / (4. * HZ))
    } else {
        Duration::from_millis(1)
    };
    let mut app = App::new();
    app.add_plugins(MinimalPlugins.set(ScheduleRunnerPlugin::run_loop(poll_interval)))
        .insert_resource(Time::<Fixed>::from_hz(HZ))
        .insert_resource(driver)
        .insert_resource(shutdown.clone())
        .add_systems(FixedUpdate, update)
        .add_systems(Update, poll_transport)
        // The driver enters authority schedules that also need the compute pool.
        .edit_schedule(FixedUpdate, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        })
        .add_systems(Last, save_on_exit);
    if mobile_offline {
        app.edit_schedule(Update, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        })
        .edit_schedule(Last, |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        });
    }
    if dedicated {
        #[cfg(not(target_arch = "wasm32"))]
        app.add_plugins(bevy::app::TerminalCtrlCHandlerPlugin);
    }
    app.run();
    shutdown.take()
}

#[test]
fn shutdown_report_preserves_the_save_result_after_a_reporter_panics() {
    let shutdown = Shutdown::default();
    shutdown.record(Err("save failed".into()));
    assert_eq!(shutdown.take(), Err("save failed".into()));
    assert!(shutdown.take().unwrap_err().contains("before shutdown"));
    assert!(
        std::panic::catch_unwind(|| {
            let _guard = shutdown.result.lock().unwrap();
            panic!("injected reporter failure");
        })
        .is_err()
    );
    shutdown.record(Err("save failed after reporter panic".into()));
    assert!(shutdown.take().unwrap_err().contains("poisoned"));
    assert_eq!(
        shutdown.result.lock().unwrap_err().into_inner().as_ref(),
        Some(&Err("save failed after reporter panic".into()))
    );
}

pub enum ClientIo {
    Tcp(Wire),
    #[cfg(not(target_arch = "wasm32"))]
    TcpWorker(client_tcp::Connection),
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    Web(crate::web_socket::Socket),
    Local {
        tx: SyncSender<ClientMessage>,
        rx: Mutex<Receiver<ServerMessage>>,
        echo: EchoSlot,
        overflow: LocalOverflow,
        terrain_inflight: Arc<AtomicUsize>,
    },
}
impl ClientIo {
    pub fn is_local(&self) -> bool {
        match self {
            Self::Local { .. } => true,
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            Self::Web(socket) => socket.is_local(),
            _ => false,
        }
    }

    pub fn defer_terrain(&self, count: usize) {
        if let Self::Local {
            terrain_inflight, ..
        } = self
            && count > 0
        {
            terrain_inflight.fetch_add(count, Ordering::AcqRel);
        }
    }

    pub fn release_terrain(&self, count: usize) {
        if let Self::Local {
            terrain_inflight, ..
        } = self
            && count > 0
        {
            let _ = terrain_inflight.fetch_update(Ordering::AcqRel, Ordering::Acquire, |current| {
                Some(current.saturating_sub(count))
            });
        }
    }
    pub fn into_live(self) -> Result<Self, String> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Tcp(wire) => client_tcp::Connection::start(wire).map(Self::TcpWorker),
            io => Ok(io),
        }
    }

    pub fn take_echo(&mut self) -> Option<Echo> {
        match self {
            Self::Tcp(_) => None,
            #[cfg(not(target_arch = "wasm32"))]
            Self::TcpWorker(worker) => worker.take_echo(),
            Self::Local { echo, .. } => echo.lock().ok()?.take(),
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            Self::Web(socket) => socket.take_echo(),
        }
    }

    pub fn probe(&mut self, nonce: u32) -> Result<(), String> {
        #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
        if let Self::Web(socket) = self {
            return socket.probe(nonce);
        }
        self.send(&ClientMessage::Ping {
            nonce: u64::from(nonce),
        })
    }

    pub fn remote_address(&self) -> Option<SocketAddr> {
        match self {
            Self::Tcp(wire) => wire.peer_addr().ok(),
            #[cfg(not(target_arch = "wasm32"))]
            Self::TcpWorker(worker) => Some(worker.address()),
            Self::Local { .. } => None,
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            Self::Web(_) => None,
        }
    }

    pub fn traffic(&self) -> Option<Traffic> {
        match self {
            Self::Tcp(wire) => Some(wire.traffic()),
            #[cfg(not(target_arch = "wasm32"))]
            Self::TcpWorker(worker) => Some(worker.traffic()),
            Self::Local { .. } => None,
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            Self::Web(_) => None,
        }
    }
    pub fn connect(address: SocketAddr) -> Result<Self, String> {
        Self::connect_with_timeout(address, Duration::from_secs(5))
    }
    pub fn connect_with_timeout(address: SocketAddr, timeout: Duration) -> Result<Self, String> {
        let socket =
            TcpStream::connect_timeout(&address, timeout).map_err(|e| e.to_string())?;
        let mut wire = Wire::new(socket).map_err(|e| e.to_string())?;
        wire.allow_compressed_input();
        Ok(Self::Tcp(wire))
    }
    pub fn send(&mut self, m: &ClientMessage) -> Result<(), String> {
        match self {
            Self::Tcp(w) => w.send(m).map_err(|e| e.to_string()),
            #[cfg(not(target_arch = "wasm32"))]
            Self::TcpWorker(worker) => worker.send(m),
            Self::Local { tx, .. } => tx.try_send(m.clone()).map_err(|e| e.to_string()),
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            Self::Web(socket) => socket.send(m),
        }
    }
    pub fn receive(&mut self) -> Result<Vec<ServerMessage>, String> {
        match self {
            Self::Tcp(w) => w.receive_server().map_err(|e| e.to_string()),
            #[cfg(not(target_arch = "wasm32"))]
            Self::TcpWorker(worker) => worker.receive(),
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            Self::Web(socket) => socket.receive(),
            Self::Local {
                rx,
                overflow,
                terrain_inflight,
                ..
            } => {
                let rx = rx
                    .get_mut()
                    .map_err(|_| "Local transport receiver is poisoned".to_owned())?;
                let mut pending = overflow
                    .lock()
                    .map_err(|_| "Local transport overflow is poisoned".to_owned())?;
                let mut result = Vec::new();
                for _ in 0..256 {
                    match rx.try_recv() {
                        Ok(m) => result.push(m),
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected)
                            if result.is_empty() && pending.is_empty() =>
                        {
                            return Err("Server disconnected".into());
                        }
                        Err(TryRecvError::Disconnected) => break,
                    }
                }
                let from_overflow = pending.len().min(256 - result.len());
                result.extend(pending.drain(..from_overflow));
                let terrain_received = result.iter().filter(|m| is_terrain_message(m)).count();
                if terrain_received > 0 {
                    let _ = terrain_inflight.fetch_update(
                        Ordering::AcqRel,
                        Ordering::Acquire,
                        |current| Some(current.saturating_sub(terrain_received)),
                    );
                }
                Ok(result)
            }
        }
    }
}
fn local_pair() -> (ServerIo, ClientIo) {
    let (c_tx, s_rx) = mpsc::sync_channel(256);
    let (s_tx, c_rx) = mpsc::sync_channel(256);
    let echo = EchoSlot::default();
    let overflow = LocalOverflow::default();
    let terrain_inflight = Arc::new(AtomicUsize::new(0));
    (
        ServerIo::Local {
            tx: s_tx,
            rx: Mutex::new(s_rx),
            echo: echo.clone(),
            overflow: overflow.clone(),
            terrain_inflight: terrain_inflight.clone(),
        },
        ClientIo::Local {
            tx: c_tx,
            rx: Mutex::new(c_rx),
            echo,
            overflow,
            terrain_inflight,
        },
    )
}

pub struct LocalHost {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Result<(), String>>>,
}
impl LocalHost {
    pub fn start(
        core: Core,
        bind: Option<SocketAddr>,
    ) -> Result<(Self, ClientIo, Option<String>), String> {
        let lease = WorldLock::acquire(&core.storage.save)?;
        Self::with_lock(core, bind, lease)
    }
    pub fn with_lock(
        mut core: Core,
        bind: Option<SocketAddr>,
        lease: WorldLock,
    ) -> Result<(Self, ClientIo, Option<String>), String> {
        let resume = core
            .local_owner
            .and_then(|id| core.player(id))
            .map(|a| a.token.clone());
        let stop = Arc::new(AtomicBool::new(false));
        #[cfg(not(target_arch = "wasm32"))]
        let server_key = if bind.is_some() {
            core.ensure_identity()?;
            Some(Arc::new(crate::server_management::ServerKey::open(
                &core.storage.save,
            )?))
        } else {
            None
        };
        let mut runtime = Runtime::with_lock(core, bind, stop.clone(), None, lease)?;
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(key) = server_key {
            runtime.enable_server_key(key);
            runtime.enable_lan();
        }
        let io = runtime.attach_local();
        let thread = thread::Builder::new()
            .name("Survivalcraft ServerApp".into())
            .spawn(move || run(runtime, false))
            .map_err(|e| e.to_string())?;
        Ok((
            Self {
                stop,
                thread: Some(thread),
            },
            io,
            resume,
        ))
    }
    pub fn shutdown(&mut self) -> Result<(), String> {
        self.stop.store(true, Ordering::Release);
        self.thread.take().map_or(Ok(()), |thread| {
            thread
                .join()
                .map_err(|_| "Server thread panicked".to_owned())?
        })
    }
}
impl Drop for LocalHost {
    fn drop(&mut self) {
        if let Err(error) = self.shutdown() {
            eprintln!("Server shutdown: {error}");
        }
    }
}

#[cfg(test)]
mod transport_tests {
    use super::*;

    #[test]
    fn egress_repays_large_frames_and_limits_idle_bursts() {
        let mut budget = EgressBudget::new(90. * 1024.);
        let burst = 3. * 1024.;
        budget.charge(5 * burst as usize);
        let now = budget.last;
        budget.refill(now + Duration::from_millis(100));
        assert_eq!(budget.tokens, -burst);
        budget.refill(now + Duration::from_secs(1));
        assert_eq!(budget.tokens, burst);
    }

    #[test]
    fn terrain_turns_follow_sent_bytes_and_skip_empty_rounds() {
        let mut budget = EgressBudget::new(90. * 1024.);
        let mut peer = StateSync {
            bulk: BulkBudget {
                credit: 1024.,
                ..default()
            },
            ..Default::default()
        };
        let mut order = [0, 1, 2, 3];
        assert!(peer.admit_terrain(&mut budget));
        budget.charge_terrain(1, &mut peer, 4096);
        assert_eq!(peer.bulk.credit, -3072.);
        assert!(!peer.admit_terrain(&mut budget));
        assert!(budget.limited);
        budget.refill(budget.last + Duration::from_millis(50));
        assert!(!peer.admit_terrain(&mut budget));
        order.sort_by_key(|&i| budget.terrain_order(i, 4));
        assert_eq!(order, [2, 3, 0, 1]);
    }

    #[test]
    fn egress_reacts_to_a_majority_and_probes_only_when_limited() {
        let mut budget = EgressBudget::new(DEFAULT_TCP_EGRESS_BPS);
        budget.streamed = true;
        budget.adjust([true, false, false].into_iter());
        budget.streamed = true;
        budget.adjust([true].into_iter());
        assert_eq!(budget.bytes_per_sec, DEFAULT_TCP_EGRESS_BPS);
        budget.streamed = true;
        budget.adjust([true, false, true].into_iter());
        let reduced = budget.bytes_per_sec;
        assert_eq!(reduced, DEFAULT_TCP_EGRESS_BPS * 0.75);
        budget.adjust([false, false].into_iter());
        assert_eq!(budget.bytes_per_sec, reduced);
        budget.limited = true;
        budget.adjust([false, false].into_iter());
        assert_eq!(budget.bytes_per_sec, budget.ceiling);
        let mut budget = EgressBudget::new(MAX_TCP_EGRESS_BPS);
        budget.limited = true;
        budget.adjust([false].into_iter());
        assert_eq!(budget.bytes_per_sec, DEFAULT_TCP_EGRESS_BPS * 1.5);
    }

    #[test]
    fn bulk_budget_requires_fresh_feedback_and_tracks_rate() {
        let mut bulk = BulkBudget::default();
        let mut budget = EgressBudget::new(MAX_TCP_EGRESS_BPS);
        bulk.refill(10.);
        assert_eq!(bulk.credit, INITIAL_BULK_BPS / HZ);
        bulk.adjust(Some(false), budget.ceiling);
        assert_eq!(bulk.rate, INITIAL_BULK_BPS);
        bulk.charge(&mut budget, 5000);
        assert!(!bulk.admit(&mut budget));
        bulk.adjust(None, budget.ceiling);
        bulk.adjust(Some(false), budget.ceiling);
        assert_eq!(bulk.rate, INITIAL_BULK_BPS);
        assert!(!bulk.admit(&mut budget));
        bulk.adjust(Some(false), budget.ceiling);
        bulk.refill(10.);
        assert_eq!(bulk.credit, INITIAL_BULK_BPS * PROBE / HZ);
        bulk.adjust(Some(true), budget.ceiling);
        assert_eq!(bulk.rate, INITIAL_BULK_BPS * PROBE * 0.5);
        bulk.refill(10.);
        assert_eq!(bulk.credit, 4096.);
    }

    #[test]
    fn sustained_lag_pauses_bulk_before_staggering_snapshots() {
        let mut sync = StateSync::default();
        let window = |sync: &mut StateSync, lag| {
            for tick in 100..115 {
                sync.lag.observe(tick, tick - lag);
            }
            sync.lag.finish_window()
        };
        assert_eq!(window(&mut sync, 8), None);
        assert_eq!(window(&mut sync, 8), Some(false));
        assert_eq!(window(&mut sync, 15), Some(true));
        sync.snapshot_tick = 119;
        assert!(sync.snapshot_due(120, 1));
        assert_eq!(window(&mut sync, 15), Some(true));
        assert!(!sync.snapshot_due(120, 1));
        assert!(sync.snapshot_due(120, 2));
        assert!(sync.snapshot_due(121, 1));
        assert_eq!(window(&mut sync, 8), Some(false));
        assert!(sync.snapshot_due(120, 1));
        for _ in 0..20 {
            sync.lag.observe(121, 100);
        }
        assert_eq!(sync.lag.finish_window(), None);
    }

    #[test]
    fn exposed_neighbor_resends_even_when_the_edited_column_was_forgotten() {
        use sc_world::terrain::Terrain;
        let k = IVec2::ZERO;
        let mut world = Terrain::new(42, true);
        for n in Terrain::mesh_halo(k) {
            world.ensure(n);
        }
        let mut peer = Peer::new(local_pair().0);
        peer.known.insert(k, 1);
        peer.known_lights.insert(k, (2, 1));
        peer.hidden.insert(k, vec![2]);
        peer.recheck_neighbors(&world, IVec2::X);
        assert!(peer.known.contains_key(&k));
        world.edit(IVec3::new(16, 35, 8), 0);
        peer.recheck_neighbors(&world, IVec2::X);
        assert!(peer.known.is_empty() && peer.known_lights.is_empty() && peer.hidden.is_empty());
    }

    #[test]
    fn vertical_travel_and_approach_refresh_subscriptions() {
        let mut peer = Peer::new(local_pair().0);
        let k = IVec2::ZERO;
        peer.known.insert(k, 1);
        peer.known_lights.insert(k, (2, 1));
        peer.hidden.insert(k, vec![2]);
        peer.update_band(k, 32.);
        assert!(peer.known.is_empty() && peer.known_lights.is_empty());
        for y in [8000, sc_core::WORLD_HEIGHT - 1, 0] {
            peer.known.insert(k, 1);
            peer.update_band(k, y as f32);
            assert!(peer.known.is_empty());
            assert!(peer.band.contains(&((y >> 4) as u16)));
        }
    }

    #[test]
    fn entry_corners_precede_the_next_ring() {
        let offsets = Peer::offsets(5);
        assert!(offsets[..49].iter().all(|&p| in_entry(p)));
        assert_eq!(offsets[49].length_squared(), 16);
    }

    pub(super) fn tcp_pair() -> std::io::Result<(ServerIo, ClientIo)> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let client = TcpStream::connect(listener.local_addr()?)?;
        let (server, _) = listener.accept()?;
        Ok((
            ServerIo::Tcp(Wire::new(server)?),
            ClientIo::Tcp(Wire::new(client)?),
        ))
    }

    #[test]
    fn creature_frames_follow_distance_and_health() -> Result<(), Box<dyn std::error::Error>> {
        let (mut io, _client) = tcp_pair()?;
        let mut sync = StateSync::default();
        let mut frame = |tick, distance: f32, health| {
            let view = CreatureView {
                id: 1,
                model: "Cow".into(),
                pose: None,
                position: [tick as f32 / 16., 0., 0.],
                speed: 1.,
                yaw: 0.,
                phase: 0.,
                health,
            };
            sync.sync_creatures(&mut io, vec![(distance * distance, view)], tick, false)
        };
        assert!(frame(0, 28., 1.)? > 0);
        // Two counts, index, mask and one ZigZag byte, in the framed {"C":"..."} envelope.
        assert_eq!(frame(1, 28., 1.)?, 19);
        assert_eq!(frame(3, 64., 1.)?, 0);
        assert_eq!(frame(4, 64., 1.)?, 19);
        assert_eq!(frame(13, 65., 1.)?, 0);
        assert!(frame(14, 65., 1.)? > 0);
        assert!(frame(15, 65., 0.99999)? > 0);
        Ok(())
    }

    #[test]
    fn fragment_batch_preserves_1025_emissions_on_both_transports() -> std::io::Result<()> {
        let source: Vec<_> = (1..=1025)
            .map(|id| {
                ServerMessage::BlastEffect(sc_world::blast::Effect::Debris(
                    sc_world::block_debris::Emission {
                        id,
                        value: 3,
                        position: [0.5, 66.5, 1.5],
                        at: 1.,
                        seed: id as u32,
                        spec: sc_world::block_debris::Spec {
                            strength: 1.,
                            scale: 1.,
                            color: [255; 4],
                            slot: 3,
                        },
                    },
                ))
            })
            .collect();
        for tcp in [false, true] {
            let (mut sender, mut receiver) = if tcp {
                tcp_pair()?
            } else {
                local_pair()
            };
            send_events(&mut sender, source.iter()).unwrap();
            let mut received = Vec::new();
            let mut packets = 0;
            for _ in 0..200 {
                if let ServerIo::Tcp(w) = &mut sender {
                    w.flush().unwrap();
                }
                let messages = receiver.receive().unwrap();
                packets += messages.len();
                for message in messages {
                    match message {
                        ServerMessage::DebrisBatch(events) => {
                            assert!(events.len() <= 512);
                            received.extend(events.into_iter().map(|e| {
                                ServerMessage::BlastEffect(sc_world::blast::Effect::Debris(e))
                            }));
                        }
                        _ => panic!("Unexpected transport message"),
                    }
                }
                if received.len() == source.len() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            assert_eq!(packets, 3);
            assert_eq!(
                serde_json::to_value(&received).unwrap(),
                serde_json::to_value(&source).unwrap()
            );
        }
        Ok(())
    }
}

#[cfg(test)]
fn local_snapshot_peer() -> (tempfile::TempDir, Runtime, ClientIo, PlayerId) {
    let directory = tempfile::tempdir().unwrap();
    let mut core = Core::open(
        sc_sim::authority::Config {
            seed: 42,
            flat: true,
            survival: true,
            natural_spawning: false,
            save: directory.path().join("snapshot-terrain.server.json"),
            source: None,
        },
        sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    let (id, _) = core.join("Traveller".into(), None).unwrap();
    let mut runtime = Runtime::new(core, None, Arc::default(), None).unwrap();
    let receiver = runtime.attach_local();
    (directory, runtime, receiver, id)
}

#[cfg(test)]
#[test]
fn share_map_obeys_rules_and_backfills_peers() {
    let (_directory, mut runtime, mut sender, id) = local_snapshot_peer();
    runtime.peers[0].id = Some(id);
    let chunk = SharedMapChunk { key: [2, 3], columns: vec![None; 256] };
    sender.send(&ClientMessage::ShareMapChunks(0, vec![chunk.clone()])).unwrap();
    runtime.poll_io();
    assert!(runtime.shared_map.is_empty());
    assert!(!sender.receive().unwrap().iter().any(|m| matches!(m, ServerMessage::SharedMapChunks(_) | ServerMessage::SharedMapPlayers(_))));

    let mut rules = runtime.core.rules();
    rules.share_map = true;
    runtime.core.simulation.set_world_rules(Some(rules)).unwrap();
    let (other, _) = runtime.core.join("Other".into(), None).unwrap();
    let mut receiver = runtime.attach_local();
    runtime.peers[1].id = Some(other);
    runtime.peers[1].shared_update = Instant::now() - Duration::from_secs(3);
    sender.send(&ClientMessage::ShareMapChunks(0, vec![chunk.clone()])).unwrap();
    runtime.poll_io();
    assert_eq!(runtime.shared_map.get(&chunk.key), Some(&chunk));
    assert!(receiver.receive().unwrap().iter().any(|m| matches!(m, ServerMessage::SharedMapChunks(chunks) if chunks.contains(&chunk))));

    let (new_id, _) = runtime.core.join("New".into(), None).unwrap();
    let mut new_receiver = runtime.attach_local();
    runtime.peers[2].id = Some(new_id);
    runtime.peers[2].shared_update = Instant::now() - Duration::from_secs(3);
    runtime.poll_io();
    assert!(new_receiver.receive().unwrap().iter().any(|m| matches!(m, ServerMessage::SharedMapChunks(chunks) if chunks.contains(&chunk))));
}

#[cfg(test)]
#[test]
fn shared_map_rejects_delayed_upload_after_adventure_reset() {
    let (_dir, mut runtime, mut sender, id) = local_snapshot_peer();
    runtime.peers[0].id = Some(id);
    let mut rules = runtime.core.rules();
    rules.mode = sc_world::world_rules::Mode::Adventure;
    rules.share_map = true;
    runtime.core.simulation.set_world_rules(Some(rules)).unwrap();
    runtime.core.ensure_adventure_snapshot().unwrap();
    let chunk = SharedMapChunk { key: [2, 3], columns: vec![None; 256] };
    let upload = |resets| ClientMessage::ShareMapChunks(resets, vec![chunk.clone()]);
    sender.send(&upload(0)).unwrap();
    runtime.poll_io();
    assert!(runtime.shared_map.contains_key(&chunk.key));
    runtime.core.simulation.set_restart_requested(true);
    runtime.cycle();
    assert_eq!(runtime.world_resets, 1);
    assert!(sender.receive().unwrap().iter().any(|m| matches!(m, ServerMessage::WorldReset { resets: 1, .. })));
    sender.send(&upload(0)).unwrap();
    runtime.poll_io();
    assert!(runtime.shared_map.is_empty());
    assert!(runtime.peers[0].shared_upload.is_none());
    sender.send(&upload(1)).unwrap();
    runtime.poll_io();
    assert_eq!(runtime.shared_map.get(&chunk.key), Some(&chunk));
}

#[cfg(test)]
#[test]
fn snapshot_excursion_forgets_terrain_even_without_sending_chunks() {
    let (_directory, mut runtime, mut receiver, id) = local_snapshot_peer();
    let peer = &mut runtime.peers[0];
    let home = runtime.core.snapshot(id);
    let (_, center, _) = peer.send_snapshot(&home).unwrap().unwrap();
    let edge = center - IVec2::X * VIEW_RADIUS;
    peer.known.extend([(edge, 7), (center, 8)]);
    peer.known_lights.extend([(edge, (12, 7)), (center, (13, 8))]);

    let mut away = runtime.core.snapshot(id);
    let ServerMessage::Snapshot { you, .. } = &mut away else {
        panic!("expected a snapshot");
    };
    you.position[0] += 16.;
    peer.send_snapshot(&away).unwrap();
    peer.send_snapshot(&home).unwrap();

    assert_eq!(receiver.receive().unwrap().len(), 3);
    assert_eq!(peer.known, HashMap::from([(center, 8)]));
    assert_eq!(peer.known_lights, HashMap::from([(center, (13, 8))]));

    peer.view_radius_limit = DEDICATED_VIEW_RADIUS;
    peer.set_view_radius(center, i32::MAX);
    assert_eq!(peer.view_radius, DEDICATED_VIEW_RADIUS);
    assert_eq!(peer.view_offsets.first(), Some(&IVec2::ZERO));
    let distant = center + IVec2::X * DEDICATED_VIEW_RADIUS;
    peer.known.insert(distant, 9);
    peer.known_lights.insert(distant, (14, 9));
    peer.set_view_radius(center, 3);
    peer.set_view_radius(center, DEDICATED_VIEW_RADIUS);
    assert_eq!(peer.known, HashMap::from([(center, 8)]));
    assert_eq!(peer.known_lights, HashMap::from([(center, (13, 8))]));

    peer.id = Some(id);
    receiver
        .send(&ClientMessage::ViewRadius {
            chunks: 7,
        })
        .unwrap();
    receiver.send(&ClientMessage::Ping { nonce: 42 }).unwrap();
    runtime.poll_transport();
    assert!(matches!(
        receiver.receive().unwrap().as_slice(),
        [ServerMessage::Pong { nonce: 42 }]
    ));
    runtime.poll_io();
    assert_eq!(runtime.peers[0].view_radius, 7);
}

#[cfg(test)]
#[test]
fn local_terrain_backpressure_pauses_streaming_preserves_snapshots_and_detects_disconnect() {
    let (mut server, mut client) = local_pair();
    assert!(!server.terrain_backlogged());
    let chunk_msg = ServerMessage::LocalChunk {
        key: [0, 0],
        revision: 1,
        chunk: sc_world::terrain::Chunk::empty(),
    };
    for _ in 0..LOCAL_TERRAIN_INFLIGHT_LIMIT {
        assert!(!server.terrain_backlogged());
        server.send(&chunk_msg).unwrap();
    }
    assert!(server.terrain_backlogged());
    // Fill remaining slots and ensure replaceable Snapshot/Pong drop cleanly without disconnecting.
    for nonce in 1..=260 {
        let _ = server
            .send_replaceable(&ServerMessage::Pong { nonce })
            .unwrap();
    }
    assert!(!server
        .send_replaceable(&ServerMessage::Pong { nonce: 261 })
        .unwrap());
    assert_eq!(client.take_echo().map(|e| e.nonce), Some(261));
    let drained = client.receive().unwrap();
    let terrain_count = drained.iter().filter(|m| is_terrain_message(m)).count();
    assert_eq!(terrain_count, LOCAL_TERRAIN_INFLIGHT_LIMIT);
    // receive() automatically releases popped terrain credits for direct/web consumers.
    assert!(!server.terrain_backlogged());
    // Deferred client backlog re-acquires credits until consumed.
    client.defer_terrain(LOCAL_TERRAIN_INFLIGHT_LIMIT);
    assert!(server.terrain_backlogged());
    client.release_terrain(LOCAL_TERRAIN_INFLIGHT_LIMIT);
    assert!(!server.terrain_backlogged());
    drop(client);
    assert!(server
        .send_replaceable(&ServerMessage::Pong { nonce: 262 })
        .is_err());
}

#[cfg(test)]
#[test]
fn local_peer_survives_inactivity_and_resumes_after_backpressure() {
    let directory = tempfile::tempdir().unwrap();
    let core = Core::open(
        sc_sim::authority::Config {
            seed: 42,
            flat: true,
            survival: false,
            natural_spawning: false,
            save: directory.path().join("local.server.json"),
            source: None,
        },
        sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    let mut runtime = Runtime::new(core, None, Arc::default(), None).unwrap();
    let mut client = runtime.attach_local();
    assert!(client.is_local());
    let idle = Instant::now() - Duration::from_secs(61);
    runtime.peers[0].born = idle;
    runtime.peers[0].last = idle;
    runtime.poll_io();
    assert_eq!(runtime.peers.len(), 1);

    runtime.peers[0]
        .welcome(
            &mut runtime.core,
            runtime.world_resets,
            ("Local".into(), false, String::new()),
            None,
            false,
        )
        .unwrap();
    client.receive().unwrap();
    let peer = &mut runtime.peers[0];
    peer.ready = true;
    peer.last = idle;
    runtime.poll_io();
    assert_eq!(runtime.peers.len(), 1);

    for nonce in 0..256 {
        assert!(
            runtime.peers[0]
                .io
                .send_replaceable(&ServerMessage::Pong { nonce })
                .unwrap()
        );
    }
    let tick = runtime.core.tick();
    for (sequence, intent) in [
        (
            1,
            Intent::Input(Input {
                active: true,
                ..Default::default()
            }),
        ),
        (2, Intent::Save),
    ] {
        client
            .send(&ClientMessage::Command {
                sequence,
                tick,
                intent,
            })
            .unwrap();
    }
    runtime.cycle();
    assert_eq!(runtime.peers.len(), 1);
    let tick = runtime.core.tick();
    runtime.cycle();
    assert_eq!(runtime.core.tick(), tick);

    assert_eq!(client.receive().unwrap().len(), 256);
    let pending = client.receive().unwrap();
    assert!(matches!(
        pending.first(),
        Some(ServerMessage::Result {
            sequence: 2,
            accepted: true,
            ..
        })
    ));
    assert!(matches!(pending.last(), Some(ServerMessage::Saved { .. })));
    runtime.cycle();
    assert!(runtime.core.tick() > tick);
    let tick = runtime.core.tick();
    assert!(client.receive().unwrap().iter().any(
        |m| matches!(m, ServerMessage::Snapshot { tick: sent, .. } if *sent == tick)
    ));
    drop(client);
    runtime.poll_io();
    assert!(runtime.peers.is_empty());
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn saved_broadcast_skips_unauthenticated_peers() {
    let directory = tempfile::tempdir().unwrap();
    let core = Core::open(
        sc_sim::authority::Config {
            seed: 42,
            flat: true,
            survival: false,
            natural_spawning: false,
            save: directory.path().join("saved-broadcast.server.json"),
            source: None,
        },
        sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    let mut runtime = Runtime::new(core, None, Arc::default(), None).unwrap();
    runtime.core.ensure_identity().unwrap();
    let mut joined = runtime.attach_local();
    let mut pending = runtime.attach_local();
    joined
        .send(&ClientMessage::Hello {
            capabilities: sc_world::extensions::capabilities(),
            version: VERSION,
            name: "Joined".into(),
            token: None,
            update_name: false,
            female: false,
            skin: String::new(),
            join_password: None,
        })
        .unwrap();
    runtime.poll_io();
    let core = &runtime.core;
    assert!(!core.simulation.save_requested());
    let saved = Core::open(core.launch_config(), core.simulation.catalog().clone()).unwrap();
    assert!(matches!(
        joined.receive().unwrap().first(),
        Some(ServerMessage::Welcome { player, token, .. })
            if saved.local_owner == Some(*player) && saved.resume_player(token) == Some(*player)
    ));
    joined
        .send(&ClientMessage::Command {
            sequence: 1,
            tick: core.tick(),
            intent: Intent::Save,
        })
        .unwrap();
    runtime.cycle();
    assert!(matches!(
        joined.receive().unwrap().as_slice(),
        [
            ServerMessage::Result { accepted: true, .. },
            ServerMessage::Saved { .. }
        ]
    ));
    assert!(pending.receive().unwrap().is_empty());
}

#[cfg(test)]
#[test]
fn sleep_blackout_trims_nonessential_sync_and_resumes_on_wake() {
    let directory = tempfile::tempdir().unwrap();
    let core = Core::open(
        sc_sim::authority::Config {
            seed: 42,
            flat: true,
            survival: true,
            natural_spawning: false,
            save: directory.path().join("sleep-sync.server.json"),
            source: None,
        },
        sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    let mut runtime = Runtime::new(core, None, Arc::default(), None).unwrap();
    let mut client = runtime.attach_local();
    client
        .send(&ClientMessage::Hello {
            capabilities: sc_world::extensions::capabilities(),
            version: VERSION,
            name: "Sleeper".into(),
            token: None,
            update_name: false,
            female: false,
            skin: String::new(),
            join_password: None,
        })
        .unwrap();
    runtime.poll_io();
    let _ = client.receive().unwrap();
    let id = runtime.peers[0].id.unwrap();
    runtime.peers[0].ready = true;

    // Put player into full blackout sleep (factor == 1.0) at night.
    runtime.core.simulation.time_mut().elapsed = 100.;
    runtime.core.simulation.time_mut().calendar.offset = -100. / 1200.
        - f64::from(runtime.core.simulation.time().calendar.starts[1]);
    runtime
        .core
        .simulation
        .configure_player(id, |actor| {
            actor.input.active = true;
            actor.sleep = Some(sc_world::sleep::State {
                start: Some(100.),
                manual: true,
                factor: 1.,
                ..Default::default()
            });
            actor.fatigue = Some(sc_world::sleep::Fatigue::new(0.2));
            actor.view.health = 1.;
            actor.vitals.temperature = 12.;
            actor.view.food = 1.;
        })
        .unwrap();

    // First sleep tick sends the edge status/world/snapshot, then suppresses heavy sync.
    runtime.cycle();
    let first = client.receive().unwrap();
    assert!(
        first
            .iter()
            .any(|m| matches!(m, ServerMessage::Snapshot { .. }))
    );
    assert!(
        !first.iter().any(|m| matches!(
            m,
            ServerMessage::LocalChunk { .. }
                | ServerMessage::LocalLight { .. }
                | ServerMessage::LocalCreatures(_)
                | ServerMessage::LocalEntities { .. }
                | ServerMessage::MovingBlocks { .. }
        ))
    );

    // Subsequent 15 sleep ticks: snapshot fires once on the 15th tick, heavy sync stays silent.
    let mut snapshots = 0usize;
    let mut statuses = 0usize;
    let mut heavy = 0usize;
    for _ in 0..15 {
        let tick = runtime.core.tick();
        runtime
            .core
            .simulation
            .configure_player(id, |actor| {
                actor.input.active = true;
                actor.last_input = tick;
                actor.view.health = 1.;
                actor.vitals.temperature = 12.;
                actor.view.food = 1.;
            })
            .unwrap();
        runtime.cycle();
        for message in client.receive().unwrap() {
            match message {
                ServerMessage::Snapshot { .. } => snapshots += 1,
                ServerMessage::PlayerStatus { .. } => statuses += 1,
                ServerMessage::LocalChunk { .. }
                | ServerMessage::LocalLight { .. }
                | ServerMessage::LocalCreatures(_)
                | ServerMessage::LocalEntities { .. }
                | ServerMessage::MovingBlocks { .. } => heavy += 1,
                _ => {}
            }
        }
    }
    assert_eq!(snapshots, 1);
    assert_eq!(heavy, 0);
    assert!(statuses <= 3);

    // Wake player: immediate status, snapshot, and world sync resume on the wake tick.
    runtime
        .core
        .simulation
        .configure_player(id, |actor| {
            if let Some(sleep) = actor.sleep.as_mut() {
                sleep.start = None;
            }
        })
        .unwrap();
    runtime.cycle();
    let woke = client.receive().unwrap();
    assert!(
        woke.iter()
            .any(|m| matches!(m, ServerMessage::PlayerStatus { .. }))
    );
    assert!(
        woke.iter()
            .any(|m| matches!(m, ServerMessage::Snapshot { .. }))
    );
    assert!(woke.iter().any(|m| matches!(
        m,
        ServerMessage::LocalChunk { .. }
            | ServerMessage::LocalCreatures(_)
            | ServerMessage::LocalEntities { .. }
    )));
}

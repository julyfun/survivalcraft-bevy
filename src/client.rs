//! Client presentation replica and input sender. The server is the only save/world writer.
#[cfg(test)]
#[path = "time_controls_tests.rs"]
mod time_controls_tests;
use crate::{
    Page, Player, Session,
    authority::Core,
    player::sound,
    protocol::*,
    server::{ClientIo, LocalHost},
    terrain::{Chunk, Terrain, dirty_mesh_columns},
};
use bevy::prelude::*;
use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    fs,
    net::SocketAddr,
    path::Path,
    sync::{Mutex, mpsc},
    time::{Duration, Instant},
};
#[cfg(test)]
#[path = "network_timing_tests.rs"]
mod network_timing_tests;

const SERVER_TIMEOUT: Duration = Duration::from_secs(12);

#[derive(Clone, PartialEq, Eq)]
struct RemoteConnection {
    address: SocketAddr,
    name: String,
    token: String,
}

type ReconnectResult = Result<(Client, Welcome), String>;

struct Reconnect {
    resume_playing: bool,
    try_at: Instant,
    reply: Option<Mutex<mpsc::Receiver<ReconnectResult>>>,
}

#[derive(Resource)]
pub struct Client {
    pub moving: Vec<crate::moving_blocks::Set>,
    pub settled: Vec<crate::moving_blocks::Set>,
    pub moving_tick: u64,
    pub rtt: crate::network_timing::RoundTrip,
    pub debug_access: bool,
    pub prediction: crate::movement_prediction::Prediction,
    io: Option<ClientIo>,
    _host: Option<LocalHost>,
    remote: Option<RemoteConnection>,
    reconnect: Option<Reconnect>,
    send_error: Option<String>,
    pub id: PlayerId,
    pub sequence: u64,
    pub snapshot_acknowledged: u64,
    pub tick: u64,
    pub input: Input,
    pub(crate) dig_pressed: bool,
    pub aim: Option<crate::weapon_aim::View>,
    pub ranged: Option<crate::weapon_aim::Statistics>,
    pub others: Vec<PlayerView>,
    pub avatar: Option<AvatarTarget>,
    pub creatures: Vec<CreatureView>,
    pub burning: Vec<crate::on_fire::View>,
    pub thermometers: Vec<crate::meters::View>,
    pub pickables: Vec<crate::pickables::Pickable>,
    pub projectiles: Vec<crate::projectiles::Projectile>,
    pub blast_effects: Vec<crate::blast::Effect>,
    pub lightning_events: Vec<crate::lightning::View>,
    pub material_sounds: Vec<crate::material_audio::Sound>,
    pub hit_values: Vec<crate::hit_values::Emission>,
    pub saves_received: u64,
    incoming: Vec<ServerMessage>,
    pending: VecDeque<Intent>,
    move_sounds: BTreeSet<u64>,
    tracked: std::collections::BTreeMap<u64, Option<bool>>,
    revisions: HashMap<IVec2, u64>,
    send_elapsed: f32,
    received: Instant,
    pub connected: bool,
    pub world_resets: u64,
    reset_view: bool,
}
pub struct Welcome {
    pub stats: Option<crate::vital_stats::View>,
    pub rules: crate::world_rules::Rules,
    pub lightning: Option<crate::lightning::View>,
    pub game_time: f64,
    pub weather: crate::weather::View,
    pub environment: crate::calendar::View,
    pub seed: u32,
    pub flat: bool,
    pub survival: bool,
    pub elapsed: f64,
    pub you: PlayerView,
}
impl Welcome {
    /// Presentation defaults for the disconnected menu; never sent on the wire.
    pub fn menu() -> Self {
        Self {
            stats: None,
            rules: Default::default(),
            lightning: None,
            game_time: 0.,
            weather: crate::weather::State::new(0).view(),
            environment: crate::calendar::State::default().view(0.),
            seed: 0,
            flat: false,
            survival: true,
            elapsed: 0.,
            you: PlayerView {
                aim: None,
                ranged: None,
                id: 0,
                name: String::new(),
                position: [0., 128., 0.],
                yaw: 0.,
                pitch: 0.,
                flying: false,
                crouch: 0.,
                health: 1.,
                food: 0.9,
                level: 1.,
                air: 1.,
                selected: 0,
                inventory: Default::default(),
                personal_crafting: Default::default(),
                clothes: Default::default(),
                vitals: Default::default(),
                metabolism: None,
                sickness: None,
                sleep: None,
                life: None,
                mining: None,
                poking: 0.,
                dig_time: 0.,
                acknowledged: 0,
                lightning_strikes: 0,
            },
        }
    }
    pub fn replica(&self, catalog: &crate::catalog::Catalog) -> Terrain {
        let mut world = Terrain::new(self.seed, self.flat);
        world.replica = true;
        world.set_environment(self.environment.clone());
        world.weather = self.weather.clone();
        for (&id, block) in &catalog.blocks {
            world.tiles[id as usize] = block.tile;
            world.collidable[id as usize] = block.collidable;
            world.ray_flags[id as usize] = block.ray_flags;
        }
        world
    }
}
impl Client {
    /// Menu-only state: no transport, local ServerApp, world or save writer.
    pub fn dormant() -> Self {
        Self {
            rtt: Default::default(),
            debug_access: false,
            moving: Vec::new(),
            settled: Vec::new(),
            moving_tick: 0,
            prediction: Default::default(),
            io: None,
            _host: None,
            remote: None,
            reconnect: None,
            send_error: None,
            id: 0,
            sequence: 0,
            snapshot_acknowledged: 0,
            tick: 0,
            input: Input::default(),
            dig_pressed: false,
            aim: None,
            ranged: None,
            others: Vec::new(),
            avatar: None,
            creatures: Vec::new(),
            burning: Vec::new(),
            thermometers: Vec::new(),
            pickables: Vec::new(),
            projectiles: Vec::new(),
            blast_effects: Vec::new(),
            lightning_events: Vec::new(),
            material_sounds: Vec::new(),
            hit_values: Vec::new(),
            saves_received: 0,
            incoming: Vec::new(),
            pending: VecDeque::new(),
            move_sounds: BTreeSet::new(),
            tracked: Default::default(),
            revisions: HashMap::new(),
            send_elapsed: 0.,
            received: Instant::now(),
            connected: false,
            world_resets: 0,
            reset_view: false,
        }
    }
    pub fn local_locked(
        core: Core,
        bind: Option<std::net::SocketAddr>,
        lease: crate::server::WorldLock,
    ) -> Result<(Self, Welcome), String> {
        let (host, io, resume) = LocalHost::with_lock(core, bind, lease)?;
        Self::handshake(io, Some(host), "Player".into(), resume, None, None, None)
    }
    /// Called by the lifecycle worker or final app drop. Flush requests and observe the
    /// Save result before Goodbye; the owned ServerApp then performs its final
    /// save and joins while still holding the world lease.
    pub fn shutdown(&mut self) -> Result<(), String> {
        self.reconnect = None;
        let mut result = Ok(());
        if self.connected {
            result = (|| {
                while let Some(intent) = self.pending.pop_front() {
                    self.send(intent)?;
                }
                let input = Input {
                    yaw: self.input.yaw,
                    pitch: self.input.pitch,
                    selected: self.input.selected,
                    ..Default::default()
                };
                self.send(Intent::Input(input))?;
                self.send(Intent::Save)?;
                let sequence = self.sequence;
                let deadline = Instant::now() + Duration::from_secs(5);
                let mut accepted = false;
                while Instant::now() < deadline {
                    for message in self.io.as_mut().ok_or("Disconnected")?.receive()? {
                        match message {
                            ServerMessage::Result {
                                sequence: s,
                                accepted: ok,
                                reason,
                            } if s == sequence => {
                                if !ok {
                                    return Err(reason);
                                }
                                accepted = true;
                            }
                            ServerMessage::Saved { .. } if accepted => return Ok(()),
                            ServerMessage::Error(error) => return Err(error),
                            _ => {}
                        }
                    }
                    std::thread::sleep(Duration::from_millis(3));
                }
                Err("Timed out waiting for authoritative exit save".into())
            })();
        }
        self.connected = false;
        if let Some(mut io) = self.io.take() {
            let _ = io.send(&ClientMessage::Goodbye);
        }
        if let Some(mut host) = self._host.take() {
            host.shutdown()?;
        }
        result
    }
    pub fn revision(&self, key: IVec2) -> u64 {
        self.revisions.get(&key).copied().unwrap_or(0)
    }
    #[cfg(test)]
    pub fn local(
        core: Core,
        bind: Option<std::net::SocketAddr>,
    ) -> Result<(Self, Welcome), String> {
        let (host, io, resume) = LocalHost::start(core, bind)?;
        Self::handshake(io, Some(host), "Player".into(), resume, None, None, None)
    }
    #[cfg(test)]
    pub fn remote(
        address: std::net::SocketAddr,
        name: String,
        credentials: &Path,
    ) -> Result<(Self, Welcome), String> {
        Self::remote_cancellable(address, name, credentials, None)
    }
    #[cfg(test)]
    pub fn remote_cancellable(
        address: std::net::SocketAddr,
        name: String,
        credentials: &Path,
        cancel: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<(Self, Welcome), String> {
        Self::remote_with_setup(address, name, credentials, cancel, None)
    }
    pub fn remote_with_setup(
        address: std::net::SocketAddr,
        name: String,
        credentials: &Path,
        cancel: Option<&std::sync::atomic::AtomicBool>,
        setup: Option<&crate::server_connection::SetupChannel>,
    ) -> Result<(Self, Welcome), String> {
        let token = match fs::read(credentials) {
            Ok(b) => Some(serde_json::from_slice::<String>(&b).map_err(|e| e.to_string())?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string()),
        };
        Self::handshake(
            ClientIo::connect(address)?,
            None,
            name,
            token,
            Some(credentials),
            cancel,
            setup,
        )
    }
    fn handshake(
        mut io: ClientIo,
        host: Option<LocalHost>,
        name: String,
        token: Option<String>,
        credentials: Option<&Path>,
        cancel: Option<&std::sync::atomic::AtomicBool>,
        setup: Option<&crate::server_connection::SetupChannel>,
    ) -> Result<(Self, Welcome), String> {
        if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire)) {
            return Err("Connection canceled".into());
        }
        io.send(&ClientMessage::Hello {
            version: VERSION,
            name,
            token,
            compressed_frames: matches!(io, ClientIo::Tcp(_)),
        })?;
        let mut last_reply = Instant::now();
        let mut last_ping = Instant::now();
        let mut configuring = false;
        let mut goodbye_sent = false;
        let mut incoming = Vec::new();
        while last_reply.elapsed() < Duration::from_secs(10) {
            if configuring {
                let canceling =
                    cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire));
                if canceling && !goodbye_sent {
                    io.send(&ClientMessage::Goodbye)?;
                    goodbye_sent = true;
                }
                // Goodbye may race the server's durable commit and Welcome,
                // including for waiting visitors. Drain the bounded handshake
                // so accepted credentials survive before the UI leaves.
                if !canceling {
                    if last_ping.elapsed() >= Duration::from_secs(1) {
                        io.send(&ClientMessage::Ping { nonce: 0 })?;
                        last_ping = Instant::now();
                    }
                    if let Some(setup) = setup
                        && let Ok(settings) = setup.requests.try_recv()
                    {
                        io.send(&ClientMessage::CreateWorld {
                            settings: Box::new(settings),
                        })?;
                    }
                }
            }
            // Once Hello was sent, drain the bounded handshake even after UI
            // cancellation, so an accepted character's resume token is retained.
            let mut messages = io.receive()?.into_iter();
            while let Some(m) = messages.next() {
                last_reply = Instant::now();
                match m {
                    ServerMessage::WorldSetup {
                        version,
                        state,
                        error,
                    } => {
                        if version != VERSION {
                            return Err("Protocol version mismatch".into());
                        }
                        let setup = setup
                            .ok_or("This server needs world creation; use Play > Join Server")?;
                        configuring = true;
                        if setup.status.try_send((state, error)).is_err()
                            && !cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire))
                        {
                            return Err("World setup UI disconnected".into());
                        }
                    }
                    ServerMessage::Pong { .. } if configuring => {}
                    ServerMessage::Welcome {
                        stats,
                        rules,
                        lightning,
                        game_time,
                        weather,
                        environment,
                        version,
                        player,
                        token,
                        seed,
                        flat,
                        survival,
                        tick,
                        elapsed,
                        you,
                    } => {
                        if version != VERSION {
                            return Err("Protocol version mismatch".into());
                        }
                        if let Some(path) = credentials {
                            if let Some(dir) = path.parent() {
                                fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                            }
                            crate::save::write_atomic(path, &token)?;
                        }
                        if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire)) {
                            let _ = io.send(&ClientMessage::Goodbye);
                            return Err("Connection canceled".into());
                        }
                        let sequence = you.acknowledged;
                        let remote = io.remote_address().map(|address| RemoteConnection {
                            address,
                            name: you.name.clone(),
                            token,
                        });
                        let input = Input {
                            yaw: you.yaw,
                            pitch: you.pitch,
                            selected: you.selected,
                            ..Default::default()
                        };
                        let welcome = Welcome {
                            stats,
                            rules,
                            lightning,
                            game_time,
                            weather,
                            environment,
                            seed,
                            flat,
                            survival,
                            elapsed,
                            you,
                        };
                        incoming.extend(messages);
                        return Ok((
                            Self {
                                rtt: Default::default(),
                                debug_access: false,
                                moving: Vec::new(),
                                settled: Vec::new(),
                                moving_tick: 0,
                                prediction: Default::default(),
                                reset_view: false,
                                world_resets: 0,
                                io: Some(io),
                                _host: host,
                                remote,
                                reconnect: None,
                                send_error: None,
                                id: player,
                                sequence,
                                snapshot_acknowledged: sequence,
                                tick,
                                input,
                                dig_pressed: false,
                                aim: welcome.you.aim.clone(),
                                ranged: welcome.you.ranged.clone(),
                                others: Vec::new(),
                                avatar: Some(AvatarTarget::from(&welcome.you)),
                                creatures: Vec::new(),
                                burning: Vec::new(),
                                thermometers: Vec::new(),
                                pickables: Vec::new(),
                                projectiles: Vec::new(),
                                blast_effects: Vec::new(),
                                lightning_events: Vec::new(),
                                material_sounds: Vec::new(),
                                hit_values: Vec::new(),
                                saves_received: 0,
                                incoming,
                                pending: VecDeque::new(),
                                move_sounds: BTreeSet::new(),
                                tracked: Default::default(),
                                revisions: HashMap::new(),
                                send_elapsed: 0.,
                                received: Instant::now(),
                                connected: true,
                            },
                            welcome,
                        ));
                    }
                    ServerMessage::Error(e) => return Err(e),
                    _ => incoming.push(m),
                }
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        Err("Server handshake timed out".into())
    }

    fn connection_lost(&mut self, game: &mut Session, locale: &crate::i18n::I18n, error: String) {
        self.connected = false;
        self.io = None;
        self.input = Input::default();
        self.dig_pressed = false;
        self.pending.clear();
        self.tracked.clear();
        self.move_sounds.clear();
        let resume_playing =
            game.playing || matches!(game.page, Page::Craft | Page::Stats | Page::Loading);
        game.playing = false;
        game.page = Page::Pause;
        if self.remote.is_some() {
            self.reconnect = Some(Reconnect {
                resume_playing,
                try_at: Instant::now(),
                reply: None,
            });
            game.notice = locale.text("ui-server-reconnecting");
        } else {
            game.notice = error;
        }
    }

    pub(crate) fn reconnecting(&self) -> bool {
        self.reconnect.is_some()
    }

    fn poll_reconnect(&mut self) -> Option<ReconnectResult> {
        let reconnect = self.reconnect.as_mut()?;
        if let Some(reply) = &mut reconnect.reply {
            let result = match reply.get_mut() {
                Ok(reply) => reply.try_recv(),
                Err(_) => Err(mpsc::TryRecvError::Disconnected),
            };
            let result = match result {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(mpsc::TryRecvError::Disconnected) => Err("Reconnect worker stopped".into()),
            };
            reconnect.reply = None;
            reconnect.try_at = Instant::now() + Duration::from_secs(1);
            return match result {
                Ok((client, welcome)) if client.id == self.id => Some(Ok((client, welcome))),
                Ok(_) => Some(Err("Server returned a different player on reconnect".into())),
                Err(reason)
                    if matches!(
                        reason.as_str(),
                        "Invalid resume credential"
                            | "Protocol version mismatch"
                            | "This server needs world creation; use Play > Join Server"
                    ) =>
                {
                    Some(Err(reason))
                }
                Err(_) => None,
            };
        }
        if Instant::now() < reconnect.try_at {
            return None;
        }
        let remote = self.remote.clone()?;
        let (send, receive) = mpsc::sync_channel(1);
        let worker = std::thread::Builder::new()
            .name("server-reconnect".into())
            .spawn(move || {
                let result = ClientIo::connect(remote.address).and_then(|io| {
                    Self::handshake(io, None, remote.name, Some(remote.token), None, None, None)
                });
                let _ = send.send(result);
            });
        if let Err(error) = worker {
            return Some(Err(error.to_string()));
        }
        reconnect.reply = Some(Mutex::new(receive));
        None
    }
    pub fn queue(&mut self, intent: Intent) {
        if matches!(intent, Intent::CycleTime)
            && self.pending.iter().any(|i| matches!(i, Intent::CycleTime))
        {
            return;
        }
        if self.connected && self.pending.len() < 64 {
            self.pending.push_back(intent);
        }
    }
    /// send_input always sends one Input before draining this FIFO. Only use
    /// this receipt for UI coalescing; snapshots remain the item authority.
    pub fn queue_tracked(&mut self, intent: Intent) -> Option<u64> {
        if !self.connected || self.pending.len() >= 64 || self.tracked.len() >= 64 {
            return None;
        }
        let sequence = self.sequence + self.pending.len() as u64 + 2;
        self.pending.push_back(intent);
        self.tracked.insert(sequence, None);
        Some(sequence)
    }
    pub fn tracked_result(&mut self, sequence: u64) -> Option<bool> {
        let result = self.tracked.get(&sequence).copied().flatten();
        if result.is_some() {
            self.tracked.remove(&sequence);
        }
        result
    }
    pub fn forget_tracked(&mut self, sequence: u64) {
        self.tracked.remove(&sequence);
    }
    fn send(&mut self, intent: Intent) -> Result<(), String> {
        self.sequence += 1;
        if matches!(
            &intent,
            Intent::InventoryMove { split: false, .. }
                | Intent::ContainerMove { split: false, .. }
                | Intent::CreativeMove { split: false, .. }
                | Intent::ClothingMove { split: false, .. }
        ) {
            if self.move_sounds.len() >= 256 {
                self.move_sounds.pop_first();
            }
            self.move_sounds.insert(self.sequence);
        }
        self.io
            .as_mut()
            .ok_or("Disconnected")?
            .send(&ClientMessage::Command {
                sequence: self.sequence,
                tick: self.tick,
                intent,
            })
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        if let Err(error) = self.shutdown() {
            eprintln!("Client shutdown: {error}");
        }
    }
}
pub(crate) fn apply_chunk(world: &mut Terrain, data: ChunkData) -> Result<(), String> {
    if data.climate.len() != 256 || data.climate.iter().any(|(t, h)| *t > 15 || *h > 15) {
        return Err("Invalid chunk climate".into());
    }
    let total = data
        .runs
        .iter()
        .try_fold(0usize, |n, (length, value)| {
            if *length == 0 || value & 0x3c00 != 0 {
                None
            } else {
                n.checked_add(*length as usize)
            }
        })
        .ok_or("Invalid chunk run")?;
    if total != 65536 {
        return Err("Invalid chunk size".into());
    }
    let k = IVec2::from_array(data.key);
    let mut chunk = Chunk::from_runs(data.runs);
    chunk.climate.copy_from_slice(&data.climate);
    // A terrain revision can precede its settled light packet, especially while
    // fluids keep editing cells. Retain the last authoritative light for display
    // instead of flashing the entire chunk black. Packet metadata is invalidated
    // below; only a matching new revision can replace this presentation cache.
    if let Some(previous) = world.chunks.get(&k) {
        let changed = chunk.changed_columns(previous);
        let mut preview = HashMap::new();
        for (&i, &light) in &previous.light_preview {
            if chunk.column_at(i / 256)[i % 256] == 0 {
                preview.insert(i, light);
            }
        }
        // Only changed solid->air cells receive an estimate. Read the immutable
        // previous authority cache, never another estimate: no client flood fill,
        // invented sunlight, terrain/gameplay writes or propagation chains.
        for (column, changed) in changed.into_iter().enumerate() {
            if !changed {
                continue;
            }
            let x = k.x * 16 + (column % 16) as i32;
            let z = k.y * 16 + (column / 16) as i32;
            for (y, (&id, &old)) in chunk
                .column_at(column)
                .iter()
                .zip(previous.column_at(column))
                .enumerate()
            {
                if id != 0 || old == 0 {
                    continue;
                }
                let p = IVec3::new(x, y as i32, z);
                let light = [
                    IVec3::X,
                    IVec3::NEG_X,
                    IVec3::Y,
                    IVec3::NEG_Y,
                    IVec3::Z,
                    IVec3::NEG_Z,
                ]
                .into_iter()
                .map(|d| {
                    let q = p + d;
                    if crate::lighting::block(world.value(q)).transparent {
                        world.light_at(q).saturating_sub(1)
                    } else {
                        0
                    }
                })
                .max()
                .unwrap_or(0);
                if light > world.light_at(p) {
                    preview.insert(column * 256 + y, light);
                }
            }
        }
        chunk.light_preview = preview;
        dirty_mesh_columns(&mut world.dirty, k, changed);
    } else {
        dirty_mesh_columns(&mut world.dirty, k, [true; 256]);
    }
    chunk.light = world.chunks.remove(&k).and_then(|previous| previous.light);
    world.chunks.insert(k, chunk);
    world.lights.remove(&k);
    Ok(())
}
/// Presentation consumes validated authority light only; it never calculates it.
pub(crate) fn apply_light(
    world: &mut Terrain,
    physical: Option<u64>,
    data: crate::lighting_wire::Packet,
) -> Result<(), String> {
    data.validate()?;
    let k = IVec2::from_array(data.key);
    if physical != Some(data.terrain_revision)
        || world
            .lights
            .get(&k)
            .is_some_and(|old| old.revision >= data.revision)
    {
        return Ok(());
    }
    let Some(chunk) = world.chunks.get_mut(&k) else {
        return Ok(());
    };
    if chunk.light_preview.is_empty()
        && world
            .lights
            .get(&k)
            .is_some_and(|old| old.runs == data.runs)
    {
        world.lights.insert(k, data);
        return Ok(());
    }
    let mut levels = Vec::with_capacity(65536);
    for &(count, level) in &data.runs {
        levels.extend(std::iter::repeat_n(level, count as usize));
    }
    let mut changed = std::array::from_fn(|i| {
        let start = i * 256;
        let end = start + 256;
        let new = &levels[start..end];
        chunk.light.as_ref().map_or_else(
            || new.iter().any(|&light| light != 0),
            |previous| &previous[start..end] != new,
        )
    });
    for (i, preview) in chunk.light_preview.drain() {
        changed[i / 256] |= preview != levels[i];
    }
    chunk.light = Some(levels.into_boxed_slice());
    dirty_mesh_columns(&mut world.dirty, k, changed);
    world.lights.insert(k, data);
    Ok(())
}
fn coalesce_snapshots(messages: &mut Vec<ServerMessage>, player: PlayerId) {
    let mut newer = None;
    messages.reverse();
    messages.retain(|message| match message {
        ServerMessage::WorldReset { .. } => {
            newer = None;
            true
        }
        ServerMessage::Snapshot { tick, you, .. } if you.id == player => {
            let current = (*tick, you.health > 0.);
            if newer.is_some_and(|(tick, alive)| tick >= current.0 && alive == current.1) {
                false
            } else {
                newer = Some(current);
                true
            }
        }
        _ => true,
    });
    messages.reverse();
}

#[allow(clippy::too_many_arguments)] // Bevy resources; headless UI tests omit the renderer.
pub fn receive(
    mut client: ResMut<Client>,
    mut game: ResMut<Session>,
    mut world: ResMut<Terrain>,
    mut camera: Single<(&mut Transform, &mut Player)>,
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut notices: crate::messages_ui::Incoming,
    locale: Res<crate::i18n::I18n>,
    mut landscape: Option<ResMut<crate::render::Landscape>>,
) {
    if !client.connected {
        if let Some(result) = client.poll_reconnect() {
            match result {
                Ok((new_client, welcome)) => {
                    let resume_playing =
                        client.reconnect.as_ref().is_some_and(|r| r.resume_playing);
                    let remote = client.remote.clone();
                    commands.queue(move |world: &mut World| {
                        let current = world.resource::<Client>();
                        if current.connected
                            || current.remote != remote
                            || current.reconnect.is_none()
                        {
                            return;
                        }
                        let resume_playing =
                            resume_playing && world.resource::<Session>().page == Page::Pause;
                        crate::world_session::reenter(world, new_client, welcome, resume_playing);
                    });
                }
                Err(error) => {
                    client.reconnect = None;
                    game.notice = error;
                }
            }
        }
        return;
    }
    if let Some(error) = client.send_error.take() {
        client.connection_lost(&mut game, &locale, error);
        return;
    }
    let mut messages = std::mem::take(&mut client.incoming);
    let Some(io) = &mut client.io else { return };
    match io.receive() {
        Ok(m) => {
            if !m.is_empty() {
                client.received = Instant::now();
            }
            messages.extend(m)
        }
        Err(e) => {
            client.connection_lost(&mut game, &locale, format!("Disconnected: {e}"));
            return;
        }
    }
    if client.received.elapsed() > SERVER_TIMEOUT {
        client.connection_lost(&mut game, &locale, locale.text("ui-server-timeout"));
        return;
    }
    coalesce_snapshots(&mut messages, client.id);
    for m in messages {
        match m {
            ServerMessage::Pong { nonce } => {
                let now = client.rtt.now();
                client.rtt.receive(nonce, now);
            }
            ServerMessage::WorldReset { tick } => {
                client.moving.clear();
                client.settled.clear();
                world.moving = Default::default();
                client.prediction = Default::default();
                client.avatar = None;
                client.others.clear();
                client.world_resets = client.world_resets.saturating_add(1);
                if let Some(scene) = &mut landscape {
                    scene.reset(&mut commands);
                }
                client.tick = tick;
                client.revisions.clear();
                client.pending.clear();
                client.move_sounds.clear();
                client.blast_effects.clear();
                client.reset_view = true;
                client.input = Input::default();
                client.dig_pressed = false;
                world.dirty = world.chunks.keys().copied().collect();
                world.meshing.clear();
                world.chunks.clear();
                world.lights.clear();
                world.edits.clear();
                game.bench = Default::default();
                game.clothing_open = false;
                game.intro = None;
                game.resume();
            }
            ServerMessage::MovingBlocks {
                tick,
                active,
                settled,
            } => {
                if active.iter().chain(settled.iter()).any(|s| !s.valid()) {
                    game.notice = "Invalid moving-block snapshot".into();
                    client.connected = false;
                    continue;
                }
                world.moving = crate::moving_blocks::colliders(&active);
                client.moving = active;
                client.settled = settled;
                client.moving_tick = tick;
            }
            ServerMessage::Snapshot {
                debug_access,
                movement,
                stats,
                rules,
                lightning,
                game_time,
                weather,
                environment,
                tick,
                elapsed,
                you,
                others,
                creatures,
                burning,
                thermometers,
                pickables,
                projectiles,
                workbench,
                furnace,
                chest,
                ..
            } => {
                if you.id != client.id {
                    continue;
                }
                if tick < client.tick {
                    continue;
                }
                client.tick = tick;
                client.debug_access = debug_access;
                game.stats = stats;
                game.rules = rules;
                let snap_camera = client.reset_view || (game.health <= 0. && you.health > 0.);
                if let Some(seed) = movement {
                    client.prediction.reconcile(
                        seed,
                        &world,
                        bevy::platform::time::Instant::now(),
                        snap_camera,
                        you.yaw,
                    );
                }
                if client.reset_view {
                    game.selected = you.selected as usize;
                    camera.1.yaw = you.yaw;
                    camera.1.pitch = you.pitch;
                    camera.0.rotation = Quat::from_euler(EulerRot::YXZ, you.yaw, you.pitch, 0.);
                    client.reset_view = false;
                }
                game.elapsed = elapsed;
                game.game_time = game_time;
                game.lightning = lightning;
                game.environment = environment.clone();
                world.set_environment(environment);
                world.weather = weather.clone();
                game.weather = weather;
                client.avatar = Some(AvatarTarget::from(&you));
                game.inventory = you.inventory;
                client.snapshot_acknowledged = you.acknowledged;
                game.personal_crafting = you.personal_crafting;
                client.aim = you.aim;
                client.ranged = you.ranged;
                game.clothes = you.clothes;
                game.vitals = you.vitals;
                game.metabolism = you.metabolism;
                game.sickness = you.sickness;
                game.sleep = you.sleep;
                if game.sleep.as_ref().is_some_and(super::sleep::View::blocked) {
                    camera.1.yaw = you.yaw;
                    camera.1.pitch = you.pitch;
                    camera.0.rotation = Quat::from_euler(EulerRot::YXZ, you.yaw, you.pitch, 0.);
                }
                if game
                    .sickness
                    .as_ref()
                    .is_some_and(|s| s.look_order.is_some())
                {
                    camera.1.pitch = you.pitch;
                    camera.0.rotation =
                        Quat::from_euler(EulerRot::YXZ, camera.1.yaw, you.pitch, 0.);
                }
                game.life = you.life;
                if let Some(position) = game.bench.position {
                    if let Some(chest) =
                        chest.filter(|v| v.target.cell == position && game.bench.chest)
                    {
                        game.bench.target = Some(chest.target);
                        game.chest = chest.chest;
                    } else if let Some(furnace) =
                        furnace.filter(|v| v.target.cell == position && game.bench.furnace)
                    {
                        game.bench.target = Some(furnace.target);
                        game.furnace = furnace.furnace;
                    } else if let Some(workbench) =
                        workbench.filter(|v| v.target.cell == position && !game.bench.furnace)
                    {
                        game.bench.target = Some(workbench.target);
                        game.crafting = workbench.table;
                    } else if game.page == Page::Craft {
                        game.resume();
                    }
                } else {
                    game.crafting = game.personal_crafting.clone();
                }
                game.health = you.health;
                game.food = you.food;
                game.air = you.air;
                game.mining = you.mining.map(|(p, n)| (IVec3::from_array(p), n));
                game.poking = you.poking;
                game.dig_time = you.dig_time;
                if game.intro.is_none() && game.health > 0. {
                    camera.1.motion.push(
                        Vec3::from_array(you.position),
                        tick,
                        Instant::now(),
                        snap_camera,
                    );
                    if snap_camera {
                        camera.1.bob = Default::default();
                        camera.0.translation = Vec3::from_array(you.position);
                    }
                } else {
                    camera.1.motion = Default::default();
                }
                client.others = others;
                client.creatures = creatures;
                client.burning = burning;
                client.thermometers = thermometers;
                client.pickables = pickables;
                client.projectiles = projectiles;
            }
            ServerMessage::Chunk(data) => {
                let k = IVec2::from_array(data.key);
                let revision = data.revision;
                if client.revisions.get(&k).is_some_and(|r| *r > revision) {
                    continue;
                }
                if let Err(e) = apply_chunk(&mut world, data) {
                    game.notice = e;
                    client.connected = false;
                    game.playing = false;
                    break;
                }
                client.revisions.insert(k, revision);
            }
            ServerMessage::ChunkLight(data) => {
                let k = IVec2::from_array(data.key);
                if let Err(e) = apply_light(&mut world, client.revisions.get(&k).copied(), data) {
                    game.notice = e;
                    client.connected = false;
                    game.playing = false;
                    break;
                }
            }
            ServerMessage::Result {
                sequence,
                accepted,
                reason,
            } => {
                if let Some(receipt) = client.tracked.get_mut(&sequence) {
                    *receipt = Some(accepted);
                }
                if client.move_sounds.remove(&sequence) && accepted && game.sound {
                    sound(&mut commands, &assets, "imported/Audio/UI/ItemMoved.wav");
                }
                if !accepted {
                    game.notice = crate::voltage_ui::rejection(&reason, &locale)
                        .unwrap_or_else(|| format!("Server rejected action: {reason}"));
                }
            }
            ServerMessage::OpenChest(p) => {
                game.open_bench(3);
                game.bench.position = Some(p);
                game.bench.chest = true;
                if game.sound {
                    sound(&mut commands, &assets, "imported/Audio/UI/ButtonClick.wav");
                }
            }
            ServerMessage::OpenBench(p) => {
                game.open_bench(3);
                game.bench.position = Some(p);
            }
            ServerMessage::OpenFurnace(p) => {
                game.open_bench(3);
                game.bench.position = Some(p);
                game.bench.furnace = true;
            }
            ServerMessage::Lightning(view) => client.lightning_events.push(view),
            ServerMessage::MaterialSound(sound) => client.material_sounds.push(sound),
            ServerMessage::HitValue(value) => client.hit_values.push(value),
            ServerMessage::Saved { .. } => client.saves_received += 1,
            ServerMessage::BlastEffect(effect) => client.blast_effects.push(effect),
            ServerMessage::DebrisBatch(events) => client
                .blast_effects
                .extend(events.into_iter().map(crate::blast::Effect::Debris)),
            ServerMessage::Notification(text) => {
                notices
                    .queue
                    .display(notices.time.elapsed_secs_f64(), text.clone(), true);
                game.notice = text;
                if game.sound {
                    sound(&mut commands, &assets, "imported/Audio/UI/Message.wav");
                }
            }
            ServerMessage::VitalNotice {
                text,
                notify,
                blinking,
            } => {
                notices
                    .queue
                    .display(notices.time.elapsed_secs_f64(), text.clone(), blinking);
                game.notice = text;
                if notify && game.sound {
                    sound(&mut commands, &assets, "imported/Audio/UI/Message.wav");
                }
            }
            ServerMessage::SleepNotice {
                reason,
                blinking,
                notify,
            } => {
                let text = crate::sleep_ui::notice(reason, &locale);
                notices
                    .queue
                    .display(notices.time.elapsed_secs_f64(), text.clone(), blinking);
                game.notice = text;
                if notify && game.sound {
                    sound(&mut commands, &assets, "imported/Audio/UI/Message.wav");
                }
            }
            ServerMessage::TimeNotice(period) => {
                let text = crate::time_controls::notice(period, &locale);
                notices
                    .queue
                    .display(notices.time.elapsed_secs_f64(), text.clone(), false);
                game.notice = text;
            }
            ServerMessage::CreatureNotice(crate::eggs::Notice::TooManyCreatures) => {
                let text = locale.text("ui-too-many-creatures");
                notices
                    .queue
                    .display(notices.time.elapsed_secs_f64(), text.clone(), true);
                game.notice = text;
            }
            ServerMessage::WeaponNotice(reason) => {
                let text = crate::weapon_view::notice(reason, &locale);
                notices
                    .queue
                    .display(notices.time.elapsed_secs_f64(), text.clone(), true);
                game.notice = text;
            }
            ServerMessage::PhysiologyNotice(reason) => {
                let (text, blinking, notify) = crate::food_view::notice(reason, &locale);
                notices
                    .queue
                    .display(notices.time.elapsed_secs_f64(), text.clone(), blinking);
                game.notice = text;
                if notify && game.sound {
                    sound(&mut commands, &assets, "imported/Audio/UI/Message.wav");
                }
            }
            ServerMessage::Effect(kind) if game.sound => sound(
                &mut commands,
                &assets,
                match kind.as_str() {
                    "crushed" => "imported/Audio/Crushed.wav",
                    "experience" => "imported/Audio/ExperienceCollected.wav",
                    "water_splash" => "imported/Audio/Splashes/Splash1.wav",
                    "magma_splash" | "sizzle" => "imported/Audio/Sizzles/Sizzle1.wav",
                    _ => "imported/Audio/BlockPlaced.wav",
                },
            ),
            ServerMessage::Error(e) => {
                game.notice = e;
                game.playing = false;
            }
            _ => {}
        }
    }
}
pub fn send_input(
    time: Res<Time>,
    game: Res<Session>,
    mut client: ResMut<Client>,
    world: Option<Res<Terrain>>,
    mut camera: Option<Single<&mut Transform, With<Player>>>,
) {
    if !client.connected {
        return;
    }
    let now = client.rtt.now();
    if let Some(nonce) = client.rtt.probe(now)
        && let Some(io) = &mut client.io
    {
        let _ = io.send(&ClientMessage::Ping { nonce });
    }
    if let (Some(world), Some(camera)) = (&world, &mut camera) {
        let enabled = game.playing
            && game.health > 0.
            && game.intro.is_none()
            && !game.sleep.as_ref().is_some_and(super::sleep::View::blocked);
        let input = client.input.clone();
        if let Some(position) =
            client
                .prediction
                .advance(world, &input, bevy::platform::time::Instant::now(), enabled)
        {
            camera.translation = position;
        }
        client.input.prediction_frame = client.prediction.frame();
    }
    client.send_elapsed += time.delta_secs();
    if client.send_elapsed < DT {
        return;
    }
    client.send_elapsed = client.send_elapsed.rem_euclid(DT);
    let mut input = client.input.clone();
    input.dig |= std::mem::take(&mut client.dig_pressed);
    let result = (|| -> Result<(), String> {
        client.send(Intent::Input(input))?;
        while let Some(intent) = client.pending.pop_front() {
            client.send(intent)?;
        }
        Ok(())
    })();
    client.input.aim_started = false;
    client.input.cancel_aim = false;
    client.input.jump = false;
    client.input.toggle_flight = false;
    client.input.toggle_crouch = false;
    client.input.use_item = false;
    // Let receive report a transport failure and release the cursor on the next frame.
    if let Err(error) = result {
        client.send_error = Some(error);
    }
}
pub fn checkpoint(
    mut client: ResMut<Client>,
    mut game: ResMut<Session>,
    mut closes: MessageReader<bevy::window::WindowCloseRequested>,
    mut exits: MessageReader<AppExit>,
) {
    if game.save_now || closes.read().count() > 0 || exits.read().count() > 0 {
        client.queue(Intent::Save);
        game.save_now = false;
    }
}
#[derive(Clone, Copy)]
pub struct AvatarTarget {
    pub eye: Vec3,
    yaw: f32,
    crouch: f32,
    pub dead: bool,
    flying: bool,
}
impl From<&PlayerView> for AvatarTarget {
    fn from(view: &PlayerView) -> Self {
        Self {
            eye: Vec3::from_array(view.position),
            yaw: view.yaw,
            crouch: view.crouch,
            dead: view.health <= 0.,
            flying: view.flying,
        }
    }
}
impl AvatarTarget {
    fn feet(self) -> Vec3 {
        self.eye - crate::locomotion::eye_offset(self.crouch, self.yaw)
    }
}

impl Client {
    pub fn terrain_center(&self) -> Option<IVec2> {
        self.avatar
            .map(|target| crate::terrain::key(target.eye.floor().as_ivec3()))
    }

    pub fn avatar_layers<'a>(
        &'a self,
        game: &'a Session,
        id: PlayerId,
    ) -> Option<&'a [Vec<u32>; 4]> {
        if id == self.id {
            self.avatar.filter(|v| v.dead).map(|_| &game.clothes.layers)
        } else {
            self.others
                .iter()
                .find(|v| v.id == id)
                .map(|v| &v.clothes.layers)
        }
    }
}

#[derive(Component)]
pub struct PlayerAvatar(pub PlayerId);

#[derive(Component)]
pub struct AvatarPose {
    feet: Vec3,
    yaw: Quat,
    phase: f32,
    stride: f32,
    fall: f32,
}

impl AvatarPose {
    fn new(target: AvatarTarget) -> Self {
        Self {
            feet: target.feet(),
            yaw: Quat::from_rotation_y(target.yaw),
            phase: 0.,
            stride: 0.,
            fall: 0.,
        }
    }

    fn advance(&mut self, target: AvatarTarget, dt: f32) -> Transform {
        let blend = (dt * 15.).min(1.);
        let previous = self.feet;
        let next = target.feet();
        let teleported = previous.distance_squared(next) > 16.;
        self.feet = if teleported {
            next
        } else {
            previous.lerp(next, blend)
        };
        self.yaw = self.yaw.slerp(Quat::from_rotation_y(target.yaw), blend);
        let distance = if teleported || target.dead || target.flying {
            0.
        } else {
            (self.feet - previous).xz().length()
        };
        self.phase = (self.phase + distance * 4.).rem_euclid(std::f32::consts::TAU);
        let stride = (distance / dt.max(0.001) * 0.2).min(1.);
        self.stride += blend * (stride - self.stride);
        self.fall = if target.dead {
            (self.fall + dt * 3.).min(1.)
        } else {
            0.
        };
        let fall = self.fall * self.fall;
        let tilt = Quat::from_rotation_x(fall * std::f32::consts::FRAC_PI_2);
        let pivot = self.yaw * Vec3::NEG_Z * (0.5 * crate::locomotion::HEIGHT * fall);
        Transform::from_translation(self.feet + pivot + Vec3::Y * (0.22 * fall))
            .with_rotation(self.yaw * tilt)
    }

    pub fn light_probe(&self) -> IVec3 {
        (self.feet + Vec3::Y * 0.8).floor().as_ivec3()
    }

    pub fn swing(&self) -> f32 {
        self.phase.sin() * self.stride * (1. - self.fall)
    }
}

pub fn avatars(
    mut commands: Commands,
    client: Res<Client>,
    time: Res<Time>,
    mut avatars: Query<(Entity, &PlayerAvatar, &mut AvatarPose, &mut Transform)>,
) {
    let mut targets: std::collections::BTreeMap<_, _> = client
        .others
        .iter()
        .map(|view| (view.id, AvatarTarget::from(view)))
        .collect();
    if let Some(own) = client.avatar.filter(|target| target.dead) {
        targets.insert(client.id, own);
    }
    for (entity, id, mut pose, mut transform) in &mut avatars {
        if let Some(target) = targets.remove(&id.0) {
            *transform = pose.advance(target, time.delta_secs());
        } else {
            commands.entity(entity).despawn();
        }
    }
    for (id, target) in targets {
        let pose = AvatarPose::new(target);
        commands.spawn((
            PlayerAvatar(id),
            Visibility::Visible,
            Transform::from_translation(pose.feet).with_rotation(pose.yaw),
            pose,
        ));
    }
}

#[cfg(test)]
#[test]
fn avatar_walks_falls_and_hides_its_body_on_respawn() {
    use bevy::time::TimeUpdateStrategy;
    let mut owner = Welcome::menu().you;
    owner.id = 1;
    owner.health = 1.;
    let mut remote = owner.clone();
    remote.id = 2;
    let mut client = Client::dormant();
    client.id = owner.id;
    client.avatar = Some(AvatarTarget::from(&owner));
    client.others.push(remote.clone());
    let mut app = App::new();
    app.add_plugins(bevy::time::TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            50,
        )))
        .insert_resource(client)
        .add_systems(Update, avatars);
    app.update();
    let mut query = app
        .world_mut()
        .query::<(&PlayerAvatar, &AvatarPose, &Transform)>();
    assert_eq!(query.single(app.world()).unwrap().0.0, remote.id);

    remote.position[0] += 0.3;
    owner.health = 0.;
    {
        let mut client = app.world_mut().resource_mut::<Client>();
        client.avatar = Some(AvatarTarget::from(&owner));
        client.others[0] = remote;
    }
    app.update();
    let (_, gait, _) = query
        .iter(app.world())
        .find(|(id, _, _)| id.0 == 2)
        .unwrap();
    assert!(gait.swing().abs() > 0.1);
    for _ in 0..10 {
        app.update();
    }
    let (_, _, corpse) = query
        .iter(app.world())
        .find(|(id, _, _)| id.0 == 1)
        .unwrap();
    assert!(corpse.up().y.abs() < 0.01);
    owner.health = 1.;
    app.world_mut().resource_mut::<Client>().avatar = Some(AvatarTarget::from(&owner));
    app.update();
    assert_eq!(query.single(app.world()).unwrap().0.0, 2);
}

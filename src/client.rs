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
    terrain::{Chunk, Terrain},
};
use bevy::prelude::*;
use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    fs,
    path::Path,
    time::{Duration, Instant},
};
#[cfg(test)]
#[path = "network_timing_tests.rs"]
mod network_timing_tests;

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
    pub id: PlayerId,
    pub sequence: u64,
    pub snapshot_acknowledged: u64,
    pub tick: u64,
    pub input: Input,
    pub aim: Option<crate::weapon_aim::View>,
    pub ranged: Option<crate::weapon_aim::Statistics>,
    pub others: Vec<PlayerView>,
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
            id: 0,
            sequence: 0,
            snapshot_acknowledged: 0,
            tick: 0,
            input: Input::default(),
            aim: None,
            ranged: None,
            others: Vec::new(),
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
                                id: player,
                                sequence,
                                snapshot_acknowledged: sequence,
                                tick,
                                input,
                                aim: welcome.you.aim.clone(),
                                ranged: welcome.you.ranged.clone(),
                                others: Vec::new(),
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
    let mut chunk = Chunk::empty();
    let mut i = 0;
    for (length, value) in data.runs {
        for _ in 0..length {
            chunk.set_value((i / 256) % 16, i % 256, i / 4096, value);
            i += 1;
        }
    }
    chunk.climate.copy_from_slice(&data.climate);
    // A terrain revision can precede its settled light packet, especially while
    // fluids keep editing cells. Retain the last authoritative light for display
    // instead of flashing the entire chunk black. Packet metadata is invalidated
    // below; only a matching new revision can replace this presentation cache.
    if let Some(previous) = world.chunks.get(&k) {
        // Only changed solid->air cells receive an estimate. Read the immutable
        // previous authority cache, never another estimate: no client flood fill,
        // invented sunlight, terrain/gameplay writes or propagation chains.
        for x in 0..16 {
            for z in 0..16 {
                for y in 0..256 {
                    if chunk.id(x, y, z) != 0 {
                        continue;
                    }
                    let index = (y + 256 * (x + 16 * z)) as usize;
                    if previous.id(x, y, z) == 0 {
                        if let Some(&light) = previous.light_preview.get(&index) {
                            chunk.light_preview.insert(index, light);
                        }
                        continue;
                    }
                    let p = IVec3::new(k.x * 16 + x, y, k.y * 16 + z);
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
                        let value = world.value(q);
                        if crate::lighting::data().items[(value & 1023) as usize].transparent {
                            world.light_at(q).saturating_sub(1)
                        } else {
                            0
                        }
                    })
                    .max()
                    .unwrap_or(0);
                    if light > world.light_at(p) {
                        chunk.light_preview.insert(index, light);
                    }
                }
            }
        }
    }
    chunk.light = world.chunks.remove(&k).and_then(|previous| previous.light);
    world.chunks.insert(k, chunk);
    world.lights.remove(&k);
    for x in -1..=1 {
        for z in -1..=1 {
            world.dirty.insert(k + IVec2::new(x, z));
        }
    }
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
        || !world.chunks.contains_key(&k)
        || world
            .lights
            .get(&k)
            .is_some_and(|old| old.revision >= data.revision)
    {
        return Ok(());
    }
    let mut levels = Vec::with_capacity(65536);
    for &(count, level) in &data.runs {
        levels.extend(std::iter::repeat_n(level, count as usize));
    }
    let chunk = world.chunks.get_mut(&k).expect("validated light chunk");
    chunk.light = Some(levels.into_boxed_slice());
    chunk.light_preview.clear();
    // Relighting changes colors without changing the observed block revision.
    for x in -1..=1 {
        for z in -1..=1 {
            world.dirty.insert(k + IVec2::new(x, z));
        }
    }
    world.lights.insert(k, data);
    Ok(())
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
            client.connected = false;
            game.playing = false;
            game.page = Page::Pause;
            game.notice = format!("Disconnected: {e}");
            return;
        }
    }
    if client.received.elapsed() > Duration::from_secs(15) {
        client.connected = false;
        game.playing = false;
        game.page = Page::Pause;
        game.notice = "Server timed out".into();
        return;
    }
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
                world.dirty = world.chunks.keys().copied().collect();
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
                    "pickup" => "imported/Audio/PickableCollected.wav",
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
    let input = client.input.clone();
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
    if !game.survival || !client.input.active {
        client.input.dig = false;
    }
    // Let receive report a transport failure and release the cursor on the next frame.
    if result.is_err() {
        client.received = Instant::now() - Duration::from_secs(16);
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
#[derive(Component)]
pub struct RemotePlayer(pub PlayerId);
pub fn avatars(
    mut commands: Commands,
    client: Res<Client>,
    time: Res<Time>,
    mut avatars: Query<(Entity, &RemotePlayer, &mut Transform)>,
) {
    for (entity, id, mut t) in &mut avatars {
        if let Some(v) = client.others.iter().find(|v| v.id == id.0) {
            let target =
                Vec3::from_array(v.position) - crate::locomotion::eye_offset(v.crouch, v.yaw);
            t.translation = t
                .translation
                .lerp(target, (time.delta_secs() * 15.).min(1.));
            t.rotation = t.rotation.slerp(
                Quat::from_rotation_y(v.yaw),
                (time.delta_secs() * 15.).min(1.),
            );
        } else {
            commands.entity(entity).despawn();
        }
    }
    for v in &client.others {
        if avatars.iter().any(|(_, id, _)| id.0 == v.id) {
            continue;
        }
        commands.spawn((
            RemotePlayer(v.id),
            Visibility::Visible,
            Transform::from_translation(
                Vec3::from_array(v.position) - crate::locomotion::eye_offset(v.crouch, v.yaw),
            ),
        ));
    }
}

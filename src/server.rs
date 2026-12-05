//! Headless Bevy ServerApp and transports. No window, renderer, audio or assets plugin.
use crate::{authority::Core, protocol::*, server_setup::Service, terrain::key, wire::Wire};
use bevy::{
    app::{ScheduleRunnerPlugin, TerminalCtrlCHandlerPlugin},
    ecs::schedule::SingleThreadedExecutor,
    prelude::*,
};
use std::{
    collections::HashMap,
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub enum ServerIo {
    Tcp(Wire),
    Local {
        tx: SyncSender<ServerMessage>,
        rx: Mutex<Receiver<ClientMessage>>,
    },
}
impl ServerIo {
    pub(crate) fn compress_output(&mut self) {
        if let Self::Tcp(wire) = self {
            wire.compress_output();
        }
    }
    fn backlogged(&self) -> bool {
        matches!(self, Self::Tcp(wire) if wire.backlogged())
    }
    pub(crate) fn receive(&mut self) -> Result<Vec<ClientMessage>, String> {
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
    pub(crate) fn send(&mut self, m: &ServerMessage) -> Result<(), String> {
        match self {
            Self::Tcp(w) => w.send(m).map_err(|e| e.to_string()),
            Self::Local { tx, .. } => tx.try_send(m.clone()).map_err(|e| e.to_string()),
        }
    }
}
/// Coalesce all fragment emissions without weakening either transport's budgets.
fn send_events<'a>(
    io: &mut ServerIo,
    events: impl Iterator<Item = &'a ServerMessage>,
) -> Result<(), String> {
    let mut fragments = Vec::new();
    for message in events {
        if let ServerMessage::BlastEffect(crate::blast::Effect::Debris(event)) = message {
            fragments.push(event.clone());
        } else {
            io.send(message)?;
        }
    }
    for batch in fragments.chunks(512) {
        io.send(&ServerMessage::DebrisBatch(batch.to_vec()))?;
    }
    Ok(())
}
struct Peer {
    known_moving: Option<u64>,
    io: ServerIo,
    id: Option<PlayerId>,
    known: HashMap<IVec2, u64>,
    known_lights: HashMap<IVec2, u64>,
    born: Instant,
    last: Instant,
    ready: bool,
}
impl Peer {
    fn new(io: ServerIo) -> Self {
        Self {
            known_moving: None,
            io,
            id: None,
            known: HashMap::new(),
            known_lights: HashMap::new(),
            born: Instant::now(),
            last: Instant::now(),
            ready: false,
        }
    }
    fn welcome(
        &mut self,
        core: &mut Core,
        name: String,
        token: Option<String>,
    ) -> Result<(), String> {
        let (id, token) = core.join(name, token.as_deref())?;
        if matches!(self.io, ServerIo::Local { .. }) && core.local_owner.is_none() {
            core.local_owner = Some(id);
        }
        self.id = Some(id);
        self.born = Instant::now();
        self.last = Instant::now();
        self.io.send(&ServerMessage::Welcome {
            stats: core.stats_view(id),
            rules: core.rules(),
            lightning: core.simulation.storm().shown.clone(),
            game_time: core.simulation.time().calendar.game_time,
            weather: core.simulation.time().weather.view(),
            environment: core
                .simulation
                .time()
                .calendar
                .view(core.simulation.time().elapsed),
            version: VERSION,
            player: id,
            token,
            seed: core.simulation.seed(),
            flat: core.simulation.flat(),
            survival: core.simulation.survival(),
            tick: core.tick(),
            elapsed: core.simulation.time().elapsed,
            you: core
                .player(id)
                .ok_or("Connected player is missing")?
                .network_view(core.tick(), true),
        })
    }
}
#[derive(Resource)]
pub struct Runtime {
    pub core: Core,
    listener: Option<TcpListener>,
    peers: Vec<Peer>,
    stop: Arc<AtomicBool>,
    ticks_left: Option<u64>,
    pub error: Option<String>,
    _world_lock: WorldLock,
}
/// A single lease covers loading, administration and the running ServerApp.
/// Passing it into Runtime avoids releasing/reacquiring the lock at handoff.
pub struct WorldLock {
    path: std::path::PathBuf,
    _file: std::fs::File,
}
impl WorldLock {
    pub(crate) fn verify(&self, save: &std::path::Path) -> Result<(), String> {
        let parent = save
            .parent()
            .ok_or("Missing save directory")?
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if parent.join(save.file_name().ok_or("Missing save name")?) != self.path {
            return Err("World lock does not belong to this save".into());
        }
        Ok(())
    }
    pub fn acquire(save: &std::path::Path) -> Result<Self, String> {
        let parent = save.parent().ok_or("Missing save directory")?;
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let path = parent
            .canonicalize()
            .map_err(|e| e.to_string())?
            .join(save.file_name().ok_or("Missing save name")?);
        let file = std::fs::File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path.with_extension("lock"))
            .map_err(|e| e.to_string())?;
        file.try_lock()
            .map_err(|e| format!("World is already open by another server: {e}"))?;
        Ok(Self { path, _file: file })
    }
}
impl Runtime {
    pub fn attach_local(&mut self) -> ClientIo {
        let (c_tx, s_rx) = mpsc::sync_channel(256);
        let (s_tx, c_rx) = mpsc::sync_channel(256);
        self.peers.push(Peer::new(ServerIo::Local {
            tx: s_tx,
            rx: Mutex::new(s_rx),
        }));
        ClientIo::Local {
            tx: c_tx,
            rx: Mutex::new(c_rx),
        }
    }
    #[cfg(test)]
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
        Ok(Self {
            core,
            listener,
            peers: Vec::new(),
            stop,
            ticks_left: ticks,
            error: None,
            _world_lock: world_lock,
        })
    }
    /// Keep the listening socket and already authenticated setup connections at
    /// handoff. No second bind, reconnect or client-side world generation.
    pub(crate) fn adopt_listener(&mut self, listener: TcpListener) {
        self.listener = Some(listener);
    }
    pub(crate) fn admit_pending(&mut self, io: ServerIo) {
        self.peers.push(Peer::new(io));
    }
    pub(crate) fn admit(&mut self, io: ServerIo, name: String, token: Option<String>) {
        let mut peer = Peer::new(io);
        match peer.welcome(&mut self.core, name, token) {
            Ok(()) => self.peers.push(peer),
            Err(reason) => {
                let _ = peer.io.send(&ServerMessage::Error(reason));
                if let Some(id) = peer.id {
                    self.core.disconnect(id);
                }
            }
        }
    }
    pub fn address(&self) -> Option<SocketAddr> {
        self.listener.as_ref().and_then(|l| l.local_addr().ok())
    }
    /// Poll ordered transport commands without advancing the simulation clock.
    pub(crate) fn poll_io(&mut self) {
        if let Some(listener) = &self.listener {
            for _ in 0..16 {
                match listener.accept() {
                    Ok((s, _)) if self.peers.len() < 32 => {
                        if let Ok(w) = Wire::new(s) {
                            self.peers.push(Peer::new(ServerIo::Tcp(w)));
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
        for i in 0..self.peers.len() {
            if dead.contains(&i) {
                continue;
            }
            let peer = &mut self.peers[i];
            let messages = match peer.io.receive() {
                Ok(m) => m,
                Err(_) => {
                    dead.push(i);
                    continue;
                }
            };
            if !messages.is_empty() {
                peer.last = Instant::now();
            } else if (peer.id.is_none() && peer.born.elapsed() > Duration::from_secs(5))
                || peer.last.elapsed() > Duration::from_secs(if peer.ready { 30 } else { 60 })
            {
                dead.push(i);
                continue;
            }
            for m in messages {
                let peer = &mut self.peers[i];
                match m {
                    ClientMessage::Hello {
                        version,
                        name,
                        token,
                        compressed_frames,
                    } if peer.id.is_none() => {
                        if version != VERSION {
                            let _ = peer
                                .io
                                .send(&ServerMessage::Error("Protocol version mismatch".into()));
                            dead.push(i);
                            break;
                        }
                        if crate::server_connection::valid_name(&name)
                            && matches!(peer.io, ServerIo::Tcp(_))
                            && let Some(token) = token.as_deref()
                            && let Some(old) = self.stale_peer_for(token, &dead, &goodbyes)
                        {
                            if let Some(id) = self.peers[old].id.take() {
                                self.core.disconnect(id);
                            }
                            dead.push(old);
                        }
                        let peer = &mut self.peers[i];
                        if compressed_frames {
                            peer.io.compress_output();
                        }
                        if let Err(reason) = peer.welcome(&mut self.core, name, token) {
                            let _ = peer.io.send(&ServerMessage::Error(reason));
                            dead.push(i);
                            break;
                        }
                    }
                    ClientMessage::Ping { nonce } if peer.id.is_some() => {
                        if peer.io.send(&ServerMessage::Pong { nonce }).is_err() {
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
        commands.sort_by_key(|(id, seq, _, _, _)| (*id, *seq));
        for (id, sequence, tick, intent, i) in commands {
            if dead.contains(&i) {
                continue;
            }
            let result = self.core.command(id, sequence, tick, intent);
            let reply = ServerMessage::Result {
                sequence,
                accepted: result.is_ok(),
                reason: result.err().unwrap_or_default(),
            };
            if self.peers[i].io.send(&reply).is_err() {
                dead.push(i);
            }
        }
        dead.extend(goodbyes);
        dead.sort_unstable();
        dead.dedup();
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
        self.poll_io();
        if self.core.simulation.restart_requested() {
            match self.core.restart_adventure() {
                Ok(()) => {
                    for peer in &mut self.peers {
                        peer.known.clear();
                        peer.known_lights.clear();
                        peer.known_moving = None;
                        let _ = peer.io.send(&ServerMessage::WorldReset {
                            tick: self.core.tick(),
                        });
                    }
                }
                Err(reason) => {
                    for peer in &mut self.peers {
                        let _ = peer.io.send(&ServerMessage::Error(reason.clone()));
                    }
                }
            }
        }
        self.core.step();
        if let Some(error) = &self.core.simulation_error {
            self.error = Some(error.clone());
            self.stop.store(true, Ordering::Release);
            for peer in &mut self.peers {
                let _ = peer.io.send(&ServerMessage::Error(error.clone()));
            }
            return;
        }
        let events = self.core.simulation.drain_outbox();
        // Peers with overlapping views share the payload built for a revision this tick.
        let mut chunks = HashMap::new();
        let mut lights = HashMap::new();
        let mut dead = Vec::new();
        for (i, peer) in self.peers.iter_mut().enumerate() {
            let Some(id) = peer.id else { continue };
            if !peer.ready {
                continue;
            }
            let sent = (|| -> Result<(), String> {
                send_events(
                    &mut peer.io,
                    events
                        .iter()
                        .filter(|(target, _)| *target == id)
                        .map(|(_, m)| m),
                )?;
                if peer.io.backlogged() {
                    return Ok(());
                }
                peer.io.send(&self.core.snapshot(id))?;
                if peer.io.backlogged() {
                    return Ok(());
                }
                if peer.known_moving != Some(self.core.simulation.moving_state().revision) {
                    let center = Vec3::from_array(
                        self.core
                            .player(id)
                            .ok_or("Connected player is missing")?
                            .view
                            .position,
                    );
                    let near = |set: &crate::moving_blocks::Set| {
                        center.distance_squared(Vec3::from_array(set.position)) <= 128. * 128.
                    };
                    peer.io.send(&ServerMessage::MovingBlocks {
                        tick: self.core.tick(),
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
                    peer.known_moving = Some(self.core.simulation.moving_state().revision);
                }
                if peer.io.backlogged() {
                    return Ok(());
                }
                let center = key(Vec3::from_array(
                    self.core
                        .player(id)
                        .ok_or("Connected player is missing")?
                        .view
                        .position,
                )
                .floor()
                .as_ivec3());
                peer.known
                    .retain(|k, _| (*k - center).abs().max_element() <= VIEW_RADIUS);
                let mut missing = Vec::new();
                for x in -VIEW_RADIUS..=VIEW_RADIUS {
                    for z in -VIEW_RADIUS..=VIEW_RADIUS {
                        let k = center + IVec2::new(x, z);
                        let revision = self
                            .core
                            .simulation
                            .chunk_revisions()
                            .get(&k)
                            .copied()
                            .unwrap_or(0);
                        if peer.known.get(&k) != Some(&revision) {
                            missing.push((x * x + z * z, k, revision));
                        }
                    }
                }
                missing.sort_unstable_by_key(|(d, k, _)| (*d, k.x, k.y));
                for (_, k, revision) in missing.into_iter().take(3) {
                    let message = chunks
                        .entry((k, revision))
                        .or_insert_with(|| ServerMessage::Chunk(self.core.chunk(k)));
                    peer.io.send(message)?;
                    peer.known.insert(k, revision);
                    peer.known_lights.remove(&k);
                    if peer.io.backlogged() {
                        return Ok(());
                    }
                }
                peer.known_lights
                    .retain(|k, _| (*k - center).abs().max_element() <= VIEW_RADIUS);
                let mut light_updates = Vec::new();
                for (&k, &physical) in &peer.known {
                    if physical
                        != self
                            .core
                            .simulation
                            .chunk_revisions()
                            .get(&k)
                            .copied()
                            .unwrap_or(0)
                    {
                        continue;
                    }
                    if let Some(c) = self.core.simulation.lighting().chunks.get(&k.to_array())
                        && peer.known_lights.get(&k) != Some(&c.revision)
                        && self.core.lighting_ready(k.to_array())
                    {
                        light_updates.push(((k - center).length_squared(), k, physical));
                    }
                }
                light_updates.sort_unstable_by_key(|(d, k, _)| (*d, k.x, k.y));
                for (_, k, physical) in light_updates.into_iter().take(3) {
                    let message = lights.entry((k, physical)).or_insert_with(|| {
                        self.core
                            .simulation
                            .lighting()
                            .packet(k.to_array(), physical)
                            .map(ServerMessage::ChunkLight)
                    });
                    if let Some(message @ ServerMessage::ChunkLight(data)) = message.as_ref() {
                        peer.io.send(message)?;
                        peer.known_lights.insert(k, data.revision);
                        if peer.io.backlogged() {
                            break;
                        }
                    }
                }
                Ok(())
            })();
            if sent.is_err() {
                dead.push(i);
            }
        }
        for i in dead.into_iter().rev() {
            if let Some(id) = self.peers[i].id {
                self.core.disconnect(id);
            }
            self.peers.remove(i);
        }
        if self.core.simulation.save_requested() || self.core.tick().is_multiple_of(450) {
            match self.core.save() {
                Ok(()) => {
                    self.core.simulation.acknowledge_save();
                    for p in &mut self.peers {
                        let _ = p.io.send(&ServerMessage::Saved {
                            tick: self.core.tick(),
                        });
                    }
                }
                Err(e) => {
                    eprintln!("Authoritative save failed: {e}");
                    for p in &mut self.peers {
                        let _ =
                            p.io.send(&ServerMessage::Error(format!("Server save failed: {e}")));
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

    pub(crate) fn finish(&self) -> Result<(), String> {
        self.core.save()?;
        self.error.clone().map_or(Ok(()), Err)
    }
}

#[derive(Resource)]
enum Driver {
    Runtime(Box<Runtime>),
    Setup(Service),
}

impl Driver {
    fn stopped(&self) -> bool {
        match self {
            Self::Runtime(runtime) => runtime.stop.load(Ordering::Acquire),
            Self::Setup(service) => service.stopped(),
        }
    }

    fn cycle(&mut self) -> Result<(), String> {
        match self {
            Self::Runtime(runtime) => {
                runtime.cycle();
                Ok(())
            }
            Self::Setup(service) => service.cycle(),
        }
    }

    fn finish(&self) -> Result<(), String> {
        match self {
            Self::Runtime(runtime) => runtime.finish(),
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

fn save_on_exit(driver: Res<Driver>, mut exits: MessageReader<AppExit>, shutdown: Res<Shutdown>) {
    if exits.read().next().is_some() {
        shutdown.record(
            driver
                .finish()
                .and_then(|()| shutdown.error.clone().map_or(Ok(()), Err)),
        );
    }
}

pub fn run(runtime: Runtime, dedicated: bool) -> Result<(), String> {
    drive(Driver::Runtime(Box::new(runtime)), dedicated)
}

pub(crate) fn run_setup(service: Service) -> Result<(), String> {
    drive(Driver::Setup(service), true)
}

fn drive(driver: Driver, dedicated: bool) -> Result<(), String> {
    let shutdown = Shutdown::default();
    let mut app = App::new();
    app.add_plugins(
        MinimalPlugins.set(ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(
            1. / HZ,
        ))),
    )
    .insert_resource(Time::<Fixed>::from_hz(HZ))
    .insert_resource(driver)
    .insert_resource(shutdown.clone())
    .add_systems(FixedUpdate, update)
    // The driver enters authority schedules that also need the compute pool.
    .edit_schedule(FixedUpdate, |schedule| {
        schedule.set_executor(SingleThreadedExecutor::new());
    })
    .add_systems(Last, save_on_exit);
    if dedicated {
        app.add_plugins(TerminalCtrlCHandlerPlugin);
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
    Local {
        tx: SyncSender<ClientMessage>,
        rx: Mutex<Receiver<ServerMessage>>,
    },
}
impl ClientIo {
    #[cfg(feature = "client")]
    pub fn remote_address(&self) -> Option<SocketAddr> {
        match self {
            Self::Tcp(wire) => wire.peer_addr().ok(),
            Self::Local { .. } => None,
        }
    }
    pub fn connect(address: SocketAddr) -> Result<Self, String> {
        let socket = TcpStream::connect_timeout(&address, Duration::from_secs(5))
            .map_err(|e| e.to_string())?;
        let mut wire = Wire::new(socket).map_err(|e| e.to_string())?;
        wire.allow_compressed_input();
        Ok(Self::Tcp(wire))
    }
    pub fn send(&mut self, m: &ClientMessage) -> Result<(), String> {
        match self {
            Self::Tcp(w) => w.send(m).map_err(|e| e.to_string()),
            Self::Local { tx, .. } => tx.try_send(m.clone()).map_err(|e| e.to_string()),
        }
    }
    pub fn receive(&mut self) -> Result<Vec<ServerMessage>, String> {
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
                        Err(TryRecvError::Disconnected) => return Err("Server disconnected".into()),
                    }
                }
                Ok(result)
            }
        }
    }
}
pub struct LocalHost {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Result<(), String>>>,
}
impl LocalHost {
    #[cfg(test)]
    pub fn start(
        core: Core,
        bind: Option<SocketAddr>,
    ) -> Result<(Self, ClientIo, Option<String>), String> {
        let lease = WorldLock::acquire(&core.storage.save)?;
        Self::with_lock(core, bind, lease)
    }
    pub fn with_lock(
        core: Core,
        bind: Option<SocketAddr>,
        lease: WorldLock,
    ) -> Result<(Self, ClientIo, Option<String>), String> {
        let resume = core
            .local_owner
            .and_then(|id| core.player(id))
            .map(|a| a.token.clone());
        let stop = Arc::new(AtomicBool::new(false));
        let mut runtime = Runtime::with_lock(core, bind, stop.clone(), None, lease)?;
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
mod fragment_transport_tests {
    use super::*;
    #[test]
    fn fragment_batch_preserves_1025_emissions_on_both_transports() {
        let source: Vec<_> = (1..=1025)
            .map(|id| {
                ServerMessage::BlastEffect(crate::blast::Effect::Debris(
                    crate::block_debris::Emission {
                        id,
                        value: 3,
                        position: [0.5, 66.5, 1.5],
                        at: 1.,
                        seed: id as u32,
                        spec: crate::block_debris::Spec {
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
                let listener = TcpListener::bind("127.0.0.1:0").unwrap();
                let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
                let (server, _) = listener.accept().unwrap();
                (
                    ServerIo::Tcp(Wire::new(server).unwrap()),
                    ClientIo::Tcp(Wire::new(client).unwrap()),
                )
            } else {
                let (s_tx, c_rx) = mpsc::sync_channel(256);
                let (c_tx, s_rx) = mpsc::sync_channel(256);
                (
                    ServerIo::Local {
                        tx: s_tx,
                        rx: Mutex::new(s_rx),
                    },
                    ClientIo::Local {
                        tx: c_tx,
                        rx: Mutex::new(c_rx),
                    },
                )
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
                                ServerMessage::BlastEffect(crate::blast::Effect::Debris(e))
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
    }
}

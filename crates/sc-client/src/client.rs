//! Client presentation replica and input sender. The server is the only save/world writer.
use crate::{
    Page,
    Player,
    Session,
    player::sound,
};
mod remote;
use sc_world::{
    locomotion,
    moving_blocks::{self, Set},
    protocol::*,
    terrain::{Chunk, Terrain},
};
use sc_transport::{
    server_connection,
    transport::{ClientIo, LocalHost, is_terrain_message},
};
pub use sc_transport::wire::Traffic;
use bevy::{platform::time::Instant, prelude::*};
use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    fs,
    net::SocketAddr,
    path::Path,
    sync::{Mutex, mpsc},
    time::Duration,
};
#[cfg(test)]
#[path = "network_timing_tests.rs"]
mod network_timing_tests;

const SERVER_TIMEOUT: Duration = Duration::from_secs(25);
const MAX_DEFERRED_TERRAIN: usize = 2048;

#[derive(Default)]
struct HandshakeOptions<'a> {
    token: Option<String>,
    auto_resume: bool,
    manual_resume: bool,
    expected_world: Option<[u8; 16]>,
    credentials: Option<&'a Path>,
    join_password: Option<String>,
    allow_mod_download: bool,
    disabled_client_mods: Option<&'a BTreeSet<String>>,
    cancel: Option<&'a std::sync::atomic::AtomicBool>,
}

#[derive(Clone, PartialEq, Eq)]
struct RemoteConnection {
    address: SocketAddr,
    name: String,
    token: String,
    credentials: Option<std::path::PathBuf>,
    disabled_client_mods: BTreeSet<String>,
}

type ReconnectResult = Result<(Client, Welcome), String>;
#[cfg(not(target_arch = "wasm32"))]
type JoinInspection = (
    Option<Vec<u8>>,
    Option<String>,
    Option<[u8; 16]>,
    Vec<sc_world::mods::ClientModMount>,
);

struct Reconnect {
    resume_playing: bool,
    try_at: Instant,
    reply: Option<Mutex<mpsc::Receiver<ReconnectResult>>>,
}

#[derive(Resource)]
pub struct Client {
    pub moving: Vec<Set>,
    pub settled: Vec<Set>,
    pub moving_tick: u64,
    pub rtt: crate::network_timing::RoundTrip,
    pub prediction: sc_world::movement_prediction::Prediction,
    view_radius_limit: i32,
    sent_view: Option<i32>,
    io: Option<ClientIo>,
    _host: Option<LocalHost>,
    remote: Option<RemoteConnection>,
    reconnect: Option<Reconnect>,
    send_error: Option<String>,
    pub id: PlayerId,
    pub world_id: [u8; 16],
    pub chat_token: String,
    pub sequence: u64,
    pub snapshot_acknowledged: u64,
    snapshot_selected: u8,
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    entry_input: Option<u64>,
    pub tick: u64,
    pub input: Input,
    pub view_directed_flight: bool,
    pub seed_terrain_available: bool,
    pub visits: crate::visits::Visits,
    horizon: remote::Remote,
    pub dig_pressed: bool,
    pub can_mount: bool,
    pub protocols: sc_world::protocol_core::View,
    reload_ahead: f32,
    pub riding: Option<sc_world::riding::RidingView>,
    pub compass_target: [f32; 2],
    pub aim: Option<sc_world::weapon_aim::View>,
    pub scope: Option<sc_world::weapon_aim::ScopeView>,
    pub program: Option<(sc_world::protocol::EditTarget, Vec<u8>)>,
    pub signs: Vec<([i32; 3], sc_world::sign::SignData)>,
    pub ranged: Option<sc_world::weapon_aim::Statistics>,
    pub pause_statistics: Option<Box<sc_world::player_statistics::Summary>>,
    pub pause_deaths: Vec<sc_world::player_statistics::Death>,
    pause_statistics_request: u64,
    pub others: Vec<RemotePlayerView>,
    pub shared_map_players: Vec<SharedMapPlayer>,
    shared_map_chunks: Vec<SharedMapChunk>,
    map_changes: Option<VecDeque<IVec2>>,
    pub avatar: Option<AvatarTarget>,
    pub swing: Option<sc_world::slash::View>,
    swing_clock: crate::bridge::SwingClock,
    pub creatures: Vec<CreatureView>,
    creature_wire: sc_world::protocol::creature::Receiver,
    entity_wire: sc_world::protocol::entity::Receiver,
    pub burning: Vec<sc_world::on_fire::View>,
    pub extensions: sc_world::protocol::ExtensionSnapshot,
    pub thermometers: Vec<sc_world::meters::View>,
    pub fuses: Vec<[i32; 3]>,
    pub trails: Vec<sc_world::protocol::TrailView>,
    pub pickables: Vec<sc_world::pickables::Pickable>,
    pub projectiles: Vec<sc_world::projectiles::Projectile>,
    pub blast_effects: Vec<sc_world::blast::Effect>,
    pub lightning_events: Vec<sc_world::lightning::View>,
    pub material_sounds: Vec<sc_world::material_audio::Sound>,
    pub hit_values: Vec<sc_world::hit_values::Emission>,
    pub saves_received: u64,
    incoming: Vec<ServerMessage>,
    deferred_terrain: VecDeque<ServerMessage>,
    pending: VecDeque<Intent>,
    move_sounds: BTreeSet<u64>,
    reported_actions: BTreeSet<u64>,
    tracked: std::collections::BTreeMap<u64, Option<bool>>,
    revisions: HashMap<IVec2, u64>,
    pub terrain_revision: u64,
    send_elapsed: f32,
    received: Instant,
    pub connected: bool,
    pub world_resets: u32,
    reset_view: bool,
}
pub struct Welcome {
    pub world_id: [u8; 16],
    pub creatures: Vec<sc_world::creatures::CreatureDef>,
    pub terrain: Option<std::sync::Arc<sc_world::geography::HeightProgram>>,
    pub mods: Vec<sc_world::mods::ClientModMount>,
    pub stats: Option<sc_world::vital_stats::View>,
    pub rules: sc_world::world_rules::Rules,
    pub lightning: Option<sc_world::lightning::View>,
    pub game_time: f64,
    pub weather: sc_world::weather::View,
    pub environment: sc_world::calendar::View,
    pub seed: u32,
    pub seed_text: String,
    pub flat: bool,
    pub survival: bool,
    pub elapsed: f64,
    pub you: PlayerView,
}
impl Welcome {
    /// Presentation defaults for the disconnected menu; never sent on the wire.
    pub fn menu() -> Self {
        Self {
            world_id: [0; 16],
            creatures: Vec::new(),
            terrain: None,
            mods: Vec::new(),
            stats: None,
            rules: Default::default(),
            lightning: None,
            game_time: 0.,
            weather: sc_world::weather::State::new(0).view(0.),
            environment: sc_world::calendar::State::default().view(0.),
            seed: 0,
            seed_text: String::new(),
            flat: false,
            survival: true,
            elapsed: 0.,
            you: PlayerView {
                can_mount: false,
                riding: None,
                aim: None,
                scope: None,
                ranged: None,
                id: 0,
                name: String::new(),
                female: false,
                skin: String::new(),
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
                slash: None,
                dig_time: 0.,
                acknowledged: 0,
                lightning_strikes: 0,
            },
        }
    }
    pub fn replica(&self, catalog: &sc_world::catalog::Catalog) -> Terrain {
        let mut world = Terrain::with_landform(
            self.seed,
            self.flat,
            self.rules.continent,
            self.terrain.clone(),
        );
        world.replica = true;
        world.set_environment(self.environment.clone());
        world.weather = self.weather.clone();
        world.configure_blocks(catalog);
        world
    }
}
impl Client {
    fn apply_moving(
        &mut self,
        world: &mut Terrain,
        tick: u64,
        active: Vec<Set>,
        settled: Vec<Set>,
    ) -> bool {
        if active.iter().chain(&settled).any(|s| !s.valid()) {
            return false;
        }
        world.moving = moving_blocks::colliders(&active);
        self.moving = active;
        self.settled = settled;
        self.moving_tick = tick;
        true
    }

    pub fn traffic(&self) -> Option<Traffic> {
        self.io.as_ref().and_then(ClientIo::traffic)
    }

    /// Menu-only state: no transport, local ServerApp, world or save writer.
    pub fn dormant() -> Self {
        Self {
            rtt: Default::default(),
            moving: Vec::new(),
            settled: Vec::new(),
            moving_tick: 0,
            prediction: Default::default(),
            view_radius_limit: VIEW_RADIUS,
            sent_view: None,
            io: None,
            _host: None,
            remote: None,
            reconnect: None,
            send_error: None,
            id: 0,
            world_id: [0; 16],
            chat_token: String::new(),
            sequence: 0,
            snapshot_acknowledged: 0,
            snapshot_selected: 0,
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            entry_input: None,
            tick: 0,
            input: Input::default(),
            view_directed_flight: false,
            seed_terrain_available: false,
            visits: Default::default(),
            horizon: Default::default(),
            dig_pressed: false,
            can_mount: false,
            protocols: Default::default(),
            reload_ahead: 0.,
            riding: None,
            compass_target: [0.; 2],
            aim: None,
            scope: None,
            ranged: None,
            pause_statistics: None,
            program: None,
            signs: Vec::new(),
            pause_deaths: Vec::new(),
            pause_statistics_request: 0,
            others: Vec::new(),
            shared_map_players: Vec::new(),
            shared_map_chunks: Vec::new(),
            map_changes: None,
            avatar: None,
            swing: None,
            swing_clock: default(),
            creatures: Vec::new(),
            creature_wire: Default::default(),
            entity_wire: Default::default(),
            burning: Vec::new(),
            extensions: Default::default(),
            thermometers: Vec::new(),
            fuses: Vec::new(),
            trails: Vec::new(),
            pickables: Vec::new(),
            projectiles: Vec::new(),
            blast_effects: Vec::new(),
            lightning_events: Vec::new(),
            material_sounds: Vec::new(),
            hit_values: Vec::new(),
            saves_received: 0,
            incoming: Vec::new(),
            deferred_terrain: VecDeque::new(),
            pending: VecDeque::new(),
            move_sounds: BTreeSet::new(),
            reported_actions: BTreeSet::new(),
            tracked: Default::default(),
            revisions: HashMap::new(),
            terrain_revision: 0,
            send_elapsed: 0.,
            received: Instant::now(),
            connected: false,
            world_resets: 0,
            reset_view: false,
        }
    }
    pub fn connect_local(
        host: LocalHost,
        io: ClientIo,
        profile: Option<(String, bool, String)>,
        resume: Option<String>,
        local_mods: Vec<sc_world::mods::ClientModMount>,
    ) -> Result<(Self, Welcome), String> {
        let profile = profile.unwrap_or_else(|| {
            (
                sc_world::player_profile::default_name(false).into(),
                false,
                sc_world::player_profile::default_skin(false).into(),
            )
        });
        let (client, mut welcome) = Self::handshake(
            io,
            Some(host),
            profile,
            HandshakeOptions {
                token: resume,
                ..Default::default()
            },
        )?;
        welcome.mods = local_mods;
        Ok((client, welcome))
    }
    /// Called by the lifecycle worker or final app drop. Flush requests and observe the
    /// Save result before Goodbye; the owned ServerApp then performs its final
    /// save and joins while still holding the world lease.
    pub fn shutdown(&mut self) -> Result<(), String> {
        self.extensions.clear();
        self.shared_map_players.clear();
        self.shared_map_chunks.clear();
        #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
        if let Some(io @ ClientIo::Web(_)) = &mut self.io {
            let _ = io.send(&ClientMessage::Goodbye);
            self.io = None;
            self.connected = false;
            return Ok(());
        }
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
    pub fn retain_revisions(&mut self, mut keep: impl FnMut(&IVec2) -> bool) {
        self.revisions.retain(|k, _| {
            let retained = keep(k);
            if !retained && let Some(queue) = &mut self.map_changes {
                queue.push_front(*k);
            }
            retained
        });
    }
    pub fn remote(
        address: std::net::SocketAddr,
        name: String,
        credentials: &Path,
    ) -> Result<(Self, Welcome), String> {
        Self::remote_cancellable(address, name, credentials, None)
    }
    pub fn remote_cancellable(
        address: std::net::SocketAddr,
        name: String,
        credentials: &Path,
        cancel: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<(Self, Welcome), String> {
        Self::remote_with_join_password(
            address,
            (name, false, String::new()),
            credentials,
            None,
            true,
            false,
            None,
            None,
            cancel,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn remote_with_join_password(
        address: std::net::SocketAddr,
        profile: (String, bool, String),
        credentials: &Path,
        token: Option<String>,
        auto_resume: bool,
        manual_resume: bool,
        expected_world: Option<[u8; 16]>,
        join_password: Option<String>,
        cancel: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<(Self, Welcome), String> {
        Self::remote_with_options(
            address,
            profile,
            credentials,
            token,
            auto_resume,
            manual_resume,
            expected_world,
            join_password,
            false,
            cancel,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn remote_with_options(
        address: std::net::SocketAddr,
        profile: (String, bool, String),
        credentials: &Path,
        token: Option<String>,
        auto_resume: bool,
        manual_resume: bool,
        expected_world: Option<[u8; 16]>,
        join_password: Option<String>,
        allow_mod_download: bool,
        cancel: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<(Self, Welcome), String> {
        let empty = BTreeSet::new();
        Self::remote_with_client_mods(
            address,
            profile,
            credentials,
            token,
            auto_resume,
            manual_resume,
            expected_world,
            join_password,
            allow_mod_download,
            &empty,
            cancel,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn remote_with_client_mods(
        address: std::net::SocketAddr,
        profile: (String, bool, String),
        credentials: &Path,
        token: Option<String>,
        auto_resume: bool,
        manual_resume: bool,
        expected_world: Option<[u8; 16]>,
        join_password: Option<String>,
        allow_mod_download: bool,
        disabled_client_mods: &BTreeSet<String>,
        cancel: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<(Self, Welcome), String> {
        if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire)) {
            return Err("Connection canceled".into());
        }
        Self::handshake(
            ClientIo::connect(address)?,
            None,
            profile,
            HandshakeOptions {
                token,
                auto_resume,
                manual_resume,
                expected_world,
                credentials: Some(credentials),
                join_password,
                allow_mod_download,
                disabled_client_mods: Some(disabled_client_mods),
                cancel,
            },
        )
    }
    fn handshake(
        mut io: ClientIo,
        host: Option<LocalHost>,
        (name, female, skin): (String, bool, String),
        options: HandshakeOptions<'_>,
    ) -> Result<(Self, Welcome), String> {
        let HandshakeOptions {
            token,
            auto_resume,
            manual_resume,
            expected_world,
            credentials,
            join_password,
            allow_mod_download,
            disabled_client_mods,
            cancel,
        } = options;
        if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire)) {
            return Err("Connection canceled".into());
        }
        #[cfg(not(target_arch = "wasm32"))]
        let (sealed_join_password, used_join_password, discovered_world, mod_mounts) =
            if host.is_none()
                && let Some(cred_path) = credentials
            {
                let empty = BTreeSet::new();
                Self::inspect_for_join(
                    &mut io,
                    cred_path,
                    join_password,
                    allow_mod_download,
                    disabled_client_mods.unwrap_or(&empty),
                    cancel,
                )?
            } else {
                (None, None, None, Vec::new())
            };
        #[cfg(not(target_arch = "wasm32"))]
        if host.is_none()
            && credentials.is_some()
            && let Some(expected) = expected_world
            && discovered_world != Some(expected)
        {
            return Err("Server returned a different world".into());
        }
        #[cfg(target_arch = "wasm32")]
        let (sealed_join_password, discovered_world, mod_mounts): (
            Option<Vec<u8>>,
            Option<[u8; 16]>,
            Vec<sc_world::mods::ClientModMount>,
        ) = {
            let _ = (join_password, allow_mod_download, disabled_client_mods);
            (None, None, Vec::new())
        };
        let token = if auto_resume && token.is_none() {
            #[cfg(not(target_arch = "wasm32"))]
            {
                if let Some((id, dir)) = discovered_world.zip(credentials.and_then(Path::parent)) {
                    server_connection::read_token(
                        &server_connection::world_credentials(dir, id),
                    )?
                } else {
                    None
                }
            }
            #[cfg(target_arch = "wasm32")]
            {
                None
            }
        } else {
            token
        };
        let _ = (discovered_world, manual_resume);
        #[cfg(not(target_arch = "wasm32"))]
        let sent_token = token.clone();
        io.send(&ClientMessage::Hello {
            capabilities: sc_world::extensions::capabilities(),
            version: VERSION,
            name,
            update_name: false,
            female,
            skin,
            token,
            join_password: sealed_join_password,
        })?;
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(10) {
            // Once Hello was sent, drain the bounded handshake even after UI
            // cancellation, so an accepted character's resume token is retained.
            let mut messages = io.receive()?.into_iter();
            if let Some(m) = messages.next() {
                match m {
                    ServerMessage::Welcome {
                        version,
                        world_id,
                        ref token,
                        ..
                    } => {
                        if version != VERSION {
                            return Err("Protocol version mismatch".into());
                        }
                        if let Some(expected) = expected_world
                            && world_id != expected
                        {
                            return Err("Server returned a different world".into());
                        }
                        if let Some(path) = credentials {
                            if let Some(dir) = path.parent() {
                                fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                                let world_path =
                                    server_connection::world_credentials(dir, world_id);
                                sc_core::save::write_atomic(&world_path, token)?;
                            } else {
                                sc_core::save::write_atomic(path, token)?;
                            }
                            #[cfg(not(target_arch = "wasm32"))]
                            if let Some(password) = used_join_password.as_deref() {
                                let _ = server_connection::write_join_password(
                                    path, password,
                                );
                            }
                        }
                        if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire)) {
                            let _ = io.send(&ClientMessage::Goodbye);
                            return Err("Connection canceled".into());
                        }
                        let incoming = messages.collect();
                        let (mut client, mut welcome, _) = Self::accept(io, host, m, incoming)?;
                        welcome.mods = mod_mounts;
                        if let Some(remote) = &mut client.remote {
                            remote.credentials = credentials.map(Path::to_path_buf);
                            if let Some(disabled) = disabled_client_mods {
                                remote.disabled_client_mods = disabled.clone();
                            }
                        }
                        return Ok((client, welcome));
                    }
                    ServerMessage::Error(e) => {
                        #[cfg(not(target_arch = "wasm32"))]
                        if e == "ui-server-join-password-invalid"
                            && let Some(path) = credentials
                        {
                            server_connection::clear_join_password(path);
                        } else if e == "Invalid resume credential"
                            && !manual_resume
                            && let Some(rejected) = sent_token.as_deref()
                            && let Some(id) = discovered_world
                            && let Some(dir) = credentials.and_then(Path::parent)
                        {
                            server_connection::clear_token_if_matches(
                                &server_connection::world_credentials(dir, id),
                                rejected,
                            );
                        }
                        return Err(e);
                    }
                    _ => return Err("Expected server welcome".into()),
                }
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        Err("Server handshake timed out".into())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn resolve_join_mods(
        io: &mut ClientIo,
        credentials: &Path,
        world_mods: &[sc_world::mods::ModSummary],
        allow_mod_download: bool,
        disabled_client_mods: &BTreeSet<String>,
        cancel: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<Vec<sc_world::mods::ClientModMount>, String> {
        let save_root = credentials.parent().filter(|p| !p.as_os_str().is_empty());
        let mut mounts = Vec::new();
        if !world_mods.is_empty() {
            if world_mods.len() > sc_world::mods::MAX_SERVER_MODS {
                return Err("Server advertised too many mods".into());
            }
            let mut seen_ids = BTreeSet::new();
            for summary in world_mods {
                if !sc_world::mods::valid_mod_id(&summary.id)
                    || !sc_world::mods::valid_version(&summary.version)
                    || !sc_world::mods::valid_hash(&summary.content_hash)
                    || !seen_ids.insert(summary.id.as_str())
                {
                    return Err("Server advertised an invalid or duplicate mod entry".into());
                }
            }
            let cache_root = save_root
                .ok_or("Missing save directory for mod cache")?
                .join("mod_cache");
            let mut by_id = HashMap::new();
            let mut uncached = Vec::new();
            for summary in world_mods {
                if let Some(mount) = sc_world::mods::verify_cached_mod(&cache_root, summary) {
                    by_id.insert(summary.id.clone(), mount);
                } else {
                    uncached.push(summary);
                }
            }
            if !uncached.is_empty() && !allow_mod_download {
                let list = uncached
                    .iter()
                    .map(|m| {
                        format!(
                            "{} v{} ({})",
                            m.id,
                            m.version,
                            sc_world::world_browser::format_size(m.size_bytes, 3)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                return Err(format!("ui-server-mod-download-required:{list}"));
            }
            for summary in uncached {
                if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire)) {
                    return Err("Connection canceled".into());
                }
                io.send(&ClientMessage::FetchMod {
                    id: summary.id.clone(),
                    content_hash: summary.content_hash.clone(),
                })?;
                let started = Instant::now();
                let mut fetched = None;
                while started.elapsed() < Duration::from_secs(15) {
                    if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire)) {
                        return Err("Connection canceled".into());
                    }
                    for message in io.receive()? {
                        match message {
                            ServerMessage::Error(error) => return Err(error),
                            ServerMessage::ModBundle {
                                id,
                                content_hash,
                                data,
                            } => {
                                if id != summary.id || content_hash != summary.content_hash {
                                    return Err("Server returned unexpected mod bundle".into());
                                }
                                let bytes = sc_world::mods::decode_base64(&data)?;
                                fetched = Some(sc_world::mods::unpack_client_bundle_to_cache(
                                    &bytes,
                                    &summary.id,
                                    &summary.content_hash,
                                    &cache_root,
                                )?);
                                break;
                            }
                            _ => {}
                        }
                    }
                    if fetched.is_some() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(3));
                }
                let mount = fetched.ok_or("Server mod download timed out")?;
                by_id.insert(summary.id.clone(), mount);
            }
            for summary in world_mods {
                if let Some(mount) = by_id.remove(&summary.id) {
                    mounts.push(mount);
                }
            }
        }
        if let Some(root) = save_root {
            for client_mod in sc_world::mods::discover_enabled_client_only_mods(
                &root.join("mods"),
                disabled_client_mods,
            )? {
                if !mounts.iter().any(|m| m.id == client_mod.id) {
                    mounts.push(client_mod);
                }
            }
        }
        Ok(mounts)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn inspect_for_join(
        io: &mut ClientIo,
        credentials: &Path,
        join_password: Option<String>,
        allow_mod_download: bool,
        disabled_client_mods: &BTreeSet<String>,
        cancel: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<JoinInspection, String> {
        use sc_world::server_management::{JoinAccess, seal_join_password};
        io.send(&ClientMessage::InspectServer { version: VERSION })?;
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(10) {
            if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire)) {
                return Err("Connection canceled".into());
            }
            for message in io.receive()? {
                match message {
                    ServerMessage::Error(error) => return Err(error),
                    ServerMessage::ServerInfo(status) => {
                        if status.version != VERSION {
                            return Err("Protocol version mismatch".into());
                        }
                        if let Some(challenge) = status.challenge {
                            server_connection::trust_key(credentials, challenge.key)?;
                            let world = status.world.ok_or("ui-server-world-missing")?;
                            if world.rules.join_access == JoinAccess::NotAllowed {
                                return Err("ui-server-join-not-allowed".into());
                            }
                            let (sealed, used_password) =
                                if world.rules.join_access == JoinAccess::PasswordRequired {
                                    let password = join_password
                                        .filter(|p| !p.is_empty())
                                        .or_else(|| {
                                            server_connection::read_join_password(
                                                credentials,
                                            )
                                        })
                                        .ok_or("ui-server-join-password-required")?;
                                    (Some(seal_join_password(challenge, &password)?), Some(password))
                                } else {
                                    (None, None)
                                };
                            let mounts = Self::resolve_join_mods(
                                io,
                                credentials,
                                &world.mods,
                                allow_mod_download,
                                disabled_client_mods,
                                cancel,
                            )?;
                            return Ok((sealed, used_password, Some(world.id), mounts));
                        }
                        if credentials.with_extension("public-key").exists() {
                            return Err("ui-server-key-changed".into());
                        }
                        let Some(world) = status.world else {
                            return Ok((None, None, None, Vec::new()));
                        };
                        return match world.rules.join_access {
                            JoinAccess::NotAllowed => Err("ui-server-join-not-allowed".into()),
                            JoinAccess::PasswordRequired => {
                                Err("ui-server-join-password-required".into())
                            }
                            JoinAccess::Allowed => {
                                let mounts = Self::resolve_join_mods(
                                    io,
                                    credentials,
                                    &world.mods,
                                    allow_mod_download,
                                    disabled_client_mods,
                                    cancel,
                                )?;
                                Ok((None, None, Some(world.id), mounts))
                            }
                        };
                    }
                    _ => {}
                }
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        Err("Server handshake timed out".into())
    }

    pub fn accept(
        io: ClientIo,
        host: Option<LocalHost>,
        message: ServerMessage,
        incoming: Vec<ServerMessage>,
    ) -> Result<(Self, Welcome, String), String> {
        let ServerMessage::Welcome {
            signs,
            compass_target,
            resets,
            world_id,
            creatures,
            view_radius_limit,
            view_directed_flight,
            seed_terrain_available,
            terrain,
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
            seed_text,
            flat,
            survival,
            tick,
            elapsed,
            you,
        } = message
        else {
            return Err("Expected server welcome".into());
        };
        if version != VERSION {
            return Err("Protocol version mismatch".into());
        }
        if !rules.continent.valid() || rules.continent.flat() != flat {
            return Err("Invalid server terrain settings".into());
        }
        if let Some(p) = &terrain {
            if flat || !seed_terrain_available {
                return Err("Custom terrain requires a generated, non-flat world".into());
            }
            p.validate()?;
        }
        let terrain = terrain.map(std::sync::Arc::new);
        sc_world::extensions::require_installed(&rules.extensions)?;
        let mut client = Self::dormant();
        client.view_directed_flight = view_directed_flight;
        client.signs = signs;
        client.compass_target = compass_target;
        client.seed_terrain_available = seed_terrain_available;
        client.view_radius_limit = view_radius_limit
            .unwrap_or(VIEW_RADIUS)
            .clamp(3, MAX_VIEW_RADIUS);
        client.remote = io.remote_address().map(|address| RemoteConnection {
            address,
            name: you.name.clone(),
            token: token.clone(),
            credentials: None,
            disabled_client_mods: BTreeSet::new(),
        });
        client.input = Input {
            yaw: you.yaw,
            pitch: you.pitch,
            selected: you.selected,
            ..Default::default()
        };
        client.sequence = you.acknowledged;
        client.snapshot_acknowledged = you.acknowledged;
        client.tick = tick;
        client.id = player;
        client.world_id = world_id;
        client.world_resets = resets;
        if client.remote.is_some() || host.is_some() {
            client.visits.namespace = crate::visits::namespace(
                world_id,
                client.remote.as_ref().map(|r| r.address),
                seed,
                flat,
                rules.continent,
                terrain
                    .as_deref()
                    .map_or([0; 32], sc_world::terrain::landform_hash),
            );
        }
        client.chat_token.clone_from(&token);
        client.can_mount = you.can_mount;
        client.riding = you.riding;
        client.aim = you.aim.clone();
        client.scope = you.scope;
        client.ranged = you.ranged.clone();
        client.snapshot_selected = you.selected;
        client.avatar = Some(AvatarTarget::from(&you));
        client.incoming = incoming;
        client.connected = true;
        client.io = Some(io);
        client._host = host;
        Ok((
            client,
            Welcome {
                world_id,
                creatures,
                terrain,
                mods: Vec::new(),
                stats,
                rules,
                lightning,
                game_time,
                weather,
                environment,
                seed,
                seed_text,
                flat,
                survival,
                elapsed,
                you,
            },
            token,
        ))
    }

    fn connection_lost(&mut self, game: &mut Session, locale: &sc_i18n::i18n::I18n, error: String) {
        self.connected = false;
        self.io = None;
        self.clear_pause_statistics();
        self.input = Input::default();
        self.scope = None;
        self.program = None;
        self.dig_pressed = false;
        self.incoming.clear();
        self.extensions.clear();
        self.deferred_terrain.clear();
        self.horizon.reset();
        self.pending.clear();
        self.tracked.clear();
        self.move_sounds.clear();
        self.reported_actions.clear();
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
            game.notice = connection_error(&error, locale);
        }
    }

    pub fn mesh_radius_limit(&self) -> i32 {
        self.view_radius_limit - 1
    }

    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    pub fn warm_local_entry(&mut self) -> bool {
        let sequence = *self.entry_input.get_or_insert(0);
        sequence != 0 && self.snapshot_acknowledged >= sequence
    }

    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    pub fn finish_local_entry(&mut self) {
        self.entry_input = None;
    }

    pub fn stream_radius(&self) -> i32 {
        self.sent_view
            .unwrap_or(VIEW_RADIUS.min(self.view_radius_limit))
    }

    fn received_chunk(&mut self, world: &Terrain, k: IVec2, revision: u64, observe: bool) {
        self.revisions.insert(k, revision);
        self.map_changed(k);
        self.terrain_revision = self.terrain_revision.wrapping_add(1);
        if observe {
            self.visits.observe(k, &world.chunks[&k]);
        }
    }

    fn request_view_radius(&mut self, options: &crate::options::Options) -> Result<(), String> {
        let chunks = (options.view_distance.mesh_radius() + 1).min(self.view_radius_limit);
        if self.sent_view != Some(chunks)
            && let Some(io) = &mut self.io
        {
            io.send(&ClientMessage::ViewRadius { chunks })?;
            self.sent_view = Some(chunks);
        }
        Ok(())
    }

    pub fn reconnecting(&self) -> bool {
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
                Ok((client, welcome))
                    if client.id == self.id && client.world_id == self.world_id =>
                {
                    Some(Ok((client, welcome)))
                }
                Ok(_) => Some(Err("Server returned a different player on reconnect".into())),
                Err(reason)
                    if matches!(
                        reason.as_str(),
                        "Invalid resume credential"
                            | "Server returned a different world"
                            | sc_world::extensions::INCOMPATIBLE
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
        let expected_world = self.world_id;
        let (send, receive) = mpsc::sync_channel(1);
        let worker = std::thread::Builder::new()
            .name("server-reconnect".into())
            .spawn(move || {
                let result = ClientIo::connect(remote.address).and_then(|io| {
                    Self::handshake(
                        io,
                        None,
                        (remote.name, false, String::new()),
                        HandshakeOptions {
                            token: Some(remote.token),
                            expected_world: Some(expected_world),
                            credentials: remote.credentials.as_deref(),
                            disabled_client_mods: Some(&remote.disabled_client_mods),
                            ..Default::default()
                        },
                    )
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
        let _ = self.try_queue(intent);
    }
    /// Only clients with a map observer collect changes. Unloads go first so
    /// cached light is discarded before the next shared map upload.
    pub fn watch_map_chunks(&mut self, terrain: &Terrain) {
        self.map_changes = Some(terrain.chunks.keys().copied().collect());
    }
    pub fn watching_map_chunks(&self) -> bool {
        self.map_changes.is_some()
    }
    fn map_changed(&mut self, key: IVec2) {
        if let Some(queue) = &mut self.map_changes {
            queue.push_back(key);
        }
    }
    pub fn next_map_change(&mut self) -> Option<IVec2> {
        self.map_changes.as_mut()?.pop_front()
    }
    pub fn take_shared_map_chunks(&mut self) -> Vec<SharedMapChunk> {
        std::mem::take(&mut self.shared_map_chunks)
    }
    pub fn send_shared_map_chunks(&mut self, chunks: Vec<SharedMapChunk>) -> Result<(), String> {
        if self.connected && !chunks.is_empty() {
            self.io.as_mut().ok_or("No active connection")?.send(&ClientMessage::ShareMapChunks(self.world_resets, chunks))?;
        }
        Ok(())
    }
    pub fn try_queue(&mut self, intent: Intent) -> bool {
        if intent.is_creative_command()
            && self.pending.iter().any(|queued| match (&intent, queued) {
                (Intent::ExtensionCommand(a), Intent::ExtensionCommand(b)) => a == b,
                _ => std::mem::discriminant(&intent) == std::mem::discriminant(queued),
            })
        {
            return true;
        }
        if self.connected && self.pending.len() < 64 {
            self.pending.push_back(intent);
            true
        } else {
            false
        }
    }
    pub fn pending_intents(&self) -> &VecDeque<Intent> {
        &self.pending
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
    pub fn pause_now(&mut self, save: bool) {
        self.dig_pressed = false;
        self.input = Input {
            active: false,
            yaw: self.input.yaw,
            pitch: self.input.pitch,
            selected: self.input.selected,
            prediction_frame: self.input.prediction_frame,
            cancel_aim: true,
            ..Default::default()
        };
        if !self.connected {
            return;
        }
        let input = self.input.clone();
        let _ = self.send(Intent::Input(input));
        if save {
            let _ = self.send(Intent::Save);
        }
    }
    pub fn load_pause_statistics(&mut self) {
        self.clear_pause_statistics();
        self.request_pause_statistics_page(0);
    }

    fn clear_pause_statistics(&mut self) {
        self.pause_statistics_request = self.pause_statistics_request.wrapping_add(1);
        self.pause_statistics = None;
        self.pause_deaths.clear();
    }

    fn request_pause_statistics_page(&mut self, offset: usize) {
        if let Some(io) = &mut self.io
            && let Err(error) = io.send(&ClientMessage::PauseStatistics {
                request: self.pause_statistics_request,
                offset,
            })
        {
            self.send_error = Some(error);
        }
    }

    fn send(&mut self, intent: Intent) -> Result<(), String> {
        self.sequence += 1;
        if !matches!(&intent, Intent::Input(_) | Intent::Save) {
            if self.reported_actions.len() >= 256 {
                self.reported_actions.pop_first();
            }
            self.reported_actions.insert(self.sequence);
        }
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
pub fn apply_chunk(world: &mut Terrain, data: ChunkData) -> Result<(), String> {
    let k = IVec2::from_array(data.key);
    let chunk = sc_world::terrain_wire::decode_chunk(&data.data)?;
    apply_chunk_replica(world, k, chunk);
    Ok(())
}
fn apply_chunk_delta(world: &mut Terrain, k: IVec2, edits: &[(u32, u32)]) -> Result<(), String> {
    let Some(previous) = world.chunks.get(&k) else {
        return Err("Missing base chunk".into());
    };
    let mut chunk = previous.clone();
    for &(idx, value) in edits {
        if idx as usize >= sc_world::sections::CHUNK_CELLS || value & 0x3c00 != 0 {
            return Err("Invalid chunk edit".into());
        }
        let (x, y, z) = sc_world::sections::cell_coords(idx);
        if !chunk.known(y) {
            return Err("Edit outside subscription".into());
        }
        chunk.set_value(x, y, z, value);
    }
    apply_chunk_replica(world, k, chunk);
    Ok(())
}
fn apply_chunk_replica(world: &mut Terrain, k: IVec2, mut chunk: Chunk) {
    // A terrain revision can precede its settled light packet, especially while
    // fluids keep editing cells. Retain the last authoritative light for display
    // instead of flashing the entire chunk black. Packet metadata is invalidated
    // below; only a matching new revision can replace this presentation cache.
    if let Some(previous) = world.chunks.remove(&k) {
        world.dirty_mesh(k, chunk.mesh_changes(&previous));
        if previous.band == chunk.band && previous.hidden == chunk.hidden {
            chunk.light = previous.light;
            chunk.light_revision = previous.light_revision;
        }
    } else {
        world.dirty_mesh(k, sc_world::sections::MeshChanges::all());
    }
    world.chunks.insert(k, chunk);
    world.lights.remove(&k);
}
fn light_is_stale(
    world: &Terrain,
    physical: Option<u64>,
    k: IVec2,
    revision: u64,
    terrain_revision: u64,
) -> bool {
    physical != Some(terrain_revision)
        || world
            .lights
            .get(&k)
            .is_some_and(|old| old.revision >= revision)
        || !world.chunks.contains_key(&k)
}
/// Presentation consumes validated authority light only; it never calculates it.
pub fn apply_light(
    world: &mut Terrain,
    physical: Option<u64>,
    data: sc_world::protocol::lighting::Packet,
) -> Result<(), String> {
    let levels = data.decode()?;
    let k = IVec2::from_array(data.key);
    if light_is_stale(world, physical, k, data.revision, data.terrain_revision) {
        return Ok(());
    }
    apply_light_replica(world, physical, k, data.revision, data.terrain_revision, levels);
    Ok(())
}
fn apply_light_replica(
    world: &mut Terrain,
    physical: Option<u64>,
    k: IVec2,
    revision: u64,
    terrain_revision: u64,
    levels: sc_world::sections::LightSections,
) {
    if light_is_stale(world, physical, k, revision, terrain_revision) {
        return;
    }
    let Some(chunk) = world.chunks.get_mut(&k) else {
        return;
    };
    let hash = levels.fingerprint();
    let meta = sc_world::terrain::LightMeta {
        revision,
        terrain_revision,
        hash,
    };
    if world.lights.get(&k).is_some_and(|old| old.hash == hash)
        && chunk.light.as_ref().is_some_and(|prev| prev == &levels)
    {
        chunk.light_revision = revision;
        world.lights.insert(k, meta);
        return;
    }
    let first_light = chunk.light.is_none();
    let zero = sc_world::sections::LightSections::uniform(0);
    let previous = chunk.light.as_ref().unwrap_or(&zero);
    let changed = previous.changes(&levels);
    chunk.light = Some(levels);
    chunk.light_revision = revision;
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    chunk.mark_mesh_changed();
    world.dirty_mesh(k, changed);
    if first_light {
        world.partial.remove(&k);
        world.dirty.insert(k);
    }
    world.lights.insert(k, meta);
}

fn partition_remote_messages(
    messages: Vec<ServerMessage>,
    deferred_terrain: &mut VecDeque<ServerMessage>,
) -> Vec<ServerMessage> {
    let mut immediate = Vec::with_capacity(messages.len());
    for m in messages {
        if matches!(m, ServerMessage::WorldReset { .. }) {
            deferred_terrain.clear();
            immediate.push(m);
        } else if is_terrain_message(&m) {
            deferred_terrain.push_back(m);
        } else {
            immediate.push(m);
        }
    }
    immediate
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

fn connection_error(error: &str, locale: &sc_i18n::i18n::I18n) -> String {
    let key = match error {
        "Protocol version mismatch" => "ui-server-incompatible",
        "Invalid resume credential" => "ui-server-credential-error",
        "Player is already connected" => "ui-server-already-connected",
        "Server is full" => "ui-server-full",
        "Server handshake timed out" => "ui-server-timeout",
        key if key.starts_with("ui-server-") => key,
        _ => "ui-server-disconnected",
    };
    locale.try_format(key, None).unwrap_or_else(|| locale.text("ui-server-disconnected"))
}

#[allow(clippy::too_many_arguments)] // Bevy resources; headless UI tests omit the renderer.
pub fn receive(
    options: Res<crate::options::Options>,
    mut client: ResMut<Client>,
    mut game: ResMut<Session>,
    mut world: ResMut<Terrain>,
    mut camera: Single<(&mut Transform, &mut Player)>,
    mut commands: Commands,
    assets: Res<AssetServer>,
    time: Res<Time<Real>>,
    locale: Res<sc_i18n::i18n::I18n>,
    mut dirty_landscape: Option<ResMut<crate::bridge::DirtyLandscape>>,
    mut pending_reenter: Option<ResMut<crate::bridge::PendingReenter>>,
    mut chat_log: Option<ResMut<crate::chat::ChatLog>>,
) {
    if !client.connected {
        if let Some(result) = client.poll_reconnect() {
            match result {
                Ok((new_client, welcome)) => {
                    let resume_playing =
                        client.reconnect.as_ref().is_some_and(|r| r.resume_playing);
                    let remote = client.remote.clone();
                    if let Some(reenter) = &mut pending_reenter {
                        reenter.0 = Some((new_client, welcome, resume_playing));
                    }
                    let _ = remote;
                }
                Err(error) => {
                    client.reconnect = None;
                    game.notice = connection_error(&error, &locale);
                }
            }
        }
        return;
    }
    if let Some(error) = client.send_error.take() {
        client.connection_lost(&mut game, &locale, error);
        return;
    }
    if let Some(echo) = client.io.as_mut().and_then(ClientIo::take_echo) {
        client.received = client.received.max(echo.arrived);
        client.rtt.receive(echo);
    }
    let client = &mut *client;
    let observe = options.horizon.distance as u16 != 0;
    if observe {
        client.visits.resume(&world, &client.revisions);
    } else {
        client.visits.stop();
    }
    let mut messages = std::mem::take(&mut client.incoming);
    let deferred_len = client.deferred_terrain.len();
    let Some(io) = &mut client.io else { return };
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    if matches!(io, ClientIo::Web(socket) if !socket.is_local() && socket.is_closed()) {
        // Re-entry will send a fresh terrain snapshot. An old chunk backlog
        // should not keep a closed browser connection looking active.
        client.connection_lost(&mut game, &locale, "ui-server-disconnected".into());
        return;
    }
    let remote = io.has_terrain_stream();
    let started = Instant::now();
    if !remote && !messages.is_empty() {
        let deferred_terrain = messages
            .iter()
            .filter(|m| is_terrain_message(m))
            .count();
        io.release_terrain(deferred_terrain);
        // Finish the current batch (including its trailing Snapshot) before draining more.
        client.received = Instant::now();
    } else {
        let received = if remote && deferred_len >= MAX_DEFERRED_TERRAIN {
            io.receive_control()
        } else {
            io.receive()
        };
        match received {
            Ok(m) => {
                if !m.is_empty() {
                    client.received = Instant::now();
                    messages.extend(m);
                }
            }
            Err(e) => {
                client.connection_lost(&mut game, &locale, format!("Disconnected: {e}"));
                return;
            }
        }
    }
    if !io.is_local() && client.received.elapsed() > SERVER_TIMEOUT {
        client.connection_lost(&mut game, &locale, "ui-server-timeout".into());
        return;
    }
    if remote {
        messages = partition_remote_messages(messages, &mut client.deferred_terrain);
    }
    coalesce_snapshots(&mut messages, client.id);
    let mut sound_random = sc_core::noise::Random::new(time.elapsed().as_nanos() as u32);
    let mut messages = messages.into_iter();
    let mut applied_terrain = false;
    loop {
        let m = if let Some(m) = messages.next() {
            if !remote && is_terrain_message(&m) {
                if applied_terrain && started.elapsed() >= Duration::from_millis(3) {
                    // Preserve FIFO across snapshots, terrain revisions and world resets.
                    client.incoming.push(m);
                    client.incoming.extend(messages);
                    let deferred_terrain = client
                        .incoming
                        .iter()
                        .filter(|m| is_terrain_message(m))
                        .count();
                    if let Some(io) = &client.io {
                        io.defer_terrain(deferred_terrain);
                    }
                    break;
                }
                applied_terrain = true;
            }
            m
        } else if remote && (!applied_terrain || started.elapsed() < Duration::from_millis(3)) {
            let Some(m) = client.deferred_terrain.pop_front() else {
                break;
            };
            applied_terrain = true;
            m
        } else {
            break;
        };
        let share_map = game.rules.share_map;
        let mut control_notice = |text: String| {
            if let Some(chat_log) = chat_log.as_deref_mut() {
                chat_log.push_system(time.elapsed_secs_f64(), text.clone(), false);
            }
            game.notice = text;
        };
        match m {
            ServerMessage::Pong { .. } => {}
            ServerMessage::PauseStatistics {
                request,
                offset,
                summary,
                deaths,
                more,
            } => {
                if game.page != Page::Pause
                    || request != client.pause_statistics_request
                    || offset != client.pause_deaths.len()
                {
                    continue;
                }
                if let Some(summary) = summary {
                    client.pause_statistics = Some(summary);
                }
                client.pause_deaths.extend(deaths);
                if more && !client.pause_deaths.is_empty() {
                    let offset = client.pause_deaths.len();
                    client.request_pause_statistics_page(offset);
                }
            }
            ServerMessage::ExtensionSnapshot(state) => client.extensions = state,
            ServerMessage::Program { target, data } => client.program = Some((target, data)),
            ServerMessage::SharedMapChunks(chunks) if share_map => client.shared_map_chunks.extend(chunks),
            ServerMessage::SharedMapPlayers(players) if share_map => client.shared_map_players = players,
            ServerMessage::Horizon(id, reply) => {
                client
                    .horizon
                    .receive(id, reply, &mut client.visits, Instant::now());
            }
            ServerMessage::WorldReset { tick, resets } => {
                client.visits.reset();
                client.horizon.reset();
                client.extensions.clear();
                client.clear_pause_statistics();
                client.moving.clear();
                client.settled.clear();
                world.moving = Default::default();
                client.prediction = Default::default();
                client.avatar = None;
                client.others.clear();
                client.shared_map_players.clear();
                client.shared_map_chunks.clear();
                client.creatures.clear();
                client.creature_wire = Default::default();
                client.entity_wire = Default::default();
                client.burning.clear();
                client.thermometers.clear();
                client.fuses.clear();
                client.trails.clear();
                client.pickables.clear();
                client.projectiles.clear();
                client.world_resets = resets;
                if let Some(scene) = &mut dirty_landscape {
                    scene.reset = true;
                }
                client.tick = tick;
                client.revisions.clear();
                client.map_changes = None;
                client.terrain_revision = client.terrain_revision.wrapping_add(1);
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
                game.bench = Default::default();
                game.clothing_open = false;
                game.intro = None;
                game.external_view = false;
                game.resume();
            }
            ServerMessage::MovingBlocks {
                tick,
                active,
                settled,
            } => {
                if !client.apply_moving(&mut world, tick, active, settled) {
                    game.notice = locale.text("ui-server-disconnected");
                    client.connected = false;
                }
            }
            ServerMessage::PlayerInventory {
                inventory,
                personal_crafting,
                clothes,
            } => {
                game.inventory = inventory;
                game.personal_crafting = personal_crafting;
                game.clothes = clothes;
                if game.bench.position.is_none() {
                    game.crafting = game.personal_crafting.clone();
                }
            }
            ServerMessage::PlayerStatus {
                signs,
                compass_target,
                name,
                female,
                skin,
                level: _,
                life,
                vitals,
                metabolism,
                sickness,
                sleep,
                stats,
                lightning_strikes: _,
            } => {
                if game.player_name != name {
                    game.player_name = name;
                }
                client.compass_target = compass_target;
                client.signs = signs;
                game.player_female = female;
                if game.player_skin != skin {
                    game.player_skin = skin;
                }
                game.life = life;
                game.vitals = vitals;
                game.metabolism = metabolism;
                game.sickness = sickness;
                game.sleep = sleep;
                game.stats = stats;
            }
            ServerMessage::WorldState {
                rules,
                weather,
                environment,
                lightning,
            } => {
                if let Err(reason) = rules.check_continent(world.continent()) {
                    client.connection_lost(&mut game, &locale, reason);
                    return;
                }
                if let Err(reason) = sc_world::extensions::require_installed(&rules.extensions) {
                    client.connection_lost(&mut game, &locale, reason.into());
                    return;
                }
                game.rules = rules;
                game.lightning = lightning;
                game.environment = environment.clone();
                world.set_environment(environment);
                world.weather = weather.clone();
                game.weather = weather;
            }
            ServerMessage::ContainerState {
                workbench,
                furnace,
                chest,
            } => {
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
                }
            }
            ServerMessage::Creatures(data) => {
                let client = &mut *client;
                if let Err(error) = client.creature_wire.apply(&mut client.creatures, &data) {
                    client.connection_lost(&mut game, &locale, error);
                    return;
                }
            }
            ServerMessage::LocalCreatures(views) => client.creatures = views,
            ServerMessage::WorldEntities {
                burning,
                thermometers,
                fuses,
                trails,
            } => {
                client.burning = burning;
                client.thermometers = thermometers;
                client.fuses = fuses;
                client.trails = trails;
            }
            ServerMessage::EntityDelta(data) => {
                let client = &mut *client;
                if let Err(error) = client.entity_wire.apply(
                    &mut client.pickables,
                    &mut client.projectiles,
                    &data,
                ) {
                    client.connection_lost(&mut game, &locale, error);
                    return;
                }
            }
            ServerMessage::LocalEntities {
                pickables,
                projectiles,
            } => {
                client.pickables = pickables;
                client.projectiles = projectiles;
            }
            ServerMessage::Snapshot {
                protocols,
                movement,
                game_time,
                tick,
                elapsed,
                you,
                others,
                ..
            } => {
                if you.id != client.id {
                    continue;
                }
                if tick < client.tick {
                    continue;
                }
                client.apply_protocols(tick, protocols);
                let snap_camera = client.reset_view || (game.health <= 0. && you.health > 0.);
                if let Some(frame) = movement {
                    let seed = sc_world::movement_prediction::Seed::from_frame(
                        frame,
                        you.flying,
                        you.id,
                        game_time,
                        elapsed,
                    );
                    client.prediction.reconcile(
                        seed,
                        &world,
                        bevy::platform::time::Instant::now(),
                        snap_camera,
                        you.yaw,
                    );
                } else if snap_camera || you.health <= 0. || you.riding.is_some() {
                    client.prediction = Default::default();
                }
                if client.reset_view {
                    game.selected = you.selected as usize;
                    if game.intro.is_none() {
                        camera.1.yaw = you.yaw;
                        camera.1.pitch = you.pitch;
                        camera.0.rotation = Quat::from_euler(EulerRot::YXZ, you.yaw, you.pitch, 0.);
                    }
                    client.reset_view = false;
                }
                game.elapsed = elapsed;
                game.game_time = game_time;
                client.snapshot_selected = you.selected;
                client.avatar = Some(AvatarTarget::from(&you));
                if game.intro.is_some() {
                    client.sync_avatar_look(&camera.1);
                }
                client.snapshot_acknowledged = you.acknowledged;
                client.can_mount = you.can_mount;
                if game
                    .sleep
                    .as_ref()
                    .is_some_and(sc_world::sleep::View::blocked)
                {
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
                game.health = you.health;
                game.food = you.food;
                game.air = you.air;
                game.mining = you.mining.map(|(p, n)| (IVec3::from_array(p), n));
                game.poking = you.poking;
                game.dig_time = you.dig_time;
                if game.intro.is_none() && game.health > 0. {
                    let (transform, player) = &mut *camera;
                    player.snapshot(transform, &you, client.riding, tick, snap_camera);
                    if snap_camera {
                        camera.1.bob = Default::default();
                        camera.0.translation = Vec3::from_array(you.position);
                    }
                } else {
                    camera.1.motion = Default::default();
                }
                client.riding = you.riding;
                client.aim = you.aim;
                client.scope = you.scope;
                client.ranged = you.ranged;
                client.others = others;
            }
            ServerMessage::Chunk(data) => {
                let k = IVec2::from_array(data.key);
                let revision = data.revision;
                if world.chunks.contains_key(&k)
                    && client.revisions.get(&k).is_some_and(|r| *r > revision)
                {
                    continue;
                }
                if let Err(e) = apply_chunk(&mut world, data) {
                    warn!("Failed to apply chunk: {e}");
                    game.notice = locale.text("ui-server-disconnected");
                    client.connected = false;
                    game.playing = false;
                    break;
                }
                client.received_chunk(&world, k, revision, observe);
            }
            ServerMessage::ChunkDelta {
                key,
                base_revision,
                revision,
                edits,
            } => {
                let k = IVec2::from_array(key);
                let has_chunk = world.chunks.contains_key(&k);
                if has_chunk
                    && revision > base_revision
                    && client.revisions.get(&k) == Some(&base_revision)
                {
                    if let Err(e) = apply_chunk_delta(&mut world, k, &edits) {
                        warn!("Failed to apply chunk delta: {e}");
                        game.notice = locale.text("ui-server-disconnected");
                        client.connected = false;
                        game.playing = false;
                        break;
                    }
                    client.received_chunk(&world, k, revision, observe);
                } else if (!has_chunk
                    || !client.revisions.get(&k).is_some_and(|r| *r >= revision))
                    && let Some(io) = client.io.as_mut()
                {
                    let _ = io.send(&ClientMessage::ResyncChunk { key });
                }
            }
            ServerMessage::LocalChunk {
                key,
                revision,
                chunk,
            } => {
                let k = IVec2::from_array(key);
                if world.chunks.contains_key(&k)
                    && client.revisions.get(&k).is_some_and(|r| *r > revision)
                {
                    continue;
                }
                apply_chunk_replica(&mut world, k, chunk);
                client.received_chunk(&world, k, revision, observe);
            }
            ServerMessage::ChunkLight(data) => {
                let k = IVec2::from_array(data.key);
                if let Err(e) = apply_light(&mut world, client.revisions.get(&k).copied(), data) {
                    warn!("Failed to apply light: {e}");
                    game.notice = locale.text("ui-server-disconnected");
                    client.connected = false;
                    game.playing = false;
                    break;
                }
                client.map_changed(k);
            }
            ServerMessage::LightReuse {
                key,
                revision,
                terrain_revision,
            } => {
                let k = IVec2::from_array(key);
                let physical = client.revisions.get(&k).copied();
                if light_is_stale(&world, physical, k, revision, terrain_revision) {
                    continue;
                }
                if let Some(chunk) = world.chunks.get(&k)
                    && chunk.light_revision == revision
                    && let Some(levels) = chunk.light.clone()
                {
                    apply_light_replica(&mut world, physical, k, revision, terrain_revision, levels);
                    client.map_changed(k);
                } else if let Some(io) = client.io.as_mut() {
                    let _ = io.send(&ClientMessage::ResyncChunk { key });
                }
            }
            ServerMessage::LocalLight {
                key,
                revision,
                terrain_revision,
                light,
            } => {
                let k = IVec2::from_array(key);
                apply_light_replica(
                    &mut world,
                    client.revisions.get(&k).copied(),
                    k,
                    revision,
                    terrain_revision,
                    light,
                );
                client.map_changed(k);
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
                if (client.reported_actions.remove(&sequence) || (!accepted && reason.starts_with("chat:")))
                    && !accepted
                {
                    let text = crate::bridge::edit_rejection(&reason, &locale)
                        .unwrap_or_else(|| locale.text("ui-operation-failed"));
                    if let Some(chat_log) = chat_log.as_deref_mut() {
                        chat_log.push_system(time.elapsed_secs_f64(), text.clone(), true);
                    }
                    game.notice = text;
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
                .extend(events.into_iter().map(sc_world::blast::Effect::Debris)),
            ServerMessage::Notification(text) => {
                if let Some(chat_log) = chat_log.as_deref_mut() {
                    chat_log.push_system(time.elapsed_secs_f64(), text.clone(), true);
                }
                game.notice = text;
                if game.sound {
                    sound(&mut commands, &assets, "imported/Audio/UI/Message.wav");
                }
            }
            ServerMessage::Chat {
                sender,
                sender_name,
                skin,
                scope,
                text,
            } => {
                if let Some(chat_log) = chat_log.as_deref_mut() {
                    chat_log.push_chat(
                        time.elapsed_secs_f64(),
                        sender,
                        sender_name,
                        skin,
                        scope,
                        text,
                    );
                }
            }
            ServerMessage::VitalNotice {
                text,
                notify,
                blinking,
            } => {
                let text = sc_i18n::i18n::vital_notice(&locale, text);
                if let Some(chat_log) = chat_log.as_deref_mut() {
                    chat_log.push_system(time.elapsed_secs_f64(), text.clone(), blinking);
                }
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
                let text = crate::bridge::sleep_notice(reason, &locale);
                if let Some(chat_log) = chat_log.as_deref_mut() {
                    chat_log.push_system(time.elapsed_secs_f64(), text.clone(), blinking);
                }
                game.notice = text;
                if notify && game.sound {
                    sound(&mut commands, &assets, "imported/Audio/UI/Message.wav");
                }
            }
            ServerMessage::TimeNotice(period) => {
                control_notice(crate::bridge::time_notice(period, &locale))
            }
            ServerMessage::WeatherNotice { effect, started } => {
                use sc_world::weather::Effect;
                control_notice(locale.text(match (effect, started) {
                    (Effect::Precipitation, true) => "ui-precipitation-on",
                    (Effect::Precipitation, false) => "ui-precipitation-off",
                    (Effect::Fog, true) => "ui-fog-on",
                    (Effect::Fog, false) => "ui-fog-off",
                }));
            }
            ServerMessage::CreatureNotice(sc_world::eggs::Notice::TooManyCreatures) => {
                let text = locale.text("ui-too-many-creatures");
                if let Some(chat_log) = chat_log.as_deref_mut() {
                    chat_log.push_system(time.elapsed_secs_f64(), text.clone(), true);
                }
                game.notice = text;
            }
            ServerMessage::WeaponNotice(reason) => {
                let text = crate::bridge::weapon_notice(reason, &locale);
                if let Some(chat_log) = chat_log.as_deref_mut() {
                    chat_log.push_system(time.elapsed_secs_f64(), text.clone(), true);
                }
                game.notice = text;
            }
            ServerMessage::PhysiologyNotice(reason) => {
                let (text, blinking, notify) = crate::bridge::food_notice(reason, &locale);
                if let Some(chat_log) = chat_log.as_deref_mut() {
                    chat_log.push_system(time.elapsed_secs_f64(), text.clone(), blinking);
                }
                game.notice = text;
                if notify && game.sound {
                    sound(&mut commands, &assets, "imported/Audio/UI/Message.wav");
                }
            }
            ServerMessage::Effect(kind) if game.sound => {
                let standard = |path| (path, 1., 1.);
                let (path, gain, speed) = match kind.as_str() {
                    "experience" => {
                        let pitch = -0.1 + 0.5 * sound_random.unit();
                        let speed = sc_world::material_audio::pitch_multiplier(pitch);
                        ("imported/Audio/ExperienceCollected.wav", 0.2, speed)
                    }
                    "crushed" => standard("imported/Audio/Crushed.wav"),
                    "water_splash" => standard("imported/Audio/Splashes/Splash1.wav"),
                    "magma_splash" | "sizzle" => standard("imported/Audio/Sizzles/Sizzle1.wav"),
                    _ => standard("imported/Audio/BlockPlaced.wav"),
                };
                let volume = sc_audio::sound_settings::device_volume(gain);
                #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
                if sc_core::web_bridge::play_effect(path, volume, speed, true) {
                    continue;
                }
                crate::player::play_sound(&mut commands, &assets, path, volume, speed);
            }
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
    options: Res<crate::options::Options>,
    mut client: ResMut<Client>,
    world: Option<Res<Terrain>>,
    mut camera: Option<Single<&mut Transform, With<Player>>>,
) {
    if !client.connected {
        return;
    }
    if let Err(error) = client.request_view_radius(&options) {
        client.send_error = Some(error);
        return;
    }
    let now = client.rtt.now();
    if let Some(nonce) = client.rtt.probe(now)
        && let Some(io) = &mut client.io
    {
        let _ = io.probe(nonce);
    }
    let mut prediction_paces_input = false;
    let mut prediction_stepped = false;
    let advancing = time.delta_secs() > 0.;
    if advancing && let (Some(world), Some(camera)) = (&world, &mut camera) {
        let enabled = game.playing
            && client.riding.is_none()
            && game.health > 0.
            && game.intro.is_none()
            && !game.sleep.as_ref().is_some_and(sc_world::sleep::View::blocked);
        let input = client.input.clone();
        use sc_world::movement_prediction::Link;
        let link = if client.io.as_ref().is_some_and(ClientIo::is_local) {
            Link::Local
        } else {
            Link::Remote
        };
        if let Some(position) = client.prediction.advance(
            world,
            &input,
            Instant::now(),
            enabled.then_some(camera.translation),
            link,
        ) {
            camera.translation = position;
        }
        prediction_paces_input = client.prediction.paces_input(link);
        prediction_stepped = client.prediction.last_steps() > 0;
        client.input.prediction_frame = client.prediction.frame();
    }
    if prediction_paces_input {
        client.send_elapsed = 0.;
        if !prediction_stepped {
            return;
        }
    } else {
        client.send_elapsed += time.delta_secs();
        if client.send_elapsed < DT {
            return;
        }
        client.send_elapsed = client.send_elapsed.rem_euclid(DT);
    }
    let mut input = client.input.clone();
    input.dig |= std::mem::take(&mut client.dig_pressed);
    #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
    if client.entry_input.is_some() {
        // The local authority only runs its first simulation substep for an
        // active player. Run it during entry, with neutral controls.
        input = Input {
            active: true,
            prediction_frame: input.prediction_frame,
            yaw: input.yaw,
            pitch: input.pitch,
            selected: input.selected,
            ..Default::default()
        };
    }
    let result = (|| -> Result<(), String> {
        if !prediction_paces_input {
            client.prediction.refresh_controls(&input);
        }
        client.send(Intent::Input(input))?;
        #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
        if client.entry_input == Some(0) {
            client.entry_input = Some(client.sequence);
        }
        while let Some(intent) = client.pending.pop_front() {
            client.send(intent)?;
        }
        Ok(())
    })();
    client.input.aim_started = false;
    client.input.cancel_aim = false;
    client.input.zoom_steps = 0;
    client.input.fire_weapon = false;
    client.input.jump = false;
    client.input.toggle_flight = false;
    client.input.toggle_crouch = false;
    client.input.toggle_mount = false;
    client.input.use_item = false;
    // Let receive report a transport failure and release the cursor on the next frame.
    if let Err(error) = result {
        client.send_error = Some(error);
    }
}
pub fn checkpoint(
    mut client: ResMut<Client>,
    mut game: ResMut<Session>,
    mut chat_log: Option<ResMut<crate::chat::ChatLog>>,
    mut closes: MessageReader<bevy::window::WindowCloseRequested>,
    mut exits: MessageReader<AppExit>,
) {
    if game.save_now || closes.read().count() > 0 || exits.read().count() > 0 {
        client.queue(Intent::Save);
        if let Some(chat_log) = chat_log.as_deref_mut() {
            chat_log.flush();
        }
        game.save_now = false;
    }
}
#[derive(Clone, Copy)]
pub struct AvatarTarget {
    pub eye: Vec3,
    mount: Option<u64>,
    rowing: u8,
    yaw: f32,
    pitch: f32,
    crouch: f32,
    pub dead: bool,
    flying: bool,
    poking: f32,
    pub slash: Option<sc_world::slash::View>,
    held: u32,
    aim_hand: f32,
    hand_offset: [f32; 3],
    hand_rotation: [f32; 3],
}
fn aim_pose(aim: Option<&sc_world::weapon_aim::View>) -> (f32, [f32; 3], [f32; 3]) {
    aim.map_or((0., [0.; 3], [0.; 3]), |a| {
        (a.hand, a.hand_offset, a.hand_rotation)
    })
}
impl From<&PlayerView> for AvatarTarget {
    fn from(view: &PlayerView) -> Self {
        Self {
            held: view.inventory.item(usize::from(view.selected)).unwrap_or(0),
            ..Self::from(&PlayerMotion::from(view))
        }
    }
}
impl From<&PlayerMotion> for AvatarTarget {
    fn from(view: &PlayerMotion) -> Self {
        let (aim_hand, hand_offset, hand_rotation) = aim_pose(view.aim.as_ref());
        Self {
            eye: Vec3::from_array(view.position),
            rowing: view.riding.map_or(0, |r| r.rowing),
            mount: view.riding.and_then(sc_world::riding::RidingView::seated),
            yaw: view.yaw,
            pitch: view.pitch,
            crouch: view.crouch,
            dead: view.health <= 0.,
            flying: view.flying,
            poking: view.poking,
            slash: view.slash,
            held: 0,
            aim_hand,
            hand_offset,
            hand_rotation,
        }
    }
}
impl From<&RemotePlayerView> for AvatarTarget {
    fn from(view: &RemotePlayerView) -> Self {
        let (aim_hand, hand_offset, hand_rotation) = aim_pose(view.aim.as_ref());
        Self {
            eye: Vec3::from_array(view.position),
            mount: view.riding,
            rowing: view.rowing,
            yaw: view.yaw,
            pitch: view.pitch,
            crouch: view.crouch,
            dead: view.health <= 0.,
            flying: view.flying,
            poking: view.poking,
            slash: view.slash,
            held: view.held,
            aim_hand,
            hand_offset,
            hand_rotation,
        }
    }
}
impl AvatarTarget {
    pub fn eye_height(self) -> f32 {
        locomotion::eye_offset(self.crouch, self.yaw).y
    }

    fn on_foot(self) -> bool {
        !self.dead && !self.flying && self.mount.is_none()
    }

    fn ground_crouch(self) -> f32 {
        if self.on_foot() { self.crouch } else { 0. }
    }

    fn visible_held(self) -> u32 {
        if self.dead { 0 } else { self.held }
    }

    pub(crate) fn seated_eye(self, seats: &crate::camera_motion::Seats) -> Option<(Vec3, f32)> {
        let (feet, yaw) = seats.pose(self.mount?)?;
        Some((feet + locomotion::eye_offset(self.crouch, self.yaw), yaw))
    }

    fn feet(self) -> Vec3 {
        self.eye - locomotion::eye_offset(self.crouch, self.yaw)
    }
}

impl Client {
    pub fn terrain_center(&self) -> Option<IVec2> {
        self.avatar
            .map(|target| sc_world::terrain::key(target.eye.floor().as_ivec3()))
    }

    pub fn sync_avatar_look(&mut self, body: &Player) {
        if let Some(target) = &mut self.avatar {
            target.yaw = body.yaw;
            target.pitch = body.pitch;
        }
    }

    pub fn reload_key(&self, game: &Session) -> bool {
        game.held().is_some_and(sc_world::weapon_editor::supported)
            && self.avatar.is_some_and(|p| {
                self.protocols.cabinets.iter().any(|c| c.covers(p.eye))
            })
    }

    fn apply_protocols(&mut self, tick: u64, protocols: sc_world::protocol_core::View) {
        self.reload_ahead -= (tick - self.tick) as f32;
        self.tick = tick;
        self.protocols = protocols;
    }

    // All reloads in a snapshot share one clock. Bound extrapolation if snapshots stall.
    fn advance_reloads(&mut self, dt: f32) {
        self.reload_ahead = if self.protocols.loading.is_empty() {
            0.
        } else {
            (self.reload_ahead + dt / DT).clamp(0., 2.)
        };
    }

    fn reload_phase(&self, progress: f32) -> f32 {
        (progress + self.reload_ahead / sc_world::protocol_core::RELOAD_TICKS as f32).min(1.)
    }

    pub fn reload_progress(&self, game: &Session) -> Option<f32> {
        self.protocols
            .progress(self.id)
            .filter(|_| {
                usize::from(self.snapshot_selected) == game.selected
                    && game.held().is_some_and(sc_world::weapon_editor::supported)
            })
            .map(|progress| self.reload_phase(progress))
    }

    pub fn active_scope(&self, game: &Session) -> Option<sc_world::weapon_aim::ScopeView> {
        let scope = self.scope?;
        (self.connected
            && game.playing
            && game.health > 0.
            && game.intro.is_none()
            && !game.sleep.as_ref().is_some_and(sc_world::sleep::View::blocked)
            && scope.level > 0
            && usize::from(scope.slot) == game.selected
            && game.held().is_some_and(sc_world::plugin_items::has_attachment))
        .then_some(scope)
    }

    pub fn zoom_factor(&self, game: &Session) -> f32 {
        match self.active_scope(game).map(|s| s.level) {
            Some(1) => 2.25,
            Some(2..) => 6.0,
            _ => 1.0,
        }
    }

    fn visible_own_avatar(&self, game: &Session) -> Option<AvatarTarget> {
        let external = game.external_camera() && self.active_scope(game).is_none();
        self.avatar
            .filter(|v| v.dead || game.intro.is_some() || external)
    }

    pub fn avatar_layers<'a>(
        &'a self,
        game: &'a Session,
        id: PlayerId,
    ) -> Option<&'a [Vec<u32>; 4]> {
        if id == self.id {
            self.visible_own_avatar(game).map(|_| &game.clothes.layers)
        } else {
            self.others
                .iter()
                .find(|v| v.id == id)
                .map(|v| &v.clothes_layers)
        }
    }

    pub fn avatar_profile(&self, game: &Session, id: PlayerId) -> Option<(bool, String)> {
        if id == self.id {
            self.visible_own_avatar(game).map(|_| {
                (
                    game.player_female,
                    sc_world::player_profile::texture_path(&game.player_skin, game.player_female),
                )
            })
        } else {
            self.others.iter().find(|v| v.id == id).map(|v| {
                (
                    v.female,
                    sc_world::player_profile::texture_path(&v.skin, v.female),
                )
            })
        }
    }
}

#[derive(Component)]
pub struct PlayerAvatar(pub PlayerId);

/// Weights for relaxed walk, long walk, run and sprint, in increasing speed order.
#[derive(Clone, Copy)]
pub struct Gait(Vec4);

impl Gait {
    pub const CROUCH_LENGTH: f32 = 0.54;

    pub fn at(speed: f32) -> Self {
        let blend = |lo: f32, hi: f32| ((speed - lo) / (hi - lo)).clamp(0., 1.);
        let long = blend(1.05, 1.65);
        let run = blend(1.8, 3.05);
        let sprint = blend(3.2, 4.6);
        Self(Vec4::new(1. - long, long - run, run - sprint, sprint))
    }

    pub fn sample(self, values: [f32; 4]) -> f32 {
        self.0.dot(Vec4::from_array(values))
    }

    pub fn swing(self) -> f32 {
        self.sample([0.249, 0.37, 0.62, 0.80])
    }

    pub fn contact(self, support: f32) -> f32 {
        let start = self.sample([0., 0.13, 0.56, 0.68]);
        let t = ((support - start) / 0.28).clamp(0., 1.);
        t * t * (3. - 2. * t)
    }

    /// Ground distance between successive contacts of the same foot.
    pub fn length(self) -> f32 {
        self.sample([0.94, 1.36, 2.17, 2.8])
    }
}

#[derive(Clone, Copy, Default)]
pub struct AvatarAngles {
    // Head yaw/pitch and model-space hand rotations. The hand bind maps local +Y to -Z.
    pub head: Vec2,
    pub hand1: Vec3,
    pub hand2: Vec3,
    pub arm_swing: Vec2,
    pub aim_weight: f32,
    pub speed: f32,
    pub flight: f32,
    pub travel: Vec2,
    pub slash: sc_world::slash::Pose,
    pub vertical: f32,
    pub dig: f32,
    pub seated: f32,
    pub crouch: f32,
    pub phase: f32,
    pub stride: f32,
}

fn range(a: f32, b: f32, x: f32) -> f32 {
    a.lerp(b, sc_core::noise::noise1(x))
}

impl AvatarAngles {
    pub fn preview(time: f64, seed: f64) -> Self {
        let t = ((time + 1000. * seed) % 10000.) as f32;
        let hand = |start, offset: f32| {
            let spread = range(start, 0., (t + offset) * 0.7);
            let swing = range(-0.3, 0.3, (t + (offset + 100.)) * 0.7);
            Vec3::new(swing, 0., -spread)
        };
        Self {
            head: Vec2::new(
                range(-0.75, 0.75, (t + 100.) * 0.2),
                range(-0.5, 0.5, (t + 200.) * 0.17),
            ),
            hand1: hand(0.2, 100.),
            hand2: hand(-0.2, 300.),
            ..Self::default()
        }
    }

    fn world(
        target: AvatarTarget,
        t: f32,
        phase: f32,
        speed: f32,
        poke: f32,
        travel: Vec2,
    ) -> Self {
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
        if target.dead {
            return Self::default();
        }
        let spread = 0.15;
        let aim = target.aim_hand;
        let weight = (aim / 1.4).clamp(0., 1.);
        let pitch = target.pitch * weight;
        let raise = if target.held != 0 { 0.3 } else { 0. };
        let crouch = target.ground_crouch();
        let fold = locomotion::crouch_weight(crouch);
        let flight = f32::from(target.flying && target.mount.is_none());
        let stride = f32::from(target.on_foot()) * (speed / 0.45f32.lerp(0.65, fold)).min(1.);
        let gun = target.held & 1023 == 212;
        let arm = |idle: f32, spread: f32, side: f32| {
            let (pitch, spread) = if gun {
                (0., 0.)
            } else {
                (
                    idle * (1. - stride - flight),
                    spread.lerp(0.08, stride) * (1. - flight),
                )
            };
            Vec3::new(
                pitch.lerp(62f32.to_radians() * (1. - weight), fold),
                0.,
                side * spread.lerp(17f32.to_radians(), fold),
            )
        };
        let mut hand1 = arm(range(-0.1, 0.1, t), range(0., spread, 1.1 * t + 100.), -1.);
        let mut hand2 = arm(
            range(-0.1, 0.1, 0.9 * t + 200.),
            range(0., spread, 1.05 * t + 300.),
            1.,
        );
        hand1.x += (0.85 * aim + 0.6 * pitch).clamp(-1.4, 2.2);
        hand1.y = -0.35 * weight;
        hand2.x += raise
            + FRAC_PI_2 * crate::bridge::poke_amount(poke)
            + (aim + 0.7 * pitch).clamp(-1.4, 2.2);
        let free = (1. - weight) * f32::from(target.mount.is_none());
        let arm_swing = if gun {
            Vec2::ZERO
        } else {
            free * Vec2::new(1., if target.held == 0 { 1. } else { 0.35 })
        };
        Self {
            head: Vec2::new(
                (1. - fold) * range(-0.3, 0.3, 1.02 * t - 100.),
                (range(-0.3, 0.3, 0.96 * t - 200.).lerp(-3f32.to_radians(), fold) + target.pitch)
                    .clamp(-FRAC_PI_4, FRAC_PI_4),
            ),
            hand1,
            hand2,
            arm_swing,
            aim_weight: weight,
            speed,
            flight,
            vertical: 0.,
            dig: crate::bridge::poke_amount(poke),
            travel,
            slash: target
                .slash
                .filter(|_| target.held == 0 || sc_world::slash::machete(target.held))
                .map(|view| view.pose(target.yaw))
                .unwrap_or_default(),
            seated: f32::from(target.mount.is_some()),
            crouch,
            phase,
            stride,
        }
    }

    fn row(&mut self, arms: u8, time: f64) {
        use sc_world::riding::{LEFT, RIGHT, ROWING_HZ};
        let angle = std::f64::consts::TAU * ROWING_HZ;
        let swing = 0.6 * (angle * time).sin() as f32;
        let spread = 0.2 + 0.2 * (angle * (time + 0.5)).cos() as f32;
        if arms & LEFT != 0 {
            self.hand1 = Vec3::new(swing, 0., -spread);
        }
        if arms & RIGHT != 0 {
            self.hand2 = Vec3::new(swing, 0., spread);
        }
    }

    fn approach(&mut self, target: Self, dt: f32) {
        let blend = (12. * dt).min(1.);
        *self = Self {
            head: self.head.lerp(target.head, blend),
            hand1: self.hand1.lerp(target.hand1, blend),
            hand2: self.hand2.lerp(target.hand2, blend),
            arm_swing: self.arm_swing.lerp(target.arm_swing, blend),
            aim_weight: self.aim_weight.lerp(target.aim_weight, blend),
            flight: self.flight.lerp(target.flight, blend),
            stride: self.stride.lerp(target.stride, blend),
            vertical: self.vertical.lerp(target.vertical, blend),
            dig: self.dig.lerp(target.dig, blend),
            seated: self.seated.lerp(target.seated, blend),
            ..target
        };
    }
}

fn avatar_time(game_time: f64, id: PlayerId) -> f32 {
    let seed = sc_core::noise::hash((id ^ (id >> 32)) as u32) % 10000;
    ((0.75 * game_time + f64::from(seed)) % 10000.) as f32
}

#[derive(Component)]
pub struct AvatarPose {
    feet: Vec3,
    pending_step: f32,
    yaw: Quat,
    fall: f32,
    poking: crate::bridge::PokePhase,
    swing: crate::bridge::SwingClock,
    held: u32,
    pub angles: AvatarAngles,
    hand_offset: Vec3,
    hand_rotation: Vec3,
}

impl AvatarPose {
    fn new(target: AvatarTarget, t: f32) -> Self {
        Self {
            feet: target.feet(),
            pending_step: 0.,
            yaw: Quat::from_rotation_y(target.yaw),
            fall: 0.,
            poking: crate::bridge::PokePhase::new(target.poking),
            swing: default(),
            held: target.visible_held(),
            angles: AvatarAngles::world(target, t, 0., 0., target.poking, Vec2::ZERO),
            hand_offset: Vec3::from_array(target.hand_offset),
            hand_rotation: Vec3::from_array(target.hand_rotation),
        }
    }

    fn advance(
        &mut self,
        target: AvatarTarget,
        dt: f32,
        t: f32,
        drive: Option<Vec3>,
        scale: f32,
    ) -> Transform {
        use std::f32::consts::TAU;

        self.poking.advance(target.poking, dt);
        self.held = target.visible_held();
        let blend = (dt * 15.).min(1.);
        self.hand_offset = self
            .hand_offset
            .lerp(Vec3::from_array(target.hand_offset), blend);
        self.hand_rotation = self
            .hand_rotation
            .lerp(Vec3::from_array(target.hand_rotation), blend);
        let previous = self.feet;
        let next = target.feet();
        let teleported = previous.distance_squared(next) > 16.;
        self.feet = if drive.is_some() || teleported || target.mount.is_some() {
            next
        } else {
            previous.lerp(next, blend)
        };
        let anchored = teleported || target.dead || target.mount.is_some();
        let mut step = if anchored {
            Vec3::ZERO
        } else {
            drive.map_or(self.feet - previous, |v| v * dt)
        };
        if !target.flying {
            step.y = 0.;
        }
        let distance = step.length();
        let speed = distance / dt.max(0.001);
        // Blend the stride shape without delaying the distance clock.
        let pose_speed = self.angles.speed.lerp(speed, blend);
        let facing = Quat::from_rotation_y(target.yaw);
        let moving = step.xz().length() > 0.15 * dt;
        if anchored || (target.flying && !moving) {
            self.yaw = self.yaw.slerp(facing, blend);
        } else if let Some(swing) = target.slash {
            self.yaw = self
                .yaw
                .rotate_towards(Quat::from_rotation_y(swing.yaw), 24. * dt);
        } else if target.aim_hand > 0. || target.poking > 0. {
            self.yaw = self.yaw.rotate_towards(facing, 16. * dt);
        } else if moving {
            let heading = (-step.x).atan2(-step.z);
            self.yaw = self
                .yaw
                .rotate_towards(Quat::from_rotation_y(heading), 11. * dt);
        }
        let fold = locomotion::crouch_weight(target.ground_crouch());
        let cycles = if anchored || dt == 0. {
            self.pending_step = 0.;
            0.
        } else if target.flying {
            self.pending_step = 0.;
            0.46 * dt
        } else {
            let length = Gait::at(pose_speed).length().lerp(Gait::CROUCH_LENGTH, fold) * scale;
            let standing_limit = 20. / (Gait::at(20.).length() * scale);
            let limit = standing_limit.lerp(1.2, fold) * dt;
            let steps = distance / length + if distance > 0. { self.pending_step } else { 0. };
            // Interpolated network positions alternate short and long frames. Carry at
            // most one frame of excess so a steady sprint does not lose ground.
            self.pending_step = if drive.is_none() {
                (steps - limit).clamp(0., limit)
            } else {
                0.
            };
            steps.min(limit)
        };
        let phase = (self.angles.phase + TAU * cycles).rem_euclid(TAU);
        self.fall = if target.dead {
            (self.fall + dt * 3.).min(1.)
        } else {
            0.
        };
        let step = (self.yaw.inverse() * step).xz();
        let travel = if step != Vec2::ZERO {
            self.angles.travel.lerp(step.normalize_or_zero(), blend)
        } else {
            self.angles.travel
        };
        let facing = AvatarTarget {
            yaw: self.yaw.to_euler(EulerRot::YXZ).0,
            ..target
        };
        let mut angles = AvatarAngles::world(facing, t, phase, speed, self.poking.value(), travel);
        angles.speed = pose_speed;
        if target.on_foot() && !teleported && dt > 0. {
            angles.vertical = ((self.feet.y - previous.y) / (4. * dt)).clamp(-1., 1.);
            let free = (1. - fold) * (1. - (target.aim_hand / 1.4).clamp(0., 1.));
            let balance =
                free * Vec3::new(-0.42 * angles.vertical, 0., 0.39 * angles.vertical.abs());
            angles.hand1 -= balance;
            angles.hand2 += balance;
        }
        self.angles.approach(angles, dt);
        let fall = self.fall * self.fall;
        let tilt = Quat::from_rotation_x(fall * std::f32::consts::FRAC_PI_2);
        let pivot = self.yaw * Vec3::NEG_Z * (0.5 * locomotion::HEIGHT * fall);
        Transform::from_translation(self.feet + pivot + Vec3::Y * (0.22 * fall))
            .with_rotation(self.yaw * tilt)
    }

    pub fn light_probe(&self, transform: &Transform) -> Vec3 {
        let height = locomotion::stance_height(locomotion::HEIGHT, self.angles.crouch);
        transform.translation + transform.up() * (0.95 * height)
    }

    pub fn held(&self) -> u32 {
        self.held
    }

    pub fn hand_offset(&self) -> Vec3 {
        self.hand_offset
    }

    pub fn hand_rotation(&self) -> Vec3 {
        self.hand_rotation
    }
}

pub fn avatars(
    mut commands: Commands,
    game: Res<Session>,
    mut client: ResMut<Client>,
    time: Res<Time>,
    seats: crate::camera_motion::Seats,
    eyes: Query<&Transform, (With<Player>, Without<PlayerAvatar>)>,
    mut avatars: Query<(Entity, &PlayerAvatar, &mut AvatarPose, &mut Transform)>,
) {
    let dt = if game.world_view_animating() {
        time.delta_secs()
    } else {
        0.
    };
    let mut targets: std::collections::BTreeMap<_, _> = client
        .others
        .iter()
        .map(|view| (view.id, AvatarTarget::from(view)))
        .collect();
    // Keep the local clock running when the world model is hidden.
    let local = client.avatar.filter(|_| usize::from(client.snapshot_selected) == game.selected);
    client.swing = client.swing_clock.sample(local.and_then(|a| a.slash), dt);
    if let Some(mut own) = client.visible_own_avatar(&game) {
        own.slash = client.swing;
        own.held = game.held().unwrap_or(0);
        if game.external_camera()
            && client.active_scope(&game).is_none()
            && let Ok(eye) = eyes.single()
        {
            own.eye = eye.translation;
            (own.yaw, own.pitch, _) = eye.rotation.to_euler(EulerRot::YXZ);
            if client.prediction.driving()
                && let Some(body) = &client.prediction.body
            {
                own.crouch = body.crouch;
                own.flying = client.prediction.flying;
            }
        }
        targets.insert(client.id, own);
    }
    client.advance_reloads(dt);
    for &(id, progress) in &client.protocols.loading {
        if let Some(target) = targets.get_mut(&id)
            && (id != client.id || local.is_some())
            && sc_world::weapon_editor::supported(target.held)
        {
            let (turn, pull) = crate::bridge::reload_pose(client.reload_phase(progress));
            target.aim_hand = 0.82 * turn;
            target.hand_offset = [-0.07 * turn, 0.04 * turn, 0.11 * pull];
            target.hand_rotation = [-0.68 * turn, 0.27 * turn, -0.42 * turn];
        }
    }
    for target in targets.values_mut() {
        if let Some((eye, _)) = target.seated_eye(&seats) {
            target.eye = eye;
        }
    }
    for (entity, id, mut pose, mut transform) in &mut avatars {
        if let Some(mut target) = targets.remove(&id.0) {
            if id.0 != client.id {
                target.slash = pose.swing.sample(target.slash, dt);
            }
            let drive = (id.0 == client.id && game.external_camera()).then(|| {
                if client.prediction.driving()
                    && let Some(motion) = client.prediction.walk_motion(dt)
                {
                    motion.velocity - motion.standing_velocity
                } else {
                    (target.feet() - pose.feet) / dt.max(0.001)
                }
            });
            let next = pose.advance(
                target,
                dt,
                avatar_time(game.game_time, id.0),
                drive,
                transform.scale.z,
            );
            if target.rowing != 0 && !target.dead {
                pose.angles.row(target.rowing, game.game_time);
            }
            transform.translation = next.translation;
            transform.rotation = next.rotation;
        } else {
            commands.entity(entity).despawn();
        }
    }
    for (id, target) in targets {
        let pose = AvatarPose::new(target, avatar_time(game.game_time, id));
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
    client.others.push(RemotePlayerView::from(&remote));
    let mut session = Session::from_welcome(&Welcome::menu());
    session.playing = true;
    session.intro = Some(crate::IntroCameraMove {
        home: Vec3::from_array(owner.position),
        look_at: Vec3::X,
    });
    let mut app = App::new();
    app.add_plugins(bevy::time::TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            50,
        )))
        .insert_resource(session)
        .insert_resource(client)
        .add_systems(Update, avatars);
    app.update();
    let mut query = app
        .world_mut()
        .query::<(&PlayerAvatar, &AvatarPose, &Transform)>();
    let (_, pose, _) = query
        .iter(app.world())
        .find(|(id, _, _)| id.0 == owner.id)
        .unwrap();
    assert_eq!(pose.feet, AvatarTarget::from(&owner).feet());
    app.world_mut().resource_mut::<Session>().intro = None;
    app.update();
    assert_eq!(query.single(app.world()).unwrap().0.0, remote.id);

    remote.position[0] += 0.3;
    owner.health = 0.;
    {
        let mut client = app.world_mut().resource_mut::<Client>();
        client.avatar = Some(AvatarTarget::from(&owner));
        client.others[0] = RemotePlayerView::from(&remote);
    }
    app.update();
    let (_, gait, _) = query
        .iter(app.world())
        .find(|(id, _, _)| id.0 == 2)
        .unwrap();
    assert!(gait.angles.stride > 0.1);
    assert!((gait.yaw * Vec3::NEG_Z).x > 0.);
    for _ in 0..10 {
        app.update();
    }
    let (_, pose, corpse) = query
        .iter(app.world())
        .find(|(id, _, _)| id.0 == 1)
        .unwrap();
    assert_eq!(pose.light_probe(corpse).y.floor(), pose.feet.y.floor());
    assert!(corpse.up().y.abs() < 0.01);
    owner.health = 1.;
    app.world_mut().resource_mut::<Client>().avatar = Some(AvatarTarget::from(&owner));
    app.update();
    assert_eq!(query.single(app.world()).unwrap().0.0, 2);
}

#[cfg(test)]
#[test]
fn remote_partition_defers_terrain_without_blocking_snapshots_and_clears_on_world_reset() {
    let chunk = |x| {
        ServerMessage::Chunk(ChunkData {
            key: [x, 0],
            revision: 1,
            data: Vec::new(),
        })
    };
    let mut deferred = VecDeque::from([chunk(1), chunk(2)]);
    let immediate = partition_remote_messages(
        vec![
            chunk(3),
            ServerMessage::Horizon(7, sc_world::horizon::Reply::Missing),
            ServerMessage::Pong { nonce: 7 },
            ServerMessage::WorldReset { tick: 10, resets: 1 },
            chunk(4),
            ServerMessage::Saved { tick: 10 },
        ],
        &mut deferred,
    );
    assert_eq!(immediate.len(), 3);
    assert!(matches!(immediate[0], ServerMessage::Pong { nonce: 7 }));
    assert!(matches!(immediate[1], ServerMessage::WorldReset { tick: 10, resets: 1 }));
    assert!(matches!(immediate[2], ServerMessage::Saved { tick: 10 }));
    assert_eq!(deferred.len(), 1);
    assert!(matches!(
        deferred.front(),
        Some(ServerMessage::Chunk(ChunkData { key: [4, 0], .. }))
    ));
    let listener = sc_transport::transport::Listener::bind(([127, 0, 0, 1], 0).into()).unwrap();
    let client = ClientIo::connect(listener.local_addr().unwrap()).unwrap();
    assert!(client.has_terrain_stream());
}

#[cfg(test)]
fn armed_peer() -> RemotePlayerView {
    RemotePlayerView {
        rowing: 0,
        riding: None,
        id: 2,
        name: "Peer".into(),
        female: false,
        skin: String::new(),
        position: [0., 65., 0.],
        yaw: 0.,
        pitch: 0.25,
        flying: false,
        crouch: 0.,
        health: 1.,
        poking: 0.3,
        slash: None,
        held: 191 | (8 << 14),
        aim: Some(sc_world::weapon_aim::View {
            slot: 0,
            direction: [0., 0., -1.],
            offset: [0.; 3],
            rotation: [0.; 3],
            hand: 1.4,
            hand_offset: [0.05, 0.02, -0.03],
            hand_rotation: [0.1, 0.2, 0.3],
        }),
        clothes_layers: Default::default(),
    }
}

#[test]
fn slow_gun_carry_keeps_arms_still_and_legs_moving() {
    let mut remote = armed_peer();
    remote.held = 212;
    remote.aim = None;
    remote.poking = 0.;
    let pose = |phase, stride| {
        AvatarAngles::world(AvatarTarget::from(&remote), phase, phase, stride, 0., Vec2::Y)
    };
    let idle = pose(0., 0.);
    let walk = pose(1.5, 0.4);
    assert_ne!(idle.stride, walk.stride);
    assert_eq!(idle.hand1, walk.hand1);
    assert_eq!(idle.hand2, walk.hand2);
    assert_eq!(walk.arm_swing, Vec2::ZERO);
    assert_eq!(pose(1.5, 1.).arm_swing, Vec2::ZERO);
}

#[test]
fn reload_interpolates_between_snapshots_and_stops_on_cancel() {
    let mut game = Session::from_welcome(&Welcome::menu());
    let mut client = Client::dormant();
    game.inventory.slots[0] = sc_world::inventory::Slot {
        value: 212,
        count: 1,
    };
    for frames in [2, 4, 8] {
        for tick in 0..10 {
            let view = sc_world::protocol_core::View {
                loading: vec![(client.id, tick as f32 / 10.)],
                ..default()
            };
            client.apply_protocols(client.tick + u64::from(tick > 0), view);
            for frame in 1..=frames {
                client.advance_reloads(DT / frames as f32);
                let expected = (tick * frames + frame) as f32 / (10 * frames) as f32;
                assert!((client.reload_progress(&game).unwrap() - expected).abs() < 1e-5);
            }
        }
        client.protocols.loading.clear();
        client.advance_reloads(DT);
        assert_eq!(client.reload_progress(&game), None);
    }
    client.protocols.loading.push((client.id, 0.3));
    client.advance_reloads(1.);
    assert_eq!(client.reload_progress(&game), Some(0.5));
    game.selected = 1;
    assert_eq!(client.reload_progress(&game), None);
}

#[test]
fn avatar_cadence_tracks_distance_in_each_gait_and_caps_at_twenty() {
    use std::f32::consts::TAU;
    let target = AvatarTarget::from(&armed_peer());
    let rate = |speed: f32, scale| {
        let mut pose = AvatarPose::new(target, 0.);
        pose.angles.speed = speed;
        let dt = 1. / 60.;
        pose.advance(target, dt, 0., Some(Vec3::NEG_Z * speed), scale);
        pose.angles.phase / (TAU * dt)
    };
    for (slow, fast) in [(0.6, 1.), (1.65, 1.8), (3.05, 3.2), (5., 20.)] {
        assert!((rate(slow, 1.) / slow - rate(fast, 1.) / fast).abs() < 1e-5);
    }
    for speed in 1..=200 {
        let v = speed as f32 * 0.1;
        assert!(rate(v, 1.) > rate(v - 0.1, 1.));
    }
    assert_eq!(rate(20., 1.), rate(25., 1.));
    assert!((rate(3.1, 0.92) * 0.92 - rate(3.1, 1.)).abs() < 1e-5);
}

#[test]
fn crouch_cadence_caps_independently_of_stature() {
    use std::f32::consts::TAU;
    let mut target = AvatarTarget::from(&armed_peer());
    target.crouch = 1.;
    for (speed, scale, expected) in [(0.27, 1., 0.5), (2., 1., 1.2), (20., 0.92, 1.2)] {
        let mut pose = AvatarPose::new(target, 0.);
        let dt = 1. / 60.;
        pose.advance(target, dt, 0., Some(Vec3::NEG_Z * speed), scale);
        let rate = pose.angles.phase / (TAU * dt);
        assert!((rate - expected).abs() < 1e-5);
    }
}

#[test]
fn avatar_remote_sprint_preserves_distance_between_snapshots() {
    use std::f32::consts::TAU;
    let mut target = AvatarTarget::from(&armed_peer());
    let mut pose = AvatarPose::new(target, 0.);
    let dt = 1. / 60.;
    let mut cycles = 0.;
    for frame in 0..180 {
        if frame % 2 == 0 {
            target.eye.z -= 20. / 30.;
        }
        let before = pose.angles.phase;
        pose.advance(target, dt, 0., None, 1.);
        if frame >= 120 {
            let step = (pose.angles.phase - before).rem_euclid(TAU) / TAU;
            assert!(step <= 20. * dt / 2.8 + 1e-5);
            cycles += step;
        }
    }
    assert!((cycles * 2.8 - 20.).abs() < 0.001);
}

#[test]
fn avatar_flight_counts_vertical_speed_and_stops_stepping() {
    let mut target = AvatarTarget::from(&armed_peer());
    target.flying = true;
    target.aim_hand = 0.;
    target.poking = 0.;
    let mut pose = AvatarPose::new(target, 0.);
    target.yaw = 1.;
    for v in [Vec3::ZERO, Vec3::Y * 8., Vec3::NEG_Z * 16.] {
        for _ in 0..60 {
            pose.advance(target, 1. / 60., 0., Some(v), 1.);
        }
        assert!((pose.angles.speed - v.length()).abs() < 0.001);
        assert_eq!(pose.angles.stride, 0.);
        assert_eq!(pose.angles.flight, 1.);
        if v.xz() == Vec2::ZERO {
            assert!(pose.yaw.angle_between(Quat::from_rotation_y(target.yaw)) < 0.002);
        }
    }
}

#[test]
fn avatar_turns_with_travel_and_keeps_idle_heading() {
    let mut remote = armed_peer();
    remote.poking = 0.;
    remote.aim = None;
    for fps in [20, 60, 144] {
        let dt = 1. / fps as f32;
        let mut target = AvatarTarget::from(&remote);
        let mut pose = AvatarPose::new(target, 0.);
        target.yaw = 2.;
        pose.advance(target, dt, 0., Some(Vec3::ZERO), 1.);
        assert_eq!(pose.yaw, Quat::IDENTITY);
        pose.angles.speed = 5.;
        for direction in [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z] {
            for _ in 0..fps / 2 {
                let old = pose.yaw;
                pose.advance(target, dt, 0., Some(direction * 5.), 1.);
                assert!(old.angle_between(pose.yaw) <= 11. * dt + 1e-4);
            }
            assert!((pose.yaw * Vec3::NEG_Z).abs_diff_eq(direction, 1e-4));
        }
        let cycles = pose.angles.phase / std::f32::consts::TAU;
        assert!((cycles - (10. / Gait::at(5.).length()).fract()).abs() < 0.001);
    }
}

#[test]
fn avatar_pose_raises_right_arm_forward_on_strike_and_both_arms_on_aim() {
    let mut remote = armed_peer();
    let target = AvatarTarget::from(&remote);
    let mut pose = AvatarPose::new(target, 0.);
    assert_eq!(pose.held(), remote.held);
    let rest = AvatarAngles::world(target, 0., 0., 0., 0., Vec2::ZERO);
    assert!(pose.angles.hand2.x > rest.hand2.x, "forward strike rotates +X");
    assert!(rest.hand2.x > 1. && rest.hand1.x > 1. && rest.hand1.y < 0.);

    remote.health = 0.;
    pose.advance(AvatarTarget::from(&remote), 0.1, 0., None, 1.);
    assert_eq!(pose.held(), 0);
    assert_eq!(pose.angles.head, Vec2::ZERO);
    assert_eq!(pose.angles.hand1, Vec3::ZERO);
    assert_eq!(pose.angles.hand2, Vec3::ZERO);
}

#[cfg(test)]
#[test]
fn replica_block_properties_match_authority() {
    let mut catalog = sc_world::catalog::Catalog::load(
        std::path::Path::new(env!("SC_WORKSPACE_ROOT"))
            .join("assets")
            .as_path(),
    )
    .unwrap();
    let block = catalog.blocks.values_mut().next().unwrap();
    block.collidable = false;
    block.friction = 0.2;
    block.no_smooth_rise = true;
    let mut authority = Terrain::new(0, false);
    authority.configure_blocks(&catalog);
    let replica = Welcome::menu().replica(&catalog);
    assert_eq!(authority.collidable, replica.collidable);
    assert_eq!(authority.friction, replica.friction);
    assert_eq!(authority.no_smooth_rise, replica.no_smooth_rise);
    assert_eq!(authority.tiles, replica.tiles);
    assert_eq!(authority.ray_flags, replica.ray_flags);
}

//! Dedicated-server bootstrap. The server owns the single save path, creation
//! lease, validation, generation and durable commit. No renderer or UI dependency.
#[cfg(not(target_arch = "wasm32"))]
use crate::server_management::{Action, Challenge, ServerKey, Status};
use sc_sim::authority::{Config, Core};
use sc_world::{
    catalog::Catalog,
    protocol::*,
    world_browser::Settings,
};
use crate::server::{Runtime, ServerIo, WorldLock};
use sc_electric::wire::Wire;
use std::{
    net::{SocketAddr, TcpListener},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

pub struct Visitor {
    pub io: ServerIo,
    pub hello: Option<(String, Option<String>)>,
    pub last: Instant,
    pub shown: Option<SetupState>,
    order: Option<u64>,
    #[cfg(not(target_arch = "wasm32"))]
    pub challenge: Option<Challenge>,
}
pub struct Lobby {
    pub listener: Option<TcpListener>,
    pub visitors: Vec<Visitor>,
    save: PathBuf,
    pub lease: Option<WorldLock>,
    catalog: Catalog,
    started: Instant,
    next_order: u64,
    natural_spawning: bool,
    #[cfg(not(target_arch = "wasm32"))]
    pub key: Arc<ServerKey>,
}
pub enum State {
    Lobby(Box<Lobby>),
    Running(Box<Runtime>),
}
pub struct Service {
    address: SocketAddr,
    pub state: Option<State>,
    stop: Arc<AtomicBool>,
    pub ticks: Option<u64>,
    #[cfg(not(target_arch = "wasm32"))]
    management: Management,
}
#[cfg(not(target_arch = "wasm32"))]
struct Management {
    key: Arc<ServerKey>,
    save: PathBuf,
    catalog: Catalog,
    natural_spawning: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl Management {
    fn lobby(&self, listener: TcpListener, lease: WorldLock) -> Lobby {
        Lobby {
            listener: Some(listener),
            visitors: Vec::new(),
            save: self.save.clone(),
            lease: Some(lease),
            catalog: self.catalog.clone(),
            started: Instant::now(),
            next_order: 0,
            natural_spawning: self.natural_spawning,
            key: self.key.clone(),
        }
    }
}
impl Service {
    pub fn open(
        save: PathBuf,
        bind: SocketAddr,
        catalog: Catalog,
        natural_spawning: bool,
        stop: Arc<AtomicBool>,
        ticks: Option<u64>,
    ) -> Result<Self, String> {
        if let Some(directory) = save.parent() {
            for warning in crate::world_delete::recover(directory) {
                eprintln!("{warning}");
            }
        }
        let lease = WorldLock::acquire(&save)?;
        sc_sim::authority::edit::recover(&save, &lease, &catalog)?;
        #[cfg(not(target_arch = "wasm32"))]
        let management = Management {
            key: Arc::new(ServerKey::open(&save)?),
            save: save.clone(),
            catalog: catalog.clone(),
            natural_spawning,
        };
        let state = if save.try_exists().map_err(|e| e.to_string())? {
            let mut core = Core::open(sc_sim::world_extensions::saved_config(&save)?, catalog)?;
            core.simulation.set_natural_spawning(natural_spawning);
            #[cfg(not(target_arch = "wasm32"))]
            {
                let local_password = std::env::var_os("SURVIVALCRAFT_ADMIN_PASSWORD_FILE")
                    .filter(|_| {
                        core.online
                            .as_ref()
                            .is_none_or(|identity| identity.admin_hash.is_none())
                    })
                    .map(|path| std::fs::read_to_string(path).map_err(|error| error.to_string()))
                    .transpose()?;
                if core.online.is_none() || local_password.is_some() {
                    core.enable_management(
                        local_password
                            .as_deref()
                            .map(|password| password.trim_end_matches(['\r', '\n'])),
                    )?;
                    core.save()?;
                }
            }
            let mut runtime = Runtime::with_lock(core, Some(bind), stop.clone(), None, lease)?;
            #[cfg(not(target_arch = "wasm32"))]
            runtime.enable_management(management.key.clone());
            State::Running(Box::new(runtime))
        } else {
            let listener = TcpListener::bind(bind).map_err(|e| e.to_string())?;
            listener.set_nonblocking(true).map_err(|e| e.to_string())?;
            eprintln!(
                "Server awaiting world creation on {} (protocol {VERSION})",
                listener.local_addr().map_err(|e| e.to_string())?
            );
            #[cfg(not(target_arch = "wasm32"))]
            let lobby = management.lobby(listener, lease);
            #[cfg(target_arch = "wasm32")]
            let lobby = Lobby {
                listener: Some(listener),
                visitors: Vec::new(),
                save,
                lease: Some(lease),
                catalog,
                started: Instant::now(),
                next_order: 0,
                natural_spawning,
            };
            State::Lobby(Box::new(lobby))
        };
        let address = match &state {
            State::Lobby(lobby) => lobby
                .listener
                .as_ref()
                .ok_or("World setup listener is missing")?
                .local_addr()
                .map_err(|error| error.to_string())?,
            State::Running(runtime) => runtime
                .address()
                .ok_or("Running server has no listening address")?,
        };
        Ok(Self {
            address,
            state: Some(state),
            stop,
            ticks,
            #[cfg(not(target_arch = "wasm32"))]
            management,
        })
    }
    pub fn address(&self) -> SocketAddr {
        self.address
    }
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
    pub fn poll_transport(&mut self) {
        if let Some(State::Running(runtime)) = &mut self.state {
            runtime.poll_transport();
        }
    }
    pub fn cycle(&mut self) -> Result<(), String> {
        if let Some(State::Lobby(lobby)) = &mut self.state {
            if let Some(core) = lobby.poll()? {
                let listener = lobby
                    .listener
                    .take()
                    .ok_or("World setup listener is missing")?;
                let lease = lobby.lease.take().ok_or("World setup lease is missing")?;
                let mut runtime = Runtime::with_lock(core, None, self.stop.clone(), None, lease)?;
                runtime.adopt_listener(listener);
                #[cfg(not(target_arch = "wasm32"))]
                runtime.enable_management(self.management.key.clone());
                // The original TCP sockets and player identities survive the
                // handoff. Creation grants no local_owner/admin privileges.
                for visitor in lobby.visitors.drain(..) {
                    if let Some((name, token)) = visitor.hello {
                        runtime.admit(visitor.io, name, token);
                    } else {
                        runtime.admit_pending(visitor.io);
                    }
                }
                self.state = Some(State::Running(Box::new(runtime)));
            }
        } else if let Some(State::Running(runtime)) = &mut self.state {
            runtime.cycle();
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(listener) = runtime.take_deleted_listener() {
                let lease = WorldLock::acquire(&self.management.save)?;
                self.state = Some(State::Lobby(Box::new(
                    self.management.lobby(listener, lease),
                )));
            }
        }
        if let Some(left) = &mut self.ticks {
            *left = left.saturating_sub(1);
            if *left == 0 {
                self.stop.store(true, Ordering::Release);
            }
        }
        Ok(())
    }
    pub fn finish(&self) -> Result<(), String> {
        if let Some(State::Running(runtime)) = &self.state {
            return runtime.finish();
        }
        Ok(())
    }
}
impl Lobby {
    fn poll(&mut self) -> Result<Option<Core>, String> {
        if self.lease.is_none() {
            return Err("World setup lease is missing".into());
        }
        for _ in 0..16 {
            match self
                .listener
                .as_ref()
                .ok_or("World setup listener is missing")?
                .accept()
            {
                Ok((socket, _)) if self.visitors.len() < 16 => {
                    if let Ok(wire) = Wire::new(socket) {
                        self.visitors.push(Visitor {
                            io: ServerIo::Tcp(wire),
                            hello: None,
                            last: Instant::now(),
                            shown: None,
                            order: None,
                            #[cfg(not(target_arch = "wasm32"))]
                            challenge: None,
                        });
                    }
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e.to_string()),
            }
        }
        // The lease is the earliest validated Hello still connected. A dead
        // owner is removed before a replacement can submit a configuration.
        let mut owner = self
            .visitors
            .iter()
            .enumerate()
            .filter_map(|(i, v)| v.order.map(|order| (i, order)))
            .min_by_key(|(_, order)| *order)
            .map(|(i, _)| i);
        let mut proposal: Option<(usize, Settings, Option<String>, Option<String>)> = None;
        let mut dead = Vec::new();
        for (index, visitor) in self.visitors.iter_mut().enumerate() {
            let timeout = if visitor.hello.is_some() { 15 } else { 5 };
            let messages = match visitor.io.receive() {
                Ok(messages) => messages,
                Err(_) => {
                    dead.push(index);
                    continue;
                }
            };
            if !messages.is_empty() {
                visitor.last = Instant::now();
            } else if visitor.last.elapsed() > Duration::from_secs(timeout) {
                dead.push(index);
                continue;
            }
            for message in messages {
                match message {
                    #[cfg(not(target_arch = "wasm32"))]
                    ClientMessage::InspectServer { version, .. } => {
                        if version != VERSION {
                            let _ = visitor
                                .io
                                .send(&ServerMessage::Error("Protocol version mismatch".into()));
                            dead.push(index);
                            break;
                        }
                        visitor.challenge = self.key.challenge().ok();
                        let _ = visitor.io.send(&ServerMessage::ServerInfo(Status::new(
                            None,
                            visitor.challenge.clone(),
                        )));
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    ClientMessage::ManageServer { ciphertext } => {
                        let action = self.key.open_request(visitor.challenge.take(), &ciphertext);
                        if visitor.hello.is_some() {
                            let error = match action {
                                Ok(Action::Create {
                                    settings,
                                    password,
                                    join_password,
                                }) if owner == Some(index)
                                    && visitor.shown == Some(SetupState::Create)
                                    && proposal.is_none() =>
                                {
                                    proposal = Some((index, *settings, Some(password), join_password));
                                    continue;
                                }
                                Err(error) => error,
                                _ => "ui-server-setup-not-owner".into(),
                            };
                            let _ = visitor.io.send(&ServerMessage::WorldSetup {
                                version: VERSION,
                                state: visitor.shown.unwrap_or(SetupState::Waiting),
                                error,
                            });
                        } else {
                            let error = match action {
                                Ok(Action::Create {
                                    settings,
                                    password,
                                    join_password,
                                }) if owner.is_none() && proposal.is_none() =>
                                {
                                    proposal = Some((index, *settings, Some(password), join_password));
                                    continue;
                                }
                                Ok(Action::Create { .. }) => "ui-server-setup-not-owner".into(),
                                Err(error) => error,
                                _ => "ui-server-world-missing".into(),
                            };
                            let _ = visitor.io.send(&ServerMessage::ManagementResult { error });
                            dead.push(index);
                            break;
                        }
                    }
                    ClientMessage::Hello {
                        version,
                        name,
                        token,
                        ..
                    } if visitor.hello.is_none() => {
                        let error = if version != VERSION {
                            Some("Protocol version mismatch")
                        } else if !crate::server_connection::valid_name(&name) {
                            Some("Invalid player name")
                        } else if token.is_some() {
                            Some("Invalid resume credential")
                        } else {
                            None
                        };
                        if let Some(error) = error {
                            let _ = visitor.io.send(&ServerMessage::Error(error.into()));
                            dead.push(index);
                            break;
                        }
                        visitor.io.compress_output();
                        visitor.hello = Some((name.trim().into(), None));
                        visitor.order = Some(self.next_order);
                        self.next_order += 1;
                        if owner.is_none() {
                            owner = Some(index);
                        }
                    }
                    ClientMessage::Ping { nonce } if visitor.hello.is_some() => {
                        if visitor.io.send(&ServerMessage::Pong { nonce }).is_err() {
                            dead.push(index);
                            break;
                        }
                    }
                    ClientMessage::CreateWorld { settings: _ } if visitor.hello.is_some() => {
                        if owner == Some(index)
                            && visitor.shown == Some(SetupState::Create)
                            && proposal.is_none()
                        {
                            let _ = visitor.io.send(&ServerMessage::WorldSetup {
                                version: VERSION,
                                state: SetupState::Create,
                                error: "ui-server-password-required".into(),
                            });
                        } else {
                            let _ = visitor.io.send(&ServerMessage::WorldSetup {
                                version: VERSION,
                                state: SetupState::Waiting,
                                error: "ui-server-setup-not-owner".into(),
                            });
                        }
                    }
                    ClientMessage::Goodbye => {
                        dead.push(index);
                        break;
                    }
                    _ => {
                        dead.push(index);
                        break;
                    }
                }
            }
        }
        if let Some((owner, settings, password, join_password)) =
            proposal.filter(|(i, _, _, _)| !dead.contains(i))
        {
            let standalone = self.visitors[owner].hello.is_none();
            let result = self.create(settings, password.as_deref(), join_password.as_deref());
            match result {
                Ok(core) => {
                    if standalone {
                        let _ = self.visitors[owner]
                            .io
                            .send(&ServerMessage::ManagementResult {
                                error: String::new(),
                            });
                        dead.push(owner);
                    }
                    dead.sort_unstable();
                    dead.dedup();
                    for i in dead.into_iter().rev() {
                        self.visitors.remove(i);
                    }
                    self.visitors
                        .sort_by_key(|visitor| visitor.order.unwrap_or(u64::MAX));
                    return Ok(Some(core));
                }
                Err(error) => {
                    eprintln!("Rejected world setup: {error}");
                    let ui_error = if error.starts_with("ui-") {
                        error
                    } else {
                        "ui-server-setup-failed".into()
                    };
                    if standalone {
                        let _ = self.visitors[owner]
                            .io
                            .send(&ServerMessage::ManagementResult { error: ui_error });
                        dead.push(owner);
                    } else {
                        // Restore every client's form/waiting screen after a failed
                        // generation or durable save, without dropping the lease.
                        for visitor in &mut self.visitors {
                            visitor.shown = None;
                        }
                        self.visitors[owner].shown = Some(SetupState::Create);
                        let _ = self.visitors[owner].io.send(&ServerMessage::WorldSetup {
                            version: VERSION,
                            state: SetupState::Create,
                            error: ui_error,
                        });
                    }
                }
            }
        }
        dead.sort_unstable();
        dead.dedup();
        for i in dead.into_iter().rev() {
            self.visitors.remove(i);
        }
        let owner = self
            .visitors
            .iter()
            .enumerate()
            .filter_map(|(i, v)| v.order.map(|order| (i, order)))
            .min_by_key(|(_, order)| *order)
            .map(|(i, _)| i);
        for (i, visitor) in self
            .visitors
            .iter_mut()
            .enumerate()
            .filter(|(_, v)| v.hello.is_some())
        {
            let state = if owner == Some(i) {
                SetupState::Create
            } else {
                SetupState::Waiting
            };
            if visitor.shown != Some(state) {
                visitor
                    .io
                    .send(&ServerMessage::WorldSetup {
                        version: VERSION,
                        state,
                        error: String::new(),
                    })
                    .unwrap_or(());
                visitor.shown = Some(state);
            }
        }
        Ok(None)
    }
    pub fn create(
        &mut self,
        mut settings: Settings,
        password: Option<&str>,
        join_password: Option<&str>,
    ) -> Result<Core, String> {
        settings.validate_supported()?;
        if !sc_world::world_browser::NEW_MODES.contains(&settings.mode)
            || settings.original_version != "2.4"
        {
            return Err("Unsupported new-world settings".into());
        }
        settings.setup_players();
        settings.validate_supported()?;
        // The client never chooses a path, supplies a save, or overwrites one.
        if self.save.try_exists().map_err(|e| e.to_string())? {
            return Err("World already exists".into());
        }
        for v in &mut self.visitors {
            let _ = v.io.send(&ServerMessage::WorldSetup {
                version: VERSION,
                state: SetupState::Creating,
                error: String::new(),
            });
        }
        let mut core = Core::open(
            Config {
                natural_spawning: self.natural_spawning,
                seed: settings.generator_seed(self.started.elapsed().as_millis() as u64),
                flat: false,
                survival: settings.mode != 0,
                save: self.save.clone(),
                source: None,
            },
            self.catalog.clone(),
        )?;
        let join_access = settings.join_access;
        core.apply_initial_rules(settings.rules()?)?;
        core.simulation.set_world_settings(Some(settings));
        #[cfg(not(target_arch = "wasm32"))]
        {
            core.enable_management(password)?;
            core.apply_join_policy(join_access, join_password)?;
        }
        #[cfg(target_arch = "wasm32")]
        let _ = (join_access, join_password);
        core.ensure_adventure_snapshot()?;
        core.save()?;
        Ok(core)
    }
}

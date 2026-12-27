//! Dedicated servers keep the same listener and world lock across world creation.
use crate::server::{Runtime, WorldLock};
use sc_transport::{transport::ServerIo, wire::Wire};
use sc_world::server_management::{
    Action, AdminPassword, Challenge, ManagementReply, ServerKey, Status,
};
use sc_sim::authority::Core;
use sc_world::{catalog::Catalog, protocol::*, world_browser::Settings};
use std::{
    net::{SocketAddr, TcpListener},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

struct Visitor {
    io: ServerIo,
    born: Instant,
    challenge: Option<Challenge>,
}

struct Lobby {
    listener: TcpListener,
    lease: WorldLock,
    visitors: Vec<Visitor>,
    started: Instant,
}

enum State {
    Lobby(Lobby),
    Running(Box<Runtime>),
}

pub struct Service {
    address: SocketAddr,
    state: Option<State>,
    stop: Arc<AtomicBool>,
    ticks: Option<u64>,
    management: Management,
}

struct Management {
    key: Arc<ServerKey>,
    admin: AdminPassword,
    save: PathBuf,
    catalog: Catalog,
    natural_spawning: bool,
}

impl Service {
    pub fn open(
        save: PathBuf,
        bind: SocketAddr,
        catalog: Catalog,
        natural_spawning: bool,
        stop: Arc<AtomicBool>,
        ticks: Option<u64>,
        admin: AdminPassword,
    ) -> Result<Self, String> {
        if let Some(directory) = save.parent() {
            for warning in crate::world_delete::recover(directory) {
                eprintln!("{warning}");
            }
        }
        let lease = WorldLock::acquire(&save)?;
        sc_sim::authority::edit::recover(&save, &lease, &catalog)?;
        if save.try_exists().map_err(|e| e.to_string())? {
            let mut core = Core::open(sc_sim::world_extensions::saved_config(&save)?, catalog)?;
            core.simulation.set_natural_spawning(natural_spawning);
            return Self::from_world(core, lease, bind, stop, ticks, admin);
        }
        let listener = TcpListener::bind(bind).map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let address = listener.local_addr().map_err(|e| e.to_string())?;
        eprintln!("Server awaiting world creation on {address} (protocol {VERSION})");
        Ok(Self {
            address,
            state: Some(State::Lobby(Lobby::new(listener, lease))),
            stop,
            ticks,
            management: Management {
                key: Arc::new(ServerKey::open(&save)?),
                admin,
                save,
                catalog,
                natural_spawning,
            },
        })
    }

    pub fn from_world(
        mut core: Core,
        lease: WorldLock,
        bind: SocketAddr,
        stop: Arc<AtomicBool>,
        ticks: Option<u64>,
        admin: AdminPassword,
    ) -> Result<Self, String> {
        if core.online.is_none() {
            core.ensure_identity()?;
            core.save()?;
        }
        let management = Management {
            key: Arc::new(ServerKey::open(&core.storage.save)?),
            admin,
            save: core.storage.save.clone(),
            catalog: core.simulation.catalog().clone(),
            natural_spawning: core.simulation.natural_spawning(),
        };
        let mut runtime = Runtime::with_lock(core, Some(bind), stop.clone(), None, lease)?;
        runtime.enable_management(management.key.clone(), management.admin.clone());
        Ok(Self {
            address: runtime.address().ok_or("Missing dedicated listener")?,
            state: Some(State::Running(Box::new(runtime))),
            stop,
            ticks,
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
        match self.state.as_mut().ok_or("Missing server state")? {
            State::Lobby(lobby) => {
                if let Some(core) = lobby.poll(&mut self.management)? {
                    let Some(State::Lobby(lobby)) = self.state.take() else {
                        unreachable!()
                    };
                    let mut runtime =
                        Runtime::with_lock(core, None, self.stop.clone(), None, lobby.lease)?;
                    runtime.adopt_listener(lobby.listener);
                    runtime.enable_management(
                        self.management.key.clone(),
                        self.management.admin.clone(),
                    );
                    self.state = Some(State::Running(Box::new(runtime)));
                }
            }
            State::Running(runtime) => {
                runtime.cycle();
                if let Some(listener) = runtime.take_deleted_listener() {
                    let lease = WorldLock::acquire(&self.management.save)?;
                    self.state = Some(State::Lobby(Lobby::new(listener, lease)));
                }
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
    pub fn finish(&mut self) -> Result<(), String> {
        if let Some(State::Running(runtime)) = &mut self.state {
            return runtime.finish();
        }
        Ok(())
    }
}

impl Lobby {
    fn new(listener: TcpListener, lease: WorldLock) -> Self {
        Self {
            listener,
            lease,
            visitors: Vec::new(),
            started: Instant::now(),
        }
    }

    fn poll(&mut self, management: &mut Management) -> Result<Option<Core>, String> {
        for _ in 0..16 {
            match self.listener.accept() {
                Ok((socket, _)) if self.visitors.len() < 16 => {
                    if let Ok(wire) = Wire::new(socket) {
                        self.visitors.push(Visitor {
                            io: ServerIo::Tcp(wire),
                            born: Instant::now(),
                            challenge: None,
                        });
                    }
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e.to_string()),
            }
        }
        let mut created = None;
        self.visitors.retain_mut(|visitor| {
            if created.is_some() || visitor.born.elapsed() > Duration::from_secs(5) {
                return false;
            }
            let Ok(messages) = visitor.io.receive() else {
                return false;
            };
            for message in messages {
                match message {
                    ClientMessage::InspectServer { version, .. } => {
                        visitor.challenge = if version == VERSION {
                            management.key.challenge().ok()
                        } else {
                            None
                        };
                        let status = Status::new(None, visitor.challenge.clone());
                        if visitor.io.send(&ServerMessage::ServerInfo(status)).is_err()
                            || version != VERSION
                        {
                            return false;
                        }
                    }
                    ClientMessage::ManageServer { ciphertext } => {
                        let result = management
                            .key
                            .open_request(visitor.challenge.take(), &ciphertext)
                            .and_then(|action| {
                                management.manage(action, self.started, &mut created)
                            });
                        let _ = visitor.io.send(&ServerMessage::ManagementResult(result));
                        return false;
                    }
                    ClientMessage::Hello { version, .. } => {
                        let error = if version == VERSION {
                            "ui-server-world-missing"
                        } else {
                            "Protocol version mismatch"
                        };
                        let _ = visitor.io.send(&ServerMessage::Error(error.into()));
                        return false;
                    }
                    _ => return false,
                }
            }
            true
        });
        Ok(created)
    }
}

impl Management {
    fn manage(
        &mut self,
        action: Action,
        started: Instant,
        created: &mut Option<Core>,
    ) -> Result<ManagementReply, String> {
        match action {
            Action::Authenticate {
                world: None,
                password,
                ..
            } => {
                self.admin.authorize_management(&password)?;
                Ok(ManagementReply::Authenticated(Box::new(Status::new(
                    None, None,
                ))))
            }
            Action::Create {
                settings,
                password,
                join_password,
            } => {
                self.admin.authorize_management(&password)?;
                *created = Some(
                    self.create(*settings, join_password.as_deref(), started)
                        .map_err(|error| {
                            if error.starts_with("ui-") {
                                error
                            } else {
                                eprintln!("Rejected world setup: {error}");
                                "ui-server-setup-failed".into()
                            }
                        })?,
                );
                Ok(ManagementReply::Created)
            }
            _ => Err("ui-server-world-missing".into()),
        }
    }

    fn create(
        &self,
        settings: Settings,
        join_password: Option<&str>,
        started: Instant,
    ) -> Result<Core, String> {
        if settings.original_version != "2.4" {
            return Err("Unsupported new-world settings".into());
        }
        let (settings, mut config) =
            crate::world_library::new_config(settings, started.elapsed().as_millis() as u64)?;
        config.save.clone_from(&self.save);
        config.natural_spawning = self.natural_spawning;
        if self.save.try_exists().map_err(|e| e.to_string())? {
            return Err("World already exists".into());
        }
        let join_access = settings.join_access;
        let mut core = crate::world_library::initialize(config, settings, self.catalog.clone())?;
        core.apply_join_policy(join_access, join_password)?;
        core.ensure_adventure_snapshot()?;
        core.save()?;
        Ok(core)
    }
}

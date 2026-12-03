//! Dedicated-server bootstrap. The server owns the single save path, creation
//! lease, validation, generation and durable commit. No renderer or UI dependency.
use crate::{
    authority::{Config, Core},
    catalog::Catalog,
    protocol::*,
    server::{Runtime, ServerIo, WorldLock},
    wire::Wire,
    world_browser::Settings,
};
use bevy::{
    app::{ScheduleRunnerPlugin, TerminalCtrlCHandlerPlugin},
    prelude::*,
};
use std::{
    net::{SocketAddr, TcpListener},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

struct Visitor {
    io: ServerIo,
    hello: Option<(String, Option<String>)>,
    last: Instant,
    shown: Option<SetupState>,
    order: Option<u64>,
}
struct Lobby {
    listener: Option<TcpListener>,
    visitors: Vec<Visitor>,
    save: PathBuf,
    lease: Option<WorldLock>,
    catalog: Catalog,
    debug: Option<crate::starter_supplies::Manifest>,
    started: Instant,
    next_order: u64,
    natural_spawning: bool,
}
enum State {
    Lobby(Box<Lobby>),
    Running(Box<Runtime>),
}
#[derive(Resource)]
pub struct Service {
    address: SocketAddr,
    state: Option<State>,
    stop: Arc<AtomicBool>,
    ticks: Option<u64>,
    error: Option<String>,
}
impl Service {
    pub fn open(
        save: PathBuf,
        bind: SocketAddr,
        catalog: Catalog,
        debug: Option<crate::starter_supplies::Manifest>,
        natural_spawning: bool,
        stop: Arc<AtomicBool>,
        ticks: Option<u64>,
    ) -> Result<Self, String> {
        let lease = WorldLock::acquire(&save)?;
        crate::authority::edit::recover(&save, &lease, &catalog)?;
        let state = if save.try_exists().map_err(|e| e.to_string())? {
            let mut core = Core::open(crate::world_rules::saved_config(&save)?, catalog)?;
            core.config.natural_spawning = natural_spawning;
            core.debug = debug.map(crate::debug_tools::Authority::new);
            State::Running(Box::new(Runtime::with_lock(
                core,
                Some(bind),
                stop.clone(),
                None,
                lease,
            )?))
        } else {
            let listener = TcpListener::bind(bind).map_err(|e| e.to_string())?;
            listener.set_nonblocking(true).map_err(|e| e.to_string())?;
            eprintln!(
                "Server awaiting world creation on {} (protocol {VERSION})",
                listener.local_addr().map_err(|e| e.to_string())?
            );
            State::Lobby(Box::new(Lobby {
                listener: Some(listener),
                visitors: Vec::new(),
                save,
                lease: Some(lease),
                catalog,
                debug,
                started: Instant::now(),
                next_order: 0,
                natural_spawning,
            }))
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
            error: None,
        })
    }
    pub fn address(&self) -> SocketAddr {
        self.address
    }
    fn cycle(&mut self) -> Result<(), String> {
        if let Some(State::Lobby(lobby)) = &mut self.state {
            if let Some(core) = lobby.poll()? {
                let listener = lobby
                    .listener
                    .take()
                    .ok_or("World setup listener is missing")?;
                let lease = lobby.lease.take().ok_or("World setup lease is missing")?;
                let mut runtime = Runtime::with_lock(core, None, self.stop.clone(), None, lease)?;
                runtime.adopt_listener(listener);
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
        }
        if let Some(left) = &mut self.ticks {
            *left = left.saturating_sub(1);
            if *left == 0 {
                self.stop.store(true, Ordering::Release);
            }
        }
        Ok(())
    }
    fn finish(&self) -> Result<(), String> {
        if let Some(State::Running(runtime)) = &self.state {
            runtime.core.save()?;
            if let Some(error) = &runtime.error {
                return Err(error.clone());
            }
        }
        self.error.clone().map_or(Ok(()), Err)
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
        let owner = self
            .visitors
            .iter()
            .enumerate()
            .filter_map(|(i, v)| v.order.map(|order| (i, order)))
            .min_by_key(|(_, order)| *order)
            .map(|(i, _)| i);
        let mut proposal = None;
        let mut dead = Vec::new();
        for (index, visitor) in self.visitors.iter_mut().enumerate() {
            let timeout = if visitor.hello.is_some() { 15 } else { 5 };
            if visitor.last.elapsed() > Duration::from_secs(timeout) {
                dead.push(index);
                continue;
            }
            let messages = match visitor.io.receive() {
                Ok(messages) if messages.len() <= 64 => messages,
                _ => {
                    dead.push(index);
                    continue;
                }
            };
            if !messages.is_empty() {
                visitor.last = Instant::now();
            }
            for message in messages {
                match message {
                    ClientMessage::Hello {
                        version,
                        name,
                        token,
                    } if visitor.hello.is_none() => {
                        let error = if version != VERSION {
                            Some("Protocol version mismatch")
                        } else if !crate::server_connection::valid_name(&name) {
                            Some("Invalid player name")
                        } else if token.as_ref().is_some_and(|t| t.len() > 256) {
                            Some("Invalid resume credential")
                        } else {
                            None
                        };
                        if let Some(error) = error {
                            let _ = visitor.io.send(&ServerMessage::Error(error.into()));
                            dead.push(index);
                            break;
                        }
                        // An empty server has no existing characters. A token
                        // from a different world at this address is not reused;
                        // the client replaces it only after a durable Welcome.
                        visitor.hello = Some((name.trim().into(), None));
                        visitor.order = Some(self.next_order);
                        self.next_order += 1;
                    }
                    ClientMessage::Ping { nonce } if visitor.hello.is_some() => {
                        if visitor.io.send(&ServerMessage::Pong { nonce }).is_err() {
                            dead.push(index);
                            break;
                        }
                    }
                    ClientMessage::CreateWorld { settings } if visitor.hello.is_some() => {
                        if owner == Some(index)
                            && visitor.shown == Some(SetupState::Create)
                            && proposal.is_none()
                        {
                            proposal = Some((index, *settings));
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
        if let Some((owner, settings)) = proposal.filter(|(i, _)| !dead.contains(i)) {
            let result = self.create(settings);
            match result {
                Ok(core) => {
                    dead.sort_unstable();
                    dead.dedup();
                    for i in dead.into_iter().rev() {
                        self.visitors.remove(i);
                    }
                    return Ok(Some(core));
                }
                Err(error) => {
                    eprintln!("Rejected world setup: {error}");
                    // Restore every client's form/waiting screen after a failed
                    // generation or durable save, without dropping the lease.
                    for visitor in &mut self.visitors {
                        visitor.shown = None;
                    }
                    self.visitors[owner].shown = Some(SetupState::Create);
                    let _ = self.visitors[owner].io.send(&ServerMessage::WorldSetup {
                        version: VERSION,
                        state: SetupState::Create,
                        error: "ui-server-setup-failed".into(),
                    });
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
    fn create(&mut self, mut settings: Settings) -> Result<Core, String> {
        settings.validate_supported()?;
        if !crate::world_browser::NEW_MODES.contains(&settings.mode)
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
                legacy: None,
                source: None,
            },
            self.catalog.clone(),
        )?;
        core.apply_initial_rules(settings.rules()?)?;
        core.world_settings = Some(settings);
        core.debug = self.debug.clone().map(crate::debug_tools::Authority::new);
        core.ensure_adventure_snapshot()?;
        core.save()?;
        Ok(core)
    }
}
#[derive(Resource)]
struct Finished(Arc<Mutex<Option<Result<(), String>>>>);
impl Finished {
    fn record(&self, result: Result<(), String>) {
        // Only the shutdown report is behind this mutex; saving still runs even
        // if a previous reporter unwound while holding the result channel.
        *self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(result);
    }
    fn take(&self) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|_| "Server shutdown report mutex was poisoned")?
            .take()
            .unwrap_or_else(|| Err("Server exited before shutdown".into()))
    }
}
pub fn run(service: Service) -> Result<(), String> {
    let result = Arc::new(Mutex::new(None));
    let mut app = App::new();
    app.add_plugins(
        MinimalPlugins.set(ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(
            1. / HZ,
        ))),
    )
    .add_plugins(TerminalCtrlCHandlerPlugin)
    .insert_resource(Time::<Fixed>::from_hz(HZ))
    .insert_resource(service)
    .insert_resource(Finished(result.clone()))
    .add_systems(
        FixedUpdate,
        |mut service: ResMut<Service>, mut exit: MessageWriter<AppExit>| {
            if service.stop.load(Ordering::Acquire) {
                exit.write(AppExit::Success);
                return;
            }
            if let Err(error) = service.cycle() {
                service.error = Some(error);
                exit.write(AppExit::error());
            }
        },
    )
    .add_systems(
        Last,
        |service: Res<Service>, mut exits: MessageReader<AppExit>, result: Res<Finished>| {
            if exits.read().next().is_some() {
                result.record(service.finish());
            }
        },
    );
    app.run();
    Finished(result).take()
}

#[cfg(test)]
#[path = "server_setup_tests.rs"]
mod tests;

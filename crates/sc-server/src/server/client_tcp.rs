//! The renderer owns commands and snapshots, while the socket is serviced independently.
use super::{Echo, EchoSlot};
use sc_world::protocol::{ClientMessage, ServerMessage};
use sc_electric::wire::{Traffic, Wire};
use std::{
    net::SocketAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

const BATCHES: usize = 4;
const COMMANDS: usize = 256;

type Batch = Result<Vec<ServerMessage>, String>;

pub struct Connection {
    address: SocketAddr,
    outgoing: Option<SyncSender<ClientMessage>>,
    incoming: Mutex<Receiver<Batch>>,
    echo: EchoSlot,
    wire_id: u64,
    traffic: Arc<[AtomicU64; 2]>,
    worker: Option<JoinHandle<()>>,
}

impl Connection {
    pub(super) fn start(wire: Wire) -> Result<Self, String> {
        let address = wire.peer_addr().map_err(|error| error.to_string())?;
        let (outgoing, commands) = mpsc::sync_channel(COMMANDS);
        let (batches, incoming) = mpsc::sync_channel(BATCHES);
        let echo = EchoSlot::default();
        let reply = echo.clone();
        let initial = wire.traffic();
        let traffic = Arc::new([AtomicU64::new(initial.received), AtomicU64::new(initial.sent)]);
        let shared_traffic = traffic.clone();
        let worker = thread::Builder::new()
            .name("Survivalcraft TCP".into())
            .spawn(move || {
                if let Err(error) = pump(wire, commands, &batches, reply, &shared_traffic) {
                    let _ = batches.try_send(Err(error.to_string()));
                }
            })
            .map_err(|error| error.to_string())?;
        Ok(Self {
            address,
            outgoing: Some(outgoing),
            incoming: Mutex::new(incoming),
            echo,
            wire_id: initial.id,
            traffic,
            worker: Some(worker),
        })
    }

    pub(super) fn address(&self) -> SocketAddr {
        self.address
    }

    pub(super) fn send(&self, command: &ClientMessage) -> Result<(), String> {
        self.outgoing
            .as_ref()
            .ok_or("Server disconnected")?
            .send(command.clone())
            .map_err(|error| error.to_string())?;
        if let Some(worker) = &self.worker {
            worker.thread().unpark();
        }
        Ok(())
    }

    pub(super) fn receive(&mut self) -> Batch {
        let incoming = self.incoming.get_mut().map_err(|error| error.to_string())?;
        let mut messages = Vec::new();
        for _ in 0..BATCHES {
            match incoming.try_recv() {
                Ok(Ok(batch)) => messages.extend(batch),
                Ok(Err(error)) if messages.is_empty() => return Err(error),
                Err(TryRecvError::Disconnected) if messages.is_empty() => {
                    return Err("Server disconnected".into());
                }
                _ => break,
            }
        }
        Ok(messages)
    }

    pub(super) fn take_echo(&self) -> Option<Echo> {
        self.echo.lock().ok()?.take()
    }

    pub(super) fn traffic(&self) -> Traffic {
        Traffic {
            id: self.wire_id,
            received: self.traffic[0].load(Ordering::Relaxed),
            sent: self.traffic[1].load(Ordering::Relaxed),
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.outgoing.take();
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}

fn pump(
    mut wire: Wire,
    commands: Receiver<ClientMessage>,
    batches: &SyncSender<Batch>,
    echo: EchoSlot,
    traffic: &[AtomicU64; 2],
) -> std::io::Result<()> {
    let mut pending = None;
    loop {
        for _ in 0..COMMANDS {
            match commands.try_recv() {
                Ok(command) => wire.send(&command)?,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return wire.flush(),
            }
        }
        if pending.is_none() {
            let received = wire.receive::<ServerMessage>()?;
            if let Some(nonce) = received.iter().rev().find_map(|message| match message {
                ServerMessage::Pong { nonce } => Some(*nonce),
                _ => None,
            }) && let Ok(mut echo) = echo.lock()
            {
                *echo = Some(Echo::now(nonce));
            }
            if !received.is_empty() {
                pending = Some(received);
            }
        } else {
            wire.flush()?;
        }
        let sample = wire.traffic();
        traffic[0].store(sample.received, Ordering::Relaxed);
        traffic[1].store(sample.sent, Ordering::Relaxed);
        if let Some(batch) = pending.take() {
            match batches.try_send(Ok(batch)) {
                Ok(()) => {}
                Err(TrySendError::Full(batch)) => pending = batch.ok(),
                Err(TrySendError::Disconnected(_)) => return Ok(()),
            }
        }
        thread::park_timeout(Duration::from_millis(1));
    }
}

//! Shared message queues, QUIC/WebSocket client transport, and local server thread handle.
#[cfg(not(target_arch = "wasm32"))]
pub use crate::quic::Listener;
use crate::wire::Traffic;

#[cfg(target_arch = "wasm32")]
pub enum Listener {}
#[cfg(target_arch = "wasm32")]
impl Listener {
    pub fn bind(_: SocketAddr) -> std::io::Result<Self> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
    pub fn accept(&mut self) -> std::io::Result<(ServerIo, SocketAddr)> {
        match *self {}
    }
    pub fn local_addr(&self) -> std::io::Result<SocketAddr> {
        match *self {}
    }
}
use bevy::platform::time::Instant;
use sc_world::protocol::{ClientMessage, ServerMessage};
use std::{
    collections::VecDeque,
    net::SocketAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
    },
    thread::JoinHandle,
    time::Duration,
};

#[derive(Clone, Copy)]
pub struct Echo {
    pub nonce: u64,
    pub arrived: Instant,
    pub elapsed: Option<Duration>,
}

impl Echo {
    pub(crate) fn now(nonce: u64) -> Self {
        Self {
            nonce,
            arrived: Instant::now(),
            elapsed: None,
        }
    }
}

pub(crate) type EchoSlot = Arc<Mutex<Option<Echo>>>;
type LocalOverflow = Arc<Mutex<VecDeque<ServerMessage>>>;

pub const LOCAL_TERRAIN_INFLIGHT_LIMIT: usize = 32;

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

pub enum ServerIo {
    #[cfg(not(target_arch = "wasm32"))]
    Remote(Box<crate::quic::Server>),
    Local {
        tx: SyncSender<ServerMessage>,
        rx: Mutex<Receiver<ClientMessage>>,
        echo: EchoSlot,
        overflow: LocalOverflow,
        terrain_inflight: Arc<AtomicUsize>,
    },
}

impl ServerIo {
    pub fn is_remote(&self) -> bool {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Remote(_) => true,
            _ => false,
        }
    }

    pub fn compress_output(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Self::Remote(wire) = self {
            wire.compress = true;
        }
    }

    pub fn backlogged(&self) -> bool {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Remote(wire) => wire.backlogged(),
            Self::Local { overflow, .. } => overflow.lock().is_ok_and(|p| !p.is_empty()),
        }
    }

    pub fn terrain_backlogged(&self) -> bool {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Remote(wire) => wire.terrain_backlogged(),
            Self::Local {
                terrain_inflight, ..
            } => terrain_inflight.load(Ordering::Acquire) >= LOCAL_TERRAIN_INFLIGHT_LIMIT,
        }
    }

    pub fn send_counted(&mut self, m: &ServerMessage) -> Result<usize, String> {
        self.send_message(m, true).map(|bytes| bytes.unwrap_or(0))
    }

    pub fn supports_local_share(&self) -> bool {
        !cfg!(target_arch = "wasm32") && matches!(self, Self::Local { .. })
    }

    pub fn receive(&mut self) -> Result<Vec<ClientMessage>, String> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Remote(w) => w.receive(),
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
        self.send_counted(m).map(|_| ())
    }

    /// Send a replaceable message (Snapshot/Pong), skipping it under local backpressure.
    pub fn send_replaceable(&mut self, m: &ServerMessage) -> Result<bool, String> {
        self.send_replaceable_counted(m).map(|sent| sent.is_some())
    }

    pub fn send_replaceable_counted(&mut self, m: &ServerMessage) -> Result<Option<usize>, String> {
        self.send_message(m, false)
    }

    fn send_message(&mut self, m: &ServerMessage, reliable: bool) -> Result<Option<usize>, String> {
        let (tx, echo, overflow, terrain_inflight) = match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Remote(w) => return w.send(m).map(Some),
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

pub enum ClientIo {
    #[cfg(not(target_arch = "wasm32"))]
    Remote(Box<crate::quic::Client>),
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
    pub fn is_remote(&self) -> bool {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Remote(_) => true,
            _ => false,
        }
    }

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

    pub fn take_echo(&mut self) -> Option<Echo> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Remote(worker) => worker.echo.lock().ok()?.take(),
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
            #[cfg(not(target_arch = "wasm32"))]
            Self::Remote(worker) => Some(worker.address()),
            Self::Local { .. } => None,
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            Self::Web(_) => None,
        }
    }

    pub fn traffic(&self) -> Option<Traffic> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Remote(worker) => Some(worker.traffic()),
            Self::Local { .. } => None,
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            Self::Web(_) => None,
        }
    }

    pub fn connect(address: SocketAddr) -> Result<Self, String> {
        Self::connect_with_timeout(address, Duration::from_secs(5))
    }

    pub fn connect_with_timeout(address: SocketAddr, timeout: Duration) -> Result<Self, String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            crate::quic::Client::connect(address, timeout)
                .map(|client| Self::Remote(Box::new(client)))
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (address, timeout);
            Err("Native transport unavailable".into())
        }
    }

    pub fn receive_control(&mut self) -> Result<Vec<ServerMessage>, String> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Self::Remote(client) = self {
            return client.receive(false);
        }
        self.receive()
    }

    pub fn send(&mut self, m: &ClientMessage) -> Result<(), String> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Remote(worker) => worker.send(m),
            Self::Local { tx, .. } => tx.try_send(m.clone()).map_err(|e| e.to_string()),
            #[cfg(all(target_arch = "wasm32", feature = "web-preview"))]
            Self::Web(socket) => socket.send(m),
        }
    }

    pub fn receive(&mut self) -> Result<Vec<ServerMessage>, String> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Self::Remote(worker) => worker.receive(true),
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

pub fn local_pair() -> (ServerIo, ClientIo) {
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
    pub fn from_thread(stop: Arc<AtomicBool>, thread: JoinHandle<Result<(), String>>) -> Self {
        Self {
            stop,
            thread: Some(thread),
        }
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

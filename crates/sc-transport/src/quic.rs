//! One bidirectional gameplay stream and one lower-priority terrain stream.
//! No socket I/O on the simulation or presentation threads.
use crate::{
    tls,
    transport::{Echo, EchoSlot, ServerIo, is_terrain_message},
    wire::{self, MAX_QUEUED, Traffic},
};
use quinn::{Connection, Endpoint, RecvStream, SendStream};
use sc_world::protocol::{ClientMessage, ServerMessage};
use std::{
    io,
    net::SocketAddr,
    sync::{Arc, Mutex, OnceLock, atomic::Ordering},
    time::Duration,
};
use tokio::{
    runtime::{Builder, Runtime},
    sync::{OwnedSemaphorePermit, Semaphore, mpsc},
    time::timeout,
};

fn runtime() -> io::Result<&'static Runtime> {
    static RUNTIME: OnceLock<io::Result<Runtime>> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .thread_name("game network")
                .build()
        })
        .as_ref()
        .map_err(|e| io::Error::new(e.kind(), e.to_string()))
}

pub struct Listener {
    local: SocketAddr,
    incoming: mpsc::Receiver<(ServerIo, SocketAddr)>,
    task: tokio::task::JoinHandle<()>,
}

impl Listener {
    pub fn bind(addr: SocketAddr) -> io::Result<Self> {
        let rt = runtime()?;
        let _guard = rt.enter();
        let endpoint = Endpoint::server(tls::server()?, addr)?;
        let local = endpoint.local_addr()?;
        let (tx, incoming) = mpsc::channel(32);
        let task = rt.spawn(async move {
            while let Some(request) = endpoint.accept().await {
                let Ok(slot) = tx.clone().try_reserve_owned() else {
                    request.refuse();
                    continue;
                };
                tokio::spawn(async move {
                    let handshake = async {
                        let conn = request.await.ok()?;
                        let addr = conn.remote_address();
                        let (tx, mut rx) = conn.accept_bi().await.ok()?;
                        let mut marker = [0];
                        rx.read_exact(&mut marker).await.ok()?;
                        if marker != [0] {
                            return None;
                        }
                        Some((
                            ServerIo::Remote(Box::new(Server::new(conn, tx, rx).await?)),
                            addr,
                        ))
                    };
                    if let Ok(Some(peer)) = timeout(Duration::from_secs(5), handshake).await {
                        slot.send(peer);
                    }
                });
            }
        });
        Ok(Self {
            local,
            incoming,
            task,
        })
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        Ok(self.local)
    }

    pub fn accept(&mut self) -> io::Result<(ServerIo, SocketAddr)> {
        self.incoming.try_recv().map_err(|e| match e {
            mpsc::error::TryRecvError::Empty => io::ErrorKind::WouldBlock.into(),
            mpsc::error::TryRecvError::Disconnected => io::ErrorKind::NotConnected.into(),
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.task.abort();
    }
}

// Bound by both item count and bytes, including the current write in progress.
struct Item<T> {
    after: u64,
    value: T,
    _permit: OwnedSemaphorePermit,
}
type Inbox<T> = mpsc::Receiver<Item<T>>;
struct Queue<T> {
    tx: mpsc::Sender<Item<T>>,
    bytes: Arc<Semaphore>,
}

fn queue<T>() -> (Queue<T>, Inbox<T>) {
    let (tx, rx) = mpsc::channel(256);
    (
        Queue {
            tx,
            bytes: Arc::new(Semaphore::new(MAX_QUEUED)),
        },
        rx,
    )
}

struct Outbox {
    queue: Queue<Vec<u8>>,
    _lifetime: tokio::sync::oneshot::Sender<()>,
}
impl Outbox {
    fn send(&self, after: u64, value: Vec<u8>) -> Result<usize, String> {
        let n = value.len();
        let permit = self
            .queue
            .bytes
            .clone()
            .try_acquire_many_owned(n as u32)
            .map_err(|_| "Network send budget exceeded")?;
        self.queue
            .tx
            .try_send(Item {
                after,
                value,
                _permit: permit,
            })
            .map_err(|e| e.to_string())?;
        Ok(n)
    }
    fn closed(&self) -> bool {
        self.queue.tx.is_closed()
    }
    fn pending(&self) -> usize {
        MAX_QUEUED - self.queue.bytes.available_permits()
    }
}

async fn write_frames(
    mut stream: SendStream,
    mut rx: Inbox<Vec<u8>>,
    terrain: bool,
) -> io::Result<()> {
    while let Some(item) = rx.recv().await {
        if terrain {
            stream.write_all(&item.after.to_le_bytes()).await?;
        }
        stream.write_all(&item.value).await?;
    }
    stream.finish().map_err(io::Error::other)?;
    stream.stopped().await.map_err(io::Error::other)?;
    Ok(())
}

fn writer(stream: SendStream, terrain: bool) -> Outbox {
    let (out, rx) = queue();
    let (lifetime, closed) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let drain = async {
            let _ = closed.await;
            tokio::time::sleep(Duration::from_secs(3)).await;
        };
        tokio::select! {
            _ = write_frames(stream, rx, terrain) => {},
            _ = drain => {},
        }
    });
    Outbox {
        queue: out,
        _lifetime: lifetime,
    }
}

async fn read_frames<T>(
    mut stream: RecvStream,
    queue: &Queue<T>,
    compressed: bool,
    terrain: bool,
    decode: impl Fn(&[u8]) -> io::Result<T>,
) -> io::Result<()> {
    loop {
        let after = if terrain {
            let mut seq = [0; 8];
            match stream.read_exact(&mut seq).await {
                Ok(()) => {}
                // A clean terrain FIN can precede the final control reply.
                Err(quinn::ReadExactError::FinishedEarly(0)) => return Ok(()),
                Err(error) => return Err(io::Error::other(error)),
            }
            u64::from_le_bytes(seq)
        } else {
            0
        };
        let mut header = [0; 4];
        stream
            .read_exact(&mut header)
            .await
            .map_err(io::Error::other)?;
        let (len, packed) = wire::header_parts(u32::from_le_bytes(header), compressed)?;
        let mut body = vec![0; len];
        stream
            .read_exact(&mut body)
            .await
            .map_err(io::Error::other)?;
        let size = wire::decoded_size(&body, packed)?;
        let permit = queue
            .bytes
            .clone()
            .acquire_many_owned(size as u32)
            .await
            .map_err(io::Error::other)?;
        let value = wire::unpack(&body, packed, size, &decode)?;
        if queue
            .tx
            .send(Item {
                after,
                value,
                _permit: permit,
            })
            .await
            .is_err()
        {
            return Ok(());
        }
    }
}

fn take<T>(rx: &mut Inbox<T>) -> Result<Vec<T>, String> {
    let mut batch = Vec::new();
    for _ in 0..256 {
        match rx.try_recv() {
            Ok(item) => batch.push(item.value),
            Err(mpsc::error::TryRecvError::Disconnected) if batch.is_empty() => {
                return Err("Disconnected".into());
            }
            Err(_) => break,
        }
    }
    Ok(batch)
}

pub struct Server {
    conn: Connection,
    anchor: u64,
    control: Outbox,
    terrain: Option<Outbox>,
    commands: Inbox<ClientMessage>,
    sequence: u64,
    pub(crate) compress: bool,
}

impl Server {
    async fn new(conn: Connection, tx: SendStream, rx: RecvStream) -> Option<Self> {
        let native = conn
            .handshake_data()?
            .downcast::<quinn::crypto::rustls::HandshakeData>()
            .ok()?
            .protocol
            .as_deref()
            == Some(tls::NATIVE);
        let terrain = if native {
            let stream = conn.open_uni().await.ok()?;
            stream.set_priority(-1).ok()?;
            Some(writer(stream, true))
        } else {
            None
        };
        let (queue, commands) = queue();
        tokio::spawn(async move {
            tokio::select! {
                _ = queue.tx.closed() => {},
                _ = read_frames(rx, &queue, false, false, |bytes| Ok(serde_json::from_slice(bytes)?)) => {},
            }
        });
        Some(Self {
            conn,
            anchor: 0,
            control: writer(tx, false),
            terrain,
            commands,
            sequence: 0,
            compress: false,
        })
    }

    pub(crate) fn send(
        &mut self,
        message: &ServerMessage,
        reliable: bool,
    ) -> Result<usize, String> {
        let frame = wire::encode_server(message, self.compress).map_err(|e| e.to_string())?;
        if is_terrain_message(message)
            && let Some(bulk) = &self.terrain
        {
            return bulk.send(self.sequence, frame).map(|n| n + 8);
        }
        let snapshot = matches!(message, ServerMessage::Snapshot { .. });
        if snapshot
            && !reliable
            && self.terrain.is_some()
            && self.anchor > 0
            && self
                .conn
                .max_datagram_size()
                .is_some_and(|limit| frame.len() + 8 <= limit)
        {
            let packet = [self.anchor.to_le_bytes().as_slice(), &frame].concat();
            // The path MTU can shrink after the check. Preserve the full frame on fallback.
            if self.conn.send_datagram(packet.into()).is_ok() {
                return Ok(frame.len() + 8);
            }
        }
        let bytes = self.control.send(0, frame)?;
        self.sequence += 1;
        if snapshot {
            self.anchor = self.sequence;
        }
        // A snapshot acknowledging a command must follow its result and inventory changes.
        if matches!(
            message,
            ServerMessage::WorldReset { .. } | ServerMessage::Result { .. }
        ) {
            self.anchor = 0;
        }
        Ok(bytes)
    }

    pub(crate) fn receive(&mut self) -> Result<Vec<ClientMessage>, String> {
        if self.control.closed() || self.terrain.as_ref().is_some_and(Outbox::closed) {
            self.commands.close();
        }
        take(&mut self.commands)
    }
    pub(crate) fn backlogged(&self) -> bool {
        self.control.pending() >= 12 * 1024
    }
    pub(crate) fn terrain_backlogged(&self) -> bool {
        self.terrain.as_ref().unwrap_or(&self.control).pending() >= 4096
    }
}

// The anchor is the sequence of the most recent *reliable* snapshot.
// Only a newer tick from the same view and life can supersede it.
#[derive(Default)]
struct Latest {
    key: (u64, u64),
    message: Option<ServerMessage>,
}

impl Latest {
    fn decode(packet: &[u8]) -> io::Result<Self> {
        let Some((prefix, frame)) = packet.split_first_chunk::<8>() else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        let anchor = u64::from_le_bytes(*prefix);
        let Some((header, body)) = frame.split_first_chunk::<4>() else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        let (size, packed) = wire::header_parts(u32::from_le_bytes(*header), true)?;
        if size != body.len() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let decoded = wire::decoded_size(body, packed)?;
        let msg = wire::unpack(body, packed, decoded, sc_world::terrain_wire::read_message)?;
        let ServerMessage::Snapshot { tick, .. } = msg else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        Ok(Self {
            key: (anchor, tick),
            message: Some(msg),
        })
    }
}

pub struct Client {
    conn: Connection,
    id: u64,
    commands: Outbox,
    control: Inbox<ServerMessage>,
    terrain: Inbox<ServerMessage>,
    pending: Option<Item<ServerMessage>>,
    sequence: u64,
    reset: u64,
    anchor: u64,
    latest: Arc<Mutex<Latest>>,
    pub(crate) echo: EchoSlot,
}

impl Client {
    pub(crate) fn connect(addr: SocketAddr, limit: Duration) -> Result<Self, String> {
        let rt = runtime().map_err(|e| e.to_string())?;
        rt.block_on(async {
            timeout(limit, Self::open(addr))
                .await
                .map_err(|_| "Server handshake timed out".to_owned())?
                .map_err(|e| e.to_string())
        })
    }

    async fn open(addr: SocketAddr) -> io::Result<Self> {
        let mut endpoint = Endpoint::client(SocketAddr::new(
            if addr.is_ipv4() {
                std::net::Ipv4Addr::UNSPECIFIED.into()
            } else {
                std::net::Ipv6Addr::UNSPECIFIED.into()
            },
            0,
        ))?;
        endpoint.set_default_client_config(tls::client()?);
        let conn = endpoint
            .connect(addr, "localhost")
            .map_err(io::Error::other)?
            .await?;
        let (mut tx, rx) = conn.open_bi().await?;
        tx.write_all(&[0]).await?;
        let echo = EchoSlot::default();
        let slot = echo.clone();
        let (play, control) = queue();
        let (land, terrain) = queue();
        let latest = Arc::<Mutex<Latest>>::default();
        let snapshots = latest.clone();
        let realtime = conn.clone();
        tokio::spawn(async move {
            let decode = |body: &[u8]| {
                let message = sc_world::terrain_wire::read_message(body)?;
                if let ServerMessage::Pong { nonce } = message
                    && let Ok(mut echo) = slot.lock()
                {
                    *echo = Some(Echo::now(nonce));
                }
                Ok(message)
            };
            let control = read_frames(rx, &play, true, false, decode);
            tokio::pin!(control);
            loop {
                tokio::select! {
                    _ = play.tx.closed() => break,
                    _ = &mut control => break,
                    Ok(packet) = realtime.read_datagram() => {
                        let Ok(new) = Latest::decode(&packet) else { break };
                        let Ok(mut slot) = snapshots.lock() else { break };
                        if new.key > slot.key { *slot = new; }
                    }
                }
            }
        });
        let peer = conn.clone();
        tokio::spawn(async move {
            let read = async {
                let stream = peer.accept_uni().await?;
                read_frames(stream, &land, true, true, |bytes| {
                    let message = sc_world::terrain_wire::read_message(bytes)?;
                    if !is_terrain_message(&message) {
                        return Err(io::Error::other("Expected terrain"));
                    }
                    Ok(message)
                })
                .await
            };
            tokio::select! {
                _ = land.tx.closed() => {},
                result = read => {
                    if result.is_err() {
                        peer.close(1u32.into(), b"invalid terrain stream");
                    }
                },
            }
        });
        Ok(Self {
            conn,
            id: wire::NEXT_WIRE_ID.fetch_add(1, Ordering::Relaxed),
            commands: writer(tx, false),
            control,
            terrain,
            pending: None,
            sequence: 0,
            reset: 0,
            anchor: 0,
            latest,
            echo,
        })
    }

    pub(crate) fn send(&self, message: &ClientMessage) -> Result<(), String> {
        let frame = wire::encode_json(message, false).map_err(|e| e.to_string())?;
        self.commands.send(0, frame)?;
        Ok(())
    }

    pub(crate) fn address(&self) -> SocketAddr {
        self.conn.remote_address()
    }
    pub(crate) fn traffic(&self) -> Traffic {
        let stats = self.conn.stats();
        Traffic {
            id: self.id,
            received: stats.udp_rx.bytes,
            sent: stats.udp_tx.bytes,
        }
    }

    pub(crate) fn receive(&mut self, bulk: bool) -> Result<Vec<ServerMessage>, String> {
        if self.reset > 0 && self.commands.closed() {
            self.control.close();
        }
        let mut batch = take(&mut self.control)?;
        for message in &batch {
            self.sequence += 1;
            match message {
                ServerMessage::WorldReset { .. } | ServerMessage::Welcome { .. } => {
                    self.reset = self.sequence;
                    self.anchor = 0;
                }
                ServerMessage::Snapshot { .. } => self.anchor = self.sequence,
                ServerMessage::Result { .. } => self.anchor = 0,
                _ => {}
            }
        }
        if let Ok(mut latest) = self.latest.lock()
            && self.anchor != 0
            && latest.key.0 == self.anchor
            && let Some(msg) = latest.message.take()
        {
            batch.push(msg);
        }
        if bulk {
            // Never pass an earlier view change or resurrect a previous world.
            for _ in 0..32 {
                let Some(frame) = self.pending.take().or_else(|| self.terrain.try_recv().ok())
                else {
                    break;
                };
                if frame.after > self.sequence {
                    self.pending = Some(frame);
                    break;
                }
                if frame.after >= self.reset {
                    batch.push(frame.value);
                }
            }
        }
        Ok(batch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_world::horizon::Reply;
    use std::time::Instant;
    fn wait<T>(mut poll: impl FnMut() -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if let Some(value) = poll() {
                return value;
            }
            assert!(Instant::now() < deadline, "QUIC loopback timed out");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    fn pair(listener: &mut Listener) -> (ServerIo, Client) {
        let client =
            Client::connect(listener.local_addr().unwrap(), Duration::from_secs(3)).unwrap();
        let (server, _) = wait(|| listener.accept().ok());
        (server, client)
    }
    #[test]
    fn bad_frames_isolate_the_peer_and_final_reply_survives_drop() {
        let mut listener = Listener::bind(([127, 0, 0, 1], 0).into()).unwrap();
        let (mut healthy, mut client) = pair(&mut listener);
        for frame in [
            ((wire::MAX_FRAME as u32) + 1).to_le_bytes().to_vec(),
            vec![3, 0, 0, 0, b'b', b'a', b'd'],
            vec![1, 0, 0, 128, 0],
        ] {
            let (mut server, bad) = pair(&mut listener);
            bad.commands.send(0, frame).unwrap();
            wait(|| server.receive().err());
        }
        drop(listener);
        client.send(&ClientMessage::Ping { nonce: 42 }).unwrap();
        assert!(matches!(
            wait(|| healthy.receive().unwrap().pop()),
            ClientMessage::Ping { nonce: 42 }
        ));
        healthy.send(&ServerMessage::Pong { nonce: 42 }).unwrap();
        drop(healthy);
        assert!(matches!(
            wait(|| client.receive(true).unwrap().pop()),
            ServerMessage::Pong { nonce: 42 }
        ));
    }
    #[test]
    fn snapshots_wait_for_reliable_transitions_and_ignore_reordering() {
        let mut listener = Listener::bind(([127, 0, 0, 1], 0).into()).unwrap();
        let (mut server, mut client) = pair(&mut listener);
        let snapshot = |tick| {
            serde_json::from_value(serde_json::json!({"Snapshot":{
                "game_time":0.0,"tick":tick,"elapsed":0.0,"revision":0,"others":[],
                "you":{"id":1,"position":[0,0,0],"yaw":0,"pitch":0,"flying":false,
                    "health":1,"food":1,"air":1,"selected":0,"acknowledged":tick}
            }}))
            .unwrap()
        };
        server.send(&snapshot(1)).unwrap();
        server.send_replaceable(&snapshot(3)).unwrap();
        server.send_replaceable(&snapshot(2)).unwrap();
        wait(|| (client.latest.lock().unwrap().key == (1, 3)).then_some(()));
        wait(|| (!client.control.is_empty()).then_some(()));
        let batch = client.receive(false).unwrap();
        assert!(matches!(
            &batch[..],
            [
                ServerMessage::Snapshot { tick: 1, .. },
                ServerMessage::Snapshot { tick: 3, .. }
            ]
        ));
        let mut large = snapshot(4);
        let ServerMessage::Snapshot { others, .. } = &mut large else {
            unreachable!()
        };
        others.push(
            serde_json::from_value(serde_json::json!({
                "id":2, "name":"x".repeat(2048),"position":[0,0,0],"yaw":0,"pitch":0,
                "flying":false,"health":1
            }))
            .unwrap(),
        );
        server.send_replaceable(&large).unwrap();
        server.send_replaceable(&snapshot(5)).unwrap();
        wait(|| (client.latest.lock().unwrap().key == (2, 5)).then_some(()));
        wait(|| (!client.control.is_empty()).then_some(()));
        let batch = client.receive(false).unwrap();
        assert!(matches!(
            &batch[..],
            [
                ServerMessage::Snapshot { tick: 4, .. },
                ServerMessage::Snapshot { tick: 5, .. }
            ]
        ));
        server
            .send(&ServerMessage::Result {
                sequence: 6,
                accepted: true,
                reason: String::new(),
            })
            .unwrap();
        server.send_replaceable(&snapshot(6)).unwrap();
        wait(|| (client.control.len() == 2).then_some(()));
        assert!(matches!(
            &client.receive(true).unwrap()[..],
            [
                ServerMessage::Result { .. },
                ServerMessage::Snapshot { tick: 6, .. }
            ]
        ));
        server
            .send(&ServerMessage::WorldReset { tick: 0, resets: 1 })
            .unwrap();
        server.send_replaceable(&snapshot(0)).unwrap();
        wait(|| (client.control.len() == 2).then_some(()));
        assert!(matches!(
            &client.receive(true).unwrap()[..],
            [
                ServerMessage::WorldReset { .. },
                ServerMessage::Snapshot { tick: 0, .. }
            ]
        ));
    }

    #[test]
    fn terrain_fin_does_not_discard_a_later_control_reply() {
        let mut listener = Listener::bind(([127, 0, 0, 1], 0).into()).unwrap();
        let (mut server, mut client) = pair(&mut listener);
        server
            .send(&ServerMessage::WorldReset { tick: 3, resets: 1 })
            .unwrap();
        wait(|| client.receive(true).unwrap().pop());
        let ServerIo::Remote(peer) = &mut server else {
            unreachable!()
        };
        peer.terrain.take();
        wait(|| client.terrain.is_closed().then_some(()));
        assert!(client.receive(true).unwrap().is_empty());
        server
            .send(&ServerMessage::Error("closing".into()))
            .unwrap();
        drop(server);
        assert!(matches!(
            wait(|| client.receive(true).unwrap().pop()),
            ServerMessage::Error(_)
        ));
    }

    #[test]
    fn world_reset_invalidates_queued_terrain_while_control_keeps_moving() {
        let mut listener = Listener::bind(([127, 0, 0, 1], 0).into()).unwrap();
        let (mut server, mut client) = pair(&mut listener);
        let tile = |id| ServerMessage::Horizon(id, Reply::Missing);
        server.send(&tile(1)).unwrap();
        server
            .send(&ServerMessage::WorldReset { tick: 3, resets: 1 })
            .unwrap();
        server.send(&tile(2)).unwrap();
        assert!(matches!(
            wait(|| client.receive(false).unwrap().pop()),
            ServerMessage::WorldReset { .. }
        ));
        let batch = wait(|| {
            let b = client.receive(true).unwrap();
            (!b.is_empty()).then_some(b)
        });
        assert!(matches!(
            &batch[..],
            [ServerMessage::Horizon(2, Reply::Missing)]
        ));
    }
}

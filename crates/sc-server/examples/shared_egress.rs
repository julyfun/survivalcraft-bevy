//! Loopback matches sharing a single rate-limited QUIC downlink.
//! Set SURVIVALCRAFT_EGRESS_KBPS in KiB/s to match the simulated link.
//! cargo dev -p sc-server --example shared_egress -- 512 4 1
use bevy::math::{IVec2, IVec3, Vec3};
use sc_server::server::Runtime;
use sc_sim::authority::{Config, Core};
use sc_transport::transport::ClientIo;
use sc_world::{
    catalog::Catalog,
    inventory::Inventory,
    locomotion::{Body, EYE},
    protocol::*,
};
use serde_json::{Value, json};
use std::{
    collections::{HashSet, VecDeque},
    net::{SocketAddr, UdpSocket},
    path::Path,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const WINDOW: Duration = Duration::from_secs(15);
const DELAY: Duration = Duration::from_millis(45);
const LOOPBACK: ([u8; 4], u16) = ([127, 0, 0, 1], 0);

#[derive(Default)]
struct Flow {
    bytes: usize,
    dropped: usize,
    overflow: usize,
}

struct Relay {
    socket: UdpSocket,
    client: Option<SocketAddr>,
    down: Flow,
    random: [u64; 2],
}

impl Relay {
    fn new(seed: u64) -> std::io::Result<Self> {
        let socket = UdpSocket::bind(SocketAddr::from(LOOPBACK))?;
        socket.set_nonblocking(true)?;
        Ok(Self {
            socket,
            client: None,
            down: Flow::default(),
            random: [seed * 2, seed * 2 + 1],
        })
    }
}

fn relay(
    mut links: Vec<Relay>,
    server: SocketAddr,
    kbps: u64,
    start: &OnceLock<Instant>,
    stop: &AtomicBool,
) -> std::io::Result<Vec<Flow>> {
    let mut queues: [VecDeque<_>; 2] = Default::default();
    let mut available = Instant::now();
    let mut first = 0;
    let mut data = [0u8; 65535];
    while !stop.load(Ordering::Relaxed) {
        for q in &mut queues {
            while q
                .front()
                .is_some_and(|(at, _, _, _): &(Instant, usize, SocketAddr, Vec<u8>)| {
                    *at <= Instant::now()
                })
            {
                if let Some((_, i, to, packet)) = q.pop_front() {
                    links[i].socket.send_to(&packet, to)?;
                }
            }
        }
        let n = links.len();
        for i in (first..n).chain(0..first) {
            let link = &mut links[i];
            let (size, from) = match link.socket.recv_from(&mut data) {
                Ok(v) => v,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                Err(e) => return Err(e),
            };
            let now = Instant::now();
            let down = from == server;
            let to = if down {
                link.client.ok_or(std::io::ErrorKind::NotConnected)?
            } else {
                if *link.client.get_or_insert(from) != from {
                    continue;
                }
                server
            };
            let mut at = now;
            if let Some(begin) = start.get() {
                let measured = begin.elapsed() < WINDOW;
                if down {
                    if available.saturating_duration_since(now) > Duration::from_millis(120) {
                        link.down.overflow += usize::from(measured);
                        continue;
                    }
                    // Admitted IP bytes consume capacity even if subsequently lost.
                    if measured {
                        link.down.bytes += size + 28;
                    }
                    available = available.max(now)
                        + Duration::from_nanos((size as u64 + 28) * 8_000_000 / kbps);
                    at = available;
                }
                let rng = &mut link.random[usize::from(down)];
                *rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                if *rng < u64::MAX / 100 {
                    link.down.dropped += usize::from(down && measured);
                    continue;
                }
                at += DELAY;
            }
            queues[usize::from(down)].push_back((at, i, to, data[..size].to_vec()));
        }
        first = (first + 1) % n;
        thread::sleep(Duration::from_micros(200));
    }
    Ok(links.into_iter().map(|link| link.down).collect())
}

struct Player {
    io: ClientIo,
    id: PlayerId,
    tick: u64,
    center: IVec2,
    chunks: HashSet<[i32; 2]>,
    lights: usize,
    first: f64,
    last: f64,
    gap: f64,
    snapshots: usize,
    rejected: usize,
    sent_at: Vec<Instant>,
    delays: Vec<f64>,
}

fn tick(i: usize) -> Duration {
    Duration::from_secs_f64(i as f64 / HZ)
}

impl Player {
    fn join(
        runtime: &mut Runtime,
        address: SocketAddr,
        name: String,
        token: String,
    ) -> Result<Self, String> {
        let mut io = ClientIo::connect(address)?;
        io.send(&ClientMessage::Hello {
            version: VERSION,
            capabilities: sc_world::extensions::capabilities(),
            name,
            token: Some(token),
            update_name: false,
            female: false,
            skin: String::new(),
            join_password: None,
        })?;
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            runtime.poll_io();
            for msg in io.receive()? {
                match msg {
                    ServerMessage::Welcome {
                        player, tick, you, ..
                    } => {
                        io.send(&ClientMessage::ViewRadius { chunks: 12 })?;
                        return Ok(Self {
                            io,
                            id: player,
                            tick,
                            center: sc_world::terrain::key(
                                Vec3::from_array(you.position).floor().as_ivec3(),
                            ),
                            chunks: HashSet::new(),
                            lights: 0,
                            first: 0.,
                            last: 0.,
                            gap: 0.,
                            snapshots: 0,
                            rejected: 0,
                            sent_at: Vec::new(),
                            delays: Vec::new(),
                        });
                    }
                    ServerMessage::Error(e) => return Err(e),
                    _ => {}
                }
            }
            thread::sleep(Duration::from_millis(1));
        }
        Err("No welcome".into())
    }

    fn send(&mut self, i: usize) -> Result<(), String> {
        let phase = i % 75;
        let yaw = if self.id % 2 == 1 {
            0.
        } else {
            std::f32::consts::PI
        };
        let input = Input {
            active: true,
            prediction_frame: i as u64 + 1,
            selected: (i / 75) as u8,
            axes: [(i as f32 * 0.18).sin() * 0.45, 0., 0.],
            yaw: yaw + 0.04,
            pitch: -0.08,
            aim_started: phase == 5,
            aim: (5..40).contains(&phase),
            ..Default::default()
        };
        self.sent_at.push(Instant::now());
        self.io.send(&ClientMessage::Command {
            sequence: i as u64 + 1,
            tick: self.tick,
            intent: Intent::Input(input),
        })
    }

    fn poll(&mut self, start: Instant) -> Result<(), String> {
        for msg in self.io.receive()? {
            let now = start.elapsed();
            match msg {
                ServerMessage::Snapshot {
                    tick: stamp,
                    you,
                    others,
                    ..
                } => {
                    assert_eq!(others.len(), 1);
                    self.tick = stamp;
                    self.snapshots += usize::from(now < WINDOW);
                    for i in self.delays.len()..you.acknowledged as usize {
                        self.delays
                            .push(self.sent_at[i].elapsed().as_secs_f64() * 1000.);
                    }
                }
                ServerMessage::Chunk(c) if now < WINDOW && self.chunks.insert(c.key) => {
                    let t = now.as_secs_f64();
                    if self.chunks.len() == 1 {
                        self.first = t;
                    }
                    self.gap = self.gap.max(t - self.last);
                    self.last = t;
                }
                ServerMessage::ChunkLight(_) if now < WINDOW => self.lights += 1,
                ServerMessage::Error(e) => return Err(e),
                ServerMessage::Result {
                    accepted: false, ..
                } => self.rejected += 1,
                _ => {}
            }
        }
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let kbps: u64 = args.next().ok_or("expected downlink kbit/s")?.parse()?;
    let n: usize = args.next().ok_or("expected even player count")?.parse()?;
    let seed: u64 = args.next().ok_or("expected seed")?.parse()?;
    assert!(n > 0 && n.is_multiple_of(2) && kbps > 0);
    let dir = tempfile::tempdir()?;
    let mut core = Core::open(
        Config {
            seed: 42,
            flat: false,
            survival: true,
            natural_spawning: false,
            save: dir.path().join("game.json"),
            source: None,
        },
        Catalog::load(Path::new("assets"))?,
    )?;
    core.ensure_identity()?;
    let mut rules = core.rules();
    rules.friendly_fire = true;
    core.simulation.set_world_rules(Some(rules))?;
    let mut accounts = Vec::new();
    for pair in 0..n / 2 {
        let x = pair as i32 * 1024;
        let terrain = core.simulation.terrain_mut();
        terrain.ensure(IVec2::new(x / 16, 0));
        let height = terrain.top_height(x + 8, 8) + 8;
        for dx in 1..16 {
            for z in 1..16 {
                core.edit(IVec3::new(x + dx, height, z), 3);
            }
        }
        for z in [13.5, 3.5] {
            let name = format!("Duel{}", accounts.len() + 1);
            let (id, token) = core.join(name.clone(), None)?;
            core.disconnect(id);
            core.configure_player(id, |a| {
                a.view.position = [x as f32 + 8.5, height as f32 + 1. + EYE, z];
                a.body = Some(Body::from_eye(Vec3::from_array(a.view.position)));
                a.view.inventory = Inventory::default();
                a.view.inventory.visible = 7;
                for slot in 0..6 {
                    assert!(a.view.inventory.add_slot(slot, 191 | (16 << 14), 1));
                }
            });
            accounts.push((name, token));
        }
    }
    accounts.rotate_left(seed as usize % n);
    let mut runtime = Runtime::new(core, Some(LOOPBACK.into()), Arc::default(), None)?;
    let server = runtime.address().ok_or("no server address")?;
    let links = (0..n)
        .map(|i| Relay::new(seed * 100 + i as u64))
        .collect::<Result<Vec<_>, _>>()?;
    let addresses = links
        .iter()
        .map(|l| l.socket.local_addr())
        .collect::<Result<Vec<_>, _>>()?;
    let begin = Arc::<OnceLock<Instant>>::default();
    let stop = Arc::<AtomicBool>::default();
    let (clock, done) = (begin.clone(), stop.clone());
    let bridge = thread::spawn(move || relay(links, server, kbps, &clock, &done));
    let mut players = Vec::new();
    for ((name, token), addr) in accounts.into_iter().zip(addresses) {
        players.push(Player::join(&mut runtime, addr, name, token)?);
    }
    let total = (WINDOW.as_secs_f64() * HZ) as usize;
    let mut max_slip = Duration::ZERO;
    let mut sent = 0;
    let start = *begin.get_or_init(Instant::now);
    let mut i = 0;
    while start.elapsed() < WINDOW + Duration::from_secs(2) {
        for p in &mut players {
            p.poll(start)?;
        }
        if start.elapsed() >= tick(i) {
            max_slip = max_slip.max(start.elapsed() - tick(i));
            if i < total {
                for p in &mut players {
                    p.send(i)?;
                }
                sent += 1;
            }
            runtime.cycle();
            if let Some(error) = &runtime.core.simulation_error {
                return Err(error.clone().into());
            }
            i += 1;
        } else {
            runtime.poll_transport();
            thread::sleep(Duration::from_millis(1));
        }
    }
    stop.store(true, Ordering::Relaxed);
    let flows = bridge.join().map_err(|_| "relay panicked")??;
    assert_eq!(sent, total);
    let mut rows = Vec::new();
    for (mut p, flow) in players.into_iter().zip(flows) {
        let a = runtime.core.player(p.id).ok_or("missing player")?;
        p.delays.sort_by(f64::total_cmp);
        let entry = p
            .chunks
            .iter()
            .filter(|&&key| (IVec2::from_array(key) - p.center).abs().max_element() <= 3)
            .count();
        rows.push(json!({"id":p.id,"center":p.center.to_array(),"chunks":p.chunks.len(),"entry":entry,
            "lights":p.lights,"first_s":(!p.chunks.is_empty()).then_some(p.first),
            "gap_s":p.gap.max(WINDOW.as_secs_f64()-p.last),"bytes":flow.bytes,"dropped":flow.dropped,
            "overflow":flow.overflow,"snapshots":p.snapshots,"rejected":p.rejected,"unacked":sent-p.delays.len(),
            "p95_ms":p.delays.get((total*95).div_ceil(100)-1),"attacks":a.ranged.as_ref().map_or(0,|r|r.attacks),
            "hits":a.ranged.as_ref().map_or(0,|r|r.hits),"health":a.view.health}));
    }
    println!(
        "{}",
        json!({"kbps":kbps,"configured_kib_s":std::env::var("SURVIVALCRAFT_EGRESS_KBPS").ok(),"seed":seed,"seconds":WINDOW.as_secs(),"sent":sent,"slip_ms":max_slip.as_millis(),"players":Value::Array(rows)})
    );
    Ok(())
}

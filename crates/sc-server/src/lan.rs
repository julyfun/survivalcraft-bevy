//! Lightweight UDP LAN discovery for client-hosted worlds.
use sc_sim::authority::Core;
use sc_world::{
    protocol::VERSION,
    server_management::{JoinAccess, SaveSummary},
    world_rules::Mode,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket},
    time::{Duration, Instant},
};

pub const DISCOVERY_PORT: u16 = 40099;
const BEACON_INTERVAL: Duration = Duration::from_millis(1500);
const BEACON_TTL: Duration = Duration::from_secs(5);
const MAX_BEACON_BYTES: usize = 512;
const MAX_SCANNER_ENTRIES: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Beacon {
    pub version: u32,
    pub world_id: [u8; 16],
    pub game_port: u16,
    pub name: String,
    pub mode: Mode,
    pub players: usize,
    #[serde(default = "sc_world::server_management::default_max_players")]
    pub max_players: u16,
    pub join_access: JoinAccess,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save: Option<SaveSummary>,
}

pub struct Advertiser {
    socket: UdpSocket,
    game_port: u16,
    last_sent: Option<Instant>,
}

impl Advertiser {
    pub fn open(game_port: u16) -> Option<Self> {
        if game_port == 0 {
            return None;
        }
        let socket = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)).ok()?;
        let _ = socket.set_broadcast(true);
        let _ = socket.set_nonblocking(true);
        Some(Self {
            socket,
            game_port,
            last_sent: None,
        })
    }

    pub fn tick(&mut self, core: &Core) {
        if self
            .last_sent
            .is_some_and(|sent| sent.elapsed() < BEACON_INTERVAL)
        {
            return;
        }
        let Some(world) = &core.online else {
            return;
        };
        let access = world.join_policy.access();
        if access == JoinAccess::NotAllowed {
            return;
        }
        let rules = core.rules();
        let beacon = Beacon {
            version: VERSION,
            world_id: world.id,
            game_port: self.game_port,
            name: rules.name,
            mode: rules.mode,
            players: core.simulation.connected().len(),
            max_players: rules.max_players,
            join_access: access,
            save: core.save_summary(),
        };
        let Ok(bytes) = serde_json::to_vec(&beacon) else {
            return;
        };
        if bytes.len() <= MAX_BEACON_BYTES {
            let _ = self
                .socket
                .send_to(&bytes, SocketAddrV4::new(Ipv4Addr::BROADCAST, DISCOVERY_PORT));
            let _ = self
                .socket
                .send_to(&bytes, SocketAddrV4::new(Ipv4Addr::LOCALHOST, DISCOVERY_PORT));
        }
        self.last_sent = Some(Instant::now());
    }
}

pub struct Scanner {
    socket: UdpSocket,
    entries: BTreeMap<[u8; 16], (SocketAddr, Beacon, Instant)>,
}

impl Scanner {
    pub fn open() -> Option<Self> {
        Self::open_port(DISCOVERY_PORT)
    }

    pub fn open_port(port: u16) -> Option<Self> {
        let socket = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port)).ok()?;
        socket.set_nonblocking(true).ok()?;
        Some(Self {
            socket,
            entries: BTreeMap::new(),
        })
    }

    pub fn local_port(&self) -> Option<u16> {
        self.socket.local_addr().ok().map(|addr| addr.port())
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        // A truncated datagram can still have a valid JSON prefix.
        let mut buf = [0u8; MAX_BEACON_BYTES + 1];
        for _ in 0..32 {
            match self.socket.recv_from(&mut buf) {
                Ok((len, _)) if len > MAX_BEACON_BYTES => continue,
                Ok((len, sender)) => {
                    let Ok(beacon) = serde_json::from_slice::<Beacon>(&buf[..len]) else {
                        continue;
                    };
                    if beacon.game_port == 0
                        || beacon.world_id == [0; 16]
                        || !sc_world::server_management::valid_max_players(beacon.max_players)
                    {
                        continue;
                    }
                    let address = SocketAddr::new(sender.ip(), beacon.game_port);
                    changed |= match self.entries.get(&beacon.world_id) {
                        Some((prev_addr, prev_beacon, _)) => {
                            let keep_prev =
                                !prev_addr.ip().is_loopback() && address.ip().is_loopback();
                            let next_addr = if keep_prev { *prev_addr } else { address };
                            let diff = next_addr != *prev_addr || *prev_beacon != beacon;
                            self.entries
                                .insert(beacon.world_id, (next_addr, beacon, Instant::now()));
                            diff
                        }
                        None if self.entries.len() < MAX_SCANNER_ENTRIES => {
                            self.entries
                                .insert(beacon.world_id, (address, beacon, Instant::now()));
                            true
                        }
                        None => false,
                    };
                }
                Err(_) => break,
            }
        }
        let before = self.entries.len();
        self.entries
            .retain(|_, (_, _, seen)| seen.elapsed() < BEACON_TTL);
        changed || self.entries.len() != before
    }

    pub fn entries(&self) -> impl Iterator<Item = (SocketAddr, &Beacon)> {
        self.entries
            .values()
            .map(|(address, beacon, _)| (*address, beacon))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scanner_receives_and_filters_beacons() {
        let mut scanner = Scanner::open_port(0).unwrap();
        let port = scanner.local_port().unwrap();
        let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
        let beacon = Beacon {
            version: VERSION,
            world_id: [u8::MAX; 16],
            game_port: 41234,
            name: "🌍".repeat(sc_world::world_rules::MAX_WORLD_TEXT_LEN),
            mode: Mode::Challenging,
            players: usize::from(sc_world::server_management::MAX_ONLINE_PLAYERS_LIMIT),
            max_players: sc_world::server_management::MAX_ONLINE_PLAYERS_LIMIT,
            join_access: JoinAccess::PasswordRequired,
            save: Some(SaveSummary {
                bytes: u64::MAX,
                saved_unix_seconds: i64::MIN,
            }),
        };
        let bytes = serde_json::to_vec(&beacon).unwrap();
        assert!(bytes.len() <= MAX_BEACON_BYTES);
        let mut oversized = bytes.clone();
        oversized.resize(MAX_BEACON_BYTES + 1, b' ');
        sender.send_to(&oversized, ("127.0.0.1", port)).unwrap();
        assert!(!scanner.poll());

        sender.send_to(&bytes, ("127.0.0.1", port)).unwrap();
        assert!(scanner.poll());
        let found: Vec<_> = scanner.entries().collect();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, "127.0.0.1:41234".parse::<SocketAddr>().unwrap());
        assert_eq!(found[0].1, &beacon);

        let incompatible = Beacon {
            version: VERSION.wrapping_sub(1),
            world_id: [8; 16],
            game_port: 41235,
            save: None,
            ..beacon
        };
        sender
            .send_to(&serde_json::to_vec(&incompatible).unwrap(), ("127.0.0.1", port))
            .unwrap();
        assert!(scanner.poll());
        let found: Vec<_> = scanner.entries().collect();
        assert_eq!(found.len(), 2);
        assert!(found.iter().any(|(_, b)| *b == &incompatible));
    }
}

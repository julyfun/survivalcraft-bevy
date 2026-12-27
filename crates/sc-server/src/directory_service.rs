//! Lightweight directory service that discovers active local game ports on demand.
use sc_transport::server_connection::{
    DirectoryRequest, DirectoryResponse, inspect_with_timeout, remaining_until, wire_receive_one,
    wire_send_and_flush,
};
use sc_transport::wire::Wire;
use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Condvar, Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const CACHE_TTL: Duration = Duration::from_secs(2);
const PROBE_TIMEOUT: Duration = Duration::from_millis(200);
const SCAN_BUDGET: Duration = Duration::from_secs(2);
const CLIENT_TIMEOUT: Duration = Duration::from_secs(2);
const PROBE_WORKERS: usize = 16;
const MAX_CLIENTS: usize = 32;
const MAX_PORT_SPAN: usize = 256;

pub fn parse_ports(value: &str) -> Result<[u16; 2], String> {
    let (start, end) = value
        .trim()
        .split_once('-')
        .ok_or_else(|| format!("Invalid port range '{value}' (expected START-END)"))?;
    let start: u16 = start
        .trim()
        .parse()
        .map_err(|_| format!("Invalid start port in '{value}'"))?;
    let end: u16 = end
        .trim()
        .parse()
        .map_err(|_| format!("Invalid end port in '{value}'"))?;
    if start == 0 || start > end {
        return Err(format!(
            "Invalid port range '{value}' (expected 1..=65535 and START <= END)"
        ));
    }
    let span = usize::from(end - start) + 1;
    if span > MAX_PORT_SPAN {
        return Err(format!(
            "Port range '{value}' exceeds maximum span of {MAX_PORT_SPAN} ports"
        ));
    }
    Ok([start, end])
}

fn probe_ip_for(bind: SocketAddr) -> IpAddr {
    match bind.ip() {
        ip if !ip.is_unspecified() => ip,
        IpAddr::V4(_) => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(_) => IpAddr::V6(Ipv6Addr::LOCALHOST),
    }
}

struct CacheState {
    updated: Option<Instant>,
    ports: Vec<u16>,
    refreshing: bool,
}

struct Cache {
    probe_ip: IpAddr,
    ports: [u16; 2],
    ttl: Duration,
    state: Mutex<CacheState>,
    ready: Condvar,
}

struct RefreshGuard<'a>(&'a Cache);

impl Drop for RefreshGuard<'_> {
    fn drop(&mut self) {
        let mut state = self.0.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.refreshing = false;
        self.0.ready.notify_all();
    }
}

impl Cache {
    fn new(probe_ip: IpAddr, ports: [u16; 2], ttl: Duration) -> Self {
        Self {
            probe_ip,
            ports,
            ttl,
            state: Mutex::new(CacheState {
                updated: None,
                ports: Vec::new(),
                refreshing: false,
            }),
            ready: Condvar::new(),
        }
    }

    fn active_ports(&self, deadline: Instant) -> Result<Vec<u16>, String> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if state
                .updated
                .is_some_and(|updated| updated.elapsed() < self.ttl)
            {
                return Ok(state.ports.clone());
            }
            if !state.refreshing {
                state.refreshing = true;
                break;
            }
            let wait = remaining_until(deadline)?;
            let (next, _) = self
                .ready
                .wait_timeout(state, wait)
                .unwrap_or_else(PoisonError::into_inner);
            state = next;
        }
        drop(state);

        let _guard = RefreshGuard(self);
        let scan_deadline = Instant::now() + SCAN_BUDGET;
        let ports = probe_range(self.probe_ip, self.ports, scan_deadline);

        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.ports = ports.clone();
        state.updated = Some(Instant::now());
        drop(state);
        Ok(ports)
    }
}

fn probe_range(ip: IpAddr, [start, end]: [u16; 2], deadline: Instant) -> Vec<u16> {
    let start_idx = usize::from(start);
    let end_idx = usize::from(end);
    let workers = PROBE_WORKERS.min(end_idx - start_idx + 1);
    let next = AtomicUsize::new(start_idx);
    let found = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                let mut local = Vec::new();
                while let Ok(left) = remaining_until(deadline) {
                    let idx = next.fetch_add(1, Ordering::Relaxed);
                    if idx > end_idx {
                        break;
                    }
                    let port = idx as u16;
                    let address = SocketAddr::new(ip, port);
                    if inspect_with_timeout(address, left.min(PROBE_TIMEOUT)).is_ok() {
                        local.push(port);
                    }
                }
                if !local.is_empty() {
                    found
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .extend(local);
                }
            });
        }
    });
    let mut ports = found.into_inner().unwrap_or_else(PoisonError::into_inner);
    ports.sort_unstable();
    ports
}

struct ClientSlot(Arc<AtomicUsize>);

impl Drop for ClientSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

fn acquire_slot(active: &Arc<AtomicUsize>) -> Option<ClientSlot> {
    active
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
            (current < MAX_CLIENTS).then_some(current + 1)
        })
        .ok()
        .map(|_| ClientSlot(Arc::clone(active)))
}

fn handle_client(stream: TcpStream, cache: &Cache) {
    let deadline = Instant::now() + CLIENT_TIMEOUT;
    let Ok(mut wire) = Wire::new(stream) else {
        return;
    };
    let Ok(request) = wire_receive_one::<DirectoryRequest>(&mut wire, deadline) else {
        return;
    };
    if !request.list {
        return;
    }
    let Ok(ports) = cache.active_ports(deadline) else {
        return;
    };
    let _ = wire_send_and_flush(&mut wire, &DirectoryResponse { ports }, deadline);
}

pub fn run(bind: SocketAddr, ports: [u16; 2]) -> Result<(), String> {
    let listener = TcpListener::bind(bind).map_err(|error| error.to_string())?;
    let local = listener.local_addr().map_err(|error| error.to_string())?;
    eprintln!(
        "Directory server endpoint: {local} (ports {}-{})",
        ports[0], ports[1]
    );
    serve(listener, ports, probe_ip_for(local), CACHE_TTL, || false)
}

fn serve(
    listener: TcpListener,
    ports: [u16; 2],
    probe_ip: IpAddr,
    ttl: Duration,
    should_stop: impl Fn() -> bool,
) -> Result<(), String> {
    let cache = Arc::new(Cache::new(probe_ip, ports, ttl));
    let active = Arc::new(AtomicUsize::new(0));
    loop {
        if should_stop() {
            return Ok(());
        }
        match listener.accept() {
            Ok((stream, _)) => {
                let Some(slot) = acquire_slot(&active) else {
                    continue;
                };
                let cache = Arc::clone(&cache);
                let _ = thread::Builder::new()
                    .name("Directory client".into())
                    .spawn(move || {
                        let _slot = slot;
                        handle_client(stream, &cache);
                    });
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(10));
            }
            Err(error) => return Err(error.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_transport::server_connection::list_servers;
    use sc_world::{
        protocol::{ClientMessage, ServerMessage, VERSION},
        server_management::Status,
    };
    use std::{sync::atomic::AtomicBool, thread::JoinHandle};

    fn start_for_test(
        ports: [u16; 2],
        ttl: Duration,
        stop: Arc<AtomicBool>,
    ) -> (SocketAddr, JoinHandle<Result<(), String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let local = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            serve(
                listener,
                ports,
                IpAddr::V4(Ipv4Addr::LOCALHOST),
                ttl,
                move || stop.load(Ordering::Relaxed),
            )
        });
        (local, handle)
    }

    fn spawn_mock_game_server(
        stop: Arc<AtomicBool>,
        inspect_count: Arc<AtomicUsize>,
    ) -> (u16, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let deadline = Instant::now() + Duration::from_secs(1);
                        let Ok(mut wire) = Wire::new(stream) else {
                            continue;
                        };
                        if let Ok(ClientMessage::InspectServer { version, .. }) =
                            wire_receive_one::<ClientMessage>(&mut wire, deadline)
                            && version == VERSION
                        {
                            inspect_count.fetch_add(1, Ordering::Relaxed);
                            let status = Status {
                                capabilities: Default::default(),
                                version: VERSION,
                                challenge: None,
                                world: None,
                            };
                            let _ = wire_send_and_flush(
                                &mut wire,
                                &ServerMessage::ServerInfo(status),
                                deadline,
                            );
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (port, handle)
    }

    fn spawn_non_game_listener(stop: Arc<AtomicBool>) -> (u16, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => drop(stream),
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        (port, handle)
    }

    #[test]
    fn parse_ports_validates_bounds_and_span() {
        assert_eq!(parse_ports("40101-40199").unwrap(), [40101, 40199]);
        assert_eq!(parse_ports(" 40101 - 40101 ").unwrap(), [40101, 40101]);
        assert!(parse_ports("0-10").is_err());
        assert!(parse_ports("40199-40101").is_err());
        assert!(parse_ports("40101").is_err());
        assert!(parse_ports("1-65535").is_err());
    }

    #[test]
    fn directory_discovers_game_server_ignores_noise_and_caches_singleflight() {
        let stop = Arc::new(AtomicBool::new(false));
        let inspects = Arc::new(AtomicUsize::new(0));
        let (game_port, game_handle) =
            spawn_mock_game_server(Arc::clone(&stop), Arc::clone(&inspects));
        let (noise_port, noise_handle) = spawn_non_game_listener(Arc::clone(&stop));

        // Probe exact single-port ranges to avoid touching unrelated local OS ports.
        let (dir_addr, dir_handle) =
            start_for_test([game_port, game_port], Duration::from_secs(5), Arc::clone(&stop));
        let (noise_dir_addr, noise_dir_handle) = start_for_test(
            [noise_port, noise_port],
            Duration::from_secs(5),
            Arc::clone(&stop),
        );

        let results = thread::scope(|scope| {
            let jobs: [_; 4] = std::array::from_fn(|_| {
                scope.spawn(|| list_servers(dir_addr, [game_port, game_port]).unwrap())
            });
            jobs.map(|job| job.join().unwrap())
        });

        let expected = vec![SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), game_port)];
        for found in results {
            assert_eq!(found, expected);
        }
        assert_eq!(inspects.load(Ordering::Relaxed), 1);

        // Non-Survivalcraft listener is ignored.
        assert!(list_servers(noise_dir_addr, [noise_port, noise_port])
            .unwrap()
            .is_empty());

        // Client-side whitelist unconditionally rejects out-of-range ports.
        let excluded = if game_port > 1 {
            [1, game_port - 1]
        } else {
            [2, 2]
        };
        assert!(list_servers(dir_addr, excluded).unwrap().is_empty());

        stop.store(true, Ordering::Relaxed);
        dir_handle.join().unwrap().unwrap();
        noise_dir_handle.join().unwrap().unwrap();
        game_handle.join().unwrap();
        noise_handle.join().unwrap();
    }
}

//! Client-side connection settings, shared by CLI and desktop presentation.
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
};

/// Bounded presentation bridge. Only settings proposals cross into the worker;
/// no UI object, filesystem path, Core or player state is transported.
pub type SetupUpdate = (sc_world::protocol::SetupState, String, sc_world::extensions::Capabilities);

pub struct SetupChannel {
    pub status: std::sync::mpsc::SyncSender<SetupUpdate>,
    pub requests: std::sync::mpsc::Receiver<(sc_world::world_browser::Settings, String, Option<String>)>,
}

pub fn address(value: &str) -> Result<SocketAddr, &'static str> {
    value
        .trim()
        .parse::<SocketAddr>()
        .ok()
        .filter(|a| a.port() != 0 && !a.ip().is_unspecified())
        .ok_or("ui-server-invalid-address")
}
pub use sc_world::server_management::valid_name;
pub fn credentials(root: &Path, address: SocketAddr, name: &str) -> PathBuf {
    // Preserve the established CLI identity so joining from the UI resumes it.
    let identity = format!("{address}-{name}")
        .bytes()
        .fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    root.join(format!("client-{identity:08x}.json"))
}

pub fn server_credentials(root: &Path, address: SocketAddr) -> PathBuf {
    let key = address.ip().to_string().replace(':', "_");
    root.join(format!("server-{key}-{}.json", address.port()))
}

pub fn world_credentials(root: &Path, world_id: [u8; 16]) -> PathBuf {
    let mut hex = String::with_capacity(32);
    for byte in world_id {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    root.join(format!("world-{hex}.json"))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn read_join_password(path: &Path) -> Option<String> {
    std::fs::read_to_string(path.with_extension("join-password"))
        .ok()
        .filter(|password| !password.is_empty())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn write_join_password(path: &Path, password: &str) -> Result<(), String> {
    sc_core::save::write_bytes_atomic(&path.with_extension("join-password"), password.as_bytes())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn clear_join_password(path: &Path) {
    let _ = std::fs::remove_file(path.with_extension("join-password"));
}

#[cfg(not(target_arch = "wasm32"))]
pub fn trust_key(path: &Path, key: [u8; 32]) -> Result<(), String> {
    use std::fs;
    let path = path.with_extension("public-key");
    match fs::read(&path) {
        Ok(prior) if prior == key => Ok(()),
        Ok(_) => Err("ui-server-key-changed".into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let parent = path.parent().ok_or("Credentials directory missing")?;
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            use std::io::Write;
            let mut file =
                tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
            file.write_all(&key).map_err(|error| error.to_string())?;
            match file.persist_noclobber(&path) {
                Ok(_) => Ok(()),
                Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
                    if fs::read(&path).is_ok_and(|prior| prior == key) {
                        Ok(())
                    } else {
                        Err("ui-server-key-changed".into())
                    }
                }
                Err(error) => Err(error.to_string()),
            }
        }
        Err(error) => Err(error.to_string()),
    }
}

pub fn read_token(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|error| error.to_string()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DirectoryRequest {
    pub list: bool,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DirectoryResponse {
    pub ports: Vec<u16>,
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn remaining_until(deadline: std::time::Instant) -> Result<std::time::Duration, String> {
    deadline
        .checked_duration_since(std::time::Instant::now())
        .filter(|duration| !duration.is_zero())
        .ok_or_else(|| "Server handshake timed out".into())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn wire_send_and_flush<T: serde::Serialize>(
    wire: &mut crate::wire::Wire,
    value: &T,
    deadline: std::time::Instant,
) -> Result<(), String> {
    remaining_until(deadline)?;
    wire.send(value).map_err(|error| error.to_string())?;
    while wire.backlogged() {
        let left = remaining_until(deadline)?;
        std::thread::sleep(left.min(std::time::Duration::from_millis(5)));
        remaining_until(deadline)?;
        wire.flush().map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn wire_receive_one<T: serde::de::DeserializeOwned>(
    wire: &mut crate::wire::Wire,
    deadline: std::time::Instant,
) -> Result<T, String> {
    loop {
        remaining_until(deadline)?;
        let messages = wire.receive::<T>().map_err(|error| error.to_string())?;
        if let Some(first) = messages.into_iter().next() {
            return Ok(first);
        }
        let left = remaining_until(deadline)?;
        std::thread::sleep(left.min(std::time::Duration::from_millis(5)));
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn list_servers(directory: SocketAddr, ports: [u16; 2]) -> Result<Vec<SocketAddr>, String> {
    list_servers_with_timeout(directory, ports, std::time::Duration::from_secs(2))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn list_servers_with_timeout(
    directory: SocketAddr,
    ports: [u16; 2],
    timeout: std::time::Duration,
) -> Result<Vec<SocketAddr>, String> {
    let deadline = std::time::Instant::now() + timeout;
    let socket = std::net::TcpStream::connect_timeout(&directory, remaining_until(deadline)?)
        .map_err(|error| error.to_string())?;
    let mut wire = crate::wire::Wire::new(socket).map_err(|error| error.to_string())?;
    wire_send_and_flush(&mut wire, &DirectoryRequest { list: true }, deadline)?;
    let reply: DirectoryResponse = wire_receive_one(&mut wire, deadline)?;
    let mut active: Vec<u16> = reply
        .ports
        .into_iter()
        .filter(|&port| port >= ports[0] && port <= ports[1])
        .collect();
    active.sort_unstable();
    active.dedup();
    Ok(active
        .into_iter()
        .map(|port| SocketAddr::new(directory.ip(), port))
        .collect())
}

/// Result of inspecting a server's protocol compatibility and status.
#[derive(Clone, Debug)]
pub enum Inspection {
    Compatible(Box<crate::server_management::Status>),
    Incompatible(u32),
    LegacyIncompatible,
}

impl Inspection {
    pub fn from_status(status: crate::server_management::Status) -> Self {
        if status.version == sc_world::protocol::VERSION {
            Self::Compatible(Box::new(status))
        } else {
            Self::Incompatible(status.version)
        }
    }

    pub fn compatible(&self) -> Option<&crate::server_management::Status> {
        match self {
            Self::Compatible(status) => Some(status),
            Self::Incompatible(_) | Self::LegacyIncompatible => None,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn inspect(address: SocketAddr, token: Option<String>) -> Result<Inspection, String> {
    inspect_with_timeout(address, token, std::time::Duration::from_secs(5))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn inspect_with_timeout(
    address: SocketAddr,
    token: Option<String>,
    timeout: std::time::Duration,
) -> Result<Inspection, String> {
    use sc_world::protocol::{ClientMessage, ServerMessage, VERSION};
    let deadline = std::time::Instant::now() + timeout;
    let mut io = crate::server::ClientIo::connect_with_timeout(address, remaining_until(deadline)?)?;
    io.send(&ClientMessage::InspectServer {
        version: VERSION,
        token,
    })?;
    match exchange_until(&mut io, deadline, |message| match message {
        ServerMessage::ServerInfo(status) => Some(Inspection::from_status(status)),
        _ => None,
    }) {
        Ok(inspection) => Ok(inspection),
        Err(error) if error == "Protocol version mismatch" => Ok(Inspection::LegacyIncompatible),
        Err(error) => Err(error),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn manage(
    address: SocketAddr,
    credentials: &Path,
    action: crate::server_management::Action,
) -> Result<(), String> {
    use sc_world::protocol::{ClientMessage, ServerMessage, VERSION};
    let mut io = crate::server::ClientIo::connect(address)?;
    io.send(&ClientMessage::InspectServer {
        version: VERSION,
        token: None,
    })?;
    let timeout = if matches!(action, crate::server_management::Action::Create { .. }) {
        std::time::Duration::from_secs(30)
    } else {
        std::time::Duration::from_secs(10)
    };
    let challenge = exchange_until(
        &mut io,
        std::time::Instant::now() + std::time::Duration::from_secs(5),
        |message| match message {
            ServerMessage::ServerInfo(status) if status.version != VERSION => {
                Some(Err("Protocol version mismatch"))
            }
            ServerMessage::ServerInfo(status) => {
                Some(status.challenge.ok_or("ui-server-management-unavailable"))
            }
            _ => None,
        },
    )??;
    trust_key(credentials, challenge.key)?;
    io.send(&ClientMessage::ManageServer {
        ciphertext: crate::server_management::seal(challenge, action)?,
    })?;
    let error = exchange_until(
        &mut io,
        std::time::Instant::now() + timeout,
        |message| match message {
            ServerMessage::ManagementResult { error } => Some(error),
            _ => None,
        },
    )?;
    if error.is_empty() { Ok(()) } else { Err(error) }
}

#[cfg(not(target_arch = "wasm32"))]
fn exchange_until<T>(
    io: &mut crate::server::ClientIo,
    deadline: std::time::Instant,
    mut select: impl FnMut(sc_world::protocol::ServerMessage) -> Option<T>,
) -> Result<T, String> {
    loop {
        remaining_until(deadline)?;
        for message in io.receive()? {
            if let sc_world::protocol::ServerMessage::Error(error) = message {
                return Err(error);
            }
            if let Some(reply) = select(message) {
                return Ok(reply);
            }
        }
        let left = remaining_until(deadline)?;
        std::thread::sleep(left.min(std::time::Duration::from_millis(10)));
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use sc_world::protocol::{ClientMessage, ServerMessage, VERSION};
    use std::{net::TcpListener, thread, time::Duration};

    #[allow(clippy::expect_used)]
    fn serve_once(reply: ServerMessage) -> (SocketAddr, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind test server");
        let addr = listener.local_addr().expect("local addr");
        let handle = thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept client");
            let mut wire = crate::wire::Wire::new(stream).expect("wire");
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            let _: ClientMessage = wire_receive_one(&mut wire, deadline).expect("receive inspect");
            let _ = wire_send_and_flush(&mut wire, &reply, deadline);
        });
        (addr, handle)
    }

    #[test]
    fn inspect_classifies_incompatible_and_legacy_servers_and_manage_rejects_mismatch() {
        let other = VERSION.wrapping_sub(1);
        let status = crate::server_management::Status {
            capabilities: Default::default(),
            version: other,
            world: None,
            challenge: None,
        };
        let (addr, h) = serve_once(ServerMessage::ServerInfo(status.clone()));
        assert!(matches!(
            inspect_with_timeout(addr, None, Duration::from_secs(2)).expect("inspect incompatible"),
            Inspection::Incompatible(v) if v == other
        ));
        h.join().expect("join incompatible server");

        let (addr, h) = serve_once(ServerMessage::Error("Protocol version mismatch".into()));
        assert!(matches!(
            inspect_with_timeout(addr, None, Duration::from_secs(2)).expect("inspect legacy"),
            Inspection::LegacyIncompatible
        ));
        h.join().expect("join legacy server");

        let dir = tempfile::tempdir().expect("tempdir");
        let (addr, h) = serve_once(ServerMessage::ServerInfo(status));
        let err = manage(
            addr,
            &dir.path().join("creds.json"),
            crate::server_management::Action::DeleteWorld {
                world: [0; 16],
                password: "password".into(),
            },
        )
        .expect_err("manage mismatch must fail");
        assert_eq!(err, "Protocol version mismatch");
        h.join().expect("join manage server");
    }
}

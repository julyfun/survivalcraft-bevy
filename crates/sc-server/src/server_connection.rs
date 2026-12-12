//! Client-side connection settings, shared by CLI and desktop presentation.
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
};

/// Bounded presentation bridge. Only settings proposals cross into the worker;
/// no UI object, filesystem path, Core or player state is transported.
pub struct SetupChannel {
    pub status: std::sync::mpsc::SyncSender<(sc_world::protocol::SetupState, String)>,
    pub requests: std::sync::mpsc::Receiver<(sc_world::world_browser::Settings, String)>,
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
pub fn inspect(
    address: SocketAddr,
    token: Option<String>,
) -> Result<crate::server_management::Status, String> {
    use sc_world::protocol::{ClientMessage, ServerMessage, VERSION};
    let mut io = crate::server::ClientIo::connect(address)?;
    io.send(&ClientMessage::InspectServer {
        version: VERSION,
        token,
    })?;
    exchange(&mut io, std::time::Duration::from_secs(5), |message| match message {
        ServerMessage::ServerInfo(status) if status.version == VERSION => Some(status),
        _ => None,
    })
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
    let challenge = exchange(&mut io, std::time::Duration::from_secs(5), |message| match message {
        ServerMessage::ServerInfo(status) => status.challenge,
        _ => None,
    })?;
    trust_key(credentials, challenge.key)?;
    io.send(&ClientMessage::ManageServer {
        ciphertext: crate::server_management::seal(challenge, action)?,
    })?;
    let error = exchange(&mut io, timeout, |message| match message {
        ServerMessage::ManagementResult { error } => Some(error),
        _ => None,
    })?;
    if error.is_empty() { Ok(()) } else { Err(error) }
}

#[cfg(not(target_arch = "wasm32"))]
fn exchange<T>(
    io: &mut crate::server::ClientIo,
    timeout: std::time::Duration,
    mut select: impl FnMut(sc_world::protocol::ServerMessage) -> Option<T>,
) -> Result<T, String> {
    let started = std::time::Instant::now();
    while started.elapsed() < timeout {
        for message in io.receive()? {
            if let sc_world::protocol::ServerMessage::Error(error) = message {
                return Err(error);
            }
            if let Some(reply) = select(message) {
                return Ok(reply);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    Err("Server handshake timed out".into())
}

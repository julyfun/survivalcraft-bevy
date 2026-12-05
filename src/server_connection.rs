//! Client-side connection settings, shared by CLI and desktop presentation.
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
};

/// Bounded presentation bridge. Only settings proposals cross into the worker;
/// no UI object, filesystem path, Core or player state is transported.
pub struct SetupChannel {
    pub status: std::sync::mpsc::SyncSender<(crate::protocol::SetupState, String)>,
    pub requests: std::sync::mpsc::Receiver<crate::world_browser::Settings>,
}

pub fn address(value: &str) -> Result<SocketAddr, &'static str> {
    value
        .trim()
        .parse::<SocketAddr>()
        .ok()
        .filter(|a| a.port() != 0 && !a.ip().is_unspecified())
        .ok_or("ui-server-invalid-address")
}
pub fn valid_name(value: &str) -> bool {
    let name = value.trim();
    !name.is_empty() && name.chars().count() <= 32 && !name.chars().any(char::is_control)
}
pub fn credentials(root: &Path, address: SocketAddr, name: &str) -> PathBuf {
    // Preserve the established CLI identity so joining from the UI resumes it.
    let identity = format!("{address}-{name}")
        .bytes()
        .fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    root.join(format!("client-{identity:08x}.json"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "client")]
    use crate::{
        authority::{Config, Core},
        catalog::Catalog,
        client::Client,
        server::Runtime,
    };
    #[cfg(feature = "client")]
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::{Duration, Instant},
    };

    #[cfg(feature = "client")]
    struct Host {
        stop: Arc<AtomicBool>,
        thread: Option<std::thread::JoinHandle<Result<(), String>>>,
    }
    #[cfg(feature = "client")]
    impl Drop for Host {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            if let Some(thread) = self.thread.take() {
                thread.join().unwrap().unwrap();
            }
        }
    }
    #[test]
    fn connection_form_validates_ipv4_ipv6_names_and_preserves_cli_credentials() {
        assert_eq!(address(" 100.76.4.5:40100 ").unwrap().port(), 40100);
        assert_eq!(address("[::1]:40100").unwrap().port(), 40100);
        for invalid in [
            "",
            "localhost",
            "127.0.0.1",
            "0.0.0.0:40100",
            "[::]:40100",
            "127.0.0.1:0",
            "../Worlds",
        ] {
            assert!(address(invalid).is_err());
        }
        assert!(valid_name(" 玩家 "));
        assert!(valid_name(&"界".repeat(32)));
        for invalid in ["".into(), " \t".into(), "x\ny".into(), "界".repeat(33)] {
            assert!(!valid_name(&invalid));
        }
        let address = address("127.0.0.1:40100").unwrap();
        let old = format!("{address}-WinPlayer")
            .bytes()
            .fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
        assert_eq!(
            credentials(Path::new("local"), address, "WinPlayer"),
            Path::new("local").join(format!("client-{old:08x}.json"))
        );
        assert_ne!(
            credentials(Path::new("local"), address, "WinPlayer"),
            credentials(Path::new("local"), address, "MacPlayer")
        );
    }
    #[cfg(feature = "client")]
    #[test]
    fn ordinary_tcp_join_resumes_the_same_server_world_and_keeps_client_library_empty() {
        let server = tempfile::tempdir().unwrap();
        let local = tempfile::tempdir().unwrap();
        let save = server.path().join("shared.server.json");
        let mut core = Core::open(
            Config {
                natural_spawning: false,
                seed: 42,
                flat: true,
                survival: true,
                save: save.clone(),
                source: None,
            },
            Catalog::load(Path::new("assets")).unwrap(),
        )
        .unwrap();
        core.apply_initial_rules(crate::world_rules::Rules {
            name: "Shared World".into(),
            ..Default::default()
        })
        .unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let runtime = Runtime::new(
            core,
            Some("127.0.0.1:0".parse().unwrap()),
            stop.clone(),
            None,
        )
        .unwrap();
        let address = runtime.address().unwrap();
        let _host = Host {
            stop,
            thread: Some(std::thread::spawn(move || {
                crate::server::run(runtime, false)
            })),
        };
        let key = credentials(local.path(), address, "UI Player");
        let (mut first, welcome) = Client::remote(address, "UI Player".into(), &key).unwrap();
        assert_eq!(welcome.rules.name, "Shared World");
        assert_eq!(welcome.seed, 42);
        let id = first.id;
        let token = std::fs::read(&key).unwrap();
        assert!(
            crate::world_library::Library {
                root: local.path().into()
            }
            .list()
            .unwrap()
            .is_empty()
        );
        first.shutdown().unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        let (mut second, welcome) = loop {
            match Client::remote(address, "UI Player".into(), &key) {
                Ok(c) => break c,
                Err(e) if e == "Player is already connected" && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(5))
                }
                Err(e) => panic!("{e}"),
            }
        };
        assert_eq!(second.id, id);
        assert_eq!(welcome.rules.name, "Shared World");
        assert_eq!(std::fs::read(&key).unwrap(), token);
        second.shutdown().unwrap();
        let stored: serde_json::Value =
            serde_json::from_slice(&std::fs::read(save).unwrap()).unwrap();
        assert_eq!(stored["players"].as_object().unwrap().len(), 1);
        assert!(
            crate::world_library::Library {
                root: local.path().into()
            }
            .list()
            .unwrap()
            .is_empty()
        );
    }
    #[cfg(feature = "client")]
    #[test]
    fn canceled_handshake_does_not_write_a_resume_credential() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let credential = dir.path().join("not-created.json");
        let canceled = AtomicBool::new(true);
        let start = Instant::now();
        assert!(
            Client::remote_cancellable(
                listener.local_addr().unwrap(),
                "Canceled".into(),
                &credential,
                Some(&canceled)
            )
            .is_err()
        );
        assert!(start.elapsed() < Duration::from_secs(1));
        assert!(!credential.exists());
        // Cancellation before Hello must not ask the server to create a player.
        use std::io::Read;
        let (mut socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        assert_eq!(socket.read(&mut [0u8; 4]).unwrap(), 0);
    }
}

use super::*;
use crate::{client::Client, server::ClientIo};
use std::{net::TcpStream, path::Path, sync::mpsc};

fn service(save: &Path) -> Service {
    Service::open(
        save.into(),
        "127.0.0.1:0".parse().unwrap(),
        Catalog::load(Path::new("assets")).unwrap(),
        None,
        true,
        Arc::new(AtomicBool::new(false)),
        None,
    )
    .unwrap()
}
fn connect(server: &Service, name: &str) -> ClientIo {
    let mut io = ClientIo::Tcp(Wire::new(TcpStream::connect(server.address()).unwrap()).unwrap());
    io.send(&ClientMessage::Hello {
        version: VERSION,
        name: name.into(),
        token: None,
    })
    .unwrap();
    io
}
fn until(
    server: &mut Service,
    io: &mut ClientIo,
    accept: impl Fn(&ServerMessage) -> bool,
) -> ServerMessage {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        server.cycle().unwrap();
        for message in io.receive().unwrap() {
            if accept(&message) {
                return message;
            }
        }
        assert!(Instant::now() < deadline, "Timed out waiting for server");
        std::thread::sleep(Duration::from_millis(2));
    }
}
fn state(server: &mut Service, io: &mut ClientIo, wanted: SetupState) {
    until(
        server,
        io,
        |message| matches!(message, ServerMessage::WorldSetup { state, .. } if *state == wanted),
    );
}
fn settings() -> Settings {
    Settings {
        name: "Shared Realm".into(),
        seed: "42".into(),
        friendly_fire: false,
        original_version: "2.4".into(),
        ..Default::default()
    }
}
#[test]
fn setup_waiting_shutdown_is_empty_locked_and_does_not_overwrite_corruption() {
    let dir = tempfile::tempdir().unwrap();
    let save = dir.path().join("dedicated.server.json");
    let mut server = service(&save);
    for _ in 0..5 {
        server.cycle().unwrap();
    }
    server.finish().unwrap();
    assert!(!save.exists());
    assert!(WorldLock::acquire(&save).is_err());
    drop(server);
    std::fs::write(&save, b"broken existing save").unwrap();
    assert!(
        Service::open(
            save.clone(),
            "127.0.0.1:0".parse().unwrap(),
            Catalog::load(Path::new("assets")).unwrap(),
            None,
            true,
            Arc::new(AtomicBool::new(false)),
            None
        )
        .is_err()
    );
    assert_eq!(std::fs::read(save).unwrap(), b"broken existing save");
}
#[test]
fn setup_first_hello_wins_spectator_cannot_create_and_disconnect_transfers_lease() {
    let dir = tempfile::tempdir().unwrap();
    let save = dir.path().join("dedicated.server.json");
    let mut server = service(&save);
    // An earlier socket without Hello cannot steal an already granted lease.
    let mut delayed =
        ClientIo::Tcp(Wire::new(TcpStream::connect(server.address()).unwrap()).unwrap());
    let mut first = connect(&server, "First");
    state(&mut server, &mut first, SetupState::Create);
    delayed
        .send(&ClientMessage::Hello {
            version: VERSION,
            name: "Delayed".into(),
            token: None,
        })
        .unwrap();
    state(&mut server, &mut delayed, SetupState::Waiting);
    let mut second = connect(&server, "Second");
    state(&mut server, &mut second, SetupState::Waiting);
    second
        .send(&ClientMessage::CreateWorld {
            settings: Box::new(settings()),
        })
        .unwrap();
    state(&mut server, &mut second, SetupState::Waiting);
    assert!(!save.exists());
    // No Goodbye required: a dropped socket also relinquishes the lease.
    drop(first);
    state(&mut server, &mut delayed, SetupState::Create);
    delayed.send(&ClientMessage::Goodbye).unwrap();
    state(&mut server, &mut second, SetupState::Create);
    second
        .send(&ClientMessage::CreateWorld {
            settings: Box::new(settings()),
        })
        .unwrap();
    let welcome = until(&mut server, &mut second, |m| {
        matches!(m, ServerMessage::Welcome { .. })
    });
    assert!(
        matches!(welcome, ServerMessage::Welcome { seed: 1552, survival: true, ref rules, .. }
        if rules.name == "Shared Realm" && !rules.friendly_fire)
    );
    let Some(State::Running(runtime)) = &server.state else {
        panic!("No authoritative runtime")
    };
    assert_eq!(runtime.core.simulation.player_count(), 1);
    assert_eq!(runtime.core.local_owner, None);
    assert_eq!(runtime.core.world_settings, Some(settings()));
    assert!(save.is_file());
}
#[test]
fn setup_rejects_unsupported_configuration_then_hands_every_connection_to_one_world() {
    let dir = tempfile::tempdir().unwrap();
    let save = dir.path().join("dedicated.server.json");
    let mut server = service(&save);
    let mut owner = connect(&server, "Owner");
    state(&mut server, &mut owner, SetupState::Create);
    let mut waiter = connect(&server, "Waiter");
    state(&mut server, &mut waiter, SetupState::Waiting);
    for invalid in [
        Settings {
            mode: 5,
            ..settings()
        },
        Settings {
            terrain: 3,
            ..settings()
        },
        Settings {
            seed: "123456789012345".into(),
            ..settings()
        },
        Settings {
            name: "../outside".into(),
            ..settings()
        },
    ] {
        owner
            .send(&ClientMessage::CreateWorld {
                settings: Box::new(invalid),
            })
            .unwrap();
        until(
            &mut server,
            &mut owner,
            |m| matches!(m, ServerMessage::WorldSetup { state: SetupState::Create, error, .. } if !error.is_empty()),
        );
        assert!(!save.exists());
    }
    let mut late = ClientIo::connect(server.address()).unwrap();
    server.cycle().unwrap();
    // Reject a duplicate proposal after the first commit: it cannot replace it.
    owner
        .send(&ClientMessage::CreateWorld {
            settings: Box::new(settings()),
        })
        .unwrap();
    let owner_message = until(&mut server, &mut owner, |m| {
        matches!(m, ServerMessage::Welcome { .. })
    });
    let waiter_message = until(&mut server, &mut waiter, |m| {
        matches!(m, ServerMessage::Welcome { .. })
    });
    late.send(&ClientMessage::Hello {
        version: VERSION,
        name: "Late Hello".into(),
        token: None,
    })
    .unwrap();
    until(&mut server, &mut late, |m| {
        matches!(m, ServerMessage::Welcome { .. })
    });
    let identity = |m| match m {
        ServerMessage::Welcome {
            seed,
            rules,
            player,
            token,
            ..
        } => (seed, rules, player, token),
        _ => unreachable!(),
    };
    let (seed, rules, owner_id, token) = identity(owner_message);
    let (other_seed, other_rules, waiter_id, _) = identity(waiter_message);
    assert_eq!(seed, other_seed);
    assert_eq!(rules, other_rules);
    assert_ne!(owner_id, waiter_id);
    owner
        .send(&ClientMessage::CreateWorld {
            settings: Box::new(Settings {
                name: "Overwrite".into(),
                ..settings()
            }),
        })
        .unwrap();
    server.cycle().unwrap();
    server.finish().unwrap();
    drop(owner);
    drop(waiter);
    drop(late);
    drop(server);
    let mut reopened = service(&save);
    let Some(State::Running(runtime)) = &reopened.state else {
        panic!("Existing save opened setup")
    };
    assert_eq!(runtime.core.simulation.player_count(), 3);
    assert_eq!(runtime.core.rules().name, "Shared Realm");
    assert_eq!(runtime.core.world_settings, Some(settings()));
    let mut resume = ClientIo::connect(reopened.address()).unwrap();
    resume
        .send(&ClientMessage::Hello {
            version: VERSION,
            name: "Owner".into(),
            token: Some(token),
        })
        .unwrap();
    assert!(
        matches!(until(&mut reopened, &mut resume, |m| matches!(m, ServerMessage::Welcome { .. })),
        ServerMessage::Welcome { player, .. } if player == owner_id)
    );
}
#[test]
fn setup_normal_client_bridge_keeps_heartbeat_and_commits_resume_credentials_only_on_welcome() {
    let dir = tempfile::tempdir().unwrap();
    let local = tempfile::tempdir().unwrap();
    let save = dir.path().join("dedicated.server.json");
    let mut server = service(&save);
    let address = server.address();
    let credential = local.path().join("client.json");
    // An old world at the same endpoint must not prevent a fresh creation.
    crate::save::write_atomic(&credential, &"old-world-token").unwrap();
    let (tx, rx) = mpsc::sync_channel(16);
    let (requests, proposals) = mpsc::sync_channel(1);
    let (done, result) = mpsc::sync_channel(1);
    let path = credential.clone();
    let worker = std::thread::spawn(move || {
        let bridge = crate::server_connection::SetupChannel {
            status: tx,
            requests: proposals,
        };
        done.send(Client::remote_with_setup(
            address,
            "Bridge".into(),
            &path,
            None,
            Some(&bridge),
        ))
        .unwrap();
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        server.cycle().unwrap();
        if let Ok((state, _)) = rx.try_recv() {
            assert_eq!(state, SetupState::Create);
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(3));
    }
    assert_eq!(std::fs::read(&credential).unwrap(), b"\"old-world-token\"");
    // More than the ordinary ten-second handshake budget: editing is live.
    let editing = Instant::now();
    while editing.elapsed() < Duration::from_secs(11) {
        server.cycle().unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!save.exists());
    requests.send(settings()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let (client, welcome) = loop {
        server.cycle().unwrap();
        if let Ok(result) = result.try_recv() {
            break result.unwrap();
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(3));
    };
    assert_eq!(welcome.rules.name, "Shared Realm");
    assert_ne!(std::fs::read(credential).unwrap(), b"\"old-world-token\"");
    assert!(!client.debug_access);
    worker.join().unwrap();
    drop(client);
}

#[test]
fn setup_cancel_after_proposal_drains_welcome_and_retains_the_accepted_identity() {
    for waiting in [false, true] {
        let server_dir = tempfile::tempdir().unwrap();
        let local = tempfile::tempdir().unwrap();
        let save = server_dir.path().join("dedicated.server.json");
        let mut server = service(&save);
        let _creator = if waiting {
            let mut creator = connect(&server, "Other Creator");
            state(&mut server, &mut creator, SetupState::Create);
            Some(creator)
        } else {
            None
        };
        let address = server.address();
        let credential = local.path().join("client.json");
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let path = credential.clone();
        let (status_tx, status_rx) = mpsc::sync_channel(16);
        let (requests, proposals) = mpsc::sync_channel(1);
        let worker = std::thread::spawn(move || {
            let bridge = crate::server_connection::SetupChannel {
                status: status_tx,
                requests: proposals,
            };
            Client::remote_with_setup(
                address,
                "Canceled Creator".into(),
                &path,
                Some(&worker_cancel),
                Some(&bridge),
            )
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            server.cycle().unwrap();
            if let Ok((state, _)) = status_rx.try_recv() {
                assert_eq!(
                    state,
                    if waiting {
                        SetupState::Waiting
                    } else {
                        SetupState::Create
                    }
                );
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        if !waiting {
            requests.send(settings()).unwrap();
        }
        // Hold the real wire at the proposal/commit boundary to deterministically
        // cancel at the race window. Production generation/admission are unchanged.
        let Some(State::Lobby(lobby)) = &mut server.state else {
            unreachable!()
        };
        let index = lobby.visitors.len() - 1;
        let deadline = Instant::now() + Duration::from_secs(5);
        let proposal = if waiting {
            settings()
        } else {
            loop {
                let mut proposal = None;
                for message in lobby.visitors[index].io.receive().unwrap() {
                    if let ClientMessage::CreateWorld { settings } = message {
                        proposal = Some(*settings);
                    }
                }
                if let Some(proposal) = proposal {
                    break proposal;
                }
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        cancel.store(true, Ordering::Release);
        drop(status_rx);
        let core = lobby.create(proposal).unwrap();
        let mut runtime = Runtime::with_lock(
            core,
            None,
            Arc::new(AtomicBool::new(false)),
            None,
            lobby.lease.take().unwrap(),
        )
        .unwrap();
        let visitor = lobby.visitors.remove(index);
        let (name, token) = visitor.hello.unwrap();
        runtime.admit(visitor.io, name, token);
        assert!(matches!(worker.join().unwrap(), Err(error) if error == "Connection canceled"));
        let token: String = serde_json::from_slice(&std::fs::read(credential).unwrap()).unwrap();
        assert_eq!(runtime.core.simulation.player_count(), 1);
        assert_eq!(*runtime.core.players().next().unwrap().token, token);
    }
}

#[test]
fn setup_invalid_protocol_and_expired_owner_do_not_block_the_next_visitor() {
    let dir = tempfile::tempdir().unwrap();
    let mut server = service(&dir.path().join("dedicated.server.json"));
    let mut old = ClientIo::connect(server.address()).unwrap();
    old.send(&ClientMessage::Hello {
        version: VERSION - 1,
        name: "Old".into(),
        token: None,
    })
    .unwrap();
    assert!(
        matches!(until(&mut server, &mut old, |m| matches!(m, ServerMessage::Error(_))),
        ServerMessage::Error(error) if error == "Protocol version mismatch")
    );
    let mut owner = connect(&server, "Idle");
    state(&mut server, &mut owner, SetupState::Create);
    let mut waiter = connect(&server, "Next");
    state(&mut server, &mut waiter, SetupState::Waiting);
    let Some(State::Lobby(lobby)) = &mut server.state else {
        unreachable!()
    };
    lobby.visitors[0].last = Instant::now() - Duration::from_secs(16);
    state(&mut server, &mut waiter, SetupState::Create);
}

#[test]
fn setup_missing_handoff_resources_report_errors_without_creating_a_world() {
    for missing_listener in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let save = dir.path().join("dedicated.server.json");
        let mut server = service(&save);
        let address = server.address();
        let Some(State::Lobby(lobby)) = &mut server.state else {
            unreachable!()
        };
        if missing_listener {
            lobby.listener.take();
        } else {
            lobby.lease.take();
        }
        let error = server.cycle().unwrap_err();
        assert!(error.contains(if missing_listener {
            "listener"
        } else {
            "lease"
        }));
        assert_eq!(server.address(), address);
        assert!(!save.exists());
    }
}

#[test]
fn shutdown_result_channel_reports_poison_without_panicking_or_losing_the_written_result() {
    let report = Finished(Arc::new(Mutex::new(None)));
    report.record(Err("save failed".into()));
    assert_eq!(report.take(), Err("save failed".into()));
    assert!(report.take().unwrap_err().contains("before shutdown"));
    assert!(
        std::panic::catch_unwind(|| {
            let _guard = report.0.lock().unwrap();
            panic!("injected reporter failure");
        })
        .is_err()
    );
    report.record(Err("save failed after reporter panic".into()));
    assert!(report.take().unwrap_err().contains("poisoned"));
    assert_eq!(
        report.0.lock().unwrap_err().into_inner().as_ref(),
        Some(&Err("save failed after reporter panic".into()))
    );
}

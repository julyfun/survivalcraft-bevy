use sc_core::save::WorldLock;
use sc_server::{server::Runtime, server_setup::*, wire::Wire};
use sc_world::{
    catalog::Catalog,
    protocol::{ClientMessage, ServerMessage, SetupState, VERSION},
    server_management::{Action, Status},
    world_browser::Settings,
};
use std::{
    sync::{Arc, atomic::{AtomicBool, Ordering}},
    time::{Duration, Instant},
};
use sc_client::client::Client;
use sc_server::server::ClientIo;
use std::sync::mpsc;
use std::{net::TcpStream, path::Path};

fn service(save: &Path) -> Service {
    Service::open(
        save.into(),
        "127.0.0.1:0".parse().unwrap(),
        Catalog::load(Path::new("assets")).unwrap(),
        true,
        Arc::new(AtomicBool::new(false)),
        None,
    )
    .unwrap()
}
fn connect(server: &Service, name: &str) -> ClientIo {
    let mut io = ClientIo::connect(server.address()).unwrap();
    io.send(&ClientMessage::Hello {
        capabilities: sc_world::extensions::capabilities(),
        version: VERSION,
        name: name.into(),
        token: None,
        update_name: false,
        female: false,
        skin: String::new(),
        join_password: None,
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
const PASSWORD: &str = "test server password";

fn inspect(server: &mut Service, io: &mut ClientIo, token: Option<String>) -> Status {
    io.send(&ClientMessage::InspectServer {
        version: VERSION,
        token,
    })
    .unwrap();
    let ServerMessage::ServerInfo(status) = until(server, io, |message| {
        matches!(message, ServerMessage::ServerInfo(_))
    }) else {
        unreachable!()
    };
    status
}

fn manage(server: &mut Service, io: &mut ClientIo, action: Action) {
    let challenge = inspect(server, io, None).challenge.unwrap();
    io.send(&ClientMessage::ManageServer {
        ciphertext: sc_server::server_management::seal(challenge, action).unwrap(),
    })
    .unwrap();
}

fn create(server: &mut Service, io: &mut ClientIo, settings: Settings) {
    manage(
        server,
        io,
        Action::Create {
            settings: Box::new(settings),
            password: PASSWORD.into(),
            join_password: None,
        },
    );
}

#[test]
fn managed_server_authenticates_world_changes_and_character_lifecycle() {
    let folder = tempfile::tempdir().unwrap();
    let save = folder.path().join("dedicated.server.json");
    let mut server = service(&save);
    let mut listing = ClientIo::connect(server.address()).unwrap();
    assert!(inspect(&mut server, &mut listing, None).world.is_none());
    drop(listing);
    let mut owner = connect(&server, "Owner");
    state(&mut server, &mut owner, SetupState::Create);
    create(&mut server, &mut owner, settings());
    let ServerMessage::Welcome { token, .. } = until(&mut server, &mut owner, |m| {
        matches!(m, ServerMessage::Welcome { .. })
    }) else {
        unreachable!()
    };
    assert!(!std::fs::read_to_string(&save).unwrap().contains(PASSWORD));
    let mut listing = ClientIo::connect(server.address()).unwrap();
    let world = inspect(&mut server, &mut listing, Some(token.clone()))
        .world
        .unwrap();
    assert!(world.joined && world.managed);
    assert_eq!(world.character_name.as_deref(), Some("Owner"));
    drop(listing);
    let mut duplicate = connect(&server, "owner");
    assert!(
        matches!(until(&mut server, &mut duplicate, |m| matches!(m, ServerMessage::Error(_))),
        ServerMessage::Error(error) if error == "ui-server-name-taken")
    );

    let rename = |name: &str| sc_server::server_management::CharacterRename {
        token: token.clone(),
        name: name.into(),
    };
    let mut actor = ClientIo::connect(server.address()).unwrap();
    manage(
        &mut server,
        &mut actor,
        Action::Edit {
            world: world.id,
            rules: None,
            password: None,
            join_password: None,
            character: Some(rename("  Scout  ")),
        },
    );
    assert!(
        matches!(until(&mut server, &mut actor, |m| matches!(m, ServerMessage::ManagementResult { .. })),
        ServerMessage::ManagementResult { error } if error.is_empty())
    );
    let mut listing = ClientIo::connect(server.address()).unwrap();
    let renamed = inspect(&mut server, &mut listing, Some(token.clone()))
        .world
        .unwrap();
    assert_eq!(renamed.character_name.as_deref(), Some("Scout"));
    let mut neighbor = connect(&server, "Neighbor");
    until(&mut server, &mut neighbor, |m| {
        matches!(m, ServerMessage::Welcome { .. })
    });
    let mut actor = ClientIo::connect(server.address()).unwrap();
    manage(
        &mut server,
        &mut actor,
        Action::Edit {
            world: world.id,
            rules: None,
            password: None,
            join_password: None,
            character: Some(rename("neighbor")),
        },
    );
    assert!(
        matches!(until(&mut server, &mut actor, |m| matches!(m, ServerMessage::ManagementResult { .. })),
        ServerMessage::ManagementResult { error } if error == "ui-server-name-taken")
    );
    let stored: serde_json::Value = serde_json::from_slice(&std::fs::read(&save).unwrap()).unwrap();
    assert!(
        stored["players"]
            .as_object()
            .unwrap()
            .values()
            .any(|player| player["view"]["name"] == "Scout")
    );

    let mut admin = ClientIo::connect(server.address()).unwrap();
    let mut rules = world.rules;
    rules.name = "Renamed".into();
    rules.mode = sc_world::world_rules::Mode::Adventure;
    manage(
        &mut server,
        &mut admin,
        Action::Edit {
            world: world.id,
            rules: Some(rules.clone()),
            password: None,
            join_password: None,
            character: Some(rename("Navigator")),
        },
    );
    assert!(
        matches!(until(&mut server, &mut admin, |m| matches!(m, ServerMessage::ManagementResult { .. })),
        ServerMessage::ManagementResult { error } if error == "ui-server-edit-password-required")
    );
    let mut admin = ClientIo::connect(server.address()).unwrap();
    manage(
        &mut server,
        &mut admin,
        Action::Edit {
            world: world.id,
            rules: Some(rules.clone()),
            password: Some("wrong password".into()),
            join_password: None,
            character: Some(rename("Navigator")),
        },
    );
    assert!(
        matches!(until(&mut server, &mut admin, |m| matches!(m, ServerMessage::ManagementResult { .. })),
        ServerMessage::ManagementResult { error } if error == "ui-server-password-invalid")
    );
    let mut listing = ClientIo::connect(server.address()).unwrap();
    let unchanged = inspect(&mut server, &mut listing, Some(token.clone()))
        .world
        .unwrap();
    assert_eq!(unchanged.character_name.as_deref(), Some("Scout"));
    assert_eq!(unchanged.rules, renamed.rules);
    std::thread::sleep(Duration::from_millis(1050));
    let mut admin = ClientIo::connect(server.address()).unwrap();
    manage(
        &mut server,
        &mut admin,
        Action::Edit {
            world: world.id,
            rules: Some(rules),
            password: Some(PASSWORD.into()),
            join_password: None,
            character: Some(rename("Navigator")),
        },
    );
    assert!(
        matches!(until(&mut server, &mut admin, |m| matches!(m, ServerMessage::ManagementResult { .. })),
        ServerMessage::ManagementResult { error } if error.is_empty())
    );

    let mut listing = ClientIo::connect(server.address()).unwrap();
    let renamed = inspect(&mut server, &mut listing, Some(token.clone()))
        .world
        .unwrap();
    assert_eq!(renamed.id, world.id);
    assert_eq!(renamed.rules.name, "Renamed");
    assert_eq!(renamed.rules.mode, sc_world::world_rules::Mode::Adventure);
    assert_eq!(renamed.character_name.as_deref(), Some("Navigator"));
    assert!(renamed.joined);
    drop(listing);
    let mut actor = ClientIo::connect(server.address()).unwrap();
    manage(
        &mut server,
        &mut actor,
        Action::Edit {
            world: world.id,
            rules: None,
            password: None,
            join_password: None,
            character: Some(rename("Explorer")),
        },
    );
    assert!(
        matches!(until(&mut server, &mut actor, |m| matches!(m, ServerMessage::ManagementResult { .. })),
        ServerMessage::ManagementResult { error } if error.is_empty())
    );
    let Some(State::Running(runtime)) = &mut server.state else {
        unreachable!();
    };
    runtime.core.restart_adventure().unwrap();
    let mut listing = ClientIo::connect(server.address()).unwrap();
    let current = inspect(&mut server, &mut listing, Some(token.clone()))
        .world
        .unwrap();
    assert_eq!(current.character_name.as_deref(), Some("Explorer"));
    drop(listing);
    let mut actor = ClientIo::connect(server.address()).unwrap();
    manage(
        &mut server,
        &mut actor,
        Action::DeleteCharacter {
            world: world.id,
            token: token.clone(),
        },
    );
    assert!(
        matches!(until(&mut server, &mut actor, |m| matches!(m, ServerMessage::ManagementResult { .. })),
        ServerMessage::ManagementResult { error } if error.is_empty())
    );
    let mut listing = ClientIo::connect(server.address()).unwrap();
    assert!(
        !inspect(&mut server, &mut listing, Some(token))
            .world
            .unwrap()
            .joined
    );
    drop(listing);
    std::thread::sleep(Duration::from_millis(1050));
    let mut admin = ClientIo::connect(server.address()).unwrap();
    manage(
        &mut server,
        &mut admin,
        Action::DeleteWorld {
            world: world.id,
            password: PASSWORD.into(),
        },
    );
    assert!(
        matches!(until(&mut server, &mut admin, |m| matches!(m, ServerMessage::ManagementResult { .. })),
        ServerMessage::ManagementResult { error } if error.is_empty())
    );
    let mut listing = ClientIo::connect(server.address()).unwrap();
    assert!(inspect(&mut server, &mut listing, None).world.is_none());
    assert!(!save.exists());
}
#[test]
fn managed_server_resumes_the_same_character_with_a_local_profile_name() {
    let folder = tempfile::tempdir().unwrap();
    let save = folder.path().join("dedicated.server.json");
    let mut server = service(&save);
    let mut owner = connect(&server, "Original");
    state(&mut server, &mut owner, SetupState::Create);
    create(&mut server, &mut owner, settings());
    let ServerMessage::Welcome {
        player,
        token,
        rules,
        ..
    } = until(&mut server, &mut owner, |m| {
        matches!(m, ServerMessage::Welcome { .. })
    })
    else {
        unreachable!()
    };
    owner.send(&ClientMessage::Goodbye).unwrap();
    drop(owner);
    for _ in 0..3 {
        server.cycle().unwrap();
    }

    let mut resumed = ClientIo::connect(server.address()).unwrap();
    resumed
        .send(&ClientMessage::Hello {
            capabilities: sc_world::extensions::capabilities(),
            version: VERSION,
            name: "Local Profile".into(),
            token: Some(token.clone()),
            update_name: true,
            female: false,
            skin: String::new(),
            join_password: None,
        })
        .unwrap();
    let ServerMessage::Welcome {
        player: connected,
        token: credential,
        you,
        rules: after,
        ..
    } = until(&mut server, &mut resumed, |m| {
        matches!(m, ServerMessage::Welcome { .. } | ServerMessage::Error(_))
    })
    else {
        panic!("profile resume failed")
    };
    assert_eq!((connected, credential), (player, token));
    assert_eq!(you.name, "Local Profile");
    assert_eq!(after, rules);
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
            true,
            Arc::new(AtomicBool::new(false)),
            None
        )
        .is_err()
    );
    assert_eq!(std::fs::read(save).unwrap(), b"broken existing save");
}
#[test]
fn setup_fixed_driver_stops_after_its_tick_budget_without_creating_a_world() {
    let dir = tempfile::tempdir().unwrap();
    let save = dir.path().join("dedicated.server.json");
    let mut server = service(&save);
    server.ticks = Some(3);
    sc_server::server::run_setup(server).unwrap();
    assert!(!save.exists());
    assert!(WorldLock::acquire(&save).is_ok());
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
            capabilities: sc_world::extensions::capabilities(),
            version: VERSION,
            name: "Delayed".into(),
            token: None,
            update_name: false,
            female: false,
            skin: String::new(),
            join_password: None,
        })
        .unwrap();
    state(&mut server, &mut delayed, SetupState::Waiting);
    let mut second = connect(&server, "Second");
    state(&mut server, &mut second, SetupState::Waiting);
    create(&mut server, &mut second, settings());
    state(&mut server, &mut second, SetupState::Waiting);
    assert!(!save.exists());
    // No Goodbye required: a dropped socket also relinquishes the lease.
    drop(first);
    state(&mut server, &mut delayed, SetupState::Create);
    delayed.send(&ClientMessage::Goodbye).unwrap();
    state(&mut server, &mut second, SetupState::Create);
    create(&mut server, &mut second, settings());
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
    assert_eq!(runtime.core.simulation.world_settings(), Some(&settings()));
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
            extensions: [("unknown.enabled".into(), 1)].into(),
            ..settings()
        },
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
        create(&mut server, &mut owner, invalid);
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
    create(&mut server, &mut owner, settings());
    let owner_message = until(&mut server, &mut owner, |m| {
        matches!(m, ServerMessage::Welcome { .. })
    });
    let waiter_message = until(&mut server, &mut waiter, |m| {
        matches!(m, ServerMessage::Welcome { .. })
    });
    late.send(&ClientMessage::Hello {
        capabilities: sc_world::extensions::capabilities(),
        version: VERSION,
        name: "Late Hello".into(),
        token: None,
        update_name: false,
        female: false,
        skin: String::new(),
        join_password: None,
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
    assert_eq!(runtime.core.simulation.world_settings(), Some(&settings()));
    let mut resume = ClientIo::connect(reopened.address()).unwrap();
    resume
        .send(&ClientMessage::Hello {
            capabilities: sc_world::extensions::capabilities(),
            version: VERSION,
            name: "Owner".into(),
            token: Some(token),
            update_name: false,
            female: false,
            skin: String::new(),
            join_password: None,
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
    let (tx, rx) = mpsc::sync_channel(16);
    let (requests, proposals) = mpsc::sync_channel(1);
    let (done, result) = mpsc::sync_channel(1);
    let path = credential.clone();
    let worker = std::thread::spawn(move || {
        let bridge = sc_server::server_connection::SetupChannel {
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
        if let Ok((state, ..)) = rx.try_recv() {
            assert_eq!(state, SetupState::Create);
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(3));
    }
    assert!(!credential.exists());
    // More than the ordinary ten-second handshake budget: editing is live.
    let editing = Instant::now();
    while editing.elapsed() < Duration::from_secs(11) {
        server.cycle().unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!save.exists());
    requests.send((settings(), PASSWORD.into(), None)).unwrap();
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
    assert!(
        sc_server::server_connection::read_token(&credential)
            .unwrap()
            .is_some()
    );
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
            let bridge = sc_server::server_connection::SetupChannel {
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
            if let Ok((state, ..)) = status_rx.try_recv() {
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
            requests.send((settings(), PASSWORD.into(), None)).unwrap();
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
                    match message {
                        ClientMessage::InspectServer { .. } => {
                            let challenge = lobby.key.challenge().unwrap();
                            lobby.visitors[index].challenge = Some(challenge.clone());
                            lobby.visitors[index]
                                .io
                                .send(&ServerMessage::ServerInfo(Status::new(
                                    None,
                                    Some(challenge),
                                )))
                                .unwrap();
                        }
                        ClientMessage::ManageServer { ciphertext } => {
                            if let Action::Create { settings, .. } = lobby
                                .key
                                .open_request(lobby.visitors[index].challenge.take(), &ciphertext)
                                .unwrap()
                            {
                                proposal = Some(*settings);
                            }
                        }
                        _ => (),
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
        let core = lobby.create(proposal, Some(PASSWORD), None).unwrap();
        let mut runtime = Runtime::with_lock(
            core,
            None,
            Arc::new(AtomicBool::new(false)),
            None,
            lobby.lease.take().unwrap(),
        )
        .unwrap();
        let visitor = lobby.visitors.remove(index);
        let (name, capabilities) = visitor.hello.unwrap();
        runtime.admit(visitor.io, name, capabilities);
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
        capabilities: sc_world::extensions::capabilities(),
        version: VERSION - 1,
        name: "Old".into(),
        token: None,
        update_name: false,
        female: false,
        skin: String::new(),
        join_password: None,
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
fn standalone_create_after_delete_creates_world_before_character_without_stale_credential() {
    use sc_server::server_connection;
    let dir = tempfile::tempdir().unwrap();
    let save = dir.path().join("dedicated.server.json");
    let credential = server_connection::server_credentials(dir.path(), "127.0.0.1:1".parse().unwrap());
    let stop = Arc::new(AtomicBool::new(false));
    let mut server = Service::open(
        save.clone(),
        "127.0.0.1:0".parse().unwrap(),
        Catalog::load(Path::new("assets")).unwrap(),
        false,
        stop.clone(),
        None,
    )
    .unwrap();
    let address = server.address();
    let driver = std::thread::spawn(move || {
        while !server.stopped() {
            server.cycle().unwrap();
            std::thread::sleep(Duration::from_millis(2));
        }
        server.finish().unwrap();
    });

    let status = server_connection::inspect(address, None)
        .unwrap()
        .compatible()
        .cloned()
        .expect("compatible server");
    assert!(status.world.is_none());

    // 1. Standalone Create transitions Lobby -> Running with 0 players (no Hello required).
    server_connection::manage(
        address,
        &credential,
        Action::Create {
            settings: Box::new(settings()),
            password: PASSWORD.into(),
            join_password: None,
        },
    )
    .unwrap();
    let status = server_connection::inspect(address, None)
        .unwrap()
        .compatible()
        .cloned()
        .expect("compatible server");
    let world_id = status.world.expect("created world").id;

    // 2. Player creates character and receives a resume token.
    let (client, welcome) = Client::remote_with_token(
        address,
        ("FirstChar".into(), false, true, "Female2.png".into()),
        &credential,
        None,
        None,
        None,
    )
    .unwrap();
    assert_eq!(welcome.you.name, "FirstChar");
    assert!(welcome.you.female);
    drop(client);
    let old_token = server_connection::read_token(&credential)
        .unwrap()
        .expect("saved resume token");

    // 3. Delete the world; server returns to Lobby with status.world == None.
    server_connection::manage(
        address,
        &credential,
        Action::DeleteWorld {
            world: world_id,
            password: PASSWORD.into(),
        },
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if server_connection::inspect(address, Some(old_token.clone()))
            .is_ok_and(|entry| entry.compatible().is_some_and(|s| s.world.is_none()))
        {
            break;
        }
        assert!(Instant::now() < deadline, "server did not return to lobby");
        std::thread::sleep(Duration::from_millis(10));
    }

    // 4. Recreate world directly before creating a character, then join with token = None.
    server_connection::manage(
        address,
        &credential,
        Action::Create {
            settings: Box::new(settings()),
            password: PASSWORD.into(),
            join_password: None,
        },
    )
    .unwrap();
    let (client, welcome) = Client::remote_with_token(
        address,
        ("SecondChar".into(), false, false, "Male1.png".into()),
        &credential,
        None,
        None,
        None,
    )
    .unwrap();
    assert_eq!(welcome.you.name, "SecondChar");
    assert!(!welcome.you.female);
    let new_token = server_connection::read_token(&credential)
        .unwrap()
        .expect("new resume token");
    assert_ne!(new_token, old_token);
    drop(client);

    stop.store(true, Ordering::Release);
    driver.join().unwrap();
}

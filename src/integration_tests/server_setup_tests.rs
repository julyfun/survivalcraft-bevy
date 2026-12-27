use sc_client::client::Client;
use sc_core::save::WorldLock;
use sc_server::server_setup::Service;
use sc_transport::transport::ClientIo;
use sc_world::{
    catalog::Catalog,
    protocol::{ClientMessage, ServerMessage, VERSION},
    server_management::{Action, AdminPassword, ManagementReply, Status},
    world_browser::Settings,
};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

fn service(save: &Path) -> Service {
    start(save, PASSWORD, None)
}

fn start(save: &Path, password: &str, ticks: Option<u64>) -> Service {
    Service::open(
        save.into(),
        "127.0.0.1:0".parse().unwrap(),
        Catalog::load(Path::new("assets")).unwrap(),
        true,
        Arc::new(AtomicBool::new(false)),
        ticks,
        AdminPassword::new(password).unwrap(),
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

fn inspect(server: &mut Service, io: &mut ClientIo) -> Status {
    io.send(&ClientMessage::InspectServer { version: VERSION })
        .unwrap();
    let ServerMessage::ServerInfo(status) = until(server, io, |message| {
        matches!(message, ServerMessage::ServerInfo(_))
    }) else {
        unreachable!()
    };
    status
}

fn manage(server: &mut Service, action: Action) -> Result<ManagementReply, String> {
    let mut io = ClientIo::connect(server.address()).unwrap();
    let challenge = inspect(server, &mut io).challenge.unwrap();
    io.send(&ClientMessage::ManageServer {
        ciphertext: sc_world::server_management::seal(challenge, action).unwrap(),
    })
    .unwrap();
    let ServerMessage::ManagementResult(result) = until(server, &mut io, |m| {
        matches!(m, ServerMessage::ManagementResult(_))
    }) else {
        unreachable!()
    };
    result
}

fn authenticate(world: Option<[u8; 16]>, password: &str) -> Action {
    Action::Authenticate {
        world,
        password: password.into(),
    }
}

fn proposal(settings: Settings, password: &str) -> Action {
    Action::Create {
        settings: Box::new(settings),
        password: password.into(),
        join_password: None,
    }
}

fn create(server: &mut Service) -> [u8; 16] {
    assert!(matches!(
        manage(server, authenticate(None, PASSWORD)),
        Ok(ManagementReply::Authenticated(status)) if status.world.is_none()
    ));
    assert!(matches!(
        manage(server, proposal(settings(), PASSWORD)),
        Ok(ManagementReply::Created)
    ));
    let mut io = ClientIo::connect(server.address()).unwrap();
    let world = inspect(server, &mut io).world.unwrap();
    assert!(world.managed);
    assert_eq!(world.players, 0);
    world.id
}

#[test]
fn lobby_rejects_unauthorized_and_invalid_creation_without_reserving_the_world() {
    let dir = tempfile::tempdir().unwrap();
    let save = dir.path().join("world.server.json");
    let mut server = service(&save);
    let mut guest = connect(&server, "Guest");
    assert!(matches!(
        until(&mut server, &mut guest, |m| matches!(m, ServerMessage::Error(_))),
        ServerMessage::Error(error) if error == "ui-server-world-missing"
    ));
    assert_eq!(
        manage(&mut server, proposal(settings(), "invalid")).unwrap_err(),
        "ui-server-password-invalid"
    );
    assert_eq!(
        manage(&mut server, authenticate(None, PASSWORD)).unwrap_err(),
        "ui-server-management-retry"
    );
    assert!(!save.exists());
    std::thread::sleep(Duration::from_millis(1050));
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
            seed: "🌍".repeat(33),
            ..settings()
        },
        Settings {
            name: "invalid\u{2028}name".into(),
            ..settings()
        },
    ] {
        assert!(manage(&mut server, proposal(invalid, PASSWORD)).is_err());
        assert!(!save.exists());
    }
    let id = create(&mut server);
    assert_eq!(
        manage(&mut server, proposal(settings(), PASSWORD)).unwrap_err(),
        "ui-server-world-changed"
    );
    assert_eq!(
        manage(&mut server, authenticate(None, PASSWORD)).unwrap_err(),
        "ui-server-world-changed"
    );
    let mut io = ClientIo::connect(server.address()).unwrap();
    assert_eq!(inspect(&mut server, &mut io).world.unwrap().id, id);
}

#[test]
fn management_rechecks_each_request_and_uses_the_startup_password_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let save = dir.path().join("world.server.json");
    let mut server = service(&save);
    let id = create(&mut server);
    let ManagementReply::Authenticated(status) =
        manage(&mut server, authenticate(Some(id), PASSWORD)).unwrap()
    else {
        panic!("Expected world properties")
    };
    let mut rules = status.world.unwrap().rules;
    rules.name = "Renamed".into();
    rules.year = 0.625; // A stale form must not rewind the server calendar.
    let edit = |password: &str| Action::Edit {
        set_year: false,
        world: id,
        rules: rules.clone(),
        password: password.into(),
        join_password: None,
    };
    let mut invalid = edit(PASSWORD);
    if let Action::Edit { rules, .. } = &mut invalid {
        rules.continent.biome = 4.;
    }
    assert!(manage(&mut server, invalid).is_err());
    assert!(matches!(
        manage(&mut server, edit(PASSWORD)),
        Ok(ManagementReply::Updated)
    ));
    assert_eq!(
        manage(&mut server, edit("incorrect")).unwrap_err(),
        "ui-server-password-invalid"
    );
    assert_eq!(
        manage(&mut server, authenticate(Some(id), PASSWORD)).unwrap_err(),
        "ui-server-management-retry"
    );
    server.finish().unwrap();
    drop(server);
    let json = std::fs::read_to_string(&save).unwrap();
    assert!(!json.contains(PASSWORD) && !json.contains("admin_hash"));
    let mut server = start(&save, "replacement", None);
    let ManagementReply::Authenticated(status) =
        manage(&mut server, authenticate(Some(id), "replacement")).unwrap()
    else {
        panic!("Expected world properties")
    };
    let saved = status.world.unwrap().rules;
    assert_eq!(saved.name, "Renamed");
    assert_ne!(saved.year, rules.year);
    let delete = Action::DeleteWorld {
        world: id,
        password: PASSWORD.into(),
    };
    assert_eq!(
        manage(&mut server, delete).unwrap_err(),
        "ui-server-password-invalid"
    );
    assert!(save.exists());
}

#[test]
fn welcome_rejects_invalid_or_inconsistent_continent() {
    let dir = tempfile::tempdir().unwrap();
    let mut server = service(&dir.path().join("world.server.json"));
    create(&mut server);
    let mut io = connect(&server, "Traveller");
    let original = until(&mut server, &mut io, |m| {
        matches!(m, ServerMessage::Welcome { .. })
    });
    for invalid in [true, false] {
        let mut message = original.clone();
        let ServerMessage::Welcome { rules, flat, .. } = &mut message else {
            unreachable!()
        };
        if invalid {
            rules.continent.biome = 0.;
        } else {
            *flat = !*flat;
        }
        let connection = ClientIo::connect(server.address()).unwrap();
        let err = Client::accept(connection, None, message, Vec::new())
            .err()
            .unwrap();
        assert_eq!(err, "Invalid server terrain settings");
    }

    use bevy::prelude::*;
    use sc_client::{Player, Session};
    use sc_world::terrain::Terrain;
    let ServerMessage::Welcome {
        mut rules,
        weather,
        environment,
        lightning,
        ..
    } = original.clone()
    else {
        unreachable!()
    };
    let continent = rules.continent;
    rules.continent.temperature = if continent.temperature == 0. { 1. } else { 0. };
    let changed = ServerMessage::WorldState {
        rules,
        weather,
        environment,
        lightning,
    };
    let (client, welcome, _) = Client::accept(io, None, original, vec![changed]).unwrap();
    assert!(client.connected);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .insert_resource(client)
        .insert_resource(Session::from_welcome(&welcome))
        .insert_resource(welcome.replica(&Catalog::load(Path::new("assets")).unwrap()))
        .init_resource::<sc_client::options::Options>()
        .insert_resource(sc_i18n::i18n::I18n::new(Some("en-US"), None).unwrap())
        .add_systems(Update, sc_client::client::receive);
    app.world_mut()
        .spawn((Transform::default(), Player::default()));
    app.update();
    assert!(!app.world().resource::<Client>().connected);
    assert_eq!(app.world().resource::<Session>().rules.continent, continent);
    assert_eq!(app.world().resource::<Terrain>().continent(), continent);
}

#[test]
fn admin_lists_only_summaries_and_deletes_offline_characters_without_disconnecting_others() {
    let dir = tempfile::tempdir().unwrap();
    let mut server = service(&dir.path().join("world.server.json"));
    let world = create(&mut server);
    let mut first = connect(&server, "First");
    let ServerMessage::Welcome { token, .. } = until(&mut server, &mut first, |m| {
        matches!(m, ServerMessage::Welcome { .. })
    }) else {
        unreachable!()
    };
    let mut other = connect(&server, "Other");
    until(&mut server, &mut other, |m| matches!(m, ServerMessage::Welcome { .. }));
    let list = |password: &str| Action::ListCharacters { world, password: password.into() };
    let ManagementReply::Characters(actors) = manage(&mut server, list(PASSWORD)).unwrap()
        else { unreachable!() };
    assert_eq!(actors.len(), 2);
    assert!(actors.iter().all(|a| a.online));
    let bytes = serde_json::to_string(&actors).unwrap();
    assert!(!bytes.contains(&token) && !bytes.contains("token") && !bytes.contains("inventory"));
    let id = actors.iter().find(|a| a.name == "First").unwrap().id;
    let delete = |password: &str| Action::DeleteSavedCharacter {
        world,
        password: password.into(),
        id,
    };
    assert_eq!(
        manage(&mut server, delete(PASSWORD)).unwrap_err(),
        "ui-server-character-connected"
    );
    first.send(&ClientMessage::Goodbye).unwrap();
    drop(first);
    let ManagementReply::Characters(remaining) = manage(&mut server, delete(PASSWORD)).unwrap()
    else {
        unreachable!()
    };
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].name, "Other");
    assert!(remaining[0].online);
    other.send(&ClientMessage::Ping { nonce: 42 }).unwrap();
    until(&mut server, &mut other, |m| matches!(m, ServerMessage::Pong { nonce: 42, .. }));
    assert!(matches!(manage(&mut server, Action::InspectCharacter { world, token }),
        Ok(ManagementReply::Character(None))));
    assert_eq!(manage(&mut server, list("incorrect")).unwrap_err(), "ui-server-password-invalid");
    assert_eq!(manage(&mut server, delete(PASSWORD)).unwrap_err(), "ui-server-management-retry");
}

#[test]
fn character_actions_retain_their_own_authority() {
    let dir = tempfile::tempdir().unwrap();
    let mut server = service(&dir.path().join("world.server.json"));
    let world = create(&mut server);
    let mut player = connect(&server, "Original");
    let ServerMessage::Welcome { token, .. } = until(&mut server, &mut player, |m| {
        matches!(m, ServerMessage::Welcome { .. })
    }) else {
        unreachable!()
    };
    let delete = || Action::DeleteCharacter {
        world,
        token: token.clone(),
    };
    assert_eq!(
        manage(&mut server, delete()).unwrap_err(),
        "ui-server-character-connected"
    );
    player.send(&ClientMessage::Goodbye).unwrap();
    drop(player);
    let edit = Action::EditCharacter {
        world,
        token: token.clone(),
        name: "Renamed".into(),
        female: true,
        skin: "HumanFemale1".into(),
    };
    assert!(matches!(
        manage(&mut server, edit),
        Ok(ManagementReply::CharacterUpdated)
    ));
    let ManagementReply::Character(character) = manage(
        &mut server,
        Action::InspectCharacter {
            world,
            token: token.clone(),
        },
    )
    .unwrap() else {
        unreachable!()
    };
    assert_eq!(character.unwrap().name, "Renamed");
    assert!(matches!(
        manage(&mut server, delete()),
        Ok(ManagementReply::CharacterUpdated)
    ));
    assert_eq!(
        manage(&mut server, delete()).unwrap_err(),
        "Invalid resume credential"
    );
}

#[test]
fn managed_server_resumes_the_same_character_with_a_local_profile_name() {
    let folder = tempfile::tempdir().unwrap();
    let save = folder.path().join("dedicated.server.json");
    let mut server = service(&save);
    create(&mut server);
    let mut owner = connect(&server, "Original");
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
            None,
            AdminPassword::new(PASSWORD).unwrap(),
        )
        .is_err()
    );
    assert_eq!(std::fs::read(save).unwrap(), b"broken existing save");
}
#[test]
fn setup_fixed_driver_stops_after_its_tick_budget_without_creating_a_world() {
    let dir = tempfile::tempdir().unwrap();
    let save = dir.path().join("dedicated.server.json");
    let server = start(&save, PASSWORD, Some(3));
    sc_server::server::run_setup(server).unwrap();
    assert!(!save.exists());
    assert!(WorldLock::acquire(&save).is_ok());
}

#[test]
fn standalone_create_after_delete_creates_world_before_character_without_stale_credential() {
    use sc_transport::server_connection;
    let dir = tempfile::tempdir().unwrap();
    let save = dir.path().join("dedicated.server.json");
    let credential =
        server_connection::server_credentials(dir.path(), "127.0.0.1:1".parse().unwrap());
    let stop = Arc::new(AtomicBool::new(false));
    let mut server = Service::open(
        save,
        "127.0.0.1:0".parse().unwrap(),
        Catalog::load(Path::new("assets")).unwrap(),
        false,
        stop.clone(),
        None,
        AdminPassword::new(PASSWORD).unwrap(),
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

    let status = server_connection::inspect(address)
        .unwrap()
        .compatible()
        .cloned()
        .expect("compatible server");
    assert!(status.world.is_none());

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
    let status = server_connection::inspect(address)
        .unwrap()
        .compatible()
        .cloned()
        .expect("compatible server");
    let world_id = status.world.expect("created world").id;

    let (client, welcome) = Client::remote_with_join_password(
        address,
        ("FirstChar".into(), true, "Female2.png".into()),
        &credential,
        None,
        false,
        false,
        Some(world_id),
        None,
        None,
    )
    .unwrap();
    assert_eq!(welcome.you.name, "FirstChar");
    assert!(welcome.you.female);
    drop(client);
    let old_token = server_connection::read_token(&server_connection::world_credentials(
        dir.path(),
        world_id,
    ))
    .unwrap()
    .expect("saved resume token");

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
        if server_connection::inspect(address)
            .is_ok_and(|entry| entry.compatible().is_some_and(|s| s.world.is_none()))
        {
            break;
        }
        assert!(Instant::now() < deadline, "server did not return to lobby");
        std::thread::sleep(Duration::from_millis(10));
    }

    assert!(matches!(
        server_connection::manage(address, &credential, authenticate(None, PASSWORD)),
        Ok(ManagementReply::Authenticated(status)) if status.world.is_none()
    ));
    let join_password = "new join password";
    server_connection::manage(
        address,
        &credential,
        Action::Create {
            settings: Box::new(Settings {
                join_access: sc_world::server_management::JoinAccess::PasswordRequired,
                ..settings()
            }),
            password: PASSWORD.into(),
            join_password: Some(join_password.into()),
        },
    )
    .unwrap();
    let join = |password| {
        Client::remote_with_join_password(
            address,
            ("SecondChar".into(), false, "Male1.png".into()),
            &credential,
            None,
            false,
            false,
            None,
            password,
            None,
        )
    };
    assert!(matches!(join(None), Err(error) if error == "ui-server-join-password-required"));
    let (client, welcome) = join(Some(join_password.into())).unwrap();
    assert_eq!(welcome.you.name, "SecondChar");
    assert!(!welcome.you.female);
    let new_token = server_connection::read_token(&server_connection::world_credentials(
        dir.path(),
        welcome.world_id,
    ))
    .unwrap()
    .expect("new resume token");
    assert_ne!(new_token, old_token);
    drop(client);

    stop.store(true, Ordering::Release);
    driver.join().unwrap();
}

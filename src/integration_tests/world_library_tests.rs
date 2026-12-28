use sc_client::client::Client;
use sc_world::{
    protocol::Intent,
    world_browser::Settings,
    world_rules::Mode,
};
use sc_server::{
    server::WorldLock,
    world_library::Library,
};
use std::{fs, time::Duration};
fn catalog() -> sc_world::catalog::Catalog {
    sc_world::catalog::Catalog::load(std::path::Path::new("assets")).unwrap()
}
fn settings(name: &str, mode: u8, seed: &str) -> Settings {
    Settings {
        name: name.into(),
        seed: seed.into(),
        mode,
        original_version: "2.4".into(),
        ..Default::default()
    }
}

#[test]
fn world_library_empty_menu_and_invalid_creation_do_not_write() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("does-not-exist");
    let library = Library { root: root.clone() };
    assert!(library.list().unwrap().is_empty());
    let mut client = Client::dormant();
    client.queue(Intent::Save);
    client.shutdown().unwrap();
    assert!(!root.exists());
    for invalid in [
        settings(" invalid", 2, "42"),
        settings("Valid", 5, "42"),
        Settings {
            terrain: 2,
            ..settings("Flat", 2, "42")
        },
        Settings {
            terrain: 3,
            ..settings("Flat", 1, "42")
        },
        Settings {
            terrain: 4,
            ..settings("Mode", 0, "42")
        },
        Settings {
            terrain_level: 253,
            ..settings("Height", 0, "42")
        },
        Settings {
            shore: 1.1,
            ..settings("Shore", 0, "42")
        },
        Settings {
            terrain_block: 18,
            ..settings("Surface", 0, "42")
        },
        Settings {
            ocean_block: 8,
            ..settings("Ocean", 0, "42")
        },
        Settings {
            island: [201.; 2],
            ..settings("Island", 0, "42")
        },
        Settings {
            biome: 0.34,
            ..settings("Biome", 0, "42")
        },
        Settings {
            temperature: -17.,
            ..settings("Cold", 2, "42")
        },
        Settings {
            humidity: f32::NAN,
            ..settings("Wet", 2, "42")
        },
        Settings {
            sea_level: 17,
            ..settings("Sea", 0, "42")
        },
        settings("Valid", 2, &"🌊".repeat(33)),
        Settings {
            starting_position: 2,
            ..settings("Valid", 2, "42")
        },
    ] {
        assert!(
            library
                .create(invalid, None, &std::collections::BTreeSet::new(), catalog(), 42)
                .is_err()
        );
    }
    assert!(!root.exists());
}

#[test]
fn legacy_flat_settings_match_authority_and_reject_non_default_level() {
    use sc_sim::authority::{Config, Core};
    use sc_world::world_rules::Rules;
    let dir = tempfile::tempdir().unwrap();
    let cfg = Config {
        natural_spawning: false,
        seed: 42,
        flat: true,
        survival: true,
        save: dir.path().join("world.server.json"),
        source: None,
    };
    let mut core = Core::open(cfg.clone(), catalog()).unwrap();
    sc_server::dedicated::RuleOverrides::default()
        .apply(&mut core, None, true)
        .unwrap();
    let settings = core.simulation.terrain().continent();
    assert!(settings.flat());
    assert_eq!(settings.shore, 0.);
    assert_eq!(core.rules().continent, settings);
    core.simulation
        .set_world_rules(Some(Rules::default()))
        .unwrap();
    assert_eq!(core.rules().continent, settings);
    let mut invalid = Rules::default();
    invalid.continent.terrain_level += 1;
    assert_eq!(
        core.simulation
            .set_world_rules(Some(invalid.clone()))
            .unwrap_err(),
        "Saved terrain mode mismatch"
    );
    assert_eq!(
        Core::new_world(cfg, catalog(), invalid).err().unwrap(),
        "Saved terrain mode mismatch"
    );
}

#[test]
fn continent_settings_survive_edits_and_generate_new_chunks_after_reload() {
    use bevy::math::IVec2;
    use sc_world::geography::Geography;
    let dir = tempfile::tempdir().unwrap();
    let library = Library { root: dir.path().into() };
    let form = Settings {
        temperature: 16.,
        humidity: -16.,
        biome: 0.33,
        sea_level: 16,
        ..settings("Coast", 0, "42")
    };
    let rules = form.validate_supported().unwrap();
    let cat = catalog();
    let (mut core, lease) = library
        .create(form.clone(), None, &std::collections::BTreeSet::new(), cat.clone(), 42)
        .unwrap();
    let path = core.storage.save.clone();
    assert_eq!(core.simulation.terrain().continent(), rules.continent);
    assert!(core.simulation.free_spawn().unwrap()[1] > 80.);
    drop(core);
    drop(lease);

    let draft = library.properties(&path, &cat).unwrap();
    assert_eq!(Settings::from_rules(&draft.rules, draft.seed.clone()), form);
    let mut edited = form;
    edited.temperature = 0.;
    assert!(edited.edited_rules(&draft.rules).is_err());
    let mut invalid = draft.rules.clone();
    invalid.continent.sea_level = 0;
    assert!(library.apply_properties(&draft, invalid, None, &cat).is_err());
    let mut renamed = draft.rules.clone();
    renamed.name = "Harbor".into();
    library.apply_properties(&draft, renamed, None, &cat).unwrap();

    let (mut core, _lease) = library.load(&path, cat).unwrap();
    let key = IVec2::splat(-40);
    let seed = core.simulation.seed();
    let geo = Geography::new(seed, rules.continent);
    let default = Geography::new(seed, Default::default());
    assert_ne!(geo.ridge(0., 0.), default.ridge(0., 0.));
    let expected = sc_world::generation::continent(&geo, seed, key);
    let (_, chunk) = core.local_chunk(key);
    assert_eq!(chunk.climate, expected.climate);
    assert!(chunk.climate.contains(&(15, 0)));
    assert!(!chunk.mesh_changes(&expected).columns.contains(&true));
    assert_eq!(chunk.id(0, 80, 0), 18);
    assert_eq!(chunk.id(0, 81, 0), 0);
}

#[test]
fn terrain_modes_persist_and_cannot_be_replaced() {
    use bevy::math::IVec2;
    let dir = tempfile::tempdir().unwrap();
    let library = Library {
        root: dir.path().into(),
    };
    let cat = catalog();
    for terrain in 1..=3 {
        let form = Settings {
            terrain,
            island: [100., 200.],
            terrain_level: 72,
            shore: 0.25,
            terrain_block: 3,
            ocean_block: 92,
            ..settings("Coast", 0, "42")
        };
        let (mut core, lease) = library
        .create(form.clone(), None, &std::collections::BTreeSet::new(), cat.clone(), 42)
        .unwrap();
        assert_eq!(core.simulation.flat(), terrain >= 2);
        let path = core.storage.save.clone();
        let key = IVec2::new(50, 50);
        let (_, chunk) = core.local_chunk(key);
        assert_eq!(
            core.simulation.terrain().shore_distance(800, 800) < 0.,
            terrain != 2
        );
        if terrain >= 2 {
            assert_eq!(chunk.id(0, 72, 0), if terrain == 2 { 3 } else { 92 });
        }
        drop(core);
        drop(lease);
        let draft = library.properties(&path, &cat).unwrap();
        assert_eq!(Settings::from_rules(&draft.rules, draft.seed.clone()), form);
        let mut rules = draft.rules.clone();
        rules.continent.island[0] = 50.;
        assert!(library.apply_properties(&draft, rules, None, &cat).is_err());
        let mut renamed = draft.rules.clone();
        renamed.name = "Renamed".into();
        library
            .apply_properties(&draft, renamed, None, &cat)
            .unwrap();
        let (mut core, _lease) = library.load(&path, cat.clone()).unwrap();
        assert!(
            !core
                .local_chunk(key)
                .1
                .mesh_changes(&chunk)
                .columns
                .contains(&true)
        );
    }
}

#[test]
fn world_text_limits_and_seed_conversion() -> Result<(), Box<dyn std::error::Error>> {
    let text = "中文🌍!".repeat(8);
    let mut form = settings(&text, 2, &text);
    let rules = form.validate_supported()?;
    let saved = serde_json::to_value(&form)?;
    assert_eq!(saved["WorldName"], text);
    assert_eq!(saved["WorldSeedString"], text);
    let loaded: Settings = serde_json::from_value(saved)?;
    assert_eq!(loaded, form);
    loaded.validate_saved(&rules)?;
    for (year_days, year) in [(10., 0.125), (24., -0.1), (24., 1.), (24., f32::NAN)] {
        let invalid = Settings { year_days, year, ..form.clone() };
        assert!(invalid.validate_supported().is_err());
    }
    let mut changed = form.clone();
    changed.name.push('界');
    assert!(changed.validate_supported().is_err());
    assert!(!changed.modify_status(&form).apply_enabled);
    form.seed.push('🌍');
    assert!(!form.new_status(false).play_visible);
    assert!(form.validate_supported().is_err());
    assert_eq!(settings("Seed", 2, "中😀").generator_seed(999), 5_033_811);
    assert_eq!(settings("Seed", 2, "42").generator_seed(999), 1552);
    assert_eq!(settings("Seed", 2, "0").generator_seed(999), 0);
    assert_eq!(settings("Seed", 2, "").generator_seed(u64::MAX), u32::MAX);
    Ok(())
}

#[test]
fn world_library_authoritative_exit_reload_and_exclusive_handoff() {
    let directory = tempfile::tempdir().unwrap();
    let library = Library {
        root: directory.path().into(),
    };
    let (core, lease) = library
        .create(settings("Alpha", 2, "42"), None, &std::collections::BTreeSet::new(), catalog(), 999)
        .unwrap();
    let path = core.storage.save.clone();
    assert!(path.ends_with("Worlds/World/world.server.json"));
    assert_eq!(core.simulation.seed(), 1552);
    assert!(WorldLock::acquire(&path).is_err());
    assert!(library.load(&path, catalog()).is_err());
    assert!(library.delete(&library.list().unwrap()[0]).is_err());
    let (host, io, resume, local_mods) = sc_server::server::start_local_with_lock(core, None, lease, &Default::default()).unwrap();
    let (mut client, welcome) = Client::connect_local(host, io, None, resume, local_mods).unwrap();
    let owner = client.id;
    assert_eq!(welcome.rules.name, "Alpha");
    assert_eq!(welcome.rules.mode, Mode::Survival);
    // Still the same lease after handing the loaded Core into the actual ServerApp.
    assert!(WorldLock::acquire(&path).is_err());
    // A queued ordinary command must be acknowledged and saved before Goodbye.
    assert!(library.delete(&library.list().unwrap()[0]).is_err());
    let fish = welcome.you.inventory.slots[1];
    assert_eq!((fish.value, fish.count), (162, 1));
    client.queue(Intent::Input(sc_world::protocol::Input {
        selected: 1,
        ..client.input.clone()
    }));
    client.queue(Intent::Drop {
        slot: 1,
        expected: fish,
    });
    client.queue(Intent::HotbarSize { slots: 7 });
    client.shutdown().unwrap();
    assert!(!client.connected);
    let stored: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(stored["version"], sc_sim::authority::SAVE_VERSION);
    assert_eq!(stored["local_owner"], owner);
    assert_eq!(stored["world_settings"]["WorldSeedString"], "42");
    assert!(
        stored["players"][owner.to_string()]["view"]["acknowledged"]
            .as_u64()
            .unwrap()
            >= 5
    );
    assert_eq!(
        stored["players"][owner.to_string()]["view"]["inventory"]["slots"][1]["count"],
        0
    );
    let pickables = stored["pickables"]["items"].as_array().unwrap();
    assert_eq!(pickables.len(), 1);
    assert_eq!(pickables[0]["value"], 162);
    assert_eq!(pickables[0]["count"], 1);
    let (loaded, lease) = library.load(&path, catalog()).unwrap();
    assert_eq!(loaded.simulation.seed(), 1552);
    assert_eq!(loaded.rules().name, "Alpha");
    let (host, io, resume, local_mods) = sc_server::server::start_local_with_lock(loaded, None, lease, &Default::default()).unwrap();
    let (mut resumed, welcome) = Client::connect_local(host, io, None, resume, local_mods).unwrap();
    assert_eq!(resumed.id, owner);
    assert_eq!(
        welcome.you.inventory,
        serde_json::from_value(stored["players"][owner.to_string()]["view"]["inventory"].clone())
            .unwrap()
    );
    resumed.shutdown().unwrap();
    let entries = library.list().unwrap();
    assert_eq!(entries.len(), 1);
    assert!(entries[0].has_owner);
    assert!(entries[0].error.is_none());
    let (beta, lease) = library
        .create(settings("Beta", 0, "0"), None, &std::collections::BTreeSet::new(), catalog(), 999)
        .unwrap();
    assert!(
        beta.storage
            .save
            .ends_with("Worlds/World1/world.server.json")
    );
    assert_eq!(beta.simulation.seed(), 0);
    let (host, io, resume, local_mods) = sc_server::server::start_local_with_lock(beta, None, lease, &Default::default()).unwrap();
    let (mut creative, welcome) = Client::connect_local(host, io, None, resume, local_mods).unwrap();
    assert!(welcome.you.inventory.creative);
    creative.shutdown().unwrap();
    assert_eq!(library.list().unwrap().len(), 2);
}

#[test]
fn world_library_lists_corruption_without_replacing_it_and_enforces_capacity() {
    let directory = tempfile::tempdir().unwrap();
    let library = Library {
        root: directory.path().into(),
    };
    let path = directory.path().join("legacy.server.json");
    fs::write(&path, b"not json").unwrap();
    let entries = library.list().unwrap();
    assert_eq!(entries.len(), 1);
    assert!(entries[0].error.is_some());
    assert!(library.load(&path, catalog()).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"not json");
    for index in 1..30 {
        fs::write(
            directory.path().join(format!("broken-{index}.server.json")),
            b"not json",
        )
        .unwrap();
    }
    assert!(
        library
            .create(settings("Thirty First", 2, "42"), None, &std::collections::BTreeSet::new(), catalog(), 999)
            .is_err()
    );
    assert!(!directory.path().join("Worlds").exists());
    assert_eq!(fs::read(&path).unwrap(), b"not json");
}

#[test]
fn world_library_rejects_settings_drift_and_unsupported_versions() {
    let directory = tempfile::tempdir().unwrap();
    let library = Library {
        root: directory.path().into(),
    };
    let (core, lease) = library
        .create(settings("Stable", 3, "42"), None, &std::collections::BTreeSet::new(), catalog(), 999)
        .unwrap();
    let path = core.storage.save.clone();
    drop(core);
    drop(lease);
    let mut saved: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    saved["world_settings"]["GameMode"] = 0.into();
    fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
    assert!(library.load(&path, catalog()).is_err());
    saved["world_settings"]["GameMode"] = 3.into();
    for version in [1, 2, 15, sc_sim::authority::SAVE_VERSION + 1] {
        saved["version"] = version.into();
        let bytes = serde_json::to_vec(&saved).unwrap();
        fs::write(&path, &bytes).unwrap();
        assert!(library.list().unwrap()[0].error.is_some());
        assert!(library.load(&path, catalog()).is_err());
        assert!(library.properties(&path, &catalog()).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
    // Deleted selections must fail, never generate a new world at the old path.
    fs::remove_file(&path).unwrap();
    assert!(library.load(&path, catalog()).is_err());
    assert!(!path.exists());
}

#[test]
fn world_library_two_tcp_clients_use_created_save_and_release_it_on_exit() {
    use sc_world::protocol::{ClientMessage, ServerMessage, VERSION};
    use sc_transport::transport::ClientIo;
    let directory = tempfile::tempdir().unwrap();
    let library = Library {
        root: directory.path().into(),
    };
    let mut form = settings("Network", 1, "42");
    form.friendly_fire = false;
    form.biome = 1.5;
    form.sea_level = 3;
    let (core, lease) = library
        .create(form, None, &std::collections::BTreeSet::new(), catalog(), 999)
        .unwrap();
    let path = core.storage.save.clone();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let (host, io, resume, local_mods) = sc_server::server::start_local_with_lock(core, Some(address), lease, &Default::default()).unwrap();
    let (mut owner, welcome) = Client::connect_local(host, io, None, resume, local_mods).unwrap();
    assert!(!welcome.rules.friendly_fire);
    assert_eq!(welcome.replica(&catalog()).continent().ocean_level(), 67);
    let mut peers = Vec::new();
    let mut ids = std::collections::BTreeSet::new();
    for name in ["LAN One", "LAN Two"] {
        let mut io = ClientIo::connect(address).unwrap();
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
        let deadline = std::time::Instant::now() + Duration::from_secs(4);
        let mut joined = false;
        while std::time::Instant::now() < deadline && !joined {
            for message in io.receive().unwrap() {
                if let ServerMessage::Welcome {
                    rules,
                    player,
                    seed,
                    ..
                } = message
                {
                    assert_eq!(rules.mode, Mode::Harmless);
                    assert!(!rules.friendly_fire);
                    assert_eq!(rules.continent, welcome.rules.continent);
                    assert_eq!(rules.continent.biome, 1.5);
                    assert_eq!(seed, 1552);
                    assert!(ids.insert(player));
                    joined = true;
                }
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        assert!(joined);
        peers.push(io);
    }
    assert!(!ids.contains(&owner.id));
    assert!(library.load(&path, catalog()).is_err());
    for peer in &mut peers {
        peer.send(&ClientMessage::Goodbye).unwrap();
    }
    owner.shutdown().unwrap();
    let (loaded, _lease) = library.load(&path, catalog()).unwrap();
    assert_eq!(loaded.simulation.player_count(), 3);
    assert!(loaded.simulation.connected().is_empty());
    assert!(!loaded.rules().friendly_fire);
}

#[test]
fn world_library_failed_exit_save_is_reported_and_server_still_releases_lease() {
    let directory = tempfile::tempdir().unwrap();
    let library = Library {
        root: directory.path().into(),
    };
    let (core, lease) = library
        .create(settings("Failure", 2, "42"), None, &std::collections::BTreeSet::new(), catalog(), 999)
        .unwrap();
    let path = core.storage.save.clone();
    let (host, io, resume, local_mods) = sc_server::server::start_local_with_lock(core, None, lease, &Default::default()).unwrap();
    let (mut client, _) = Client::connect_local(host, io, None, resume, local_mods).unwrap();
    // Private fault injection at the filesystem boundary, not the simulation:
    // atomic rename cannot replace a directory with a saved world file.
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert!(client.shutdown().is_err());
    assert!(!client.connected);
    assert!(WorldLock::acquire(&path).is_ok());
}

#[test]
fn client_world_enforces_join_password_caches_it_and_recovers_after_rotation() {
    use sc_transport::server_connection;
    use sc_world::server_management::JoinAccess;

    let directory = tempfile::tempdir().unwrap();
    let library = Library {
        root: directory.path().into(),
    };
    let mut form = settings("LanSecret", 2, "42");
    form.join_access = JoinAccess::PasswordRequired;
    let (core, lease) = library
        .create(form, Some("secret1"), &std::collections::BTreeSet::new(), catalog(), 999)
        .unwrap();
    let path = core.storage.save.clone();
    let world_id = core.online.as_ref().expect("world id").id;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let (host, io, resume, local_mods) = sc_server::server::start_local_with_lock(core, Some(address), lease, &Default::default()).unwrap();
    let (mut owner, _) = Client::connect_local(host, io, None, resume, local_mods).unwrap();

    let guest_dir = tempfile::tempdir().unwrap();
    let creds = server_connection::server_credentials(guest_dir.path(), address);
    let world_creds = server_connection::world_credentials(guest_dir.path(), world_id);

    let status = server_connection::inspect(address).unwrap();
    let info = status.compatible().unwrap().world.as_ref().unwrap();
    assert!(!info.managed);
    let entry = &library.list().unwrap()[0];
    assert_eq!(entry.join_access, JoinAccess::PasswordRequired);
    assert_eq!(info.rules.join_access, entry.join_access);
    assert_eq!(info.save, Some(entry.summary()));
    let modified = entry.saved.duration_since(std::time::UNIX_EPOCH).unwrap();
    assert_eq!(entry.summary().saved_unix_seconds, modified.as_secs() as i64);
    use sc_world::server_management::Action;
    for request in [
        Action::Authenticate {
            world: Some(world_id),
            password: "secret1".into(),
        },
        Action::ListCharacters {
            world: world_id,
            password: "secret1".into(),
        },
        Action::DeleteSavedCharacter {
            world: world_id,
            password: "secret1".into(),
            id: 1,
        },
        Action::Edit {
            set_year: false,
            world: world_id,
            rules: info.rules.clone(),
            password: "secret1".into(),
            join_password: None,
        },
        Action::DeleteWorld {
            world: world_id,
            password: "secret1".into(),
        },
    ] {
        assert_eq!(
            server_connection::manage(address, &creds, request).unwrap_err(),
            "ui-server-management-unavailable"
        );
    }

    // Without password -> required.
    let err = Client::remote_with_join_password(
        address,
        ("Guest".into(), false, String::new()),
        &creds,
        None,
        false,
        false,
        Some(world_id),
        None,
        None,
    )
    .err()
    .expect("password required");
    assert_eq!(err, "ui-server-join-password-required");

    // Wrong password -> invalid.
    let err = Client::remote_with_join_password(
        address,
        ("Guest".into(), false, String::new()),
        &creds,
        None,
        false,
        false,
        Some(world_id),
        Some("wrong99".into()),
        None,
    )
    .err()
    .expect("wrong password");
    assert_eq!(err, "ui-server-join-password-invalid");

    // Wait past per-IP 1s join failure cooldown, then join with correct password.
    std::thread::sleep(Duration::from_millis(1050));
    let (mut guest, welcome) = Client::remote_with_join_password(
        address,
        ("Guest".into(), false, String::new()),
        &creds,
        None,
        false,
        false,
        Some(world_id),
        Some("secret1".into()),
        None,
    )
    .unwrap();
    let guest_id = welcome.you.id;
    assert_eq!(
        server_connection::read_join_password(&creds).as_deref(),
        Some("secret1")
    );
    assert!(server_connection::read_token(&creds).unwrap().is_none());
    guest.shutdown().unwrap();

    // Rejoin without passing password -> uses cached join password and resumes character.
    let token = server_connection::read_token(&world_creds).unwrap();
    let profile = server_connection::manage(
        address,
        &creds,
        Action::InspectCharacter {
            world: world_id,
            token: token.clone().unwrap(),
        },
    )
    .unwrap();
    assert!(
        matches!(profile, sc_world::server_management::ManagementReply::Character(Some(actor))
        if actor.id == guest_id && actor.name == "Guest")
    );
    let (mut guest2, welcome2) = Client::remote_with_join_password(
        address,
        ("Guest".into(), false, String::new()),
        &creds,
        token.clone(),
        false,
        false,
        Some(world_id),
        None,
        None,
    )
    .unwrap();
    assert_eq!(welcome2.you.id, guest_id);
    guest2.shutdown().unwrap();
    owner.shutdown().unwrap();

    // Host rotates the join password and reopens on a new port.
    let draft = library.properties(&path, &catalog()).unwrap();
    library
        .apply_properties(&draft, draft.rules.clone(), Some("secret2"), &catalog())
        .unwrap();
    let (core, lease) = library.load(&path, catalog()).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address2 = listener.local_addr().unwrap();
    drop(listener);
    let (host, io, resume, local_mods) = sc_server::server::start_local_with_lock(core, Some(address2), lease, &Default::default()).unwrap();
    let (mut owner2, _) = Client::connect_local(host, io, None, resume, local_mods).unwrap();

    // Cached old password fails and gets cleared automatically.
    let err = Client::remote_with_join_password(
        address2,
        ("Guest".into(), false, String::new()),
        &creds,
        token.clone(),
        false,
        false,
        Some(world_id),
        None,
        None,
    )
    .err()
    .expect("stale cached password rejected");
    assert_eq!(err, "ui-server-join-password-invalid");
    assert!(server_connection::read_join_password(&creds).is_none());

    // Supplying the new password resumes the same character on the new port.
    std::thread::sleep(Duration::from_millis(1050));
    let (mut guest3, welcome3) = Client::remote_with_join_password(
        address2,
        ("Guest".into(), false, String::new()),
        &creds,
        token,
        false,
        false,
        Some(world_id),
        Some("secret2".into()),
        None,
    )
    .unwrap();
    assert_eq!(welcome3.you.id, guest_id);
    guest3.shutdown().unwrap();
    owner2.shutdown().unwrap();
}

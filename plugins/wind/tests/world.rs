use sc_server::{server::Runtime, world_library::Library};
use sc_world::{
    catalog::Catalog,
    extensions::{self, Capabilities, INCOMPATIBLE},
    protocol::{ClientMessage, ServerMessage, VERSION},
    server_management::JoinAccess,
    world_browser::Settings,
    world_rules::Rules,
};

fn hello(capabilities: Capabilities) -> ClientMessage {
    ClientMessage::Hello {
        version: VERSION,
        capabilities,
        name: "Player".into(),
        token: None,
        update_name: false,
        female: false,
        skin: String::new(),
        join_password: None,
    }
}

#[test]
fn plugin_rules_survive_world_edits_and_control_admission() -> Result<(), Box<dyn std::error::Error>>
{
    extensions::register(&[sc_wind::ENABLED]);
    let dir = tempfile::tempdir()?;
    let library = Library {
        root: dir.path().into(),
    };
    let catalog = Catalog::load(&sc_server::dedicated::find_assets()?)?;
    let form = Settings {
        name: "World".into(),
        original_version: "2.4".into(),
        ..Settings::default()
    };
    let required = Capabilities::from([("wind.enabled".into(), 1)]);
    assert_eq!(form.extensions, required);
    let (core, lease) = library.create(form, None, catalog.clone(), 0)?;
    let path = core.storage.save.clone();
    let mut server = Runtime::with_lock(core, None, Default::default(), None, lease)?;
    for offered in [
        Capabilities::new(),
        Capabilities::from([("wind.enabled".into(), 2)]),
    ] {
        let mut io = server.attach_local();
        io.send(&hello(offered))?;
        server.poll_io();
        assert!(
            matches!(io.receive()?.first(), Some(ServerMessage::Error(e)) if e == INCOMPATIBLE)
        );
    }
    assert_eq!(server.core.simulation.player_count(), 0);
    let mut io = server.attach_local();
    io.send(&hello(required.clone()))?;
    server.poll_io();
    assert!(
        matches!(io.receive()?.first(), Some(ServerMessage::Welcome {rules, ..}) if rules.extensions == required)
    );
    assert!(
        matches!(server.core.world_state(), ServerMessage::WorldState {rules, ..} if rules.extensions == required)
    );
    drop(server);

    let draft = library.properties(&path, &catalog)?;
    let original = Settings::from_rules(&draft.rules, draft.seed.as_str().into());
    let mut edited = original.clone();
    sc_wind::ENABLED.toggle(&mut edited.extensions);
    assert!(!sc_wind::ENABLED.enabled(&edited.extensions));
    assert_eq!(original.weather, edited.weather);
    assert!(edited.modify_status(&original).apply_enabled);
    assert!(edited.validate_saved(&draft.rules).is_err());
    library.apply_properties(&draft, edited.rules()?, None, &catalog)?;
    let save: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
    for key in ["world_settings", "world_rules"] {
        assert!(save[key].get("extensions").is_none());
    }
    let (loaded, _) = library.load(&path, catalog)?;
    assert_eq!(loaded.rules(), edited.rules()?);
    assert!(loaded.check_client(VERSION, &Capabilities::new()).is_ok());
    Ok(())
}

#[test]
fn absent_fields_stay_absent_and_unknown_settings_round_trip()
-> Result<(), Box<dyn std::error::Error>> {
    extensions::register(&[sc_wind::ENABLED]);
    let vanilla = serde_json::to_value(hello(Capabilities::new()))?;
    assert!(vanilla["Hello"].get("capabilities").is_none());
    let ClientMessage::Hello { capabilities, .. } = serde_json::from_value(vanilla)? else {
        unreachable!()
    };
    assert!(capabilities.is_empty());
    for access in JoinAccess::ALL {
        let original = Rules {
            name: "World".into(),
            join_access: access,
            ..Rules::default()
        };
        let form = Settings::from_rules(&original, "0".into());
        let data = serde_json::to_value(&form)?;
        assert_eq!(
            data.get("JoinAccess").is_none(),
            access == JoinAccess::Allowed
        );
        let restored: Settings = serde_json::from_value(data)?;
        assert_eq!(restored.rules()?, original);
        assert_eq!(
            serde_json::from_value::<Rules>(serde_json::to_value(&original)?)?,
            original
        );
    }
    let mut rules: Rules = serde_json::from_str(r#"{"name":"Legacy"}"#)?;
    assert!(rules.extensions.is_empty());
    rules.extensions.insert("other.enabled".into(), 3);
    let mut form = Settings::from_rules(&rules, "42".into());
    form.friendly_fire = !form.friendly_fire;
    let edited = form.validate_supported()?;
    assert_eq!(edited.extensions, rules.extensions);
    assert!(extensions::validate_edit(&rules.extensions, &edited.extensions).is_ok());
    assert!(extensions::validate_edit(&rules.extensions, &Capabilities::new()).is_err());
    assert!(extensions::validate_edit(&Capabilities::new(), &rules.extensions).is_err());
    Ok(())
}

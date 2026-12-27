use sc_server::{server::Runtime, world_library::Library};
use sc_sim::authority::Core;
use sc_world::{
    catalog::Catalog,
    extensions::{self, Capabilities, INCOMPATIBLE},
    protocol::{ClientMessage, ExtensionSnapshot, HZ, Input, Intent, ServerMessage, VERSION},
    server_management::JoinAccess,
    world_browser::Settings,
    world_rules::{Mode, Rules},
};

fn hello(capabilities: Capabilities) -> ClientMessage {
    handshake("Player", None, capabilities)
}

fn handshake(name: &str, token: Option<String>, capabilities: Capabilities) -> ClientMessage {
    ClientMessage::Hello {
        version: VERSION,
        capabilities,
        name: name.into(),
        token,
        update_name: false,
        female: false,
        skin: String::new(),
        join_password: None,
    }
}

fn create(
    mode: Mode,
) -> Result<(tempfile::TempDir, Library, Catalog, Runtime), Box<dyn std::error::Error>> {
    sc_sim::simulation::register_authority_plugins(&[sc_wind::ENABLED], sc_wind::authority);
    let dir = tempfile::tempdir()?;
    let library = Library {
        root: dir.path().into(),
    };
    let catalog = Catalog::load(&sc_server::dedicated::find_assets()?)?;
    let form = Settings {
        name: "World".into(),
        original_version: "2.4".into(),
        mode: mode as u8,
        ..Settings::default()
    };
    assert_eq!(
        form.extensions,
        Capabilities::from([("wind.enabled".into(), 1)])
    );
    let (core, lease) = library.create(form, None, &std::collections::BTreeSet::new(), catalog.clone(), 0)?;
    let server = Runtime::with_lock(core, None, Default::default(), None, lease)?;
    Ok((dir, library, catalog, server))
}

fn state(core: &Core) -> Result<(u64, &ExtensionSnapshot), &'static str> {
    Ok(core.simulation.effects().ok_or("Missing plugin")?.state())
}

#[test]
fn plugin_rules_survive_world_edits_and_control_admission() -> Result<(), Box<dyn std::error::Error>>
{
    let (_dir, library, catalog, mut server) = create(Mode::Survival)?;
    let path = server.core.storage.save.clone();
    let required = Capabilities::from([("wind.enabled".into(), 1)]);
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

fn snapshots(messages: &[ServerMessage]) -> Vec<&ExtensionSnapshot> {
    messages
        .iter()
        .filter_map(|message| match message {
            ServerMessage::ExtensionSnapshot(state) => Some(state),
            _ => None,
        })
        .collect()
}

#[test]
fn authority_syncs_transitions_and_reconnects_without_persisting_effects()
-> Result<(), Box<dyn std::error::Error>> {
    let (_dir, library, catalog, mut server) = create(Mode::Creative)?;
    let path = server.core.storage.save.clone();
    let mut io = server.attach_local();
    io.send(&hello(extensions::capabilities()))?;
    server.poll_io();
    let welcome = io.receive()?;
    let [ServerMessage::Welcome { player, .. }] = welcome.as_slice() else {
        return Err("Expected welcome without extension traffic".into());
    };
    let id = *player;
    let trigger = || Intent::ExtensionCommand(sc_wind::ENABLED.id.into());
    let tick = server.core.tick();
    server.core.simulation.time_mut().weather.enabled = false;
    let input = Intent::Input(Input {
        active: true,
        ..Default::default()
    });
    io.send(&ClientMessage::Command {
        sequence: 1,
        tick,
        intent: input,
    })?;
    server.cycle();
    assert!(snapshots(&io.receive()?).is_empty());
    let tick = server.core.tick();
    let mut rules = server.core.rules();
    rules.mode = Mode::Survival;
    server.core.simulation.set_world_rules(Some(rules.clone())).unwrap();
    assert!(server.core.command(id, 2, tick, trigger()).is_err());
    rules.mode = Mode::Creative;
    sc_wind::ENABLED.toggle(&mut rules.extensions);
    server.core.simulation.set_world_rules(Some(rules.clone())).unwrap();
    assert!(server.core.command(id, 3, tick, trigger()).is_err());
    sc_wind::ENABLED.toggle(&mut rules.extensions);
    server.core.simulation.set_world_rules(Some(rules.clone())).unwrap();
    assert!(
        server
            .core
            .command(id, 4, tick, Intent::ExtensionCommand("unknown".into()))
            .is_err()
    );
    assert_eq!(state(&server.core)?.0, 0);

    let owner = server.core.player(id).ok_or("Missing player")?;
    let position = owner.body.as_ref().ok_or("No body")?.position;
    io.send(&ClientMessage::Command {
        sequence: 5,
        tick,
        intent: trigger(),
    })?;
    server.cycle();
    let messages = io.receive()?;
    let updates = snapshots(&messages);
    assert_eq!(updates.len(), 1);
    let snapshot = updates[0];
    let regions: Vec<sc_wind::WindRegion> =
        serde_json::from_value(snapshot[sc_wind::ENABLED.id].clone())?;
    assert_eq!(regions.len(), 1);
    let region = regions[0];
    assert_eq!(region.center, position);
    assert_eq!(region.start_tick, tick);
    assert!((5 * HZ as u64..=30 * HZ as u64).contains(&(region.end_tick - tick)));
    assert!(server.core.command(id, 6, tick, trigger()).is_err());
    let owner = server.core.player(id).ok_or("Missing player")?;
    assert!(owner.view.vitals.target < owner.vitals.target);
    assert_eq!(owner.view.vitals.temperature, owner.vitals.temperature);
    assert_eq!(owner.saved().view.vitals.target, owner.vitals.target);
    server.core.save()?;
    for _ in 0..16 {
        server.cycle();
        assert!(snapshots(&io.receive()?).is_empty());
    }

    let mut resume = None;
    for _ in 0..2 {
        let mut other = server.attach_local();
        other.send(&handshake("Second", resume, extensions::capabilities()))?;
        server.poll_io();
        let replies = other.receive()?;
        assert_eq!(snapshots(&replies), [snapshot]);
        let Some(ServerMessage::Welcome { token, .. }) = replies.first() else {
            return Err("Missing welcome".into());
        };
        resume = Some(token.clone());
        other.send(&ClientMessage::Goodbye)?;
        server.poll_io();
    }
    server.core.simulation.set_tick(region.end_tick - 1);
    server.cycle();
    assert_eq!(snapshots(&io.receive()?), [&ExtensionSnapshot::new()]);
    server.cycle();
    assert!(snapshots(&io.receive()?).is_empty());
    let owner = server.core.player(id).ok_or("Missing player")?;
    assert_eq!(owner.view.vitals.target, owner.vitals.target);
    let tick = server.core.tick();
    server
        .core
        .configure_player(id, |actor| actor.view.health = 0.);
    assert!(server.core.command(id, 7, tick, trigger()).is_err());
    server
        .core
        .configure_player(id, |actor| actor.view.health = 1.);
    server.core.command(id, 8, tick, trigger())?;
    sc_wind::ENABLED.toggle(&mut rules.extensions);
    server.core.simulation.set_world_rules(Some(rules)).unwrap();
    assert!(state(&server.core)?.1.is_empty());
    assert!(server.core.simulation_error.is_none());
    drop(server);
    let (loaded, _) = library.load(&path, catalog)?;
    assert!(state(&loaded)?.1.is_empty());
    let player = loaded.player(id).ok_or("Missing saved player")?;
    assert_eq!(player.view.vitals.target, player.vitals.target);
    Ok(())
}

#[cfg(feature = "client")]
#[test]
fn wind_shortcut_uses_saved_binding_and_world_gate() -> Result<(), Box<dyn std::error::Error>> {
    use bevy::{ecs::system::RunSystemOnce, prelude::*};
    use sc_client::{
        Session,
        client::{Client, Welcome},
        options::Options,
    };
    use sc_ui_hud::time_controls::keyboard;

    let options: Options = serde_json::from_str(r#"{"keybindings":{"wind.trigger":["KeyJ"]}}"#)?;
    let mut game = Session::from_welcome(&Welcome::menu());
    game.started = true;
    game.playing = true;
    game.rules.mode = Mode::Creative;
    game.rules.extensions.clear();
    let mut client = Client::dormant();
    client.connected = true;
    let mut app = App::new();
    app.insert_resource(options)
        .insert_resource(game)
        .insert_resource(client)
        .init_resource::<ButtonInput<KeyCode>>()
        .add_plugins(sc_wind::client);

    let world = app.world_mut();
    let bindings = &world.resource::<Options>().keybindings;
    let action = bindings
        .actions()
        .find(|a| a.id == "wind.trigger")
        .ok_or("missing action")?;
    assert!(action.default_keys.is_empty());
    assert_eq!(bindings.keys(action), &[KeyCode::KeyJ]);
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyJ);
    assert!(world.run_system_once(keyboard).is_ok());
    assert!(world.resource::<Client>().pending_intents().is_empty());
    sc_wind::ENABLED.toggle(&mut world.resource_mut::<Session>().rules.extensions);
    assert!(world.run_system_once(keyboard).is_ok());
    let intents = world.resource::<Client>().pending_intents();
    assert_eq!(intents.len(), 1);
    assert!(
        matches!(intents.front(), Some(Intent::ExtensionCommand(id)) if id == sc_wind::ENABLED.id)
    );
    Ok(())
}

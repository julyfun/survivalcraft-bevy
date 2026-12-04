use super::*;
use crate::authority::{Config, Core};

fn core() -> (tempfile::TempDir, Core) {
    let directory = tempfile::tempdir().unwrap();
    let core = Core::open(
        Config {
            seed: 42,
            flat: true,
            survival: true,
            natural_spawning: false,
            save: directory.path().join("resident-players.server.json"),
            legacy: None,
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    (directory, core)
}
fn removed(
    mut bodies: RemovedComponents<PhysicalBody>,
    mut equipment: RemovedComponents<Equipment>,
    mut lives: RemovedComponents<Life>,
    mut controllers: RemovedComponents<Controller>,
) -> Vec<Entity> {
    bodies
        .read()
        .chain(equipment.read())
        .chain(lives.read())
        .chain(controllers.read())
        .collect()
}

#[test]
fn resident_input_and_inventory_phases_keep_components_buffers_and_offline_roster() {
    let (_directory, mut core) = core();
    let (first, _) = core.join("First".into(), None).unwrap();
    let (offline, _) = core.join("Offline".into(), None).unwrap();
    core.disconnect(offline);
    let ids = [first, offline];
    let identities: Vec<_> = ids
        .map(|id| {
            let player = core.player(id).unwrap();
            (id, player.entity, player.view.inventory.slots.as_ptr())
        })
        .into();
    let inactive = serde_json::to_value(core.player(offline).unwrap()).unwrap();
    core.simulation.world.run_system_cached(removed).unwrap();
    for tick in 1..=120 {
        let frame = Frame {
            tick,
            ..Default::default()
        };
        let output = core
            .simulation
            .control(
                Rules::default(),
                frame,
                controls::Pass::Commands(vec![controls::Command {
                    player: first,
                    sequence: tick,
                    tick,
                    intent: crate::protocol::Intent::Input(crate::protocol::Input {
                        active: true,
                        yaw: tick as f32 * 0.01,
                        ..Default::default()
                    }),
                }]),
                Input::active([first]),
            )
            .unwrap();
        assert!(output.commands.0[0].2.is_ok());
        let output = core
            .simulation
            .inventory_changes(
                Rules::default(),
                Frame {
                    tick,
                    ..Default::default()
                },
                inventories::Batch {
                    players: Input::active([first]),
                    stores: Vec::new(),
                    requests: vec![inventories::Request {
                        player: first,
                        operation: inventories::Operation::Inspect,
                    }],
                },
                &mut core.catalog,
            )
            .unwrap();
        assert!(output.events.0[0].is_ok());
        assert!(core.player(first).unwrap().inspecting_stats);
        assert_eq!(core.player(first).unwrap().view.acknowledged, tick);
        for &(id, entity, buffer) in &identities {
            let player = core.player(id).unwrap();
            assert_eq!(player.entity, entity);
            assert_eq!(player.view.inventory.slots.as_ptr(), buffer);
            assert_eq!(
                core.simulation.world.get::<Simulated>(entity).is_some(),
                id == first
            );
        }
        assert!(
            core.simulation
                .world
                .run_system_cached(removed)
                .unwrap()
                .is_empty()
        );
    }
    assert_eq!(
        serde_json::to_value(core.player(offline).unwrap()).unwrap(),
        inactive
    );
    assert!(!core.simulation.has_player_loans());
    core.save().unwrap();
    let restored = Core::open(core.config.clone(), core.catalog.clone()).unwrap();
    assert_eq!(restored.simulation.player_count(), 2);
    assert_eq!(restored.player(first).unwrap().view.acknowledged, 120);
}

#[test]
fn native_player_loan_cannot_publish_partial_save_or_replace_resident_roster() {
    let (_directory, mut core) = core();
    let (id, _) = core.join("Owner".into(), None).unwrap();
    core.save().unwrap();
    let before = std::fs::read(&core.config.save).unwrap();
    let entity = core.player(id).unwrap().entity;
    let inventory = core.player(id).unwrap().view.inventory.slots.as_ptr();
    let actor = core.simulation.detach_player(id).unwrap().unwrap();
    assert!(core.simulation.world.get_entity(entity).is_ok());
    assert!(core.simulation.has_player_loans());
    assert!(core.save().is_err());
    assert_eq!(std::fs::read(&core.config.save).unwrap(), before);
    assert!(core.simulation.restore_players(BTreeMap::new()).is_err());
    core.simulation.return_player(actor, true).unwrap();
    assert_eq!(core.player(id).unwrap().entity, entity);
    assert_eq!(
        core.player(id).unwrap().view.inventory.slots.as_ptr(),
        inventory
    );
    assert!(!core.simulation.has_player_loans());
    assert!(
        core.simulation
            .configure_player(id, |p| p.view.id = id + 1)
            .is_err()
    );
    assert_eq!(core.player(id).unwrap().entity, entity);
    assert!(core.player(id + 1).is_none());
    core.save().unwrap();
    let restored = Core::open(core.config.clone(), core.catalog.clone()).unwrap();
    assert_eq!(restored.simulation.player_count(), 1);
    assert_eq!(
        restored.player(id).unwrap().token,
        core.player(id).unwrap().token
    );
}

#[test]
fn failed_participant_setup_restores_hidden_players_and_connection_markers() {
    let (_directory, mut core) = core();
    let (id, _) = core.join("Owner".into(), None).unwrap();
    let entity = core.player(id).unwrap().entity;
    core.spawn_creature("Cow_Brown", Vec3::new(4.5, 65., 4.5), 0., 2.)
        .unwrap();
    let scope = core.simulation.enter_players(Input::active([])).unwrap();
    assert!(core.player(id).is_none());
    assert!(core.simulation.enter_creatures_with_players(
        scope, residents::CreatureInput::Scene(Vec::new()), false,
    ).is_err());
    assert_eq!(core.player(id).unwrap().entity, entity);
    assert!(core.simulation.world.get::<Simulated>(entity).is_some());
    assert!(!core.simulation.has_player_loans());
}

#[test]
fn resident_action_callbacks_keep_components_and_reject_mid_action_saves_even_without_loans() {
    let (_directory, mut core) = core();
    let (id, _) = core.join("Owner".into(), None).unwrap();
    core.simulation
        .configure_player(id, |actor| actor.input.active = true)
        .unwrap();
    core.save().unwrap();
    let before = std::fs::read(&core.config.save).unwrap();
    let entity = core.player(id).unwrap().entity;
    let inventory = core.player(id).unwrap().view.inventory.slots.as_ptr();
    core.simulation.world.run_system_cached(removed).unwrap();
    core.simulation
        .begin_player_action(
            Frame::default(),
            Rules::default(),
            player_actions::Owner::Resident(id),
            weapons::Randoms::default(),
        )
        .unwrap();
    let call = core
        .simulation
        .player_action_step(&mut core.world, &mut core.catalog, None)
        .unwrap()
        .unwrap();
    assert!(matches!(
        call.operation,
        player_actions::Operation::Interact
    ));
    assert_eq!(call.player, id);
    assert!(core.simulation.player_action_active());
    assert!(!core.simulation.has_player_loans());
    assert_eq!(core.player(id).unwrap().entity, entity);
    assert_eq!(
        core.player(id).unwrap().view.inventory.slots.as_ptr(),
        inventory
    );
    assert!(core.save().is_err());
    assert_eq!(std::fs::read(&core.config.save).unwrap(), before);
    let resume = call
        .reply
        .respond(Err("Publication failed".into()), call.randoms);
    assert!(
        core.simulation
            .player_action_step(&mut core.world, &mut core.catalog, Some(resume))
            .is_err()
    );
    let output = core.simulation.finish_player_action().unwrap();
    assert_eq!(output.error.as_deref(), Some("Publication failed"));
    assert!(!core.simulation.player_action_active());
    assert!(!core.simulation.has_player_loans());
    assert_eq!(core.player(id).unwrap().entity, entity);
    assert_eq!(
        core.player(id).unwrap().view.inventory.slots.as_ptr(),
        inventory
    );
    assert!(
        core.simulation
            .world
            .run_system_cached(removed)
            .unwrap()
            .is_empty()
    );
    // The native adapter reports the failed publication before any subsequent save.
    core.simulation_error = output.error;
    assert!(core.save().is_err());
    assert_eq!(std::fs::read(&core.config.save).unwrap(), before);
}

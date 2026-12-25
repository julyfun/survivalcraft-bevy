use super::*;
use crate::authority::{Config, Core};

#[test]
fn pause_statistics_are_owner_scoped_paginated_and_persist_across_respawn() {
    use sc_world::player_statistics::{DEATHS_PER_PAGE, Death};

    let (_directory, mut core) = core();
    let (owner, _) = core.join("Owner".into(), None).unwrap();
    let (observer, _) = core.join("Observer".into(), None).unwrap();
    let entity = core.player(owner).unwrap().entity;
    let mut player = core
        .simulation
        .world
        .get_mut::<CharacterValues>(entity)
        .unwrap();
    player.statistics.blocks_placed = 2;
    player.deaths = (0..=DEATHS_PER_PAGE)
        .map(|day| Death {
            day: day as f64,
            cause: "Test".into(),
        })
        .collect();
    core.simulation
        .respawn_player(owner, [0., 68., 0.], 42, true)
        .unwrap();
    core.save().unwrap();
    let core = Core::open(core.launch_config(), core.simulation.catalog().clone()).unwrap();
    let page = |id, offset| match core.pause_statistics(id, 7, offset).unwrap() {
        ServerMessage::PauseStatistics {
            request: 7,
            offset: start,
            summary,
            deaths,
            more,
        } => {
            assert_eq!(start, offset);
            (summary, deaths, more)
        }
        other => panic!("Unexpected statistics response {other:?}"),
    };
    let (summary, deaths, more) = page(owner, 0);
    let summary = summary.unwrap();
    assert_eq!(summary.lifetime.blocks_placed, 2);
    assert_eq!(summary.lifetime.respawns, 1);
    assert_eq!(summary.lifetime.first_spawn, Some(0.));
    assert_eq!(deaths.len(), DEATHS_PER_PAGE);
    assert!(more);
    let (summary, deaths, more) = page(owner, DEATHS_PER_PAGE);
    assert!(summary.is_none());
    assert_eq!(deaths[0].day, DEATHS_PER_PAGE as f64);
    assert!(!more);
    let (summary, deaths, more) = page(observer, 0);
    assert_eq!(summary.unwrap().lifetime.blocks_placed, 0);
    assert!(deaths.is_empty());
    assert!(!more);
}

fn core() -> (tempfile::TempDir, Core) {
    let directory = tempfile::tempdir().unwrap();
    let core = Core::open(
        Config {
            seed: 42,
            flat: true,
            survival: true,
            natural_spawning: false,
            save: directory.path().join("resident-players.server.json"),
            source: None,
        },
        Catalog::load(std::path::Path::new("assets")).unwrap(),
    )
    .unwrap();
    (directory, core)
}
#[test]
fn online_limit_counts_connections_including_resumes() {
    let (_directory, mut core) = core();
    let mut rules = core.rules();
    rules.max_players = 1;
    core.simulation.set_world_rules(Some(rules)).unwrap();
    let (first, token) = core.join("First".into(), None).unwrap();
    assert_eq!(core.join("Second".into(), None).unwrap_err(), "Server is full");
    core.disconnect(first);
    let (second, _) = core.join("Second".into(), None).unwrap();
    assert_eq!(core.join("First".into(), Some(&token)).unwrap_err(), "Server is full");
    core.disconnect(second);
    assert_eq!(core.join("First".into(), Some(&token)).unwrap().0, first);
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
                    intent: sc_world::protocol::Intent::Input(sc_world::protocol::Input {
                        active: true,
                        yaw: tick as f32 * 0.01,
                        ..Default::default()
                    }),
                }]),
                Input::Residents,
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
                    players: Input::Residents,
                    stores: Vec::new(),
                    requests: vec![inventories::Request {
                        player: first,
                        operation: inventories::Operation::Inspect,
                    }],
                },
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
    core.save().unwrap();
    let restored = Core::open(core.launch_config(), core.simulation.catalog().clone()).unwrap();
    assert_eq!(restored.simulation.player_count(), 2);
    assert_eq!(restored.player(first).unwrap().view.acknowledged, 120);
}

#[derive(Resource)]
struct RosterProbe {
    identities: BTreeMap<PlayerId, Entity>,
    connected: BTreeSet<PlayerId>,
    observed: BTreeSet<&'static str>,
}

fn watch_roster(
    world: &mut World,
    schedule: impl bevy::ecs::schedule::ScheduleLabel,
    name: &'static str,
) {
    world
        .resource_mut::<bevy::ecs::schedule::Schedules>()
        .get_mut(schedule)
        .unwrap()
        .add_systems(
            move |ids: Res<Identities>,
                  connected: Res<ConnectedPlayers>,
                  active: Query<Has<Simulated>>,
                  mut probe: ResMut<RosterProbe>| {
                assert_eq!(ids.players, probe.identities, "{name}");
                assert_eq!(connected.0, probe.connected, "{name}");
                for (&id, &entity) in &probe.identities {
                    assert_eq!(
                        active.get(entity).unwrap(),
                        probe.connected.contains(&id),
                        "{name}"
                    );
                }
                probe.observed.insert(name);
            },
        );
}

#[test]
fn live_phase_schedules_keep_the_connected_and_offline_roster_visible() {
    let (_directory, mut core) = core();
    let (online, _) = core.join("Online".into(), None).unwrap();
    let (offline, _) = core.join("Offline".into(), None).unwrap();
    core.disconnect(offline);
    let saved_offline = serde_json::to_value(core.player(offline).unwrap()).unwrap();
    let furnace = IVec3::new(2, 65, 2);
    core.edit(furnace - IVec3::Y, 3);
    core.edit(furnace, 64);
    core.simulation.set_natural_spawning(true);
    *core.simulation.population_state_mut() = Some(sc_world::natural_population::State::new(
        core.simulation.seed(),
    ));

    let world = &mut core.simulation.world;
    let identities = world.resource::<Identities>().players.clone();
    world.insert_resource(RosterProbe {
        identities,
        connected: BTreeSet::from([online]),
        observed: BTreeSet::new(),
    });
    watch_roster(world, controls::CommandStep, "commands");
    watch_roster(world, timeflow::TimeStep, "clock");
    watch_roster(world, actors::ActorsStep, "actors");
    watch_roster(world, items::PickupStep, "pickups");
    watch_roster(world, inventories::processing::FurnaceStep, "furnaces");
    watch_roster(world, fires::FireStep, "fire");
    watch_roster(world, campfires::CampfireStep, "campfires");
    watch_roster(world, life::LifeStep, "health");
    watch_roster(world, inventories::InventoryStep, "inventory");
    watch_roster(world, weapons::WeaponStep, "weapons");
    watch_roster(world, physiology::ConditionsStep, "physiology");
    watch_roster(world, population::PopulationStep, "population");
    watch_roster(world, storms::StormStep, "storms");
    watch_roster(world, ignition::IgnitionStep, "ignition");

    core.command(
        online,
        1,
        core.tick(),
        sc_world::protocol::Intent::InspectStats,
    )
    .unwrap();
    core.command(
        online,
        2,
        core.tick(),
        sc_world::protocol::Intent::Input(sc_world::protocol::Input {
            active: true,
            ..Default::default()
        }),
    )
    .unwrap();
    core.step();
    assert!(
        core.simulation_error.is_none(),
        "{:?}",
        core.simulation_error
    );
    assert_eq!(
        core.simulation.world.resource::<RosterProbe>().observed,
        BTreeSet::from([
            "commands",
            "clock",
            "actors",
            "pickups",
            "furnaces",
            "fire",
            "campfires",
            "health",
            "inventory",
            "weapons",
            "physiology",
            "population",
            "storms",
            "ignition"
        ])
    );
    assert_eq!(
        serde_json::to_value(core.player(offline).unwrap()).unwrap(),
        saved_offline
    );
}

#[test]
fn course_edit_preserves_resident_player_and_rejects_identity_changes_atomically() {
    let (_directory, mut core) = core();
    let (id, _) = core.join("Owner".into(), None).unwrap();
    let (offline, _) = core.join("Offline".into(), None).unwrap();
    core.disconnect(offline);
    let entity = core.player(id).unwrap().entity;
    let world = &mut core.simulation.world;
    world.get_mut::<MotorControl>(entity).unwrap().0.yaw = 1.25;
    world.get_mut::<IntegrationResult>(entity).unwrap().initial = [2., 3., 4.];
    world.run_system_cached(removed).unwrap();

    let invalid = core.simulation.configure_player(id, |actor| {
        actor.view.id = offline;
        actor.view.level = 9.;
    });
    assert!(invalid.is_err());
    assert_eq!(core.player(id).unwrap().view.level, 1.);
    assert_eq!(core.player(offline).unwrap().view.level, 1.);
    core.simulation
        .configure_player(id, |actor| actor.view.level = 3.)
        .unwrap();
    core.simulation
        .configure_player(offline, |actor| actor.view.level = 4.)
        .unwrap();
    assert_eq!(core.player(id).unwrap().view.level, 3.);
    assert_eq!(core.player(id).unwrap().entity, entity);
    assert_eq!(core.player(offline).unwrap().view.level, 4.);
    assert_eq!(core.simulation.connected(), &BTreeSet::from([id]));

    let offline_entity = core.player(offline).unwrap().entity;
    let world = &mut core.simulation.world;
    assert!(world.get::<Simulated>(entity).is_some());
    assert!(world.get::<Simulated>(offline_entity).is_none());
    assert_eq!(world.get::<MotorControl>(entity).unwrap().0.yaw, 1.25);
    assert_eq!(
        world.get::<IntegrationResult>(entity).unwrap().initial,
        [2., 3., 4.]
    );
    assert!(world.run_system_cached(removed).unwrap().is_empty());

    core.save().unwrap();
    let reopened = Core::open(core.launch_config(), core.simulation.catalog().clone()).unwrap();
    assert_eq!(reopened.player(id).unwrap().view.level, 3.);
    assert_eq!(reopened.player(offline).unwrap().view.level, 4.);
}

#[test]
fn failed_fixture_setup_keeps_resident_players_and_connection_markers() {
    let (_directory, mut core) = core();
    let (id, _) = core.join("Owner".into(), None).unwrap();
    let entity = core.player(id).unwrap().entity;
    core.spawn_creature("Cow_Brown", Vec3::new(4.5, 65., 4.5), 0., 2.)
        .unwrap();
    let scope = core.simulation.enter_players(Input::Residents).unwrap();
    assert_eq!(core.player(id).unwrap().entity, entity);
    assert!(core.simulation.enter_creatures_with_players(
        scope, residents::CreatureInput::Scene(Vec::new()), false,
    ).is_err());
    assert_eq!(core.player(id).unwrap().entity, entity);
    assert!(core.simulation.world.get::<Simulated>(entity).is_some());
}

#[test]
fn resident_actions_keep_components_and_a_failed_action_preserves_the_save() {
    let (_directory, mut core) = core();
    let (id, _) = core.join("Owner".into(), None).unwrap();
    core.simulation
        .configure_player(id, |actor| actor.input.active = true)
        .unwrap();
    let entity = core.player(id).unwrap().entity;
    let inventory = core.player(id).unwrap().view.inventory.slots.as_ptr();
    core.simulation.world.run_system_cached(removed).unwrap();

    core.tick_player_action(id);
    assert!(core.simulation_error.is_none());
    assert_eq!(core.player(id).unwrap().entity, entity);
    assert_eq!(
        core.player(id).unwrap().view.inventory.slots.as_ptr(),
        inventory
    );
    assert!(!core.simulation.player_action_active());
    assert!(
        core.simulation
            .world
            .run_system_cached(removed)
            .unwrap()
            .is_empty()
    );
    core.save().unwrap();
    let before = std::fs::read(&core.storage.save).unwrap();

    let controller = core
        .simulation
        .world
        .entity_mut(entity)
        .take::<Controller>()
        .unwrap();
    core.tick_player_action(id);
    core.simulation.world.entity_mut(entity).insert(controller);
    assert_eq!(
        core.simulation_error.as_deref(),
        Some("Action policy components are missing")
    );
    assert!(!core.simulation.player_action_active());
    assert_eq!(core.player(id).unwrap().entity, entity);
    assert_eq!(
        core.player(id).unwrap().view.inventory.slots.as_ptr(),
        inventory
    );
    assert!(core.save().is_err());
    assert_eq!(std::fs::read(&core.storage.save).unwrap(), before);
}

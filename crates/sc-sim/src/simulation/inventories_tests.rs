use super::*;
use crate::simulation::tests::fixture;

fn slots(from: usize, to: usize, source: Slot, target: Slot) -> Transfer {
    Transfer {
        from,
        to,
        source,
        target,
        single: false,
        split: false,
    }
}
fn enqueue(app: &mut App, player: PlayerId, operation: Operation) {
    app.world_mut()
        .resource_mut::<Requests>()
        .0
        .push(Request { player, operation });
}
fn execute(app: &mut App) -> Vec<Result<bool, String>> {
    app.world_mut().run_schedule(InventoryStep);
    std::mem::take(&mut app.world_mut().resource_mut::<Events>().0)
}
fn sample(value: u32, count: u32) -> Slot {
    Slot { value, count }
}

#[test]
fn ecs_inventory_shared_chest_commands_reject_the_losing_stale_observation() {
    let (mut app, mut actor) = fixture();
    let cell = [1, 65, 0];
    actor.open_bench = Some(cell);
    let mut second = actor.clone();
    second.view.id = 2;
    let first = spawn_player(app.world_mut(), actor, true).unwrap();
    let second = spawn_player(app.world_mut(), second, true).unwrap();
    let mut chest = sc_world::chest::Chest::new(19, 42);
    let address = crafting_table::RESULT;
    let chest_slot = chest.index(address).unwrap();
    chest.add(chest_slot, 9, 4);
    let store = spawn_store(
        app.world_mut(),
        Store {
            cell,
            level: 1.,
            contents: Contents::Chest(chest),
        },
    )
    .unwrap();
    for player in [1, 2] {
        enqueue(
            &mut app,
            player,
            Operation::Transfer {
                bench: Some(BenchTarget { cell, identity: 19 }),
                slots: slots(address, 0, sample(9, 4), Slot::default()),
            },
        );
    }
    let results = execute(&mut app);
    assert_eq!(results[0], Ok(true));
    assert_eq!(
        results[1].as_ref().unwrap_err(),
        "Container slots changed; refresh the container"
    );
    assert_eq!(
        app.world()
            .get::<Equipment>(first)
            .unwrap()
            .inventory
            .slot(0),
        sample(9, 4)
    );
    assert_eq!(
        app.world()
            .get::<Equipment>(second)
            .unwrap()
            .inventory
            .slot(0),
        Slot::default()
    );
    let Contents::Chest(chest) = &app.world().get::<Store>(store).unwrap().contents else {
        panic!()
    };
    assert_eq!(chest.slot(chest_slot), Slot::default());
    assert_eq!(app.world().get::<CharacterValues>(first).unwrap().statistics.items_crafted, 0);
    assert!(app.world().resource::<Requests>().0.is_empty());
}

#[test]
fn ecs_inventory_personal_recipe_consumption_and_remains_match_the_original_stores() {
    let (mut app, mut actor) = fixture();
    crate::simulation::tests::wood_recipe(&mut app.world_mut().resource_mut::<Catalog>(), 10.);
    actor.view.level = 20.;
    actor.view.inventory.add_slot(0, 9, 3);
    actor.open_bench = Some([99, 65, 99]);
    actor.crossbow_drag = Some(4);
    let mut expected_bag = actor.view.inventory.clone();
    let mut expected_table = actor.view.personal_crafting.clone();
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    let first = slots(0, 26, sample(9, 3), Slot::default());
    {
        let mut oracle = crafting_table::Stores {
            bag: &mut expected_bag,
            table: &mut expected_table,
            catalog: app.world().resource::<Catalog>(),
            level: 20.,
        };
        assert!(oracle.transfer(first.from, first.to, first.single, first.split));
    }
    enqueue(
        &mut app,
        1,
        Operation::Transfer {
            bench: None,
            slots: first,
        },
    );
    assert_eq!(execute(&mut app), [Ok(true)]);
    let result = expected_table.slot(expected_table.result_index());
    assert_eq!(result, sample(21, 12));
    {
        let mut oracle = crafting_table::Stores {
            bag: &mut expected_bag,
            table: &mut expected_table,
            catalog: app.world().resource::<Catalog>(),
            level: 20.,
        };
        assert!(oracle.transfer(35, 1, false, false));
    }
    enqueue(
        &mut app,
        1,
        Operation::Transfer {
            bench: None,
            slots: slots(35, 1, result, Slot::default()),
        },
    );
    assert_eq!(execute(&mut app), [Ok(true)]);
    let equipment = app.world().get::<Equipment>(entity).unwrap();
    assert_eq!(equipment.inventory.slots, expected_bag.slots);
    assert_eq!(equipment.personal_crafting, expected_table);
    assert_eq!(equipment.inventory.slot(1), sample(21, 4));
    assert_eq!(app.world().get::<CharacterValues>(entity).unwrap().statistics.items_crafted, 4);
    assert_eq!(
        equipment
            .personal_crafting
            .slot(equipment.personal_crafting.remains_index()),
        sample(90, 1)
    );
    let actions = app.world().get::<Actions>(entity).unwrap();
    assert_eq!(actions.open_bench, None);
    assert_eq!(actions.crossbow_drag, None);
}

#[test]
fn ecs_inventory_container_generations_open_state_and_canonical_bag_gate_transfers() {
    let (mut app, mut actor) = fixture();
    let cell = [0, 65, 1];
    actor.view.inventory.add_slot(0, 9, 4);
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    spawn_store(
        app.world_mut(),
        Store {
            cell,
            level: 1.,
            contents: Contents::Table(crafting_table::Table::new(3, 77, 42)),
        },
    )
    .unwrap();
    let transfer = || Operation::Transfer {
        bench: Some(BenchTarget { cell, identity: 77 }),
        slots: slots(0, 26, sample(9, 4), Slot::default()),
    };
    enqueue(&mut app, 1, transfer());
    assert!(execute(&mut app)[0].is_err());
    app.world_mut()
        .get_mut::<Actions>(entity)
        .unwrap()
        .open_bench = Some(cell);
    enqueue(
        &mut app,
        1,
        Operation::Transfer {
            bench: Some(BenchTarget { cell, identity: 78 }),
            slots: slots(0, 26, sample(9, 4), Slot::default()),
        },
    );
    assert!(execute(&mut app)[0].is_err());
    enqueue(
        &mut app,
        1,
        Operation::Transfer {
            bench: Some(BenchTarget { cell, identity: 77 }),
            slots: slots(0, 26, sample(9, 99), Slot::default()),
        },
    );
    assert_eq!(
        execute(&mut app)[0].as_ref().unwrap_err(),
        "Container slots changed; refresh the container"
    );
    assert_eq!(
        app.world()
            .get::<Equipment>(entity)
            .unwrap()
            .inventory
            .slot(0),
        sample(9, 4)
    );
    enqueue(&mut app, 1, transfer());
    assert_eq!(execute(&mut app), [Ok(true)]);
    assert_eq!(
        app.world()
            .get::<Equipment>(entity)
            .unwrap()
            .inventory
            .slot(0),
        Slot::default()
    );
}

#[test]
fn ecs_inventory_ammunition_processing_and_split_keep_distinct_semantics() {
    let (mut app, mut actor) = fixture();
    actor.view.inventory.add_slot(0, 192, 4);
    actor.view.inventory.add_slot(1, 191, 1);
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    let mut split = slots(0, 1, sample(192, 4), sample(191, 1));
    split.split = true;
    enqueue(&mut app, 1, Operation::Move(split));
    assert!(execute(&mut app)[0].is_err());
    enqueue(
        &mut app,
        1,
        Operation::Move(slots(0, 1, sample(192, 4), sample(191, 1))),
    );
    assert_eq!(execute(&mut app), [Ok(true)]);
    let inventory = &app.world().get::<Equipment>(entity).unwrap().inventory;
    assert_eq!(inventory.slot(0), sample(192, 3));
    assert_eq!(inventory.slot(1), sample(191 | (16 << 14), 1));
    enqueue(
        &mut app,
        1,
        Operation::Move(slots(0, 1, sample(192, 4), sample(191, 1))),
    );
    assert!(execute(&mut app)[0].is_err());
}

#[test]
fn ecs_inventory_crossbow_drag_is_owned_by_actions_and_close_works_after_death() {
    use sc_world::weapon_editor::CrossbowAction;
    let (mut app, mut actor) = fixture();
    actor.view.inventory.add_slot(0, 200, 1);
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    enqueue(
        &mut app,
        1,
        Operation::Crossbow {
            slot: 0,
            expected: sample(200, 1),
            action: CrossbowAction::Pull(8),
        },
    );
    assert_eq!(
        execute(&mut app)[0].as_ref().unwrap_err(),
        "Crossbow pull has not begun"
    );
    for action in [
        CrossbowAction::Begin,
        CrossbowAction::Pull(8),
        CrossbowAction::Pull(15),
        CrossbowAction::Release,
    ] {
        let expected = app
            .world()
            .get::<Equipment>(entity)
            .unwrap()
            .inventory
            .slot(0);
        let value = sc_world::weapon_editor::transition(expected.value, action).unwrap();
        enqueue(
            &mut app,
            1,
            Operation::Crossbow {
                slot: 0,
                expected,
                action,
            },
        );
        assert_eq!(execute(&mut app), [Ok(true)]);
        assert_eq!(
            app.world()
                .get::<Equipment>(entity)
                .unwrap()
                .inventory
                .slot(0),
            sample(value, 1)
        );
    }
    app.world_mut().get_mut::<Life>(entity).unwrap().health = 0.;
    {
        let mut actions = app.world_mut().get_mut::<Actions>(entity).unwrap();
        actions.crossbow_drag = Some(0);
        actions.open_bench = Some([0, 65, 0]);
        actions.inspecting_stats = true;
    }
    enqueue(&mut app, 1, Operation::Equip { slot: 1, item: 200 });
    enqueue(&mut app, 1, Operation::Close);
    app.world_mut().run_schedule(AuthorityStep);
    let results = std::mem::take(&mut app.world_mut().resource_mut::<Events>().0);
    assert_eq!(results[0].as_ref().unwrap_err(), "Player is dead");
    assert_eq!(results[1], Ok(false));
    let actions = app.world().get::<Actions>(entity).unwrap();
    assert!(
        actions.open_bench.is_none()
            && actions.crossbow_drag.is_none()
            && !actions.inspecting_stats
    );
}

#[test]
fn ecs_inventory_creative_commands_respect_server_mode_and_open_container() {
    let (mut app, mut actor) = fixture();
    actor.view.inventory = sc_world::inventory::Inventory::creative();
    actor.view.inventory.slots[0] = sample(9, 1);
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    enqueue(
        &mut app,
        1,
        Operation::CreativePage {
            category: 0,
            page: usize::MAX,
        },
    );
    assert_eq!(
        execute(&mut app)[0].as_ref().unwrap_err(),
        "Creative inventory is unavailable"
    );
    app.world_mut().resource_mut::<Rules>().survival = false;
    enqueue(
        &mut app,
        1,
        Operation::CreativePage {
            category: 0,
            page: usize::MAX,
        },
    );
    assert_eq!(execute(&mut app), [Ok(true)]);
    assert_eq!(
        app.world().get::<Equipment>(entity).unwrap().inventory.page,
        sc_world::creative::pages(0).saturating_sub(1)
    );
    app.world_mut()
        .get_mut::<Actions>(entity)
        .unwrap()
        .open_bench = Some([1, 65, 0]);
    enqueue(
        &mut app,
        1,
        Operation::CreativeMove(slots(0, 1, sample(9, 1), Slot::default())),
    );
    assert!(execute(&mut app)[0].is_err());
    assert_eq!(
        app.world()
            .get::<Equipment>(entity)
            .unwrap()
            .inventory
            .slot(0),
        sample(9, 1)
    );
}

#[test]
fn ecs_inventory_parameter_edits_use_owned_slots_and_preserve_creative_replacement_rules() {
    use sc_world::electric_parameter::{Kind, Parameter};
    for creative in [false, true] {
        for (parameter, value) in [
            (Parameter::Scalar(Kind::Voltage, 9), 138),
            (Parameter::Scalar(Kind::Delay, 31), 224),
            (
                Parameter::Piston(sc_electric::piston::PistonSettings {
                    max_extension: 3,
                    pull_count: 4,
                    speed: 1,
                }),
                237,
            ),
        ] {
            let (mut app, mut actor) = fixture();
            if creative {
                actor.view.inventory = sc_world::inventory::Inventory::creative();
            }
            actor.view.inventory.add_slot(0, value, 3);
            let expected = actor.view.inventory.slot(0);
            let entity = spawn_player(app.world_mut(), actor, true).unwrap();
            for _ in 0..2 {
                enqueue(
                    &mut app,
                    1,
                    Operation::Parameter {
                        slot: 0,
                        expected,
                        parameter,
                    },
                );
            }
            let results = execute(&mut app);
            assert_eq!(results[0], Ok(true));
            assert_eq!(
                results[1].as_ref().unwrap_err(),
                &parameter.error("changed")
            );
            let current = app
                .world()
                .get::<Equipment>(entity)
                .unwrap()
                .inventory
                .slot(0);
            assert_eq!(Parameter::read(current.value), Some(parameter));
            assert_eq!(
                current.count,
                if creative {
                    sc_world::creative::COUNT
                } else {
                    1
                }
            );
            enqueue(
                &mut app,
                1,
                Operation::Parameter {
                    slot: 0,
                    expected: current,
                    parameter,
                },
            );
            assert_eq!(execute(&mut app), [Ok(false)]);
        }
    }
}

#[test]
fn ecs_inventory_inspection_closes_container_and_drag_sessions_on_the_owned_entity() {
    let (mut app, mut actor) = fixture();
    actor.open_bench = Some([0, 65, 1]);
    actor.crossbow_drag = Some(0);
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    enqueue(&mut app, 1, Operation::Inspect);
    assert_eq!(execute(&mut app), [Ok(false)]);
    let actions = app.world().get::<Actions>(entity).unwrap();
    assert!(actions.inspecting_stats);
    assert!(actions.open_bench.is_none() && actions.crossbow_drag.is_none());
    app.world_mut().get_mut::<Life>(entity).unwrap().health = 0.;
    enqueue(&mut app, 1, Operation::Close);
    assert_eq!(execute(&mut app), [Ok(false)]);
    assert!(!app.world().get::<Actions>(entity).unwrap().inspecting_stats);
}

#[test]
fn ecs_inventory_adapter_moves_all_container_variants_and_restores_rejected_transactions() {
    for kind in 0..3 {
        let (app, mut actor) = fixture();
        let catalog = app.world().resource::<Catalog>().clone();
        let catalog_storage = std::ptr::from_ref(&catalog.creatures.bodies["Player"]);
        actor.view.inventory.add_slot(0, 9, 4);
        actor.body = None;
        let bag_storage = actor.view.inventory.slots.as_ptr();
        let personal_storage = actor.view.personal_crafting.slots.as_ptr();
        let cell = [1, 65, 0];
        actor.open_bench = Some(cell);
        let contents = match kind {
            0 => Contents::Chest(sc_world::chest::Chest::new(77, 42)),
            1 => Contents::Table(crafting_table::Table::new(3, 77, 42)),
            _ => Contents::Furnace(sc_world::furnace::Furnace::new(2, 77, 42)),
        };
        let original = match &contents {
            Contents::Chest(c) => serde_json::to_value(c).unwrap(),
            Contents::Table(c) => serde_json::to_value(c).unwrap(),
            Contents::Furnace(c) => serde_json::to_value(c).unwrap(),
        };
        let mut world = AuthorityWorld::new().unwrap();
        world.set_catalog(catalog);
        let output = world
            .inventory_changes(
                Rules::default(),
                Frame::default(),
                Batch {
                    players: (BTreeMap::from([(1, actor)])).into(),
                    stores: vec![Store {
                        cell,
                        level: 1.,
                        contents,
                    }],
                    requests: vec![Request {
                        player: 1,
                        operation: Operation::Transfer {
                            bench: Some(BenchTarget { cell, identity: 78 }),
                            slots: slots(0, 26, sample(9, 4), Slot::default()),
                        },
                    }],
                },
            )
            .unwrap();
        assert!(output.events.0[0].is_err());
        let actor = &output.players[&1];
        assert!(actor.body.is_none());
        assert_eq!(actor.view.inventory.slots.as_ptr(), bag_storage);
        assert_eq!(
            actor.view.personal_crafting.slots.as_ptr(),
            personal_storage
        );
        assert_eq!(
            std::ptr::from_ref(&world.catalog().creatures.bodies["Player"]),
            catalog_storage
        );
        let restored = match &world.store(&cell).unwrap().contents {
            Contents::Chest(c) => serde_json::to_value(c).unwrap(),
            Contents::Table(c) => serde_json::to_value(c).unwrap(),
            Contents::Furnace(c) => serde_json::to_value(c).unwrap(),
        };
        assert_eq!(restored, original);
        assert!(world.world.resource::<Identities>().players.is_empty());
        assert_eq!(world.world.resource::<Stores>().0.len(), 1);
        let output = world
            .inventory_changes(
                Rules::default(),
                Frame::default(),
                Batch {
                    players: (output.players).into(),
                    stores: Vec::new(),
                    requests: vec![Request {
                        player: 1,
                        operation: Operation::Transfer {
                            bench: Some(BenchTarget { cell, identity: 77 }),
                            slots: slots(0, 26, sample(9, 4), Slot::default()),
                        },
                    }],
                },
            )
            .unwrap();
        assert_eq!(output.events.0, [Ok(true)]);
        assert_eq!(output.players[&1].view.inventory.slot(0), Slot::default());
        let received = match &world.store(&cell).unwrap().contents {
            Contents::Chest(c) => c.slot(0),
            Contents::Table(c) => c.slot(0),
            Contents::Furnace(c) => c.slot(0),
        };
        assert_eq!(received, sample(9, 4));
        assert_eq!(
            output.players[&1].view.inventory.slots.as_ptr(),
            bag_storage
        );
    }
}

#[test]
fn container_ports_preserve_batches_and_reject_stale_or_invalid_writes() {
    use bevy::ecs::system::RunSystemOnce;
    let (mut app, mut actor) = fixture();
    let world = app.world_mut();
    crate::simulation::tests::wood_recipe(&mut world.resource_mut::<Catalog>(), 1.);
    let chest = [1, 65, 1];
    let table = [2, 65, 1];
    let furnace = [3, 65, 1];
    for (cell, block, contents) in [
        (
            chest,
            45,
            Contents::Chest(sc_world::chest::Chest::new(1, 42)),
        ),
        (
            table,
            27,
            Contents::Table(crafting_table::Table::new(3, 2, 42)),
        ),
        (
            furnace,
            64,
            Contents::Furnace(sc_world::furnace::Furnace::new(2, 3, 42)),
        ),
    ] {
        world.resource_mut::<Terrain>().edit(cell.into(), block);
        spawn_store(
            world,
            Store {
                cell,
                level: 1.,
                contents,
            },
        )
        .unwrap();
    }
    actor.input.active = true;
    spawn_player(world, actor, true).unwrap();
    tick::add_substep_systems(&mut app, move |mut ports: ContainerPorts| {
        let target = ports.target(chest).unwrap();
        let mut port = ports.open(&target).unwrap();
        assert!(port.insert(0, sample(9, 3)));
        assert_eq!(port.extract(0, 2), Some(sample(9, 2)));
        assert_eq!(port.slot(0), Some(sample(9, 1)));

        let target = ports.target(table).unwrap();
        let mut port = ports.open(&target).unwrap();
        assert!(port.insert(0, sample(9, 2)));
        assert_eq!(port.slot(9), Some(sample(21, 8)));
        assert_eq!(port.extract(9, 3), None);
        assert_eq!(port.extract(9, 7), Some(sample(21, 4)));
        assert_eq!(port.slot(0), Some(sample(9, 1)));
        assert_eq!(port.slot(10), Some(sample(90, 1)));

        let target = ports.target(furnace).unwrap();
        let mut port = ports.open(&target).unwrap();
        assert!(port.insert(2, sample(22, 1)));
        assert_eq!(port.extract(2, 10), Some(sample(22, 1)));
    });
    let mut authority = AuthorityWorld {
        world: std::mem::take(app.world_mut()),
    };
    authority.set_natural_spawning(false);
    authority.run_authority_tick().unwrap();
    assert!(authority.save_requested());
    assert_eq!(authority.chest(&chest).unwrap().slot(0), sample(9, 1));
    authority.acknowledge_save();
    authority.reidentify_stores(7);
    authority
        .world
        .run_system_once(move |mut ports: ContainerPorts| {
            assert!(
                ports
                    .open(&BenchTarget {
                        cell: chest,
                        identity: 1
                    })
                    .is_none()
            );
            let target = ports.target(chest).unwrap();
            let mut port = ports.open(&target).unwrap();
            assert!(!port.insert(0, sample(9, u32::MAX)));
            assert!(!port.insert(0, sample(21, 1)));
            assert!(!port.insert(1, sample(0, 1)));
            assert!(!port.insert(usize::MAX, sample(9, 1)));
            assert_eq!(port.extract(0, 0), None);
            assert_eq!(port.slot(0), Some(sample(9, 1)));

            for (cell, index) in [
                (table, 9),
                (table, 10),
                (furnace, 2),
                (furnace, 3),
                (furnace, 4),
            ] {
                let target = ports.target(cell).unwrap();
                assert!(!ports.open(&target).unwrap().insert(index, sample(2, 1)));
            }
        })
        .unwrap();
    authority
        .world
        .resource_mut::<Terrain>()
        .edit(chest.into(), 0);
    authority
        .world
        .run_system_once(move |mut ports: ContainerPorts| {
            assert!(ports.target(chest).is_none());
            assert!(
                ports
                    .open(&BenchTarget {
                        cell: chest,
                        identity: 7
                    })
                    .is_none()
            );
        })
        .unwrap();
    assert!(!authority.save_requested());
}

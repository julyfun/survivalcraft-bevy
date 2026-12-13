use super::*;
use crate::simulation::tests::fixture;

fn slot(value: u32, count: u32) -> Slot {
    Slot { value, count }
}
fn enqueue(app: &mut App, operation: Operation) {
    app.world_mut()
        .resource_mut::<Requests>()
        .0
        .push(super::super::Request {
            player: 1,
            operation,
        });
}
fn step(app: &mut App) -> Vec<Result<bool, String>> {
    app.world_mut().run_schedule(InventoryStep);
    std::mem::take(&mut app.world_mut().resource_mut::<Events>().0)
}
fn objects(app: &mut App) -> Vec<sc_world::pickables::Pickable> {
    let mut query = app.world_mut().query::<&items::DroppedItem>();
    let mut items: Vec<_> = query
        .iter(app.world())
        .map(|i| (i.order, i.state.clone()))
        .collect();
    items.sort_by_key(|(order, _)| *order);
    items.into_iter().map(|(_, state)| state).collect()
}
fn request(source: WorldDropSource, index: usize, expected: Slot) -> Request {
    Request {
        source,
        index,
        expected,
        single: false,
        direction: [0., 0., -1.],
    }
}

#[test]
fn ecs_active_drop_uses_controller_selection_crouched_body_and_consumes_observation_once() {
    let (mut app, mut actor) = fixture();
    actor.view.inventory.add_slot(1, 9, 4);
    actor.input.selected = 1;
    actor.view.selected = 0;
    actor.view.yaw = 0.7;
    actor.view.pitch = -0.2;
    actor.body.as_mut().unwrap().crouch = 1.;
    let body = actor.body.as_ref().unwrap();
    let position = Vec3::from_array(body.position)
        + Vec3::Y * (body.height() * 0.66)
        + (Quat::from_rotation_y(actor.view.yaw) * Vec3::NEG_Z) * 0.25;
    let velocity =
        Quat::from_euler(EulerRot::YXZ, actor.view.yaw, actor.view.pitch, 0.) * Vec3::NEG_Z * 8.;
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    app.world_mut()
        .get_mut::<PlayerProjection>(entity)
        .unwrap()
        .0
        .position = [999.; 3];
    app.world_mut().resource_mut::<Frame>().age = 17.;
    let random = app.world().resource::<items::Pool>().0.random_state();
    for _ in 0..2 {
        enqueue(
            &mut app,
            Operation::ActiveDrop {
                slot: 1,
                expected: slot(9, 4),
            },
        );
    }
    let results = step(&mut app);
    assert_eq!(results[0], Ok(true));
    assert_eq!(
        results[1].as_ref().unwrap_err(),
        "Active inventory slot changed"
    );
    let items = objects(&mut app);
    assert_eq!(items.len(), 1);
    assert_eq!(
        (items[0].id, items[0].count, items[0].creation_time),
        (1, 4, 17.)
    );
    assert_eq!(items[0].position, position.to_array());
    assert_eq!(items[0].velocity, velocity.to_array());
    assert_eq!(
        app.world()
            .get::<Equipment>(entity)
            .unwrap()
            .inventory
            .slot(1),
        Slot::default()
    );
    assert_eq!(
        app.world().resource::<items::Pool>().0.random_state(),
        random
    );
    assert!(app.world().resource::<items::Pool>().0.items.is_empty());
}

#[test]
fn ecs_world_drop_rejects_invalid_directions_hidden_slots_and_forged_creative_sources() {
    let (mut app, mut actor) = fixture();
    assert!(actor.view.inventory.add_slot(0, 9, 4));
    assert!(actor.view.inventory.add_slot(7, 9, 3));
    actor.view.inventory.visible = 7;
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    for direction in [[0.; 3], [f32::NAN, 0., -1.], [0., 0., -2.]] {
        let mut drop = request(WorldDropSource::Bag, 0, slot(9, 4));
        drop.direction = direction;
        enqueue(&mut app, Operation::WorldDrop(drop));
    }
    enqueue(
        &mut app,
        Operation::WorldDrop(request(WorldDropSource::Bag, 7, slot(9, 3))),
    );
    enqueue(
        &mut app,
        Operation::WorldDrop(request(WorldDropSource::Creative, 0, slot(9, 4))),
    );
    enqueue(
        &mut app,
        Operation::WorldDrop(request(WorldDropSource::Bag, 0, slot(9, 40))),
    );
    assert!(step(&mut app).iter().all(Result::is_err));
    assert_eq!(
        app.world()
            .get::<Equipment>(entity)
            .unwrap()
            .inventory
            .slot(0),
        slot(9, 4)
    );
    assert_eq!(
        app.world()
            .get::<Equipment>(entity)
            .unwrap()
            .inventory
            .slot(7),
        slot(9, 3)
    );
    assert!(objects(&mut app).is_empty());
    let pool = &app.world().resource::<items::Pool>().0;
    assert!(pool.events.is_empty());
    assert_eq!(serde_json::to_value(pool).unwrap()["next_id"], 1);
}

#[test]
fn ecs_hotbar_resize_orders_hidden_drops_and_join_adoption_is_allowed_after_death() {
    let (mut app, mut actor) = fixture();
    actor.view.inventory = sc_world::inventory::Inventory::creative();
    actor.view.inventory.visible = 10;
    for (index, value) in [(7, 9), (8, 21), (9, 3)] {
        actor.view.inventory.add_slot(index, value, 1);
    }
    actor.view.selected = 9;
    actor.input.selected = 9;
    actor.body = None;
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    app.world_mut().resource_mut::<Rules>().survival = false;
    enqueue(&mut app, Operation::HotbarSize(7));
    assert_eq!(step(&mut app), [Ok(true)]);
    assert_eq!(
        app.world().get::<CharacterValues>(entity).unwrap().selected,
        6
    );
    assert_eq!(
        app.world()
            .get::<Controller>(entity)
            .unwrap()
            .input
            .selected,
        6
    );
    let items = objects(&mut app);
    assert_eq!(
        items
            .iter()
            .map(|p| (p.id, p.value, p.count))
            .collect::<Vec<_>>(),
        [(1, 9, 1), (2, 21, 1), (3, 3, 1)]
    );
    assert!(
        items
            .iter()
            .all(|p| p.position == [0.5, 65.5, 0.5] && p.velocity == [0., 0., -1.])
    );
    enqueue(&mut app, Operation::HotbarSize(7));
    assert_eq!(step(&mut app), [Ok(false)]);
    assert_eq!(objects(&mut app).len(), 3);
    enqueue(&mut app, Operation::HotbarSize(10));
    assert_eq!(step(&mut app), [Ok(true)]);
    app.world_mut().resource_mut::<Rules>().survival = true;
    enqueue(&mut app, Operation::HotbarSize(10));
    assert_eq!(
        step(&mut app)[0].as_ref().unwrap_err(),
        "Invalid hotbar capacity for this game mode"
    );
    app.world_mut().get_mut::<Life>(entity).unwrap().health = 0.;
    enqueue(&mut app, Operation::AdoptHotbar);
    assert_eq!(step(&mut app), [Ok(true)]);
    assert_eq!(
        app.world()
            .get::<Equipment>(entity)
            .unwrap()
            .inventory
            .visible,
        7
    );
}

#[test]
fn ecs_world_drop_crafting_output_respects_complete_batches_and_remains_capacity() {
    let (mut app, mut actor) = fixture();
    let catalog = &mut *app.world_mut().resource_mut::<Catalog>();
    catalog.blocks.insert(
        9,
        sc_world::catalog::Block {
            name: "Wood".into(),
            drop_id: 9,
            crafting: "wood".into(),
            tile: 0,
            collidable: true,
            friction: 1.,
            no_smooth_rise: false,
            fluid_blocker: true,
            drop_count: 1.,
            experience_count: 0.,
            required_tool: 0,
            tool_level: 0,
            ray_flags: 0,
            placeable: true,
            dig: 2,
            resilience: 1.,
            power: [1.; 3],
            in_hand: crate::simulation::tests::TEST_IN_HAND,
        },
    );
    catalog.recipes.push(sc_world::catalog::Recipe {
        identity: Some(0),
        pattern: vec![vec!["wood".into()]],
        result: 21,
        count: 4,
        remains: Some((90, 1)),
        ..Default::default()
    });
    actor.view.personal_crafting.add(0, 9, 3, catalog, 1.);
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    let mut single = request(WorldDropSource::PersonalCrafting, 4, slot(21, 12));
    single.single = true;
    enqueue(&mut app, Operation::WorldDrop(single));
    assert_eq!(
        step(&mut app)[0].as_ref().unwrap_err(),
        "No complete item batch to drop"
    );
    assert!(objects(&mut app).is_empty());
    enqueue(
        &mut app,
        Operation::WorldDrop(request(WorldDropSource::PersonalCrafting, 4, slot(21, 12))),
    );
    assert_eq!(step(&mut app), [Ok(true)]);
    let items = objects(&mut app);
    assert_eq!((items[0].value, items[0].count), (21, 4));
    let table = &app
        .world()
        .get::<Equipment>(entity)
        .unwrap()
        .personal_crafting;
    assert_eq!(table.slot(0), slot(9, 2));
    assert_eq!(table.slot(5), slot(90, 1));
    enqueue(
        &mut app,
        Operation::WorldDrop(request(WorldDropSource::PersonalCrafting, 4, slot(21, 8))),
    );
    assert!(step(&mut app)[0].is_err());
    assert_eq!(objects(&mut app).len(), 1);
}

#[test]
fn ecs_world_drop_container_sources_use_real_indices_and_generation_for_all_variants() {
    for kind in 0..3 {
        let (mut app, mut actor) = fixture();
        let cell = [1, 65, 0];
        actor.open_bench = Some(cell);
        spawn_player(app.world_mut(), actor, true).unwrap();
        let contents = match kind {
            0 => {
                let mut c = sc_world::chest::Chest::new(19, 42);
                c.add(0, 9, 3);
                Contents::Chest(c)
            }
            1 => {
                let mut c = crafting_table::Table::new(3, 19, 42);
                c.slots[0] = slot(9, 3);
                Contents::Table(c)
            }
            _ => {
                let mut c = sc_world::furnace::Furnace::new(2, 19, 42);
                c.slots[0] = slot(9, 3);
                Contents::Furnace(c)
            }
        };
        let store = spawn_store(
            app.world_mut(),
            Store {
                cell,
                level: 1.,
                contents,
            },
        )
        .unwrap();
        for (identity, index) in [(20, 0), (19, 26), (19, 0)] {
            let mut drop = request(
                WorldDropSource::Container(BenchTarget { cell, identity }),
                index,
                slot(9, 3),
            );
            drop.single = true;
            enqueue(&mut app, Operation::WorldDrop(drop));
        }
        let results = step(&mut app);
        assert!(results[0].is_err() && results[1].is_err());
        assert_eq!(results[2], Ok(true));
        assert_eq!(objects(&mut app)[0].count, 1);
        let store = app.world().get::<Store>(store).unwrap();
        let remaining = match &store.contents {
            Contents::Chest(c) => c.slot(0),
            Contents::Table(c) => c.slot(0),
            Contents::Furnace(c) => c.slot(0),
        };
        assert_eq!(remaining, slot(9, 2));
    }
}

#[test]
fn ecs_world_drop_clothing_refreshes_equipment_view_without_consuming_randomness() {
    let (mut app, mut actor) = fixture();
    actor.clothing = Some(sc_world::clothing::State::starter(42));
    let state = actor.clothing.as_ref().unwrap();
    let index = (0..4).find(|&i| state.slot(i).count > 0).unwrap();
    let expected = state.slot(index);
    let random = state.random.state();
    let entity = spawn_player(app.world_mut(), actor, true).unwrap();
    enqueue(
        &mut app,
        Operation::WorldDrop(request(WorldDropSource::Clothing, index, expected)),
    );
    assert_eq!(step(&mut app), [Ok(true)]);
    let equipment = app.world().get::<Equipment>(entity).unwrap();
    let state = equipment.clothing.as_ref().unwrap();
    assert_eq!(state.random.state(), random);
    assert_eq!(equipment.clothes, sc_world::clothing::View::from(state));
    assert!(state.valid());
    assert_eq!(objects(&mut app)[0].value, expected.value);
}

#[test]
fn ecs_drop_root_schedule_preserves_resident_pending_and_new_object_order() {
    let (mut app, mut actor) = fixture();
    actor.view.inventory.add_slot(0, 9, 4);
    spawn_player(app.world_mut(), actor, true).unwrap();
    let resident = {
        let mut pool = app.world_mut().resource_mut::<items::Pool>();
        pool.0.add(3, 1, [15., 70., 15.], Some([0.; 3]), None, 0.);
        pool.0
            .create(4, 1, [16., 70., 16.], Some([0.; 3]), None, 0.)
    };
    app.world_mut().spawn(items::DroppedItem {
        state: resident,
        order: 0,
    });
    app.world_mut().resource_mut::<Frame>().age = 2.;
    enqueue(
        &mut app,
        Operation::ActiveDrop {
            slot: 0,
            expected: slot(9, 4),
        },
    );
    app.world_mut().run_schedule(AuthorityStep);
    assert_eq!(app.world().resource::<Events>().0, [Ok(true)]);
    assert_eq!(
        objects(&mut app).iter().map(|p| p.id).collect::<Vec<_>>(),
        [2, 1, 3]
    );
    assert!(app.world().resource::<items::Pool>().0.items.is_empty());
}

#[test]
fn ecs_drop_adapter_preserves_untouched_objects_storage_events_and_saved_ids() {
    let (app, mut actor) = fixture();
    actor.body = None;
    actor.view.inventory.add_slot(0, 9, 4);
    let bag = actor.view.inventory.slots.as_ptr();
    let eye = actor.view.position;
    let catalog = app.world().resource::<Catalog>().clone();
    let mut pool = sc_world::pickables::Pickables::new(42);
    pool.add(3, 1, [10., 70., 10.], Some([0.; 3]), None, 0.);
    let mut oracle = pool.clone();
    oracle.add(9, 4, eye, Some([0., 0., -12.]), None, 10.);
    pool.items.reserve(4);
    let mut world = AuthorityWorld::new().unwrap();
    world.set_catalog(catalog);
    world.restore_pickables(pool).unwrap();
    let retained = world.pickable_entity(1);
    let output = world
        .inventory_changes(
            Rules::default(),
            Frame {
                age: 10.,
                ..Default::default()
            },
            Batch {
                players: (BTreeMap::from([(1, actor)])).into(),
                stores: vec![],
                requests: vec![super::super::Request {
                    player: 1,
                    operation: Operation::WorldDrop(request(WorldDropSource::Bag, 0, slot(9, 4))),
                }],
            },
        )
        .unwrap();
    assert_eq!(output.events.0, [Ok(true)]);
    assert_eq!(world.pickable_entity(1), retained);
    let pool = world.pickable_snapshot();
    assert_eq!(output.players[&1].view.inventory.slots.as_ptr(), bag);
    assert!(output.players[&1].body.is_none());
    assert_eq!(
        serde_json::to_value(&pool).unwrap(),
        serde_json::to_value(&oracle).unwrap()
    );
    assert_eq!(pool.events.len(), 2);
    assert!(matches!(
        pool.events[1],
        sc_world::pickables::Event::Added {
            id: 2,
            value: 9,
            ..
        }
    ));
    assert!(world.world.resource::<Identities>().players.is_empty());
    assert_eq!(
        world
            .world
            .query::<&items::DroppedItem>()
            .iter(&world.world)
            .count(),
        2
    );
}

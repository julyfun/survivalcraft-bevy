use super::*;
use crate::simulation::tests::fixture;

const CELL: [i32; 3] = [4, 65, 4];

fn change(app: &mut App, content: u32, identity: u64) {
    app.world_mut()
        .resource_mut::<Terrain>()
        .edit(IVec3::from_array(CELL), content);
    app.world_mut().resource_mut::<Requests>().0.push(Change {
        cell: CELL,
        identity,
    });
}
fn store(app: &mut App, contents: Contents) -> Entity {
    spawn_store(
        app.world_mut(),
        Store {
            cell: CELL,
            level: 1.,
            contents,
        },
    )
    .unwrap()
}

#[test]
fn ecs_container_destruction_closes_only_its_viewers_and_keeps_source_drop_order() {
    let (mut app, mut actor) = fixture();
    actor.open_bench = Some(CELL);
    actor.crossbow_drag = Some(0);
    let mut other = actor.clone();
    other.view.id = 2;
    other.open_bench = Some([5, 65, 5]);
    let first = spawn_player(app.world_mut(), actor, true).unwrap();
    let second = spawn_player(app.world_mut(), other, false).unwrap();
    let mut chest = sc_world::chest::Chest::new(17, 123);
    assert!(chest.add(0, 2, 17));
    assert!(chest.add(15, 3, 2));
    let expected = chest.clone().drop_all();
    let old = store(&mut app, Contents::Chest(chest));
    change(&mut app, 0, 18);
    app.world_mut().run_schedule(LifecycleStep);
    assert!(app.world().get_entity(old).is_err());
    assert!(!app.world().resource::<Stores>().0.contains_key(&CELL));
    let actions = app.world().get::<Actions>(first).unwrap();
    assert!(actions.open_bench.is_none() && actions.crossbow_drag.is_none());
    let other = app.world().get::<Actions>(second).unwrap();
    assert_eq!(other.open_bench, Some([5, 65, 5]));
    assert_eq!(other.crossbow_drag, Some(0));
    let world = app.world_mut();
    let mut query = world.query::<&items::DroppedItem>();
    let mut drops: Vec<_> = query.iter(world).collect();
    drops.sort_by_key(|drop| drop.order);
    assert_eq!(drops.len(), expected.len());
    for (drop, (slot, velocity)) in drops.iter().zip(expected) {
        assert_eq!(drop.state.value, slot.value);
        assert_eq!(drop.state.count, slot.count);
        assert_eq!(drop.state.velocity, velocity);
        assert_eq!(drop.state.position, [4.5, 65.5, 4.5]);
    }
    assert!(app.world().resource::<Events>().save_requested);
}

#[test]
fn ecs_furnace_lit_transition_preserves_component_identity_inventory_and_generation() {
    let (mut app, _) = fixture();
    let mut furnace = sc_world::furnace::Furnace::new(2, 71, 42);
    furnace.slots[0] = Slot { value: 2, count: 4 };
    let saved = serde_json::to_value(&furnace).unwrap();
    let entity = store(&mut app, Contents::Furnace(furnace));
    for content in [64, 65, 64] {
        change(&mut app, content, 900);
        app.world_mut().run_schedule(LifecycleStep);
        assert_eq!(app.world().resource::<Stores>().0[&CELL], entity);
        let contents = &app.world().get::<Store>(entity).unwrap().contents;
        let Contents::Furnace(furnace) = contents else {
            panic!("Furnace changed kind");
        };
        assert_eq!(serde_json::to_value(furnace).unwrap(), saved);
        assert!(!app.world().resource::<Events>().save_requested);
    }
}

#[test]
fn ecs_replacing_a_container_rejects_same_tick_stale_inventory_operations() {
    let (mut app, mut actor) = fixture();
    actor.open_bench = Some(CELL);
    actor.view.inventory.slots.fill(Slot::default());
    let player = spawn_player(app.world_mut(), actor, true).unwrap();
    let mut chest = sc_world::chest::Chest::new(71, 42);
    assert!(chest.add(0, 2, 4));
    let old = store(&mut app, Contents::Chest(chest));
    change(&mut app, 64, 72);
    app.world_mut()
        .resource_mut::<super::super::Requests>()
        .0
        .push(Request {
            player: 1,
            operation: Operation::Transfer {
                bench: Some(BenchTarget {
                    cell: CELL,
                    identity: 71,
                }),
                slots: Transfer {
                    from: 26,
                    to: 0,
                    source: Slot { value: 2, count: 4 },
                    target: Slot::default(),
                    single: false,
                    split: false,
                },
            },
        });
    app.world_mut().run_schedule(AuthorityStep);
    assert!(app.world().resource::<super::super::Events>().0[0].is_err());
    assert_eq!(
        app.world()
            .get::<Equipment>(player)
            .unwrap()
            .inventory
            .slot(0),
        Slot::default()
    );
    assert!(app.world().get_entity(old).is_err());
    let replacement = app.world().resource::<Stores>().0[&CELL];
    assert_eq!(
        app.world().get::<Store>(replacement).unwrap().identity(),
        72
    );
    assert!(matches!(
        app.world().get::<Store>(replacement).unwrap().contents,
        Contents::Furnace(_)
    ));
}

#[test]
fn ecs_new_container_generation_is_idempotent_and_tables_remain_lazy() {
    for content in [27, 45, 64, 65] {
        let (mut app, _) = fixture();
        change(&mut app, content, 71);
        app.world_mut().resource_mut::<Requests>().0.push(Change {
            cell: CELL,
            identity: 999,
        });
        app.world_mut().run_schedule(LifecycleStep);
        assert_eq!(app.world().resource::<Events>().results.len(), 2);
        assert!(
            app.world()
                .resource::<Events>()
                .results
                .iter()
                .all(Result::is_ok)
        );
        if content == 27 {
            assert!(!app.world().resource::<Stores>().0.contains_key(&CELL));
            continue;
        }
        let entity = app.world().resource::<Stores>().0[&CELL];
        let actual = app.world().get::<Store>(entity).unwrap();
        assert_eq!(actual.identity(), 71);
        let seed = (4u32 * 397) ^ 4;
        match &actual.contents {
            Contents::Chest(c) => assert_eq!(
                serde_json::to_value(c).unwrap(),
                serde_json::to_value(sc_world::chest::Chest::new(71, seed)).unwrap()
            ),
            Contents::Furnace(c) => assert_eq!(
                serde_json::to_value(c).unwrap(),
                serde_json::to_value(sc_world::furnace::Furnace::new(2, 71, seed)).unwrap()
            ),
            Contents::Table(_) => panic!("Unexpected table"),
        }
        assert!(!app.world().resource::<Events>().save_requested);
        change(&mut app, content, 1000);
        app.world_mut().run_schedule(LifecycleStep);
        assert_eq!(app.world().resource::<Stores>().0[&CELL], entity);
    }
}

#[test]
fn ecs_lifecycle_adapter_preserves_legacy_drop_rng_order_and_unrelated_residents() {
    let (mut app, mut actor) = fixture();
    actor.open_bench = Some(CELL);
    actor.crossbow_drag = Some(1);
    actor.body = None;
    let inventory_pointer = actor.view.inventory.slots.as_ptr();
    let terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    let mut chest = sc_world::chest::Chest::new(1, 123);
    assert!(chest.add(15, 2, 4));
    let mut table = sc_world::crafting_table::Table::new(3, 2, 124);
    table.slots[0] = Slot { value: 3, count: 2 };
    let mut furnace = sc_world::furnace::Furnace::new(2, 3, 125);
    furnace.slots[0] = Slot { value: 4, count: 3 };
    let mut expected_drops = chest.clone().drop_all();
    expected_drops.extend(table.clone().drop_all(&catalog));
    expected_drops.extend(furnace.clone().drop_all());
    let mut pickables = sc_world::pickables::Pickables::new(17);
    pickables.items.reserve(16);
    pickables.add(2, 1, [50., 65., 50.], Some([0.; 3]), None, 0.);
    let mut expected = pickables.clone();
    for (slot, velocity) in expected_drops {
        expected.add(
            slot.value,
            slot.count,
            [4.5, 65.5, 4.5],
            Some(velocity),
            None,
            17.,
        );
    }
    let mut authority = AuthorityWorld::new().unwrap();
    authority.set_terrain(terrain);
    authority.set_catalog(catalog);
    authority.restore_pickables(pickables).unwrap();
    let retained = authority.pickable_entity(1);
    let unrelated = spawn_store(
        &mut authority.world,
        Store {
            cell: [8, 65, 8],
            level: 1.,
            contents: Contents::Chest(Default::default()),
        },
    )
    .unwrap();
    let output = authority
        .reconcile_containers(
            Context {
                rules: Rules::default(),
                frame: Frame {
                    age: 17.,
                    ..Default::default()
                },
            },
            Batch {
                change: Change {
                    cell: CELL,
                    identity: 4,
                },
                players: (BTreeMap::from([(1, actor)])).into(),
                stores: vec![
                    Store {
                        cell: CELL,
                        level: 1.,
                        contents: Contents::Chest(chest),
                    },
                    Store {
                        cell: CELL,
                        level: 1.,
                        contents: Contents::Table(table),
                    },
                    Store {
                        cell: CELL,
                        level: 1.,
                        contents: Contents::Furnace(furnace),
                    },
                ],
            },
        )
        .unwrap();
    assert!(authority.store(&CELL).is_none());
    assert!(output.events.save_requested);
    assert!(output.players[&1].body.is_none());
    assert!(output.players[&1].open_bench.is_none());
    assert!(output.players[&1].crossbow_drag.is_none());
    assert_eq!(
        output.players[&1].view.inventory.slots.as_ptr(),
        inventory_pointer
    );
    assert_eq!(authority.pickable_entity(1), retained);
    let pickables = authority.pickable_snapshot();
    assert_eq!(
        serde_json::to_value(&pickables).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
    assert!(authority.world.get::<Store>(unrelated).is_some());
    assert_eq!(authority.world.resource::<Stores>().0.len(), 1);
    assert!(authority.world.resource::<Identities>().players.is_empty());
}

#[test]
fn ecs_invalid_container_change_has_no_store_or_drop_side_effects() {
    let (mut app, _) = fixture();
    app.world_mut().resource_mut::<Requests>().0.push(Change {
        cell: [4, sc_core::WORLD_HEIGHT, 4],
        identity: 1,
    });
    app.world_mut().run_schedule(LifecycleStep);
    assert!(app.world().resource::<Events>().results[0].is_err());
    assert!(app.world().resource::<Stores>().0.is_empty());
    let world = app.world_mut();
    let mut query = world.query::<&items::DroppedItem>();
    assert_eq!(query.iter(world).count(), 0);
}

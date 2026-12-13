use super::*;
use sc_world::{
    catalog::{Block, Recipe},
    furnace::Furnace,
};

const CELL: [i32; 3] = [4, 65, 4];

fn fixture() -> (App, crate::authority::Actor) {
    let (mut app, actor) = crate::simulation::tests::fixture();
    let mut catalog = app.world_mut().resource_mut::<Catalog>();
    catalog.blocks.insert(
        7,
        Block {
            name: "Raw".into(),
            crafting: "raw".into(),
            drop_id: 7,
            tile: 0,
            collidable: true,
            friction: 1.,
            no_smooth_rise: false,
            fluid_blocker: true,
            drop_count: 1.,
            experience_count: 0.,
            required_tool: 0,
            tool_level: 0,
            ray_flags: 3,
            placeable: true,
            dig: 0,
            resilience: 1.,
            power: [1.; 3],
            in_hand: crate::simulation::tests::TEST_IN_HAND,
        },
    );
    catalog.recipes.push(Recipe {
        identity: Some(0),
        pattern: vec![vec!["raw".into()]],
        result: 15,
        count: 1,
        remains: Some((91, 1)),
        heat: 1.,
        level: 1.,
        ..Default::default()
    });
    app.world_mut().resource_mut::<Frame>().dt = 0.1;
    (app, actor)
}
fn ready(fuel: u32) -> Furnace {
    let mut furnace = Furnace::new(2, 71, 42);
    assert!(furnace.add(0, 7, 4));
    assert!(furnace.add(furnace.fuel_index(), fuel, 3));
    furnace
}
fn place(app: &mut App, cell: [i32; 3], furnace: Furnace) -> Entity {
    app.world_mut()
        .resource_mut::<Terrain>()
        .edit(IVec3::from_array(cell), 64 | (3 << 14));
    spawn_store(
        app.world_mut(),
        Store {
            cell,
            level: 1.,
            contents: Contents::Furnace(furnace),
        },
    )
    .unwrap()
}
fn get(app: &App, entity: Entity) -> &Furnace {
    match &app.world().get::<Store>(entity).unwrap().contents {
        Contents::Furnace(f) => f,
        _ => panic!("Expected furnace component"),
    }
}
fn edit(app: &mut App, entity: Entity, action: impl FnOnce(&mut Furnace)) {
    let mut store = app.world_mut().get_mut::<Store>(entity).unwrap();
    let Contents::Furnace(furnace) = &mut store.contents else {
        panic!("Expected furnace component");
    };
    action(furnace);
}
fn step(app: &mut App) {
    app.world_mut().run_schedule(FurnaceStep);
    assert!(app.world().resource::<Events>().error.is_none());
}

#[test]
fn ecs_furnace_600_ticks_match_kernel_slots_heat_progress_remains_reload_and_save_trigger() {
    let (mut app, _) = fixture();
    let mut expected = ready(22);
    let entity = place(&mut app, CELL, expected.clone());
    for frame in 0..600 {
        if frame == 150 {
            expected.remove(0, 1);
            edit(&mut app, entity, |f| {
                f.remove(0, 1);
            });
        }
        if frame == 200 {
            expected = Furnace::load(expected.save());
            edit(&mut app, entity, |f| {
                *f = Furnace::load(f.save());
            });
        }
        let before = expected.slots.clone();
        let heat = expected.heat;
        let outcome = expected.tick(app.world().resource::<Catalog>(), 1., 0.1);
        let changed = before != expected.slots || heat != expected.heat;
        assert_eq!(outcome.changed, changed, "kernel save trigger at {frame}");
        step(&mut app);
        assert_eq!(
            serde_json::to_value(get(&app, entity)).unwrap(),
            serde_json::to_value(&expected).unwrap(),
            "frame {frame}"
        );
        assert_eq!(get(&app, entity).matched, expected.matched, "frame {frame}");
        assert_eq!(get(&app, entity).update_recipe, expected.update_recipe);
        assert_eq!(
            app.world().resource::<Events>().save_requested,
            changed,
            "frame {frame}"
        );
        assert!(
            app.world()
                .resource::<exploding::DeferredBlasts>()
                .0
                .is_empty()
        );
        assert_eq!(
            app.world()
                .resource::<Terrain>()
                .value(IVec3::from_array(CELL)),
            (3 << 14) | if expected.heat > 0. { 65 } else { 64 }
        );
        assert_eq!(app.world().resource::<Stores>().0[&CELL], entity);
    }
    assert!(
        get(&app, entity)
            .slot(get(&app, entity).result_index())
            .count
            > 0
    );
    assert_eq!(
        get(&app, entity)
            .slot(get(&app, entity).result_index())
            .count,
        get(&app, entity)
            .slot(get(&app, entity).remains_index())
            .count
    );
}

#[test]
fn ecs_furnace_nearest_connected_player_ties_and_canonical_levels_match_legacy_rule() {
    let (mut app, mut first) = fixture();
    app.world_mut().resource_mut::<Catalog>().recipes[0].level = 5.;
    first.view.level = 1.;
    first.body.as_mut().unwrap().position = [3., 65., 4.];
    let mut second = first.clone();
    second.view.id = 2;
    second.view.level = 20.;
    second.body.as_mut().unwrap().position = [5., 65., 4.];
    // Reverse insertion order; tie-breaking follows stable player IDs.
    spawn_player(app.world_mut(), second, true).unwrap();
    let first = spawn_player(app.world_mut(), first, true).unwrap();
    let entity = place(&mut app, CELL, ready(22));
    step(&mut app);
    assert_eq!(get(&app, entity).heat, 0.);
    assert!(
        get(&app, entity)
            .message
            .as_ref()
            .unwrap()
            .contains("level 5")
    );
    app.world_mut().entity_mut(first).remove::<Simulated>();
    edit(&mut app, entity, |f| f.update_recipe = true);
    step(&mut app);
    assert!(get(&app, entity).heat > 0.);
    assert!(get(&app, entity).matched.is_some());
}

#[test]
fn ecs_explosive_fuel_requests_keep_cell_order_and_consume_the_entire_fuel_stack() {
    let (mut app, _) = fixture();
    let cells = [[8, 65, 4], [-4, 65, 4], [2, 65, 4]];
    let entities: Vec<_> = cells
        .into_iter()
        .map(|cell| place(&mut app, cell, ready(105)))
        .collect();
    step(&mut app);
    let blasts = &app.world().resource::<exploding::DeferredBlasts>().0;
    assert_eq!(
        blasts.iter().map(|r| r.cell).collect::<Vec<_>>(),
        vec![[-4, 65, 4], [2, 65, 4], [8, 65, 4]]
    );
    assert!(blasts.iter().all(|r| r.pressure == 60. && !r.incendiary));
    assert!(app.world().resource::<Events>().save_requested);
    for entity in entities {
        assert_eq!(
            get(&app, entity).slot(get(&app, entity).fuel_index()).count,
            0
        );
        assert_eq!(get(&app, entity).heat, 0.);
    }
    step(&mut app);
    let mut authority = AuthorityWorld {
        world: std::mem::take(app.world_mut()),
    };
    let blasts = authority.take_deferred_blasts();
    assert_eq!(
        blasts.iter().map(|r| r.cell).collect::<Vec<_>>(),
        vec![[-4, 65, 4], [2, 65, 4], [8, 65, 4]]
    );
    assert!(authority.take_deferred_blasts().is_empty());
}

#[test]
fn ecs_furnace_keeps_legacy_unloaded_processing_without_generating_or_writing_chunks() {
    let (mut app, _) = fixture();
    let cell = [1000, 65, 4];
    let entity = spawn_store(
        app.world_mut(),
        Store {
            cell,
            level: 1.,
            contents: Contents::Furnace(ready(22)),
        },
    )
    .unwrap();
    let key = sc_world::terrain::key(IVec3::from_array(cell));
    assert!(!app.world().resource::<Terrain>().chunks.contains_key(&key));
    for _ in 0..10 {
        step(&mut app);
    }
    assert!(get(&app, entity).progress > 0.);
    assert!(
        app.world_mut()
            .resource_mut::<items::SpreadState>()
            .0
            .take_writes()
            .is_empty()
    );
    assert!(!app.world().resource::<Terrain>().chunks.contains_key(&key));
    app.world_mut()
        .resource_mut::<Terrain>()
        .chunks
        .insert(key, sc_world::terrain::Chunk::empty());
    app.world_mut()
        .resource_mut::<Terrain>()
        .edit(IVec3::from_array(cell), 64);
    let progress = get(&app, entity).progress;
    step(&mut app);
    assert_eq!(app.world().resource::<Stores>().0[&cell], entity);
    assert!(get(&app, entity).progress > progress);
    assert_eq!(
        app.world()
            .resource::<Terrain>()
            .get(IVec3::from_array(cell)),
        65
    );
}

#[test]
fn ecs_furnace_adapter_discovers_loaded_nodes_and_moves_inventories_without_cloning() {
    let (mut app, mut actor) = fixture();
    actor.body = None;
    actor.view.level = 20.;
    let inventory = actor.view.inventory.slots.as_ptr();
    let mut terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let terrain_address = std::ptr::from_ref(terrain.chunks.get(&IVec2::ZERO).unwrap());
    let catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    for (cell, value) in [(CELL, 64), ([-4, 65, 4], 64), ([-3, 65, 4], 65)] {
        terrain.edit(IVec3::from_array(cell), value);
    }
    let furnace = ready(22);
    let slots = furnace.slots.as_ptr();
    let mut expected = furnace.clone();
    expected.tick(&catalog, 20., 0.1);
    let mut authority = AuthorityWorld::new().unwrap();
    authority.set_terrain(terrain);
    authority.set_catalog(catalog.clone());
    authority.set_furnace(CELL, furnace).unwrap();
    authority.set_revision(55);
    let output = authority
        .process_furnaces(
            Context {
                rules: Rules {
                    seed: 42,
                    ..Default::default()
                },
                frame: Frame {
                    dt: 0.1,
                    ..Default::default()
                },
            },
            (BTreeMap::from([(1, actor)])).into(),
        )
        .unwrap();
    assert!(output.events.error.is_none());
    assert_eq!(authority.furnaces().count(), 3);
    assert_eq!(authority.furnace(&CELL).unwrap().slots.as_ptr(), slots);
    assert_eq!(
        serde_json::to_value(authority.furnace(&CELL).unwrap()).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
    for cell in [[-4, 65, 4], [-3, 65, 4]] {
        let seed = 42 ^ (cell[0] as u32).wrapping_mul(397) ^ cell[2] as u32;
        let mut expected = Furnace::new(2, 55, seed);
        expected.tick(&catalog, 20., 0.1);
        assert_eq!(
            serde_json::to_value(authority.furnace(&cell).unwrap()).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
    }
    assert_eq!(
        authority.world.resource::<Chunks>().0.len(),
        authority.terrain().chunks.len()
    );
    assert_eq!(
        std::ptr::from_ref(authority.terrain().chunks.get(&IVec2::ZERO).unwrap()),
        terrain_address
    );
    assert_eq!(output.players[&1].view.inventory.slots.as_ptr(), inventory);
    assert!(output.players[&1].body.is_none());
    assert_eq!(authority.world.resource::<Stores>().0.len(), 3);
    assert!(authority.world.resource::<Identities>().players.is_empty());
    assert_eq!(
        authority
            .world
            .query_filtered::<Entity, With<FurnaceNode>>()
            .iter(&authority.world)
            .count(),
        3
    );
}

#[test]
fn ecs_queued_fuel_withdrawal_precedes_furnace_processing_in_the_same_authority_step() {
    let (mut app, mut actor) = fixture();
    actor.open_bench = Some(CELL);
    actor.view.inventory.slots.fill(Slot::default());
    let player = spawn_player(app.world_mut(), actor, true).unwrap();
    let entity = place(&mut app, CELL, ready(22));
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
                    from: sc_world::furnace::FUEL,
                    to: 0,
                    source: Slot {
                        value: 22,
                        count: 3,
                    },
                    target: Slot::default(),
                    single: false,
                    split: false,
                },
            },
        });
    app.world_mut().run_schedule(AuthorityStep);
    assert_eq!(
        app.world().resource::<super::super::Events>().0[0],
        Ok(true)
    );
    assert_eq!(
        app.world()
            .get::<Equipment>(player)
            .unwrap()
            .inventory
            .slot(0),
        Slot {
            value: 22,
            count: 3
        }
    );
    assert_eq!(get(&app, entity).heat, 0.);
    assert_eq!(get(&app, entity).progress, 0.);
    assert_eq!(app.world().resource::<Stores>().0[&CELL], entity);
}

#[test]
fn ecs_invalid_furnace_delta_returns_an_error_without_advancing_the_machine() {
    let (mut app, _) = fixture();
    let entity = place(&mut app, CELL, ready(22));
    let expected = serde_json::to_value(get(&app, entity)).unwrap();
    app.world_mut().resource_mut::<Frame>().dt = f32::NAN;
    app.world_mut().run_schedule(FurnaceStep);
    assert!(app.world().resource::<Events>().error.is_some());
    assert_eq!(serde_json::to_value(get(&app, entity)).unwrap(), expected);
    assert!(
        app.world()
            .resource::<exploding::DeferredBlasts>()
            .0
            .is_empty()
    );
}

#[test]
fn ecs_discard_distant_chunks_prunes_furnace_discovery_while_preserving_unloaded_furnace() {
    let (mut app, _) = fixture();
    let cell = [1000, 65, 4];
    let key = sc_world::terrain::key(IVec3::from_array(cell));
    let entity = place(&mut app, cell, ready(22));
    step(&mut app);
    assert!(app.world().resource::<Chunks>().0.contains(&key.to_array()));

    app.world_mut().resource_mut::<Frame>().tick = 300;
    terrain_changes::discard_distant_chunks(app.world_mut(), true).unwrap();
    assert!(!app.world().resource::<Terrain>().chunks.contains_key(&key));
    assert!(!app.world().resource::<Chunks>().0.contains(&key.to_array()));

    let before = get(&app, entity).progress;
    step(&mut app);
    assert!(get(&app, entity).progress > before);

    app.world_mut().resource_mut::<Terrain>().edit(IVec3::from_array(cell), 64);
    step(&mut app);
    assert_eq!(app.world().resource::<Stores>().0[&cell], entity);
    assert!(app.world().resource::<Chunks>().0.contains(&key.to_array()));
}

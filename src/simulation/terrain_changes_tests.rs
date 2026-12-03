use super::*;
use crate::spread::{Spread, WashDrop};

fn fixture() -> App {
    let (mut app, _) = crate::simulation::tests::fixture();
    for (id, blocker) in [
        (0, false),
        (2, true),
        (3, true),
        (4, false),
        (18, false),
        (67, true),
        (92, false),
    ] {
        app.world_mut().resource_mut::<Catalog>().blocks.insert(
            id,
            crate::catalog::Block {
                name: format!("Block{id}"),
                crafting: format!("block{id}"),
                drop_id: id,
                tile: 0,
                collidable: blocker,
                friction: 1.,
                no_smooth_rise: false,
                fluid_blocker: blocker,
                drop_count: 1.,
                experience_count: 0.,
                required_tool: 0,
                tool_level: 0,
                ray_flags: 3,
                placeable: true,
                dig: 0,
                resilience: 1.,
                power: [1.; 3],
            },
        );
    }
    app
}
fn edits(terrain: &Terrain) -> BTreeMap<[i32; 3], u32> {
    terrain
        .edits
        .values()
        .flat_map(|edits| edits.iter().map(|(p, value)| (p.to_array(), *value)))
        .collect()
}
fn debris(requests: &[crate::block_debris::Request]) -> Vec<(u32, [f32; 3], f32)> {
    requests
        .iter()
        .map(|r| (r.value, r.position, r.strength))
        .collect()
}
fn set(app: &mut App, cell: IVec3, value: u32) {
    app.world_mut()
        .resource_scope(|world, mut state: Mut<items::SpreadState>| {
            state
                .0
                .change(&mut world.resource_mut::<Terrain>(), cell, value);
        });
}

#[test]
fn ecs_fluid_180_ticks_match_ordered_scalar_notifications_grids_drops_and_rng() {
    let mut app = fixture();
    let mut expected_app = fixture();
    let mut terrain = expected_app
        .world_mut()
        .remove_resource::<Terrain>()
        .unwrap();
    let catalog = expected_app
        .world_mut()
        .remove_resource::<Catalog>()
        .unwrap();
    let mut expected = Spread::default();
    for (p, value) in [
        (IVec3::new(1, 66, 1), 18),
        (IVec3::new(-4, 65, -4), 92),
        (IVec3::new(2, 65, 1), 4),
    ] {
        expected.change(&mut terrain, p, value);
        set(&mut app, p, value);
    }
    let mut time = 0.;
    for tick in 0..180 {
        time += f64::from(DT);
        if tick == 45 {
            expected.change(&mut terrain, IVec3::new(1, 66, 1), 0);
            set(&mut app, IVec3::new(1, 66, 1), 0);
        }
        if tick == 80 {
            expected.change(&mut terrain, IVec3::new(-3, 64, -4), 0);
            set(&mut app, IVec3::new(-3, 64, -4), 0);
        }
        app.world_mut().insert_resource(Frame {
            age: time,
            game_time: 1000.,
            dt: DT,
            ..Default::default()
        });
        expected.update(&mut terrain, &catalog, time, DT);
        app.world_mut().run_schedule(FluidStep);
        assert!(app.world().resource::<Status>().error.is_none());
        assert_eq!(
            edits(app.world().resource::<Terrain>()),
            edits(&terrain),
            "grid at tick {tick}"
        );
        let mut actual = app.world_mut().resource_mut::<items::SpreadState>();
        assert_eq!(
            serde_json::to_value(&actual.0).unwrap(),
            serde_json::to_value(&expected).unwrap(),
            "queues at tick {tick}"
        );
        assert_eq!(
            actual.0.take_writes(),
            expected.take_writes(),
            "writes at tick {tick}"
        );
        assert_eq!(
            actual.0.take_added_magma(),
            expected.take_added_magma(),
            "magma at tick {tick}"
        );
        assert_eq!(debris(&actual.0.debris), debris(&expected.debris));
    }
    assert!(
        !expected.drops.is_empty(),
        "Scene must wash away a real block"
    );
}

#[test]
fn ecs_water_and_magma_keep_distinct_update_periods_and_use_elapsed_time() {
    let mut app = fixture();
    set(&mut app, IVec3::new(1, 65, 1), 18);
    set(&mut app, IVec3::new(-4, 65, -4), 92);
    app.world_mut().insert_resource(Frame {
        age: 0.1,
        game_time: 100.,
        dt: 0.01,
        ..Default::default()
    });
    app.world_mut().run_schedule(FluidStep);
    assert_eq!(
        app.world().resource::<Terrain>().get(IVec3::new(2, 65, 1)),
        0
    );
    assert_eq!(
        app.world()
            .resource::<Terrain>()
            .get(IVec3::new(-3, 65, -4)),
        0
    );
    app.world_mut().resource_mut::<Frame>().age = 0.25;
    app.world_mut().run_schedule(FluidStep);
    assert_eq!(
        app.world().resource::<Terrain>().get(IVec3::new(2, 65, 1)),
        18
    );
    assert_eq!(
        app.world()
            .resource::<Terrain>()
            .get(IVec3::new(-3, 65, -4)),
        0
    );
    app.world_mut().resource_mut::<Frame>().age = 2.;
    app.world_mut().run_schedule(FluidStep);
    assert_eq!(
        app.world()
            .resource::<Terrain>()
            .get(IVec3::new(-3, 65, -4)),
        92
    );
}

#[test]
fn ecs_terrain_emissions_share_pickable_ids_and_rng_and_are_drained_once() {
    let mut app = fixture();
    set(&mut app, IVec3::new(1, 65, 1), 92);
    let mut state = app
        .world_mut()
        .remove_resource::<items::SpreadState>()
        .unwrap()
        .0;
    state.debris.push(crate::block_debris::Request {
        value: 3,
        position: [4.5, 65.5, 4.5],
        strength: 1.,
    });
    state.drops.extend([
        WashDrop {
            value: 4,
            count: 3,
            position: [3.5, 65.5, 4.5],
        },
        WashDrop {
            value: 248,
            count: 1,
            position: [4.5, 65.5, 4.5],
        },
    ]);
    let mut oracle_state = state.clone();
    let writes = oracle_state.take_writes();
    let magma = oracle_state.take_added_magma();
    let mut pool = crate::pickables::Pickables::new(17);
    pool.items.reserve(16);
    pool.add(2, 1, [50., 65., 50.], Some([0.; 3]), None, 0.);
    let mut expected = pool.clone();
    for drop in &state.drops {
        expected.add(drop.value, drop.count, drop.position, None, None, 10.);
    }
    let mut authority = AuthorityWorld::new().unwrap();
    authority.restore_pickables(pool).unwrap();
    *authority.spread_state_mut() = state;
    let retained = authority.pickable_entity(1);
    let result = authority
        .terrain_emissions(Frame {
            age: 10.,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(result.writes, writes);
    assert_eq!(result.magma, magma);
    assert_eq!(result.debris.len(), 1);
    assert_eq!(result.debris[0].value, 3);
    assert_eq!(authority.pickable_entity(1), retained);
    assert_eq!(
        serde_json::to_value(authority.pickable_snapshot()).unwrap(),
        serde_json::to_value(&expected).unwrap()
    );
    assert!(!authority.spread_state().has_emissions());
    let result = authority
        .terrain_emissions(Frame {
            age: 11.,
            ..Default::default()
        })
        .unwrap();
    assert!(result.writes.is_empty() && result.debris.is_empty() && result.magma.is_empty());
    assert_eq!(
        serde_json::to_value(authority.pickable_snapshot()).unwrap(),
        serde_json::to_value(expected).unwrap()
    );
    assert_eq!(
        authority
            .world
            .query::<&items::DroppedItem>()
            .iter(&authority.world)
            .count(),
        3
    );
}

#[test]
fn ecs_complete_schedule_retains_real_terrain_drops_between_frames() {
    let mut app = fixture();
    app.world_mut().resource_mut::<Frame>().age = 10.;
    app.world_mut()
        .resource_mut::<items::SpreadState>()
        .0
        .drops
        .push(WashDrop {
            value: 4,
            count: 3,
            position: [4.5, 66., 4.5],
        });
    app.world_mut().run_schedule(AuthorityStep);
    let mut query = app.world_mut().query::<(Entity, &items::DroppedItem)>();
    let (entity, item) = query.single(app.world()).unwrap();
    let id = item.state.id;
    assert_eq!(item.state.count, 3);
    assert_eq!(item.state.creation_time, 10.);
    assert!(app.world().resource::<items::Pool>().0.items.is_empty());
    app.world_mut().resource_mut::<Frame>().age += f64::from(DT);
    app.world_mut().run_schedule(AuthorityStep);
    let (next, item) = query.single(app.world()).unwrap();
    assert_eq!(next, entity);
    assert_eq!(item.state.id, id);
    assert_eq!(item.state.count, 3);
}

#[test]
fn ecs_fluid_adapter_moves_dense_terrain_without_cloning_and_preserves_idle_state() {
    let mut app = fixture();
    set(&mut app, IVec3::new(1, 65, 1), 18);
    let mut terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let mut catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    let state = app
        .world_mut()
        .remove_resource::<items::SpreadState>()
        .unwrap()
        .0;
    let address = std::ptr::from_ref(terrain.chunks.get(&IVec2::ZERO).unwrap());
    let mut authority = AuthorityWorld::new().unwrap();
    *authority.spread_state_mut() = state;
    authority
        .spread(
            Frame {
                age: 0.25,
                ..Default::default()
            },
            &mut terrain,
            &mut catalog,
        )
        .unwrap();
    assert_eq!(
        std::ptr::from_ref(terrain.chunks.get(&IVec2::ZERO).unwrap()),
        address
    );
    assert_eq!(terrain.get(IVec3::new(2, 65, 1)), 18);
    *authority.spread_state_mut() = Spread::default();
    let before = edits(&terrain);
    authority
        .spread(
            Frame {
                age: 3.,
                ..Default::default()
            },
            &mut terrain,
            &mut catalog,
        )
        .unwrap();
    assert_eq!(edits(&terrain), before);
    assert!(!authority.spread_state().has_work());
}

#[test]
fn ecs_invalid_fluid_or_emission_clock_leaves_queued_work_and_pool_intact() {
    let mut app = fixture();
    set(&mut app, IVec3::new(1, 65, 1), 18);
    app.world_mut()
        .resource_mut::<items::SpreadState>()
        .0
        .drops
        .push(WashDrop {
            value: 4,
            count: 1,
            position: [1., 65., 1.],
        });
    let before = serde_json::to_value(&app.world().resource::<items::SpreadState>().0).unwrap();
    let terrain = edits(app.world().resource::<Terrain>());
    app.world_mut().resource_mut::<Frame>().age = f64::NAN;
    app.world_mut().run_schedule(FluidStep);
    assert!(app.world().resource::<Status>().error.is_some());
    app.world_mut().run_schedule(EmissionStep);
    assert!(app.world().resource::<Emissions>().error.is_some());
    assert_eq!(
        serde_json::to_value(&app.world().resource::<items::SpreadState>().0).unwrap(),
        before
    );
    assert_eq!(edits(app.world().resource::<Terrain>()), terrain);
    assert!(app.world().resource::<items::Pool>().0.items.is_empty());
    assert_eq!(
        app.world_mut()
            .query::<&items::DroppedItem>()
            .iter(app.world())
            .count(),
        0
    );
}

#[test]
fn resident_fluid_queues_and_sampling_cache_survive_interleaved_authority_domains() {
    let mut app = fixture();
    let mut expected_app = fixture();
    let mut terrain = app.world_mut().remove_resource::<Terrain>().unwrap();
    let mut catalog = app.world_mut().remove_resource::<Catalog>().unwrap();
    let mut reference = expected_app
        .world_mut()
        .remove_resource::<Terrain>()
        .unwrap();
    let mut authority = AuthorityWorld::new().unwrap();
    let mut expected = Spread::default();
    let mut samples = Fluids::default();
    let mut drops = crate::pickables::Pickables::new(17);
    authority.restore_pickables(drops.clone()).unwrap();
    let queue_address = std::ptr::from_ref(authority.spread_state());
    let cache_address = std::ptr::from_ref(authority.fluid_samples());
    let mut campfire = None;
    let mut lighting = crate::lighting::State::default();
    let mut spatial = BodySpace::default();
    let mut furnace_chunks = BTreeSet::new();
    let mut emitted = 0;
    for (cell, value) in [
        (IVec3::new(1, 66, 1), 18),
        (IVec3::new(-4, 65, -4), 92),
        (IVec3::new(2, 65, 1), 4),
    ] {
        authority
            .spread_state_mut()
            .change(&mut terrain, cell, value);
        expected.change(&mut reference, cell, value);
    }
    for tick in 0..180 {
        let age = (tick + 1) as f64 * f64::from(DT);
        let frame = || Frame {
            tick: tick as u64,
            age,
            dt: DT,
            ..Default::default()
        };
        if tick == 45 || tick == 80 {
            let cell = if tick == 45 {
                IVec3::new(1, 66, 1)
            } else {
                IVec3::new(-3, 64, -4)
            };
            authority.spread_state_mut().change(&mut terrain, cell, 0);
            expected.change(&mut reference, cell, 0);
        }
        let point = IVec3::new(1, 65, 1);
        assert_eq!(
            authority.fluid_samples_mut().flow(&terrain, point, age),
            samples.flow(&reference, point, age),
        );
        // These are the real production entry points, interleaved on one World.
        // None can replace the canonical queues or the shared water-flow cache.
        authority
            .pickup(
                items::Context {
                    terrain: &mut terrain,
                    catalog: &mut catalog,
                    campfire: &mut campfire,
                    frame: frame(),
                    rules: Rules::default(),
                    revision: 0,
                },
                BTreeMap::new(),
            )
            .unwrap();
        drops.update(&mut reference, &mut samples, &mut [], age, DT);
        let result = authority
            .process_furnaces(
                inventories::processing::Context {
                    terrain: &mut terrain,
                    catalog: &mut catalog,
                    chunks: &mut furnace_chunks,
                    rules: Rules::default(),
                    frame: frame(),
                    revision: 0,
                },
                BTreeMap::new(),
            )
            .unwrap();
        assert!(result.events.error.is_none());
        let handle = authority.begin_support(IVec3::new(12, 90, 12));
        assert_eq!(
            authority
                .support(
                    support::Context {
                        terrain: &mut terrain,
                        catalog: &mut catalog,
                    },
                    handle,
                    None
                )
                .unwrap(),
            support::Signal::Complete
        );
        authority
            .actors(
                actors::Context {
                    terrain: &mut terrain,
                    catalog: &mut catalog,
                    lighting: &mut lighting,
                    spatial: &mut spatial,
                    frame: frame(),
                    rules: Rules::default(),
                    sky: 1.,
                },
                actors::Batch {
                    players: BTreeMap::new(),
                    connected: BTreeSet::new(),
                    creatures: vec![],
                    shared: None,
                    audio: None,
                    friendly_fire: true,
                },
            )
            .unwrap();
        authority
            .spread(frame(), &mut terrain, &mut catalog)
            .unwrap();
        expected.update(&mut reference, &catalog, age, DT);
        assert_eq!(edits(&terrain), edits(&reference), "grid at {tick}");
        assert_eq!(
            serde_json::to_value(authority.spread_state()).unwrap(),
            serde_json::to_value(&expected).unwrap(),
            "queues at {tick}"
        );
        let writes = expected.take_writes();
        let magma = expected.take_added_magma();
        let expected_debris = std::mem::take(&mut expected.debris);
        for drop in std::mem::take(&mut expected.drops) {
            emitted += 1;
            drops.add(drop.value, drop.count, drop.position, None, None, age);
        }
        let effects = authority.terrain_emissions(frame()).unwrap();
        assert_eq!(effects.writes, writes);
        assert_eq!(effects.magma, magma);
        assert_eq!(debris(&effects.debris), debris(&expected_debris));
        assert_eq!(
            serde_json::to_value(authority.pickable_snapshot()).unwrap(),
            serde_json::to_value(&drops).unwrap(),
            "drop state and RNG at {tick}"
        );
        assert_eq!(
            serde_json::to_value(authority.fluid_samples()).unwrap(),
            serde_json::to_value(&samples).unwrap(),
            "sampling cache at {tick}"
        );
        assert_eq!(std::ptr::from_ref(authority.spread_state()), queue_address);
        assert_eq!(std::ptr::from_ref(authority.fluid_samples()), cache_address);
    }
    assert!(
        emitted > 0,
        "Actual washed blocks must exercise drop materialization"
    );
    assert_ne!(
        serde_json::to_string(&samples).unwrap(),
        serde_json::to_string(&Fluids::default()).unwrap()
    );
    let before = serde_json::to_value(authority.spread_state()).unwrap();
    assert!(
        authority
            .spread(
                Frame {
                    age: f64::NAN,
                    ..Default::default()
                },
                &mut terrain,
                &mut catalog
            )
            .is_err()
    );
    assert!(
        authority
            .terrain_emissions(Frame {
                age: f64::NAN,
                ..Default::default()
            })
            .is_err()
    );
    assert_eq!(
        serde_json::to_value(authority.spread_state()).unwrap(),
        before
    );
}

#[test]
fn resident_fluid_queues_and_nonempty_flow_cache_round_trip_through_the_actual_save() {
    let directory = tempfile::tempdir().unwrap();
    let config = crate::authority::Config {
        natural_spawning: false,
        seed: 42,
        flat: true,
        survival: true,
        save: directory.path().join("resident-fluids.server.json"),
        legacy: None,
        source: None,
    };
    let catalog = || Catalog::load(std::path::Path::new("assets")).unwrap();
    let mut core = crate::authority::Core::open(config.clone(), catalog()).unwrap();
    core.simulation.time_mut().weather.enabled = false;
    let cell = IVec3::new(0, 90, 0);
    for x in -3..=3 {
        for z in -3..=3 {
            core.edit(cell + IVec3::new(x, -1, z), 3);
        }
    }
    core.edit(cell, 18);
    assert!(
        core.simulation
            .fluid_samples_mut()
            .flow(&core.world, cell, 0.)
            .is_some()
    );
    assert!(core.simulation.spread_state().has_work());
    let queue = serde_json::to_value(core.simulation.spread_state()).unwrap();
    let samples = serde_json::to_value(core.simulation.fluid_samples()).unwrap();
    assert_ne!(samples, serde_json::to_value(Fluids::default()).unwrap());
    core.save().unwrap();
    let mut restored = crate::authority::Core::open(config, catalog()).unwrap();
    assert_eq!(
        serde_json::to_value(restored.simulation.spread_state()).unwrap(),
        queue
    );
    assert_eq!(
        serde_json::to_value(restored.simulation.fluid_samples()).unwrap(),
        samples
    );
    for tick in 1..=60 {
        let age = tick as f64 * f64::from(DT);
        assert_eq!(
            core.simulation
                .fluid_samples_mut()
                .flow(&core.world, cell, age),
            restored
                .simulation
                .fluid_samples_mut()
                .flow(&restored.world, cell, age),
        );
        for world in [&mut core, &mut restored] {
            world
                .simulation
                .spread(
                    Frame {
                        age,
                        ..Default::default()
                    },
                    &mut world.world,
                    &mut world.catalog,
                )
                .unwrap();
            world.flush_spread_writes();
        }
        assert_eq!(edits(&core.world), edits(&restored.world));
        assert_eq!(
            serde_json::to_value(core.simulation.spread_state()).unwrap(),
            serde_json::to_value(restored.simulation.spread_state()).unwrap()
        );
        assert_eq!(
            serde_json::to_value(core.simulation.fluid_samples()).unwrap(),
            serde_json::to_value(restored.simulation.fluid_samples()).unwrap()
        );
    }
}
